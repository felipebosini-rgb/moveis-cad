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
- Teto total: 400 MiB. Um arquivo: 64 MiB.
- A vista usa a versão 1K (mip) dos céus e materiais; a exportação usa a versão 2K (2048 px no lado maior).

O programa só **lê** esta pasta. Ela fica ao lado do executável (ou, em depuração, aqui no repositório).

## Gerar o pacote (curadoria)

Quem cura o acervo tem os originais numa pasta de entrada e roda, sem rede:

```
cargo run -p acervo --release --features curadoria --bin curadoria-acervo -- <lista.json> <entrada> <saida>
```

- `lista.json`: os metadados de cada item, sem os arquivos (formato na documentação de `acervo::curadoria`).
- `entrada/<id com "/" trocado por "__">/`: os originais, com os nomes `cor`, `relevo`, `rugosidade`
  (`.jpg`, `.jpeg` ou `.png`), `ceu.hdr`, `objeto.glb` e `valores.json`. Relevo é normal map em convenção
  OpenGL (eixo Y para cima).
- A saída traz `acervo.json` e `acervo-v1.zip` (o pacote da release). Mesma entrada, mesmo ZIP, byte a byte.

## Baixar o pacote

```
python3 scripts/acervo/baixar_pacote.py              # baixa a release indicada em acervo/release.json
python3 scripts/acervo/baixar_pacote.py --zip <ZIP>  # usa um ZIP local (montar o instalador ou testar)
```

O script confere bytes e sha256 durante o download, recusa entradas fora do manifesto (e entradas
criptografadas ou com método de compressão não aceito) e extrai a pasta só depois de tudo conferir. Antes de
gravar, recusa destino com link simbólico ou junction (não grava fora de `acervo/`), e confere os tipos e as
regras de caminho do `acervo.json` e do `release.json`. Testes:
`python3 -I -m unittest discover -s scripts/acervo -p "test_*.py"` (a partir da raiz do repositório).

**Ainda não há release**: o arquivo `release.json` ainda não existe, então o script sai com a mensagem
"o acervo ainda não foi publicado" (código 2). Quando o ZIP for publicado, este arquivo é criado na pasta,
com o formato:

```json
{ "versao": "acervo-v1", "arquivo": "acervo-v1.zip", "url": "https://...", "sha256": "...", "bytes": 0 }
```

Ele fixa o hash do ZIP: o download que não bater com ele é recusado.
