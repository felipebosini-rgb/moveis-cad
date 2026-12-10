# Conversão de IFC para objetos nativos (etapa 1 do leitor de IFC, PR 2)

Pacote `crates/leitor_ifc`, módulo `conversao`. Pega o arquivo que a leitura protegida da etapa 0 já abriu e entrega os objetos nativos do `modelo` (`Nivel`, `Ambiente`, `Comodo`, `Parede`, `Abertura`, `Piso`, `Forro`), mais um relatório de tudo o que entrou, ficou para referência ou foi ignorado. Não gera malha, não altera o modelo, o formato `.axarq`, o app nem a tela: quem decide gravar é quem chama `aplicar`.

## API

```rust
use leitor_ifc::{Opcoes, OpcoesConversao, converter_arquivo, converter_bytes};

// Do disco (leitura protegida da etapa 0 + conversão):
let c = converter_arquivo("modelo.ifc", &Opcoes::default(), &OpcoesConversao::default())?;

// Da memória:
let c = converter_bytes(bytes, &Opcoes::default(), &OpcoesConversao::default())?;

// Ou, com uma Leitura que você já tem:
let c = leitor_ifc::converter(&leitura, &OpcoesConversao::default())?;

// Gravar no projeto (uma transação, dentro de Projeto::transacao):
let resumo = projeto.transacao("importar IFC", |tx| c.aplicar(tx))?.0;
```

- `Conversao { niveis, ambientes, comodos, paredes, aberturas, pisos, forros, pendentes_de_referencia, avisos, relatorio }`.
  As listas são `Vec<(Id<T>, T)>`, na ordem do arquivo (níveis por elevação).
- `RelatorioConversao { unidade, mm_por_unidade, deslocamento_mm, tempo, contagens }`. `contagens` é um `BTreeMap` por tipo IFC
  com `Contagem { lidos, nativos, para_referencia, ignorados }`.
- `AvisoIfc { codigo, global_id, nome, texto }`: o código `IR001`...`IR014` (tabela abaixo), o objeto e o texto em português.
- `PendenteDeReferencia { id_express, global_id, tipo_ifc, nome, motivo }`: o que não virou objeto nativo, e por quê.
- `ResumoAplicacao { niveis, ambientes, comodos, paredes, aberturas, pisos, forros, reatribuidos, avisos }`.
- `OpcoesConversao` tem o tempo máximo (`tempo_maximo`, o da leitura), a trava de leituras simultâneas (a mesma vaga da leitura),
  a profundidade de placements (64), os pontos de polilinha (`modelo::MAX_PONTOS_CONTORNO`, 5000), as aberturas por parede (256).

## Garantias

1. **Proteção igual à da leitura.** A conversão roda numa thread própria (`executar_protegido`, a mesma função da leitura): o chamador
   espera no máximo `tempo_maximo`; passado o prazo, recebe `TempoEsgotado` e o cancelamento é pedido. Panic vira
   `Erro::Danificado` com detalhe `panic na conversão: ...`. A conversão confere o tempo e o cancelamento a cada elemento
   (`conferir_tempo`), então para no próximo elemento. Leitura e conversão dividem a vaga (`Ocupado` quando estão cheias).
2. **Relatório fecha.** Para cada tipo IFC lido, `lidos = nativos + para_referencia + ignorados`. O número de
   `pendentes_de_referencia` é igual à soma de `para_referencia`. Os testes `conversao_corpus` conferem as duas igualdades em
   todos os arquivos.
3. **Sem geração de malha.** A conversão não cria `MalhaLida` nem geometria. Entrega o que dá para ler como objeto nativo e manda
   o resto para referência, com o motivo.
4. **Mesmo resultado com ou sem geometria.** `converter` lê o texto do arquivo, não as malhas: com `gerar_geometria` ligado ou
   desligado, o resultado é idêntico (teste `converter_sem_geometria_da_o_mesmo_resultado`).
5. **Mesmo resultado a cada chamada.** Os Ids vêm do GlobalId do IFC ou, quando o GlobalId é inválido ou repetido, de um hash
   determinístico pelo tipo e pelo número do registro. Ambientes criados pela conversão também. Só `aplicar` cria Ids novos,
   e só quando o Id já existe no projeto (aviso `IR012`).
6. **Coordenadas.** Coordenada não finita (NaN, infinito) ou acima de `modelo::COORDENADA_MAXIMA` (1e9 mm) faz o objeto ir para
   referência (`ValorNaoFinito`, `CoordenadaForaDoLimite`).
7. **Sem panic por dado do arquivo.** Teste de fuzz: 3 mil casos pela leitura e 2 mil pela conversão (`tests/fuzz.rs`).

## Mapeamento (IFC -> objeto nativo)

| IFC | Objeto | Notas |
|---|---|---|
| `IfcBuildingStorey` | `Nivel` | Nome, elevação e pé-direito. A elevação vem do placement. O pé-direito é `Axiordos.PeDireito` (Pset do exportador) ou a distância até o próximo nível; sem próximo, 2800 mm (`IR003`). |
| `IfcSpace` | `Comodo` + `Ambiente` próprio | Nome: `LongName`, senão `Name`. Contorno: polígono simples do footprint. Pé-direito `None` quando é igual ao do nível. |
| `IfcWall`, `IfcWallStandardCase` | `Parede` | Só parede reta, retangular, vertical, com base na cota do nível. Eixo do retângulo; `inicio`/`fim` ao longo do eixo. |
| `IfcOpeningElement` + `IfcDoor` / `IfcWindow` | `Abertura` (`Porta`, `Janela`) | Porta e janela levam o Id do GlobalId da própria porta ou janela. Vão (abertura sem folha) vira `Vao`. |
| `IfcCovering` (`FLOORING`) | `Piso` | Base do cômodo; espessura da extrusão; acabamento em `Axiordos.Acabamento`, senão o material, senão o nome. |
| `IfcCovering` (`CEILING`) | `Forro` | Altura = cota − elevação do nível. Espessura zero (sem corpo) é aceita com aviso `IR008`. |

Ambientes: o cômodo ganha um `Ambiente` com o próprio nome. Paredes sem `Axiordos.Ambiente` vão para um ambiente "Importado do IFC"
(com o nível no nome quando o arquivo tem mais de um nível com paredes). Um `Axiordos.Ambiente` agrupa as paredes que o trazem.

### Critérios de nativo

- **Parede:** placement vertical; representação `Body` com um único item `IfcExtrudedAreaSolid`; perfil retangular (ou polilinha
  fechada que forma um retângulo alinhado, com o último ponto repetindo o primeiro); extrusão vertical; base na cota do nível
  (tolerância de 1 mm); comprimento, espessura e altura maiores que zero. Se a representação `Axis` não bate com o eixo do corpo,
  vale o corpo (`IR005`).
- **Abertura:** vazio com placement e extrusão. Vertical, com o perfil no plano horizontal da parede; ou extrudada ao longo da
  espessura (direção = normal da parede, como o Revit grava), com o perfil no plano da parede. Dentro da parede hospedeira, com a
  faixa dentro da espessura e a posição dentro do comprimento.
- **Cômodo:** `IfcSpace` com footprint simples (`poligono_simples`).
- **Piso e forro:** `IfcCovering` com nível e cômodo identificados.

## Motivos de referência

Cada objeto que não vira nativo entra em `pendentes_de_referencia` com um destes motivos:

| Motivo | Quando |
|---|---|
| `VariosItensNoCorpo` / `SemRepresentacaoDeCorpo` | Representação com mais de um item, ou sem corpo |
| `ItemBooleano` | `IfcBooleanResult` ou `IfcBooleanClippingResult` |
| `ItemMapeado` | `IfcMappedItem` |
| `GeometriaNaoSuportada(tipo)` | Malha, BRep, `IfcFaceBasedSurfaceModel`... (malhas são do PR 3) |
| `PerfilNaoSuportado(tipo)` | Perfil que não é retângulo nem polilinha fechada |
| `ExtrusaoInclinada` | Direção da extrusão não é vertical (parede) ou não é a normal da parede (vão) |
| `PlanoDoPerfilInclinado` | Plano do perfil não é horizontal (parede) |
| `PerfilNaoRetangular` | Perfil com outra forma (L, trapézio...) |
| `RetanguloGiradoNoPlacement` | Retângulo girado em relação ao placement |
| `PlacementInclinado` / `PlacementAusente` | Placement não vertical, ou ausente |
| `PlacementProfundo` / `PlacementCiclico` | Cadeia de placements passa do limite, ou volta sobre si |
| `BaseForaDoPisoDoNivel` | Base da parede a mais de 1 mm da cota do nível |
| `DimensaoNula` | Largura, altura ou espessura nula |
| `PolilinhaComPontosDemais` / `ContornoNaoSimples(...)` | Polilinha acima do limite, ou contorno que se cruza |
| `CoordenadaForaDoLimite` / `ValorNaoFinito` | Coordenada acima de 1e9 mm, ou NaN/infinito |
| `SemPavimento` | Parede ou cômodo sem nível identificado |
| `AberturasDemaisNaParede` | Parede com mais aberturas que o limite (256) |
| `ParedeHospedeiraNaoNativa` | Vão cuja parede não virou nativa |
| `AberturaSaiDaParede` / `AberturaNaoAlinhada` | Vão fora da parede ou que não forma retângulo alinhado |
| `PreenchimentoDeOutroTipo(...)` / `PreenchimentoExtra` | Vão preenchido por algo que não é porta nem janela, ou por mais de um elemento |
| `VaoNaoNativo` | Porta ou janela cujo vão ficou para referência |
| `TipoDeRevestimentoNaoConvertido(...)` | `IfcCovering` que não é piso nem forro |
| `SemComodoNativo` | Revestimento sem cômodo nativo: nenhum `IfcRelCoversSpaces` liga a um cômodo convertido |
| `AlturaDoForroNaoCabe` | Forro mais espessura passa do pé-direito efetivo do cômodo |
| `AlturaNaoPositiva` | Altura do forro não positiva |
| `EixoNaoIdentificado` | As faces da parede (medidas no eixo) não batem com Esquerdo, Direito nem Centro |

## Códigos de aviso

| Código | Significado |
|---|---|
| `IR001` | Unidade de comprimento não declarada: usado o metro |
| `IR002` | Elevação do `IfcBuildingStorey` diverge do placement em mais de 1 mm (vale o placement) |
| `IR003` | Pé-direito do último nível não é conhecido: 2800 mm |
| `IR004` | GlobalId inválido ou repetido: o objeto entra com Id determinístico |
| `IR005` | Eixo da representação `Axis` não coincide com o eixo do corpo: vale o corpo |
| `IR006` | Sentido de abertura de porta ou janela não lido (ver "Campos que não voltam") |
| `IR007` | Vão sai da parede: vai para referência |
| `IR008` | Revestimento sem corpo: espessura zero, como o arquivo traz |
| `IR009` | Entidade ilegível ou sem placement: ignorada |
| `IR010` | Esquema que a conversão não lê (só IFC2X3, IFC4 e IFC4X3): nada é convertido |
| `IR011` | Parede ou cômodo sem representação: ignorado |
| `IR012` | Id já existente no projeto ao aplicar: o objeto entrou com Id novo |
| `IR013` | Vão sem parede hospedeira, ou porta/janela sem vão: ignorado |
| `IR014` | Parede com mais aberturas que o limite: as excedentes não entram |

## Regra de Ids

- Objeto com GlobalId válido e único: o Id é o UUID do GlobalId (`bytes_do_guid`, o mesmo do exportador). Um IFC do nosso
  exportador volta com os mesmos Ids dos objetos de origem (teste `ids_e_campos_de_cada_objeto_voltam_iguais`).
- GlobalId inválido ou repetido: Id determinístico pelo tipo e pelo número do registro (aviso `IR004`).
- Ambiente criado pela conversão: Id determinístico pelo registro do cômodo ou pelo nível e nome do grupo de paredes.
- `aplicar` com Id já ocupado no projeto: o objeto recebe `Id::novo()` e sai o aviso `IR012`. Referências a ele são remapeadas.
  Por isso `aplicar` duas vezes cria objetos novos (teste `aplicar_duas_vezes_cria_ids_novos_com_aviso_e_projeto_valido`).

## Regra de deslocamento

Coordenadas pequenas ficam como estão. Se alguma coordenada do projeto passa de 1 km (1e6 mm), a conversão calcula o centro da caixa
dos objetos, arredonda ao metro e subtrai esse deslocamento de paredes, cômodos, pisos e forros. O deslocamento vai para
`relatorio.deslocamento_mm`. Para voltar ao sistema original, some o deslocamento. O limite de 1e9 mm para o objeto continua valendo
depois do deslocamento: o objeto que passa dele vai para referência.

## Campos que não voltam no round-trip

O teste `ida_e_volta` (`tests/conversao_ida_e_volta.rs`) exporta o projeto de exemplo (perfil completo e leve) e converte de volta:

- **Sentido de abertura** (`SentidoAbertura`): não é lido. A convenção de lado do IFC não foi confirmada, e a conversão não chuta
  (aviso `IR006`). Todo vão volta com `sentido: None`.
- **Material de piso e de forro**: `None`. O acabamento volta por `Axiordos.Acabamento`, senão pelo material ou nome.
- **Id do vão sem folha** (`Vao`): o exportador grava o vazio com um GlobalId derivado, que não guarda o Id do vão. O vão volta
  com o Id do GlobalId do vazio (pendência do PR 3); o teste acha o vão pela parede e pela posição.
- **Pavimento extra**: o exportador cria o `IfcBuildingStorey` "Sem nível (elevação 0)" para objetos sem nível. A conversão lê
  como nível (um a mais que o projeto de origem).
- **Forro de espessura zero**: sai sem corpo (IFC4); volta com espessura zero e aviso `IR008`.
- **Ambientes**: o projeto de origem tem os ambientes que ele criou. A conversão cria os seus (ver "Mapeamento"). Os nomes e os
  Ids de ambiente não são os mesmos.

## Números do corpus

Corpus pequeno (`crates/leitor_ifc/tests/dados/publico/`, 14 arquivos, todos convertem; invariante fechado em todos).
Ifc4-referencia-wall-with-opening-and-window.ifc dá 1 parede com 1 janela. Os três `building-architecture` (IFC2X3, IFC4, IFC4X3)
dão o mesmo resultado: 1 nível, 2 cômodos nativos, 4 paredes em referência (malha BRep ou triangulada, e uma com vários itens).

Corpus grande (`/mnt/project-files/leitor-ifc/corpus-publico/`, `#[ignore]`, `LEITOR_IFC_CORPUS`). Medido com o código deste PR:

| Arquivo | Paredes lidas | Nativas | Referência | Aberturas | Cômodos | Pisos | Forros | Tempo |
|---|---|---|---|---|---|---|---|---|
| Duplex_A.ifc | 57 | 36 (63,2%) | 21 | 16 | 17 | 0 | 0 | 0,18 s |
| Clinic_Architectural.ifc | 1080 | 944 (87,4%) | 136 | 319 | 264 | 0 | 0 | 1,15 s |
| Esplanades_AR.ifc | 846 | 0 (0%) | 846 | 0 | 0 | 0 | 0 | 0,97 s |

Motivos de referência por arquivo:

- **Duplex_A**: `BaseForaDoPisoDoNivel` 12, `ItemBooleano` 4, `PerfilNaoRetangular` 4, `IFCFACEBASEDSURFACEMODEL` 1. Conferi uma das 12:
  a parede está em Level 1 (cota 0) e a base dela fica em z = 2,612 m, então ela não está sobre o piso.
- **Clinic_Architectural**: `BaseForaDoPisoDoNivel` 68, `ItemBooleano` 26, `PerfilNaoRetangular` 25,
  `IFCFACEBASEDSURFACEMODEL` 15, `IFCCOMPOSITECURVE` 2. As 68 de base não foram conferidas uma a uma.
- **Pisos e forros** (Duplex_A e Clinic_Architectural): zero nativos. Duplex tem 13 `IfcCovering` e Clinic tem 250, todos com
  motivo `SemComodoNativo`. Os dois arquivos não têm nenhum `IfcRelCoversSpaces`. Os revestimentos aparecem ligados ao pavimento
  por `IfcRelContainedInSpatialStructure` (conferido em um revestimento do Duplex_A). Sem a relação com o cômodo, a conversão não tem a qual cômodo ligar o piso ou
  o forro.
- **Esplanades_AR** (IFC2X3, unidade em mm): `CoordenadaForaDoLimite` 219, `PerfilNaoRetangular` 523, `ItemMapeado` 68,
  `ItemBooleano` 19, `ExtrusaoInclinada` 12, `BaseForaDoPisoDoNivel` 5. Além das paredes, 285 cômodos (`IFCFACETEDBREP`),
  603 vãos (`ParedeHospedeiraNaoNativa`), 211 portas e 297 janelas (`VaoNaoNativo`). A origem do projeto é georreferenciada: o
  placement do site está em (538 451 170; 6 591 615 320) mm, e as paredes ficam em torno dele, acima de 1e9 mm. Os 523 de perfil
  são trapézios e paralelogramos de verdade (conferido em amostra).

**Meta de 80% de paredes retas nativas: não atingida** em Duplex_A (63,2%) e Esplanades_AR (0%). Clinic_Architectural passa
(87,4%). O teste `corpus_grande_mede_e_confere_a_meta` falha por isso, e imprime a tabela antes de falhar.

## Pendências (para o PR 3 ou para decisão)

1. **Origem georreferenciada (Esplanades_AR)**: as paredes ficam acima de 1e9 mm por causa do deslocamento do site. Para passar, a
   conversão precisaria aplicar a origem (site ou `IfcMapConversion`) antes de conferir o limite. Decisão: a regra atual recusa;
   mudar a regra é escolha do time.
2. **Malhas**: `IFCFACETEDBREP`, `IFCTRIANGULATEDFACESET`, `IFCFACEBASEDSURFACEMODEL` vão para referência. O PR 3 leva a malha dos
   pendentes para o modelo.
3. **Id do vão sem folha**: o Id do vão volta como o do GlobalId do vazio, que não é o Id original (ver acima).
4. **Sentido de abertura**: falta confirmar a convenção de lado do IFC para porta e janela (`IfcDoor.OperationType`/lado).
5. **Material de piso e forro**: a conversão não cria `Material` (fica `None`).
6. **Perfis não retangulares** (L, trapézio, paralelogramo) e **mapeados** (`IfcMappedItem`): hoje vão para referência.
7. **Base fora do piso**: a regra de 1 mm recusa paredes que estão acima do piso (forros, paredes sobre laje). Confirmar se o
   produto quer essas paredes como nativas com a cota.
8. **Divergência de elevação (`IR002`)**: Esplanades_AR tem 7 avisos. Confirmar a regra (vale o placement).
9. **Revestimentos sem `IfcRelCoversSpaces`** (Duplex_A: 13; Clinic_Architectural: 250): hoje ficam `SemComodoNativo`. Para
   ligá-los, seria preciso achar o cômodo que contém o revestimento pela geometria, o que é decisão de produto.

## Decisões técnicas

- **Proteção compartilhada.** `executar_protegido` (em `lib.rs`) é a máquina da leitura: thread própria, `catch_unwind`, tempo
  máximo e a vaga global. A conversão usa a mesma função, então leitura e conversão dividem a vaga.
- **Ids determinísticos sem `v4` novo.** O `uuid` do workspace só tem a feature `v4`. Em vez de mudar a dependência, o Id de
  objeto sem GlobalId usa um hash FNV-1a (duas passadas) da chave `tipo#registro`. Não é criptográfico; só precisa ser estável.
- **Convenção de lado** (eixo da parede): a faixa da parede fica ao longo da normal à esquerda do eixo. Esquerdo = (−e, 0),
  Direito = (0, e), Centro = (−e/2, e/2). O sinal vem do placement (Y local = Z × X).
- **Vão extrudado na espessura** (padrão do Revit): o perfil fica no plano da parede e a extrusão segue a normal. A planta é o
  retângulo (s, z) do perfil; a espessura é o trecho em n. O vão vertical continua pelo caminho antigo.
- **Sentido de abertura não lido** (desvio do briefing, que pedia o sentido): nunca chutar. Aviso `IR006`.
- **Material de piso e forro `None`, e `MaterialLayerSetUsage` não usado** para confirmar eixo de parede: só `Axis` (`IR005`).
  Desvio do briefing, registrado.
- **Escaneio com `Opcoes::default()`**: a conversão usa os limites padrão do escaneio do texto.
- **Pé-direito**: `Axiordos.PeDireito` tem prioridade sobre a distância entre níveis (no exemplo, a distância daria 2800 em vez de
  2700).
- **Deslocamento só acima de 1 km**, arredondado ao metro, para não mexer em projetos perto da origem.
- **Limite de tempo por elemento**: `conferir_tempo` roda em cada laço (níveis, paredes, aberturas, cômodos, revestimentos).

## Como rodar

```
cargo test -p leitor_ifc --test conversao_ida_e_volta --test conversao_casos --test conversao_corpus
cargo test -p leitor_ifc --test fuzz fuzz_conversao_2000

LEITOR_IFC_CORPUS=/mnt/project-files/leitor-ifc/corpus-publico/ \
  cargo test -p leitor_ifc --test conversao_corpus -- --ignored --nocapture
```

O teste do corpus grande imprime a tabela (uma linha por arquivo) e falha se a meta de 80% não for atingida. Os IFC do corpus grande
ficam fora do repositório.
