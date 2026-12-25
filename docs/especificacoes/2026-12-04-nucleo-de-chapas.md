# Núcleo de chapas e ferragens

Aprovado pelo Felipe em 4 de dezembro de 2026. Documento de origem:
https://claude.ai/artifact/3THXyDgGL8cVZiixAJYBao

Um único motor de caixa gera balcão, aéreo e torre a partir de uma receita, aplica as ferragens por regras gravadas no catálogo e confere tudo antes de sair para o corte. Este documento define o pacote `chapas` e completa a especificação do modelo do projeto. As três escolhas que eram do Felipe foram feitas por card em 4 de dezembro de 2026.

## Decisões

Três escolhas eram do Felipe e foram feitas por card.

| Tema | Escolha | Situação |
| --- | --- | --- |
| Como os armários paramétricos são construídos | Caixa única configurável | Felipe, por card |
| Junção padrão das caixas | Minifix + cavilha | Felipe, por card |
| Fixação padrão do fundo | Encaixado em rasgo | Felipe, por card |

Decisões técnicas da direção do projeto (o Felipe pode reverter):

- **Regra de furação é dado, não código.** Cada ferragem do catálogo aponta para um modelo de regra e traz as medidas dela. Trocar de marca é trocar números na planilha.
- **Padrão construtivo da empresa.** Folgas, recuos, junção e tipo de fundo ficam num cadastro único. O projeto guarda uma cópia, como já faz com materiais.
- **Opção "Sem fundo" (decisão F4, do dono do produto).** O tipo de fundo ganha a variante `SemFundo` (`Fundo::SemFundo`; no arquivo, `{"tipo": "sem_fundo"}`), ao lado de "Encaixado em rasgo" e "Sobreposto". O motor não gera a chapa de fundo nem os rasgos de fundo nas outras peças, e o vão interno vai até a traseira da caixa. O balcão de pia nasce sem fundo (fica aberto atrás para a tubulação); os outros pontos de partida seguem com o fundo em rasgo, e o botão "Sem fundo" da seção FUNDO do painel do móvel vale para qualquer móvel. Como muda o que o arquivo pode conter, a **versão do formato `.axarq` sobe para a 5** (a 4 é a das pranchas, etapa 6A do CAD 2D, que entrou na `main` antes): a conversão 4 → 5 do pacote `arquivo` ("conversão do sem fundo, do pistão e da folga de encaixe", `de_4_para_5`) só sobe o número (a variante nova só acrescenta), para que um programa antigo recuse o arquivo novo com o aviso de versão mais nova. A `VERSAO_MOTOR` não subiu por causa do fundo: o motor trata as receitas já gravadas (rasgo e sobreposto) como antes. (Ela sobe para 3 pelo pistão, abaixo.)
- **Pistão da frente basculante (decisão F2, do dono do produto).** A frente basculante, presa por dobradiças em cima, ganha o pistão a gás (articulador): um por lateral. Modelo de regra novo `pistao` (`RegraFuracao::Pistao`; `TipoFerragem::Pistao`), campo novo `pistao` na frente (`Frente::pistao`, opcional: ausente no arquivo vale "sem pistão" e o motor não coloca nem reclama) e uma intenção nova no motor, de prioridade logo abaixo da dobradiça. O ponto de partida "Aéreo basculante" já nasce com pistão, o diálogo de inserir ganha o campo "Pistão (basculante)" e o painel do móvel o botão "Pôr pistão". **As medidas do pistão são proposta do programador, a conferir com a ficha técnica do fabricante** (ver a seção Regras de furação). A `VERSAO_MOTOR` sobe de 2 para 3, porque o aéreo basculante de fábrica passa a gerar furos que antes não gerava; nada recalcula sozinho (o móvel de versão anterior mostra a informação de versão defasada).
- **Formato do arquivo: o pistão é da v5, junto com o "Sem fundo".** O campo `pistao` da frente, o tipo de ferragem `pistao` e o modelo de regra `pistao` só acrescentam: um arquivo sem eles abre como antes, e eles só aparecem no arquivo de quem usa o pistão. Entram na mesma versão do "Sem fundo" (a 5, conversão 4 → 5 que só sobe o número); os exemplos da v5 (`projeto-v5.json` do pacote `modelo`, `v5/` e `exemplo-v5.axarq` do pacote `arquivo`) trazem o pistão para a cobertura de todas as variantes, e os da v4 (das pranchas) seguem como foram gravados e abrem pela conversão.
- **Altura de instalação (decisões F2 e F3, do dono do produto).** A receita não guarda a altura em que o móvel fica na obra: quem insere o móvel o põe na posição. O aéreo e o nicho entram com a **base a 1500 mm** do piso. O aéreo basculante entra com o **topo a 2200 mm**, como o topo do aéreo comum (1500 + 700): a base fica a 2200 − altura (1850 mm com os 350 de fábrica, e a conta usa a altura digitada na inserção; nunca abaixo do piso). O nicho aberto deixou de ser "direto no chão": nasce suspenso (`Base::Suspenso`), como o aéreo.
- **Corrediça escolhida no diálogo (decisão F1, do dono do produto).** O diálogo "Inserir móvel" ganha o campo "Corrediça (gavetas)", como os de dobradiça e pistão, e o `PedidoDeInsercao` ganha `corredica`. Vem marcada com a corrediça telescópica que o projeto já usa (`Sessao::corredica_do_projeto`, a mesma que o botão "Gaveteiro" do painel usa) ou, na falta dela, a primeira telescópica do catálogo. É **obrigatória** no balcão gaveteiro e no balcão misto (`PontoDePartida::usa_corredica`), conferida pela regra `CorredicaTelescopica` como a dobradiça; nos outros pontos de partida o campo é ignorado e a corrediça não é copiada. O editor usa a escolhida, no lugar da escolha automática de antes, reaproveita a cópia que o projeto já tem (não duplica o item) e continua num passo só de desfazer (a cópia sai junto). **O código manda, não a revisão:** se o projeto já tem uma corrediça telescópica com o código do pedido, é essa que o móvel usa, mesmo que o catálogo tenha outra revisão dela (a atualização continua sendo pedida à parte, como nos demais itens). **Corrediça do projeto fora do catálogo:** o diálogo a oferece mesmo assim, como mais uma opção "(do projeto)" já marcada, e a sessão aceita o código que só o projeto tem (um código que não está nem no projeto nem no catálogo continua recusado). Dobradiça e pistão não têm essa exceção: só vêm do catálogo.
- **Prateleira fixa pelo vão livre embaixo (decisão F6, do dono do produto).** A altura que a pessoa digita é o **vão livre embaixo** da prateleira, do piso do vão até a face de baixo dela: 300 deixa exatamente 300 mm livres, com chapa de 15, 18 ou 25. A receita continua guardando a **face de cima** (é assim que o motor posiciona a peça, e o formato não muda): a edição soma a espessura da chapa da caixa (`aplicar` recebe a espessura) e o painel subtrai de volta, então o que se vê é o que se digitou ("Prateleira fixa, vão livre de 300 mm embaixo"). O rótulo do campo é "Vão livre embaixo (mm)". Se a chapa da caixa for trocada depois, a face de cima não se mexe e o vão livre mostrado muda pela diferença de espessura.
- **Altura digitada é a total, com os pés (decisão F7, do dono do produto).** Ao inserir ("Altura total (com pés)") e no painel do móvel ("Altura total"), a altura é a do piso ao topo. A caixa (`Caixa::altura`, que continua **sem** pés e rodapé) fica com ela menos a altura dos pés ou do rodapé da base (do padrão de fábrica do ponto de partida, na inserção; da base de agora, no painel): balcão de 870 com pés de 100 → caixa de 770 e topo a 870. Aéreo, nicho e aéreo basculante não têm pés, e a caixa fica com a altura inteira; por isso a altura de instalação (basculante com o topo a 2200) segue a altura da caixa, sem conflito. No painel, `ParametrosDoMovel::altura_total` é o que aparece e `EdicaoDoMovel::AlturaTotal` é o que edita; trocar a base muda a altura total e deixa a caixa como está. `EdicaoDoMovel::Dimensoes` segue com a altura da caixa, sem pés. Altura total que não passa da altura dos pés é recusada. **Aéreo basculante:** mudar a altura da caixa (`AlturaTotal` ou `Dimensoes` com altura) mantém o **topo** onde estava e a base desce ou sobe (350 → 400 a topo de 2200: base de 1850 para 1800), na mesma troca da receita, num passo só de desfazer; a base não passa do piso. Vale para o móvel suspenso com frente basculante; o aéreo comum, o nicho e os apoiados no piso não mudam de lugar. O rótulo da altura no diálogo de inserir é "Altura total (com pés)" só quando a partida tem pés; senão, "Altura".
- **Limites das medidas (decisão F8, do dono do produto).** Largura, altura e profundidade digitadas (inserção e painel do móvel) têm no mínimo **50 mm** e no máximo o **maior lado da área útil da chapa** do material da caixa (a chapa do cadastro menos o refilo das duas bordas, a mesma conta do plano de corte); a largura e a altura também não passam do maior lado da chapa do **fundo**, quando o móvel tem fundo (o balcão de pia, sem fundo, só tem a da caixa). A razão é o que cada medida vira: as laterais são altura × profundidade, a base e o tampo largura × profundidade e o fundo largura × altura, então uma medida acima do maior lado faz alguma peça não caber. A altura conferida é a da caixa (a total menos os pés), e a frase diz a conta. Só se confere o que a pessoa digitou: a medida de fábrica e a que o móvel já tinha ficam como estão. A regra é de propósito simples: não confere o **par** de medidas de uma peça (2000 × 1900 passa e não cabe numa chapa de 2750 × 1850) nem o sentido do veio; isso é do plano de corte e da verificação de fabricação, que apontam a peça. A lógica está em `editor::limites` (testável sem tela) e a recusa não muda o projeto. Mensagens: "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)." e "A profundidade de 20 mm é pequena demais: a medida mínima é 50 mm.".
- **Folga de encaixe da medida pela fita (decisão F9, do dono do produto).** A largura sugerida pela medida da fita entre duas paredes desconta uma folga configurável, `PadraoConstrutivo::folga_de_encaixe`, de **5 mm no total** (2000 medidos → móvel de 1995; `Sessao::largura_de_encaixe`). O campo é novo no padrão, com valor inicial ao ler um arquivo que não o tem, então não pede conversão própria: é da v5, e a conversão 4 → 5 só sobe o número (os exemplos v5 do pacote `modelo` e do pacote `arquivo` o trazem; os exemplos v3 e v4, que nunca se regravam, continuam abrindo). A medida da fita só vale como largura quando é **horizontal** (desnível em Z de até 0,05 mm) e **alinhada a X ou a Y** (desvio de até 0,05 mm no outro eixo da planta), de modo que o vão pode estar em qualquer parede; uma medida com desnível ou na diagonal da planta é ignorada.
- **Frente basculante não leva o aviso de porta larga.** O limite de 600 mm (padrão construtivo) é para porta de abrir, com dobradiças no lado vertical. A basculante é larga por natureza e o aéreo basculante de fábrica (800 mm) nasce sem aviso. A porta de abrir larga, o aéreo comum e o móvel livre (sem frente conhecida) continuam com o aviso.
- **Medida de chapa em número inteiro.** As medidas de chapa e de usinagem são inteiros em micrômetros. Posição e rotação no espaço continuam decimais.
- **Arredondamento na geração.** A receita já gera cada medida em múltiplo de 0,1 mm e joga a sobra da divisão num vão definido. Isto muda um ponto da especificação aprovada, que arredondava só na saída. O motivo está na seção Medidas.
- **Verificação em três níveis.** Erro impede a exportação para o corte, aviso pede confirmação, informação só aparece na lista.
- **Nada recalcula sozinho.** Quando uma versão nova do programa mudaria as chapas de um móvel, ele mostra a diferença e o usuário decide.
- **Materiais por planilha Excel** com três abas (chapas, fitas, ferragens), importada inteira ou recusada com a lista de erros por linha.

## Caminhos considerados

A caixa única configurável é a recomendada, porque balcão, aéreo e torre são a mesma caixa com medidas, base e frentes diferentes.

| Caminho | Como funciona | Ganho | Custo |
| --- | --- | --- | --- |
| Caixa única configurável (recomendado) | Um motor monta a caixa, divide o vão interno em quantas partes o usuário quiser e põe prateleiras, gavetas e portas em cada parte. Balcão, aéreo e torre são pontos de partida prontos | Qualquer combinação sai sem programação nova. O editor de receitas do futuro só grava o que este motor já entende | Mais trabalho de projeto no começo |
| Três receitas separadas | Cada tipo de armário é um programa próprio com sua lista de parâmetros | Primeiro armário na tela mais cedo | Cada modelo novo exige programador. Repete o limite das bibliotecas fechadas do Promob |
| Receitas em arquivo editável | O usuário escreve o armário num arquivo com fórmulas | Liberdade total desde o MVP | Exige linguagem de fórmulas, editor e mensagens de erro para leigo. Atrasa o MVP |

Descartado sem ir a card: o móvel só de chapas soltas, como no SketchUp com OpenCutList. Mudar a largura viraria retrabalho manual, e a especificação do modelo já prevê o móvel livre para as peças fora do padrão.

## Motor de caixa

A receita descreve o armário em três partes: a caixa, o interior e as frentes. O motor transforma essa descrição em chapas, ferragens e usinagens, sempre na mesma ordem.

- **Caixa.** Largura, altura, profundidade, materiais, tipo de tampo (inteiro, travessas ou sem tampo), tipo de base (pés, rodapé recuado ou direto no chão) e quais laterais ficam à vista.
- **Interior.** O vão interno é uma árvore. Cada vão fica livre ou é dividido na vertical ou na horizontal, e cada parte tem tamanho fixo em milímetros ou uma proporção da sobra. Um vão livre recebe prateleiras fixas, prateleiras reguláveis ou um gaveteiro.
- **Frentes.** Cada frente cobre um ou mais vãos: porta de abrir à esquerda ou à direita, par de portas, basculante (dobradiças em cima, com um pistão por lateral quando a frente aponta um item de pistão), frente fixa ou vão aberto. As frentes de gaveta vêm do gaveteiro.

Os pontos de partida são receitas prontas, quase todas a mesma receita-base com valores diferentes (os três primeiros do MVP; o gaveteiro, o balcão misto, o aéreo basculante, o nicho e o balcão de pia vieram depois). **As medidas e proporções de fábrica foram confirmadas pelo dono do produto em 2026-12-07 (decisão F5):** gaveteiro de 600 mm de largura, com as gavetas na proporção 1 : 1 : 2 (gavetão embaixo), e balcão misto de 1000 mm, metade porta e metade gavetas (50/50):

| Ponto de partida | Tampo | Base | Medidas iniciais (L × A × P, mm) |
| --- | --- | --- | --- |
| Balcão | Travessas, porque recebe tampo de pedra ou de MDF por cima | Pés com rodapé de encaixe | 800 × 720 × 560 |
| Aéreo | Inteiro | Sem base, preso na parede, base a 1500 mm do piso | 800 × 700 × 350 |
| Torre | Inteiro | Pés com rodapé de encaixe | 600 × 2100 × 560 |
| Balcão gaveteiro | Travessas | Pés com rodapé de encaixe | 600 × 720 × 560 |
| Balcão misto | Travessas | Pés com rodapé de encaixe | 1000 × 720 × 560 |
| Aéreo basculante | Inteiro | Sem base, preso na parede, com o topo a 2200 mm do piso | 800 × 350 × 350 |
| Nicho aberto | Inteiro | Sem base, preso na parede, base a 1500 mm do piso | 600 × 350 × 350 |
| Balcão de pia | Travessas | Pés com rodapé de encaixe | 800 × 720 × 560, sem fundo (decisão F4) |

Exemplo de um balcão de 1200 mm com gaveteiro de 400 mm à esquerda e duas portas à direita:

```
Caixa: balcão 1200 × 720 × 560, MDF branco 15 mm, fundo 6 mm
Interior (dividido na vertical):
  nó 1: fixo 400 mm     -> gaveteiro com 3 gavetas (frentes 140, 140, sobra)
  nó 2: sobra           -> 1 prateleira regulável
Frentes:
  nó 2: par de portas, sobreposição total, 2 dobradiças por porta
```

**Ordem do cálculo.** A ordem é fixa, para que o mesmo armário gere sempre as mesmas peças:

1. A receita gera as chapas da caixa, do interior e das frentes, cada uma com sua chave estável.
2. Os ajustes manuais de chapa são reaplicados (material, medida, fita, chapa suprimida).
3. As ferragens são colocadas pelas regras: junções da caixa, dobradiças, pistões, corrediças, suportes de prateleira, puxadores.
4. Os ajustes manuais de ferragem são reaplicados (posição, troca de item, remoção).
5. Cada ferragem gera as suas usinagens nas chapas que une.
6. As usinagens manuais do usuário são acrescentadas.
7. As verificações de fabricação rodam sobre o resultado.

**Chave estável.** Cada nó do interior e cada frente recebe um número que nunca é reaproveitado dentro do móvel. A chave de uma chapa é o nó, o papel e o índice, por exemplo `nó 2 / prateleira regulável / 1`. Inserir uma divisão nova não muda a chave das peças vizinhas, e os ajustes delas continuam valendo. As ferragens geradas têm chave pelo mesmo critério.

**Móvel livre.** No móvel sem receita o usuário aplica a ferragem entre duas chapas, e o programa calcula a área de contato pela geometria e usa as mesmas regras de furação.

## Receita, Ajuste e Papel

Estes três tipos completam o que a especificação do modelo deixou em aberto. O esboço abaixo é o ponto de partida dos programadores.

```rust
/// Medida de chapa: inteiro em micrômetros. Ver a seção Medidas.
pub struct Medida(i32);

pub struct Receita {
    pub motor: u32,                  // versão do motor que gerou as chapas gravadas
    pub caixa: Caixa,
    pub interior: Vao,
    pub frentes: Vec<Frente>,
    pub padrao: PadraoConstrutivo,   // cópia do padrão da empresa no momento da criação
    pub proximo_no: u32,             // contador; número de nó nunca é reaproveitado
}

pub struct Caixa {
    pub largura: Medida,
    pub altura: Medida,              // sem os pés ou o rodapé
    pub profundidade: Medida,        // sem a porta
    pub material_caixa: Id<Material>,
    pub material_fundo: Id<Material>,
    pub material_frente: Id<Material>,
    pub tampo: Tampo,                // Inteiro | Travessas { largura } | Nenhum
    pub base: Base,                  // Pes { altura } | Rodape { altura, recuo } | Chao | Suspenso
    pub lateral_a_vista: [bool; 2],  // esquerda, direita: define fita e tamponamento
}

pub struct Vao { pub no: u32, pub conteudo: Conteudo }

pub enum Conteudo {
    Livre(Vec<Item>),
    Dividido { sentido: Sentido, partes: Vec<(Tamanho, Vao)> },  // Vertical | Horizontal
}

pub enum Tamanho { Fixo(Medida), Proporcao(u16) }

pub enum Item {
    PrateleiraFixa { no: u32, altura: Tamanho },
    PrateleirasRegulaveis { no: u32, quantidade: u8, recuo: Medida },
    Gaveteiro { no: u32, frentes: Vec<Tamanho>, corredica: Id<ItemFerragem> },
}

pub struct Frente {
    pub no: u32,
    pub cobre: Vec<u32>,             // nós de vão cobertos por esta frente
    pub tipo: TipoFrente,            // Porta { lado } | ParDePortas | Basculante | Fixa | Aberto
    pub sobreposicao: Sobreposicao,  // Total | Meia | Embutida
    pub dobradica: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
    pub pistao: Option<Id<ItemFerragem>>,   // só a basculante usa; ausente no arquivo = sem pistão
}

/// Chave estável de uma chapa ou ferragem gerada.
pub struct Chave { pub no: u32, pub papel: Papel, pub indice: u16 }

pub struct Ajuste { pub alvo: Alvo, pub mudanca: Mudanca }

pub enum Alvo { Chapa(Chave), Ferragem(Chave) }

pub enum Mudanca {
    Material(Id<Material>),
    Veio(Veio),
    Fita { borda: Borda, fita: Option<Id<Material>> },
    Medida { campo: Campo, valor: Valor },   // Campo: Comprimento | Largura; Valor: Somar(Medida) | Fixar(Medida)
    Deslocar { dx: Medida, dy: Medida, dz: Medida },
    Suprimir,                                // a chapa ou ferragem deixa de ser gerada
    UsinagemExtra(Usinagem),
    TrocarItem(Id<ItemFerragem>),            // só ferragem
    Reposicionar(Medida),                    // só ferragem: posição ao longo da junção
    Nota(String),
}

pub enum Papel {
    LateralEsquerda, LateralDireita, Base, Tampo, TravessaFrontal, TravessaTraseira,
    Fundo, Divisoria, PrateleiraFixa, PrateleiraRegulavel,
    Porta, FrenteGaveta, FrenteFixa,
    LateralGaveta, ContrafrenteGaveta, TraseiraGaveta, FundoGaveta,
    Rodape, Tamponamento, Fechamento,
    Outro(String),                           // chapa manual com nome dado pelo usuário
}
```

- **O papel decide o comportamento padrão da chapa:** quais bordas levam fita, o sentido do veio, quais regras de furação se aplicam e o nome que sai na etiqueta e na lista de corte.
- **Ajuste de medida guarda a intenção.** "Somar 20 mm" continua valendo quando o armário muda de largura, e "fixar em 500 mm" trava a medida. O usuário escolhe entre os dois ao editar.
- **Ajuste órfão.** Quando a chave do alvo deixa de existir, o ajuste fica guardado, aparece na lista de verificações e volta a valer se a peça reaparecer.
- **Acréscimos à especificação do modelo.** `Face` passa a incluir as quatro bordas, para os furos horizontais de cavilha e minifix. Toda `Usinagem` ganha `origem` (ferragem, receita ou manual), e `Furo` ganha a marca de passante. A chapa gerada troca a chave de texto pela `Chave` acima.

## Regras de furação

Cada ferragem do catálogo aponta para um modelo de regra e traz as medidas que variam por marca. O programa traz nove modelos de regra (oito no MVP e o pistão, acrescentado depois), quase todos apoiados no Sistema 32 (linha de furos a 37 mm da borda, passo de 32 mm).

Os valores iniciais abaixo são os de uso corrente no mercado, escritos de memória nesta thread. Cada um precisa ser conferido com a ficha técnica do fabricante no cadastro da ferragem, antes do primeiro corte real.

| Modelo de regra | Onde fura | Valores iniciais (mm) | Quantidade e posição |
| --- | --- | --- | --- |
| Minifix 15 | Tambor na face interna da base, do tampo ou da prateleira fixa. Haste pela borda da mesma chapa. Pino na face da lateral | Tambor Ø15, centro a 34 da borda, profundidade conforme a espessura. Haste Ø8. Pino Ø5 × 11 no eixo da chapa que chega | 2 por junção até 400 de profundidade, 3 acima disso. Primeiro e último a 50 das bordas |
| Cavilha 8 × 30 | Borda de uma chapa e face da outra | Ø8, 20 de profundidade na borda e 11 na face | 1 ao lado de cada minifix, a 32 dele |
| Parafuso de montagem | Passante na face da lateral, guia na borda da outra chapa | Passante Ø7 com escareado. Guia Ø5 × 40 | Mesmas posições do minifix |
| Dobradiça de caneco 35 | Caneco na face interna da porta. Calço na lateral | Caneco Ø35 × 12,5, centro a 22,5 da borda da porta. Calço em 2 furos Ø5 × 12 a 37 da borda da lateral, separados por 32 | 2 até 900 de altura da porta, 3 até 1600, 4 até 2000, 5 acima. Extremas a 100 das pontas, as demais distribuídas por igual |
| Corrediça telescópica | Lateral da caixa e lateral da gaveta | Folga de 12,7 por lado. Furos Ø5 × 12 na linha de 37 da frente, no passo de 32 | Comprimento nominal: o maior de 250 a 600 (de 50 em 50) que cabe na profundidade interna menos 10 |
| Suporte de prateleira | Duas linhas de furos em cada lateral do vão | Ø5 × 10, a 37 da frente e a 37 do fundo, passo 32 | 3 furos acima e 3 abaixo da posição de cada prateleira |
| Pistão (frente basculante) | Dois furos de parafuso na face interna de cada lateral e dois na face interna da frente (um pistão por lateral) | **Proposta, a conferir com a ficha técnica do fabricante:** furos Ø3, 10 de profundidade na lateral e 8 na frente, dois furos a 32 um do outro na vertical. Fixação da lateral a 100 da face interna da frente, para dentro da caixa. Fixação da frente a 50 da borda lateral da frente. A fixação da lateral a 100 (`distancia_topo_lateral`) e a da frente a 100 (`distancia_topo_frente`) da borda de cima da frente (a das dobradiças); campos separados, com a mesma proposta de 100 | 1 por lateral; com as duas distâncias do topo iguais (padrão), na mesma altura nas duas peças. O motor procura a posição da frente (desvia das dobradiças e dos furos de junção) e a lateral a acompanha na diferença entre as distâncias |
| Puxador | Passante na porta ou na frente de gaveta | Ø5, entre-furos do cadastro (96, 128, 160, 192) | Posição pelo padrão construtivo: centralizado na gaveta, canto oposto à dobradiça na porta |
| Rasgo de fundo | Laterais, base e tampo | Largura do fundo mais 0,5. Profundidade 8. Recuo de 18 da traseira | Contínuo. Gerado pela receita, sem ferragem |

- **A regra enxerga a junção, não a peça.** Ela recebe as duas chapas, a área de contato e o padrão construtivo, e devolve as usinagens de cada uma. A mesma regra serve ao armário de receita e ao móvel livre.
- **Desvio de colisão.** Quando duas ferragens caem no mesmo lugar, a regra de menor prioridade desliza pelo passo de 32 mm. Ordem de prioridade: junção da caixa, dobradiça, pistão, corrediça, suporte de prateleira, puxador. O que não tiver solução vira erro de verificação. O pistão desliza na altura (as quatro furações juntas, no passo de 32 mm, para o meio da frente) quando cairia em cima de uma dobradiça ou sairia da peça; numa frente baixa demais ou numa caixa rasa demais para a fixação da lateral, ele não é colocado e o erro CH026 diz qual.
- **Dobradiça conforme a sobreposição.** Porta de sobreposição total, meia ou embutida muda o calço e a posição dele. O cadastro da dobradiça diz para qual sobreposição ela serve, e a verificação acusa a troca errada.
- **Furo de ferragem não se edita solto.** O usuário move ou troca a ferragem, e os furos acompanham. Isso já estava na especificação do modelo.
- **Regra nova sem versão nova do programa** só quando ela couber num dos modelos. Um modelo novo (por exemplo, corrediça oculta; o pistão foi o primeiro depois do MVP) é programação, e a lista de modelos cresce depois do MVP.

## Caixa da gaveta

Regra que o motor já segue, escrita aqui em 24/12/2026 (antes só existia no comentário do código). Todos os valores são **proposta de fábrica, a conferir com a marcenaria**, e a última coluna diz onde cada um se troca.

| Medida | Regra | Valor de fábrica | Onde se troca |
| --- | --- | --- | --- |
| Largura externa | Largura do vão menos a folga da corrediça dos dois lados | 12,7 mm por lado | Cadastro da corrediça |
| Comprimento (profundidade) | Igual ao comprimento nominal da corrediça: o maior de 250 a 600, de 50 em 50, que cabe entre onde a caixa começa (linha abaixo) e o fim da profundidade interna, menos a folga traseira | Folga traseira de 10 mm; faixa de 250 a 600 | Cadastro da corrediça |
| Onde começa | Com frente sobreposta, na borda da frente da caixa do móvel. Com frente embutida, logo atrás da frente, ou seja, a espessura dela para dentro, contada da borda da frente da caixa do móvel. Em vão recuado (frente por dentro), a posição conta do começo do interior recuado, não da borda da frente da caixa do móvel: a espessura da frente para dentro desse começo. O recuo frontal se soma a todos os casos | Recuo frontal zero | Só no gaveteiro |
| Borda de baixo | Acima da borda de baixo da frente, e nunca a menos que a folga do vão do piso do vão (vale a mais alta) | 20 mm acima da frente, folga do vão de 5 mm | Padrão construtivo ou gaveteiro |
| Borda de cima | Abaixo da borda de cima da frente, e nunca a menos que a folga do vão do teto do vão (vale a mais baixa) | 25 mm abaixo da frente, folga do vão de 5 mm | Padrão construtivo ou gaveteiro |
| Altura mínima da caixa | Menor que isso, a caixa não é gerada e sai erro | 60 mm | Padrão construtivo ou gaveteiro |

A altura da caixa vai da borda de baixo à de cima e **inclui o fundo**. O material da caixa e o do fundo podem ser trocados no gaveteiro (`material_caixa` e `material_fundo` em `ConstrucaoDoGaveteiro`, `crates/modelo/src/receita.rs`); sem troca, valem os do trecho. O motor recusa caixa de altura menor ou igual à espessura do fundo, e a gaveta não é gerada.

| Peça | Quantidade | Comprimento | Largura | Material |
| --- | --- | --- | --- | --- |
| Fundo | 1 | Largura externa | Comprimento da corrediça | O do fundo do móvel |
| Lateral | 2 | Comprimento da corrediça | Altura da caixa menos a espessura do fundo | O da caixa do móvel |
| Contrafrente | 1 | Largura externa menos duas espessuras da caixa | Altura da caixa menos a espessura do fundo | O da caixa do móvel |
| Traseira | 1 | Igual à contrafrente | Igual à contrafrente | O da caixa do móvel |

- O fundo é **pregado por baixo**: as laterais, a contrafrente e a traseira apoiam sobre ele. Não há rasgo.
- A contrafrente e a traseira ficam **entre** as laterais.
- Fita só na borda de cima das laterais, da contrafrente e da traseira. O fundo não leva fita.
- A união das peças da caixa (parafuso ou cola) não gera furo.
- **Corrediça:** uma de cada lado. A linha de furos fica a 22,5 mm da borda de baixo da **lateral da gaveta** (não do fundo), igual na lateral do móvel.

**Exemplo.** Frente sobreposta. Vão de 770 mm de largura, profundidade interna de 526 mm, frente de 140 mm de altura longe do piso e do teto do vão, caixa de 15 mm e fundo de 6 mm. Largura externa: 770 − 2 × 12,7 = 744,6 mm. Corrediça: cabe até 526 − 10 = 516, então 500 mm. Altura da caixa: 140 − 20 − 25 = 95 mm. Peças: fundo 744,6 × 500; laterais 500 × 89; contrafrente e traseira 714,6 × 89. Com a frente embutida de 18 mm, o mesmo vão só aceita 526 − 18 − 10 = 498, então corrediça de 450.

## Padrão construtivo e cadastro de materiais

O padrão construtivo é o jeito de montar da empresa, cadastrado uma vez e copiado para cada móvel. Mudar o padrão não altera móvel antigo, e cada valor pode ser trocado num móvel só.

| Item do padrão | Valor inicial | Origem |
| --- | --- | --- |
| Junção da caixa | Minifix + cavilha | Felipe, por card |
| Fundo | Encaixado em rasgo, recuo de 18 mm, 8 mm de profundidade (outras opções: sobreposto e sem fundo, a escolha por móvel) | Felipe, por card (medidas: proposta) |
| Montagem da caixa | Laterais inteiras, base e tampo entre elas | Proposta |
| Folga entre portas e nas bordas | 3 mm entre portas, 1,5 mm em cada borda externa | Proposta |
| Folga das gavetas | 3 mm entre frentes | Proposta |
| Recuo da prateleira | 20 mm da frente | Proposta |
| Base | Pés de 100 mm com rodapé de encaixe | Proposta |
| Folga de encaixe entre paredes | 5 mm no total, descontados da medida da fita | Dono do produto (F9) |
| Fita por papel | Frentes nas 4 bordas, caixa só na borda da frente, lateral à vista em 3 bordas | Proposta |
| Fita desconta da medida de corte | Sim, para fita de 1 mm ou mais | Proposta |

As linhas marcadas como proposta são valores de fábrica do programa. O Felipe ajusta no cadastro quando for usar, sem precisar decidir agora.

**Cadastro por planilha.** O catálogo da empresa entra por um arquivo Excel com três abas (e uma quarta, opcional, de códigos em outros sistemas). O código é a chave: importar de novo atualiza o item e sobe a revisão dele.

| Aba | Colunas |
| --- | --- |
| Chapas | código, nome, espessura (mm), comprimento e largura da chapa inteira (mm), tem veio (sim/não), refilo (mm), cor ou arquivo de textura, código no Marcenaria App |
| Fitas | código, nome, largura (mm), espessura (mm), cor ou arquivo de textura, código da chapa com que combina, código no Marcenaria App |
| Ferragens | código, nome, tipo, unidade, modelo de regra, medidas da regra que diferem do valor inicial, código no Marcenaria App |
| Códigos em outros sistemas (opcional) | tipo (chapa, fita ou ferragem; obrigatório só se o código existe em mais de um tipo), código do item, sistema, código no sistema |

- **Importação inteira ou nada.** Uma linha com erro recusa a planilha toda e mostra a lista de erros por linha e coluna.
- **Prévia antes de gravar.** O programa mostra o que entra, o que muda e o que some, e o usuário confirma.
- **Projeto antigo não muda.** Ele guarda a cópia do item com a revisão, como a especificação do modelo já define.
- **Modelo de planilha pronto.** O programa gera a planilha em branco com os cabeçalhos certos e uma linha de exemplo em cada aba.
- **Preço fica de fora.** A coluna de código no Marcenaria App é o que casa cada item com o preço das notas de compra.
- **Códigos em outros sistemas.** Cada central de corte ou sistema pode ter o seu código de um item. O sistema é escolhido na planilha: duas grafias da mesma chave (sem acento, sem maiúscula, espaços juntados; parênteses contam) são o mesmo sistema, e vale a grafia que o catálogo já usa. O código do Marcenaria App segue na coluna dele. Aba ausente mantém os códigos do catálogo atual, com aviso; aba presente é a fonte (vazia apaga). Código não sobe a revisão do item: só a medida e os outros campos sobem. No projeto aberto, o código novo chega à cópia do item pelo botão "Trazer códigos do catálogo", com a mesma medida, sem mudar revisão, conferência ou móvel.

## Verificações de fabricação

O programa confere o projeto a cada alteração e mostra os achados numa lista que leva até a peça. Erro impede a exportação para o corte. Aviso pede confirmação. É aqui que o produto passa do SketchUp, que não confere nada, e do Promob, que confere só o que vem da biblioteca dele.

| Verificação | Nível |
| --- | --- |
| Peça maior que a chapa inteira do material, contando o veio e o refilo | Erro |
| Furo ou rasgo que sai da peça, ou furo não passante que atravessa a espessura | Erro |
| Duas usinagens que se sobrepõem na mesma peça | Erro |
| Furo de borda em chapa fina demais para o diâmetro | Erro |
| Ferragem sem as duas chapas que ela une, ou com regra que não serve à espessura | Erro |
| Rasgo mais estreito que o fundo que entra nele | Erro |
| Dobradiça que não serve à sobreposição da porta | Erro |
| Corrediça mais comprida que a profundidade interna | Erro |
| Peça com medida zero, negativa ou menor que o mínimo que o fornecedor corta | Erro |
| Furo a menos de 8 mm da borda da peça | Aviso |
| Prateleira com vão livre acima do limite do material (proposta: 900 mm em 15 mm, 1000 mm em 18 mm) | Aviso |
| Porta com menos dobradiças que a tabela pede para a altura | Aviso |
| Porta de abrir mais larga que 600 mm (a frente basculante não conta) | Aviso |
| Frentes vizinhas com veio em sentidos diferentes | Aviso |
| Borda à vista sem fita | Aviso |
| Chapas do mesmo móvel que se atravessam | Aviso |
| Ajuste manual órfão | Aviso |
| Material ou ferragem do projeto com revisão antiga em relação ao catálogo | Informação |
| Móvel gerado por versão anterior do motor | Informação |

- **Cada achado tem código fixo, nível, as peças envolvidas e uma frase que diz o que fazer.** A interface seleciona a peça ao clicar no achado.
- **Aviso aceito fica registrado.** O usuário marca "ciente" e o aviso não volta enquanto a peça não mudar.
- **Os limites são do padrão construtivo.** Distância mínima da borda, vão máximo de prateleira e peça mínima são valores editáveis. A peça mínima depende do fornecedor de corte, que ainda não foi consultado.
- **A conferência roda só sobre o que mudou,** usando o registro de alterações da transação.

## Medidas

A medida de chapa e de usinagem é um número inteiro em micrômetros (milésimos de milímetro). No arquivo ela continua escrita em milímetros com casas decimais, para o Marcenaria App ler sem conversão.

- **Por que inteiro.** Duas peças de 716,5 mm são iguais de verdade, e a lista de corte agrupa peças iguais sem tolerância. Com número decimal, 716,4999999 e 716,5 viram duas linhas na lista.
- **Por que arredondar na geração.** Um vão de 800 mm dividido em 3 dá 266,666... mm. Arredondar só na saída daria três peças de 266,7 mm que somam 800,1 mm. A receita gera duas partes de 266,7 mm e a última de 266,6 mm, e a soma fecha em 800,0 mm.
- **Para onde vai a sobra.** Para a última parte da divisão. O usuário pode fixar a medida de qualquer parte e a sobra vai para as outras.
- **O que continua decimal.** Posição e rotação do móvel no ambiente, paredes, planta e geometria importada. A conversão acontece num só lugar, quando a chapa é posicionada no espaço.
- **Medida final e medida de corte.** A chapa guarda a medida final, com fita. A medida de corte é calculada na saída, descontando a fita conforme o padrão construtivo. A lista mostra as duas.
- **Convenção da chapa.** Origem no canto inferior esquerdo da face principal, X ao longo do comprimento, Y ao longo da largura. As bordas se chamam C1 e C2 (ao longo do comprimento) e L1 e L2 (ao longo da largura), como no OpenCutList.

**Pacote `chapas`.** Três funções puras, sem leitura de disco e sem interface: `gerar` (receita e catálogo do projeto entram, chapas, ferragens e usinagens saem), `aplicar_ferragem` (para o móvel livre) e `verificar` (projeto entra, lista de achados sai). Cada ponto de partida tem um teste com o resultado esperado gravado, e testes automáticos conferem em milhares de combinações que as partes somam o vão, que nenhum furo sai da peça e que o mesmo arquivo gera sempre o mesmo resultado.

## Fica para as próximas etapas

- **Fabricação e orçamento:** lista de corte no formato OpenCutList, etiquetas, DXF por peça com camadas de furação e plano de corte simples, tudo a partir das chapas definidas aqui.
- **Depois do MVP:** editor de receitas sobre o mesmo motor, corrediça oculta, porta de correr, canto em L, peças curvas e mais modelos de regra.
- **Vista 3D e interface:** como o usuário divide o vão, arrasta a dobradiça e vê a lista de verificações.
- **Conferir com ficha técnica:** as medidas das regras de furação, no cadastro de cada ferragem.
- **Pendências do Felipe:** quais marcas de ferragem usa, o tamanho mínimo de peça e o formato que o fornecedor de corte aceita, e o nome do produto.
