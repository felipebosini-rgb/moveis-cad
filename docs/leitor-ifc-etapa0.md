# Leitor de IFC, etapa 0: relatório

Status: implementado e testado localmente, em commits locais na branch `claude/project-thread-axa24r`. Sem push e sem PR.
Dois itens do critério ficam **PENDENTE** (ver a seção 13): o arquivo de 200 MB no notebook do Felipe e os arquivos reais.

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
  2 milhões de triângulos por objeto, 50 milhões no total, razão de compressão 1000:1, aviso de memória em 1,5 GiB.
  A geometria é opcional (`gerar_geometria`, padrão desligado).
- Leitura protegida: a leitura roda numa thread própria (`leitor_ifc`, 64 MB de pilha) com `catch_unwind`, `recv_timeout`
  e cancelamento por `AtomicBool` entre as etapas. Há um contador global de leituras simultâneas (`Ocupado` quando a conta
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

O total do corpus é de 48 leituras (4 LFS, 14 do repositório e 30 do bsi). Os arquivos do repositório aparecem duas vezes
(no git e na pasta do bsi), por isso a tabela tem nomes repetidos. Todos abrem, com **zero** falhas de elemento e
**zero** ciclos de referência.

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

Totais: 8.665 elementos de construção, 926.832 triângulos, zero falhas. O único elemento sem malha é um em
`Esplanades_AR.ifc` (2.847 elementos, 2.846 com malha). Não investiguei qual é (pendência). O arquivo de referência
`column-straight-rectangle-tessellation` usa escala 0,0254 (polegadas) e foi lido com essa escala.

### Corpus pequeno: testes obrigatórios

- `tests/corpus.rs`: 3 testes. Todos os arquivos pequenos abrem com geometria e sem falha. Arquitetura tem paredes,
  espaços e andares. `wall-with-opening-and-window` tem **1 parede, 1 abertura e 1 janela**, com 3 malhas.
- `tests/corpus_completo.rs` (`#[ignore]`): rodado com `LEITOR_IFC_CORPUS` apontando para
  `/mnt/project-files/leitor-ifc/corpus-publico/` e para as três pastas `Simple-Scene` do bsi. **Passou** em 3,57 s
  (release). Os resultados por arquivo estão na tabela acima.

## 4. Ida e volta com o exportador (`crates/ifc`)

O teste gera, em memória, os dois perfis do exportador (Coordenação completo e Leve) a partir do projeto de exemplo, com
`instante_unix` fixo. O oráculo calcula a caixa de cada elemento a partir do **modelo**, não do IFC. Casamento por
GlobalId, tolerância de 0,1 mm.

| Perfil | Elementos esperados | Malhas lidas | Maior diferença | Sem corpo no modelo | Avisos do exportador |
|---|---:|---:|---:|---|---:|
| Coordenação (completo) | 47 | 47 | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |
| Leve (corpo único) | 31 | 31 | 0,000381 mm (`IFCWALL`) | forro de espessura zero: 1 | 2 |

- Nenhum elemento sumiu. O único que não gera malha é o **forro de espessura zero**, que o exportador já avisa (IF004).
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
aninhados. Bases: o exportador completo, o perfil leve e a parede com corpo. Semente fixa
`34480265764902` (`LEITOR_IFC_SEMENTE` troca), casos por `LEITOR_IFC_CASOS`.

Cada caso roda numa thread e conta `panic` pego e `tempo esgotado`. O teste reprova se houver panic ou tempo esgotado.

| Execução | Casos | Ok | Err | Panics pegos | Tempo esgotado | Maior tempo | Tempo total |
|---|---:|---:|---:|---:|---:|---:|---:|
| `fuzz_modelos_estragados` (normal) | 3.000 | 2.920 | 80 | **0** | **0** | 0,02 s | 16,9 a 18,1 s (debug, com `ifc-lite` em opt-level 2) |
| `fuzz_100_mil` (`#[ignore]`, release) | 100.000 | 97.459 | 2.541 | **0** | **0** | 0,04 s | 168,21 s (execução final) |

A execução de 100 mil foi feita duas vezes com a mesma semente: uma antes do ajuste final de clippy (173,47 s) e outra com o
código final (168,21 s). As duas dão exatamente 97.459 Ok e 2.541 Err. Não há quedas que escaparam.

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
- Panic dentro do rayon: **não testado diretamente** (ver a seção 8).

## 8. Achados da biblioteca (ifc-lite 33.0.0)

1. **Diagnósticos no stderr por padrão.** O scanner escreve `[ifc-lite] scan: dropped a record...` no stderr. No fuzz de
   100 mil, sem tratamento, o processo imprimiu **55.439 linhas em ~10 min**. Contornei com `set_report_sink`, instalado uma
   vez por processo (`Once`), que descarta a mensagem e conta os eventos via `scan_report_events`. Efeito colateral:
   o sink é global ao processo, então outro código que use a ifc-lite no mesmo processo também passa a ter o sink
   nosso.
2. **Geometria usa rayon** (`par_iter` em `faceted_plan` para `IfcFacetedBrep`). O `leitor_ifc` não depende de rayon
   diretamente (é transitivo). Um panic num worker volta para a thread chamadora, então o `catch_unwind` deveria pegá-lo,
   mas **não há teste direto** para isso. Pendência; a inclusão de rayon como dev-dependency exige aprovação.
3. **Sem cancelamento interno.** A ifc-lite não consulta flag de cancelamento. O nosso cancelamento só acontece entre as
   etapas (escanear e geometria por objeto). Um objeto de geometria muito pesado não é interrompido no meio.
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
| Corpus completo (LFS e bsi, 48 leituras) | PASSOU | `corpus_completo` (`#[ignore]`), 3,57 s em release |
| Ida e volta: caixa dentro de 0,1 mm, sem elemento sumido | PASSOU | 47 e 31 elementos; maior diferença 0,000381 mm; o forro é o único sem malha, e o exportador avisa |
| Controle negativo (desvio de 1 mm é acusado) | PASSOU | `comparador_acusa_desvio_de_um_milimetro` |
| Fuzz normal (2 a 5 mil casos) | PASSOU | 3.000 casos, 0 panic, 0 tempo esgotado |
| Fuzz de 100 mil: nenhuma queda que escape | PASSOU | 100.000 casos, 0 panic, 0 tempo esgotado, 168,21 s |
| `.ifczip` malicioso (bomba, `..`, caminho absoluto, várias, nenhuma, truncado, vazio) | PASSOU | `zip_malicioso` (4) e `formatos` (10) |
| Proteção: panic vira `Danificado`; demora vira `TempoEsgotado`; vaga devolvida | PASSOU | `protecao` (4), `cancelamento` (1), `ocupado` (1) |
| Panic dentro do rayon | **PENDENTE** | Sem teste direto (achado 2) |
| Limites: `ArquivoGrande`, entidades, triângulos sem ler tudo | PASSOU | `limites` (7) |
| Pilha de 512 KiB (`RUST_MIN_STACK`) | PASSOU | Suíte inteira com `RUST_MIN_STACK=524288` |
| Arquivo grande de ~200 MB: < 60 s e < 2 GB (referência do contêiner) | PASSOU na referência | 235,5 MB, 9,1 s e pico 1.407 MB com geometria (ver a seção 10) |
| Arquivo grande de ~200 MB no notebook do Felipe (medida oficial) | **PENDENTE** | Só com o notebook dele |
| Arquivos reais do Felipe (`/mnt/project-files/leitor-ifc/reais/`) | **PENDENTE** | A pasta não existe ainda. `tests/reais.rs` (`#[ignore]`) está pronto |
| Job `leitor_ifc` no CI | Escrito, **não executado** | O Actions está parado por cobrança |
| `cargo fmt --all --check` | PASSOU | |
| `cargo clippy -p leitor_ifc --all-targets -- -D warnings` | PASSOU | |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASSOU | Sem nenhum aviso (seção 11) |
| `cargo test -p leitor_ifc` (normal) | PASSOU | 43 testes, 4 `#[ignore]` |
| `RUST_MIN_STACK=524288 cargo test -p leitor_ifc --lib --tests` | PASSOU | 43 testes |
| `cargo test -p ifc` | PASSOU | 19 + 27 (1 `#[ignore]`) + 1 |

A meta de tempo e memória do arquivo de 200 MB só fica fechada de verdade com a medida no notebook do Felipe. Este
contêiner tem 4 vCPU; a meta de 60 s e 2 GB é cumprida com folga aqui, mas isso não substitui a medida no hardware dele.

## 10. Arquivo grande sintético (`#[ignore]`)

`tests/arquivo_grande.rs`: o exemplo de referência repetido em grade (3.547 cópias), gerado em `temp`, nunca no repo.

| Modo | Tempo | Entidades | Elementos | Com malha | Triângulos | Escanear | Geometria | Pico VmHWM | Memória estimada |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Sem geometria | 3,3 s | 3.617.940 | 166.709 | 0 | 0 | 2,0 s | 0,0 s | 729 MB | 567 MB |
| Com geometria | 9,1 s | 3.617.940 | 166.709 | 166.709 | 2.000.508 | 1,8 s | 5,2 s | 1.407 MB | 681 MB |

Arquivo de 235,5 MB. Medido em release. Numa rodada anterior, antes dos ajustes de clippy, a leitura com geometria levou 11,3 s.

## 11. Comandos rodados

- `cargo fmt --all --check`: sem diferenças.
- `cargo clippy -p leitor_ifc --all-targets --locked -- -D warnings`: limpo.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: limpo (2 min 51 s).
- `cargo test -p leitor_ifc --locked`: 43 passaram, 4 ignorados (`arquivo_grande`, `corpus_completo`, `fuzz_100_mil`, `reais`).
- `RUST_MIN_STACK=524288 cargo test -p leitor_ifc --locked --lib --tests`: 43 passaram.
- `cargo test -p ifc --locked`: 19 + 27 + 1 passaram, 1 ignorado.

## 12. Desvios do briefing e por quê

- **Perfil `dev` com `opt-level = 2` para `ifc-lite-core` e `ifc-lite-geometry`** (no `Cargo.toml` da raiz). Sem isso, o fuzz
  normal levava 68 s em debug e com o ajuste levou 19 s. Não afeta o código do projeto, só as duas dependências.
- **`texto` é `Arc<Vec<u8>>`**, não `Vec<u8>`, para compartilhar o texto entre o relatório e as malhas sem copiar.
- **Sink global de diagnósticos** (achado 1): o `set_report_sink` é por processo. Mantive, porque sem ele o stderr fica
  inutilizável, mas registro como efeito colateral.
- **Trailer de commit:** o briefing pede `Co-Authored-By: Claude Opus 5.5`. A atribuição do sistema desta sessão é
  **Claude Haiku 5.5** (modelo real desta execução). Usei a do sistema e deixo o conflito para você decidir.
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
3. Teste direto de panic dentro do rayon (achado 2).
4. Cancelamento dentro de um objeto de geometria pesado (achado 3): depende de upstream ou de um limite por objeto.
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
