//! Pendências completas (D7, item 9): cada uma diz o objeto, o campo, o motivo e a prancha; a marca
//! "Reconhecido do DWG" e a cobertura côncava também geram pendência; as esquadrias sem detalhe
//! (folha e folhas que o quadro precisa) também.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{Pendencia, TipoDePendencia, pendencias};
use modelo::{Agua, Cobertura, ETIQUETA_RECONHECIDO_DO_DWG, Etiqueta, Id, Parede, PontoPlanta};

#[test]
fn toda_pendencia_diz_objeto_campo_motivo_e_prancha() {
    let casa = casa_d7::montar_casa_d7();
    let pends = pendencias(&casa.projeto);
    assert!(!pends.is_empty(), "a casa-teste tem pendências");
    for p in &pends {
        assert!(p.objeto.is_some(), "sem objeto: {p:?}");
        assert!(!p.campo.is_empty(), "sem campo: {p:?}");
        assert!(!p.motivo.trim().is_empty(), "sem motivo: {p:?}");
        assert!(!p.prancha.trim().is_empty(), "sem prancha: {p:?}");
    }
    // A esquadria sem detalhe diz a prancha do quadro, e o motivo é o campo em branco do quadro.
    let folha = pends
        .iter()
        .find(|p| p.campo == "detalhe")
        .expect("esquadria sem detalhe");
    assert_eq!(folha.prancha, "Quadros");
    assert!(folha.motivo.contains("quadro"), "{folha:?}");
}

fn com_marca_dwg_na_primeira_parede(casa: &mut casa_d7::CasaD7) -> Id<Parede> {
    let parede = casa
        .projeto
        .paredes()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("a casa tem paredes");
    casa.projeto
        .transacao("marcar parede como reconhecida do DWG", |tx| {
            let marca = tx.inserir(Etiqueta {
                nome: ETIQUETA_RECONHECIDO_DO_DWG.into(),
                cor: [120, 120, 120],
                visivel: true,
            });
            tx.alterar(parede, |p: &mut modelo::Parede| p.etiquetas.push(marca))?;
            Ok(())
        })
        .expect("a marca entra");
    parede
}

fn da_marca_dwg(pends: &[Pendencia]) -> Vec<&Pendencia> {
    pends
        .iter()
        .filter(|p| p.tipo == TipoDePendencia::ValorDoPerfil && p.motivo.contains("DWG"))
        .collect()
}

#[test]
fn reconhecido_do_dwg_vira_pendencia_de_valor_nao_confirmado() {
    let mut casa = casa_d7::montar_casa_d7();
    assert!(da_marca_dwg(&pendencias(&casa.projeto)).is_empty());
    let parede = com_marca_dwg_na_primeira_parede(&mut casa);
    let pends = pendencias(&casa.projeto);
    let achadas = da_marca_dwg(&pends);
    assert_eq!(achadas.len(), 1, "{achadas:?}");
    assert_eq!(achadas[0].campo, "parede");
    assert_eq!(achadas[0].objeto.map(|o| o.id), Some(parede.uuid()));
}

#[test]
fn cobertura_concava_com_uma_agua_e_pendencia_de_conferencia() {
    let mut casa = casa_d7::montar_casa_d7();
    let cob = casa
        .projeto
        .coberturas()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("a casa tem cobertura");
    // Um L de seis vértices (côncavo) com uma só água: o caimento e o desenho pedem conferência.
    let ponto = |x: f64, y: f64| PontoPlanta::novo(x, y);
    casa.projeto
        .transacao("cobertura em L com uma água", |tx| {
            tx.alterar(cob, |c: &mut Cobertura| {
                c.contorno = vec![
                    ponto(0.0, 0.0),
                    ponto(8000.0, 0.0),
                    ponto(8000.0, 3000.0),
                    ponto(4000.0, 3000.0),
                    ponto(4000.0, 6000.0),
                    ponto(0.0, 6000.0),
                ];
                c.aguas = vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: Some(30.0),
                }];
            })?;
            Ok(())
        })
        .expect("a cobertura em L entra");
    let pends = pendencias(&casa.projeto);
    let concava: Vec<&Pendencia> = pends
        .iter()
        .filter(|p| p.campo == "contorno" && p.motivo.contains("côncavo"))
        .collect();
    assert_eq!(concava.len(), 1, "{pends:?}");
    assert_eq!(concava[0].tipo, TipoDePendencia::ItemNaoConferido);
    assert!(concava[0].prancha.contains("Planta de Cobertura"));
}
