//! O painel "Propriedades do móvel" da bandeja direita: o que ele mostra e o que cada botão faz.
//!
//! Toda a regra (editar a receita, recalcular as chapas, desfazer) mora no pacote `editor`
//! (`Sessao::editar_movel`); aqui se monta o **texto e os botões** a partir de
//! `ParametrosDoMovel` e se traduz cada clique numa [`Acao`]. Nada aqui toca no Slint, para dar
//! para testar sem janela. O espelho na interface fica em `main.rs`.
//!
//! O painel é uma lista de seções, cada uma com linhas, cada linha com até três botões (a
//! bandeja é estreita). Cada botão guarda só o **número** da sua ação; as ações ficam numa
//! lista do painel, então o Slint nunca monta uma edição.

use acervo::Acervos;
use catalogo::CatalogoDaEmpresa;
use editor::encaixe::Encaixe;
use editor::encaixe_ao_lado::{Encosto, LadoDoVizinho, preferido};
use editor::movel::{
    ConteudoDoVao, LinhaDeFrente, LinhaDeVao, ParametrosDoCanto, prefixo_do_trecho,
};
use editor::{
    AlteracaoDeFrente, CampoDeCompletar, CampoDoCabideiro, EdicaoDoMovel, ErroMedida,
    FRASE_AVANCO_FORA_DA_FAIXA, PapelDaFita, PapelDoMaterial, ParametrosDoMovel, Sessao,
    ler_medida,
};
use modelo::{
    Ambiente, Arremate, Base, Canto, Fundo, Id, ItemFerragem, JuncaoCaixa, Lado, LadoDoArremate,
    LadoDoTamponamento, LadoPorta, Material, Medida, Movel, PadraoConstrutivo, Parede, Passa,
    Projeto, RegraFuracao, Sentido, Sobreposicao, Tamanho, Tampo, Tamponamento, TipoDeCanto,
    TipoFrente, Transformacao, nome_do_trecho,
};

use crate::formato;

/// Quantos botões cabem numa linha da bandeja.
const BOTOES_POR_LINHA: usize = 3;
/// Quantos materiais do catálogo o painel oferece por papel.
const MAXIMO_DE_OPCOES: usize = 9;

/// O que um botão faz.
#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Editar(EdicaoDoMovel),
    /// Põe o móvel em outro ambiente (a linha AMBIENTE; só habilita com dois ou mais).
    MudarAmbiente {
        ambiente: Id<Ambiente>,
    },
    /// Põe o cabideiro (com o tubo e o suporte do padrão) no vão livre `no`, ou tira o que ele tem.
    Cabideiro {
        no: u32,
    },
    /// A distância do topo do cabideiro do vão `no`, do texto digitado (vazio = a da regra).
    DistanciaDoCabideiro {
        no: u32,
    },
    /// Troca o material de um papel por um do catálogo (traz a cópia para o projeto).
    MaterialDoCatalogo {
        papel: PapelDoMaterial,
        codigo: String,
    },
    /// Troca a fita de um papel por uma do catálogo (ou tira a fita).
    FitaDoCatalogo {
        papel: PapelDaFita,
        codigo: Option<String>,
    },
    /// Gaveteiro com a corrediça do catálogo ou do projeto.
    Gaveteiro {
        no: u32,
        gavetas: u8,
    },
    QuantidadeGavetas {
        no: u32,
    },
    PrateleiraFixa {
        no: u32,
    },
    AlturaFrenteGaveta {
        vao: u32,
        item: u32,
        indice: usize,
    },
    /// Frente nova sobre um vão, com a dobradiça do catálogo ou do projeto.
    PortaNoVao {
        no: u32,
    },
    /// Põe a dobradiça numa frente que não tem.
    DobradicaNaFrente {
        no: u32,
    },
    /// Põe o puxador numa frente que não tem.
    PuxadorNaFrente {
        no: u32,
    },
    /// Põe o pistão (articulador) numa frente basculante que não tem.
    PistaoNaFrente {
        no: u32,
    },
    /// Abre o painel "Gaveteiro" do gaveteiro de nó `item` (quem abre é a janela; o botão não
    /// muda o projeto).
    AbrirGaveteiro {
        item: u32,
    },
    /// Abre o painel "Portas de correr" da frente de nó `no`: seleciona as folhas dela (o painel
    /// aparece quando a seleção são folhas; o botão não muda o projeto).
    AbrirCorrer {
        no: u32,
    },
    /// A régua do canto `indice` (campo em mm): troca só ela, num passo (F2b-2, §1).
    ReguaDoCanto {
        indice: usize,
    },
    /// Marca ou tira o tamponamento do lado do trecho que o painel mostra (um passo de desfazer).
    Tamponamento {
        lado: LadoDoTamponamento,
    },
    /// O material do tamponamento de todos os lados marcados do trecho que o painel mostra
    /// (`None` = o da frente). O avanço que já está lá fica.
    TamponamentoDoMaterial {
        codigo: Option<String>,
    },
    /// O avanço do tamponamento dos lados marcados (campo em mm; vazio = o padrão). O material
    /// que já está lá fica.
    TamponamentoDoAvanco,
    /// Marca ou tira o arremate do lado do trecho que o painel mostra (um passo de desfazer).
    Arremate {
        lado: LadoDoArremate,
    },
    /// A folga do arremate do lado marcado (campo em mm; obrigatória).
    ArremateDaFolga {
        lado: LadoDoArremate,
    },
    /// O material do arremate de todos os lados marcados do trecho (`None` = o da frente). A
    /// sobra e o retorno que já estão lá ficam.
    ArremateDoMaterial {
        codigo: Option<String>,
    },
    /// A sobra do arremate dos lados marcados (campo em mm; vazio = o padrão de 10 mm).
    ArremateDaSobra,
    /// O retorno do arremate dos lados marcados (campo em mm; vazio = o padrão de 50 mm; 0 =
    /// sem retorno).
    ArremateDoRetorno,
    /// "Usar a do ambiente": põe no superior do trecho a folga que o pé-direito dá (ver
    /// `folga_superior_pelo_ambiente`), como edição desfazível de um passo. Sem sugestão, o botão
    /// fica apagado e o clique não faz nada.
    FolgaSuperiorDoAmbiente,
    /// Sem canto de parede para encaixar: o botão fica apagado e o clique só explica.
    CantoAberto,
    /// Encaixa o móvel no canto que é a identidade do encaixe: a parede do fundo e a do lado
    /// (não um índice, que muda com a posição do móvel).
    EncaixarNoCanto {
        fundo: Id<Parede>,
        lado: Id<Parede>,
    },
    /// Sem móvel ao lado para encostar: o botão fica apagado; a frase só protege a chamada direta.
    SemMovelAoLado,
    /// Encosta o móvel no lado `lado` do vizinho (a identidade do encosto, não um índice).
    EncostarAoLado {
        vizinho: Id<Movel>,
        lado: LadoDoVizinho,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotaoTela {
    pub texto: String,
    pub ativo: bool,
    /// Falso = o botão aparece desativado (o clique não faz nada).
    pub habilitado: bool,
    pub acao: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDoPainel {
    pub titulo: String,
    pub detalhe: String,
    pub nivel: i32,
    pub botoes: Vec<BotaoTela>,
    /// Quantos botões cabem na linha (a linha com menos deixa o resto vazio, sem esticar).
    pub por_linha: i32,
    pub campo: Option<(usize, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecaoDoPainel {
    pub titulo: String,
    pub linhas: Vec<LinhaDoPainel>,
}

/// O painel de um móvel: o que desenhar e a lista de ações dos botões.
#[derive(Clone, Debug, PartialEq)]
pub struct Painel {
    pub movel: Id<Movel>,
    /// Largura, altura e profundidade em mm, como texto.
    pub dimensoes: [String; 3],
    /// Título do grupo das medidas; com mais de um trecho diz de qual deles são as medidas e
    /// onde as edições são gravadas.
    pub cabecalho: String,
    /// Sem as medidas (móvel livre, só chapas soltas): o grupo das medidas não aparece.
    pub sem_medidas: bool,
    pub secoes: Vec<SecaoDoPainel>,
    pub acoes: Vec<Acao>,
    /// O motor que gerou as chapas é de uma versão anterior: oferece recalcular.
    pub motor_defasado: bool,
    /// O que falta no móvel para sair ("Falta escolher: …."), ou `""` se nada falta. Quando não
    /// está vazio, o painel oferece "Completar com o catálogo".
    pub falta: String,
    /// Cabeçalho dos avisos do desenho 3D das ferragens deste móvel (`""` sem avisos).
    pub avisos_ferragens_texto: String,
    /// Avisos do desenho 3D das ferragens filtrados para este móvel (não bloqueante).
    pub avisos_ferragens: Vec<String>,
}

/// Monta as linhas de um grupo de opções, com poucos botões por linha (a bandeja é estreita);
/// só a primeira linha leva o título.
struct Construtor {
    acoes: Vec<Acao>,
}

impl Construtor {
    fn botao(&mut self, texto: impl Into<String>, ativo: bool, acao: Acao) -> BotaoTela {
        self.botao_com(texto, ativo, true, acao)
    }

    fn botao_com(
        &mut self,
        texto: impl Into<String>,
        ativo: bool,
        habilitado: bool,
        acao: Acao,
    ) -> BotaoTela {
        self.acoes.push(acao);
        BotaoTela {
            texto: texto.into(),
            ativo,
            habilitado,
            acao: self.acoes.len() - 1,
        }
    }

    fn campo(
        &mut self,
        titulo: &str,
        detalhe: &str,
        nivel: i32,
        valor: String,
        acao: Acao,
    ) -> LinhaDoPainel {
        let campo = Some((self.acoes.len(), valor));
        self.acoes.push(acao);
        LinhaDoPainel {
            titulo: titulo.into(),
            detalhe: detalhe.into(),
            nivel,
            botoes: Vec::new(),
            por_linha: BOTOES_POR_LINHA as i32,
            campo,
        }
    }

    fn linhas(
        titulo: &str,
        detalhe: &str,
        nivel: i32,
        botoes: Vec<BotaoTela>,
    ) -> Vec<LinhaDoPainel> {
        Self::linhas_de(titulo, detalhe, nivel, botoes, BOTOES_POR_LINHA)
    }

    fn linhas_de(
        titulo: &str,
        detalhe: &str,
        nivel: i32,
        botoes: Vec<BotaoTela>,
        por_linha: usize,
    ) -> Vec<LinhaDoPainel> {
        if botoes.is_empty() {
            return vec![LinhaDoPainel {
                titulo: titulo.into(),
                detalhe: detalhe.into(),
                nivel,
                botoes,
                por_linha: por_linha as i32,
                campo: None,
            }];
        }
        botoes
            .chunks(por_linha)
            .enumerate()
            .map(|(i, b)| LinhaDoPainel {
                titulo: if i == 0 { titulo.into() } else { String::new() },
                detalhe: if i == 0 {
                    detalhe.into()
                } else {
                    String::new()
                },
                nivel,
                botoes: b.to_vec(),
                por_linha: por_linha as i32,
                campo: None,
            })
            .collect()
    }
}

/// O tamponamento do primeiro lado marcado do trecho: o material e o avanço que o painel mostra.
fn tamponamento_do_primeiro_marcado(
    sessao: &Sessao,
    movel: Id<Movel>,
    trecho: usize,
) -> Option<Tamponamento> {
    let r = sessao.projeto().obter(movel)?.receita.as_ref()?;
    r.trechos.get(trecho)?.acabamentos.primeiro_marcado()
}

/// O arremate do lado `lado` do trecho, se ele está marcado.
fn arremate_do_lado_do_trecho(
    sessao: &Sessao,
    movel: Id<Movel>,
    trecho: usize,
    lado: LadoDoArremate,
) -> Option<Arremate> {
    let r = sessao.projeto().obter(movel)?.receita.as_ref()?;
    r.trechos.get(trecho)?.acabamentos.arremate_do_lado(lado)
}

/// O arremate do primeiro lado marcado do trecho: a sobra, o retorno e o material que o painel
/// mostra para os lados marcados.
fn arremate_do_primeiro_marcado(
    sessao: &Sessao,
    movel: Id<Movel>,
    trecho: usize,
) -> Option<Arremate> {
    let r = sessao.projeto().obter(movel)?.receita.as_ref()?;
    r.trechos
        .get(trecho)?
        .acabamentos
        .primeiro_arremate_marcado()
}

/// A linha do botão "Usar a do ambiente", logo abaixo da folga do superior marcado. O botão mostra
/// a folga que o pé-direito dá; fica apagado, com o motivo curto em cima, quando o superior é
/// recusado (`permitido` falso) ou quando o ambiente não dá sugestão.
fn linha_da_folga_do_ambiente(
    c: &mut Construtor,
    sessao: &Sessao,
    movel: Id<Movel>,
    trecho: usize,
    permitido: bool,
) -> LinhaDoPainel {
    let (texto, habilitado, motivo) = match sessao.folga_superior_pelo_ambiente(movel, trecho) {
        _ if !permitido => (
            "Usar a do ambiente".to_owned(),
            false,
            "superior recusado neste trecho".to_owned(),
        ),
        None => (
            "Usar a do ambiente".to_owned(),
            false,
            "sem sugestão: pé-direito, forro ou prumo do móvel".to_owned(),
        ),
        Some(sugerida) => (
            format!("Usar a do ambiente ({} mm)", medida_em_mm(sugerida)),
            true,
            String::new(),
        ),
    };
    let botao = c.botao_com(texto, false, habilitado, Acao::FolgaSuperiorDoAmbiente);
    LinhaDoPainel {
        titulo: String::new(),
        detalhe: motivo,
        nivel: 0,
        botoes: vec![botao],
        por_linha: BOTOES_POR_LINHA as i32,
        campo: None,
    }
}

/// A sobra ou o retorno digitados: vazio = o padrão (`None`), zero = sem (`Some(0)`), senão a
/// medida em mm.
fn medida_de_arremate_opcional(texto: &str) -> Result<Option<Medida>, String> {
    if texto.trim().is_empty() {
        return Ok(None);
    }
    if e_zero_digitado(texto) {
        return Ok(Some(Medida::ZERO));
    }
    medida_positiva(texto).map(Some)
}

fn nome_do_tipo(t: TipoFrente) -> &'static str {
    match t {
        TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        } => "Porta esq.",
        TipoFrente::Porta {
            lado: LadoPorta::Direita,
        } => "Porta dir.",
        TipoFrente::ParDePortas => "Par de portas",
        TipoFrente::Basculante => "Basculante",
        TipoFrente::Correr => "Correr",
        TipoFrente::Fixa => "Fixa",
        TipoFrente::Aberto => "Aberto",
        TipoFrente::PortaDeCanto => "Porta de canto",
    }
}

fn nome_da_sobreposicao(s: Sobreposicao) -> &'static str {
    match s {
        Sobreposicao::Total => "Total",
        Sobreposicao::Meia => "Meia",
        Sobreposicao::Embutida => "Embutida",
    }
}

fn tamanho_em_texto(t: Option<Tamanho>) -> String {
    match t {
        None => String::new(),
        Some(Tamanho::Fixo(m)) => format!("{} mm", formato::mm(m.mm())),
        Some(Tamanho::Proporcao(p)) => format!("proporção {p}"),
    }
}

/// O texto ao lado do campo da gaveta. Quando a medida fixa pedida não é a da peça gerada
/// (a altura do móvel mudou depois, ou há ajuste manual na peça), diz a que saiu: o campo
/// mostra o que foi pedido, e a pessoa vê que a peça tem outra medida.
pub(crate) fn detalhe_da_gaveta(pedida: &Tamanho, gerada: Option<Medida>) -> String {
    const PADRAO: &str = "mm ou proporção (ex. 2x)";
    match (pedida, gerada) {
        (Tamanho::Fixo(p), Some(g)) if (g.um() - p.um()).abs() > 50 => {
            format!("a peça saiu com {} mm; {PADRAO}", medida_em_mm(g))
        }
        _ => PADRAO.to_owned(),
    }
}

/// A medida como se digita no campo: sem separador de milhar (o campo lê "1.000" como
/// ambíguo) e com vírgula nos decimais.
pub(crate) fn medida_em_mm(m: Medida) -> String {
    let mm = m.mm();
    if (mm - mm.round()).abs() < 1e-9 {
        format!("{}", mm.round() as i64)
    } else {
        format!("{mm:.1}").replace('.', ",")
    }
}

fn eh_porta(t: TipoFrente) -> bool {
    matches!(
        t,
        TipoFrente::Porta { .. } | TipoFrente::ParDePortas | TipoFrente::PortaDeCanto
    )
}

/// O painel do móvel, ou `None` se ele não existe. Móvel livre (sem receita) tem o painel de
/// `montar_livre`: só a linha AMBIENTE.
pub fn montar(sessao: &Sessao, catalogo: &CatalogoDaEmpresa, movel: Id<Movel>) -> Option<Painel> {
    let Some(p) = sessao.parametros_do_movel(movel) else {
        return montar_livre(sessao, movel);
    };
    let projeto = sessao.projeto();
    let padrao = PadraoConstrutivo::default();
    let mut c = Construtor { acoes: Vec::new() };
    let mut secoes: Vec<SecaoDoPainel> = Vec::new();

    // ---- ambiente (logo abaixo das medidas)
    secoes.extend(secao_do_ambiente(&mut c, projeto, movel));

    // ---- canto (só com mais de um trecho; logo depois das medidas)
    if !p.cantos.is_empty() {
        let mut linhas = Vec::new();
        for k in 0..p.cantos.len() {
            linhas.extend(linhas_do_canto(&mut c, &p, k));
        }
        secoes.push(SecaoDoPainel {
            titulo: "CANTO".into(),
            linhas,
        });
    }

    // ---- posição: o encaixe no canto das paredes (F2b-2, §3.3)
    {
        let encaixes = sessao.encaixes_no_canto(movel);
        let atual = projeto.obter(movel).map(|m| m.posicao);
        // "Encaixar no canto" vai ao mais perto (o primeiro da lista). "Próximo canto" anda pela
        // ordem fixa dos cantos, que não depende de onde o móvel está: o seguinte ao encaixe em que
        // ele já está (o último volta ao primeiro), e o primeiro quando ele não está em nenhum.
        let mut em_ordem: Vec<&Encaixe> = encaixes.iter().collect();
        em_ordem.sort_by_key(|e| e.ordem);
        // Dois encaixes podem dar a mesma posição (móvel do tamanho do nicho: o canto esquerdo e o
        // direito da mesma parede do fundo). Fica o de menor ordem, que é o primeiro da lista, para
        // o "Próximo" não parar no repetido.
        let mut vistas: Vec<&Encaixe> = Vec::new();
        for e in em_ordem {
            if !vistas.iter().any(|v| mesma_posicao(&v.posicao, &e.posicao)) {
                vistas.push(e);
            }
        }
        let em_ordem = vistas;
        let proximo = atual
            .and_then(|a| em_ordem.iter().position(|e| mesma_posicao(&e.posicao, &a)))
            .map_or(0, |k| (k + 1) % em_ordem.len().max(1));
        let (detalhe, existe) = if encaixes.is_empty() {
            ("o ambiente não tem cantos de parede".to_owned(), false)
        } else {
            (
                format!(
                    "{} encaixes possíveis; o primeiro é o mais perto",
                    encaixes.len()
                ),
                true,
            )
        };
        // Sem canto, os dois botões ficam desativados e a ação é uma que nunca roda.
        let (mais_perto, seguinte) = match (encaixes.first(), em_ordem.get(proximo)) {
            (Some(m), Some(s)) => (
                Acao::EncaixarNoCanto {
                    fundo: m.parede_do_fundo,
                    lado: m.parede_do_lado,
                },
                Acao::EncaixarNoCanto {
                    fundo: s.parede_do_fundo,
                    lado: s.parede_do_lado,
                },
            ),
            _ => (Acao::CantoAberto, Acao::CantoAberto),
        };
        let b = vec![
            c.botao_com("Encaixar no canto", false, existe, mais_perto),
            c.botao_com("Próximo canto", false, existe, seguinte),
        ];
        let mut linhas = Construtor::linhas_de("Canto de parede", &detalhe, 0, b, 2);
        linhas.extend(linhas_do_movel_ao_lado(&mut c, sessao, movel));
        secoes.push(SecaoDoPainel {
            titulo: "POSIÇÃO".into(),
            linhas,
        });
    }

    // ---- junção
    {
        let mut b = Vec::new();
        for (j, nome) in [
            (JuncaoCaixa::MinifixCavilha, "Minifix + cavilha"),
            (JuncaoCaixa::Cavilha, "Cavilha"),
            (JuncaoCaixa::Parafuso, "Parafuso"),
        ] {
            b.push(c.botao(nome, p.juncao == j, Acao::Editar(EdicaoDoMovel::Juncao(j))));
        }
        secoes.push(SecaoDoPainel {
            titulo: "JUNÇÃO DA CAIXA".into(),
            linhas: Construtor::linhas_de("", "", 0, b, 2),
        });
    }

    // ---- fundo
    {
        let rasgo = match p.fundo {
            Fundo::Rasgo { .. } => p.fundo,
            _ => padrao.fundo,
        };
        let b = vec![
            c.botao(
                "Encaixado em rasgo",
                matches!(p.fundo, Fundo::Rasgo { .. }),
                Acao::Editar(EdicaoDoMovel::Fundo(rasgo)),
            ),
            c.botao(
                "Sobreposto",
                matches!(p.fundo, Fundo::Sobreposto),
                Acao::Editar(EdicaoDoMovel::Fundo(Fundo::Sobreposto)),
            ),
            c.botao(
                "Sem fundo",
                matches!(p.fundo, Fundo::SemFundo),
                Acao::Editar(EdicaoDoMovel::Fundo(Fundo::SemFundo)),
            ),
        ];
        secoes.push(SecaoDoPainel {
            titulo: "FUNDO".into(),
            linhas: Construtor::linhas_de("", "", 0, b, 2),
        });
    }

    // ---- base e tampo
    {
        let pes = match p.base {
            Base::Pes { .. } => p.base,
            _ => match padrao.base {
                Base::Pes { .. } => padrao.base,
                _ => Base::Pes {
                    altura: Medida::de_decimos(1000),
                    recuo_rodape: Medida::de_decimos(500),
                },
            },
        };
        let rodape = match p.base {
            Base::Rodape { .. } => p.base,
            _ => Base::Rodape {
                altura: Medida::de_decimos(1000),
                recuo: Medida::de_decimos(500),
            },
        };
        let opcoes = [
            ("Pés", matches!(p.base, Base::Pes { .. }), pes),
            ("Rodapé", matches!(p.base, Base::Rodape { .. }), rodape),
            ("Chão", matches!(p.base, Base::Chao), Base::Chao),
            ("Suspenso", matches!(p.base, Base::Suspenso), Base::Suspenso),
        ];
        let b = opcoes
            .into_iter()
            .map(|(n, ativo, base)| {
                c.botao(
                    n,
                    ativo,
                    Acao::Editar(EdicaoDoMovel::Base {
                        trecho: p.trecho,
                        base,
                    }),
                )
            })
            .collect();
        secoes.push(SecaoDoPainel {
            titulo: "BASE".into(),
            linhas: Construtor::linhas_de("", "", 0, b, 2),
        });

        let travessas = match p.tampo {
            Tampo::Travessas { .. } => p.tampo,
            _ => Tampo::Travessas {
                largura: Medida::de_decimos(1000),
            },
        };
        let opcoes = [
            ("Inteiro", matches!(p.tampo, Tampo::Inteiro), Tampo::Inteiro),
            (
                "Travessas",
                matches!(p.tampo, Tampo::Travessas { .. }),
                travessas,
            ),
            ("Nenhum", matches!(p.tampo, Tampo::Nenhum), Tampo::Nenhum),
        ];
        let b = opcoes
            .into_iter()
            .map(|(n, ativo, t)| {
                c.botao(
                    n,
                    ativo,
                    Acao::Editar(EdicaoDoMovel::Tampo {
                        trecho: p.trecho,
                        tampo: t,
                    }),
                )
            })
            .collect();
        secoes.push(SecaoDoPainel {
            titulo: "TAMPO".into(),
            linhas: Construtor::linhas("", "", 0, b),
        });

        let [esq, dir] = p.lateral_a_vista;
        let b = vec![
            c.botao(
                "Esquerda",
                esq,
                Acao::Editar(EdicaoDoMovel::LateralAVista {
                    trecho: p.trecho,
                    esquerda: !esq,
                    direita: dir,
                }),
            ),
            c.botao(
                "Direita",
                dir,
                Acao::Editar(EdicaoDoMovel::LateralAVista {
                    trecho: p.trecho,
                    esquerda: esq,
                    direita: !dir,
                }),
            ),
        ];
        secoes.push(SecaoDoPainel {
            titulo: "LATERAL À VISTA".into(),
            linhas: Construtor::linhas_de("", "", 0, b, 2),
        });

        // Tamponamento por trecho (motor 11): um botão por lado. O lado que não pode levar
        // fica desabilitado, e a linha diz por quê. Material e avanço valem para os lados marcados.
        if let Some(estados) = sessao.tamponamentos_do_trecho(movel, p.trecho) {
            let rotulos = ["Esq.", "Dir.", "Sup.", "Inf."];
            // Um motivo por lado recusado, numa linha só: "Esq.: canto · Inf.: só em aéreo".
            let motivo = estados
                .iter()
                .filter_map(|e| Some(format!("{}: {}", rotulos[e.lado.indice()], e.resumo?)))
                .collect::<Vec<_>>()
                .join(" · ");
            let b = estados
                .iter()
                .map(|e| {
                    c.botao_com(
                        rotulos[e.lado.indice()],
                        e.marcado,
                        e.permitido || e.marcado,
                        Acao::Tamponamento { lado: e.lado },
                    )
                })
                .collect();
            let mut linhas = Construtor::linhas("Lados", &motivo, 0, b);
            if estados.iter().any(|e| e.marcado) {
                let atual = tamponamento_do_primeiro_marcado(sessao, movel, p.trecho);
                let material = atual.and_then(|t| t.material);
                let nome_do_material = material
                    .and_then(|id| projeto.obter(id))
                    .map_or("o da frente".to_owned(), |m| m.nome.clone());
                let codigo_atual = material
                    .and_then(|id| projeto.obter(id))
                    .map(|m| m.codigo.clone());
                let mut b = vec![c.botao(
                    "o da frente",
                    material.is_none(),
                    Acao::TamponamentoDoMaterial { codigo: None },
                )];
                b.extend(catalogo.chapas().take(MAXIMO_DE_OPCOES).map(|m| {
                    let ativo = codigo_atual.as_deref() == Some(m.codigo.as_str());
                    c.botao(
                        m.codigo.clone(),
                        ativo,
                        Acao::TamponamentoDoMaterial {
                            codigo: Some(m.codigo.clone()),
                        },
                    )
                }));
                linhas.extend(Construtor::linhas("Material", &nome_do_material, 0, b));
                let avanco = atual
                    .and_then(|t| t.avanco_frontal)
                    .map_or(String::new(), medida_em_mm);
                linhas.push(c.campo(
                    "Avanço (mm)",
                    "vazio = o padrão (espessura da frente + 2)",
                    0,
                    avanco,
                    Acao::TamponamentoDoAvanco,
                ));
            }
            secoes.push(SecaoDoPainel {
                titulo: "TAMPONAMENTO".into(),
                linhas,
            });
        }

        // Arremate por trecho (motor 13): um botão por lado (esquerdo, direito, superior). Cada
        // lado marcado tem a sua folga; sobra, retorno e material valem para todos os marcados.
        if let Some(estados) = sessao.arremates_do_trecho(movel, p.trecho) {
            let rotulos = ["Esq.", "Dir.", "Sup."];
            // Um motivo por lado recusado, numa linha só.
            let motivo = estados
                .iter()
                .filter_map(|e| {
                    Some(format!(
                        "{}: {}",
                        rotulos[e.lado.indice()],
                        e.motivo.as_deref()?
                    ))
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let b = estados
                .iter()
                .map(|e| {
                    c.botao_com(
                        rotulos[e.lado.indice()],
                        e.marcado,
                        e.permitido || e.marcado,
                        Acao::Arremate { lado: e.lado },
                    )
                })
                .collect();
            let mut linhas = Construtor::linhas("Arremate", &motivo, 0, b);
            if estados.iter().any(|e| e.marcado) {
                for e in estados.iter().filter(|e| e.marcado) {
                    let folga = arremate_do_lado_do_trecho(sessao, movel, p.trecho, e.lado)
                        .map_or(String::new(), |a| medida_em_mm(a.folga));
                    linhas.push(c.campo(
                        &format!("Folga {} (mm)", rotulos[e.lado.indice()]),
                        "da face de fora do móvel até a parede ou o teto",
                        0,
                        folga,
                        Acao::ArremateDaFolga { lado: e.lado },
                    ));
                    if e.lado == LadoDoArremate::Superior {
                        linhas.push(linha_da_folga_do_ambiente(
                            &mut c,
                            sessao,
                            movel,
                            p.trecho,
                            e.permitido,
                        ));
                    }
                }
                let atual = arremate_do_primeiro_marcado(sessao, movel, p.trecho);
                let material = atual.and_then(|a| a.material);
                let nome_do_material = material
                    .and_then(|id| projeto.obter(id))
                    .map_or("o da frente".to_owned(), |m| m.nome.clone());
                let codigo_atual = material
                    .and_then(|id| projeto.obter(id))
                    .map(|m| m.codigo.clone());
                let mut b = vec![c.botao(
                    "o da frente",
                    material.is_none(),
                    Acao::ArremateDoMaterial { codigo: None },
                )];
                b.extend(catalogo.chapas().take(MAXIMO_DE_OPCOES).map(|m| {
                    let ativo = codigo_atual.as_deref() == Some(m.codigo.as_str());
                    c.botao(
                        m.codigo.clone(),
                        ativo,
                        Acao::ArremateDoMaterial {
                            codigo: Some(m.codigo.clone()),
                        },
                    )
                }));
                linhas.extend(Construtor::linhas("Material", &nome_do_material, 0, b));
                let sobra = atual
                    .and_then(|a| a.sobra)
                    .map_or(String::new(), medida_em_mm);
                linhas.push(c.campo(
                    "Sobra (mm)",
                    "vazio = 10; a sobra vai só na peça da frente",
                    0,
                    sobra,
                    Acao::ArremateDaSobra,
                ));
                let retorno = atual
                    .and_then(|a| a.retorno)
                    .map_or(String::new(), medida_em_mm);
                linhas.push(c.campo(
                    "Retorno (mm)",
                    "vazio = 50; 0 = sem retorno",
                    0,
                    retorno,
                    Acao::ArremateDoRetorno,
                ));
            }
            secoes.push(SecaoDoPainel {
                titulo: "ARREMATE".into(),
                linhas,
            });
        }
    }

    // ---- materiais (as opções vêm do catálogo da empresa)
    {
        let mut linhas = Vec::new();
        let codigo_de = |id: Id<Material>| projeto.obter(id).map(|m| m.codigo.clone());
        for (rotulo, atual, papel) in [
            ("Caixa", &p.material_caixa, PapelDoMaterial::Caixa),
            ("Fundo", &p.material_fundo, PapelDoMaterial::Fundo),
            ("Frente", &p.material_frente, PapelDoMaterial::Frente),
        ] {
            let codigo_atual = atual.as_ref().and_then(|m| codigo_de(m.id));
            let b = catalogo
                .chapas()
                .take(MAXIMO_DE_OPCOES)
                .map(|m| {
                    let ativo = codigo_atual.as_deref() == Some(m.codigo.as_str());
                    c.botao(
                        m.codigo.clone(),
                        ativo,
                        Acao::MaterialDoCatalogo {
                            papel,
                            codigo: m.codigo.clone(),
                        },
                    )
                })
                .collect();
            let nome = atual.as_ref().map_or("—".to_owned(), |m| m.nome.clone());
            linhas.extend(Construtor::linhas(rotulo, &nome, 0, b));
        }
        for (rotulo, atual, papel) in [
            ("Fita da caixa", &p.fita_caixa, PapelDaFita::Caixa),
            ("Fita da frente", &p.fita_frente, PapelDaFita::Frente),
        ] {
            let codigo_atual = atual.as_ref().and_then(|m| codigo_de(m.id));
            let mut b = vec![c.botao(
                "Sem fita",
                atual.is_none(),
                Acao::FitaDoCatalogo {
                    papel,
                    codigo: None,
                },
            )];
            b.extend(catalogo.fitas().take(MAXIMO_DE_OPCOES).map(|m| {
                let ativo = codigo_atual.as_deref() == Some(m.codigo.as_str());
                c.botao(
                    m.codigo.clone(),
                    ativo,
                    Acao::FitaDoCatalogo {
                        papel,
                        codigo: Some(m.codigo.clone()),
                    },
                )
            }));
            let nome = atual
                .as_ref()
                .map_or("sem fita".to_owned(), |m| m.nome.clone());
            linhas.extend(Construtor::linhas(rotulo, &nome, 0, b));
        }
        let titulo = if catalogo.materiais.is_empty() {
            "MATERIAIS (importe o catálogo para trocar)"
        } else {
            "MATERIAIS"
        };
        secoes.push(SecaoDoPainel {
            titulo: titulo.into(),
            linhas,
        });
    }

    // ---- vãos
    {
        let mut linhas = Vec::new();
        // Primeira linha: os vãos largos. O botão só habilita com algum.
        let detalhe = match p.vaos_largos {
            0 => "nenhum vão largo".to_owned(),
            1 => "1 vão largo".to_owned(),
            n => format!("{n} vãos largos"),
        };
        let dividir = c.botao_com(
            "Dividir vãos largos",
            false,
            p.vaos_largos > 0,
            Acao::Editar(EdicaoDoMovel::DividirVaosLargos),
        );
        linhas.extend(Construtor::linhas_de(
            "Vãos largos",
            &detalhe,
            0,
            vec![dividir],
            1,
        ));
        let cobertos = vaos_cobertos(&p);
        for v in &p.vaos {
            linhas.extend(linhas_do_vao(
                &mut c,
                v,
                cobertos.get(&v.no).copied(),
                p.trechos,
                (&p.tubos_de_cabideiro, &p.suportes_de_cabideiro),
            ));
        }
        secoes.push(SecaoDoPainel {
            titulo: "VÃOS".into(),
            linhas,
        });
    }

    // ---- frentes
    {
        let mut linhas = Vec::new();
        for f in &p.frentes {
            linhas.extend(linhas_da_frente(&mut c, f, p.trechos));
        }
        if linhas.is_empty() {
            linhas.push(LinhaDoPainel {
                titulo: "Sem frentes".into(),
                detalhe: "Use \"Porta\" num vão para pôr uma.".into(),
                nivel: 0,
                botoes: Vec::new(),
                por_linha: BOTOES_POR_LINHA as i32,
                campo: None,
            });
        }
        secoes.push(SecaoDoPainel {
            titulo: "FRENTES".into(),
            linhas,
        });
    }

    let avisos_3d = sessao.avisos_ferragens_3d_para_tela(Some(movel));
    Some(Painel {
        movel,
        dimensoes: [
            medida_em_mm(p.largura),
            medida_em_mm(p.altura_total),
            medida_em_mm(p.profundidade),
        ],
        cabecalho: if p.trechos > 1 {
            format!("PROPRIEDADES DO MÓVEL, TRECHO {}", nome_do_trecho(p.trecho))
        } else {
            "PROPRIEDADES DO MÓVEL".into()
        },
        sem_medidas: false,
        secoes,
        acoes: c.acoes,
        motor_defasado: p.motor_defasado,
        falta: texto_da_falta(&sessao.falta_no_movel(movel)),
        avisos_ferragens_texto: avisos_3d.cabecalho_movel,
        avisos_ferragens: avisos_3d.avisos_do_movel,
    })
}

/// A frase do que falta no móvel: "Falta escolher: chapa da caixa, chapa do fundo e minifix." (com
/// um só, "Falta escolher: minifix."). `""` se nada falta.
fn texto_da_falta(falta: &[CampoDeCompletar]) -> String {
    let nomes: Vec<&str> = falta.iter().map(|c| c.nome()).collect();
    match nomes.split_last() {
        None => String::new(),
        Some((ultimo, [])) => format!("Falta escolher: {ultimo}."),
        Some((ultimo, resto)) => format!("Falta escolher: {} e {ultimo}.", resto.join(", ")),
    }
}

/// Painel de um móvel livre (só chapas soltas, sem caixa): sem medidas, só a linha AMBIENTE.
/// `None` se o móvel não existe.
fn montar_livre(sessao: &Sessao, movel: Id<Movel>) -> Option<Painel> {
    let projeto = sessao.projeto();
    let mut c = Construtor { acoes: Vec::new() };
    let secoes = secao_do_ambiente(&mut c, projeto, movel)?;
    let avisos_3d = sessao.avisos_ferragens_3d_para_tela(Some(movel));
    Some(Painel {
        movel,
        dimensoes: [String::new(), String::new(), String::new()],
        cabecalho: String::new(),
        sem_medidas: true,
        secoes: vec![secoes],
        acoes: c.acoes,
        motor_defasado: false,
        falta: String::new(),
        avisos_ferragens_texto: avisos_3d.cabecalho_movel,
        avisos_ferragens: avisos_3d.avisos_do_movel,
    })
}

/// A seção AMBIENTE: a linha com o nome do ambiente atual e um botão por ambiente do projeto.
/// Com menos de dois ambientes os botões aparecem, mas desabilitados (não há para onde ir).
fn secao_do_ambiente(
    c: &mut Construtor,
    projeto: &Projeto,
    movel: Id<Movel>,
) -> Option<SecaoDoPainel> {
    let atual = projeto.obter(movel)?.ambiente;
    let opcoes = crate::inserir_ui::opcoes_de_ambiente(projeto);
    let habilitado = opcoes.len() >= 2;
    let nome_atual = opcoes
        .iter()
        .find(|(id, _)| *id == atual)
        .map(|(_, nome)| nome.clone())
        .unwrap_or_default();
    let mut botoes = Vec::new();
    for (ambiente, nome) in opcoes {
        let ativo = ambiente == atual;
        botoes.push(c.botao_com(nome, ativo, habilitado, Acao::MudarAmbiente { ambiente }));
    }
    Some(SecaoDoPainel {
        titulo: "AMBIENTE".into(),
        linhas: Construtor::linhas("Ambiente", &nome_atual, 0, botoes),
    })
}

/// As linhas de um canto da seção CANTO (F2b-2, §1): o título com o estado, a virada, quem passa,
/// o tipo e a régua. No L, a virada e quem passa são botões. No U, a virada é um "Inverter lados"
/// no primeiro canto (troca as duas juntas), e quem passa é o trecho do meio, dito no detalhe.
fn linhas_do_canto(c: &mut Construtor, p: &ParametrosDoMovel, k: usize) -> Vec<LinhaDoPainel> {
    let canto = &p.cantos[k];
    let (a, b) = (canto.trechos.0.as_str(), canto.trechos.1.as_str());
    let virada = match canto.virada {
        Lado::Esquerda => "esquerda",
        Lado::Direita => "direita",
    };
    let nome_do_que_passa = match canto.passa {
        Passa::Primeiro => a,
        Passa::Segundo => b,
    };
    let quem_passa = if canto.passa_editavel {
        format!("passa {nome_do_que_passa}")
    } else {
        format!("passa {nome_do_que_passa}, o do meio")
    };
    // O detalhe diz o tipo de verdade. No aberto a régua é a coluna de canto (a mesma folga).
    let (tipo_do_canto, regua_do_canto) = match canto.tipo {
        TipoDeCanto::Cego => ("cego", format!(" · régua {} mm", medida_em_mm(canto.regua))),
        TipoDeCanto::Aberto => (
            "aberto",
            format!(" · coluna {} mm", medida_em_mm(canto.regua)),
        ),
        // O diagonal não tem régua nem coluna: o detalhe é só o tipo, sem o trecho da régua.
        TipoDeCanto::Diagonal => ("diagonal", String::new()),
    };
    let detalhe = format!("{tipo_do_canto} · {quem_passa} · vira à {virada}{regua_do_canto}");
    let mut linhas = vec![LinhaDoPainel {
        titulo: format!("Canto {a}–{b}"),
        detalhe,
        nivel: 0,
        botoes: Vec::new(),
        por_linha: BOTOES_POR_LINHA as i32,
        campo: None,
    }];
    // Cada botão troca o canto `k` (ou as viradas, no U) e manda a receita inteira num passo.
    let todos = canto_de_cada(p);
    if canto.virada_editavel_sozinha {
        let mut botoes = Vec::new();
        for (lado, texto) in [(Lado::Esquerda, "Esquerda"), (Lado::Direita, "Direita")] {
            let mut novo = todos.clone();
            novo[k].virada = lado;
            botoes.push(c.botao(
                texto,
                canto.virada == lado,
                Acao::Editar(EdicaoDoMovel::Cantos(novo)),
            ));
        }
        linhas.extend(Construtor::linhas("Virada", "", 1, botoes));
    } else if k == 0 {
        let mut novo = todos.clone();
        for x in &mut novo {
            x.virada = match x.virada {
                Lado::Esquerda => Lado::Direita,
                Lado::Direita => Lado::Esquerda,
            };
        }
        let botoes = vec![c.botao(
            "Inverter lados",
            false,
            Acao::Editar(EdicaoDoMovel::Cantos(novo)),
        )];
        linhas.extend(Construtor::linhas("Virada", "as duas juntas", 1, botoes));
    }
    if canto.passa_editavel {
        let mut botoes = Vec::new();
        for (passa, nome) in [(Passa::Primeiro, a), (Passa::Segundo, b)] {
            let mut novo = todos.clone();
            novo[k].passa = passa;
            botoes.push(c.botao(
                format!("Passa {nome}"),
                canto.passa == passa,
                Acao::Editar(EdicaoDoMovel::Cantos(novo)),
            ));
        }
        linhas.extend(Construtor::linhas("Quem passa", "", 1, botoes));
    }
    // Cada botão troca o tipo só deste canto (como a virada e quem passa). O diagonal só se oferece
    // no L (dois trechos e um canto): no U não há canto diagonal.
    let em_l = p.trechos == 2 && p.cantos.len() == 1;
    let mut tipos = vec![(TipoDeCanto::Cego, "Cego"), (TipoDeCanto::Aberto, "Aberto")];
    if em_l {
        tipos.push((TipoDeCanto::Diagonal, "Diagonal"));
    }
    let mut tipo = Vec::new();
    for (tipo_novo, texto) in tipos {
        let mut novo = todos.clone();
        novo[k].tipo = tipo_novo;
        tipo.push(c.botao(
            texto,
            canto.tipo == tipo_novo,
            Acao::Editar(EdicaoDoMovel::Cantos(novo)),
        ));
    }
    linhas.extend(Construtor::linhas("Tipo", "", 1, tipo));
    // A régua do canto nos tipos cego e aberto: no cego é a folga; no aberto é a coluna de canto
    // (a mesma folga e a mesma peça). O campo é o mesmo valor e a mesma ação. No diagonal a régua
    // não tem efeito, e o campo não aparece.
    let campo_da_regua = match canto.tipo {
        TipoDeCanto::Cego => Some(("Régua", "mm, de 0 a 300 (0 = sem régua)")),
        TipoDeCanto::Aberto => Some(("Coluna", "mm, de 0 a 300 (0 = sem coluna)")),
        TipoDeCanto::Diagonal => None,
    };
    if let Some((titulo, detalhe_do_campo)) = campo_da_regua {
        linhas.push(c.campo(
            titulo,
            detalhe_do_campo,
            1,
            medida_em_mm(canto.regua),
            Acao::ReguaDoCanto { indice: k },
        ));
    }
    linhas
}

/// Os cantos da receita como a edição os recebe (a ordem é a da receita).
fn canto_de_cada(p: &ParametrosDoMovel) -> Vec<Canto> {
    p.cantos
        .iter()
        .map(|c: &ParametrosDoCanto| Canto {
            virada: c.virada,
            passa: c.passa,
            tipo: c.tipo,
            regua: c.regua,
        })
        .collect()
}

/// O lado do encosto como a frase diz: "à direita de", "vai para a esquerda de".
fn nome_do_lado(lado: LadoDoVizinho) -> &'static str {
    match lado {
        LadoDoVizinho::Esquerda => "esquerda",
        LadoDoVizinho::Direita => "direita",
    }
}

/// As linhas "Móvel ao lado" da seção POSIÇÃO, depois das de "Canto de parede". Os encostos vêm de
/// uma conta só. "Encostar no móvel ao lado" usa o preferido; "Próximo lado" anda pela ordem dos
/// encostos sem as posições repetidas (como o "Próximo canto") e vai ao primeiro quando o móvel não
/// está em nenhum. Um botão por linha: a bandeja é estreita.
fn linhas_do_movel_ao_lado(
    c: &mut Construtor,
    sessao: &Sessao,
    movel: Id<Movel>,
) -> Vec<LinhaDoPainel> {
    let Some(m) = sessao.projeto().obter(movel) else {
        return Vec::new();
    };
    let (posicao, encostado) = (m.posicao, m.encostado_em.is_some());
    let encostos: Vec<Encosto> = sessao.encostos_ao_lado(movel);
    // Dois encostos podem dar a mesma posição (o espaço exato entre dois vizinhos). O lugar na
    // ordem é o do primeiro; o encosto que vale é o primeiro que tem parede, porque o "Próximo"
    // grava a parede dele. Se nenhum tem, fica o primeiro.
    let mut em_ordem: Vec<&Encosto> = Vec::new();
    for e in &encostos {
        match em_ordem
            .iter()
            .position(|v| mesma_posicao(&v.posicao, &e.posicao))
        {
            None => em_ordem.push(e),
            Some(k) if em_ordem[k].parede.is_none() && e.parede.is_some() => em_ordem[k] = e,
            Some(_) => {}
        }
    }
    let atual = em_ordem
        .iter()
        .position(|e| mesma_posicao(&e.posicao, &posicao));
    let (botoes, detalhe) = match preferido(&encostos, encostado) {
        None => {
            let frase = sessao
                .motivo_sem_encosto(movel)
                .unwrap_or("não há onde encostar");
            (
                vec![
                    c.botao_com(
                        "Encostar no móvel ao lado",
                        false,
                        false,
                        Acao::SemMovelAoLado,
                    ),
                    c.botao_com("Próximo lado", false, false, Acao::SemMovelAoLado),
                ],
                frase.to_owned(),
            )
        }
        Some(preferido_da_lista) => {
            // O encosto que vale é o de `em_ordem` com a mesma posição do preferido: o que tem
            // parede, quando há mais de um na posição. Sempre existe; na falta, fica o preferido.
            let p = em_ordem
                .iter()
                .copied()
                .find(|e| mesma_posicao(&e.posicao, &preferido_da_lista.posicao))
                .unwrap_or(preferido_da_lista);
            let seguinte = em_ordem[atual.map_or(0, |k| (k + 1) % em_ordem.len())];
            let detalhe = match atual {
                Some(k) => {
                    let e = em_ordem[k];
                    format!("à {} de {}", nome_do_lado(e.lado), e.rotulo)
                }
                None => format!("vai para a {} de {}", nome_do_lado(p.lado), p.rotulo),
            };
            (
                vec![
                    c.botao_com(
                        "Encostar no móvel ao lado",
                        false,
                        true,
                        Acao::EncostarAoLado {
                            vizinho: p.vizinho,
                            lado: p.lado,
                        },
                    ),
                    c.botao_com(
                        "Próximo lado",
                        false,
                        true,
                        Acao::EncostarAoLado {
                            vizinho: seguinte.vizinho,
                            lado: seguinte.lado,
                        },
                    ),
                ],
                detalhe,
            )
        }
    };
    Construtor::linhas_de("Móvel ao lado", &detalhe, 0, botoes, 1)
}

/// Se as duas posições são a mesma (translação e rotação, com a tolerância de 1e-6).
fn mesma_posicao(a: &Transformacao, b: &Transformacao) -> bool {
    a.translacao
        .iter()
        .zip(b.translacao)
        .all(|(x, y)| (x - y).abs() < 1e-6)
        && a.rotacao
            .iter()
            .flatten()
            .zip(b.rotacao.iter().flatten())
            .all(|(x, y)| (x - y).abs() < 1e-6)
}

/// A frente que cobre cada vão (direta ou de um vão acima), com o tipo dela. Frente "aberto" não
/// conta. Se há mais de uma, a de correr ou a de canto ganha. Pôr porta ou gaveteiro num vão já
/// coberto faria duas frentes sobre o mesmo lugar, e o motor só gera uma.
fn vaos_cobertos(p: &ParametrosDoMovel) -> std::collections::HashMap<u32, TipoFrente> {
    let mut diretos: std::collections::HashMap<u32, TipoFrente> = std::collections::HashMap::new();
    for f in p.frentes.iter().filter(|f| f.tipo != TipoFrente::Aberto) {
        for no in &f.cobre {
            diretos
                .entry(*no)
                .and_modify(|t| *t = mais_forte(*t, f.tipo))
                .or_insert(f.tipo);
        }
    }
    let mut cobertos = std::collections::HashMap::new();
    // Os vãos vêm em profundidade: a pilha guarda (nível, quem cobre) dos ancestrais.
    let mut pilha: Vec<(usize, Option<TipoFrente>)> = Vec::new();
    for v in &p.vaos {
        while pilha.last().is_some_and(|(n, _)| *n >= v.nivel) {
            pilha.pop();
        }
        let de_cima = pilha.last().and_then(|(_, c)| *c);
        let quem = match (diretos.get(&v.no).copied(), de_cima) {
            (Some(d), Some(a)) => Some(mais_forte(d, a)),
            (d, a) => d.or(a),
        };
        if let Some(t) = quem {
            cobertos.insert(v.no, t);
        }
        pilha.push((v.nivel, quem));
    }
    cobertos
}

/// Entre duas frentes que cobrem o mesmo vão, a de correr ou a de canto ganha; senão, `a`.
fn mais_forte(a: TipoFrente, b: TipoFrente) -> TipoFrente {
    let prevalece = |t: TipoFrente| matches!(t, TipoFrente::Correr | TipoFrente::PortaDeCanto);
    if prevalece(b) && !prevalece(a) { b } else { a }
}

/// A dica do vão livre: o que fazer para pôr gaveta ou porta nele. `None` quando não há o que
/// dizer: o vão tem gaveteiro; a frente que o cobre é de correr ou de canto (não se repõe assim);
/// ou o vão está vazio e sem cobertura.
fn dica_do_vao(
    quem_cobre: Option<TipoFrente>,
    tem_itens: bool,
    tem_gaveteiro: bool,
    tem_cabideiro: bool,
) -> Option<[&'static str; 2]> {
    if tem_gaveteiro {
        return None;
    }
    match quem_cobre {
        Some(TipoFrente::Correr | TipoFrente::PortaDeCanto) => None,
        Some(_) => Some([
            "Para pôr gaveta ou outra porta,",
            "clique antes em \"Remover frente\".",
        ]),
        // Vão com cabideiro não se divide.
        None if tem_cabideiro => Some(["Para pôr gaveta, tire antes o que há", "no vão."]),
        None if tem_itens => Some([
            "Para pôr gaveta, tire antes o que há",
            "no vão, ou divida o vão.",
        ]),
        None => None,
    }
}

/// Um item de ferragem do projeto para escolher (id e nome).
type OpcaoDeFerragem = (Id<ItemFerragem>, String);

/// As linhas de um vão. Com mais de um trecho, o título começa pela letra do trecho ("B · Vão 3").
fn linhas_do_vao(
    c: &mut Construtor,
    v: &LinhaDeVao,
    quem_cobre: Option<TipoFrente>,
    trechos: usize,
    cabideiros: (&[OpcaoDeFerragem], &[OpcaoDeFerragem]),
) -> Vec<LinhaDoPainel> {
    let coberto = quem_cobre.is_some();
    let nivel = v.nivel as i32;
    let prefixo = prefixo_do_trecho(v.trecho, trechos);
    let titulo = if v.nivel == 0 {
        format!("{prefixo}Vão {} (inteiro)", v.no)
    } else {
        format!("{prefixo}Vão {}", v.no)
    };
    match &v.conteudo {
        ConteudoDoVao::Dividido { sentido, partes } => {
            let como = match sentido {
                Sentido::Vertical => "lado a lado",
                Sentido::Horizontal => "empilhadas",
            };
            let detalhe = format!("{} · {partes} partes {como}", tamanho_em_texto(v.tamanho));
            let b = vec![c.botao(
                "Juntar",
                false,
                Acao::Editar(EdicaoDoMovel::JuntarVao { no: v.no }),
            )];
            Construtor::linhas(&titulo, detalhe.trim_start_matches(" · "), nivel, b)
        }
        ConteudoDoVao::Livre(itens) => {
            let dividir = |c: &mut Construtor, texto: &str, sentido, partes| {
                c.botao(
                    texto,
                    false,
                    Acao::Editar(EdicaoDoMovel::DividirVao {
                        no: v.no,
                        sentido,
                        partes,
                    }),
                )
            };
            let tem_gaveteiro = v.frentes_do_gaveteiro.is_some();
            let mut b = vec![
                dividir(c, "Dividir ┃ 2", Sentido::Vertical, 2),
                dividir(c, "Dividir ┃ 3", Sentido::Vertical, 3),
                dividir(c, "Dividir ━ 2", Sentido::Horizontal, 2),
                dividir(c, "Dividir ━ 3", Sentido::Horizontal, 3),
            ];
            if !tem_gaveteiro {
                for n in 1..=3u8 {
                    b.push(c.botao(
                        format!("{n} prat."),
                        false,
                        Acao::Editar(EdicaoDoMovel::Prateleiras {
                            no: v.no,
                            quantidade: n,
                        }),
                    ));
                }
            }
            if itens.is_empty() && !coberto {
                b.push(c.botao(
                    "Gaveteiro 3",
                    false,
                    Acao::Gaveteiro {
                        no: v.no,
                        gavetas: 3,
                    },
                ));
            }
            // O cabideiro põe-se só em vão vazio, e tira-se do que o tem. Vale também com porta
            // (de abrir ou de correr) na frente do vão: o tubo fica atrás dela.
            let tem = v.cabideiro.is_some();
            b.push(c.botao_com(
                "Cabideiro",
                tem,
                itens.is_empty() || tem,
                Acao::Cabideiro { no: v.no },
            ));
            if !coberto {
                b.push(c.botao("Porta", false, Acao::PortaNoVao { no: v.no }));
            }
            let mut linhas = Construtor::linhas(&titulo, &tamanho_em_texto(v.tamanho), nivel, b);
            for (no, texto) in itens {
                let mut b = Vec::new();
                // A linha do gaveteiro leva o botão que abre o painel das medidas das gavetas.
                if v.frentes_do_gaveteiro
                    .as_ref()
                    .is_some_and(|(i, _)| i == no)
                {
                    b.push(c.botao("Medidas…", false, Acao::AbrirGaveteiro { item: *no }));
                }
                b.push(c.botao(
                    "Tirar",
                    false,
                    Acao::Editar(EdicaoDoMovel::RemoverItem { no: *no }),
                ));
                linhas.extend(Construtor::linhas(texto, "", nivel + 1, b));
            }
            // O cabideiro do vão: tubo e suporte (um botão por item do projeto) e a distância do topo.
            if let Some(cab) = &v.cabideiro {
                let (tubos, suportes) = cabideiros;
                let mut b_tubo = Vec::new();
                for (id, nome) in tubos {
                    b_tubo.push(c.botao(
                        nome.clone(),
                        *id == cab.tubo,
                        Acao::Editar(EdicaoDoMovel::CampoDoCabideiro {
                            no: v.no,
                            campo: CampoDoCabideiro::Tubo(*id),
                        }),
                    ));
                }
                linhas.extend(Construtor::linhas("Tubo", "", nivel + 1, b_tubo));
                let mut b_suporte = Vec::new();
                for (id, nome) in suportes {
                    b_suporte.push(c.botao(
                        nome.clone(),
                        cab.suporte == Some(*id),
                        Acao::Editar(EdicaoDoMovel::CampoDoCabideiro {
                            no: v.no,
                            campo: CampoDoCabideiro::Suporte(Some(*id)),
                        }),
                    ));
                }
                b_suporte.push(c.botao(
                    "Sem suporte",
                    cab.suporte.is_none(),
                    Acao::Editar(EdicaoDoMovel::CampoDoCabideiro {
                        no: v.no,
                        campo: CampoDoCabideiro::Suporte(None),
                    }),
                ));
                linhas.extend(Construtor::linhas("Suporte", "", nivel + 1, b_suporte));
                linhas.push(c.campo(
                    "Distância do topo (mm)",
                    "vazio = a da regra do tubo",
                    nivel + 1,
                    cab.distancia_topo.map(medida_em_mm).unwrap_or_default(),
                    Acao::DistanciaDoCabideiro { no: v.no },
                ));
            }
            if !tem_gaveteiro {
                linhas.push(c.campo(
                    "Prateleira fixa",
                    "Vão livre embaixo (mm)",
                    nivel + 1,
                    String::new(),
                    Acao::PrateleiraFixa { no: v.no },
                ));
            }
            if itens.is_empty() && !coberto {
                linhas.push(c.campo(
                    "Número de gavetas",
                    "1 a 12",
                    nivel + 1,
                    String::new(),
                    Acao::QuantidadeGavetas { no: v.no },
                ));
            }
            if let Some((item, frentes)) = &v.frentes_do_gaveteiro {
                for (indice, altura) in frentes.iter().enumerate() {
                    let valor = match altura {
                        Tamanho::Fixo(m) => medida_em_mm(*m),
                        Tamanho::Proporcao(p) => format!("{p}x"),
                    };
                    let gerada = v.alturas_geradas.get(indice).copied().flatten();
                    linhas.push(c.campo(
                        &format!("Gaveta {}", indice + 1),
                        &detalhe_da_gaveta(altura, gerada),
                        nivel + 1,
                        valor,
                        Acao::AlturaFrenteGaveta {
                            vao: v.no,
                            item: *item,
                            indice,
                        },
                    ));
                }
            }
            // Com a frente cobrindo o vão, "Porta" e "Gaveteiro 3" somem: a linha diz como liberar.
            // Vão sem frente que já tem itens (ex.: a prateleira de fábrica) e sem gaveteiro também
            // esconde "Gaveteiro 3" e "Número de gavetas": a linha diz o que tirar. Uma exclui a outra.
            // Cada dica são duas linhas só de título (o texto da tela cortava quando era uma).
            // A dica só sai quando o que ela manda fazer funciona (ver `dica_do_vao`).
            if let Some(dica) = dica_do_vao(
                quem_cobre,
                !itens.is_empty(),
                tem_gaveteiro,
                v.cabideiro.is_some(),
            ) {
                for texto in dica {
                    linhas.extend(Construtor::linhas(texto, "", nivel + 1, Vec::new()));
                }
            }
            linhas
        }
    }
}

/// As linhas de uma frente. Com mais de um trecho, o título começa pela letra do trecho.
fn linhas_da_frente(c: &mut Construtor, f: &LinhaDeFrente, trechos: usize) -> Vec<LinhaDoPainel> {
    let prefixo = prefixo_do_trecho(f.trecho, trechos);
    let titulo = match f.folhas {
        Some(n) => format!(
            "{prefixo}Frente {}: {}, {n} folhas",
            f.no,
            if f.por_fora {
                "Correr por fora"
            } else {
                "Correr"
            }
        ),
        None => format!("{prefixo}Frente {}: {}", f.no, nome_do_tipo(f.tipo)),
    };
    let vaos = f
        .cobre
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let detalhe = if f.folhas.is_some() {
        format!("cobre o vão {vaos}; \"Portas…\" ou um clique numa folha abre o painel das portas")
    } else {
        format!("cobre o vão {vaos}")
    };
    let tipos = [
        TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        TipoFrente::Porta {
            lado: LadoPorta::Direita,
        },
        TipoFrente::ParDePortas,
        TipoFrente::Basculante,
        TipoFrente::Correr,
        TipoFrente::Fixa,
        TipoFrente::Aberto,
    ];
    let mut b: Vec<BotaoTela> = tipos
        .into_iter()
        .map(|t| {
            c.botao(
                nome_do_tipo(t),
                t == f.tipo,
                Acao::Editar(EdicaoDoMovel::Frente {
                    no: f.no,
                    alteracao: AlteracaoDeFrente::Tipo(t),
                }),
            )
        })
        .collect();
    // A porta de canto só aparece na frente que já é dela, marcada e sem ação: trocar outra frente
    // para porta de canto não é uma edição (ela nasce na inserção do canto em L).
    if f.tipo == TipoFrente::PortaDeCanto {
        b.insert(
            0,
            c.botao_com(
                nome_do_tipo(TipoFrente::PortaDeCanto),
                true,
                false,
                Acao::Editar(EdicaoDoMovel::Frente {
                    no: f.no,
                    alteracao: AlteracaoDeFrente::Tipo(TipoFrente::PortaDeCanto),
                }),
            ),
        );
    }
    let mut linhas = Construtor::linhas(&titulo, &detalhe, 0, b);
    // A folha de correr não tem sobreposição sobre a caixa (a das folhas entre si vem do padrão
    // construtivo): a linha só vale para as outras frentes.
    if f.tipo != TipoFrente::Correr {
        let b: Vec<BotaoTela> = [
            Sobreposicao::Total,
            Sobreposicao::Meia,
            Sobreposicao::Embutida,
        ]
        .into_iter()
        .map(|s| {
            c.botao(
                nome_da_sobreposicao(s),
                s == f.sobreposicao,
                Acao::Editar(EdicaoDoMovel::Frente {
                    no: f.no,
                    alteracao: AlteracaoDeFrente::Sobreposicao(s),
                }),
            )
        })
        .collect();
        linhas.extend(Construtor::linhas("Sobreposição", "", 0, b));
    }
    let mut b = Vec::new();
    if f.folhas.is_some() {
        b.push(c.botao("Portas…", false, Acao::AbrirCorrer { no: f.no }));
    }
    if eh_porta(f.tipo) && f.dobradica.is_none() {
        b.push(c.botao("Pôr dobradiça", false, Acao::DobradicaNaFrente { no: f.no }));
    }
    if matches!(f.tipo, TipoFrente::Basculante) && f.pistao.is_none() {
        b.push(c.botao("Pôr pistão", false, Acao::PistaoNaFrente { no: f.no }));
    }
    if !matches!(f.tipo, TipoFrente::Aberto) && f.puxador.is_none() {
        b.push(c.botao("Pôr puxador", false, Acao::PuxadorNaFrente { no: f.no }));
    }
    b.push(c.botao(
        "Remover frente",
        false,
        Acao::Editar(EdicaoDoMovel::RemoverFrente { no: f.no }),
    ));
    linhas.extend(Construtor::linhas_de("", "", 0, b, 2));
    linhas
}

// ------------------------------------------------------------------------------------------
// Executar
// ------------------------------------------------------------------------------------------

/// A ferragem do projeto (ou, na falta, do catálogo) que serve ao `serve`.
fn ferragem(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    para: &str,
    serve: fn(&RegraFuracao) -> bool,
) -> Result<Id<ItemFerragem>, String> {
    if let Some((id, _)) = sessao
        .projeto()
        .itens_ferragem()
        .iter()
        .find(|(_, i)| serve(&i.regra))
    {
        return Ok(id);
    }
    let codigo = catalogo
        .itens
        .iter()
        .find(|i| serve(&i.regra))
        .map(|i| i.codigo.clone())
        .ok_or_else(|| {
            format!("Não há {para} no projeto nem no catálogo. Importe o catálogo da empresa.")
        })?;
    sessao
        .trazer_item_do_catalogo(catalogo, &codigo)
        .map_err(|e| e.to_string())
}

fn e_corredica(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::CorredicaTelescopica(_))
}
fn e_dobradica(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::DobradicaCaneco(_))
}
fn e_puxador(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Puxador(_))
}
fn e_pistao(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Pistao(_))
}

/// Faz o que o botão pede. Devolve as pendências do motor (frases) ou a recusa em texto; a
/// sessão deixa a mensagem da barra de status.
///
/// O material trazido do catálogo para a ação e a edição que o usa são **um passo só** de desfazer
/// (ver `Sessao::passo_unico`). Se a edição for recusada, nada entra no histórico, e as ferragens
/// trazidas do catálogo (que não entram no histórico) saem de novo.
pub fn executar(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    movel: Id<Movel>,
    acao: &Acao,
) -> Result<Vec<String>, String> {
    // Os avisos de materiais do acervo que saíram sem imagens vêm antes das pendências do motor.
    let acervo = sessao.acervo();
    let mut avisos = Vec::new();
    let pendencias = sessao.desfazendo_copias_se_falhar(|s| {
        s.passo_unico(|s| {
            executar_e_deixar_copias(s, catalogo, movel, acao, acervo.as_deref(), &mut avisos)
        })
    })?;
    avisos.extend(pendencias);
    Ok(avisos)
}

/// Traz o material do catálogo para o projeto, com as imagens do acervo quando a cópia tem origem nele.
/// Os avisos (acervo não instalado, item de outra revisão...) vão para `avisos`.
fn trazer_material(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    codigo: &str,
    acervo: Option<&Acervos>,
    avisos: &mut Vec<String>,
) -> Result<Id<Material>, String> {
    let (id, do_acervo) = sessao
        .trazer_material_do_catalogo(catalogo, codigo, acervo)
        .map_err(|e| e.to_string())?;
    avisos.extend(do_acervo);
    Ok(id)
}

fn executar_e_deixar_copias(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    movel: Id<Movel>,
    acao: &Acao,
    acervo: Option<&Acervos>,
    avisos: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    // Um botão de canto que já está no valor pedido (o "Cego" ativo, a virada ou o passa atuais)
    // não faz passo de desfazer vazio.
    if let Acao::Editar(EdicaoDoMovel::Cantos(novo)) = acao
        && sessao
            .parametros_do_movel(movel)
            .is_some_and(|p| canto_de_cada(&p) == *novo)
    {
        return Ok(Vec::new());
    }
    // O trecho que o painel mostra é o que recebe a edição.
    let trecho = sessao.parametros_do_movel(movel).map_or(0, |p| p.trecho);
    let edicao = match acao {
        Acao::Editar(e) => e.clone(),
        Acao::MaterialDoCatalogo { papel, codigo } => {
            let material = trazer_material(sessao, catalogo, codigo, acervo, avisos)?;
            EdicaoDoMovel::Material {
                trecho,
                papel: *papel,
                material,
            }
        }
        Acao::FitaDoCatalogo { papel, codigo } => {
            let material = match codigo {
                Some(c) => Some(trazer_material(sessao, catalogo, c, acervo, avisos)?),
                None => None,
            };
            EdicaoDoMovel::Fita {
                trecho,
                papel: *papel,
                material,
            }
        }
        Acao::Tamponamento { lado } => {
            return sessao
                .alternar_tamponamento(movel, trecho, *lado)
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::TamponamentoDoMaterial { codigo } => {
            let material = match codigo {
                Some(c) => Some(trazer_material(sessao, catalogo, c, acervo, avisos)?),
                None => None,
            };
            let avanco = tamponamento_do_primeiro_marcado(sessao, movel, trecho)
                .and_then(|t| t.avanco_frontal);
            return sessao
                .aplicar_tamponamento_do_trecho(movel, trecho, material, avanco)
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::TamponamentoDoAvanco => return Err("Informe o avanço no campo.".into()),
        Acao::Arremate { lado } => {
            return sessao
                .alternar_arremate(movel, trecho, *lado, None)
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::ArremateDoMaterial { codigo } => {
            let material = match codigo {
                Some(c) => Some(trazer_material(sessao, catalogo, c, acervo, avisos)?),
                None => None,
            };
            let atual = arremate_do_primeiro_marcado(sessao, movel, trecho);
            return sessao
                .aplicar_arremate_do_trecho(
                    movel,
                    trecho,
                    material,
                    atual.and_then(|a| a.sobra),
                    atual.and_then(|a| a.retorno),
                )
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::ArremateDaFolga { .. } | Acao::ArremateDaSobra | Acao::ArremateDoRetorno => {
            return Err("Informe o valor no campo.".into());
        }
        Acao::MudarAmbiente { ambiente } => {
            return sessao
                .mudar_ambiente_do_movel(movel, *ambiente)
                .map(|_| Vec::new())
                .map_err(|e| e.to_string());
        }
        // A sugestão do ambiente vira a folga do superior pelo mesmo caminho de digitar a folga:
        // um passo de desfazer.
        Acao::FolgaSuperiorDoAmbiente => {
            let sugerida = sessao
                .folga_superior_pelo_ambiente(movel, trecho)
                .ok_or("Sem sugestão do ambiente para esse superior.")?;
            return sessao
                .mudar_folga_do_arremate(movel, trecho, LadoDoArremate::Superior, sugerida.mm())
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::Gaveteiro { no, gavetas } => {
            let corredica = ferragem(sessao, catalogo, "corrediça", e_corredica)?;
            let puxador = ferragem(sessao, catalogo, "puxador", e_puxador).ok();
            EdicaoDoMovel::AdicionarGaveteiro {
                no: *no,
                gavetas: *gavetas,
                corredica,
                puxador,
            }
        }
        Acao::Cabideiro { no } => {
            return sessao
                .alternar_cabideiro(*no)
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::QuantidadeGavetas { .. }
        | Acao::DistanciaDoCabideiro { .. }
        | Acao::PrateleiraFixa { .. }
        | Acao::AlturaFrenteGaveta { .. }
        | Acao::ReguaDoCanto { .. } => return Err("Informe o valor no campo.".into()),
        Acao::CantoAberto => {
            return Err("Não há canto de parede para encaixar.".into());
        }
        Acao::EncaixarNoCanto { fundo, lado } => {
            return sessao
                .encaixar_no_canto(movel, *fundo, *lado)
                .map(|e| e.avisos)
                .map_err(|e| e.to_string());
        }
        Acao::SemMovelAoLado => {
            return Err("Não há móvel ao lado para encostar.".into());
        }
        Acao::EncostarAoLado { vizinho, lado } => {
            return sessao
                .encostar_ao_lado(movel, *vizinho, *lado)
                .map(|e| e.avisos)
                .map_err(|e| e.to_string());
        }
        // Abrir o painel não muda o projeto: quem trata é o `ligar` (precisa do estado da janela).
        Acao::AbrirGaveteiro { .. } | Acao::AbrirCorrer { .. } => return Ok(Vec::new()),
        Acao::PortaNoVao { no } => {
            let dobradica = ferragem(sessao, catalogo, "dobradiça", e_dobradica).ok();
            let puxador = ferragem(sessao, catalogo, "puxador", e_puxador).ok();
            EdicaoDoMovel::AdicionarFrente {
                cobre: vec![*no],
                tipo: TipoFrente::Porta {
                    lado: LadoPorta::Esquerda,
                },
                dobradica,
                puxador,
            }
        }
        Acao::DobradicaNaFrente { no } => {
            let id = ferragem(sessao, catalogo, "dobradiça", e_dobradica)?;
            EdicaoDoMovel::Frente {
                no: *no,
                alteracao: AlteracaoDeFrente::Dobradica(Some(id)),
            }
        }
        Acao::PuxadorNaFrente { no } => {
            let id = ferragem(sessao, catalogo, "puxador", e_puxador)?;
            EdicaoDoMovel::Frente {
                no: *no,
                alteracao: AlteracaoDeFrente::Puxador(Some(id)),
            }
        }
        Acao::PistaoNaFrente { no } => {
            let id = ferragem(sessao, catalogo, "pistão", e_pistao)?;
            EdicaoDoMovel::Frente {
                no: *no,
                alteracao: AlteracaoDeFrente::Pistao(Some(id)),
            }
        }
    };
    sessao
        .editar_movel(movel, edicao)
        .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
        .map_err(|e| e.to_string())
}

/// Muda uma das três medidas (0 = largura, 1 = altura, 2 = profundidade) a partir do texto
/// digitado ("720", "72cm", "0,72m"). Texto igual ao que já vale não faz nada.
///
/// A altura é a **total, com os pés ou o rodapé** (decisão F7): o painel mostra e edita
/// `ParametrosDoMovel::altura_total`, e a caixa fica com ela menos a altura da base.
pub fn mudar_dimensao(
    sessao: &mut Sessao,
    movel: Id<Movel>,
    indice: usize,
    texto: &str,
) -> Result<Vec<String>, String> {
    let mm = ler_medida(texto).map_err(|e| e.to_string())?;
    let nova = Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or("medida fora do que o programa aceita")?;
    let atual = sessao
        .parametros_do_movel(movel)
        .ok_or("o móvel não tem caixa para editar")?;
    let antiga = [atual.largura, atual.altura_total, atual.profundidade][indice];
    // Medida gravada fora do décimo (720,55, vinda de arquivo) aparece como 720,5: digitar o que
    // aparece não deve mudar nada.
    if nova == antiga || nova == antiga.arredondar_decimo() {
        return Ok(Vec::new());
    }
    let edicao = match indice {
        1 => EdicaoDoMovel::AlturaTotal {
            trecho: atual.trecho,
            altura: nova,
        },
        _ => {
            let mut medidas = [None, None, None];
            medidas[indice] = Some(nova);
            let [largura, altura, profundidade] = medidas;
            EdicaoDoMovel::Dimensoes {
                trecho: atual.trecho,
                largura,
                altura,
                profundidade,
            }
        }
    };
    match sessao.editar_movel(movel, edicao) {
        Ok(r) => Ok(r.pendencias().iter().map(ToString::to_string).collect()),
        Err(erro) => {
            let mut frase = erro.to_string();
            // A largura que passa da chapa (e não do mínimo) de um móvel que se divide em módulos
            // ganha a saída: o painel não divide, então a frase diz como fazer.
            if indice == 0
                && matches!(erro, editor::movel::ErroEdicao::ForaDosLimites(_))
                && nova >= editor::limites::MEDIDA_MINIMA
                && divide_em_modulos(sessao, movel, nova)
            {
                frase.push_str(" Para passar da chapa, insira o móvel em módulos.");
            }
            Err(frase)
        }
    }
}

/// Se a largura `nova` do móvel se divide em módulos de verdade: o móvel é de um trecho só, sem canto,
/// sem gaveteiro em nenhum vão, sem frente basculante e sem porta de correr, e a faixa de módulos da
/// chapa dele (a da caixa e, se o padrão tem fundo, a do fundo, como `oferta_de_insercao`) cobre
/// `nova`. Sem a faixa, a janela de inserir responderia "Insira o móvel em partes.".
fn divide_em_modulos(sessao: &Sessao, movel: Id<Movel>, nova: Medida) -> bool {
    let Some(p) = sessao.parametros_do_movel(movel) else {
        return false;
    };
    let projeto = sessao.projeto();
    let Some(caixa) = p.material_caixa.as_ref().and_then(|m| projeto.obter(m.id)) else {
        return false;
    };
    let fundo = if p.fundo == Fundo::SemFundo {
        None
    } else {
        match p.material_fundo.as_ref().and_then(|m| projeto.obter(m.id)) {
            Some(f) => Some(f),
            None => return false,
        }
    };
    let faixa =
        editor::limites::LimitesDaCaixa::novo(caixa, fundo).and_then(|l| l.faixa_de_modulos(nova));
    p.trechos == 1
        && p.cantos.is_empty()
        && p.vaos.iter().all(|v| v.frentes_do_gaveteiro.is_none())
        && p.frentes
            .iter()
            .all(|f| !matches!(f.tipo, TipoFrente::Basculante | TipoFrente::Correr))
        && faixa.is_some()
}

/// A medida digitada ("720", "72cm", "0,72m") como medida positiva em décimos de mm, ou a frase
/// que diz o que há de errado com o texto.
pub fn medida_positiva(texto: &str) -> Result<Medida, String> {
    let mm = ler_medida(texto).map_err(|e| e.to_string())?;
    let medida = Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or("Medida fora do que o programa aceita.")?;
    if medida > Medida::ZERO {
        Ok(medida)
    } else {
        Err("Informe uma medida positiva.".into())
    }
}

/// A régua do canto digitada em mm. Zero vale (é "sem régua"); a faixa de 0 a 300 é a da sessão,
/// que recusa com a frase dela.
fn medida_de_regua(texto: &str) -> Result<Medida, String> {
    // O `ler_medida` só aceita o positivo; o zero (sem régua) é lido antes dele.
    if e_zero_digitado(texto) {
        return Ok(Medida::ZERO);
    }
    let mm = ler_medida(texto).map_err(|e| e.to_string())?;
    Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or_else(|| "Régua: medida fora do que o programa aceita.".to_owned())
}

/// Se o texto digitado é zero (com ou sem unidade): o `ler_medida` só lê o positivo.
fn e_zero_digitado(texto: &str) -> bool {
    let sem_unidade = texto
        .trim()
        .to_lowercase()
        .trim_end_matches("mm")
        .trim_end_matches("cm")
        .trim_end_matches('m')
        .trim()
        .replace(',', ".");
    sem_unidade.parse::<f64>() == Ok(0.0) || editor::ler_posicao(texto) == Ok(0.0)
}

/// O avanço do tamponamento digitado, em mm. Zero vale (a chapa rente à frente da caixa); negativo
/// fica com a frase da sessão, como o acima de 100 mm.
fn medida_de_avanco(texto: &str) -> Result<Medida, String> {
    if e_zero_digitado(texto) {
        return Ok(Medida::ZERO);
    }
    match ler_medida(texto) {
        Err(ErroMedida::NaoPositiva) => Err(FRASE_AVANCO_FORA_DA_FAIXA.into()),
        _ => medida_positiva(texto),
    }
}

pub(crate) fn executar_campo(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    movel: Id<Movel>,
    acao: &Acao,
    texto: &str,
) -> Result<Vec<String>, String> {
    let medida = medida_positiva;
    let edicao = match acao {
        Acao::QuantidadeGavetas { no } => {
            let gavetas = texto
                .trim()
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=12).contains(n))
                .ok_or("Informe um número inteiro de 1 a 12.")?;
            return executar(
                sessao,
                catalogo,
                movel,
                &Acao::Gaveteiro { no: *no, gavetas },
            );
        }
        Acao::PrateleiraFixa { no } => EdicaoDoMovel::PrateleiraFixa {
            no: *no,
            altura: medida(texto)?,
        },
        Acao::DistanciaDoCabideiro { no } => {
            let distancia = if texto.trim().is_empty() {
                None
            } else {
                Some(medida(texto)?)
            };
            return sessao
                .aplicar_campo_do_cabideiro(*no, CampoDoCabideiro::DistanciaDoTopo(distancia))
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::Cabideiro { .. } => return Err("Escolha o cabideiro pelo botão.".into()),
        Acao::TamponamentoDoAvanco => {
            let trecho = sessao.parametros_do_movel(movel).map_or(0, |p| p.trecho);
            let avanco = if texto.trim().is_empty() {
                None
            } else {
                Some(medida_de_avanco(texto)?)
            };
            let material =
                tamponamento_do_primeiro_marcado(sessao, movel, trecho).and_then(|t| t.material);
            return sessao
                .aplicar_tamponamento_do_trecho(movel, trecho, material, avanco)
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::ArremateDaFolga { lado } => {
            let trecho = sessao.parametros_do_movel(movel).map_or(0, |p| p.trecho);
            let folga = medida(texto)?;
            return sessao
                .mudar_folga_do_arremate(movel, trecho, *lado, folga.mm())
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::ArremateDaSobra | Acao::ArremateDoRetorno => {
            let trecho = sessao.parametros_do_movel(movel).map_or(0, |p| p.trecho);
            let digitado = medida_de_arremate_opcional(texto)?;
            let atual = arremate_do_primeiro_marcado(sessao, movel, trecho);
            let (sobra, retorno) = if matches!(acao, Acao::ArremateDaSobra) {
                (digitado, atual.and_then(|a| a.retorno))
            } else {
                (atual.and_then(|a| a.sobra), digitado)
            };
            let material = atual.and_then(|a| a.material);
            return sessao
                .aplicar_arremate_do_trecho(movel, trecho, material, sobra, retorno)
                .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
                .map_err(|e| e.to_string());
        }
        Acao::ReguaDoCanto { indice } => {
            let regua = medida_de_regua(texto)?;
            let atual = sessao
                .parametros_do_movel(movel)
                .ok_or("o móvel não tem caixa para editar")?;
            let mut cantos = canto_de_cada(&atual);
            cantos
                .get_mut(*indice)
                .ok_or("Esse canto não existe mais; tente de novo.")?
                .regua = regua;
            EdicaoDoMovel::Cantos(cantos)
        }
        Acao::AlturaFrenteGaveta { vao, item, indice } => {
            let minusculo = texto.trim().to_lowercase();
            let altura = if let Some(peso) = minusculo.strip_suffix('x') {
                let peso = peso
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or("Informe uma proporção positiva, ex. 2x.")?;
                Tamanho::Proporcao(peso)
            } else {
                Tamanho::Fixo(medida(texto)?)
            };
            EdicaoDoMovel::AlturaFrenteGaveta {
                vao: *vao,
                item: *item,
                indice: *indice,
                altura,
            }
        }
        _ => return Err("Campo desconhecido.".into()),
    };
    sessao
        .editar_movel(movel, edicao)
        .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
        .map_err(|e| e.to_string())
}

/// Recalcula o móvel com o motor de agora.
pub fn recalcular(sessao: &mut Sessao, movel: Id<Movel>) -> Result<Vec<String>, String> {
    sessao
        .editar_movel(movel, EdicaoDoMovel::Recalcular)
        .map(|r| r.pendencias().iter().map(ToString::to_string).collect())
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{BotaoMovelUi, Estado, Janela, LinhaMovelUi, MovelUi, SecaoMovelUi};
use editor::Item;

/// O título da caixa de pendências do motor (a inserção, a edição e a recusa).
const TITULO_DAS_PENDENCIAS: &str = "O motor não conseguiu gerar tudo:";

/// O título quando a caixa traz, depois de completar com o catálogo, os avisos e as pendências.
const TITULO_DEPOIS_DE_COMPLETAR: &str = "Confira depois de completar:";

/// O título quando a caixa traz um aviso da posição (o encaixe no canto ou o encosto ao lado),
/// que é da posição e não do motor.
const TITULO_DA_POSICAO: &str = "Confira a posição:";

/// O que a bandeja guarda do painel entre um quadro e outro.
pub struct EstadoDoPainel {
    painel: Option<Painel>,
    /// Para que cena, móvel e geração o painel foi montado.
    chave: Option<(u64, Id<Movel>, u64)>,
    /// Sobe a cada clique, mudança de catálogo ou recusa: força montar o painel de novo.
    geracao: u64,
    erro: String,
    pendencias: Vec<String>,
    /// O título da caixa de pendências (nunca vazio: começa no de hoje).
    titulo_das_pendencias: &'static str,
    /// O móvel que o painel mostrou por último.
    ultimo_movel: Option<Id<Movel>>,
    /// A versão do projeto em que o aviso de "Completar com o catálogo" ou de posição foi mostrado
    /// (`None` quando não há aviso). Se o projeto muda, o aviso some: a pessoa já resolveu ou
    /// desfez. Não é a versão da cena: trocar o modo de vista a sobe e não é mudança no projeto.
    versao_do_aviso: Option<u64>,
}

impl Default for EstadoDoPainel {
    fn default() -> Self {
        EstadoDoPainel {
            painel: None,
            chave: None,
            geracao: 0,
            erro: String::new(),
            pendencias: Vec::new(),
            titulo_das_pendencias: TITULO_DAS_PENDENCIAS,
            ultimo_movel: None,
            versao_do_aviso: None,
        }
    }
}

impl EstadoDoPainel {
    /// Pede para montar o painel de novo (o catálogo mudou, por exemplo).
    pub fn refazer(&mut self) {
        self.geracao += 1;
    }

    /// A geração atual, para o teste de `arquivo_ui` conferir que `refazer` sobe.
    #[cfg(test)]
    pub(crate) fn geracao(&self) -> u64 {
        self.geracao
    }

    /// Avisa qual móvel está selecionado agora. Ao trocar de móvel, o erro e as pendências do
    /// anterior somem e a geração sobe: os campos de medida da janela voltam ao valor real
    /// (o que ficou digitado no móvel anterior nunca vai para o novo, mesmo com medidas iguais).
    fn selecionar(&mut self, movel: Option<Id<Movel>>) {
        if self.ultimo_movel != movel {
            self.ultimo_movel = movel;
            self.geracao += 1;
            self.erro.clear();
            self.pendencias.clear();
            self.titulo_das_pendencias = TITULO_DAS_PENDENCIAS;
            self.versao_do_aviso = None;
        }
    }

    /// Mostra no painel do `movel` as pendências que o motor deixou ao gerá-lo (a inserção).
    pub fn mostrar_pendencias(&mut self, movel: Id<Movel>, pendencias: Vec<String>) {
        self.selecionar(Some(movel));
        self.registrar(Ok(pendencias));
    }

    /// Mostra no painel do `movel` o que o "Completar com o catálogo" deixou: os avisos (peça que
    /// ainda tem material a definir) e as pendências do motor, numa lista só. Sem avisos, é o mesmo
    /// que `mostrar_pendencias`; com avisos, o título diz para conferir e `versao` (a do projeto
    /// depois de completar) diz até quando o aviso vale.
    pub fn mostrar_depois_de_completar(
        &mut self,
        movel: Id<Movel>,
        avisos: Vec<String>,
        pendencias: Vec<String>,
        versao: u64,
    ) {
        if avisos.is_empty() {
            self.mostrar_pendencias(movel, pendencias);
            return;
        }
        self.selecionar(Some(movel));
        let mut lista = avisos;
        lista.extend(pendencias);
        self.registrar(Ok(lista));
        self.titulo_das_pendencias = TITULO_DEPOIS_DE_COMPLETAR;
        self.versao_do_aviso = Some(versao);
    }

    /// Se o aviso de "Completar com o catálogo" ou o de posição foi mostrado em outra versão do
    /// projeto (o projeto mudou: a pessoa resolveu pelo painel da peça, ou desfez), a caixa esvazia
    /// e volta ao título de hoje. Sem aviso guardado, não muda nada.
    fn esquecer_aviso_velho(&mut self, versao: u64) {
        let Some(mostrada) = self.versao_do_aviso else {
            return;
        };
        if mostrada == versao {
            return;
        }
        self.pendencias.clear();
        self.titulo_das_pendencias = TITULO_DAS_PENDENCIAS;
        self.versao_do_aviso = None;
        self.geracao += 1;
    }

    fn registrar(&mut self, resultado: Result<Vec<String>, String>) {
        self.geracao += 1;
        self.titulo_das_pendencias = TITULO_DAS_PENDENCIAS;
        self.versao_do_aviso = None;
        match resultado {
            Ok(p) => {
                self.erro.clear();
                self.pendencias = p;
            }
            Err(e) => {
                self.erro = e;
                self.pendencias.clear();
            }
        }
    }

    /// Como `registrar`, para as ações de posição: se sobrou algum aviso, a caixa diz "Confira a
    /// posição:" e o aviso vale só para a `versao` do projeto (a de depois da ação).
    fn registrar_posicao(&mut self, resultado: Result<Vec<String>, String>, versao: u64) {
        self.registrar(resultado);
        if !self.pendencias.is_empty() {
            self.titulo_das_pendencias = TITULO_DA_POSICAO;
            self.versao_do_aviso = Some(versao);
        }
    }
}

impl EstadoDoPainel {
    /// Guarda o resultado de um clique: se a ação é de posição, o aviso vai sob "Confira a posição:"
    /// (`registrar_posicao`, com a `versao` do projeto de depois da ação); as outras, como sempre.
    fn registrar_da_acao(
        &mut self,
        acao: &Acao,
        resultado: Result<Vec<String>, String>,
        versao: u64,
    ) {
        if e_de_posicao(acao) {
            self.registrar_posicao(resultado, versao);
        } else {
            self.registrar(resultado);
        }
    }
}

/// Se a ação mexe na posição do móvel (o encaixe no canto e o encosto ao lado): o aviso dela vai
/// sob "Confira a posição:", não sob o título do motor.
fn e_de_posicao(acao: &Acao) -> bool {
    matches!(
        acao,
        Acao::EncaixarNoCanto { .. } | Acao::EncostarAoLado { .. }
    )
}

/// O móvel (com receita) a que a seleção se refere: um móvel só, ou chapas de um móvel só.
fn movel_selecionado(sessao: &Sessao) -> Option<Id<Movel>> {
    let projeto = sessao.projeto();
    let mut dono = None;
    for item in sessao.selecao().itens() {
        let este = match item {
            Item::Movel(m) => m,
            Item::Chapa(c) => projeto.obter(c)?.movel,
            Item::Decoracao(_)
            | Item::ModeloLivre(_)
            | Item::Luminaria(_)
            | Item::Pilar(_)
            | Item::Viga(_)
            | Item::Laje(_)
            | Item::Parede(_)
            | Item::Abertura(_)
            | Item::Escada(_)
            | Item::Ponto(_)
            | Item::Eletroduto(_)
            | Item::Cobertura(_) => return None,
        };
        match dono {
            None => dono = Some(este),
            Some(d) if d == este => {}
            Some(_) => return None,
        }
    }
    dono
}

/// A linha do painel do móvel sobre os ajustes manuais cujo alvo o motor não gera mais ("" sem
/// nenhum).
fn texto_dos_orfaos(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => "1 ajuste órfão".to_owned(),
        n => format!("{n} ajustes órfãos"),
    }
}

/// Copia o painel do móvel selecionado para a janela (só refaz o que mudou).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let movel = movel_selecionado(&e.projeto.sessao);
    e.painel_movel.selecionar(movel);
    let ui = app.global::<MovelUi>();
    let Some(movel) = movel else {
        e.painel_movel.painel = None;
        e.painel_movel.chave = None;
        ui.set_ativo(false);
        ui.set_avisos_ferragens_texto(SharedString::default());
        ui.set_avisos_ferragens(ModelRc::default());
        return;
    };
    e.painel_movel
        .esquecer_aviso_velho(e.projeto.sessao.versao_do_projeto());
    let chave = (
        e.projeto.sessao.versao_da_cena(),
        movel,
        e.painel_movel.geracao,
    );
    if e.painel_movel.chave == Some(chave) {
        return;
    }
    e.painel_movel.chave = Some(chave);
    let Some(painel) = montar(&e.projeto.sessao, e.catalogo.catalogo(), movel) else {
        // Móvel que não existe mais: nada a mostrar.
        e.painel_movel.painel = None;
        ui.set_ativo(false);
        ui.set_avisos_ferragens_texto(SharedString::default());
        ui.set_avisos_ferragens(ModelRc::default());
        return;
    };
    ui.set_ativo(true);
    ui.set_versao(e.painel_movel.geracao as i32);
    // Móvel livre: sem medidas (lista vazia esconde o grupo das medidas no painel).
    ui.set_dimensoes(ModelRc::new(VecModel::from(if painel.sem_medidas {
        Vec::new()
    } else {
        painel
            .dimensoes
            .iter()
            .map(|d| SharedString::from(d.as_str()))
            .collect::<Vec<_>>()
    })));
    let secoes: Vec<SecaoMovelUi> = painel
        .secoes
        .iter()
        .map(|s| SecaoMovelUi {
            titulo: s.titulo.as_str().into(),
            linhas: ModelRc::new(VecModel::from(
                s.linhas
                    .iter()
                    .map(|l| LinhaMovelUi {
                        titulo: l.titulo.as_str().into(),
                        detalhe: l.detalhe.as_str().into(),
                        nivel: l.nivel,
                        por_linha: l.por_linha,
                        campo_acao: l.campo.as_ref().map_or(-1, |(acao, _)| *acao as i32),
                        campo_valor: l
                            .campo
                            .as_ref()
                            .map_or("", |(_, valor)| valor.as_str())
                            .into(),
                        botoes: ModelRc::new(VecModel::from(
                            l.botoes
                                .iter()
                                .map(|b| BotaoMovelUi {
                                    texto: b.texto.as_str().into(),
                                    ativo: b.ativo,
                                    habilitado: b.habilitado,
                                    acao: b.acao as i32,
                                })
                                .collect::<Vec<_>>(),
                        )),
                    })
                    .collect::<Vec<_>>(),
            )),
        })
        .collect();
    ui.set_secoes(ModelRc::new(VecModel::from(secoes)));
    ui.set_cabecalho(painel.cabecalho.as_str().into());
    ui.set_motor_defasado(painel.motor_defasado);
    ui.set_falta_texto(painel.falta.as_str().into());
    let orfaos = e.projeto.sessao.ajustes_orfaos_do_movel(movel);
    ui.set_orfaos_texto(texto_dos_orfaos(orfaos.len()).into());
    ui.set_orfaos(ModelRc::new(VecModel::from(
        orfaos
            .iter()
            .map(|o| SharedString::from(o.frase.as_str()))
            .collect::<Vec<_>>(),
    )));
    ui.set_erro(e.painel_movel.erro.as_str().into());
    ui.set_pendencias(ModelRc::new(VecModel::from(
        e.painel_movel
            .pendencias
            .iter()
            .map(|p| SharedString::from(p.as_str()))
            .collect::<Vec<_>>(),
    )));
    ui.set_pendencias_titulo(e.painel_movel.titulo_das_pendencias.into());
    ui.set_avisos_ferragens_texto(painel.avisos_ferragens_texto.as_str().into());
    ui.set_avisos_ferragens(ModelRc::new(VecModel::from(
        painel
            .avisos_ferragens
            .iter()
            .map(|a| SharedString::from(a.as_str()))
            .collect::<Vec<_>>(),
    )));
    e.painel_movel.painel = Some(painel);
}

/// O clique de um botão do painel: as duas ações que abrem painel da janela não mudam o projeto
/// (quem as trata é a própria janela); as outras rodam no projeto.
fn executar_do_clique(
    e: &mut Estado,
    movel: Id<Movel>,
    acao: &Acao,
) -> Result<Vec<String>, String> {
    if let Acao::AbrirGaveteiro { item } = acao {
        let da_selecao = e.projeto.sessao.gaveteiro_da_selecao();
        e.gaveteiro
            .abrir(editor::GaveteiroRef { movel, item: *item }, da_selecao);
        return Ok(Vec::new());
    }
    if let Acao::AbrirCorrer { no } = acao {
        let aberto = e
            .projeto
            .sessao
            .correr_da_frente(movel, *no)
            .is_some_and(|c| e.projeto.sessao.selecionar_folhas_da_correr(c));
        return if aberto {
            Ok(Vec::new())
        } else {
            Err("Essa frente não gerou folhas para abrir o painel.".to_owned())
        };
    }
    executar(&mut e.projeto.sessao, e.catalogo.catalogo(), movel, acao)
}

/// Liga os callbacks do painel.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<MovelUi>();

    /// Roda `f` sobre o móvel mostrado e guarda o resultado para a próxima montagem.
    fn rodar(ctx: &Ctx, f: impl FnOnce(&mut Estado, Id<Movel>) -> Result<Vec<String>, String>) {
        ctx.com_estado_e_janela(|app, e| {
            let Some(movel) = e.painel_movel.painel.as_ref().map(|p| p.movel) else {
                return;
            };
            let resultado = f(e, movel);
            e.painel_movel.registrar(resultado);
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_acao(move |i| {
            ctx.com_estado_e_janela(|app, e| {
                let Some(movel) = e.painel_movel.painel.as_ref().map(|p| p.movel) else {
                    return;
                };
                let acao = e
                    .painel_movel
                    .painel
                    .as_ref()
                    .and_then(|p| p.acoes.get(usize::try_from(i).ok()?))
                    .cloned();
                match acao {
                    Some(acao) => {
                        let resultado = executar_do_clique(e, movel, &acao);
                        let versao = e.projeto.sessao.versao_do_projeto();
                        e.painel_movel.registrar_da_acao(&acao, resultado, versao);
                    }
                    None => e
                        .painel_movel
                        .registrar(Err("Esse botão não vale mais; tente de novo.".to_owned())),
                }
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_valor_campo(move |i, texto| {
            rodar(&ctx, |e, movel| {
                let acao = e
                    .painel_movel
                    .painel
                    .as_ref()
                    .and_then(|p| p.acoes.get(usize::try_from(i).ok()?))
                    .cloned()
                    .ok_or("Esse campo não vale mais; tente de novo.")?;
                executar_campo(
                    &mut e.projeto.sessao,
                    e.catalogo.catalogo(),
                    movel,
                    &acao,
                    texto.as_str(),
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_dimensao(move |i, texto| {
            rodar(&ctx, |e, movel| {
                let indice = usize::try_from(i)
                    .ok()
                    .filter(|i| *i < 3)
                    .ok_or("campo desconhecido")?;
                mudar_dimensao(&mut e.projeto.sessao, movel, indice, texto.as_str())
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_apagar_orfaos(move || {
            rodar(&ctx, |e, movel| {
                crate::peca_ui::apagar_orfaos(&mut e.projeto.sessao, movel)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_recalcular(move || {
            rodar(&ctx, |e, movel| recalcular(&mut e.projeto.sessao, movel));
        });
    }
    {
        let ctx = ctx.clone();
        // "Completar com o catálogo": abre a janela para o móvel que o painel mostra.
        ui.on_completar(move || {
            ctx.com_estado_e_janela(|app, e| {
                let Some(movel) = e.painel_movel.painel.as_ref().map(|p| p.movel) else {
                    return;
                };
                if e.completar
                    .abrir(&e.projeto.sessao, e.catalogo.catalogo(), movel)
                {
                    crate::completar_ui::espelhar(app, &e.completar);
                }
                crate::redesenhar(app, e);
            });
        });
    }
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use editor::{PedidoDeInsercao, PontoDePartida};
    use modelo::TipoMaterial;

    #[test]
    fn conta_que_da_zero_nos_arremates_regua_e_avanco() {
        assert_eq!(medida_de_arremate_opcional(""), Ok(None));
        assert_eq!(
            medida_de_arremate_opcional("18 - 18"),
            Ok(Some(Medida::ZERO))
        );
        assert_eq!(medida_de_regua("18 - 18"), Ok(Medida::ZERO));
        assert_eq!(medida_de_avanco("18 - 18"), Ok(Medida::ZERO));
    }

    fn chapa(codigo: &str, nome: &str, espessura_mm: i32) -> Material {
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(espessura_mm * 10),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            cor: Some([200, 200, 200]),
            textura: None,
            aparencia: None,
        }
    }

    fn fita(codigo: &str) -> Material {
        Material {
            nome: "Fita branca".into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: Medida::de_decimos(220),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    pub(crate) fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: codigo.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        }
    }

    pub(crate) fn catalogo() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("MDF-B18", "MDF Branco 18", 18),
                chapa("MDF-B06", "MDF Branco 6", 6),
                chapa("MDF-M18", "MDF Madeirado 18", 18),
                fita("FITA-B"),
            ],
            itens: vec![
                item("MINIFIX", RegraFuracao::minifix()),
                item("CAVILHA", RegraFuracao::cavilha()),
                item("SUPORTE", RegraFuracao::suporte_prateleira()),
                item("DOB-35", RegraFuracao::dobradica_caneco()),
                item("PUX-128", RegraFuracao::puxador()),
                item("COR-45", RegraFuracao::corredica_telescopica()),
                item("PIS-80", RegraFuracao::pistao()),
                item("TRILHO", RegraFuracao::trilho()),
                item("ROLDANA", RegraFuracao::sem_usinagem()),
                item("LIG-45", RegraFuracao::dobradica_de_ligacao()),
                item("CARROSSEL", RegraFuracao::carrossel()),
                item("CANTO-MAGICO", RegraFuracao::canto_magico()),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    /// O pedido do ponto com a dobradiça de ligação e a ferragem de canto do catálogo de teste (a
    /// do tipo que o ponto leva). Nos pontos sem elas, é o de `pedido`.
    pub(crate) fn pedido_do_ponto(partida: PontoDePartida) -> PedidoDeInsercao {
        let ferragem_de_canto = match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".to_owned()),
            Some(_) => Some("CARROSSEL".to_owned()),
            None => None,
        };
        PedidoDeInsercao {
            partida,
            ligacao: Some("LIG-45".into()),
            ferragem_de_canto,
            ..pedido()
        }
    }

    pub(crate) fn pedido() -> PedidoDeInsercao {
        PedidoDeInsercao {
            partida: PontoDePartida::Balcao,
            nome: None,
            ambiente: None,
            material_caixa: "MDF-B18".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-M18".into(),
            fita_caixa: Some("FITA-B".into()),
            fita_frente: Some("FITA-B".into()),
            minifix: Some("MINIFIX".into()),
            cavilha: Some("CAVILHA".into()),
            parafuso: None,
            suporte_prateleira: Some("SUPORTE".into()),
            dobradica: Some("DOB-35".into()),
            puxador: Some("PUX-128".into()),
            pistao: Some("PIS-80".into()),
            corredica: Some("COR-45".into()),
            trilho: Some("TRILHO".into()),
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: Some("ROLDANA".into()),
            larguras: [None; 3],
        }
    }

    fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s.inserir_movel_de_partida(&pedido(), &c).unwrap();
        (s, m, c)
    }

    /// Acha o botão pelo texto (e pelo título da linha, se mais de um tem o mesmo texto).
    fn botao<'a>(p: &'a Painel, secao: &str, titulo: &str, texto: &str) -> &'a BotaoTela {
        let s = p
            .secoes
            .iter()
            .find(|s| s.titulo.starts_with(secao))
            .unwrap_or_else(|| panic!("sem seção {secao}"));
        // Só a primeira linha de um grupo leva o título; as seguintes vêm sem título.
        let mut dentro = titulo.is_empty();
        for l in &s.linhas {
            if !l.titulo.is_empty() {
                dentro = l.titulo.starts_with(titulo);
            }
            if dentro && let Some(b) = l.botoes.iter().find(|b| b.texto == texto) {
                return b;
            }
        }
        panic!("sem botão {texto:?} em {secao}/{titulo}")
    }

    fn clicar(s: &mut Sessao, c: &CatalogoDaEmpresa, m: Id<Movel>, p: &Painel, b: &BotaoTela) {
        let pendencias = executar(s, c, m, &p.acoes[b.acao]).unwrap();
        // Nenhum botão do painel deixa o motor sem gerar o que foi pedido.
        assert!(pendencias.is_empty(), "{pendencias:?}");
    }

    #[test]
    fn o_painel_mostra_as_medidas_a_juncao_ativa_e_as_secoes() {
        let (s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        // A altura é a total, com os pés de 100 mm do balcão (F7): a caixa tem 720.
        assert_eq!(p.dimensoes, ["800", "820", "560"]);
        // Medida com decimal vai com vírgula (o campo lê assim).
        assert_eq!(medida_em_mm(Medida::de_decimos(7205)), "720,5");
        assert!(!p.motor_defasado);
        let titulos: Vec<&str> = p.secoes.iter().map(|s| s.titulo.as_str()).collect();
        assert_eq!(
            titulos,
            [
                // O AMBIENTE vem logo abaixo das medidas (I1).
                "AMBIENTE",
                // A POSIÇÃO vem sempre (F2b-2 §3); sem paredes, diz que o ambiente não tem cantos.
                "POSIÇÃO",
                "JUNÇÃO DA CAIXA",
                "FUNDO",
                "BASE",
                "TAMPO",
                "LATERAL À VISTA",
                "TAMPONAMENTO",
                // O arremate vem logo depois do tamponamento, como ele (motor 13).
                "ARREMATE",
                "MATERIAIS",
                "VÃOS",
                "FRENTES"
            ]
        );
        assert!(botao(&p, "JUNÇÃO", "", "Minifix + cavilha").ativo);
        assert!(!botao(&p, "JUNÇÃO", "", "Parafuso").ativo);
        assert!(botao(&p, "FUNDO", "", "Encaixado em rasgo").ativo);
        // A caixa usa a chapa branca de 18: o botão dela está aceso.
        assert!(botao(&p, "MATERIAIS", "Caixa", "MDF-B18").ativo);
        assert!(!botao(&p, "MATERIAIS", "Caixa", "MDF-M18").ativo);
        // Nenhuma linha passa de três botões (a bandeja é estreita).
        assert!(
            p.secoes
                .iter()
                .flat_map(|s| &s.linhas)
                .all(|l| l.botoes.len() <= BOTOES_POR_LINHA)
        );
        // Todo botão aponta para uma ação que existe.
        assert!(
            p.secoes
                .iter()
                .flat_map(|s| &s.linhas)
                .flat_map(|l| &l.botoes)
                .all(|b| b.acao < p.acoes.len())
        );
    }

    #[test]
    fn cada_botao_e_uma_edicao_com_um_passo_so_de_desfazer() {
        let (mut s, m, c) = com_balcao();
        let antes = s.projeto().clone();
        let passos = s.historico().passos_desfazer();

        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "JUNÇÃO", "", "Cavilha"));
        assert_eq!(
            s.parametros_do_movel(m).unwrap().juncao,
            JuncaoCaixa::Cavilha
        );
        assert_eq!(s.historico().passos_desfazer(), passos + 1);

        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "JUNÇÃO", "", "Cavilha").ativo);
        clicar(&mut s, &c, m, &p, botao(&p, "FUNDO", "", "Sobreposto"));
        assert!(matches!(
            s.parametros_do_movel(m).unwrap().fundo,
            Fundo::Sobreposto
        ));
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "FUNDO", "", "Sem fundo"));
        assert!(matches!(
            s.parametros_do_movel(m).unwrap().fundo,
            Fundo::SemFundo
        ));
        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "FUNDO", "", "Sem fundo").ativo);
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FUNDO", "", "Encaixado em rasgo"),
        );
        assert!(matches!(
            s.parametros_do_movel(m).unwrap().fundo,
            Fundo::Rasgo { .. }
        ));
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "BASE", "", "Suspenso"));
        assert!(matches!(
            s.parametros_do_movel(m).unwrap().base,
            Base::Suspenso
        ));
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "TAMPO", "", "Nenhum"));
        assert!(matches!(
            s.parametros_do_movel(m).unwrap().tampo,
            Tampo::Nenhum
        ));
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "LATERAL", "", "Esquerda"));
        assert_eq!(
            s.parametros_do_movel(m).unwrap().lateral_a_vista,
            [true, false]
        );

        s.projeto().validar().unwrap();
        for _ in 0..7 {
            s.desfazer().unwrap();
        }
        assert_eq!(s.projeto(), &antes);
    }

    #[test]
    fn trocar_material_traz_a_copia_do_catalogo_e_regrava_as_chapas() {
        let (mut s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "MATERIAIS", "Frente", "MDF-B18"),
        );
        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "MATERIAIS", "Frente", "MDF-B18").ativo);
        assert!(!botao(&p, "MATERIAIS", "Frente", "MDF-M18").ativo);
        // Tirar a fita da frente.
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "MATERIAIS", "Fita da frente", "Sem fita"),
        );
        assert!(s.parametros_do_movel(m).unwrap().fita_frente.is_none());
        s.projeto().validar().unwrap();
    }

    #[test]
    fn modulos_novos_geram_pecas_e_respeitam_largura_na_insercao() {
        let c = catalogo();
        let largura = Medida::de_decimos(11000);
        for partida in PontoDePartida::TODOS {
            let mut s = Sessao::nova();
            let mut p = pedido_do_ponto(partida);
            p.larguras[0] = Some(largura);
            if partida.diagonal() {
                // Com A de 1100, o B de fábrica do aéreo (250) daria a frente a 18,4°, e a
                // conferência do diagonal (I2) recusa. B de 450 põe os três entre 30° e 60°
                // (balcão 39,8°, aéreo 31,0°, roupeiro 42,0°).
                p.larguras[1] = Some(Medida::de_decimos(4500));
            }
            let (m, resultado) = s.inserir_movel_com_medidas(&p, &c, [None, None]).unwrap();
            if partida.diagonal() {
                // O canto diagonal sai com a dobradiça de ângulo e a união de B com A (o motor
                // as dá em todo diagonal; ver `modelos_diagonais.rs` no editor).
                assert!(
                    resultado.pendencias().iter().all(|p| {
                        let t = p.to_string();
                        t.contains("dobradiça de ângulo")
                            || t.contains("frente do canto diagonal ficou a")
                            || t.contains("não têm ligação com os de")
                    }),
                    "{partida:?}: {:?}",
                    resultado.pendencias()
                );
            } else {
                assert!(resultado.pendencias().is_empty(), "{partida:?}");
            }
            let params = s.parametros_do_movel(m).unwrap();
            assert_eq!(params.largura, largura, "{partida:?}");
            assert!(
                s.projeto()
                    .chapas()
                    .iter()
                    .any(|(_, chapa)| chapa.movel == m)
            );
            let tem_gavetas = params.vaos.iter().any(|v| v.frentes_do_gaveteiro.is_some());
            assert_eq!(tem_gavetas, partida.usa_corredica(), "{partida:?}");
            s.projeto().validar().unwrap();
        }
    }

    #[test]
    fn editar_altura_da_frente_preserva_gaveteiro() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut p = pedido();
        p.partida = PontoDePartida::Gaveteiro;
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        let painel = montar(&s, &c, m).unwrap();
        let (acao, _) = painel
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .find(|l| l.titulo == "Gaveta 1")
            .and_then(|l| l.campo.as_ref())
            .unwrap();
        executar_campo(&mut s, &c, m, &painel.acoes[*acao], "160").unwrap();
        let params = s.parametros_do_movel(m).unwrap();
        let (item, alturas) = params.vaos[0].frentes_do_gaveteiro.as_ref().unwrap();
        assert_eq!(*item, 1);
        assert_eq!(alturas[0], Tamanho::Fixo(Medida::de_decimos(1600)));
        assert_eq!(alturas[2], Tamanho::Proporcao(2));
        s.projeto().validar().unwrap();
    }

    #[test]
    fn a_linha_do_tamponamento_marca_o_lado_e_troca_material_e_avanco() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Aereo), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        // Sem nenhum lado marcado: os quatro botões aparecem, e não há material nem avanço.
        assert!(!botao(&p, "TAMPONAMENTO", "Lados", "Esq.").ativo);
        assert!(
            !p.secoes
                .iter()
                .any(|s| s.titulo == "TAMPONAMENTO"
                    && s.linhas.iter().any(|l| l.titulo == "Material"))
        );
        let b = botao(&p, "TAMPONAMENTO", "Lados", "Esq.").clone();
        clicar(&mut s, &c, m, &p, &b);

        // Marcado, aparece o material (o da frente) e o campo de avanço.
        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "TAMPONAMENTO", "Lados", "Esq.").ativo);
        assert!(botao(&p, "TAMPONAMENTO", "Material", "o da frente").ativo);
        let campo = p
            .secoes
            .iter()
            .flat_map(|s| s.linhas.iter())
            .find(|l| l.titulo == "Avanço (mm)")
            .and_then(|l| l.campo.clone())
            .expect("campo de avanço");
        assert_eq!(campo.1, "");

        // Material do catálogo e avanço: valem para o lado marcado, num passo cada.
        let b = botao(&p, "TAMPONAMENTO", "Material", "MDF-B06").clone();
        clicar(&mut s, &c, m, &p, &b);
        let p = montar(&s, &c, m).unwrap();
        let campo = p
            .secoes
            .iter()
            .flat_map(|s| s.linhas.iter())
            .find(|l| l.titulo == "Avanço (mm)")
            .and_then(|l| l.campo.clone())
            .expect("campo de avanço");
        executar_campo(&mut s, &c, m, &p.acoes[campo.0], "30").unwrap();
        let t = s
            .projeto()
            .obter(m)
            .unwrap()
            .receita
            .as_ref()
            .unwrap()
            .trechos[0]
            .acabamentos
            .do_lado(LadoDoTamponamento::Esquerdo)
            .unwrap();
        assert_eq!(t.avanco_frontal, Some(Medida::de_mm(30.0).unwrap()));
        assert_eq!(
            s.projeto()
                .materiais()
                .obter(t.material.unwrap())
                .unwrap()
                .codigo,
            "MDF-B06"
        );

        // O lado de baixo do aéreo (suspenso) pode; o botão some do desabilitado.
        assert!(botao(&p, "TAMPONAMENTO", "Lados", "Inf.").habilitado);
    }

    #[test]
    fn a_linha_do_tamponamento_diz_o_motivo_de_cada_lado_recusado() {
        let mut s = Sessao::nova();
        let c = catalogo();
        // Balcão (com pés): o inferior não pode, e a linha diz por quê; os outros podem.
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Balcao), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let secao = p
            .secoes
            .iter()
            .find(|s| s.titulo == "TAMPONAMENTO")
            .expect("seção do tamponamento");
        let lados = secao
            .linhas
            .iter()
            .find(|l| l.titulo == "Lados")
            .expect("linha de lados");
        assert_eq!(lados.detalhe, "Inf.: só em aéreo");
        // Aéreo: todos os lados podem, e a linha não diz motivo nenhum.
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Aereo), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let lados = p
            .secoes
            .iter()
            .find(|s| s.titulo == "TAMPONAMENTO")
            .and_then(|s| s.linhas.iter().find(|l| l.titulo == "Lados"))
            .expect("linha de lados");
        assert_eq!(lados.detalhe, "");
        // Balcão em L: o trecho de canto tem o lado de canto e o inferior recusados; a linha diz
        // os dois, um por lado.
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let lados = p
            .secoes
            .iter()
            .find(|s| s.titulo == "TAMPONAMENTO")
            .and_then(|s| s.linhas.iter().find(|l| l.titulo == "Lados"))
            .expect("linha de lados");
        let partes: Vec<&str> = lados.detalhe.split(" · ").collect();
        assert_eq!(partes.len(), 2, "{}", lados.detalhe);
        assert!(partes[0].ends_with(": canto"), "{}", lados.detalhe);
        assert_eq!(partes[1], "Inf.: só em aéreo");
    }

    #[test]
    fn o_avanco_do_tamponamento_aceita_zero_e_recusa_fora_da_faixa_com_a_frase() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Aereo), &c)
            .unwrap();
        s.alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
            .unwrap();
        // O zero vale: a chapa rente à frente da caixa.
        executar_campo(&mut s, &c, m, &Acao::TamponamentoDoAvanco, "0").expect("zero vale");
        let avanco = tamponamento_do_primeiro_marcado(&s, m, 0).and_then(|t| t.avanco_frontal);
        assert_eq!(avanco, Some(Medida::ZERO));
        // Fora de 0 a 100: a frase da sessão, sem UUID nem caminho de campo.
        for texto in ["150", "-5"] {
            let erro = executar_campo(&mut s, &c, m, &Acao::TamponamentoDoAvanco, texto)
                .expect_err("fora da faixa");
            assert_eq!(erro, FRASE_AVANCO_FORA_DA_FAIXA, "{texto}");
        }
    }

    #[test]
    fn a_linha_do_cabideiro_poe_tira_e_escolhe_tubo_e_suporte() {
        let mut c = catalogo();
        c.itens.push(item("TUBO", RegraFuracao::tubo_cabideiro()));
        c.itens
            .push(item("SUP-CAB", RegraFuracao::suporte_cabideiro()));
        let (mut s, m, _) = com_balcao();
        // O balcão de fábrica tem prateleiras no vão de cima da caixa: tira-as para ele ficar vazio.
        let vao = s.parametros_do_movel(m).unwrap().vaos[0].clone();
        let no = vao.no;
        let titulo = format!("Vão {no} (inteiro)");
        if let editor::movel::ConteudoDoVao::Livre(itens) = &vao.conteudo {
            for (n, _) in itens {
                s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: *n })
                    .unwrap();
            }
        }
        s.trazer_item_do_catalogo(&c, "TUBO").unwrap();
        s.trazer_item_do_catalogo(&c, "SUP-CAB").unwrap();
        // O cabideiro age na elevação aberta: a edição do móvel tem de estar aberta.
        assert!(s.entrar_na_edicao_do_movel());
        // Com a porta do balcão cobrindo o vão, o botão existe e põe (o vão está vazio).
        let painel = montar(&s, &c, m).unwrap();
        let b = botao(&painel, "VÃOS", &titulo, "Cabideiro");
        assert!(b.habilitado && !b.ativo);
        // Sem a porta, o vão é livre e o cabideiro continua a pôr-se.
        s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: 2 })
            .unwrap();
        // Sem cabideiro, o botão põe (e está habilitado no vão vazio).
        let painel = montar(&s, &c, m).unwrap();
        let b = botao(&painel, "VÃOS", &titulo, "Cabideiro");
        assert!(b.habilitado && !b.ativo);
        let acao = painel.acoes[b.acao].clone();
        assert_eq!(acao, Acao::Cabideiro { no });
        assert_eq!(executar(&mut s, &c, m, &acao), Ok(Vec::new()));
        // Com ele, a linha mostra os tubos e os suportes do projeto e a distância.
        let painel = montar(&s, &c, m).unwrap();
        let b = botao(&painel, "VÃOS", &titulo, "Cabideiro");
        assert!(b.ativo && b.habilitado);
        let tubo = botao(&painel, "VÃOS", "Tubo", "TUBO");
        assert!(tubo.ativo);
        let sem = botao(&painel, "VÃOS", "Suporte", "Sem suporte");
        assert!(!sem.ativo);
        let acao_sem = painel.acoes[sem.acao].clone();
        assert_eq!(
            acao_sem,
            Acao::Editar(EdicaoDoMovel::CampoDoCabideiro {
                no,
                campo: editor::CampoDoCabideiro::Suporte(None),
            })
        );
        assert_eq!(executar(&mut s, &c, m, &acao_sem), Ok(Vec::new()));
        let campo = acao_do_campo(&s, &c, m, "Distância do topo (mm)").unwrap();
        assert_eq!(executar_campo(&mut s, &c, m, &campo, "100"), Ok(Vec::new()));
        let cab = s
            .parametros_do_movel(m)
            .unwrap()
            .vaos
            .iter()
            .find_map(|v| v.cabideiro.clone())
            .unwrap();
        assert_eq!(
            (cab.suporte, cab.distancia_topo),
            (None, Some(Medida::de_mm(100.0).unwrap()))
        );
        // Tirar: o botão do cabideiro volta a pôr.
        let painel = montar(&s, &c, m).unwrap();
        let b = botao(&painel, "VÃOS", &titulo, "Cabideiro");
        let acao = painel.acoes[b.acao].clone();
        assert_eq!(executar(&mut s, &c, m, &acao), Ok(Vec::new()));
        assert!(
            s.parametros_do_movel(m)
                .unwrap()
                .vaos
                .iter()
                .all(|v| v.cabideiro.is_none())
        );
        s.projeto().validar().unwrap();
    }

    #[test]
    fn a_linha_do_gaveteiro_tem_o_botao_que_abre_o_painel_das_medidas() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut p = pedido();
        p.partida = PontoDePartida::Gaveteiro;
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        let painel = montar(&s, &c, m).unwrap();
        let linha = painel
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .find(|l| l.titulo == "Gaveteiro de 3 gavetas")
            .expect("a linha do gaveteiro");
        let textos: Vec<_> = linha.botoes.iter().map(|b| b.texto.as_str()).collect();
        assert_eq!(textos, ["Medidas…", "Tirar"]);
        let acao = &painel.acoes[linha.botoes[0].acao];
        assert_eq!(*acao, Acao::AbrirGaveteiro { item: 1 });
        // Abrir o painel não mexe no projeto (quem abre é a janela).
        let antes = s.projeto().clone();
        assert_eq!(executar(&mut s, &c, m, acao), Ok(Vec::new()));
        assert_eq!(*s.projeto(), antes);
        // O botão "Tirar" continua na mesma linha e tira o gaveteiro.
        assert!(matches!(
            painel.acoes[linha.botoes[1].acao],
            Acao::Editar(EdicaoDoMovel::RemoverItem { no: 1 })
        ));
    }

    /// A ação do campo de medida da linha de título `titulo` (no painel de agora).
    fn acao_do_campo(
        s: &Sessao,
        c: &CatalogoDaEmpresa,
        m: Id<Movel>,
        titulo: &str,
    ) -> Option<Acao> {
        let p = montar(s, c, m).unwrap();
        let (acao, _) = p
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .find(|l| l.titulo == titulo)
            .and_then(|l| l.campo.as_ref())?;
        Some(p.acoes[*acao].clone())
    }

    #[test]
    fn campo_de_altura_da_gaveta_aceita_proporcao_com_x_maiusculo_ou_minusculo() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut p = pedido();
        p.partida = PontoDePartida::Gaveteiro;
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        let frentes = |s: &Sessao| {
            s.parametros_do_movel(m).unwrap().vaos[0]
                .frentes_do_gaveteiro
                .clone()
                .unwrap()
                .1
        };
        let acao = acao_do_campo(&s, &c, m, "Gaveta 2").unwrap();
        executar_campo(&mut s, &c, m, &acao, "3x").unwrap();
        assert_eq!(frentes(&s)[1], Tamanho::Proporcao(3));
        executar_campo(&mut s, &c, m, &acao, "2X").unwrap();
        assert_eq!(frentes(&s)[1], Tamanho::Proporcao(2));
        executar_campo(&mut s, &c, m, &acao, " 1 x ").unwrap();
        assert_eq!(frentes(&s)[1], Tamanho::Proporcao(1));
        for ruim in ["0x", "x", "-1x", "abc", "", "0"] {
            let antes = s.projeto().clone();
            assert!(
                executar_campo(&mut s, &c, m, &acao, ruim).is_err(),
                "{ruim:?}"
            );
            assert_eq!(*s.projeto(), antes, "{ruim:?}");
        }
        // A altura que não cabe vem como frase, sem mudar nada.
        let antes = s.projeto().clone();
        let erro = executar_campo(&mut s, &c, m, &acao, "5m").unwrap_err();
        assert!(erro.contains("não cabe"), "{erro}");
        assert_eq!(*s.projeto(), antes);
    }

    #[test]
    fn campo_da_gaveta_diz_a_altura_que_a_peca_tem_quando_difere_da_pedida() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut p = pedido();
        p.partida = PontoDePartida::Gaveteiro;
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        let detalhe = |s: &Sessao, titulo: &str| {
            montar(s, &c, m)
                .unwrap()
                .secoes
                .iter()
                .flat_map(|sec| &sec.linhas)
                .find(|l| l.titulo == titulo)
                .map(|l| l.detalhe.clone())
                .unwrap()
        };
        let (g1, g2, g3) = (
            acao_do_campo(&s, &c, m, "Gaveta 1").unwrap(),
            acao_do_campo(&s, &c, m, "Gaveta 2").unwrap(),
            acao_do_campo(&s, &c, m, "Gaveta 3").unwrap(),
        );
        executar_campo(&mut s, &c, m, &g1, "150").unwrap();
        executar_campo(&mut s, &c, m, &g2, "150").unwrap();
        // As três fixas, a última com o espaço que sobra: o campo e a peça concordam.
        let sobra = s.parametros_do_movel(m).unwrap().vaos[0].alturas_geradas[2].unwrap();
        executar_campo(&mut s, &c, m, &g3, &medida_em_mm(sobra)).unwrap();
        for g in ["Gaveta 1", "Gaveta 2", "Gaveta 3"] {
            assert_eq!(detalhe(&s, g), "mm ou proporção (ex. 2x)", "{g}");
        }
        // A altura do móvel muda: a gaveta 3 continua pedida em `sobra`, e o painel diz a
        // altura da peça, que é outra.
        mudar_dimensao(&mut s, m, 1, "800").unwrap();
        let gerada = s.parametros_do_movel(m).unwrap().vaos[0].alturas_geradas[2].unwrap();
        assert_ne!(gerada, sobra);
        assert_eq!(
            detalhe(&s, "Gaveta 3"),
            format!(
                "a peça saiu com {} mm; mm ou proporção (ex. 2x)",
                medida_em_mm(gerada)
            )
        );
        assert_eq!(detalhe(&s, "Gaveta 1"), "mm ou proporção (ex. 2x)");
        // Proporcional nunca diverge.
        executar_campo(&mut s, &c, m, &g3, "1x").unwrap();
        assert_eq!(detalhe(&s, "Gaveta 3"), "mm ou proporção (ex. 2x)");
    }

    #[test]
    fn campo_numero_de_gavetas_valida_o_numero_e_o_que_cabe_no_vao() {
        let (mut s, m, c) = com_balcao();
        s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: 2 })
            .unwrap();
        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
            .unwrap();
        let acao = acao_do_campo(&s, &c, m, "Número de gavetas").unwrap();
        for ruim in ["0", "13", "-1", "abc", "", "2,5"] {
            let antes = s.projeto().clone();
            let erro = executar_campo(&mut s, &c, m, &acao, ruim).unwrap_err();
            assert!(erro.contains("1 a 12"), "{ruim:?}: {erro}");
            assert_eq!(*s.projeto(), antes);
        }
        // 12 gavetas num balcão de 720 não cabem: a frase diz até quantas cabem. O projeto
        // não tem corrediça: a que a ação traz do catálogo não pode ficar depois da recusa.
        let tem_corredica = |s: &Sessao| {
            s.projeto()
                .itens_ferragem()
                .iter()
                .any(|(_, i)| i.codigo == "COR-45")
        };
        assert!(!tem_corredica(&s));
        s.tomar_registros();
        let (alterado, passos) = (s.alterado(), s.historico().passos_desfazer());
        let antes = s.projeto().clone();
        let erro = executar_campo(&mut s, &c, m, &acao, "12").unwrap_err();
        assert!(erro.contains("no máximo"), "{erro}");
        assert_eq!(
            *s.projeto(),
            antes,
            "a recusa não deixa a corrediça copiada"
        );
        assert!(!tem_corredica(&s));
        assert!(!s.tem_registros_pendentes(), "nada a gravar no arquivo");
        assert_eq!(s.alterado(), alterado);
        assert_eq!(s.historico().passos_desfazer(), passos);
        // 4 cabem, sem pendência.
        let pendencias = executar_campo(&mut s, &c, m, &acao, " 4 ").unwrap();
        assert!(pendencias.is_empty(), "{pendencias:?}");
        assert!(tem_corredica(&s), "com a edição aceita, a corrediça fica");
        let vaos = s.parametros_do_movel(m).unwrap().vaos;
        assert_eq!(vaos[0].frentes_do_gaveteiro.as_ref().unwrap().1.len(), 4);
        // O painel nomeia as gavetas como gavetas.
        let p = montar(&s, &c, m).unwrap();
        let titulos: Vec<_> = p
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .filter(|l| l.campo.is_some())
            .map(|l| l.titulo.as_str())
            .collect();
        assert!(titulos.contains(&"Gaveta 1") && titulos.contains(&"Gaveta 4"));
        assert!(!titulos.iter().any(|t| t.starts_with("Frente")));
    }

    #[test]
    fn campo_prateleira_fixa_aplica_e_recusa_com_a_frase_do_editor() {
        let (mut s, m, c) = com_balcao();
        // O balcão de fábrica tem 1 prateleira regulável: a fixa é recusada, com a frase.
        let acao = acao_do_campo(&s, &c, m, "Prateleira fixa").unwrap();
        // O rótulo diz o que o número mede (F6): o vão livre embaixo da prateleira.
        let painel = montar(&s, &c, m).unwrap();
        let campo = painel
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .find(|l| l.titulo == "Prateleira fixa" && l.campo.is_some())
            .unwrap();
        assert_eq!(campo.detalhe, "Vão livre embaixo (mm)");
        let antes = s.projeto().clone();
        let erro = executar_campo(&mut s, &c, m, &acao, "300").unwrap_err();
        assert!(erro.contains("reguláveis"), "{erro}");
        assert_eq!(*s.projeto(), antes);

        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
            .unwrap();
        for ruim in ["", "0", "abc", "-5", "1.200"] {
            assert!(
                executar_campo(&mut s, &c, m, &acao, ruim).is_err(),
                "{ruim:?}"
            );
        }
        let pendencias = executar_campo(&mut s, &c, m, &acao, "30cm").unwrap();
        assert!(pendencias.is_empty(), "{pendencias:?}");
        assert!(
            s.projeto()
                .chapas()
                .iter()
                .any(|(_, ch)| ch.movel == m && ch.papel == modelo::Papel::PrateleiraFixa)
        );
        // O vão livre embaixo (o que se digitou) aparece na lista de itens do vão.
        let vaos = s.parametros_do_movel(m).unwrap().vaos;
        let editor::movel::ConteudoDoVao::Livre(itens) = &vaos[0].conteudo else {
            panic!()
        };
        assert_eq!(itens[0].1, "Prateleira fixa, vão livre de 300 mm embaixo");
        // Um clique no "campo" sem valor não faz nada de errado.
        assert!(executar(&mut s, &c, m, &acao).is_err());
    }

    #[test]
    fn medida_positiva_diz_o_que_ha_de_errado_com_o_texto() {
        assert_eq!(medida_positiva("72cm"), Ok(Medida::de_decimos(7200)));
        assert_eq!(medida_positiva("0,5m"), Ok(Medida::de_decimos(5000)));
        assert!(medida_positiva("1.200").unwrap_err().contains("ambígu"));
        assert!(medida_positiva("abc").is_err());
        // Arredonda para zero: não é "positiva".
        assert_eq!(
            medida_positiva("0,04"),
            Err("Informe uma medida positiva.".into())
        );
        // Grande demais para o programa: não é "informe uma medida positiva".
        let erro = medida_positiva("99999999999999m").unwrap_err();
        assert!(erro.contains("fora do que o programa aceita"), "{erro}");
    }

    /// A dica que o vão coberto mostra no lugar de "Porta" e "Gaveteiro 3".
    const DICA_DO_VAO_COBERTO: &str = "Para pôr gaveta ou outra porta,";
    /// A dica que o vão livre com itens (ex.: a prateleira de fábrica) mostra no lugar de
    /// "Gaveteiro 3" e "Número de gavetas".
    const DICA_DO_VAO_COM_ITENS: &str = "Para pôr gaveta, tire antes o que há";

    /// As linhas de uma seção do painel.
    fn linhas_da_secao<'a>(p: &'a Painel, secao: &str) -> Vec<&'a LinhaDoPainel> {
        p.secoes
            .iter()
            .filter(|s| s.titulo == secao)
            .flat_map(|s| &s.linhas)
            .collect()
    }

    #[test]
    fn vao_coberto_diz_como_liberar_o_vao_para_gaveta_ou_porta() {
        let (mut s, m, c) = com_balcao();
        // O par de portas cobre o vão: a dica aparece uma vez, sem botão nem campo, e "Porta" e
        // "Gaveteiro 3" somem.
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        let dicas: Vec<_> = vaos
            .iter()
            .filter(|l| l.titulo == DICA_DO_VAO_COBERTO)
            .collect();
        assert_eq!(dicas.len(), 1, "a dica sai uma vez na seção VÃOS");
        // A segunda linha da dica diz o botão a clicar, sem botão nem campo.
        let pos = vaos
            .iter()
            .position(|l| l.titulo == DICA_DO_VAO_COBERTO)
            .unwrap();
        assert_eq!(vaos[pos + 1].titulo, "clique antes em \"Remover frente\".");
        assert!(dicas[0].botoes.is_empty() && dicas[0].campo.is_none());
        assert!(vaos[pos + 1].botoes.is_empty() && vaos[pos + 1].campo.is_none());
        assert!(
            !vaos
                .iter()
                .any(|l| l.botoes.iter().any(|b| b.texto == "Porta"))
        );
        assert!(
            !vaos
                .iter()
                .any(|l| l.botoes.iter().any(|b| b.texto == "Gaveteiro 3"))
        );

        // Depois de "Remover frente", a dica some e a porta volta.
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Remover frente"),
        );
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        assert!(!vaos.iter().any(|l| l.titulo == DICA_DO_VAO_COBERTO));
        assert!(
            vaos.iter()
                .any(|l| l.botoes.iter().any(|b| b.texto == "Porta"))
        );
        // Sem a frente, o vão tem a prateleira de fábrica: a dica manda tirá-la antes de pôr gaveta.
        assert_eq!(
            vaos.iter()
                .filter(|l| l.titulo == DICA_DO_VAO_COM_ITENS)
                .count(),
            1
        );
        assert!(vaos.iter().any(|l| l.titulo == "no vão, ou divida o vão."));
        // A gaveta só se põe em vão vazio, e o balcão de partida tem uma prateleira: tira-se ela
        // antes, e então "Gaveteiro 3" e "Número de gavetas" voltam.
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "VÃOS", "1 prateleira", "Tirar"),
        );
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        assert!(!vaos.iter().any(|l| l.titulo == DICA_DO_VAO_COM_ITENS));
        assert!(
            vaos.iter()
                .any(|l| l.botoes.iter().any(|b| b.texto == "Gaveteiro 3"))
        );
        assert!(vaos.iter().any(|l| l.titulo == "Número de gavetas"));
    }

    #[test]
    fn vao_com_gaveteiro_nao_mostra_a_dica_de_tirar_os_itens() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut p = pedido();
        p.partida = PontoDePartida::Gaveteiro;
        let m = s.inserir_movel_de_partida(&p, &c).unwrap();
        let painel = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&painel, "VÃOS");
        // O vão tem itens (o gaveteiro) e é o caso que a dica não pode cobrir.
        assert!(vaos.iter().any(|l| l.titulo == "Gaveteiro de 3 gavetas"));
        assert!(!vaos.iter().any(|l| l.titulo == DICA_DO_VAO_COM_ITENS));
    }

    #[test]
    fn vao_dividido_coberto_mostra_a_dica_so_nas_partes_livres() {
        let (mut s, m, c) = com_balcao();
        // A frente cobre o vão inteiro. Dividido em duas partes, a dica sai uma vez em cada parte
        // e não no vão dividido, que tem só "Juntar".
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", "Vão", "Dividir ┃ 2"));
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        assert_eq!(
            vaos.iter()
                .filter(|l| l.titulo == DICA_DO_VAO_COBERTO)
                .count(),
            2
        );
        let juntar = vaos
            .iter()
            .position(|l| l.botoes.iter().any(|b| b.texto == "Juntar"))
            .unwrap();
        assert_ne!(vaos[juntar + 1].titulo, DICA_DO_VAO_COBERTO);
    }

    #[test]
    fn dica_do_vao_com_gaveteiro_nao_diz_nada() {
        // Gaveteiro vence até a frente que cobre e o cabideiro.
        assert_eq!(
            dica_do_vao(Some(TipoFrente::ParDePortas), true, true, true),
            None
        );
        assert_eq!(dica_do_vao(None, true, true, false), None);
    }

    #[test]
    fn dica_do_vao_coberto_por_correr_nao_diz_nada() {
        assert_eq!(
            dica_do_vao(Some(TipoFrente::Correr), true, false, false),
            None
        );
    }

    #[test]
    fn dica_do_vao_coberto_por_porta_de_canto_nao_diz_nada() {
        assert_eq!(
            dica_do_vao(Some(TipoFrente::PortaDeCanto), false, false, false),
            None
        );
    }

    #[test]
    fn dica_do_vao_coberto_por_outra_frente_manda_remover_a_frente() {
        assert_eq!(
            dica_do_vao(Some(TipoFrente::ParDePortas), false, false, false),
            Some([
                "Para pôr gaveta ou outra porta,",
                "clique antes em \"Remover frente\".",
            ])
        );
    }

    #[test]
    fn dica_do_vao_sem_cobertura_com_cabideiro_nao_diz_divida() {
        assert_eq!(
            dica_do_vao(None, true, false, true),
            Some(["Para pôr gaveta, tire antes o que há", "no vão."])
        );
    }

    #[test]
    fn dica_do_vao_sem_cobertura_com_itens_manda_tirar_ou_dividir() {
        assert_eq!(
            dica_do_vao(None, true, false, false),
            Some([
                "Para pôr gaveta, tire antes o que há",
                "no vão, ou divida o vão.",
            ])
        );
    }

    #[test]
    fn dica_do_vao_sem_cobertura_e_vazio_nao_diz_nada() {
        assert_eq!(dica_do_vao(None, false, false, false), None);
    }

    /// Diz se a seção VÃOS tem alguma linha de dica: a de frente que cobre, a de tirar o que há
    /// no vão ou a de dividir.
    fn tem_dica_do_vao(p: &Painel) -> bool {
        linhas_da_secao(p, "VÃOS").iter().any(|l| {
            l.titulo.starts_with("Para pôr gaveta")
                || l.titulo.starts_with("clique antes em")
                || l.titulo.starts_with("no vão")
        })
    }

    #[test]
    fn vao_dividido_de_roupeiro_de_correr_nao_mostra_dica() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::RoupeiroDeCorrer;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        // A porta de correr cobre o vão inteiro. Dividido, nenhuma parte mostra a dica: o painel
        // não sabe repor a porta de correr sobre vão dividido.
        let p = montar(&s, &c, m).unwrap();
        assert!(!tem_dica_do_vao(&p));
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", "Vão", "Dividir ┃ 2"));
        let p = montar(&s, &c, m).unwrap();
        assert!(!tem_dica_do_vao(&p));
    }

    #[test]
    fn balcao_de_porta_dividido_em_dois_mostra_a_dica_nas_duas_partes() {
        let (mut s, m, c) = com_balcao();
        // O par de portas cobre o vão. Dividido em duas partes, cada uma diz como liberar.
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", "Vão", "Dividir ┃ 2"));
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        let posicoes: Vec<usize> = vaos
            .iter()
            .enumerate()
            .filter(|(_, l)| l.titulo == DICA_DO_VAO_COBERTO)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(posicoes.len(), 2);
        for i in posicoes {
            assert_eq!(vaos[i + 1].titulo, "clique antes em \"Remover frente\".");
        }
    }

    #[test]
    fn gaveteiro_com_frente_por_cima_nao_mostra_dica() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::Gaveteiro;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        // O vão tem o gaveteiro: a frente que o cobre não gera dica, porque a dica manda tirar
        // o que há no vão e o gaveteiro não se tira assim.
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        assert!(vaos.iter().any(|l| l.titulo == "Gaveteiro de 3 gavetas"));
        assert!(!tem_dica_do_vao(&p));
        // Porta de verdade sobre o vão do gaveteiro, pela edição que o botão "Porta" usa.
        let no = s.parametros_do_movel(m).unwrap().vaos[0].no;
        let titulo = format!("Vão {no}");
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", &titulo, "Porta"));
        let params = s.parametros_do_movel(m).unwrap();
        assert!(
            params
                .frentes
                .iter()
                .any(|f| f.tipo != TipoFrente::Aberto && f.cobre.contains(&no))
        );
        // Com a porta por cima, a dica continua sem aparecer.
        let p = montar(&s, &c, m).unwrap();
        assert!(!tem_dica_do_vao(&p));
        assert!(
            linhas_da_secao(&p, "VÃOS")
                .iter()
                .any(|l| l.titulo == "Gaveteiro de 3 gavetas")
        );
    }

    #[test]
    fn closet_com_cabideiro_sem_frente_diz_tire_o_que_ha_sem_dizer_divida() {
        let mut c = catalogo();
        c.itens.push(item("TUBO", RegraFuracao::tubo_cabideiro()));
        c.itens
            .push(item("SUP-CAB", RegraFuracao::suporte_cabideiro()));
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::ClosetEmL), &c)
            .unwrap();
        // O closet não tem frente: o vão com cabideiro não se divide, e a dica manda tirá-lo.
        assert!(s.parametros_do_movel(m).unwrap().frentes.is_empty());
        assert!(
            s.parametros_do_movel(m)
                .unwrap()
                .vaos
                .iter()
                .any(|v| v.cabideiro.is_some())
        );
        // Só o bloco do vão com cabideiro é olhado: outros vãos do closet têm itens e, com razão,
        // dizem "divida".
        let no = s
            .parametros_do_movel(m)
            .unwrap()
            .vaos
            .iter()
            .find(|v| v.cabideiro.is_some())
            .unwrap()
            .no;
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        let ini = vaos
            .iter()
            .position(|l| {
                l.titulo.ends_with(&format!("Vão {no}"))
                    || l.titulo.ends_with(&format!("Vão {no} (inteiro)"))
            })
            .unwrap();
        let bloco: Vec<&str> = vaos[ini + 1..]
            .iter()
            .map(|l| l.titulo.as_str())
            .take_while(|t| !t.contains("Vão "))
            .collect();
        assert!(
            bloco.contains(&"Para pôr gaveta, tire antes o que há"),
            "{bloco:?}"
        );
        assert!(bloco.contains(&"no vão."), "{bloco:?}");
        assert!(!bloco.iter().any(|t| t.contains("divida")), "{bloco:?}");
    }

    #[test]
    fn frente_aberta_nao_cobre_o_vao_e_a_dica_nao_aparece() {
        let (mut s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Remover frente"),
        );
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", "Vão", "Porta"));
        // A frente da porta vira "Aberto": ela não cobre o vão, então a dica não aparece.
        let p = montar(&s, &c, m).unwrap();
        let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
        let titulo = format!("Frente {no}:");
        clicar(&mut s, &c, m, &p, botao(&p, "FRENTES", &titulo, "Aberto"));
        let p = montar(&s, &c, m).unwrap();
        let vaos = linhas_da_secao(&p, "VÃOS");
        assert!(!vaos.iter().any(|l| l.titulo == DICA_DO_VAO_COBERTO));
        assert!(
            vaos.iter()
                .any(|l| l.botoes.iter().any(|b| b.texto == "Porta"))
        );
    }

    #[test]
    fn dividir_gaveteiro_porta_prateleiras_e_juntar() {
        let (mut s, m, c) = com_balcao();
        // O balcão de partida tem um vão só (com uma prateleira) e um par de portas, que cobre o
        // vão inteiro: enquanto ele existe, o painel não oferece porta nem gaveteiro nas partes.
        let p = montar(&s, &c, m).unwrap();
        let inicial = s.parametros_do_movel(m).unwrap();
        assert_eq!(inicial.vaos.len(), 1);
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Remover frente"),
        );
        let n_frentes = s.parametros_do_movel(m).unwrap().frentes.len();
        assert_eq!(n_frentes, 0);
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", "Vão", "Dividir ┃ 2"));
        let vaos = s.parametros_do_movel(m).unwrap().vaos;
        assert_eq!(vaos.len(), 3, "o vão dividido e as duas partes");
        let (raiz, primeira, segunda) = (vaos[0].no, vaos[1].no, vaos[2].no);

        // Gaveteiro (corrediça do catálogo) na parte vazia: a prateleira ficou na primeira.
        let p = montar(&s, &c, m).unwrap();
        let titulo = format!("Vão {segunda}");
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", &titulo, "Gaveteiro 3"));
        assert!(
            s.projeto()
                .itens_ferragem()
                .iter()
                .any(|(_, i)| i.codigo == "COR-45")
        );
        let frentes = s.parametros_do_movel(m).unwrap().frentes.len();
        // As frentes das gavetas moram no gaveteiro, não na lista de frentes do móvel.
        assert_eq!(frentes, n_frentes);
        let p = montar(&s, &c, m).unwrap();
        assert!(
            p.secoes
                .iter()
                .flat_map(|s| &s.linhas)
                .any(|l| l.titulo == "Gaveteiro de 3 gavetas")
        );

        // Porta na primeira parte, com dobradiça e puxador.
        let titulo = format!("Vão {primeira}");
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", &titulo, "Porta"));
        let params = s.parametros_do_movel(m).unwrap();
        assert_eq!(params.frentes.len(), frentes + 1);
        let porta = params.frentes.last().unwrap();
        assert!(porta.dobradica.is_some() && porta.puxador.is_some());

        // Duas prateleiras na primeira parte; o painel mostra e oferece "Tirar".
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", &titulo, "2 prat."));
        let p = montar(&s, &c, m).unwrap();
        let tirar = botao(&p, "VÃOS", "2 prateleiras", "Tirar");
        clicar(&mut s, &c, m, &p, tirar);
        let p = montar(&s, &c, m).unwrap();
        assert!(
            !p.secoes
                .iter()
                .flat_map(|s| &s.linhas)
                .any(|l| l.titulo.contains("prateleira"))
        );

        // Juntar o vão inicial: as partes (e o que havia nelas) saem.
        let titulo = format!("Vão {raiz}");
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", &titulo, "Juntar"));
        assert_eq!(s.parametros_do_movel(m).unwrap().vaos.len(), 1);
        s.projeto().validar().unwrap();
    }

    #[test]
    fn roupeiro_de_correr_mostra_a_frente_de_correr_e_o_botao_troca_o_tipo() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::RoupeiroDeCorrer;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
        let p = montar(&s, &c, m).unwrap();
        let titulo = format!("Frente {no}: Correr, 2 folhas");
        assert!(botao(&p, "FRENTES", &titulo, "Correr").ativo);
        assert!(!botao(&p, "FRENTES", &titulo, "Fixa").ativo);
        // Trocar para fixa tira as folhas; voltar a Correr põe as iniciais (2 folhas).
        clicar(&mut s, &c, m, &p, botao(&p, "FRENTES", &titulo, "Fixa"));
        let p = montar(&s, &c, m).unwrap();
        let sem = format!("Frente {no}: Fixa");
        assert!(!botao(&p, "FRENTES", &sem, "Correr").ativo);
        // Sem folhas, nada de "Portas…" nem de sobreposição sobre a caixa só para o correr.
        assert!(
            !p.secoes
                .iter()
                .flat_map(|s| &s.linhas)
                .any(|l| l.botoes.iter().any(|b| b.texto == "Portas…"))
        );
    }

    #[test]
    fn titulo_de_vao_e_de_frente_comeca_pela_letra_do_trecho_so_com_mais_de_um() {
        fn titulos(p: &Painel, secao: &str) -> Vec<String> {
            p.secoes
                .iter()
                .filter(|s| s.titulo == secao)
                .flat_map(|s| s.linhas.iter().map(|l| l.titulo.clone()))
                .collect()
        }
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut ped = pedido();
        ped.partida = PontoDePartida::BalcaoEmL;
        let m = s.inserir_movel_de_partida(&ped, &c).unwrap();
        let p = montar(&s, &c, m).unwrap();
        let vaos = titulos(&p, "VÃOS");
        assert!(vaos.iter().any(|t| t.starts_with("A · Vão ")), "{vaos:?}");
        assert!(vaos.iter().any(|t| t.starts_with("B · Vão ")), "{vaos:?}");
        let frentes = titulos(&p, "FRENTES");
        assert!(
            frentes.iter().any(|t| t.starts_with("B · Frente ")),
            "{frentes:?}"
        );

        // Com um trecho só, os títulos são os de sempre.
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido(), &c).unwrap();
        let p = montar(&s, &c, m).unwrap();
        for t in titulos(&p, "VÃOS").iter().chain(&titulos(&p, "FRENTES")) {
            assert!(!t.contains(" · "), "{t}");
        }
    }

    #[test]
    fn a_linha_da_frente_diz_se_o_correr_e_por_fora() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::RoupeiroDeCorrer;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
        assert!(!s.parametros_do_movel(m).unwrap().frentes[0].por_fora);
        let ref_ = s.correr_da_frente(m, no).expect("a frente de correr");
        s.trocar_montagem(ref_, modelo::MontagemCorrer::Externa)
            .unwrap();
        assert!(s.parametros_do_movel(m).unwrap().frentes[0].por_fora);
        let p = montar(&s, &c, m).unwrap();
        let titulo = format!("Frente {no}: Correr por fora, 2 folhas");
        assert!(botao(&p, "FRENTES", &titulo, "Correr").ativo);
    }

    #[test]
    fn a_frente_de_correr_tem_o_botao_que_abre_o_painel_das_portas() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::RoupeiroDeCorrer;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
        let p = montar(&s, &c, m).unwrap();
        let titulo = format!("Frente {no}: Correr, 2 folhas");
        let b = botao(&p, "FRENTES", &titulo, "Portas…");
        assert_eq!(p.acoes[b.acao], Acao::AbrirCorrer { no });
        // A sobreposição sobre a caixa não vale para a folha de correr.
        assert!(
            !p.secoes
                .iter()
                .flat_map(|s| &s.linhas)
                .any(|l| l.titulo == "Sobreposição")
        );
        // Abrir não muda o projeto: executar não faz nada, a janela seleciona as folhas.
        let antes = s.projeto().clone();
        assert_eq!(executar(&mut s, &c, m, &p.acoes[b.acao]), Ok(Vec::new()));
        assert_eq!(*s.projeto(), antes);
        let c = s.correr_da_frente(m, no).expect("a frente de correr");
        assert!(s.selecionar_folhas_da_correr(c));
        assert_eq!(s.correr_da_selecao(), Some(c));
    }

    #[test]
    fn frente_muda_de_tipo_e_sobreposicao_sai_e_volta_pelo_botao_porta() {
        let (mut s, m, c) = com_balcao();
        let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
        let titulo = format!("Frente {no}");
        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "FRENTES", &titulo, "Par de portas").ativo);
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", &titulo, "Basculante"),
        );
        assert_eq!(
            s.parametros_do_movel(m).unwrap().frentes[0].tipo,
            TipoFrente::Basculante
        );
        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "FRENTES", &titulo, "Basculante").ativo);
        // A dobradiça escolhida serve à sobreposição total: com meia, o motor avisa (pendência) e o
        // painel mostra a frase.
        let meia = botao(&p, "FRENTES", "Sobreposição", "Meia");
        let pendencias = executar(&mut s, &c, m, &p.acoes[meia.acao]).unwrap();
        assert_eq!(pendencias.len(), 1, "{pendencias:?}");
        assert!(pendencias[0].contains("Meia"), "{pendencias:?}");
        assert_eq!(
            s.parametros_do_movel(m).unwrap().frentes[0].sobreposicao,
            Sobreposicao::Meia
        );
        let p = montar(&s, &c, m).unwrap();
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Remover frente"),
        );
        assert!(s.parametros_do_movel(m).unwrap().frentes.is_empty());
        let p = montar(&s, &c, m).unwrap();
        assert!(
            p.secoes
                .iter()
                .any(|s| s.titulo == "FRENTES" && s.linhas[0].titulo == "Sem frentes")
        );
        clicar(&mut s, &c, m, &p, botao(&p, "VÃOS", "Vão", "Porta"));
        let f = &s.parametros_do_movel(m).unwrap().frentes;
        assert_eq!(f.len(), 1);
        s.projeto().validar().unwrap();
    }

    #[test]
    fn porta_sem_dobradica_oferece_poe_la_do_catalogo() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let mut pedido = pedido();
        pedido.dobradica = None;
        pedido.puxador = None;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let p = montar(&s, &c, m).unwrap();
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .dobradica
                .is_none()
        );
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Pôr dobradiça"),
        );
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .dobradica
                .is_some()
        );
        let p = montar(&s, &c, m).unwrap();
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Pôr puxador"),
        );
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .puxador
                .is_some()
        );
        // Com a dobradiça posta, o botão some.
        let p = montar(&s, &c, m).unwrap();
        let f = p.secoes.iter().find(|s| s.titulo == "FRENTES").unwrap();
        assert!(
            !f.linhas
                .iter()
                .flat_map(|l| &l.botoes)
                .any(|b| b.texto == "Pôr dobradiça" || b.texto == "Pôr puxador")
        );
    }

    /// A porta de canto (em L) é porta: sem dobradiça, o painel oferece pôr uma. O tipo atual
    /// aparece como "Porta de canto", marcado e sem ação. Trocar para outro tipo tira a ligação.
    #[test]
    fn porta_de_canto_em_l_oferece_a_dobradica_e_mostra_o_tipo_marcado() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let mut pedido = pedido_do_ponto(PontoDePartida::BalcaoDeCantoPortaEmL);
        pedido.dobradica = None;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let no = s.parametros_do_movel(m).unwrap().frentes[0].no;
        // Com dois trechos, o título da frente começa pela letra do trecho.
        let titulo = format!("A · Frente {no}");
        let p = montar(&s, &c, m).unwrap();
        let atual = botao(&p, "FRENTES", &titulo, "Porta de canto");
        assert!(atual.ativo && !atual.habilitado, "marcado e sem ação");
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Pôr dobradiça"),
        );
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .dobradica
                .is_some()
        );
        let p = montar(&s, &c, m).unwrap();
        let porta = botao(&p, "FRENTES", &titulo, "Porta esq.");
        executar(&mut s, &c, m, &p.acoes[porta.acao]).unwrap();
        assert_eq!(
            s.parametros_do_movel(m).unwrap().frentes[0].tipo,
            TipoFrente::Porta {
                lado: LadoPorta::Esquerda,
            }
        );
        let receita = s.projeto().obter(m).unwrap().receita.as_ref().unwrap();
        assert!(
            receita.trechos[0].frentes[0].ligacao.is_none(),
            "a ligação some com a troca"
        );
        let p = montar(&s, &c, m).unwrap();
        assert!(botao(&p, "FRENTES", &titulo, "Porta esq.").ativo);
        assert!(!botoes_da_frente(&p).iter().any(|t| t == "Porta de canto"));
    }

    fn botoes_da_frente(p: &Painel) -> Vec<String> {
        let f = p.secoes.iter().find(|s| s.titulo == "FRENTES").unwrap();
        f.linhas
            .iter()
            .flat_map(|l| &l.botoes)
            .map(|b| b.texto.clone())
            .collect()
    }

    fn pistoes_do_movel(s: &Sessao, m: Id<Movel>) -> usize {
        s.projeto()
            .ferragens_do_movel(m)
            .filter(|(_, f)| {
                f.chave()
                    .is_some_and(|k| k.tipo == modelo::TipoFerragem::Pistao)
            })
            .count()
    }

    #[test]
    fn frente_basculante_sem_pistao_oferece_poe_lo_do_catalogo() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::AereoBasculante;
        pedido.pistao = None;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .pistao
                .is_none()
        );
        assert_eq!(pistoes_do_movel(&s, m), 0);
        let p = montar(&s, &c, m).unwrap();
        assert!(botoes_da_frente(&p).contains(&"Pôr pistão".to_owned()));

        let antes = s.projeto().clone();
        let passos = s.historico().passos_desfazer();
        clicar(
            &mut s,
            &c,
            m,
            &p,
            botao(&p, "FRENTES", "Sobreposição", "Pôr pistão"),
        );
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .pistao
                .is_some()
        );
        // Um pistão por lateral, e um passo só de desfazer (a cópia do item vem junto).
        assert_eq!(pistoes_do_movel(&s, m), 2);
        assert_eq!(s.historico().passos_desfazer(), passos + 1);
        s.projeto().validar().unwrap();

        // Com o pistão posto, o botão some.
        let p = montar(&s, &c, m).unwrap();
        assert!(!botoes_da_frente(&p).contains(&"Pôr pistão".to_owned()));

        // Desfazer volta ao móvel de antes, de uma vez (sem pistão e sem os furos). A cópia do
        // item do catálogo no projeto não é um passo de desfazer (fica, como o material
        // trazido do catálogo), e por isso o projeto inteiro não é igual: só ela sobra.
        s.desfazer().unwrap();
        assert_eq!(s.historico().passos_desfazer(), passos);
        assert_eq!(s.projeto().moveis(), antes.moveis());
        assert_eq!(s.projeto().chapas(), antes.chapas());
        assert_eq!(s.projeto().ferragens(), antes.ferragens());
        assert_eq!(pistoes_do_movel(&s, m), 0);
        assert_eq!(
            s.projeto().itens_ferragem().len(),
            antes.itens_ferragem().len() + 1,
            "só a cópia do item do catálogo sobra"
        );
        s.projeto().validar().unwrap();
    }

    #[test]
    fn altura_do_aereo_basculante_pelo_painel_mantem_o_topo_a_2200() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::AereoBasculante;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let base = |s: &Sessao| s.projeto().obter(m).unwrap().posicao.translacao[2];
        let altura = |s: &Sessao| s.parametros_do_movel(m).unwrap().altura_total.mm();
        assert_eq!((altura(&s), base(&s)), (350.0, 1850.0));
        let antes = s.projeto().clone();
        let passos = s.historico().passos_desfazer();

        mudar_dimensao(&mut s, m, 1, "400").unwrap();
        assert_eq!(altura(&s), 400.0);
        assert_eq!(base(&s), 1800.0, "a base desce, o topo fica");
        assert_eq!(base(&s) + altura(&s), 2200.0);
        assert_eq!(s.historico().passos_desfazer(), passos + 1);

        // Mudar a largura não mexe na altura da base.
        mudar_dimensao(&mut s, m, 0, "900").unwrap();
        assert_eq!(base(&s), 1800.0);

        s.desfazer().unwrap();
        s.desfazer().unwrap();
        assert_eq!(s.projeto(), &antes);
    }

    #[test]
    fn so_a_frente_basculante_oferece_o_botao_do_pistao() {
        // O balcão (par de portas) não oferece.
        let (s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        assert!(!botoes_da_frente(&p).contains(&"Pôr pistão".to_owned()));
        // O aéreo basculante de fábrica já vem com pistão: também não.
        let mut s = Sessao::nova();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::AereoBasculante;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let p = montar(&s, &c, m).unwrap();
        assert!(!botoes_da_frente(&p).contains(&"Pôr pistão".to_owned()));
        assert_eq!(pistoes_do_movel(&s, m), 2);
    }

    #[test]
    fn pistao_sem_item_no_catalogo_recusa_explicando() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let mut pedido = pedido();
        pedido.partida = PontoDePartida::AereoBasculante;
        pedido.pistao = None;
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let vazio = CatalogoDaEmpresa::default();
        let e = executar(&mut s, &vazio, m, &Acao::PistaoNaFrente { no: 2 }).unwrap_err();
        assert!(e.contains("pistão") && e.contains("catálogo"), "{e}");
        assert_eq!(pistoes_do_movel(&s, m), 0);
    }

    #[test]
    fn sem_catalogo_o_painel_avisa_e_as_acoes_que_precisam_dele_recusam() {
        let (mut s, m, _) = com_balcao();
        let vazio = CatalogoDaEmpresa::default();
        let p = montar(&s, &vazio, m).unwrap();
        assert!(
            p.secoes
                .iter()
                .any(|s| s.titulo.contains("importe o catálogo"))
        );
        // O balcão já tem dobradiça e puxador no projeto: a porta entra mesmo sem catálogo.
        let porta = executar(&mut s, &vazio, m, &Acao::PortaNoVao { no: 0 });
        assert!(porta.is_ok(), "{porta:?}");
        // Já a corrediça não está no projeto nem no catálogo: a recusa explica.
        let e = executar(&mut s, &vazio, m, &Acao::Gaveteiro { no: 0, gavetas: 3 }).unwrap_err();
        assert!(e.contains("corrediça") && e.contains("catálogo"), "{e}");
    }

    #[test]
    fn dimensao_aceita_unidades_recusa_lixo_e_texto_igual_nao_faz_nada() {
        let (mut s, m, c) = com_balcao();
        let passos = s.historico().passos_desfazer();
        mudar_dimensao(&mut s, m, 0, "1000").unwrap();
        assert_eq!(
            s.parametros_do_movel(m).unwrap().largura,
            Medida::de_decimos(10000)
        );
        // A altura digitada é a total, com os pés de 100 mm: a caixa fica com 800.
        mudar_dimensao(&mut s, m, 1, "0,9m").unwrap();
        let parametros = s.parametros_do_movel(m).unwrap();
        assert_eq!(parametros.altura_total, Medida::de_decimos(9000));
        assert_eq!(parametros.altura, Medida::de_decimos(8000));
        mudar_dimensao(&mut s, m, 2, "60cm").unwrap();
        assert_eq!(
            s.parametros_do_movel(m).unwrap().profundidade,
            Medida::de_decimos(6000)
        );
        assert_eq!(s.historico().passos_desfazer(), passos + 3);

        // Igual ao que já vale: nenhum passo novo.
        mudar_dimensao(&mut s, m, 0, "1000").unwrap();
        assert_eq!(s.historico().passos_desfazer(), passos + 3);

        let antes = s.projeto().clone();
        assert!(mudar_dimensao(&mut s, m, 0, "abc").is_err());
        assert!(mudar_dimensao(&mut s, m, 0, "-5").is_err());
        assert!(mudar_dimensao(&mut s, m, 0, "0").is_err());
        assert_eq!(s.projeto(), &antes, "recusa não muda o projeto");
        let p = montar(&s, &c, m).unwrap();
        assert_eq!(p.dimensoes, ["1000", "900", "600"]);
    }

    #[test]
    fn dimensao_fora_dos_limites_diz_o_limite_e_nao_muda_o_movel() {
        let (mut s, m, _) = com_balcao();
        let antes = s.projeto().clone();
        let e = mudar_dimensao(&mut s, m, 0, "3000").unwrap_err();
        assert_eq!(
            e,
            "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm). Para passar da chapa, insira o móvel em módulos."
        );
        let e = mudar_dimensao(&mut s, m, 2, "4cm").unwrap_err();
        assert!(e.contains("a medida mínima é 50 mm"), "{e}");
        // A altura total conta os pés: 2900 − 100 = 2800 de caixa.
        let e = mudar_dimensao(&mut s, m, 1, "2900").unwrap_err();
        assert!(e.contains("caixa com 2800 mm"), "{e}");
        assert_eq!(s.projeto(), &antes);
        mudar_dimensao(&mut s, m, 1, "2850").unwrap();
        assert_eq!(s.parametros_do_movel(m).unwrap().altura.mm(), 2750.0);
    }

    /// Só a largura que passa da chapa, num móvel de um trecho sem gaveteiro, basculante nem correr, ganha
    /// a saída "insira em módulos". A largura abaixo do mínimo, as outras medidas e os móveis que não se
    /// dividem ficam com a frase de hoje.
    #[test]
    fn largura_que_passa_da_chapa_diz_para_inserir_em_modulos() {
        let (mut s, m, _) = com_balcao();
        let e = mudar_dimensao(&mut s, m, 0, "3000").unwrap_err();
        assert!(
            e.ends_with(" Para passar da chapa, insira o móvel em módulos."),
            "{e}"
        );
        // A faixa de módulos cobre 22000 (oito de 2750) e não cobre 24500: só o primeiro ganha a frase.
        let e = mudar_dimensao(&mut s, m, 0, "22000").unwrap_err();
        assert!(
            e.ends_with(" Para passar da chapa, insira o móvel em módulos."),
            "{e}"
        );
        let e = mudar_dimensao(&mut s, m, 0, "24500").unwrap_err();
        assert!(!e.contains("módulos"), "{e}");
        let e = mudar_dimensao(&mut s, m, 0, "40").unwrap_err();
        assert!(
            e.contains("a medida mínima é 50 mm") && !e.contains("módulos"),
            "{e}"
        );
        let e = mudar_dimensao(&mut s, m, 1, "2900").unwrap_err();
        assert!(!e.contains("módulos"), "{e}");
        let e = mudar_dimensao(&mut s, m, 2, "4cm").unwrap_err();
        assert!(!e.contains("módulos"), "{e}");
        // Profundidade acima da chapa (o lado maior, 2750): a frase de hoje, sem falar em módulos.
        let e = mudar_dimensao(&mut s, m, 2, "2800").unwrap_err();
        assert!(!e.contains("módulos"), "{e}");
        let c = catalogo();
        for partida in [
            PontoDePartida::Gaveteiro,
            PontoDePartida::AereoBasculante,
            PontoDePartida::RoupeiroDeCorrer,
            PontoDePartida::BalcaoEmL,
            PontoDePartida::BalcaoMisto,
        ] {
            let mut s = Sessao::nova();
            let m = s
                .inserir_movel_de_partida(&pedido_do_ponto(partida), &c)
                .unwrap();
            let e = mudar_dimensao(&mut s, m, 0, "3000").unwrap_err();
            assert!(!e.contains("módulos"), "{partida:?}: {e}");
        }
    }

    #[test]
    fn trocar_de_movel_sobe_a_geracao_e_limpa_erro_e_pendencias() {
        let (_, m, _) = com_balcao();
        let outro: Id<Movel> = Id::novo();
        let mut p = EstadoDoPainel::default();
        p.selecionar(Some(m));
        let g = p.geracao;
        p.registrar(Err("recusa".into()));
        let g2 = p.geracao;
        assert!(g2 > g && p.erro == "recusa");
        // Mesmo móvel: nada muda.
        p.selecionar(Some(m));
        assert_eq!(p.geracao, g2);
        assert_eq!(p.erro, "recusa");
        // Outro móvel: a geração sobe (o campo da janela volta ao valor real) e o erro some.
        p.selecionar(Some(outro));
        assert!(p.geracao > g2);
        assert!(p.erro.is_empty() && p.pendencias.is_empty());
        // Sem seleção e de volta ao primeiro também conta como troca.
        let g3 = p.geracao;
        p.selecionar(None);
        p.selecionar(Some(m));
        assert!(p.geracao > g3);
    }

    #[test]
    fn refazer_sobe_a_geracao_sem_apagar_erro_nem_pendencias() {
        let mut p = EstadoDoPainel::default();
        p.registrar(Ok(vec!["pendencia".to_string()]));
        p.erro = "recusa".to_string();
        let g = p.geracao;
        p.refazer();
        assert_eq!(p.geracao, g + 1);
        assert_eq!(p.erro, "recusa");
        assert_eq!(p.pendencias, vec!["pendencia".to_string()]);
    }

    #[test]
    fn depois_de_completar_o_titulo_muda_so_com_avisos_e_volta_ao_de_hoje() {
        let m: Id<Movel> = Id::novo();
        let mut p = EstadoDoPainel::default();
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");

        // Com avisos: a lista é os avisos e depois as pendências, e o título manda conferir.
        p.mostrar_depois_de_completar(
            m,
            vec!["aviso".to_string()],
            vec!["pendência".to_string()],
            1,
        );
        assert_eq!(p.titulo_das_pendencias, "Confira depois de completar:");
        assert_eq!(
            p.pendencias,
            vec!["aviso".to_string(), "pendência".to_string()]
        );

        // Sem avisos: é o mostrar_pendencias de sempre, com o título de hoje.
        p.mostrar_depois_de_completar(m, Vec::new(), vec!["pendência 2".to_string()], 1);
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
        assert_eq!(p.pendencias, vec!["pendência 2".to_string()]);

        // Depois de um título "Confira", o mostrar_pendencias volta ao de hoje.
        p.mostrar_depois_de_completar(m, vec!["aviso 3".to_string()], Vec::new(), 1);
        p.mostrar_pendencias(m, vec!["pendência 4".to_string()]);
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
        assert_eq!(p.pendencias, vec!["pendência 4".to_string()]);
    }

    #[test]
    fn aviso_de_completar_some_quando_o_projeto_muda() {
        let m: Id<Movel> = Id::novo();
        let mut p = EstadoDoPainel::default();
        p.mostrar_depois_de_completar(
            m,
            vec!["aviso".to_string()],
            vec!["pendência".to_string()],
            7,
        );

        // Mesma versão do projeto: o aviso fica, e a geração não muda.
        let g = p.geracao;
        p.esquecer_aviso_velho(7);
        assert_eq!(p.titulo_das_pendencias, "Confira depois de completar:");
        assert_eq!(
            p.pendencias,
            vec!["aviso".to_string(), "pendência".to_string()]
        );
        assert_eq!(p.geracao, g);

        // Versão nova do projeto (resolveu pelo painel da peça, ou Ctrl+Z): o aviso some, o título volta ao
        // de hoje e a geração sobe para a janela remontar o painel.
        p.esquecer_aviso_velho(8);
        assert!(p.pendencias.is_empty());
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
        assert_eq!(p.versao_do_aviso, None);
        assert!(p.geracao > g);
    }

    #[test]
    fn so_pendencias_do_motor_nao_somem_com_a_versao_nova() {
        let m: Id<Movel> = Id::novo();
        let mut p = EstadoDoPainel::default();
        p.mostrar_depois_de_completar(m, Vec::new(), vec!["pendência".to_string()], 7);
        assert_eq!(p.versao_do_aviso, None);

        let g = p.geracao;
        p.esquecer_aviso_velho(8);
        assert_eq!(p.pendencias, vec!["pendência".to_string()]);
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
        assert_eq!(p.geracao, g);
    }

    #[test]
    fn movel_livre_ou_inexistente_nao_tem_painel() {
        let (s, _, c) = com_balcao();
        assert!(montar(&s, &c, Id::novo()).is_none());
    }

    // ---------------------------------------------------------------- canto e posição (F2b-2)

    /// Um balcão da largura de `largura_mm`, com a partida dada.
    fn pedido_com_largura(partida: PontoDePartida, largura_mm: f64) -> PedidoDeInsercao {
        let mut p = pedido_de(partida);
        p.larguras[0] = Some(Medida::de_mm(largura_mm).unwrap());
        p
    }

    /// Põe o móvel de pé no ponto `x` da parede do fundo (y = 0), sem parede e sem passo de
    /// desfazer: é o ponto de partida dos testes de encosto.
    fn pousar(s: &mut Sessao, m: Id<Movel>, x: f64) {
        pousar_com_parede(s, m, x, 0.0, None);
    }

    /// Como `pousar`, com o `y` da posição e a parede em que o móvel fica encostado.
    fn pousar_com_parede(s: &mut Sessao, m: Id<Movel>, x: f64, y: f64, parede: Option<Id<Parede>>) {
        let mut p = s.projeto().clone();
        let mut movel = p.obter(m).cloned().expect("o móvel");
        movel.posicao = Transformacao::translacao(x, y, 0.0);
        movel.encostado_em = parede;
        p.transacao("Pousar", |tx| {
            tx.substituir(m, movel)?;
            Ok(())
        })
        .unwrap();
        *s = Sessao::com_projeto(p);
    }

    /// Encaixa o móvel no canto da origem (0, 0), com o fundo na parede de y = 0 e o lado na de
    /// x = 0. Os dois encaixes do mesmo canto (fundo numa parede ou na outra) são escolhidos pelo
    /// par aqui, pelo nome das paredes, para o teste dizer exatamente qual canto quer. Devolve os
    /// avisos do encaixe.
    fn encaixar_na_origem(s: &mut Sessao, m: Id<Movel>) -> Vec<String> {
        let (fundo, lado) = {
            let paredes = s.projeto().paredes();
            let ache = |vertical: bool| {
                paredes.iter().find_map(|(id, w)| {
                    let no_eixo = if vertical {
                        w.inicio.x == 0.0 && w.fim.x == 0.0
                    } else {
                        w.inicio.y == 0.0 && w.fim.y == 0.0
                    };
                    no_eixo.then_some(id)
                })
            };
            (
                ache(false).expect("a parede do fundo"),
                ache(true).expect("a parede do lado"),
            )
        };
        let encaixe = s
            .encaixes_no_canto(m)
            .into_iter()
            .find(|e| e.parede_do_fundo == fundo && e.parede_do_lado == lado)
            .expect("o canto da origem");
        s.encaixar_no_canto(m, encaixe.parede_do_fundo, encaixe.parede_do_lado)
            .map(|e| e.avisos)
            .unwrap_or_else(|_| panic!("o encaixe no canto da origem"))
    }

    /// O x do móvel, em mm.
    fn x_do(s: &Sessao, m: Id<Movel>) -> f64 {
        s.projeto().obter(m).unwrap().posicao.translacao[0]
    }

    /// O botão "Encostar no móvel ao lado" ou "Próximo lado" do painel.
    fn botao_ao_lado<'a>(p: &'a Painel, texto: &str) -> &'a BotaoTela {
        botao(p, "POSIÇÃO", "Móvel ao lado", texto)
    }

    /// O detalhe da linha "Móvel ao lado" da seção POSIÇÃO.
    fn detalhe_ao_lado(p: &Painel) -> String {
        p.secoes
            .iter()
            .find(|s| s.titulo == "POSIÇÃO")
            .unwrap()
            .linhas
            .iter()
            .find(|l| l.titulo == "Móvel ao lado")
            .unwrap()
            .detalhe
            .clone()
    }

    /// Critério 11, pela tela: o 1 no canto; no 2, "Encostar no móvel ao lado" põe o 2 no encosto
    /// preferido, de borda a borda com o 1, sem aviso e num passo de desfazer.
    #[test]
    fn encostar_no_movel_ao_lado_pela_tela_vai_ao_preferido_sem_aviso_e_desfaz() {
        let mut s = sala();
        let c = catalogo();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        pousar(&mut s, m2, 2000.0);
        assert!(encaixar_na_origem(&mut s, m1).is_empty());
        let encosto = s.encosto_preferido(m2).expect("há encosto");
        let pos_antes = s.projeto().obter(m2).unwrap().posicao;
        let passos = s.historico().passos_desfazer();
        let p = montar(&s, &c, m2).unwrap();
        clicar(
            &mut s,
            &c,
            m2,
            &p,
            botao_ao_lado(&p, "Encostar no móvel ao lado"),
        );
        let depois = s.projeto().obter(m2).unwrap();
        assert!(
            mesma_posicao(&depois.posicao, &encosto.posicao),
            "o 2 não foi para o encosto preferido"
        );
        let a_distancia = (x_do(&s, m2) - x_do(&s, m1)).abs();
        assert!((a_distancia - 1500.0).abs() < 1e-6, "{a_distancia} mm");
        assert_eq!(
            depois.encostado_em,
            s.projeto().obter(m1).unwrap().encostado_em
        );
        assert_eq!(s.historico().passos_desfazer(), passos + 1);
        s.desfazer();
        assert!(mesma_posicao(
            &s.projeto().obter(m2).unwrap().posicao,
            &pos_antes
        ));
    }

    /// O botão "Encostar no móvel ao lado" usa o preferido, mesmo quando ele não é o primeiro da
    /// ordem fixa. O 2 vai de x = −100 a 1400, quase todo em cima do 1 (de 0 a 1500, no canto da
    /// origem); aí o preferido é o lado `Direita` e o primeiro da ordem é o `Esquerda`. Com o 2 em
    /// x = 1400 o preferido é o outro lado.
    #[test]
    fn encostar_usa_o_preferido_mesmo_quando_nao_e_o_primeiro_da_ordem() {
        let c = catalogo();
        let mut s = nicho(2800.0);
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        assert!(encaixar_na_origem(&mut s, m1).is_empty());
        pousar(&mut s, m2, -100.0);
        let preferido = s.encosto_preferido(m2).expect("há encosto");
        let primeiro = s.encostos_ao_lado(m2)[0].lado;
        assert_ne!(
            preferido.lado, primeiro,
            "o caso precisa de um preferido que não é o primeiro da ordem"
        );
        let p = montar(&s, &c, m2).unwrap();
        assert_eq!(
            detalhe_ao_lado(&p),
            format!("vai para a direita de {}", s.nome_com_numero(m1))
        );
        let acao = p.acoes[botao_ao_lado(&p, "Encostar no móvel ao lado").acao].clone();
        assert_eq!(
            acao,
            Acao::EncostarAoLado {
                vizinho: preferido.vizinho,
                lado: preferido.lado
            }
        );
        executar(&mut s, &c, m2, &acao).unwrap();
        let p = montar(&s, &c, m2).unwrap();
        assert_eq!(
            detalhe_ao_lado(&p),
            format!("à direita de {}", s.nome_com_numero(m1))
        );
    }

    /// O detalhe da linha antes do encosto começa com "vai para a"; depois, com "à direita de" ou
    /// "à esquerda de" e o nome do vizinho, do lado do encosto em que o móvel está.
    #[test]
    fn detalhe_da_linha_ao_lado_diz_o_lado_antes_e_depois() {
        let mut s = sala();
        let c = catalogo();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        pousar(&mut s, m2, 2000.0);
        assert!(encaixar_na_origem(&mut s, m1).is_empty());
        let p = montar(&s, &c, m2).unwrap();
        // Aqui o 2 vai ao lado "esquerda" do 1: a palavra é fixa nas duas frases.
        assert_eq!(
            detalhe_ao_lado(&p),
            format!("vai para a esquerda de {}", s.nome_com_numero(m1))
        );
        clicar(
            &mut s,
            &c,
            m2,
            &p,
            botao_ao_lado(&p, "Encostar no móvel ao lado"),
        );
        let p = montar(&s, &c, m2).unwrap();
        assert_eq!(
            detalhe_ao_lado(&p),
            format!("à esquerda de {}", s.nome_com_numero(m1))
        );
    }

    /// "Próximo lado" com três balcões de 800: o 3 tem 4 encostos (dois vizinhos, dois lados); a
    /// 1ª batida vai ao primeiro da ordem fixa, 8 batidas visitam os 4 na mesma ordem e a 5ª repete
    /// a 1ª.
    #[test]
    fn proximo_lado_anda_pelos_encostos_na_ordem_fixa_e_da_a_volta() {
        let mut s = sala();
        let c = catalogo();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m3 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        pousar(&mut s, m1, 0.0);
        pousar(&mut s, m2, 1000.0);
        pousar(&mut s, m3, 2200.0);
        let ordem: Vec<Transformacao> = s.encostos_ao_lado(m3).iter().map(|e| e.posicao).collect();
        assert_eq!(ordem.len(), 4, "{} encostos", ordem.len());
        for k in 0..8 {
            let p = montar(&s, &c, m3).unwrap();
            let acao = p.acoes[botao_ao_lado(&p, "Próximo lado").acao].clone();
            executar(&mut s, &c, m3, &acao).unwrap();
            let pos = s.projeto().obter(m3).unwrap().posicao;
            assert!(
                mesma_posicao(&pos, &ordem[k % 4]),
                "aperto {}: {:?}",
                k + 1,
                pos.translacao
            );
        }
    }

    /// O espaço do 3 é exatamente o do vão entre o 1 e o 2: a direita do 1 e a esquerda do 2 dão a
    /// mesma posição. O "Próximo lado" não para no repetido: visita as 3 posições distintas, na
    /// ordem, e volta.
    #[test]
    fn proximo_lado_nao_para_na_posicao_repetida() {
        let mut s = sala();
        let c = catalogo();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m3 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        pousar(&mut s, m1, 0.0);
        pousar(&mut s, m2, 1600.0);
        pousar(&mut s, m3, 1200.0);
        let ordem: Vec<Transformacao> = s.encostos_ao_lado(m3).iter().map(|e| e.posicao).collect();
        assert_eq!(ordem.len(), 4, "{} encostos", ordem.len());
        let mut distintas: Vec<Transformacao> = Vec::new();
        for pos in &ordem {
            if !distintas.iter().any(|d| mesma_posicao(d, pos)) {
                distintas.push(*pos);
            }
        }
        assert_eq!(distintas.len(), 3, "{} posições", distintas.len());
        for k in 0..6 {
            let p = montar(&s, &c, m3).unwrap();
            let acao = p.acoes[botao_ao_lado(&p, "Próximo lado").acao].clone();
            executar(&mut s, &c, m3, &acao).unwrap();
            let pos = s.projeto().obter(m3).unwrap().posicao;
            assert!(
                mesma_posicao(&pos, &distintas[k % 3]),
                "aperto {}: {:?}",
                k + 1,
                pos.translacao
            );
        }
    }

    /// Sem vizinho que sirva, os dois botões ficam apagados com a frase; o clique só explica e não
    /// muda o projeto. Os três casos: um móvel só; um L (que não encosta) com um balcão; um balcão
    /// com só um L de vizinho.
    #[test]
    fn sem_vizinho_os_botoes_ficam_apagados_com_a_frase() {
        let c = catalogo();
        let mut s = sala();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
            .unwrap();
        confere_apagado(&mut s, &c, m, "o ambiente não tem outro móvel");

        let mut s = sala();
        let l = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
            .unwrap();
        s.inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
            .unwrap();
        confere_apagado(&mut s, &c, l, "só para móvel de um trecho");

        let mut s = sala();
        s.inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
            .unwrap();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
            .unwrap();
        confere_apagado(&mut s, &c, m, "nenhum móvel do ambiente serve de vizinho");
    }

    /// Confere que os dois botões do móvel estão apagados com a `frase`, com a ação
    /// `SemMovelAoLado`, e que executá-la dá a mensagem e não muda o projeto.
    fn confere_apagado(s: &mut Sessao, c: &CatalogoDaEmpresa, m: Id<Movel>, frase: &str) {
        let p = montar(s, c, m).unwrap();
        assert_eq!(detalhe_ao_lado(&p), frase);
        for texto in ["Encostar no móvel ao lado", "Próximo lado"] {
            let b = botao_ao_lado(&p, texto);
            assert!(!b.habilitado, "{texto}");
            assert_eq!(p.acoes[b.acao], Acao::SemMovelAoLado, "{texto}");
        }
        let posicao = s.projeto().obter(m).unwrap().posicao;
        let passos = s.historico().passos_desfazer();
        let erro = executar(s, c, m, &Acao::SemMovelAoLado).unwrap_err();
        assert_eq!(erro, "Não há móvel ao lado para encostar.");
        assert!(mesma_posicao(
            &s.projeto().obter(m).unwrap().posicao,
            &posicao
        ));
        assert_eq!(s.historico().passos_desfazer(), passos);
    }

    /// Com aviso ("passa 200 mm do fim da parede"), o encosto vai mesmo assim: o 2 (1500) vai à
    /// direita do 1 (1500) numa parede de 2800.
    #[test]
    fn encostar_que_passa_do_fim_da_parede_avisa_e_vai_mesmo_assim() {
        let c = catalogo();
        let mut s = nicho(2800.0);
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        assert!(encaixar_na_origem(&mut s, m1).is_empty());
        pousar(&mut s, m2, 1400.0);
        let p = montar(&s, &c, m2).unwrap();
        let acao = p.acoes[botao_ao_lado(&p, "Encostar no móvel ao lado").acao].clone();
        assert!(
            matches!(acao, Acao::EncostarAoLado { vizinho, .. } if vizinho == m1),
            "{acao:?}"
        );
        let avisos = executar(&mut s, &c, m2, &acao).unwrap();
        assert_eq!(avisos, vec!["passa 200 mm do fim da parede".to_string()]);
        let a_distancia = x_do(&s, m2) - x_do(&s, m1);
        assert!((a_distancia - 1500.0).abs() < 1e-6, "{a_distancia} mm");
    }

    /// Apertar "Encostar…" de novo, com um vizinho só, não cria passo de desfazer.
    #[test]
    fn apertar_encostar_de_novo_nao_cria_passo_de_desfazer() {
        let c = catalogo();
        let mut s = sala();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        assert!(encaixar_na_origem(&mut s, m1).is_empty());
        pousar(&mut s, m2, 2000.0);
        let p = montar(&s, &c, m2).unwrap();
        let acao = p.acoes[botao_ao_lado(&p, "Encostar no móvel ao lado").acao].clone();
        executar(&mut s, &c, m2, &acao).unwrap();
        let passos = s.historico().passos_desfazer();
        executar(&mut s, &c, m2, &acao).unwrap();
        assert_eq!(s.historico().passos_desfazer(), passos);
    }

    /// O título do aviso da posição é "Confira a posição:" e vale só para a versão do projeto em
    /// que foi mostrado; sem aviso, com erro ou depois de outro registro, volta o título de hoje.
    #[test]
    fn aviso_da_posicao_tem_o_titulo_proprio_e_vale_so_na_versao() {
        let mut p = EstadoDoPainel::default();
        p.registrar_posicao(Ok(vec!["passa 200 mm do fim da parede".into()]), 5);
        assert_eq!(p.titulo_das_pendencias, "Confira a posição:");
        assert_eq!(p.versao_do_aviso, Some(5));

        // Mesma versão: o aviso fica.
        p.esquecer_aviso_velho(5);
        assert_eq!(p.titulo_das_pendencias, "Confira a posição:");
        assert_eq!(
            p.pendencias,
            vec!["passa 200 mm do fim da parede".to_string()]
        );

        // Outra versão do projeto: esvazia e volta o título de hoje.
        p.esquecer_aviso_velho(6);
        assert!(p.pendencias.is_empty());
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");

        // Sem aviso, e com erro: o título de hoje.
        p.registrar_posicao(Ok(Vec::new()), 6);
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
        p.registrar_posicao(Err("recusa".into()), 6);
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
        assert_eq!(p.erro, "recusa");

        // Um registro comum depois do aviso de posição volta o título de hoje.
        p.registrar_posicao(Ok(vec!["aviso".into()]), 7);
        p.registrar(Ok(vec!["pendência".into()]));
        assert_eq!(p.titulo_das_pendencias, "O motor não conseguiu gerar tudo:");
    }

    /// Só o encaixe no canto e o encosto ao lado são de posição.
    #[test]
    fn e_de_posicao_so_pega_o_encaixe_e_o_encosto() {
        assert!(e_de_posicao(&Acao::EncaixarNoCanto {
            fundo: Id::novo(),
            lado: Id::novo(),
        }));
        assert!(e_de_posicao(&Acao::EncostarAoLado {
            vizinho: Id::novo(),
            lado: LadoDoVizinho::Direita,
        }));
        assert!(!e_de_posicao(&Acao::CantoAberto));
        assert!(!e_de_posicao(&Acao::SemMovelAoLado));
        assert!(!e_de_posicao(&Acao::Editar(EdicaoDoMovel::Nome(
            "Balcão".into()
        ))));
    }

    /// O título do aviso sai da ação do clique: o encosto e o canto são de posição; a edição não.
    #[test]
    fn registrar_da_acao_escolhe_o_titulo_pela_acao() {
        let aviso = || -> Result<Vec<String>, String> {
            Ok(vec!["passa 200 mm do fim da parede".to_string()])
        };
        let encosto = Acao::EncostarAoLado {
            vizinho: Id::novo(),
            lado: LadoDoVizinho::Direita,
        };
        let canto = Acao::EncaixarNoCanto {
            fundo: Id::novo(),
            lado: Id::novo(),
        };
        let editar = Acao::Editar(EdicaoDoMovel::Nome("Balcão".into()));
        for (acao, titulo) in [
            (encosto, "Confira a posição:"),
            (canto, "Confira a posição:"),
            (editar, "O motor não conseguiu gerar tudo:"),
        ] {
            let mut p = EstadoDoPainel::default();
            p.registrar_da_acao(&acao, aviso(), 5);
            assert_eq!(p.titulo_das_pendencias, titulo, "{acao:?}");
        }
    }

    /// No caso dos 2800 mm, o encosto que passa do fim da parede avisa; o aviso fica enquanto a
    /// versão do projeto é a mesma e some com o desfazer de verdade (a versão muda).
    #[test]
    fn aviso_da_posicao_some_com_o_desfazer_de_verdade() {
        let c = catalogo();
        let mut s = nicho(2800.0);
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        assert!(encaixar_na_origem(&mut s, m1).is_empty());
        pousar(&mut s, m2, 1400.0);
        let p = montar(&s, &c, m2).unwrap();
        let acao = p.acoes[botao_ao_lado(&p, "Encostar no móvel ao lado").acao].clone();
        let avisos = executar(&mut s, &c, m2, &acao).unwrap();
        assert_eq!(avisos, vec!["passa 200 mm do fim da parede".to_string()]);
        let mut painel = EstadoDoPainel::default();
        painel.registrar_da_acao(&acao, Ok(avisos.clone()), s.versao_do_projeto());
        painel.esquecer_aviso_velho(s.versao_do_projeto());
        assert_eq!(painel.pendencias, avisos);
        assert_eq!(painel.titulo_das_pendencias, "Confira a posição:");
        s.desfazer();
        painel.esquecer_aviso_velho(s.versao_do_projeto());
        assert!(painel.pendencias.is_empty());
        assert_eq!(
            painel.titulo_das_pendencias,
            "O motor não conseguiu gerar tudo:"
        );
    }

    /// Posição repetida com paredes diferentes: o 1 e o 2 estão junto à parede de cima (y = 2500),
    /// o 1 sem parede e o 2 encostado nela. A direita do 1 e a esquerda do 2 dão a mesma posição; o
    /// lugar na ordem é o do primeiro, mas o encosto que vale é o que tem parede. Depois de duas
    /// batidas (a do meio), o 3 fica com a parede do 2.
    #[test]
    fn proximo_lado_na_posicao_repetida_leva_a_parede_do_encosto_que_tem() {
        let c = catalogo();
        let mut s = sala();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m3 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let topo = s
            .projeto()
            .paredes()
            .iter()
            .find(|(_, w)| w.inicio.y == 2500.0 && w.fim.y == 2500.0)
            .map(|(id, _)| id)
            .expect("a parede de cima");
        // Rotação identidade: o fundo do móvel está em +Y, então a posição fica 2500 − profundidade.
        let profundidade = s.parametros_do_movel(m1).unwrap().profundidade.mm();
        let y = 2500.0 - profundidade;
        pousar_com_parede(&mut s, m1, 0.0, y, None);
        pousar_com_parede(&mut s, m2, 1600.0, y, Some(topo));
        pousar(&mut s, m3, 1200.0);
        let ordem: Vec<Transformacao> = s.encostos_ao_lado(m3).iter().map(|e| e.posicao).collect();
        let mut distintas: Vec<Transformacao> = Vec::new();
        for pos in &ordem {
            if !distintas.iter().any(|d| mesma_posicao(d, pos)) {
                distintas.push(*pos);
            }
        }
        assert_eq!(ordem.len(), 4, "{} encostos", ordem.len());
        assert_eq!(distintas.len(), 3, "{} posições", distintas.len());
        for _ in 0..2 {
            let p = montar(&s, &c, m3).unwrap();
            let acao = p.acoes[botao_ao_lado(&p, "Próximo lado").acao].clone();
            executar(&mut s, &c, m3, &acao).unwrap();
        }
        let no_meio = s.projeto().obter(m3).unwrap();
        assert!(
            mesma_posicao(&no_meio.posicao, &distintas[1]),
            "{:?}",
            no_meio.posicao.translacao
        );
        assert_eq!(no_meio.encostado_em, Some(topo));
    }

    /// O 3 já está na posição repetida (x = 800, o espaço exato entre o 1 e o 2) e encostado na
    /// parede de cima, que é a do 2. "Encostar no móvel ao lado" não pode tirar essa parede: o
    /// preferido pode ser o encosto do 1, que não tem parede; na mesma posição, vale o do 2.
    #[test]
    fn encostar_na_posicao_repetida_nao_tira_a_parede_de_quem_ja_esta_la() {
        let c = catalogo();
        let mut s = sala();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let m3 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
            .unwrap();
        let topo = s
            .projeto()
            .paredes()
            .iter()
            .find(|(_, w)| w.inicio.y == 2500.0 && w.fim.y == 2500.0)
            .map(|(id, _)| id)
            .expect("a parede de cima");
        // Rotação identidade: o fundo do móvel está em +Y, então a posição fica 2500 − profundidade.
        let profundidade = s.parametros_do_movel(m1).unwrap().profundidade.mm();
        let y = 2500.0 - profundidade;
        pousar_com_parede(&mut s, m1, 0.0, y, None);
        pousar_com_parede(&mut s, m2, 1600.0, y, Some(topo));
        pousar_com_parede(&mut s, m3, 800.0, y, Some(topo));
        let passos = s.historico().passos_desfazer();
        let p = montar(&s, &c, m3).unwrap();
        let acao = p.acoes[botao_ao_lado(&p, "Encostar no móvel ao lado").acao].clone();
        executar(&mut s, &c, m3, &acao).unwrap();
        assert_eq!(
            s.historico().passos_desfazer(),
            passos,
            "não pode criar passo de desfazer"
        );
        let depois = s.projeto().obter(m3).unwrap();
        assert_eq!(depois.encostado_em, Some(topo));
        assert_eq!(x_do(&s, m3), 800.0);
    }

    /// A linha "Móvel ao lado" vem depois de "Canto de parede", com um botão por linha.
    #[test]
    fn a_linha_movel_ao_lado_vem_depois_do_canto_com_um_botao_por_linha() {
        let c = catalogo();
        let mut s = sala();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "POSIÇÃO").unwrap();
        let canto = secao
            .linhas
            .iter()
            .position(|l| l.titulo == "Canto de parede")
            .unwrap();
        let ao_lado = secao
            .linhas
            .iter()
            .position(|l| l.titulo == "Móvel ao lado")
            .unwrap();
        assert!(canto < ao_lado);
        let linhas = &secao.linhas[ao_lado..ao_lado + 2];
        for l in linhas {
            assert_eq!(l.por_linha, 1);
            assert_eq!(l.botoes.len(), 1);
        }
        assert_eq!(linhas[1].titulo, "");
    }

    /// Uma sala 3000 × 2500 com paredes de 150 (eixos na face de dentro), num ambiente só.
    fn sala() -> Sessao {
        use modelo::{Ambiente, Fase, LadoReferencia, Parede, PontoPlanta, Projeto};
        let mut p = Projeto::novo("Sala");
        p.transacao("Sala", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let trechos = [
                ((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
                ((3000.0, 0.0), (3000.0, 2500.0), LadoReferencia::Esquerdo),
                ((3000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
                ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
            ];
            for (a, b, lado) in trechos {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok(())
        })
        .unwrap();
        Sessao::com_projeto(p)
    }

    /// O botão pelo texto dentro da seção CANTO (o primeiro que tiver o texto).
    fn botao_do_canto<'a>(p: &'a Painel, texto: &str) -> &'a BotaoTela {
        let secao = p
            .secoes
            .iter()
            .find(|s| s.titulo == "CANTO")
            .expect("sem CANTO");
        secao
            .linhas
            .iter()
            .flat_map(|l| l.botoes.iter())
            .find(|b| b.texto == texto)
            .unwrap_or_else(|| panic!("sem botão {texto:?} no CANTO"))
    }

    #[test]
    fn o_canto_so_aparece_com_mais_de_um_trecho_e_vem_antes_da_juncao() {
        let (s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        assert!(p.secoes.iter().all(|s| s.titulo != "CANTO"));
        let (s, m, c) = {
            let mut s = Sessao::nova();
            let c = catalogo();
            let m = s
                .inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
                .unwrap();
            (s, m, c)
        };
        let p = montar(&s, &c, m).unwrap();
        let ordem: Vec<&str> = p.secoes.iter().map(|s| s.titulo.as_str()).collect();
        let canto = ordem.iter().position(|t| *t == "CANTO").expect("sem CANTO");
        assert_eq!(ordem[canto + 1], "POSIÇÃO", "{ordem:?}");
        assert!(canto < ordem.iter().position(|t| *t == "JUNÇÃO DA CAIXA").unwrap());
    }

    #[test]
    fn no_l_a_virada_e_quem_passa_sao_botoes_e_o_detalhe_diz_o_estado() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        let titulo = &secao.linhas[0];
        assert_eq!(titulo.titulo, "Canto A–B");
        assert_eq!(
            titulo.detalhe,
            "cego · passa A · vira à direita · régua 50 mm"
        );
        assert!(botao_do_canto(&p, "Direita").ativo);
        assert!(!botao_do_canto(&p, "Esquerda").ativo);
        assert!(botao_do_canto(&p, "Passa A").ativo);
        assert!(!botao_do_canto(&p, "Passa B").ativo);
        // Trocar a virada pelo botão: um passo, e o detalhe passa a dizer a esquerda.
        let b = botao_do_canto(&p, "Esquerda").clone();
        clicar(&mut s, &c, m, &p, &b);
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        assert!(secao.linhas[0].detalhe.contains("vira à esquerda"));
        assert!(botao_do_canto(&p, "Esquerda").ativo);
    }

    #[test]
    fn diagonal_aparece_so_no_l_e_no_diagonal_nao_ha_campo_de_regua() {
        let c = catalogo();
        let tem_diagonal = |p: &Painel| {
            p.secoes
                .iter()
                .filter(|s| s.titulo == "CANTO")
                .flat_map(|s| s.linhas.iter())
                .flat_map(|l| l.botoes.iter())
                .any(|b| b.texto == "Diagonal")
        };
        // No L (dois trechos e um canto) o botão existe.
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
            .unwrap();
        assert!(tem_diagonal(&montar(&s, &c, m).unwrap()));
        // No U não.
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::RoupeiroEmU), &c)
            .unwrap();
        assert!(!tem_diagonal(&montar(&s, &c, m).unwrap()));

        // O balcão de canto com porta em L (aberto, com coluna): o clique em "Diagonal" troca o
        // tipo do canto. O diagonal não tem régua nem coluna, então o campo some.
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::BalcaoDeCantoPortaEmL), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        assert!(secao.linhas.iter().any(|l| l.titulo == "Coluna"));
        let b = botao_do_canto(&p, "Diagonal").clone();
        // O diagonal deixa pendência do ângulo, da união e da ligação: não é o `clicar` (que quer
        // zero). O motor tem de gerar a porta girada fora de 90° (o canto diagonal de verdade, e
        // não o aberto de antes), e a pendência de a porta não usar dobradiça de ligação.
        let pendencias = executar(&mut s, &c, m, &p.acoes[b.acao]).unwrap();
        assert!(
            pendencias
                .iter()
                .any(|t| t.contains("a porta do canto diagonal não usa dobradiça de ligação")),
            "{pendencias:?}"
        );
        let girada = s.projeto().chapas_do_movel(m).any(|(_, ch)| {
            ch.papel == modelo::Papel::Porta
                && (0..3).any(|j| {
                    let (c, s) = (ch.posicao.rotacao[0][j], ch.posicao.rotacao[1][j]);
                    let n = c.hypot(s);
                    n > 1e-9 && c.abs().min(s.abs()) > 1e-9 * n
                })
        });
        assert!(
            girada,
            "sem porta girada fora de 90°: o motor caiu no aberto"
        );
        let tipo = s
            .projeto()
            .obter(m)
            .unwrap()
            .receita
            .as_ref()
            .unwrap()
            .cantos[0]
            .tipo;
        assert_eq!(tipo, TipoDeCanto::Diagonal);
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        assert!(
            secao.linhas[0].detalhe.starts_with("diagonal · "),
            "{}",
            secao.linhas[0].detalhe
        );
        assert!(
            secao
                .linhas
                .iter()
                .all(|l| l.titulo != "Régua" && l.titulo != "Coluna"),
            "no diagonal não há campo de régua"
        );
    }

    #[test]
    fn no_u_o_tipo_de_um_canto_nao_mexe_no_outro() {
        // Os dois cantos do roupeiro em U nascem abertos. "Cego" no primeiro troca só o primeiro.
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::RoupeiroEmU), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let b = botao_do_canto(&p, "Cego").clone();
        clicar(&mut s, &c, m, &p, &b);
        let cantos = &s
            .projeto()
            .obter(m)
            .unwrap()
            .receita
            .as_ref()
            .unwrap()
            .cantos;
        assert_eq!(cantos[0].tipo, TipoDeCanto::Cego);
        assert_eq!(cantos[1].tipo, TipoDeCanto::Aberto);
    }

    #[test]
    fn no_u_ha_inverter_lados_e_o_meio_passa_sem_botao_de_quem_passa() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::RoupeiroEmU), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        let textos: Vec<&str> = secao
            .linhas
            .iter()
            .flat_map(|l| l.botoes.iter())
            .map(|b| b.texto.as_str())
            .collect();
        assert_eq!(
            textos.iter().filter(|t| **t == "Inverter lados").count(),
            1,
            "{textos:?}"
        );
        assert!(
            !textos.iter().any(|t| t.starts_with("Passa ")),
            "{textos:?}"
        );
        assert!(
            !textos.contains(&"Esquerda") && !textos.contains(&"Direita"),
            "{textos:?}"
        );
        assert!(secao.linhas[0].detalhe.contains("passa B, o do meio"));
        // Inverter os lados troca as duas viradas, e o meio é espelhado sem pendência.
        let b = botao_do_canto(&p, "Inverter lados").clone();
        clicar(&mut s, &c, m, &p, &b);
        let cantos = s
            .projeto()
            .obter(m)
            .unwrap()
            .receita
            .as_ref()
            .unwrap()
            .cantos
            .clone();
        assert_eq!(cantos[0].virada, modelo::Lado::Direita);
        assert_eq!(cantos[1].virada, modelo::Lado::Esquerda);
    }

    #[test]
    fn o_aberto_e_o_cego_trocam_o_tipo_do_canto_e_o_detalhe_diz_o_tipo() {
        // O roupeiro em L nasce aberto (tampo inteiro, sem pendência nos dois tipos).
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::RoupeiroEmL), &c)
            .unwrap();
        let detalhe = |p: &Painel| {
            let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
            secao.linhas[0].detalhe.clone()
        };
        let p = montar(&s, &c, m).unwrap();
        assert_eq!(
            detalhe(&p),
            "aberto · passa A · vira à direita · coluna 50 mm"
        );
        let aberto = botao_do_canto(&p, "Aberto");
        assert!(aberto.habilitado && aberto.ativo);
        assert!(!botao_do_canto(&p, "Cego").ativo);
        // Cego: o detalhe volta a mostrar a régua.
        let b = botao_do_canto(&p, "Cego").clone();
        clicar(&mut s, &c, m, &p, &b);
        let p = montar(&s, &c, m).unwrap();
        assert!(
            detalhe(&p).starts_with("cego · passa A · vira à direita · régua "),
            "{}",
            detalhe(&p)
        );
        assert!(botao_do_canto(&p, "Cego").ativo);
        // A régua gravada e o valor que o campo do cego mostra, antes de ir ao aberto (C3).
        let regua_do_canto = |s: &Sessao| {
            s.projeto()
                .obter(m)
                .unwrap()
                .receita
                .as_ref()
                .unwrap()
                .cantos[0]
                .regua
        };
        let campo_da_regua = |p: &Painel| {
            p.secoes
                .iter()
                .find(|s| s.titulo == "CANTO")
                .unwrap()
                .linhas
                .iter()
                .find(|l| l.titulo == "Régua")
                .and_then(|l| l.campo.as_ref())
                .map(|c| c.1.clone())
        };
        let regua_antes = regua_do_canto(&s);
        let campo_antes = campo_da_regua(&p);
        assert!(campo_antes.is_some(), "no cego, o campo da régua");
        let tem_coluna = p
            .secoes
            .iter()
            .find(|s| s.titulo == "CANTO")
            .unwrap()
            .linhas
            .iter()
            .any(|l| l.titulo == "Coluna");
        assert!(!tem_coluna, "no cego não há linha Coluna");
        // De volta ao aberto, pelo botão "Aberto" (que antes vinha apagado). No aberto a linha é
        // "Coluna" (sem "Régua"), com o detalhe de 0 a 300; no cego é "Régua".
        let b = botao_do_canto(&p, "Aberto").clone();
        clicar(&mut s, &c, m, &p, &b);
        let p = montar(&s, &c, m).unwrap();
        assert_eq!(
            detalhe(&p),
            "aberto · passa A · vira à direita · coluna 50 mm"
        );
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        assert!(
            !secao.linhas.iter().any(|l| l.titulo == "Régua"),
            "no canto aberto a linha é Coluna, não Régua"
        );
        let coluna = secao
            .linhas
            .iter()
            .find(|l| l.titulo == "Coluna")
            .expect("no canto aberto, o campo da coluna");
        assert_eq!(coluna.detalhe, "mm, de 0 a 300 (0 = sem coluna)");
        let b = botao_do_canto(&p, "Cego").clone();
        clicar(&mut s, &c, m, &p, &b);
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "CANTO").unwrap();
        let regua = secao
            .linhas
            .iter()
            .find(|l| l.titulo == "Régua")
            .expect("no canto cego, o campo da régua");
        assert_eq!(regua.detalhe, "mm, de 0 a 300 (0 = sem régua)");
        // A ida e a volta ao aberto não mexem na régua gravada nem no valor do campo.
        assert_eq!(regua_do_canto(&s), regua_antes, "a régua gravada não mudou");
        assert_eq!(
            campo_da_regua(&p),
            campo_antes,
            "o campo mostra o mesmo valor"
        );
    }

    #[test]
    fn a_regua_pelo_campo_troca_so_a_regua_e_recusa_fora_da_faixa() {
        let (mut s, m, c) = com_balcao_em_l();
        let p = montar(&s, &c, m).unwrap();
        let campo = p
            .secoes
            .iter()
            .flat_map(|s| s.linhas.iter())
            .find_map(|l| l.campo.as_ref())
            .expect("campo da régua");
        assert_eq!(campo.1, "50");
        let acao = p.acoes[campo.0].clone();
        executar_campo(&mut s, &c, m, &acao, "80").unwrap();
        let r = s
            .projeto()
            .obter(m)
            .unwrap()
            .receita
            .as_ref()
            .unwrap()
            .clone();
        assert_eq!(r.cantos[0].regua, Medida::de_mm(80.0).unwrap());
        assert_eq!(
            r.cantos[0].virada,
            modelo::Lado::Direita,
            "a virada não muda"
        );
        // Zero vale (sem régua); 301 é recusado pela sessão, com a faixa na frase.
        executar_campo(&mut s, &c, m, &acao, "0").unwrap();
        let erro = executar_campo(&mut s, &c, m, &acao, "301").unwrap_err();
        assert!(erro.contains("300"), "{erro}");
    }

    #[test]
    fn a_coluna_pelo_campo_no_aberto_grava_a_regua_e_a_peca() {
        // No roupeiro em L (aberto), o campo "Coluna" grava a régua do canto e a peça de régua
        // tem essa largura; com zero, não há peça.
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::RoupeiroEmL), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let campo = p
            .secoes
            .iter()
            .find(|s| s.titulo == "CANTO")
            .unwrap()
            .linhas
            .iter()
            .find(|l| l.titulo == "Coluna")
            .and_then(|l| l.campo.as_ref())
            .expect("campo da coluna")
            .clone();
        let acao = p.acoes[campo.0].clone();
        executar_campo(&mut s, &c, m, &acao, "80").unwrap();
        let receita = s
            .projeto()
            .obter(m)
            .unwrap()
            .receita
            .as_ref()
            .unwrap()
            .clone();
        assert_eq!(receita.cantos[0].regua, Medida::de_mm(80.0).unwrap());
        let reguas: Vec<f64> = s
            .projeto()
            .chapas_do_movel(m)
            .filter(|(_, ch)| ch.papel == modelo::Papel::Regua)
            .map(|(_, ch)| ch.largura.mm())
            .collect();
        assert_eq!(reguas.len(), 1, "{reguas:?}");
        assert!((reguas[0] - 80.0).abs() < 0.05, "{reguas:?}");
        executar_campo(&mut s, &c, m, &acao, "0").unwrap();
        let sem_peca = s
            .projeto()
            .chapas_do_movel(m)
            .filter(|(_, ch)| ch.papel == modelo::Papel::Regua)
            .count();
        assert_eq!(sem_peca, 0, "com zero não há peça de coluna");
    }

    #[test]
    fn a_posicao_sem_paredes_deixa_os_botoes_desativados_e_com_a_frase() {
        let (s, m, c) = com_balcao_em_l();
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "POSIÇÃO").unwrap();
        assert_eq!(
            secao.linhas[0].detalhe,
            "o ambiente não tem cantos de parede"
        );
        for texto in ["Encaixar no canto", "Próximo canto"] {
            let b = secao
                .linhas
                .iter()
                .flat_map(|l| l.botoes.iter())
                .find(|b| b.texto == texto)
                .unwrap();
            assert!(!b.habilitado, "{texto}");
        }
    }

    #[test]
    fn encaixar_no_canto_move_o_movel_e_o_proximo_anda_pelos_encaixes() {
        let mut s = sala();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let secao = p.secoes.iter().find(|s| s.titulo == "POSIÇÃO").unwrap();
        let encaixar = secao
            .linhas
            .iter()
            .flat_map(|l| l.botoes.iter())
            .find(|b| b.texto == "Encaixar no canto")
            .unwrap();
        assert!(encaixar.habilitado);
        let antes = s.projeto().obter(m).unwrap().posicao;
        clicar(&mut s, &c, m, &p, encaixar);
        assert_ne!(s.projeto().obter(m).unwrap().posicao, antes);
        // Depois de encaixar, "Próximo canto" leva para o seguinte na ordem fixa dos cantos.
        let p = montar(&s, &c, m).unwrap();
        let lista = s.encaixes_no_canto(m);
        let mut em_ordem = lista.clone();
        em_ordem.sort_by_key(|e| e.ordem);
        let atual = em_ordem
            .iter()
            .position(|e| mesma_posicao(&e.posicao, &s.projeto().obter(m).unwrap().posicao))
            .unwrap();
        let seguinte = &em_ordem[(atual + 1) % em_ordem.len()];
        let no_proximo =
            p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", "Próximo canto").acao].clone();
        assert_eq!(
            no_proximo,
            Acao::EncaixarNoCanto {
                fundo: seguinte.parede_do_fundo,
                lado: seguinte.parede_do_lado
            }
        );
    }

    /// A escolha do "Encaixar no canto" não depende do projeto: em 20 salas novas (ids novos), o
    /// botão leva sempre à mesma posição, a do canto da parede de cima com o móvel em (100, 1900).
    #[test]
    fn encaixar_no_canto_leva_sempre_a_mesma_posicao_em_salas_novas() {
        let c = catalogo();
        let mut primeira: Option<Transformacao> = None;
        for _ in 0..20 {
            let mut s = sala();
            let m = s
                .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
                .unwrap();
            pousar_com_parede(&mut s, m, 100.0, 1900.0, None);
            let p = montar(&s, &c, m).unwrap();
            let acao =
                p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", "Encaixar no canto").acao].clone();
            executar(&mut s, &c, m, &acao).unwrap();
            let posicao = s.projeto().obter(m).unwrap().posicao;
            match &primeira {
                None => primeira = Some(posicao),
                Some(antes) => assert!(mesma_posicao(antes, &posicao), "{antes:?} e {posicao:?}"),
            }
        }
        let posicao = primeira.expect("ao menos uma sala");
        assert!(
            posicao.translacao[0].abs() < 1e-6 && (posicao.translacao[1] - 1940.0).abs() < 1e-6,
            "{:?}",
            posicao.translacao
        );
    }

    /// Apertar "Encaixar no canto" duas vezes, com um balcão de 400 de largura (mais estreito que o
    /// fundo), deixa o móvel no mesmo lugar na segunda vez: o encaixe que já está feito é o primeiro.
    #[test]
    fn encaixar_no_canto_duas_vezes_com_balcao_estreito_deixa_o_mesmo_lugar() {
        let c = catalogo();
        let mut s = sala();
        let m = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 400.0), &c)
            .unwrap();
        pousar_com_parede(&mut s, m, 100.0, 1900.0, None);
        let tocar = |s: &mut Sessao| {
            let p = montar(s, &c, m).unwrap();
            let acao =
                p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", "Encaixar no canto").acao].clone();
            executar(s, &c, m, &acao).unwrap();
            s.projeto().obter(m).unwrap().posicao
        };
        let primeira = tocar(&mut s);
        let segunda = tocar(&mut s);
        assert!(
            mesma_posicao(&primeira, &segunda),
            "{:?} e depois {:?}",
            primeira.translacao,
            segunda.translacao
        );
    }

    /// Um balcão de 800 encaixado no canto de baixo, depois alargado para 1200: "Encaixar no canto" de
    /// novo não gira o móvel, e ele fica dentro da sala, de x = 0 a 1200.
    #[test]
    fn encaixar_no_canto_de_novo_depois_de_alargar_nao_gira_o_balcao() {
        let c = catalogo();
        let mut s = sala();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
            .unwrap();
        let tocar = |s: &mut Sessao| {
            let p = montar(s, &c, m).unwrap();
            let acao =
                p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", "Encaixar no canto").acao].clone();
            executar(s, &c, m, &acao).unwrap();
            s.projeto().obter(m).unwrap().posicao
        };
        tocar(&mut s);
        let antes = s.projeto().obter(m).unwrap().posicao;
        s.editar_movel(
            m,
            EdicaoDoMovel::Dimensoes {
                trecho: 0,
                largura: Some(Medida::de_mm(1200.0).unwrap()),
                altura: None,
                profundidade: None,
            },
        )
        .unwrap();
        let depois = tocar(&mut s);
        let mesma_rotacao = antes
            .rotacao
            .iter()
            .flatten()
            .zip(depois.rotacao.iter().flatten())
            .all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(
            mesma_rotacao,
            "a rotação mudou: {:?} e depois {:?}",
            antes.rotacao, depois.rotacao
        );
        assert!(
            (depois.translacao[0] - 1200.0).abs() < 1e-6
                && (depois.translacao[1] - 560.0).abs() < 1e-6,
            "{:?}",
            depois.translacao
        );
    }

    /// A sala de `sala` com uma divisória de (1500, 2500) a (1500, 1000), de 150 de espessura.
    fn sala_com_divisoria() -> Sessao {
        use modelo::{Fase, LadoReferencia, Parede, PontoPlanta};
        let base = sala();
        let mut p = base.projeto().clone();
        let ambiente = p
            .paredes()
            .iter()
            .next()
            .map(|(_, w)| w.ambiente)
            .expect("a sala tem parede");
        p.transacao("Divisória", |tx| {
            tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(1500.0, 2500.0),
                fim: PontoPlanta::novo(1500.0, 1000.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Esquerdo,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            Ok(())
        })
        .unwrap();
        Sessao::com_projeto(p)
    }

    /// Pelo botão: o balcão de 1400 em (0, 1940) cruza a divisória de (1500, 2500) a (1500, 1000).
    /// "Encaixar no canto" devolve "atravessa uma parede" e deixa o móvel no canto de cima, onde já está.
    #[test]
    fn encaixar_no_canto_pelo_botao_avisa_a_divisoria_que_o_balcao_cruza() {
        let mut s = sala_com_divisoria();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1400.0), &c)
            .unwrap();
        pousar_com_parede(&mut s, m, 0.0, 1940.0, None);
        let p = montar(&s, &c, m).unwrap();
        let acao =
            p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", "Encaixar no canto").acao].clone();
        let avisos = executar(&mut s, &c, m, &acao).unwrap();
        assert_eq!(avisos, vec!["atravessa uma parede".to_string()]);
        let posicao = s.projeto().obter(m).unwrap().posicao;
        assert!(
            mesma_posicao(&posicao, &Transformacao::translacao(0.0, 1940.0, 0.0)),
            "{:?}",
            posicao.translacao
        );
    }

    /// O balcão recém-inserido, sem mover, vai ao canto da parede de baixo com o fundo nela: em 20
    /// salas novas, "Encaixar no canto" grava o encosto na parede de baixo.
    #[test]
    fn encaixar_no_canto_do_recem_inserido_vai_a_parede_de_baixo_em_salas_novas() {
        for _ in 0..20 {
            let mut s = sala();
            let c = catalogo();
            let m = s
                .inserir_movel_de_partida(&pedido_de(PontoDePartida::Balcao), &c)
                .unwrap();
            let baixo = s
                .projeto()
                .paredes()
                .iter()
                .find(|(_, w)| w.inicio.y == 0.0 && w.fim.y == 0.0)
                .map(|(id, _)| id)
                .expect("a parede de baixo");
            let p = montar(&s, &c, m).unwrap();
            let acao =
                p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", "Encaixar no canto").acao].clone();
            executar(&mut s, &c, m, &acao).unwrap();
            assert_eq!(
                s.projeto().obter(m).unwrap().encostado_em,
                Some(baixo),
                "o recém-inserido devia ir à parede de baixo"
            );
        }
    }

    /// Apertar "Próximo canto" 2·n vezes (n = encaixes) visita os n encaixes, sempre na mesma
    /// ordem: a volta fecha em n. Antes, a lista se reordenava pela posição e o móvel ia e vinha
    /// entre dois cantos.
    #[test]
    fn proximo_canto_visita_todos_os_encaixes_na_mesma_ordem() {
        for partida in [
            PontoDePartida::Balcao,
            PontoDePartida::BalcaoEmL,
            PontoDePartida::RoupeiroEmU,
        ] {
            let mut s = sala();
            let c = catalogo();
            let m = s.inserir_movel_de_partida(&pedido_de(partida), &c).unwrap();
            // O painel aperta o botão pela ação dele: os avisos do encaixe não são pendências.
            let tocar = |s: &mut Sessao, texto: &str| {
                let p = montar(s, &c, m).unwrap();
                let acao = p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", texto).acao].clone();
                executar(s, &c, m, &acao).unwrap();
            };
            tocar(&mut s, "Encaixar no canto");
            let n = s.encaixes_no_canto(m).len();
            assert!(n >= 2, "{partida:?}: {n} encaixes");
            let mut visitados = Vec::new();
            for _ in 0..2 * n {
                tocar(&mut s, "Próximo canto");
                visitados.push(s.projeto().obter(m).unwrap().posicao);
            }
            let mut distintos: Vec<_> = Vec::new();
            for pos in &visitados[..n] {
                if !distintos.iter().any(|d| mesma_posicao(d, pos)) {
                    distintos.push(*pos);
                }
            }
            assert_eq!(
                distintos.len(),
                n,
                "{partida:?} não visitou os {n} encaixes"
            );
            for i in 0..n {
                assert!(
                    mesma_posicao(&visitados[i], &visitados[i + n]),
                    "{partida:?}: a volta não fecha no passo {i}"
                );
            }
        }
    }

    /// No nicho exato (o móvel tem a largura do vão entre as duas paredes laterais), o canto
    /// esquerdo e o direito dão a mesma posição. O "Próximo" tem de visitar todas as posições
    /// distintas e dar a volta (B1 da segunda revisão).
    #[test]
    fn proximo_no_nicho_exato_visita_todas_as_posicoes_e_da_a_volta() {
        for (partida, largura) in [
            (PontoDePartida::RoupeiroEmU, 1800.0),
            (PontoDePartida::Balcao, 800.0),
        ] {
            let mut s = nicho(largura);
            let c = catalogo();
            let m = s.inserir_movel_de_partida(&pedido_de(partida), &c).unwrap();
            let tocar = |s: &mut Sessao, texto: &str| {
                let p = montar(s, &c, m).unwrap();
                let acao = p.acoes[botao(&p, "POSIÇÃO", "Canto de parede", texto).acao].clone();
                let pendencias = executar(s, &c, m, &acao).unwrap();
                assert!(pendencias.is_empty(), "{partida:?}: {pendencias:?}");
            };
            tocar(&mut s, "Encaixar no canto");
            let n = s.encaixes_no_canto(m).len();
            let mut distintas: Vec<Transformacao> = Vec::new();
            for e in s.encaixes_no_canto(m) {
                if !distintas.iter().any(|d| mesma_posicao(d, &e.posicao)) {
                    distintas.push(e.posicao);
                }
            }
            let d = distintas.len();
            assert!(d >= 2 && d < n, "{partida:?}: {n} encaixes, {d} posições");
            let mut visitados = Vec::new();
            for _ in 0..2 * d {
                tocar(&mut s, "Próximo canto");
                visitados.push(s.projeto().obter(m).unwrap().posicao);
            }
            for pos in &visitados[..d] {
                assert!(
                    distintas.iter().any(|x| mesma_posicao(x, pos)),
                    "{partida:?}: posição fora dos encaixes"
                );
            }
            for i in 0..d {
                assert!(
                    distintas.iter().any(|x| mesma_posicao(x, &visitados[i])),
                    "{partida:?}: passo {i}"
                );
                assert!(
                    !visitados[..d]
                        .iter()
                        .enumerate()
                        .any(|(j, v)| j != i && mesma_posicao(v, &visitados[i])),
                    "{partida:?} repete a posição no passo {i}"
                );
                assert!(
                    mesma_posicao(&visitados[i], &visitados[i + d]),
                    "{partida:?}: a volta não fecha no passo {i}"
                );
            }
        }
    }

    /// Uma sala de nicho: três paredes (fundo em y = 0 e as laterais em x = 0 e x = `largura`),
    /// com os eixos na face de dentro, como em [`sala`].
    fn nicho(largura: f64) -> Sessao {
        use modelo::{Ambiente, Fase, LadoReferencia, Parede, PontoPlanta, Projeto};
        let mut p = Projeto::novo("Nicho");
        p.transacao("Nicho", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let trechos = [
                ((0.0, 0.0), (largura, 0.0), LadoReferencia::Esquerdo),
                ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
                ((largura, 0.0), (largura, 2500.0), LadoReferencia::Esquerdo),
            ];
            for (a, b, lado) in trechos {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok(())
        })
        .unwrap();
        Sessao::com_projeto(p)
    }

    /// "Cego" já ativo não faz passo de desfazer vazio (menor 2 da revisão).
    #[test]
    fn botao_de_canto_ja_no_valor_nao_faz_passo_vazio() {
        let (mut s, m, c) = com_balcao_em_l();
        let passos = s.historico().passos_desfazer();
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao_do_canto(&p, "Cego"));
        assert_eq!(s.historico().passos_desfazer(), passos);
    }

    /// Um balcão em L no ambiente com as paredes da sala (o encaixe está disponível).
    fn com_balcao_em_l() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
        let mut s = Sessao::nova();
        let c = catalogo();
        let m = s
            .inserir_movel_de_partida(&pedido_de(PontoDePartida::BalcaoEmL), &c)
            .unwrap();
        (s, m, c)
    }

    fn pedido_de(partida: PontoDePartida) -> PedidoDeInsercao {
        let mut p = pedido();
        p.partida = partida;
        p
    }

    /// A linha "Vãos largos" é a primeira de VÃOS: o detalhe conta os vãos e o botão só habilita
    /// com algum (F2c-3, §3).
    #[test]
    fn vaos_largos_primeira_linha_de_vaos_e_botao_so_com_vao_largo() {
        let (s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        let vaos = p.secoes.iter().find(|s| s.titulo == "VÃOS").unwrap();
        assert_eq!(vaos.linhas[0].titulo, "Vãos largos");
        assert_eq!(vaos.linhas[0].detalhe, "nenhum vão largo");
        let b = botao(&p, "VÃOS", "Vãos largos", "Dividir vãos largos");
        assert!(!b.habilitado);
    }

    #[test]
    fn dividir_vaos_largos_pelo_painel_habilita_conta_e_desabilita_depois() {
        let mut s = Sessao::nova();
        let c = catalogo();
        let mut ped = pedido_de(PontoDePartida::Balcao);
        ped.larguras = [Some(Medida::de_mm(1800.0).unwrap()), None, None];
        let m = s.inserir_movel_de_partida(&ped, &c).unwrap();
        let p = montar(&s, &c, m).unwrap();
        let linha =
            |p: &Painel| p.secoes.iter().find(|s| s.titulo == "VÃOS").unwrap().linhas[0].clone();
        assert_eq!(linha(&p).detalhe, "1 vão largo");
        let b = botao(&p, "VÃOS", "Vãos largos", "Dividir vãos largos");
        assert!(b.habilitado);
        clicar(&mut s, &c, m, &p, b);

        let depois = montar(&s, &c, m).unwrap();
        assert_eq!(linha(&depois).detalhe, "nenhum vão largo");
        let b = botao(&depois, "VÃOS", "Vãos largos", "Dividir vãos largos");
        assert!(!b.habilitado);
    }

    #[test]
    fn arremate_fica_abaixo_do_tamponamento_e_os_campos_mudam_o_modelo() {
        use modelo::{LadoDoArremate, Medida};
        let c = catalogo();
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Balcao), &c)
            .unwrap();
        let p = montar(&s, &c, m).unwrap();
        let titulos: Vec<&str> = p.secoes.iter().map(|s| s.titulo.as_str()).collect();
        let posicao = |t: &str| titulos.iter().position(|x| *x == t);
        assert!(posicao("ARREMATE") > posicao("TAMPONAMENTO"), "{titulos:?}");

        // Marcar o esquerdo: aparecem a folga do lado, a sobra e o retorno (vazios = o padrão).
        let b = botao(&p, "ARREMATE", "Arremate", "Esq.").clone();
        clicar(&mut s, &c, m, &p, &b);
        let p = montar(&s, &c, m).unwrap();
        let campo = |p: &Painel, titulo: &str| {
            p.secoes
                .iter()
                .flat_map(|s| s.linhas.iter())
                .find(|l| l.titulo == titulo)
                .and_then(|l| l.campo.clone())
                .unwrap_or_else(|| panic!("campo {titulo}"))
        };
        let folga = campo(&p, "Folga Esq. (mm)");
        assert_eq!(folga.1, "30");
        executar_campo(&mut s, &c, m, &p.acoes[folga.0], "40").unwrap();
        let sobra = campo(&p, "Sobra (mm)");
        assert_eq!(sobra.1, "");
        executar_campo(&mut s, &c, m, &p.acoes[sobra.0], "25").unwrap();
        let retorno = campo(&p, "Retorno (mm)");
        assert_eq!(retorno.1, "");
        executar_campo(&mut s, &c, m, &p.acoes[retorno.0], "0").unwrap();

        let arremate = |s: &Sessao| {
            s.projeto()
                .obter(m)
                .unwrap()
                .receita
                .as_ref()
                .unwrap()
                .trechos[0]
                .acabamentos
                .arremate_do_lado(LadoDoArremate::Esquerdo)
                .unwrap()
        };
        let a = arremate(&s);
        assert_eq!(a.folga, Medida::de_mm(40.0).unwrap());
        assert_eq!(a.sobra, Some(Medida::de_mm(25.0).unwrap()));
        assert_eq!(a.retorno, Some(Medida::ZERO), "0 = sem retorno");

        // Campo vazio volta ao padrão: sem sobra no modelo (o padrão é 10 mm).
        let p = montar(&s, &c, m).unwrap();
        let sobra = campo(&p, "Sobra (mm)");
        assert_eq!(sobra.1, "25");
        executar_campo(&mut s, &c, m, &p.acoes[sobra.0], "").unwrap();
        assert_eq!(arremate(&s).sobra, None);
    }

    /// A folga do superior do trecho A (`None` se não está marcado).
    fn folga_do_superior(s: &Sessao, m: Id<Movel>) -> Option<Medida> {
        s.projeto().obter(m)?.receita.as_ref()?.trechos[0]
            .acabamentos
            .arremate_do_lado(LadoDoArremate::Superior)
            .map(|a| a.folga)
    }

    /// O botão "Usar a do ambiente" do painel (está na linha abaixo da folga do superior).
    fn botao_do_ambiente(p: &Painel) -> &BotaoTela {
        p.secoes
            .iter()
            .filter(|s| s.titulo == "ARREMATE")
            .flat_map(|s| &s.linhas)
            .flat_map(|l| &l.botoes)
            .find(|b| b.texto.starts_with("Usar a do ambiente"))
            .expect("botão do ambiente no arremate do superior")
    }

    /// O balcão com o pé-direito dado e o topo a 2620 mm do piso (a base do balcão a 1800).
    fn balcao_com_pe_direito(pe_direito: f64) -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
        let c = catalogo();
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Balcao), &c)
            .unwrap();
        let ambiente = s.projeto().obter(m).unwrap().ambiente;
        let mut projeto = s.projeto().clone();
        projeto
            .transacao("pé-direito e altura do balcão", |tx| {
                tx.alterar(ambiente, |a| a.pe_direito = pe_direito)?;
                tx.alterar(m, |movel| movel.posicao.translacao[2] = 1800.0)
            })
            .expect("a transação de teste é aceita");
        (Sessao::com_projeto(projeto), m, c)
    }

    #[test]
    fn usar_a_do_ambiente_aplica_a_folga_do_superior_e_o_desfazer_volta() {
        // Pé-direito 2700 e topo a 820 mm acima da posição (1800): a sugestão é 80 mm.
        let (mut s, m, c) = balcao_com_pe_direito(2700.0);
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "ARREMATE", "Arremate", "Sup."));
        assert_eq!(folga_do_superior(&s, m), Medida::de_mm(30.0));

        let p = montar(&s, &c, m).unwrap();
        let b = botao_do_ambiente(&p);
        assert!(b.habilitado, "{b:?}");
        assert_eq!(b.texto, "Usar a do ambiente (80 mm)");
        clicar(&mut s, &c, m, &p, b);
        assert_eq!(folga_do_superior(&s, m), Medida::de_mm(80.0));
        let p = montar(&s, &c, m).unwrap();
        let folga = p
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .find(|l| l.titulo == "Folga Sup. (mm)")
            .and_then(|l| l.campo.clone())
            .expect("campo da folga do superior");
        assert_eq!(folga.1, "80");

        // Um passo de desfazer: a folga volta a de 30 mm (o Sup. continua marcado).
        assert!(s.desfazer().is_some());
        assert_eq!(folga_do_superior(&s, m), Medida::de_mm(30.0));
    }

    #[test]
    fn usar_a_do_ambiente_fica_apagado_com_motivo_sem_sugestao() {
        // Pé-direito zero: o ambiente não dá sugestão, e o botão sai apagado com o motivo.
        let (mut s, m, c) = balcao_com_pe_direito(0.0);
        let p = montar(&s, &c, m).unwrap();
        clicar(&mut s, &c, m, &p, botao(&p, "ARREMATE", "Arremate", "Sup."));
        let p = montar(&s, &c, m).unwrap();
        let b = botao_do_ambiente(&p);
        assert!(!b.habilitado);
        assert_eq!(b.texto, "Usar a do ambiente");
        let linha = p
            .secoes
            .iter()
            .flat_map(|s| &s.linhas)
            .find(|l| l.botoes.iter().any(|x| x.acao == b.acao))
            .expect("a linha do botão");
        assert_eq!(
            linha.detalhe,
            "sem sugestão: pé-direito, forro ou prumo do móvel"
        );
        // Se o clique chegar ao Rust, ele recusa e não muda a folga.
        let antes = folga_do_superior(&s, m);
        assert!(executar(&mut s, &c, m, &p.acoes[b.acao]).is_err());
        assert_eq!(folga_do_superior(&s, m), antes);
    }

    #[test]
    fn usar_a_do_ambiente_com_superior_recusado_mostra_o_motivo() {
        // Com o superior recusado a linha não tem sugestão: o motivo curto e o botão apagado.
        let (s, m, _) = balcao_com_pe_direito(2700.0);
        let mut acoes = Construtor { acoes: Vec::new() };
        let linha = linha_da_folga_do_ambiente(&mut acoes, &s, m, 0, false);
        assert_eq!(linha.detalhe, "superior recusado neste trecho");
        assert!(!linha.botoes[0].habilitado);
        assert_eq!(linha.botoes[0].texto, "Usar a do ambiente");
    }

    #[test]
    fn painel_mostra_avisos_das_ferragens_3d_do_movel_e_fica_vazio_em_movel_sadio() {
        let c = catalogo();
        let mut s = Sessao::com_projeto(modelo::Projeto::novo("Avisos ferragens 3D"));
        let mut p1 = pedido_do_ponto(PontoDePartida::BalcaoDePia);
        p1.nome = Some("Balcão sem furos".into());
        let movel_com_aviso = s.inserir_movel_de_partida(&p1, &c).expect("insere m1");

        let mut p2 = pedido_do_ponto(PontoDePartida::BalcaoDePia);
        p2.nome = Some("Balcão sadio".into());
        let movel_sadio = s.inserir_movel_de_partida(&p2, &c).expect("insere m2");

        // Remove os furos das ferragens só do primeiro móvel: gera aviso no 3D para ele.
        let mut projeto = s.projeto().clone();
        let chapas: Vec<_> = projeto
            .chapas_do_movel(movel_com_aviso)
            .map(|(id, _)| id)
            .collect();
        projeto
            .transacao("remover furos", |tx| {
                for ch in chapas {
                    tx.alterar(ch, |c| {
                        c.usinagens
                            .retain(|u| !matches!(u.origem(), modelo::OrigemUsinagem::Ferragem(_)));
                    })?;
                }
                Ok(())
            })
            .expect("remove furos");

        let mut s = Sessao::com_projeto(projeto);
        let _ = s.cena_da_obra();

        let painel_aviso = montar(&s, &c, movel_com_aviso).expect("painel com aviso");
        assert!(!painel_aviso.avisos_ferragens.is_empty());
        assert!(painel_aviso.avisos_ferragens_texto.contains("ferragens 3D"));
        assert!(
            painel_aviso
                .avisos_ferragens
                .iter()
                .all(|a| a.contains("Balcão sem furos"))
        );

        let painel_sadio = montar(&s, &c, movel_sadio).expect("painel sadio");
        assert!(painel_sadio.avisos_ferragens.is_empty());
        assert!(painel_sadio.avisos_ferragens_texto.is_empty());

        assert!(s.resumo_avisos_ferragens_3d().contains("ferragens 3D"));
    }

    /// Um projeto com os ambientes dados e um móvel livre (só chapas soltas, sem receita) no
    /// primeiro. Devolve a sessão, o móvel e os ambientes na ordem dada.
    fn sessao_com_movel_livre(ambientes: &[&str]) -> (Sessao, Id<Movel>, Vec<Id<Ambiente>>) {
        let mut projeto = Projeto::novo("Teste");
        let ((movel, ids), _) = projeto
            .transacao("Montar", |tx| {
                let mut ids = Vec::new();
                for (ordem, nome) in ambientes.iter().enumerate() {
                    ids.push(tx.inserir(Ambiente {
                        codigo: 0,
                        nome: (*nome).into(),
                        pe_direito: 2700.0,
                        ordem: ordem as _,
                        nivel: None,
                        etiquetas: vec![],
                    }));
                }
                let movel = tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente: ids[0],
                    nome: "Livre".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
                Ok((movel, ids))
            })
            .unwrap();
        (Sessao::com_projeto(projeto), movel, ids)
    }

    /// Móvel livre: o painel existe, sem medidas, com só a seção AMBIENTE. Com um ambiente só, o
    /// botão aparece mas não habilita.
    #[test]
    fn movel_livre_mostra_so_o_ambiente_sem_medidas() {
        let (s, m, _) = sessao_com_movel_livre(&["Cozinha"]);
        let p = montar(&s, &catalogo(), m).expect("móvel livre tem painel");
        assert!(p.sem_medidas);
        assert_eq!(p.secoes.len(), 1);
        assert_eq!(p.secoes[0].titulo, "AMBIENTE");
        let atual = botao(&p, "AMBIENTE", "Ambiente", "Cozinha");
        assert!(atual.ativo && !atual.habilitado);
    }

    /// Móvel livre com dois ambientes: o outro botão habilita, e apertá-lo muda o ambiente
    /// num passo só de desfazer.
    #[test]
    fn movel_livre_troca_de_ambiente_com_dois_ambientes() {
        let (mut s, m, ids) = sessao_com_movel_livre(&["Cozinha", "Quarto"]);
        let c = catalogo();
        let p = montar(&s, &c, m).unwrap();
        let quarto = botao(&p, "AMBIENTE", "Ambiente", "Quarto");
        assert!(quarto.habilitado && !quarto.ativo);
        let acao = p.acoes[quarto.acao].clone();
        assert_eq!(acao, Acao::MudarAmbiente { ambiente: ids[1] });
        executar(&mut s, &c, m, &acao).unwrap();
        assert_eq!(s.projeto().obter(m).unwrap().ambiente, ids[1]);
        let depois = montar(&s, &c, m).unwrap();
        assert!(botao(&depois, "AMBIENTE", "Ambiente", "Quarto").ativo);
        assert!(s.desfazer().is_some());
        assert_eq!(s.projeto().obter(m).unwrap().ambiente, ids[0]);
    }

    /// Móvel com caixa: a seção AMBIENTE vem antes das outras e o painel mostra as medidas.
    #[test]
    fn movel_com_caixa_tem_a_secao_ambiente_antes_do_canto() {
        let (s, m, c) = com_balcao();
        let p = montar(&s, &c, m).unwrap();
        assert!(!p.sem_medidas);
        assert_eq!(p.secoes[0].titulo, "AMBIENTE");
        let linha = &p.secoes[0].linhas[0];
        assert_eq!(linha.titulo, "Ambiente");
        // Só há um ambiente no projeto da sessão nova: nada habilita.
        assert!(linha.botoes.iter().all(|b| !b.habilitado));
    }

    #[test]
    fn o_painel_diz_em_frase_o_que_falta_no_movel() {
        // O móvel do Windows completo: nada falta, e a frase fica vazia.
        let (s, m, c) = com_balcao();
        assert_eq!(montar(&s, &c, m).unwrap().falta, "");

        // Sem minifix: falta só ele, com a frase no singular.
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(
                &PedidoDeInsercao {
                    minifix: None,
                    ..pedido()
                },
                &c,
            )
            .unwrap();
        assert_eq!(montar(&s, &c, m).unwrap().falta, "Falta escolher: minifix.");

        // Sem minifix nem cavilha: os dois, ligados por "e".
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(
                &PedidoDeInsercao {
                    minifix: None,
                    cavilha: None,
                    ..pedido()
                },
                &c,
            )
            .unwrap();
        assert_eq!(
            montar(&s, &c, m).unwrap().falta,
            "Falta escolher: minifix e cavilha."
        );

        // O móvel do iPad (chapas provisórias e sem ferragem): vários, com vírgulas e o "e".
        let mut s = Sessao::nova();
        let c_ipad = CatalogoDaEmpresa {
            materiais: vec![
                chapa(modelo::CODIGO_A_DEFINIR, "A definir 18 mm", 18),
                chapa(modelo::CODIGO_A_DEFINIR_FUNDO, "A definir 6 mm", 6),
            ],
            ..CatalogoDaEmpresa::default()
        };
        let m = s
            .inserir_movel_de_partida(
                &PedidoDeInsercao {
                    partida: PontoDePartida::Balcao,
                    material_caixa: modelo::CODIGO_A_DEFINIR.into(),
                    material_fundo: modelo::CODIGO_A_DEFINIR_FUNDO.into(),
                    material_frente: modelo::CODIGO_A_DEFINIR.into(),
                    fita_caixa: None,
                    fita_frente: None,
                    minifix: None,
                    cavilha: None,
                    parafuso: None,
                    suporte_prateleira: None,
                    dobradica: None,
                    puxador: None,
                    pistao: None,
                    trilho: None,
                    roldanas: None,
                    ligacao: None,
                    ferragem_de_canto: None,
                    corredica: None,
                    ..pedido()
                },
                &c_ipad,
            )
            .unwrap();
        assert_eq!(
            montar(&s, &c_ipad, m).unwrap().falta,
            "Falta escolher: chapa da caixa, chapa do fundo, chapa da frente, minifix, cavilha e suporte de prateleira."
        );
    }
}
