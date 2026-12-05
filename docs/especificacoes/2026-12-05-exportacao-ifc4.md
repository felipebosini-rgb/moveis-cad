# Exportação IFC4 própria (Modo Arquitetura, etapa 7)

Escreve o projeto num arquivo **IFC4** (`modelo.ifc`, STEP ISO 10303-21) por código nosso: níveis, paredes, aberturas,
cômodos, pisos, forros e móveis. **Sem biblioteca de terceiros e sem kit pago** (a ODA ficou fora do plano). O arquivo é
para **coordenação**: o arquiteto abre no Revit, ArchiCAD, BIMvision, FreeCAD ou IfcOpenShell e vê o projeto de
marcenaria no modelo dele. Não é um arquivo de fabricação (furação, usinagem e ferragens ficam no DXF e na lista de corte).

Pacote novo `crates/ifc` (depende de `modelo`, `quantitativos` — só para a geometria da parede, o trecho da abertura e
o nome seguro de pasta —, `serde`, `serde_json` e `sha2`, todos já no espaço de trabalho; `chapas` só nos testes).
**Não muda o modelo nem o `.axarq`**: só lê o projeto. Plano: "Axiordos Arq para arquitetos: plano" (etapa 7); a tabela
de correspondência vem de [objetos de construção](2026-12-04-objetos-de-construcao.md).

## Princípios

1. Tudo sai do `Projeto`; nada é gravado de volta.
2. **Mesma entrada, mesmos bytes.** A única fonte de data é o `instante_unix` que quem chama passa (cabeçalho e
   histórico de propriedade). O nome da pasta usa o mesmo dia (UTC). Sem relógio, sem `HashMap` na ordem de saída.
3. **Nunca inventar dado.** O que o projeto não tem fica sem valor (`$`), e o que não cabe no IFC vira aviso `IF0xx`.
   Avisos nunca bloqueiam: o objeto problemático sai de fora (ou sem corpo) e o resto do arquivo sai. A única falha é um
   **nível** com elevação ou pé-direito acima de 1.000 km (`ErroIfc::ForaDaFaixa`, com o nome do nível): sem o nível não há
   onde pôr o resto.
4. **Nada fixo para um escritório**: tudo que varia é campo do `PerfilIfc` (JSON versionado).
5. Arquivo ASCII puro: acento vira `\X2\…\X0\` (UTF-16 em hexadecimal), caractere acima de U+FFFF (emoji) vira
   `\X4\` + 8 dígitos + `\X0\`, apóstrofo e contra-barra são dobrados, caractere de controle (inclusive NUL) vira espaço,
   `IfcLabel` é cortado em 255 caracteres.

## Unidades e eixos

Comprimento em **milímetro** (`IfcSIUnit` `.MILLI.` `.METRE.`), área em m², volume em m³, ângulo em radiano. Quantidades
de área e volume saem em m² e m³; comprimentos, em mm. Eixo Z para cima, como no modelo. Números reais: 4 casas (0,1 µm),
sem expoente, sempre com o ponto (`1500.`); direções e quantidades de área/volume, 9 casas. O modelo só limita a
coordenada de contorno (10⁹ mm); parede, abertura, nível e posição de móvel aceitam qualquer número finito. Por isso cada
objeto confere as próprias medidas contra `LIMITE_DE_MEDIDA_MM` (10⁹ mm, 1.000 km) e, passando, sai de fora com o aviso
`IF011`. Medida que não passa de 0,001 mm (a tolerância do modelo) nunca é escrita como comprimento: o IFC exige comprimento
positivo, e 4 casas arredondariam para `0.`. Última defesa: número não finito ou maior que 10³⁰ falha a exportação
(`ErroIfc::NumeroInvalido`); com os limites acima isso não acontece.

Geometria: só sólidos de extrusão (`IfcExtrudedAreaSolid`) de perfil retangular ou de polígono (sempre anti-horário):
cabem em qualquer leitor. O polígono do cômodo, piso e forro é escrito relativo ao canto mínimo da caixa, com o canto na
colocação do objeto (coordenadas UTM enormes não estragam a precisão).

## Correspondência

| Projeto | IFC4 | Detalhes |
| --- | --- | --- |
| Obra (`Meta`) | `IfcProject` → `IfcSite` → `IfcBuilding` | Nome do edifício = nome da obra (ou `nomes.edificio`); cliente vai na descrição do projeto |
| `Nivel` | `IfcBuildingStorey` | `Elevation` = elevação; colocação em z = elevação; pé-direito em `Axiordos.PeDireito` |
| Ambiente sem nível | `IfcBuildingStorey` "Sem nível (elevação 0)" | Só existe se alguma parede ou móvel precisa dele |
| `Parede` | `IfcWall` `.STANDARD.` | Retângulo (comprimento x espessura) deslocado para o lado de referência, extrudado na altura; colocação no início do eixo, X ao longo do eixo |
| `Abertura` | `IfcOpeningElement` + `IfcRelVoidsElement` | Nome do vazio = `nomes.vazio`. Vazio de espessura inteira da parede, no trecho `[posição, posição+largura]` cortado no fim da parede, de `peitoril` até `peitoril+altura` cortado no alto |
| Porta, janela | `IfcDoor`, `IfcWindow` + `IfcRelFillsElement` | Folha = caixa de `espessura_da_folha_mm` (padrão 40) no meio da parede; `OverallHeight`/`OverallWidth` do vazio |
| Vão | só o `IfcOpeningElement` | Sem folha |
| `Comodo` | `IfcSpace` `.INTERNAL.` | Contorno extrudado no pé-direito efetivo; `Qto_SpaceBaseQuantities` (`Height`, `NetFloorArea`, `NetPerimeter`). `LongName` = nome do cômodo; `Name` = `nomes.comodo` (padrão o mesmo nome; no Revit e no ArchiCAD o `Name` do espaço é o "número") |
| `Piso` | `IfcCovering` `.FLOORING.` | Abaixo da cota do piso acabado: o topo é a elevação do nível; região própria ou o cômodo |
| `Forro` | `IfcCovering` `.CEILING.` | Da `altura` (face de baixo) para cima, `espessura` |
| Piso e forro de um cômodo | `IfcRelCoversSpaces` | Só se o cômodo foi escrito |
| `Movel` | `IfcFurniture` | Colocação = posição do móvel no nível; `Tag` = número do móvel |
| `Chapa` | `IfcPlate` `.SHEET.` agregado ao móvel (`IfcRelAggregates`) | Caixa comprimento x largura x espessura na posição da chapa; nome, medidas, veio e bordas com fita em `Axiordos` |
| `Material` | `IfcMaterial` + `IfcRelAssociatesMaterial`; cor vira `IfcSurfaceStyle` | Um por material; em `partes` cada chapa e cobertura se associa ao seu material; em `corpo_unico` o móvel leva um `IfcMaterialConstituentSet` com os materiais das chapas; o sólido é pintado com a cor |

**Móvel e nível.** O móvel e a parede não apontam para nível: vale o do ambiente (`Ambiente.nivel`), e o ambiente sem
nível cai no nível implícito de elevação zero. A posição do móvel e a das chapas são lidas no sistema do nível (z = 0 no
piso acabado).

**Fase da reforma.** `existente`/`demolir`/`construir` vira o `Status` do conjunto `Pset_*Common` de cada elemento
(`EXISTING`/`DEMOLISH`/`NEW`, `IfcPropertyEnumeratedValue`), e o nome original também vai em `Axiordos.Fase`.

**Conjuntos de propriedades.** `Pset_WallCommon`, `Pset_DoorCommon`, `Pset_WindowCommon`, `Pset_CoveringCommon` (só
`Status`); `Qto_WallBaseQuantities` (`Length`, `Width`, `Height`, `GrossFootprintArea`, `GrossVolume`; **sem** `NetVolume`:
descontar vão é decisão do perfil de quantitativos, não do IFC), `Qto_CoveringBaseQuantities` (`GrossArea` = `NetArea`),
`Qto_SpaceBaseQuantities`; e o conjunto `Axiordos` (ambiente, fase, acabamento, peitoril, número do móvel, medidas da
chapa...). Os valores usam as mesmas funções do modelo (`area_efetiva_piso`, `Comodo::area`), nunca outra conta.

## Identificadores (GlobalId)

O GlobalId de um objeto do projeto é o **UUID dele no formato de 22 caracteres do IFC, sem perda** (`bytes_do_guid`
desfaz): é o mesmo em toda exportação e serve de chave para a ponte arquiteto-marcenaria (comparar duas versões do
projeto). Os objetos que não existem no projeto (vazio da abertura, relações, conjuntos de propriedades) têm GlobalId
derivado: os 128 bits iniciais do SHA-256 de `UUID do dono + "/" + sufixo`. Projeto, terreno, edifício e o nível
implícito derivam do **nome da obra** (o projeto não tem identificador próprio): renomear a obra muda só esses quatro.

Os nomes que levam `{n}` (parede, porta, janela, vão) numeram **na ordem dos identificadores**, que não é a ordem em
que a pessoa desenhou: acrescentar uma parede pode mudar os números das outras. O que identifica é o GlobalId, nunca o nome.

## Perfil de exportação (`PerfilIfc`)

JSON versionado (`versao_formato` 1); campo novo entra com valor padrão, chave desconhecida é aceita (como no perfil de
quantitativos). Validado antes de tudo: perfil inválido não gera arquivo.

- `identificacao` (nome, descrição), `autoria` (autor e organização do cabeçalho; padrão "Axiordos Arq").
- `incluir`: `paredes`, `aberturas`, `comodos`, `pisos`, `forros`, `moveis` (todos ligados por padrão). Sem paredes,
  não há aberturas. Níveis e a estrutura sempre entram.
- `moveis`: `partes` (um `IfcFurniture` com cada chapa como `IfcPlate`; o móvel em si não tem corpo, e filtrar a
  categoria "Mobiliário" num leitor pode não esconder as chapas) ou `corpo_unico` (um só corpo por móvel; no exemplo de
  teste o arquivo cai de 59 KB para 46 KB e o ganho cresce com o número de peças).
- `espessura_da_folha_mm` (padrão 40, máximo 500).
- `nomes`: terreno, edifício e nível implícito (sem marcadores: `{` e `}` são recusados); e parede, porta, janela, vão,
  piso, forro, nome curto do cômodo, vazio e descrição do projeto (esta só sai quando a obra tem cliente), com os
  marcadores `{n}`, `{ambiente}`, `{comodo}`, `{acabamento}`, `{objeto}` e `{cliente}`. A troca é numa passada só (o
  texto que entra no lugar de um marcador nunca é trocado de novo); marcador desconhecido é recusado.

Perfis de fábrica: **Coordenação (completo)** e **Leve (móvel em corpo único)**.

## Saída

`exportar(projeto, perfil, instante_unix)` devolve `ExportacaoIfc`: `arquivos` (`modelo.ifc` e `resumo.txt`), `avisos`,
`contagens` e `data`. `gravar_pasta` grava em `<obra>-ifc-<perfil>-<data>` (cada parte saneada; a obra corta em 50 e o perfil em 40
caracteres, para o caminho no Windows), **nunca sobrescreve** (tenta `-2`, `-3`...), recusa nome de arquivo com
separador ou `..` e remove a pasta se a gravação falhar no meio. O `resumo.txt` traz obra, perfil e o SHA-256 dele,
contagens, avisos e o SHA-256 do `modelo.ifc`.

## Avisos

| Código | Quando |
| --- | --- |
| IF001 | Parede com comprimento, espessura ou altura zero: escrita sem corpo |
| IF002 | Abertura que não cabe (parede sem corpo, sem trecho, largura ou altura útil zero dentro da parede, peitoril acima da parede): fica de fora |
| IF003 | Abertura reduzida: passa do fim ou do alto da parede (o texto diz "de X para Y mm") |
| IF004 | Piso ou forro de espessura zero: escrito sem corpo |
| IF006 | Ambiente sem nível num projeto que tem níveis: foi para o nível extra de elevação 0 (pode ficar sobreposto a um nível real) |
| IF005 | Objetos de malha (decoração importada) não vão para o IFC |
| IF007 | Chapa com medida zero: fica de fora |
| IF011 | Objeto com medida acima de 1.000 km (ou não numérica): fica de fora |
| IF012 | Cômodo com pé-direito zero: escrito sem corpo |
| IF009 | Referência quebrada (o modelo validado não tem; defesa): objeto fica de fora |
| IF010 | Móvel sem nenhuma chapa escrita (sem chapas ou todas em IF007): escrito sem corpo |

## Verificação

- Testes de unidade (texto, números, GUID, datas, perfil) e de integração (`tests/exportacao.rs`): arquivo bem formado
  (numeração, parênteses, referências existentes, GlobalId únicos), contagens, determinismo, GlobalId estável ao editar
  outro objeto, fases, geometria por texto, avisos, `incluir`, perfis e gravação.
- **Verificação externa com o IfcOpenShell** (leitor independente), `ferramentas/validar_ifc.py`, chamada por
  `PYTHON=... cargo test -p ifc -- --ignored externo` (precisa de `pip install ifcopenshell pytest`; fora do CI):
  esquema IFC4 e regras do EXPRESS sem problema; quantidade de argumentos de cada entidade igual à do esquema; toda a
  geometria construída; e, contra um `esperado.json` **calculado do modelo, sem passar pelo código do pacote**
  (`tests/comum/mod.rs`, função `esperado`), o **volume** de cada parede (bruto menos os vazios), cômodo, piso, forro e
  chapa, e a **caixa no mundo** de cada chapa e de cada móvel (inclusive o girado 90°). O
  teste foi conferido por mutação: errar a conta esperada de um cômodo em 1% o faz falhar.

## Limitações e pendências

- Só lê o que o modelo tem: sem laje, cobertura, escada, pilar e viga (não existem no modelo ainda).
- Móvel: sem ferragens, furos e usinagens (contadas em `ferragens_omitidas`), e sem os objetos de malha (IF005).
  Exportar a decoração importada como malha IFC (`IfcTriangulatedFaceSet`) é trabalho futuro.
- Folha de porta e janela é uma caixa (sem batente, vidro nem sentido de abertura). `IfcDoor` e `IfcWindow` saem com
  `.NOTDEFINED.` de operação.
- Sem tipos (`IfcWallType`...), sem bordas de espaço (`IfcRelSpaceBoundary`) e sem georreferência (`IfcMapConversion`).
- Não declara nenhuma visão de modelo (MVD) no cabeçalho.
- Testado só com o IfcOpenShell (Linux); **Revit, ArchiCAD e BIMvision não foram testados**. Windows não testado.
  Pontos para conferir quando houver acesso: o vazio tem a espessura exata da parede (faces coplanares; alguns núcleos
  booleanos preferem uns milímetros a mais); a folha é posicionada em relação à parede, não ao vazio; o contexto
  geométrico tem precisão de 0,001 mm.
- **Pé-direito.** O modelo o define como "do piso acabado ao piso do nível de cima"; o `IfcSpace` e o `Height` do
  `Qto_SpaceBaseQuantities` usam esse número como altura livre. Se for de piso a piso, o espaço atravessa a laje.
  Convém fixar a semântica no modelo.
- **GlobalId do projeto, terreno, edifício e nível implícito** derivam do nome da obra: duas obras com o mesmo nome
  federadas num mesmo modelo repetem esses quatro. Se o modelo ganhar um identificador de projeto, deve vir dele.
- **Autoria.** O autor e a organização padrão são "Axiordos Arq" (o nome do programa). A tela da etapa 5 deve pedir os da
  empresa na primeira exportação.
- Ainda não há tela nem botão: a tela de exportação é a etapa 5 do plano dos arquitetos. A leitura de IFC (para a ponte
  de volta) também é etapa futura.
