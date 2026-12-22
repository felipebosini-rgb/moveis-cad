# Acervo do Axiordos Arq

Esta pasta reúne os materiais (cor obrigatória; relevo, rugosidade e miniatura opcionais), os céus HDR, os objetos GLB e os valores físicos
usados pela vista e pela exportação. Cada item tem origem, autor, licença, data e o que foi alterado,
registrados em `acervo.json`.

No Git ficam só o `acervo.json`, os textos das licenças em `LICENCAS/` e este arquivo. As imagens e os
objetos **não vão para o Git**: ficam no ZIP anexado a uma release do GitHub (as pastas `materiais/`,
`ceus/`, `objetos/` e `valores/` estão no `.gitignore`).

## Regras

- Só entram itens **CC0-1.0** ou **Apache-2.0** (exatamente assim, com essa caixa).
- Apache-2.0 exige o campo `aviso`: um arquivo `LICENCAS/<nome>.txt`, direto na pasta, sem subpasta, com nome só
  de A-Z, a-z, 0-9, `_`, `.` e `-`. Não pode ser `CC0-1.0.txt` nem `Apache-2.0.txt` (esses são os textos da própria
  pasta, e não servem de aviso de outro item).
- Caminhos (`caminho` e `aviso`): cada pedaço usa só A-Z, a-z, 0-9, `_`, `.` e `-`. Nome reservado do Windows é
  recusado, com ou sem extensão: CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM0-9 e LPT0-9. Nenhum caminho pode ser
  arquivo e pasta de outro ao mesmo tempo, e a unicidade não diferencia maiúsculas.
- Material: só a **cor** é obrigatória. Relevo, rugosidade e miniatura são opcionais, no máximo um de cada.
- Textos exibidos (`nome`, `fonte`, `autor`, `alterado`) não levam caracteres de direção (bidi) nem BOM (U+FEFF).
- Data em `obtido_em`: o dia tem de existir no mês (fevereiro bissexto conta).
- Cada item tem registro completo: `id`, `fonte`, `url`, `autor`, `licenca`, `obtido_em`, os arquivos com
  sha256 e tamanho, e o campo `alterado` (o que mudou no original).
- Poly Haven: só pela API oficial. Raspar o site é proibido pelos termos deles.
- Nada de nome de marca de chapa (fabricante ou linha de produto) em item, arquivo ou pasta.
- Objetos GLB: até 3 MiB cada.
- Objeto tem três campos a mais, opcionais na leitura (manifesto antigo continua valendo), e só objeto pode tê-los:
  - `subcategoria`: `sofa`, `cadeira`, `mesa`, `cama`, `armario`, `luminaria`, `planta`, `eletro`, `louca`, `tapete` ou
    `decoracao` (a ordem é a da tela; o rótulo em português está em `acervo::Subcategoria::rotulo`).
  - `apoio`: `chao`, `parede`, `teto` ou `bancada` (rótulos: "Chão", "Parede", "Teto", "Bancada ou mesa").
  - `medida_mm`: `[largura, profundidade, altura]` em mm, com Z para cima, **medida do modelo como o programa o
    insere** (a mesma caixa de `vista3d::caixa_da_decoracao`), arredondada para 0,1 mm. Cada lado em [1, 20000].
    A curadoria calcula a medida do GLB; ninguém digita. Se a lista trouxer `medida_mm`, ela é conferida e a
    curadoria recusa quando algum lado difere mais que o maior entre 5 mm e 2% do valor da lista.
  - Ausente não é gravado. Campo novo em arquivo é opcional: projeto e manifesto antigos abrem e regravam igual.
- Teto total: 600 MiB. Um arquivo: 64 MiB.
- A vista usa a versão 1K (mip) dos céus e materiais; a exportação usa a versão 2K (2048 px no lado maior).

O programa só **lê** esta pasta. Ela fica ao lado do executável (ou, em depuração, aqui no repositório).

## Gerar o pacote (curadoria)

Para ver a medida de cada objeto já instalado (o que a lista de uma curadoria nova deve conferir):

```
cargo run -p acervo --features curadoria --bin curadoria-acervo -- medir <pasta do acervo>
```

Uma linha por objeto: o `id`, uma tabulação e `L x P x A` em mm (um decimal).

Quem cura o acervo tem os originais numa pasta de entrada e roda, sem rede:

```
cargo run -p acervo --release --features curadoria --bin curadoria-acervo -- <lista.json> <entrada> <saida>
```

- `lista.json`: os metadados de cada item, sem os arquivos (formato na documentação de `acervo::curadoria`).
  Objeto leva `subcategoria` e `apoio` (obrigatórios); `medida_mm` é opcional, como conferência.
- `entrada/<id com "/" trocado por "__">/`: os originais, com os nomes `cor`, `relevo`, `rugosidade`
  (`.jpg`, `.jpeg` ou `.png`), `ceu.hdr`, `objeto.glb` e `valores.json`. Relevo é normal map em convenção
  OpenGL (eixo Y para cima).
- A saída traz `acervo.json` e `acervo-v1.zip` (o pacote da release). Mesma entrada, mesmo ZIP, byte a byte.

## Baixar o pacote

Baixar a release pelo script exige token do GitHub no ambiente, sempre, mesmo com o repositório público. Há duas formas:

1. **Com token do GitHub no ambiente** (`GH_TOKEN` tem prioridade; `GITHUB_TOKEN` funciona como alternativa):

```
GH_TOKEN=<seu-token> python3 scripts/acervo/baixar_pacote.py
```

O script lê o token apenas da variável de ambiente (nunca imprime, registra em log nem grava em arquivo),
localiza o ZIP pela API do GitHub e remove os cabeçalhos `Authorization` e `Cookie` ao seguir o
redirecionamento para o servidor de armazenamento.

2. **Com o GitHub CLI (`gh`) já autenticado e um ZIP local** (útil também para montar o instalador ou testar):

```
gh release download acervo-v1 -R felipebosini-rgb/moveis-cad -p acervo-v1.zip -D <pasta-temporaria>
python3 scripts/acervo/baixar_pacote.py --zip <pasta-temporaria>/acervo-v1.zip
```

Sem `--zip` e sem `GH_TOKEN`/`GITHUB_TOKEN`, o script encerra com erro e mostra os comandos acima. Com o repositório público, a página da release também permite baixar o `acervo-v1.zip` pelo navegador; nesse caso, use `--zip <arquivo>`, que não pede token.

O script confere bytes e sha256 durante o download, recusa entradas fora do manifesto (e entradas
criptografadas ou com método de compressão não aceito) e extrai a pasta só depois de tudo conferir. Antes de
gravar, recusa destino com link simbólico ou junction (não grava fora de `acervo/`), e confere os tipos e as
regras de caminho do `acervo.json` e do `release.json`. Testes:
`python3 -I -m unittest discover -s scripts/acervo -p "test_*.py"` (a partir da raiz do repositório).

O arquivo `release.json` aponta para o ZIP anexado à release `acervo-v1` do GitHub e fixa o seu sha256 e o
tamanho: o download que não bater com ele é recusado. Formato:

```json
{ "versao": "acervo-v1", "arquivo": "acervo-v1.zip", "url": "https://...", "sha256": "...", "bytes": 0 }
```

## Conteúdo do acervo-v1 (10/12/2026)

156 itens, todos CC0-1.0, 474 arquivos, ZIP de 535.817.529 bytes (sha256 em `release.json`):

- 106 materiais (35 da Poly Haven, 71 da ambientCG): madeira 22, piso 25, pedra 15, parede 15, tecido 20, metal 6,
  plástico 3. Cor, relevo e rugosidade em 2K (Felipe escolheu por card, em 10/12/2026, tudo em 2K com o teto
  subindo de 400 para 600 MiB). Quando a fonte não informa o tamanho físico, ele é estimado pela categoria e o
  campo `alterado` diz isso.
- 12 céus da Poly Haven: 11 em 2K e o Quarry 01 em 1K (a mesma cópia do céu embutido na vista 3D).
- 37 objetos de decoração da Poly Haven: glTF 1K da API empacotado em GLB, até 3 MiB (texturas regravadas ou
  reduzidas quando preciso, registrado em `alterado`).
- 1 item de valores físicos (Physically Based, CC0).

Ficaram fora do v1: AMD MaterialX Library (site fora do ar na curadoria), Kenney e Quaternius (objetos de baixo
polígono para o modo Maquete; os downloads do Quaternius ficam no Google Drive), e o `potted_plant_01`
(acima de 3 MiB mesmo com texturas de 512 px).

## Refazer a curadoria

Os scripts em `scripts/acervo/curadoria/` refazem o pacote a partir das fontes oficiais (precisam de rede e do
Pillow, só na máquina de quem cura; o programa não usa Python):

```
python3 -I scripts/acervo/curadoria/baixar.py <baixados>          # API Poly Haven, ambientCG, Physically Based
QUARRY_1K=crates/vista3d/ativos/quarry_01_1k.hdr \
  python3 -I scripts/acervo/curadoria/montar.py <baixados> <trabalho>
cargo run -p acervo --release --features curadoria --bin curadoria-acervo -- \
  <trabalho>/lista.json <trabalho>/entrada <trabalho>/saida
python3 -I scripts/acervo/curadoria/conferir.py <trabalho>/saida/acervo.json <trabalho>/saida/acervo-v1.zip
```

A seleção de itens fica em `selecao.py`. `baixar.py` confere o md5 e o tamanho de cada arquivo da Poly Haven e o
tamanho de cada ZIP da ambientCG. A data `obtido_em` é a do download, então refazer em outro dia muda o
`acervo.json` e o ZIP: uma release nova leva versão nova.
