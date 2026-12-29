# Perfil de máquina

Cadastro da máquina CNC (mesa, ferramentas e troca automática), dentro do perfil de saída.
Código: `crates/fabricacao/src/maquina.rs`, campo `maquina` de `Perfil`.

**Estado:** este cadastro é lido, validado e gravado no JSON do perfil. O nesting (arranjo livre das
peças na chapa) usa o diâmetro da fresa de contorno quando o perfil não informa outro. A trajetória usa a
mesa, as ferramentas e o bloco `corte` (ver "Corte"). O bloco `gcode` é o dialeto do programa da máquina:
os campos dele estão em `docs/especificacoes/saida-gcode.md`. O G-code sai pela exportação quando o perfil
liga `identificacao.saidas.gcode` (ver "Saída de G-code"). Os arquivos de quem não liga as chapas nem o
G-code não mudam por causa deste cadastro.

## Onde fica no JSON

`maquina` é um campo opcional do perfil, perto do fim; depois dele vêm a ficha (`ficha_da_maquina`), o que conferir no destino (`conferir_no_destino`) e a marca de teste (`situacao_do_teste`). Ausente (ou `null` em código) = o perfil não tem
cadastro de máquina, e o campo não é escrito. Por isso um perfil antigo regrava igual, byte a byte.
A versão do formato do perfil é `2` quando o perfil usa algum campo novo (lista sem cabeçalho, primeiro lado no sentido do veio, coluna de texto fixo, colunas de material, chapa ou giro, ou textos novos); o que não usa grava `1`, como antes. Com a marca de teste ou com o que conferir no destino, grava `3`.

Os valores de medida de comprimento vão em milímetros no JSON (`2440.0`); a precisão é de 1 µm.
Avanço é em mm/min, rotação em rotações por minuto (rpm).

## Relação com a usinagem do perfil

O perfil tem dois cadastros de usinagem, e nenhum substitui o outro por enquanto:

- `usinagem.brocas`, `usinagem.profundidade_maxima` e `usinagem.alivio_de_canto` continuam
  mandando no DXF por peça e nas travas `FB004` e `FB005`. Nada deste documento muda essas saídas.
- `maquina` descreve a máquina (mesa, ferramentas, magazine). O nesting consulta a fresa de
  contorno (ver a seção seguinte); o DXF por peça e as travas ainda não o consultam. Um perfil pode
  ter uma broca em `usinagem.brocas` que não está em `maquina.ferramentas`, e hoje isso não gera erro.

## Mesa (`maquina.mesa`)

| Campo | Tipo | Unidade | O que significa | Aceito |
| --- | --- | --- | --- | --- |
| `tamanho_x` | medida | mm | Curso útil da máquina ao longo do X | mais que 0 e até 20 000 mm |
| `tamanho_y` | medida | mm | Curso útil da máquina ao longo do Y | mais que 0 e até 20 000 mm |
| `origem` | canto | | Canto da mesa onde fica o zero (`inferior_esquerdo`, `inferior_direito`, `superior_esquerdo`, `superior_direito`). Os eixos não mudam: ver a seção seguinte | um dos quatro |
| `comprimento_da_chapa_em` | eixo | | Eixo da mesa ao longo do qual corre o comprimento da chapa (`x` ou `y`). `y` gira a chapa 90 graus (ver a seção seguinte). Ausente vale `x` | `x` ou `y` |
| `zero_z` | texto | | Altura do zero do Z: `topo_da_chapa` ou `mesa_de_sacrificio` (face da mesa) | um dos dois |
| `altura_segura` | medida | mm | Altura acima do topo da chapa em que a ferramenta anda rápido sem tocar em nada | mais que 0 e até 500 mm; em arquivo que se importa ou se salva (`.axmaq`, `.axperfil`), no mínimo 2 mm |
| `entrada_maxima_na_mesa` | medida | mm | Quanto a ferramenta pode entrar na mesa de sacrifício ao cortar passante. Zero = não entra | de 0 a 5 mm (acima disso é engano de unidade) |

## Origem e eixos da mesa

A mesa é vista **de cima**: o X da máquina cresce para a direita e o Y cresce para o fundo (para
cima no desenho). Essa direção nunca muda. Os eixos de uma máquina formam sempre um sistema direto,
então o programa nunca espelha a chapa.

`origem` diz só em que canto da mesa fica o zero:

- `inferior_esquerdo`: toda coordenada na mesa é positiva.
- `inferior_direito`: o X fica negativo (vai de menos o curso até 0).
- `superior_esquerdo`: o Y fica negativo.
- `superior_direito`: X e Y ficam negativos.

Isto é diferente de `usinagem.origem` do DXF por peça (`OrigemPeca`). Aquele mede distâncias a partir
de um canto da peça, para dentro dela, e pode escolher qual lado da peça corre no X, o que espelha o
desenho. `maquina.mesa.origem` não desenha nada: descreve onde está o zero da mesa.

`comprimento_da_chapa_em = y` gira a chapa 90 graus no sentido anti-horário sobre a mesa, vista de
cima, e o comprimento da chapa passa a correr no Y. É um giro da chapa, não uma troca de eixos: X
continua X e Y continua Y.

## Troca automática (`maquina.troca_automatica`)

| Campo | Tipo | O que significa |
| --- | --- | --- |
| `troca_automatica` | verdadeiro/falso | `true`: a máquina tem magazine e troca sozinha. `false`: o operador troca à mão, e a posição da ferramenta é o número que ele reconhece |

## Máquina de exemplo (`maquina.de_exemplo`)

`true` diz que as velocidades, rotações e alturas são inventadas. Com ela, o G-code **nunca** sai (`PF005`),
e isso é decidido no pacote (`saida_gcode.rs`), não só na tela; a trajetória continua sendo montada, para ver
na janela "Caminho da fresa" (`especificacoes/saida-gcode.md`).
Ausente vale `false`, e falso não é escrito.

O perfil de fábrica "CNC de exemplo (só para ver)" tem a marca. Ela vai junto na cópia do perfil, na troca de
máquina e no arquivo `.axmaq`: só sai quando alguém a tira do arquivo, depois de preencher os dados da máquina.

## Ficha (`ficha_da_maquina`)

Campo do perfil, ao lado de `maquina`: `nome`, `fabricante`, `modelo`, `comando`, `observacoes` e
`exemplo_de_saida`, como vieram no `.axmaq`. Serve à tela e volta inteira ao salvar em arquivo; não entra em
conta nenhuma. O programa nunca cria o `exemplo_de_saida` sozinho. Ausente quando o perfil não veio de um arquivo.

## Ferramentas (`maquina.ferramentas`)

Lista **em ordem de preferência**: a primeira que serve é a usada. Precisa ter pelo menos uma
ferramenta. Não é exigida uma fresa de contorno (uma furadeira CNC só tem brocas).

**Broca:** desce com `avanco_de_entrada`. O `avanco_de_corte` não é usado pela broca: o campo continua
obrigatório e validado, mas a broca não o lê.

| Campo | Tipo | Unidade | O que significa | Aceito |
| --- | --- | --- | --- | --- |
| `posicao` | inteiro | | Posição no magazine (T1 = 1), ou número que o operador reconhece sem troca automática. Não pode repetir | 1 ou mais, sem repetição |
| `nome` | texto | | Nome da ferramenta | 1 a 40 caracteres, sem quebra de linha nem caractere de controle |
| `tipo` | texto | | `broca` (só faz furo) ou `fresa` | um dos dois |
| `diametro` | medida | mm | Diâmetro da ferramenta. Broca: o diâmetro que a consulta `broca_para` procura | mais que 0 e até 200 mm |
| `comprimento_util` | medida | mm | Comprimento que corta: a maior profundidade que a ferramenta alcança | mais que 0 e até 500 mm |
| `profundidade_por_passada` | medida | mm | Profundidade de cada passada | de 0,1 mm (mínimo, `PF001` abaixo disso) até o `comprimento_util` |
| `avanco_de_entrada` | inteiro | mm/min | Velocidade ao entrar no material. Na broca é com este que ela desce | de 1 a 100 000; na fresa não passa do `avanco_de_corte` |
| `avanco_de_corte` | inteiro | mm/min | Velocidade de corte. A broca não usa este campo | de 1 a 100 000 |
| `rotacao` | inteiro | rpm | Rotações por minuto da ferramenta | de 1 a 60 000 |
| `usos` | lista | | Para que a fresa serve: `contorno`, `rasgo`, `rebaixo`, `furo`. Ausente ou vazia = serve a tudo. Não é escrita quando vazia | só para fresa; broca com `usos` é erro |

Mensagens de erro dizem o campo (por exemplo `maquina.ferramentas[2].diametro`) e a faixa aceita.

## Nesting e chapas (`plano.nesting` e `identificacao.saidas.chapas`)

O nesting arranja as peças livremente sobre a chapa (MaxRects), em vez de cortar por faixas. Ele só
entra quando o perfil tem `plano.nesting`. Sem o bloco, o plano sai por faixas (guilhotina), como antes, salvo quando o segundo cálculo, descrito abaixo, gasta menos chapas.

| Campo | Tipo | Unidade | O que significa | Aceito |
| --- | --- | --- | --- | --- |
| `plano.nesting.diametro_da_fresa` | medida | mm | Diâmetro da fresa que separa as peças. Ausente = diâmetro da fresa de contorno do cadastro (`fresa_de_contorno()`) | mais que 0 e até 50 mm; sem valor e sem fresa de contorno no cadastro é erro; menor que a fresa do cadastro é erro |
| `plano.nesting.folga` | medida | mm | Folga extra entre as peças, somada ao diâmetro. Ausente = 0 | de 0 a 50 mm |

O espaço entre peças é `diametro_da_fresa + folga`. O espaço conta só entre peças: a borda da
área útil não entra nele. Uma peça que encosta exatamente nas duas bordas da área útil cabe.

O programa calcula o plano de corte de dois jeitos: o de sempre (por faixas, ou o arranjo livre quando há `plano.nesting`) e um segundo, com a biblioteca `bin-packing`. Fica com o que gasta menos chapas; no empate vale o de sempre. Isso vale para a serra e para a fresa. Todo resultado do segundo cálculo é conferido antes de valer; se ele falhar, der resultado inválido ou parar no meio, vale o de sempre e o resumo avisa. Acima de 128 medidas diferentes ou de 4.096 peças de um material, o segundo cálculo nem roda, vale o de sempre e o resumo avisa. Exportar de novo depois de atualizar o programa pode dar outro plano: use sempre o pacote inteiro da mesma exportação.

Com `plano.nesting`, `usinagem.momento = depois_da_fita` é erro: as peças vão para a chapa crua, então a
usinagem é antes da fita (`antes_da_fita`).

`identificacao.saidas.chapas` (padrão falso) liga um DXF por chapa do arranjo, em `chapas/chapa-01.dxf`,
`chapas/chapa-02.dxf` e assim por diante, na ordem do plano. Cada arquivo leva o contorno de cada
peça na sua posição e as usinagens da face principal (furos, rasgos, rebaixos, recortes e o alívio de
canto). O tamanho do quadro do DXF é o da chapa do cadastro de material, não o da peça.

A origem do DXF da chapa é o canto inferior esquerdo da chapa inteira, vista de cima com a face
principal das peças para cima, e o eixo X corre ao longo do comprimento da chapa. `usinagem.origem`
não se aplica à chapa: quem usa outro canto de origem recebe o DXF de cada peça medido daquele canto,
mas o DXF da chapa continua no canto inferior esquerdo. A peça girada gira 90 graus no sentido
anti-horário (nunca espelha).

Travas de `chapas` (além das do nesting acima):

- `chapas` sem `plano.nesting` é erro: o DXF por chapa precisa do arranjo livre.
- `usinagem.faces_usinadas` precisa conter a face principal.
- `usinagem.rasgo = serra` com `chapas` é erro, no campo `usinagem.rasgo`: o disco da serra é redondo,
  e para chegar ao fundo na ponta do rasgo ele passa da ponta; na chapa arranjada marcaria a peça
  vizinha. Use `fresa` no rasgo ou desligue o DXF por chapa.
- `versao_dxf = R2000` com `chapas` ligado é erro, como com `dxf` (o escritor só grava R12).
- As saídas `chapas` e `dxf` são independentes: `chapas` sem `dxf` funciona. Erro de usinagem (FB004,
  FB005, FB009, FB014) bloqueia as chapas e deixa o plano, a lista e o orçamento sair.

Avisos (`FB019`): a chapa não leva o que é feito no verso e os furos de borda. Se a peça tem usinagem
no verso ou furo de borda, o aviso lista a peça e o número de usinagens. O aviso não bloqueia; o
operador precisa fazer esse trabalho depois do corte. O arranjo livre não é ótimo: o PDF diz isso.

Limite do arranjo: o MaxRects não é ótimo e depende da ordem das peças. Dentro do arranjo livre, o
corte por faixas (guilhotina) é usado quando sai melhor: menos chapas, ou as mesmas com menos área
ocupada na última. Por isso o PDF diz "Arranjo livre, não ótimo" para todo plano com `plano.nesting`,
mesmo quando uma chapa saiu por faixas. A flag "veio do arranjo" por chapa não é guardada.

Custo: com mais de 100 peças de um material, o arranjo tenta só a ordem por área (4 combinações em vez
de 16), para 400 peças pequenas ficarem em menos de 1 s em debug. A guilhotina continua sendo a
alternativa, então o resultado nunca gasta mais chapas que ela.

## Saída de G-code (`identificacao.saidas.gcode`)

Padrão falso, e falso não é escrito. Ligada, a exportação grava um programa por chapa em `cnc/` (ver
`docs/especificacoes/saida-gcode.md`). Travas do perfil:

- precisa de `maquina`, com `maquina.corte` e `maquina.gcode`;
- precisa de `plano.nesting`;
- `usinagem.rasgo = serra` é erro, como em `chapas`;
- `usinagem.faces_usinadas` precisa conter a face principal.

Não depende de `chapas` nem de `dxf`. A conferência é a mesma do DXF por chapa: com o G-code ligado, o `FB019`
e os outros dela aparecem mesmo com `chapas` desligado.

Importar um `.axmaq` pela tela cria um perfil da empresa a partir do "Fornecedor padrão", já com tudo isso
ligado: arranjo livre sem diâmetro fixo (vale a fresa de contorno do cadastro), usinagem antes da fita, rasgo
com fresa. Com o nome de um perfil da empresa que já existe, a tela pergunta se troca só a máquina dele: os
mesmos ajustes são ligados, a ficha é trocada e o resto fica como estava. Esses ajustes podem mudar o plano de
corte (de serra para arranjo com fresa) e os DXF por peça. A tela lista antes o que muda naquele perfil e repete a
lista no resultado. Para manter o perfil como está, importe com outro nome. Máquina sem fresa de contorno é recusada.

O perfil inteiro também vai e vem num arquivo, o `.axperfil` (`crates/fabricacao/src/arquivo_de_perfil.rs`): leva a máquina e a ficha, com a marca de exemplo, e não leva a marca de teste no destino. Importar cria sempre um perfil novo da empresa.

## Corte (`maquina.corte`)

Sem este bloco o perfil não monta a trajetória de corte: sai `PF002` (erro de cadastro, não de
ferramenta). A trajetória também precisa do arranjo livre (`plano.nesting`): sem ele o plano é de serra,
que não tem espaço de fresa, e sai `PF002`. Cada campo é uma escolha de processo, não um número de
máquina. Os valores abaixo são ilustrativos.

| Campo | Unidade | Para que serve | Faixa aceita |
|---|---|---|---|
| `passar_da_chapa` | mm | Quanto a fresa desce além da espessura, para passar a chapa inteira sem riscar a mesa. Um furo passante desce a espessura mais isto | de 0 até a `entrada_maxima_na_mesa` |
| `comprimento_da_rampa` | mm | Trecho em que a fresa desce inclinada até a profundidade da passada, em vez de mergulhar reto no material. Curto demais sobrecarrega a fresa; longo demais come a peça pequena | maior que 0 até 500 |
| `passo_lateral` | % do diâmetro | Distância entre voltas da varredura (rebaixo, rasgo, miolo) e entre voltas da hélice do furo. Acima de 50% sobra miolo sem cortar | de 5 a 50 |
| `sentido` | `concordante` ou `discordante` | Lado da fresa que encosta na peça. Concordante deixa a borda mais limpa e é o padrão. O contorno externo vai no sentido horário quando é concordante | um dos dois |
| `area_da_peca_pequena` | cm² | Peça (ou miolo de recorte) menor que isto é pequena: o vácuo segura pouco. Miolo pequeno é varrido inteiro, para não virar peça solta. `0` desliga | 0 ou mais |
| `pele` | mm | Peça pequena deixa esta espessura presa à chapa no contorno, e uma volta leve a solta no fim. `0` não deixa pele: sai o aviso `FB022`. A pele fica presa pela espessura dela, `espessura − pele`, e o `passar_da_chapa` não entra nela. Pele que não é menor que a chapa sai sem pele, com `FB022` | de 0 a 5 |

Códigos da trajetória (além das travas `FB001`..`FB019`, `FB025`, `FB026` e `CH`, que rodam com a saída de chapas ligada):
`FB020` falta ferramenta; `FB021` geometria que a fresa não faz (fresa larga demais, gargalo, raio
maior que o espaço entre peças na ponta aberta, recorte que divide a peça); `FB022` peça pequena sem
pele (aviso); `FB023` chapa ou fresa fora da mesa; `FB024` escareado de bancada (aviso); `PF001` perfil
inválido; `PF002` cadastro ou plano que a trajetória não tem (sem `corte`, sem nesting, plano que não sai);
`IN001` erro interno da conferência final (defeito do programa, não do cadastro). `FB020`, `FB021`, `FB023`,
`PF001`, `PF002` e `IN001` bloqueiam só o G-code, não os outros arquivos, e um deles numa peça segura as chapas
todas; `FB022` e `FB024` são avisos, presos à peça.

Regras de geometria que a trajetória aplica:

- O contorno da peça é o retângulo de corte menos os recortes que tocam a borda (uma booleana), deslocado
  um raio da fresa para fora. A fresa é a primeira de contorno com diâmetro até o do nesting.
- Rebaixo e rasgo são varridos de dentro para fora; a última volta acaba a parede. Uma ponta do rasgo ou
  do rebaixo que está sobre a borda da peça é estendida um raio para fora, para não sobrar canto
  arredondado. Por isso um raio maior que o espaço entre peças é `FB021`.
- A trajetória parte do que o DXF da chapa desenha (`plano_dxf::planejar`), já recortado pelo contorno de
  corte: a ponta de rasgo, rebaixo ou recorte que passa da peça (fita descontada) é cortada na borda do
  quadro, e a ponta que chega à borda é estendida como acima (I1). Verso, furo de borda e o que a máquina
  não usina ficam de fora.
- Rasgo da largura exata da fresa corre pelo eixo (a parede vai 10 µm para dentro para a volta caber).
- O que a fresa não alcança (`FB021`): no rebaixo, no rasgo e no recorte interno, a área é encolhida um
  raio e depois aumentada um raio; o que falta é o que a fresa deixa. No contorno, a conta é na linha da
  peça: aumentada um raio e depois encolhida um raio, e o que cresceu é o que a fresa deixa por fora.
  Cada região que sobra é olhada sozinha. É aceita só como canto da própria fresa: um arco só da fresa,
  encostada em ao menos um lado, com a ponta a no máximo 2 raios (canto vivo de dois lados, o que dá
  uns 39°) ou meio raio (canto arredondado, chanfrado ou de lado curto; o canto vivo de 90° deixa 0,41
  raio). Fenda, gargalo, bico comprido e topo estreito são recusados.
- Recorte interno, rebaixo e rasgo tentam a próxima fresa do uso, na ordem do cadastro, antes de recusar;
  o contorno da peça usa uma fresa só, a primeira que faz todos os entalhes de borda dela. Um caminho de
  fresa que se parte em mais de uma parte também é `FB021`.
- Rebaixo aberto na borda pode ser mais estreito que a fresa, que entra por fora da peça. Uma ponta aguda
  dele sobre a borda guarda o redondo da fresa, como os outros cantos. Limite conhecido: rebaixo que chega
  inclinado à borda (triangular no canto) só sai perto de 45°; nos outros ângulos é `FB021`, e fresa menor
  não resolve. Faixa mais estreita que o raio da fresa também é recusada. O motor não gera rebaixo.
- O canto curto aceito pode deixar até meio raio de material (2,8 mm num degrau de 10 × 2 mm com fresa de
  12), sem aviso e sem tentar a fresa menor: para degrau fino, ponha a fresa menor antes no cadastro.
- Travas contra erro de cálculo, sem usar a biblioteca que fez o caminho: o contorno e o recorte ficam a
  um raio do desenho, do lado certo e em toda a volta; as voltas da varredura cobrem a área toda. Falhou,
  a peça é recusada (`FB021`).
- Furo maior que a fresa (hélice): a fresa desce pela rampa com o avanço de entrada; a volta de fora
  segue o `sentido` do cadastro; os círculos internos são voltas planas no avanço de corte; no fundo a
  rampa é refeita. O furo nunca desce reto em material cheio (B1).
- Furo até 0,1 mm maior que a fresa (`FOLGA_DO_FURO_DE_FRESA_UM`, 100 µm): é feito como furo do
  diâmetro da fresa, em mergulho, sem hélice (R9). Por isso ele sai até 0,1 mm menor no diâmetro: um
  furo de 12,1 com fresa de 12 sai com 12. Acima de 0,1 mm, a hélice (12,5 segue em hélice).
- Varredura entre braços: um braço longe é alcançado com a fresa na altura segura, e a volta reentra
  descendo pela rampa sobre ela (a rampa não cabe numa volta: o começo é repetido no fundo). O braço
  perto (até dois passos) segue no nível de corte. Nunca há mergulho reto em material cheio (I5).
- Anel interno que a volta de fora já cobre (o centro a menos de um raio menos o maior vértice, com
  folga de 0,05 mm) não é varrido: um anel minúsculo com rampa longa dava centenas de voltas (M3).
- Usinagem de face que a máquina não usina (`faces_usinadas`) ou furo de borda sem máquina não entra na
  trajetória: é operação de bancada, e o `FB006` avisa (M1).
- Alívio de canto (`usinagem.alivio_de_canto` preenchido): em cada canto vivo da parede, a fresa vai pela
  bissetriz até tocar o vértice do desenho e volta. O alívio só vai ao vértice que é vértice real do
  desenho (tolerância de 5 µm); um canto sem vértice real (chanfro ou arredondado menor que a fresa) não
  é aliviado, e o resíduo que fica nele não é recusado pela conta de abertura. Esse resíduo é o raio da
  própria fresa: aceito, e não vira `FB021` (o alívio só abre canto vivo do desenho). Canto com ângulo
  interno abaixo de 60 graus (`ANGULO_MINIMO_DO_ALIVIO_GRAUS`) não recebe alívio: a volta da fresa até o
  vértice comeria a parede; 60 graus exatos alivia (R8). Isso vale só para a trajetória; o alívio do DXF
  não muda. O valor do perfil só liga ou desliga; a fresa é a do cadastro. Diferença para o DXF: o DXF desenha um círculo do diâmetro da fresa em cada canto interno
  de rebaixo, recorte e rasgo (fora o canto sobre o contorno e o reentrante em L). A trajetória corta de
  fato esse canto com a fresa, e também alivia o canto reentrante do contorno (o entalhe na borda).
- Furos da mesma ferramenta: vizinho mais próximo, partindo do canto do zero da chapa; empate de
  distância vai pelo menor x e depois pelo menor y. A ordem não depende da entrada.
- Escareado na face principal sai reto, como o furo comum, e o `FB024` avisa (um por peça, com a
  quantidade): o escareado é de bancada.
- Ordem da chapa: furos, rasgos e rebaixos, recortes, e só então os contornos. Os contornos saem primeiro
  os de peça pequena com pele, depois a volta que solta a pele, e por último as demais, da menor para a
  maior. Peça solta não é mais usinada.
- Com `comprimento_da_chapa_em = y`, os limites da mesa trocam na conferência da fresa (`FB023`): a chapa
  de 2750 mm no Y da mesa de 2750 não sai da mesa (I2).
- O perfil de desenvolvimento (`dev`) do Cargo desliga as asserções de debug da `cavalier_contours`,
  que davam pânico em ovais de cerca de 1% dos recortes pequenos (M2).
- Verso, faces de borda e furo de borda não entram nesta trajetória: a virada da chapa é outro trabalho.

## Chaves desconhecidas

`maquina`, a mesa e cada ferramenta recusam chave que não existe no modelo, e o erro diz qual é (por
exemplo: `unknown field "uso"`). Uma letra trocada não vira um cadastro silencioso.

Custo: uma versão antiga do programa recusa um cadastro que tenha campo novo, em vez de ignorar o campo.

Atenção: isso vale dentro de `maquina`. Uma chave errada no nível do perfil (por exemplo `Maquina` em
vez de `maquina`) é ignorada, como as outras chaves do perfil, e o cadastro some na próxima gravação.

## Consultas (para os próximos PRs)

- `ConfigMaquina::broca_para(diametro)`: a broca de diâmetro exatamente igual, a primeira da lista.
- `ConfigMaquina::fresas_para(uso)`: as fresas que servem ao uso, na ordem da lista. Fresa sem
  `usos` serve a tudo. Brocas nunca aparecem.
- `ConfigMaquina::fresa_de_contorno()`: a primeira de `fresas_para(contorno)`. `None` se a
  máquina não tem nenhuma.

## Exemplo ILUSTRATIVO

**ILUSTRATIVO.** Os números abaixo são um exemplo de formato, não vêm de máquina real. Os valores
de uma máquina saem da tabela de parâmetros do fabricante dela. Este bloco é o `maquina` de um
perfil, e um teste (`documento_do_perfil_de_maquina_tem_exemplo_valido`) lê o bloco e confere que
ele valida, para o exemplo não ficar desatualizado.

```json
{
  "mesa": {
    "tamanho_x": 2440.0,
    "tamanho_y": 1220.0,
    "origem": "inferior_esquerdo",
    "comprimento_da_chapa_em": "x",
    "zero_z": "topo_da_chapa",
    "altura_segura": 10.0,
    "entrada_maxima_na_mesa": 0.5
  },
  "troca_automatica": true,
  "ferramentas": [
    {
      "posicao": 1,
      "nome": "Fresa 6 contorno",
      "tipo": "fresa",
      "diametro": 6.0,
      "comprimento_util": 22.0,
      "profundidade_por_passada": 5.0,
      "avanco_de_entrada": 3000,
      "avanco_de_corte": 6000,
      "rotacao": 18000,
      "usos": ["contorno"]
    },
    {
      "posicao": 2,
      "nome": "Broca 8",
      "tipo": "broca",
      "diametro": 8.0,
      "comprimento_util": 20.0,
      "profundidade_por_passada": 10.0,
      "avanco_de_entrada": 2000,
      "avanco_de_corte": 2000,
      "rotacao": 12000
    }
  ],
  "corte": {
    "passar_da_chapa": 0.5,
    "comprimento_da_rampa": 20.0,
    "passo_lateral": 20,
    "sentido": "concordante",
    "area_da_peca_pequena": 400,
    "pele": 0.0
  }
}
```
