//! Religar as cotas ao projeto: depois que o projeto mudou, leva cada cota ligada a objetos às
//! posições novas (e a medida junto), e solta a ligação cujo objeto sumiu.
//!
//! É o que mantém um desenho **já gerado** (e guardado, ou aberto no editor) acompanhando o
//! modelo sem gerar a vista de novo. Gerar a vista de novo dá o mesmo resultado (os dois usam o
//! [`Avaliador`](super::avaliador::Avaliador)); a diferença é que religar mexe só nas cotas e
//! conserva o resto do desenho, inclusive o que o usuário acrescentou.

use std::collections::HashSet;

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Projeto, Vetor3D};

use super::avaliador::{Avaliador, NoDesenho, ProjecaoDaVista};
use super::construtor::rederivar_ids_dos_blocos;
use super::ids::{Ids, TipoDeVista};
use super::{AvisoDaVista, CodigoDeAviso, ParametrosVista};
use crate::edicao::completar_cota_ligada;

/// Leva as cotas do `documento` ligadas a objetos do `projeto` para onde os objetos estão
/// **agora** (na `projecao` da vista) e atualiza a medida e o desenho delas.
///
/// - Ponta cujo objeto não existe mais (ou não tem corpo, ou a referência não vale): a ligação
///   **é solta** (`objeto = None`), a ponta fica onde estava e sai um aviso [`CodigoDeAviso::LigacaoSolta`].
///   Nunca há pânico.
/// - A linha de cota acompanha as pontas mantendo a distância dela às origens (a regra da cota
///   ligada a uma entidade 2D); o texto movido à mão anda junto.
/// - Ponta cujo objeto existe mas a **projeção** não vale agora (parede da elevação inexistente,
///   corte sem comprimento, desenho de outro tipo de vista): a ligação **é mantida**, a cota não
///   mexe e sai um aviso [`CodigoDeAviso::LigacaoNaoAvaliavel`]. Uma falha passageira (a parede
///   apagada e depois desfeita) não destrói as ligações do desenho guardado.
/// - Cota sem ligação a objeto, e entidade que não é cota, ficam como estão.
/// - Na projeção de marcenaria, a cota que anda ganha as casas que a medida nova pede (o ajuste 271
///   só sobe; ver `marcenaria::ajustar_casas_ao_religar`).
///
/// A `projecao` é a da vista em que o documento foi gerado (a planta, a elevação da mesma
/// parede, o detalhe). As cotas do corte não são ligadas.
pub fn religar_cotas(
    projeto: &Projeto,
    documento: &mut Documento2D,
    projecao: &ProjecaoDaVista,
    parametros: &ParametrosVista,
) -> Vec<AvisoDaVista> {
    let mut avisos: Vec<AvisoDaVista> = Vec::new();
    let mut av = Avaliador::novo(projeto, parametros);
    let mut mudadas: HashSet<Id<Entidade2D>> = HashSet::new();
    for e in &mut documento.modelo {
        let Forma2D::Cota(c) = &mut e.forma else {
            continue;
        };
        let mut moveu = false;
        let mut novos: [Option<Vetor3D>; 2] = [None, None];
        for (ponta, novo) in novos.iter_mut().enumerate() {
            let Some(l) = c.ligacoes[ponta].objeto else {
                continue;
            };
            if c.ligacoes[ponta].entidade.is_some() {
                continue; // a entidade tem precedência: não é ligação a objeto
            }
            match av.avaliar(projecao, &l) {
                NoDesenho::Ponto(p) => {
                    let atual = if ponta == 0 { c.ponto13 } else { c.ponto14 };
                    if (atual.x - p.0).abs() > 1e-9 || (atual.y - p.1).abs() > 1e-9 {
                        *novo = Some(Vetor3D::novo(p.0, p.1, atual.z));
                        moveu = true;
                    }
                }
                NoDesenho::ProjecaoInvalida => {
                    // O problema é a projeção, não o objeto (a parede da elevação sumiu e
                    // volta ao desfazer, o desenho é de outro tipo de vista...): a ligação
                    // fica, a cota não mexe e o aviso conta.
                    avisos.push(AvisoDaVista {
                        codigo: CodigoDeAviso::LigacaoNaoAvaliavel,
                        objeto: Some(l.objeto),
                        mensagem: format!(
                            "A ponta {ponta} da cota não pôde ser religada ao objeto {} porque a \
                             projeção deste desenho não vale agora (parede da vista inexistente \
                             ou desenho de outro tipo de vista): a ligação foi mantida.",
                            l.objeto
                        ),
                    });
                }
                NoDesenho::ObjetoSumiu => {
                    c.ligacoes[ponta].objeto = None;
                    avisos.push(AvisoDaVista {
                        codigo: CodigoDeAviso::LigacaoSolta,
                        objeto: Some(l.objeto),
                        mensagem: format!(
                            "O objeto {} da cota não existe mais (ou perdeu o corpo): a ponta {} \
                             foi solta e ficou onde estava.",
                            l.objeto, ponta
                        ),
                    });
                }
            }
        }
        if !moveu {
            continue;
        }
        let n13 = novos[0].unwrap_or(c.ponto13);
        let n14 = novos[1].unwrap_or(c.ponto14);
        let (n10, n11) = completar_cota_ligada(c, n13, n14);
        c.ponto13 = n13;
        c.ponto14 = n14;
        c.ponto_definicao = n10;
        c.ponto_texto = n11;
        c.desatualizada = true;
        if matches!(projecao, ProjecaoDaVista::DetalheDeMarcenaria { .. }) {
            super::marcenaria::ajustar_casas_ao_religar(c);
        }
        mudadas.insert(e.id);
    }
    if !mudadas.is_empty() {
        let r = crate::cotas::atualizar_cotas(documento);
        for texto in r.avisos {
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::CotaNaoGerada,
                objeto: None,
                mensagem: texto,
            });
        }
        let tipo = match projecao {
            ProjecaoDaVista::Planta => TipoDeVista::Planta,
            ProjecaoDaVista::Elevacao { .. } => TipoDeVista::Elevacao,
            ProjecaoDaVista::Corte { .. } => TipoDeVista::Corte,
            ProjecaoDaVista::Detalhe => TipoDeVista::Detalhe,
            ProjecaoDaVista::Fachada { .. } => TipoDeVista::Fachada,
            ProjecaoDaVista::Cobertura => TipoDeVista::Cobertura,
            ProjecaoDaVista::Situacao => TipoDeVista::Situacao,
            ProjecaoDaVista::PlantaDeForro => TipoDeVista::PlantaDeForro,
            ProjecaoDaVista::PaginacaoDePiso => TipoDeVista::PaginacaoDePiso,
            ProjecaoDaVista::DetalheDeMarcenaria { conteudo, .. } => {
                super::marcenaria::tipo_de_vista(*conteudo)
            }
        };
        rederivar_ids_dos_blocos(documento, &mut Ids::novo(tipo), Some(&mudadas));
    }
    avisos
}
