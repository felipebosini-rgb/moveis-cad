//! A vista nomeada do projeto virando documentos: o gerado do modelo atual e o desenho livre
//! do usuário (com as cotas ligadas a objetos religadas ao modelo).

use std::collections::BTreeMap;

use modelo::{
    DefinicaoDeVista, DirecaoCardeal, Documento2D, Entidade2D, EscalaDaVista, EscopoDaVista,
    Forma2D, Id, LadoDoOlhar, Parede, PontoPlanta, Projeto, TipoDaVista, Uuid,
};

use crate::exibicao::{Exibicao, OpcoesExibicao};
use crate::vistas::{
    AvisoDaVista, CodigoDeAviso, Escopo, EtiquetasDeComodo, LimitesDaVista, Olhar, ParametrosVista,
    ProjecaoDaVista, Vista, gerar_cobertura, gerar_corte, gerar_detalhe_de_marcenaria,
    gerar_detalhe_do_movel, gerar_elevacao, gerar_fachada, gerar_paginacao_de_piso, gerar_planta,
    gerar_planta_de_forro, gerar_planta_do_caderno, gerar_situacao, preparar_desenho_da_vista,
    religar_cotas,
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
    /// Avisos da geração e da religação das cotas.
    pub avisos: Vec<AvisoDaVista>,
    /// As primitivas da vista (o gerado e, por cima, o desenho livre), em mm do modelo, prontas
    /// para a janela só posicionar. O documento gerado e o desenho livre de que elas saíram
    /// **não ficam aqui** (pesam muito mais que as primitivas e só a captura de pontos os usa):
    /// [`gerar_documentos_da_vista`] os gera sob demanda. A tolerância das curvas é a das opções em mm **de papel**
    /// levada ao modelo pela escala. Vazia se a vista está indisponível.
    pub exibicao: Exibicao,
    pub paredes: usize,
    pub aberturas: usize,
    pub moveis: usize,
    pub cotas: usize,
}

/// Os documentos de que uma vista da prancha é feita, para quem precisa deles (a captura de
/// pontos da futura tela da prancha): gerados sob demanda, **fora do cache**.
#[derive(Clone, Debug)]
pub struct DocumentosDaVista {
    /// As linhas geradas do modelo (nunca gravadas). Vazio se a vista está indisponível.
    pub gerada: Documento2D,
    /// O desenho livre da vista, já na convenção da escala dela e com as cotas ligadas a objetos
    /// levadas para onde os objetos estão **agora**. `None` se a vista não tem desenho livre ou
    /// está indisponível (sem a vista as anotações ficariam soltas no ar).
    pub livre: Option<Documento2D>,
    /// De qual objeto do modelo veio cada entidade da vista gerada (`Vista::origens`). Vazio quando
    /// a vista está indisponível.
    pub origens: BTreeMap<Id<Entidade2D>, Uuid>,
}

impl VistaDaPrancha {
    /// Estimativa, em bytes, da memória que a vista ocupa no cache: as primitivas (de longe o
    /// maior), os avisos e a definição. É a conta do limite por bytes do [`CacheDeVistas`]
    /// (`crate::prancha::CacheDeVistas`); ver [`Exibicao::bytes_estimados`] para o que ela deixa
    /// de fora.
    pub fn bytes_estimados(&self) -> usize {
        use std::mem::size_of;
        let estado = match &self.estado {
            EstadoDaVista::Pronta => 0,
            EstadoDaVista::Indisponivel(m) => m.capacity(),
        };
        let avisos = self.avisos.capacity() * size_of::<AvisoDaVista>()
            + self
                .avisos
                .iter()
                .map(|a| a.mensagem.capacity())
                .sum::<usize>();
        size_of::<Self>()
            + estado
            + avisos
            + self.exibicao.bytes_estimados()
            + self.definicao.as_ref().map_or(0, |d| d.nome.capacity())
    }

    fn indisponivel(definicao: Option<DefinicaoDeVista>, motivo: impl Into<String>) -> Self {
        VistaDaPrancha {
            definicao,
            estado: EstadoDaVista::Indisponivel(motivo.into()),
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
        EscopoDaVista::Predio => Escopo::Predio,
    }
}

/// Tira o contorno de quarentena (`AX-QUARENTENA`) da planta da prancha: ele fica na tela da
/// planta, mas não sai na prancha, no DXF nem no PDF entregues (especificação, M3).
fn sem_quarentena(mut vista: Vista) -> Vista {
    vista
        .documento
        .modelo
        .retain(|e| e.comuns.camada != crate::vistas::camadas::QUARENTENA);
    vista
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
        origens: Default::default(),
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
            sem_quarentena(gerar_planta(projeto, escopo(e), parametros)),
            ProjecaoDaVista::Planta,
        ),
        TipoDaVista::PlantaDoCaderno {
            escopo: e,
            conteudo,
        } => (
            sem_quarentena(gerar_planta_do_caderno(
                projeto,
                escopo(e),
                conteudo,
                parametros,
            )),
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
                predio: matches!(escopo(e), Escopo::Predio),
            },
        ),
        TipoDaVista::Detalhe { movel } => (
            gerar_detalhe_do_movel(projeto, movel, parametros),
            ProjecaoDaVista::Detalhe,
        ),
        TipoDaVista::Fachada { olhando_para } => (
            gerar_fachada(projeto, olhando_para, parametros),
            ProjecaoDaVista::Fachada { olhando_para },
        ),
        TipoDaVista::Cobertura => (
            gerar_cobertura(projeto, parametros),
            ProjecaoDaVista::Cobertura,
        ),
        TipoDaVista::Situacao => (
            gerar_situacao(projeto, parametros),
            ProjecaoDaVista::Situacao,
        ),
        TipoDaVista::PlantaDeForro { escopo: e } => (
            gerar_planta_de_forro(projeto, escopo(e), parametros),
            ProjecaoDaVista::PlantaDeForro,
        ),
        TipoDaVista::PaginacaoDePiso {
            escopo: e,
            largura_mm,
            altura_mm,
        } => (
            gerar_paginacao_de_piso(projeto, escopo(e), largura_mm, altura_mm, parametros),
            ProjecaoDaVista::PaginacaoDePiso,
        ),
        TipoDaVista::DetalheDeMarcenaria { movel, conteudo } => (
            gerar_detalhe_de_marcenaria(projeto, movel, conteudo, parametros),
            ProjecaoDaVista::DetalheDeMarcenaria { movel, conteudo },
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

/// Gera a vista `id` do projeto atual: as primitivas dela na escala dela (o gerado do modelo e,
/// por cima, o desenho livre na convenção da escala e com as cotas ligadas a objetos
/// religadas). Nunca entra em pânico: vista que não existe, alvo que sumiu, plano de corte que
/// não existe e definição que não gera dão [`EstadoDaVista::Indisponivel`].
///
/// Os documentos de que as primitivas saem não são guardados: [`gerar_documentos_da_vista`].
pub fn gerar_vista(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
    opcoes: &OpcoesExibicao,
) -> VistaDaPrancha {
    construir(projeto, id, limites, Some(opcoes), None).0
}

/// A vista `id` **com os documentos de que ela é feita** (o gerado do modelo e o desenho livre
/// religado) e os avisos da geração, sem montar as primitivas: para quem leva a vista inteira para
/// outro lugar (o DXF da prancha). Gerada de novo a cada chamada: não passa pelo cache.
pub fn gerar_vista_para_saida(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
) -> (VistaDaPrancha, DocumentosDaVista) {
    construir(projeto, id, limites, None, None)
}

/// Os documentos da vista `id` (o gerado do modelo e o desenho livre religado), como
/// [`gerar_vista`] os usou, para a captura de pontos. Gerados de novo a cada chamada: não ficam no
/// cache. Vista que não existe ou está indisponível: documentos vazios.
pub fn gerar_documentos_da_vista(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
) -> DocumentosDaVista {
    construir(projeto, id, limites, None, None).1
}

/// O estado da vista `id` e os documentos dela (como [`gerar_documentos_da_vista`]), sem montar
/// primitivas: para quem vai **editar** o desenho livre da vista e precisa saber, antes, se a
/// vista está disponível (alvo existente, definição que gera) e ter o desenho livre já religado.
pub fn estado_e_documentos_da_vista(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
) -> (EstadoDaVista, DocumentosDaVista) {
    let (vista, documentos) = construir(projeto, id, limites, None, None);
    (vista.estado, documentos)
}

/// Os documentos da vista `id` com as etiquetas de cômodo `etiquetas` (em vez das que a vista
/// leva pelas pranchas do projeto). Para o caderno medir a vista antes de criar as pranchas.
pub fn gerar_documentos_da_vista_com_etiquetas(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
    etiquetas: EtiquetasDeComodo,
) -> DocumentosDaVista {
    construir(projeto, id, limites, None, Some(etiquetas)).1
}

/// Os avisos da geração da vista `id` com as etiquetas de cômodo `etiquetas` (como
/// [`gerar_documentos_da_vista_com_etiquetas`]). O caderno os leva ao plano (R9 e S5 da 2ª revisão do
/// PR 142): a cota de vão livre que não sai e a etiqueta sem lugar não ficam só na vista.
pub fn avisos_da_vista_com_etiquetas(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
    etiquetas: EtiquetasDeComodo,
) -> Vec<AvisoDaVista> {
    construir(projeto, id, limites, None, Some(etiquetas))
        .0
        .avisos
}

/// As etiquetas de cômodo que a vista leva: as do caderno quando ela aparece numa prancha
/// gerada pelo caderno (o modo vem do carimbo dessa prancha), e as da planta comum nas demais.
pub fn etiquetas_da_vista(projeto: &Projeto, id: Id<DefinicaoDeVista>) -> EtiquetasDeComodo {
    // O detalhe de marcenaria não tem cômodo: sai sem varrer as pranchas (D8, M5b).
    if projeto
        .obter(id)
        .is_some_and(|d| matches!(d.tipo, TipoDaVista::DetalheDeMarcenaria { .. }))
    {
        return EtiquetasDeComodo::Ambiente;
    }
    for (id_pr, prancha) in projeto.pranchas().iter() {
        let Some(modo) = crate::caderno::etiquetas_da_prancha_do_caderno(prancha) else {
            continue;
        };
        let aparece = projeto
            .vista()
            .desenho_da_prancha(id_pr)
            .is_some_and(|(_, d)| {
                d.documento.folhas.iter().any(|f| {
                    f.entidades
                        .iter()
                        .any(|e| matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(id)))
                })
            });
        if aparece {
            return modo;
        }
    }
    EtiquetasDeComodo::Ambiente
}

/// Os parâmetros com que a prancha gera uma vista na escala `escala`, com os limites e as etiquetas
/// dados. É a mesma conta de [`construir`] e a do caderno dos móveis, que mede as vistas sem clonar o
/// projeto (M5b): as duas têm de dar a mesma caixa.
pub(crate) fn parametros_da_prancha(
    escala: EscalaDaVista,
    limites: LimitesDaVista,
    etiquetas: EtiquetasDeComodo,
) -> ParametrosVista {
    ParametrosVista {
        escala: escala.como_f64(),
        limites,
        // O título e a escala saem embaixo da janela, escritos pela montagem da prancha.
        titulo: false,
        etiquetas,
        // Os balões das vistas de marcenaria (M4b): só a prancha os liga.
        baloes: true,
        ..ParametrosVista::default()
    }
}

/// A geração: `opcoes` `None` pula as primitivas (só os documentos interessam). `etiquetas` `None`
/// deixa a vista levar as etiquetas das pranchas dela (ver [`etiquetas_da_vista`]).
fn construir(
    projeto: &Projeto,
    id: Id<DefinicaoDeVista>,
    limites: LimitesDaVista,
    opcoes: Option<&OpcoesExibicao>,
    etiquetas: Option<EtiquetasDeComodo>,
) -> (VistaDaPrancha, DocumentosDaVista) {
    let Some(definicao) = projeto.obter(id) else {
        return (
            VistaDaPrancha::indisponivel(None, "A vista não existe (foi apagada)."),
            DocumentosDaVista {
                gerada: Documento2D::novo(),
                livre: None,
                origens: BTreeMap::new(),
            },
        );
    };
    let denominador = definicao.escala.denominador();
    let parametros = parametros_da_prancha(
        definicao.escala,
        limites,
        etiquetas.unwrap_or_else(|| etiquetas_da_vista(projeto, id)),
    );
    let (vista, projecao) = gerar(projeto, definicao, &parametros);
    // O alvo sumiu (ou a definição não gera): sem a vista, o desenho livre ficaria solto no ar.
    let e_corte = matches!(definicao.tipo, TipoDaVista::Corte { .. });
    let motivo = vista
        .avisos
        .iter()
        .find(|a| {
            matches!(
                a.codigo,
                CodigoDeAviso::ObjetoInexistente
                    | CodigoDeAviso::VistaInvalida
                    | CodigoDeAviso::AindaNaoDisponivel
            ) || (
                // O plano de corte que não existe (dois pontos iguais, ou fora do limite): o
                // aviso sem objeto do corte. Sem a vista, as anotações ficariam soltas.
                e_corte && a.codigo == CodigoDeAviso::NumeroNaoFinito && a.objeto.is_none()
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
    let mut exibicao = Exibicao::nova();
    if let Some(opcoes) = opcoes
        && motivo.is_none()
    {
        let mut para_o_modelo = opcoes.clone();
        para_o_modelo.tolerancia_mm *= f64::from(denominador);
        exibicao = Exibicao::montar(&vista.documento, &para_o_modelo);
        if let Some(l) = &livre {
            let x = Exibicao::montar(l, &para_o_modelo);
            exibicao.primitivas.extend(x.primitivas);
            for a in x.avisos {
                exibicao.avisar(a);
            }
        }
    }
    let pronta = VistaDaPrancha {
        definicao: Some(definicao.clone()),
        estado: match motivo {
            None => EstadoDaVista::Pronta,
            Some(m) => EstadoDaVista::Indisponivel(m),
        },
        avisos,
        exibicao,
        paredes: vista.paredes,
        aberturas: vista.aberturas,
        moveis: vista.moveis,
        cotas: vista.cotas,
    };
    (
        pronta,
        DocumentosDaVista {
            gerada: vista.documento,
            livre,
            origens: vista.origens,
        },
    )
}
#[cfg(test)]
mod testes_quarentena {
    use super::*;
    use modelo::{
        Ambiente, EscalaDaVista, EscopoDaVista, ObjetoMalha, Projeto, Quarentena, Recurso,
        Transformacao,
    };

    #[test]
    fn prancha_nao_leva_o_contorno_de_quarentena_mas_a_planta_tem() {
        let mut p = Projeto::novo("Prancha M3");
        let amb = p
            .transacao("ambiente e bloco isolado", |tx| {
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2800.0,
                    nivel: None,
                    ordem: 0,
                    etiquetas: vec![],
                    codigo: 1,
                });
                let rec = tx.inserir(Recurso {
                    hash: "deadbeef00000003".into(),
                    extensao: "glb".into(),
                    nome_original: "isolado.glb".into(),
                });
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente: amb,
                    recurso: rec,
                    nome: "Bloco Isolado".into(),
                    posicao: Transformacao::identidade(),
                    dicas: None,
                    etiquetas: vec![],
                    partes_ocultas: vec![],
                    mm_por_unidade: None,
                    impressoes_das_partes: vec![],
                    quarentena: Some(Quarentena {
                        codigos: vec!["B01".into()],
                    }),
                    partes_em_quarentena: vec![],
                    impressoes_das_partes_em_quarentena: vec![],
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                Ok(amb)
            })
            .unwrap()
            .0;
        let parametros = ParametrosVista::default();
        let escopo = EscopoDaVista::Ambiente { ambiente: amb };
        let definicao = DefinicaoDeVista::nova(
            "Planta",
            EscalaDaVista::nova(50).expect("escala"),
            TipoDaVista::Planta { escopo },
        );

        let contorno = |vista: &Vista| {
            vista
                .documento
                .modelo
                .iter()
                .filter(|e| e.comuns.camada == crate::vistas::camadas::QUARENTENA)
                .count()
        };
        let na_planta = gerar_planta(&p, Escopo::Ambiente(amb), &parametros);
        assert!(
            contorno(&na_planta) > 0,
            "a planta da tela precisa do contorno"
        );

        let (na_prancha, _) = gerar(&p, &definicao, &parametros);
        assert_eq!(
            contorno(&na_prancha),
            0,
            "a prancha não leva o contorno de quarentena"
        );
    }
}
