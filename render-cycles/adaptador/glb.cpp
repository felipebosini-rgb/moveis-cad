#include "glb.h"

#include <cmath>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <stdexcept>

#include <nlohmann/json.hpp>

namespace axiordos {

namespace {

using json = nlohmann::json;
using Mat4 = std::array<float, 16>;  // coluna principal, como no glTF

constexpr Mat4 identidade()
{
  return {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
}

Mat4 multiplicar(const Mat4 &a, const Mat4 &b)
{
  Mat4 r{};
  for (int col = 0; col < 4; col++) {
    for (int lin = 0; lin < 4; lin++) {
      float s = 0.0f;
      for (int k = 0; k < 4; k++) {
        s += a[k * 4 + lin] * b[col * 4 + k];
      }
      r[col * 4 + lin] = s;
    }
  }
  return r;
}

// Inteiro não negativo do JSON, com teto. Tudo que vem do arquivo passa por aqui antes de virar
// aritmética de offsets: com os tetos abaixo nenhuma conta em 64 bits dá a volta.
std::uint64_t inteiro(const json &j, const char *campo, std::uint64_t maximo)
{
  const auto it = j.find(campo);
  if (it == j.end() || !it->is_number_unsigned()) {
    throw std::runtime_error(std::string("campo '") + campo + "' ausente ou não é inteiro não negativo");
  }
  const std::uint64_t v = it->get<std::uint64_t>();
  if (v > maximo) {
    throw std::runtime_error(std::string("campo '") + campo + "' grande demais");
  }
  return v;
}

std::uint64_t inteiro_ou(const json &j, const char *campo, std::uint64_t padrao, std::uint64_t maximo)
{
  return j.contains(campo) ? inteiro(j, campo, maximo) : padrao;
}

// Índice (int) de um campo do JSON, sempre conferido contra o tamanho da lista.
std::size_t indice(const json &j, const char *campo, std::size_t tamanho_da_lista)
{
  const std::uint64_t v = inteiro(j, campo, 0x7fffffff);
  if (v >= tamanho_da_lista) {
    throw std::runtime_error(std::string("'") + campo + "' aponta para fora da lista");
  }
  return static_cast<std::size_t>(v);
}

// Array de exatamente `n` números finitos.
template<std::size_t N> std::array<float, N> numeros(const json &j, const char *campo)
{
  const json &a = j.at(campo);
  if (!a.is_array() || a.size() != N) {
    throw std::runtime_error(std::string("'") + campo + "' precisa ser um array de " + std::to_string(N) + " números");
  }
  std::array<float, N> r{};
  for (std::size_t i = 0; i < N; i++) {
    if (!a[i].is_number()) {
      throw std::runtime_error(std::string("'") + campo + "' tem valor que não é número");
    }
    r[i] = a[i].get<float>();
    if (!std::isfinite(r[i])) {
      throw std::runtime_error(std::string("'") + campo + "' tem valor não finito");
    }
  }
  return r;
}

float numero(const json &j, const char *campo)
{
  const json &v = j.at(campo);
  if (!v.is_number() || !std::isfinite(v.get<float>())) {
    throw std::runtime_error(std::string("'") + campo + "' precisa ser um número finito");
  }
  return v.get<float>();
}

Mat4 matriz_do_no(const json &no)
{
  if (no.contains("matrix")) {
    return numeros<16>(no, "matrix");
  }
  std::array<float, 3> t{0, 0, 0}, s{1, 1, 1};
  std::array<float, 4> q{0, 0, 0, 1};
  if (no.contains("translation")) t = numeros<3>(no, "translation");
  if (no.contains("scale")) s = numeros<3>(no, "scale");
  if (no.contains("rotation")) q = numeros<4>(no, "rotation");
  const float x = q[0], y = q[1], z = q[2], w = q[3];
  Mat4 r = identidade();
  r[0] = (1 - 2 * (y * y + z * z)) * s[0];
  r[1] = (2 * (x * y + z * w)) * s[0];
  r[2] = (2 * (x * z - y * w)) * s[0];
  r[4] = (2 * (x * y - z * w)) * s[1];
  r[5] = (1 - 2 * (x * x + z * z)) * s[1];
  r[6] = (2 * (y * z + x * w)) * s[1];
  r[8] = (2 * (x * z + y * w)) * s[2];
  r[9] = (2 * (y * z - x * w)) * s[2];
  r[10] = (1 - 2 * (x * x + y * y)) * s[2];
  r[12] = t[0];
  r[13] = t[1];
  r[14] = t[2];
  return r;
}

// Nome de imagem aceito: 1 a 128 letras, números, `_` ou `-`, mais `.png` no fim, sem pasta. Isso barra
// `..`, caminho absoluto, `data:` e endereço de rede.
bool nome_de_png_valido(const std::string &nome)
{
  const std::string fim = ".png";
  if (nome.size() <= fim.size() || nome.size() > 128 + fim.size()) return false;
  if (nome.compare(nome.size() - fim.size(), fim.size(), fim) != 0) return false;
  for (std::size_t i = 0; i + fim.size() < nome.size(); i++) {
    const char c = nome[i];
    const bool letra_ou_digito = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9');
    if (!letra_ou_digito && c != '_' && c != '-') return false;
  }
  return true;
}

// Caminho do PNG de uma textura do material (textureInfo). `pasta` é a pasta do .glb com a barra no
// fim. Confere o índice, a fonte (só `uri`), o sampler (repetir) e, se for normal, a escala 1.
std::string caminho_da_textura(const json &raiz, const json &info, const std::string &pasta, bool normal)
{
  static const json vazio = json::array();
  if (info.contains("texCoord") && inteiro(info, "texCoord", 0x7fffffff) != 0) {
    throw std::runtime_error("textura com 'texCoord' diferente de 0 não é suportada");
  }
  if (normal && info.contains("scale") && numero(info, "scale") != 1.0f) {
    throw std::runtime_error("normalTexture com 'scale' diferente de 1 não é suportado");
  }
  const json &texturas = raiz.contains("textures") ? raiz["textures"] : vazio;
  const json &textura = texturas.at(indice(info, "index", texturas.size()));

  const json &imagens = raiz.contains("images") ? raiz["images"] : vazio;
  const json &imagem = imagens.at(indice(textura, "source", imagens.size()));
  if (textura.contains("sampler")) {
    const json &amostradores = raiz.contains("samplers") ? raiz["samplers"] : vazio;
    const json &amostrador = amostradores.at(indice(textura, "sampler", amostradores.size()));
    for (const char *eixo : {"wrapS", "wrapT"}) {
      if (amostrador.contains(eixo) && inteiro(amostrador, eixo, 0x7fffffff) != 10497) {
        throw std::runtime_error("sampler com wrap diferente de repetir (10497) não é suportado");
      }
    }
  }

  if (imagem.contains("bufferView")) {
    throw std::runtime_error("imagem dentro do .glb (bufferView) não é suportada: use um PNG na pasta do .glb");
  }
  if (!imagem.contains("uri") || !imagem["uri"].is_string()) {
    throw std::runtime_error("imagem sem 'uri' de texto");
  }
  const std::string nome = imagem["uri"].get<std::string>();
  if (!nome_de_png_valido(nome)) {
    throw std::runtime_error("nome de imagem inválido: use 1 a 128 letras, números, _ ou - e .png, sem pasta");
  }
  return pasta + nome;
}

bool tem_textura(const MaterialGlb &m)
{
  return !m.textura_cor.empty() || !m.textura_metal_rugosidade.empty() || !m.textura_relevo.empty();
}

struct Leitor {
  json raiz;
  const std::uint8_t *bin = nullptr;
  std::size_t bin_tamanho = 0;
  CenaGlb *saida = nullptr;

  // Devolve um ponteiro para `contagem` elementos do acessor, já validado: o acessor inteiro cabe
  // na bufferView e a bufferView cabe no trecho BIN. Os tetos (contagem <= 2^28, passo <= 252)
  // garantem que as contas em 64 bits não dão a volta.
  const std::uint8_t *dados_do_acessor(std::size_t iacessor, const char *tipo, int componente,
                                       std::size_t &contagem, std::size_t &passo) const
  {
    const json &a = raiz.at("accessors").at(iacessor);
    if (a.value("type", std::string()) != tipo || a.value("componentType", 0) != componente) {
      throw std::runtime_error("acessor com tipo não suportado");
    }
    if (a.contains("sparse")) {
      throw std::runtime_error("acessor 'sparse' não suportado");
    }
    contagem = static_cast<std::size_t>(inteiro(a, "count", std::uint64_t{1} << 28));
    const json &vistas = raiz.at("bufferViews");
    const json &v = vistas.at(indice(a, "bufferView", vistas.size()));
    if (inteiro_ou(v, "buffer", 0, 0) != 0) {
      throw std::runtime_error("só o buffer 0 (o trecho BIN do .glb) é suportado");
    }
    std::uint64_t elemento = 4;
    if (std::strcmp(tipo, "VEC2") == 0) elemento = 8;
    else if (std::strcmp(tipo, "VEC3") == 0) elemento = 12;
    else if (componente == 5121) elemento = 1;
    else if (componente == 5123) elemento = 2;
    const std::uint64_t stride = inteiro_ou(v, "byteStride", 0, 252);
    if (stride != 0 && (stride < elemento || stride % 4 != 0)) {
      throw std::runtime_error("byteStride inválido");
    }
    const std::uint64_t p = stride ? stride : elemento;
    const std::uint64_t vista_ini = inteiro_ou(v, "byteOffset", 0, bin_tamanho);
    const std::uint64_t vista_tam = inteiro(v, "byteLength", bin_tamanho);
    if (vista_ini + vista_tam > bin_tamanho) {
      throw std::runtime_error("bufferView ultrapassa o trecho BIN");
    }
    const std::uint64_t acessor_ini = inteiro_ou(a, "byteOffset", 0, bin_tamanho);
    const std::uint64_t precisa = contagem ? (contagem - 1) * p + elemento : 0;
    if (acessor_ini + precisa > vista_tam) {
      throw std::runtime_error("acessor ultrapassa a bufferView");
    }
    passo = static_cast<std::size_t>(p);
    return bin + vista_ini + acessor_ini;
  }

  void ler_primitiva(const json &prim, const std::string &nome, const Mat4 &m, bool sem_sombra,
                     bool so_para_a_camera)
  {
    if (prim.value("mode", 4) != 4) {
      throw std::runtime_error("só triângulos (mode 4) são suportados");
    }
    MalhaGlb malha;
    malha.nome = nome;
    malha.sem_sombra = sem_sombra;
    malha.so_para_a_camera = so_para_a_camera;
    if (prim.contains("material")) {
      malha.material = static_cast<int>(indice(prim, "material", saida->materiais.size()));
    }

    const std::size_t n_acessores = raiz.at("accessors").size();
    std::size_t n = 0, passo = 0;
    const std::uint8_t *p = dados_do_acessor(
        indice(prim.at("attributes"), "POSITION", n_acessores), "VEC3", 5126, n, passo);
    malha.posicoes.resize(n);
    for (std::size_t i = 0; i < n; i++) {
      float v[3];
      std::memcpy(v, p + i * passo, sizeof(v));
      // Ponto transformado pela matriz do nó (coluna principal).
      malha.posicoes[i] = {m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12],
                           m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13],
                           m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14]};
      for (float c : malha.posicoes[i]) {
        if (!std::isfinite(c)) throw std::runtime_error("vértice com coordenada não finita");
      }
    }

    // TEXCOORD_0 (UV): VEC2 de float, um por vértice, na mesma contagem de POSITION.
    const json &atributos = prim.at("attributes");
    if (atributos.contains("TEXCOORD_0")) {
      const std::size_t iuv = indice(atributos, "TEXCOORD_0", n_acessores);
      const json &acessor_uv = raiz.at("accessors").at(iuv);
      if (acessor_uv.value("type", std::string()) != "VEC2" || acessor_uv.value("componentType", 0) != 5126) {
        throw std::runtime_error("TEXCOORD_0 precisa ser VEC2 de float (componentType 5126)");
      }
      std::size_t nuv = 0, puv = 0;
      const std::uint8_t *q = dados_do_acessor(iuv, "VEC2", 5126, nuv, puv);
      if (nuv != n) throw std::runtime_error("TEXCOORD_0 tem contagem diferente de POSITION");
      malha.uvs.resize(n);
      for (std::size_t i = 0; i < n; i++) {
        float uv[2];
        std::memcpy(uv, q + i * puv, sizeof(uv));
        if (!std::isfinite(uv[0]) || !std::isfinite(uv[1])) {
          throw std::runtime_error("TEXCOORD_0 com valor não finito");
        }
        malha.uvs[i] = {uv[0], uv[1]};
      }
    }
    if (malha.material >= 0 && malha.uvs.empty() &&
        tem_textura(saida->materiais[static_cast<std::size_t>(malha.material)])) {
      throw std::runtime_error("primitiva com material de textura, mas sem TEXCOORD_0");
    }

    if (prim.contains("indices")) {
      const std::size_t ia = indice(prim, "indices", n_acessores);
      const int comp = raiz.at("accessors").at(ia).value("componentType", 0);
      if (comp != 5121 && comp != 5123 && comp != 5125) {
        throw std::runtime_error("índices com tipo não suportado");
      }
      std::size_t ni = 0, pi = 0;
      const std::uint8_t *d = dados_do_acessor(ia, "SCALAR", comp, ni, pi);
      malha.indices.resize(ni);
      for (std::size_t i = 0; i < ni; i++) {
        if (comp == 5121) {
          malha.indices[i] = d[i * pi];
        }
        else if (comp == 5123) {
          std::uint16_t v;
          std::memcpy(&v, d + i * pi, 2);
          malha.indices[i] = v;
        }
        else {
          std::uint32_t v;
          std::memcpy(&v, d + i * pi, 4);
          malha.indices[i] = v;
        }
      }
    }
    else {
      malha.indices.resize(n);
      for (std::size_t i = 0; i < n; i++) malha.indices[i] = static_cast<unsigned>(i);
    }
    if (malha.indices.size() % 3 != 0) {
      throw std::runtime_error("número de índices não é múltiplo de 3");
    }
    for (unsigned i : malha.indices) {
      if (i >= n) throw std::runtime_error("índice de vértice fora da malha");
    }
    // Inverte o sentido dos triângulos se a matriz espelha (determinante negativo).
    const float det = m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) +
                      m[8] * (m[1] * m[6] - m[5] * m[2]);
    if (det < 0.0f) {
      for (std::size_t i = 0; i + 2 < malha.indices.size(); i += 3) {
        std::swap(malha.indices[i + 1], malha.indices[i + 2]);
      }
    }
    triangulos_total += malha.indices.size() / 3;
    if (triangulos_total > LIMITE_TRIANGULOS || saida->malhas.size() >= LIMITE_MALHAS) {
      throw std::runtime_error("cena grande demais para esta versão do leitor");
    }
    saida->malhas.push_back(std::move(malha));
  }

  // O glTF exige que os nós formem uma árvore: um nó visitado duas vezes (ciclo ou filho repetido)
  // é erro. Sem isso, N nós com `children: [i+1, i+1]` dariam 2^N visitas.
  std::vector<bool> visitado;
  std::size_t triangulos_total = 0;
  static constexpr std::size_t LIMITE_TRIANGULOS = 50'000'000;
  static constexpr std::size_t LIMITE_MALHAS = 200'000;

  void visitar(std::size_t indice_no, const Mat4 &pai, int profundidade)
  {
    if (profundidade > 64) throw std::runtime_error("hierarquia de nós funda demais");
    const json &nos = raiz.at("nodes");
    if (indice_no >= nos.size()) throw std::runtime_error("nó fora da lista");
    if (visitado.size() != nos.size()) visitado.assign(nos.size(), false);
    if (visitado[indice_no]) {
      throw std::runtime_error("nó usado duas vezes (o glTF exige uma árvore de nós)");
    }
    visitado[indice_no] = true;
    const json &no = nos[indice_no];
    const Mat4 m = multiplicar(pai, matriz_do_no(no));
    if (no.contains("mesh")) {
      const json &lista = raiz.at("meshes");
      const json &malha = lista.at(indice(no, "mesh", lista.size()));
      const bool sem_sombra = no.contains("extras") && no["extras"].value("sem_sombra", false);
      const bool so_para_a_camera = no.contains("extras") && no["extras"].value("so_para_a_camera", false);
      for (const json &prim : malha.at("primitives")) {
        ler_primitiva(prim, no.value("name", malha.value("name", std::string("malha"))), m, sem_sombra,
                      so_para_a_camera);
      }
    }
    if (no.contains("children")) {
      for (const json &filho : no["children"]) {
        if (!filho.is_number_unsigned()) throw std::runtime_error("filho do nó inválido");
        visitar(filho.get<std::size_t>(), m, profundidade + 1);
      }
    }
  }
};

}  // namespace

bool ler_glb(const std::string &caminho, CenaGlb &saida, std::string &erro)
{
  try {
    std::ifstream f(std::filesystem::u8path(caminho), std::ios::binary);
    if (!f) {
      erro = "não consegui abrir " + caminho;
      return false;
    }
    const std::vector<std::uint8_t> arq((std::istreambuf_iterator<char>(f)),
                                        std::istreambuf_iterator<char>());
    if (arq.size() < 20 || std::memcmp(arq.data(), "glTF", 4) != 0) {
      erro = "não é um .glb (falta o cabeçalho glTF)";
      return false;
    }
    std::uint32_t versao, total;
    std::memcpy(&versao, arq.data() + 4, 4);
    std::memcpy(&total, arq.data() + 8, 4);
    if (versao != 2 || total > arq.size()) {
      erro = "versão do .glb não suportada ou arquivo cortado";
      return false;
    }
    Leitor l;
    l.saida = &saida;
    bool achou_json = false;
    std::size_t pos = 12;
    while (pos + 8 <= total) {
      std::uint32_t tam, tipo;
      std::memcpy(&tam, arq.data() + pos, 4);
      std::memcpy(&tipo, arq.data() + pos + 4, 4);
      pos += 8;
      if (pos + tam > total) {
        erro = "trecho do .glb ultrapassa o arquivo";
        return false;
      }
      if (tipo == 0x4E4F534A) {  // "JSON"
        l.raiz = json::parse(arq.begin() + pos, arq.begin() + pos + tam);
        achou_json = true;
      }
      else if (tipo == 0x004E4942) {  // "BIN\0"
        l.bin = arq.data() + pos;
        l.bin_tamanho = tam;
      }
      pos += tam;
    }
    if (!achou_json) {
      erro = "o .glb não tem trecho JSON";
      return false;
    }
    if (l.raiz.contains("extensionsRequired") && !l.raiz["extensionsRequired"].empty()) {
      erro = "o .glb exige extensões do glTF, que não são suportadas";
      return false;
    }
    // Só as duas extensões que o Axiordos Arq usa; qualquer outra é erro explícito.
    if (l.raiz.contains("extensionsUsed")) {
      for (const json &e : l.raiz["extensionsUsed"]) {
        const std::string nome = e.get<std::string>();
        if (nome != "KHR_materials_emissive_strength" && nome != "KHR_materials_transmission") {
          erro = "extensão do glTF não suportada: " + nome;
          return false;
        }
      }
    }
    if (l.bin == nullptr && l.raiz.contains("accessors")) {
      erro = "o .glb não tem trecho BIN";
      return false;
    }
    if (l.raiz.contains("buffers")) {
      for (const json &b : l.raiz["buffers"]) {
        if (b.contains("uri")) {
          erro = "buffers externos (uri) não são suportados: só o trecho BIN do .glb";
          return false;
        }
      }
    }
    // Pasta do .glb, com a barra no fim: as texturas são `pasta + nome.png`. Sem pasta, "./".
    const std::size_t barra = caminho.find_last_of("/\\");
    const std::string pasta = barra == std::string::npos ? std::string("./") : caminho.substr(0, barra + 1);
    if (l.raiz.contains("materials")) {
      for (const json &m : l.raiz["materials"]) {
        MaterialGlb mat;
        mat.nome = m.value("name", std::string("material"));
        for (const char *textura : {"occlusionTexture", "emissiveTexture"}) {
          if (m.contains(textura)) {
            erro = std::string("material com '") + textura + "': texturas ainda não são suportadas";
            return false;
          }
        }
        if (m.contains("normalTexture")) {
          mat.textura_relevo = caminho_da_textura(l.raiz, m["normalTexture"], pasta, true);
        }
        if (m.contains("pbrMetallicRoughness")) {
          const json &p = m["pbrMetallicRoughness"];
          if (p.contains("baseColorTexture")) {
            mat.textura_cor = caminho_da_textura(l.raiz, p["baseColorTexture"], pasta, false);
          }
          if (p.contains("metallicRoughnessTexture")) {
            mat.textura_metal_rugosidade = caminho_da_textura(l.raiz, p["metallicRoughnessTexture"], pasta, false);
          }
          if (p.contains("baseColorFactor")) mat.cor_linear = numeros<4>(p, "baseColorFactor");
          if (p.contains("metallicFactor")) mat.metalico = numero(p, "metallicFactor");
          if (p.contains("roughnessFactor")) mat.rugosidade = numero(p, "roughnessFactor");
        }
        if (m.contains("emissiveFactor")) {
          mat.emissao = numeros<3>(m, "emissiveFactor");
          for (float c : mat.emissao) {
            if (c < 0.0f || c > 1.0f) throw std::runtime_error("'emissiveFactor' fora de 0 a 1");
          }
          if (!m.contains("extensions") || !m["extensions"].contains("KHR_materials_emissive_strength")) {
            throw std::runtime_error("'emissiveFactor' sem KHR_materials_emissive_strength");
          }
        }
        if (m.contains("extensions")) {
          const json &ext = m["extensions"];
          if (ext.contains("KHR_materials_emissive_strength")) {
            const float s = numero(ext["KHR_materials_emissive_strength"], "emissiveStrength");
            if (s < 0.0f || s > 1.0e7f) throw std::runtime_error("'emissiveStrength' fora de 0 a 1e7");
            mat.intensidade_emissao = s;
          }
          if (ext.contains("KHR_materials_transmission")) {
            const float t = numero(ext["KHR_materials_transmission"], "transmissionFactor");
            if (t < 0.0f || t > 1.0f) throw std::runtime_error("'transmissionFactor' fora de 0 a 1");
            mat.transmissao = t;
          }
          for (const auto &item : ext.items()) {
            if (item.key() != "KHR_materials_emissive_strength" && item.key() != "KHR_materials_transmission") {
              throw std::runtime_error("extensão de material desconhecida: " + item.key());
            }
          }
        }
        saida.materiais.push_back(mat);
      }
    }
    const json &cenas = l.raiz.at("scenes");
    const json &cena = cenas.at(l.raiz.contains("scene") ? indice(l.raiz, "scene", cenas.size()) : 0);
    for (const json &no : cena.at("nodes")) {
      if (!no.is_number_unsigned()) throw std::runtime_error("nó da cena inválido");
      l.visitar(no.get<std::size_t>(), identidade(), 0);
    }
    return true;
  }
  catch (const std::exception &e) {
    erro = std::string("erro ao ler o .glb: ") + e.what();
    return false;
  }
}

}  // namespace axiordos
