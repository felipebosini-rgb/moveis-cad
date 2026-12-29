//! Testes da junção de paredes no `modelo` (B1): esquadria em L, encosto em T, o nó de três
//! paredes (exemplo J1), a ponta solta e os motivos de parede sem corpo.
//!
//! As contas à mão estão nos comentários. Espessura 150, lado `Centro`: a face `f[0]` fica em
//! `-75` e a `f[1]` em `+75`, ao longo da normal `n = (-u.y, u.x)` do eixo.

use modelo::juncao::{
    AvisoDaJuncao, DefeitoDaParede, ParedeGeo, defeito_da_parede, juntar, juntar_com,
};
use modelo::{Ambiente, Fase, Id, LadoReferencia, Parede, PontoPlanta};

type P = (f64, f64);

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn afirma_s(obtido: [f64; 2], esperado: [f64; 2], o_que: &str) {
    assert!(
        perto(obtido[0], esperado[0]) && perto(obtido[1], esperado[1]),
        "{o_que}: esperado {esperado:?}, saiu {obtido:?}"
    );
}

fn parede(de: P, ate: P, espessura: f64, lado: LadoReferencia) -> Parede {
    Parede {
        ambiente: Id::<Ambiente>::novo(),
        nivel: None,
        inicio: PontoPlanta::novo(de.0, de.1),
        fim: PontoPlanta::novo(ate.0, ate.1),
        espessura,
        altura: 2700.0,
        lado_referencia: lado,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn geo(de: P, ate: P, espessura: f64, lado: LadoReferencia) -> ParedeGeo {
    ParedeGeo::nova(Id::novo(), &parede(de, ate, espessura, lado)).expect("parede com corpo")
}

#[test]
fn l_de_150_leva_cada_face_ao_canto_da_vizinha() {
    // A: (0,0)-(4000,0), u = (1,0), n = (0,1): as faces são y = -75 e y = +75.
    // B: (4000,0)-(4000,3000), u = (0,1), n = (-1,0): as faces são x = 4075 (f = -75) e x = 3925 (f = +75).
    // Canto externo: a face y = -75 de A vai até x = 4075; a face y = +75 vai até x = 3925.
    // B começa onde suas faces cruzam o eixo de A: a face x = 4075 começa em y = -75, e a x = 3925 em y = +75.
    // Pontas soltas: o início de A (0) e o fim de B (3000).
    let mut v = vec![
        geo((0.0, 0.0), (4000.0, 0.0), 150.0, LadoReferencia::Centro),
        geo(
            (4000.0, 0.0),
            (4000.0, 3000.0),
            150.0,
            LadoReferencia::Centro,
        ),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    afirma_s(v[0].s_fim, [4075.0, 3925.0], "fim de A");
    afirma_s(v[1].s_ini, [-75.0, 75.0], "início de B");
    afirma_s(v[0].s_ini, [0.0, 0.0], "ponta solta de A");
    afirma_s(v[1].s_fim, [3000.0, 3000.0], "ponta solta de B");
    assert!(avisos.is_empty(), "L sem aviso: {avisos:?}");
}

#[test]
fn t_encosta_a_ponta_na_face_do_lado_da_outra() {
    // A: (0,0)-(4000,0), faces y = -75 e y = +75; A não tem ponta no encontro, fica como está.
    // B: (2000,0)-(2000,3000) sai para y > 0 e encosta no meio de A: a ponta de B termina na face
    // de A do lado dela, y = +75. As duas faces de B começam em y = 75.
    let mut v = vec![
        geo((0.0, 0.0), (4000.0, 0.0), 150.0, LadoReferencia::Centro),
        geo(
            (2000.0, 0.0),
            (2000.0, 3000.0),
            150.0,
            LadoReferencia::Centro,
        ),
    ];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    afirma_s(v[0].s_ini, [0.0, 0.0], "A sem encosto no início");
    afirma_s(v[0].s_fim, [4000.0, 4000.0], "A sem encosto no fim");
    afirma_s(v[1].s_ini, [75.0, 75.0], "início de B no encosto");
    assert!(avisos.is_empty(), "T sem aviso: {avisos:?}");
}

/// O exemplo J1 do contrato: W1 (0,0)-(4000,0), W2 (4000,0)-(8000,0) e P (4000,0)-(4000,-3000).
fn exemplo_j1() -> Vec<ParedeGeo> {
    vec![
        geo((0.0, 0.0), (4000.0, 0.0), 150.0, LadoReferencia::Centro),
        geo((4000.0, 0.0), (8000.0, 0.0), 150.0, LadoReferencia::Centro),
        geo(
            (4000.0, 0.0),
            (4000.0, -3000.0),
            150.0,
            LadoReferencia::Centro,
        ),
    ]
}

#[test]
fn no_de_tres_paredes_do_j1_tem_os_tres_miolos_e_o_de_4000_menos_25() {
    // O nó no ponto (4000,0): a conta do nó põe o miolo no canto de baixo, (4000,-25), e um
    // miolo por ponta (três ao todo).
    let mut v = exemplo_j1();
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar_com(&mut v, &mut avisos, true);
    let miolos: Vec<P> = v
        .iter()
        .flat_map(|g| g.miolo)
        .flatten()
        .map(|m| m.ponto)
        .collect();
    assert_eq!(miolos.len(), 3, "miolos do nó J1: {miolos:?}");
    assert!(avisos.is_empty(), "o nó J1 fecha sem aviso: {avisos:?}");
    // Os três miolos são o mesmo ponto, (4000, -25).
    for m in &miolos {
        assert!(
            perto(m.0, 4000.0) && perto(m.1, -25.0),
            "miolo {m:?} diferente de (4000, -25): {miolos:?}"
        );
    }
}

#[test]
fn ponta_solta_fica_no_inicio_e_no_fim_da_propria_parede() {
    // Uma parede sozinha de (0,0) a (2000,0), 150, Centro: as duas pontas ficam em 0 e em 2000.
    let mut v = vec![geo(
        (0.0, 0.0),
        (2000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    )];
    let mut avisos: Vec<AvisoDaJuncao> = Vec::new();
    juntar(&mut v, &mut avisos);
    afirma_s(v[0].s_ini, [0.0, 0.0], "ponta solta do início");
    afirma_s(v[0].s_fim, [2000.0, 2000.0], "ponta solta do fim");
    assert!(avisos.is_empty());
}

#[test]
fn defeito_da_parede_tem_os_quatro_motivos_com_o_texto_de_antes() {
    // Com corpo: nenhum motivo.
    let bom = parede((0.0, 0.0), (2000.0, 0.0), 150.0, LadoReferencia::Centro);
    assert_eq!(defeito_da_parede(&bom), None);
    assert!(ParedeGeo::nova(Id::novo(), &bom).is_ok());

    // Número que não é finito (NaN): a coordenada de início.
    let nan = parede(
        (f64::NAN, 0.0),
        (2000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    assert_eq!(
        defeito_da_parede(&nan),
        Some(DefeitoDaParede::NumeroNaoFinito)
    );
    assert_eq!(
        DefeitoDaParede::NumeroNaoFinito.motivo(),
        "tem número que não é finito (NaN ou infinito)"
    );
    assert_eq!(
        ParedeGeo::nova(Id::novo(), &nan).err(),
        Some(DefeitoDaParede::NumeroNaoFinito)
    );

    // Medida acima de 1.000 km (COORDENADA_MAXIMA = 1e9 mm): 2e9 mm no fim.
    let grande = parede((0.0, 0.0), (2.0e9, 0.0), 150.0, LadoReferencia::Centro);
    assert_eq!(
        defeito_da_parede(&grande),
        Some(DefeitoDaParede::MedidaGrande)
    );
    assert_eq!(
        DefeitoDaParede::MedidaGrande.motivo(),
        "tem medida acima de 1.000 km"
    );

    // Comprimento zero: as duas pontas no mesmo ponto.
    let zero = parede((5.0, 5.0), (5.0, 5.0), 150.0, LadoReferencia::Centro);
    assert_eq!(
        defeito_da_parede(&zero),
        Some(DefeitoDaParede::ComprimentoZero)
    );
    assert_eq!(
        DefeitoDaParede::ComprimentoZero.motivo(),
        "tem comprimento zero"
    );

    // Espessura zero: com comprimento, mas sem corpo.
    let fina = parede((0.0, 0.0), (2000.0, 0.0), 0.0, LadoReferencia::Centro);
    assert_eq!(
        defeito_da_parede(&fina),
        Some(DefeitoDaParede::EspessuraZero)
    );
    assert_eq!(
        DefeitoDaParede::EspessuraZero.motivo(),
        "tem espessura zero"
    );
}
