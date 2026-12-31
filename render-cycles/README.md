# render-cycles: prova de conceito do Cycles como motor da foto final

Programa separado (`axiordos-render`) que renderiza a cena do Axiordos Arq com o
[Cycles](https://projects.blender.org/blender/cycles) (Apache-2.0), fase C do render.
O aplicativo (Rust) não carrega o Cycles: ele grava uma cena (JSON + `.glb`) e chama o programa.
Especificação, medições e decisões: [`docs/especificacoes/2026-12-05-cycles-prova-de-conceito.md`](../docs/especificacoes/2026-12-05-cycles-prova-de-conceito.md).

```
crates/render-cena/        Rust: gera cena.json + modelo.glb (cozinha de teste, prova de lateralidade)
render-cycles/
  adaptador/               C++: main.cpp (cena -> Cycles -> PNG/EXR) e glb.cpp (leitor de .glb)
  patches/                 2 patches sobre o Cycles v4.5.0 (ver abaixo)
  scripts/                 construir_linux.sh, construir_windows.ps1, empacotar_linux.sh,
                           confere_imagem.py, licencas_linux.py, licencas_vcpkg.py,
                           teste_scripts.py (testes dos dois scripts de conferência e licença do Windows)
  windows/vcpkg.json       dependências no Windows, versões presas
  windows/triplets/        tríade x64-windows-release do Windows (Embree só até AVX2)
.github/workflows/cycles.yml   CI: Linux (completo), Windows (com a opção `windows`) e comparação
```

## Uso

```bash
# 1. compilar (Ubuntu 24.04; os pacotes apt estão no cabeçalho do script)
render-cycles/scripts/construir_linux.sh

# 2. gerar a cena de teste (JSON + glb) e renderizar
cargo run --release -p render-cena --bin axiordos-cena -- saida 1280 720 64
render-cycles/build/cycles/build/bin/axiordos-render saida/cozinha.json --saida saida/cozinha.png \
    --exr saida/cozinha.exr --metricas saida/metricas.json

# 3. conferir (as provas de lateralidade e de céu também; ver .github/workflows/cycles.yml)
python3 -I render-cycles/scripts/confere_imagem.py cozinha saida/cozinha.png

# 4. Linux x Windows (o job `comparar` do CI faz isto): média, pixels e pior bloco 16x16 dentro dos limites
python3 -I render-cycles/scripts/confere_imagem.py comparar cycles-linux/cozinha.png cycles-windows/cozinha.png

# 5. testes dos scripts de conferência e de licença (só biblioteca padrão)
python3 render-cycles/scripts/teste_scripts.py
```

Opções do `axiordos-render`: `--saida` (PNG, obrigatória), `--exr` (linear), `--metricas` (JSON com
tempos e luminância), `--threads`, `--amostras`, `--exposicao` (EV, sobrepõe a da câmera), `--silencioso`.

## Formato da cena (versão 2)

Tudo em **metros com Y para cima** (glTF), o mesmo espaço do `.glb`; o programa converte do
espaço dele (mm, Z para cima) por `render_cena::para_gltf`, e o `axiordos-render` converte
para o do Cycles em um único ponto (`para_cycles`). Campos: `versao`, `modelo` (caminho do `.glb`,
relativo ao JSON), `saida` (`largura`, `altura`, `amostras`, `semente`), `camera` (`olho`, `alvo`,
`cima`, `campo_de_visao_graus` vertical, `exposicao_ev`), `sol` (`direcao` para o sol, `intensidade`
em W/m², `tamanho_graus`, `cor`), `ceu` (`tipo` `"nishita"` ou `"cor"`, `intensidade`, `cor`).
Versão diferente de 2 é recusada: a versão 1 de antes não abre mais.

O `.glb` leva triângulos com material PBR (cor base linear, metal, rugosidade). Com textura, leva também
`TEXCOORD_0` (VEC2 de float, um por vértice) e os PNG na pasta do `.glb`: cor (`baseColorTexture`, sRGB,
vezes o fator), metal e rugosidade (`metallicRoughnessTexture`: verde = rugosidade, azul = metal, cada um
vezes o fator) e relevo (`normalTexture`, OpenGL, espaço tangente, escala 1). Cada PNG é aberto e lido
inteiro antes do render: 8 bits, 3 ou 4 canais, de 1 a 8192 de lado. O nome tem de ser de 1 a 128 letras,
números, `_` ou `-` mais `.png`, sem pasta; o sampler tem de repetir (wrap 10497) e `texCoord` é 0. Fora
disso, o leitor recusa com erro explícito (`occlusionTexture`, `emissiveTexture`, imagem dentro do `.glb`,
extensões obrigatórias, `sparse`, buffers externos, nós usados duas vezes...).
Todo número do arquivo (offsets, strides, contagens, índices) passa por limites antes da conta.

## Cena de texturas

`axiordos-cena saida --texturas` grava `texturas.json` e `texturas.glb` (com as PNG `cor_*` e `rel_*`):
três placas, câmera a 2 m, 40 graus, 640x360, exposição −3 EV. As placas 1 e 2 são de 400 mm: a 1 tem
quatro cores puras (vermelha, verde, azul, amarela); a 2 é cinza, com relevo de 35 graus e sol da direita e de
cima. A placa 3 é de metal (300 mm, inclinada para refletir o sol), com rugosidade 0,3 na metade esquerda e 0,9
na direita. `confere_imagem.py texturas` mede as faixas com os valores medidos (±8 por canal).
`axiordos-cena saida 1280 720 64 --projeto-exemplo` grava um projeto com cor, rugosidade e relevo.
A foto final do projeto sai em −2,0 EV e tem portas com textura visível e piso com juntas: `confere_imagem.py projeto saida/projeto.png` confere as duas portas e o piso, em pontos fixos.
`teste_leitor.py CAMINHO_DO_BINARIO` gera um .glb e um PNG mínimos, estraga cada um de dez jeitos e exige que o leitor recuse todos com código 1 e mensagem; o caso certo tem de dar 0.

```bash
render-cycles/build/cycles/build/bin/axiordos-render saida/texturas.json --saida saida/texturas.png
python3 -I render-cycles/scripts/confere_imagem.py texturas saida/texturas.png
```

`confere_imagem.py texturas` mede uma janela de 21x21 no centro de cada ponto e reprova se a imagem não
for 640x360, se as cores da placa 1 não estiverem nos quadrantes certos (espelhada ou de cabeça para baixo
reprova) ou se o relevo da placa 2 estiver invertido. Os números medidos são impressos.

## Patches sobre o Cycles v4.5.0

- `0001-ocio-2-1-const.patch`: tira dois `const` de `PackedImageDesc` em `src/scene/colorspace.cpp`
  (o OpenColorIO 2.1 do Ubuntu 24.04 não aceita o `const`; em OCIO novo o patch é inofensivo).
- `0002-adicionar-axiordos-render.patch`: 3 linhas em `src/app/CMakeLists.txt` que incluem
  `adaptador/` no build quando se passa `-DAXIORDOS_ADAPTADOR_DIR=...`. Assim o adaptador usa as mesmas
  bibliotecas e opções do Cycles, sem copiar a lista de dependências.

## Licenças

`scripts/licencas_linux.py` (Linux; precisa de `--dir-proprio` com a pasta das bibliotecas compiladas por nós)
e `scripts/licencas_vcpkg.py` (Windows) geram o relatório e falham se houver GPL/AGPL ou licença que não dê para
reconhecer (é triagem, não parecer jurídico). O `licencas_vcpkg.py` reprova também a LGPL, a licença declarada fora
da lista de `ACEITAS` (no `vcpkg.spdx.json`, com ` AND ` e ` OR `), a licença não declarada e a porta sem `copyright`.
Duas exceções, cada uma pela frase do texto: `zstd` (licença dupla: usamos a BSD) e `embree` (conferida pelo texto). **Achado importante:** o `libtiff` do Ubuntu carrega o `libjbig0`
(JBIG-KIT, GPL-2+). Por isso o script de build compila o próprio libtiff (sem JBIG, LZMA, ZSTD, WebP,
LERC) e uma OpenImageIO mínima (o pacote do Ubuntu puxa 262 bibliotecas, entre elas ffmpeg e GDAL).
Nunca distribuir o binário feito com o `libopenimageio-dev` do Ubuntu.
