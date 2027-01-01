# Prova de conceito: Cycles como motor da foto final (fase C, etapa 1)

Data: 2026-12-05. Decisão de origem: o Felipe aprovou, em 2026-12-05, que a foto final (fases C e D do
render) sai do Cycles standalone (Apache-2.0) como **programa separado**, com um adaptador pequeno em C++
(exceção à regra do Rust); as fases A e B seguem em Rust. Esta etapa é só a prova de conceito.

**Critério para seguir (do coordenador): imagem correta e nenhuma GPL.**
Resultado no Linux: **atendido**. No Windows: **atendido em 31/12/2026** (ver [Resultados medidos (Windows, 31/12/2026)](#resultados-medidos-windows-31122026)).

## O que foi feito

1. `crates/render-cena` (Rust, sem dependência nova): exporta a cozinha de teste (o projeto de exemplo do
   editor mais piso e duas paredes) para `cozinha.json` + `cozinha.glb`. Também gera uma cena mínima de
   lateralidade (caixa vermelha à direita, azul à esquerda) que pega imagem espelhada.
2. `render-cycles/adaptador` (C++): `axiordos-render cena.json --saida imagem.png`. Lê o JSON e o `.glb`,
   monta a cena no Cycles (malhas, materiais Principled BSDF, câmera, sol como luz direcional, céu Nishita ou
   cor), renderiza na CPU e grava PNG (com curva de tons provisória) e, se pedido, EXR linear.
3. Build do Cycles v4.5.0 (Blender 4.5 LTS) do zero por script, com 2 patches pequenos sobre o Cycles.
4. Conferências automáticas (`confere_imagem.py`) e auditoria de licenças (`licencas_linux.py`).
5. Workflow `.github/workflows/cycles.yml`: Linux completo; Windows e a comparação com o Linux rodam com a opção `windows`.

## Resultados medidos (Linux, container de 4 vCPU Intel Xeon 2,1 GHz com AVX2, sem GPU)

| Item | Valor |
|---|---|
| Cozinha 1280x720, 64 amostras, sem denoiser | 27,3 s de relógio, 121 MB de RAM |
| Cozinha 1920x1080, 128 amostras, sem denoiser | 122,4 s, 195 MB de RAM |
| Preparo da cena (ler JSON, .glb, montar) | 2 ms (252 triângulos) |
| Pasta distribuível Linux (binário + 20 bibliotecas) | **72 MB** (binário 6,3 MB; libs 66 MB, das quais embree 40 MB, OpenImageIO 13 MB, OpenColorIO 6 MB) |
| Build do zero (libtiff + OpenImageIO + Cycles), 4 núcleos | cerca de 5 minutos (medido: 4 min 40 s) |

Leitura: o tempo é de CPU fraca e **sem denoiser**; a imagem de 128 amostras ainda tem grão leve (visível
nas sombras e nas paredes). Com OIDN (próxima etapa) dá para baixar as amostras. O alvo da fase C de
"foto fiel sem IA" em máquina comum precisa de GPU ou de nuvem; isto confirma o desenho do parecer
(mesmo binário no PC e no servidor). Estimativa antiga do parecer para o pacote (150 a 600 MB) era com GPU
(CUDA, OptiX, HIP, Metal, oneAPI); o pacote CPU é bem menor.

Imagens e relatórios: `/mnt/project-files/render-cycles/` (cozinha 720p e 1080p, lateralidade, métricas,
licenças).

## Resultados medidos (Windows, 31/12/2026)

Run 53018310925 (commit e818654, 31/12/2026): job `windows` do `.github/workflows/cycles.yml` com Windows, Linux e comparação verdes.

| Item | Valor |
|---|---|
| Cozinha 1280x720, 64 amostras, runner `windows-2022` do GitHub, sem placa de vídeo: tempo de render | 30,5 s |
| Mesma cena no run anterior 53004758146: Windows | 58,5 s |
| Mesma cena no run anterior 53004758146: Linux | 42,9 s |
| Linux x Windows: diferença média (0 a 255) | 0,000 |
| Linux x Windows: pixels acima do limiar 24 | nenhum |
| Linux x Windows: pior bloco 16x16, cozinha | 0,012 |
| Linux x Windows: pior bloco 16x16, lateralidade | 0,004 |
| Pacote do Windows (.exe e .dll, sem o runtime do Visual C++) | 47,4 MB |
| Pacote do Linux | 72 MB |
| Compilação no Windows, primeira vez (Embree: 55 min no MSVC) | cerca de 1 h 30 |
| Compilação no Windows, com cache do vcpkg (job todo) | 17 min |

Leitura: o tempo do runner varia de um run para outro (no run anterior, a mesma cena levou 58,5 s no Windows
e 42,9 s no Linux), então não serve para comparar sistemas. A comparação de imagem é que vale: sem pixel
acima do limiar. Licenças: nenhuma biblioteca usada sob GPL, LGPL ou AGPL; a zstd é dupla (BSD ou GPL), e
usamos a BSD.

## Licenças

- Código do Cycles (varredura SPDX de `src/` e `third_party/`): Apache-2.0 (683 arquivos), BSD-3-Clause (62),
  Zlib (2), MIT (1). Nenhuma GPL.
- Bibliotecas que o binário carrega (26 no `ldd`, 20 na pasta distribuível): OpenImageIO (BSD-3), OpenColorIO
  (BSD-3), OpenEXR e Imath (BSD-3), Embree (Apache-2.0), oneTBB (Apache-2.0), Boost (BSL-1.0), libpng, libjpeg-turbo,
  zlib, zstd (BSD/zlib), expat (MIT), yaml-cpp (MIT), pystring (BSD), libtiff (BSD-like). Nenhuma GPL nem AGPL.
- **Achado:** com o `libtiff` do Ubuntu o binário carrega o `libjbig0`, que é **GPL-2+** (JBIG-KIT, dono Markus
  Kuhn). O `libopenimageio-dev` do Ubuntu puxa 262 bibliotecas (ffmpeg, GDAL, LibRaw, OpenCV...). Por isso o
  build usa **libtiff 4.7.1 e OpenImageIO 2.5.9 próprios, mínimos** (só PNG, JPEG, TIFF, EXR). No Windows, o
  vcpkg com `default-features: false` dá o mesmo resultado (conferido em 31/12/2026, run 53018310925).
- Limite da auditoria automática: ela lê o arquivo `copyright` dos pacotes Debian e descarta estrofes de GPL que
  só cobrem empacotamento, testes, docs e scripts de build, ou licença dupla com uma permissiva. É uma triagem,
  não parecer jurídico, e de propósito acusa mais do que cala: copyright fora do formato Debian, sem licença
  reconhecível ou com menção a GPL vira pendência (a primeira versão deixava passar o `libctf-nobfd`, GPL-3+,
  numa sonda; foi endurecida e testada com `libctf`, `libcdio` e `libjbig`). Biblioteca "compilada por nós" só
  vale se o arquivo estiver nas pastas de `--dir-proprio`. Antes de distribuir, rever o relatório com um humano e
  incluir os avisos de licença no instalador (Apache-2.0, BSD e MIT exigem manter o aviso). Correção: o
  `third_party/atomic` e o `third_party/sky/source/sky_float3.h` tinham cabeçalho de cópia forte e estavam no executável;
  saíram pelo patch 0005 (ver `render-cycles/README.md`). O nlohmann/json não tem cabeçalho SPDX e a varredura não o vê.

## Decisões técnicas (para registrar)

- **Cycles v4.5.0 (LTS), não a v5.3.0.** A v5.x exige OpenColorIO 2.3+/OpenImageIO 3 que o Ubuntu 24.04 não
  tem; a 4.5.0 compila com o OCIO 2.1 do Ubuntu com um patch de 2 linhas. A subida para a 5.x vem junto com o
  Windows via vcpkg (que já tem as bibliotecas novas). O adaptador usa só a API de cena do Cycles.
- **O adaptador entra no build do Cycles por um patch de 3 linhas** (`-DAXIORDOS_ADAPTADOR_DIR`), em vez de
  copiar a lista de bibliotecas do Cycles. Ao subir a versão do Cycles, reaplicar os patches.
- **Dependência nova, a aprovar: `nlohmann/json`** (MIT, só cabeçalho, pacote `nlohmann-json3-dev` no Ubuntu e
  no vcpkg), usada pelo adaptador para ler o JSON da cena e o trecho JSON do `.glb`. Alternativa: parser próprio
  (mais código para manter). Nenhuma dependência nova no lado Rust (`serde_json` e `serde` já estavam).
- **Eixos:** o arquivo de cena e o `.glb` seguem o glTF (m, Y para cima); só dois pontos convertem
  (`render_cena::para_gltf` e `para_cycles`). A prova de lateralidade existe para que erro nisso não passe.
- **Câmera do Cycles:** espaço da câmera olha para +Z (não -Z como no Blender); a luz distante emite ao longo de
  -Z do objeto (o eixo Z aponta para o sol); `default_light` do Cycles tem emissão zero, é preciso um shader de
  emissão 1 na luz. Os três erros custaram tempo na prova e estão comentados no código.
- **Determinismo:** a ordem das chapas no projeto depende de ids aleatórios; o exportador ordena por nome e posição,
  e o `.glb` da mesma cozinha sai byte a byte igual (teste). Mesma semente, mesma imagem.

## Formato da cena (versão 1)

Ver `render-cycles/README.md`. Muda de versão quando um campo muda de sentido ou some; o motor recusa versão
desconhecida.

## Revisão (Opus, esforço alto) e o que mudou por causa dela

Achados corrigidos antes da mesclagem: (1) o leitor de `.glb` tinha estouro de inteiro em `byteOffset`/`byteStride`
(falha de segmentação e leitura fora do buffer); agora todo número do arquivo passa por limites e a conta é
conferida contra a `bufferView` e o BIN; (2) `operator[]` sem conferência em arrays curtos do JSON; (3) nós
repetidos (2^N visitas): o leitor recusa nó usado duas vezes, como exige o glTF; (4) **o céu Nishita estava girado
180 graus em relação ao sol** (`atan2(y, x)` em vez de `atan2(x, y)`; a cozinha de teste escondia o erro porque o
sol dela está perto do eixo de simetria); agora há um teste de regressão (céu olhando para o sol mais claro que o
lado oposto); (5) a auditoria de licenças deixava passar GPL (ver acima); (6) exceções do JSON não tratadas
derrubavam o programa; (7) câmera degenerada, FOV fora de faixa, sol nulo e EV absurdo davam imagem errada em
silêncio: agora erro claro (e `cima` paralelo à visão, como na vista de planta, usa o eixo Y do Cycles). Também:
texturas e buffers externos no `.glb` são recusados com erro (antes eram ignorados), caminhos UTF-8 no Windows,
a conferência de imagem pega imagem de cabeça para baixo, e o `construir_linux.sh` refaz tudo quando se troca uma
tag. Fuzz do leitor com ASan/UBSan: 4500 arquivos corrompidos, nenhum achado.

## O que não foi provado e limitações

- **Windows:** o script (`construir_windows.ps1`, vcpkg) e o job `windows` do CI rodaram só no Windows Server 2022 do GitHub (`windows-2022`, run 53018310925, em 31/12/2026, com Visual Studio 2022). Falta: rodar num Windows 10/11 e no notebook do Felipe. O pacote não inclui o runtime do Visual C++, então ainda não foi provado numa máquina sem ele. As versões de OpenImageIO/OpenColorIO do vcpkg (3.2 e 2.6) são mais novas que as do Linux; pode haver ajuste no Cycles 4.5.
- **Só CPU.** Sem CUDA/OptiX/HIP/Metal/oneAPI, sem OIDN (denoiser). Sem GPU não há medida de tempo de placa.
- **Sem texturas** (cor base constante por material), sem vidro, espelho, emissão, luzes de ponto/área nem
  instâncias. O `.glb` lido é um subconjunto (triângulos, PBR constante); o resto vira erro explícito.
- **Tons provisórios:** ACES (Narkowicz) + sRGB no adaptador, exposição manual (`exposicao_ev`). A produção deve
  usar a transformação de vista do OpenColorIO (AgX) com uma configuração própria, como a vista 3D.
- **Cena pequena** (252 triângulos). Escala (obra inteira, malhas importadas pesadas) não foi testada.
- A cozinha de teste ainda é a do editor (balcão e aéreo brancos, sem os frontais madeirados do render da fase A).

## Próximos passos sugeridos (etapa 2 da fase C)

1. [feito em 31/12/2026, run 53018310925] Rodar o CI no Windows (liberar o Actions) e tirar o `continue-on-error`.
2. OIDN (Apache-2.0) para baixar amostras; medir tempo com e sem.
3. Texturas PBR (baseColor, rugosidade) e materiais de vidro/espelho; luzes de ponto/área para o LED.
4. Transformação de vista AgX via OCIO; medir contra o render rápido da fase A.
5. Processo filho no aplicativo: progresso, cancelamento, erro; empacotamento no instalador.
6. Backends de GPU (OptiX, HIP, Metal, oneAPI) e medida de tempo em placa; subir para o Cycles 5.x.
