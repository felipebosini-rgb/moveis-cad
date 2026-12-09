# Leitor de IFC, etapa 0: relatório

Status: implementado e testado localmente, em commits locais na branch `claude/project-thread-axa24r`. Sem push e sem PR.
Esta versão responde à revisão do PR 85 (B1, I1 a I7, M1 a M13; M14 fora do escopo). O item a item está na seção 15.
Dois itens do critério ficam **PENDENTE** (ver a seção 13): o arquivo de 200 MB no notebook do Felipe e os arquivos reais.
O panic dentro do rayon ficou **PARCIAL** (seção 8).

## 1. Versão e licença

- `ifc-lite-core` e `ifc-lite-geometry` **33.0.0** (crates.io), fixadas com `=33.0.0` e `default-features = false`.
  Licença **MPL-2.0**. Lista completa das 77 dependências, licenças e revisão de origem em
  `docs/leitor-ifc-licencas.md`.
- `zip` 9.9 (já no workspace), para os `.ifczip`.
- `Cargo.lock`: 288 linhas adicionadas e uma removida (a linha `"glam"` em uma lista de dependências, ajustada pelo Cargo
  ao resolver as versões).
- Dependências de desenvolvimento: `proptest` e `serde_json` (já no workspace, MIT ou Apache-2.0), e os crates internos
  `chapas`, `modelo` e `ifc` (o exportador, usado na ida e volta).
- Nenhuma dependência nova além das aprovadas.

## 2. O que a biblioteca lê

- `ler_arquivo(caminho, &Opcoes)` e `ler_bytes(bytes, &Opcoes)`, devolvendo `Leitura` com `texto`, `relatorio` e `malhas`.
- Formatos: STEP (`.ifc`, com ou sem BOM, com CRLF ou LF), `.ifczip` (um único `.ifc` dentro de um zip).
  Um IFC5 em JSON (`{"header": {"ifcxVersion": ...}}`) é recusado com `FormatoNaoSuportado`, com a mensagem explicando o motivo.
- Esquemas reconhecidos no cabeçalho: IFC2X3, IFC4, IFC4X3 (e `Outro`/`Desconhecido` para o resto).
- Malhas em mm, em `f32` por triângulo, com a origem do objeto somada em `f64` antes da conversão (`juntar()` em
  `crates/leitor_ifc/src/geometria.rs`).
- Erros em português, sem termos técnicos da biblioteca na mensagem (há um teste que confere isso).
- Limites configuráveis em `Opcoes` (padrões): tempo 120 s, 20 milhões de entidades, profundidade de referências 64,
  2 milhões de triângulos por objeto, 10 milhões no total (840 MB de saída a 84 bytes por triângulo), razão de compressão
  1000:1, aviso de memória em 1,5 GiB. O teto por objeto é aplicado pela conta de memória do elemento (seção 15, B1).
  A geometria é opcional (`gerar_geometria`, padrão desligado).
- Leitura protegida: a leitura roda numa thread própria (`leitor_ifc`, 64 MB de pilha) com `catch_unwind`, `recv_timeout`
  e cancelamento compartilhado (`Cancelamento`), que vale entre as etapas e para a conta de recursos de cada elemento da
  geometria (`ExecutionAccount`). Há um contador global de leituras simultâneas (`Ocupado` quando a conta
  está cheia).

## 3. Corpus

Corpus usado, com as licenças conferidas (`docs/leitor-ifc-licencas.md` e `crates/leitor_ifc/tests/dados/publico/ATRIBUICAO.md`):

- `tests/dados/publico/` (no git, 14 arquivos, cópias sem modificação do buildingSMART, CC BY 4.0): os 5 de
  `ISO Spec - ReferenceView_V1.2` e os `Building-Architecture`, `Building-Structural` e `Building-Hvac` de `Simple-Scene`
  nas três versões.
- `/mnt/project-files/leitor-ifc/corpus-publico/` (4 arquivos, Git LFS da comunidade, CC BY 4.0): Duplex, duas clínicas e
  Esplanades. Os sha256 conferem com o briefing. Schependomlaan **não** foi usado (licença só acadêmica).
- `/tmp/corpus-ifc/bsi/` (os demais arquivos `Simple-Scene` das três versões, 30 no total, incluindo os `Infra-*` e
  `Landscaping`). Os grandes não vão para o git: o script `crates/leitor_ifc/ferramentas/baixar-corpus.sh` (e `.ps1`) baixa
  os 25 que faltam e confere o sha256 de cada um. **O script não foi executado**, porque o briefing pede só o corpus já baixado.

O `corpus_completo` lê 34 arquivos (4 do LFS e 30 do bsi, nas três pastas `Simple-Scene`); os 14 do repositório são lidos
pelo `corpus.rs`. Os arquivos do repositório aparecem duas vezes na tabela abaixo (no git e na pasta do bsi), por isso
há nomes repetidos. Todos abrem, com **zero** falhas de elemento e **zero** ciclos de referência.

A tabela abaixo foi medida **sem** aplicar vazios: a rodada é anterior à mudança do padrão para `aplicar_vazios = true`
(o número de triângulos do LFS bate com a leitura `--sem-vazios` de hoje). A comparação com e sem vazios está logo depois da
tabela.

Tabela por arquivo (`relatorio --geometria --formato json`, com o aplicativo do formato texto). O pico de memória é o
`VmHWM` do processo medido em cada leitura, que inclui a base do processo (~70 a 100 MB). Os tempos são de uma única
execução, em release, no contêiner de 4 vCPU:

| Origem | Arquivo | Tamanho (MB) | Esquema | Aplicativo | Entidades | Elementos | Com malha | Falhas | Triângulos | Escanear (s) | Geometria (s) | Pico (MB) |
|---|---|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| LFS (`corpus-publico`) | `Clinic_Architectural.ifc` | 12,40 | IFC2X3 | Autodesk Revit Architecture 2011 | 209259 | 3258 | 3258 | 0 | 187353 | 0,15 | 0,31 | 86 |
| LFS (`corpus-publico`) | `Clinic_Structural.ifc` | 18,18 | IFC2X3 | Autodesk Revit Architecture 2011 | 317671 | 1085 | 1085 | 0 | 373866 | 0,29 | 0,39 | 101 |
| LFS (`corpus-publico`) | `Duplex_A.ifc` | 2,27 | IFC2X3 | Autodesk Revit Architecture 2011 | 38898 | 286 | 286 | 0 | 27573 | 0,02 | 0,07 | 70 |
| LFS (`corpus-publico`) | `Esplanades_AR.ifc` | 11,55 | IFC2X3 | ARCHICAD-64 | 189422 | 2847 | 2846 | 0 | 162862 | 0,09 | 1,30 | 82 |
| Repositório (`tests/dados/publico`) | `ifc2x3-building-architecture.ifc` | 0,09 | IFC2X3 | IFC manager for sketchup | 2046 | 14 | 14 | 0 | 1170 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc2x3-building-hvac.ifc` | 0,07 | IFC2X3 | IFC manager for sketchup | 1625 | 5 | 5 | 0 | 1064 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc2x3-building-structural.ifc` | 0,10 | IFC2X3 | IFC manager for sketchup | 2454 | 16 | 16 | 0 | 1496 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-building-architecture.ifc` | 0,14 | IFC4 | IFC manager for sketchup | 371 | 14 | 14 | 0 | 1170 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-building-hvac.ifc` | 0,11 | IFC4 | IFC manager for sketchup | 152 | 5 | 5 | 0 | 1064 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-building-structural.ifc` | 0,18 | IFC4 | IFC manager for sketchup | 339 | 16 | 16 | 0 | 1496 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-referencia-basin-tessellation.ifc` | 0,01 | IFC4 | ggRhinoIFC - Geometry Gym Plug-in for Rhino3d | 44 | 1 | 1 | 0 | 234 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-referencia-column-straight-rectangle-tessellation.ifc` | 0,00 | IFC4 | - | 26 | 1 | 1 | 0 | 12 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-referencia-tessellated-item.ifc` | 0,00 | IFC4 | IFC text editor | 29 | 1 | 1 | 0 | 12 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-referencia-tessellation-with-individual-colors.ifc` | 0,00 | IFC4 | ggRhinoIFC - Geometry Gym Plug-in for Rhino3d | 32 | 1 | 1 | 0 | 12 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4-referencia-wall-with-opening-and-window.ifc` | 0,01 | IFC4 | Test Application | 127 | 3 | 3 | 0 | 36 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4x3-building-architecture.ifc` | 0,14 | IFC4X3 | IFC manager for sketchup | 369 | 14 | 14 | 0 | 1170 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4x3-building-hvac.ifc` | 0,11 | IFC4X3 | IFC manager for sketchup | 152 | 5 | 5 | 0 | 1064 | 0,00 | 0,00 | 82 |
| Repositório (`tests/dados/publico`) | `ifc4x3-building-structural.ifc` | 0,18 | IFC4X3 | IFC manager for sketchup | 339 | 16 | 16 | 0 | 1496 | 0,00 | 0,00 | 82 |
| bsi, IFC 2x3 `Simple-Scene` | `Building-Architecture.ifc` | 0,09 | IFC2X3 | IFC manager for sketchup | 2046 | 14 | 14 | 0 | 1170 | 0,00 | 0,00 | 82 |
| bsi, IFC 2x3 `Simple-Scene` | `Building-Hvac.ifc` | 0,07 | IFC2X3 | IFC manager for sketchup | 1625 | 5 | 5 | 0 | 1064 | 0,00 | 0,00 | 82 |
| bsi, IFC 2x3 `Simple-Scene` | `Building-Landscaping.ifc` | 0,50 | IFC2X3 | IFC manager for sketchup | 13161 | 6 | 6 | 0 | 4824 | 0,01 | 0,01 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Building-Structural.ifc` | 0,10 | IFC2X3 | IFC manager for sketchup | 2454 | 16 | 16 | 0 | 1496 | 0,00 | 0,00 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Infra-Bridge.ifc` | 0,77 | IFC2X3 | IFC manager for sketchup | 17813 | 48 | 48 | 0 | 13292 | 0,01 | 0,01 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Infra-Electrical.ifc` | 0,07 | IFC2X3 | IFC manager for sketchup | 1659 | 4 | 4 | 0 | 1040 | 0,00 | 0,00 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Infra-Landscaping.ifc` | 1,13 | IFC2X3 | IFC manager for sketchup | 27419 | 101 | 101 | 0 | 20190 | 0,01 | 0,02 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Infra-Plumbing.ifc` | 0,18 | IFC2X3 | IFC manager for sketchup | 4336 | 27 | 27 | 0 | 6792 | 0,00 | 0,00 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Infra-Rail.ifc` | 0,10 | IFC2X3 | IFC manager for sketchup | 2195 | 73 | 73 | 0 | 2120 | 0,00 | 0,00 | 83 |
| bsi, IFC 2x3 `Simple-Scene` | `Infra-Road.ifc` | 0,17 | IFC2X3 | IFC manager for sketchup | 3608 | 65 | 65 | 0 | 2576 | 0,00 | 0,00 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Building-Architecture.ifc` | 0,14 | IFC4 | IFC manager for sketchup | 371 | 14 | 14 | 0 | 1170 | 0,00 | 0,00 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Building-Hvac.ifc` | 0,11 | IFC4 | IFC manager for sketchup | 152 | 5 | 5 | 0 | 1064 | 0,00 | 0,00 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Building-Landscaping.ifc` | 1,02 | IFC4 | IFC manager for sketchup | 141 | 6 | 6 | 0 | 4811 | 0,00 | 0,01 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Building-Structural.ifc` | 0,18 | IFC4 | IFC manager for sketchup | 339 | 16 | 16 | 0 | 1496 | 0,00 | 0,00 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Infra-Bridge.ifc` | 1,66 | IFC4 | IFC manager for sketchup | 919 | 48 | 48 | 0 | 13292 | 0,00 | 0,03 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Infra-Electrical.ifc` | 0,11 | IFC4 | IFC manager for sketchup | 214 | 4 | 4 | 0 | 1040 | 0,00 | 0,00 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Infra-Landscaping.ifc` | 2,24 | IFC4 | IFC manager for sketchup | 1186 | 101 | 101 | 0 | 20190 | 0,00 | 0,05 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Infra-Plumbing.ifc` | 0,33 | IFC4 | IFC manager for sketchup | 443 | 27 | 27 | 0 | 6792 | 0,00 | 0,01 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Infra-Rail.ifc` | 0,16 | IFC4 | IFC manager for sketchup | 727 | 73 | 73 | 0 | 2120 | 0,00 | 0,00 | 83 |
| bsi, IFC 4 `Simple-Scene` | `Infra-Road.ifc` | 0,26 | IFC4 | IFC manager for sketchup | 1051 | 65 | 65 | 0 | 2584 | 0,00 | 0,01 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Building-Architecture.ifc` | 0,14 | IFC4X3 | IFC manager for sketchup | 369 | 14 | 14 | 0 | 1170 | 0,00 | 0,00 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Building-Hvac.ifc` | 0,11 | IFC4X3 | IFC manager for sketchup | 152 | 5 | 5 | 0 | 1064 | 0,00 | 0,00 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Building-Landscaping.ifc` | 1,02 | IFC4X3 | IFC manager for sketchup | 141 | 6 | 6 | 0 | 4811 | 0,00 | 0,01 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Building-Structural.ifc` | 0,18 | IFC4X3 | IFC manager for sketchup | 339 | 16 | 16 | 0 | 1496 | 0,00 | 0,00 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Infra-Bridge.ifc` | 1,66 | IFC4X3 | IFC manager for sketchup | 902 | 48 | 48 | 0 | 13292 | 0,00 | 0,03 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Infra-Electrical.ifc` | 0,11 | IFC4X3 | IFC manager for sketchup | 214 | 4 | 4 | 0 | 1040 | 0,00 | 0,00 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Infra-Landscaping.ifc` | 2,24 | IFC4X3 | IFC manager for sketchup | 1186 | 101 | 101 | 0 | 20190 | 0,00 | 0,04 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Infra-Plumbing.ifc` | 0,33 | IFC4X3 | IFC manager for sketchup | 443 | 27 | 27 | 0 | 6792 | 0,00 | 0,01 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Infra-Rail.ifc` | 0,15 | IFC4X3 | IFC manager for sketchup | 726 | 73 | 73 | 0 | 2120 | 0,00 | 0,00 | 83 |
| bsi, IFC 4.3 `Simple-Scene` | `Infra-Road.ifc` | 0,25 | IFC4X3 | IFC manager for sketchup | 894 | 65 | 65 | 0 | 2584 | 0,00 | 0,01 | 83 |

Totais da tabela (sem vazios): 8.665 elementos de construção, 926.832 triângulos, zero falhas. O único elemento sem malha é um em
`Esplanades_AR.ifc` (2.847 elementos, 2.846 com malha). Não investiguei qual é (pendência). O arquivo de referência
`column-straight-rectangle-tessellation` usa escala 0,0254 (polegadas) e foi lido com essa escala.

Arquivos grandes do LFS, com e sem aberturas (`relatorio --geometria`, com e sem `--sem-vazios`, release, uma execução cada):

| Arquivo | Triângulos sem vazios | Triângulos com vazios (padrão) | Geometria sem vazios (s) | Geometria com vazios (s) | Total com vazios (s) |
|---|---:|---:|---:|---:|---:|
| `Clinic_Architectural.ifc` | 187.353 | 193.777 | 0,27 | 0,46 | 0,64 |
| `Clinic_Structural.ifc` | 373.866 | 374.403 | 0,43 | 0,39 | 0,72 |
| `Duplex_A.ifc` | 27.573 | 28.413 | 0,06 | 0,11 | 0,14 |
| `Esplanades_AR.ifc` | 162.862 | 172.416 | 1,17 | 4,51 | 4,66 |

As aberturas mudam a malha (mais triângulos nos cortes) e o custo sobe no `Esplanades_AR` (de 1,2 s para 4,5 s na geometria).
Continua dentro das metas. Em `Clinic_Structural` a diferença de tempo fica dentro do ruído de uma execução. Em todos os casos
o número de elementos com malha é o mesmo com e sem vazios (o único sem triângulos no `Esplanades_AR` aparece nos dois).

### Corpus pequeno: testes obrigatórios

- `tests/corpus.rs`: 3 testes. Todos os arquivos pequenos abrem com geometria e sem falha. Arquitetura tem paredes,
  espaços e andares. `wall-with-opening-and-window` tem **1 parede, 1 abertura e 1 janela**, com 3 malhas.
- `tests/corpus_completo.rs` (`#[ignore]`): rodado com `LEITOR_IFC_CORPUS` apontando para
  `/mnt/project-files/leitor-ifc/corpus-publico/` e para as três pastas `Simple-Scene` do bsi. **Passou** em 6,84 s
  (release, com vazios aplicados, 34 arquivos, 0 falhas). A pasta `bsi` na raiz não basta: o teste lê só os arquivos diretos
  de cada pasta indicada, então é preciso apontar para as três subpastas `Simple-Scene`.

## 4. Ida e volta com o exportador (`crates/ifc`)

O teste gera, em memória, os dois perfis do exportador (Coordenação completo e Leve) a partir do projeto de exemplo, com
`instante_unix` fixo. O oráculo calcula a caixa de cada elemento a partir do **modelo**, não do IFC. Casamento por
GlobalId, tolerância de 0,1 mm.

| Perfil | Elementos esperados | Malhas lidas | Maior diferença | Sem corpo no modelo | Avisos do exportador |
|---|---:|---:|---:|---|---:|
| Coordenação (completo) | 47 | 47 | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |
| Leve (corpo único) | 31 | 31 | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |

- Nenhum elemento sumiu. O único que não gera malha é o **forro de espessura zero**, que o exportador já avisa (IF004).
  O teste agora confere que os elementos sem corpo batem exatamente com os avisos IF004 (M7).
- **Controle negativo:** `comparador_acusa_desvio_de_um_milimetro` confirma que o comparador pega um desvio de 1 mm, então a
  tolerância de 0,1 mm está sendo aplicada de verdade.
- **f32:** as posições são guardadas em `f32` em metros, relativas à origem do objeto (que vai em `f64`). A precisão do `f32`
  é de ~9,5e-7 m (~0,00095 mm) para coordenadas entre 8 e 16 m, e cresce com a distância da origem local: a 0,5 a 1 km, a
  resolução do `f32` é ~0,06 a 0,12 mm, perto da tolerância. O projeto de exemplo está a alguns metros da origem, então o erro
  medido (0,00038 mm) fica bem abaixo de 0,1 mm. Para modelos com coordenadas locais muito grandes, a tolerância pode
  precisar de revisão. Registro como risco, não como defeito do teste.

## 5. Fuzz (proptest, semente fixa)

Estratégias (`tests/fuzz.rs`): trocar, cortar, inserir, apagar bytes; campos `u32` trocados; `#id=` repetido. Trechos fixos:
ciclo de referências, string sem fim, número gigante (`1E999999`), entidade com 3.000 atributos e 5.000 parênteses
aninhados. Bases: o exportador (perfis completo e leve) e os 14 arquivos do corpus público (`arquivos_publicos()`, M4). Semente fixa
`34480265764902` (`LEITOR_IFC_SEMENTE` troca), casos por `LEITOR_IFC_CASOS`.

Cada caso roda numa thread e conta `panic` pego e `tempo esgotado`. O teste reprova se houver panic ou tempo esgotado.

| Execução | Casos | Ok | Err | Panics pegos | Tempo esgotado | Maior tempo | Tempo total |
|---|---:|---:|---:|---:|---:|---:|---:|
| `fuzz_modelos_estragados` (normal) | 3.000 | 2.902 | 98 | **0** | **0** | 0,04 s | 21,8 s (debug, uma execução) |
| `fuzz_100_mil` (`#[ignore]`, release) | 100.000 | 97.086 | 2.914 | **0** | **0** | 0,04 s | 227,22 s |

A contagem mudou em relação à rodada anterior (97.459 Ok e 2.541 Err), porque as bases mudaram (M4): agora são 14 arquivos do
corpus público além do exportador, e o aninhamento de 5.000 parênteses entra em `IFCBUILDINGELEMENTPROXY` e
`IFCPRODUCTDEFINITIONSHAPE`. Os casos são mais pesados, por isso o tempo subiu. Nenhuma das execuções teve panic pego nem
tempo esgotado. O teste agora reprova nesses dois casos.

O total de 100 mil é a soma das estratégias, mas o teste não imprime a contagem por estratégia. Se for preciso, é
um ajuste pequeno.

## 6. `.ifczip` malicioso

- `tests/zip_malicioso.rs` (4 testes): zip bomba com razão acima da configurada, zip bomba com a razão padrão (1000:1,
  40 MB de zeros), tamanho declarado mentiroso (o diretório central diz pouco, o conteúdo real é grande; o limite real é
  aplicado), e zip com 4.100 entradas (acima de 4.096).
- `tests/formatos.rs` (10 testes): BOM, IFC5 JSON recusado, texto qualquer, STEP sem `DATA`, sem entidades, zip com um
  `.ifc`, zip sem `.ifc`, zip com várias `.ifc`, zip vazio, nomes com caminho (`../../x.ifc` e caminho absoluto), zip truncado,
  tamanho declarado acima do limite.
- Caminhos com `..` e absolutos são reduzidos ao nome final (`nome_final`), contando `/` e `\` como separadores.

## 7. Proteção, limites, cancelamento, ocupado

- `tests/protecao.rs` (4 testes): panic na leitura vira `Danificado` com o texto guardado; carga que não é texto também vira
  `Danificado`; leitor lento é cancelado e o chamador volta no prazo (`TempoEsgotado`); leitura real cancelada no meio não
  prende quem chamou (200.000 registros extras).
- `tests/cancelamento.rs` (1 teste, Linux): `TempoEsgotado` e a thread `leitor_ifc` termina.
- `tests/ocupado.rs` (1 teste): a vaga fica ocupada até a thread terminar; depois, `Ocupado` some.
- `tests/limites.rs` (7 testes): arquivo maior que o limite (`ArquivoGrande`) é recusado antes de ler o conteúdo; pasta no
  lugar de arquivo é recusada; entidades demais param antes da geometria; cadeia de referências de 100 contra limite de 30
  (recusada); referências circulares não prendem a leitura (com aviso); triângulos demais por objeto e no total param a
  geometria; memória estimada acima do aviso fica no relatório.
- `tests/cancelamento_geometria.rs` (1 teste, Linux): cancelamento pela conta na montagem de um objeto grande (I6). O chamador
  recebe `TempoEsgotado` em 300 ms e a thread termina 25,6 ms depois (release; 20,7 ms em debug). Sem o `cancel()` da conta, o
  mesmo teste leva 17,6 s para a thread parar e falha (controle, em debug, rodado antes da correção).
- `tests/memoria_do_objeto.rs` (3 testes, B1): `mapeado(1000, 100)` (507 KB) é recusado com `MemoriaPorObjeto` em 0,20 s;
  `mapeado(5, 100)` entrega 100.000 triângulos; o teto total de 50.000 recusa o modelo mesmo com um objeto dentro do teto.
- `tests/geometria.rs` (3 testes): M3 (vértice que não vira f32 finito), I2 (unidade do arquivo: mm, polegada e metro) e I5
  (vazios mudam a malha, e a caixa do elemento não muda).
- `tests/paralelo.rs` (1 teste, Linux, I7): `IfcFacetedBrep` com 63 faces não cria thread do pool do rayon (2 threads antes e
  depois); com 64 faces o pool nasce (2 para 6 threads).
- Panic dentro do rayon: não há teste que provoque o panic dentro do worker. Ver a seção 8, achado 2.

## 8. Achados da biblioteca (ifc-lite 33.0.0)

1. **Diagnósticos no stderr por padrão.** O scanner escreve `[ifc-lite] scan: dropped a record...` no stderr. No fuzz de
   100 mil, sem tratamento, o processo imprimiu **55.439 linhas em ~10 min**. Contornei com `set_report_sink`, instalado uma
   vez por processo (`Once`), que descarta a mensagem e conta os eventos via `scan_report_events`. Efeito colateral:
   o sink é global ao processo, então outro código que use a ifc-lite no mesmo processo também passa a ter o sink
   nosso.
2. **Geometria usa rayon** (`par_iter` em `faceted_plan` para `IfcFacetedBrep`, a partir de 64 faces, `PAR_FACE_THRESHOLD`).
   O `leitor_ifc` não depende de rayon diretamente (é transitivo). Evidência de que o panic propaga: a sonda `diversos.rs`
   (rayon puro, fora do repo) faz um panic num worker, e `join` devolve `Err` com o texto do panic na thread chamadora, que é
   onde o `catch_unwind` da leitura fica. Evidência de que o caminho paralelo é exercitado: `tests/paralelo.rs`.
   Não consegui provocar um panic real dentro desse caminho: 60.000 casos de `IfcFacetedBrep` com 64 faces (coordenadas extremas,
   cópias) e 60.000 com `IFCFACEBOUND` nas tampas, todos sem panic (`pan`). A biblioteca não tem gancho para injetar falha no
   worker (`set_alt_triangulator` fica atrás da feature `triangulation-alt`, que não está ligada), e rayon como dev-dependency
   exige aprovação. Fica **parcial**.
3. **Cancelamento pela conta do elemento.** A ifc-lite não tem flag própria, mas `ExecutionAccount::cancel()` é consultado pela
   biblioteca nos pontos de parada da montagem. A conta de cada elemento está ligada ao cancelamento compartilhado
   (`Cancelamento`), então a desistência ou o tempo esgotado param também a montagem de um objeto (I6). Medido: 25,6 ms (release)
   entre a desistência e o fim da thread, contra 17,6 s sem o `cancel()` (controle). Não cobre um laço apertado de uma etapa que
   não passa pela conta.
4. **Um panic derruba a leitura inteira.** Não há isolamento por elemento: um panic ao decodificar um único objeto vira
   `Danificado` para o arquivo todo, com o texto guardado.
5. **Erros de geometria** são contados em `elementos_com_falha` e listados no relatório (zero no corpus).
6. **Escala de unidades.** A escala vem de `IFCSIUNITT` (`.LENGTHUNIT.`) e do arquivo de referência em polegadas; ambas foram
   lidas certo.
7. **Pico de memória** (`VmHWM`) é do processo inteiro e inclui a base de ~70 a 100 MB. Use como ordem de grandeza.

## 9. Critério de aprovado, item a item

| Item | Resultado | Evidência |
|---|---|---|
| Versão e licença da ifc-lite registradas | PASSOU | 33.0.0, MPL-2.0, `docs/leitor-ifc-licencas.md` |
| Corpus pequeno: todos abrem, sem falha, com geometria | PASSOU | `tests/corpus.rs` (3), 14 arquivos do repositório |
| Contagens mínimas (wall-with-opening: 1 parede, 1 abertura, 1 janela) | PASSOU | `parede_com_abertura_e_janela_tem_uma_de_cada` |
| Corpus completo (34 arquivos: 4 do LFS e 30 do bsi) | PASSOU | `corpus_completo` (`#[ignore]`), 6,84 s em release, 0 falhas, com vazios |
| Ida e volta: caixa dentro de 0,1 mm, sem elemento sumido | PASSOU | 47 e 31 elementos; maior diferença 0,000381 mm; o forro é o único sem malha, e o exportador avisa |
| Controle negativo (desvio de 1 mm é acusado) | PASSOU | `comparador_acusa_desvio_de_um_milimetro` |
| Fuzz normal (2 a 5 mil casos) | PASSOU | 3.000 casos, 0 panic, 0 tempo esgotado |
| Fuzz de 100 mil: nenhuma queda que escape | PASSOU | 100.000 casos (97.086 Ok, 2.914 Err), 0 panic, 0 tempo esgotado, 227,22 s |
| `.ifczip` malicioso (bomba, `..`, caminho absoluto, várias, nenhuma, truncado, vazio) | PASSOU | `zip_malicioso` (4) e `formatos` (10) |
| Proteção: panic vira `Danificado`; demora vira `TempoEsgotado`; vaga devolvida | PASSOU | `protecao` (4), `cancelamento` (1), `ocupado` (1) |
| Panic dentro do rayon | **PARCIAL** | Caminho paralelo provado por `tests/paralelo.rs`; propagação do panic pela sonda `diversos.rs`; sem panic real provocável (achado 2) |
| Limites: `ArquivoGrande`, entidades, triângulos sem ler tudo | PASSOU | `limites` (7) |
| Pilha de 512 KiB (`RUST_MIN_STACK`) | PASSOU | Suíte inteira com `RUST_MIN_STACK=524288` |
| Arquivo grande de ~200 MB: < 60 s e < 2 GB (referência do contêiner) | PASSOU na referência | 235,5 MB; 10,1 s com geometria sem vazios e 26,5 s com vazios; pico 1.637 MB com vazios (seção 10) |
| Arquivo grande de ~200 MB no notebook do Felipe (medida oficial) | **PENDENTE** | Só com o notebook dele |
| Arquivos reais do Felipe (`/mnt/project-files/leitor-ifc/reais/`) | **PENDENTE** | A pasta não existe ainda. `tests/reais.rs` (`#[ignore]`) está pronto |
| Job `leitor_ifc` no CI | Escrito, **não executado** | O Actions está parado por cobrança |
| `cargo fmt --all --check` | PASSOU | |
| `cargo clippy -p leitor_ifc --all-targets -- -D warnings` | PASSOU | |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASSOU | Saída 0, sem aviso (seção 11) |
| `cargo test -p leitor_ifc` (normal) | PASSOU | 61 testes, 4 `#[ignore]` |
| `RUST_MIN_STACK=524288 cargo test -p leitor_ifc --lib --tests` | PASSOU | 61 testes, 4 `#[ignore]` |
| `cargo test -p ifc` | PASSOU | 19 + 27 (1 `#[ignore]`) + 1 |

A meta de tempo e memória do arquivo de 200 MB só fica fechada de verdade com a medida no notebook do Felipe. Este
contêiner tem 4 vCPU; a meta de 60 s e 2 GB é cumprida com folga aqui, mas isso não substitui a medida no hardware dele.

## 10. Arquivo grande sintético (`#[ignore]`)

`tests/arquivo_grande.rs`: o exemplo de referência repetido em grade (3.547 cópias), gerado em `temp`, nunca no repo.

| Modo | Tempo | Entidades | Elementos | Com malha | Triângulos | Escanear | Geometria | Pico VmHWM | Memória estimada |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Sem geometria | 3,1 s | 3.617.940 | 166.709 | 0 | 0 | 1,7 s | 0,0 s | 729 MB | 567 MB |
| Geometria sem vazios | 10,1 s | 3.617.940 | 166.709 | 166.709 | 2.000.508 | 1,5 s | 6,2 s | 1.545 MB | 1.368 MB |
| Geometria com vazios (padrão) | 26,5 s | 3.617.940 | 166.709 | 166.709 | 2.419.054 | 1,6 s | 22,5 s | 1.637 MB | 1.536 MB |

Arquivo de 235,5 MB. Medido em release com `cargo test --release -p leitor_ifc --test arquivo_grande -- --ignored`, que confere
as metas (entidades acima de 1 milhão, elementos acima de zero, sem falhas, menos de 60 s e pico abaixo de 2.048 MB). O teste
inteiro levou 41,3 s. Os tempos são de uma execução. Numa rodada anterior, sem vazios e antes dos ajustes da revisão, a
leitura com geometria levou 9,1 s e o pico foi de 1.407 MB. Com vazios, a geometria custa cerca de 2,4 vezes mais, e as
duas configurações cabem nas metas. A memória estimada com vazios (1.536 MB) fica a 94% do pico medido (1.637 MB). Na estimativa antiga ela era cerca de metade do pico (M10).

## 11. Comandos rodados

- `cargo fmt --all --check`: sem diferenças (depois de `cargo fmt -p leitor_ifc`, que reformatou só o crate).
- `cargo clippy -p leitor_ifc --all-targets --locked -- -D warnings`: limpo (`Finished`, saída 0).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: limpo (saída 0, 1 min 36 s).
- `cargo test -p leitor_ifc --locked`: 61 passaram, 0 falharam, 4 ignorados (`arquivo_grande`, `corpus_completo`, `fuzz_100_mil`, `reais`).
- `RUST_MIN_STACK=524288 cargo test -p leitor_ifc --lib --tests --locked`: 61 passaram, 4 ignorados.
- `cargo test -p ifc --locked`: 19 + 27 + 1 passaram, 1 ignorado.
- Ignorados em release (`cargo test --release --locked`):
  - `corpus_completo`, com `LEITOR_IFC_CORPUS` apontando para `/mnt/project-files/leitor-ifc/corpus-publico/` e para as três
    pastas `Simple-Scene` do bsi: 34 arquivos, 0 falhas, 6,84 s.
  - `fuzz_100_mil`: 100.000 casos, semente 34480265764902, 0 panic, 0 tempo esgotado, maior tempo 0,04 s, 227,22 s.
  - `arquivo_grande`: 41,3 s no total (seção 10).
  - `reais`: não rodado com dados. `LEITOR_IFC_REAIS` não está definida e `/mnt/project-files/leitor-ifc/reais/` não existe.
    Sem a variável, o teste passa sem ler nada (pendência 2).
- Sondas do revisor, recompiladas contra o código corrigido (fora do repo, em `/tmp/trabalho-pr85/sonda`):
  - `mapeado 1000 100`: `LimiteExcedido { qual: MemoriaPorObjeto, valor: 504001480, limite: 504000000 }` em 0,20 s, pico 89 MB
    (antes: 2,3 GB).
  - `mapeado 10000 100`: a mesma recusa em 0,18 s, pico 95 MB (antes: o processo abortava por falta de memória).
  - `zipsonda comp_mentiroso`: `ZipBomba { razao: 1024, limite: 1000 }`.
  - `zipsonda declarado_mentiroso`: `ZipInvalido` com "File is larger than its declared uncompressed size" (a crate `zip` recusa).
  - `sonda esquema_outro IFC2X2_FINAL`: Ok sem malha e com o aviso de esquema não reconhecido.
  - `sonda data_mesma_linha`: `ENDSEC; DATA;` na mesma linha e arquivo só com CR: 1 malha, 8 triângulos.
  - `sonda naofinito`: REAL fora do intervalo do double recusado na admissão (1 falha no elemento; o resto do arquivo segue).
  - `sonda ciclo_placement`: 1 ciclo, o elemento vira falha "placement chain is cyclic", o arquivo segue.
  - `sonda ciclo_mapa`: 1 ciclo com aviso e 1 elemento sem malha.
  - `sonda aninhado`: Ok, 1 elemento sem malha, sem falha.
  - `sonda muitos`: 10 malhas, 2.000 triângulos, 0 falhas.
  - `diversos` (rayon): `join=Ok(Err(Some("panic no worker")))`, ou seja, o panic do worker chega à thread chamadora como `Err`.

## 12. Desvios do briefing e por quê

- **Perfil `dev` com `opt-level = 2` para `ifc-lite-core` e `ifc-lite-geometry`** (no `Cargo.toml` da raiz). Sem isso, o fuzz
  normal levava 68 s em debug e com o ajuste levou 19 s. Não afeta o código do projeto, só as duas dependências.
- **`texto` é `Arc<Vec<u8>>`**, não `Vec<u8>`, para compartilhar o texto entre o relatório e as malhas sem copiar.
- **Sink global de diagnósticos** (achado 1): o `set_report_sink` é por processo. Mantive, porque sem ele o stderr fica
  inutilizável, mas registro como efeito colateral.
- **Trailer de commit:** o briefing pede `Co-Authored-By: Claude Opus 5.5`. A atribuição do sistema desta sessão é
  **Claude Haiku 5.5** (modelo real desta execução). Usei a do sistema e deixo o conflito para você decidir. É o M14 da
  revisão, fora do escopo desta correção.
- **`with_scale` em vez de `with_units`** (B1): `with_units` arma um cache de deduplicação que não passa pela conta. Com a
  conta limitada, ele recusava elementos válidos (114 de 216 no Duplex). Uso `GeometryRouter::with_scale(escala)`, com a escala
  calculada a partir do projeto (`escala_de_geometria`, que replica o cálculo da biblioteca).
- **Teto total padrão de 10 milhões** (M13) em vez de 50 milhões: 840 MB de saída a 84 bytes por triângulo.
- **Nova variante `Limite::MemoriaPorObjeto`** (B1): o teto de triângulos por objeto agora é aplicado pela conta de memória do
  elemento, então a recusa sai com essa variante (valor e limite em bytes, inteiros). `tests/limites.rs` foi ajustado para
  esperar isso.
- **Vazios ligados por padrão** (I5): `Opcoes::aplicar_vazios = true`, com a flag `--sem-vazios` no relatório. O briefing não
  definiu o padrão. O custo está medido na seção 3 e na seção 10.
- **Calibração da conta:** 252 bytes de conta por triângulo (3 × 84 de saída), medidos com um item mapeado e com malha
  triangulada direta. A memória medida por triângulo é de 408 bytes, e a constante de estimativa é 420 (M10).
- **Teste de diagnóstico** (string sem fim gerando aviso): não foi adicionado. O fuzz cobre a string sem fim, mas não há
  asserção específica do aviso.
- **Script de download não executado** (`baixar-corpus.sh`/`.ps1`): só conferi a sintaxe do `.sh` com `bash -n`. O `.ps1` não
  foi testado porque `pwsh` não está instalado.
- **CI** (`.github/workflows/ci.yml`): job `leitor_ifc` copiado do `leitor_dwg` (cache `leitor-ifc`, Linux em PR, Linux e
  Windows na main, com pilha reduzida no Linux). Os jobs `verificar` (linhas 77 e 101) excluem `leitor_ifc` do
  `cargo test --workspace`. O clippy do workspace continua cobrindo o crate. Sem como ver rodar: o Actions está parado.

## 13. Pendências

1. Medida oficial: arquivo de ~200 MB no notebook do Felipe (meta < 60 s e < 2 GB).
2. Arquivos reais em `/mnt/project-files/leitor-ifc/reais/` (ainda não existem; `tests/reais.rs` pronto).
3. Panic real dentro do rayon: não provocável com as entradas testadas, e a biblioteca não tem gancho para isso. Para um teste
   direto seria preciso rayon como dev-dependency (exige aprovação) ou um gancho na `ifc-lite` (achado 2).
4. Cancelamento de um laço que não passa pela conta de recursos da biblioteca (achado 3).
5. Licença de cada fixture `.ifc` da ifc-lite (não entram no binário; não verificadas).
6. Confirmar a origem do fork `christof2304/ifc-lite@2cf6747b` citado em `conic_axis_tests.rs:73` (sem rede nesta tarefa).
7. Testar o `.ps1` no Windows (sem `pwsh` aqui) e rodar o job `leitor_ifc` quando o Actions voltar.
8. Aviso de licenças de terceiros (MIT, Apache-2.0, BSD, ISC, Zlib) em distribuição binária: pendência da etapa em que o
   leitor entrar num binário distribuído.
9. Investigar o elemento sem malha em `Esplanades_AR.ifc`.
10. Pico de memória por leitura: hoje é do processo (VmHWM). Se for preciso um número por leitura, medir com alocador próprio.

## 14. Rascunho de issue para a ifc-lite (em inglês, NÃO publicado)

Title: Parser scan diagnostics are printed to stderr by default

When a STEP file contains malformed records, `ifc-lite-core` writes one `[ifc-lite] scan: dropped a record ...` line per
record to stderr, with no way to turn it off except by installing a report sink. Fuzzing 100 thousand corrupted files
produced 55,439 such lines in about 10 minutes. Library consumers should decide whether diagnostics are logged at all;
a default of silence (or the `log` crate) would avoid this. Our workaround is a process-wide sink installed once, which
has its own side effect for other users of the crate in the same process.

Environment: ifc-lite-core and ifc-lite-geometry 33.0.0, Linux, Rust 1.97.

## 15. Revisão do PR 85: item a item

Revisão de referência: `/mnt/project-files/leitor-ifc/revisao-pr85.md`. Estado após esta correção.

| Item | Situação | O que mudou | Evidência |
|---|---|---|---|
| B1 | Corrigido | Cada elemento roda numa `ExecutionAccount` limitada (252 bytes de conta por triângulo, 84 de saída). `with_scale` evita o cache de `with_units`. Nova recusa `MemoriaPorObjeto`. | `mapeado_que_passa_do_teto_do_objeto_e_recusado_depressa`, `mapeado_dentro_do_teto_e_lido_com_todos_os_triangulos`, `tests/memoria_do_objeto.rs`; sonda `mapeado 1000 100` (0,20 s, 89 MB; antes 2,3 GB) e `mapeado 10000 100` (0,18 s, 95 MB; antes abortava) |
| I1 | Corrigido | Razão da zip bomba usa `bytes.len()` do `.ifczip` como denominador | `compactado_mentiroso_nao_esconde_a_zip_bomba`; sonda `zipsonda comp_mentiroso` (razão 1024) |
| I2 | Corrigido | Unidade segue IFCUNITASSIGNMENT; trata IFCSIUNIT e IFCCONVERSIONBASEDUNIT | `unidade_de_comprimento_sai_do_arquivo_e_a_escala_acompanha` (mm, polegada 0,0254, metro) |
| I3 | Corrigido | `encontrar_token_data`: DATA precedido por início, espaço, tab, LF, CR ou `;` | `token_data_aceita_linha_unica_e_so_cr`, `secao_de_dados_em_linha_unica_ou_so_com_cr_abre`; sonda `data_mesma_linha` |
| I4 | Corrigido | Esquema fora dos três conhecidos gera aviso e não finge geometria | `esquema_fora_dos_tres_conhecidos_avisa_e_nao_finge_geometria`; sonda `esquema_outro IFC2X2_FINAL` |
| I5 | Corrigido (padrão ligado) | `aplicar_vazios = true` por padrão; `--sem-vazios` no relatório; custo medido | `vazios_mudam_a_malha_e_a_caixa_do_elemento_nao_muda`; seções 3 e 10 |
| I6 | Corrigido | Pedido de cancelamento chama `cancel()` na conta do elemento em montagem | `tempo_esgotado_para_a_montagem_de_um_objeto_grande`; 25,6 ms (release) contra 17,6 s no controle sem `cancel()` |
| I7 | Parcial | Caminho paralelo provado (64 faces cria o pool, 63 não); propagação do panic pela sonda `diversos`; nenhum panic real provocável | `caminho_paralelo_so_entra_a_partir_de_64_faces`; `pan` com 120.000 casos, 0 panic |
| M1 | Corrigido | Laço por bloco extraído para `ler_com_limites` e testado direto | `laco_de_bloco_recusa_conteudo_real_acima_do_limite`, `laco_de_bloco_recusa_razao_real_acima_da_maxima` |
| M2 | Corrigido | `checked_add` no prazo | `tempo_maximo_enorme_nao_derruba_a_leitura` |
| M3 | Corrigido | Vértice não finito remove os triângulos que o usam (com remapeamento de índices); checagem de f64 e f32 finitos depois do ×1000 | `vertice_que_nao_vira_f32_finito_some_com_seus_triangulos_e_os_outros_ficam_certos` |
| M4 | Corrigido | Fuzz reprova em panic e em tempo esgotado; 14 bases do corpus; aninhamento de 5.000 em IFCBUILDINGELEMENTPROXY e IFCPRODUCTDEFINITIONSHAPE | `tests/fuzz.rs`; fuzz de 100 mil com 0 panic |
| M5 | Corrigido | Corpus e reais exigem pelo menos um arquivo quando a variável está definida | `tests/corpus_completo.rs`, `tests/reais.rs` |
| M6 | Corrigido | Arquivo grande com asserções de metas | `arquivo_grande_sintetico_tempo_e_memoria` |
| M7 | Corrigido | Elementos sem corpo conferidos contra os avisos IF004; controle negativo pelo `conferir` | `tests/ida_e_volta.rs`, `comparador_acusa_desvio_de_um_milimetro` |
| M8 | Corrigido | Profundidade conferida ao empilhar, não só na volta | `conferir_pilha` (teste unitário em `escaneio.rs`) |
| M9 | Registrado, não corrigido | Sink global de diagnósticos continua; efeito colateral na seção 8, achado 1 | seção 8 |
| M10 | Corrigido | `memoria_estimada = texto + registros×96 + triângulos×420` (medido 408 bytes por triângulo) | `memoria_estimada`, `memoria_estimada_passa_do_aviso_e_fica_no_relatorio`; arquivo grande: estimada 1.368 MB para pico de 1.545 MB |
| M11 | Corrigido | `.gitattributes` com `crates/leitor_ifc/tests/dados/** -text` | diff de `.gitattributes` |
| M12 | Corrigido | Metadados do macOS (`__MACOSX/`, `._*`) não contam como IFC | `ifczip_do_macos_nao_conta_como_ifc`, `metadados_do_macos_nao_contam` |
| M13 | Corrigido | Teto total padrão de 10 milhões (840 MB de saída a 84 bytes por triângulo) | `TRIANGULOS_MAXIMOS_TOTAL` em `opcoes.rs`; `teto_total_de_triangulos_recusa_o_modelo_mesmo_com_um_objeto_dentro_do_teto` |
| M14 | Fora do escopo | Trailer de commit (seção 12) | |
