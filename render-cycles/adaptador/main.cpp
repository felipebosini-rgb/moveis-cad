// axiordos-render: render externo do Axiordos Arq, sobre o Cycles (Apache-2.0).
//
// Programa separado do aplicativo: lê uma cena em JSON (formato do crate Rust `render-cena`)
// e o modelo .glb que ela aponta, renderiza na CPU e grava uma imagem PNG (e, se pedido, um
// EXR linear). Fala com o Cycles só por esta interface de linha de comando, de modo que o
// mesmo binário roda no PC do cliente e no servidor da nuvem.
//
//   axiordos-render cena.json --saida imagem.png [--exr linear.exr] [--metricas m.json]
//                             [--threads N] [--amostras N] [--exposicao EV] [--silencioso]
//
// Espaço: o JSON e o .glb estão em metros com Y para cima (glTF). Aqui tudo é convertido para
// o espaço do Cycles (Z para cima) por `para_cycles`, a única conversão do programa.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include <nlohmann/json.hpp>

#include <OpenImageIO/imageio.h>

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
#include "util/transform.h"

#include "glb.h"

using json = nlohmann::json;
using Relogio = std::chrono::steady_clock;

namespace {

constexpr unsigned VERSAO_DA_CENA = 2;

double segundos_desde(Relogio::time_point t)
{
  return std::chrono::duration<double>(Relogio::now() - t).count();
}

[[noreturn]] void falhar(const std::string &mensagem)
{
  std::fprintf(stderr, "axiordos-render: erro: %s\n", mensagem.c_str());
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
  if (texto.empty() || *fim != '\0' || !std::isfinite(v) || v < -20.0f || v > 20.0f) {
    falhar("--exposicao precisa de um número entre -20 e 20 (passos de EV)");
  }
  return v;
}

struct Opcoes {
  std::string cena, saida, exr, metricas;
  int threads = 0, amostras = 0;
  bool tem_exposicao = false;
  float exposicao_ev = 0.0f;
  bool silencioso = false;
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
    else if (!a.empty() && a[0] == '-') falhar("opção desconhecida: " + a);
    else if (o.cena.empty()) o.cena = a;
    else falhar("mais de um arquivo de cena");
  }
  if (o.cena.empty() || o.saida.empty()) {
    std::fprintf(stderr,
                 "uso: axiordos-render cena.json --saida imagem.png [--exr linear.exr] "
                 "[--metricas m.json] [--threads N] [--amostras N] [--exposicao EV] "
                 "[--silencioso]\n");
    std::exit(2);
  }
  return o;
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

// Curva de tons provisória (ACES de Narkowicz) + sRGB. A fase de produção troca isto pela
// transformação de vista do OpenColorIO (AgX), como a vista 3D.
float tom_aces(float x)
{
  const float a = 2.51f, b = 0.03f, c = 2.43f, d = 0.59f, e = 0.14f;
  return std::clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0f, 1.0f);
}

float para_srgb(float l)
{
  return l <= 0.0031308f ? 12.92f * l : 1.055f * std::pow(l, 1.0f / 2.4f) - 0.055f;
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
  saida->close();
  return ok;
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

}  // namespace

int executar(int argc, char **argv)
{
  const auto t_inicio = Relogio::now();
  const Opcoes opt = ler_argumentos(argc, argv);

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

  int largura = 0, altura = 0, amostras = 0;
  unsigned semente = 0;
  try {
    const json &s = cena.at("saida");
    largura = static_cast<int>(numero(s, "largura", 1.0f, 16384.0f));
    altura = static_cast<int>(numero(s, "altura", 1.0f, 16384.0f));
    amostras = static_cast<int>(numero(s, "amostras", 1.0f, 1.0e6f));
    semente = s.contains("semente") ? static_cast<unsigned>(numero(s, "semente", 0.0f, 4.0e9f)) : 0u;
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'saida' inválido: ") + e.what());
  }
  if (opt.amostras > 0) amostras = opt.amostras;
  if (static_cast<long long>(largura) * altura > 64'000'000LL) {
    falhar("imagem grande demais (mais de 64 milhões de pixels)");
  }
  // Falha cedo se não der para gravar a saída, em vez de depois do render inteiro.
  for (const std::string *destino : {&opt.saida, &opt.exr, &opt.metricas}) {
    if (!destino->empty() && !std::ofstream(std::filesystem::u8path(*destino), std::ios::binary | std::ios::app)) {
      falhar("não consigo gravar em " + *destino);
    }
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
  std::vector<Shader *> shaders;
  auto criar_shader = [&](const axiordos::MaterialGlb &m) {
    Shader *shader = scene->create_node<Shader>();
    auto grafo = std::make_unique<ShaderGraph>();
    PrincipledBsdfNode *bsdf = grafo->create_node<PrincipledBsdfNode>();
    if (m.textura_cor.empty()) {
      bsdf->set_base_color(make_float3(m.cor_linear[0], m.cor_linear[1], m.cor_linear[2]));
    }
    else {
      ShaderOutput *saida_cor = imagem_de_textura(grafo.get(), m.textura_cor, true)->output("Color");
      if (m.cor_linear[0] != 1.0f || m.cor_linear[1] != 1.0f || m.cor_linear[2] != 1.0f) {
        // Fator de cor do glTF: a imagem vezes o fator (mistura de multiplicação, fac 1).
        MixNode *mistura = grafo->create_node<MixNode>();
        mistura->set_mix_type(NODE_MIX_MUL);
        mistura->set_fac(1.0f);
        mistura->set_color2(make_float3(m.cor_linear[0], m.cor_linear[1], m.cor_linear[2]));
        grafo->connect(saida_cor, mistura->input("Color1"));
        saida_cor = mistura->output("Color");
      }
      grafo->connect(saida_cor, bsdf->input("Base Color"));
    }
    bsdf->set_metallic(m.metalico);
    bsdf->set_roughness(m.rugosidade);
    if (!m.textura_metal_rugosidade.empty()) {
      // glTF: verde = rugosidade, azul = metal; cada canal vezes o fator correspondente.
      ImageTextureNode *mr = imagem_de_textura(grafo.get(), m.textura_metal_rugosidade, false);
      SeparateColorNode *canais = grafo->create_node<SeparateColorNode>();
      canais->set_color_type(NODE_COMBSEP_COLOR_RGB);
      grafo->connect(mr->output("Color"), canais->input("Color"));
      MathNode *no_rugosidade = grafo->create_node<MathNode>();
      no_rugosidade->set_math_type(NODE_MATH_MULTIPLY);
      no_rugosidade->set_value2(m.rugosidade);
      grafo->connect(canais->output("Green"), no_rugosidade->input("Value1"));
      grafo->connect(no_rugosidade->output("Value"), bsdf->input("Roughness"));
      MathNode *no_metal = grafo->create_node<MathNode>();
      no_metal->set_math_type(NODE_MATH_MULTIPLY);
      no_metal->set_value2(m.metalico);
      grafo->connect(canais->output("Blue"), no_metal->input("Value1"));
      grafo->connect(no_metal->output("Value"), bsdf->input("Metallic"));
    }
    if (!m.textura_relevo.empty()) {
      // Normal map no espaço tangente (o Cycles calcula as tangentes pelo UV), força 1.
      ImageTextureNode *relevo = imagem_de_textura(grafo.get(), m.textura_relevo, false);
      NormalMapNode *normal = grafo->create_node<NormalMapNode>();
      normal->set_space(NODE_NORMAL_MAP_TANGENT);
      normal->set_strength(1.0f);
      grafo->connect(relevo->output("Color"), normal->input("Color"));
      grafo->connect(normal->output("Normal"), bsdf->input("Normal"));
    }
    grafo->connect(bsdf->output("BSDF"), grafo->output()->input("Surface"));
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
    const float fov_v = numero(c, "campo_de_visao_graus", 1.0f, 170.0f) * M_PI_F / 180.0f;
    const float aspecto = static_cast<float>(largura) / static_cast<float>(altura);
    const float fov = largura >= altura ? fov_v : 2.0f * atanf(aspecto * tanf(fov_v / 2.0f));
    camera->set_fov(fov);
    exposicao_ev = c.contains("exposicao_ev") ? numero(c, "exposicao_ev", -20.0f, 20.0f) : 0.0f;
    camera->set_full_width(largura);
    camera->set_full_height(altura);
    camera->compute_auto_viewplane();
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'camera' inválido: ") + e.what());
  }

  // --- Sol (luz direcional) e céu -----------------------------------------------------
  float3 para_o_sol = make_float3(0.0f, 0.0f, 1.0f);
  try {
    const json &s = cena.at("sol");
    para_o_sol = direcao_unitaria(s, "direcao");
    const float intensidade = numero(s, "intensidade", 0.0f, 1.0e6f);
    const float3 cor = vetor3(s, "cor");
    if (cor.x < 0.0f || cor.y < 0.0f || cor.z < 0.0f) falhar("sol: 'cor' não pode ser negativa");

    Light *luz = scene->create_node<Light>();
    luz->set_light_type(LIGHT_DISTANT);
    luz->set_angle(numero(s, "tamanho_graus", 0.0f, 20.0f) * M_PI_F / 180.0f);
    luz->set_strength(cor * intensidade);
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
    const json &c = cena.at("ceu");
    if (!c.contains("tipo") || !c["tipo"].is_string()) falhar("ceu: 'tipo' ausente ou não é texto");
    const std::string tipo = c["tipo"].get<std::string>();
    const float forca = numero(c, "intensidade", 0.0f, 1.0e6f);
    Shader *mundo = scene->default_background;
    auto grafo = std::make_unique<ShaderGraph>();
    BackgroundNode *fundo = grafo->create_node<BackgroundNode>();
    fundo->set_strength(forca);
    if (tipo == "nishita") {
      SkyTextureNode *ceu = grafo->create_node<SkyTextureNode>();
      ceu->set_sky_type(NODE_SKY_NISHITA);
      // O disco do sol já vem da luz direcional acima; o céu só dá a luz difusa.
      ceu->set_sun_disc(false);
      ceu->set_sun_elevation(asinf(std::clamp(para_o_sol.z, -1.0f, 1.0f)));
      // O céu Nishita mede o azimute a partir de +Y e no sentido de +X (testado: com atan2(y, x) o brilho
      // do céu saía 180 graus fora da luz direcional); por isso atan2(x, y).
      ceu->set_sun_rotation(atan2f(para_o_sol.x, para_o_sol.y));
      grafo->connect(ceu->output("Color"), fundo->input("Color"));
    }
    else if (tipo == "cor") {
      fundo->set_color(vetor3(c, "cor"));
    }
    else {
      falhar("tipo de céu desconhecido: " + tipo);
    }
    grafo->connect(fundo->output("Background"), grafo->output()->input("Surface"));
    mundo->set_graph(std::move(grafo));
    mundo->tag_update(scene);
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'ceu' inválido: ") + e.what());
  }

  // --- Integrador, passe e execução ---------------------------------------------------
  scene->integrator->set_seed(static_cast<int>(semente));
  scene->integrator->set_use_denoise(false);  // sem OIDN nesta prova de conceito
  Pass *passe = scene->create_node<Pass>();
  passe->set_name(ustring("combined"));
  passe->set_type(PASS_COMBINED);

  BufferParams buffer;
  buffer.width = largura;
  buffer.height = altura;
  buffer.full_width = largura;
  buffer.full_height = altura;

  if (!opt.silencioso) {
    std::fprintf(stderr, "axiordos-render: %zu malhas, %zu triângulos, %dx%d, %d amostras\n",
                 n_malhas, triangulos, largura, altura, amostras);
  }
  const double t_preparo = segundos_desde(t_inicio);
  const auto t_render = Relogio::now();
  sessao.reset(params_sessao, buffer);
  sessao.start();
  sessao.wait();
  const double s_render = segundos_desde(t_render);
  if (!memoria->recebeu) falhar("o Cycles não devolveu a imagem");

  // --- Saída: linear (EXR) e com curva de tons (PNG) ----------------------------------
  const int w = memoria->largura, h = memoria->altura;
  const float exposicao = std::pow(2.0f, opt.tem_exposicao ? opt.exposicao_ev : exposicao_ev);
  std::vector<unsigned char> u8(static_cast<size_t>(w) * h * 3);
  std::vector<float> linear(static_cast<size_t>(w) * h * 3);
  double soma_luma = 0.0;
  std::vector<float> lumas;
  lumas.reserve(static_cast<size_t>(w) * h);
  for (int y = 0; y < h; y++) {
    const int origem = h - 1 - y;  // o Cycles entrega de baixo para cima
    for (int x = 0; x < w; x++) {
      const float *p = &memoria->pixels[(static_cast<size_t>(origem) * w + x) * 4];
      for (int k = 0; k < 3; k++) {
        const float v = std::isfinite(p[k]) ? std::max(p[k], 0.0f) : 0.0f;
        linear[(static_cast<size_t>(y) * w + x) * 3 + k] = v;
        const float tom = para_srgb(tom_aces(v * exposicao));
        u8[(static_cast<size_t>(y) * w + x) * 3 + k] =
            static_cast<unsigned char>(std::lround(tom * 255.0f));
      }
      const float luma = 0.2126f * linear[(static_cast<size_t>(y) * w + x) * 3] +
                         0.7152f * linear[(static_cast<size_t>(y) * w + x) * 3 + 1] +
                         0.0722f * linear[(static_cast<size_t>(y) * w + x) * 3 + 2];
      soma_luma += luma;
      lumas.push_back(luma);
    }
  }
  if (!gravar(opt.saida, u8, nullptr, w, h, 3)) falhar("não consegui gravar " + opt.saida);
  if (!opt.exr.empty() && !gravar(opt.exr, {}, &linear, w, h, 3)) {
    falhar("não consegui gravar " + opt.exr);
  }

  auto percentil = [&](double q) {
    const size_t i = static_cast<size_t>(q * static_cast<double>(lumas.size() - 1));
    std::nth_element(lumas.begin(), lumas.begin() + static_cast<std::ptrdiff_t>(i), lumas.end());
    return static_cast<double>(lumas[i]);
  };
  const double luma_p05 = percentil(0.05), luma_p50 = percentil(0.50), luma_p95 = percentil(0.95);
  const double s_total = segundos_desde(t_inicio);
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
  };
  if (!opt.metricas.empty()) {
    std::ofstream arq(std::filesystem::u8path(opt.metricas));
    arq << metricas.dump(2) << "\n";
    if (!arq) falhar("não consegui gravar " + opt.metricas);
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
