#include "glb.h"

#include <cmath>
#include <cstdint>
#include <cstring>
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

Mat4 matriz_do_no(const json &no)
{
  if (no.contains("matrix")) {
    const auto &m = no["matrix"];
    if (!m.is_array() || m.size() != 16) {
      throw std::runtime_error("nó com 'matrix' inválida");
    }
    Mat4 r{};
    for (int i = 0; i < 16; i++) {
      r[i] = m[i].get<float>();
    }
    return r;
  }
  float t[3] = {0, 0, 0}, s[3] = {1, 1, 1}, q[4] = {0, 0, 0, 1};
  if (no.contains("translation")) {
    for (int i = 0; i < 3; i++) t[i] = no["translation"][i].get<float>();
  }
  if (no.contains("scale")) {
    for (int i = 0; i < 3; i++) s[i] = no["scale"][i].get<float>();
  }
  if (no.contains("rotation")) {
    for (int i = 0; i < 4; i++) q[i] = no["rotation"][i].get<float>();
  }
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

struct Leitor {
  json raiz;
  const std::uint8_t *bin = nullptr;
  std::size_t bin_tamanho = 0;
  CenaGlb *saida = nullptr;

  // Devolve um ponteiro para `n` elementos de `tam` bytes do acessor, já validado.
  const std::uint8_t *dados_do_acessor(int indice, const char *tipo, int componente,
                                       std::size_t &contagem, std::size_t &passo) const
  {
    const json &acessores = raiz.at("accessors");
    if (indice < 0 || static_cast<std::size_t>(indice) >= acessores.size()) {
      throw std::runtime_error("acessor fora da lista");
    }
    const json &a = acessores[indice];
    if (a.value("type", "") != tipo || a.value("componentType", 0) != componente) {
      throw std::runtime_error("acessor com tipo não suportado");
    }
    if (a.contains("sparse")) {
      throw std::runtime_error("acessor 'sparse' não suportado");
    }
    contagem = a.at("count").get<std::size_t>();
    const json &vistas = raiz.at("bufferViews");
    const int iv = a.at("bufferView").get<int>();
    if (iv < 0 || static_cast<std::size_t>(iv) >= vistas.size()) {
      throw std::runtime_error("bufferView fora da lista");
    }
    const json &v = vistas[iv];
    if (v.value("buffer", 0) != 0) {
      throw std::runtime_error("só o buffer 0 (o trecho BIN do .glb) é suportado");
    }
    std::size_t elemento = 4;
    if (std::strcmp(tipo, "VEC3") == 0) elemento = 12;
    else if (componente == 5121) elemento = 1;
    else if (componente == 5123) elemento = 2;
    passo = v.value("byteStride", 0) ? v["byteStride"].get<std::size_t>() : elemento;
    const std::size_t inicio = v.value("byteOffset", std::size_t{0}) +
                               a.value("byteOffset", std::size_t{0});
    const std::size_t fim = inicio + (contagem ? (contagem - 1) * passo + elemento : 0);
    if (fim > bin_tamanho) {
      throw std::runtime_error("acessor ultrapassa o trecho BIN");
    }
    return bin + inicio;
  }

  void ler_primitiva(const json &prim, const std::string &nome, const Mat4 &m)
  {
    if (prim.value("mode", 4) != 4) {
      throw std::runtime_error("só triângulos (mode 4) são suportados");
    }
    MalhaGlb malha;
    malha.nome = nome;
    malha.material = prim.value("material", -1);
    if (malha.material >= static_cast<int>(saida->materiais.size())) {
      throw std::runtime_error("material fora da lista");
    }

    std::size_t n = 0, passo = 0;
    const std::uint8_t *p = dados_do_acessor(prim.at("attributes").at("POSITION").get<int>(),
                                             "VEC3", 5126, n, passo);
    malha.posicoes.resize(n);
    for (std::size_t i = 0; i < n; i++) {
      float v[3];
      std::memcpy(v, p + i * passo, sizeof(v));
      // Ponto transformado pela matriz do nó (coluna principal).
      malha.posicoes[i] = {m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12],
                           m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13],
                           m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14]};
    }

    if (prim.contains("indices")) {
      const int ia = prim["indices"].get<int>();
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
    saida->malhas.push_back(std::move(malha));
  }

  void visitar(int indice_no, const Mat4 &pai, int profundidade)
  {
    if (profundidade > 64) throw std::runtime_error("hierarquia de nós funda demais");
    const json &nos = raiz.at("nodes");
    if (indice_no < 0 || static_cast<std::size_t>(indice_no) >= nos.size()) {
      throw std::runtime_error("nó fora da lista");
    }
    const json &no = nos[indice_no];
    const Mat4 m = multiplicar(pai, matriz_do_no(no));
    if (no.contains("mesh")) {
      const json &malha = raiz.at("meshes").at(no["mesh"].get<int>());
      for (const json &prim : malha.at("primitives")) {
        ler_primitiva(prim, no.value("name", malha.value("name", "malha")), m);
      }
    }
    if (no.contains("children")) {
      for (const json &filho : no["children"]) visitar(filho.get<int>(), m, profundidade + 1);
    }
  }
};

}  // namespace

bool ler_glb(const std::string &caminho, CenaGlb &saida, std::string &erro)
{
  try {
    std::ifstream f(caminho, std::ios::binary);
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
    if (l.bin == nullptr && l.raiz.contains("accessors")) {
      erro = "o .glb não tem trecho BIN";
      return false;
    }
    if (l.raiz.contains("materials")) {
      for (const json &m : l.raiz["materials"]) {
        MaterialGlb mat;
        mat.nome = m.value("name", "material");
        if (m.contains("pbrMetallicRoughness")) {
          const json &p = m["pbrMetallicRoughness"];
          if (p.contains("baseColorFactor")) {
            for (int i = 0; i < 4; i++) mat.cor_linear[i] = p["baseColorFactor"][i].get<float>();
          }
          mat.metalico = p.value("metallicFactor", 1.0f);
          mat.rugosidade = p.value("roughnessFactor", 1.0f);
        }
        saida.materiais.push_back(mat);
      }
    }
    const json &cenas = l.raiz.at("scenes");
    const int cena = l.raiz.value("scene", 0);
    for (const json &no : cenas.at(cena).at("nodes")) {
      l.visitar(no.get<int>(), identidade(), 0);
    }
    return true;
  }
  catch (const std::exception &e) {
    erro = std::string("erro ao ler o .glb: ") + e.what();
    return false;
  }
}

}  // namespace axiordos
