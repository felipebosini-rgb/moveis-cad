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
use modelo::{
    Base, Caixa, Conteudo, Frente, Fundo, Id, Item, ItemFerragem, JuncaoCaixa, Material, Medida,
    Movel, PROFUNDIDADE_MAXIMA_VAOS, Parte, Projeto, Receita, Sentido, Sobreposicao, Tamanho,
    Tampo, TipoFrente, Trecho, Vao,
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
    Tipo(TipoFrente),
    Sobreposicao(Sobreposicao),
    Dobradica(Option<Id<ItemFerragem>>),
    Puxador(Option<Id<ItemFerragem>>),
}

/// Uma mudança que a pessoa pede ao móvel.
#[derive(Clone, Debug, PartialEq)]
pub enum EdicaoDoMovel {
    /// O nome do móvel (vale também para móvel livre).
    Nome(String),
    /// Largura, altura e profundidade da caixa do trecho `trecho` (0 = "A"); o que vem `None`
    /// não muda.
    Dimensoes {
        trecho: usize,
        largura: Option<Medida>,
        altura: Option<Medida>,
        profundidade: Option<Medida>,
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
    /// Como as peças da caixa se unem (a cópia do padrão que o móvel guarda).
    Juncao(JuncaoCaixa),
    /// Como o fundo se fixa (a cópia do padrão que o móvel guarda).
    Fundo(Fundo),
    /// Divide um vão livre em `partes` partes iguais. Os itens do vão ficam na primeira parte.
    DividirVao {
        no: u32,
        sentido: Sentido,
        partes: u8,
    },
    /// Desfaz a divisão: o vão volta a ser um só e os vãos de dentro (com os itens deles)
    /// saem. As frentes que cobriam partes passam a cobrir o vão inteiro.
    JuntarVao {
        no: u32,
    },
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
    /// Uma prateleira fixa no vão livre `no`. `altura` é a medida da **face de cima** da
    /// prateleira, contada do piso do vão (o motor a posiciona assim; ver `Item::PrateleiraFixa`).
    /// Vão com prateleiras reguláveis ou gaveteiro recusa: o motor não gera a mistura.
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
    /// Não muda a receita: só recalcula as chapas e as ferragens com o motor de agora (para o
    /// móvel gerado por uma versão anterior do motor). Os ajustes manuais são preservados.
    Recalcular,
}

impl EdicaoDoMovel {
    /// Nome do passo no desfazer ("Mudar largura de Balcão").
    pub fn nome_do_passo(&self, movel: &str) -> String {
        let o_que = match self {
            EdicaoDoMovel::Nome(_) => "Renomear",
            EdicaoDoMovel::Dimensoes { .. } => "Mudar medidas de",
            EdicaoDoMovel::Material { .. } | EdicaoDoMovel::Fita { .. } => "Mudar material de",
            EdicaoDoMovel::Tampo { .. } => "Mudar tampo de",
            EdicaoDoMovel::Base { .. } => "Mudar base de",
            EdicaoDoMovel::LateralAVista { .. } => "Mudar lateral à vista de",
            EdicaoDoMovel::Juncao(_) => "Mudar junção de",
            EdicaoDoMovel::Fundo(_) => "Mudar fundo de",
            EdicaoDoMovel::DividirVao { .. } => "Dividir vão de",
            EdicaoDoMovel::JuntarVao { .. } => "Juntar vão de",
            EdicaoDoMovel::TamanhoDaParte { .. } => "Mudar divisão de",
            EdicaoDoMovel::Prateleiras { .. } => "Mudar prateleiras de",
            EdicaoDoMovel::AdicionarGaveteiro { .. } => "Pôr gaveteiro em",
            EdicaoDoMovel::PrateleiraFixa { .. } => "Pôr prateleira fixa em",
            EdicaoDoMovel::AlturaFrenteGaveta { .. } => "Mudar frente de gaveta em",
            EdicaoDoMovel::RemoverItem { .. } => "Tirar item de",
            EdicaoDoMovel::AdicionarFrente { .. } => "Pôr frente em",
            EdicaoDoMovel::RemoverFrente { .. } => "Tirar frente de",
            EdicaoDoMovel::Frente { .. } => "Mudar frente de",
            EdicaoDoMovel::Recalcular => "Recalcular",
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
    FrenteSemVao,
    /// O pedido não bate com o catálogo da empresa (código que não existe, tipo errado).
    Catalogo(String),
    /// O recálculo das chapas falhou (nada mudou).
    Recalculo(ErroAplicacao),
    /// O modelo do projeto recusou a mudança (nada mudou).
    Projeto(modelo::Erro),
}

impl fmt::Display for ErroEdicao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroEdicao::SomenteLeitura => f.write_str("o projeto está aberto só para leitura"),
            ErroEdicao::MovelInexistente => f.write_str("o móvel não existe mais"),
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
            ErroEdicao::GaveteiroNaoCabe(m) => f.write_str(m),
            ErroEdicao::FrenteSemVao => f.write_str("a frente precisa cobrir pelo menos um vão"),
            ErroEdicao::Catalogo(m) => write!(f, "o pedido não bate com o catálogo: {m}"),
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

fn novo_no(receita: &mut Receita) -> u32 {
    let n = receita.proximo_no;
    receita.proximo_no = receita.proximo_no.saturating_add(1);
    n
}

/// Quantos níveis há do vão da raiz do trecho que tem o vão `no` até ele (a raiz é 1).
fn nivel_do_vao_na_receita(receita: &Receita, no: u32) -> Option<usize> {
    receita
        .trechos
        .iter()
        .find_map(|t| nivel_do_vao(&t.interior, no, 1))
}

fn nivel_do_vao(vao: &Vao, no: u32, nivel: usize) -> Option<usize> {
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
/// conferida antes de mudar).
pub fn aplicar(receita: &mut Receita, edicao: &EdicaoDoMovel) -> Result<(), ErroEdicao> {
    // Trabalha numa cópia e só entrega no fim: o erro no meio de uma edição de vários passos
    // não deixa a receita pela metade.
    let mut copia = receita.clone();
    aplicar_na_copia(&mut copia, edicao)?;
    *receita = copia;
    Ok(())
}

fn aplicar_na_copia(r: &mut Receita, edicao: &EdicaoDoMovel) -> Result<(), ErroEdicao> {
    match edicao {
        EdicaoDoMovel::Nome(_) | EdicaoDoMovel::Recalcular => {}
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
        EdicaoDoMovel::Juncao(j) => r.padrao.juncao = *j,
        EdicaoDoMovel::Fundo(f) => r.padrao.fundo = *f,
        EdicaoDoMovel::DividirVao {
            no,
            sentido,
            partes,
        } => {
            if !(2..=MAXIMO_DE_PARTES).contains(partes) {
                return Err(ErroEdicao::PartesInvalidas(*partes));
            }
            let nivel = nivel_do_vao_na_receita(r, *no).ok_or(ErroEdicao::VaoInexistente(*no))?;
            if nivel + 1 > PROFUNDIDADE_MAXIMA_VAOS {
                return Err(ErroEdicao::ProfundidadeMaxima);
            }
            // Confere antes de gastar números de nó.
            vao_livre(r, *no)?;
            let numeros: Vec<u32> = (0..*partes).map(|_| novo_no(r)).collect();
            let vao = achar_vao_na_receita(r, *no).expect("conferido acima");
            let Conteudo::Livre(itens) =
                std::mem::replace(&mut vao.conteudo, Conteudo::Livre(vec![]))
            else {
                unreachable!("conferido acima");
            };
            let mut itens = Some(itens);
            let partes_novas: Vec<Parte> = numeros
                .into_iter()
                .map(|n| {
                    Parte::nova(
                        Tamanho::Proporcao(1),
                        Vao {
                            no: n,
                            conteudo: Conteudo::Livre(itens.take().unwrap_or_default()),
                        },
                    )
                })
                .collect();
            vao.conteudo = Conteudo::Dividido {
                sentido: *sentido,
                partes: partes_novas,
            };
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
            });
            r.proximo_no = r.proximo_no.saturating_add(1);
        }
        EdicaoDoMovel::PrateleiraFixa { no, altura } => {
            let altura = posicao_positiva(*altura, "altura da prateleira")?;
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
            itens.push(Item::PrateleiraFixa {
                no: proximo,
                altura: Tamanho::Fixo(altura),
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
            r.trechos[trecho].frentes.push(Frente {
                no,
                cobre: cobre.clone(),
                tipo: *tipo,
                sobreposicao: Sobreposicao::Total,
                dobradica: *dobradica,
                puxador: *puxador,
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
            let f = r
                .trechos
                .iter_mut()
                .flat_map(|t| t.frentes.iter_mut())
                .find(|f| f.no == *no)
                .ok_or(ErroEdicao::FrenteInexistente(*no))?;
            match alteracao {
                AlteracaoDeFrente::Tipo(t) => f.tipo = *t,
                AlteracaoDeFrente::Sobreposicao(s) => f.sobreposicao = *s,
                AlteracaoDeFrente::Dobradica(d) => f.dobradica = *d,
                AlteracaoDeFrente::Puxador(p) => f.puxador = *p,
            }
        }
    }
    Ok(())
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

/// Uma linha da árvore de vãos.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeVao {
    pub no: u32,
    /// Profundidade na árvore (0 = o vão da caixa).
    pub nivel: usize,
    /// O tamanho que esta parte tem dentro do vão dividido (`None` na raiz).
    pub tamanho: Option<Tamanho>,
    pub conteudo: ConteudoDoVao,
    /// O gaveteiro do vão livre: o número de nó dele e a altura de cada frente de gaveta, de
    /// cima para baixo (`None` se o vão não tem gaveteiro ou está dividido).
    pub frentes_do_gaveteiro: Option<(u32, Vec<Tamanho>)>,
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
    pub tipo: TipoFrente,
    pub sobreposicao: Sobreposicao,
    pub cobre: Vec<u32>,
    pub dobradica: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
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
    pub altura: Medida,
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
    pub frentes: Vec<LinhaDeFrente>,
    /// A receita foi gerada por uma versão anterior do motor: o painel oferece recalcular.
    pub motor_defasado: bool,
    /// Ajustes manuais que o móvel guarda (preservados a cada recálculo).
    pub ajustes_manuais: usize,
}

fn material_do_movel(projeto: &Projeto, id: Id<Material>) -> Option<MaterialDoMovel> {
    let m = projeto.obter(id)?;
    Some(MaterialDoMovel {
        id,
        nome: m.nome.clone(),
        espessura_mm: m.espessura().map(Medida::mm),
        cor: m.cor,
    })
}

fn linhas_de_vao(vao: &Vao, nivel: usize, tamanho: Option<Tamanho>, saida: &mut Vec<LinhaDeVao>) {
    match &vao.conteudo {
        Conteudo::Livre(itens) => saida.push(LinhaDeVao {
            no: vao.no,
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
                                Tamanho::Fixo(m) => format!("Prateleira fixa a {m}"),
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
                nivel,
                tamanho,
                frentes_do_gaveteiro: None,
                alturas_geradas: Vec::new(),
                conteudo: ConteudoDoVao::Dividido {
                    sentido: *sentido,
                    partes: partes.len(),
                },
            });
            for p in partes {
                linhas_de_vao(&p.vao, nivel + 1, Some(p.tamanho), saida);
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
    for outro in &r.trechos {
        linhas_de_vao(&outro.interior, 0, None, &mut vaos);
    }
    for v in &mut vaos {
        if let Some((item, frentes)) = &v.frentes_do_gaveteiro {
            v.alturas_geradas = (0..frentes.len())
                .map(|i| altura_da_frente_de_gaveta(projeto, movel, *item, i))
                .collect();
        }
    }
    Some(ParametrosDoMovel {
        movel,
        nome: m.nome.clone(),
        trecho,
        trechos: r.trechos.len(),
        largura: caixa.largura,
        altura: caixa.altura,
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
            .flat_map(|t| t.frentes.iter())
            .map(|f| LinhaDeFrente {
                no: f.no,
                tipo: f.tipo,
                sobreposicao: f.sobreposicao,
                cobre: f.cobre.clone(),
                dobradica: f.dobradica,
                puxador: f.puxador,
            })
            .collect(),
        motor_defasado: r.motor != chapas::VERSAO_MOTOR,
        ajustes_manuais: m.ajustes.len(),
    })
}

// ------------------------------------------------------------------ inserir da biblioteca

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
    /// 800 × 350 × 350, suspenso, com uma porta basculante (dobradiças em cima, sem pistão).
    AereoBasculante,
    /// 600 × 350 × 350, aberto (sem frente nem prateleira), apoiado no piso.
    Nicho,
    /// 800 × 720 × 560, o balcão sem prateleira, com par de portas.
    BalcaoDePia,
}

impl PontoDePartida {
    pub const TODOS: [PontoDePartida; 8] = [
        PontoDePartida::Balcao,
        PontoDePartida::Aereo,
        PontoDePartida::Torre,
        PontoDePartida::Gaveteiro,
        PontoDePartida::BalcaoMisto,
        PontoDePartida::AereoBasculante,
        PontoDePartida::Nicho,
        PontoDePartida::BalcaoDePia,
    ];

    /// Fica pendurado na altura de instalação, em vez de apoiado no piso.
    pub fn suspenso(self) -> bool {
        matches!(self, Self::Aereo | Self::AereoBasculante)
    }

    /// Leva gaveteiro, e por isso precisa de uma corrediça telescópica.
    pub fn usa_corredica(self) -> bool {
        matches!(self, Self::Gaveteiro | Self::BalcaoMisto)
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
}
