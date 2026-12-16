//! Correções da revisão Opus do PR 144 (tela do caderno de arquitetura). Cada achado (R1 a R15) tem
//! aqui o seu teste, que falhava antes da correção. As sondas da revisão viraram testes.

#[path = "comum/casa_d7.rs"]
mod casa_d7;
mod comum_prancha;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::{CacheDeVistas, OpcoesDaPrancha, montar_prancha};
use comum_prancha::versao;
use modelo::{Forma2D, ModeloDoCarimbo};

/// Largura e altura do bloco de arquitetura (AX-CARIMBO-ARQ), em mm de papel.
const LARGURA: f64 = 175.0;
const ALTURA: f64 = 80.0;

/// Área de sobreposição de dois retângulos `[x0, y0, x1, y1]`.
fn sobrepoe(a: [f64; 4], b: [f64; 4]) -> f64 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    w * h
}

/// R1 (BLOQUEANTE): nenhuma janela de vista nem desenho da vista entra no carimbo de arquitetura
/// (175 x 80 mm, no canto inferior direito da área útil), em nenhuma prancha da casa-teste.
#[test]
fn r1_janelas_e_desenho_ficam_fora_do_carimbo_de_arquitetura() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let p = &casa.projeto;
    let mut pranchas_com_bloco = 0;
    for id in &res.pranchas_criadas {
        let pr = p.obter(*id).unwrap();
        if !matches!(pr.carimbo.modelo, ModeloDoCarimbo::Bloco { .. }) {
            continue;
        }
        pranchas_com_bloco += 1;
        let [_, y0, x1, _] = pr.area_util();
        let carimbo = [x1 - LARGURA, y0, x1, y0 + ALTURA];
        let (_, des) = p.vista().desenho_da_prancha(*id).unwrap();
        let mut area_janelas = 0.0;
        for e in &des.documento.folhas[0].entidades {
            if let Forma2D::Janela(j) = &e.forma {
                let jr = [
                    j.centro.x - j.largura / 2.0,
                    j.centro.y - j.altura / 2.0,
                    j.centro.x + j.largura / 2.0,
                    j.centro.y + j.altura / 2.0,
                ];
                area_janelas += sobrepoe(jr, carimbo);
            }
        }
        assert!(
            area_janelas < 1.0,
            "prancha «{}»: {area_janelas:.0} mm² de janela de vista sobre o carimbo de arquitetura",
            pr.nome
        );
        // O desenho visível da vista (dentro do recorte da janela) não pode pôr ponto no carimbo.
        let montada = montar_prancha(
            p,
            *id,
            versao(1),
            &mut CacheDeVistas::novo(),
            &OpcoesDaPrancha::default(),
        )
        .unwrap();
        let mut pontos_dentro = Vec::new();
        for q in &montada.exibicao.primitivas {
            let Some(rc) = &q.recorte else { continue };
            for (x, y) in comum_prancha::pontos(q) {
                let no_recorte = x >= rc.min.x && x <= rc.max.x && y >= rc.min.y && y <= rc.max.y;
                let no_bloco = x > carimbo[0] + 0.5
                    && x < carimbo[2]
                    && y > carimbo[1]
                    && y < carimbo[3] - 0.5;
                if no_recorte && no_bloco {
                    let desc = match &q.forma {
                        FormaPrimitiva::Texto(t) => format!("texto «{}»", t.texto),
                        _ => "geometria".into(),
                    };
                    pontos_dentro.push(format!("({x:.1},{y:.1}) camada {} {desc}", q.camada));
                }
            }
        }
        assert!(
            pontos_dentro.is_empty(),
            "prancha «{}»: desenho dentro do carimbo: {:?}",
            pr.nome,
            &pontos_dentro[..pontos_dentro.len().min(5)]
        );
    }
    assert!(
        pranchas_com_bloco > 0,
        "a casa-teste deveria ter pranchas com o bloco de arquitetura"
    );
}
