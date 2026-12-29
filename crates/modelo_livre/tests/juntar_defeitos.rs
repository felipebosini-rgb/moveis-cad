//! Juntar com curvas: formas difíceis pelo Juntar inteiro (contrato 3c2 da entrega 3). Cada teste roda pela conta nova
//! (`SoNova`), salvo indicação. Os sólidos vêm de `comum/solidos.rs`. Medidas inventadas, em metros e m², m³. Toda união
//! Ok passa por `peca_fechada::conferir` e confere o volume contra o esperado. Em debug, os casos com cilindro de mais
//! lados são menos (ver cada teste).

#[path = "comum/solidos.rs"]
mod solidos;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::time::Duration;

use glam::{DQuat, DVec3};
use modelo_livre::desenho;
use modelo_livre::juntar::{
    Caminho, ErroJuntar, Juntado, com_caminho, com_falha_na_cor, juntar, segundas_sem_cor,
    zerar_segundas_sem_cor,
};
use modelo_livre::peca_fechada::{area_pelo_contorno, conferir};
use modelo_livre::puxar::puxar;
use modelo_livre::{AlvoRef, ErroLivre, ModeloLivre};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Id, Material};
use solidos::{
    Sorteio, alvos_dos_grupos, caixa, caso_de_dois, chapa_com_furo, duas_chapas_com_furos,
    faces_do, gera_tipo, giro, monta, monta_com_bolso, peca_de_perfil, pecas_de_d4, prisma,
    prisma_de, v1, vol_cort, volume_prisma,
};

/// Prazo de cada união (segundos).
const PRAZO: Duration = Duration::from_secs(5);
/// Folga de volume (m³) da regra geral.
const FOLGA_M3: f64 = 1e-9;

/// Une pelos alvos, com o `caminho` e o prazo: `SoNova` sem prazo (o tempo não é o assunto); os outros com `PRAZO`.
fn junta(caminho: Caminho, m: &mut ModeloLivre, alvos: &[AlvoRef]) -> Result<Juntado, ErroJuntar> {
    let prazo = match caminho {
        Caminho::SoNova => None,
        _ => Some(PRAZO),
    };
    com_caminho(caminho, || juntar(m, alvos, prazo))
}

/// Confere uma união Ok: o volume (m³) contra `esperado`, com a `folga` (m³), e a peça fechada.
fn confere_ok(m: &ModeloLivre, j: &Juntado, esperado: f64, folga: f64) {
    let diferenca = (j.volume_m3 - esperado).abs();
    assert!(
        diferenca <= folga,
        "volume {} m³ contra {} m³: diferença {} m³ acima da folga {} m³",
        j.volume_m3,
        esperado,
        diferenca,
        folga
    );
    let faces: BTreeSet<Id> = j.faces.iter().copied().collect();
    conferir(m.modelo(), &faces).expect("a união tem de ser peça fechada");
}

/// Laços internos (furos) somados nas faces da união.
fn lacos_internos(m: &ModeloLivre, j: &Juntado) -> usize {
    j.faces
        .iter()
        .filter_map(|f| m.modelo().faces.get(f))
        .map(|face| face.holes.len())
        .sum()
}

/// Vértices, arestas, faces e laços internos do grupo `grupo`. Arestas e vértices pelos laços das faces.
fn contagem_do_grupo(m: &ModeloLivre, grupo: Id) -> (usize, usize, usize, usize) {
    let faces = faces_do(m, grupo);
    let mut arestas: BTreeSet<(Id, Id)> = BTreeSet::new();
    let mut vertices: BTreeSet<Id> = BTreeSet::new();
    let mut lacos = 0;
    for f in &faces {
        let face = &m.modelo().faces[f];
        lacos += face.holes.len();
        for laco in face.loops() {
            for i in 0..laco.len() {
                let (a, b) = (laco[i], laco[(i + 1) % laco.len()]);
                arestas.insert((a.min(b), a.max(b)));
                vertices.insert(a);
            }
        }
    }
    (vertices.len(), arestas.len(), faces.len(), lacos)
}

/// Peça de `peca_com_bolso` (defeito 1 da entrega 1): a peça com bolso e cada vizinha de `d3_peca_que_cruza_a_si_mesma`.
/// As três uniões têm de ser recusadas.
#[test]
fn peca_que_cruza_a_si_mesma_e_recusada() {
    let vizinhas: Vec<(&str, Vec<Poly>)> = vec![
        (
            "a caixa 0,2 m no lado x = 1",
            caixa(
                DVec3::new(1.0, 0.4, 0.4),
                DVec3::splat(0.2),
                DQuat::IDENTITY,
            ),
        ),
        (
            "b cilindro de 180 lados no lado x = 1",
            prisma(
                DVec3::new(1.0, 0.5, 0.5),
                DVec3::Y,
                DVec3::Z,
                0.1,
                0.1,
                180,
                DVec3::X * 0.3,
            ),
        ),
        (
            "c caixa de z -0,1 a 0,3 no lado x = 1",
            caixa(
                DVec3::new(1.0, 0.4, -0.1),
                DVec3::new(0.2, 0.2, 0.4),
                DQuat::IDENTITY,
            ),
        ),
    ];
    for (nome, vizinha) in vizinhas {
        let (mut m, grupos) = monta_com_bolso(&[vizinha]);
        let alvos = alvos_dos_grupos(&m, &grupos);
        match junta(Caminho::SoNova, &mut m, &alvos) {
            Err(erro) => println!("{nome}: recusada com `{erro}`"),
            Ok(j) => panic!(
                "{nome}: a união tinha de ser recusada, e deu Ok com volume {} m³",
                j.volume_m3
            ),
        }
    }
}

/// `pecas_de_d4` com semente 0xD4, afastamentos 0, 0,00003 e 0,001 m. Ok exige volume a menos de 1e-7 m³ da soma dos três
/// volumes; recusa vale. Com 0 m, todas recusam. Com 0,001 m, pelo menos metade dá Ok. Em debug, 15 casos e 48 lados
/// (em release, 60 e 180).
#[test]
fn tangente_ou_quase_nunca_sai_errada() {
    let (casos, lados) = if cfg!(debug_assertions) {
        (15, 48)
    } else {
        (60, 180)
    };
    for afastamento in [0.0, 0.00003, 0.001] {
        let mut s = Sorteio::com_semente(0xD4);
        let (mut ok, mut recusas, mut prazo) = (0usize, 0usize, 0usize);
        for caso in 0..casos {
            let q = giro(&mut s);
            let ly = 0.3 + s.f() * 0.4;
            let lz = 0.2 + s.f() * 0.5;
            let h = 0.1 + s.f() * 0.2;
            let pecas = pecas_de_d4(q, ly, lz, h, afastamento, lados);
            let esperado: f64 = pecas.iter().map(|p| csg::volume(p)).sum();
            let (mut m, alvos) = monta(&pecas);
            match junta(Caminho::SoNova, &mut m, &alvos) {
                Ok(j) => {
                    confere_ok(&m, &j, esperado, 1e-7);
                    ok += 1;
                }
                Err(ErroJuntar::Livre(ErroLivre::PrazoEstourado)) => {
                    prazo += 1;
                    recusas += 1;
                }
                Err(erro) => {
                    println!("afastamento {afastamento} m, caso {caso}: recusada com `{erro}`");
                    recusas += 1;
                }
            }
        }
        println!(
            "afastamento {afastamento} m: {ok} Ok, {recusas} recusas ({prazo} por prazo) de {casos} casos"
        );
        if afastamento == 0.0 {
            assert_eq!(
                ok, 0,
                "com afastamento 0 m, todas as uniões tinham de recusar"
            );
        }
        if afastamento == 0.001 {
            assert!(
                ok * 2 >= casos,
                "com afastamento 0,001 m, pelo menos metade tinha de dar Ok: {ok} de {casos}"
            );
        }
    }
}

/// Perfil em U no plano xz (x, z), em metros, varrido 0,3 m em y. `e` é a espessura da parede fina sob a ranhura.
fn perfil_em_u(e: f64) -> Vec<DVec3> {
    [
        (0.0, 0.0),
        (0.3, 0.0),
        (0.3, 0.05),
        (0.2, 0.05),
        (0.2, e),
        (0.1, e),
        (0.1, 0.05),
        (0.0, 0.05),
    ]
    .iter()
    .map(|(x, z)| DVec3::new(*x, 0.0, *z))
    .collect()
}

/// A peça em U e o cilindro de 180 lados (raio 0,04 m, altura 0,1 m, centro (0,15; 0,15) m) para −z, encostado por baixo
/// no plano z = 0, girados por `q`. Devolve o modelo e os grupos (peça, cilindro).
fn monta_u_e_cilindro(e: f64, q: DQuat) -> (ModeloLivre, Vec<Id>) {
    let base: Vec<DVec3> = perfil_em_u(e).iter().map(|p| q * *p).collect();
    let altura = q * DVec3::new(0.0, 0.3, 0.0);
    let cilindro = prisma(
        q * DVec3::new(0.15, 0.15, 0.0),
        q * DVec3::X,
        q * DVec3::Y,
        0.04,
        0.04,
        180,
        q * DVec3::new(0.0, 0.0, -0.1),
    );
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = vec![];
    m.operar(None, |x| {
        let mut n = 1000u64;
        peca_de_perfil(x, &mut n, 1, &base, altura);
        grupos.push(1);
        x.next_id = (n + 1) as _;
        grupos.push(csg::to_group(x, &cilindro, "p")?);
        Ok(())
    })
    .expect("montar a peça em U e o cilindro");
    (m, grupos)
}

/// Peça de perfil com parede fina (1; 0,5; 0,1; 0,05 mm) e o cilindro apoiado por baixo. Com 1 e 0,5 mm, tem de dar Ok.
/// Nas outras, Ok certo ou recusa. Cada espessura roda sem giro e com 10 giros da semente 0xD5, pelo mesmo giro para
/// a peça e o cilindro.
#[test]
fn parede_fina_da_propria_peca() {
    let volume = |e: f64| 0.3 * (0.3 * 0.05 - 0.1 * (0.05 - e)) + volume_prisma(180, 0.04, 0.1);
    for (e, tem_de_dar_ok) in [
        (0.001, true),
        (0.0005, true),
        (0.0001, false),
        (0.00005, false),
    ] {
        let mut giros = vec![DQuat::IDENTITY];
        let mut s = Sorteio::com_semente(0xD5);
        for _ in 0..10 {
            giros.push(giro(&mut s));
        }
        for (i, q) in giros.into_iter().enumerate() {
            let (mut m, grupos) = monta_u_e_cilindro(e, q);
            let alvos = alvos_dos_grupos(&m, &grupos);
            match junta(Caminho::SoNova, &mut m, &alvos) {
                Ok(j) => confere_ok(&m, &j, volume(e), FOLGA_M3),
                Err(erro) => assert!(
                    !tem_de_dar_ok,
                    "e = {e} m, giro {i}: tinha de dar Ok, e recusou com `{erro}`"
                ),
            }
        }
    }
}

/// Chapa de 0,6 × 0,4 × 0,018 m com um furo de 24 lados (passante, ou cego de 12 mm aberto em cima) e, no topo, um
/// cilindro de 180 lados (raio 0,05 m, altura 0,1 m) centrado em (0,3; 0,2) m. O furo fica a `sobra` m da borda do
/// cilindro, do lado +x. Devolve o modelo e os grupos (chapa, cilindro).
fn monta_chapa_e_cilindro(
    raio: f64,
    sobra: f64,
    profundidade: Option<f64>,
) -> (ModeloLivre, Vec<Id>) {
    let centro_do_cilindro = DVec3::new(0.3, 0.2, 0.018);
    let centro_do_furo = (0.3 + 0.05 + sobra + raio, 0.2);
    let cilindro = prisma(
        centro_do_cilindro,
        DVec3::X,
        DVec3::Y,
        0.05,
        0.05,
        180,
        DVec3::Z * 0.1,
    );
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = vec![];
    m.operar(None, |x| {
        let mut n = 1000u64;
        chapa_com_furo(x, &mut n, 1, centro_do_furo, raio, profundidade);
        grupos.push(1);
        x.next_id = (n + 1) as _;
        grupos.push(csg::to_group(x, &cilindro, "p")?);
        Ok(())
    })
    .expect("montar a chapa com furo e o cilindro");
    (m, grupos)
}

/// Furo de raio 0,5; 1; 2,5 ou 4 mm, passante ou cego, com o cilindro a 0,2; 1 ou 5 mm da borda do furo. Os 24 casos são Ok,
/// com volume = chapa − furo + cilindro, e os laços internos somados dão 3 no passante e 2 no cego.
#[test]
fn furo_pequeno_perto_da_solda_continua() {
    for passante in [true, false] {
        for raio_mm in [0.5, 1.0, 2.5, 4.0] {
            for sobra_mm in [0.2, 1.0, 5.0] {
                let raio = raio_mm * 1e-3;
                let sobra = sobra_mm * 1e-3;
                let (profundidade, espessura_do_furo) = if passante {
                    (None, 0.018)
                } else {
                    (Some(0.012), 0.012)
                };
                let esperado = 0.6 * 0.4 * 0.018 - volume_prisma(24, raio, espessura_do_furo)
                    + volume_prisma(180, 0.05, 0.1);
                let (mut m, grupos) = monta_chapa_e_cilindro(raio, sobra, profundidade);
                let alvos = alvos_dos_grupos(&m, &grupos);
                let caso = format!(
                    "{} raio {raio_mm} mm, sobra {sobra_mm} mm",
                    if passante { "passante" } else { "cego" }
                );
                let j = junta(Caminho::SoNova, &mut m, &alvos)
                    .unwrap_or_else(|erro| panic!("{caso}: a união recusou com `{erro}`"));
                confere_ok(&m, &j, esperado, FOLGA_M3);
                let laços_esperados = if passante { 3 } else { 2 };
                assert_eq!(
                    lacos_internos(&m, &j),
                    laços_esperados,
                    "{caso}: laços internos"
                );
            }
        }
    }
}

/// Duas chapas com furos (4 furos): V − E + F − laços internos = 2 − 2 × furos = −6.
#[test]
fn euler_das_chapas_furadas() {
    let (mut m, grupos) = duas_chapas_com_furos(2);
    let alvos = alvos_dos_grupos(&m, &grupos);
    let j = junta(Caminho::SoNova, &mut m, &alvos).unwrap_or_else(|erro| panic!("{erro}"));
    let (v, e, f, lacos) = contagem_do_grupo(&m, j.grupo);
    let euler = v as i64 - e as i64 + f as i64 - lacos as i64;
    assert_eq!(euler, 2 - 2 * 4, "V {v}, E {e}, F {f}, laços {lacos}");
}

/// Duas chapas com cem furos: V − E + F − laços internos = 2 − 2 × 100 = −198. Só release.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: em debug a união demora demais (o teste roda sem prazo)"
)]
fn euler_das_chapas_com_cem_furos() {
    let (mut m, grupos) = duas_chapas_com_furos(10);
    let alvos = alvos_dos_grupos(&m, &grupos);
    let j = junta(Caminho::SoNova, &mut m, &alvos).unwrap_or_else(|erro| panic!("{erro}"));
    let (v, e, f, lacos) = contagem_do_grupo(&m, j.grupo);
    let euler = v as i64 - e as i64 + f as i64 - lacos as i64;
    assert_eq!(euler, 2 - 2 * 100, "V {v}, E {e}, F {f}, laços {lacos}");
}

/// Peça com a cor do material `material` em todos os polígonos.
fn com_material(mut peca: Vec<Poly>, material: &str) -> Vec<Poly> {
    for p in &mut peca {
        p.material = Some(material.to_string());
    }
    peca
}

/// Área (m²) por material das faces `faces`, pelo contorno (com os furos descontados).
fn area_por_material(m: &ModeloLivre, faces: &[Id]) -> BTreeMap<String, f64> {
    let mut soma: BTreeMap<String, f64> = BTreeMap::new();
    for f in faces {
        let face = &m.modelo().faces[f];
        let material = face.material.clone().unwrap_or_default();
        *soma.entry(material).or_insert(0.0) += area_pelo_contorno(m.modelo(), face);
    }
    soma
}

/// As faces de `faces` com a normal para cima e todos os vértices no plano `z` (m).
fn faces_no_topo(m: &ModeloLivre, faces: &[Id], z: f64) -> Vec<Id> {
    let modelo = m.modelo();
    faces
        .iter()
        .copied()
        .filter(|f| {
            modelo.normal(*f).z > 0.5
                && modelo.faces[f].outer.iter().all(|v| {
                    modelo
                        .vertices
                        .get(v)
                        .is_some_and(|vx| (vx.p.z - z).abs() < 1e-9)
                })
        })
        .collect()
}

/// As faces de `faces` com a normal igual a `normal` (unitária) e todos os vértices no plano que passa por `ponto` (m).
fn faces_no_plano(m: &ModeloLivre, faces: &[Id], normal: DVec3, ponto: DVec3) -> Vec<Id> {
    let modelo = m.modelo();
    faces
        .iter()
        .copied()
        .filter(|f| {
            modelo.normal(*f).dot(normal) > 0.5
                && modelo.faces[f].outer.iter().all(|v| {
                    modelo
                        .vertices
                        .get(v)
                        .is_some_and(|vx| (vx.p - ponto).dot(normal).abs() < 1e-9)
                })
        })
        .collect()
}

/// Peças com material: como `monta`, mas com os materiais `azul` e `vermelho` na tabela do modelo antes das peças.
fn monta_materiais(pecas: &[Vec<Poly>]) -> (ModeloLivre, Vec<AlvoRef>) {
    let mut m = ModeloLivre::novo();
    let mut grupos: Vec<Id> = vec![];
    m.operar(None, |x| {
        for nome in ["azul", "vermelho"] {
            x.materials.entry(nome.to_string()).or_insert(Material {
                color: [0.5, 0.5, 0.5],
                opacity: 1.0,
                ..Default::default()
            });
        }
        for p in pecas {
            grupos.push(csg::to_group(x, p, "p")?);
        }
        Ok(())
    })
    .expect("montar as peças com material");
    let alvos = alvos_dos_grupos(&m, &grupos);
    (m, alvos)
}

/// Uma união de peças com material, pelo `caminho`, com o modelo.
fn une_materiais(caminho: Caminho, pecas: &[Vec<Poly>]) -> (ModeloLivre, Juntado) {
    let (mut m, alvos) = monta_materiais(pecas);
    let j = junta(caminho, &mut m, &alvos)
        .unwrap_or_else(|erro| panic!("{caminho:?}: a união recusou com `{erro}`"));
    (m, j)
}

/// Materiais ficam com cada peça: (a) chapa azul com cilindro vermelho em cima; (b) duas caixas lado a lado com os topos no
/// mesmo plano; (c) duas caixas que se sobrepõem 0,05 m, topos no mesmo plano: a área do topo por material é a de `SoHoje`,
/// e o topo fica em duas faces. Folga 1e-8 m².
#[test]
fn materiais_ficam_com_cada_peca() {
    // (a) chapa azul de 0,6 × 0,4 × 0,018 m e cilindro vermelho de 180 lados, raio 0,05 m, altura 0,1 m, em cima.
    let chapa = com_material(
        caixa(DVec3::ZERO, DVec3::new(0.6, 0.4, 0.018), DQuat::IDENTITY),
        "azul",
    );
    let cilindro = com_material(
        prisma(
            DVec3::new(0.3, 0.2, 0.018),
            DVec3::X,
            DVec3::Y,
            0.05,
            0.05,
            180,
            DVec3::Z * 0.1,
        ),
        "vermelho",
    );
    let (m, j) = une_materiais(Caminho::SoNova, &[chapa, cilindro]);
    let areas = area_por_material(&m, &j.faces);
    let n = 180.0;
    let lateral = n * 2.0 * 0.05 * (PI / n).sin() * 0.1;
    let base_do_cilindro = volume_prisma(180, 0.05, 1.0);
    let vermelho = lateral + base_do_cilindro;
    let azul = 2.0 * 0.6 * 0.4 + 2.0 * (0.6 + 0.4) * 0.018 - base_do_cilindro;
    let obtido_vermelho = areas.get("vermelho").copied().unwrap_or(0.0);
    let obtido_azul = areas.get("azul").copied().unwrap_or(0.0);
    assert!(
        (obtido_vermelho - vermelho).abs() <= 1e-8,
        "vermelho: {obtido_vermelho} m² contra {vermelho} m²"
    );
    assert!(
        (obtido_azul - azul).abs() <= 1e-8,
        "azul: {obtido_azul} m² contra {azul} m²"
    );

    // (b) duas caixas de 0,2 m lado a lado, topos no plano z = 0,2 m: duas faces no topo, uma de cada material.
    let a = com_material(
        caixa(DVec3::ZERO, DVec3::splat(0.2), DQuat::IDENTITY),
        "azul",
    );
    let b = com_material(
        caixa(
            DVec3::new(0.2, 0.0, 0.0),
            DVec3::splat(0.2),
            DQuat::IDENTITY,
        ),
        "vermelho",
    );
    let (m, j) = une_materiais(Caminho::SoNova, &[a, b]);
    let topo = faces_no_topo(&m, &j.faces, 0.2);
    let materiais: BTreeSet<String> = topo
        .iter()
        .map(|f| m.modelo().faces[f].material.clone().unwrap_or_default())
        .collect();
    assert_eq!(topo.len(), 2, "o topo tem de ficar em duas faces");
    assert_eq!(
        materiais,
        BTreeSet::from(["azul".to_string(), "vermelho".to_string()]),
        "uma face de cada material"
    );

    // (c) duas caixas de 0,2 m que se sobrepõem 0,05 m, topos em z = 0,2 m: a área do topo por material é a de `SoHoje`.
    let a = com_material(
        caixa(DVec3::ZERO, DVec3::splat(0.2), DQuat::IDENTITY),
        "azul",
    );
    let b = com_material(
        caixa(
            DVec3::new(0.15, 0.0, 0.0),
            DVec3::splat(0.2),
            DQuat::IDENTITY,
        ),
        "vermelho",
    );
    let (m_nova, j_nova) = une_materiais(Caminho::SoNova, &[a.clone(), b.clone()]);
    let (m_hoje, j_hoje) = une_materiais(Caminho::SoHoje, &[a, b]);
    let topo_nova = faces_no_topo(&m_nova, &j_nova.faces, 0.2);
    let area_nova = area_por_material(&m_nova, &topo_nova);
    let area_hoje = area_por_material(&m_hoje, &faces_no_topo(&m_hoje, &j_hoje.faces, 0.2));
    assert_eq!(topo_nova.len(), 2, "o topo tem de ficar em duas faces");
    for material in ["azul", "vermelho"] {
        let nova = area_nova.get(material).copied().unwrap_or(0.0);
        let hoje = area_hoje.get(material).copied().unwrap_or(0.0);
        assert!(
            (nova - hoje).abs() <= 1e-8,
            "{material}: {nova} m² no topo contra {hoje} m² de SoHoje"
        );
    }
    let soma_nova: f64 = area_nova.values().sum();
    assert!(
        (soma_nova - 0.35 * 0.2).abs() <= 1e-8,
        "soma das áreas do topo: {soma_nova} m² contra 0,07 m²"
    );
}

/// Lados do cilindro do pé rente: 180 em release, 48 em debug (ver `cor_do_pe_que_atravessa_o_tampo_rente`).
fn lados_do_pe() -> usize {
    if cfg!(debug_assertions) { 48 } else { 180 }
}

/// Giros do pé rente: o primeiro sem giro, e os outros da semente 0xC0. `total` giros ao todo.
fn giros_do_pe(total: usize) -> Vec<DQuat> {
    let mut giros = vec![DQuat::IDENTITY];
    let mut s = Sorteio::com_semente(0xC0);
    for _ in 1..total {
        giros.push(giro(&mut s));
    }
    giros
}

/// As peças do pé rente girado por `q`: a chapa de 0,6 × 0,4 × 0,018 m e o cilindro de `n` lados, raio 0,05 m, centro
/// (0,3; 0,2) m, de z = −0,3 m até z = 0,018 m, com o topo rente ao da chapa. Com `colorido`, a chapa é azul e o cilindro
/// vermelho.
fn pecas_do_pe(q: DQuat, n: usize, colorido: bool) -> (Vec<Poly>, Vec<Poly>) {
    let base: Vec<DVec3> = (0..n)
        .map(|k| {
            let a = 2.0 * PI * k as f64 / n as f64;
            DVec3::new(0.3 + 0.05 * a.cos(), 0.2 + 0.05 * a.sin(), -0.3)
        })
        .collect();
    let mut chapa = caixa(DVec3::ZERO, DVec3::new(0.6, 0.4, 0.018), q);
    let mut cilindro = prisma_de(q, &base, DVec3::Z * (0.3 + 0.018));
    if colorido {
        chapa = com_material(chapa, "azul");
        cilindro = com_material(cilindro, "vermelho");
    }
    (chapa, cilindro)
}

/// Cor da parte comum com um pé que atravessa o tampo rente: chapa azul de 0,6 × 0,4 × 0,018 m e cilindro vermelho de 180
/// lados (48 em debug), raio 0,05 m, centro (0,3; 0,2) m, de z = −0,3 m até z = 0,018 m. Cada giro vale para a chapa e o
/// cilindro: 40 giros em release e 8 em debug (o primeiro sem giro), nas duas ordens. Toda união dá Ok, com o volume certo
/// (1e-9 m³), e sai com a cor exata: áreas a 1e-8 m²; na ordem (cilindro, chapa), também uma face de cada.
#[test]
fn cor_do_pe_que_atravessa_o_tampo_rente() {
    let n = lados_do_pe();
    let giros_total: usize = if cfg!(debug_assertions) { 8 } else { 40 };
    let disco = volume_prisma(n, 0.05, 1.0);
    let volume = 0.6 * 0.4 * 0.018 + volume_prisma(n, 0.05, 0.3);
    for (i, q) in giros_do_pe(giros_total).into_iter().enumerate() {
        let (chapa, cilindro) = pecas_do_pe(q, n, true);
        let normal_topo = q * DVec3::Z;
        let ponto_topo = q * DVec3::new(0.0, 0.0, 0.018);

        let (m, j) = une_materiais(Caminho::SoNova, &[chapa.clone(), cilindro.clone()]);
        confere_ok(&m, &j, volume, FOLGA_M3);
        let topo = faces_no_plano(&m, &j.faces, normal_topo, ponto_topo);
        let areas = area_por_material(&m, &topo);
        let azul = areas.get("azul").copied().unwrap_or(0.0);
        let vermelho = areas.get("vermelho").copied().unwrap_or(0.0);
        assert!(
            (azul - 0.24).abs() <= 1e-8 && vermelho.abs() <= 1e-8,
            "giro {i}, (chapa, cilindro): azul {azul} m² contra 0,24 m², vermelho {vermelho} m²"
        );

        let (m, j) = une_materiais(Caminho::SoNova, &[cilindro, chapa]);
        confere_ok(&m, &j, volume, FOLGA_M3);
        let topo = faces_no_plano(&m, &j.faces, normal_topo, ponto_topo);
        let areas = area_por_material(&m, &topo);
        let azul = areas.get("azul").copied().unwrap_or(0.0);
        let vermelho = areas.get("vermelho").copied().unwrap_or(0.0);
        assert_eq!(
            topo.len(),
            2,
            "giro {i}, (cilindro, chapa): uma face de cada"
        );
        assert!(
            (vermelho - disco).abs() <= 1e-8 && (azul - (0.24 - disco)).abs() <= 1e-8,
            "giro {i}, (cilindro, chapa): azul {azul} m², vermelho {vermelho} m² contra {disco} m²"
        );
    }
}

/// A mesma forma do pé rente, sem material, nos mesmos giros e nas duas ordens: todas dão Ok em `SoNova` e em
/// `HojeDepoisNova`, com o volume certo (1e-9 m³). Em release, 180 lados e 40 giros; em debug, 48 lados e 8 giros.
#[test]
fn pe_rente_girado_sem_cor() {
    let n = lados_do_pe();
    let giros_total: usize = if cfg!(debug_assertions) { 8 } else { 40 };
    let volume = 0.6 * 0.4 * 0.018 + volume_prisma(n, 0.05, 0.3);
    for caminho in [Caminho::SoNova, Caminho::HojeDepoisNova] {
        for (i, q) in giros_do_pe(giros_total).into_iter().enumerate() {
            let (chapa, cilindro) = pecas_do_pe(q, n, false);
            for pecas in [
                vec![chapa.clone(), cilindro.clone()],
                vec![cilindro, chapa.clone()],
            ] {
                let (mut m, alvos) = monta(&pecas);
                let j = junta(caminho, &mut m, &alvos).unwrap_or_else(|erro| {
                    panic!("giro {i}, {caminho:?}: a união recusou com `{erro}`")
                });
                confere_ok(&m, &j, volume, FOLGA_M3);
            }
        }
    }
}

/// Uma união em `SoNova` das peças dadas: o volume (m³) do resultado, ou a mensagem do erro.
fn volume_ou_erro(pecas: &[Vec<Poly>]) -> Result<f64, String> {
    let (mut m, alvos) = monta_materiais(pecas);
    junta(Caminho::SoNova, &mut m, &alvos)
        .map(|j| j.volume_m3)
        .map_err(|erro| erro.to_string())
}

/// Os casos dos tipos 2 a 6 (sementes de `juntar_curvas.rs`, 0x5eed + tipo; 60 casos em release e 10 em debug, com o pulo de
/// cilindros de mais de 48 lados em debug) dão o mesmo na `SoNova` sem material e com a primeira peça azul e a segunda
/// vermelha: os dois Ok, com volumes a menos de 1e-9 m³ um do outro, ou o mesmo erro. Imprime as diferenças.
#[test]
fn duas_cores_nao_mudam_o_que_a_uniao_aceita() {
    const LADOS_MAX_DEBUG: usize = 48;
    let casos = if cfg!(debug_assertions) { 10 } else { 60 };
    let mut diferencas: Vec<String> = Vec::new();
    for tipo in 2..=6u8 {
        let mut s = Sorteio::com_semente(0x5eed + u64::from(tipo));
        for i in 0..casos {
            let caso = loop {
                let caso = caso_de_dois(gera_tipo(tipo, &mut s));
                let grande = caso
                    .pecas
                    .iter()
                    .any(|p| p.len().saturating_sub(2) > LADOS_MAX_DEBUG);
                if !cfg!(debug_assertions) || !grande {
                    break caso;
                }
            };
            let com_cor: Vec<Vec<Poly>> = caso
                .pecas
                .iter()
                .enumerate()
                .map(|(k, p)| com_material(p.clone(), if k == 0 { "azul" } else { "vermelho" }))
                .collect();
            let sem = volume_ou_erro(&caso.pecas);
            let cor = volume_ou_erro(&com_cor);
            let igual = match (&sem, &cor) {
                (Ok(a), Ok(b)) => (a - b).abs() < 1e-9,
                (Err(a), Err(b)) => a == b,
                _ => false,
            };
            if !igual {
                diferencas.push(format!(
                    "tipo {tipo}, caso {i}: sem cor {sem:?}, com cor {cor:?}"
                ));
            }
        }
    }
    println!(
        "duas cores: {} diferença(s) em {} casos por tipo",
        diferencas.len(),
        casos
    );
    for d in &diferencas {
        println!("{d}");
    }
    assert!(
        diferencas.is_empty(),
        "as cores mudaram o que a união aceita: {} caso(s)",
        diferencas.len()
    );
}

/// Caixa oca de `tests/juntar.rs` (`j20_vazio_dentro_vai_junto`): caixa de 1 m com um vazio de 0,2 m no meio, mais um
/// cilindro de 180 lados (raio 0,05 m, altura 0,1 m) encostado no topo, em (0,5; 0,5) m. Ok, com volume = caixa − vazio +
/// cilindro.
#[test]
fn peca_com_vazio_guarda_o_vazio() {
    let mut m = ModeloLivre::novo();
    let outer = caixa_em_grupo(&mut m, DVec3::ZERO, [1.0, 1.0, 1.0]);
    let faces_fora = faces_do(&m, outer);
    let antes = ids(&m);
    let d = desenho::desenhar_retangulo(
        &mut m,
        None,
        [
            DVec3::new(0.4, 0.4, 0.4),
            DVec3::new(0.6, 0.4, 0.4),
            DVec3::new(0.6, 0.6, 0.4),
            DVec3::new(0.4, 0.6, 0.4),
        ],
        None,
    )
    .expect("vazio");
    puxa(&mut m, d.faces[0], 0.2);
    let vazio: Vec<Id> = ids(&m).difference(&antes).copied().collect();
    // faces do vazio no grupo da caixa, com a frente para dentro do vazio
    m.operar(None, |x| {
        for f in &vazio {
            let face = x.faces.get_mut(f).expect("face do vazio");
            face.group = Some(outer);
            face.reverse();
        }
        Ok(())
    })
    .expect("vazio no grupo");
    let cilindro = prisma(
        DVec3::new(0.5, 0.5, 1.0),
        DVec3::X,
        DVec3::Y,
        0.05,
        0.05,
        180,
        DVec3::Z * 0.1,
    );
    let mut cil = 0;
    m.operar(None, |x| {
        cil = csg::to_group(x, &cilindro, "p")?;
        Ok(())
    })
    .expect("cilindro");
    let face_da_caixa = *faces_fora.iter().next().expect("face da caixa");
    let alvos = [
        AlvoRef::Face(face_da_caixa),
        alvos_dos_grupos(&m, &[cil])[0],
    ];
    let esperado = 1.0 - 0.2 * 0.2 * 0.2 + volume_prisma(180, 0.05, 0.1);
    let j = junta(Caminho::SoNova, &mut m, &alvos)
        .unwrap_or_else(|erro| panic!("a união recusou com `{erro}`"));
    confere_ok(&m, &j, esperado, FOLGA_M3);
}

/// Ids das faces do modelo.
fn ids(m: &ModeloLivre) -> BTreeSet<Id> {
    m.modelo().faces.keys().copied().collect()
}

/// Puxa a face para o lado da normal (`h` m).
fn puxa(m: &mut ModeloLivre, face: Id, h: f64) {
    let s = if m.modelo().normal(face).z > 0.0 {
        h
    } else {
        -h
    };
    puxar(m, face, s, None).expect("puxar");
}

/// Caixa de canto `o` e medidas `l` (m), feita como em `tests/juntar.rs`: um retângulo puxado, num grupo próprio.
fn caixa_em_grupo(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> Id {
    let antes = ids(m);
    let cantos = [
        o,
        o + DVec3::new(l[0], 0.0, 0.0),
        o + DVec3::new(l[0], l[1], 0.0),
        o + DVec3::new(0.0, l[1], 0.0),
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

/// Cilindros que se cruzam na origem (x, raio 0,05 m; y, raio 0,04 m; comprimento 0,5 m, 96 lados; 48 em debug), e uma
/// caixa de 0,1 × 0,2 × 0,2 m encostada na ponta do cilindro x (x = 0,25 m). Volume = soma − vol_cort dos cilindros,
/// folga 1e-8 m³, nas ordens (x, y, caixa) e (caixa, x, y).
#[test]
fn cruzados_e_depois_uma_que_encosta() {
    let lados = if cfg!(debug_assertions) { 48 } else { 96 };
    let cilindro_x = prisma(
        DVec3::new(-0.25, 0.0, 0.0),
        DVec3::Y,
        DVec3::Z,
        0.05,
        0.05,
        lados,
        DVec3::X * 0.5,
    );
    let cilindro_y = prisma(
        DVec3::new(0.0, -0.25, 0.0),
        DVec3::X,
        DVec3::Z,
        0.04,
        0.04,
        lados,
        DVec3::Y * 0.5,
    );
    let caixa_na_ponta = caixa(
        DVec3::new(0.25, -0.1, -0.1),
        DVec3::new(0.1, 0.2, 0.2),
        DQuat::IDENTITY,
    );
    let esperado =
        v1(&cilindro_x) + v1(&cilindro_y) - vol_cort(&cilindro_x, &cilindro_y) + 0.1 * 0.2 * 0.2;
    let ordens: [Vec<Vec<Poly>>; 2] = [
        vec![
            cilindro_x.clone(),
            cilindro_y.clone(),
            caixa_na_ponta.clone(),
        ],
        vec![caixa_na_ponta, cilindro_x, cilindro_y],
    ];
    for pecas in ordens {
        let (mut m, alvos) = monta(&pecas);
        let j = junta(Caminho::SoNova, &mut m, &alvos)
            .unwrap_or_else(|erro| panic!("a união recusou com `{erro}`"));
        confere_ok(&m, &j, esperado, 1e-8);
    }
}

/// Pinta todas as peças de `ps` com o material `cor`.
fn pinta(ps: &mut [Poly], cor: &str) {
    for p in ps {
        p.material = Some(cor.to_string());
    }
}

/// As peças `ps` giradas por `q` em volta da origem. Mesmo volume e mesmo material de cada polígono.
fn girada(ps: &[Poly], q: DQuat) -> Vec<Poly> {
    ps.iter()
        .filter_map(|p| Poly::new(p.pts.iter().map(|v| q * *v).collect(), p.material.clone()))
        .collect()
}

/// Uma chapa de 0,4 × 0,3 × 0,02 m (canto na origem), com `cor_da_chapa`, e um cilindro de raio 0,05 m, `lados` lados, em
/// cima dela, no centro do topo, com `cor_do_cilindro`. Devolve as duas peças.
fn chapa_e_cilindro_em_cima(
    lados: usize,
    cor_da_chapa: &str,
    cor_do_cilindro: &str,
) -> Vec<Vec<Poly>> {
    let mut chapa = caixa(DVec3::ZERO, DVec3::new(0.4, 0.3, 0.02), DQuat::IDENTITY);
    let mut cilindro = prisma(
        DVec3::new(0.2, 0.15, 0.02),
        DVec3::X,
        DVec3::Y,
        0.05,
        0.05,
        lados,
        DVec3::Z * 0.1,
    );
    pinta(&mut chapa, cor_da_chapa);
    pinta(&mut cilindro, cor_do_cilindro);
    vec![chapa, cilindro]
}

/// Chapa azul com cilindro vermelho em cima (96 lados em release, 32 em debug). Dentro de `com_falha_na_cor`, a primeira
/// tentativa com cor dá `SemPecaFechada` e a segunda, sem cor, é a que vale: Ok, com o volume da soma (as duas peças só
/// se encostam).
#[test]
fn chapa_azul_com_cilindro_vermelho_passa_pela_segunda_tentativa() {
    zerar_segundas_sem_cor();
    let lados = if cfg!(debug_assertions) { 32 } else { 96 };
    let pecas = chapa_e_cilindro_em_cima(lados, "azul", "vermelho");
    let esperado = v1(&pecas[0]) + v1(&pecas[1]);
    let (mut m, alvos) = monta_materiais(&pecas);
    let j = com_falha_na_cor(|| junta(Caminho::SoNova, &mut m, &alvos)).unwrap_or_else(|erro| {
        panic!("com a primeira tentativa com cor recusada, a segunda tinha de dar Ok: `{erro}`")
    });
    confere_ok(&m, &j, esperado, FOLGA_M3);
    assert_eq!(
        segundas_sem_cor(),
        1,
        "a segunda tentativa, sem cor, tinha de rodar uma vez"
    );
}

/// Com uma cor só (azul nas duas peças), o gancho não muda nada: a primeira tentativa já dá Ok, e a segunda não existe.
#[test]
fn com_uma_cor_so_o_gancho_nao_muda_nada() {
    zerar_segundas_sem_cor();
    let lados = if cfg!(debug_assertions) { 32 } else { 96 };
    let pecas = chapa_e_cilindro_em_cima(lados, "azul", "azul");
    let esperado = v1(&pecas[0]) + v1(&pecas[1]);
    let (mut m, alvos) = monta_materiais(&pecas);
    let j = com_falha_na_cor(|| junta(Caminho::SoNova, &mut m, &alvos)).unwrap_or_else(|erro| {
        panic!("com uma cor só, o gancho não tinha de recusar nada: `{erro}`")
    });
    confere_ok(&m, &j, esperado, FOLGA_M3);
    assert_eq!(
        segundas_sem_cor(),
        0,
        "com uma cor só, não tinha de haver segunda tentativa"
    );
}

/// Tampo de 0,6 × 0,4 × 0,018 m com quatro pés rentes: cilindros de raio 0,02 m, a 0,06 m dos cantos, de z = −0,3 m a
/// z = 0,018 m (o topo de cada pé fica rente ao topo do tampo). 96 lados em release, 32 em debug. Cada giro (semente
/// 0x7A9) gira o conjunto inteiro; 20 giros em release, 4 em debug. Em `SoNova`, todos têm de dar Ok, com o volume a
/// 1e-9 m³ de tampo + pés − trechos comuns (cada pé tira do tampo o cilindro de 0,018 m que está dentro dele).
#[test]
fn tampo_com_quatro_pes_rentes_em_todos_os_giros() {
    let lados = if cfg!(debug_assertions) { 32 } else { 96 };
    let giros = if cfg!(debug_assertions) { 4 } else { 20 };
    let raio = 0.02;
    let base_z = -0.3;
    let altura_do_pe = 0.018 - base_z;
    let esperado = 0.6 * 0.4 * 0.018
        + 4.0 * (volume_prisma(lados, raio, altura_do_pe) - volume_prisma(lados, raio, 0.018));
    let centros = [(0.06, 0.06), (0.54, 0.06), (0.06, 0.34), (0.54, 0.34)];
    let mut s = Sorteio::com_semente(0x7A9);
    let mut recusas = Vec::new();
    for i in 0..giros {
        let q = giro(&mut s);
        let tampo = caixa(DVec3::ZERO, DVec3::new(0.6, 0.4, 0.018), DQuat::IDENTITY);
        let mut pecas = vec![girada(&tampo, q)];
        for (x, y) in centros {
            let pe = prisma(
                DVec3::new(x, y, base_z),
                DVec3::X,
                DVec3::Y,
                raio,
                raio,
                lados,
                DVec3::Z * altura_do_pe,
            );
            pecas.push(girada(&pe, q));
        }
        let (mut m, alvos) = monta(&pecas);
        match junta(Caminho::SoNova, &mut m, &alvos) {
            Ok(j) => confere_ok(&m, &j, esperado, FOLGA_M3),
            Err(erro) => recusas.push(format!("giro {i}: `{erro}`")),
        }
    }
    assert!(
        recusas.is_empty(),
        "{} de {giros} giros recusados: {}",
        recusas.len(),
        recusas.join("; ")
    );
}
