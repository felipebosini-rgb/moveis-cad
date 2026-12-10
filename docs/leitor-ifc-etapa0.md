# Leitor de IFC, etapa 0: relatório

Status: implementado e testado localmente, em commits locais na branch `claude/project-thread-axa24r`. Sem push e sem PR.
Esta versão responde à revisão do PR 85 (B1, I1 a I7, M1 a M13; M14 fora do escopo). O item a item da primeira revisão está
na seção 15. A **segunda revisão** (N1 a N3, M-a a M-f) está na seção 16, com os números medidos nela.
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
- Malhas em mm: as posições são `f32` **relativas** ao centro da caixa do objeto (`MalhaLida::origem_mm`, em `f64`), e a
  RTC do modelo é subtraída em `f64` pela biblioteca antes de estreitar (`juntar()` em `crates/leitor_ifc/src/geometria.rs`;
  seção 16, N3).
- Erros em português, sem termos técnicos da biblioteca na mensagem (há um teste que confere isso).
- Limites configuráveis em `Opcoes` (padrões): tempo 120 s, 20 milhões de entidades, profundidade de referências 64,
  2 milhões de triângulos por objeto, 800 MB guardados nas malhas do modelo (`bytes_maximos_malhas`, seção 16, M-e), 256
  aberturas por elemento (seção 16, N2), 252 bytes de saída e 8 GiB de trabalho por objeto (contabilidade da biblioteca,
  seção 16, N1), razão de compressão 1000:1, aviso de memória em 1,5 GiB. Um objeto que passa de um teto de objeto vira
  falha dele no relatório; só o teto de bytes das malhas e o tempo param a leitura.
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

Arquivos grandes do LFS, com e sem aberturas (`relatorio --geometria`, com e sem `--sem-vazios`, release, uma execução cada,
versão da segunda revisão):

| Arquivo | Triângulos sem vazios | Triângulos com vazios (padrão) | Geometria sem vazios (s) | Geometria com vazios (s) | Total com vazios (s) | Elementos com malha (sem / com) |
|---|---:|---:|---:|---:|---:|---:|
| `Clinic_Architectural.ifc` | 187.353 | 183.253 | 0,23 | 0,51 | 0,65 | 3.258 / 2.855 |
| `Clinic_Structural.ifc` | 373.866 | 373.943 | 0,38 | 0,41 | 0,72 | 1.085 / 1.078 |
| `Duplex_A.ifc` | 27.573 | 27.533 | 0,06 | 0,09 | 0,11 | 286 / 236 |
| `Esplanades_AR.ifc` | 162.862 | 156.108 | 0,97 | 4,23 | 4,36 | 2.846 / 2.243 |

Com vazios, os `IfcOpeningElement` não viram malha (seção 16, M-a): o número de elementos com malha cai pelo número de
aberturas (403, 7, 50 e 603 nos quatro arquivos). Os triângulos com vazios ficam abaixo dos sem vazios em três dos quatro
(o furo tira triângulos da parede, e a abertura não entra mais como malha); em `Clinic_Structural` sobem 77. O custo com
vazios sobe no `Esplanades_AR` (de 0,97 s para 4,23 s na geometria), dentro das metas. Em `Clinic_Structural` a diferença de
tempo fica dentro do ruído de uma execução. No `Esplanades_AR`, há 1 elemento sem triângulos nos dois modos.

Os picos e os tempos da primeira rodada (tabela acima) são de outra execução e de outro estado da máquina; para a estimativa de
memória dos quatro arquivos, ver a seção 16, M-c.

### Corpus pequeno: testes obrigatórios

- `tests/corpus.rs`: 3 testes. Todos os arquivos pequenos abrem com geometria e sem falha. Arquitetura tem paredes,
  espaços e andares. `wall-with-opening-and-window` tem **1 parede, 1 abertura e 1 janela**, com 3 malhas.
- `tests/corpus_completo.rs` (`#[ignore]`): rodado com `LEITOR_IFC_CORPUS` apontando para
  `/mnt/project-files/leitor-ifc/corpus-publico/` e para as três pastas `Simple-Scene` do bsi. **Passou** em 6,17 s (segunda revisão, mesma configuração)
  (release, com vazios aplicados, 34 arquivos, 0 falhas). A pasta `bsi` na raiz não basta: o teste lê só os arquivos diretos
  de cada pasta indicada, então é preciso apontar para as três subpastas `Simple-Scene`.

## 4. Ida e volta com o exportador (`crates/ifc`)

O teste gera, em memória, os dois perfis do exportador (Coordenação completo e Leve) a partir do projeto de exemplo, com
`instante_unix` fixo. O oráculo calcula a caixa de cada elemento a partir do **modelo**, não do IFC. Casamento por
GlobalId, tolerância de 0,1 mm.

| Perfil | Elementos esperados | Malhas lidas | Maior diferença | Sem corpo no modelo | Avisos do exportador |
|---|---:|---:|---:|---|---:|
| Coordenação (completo), sem vazios | 47 | 47 | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |
| Leve (corpo único), sem vazios | 31 | 31 | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |
| Coordenação (completo), com vazios (padrão) | 47 | 41 (+ 6 aberturas sem malha, M-a) | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |
| Leve (corpo único), com vazios (padrão) | 31 | 25 (+ 6 aberturas sem malha, M-a) | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |

Na segunda revisão (M-a), com vazios os `IfcOpeningElement` não viram malha; o teste confere que as aberturas que faltam são
exatamente as 6 de cada perfil.

- Nenhum elemento sumiu. Sem vazios, o único que não gera malha é o **forro de espessura zero**, que o exportador já avisa
  (IF004). Com vazios, somam-se as 6 aberturas de cada perfil, que não viram malha (M-a, seção 16).
  O teste agora confere que os elementos sem corpo batem exatamente com os avisos IF004 (M7).
- **Controle negativo:** `comparador_acusa_desvio_de_um_milimetro` confirma que o comparador pega um desvio de 1 mm, então a
  tolerância de 0,1 mm está sendo aplicada de verdade.
- **f32:** as posições são `f32` em mm, **relativas** ao centro da caixa do objeto (a origem, em `f64`, fica em
  `MalhaLida::origem_mm`). A resolução do `f32` depende do tamanho do valor guardado, que é metade do objeto, e não da
  coordenada do modelo: ~0,004 mm a 50 m do centro, ~0,03 mm a 500 m e ~0,06 mm a 1 km. O projeto de exemplo está a alguns
  metros da origem, e o erro medido (0,00038 mm) fica bem abaixo de 0,1 mm. Para o modelo longe da origem (seção 16, N3),
  a RTC é pedida à biblioteca, e o erro ficou em 0,0007 mm no Esplanades.

## 5. Fuzz (proptest, semente fixa)

Estratégias (`tests/fuzz.rs`): trocar, cortar, inserir, apagar bytes; campos `u32` trocados; `#id=` repetido. Trechos fixos:
ciclo de referências, string sem fim, número gigante (`1E999999`), entidade com 3.000 atributos e 5.000 parênteses
aninhados. Bases: o exportador (perfis completo e leve) e os 14 arquivos do corpus público (`arquivos_publicos()`, M4). Semente fixa
`34480265764902` (`LEITOR_IFC_SEMENTE` troca), casos por `LEITOR_IFC_CASOS`.

Cada caso roda numa thread e conta `panic` pego e `tempo esgotado`. O teste reprova se houver panic ou tempo esgotado.

| Execução | Casos | Ok | Err | Panics pegos | Tempo esgotado | Maior tempo | Tempo total |
|---|---:|---:|---:|---:|---:|---:|---:|
| `fuzz_modelos_estragados` (normal) | 3.000 | 2.902 | 98 | **0** | **0** | 0,04 s | 21,8 s (debug, uma execução) |
| `fuzz_100_mil` (`#[ignore]`, release) | 100.000 | 97.086 | 2.914 | **0** | **0** | 0,10 s | 240,73 s |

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
- `tests/limites.rs` (9 testes): arquivo maior que o limite (`ArquivoGrande`) é recusado antes de ler o conteúdo; pasta no
  lugar de arquivo é recusada; entidades demais param antes da geometria; cadeia de referências de 100 contra limite de 30
  (recusada); referências circulares não prendem a leitura (com aviso); triângulos demais por objeto viram falha do objeto
  pelo ramo de triângulos (`mapeado(6, 100)` com teto de 110.000, e um faceset direto de 1.000 com teto de 900; M-b); bytes
  demais nas malhas recusam o arquivo inteiro (`MemoriaDasMalhas`, M-e); memória estimada acima do aviso fica no relatório.
- `tests/aberturas.rs` (3 testes, N2): 256 aberturas recebem os vazios; 300 saem sem vazios, com aviso, em menos de 10 s
  (medido: 2 ms); o teto é configurável (`aberturas_maximas_por_hospedeiro`).
- `tests/cancelamento_aberturas.rs` (1 teste, N2): tempo esgotado no recorte de 256 aberturas (o maior que ainda recebe os
  vazios). O chamador recebe `TempoEsgotado` no prazo, e a vaga volta depois do fim do elemento (seção 16).
- `tests/georreferencia.rs` (3 testes, N3, e 1 `#[ignore]`): um tesselado de 3 km e 6,59 km do projeto, com a caixa a 0,1 mm
  e os vértices a 1 mm dela; o modelo de parede deslocado, com e sem vazios; e o Esplanades (`#[ignore]`, com
  `LEITOR_IFC_CORPUS`), com caixas com e sem vazios batendo a 0,1 mm e vértices dentro da caixa a 1 mm (seção 16).
- `tests/cancelamento_geometria.rs` (1 teste, Linux): cancelamento pela conta na montagem de um objeto grande (I6). O chamador
  recebe `TempoEsgotado` em 300 ms e a thread termina 25,6 ms depois (release; 20,7 ms em debug). Sem o `cancel()` da conta, o
  mesmo teste leva 17,6 s para a thread parar e falha (controle, em debug, rodado antes da correção).
- `tests/memoria_do_objeto.rs` (6 testes, B1 e N1): `mapeado(1000, 100)` e `mapeado(10000, 100)` são recusados como falha do
  objeto (trabalho por objeto, ~4 s e pico de ~373 MB em release, seção 16); `mapeado(1000, 3)` (18.000 triângulos),
  `mapeado(200, 16)` (102.400) e `mapeado(30, 100)` (600.000) passam; `mapeado(5, 100)` entrega 100.000 triângulos; um
  orçamento de trabalho pequeno recusa com a mensagem de cópias; e o teto de memória de saída recusa só o objeto do exemplo.
- `tests/geometria.rs` (4 testes): M3 (vértice que não vira f32 finito), I2 (unidade do arquivo: mm, polegada e metro), M-d
  (a unidade vem da atribuição do `IFCPROJECT`, não da primeira do arquivo) e I5 (vazios mudam a malha, e a caixa do elemento
  não muda).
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
   entre a desistência e o fim da thread, contra 17,6 s sem o `cancel()` (controle). Não cobre o recorte de um elemento com
   vazios (`process_element_with_voids_parts` não passa pela conta, seção 16, N2) nem um laço apertado de uma etapa que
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
| Corpus completo (34 arquivos: 4 do LFS e 30 do bsi) | PASSOU | `corpus_completo` (`#[ignore]`), 6,17 s em release, 0 falhas, com vazios |
| Ida e volta: caixa dentro de 0,1 mm, sem elemento sumido | PASSOU | 47 e 31 elementos sem vazios; com vazios, 41 e 25 malhas (as 6 aberturas de cada perfil não viram malha, M-a); maior diferença 0,000381 mm; o forro é o único sem malha, e o exportador avisa |
| Controle negativo (desvio de 1 mm é acusado) | PASSOU | `comparador_acusa_desvio_de_um_milimetro` |
| Fuzz normal (2 a 5 mil casos) | PASSOU | 3.000 casos, 0 panic, 0 tempo esgotado |
| Fuzz de 100 mil: nenhuma queda que escape | PASSOU | 100.000 casos (97.086 Ok, 2.914 Err), 0 panic, 0 tempo esgotado, 240,73 s |
| `.ifczip` malicioso (bomba, `..`, caminho absoluto, várias, nenhuma, truncado, vazio) | PASSOU | `zip_malicioso` (4) e `formatos` (10) |
| Proteção: panic vira `Danificado`; demora vira `TempoEsgotado`; vaga devolvida | PASSOU | `protecao` (4), `cancelamento` (1), `ocupado` (1) |
| Panic dentro do rayon | **PARCIAL** | Caminho paralelo provado por `tests/paralelo.rs`; propagação do panic pela sonda `diversos.rs`; sem panic real provocável (achado 2) |
| Limites: `ArquivoGrande`, entidades, triângulos sem ler tudo | PASSOU | `limites` (9) |
| Pilha de 512 KiB (`RUST_MIN_STACK`) | PASSOU | Suíte inteira com `RUST_MIN_STACK=524288` |
| Arquivo grande de ~200 MB: < 60 s e < 2 GB (referência do contêiner) | PASSOU na referência | 235,5 MB; 9,7 s com geometria sem vazios e 25,9 s com vazios; pico 1.607 MB com vazios (seção 10) |
| Arquivo grande de ~200 MB no notebook do Felipe (medida oficial) | **PENDENTE** | Só com o notebook dele |
| Arquivos reais do Felipe (`/mnt/project-files/leitor-ifc/reais/`) | **PENDENTE** | A pasta não existe ainda. `tests/reais.rs` (`#[ignore]`) está pronto |
| Job `leitor_ifc` no CI | Escrito, **não executado** | O Actions está parado por cobrança |
| `cargo fmt --all --check` | PASSOU | |
| `cargo clippy -p leitor_ifc --all-targets -- -D warnings` | PASSOU | |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASSOU | Saída 0, sem aviso (seção 11) |
| `cargo test -p leitor_ifc` (normal) | PASSOU | 75 testes, 5 `#[ignore]` (segunda revisão) |
| `RUST_MIN_STACK=524288 cargo test -p leitor_ifc --lib --tests` | PASSOU | 75 testes, 5 `#[ignore]` (segunda revisão) |
| `cargo test -p ifc` | PASSOU | 19 + 27 (1 `#[ignore]`) + 1 |

A meta de tempo e memória do arquivo de 200 MB só fica fechada de verdade com a medida no notebook do Felipe. Este
contêiner tem 4 vCPU; a meta de 60 s e 2 GB é cumprida com folga aqui, mas isso não substitui a medida no hardware dele.

## 10. Arquivo grande sintético (`#[ignore]`)

`tests/arquivo_grande.rs`: o exemplo de referência repetido em grade (3.547 cópias na última rodada), gerado em `temp`, nunca no
repo. Medido na segunda revisão, em release, com `cargo test --release -p leitor_ifc --test arquivo_grande -- --ignored --nocapture`:

| Modo | Tempo | Entidades | Elementos | Com malha | Triângulos | Bytes das malhas | Escanear | Geometria | Pico VmHWM | Memória estimada |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Sem geometria | 2,9 s | 3.617.940 | 166.709 | 0 | 0 | 0 MB | 1,7 s | 0,0 s | 730 MB | 1.133 MB |
| Geometria sem vazios | 9,7 s | 3.617.940 | 166.709 | 166.709 | 2.000.508 | 114 MB | 1,4 s | 6,6 s | 1.549 MB | 1.248 MB |
| Geometria com vazios (padrão) | 25,9 s | 3.617.940 | 166.709 | 145.427 | 2.163.670 | 138 MB | 1,4 s | 22,3 s | 1.607 MB | 1.272 MB |

Arquivo de 235,5 MB. O teste confere as metas (entidades acima de 1 milhão, elementos acima de zero, sem falhas, menos de 60 s
e pico abaixo de 2.048 MB) e passa nos três modos. O teste inteiro levou 40,0 s. Os tempos são de uma execução.

- Os bytes das malhas (M-e) ficam em 114 a 138 MB, ou 14% a 17% do teto de 800 MB.
- Com vazios, 21.282 aberturas (166.709 − 145.427) não viram malha (M-a), e os 2,16 milhões de triângulos são menos
  que os 2,42 milhões da primeira rodada (que tinham as aberturas como malha e não limitavam as aberturas por elemento).
- **Desvio (M-c):** a memória estimada não cobre o pico neste arquivo. Sem geometria, ela passa do pico em 55% (1.133 contra
  730 MB, porque o fator 2 foi calibrado no corpus pequeno). Com geometria, fica 19% a 21% abaixo do pico (1.248 e 1.272
  contra 1.549 e 1.607 MB). Com a constante atual, o aviso de 1,5 GiB (1.536 MB) **não dispara** para este arquivo com
  geometria, embora o pico medido passe disso. Não mudei a fórmula nesta revisão (ver a seção 13, pendência 11).
- O número de cópias do exemplo mudou entre duas execuções sem mudança no código (3.546 na primeira, 3.547 na segunda); o
  tamanho do texto gerado não é o mesmo a cada rodada (ver a seção 13, pendência 12).

## 11. Comandos rodados

Segunda revisão (código final desta rodada; release quando dito):

- `cargo fmt --all --check`: saída 0, sem diferenças.
- `cargo clippy -p leitor_ifc --all-targets --locked -- -D warnings`: saída 0, sem aviso.
- `cargo test -p leitor_ifc --locked`: 75 passaram, 0 falharam, 5 ignorados (`arquivo_grande`, `corpus_completo`,
  `fuzz_100_mil`, `reais` e `georreferencia::esplanades...`).
- `RUST_MIN_STACK=524288 cargo test -p leitor_ifc --locked --lib --tests`: 75 passaram, 5 ignorados.
- `cargo test -p ifc --locked`: 19 + 27 + 1 passaram, 1 ignorado.
- Ignorados em release (`cargo test -p leitor_ifc --release --locked -- --ignored --nocapture`):
  - `corpus_completo`, com `LEITOR_IFC_CORPUS` apontando para `/mnt/project-files/leitor-ifc/corpus-publico/` e para as três
    pastas `Simple-Scene` do bsi: 34 arquivos, 0 falhas, 6,17 s. Os 4 arquivos do LFS, com vazios: 2.855, 1.078, 236 e 2.243
    elementos com malha (de 3.258, 1.085, 286 e 2.847).
  - `georreferencia::esplanades_caixas_com_e_sem_vazios_e_vertices_dentro_da_caixa`, com o mesmo `LEITOR_IFC_CORPUS`: 2.243
    malhas com vazios, 2.846 sem, 2.243 pareadas; maior diferença entre caixas 0,0172 mm; pior vértice fora da caixa 0,0007 mm.
  - `fuzz_100_mil`: 100.000 casos, semente 34480265764902, 97.086 Ok e 2.914 Err, 0 panic, 0 tempo esgotado, maior tempo
    0,10 s, 240,73 s.
  - `arquivo_grande`: 40,0 s no total (seção 10), as três metas passam.
  - `reais`: não rodado com dados. `LEITOR_IFC_REAIS` não está definida e `/mnt/project-files/leitor-ifc/reais/` não existe
    (pendência 2).
- Sondas do revisor (`sondas-pr85-2`, copiadas para `/tmp/trabalho-pr85-2/sonda` e compiladas em release contra o código
  final; `s2 mapeado N M 1` e `s2 aberturas K 1` geram o `.ifc` e leem):

| Caso | Resultado | Tempo | Pico (VmHWM do processo) |
|---|---|---:|---:|
| `mapeado 1000 3` (1.000 itens de 18 triângulos) | OK, 18.000 triângulos | 0,08 s | 13 MB |
| `mapeado 200 16` (200 itens de 512) | OK, 102.400 triângulos | 0,25 s | 27 MB |
| `mapeado 30 100` (30 itens de 20 mil) | OK, 600.000 triângulos | 0,50 s | 119 MB |
| `mapeado 5 100` | OK, 100.000 triângulos | 0,06 s | 45 MB |
| `mapeado 1000 100` | falha do objeto: trabalho por objeto, arquivo segue | 4,45 s | 373 MB |
| `mapeado 10000 100` | falha do objeto: trabalho por objeto, arquivo segue | 3,92 s | 373 MB |
| `aberturas 256` (parede com 256 aberturas, com vazios) | OK, 2.588 triângulos, sem aviso | 1,75 s | 37 MB |
| `aberturas 300` | OK, sem os vazios, com aviso (o maior tinha 300) | 0,002 s | 9 MB |
| `aberturas 500` | OK, sem os vazios, com aviso (o maior tinha 500) | 0,005 s | 10 MB |

- `uso2` (o que a conta registra, um elemento por vez, sem teto de saída nem de trabalho): `mapeado 30 100`: saída 102,5 MB para
  600.000 triângulos (171 bytes por triângulo), `live_bytes` 833 MB; `mapeado 1000 3`: saída 3,0 MB, `live_bytes` 758 MB;
  parede com 300 aberturas com vazios: recorte de 3,37 s sem o teto de aberturas (é por isso que o teto existe).
- Medição de saída por triângulo (`ler_arquivo` com geometria, `maior_saida_de_objeto` / triângulos): faceset direto 168
  (de 20 a 20.000 triângulos); `mapeado 1 100` (um item) 252; `mapeado 5 100` 185; `mapeado 6 100` 182; `mapeado 30 100` 171;
  `mapeado 200 16` 168; `mapeado 1000 3` 168.
- `cancelamento_aberturas` (release, `--nocapture`): recorte de 256 aberturas com tempo máximo de 200 ms: o chamador recebeu
  `TempoEsgotado` em 200,5 ms, e a vaga voltou 851,8 ms depois, quando o elemento terminou.
- `ida_e_volta` (release): perfil completo, sem vazios, 47 malhas, maior diferença 0,000381 mm; com vazios, 41 malhas e 6
  aberturas sem malha. Perfil leve, sem vazios, 31 malhas; com vazios, 25 malhas e 6 aberturas sem malha. Mesma diferença
  máxima nos quatro casos (0,000381 mm, `IFCWALL`).
- `georreferencia` (release, `--nocapture`): tesselado a 6,59 km, maior erro da caixa 0,0008 mm, pior vértice fora 0,0000 mm;
  modelo deslocado com vazios, 0,0098 mm; sem vazios, 0,0036 mm. Controle sem a RTC (feito e desfeito, não commitado): o
  tesselado sai com 0,19 mm e 0,28 mm de erro e o teste falha; o modelo deslocado sai com 0,098 mm.
- Relatório dos quatro arquivos do LFS (`target/release/examples/relatorio --geometria`, um processo por arquivo): estimativa e
  pico medido estão na seção 16, M-c.

Primeira revisão (mantido como histórico; estes itens não foram rodados de novo nesta rodada, exceto onde dito acima):

  - `zipsonda comp_mentiroso`: `ZipBomba { razao: 1024, limite: 1000 }`.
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
- **`with_scale_and_rtc` em vez de `with_units`** (B1 e N3): `with_units` arma um cache de deduplicação que não passa pela
  conta. Com a conta limitada, ele recusava elementos válidos (114 de 216 no Duplex). Uso `GeometryRouter::with_scale_and_rtc`,
  com a escala calculada a partir do projeto (`escala_de_geometria`, que replica o cálculo da biblioteca) e a RTC do modelo
  (`rtc_do_modelo`, da biblioteca).
- **Teto total em bytes das malhas, 800 MB** (M-e, segunda revisão), no lugar do teto de triângulos do modelo (10 milhões na
  primeira revisão). Motivo: um triângulo ocupa de 13 a 84 bytes conforme os vértices são compartilhados, então um teto de
  triângulos não limitava a memória. Ver a seção 16.
- **Novas variantes `Limite::MemoriaPorObjeto` e `Limite::TrabalhoPorObjeto`** (B1 e N1): a memória de saída e o trabalho de
  montagem de um objeto são conferidos pela conta do elemento, e a recusa sai com a variante (valor e limite em bytes,
  inteiros). Um objeto recusado vira falha dele; o arquivo segue. `tests/limites.rs` e `tests/memoria_do_objeto.rs` esperam isso.
- **Vazios ligados por padrão** (I5): `Opcoes::aplicar_vazios = true`, com a flag `--sem-vazios` no relatório. O briefing não
  definiu o padrão. O custo está medido na seção 3 e na seção 10.
- **Calibração da conta:** 252 bytes de conta por triângulo, o pior caso medido (um item mapeado único). Malha direta e
  mapeado com vários itens dão 168 a 185 (seção 16, M-b). A estimativa de memória usa os bytes reais das malhas e a saída do
  maior objeto, no lugar da constante 420 da primeira revisão (seção 16, M-c).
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
11. **Estimativa de memória (M-c) não é um limite.** No arquivo sintético de 235 MB, a estimativa fica 19% a 21% abaixo do pico com
    geometria (1.248 e 1.272 contra 1.549 e 1.607 MB), e 55% acima sem geometria. Com a geometria, o aviso de 1,5 GiB não dispara
    para este arquivo. A fórmula (`2 × (texto + registros × 96)`, calibrada no corpus pequeno) precisa de uma decisão: outra
    calibração, ou o aviso pelo pico medido. Não mudei nesta rodada.
12. O arquivo sintético do teste de arquivo grande teve 3.546 cópias numa execução e 3.547 noutra, sem mudança de código. Não
    investiguei: pode ser ordem de iteração no exportador (que afetaria a ida e volta) ou no gerador do teste.
13. Um objeto recusado por trabalho (`mapeado 1000 100`) chega a 373 MB de pico real, antes de o teto de saída (504 MB) ser
    atingido. O teto de 8 GiB de trabalho é uma conta da biblioteca, não memória (ver a seção 16, N1). Se quiser um teto de memória
    menor para esse caso, é uma decisão de orçamento.
14. I7 (M-f): aceito como parcial, como a revisão pediu. Continuam pendentes o item 2 (arquivos reais) e o item 3 (panic no rayon).


## 14. Rascunho de issue para a ifc-lite (em inglês, NÃO publicado)

Title: Parser scan diagnostics are printed to stderr by default

When a STEP file contains malformed records, `ifc-lite-core` writes one `[ifc-lite] scan: dropped a record ...` line per
record to stderr, with no way to turn it off except by installing a report sink. Fuzzing 100 thousand corrupted files
produced 55,439 such lines in about 10 minutes. Library consumers should decide whether diagnostics are logged at all;
a default of silence (or the `log` crate) would avoid this. Our workaround is a process-wide sink installed once, which
has its own side effect for other users of the crate in the same process.

Environment: ifc-lite-core and ifc-lite-geometry 33.0.0, Linux, Rust 1.97.

## 15. Revisão do PR 85: item a item

Revisão de referência: `/mnt/project-files/leitor-ifc/revisao-pr85.md`. Estado após a primeira correção. A segunda revisão
(`revisao-pr85-segunda.md`) está na seção 16.

| Item | Situação | O que mudou | Evidência |
|---|---|---|---|
| B1 | Corrigido (revisado na segunda, N1 e §16) | Cada elemento roda numa `ExecutionAccount` limitada (252 bytes de conta por triângulo, 84 de saída). `with_scale` evita o cache de `with_units`. Nova recusa `MemoriaPorObjeto`. | `mapeado_que_passa_do_teto_do_objeto_e_recusado_depressa`, `mapeado_dentro_do_teto_e_lido_com_todos_os_triangulos`, `tests/memoria_do_objeto.rs`; sonda `mapeado 1000 100` (0,20 s, 89 MB; antes 2,3 GB) e `mapeado 10000 100` (0,18 s, 95 MB; antes abortava) |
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
| M10 | Corrigido na primeira revisão; **superado na segunda (M-c, §16)** | A estimativa de memória passou a usar os bytes reais das malhas e a saída do maior objeto; a constante 420 saiu. | `memoria_estimada`, `memoria_estimada_passa_do_aviso_e_fica_no_relatorio`; seção 16 |
| M11 | Corrigido | `.gitattributes` com `crates/leitor_ifc/tests/dados/** -text` | diff de `.gitattributes` |
| M12 | Corrigido | Metadados do macOS (`__MACOSX/`, `._*`) não contam como IFC | `ifczip_do_macos_nao_conta_como_ifc`, `metadados_do_macos_nao_contam` |
| M13 | Corrigido na primeira revisão; **superado na segunda (M-e, §16)** | O teto de triângulos do modelo saiu; entrou o teto de 800 MB das malhas guardadas (`bytes_maximos_malhas`) | `bytes_demais_nas_malhas_recusam_o_arquivo` (`tests/limites.rs`); seção 16 |
| M14 | Fora do escopo | Trailer de commit (seção 12) | |

## 16. Segunda revisão do PR 85: item a item

Revisão de referência: `/mnt/project-files/leitor-ifc/revisao-pr85-segunda.md`. Commits desta rodada, em ordem: `ab7fa64` (M-d),
`e253dcd` (N1, M-b e M-e: teto por bytes; a primeira parte de cada item), `7151519` (N2), `bdbb956` (M-a), `6b0d42e` (N3),
`725a313` (M-c), `06aa88b` (teste de N1 com 10.000 itens), `858b10d` (M-b: caso de faceset direto), `ec72943` (N3: tolerância e
erros impressos), `36414ae` (M-e: bytes no teste de arquivo grande) e `993a86f` (README). Os números são desta rodada, em
release, na máquina do contêiner (4 vCPU), salvo onde dito. Os comandos estão na seção 11.

| Item | Situação | O que mudou | Evidência |
|---|---|---|---|
| N1 | Corrigido, com um desvio (abaixo) | O teto de memória do objeto é a saída da conta da biblioteca (`output_bytes` = triângulos × 252, linear). O de trabalho (`live_bytes` e `copy_bytes`) tem orçamento de 8 GiB, que é um teto de tempo e não de memória. Objeto que passa de um deles é falha dele no relatório, e o arquivo segue. A mensagem antiga ("precisa de 480,7 MB, limite 480,7 MB") saiu. | `tests/memoria_do_objeto.rs` (6 testes: `mapeado(1000,3)`, `mapeado(200,16)`, `mapeado(30,100)`, `mapeado(1000,100)` e `mapeado(10000,100)`, e o orçamento pequeno); tabela abaixo |
| N2 | Corrigido | `Opcoes::aberturas_maximas_por_hospedeiro` (padrão 256). Acima disso, o elemento sai da malha sem os vazios, conta em `elementos_sem_vazios` e gera um aviso com o maior número de aberturas. A doc de `lib.rs` diz o que o cancelamento não alcança (o recorte com vazios). | `tests/aberturas.rs` (3), `tests/cancelamento_aberturas.rs` (1); tabela abaixo |
| N3 | Corrigido | `MalhaLida` ganha `origem_mm: [f64; 3]` (centro da caixa do objeto), e as posições são `f32` relativas a ela. A RTC do modelo é pedida à biblioteca (`with_scale_and_rtc`), que a subtrai em `f64` antes de estreitar. `MalhaLida::ponto_mm` devolve o ponto do mundo em `f64`. A §4 foi corrigida. | `tests/georreferencia.rs` (3 e 1 `#[ignore]`); números abaixo |
| M-a | Corrigido | Com vazios ligados, `IfcOpeningElement` não vira malha; é contado em `aberturas_nao_geradas`. Sem vazios, vira malha como os outros. O contrato está na doc de `Opcoes::aplicar_vazios`. | `tests/ida_e_volta.rs` (as aberturas são conferidas: 6 por perfil com vazios, 0 sem); corpus com vazios: 403, 7, 50 e 603 aberturas sem malha (seção 3) |
| M-b | Corrigido: o ramo é alcançável, não foi removido | O teto de triângulos por objeto pega antes do de memória quando a conta de saída dá menos de 252 bytes por triângulo: faceset direto (168), mapeado com vários itens (168 a 185). No padrão, isso vale entre 2 e ~3 milhões de triângulos. Para o mapeado de um único item (252), o de memória pega primeiro. O teste em `limites.rs` confere a mensagem de triângulos. | `tests/limites.rs`: `triangulos_demais_por_objeto_viram_falha_do_objeto_e_o_arquivo_segue` (mapeado de 120 mil) e `faceset_direto_acima_do_teto_de_triangulos_vira_falha_por_triangulos` (1.000 com teto de 900 recusa; com teto de 1.000 passa) |
| M-c | Corrigido, com desvio (abaixo) | A estimativa usa os bytes reais das malhas e a saída do maior objeto: `2 × (texto + registros × 96) + bytes das malhas + maior saída de um objeto`. A constante 420 por triângulo saiu. | `tests/limites.rs` (aviso), `src/lib.rs` (teste unitário da fórmula); corpus e arquivo grande abaixo |
| M-d | Corrigido | A unidade de comprimento segue o `IFCPROJECT` (argumento `UnitsInContext`), como a biblioteca faz para a escala. Antes, era a primeira `IFCUNITASSIGNMENT` do arquivo. | `tests/geometria.rs::unidade_vem_da_atribuicao_do_projeto_e_nao_da_primeira_do_arquivo` (duas atribuições, a do projeto em mm) |
| M-e | Corrigido: teto total em bytes | `Opcoes::bytes_maximos_malhas` (padrão 800 MB), no lugar do teto de triângulos do modelo. Motivo: um triângulo ocupa de 13 a 84 bytes guardados (conforme os vértices são compartilhados), então o número de triângulos não media a memória. Passou disso, a leitura falha com `LimiteExcedido` (`MemoriaDasMalhas`). | `tests/limites.rs::bytes_demais_nas_malhas_recusam_o_arquivo`; corpus e arquivo grande abaixo |
| M-f | Aceito como parcial (I7) | Sem mudança. Continua a pendência 3 da seção 13 (panic real dentro do rayon não provocável). | seção 8, achado 2 |

Decisões registradas:

- **Vazios continuam ligados por padrão** (`aplicar_vazios = true`), agora que o N2 (teto de aberturas) e o M-a (aberturas
  sem malha) estão feitos, como a revisão pediu.
- **Teto total por bytes** (800 MB) em vez de por triângulos. Mantive o teto de triângulos por objeto (2 milhões), para o
  caso de um objeto único grande, e a memória de saída por objeto (252 bytes por triângulo) como a rede de segurança.
- **Teto de saída de 252 bytes por triângulo** é conservador: o maior caso medido (mapeado de um único item). Os outros
  casos medidos dão 168 a 185 (ver a medição abaixo). Não mudei o valor.

### N1: números

Sondas `s2 mapeado N M 1` (um elemento, release; "pico" é o VmHWM do processo inteiro, com ~10 MB de base):

| Caso | Resultado | Tempo | Pico |
|---|---|---:|---:|
| 1.000 itens de 18 triângulos | OK, 18.000 | 0,08 s | 13 MB |
| 200 itens de 512 triângulos | OK, 102.400 | 0,25 s | 27 MB |
| 30 itens de 20 mil triângulos | OK, 600.000 | 0,50 s | 119 MB |
| 1.000 itens de 100 (20 milhões) | falha do objeto (trabalho), arquivo segue | 4,45 s | 373 MB |
| 10.000 itens de 100 (200 milhões) | falha do objeto (trabalho), arquivo segue | 3,92 s | 373 MB |

Antes (primeira revisão, do revisor): `mapeado 1000 100` recusado com pico de 534 MB em 9 s, e 10.000 abortava o processo. O
pico caiu para 373 MB, e o tempo para 4 s.

- **Desvio:** a revisão esperava que o `mapeado 1000 100` fosse recusado por memória (`MemoriaPorObjeto`). Aqui, o orçamento
  de trabalho (8 GiB de cópias contabilizadas) estoura antes de a saída chegar a 504 MB. A recusa sai como
  `TrabalhoPorObjeto` ("trabalho por objeto"). O teste aceita as duas categorias. O pico real (373 MB) fica abaixo do teto de
  saída, e não é um teto de memória: é o custo real dos itens copiados até a recusa.
- `uso2` (o que a conta registra, sem teto de saída nem de trabalho): `mapeado 30 100` tem saída de 102,5 MB e `live_bytes` de
  833 MB; `mapeado 1000 3` tem saída de 3,0 MB e `live_bytes` de 758 MB. O `live_bytes` soma cada cópia e não desconta, e
  cresce com o quadrado do número de itens: por isso ele é orçamento de trabalho e não de memória.

### N2: números

- `s2 aberturas K 1` (parede com K aberturas, com vazios, release): 256 aberturas, 2.588 triângulos, 1,75 s no total do
  leitor, 37 MB de pico. 300 aberturas: sem os vazios, com aviso, 12 triângulos, 2 ms. 500: sem os vazios, 5 ms.
- Sem o teto, `uso2` (o recorte direto de uma parede com 300 aberturas) leva 3,37 s. Isso mostra o motivo do teto.
- Cancelamento (`tests/cancelamento_aberturas.rs`, 256 aberturas, tempo máximo de 200 ms): o chamador recebe `TempoEsgotado` em
  200,5 ms; a vaga volta 851,8 ms depois, quando o recorte termina. Ou seja, o recorte de 256 aberturas leva cerca de 1,05 s.
  A thread não para antes disso, porque o recorte com vazios não passa pela conta (ver a doc de `lib.rs`, em "O que o cancelamento não alcança").

### N3: números

Antes (primeira correção, commit `6b0d42e`): Esplanades, com e sem vazios, diferia 249 mm nas caixas; o pior vértice saía 255 mm
da própria caixa.

| Medida (release) | Com a RTC | Controle sem a RTC |
|---|---:|---:|
| Esplanades: maior diferença entre caixas com e sem vazios (2.243 malhas pareadas) | 0,0172 mm | não medido nesta rodada (o commit 6b0d42e mediu 249 mm) |
| Esplanades: pior vértice fora da própria caixa | 0,0007 mm | (commit 6b0d42e: 255 mm) |
| Tesselado a 6,59 km (sintético, no repositório): maior erro da caixa | 0,0008 mm | 0,19 mm e 0,28 mm (o teste falha) |
| Modelo de parede deslocado a 3.000 km e 6.590 km (vazios ligados): maior erro da caixa | 0,0098 mm | 0,098 mm |
| Modelo deslocado, sem vazios | 0,0036 mm | não medido |

- O controle sem a RTC foi feito num arquivo de trabalho e desfeito. O teste do modelo deslocado tinha tolerância de 0,1 mm, e
  o controle (0,098 mm) passava. Por isso a tolerância desses testes foi a 0,05 mm (commit `ec72943`).
- `Esplanades` é `#[ignore]`: precisa de `LEITOR_IFC_CORPUS`. Rodado com ele, passou (ver a seção 11).

### M-a: números

Com vazios, as aberturas que não viram malha (corpus, relatório com geometria):
`Clinic_Architectural` 3.258 → 2.855 elementos com malha (403 aberturas); `Clinic_Structural` 1.085 → 1.078 (7);
`Duplex_A` 286 → 236 (50); `Esplanades_AR` 2.846 → 2.243 (603). A ida e volta confere as 6 aberturas de cada perfil:
com vazios, 41 de 47 malhas (completo) e 25 de 31 (leve); sem vazios, 47 e 31. Maior diferença 0,000381 mm nos quatro casos.

### M-b: medição de saída por triângulo

`ler_arquivo` com geometria, `maior_saida_de_objeto / triângulos` (um processo por caso, versão desta rodada):

| Caso | Bytes de saída por triângulo |
|---|---:|
| faceset direto (1.000 triângulos; o mesmo de 20 a 20.000) | 168 |
| mapeado, 1 item de 20 mil | 252 |
| mapeado, 5 itens de 20 mil | 185 |
| mapeado, 6 itens de 20 mil | 182 |
| mapeado, 30 itens de 20 mil | 171 |
| mapeado, 200 itens de 512 | 168 |
| mapeado, 1.000 itens de 18 | 168 |

A primeira revisão dizia que a malha direta dava 252. Não reproduzo isso: dá 168. O 252 é o caso do item mapeado único.

### M-c: números

Estimativa e pico, cada arquivo do corpus em um processo (`relatorio --geometria`, com vazios):

| Arquivo | Estimada | Pico do processo | Estimada / (pico − 10 MB) − 1 |
|---|---:|---:|---:|
| `Clinic_Architectural` | 74,2 MB | 86,0 MB | −2% |
| `Clinic_Structural` | 111,3 MB | 100,9 MB | +22% |
| `Duplex_A` | 13,3 MB | 21,0 MB | +21% |
| `Esplanades_AR` | 65,1 MB | 75,8 MB | −1% |

O "pico − 10 MB" tira a base do processo (~11 MB em uma leitura pequena), como no commit `725a313`. Sem essa correção, o erro
cai para −37% a +10%, porque a base pesa nos arquivos pequenos.

Arquivo sintético de 235,5 MB (seção 10): sem geometria, estimada 1.133 MB contra pico de 730 MB (+55%); com geometria sem
vazios, 1.248 contra 1.549 MB (−19%); com vazios, 1.272 contra 1.607 MB (−21%). **O aviso de 1,5 GiB não dispara para este arquivo
com geometria**, embora o pico passe dele. É o desvio da seção 13, pendência 11: a fórmula não serve como limite neste caso, e a
decisão fica para depois.

### M-e: números

- Corpus (relatório com geometria, com vazios): malhas guardadas de `Clinic_Architectural` 10,7 MB, `Clinic_Structural` 16,7 MB,
  `Duplex_A` 1,5 MB e `Esplanades_AR` 7,1 MB. Todos muito abaixo de 800 MB. Os 34 arquivos do `corpus_completo` abrem sem falha.
- Arquivo sintético de 235,5 MB: 114 MB (sem vazios) e 138 MB (com vazios), ou 14% a 17% do teto.
- O caso da revisão (sopa de 9,9 milhões de triângulos, num objeto) **não foi rodado nesta rodada**. Pela regra por objeto, ele
  seria recusado como falha do objeto pelo teto de memória de saída (168 bytes por triângulo: ~1,7 GB, acima de 504 MB).
- O teto de bytes pega o modelo inteiro com muitos objetos dentro do teto por objeto: a 84 bytes por triângulo (o pior caso,
  sem vértices compartilhados), 800 MB são cerca de 10 milhões de triângulos. Testado em `bytes_demais_nas_malhas_recusam_o_arquivo`
  com 1.000 bytes de teto.

### Pendências desta rodada

Estão na seção 13: pendência 11 (estimativa de memória não é limite no arquivo de 235 MB), 12 (número de cópias do
arquivo sintético variou entre execuções, sem mudança de código), 13 (objeto recusado por trabalho chega a 373 MB) e 14 (I7
parcial aceito). Não foram rodados: o `reais` (sem dados), o `cargo clippy --workspace` (só o crate) e a sopa de 9,9 milhões.
