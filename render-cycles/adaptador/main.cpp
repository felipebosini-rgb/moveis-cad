// axiordos-render: render externo do Axiordos Arq, sobre o Cycles (Apache-2.0).
//
// Programa separado do aplicativo: lê uma cena em JSON (formato do crate Rust `render-cena`)
// e o modelo .glb que ela aponta, renderiza na CPU e grava uma imagem PNG (e, se pedido, um
// EXR linear). Fala com o Cycles só por esta interface de linha de comando, de modo que o
// mesmo binário roda no PC do cliente e no servidor da nuvem.
//
//   axiordos-render cena.json --saida imagem.png [--exr linear.exr] [--metricas m.json]
//                             [--threads N] [--amostras N] [--exposicao EV] [--silencioso]
//                             [--andamento] [--sair-com-o-pai]
//
// --andamento: escreve no stdout "andamento 0.ddd" (de 0.000 a 1.000, três casas, no máximo 5 linhas por segundo,
// uma por mudança, sem nunca diminuir) e, uma vez, "limpando" quando a limpeza de ruído começa. O stdout é
// esvaziado a cada linha.
// --sair-com-o-pai: uma thread lê o stdin; quando ele fecha, apaga os .parcial de todas as saídas pedidas e sai
// na hora com código 3 (std::_Exit), mesmo no meio do render. Depois que a gravação das saídas começa, não cancela.
//
// Foto 360° ("projecao": {"tipo": "equirretangular"}): imagem 2:1, centro na frente da câmera, nivelada, com
// a emenda nas bordas. Renderiza com uma sobra de colunas de cada lado e corta antes de qualquer outra conta.
//
// Espaço: o JSON e o .glb estão em metros com Y para cima (glTF). Aqui tudo é convertido para
// o espaço do Cycles (Z para cima) por `para_cycles`, a única conversão do programa.

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include "util/windows.h"
#include <psapi.h>
#if defined(_MSC_VER)
#pragma comment(lib, "psapi.lib")
#endif
#endif

#if defined(_WIN32)
#include <io.h>
#else
#include <unistd.h>
#endif

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <memory>
#include <mutex>
#include <set>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

#include <nlohmann/json.hpp>

#include <OpenImageIO/imageio.h>

#include "device/denoise.h"
#include "device/device.h"
#include "scene/background.h"
#include "scene/camera.h"
#include "scene/film.h"
#include "scene/integrator.h"
#include "scene/light.h"
#include "scene/mesh.h"
#include "scene/object.h"
#include "scene/pass.h"
#include "scene/scene.h"
#include "scene/shader.h"
#include "scene/shader_graph.h"
#include "scene/shader_nodes.h"
#include "session/buffers.h"
#include "session/output_driver.h"
#include "session/session.h"
#include "util/math.h"
#include "util/openimagedenoise.h"
#include "util/transform.h"

#include "glb.h"

#if defined(__linux__)
#include <sys/resource.h>
#endif

using json = nlohmann::json;
using Relogio = std::chrono::steady_clock;

namespace {

constexpr unsigned VERSAO_DA_CENA = 5;

double segundos_desde(Relogio::time_point t)
{
  return std::chrono::duration<double>(Relogio::now() - t).count();
}

// Arquivo parcial de uma saída: "<pasta>/<nome>.parcial<extensão>". A saída é gravada nele e só ganha o
// nome final no fim, para que uma falha não deixe arquivo (nem de 0 byte) nem troque o arquivo anterior.
std::string parcial_de(const std::string &destino)
{
  const std::filesystem::path p = std::filesystem::u8path(destino);
  return (p.parent_path() / (p.stem().u8string() + ".parcial" + p.extension().u8string())).u8string();
}

// Saídas que já foram pedidas: falha apaga os parciais delas.
std::vector<std::string> g_saidas;

[[noreturn]] void falhar(const std::string &mensagem)
{
  std::fprintf(stderr, "axiordos-render: erro: %s\n", mensagem.c_str());
  for (const std::string &destino : g_saidas) {
    std::error_code ec;
    std::filesystem::remove(std::filesystem::u8path(parcial_de(destino)), ec);
  }
  std::exit(1);
}

// glTF (Y para cima) -> Cycles (Z para cima): (x, y, z) -> (x, -z, y).
ccl::float3 para_cycles(float x, float y, float z)
{
  return ccl::make_float3(x, -z, y);
}

float numero(const json &j, const char *campo, float minimo, float maximo)
{
  const auto it = j.find(campo);
  if (it == j.end() || !it->is_number()) falhar(std::string("campo '") + campo + "' ausente ou não é número");
  const float v = it->get<float>();
  if (!std::isfinite(v) || v < minimo || v > maximo) {
    falhar(std::string("campo '") + campo + "' fora da faixa [" + std::to_string(minimo) + ", " +
           std::to_string(maximo) + "]");
  }
  return v;
}

ccl::float3 vetor3(const json &j, const char *campo)
{
  const auto it = j.find(campo);
  if (it == j.end() || !it->is_array() || it->size() != 3) {
    falhar(std::string("campo '") + campo + "' precisa de 3 números");
  }
  float v[3];
  for (int i = 0; i < 3; i++) {
    if (!(*it)[i].is_number()) falhar(std::string("campo '") + campo + "' tem valor que não é número");
    v[i] = (*it)[i].get<float>();
    if (!std::isfinite(v[i])) falhar(std::string("campo '") + campo + "' tem valor não finito");
  }
  return ccl::make_float3(v[0], v[1], v[2]);
}

// Vetor de comprimento não nulo, já normalizado (glTF -> Cycles).
ccl::float3 direcao_unitaria(const json &j, const char *campo)
{
  const ccl::float3 v = vetor3(j, campo);
  const ccl::float3 c = para_cycles(v.x, v.y, v.z);
  const float n = ccl::len(c);
  if (!(n > 1e-6f)) falhar(std::string("campo '") + campo + "' não pode ser o vetor nulo");
  return c / n;
}

using namespace ccl;

// --- Luzes artificiais (campo "luzes" da cena) ------------------------------------------
// Cada luz vira um Light do Cycles, com a normalização ligada e a força já multiplicada pelo
// fator de exposição, para a intensidade bater com a conta do programa:
//   pontual: LIGHT_POINT de raio 0,025 m; força = lumens · cor · fator (I = lumens/4π).
//   spot: LIGHT_SPOT de raio 0,025 m; força = 4π · candelas · cor · fator (I = candelas · cor · fator).
//   fita: LIGHT_AREA de comprimento × 0,010 m; força = lumens · cor · fator (emite Lambert).
// Spot e fita emitem para −Z do objeto: o eixo Z do objeto é o oposto da direção de emissão.
const float RAIO_DA_LUZ_PONTUAL = 0.025f;  // m
const float LARGURA_DA_FITA = 0.010f;      // m
const size_t MAXIMO_DE_LUZES = 1024;

// Base ortonormal com Z = `z_objeto` (unitário) e X ao longo de `x_objeto`, na `origem` (Cycles).
Transform transformacao_da_luz(const float3 &origem, const float3 &z_objeto, const float3 &x_objeto)
{
  const float3 z = normalize(z_objeto);
  const float3 x = normalize(x_objeto - dot(x_objeto, z) * z);
  const float3 y = cross(z, x);
  return make_transform(x.x, y.x, z.x, origem.x, x.y, y.y, z.y, origem.y, x.z, y.z, z.z, origem.z);
}

// Emissão 1 em todas as cores: a fita usa isso como shader (a força vem do Light).
Shader *emissao_unitaria(Scene *scene)
{
  Shader *emissao = scene->create_node<Shader>();
  auto grafo = std::make_unique<ShaderGraph>();
  EmissionNode *no = grafo->create_node<EmissionNode>();
  no->set_color(one_float3());
  no->set_strength(1.0f);
  grafo->connect(no->output("Emission"), grafo->output()->input("Surface"));
  emissao->set_graph(std::move(grafo));
  emissao->tag_update(scene);
  return emissao;
}

// Cor da luz: três números não negativos e finitos (a luminância 1 já vem do programa).
ccl::float3 cor_da_luz(const json &l)
{
  const ccl::float3 cor = vetor3(l, "cor");
  if (cor.x < 0.0f || cor.y < 0.0f || cor.z < 0.0f) falhar("luz: 'cor' não pode ser negativa");
  if (cor.x > 100.0f || cor.y > 100.0f || cor.z > 100.0f) falhar("luz: 'cor' acima de 100");
  return cor;
}

void criar_luzes_artificiais(Scene *scene, const json &cena, float fator)
{
  if (!cena.contains("luzes")) return;
  const json &lista = cena["luzes"];
  if (!lista.is_array()) falhar("campo 'luzes' precisa ser uma lista");
  if (lista.size() > MAXIMO_DE_LUZES) falhar("campo 'luzes' passa de 1024 luzes");
  for (const json &l : lista) {
    if (!l.is_object() || !l.contains("tipo") || !l["tipo"].is_string()) falhar("luz sem 'tipo' de texto");
    const std::string tipo = l["tipo"].get<std::string>();
    const ccl::float3 cor = cor_da_luz(l);
    if (tipo == "pontual") {
      const float3 g = vetor3(l, "posicao");
      const float3 p = para_cycles(g.x, g.y, g.z);
      const float lumens = numero(l, "lumens", 0.0f, 1.0e9f);
      Light *luz = scene->create_node<Light>();
      luz->set_light_type(LIGHT_POINT);
      luz->set_size(RAIO_DA_LUZ_PONTUAL);
      luz->set_strength(cor * (lumens * fator));
      luz->set_normalize(true);
      luz->set_use_mis(true);
      // Sem shader de emissão a luz de ponto fica apagada no Cycles (zero medido).
      array<Node *> usados_no_ponto;
      usados_no_ponto.push_back_slow(emissao_unitaria(scene));
      luz->set_used_shaders(usados_no_ponto);
      Object *objeto = scene->create_node<Object>();
      objeto->set_geometry(luz);
      objeto->set_tfm(make_transform(1.0f, 0.0f, 0.0f, p.x, 0.0f, 1.0f, 0.0f, p.y, 0.0f, 0.0f, 1.0f, p.z));
      objeto->set_visibility(PATH_RAY_ALL_VISIBILITY & ~PATH_RAY_CAMERA);
    }
    else if (tipo == "spot") {
      const float3 g = vetor3(l, "posicao");
      const float3 p = para_cycles(g.x, g.y, g.z);
      const float3 para_onde = direcao_unitaria(l, "direcao");
      const float candelas = numero(l, "candelas", 0.0f, 1.0e9f);
      const float cos_interno = numero(l, "cos_interno", -1.0f, 1.0f);
      const float cos_corte = numero(l, "cos_corte", -1.0f, 1.0f);
      if (!(cos_corte < cos_interno)) falhar("spot: 'cos_corte' precisa ser menor que 'cos_interno'");
      Light *luz = scene->create_node<Light>();
      luz->set_light_type(LIGHT_SPOT);
      luz->set_size(RAIO_DA_LUZ_PONTUAL);
      luz->set_strength(cor * (4.0f * M_PI_F * candelas * fator));
      luz->set_normalize(true);
      luz->set_use_mis(true);
      luz->set_spot_angle(2.0f * acosf(cos_corte));
      // std::max e não fmaxf: no Windows, fmaxf sem qualificação é ambíguo (UCRT x ccl::fmaxf).
      luz->set_spot_smooth(std::max(1e-4f, (cos_interno - cos_corte) / (1.0f - cos_corte)));
      array<Node *> usados_no_spot;
      usados_no_spot.push_back_slow(emissao_unitaria(scene));
      luz->set_used_shaders(usados_no_spot);
      Object *objeto = scene->create_node<Object>();
      objeto->set_geometry(luz);
      const float3 ajuda = fabsf(para_onde.z) < 0.99f ? make_float3(0, 0, 1) : make_float3(1, 0, 0);
      objeto->set_tfm(transformacao_da_luz(p, -para_onde, ajuda));
      objeto->set_visibility(PATH_RAY_ALL_VISIBILITY & ~PATH_RAY_CAMERA);
    }
    else if (tipo == "fita") {
      const float3 ga = vetor3(l, "inicio");
      const float3 gb = vetor3(l, "fim");
      const float3 a = para_cycles(ga.x, ga.y, ga.z);
      const float3 b = para_cycles(gb.x, gb.y, gb.z);
      const float comprimento = len(b - a);
      if (!(comprimento > 1e-4f)) falhar("fita: 'inicio' e 'fim' são o mesmo ponto");
      const float3 eixo = (b - a) / comprimento;
      const float3 emissao = direcao_unitaria(l, "emissao");
      if (fabsf(dot(emissao, eixo)) > 1e-3f) falhar("fita: 'emissao' precisa ser perpendicular à fita");
      const float lumens = numero(l, "lumens", 0.0f, 1.0e9f);
      Light *luz = scene->create_node<Light>();
      luz->set_light_type(LIGHT_AREA);
      luz->set_size(1.0f);
      luz->set_sizeu(comprimento);
      luz->set_sizev(LARGURA_DA_FITA);
      luz->set_strength(cor * (lumens * fator));
      luz->set_normalize(true);
      luz->set_use_mis(true);
      array<Node *> usados;
      usados.push_back_slow(emissao_unitaria(scene));
      luz->set_used_shaders(usados);
      Object *objeto = scene->create_node<Object>();
      objeto->set_geometry(luz);
      objeto->set_tfm(transformacao_da_luz((a + b) * 0.5f, -emissao, eixo));
      objeto->set_visibility(PATH_RAY_ALL_VISIBILITY & ~PATH_RAY_CAMERA);
    }
    else {
      falhar("tipo de luz desconhecido: " + tipo);
    }
  }
}

int inteiro_arg(const std::string &opcao, const std::string &texto, int minimo, int maximo)
{
  char *fim = nullptr;
  const long v = std::strtol(texto.c_str(), &fim, 10);
  if (texto.empty() || *fim != '\0' || v < minimo || v > maximo) {
    falhar(opcao + " precisa de um inteiro entre " + std::to_string(minimo) + " e " + std::to_string(maximo));
  }
  return static_cast<int>(v);
}

float ev_arg(const std::string &texto)
{
  char *fim = nullptr;
  const float v = std::strtof(texto.c_str(), &fim);
  if (texto.empty() || *fim != '\0' || !std::isfinite(v) || v < -10.0f || v > 25.0f) {
    falhar("--exposicao precisa de um número entre -10 e 25 (EV100)");
  }
  return v;
}

// --medir X,Y: um pixel da imagem (X da esquerda, Y de cima).
std::pair<int, int> ponto_arg(const std::string &texto)
{
  const size_t virgula = texto.find(',');
  if (virgula == std::string::npos) falhar("--medir precisa de X,Y em pixels");
  const int x = inteiro_arg("--medir", texto.substr(0, virgula), 0, 16383);
  const int y = inteiro_arg("--medir", texto.substr(virgula + 1), 0, 16383);
  return {x, y};
}

struct Opcoes {
  std::string cena, saida, exr, metricas;
  int threads = 0, amostras = 0;
  bool tem_exposicao = false;
  float exposicao_ev = 0.0f;
  bool silencioso = false;
  std::vector<std::pair<int, int>> medir;
  int mapa_do_fundo = 0;  // 0: o padrão do Cycles para a luz de fundo
  bool sem_luz_de_fundo = false;  // medição do ruído: sem a luz de fundo do céu
  bool sem_texturas = false;  // controle lisa: a mesma cena sem os mapas (só a cor do material)
  int limpar = -1;  // --limpar 0|1: sobrepõe a cena (-1: a cena manda)
  bool andamento = false;  // --andamento: progresso no stdout
  bool sair_com_o_pai = false;  // --sair-com-o-pai: o stdin fechado cancela o programa
};

Opcoes ler_argumentos(int argc, char **argv)
{
  Opcoes o;
  for (int i = 1; i < argc; i++) {
    const std::string a = argv[i];
    auto valor = [&]() -> std::string {
      if (i + 1 >= argc) falhar("falta o valor de " + a);
      return argv[++i];
    };
    if (a == "--saida") o.saida = valor();
    else if (a == "--exr") o.exr = valor();
    else if (a == "--metricas") o.metricas = valor();
    else if (a == "--threads") o.threads = inteiro_arg(a, valor(), 0, 1024);
    else if (a == "--amostras") o.amostras = inteiro_arg(a, valor(), 1, 1000000);
    else if (a == "--exposicao") {
      o.exposicao_ev = ev_arg(valor());
      o.tem_exposicao = true;
    }
    else if (a == "--silencioso") o.silencioso = true;
    else if (a == "--andamento") o.andamento = true;
    else if (a == "--sair-com-o-pai") o.sair_com_o_pai = true;
    else if (a == "--mapa-do-fundo") o.mapa_do_fundo = inteiro_arg(a, valor(), 0, 8192);
    else if (a == "--sem-luz-de-fundo") o.sem_luz_de_fundo = true;
    else if (a == "--sem-texturas") o.sem_texturas = true;
    else if (a == "--limpar") {
      const std::string v = valor();
      if (v != "0" && v != "1") falhar("--limpar precisa de 0 ou 1");
      o.limpar = v == "1" ? 1 : 0;
    }
    else if (a == "--medir") {
      if (o.medir.size() >= 64) falhar("--medir: no máximo 64 pontos");
      o.medir.push_back(ponto_arg(valor()));
    }
    else if (!a.empty() && a[0] == '-') falhar("opção desconhecida: " + a);
    else if (o.cena.empty()) o.cena = a;
    else falhar("mais de um arquivo de cena");
  }
  if (o.cena.empty() || o.saida.empty()) {
    std::fprintf(stderr,
                 "uso: axiordos-render cena.json --saida imagem.png [--exr linear.exr] "
                 "[--metricas m.json] [--threads N] [--amostras N] [--exposicao EV] "
                 "[--silencioso] [--limpar 0|1] [--andamento] [--sair-com-o-pai]\n");
    std::exit(2);
  }
  return o;
}

// --sair-com-o-pai: estado da thread do stdin. Fica no heap e nunca é destruído, porque a thread solta
// pode ler depois que o `main` termina.
struct EstadoDoPai {
  std::mutex trava;
  bool saida_comecou = false;  // com a trava tomada: a gravação começou, e o stdin não cancela mais
  std::vector<std::string> parciais;
};
EstadoDoPai *g_pai = nullptr;

// Thread do stdin: lê até o fim. Fim (ou erro) quer dizer que o pai foi embora. Se a gravação ainda não
// começou, apaga os .parcial e sai com código 3, sem esperar o render.
void esperar_o_pai()
{
  // read/_read, e não fread: o exit() do C espera os FILE, e uma thread presa no fread(stdin) travaria a saída.
  char lixo[256];
#if defined(_WIN32)
  while (_read(0, lixo, sizeof lixo) > 0) {
  }
#else
  while (read(0, lixo, sizeof lixo) > 0) {
  }
#endif
  const std::lock_guard<std::mutex> guarda(g_pai->trava);
  if (g_pai->saida_comecou) return;
  for (const std::string &parcial : g_pai->parciais) {
    std::error_code ec;
    std::filesystem::remove(std::filesystem::u8path(parcial), ec);
  }
  std::_Exit(3);
}

void iniciar_o_pai(const std::vector<std::string> &destinos)
{
  g_pai = new EstadoDoPai;
  for (const std::string &destino : destinos) {
    if (!destino.empty()) g_pai->parciais.push_back(parcial_de(destino));
  }
  std::thread(esperar_o_pai).detach();
}

// Começa a gravação das saídas. Com --sair-com-o-pai, a trava fica com quem chama até o fim do programa:
// o stdin espera, e depois que a imagem é gravada ele não cancela mais. Sem a opção, não faz nada.
std::unique_lock<std::mutex> comecar_a_gravacao(bool sair_com_o_pai)
{
  if (!sair_com_o_pai || g_pai == nullptr) return {};
  std::unique_lock<std::mutex> trava(g_pai->trava);
  g_pai->saida_comecou = true;
  return trava;
}

// --andamento: o progresso vai ao stdout. Uma thread vigia `get_progress()` a cada 0,2 s (no máximo 5 linhas por
// segundo). O "limpando" sai pelo callback, quando o Cycles põe o status "Limpando" (uma vez).
struct Andamento {
  std::mutex trava;
  int ultimo = -1;  // último valor escrito, em milésimos (-1: nenhum)
  bool limpar = false;
  bool limpando = false;
  bool parar = false;
  Relogio::time_point ultima_linha;
};
Andamento *g_andamento = nullptr;
std::thread g_vigia;

// Escreve "andamento d.ddd" se o valor subiu. Sem `forcar`, no máximo uma linha a cada 0,2 s.
// Chamar com a trava tomada.
void escrever_andamento(int milesimos, bool forcar)
{
  Andamento &a = *g_andamento;
  if (milesimos <= a.ultimo) return;
  const Relogio::time_point agora = Relogio::now();
  if (!forcar && a.ultimo >= 0 && segundos_desde(a.ultima_linha) < 0.2) return;
  std::printf("andamento %d.%03d\n", milesimos / 1000, milesimos % 1000);
  std::fflush(stdout);
  a.ultimo = milesimos;
  a.ultima_linha = agora;
}

void vigiar_andamento(const ccl::Progress *progresso)
{
  for (;;) {
    {
      Andamento &a = *g_andamento;
      const std::lock_guard<std::mutex> guarda(a.trava);
      const int milesimos = static_cast<int>(std::lround(std::clamp(progresso->get_progress(), 0.0, 1.0) * 1000.0));
      // Depois de "limpando" o andamento cala: na cena pequena o progresso só sobe depois da limpeza (a amostragem
      // adaptativa encerra e limpa), e a linha atrasada sairia depois dela. A trava é a mesma do callback.
      if (!a.limpando) escrever_andamento(milesimos, false);
      if (a.parar) return;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(200));
  }
}

void iniciar_andamento(ccl::Progress &progresso, bool limpar)
{
  g_andamento = new Andamento;
  g_andamento->limpar = limpar;
  {
    const std::lock_guard<std::mutex> guarda(g_andamento->trava);
    escrever_andamento(0, true);
  }
  // O Cycles avisa cada mudança de status (set_status chama o callback). A limpeza põe o status "Limpando"
  // logo antes do denoise (patch 0004): é aí que sai "limpando", uma vez. O callback só lê o status.
  progresso.set_update_callback([&progresso] {
    Andamento &a = *g_andamento;
    const std::lock_guard<std::mutex> guarda(a.trava);
    if (!a.limpar || a.limpando) return;
    std::string status, substatus;
    progresso.get_status(status, substatus);
    if (status == "Limpando") {
      std::printf("limpando\n");
      std::fflush(stdout);
      a.limpando = true;
    }
  });
  g_vigia = std::thread(vigiar_andamento, &progresso);
}

// Logo depois do render: para a vigia (ela termina em até 0,2 s) antes de qualquer falha sair do programa.
void parar_andamento()
{
  {
    const std::lock_guard<std::mutex> guarda(g_andamento->trava);
    g_andamento->parar = true;
  }
  g_vigia.join();
}

// Com a imagem gravada: garante o "andamento 1.000" (a vigia pode não ter chegado a ele).
void concluir_andamento()
{
  const std::lock_guard<std::mutex> guarda(g_andamento->trava);
  escrever_andamento(1000, true);
}

// Recebe a imagem pronta do Cycles na memória (passe "combined", RGBA float linear).
class MemoriaDriver : public ccl::OutputDriver {
 public:
  std::vector<float> pixels;
  int largura = 0, altura = 0;
  bool recebeu = false;

  void write_render_tile(const Tile &tile) override
  {
    if (!(tile.size == tile.full_size)) return;
    largura = tile.size.x;
    altura = tile.size.y;
    pixels.assign(static_cast<size_t>(largura) * altura * 4, 0.0f);
    recebeu = tile.get_pass_pixels("combined", 4, pixels.data());
  }
};

// Curva de tons AgX: cópia de `tom::agx` (vista/realista/tom.rs), com as mesmas constantes e a
// mesma sequência. Entra o pixel já multiplicado pelo fator de exposição; sai o linear de exibição.
using Rgb = std::array<float, 3>;

constexpr float AGX_INSET[3][3] = {
    {0.842479062f, 0.078433600f, 0.079223745f},
    {0.042328242f, 0.878468640f, 0.079166130f},
    {0.042375654f, 0.078433600f, 0.879143000f}};
constexpr float AGX_OUTSET[3][3] = {
    {1.196879000f, -0.098020880f, -0.099029740f},
    {-0.052896850f, 1.151903100f, -0.098961180f},
    {-0.052971635f, -0.098043450f, 1.151073700f}};
constexpr float AGX_EV_MINIMO = -12.473930f;
constexpr float AGX_EV_MAXIMO = 4.026069f;

Rgb mat_vec(const float m[3][3], const Rgb &v)
{
  return {m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
          m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
          m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2]};
}

// Polinômio de grau 6 que aproxima a sigmoide do AgX (entrada em 0..1).
float contraste_agx(float x)
{
  const float x2 = x * x;
  const float x4 = x2 * x2;
  return 15.5f * x4 * x2 - 40.14f * x4 * x + 31.96f * x4 - 6.868f * x2 * x + 0.4298f * x2 +
         0.1191f * x - 0.00232f;
}

Rgb agx(const Rgb &rgb)
{
  const Rgb v = mat_vec(AGX_INSET, rgb);
  Rgb c{};
  for (int k = 0; k < 3; k++) {
    float x = std::log2(std::max(v[k], 1e-10f));
    x = std::clamp(x, AGX_EV_MINIMO, AGX_EV_MAXIMO);
    x = (x - AGX_EV_MINIMO) / (AGX_EV_MAXIMO - AGX_EV_MINIMO);
    c[k] = contraste_agx(x);
  }
  const Rgb o = mat_vec(AGX_OUTSET, c);
  // A sigmoide do AgX entrega valores com gama 2,2; volta ao linear.
  return {std::min(std::pow(std::max(o[0], 0.0f), 2.2f), 1.0f),
          std::min(std::pow(std::max(o[1], 0.0f), 2.2f), 1.0f),
          std::min(std::pow(std::max(o[2], 0.0f), 2.2f), 1.0f)};
}

// Codificação sRGB (cópia de `tom::codificar_srgb`).
float para_srgb(float x)
{
  x = std::clamp(x, 0.0f, 1.0f);
  return x <= 0.0031308f ? 12.92f * x : 1.055f * std::pow(x, 1.0f / 2.4f) - 0.055f;
}

bool gravar(const std::string &caminho, const std::vector<unsigned char> &u8,
            const std::vector<float> *f32, int largura, int altura, int canais)
{
  auto saida = OIIO::ImageOutput::create(caminho);
  if (!saida) return false;
  const OIIO::TypeDesc tipo = f32 ? OIIO::TypeDesc::FLOAT : OIIO::TypeDesc::UINT8;
  OIIO::ImageSpec spec(largura, altura, canais, tipo);
  if (!saida->open(caminho, spec)) return false;
  const bool ok = f32 ? saida->write_image(OIIO::TypeDesc::FLOAT, f32->data())
                      : saida->write_image(OIIO::TypeDesc::UINT8, u8.data());
  const bool fechou = saida->close();  // o disco cheio pode aparecer só aqui
  return ok && fechou;
}

// Abre cada PNG de textura (uma vez por caminho) com OpenImageIO e confere o que o Cycles precisa:
// 8 bits, 3 ou 4 canais e largura e altura de 1 a 8192. Sem isso, uma textura quebrada sai rosa na
// imagem, em silêncio.
void conferir_texturas(const axiordos::CenaGlb &modelo)
{
  std::set<std::string> caminhos;
  for (const axiordos::MaterialGlb &m : modelo.materiais) {
    for (const std::string *c : {&m.textura_cor, &m.textura_metal_rugosidade, &m.textura_relevo}) {
      if (!c->empty()) caminhos.insert(*c);
    }
  }
  for (const std::string &caminho : caminhos) {
    auto entrada = OIIO::ImageInput::open(caminho);
    if (!entrada) falhar("não consegui abrir a textura " + caminho);
    const OIIO::ImageSpec spec = entrada->spec();  // cópia: o close() invalida a referência
    if (spec.width < 1 || spec.width > 8192 || spec.height < 1 || spec.height > 8192) {
      falhar("textura " + caminho + ": tamanho " + std::to_string(spec.width) + "x" +
             std::to_string(spec.height) + " fora de 1 a 8192");
    }
    if ((spec.nchannels != 3 && spec.nchannels != 4) || spec.format != OIIO::TypeDesc::UINT8) {
      falhar("textura " + caminho + ": precisa de 3 ou 4 canais de 8 bits");
    }
    // O cabeçalho pode estar certo com o arquivo cortado: lê os pixels todos para pegar isso aqui, e
    // não no meio do render.
    std::vector<unsigned char> pixels(static_cast<size_t>(spec.width) * spec.height * spec.nchannels);
    const bool lido = entrada->read_image(0, 0, 0, spec.nchannels, OIIO::TypeDesc::UINT8, pixels.data());
    entrada->close();
    if (!lido) falhar("textura " + caminho + ": PNG cortado ou corrompido, não deu para ler os pixels");
  }
}

// O `.hdr` do céu: abre, 3 canais, float, largura de 8 a 8192 e altura de 4 a 4096; lê tudo, e todo
// valor tem de ser finito e não negativo. Sem isso, um céu quebrado iluminaria a cena em silêncio.
void conferir_ceu(const std::string &caminho)
{
  auto entrada = OIIO::ImageInput::open(caminho);
  if (!entrada) falhar("não consegui abrir o céu " + caminho);
  const OIIO::ImageSpec spec = entrada->spec();  // cópia: o close() invalida a referência
  if (spec.width < 8 || spec.width > 4096 || spec.height < 4 || spec.height > 2048) {
    falhar("céu " + caminho + ": tamanho " + std::to_string(spec.width) + "x" +
           std::to_string(spec.height) + " fora de 8 a 4096 por 4 a 2048");
  }
  if (spec.nchannels != 3 || spec.format != OIIO::TypeDesc::FLOAT) {
    falhar("céu " + caminho + ": precisa de 3 canais em float");
  }
  std::vector<float> pixels(static_cast<size_t>(spec.width) * spec.height * 3);
  const bool lido = entrada->read_image(0, 0, 0, 3, OIIO::TypeDesc::FLOAT, pixels.data());
  entrada->close();
  if (!lido) falhar("céu " + caminho + ": arquivo cortado ou corrompido");
  for (const float v : pixels) {
    if (!std::isfinite(v) || v < 0.0f || v > 1.0e6f) {
      falhar("céu " + caminho + ": valor não finito, negativo ou acima de 1e6");
    }
  }
}

// O nome do `.hdr` do céu: ceu_ e 16 hex, em letras minúsculas, números e `_`, com `.hdr`. Sem pasta,
// para o arquivo ficar ao lado do JSON (as mesmas regras de nome das texturas).
bool nome_de_ceu_valido(const std::string &nome)
{
  const std::string extensao = ".hdr";
  if (nome.size() <= extensao.size() || nome.size() > 64) return false;
  if (nome.compare(nome.size() - extensao.size(), extensao.size(), extensao) != 0) return false;
  if (nome.compare(0, 4, "ceu_") != 0) return false;
  return std::all_of(nome.begin(), nome.end() - static_cast<std::ptrdiff_t>(extensao.size()),
                     [](char c) { return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_'; });
}

// Pico de memória do processo, em KB: no Windows o pico do conjunto de trabalho; no Linux o máximo
// residente. Nos outros sistemas sai -1.
long long memoria_pico_kb()
{
#if defined(_WIN32)
  PROCESS_MEMORY_COUNTERS contadores{};
  contadores.cb = sizeof(contadores);
  if (GetProcessMemoryInfo(GetCurrentProcess(), &contadores, sizeof(contadores))) {
    return static_cast<long long>(contadores.PeakWorkingSetSize / 1024);
  }
#elif defined(__linux__)
  rusage uso{};
  if (getrusage(RUSAGE_SELF, &uso) == 0) return static_cast<long long>(uso.ru_maxrss);
#endif
  return -1;
}

// --- Projeção da câmera (formato 4) -----------------------------------------------------------

// "camera.projecao": perspectiva (com o campo de visão vertical) ou foto 360° (equirretangular).
struct Projecao {
  bool equirretangular = false;
  float campo_de_visao_graus = 0.0f;
};

Projecao ler_projecao(const json &cena)
{
  if (!cena.contains("camera") || !cena["camera"].is_object()) falhar("campo 'camera' ausente ou não é objeto");
  const json &c = cena["camera"];
  const auto it = c.find("projecao");
  if (it == c.end() || !it->is_object()) falhar("camera: 'projecao' ausente ou não é objeto");
  if (!it->contains("tipo") || !(*it)["tipo"].is_string()) falhar("camera: 'projecao' sem 'tipo' de texto");
  const std::string tipo = (*it)["tipo"].get<std::string>();
  Projecao p;
  if (tipo == "perspectiva") {
    p.campo_de_visao_graus = numero(*it, "campo_de_visao_graus", 1.0f, 170.0f);
  }
  else if (tipo == "equirretangular") {
    p.equirretangular = true;
  }
  else {
    falhar("camera: tipo de projeção desconhecido: " + tipo);
  }
  return p;
}

// Foto 360°: a imagem é 2:1 e tem no mínimo 64 colunas. Falha antes do render.
void conferir_foto_360(int largura, int altura)
{
  if (largura != 2 * altura || largura < 64) {
    falhar("a foto 360° precisa de largura igual ao dobro da altura (mínimo 64)");
  }
}

// Sobra de cada lado da foto 360°, em colunas. A emenda (atrás da câmera) fica no meio da sobra e
// a limpeza de ruído não sabe que as bordas se encontram: por isso o corte só depois do render.
int margem_da_foto_360(int largura)
{
  return std::max(16, largura / 64);
}

// Câmera da foto 360° (panorama equirretangular do Cycles). Centro da imagem = frente (horizontal, z = 0),
// 3/4 da largura = direita, 1/4 = esquerda, topo = cima. O Cycles mede a longitude de +X da câmera e
// lê a imagem da esquerda para a direita como φ = π·(1 - 2·x/largura), com φ = -π/2 em 3/4 da largura;
// por isso a câmera tem X = frente e Y = -direita (Z = cima). A matriz é rotação pura, sem espelho.
void preparar_camera_360(Camera *camera, const float3 olho, const float3 alvo, int largura, int altura,
                         int margem)
{
  const float3 visao_plana = make_float3(alvo.x - olho.x, alvo.y - olho.y, 0.0f);
  const float comprimento = len(visao_plana);
  if (!(comprimento > 1e-6f)) {
    falhar("camera: na foto 360° 'olho' e 'alvo' precisam estar afastados na horizontal");
  }
  const float3 frente = visao_plana / comprimento;
  const float3 cima = make_float3(0.0f, 0.0f, 1.0f);
  const float3 direita = cross(frente, cima);

  camera->set_camera_type(CAMERA_PANORAMA);
  camera->set_panorama_type(PANORAMA_EQUIRECTANGULAR);
  camera->set_latitude_min(-M_PI_2_F);
  camera->set_latitude_max(M_PI_2_F);
  // A faixa de longitude cobre a sobra também: ±π·(largura + 2·margem)/largura.
  const float meia_volta = M_PI_F * static_cast<float>(largura + 2 * margem) / static_cast<float>(largura);
  camera->set_longitude_min(-meia_volta);
  camera->set_longitude_max(meia_volta);
  camera->set_matrix(make_transform(frente.x, -direita.x, cima.x, olho.x,
                                    frente.y, -direita.y, cima.y, olho.y,
                                    frente.z, -direita.z, cima.z, olho.z));
  camera->set_full_width(largura + 2 * margem);
  camera->set_full_height(altura);
  // Sem isto o viewplane fica o da perspectiva (-1..1) e a imagem se repete: o panorama usa 0..1.
  camera->compute_auto_viewplane();
}

// Tira `margem` colunas de cada lado de uma imagem RGBA de `largura_total` × `altura` pixels, linha a linha.
std::vector<float> cortar_colunas(const std::vector<float> &pixels, int largura_total, int altura, int margem)
{
  const int largura = largura_total - 2 * margem;
  if (margem < 0 || largura <= 0 || altura <= 0 ||
      pixels.size() != static_cast<size_t>(largura_total) * altura * 4) {
    falhar("cortar_colunas: tamanho da imagem não bate com a sobra");
  }
  std::vector<float> saida(static_cast<size_t>(largura) * altura * 4);
  for (int y = 0; y < altura; y++) {
    const float *origem = &pixels[(static_cast<size_t>(y) * largura_total + margem) * 4];
    float *destino = &saida[static_cast<size_t>(y) * largura * 4];
    std::copy(origem, origem + static_cast<size_t>(largura) * 4, destino);
  }
  return saida;
}

}  // namespace

int executar(int argc, char **argv)
{
  const auto t_inicio = Relogio::now();
  const Opcoes opt = ler_argumentos(argc, argv);
  if (opt.sair_com_o_pai) iniciar_o_pai({opt.saida, opt.exr, opt.metricas});

  // --- Cena em JSON -------------------------------------------------------------------
  json cena;
  try {
    std::ifstream f(std::filesystem::u8path(opt.cena));
    if (!f) falhar("não consegui abrir " + opt.cena);
    cena = json::parse(f);
  }
  catch (const std::exception &e) {
    falhar(std::string("JSON da cena inválido: ") + e.what());
  }
  if (!cena.is_object()) falhar("a raiz do JSON da cena precisa ser um objeto");
  if (!cena.contains("versao") || !cena["versao"].is_number_unsigned() ||
      cena["versao"].get<unsigned>() != VERSAO_DA_CENA) {
    falhar("versão da cena ausente ou não suportada (esperada " + std::to_string(VERSAO_DA_CENA) + ")");
  }
  if (!cena.contains("modelo") || !cena["modelo"].is_string()) {
    falhar("campo 'modelo' ausente ou não é texto");
  }

  std::string pasta = opt.cena;
  const size_t barra = pasta.find_last_of("/\\");
  pasta = barra == std::string::npos ? "." : pasta.substr(0, barra);
  const std::string caminho_glb = pasta + "/" + cena["modelo"].get<std::string>();

  axiordos::CenaGlb modelo;
  {
    std::string erro;
    if (!axiordos::ler_glb(caminho_glb, modelo, erro)) falhar(erro);
  }
  conferir_texturas(modelo);
  if (opt.sem_texturas) {
    // Controle lisa (medição): sem os mapas, cada material sai só com a cor dele.
    for (axiordos::MaterialGlb &m : modelo.materiais) {
      m.textura_cor.clear();
      m.textura_metal_rugosidade.clear();
      m.textura_relevo.clear();
    }
  }

  int largura = 0, altura = 0, amostras = 0;
  unsigned semente = 0;
  bool limpar_da_cena = false;
  try {
    const json &s = cena.at("saida");
    largura = static_cast<int>(numero(s, "largura", 1.0f, 16384.0f));
    altura = static_cast<int>(numero(s, "altura", 1.0f, 16384.0f));
    amostras = static_cast<int>(numero(s, "amostras", 1.0f, 1.0e6f));
    semente = s.contains("semente") ? static_cast<unsigned>(numero(s, "semente", 0.0f, 4.0e9f)) : 0u;
    if (!s.contains("limpar_ruido") || !s["limpar_ruido"].is_boolean()) {
      throw std::runtime_error("'limpar_ruido' ausente ou não é true/false");
    }
    limpar_da_cena = s["limpar_ruido"].get<bool>();
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'saida' inválido: ") + e.what());
  }
  if (opt.amostras > 0) amostras = opt.amostras;
  // A projeção decide a sobra da foto 360°: o render sai com ela e o corte vem depois do render.
  const Projecao projecao = ler_projecao(cena);
  if (projecao.equirretangular) conferir_foto_360(largura, altura);
  const int margem = projecao.equirretangular ? margem_da_foto_360(largura) : 0;
  const int largura_total = largura + 2 * margem;
  if (static_cast<long long>(largura_total) * altura > 64'000'000LL) {
    falhar("imagem grande demais (mais de 64 milhões de pixels)");
  }
  // Falha cedo se não der para gravar a saída, em vez de depois do render inteiro.
  for (const std::string *destino : {&opt.saida, &opt.exr, &opt.metricas}) {
    if (destino->empty()) continue;
    // Destino que já existe (ou é pasta): tem de abrir para gravar. Falha agora, antes do render, sem alterar o arquivo.
    if (std::filesystem::exists(std::filesystem::u8path(*destino)) &&
        !std::ofstream(std::filesystem::u8path(*destino), std::ios::binary | std::ios::app)) {
      falhar("não consigo gravar em " + *destino + " (arquivo travado, sem permissão, ou pasta)");
    }
    const std::string parcial = parcial_de(*destino);
    if (!std::ofstream(std::filesystem::u8path(parcial), std::ios::binary | std::ios::trunc)) {
      falhar("não consigo gravar em " + *destino);
    }
    std::error_code ec;
    std::filesystem::remove(std::filesystem::u8path(parcial), ec);
  }

  // --- Cycles: dispositivo (só CPU nesta prova) e sessão ------------------------------
  using namespace ccl;
  ccl::vector<DeviceInfo> dispositivos = Device::available_devices(DEVICE_MASK(DEVICE_CPU));
  if (dispositivos.empty()) falhar("nenhuma CPU disponível no Cycles");

  SessionParams params_sessao;
  params_sessao.background = true;
  params_sessao.device = dispositivos.front();
  params_sessao.samples = amostras;
  params_sessao.threads = opt.threads;
  params_sessao.use_auto_tile = false;
  params_sessao.tile_size = 0;
  SceneParams params_cena;

  // Limpeza: a cena pede, salvo `--limpar`. Sem OIDN no programa, recusa em vez de sair ruidosa.
  const bool limpar = opt.limpar >= 0 ? opt.limpar == 1 : limpar_da_cena;
  if (limpar && !openimagedenoise_supported()) {
    falhar("limpar_ruido: este programa foi feito sem OpenImageDenoise (rode construir_linux.sh com o OIDN)");
  }

  Session sessao(params_sessao, params_cena);
  Scene *scene = sessao.scene.get();

  auto driver = std::make_unique<MemoriaDriver>();
  MemoriaDriver *memoria = driver.get();
  sessao.set_output_driver(std::move(driver));

  // --- Materiais ----------------------------------------------------------------------
  // Imagem de textura (PNG já conferido). Cor é sRGB; metal, rugosidade e relevo são dados, sem
  // conversão de cor. Projeção plana e UV da malha (TEXCOORD_0), repetindo como o glTF pede.
  auto imagem_de_textura = [](ShaderGraph *grafo, const std::string &caminho, bool srgb) {
    ImageTextureNode *no = grafo->create_node<ImageTextureNode>();
    no->set_filename(ustring(caminho));
    no->set_colorspace(srgb ? u_colorspace_srgb : u_colorspace_raw);
    no->set_extension(EXTENSION_REPEAT);
    no->set_interpolation(INTERPOLATION_LINEAR);
    no->set_alpha_type(IMAGE_ALPHA_IGNORE);
    no->set_projection(NODE_IMAGE_PROJ_FLAT);
    return no;
  };
  // Material sem textura: cor, metal e rugosidade constantes, como antes. Com textura, a imagem liga
  // na entrada do Principled (o valor constante fica ali, sem efeito).
  // Vidro fino sem refração (como o Realista): mistura, pelo Fresnel, de um transparente tingido e de
  // um brilho branco com a rugosidade do material. O Fresnel usa IOR 1,5 de frente; no verso, o nó
  // inverte o IOR (1,5 + verso·(1/1,5 − 1,5)), senão daria reflexão total.
  // A cor do transparente é uma mistura, pelo caminho da luz: na câmera e no reflexo perfeito (vista = 1)
  // o vidro sai tingido, como hoje; na sombra e no raio difuso (vista = 0) passa branco, só com a perda
  // do Fresnel. O Realista não dá sombra ao vidro; a cor é de aparência, não medida.
  // As saídas da cor, da rugosidade e da normal vêm de `criar_shader` (nada é criado de novo aqui).
  auto vidro_fino = [](ShaderGraph *grafo, const axiordos::MaterialGlb &m, ShaderOutput *saida_cor,
                       ShaderOutput *saida_rugosidade, ShaderOutput *saida_normal) -> ShaderOutput * {
    GeometryNode *geometria = grafo->create_node<GeometryNode>();
    MathNode *no_verso = grafo->create_node<MathNode>();
    no_verso->set_math_type(NODE_MATH_MULTIPLY);
    no_verso->set_value2(1.0f / 1.5f - 1.5f);
    grafo->connect(geometria->output("Backfacing"), no_verso->input("Value1"));
    MathNode *no_ior = grafo->create_node<MathNode>();
    no_ior->set_math_type(NODE_MATH_ADD);
    no_ior->set_value2(1.5f);
    grafo->connect(no_verso->output("Value"), no_ior->input("Value1"));
    LightPathNode *caminho = grafo->create_node<LightPathNode>();
    MathNode *vista = grafo->create_node<MathNode>();
    vista->set_math_type(NODE_MATH_MAXIMUM);
    grafo->connect(caminho->output("Is Camera Ray"), vista->input("Value1"));
    grafo->connect(caminho->output("Is Singular Ray"), vista->input("Value2"));
    // Cor do transparente: branco na luz (vista = 0), cor × transmissão na câmera (vista = 1).
    MixNode *cor_do_vidro = grafo->create_node<MixNode>();
    cor_do_vidro->set_color1(one_float3());
    grafo->connect(vista->output("Value"), cor_do_vidro->input("Fac"));
    if (saida_cor) {
      MixNode *tingida = grafo->create_node<MixNode>();
      tingida->set_mix_type(NODE_MIX_MUL);
      tingida->set_fac(1.0f);
      tingida->set_color2(make_float3(m.transmissao, m.transmissao, m.transmissao));
      grafo->connect(saida_cor, tingida->input("Color1"));
      grafo->connect(tingida->output("Color"), cor_do_vidro->input("Color2"));
    }
    else {
      cor_do_vidro->set_color2(make_float3(m.cor_linear[0] * m.transmissao, m.cor_linear[1] * m.transmissao,
                                           m.cor_linear[2] * m.transmissao));
    }
    FresnelNode *fresnel = grafo->create_node<FresnelNode>();
    grafo->connect(no_ior->output("Value"), fresnel->input("IOR"));
    TransparentBsdfNode *transparente = grafo->create_node<TransparentBsdfNode>();
    grafo->connect(cor_do_vidro->output("Color"), transparente->input("Color"));
    GlossyBsdfNode *brilho = grafo->create_node<GlossyBsdfNode>();
    brilho->set_color(one_float3());
    brilho->set_roughness(m.rugosidade);
    if (saida_rugosidade) grafo->connect(saida_rugosidade, brilho->input("Roughness"));
    if (saida_normal) {
      grafo->connect(saida_normal, fresnel->input("Normal"));
      grafo->connect(saida_normal, brilho->input("Normal"));
    }
    MixClosureNode *mistura = grafo->create_node<MixClosureNode>();
    grafo->connect(fresnel->output("Fac"), mistura->input("Fac"));
    grafo->connect(transparente->output("BSDF"), mistura->input("Closure1"));
    grafo->connect(brilho->output("BSDF"), mistura->input("Closure2"));
    return mistura->output("Closure");
  };
  // Emissão: a força (nits · fator) só se conhece depois da câmera; guardam-se as luzes para ajustar.
  struct EmissaoPendente {
    Shader *sombra;
    EmissionNode *no;
    float intensidade;
  };
  std::vector<EmissaoPendente> emissoes_pendentes;
  std::vector<Shader *> shaders;
  auto criar_shader = [&](const axiordos::MaterialGlb &m) {
    Shader *shader = scene->create_node<Shader>();
    auto grafo = std::make_unique<ShaderGraph>();
    // Cor, rugosidade e normal: cada saída de textura é criada uma vez e usada pelo vidro ou pelo Principled.
    ShaderOutput *saida_cor = nullptr;  // com textura: imagem × fator de cor do glTF
    if (!m.textura_cor.empty()) {
      saida_cor = imagem_de_textura(grafo.get(), m.textura_cor, true)->output("Color");
      if (m.cor_linear[0] != 1.0f || m.cor_linear[1] != 1.0f || m.cor_linear[2] != 1.0f) {
        // Fator de cor do glTF: a imagem vezes o fator (mistura de multiplicação, fac 1).
        MixNode *mistura = grafo->create_node<MixNode>();
        mistura->set_mix_type(NODE_MIX_MUL);
        mistura->set_fac(1.0f);
        mistura->set_color2(make_float3(m.cor_linear[0], m.cor_linear[1], m.cor_linear[2]));
        grafo->connect(saida_cor, mistura->input("Color1"));
        saida_cor = mistura->output("Color");
      }
    }
    SeparateColorNode *canais = nullptr;
    ShaderOutput *saida_rugosidade = nullptr;  // verde × fator (glTF)
    if (!m.textura_metal_rugosidade.empty()) {
      // glTF: verde = rugosidade, azul = metal; cada canal vezes o fator correspondente.
      ImageTextureNode *mr = imagem_de_textura(grafo.get(), m.textura_metal_rugosidade, false);
      canais = grafo->create_node<SeparateColorNode>();
      canais->set_color_type(NODE_COMBSEP_COLOR_RGB);
      grafo->connect(mr->output("Color"), canais->input("Color"));
      MathNode *no_rugosidade = grafo->create_node<MathNode>();
      no_rugosidade->set_math_type(NODE_MATH_MULTIPLY);
      no_rugosidade->set_value2(m.rugosidade);
      grafo->connect(canais->output("Green"), no_rugosidade->input("Value1"));
      saida_rugosidade = no_rugosidade->output("Value");
    }
    ShaderOutput *saida_normal = nullptr;  // normal map no espaço tangente (o Cycles calcula as tangentes pelo UV), força 1
    if (!m.textura_relevo.empty()) {
      ImageTextureNode *relevo = imagem_de_textura(grafo.get(), m.textura_relevo, false);
      NormalMapNode *normal = grafo->create_node<NormalMapNode>();
      normal->set_space(NODE_NORMAL_MAP_TANGENT);
      normal->set_strength(1.0f);
      grafo->connect(relevo->output("Color"), normal->input("Color"));
      saida_normal = normal->output("Normal");
    }
    ShaderOutput *superficie = nullptr;
    if (m.transmissao > 0.0f) {
      // Vidro: o Principled não entra no grafo.
      superficie = vidro_fino(grafo.get(), m, saida_cor, saida_rugosidade, saida_normal);
    }
    else {
      PrincipledBsdfNode *bsdf = grafo->create_node<PrincipledBsdfNode>();
      // Material sem textura: cor, metal e rugosidade constantes. Com textura, a imagem liga na entrada.
      if (saida_cor) {
        grafo->connect(saida_cor, bsdf->input("Base Color"));
      }
      else {
        bsdf->set_base_color(make_float3(m.cor_linear[0], m.cor_linear[1], m.cor_linear[2]));
      }
      bsdf->set_metallic(m.metalico);
      bsdf->set_roughness(m.rugosidade);
      if (saida_rugosidade) grafo->connect(saida_rugosidade, bsdf->input("Roughness"));
      if (canais) {
        MathNode *no_metal = grafo->create_node<MathNode>();
        no_metal->set_math_type(NODE_MATH_MULTIPLY);
        no_metal->set_value2(m.metalico);
        grafo->connect(canais->output("Blue"), no_metal->input("Value1"));
        grafo->connect(no_metal->output("Value"), bsdf->input("Metallic"));
      }
      if (saida_normal) grafo->connect(saida_normal, bsdf->input("Normal"));
      superficie = bsdf->output("BSDF");
    }
    if (m.intensidade_emissao > 0.0f) {
      EmissionNode *emite = grafo->create_node<EmissionNode>();
      emite->set_color(make_float3(m.emissao[0], m.emissao[1], m.emissao[2]));
      emite->set_strength(m.intensidade_emissao);
      AddClosureNode *soma = grafo->create_node<AddClosureNode>();
      grafo->connect(superficie, soma->input("Closure1"));
      grafo->connect(emite->output("Emission"), soma->input("Closure2"));
      superficie = soma->output("Closure");
      emissoes_pendentes.push_back({shader, emite, m.intensidade_emissao});
    }
    grafo->connect(superficie, grafo->output()->input("Surface"));
    shader->set_graph(std::move(grafo));
    shader->tag_update(scene);
    return shader;
  };
  for (const axiordos::MaterialGlb &m : modelo.materiais) {
    shaders.push_back(criar_shader(m));
  }
  axiordos::MaterialGlb padrao;
  padrao.cor_linear = {0.8f, 0.8f, 0.8f, 1.0f};
  padrao.metalico = 0.0f;
  padrao.rugosidade = 0.5f;
  Shader *shader_padrao = criar_shader(padrao);

  // --- Geometria: uma malha por primitiva do .glb -------------------------------------
  // Guardado antes de liberar as malhas lidas: a mensagem abaixo usa este número.
  const size_t n_malhas = modelo.malhas.size();
  size_t triangulos = 0;
  for (const axiordos::MalhaGlb &m : modelo.malhas) {
    Mesh *mesh = scene->create_node<Mesh>();
    Shader *shader = m.material >= 0 ? shaders[m.material] : shader_padrao;
    array<Node *> usados;
    usados.push_back_slow(shader);
    mesh->set_used_shaders(usados);

    array<float3> vertices;
    vertices.resize(m.posicoes.size());
    for (size_t i = 0; i < m.posicoes.size(); i++) {
      vertices[i] = para_cycles(m.posicoes[i][0], m.posicoes[i][1], m.posicoes[i][2]);
    }
    const size_t n_tri = m.indices.size() / 3;
    mesh->set_verts(vertices);
    mesh->reserve_mesh(static_cast<int>(vertices.size()), static_cast<int>(n_tri));
    for (size_t t = 0; t < n_tri; t++) {
      mesh->add_triangle(static_cast<int>(m.indices[t * 3]),
                         static_cast<int>(m.indices[t * 3 + 1]),
                         static_cast<int>(m.indices[t * 3 + 2]),
                         0,
                         false);  // sombreado por face, como a vista 3D
    }
    // UV por canto de triângulo, criado depois dos triângulos (como o cycles_xml.cpp). A imagem tem a
    // primeira linha em cima e o Cycles põe v = 0 embaixo: por isso 1 - v.
    if (!m.uvs.empty()) {
      Attribute *uv = mesh->attributes.add(ATTR_STD_UV);
      float2 *d = uv->data_float2();
      for (size_t t = 0; t < n_tri; t++) {
        for (size_t k = 0; k < 3; k++) {
          const std::array<float, 2> &c = m.uvs[m.indices[t * 3 + k]];
          d[t * 3 + k] = make_float2(c[0], 1.0f - c[1]);
        }
      }
    }
    triangulos += n_tri;

    Object *objeto = scene->create_node<Object>();
    objeto->set_geometry(mesh);
    objeto->set_tfm(transform_identity());
    // Nó com extras.so_para_a_camera: o objeto só aparece para a câmera e o reflexo (o teto da foto
    // 360°, visto no espelho). O Cycles testa "algum bit em comum": PATH_RAY_REFLECT fica de fora
    // porque o raio difuso também o leva, e aí o teto apagaria a luz do céu. PATH_RAY_TRANSMIT não
    // entra: o vidro de hoje é transparente com brilho, e o raio que o atravessa continua sendo de
    // câmera; é por isso que o teto aparece através dele. TRANSMIT só faria sentido para um vidro
    // com refração, que ainda não existe; bit sem uso e sem prova não fica.
    if (m.so_para_a_camera) {
      objeto->set_visibility(PATH_RAY_CAMERA | PATH_RAY_GLOSSY);
    } else if (m.sem_sombra) {
      // Nó com extras.sem_sombra: a geometria não bloqueia luz (a lâmpada dentro do globo).
      objeto->set_visibility(PATH_RAY_ALL_VISIBILITY & ~PATH_RAY_SHADOW);
    }
  }
  // As malhas já estão no Cycles: libera a cópia lida do .glb antes do render.
  modelo.malhas.clear();
  modelo.malhas.shrink_to_fit();

  // --- Câmera -------------------------------------------------------------------------
  float exposicao_ev = 0.0f;
  try {
    const json &c = cena.at("camera");
    const float3 olho_g = vetor3(c, "olho");
    const float3 alvo_g = vetor3(c, "alvo");
    const float3 olho = para_cycles(olho_g.x, olho_g.y, olho_g.z);
    const float3 alvo = para_cycles(alvo_g.x, alvo_g.y, alvo_g.z);
    const float3 cima = direcao_unitaria(c, "cima");
    const float3 visao = alvo - olho;
    if (!(len(visao) > 1e-6f)) falhar("camera: 'olho' e 'alvo' não podem ser o mesmo ponto");
    exposicao_ev = numero(c, "exposicao_ev", -10.0f, 25.0f);
    if (projecao.equirretangular) {
      preparar_camera_360(scene->camera, olho, alvo, largura, altura, margem);
    }
    else {
      const float3 frente = visao / len(visao);
      // Vista de planta (olhando reto para baixo/cima): `cima` paralelo à visão não define a
      // orientação; nesse caso o "cima" da imagem passa a ser o eixo Y do Cycles (o fundo da cena).
      const float3 cima_usado = fabsf(dot(frente, cima)) > 0.9999f ? make_float3(0, 1, 0) : cima;
      const float3 direita = normalize(cross(frente, cima_usado));
      const float3 cima_real = cross(direita, frente);
      // A câmera do Cycles (espaço da câmera canhoto) olha para +Z, com +Y para cima e +X para a
      // direita; o exportador do Blender espelha o Z da câmera pelo mesmo motivo.
      const float3 z = frente;
      Camera *camera = scene->camera;
      camera->set_camera_type(CAMERA_PERSPECTIVE);
      camera->set_matrix(make_transform(direita.x, cima_real.x, z.x, olho.x,
                                        direita.y, cima_real.y, z.y, olho.y,
                                        direita.z, cima_real.z, z.z, olho.z));
      // O campo de visão do Cycles é o da menor dimensão da imagem; o JSON traz o vertical.
      const float fov_v = projecao.campo_de_visao_graus * M_PI_F / 180.0f;
      const float aspecto = static_cast<float>(largura) / static_cast<float>(altura);
      const float fov = largura >= altura ? fov_v : 2.0f * atanf(aspecto * tanf(fov_v / 2.0f));
      camera->set_fov(fov);
      camera->set_full_width(largura);
      camera->set_full_height(altura);
      camera->compute_auto_viewplane();
    }
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'camera' inválido: ") + e.what());
  }

  // --- Sol (luz direcional) e céu -----------------------------------------------------
  // Todas as fontes entram multiplicadas pelo mesmo fator, 1 / (1,2 · 2^EV): o Cycles corta os raios
  // indiretos acima de 10, então as fontes não podem vir em cd/m² crus (ver o README).
  const float ev = opt.tem_exposicao ? opt.exposicao_ev : exposicao_ev;
  const float fator = 1.0f / (1.2f * std::pow(2.0f, ev));
  for (const EmissaoPendente &e : emissoes_pendentes) {
    e.no->set_strength(e.intensidade * fator);
    e.sombra->tag_update(scene);
  }
  float3 para_o_sol = make_float3(0.0f, 0.0f, 1.0f);
  try {
    const json &s = cena.at("sol");
    para_o_sol = direcao_unitaria(s, "direcao");
    const float3 lux = vetor3(s, "lux");
    for (const float v : {lux.x, lux.y, lux.z}) {
      if (v < 0.0f || v > 1.0e6f) falhar("sol: 'lux' fora de 0 a 1000000");
    }

    Light *luz = scene->create_node<Light>();
    luz->set_light_type(LIGHT_DISTANT);
    luz->set_angle(numero(s, "tamanho_graus", 0.0f, 20.0f) * M_PI_F / 180.0f);
    luz->set_strength(lux * fator);
    luz->set_use_mis(true);
    // O `default_light` do Cycles tem emissão zero: a luz precisa de um shader de emissão 1.
    Shader *emissao = scene->create_node<Shader>();
    auto grafo_luz = std::make_unique<ShaderGraph>();
    EmissionNode *no_emissao = grafo_luz->create_node<EmissionNode>();
    no_emissao->set_color(one_float3());
    no_emissao->set_strength(1.0f);
    grafo_luz->connect(no_emissao->output("Emission"), grafo_luz->output()->input("Surface"));
    emissao->set_graph(std::move(grafo_luz));
    emissao->tag_update(scene);
    array<Node *> usados;
    usados.push_back_slow(emissao);
    luz->set_used_shaders(usados);

    // Como a luz distante do Blender: o eixo Z do objeto aponta para o sol (a luz viaja por -Z).
    const float3 ajuda = fabsf(para_o_sol.z) < 0.99f ? make_float3(0, 0, 1) : make_float3(1, 0, 0);
    const float3 eixo_x = normalize(cross(ajuda, para_o_sol));
    const float3 eixo_y = cross(para_o_sol, eixo_x);
    Object *objeto = scene->create_node<Object>();
    objeto->set_geometry(luz);
    objeto->set_tfm(make_transform(eixo_x.x, eixo_y.x, para_o_sol.x, 0.0f,
                                   eixo_x.y, eixo_y.y, para_o_sol.y, 0.0f,
                                   eixo_x.z, eixo_y.z, para_o_sol.z, 0.0f));
    objeto->set_visibility(PATH_RAY_ALL_VISIBILITY & ~PATH_RAY_CAMERA);
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'sol' inválido: ") + e.what());
  }

  try {
    criar_luzes_artificiais(scene, cena, fator);
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'luzes' inválido: ") + e.what());
  }

  try {
    const json &c = cena.at("ceu");
    if (!c.contains("tipo") || !c["tipo"].is_string()) falhar("ceu: 'tipo' ausente ou não é texto");
    const std::string tipo = c["tipo"].get<std::string>();
    Shader *mundo = scene->default_background;
    auto grafo = std::make_unique<ShaderGraph>();
    BackgroundNode *fundo = grafo->create_node<BackgroundNode>();
    // O céu vem em cd/m² (pixel ou nits); o fator de exposição entra na força do fundo.
    fundo->set_strength(fator);
    if (tipo == "cor") {
      const float3 nits = vetor3(c, "nits");
      if (nits.x < 0.0f || nits.y < 0.0f || nits.z < 0.0f) falhar("ceu: 'nits' não pode ser negativo");
      if (nits.x > 1.0e6f || nits.y > 1.0e6f || nits.z > 1.0e6f) falhar("ceu: 'nits' fora de 0 a 1e6");
      fundo->set_color(nits);
    }
    else if (tipo == "imagem") {
      if (!c.contains("arquivo") || !c["arquivo"].is_string()) falhar("ceu: 'arquivo' ausente ou não é texto");
      const std::string arquivo = c["arquivo"].get<std::string>();
      if (!nome_de_ceu_valido(arquivo)) falhar("ceu: 'arquivo' precisa ser ceu_xxx.hdr, sem pasta");
      const std::string caminho_ceu = pasta + "/" + arquivo;
      conferir_ceu(caminho_ceu);
      EnvironmentTextureNode *ceu = grafo->create_node<EnvironmentTextureNode>();
      ceu->set_filename(ustring(caminho_ceu));
      ceu->set_colorspace(u_colorspace_raw);  // o pixel já está em cd/m², sem curva de cor
      ceu->set_projection(NODE_ENVIRONMENT_EQUIRECTANGULAR);
      ceu->set_interpolation(INTERPOLATION_LINEAR);
      grafo->connect(ceu->output("Color"), fundo->input("Color"));
    }
    else {
      falhar("tipo de céu desconhecido: " + tipo);
    }
    grafo->connect(fundo->output("Background"), grafo->output()->input("Surface"));
    mundo->set_graph(std::move(grafo));
    mundo->tag_update(scene);

    // Luz de fundo: o Cycles sorteia as partes claras do céu por ela (MIS, com o shader do mundo).
    // `--sem-luz-de-fundo` só existe para medir o ruído com e sem ela; o céu continua visível.
    if (!opt.sem_luz_de_fundo) {
      Light *luz_do_fundo = scene->create_node<Light>();
      luz_do_fundo->set_light_type(LIGHT_BACKGROUND);
      luz_do_fundo->set_use_mis(true);
      if (opt.mapa_do_fundo > 0) luz_do_fundo->set_map_resolution(opt.mapa_do_fundo);
      array<Node *> usados_no_fundo;
      usados_no_fundo.push_back_slow(mundo);
      luz_do_fundo->set_used_shaders(usados_no_fundo);
      Object *objeto_do_fundo = scene->create_node<Object>();
      objeto_do_fundo->set_geometry(luz_do_fundo);
      objeto_do_fundo->set_tfm(transform_identity());
    }
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'ceu' inválido: ") + e.what());
  }

  // --- Integrador, passe e execução ---------------------------------------------------
  scene->integrator->set_seed(static_cast<int>(semente));
  // Vidros em sequência (o C3b usa): 32 rebatimentos transparentes.
  scene->integrator->set_transparent_max_bounce(32);
  // OIDN em CPU, com os passes de albedo e de normal (a cor do material: o veio da madeira não se borra).
  // Os passes são criados pelo Cycles (Film::update_passes) só com estas opções ligadas.
  scene->integrator->set_use_denoise(limpar);
  if (limpar) {
    scene->integrator->set_denoiser_type(DENOISER_OPENIMAGEDENOISE);
    scene->integrator->set_denoise_use_gpu(false);
    scene->integrator->set_use_denoise_pass_albedo(true);
    scene->integrator->set_use_denoise_pass_normal(true);
    scene->integrator->set_denoiser_prefilter(DENOISER_PREFILTER_ACCURATE);
    scene->integrator->set_denoiser_quality(DENOISER_QUALITY_HIGH);
  }
  Pass *passe = scene->create_node<Pass>();
  passe->set_name(ustring("combined"));
  passe->set_type(PASS_COMBINED);

  BufferParams buffer;
  buffer.width = largura_total;
  buffer.height = altura;
  buffer.full_width = largura_total;
  buffer.full_height = altura;

  if (!opt.silencioso) {
    std::fprintf(stderr, "axiordos-render: %zu malhas, %zu triângulos, %dx%d, %d amostras\n",
                 n_malhas, triangulos, largura, altura, amostras);
  }
  const double t_preparo = segundos_desde(t_inicio);
  const auto t_render = Relogio::now();
  sessao.reset(params_sessao, buffer);
  if (opt.andamento) iniciar_andamento(sessao.progress, limpar);
  sessao.start();
  sessao.wait();
  if (opt.andamento) parar_andamento();
  const double s_render = segundos_desde(t_render);
  if (sessao.progress.get_error()) falhar("o Cycles falhou: " + sessao.progress.get_error_message());
  if (!memoria->recebeu) falhar("o Cycles não devolveu a imagem");
  if (opt.andamento) concluir_andamento();

  // Foto 360°: tira a sobra das bordas. Daqui para a frente, tudo (não finitos, métricas, --medir,
  // EXR e PNG) vê só largura × altura.
  if (margem > 0) {
    memoria->pixels = cortar_colunas(memoria->pixels, memoria->largura, memoria->altura, margem);
    memoria->largura -= 2 * margem;
  }

  // Pixel não finito: até 0,1% dos pixels vira 0 com aviso; acima disso o render é recusado.
  size_t nao_finitos = 0;
  for (size_t i = 0; i < static_cast<size_t>(memoria->largura) * memoria->altura; i++) {
    const float *p = &memoria->pixels[i * 4];
    if (!std::isfinite(p[0]) || !std::isfinite(p[1]) || !std::isfinite(p[2])) nao_finitos++;
  }
  const size_t total_de_pixels = static_cast<size_t>(memoria->largura) * memoria->altura;
  if (nao_finitos * 1000 > total_de_pixels) {
    falhar("o render tem " + std::to_string(nao_finitos) + " pixel(s) não finitos (mais de 0,1%)");
  }
  if (nao_finitos > 0) {
    std::fprintf(stderr, "axiordos-render: aviso: %zu pixel(s) não finitos viraram 0\n", nao_finitos);
  }

  // --- Saída: linear (EXR) e com curva de tons (PNG) ----------------------------------
  const int w = memoria->largura, h = memoria->altura;
  std::vector<unsigned char> u8(static_cast<size_t>(w) * h * 3);
  std::vector<float> linear(static_cast<size_t>(w) * h * 3);
  double soma_luma = 0.0;
  std::vector<float> lumas;
  lumas.reserve(static_cast<size_t>(w) * h);
  for (int y = 0; y < h; y++) {
    const int origem = h - 1 - y;  // o Cycles entrega de baixo para cima
    for (int x = 0; x < w; x++) {
      const float *p = &memoria->pixels[(static_cast<size_t>(origem) * w + x) * 4];
      Rgb exposto{};
      for (int k = 0; k < 3; k++) {
        const float v = std::isfinite(p[k]) ? std::max(p[k], 0.0f) : 0.0f;
        exposto[k] = v;                                      // já com o fator
        linear[(static_cast<size_t>(y) * w + x) * 3 + k] = v / fator;  // cd/m²
      }
      const Rgb tom = agx(exposto);
      for (int k = 0; k < 3; k++) {
        u8[(static_cast<size_t>(y) * w + x) * 3 + k] =
            static_cast<unsigned char>(std::lround(para_srgb(tom[k]) * 255.0f));
      }
      const float luma = 0.2126f * linear[(static_cast<size_t>(y) * w + x) * 3] +
                         0.7152f * linear[(static_cast<size_t>(y) * w + x) * 3 + 1] +
                         0.0722f * linear[(static_cast<size_t>(y) * w + x) * 3 + 2];
      soma_luma += luma;
      lumas.push_back(luma);
    }
  }
  // A partir daqui a saída é gravada: com --sair-com-o-pai, o stdin não cancela mais.
  const std::unique_lock<std::mutex> trava_da_gravacao = comecar_a_gravacao(opt.sair_com_o_pai);
  g_saidas.push_back(opt.saida);
  if (!gravar(parcial_de(opt.saida), u8, nullptr, w, h, 3)) falhar("não consegui gravar " + opt.saida);
  if (!opt.exr.empty()) {
    g_saidas.push_back(opt.exr);
    if (!gravar(parcial_de(opt.exr), {}, &linear, w, h, 3)) falhar("não consegui gravar " + opt.exr);
  }

  auto percentil = [&](double q) {
    const size_t i = static_cast<size_t>(q * static_cast<double>(lumas.size() - 1));
    std::nth_element(lumas.begin(), lumas.begin() + static_cast<std::ptrdiff_t>(i), lumas.end());
    return static_cast<double>(lumas[i]);
  };
  const double luma_p05 = percentil(0.05), luma_p50 = percentil(0.50), luma_p95 = percentil(0.95);
  const double s_total = segundos_desde(t_inicio);
  // --medir: média da janela 11 x 11 em torno de cada pixel, cortada na borda, em cd/m².
  json pontos = json::array();
  for (const auto &[x, y] : opt.medir) {
    if (x >= w || y >= h) {
      falhar("--medir " + std::to_string(x) + "," + std::to_string(y) + " está fora da imagem de " +
             std::to_string(w) + "x" + std::to_string(h));
    }
    double soma[3] = {0.0, 0.0, 0.0};
    int n = 0;
    for (int yy = std::max(0, y - 5); yy <= std::min(h - 1, y + 5); yy++) {
      for (int xx = std::max(0, x - 5); xx <= std::min(w - 1, x + 5); xx++) {
        const size_t i = (static_cast<size_t>(yy) * w + xx) * 3;
        for (int k = 0; k < 3; k++) soma[k] += linear[i + k];
        n++;
      }
    }
    pontos.push_back({{"x", x},
                      {"y", y},
                      {"cd_m2", {soma[0] / n, soma[1] / n, soma[2] / n}}});
  }
  json metricas = {
      {"largura", w},
      {"altura", h},
      {"amostras", amostras},
      {"triangulos", triangulos},
      {"luminancia_media_linear", soma_luma / (static_cast<double>(w) * h)},
      {"luminancia_p05_linear", luma_p05},
      {"luminancia_p50_linear", luma_p50},
      {"luminancia_p95_linear", luma_p95},
      {"segundos_preparo", t_preparo},
      {"segundos_render", s_render},
      {"segundos_total", s_total},
      {"pontos", pontos},
      {"fator_de_exposicao", fator},
      {"limpar_ruido", limpar},
      {"memoria_pico_kb", memoria_pico_kb()},
  };
  if (!opt.metricas.empty()) {
    g_saidas.push_back(opt.metricas);
    std::ofstream arq(std::filesystem::u8path(parcial_de(opt.metricas)));
    arq << metricas.dump(2) << "\n";
    arq.close();  // o disco cheio aparece no fechamento
    if (arq.fail()) falhar("não consegui gravar " + opt.metricas);
  }
  // Tudo gravado: só agora os parciais ganham o nome final (um arquivo anterior com o mesmo nome só é trocado aqui).
  for (const std::string &destino : g_saidas) {
    std::error_code ec;
    std::filesystem::rename(std::filesystem::u8path(parcial_de(destino)), std::filesystem::u8path(destino), ec);
    if (ec) falhar("não consegui trocar para o arquivo final " + destino);
  }
  if (!opt.silencioso) std::fprintf(stderr, "axiordos-render: %s\n", metricas.dump().c_str());
  return 0;
}

int main(int argc, char **argv)
{
  // Nenhuma exceção (JSON de tipo errado, falta de memória...) pode escapar como `terminate`.
  try {
    return executar(argc, argv);
  }
  catch (const std::exception &e) {
    std::fprintf(stderr, "axiordos-render: erro: %s\n", e.what());
    return 1;
  }
}
