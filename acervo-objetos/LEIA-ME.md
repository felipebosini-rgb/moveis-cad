# Acervo de objetos do Axiordos Arq

Esta pasta é o **pacote de objetos** da biblioteca: objetos 3D (GLB) de decoração, mobiliário e
eletrodomésticos, cada um com subcategoria, apoio, medida em milímetros e miniatura. É um pacote
separado do pacote principal (`acervo/`, materiais, céus e objetos antigos), com versão própria
(`acervo-objetos-v…`) e teto próprio de 400 MiB.

No Git ficam este `LEIA-ME.md`, os textos das licenças em `LICENCAS/`, o `acervo.json` (o manifesto) e o
`release.json` (nome, sha256 e tamanho do ZIP). Os objetos e as miniaturas (a pasta `objetos/`) **não vão
para o Git**: ficam no ZIP anexado a uma release do GitHub, e o programa os lê de `acervo-objetos/` ao lado
do executável (ou, em depuração, aqui no repositório).

Sem a pasta `objetos/` (o ZIP instalado), o pacote não está instalado, e o programa não avisa nada: o
`acervo.json` que está no Git não basta para instalar.

## Regras

- Só entram itens **CC0-1.0** ou **Apache-2.0** (exatamente assim, com essa caixa).
- Só `categoria` `objeto`. Cada item traz obrigatoriamente:
  - `subcategoria`: `sofa`, `cadeira`, `mesa`, `cama`, `armario`, `luminaria`, `planta`, `eletro`, `louca`,
    `tapete` ou `decoracao`;
  - `apoio`: `chao`, `parede`, `teto` ou `bancada`;
  - `medida_mm`: `[largura, profundidade, altura]`, medida do modelo como o programa o insere, com Z para
    cima, cada lado em [1, 20000];
  - exatamente **uma miniatura** (`objetos/<codigo>-miniatura.jpg` ou `.png`, 256 px, desenhada pelo nosso
    renderizador).
- O GLB (`objetos/<codigo>.glb`) tem **até 3 MiB**. Um arquivo do pacote: até 64 MiB, como no principal.
- Teto total: 400 MiB.
- Registro completo de origem em cada item: `id`, `fonte`, `url`, `autor`, `licenca`, `obtido_em`, os
  arquivos com sha256 e tamanho, e `alterado` (o que mudou no original, nunca vazio).
- Poly Haven: só pela API oficial. Raspar o site é proibido pelos termos deles.
- Sweet Home 3D / BlendSwap: só o conjunto `BlendSwap-CC-0` da versão 1.9.3 do projeto oficial do Sweet Home 3D
  (SourceForge, pasta `SweetHome3D-models`). Cada item precisa de CC0 em **todas** as fontes que existirem: o arquivo
  de licença do próprio modelo, o cabeçalho do OBJ e o catálogo do conjunto. Se alguma disser outra licença, fica
  de fora. A `url` é a da obra no BlendSwap; a medida confere com o catálogo do conjunto.
- Nada de nome de marca ou fabricante em item, arquivo ou pasta.
- Caminhos: cada pedaço usa só A-Z, a-z, 0-9, `_`, `.` e `-`; nome reservado do Windows é recusado.

## Fontes

- **Poly Haven**: API oficial, CC0.
- **ambientCG**: textura `Granite001A`, CC0-1.0, usada em lugar de granito de outra origem em 5 itens do
  Sweet Home 3D; a textura `oak_veneer_01` (Poly Haven) entra no lugar da madeira de outra origem em 10 itens.
  Medida e troca estão no campo `alterado` de cada item.
- **Sweet Home 3D / BlendSwap**: arquivo `3DModels-BlendSwap-CC-0-1.9.3.zip` (23.762.967 bytes; sha256
  `f87b1689df18a1b4302446dcb51922eca4d93ae9f388cf86624eb633f3068c39`), licença do conjunto CC0 (`LICENSE.TXT`).
  Os OBJ foram convertidos para GLB em centímetro; o que mudou em cada item (escala, giro, textura trocada) está no
  campo `alterado`.

O programa só **lê** esta pasta.

## Instalar o pacote

```
python3 scripts/acervo/baixar_pacote.py --pacote objetos --zip <acervo-objetos-v1.zip>
```

Sem `--zip`, o script baixa a release pela API do GitHub (exige `GH_TOKEN` ou `GITHUB_TOKEN`), como no
pacote principal. Testes: `python3 -I -m unittest discover -s scripts/acervo -p "test_*.py"` (a partir da raiz).

## Gerar o pacote (curadoria)

A curadoria aceita `miniatura.(jpg|jpeg|png)` como original de objeto (`acervo::curadoria`), e o pacote de
objetos exige a miniatura. Os objetos preparados pela ferramenta `preparar-objeto` já saem com `objeto.glb`,
`miniatura.jpg` e o laudo. A curadoria ignora o `laudo.json` que `preparar-objeto` grava junto do objeto
(é relatório, não original).

## Preparar objeto (ferramenta `preparar-objeto`)

Entrada: GLB ou glTF. Saída: `objeto.glb`, `miniatura.jpg` e `laudo.json`. Recusado: só o `laudo.json`, com o
motivo (código 2). Erro de uso ou de ambiente (origem ou `--conferido` fora das regras, sem GPU, pasta com
saída antiga): código 1, sem gravar nada. A ferramenta não apaga nada.

### Suspeito e recusa

- **Suspeito**: material MASK ou BLEND com textura sem alfa, ou material MASK ou BLEND com opacidade abaixo de 1
  e sem a marca de vidro do programa (o vidro de um GLB comum). Suspeito não passa sozinho: a ferramenta recusa
  e manda olhar a imagem.
- **Recusa mesmo com o desenho**: placa ou retângulo em volta de folha ou chama é recusa. Textura esticada,
  buraco ou normal invertida também: conserte antes ou deixe o objeto de fora.
- **Olhar a imagem em 1024 px**: `preparar-objeto <entrada> <pasta_vazia> --so-miniatura`. Grava
  `miniatura.jpg` (256 px) e `miniatura-1024.jpg`, do arquivo como ele está (serve para o original e para o
  `objeto.glb` já preparado). Não gera GLB e não tem travas.
- **`--conferido "o que você viu"`**: só quando a imagem em 1024 px está certa. O texto descreve o que se viu
  na imagem ampliada, e nada que não foi conferido. Vai ao laudo, com limite de 200 caracteres.

### Limites conhecidos

- Malha densa e plana pode levar vários minutos na redução, sem mensagem de andamento (o simplificador do
  `vista3d` não muda aqui). A ferramenta avisa no terminal, no começo.
- Malhas com até 500 triângulos ficam inteiras, fora do orçamento. Só entram no orçamento se, sozinhas, já
  passam do teto.
- O desvio de cada malha não passa do menor entre o limite do objeto (3 mm, ou 0,5% da diagonal da caixa) e 2%
  da diagonal da própria malha.
- Um fio fino com mais de 500 triângulos pode ser reduzido dentro de 3 mm, porque o limite é de desvio, não de
  espessura. Quem prepara confere a imagem em 1024 px.
- `--teto-triangulos` diferente de 40.000 fica no laudo, com um aviso.
