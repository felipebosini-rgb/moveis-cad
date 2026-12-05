//! A cota ligada, regra por posição (etapa 3C): `ligacao_por_posicao` (o gancho do gravador),
//! `ligacao_da_posicao`, `ponto_da_ligacao` e `cotas_ligadas_a`.
//!
//! Em documento sem associação (`tem_associacao` falso, sem cota ligada) a cota segue a entidade que
//! tem um ponto em cima da origem 13 ou 14, e o gravador escreve o `DIMASSOC` com a mesma regra para
//! o AutoCAD levar as cotas como o programa leva. As cotas do cad16 e do cad22 vêm do AutoCAD 2020
//! (`tests/dxf/*.scr` diz o que foi feito lá).

mod comum;

use cad2d::GanchosCotas;
use cad2d::documento::{Cota, Documento2D, Entidade2D, Forma2D, Ganchos, Id, LigacaoCota, Vetor3D};
use cad2d::edicao::{
    cota_segue_entidade, cotas_ligadas_a, ligacao_da_posicao, ligacao_do_ponto, lista_tem_ligacao,
    ponto_da_ligacao, tolerancia_associacao,
};
use cad2d::indice::IndiceEntidades;
use comum::edicao::*;
use comum::{doc, volta};
use modelo::Ponto2D;

fn cota_n_de(d: &Documento2D, k: usize) -> Cota {
    cota_do(d, cota_n(d, k)).clone()
}

/// Teste.edicao.pas: `SemDimassocGravaLigacaoPelaPosicao`. O cad16 sem as ligações grava o
/// `DIMASSOC` pela posição das origens: a c4 (feita sem osnap no AutoCAD, com as origens nas pontas
/// da l4) sai associativa, a c1 também, e a c6 (origens sem entidade) continua solta.
// Pascal: TTesteEdicao.SemDimassocGravaLigacaoPelaPosicao
#[test]
fn sem_dimassoc_grava_ligacao_pela_posicao() {
    let d = cad16_sem_ligacoes();
    assert!(!d.tem_associacao);
    let v = volta_com_ganchos(&d);
    assert!(v.tem_associacao, "o arquivo gravado tem associação");
    let c4 = cota_n_de(&v, 4);
    assert!(c4.ligada(), "c4 ligada");
    assert_eq!(c4.ligacoes[0].osnap, 13, "c4 origem 1: início");
    assert_eq!(c4.ligacoes[1].osnap, 1, "c4 origem 2: fim");
    assert!(cota_n_de(&v, 1).ligada(), "c1 ligada");
    assert!(!cota_n_de(&v, 6).ligada(), "c6 solta");
    // As ligações apontam para as linhas certas.
    let l4 = linha_n(&v, 4);
    assert!(c4.ligacoes.iter().take(2).all(|l| l.entidade == Some(l4)));
}

/// Sem os ganchos reais (o padrão de `gravar_dxf`) nenhuma ligação é gravada: a regra por posição
/// é do gancho, não do gravador.
#[test]
fn gravar_dxf_com_ganchos_padrao_nao_liga_pela_posicao() {
    let d = cad16_sem_ligacoes();
    let v = volta(&d).documento;
    assert!(!v.tem_associacao);
    assert!(!cota_n_de(&v, 4).ligada());
}

fn volta_com_ganchos(d: &Documento2D) -> Documento2D {
    let bytes = cad2d::gravar_dxf_com_cotas(d).expect("gravar").bytes;
    cad2d::ler_dxf(&bytes).expect("reler").documento
}

/// O gravador não muda o documento (a ligação pela posição é só do arquivo).
#[test]
fn gravar_pela_posicao_nao_muda_o_documento() {
    let d = cad16_sem_ligacoes();
    let antes = d.clone();
    let _ = cad2d::gravar_dxf_com_cotas(&d).expect("gravar");
    assert!(d == antes, "o documento ficou igual");
    assert!(!lista_tem_ligacao(&d.modelo));
}

/// A ligação que a regra dá a cada ponta da cota é a de um ponto da entidade, no osnap que o
/// AutoCAD grava (cad22: início 13 e fim 1 com `(0, 0, 2E50)`).
#[test]
fn ligacao_da_posicao_do_cad16_e_a_do_autocad() {
    let d = cad16_sem_ligacoes();
    let c1 = cota_n_de(&d, 1);
    let g = GanchosCotas::default();
    let l0 = g
        .ligacao_por_posicao(&d.modelo, &c1, 0)
        .expect("ponta 0 da c1");
    assert_eq!(l0.entidade, Some(linha_n(&d, 1)));
    assert_eq!((l0.osnap, l0.subentidade, l0.marcador), (13, 2, 0));
    assert_eq!(l0.parametro, 0.0);
    assert_eq!(l0.ponto, Vetor3D::novo(0.0, 0.0, 2e50));
    let l1 = g.ligacao_por_posicao(&d.modelo, &c1, 1).expect("ponta 1");
    assert_eq!((l1.osnap, l1.parametro), (1, 1.0));
    // Ponta fora de 0 e 1 e cota sem origem em entidade: nada.
    assert!(g.ligacao_por_posicao(&d.modelo, &c1, 2).is_none());
    assert!(
        g.ligacao_por_posicao(&d.modelo, &cota_n_de(&d, 6), 0)
            .is_none()
    );
    // O padrão da etapa 1 continua sem ligação.
    assert!(
        cad2d::documento::GanchosPadrao
            .ligacao_por_posicao(&d.modelo, &c1, 0)
            .is_none()
    );
}

/// A cota perto de duas entidades que dividem o ponto: a mais próxima; em empate, a primeira da
/// lista.
#[test]
fn ponto_dividido_por_duas_entidades_fica_com_a_mais_proxima_e_no_empate_a_primeira() {
    let mut d = Documento2D::default();
    // Duas linhas com a ponta no mesmo ponto (0, 0), a 1e-12 uma da outra (dentro da tolerância).
    let a = nova_linha(&mut d, -50.0, 0.0, 0.0, 0.0);
    let _b = nova_linha(&mut d, 1e-12, 0.0, 50.0, 0.0);
    let c = cota_com_origens(&mut d, (0.0, 0.0), (100.0, 40.0));
    let cota = cota_do(&d, c).clone();
    // A origem 1 está exatamente na ponta de `a` (distância 0) e a 1e-12 da de `b`: `a` é a
    // mais próxima, e é também a primeira.
    let l = ligacao_da_posicao(&d.modelo, &cota, 0).expect("ligação");
    assert_eq!(l.entidade, Some(a));
    assert_eq!(l.osnap, 1, "fim da linha a");
    // Invertendo a ordem da lista, `a` continua sendo a mais próxima.
    d.modelo.swap(0, 1);
    let l = ligacao_da_posicao(&d.modelo, &cota, 0).expect("ligação");
    assert_eq!(
        l.entidade,
        Some(a),
        "a mais próxima ganha, qualquer que seja a ordem"
    );
    // Empate de verdade (as duas a distância 0): a primeira da lista.
    let mut d = Documento2D::default();
    let primeira = nova_linha(&mut d, -50.0, 0.0, 0.0, 0.0);
    let _segunda = nova_linha(&mut d, 0.0, 0.0, 50.0, 0.0);
    let c = cota_com_origens(&mut d, (0.0, 0.0), (100.0, 40.0));
    let l = ligacao_da_posicao(&d.modelo, cota_do(&d, c), 0).expect("ligação");
    assert_eq!(l.entidade, Some(primeira), "empate: a primeira da lista");
}

/// Uma cota nova com as origens `p13` e `p14` (sem bloco; só os pontos importam aqui).
fn cota_com_origens(d: &mut Documento2D, p13: (f64, f64), p14: (f64, f64)) -> Id<Entidade2D> {
    let cota = Cota {
        tipo: cad2d::documento::TipoCota::Linear,
        ponto13: Vetor3D::novo(p13.0, p13.1, 0.0),
        ponto14: Vetor3D::novo(p14.0, p14.1, 0.0),
        ponto_definicao: Vetor3D::novo(p14.0, p14.1 + 20.0, 0.0),
        ..Cota::default()
    };
    let e = Entidade2D::nova(Forma2D::Cota(cota));
    let id = e.id;
    d.modelo.push(e);
    id
}

/// Teste.edicao.pas (regra de pertença): a cota cujas duas origens estão na l1 só acompanha a l1; a
/// linha vizinha que encosta na ponta não a leva; a cota com as origens em duas entidades diferentes
/// acompanha qualquer uma.
#[test]
fn regra_de_pertenca_da_posicao() {
    let d = cad16_sem_ligacoes();
    let c1 = cota_n_de(&d, 1);
    let l1 = linha_n(&d, 1);
    let pontos_l1 = [Ponto2D::novo(0.0, 0.0), Ponto2D::novo(100.0, 0.0)];
    assert!(cota_segue_entidade(&d.modelo, &c1, l1, &pontos_l1));
    // Uma linha nova encostada na ponta da l1: a c1 não é dela.
    let mut d2 = d.clone();
    let vizinha = nova_linha(&mut d2, 100.0, 0.0, 100.0, -50.0);
    let pontos_viz = [Ponto2D::novo(100.0, 0.0), Ponto2D::novo(100.0, -50.0)];
    assert!(!cota_segue_entidade(&d2.modelo, &c1, vizinha, &pontos_viz));
    // As ligações por posição ficam na l1 (a dona), não na vizinha.
    let l = ligacao_da_posicao(&d2.modelo, &c1, 1).expect("ligação");
    assert_eq!(l.entidade, Some(l1));
}

/// `cotas_ligadas_a`: sem associação vale a posição, com a regra de pertença.
#[test]
fn cotas_ligadas_a_sem_associacao_e_por_posicao() {
    let mut d = cad16_sem_ligacoes();
    let (l1, c1) = (linha_n(&d, 1), cota_n(&d, 1));
    let ligadas = cotas_ligadas_a(&d.modelo, entidade(&d, l1), false);
    assert_eq!(ligadas, vec![c1]);
    // A vizinha na ponta não leva a c1.
    let vizinha = nova_linha(&mut d, 100.0, 0.0, 100.0, -50.0);
    assert!(cotas_ligadas_a(&d.modelo, entidade(&d, vizinha), false).is_empty());
    // A c6 (origem 1 em (0,-300), origem 2 em (100,-260)) segue as duas linhas, uma em cada ponta.
    let a = nova_linha(&mut d, 0.0, -300.0, -50.0, -300.0);
    let b = nova_linha(&mut d, 100.0, -260.0, 150.0, -260.0);
    let c6 = cota_n(&d, 6);
    assert_eq!(cotas_ligadas_a(&d.modelo, entidade(&d, a), false), vec![c6]);
    assert_eq!(cotas_ligadas_a(&d.modelo, entidade(&d, b), false), vec![c6]);
    // Uma entidade que não é de ninguém não leva cota.
    let longe = nova_linha(&mut d, 5000.0, 5000.0, 5100.0, 5000.0);
    assert!(cotas_ligadas_a(&d.modelo, entidade(&d, longe), false).is_empty());
}

/// `cotas_ligadas_a` com associação: só as cotas de ponta ligada à entidade (a posição não vale).
/// O cad16 tem DIMASSOC na c1, c2, c3 e c5; a c4 não é associativa.
#[test]
fn cotas_ligadas_a_com_associacao_so_as_de_ponta_ligada() {
    let d = doc("autocad-2020-cad16-antes-r2018.dxf");
    assert!(d.tem_associacao);
    let l1 = linha_n(&d, 1);
    assert_eq!(
        cotas_ligadas_a(&d.modelo, entidade(&d, l1), d.tem_associacao),
        vec![cota_n(&d, 1)]
    );
    // A c4 tem as origens nas pontas da l4, mas não está ligada: em documento associativo não conta.
    let l4 = linha_n(&d, 4);
    assert!(cotas_ligadas_a(&d.modelo, entidade(&d, l4), true).is_empty());
    // O mesmo documento sem a marca de associação continua associativo se alguma cota tem ligação
    // (`ListaTemLigacao`).
    let mut d2 = d.clone();
    d2.tem_associacao = false;
    assert!(lista_tem_ligacao(&d2.modelo));
    assert!(cotas_ligadas_a(&d2.modelo, entidade(&d2, l4), false).is_empty());
}

/// O ponto onde a ligação está agora, pela geometria atual: o ponto da ligação do cad22 é o da
/// origem da cota que o AutoCAD gravou, em todos os osnaps (1, 2, 3, 4, 5, 7 e 13).
#[test]
fn ponto_da_ligacao_do_cad22_e_o_da_origem() {
    for arquivo in [
        "autocad-2020-cad22-r2018.dxf",
        "autocad-2020-cad22-r2000.dxf",
    ] {
        let d = doc(arquivo);
        let indice = IndiceEntidades::novo(&d);
        let mut osnaps = std::collections::BTreeSet::new();
        for k in 1..=15 {
            let c = cota_n_de(&d, k);
            if !matches!(
                c.tipo,
                cad2d::documento::TipoCota::Linear | cad2d::documento::TipoCota::Alinhada
            ) {
                continue;
            }
            for (ponta, origem) in [(0usize, c.ponto13), (1, c.ponto14)] {
                let l = c.ligacoes[ponta];
                let Some(alvo) = l.entidade else { continue };
                let e = indice.entidade(&d, alvo).expect("alvo no documento");
                let p = ponto_da_ligacao(e, &l)
                    .unwrap_or_else(|| panic!("{arquivo} c{k} ponta {ponta}: ponto da ligação"));
                osnaps.insert(l.osnap);
                assert!(
                    (p.x - origem.x).abs() < 1e-6 && (p.y - origem.y).abs() < 1e-6,
                    "{arquivo} c{k} ponta {ponta}: ligação em {p:?}, origem em {origem:?}"
                );
            }
        }
        assert_eq!(
            osnaps.into_iter().collect::<Vec<_>>(),
            vec![1, 3, 4, 5, 7, 13],
            "{arquivo}: osnaps do cad22 (o meio, 2, o cad22 não usa)"
        );
    }
}

/// `ponto_da_ligacao` diz `None` quando não trata: osnap que a entidade não tem, marcador fora do
/// limite, meio de trecho em arco, ou número que não é finito. E o meio da linha, que o cad22 não
/// usa, é tratado.
#[test]
fn ponto_da_ligacao_nao_trata_o_que_nao_e_osnap_da_entidade() {
    use cad2d::documento::{Arco, Circulo, Polilinha, PontoCad, VerticePoli};
    let linha = Entidade2D::nova(Forma2D::Linha(cad2d::documento::Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(10.0, 4.0, 0.0),
    }));
    let lig = |osnap, marcador, parametro| LigacaoCota {
        entidade: Some(linha.id),
        osnap,
        marcador,
        parametro,
        ..LigacaoCota::default()
    };
    assert_eq!(
        ponto_da_ligacao(&linha, &lig(2, 0, 0.0)),
        Some(Ponto2D::novo(5.0, 2.0))
    );
    assert_eq!(
        ponto_da_ligacao(&linha, &lig(3, 0, 0.0)),
        None,
        "centro de linha"
    );
    assert_eq!(
        ponto_da_ligacao(&linha, &lig(7, 0, 0.0)),
        None,
        "inserção de linha"
    );
    // Polilinha: marcador 1 = do vértice 0 ao 1; o do fecho só na fechada; o meio do arco não.
    let v = |x, y, bojo| VerticePoli {
        x,
        y,
        bojo,
        ..VerticePoli::default()
    };
    let poli = |fechada, bojo| {
        Entidade2D::nova(Forma2D::Polilinha(Polilinha {
            vertices: vec![v(0.0, 0.0, bojo), v(10.0, 0.0, 0.0), v(10.0, 10.0, 0.0)],
            fechada,
            ..Polilinha::default()
        }))
    };
    let aberta = poli(false, 0.0);
    assert_eq!(
        ponto_da_ligacao(&aberta, &lig(13, 1, 0.0)),
        Some(Ponto2D::novo(0.0, 0.0))
    );
    assert_eq!(
        ponto_da_ligacao(&aberta, &lig(1, 2, 0.0)),
        Some(Ponto2D::novo(10.0, 10.0))
    );
    assert_eq!(
        ponto_da_ligacao(&aberta, &lig(1, 3, 0.0)),
        None,
        "segmento que fecha, polilinha aberta"
    );
    assert_eq!(
        ponto_da_ligacao(&aberta, &lig(1, 4, 0.0)),
        None,
        "marcador acima do limite"
    );
    assert_eq!(
        ponto_da_ligacao(&aberta, &lig(1, 0, 0.0)),
        None,
        "marcador zero"
    );
    assert_eq!(
        ponto_da_ligacao(&aberta, &lig(1, -3, 0.0)),
        None,
        "marcador negativo"
    );
    let fechada = poli(true, 0.0);
    assert_eq!(
        ponto_da_ligacao(&fechada, &lig(1, 3, 0.0)),
        Some(Ponto2D::novo(0.0, 0.0))
    );
    assert_eq!(
        ponto_da_ligacao(&fechada, &lig(2, 1, 0.0)),
        Some(Ponto2D::novo(5.0, 0.0))
    );
    let com_arco = poli(false, 0.5);
    assert_eq!(
        ponto_da_ligacao(&com_arco, &lig(2, 1, 0.0)),
        None,
        "meio de trecho em arco"
    );
    // Arco: início, fim, meio, centro e o ponto no ângulo guardado.
    let arco = Entidade2D::nova(Forma2D::Arco(Arco {
        centro: Vetor3D::novo(0.0, 0.0, 0.0),
        raio: 10.0,
        angulo_inicio: 0.0,
        angulo_fim: 90.0,
    }));
    let perto = |a: Option<Ponto2D>, x: f64, y: f64| {
        let a = a.expect("ponto");
        assert!(
            (a.x - x).abs() < 1e-9 && (a.y - y).abs() < 1e-9,
            "{a:?} != ({x}, {y})"
        );
    };
    perto(ponto_da_ligacao(&arco, &lig(13, 0, 0.0)), 10.0, 0.0);
    perto(ponto_da_ligacao(&arco, &lig(1, 0, 0.0)), 0.0, 10.0);
    perto(ponto_da_ligacao(&arco, &lig(3, 0, 0.0)), 0.0, 0.0);
    let meio = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
    perto(ponto_da_ligacao(&arco, &lig(2, 0, 0.0)), meio, meio);
    perto(
        ponto_da_ligacao(&arco, &lig(5, 0, std::f64::consts::FRAC_PI_2)),
        0.0,
        10.0,
    );
    // Círculo: centro e quadrante. Ponto: no_ponto. Texto e inserção: osnap 7.
    let circulo = Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: Vetor3D::novo(5.0, 5.0, 0.0),
        raio: 2.0,
    }));
    perto(ponto_da_ligacao(&circulo, &lig(3, 0, 0.0)), 5.0, 5.0);
    perto(
        ponto_da_ligacao(&circulo, &lig(5, 0, std::f64::consts::PI)),
        3.0,
        5.0,
    );
    assert!(ponto_da_ligacao(&circulo, &lig(13, 0, 0.0)).is_none());
    let no_ponto = Entidade2D::nova(Forma2D::Ponto(PontoCad {
        posicao: Vetor3D::novo(7.0, 8.0, 0.0),
    }));
    perto(ponto_da_ligacao(&no_ponto, &lig(4, 0, 0.0)), 7.0, 8.0);
    assert!(ponto_da_ligacao(&no_ponto, &lig(7, 0, 0.0)).is_none());
    // Número que não é finito: não trata.
    let estragada = Entidade2D::nova(Forma2D::Linha(cad2d::documento::Linha {
        inicio: Vetor3D::novo(f64::NAN, 0.0, 0.0),
        fim: Vetor3D::novo(1.0, 1.0, 0.0),
    }));
    assert_eq!(ponto_da_ligacao(&estragada, &lig(13, 0, 0.0)), None);
    // Entidade sem osnap (cota, hachura...) também não.
    assert!(
        ligacao_do_ponto(&estragada, 5).is_some(),
        "linha: qualquer índice é o fim"
    );
}

/// A tolerância da associação: 1e-9 relativo ao tamanho da coordenada, no mínimo 1e-9.
#[test]
fn tolerancia_da_associacao_e_relativa() {
    assert_eq!(tolerancia_associacao(Ponto2D::novo(0.0, 0.0)), 1e-9);
    assert_eq!(tolerancia_associacao(Ponto2D::novo(0.5, -0.5)), 1e-9);
    let perto = |a: f64, b: f64| (a - b).abs() <= 1e-18;
    assert!(perto(
        tolerancia_associacao(Ponto2D::novo(1000.0, 5.0)),
        1e-6
    ));
    assert!(perto(
        tolerancia_associacao(Ponto2D::novo(5.0, -2000.0)),
        2e-6
    ));
}

/// Uma cota solta sem alças (raio...) ou fora de 0 e 1 não tem ligação por posição.
#[test]
fn cota_que_nao_e_linear_nem_alinhada_nao_tem_ligacao_por_posicao() {
    let mut d = Documento2D::default();
    nova_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let c = cota_com_origens(&mut d, (0.0, 0.0), (10.0, 0.0));
    let mut cota = cota_do(&d, c).clone();
    cota.tipo = cad2d::documento::TipoCota::Raio;
    assert!(ligacao_da_posicao(&d.modelo, &cota, 0).is_none());
    cota.tipo = cad2d::documento::TipoCota::Linear;
    assert!(ligacao_da_posicao(&d.modelo, &cota, 0).is_some());
    assert!(ligacao_da_posicao(&d.modelo, &cota, 2).is_none());
}
