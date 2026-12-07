//! A vista nomeada do projeto virando documentos: o gerado do modelo atual e o desenho livre
//! do usuário (com as cotas ligadas a objetos religadas ao modelo).

use modelo::{
    DefinicaoDeVista, DirecaoCardeal, Documento2D, EscopoDaVista, Id, LadoDoOlhar, Parede,
    PontoPlanta, Projeto, TipoDaVista,
};

use crate::exibicao::{Exibicao, OpcoesExibicao};
use crate::vistas::{
    AvisoDaVista, CodigoDeAviso, Escopo, LimitesDaVista, Olhar, ParametrosVista, ProjecaoDaVista,
    Vista, gerar_corte, gerar_detalhe_do_movel, gerar_elevacao, gerar_planta,
    preparar_desenho_da_vista, religar_cotas,
};

/// Como se resolveu a vista.
#[derive(Clone, Debug, PartialEq)]
pub enum EstadoDaVista {
    /// Gerada (pode ter avisos de objetos que ficaram de fora).
    Pronta,
    /// Não há o que mostrar: a vista foi apagada, ou o alvo dela (parede, móvel, ambiente, nível)
    /// não existe mais, ou a definição não pode ser gerada. A janela mostra só a borda; o motivo
    /// está aqui, em português.
    Indisponivel(String),
}

/// O que uma vista nomeada mostra no papel, em coordenadas dela (mm do modelo). Fica no cache.
#[derive(Clone, Debug)]
pub struct VistaDaPrancha {
    /// A definição de que saiu (o cache confere com a atual).
    pub definicao: Option<DefinicaoDeVista>,
    pub estado: EstadoDaVista,
    /// As linhas geradas do modelo (nunca gravadas). Vazio se a vista está indisponível.
    pub gerada: Documento2D,
    /// O desenho livre da vista, já na convenção da escala dela e com as cotas ligadas a
    /// objetos levadas para onde os objetos estão **agora**. `None` se a vista não tem desenho
    /// livre ou está indisponível (sem a vista as anotações ficariam soltas no ar).
    pub livre: Option<Documento2D>,
    /// Avisos da geração e da religação das cotas.
    pub avisos: Vec<AvisoDaVista>,
    /// As primitivas da vista (o gerado e, por cima, o desenho livre), em mm do modelo, prontas
    /// para a janela só posicionar. A tolerância das curvas é a das opções em mm **de papel**
    /// levada ao modelo pela escala. Vazia se a vista está indisponível.
    pub exibicao: Exibicao,
    pub paredes: usize,
    pub aberturas: usize,
    pub moveis: usize,
    pub cotas: usize,
}

impl VistaDaPrancha {
    fn indisponivel(definicao: Option<DefinicaoDeVista>, motivo: impl Into<String>) -> Self {
        VistaDaPrancha {
            definicao,
            estado: EstadoDaVista::Indisponivel(motivo.into()),
            gerada: Documento2D::novo(),
            livre: None,
            avisos: Vec::new(),
            exibicao: Exibicao::nova(),
            paredes: 0,
            aberturas: 0,
            moveis: 0,
            cotas: 0,
        }
    }
}

fn escopo(e: EscopoDaVista) -> Escopo {
    match e {
        EscopoDaVista::Ambiente { ambiente } => Escopo::Ambiente(ambiente),
        EscopoDaVista::Nivel { nivel } => Escopo::Nivel(nivel),
    }
}

fn olhar(l: LadoDoOlhar) -> Olhar {
    match l {
        LadoDoOlhar::ParaEsquerda => Olhar::ParaEsquerda,
        LadoDoOlhar::ParaDireita => Olhar::ParaDireita,
    }
}

/// O vetor da direção cardeal no desenho (Norte = +Y).
fn vetor(d: DirecaoCardeal) -> (f64, f64) {
    match d {
        DirecaoCardeal::Norte => (0.0, 1.0),
        DirecaoCardeal::Sul => (0.0, -1.0),
        DirecaoCardeal::Leste => (1.0, 0.0),
        DirecaoCardeal::Oeste => (-1.0, 0.0),
    }
}

/// Qual `Olhar` dá a elevação "olhando para" a direção: o observador olha para o lado esquerdo
/// do eixo da parede (a normal à esquerda `+n`) ou para o direito. `None` se a parede não tem
/// comprimento ou é paralela à direção (o observador olharia ao longo dela). É a regra do
/// seletor de vista da aba Planta.
pub fn olhar_da_elevacao(
    inicio: PontoPlanta,
    fim: PontoPlanta,
    para: DirecaoCardeal,
) -> Option<Olhar> {
    let (dx, dy) = (fim.x - inicio.x, fim.y - inicio.y);
    let c = dx.hypot(dy);
    if !(c.is_finite() && c > 0.0) {
        return None;
    }
    let (nx, ny) = (-dy / c, dx / c);
    let (vx, vy) = vetor(para);
    let d = nx * vx + ny * vy;
    if d.abs() < 1e-6 {
        None
    } else if d > 0.0 {
        Some(Olhar::ParaEsquerda)
    } else {
        Some(Olhar::ParaDireita)
    }
}

fn vazia(aviso: AvisoDaVista) -> Vista {
    Vista {
        documento: Documento2D::novo(),
        avisos: vec![aviso],
        paredes: 0,
        aberturas: 0,
        moveis: 0,
        cotas: 0,
    }
}

/// Gera a vista da definição: o documento gerado, os avisos e a projeção (a que a religação das
/// cotas ligadas usa).
fn gerar(
    projeto: &Projeto,
    definicao: &DefinicaoDeVista,
    parametros: &ParametrosVista,
) -> (Vista, ProjecaoDaVista) {
    match definicao.tipo {
        TipoDaVista::Planta { escopo: e } => (
            gerar_planta(projeto, escopo(e), parametros),
            ProjecaoDaVista::Planta,
        ),
        TipoDaVista::Elevacao {
            parede,
            olhando_para,
        } => elevacao(projeto, parede, olhando_para, parametros),
        TipoDaVista::Corte {
            escopo: e,
            de,
            ate,
            olhar: lado,
        } => (
            gerar_corte(projeto, escopo(e), de, ate, olhar(lado), parametros),
            ProjecaoDaVista::Corte {
                de,
                ate,
                olhar: olhar(lado),
            },
        ),
        TipoDaVista::Detalhe { movel } => (
            gerar_detalhe_do_movel(projeto, movel, parametros),
            ProjecaoDaVista::Detalhe,
        ),
    }
}

fn elevacao(
    projeto: &Projeto,
    parede: Id<Parede>,
    para: DirecaoCardeal,
    parametros: &ParametrosVista,
) -> (Vista, ProjecaoDaVista) {
    let Some(p) = projeto.obter(parede) else {
        // O gerador dá a vista vazia com o aviso `ObjetoInexistente`.
        return (
            gerar_elevacao(projeto, parede, Olhar::ParaEsquerda, parametros),
            ProjecaoDaVista::Elevacao {
                parede,
                olhar: Olhar::ParaEsquerda,
            },
        );
    };
    match olhar_da_elevacao(p.inicio, p.fim, para) {
        Some(o) => (
            gerar_elevacao(projeto, parede, o, parametros),
            ProjecaoDaVista::Elevacao { parede, olhar: o },
        ),
        None => (
            vazia(AvisoDaVista {
                codigo: CodigoDeAviso::VistaInvalida,
                objeto: None,
                mensagem: format!(
                    "A parede é paralela à direção {para:?} (ou não tem comprimento): a elevação \
                     por esse lado não existe."
                ),
            }),
            ProjecaoDaVista::Elevacao {
                parede,
                olhar: Olhar::ParaEsquerda,
            },
        ),
    }
}

/// Gera a vista `id` do projeto atual: o documento gerado na escala dela, o desenho livre na
/// convenção da escala e com as cotas ligadas a objetos religadas. Nunca entra em pânico: vista
/// que não existe, alvo que sumiu e definição que não gera dão [`EstadoDaVista::Indisponivel`].
pub fn gerar_vista(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
    opcoes: &OpcoesExibicao,
) -> VistaDaPrancha {
    let Some(definicao) = projeto.obter(id) else {
        return VistaDaPrancha::indisponivel(None, "A vista não existe (foi apagada).");
    };
    let denominador = definicao.escala.denominador();
    let parametros = ParametrosVista {
        escala: definicao.escala.como_f64(),
        limites,
        ..ParametrosVista::default()
    };
    let (vista, projecao) = gerar(projeto, definicao, &parametros);
    // O alvo sumiu (ou a definição não gera): sem a vista, o desenho livre ficaria solto no ar.
    let motivo = vista
        .avisos
        .iter()
        .find(|a| {
            matches!(
                a.codigo,
                CodigoDeAviso::ObjetoInexistente | CodigoDeAviso::VistaInvalida
            )
        })
        .map(|a| a.mensagem.clone());
    let mut avisos = vista.avisos;
    let mut livre = None;
    if motivo.is_none()
        && let Some((_, desenho)) = projeto.vista().desenho_da_vista(id)
    {
        let mut documento = desenho.documento.clone();
        // O desenho livre lido na escala da vista (a escala pode ter mudado desde que se
        // desenhou) e com as cotas ligadas a objetos nas posições atuais do modelo.
        preparar_desenho_da_vista(&mut documento, denominador);
        avisos.extend(religar_cotas(
            projeto,
            &mut documento,
            &projecao,
            &parametros,
        ));
        crate::cotas::atualizar_cotas(&mut documento);
        livre = Some(documento);
    }
    // As primitivas, em mm do modelo: a tolerância das opções (mm de papel) vira mm do modelo.
    let mut para_o_modelo = opcoes.clone();
    para_o_modelo.tolerancia_mm *= f64::from(denominador);
    let mut exibicao = Exibicao::montar(&vista.documento, &para_o_modelo);
    if let Some(l) = &livre {
        let x = Exibicao::montar(l, &para_o_modelo);
        exibicao.primitivas.extend(x.primitivas);
        for a in x.avisos {
            exibicao.avisar(a);
        }
    }
    if motivo.is_some() {
        exibicao = Exibicao::nova();
    }
    VistaDaPrancha {
        definicao: Some(definicao.clone()),
        estado: match motivo {
            None => EstadoDaVista::Pronta,
            Some(m) => EstadoDaVista::Indisponivel(m),
        },
        gerada: vista.documento,
        livre,
        avisos,
        exibicao,
        paredes: vista.paredes,
        aberturas: vista.aberturas,
        moveis: vista.moveis,
        cotas: vista.cotas,
    }
}
