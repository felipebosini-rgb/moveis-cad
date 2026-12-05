// Leitor mínimo de .glb (glTF 2.0 binário) para o adaptador do Cycles.
//
// Lê só o que o Axiordos Arq escreve (crate Rust `render-cena`): malhas de triângulos com
// POSITION em float, índices de 8/16/32 bits, material PBR (cor base, metal, rugosidade) e a
// hierarquia de nós (matriz ou translação/rotação/escala). Texturas, animações, câmeras e
// luzes do glTF são ignoradas. Qualquer coisa fora disso é erro explícito, nunca silêncio.
#pragma once

#include <array>
#include <string>
#include <vector>

namespace axiordos {

struct MaterialGlb {
  std::string nome;
  // Padrões do glTF quando falta pbrMetallicRoughness: cor branca, metal 1, rugosidade 1.
  std::array<float, 4> cor_linear{1.0f, 1.0f, 1.0f, 1.0f};
  float metalico = 1.0f;
  float rugosidade = 1.0f;
};

// Uma primitiva já no espaço do mundo glTF (metros, Y para cima), com o nó aplicado.
struct MalhaGlb {
  std::string nome;
  std::vector<std::array<float, 3>> posicoes;
  std::vector<unsigned> indices;  // três por triângulo
  int material = -1;              // índice em CenaGlb::materiais, ou -1 (material padrão)
};

struct CenaGlb {
  std::vector<MaterialGlb> materiais;
  std::vector<MalhaGlb> malhas;
};

// Lê o arquivo. Em caso de erro devolve false e preenche `erro`.
bool ler_glb(const std::string &caminho, CenaGlb &saida, std::string &erro);

}  // namespace axiordos
