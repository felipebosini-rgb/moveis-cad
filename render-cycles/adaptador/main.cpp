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
#include <fstream>
#include <memory>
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

constexpr unsigned VERSAO_DA_CENA = 1;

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

ccl::float3 vetor3(const json &j, const char *campo)
{
  const json &a = j.at(campo);
  if (!a.is_array() || a.size() != 3) falhar(std::string("campo '") + campo + "' precisa de 3 números");
  return ccl::make_float3(a[0].get<float>(), a[1].get<float>(), a[2].get<float>());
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
    else if (a == "--threads") o.threads = std::atoi(valor().c_str());
    else if (a == "--amostras") o.amostras = std::atoi(valor().c_str());
    else if (a == "--exposicao") {
      o.exposicao_ev = static_cast<float>(std::atof(valor().c_str()));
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

}  // namespace

int main(int argc, char **argv)
{
  const auto t_inicio = Relogio::now();
  const Opcoes opt = ler_argumentos(argc, argv);

  // --- Cena em JSON -------------------------------------------------------------------
  json cena;
  try {
    std::ifstream f(opt.cena);
    if (!f) falhar("não consegui abrir " + opt.cena);
    cena = json::parse(f);
  }
  catch (const std::exception &e) {
    falhar(std::string("JSON da cena inválido: ") + e.what());
  }
  if (cena.value("versao", 0u) != VERSAO_DA_CENA) {
    falhar("versão da cena não suportada (esperada " + std::to_string(VERSAO_DA_CENA) + ")");
  }

  std::string pasta = opt.cena;
  const size_t barra = pasta.find_last_of("/\\");
  pasta = barra == std::string::npos ? "." : pasta.substr(0, barra);
  const std::string caminho_glb = pasta + "/" + cena.at("modelo").get<std::string>();

  axiordos::CenaGlb modelo;
  {
    std::string erro;
    if (!axiordos::ler_glb(caminho_glb, modelo, erro)) falhar(erro);
  }

  int largura = 0, altura = 0, amostras = 0;
  unsigned semente = 0;
  try {
    const json &s = cena.at("saida");
    largura = s.at("largura").get<int>();
    altura = s.at("altura").get<int>();
    amostras = s.at("amostras").get<int>();
    semente = s.value("semente", 0u);
  }
  catch (const std::exception &e) {
    falhar(std::string("campo 'saida' inválido: ") + e.what());
  }
  if (opt.amostras > 0) amostras = opt.amostras;
  if (largura < 1 || altura < 1 || largura > 16384 || altura > 16384 || amostras < 1) {
    falhar("tamanho da imagem ou amostras fora do limite");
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
  std::vector<Shader *> shaders;
  auto criar_shader = [&](const std::array<float, 4> &cor, float metalico, float rugosidade) {
    Shader *shader = scene->create_node<Shader>();
    auto grafo = std::make_unique<ShaderGraph>();
    PrincipledBsdfNode *bsdf = grafo->create_node<PrincipledBsdfNode>();
    bsdf->set_base_color(make_float3(cor[0], cor[1], cor[2]));
    bsdf->set_metallic(metalico);
    bsdf->set_roughness(rugosidade);
    grafo->connect(bsdf->output("BSDF"), grafo->output()->input("Surface"));
    shader->set_graph(std::move(grafo));
    shader->tag_update(scene);
    return shader;
  };
  for (const axiordos::MaterialGlb &m : modelo.materiais) {
    shaders.push_back(criar_shader(m.cor_linear, m.metalico, m.rugosidade));
  }
  Shader *shader_padrao = criar_shader({0.8f, 0.8f, 0.8f, 1.0f}, 0.0f, 0.5f);

  // --- Geometria: uma malha por primitiva do .glb -------------------------------------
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
    triangulos += n_tri;

    Object *objeto = scene->create_node<Object>();
    objeto->set_geometry(mesh);
    objeto->set_tfm(transform_identity());
  }

  // --- Câmera -------------------------------------------------------------------------
  float exposicao_ev = 0.0f;
  try {
    const json &c = cena.at("camera");
    const float3 olho = para_cycles(vetor3(c, "olho").x, vetor3(c, "olho").y, vetor3(c, "olho").z);
    const float3 alvo = para_cycles(vetor3(c, "alvo").x, vetor3(c, "alvo").y, vetor3(c, "alvo").z);
    const float3 cima = para_cycles(vetor3(c, "cima").x, vetor3(c, "cima").y, vetor3(c, "cima").z);
    const float3 frente = normalize(alvo - olho);
    const float3 direita = normalize(cross(frente, cima));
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
    const float fov_v = c.at("campo_de_visao_graus").get<float>() * M_PI_F / 180.0f;
    const float aspecto = static_cast<float>(largura) / static_cast<float>(altura);
    const float fov = largura >= altura ? fov_v : 2.0f * atanf(aspecto * tanf(fov_v / 2.0f));
    camera->set_fov(fov);
    exposicao_ev = c.value("exposicao_ev", 0.0f);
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
    const float3 d = vetor3(s, "direcao");
    para_o_sol = normalize(para_cycles(d.x, d.y, d.z));
    const float intensidade = s.at("intensidade").get<float>();
    const float3 cor = vetor3(s, "cor");

    Light *luz = scene->create_node<Light>();
    luz->set_light_type(LIGHT_DISTANT);
    luz->set_angle(s.at("tamanho_graus").get<float>() * M_PI_F / 180.0f);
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
    const std::string tipo = c.at("tipo").get<std::string>();
    const float forca = c.at("intensidade").get<float>();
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
      ceu->set_sun_rotation(atan2f(para_o_sol.y, para_o_sol.x));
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
                 modelo.malhas.size(), triangulos, largura, altura, amostras);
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
    std::ofstream(opt.metricas) << metricas.dump(2) << "\n";
  }
  if (!opt.silencioso) std::fprintf(stderr, "axiordos-render: %s\n", metricas.dump().c_str());
  return 0;
}
