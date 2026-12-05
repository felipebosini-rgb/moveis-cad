# Conversão de DWG para o documento do CAD 2D (etapa 1 do leitor de DWG)

Pacote `crates/leitor_dwg`, módulo `conversao`. Pega o desenho que a `acadrust` 0.6.9 leu (etapa 0, leitura protegida) e entrega um `modelo::Documento2D`, o **mesmo** documento que `cad2d::ler_dxf` entrega. O DWG é só leitura: a saída do programa continua sendo DXF e PDF.

## API

```rust
// Do disco ou da memória, já convertido (leitura protegida + conversão):
let desenho = leitor_dwg::ler_desenho_arquivo(caminho, &Opcoes::default())?;
desenho.documento   // modelo::Documento2D
desenho.avisos      // Vec<String>, em português, sem repetição
desenho.relatorio   // contagens e tempos da leitura (etapa 0)

// Só a conversão, de um CadDocument que você já tem:
let c = leitor_dwg::converter(&cad_document); // Conversao { documento, avisos }
```

`ler_desenho_arquivo` e `ler_desenho_bytes` rodam a conversão dentro de `catch_unwind`: um panic inesperado vira `Erro::Danificado` (detalhe começando por `conversão:`), nunca derruba o programa. `converter` e `converter_com_versao` **não** têm esse `catch_unwind`: quem as chama direto (com um `CadDocument` próprio) trata o panic. A conversão roda na thread de quem chamou, **fora do tempo máximo e fora da trava de uma leitura por vez**: o tempo máximo e a trava valem só para a leitura do arquivo (README do pacote). Em um desenho de 12 mil cotas associativas a conversão leva cerca de 0,1 s em build de release (era quadrática: 8 s com 32 mil cotas) (as buscas por handle e por entidade usam tabelas montadas uma vez).

## Garantias

1. **Mesmo resultado do leitor de DXF.** As convenções são as do `cad2d` (graus, cor, espessura, extrusão, alinhamento de texto, bloco anônimo `*D` das cotas...). O teste `conversao_oraculo` grava o mesmo desenho em DWG e em DXF pela `acadrust`, converte o DWG, lê o DXF com o `cad2d` e exige documentos iguais (menos os Ids e as diferenças da seção abaixo), de R13 (AC1012) a 2018 (AC1032).
2. **Nada se perde em silêncio.** O que o documento não representa é contado por tipo e vira o aviso `Entidades do DWG não convertidas (tipo: quantidade): ...`.
3. **Nenhum número `NaN` ou infinito** entra no documento: a entidade que traz um é descartada e contada (`primeiro_numero_invalido()` do documento convertido é sempre `None`).
4. **Sem panic por dado do arquivo**: nada de `unwrap`/`expect`/indexação sobre dado do arquivo; teste de arquivos estragados passa pela leitura e pela conversão.

## Mapeamento (DWG -> `Documento2D`)

| DWG (`acadrust`) | Documento | Notas |
|---|---|---|
| `$INSUNITS`, `$LTSCALE` | `unidade`, `escala_tipos_linha` | |
| código da versão | `versao_lida` | do relatório da leitura (ex.: `AC1032`) |
| `Layer` | `Camada` | cor ACI (RGB vira ACI aproximado + `cor_rgb`), `ligada` = não desligada, congelada, travada, tipo de linha, espessura, `imprime`; camada de referência externa é pulada |
| `LineType` | `TipoLinha` | só os traços; elemento com texto ou forma avisa |
| `TextStyle` | `EstiloTexto` | inclinação em graus; estilo de arquivo de formas é pulado |
| `DimStyle` | `EstiloCota` | variáveis pelo código de grupo do DXF (mesmo conjunto que o gravador de DXF da acadrust escreve); setas (341 a 344) e estilo de texto (340) pelo nome |
| `BlockRecord` | `Bloco` | `*Dn` das cotas entra como bloco anônimo; referência externa e nome repetido são pulados com aviso |
| espaço do modelo | `modelo` | |
| `Layout` + bloco do papel | `Folha` | ordem da aba; `folha_ativa` = a do bloco `*Paper_Space`; entidades do papel sem `Layout` vão para a folha "Layout1" com aviso |
| `Line`, `Circle`, `Arc`, `Point`, `Solid` | `Linha`, `Circulo`, `Arco`, `PontoCad`, `Solido` | ângulos em graus |
| `LwPolyline`, `Polyline2D` simples | `Polilinha` | a antiga só se simples (sem ajuste de curva/spline/malha/3D), como no DXF |
| `Text`, `AttributeDefinition`, `MText` | `Texto`, `DefinicaoAtributo`, `TextoMultilinha` | `ponto_alinhamento` só com alinhamento diferente do padrão |
| `Insert` + `AttributeEntity` | `Insercao` + `Atributo` | MINSERT lido só com a primeira cópia, com aviso |
| `Hatch` | `Hachura` | contornos de polilinha e bordas linha/arco/elipse/spline; elipse: parâmetro vira ângulo circular; gradiente e MPOLYGON não; associativa vira não associativa, com aviso |
| `Dimension` (7 tipos) | `Cota` | grupos como o gravador de DXF; medida linear/alinhada dividida pelo DIMLFAC; ajustes da cota (XDATA `ACAD`/`DSTYLE`) |
| DIMASSOC | `Cota::ligacoes`, `tem_associacao` | só ligação 1 para 1 a entidade da mesma lista (modelo ou mesma folha); ponta encadeada, interseção, caminho externo ou alvo em bloco ficam soltas, com aviso (a mesma regra do leitor de DXF) |
| `Viewport` | `Janela` | contorno de recorte por Id (polilinha ou círculo da mesma folha); camadas congeladas na janela pelo nome |
| `Ellipse`, `Spline`, `Face3D`, `Ray`, `XLine`, `Solid` TRACE | `Forma2D::Guardada` | grupos do DXF, na ordem do DXF (`numero_dxf`) |

Propriedades comuns de toda entidade: camada, cor (ACI e `cor_rgb`), tipo de linha (`ByLayer` vira vazio), escala do tipo, espessura em centésimos de mm (-1 camada, -2 bloco, -3 padrão), invisível e normal (`extrusao`).

## Não convertido (contado e avisado)

MULTILEADER, MLINE, TOLERANCE, IMAGE, WIPEOUT, TABLE, SHAPE, MESH, sólidos ACIS (3DSOLID, REGION, BODY), HELIX, camadas de fundo (UNDERLAY), OLE2FRAME, POLYLINE 3D/malha/ajustada, cota de comprimento de arco (`ARC_DIMENSION`) e radial grande (`LARGE_RADIAL_DIMENSION`), MPOLYGON, VIEWPORT fora do papel. É o que o leitor de DXF também não lê. **A LEADER é lida desde a etapa 3C** (`Forma2D::Chamada`, `conversao/chamada.rs`; antes era contada aqui). Nos 7 desenhos reais de teste os não convertidos (medidos antes da 3C) foram só LEADER, MULTILEADER, MLINE, POLYLINE 3D, 3DSOLID e OLE2FRAME (0,0% a 0,5% das entidades).

## Diferenças conhecidas DWG x DXF (aceitas e documentadas)

- `Folha::grupos` e `Janela::grupos` (configuração de impressão e grupos do viewport em DXF) ficam **vazios**: o DWG não traz grupos de DXF e a conversão não inventa. O gravador de DXF do `cad2d` usa os campos já convertidos.
- DWG R13 e R14 não têm espessura de linha: toda entidade vira "por camada" e a camada "padrão". O DWG desses tempos também não guarda a medida da cota: a conversão usa a medida geométrica.
- Em R13 e R14 as setas personalizadas dos estilos de cota se perdem (o gravador de DXF da acadrust só as escreve como nomes que o leitor de DXF ignora); do R2000 em diante entram (341 a 344).
- Cota ordenada (R2000 em diante): a `acadrust` 0.6.9 descarta a medida guardada no DWG e a recalcula pela geometria. A conversão multiplica pelo DIMLFAC (o AutoCAD guarda a medida com o fator); o DXF gravado pela própria `acadrust` leva a medida sem o fator, então o oráculo só confere a ordenada com DIMLFAC 1.
- Em R13 e R14 o fator de espaçamento de linha do MTEXT não é lido pela `acadrust`.
- Hachura com gradiente vira hachura sólida, sem aviso (o leitor de DXF faz o mesmo).
- Número não finito: o desenho que o tem é descartado (contado); ponto base de bloco vira a origem, e ajuste de cota, `$LTSCALE` e ligação de cota com número inválido são descartados, todos com aviso.
- Um LAYOUT que aponta para um bloco comum converte as entidades duas vezes (só em arquivo hostil).
- A cota sem bloco (`nome_bloco` vazio) é convertida, mas **não é gravada** no DXF do `cad2d` (regra do documento, `Cota::nome_bloco`).

## Pendências

- Chamadas: a LEADER é lida (etapa 3C); a MULTILEADER e as linhas múltiplas (MLINE) dependem de o documento representá-las.
- `Folha::grupos` com os dados de impressão (papel, escala, margens): quando a tela de impressão precisar.
- Setas de R13 e R14 (`dimblk*_name`).
- Leitura em processo filho para arquivo hostil (recomendação da etapa 0).
- **Oráculo independente**: os dois lados do oráculo saem do mesmo `CadDocument` da `acadrust`, então ele não vê quando a biblioteca lê errado o sentido de um campo do DWG (a medida da ordenada é um exemplo). Falta confirmar com pares DWG + DXF gerados no AutoCAD (roteiro em `crates/leitor_dwg/ferramentas/autocad/`), começando pela elipse da hachura, a ordem dos grupos 10 e 15 do diâmetro, a rotação do MTEXT, a ordenada e as setas de R13/R14. É pré-requisito para dizer "mesmo resultado do leitor de DXF" para arquivos de verdade.

## Decisões técnicas

- `serde_json` entrou como dependência de desenvolvimento do `leitor_dwg` (testes do oráculo); já era do workspace (aprovado na revisão do PR).
- O oráculo cobre dois desenhos: o básico (`documento_de_teste`, R13 a 2018) e o "rico" (`comum/rico.rs`: texto girado/inclinado/espelhado, alinhamentos, atributos, camadas desligada e congelada, hachura com elipse, POLYLINE antiga, janelas com giro; R2000 a 2018), com conferência do alvo do contorno das janelas por posição.

## Como rodar

```
cargo test -p leitor_dwg                      # tudo, inclusive o oráculo e a robustez
CONVERSAO_FILTRO=hachura,cota cargo test -p leitor_dwg --test conversao_oraculo   # só algumas formas
LEITOR_DWG_REAIS=<pasta> cargo test -p leitor_dwg --release --test conversao_reais -- --ignored --nocapture
cargo run -p leitor_dwg --release --example converter -- <pasta-ou-arquivo> [--dxf <saída>]
```

Arquivos reais nunca entram no repositório; a saída dos testes e do exemplo é só de números e nomes fixos de forma.
