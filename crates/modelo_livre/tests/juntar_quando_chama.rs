//! A conta nova do Juntar só é chamada quando deve (contrato 3c1 da entrega 3). Com `HojeDepoisNova`, a nova só entra
//! depois de a conta de hoje recusar com um erro que a chama. Os casos que a de hoje recusa com erro que não chama a
//! nova não podem chamá-la, e têm de dar o mesmo erro que `SoHoje`. Metros e m³.

use std::collections::BTreeSet;
use std::time::Duration;

use glam::DVec3;
use modelo_livre::desenho;
use modelo_livre::juntar::Caminho::{HojeDepoisNova, SoHoje};
use modelo_livre::juntar::{
    Caminho, ErroJuntar, Juntado, chamadas_da_nova, com_caminho, juntar, sumidas_conferidas,
    zerar_chamadas_da_nova, zerar_sumidas_conferidas,
};
use modelo_livre::puxar::puxar;
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::Id;

/// Prazo (segundos) de cada união deste arquivo.
const PRAZO: Duration = Duration::from_secs(5);

/// Um modelo com as peças e os alvos (a primeira face de cada peça), como o Juntar recebe.
type Montado = (ModeloLivre, Vec<AlvoRef>);

/// Um caso da lista: nome, quem monta o modelo e o prazo.
type Caso<'a> = (&'a str, &'a dyn Fn() -> Montado, Option<Duration>);

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn ids(m: &ModeloLivre) -> BTreeSet<Id> {
    m.modelo().faces.keys().copied().collect()
}

/// Faces do grupo `gid`.
fn faces_do(m: &ModeloLivre, gid: Id) -> BTreeSet<Id> {
    m.modelo()
        .faces
        .iter()
        .filter(|(_, f)| f.group == Some(gid))
        .map(|(i, _)| *i)
        .collect()
}

fn primeira(faces: &BTreeSet<Id>) -> AlvoRef {
    AlvoRef::Face(*faces.iter().next().expect("alguma face"))
}

/// Puxa a face para o lado da normal.
fn puxa(m: &mut ModeloLivre, face: Id, h: f64) {
    let s = if m.modelo().normal(face).z > 0.0 {
        h
    } else {
        -h
    };
    puxar(m, face, s, None).expect("puxar");
}

/// Caixa em grupo próprio: canto mínimo em `o`, medidas `l` (m, x, y, z).
fn caixa(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> Id {
    let antes = ids(m);
    let cantos = [
        o,
        o + p(l[0], 0.0, 0.0),
        o + p(l[0], l[1], 0.0),
        o + p(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo da caixa");
    puxa(m, d.faces[0], l[2]);
    let novas: Vec<Id> = ids(m).difference(&antes).copied().collect();
    let mut gid = 0;
    m.operar(None, |x| {
        gid = x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar");
    gid
}

/// A face de `faces` cuja normal aponta mais para `n`.
fn face_com_normal(m: &ModeloLivre, faces: &BTreeSet<Id>, n: DVec3) -> Id {
    faces
        .iter()
        .copied()
        .max_by(|a, b| {
            m.modelo()
                .normal(*a)
                .dot(n)
                .total_cmp(&m.modelo().normal(*b).dot(n))
        })
        .expect("alguma face")
}

/// Caixa A (0,6 × 0,5 × 0,7 m, no canto da origem) e a caixa `o`/`l` (canto e medidas, em m).
fn par(o: DVec3, l: [f64; 3]) -> Montado {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let b = caixa(&mut m, o, l);
    let alvos = vec![primeira(&faces_do(&m, a)), primeira(&faces_do(&m, b))];
    (m, alvos)
}

/// Uma caixa de 0,1 m dentro da caixa A (0,6 × 0,5 × 0,7 m): a conta de hoje junta.
fn caixa_dentro_da_outra() -> Montado {
    par(p(0.0, 0.0, 0.1), [0.1, 0.1, 0.1])
}

/// Duas caixas de 0,1 m, uma em cima da outra (a de cima encostada pelo topo da de baixo): a conta de hoje junta.
fn caixas_empilhadas() -> Montado {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.1, 0.1, 0.1]);
    let b = caixa(&mut m, p(0.0, 0.0, 0.1), [0.1, 0.1, 0.1]);
    let alvos = vec![primeira(&faces_do(&m, a)), primeira(&faces_do(&m, b))];
    (m, alvos)
}

/// A caixa A e a caixa 0,2 × 0,5 × 0,7 m na face x = 0,6 m: a conta de hoje junta.
fn caixas_encostadas() -> Montado {
    par(p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7])
}

/// A caixa A sem o topo (face de normal +Z apagada), e a caixa 0,2 × 0,5 × 0,7 m ao lado.
fn caixa_aberta() -> Montado {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let topo = face_com_normal(&m, &faces_do(&m, a), DVec3::Z);
    m.operar(None, |x| {
        x.delete(&[topo])?;
        Ok(())
    })
    .expect("apagar o topo");
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let alvos = vec![primeira(&faces_do(&m, a)), primeira(&faces_do(&m, b))];
    (m, alvos)
}

/// A caixa A bloqueada (grupo `locked`), e a caixa 0,2 × 0,5 × 0,7 m ao lado.
fn grupo_bloqueado() -> Montado {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m.operar(None, |x| {
        x.groups.get_mut(&a).expect("grupo").locked = true;
        Ok(())
    })
    .expect("bloquear");
    let alvos = vec![primeira(&faces_do(&m, a)), primeira(&faces_do(&m, b))];
    (m, alvos)
}

/// A caixa A com uma linha solta no topo, e a caixa 0,2 × 0,5 × 0,7 m ao lado.
fn linha_solta() -> Montado {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    desenho::desenhar_linha(&mut m, Some(a), p(0.2, 0.2, 0.7), p(0.3, 0.3, 0.7), None)
        .expect("linha");
    let b = caixa(&mut m, p(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    let alvos = vec![primeira(&faces_do(&m, a)), primeira(&faces_do(&m, b))];
    (m, alvos)
}

/// Só uma peça (uma face da caixa A): menos de duas.
fn uma_peca() -> Montado {
    let mut m = ModeloLivre::novo();
    let a = caixa(&mut m, p(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    let alvos = vec![primeira(&faces_do(&m, a))];
    (m, alvos)
}

/// Oitenta e uma caixas de 0,1 m, em fila: mais que o máximo de peças.
fn oitenta_e_uma() -> Montado {
    let mut m = ModeloLivre::novo();
    let mut alvos = Vec::new();
    for i in 0..81 {
        let g = caixa(&mut m, p(0.1 * i as f64, 0.0, 0.0), [0.1, 0.1, 0.1]);
        alvos.push(primeira(&faces_do(&m, g)));
    }
    (m, alvos)
}

/// Prisma de `n` lados: círculo de raio `r` centrado em `c`, nos eixos `u` e `w`, varrido por `h`.
fn prisma(c: DVec3, u: DVec3, w: DVec3, r: f64, n: usize, h: DVec3) -> Vec<Poly> {
    let base: Vec<DVec3> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            c + u * (r * a.cos()) + w * (r * a.sin())
        })
        .collect();
    csg::prism(&base, h, None)
}

/// Dois cilindros de 180 lados, raio 0,05 m e comprimento 0,5 m, de eixos x e y, que se cruzam no meio.
fn cilindros_cruzados() -> Montado {
    let eixo_x = prisma(
        p(0.0, 0.25, 0.25),
        DVec3::Y,
        DVec3::Z,
        0.05,
        180,
        p(0.5, 0.0, 0.0),
    );
    let eixo_y = prisma(
        p(0.25, 0.0, 0.25),
        DVec3::X,
        DVec3::Z,
        0.05,
        180,
        p(0.0, 0.5, 0.0),
    );
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = Vec::new();
    m.operar(None, |x| {
        for poly in [&eixo_x, &eixo_y] {
            grupos.push(csg::to_group(x, poly, "Cilindro")?);
        }
        Ok(())
    })
    .expect("montar os cilindros");
    let alvos = grupos.iter().map(|g| primeira(&faces_do(&m, *g))).collect();
    (m, alvos)
}

/// Roda o Juntar no caminho `c` com o contador zerado; devolve o resultado e quantas vezes a conta nova foi chamada.
fn tenta(
    c: Caminho,
    monta: &dyn Fn() -> Montado,
    prazo: Option<Duration>,
) -> (Result<Juntado, ErroJuntar>, u32) {
    let (mut m, alvos) = monta();
    zerar_chamadas_da_nova();
    let resultado = com_caminho(c, || juntar(&mut m, &alvos, prazo));
    (resultado, chamadas_da_nova())
}

/// Recusa de `SoHoje` e de `HojeDepoisNova` com o mesmo erro; a nova não foi chamada.
fn recusa_sem_chamar_a_nova(nome: &str, monta: &dyn Fn() -> Montado, prazo: Option<Duration>) {
    let (hoje, _) = tenta(SoHoje, monta, prazo);
    let (duas, chamadas) = tenta(HojeDepoisNova, monta, prazo);
    let erro_hoje = hoje
        .err()
        .unwrap_or_else(|| panic!("{nome}: a de hoje tinha de recusar"));
    let erro_duas = duas
        .err()
        .unwrap_or_else(|| panic!("{nome}: o caminho de duas contas tinha de recusar"));
    assert_eq!(erro_duas, erro_hoje, "{nome}: o erro muda com o caminho");
    assert_eq!(chamadas, 0, "{nome}: a conta nova não tinha de ser chamada");
}

#[test]
fn recusas_que_a_conta_de_hoje_da_nao_chamam_a_nova() {
    let casos: [Caso; 10] = [
        (
            "fresta de 0,01 mm",
            &|| par(p(0.6 + 1e-5, 0.1, 0.1), [0.2, 0.2, 0.2]),
            Some(PRAZO),
        ),
        (
            "peças a 10 mm",
            &|| par(p(0.61, 0.1, 0.1), [0.2, 0.2, 0.2]),
            Some(PRAZO),
        ),
        (
            "só aresta",
            &|| par(p(0.6, 0.5, 0.0), [0.2, 0.2, 0.2]),
            Some(PRAZO),
        ),
        (
            "só canto",
            &|| par(p(0.6, 0.5, 0.7), [0.2, 0.2, 0.2]),
            Some(PRAZO),
        ),
        ("caixa sem o topo", &caixa_aberta, Some(PRAZO)),
        ("grupo bloqueado", &grupo_bloqueado, Some(PRAZO)),
        ("linha solta", &linha_solta, Some(PRAZO)),
        ("uma peça só", &uma_peca, Some(PRAZO)),
        ("81 peças", &oitenta_e_uma, Some(PRAZO)),
        ("prazo zero", &caixas_encostadas, Some(Duration::ZERO)),
    ];
    for (nome, monta, prazo) in casos {
        recusa_sem_chamar_a_nova(nome, monta, prazo);
    }
}

#[test]
fn caixas_que_a_conta_de_hoje_junta_nao_chamam_a_nova_e_dao_o_mesmo_resultado() {
    let casos: [(&str, &dyn Fn() -> Montado); 3] = [
        ("uma dentro da outra", &caixa_dentro_da_outra),
        ("empilhadas", &caixas_empilhadas),
        ("encostadas", &caixas_encostadas),
    ];
    for (nome, monta) in casos {
        let (hoje, _) = tenta(SoHoje, monta, Some(PRAZO));
        let (duas, chamadas) = tenta(HojeDepoisNova, monta, Some(PRAZO));
        let hoje = hoje.unwrap_or_else(|_| panic!("{nome}: a de hoje tinha de juntar"));
        let duas =
            duas.unwrap_or_else(|_| panic!("{nome}: o caminho de duas contas tinha de juntar"));
        assert_eq!(duas, hoje, "{nome}: o Juntado inteiro muda com o caminho");
        assert_eq!(chamadas, 0, "{nome}: a conta nova não tinha de ser chamada");
    }
}

#[test]
fn par_que_a_conta_de_hoje_recusa_chama_a_nova_uma_vez() {
    let (hoje, _) = tenta(SoHoje, &cilindros_cruzados, Some(PRAZO));
    assert!(
        hoje.is_err(),
        "a de hoje tinha de recusar o par de cilindros; se aceitar, usar o primeiro caso do tipo 5 que ela recusar"
    );
    let (_, chamadas) = tenta(HojeDepoisNova, &cilindros_cruzados, Some(PRAZO));
    assert_eq!(chamadas, 1, "a conta nova tinha de ser chamada uma vez");
}

/// A caixa de 0,1 m dentro da caixa A: a conta de hoje une e conta a sumida; a conta nova não é chamada nem conta.
#[test]
fn sumida_na_conta_de_hoje() {
    let (mut m, alvos) = caixa_dentro_da_outra();
    zerar_sumidas_conferidas();
    zerar_chamadas_da_nova();
    let j = com_caminho(HojeDepoisNova, || juntar(&mut m, &alvos, Some(PRAZO))).expect("juntar");
    assert_eq!(j.sumidas, 1, "a caixa dentro da outra tinha de sumir");
    assert_eq!(
        chamadas_da_nova(),
        0,
        "a conta nova não tinha de ser chamada"
    );
    let (de_hoje, da_nova) = sumidas_conferidas();
    assert_eq!(da_nova, 0, "a conta nova não tinha de conferir sumida");
    assert!(
        de_hoje >= 1,
        "a conta de hoje tinha de conferir a sumida: {de_hoje}"
    );
}

/// Os cilindros cruzados mais uma caixa de 0,02 m dentro do cilindro de eixo X, longe das faces (x de 0,08 a 0,10 m):
/// a conta de hoje recusa antes de conferir sumida; a nova une, a caixa some, e o volume é o dos cilindros sem a caixa.
#[test]
fn sumida_na_conta_nova() {
    let (mut sem_caixa, alvos_sem) = cilindros_cruzados();
    let sem = com_caminho(HojeDepoisNova, || {
        juntar(&mut sem_caixa, &alvos_sem, Some(Duration::from_secs(20)))
    })
    .expect("os cilindros sem a caixa");
    let (mut m, mut alvos) = cilindros_cruzados();
    let caixinha = caixa(&mut m, p(0.08, 0.24, 0.24), [0.02, 0.02, 0.02]);
    alvos.push(primeira(&faces_do(&m, caixinha)));
    zerar_sumidas_conferidas();
    zerar_chamadas_da_nova();
    let j = com_caminho(HojeDepoisNova, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(20)))
    })
    .expect("juntar");
    assert_eq!(j.sumidas, 1, "a caixinha dentro do cilindro tinha de sumir");
    assert_eq!(
        chamadas_da_nova(),
        1,
        "a conta nova tinha de ser chamada uma vez"
    );
    let (de_hoje, da_nova) = sumidas_conferidas();
    assert_eq!(
        de_hoje, 0,
        "a conta de hoje recusa antes de conferir sumida"
    );
    assert!(
        da_nova >= 1,
        "a conta nova tinha de conferir a sumida: {da_nova}"
    );
    assert!(
        (j.volume_m3 - sem.volume_m3).abs() <= 1e-9,
        "volume {} com a caixinha, {} sem ela",
        j.volume_m3,
        sem.volume_m3
    );
}
