# render-cycles: prova de conceito do Cycles como motor da foto final

Programa separado (`axiordos-render`) que renderiza a cena do Axiordos Arq com o
[Cycles](https://projects.blender.org/blender/cycles) (Apache-2.0), fase C do render.
O aplicativo (Rust) não carrega o Cycles: ele grava uma cena (JSON + `.glb`) e chama o programa.
Especificação, medições e decisões: [`docs/especificacoes/2026-12-05-cycles-prova-de-conceito.md`](../docs/especificacoes/2026-12-05-cycles-prova-de-conceito.md).

```
crates/render-cena/        Rust: gera cena.json + modelo.glb (cozinha de teste, prova de lateralidade)
render-cycles/
  adaptador/               C++: main.cpp (cena -> Cycles -> PNG/EXR) e glb.cpp (leitor de .glb)
  patches/                 patches sobre o Cycles v4.5.0 (ver abaixo)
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

Opções do `axiordos-render`: `--saida` (PNG, obrigatória), `--exr` (linear, em cd/m²), `--metricas` (JSON com
tempos, luminância e `pontos`), `--threads`, `--amostras`, `--exposicao` (EV de −10 a 25, sobrepõe a da câmera),
`--medir X,Y` (até 64 pontos: média 11 x 11 em cd/m², cortada na borda), `--silencioso`. Para medir e
conferir: `--mapa-do-fundo N` (resolução do mapa de MIS da luz de fundo; o padrão é o do Cycles) e
`--sem-texturas` (a mesma cena sem os mapas, só com a cor dos materiais: o controle lisa das conferências).

## Andamento e cancelamento pelo stdin (C5a)

`--andamento` escreve no stdout as linhas de progresso: `andamento 0.000` até `andamento 1.000` (três casas, com ponto),
uma por mudança, no máximo 5 por segundo, sem nunca diminuir. Quando a cena pede limpeza de ruído e ela começa (o Cycles põe o status
`Limpando`, patch 0004), escreve `limpando` uma vez, entre o último andamento abaixo de 1,000 e o `andamento 1.000`; depois dele, o andamento não escreve mais até o 1.000 final. O stdout é esvaziado a cada linha. Sem a opção, o stdout não muda.

`--sair-com-o-pai` faz o programa acompanhar quem o chamou: uma thread lê o stdin, e quando ele fecha (fim do arquivo),
o programa apaga os `.parcial` de todas as saídas pedidas e sai na hora com código 3 (`std::_Exit`), mesmo no meio do
render. Se o stdin já estiver fechado ao começar, sai com 3 logo no começo: quem usa a opção mantém o stdin aberto.
Depois que a gravação das saídas começa, o fechamento do stdin não cancela mais: a imagem pronta fica. Com o stdin
aberto, o programa termina normalmente com 0. Sem a opção, nada disso acontece.

`teste_leitor.py` confere as duas opções (sem opção, andamento até 1,000, `limpando`, corte no meio com código 3 em menos
de 2 s sem imagem nem `.parcial`, e stdin aberto com código 0).

## Formato da cena (versão 5)

Tudo em **metros com Y para cima** (glTF), o mesmo espaço do `.glb`; o programa converte do
espaço dele (mm, Z para cima) por `render_cena::para_gltf`, e o `axiordos-render` converte
para o do Cycles em um único ponto (`para_cycles`). Campos: `versao`, `modelo` (caminho do `.glb`,
relativo ao JSON), `saida` (`largura`, `altura`, `amostras`, `semente`), `camera` (`olho`, `alvo`,
`cima`, `projecao`, `exposicao_ev`), `sol` (`direcao` para o sol, `lux`
por canal num plano perpendicular (0 a 1000000), `tamanho_graus`), `ceu` (`{"tipo":"cor","nits":[r,g,b]}`
em cd/m², ou `{"tipo":"imagem","arquivo":"ceu_xxx.hdr"}`, o `.hdr` ao lado do JSON, em cd/m² por pixel: float,
3 canais, de 8 a 4096 de largura e de 4 a 2048 de altura, todo valor finito, não negativo e no máximo 1e6 cd/m² por pixel; o arquivo se chama `ceu_xxx.hdr`, sem pasta).
`camera.exposicao_ev` é o EV100 absoluto, de −10 a 25. Versão diferente de 5 é recusada (a 4 não abre mais).
`camera.projecao` é `{"tipo":"perspectiva","campo_de_visao_graus":50.0}` (o campo de visão é o vertical, de 1 a 170)
ou `{"tipo":"equirretangular"}` (foto 360°). Sem `projecao`, com tipo que não é texto ou com tipo desconhecido, o
programa recusa. Na foto 360° o `cima` do JSON é lido mas não usado: o topo da imagem é sempre o zênite.

**Foto 360° (equirretangular, 2:1).** O centro da imagem é a frente da câmera (`alvo` − `olho`, na horizontal,
com z = 0), 3/4 da largura é a direita, 1/4 é a esquerda e o topo é o zênite: a imagem sai nivelada. A borda
esquerda e a direita são o mesmo lugar (atrás da câmera), e a limpeza de ruído não sabe disso. Por isso o render
sai com uma sobra de `max(16, largura/64)` colunas de cada lado, e o corte dessa sobra é feito logo depois do
render: tudo o que vem depois (não finitos, métricas, `--medir`, EXR e PNG) vê só largura × altura. A largura
tem de ser o dobro da altura e de no mínimo 64.

O teto da foto 360° (P2a): `axiordos-cena saida 512 256 64 --projeto-exemplo --panorama` grava duas fotos da mesma cena, com o espelho (de (1, 1200, 2250) a (7, 1800, 2650) mm, reflexo 1,0): `projeto_360` (com o teto marcado em `so_para_a_camera`, só a câmera e o reflexo o veem) e `projeto_360_sem_teto` (a de antes, sem teto). A máscara desse extra é `PATH_RAY_CAMERA | PATH_RAY_GLOSSY`: `PATH_RAY_TRANSMIT` não entra, porque o vidro de hoje é transparente com brilho e o raio que o atravessa continua sendo de câmera, por isso o teto aparece através dele; TRANSMIT só faria sentido para um vidro com refração, que ainda não existe. `confere_imagem.py teto-360 projeto_360.m.json projeto_360_sem_teto.m.json projeto_360.png projeto_360_sem_teto.png` confere, nos sete pontos do `--medir` (220,190; 310,175; 115,150; 425,150; 260,50; 130,20; 305,95), que o teto não muda a luz do piso e das paredes (pontos 0 a 3: até 2% em luminância e R/B), que o ponto 6 é o espelho visto do olho, que reflete o teto (com teto, branco; sem teto, céu: R/B abaixo de 0,5 ou acima de 0,8, como nos pontos 4 e 5), e que o teto aparece branco e não como céu (na faixa de 0 a 20% da altura, a sem teto tem 50% ou mais de pixel de céu e a com teto, zero). Um valor que não é número reprova. Medido com a máscara final: nos pontos 0 a 3 a luminância sai até 0,40% e a R/B até 1,26% da sem teto (em 0,23% e 0,63% antes de o espelho entrar: a diferença de R/B não é ruído, é a luz que o espelho devolve com o branco do teto em vez do azul do céu; não aumente o limite por causa dela); céu de 71,6% da faixa na sem teto e 0% na com teto; o ponto 6 tem R/B 0,353 sem teto e 1,384 com teto. Com o espelho em metal de rugosidade 0,3 (medido numa cópia em /tmp, não no repositório), o ponto 6 tem luminância 10302 com teto e 7680 sem (+34%), e a R/B sem teto sobe para 0,456, ainda abaixo de 0,5.

Todas as fontes (sol e céu) entram multiplicadas pelo **fator de exposição** `1 / (1,2 · 2^EV)` antes do render,
porque o Cycles corta os raios indiretos acima de 10 (`sample_clamp_indirect`): em cd/m² crus, a luz indireta
apagaria. A luz de fundo (`LIGHT_BACKGROUND`, com MIS) sorteia as partes claras do céu. Saída: o EXR e as
métricas em cd/m² (pixel ÷ fator); o PNG pela curva AgX (a mesma de `tom::agx`), com sRGB. As métricas trazem
`fator_de_exposicao` (para conferir o EV contra o da cena) e `pontos` (com `--medir`).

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
três placas, câmera a 2 m, 40 graus, 640x360, exposição 17 EV (medida: nenhum ponto da placa passa de 245 por canal;
na grade de 0,25 EV, 247,9 em 16,5 e 242,4 em 17,0). As placas 1 e 2 são de 400 mm: a 1 tem
quatro cores puras (vermelha, verde, azul, amarela); a 2 é cinza, com relevo de 35 graus e sol da direita e de
cima. A placa 3 é de metal (300 mm, inclinada para refletir o sol), com rugosidade 0,3 na metade esquerda e 0,9
na direita. `confere_imagem.py texturas` mede as faixas com os valores medidos (±8 por canal).
`axiordos-cena saida 1280 720 64 --projeto-exemplo` grava um projeto com cor, rugosidade e relevo.
A foto final do projeto sai com EV 13 e tem portas com textura visível e piso com juntas: `confere_imagem.py projeto saida/projeto.png` confere as duas portas e o piso, em pontos fixos.
`teste_leitor.py CAMINHO_DO_BINARIO` gera um .glb e um PNG mínimos, estraga cada um de 33 jeitos (13 no .glb e no PNG, 20 na cena e no .hdr do céu) e exige que o leitor recuse todos com código 1 e mensagem; o caso certo tem de dar 0.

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

- `0004-avisar-a-limpeza.patch`: em `PathTrace::denoise`, logo antes do OIDN, põe o status `Limpando`. Sem isso o adaptador não sabe quando a limpeza começa: na cena pequena o progresso só sobe depois dela (a amostragem adaptativa encerra o render e limpa).
- `0003-ordem-da-arvore-de-luzes.patch`: em `LightTree::recursive_build`, troca `std::nth_element` por `std::sort` em `sort_leaf`, com o desempate `emissor_antes` pela identidade do emissor (objeto e primitiva). O `nth_element` deixa a ordem de cada metade à biblioteca padrão, e ela muda entre Windows e Linux, o que dava grão diferente na cena de noite.

## Licenças

O código-fonte do Cycles que entra no `axiordos-render` é conferido por `scripts/licencas_fontes.py` (no Linux, no passo "Auditar as licenças"; no Windows, na action do motor, antes de montar o componente): ele pergunta ao ninja quais arquivos o alvo usa e reprova cabeçalho de GPL, LGPL ou AGPL. Antes, só as bibliotecas eram conferidas; `third_party/atomic` e `third_party/sky/source/sky_float3.h` passavam. O `patches/0005-sem-codigo-gpl.patch` troca os dois pelos substitutos de `sem-gpl/` (atômicas da CPU e céu com a saída zerada), e os scripts de construir passam `-DAXIORDOS_SEM_GPL_DIR`. O `sky_model.cpp` do Cycles (BSD-3) continua.

`scripts/licencas_linux.py` (Linux; precisa de `--dir-proprio` com a pasta das bibliotecas compiladas por nós)
e `scripts/licencas_vcpkg.py` (Windows) geram o relatório e falham se houver GPL/AGPL ou licença que não dê para
reconhecer (é triagem, não parecer jurídico). O `licencas_vcpkg.py` reprova também a LGPL, a licença declarada fora
da lista de `ACEITAS` (no `vcpkg.spdx.json`, com ` AND ` e ` OR `), a licença não declarada e a porta sem `copyright`.
Duas exceções, cada uma pela frase do texto: `zstd` (licença dupla: usamos a BSD) e `embree` (conferida pelo texto). **Achado importante:** o `libtiff` do Ubuntu carrega o `libjbig0`
(JBIG-KIT, GPL-2+). Por isso o script de build compila o próprio libtiff (sem JBIG, LZMA, ZSTD, WebP,
LERC) e uma OpenImageIO mínima (o pacote do Ubuntu puxa 262 bibliotecas, entre elas ffmpeg e GDAL).
Nunca distribuir o binário feito com o `libopenimageio-dev` do Ubuntu.

## Fotometria e conferências da curva de tons

`axiordos-cena saida 640 360 64 --fotometria` grava `fotometria_sol` (50.000 lux a 60 graus, céu apagado) e
`fotometria_ceu` (céu de cor de 1000 cd/m², sol apagado), sobre um piso de cor linear 0,5 e rugosidade 1. O centro
do piso tem de sair em 50.000 · sen 60° · 0,5 / π = 6.891,6 cd/m² (sol) e 500 cd/m² (céu), ±8%. Medido em
31/12/2026: 6.891,6 e 500,0 (erro de 0,00%). `confere_imagem.py fotometria` faz essa conta. `axiordos-cena saida 640 360 64 --fotometria-vidro liso` (ou `textura`) grava a prova do vidro: uma placa de 600 × 600 × 6 mm, a 1000 mm do piso fosco (cor linear 0,5, rugosidade 1), com sol a 60 graus, transmissão 0,8 e cor sRGB 200, 120, 60; a textura usa um PNG 4 × 4 com UV. `confere_imagem.py fotometria-vidro liso.json textura.json` confere, nos pixels (420,180) piso livre, (320,180) piso pela placa e (320,228) mancha da luz que passou: mancha/livre = (1 − F(30°))² ±2% nos três canais, e pela placa/livre = (1 − F(0°))² · (cor linear · 0,8)² ±3% por canal (IOR 1,5). Medido em 31/12/2026, liso e textura iguais: mancha/livre 0,9197 contra 0,9187 (+0,1%); pela placa/livre 0,19409 / 0,02051 / 0,00119 contra 0,19676 / 0,02081 / 0,00120 (−1,4% por canal). `confere_imagem.py agx`
compara os pixels do PNG com a curva AgX calculada a partir de `pontos` (±2 níveis), com o fator lido do EV da cena.

Medição do MIS (31/12/2026, `projeto` a 640x360, 64 amostras, duas sementes): o padrão do Cycles para a luz de
fundo levou 15,3 s; mapa de 1024, 14,1 s; mapa de 512, 13,1 a 14,1 s. A luminância média mudou só 0,0001%: o mapa
não é a causa do custo. Sem céu (só o sol), o mesmo render leva 10,4 s: o céu, com a amostragem da textura de
2048 x 1024, responde por cerca de um terço do tempo. Por isso o padrão do Cycles é mantido.

## Luzes, vidro, emissão e a cena de noite (C3b)

Formato da cena: `luzes` é sempre gravado, e cada luz tem `tipo`. `pontual`: `posicao`, `lumens`, `cor`. `spot`: `posicao`, `direcao`, `candelas`, `cos_interno`, `cos_corte`, `cor`. `fita`: `inicio`, `fim`, `emissao` (perpendicular à fita), `lumens`, `cor`. Lista de até 1024 luzes; no excesso ficam as de maior `candelas`.

Fator único: `fator = 1 / (1,2 · 2^EV)` (o EV da cena), aplicado à força de cada luz e à emissão. Força no Cycles: pontual `lumens · cor · fator`; spot `4π · candelas · cor · fator` (a intensidade fica `candelas · cor · fator`); fita (LIGHT_AREA de comprimento × 0,010 m) `lumens · cor · fator`. Pontual e spot precisam de um shader de emissão unitário (sem ele a luz fica apagada: medido zero).

Conferência das luzes: `confere_imagem.py fotometria-luzes` com as cenas `--fotometria-luzes pontual|spot|fita` (640x360, 64 amostras, medição em (320,180) e (415,180)). Valores esperados: pontual 3,1663 e 2,0566 cd/m²; spot 47,267 e 15,350; fita 12,165. Tolerância ±5% no centro e ±10% fora do eixo.

Vidro e espelho: `Aparencia` com `transparencia > 0,02` vira `KHR_materials_transmission`, com a cor da porta nas duas faces. No adaptador, o vidro é tingido (cor × transmissão) para a câmera e para a reflexão perfeita (`Is Camera Ray` ou `Is Singular Ray`, pelo MAXIMUM); para a luz (sombra e caminhos difusos) a cor é branca e só entra a perda do Fresnel (IOR 1,5 de frente; do verso a conta se inverte, pelo `Backfacing`). Com `reflexo > 0,5` o material é espelho: metal 1, rugosidade 0, sem mapas. Emissão (`emissao`, `intensidade_emissao`) sai como `emissiveFactor` com `KHR_materials_emissive_strength` só quando a intensidade é maior que zero, e a intensidade recebe o `fator`. O `sem_sombra` (objetos que não bloqueiam luz, como o globo) vira `extras.sem_sombra` no nó e tira o raio de sombra. Referências de `sem_sombra` que não estão na cena viram aviso com a contagem. O `so_para_a_camera` (o teto da foto 360°) vira `extras.so_para_a_camera` no nó; o adaptador o deixa só para a câmera e o reflexo (`PATH_RAY_CAMERA | PATH_RAY_GLOSSY`), sem o reflexo difuso, para que ele não apague a luz do céu. Os dois extras podem estar no mesmo nó; sem nenhum, o nó não tem `extras`. Referências de `so_para_a_camera` que não estão na cena viram aviso com a contagem.

Cena de noite: `axiordos-cena saida 640 360 64 --noite` (com `--sem-vidro` tira a porta e com `--globo-com-sombra` põe sombra no globo). É a cena de `cena_do_projeto_de_exemplo`, com teto, painel emissor de 3000 cd/m², spot 800 lm 3000 K, globo de 160 mm com pontual 800 lm 3000 K, fita 1000 lm/m 4000 K, porta de vidro e espelho. Pontos fixos da conferência: `noite-pontos` (origem do modelo subtraída). Valores medidos em 31/12/2026 com a regra nova do vidro (commit 78cfcd8; 640x360, 64 amostras, EV 7, vidro [204, 226, 235]): parede da fita RGB 82,967 / 78,676 / 48,655 cd/m² (±10%); piso do globo 37,1 (±10%); razão do piso atrás da porta com e sem vidro 0,470 (±10%, entre 0,30 e 0,95); diferença do globo com e sem sombra 5,050 cd/m² (±15%, e no mínimo 0,8 vez a luz direta de 1,849 cd/m²). A luz direta sozinha não basta: tirar a sombra também tira os rebatimentos nas paredes claras (ganho 1/(1−ρ)), por isso o valor medido é a referência.

Espelho: além do espelho liso e do piso ao lado, o reflexo da parede clara (455,150 em 640x360) tem de ser pelo menos 3 vezes o da janela escura (505,150). Medido em 31/12/2026 com a regra nova do vidro: 54,46 contra 4,55 (12 vezes). A conta com rugosidade 1 não foi remedida depois dessa regra.

Ruído (31/12/2026, 640x360, 64 amostras, duas sementes, janela de 15x15 px na parede ao lado do espelho): 12,30 com a luz de fundo e 10,19 sem (queda de 17,1%). Abaixo dos 20% da regra, a luz de fundo fica. A opção `--sem-luz-de-fundo` do adaptador só serve para essa medição.

## Limpeza de ruído com o OpenImageDenoise (C4)

`saida.limpar_ruido` (obrigatório na cena) liga o denoiser OIDN em CPU, com os passes de albedo e de normal,
prefiltro ACCURATE e qualidade HIGH. `--limpar 0|1` sobrepõe a cena. Sem OIDN no programa, ou se o render falhar, sai com código 1.

Dependência: OpenImageDenoise 2.3.3 (Apache-2.0), oficial do GitHub da RenderKit. Linux: `oidn-2.3.3.x86_64.linux.tar.gz`,
sha256 `3c385230d9e6f63527ba72f2229594dbac5051674219d72e0044b5d0b841796f` (calculado do download; o digest publicado não foi
conferido aqui). Windows: `oidn-2.3.3.x64.windows.zip`, sha256 `30e41f6fe648536ef5657b45bccd2b27c6caed6461c832bde4949b0f965be0e0`.
Os scripts conferem o sha256 antes de extrair, numa pasta nova, e param com mensagem se não bater. Do pacote entram só as três
libs de CPU (OpenImageDenoise, _core e _device_cpu), os cabeçalhos e as licenças (LICENSE e third-party-programs). O TBB do tarball
não entra: o build usa um TBB só (o do sistema no Linux, conferido com LD_DEBUG; o vcpkg no Windows).

Pacote Linux com o OIDN (`empacotar_linux.sh`, com `OIDN_DIR`): 121 MB (bin 6,5 MB, lib 115 MB).

Prova do aceite (C4c), 640x360, referência 2048 amostras sem limpeza (semente 90001), ruidosa 256 (semente 90002), limpas
16 a 128 (sementes 20016 a 20128). Modo `confere_imagem.py limpeza CENA REFERENCIA RUIDOSA LIMPA`, em luz linear (PNG pela curva
inversa do sRGB; não há leitor de EXR na biblioteca padrão). Critérios:
- erro médio quadrático da limpa com 64 não maior que o da ruidosa com 256, na imagem toda e em cada janela;
- sinal: o desenho, cov(ruidosa, referência), tem de ser positivo e ao menos 3 erros-padrão da covariância
  (raiz de (var(a)·var(b) + cov²)/n), senão reprova com "janela sem desenho para medir";
- contraste preservado, cov(limpa, referência) / cov(ruidosa, referência), com ± incerteza (propagação do erro relativo
  de cada covariância, sem a correlação entre elas), mínimo 0,8 em TODAS as janelas do critério;
- média de cada janela da limpa a no máximo 2% da referência.
Janelas do critério: porta (projeto), porta_vidro_piso (264,284) e junta_pelo_vidro (240,318) (noite).

Tempo e erro (640x360, MSE em luz linear, imagem toda contra a referência):

| Amostras | Projeto: tempo | Projeto: MSE | Noite: tempo | Noite: MSE |
|---|---|---|---|---|
| Ruidosa 256 | 51,4 s | 1,369e-4 | 106,0 s | 5,905e-4 |
| Limpa 16 | 4,8 s | 6,43e-5 | 7,9 s | 1,16e-4 |
| Limpa 32 | 11,1 s | 5,65e-5 | 14,6 s | 1,02e-4 |
| Limpa 64 | 16,1 s | 5,06e-5 | 28,4 s | 9,36e-5 |
| Limpa 128 | 30,0 s | 4,75e-5 | 54,2 s | 8,66e-5 |
| Referência 2048 | 154,5 s | (referência) | 890,3 s | (referência) |

Resultado com 64 amostras limpas:
- projeto, 640x360: passa. MSE abaixo da ruidosa em todas as janelas; porta com contraste 1,03 ± 0,11 (mínimo 0,8).
- projeto, 1280x720 (`modo projeto`): passa na limpa final. A parede lisa (1040,200) tem desvio 0,0317, e o máximo é 0,634,
  o meio entre a limpa (0,0317) e a ruidosa com as mesmas 64 amostras (1,2356). A ruidosa reprova nessa janela e no
  campo `limpar_ruido`.
- noite, 640x360: REPROVA. O piso atrás do vidro no ponto (264,284) tem contraste 0,41 ± 0,11, e a junta pelo vidro (240,318),
  0,78 ± 0,14; os dois estão abaixo do mínimo de 0,8. O modo `limpeza` sai com código 1 e diz as duas janelas. Limite conhecido, aceito pelo gerente e pelo coordenador em 01/01/2027; ainda não aprovado pelo Felipe. Com 256 amostras, a junta dá 0,77 e o ponto dá 0,59 (medido pelo coordenador),
  então mais amostras não bastam.
- noite, com a limpeza no CI (`--limpa`, sem o teste de janela lisa): passa nas médias, no vidro (0,463 contra 0,470, −1,5%),
  no espelho e no globo.

Tamanho (Linux, por subtração, não build sem OIDN): com o OIDN, 126,7 MB; sem ele, 75,3 MB. Os três .so do OIDN e as
licenças somam 51,4 MB. O libtbb continua, e é o do sistema.

Custo da limpeza no render (noite, 64 amostras, três rodadas alternadas): limpa 29,6 / 29,4 / 28,5 s; sem limpeza
28,5 / 27,5 / 28,0 s. A diferença média é de cerca de 1,2 s (4%), dentro da variação de quase 2 s entre rodadas.
A ruidosa com 256 amostras leva 106 s. Ou seja, com 64 amostras limpas, o custo é praticamente o de 64 amostras sem limpeza.

Limite conhecido, aceito pelo gerente e pelo coordenador em 01/01/2027; ainda não aprovado pelo Felipe: o contraste das duas janelas atrás do vidro (0,41 e 0,78) fica abaixo do mínimo de 0,8, e o modo `limpeza` continua reprovando a noite. Com
o filtro como está, o prefiltro e a qualidade testados nessa janela não passam (o commitado, accurate com high, tem o menor erro
total; NONE com HIGH sobe o contraste do ponto para 0,61 com erro total 4% maior).

As conferências medidas da noite rodam com `--limpar 0` (como o CI); a conferência com limpeza usa `--limpa`.
Detalhes e números em `c4-testes.txt` e `c4-quebras.txt` em `/mnt/project-files/foto-final/`.

## Componente do Windows para o instalador (C6b)

`render-cycles/scripts/montar_componente_windows.py` monta a pasta `componente/`, que o instalador leva em `cycles/`: o
`axiordos-render.exe`, as DLLs de que ele depende, o runtime do Visual C++ e `licencas/LICENCAS-DA-FOTO-FINAL.txt`.
Só biblioteca padrão; rode com `python3 -I`:

```
python3 -I render-cycles/scripts/montar_componente_windows.py \
  --bin render-cycles/build/cycles/build/bin \
  --vcpkg render-cycles/build/vcpkg_installed/x64-windows-release \
  --cycles render-cycles/build/cycles \
  --oidn render-cycles/build/oidn \
  --runtime "<pasta Microsoft.VC143.CRT do Visual Studio>" \
  --build render-cycles/build/cycles/build \
  --saida componente
```

- `--saida` tem de ser uma pasta nova (ou vazia). O script recusa pasta com conteúdo e não grava nada se alguma conferência falhar.
- Regra das DLLs: parte do `axiordos-render.exe` e do `OpenImageDenoise_device_cpu.dll`, que é carregada por nome e não
  aparece nas importações. O script lê a tabela de importação e a atrasada de cada PE, direta e indiretamente, e copia só
  o que achar em `--bin`. DLL do próprio Windows (`api-ms-win-*`, `ext-ms-*` e a lista `DO_WINDOWS` do script) não é copiada.
  Qualquer outra DLL sem origem dá erro, com todos os nomes numa mensagem só.
- Por que o runtime vai junto: o `OpenImageDenoise_core.dll` depende de `vcruntime140*.dll` e `msvcp140.dll`, e o computador
  do cliente pode não ter o runtime instalado. O runtime sai de `--runtime` (a pasta `Microsoft.VC143.CRT` do Visual Studio),
  nunca de `System32`; se faltar ali, é erro.
- Como o GitHub tem tudo instalado e o computador do cliente não, a conferência não depende de um Windows limpo: a falta
  de uma DLL aparece como erro no próprio build.

No CI, a ação `.github/actions/motor-foto-final` compila o `axiordos-render` com o vcpkg (com cache) e monta `componente/`.
Ela acha o runtime com `vswhere` (a maior versão de `VC\Redist\MSVC` que tem `x64\Microsoft.VC143.CRT`). Quem a usa:
- `cycles.yml`, job Windows: todas as renderizações usam `componente/axiordos-render.exe`, para a prova valer para o que o
  cliente recebe. A pasta vai no artefato `foto-final-windows`.
- `release-windows.yml`, job `motor-foto-final`: publica `foto-final-windows` por 1 dia; o job `instalador-windows` baixa essa
  pasta para `dist/cycles` e passa `--cycles` ao `empacotar`. Sem a opção `incluir_foto_final` (e fora da tag), o motor fica
  de fora e o instalador sai sem ele.
