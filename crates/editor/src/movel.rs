//! Editar um móvel paramétrico: as mudanças que a pessoa faz nos painéis (medidas, materiais,
//! junção, fundo, vãos, frentes), como dados, e a leitura do que o painel mostra. **Sem tela.**
//!
//! Cada mudança é uma [`EdicaoDoMovel`] aplicada à receita ([`aplicar`]); quem aplica no
//! projeto, recalcula as chapas e põe tudo num passo só de desfazer é
//! [`Sessao::editar_movel`](crate::Sessao::editar_movel).
//!
//! Regras:
//!
//! - **Número de nó nunca é reaproveitado.** Vão ou frente nova pega `proximo_no`, que só
//!   cresce; um vão que sai leva o número embora (o ajuste manual dele fica órfão e a
//!   verificação avisa, como no resto do núcleo).
//! - **O que a receita não aceita, a edição recusa** com uma frase que diz o porquê, antes de
//!   mudar qualquer coisa. O que a receita aceita mas o motor não consegue gerar (uma medida
//!   que não cabe) o motor relata como pendência, sem estragar o móvel.
//! - A edição **não** valida o que a verificação de fabricação valida (vão de prateleira
//!   grande demais, porta larga demais...): isso aparece nos achados.

use std::fmt;

use chapas::{ErroAplicacao, Pendencia, ResumoGeracao};

use crate::edicao_movel::insercao::{
    ItensDoVao, conferir_contra_as_prateleiras, conferir_o_destino_dos_itens,
};
use modelo::{
    Ajuste, Alvo, Arremate, Base, Caixa, Campo, Canto, Chave, ConstrucaoDoGaveteiro, Conteudo,
    FolhasDeCorrer, Frente, Fundo, Id, Item, ItemFerragem, JuncaoCaixa, Lado, LadoDoArremate,
    LadoDoTamponamento, LadoPorta, Material, Medida, Movel, Mudanca, PROFUNDIDADE_MAXIMA_VAOS,
    Parte, Passa, Projeto, Receita, RegraFuracao, Sentido, Sobreposicao, Tamanho, Tampo,
    Tamponamento, TipoDeCanto, TipoFerragemDeCanto, TipoFrente, Trecho, Vao,
    motivo_de_canto_invalido, nome_do_trecho,
};

/// Quantas partes uma divisão de vão pode ter (de 2 até este número).
pub const MAXIMO_DE_PARTES: u8 = 12;

/// Qual das três chapas do móvel troca de material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PapelDoMaterial {
    /// Laterais, base, tampo, prateleiras e o resto da caixa.
    Caixa,
    Fundo,
    /// Portas e frentes de gaveta.
    Frente,
}

/// Qual das fitas do móvel troca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PapelDaFita {
    Caixa,
    Frente,
}

/// A mudança numa frente que já existe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlteracaoDeFrente {
    /// Trocar para um tipo que não é o basculante tira o pistão da frente (no mesmo passo).
    /// Trocar **para** `Correr` cria as folhas (`padrao.correr.folhas_padrao`, proporcionais) e
    /// tira a dobradiça e o pistão; a sessão acrescenta o trilho e as roldanas (os primeiros do
    /// catálogo do projeto com a regra certa). Trocar **de** `Correr` para outro tipo tira as
    /// folhas.
    Tipo(TipoFrente),
    Sobreposicao(Sobreposicao),
    Dobradica(Option<Id<ItemFerragem>>),
    Puxador(Option<Id<ItemFerragem>>),
    /// O pistão (articulador) da frente basculante: um em cada lateral.
    Pistao(Option<Id<ItemFerragem>>),
}

/// Um campo do cabideiro de um vão (ver [`EdicaoDoMovel::CampoDoCabideiro`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CampoDoCabideiro {
    /// O tubo (um item de tubo de cabideiro do projeto).
    Tubo(Id<ItemFerragem>),
    /// O suporte (`None` = sem suporte).
    Suporte(Option<Id<ItemFerragem>>),
    /// A distância do eixo do tubo até a face de baixo da peça de cima (`None` = a da regra).
    DistanciaDoTopo(Option<Medida>),
}

/// Uma mudança que a pessoa pede ao móvel.
#[derive(Clone, Debug, PartialEq)]
pub enum EdicaoDoMovel {
    /// O nome do móvel (vale também para móvel livre).
    Nome(String),
    /// Largura, altura e profundidade **da caixa** do trecho `trecho` (0 = "A"); o que vem `None`
    /// não muda. A `altura` aqui é `Caixa::altura`, **sem os pés ou o rodapé**; para a altura
    /// total, que é o que a pessoa digita (decisão F7), use [`EdicaoDoMovel::AlturaTotal`].
    Dimensoes {
        trecho: usize,
        largura: Option<Medida>,
        altura: Option<Medida>,
        profundidade: Option<Medida>,
    },
    /// A altura **total** do móvel, do piso ao topo, com os pés ou o rodapé da base (decisão F7
    /// do dono do produto): a caixa fica com ela menos a altura da base de agora
    /// ([`altura_dos_pes`]). Suspenso e no chão não têm pés, e a caixa fica com a altura
    /// inteira. É a convenção da inserção e do painel do móvel: 870 com pés de 100 dão uma
    /// caixa de 770 e o topo a 870 do piso.
    AlturaTotal {
        trecho: usize,
        altura: Medida,
    },
    Material {
        trecho: usize,
        papel: PapelDoMaterial,
        material: Id<Material>,
    },
    Fita {
        trecho: usize,
        papel: PapelDaFita,
        material: Option<Id<Material>>,
    },
    Tampo {
        trecho: usize,
        tampo: Tampo,
    },
    Base {
        trecho: usize,
        base: Base,
    },
    /// Lateral à vista (esquerda, direita): muda a fita e o tamponamento.
    LateralAVista {
        trecho: usize,
        esquerda: bool,
        direita: bool,
    },
    /// Põe, troca (`Some`) ou tira (`None`) o tamponamento do lado `lado` do trecho `trecho`. Um
    /// passo de desfazer ("Mudar tamponamento de"). A validação do modelo recusa o lado de canto
    /// e o inferior fora de móvel suspenso ([`ErroEdicao::Projeto`]).
    Tamponamento {
        trecho: usize,
        lado: LadoDoTamponamento,
        tamponamento: Option<Tamponamento>,
    },
    /// O material e o avanço do tamponamento que valem para **todos** os lados marcados do
    /// trecho, num passo só (`material` `None` = o da frente; `avanco_frontal` `None` = o padrão).
    /// Sem lado marcado, é recusada ([`ErroEdicao::SemAlvo`]).
    TamponamentoDoTrecho {
        trecho: usize,
        material: Option<Id<Material>>,
        avanco_frontal: Option<Medida>,
    },
    /// Põe, troca (`Some`) ou tira (`None`) o arremate do lado `lado` do trecho `trecho`. Um passo
    /// de desfazer ("Mudar arremate de"). A validação do modelo recusa o lado que encosta no canto
    /// e o superior de quem passa num canto, quando o que para nele é mais alto
    /// ([`ErroEdicao::Projeto`]).
    Arremate {
        trecho: usize,
        lado: LadoDoArremate,
        arremate: Option<Arremate>,
    },
    /// A sobra, o retorno e o material do arremate que valem para **todos** os lados marcados do
    /// trecho, num passo só (`None` = o padrão ou o da frente). A folga de cada lado não muda.
    /// Sem lado marcado, é recusada ([`ErroEdicao::SemAlvo`]).
    ArremateDoTrecho {
        trecho: usize,
        material: Option<Id<Material>>,
        sobra: Option<Medida>,
        retorno: Option<Medida>,
    },
    /// Como as peças da caixa se unem (a cópia do padrão que o móvel guarda).
    Juncao(JuncaoCaixa),
    /// Como o fundo se fixa (a cópia do padrão que o móvel guarda).
    Fundo(Fundo),
    /// Troca **todos** os cantos da receita de uma vez (F2b): a virada, quem passa e a régua. Um
    /// passo só de desfazer ("Mudar canto de ..."), para o U trocar as duas viradas juntas sem
    /// passar por um estado inválido. Recusa, sem mudar nada, o que
    /// [`modelo::motivo_de_canto_invalido`] recusa e o móvel de um trecho (ver
    /// [`ErroEdicao::Canto`]). Cego e aberto são aceitos (F2c-1); trocar um pelo outro é um passo
    /// só de desfazer.
    Cantos(Vec<Canto>),
    /// Divide um vão livre em `partes` partes iguais. Os itens do vão ficam na primeira parte.
    DividirVao {
        no: u32,
        sentido: Sentido,
        partes: u8,
    },
    /// Divide um vão livre em **duas** partes numa posição dada (a divisória feita pela
    /// elevação): `parte_fixa` é a medida **livre** (sem contar a chapa da divisória) da parte
    /// de baixo na divisão horizontal ou da esquerda na vertical, que vira `Tamanho::Fixo`; a
    /// outra parte é `Tamanho::Proporcao(1)` e fica com o resto. Na vertical a fixa é a
    /// primeira parte (esquerda); na horizontal, a última (as partes da horizontal vão de cima
    /// para baixo). A medida é arredondada a 0,1 mm (a do motor). A sessão recusa a posição que
    /// não deixa o mínimo ([`crate::edicao_movel::insercao::FOLGA_MINIMA`]) dos dois lados da
    /// chapa.
    ///
    /// **Os itens do vão não mudam de lugar sem aviso** (diferente de
    /// [`EdicaoDoMovel::DividirVao`], que põe tudo na primeira parte): vão com gaveteiro é
    /// recusado; na vertical os itens ficam na parte da esquerda, na mesma altura; na
    /// horizontal cada prateleira fixa vai para a parte onde está, com a altura refeita para
    /// continuar na mesma posição absoluta (e a divisória que a cortaria ou chegaria a menos de
    /// 10 mm dela é recusada), e as reguláveis vão para a parte de baixo. A parte que recebe
    /// os itens precisa comportá-los: na vertical, 50 mm de largura (a medida mínima) se o vão
    /// tem algum item; na horizontal, as reguláveis precisam de 10 mm em cada espaço entre elas
    /// e as chapas (ver [`crate::edicao_movel::insercao::conferir_o_destino_dos_itens`]); se
    /// não, a edição é recusada e nada muda.
    DividirVaoEm {
        no: u32,
        sentido: Sentido,
        parte_fixa: Medida,
    },
    /// Desfaz a divisão: o vão volta a ser um só e os vãos de dentro (com os itens deles)
    /// saem. As frentes que cobriam partes passam a cobrir o vão inteiro.
    JuntarVao {
        no: u32,
    },
    /// Todas as partes da divisão que tem o vão `no` como parte passam a `Tamanho::Proporcao(1)`
    /// (largura ou altura iguais). O vão que não é parte de uma divisão (o vão inteiro da
    /// caixa) é recusado: [`ErroEdicao::SemDivisao`].
    DistribuirIgual {
        no: u32,
    },
    /// Divide os vãos largos do móvel (os de [`crate::vaos_largos`]) com divisórias verticais, até
    /// nenhum gerar PrateleiraComVaoGrande nem PortaLarga. Sem dados: quem escolhe os vãos e
    /// quantas partes é a sessão, com o motor. Um passo só de desfazer.
    DividirVaosLargos,
    /// O tamanho de uma parte (o `no` é o do vão da parte).
    TamanhoDaParte {
        no: u32,
        tamanho: Tamanho,
    },
    /// Prateleiras reguláveis do vão livre; `0` tira as prateleiras.
    Prateleiras {
        no: u32,
        quantidade: u8,
    },
    /// Um gaveteiro no vão livre vazio, com `gavetas` frentes de tamanho igual.
    AdicionarGaveteiro {
        no: u32,
        gavetas: u8,
        corredica: Id<ItemFerragem>,
        puxador: Option<Id<ItemFerragem>>,
    },
    /// Põe um cabideiro no vão livre `no`, que tem de estar vazio: o tubo (`tubo`), o suporte
    /// (`None` = o tubo sem suporte; o motor avisa) e a distância do topo (`None` = a da regra
    /// do tubo). Tirar é [`EdicaoDoMovel::RemoverItem`] com o nó do cabideiro.
    PorCabideiro {
        no: u32,
        tubo: Id<ItemFerragem>,
        suporte: Option<Id<ItemFerragem>>,
        distancia_topo: Option<Medida>,
    },
    /// Muda um campo do cabideiro que o vão livre `no` tem (ver [`CampoDoCabideiro`]).
    CampoDoCabideiro {
        no: u32,
        campo: CampoDoCabideiro,
    },
    /// Uma prateleira fixa no vão livre `no`. `altura` é o **vão livre embaixo** dela (decisão
    /// F6 do dono do produto): do piso do vão até a **face de baixo** da prateleira, de modo
    /// que 300 deixa exatamente 300 mm livres, qualquer que seja a espessura da chapa. A
    /// receita guarda a face de cima (`Item::PrateleiraFixa`, que é como o motor posiciona a
    /// peça), então a edição soma a espessura da chapa da caixa; ver [`aplicar`] e
    /// [`vao_livre_embaixo`]. Vão com prateleiras reguláveis ou gaveteiro recusa: o motor não
    /// gera a mistura.
    PrateleiraFixa {
        no: u32,
        altura: Medida,
    },
    /// A altura da frente de gaveta de número `indice` (de cima para baixo, desde 0) do
    /// gaveteiro `item`, que está no vão livre `vao`. `altura` é a altura **da frente**, em
    /// mm (`Tamanho::Fixo`) ou em partes do que sobra (`Tamanho::Proporcao`). A sessão recusa
    /// a combinação que não cabe no vão ou em que a medida fixa não sairia como digitada.
    AlturaFrenteGaveta {
        vao: u32,
        item: u32,
        indice: usize,
        altura: Tamanho,
    },
    /// Troca as medidas de construção do gaveteiro de nó `item` (em qualquer vão livre do
    /// móvel) pelas de `construcao`, **inteiras**: o que é `None` volta a seguir o padrão do
    /// móvel. Quem monta o pedido a partir de um campo é o painel do gaveteiro
    /// ([`crate::gaveteiro`]). A sessão recusa a medida fora da faixa (negativa, acima de
    /// [`modelo::MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO`], altura mínima zero), o material que
    /// não é chapa e a combinação que faria uma gaveta que hoje sai deixar de sair
    /// ([`ErroEdicao::GaveteiroNaoCabe`]).
    ConstrucaoDoGaveteiro {
        item: u32,
        construcao: ConstrucaoDoGaveteiro,
    },
    /// Muda a quantidade de gavetas do gaveteiro `item` (1 a 12, o mesmo limite de
    /// [`EdicaoDoMovel::AdicionarGaveteiro`]): as frentes viram **proporções iguais** (as alturas
    /// que a pessoa tinha pedido se perdem), e as medidas de construção, a corrediça e o puxador
    /// ficam. A sessão recusa a quantidade que não cabe no vão
    /// ([`ErroEdicao::GaveteiroNaoCabe`]).
    QuantidadeDeGavetas {
        item: u32,
        gavetas: u8,
    },
    /// Troca a corrediça do gaveteiro `item` por outra do projeto. A sessão recusa o item que
    /// não é corrediça telescópica ou que não existe, e a que não cabe nas gavetas
    /// ([`ErroEdicao::GaveteiroNaoCabe`]).
    CorredicaDoGaveteiro {
        item: u32,
        corredica: Id<ItemFerragem>,
    },
    /// Troca o puxador das frentes de gaveta do gaveteiro `item` (`None` = sem puxador). A
    /// sessão recusa o item que não é puxador ou que não existe.
    PuxadorDoGaveteiro {
        item: u32,
        puxador: Option<Id<ItemFerragem>>,
    },
    /// Troca as folhas da frente de correr de nó `frente` (a quantidade, as larguras, o trilho e
    /// as roldanas) pelas de `folhas`, **inteiras**, num passo só. A sessão recusa, sem mudar
    /// nada, a frente que não é de correr, de 2 a 6 folhas, o item de trilho que não existe ou
    /// não tem regra de trilho, o de roldanas que não existe ou não é sem usinagem, e a
    /// combinação que faz surgir uma pendência nova dessa frente (folha estreita demais, largura
    /// fixa que não cabe...; [`ErroEdicao::PortasDeCorrer`]).
    FolhasDeCorrer {
        frente: u32,
        folhas: FolhasDeCorrer,
    },
    /// Tira um item (prateleiras ou gaveteiro) pelo número de nó dele.
    RemoverItem {
        no: u32,
    },
    /// Uma frente nova sobre os vãos dados.
    AdicionarFrente {
        cobre: Vec<u32>,
        tipo: TipoFrente,
        dobradica: Option<Id<ItemFerragem>>,
        puxador: Option<Id<ItemFerragem>>,
    },
    RemoverFrente {
        no: u32,
    },
    Frente {
        no: u32,
        alteracao: AlteracaoDeFrente,
    },
    /// Várias edições **num passo só** de desfazer, na ordem dada (a ação da elevação sobre
    /// vários vãos escolhidos): se qualquer uma for recusada, nenhuma vale e o projeto fica
    /// como estava. Lote vazio é recusado.
    Lote(Vec<EdicaoDoMovel>),
    /// Não muda a receita: só recalcula as chapas e as ferragens com o motor de agora (para o
    /// móvel gerado por uma versão anterior do motor). Os ajustes manuais são preservados.
    Recalcular,
    /// **Painel da peça.** Troca, nos ajustes do móvel, os da chapa `alvo` cuja
    /// [`NaturezaDeAjuste`] está em `naturezas` pelos `novos` (nunca empilha: um material, um
    /// por campo de medida, um deslocamento). `novos` vazio só tira. Os ajustes de outra
    /// natureza (fita, nota, usinagem, veio, medida no outro campo) ficam como estão. Cada
    /// mudança nova precisa ser de uma natureza listada, e no máximo uma por natureza; o
    /// material precisa ser uma chapa do projeto. Não muda a receita.
    AjustesDaPeca {
        alvo: Chave,
        naturezas: Vec<NaturezaDeAjuste>,
        novos: Vec<Mudanca>,
    },
    /// Tira ajustes da chapa `alvo` pela posição deles em `Movel::ajustes`, cada uma com o
    /// ajuste que a pessoa viu nela (`esperados`). Se a posição já não tem **exatamente** esse
    /// ajuste (a lista mudou), recusa sem mudar nada. `deixar`, se há, é um deslocamento
    /// gravado no lugar do primeiro ajuste tirado (o que a linha desfeita não descrevia); só
    /// aceita `Mudanca::Deslocar`, qualquer outra mudança é recusada.
    RemoverAjustes {
        alvo: Chave,
        esperados: Vec<(usize, Ajuste)>,
        deixar: Option<Mudanca>,
    },
    /// "Voltar ao calculado": tira **todos** os ajustes da chapa `alvo`.
    RemoverAjustesDaPeca {
        alvo: Chave,
    },
    /// Apaga os ajustes cujo alvo o motor não gera mais (órfãos). Sem órfãos, recusa.
    RemoverAjustesOrfaos,
    /// Várias edições de ajuste **num passo só** de desfazer (aplicar às selecionadas): só
    /// [`EdicaoDoMovel::AjustesDaPeca`] e [`EdicaoDoMovel::RemoverAjustesDaPeca`] (as que não
    /// dependem de posição na lista), tudo ou nada. É o análogo do [`EdicaoDoMovel::Lote`] para
    /// ajustes: os dois não se misturam.
    LoteDeAjustes(Vec<EdicaoDoMovel>),
}

/// A natureza de um ajuste que o painel da peça gerencia: o que o painel troca em vez de
/// empilhar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NaturezaDeAjuste {
    Material,
    /// A medida de um dos campos (um `Mudanca::Medida`, `Somar` ou `Fixar`).
    Medida(Campo),
    Deslocar,
}

impl NaturezaDeAjuste {
    /// A natureza da mudança, se for uma das que o painel gerencia.
    pub fn da_mudanca(m: &Mudanca) -> Option<Self> {
        match m {
            Mudanca::Material(_) => Some(NaturezaDeAjuste::Material),
            Mudanca::Medida { campo, .. } => Some(NaturezaDeAjuste::Medida(*campo)),
            Mudanca::Deslocar { .. } => Some(NaturezaDeAjuste::Deslocar),
            _ => None,
        }
    }
}

impl EdicaoDoMovel {
    /// É uma edição de vão, das que o [`EdicaoDoMovel::Lote`] aceita? As outras (a caixa, o
    /// nome, os materiais, as frentes, o gaveteiro, outro lote) têm conferências que olham só
    /// a edição de cima (os limites da caixa, o gaveteiro que não cabe); dentro de um lote elas
    /// seriam puladas, então o lote as recusa ([`ErroEdicao::LoteSoDeVaos`]).
    pub fn e_de_vao(&self) -> bool {
        matches!(
            self,
            EdicaoDoMovel::DividirVao { .. }
                | EdicaoDoMovel::DividirVaoEm { .. }
                | EdicaoDoMovel::JuntarVao { .. }
                | EdicaoDoMovel::DistribuirIgual { .. }
                | EdicaoDoMovel::TamanhoDaParte { .. }
                | EdicaoDoMovel::Prateleiras { .. }
                | EdicaoDoMovel::PrateleiraFixa { .. }
                | EdicaoDoMovel::RemoverItem { .. }
                | EdicaoDoMovel::PorCabideiro { .. }
                | EdicaoDoMovel::CampoDoCabideiro { .. }
        )
    }

    /// Por que o lote não é aceito (a primeira edição dele que não é de vão; outro lote tem
    /// frase própria). `None` se não é lote ou se todas são de vão.
    pub fn recusa_do_lote(&self) -> Option<ErroEdicao> {
        let EdicaoDoMovel::Lote(edicoes) = self else {
            return None;
        };
        let (i, e) = edicoes.iter().enumerate().find(|(_, e)| !e.e_de_vao())?;
        let posicao = i + 1;
        Some(if matches!(e, EdicaoDoMovel::Lote(_)) {
            ErroEdicao::LoteDentroDeLote { posicao }
        } else {
            ErroEdicao::LoteSoDeVaos { posicao }
        })
    }

    /// É uma edição dos ajustes manuais do móvel (painel da peça)? Não toca na receita.
    pub fn e_de_ajuste(&self) -> bool {
        matches!(
            self,
            EdicaoDoMovel::AjustesDaPeca { .. }
                | EdicaoDoMovel::RemoverAjustes { .. }
                | EdicaoDoMovel::RemoverAjustesDaPeca { .. }
                | EdicaoDoMovel::RemoverAjustesOrfaos
                | EdicaoDoMovel::LoteDeAjustes(_)
        )
    }

    /// Por que o [`EdicaoDoMovel::LoteDeAjustes`] não é aceito (a primeira edição dele que não
    /// é `AjustesDaPeca` nem `RemoverAjustesDaPeca`). `None` se não é lote de ajustes ou se
    /// todas servem.
    pub fn recusa_do_lote_de_ajustes(&self) -> Option<ErroEdicao> {
        let EdicaoDoMovel::LoteDeAjustes(edicoes) = self else {
            return None;
        };
        edicoes
            .iter()
            .position(|e| {
                !matches!(
                    e,
                    EdicaoDoMovel::AjustesDaPeca { .. }
                        | EdicaoDoMovel::RemoverAjustesDaPeca { .. }
                )
            })
            .map(|i| ErroEdicao::LoteDeAjustesSo { posicao: i + 1 })
    }

    /// Nome do passo no desfazer ("Mudar largura de Balcão").
    pub fn nome_do_passo(&self, movel: &str) -> String {
        let o_que = match self {
            EdicaoDoMovel::Nome(_) => "Renomear",
            EdicaoDoMovel::Dimensoes { .. } | EdicaoDoMovel::AlturaTotal { .. } => {
                "Mudar medidas de"
            }
            EdicaoDoMovel::Material { .. } | EdicaoDoMovel::Fita { .. } => "Mudar material de",
            EdicaoDoMovel::Tampo { .. } => "Mudar tampo de",
            EdicaoDoMovel::Base { .. } => "Mudar base de",
            EdicaoDoMovel::LateralAVista { .. } => "Mudar lateral à vista de",
            EdicaoDoMovel::Tamponamento { .. } | EdicaoDoMovel::TamponamentoDoTrecho { .. } => {
                "Mudar tamponamento de"
            }
            EdicaoDoMovel::Arremate { .. } | EdicaoDoMovel::ArremateDoTrecho { .. } => {
                "Mudar arremate de"
            }
            EdicaoDoMovel::Juncao(_) => "Mudar junção de",
            EdicaoDoMovel::Fundo(_) => "Mudar fundo de",
            EdicaoDoMovel::Cantos(_) => "Mudar canto de",
            EdicaoDoMovel::DividirVao { .. } | EdicaoDoMovel::DividirVaoEm { .. } => {
                "Dividir vão de"
            }
            EdicaoDoMovel::JuntarVao { .. } => "Juntar vão de",
            EdicaoDoMovel::DistribuirIgual { .. } => "Distribuir partes iguais em",
            EdicaoDoMovel::DividirVaosLargos => "Dividir vãos largos de",
            EdicaoDoMovel::Lote(edicoes) => {
                let n = edicoes.len();
                return format!(
                    "Mudar {n} {} de {movel}",
                    if n == 1 { "vão" } else { "vãos" }
                );
            }
            EdicaoDoMovel::TamanhoDaParte { .. } => "Mudar divisão de",
            EdicaoDoMovel::Prateleiras { .. } => "Mudar prateleiras de",
            EdicaoDoMovel::AdicionarGaveteiro { .. } => "Pôr gaveteiro em",
            EdicaoDoMovel::PrateleiraFixa { .. } => "Pôr prateleira fixa em",
            EdicaoDoMovel::AlturaFrenteGaveta { .. } => "Mudar frente de gaveta em",
            EdicaoDoMovel::ConstrucaoDoGaveteiro { .. } => "Mudar medidas da gaveta em",
            EdicaoDoMovel::QuantidadeDeGavetas { .. } => "Mudar quantidade de gavetas em",
            EdicaoDoMovel::CorredicaDoGaveteiro { .. } => "Trocar corrediça da gaveta em",
            EdicaoDoMovel::PuxadorDoGaveteiro { .. } => "Trocar puxador da gaveta em",
            EdicaoDoMovel::FolhasDeCorrer { .. } => "Mudar portas de correr de",
            EdicaoDoMovel::RemoverItem { .. } => "Tirar item de",
            EdicaoDoMovel::PorCabideiro { .. } => "Pôr cabideiro em",
            EdicaoDoMovel::CampoDoCabideiro { .. } => "Mudar cabideiro de",
            EdicaoDoMovel::AdicionarFrente { .. } => "Pôr frente em",
            EdicaoDoMovel::RemoverFrente { .. } => "Tirar frente de",
            EdicaoDoMovel::Frente { .. } => "Mudar frente de",
            EdicaoDoMovel::Recalcular => "Recalcular",
            EdicaoDoMovel::AjustesDaPeca { .. } => "Ajustar peça de",
            EdicaoDoMovel::RemoverAjustes { .. } => "Desfazer ajuste de",
            EdicaoDoMovel::RemoverAjustesDaPeca { .. } => "Voltar peça ao calculado em",
            EdicaoDoMovel::RemoverAjustesOrfaos => "Apagar ajustes órfãos de",
            EdicaoDoMovel::LoteDeAjustes(edicoes) => {
                let n = edicoes.len();
                let pecas = if n == 1 { "peça" } else { "peças" };
                // O nome diz o que o lote fez: voltar ao calculado, trocar material, mudar
                // medidas; o resto, "Ajustar".
                let so_remove = edicoes
                    .iter()
                    .all(|e| matches!(e, EdicaoDoMovel::RemoverAjustesDaPeca { .. }));
                let de_ajustes = |pred: fn(&NaturezaDeAjuste) -> bool| {
                    edicoes.iter().all(|e| {
                        matches!(e, EdicaoDoMovel::AjustesDaPeca { naturezas, .. }
                            if naturezas.iter().all(pred))
                    })
                };
                return if so_remove {
                    format!("Voltar {n} {pecas} ao calculado em {movel}")
                } else if de_ajustes(|n| matches!(n, NaturezaDeAjuste::Material)) {
                    format!("Mudar material de {n} {pecas} de {movel}")
                } else if de_ajustes(|n| !matches!(n, NaturezaDeAjuste::Material)) {
                    format!("Mudar medidas de {n} {pecas} de {movel}")
                } else {
                    format!("Ajustar {n} {pecas} de {movel}")
                };
            }
        };
        format!("{o_que} {movel}")
    }
}

/// Por que a edição não foi feita. O projeto **não** mudou.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroEdicao {
    SomenteLeitura,
    MovelInexistente,
    /// O móvel não tem receita (é livre): não há o que editar nos painéis.
    MovelLivre,
    /// O móvel não tem o trecho de posição pedida.
    TrechoInexistente(usize),
    /// A frente pediu vãos de trechos diferentes (uma frente só cobre vãos do próprio trecho).
    FrenteDeVariosTrechos,
    VaoInexistente(u32),
    ItemInexistente(u32),
    FrenteInexistente(u32),
    /// O vão já está dividido; a edição pede um vão livre.
    VaoDividido(u32),
    /// O vão não está dividido.
    VaoNaoDividido(u32),
    /// O vão não é parte de uma divisão (é o vão inteiro da caixa): não há partes para
    /// distribuir.
    SemDivisao(u32),
    /// O vão tem itens e a edição pede um vão sem eles (ou o contrário).
    VaoOcupado {
        no: u32,
        motivo: &'static str,
    },
    PartesInvalidas(u8),
    ProfundidadeMaxima,
    /// Medida zero, negativa ou que não se representa.
    MedidaInvalida(&'static str),
    GavetasInvalidas(u8),
    /// O gaveteiro não tem a gaveta de número `indice + 1`.
    GavetaInexistente(usize),
    /// A edição deixaria o gaveteiro sem gerar as frentes ou as caixas das gavetas, ou com
    /// uma medida diferente da pedida. A frase diz o porquê.
    GaveteiroNaoCabe(String),
    /// A edição do cabideiro não vale (o vão não tem cabideiro, o tubo não serve, ou a
    /// edição deixaria uma pendência nova do motor). A frase diz o porquê.
    Cabideiro(String),
    /// O tamponamento não pode ser marcado no lado pedido (lado de canto, inferior fora de móvel
    /// suspenso). A frase diz o porquê; é a mesma que a tela mostra antes de tentar.
    Tamponamento(String),
    /// O arremate não pode ser marcado no lado pedido (lado que encosta no canto, superior de quem
    /// passa num canto com o que para mais alto). A frase diz o porquê; é a de `recusa_do_arremate`.
    Arremate(String),
    /// A edição das portas de correr não vale (a frente não é de correr, quantidade de folhas
    /// fora do limite, trilho ou roldanas que não servem) ou faria a frente sair pior (folha
    /// estreita demais, largura fixa que não cabe). A frase diz o porquê.
    PortasDeCorrer(String),
    FrenteSemVao,
    /// A medida passa do que o programa aceita para a caixa (decisão F8: no mínimo 50 mm e no
    /// máximo o tamanho da chapa; ver [`crate::limites`]) ou, na elevação, a posição de uma
    /// divisória ou prateleira não deixa folga para a chapa. A frase diz qual medida e o limite.
    ForaDosLimites(String),
    /// O lote só aceita edições de vão (dividir, distribuir, prateleira fixa...); a de posição
    /// `posicao` (a partir de 1) é de outra coisa (a caixa, o nome, um lote dentro de outro).
    /// As conferências de cada tipo de edição (limites da caixa, gaveteiro) só olham a edição
    /// de cima, então o lote não é um caminho para pulá-las.
    LoteSoDeVaos {
        posicao: usize,
    },
    /// A edição de posição `posicao` (a partir de 1) do lote é outro lote.
    LoteDentroDeLote {
        posicao: usize,
    },
    /// O lote de ajustes só aceita edições de ajuste de peça (`AjustesDaPeca` e
    /// `RemoverAjustesDaPeca`); a de posição `posicao` (a partir de 1) é de outra coisa.
    LoteDeAjustesSo {
        posicao: usize,
    },
    /// As medidas de construção do gaveteiro não valem (negativa, acima do máximo, altura mínima
    /// zero, material que não é chapa). A frase diz qual e o porquê.
    ConstrucaoInvalida(String),
    /// A edição do canto não vale (quantidade de cantos, passa ou virada que a receita não
    /// aceita, régua fora da faixa, móvel de um trecho). A frase diz o porquê.
    Canto(String),
    /// O encaixe no canto de parede não vale (o ambiente não tem canto, o encaixe pedido não
    /// existe). A frase diz o porquê.
    Encaixe(String),
    /// O ambiente pedido para o móvel não existe no projeto.
    AmbienteInexistente,
    /// O painel da peça recusou o pedido: a frase diz o porquê (peça sem profundidade, recuo
    /// que sai da caixa, material que não é chapa, ajuste que já não está lá...).
    DaPeca(String),
    /// O texto digitado num campo da elevação não é uma medida (ver [`crate::ler_medida`]).
    MedidaDigitada(crate::ErroMedida),
    /// A ação da elevação não tem a que se aplicar (nenhum vão escolhido, nenhuma medida). A
    /// frase diz o que falta.
    SemAlvo(&'static str),
    /// O pedido não bate com o catálogo da empresa (código que não existe, tipo errado).
    Catalogo(String),
    /// O item do acervo não pôde ser usado (não está instalado, não existe, ou um arquivo não confere
    /// com o manifesto). A frase diz o porquê.
    Acervo(String),
    /// O recálculo das chapas falhou (nada mudou).
    Recalculo(ErroAplicacao),
    /// A atualização das ferragens pelo catálogo não pode ser feita: a frase diz o porquê (nada mudou).
    AtualizarFerragens(String),
    /// O modelo do projeto recusou a mudança (nada mudou).
    Projeto(modelo::Erro),
}

impl fmt::Display for ErroEdicao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroEdicao::SomenteLeitura => f.write_str("o projeto está aberto só para leitura"),
            ErroEdicao::MovelInexistente => f.write_str("o móvel não existe mais"),
            ErroEdicao::AmbienteInexistente => f.write_str("o ambiente escolhido não existe"),
            ErroEdicao::MovelLivre => f.write_str(
                "este móvel é livre (só chapas soltas): não tem caixa, vãos nem frentes para editar",
            ),
            ErroEdicao::TrechoInexistente(i) => write!(
                f,
                "o móvel não tem o trecho {}",
                modelo::nome_do_trecho(*i)
            ),
            ErroEdicao::FrenteDeVariosTrechos => f.write_str(
                "uma frente só pode cobrir vãos de um trecho só; escolha vãos do mesmo trecho",
            ),
            ErroEdicao::VaoInexistente(n) => write!(f, "o vão {n} não existe neste móvel"),
            ErroEdicao::ItemInexistente(n) => write!(f, "o item {n} não existe neste móvel"),
            ErroEdicao::FrenteInexistente(n) => write!(f, "a frente {n} não existe neste móvel"),
            ErroEdicao::VaoDividido(n) => write!(
                f,
                "o vão {n} já está dividido; escolha uma das partes ou junte o vão antes"
            ),
            ErroEdicao::VaoNaoDividido(n) => write!(f, "o vão {n} não está dividido"),
            ErroEdicao::SemDivisao(_) => f.write_str(
                "este vão não faz parte de uma divisão: divida o vão antes para poder \
                 distribuir as partes por igual",
            ),
            ErroEdicao::VaoOcupado { no, motivo } => write!(f, "o vão {no} {motivo}"),
            ErroEdicao::PartesInvalidas(n) => write!(
                f,
                "um vão se divide em 2 a {MAXIMO_DE_PARTES} partes (pediu {n})"
            ),
            ErroEdicao::ProfundidadeMaxima => write!(
                f,
                "o móvel já tem {PROFUNDIDADE_MAXIMA_VAOS} níveis de divisão, que é o máximo"
            ),
            ErroEdicao::MedidaInvalida(m) => write!(f, "medida inválida: {m}"),
            ErroEdicao::GavetasInvalidas(n) => {
                write!(f, "um gaveteiro tem de 1 a 12 gavetas (pediu {n})")
            }
            ErroEdicao::GavetaInexistente(i) => {
                write!(f, "o gaveteiro não tem a gaveta {}", i.saturating_add(1))
            }
            ErroEdicao::GaveteiroNaoCabe(m)
            | ErroEdicao::PortasDeCorrer(m)
            | ErroEdicao::Cabideiro(m)
            | ErroEdicao::Tamponamento(m)
            | ErroEdicao::Arremate(m)
            | ErroEdicao::AtualizarFerragens(m) => f.write_str(m),
            ErroEdicao::FrenteSemVao => f.write_str("a frente precisa cobrir pelo menos um vão"),
            ErroEdicao::ForaDosLimites(m) => f.write_str(m),
            ErroEdicao::LoteSoDeVaos { posicao } => write!(
                f,
                "um lote só aceita edições de vão (dividir, juntar, distribuir igual, \
                 prateleiras); a edição {posicao} do lote é de outra coisa"
            ),
            ErroEdicao::LoteDentroDeLote { posicao } => write!(
                f,
                "a edição {posicao} do lote é um lote dentro de outro; um lote só aceita \
                 edições de vão, uma por vez"
            ),
            ErroEdicao::LoteDeAjustesSo { posicao } => write!(
                f,
                "um lote de ajustes só aceita ajustar ou voltar ao calculado peças; a edição \
                 {posicao} do lote é de outra coisa"
            ),
            ErroEdicao::ConstrucaoInvalida(m) => f.write_str(m),
            ErroEdicao::Canto(m) => f.write_str(m),
            ErroEdicao::Encaixe(m) => f.write_str(m),
            ErroEdicao::DaPeca(m) => f.write_str(m),
            ErroEdicao::MedidaDigitada(e) => write!(f, "{e}"),
            ErroEdicao::SemAlvo(m) => f.write_str(m),
            ErroEdicao::Catalogo(m) => write!(f, "o pedido não bate com o catálogo: {m}"),
            ErroEdicao::Acervo(m) => write!(f, "o acervo: {m}"),
            ErroEdicao::Recalculo(e) => write!(f, "não foi possível recalcular as chapas: {e}"),
            ErroEdicao::Projeto(e) => write!(f, "o projeto recusou a mudança: {e}"),
        }
    }
}

impl std::error::Error for ErroEdicao {}

/// O que uma edição aplicada deixou para a pessoa saber.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultadoDaEdicao {
    /// O que o recálculo mudou nas chapas e ferragens.
    pub resumo: ResumoGeracao,
    /// Materiais do acervo que a inserção copiou sem as imagens (ver `materiais_do_acervo`): a frase
    /// para a barra de status. Vazio quando todas as imagens foram copiadas.
    pub avisos_do_acervo: Vec<String>,
}

impl ResultadoDaEdicao {
    /// As pendências do motor (o que a receita pede e ele não conseguiu gerar).
    pub fn pendencias(&self) -> &[Pendencia] {
        &self.resumo.pendencias
    }
}

// ------------------------------------------------------------------ aplicar na receita

fn posicao_positiva(m: Medida, onde: &'static str) -> Result<Medida, ErroEdicao> {
    if m > Medida::ZERO {
        Ok(m)
    } else {
        Err(ErroEdicao::MedidaInvalida(onde))
    }
}

fn achar_vao(vao: &mut Vao, no: u32) -> Option<&mut Vao> {
    if vao.no == no {
        return Some(vao);
    }
    if let Conteudo::Dividido { partes, .. } = &mut vao.conteudo {
        for p in partes {
            if let Some(v) = achar_vao(&mut p.vao, no) {
                return Some(v);
            }
        }
    }
    None
}

/// O vão de número `no` em qualquer trecho da receita.
fn achar_vao_na_receita(receita: &mut Receita, no: u32) -> Option<&mut Vao> {
    receita
        .trechos
        .iter_mut()
        .find_map(|t| achar_vao(&mut t.interior, no))
}

/// A caixa do trecho `trecho`, para alterar.
fn caixa_do_trecho(receita: &mut Receita, trecho: usize) -> Result<&mut Caixa, ErroEdicao> {
    receita
        .trecho_mut(trecho)
        .map(|t| &mut t.caixa)
        .ok_or(ErroEdicao::TrechoInexistente(trecho))
}

/// O vão livre de número `no` (erro se não existe ou se está dividido).
fn vao_livre(receita: &mut Receita, no: u32) -> Result<&mut Vec<Item>, ErroEdicao> {
    let vao = achar_vao_na_receita(receita, no).ok_or(ErroEdicao::VaoInexistente(no))?;
    match &mut vao.conteudo {
        Conteudo::Livre(itens) => Ok(itens),
        Conteudo::Dividido { .. } => Err(ErroEdicao::VaoDividido(no)),
    }
}

/// As alturas das frentes do gaveteiro de nó `item`, em qualquer vão livre da receita.
pub(crate) fn frentes_do_gaveteiro(receita: &mut Receita, item: u32) -> Option<&mut Vec<Tamanho>> {
    fn procurar(vao: &mut Vao, item: u32) -> Option<&mut Vec<Tamanho>> {
        match &mut vao.conteudo {
            Conteudo::Livre(itens) => itens.iter_mut().find_map(|i| match i {
                Item::Gaveteiro { no, frentes, .. } if *no == item => Some(frentes),
                _ => None,
            }),
            Conteudo::Dividido { partes, .. } => {
                partes.iter_mut().find_map(|p| procurar(&mut p.vao, item))
            }
        }
    }
    receita
        .trechos
        .iter_mut()
        .find_map(|t| procurar(&mut t.interior, item))
}

/// As medidas de construção do gaveteiro de nó `item`, em qualquer vão livre da receita.
pub(crate) fn construcao_do_gaveteiro(
    receita: &mut Receita,
    item: u32,
) -> Option<&mut ConstrucaoDoGaveteiro> {
    fn procurar(vao: &mut Vao, item: u32) -> Option<&mut ConstrucaoDoGaveteiro> {
        match &mut vao.conteudo {
            Conteudo::Livre(itens) => itens.iter_mut().find_map(|i| match i {
                Item::Gaveteiro { no, construcao, .. } if *no == item => Some(construcao),
                _ => None,
            }),
            Conteudo::Dividido { partes, .. } => {
                partes.iter_mut().find_map(|p| procurar(&mut p.vao, item))
            }
        }
    }
    receita
        .trechos
        .iter_mut()
        .find_map(|t| procurar(&mut t.interior, item))
}

/// A corrediça do gaveteiro de nó `item`, em qualquer vão livre da receita.
fn corredica_do_gaveteiro(receita: &mut Receita, item: u32) -> Option<&mut Id<ItemFerragem>> {
    gaveteiro_mut(receita, item).map(|(corredica, _)| corredica)
}

/// O puxador do gaveteiro de nó `item`, em qualquer vão livre da receita.
fn puxador_do_gaveteiro(receita: &mut Receita, item: u32) -> Option<&mut Option<Id<ItemFerragem>>> {
    gaveteiro_mut(receita, item).map(|(_, puxador)| puxador)
}

/// A corrediça e o puxador do gaveteiro de nó `item`.
fn gaveteiro_mut(
    receita: &mut Receita,
    item: u32,
) -> Option<(&mut Id<ItemFerragem>, &mut Option<Id<ItemFerragem>>)> {
    type Ferragens<'a> = (&'a mut Id<ItemFerragem>, &'a mut Option<Id<ItemFerragem>>);
    fn procurar(vao: &mut Vao, item: u32) -> Option<Ferragens<'_>> {
        match &mut vao.conteudo {
            Conteudo::Livre(itens) => itens.iter_mut().find_map(|i| match i {
                Item::Gaveteiro {
                    no,
                    corredica,
                    puxador,
                    ..
                } if *no == item => Some((corredica, puxador)),
                _ => None,
            }),
            Conteudo::Dividido { partes, .. } => {
                partes.iter_mut().find_map(|p| procurar(&mut p.vao, item))
            }
        }
    }
    receita
        .trechos
        .iter_mut()
        .find_map(|t| procurar(&mut t.interior, item))
}

fn novo_no(receita: &mut Receita) -> u32 {
    let n = receita.proximo_no;
    receita.proximo_no = receita.proximo_no.saturating_add(1);
    n
}

/// Inverte a ordem das partes da divisão vertical de um trecho e, junto, as portas do meio (ver
/// `trocar_lados_das_portas_do_meio`). Devolve se o trecho tinha essa divisão (e foi invertido).
fn inverter_partes_do_trecho(trecho: &mut Trecho) -> bool {
    let Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes,
    } = &mut trecho.interior.conteudo
    else {
        return false;
    };
    partes.reverse();
    trocar_lados_das_portas_do_meio(trecho);
    true
}

/// Quando as partes de um trecho se invertem, as portas do meio trocam de lado (Esquerda ↔
/// Direita) se há duas ou mais: cada uma tem a dobradiça no lado de dentro do vão, e sem a troca
/// as dobradiças iriam todas para a divisória do centro (A do L de fábrica, virado à esquerda,
/// ficaria [cega, porta D, porta E]). Porta única no meio não muda (a virada não a move), e par
/// de portas não tem lado. A porta do vão de canto não entra: no trecho que para, quem a espelha é
/// `espelhar_os_trechos_do_canto`, que troca o lado de todas as portas dele. Trocar duas vezes
/// devolve os lados originais.
fn trocar_lados_das_portas_do_meio(trecho: &mut Trecho) {
    let Conteudo::Dividido { partes, .. } = &trecho.interior.conteudo else {
        return;
    };
    let meio: Vec<u32> = partes
        .iter()
        .filter(|p| matches!(p.tamanho, Tamanho::Proporcao(_)))
        .map(|p| p.vao.no)
        .collect();
    let no_meio = |f: &Frente| f.cobre.iter().any(|no| meio.contains(no));
    let portas_do_meio = trecho
        .frentes
        .iter()
        .filter(|f| no_meio(f) && matches!(f.tipo, TipoFrente::Porta { .. }))
        .count();
    if portas_do_meio < 2 {
        return;
    }
    for frente in trecho.frentes.iter_mut().filter(|f| no_meio(f)) {
        if let TipoFrente::Porta { lado } = &mut frente.tipo {
            *lado = match *lado {
                LadoPorta::Esquerda => LadoPorta::Direita,
                LadoPorta::Direita => LadoPorta::Esquerda,
            };
        }
    }
}

/// O lado da porta do vão livre de P num canto diagonal com a virada dada, para a dobradiça ficar
/// na lateral de P (M1). É o da inserção (virada `Direita`, porta `Esquerda`), espelhado para a
/// outra virada.
fn lado_da_porta_do_diagonal(virada: Lado) -> LadoPorta {
    match virada {
        Lado::Direita => LadoPorta::Esquerda,
        Lado::Esquerda => LadoPorta::Direita,
    }
}

/// O índice do trecho que passa pelo canto `i` (o P do canto).
fn trecho_que_passa(canto: &Canto, i: usize) -> usize {
    match canto.passa {
        Passa::Primeiro => i,
        Passa::Segundo => i + 1,
    }
}

/// Se algum dos cantos da lista faz o trecho `trecho` passar por ele.
fn passa_por_algum_canto(cantos: &[Canto], trecho: usize) -> bool {
    cantos
        .iter()
        .enumerate()
        .any(|(i, c)| trecho_que_passa(c, i) == trecho)
}

/// Aviso da troca de canto aberto para cego: quando o trecho que passa pelo canto trocado tem a
/// porta de canto em L (com dobradiça de ligação), no cego ela fica só com a folha de P e a de S
/// sai. A troca continua valendo; o texto diz o que aconteceu. `None` quando não há nada a dizer
/// (canto mágico, que não tem dobradiça de ligação, e troca sem porta de canto).
pub(crate) fn aviso_da_troca_de_canto(antes: &Receita, novos: &[Canto]) -> Option<String> {
    for (i, (atual, novo)) in antes.cantos.iter().zip(novos).enumerate() {
        if atual.tipo != TipoDeCanto::Aberto || novo.tipo != TipoDeCanto::Cego {
            continue;
        }
        let p = trecho_que_passa(novo, i);
        let s = if p == i { i + 1 } else { i };
        let com_ligacao = antes.trechos.get(p).is_some_and(|t| {
            t.frentes
                .iter()
                .any(|f| f.tipo == TipoFrente::PortaDeCanto && f.ligacao.is_some())
        });
        if com_ligacao {
            return Some(format!(
                "Atenção: no canto cego a porta de canto fica só com a folha de {}; a folha de {} saiu. Confira a frente do trecho {} ou volte o canto para Aberto.",
                nome_do_trecho(p),
                nome_do_trecho(s),
                nome_do_trecho(s),
            ));
        }
    }
    None
}

/// Recusa a troca de canto que tira o trecho com a porta de canto do lado que passa: a porta de
/// canto só fica no trecho que passa (A), e trocar quem passa com a porta nele não a leva para B
/// (o motor recusaria com `FrenteInvalida`). Quem já tinha a porta no trecho que para (arquivo
/// antigo) não é recusado. Nada muda na receita: a recusa vem antes de qualquer alteração.
fn recusa_da_porta_de_canto(r: &Receita, cantos: &[Canto]) -> Result<(), ErroEdicao> {
    for (t, trecho) in r.trechos.iter().enumerate() {
        let tem_porta = trecho
            .frentes
            .iter()
            .any(|f| f.tipo == TipoFrente::PortaDeCanto);
        if !tem_porta || passa_por_algum_canto(cantos, t) {
            continue;
        }
        let Some(i) = r
            .cantos
            .iter()
            .enumerate()
            .position(|(i, c)| trecho_que_passa(c, i) == t)
        else {
            continue;
        };
        let Some(novo) = cantos.get(i) else {
            continue;
        };
        return Err(ErroEdicao::Canto(format!(
            "a porta de canto fica no trecho que passa pelo canto ({}); para passar {}, troque antes a porta de canto por outra frente",
            nome_do_trecho(t),
            nome_do_trecho(trecho_que_passa(novo, i)),
        )));
    }
    Ok(())
}

/// Trocar a virada de um canto espelha o interior dos trechos desse canto (F2b-2, §1.1; F2c-1,
/// seção 6): a ordem das partes da divisão vertical da raiz se inverte, para a parte cega ficar do
/// lado em que o outro trecho chega. Nós, frentes e itens vão com as partes; nada se cria nem se
/// perde. Um trecho que passa nos dois cantos (o do meio do U) é espelhado uma vez só. O que passa
/// (P) é espelhado sempre. O que para (S) é espelhado só no canto aberto (antes ou depois da
/// troca): o espelho é puro, as partes se invertem e toda porta do trecho troca de lado (a do vão
/// de canto também, então ela vai com a parte para a ponta nova do canto). No cego, o S não muda.
/// Em cada inversão do que passa, as portas do meio trocam de lado (ver
/// `trocar_lados_das_portas_do_meio`).
///
/// No canto diagonal (onda 3) o trecho que para entra no espelho como no aberto (quando a virada
/// muda e o tipo atual ou o novo é `Diagonal`). E o trecho que passa, se o interior dele é um vão
/// livre, troca o lado de toda `TipoFrente::Porta` dele: a dobradiça fica na lateral de P, que é
/// a ponta que a virada mudou. `PortaDeCanto` não muda. Trocar duas vezes devolve o original.
/// Quando o canto passa a ser diagonal (M1), a porta de P não troca: vai para o lado da virada
/// nova (`lado_da_porta_do_diagonal`), o que a inserção daria. Assim o caminho aberto → diagonal
/// não depende da virada que o canto teve antes.
fn espelhar_os_trechos_do_canto(r: &mut Receita, novos: &[Canto]) {
    let mut passam: Vec<usize> = Vec::new();
    let mut param: Vec<usize> = Vec::new();
    let mut diagonais: Vec<usize> = Vec::new();
    // Os cantos que passam a ser diagonais (M1): a porta de P recebe o lado da virada nova, como
    // na inserção, e não troca o lado que tinha. Assim o caminho aberto → virar → diagonal dá a
    // mesma receita que a inserção com aquela virada.
    let mut viram_diagonal: Vec<(usize, Lado)> = Vec::new();
    let aberto_ou_diagonal =
        |t: TipoDeCanto| matches!(t, TipoDeCanto::Aberto | TipoDeCanto::Diagonal);
    for (i, (atual, novo)) in r.cantos.iter().zip(novos).enumerate() {
        let (passa, para) = match novo.passa {
            Passa::Primeiro => (i, i + 1),
            Passa::Segundo => (i + 1, i),
        };
        if atual.tipo != TipoDeCanto::Diagonal && novo.tipo == TipoDeCanto::Diagonal {
            viram_diagonal.push((passa, novo.virada));
        }
        if atual.virada != novo.virada {
            passam.push(passa);
            // Sai do diagonal ou fica nele: a virada troca o lado da porta. Entrar no diagonal
            // não troca (ver `viram_diagonal`).
            if atual.tipo == TipoDeCanto::Diagonal {
                diagonais.push(passa);
            }
            if aberto_ou_diagonal(atual.tipo) || aberto_ou_diagonal(novo.tipo) {
                param.push(para);
            }
        }
    }
    passam.sort_unstable();
    passam.dedup();
    for t in passam {
        let Some(trecho) = r.trechos.get_mut(t) else {
            continue;
        };
        inverter_partes_do_trecho(trecho);
    }
    for (t, virada) in viram_diagonal {
        let Some(trecho) = r.trechos.get_mut(t) else {
            continue;
        };
        if !matches!(trecho.interior.conteudo, Conteudo::Livre(_)) {
            continue;
        }
        for frente in trecho.frentes.iter_mut() {
            if let TipoFrente::Porta { lado } = &mut frente.tipo {
                *lado = lado_da_porta_do_diagonal(virada);
            }
        }
    }
    diagonais.sort_unstable();
    diagonais.dedup();
    for t in diagonais {
        let Some(trecho) = r.trechos.get_mut(t) else {
            continue;
        };
        if !matches!(trecho.interior.conteudo, Conteudo::Livre(_)) {
            continue;
        }
        for frente in trecho.frentes.iter_mut() {
            if let TipoFrente::Porta { lado } = &mut frente.tipo {
                *lado = match *lado {
                    LadoPorta::Esquerda => LadoPorta::Direita,
                    LadoPorta::Direita => LadoPorta::Esquerda,
                };
            }
        }
    }
    for t in param {
        let Some(trecho) = r.trechos.get_mut(t) else {
            continue;
        };
        let Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes,
        } = &mut trecho.interior.conteudo
        else {
            continue;
        };
        partes.reverse();
        for frente in trecho.frentes.iter_mut() {
            if let TipoFrente::Porta { lado } = &mut frente.tipo {
                *lado = match *lado {
                    LadoPorta::Esquerda => LadoPorta::Direita,
                    LadoPorta::Direita => LadoPorta::Esquerda,
                };
            }
        }
    }
}

/// O trecho (0 = "A") cujo interior tem o vão `no`.
pub fn trecho_do_vao(receita: &Receita, no: u32) -> Option<usize> {
    receita
        .trechos
        .iter()
        .position(|t| nivel_do_vao(&t.interior, no, 1).is_some())
}

/// Os itens do vão livre `no` (vazio se o vão não existe ou está dividido), só para ler.
pub fn itens_do_vao(receita: &Receita, no: u32) -> &[Item] {
    match vao_na_receita(receita, no) {
        Some(Vao {
            conteudo: Conteudo::Livre(itens),
            ..
        }) => itens,
        _ => &[],
    }
}

/// Quantos níveis há do vão da raiz do trecho que tem o vão `no` até ele (a raiz é 1).
fn nivel_do_vao_na_receita(receita: &Receita, no: u32) -> Option<usize> {
    receita
        .trechos
        .iter()
        .find_map(|t| nivel_do_vao(&t.interior, no, 1))
}

/// A altura dos pés ou do rodapé da base, que fica **abaixo** da caixa (`Caixa::altura` não a
/// inclui). Zero para o móvel no chão e para o suspenso.
pub fn altura_dos_pes(base: &Base) -> Medida {
    match base {
        Base::Pes { altura, .. } | Base::Rodape { altura, .. } => *altura,
        Base::Chao | Base::Suspenso => Medida::ZERO,
    }
}

/// A altura **total** do móvel, do piso ao topo: a da caixa mais a dos pés (decisão F7). É a que
/// a inserção e o painel do móvel pedem e mostram.
pub fn altura_total(caixa: &Caixa) -> Medida {
    caixa.altura + altura_dos_pes(&caixa.base)
}

/// Quantos níveis há do vão da raiz até o vão `no` (a raiz é 1).
pub(crate) fn nivel_do_vao(vao: &Vao, no: u32, nivel: usize) -> Option<usize> {
    if vao.no == no {
        return Some(nivel);
    }
    if let Conteudo::Dividido { partes, .. } = &vao.conteudo {
        for p in partes {
            if let Some(n) = nivel_do_vao(&p.vao, no, nivel + 1) {
                return Some(n);
            }
        }
    }
    None
}

fn coletar_nos_do_vao(vao: &Vao, saida: &mut Vec<u32>) {
    saida.push(vao.no);
    match &vao.conteudo {
        Conteudo::Livre(itens) => saida.extend(itens.iter().map(Item::no)),
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                coletar_nos_do_vao(&p.vao, saida);
            }
        }
    }
}

/// Aplica a edição à receita. Se devolve erro, a receita **não** foi tocada (a edição é
/// conferida antes de mudar). `espessura_da_caixa` é a espessura da chapa do material da caixa
/// (`caixa.material_caixa`), de que só a prateleira fixa precisa: a altura digitada é o vão
/// livre embaixo dela, e a receita guarda a face de cima (vão livre mais a espessura).
pub fn aplicar(
    receita: &mut Receita,
    edicao: &EdicaoDoMovel,
    espessura_da_caixa: Medida,
) -> Result<(), ErroEdicao> {
    // Trabalha numa cópia e só entrega no fim: o erro no meio de uma edição de vários passos
    // não deixa a receita pela metade.
    let mut copia = receita.clone();
    aplicar_na_copia(&mut copia, edicao, espessura_da_caixa)?;
    *receita = copia;
    Ok(())
}

/// Aplica uma edição de ajuste (ver [`EdicaoDoMovel::e_de_ajuste`]) à lista de ajustes do
/// móvel. Se devolve erro, a lista **não** foi tocada. `orfaos` são as posições dos ajustes que
/// o motor não gera mais (só a remoção de órfãos usa) e `e_chapa` diz se o material é uma chapa
/// do projeto (só o ajuste de material usa).
pub fn aplicar_nos_ajustes(
    ajustes: &mut Vec<Ajuste>,
    edicao: &EdicaoDoMovel,
    orfaos: &[usize],
    e_chapa: &dyn Fn(Id<Material>) -> bool,
) -> Result<(), ErroEdicao> {
    let mut copia = ajustes.clone();
    aplicar_nos_ajustes_na_copia(&mut copia, edicao, orfaos, e_chapa)?;
    *ajustes = copia;
    Ok(())
}

fn aplicar_nos_ajustes_na_copia(
    ajustes: &mut Vec<Ajuste>,
    edicao: &EdicaoDoMovel,
    orfaos: &[usize],
    e_chapa: &dyn Fn(Id<Material>) -> bool,
) -> Result<(), ErroEdicao> {
    match edicao {
        EdicaoDoMovel::AjustesDaPeca {
            alvo,
            naturezas,
            novos,
        } => {
            let mut vistas: Vec<NaturezaDeAjuste> = Vec::new();
            for m in novos {
                let natureza = NaturezaDeAjuste::da_mudanca(m).filter(|n| naturezas.contains(n));
                let Some(natureza) = natureza else {
                    return Err(ErroEdicao::DaPeca(
                        "o painel da peça só troca material, medida e deslocamento, e cada \
                         mudança nova precisa ser de uma natureza que ele está trocando"
                            .into(),
                    ));
                };
                if vistas.contains(&natureza) {
                    return Err(ErroEdicao::DaPeca(
                        "o painel da peça guarda um ajuste só de cada natureza por peça".into(),
                    ));
                }
                vistas.push(natureza);
                if let Mudanca::Material(id) = m
                    && !e_chapa(*id)
                {
                    return Err(ErroEdicao::DaPeca(
                        "o material escolhido não é uma chapa do projeto".into(),
                    ));
                }
            }
            let a = Alvo::Chapa(alvo.clone());
            ajustes.retain(|x| {
                !(x.alvo == a
                    && NaturezaDeAjuste::da_mudanca(&x.mudanca)
                        .is_some_and(|n| naturezas.contains(&n)))
            });
            ajustes.extend(novos.iter().map(|m| Ajuste {
                alvo: a.clone(),
                mudanca: m.clone(),
            }));
        }
        EdicaoDoMovel::RemoverAjustes {
            alvo,
            esperados,
            deixar,
        } => {
            if esperados.is_empty() {
                return Err(ErroEdicao::DaPeca("nenhum ajuste para desfazer".into()));
            }
            // O que fica no lugar é só o que sobra de um deslocamento (a linha desfeita não o
            // descrevia): qualquer outra mudança (suprimir, material...) não é do desfazer.
            if deixar
                .as_ref()
                .is_some_and(|m| !matches!(m, Mudanca::Deslocar { .. }))
            {
                return Err(ErroEdicao::DaPeca(
                    "só um deslocamento pode ficar no lugar do ajuste desfeito".into(),
                ));
            }
            let a = Alvo::Chapa(alvo.clone());
            let mut ordem: Vec<&(usize, Ajuste)> = esperados.iter().collect();
            ordem.sort_by_key(|(i, _)| *i);
            ordem.dedup_by_key(|(i, _)| *i);
            if ordem
                .iter()
                .any(|(i, esperado)| esperado.alvo != a || ajustes.get(*i) != Some(esperado))
            {
                return Err(ErroEdicao::DaPeca(
                    "a lista de ajustes mudou: esse ajuste já não é o que estava na lista; \
                     veja a lista de novo"
                        .into(),
                ));
            }
            let primeiro = ordem[0].0;
            for (i, _) in ordem.into_iter().rev() {
                ajustes.remove(*i);
            }
            if let Some(m) = deixar {
                ajustes.insert(
                    primeiro.min(ajustes.len()),
                    Ajuste {
                        alvo: a,
                        mudanca: m.clone(),
                    },
                );
            }
        }
        EdicaoDoMovel::RemoverAjustesDaPeca { alvo } => {
            let a = Alvo::Chapa(alvo.clone());
            ajustes.retain(|x| x.alvo != a);
        }
        EdicaoDoMovel::RemoverAjustesOrfaos => {
            if orfaos.is_empty() {
                return Err(ErroEdicao::DaPeca("o móvel não tem ajustes órfãos".into()));
            }
            let mut ordem: Vec<usize> = orfaos.to_vec();
            ordem.sort_unstable();
            ordem.dedup();
            for i in ordem.into_iter().rev() {
                if i < ajustes.len() {
                    ajustes.remove(i);
                }
            }
        }
        EdicaoDoMovel::LoteDeAjustes(edicoes) => {
            if edicoes.is_empty() {
                return Err(ErroEdicao::MedidaInvalida("o lote não tem nenhuma edição"));
            }
            if let Some(erro) = edicao.recusa_do_lote_de_ajustes() {
                return Err(erro);
            }
            for e in edicoes {
                aplicar_nos_ajustes_na_copia(ajustes, e, orfaos, e_chapa)?;
            }
        }
        _ => {
            return Err(ErroEdicao::DaPeca(
                "esta edição não é de ajuste de peça".into(),
            ));
        }
    }
    Ok(())
}

/// O vão livre embaixo de uma prateleira fixa guardada com a face de cima a `face_de_cima` do
/// piso do vão, numa caixa de chapa de espessura `espessura`: a conta que desfaz a da edição
/// (`PrateleiraFixa`) para o painel mostrar de volta o que a pessoa digitou.
pub fn vao_livre_embaixo(face_de_cima: Medida, espessura: Medida) -> Medida {
    face_de_cima - espessura
}

fn aplicar_na_copia(
    r: &mut Receita,
    edicao: &EdicaoDoMovel,
    espessura_da_caixa: Medida,
) -> Result<(), ErroEdicao> {
    match edicao {
        // Os ajustes moram no móvel, não na receita: quem os muda é a sessão.
        // Quem a faz é a sessão (`receita_com_os_vaos_largos_divididos`), com o motor.
        EdicaoDoMovel::Nome(_)
        | EdicaoDoMovel::DividirVaosLargos
        | EdicaoDoMovel::Recalcular
        | EdicaoDoMovel::AjustesDaPeca { .. }
        | EdicaoDoMovel::RemoverAjustes { .. }
        | EdicaoDoMovel::RemoverAjustesDaPeca { .. }
        | EdicaoDoMovel::RemoverAjustesOrfaos
        | EdicaoDoMovel::LoteDeAjustes(_) => {}
        EdicaoDoMovel::Dimensoes {
            trecho,
            largura,
            altura,
            profundidade,
        } => {
            let caixa = caixa_do_trecho(r, *trecho)?;
            if let Some(l) = largura {
                caixa.largura = posicao_positiva(*l, "a largura precisa ser maior que zero")?;
            }
            if let Some(a) = altura {
                caixa.altura = posicao_positiva(*a, "a altura precisa ser maior que zero")?;
            }
            if let Some(p) = profundidade {
                caixa.profundidade =
                    posicao_positiva(*p, "a profundidade precisa ser maior que zero")?;
            }
        }
        EdicaoDoMovel::AlturaTotal { trecho, altura } => {
            let caixa = caixa_do_trecho(r, *trecho)?;
            let nova = *altura - altura_dos_pes(&caixa.base);
            if nova <= Medida::ZERO {
                return Err(ErroEdicao::MedidaInvalida(
                    "a altura total precisa passar da altura dos pés",
                ));
            }
            caixa.altura = nova;
        }
        EdicaoDoMovel::Material {
            trecho,
            papel,
            material,
        } => {
            let caixa = caixa_do_trecho(r, *trecho)?;
            match papel {
                PapelDoMaterial::Caixa => caixa.material_caixa = *material,
                PapelDoMaterial::Fundo => caixa.material_fundo = *material,
                PapelDoMaterial::Frente => caixa.material_frente = *material,
            }
        }
        EdicaoDoMovel::Fita {
            trecho,
            papel,
            material,
        } => {
            let caixa = caixa_do_trecho(r, *trecho)?;
            match papel {
                PapelDaFita::Caixa => caixa.material_fita_caixa = *material,
                PapelDaFita::Frente => caixa.material_fita_frente = *material,
            }
        }
        EdicaoDoMovel::Tampo { trecho, tampo } => {
            if let Tampo::Travessas { largura } = tampo {
                posicao_positiva(*largura, "a largura da travessa precisa ser maior que zero")?;
            }
            caixa_do_trecho(r, *trecho)?.tampo = *tampo;
        }
        EdicaoDoMovel::Base { trecho, base: b } => {
            match b {
                Base::Pes {
                    altura,
                    recuo_rodape,
                } => {
                    posicao_positiva(*altura, "a altura dos pés precisa ser maior que zero")?;
                    if recuo_rodape.e_negativa() {
                        return Err(ErroEdicao::MedidaInvalida("o recuo do rodapé é negativo"));
                    }
                }
                Base::Rodape { altura, recuo } => {
                    posicao_positiva(*altura, "a altura do rodapé precisa ser maior que zero")?;
                    if recuo.e_negativa() {
                        return Err(ErroEdicao::MedidaInvalida("o recuo do rodapé é negativo"));
                    }
                }
                Base::Chao | Base::Suspenso => {}
            }
            caixa_do_trecho(r, *trecho)?.base = *b;
        }
        EdicaoDoMovel::LateralAVista {
            trecho,
            esquerda,
            direita,
        } => {
            caixa_do_trecho(r, *trecho)?.lateral_a_vista = [*esquerda, *direita];
        }
        EdicaoDoMovel::Tamponamento {
            trecho,
            lado,
            tamponamento,
        } => {
            let t = r
                .trecho_mut(*trecho)
                .ok_or(ErroEdicao::TrechoInexistente(*trecho))?;
            t.acabamentos.tamponamento[lado.indice()] = *tamponamento;
        }
        EdicaoDoMovel::TamponamentoDoTrecho {
            trecho,
            material,
            avanco_frontal,
        } => {
            let t = r
                .trecho_mut(*trecho)
                .ok_or(ErroEdicao::TrechoInexistente(*trecho))?;
            let marcados: Vec<LadoDoTamponamento> = LadoDoTamponamento::TODOS
                .into_iter()
                .filter(|lado| t.acabamentos.do_lado(*lado).is_some())
                .collect();
            if marcados.is_empty() {
                return Err(ErroEdicao::SemAlvo(
                    "nenhum lado do trecho está com tamponamento marcado",
                ));
            }
            for lado in marcados {
                t.acabamentos.tamponamento[lado.indice()] = Some(Tamponamento {
                    material: *material,
                    avanco_frontal: *avanco_frontal,
                });
            }
        }
        EdicaoDoMovel::Arremate {
            trecho,
            lado,
            arremate,
        } => {
            let t = r
                .trecho_mut(*trecho)
                .ok_or(ErroEdicao::TrechoInexistente(*trecho))?;
            t.acabamentos.arremate[lado.indice()] = *arremate;
        }
        EdicaoDoMovel::ArremateDoTrecho {
            trecho,
            material,
            sobra,
            retorno,
        } => {
            let t = r
                .trecho_mut(*trecho)
                .ok_or(ErroEdicao::TrechoInexistente(*trecho))?;
            let marcados: Vec<LadoDoArremate> = LadoDoArremate::TODOS
                .into_iter()
                .filter(|lado| t.acabamentos.arremate_do_lado(*lado).is_some())
                .collect();
            if marcados.is_empty() {
                return Err(ErroEdicao::SemAlvo(
                    "nenhum lado do trecho está com arremate marcado",
                ));
            }
            for lado in marcados {
                if let Some(a) = t.acabamentos.arremate[lado.indice()].as_mut() {
                    a.material = *material;
                    a.sobra = *sobra;
                    a.retorno = *retorno;
                }
            }
        }
        EdicaoDoMovel::Juncao(j) => r.padrao.juncao = *j,
        EdicaoDoMovel::Fundo(f) => r.padrao.fundo = *f,
        EdicaoDoMovel::Cantos(cantos) => {
            // A regra é a do modelo (a validação do projeto usa a mesma função); aqui só o que é
            // da edição: o móvel de um trecho. Cego e aberto são ambos aceitos (F2c-1).
            if r.trechos.len() == 1 {
                return Err(ErroEdicao::Canto(
                    "este móvel tem um trecho só e não tem canto para mudar".into(),
                ));
            }
            if let Some(motivo) = motivo_de_canto_invalido(r.trechos.len(), cantos) {
                return Err(ErroEdicao::Canto(format!("canto recusado: {motivo}")));
            }
            recusa_da_porta_de_canto(r, cantos)?;
            espelhar_os_trechos_do_canto(r, cantos);
            r.cantos.clone_from(cantos);
        }
        EdicaoDoMovel::DividirVao {
            no,
            sentido,
            partes,
        } => {
            if !(2..=MAXIMO_DE_PARTES).contains(partes) {
                return Err(ErroEdicao::PartesInvalidas(*partes));
            }
            dividir_vao(
                r,
                *no,
                *sentido,
                vec![Tamanho::Proporcao(1); usize::from(*partes)],
            )?;
        }
        EdicaoDoMovel::DividirVaoEm {
            no,
            sentido,
            parte_fixa,
        } => {
            // Arredonda antes de conferir: 0,04 mm vira 0 (o motor gera a 0,1 mm).
            let fixa = posicao_positiva(parte_fixa.arredondar_decimo(), "a parte fixa da divisão")?;
            dividir_vao_em(r, *no, *sentido, fixa, espessura_da_caixa)?;
        }
        EdicaoDoMovel::DistribuirIgual { no } => {
            if achar_vao_na_receita(r, *no).is_none() {
                return Err(ErroEdicao::VaoInexistente(*no));
            }
            let partes = r
                .trechos
                .iter_mut()
                .find_map(|t| partes_irmas(&mut t.interior, *no))
                .ok_or(ErroEdicao::SemDivisao(*no))?;
            for p in partes {
                p.tamanho = Tamanho::Proporcao(1);
            }
        }
        EdicaoDoMovel::Lote(edicoes) => {
            if edicoes.is_empty() {
                return Err(ErroEdicao::MedidaInvalida("o lote não tem nenhuma edição"));
            }
            if let Some(erro) = edicao.recusa_do_lote() {
                return Err(erro);
            }
            // Cada uma enxerga o que as anteriores fizeram; o erro de qualquer uma joga fora
            // a cópia inteira (ver `aplicar`). A espessura é a de um trecho só: o lote entre
            // trechos de caixas diferentes passa pela sessão, que a escolhe por edição.
            for e in edicoes {
                aplicar_na_copia(r, e, espessura_da_caixa)?;
            }
        }
        EdicaoDoMovel::JuntarVao { no } => {
            let trecho = r.trecho_do_no(*no).ok_or(ErroEdicao::VaoInexistente(*no))?;
            let Trecho {
                interior, frentes, ..
            } = &mut r.trechos[trecho];
            let vao = achar_vao(interior, *no).ok_or(ErroEdicao::VaoInexistente(*no))?;
            if matches!(vao.conteudo, Conteudo::Livre(_)) {
                return Err(ErroEdicao::VaoNaoDividido(*no));
            }
            let mut saem = Vec::new();
            if let Conteudo::Dividido { partes, .. } = &vao.conteudo {
                for p in partes {
                    coletar_nos_do_vao(&p.vao, &mut saem);
                }
            }
            vao.conteudo = Conteudo::Livre(vec![]);
            // A frente que cobria uma parte passa a cobrir o vão inteiro; sem duplicar.
            // Duas frentes (uma porta em cada parte, por exemplo) acabariam sobre o mesmo vão e o
            // motor só gera uma: a segunda sai junto, em vez de ficar como pendência que
            // bloqueia a exportação.
            let mut frentes_vazias = Vec::new();
            let mut vao_ja_coberto = frentes.iter().any(|f| f.cobre.contains(no));
            for f in frentes.iter_mut() {
                let cobria = f.cobre.iter().any(|n| saem.contains(n));
                f.cobre.retain(|n| !saem.contains(n));
                if cobria && !f.cobre.contains(no) {
                    if vao_ja_coberto && f.cobre.is_empty() {
                        frentes_vazias.push(f.no);
                        continue;
                    }
                    f.cobre.push(*no);
                    vao_ja_coberto = true;
                }
                if f.cobre.is_empty() {
                    frentes_vazias.push(f.no);
                }
            }
            frentes.retain(|f| !frentes_vazias.contains(&f.no));
        }
        EdicaoDoMovel::TamanhoDaParte { no, tamanho } => {
            match tamanho {
                Tamanho::Fixo(m) => {
                    posicao_positiva(*m, "a parte precisa ter mais que zero")?;
                }
                Tamanho::Proporcao(0) => {
                    return Err(ErroEdicao::MedidaInvalida(
                        "a proporção precisa ser 1 ou mais",
                    ));
                }
                Tamanho::Proporcao(_) => {}
            }
            if !r
                .trechos
                .iter_mut()
                .any(|t| troca_tamanho(&mut t.interior, *no, *tamanho))
            {
                return Err(ErroEdicao::VaoInexistente(*no));
            }
        }
        EdicaoDoMovel::Prateleiras { no, quantidade } => {
            let recuo = r.padrao.recuo_prateleira;
            let proximo = r.proximo_no;
            let itens = vao_livre(r, *no)?;
            if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
                return Err(ErroEdicao::VaoOcupado {
                    no: *no,
                    motivo: "tem gaveteiro; tire o gaveteiro antes de pôr prateleiras",
                });
            }
            if *quantidade > 0
                && itens
                    .iter()
                    .any(|i| matches!(i, Item::PrateleiraFixa { .. }))
            {
                return Err(ErroEdicao::VaoOcupado {
                    no: *no,
                    motivo: "tem prateleira fixa; tire-a ou divida o vão antes de pôr \
                             prateleiras reguláveis",
                });
            }
            let existente = itens
                .iter()
                .position(|i| matches!(i, Item::PrateleirasRegulaveis { .. }));
            match (existente, *quantidade) {
                (Some(i), 0) => {
                    itens.remove(i);
                }
                (Some(i), q) => {
                    if let Item::PrateleirasRegulaveis { quantidade, .. } = &mut itens[i] {
                        *quantidade = q;
                    }
                }
                (None, 0) => {}
                (None, q) => {
                    itens.push(Item::PrateleirasRegulaveis {
                        no: proximo,
                        quantidade: q,
                        recuo,
                    });
                    r.proximo_no = r.proximo_no.saturating_add(1);
                }
            }
        }
        EdicaoDoMovel::PorCabideiro {
            no,
            tubo,
            suporte,
            distancia_topo,
        } => {
            let proximo = r.proximo_no;
            let itens = vao_livre(r, *no)?;
            if !itens.is_empty() {
                return Err(ErroEdicao::VaoOcupado {
                    no: *no,
                    motivo: "já tem itens; o cabideiro ocupa o vão inteiro (tire os itens antes)",
                });
            }
            itens.push(Item::Cabideiro {
                no: proximo,
                tubo: *tubo,
                suporte: *suporte,
                distancia_topo: *distancia_topo,
            });
            r.proximo_no = r.proximo_no.saturating_add(1);
        }
        EdicaoDoMovel::CampoDoCabideiro { no, campo } => {
            let itens = vao_livre(r, *no)?;
            let Some(Item::Cabideiro {
                tubo,
                suporte,
                distancia_topo,
                ..
            }) = itens
                .iter_mut()
                .find(|i| matches!(i, Item::Cabideiro { .. }))
            else {
                return Err(ErroEdicao::Cabideiro(format!(
                    "o vão {no} não tem cabideiro"
                )));
            };
            match campo {
                CampoDoCabideiro::Tubo(t) => *tubo = *t,
                CampoDoCabideiro::Suporte(s) => *suporte = *s,
                CampoDoCabideiro::DistanciaDoTopo(d) => *distancia_topo = *d,
            }
        }
        EdicaoDoMovel::AdicionarGaveteiro {
            no,
            gavetas,
            corredica,
            puxador,
        } => {
            if !(1..=12).contains(gavetas) {
                return Err(ErroEdicao::GavetasInvalidas(*gavetas));
            }
            let proximo = r.proximo_no;
            let itens = vao_livre(r, *no)?;
            if !itens.is_empty() {
                return Err(ErroEdicao::VaoOcupado {
                    no: *no,
                    motivo: "já tem itens; o gaveteiro ocupa o vão inteiro (tire os itens antes)",
                });
            }
            itens.push(Item::Gaveteiro {
                no: proximo,
                frentes: vec![Tamanho::Proporcao(1); usize::from(*gavetas)],
                corredica: *corredica,
                puxador: *puxador,
                construcao: ConstrucaoDoGaveteiro::default(),
            });
            r.proximo_no = r.proximo_no.saturating_add(1);
        }
        EdicaoDoMovel::PrateleiraFixa { no, altura } => {
            let altura = posicao_positiva(*altura, "o vão livre embaixo da prateleira")?;
            let proximo = r.proximo_no;
            let itens = vao_livre(r, *no)?;
            if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
                return Err(ErroEdicao::VaoOcupado {
                    no: *no,
                    motivo: "tem gaveteiro; tire o gaveteiro antes de pôr prateleiras",
                });
            }
            // O motor não mistura fixa e reguláveis no mesmo vão (`motor::conflitos`): o que a
            // receita não aceita, a edição recusa, em vez de deixar um erro de fabricação.
            if itens
                .iter()
                .any(|i| matches!(i, Item::PrateleirasRegulaveis { .. }))
            {
                return Err(ErroEdicao::VaoOcupado {
                    no: *no,
                    motivo: "tem prateleiras reguláveis; tire-as ou divida o vão antes de pôr \
                             prateleira fixa",
                });
            }
            // O vão livre embaixo vira a face de cima: mais a espessura da própria prateleira.
            itens.push(Item::PrateleiraFixa {
                no: proximo,
                altura: Tamanho::Fixo(altura + espessura_da_caixa),
            });
            r.proximo_no = r.proximo_no.saturating_add(1);
        }
        EdicaoDoMovel::AlturaFrenteGaveta {
            vao,
            item,
            indice,
            altura,
        } => {
            match altura {
                Tamanho::Fixo(m) => {
                    posicao_positiva(*m, "altura da frente de gaveta")?;
                }
                Tamanho::Proporcao(0) => {
                    return Err(ErroEdicao::MedidaInvalida("proporção da frente de gaveta"));
                }
                Tamanho::Proporcao(_) => {}
            }
            let itens = vao_livre(r, *vao)?;
            let Some(Item::Gaveteiro { frentes, .. }) = itens.iter_mut().find(|i| i.no() == *item)
            else {
                return Err(ErroEdicao::ItemInexistente(*item));
            };
            let frente = frentes
                .get_mut(*indice)
                .ok_or(ErroEdicao::GavetaInexistente(*indice))?;
            *frente = *altura;
        }
        EdicaoDoMovel::ConstrucaoDoGaveteiro { item, construcao } => {
            crate::gaveteiro::conferir_construcao(construcao)
                .map_err(ErroEdicao::ConstrucaoInvalida)?;
            *construcao_do_gaveteiro(r, *item).ok_or(ErroEdicao::ItemInexistente(*item))? =
                *construcao;
        }
        EdicaoDoMovel::QuantidadeDeGavetas { item, gavetas } => {
            if !(1..=12).contains(gavetas) {
                return Err(ErroEdicao::GavetasInvalidas(*gavetas));
            }
            let frentes =
                frentes_do_gaveteiro(r, *item).ok_or(ErroEdicao::ItemInexistente(*item))?;
            *frentes = vec![Tamanho::Proporcao(1); usize::from(*gavetas)];
        }
        EdicaoDoMovel::CorredicaDoGaveteiro { item, corredica } => {
            *corredica_do_gaveteiro(r, *item).ok_or(ErroEdicao::ItemInexistente(*item))? =
                *corredica;
        }
        EdicaoDoMovel::PuxadorDoGaveteiro { item, puxador } => {
            *puxador_do_gaveteiro(r, *item).ok_or(ErroEdicao::ItemInexistente(*item))? = *puxador;
        }
        EdicaoDoMovel::FolhasDeCorrer { frente, folhas } => {
            if !(modelo::FOLHAS_MINIMAS..=modelo::FOLHAS_MAXIMAS).contains(&folhas.larguras.len()) {
                return Err(ErroEdicao::PortasDeCorrer(format!(
                    "a porta de correr precisa de {} a {} folhas, e o pedido tem {}",
                    modelo::FOLHAS_MINIMAS,
                    modelo::FOLHAS_MAXIMAS,
                    folhas.larguras.len()
                )));
            }
            for t in &folhas.larguras {
                match t {
                    Tamanho::Fixo(m) => {
                        posicao_positiva(*m, "largura da folha de correr")?;
                    }
                    Tamanho::Proporcao(0) => {
                        return Err(ErroEdicao::MedidaInvalida("proporção da folha de correr"));
                    }
                    Tamanho::Proporcao(_) => {}
                }
            }
            let f = r
                .trechos
                .iter_mut()
                .flat_map(|t| t.frentes.iter_mut())
                .find(|f| f.no == *frente)
                .ok_or(ErroEdicao::FrenteInexistente(*frente))?;
            if f.tipo != TipoFrente::Correr {
                return Err(ErroEdicao::PortasDeCorrer(format!(
                    "a frente {frente} não é de correr"
                )));
            }
            f.correr = Some(folhas.clone());
        }
        EdicaoDoMovel::RemoverItem { no } => {
            if !r
                .trechos
                .iter_mut()
                .any(|t| remover_item(&mut t.interior, *no))
            {
                return Err(ErroEdicao::ItemInexistente(*no));
            }
        }
        EdicaoDoMovel::AdicionarFrente {
            cobre,
            tipo,
            dobradica,
            puxador,
        } => {
            if cobre.is_empty() {
                return Err(ErroEdicao::FrenteSemVao);
            }
            // A frente fica no trecho dos vãos que cobre, e todos têm de ser do mesmo trecho.
            let existentes = r.nos_de_vao();
            for n in cobre {
                if !existentes.contains(n) {
                    return Err(ErroEdicao::VaoInexistente(*n));
                }
            }
            let trecho = r
                .trecho_do_no(cobre[0])
                .ok_or(ErroEdicao::VaoInexistente(cobre[0]))?;
            if cobre.iter().any(|n| r.trecho_do_no(*n) != Some(trecho)) {
                return Err(ErroEdicao::FrenteDeVariosTrechos);
            }
            let no = novo_no(r);
            let correr = (*tipo == TipoFrente::Correr).then(|| folhas_iniciais(&r.padrao));
            r.trechos[trecho].frentes.push(Frente {
                no,
                cobre: cobre.clone(),
                tipo: *tipo,
                sobreposicao: Sobreposicao::Total,
                // A porta de correr não tem dobradiça (a validação a recusaria).
                dobradica: if correr.is_some() { None } else { *dobradica },
                puxador: *puxador,
                pistao: None,
                ligacao: None,
                correr,
            });
        }
        EdicaoDoMovel::RemoverFrente { no } => {
            let trecho = r
                .trecho_do_no(*no)
                .ok_or(ErroEdicao::FrenteInexistente(*no))?;
            let frentes = &mut r.trechos[trecho].frentes;
            let antes = frentes.len();
            frentes.retain(|f| f.no != *no);
            if frentes.len() == antes {
                return Err(ErroEdicao::FrenteInexistente(*no));
            }
        }
        EdicaoDoMovel::Frente { no, alteracao } => {
            let padrao = r.padrao.clone();
            let f = r
                .trechos
                .iter_mut()
                .flat_map(|t| t.frentes.iter_mut())
                .find(|f| f.no == *no)
                .ok_or(ErroEdicao::FrenteInexistente(*no))?;
            match alteracao {
                AlteracaoDeFrente::Tipo(t) => {
                    f.tipo = *t;
                    // O pistão é só da frente basculante: trocar para outro tipo o tira, no
                    // mesmo passo, para o item não ficar preso à frente (e contado como
                    // usado) sem furar nada.
                    if *t != TipoFrente::Basculante {
                        f.pistao = None;
                    }
                    // A dobradiça de ligação é só da porta de canto: trocar para outro tipo a tira,
                    // no mesmo passo, como o pistão (senão a validação recusa a troca).
                    if *t != TipoFrente::PortaDeCanto {
                        f.ligacao = None;
                    }
                    // As folhas são só da frente de correr: nascem ao trocar para ela (sem
                    // dobradiça nem pistão) e somem ao trocar para outro tipo. Quem já era de
                    // correr e continua mantém as dela.
                    if *t == TipoFrente::Correr {
                        f.dobradica = None;
                        if f.correr.is_none() {
                            f.correr = Some(folhas_iniciais(&padrao));
                        }
                    } else {
                        f.correr = None;
                    }
                }
                AlteracaoDeFrente::Sobreposicao(s) => f.sobreposicao = *s,
                AlteracaoDeFrente::Dobradica(d) => f.dobradica = *d,
                AlteracaoDeFrente::Puxador(p) => f.puxador = *p,
                AlteracaoDeFrente::Pistao(p) => f.pistao = *p,
            }
        }
    }
    Ok(())
}

/// As folhas de uma frente de correr que acaba de nascer: `padrao.correr.folhas_padrao` folhas
/// proporcionais (de 2 a 6), na montagem do padrão (`padrao.correr.montagem_padrao`, por dentro
/// de fábrica), sem trilho nem roldanas (a sessão põe os do catálogo do projeto, se houver).
pub(crate) fn folhas_iniciais(padrao: &modelo::PadraoConstrutivo) -> FolhasDeCorrer {
    let n = usize::from(padrao.correr.folhas_padrao)
        .clamp(modelo::FOLHAS_MINIMAS, modelo::FOLHAS_MAXIMAS);
    FolhasDeCorrer {
        montagem: padrao.correr.montagem_padrao,
        larguras: vec![Tamanho::Proporcao(1); n],
        trilho: None,
        roldanas: None,
    }
}

/// Recusa a divisão de vão com cabideiro, como a da elevação: o tubo e os suportes são do vão
/// inteiro, e não há regra para dizer em qual parte eles ficam.
fn conferir_sem_cabideiro(no: u32, itens: &[Item]) -> Result<(), ErroEdicao> {
    if itens.iter().any(|i| matches!(i, Item::Cabideiro { .. })) {
        return Err(ErroEdicao::VaoOcupado {
            no,
            motivo: "tem cabideiro; tire-o antes de dividir",
        });
    }
    Ok(())
}

/// Divide o vão livre `no` em partes de `tamanhos` (da primeira à última). Confere antes de
/// mudar qualquer coisa e de gastar números de nó. Os itens do vão ficam na primeira parte
/// (na horizontal, a de cima): é o comportamento do painel, que não pede a posição da divisória.
fn dividir_vao(
    r: &mut Receita,
    no: u32,
    sentido: Sentido,
    tamanhos: Vec<Tamanho>,
) -> Result<(), ErroEdicao> {
    let partes = tamanhos.len();
    dividir_vao_distribuindo(r, no, sentido, tamanhos, |itens| {
        let mut por_parte = vec![Vec::new(); partes];
        por_parte[0] = itens;
        Ok(por_parte)
    })
}

/// Divide o vão livre `no` (um vão largo) em `partes` partes verticais `Proporcao(1)`. Cada parte
/// recebe uma cópia dos itens do vão. Se `frentes` é `Some(par)`, a frente própria do vão sai e
/// cada parte ganha uma frente (par de portas se `par`, senão porta única). Devolve os nós dos
/// vãos das partes, na ordem. Confere tudo antes de gastar nó de número: erro = nada muda.
pub(crate) fn dividir_vao_largo(
    r: &mut Receita,
    no: u32,
    partes: u8,
    frentes: Option<bool>,
) -> Result<Vec<u32>, ErroEdicao> {
    let trecho = trecho_do_vao(r, no).ok_or(ErroEdicao::VaoInexistente(no))?;
    let nivel = nivel_do_vao_na_receita(r, no).ok_or(ErroEdicao::VaoInexistente(no))?;
    let itens = match vao_na_receita(r, no) {
        Some(Vao {
            conteudo: Conteudo::Livre(itens),
            ..
        }) => itens.clone(),
        Some(_) => return Err(ErroEdicao::VaoDividido(no)),
        None => return Err(ErroEdicao::VaoInexistente(no)),
    };
    if !(2..=MAXIMO_DE_PARTES).contains(&partes) {
        return Err(ErroEdicao::PartesInvalidas(partes));
    }
    if nivel + 1 > PROFUNDIDADE_MAXIMA_VAOS {
        return Err(ErroEdicao::ProfundidadeMaxima);
    }
    if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
        return Err(ErroEdicao::VaoOcupado {
            no,
            motivo: "tem gaveteiro; tire-o antes de dividir",
        });
    }
    // Cada parte receberia uma cópia do cabideiro: recusa, como a divisão do painel.
    conferir_sem_cabideiro(no, &itens)?;
    // Sem frente própria, o erro leva o nó do vão (não o da frente, que não existe). É um erro
    // interno: a sessão só pede `Some` para o vão que já tem frente própria, então só reprova a
    // tentativa, sem chegar à pessoa.
    let posicao_da_frente = match frentes {
        Some(_) => Some(
            crate::vaos_largos::posicao_da_frente_propria(&r.trechos[trecho], no)
                .ok_or(ErroEdicao::FrenteInexistente(no))?,
        ),
        None => None,
    };

    // Numeração: para cada parte, o nó do vão e um nó por item copiado; depois, um nó por frente.
    let mut nos_das_partes = Vec::with_capacity(usize::from(partes));
    let mut partes_novas = Vec::with_capacity(usize::from(partes));
    for _ in 0..partes {
        let no_da_parte = novo_no(r);
        let mut copia = Vec::with_capacity(itens.len());
        for item in &itens {
            copia.push(com_no(item, novo_no(r)));
        }
        nos_das_partes.push(no_da_parte);
        partes_novas.push(Parte::nova(
            Tamanho::Proporcao(1),
            Vao {
                no: no_da_parte,
                conteudo: Conteudo::Livre(copia),
            },
        ));
    }
    let nos_das_frentes: Vec<u32> = match frentes {
        Some(_) => (0..partes).map(|_| novo_no(r)).collect(),
        None => Vec::new(),
    };

    let vao = achar_vao_na_receita(r, no).ok_or(ErroEdicao::VaoInexistente(no))?;
    vao.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: partes_novas,
    };

    // A frente própria sai e as novas entram na posição dela, na ordem das partes.
    if let (Some(par), Some(posicao)) = (frentes, posicao_da_frente) {
        let trecho_r = &mut r.trechos[trecho];
        let antiga = trecho_r.frentes.remove(posicao);
        let metade = usize::from(partes) / 2;
        let novas = nos_das_frentes.iter().zip(&nos_das_partes).enumerate().map(
            |(i, (&no_frente, &no_parte))| Frente {
                no: no_frente,
                cobre: vec![no_parte],
                tipo: if par {
                    TipoFrente::ParDePortas
                } else {
                    TipoFrente::Porta {
                        lado: if i < metade {
                            LadoPorta::Esquerda
                        } else {
                            LadoPorta::Direita
                        },
                    }
                },
                sobreposicao: antiga.sobreposicao,
                dobradica: antiga.dobradica,
                puxador: antiga.puxador,
                pistao: None,
                correr: None,
                ligacao: None,
            },
        );
        trecho_r.frentes.splice(posicao..posicao, novas);
    }
    Ok(nos_das_partes)
}

/// A frente própria (porta única) do vão `no` vira `ParDePortas`. O resto dela não muda.
/// Sem frente própria, o erro leva o nó do vão (como em [`dividir_vao_largo`]): erro interno, que
/// só reprova a tentativa.
pub(crate) fn par_na_frente_do_vao(r: &mut Receita, no: u32) -> Result<(), ErroEdicao> {
    let trecho = trecho_do_vao(r, no).ok_or(ErroEdicao::VaoInexistente(no))?;
    let posicao = crate::vaos_largos::posicao_da_frente_propria(&r.trechos[trecho], no)
        .ok_or(ErroEdicao::FrenteInexistente(no))?;
    let frente = &mut r.trechos[trecho].frentes[posicao];
    if matches!(frente.tipo, TipoFrente::Porta { .. }) {
        frente.tipo = TipoFrente::ParDePortas;
    }
    Ok(())
}

/// O vão de nó `no` da receita (qualquer trecho), para ler.
fn vao_na_receita(r: &Receita, no: u32) -> Option<&Vao> {
    fn procurar(vao: &Vao, no: u32) -> Option<&Vao> {
        if vao.no == no {
            return Some(vao);
        }
        match &vao.conteudo {
            Conteudo::Livre(_) => None,
            Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| procurar(&p.vao, no)),
        }
    }
    r.trechos.iter().find_map(|t| procurar(&t.interior, no))
}

/// O mesmo item com o número `no` (o resto igual): a cópia de um item do vão numa parte.
fn com_no(item: &Item, no: u32) -> Item {
    let mut copia = item.clone();
    match &mut copia {
        Item::PrateleiraFixa { no: n, .. }
        | Item::PrateleirasRegulaveis { no: n, .. }
        | Item::Gaveteiro { no: n, .. }
        | Item::FerragemDeCanto { no: n, .. }
        | Item::Cabideiro { no: n, .. } => *n = no,
    }
    copia
}

/// A divisão **em posição dada** (a da elevação, [`EdicaoDoMovel::DividirVaoEm`]). A pessoa vê
/// o vão e escolhe a posição exata da chapa, então **nenhuma peça que já está nele muda de
/// lugar sem aviso**:
///
/// - vão com **gaveteiro** (ocupa o vão inteiro, com as frentes): recusado nos dois sentidos
///   ("tire-o antes de dividir");
/// - **vertical**: os itens ficam na parte da esquerda, na mesma altura;
/// - **horizontal** (as partes vão de cima para baixo: a de cima proporcional, a de baixo
///   fixa): cada **prateleira fixa** vai para a parte onde ela está fisicamente. A altura dela é
///   medida do piso da parte, então a que fica embaixo mantém a altura (o piso é o mesmo) e a
///   que fica em cima perde `fixa + espessura` (o piso subiu), e as duas continuam
///   **exatamente na mesma posição absoluta**. A chapa nova que cortaria uma prateleira, ou
///   ficaria a menos de [`FOLGA_MINIMA`] dela, é recusada, e a prateleira de altura
///   proporcional também (a posição dela depende das outras). As **prateleiras reguláveis**
///   (que se distribuem por igual no vão) vão para a parte de baixo, na mesma quantidade;
/// - a parte que recebe os itens precisa comportá-los ([`conferir_o_destino_dos_itens`]): a da
///   esquerda com 50 mm, na vertical; a de baixo com espaço para as reguláveis, na horizontal.
///   Senão, recusa.
///
/// `espessura` é a da chapa da caixa do trecho (a da divisória). O `DividirVao` do painel
/// (`dividir_vao`) não passa por aqui e segue como era: itens na primeira parte.
fn dividir_vao_em(
    r: &mut Receita,
    no: u32,
    sentido: Sentido,
    fixa: Medida,
    espessura: Medida,
) -> Result<(), ErroEdicao> {
    if let Ok(itens) = vao_livre(r, no) {
        if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
            return Err(ErroEdicao::VaoOcupado {
                no,
                motivo: "tem gaveteiro; tire-o antes de dividir",
            });
        }
        conferir_sem_cabideiro(no, itens)?;
        // A parte que recebe os itens (a da esquerda na vertical; as reguláveis, a de baixo na
        // horizontal) tem de comportá-los: sem isso eles viram peças de poucos milímetros.
        let lidos = ItensDoVao::dos_itens(itens, espessura);
        conferir_o_destino_dos_itens(sentido, fixa, espessura, &lidos)?;
    }
    match sentido {
        Sentido::Vertical => dividir_vao(
            r,
            no,
            sentido,
            vec![Tamanho::Fixo(fixa), Tamanho::Proporcao(1)],
        ),
        Sentido::Horizontal => dividir_vao_distribuindo(
            r,
            no,
            sentido,
            vec![Tamanho::Proporcao(1), Tamanho::Fixo(fixa)],
            |itens| {
                let lidos = ItensDoVao::dos_itens(&itens, espessura);
                conferir_contra_as_prateleiras(no, "a divisória", fixa, espessura, &lidos)?;
                let (mut em_cima, mut embaixo) = (Vec::new(), Vec::new());
                for item in itens {
                    match item {
                        Item::PrateleiraFixa {
                            no: n,
                            altura: Tamanho::Fixo(h),
                        } => {
                            let topo = h.arredondar_decimo();
                            if topo - espessura >= fixa + espessura {
                                // Acima da divisória: o piso da parte de cima é a face de cima
                                // dela.
                                em_cima.push(Item::PrateleiraFixa {
                                    no: n,
                                    altura: Tamanho::Fixo(topo - (fixa + espessura)),
                                });
                            } else {
                                embaixo.push(Item::PrateleiraFixa {
                                    no: n,
                                    altura: Tamanho::Fixo(topo),
                                });
                            }
                        }
                        outro => embaixo.push(outro),
                    }
                }
                Ok(vec![em_cima, embaixo])
            },
        ),
    }
}

/// Divide o vão livre `no` em partes de `tamanhos`, entregando os itens do vão a
/// `distribuir`, que devolve os itens de cada parte (na ordem das partes) ou recusa. Nada muda
/// (nem os números de nó) se qualquer conferência falhar.
fn dividir_vao_distribuindo(
    r: &mut Receita,
    no: u32,
    sentido: Sentido,
    tamanhos: Vec<Tamanho>,
    distribuir: impl FnOnce(Vec<Item>) -> Result<Vec<Vec<Item>>, ErroEdicao>,
) -> Result<(), ErroEdicao> {
    let nivel = nivel_do_vao_na_receita(r, no).ok_or(ErroEdicao::VaoInexistente(no))?;
    if nivel + 1 > PROFUNDIDADE_MAXIMA_VAOS {
        return Err(ErroEdicao::ProfundidadeMaxima);
    }
    // Confere antes de gastar números de nó.
    let itens = vao_livre(r, no)?.clone();
    conferir_sem_cabideiro(no, &itens)?;
    let por_parte = distribuir(itens)?;
    debug_assert_eq!(por_parte.len(), tamanhos.len());
    let numeros: Vec<u32> = tamanhos.iter().map(|_| novo_no(r)).collect();
    let vao = achar_vao_na_receita(r, no).expect("conferido acima");
    let partes_novas: Vec<Parte> = numeros
        .into_iter()
        .zip(tamanhos)
        .zip(por_parte)
        .map(|((n, tamanho), itens)| {
            Parte::nova(
                tamanho,
                Vao {
                    no: n,
                    conteudo: Conteudo::Livre(itens),
                },
            )
        })
        .collect();
    vao.conteudo = Conteudo::Dividido {
        sentido,
        partes: partes_novas,
    };
    Ok(())
}

/// As partes da divisão que tem o vão `no` como uma das partes (as irmãs dele, ele incluído).
/// `None` se `no` não é parte de nenhuma divisão (a raiz, ou um número que não existe).
fn partes_irmas(vao: &mut Vao, no: u32) -> Option<&mut Vec<Parte>> {
    let Conteudo::Dividido { partes, .. } = &mut vao.conteudo else {
        return None;
    };
    if partes.iter().any(|p| p.vao.no == no) {
        return Some(partes);
    }
    partes.iter_mut().find_map(|p| partes_irmas(&mut p.vao, no))
}

/// Troca o tamanho da parte cujo vão é `no`. Devolve se achou.
fn troca_tamanho(vao: &mut Vao, no: u32, tamanho: Tamanho) -> bool {
    if let Conteudo::Dividido { partes, .. } = &mut vao.conteudo {
        for p in partes {
            if p.vao.no == no {
                p.tamanho = tamanho;
                return true;
            }
            if troca_tamanho(&mut p.vao, no, tamanho) {
                return true;
            }
        }
    }
    false
}

/// Tira o item de número `no`. Devolve se achou.
fn remover_item(vao: &mut Vao, no: u32) -> bool {
    match &mut vao.conteudo {
        Conteudo::Livre(itens) => {
            let antes = itens.len();
            itens.retain(|i| i.no() != no);
            itens.len() != antes
        }
        Conteudo::Dividido { partes, .. } => {
            partes.iter_mut().any(|p| remover_item(&mut p.vao, no))
        }
    }
}

// ------------------------------------------------------------------ leitura para o painel

/// Um material da receita, com o nome para mostrar.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDoMovel {
    pub id: Id<Material>,
    pub nome: String,
    /// Espessura em mm, para chapas e fitas.
    pub espessura_mm: Option<f64>,
    pub cor: Option<[u8; 3]>,
}

/// O que há num vão, para o painel.
#[derive(Clone, Debug, PartialEq)]
pub enum ConteudoDoVao {
    /// Vão livre, com os itens (nó e frase).
    Livre(Vec<(u32, String)>),
    Dividido {
        sentido: Sentido,
        partes: usize,
    },
}

/// O texto da linha do item de cabideiro no painel do vão.
pub const TEXTO_DO_CABIDEIRO: &str = "Cabideiro";

/// O cabideiro de um vão livre, como o painel do vão o mostra: o nó do item, o tubo e o
/// suporte escolhidos (`None` = sem suporte) e a distância do topo (`None` = a da regra).
#[derive(Clone, Debug, PartialEq)]
pub struct CabideiroDaLinha {
    pub item: u32,
    pub tubo: Id<ItemFerragem>,
    pub suporte: Option<Id<ItemFerragem>>,
    pub distancia_topo: Option<Medida>,
}

/// Uma linha da árvore de vãos.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeVao {
    pub no: u32,
    /// Posição do trecho a que o vão pertence (0 = "A"). Com mais de um trecho, o rótulo do
    /// vão começa pela letra dele (S8).
    pub trecho: usize,
    /// Profundidade na árvore (0 = o vão da caixa).
    pub nivel: usize,
    /// O tamanho que esta parte tem dentro do vão dividido (`None` na raiz).
    pub tamanho: Option<Tamanho>,
    pub conteudo: ConteudoDoVao,
    /// O gaveteiro do vão livre: o número de nó dele e a altura de cada frente de gaveta, de
    /// cima para baixo (`None` se o vão não tem gaveteiro ou está dividido).
    pub frentes_do_gaveteiro: Option<(u32, Vec<Tamanho>)>,
    /// O cabideiro do vão livre (`None` se não tem ou o vão está dividido).
    pub cabideiro: Option<CabideiroDaLinha>,
    /// A altura que cada frente de gaveta tem **na peça gerada** (do mesmo tamanho e na mesma
    /// ordem de `frentes_do_gaveteiro`; vazio sem gaveteiro). `None` se a peça não existe
    /// (o motor não a gerou). Difere da pedida quando a medida mudou por outro caminho (a
    /// altura do móvel, por exemplo) ou há ajuste manual na peça.
    pub alturas_geradas: Vec<Option<Medida>>,
}

/// Uma linha da lista de frentes.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeFrente {
    pub no: u32,
    /// Posição do trecho a que a frente pertence (0 = "A"); ver [`LinhaDeVao::trecho`].
    pub trecho: usize,
    pub tipo: TipoFrente,
    pub sobreposicao: Sobreposicao,
    pub cobre: Vec<u32>,
    pub dobradica: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
    pub pistao: Option<Id<ItemFerragem>>,
    /// Quantas folhas a frente de correr tem (`None` nas outras frentes).
    pub folhas: Option<usize>,
    /// A frente de correr é montada **por fora** da caixa (falso por dentro e nas outras frentes).
    pub por_fora: bool,
}

/// Um canto da receita, para o painel (F2b). No L os dois sentidos (a virada e quem passa) são
/// editáveis; no U `passa` é fixo (o trecho do meio passa nos dois cantos) e a virada só troca
/// as duas juntas (`virada_editavel_sozinha = false`).
#[derive(Clone, Debug, PartialEq)]
pub struct ParametrosDoCanto {
    /// Posição do canto na receita (0 = entre "A" e "B").
    pub indice: usize,
    /// Os nomes dos dois trechos do canto, por exemplo `("A", "B")`.
    pub trechos: (String, String),
    pub virada: Lado,
    pub passa: Passa,
    pub tipo: TipoDeCanto,
    pub regua: Medida,
    pub passa_editavel: bool,
    pub virada_editavel_sozinha: bool,
}

/// Tudo o que o painel "Propriedades do móvel" mostra de um móvel paramétrico.
#[derive(Clone, Debug, PartialEq)]
pub struct ParametrosDoMovel {
    pub movel: Id<Movel>,
    pub nome: String,
    /// O trecho a que pertencem a largura, altura, profundidade, materiais, tampo, base e
    /// laterais abaixo (0 = "A").
    pub trecho: usize,
    /// Quantos trechos o móvel tem.
    pub trechos: usize,
    pub largura: Medida,
    /// A altura da caixa, **sem os pés ou o rodapé** (`Caixa::altura`).
    pub altura: Medida,
    /// A altura total do móvel, com os pés ou o rodapé da base: a que o painel mostra e edita
    /// (ver [`EdicaoDoMovel::AlturaTotal`]).
    pub altura_total: Medida,
    pub profundidade: Medida,
    pub material_caixa: Option<MaterialDoMovel>,
    pub material_fundo: Option<MaterialDoMovel>,
    pub material_frente: Option<MaterialDoMovel>,
    pub fita_caixa: Option<MaterialDoMovel>,
    pub fita_frente: Option<MaterialDoMovel>,
    pub tampo: Tampo,
    pub base: Base,
    pub lateral_a_vista: [bool; 2],
    pub juncao: JuncaoCaixa,
    pub fundo: Fundo,
    pub vaos: Vec<LinhaDeVao>,
    /// Os tubos e os suportes de cabideiro do projeto (para escolher no painel do vão), em ordem
    /// de nome.
    pub tubos_de_cabideiro: Vec<(Id<ItemFerragem>, String)>,
    pub suportes_de_cabideiro: Vec<(Id<ItemFerragem>, String)>,
    pub frentes: Vec<LinhaDeFrente>,
    /// Os cantos da receita, na ordem (`cantos[i]` liga os trechos `i` e `i + 1`); vazio no
    /// móvel de um trecho. A tela (F2b-2) mostra um painel por canto.
    pub cantos: Vec<ParametrosDoCanto>,
    /// A receita foi gerada por uma versão anterior do motor: o painel oferece recalcular.
    pub motor_defasado: bool,
    /// Ajustes manuais que o móvel guarda (preservados a cada recálculo).
    pub ajustes_manuais: usize,
    /// Quantos vãos largos o botão 'Dividir vãos largos' dividiria.
    pub vaos_largos: usize,
}

pub(crate) fn material_do_movel(projeto: &Projeto, id: Id<Material>) -> Option<MaterialDoMovel> {
    let m = projeto.obter(id)?;
    Some(MaterialDoMovel {
        id,
        nome: m.nome.clone(),
        espessura_mm: m.espessura().map(Medida::mm),
        cor: m.cor,
    })
}

fn linhas_de_vao(
    vao: &Vao,
    trecho: usize,
    nivel: usize,
    tamanho: Option<Tamanho>,
    espessura: Medida,
    saida: &mut Vec<LinhaDeVao>,
) {
    match &vao.conteudo {
        Conteudo::Livre(itens) => saida.push(LinhaDeVao {
            cabideiro: itens.iter().find_map(|i| match i {
                Item::Cabideiro {
                    no,
                    tubo,
                    suporte,
                    distancia_topo,
                } => Some(CabideiroDaLinha {
                    item: *no,
                    tubo: *tubo,
                    suporte: *suporte,
                    distancia_topo: *distancia_topo,
                }),
                _ => None,
            }),
            no: vao.no,
            trecho,
            nivel,
            tamanho,
            frentes_do_gaveteiro: itens.iter().find_map(|item| match item {
                Item::Gaveteiro { no, frentes, .. } => Some((*no, frentes.clone())),
                _ => None,
            }),
            alturas_geradas: Vec::new(),
            conteudo: ConteudoDoVao::Livre(
                itens
                    .iter()
                    .map(|i| {
                        let texto = match i {
                            Item::PrateleiraFixa { altura, .. } => match altura {
                                // O mesmo número que a pessoa digitou: o vão livre embaixo.
                                Tamanho::Fixo(m) => format!(
                                    "Prateleira fixa, vão livre de {} embaixo",
                                    vao_livre_embaixo(*m, espessura)
                                ),
                                Tamanho::Proporcao(_) => "Prateleira fixa".to_owned(),
                            },
                            Item::PrateleirasRegulaveis { quantidade, .. } => format!(
                                "{quantidade} {}",
                                if *quantidade == 1 {
                                    "prateleira regulável"
                                } else {
                                    "prateleiras reguláveis"
                                }
                            ),
                            Item::FerragemDeCanto { .. } => "Ferragem de canto".to_owned(),
                            Item::Cabideiro { .. } => TEXTO_DO_CABIDEIRO.to_owned(),
                            Item::Gaveteiro { frentes, .. } => format!(
                                "Gaveteiro de {} {}",
                                frentes.len(),
                                if frentes.len() == 1 {
                                    "gaveta"
                                } else {
                                    "gavetas"
                                }
                            ),
                        };
                        (i.no(), texto)
                    })
                    .collect(),
            ),
        }),
        Conteudo::Dividido { sentido, partes } => {
            saida.push(LinhaDeVao {
                no: vao.no,
                trecho,
                nivel,
                tamanho,
                cabideiro: None,
                frentes_do_gaveteiro: None,
                alturas_geradas: Vec::new(),
                conteudo: ConteudoDoVao::Dividido {
                    sentido: *sentido,
                    partes: partes.len(),
                },
            });
            for p in partes {
                linhas_de_vao(&p.vao, trecho, nivel + 1, Some(p.tamanho), espessura, saida);
            }
        }
    }
}

/// A altura da peça gerada da frente de gaveta `indice` do gaveteiro `item` (a extensão em Z).
fn altura_da_frente_de_gaveta(
    projeto: &Projeto,
    movel: Id<Movel>,
    item: u32,
    indice: usize,
) -> Option<Medida> {
    let (_, chapa) = projeto.chapas_do_movel(movel).find(|(_, c)| {
        c.chave().is_some_and(|k| {
            k.no == item
                && k.papel == modelo::Papel::FrenteGaveta
                && usize::from(k.indice) == indice
        })
    })?;
    let caixa = chapas::geometria::caixa_envolvente(chapa).ok()?;
    Some(caixa.max[2] - caixa.min[2])
}

/// O que o painel mostra do móvel (a caixa do trecho 0, "A"), ou `None` se o móvel não existe
/// ou é livre.
pub fn parametros(projeto: &Projeto, movel: Id<Movel>) -> Option<ParametrosDoMovel> {
    parametros_do_trecho(projeto, movel, 0)
}

/// O que o painel mostra do móvel, com a caixa do trecho `trecho`. Os vãos e as frentes são os
/// de **todos** os trechos (os números de nó são únicos no móvel). `None` se o móvel não existe,
/// é livre ou não tem o trecho.
pub fn parametros_do_trecho(
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: usize,
) -> Option<ParametrosDoMovel> {
    let m = projeto.obter(movel)?;
    let r = m.receita.as_ref()?;
    let t = r.trecho(trecho)?;
    let caixa = &t.caixa;
    let mut vaos = Vec::new();
    for (posicao, outro) in r.trechos.iter().enumerate() {
        let espessura = projeto
            .obter(outro.caixa.material_caixa)
            .and_then(Material::espessura)
            .unwrap_or(Medida::ZERO);
        linhas_de_vao(&outro.interior, posicao, 0, None, espessura, &mut vaos);
    }
    for v in &mut vaos {
        if let Some((item, frentes)) = &v.frentes_do_gaveteiro {
            v.alturas_geradas = (0..frentes.len())
                .map(|i| altura_da_frente_de_gaveta(projeto, movel, *item, i))
                .collect();
        }
    }
    let com_nome = |pred: fn(&RegraFuracao) -> bool| -> Vec<(Id<ItemFerragem>, String)> {
        let mut v: Vec<_> = projeto
            .itens_ferragem()
            .iter()
            .filter(|(_, i)| pred(&i.regra))
            .map(|(id, i)| (id, i.nome.clone()))
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    };
    Some(ParametrosDoMovel {
        movel,
        nome: m.nome.clone(),
        tubos_de_cabideiro: com_nome(|g| matches!(g, RegraFuracao::TuboCabideiro(_))),
        suportes_de_cabideiro: com_nome(|g| matches!(g, RegraFuracao::SuporteCabideiro(_))),
        trecho,
        trechos: r.trechos.len(),
        largura: caixa.largura,
        altura: caixa.altura,
        altura_total: altura_total(caixa),
        profundidade: caixa.profundidade,
        material_caixa: material_do_movel(projeto, caixa.material_caixa),
        material_fundo: material_do_movel(projeto, caixa.material_fundo),
        material_frente: material_do_movel(projeto, caixa.material_frente),
        fita_caixa: caixa
            .material_fita_caixa
            .and_then(|id| material_do_movel(projeto, id)),
        fita_frente: caixa
            .material_fita_frente
            .and_then(|id| material_do_movel(projeto, id)),
        tampo: caixa.tampo,
        base: caixa.base,
        lateral_a_vista: caixa.lateral_a_vista,
        juncao: r.padrao.juncao,
        fundo: r.padrao.fundo,
        vaos,
        frentes: r
            .trechos
            .iter()
            .enumerate()
            .flat_map(|(i, t)| t.frentes.iter().map(move |f| (i, f)))
            .map(|(trecho, f)| LinhaDeFrente {
                no: f.no,
                trecho,
                tipo: f.tipo,
                sobreposicao: f.sobreposicao,
                cobre: f.cobre.clone(),
                dobradica: f.dobradica,
                puxador: f.puxador,
                pistao: f.pistao,
                folhas: f.correr.as_ref().map(|c| c.larguras.len()),
                por_fora: f
                    .correr
                    .as_ref()
                    .is_some_and(|c| c.montagem == modelo::MontagemCorrer::Externa),
            })
            .collect(),
        cantos: parametros_dos_cantos(r),
        motor_defasado: r.motor != chapas::VERSAO_MOTOR,
        ajustes_manuais: m.ajustes.len(),
        vaos_largos: crate::vaos_largos::vaos_largos(projeto, movel).len(),
    })
}

/// O prefixo do rótulo de um vão ou frente no painel (S8): com mais de um trecho, a letra do
/// trecho e " · " ("B · Vão 3"); com um trecho, nada (o rótulo é o de sempre).
pub fn prefixo_do_trecho(trecho: usize, trechos: usize) -> String {
    if trechos > 1 {
        format!("{} · ", modelo::nome_do_trecho(trecho))
    } else {
        String::new()
    }
}

/// Os cantos da receita para o painel (ver [`ParametrosDoCanto`]). No L, os dois são editáveis;
/// no U, `passa` é fixo e a virada não sai sozinha.
fn parametros_dos_cantos(r: &Receita) -> Vec<ParametrosDoCanto> {
    let em_u = r.trechos.len() == 3;
    r.cantos
        .iter()
        .enumerate()
        .map(|(i, c)| ParametrosDoCanto {
            indice: i,
            trechos: (modelo::nome_do_trecho(i), modelo::nome_do_trecho(i + 1)),
            virada: c.virada,
            passa: c.passa,
            tipo: c.tipo,
            regua: c.regua,
            passa_editavel: !em_u,
            virada_editavel_sozinha: !em_u,
        })
        .collect()
}

// ------------------------------------------------------------------ inserir da biblioteca

/// Altura da base do aéreo e do nicho, em mm (proposta do programador).
const ALTURA_DA_BASE_DO_AEREO: f64 = 1500.0;
/// Altura do topo dos aéreos, em mm: a base do aéreo comum mais os 700 dele. O aéreo
/// basculante é posto de modo que o topo dele fique aí (decisão do dono do produto).
const TOPO_DOS_AEREOS: f64 = 2200.0;

/// Os pontos de partida da biblioteca: o mesmo motor de caixa com valores diferentes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PontoDePartida {
    /// 800 × 720 × 560, tampo em travessas, pés com rodapé.
    Balcao,
    /// 800 × 700 × 350, suspenso.
    Aereo,
    /// 600 × 2100 × 560.
    Torre,
    /// 600 × 720 × 560, gaveteiro de 3 gavetas na proporção 1 : 1 : 2, sem prateleiras.
    Gaveteiro,
    /// 1000 × 720 × 560, a metade esquerda com prateleira e porta, a direita com 3 gavetas.
    BalcaoMisto,
    /// 800 × 350 × 350, suspenso, com uma porta basculante (dobradiças em cima e um pistão em
    /// cada lateral); o topo fica a 2200 mm, como o do aéreo.
    AereoBasculante,
    /// 600 × 350 × 350, aberto (sem frente nem prateleira), suspenso na parede com a base a
    /// 1500 mm, como o aéreo.
    Nicho,
    /// 800 × 720 × 560, o balcão sem prateleira, com par de portas.
    BalcaoDePia,
    /// 1800 × 2400 × 560 (proposta), tampo inteiro e pés, duas folhas de correr com trilho e
    /// roldanas do catálogo (a montagem é a do padrão: por dentro de fábrica, com o interior
    /// recuado para o trilho).
    RoupeiroDeCorrer,
    /// Balcão em L (F2b): A 1500 × 720 × 560 passa, B 1000 × 720 × 560 para do lado direito, com
    /// a régua do padrão. Cada trecho tem o do balcão reto.
    BalcaoEmL,
    /// Roupeiro em L (F2b, proposta): A 1800 × 2200 × 600 passa, B 1200 × 2200 × 600 para.
    RoupeiroEmL,
    /// Roupeiro em U (F2b, proposta): A 1200 e C 1200 × 2200 × 600 param nas duas pontas do B
    /// 2000 × 2200 × 600, que passa nos dois cantos.
    RoupeiroEmU,
    /// Aéreo em L (onda 1): A 1200 passa e B 800 para do lado direito, a 1500 mm do piso como o
    /// aéreo; 700 de altura, 350 de profundidade, canto cego. 2 prateleiras por vão e portas.
    AereoEmL,
    /// Balcão em L com canto aberto (onda 1): o de 1500 + 1000 com a régua e a parte de canto
    /// aberta; 1 prateleira e portas, a caixa de 720 do balcão. Decisão aceita (achado 2 da
    /// revisão): o trecho B tem tampo inteiro, e não travessas, para o canto ficar fechado sem
    /// pendência (com travessas o motor dá `ReceitaAdaptada`); ver `balcao_em_l_aberto`.
    BalcaoEmLAberto,
    /// Closet em L sem portas (onda 1): 1600 + 1200 de torre, canto aberto. Sem frentes; o
    /// interior é de closet (cabideiro e um gaveteiro de 3 gavetas no trecho A; no B, uma coluna
    /// de cabideiro). A parte de canto do A leva 5 prateleiras de canto em L. Abaixo de ~1200 mm
    /// de altura o maleiro de 400 e o gavetão de 600 não cabem (o motor dá pendência).
    ClosetEmL,
    /// Estante em L (onda 1): 1200 + 1000 de torre, canto aberto, 300 de profundidade e 4
    /// prateleiras por vão, sem frentes.
    EstanteEmL,
    /// Bancada de banheiro em L (onda 1): 1200 + 800 de balcão, sem fundo, canto cego. O A é o
    /// vão da pia (sem prateleira); o B tem 1 prateleira e porta.
    BancadaBanheiroEmL,
    /// Roupeiro em L de correr (onda 1): 1800 + 1200 de torre, canto cego, com portas de correr
    /// em cada trecho (a parte do canto cego fica sem frente, escondida pelo B).
    RoupeiroEmLDeCorrer,
    /// Balcão de canto com porta em L (onda 2): A 900 passa, B 340 para à direita, de balcão de
    /// 720 × 560 com canto aberto e régua 0. A tem 1 prateleira regulável coberta pela porta de
    /// canto (dobradiça, puxador e dobradiça de ligação); B é uma raiz livre, vazia e sem frente.
    BalcaoDeCantoPortaEmL,
    /// Aéreo de canto com porta em L (onda 2): A 600 passa, B 250 para, de aéreo de 700 × 350 com
    /// canto aberto e régua 0, suspenso com a base a 1500 mm. A tem 2 prateleiras, coberta pela
    /// porta de canto em L; B é vazio e sem frente.
    AereoDeCantoPortaEmL,
    /// Balcão de canto com carrossel (onda 2): o de porta em L, com a ferragem de canto (carrossel)
    /// no vão de A no lugar da prateleira. Tampo inteiro nos dois trechos, para a base e o tampo
    /// do vão receberem os furos.
    BalcaoDeCantoComCarrossel,
    /// Balcão cego com canto mágico (onda 2): A 1100 passa, B 1000 para, de balcão de 720 × 560 com
    /// canto cego e a régua do padrão. A é uma raiz livre com a ferragem de canto (canto mágico),
    /// coberta pela porta de canto (só a folha de A; no cego não há dobradiça de ligação). B é o
    /// trecho do balcão em L, com 1 prateleira e portas.
    BalcaoCegoComCantoMagico,
    /// Balcão de canto diagonal (onda 3): A 900 passa, B 340 para à direita, de balcão de 720 × 560
    /// com canto diagonal a 45°. A tem 1 prateleira regulável coberta por uma porta de uma folha
    /// (dobradiça e puxador); B é uma raiz livre, vazia e sem frente. Ver `modulo_diagonal`.
    BalcaoDiagonal,
    /// Aéreo de canto diagonal (onda 3): A 600 passa, B 250 para à direita, de aéreo de 700 × 350
    /// suspenso com a base a 1500 mm. A tem 2 prateleiras reguláveis, coberta por uma porta de uma
    /// folha; B é vazio e sem frente. Ver `modulo_diagonal`.
    AereoDiagonal,
    /// Roupeiro de canto diagonal (onda 3): A 1000 passa, B 400 para à direita, de torre de 2200 ×
    /// 600 com canto diagonal a 45°. A tem 4 prateleiras reguláveis, coberta por uma porta de uma
    /// folha; B é vazio e sem frente. Ver `modulo_diagonal`.
    RoupeiroDiagonal,
}

impl PontoDePartida {
    pub const TODOS: [PontoDePartida; 25] = [
        PontoDePartida::Balcao,
        PontoDePartida::Aereo,
        PontoDePartida::Torre,
        PontoDePartida::Gaveteiro,
        PontoDePartida::BalcaoMisto,
        PontoDePartida::AereoBasculante,
        PontoDePartida::Nicho,
        PontoDePartida::BalcaoDePia,
        PontoDePartida::RoupeiroDeCorrer,
        PontoDePartida::BalcaoEmL,
        PontoDePartida::RoupeiroEmL,
        PontoDePartida::RoupeiroEmU,
        PontoDePartida::AereoEmL,
        PontoDePartida::BalcaoEmLAberto,
        PontoDePartida::ClosetEmL,
        PontoDePartida::EstanteEmL,
        PontoDePartida::BancadaBanheiroEmL,
        PontoDePartida::RoupeiroEmLDeCorrer,
        PontoDePartida::BalcaoDeCantoPortaEmL,
        PontoDePartida::AereoDeCantoPortaEmL,
        PontoDePartida::BalcaoDeCantoComCarrossel,
        PontoDePartida::BalcaoCegoComCantoMagico,
        PontoDePartida::BalcaoDiagonal,
        PontoDePartida::AereoDiagonal,
        PontoDePartida::RoupeiroDiagonal,
    ];

    /// Quantos trechos o ponto de partida monta: 1 para os retos, 2 para o L e 3 para o U (F2b).
    pub fn trechos(self) -> usize {
        match self {
            Self::BalcaoEmL
            | Self::RoupeiroEmL
            | Self::AereoEmL
            | Self::BalcaoEmLAberto
            | Self::ClosetEmL
            | Self::EstanteEmL
            | Self::BancadaBanheiroEmL
            | Self::RoupeiroEmLDeCorrer
            | Self::BalcaoDeCantoPortaEmL
            | Self::AereoDeCantoPortaEmL
            | Self::BalcaoDeCantoComCarrossel
            | Self::BalcaoCegoComCantoMagico
            | Self::BalcaoDiagonal
            | Self::AereoDiagonal
            | Self::RoupeiroDiagonal => 2,
            Self::RoupeiroEmU => 3,
            _ => 1,
        }
    }

    /// Fica pendurado na parede, em vez de apoiado no piso.
    pub fn suspenso(self) -> bool {
        matches!(
            self,
            Self::Aereo
                | Self::AereoBasculante
                | Self::Nicho
                | Self::AereoEmL
                | Self::AereoDeCantoPortaEmL
                | Self::AereoDiagonal
        )
    }

    /// É um dos pontos de canto diagonal (onda 3): o canto a 45° (ou o da régua fora de 45°,
    /// que dá a pendência do ângulo). Os três são em L.
    pub fn diagonal(self) -> bool {
        matches!(
            self,
            Self::BalcaoDiagonal | Self::AereoDiagonal | Self::RoupeiroDiagonal
        )
    }

    /// Altura da base do móvel em relação ao piso, em mm, para uma caixa de `altura_da_caixa`
    /// mm: 0 para o que se apoia no piso; 1500 para o aéreo e o nicho; para o aéreo
    /// basculante, a que deixa o **topo a 2200 mm**, como o do aéreo comum (1500 + 700), ou
    /// seja, 2200 − altura (1850 com os 350 de fábrica).
    pub fn altura_de_instalacao(self, altura_da_caixa: f64) -> f64 {
        match self {
            Self::Aereo
            | Self::Nicho
            | Self::AereoEmL
            | Self::AereoDeCantoPortaEmL
            | Self::AereoDiagonal => ALTURA_DA_BASE_DO_AEREO,
            // Uma caixa mais alta que 2200 mm não afunda no piso: fica apoiada nele.
            Self::AereoBasculante => (TOPO_DOS_AEREOS - altura_da_caixa).max(0.0),
            _ => 0.0,
        }
    }

    /// Leva portas de correr, e por isso usa o trilho e as roldanas do catálogo.
    pub fn usa_correr(self) -> bool {
        matches!(self, Self::RoupeiroDeCorrer | Self::RoupeiroEmLDeCorrer)
    }

    /// Leva gaveteiro, e por isso precisa de uma corrediça telescópica.
    pub fn usa_corredica(self) -> bool {
        matches!(self, Self::Gaveteiro | Self::BalcaoMisto | Self::ClosetEmL)
    }

    pub fn nome(self) -> &'static str {
        match self {
            PontoDePartida::Balcao => "Balcão",
            PontoDePartida::Aereo => "Aéreo",
            PontoDePartida::Torre => "Torre",
            PontoDePartida::Gaveteiro => "Balcão gaveteiro",
            PontoDePartida::BalcaoMisto => "Balcão misto",
            PontoDePartida::AereoBasculante => "Aéreo basculante",
            PontoDePartida::Nicho => "Nicho aberto",
            PontoDePartida::BalcaoDePia => "Balcão de pia",
            PontoDePartida::RoupeiroDeCorrer => "Roupeiro de correr",
            PontoDePartida::BalcaoEmL => "Balcão em L",
            PontoDePartida::RoupeiroEmL => "Roupeiro em L",
            PontoDePartida::RoupeiroEmU => "Roupeiro em U",
            PontoDePartida::AereoEmL => "Aéreo em L",
            PontoDePartida::BalcaoEmLAberto => "Balcão em L canto aberto",
            PontoDePartida::ClosetEmL => "Closet em L sem portas",
            PontoDePartida::EstanteEmL => "Estante em L",
            PontoDePartida::BancadaBanheiroEmL => "Bancada de banheiro em L",
            PontoDePartida::RoupeiroEmLDeCorrer => "Roupeiro em L de correr",
            PontoDePartida::BalcaoDeCantoPortaEmL => "Balcão de canto com porta em L",
            PontoDePartida::AereoDeCantoPortaEmL => "Aéreo de canto com porta em L",
            PontoDePartida::BalcaoDeCantoComCarrossel => "Balcão de canto com carrossel",
            PontoDePartida::BalcaoCegoComCantoMagico => "Balcão cego com canto mágico",
            PontoDePartida::BalcaoDiagonal => "Balcão de canto diagonal",
            PontoDePartida::AereoDiagonal => "Aéreo de canto diagonal",
            PontoDePartida::RoupeiroDiagonal => "Roupeiro de canto diagonal",
        }
    }

    /// Leva a dobradiça de ligação da porta de canto em L: são os de canto aberto com porta (a
    /// folha de S, que para, é presa à de P, que passa).
    pub fn usa_ligacao(self) -> bool {
        matches!(
            self,
            Self::BalcaoDeCantoPortaEmL
                | Self::AereoDeCantoPortaEmL
                | Self::BalcaoDeCantoComCarrossel
        )
    }

    /// A ferragem de canto que o ponto leva no vão de canto, e o tipo dela (carrossel ou canto
    /// mágico). `None` nos pontos sem ferragem de canto.
    pub fn ferragem_de_canto(self) -> Option<TipoFerragemDeCanto> {
        match self {
            Self::BalcaoDeCantoComCarrossel => Some(TipoFerragemDeCanto::Carrossel),
            Self::BalcaoCegoComCantoMagico => Some(TipoFerragemDeCanto::CantoMagico),
            _ => None,
        }
    }

    /// A família do ponto, que é a aba do diálogo Inserir móvel (onda 1). Cada ponto tem uma só.
    pub fn familia(self) -> FamiliaDePartida {
        use FamiliaDePartida::*;
        match self {
            PontoDePartida::Balcao
            | PontoDePartida::Aereo
            | PontoDePartida::Torre
            | PontoDePartida::Gaveteiro
            | PontoDePartida::BalcaoMisto
            | PontoDePartida::AereoBasculante
            | PontoDePartida::BalcaoDePia => Cozinha,
            PontoDePartida::BalcaoEmL
            | PontoDePartida::BalcaoEmLAberto
            | PontoDePartida::AereoEmL
            | PontoDePartida::BalcaoDeCantoPortaEmL
            | PontoDePartida::AereoDeCantoPortaEmL
            | PontoDePartida::BalcaoDeCantoComCarrossel
            | PontoDePartida::BalcaoCegoComCantoMagico
            | PontoDePartida::BalcaoDiagonal
            | PontoDePartida::AereoDiagonal => CozinhaEmL,
            PontoDePartida::RoupeiroDeCorrer
            | PontoDePartida::RoupeiroEmL
            | PontoDePartida::RoupeiroEmU
            | PontoDePartida::RoupeiroEmLDeCorrer
            | PontoDePartida::ClosetEmL
            | PontoDePartida::RoupeiroDiagonal => Dormitorio,
            PontoDePartida::Nicho | PontoDePartida::EstanteEmL => SalaEEscritorio,
            PontoDePartida::BancadaBanheiroEmL => Banheiro,
        }
    }
}

/// As famílias de móveis da biblioteca: cada uma é uma aba do diálogo Inserir móvel, com os
/// pontos de partida dela (ver [`PontoDePartida::familia`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FamiliaDePartida {
    Cozinha,
    CozinhaEmL,
    Dormitorio,
    SalaEEscritorio,
    Banheiro,
}

impl FamiliaDePartida {
    /// As famílias, na ordem das abas.
    pub const TODAS: [FamiliaDePartida; 5] = [
        FamiliaDePartida::Cozinha,
        FamiliaDePartida::CozinhaEmL,
        FamiliaDePartida::Dormitorio,
        FamiliaDePartida::SalaEEscritorio,
        FamiliaDePartida::Banheiro,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            FamiliaDePartida::Cozinha => "Cozinha",
            FamiliaDePartida::CozinhaEmL => "Cozinha em L",
            FamiliaDePartida::Dormitorio => "Dormitório",
            FamiliaDePartida::SalaEEscritorio => "Sala e escritório",
            FamiliaDePartida::Banheiro => "Banheiro",
        }
    }
}

/// O que a pessoa escolhe na biblioteca para inserir um móvel. Materiais e ferragens são
/// **códigos do catálogo da empresa**; a inserção copia para o projeto os que ele ainda não
/// tem (e reaproveita a cópia que já é igual).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDeInsercao {
    pub partida: PontoDePartida,
    /// O nome do móvel (vazio = o do ponto de partida).
    pub nome: Option<String>,
    /// O ambiente (`None` = o primeiro; se não há, cria "Ambiente 1").
    pub ambiente: Option<Id<modelo::Ambiente>>,
    pub material_caixa: String,
    pub material_fundo: String,
    pub material_frente: String,
    pub fita_caixa: Option<String>,
    pub fita_frente: Option<String>,
    pub minifix: Option<String>,
    pub cavilha: Option<String>,
    pub parafuso: Option<String>,
    pub suporte_prateleira: Option<String>,
    pub dobradica: Option<String>,
    pub puxador: Option<String>,
    /// O pistão da frente basculante (`None` = o motor não coloca o pistão).
    pub pistao: Option<String>,
    /// O trilho da porta de correr (regra de trilho). Só vale no roupeiro de correr
    /// ([`PontoDePartida::usa_correr`]); sem ele a inserção sai com a pendência "porta de correr
    /// sem trilho".
    pub trilho: Option<String>,
    /// As roldanas da porta de correr (item sem usinagem), um kit por folha. Só no roupeiro de
    /// correr.
    pub roldanas: Option<String>,
    /// A dobradiça de ligação entre as folhas da porta de canto em L (regra de dobradiça de
    /// ligação). Só vale nos pontos com porta em L ([`PontoDePartida::usa_ligacao`]); neles é
    /// obrigatória.
    pub ligacao: Option<String>,
    /// A ferragem de canto do vão de canto (carrossel ou canto mágico, regra de ferragem de
    /// canto). Só vale nos pontos que a levam ([`PontoDePartida::ferragem_de_canto`]), e nela o
    /// tipo tem de ser o do ponto; sem ela a inserção recusa.
    pub ferragem_de_canto: Option<String>,
    /// A corrediça telescópica das gavetas (decisão F1): **obrigatória** nos pontos de
    /// partida com gaveteiro ([`PontoDePartida::usa_corredica`]) e ignorada nos outros. Quem
    /// monta o pedido a marca com a corrediça que o projeto já usa
    /// ([`Sessao::corredica_do_projeto`](crate::Sessao::corredica_do_projeto)) ou, na falta,
    /// a primeira telescópica do catálogo.
    pub corredica: Option<String>,
    /// A largura de cada trecho, na ordem (A, B e C), em mm; `None` = a de fábrica do ponto de
    /// partida. Só vale nos trechos que o ponto tem ([`PontoDePartida::trechos`]). O trecho A
    /// também pode vir pela `medidas` da inserção (o diálogo passa a largura por lá): o que vier
    /// digitado ali prevalece sobre `larguras[0]`.
    pub larguras: [Option<Medida>; 3],
}

#[cfg(test)]
mod testes_dos_vaos_largos {
    use super::*;
    use modelo::{Base, Caixa, ConstrucaoDoGaveteiro, Sobreposicao, Tampo};

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    fn receita(interior: Vao, frentes: Vec<Frente>, proximo_no: u32) -> Receita {
        let caixa = Caixa {
            largura: mm(900.0),
            altura: mm(720.0),
            profundidade: mm(560.0),
            material_caixa: Id::novo(),
            material_fundo: Id::novo(),
            material_frente: Id::novo(),
            material_fita_caixa: None,
            material_fita_frente: None,
            tampo: Tampo::Inteiro,
            base: Base::Chao,
            lateral_a_vista: [false, false],
        };
        Receita::um_trecho(
            chapas::VERSAO_MOTOR,
            caixa,
            interior,
            frentes,
            modelo::PadraoConstrutivo::default(),
            proximo_no,
        )
    }

    fn porta(no: u32, cobre: Vec<u32>, lado: LadoPorta) -> Frente {
        Frente {
            no,
            cobre,
            tipo: TipoFrente::Porta { lado },
            sobreposicao: Sobreposicao::Total,
            dobradica: None,
            puxador: None,
            pistao: None,
            correr: None,
            ligacao: None,
        }
    }

    fn livre(no: u32, itens: Vec<Item>) -> Vao {
        Vao {
            no,
            conteudo: Conteudo::Livre(itens),
        }
    }

    #[test]
    fn prateleira_fixa_copia_a_mesma_altura_para_cada_parte() {
        let altura = Tamanho::Fixo(mm(300.0));
        let interior = livre(0, vec![Item::PrateleiraFixa { no: 1, altura }]);
        let mut r = receita(interior, vec![porta(2, vec![0], LadoPorta::Esquerda)], 3);
        let nos = dividir_vao_largo(&mut r, 0, 2, Some(false)).unwrap();
        assert_eq!(nos, vec![3, 5]);
        assert_eq!(r.proximo_no, 9, "3 e 4, 5 e 6, frentes 7 e 8");
        let Conteudo::Dividido { partes, .. } = &r.trechos[0].interior.conteudo else {
            panic!("o vão devia estar dividido");
        };
        for parte in partes {
            assert_eq!(parte.tamanho, Tamanho::Proporcao(1));
            let Conteudo::Livre(itens) = &parte.vao.conteudo else {
                panic!("a parte devia ser livre");
            };
            assert_eq!(itens.len(), 1);
            assert!(matches!(itens[0], Item::PrateleiraFixa { altura: a, .. } if a == altura));
        }
    }

    #[test]
    fn vao_com_gaveteiro_devolve_vao_ocupado_e_nao_gasta_no() {
        let gaveteiro = Item::Gaveteiro {
            no: 1,
            frentes: vec![Tamanho::Proporcao(1)],
            corredica: Id::novo(),
            puxador: None,
            construcao: ConstrucaoDoGaveteiro::default(),
        };
        let mut r = receita(livre(0, vec![gaveteiro]), vec![], 2);
        let antes = r.clone();
        let erro = dividir_vao_largo(&mut r, 0, 2, None).unwrap_err();
        assert_eq!(
            erro,
            ErroEdicao::VaoOcupado {
                no: 0,
                motivo: "tem gaveteiro; tire-o antes de dividir",
            }
        );
        assert_eq!(r, antes, "nada muda e nenhum nó é gasto");
    }

    #[test]
    fn frente_de_vao_sem_frente_propria_devolve_frente_inexistente_e_nao_gasta_no() {
        let mut r = receita(livre(0, vec![]), vec![], 1);
        let antes = r.clone();
        let erro = dividir_vao_largo(&mut r, 0, 2, Some(false)).unwrap_err();
        assert_eq!(erro, ErroEdicao::FrenteInexistente(0));
        assert_eq!(r, antes);
    }

    #[test]
    fn par_na_frente_do_vao_sem_frente_propria_devolve_frente_inexistente() {
        let mut r = receita(livre(0, vec![]), vec![], 1);
        let antes = r.clone();
        let erro = par_na_frente_do_vao(&mut r, 0).unwrap_err();
        assert_eq!(erro, ErroEdicao::FrenteInexistente(0));
        assert_eq!(r, antes, "nada muda");
    }

    #[test]
    fn par_na_frente_do_vao_troca_a_porta_unica_e_mantem_o_resto() {
        let mut r = receita(
            livre(0, vec![]),
            vec![porta(1, vec![0], LadoPorta::Direita)],
            2,
        );
        par_na_frente_do_vao(&mut r, 0).unwrap();
        assert_eq!(r.trechos[0].frentes[0].tipo, TipoFrente::ParDePortas);
        assert_eq!(r.trechos[0].frentes[0].cobre, vec![0]);
        assert_eq!(r.proximo_no, 2, "nenhum nó novo");
    }
}

#[cfg(test)]
mod testes_da_porta_de_canto {
    use super::*;
    use modelo::{Base, Caixa, Sobreposicao, Tampo};

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    fn canto(passa: Passa, virada: Lado, tipo: TipoDeCanto) -> Canto {
        Canto {
            virada,
            passa,
            tipo,
            regua: Medida::ZERO,
        }
    }

    fn frente(no: u32, tipo: TipoFrente, com_ligacao: bool) -> Frente {
        Frente {
            no,
            cobre: vec![],
            tipo,
            sobreposicao: Sobreposicao::Total,
            dobradica: None,
            puxador: None,
            pistao: None,
            correr: None,
            ligacao: com_ligacao.then(Id::novo),
        }
    }

    /// Receita de dois trechos iguais (cada um com as frentes dadas), com um canto entre eles.
    fn dois_trechos(frentes: Vec<Frente>, canto: Canto) -> Receita {
        let caixa = Caixa {
            largura: mm(900.0),
            altura: mm(720.0),
            profundidade: mm(560.0),
            material_caixa: Id::novo(),
            material_fundo: Id::novo(),
            material_frente: Id::novo(),
            material_fita_caixa: None,
            material_fita_frente: None,
            tampo: Tampo::Inteiro,
            base: Base::Chao,
            lateral_a_vista: [false, false],
        };
        let vao = Vao {
            no: 10,
            conteudo: Conteudo::Livre(vec![]),
        };
        let mut r = Receita::um_trecho(
            chapas::VERSAO_MOTOR,
            caixa,
            vao,
            frentes,
            modelo::PadraoConstrutivo::default(),
            20,
        );
        let mut segundo = r.trechos[0].clone();
        segundo.frentes = vec![];
        r.trechos.push(segundo);
        r.cantos = vec![canto];
        r
    }

    #[test]
    fn porta_no_trecho_que_para_nao_bloqueia_a_troca_de_canto() {
        // A porta de canto está em B, que para: trocar a virada e o tipo não recusa nada.
        let atual = canto(Passa::Primeiro, Lado::Direita, TipoDeCanto::Aberto);
        let mut r = dois_trechos(vec![], atual);
        r.trechos[1].frentes = vec![frente(40, TipoFrente::PortaDeCanto, true)];
        let novos = vec![canto(Passa::Primeiro, Lado::Esquerda, TipoDeCanto::Cego)];
        aplicar_na_copia(&mut r, &EdicaoDoMovel::Cantos(novos.clone()), mm(18.0))
            .expect("a troca de canto com a porta no trecho que para vale");
        assert_eq!(r.cantos, novos);
    }

    #[test]
    fn passa_b_com_porta_de_canto_em_a_e_recusado_sem_mexer_na_receita() {
        let atual = canto(Passa::Primeiro, Lado::Direita, TipoDeCanto::Aberto);
        let mut r = dois_trechos(vec![frente(40, TipoFrente::PortaDeCanto, true)], atual);
        let antes = r.clone();
        let trocado = vec![canto(Passa::Segundo, Lado::Direita, TipoDeCanto::Aberto)];
        match aplicar_na_copia(&mut r, &EdicaoDoMovel::Cantos(trocado), mm(18.0)) {
            Err(ErroEdicao::Canto(msg)) => {
                assert!(msg.contains("porta de canto"), "{msg}");
                assert!(msg.contains("(A)"), "{msg}");
                assert!(msg.contains("para passar B"), "{msg}");
            }
            outro => panic!("erro de canto esperado, veio {outro:?}"),
        }
        assert_eq!(r, antes, "a receita não muda");
    }

    #[test]
    fn passa_b_com_a_frente_de_a_trocada_para_aberto_nao_e_recusado() {
        let atual = canto(Passa::Primeiro, Lado::Direita, TipoDeCanto::Aberto);
        let mut r = dois_trechos(vec![frente(40, TipoFrente::Aberto, false)], atual);
        let trocado = vec![canto(Passa::Segundo, Lado::Direita, TipoDeCanto::Aberto)];
        aplicar_na_copia(&mut r, &EdicaoDoMovel::Cantos(trocado), mm(18.0))
            .expect("sem porta de canto no trecho que passa, o Passa B vale");
        assert_eq!(r.cantos[0].passa, Passa::Segundo);
    }

    #[test]
    fn aviso_so_quando_o_trecho_que_passa_tem_porta_com_ligacao() {
        let aberto = canto(Passa::Primeiro, Lado::Direita, TipoDeCanto::Aberto);
        let cego = canto(Passa::Primeiro, Lado::Direita, TipoDeCanto::Cego);
        let com_porta = dois_trechos(vec![frente(40, TipoFrente::PortaDeCanto, true)], aberto);
        let aviso = aviso_da_troca_de_canto(&com_porta, &[cego]).expect("aviso");
        assert!(aviso.contains("folha de A"), "{aviso}");
        assert!(aviso.contains("a folha de B saiu"), "{aviso}");
        // Sem dobradiça de ligação (canto mágico) ou sem porta de canto, não há o que dizer.
        let sem_ligacao = dois_trechos(vec![frente(40, TipoFrente::PortaDeCanto, false)], aberto);
        assert_eq!(aviso_da_troca_de_canto(&sem_ligacao, &[cego]), None);
        let sem_porta = dois_trechos(vec![], aberto);
        assert_eq!(aviso_da_troca_de_canto(&sem_porta, &[cego]), None);
    }

    #[test]
    fn aviso_com_o_trecho_b_passando_nomeia_a_folha_de_a() {
        let aberto = canto(Passa::Segundo, Lado::Direita, TipoDeCanto::Aberto);
        let cego = canto(Passa::Segundo, Lado::Direita, TipoDeCanto::Cego);
        let mut r = dois_trechos(vec![], aberto);
        r.trechos[1].frentes = vec![frente(40, TipoFrente::PortaDeCanto, true)];
        let aviso = aviso_da_troca_de_canto(&r, &[cego]).expect("aviso");
        assert!(aviso.contains("folha de B"), "{aviso}");
        assert!(aviso.contains("a folha de A saiu"), "{aviso}");
    }
}
