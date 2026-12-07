//! DXF ponta a ponta pelo motor real: o balcão de partida do pacote `chapas`, com a lateral à
//! vista (fita nas bordas L1, L2 e frente) e o perfil de fábrica "Fornecedor padrão".
//!
//! O rasgo do fundo do motor corre de ponta a ponta em medida final; antes da fita as pontas
//! caem na fita, fora do contorno de corte. O DXF sai com o rasgo recortado por esse contorno.

#![allow(dead_code)]

#[path = "../../chapas/tests/comum/mod.rs"]
mod cc;
mod comum;

use std::collections::BTreeSet;

use comum::leitor_dxf::ler;
use fabricacao::perfil::{FerramentaRasgo, MomentoDaUsinagem};
use fabricacao::{
    Nivel, Perfil, chave_do_aviso, exportar, pecas_do_projeto, perfis_de_fabrica, verificar,
};
use modelo::{Conferencia, ItemFerragem, Projeto, Usinagem};

const DATA: &str = "2026-12-04";

fn balcao(lateral_a_vista: bool) -> Projeto {
    let mut r =
        chapas::pontos_de_partida::balcao(&cc::materiais_partida(), &cc::ferragens_partida());
    r.trechos[0].caixa.lateral_a_vista = [lateral_a_vista, false];
    r.trechos[0].caixa.material_fita_caixa = Some(cc::id(cc::FITA));
    let mut proj = cc::projeto_com(Some(r));
    proj.transacao("conferir", |tx| {
        tx.numerar_moveis_sem_numero();
        for (i, _) in cc::itens() {
            tx.alterar(i, |it: &mut ItemFerragem| {
                it.conferido_em = Some(Conferencia {
                    data: DATA.into(),
                    por: "teste".into(),
                })
            })?;
        }
        Ok(())
    })
    .unwrap();
    chapas::recalcular_movel(
        &mut proj,
        cc::id(cc::MOVEL),
        &mut chapas::IdsSequenciais::novo(cc::INICIO_IDS),
    )
    .expect("recalcular");
    proj
}

fn perfil(momento: MomentoDaUsinagem, rasgo: FerramentaRasgo) -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.usinagem.momento = momento;
    p.usinagem.rasgo = rasgo;
    p
}

#[test]
fn lateral_a_vista_exporta_o_dxf_com_o_rasgo_do_fundo_recortado() {
    let proj = balcao(true);
    for (momento, ferramenta) in [
        (MomentoDaUsinagem::AntesDaFita, FerramentaRasgo::Serra),
        (MomentoDaUsinagem::AntesDaFita, FerramentaRasgo::Fresa),
        (MomentoDaUsinagem::DepoisDaFita, FerramentaRasgo::Serra),
    ] {
        let p = perfil(momento, ferramenta);
        let pecas = pecas_do_projeto(&proj, &p);
        // A lateral esquerda tem fita em L1 e L2 e o rasgo do fundo de ponta a ponta.
        let lateral = pecas
            .iter()
            .find(|pc| pc.numero == "A-01-01")
            .expect("lateral esquerda");
        assert!(lateral.fitas.l1.is_some() && lateral.fitas.l2.is_some());
        // O contorno desenhado: o de corte antes da fita; o final depois dela.
        let (corte_x, corte_y) = match momento {
            MomentoDaUsinagem::AntesDaFita => {
                (lateral.comprimento_corte.mm(), lateral.largura_corte.mm())
            }
            MomentoDaUsinagem::DepoisDaFita => {
                (lateral.comprimento_final.mm(), lateral.largura_final.mm())
            }
        };
        let eixo_y = lateral
            .usinagens
            .iter()
            .find_map(|u| match u {
                Usinagem::Rasgo { de, .. } => Some(de.y.mm()),
                _ => None,
            })
            .expect("rasgo do fundo");

        let v = verificar(&proj, &p, &pecas);
        let erros: Vec<String> = v
            .iter()
            .filter(|v| v.nivel == Nivel::Erro)
            .map(|v| format!("{} {}", v.codigo, v.mensagem))
            .collect();
        assert!(erros.is_empty(), "{momento:?} {ferramenta:?}: {erros:?}");
        assert!(v.iter().all(|v| v.codigo != "FB014"));
        let aceitos: BTreeSet<String> = v
            .iter()
            .filter(|v| v.nivel == Nivel::Aviso)
            .map(chave_do_aviso)
            .collect();
        let x = exportar(&proj, &p, DATA, &aceitos).expect("exporta");
        assert!(x.geradas.dxf, "{momento:?} {ferramenta:?}: {:?}", x.geradas);
        let dxfs: Vec<_> = x
            .arquivos
            .keys()
            .filter(|k| k.starts_with("dxf/"))
            .collect();
        // 10 peças, e 2 delas (A-01-04 e A-01-05) têm usinagem no verso.
        assert_eq!(dxfs.len(), 12, "{dxfs:?}");

        // O DXF da lateral: o rasgo vai de 0 ao comprimento de corte, sem passar do contorno.
        let chave = dxfs
            .iter()
            .find(|k| k.contains("A-01-01"))
            .expect("DXF da lateral");
        let d = ler(&x.arquivos[*chave]);
        let rasgos: Vec<_> = d
            .entidades
            .iter()
            .filter(|e| e.camada.starts_with("RASGO"))
            .collect();
        assert_eq!(
            rasgos.len(),
            1,
            "{momento:?} {ferramenta:?}: {:?}",
            d.camadas
        );
        let r = rasgos[0];
        match ferramenta {
            FerramentaRasgo::Serra => {
                assert_eq!(r.tipo, "LINE");
                let (x0, y0, x1, y1) = (r.num(10), r.num(20), r.num(11), r.num(21));
                assert_eq!((x0.min(x1), x0.max(x1)), (0.0, corte_x), "{r:?}");
                assert!(y0 == y1 && y0 > 0.0 && y0 < corte_y, "{r:?}");
                // Valores escritos à mão para a lateral esquerda do balcão de partida (720 x
                // 560 final, fita de 1 mm em L1, L2 e na frente). Antes da fita as pontas do
                // projeto (-1 e 719) são presas em 0 e 718, e o eixo fica em 537,8.
                if momento == MomentoDaUsinagem::AntesDaFita {
                    assert_eq!((x0.min(x1), x0.max(x1), y0), (0.0, 718.0, 537.8), "{r:?}");
                    assert_eq!(eixo_y, 537.8);
                }
            }
            FerramentaRasgo::Fresa => {
                assert_eq!(r.tipo, "POLYLINE");
                let xs: Vec<f64> = r.vertices.iter().map(|p| p.0).collect();
                let ys: Vec<f64> = r.vertices.iter().map(|p| p.1).collect();
                let (xmin, xmax) = (
                    xs.iter().cloned().fold(f64::MAX, f64::min),
                    xs.iter().cloned().fold(f64::MIN, f64::max),
                );
                assert_eq!((xmin, xmax), (0.0, corte_x), "{r:?}");
                assert!(ys.iter().all(|y| *y >= 0.0 && *y <= corte_y), "{r:?}");
            }
        }
        // Nenhuma entidade passa do contorno de corte.
        for e in &d.entidades {
            for (px, py) in &e.vertices {
                assert!(
                    *px >= 0.0 && *px <= corte_x && *py >= 0.0 && *py <= corte_y,
                    "{e:?}"
                );
            }
        }
    }
}

#[test]
fn sem_lateral_a_vista_o_balcao_continua_exportando_o_dxf() {
    let proj = balcao(false);
    let p = perfil(MomentoDaUsinagem::AntesDaFita, FerramentaRasgo::Serra);
    let pecas = pecas_do_projeto(&proj, &p);
    let v = verificar(&proj, &p, &pecas);
    assert!(
        v.iter()
            .all(|v| v.nivel != Nivel::Erro && v.codigo != "FB014")
    );
}
