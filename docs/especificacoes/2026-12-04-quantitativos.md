# Quantitativos de arquitetura (Modo Arquitetura, etapa 3)

Quadros de áreas, acabamentos, paredes, esquadrias e reforma, **calculados do modelo a cada exportação**, nunca
digitados nem gravados no projeto. Saem em CSV e numa planilha `.xlsx` com uma aba por quadro, conforme um **perfil
de quantitativos** (JSON versionado), no mesmo espírito do perfil de fabricação: nada é fixo para um escritório; os
perfis de fábrica são pontos de partida que a empresa duplica e ajusta.

Pacote novo `crates/quantitativos` (depende só de `modelo`, `serde`, `serde_json`, `sha2` e `zip`, todos já no
espaço de trabalho). **Não muda o modelo nem o formato `.axarq`** (só lê o projeto; o `resumo.txt` registra a versão do
formato em uso, hoje a 3, do CAD 2D).

Plano aprovado: "Axiordos Arq para arquitetos: plano" (Modo Arquitetura, etapa 3). Objetos usados:
[objetos de construção](2026-12-04-objetos-de-construcao.md).

## Princípios

1. Toda quantidade sai de `Projeto` (contornos, paredes, aberturas, pisos, forros). Nenhum número é guardado.
2. Mesma entrada, mesmos bytes: ordenação total e determinística (nunca pela ordem de um `HashMap`), sem data/hora
   dentro dos arquivos (a data só entra no nome da pasta, vinda de quem chama), zip com data fixa.
3. Cálculo em `f64` e milímetros; arredondamento **só na saída**, com as casas do perfil. **Totais e subtotais somam
   os valores já arredondados das linhas** (aritmética inteira em unidades de 10^-casas), para que a soma que o leitor
   confere na planilha bata com o total escrito.
4. Avisos (`QT0xx`) nunca bloqueiam: a planilha sai sempre, e os avisos vão no `resumo.txt` e na aba Avisos.

## Unidades de saída

| Grandeza | Unidade | Casas padrão |
| --- | --- | --- |
| Área | m² | 2 |
| Comprimento, altura, perímetro, medidas de esquadria | m | 2 |
| Volume | m³ | 3 |
| Espessura de piso e forro | mm | 0 |
| Quantidade | un | 0 |

Arredondamento: metade para longe do zero, no valor em unidades de 10^-casas (`(v * 10^c).round()` como `i64`), **inclusive
nas metades decimais exatas**: 1,005 m² (1005 x 1000 mm) sai 1,01, como o `ARRED` do Excel, e 0,6075 m³ sai 0,608. Em
`f64` essas metades caem um ulp abaixo, então o valor escalado leva uma folga relativa de 1e-11 antes do `round` (1e-11
de 100 m² é 0,001 mm²). Valor não numérico vira 0, valor enorme satura, e as funções públicas limitam `casas` a 15.

## Associação de abertura a cômodo (geométrica)

Parede e abertura não apontam para cômodo; a ligação é geométrica, recalculada a cada exportação.

Para a parede `W` (eixo `a = inicio`, `b = fim`, comprimento `L`, direção unitária `u`, normal à esquerda
`n = (-u.y, u.x)`) as faces ficam nas distâncias assinadas (ao longo de `n`):

| `lado_referencia` | faces |
| --- | --- |
| `centro` | `+e/2` e `-e/2` |
| `esquerdo` (o eixo é a face esquerda, cresce para a direita) | `0` e `-e` |
| `direito` (o eixo é a face direita, cresce para a esquerda) | `+e` e `0` |

A abertura `A` ocupa no eixo o trecho `[s0, s1] = [posicao, min(posicao + largura, L)]`. Uma aresta `p_i -> p_{i+1}`
do contorno de um cômodo **recebe** a abertura quando:

- é paralela ao eixo: `|u x e_unit| <= 1e-3` (seno do ângulo);
- a distância assinada da reta da aresta ao eixo, ao longo de `n`, está em `[min(faces) - tol, max(faces) + tol]`,
  com `tol = perfil.regras.tolerancia_associacao_mm` (padrão 20 mm). Assim vale tanto contorno desenhado na face
  da parede quanto no eixo;
- a projeção de `[s0, s1]` sobre a aresta se sobrepõe a ela em mais de `tol_poligono` (0,001 mm).

A largura recebida pelo cômodo é a soma das sobreposições em todas as arestas que recebem, limitada a `s1 - s0`.
**Só do mesmo nível:** o nível da parede é o do seu ambiente (`ambiente(parede).nivel`). Se for `Some(n)`, só
cômodos com `nivel == n` podem receber a abertura; se for `None` (nível implícito), qualquer cômodo, pela
geometria apenas. Assim duas plantas iguais empilhadas, com um ambiente ligado a cada nível, não se descontam
entre si nem dão QT005. Quem deixa o ambiente sem nível e empilha plantas iguais continua sujeito ao QT005.

Uma porta entre dois cômodos é descontada dos dois (os dois lados são pintados). Arestas e paredes de comprimento
zero são ignoradas.

### Trecho do contorno coberto por parede

Para cada aresta do contorno, o trecho coberto é a **união das projeções sobre a aresta** das paredes que a
recebem, cada uma limitada ao seu comprimento `[0, L]`, **estendido nas pontas que tocam outra parede** (e depois
limitado à aresta). Isso cobre o contorno desenhado no eixo com uma parede terminando na face da outra, sem QT007 falso
e sem perder parede e rodapé no canto. A regra, exata:

- uma ponta toca outra parede do mesmo conjunto (as que entram no cálculo: estado final, mesmo nível, comprimento e
  altura positivos) quando o ponto da ponta está na faixa das faces da outra ± tolerância (medida ao longo da normal
  dela) e dentro do comprimento dela ± tolerância (ao longo do eixo dela);
- a ponta que toca se estende, ao longo do próprio eixo e para fora, pela **metade da maior espessura** entre as duas
  paredes (se tocar várias, a maior espessura entre todas e a própria);
- ponta solta não se estende: uma divisa aberta ao lado do fim de uma parede continua inteira e dá QT007;
- paredes sobrepostas na mesma linha também se tocam: a ponta de uma que cai dentro da outra se estende pela mesma
  regra, e a união dos trechos (maior altura onde se sobrepõem) segue valendo.

O pré-filtro por caixa alarga a caixa de cada parede, nas duas pontas, pela metade da maior espessura do conjunto, para
não descartar aresta que a extensão faria cobrir; o resultado com e sem o filtro é idêntico (teste de propriedade). 
Uma parede recebe a aresta pela mesma regra da associação de
abertura (mesma função no código): aresta paralela ao eixo, na faixa das faces ± tolerância (distância medida no
ponto médio da aresta), e do mesmo nível (regra do ambiente da parede). Só entram paredes do estado final (fase
diferente de `demolir`); por isso a abertura de uma parede `demolir` também fica fora do rodapé e dos vãos do estado
final, de comprimento e altura positivos (parede de comprimento ou altura zero, QT006, não cobre nada). O
comprimento de parede do cômodo é a soma dos trechos cobertos; o que sobra do perímetro é "contorno sem parede"
(QT007). A **área** de parede é a soma, por trecho coberto, de `min(altura da parede que cobre, altura de acabamento
do cômodo)`; onde duas paredes cobrem o mesmo trecho vale a maior altura (sem contar duas vezes). Uma mureta de
1,10 m numa sala de 2,70 m dá parede de 1,10 m de altura no trecho dela, e o rodapé continua contando o comprimento
do trecho da mureta.

## Altura de parede para acabamento

`perfil.regras.altura_parede_acabamento`:

- `ate_o_forro` (padrão): a menor `altura` entre os forros do cômodo que cobrem o cômodo inteiro
  (`contorno = None`) e não estão na fase `demolir`; sem esse forro, o pé-direito efetivo do cômodo.
- `ate_o_pe_direito`: sempre o pé-direito efetivo.

## Regra de desconto de vãos

Enum `DescontoVaos`, aplicado **a cada vão separadamente** (área do vão naquela face ou parede):

| Valor JSON | Efeito |
| --- | --- |
| `{"tipo": "todos"}` | desconta a área inteira do vão |
| `{"tipo": "nenhum"}` | não desconta |
| `{"tipo": "excedente", "limite_m2": 2.0}` | desconta só o que passa de `limite_m2` (vão de 3 m² desconta 1 m²) |
| `{"tipo": "acima_de", "limite_m2": 2.0}` | desconta o vão inteiro só se a área passa de `limite_m2` |

Existem três regras no perfil: `desconto_vaos_alvenaria` (m² de "Construção de alvenaria" e do quadro de paredes),
`desconto_vaos_demolicao` (m² de "Demolição de alvenaria"; padrão `todos` nos dois perfis de fábrica, porque o que
se demole é a área física; campo com padrão, então perfis antigos sem ele abrem com `todos`) e
`desconto_vaos_acabamento`. Critérios usados no Brasil
variam (SINAPI desconta os vãos de alvenaria; TCPO e cadernos como o do DER-ES descontam só o que exceder 2 m² em
pintura); por isso é perfil, não código. Limite finito e não negativo.

## Quadros

Ordem dos níveis: `(ordem, nome, id)`. Dos cômodos: `(nível, nome, id)`. Das paredes: `(ordem do ambiente, nome do
ambiente, id do ambiente, inicio.x, inicio.y, fim.x, fim.y, id)`. Texto comparado byte a byte (sem localidade). A fase "final" de
uma obra = `existente` + `construir`.

### 1. Áreas (`areas.csv`, aba "Áreas")

Uma linha por cômodo: nível, cômodo, ambiente (nome ou vazio), área (m²), perímetro (m), pé-direito efetivo (m).
Com `linhas_de_total`, uma linha "Subtotal <nível>" depois de cada nível e uma "Total" no fim (somam área e
perímetro).

### 2. Acabamentos por cômodo (`acabamentos.csv`, aba "Acabamentos")

Uma linha por cômodo, estado final (pisos e forros fora da fase `demolir`, aberturas fora da fase `demolir`):

- piso: acabamentos dos pisos, distintos, ordenados, unidos por `"; "`; área de piso (soma das áreas efetivas);
- **comprimento de parede do cômodo** = soma dos trechos do contorno cobertos por parede (ver abaixo); só o contorno
  com parede entra em parede e rodapé, a divisa aberta (sala e cozinha integradas, varanda com guarda-corpo) não;
- rodapé (m): comprimento de parede do cômodo menos a largura recebida das aberturas com
  `peitoril <= regras.peitoril_maximo_rodape_mm` (1 mm por padrão: portas e vãos até o chão), nunca negativo;
- altura de parede (m) conforme a regra acima; parede bruta (m²) = soma dos trechos cobertos × `min(altura da parede, altura)` (ver acima); vãos
  descontados (m²) pela `desconto_vaos_acabamento`, com a área de cada vão = largura recebida × parte vertical do vão
  dentro de `[0, altura]` (`max(0, min(peitoril + altura_vao, H) - max(peitoril, 0))`); parede líquida (m²);
- forro: acabamentos distintos, área de forro (soma), menor altura (m).

`linhas_de_total`: linha "Total" somando as áreas, o rodapé e as paredes por cômodo.

### 3. Resumo de acabamentos (`resumo-acabamentos.csv`, aba "Resumo de acabamentos")

Uma linha por `(tipo, acabamento, fase)`, tipo ∈ {Piso, Forro}, em todas as fases: área total (m²), quantidade de
cômodos, nomes dos cômodos (ordenados, unidos por `", "`). Ordem: tipo (Piso antes), acabamento, fase (`existente`,
`demolir`, `construir`). É o que se leva para compra (fase `construir`).

### 4. Paredes (`paredes.csv`, aba "Paredes")

Uma linha por parede: ambiente, rótulo `"Parede N"` (N a partir de 1 dentro do ambiente, na ordem acima), fase,
comprimento (m), altura (m), espessura (m), área bruta = comprimento × altura (m², uma face), vãos descontados
(m², `desconto_vaos_alvenaria`), área líquida (m²), volume (m³) = área com **todos** os vãos descontados × espessura
(volume físico, independe do critério de medição), número de aberturas.

Aberturas que contam como vão na própria parede: parede `existente` ou `demolir` → aberturas fora da fase
`construir` (os buracos que existem hoje); parede `construir` → aberturas fora da fase `demolir`. A área de cada vão
é cortada à parede: trecho `[s0, s1]` e altura dentro de `[0, altura da parede]`.

`linhas_de_total`: só "Subtotal <fase>" por fase, **sem "Total" geral**: somar paredes existentes, a demolir e a
construir numa linha só misturaria o que existe hoje com o que será feito e não corresponde a nenhuma medida
de obra. Quem quiser a soma de uma obra usa Existente + Construir.

### 5. Esquadrias (`esquadrias.csv`, aba "Esquadrias")

Código por tipo + medidas: prefixo do perfil (`P`, `J`, `V` por padrão) + número, dado na ordem
`(tipo, largura, altura, peitoril)` com medidas comparadas **arredondadas a `max(casas de comprimento do perfil, 2)`
casas em metros** (no mínimo o centímetro, em décimos de mm se o perfil pedir 3 ou 4 casas). As casas do perfil são só
de apresentação: com 0 ou 1 casa, portas de 0,72 e 0,82 m continuam sendo códigos diferentes, mesmo que se escrevam
iguais. As medidas e a **área unitária vêm da medida real** do código (a menor largura, altura e peitoril entre as
aberturas do código, para não depender da ordem dos ids), e só a escrita é arredondada com as casas do perfil. Quando
dois códigos se escrevem iguais com as casas do perfil (só com 0 ou 1 casa), dá-se o aviso QT009. Uma linha por
`(código, fase)`:
código, tipo, largura (m), altura (m), peitoril (m), fase, quantidade, área unitária (m²), área total (m²), cômodos
que recebem essas aberturas (nomes distintos ordenados, `", "`), ambientes das paredes (idem).
A área unitária (da medida real) é escrita arredondada com as casas do perfil e a **área total é quantidade × a área unitária já
escrita** (não a soma das áreas exatas arredondada), para a conferência na planilha bater: 3 × 0,33 = 0,99 mesmo
que a área exata seja 0,3333.
O código depende do conjunto de aberturas: acrescentar uma medida nova pode renumerar as seguintes (limitação
conhecida, como o número de peça da fabricação).

### 6. Reforma (`reforma.csv`, aba "Reforma")

Linhas fixas `serviço | unidade | quantidade`, todas presentes mesmo com zero, nesta ordem:

| Serviço | Unidades |
| --- | --- |
| Demolição de alvenaria (paredes `demolir`) | m², m³, m |
| Construção de alvenaria (paredes `construir`) | m², m³, m |
| Abertura de vão em parede existente (vão final que não existe hoje) | m², un |
| Fechamento de vão em parede existente (vão de hoje que deixa de existir) | m², un |
| Retirada de esquadrias (aberturas `demolir`), por tipo: Porta e Janela | un |
| Instalação de esquadrias (aberturas `construir`), por tipo: Porta e Janela | un |
| Remoção de piso / Piso novo (pisos `demolir` / `construir`) | m² |
| Remoção de forro / Forro novo (forros `demolir` / `construir`) | m² |

m² de "Construção de alvenaria" = área líquida da linha da parede (`desconto_vaos_alvenaria`); m² de "Demolição de
alvenaria" = área bruta menos os vãos pelo `desconto_vaos_demolicao`; m³ e m como no quadro de paredes.
Vãos abertos e fechados, **por parede `existente`**, no plano da parede (`s` ao longo do eixo, `z` na vertical,
cada vão cortado à parede: `[s0, s1] x [max(peitoril, 0), min(peitoril + altura, altura da parede)]`):

- `A` = união dos vãos de hoje (aberturas `existente` e `demolir`); `N` = união dos vãos finais (aberturas
  `existente` e `construir`);
- "Abertura de vão" (m²) = área de `N - A`; "Fechamento de vão" (m²) = área de `A - N`. Sem critério de desconto;
- "un" de abertura = aberturas `construir` cuja área fora de `A` passa de 1e-6 m²; "un" de fechamento = aberturas
  `demolir` cuja área fora de `N` passa de 1e-6 m²;
- união e diferença de retângulos alinhados aos eixos por compressão de coordenadas.

Assim, trocar a esquadria no mesmo vão (abertura `demolir` mais abertura `construir` no mesmo lugar) dá 0 e 0;
alargar uma porta de 0,80 para 0,90 m (altura 2,10) abre 0,21 m² e não fecha nada; fechar uma porta dá 1,68 m²
de fechamento; porta nova dá 1,68 m² de abertura. A troca de esquadria aparece só em "Retirada" e "Instalação".

O tipo Vão (abertura sem folha) **não é esquadria**: não gera linha de retirada nem de instalação. O buraco que ele
abre ou fecha aparece em "Abertura de vão" e "Fechamento de vão"; ele continua no quadro de esquadrias, com
linha própria por código `V`.

### Avisos

| Código | Quando |
| --- | --- |
| QT001 | Cômodo sem piso no estado final |
| QT002 | Cômodo com mais de um piso (ou forro) cobrindo o cômodo inteiro na mesma fase: área contada duas vezes. Também no estado final: mais de um piso (ou forro) inteiro entre os de fase `existente` e `construir` (piso novo sobre existente sem demolir): a área do estado final está em dobro. Não repete o aviso quando todos os inteiros do estado final são da mesma fase (o da fase já diz o mesmo) |
| QT003 | Abertura **de fase diferente de `demolir`** que não encosta em nenhum cômodo: não foi descontada de acabamento nem de rodapé. Abertura `demolir` nunca desconta do estado final, então não recebe o aviso |
| QT004 | Abertura que passa do fim da parede ou da altura da parede: cortada no cálculo |
| QT005 | Abertura recebida por mais de dois cômodos: provável contorno sobreposto |
| QT006 | Parede de comprimento ou altura zero: ignorada nas áreas |
| QT007 | Cômodo com mais de 1 mm de contorno sem parede (divisa aberta): "Cômodo X: N,NN m do contorno sem parede (divisa aberta): não entram em parede nem rodapé." (um aviso por cômodo, N,NN com vírgula) |
| QT008 | Duas aberturas da mesma parede se sobrepõem no plano da parede (área de sobreposição acima de 1e-6 m²): o vão seria descontado duas vezes. Demolir contra construir (troca de esquadria) não conta |
| QT009 | Dois códigos de esquadria diferentes se escrevem iguais com as casas de comprimento do perfil (só com 0 ou 1 casa): "Esquadrias X e Y aparecem com as mesmas medidas com N casas decimais: confira se são mesmo a mesma peça." (um aviso por par de códigos vizinhos que se escrevem iguais) |

Cada aviso traz o código, o texto em português e os nomes dos objetos (ambiente/cômodo e "Parede N"/código da
esquadria), nunca UUID solto. Ordenados por código e depois pelo texto.

## Perfil de quantitativos

`PerfilQuantitativos`, JSON com `versao_formato` (`VERSAO_FORMATO_PERFIL_QUANTITATIVOS = 1`):

- `identificacao`: `nome`, `descricao`;
- `numeros`: `separador_decimal` (`virgula` | `ponto`), `casas_area`, `casas_comprimento`, `casas_volume` (0 a 4);
- `arquivo`: `separador` (`ponto_e_virgula` | `virgula` | `tabulacao`), `codificacao` (`utf8` | `utf8_com_bom`),
  `linhas_de_total` (bool), `proteger_formulas` (bool, padrão `true`: texto de célula que começa com `=`, `+`, `-`,
  `@`, tabulação ou CR ganha um `'` na frente no CSV; no `.xlsx` texto é sempre texto);
- `saidas`: quais arquivos saem (`areas`, `acabamentos`, `resumo_acabamentos`, `paredes`, `esquadrias`, `reforma`,
  `xlsx`);
- `quadros`: para cada quadro, `colunas: [{campo, titulo}]` (ordem e títulos livres; campo de outro quadro é erro);
- `regras`: `desconto_vaos_alvenaria`, `desconto_vaos_demolicao` (padrão `todos`), `desconto_vaos_acabamento`, `altura_parede_acabamento`,
  `tolerancia_associacao_mm` (finita, 0 a 1000), `peitoril_maximo_rodape_mm` (finito, 0 a 3000, padrão 1: peitoril
  até o qual a abertura interrompe o rodapé; perfil sem o campo abre com o padrão);
- `textos`: fases (`Existente`, `Demolir`, `Construir`), tipos de abertura (`Porta`, `Janela`, `Vão`), prefixos de
  código (`P`, `J`, `V`, não vazios, distintos e **nenhum prefixo de outro**: `P` com `P1` daria `P11` duas vezes), `total` ("Total"), `subtotal` ("Subtotal"), tipos de revestimento
  (`Piso`, `Forro`) e `parede_modelo` (`"Parede {n}"`: `{n}` vira o número da parede no ambiente; sem `{n}` é erro).
  Perfil sem `textos` abre com os padrões;
- `servicos_reforma`: para cada um dos dez serviços do quadro de reforma (`demolicao_alvenaria`,
  `construcao_alvenaria`, `abertura_de_vao`, `fechamento_de_vao`, `retirada_de_esquadrias`,
  `instalacao_de_esquadrias`, `remocao_de_piso`, `piso_novo`, `remocao_de_forro`, `forro_novo`) um objeto
  `{nome, codigo}`: o nome escrito (não vazio, sem repetir) e o código opcional da tabela de preço do escritório
  (SINAPI, TCPO, própria; vazio = sem código). Retirada e instalação de esquadrias saem como `<nome> (<tipo>)`. O
  código só sai na coluna `CodigoServico`, que existe só no quadro de reforma e não vem nas colunas de fábrica.
  Perfil sem o campo abre com os nomes da tabela acima e sem código;
- `planilha`: nomes das abas (`aba_areas`, `aba_acabamentos`, `aba_resumo_acabamentos`, `aba_paredes`,
  `aba_esquadrias`, `aba_reforma`, `aba_avisos`, `aba_vazia`), válidos (1 a 31 caracteres, sem `[]:*?/\`, sem `'` nas
  pontas, sem caractere de controle, não vazios após o `trim` e diferentes de `History`, reservado pelo Excel, sem
  diferenciar maiúsculas) e distintos entre si sem diferenciar maiúsculas (a aba vazia sai sozinha e pode repetir), e os títulos
  `titulo_aviso_codigo` e `titulo_aviso_texto` da aba de avisos. Perfil sem o campo abre com os nomes de sempre.

`PerfilQuantitativos::validar() -> Vec<ErroPerfil>` roda ao salvar o perfil e no começo da exportação (perfil
inválido é erro de exportação, nunca saída parcial). Separadores decimal e de colunas iguais são erro (vírgula com
vírgula).

Perfis de fábrica (`perfis_de_fabrica()`):

1. **Medição exata** (padrão): todos os vãos descontados nos três critérios, até o forro, ponto e vírgula, vírgula
   decimal, UTF-8 com BOM (Excel em português abre direto).
2. **Critério TCPO (excedente de 2 m²)**: igual, com `excedente 2 m²` na alvenaria e no acabamento (a demolição
   continua `todos`).

## API

```rust
pub fn calcular(projeto: &Projeto, perfil: &PerfilQuantitativos) -> Quantitativos; // quadros + avisos, em f64
pub fn exportar(projeto: &Projeto, perfil: &PerfilQuantitativos)
    -> Result<ExportacaoQuantitativos, ErroExportacao>;        // arquivos em memória (nome -> bytes)
pub fn gravar_pasta(destino_pai: &Path, nome_obra: &str, perfil: &PerfilQuantitativos, data: &str,
    exportacao: &ExportacaoQuantitativos) -> io::Result<PathBuf>; // nunca sobrescreve
```

`resumo.txt`: nome e SHA-256 do perfil, versão do formato do projeto, contagens (níveis, cômodos, paredes,
aberturas, pisos, forros), avisos, e SHA-256 de cada arquivo gerado (como o resumo da fabricação).

## Planilha `.xlsx`

Escrita pelo próprio pacote (SpreadsheetML mínimo dentro de um ZIP com o `zip` já usado pelo pacote `arquivo`):
`[Content_Types].xml`, `_rels/.rels`, `xl/workbook.xml`, `xl/_rels/workbook.xml.rels`, `xl/styles.xml`,
`xl/worksheets/sheetN.xml`. Uma aba por quadro ligado, mais "Avisos" quando houver. Texto como `inlineStr`
(sem tabela de textos compartilhados), número como número (o valor arredondado escrito com ponto), com formato de
casas do perfil; cabeçalho em negrito; linhas de total em negrito. Data fixa no ZIP para a saída ser determinística.
Nomes de aba até 31 caracteres, sem `[]:*?/\`.

## Limitações conhecidas

- A parede ainda não tem acabamento próprio no modelo: o quadro dá a área de parede por cômodo, sem descrição do
  revestimento. Acrescentar acabamento de parede (e faixas como meia parede de azulejo) muda o formato do arquivo e
  fica para depois do CAD 2D subir para a versão 3.
- Associação de abertura a cômodo é geométrica (paralela e na faixa da espessura da parede + tolerância). Contornos
  sobrepostos ou desenhados longe das paredes dão QT003/QT005.
- Região própria de piso/forro não é conferida dentro do cômodo (pendência da etapa 1).
- Os quadros na prancha esperam a etapa 6 do CAD 2D; a tela de exportação, a etapa 5 do plano dos arquitetos.
- Validação do perfil também recusa: campo repetido no mesmo quadro; textos de fase ou de tipo de abertura vazios
  ou iguais entre si; quadro só com colunas numéricas quando `linhas_de_total` está ligado (o rótulo do total não
  teria onde ir). Campos desconhecidos no JSON do perfil são aceitos e ignorados, de propósito, para um perfil
  gravado por uma versão mais nova abrir numa mais antiga.
- Valor que satura o inteiro de arredondamento (coordenada finita enorme) sai saturado, sem aviso próprio; vale para
  parede e para abertura.
- A ordem das paredes nos quadros desempata pelo nome, depois pelo id do ambiente e, no fim, pelo id da parede. Projeto
  remontado com nomes iguais pode mudar a ordem; o mesmo arquivo dá sempre os mesmos bytes.
- Textos dos avisos, separadores de lista e nomes dos arquivos exportados são fixos no código (não vêm do perfil).
- Retirada e instalação de esquadrias têm um só código de serviço para Porta e Janela; no SINAPI podem ser composições
  diferentes. Fica para depois.
- A distância entre a aresta do contorno e o eixo da parede é medida no ponto médio da aresta; aresta muito longa e
  quase paralela pode ser aceita ou recusada pelo meio.
- Forro com região própria igual ao contorno do cômodo é tratado como forro parcial (não define a altura da parede).
- Critérios ainda fora do perfil: requadros de vão na pintura, fator de perda na compra, volume de alvenaria nos
  cantos entre paredes, nomes de cômodo iguais em níveis diferentes (aparecem iguais nos quadros).
- O modelo limita coordenadas a `COORDENADA_MAXIMA` = 1e9 mm; a coordenada norte de UTM no Brasil, em mm, passa
  disso (cerca de 7e9 mm). Projetos em UTM precisam de origem local.
