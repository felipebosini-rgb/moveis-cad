//! Desenho do puxador: a peça que sai da frente, do lado de fora, presa pelos furos.
//!
//! Os furos (um ou dois) estão na face principal da frente e passam por ela. A **face externa**
//! é a face larga (principal ou verso) cuja normal aponta para "fora" da frente: a direção da
//! frente do **trecho** da própria chapa, levada ao móvel pela receita. Sem receita ou chave
//! (móvel livre), vale a reserva: a face que aponta para longe do centro da caixa das outras
//! chapas do móvel; empate, ou móvel sem outra chapa, vale a principal.
//!
//! Perfis (`forma.perfil`; o padrão é barra com dois furos e botão com um):
//!
//! - `Barra`: dois pés cilíndricos da face externa até `afastamento` (padrão 30), e a barra
//!   cilíndrica de `comprimento` (padrão entre-furos + 32) centrada entre os furos, na altura do
//!   afastamento;
//! - `Alca`: igual, com a barra de `comprimento` (padrão entre-furos + seção), pontas nos pés;
//! - `Concha`: caixa rasa de `comprimento` (padrão entre-furos + 40) × 30 × 8 sobre a face,
//!   centrada nos furos;
//! - `Botao`: um pé e um disco (raio 15, altura 8) no afastamento (padrão 25).
//!
//! A seção (`forma.secao`, padrão 12) é o diâmetro da barra e dos pés.

use modelo::{Face, FerragemAplicada, FormaFerragem, Id, PerfilPuxador};

use super::peca::{Furo, Peca};
use super::primitivas::{
    Triangulo, Vetor, caixa_orientada, cilindro, cruz, escala, norma, produto, soma, subtrai,
    unitario,
};
use super::{Desenho, Detalhe, medida_util, ou_padrao};

const AFASTAMENTO_BARRA_MM: f64 = 30.0;
const AFASTAMENTO_BOTAO_MM: f64 = 25.0;
const SECAO_PADRAO_MM: f64 = 12.0;
const EXTRA_DA_BARRA_MM: f64 = 32.0;
const EXTRA_DA_CONCHA_MM: f64 = 40.0;
const LARGURA_DA_CONCHA_MM: f64 = 30.0;
const PROFUNDIDADE_DA_CONCHA_MM: f64 = 8.0;
const RAIO_DO_DISCO_MM: f64 = 15.0;
const ALTURA_DO_DISCO_MM: f64 = 8.0;

/// Desenha o puxador. `pecas[0]` é a frente dos furos. `para_fora` é a direção "para fora" da
/// frente no sistema do móvel (`None` se o móvel é livre, sem receita); `caixa_das_outras` é a
/// caixa das outras chapas do móvel (sem as da própria ferragem), para a reserva da face externa.
pub(crate) fn desenhar(
    forma: &FormaFerragem,
    pecas: &[Peca],
    para_fora: Option<Vetor>,
    caixa_das_outras: Option<(Vetor, Vetor)>,
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let segmentos = detalhe.segmentos();
    let Some(frente) = pecas.first() else {
        return Err("o puxador precisa da chapa da frente".to_owned());
    };
    let furos = frente.furos(id);
    if furos.is_empty() {
        return Err("a frente não tem os furos do puxador".to_owned());
    }
    if furos.len() > 2 {
        return Err("o puxador tem mais de dois furos (a regra aceita um ou dois)".to_owned());
    }

    let face_externa = face_externa(frente, para_fora, caixa_das_outras);
    let normal = frente.saida_movel(face_externa);

    // Bocas na face externa: o furo passa pela peça, então a boca do outro lado tem o mesmo
    // (x, y) no sistema da chapa e a outra coordenada de profundidade.
    let espessura = frente.dims[2];
    let bocas: Vec<Vetor> = furos
        .iter()
        .map(|f: &Furo| {
            let p = frente.ponto_local(f.face, f.x, f.y, 0.0);
            let z = if face_externa == Face::Principal {
                espessura
            } else {
                0.0
            };
            frente.para_movel([p[0], p[1], z])
        })
        .collect();

    let (dois_furos, centro, eixo_x) = match bocas.as_slice() {
        [um] => (false, *um, frente.vetor_movel([1.0, 0.0, 0.0])),
        [a, b, ..] => {
            let eixo = unitario(subtrai(*b, *a))
                .ok_or_else(|| "os dois furos do puxador estão no mesmo ponto".to_owned())?;
            (true, escala(soma(*a, *b), 0.5), eixo)
        }
        [] => return Err("a frente não tem os furos do puxador".to_owned()),
    };
    let entre_furos = if dois_furos {
        norma(subtrai(bocas[1], bocas[0]))
    } else {
        0.0
    };

    let perfil = forma.perfil.unwrap_or(if dois_furos {
        PerfilPuxador::Barra
    } else {
        PerfilPuxador::Botao
    });
    let afastamento = medida_util(
        "o afastamento do puxador",
        ou_padrao(
            forma.afastamento,
            if perfil == PerfilPuxador::Botao {
                AFASTAMENTO_BOTAO_MM
            } else {
                AFASTAMENTO_BARRA_MM
            },
        ),
    )?;
    let secao = medida_util(
        "a seção do puxador",
        ou_padrao(forma.secao, SECAO_PADRAO_MM),
    )?;
    let raio_da_barra = secao / 2.0;

    let triangulos: Vec<Triangulo> = match perfil {
        PerfilPuxador::Botao => {
            // O pé sai da boca e o disco fica no afastamento.
            let mut t = cilindro(centro, normal, raio_da_barra, afastamento, segmentos);
            t.extend(cilindro(
                soma(centro, escala(normal, afastamento)),
                normal,
                RAIO_DO_DISCO_MM,
                ALTURA_DO_DISCO_MM,
                segmentos,
            ));
            t
        }
        PerfilPuxador::Barra | PerfilPuxador::Alca => {
            let padrao = if perfil == PerfilPuxador::Barra {
                entre_furos + EXTRA_DA_BARRA_MM
            } else {
                entre_furos + secao
            };
            let comprimento = medida_util(
                "o comprimento do puxador",
                ou_padrao(forma.comprimento, padrao),
            )?;
            let mut t = Vec::with_capacity(216);
            for boca in &bocas {
                t.extend(cilindro(
                    *boca,
                    normal,
                    raio_da_barra,
                    afastamento,
                    segmentos,
                ));
            }
            let no_afastamento = soma(centro, escala(normal, afastamento));
            let inicio = subtrai(no_afastamento, escala(eixo_x, comprimento / 2.0));
            t.extend(cilindro(
                inicio,
                eixo_x,
                raio_da_barra,
                comprimento,
                segmentos,
            ));
            t
        }
        PerfilPuxador::Concha => {
            let comprimento = medida_util(
                "o comprimento do puxador",
                ou_padrao(forma.comprimento, entre_furos + EXTRA_DA_CONCHA_MM),
            )?;
            let eixo_v = unitario(cruz(normal, eixo_x))
                .ok_or_else(|| "a frente não é perpendicular ao puxador".to_owned())?;
            let origem = subtrai(
                subtrai(centro, escala(eixo_x, comprimento / 2.0)),
                escala(eixo_v, LARGURA_DA_CONCHA_MM / 2.0),
            );
            caixa_orientada(
                origem,
                eixo_x,
                eixo_v,
                normal,
                [comprimento, LARGURA_DA_CONCHA_MM, PROFUNDIDADE_DA_CONCHA_MM],
            )
        }
    };

    // Pode sair até o afastamento e a seção para fora da face (folga extra da caixa).
    Ok(Desenho {
        triangulos,
        folga_para_fora: Some((normal, afastamento + secao + 5.0)),
        avisos: Vec::new(),
    })
}

/// A face externa da frente: a face larga cuja normal tem produto escalar não negativo com
/// `para_fora` (a direção do trecho da própria chapa). Sem ela (móvel livre), a reserva: a que
/// aponta para longe do centro da caixa das outras chapas do móvel, e a principal se não há
/// outras (ou se empatam).
fn face_externa(
    frente: &Peca,
    para_fora: Option<Vetor>,
    caixa_das_outras: Option<(Vetor, Vetor)>,
) -> Face {
    if let Some(fora) = para_fora {
        return if produto(frente.saida_movel(Face::Principal), fora) >= 0.0 {
            Face::Principal
        } else {
            Face::Verso
        };
    }
    let Some((min_outras, max_outras)) = caixa_das_outras else {
        return Face::Principal;
    };
    let (min_frente, max_frente) = frente.caixa_movel();
    let centro_frente = escala(soma(min_frente, max_frente), 0.5);
    let centro_outras = escala(soma(min_outras, max_outras), 0.5);
    let sentido = produto(
        frente.saida_movel(Face::Principal),
        subtrai(centro_frente, centro_outras),
    );
    if sentido >= 0.0 {
        Face::Principal
    } else {
        Face::Verso
    }
}
