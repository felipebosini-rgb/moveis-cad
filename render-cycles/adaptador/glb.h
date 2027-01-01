// Leitor mínimo de .glb (glTF 2.0 binário) para o adaptador do Cycles.
//
// Lê só o que o Axiordos Arq escreve (crate Rust `render-cena`): malhas de triângulos com
// POSITION em float e, quando o material tem textura, TEXCOORD_0 em float; índices de 8/16/32
// bits; material PBR (cor base, metal, rugosidade) e texturas PNG de cor, de metal e rugosidade
// (canal verde e azul) e de relevo (normal, OpenGL); e a hierarquia de nós (matriz ou
// translação/rotação/escala). As imagens são PNG na pasta do .glb (nunca dentro do arquivo).
// Emissão e vidro entram só pelas extensões KHR_materials_emissive_strength e
// KHR_materials_transmission; o nó com extras.sem_sombra não projeta sombra, e o com
// extras.so_para_a_camera só aparece para a câmera, o reflexo e o vidro. Animações, câmeras e
// luzes do glTF são ignoradas. Occlusion e qualquer outra extensão são erro explícito, como o resto:
// nunca silêncio.
#pragma once

#include <array>
#include <string>
#include <vector>

namespace axiordos {

struct MaterialGlb {
  std::string nome;
  // Padrões do glTF quando falta pbrMetallicRoughness: cor branca, metal 1, rugosidade 1.
  // Com textura, o fator multiplica o canal da imagem.
  std::array<float, 4> cor_linear{1.0f, 1.0f, 1.0f, 1.0f};
  float metalico = 1.0f;
  float rugosidade = 1.0f;
  // Caminhos completos dos PNG (pasta do .glb + nome). Vazio = sem essa textura.
  std::string textura_cor;
  std::string textura_metal_rugosidade;  // verde = rugosidade, azul = metal
  std::string textura_relevo;            // normal map, espaço tangente, OpenGL
  // Emissão: cor linear (0 a 1) e luminância em cd/m². Só emite com intensidade > 0.
  std::array<float, 3> emissao{0.0f, 0.0f, 0.0f};
  float intensidade_emissao = 0.0f;
  // Vidro: transmissão de 0 a 1 (0 = opaco).
  float transmissao = 0.0f;
};

// Uma primitiva já no espaço do mundo glTF (metros, Y para cima), com o nó aplicado.
struct MalhaGlb {
  std::string nome;
  std::vector<std::array<float, 3>> posicoes;
  std::vector<std::array<float, 2>> uvs;  // vazio, ou um por vértice (TEXCOORD_0)
  std::vector<unsigned> indices;          // três por triângulo
  int material = -1;                      // índice em CenaGlb::materiais, ou -1 (material padrão)
  bool sem_sombra = false;                // nó com extras.sem_sombra: não projeta sombra
  bool so_para_a_camera = false;          // nó com extras.so_para_a_camera: só câmera, reflexo e vidro
};

struct CenaGlb {
  std::vector<MaterialGlb> materiais;
  std::vector<MalhaGlb> malhas;
};

// Lê o arquivo. Em caso de erro devolve false e preenche `erro`.
bool ler_glb(const std::string &caminho, CenaGlb &saida, std::string &erro);

}  // namespace axiordos
