//! Pendências completas (D7, item 9): cada uma diz o objeto, o campo, o motivo e a prancha; a cobertura
//! côncava também gera pendência. A marca "Reconhecido do DWG" é só de origem: não gera pendência nem
//! bloqueia o PDF final (decisão do Felipe, 16/12). A esquadria sem detalhe não gera pendência (P2 da
//! revisão do PR 143): a folha fica em branco no quadro, como o material.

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
    // A esquadria sem detalhe não tem pendência: a folha do quadro fica em branco (P2, R1).
    assert!(
        !pends.iter().any(|p| p.campo == "detalhe"),
        "esquadria sem detalhe não bloqueia: {pends:?}"
    );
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

#[test]
fn reconhecido_do_dwg_nao_vira_pendencia_nem_bloqueia_o_pdf() {
    let mut casa = casa_d7::montar_casa_d7();
    let antes = pendencias(&casa.projeto);
    let _parede = com_marca_dwg_na_primeira_parede(&mut casa);
    let depois = pendencias(&casa.projeto);
    assert_eq!(
        antes, depois,
        "a marca do DWG não muda a lista de pendências"
    );
    assert!(
        depois.iter().all(|p| !p.motivo.contains("DWG")),
        "nenhuma pendência fala do DWG: {depois:?}"
    );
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

#[test]
fn ponto_sem_altura_diz_o_tipo_pelo_nome_legivel_e_nao_pela_variante() {
    let casa = casa_d7::montar_casa_d7();
    let pends = pendencias(&casa.projeto);
    let alturas: Vec<&Pendencia> = pends.iter().filter(|p| p.campo == "altura").collect();
    // A coifa é TomadaAlta: a pessoa lê "Tomada alta", não o nome da variante.
    let coifa = alturas
        .iter()
        .find(|p| p.descricao.contains("(Coifa)"))
        .expect("a coifa da casa-teste está sem altura");
    assert_eq!(
        coifa.descricao,
        "Ponto Tomada alta (Coifa) está sem altura definida (A DEFINIR)."
    );
    assert!(
        alturas
            .iter()
            .all(|p| !p.descricao.contains("TomadaAlta") && !p.descricao.contains("TomadaDe")),
        "nenhuma descrição usa o nome da variante: {alturas:?}"
    );
}
