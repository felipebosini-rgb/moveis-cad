//! Virar chapa, a preparação (V1b): lê o modelo livre do projeto e monta as linhas da janela. Só lê: nada é gravado e o
//! projeto fica como estava.

use std::sync::Arc;

use modelo::{Id, ObjetoLivre};
use modelo_livre::alvos::AlvoAresta;
use modelo_livre::placa::{PecaDoDesenho, pecas_do_desenho};
use modelo_livre::{AlvoRef, AlvosLivres, DVec3, ModeloLivre};

use super::Sessao;
use super::grupos_livres::expandir_para_operar;
use crate::importacao::LimitesDeEspessura;
use crate::virar_chapa::{Conversao, ErroVirarChapa, linha_da_peca};

impl Sessao {
    /// A conversão do modelo livre `objeto` em chapas: as linhas da janela, sem gravar nada. `alvos` é a escolha da
    /// pessoa (`None`: o desenho inteiro). Sem peça para virar chapa, `NadaEscolhido`.
    pub fn preparar_virar_chapa(
        &self,
        objeto: Id<ObjetoLivre>,
        alvos: Option<&[AlvoRef]>,
    ) -> Result<Conversao, ErroVirarChapa> {
        if self.somente_leitura {
            return Err(ErroVirarChapa::SomenteLeitura);
        }
        let dados = self
            .projeto
            .modelos_livres()
            .obter(objeto)
            .ok_or(ErroVirarChapa::Inexistente)?;
        let modelo = self
            .modelo_livre_do_projeto(objeto)
            .ok_or(ErroVirarChapa::NaoAbre)?;
        // A direção para cima no sistema do objeto: a da obra, levada pela inversa da posição do objeto.
        let cima = DVec3::from_array(dados.posicao.inversa().aplicar_vetor([0.0, 0.0, 1.0]))
            .normalize_or_zero();
        let pecas = pecas_do_desenho(&modelo, cima);
        let pecas = match alvos {
            None => pecas,
            Some(lista) => {
                let (expandida, _) = expandir_para_operar(&modelo, lista);
                // Os alvos livres só se montam quando a escolha tem aresta; o cache do objeto, se está em dia.
                let arestas: Vec<AlvoAresta> =
                    if expandida.iter().any(|a| matches!(a, AlvoRef::Aresta(_))) {
                        let alvos_livres = self
                            .alvos_em_dia(objeto)
                            .unwrap_or_else(|| Arc::new(AlvosLivres::de_modelo(&modelo)));
                        expandida
                            .iter()
                            .filter_map(|a| match a {
                                AlvoRef::Aresta(e) => alvos_livres.aresta(*e).cloned(),
                                _ => None,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                pecas
                    .into_iter()
                    .filter(|p| peca_escolhida(&modelo, &expandida, &arestas, p))
                    .collect()
            }
        };
        if pecas.is_empty() {
            return Err(ErroVirarChapa::NadaEscolhido);
        }
        let limites = LimitesDeEspessura {
            minima: self.padrao_da_empresa.limites.espessura_minima_chapa,
            maxima: self.padrao_da_empresa.limites.espessura_maxima_chapa,
        };
        let linhas = pecas
            .iter()
            .enumerate()
            .map(|(i, p)| linha_da_peca(&self.projeto, p, limites, i))
            .collect();
        Ok(Conversao::nova(objeto, dados.geometria.clone(), linhas))
    }
}

/// A peça que a escolha pega: a instância da lista; ou uma face da lista; ou uma face que usa uma aresta da lista, no
/// mesmo grupo. Vértice não conta.
fn peca_escolhida(
    modelo: &ModeloLivre,
    lista: &[AlvoRef],
    arestas: &[AlvoAresta],
    peca: &PecaDoDesenho,
) -> bool {
    if let Some(instancia) = peca.instancia {
        return lista.contains(&AlvoRef::Instancia(instancia));
    }
    peca.faces
        .iter()
        .any(|f| lista.contains(&AlvoRef::Face(*f)))
        || arestas.iter().any(|a| {
            a.grupo == peca.grupo
                && peca
                    .faces
                    .iter()
                    .any(|f| face_usa_a_aresta(modelo, *f, a.vertices))
        })
}

/// Se as duas pontas `[a, b]` são vizinhas num laço (contorno ou furo) da face.
fn face_usa_a_aresta(modelo: &ModeloLivre, face: u32, [a, b]: [u32; 2]) -> bool {
    let Some(f) = modelo.modelo().faces.get(&face) else {
        return false;
    };
    std::iter::once(&f.outer).chain(f.holes.iter()).any(|laco| {
        let n = laco.len();
        (0..n).any(|i| {
            let (x, y) = (laco[i], laco[(i + 1) % n]);
            (x == a && y == b) || (x == b && y == a)
        })
    })
}
