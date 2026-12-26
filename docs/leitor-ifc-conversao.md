# Conversão de IFC para objetos nativos (etapa 1 do leitor de IFC, PRs 2 e 3)

Pacote `crates/leitor_ifc`, módulo `conversao`. Pega o arquivo que a leitura protegida da etapa 0 já abriu e entrega os objetos nativos do `modelo` (`Nivel`, `Ambiente`, `Comodo`, `Parede`, `Abertura`, `Piso`, `Forro`), as referências com malha (`ObjetoMalha`, com o .glb da forma, PR 3) e um relatório de tudo o que entrou, ficou para referência ou foi ignorado. Não altera o modelo, o formato `.axarq`, o app nem a tela: quem decide gravar é quem chama `aplicar`.

Este documento foi atualizado na correção do PR 2 (revisão do PR 2 e briefing de correções), no PR 3 (referências com malha, seção "Referências (PR 3)") e na correção do PR 3 pela revisão independente (defeitos 1 a 10, com os números e as pendências da seção "Referências (PR 3)" e de "Pendências"). O que mudou está em "Decisões técnicas" e nas tabelas de motivos e avisos.

## API

```rust
use leitor_ifc::{Opcoes, OpcoesConversao, converter_arquivo, converter_bytes};

// Do disco (leitura protegida da etapa 0 + conversão):
let c = converter_arquivo("modelo.ifc", &Opcoes::default(), &OpcoesConversao::default())?;

// Da memória:
let c = converter_bytes(bytes, &Opcoes::default(), &OpcoesConversao::default())?;

// Ou, com uma Leitura que você já tem:
let c = leitor_ifc::converter(&leitura, &OpcoesConversao::default())?;

// Trecho de esquema para a etapa 2 (os tipos de erro se ajustam então).
// Gravar no projeto, numa transação. O registrador grava cada .glb distinto no documento e devolve o Recurso.
// Documento::adicionar_recurso(bytes: Vec<u8>, extensao: &str, nome_original: &str) -> Result<Recurso, Erro>
let resumo = projeto.transacao("importar IFC", |tx| {
    c.aplicar(tx, &mut |bytes, nome| documento.adicionar_recurso(bytes.to_vec(), "glb", nome))
})?.0;
```

- `Conversao { niveis, ambientes, comodos, paredes, aberturas, pisos, forros, pendentes_de_referencia, referencias, avisos, relatorio }`.
  `referencias` são os `ReferenciaLida` (Id, nome, tipo IFC, GlobalId, ambiente, posição e o .glb compartilhado por conteúdo);
  `glbs_distintos()` diz quantos .glb a conversão tem.
  As listas são `Vec<(Id<T>, T)>`, na ordem do arquivo (níveis por elevação).
- `RelatorioConversao { unidade, mm_por_unidade, deslocamento_mm, zero_vertical_mm, altitude_do_site_mm, origem_do_deslocamento, tempo, contagens }`.
  `contagens` é um `BTreeMap` por tipo IFC com `Contagem { lidos, nativos, para_referencia, ignorados }`. O deslocamento
  (x, y) e o zero vertical (z) estão em "Regra de deslocamento".
- `AvisoIfc { codigo, global_id, nome, texto }`: o código `IR001`...`IR039` (tabela abaixo), o objeto e o texto em português.
- `Conversao::paredes_simplificadas`: uma `ParedeSimplificada { parede, global_id, inicio, fim, trecho_cheio_mm, espessura_mm }` por
  parede nativa com a ponta em degrau simplificada (as do `IR030`). Vazia sem a opção do Revit.
  Cada ponta é uma `PontaDaParede`: `Reta`, `Degrau(mm)` ou `CorteObliquo`. `tem_degrau_e_corte_obliquo()`,
  `trecho_cheio_menor_que_a_espessura()` e `tem_degrau_grande()` respondem uma condição cada; com `marcar`, a parede que responde sim a
  uma delas entra em `a_conferir` (ver "O que conferir", em "Opções do Revit").
- `Conversao::peitoris_simplificados`: um `PeitorilSimplificado { abertura, parede, global_id, queda_mm }` por abertura nativa cujo furo
  tinha o fundo inclinado (as do `IR031`). `tem_queda_grande()` responde se a queda passa de `QUEDA_GRANDE_MM` (50 mm). Vazia sem a
  opção do Revit.
- `Conversao::marcas_do_giro`: um `MarcaDoGiro { abertura, parede, global_id, altura_mm, alem_da_lateral_mm }` por porta nativa com a
  marca do giro no pé do vão (as do `IR035`). A altura e o quanto ela passa da lateral vão em mm. Vazia sem a opção do Revit.
- `Conversao::a_conferir`: um `ObjetoAConferir { objeto, motivo }` por marca "A CONFERIR" que a aplicação vai pôr, e
  `Conversao::veio_do_revit`, que liga a marca de origem. Vazio e `false` sem `OpcoesDoRevit::marcar` (ver "`marcar`").
- `Conversao::pes_direitos_a_definir`: os pavimentos e ambientes que entram com 2.800 mm "A DEFINIR", com a distância que não serviu.
  `Conversao::pavimento_criado`: o pavimento que o arquivo não tinha. Vazios sem as opções do Revit.
- `PendenteDeReferencia { id_express, global_id, tipo_ifc, nome, motivo }`: o que não virou objeto nativo, e por quê.
- `ResumoAplicacao { niveis, ambientes, comodos, paredes, aberturas, pisos, forros, referencias, recursos, reatribuidos, atualizados, mantidos, comparacao, avisos }`.
  `comparacao` é a conta da prévia, feita pela própria aplicação.
  `aplicar(tx, registrar)` devolve `ErroAplicacao<E>`: `Modelo(modelo::Erro)` ou `Registro(E)`, o erro do registrador.
- `OpcoesConversao` tem o tempo máximo (`tempo_maximo`, o da leitura), a trava de leituras simultâneas (a mesma vaga da leitura),
  a profundidade de placements (64), os pontos de polilinha (`modelo::MAX_PONTOS_CONTORNO`, 5000), as aberturas por parede (256) e
  `aceitar_pontas_em_angulo` (padrão `true`, ver "Critérios de nativo"). `revit` (`OpcoesDoRevit`) são as regras que só valem para o
  IFC tirado de um `.rvt`, todas desligadas por padrão (ver "Opções do Revit"), e `suspeitas_do_revit` é o que a leitura do `.rvt` mandou conferir. `geometria` (`Opcoes`) são os limites da malha das
  referências (padrão: os da leitura); `gerar_geometria` não vale aqui, porque a malha é gerada só para os pendentes.

## Garantias

1. **Proteção igual à da leitura.** A conversão roda numa thread própria (`executar_protegido`, a mesma função da leitura): o chamador
   espera no máximo `tempo_maximo`; passado o prazo, recebe `TempoEsgotado` e o cancelamento é pedido. Panic vira
   `Erro::Danificado` com detalhe `panic na conversão: ...`. A conversão confere o tempo e o cancelamento a cada elemento
   (`conferir_tempo`, em todos os laços: indexação dos registros, níveis, relações, paredes, aberturas, ambientes, cômodos,
   revestimentos), então para no próximo elemento e a thread solta a vaga logo depois do `TempoEsgotado`. Os testes são
   `tests/tempo_esgotado.rs` (60 mil pavimentos, limite de 1 ms) e `tests/tempo_esgotado_arquivo_grande.rs` (400 mil pavimentos,
   ~40 MB, limite em metade da conversão inteira, `#[ignore]`): a vaga sai em 56 ms depois da devolução do `TempoEsgotado`
   (medido em release). Com o decodificador antigo (`decode_by_id`), a mesma vaga ficava presa 595 ms. A conversão não usa o
   índice nem o cachê da ifc-lite: decodifica cada registro pelo índice que ela mesma já monta (`decode_at_uncached`). Leitura e
   conversão dividem a vaga (`Ocupado` quando estão cheias).
2. **Relatório fecha.** Para cada tipo IFC lido, `lidos = nativos + para_referencia + ignorados`. O número de
   `pendentes_de_referencia` é igual à soma de `para_referencia`. Os testes `conversao_corpus` conferem as duas igualdades em
   todos os arquivos.
3. **Malha só para as referências.** O nativo sai só dos números do texto. O que não vira nativo e tem malha vira `ReferenciaLida`
   (ver "Referências (PR 3)"); o que não tem malha sai com o aviso `IR020` e conta como ignorado. Nada some calado.
4. **Mesmo resultado com ou sem geometria.** `converter` lê o texto do arquivo, não as malhas: com `gerar_geometria` ligado ou
   desligado, o resultado é idêntico (teste `converter_sem_geometria_da_o_mesmo_resultado`).
5. **Mesmo resultado a cada chamada.** Os Ids vêm do GlobalId do IFC ou, quando o GlobalId é inválido ou repetido, de um hash
   determinístico pelo tipo e pelo número do registro. Ambientes criados pela conversão também. Só `aplicar` cria Ids novos,
   e só quando o Id já existe no projeto (aviso `IR012`).
6. **Coordenadas.** Coordenada não finita (NaN, infinito) ou além do limite de sanidade (1e12 mm, antes do deslocamento) faz o objeto
   ir para referência. Depois do deslocamento vale o limite do modelo, `modelo::COORDENADA_MAXIMA` (1e9 mm): o objeto que passa dele
   vai para referência (`ValorNaoFinito`, `CoordenadaForaDoLimite`). O deslocamento vem antes do limite, então uma obra
   georreferenciada (origem perto de 6,6e9 mm) entra como nativa (teste `obra_georreferenciada_vira_nativa_depois_do_deslocamento`).
7. **Aplicado e válido.** O resultado de cada conversão dos testes de ida e volta e do corpus pequeno é aplicado num projeto vazio e
   validado com o `modelo` (teste 9 do briefing: `ida_e_volta_aplicada_passa_na_validacao`, `corpus_pequeno_aplicado_passa_na_validacao`).
   O corpus grande faz o mesmo no teste ignorado `corpus_grande_mede_e_confere_a_meta`.
8. **Sem panic por dado do arquivo.** Teste de fuzz: 3 mil casos pela leitura e 2 mil pela conversão (`tests/fuzz.rs`).

## Mapeamento (IFC -> objeto nativo)

| IFC | Objeto | Notas |
|---|---|---|
| `IfcBuildingStorey` | `Nivel` | Nome, elevação e pé-direito. A elevação vem do placement, medida a partir do zero do edifício (ver "Regra de deslocamento"). O pé-direito é `Axiordos.PeDireito` (Pset do exportador) ou a distância até o próximo nível; sem próximo, 2800 mm (`IR003`). |
| `IfcSpace` | `Comodo` + `Ambiente` próprio | Nome: `LongName`, senão `Name`. Contorno: polígono simples do footprint. A base pode ficar até 300 mm do piso do nível (`DESNIVEL_MAXIMO_DO_COMODO_MM`; acima de 1 mm sai o aviso `IR019` e o contorno vai para o piso); além disso vai para referência (`BaseForaDoPisoDoNivel`). Pé-direito = do piso do nível ao topo do espaço, `None` quando é igual ao do nível. |
| `IfcWall`, `IfcWallStandardCase`, `IfcWallElementedCase` | `Parede` | Parede reta, vertical, com base na cota do nível. Eixo do retângulo, ou do trapézio/paralelogramo (ver "Critérios de nativo"); `inicio`/`fim` ao longo do eixo. |
| `IfcOpeningElement` / `IfcOpeningStandardCase` + `IfcDoor` / `IfcWindow` (e os `StandardCase`) | `Abertura` (`Porta`, `Janela`) | Porta e janela levam o Id do GlobalId da própria porta ou janela. Vão (abertura sem folha) vira `Vao`. |
| `IfcCovering` (`FLOORING`) | `Piso` | Base do cômodo; espessura da extrusão; acabamento em `Axiordos.Acabamento`, senão o material, senão o nome. |
| `IfcCovering` (`CEILING`) | `Forro` | Altura = cota − elevação do nível. Espessura zero (sem corpo) é aceita com aviso `IR008`. |
| Demais `IfcProduct` com corpo (lajes, pilares, vigas, escadas, coberturas, guarda-corpos, móveis, chapas...) | `ObjetoMalha` (referência) | Motivo `TipoNaoConvertido`. A malha vem da ifc-lite (PR 3). |
| `IfcSpace`, `IfcCovering`, paredes e vãos não nativos | `ObjetoMalha` (referência) | Mesma regra: viram referência quando têm malha (PR 3). |

Ambientes: o cômodo ganha um `Ambiente` com o próprio nome. Paredes sem `Axiordos.Ambiente` vão para um ambiente "Importado do IFC"
(com o nível no nome quando o arquivo tem mais de um nível com paredes). Um `Axiordos.Ambiente` agrupa as paredes que o trazem.

Os tipos lidos estão em `contexto.rs` (`TIPOS_LIDOS`, `TIPOS_PAREDE`, `TIPOS_VAO`, `TIPOS_PORTA`, `TIPOS_JANELA`). Todo tipo que
entra na contagem usa o próprio nome, então o `StandardCase` de vão, porta, janela e parede aparece no relatório como o tipo dele.

### Critérios de nativo

- **Parede:** placement vertical; representação `Body` com um único item `IfcExtrudedAreaSolid`; extrusão vertical; base na cota do
  nível (tolerância de 1 mm); comprimento, espessura e altura maiores que zero; espessura até 10 m e altura até 100 m (acima disso,
  `MedidaAcimaDoTeto`). O perfil é um retângulo alinhado (o último ponto pode repetir o primeiro) ou, com
  `aceitar_pontas_em_angulo` ligada (padrão), um trapézio ou paralelogramo de pontas em ângulo: quatro vértices com duas arestas
  horizontais opostas (faces, paralelas dentro de 1e-4 rad), espessura = distância entre as faces, eixo = segmento entre os pontos
  médios das pontas, **sempre na linha do meio** (lado `Centro`; decisão do usuário: parede editável pelo eixo do meio). Para ser
  parede, o perfil precisa de: cada face com comprimento de pelo menos a espessura; as duas faces sobrepostas em X (senão é uma
  faixa diagonal); e cada ponta com no máximo **60° com a normal das faces** (deslocamento em X da ponta até √3 × espessura).
  Qualquer outra forma vai para referência (`PerfilNaoRetangular`). Só o retângulo exato usa a regra da linha X do placement (na
  face ou no meio, senão o meio).
  Se a representação `Axis` não bate com o eixo do corpo, vale o corpo (`IR005`). No trapézio o `Axis` do ArchiCAD vai de canto a
  canto da face, então a conferência é pela reta: o `Axis` tem de estar sobre uma face ou sobre o meio, com a direção da parede.
  O `IR005` só sai para parede que fica nativa.
- **Abertura:** vazio com placement e extrusão. Vertical, com o perfil no plano horizontal da parede; ou extrudada ao longo da
  espessura (direção = normal da parede, como o Revit grava), com o perfil no plano da parede. Dentro da parede hospedeira, com a
  posição dentro do comprimento e a faixa **atravessando a espessura inteira** (tolerância de 0,1 mm). Recesso que não atravessa
  vai para referência (`VaoNaoAtravessa`, `IR007`).
- **Parede com vão não nativo:** se um vão da parede não virou nativo, a parede inteira também vai para referência
  (`VaoNaoNativoNaParede`, `IR018`). Parede nativa sem o furo é pior que parede em referência, então a parede não fica nativa calada.
- **Vão citado por duas paredes** (`IfcRelVoidsElement` deveria ser 1:1): o vão não é de nenhuma parede só. Vai para referência
  (`VaoCitadoPorMaisDeUmaParede`, `IR013`), e as duas paredes que o citam vão junto (`IR018`). A contagem fecha.
- **Cômodo:** `IfcSpace` com footprint simples (`poligono_simples`) e base até 300 mm do piso do nível (`DESNIVEL_MAXIMO_DO_COMODO_MM`;
  acima de 1 mm sai `IR019`). O pé-direito conta do piso do nível até o topo do espaço.
- **Forro:** `IfcCovering` `CEILING` cabe se `altura + espessura` não passa do pé-direito efetivo do cômodo, com tolerância de
  0,1 mm (a mesma soma da validação do modelo, que não tem tolerância). Excesso de até 0,1 mm: a espessura é presa ao pé-direito
  (e a altura, se passar dele). Excesso maior: `AlturaDoForroNaoCabe`.
- **Piso e forro:** `IfcCovering` com nível e cômodo identificados.

## Motivos de referência

Cada objeto que não vira nativo entra em `pendentes_de_referencia` com um destes motivos:

| Motivo | Quando |
|---|---|
| `VariosItensNoCorpo` / `SemRepresentacaoDeCorpo` | Representação com mais de um item que não forma um bloco (os sólidos se sobrepõem, ou deixam lacuna maior que 0,1 mm na caixa que os envolve: vão em L ou T), ou sem corpo. Vão com vários itens só vira abertura pela envolvente quando é um paralelepípedo. Acima de 32 itens (`ITENS_MAXIMOS_DO_VAO`), o vão vai para referência sem conta de cobertura: um vão real tem de 1 a 3 itens. O hospedeiro desse vão sai da malha sem os vazios (aviso com `Relatorio::elementos_sem_vazios_por_itens`) |
| `ItemBooleano` | `IfcBooleanResult` ou `IfcBooleanClippingResult` |
| `ItemMapeado` | `IfcMappedItem` |
| `GeometriaNaoSuportada(tipo)` | Malha, BRep, `IfcFaceBasedSurfaceModel`... (malhas são do PR 3). Com `aceitar_furos_do_revit`, a malha fechada de um vão é lida |
| `PerfilNaoSuportado(tipo)` | Perfil que não é retângulo nem polilinha fechada (`IfcCompositeCurve`...) |
| `ExtrusaoInclinada` | Direção da extrusão não é vertical (parede) ou não é a normal da parede (vão) |
| `PlanoDoPerfilInclinado` | Plano do perfil não é horizontal (parede) |
| `PerfilNaoRetangular` | Perfil com outra forma que não retângulo alinhado, nem trapézio/paralelogramo aceito (faces curtas, sem sobreposição em X, ponta acima de 60°), ou degrau com corte oblíquo na outra ponta e uma face mais curta que a espessura |
| `RetanguloGiradoNoPlacement` | Retângulo girado em relação ao placement |
| `FacesNaoParalelas` | Só com `aceitar_pontas_em_degrau`: o contorno da parede não tem duas faces paralelas ao comprimento (cunha, arco) |
| `DegrauMaiorQueAEspessura` | Só com `aceitar_pontas_em_degrau`: a ponta em degrau é mais comprida que a espessura da parede |
| `RecorteForaDasPontas` | Só com `aceitar_pontas_em_degrau`: reentrância ou ressalto que não é degrau da ponta, ou parede sem trecho do meio com a espessura cheia |
| `PlacementInclinado` / `PlacementAusente` | Placement não vertical, ou ausente |
| `PlacementProfundo` / `PlacementCiclico` | Cadeia de placements passa do limite, ou volta sobre si |
| `BaseForaDoPisoDoNivel` | Base da parede a mais de 1 mm da cota do nível, ou base do cômodo a mais de 300 mm |
| `DimensaoNula` | Largura, altura ou espessura nula |
| `PolilinhaComPontosDemais` / `ContornoNaoSimples(...)` | Polilinha acima do limite, ou contorno que se cruza |
| `CoordenadaForaDoLimite` / `ValorNaoFinito` | Coordenada ou medida acima de 1e9 mm, ou NaN/infinito |
| `MedidaAcimaDoTeto` | Espessura acima de 10 m ou altura acima de 100 m (`I4` da revisão) |
| `SemPavimento` | Parede ou cômodo sem nível identificado |
| `AberturasDemaisNaParede` | Parede com mais aberturas que o limite (256); a parede inteira vai para referência (`IR014`) |
| `AberturasDemaisNaLaje` | Laje com mais vãos que `MAX_ABERTURAS_POR_LAJE` (256) ou mais de 5000 pontos somados nos vãos: a laje vai para referência. O teto é da criação e da edição pelo usuário (`modelo`, M6); ao abrir um arquivo antigo ele não vale, e a validação dos vãos (sobreposição) usa caixas e varredura de arestas |
| `MalhaDoVaoComFacesDemais` | Só com `aceitar_furos_do_revit`, como os sete seguintes: a malha do vão passa de 1.024 cantos de face ou de 1.024 pontos, ou os registros dela somam mais de 128 KiB |
| `MalhaDoVaoAberta` | A malha do vão não é fechada, ou se cruza ou se dobra |
| `MalhaDoVaoComVariosFuros` | A malha do vão são dois ou mais corpos separados |
| `LateraisDoVaoNaoRetas` | As laterais do vão não são duas, planas e perpendiculares ao comprimento da parede (arco, lateral inclinada, vão girado) |
| `TopoDoVaoNaoHorizontal` | Topo do vão inclinado ou em degrau, dentro da parede |
| `PerfilDoVaoComRecorte` | Numa mesma linha da espessura há mais de um trecho aberto, ou a lateral tem um buraco |
| `FundoDoVaoSemTrechoPlano` | O fundo do vão é todo inclinado |
| `FundoDoVaoIrregular` | O fundo do vão tem trecho plano, mas não é plano de um lado e uma rampa que desce até o outro (degrau, dois trechos planos, rampa que sobe), ou o trecho plano tem menos de 20 mm |
| `ParedeHospedeiraNaoNativa` | Vão cuja parede não virou nativa |
| `VaoNaoAtravessa` | Vão que não atravessa a espessura inteira da parede (recesso) |
| `VaoNaoNativoNaParede` | Parede com vão que não virou nativo: a parede vai para referência (`IR018`) |
| `AberturaSaiDaParede` / `AberturaNaoAlinhada` | Vão fora da parede (ou que passa do vão, com folga de 0,1 mm) ou que não forma retângulo alinhado |
| `PreenchimentoDeOutroTipo(...)` / `PreenchimentoExtra` | Vão preenchido por algo que não é porta nem janela, ou por mais de um elemento |
| `VaoNaoNativo` | Porta ou janela cujo vão ficou para referência (ou que ficou de fora, ou ignorado) |
| `PortaOuJanelaSemVao` | Porta ou janela sem `IfcRelFillsElement` para um vão: tem corpo, então vai para referência com a própria malha (sem aviso; antes saía como `IR013`) |
| `TipoDeRevestimentoNaoConvertido(...)` | `IfcCovering` que não é piso nem forro |
| `SemComodoNativo` | Revestimento sem cômodo nativo: nenhum `IfcRelCoversSpaces` liga a um cômodo convertido |
| `AlturaDoForroNaoCabe` | Forro mais espessura passa do pé-direito efetivo do cômodo em mais de 0,1 mm |
| `VaoCitadoPorMaisDeUmaParede` | Vão citado por mais de uma parede (`IfcRelVoidsElement` 1:1 violado): vai para referência, com as paredes que o citam (`IR013`, `IR018`) |
| `AlturaNaoPositiva` | Altura do forro não positiva |
| `TipoNaoConvertido(...)` | Produto com corpo de tipo que a conversão não lê (laje, pilar, viga, escada, móvel...): vai para referência com malha |
| `EixoNaoIdentificado` | As faces da parede (medidas no eixo) não batem com Esquerdo, Direito nem Centro |

## Códigos de aviso

| Código | Significado |
|---|---|
| `IR001` | Unidade de comprimento não declarada: usado o metro |
| `IR002` | Elevação do atributo do `IfcBuildingStorey` diverge da cota do placement (medida a partir do zero do edifício) em mais de 1 mm: vale o placement |
| `IR003` | Pé-direito do último nível não é conhecido: 2800 mm |
| `IR004` | GlobalId inválido ou repetido: o objeto entra com Id determinístico |
| `IR005` | Eixo da representação `Axis` não coincide com o eixo do corpo: vale o corpo. Só para parede que fica nativa; no trapézio, conferido pela reta |
| `IR006` | Sentido de abertura de porta ou janela não lido: sem operação de giro simples, sem a posição da folha, ou folha fora do plano da parede (ver "Campos que não voltam") |
| `IR007` | Vão sai da parede ou não atravessa a espessura: vai para referência |
| `IR008` | Revestimento sem corpo: espessura zero, como o arquivo traz |
| `IR009` | Entidade ilegível ou sem placement: ignorada |
| `IR010` | Esquema que a conversão não lê (só IFC2X3, IFC4 e IFC4X3): nada é convertido |
| `IR011` | Parede ou cômodo sem representação: ignorado |
| `IR012` | Id já existente no projeto ao aplicar: o objeto entrou com Id novo |
| `IR013` | Vão sem parede hospedeira, ou vão de tipo que a conversão não lê: ignorado. Vão citado por duas paredes: vai para referência. (Porta ou janela sem vão, e preenchedor de outro tipo, agora vão para referência com malha, sem `IR013`.) |
| `IR014` | Parede com mais aberturas que o limite (256): a parede inteira vai para referência |
| `IR015` | Origem do `IfcBuilding`/`IfcSite`/`IfcBuildingStorey` fora do limite de sanidade ou não serve: sem deslocamento |
| `IR016` | Atributo `Elevation` inválido: não é usado (vale o placement; se nenhum placement serve, o pavimento é ignorado). Pavimento sem placement: vale o atributo, com aviso. Pé-direito `Axiordos.PeDireito` inválido: o pavimento é ignorado |
| `IR017` | Conjunto de propriedades passou do limite de leitura (256 por conjunto, 2 milhões no arquivo): o resto é ignorado |
| `IR018` | Parede com vão que não virou nativo: a parede inteira vai para referência (`VaoNaoNativoNaParede`) |
| `IR019` | Base do cômodo entre 1 e 300 mm fora do piso do nível: o cômodo segue nativo com o contorno no piso (acima de 300 mm vai para referência, `BaseForaDoPisoDoNivel`) |
| `IR020` | Elemento que não é nativo e não tem malha de referência (a ifc-lite não gerou, ou passou de um limite): ignorado, com o motivo de não ser nativo e o da falta de malha. Para um `IfcOpeningElement` a causa diz qual é: o furo está na malha da parede hospedeira; ou a parede tem mais de 256 aberturas e a malha dela sai sem os furos (`IR022`); ou `aplicar_vazios = false` (os furos não foram aplicados); ou a parede não virou referência com malha |
| `IR021` | Móvel exportado pelo Axiordos (`IfcFurniture` com o conjunto `Axiordos`): importado como referência; para editar, use o .axarq |
| `IR022` | Malha de referência sem os furos: o elemento tem mais aberturas que a malha aplica (256), ou um vão com mais de 32 itens (`ITENS_MAXIMOS_DO_VAO`). Sai um aviso por elemento (com o GlobalId) e um com o relatório da geração (etapa 0), sem GlobalId. As aberturas dele saem com `IR020` |
| `IR023` | Região do revestimento (piso ou forro) que sai do contorno do cômodo: o revestimento segue nativo com a região do arquivo, para conferir. O modelo aceita essa região (projeto antigo abre); antes, o revestimento ia para referência (`ContornoForaDoComodo`) |
| `IR024` | Vão de laje que cruza só parte da espessura (rebaixo, `.RECESS.`): não vira furo passante; fica de fora (ignorado) e a laje segue nativa. Vão que não cruza a laje continua fazendo a laje ir para referência (`VaoNaoNativoNaParede`) |
| `IR025` | Objeto de malha de referência com o mesmo GlobalId de um objeto que agora vem nativo (parede, abertura, cômodo, piso, forro, pilar, viga ou laje): a malha sai na aplicação e o nativo entra no lugar, com o nome, as etiquetas e o ambiente que a pessoa deu à malha (a parede, a abertura, o piso e o forro não têm nome, e o do cômodo vem do arquivo: se o da malha era da pessoa, o texto diz que saiu); o .glb da malha sai junto, se nenhuma outra malha o cita; a prévia conta como mudança do tipo. O aviso traz o nome do projeto |
| `IR026` | Pé-direito do ambiente no arquivo difere do pé-direito do projeto na reimportação: mantido o do projeto (o pé-direito é campo do projeto; ver "Reimportação"). Com `OpcoesDoRevit::pe_direito_na_faixa`, também o do pavimento que a pessoa corrigiu; e, no que ninguém corrigiu e muda de valor num projeto que já o tinha, o antes e o depois em mm ("como no arquivo", ou "a definir", quando a distância não serve). E, em todo IFC, o cômodo que ficou com pé-direito próprio porque o forro ou um ponto dele não cabe no novo |
| `IR027` | Laje de cobertura (`.ROOF.` ou agregada a `IfcRoof`) ou de patamar (`.LANDING.`, ou agregada a escada): não é laje estrutural e vai como malha de referência, para a geometria não sumir (a leitura nativa de cobertura ainda não existe). Se o projeto já tem a cobertura (ou a escada) cujo Id é o GlobalId do `IfcRoof` (ou do `IfcStair`), a malha não entra de novo (ida e volta do Axiordos), na aplicação e na prévia; o aviso sai na aplicação |
| `IR028` | Reimportação: o elemento que o arquivo agora traz como malha de referência é nativo no projeto (mesmo UUID de parede, abertura, pilar, viga, laje, cobertura, escada, cômodo, piso ou forro). Fica o nativo; a malha não entra, para não haver duas cópias, e a geometria do arquivo para esse objeto é descartada (o aviso diz qual objeto é, e que o do projeto pode estar desatualizado: para trazer a versão do arquivo, apagar o objeto e reimportar). A prévia conta como **conflito**, não como mudança. Só se os dois vieram do Revit, o nativo ganha a marca "A CONFERIR: o Revit agora traz só a forma", e isso é uma mudança |
| `IR029` | Só com `OpcoesDoRevit::eixo_pela_espessura`: o arquivo não diz qual lado da parede é a espessura. O lado maior entra como comprimento; com os lados iguais (0,1 mm), o X do placement. Só para parede que fica nativa |
| `IR030` | Só com `OpcoesDoRevit::aceitar_pontas_em_degrau`: a parede entrou reta até o ponto mais distante da ponta em degrau. O texto traz a forma da ponta do início e da do fim (ponta reta, degrau de N mm ou corte oblíquo). Só para parede que fica nativa |
| `IR031` | Só com `OpcoesDoRevit::aceitar_furos_do_revit`: o fundo do furo é inclinado, e o peitoril entrou pela altura do trecho plano. O texto traz a queda, em mm. Só para abertura que fica nativa |
| `IR032` | Só com `OpcoesDoRevit::aceitar_furos_do_revit`: vão sem porta nem janela que só encosta na parede e não a corta: ignorado, e a parede segue nativa. Só para parede que fica nativa |
| `IR033` | Só com `OpcoesDoRevit::marcar`: o elemento foi marcado "A CONFERIR" a pedido da leitura do `.rvt`. O texto traz o motivo e, se houver, a diferença em mm. Um por GlobalId e motivo |
| `IR034` | Só com `OpcoesDoRevit::marcar`: quantos pedidos de conferência não acharam o objeto, sem GlobalId ou de elemento que não entrou na conversão. Um por arquivo |
| `IR035` | Só com `OpcoesDoRevit::aceitar_furos_do_revit`: a porta tem a marca do giro da folha no pé do vão (faixa de até 1 mm de altura que passa das laterais), e o vão entrou reto, sem ela. O texto traz a altura e quanto ela passa da lateral, em mm. Só para abertura que fica nativa |
| `IR036` | Só com `OpcoesDoRevit::pe_direito_na_faixa`: a distância até o próximo pavimento não está entre 2 e 6 m. Entram 2.800 mm, com a marca "A DEFINIR: pé-direito". O texto traz a distância. Um por pavimento |
| `IR037` | Só com `OpcoesDoRevit::criar_pavimento_que_falta`: o arquivo não tem pavimento, e entrou um só. O texto traz a cota, de onde ela saiu e quantas paredes (ou elementos) têm a base nela |
| `IR038` | Reimportação: o acabamento ou a espessura do piso ou do forro, ou a altura do forro, no arquivo difere do projeto: mantido o do projeto. Um aviso por campo, com o nome do cômodo. Vale também quando o arquivo traz só o nome do elemento como acabamento. Não sai para espessura 0 no arquivo (revestimento sem corpo) nem para acabamento vazio no projeto |
| `IR039` | Reimportação: o acabamento do projeto era o texto de reserva do arquivo (o nome do elemento, aparado) e o arquivo traz outro, que entra ("como no arquivo"); ou o forro que o projeto já tem não cabe no cômodo em que o arquivo o pôs, e ficam a altura e a espessura do arquivo. A conta usa o pé-direito do cômodo antes da importação e o do arquivo; o pavimento que a pessoa corrigiu para cima não entra nela. O texto diz o que mudou. Um aviso por campo, com o nome do cômodo |

## Opções do Revit

`OpcoesConversao::revit` (`OpcoesDoRevit`) guarda as regras que só valem para o IFC que o `leitor_rvt` tira de um `.rvt`. Todas vêm
**desligadas**, e desligadas a conversão é a de sempre. Quem abre o `.rvt` usa `OpcoesDoRevit::ligadas()`; regra nova entra como mais
um campo dela.

**Prova de que o IFC comum não muda** (`tests/conversao_congelada.rs`): a conversão (objetos, avisos, contagens; das malhas, só as contagens e a caixa) do corpus público, do projeto de exemplo
exportado e de um arquivo sintético é comparada com os retratos de `tests/dados/retrato/`, gravados pelo mesmo teste no commit
`6ddec77`, antes de a opção existir. Os Ids sorteados do projeto de exemplo são trocados por rótulos.

### `eixo_pela_espessura`

Sem ela, o comprimento da parede é sempre o X do placement. A `rvt` grava parte das paredes com a espessura no X, e uma parede de
2,37 m por 16 cm vira 16 cm de comprimento por 2,37 m de espessura, com os vãos recusados por não atravessarem a parede.

- **De onde vem o eixo**, na ordem: `IfcMaterialLayerSetUsage.LayerSetDirection` da parede (`AXIS1`: a espessura é o X do placement;
  `AXIS2`: o Y); o do tipo da parede; o lado menor da caixa do contorno, com `IR029`; com os lados iguais, o Y, com `IR029`. `AXIS3` é
  direção de laje: vale como arquivo que não diz.
- **O uso vence o lado maior.** Existe parede mais curta que grossa, e nela o Revit confirma o uso (abaixo).
- **Sentido:** do início para o fim é sempre o X positivo do placement (comprimento no X) ou o Y positivo (comprimento no Y). A parede
  no Y é lida num placement girado +90° em torno do Z local, que é giro e não espelho: lado de referência, faces, vãos, sentido da
  porta, tetos, pontas em ângulo e conferência do `Axis` seguem as regras de sempre, sem caso especial. O retângulo no mundo é o mesmo.
- **O sentido não é o do Revit.** Ele coincide com o da linha de localização da parede em cerca de metade dos casos, também na parede
  de comprimento no X, que não mudou.

**Quanto confiar no uso.** A `rvt` 0.31.0 só associa o conjunto de camadas à parede quando a soma das camadas bate com a medida do corpo
naquele eixo (`material_layer_set_usage`, em `ifc/mod.rs`). O escritor tem `.AXIS2.` como valor de quem não tem uso
(`ifc/step_writer.rs`), mas quem não tem uso também não tem o conjunto, então esse padrão não chega ao arquivo. Medido em 25/12/2026:

- Nos 11 pares, o eixo do uso é o da linha `Axis` do IFC do Revit nas 3.275 paredes comparadas (1.643 `AXIS1` e 1.632 `AXIS2`).
  Nenhuma discorda.
- Nesses pares, o uso contradiz o lado maior em 6 registros, que são 2 paredes repetidas nas versões do mesmo prédio (100 mm de
  comprimento por 200 de espessura; 50 por 100). `Length` e `Width` do IFC do Revit confirmam o uso nas duas. No Snowdon são mais 4,
  sem IFC do Revit para conferir.
- Parede em extrusão sem o uso só aparece nas amostras da Autodesk: 97 no Snowdon e 5 nas outras. São as de um material só e as de
  camadas que não formam o corpo.

**Resultado**, com a altura dos pavimentos já corrigida (PR 1):

| Projeto | Nativas, antes | Nativas, agora | Espessura maior que o comprimento, antes | Agora | Vãos nativos, antes | Agora |
|---|---:|---:|---:|---:|---:|---:|
| Habitação de concreto As-Built | 158 | 191 | 70 | 1 | 7 | 36 |
| Escritório de madeira As-Built | 88 | 114 | 41 | 0 | 33 | 70 |
| Casa de amostra 2023 | 15 | 20 | 6 | 0 | 6 | 12 |
| Snowdon, arquitetura | 91 | 95 | 39 | 1 | 23 | 32 |

Nenhuma parede deixou de ser nativa. As que entraram tinham os vãos recusados (58), passavam do teto de 10 m de espessura (6) ou são de
pontas em ângulo com as faces no Y (4). As duas mais grossas que longas são as do uso que contradiz o lado maior.

Certas em 5 mm contra o IFC do Revit (eixo, espessura, comprimento, faces e altura): habitação, de 81 em 158 para 179 em 191; escritório,
de 47 em 88 para 114 em 114. As 12 que faltam na habitação têm só a ponta diferente (de 30 a 270 mm, o canto que a `rvt` calcula de
outro jeito).

**Se alguém ligar num IFC comum:** nos três arquivos de arquitetura do corpus grande nada muda (todos trazem `AXIS2`). No IFC do
Axiordos, que não traz o uso, os objetos saem iguais e cada parede ganha um `IR029`. Só mudaria de eixo a parede mais curta que grossa
sem o uso.

### `aceitar_pontas_em_degrau`

No Revit cada camada da parede termina num ponto diferente do canto, e o contorno ganha uma escadinha na ponta. Sem a opção, essa
parede é `PerfilNaoRetangular`. Com ela (`degrau.rs`):

- **Aceita** o contorno feito, em volta, de uma face, uma ponta, a outra face e a outra ponta. A ponta atravessa a espessura sem voltar,
  o degrau de cada ponta tem até **uma espessura** (mais 0,1 mm) e sobra um trecho do meio com a espessura cheia. Ponto repetido ou no
  meio de uma aresta não conta.
- **A parede vai reta até o ponto mais distante de cada ponta**, para o canto fechar. As faces não saem do lugar. O eixo e o lado de
  referência seguem as regras da parede retangular e de `eixo_pela_espessura`.
- **Corte oblíquo simples** (a ponta é uma linha só, até 60°) continua até o meio da ponta, também na parede que tem degrau na outra
  ponta. Nessa parede o eixo é o da linha do meio, e vale a regra do trapézio de que cada face tem pelo menos a espessura: com uma face
  mais curta ela é `PerfilNaoRetangular`. Isso tira 1 das 1.220 paredes simplificadas medidas (faces de 500 e 650 mm para 540 de
  espessura), que não batia com o Revit.
- **Ponta arredondada ou em bico** (decisão): também é degrau. Ela atravessa a espessura sem voltar e não é uma linha só, então a parede
  vai reta até o ponto mais distante, com o tamanho da ponta no aviso e o mesmo limite de uma espessura. A meia-volta facetada tem meia
  espessura. A `ParedeSimplificada` não distingue essa forma da escadinha. O arco que não vem facetado (`IfcCompositeCurve`, por
  exemplo) continua recusado.
- **O `Axis`** é conferido só pela reta: ele termina onde o Revit parou a linha da parede, e não no ponto mais distante.
- **Contorno com mais de 256 pontos** é recusado sem análise (`PolilinhaComPontosDemais`), porque conferir se ele se cruza custa o
  quadrado dos pontos. Nos projetos medidos, a parede simplificada tem 30 pontos no máximo (mediana 8), e o maior contorno, um arco,
  182.
- **Vão no trecho do degrau:** o que atravessa a espessura cheia da parede fica nativo, na posição e na largura do arquivo. O que
  atravessa só a camada que existe ali não atravessa a parede reta: é `VaoNaoAtravessa` (`IR007`), e a parede inteira vai para
  referência (`IR018`), sem `IR030`.

**Resultado** (medido em 25/12/2026, direto do `.rvt`; antes = só `eixo_pela_espessura`). "Batem" é em 5 mm contra o IFC do Revit no eixo,
nas faces, na espessura, na altura e no comprimento. O que se compara é a **caixa envolvente** da malha do Revit, na direção da parede:
"bater" diz que a caixa é a mesma, e não que o contorno da ponta é igual.

| Projeto | Nativas, antes | Agora | Simplificadas | Maior degrau: mediana / p75 / p90 / máximo (mm) | Sem degrau: batem | Simplificadas: batem |
|---|---:|---:|---:|---:|---:|---:|
| Habitação de concreto As-Built | 191 | 245 | 54 | 79 / 390 / 405 / 405 | 179 de 191 | 52 de 54 |
| Habitação de concreto, licença | 190 | 247 | 57 | 79 / 390 / 405 / 435 | 190 de 190 | 57 de 57 |
| Habitação de madeira As-Built | 121 | 237 | 116 | 81 / 214 / 358 / 371 | 121 de 121 | 107 de 116 |
| Habitação de madeira, licença | 113 | 229 | 116 | 94 / 214 / 358 / 371 | 113 de 113 | 109 de 116 |
| Escritório de concreto As-Built | 275 | 408 | 133 | 87 / 87 / 92 / 455 | 273 de 275 | 132 de 133 |
| Escritório de concreto, licença | 266 | 400 | 134 | 87 / 87 / 92 / 455 | 265 de 266 | 132 de 134 |
| Escritório de madeira As-Built | 114 | 354 | 240 | 158 / 158 / 166 / 300 | 114 de 114 | 233 de 240 |
| Casa de amostra 2023 | 20 | 20 | 0 | | | |
| Snowdon, arquitetura | 93 | 462 | 369 | 64 / 108 / 168 / 305 | | |

Nenhuma parede que já era nativa se perdeu nem mudou. Das 850 simplificadas com par no IFC do Revit, 28 não batem, sempre só no
comprimento. Em 10 delas a outra ponta é um corte oblíquo, e a diferença é meia espessura exata: a caixa do Revit vai até o bico do
corte, e a parede daqui, até o meio dele. É a regra do corte oblíquo, e não erro de leitura. Nas outras 18 a `rvt` calcula o canto de outro
jeito (até 1.815 mm).

**O que conferir.** O tamanho do degrau, sozinho, diz pouco. Acima de 300 mm são 76 paredes (72 delas da habitação), e 13 não batem, de
7 GlobalIds que se repetem nas versões do mesmo prédio. Todas as 13 erram na ponta **sem** degrau: a que foi simplificada está certa. Dez são
as do corte oblíquo na outra ponta. Sem elas, são 3 de 66 acima de 300 mm e 15 de 774 até 300 mm. As condições que a conversão responde,
uma por método, nos sete pares:

| Condição | Paredes | Não batem | No Snowdon (sem IFC do Revit) |
|---|---:|---:|---:|
| Degrau numa ponta e corte oblíquo na outra | 10 | 10 | 0 |
| Trecho de espessura cheia menor que a espessura (6 das 8 são da linha de cima; sem elas, 2 de 46) | 52 | 8 | 6 |
| Degrau acima de 300 mm (`DEGRAU_GRANDE_MM`) | 76 | 13 | 3 |
| Nenhuma das três | 747 | 13 | 360 |

A mesma parede pode estar em mais de uma linha. Com `marcar`, qualquer uma das três marca a parede "A CONFERIR: ponta simplificada"; a
conversão não recusa nada por elas.

**Cantos.** Em L, em T e a 45° com as duas paredes em degrau, a planta fecha, as faces de dentro não mudam e a largura livre é a mesma
(`tests/pontas_em_degrau.rs`). A 45° sobra um bico de poucos milímetros na face de fora. Na ponta que não encontra outra parede, o que a
ponta reta acrescenta é no máximo o degrau informado.

**Cômodo a partir das paredes** (limitação). `modelo::detectar_contornos_de_paredes` trabalha com os eixos e exige que eles se toquem
(0,001 mm). A parede em degrau vai até a ponta da camada mais comprida, que pode ficar antes do eixo da outra parede. A planta fecha,
mas o cômodo não é achado:

- **Canto em L com o eixo na face de fora:** a parede que para começa depois do eixo da que passa (20 mm no teste), e a sala não sai. Com o
  eixo no meio ou na face de dentro, os eixos se cruzam e ela sai.
- **Encontro em T, também com o eixo no meio:** a divisória para dentro da outra parede, antes do meio dela (80 mm no teste). As duas
  salas saem como uma só.

O leitor não estica o eixo para tocar no outro, porque isso mudaria o comprimento e a área da parede. O teste
`limitacao_comodo_so_e_achado_se_os_eixos_se_tocam` registra os dois casos.

**Se alguém ligar num IFC comum:** no corpus pequeno nenhuma parede muda. No grande, entram mais 12 no Clinic (3 com `IR030`; as outras
são retângulo ou trapézio com ponto a mais no contorno) e 4 no Duplex; no Esplanades nada muda.

### `aceitar_furos_do_revit`

No Revit o fundo do furo da janela desce para o lado de fora, para a água escorrer, e o corpo do vão sai como **malha fechada**
(`IfcTriangulatedFaceSet` ou `IfcPolygonalFaceSet`), e não como bloco. Sem a opção, o vão é `GeometriaNaoSuportada`, a janela é
`VaoNaoNativo` e a parede inteira vai para referência. Com ela (`furo.rs`):

- **O que é lido:** a malha fechada, de um corpo só, que é um prisma ao longo do comprimento da parede: duas laterais planas e
  perpendiculares a ela, e todas as outras faces paralelas a ela. O bloco reto em malha entra pela mesma leitura e dá a mesma abertura
  que em extrusão. A folga é de 0,1 mm em tudo.
- **Só conta o que está entre as faces da parede.** A malha da `rvt` passa das faces (até 500 mm de cada lado nos projetos medidos), e
  o que passa não tira material. Topo e fundo são conferidos só no trecho de dentro.
- **Regra do peitoril: vale a altura do trecho plano, o do lado de dentro.** O fundo é aceito quando é todo plano, ou quando é plano a
  partir de uma face da parede e daí desce numa **única** rampa reta até a outra face. Nessa forma só há um candidato: o trecho plano
  encosta numa face e fica acima de todo o resto. O lado de dentro é o do trecho plano; o arquivo não diz qual é.
- **O trecho plano tem ao menos 20 mm de largura.** Isso barra a lasca que sobra na quina de um fundo todo inclinado. O mínimo não
  acompanha a parede porque a rampa também não acompanha: nas 244 malhas medidas ela tem de 50 a 90 mm, e o trecho plano, de 262 a 520 mm.
  Todas são de paredes de 341 a 570 mm; não houve amostra com rampa em parede fina. Antes de medir,
  os trechos na mesma reta são juntados (folga de 0,01 mm): um ponto a mais no contorno não cria nem alarga um trecho plano.
- **O que não dá certeza vai para referência**, com o motivo: fundo todo inclinado (`FundoDoVaoSemTrechoPlano`); degrau, dois trechos
  planos, rampa que sobe ou trecho plano com menos de 20 mm (`FundoDoVaoIrregular`).
- **Queda** é a distância, na vertical, do trecho plano ao ponto mais baixo do fundo **dentro da parede**. O que desce abaixo da base da
  parede não a corta e não conta. Acima de 0,1 mm sai o `IR031`, e a abertura entra em `peitoris_simplificados`.
- **Porta** com o trecho plano na base da parede continua com peitoril zero, como sempre.
- **Custo limitado:** 1.024 cantos de face por malha (a maior medida tem 64 triângulos, ou 192 cantos), 1.024 pontos na lista e
  128 KiB de texto por malha, somando cada registro a cada vez que é citado. Acima disso, `MalhaDoVaoComFacesDemais`, sem análise. O vão é
  lido no máximo duas vezes (o furo e a caixa do `IR032`), e o tempo máximo e o cancelamento são conferidos a cada vão. `PnIndex` e face com furos não são lidos (`GeometriaNaoSuportada`).
- **Vão no trecho do degrau:** a mesma regra de `aceitar_pontas_em_degrau`. O furo tem de atravessar a espessura cheia da parede.
- **Marca do giro da folha:** a porta tem no chão uma faixa de até 1 mm de altura que passa das laterais do vão (o risco do giro no
  Revit). Com ela, o vão entra reto, sem a marca, e a porta fica nativa e editável, desde que o pé da marca esteja na base da parede
  (dentro da tolerância). A marca não é gravada, e a conversão sai com `IR035` (GlobalId, altura e quanto passa da lateral). Acima de
  1 mm, lateral inclinada ou pé fora da base, continua em referência, com o motivo. Decisão do Felipe, 26/12/2026: aceitar, em PR à parte.
  Nas 24 portas medidas, a marca tem 1 mm de altura e passa 243 mm da lateral. Ela pode passar da ponta da parede ou chegar ao vão
  vizinho: não entra em conta nenhuma, porque o vão é lido pelo topo. O limite de 1 mm tem a folga de 0,1 mm das outras medidas. A
  malha é lida uma segunda vez só na porta que o leitor comum recusou.

**Vão que não corta nada.** A `rvt` também escreve vãos vazios que só encostam na face da parede. A caixa do vão toca a da parede, e o
que as duas têm em comum numa das direções é zero (até 0,1 mm). Sem porta nem janela, ele é ignorado com `IR032` e a parede segue nativa.
Com porta ou janela, continua levando a parede para referência. Se a parede tem uma **ponta em corte oblíquo**, encostar no fim do
comprimento não basta, só na espessura ou na altura: o comprimento para no meio do corte, e a parede de verdade vai até o bico. Se a parede
cai por causa de outro vão, o `IR032` não sai, e o vão vai com ela (`ParedeHospedeiraNaoNativa`). O vão **afastado** da parede também
continua: a posição de um dos dois pode estar errada. O nicho (não atravessa) e o vão que passa da ponta continuam em referência, e nada é aparado.

**Resultado** (medido em 26/12/2026, direto do `.rvt`; antes = as outras duas opções ligadas). Paredes que "batem" seguem o critério de
`aceitar_pontas_em_degrau`.

| Projeto | Paredes nativas, antes | Agora | Batem | Janelas, antes | Agora | Portas, antes | Agora | Vãos vazios | `IR031` | `IR032` | `IR035` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Habitação de concreto As-Built | 245 | 270 | 253 | 0 | 54 | 47 | 56 | 4 | 49 | 0 | 7 |
| Habitação de concreto, licença | 247 | 275 | 275 | 0 | 54 | 47 | 56 | 4 | 49 | 3 | 7 |
| Habitação de madeira As-Built | 237 | 254 | 239 | 0 | 31 | 42 | 48 | 7 | 31 | 0 | 5 |
| Habitação de madeira, licença | 229 | 246 | 235 | 0 | 31 | 41 | 47 | 7 | 31 | 0 | 5 |
| Escritório de concreto As-Built | 408 | 426 | 423 | 0 | 4 | 147 | 152 | 57 | 0 | 17 | 0 |
| Escritório de concreto, licença | 400 | 426 | 423 | 0 | 0 | 142 | 146 | 50 | 0 | 27 | 0 |
| Escritório de madeira As-Built | 354 | 371 | 364 | 0 | 66 | 113 | 119 | 40 | 0 | 14 | 0 |
| Casa de amostra 2023 | 20 | 20 | | 0 | 0 | 10 | 10 | 2 | 0 | 0 | 0 |
| Snowdon, arquitetura | 462 | 462 | | 0 | 0 | 73 | 73 | 44 | 0 | 0 | 0 |

Nenhuma parede nem abertura que já era nativa se perdeu ou mudou de medida. Das 148 paredes que entraram, 13 não batem no comprimento: são
as de corte oblíquo na outra ponta, com a meia espessura exata já explicada acima. As 1.028 aberturas nativas com malha no IFC do Revit (240
janelas e 45 portas novas) batem em 5 mm na posição, na largura, na altura e no peitoril; a maior diferença é de 0,01 mm. O peitoril do
IFC do Revit foi lido na malha do próprio vão dele, como a cota mais frequente do fundo em 41 linhas ao longo da espessura da parede: é a
mesma regra do trecho plano, e não um campo escrito pelo Revit.

**Tamanho da queda.** Habitação de concreto: 46 de 46 mm e 3 de 23 mm em cada versão. Habitação de madeira: 31 de 46 mm em cada versão.
Nos escritórios o trecho plano está na base da parede, e a rampa desce por fora dela: queda zero. Na casa e no Snowdon não há malha de
fundo inclinado lida. O máximo é 46 mm; `QUEDA_GRANDE_MM` (50 mm) fica logo acima e hoje não marca nenhuma. A conversão não recusa
nada por ela; com `marcar`, a abertura que passa ganha "A CONFERIR: peitoril simplificado".

**O que ainda segura a parede:** o nicho (700 × 700 × 50 mm na maioria), o vão que passa da ponta da parede e 3 portas com
`LateraisDoVaoNaoRetas`, as que têm rebaixo de verdade em toda a volta. As outras 24, com a marca de 1 mm de altura do giro da folha no
pé do vão, entram editáveis (ver "Marca do giro da folha" acima), cada uma com o aviso `IR035`. Um furo com degrau no topo entra quando o degrau está fora da parede, e
é `TopoDoVaoNaoHorizontal` quando está dentro.

**Se alguém ligar num IFC comum:** no corpus pequeno nada muda (`ligada_no_corpus_publico_nao_muda_nada`). No grande, entram mais 2 paredes
no Clinic, cada uma com um vão que só encosta (`IR032`), e no Duplex e no Esplanades nada muda. A regra não depende de o arquivo
ter vindo de um `.rvt`: o vão em malha fechada e reta de outro programa também passaria a entrar.

### `marcar`

Deixa reconhecível o que veio do Revit e marca o duvidoso. São etiquetas do projeto, de nome fixo (`modelo::apresentacao`), então ficam
depois de salvar e reabrir sem mudar o formato do arquivo:

- **"Veio do Revit"** em todo objeto que a aplicação cria (nível, ambiente, cômodo, parede, abertura, piso, forro, pilar, viga, laje e malha) e
  no que veio de IFC e ela muda.
  É só de origem: não gera pendência no caderno e não sai quando a pessoa confere.
- **"A CONFERIR: \<motivo>"** só no que tem suspeita, uma etiqueta por motivo (`modelo::MotivoAConferir`). O tamanho da diferença vai no
  aviso `IR033`, não no nome. A conversão marca sozinha a ponta e o peitoril simplificados de risco. O resto chega em
  `OpcoesConversao::suspeitas_do_revit`, por GlobalId, porque o `leitor_ifc` não depende do `leitor_rvt`:

| `leitor_rvt::Relatorio` | Motivo | `diferenca_mm` |
|---|---|---|
| `aproximados` | `FormaEmCaixa` | nenhuma |
| `paredes_a_conferir`, `AlturaOuEspessura` | `AlturaOuEspessura` | a do relatório |
| `paredes_a_conferir`, `Comprimento` | `Comprimento` | a do relatório |
| `paredes_a_conferir`, `SemMalha` | `SemDesenhoSalvo` | nenhuma |
| `paredes_a_conferir`, `JaEmMalha` | não entra (ver abaixo) | |
| `paredes_com_malha_divergente` | `AlturaOuEspessura` | nenhuma |

O motivo `SoAForma` ("A CONFERIR: o Revit agora traz só a forma") não vem da leitura: é a aplicação que o dá, ao trazer de novo (ver
"Reimportação").

GlobalId vazio ou desconhecido só conta no `IR034`. GlobalId repetido no arquivo marca todos os que o têm.

**`JaEmMalha` não ganha marca.** A parede é o último desenho salvo pelo Revit e entra em referência, sem cálculo com que comparar. Isso não
quer dizer que ela está certa: o **comprimento não é garantido**, porque o desenho divide os cantos de outro jeito
(`leitor_rvt::Relatorio::paredes_da_malha`). São de 2 a 31 por projeto nas amostras. Quem mostra essa contagem à pessoa é a tela da
importação ("comprimento não garantido"; ver `docs/leitor-rvt-processo.md`).

**Vão com dúvida.** Quando o GlobalId é o do vão (`IfcOpeningElement`), a marca vai para a abertura, que tem o Id da porta ou da janela dele.
Se a parede vai para referência, o vão não entra, e a porta em referência não herda a marca: ela tem a própria forma. No Snowdon, os 47
vãos aproximados não têm porta nem janela: 19 estão em parede nativa e são marcados, e 28 estão em parede em referência.

**Quanto marca**, nos nove projetos de amostra (paredes nativas e em referência; a porcentagem é das paredes do projeto):

| Projeto | Paredes | Altura ou espessura | Comprimento | Sem desenho | Ponta | Forma em caixa (paredes / outros objetos) | Linhas na lista |
|---|---:|---:|---:|---:|---:|---:|---:|
| Habitação de concreto, obra | 369 | 13 (3,5%) | 7 (1,9%) | 1 (0,3%) | 35 (9,5%) | 0 / 187 | 243 |
| Habitação de concreto, licença | 345 | 12 (3,5%) | 3 (0,9%) | 0 | 38 (11,0%) | 0 / 177 | 230 |
| Habitação de madeira, obra | 367 | 18 (4,9%) | 4 (1,1%) | 4 (1,1%) | 35 (9,5%) | 0 / 235 | 296 |
| Habitação de madeira, licença | 355 | 14 (3,9%) | 4 (1,1%) | 4 (1,1%) | 36 (10,1%) | 0 / 220 | 278 |
| Escritório de concreto, obra | 607 | 15 (2,5%) | 4 (0,7%) | 4 (0,7%) | 2 (0,3%) | 0 / 334 | 359 |
| Escritório de concreto, licença | 589 | 20 (3,4%) | 6 (1,0%) | 0 | 10 (1,7%) | 0 / 341 | 377 |
| Escritório de madeira, obra | 611 | 29 (4,7%) | 12 (2,0%) | 1 (0,2%) | 8 (1,3%) | 0 / 319 | 369 |
| Casa de amostra 2023 | 47 | 0 | 2 (4,3%) | 0 | 0 | 0 / 35 | 37 |
| Snowdon, arquitetura | 1.078 | 61 (5,7%) | 51 (4,7%) | 45 (4,2%) | 9 (0,8%) | 16 (1,5%) / 500 | 682 |

Nenhum motivo passa de 11% das paredes. Fora delas, "forma em caixa" pega quase todo cômodo dos sete projetos de habitação e escritório
(de 83% a 100%), porque o ambiente entra pela caixa gravada no `.rvt`, e não pelo contorno. `PeitorilSimplificado` não marca nenhuma.

**Na tela.** A lista "A conferir" (`Sessao::linhas_a_conferir`, no `editor`) agrupa por motivo e tipo de objeto, com uma linha por objeto e
motivo. "Conferido" tira só a marca daquele motivo, e "Conferir os N" tira a do grupo inteiro num passo de desfazer só. Parede e abertura,
nativas ou em referência, não têm o botão do grupo: na nativa a marca segura o PDF final, e a conferência é uma a uma.

**O grupo da referência sai do nome dela.** A malha não guarda o tipo do IFC: a lista o lê no nome que a conversão grava ("Alvenaria
(IfcWall)" ou, sem `Name` no arquivo, "IfcWall sem nome"). Por isso, **renomear a malha a tira do grupo** de paredes ou de portas e janelas
em referência: ela passa para "objetos", que se conferem de uma vez. Só fica a parede com motivo que é só de parede (altura ou espessura,
comprimento, sem desenho salvo, ponta simplificada).

**Custo do clique.** "Conferido", "Conferir os N" e o "Desfazer" da lista só mudam etiquetas, que a cena 3D não lê: ela não é remontada.
Medido no programa inteiro (release, 4 núcleos, sem placa de vídeo), num escritório com 12.740 malhas e 186 MB, o clique leva de 34 a 56 ms
com o 3D na tela e de 36 a 44 ms com a planta; remontando a cena, seriam cerca de 1,2 s nos dois. A maior parte (de 23 a 40 ms) é o peso do
projeto, que serializa o projeto inteiro a cada mudança; a entrega ao arquivo leva de 3 a 9 ms. O desenho do quadro 3D vem depois e não
entra na conta: sem placa, 2 de 12 cliques tiveram um quadro de cerca de 830 ms, de causa não confirmada; com placa não foi medido. O Ctrl+Z dado na planta segue o caminho das edições dela: não há garantia de que a cena não seja remontada.

### `pe_direito_na_faixa`

O pé-direito do pavimento é a distância até o próximo (`Axiordos.PeDireito`, quando existe, vale mais). No Revit muito nível não é piso:
nível do mar, fundação, topo de laje, platibanda. Com a opção, a distância só vale de **2.000 a 6.000 mm**, com os limites. Fora disso
entram 2.800 mm com a etiqueta **"A DEFINIR: pé-direito"** (`modelo::ETIQUETA_A_DEFINIR_PE_DIREITO`, a mesma do reconhecimento do DWG)
e o aviso `IR036`. O **último pavimento** já levava 2.800 mm com o `IR003`; com a opção leva também a etiqueta. A distância que passava do
limite do modelo fazia o pavimento ser ignorado (`IR016`); com a opção ele entra, com os 2.800 mm.

- A etiqueta vai no pavimento e nos ambientes que repetem o pé-direito dele. Salvar o nível no programa corrige todos e tira as etiquetas.
- O cômodo guarda sempre a altura que o arquivo dá a ele, mesmo se for igual aos 2.800 mm: corrigir o pavimento não a muda. Se ela está na
  faixa, o ambiente do cômodo também a recebe, sem etiqueta.

| Projeto | Pavimentos | "A DEFINIR" | Distâncias que não servem (mm) |
|---|---:|---:|---|
| Habitação de concreto, obra e licença | 8 | 3 | 47.300 e 1.770 |
| Habitação de madeira, obra e licença | 8 | 3 | 47.300 e 1.770 |
| Escritório de concreto, obra e licença | 10 | 4 | 51.000, 700 e 800 |
| Escritório de madeira, obra | 10 | 5 | 51.000, 700, 800 e 6.061 |
| Exemplo avançado da Autodesk | 5 | 2 | 600 |
| Snowdon, arquitetura | 18 | 14 | 13, de 330 a 1.676 |

A conta inclui o último pavimento. Os 6.061 mm do escritório de madeira são de um andar de verdade, 61 mm acima do limite. O número de cômodos
nativos não muda em nenhum.

### `criar_pavimento_que_falta`

Sem pavimento no arquivo, nada vira nativo (`SemPavimento`). Com a opção entra um só, "Pavimento criado na importação", com 2.800 mm a definir e
o aviso `IR037`. Tudo o que está no projeto, no terreno ou no prédio, ou solto, é dele.

- **Cota**: a da base mais baixa das paredes; sem parede, a dos outros elementos; sem nada que se meça, zero. A base sai da extrusão ou da malha
  de faces; o elemento de outra forma não entra na conta.
- **Id**: sai do GlobalId do `IfcProject` (ou do terreno, ou do prédio). Trazer o arquivo de novo não cria outro, e o nome que a pessoa deu fica. A
  cota segue o arquivo.
- **Revit 2015 e 2016** (limite): o Id do pavimento pode mudar de uma versão salva para outra. Quando o arquivo não guarda o GlobalId do
  projeto, a `rvt` só sabe calculá-lo de 2017 em diante; antes, ela o tira do identificador do documento que, segundo ela, muda cada vez que
  o arquivo é salvo. O mesmo vale para os pavimentos que o arquivo tem. Trazer o mesmo arquivo não cria nada; trazer o que foi salvo depois
  pode criar outro pavimento, e o antigo fica no projeto. Não foi medido: não há amostra de duas versões salvas do mesmo projeto desses anos.
- **De 2022 para 2023** a conta do GlobalId dos pavimentos também muda: na casa de amostra, trazer a versão de 2023 sobre a de 2022 cria os 6
  pavimentos de novo.
- **Parede perdida muito abaixo**: leva o pavimento junto, e as outras ficam em referência (`BaseForaDoPisoDoNivel`). Não há regra que a
  descarte; o `IR037` mostra a cota e quantas paredes estão nela.

Na amostra de estrutura da Autodesk, a única sem pavimento, a cota é -2.700 mm, com 4 das 9 paredes nela. Viram nativos 2 paredes, 106 vigas e
5 lajes; antes, nada.

## Regra de Ids

- Objeto com GlobalId válido e único: o Id é o UUID do GlobalId (`bytes_do_guid`, o mesmo do exportador). Um IFC do nosso
  exportador volta com os mesmos Ids dos objetos de origem (teste `ids_e_campos_de_cada_objeto_voltam_iguais`).
- GlobalId inválido ou repetido: Id determinístico pelo tipo e pelo número do registro (aviso `IR004`).
- Ambiente criado pela conversão: Id determinístico pelo registro do cômodo ou pelo nível e nome do grupo de paredes.
- `aplicar` com Id já ocupado no projeto: o objeto recebe `Id::novo()` e sai o aviso `IR012`. Referências a ele são remapeadas.
  Por isso `aplicar` duas vezes cria objetos novos (teste `aplicar_duas_vezes_cria_ids_novos_com_aviso_e_projeto_valido`).

## Regra de deslocamento

A conversão calcula o deslocamento antes de ler qualquer geometria (`calcular_deslocamento`, uma vez):

- **Origem:** o placement do primeiro `IfcBuilding`; sem ele, o do primeiro `IfcSite`; sem ele, o do primeiro `IfcBuildingStorey`
  (só o x e o y vêm dele; ver z abaixo).
  O relatório diz qual foi usada em `origem_do_deslocamento` (`"nenhuma"` se nenhuma serve). Sanidade antes de usar: a origem
  com valor não finito ou acima de 1e12 mm não é usada (`IR015`).
- **x e y:** se a origem passa de 1 km (1e6 mm), é arredondada ao metro; abaixo disso, fica 0. O resultado vai para
  `relatorio.deslocamento_mm`.
- **z:** com `IfcBuilding` ou `IfcSite`, o zero vertical é a cota da origem, sem arredondar (decisão I7 da revisão). As elevações dos
  níveis são medidas a partir dele, então o Esplanades não sai com níveis 14 m acima do zero. Sem nenhum dos dois, o zero é o do
  pavimento declarado: cota do placement menos o atributo `Elevation` dele (sem `Elevation`, zero). Assim o primeiro pavimento do
  arquivo (pode ser o subsolo) não vira zero. Vai para `relatorio.zero_vertical_mm`. A altitude do `IfcSite`, quando há, vai para
  `relatorio.altitude_do_site_mm`.
- **Limite:** o deslocamento é subtraído antes de `dentro_do_limite` e de `poligono_simples`; só então vale o limite de 1e9 mm do modelo.
- **Para voltar ao sistema original:** some `deslocamento_mm` (x, y) e `zero_vertical_mm` (z).

A estrutura `Deslocamento` (em `geom.rs`, reexportada como `conversao::Deslocamento`, `pub`) e a função `da_origem` são
reaproveitáveis: o PR 3 aplica o mesmo deslocamento às malhas (a `MalhaLida` da etapa 0 tem `origem_mm`). `trasladar` fica
`pub(crate)`, porque recebe o tipo interno `Transformacao`.

## Campos que não voltam no round-trip

O teste `ida_e_volta` (`tests/conversao_ida_e_volta.rs`) exporta o projeto de exemplo (perfil completo e leve) e converte de volta:

- **Sentido de abertura** (`SentidoAbertura`): o exportador não escreve a operação da porta, e a conversão não chuta
  (aviso `IR006`). Todo vão do nosso arquivo volta com `sentido: None`.
- **Material de piso e de forro**: `None`. O acabamento volta por `Axiordos.Acabamento`, senão pelo material ou nome.
- **Id do vão sem folha** (`Vao`): resolvido no PR 3. O exportador passou a dar ao vazio o GlobalId da própria abertura, então
  o vão volta com o Id original (o teste de ida e volta confere o Id).
- **Pavimento extra**: o exportador cria o `IfcBuildingStorey` "Sem nível (elevação 0)" para objetos sem nível. A conversão lê
  como nível (um a mais que o projeto de origem).
- **Forro de espessura zero**: sai sem corpo (IFC4); volta com espessura zero e aviso `IR008`.
- **Ambientes**: o projeto de origem tem os ambientes que ele criou. A conversão cria os seus (ver "Mapeamento"). Os nomes e os
  Ids de ambiente não são os mesmos.

Os campos que o teste do PR não comparava (ambiente da parede, fase de abertura, piso, forro, contorno, nível e pé-direito do
cômodo) são conferidos em `ida_e_volta_campos_que_o_teste_do_pr_nao_compara`.

## Referências (PR 3)

O que não vira nativo (`pendentes_de_referencia`) ganha uma malha: cada elemento com malha vira um `ObjetoMalha` de referência
(`Conversao::referencias`, `ReferenciaLida`), com um .glb da forma. `aplicar` grava o `ObjetoMalha` e um `Recurso` por .glb
distinto. A malha é gerada **só para os pendentes** (`geometria::gerar_de_elementos`), com as mesmas contas por objeto, limites,
cancelamento e teto de 800 MB da leitura. Os nativos não pedem geometria.

### Regras

- Todo pendente com malha vira referência: paredes não nativas, lajes, pilares, vigas, escadas, coberturas, guarda-corpos,
  cortinas, móveis, chapas, cômodos e revestimentos não nativos, e os demais `IfcProduct` com corpo (`TipoNaoConvertido`).
- Sem malha (a ifc-lite falhou ou passou de um limite): sai de `pendentes_de_referencia`, conta como ignorado e leva o aviso
  `IR020` com o motivo de não ser nativo e o da falta de malha.
- **Aberturas (`IfcOpeningElement`) não têm malha própria.** O furo é da malha da parede hospedeira, que tem os furos quando a
  parede é referência (`IR018`, `IR014`). Sem o furo, a abertura sai ignorada com `IR020` e a causa certa: a parede tem mais de 256
  aberturas e a malha dela saiu sem os furos (`IR022`), ou `aplicar_vazios = false` (os furos não foram aplicados, e a abertura não
  vira caixa sólida de referência). Antes, a caixa das aberturas entrava com `aplicar_vazios = false` e a causa dizia "o furo fica na
  malha" mesmo quando não ficava.
- **Porta ou janela** com corpo vai para referência com a própria malha, mesmo sem vão (`PortaOuJanelaSemVao`) ou com vão que não
  ficou nativo. Antes sumia com `IR013` (10 IfcDoor do Clinic_Architectural).
- **Terreno (`IfcSite`) com corpo** vai para referência. Espacial sem corpo não é elemento e não conta. `IfcBuilding` e
  `IfcProject` com corpo também vão para referência (não há caso no corpus).
- **Móvel do Axiordos** (`IfcFurniture` com o conjunto `Axiordos`): referência, com o aviso `IR021`.
- **Pavimento** (`nivel_do_elemento`): sobe a cadeia de estrutura a partir do próprio elemento, pelo que o contém
  (`IfcRelContainedInSpatialStructure`) ou, se não há, pelo que o agrega (`IfcRelAggregates`), com limite de profundidade (8) e
  proteção contra ciclo. Assim montante e placa de cortina de vidro, lance de escada, parte de elemento e espaço (que é agregado
  ao pavimento) acham o pavimento; um elemento contido num espaço chega ao pavimento do espaço. Sem pavimento: grupo "Importado do
  IFC" sem pavimento, com pé-direito de 2800 mm (`PE_DIREITO_DO_ULTIMO_NIVEL_MM`).
- **Parede rebaixada** (`IR018`) solta o GlobalId que tomou, e a referência dela (e a da porta do vão rebaixado) ganha o Id do
  GlobalId sem `IR004`. Um GlobalId repetido de fato continua com o primeiro que o tomou.

### Coordenadas e posição

- O mundo do elemento é `origem_mm + posicao` da malha (f64). Subtrai-se o **mesmo** `Deslocamento` das paredes (horizontal e
  zero vertical).
- A translação do objeto (`ObjetoMalha::posicao.translacao`, em mm do programa) é esse centro. A malha guarda só as posições
  relativas a ele, em mm do IFC (Z para cima), convertidas para o glTF. A rotação de `posicao` é a identidade.
- **Cota relativa ao piso do ambiente** (decisão tomada, como o `Movel`): o leitor entrega `ReferenciaLida::posicao.z` na cota do
  mundo (sem o zero vertical). Quem aplica grava `posicao.z` = essa cota menos `VistaProjeto::cota_do_ambiente` do ambiente final,
  já com os níveis do arquivo inseridos (I-2). Ambiente sem nível: a cota é a do nível mais baixo do projeto (S3), ou zero. Assim
  a altura na obra não depende do nível mais baixo do arquivo, e a reimportação, que mantém o ambiente do projeto, cai na mesma
  conta. Um cubo com a base no pavimento de 3000 mm tem `posicao.z` = 3250 no leitor e 250 gravado (o centro, de 500 mm).
- O .glb é em metros, com Y para cima: `(x, y, z) mm -> (x, z, -y) / 1000`, a mesma passagem de `render-cena` (`para_gltf`). O
  `importador` faz a volta pela matriz de `vista3d` (`matriz_de_unidade_e_eixo`, eixo Y) e aplica a posição depois.
- Precisão: as posições locais saem numa grade de 0,01 mm antes do f32 (erro de até 0,005 mm). Medido em
  `tests/referencias.rs`: a caixa lida pelo `importador` a partir do .glb e da posição bate com a caixa do modelo a 0,5 mm ou
  menos (chapas e móveis do exemplo de fábrica); um elemento a 6,6 km da origem cai junto do vizinho, com a mesma precisão.

### Deduplicação

- `Biblioteca` guarda cada .glb distinto uma vez (FNV-1a como índice, com comparação byte a byte). Duas referências com o mesmo
  conteúdo compartilham o `Arc<[u8]>` (`ReferenciaLida::glb`), e a conversão não duplica a memória.
- O conteúdo é a forma (posições na grade, normais, índices), o material (cinza neutro, porque a etapa 0 não lê a cor da ifc-lite)
  e o nó, que leva o **tipo IFC** (ver "Decisões técnicas"). Duas peças com a mesma forma e o mesmo tipo dão um .glb só, com
  duas posições.
- `aplicar` chama o registrador **uma vez por .glb distinto**. Depois de registrar, procura no projeto (dentro da transação) um
  `Recurso` com o mesmo hash e o reaproveita; só insere o recurso se o projeto não tem um igual. Assim a segunda aplicação no
  mesmo projeto não repete recursos (antes saía `RecursoRepetido` e a importação inteira voltava atrás), e `ResumoAplicacao::recursos`
  conta só os novos. `glbs_distintos()` diz quantos são.
- **Desvio do briefing (pendência 21):** o briefing pedia que o registrador **não fosse chamado** para um .glb que o projeto já
  tem. Para isso é preciso o hash antes de registrar, e o hash é o SHA-256 do pacote `arquivo`: calculá-lo na conversão pede a
  dependência `sha2` no `leitor_ifc`. Não foi adicionada. O registrador (`Documento::adicionar_recurso`) é idempotente pelo conteúdo,
  então a chamada extra só custa o hash.

### Ids e nomes

- Id do `ObjetoMalha` = UUID do GlobalId (mesma regra dos nativos; `IR004` se o GlobalId for inválido ou repetido). `guid_ifc`
  do `ifc` devolve o GlobalId de volta. Para o `IR004` valer, só conta GlobalId repetido de fato: a parede rebaixada e a porta do
  vão rebaixado soltam o GUID que tomaram antes (ver "Regras"). No corpus grande, `IR004` = 0 nos quatro arquivos, e nenhum Id de
  referência sai do UUID do GlobalId (teste `corpus_grande_ids_e_niveis_das_referencias`). Antes desta correção, o IR004 de 40
  (Clinic_Architectural) e de 183 (Esplanades) era falso.
- Nome: o `Name` do elemento, senão "<Tipo IFC> sem nome"; com nome, o tipo IFC vai entre parênteses (ex.: "Laje 01 (IfcSlab)").
  Os tipos comuns saem na caixa IFC (`IfcSlab`); os demais, em maiúsculas, como estão no arquivo (o STEP não guarda a caixa).
- Ambiente: o do cômodo nativo que contém o elemento (`IfcRelContainedInSpatialStructure` para um `IfcSpace` nativo); senão o
  "Importado do IFC" do pavimento, criado se não existir. Com mais de um pavimento com paredes ou referências, o nome leva o
  pavimento, como nas paredes.

### Exportador (crates/ifc)

- O `IfcOpeningElement` de um vão sem folha tem o GlobalId da própria abertura (`guid_ifc(base)`), em vez do derivado "vazio".
  Porta e janela não mudam: o vazio delas segue derivado, e a folha leva o GlobalId da abertura, como antes.

### Números (release, medidos neste PR)

Conversão = thread de conversão (`relatorio.tempo`), com as malhas, sem a leitura do disco. VmHWM = pico do processo, com um
arquivo por processo, incluindo a leitura. Os tempos do PR 2 (sem malha) estão na coluna ao lado. Onde há duas faixas, são duas
execuções; a variação entre execuções chega a cerca de 15%. Clinic_Structural não foi repetido, e o tempo do PR 2 não foi medido.

| Arquivo | Referências | .glb distintos | Ignorados (dos quais IR020) | Conversão PR 2 (s) | Conversão PR 3 (s) | VmHWM (MB) |
|---|---|---|---|---|---|---|
| Duplex_A.ifc | 167 | 141 | 34 (34) | 0,025 | 0,10 | 23,9 |
| Clinic_Architectural.ifc | 1.403 | 961 | 121 (121) | 0,18 | 0,50 a 0,54 | 87,2 |
| Clinic_Structural.ifc | 1.070 | 460 | 7 (7) | não medido | 0,54 a 0,81 | 115,5 |
| Esplanades_AR.ifc | 1.685 | 574 | 596 (596) | 0,14 | 3,70 a 3,91 | 83,0 |

(Medido no release, depois das correções. Antes delas, Clinic_Architectural tinha 1.393 referências e 956 .glb: as 10 portas sem
vão sumiam com `IR013`.)

- Bytes dos .glb: Duplex 1,32 MB distintos (1,59 MB sem deduplicar); Clinic Architectural 9,19 MB (10,19 MB); Clinic Structural
  4,23 MB (18,55 MB); Esplanades 2,79 MB (8,68 MB).
- Tipos IFC lidos (medidos): Esplanades: IfcWindow 297, IfcDoor 206, IfcSpace 285, IfcBuildingElementProxy 200, IfcRailing 200,
  IfcWallStandardCase 194, IfcRoof 78, IfcBeam 37, IfcColumn 37. Clinic_Architectural: IfcMember 534, IfcCovering 250, IfcPlate 172,
  IfcFurnishingElement 118, IfcFlowTerminal 102, IfcWallStandardCase 140, IfcDoor 34.
- Ignorados com `IR020` e a causa "a abertura não tem malha própria" (`IfcOpeningElement`): 32 em Duplex (mais 2 com "a parede
  hospedeira não virou referência com malha"), 121 em Clinic_Architectural e 592 em Esplanades (mais 3 com a causa da parede
  hospedeira). Fora isso: 1 `IfcGrid` em Esplanades, sem triângulos ("a geometria do elemento não tem triângulos"). O `IR013` de
  porta sem vão e de preenchedor de outro tipo deixou de existir no corpus (pendência 18, resolvida).
- Pavimento das referências (`ambientes`): antes, sem pavimento ("SEM NIVEL"): Duplex 15, Clinic_Architectural 730, Esplanades 315.
  Agora, nenhuma: todas as referências têm pavimento nos três arquivos (teste `corpus_grande_ids_e_niveis_das_referencias`).
- Esplanades subiu de 0,14 s para cerca de 3,7 s. Medido com `tempos` (pendência 16): a conversão leva 3,7 s, dos quais cerca de
  2,7 s são a **subtração dos vazios** (CSG) das malhas. Com `aplicar_vazios = false` a conversão cai para 1,0 s, e o 1,0 s que
  sobra é a malha de 1.685 elementos (0,14 s no PR 2, sem malha). O índice de vazios (`void_index_from_content`) leva cerca de 10 ms
  e não é o gargalo. O cancelamento funciona: com prazos de 50, 300, 1.000 e 2.000 ms a conversão volta no prazo, e a vaga fica
  livre de 21 a 143 ms depois (o elemento em curso termina).

## Números do corpus

Corpus pequeno (`crates/leitor_ifc/tests/dados/publico/`, 14 arquivos, todos convertem; invariante fechado em todos, e todos aplicam
e validam). Ifc4-referencia-wall-with-opening-and-window.ifc dá 1 parede com 1 janela. Os três `building-architecture` (IFC2X3, IFC4,
IFC4X3) dão o mesmo resultado: 1 nível, 2 cômodos nativos, 4 paredes em referência (malha BRep ou triangulada, e uma com vários itens).

Corpus grande (`/mnt/project-files/leitor-ifc/corpus-publico/`, `#[ignore]`, `LEITOR_IFC_CORPUS`). Medido com o código desta correção,
com `aceitar_pontas_em_angulo` ligada (padrão). Os três arquivos aplicam e validam; o invariante fecha.

| Arquivo | Paredes lidas | Nativas | Referência | Aberturas | Cômodos | Tempo (release) | Piso de regressão |
|---|---|---|---|---|---|---|---|
| Duplex_A.ifc | 57 | 36 (63,2%) | 21 | 16 | 17 | 0,025 s | 60% |
| Clinic_Architectural.ifc | 1080 | 925 (85,6%) | 155 | 282 | 260 | 0,18 s | 80% (meta do plano) |
| Esplanades_AR.ifc | 846 | 553 (65,4%) | 293 | 8 | 0 | 0,14 s | 62% |

Os pisos de regressão não mudaram nesta correção: as contagens de paredes são as mesmas da rodada anterior. O tempo caiu porque a
conversão deixou de montar o índice da ifc-lite e o cachê de entidades (D3).

Sem `aceitar_pontas_em_angulo` (medido com a opção desligada): Duplex 36 de 57 (sem mudança); Clinic 921 de 1080 (4 paredes a menos);
Esplanades **154** de 846 (18,2%). Ou seja, a opção de trapézio e paralelogramo responde por quase todo o ganho do Esplanades
(399 paredes).

Motivos das paredes em referência por arquivo:

- **Duplex_A** (21 paredes): `BaseForaDoPisoDoNivel` 12, `ItemBooleano` 4, `PerfilNaoRetangular` 4, `IFCFACEBASEDSURFACEMODEL` 1.
  As 12 de base estão todas a 2612 mm acima do piso do nível (Furring e Partition acima do forro, em Level 1 e Level 2). Cômodos:
  **17 nativos**, dos quais 16 com `IR019`: base a 13 mm (8 cômodos) ou a 19 mm (8) do piso do nível, dentro da regra de 300 mm;
  o 17º está no piso. Pé-direito contado do piso do nível (ex.: base +19 mm e altura 2600 dá 2619 mm).
- **Clinic_Architectural** (155): `BaseForaDoPisoDoNivel` 68, `ItemBooleano` 26, `PerfilNaoRetangular` 21,
  `IFCFACEBASEDSURFACEMODEL` 15, `VaoNaoNativoNaParede` 23, `IFCCOMPOSITECURVE` 2. A parede com vão que não virou nativo é a
  consequência de I1 (IR018); os 23 vãos correspondentes estão em `VaoNaoAtravessa` (20) e nos demais motivos de vão. As 68 de
  base: 61 estão de fato fora do piso (divisórias de sanitário, platibandas, paredes acima do forro); 7 são desníveis pequenos (28,4
  e 120 mm). A regra de paredes não muda por isso (ver pendência 7). Além disso, 4 `IfcSpace` de cobertura e de casa de máquinas vão
  para referência pela mesma regra de base.
- **Esplanades_AR** (293): `VaoNaoNativoNaParede` 182, `ItemMapeado` 68, `ItemBooleano` 19, `BaseForaDoPisoDoNivel` 12,
  `ExtrusaoInclinada` 12. Além das paredes, 285 cômodos em `IFCFACETEDBREP` (malha, PR 3). Os 399 trapézios e paralelogramos
  nativos (`PerfilNaoRetangular` antes) estão todos com lado `Centro` (antes, 392 saíam com lado Direito ou Esquerdo, e as pontas
  não se juntavam no canto). Os vãos continuam em referência: a causa principal medida antes desta rodada foi `VariosItensNoCorpo`
  (440 vãos).
- **Esplanades e IR005** (45 avisos, com e sem a opção de trapézio): antes desta correção eram 562 com a opção, e 507 desses eram
  artefato do próprio trapézio (o `Axis` de canto a canto da face era comparado com o eixo do meio). Agora o trapézio é conferido
  pela reta, e os 45 que sobram são paredes nativas com o `Axis` de fato fora do corpo (pendência 10). Ex. medido antes desta
  correção: `ARVUND-02` (GlobalId `3Zr7ZRXnl4r2SdGg8pLmP7`), `Axis` de x = 0 a 3714,68 mm e corpo de x = 200 a 3714,68 mm.
  Clinic_Architectural: 18 avisos, com e sem a opção. Duplex_A: nenhum.
- **Pisos e forros** (Duplex_A, Clinic_Architectural, Esplanades_AR): zero nativos nos três. Duplex tem 13 `IfcCovering` e Clinic
  tem 250, com motivo `SemComodoNativo`. Os dois arquivos não têm nenhum `IfcRelCoversSpaces`. Os revestimentos aparecem ligados
  ao pavimento por `IfcRelContainedInSpatialStructure` (conferido em um revestimento do Duplex_A). Sem a relação com o cômodo, a
  conversão não tem a qual cômodo ligar o piso ou o forro.

**Metas (teste `corpus_grande_mede_e_confere_a_meta`):**

- **Clinic_Architectural: 85,6%, meta de 80% atingida.**
- **Duplex_A: 63,2%, piso de regressão de 60% (folga de 3 pontos sobre o medido).** A meta de 80% do plano **não** é atingida: as
  21 paredes em referência são de base fora do piso (12), itens booleanos (4), perfil não retangular (4) e malha (1). Nenhuma é
  erro de leitura provado; a base fora do piso depende de confirmar o arquivo (pendência 7).
- **Esplanades_AR: 65,4%, piso de regressão de 62% (folga de 3 pontos).** A meta de 80% **não** é atingida: 182 paredes vão para
  referência pelos vãos, 68 por mapeamento, 19 por booleano, 12 por base fora do piso e 12 por extrusão inclinada.

## Pendências

1. **Origem georreferenciada (Esplanades_AR):** resolvida pelo deslocamento antes do limite (B2). As paredes entram como nativas.
2. **Malhas:** resolvida no PR 3 (ver "Referências (PR 3)").
3. **Id do vão sem folha:** resolvida no PR 3 (o exportador dá ao vazio o GlobalId da abertura).
4. **Sentido de abertura:** resolvida em 25/12/2026. O IFC põe a dobradiça no X negativo da porta em `SINGLE_SWING_LEFT` e no
   positivo em `SINGLE_SWING_RIGHT`; a leitura acha a ponta da parede e grava o lado visto da referência, como o `modelo` pede
   (`tests/dobradica_da_porta.rs`). Trazer de novo um arquivo não corrige a porta que já está no projeto: o sentido dela é mantido.
5. **Material de piso e forro:** a conversão não cria `Material` (fica `None`).
6. **Perfis não retangulares:** trapézio e paralelogramo de pontas em ângulo são nativos pela opção `aceitar_pontas_em_angulo`, e a
   ponta em degrau, só para o arquivo do Revit (ver "Opções do Revit"). Os demais (L, perfis compostos, mapeados) continuam em referência.
7. **Base fora do piso (`BaseForaDoPisoDoNivel`):** a regra é de 1 mm para a parede e de 300 mm para o cômodo (IR019 acima de 1 mm).
   No Duplex, as 12 paredes de base 2612 mm estão no forro (fora do piso). Confirmar com o arquivo (e com o produto) se esses
   elementos são do pavimento de cima que não tem nível próprio, ou se a cota do nível está errada. Uma tolerância de ~30 mm para
   paredes pegaria só a de 28,4 mm do Clinic; a decisão é de produto.
8. **Divergência de elevação (`IR002`):** agora medida a partir do zero do edifício (I7). Confirmar a regra com um arquivo que tenha
   o `IfcBuilding` em cota diferente de zero.
9. **Revestimentos sem `IfcRelCoversSpaces`** (Duplex_A: 13; Clinic_Architectural: 250): hoje ficam `SemComodoNativo`. Para
   ligá-los, seria preciso achar o cômodo que contém o revestimento pela geometria, o que é decisão de produto.
10. **Esplanades e `IR005`:** 45 avisos de eixo, em paredes nativas (com e sem a opção de trapézio). Parede a parede, só uma foi
    conferida. Decidir se o aviso deve ser agregado por arquivo, e se o `Axis` do arquivo deve ser tratado como dado.
11. **Vãos do Esplanades:** 182 paredes com vão que não virou nativo (IR018). A causa principal é `VariosItensNoCorpo` nos vãos.
    Ler vãos com mais de um item no corpo é do PR 3 ou de uma etapa própria.
12. **Menores da revisão não atendidos nesta correção:** M3 (a `Leitura` não guarda as `Opcoes`; o escaneio usa `Opcoes::default`),
    M4 (parede com o X do placement na espessura troca comprimento e espessura: mesmo volume, eixo trocado; resolvido só para o
    arquivo do Revit, ver "Opções do Revit"), M8, M9, M10 (revestimento sem representação `Body`) e M11 (teste de 30° só gira o pavimento). Os detalhes estão na
    revisão (`/mnt/project-files/leitor-ifc/revisao-pr2.md`).
13. **Aplicar não roda protegido:** `aplicar` não passa por `executar_protegido`, então não tem tempo máximo nem vaga própria.
14. **Pendências de conversão (I8 da revisão):** material de piso e forro `None`,
    `IfcMaterialLayerSetUsage` não confere eixo no IFC comum (só `Axis`), e Ids determinísticos por registro (ver "Regra de Ids").
15. **Zero vertical sem `IfcBuilding` nem `IfcSite` (D6):** o zero é a cota do pavimento declarado menos o `Elevation` dele. O
    briefing da segunda revisão falava em "zero = 0"; a regra escolhida mantém o teste `zero_vertical_e_o_pavimento_do_edificio`
    (pavimento a 3000 com `Elevation` 0 dá zero 3000) e corrige o subsolo (`Elevation` -3000 dá zero 0). Confirmar com um arquivo
    real sem edifício.
16. **Tempo do Esplanades (PR 3, diagnóstico corrigido na revisão):** a ifc-lite monta o índice de vazios em cerca de 10 ms
    (`void_index_from_content`) e não é o gargalo. Os cerca de 2,7 s a mais são a subtração dos vazios (CSG) das 1.685 malhas: com
    `aplicar_vazios = false` a conversão cai para 1,0 s. O cancelamento funciona: com prazos de 50 a 2.000 ms a conversão volta no
    prazo, e a vaga fica livre de 21 a 143 ms depois (o elemento em curso termina). Um único elemento com subtração muito cara
    só para depois de terminar: no corpus, isso leva até 143 ms. Um elemento sozinho que demorasse muito mais ficaria assim.
17. **Vão sem folha e malha própria (PR 3):** a ida e volta devolve o mesmo Id do vão sem folha (o exportador grava o GlobalId da
    abertura no vazio, e o teste afirma o Id, sem achar pela posição). O `IfcOpeningElement` continua sem malha própria, porque o
    furo é da malha da parede; sem o furo (mais de 256 aberturas, ou `aplicar_vazios = false`) ele sai ignorado com `IR020` e a causa
    certa. Confirmar com o usuário se basta ou se o vão precisa de malha separada.
18. **Ignorados sem `IR020` em Clinic_Architectural (PR 3): resolvido.** Eram 10 `IfcDoor` com `IR013` "porta ou janela sem vão".
    Agora vão para referência com a própria malha (`PortaOuJanelaSemVao`).
19. **Ordem da gravação (etapa 2):** `Documento::adicionar_recurso` precisa ser chamado antes da gravação, e o recurso precisa
    estar citado pelo `ObjetoMalha` da mesma transação (o documento só entrega recursos que o projeto cita). Conferir ao ligar o app.
20. **Próximos passos da etapa 2:** a tela de referências, a reimportação por GlobalId e o crédito da ifc-lite (licença MPL).
21. **Registrador chamado para todo .glb distinto (PR 3):** o briefing pedia para não chamar o registrador quando o projeto já tem
    o recurso. Isso pede o hash antes de registrar (SHA-256 do pacote `arquivo`), e a conversão não tem essa dependência. Hoje o
    registrador é chamado uma vez por .glb distinto e o recurso é reaproveitado pelo hash. Decidir se o `leitor_ifc` ganha `sha2`
    (já está no workspace) ou se o registrador recebe a busca por hash.

## Decisões técnicas

- **Proteção compartilhada.** `executar_protegido` (em `lib.rs`) é a máquina da leitura: thread própria, `catch_unwind`, tempo
  máximo e a vaga global. A conversão usa a mesma função, então leitura e conversão dividem a vaga.
- **Vaga global nos testes.** A vaga é do processo. Testes que dependem dela (`ocupado.rs`, `tempo_esgotado.rs`) ficam em binário
  próprio, com um único teste, como manda a convenção do crate.
- **Ids determinísticos sem `v4` novo.** O `uuid` do workspace só tem a feature `v4`. Em vez de mudar a dependência, o Id de
  objeto sem GlobalId usa um hash FNV-1a (duas passadas) da chave `tipo#registro`. Não é criptográfico; só precisa ser estável.
- **Convenção de lado** (eixo da parede): a faixa da parede fica ao longo da normal à esquerda do eixo. Esquerdo = (−e, 0),
  Direito = (0, e), Centro = (−e/2, e/2). O sinal vem do placement (Y local = Z × X).
- **Vão extrudado na espessura** (padrão do Revit): o perfil fica no plano da parede e a extrusão segue a normal. A planta é o
  retângulo (s, z) do perfil; a espessura é o trecho em n. O vão vertical continua pelo caminho antigo.
- **Trapézio e paralelogramo** (`aceitar_pontas_em_angulo`, padrão `true`): o perfil de 4 vértices com duas faces horizontais
  opostas vira parede nativa. Espessura = distância entre as faces; eixo = segmento entre os pontos médios das pontas, sempre na
  linha do meio (lado `Centro`). Limites de forma: 60° nas pontas, faces mais longas que a espessura e sobrepostas em X (ver
  "Critérios de nativo"). A opção desligada volta ao comportamento anterior (medida no corpus acima). Testes em `forma.rs` e em
  `regressoes_geometria.rs`.
- **Recesso não é vão** (`VaoNaoAtravessa`): o vão só é nativo se atravessar a espessura inteira; a parede hospedeira então
  também vai para referência (IR018), para não ficar nativa sem furo.
- **Tetos de medida:** espessura de 10 m e altura de 100 m para parede (`MedidaAcimaDoTeto`). Além disso vale o limite de 1e9 mm do
  modelo. Os valores são arbitrários, mas largos o bastante para qualquer parede real.
- **Zero vertical e altitude** (decisão I7): as elevações são medidas a partir do zero do edifício; a altitude do site vai para o
  relatório. Sem edifício nem site, o zero é o do pavimento declarado (ver "Regra de deslocamento").
- **Vão citado por duas paredes** (D7): vai para referência com as duas paredes, em vez de ficar nativo numa e contado na outra.
- **Propriedades por referência** (B3): os conjuntos ficam indexados por Id e cada objeto guarda só os Ids dos conjuntos que o citam.
  Só `Status` (conjuntos `Pset_*Common`) e `Axiordos.*` são lidos, sob demanda. Limites: 256 propriedades por conjunto e 2 milhões
  no arquivo (IR017). O limite do arquivo conta **todas** as propriedades decodificadas, e não só as que interessam (D9): ele limita
  o trabalho de decodificação. A consequência, num arquivo grande e legítimo, é que o `Status` de quem vem depois se perde, com um
  IR017 só. Os três arquivos do corpus ficam entre 6,6 mil e 32 mil propriedades, longe do limite. Medido com o arquivo hostil de 2000 objetos x 2000 propriedades: pico de 1,9 MB (teste
  `propriedades_memoria.rs`, limite de 50 MB). A versão anterior copiava o conjunto para cada objeto.
- **Sentido de abertura não lido** (desvio do briefing, que pedia o sentido): nunca chutar. Aviso `IR006`.
- **Material de piso e forro `None`, e `MaterialLayerSetUsage` não usado** para confirmar eixo de parede no IFC comum: só `Axis`
  (`IR005`). Com as opções do Revit, é ele que diz o eixo.
  Desvio do briefing, registrado.
- **Escaneio com `Opcoes::default()`**: a conversão usa os limites padrão do escaneio do texto (M3 da revisão).
- **Pé-direito**: `Axiordos.PeDireito` tem prioridade sobre a distância entre níveis (no exemplo, a distância daria 2800 em vez de
  2700). Pé-direito de Pset inválido (não finito, não positivo ou acima de 1e9 mm) faz o pavimento ser ignorado, com `IR016`.
- **Pé sobre polegada** (M1): o fator de unidade é encadeado (`IfcConversionBasedUnit` sobre outra unidade). Pé = 12 polegadas =
  304,8 mm (teste `pe_definido_sobre_polegada`).
- **Limite de tempo por elemento**: `conferir_tempo` roda em cada laço (níveis, relações, paredes, aberturas, cômodos, revestimentos)
  e a cada 4096 registros na indexação. A busca quadrática de pavimentos com a mesma elevação foi removida (I5).
- **Decodificação sem cachê** (D3): `Contexto::decodificar` lê o registro pelo índice da conversão (`decode_at_uncached`). Não usa
  `decode_by_id`, porque esse monta o índice do arquivo inteiro na primeira chamada (uma varredura que não conferia o tempo) e guarda
  em cachê toda entidade decodificada. O cachê de placements próprio continua.

## Como rodar

```
cargo test -p leitor_ifc --no-fail-fast
cargo test -p leitor_ifc --test fuzz fuzz_conversao_2000

LEITOR_IFC_CORPUS=/mnt/project-files/leitor-ifc/corpus-publico/ \
  cargo test -p leitor_ifc --test conversao_corpus -- --ignored --nocapture
```

O teste do corpus grande imprime a tabela (uma linha por arquivo) e falha se algum arquivo não aplicar e validar, se o invariante
não fechar, ou se as paredes nativas ficarem abaixo do piso do arquivo. O teste `corpus_grande_sem_pontas_em_angulo_mede_a_opcao`
imprime as paredes nativas com a opção de trapézio desligada. Os IFC do corpus grande ficam fora do repositório.

## Reimportação (etapa 2, PR 4)

Quando o arquivo já foi importado e a pessoa importa a versão nova, a comparação é pelo Id, que é o UUID do GlobalId (ver "Regra de Ids"). Código: `crates/leitor_ifc/src/conversao/reimportacao.rs`.

- **Prévia**: `Conversao::comparar(&projeto)` devolve, por tipo, quantos objetos **entram** (o Id não existe no projeto) e quantos **mudam**; quantos ficam **iguais**; os **conflitos** (o arquivo traz como malha o que o projeto tem como nativo, ver `IR028`); e, dos que mudam, quantos **vieram de IFC** (`vieram_de_ifc`: o arquivo do Revit os traz e eles não têm "Veio do Revit"; a porta e a tomada da pessoa não contam). Conflito não conta em `nada_a_aplicar`. **`recusa`** diz por que o projeto recusaria a importação inteira, com o texto do erro: por exemplo, a parede encurtou e a tomada da pessoa ficou para fora dela. Sem `recusa`, o modelo aceita, mas a sessão do programa ainda recusa o projeto aberto só para leitura e as malhas que passam do limite de tamanho. **`avisos`** são os que a aplicação vai dar (`IR025`, `IR026`, `IR027`, `IR028`, `IR038` e `IR039`), os mesmos de `ResumoAplicacao::avisos`, também com a recusa; a tela os mostra junto dos da conversão. Não muda o projeto: é a própria aplicação, ensaiada numa cópia que se joga fora, validação incluída, então não há duas contas que possam divergir. O tempo é o de copiar o projeto mais o de aplicar: num escritório com 11.906 malhas, 94 ms sem desenho, 138 com um desenho 2D de 100 mil entidades, 334 com 500 mil e 525 com 1 milhão (release, máquina de 4 núcleos ocupada; desenho gerado, com linhas, polilinhas e textos). `ResumoAplicacao::comparacao` traz a mesma conta depois de aplicar.
- **Malha que agora vem nativa** (todo IFC): o nativo entra no lugar da malha, com o mesmo Id e o aviso `IR025`, e a prévia conta uma mudança do tipo do nativo. Ele herda as etiquetas da malha e o que mais a pessoa deu a ela: o cômodo e a parede, o ambiente; o pilar, a viga e a laje, o nome e o ambiente. O nome do cômodo vem do arquivo, e o `IR025` avisa quando o que a pessoa deu à malha se perde. O ambiente "Importado do IFC" não é da pessoa, e no cômodo e na parede não passa. O .glb sai se ninguém mais o cita, como o da malha que mudou de forma.
- **Nativo que agora vem em malha**: fica o nativo, com o `IR028`. Se ele e o arquivo são do Revit, ganha a etiqueta **"A CONFERIR: o Revit agora traz só a forma"** (`MotivoAConferir::SoAForma`), que sai sozinha se o Revit voltar a trazê-lo nativo. **Trazer o mesmo arquivo de novo repõe a marca** que a pessoa tirou: o projeto não guarda que isso já foi conferido.
- **Parede que mudou**: se a parede do arquivo do Revit ocupa outro lugar (os quatro cantos), ou tem outra altura ou outro nível, por mais de 0,1 mm, as marcas de suspeita que a conversão dá a ela voltam, mesmo que a pessoa as tenha tirado. O que é da pessoa (ambiente, fase, etiquetas) não conta, nem a troca da linha de referência com o corpo no mesmo lugar. A comparação é entre o arquivo e o projeto, porque a medida do arquivo anterior não fica guardada: a parede que a pessoa esticou volta à medida do arquivo e é marcada.
- **Parede invertida** (início e fim trocados no arquivo novo, todo IFC): a parede fica no sentido do projeto, e as aberturas dela são escritas nele; o que só inverteu não conta como mudança. A porta e a tomada da pessoa guardam a `posicao`, que conta do início da parede, e o início é a mesma ponta de antes. Se a parede cresceu ou encurtou por essa ponta, elas andam com ela, como na parede que não inverteu. Se a linha de referência passou para a outra face, o sentido que a pessoa deu à porta e o lado da tomada (e de todo ponto apoiado na parede) são convertidos, também os da porta que o arquivo não tem. Código: `parede_de_novo.rs`.
  - **Prédio girado meia volta**: as paredes também vêm no sentido contrário, mas mudaram de lugar. Só é invertida a parede em que ao menos uma ponta, já virada, ficou a até 1 m da do projeto (`PONTA_QUE_FICOU_MM`): a outra pode ir mais longe, porque a parede cresce por uma ponta. No giro as duas andam o mesmo tanto, o dobro da distância do meio da parede ao centro do giro, e a parede fica no sentido do arquivo, com as portas e as tomadas girando junto. A regra erra para os dois lados. No giro, passa por invertida a parede que tem o meio a até 500 mm do centro dele. E a parede invertida que andou mais de 1 m nas duas pontas passa por girada: fica no sentido do arquivo, e a porta e a tomada da pessoa, e o sentido que ela deu às portas, passam a contar da outra ponta e da outra face, e a pintura das faces também troca de lado.
- **Pé-direito no arquivo do Revit** (`pe_direito_na_faixa`): o valor presumido nunca passa por cima do que está no projeto, e a etiqueta que a pessoa tirou não volta. O pavimento, vindo de IFC ou do Revit, segue o arquivo se ninguém o corrigiu, isto é, se o pé-direito dele no projeto é o que a conversão dá: a distância até o próximo ou, no último que veio de IFC, os 2.800 mm. Senão fica o do projeto, com o `IR026` se o do arquivo é outro e não é presumido. O último é o do projeto: no que tem outro acima, os 2.800 mm são os que a pessoa digitou, e ficam sem etiqueta mesmo que no arquivo novo o de cima falte ou venha com outro GlobalId. O pavimento que segue o arquivo e muda de valor também sai no `IR026`, com o antes e o depois. IFC comum sobre IFC comum continua seguindo o arquivo sempre. Se o arquivo novo traz um valor que serve, ele resolve a etiqueta pendente. No projeto importado sem a opção, a distância que não serve vira 2.800 mm a definir, e os 2.800 mm do último pavimento ganham a etiqueta.
- **Forro que não cabe** (todo IFC): o pé-direito do pavimento pode ficar menor que um forro do cômodo, do arquivo ou da pessoa, ou que um ponto dela no teto ou no piso, e o modelo recusaria a importação inteira. O cômodo ganha pé-direito próprio, o menor que sirva entre o do arquivo e o de antes, com o `IR026`. Vale também para o cômodo que o arquivo não traz. Se depois o pavimento voltar a subir, o cômodo do arquivo volta a segui-lo, e o que o arquivo não traz continua com o próprio. O forro que o projeto já tem (o mesmo Id) conta com a altura e a espessura do projeto, no cômodo que o arquivo lhe dá. Na exceção, em que o topo passa do pé-direito que o cômodo tem no projeto e do que tem no arquivo (o que não existir não conta), conta o do arquivo, com `IR039`. Código: `altura_do_comodo.rs`.
- **Campos do projeto que não voltam do arquivo**: etiquetas (de todos os tipos); código e ordem do ambiente e ordem do nível; **nome e pé-direito do ambiente** (a pessoa pode renomear ou editar o pé-direito; se o arquivo traz outro valor, sai o aviso `IR026` e vale o do projeto); **nome de pilar, viga e laje** (o do cômodo vem do arquivo); ambiente do cômodo, da parede, do pilar, da viga, da laje e da malha (a pessoa pode reagrupar); **medidas travadas do cômodo** (`Comodo::medidas_travadas`, as medidas conferidas na obra, desde o formato 25: o arquivo não as traz, então ficam as do projeto, mesmo se o contorno do arquivo mudou, e a reimportação com as mesmas medidas conta como **mantida**, não como mudança); material de piso e forro; acabamento e espessura de piso e forro, e a altura do forro (os dois lados do acabamento são comparados aparados). Acabamento: vazio no projeto entra o do arquivo, calado; igual ao texto de reserva do arquivo (o nome do elemento, ou "Piso"/"Forro" sem nome) entra o do arquivo, com `IR039` se o arquivo diz outro texto e calado se é o mesmo; senão fica o do projeto, e sai `IR038` sempre que o arquivo diz outro texto, também quando é só o nome. Espessura do piso: fica a do projeto; arquivo com 0 não avisa; senão `IR038`. Altura e espessura do forro: ficam as do projeto, com `IR038` para cada uma que o arquivo diz outra; exceção: se o forro que o projeto já tem não cabe no cômodo em que o arquivo o pôs (ver "Forro que não cabe"), ficam a altura e a espessura do arquivo, com `IR039`; material das faces da parede (o que a pessoa pintou); dicas, partes ocultas e mm por unidade da malha. Os demais campos vêm do arquivo. Um objeto que só difere nesses campos conta como **igual**.
- **Marcas do Revit** (`OpcoesDoRevit::marcar`): são etiquetas, então valem as do projeto. A marca "A CONFERIR" que a pessoa tirou não volta, a não ser na parede que mudou; nos outros tipos, a suspeita nova sai só no aviso `IR033`, sem marca. O objeto sem "Veio do Revit" (trazido de um IFC, ou antes de a marca existir) que o `.rvt` **muda** passa a ser do Revit: ganha a origem e as suspeitas, em todos os tipos, e na vez seguinte já não conta em `vieram_de_ifc`. O que o `.rvt` não muda fica como está, sem marca. O nativo que entra no lugar de uma malha herda as etiquetas dela, menos "forma em caixa" se ele não é uma caixa, e ganha "Veio do Revit" e as suspeitas da conversão.
- **Parede sem nível em projeto antigo**: a parede gravada sem nível vale o nível efetivo, o do ambiente dela ou, sem ele, o mais baixo do arquivo (`nivel_da_parede(p).or(mais_baixo)`), na prévia e na aplicação. Se o arquivo a põe nesse nível, não conta como mudança.
- **Malha de referência**: muda se o nome, a posição ou o conteúdo do .glb mudam (SHA-256 do conteúdo contra o hash do recurso do projeto).
- **Aplicação**: `Conversao::aplicar_reimportacao(tx, registrar)`, numa transação só (um desfazer). Igual: não é tocado. Mudou: trocado no lugar (`substituir`). Entrou: inserido com o mesmo Id. Não há IR012 nem Id novo nesse caminho.
- **Ambiente**: o Id do ambiente do cômodo sai do Id do cômodo, e o do grupo "Importado do IFC" do Id do nível (ambos do GlobalId, não do número express). Nome, código, ordem, etiquetas e pé-direito do ambiente são do projeto depois da importação. O nível do ambiente segue o arquivo (se o arquivo muda o pavimento, o ambiente vai com ele), mas o pé-direito do ambiente não acompanha o pavimento: se o arquivo traz outro valor, sai o aviso `IR026` e vale o do projeto (`preservar_ambiente`). O pé-direito do nível é outro campo, vindo do arquivo (no arquivo do Revit, ver acima).
- **Fase de parede, abertura, piso e forro**: a conversão guarda quando a fase não veio do arquivo (`Axiordos.Fase` nem `Pset_*Common.Status`). Na primeira importação entra como `Existente`; na reimportação, quando ausente no arquivo, preserva a fase marcada no projeto (e sobrescreve quando o arquivo traz `Status` ou `Axiordos.Fase`).
- **Não há "saiu"**: o que está no projeto e não está no arquivo novo fica como está. Mostrar o que saiu exige guardar de qual arquivo IFC cada objeto veio, o que muda o formato `.axarq`. Decisão pendente com o Felipe (card da etapa 2).
- **Escolha de níveis**: `Conversao::so_niveis(&[Id<Nivel>])` mantém os níveis escolhidos; um ambiente sem nível fica; cômodo, parede, abertura, piso, forro e malha seguem o que os contém. Os avisos e o relatório continuam os do arquivo inteiro.
- **App**: a tela de IFC (`crates/app/src/ifc_ui.rs`, `crates/app/ui/ifc.slint`) lê o arquivo numa thread, mostra o resumo, a comparação, os avisos e os níveis, e aplica com `Sessao::aplicar_ifc` (em `crates/editor/src/sessao/ifc.rs`). A comparação também roda em thread, sobre uma cópia do projeto. A tela mostra os avisos da comparação junto dos da conversão, primeiro os dela; com mais de 6, um por código, com "e mais N como este", e as linhas que sobram vão para os outros nomes. `recusa` desliga Importar e diz qual objeto impede e onde ele está, ou que não deu para saber. Se o projeto muda com a tela aberta, o clique em Importar refaz a prévia e diz isso. Importar e Abrir aceitam `.ifc` e `.ifczip`; com a chave `rvt`, a mesma tela recebe o `.rvt` (`docs/leitor-rvt-processo.md`).
- **Crédito**: a tela Sobre cita a ifc-lite (LTplus AG), licença MPL-2.0, e o endereço do código-fonte (ver `docs/leitor-ifc-licencas.md`).
