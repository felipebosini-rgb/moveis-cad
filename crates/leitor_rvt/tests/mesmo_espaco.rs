//! Testes da medida "mesmo espaço" com IFCs pequenos escritos aqui (texto STEP). Nenhum arquivo real.

use std::collections::BTreeSet;

use leitor_ifc::{Opcoes, OpcoesConversao, converter, ler_bytes};
use leitor_rvt::comparacao::{Lado, Resultado, Tolerancias, comparar};
use leitor_rvt::mesmo_espaco::{MesmoEspaco, Motivo, ParedeErrada};

/// Um sólido de um elemento, em mm, no sistema da cena.
#[derive(Clone)]
enum Forma {
    /// Contorno no plano, da cota de baixo à de cima.
    Prisma(Vec<[f64; 2]>, f64, f64),
    /// Contorno em elevação (x, z), de y0 a y1: topo inclinado.
    Elevacao(Vec<[f64; 2]>, f64, f64),
    /// Triângulos soltos (malha aberta, face virada).
    Malha(Vec<[[f64; 3]; 3]>),
}

#[derive(Clone)]
struct Elemento {
    classe: &'static str,
    guid: u32,
    formas: Vec<Forma>,
}

fn parede(guid: u32, formas: Vec<Forma>) -> Elemento {
    Elemento {
        classe: "IFCWALL",
        guid,
        formas,
    }
}

fn ret(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Caixa de z0 a z1.
fn caixa(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Forma {
    Forma::Prisma(ret(x[0], y[0], x[1], y[1]), z[0], z[1])
}

/// Os 12 triângulos de uma caixa, com as faces para fora. Os dois últimos são o topo.
fn triangulos(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Vec<[[f64; 3]; 3]> {
    let v = |i: usize| [x[i & 1], y[(i >> 1) & 1], z[(i >> 2) & 1]];
    [
        [0, 2, 1],
        [1, 2, 3],
        [0, 1, 4],
        [1, 5, 4],
        [1, 3, 5],
        [3, 7, 5],
        [3, 2, 7],
        [2, 6, 7],
        [2, 0, 6],
        [0, 4, 6],
        [4, 5, 6],
        [5, 7, 6],
    ]
    .iter()
    .map(|t| t.map(v))
    .collect()
}

/// Gira a cena inteira em torno da origem e desloca.
fn girada(cena: &[Elemento], graus: f64, desloca: [f64; 2]) -> Vec<Elemento> {
    let (s, c) = graus.to_radians().sin_cos();
    let g = |x: f64, y: f64| [c * x - s * y + desloca[0], s * x + c * y + desloca[1]];
    let mut nova = cena.to_vec();
    for f in nova.iter_mut().flat_map(|e| e.formas.iter_mut()) {
        match f {
            Forma::Prisma(p, ..) => {
                for q in p {
                    *q = g(q[0], q[1]);
                }
            }
            Forma::Malha(t) => {
                for p in t.iter_mut().flatten() {
                    let q = g(p[0], p[1]);
                    (p[0], p[1]) = (q[0], q[1]);
                }
            }
            Forma::Elevacao(..) => panic!("a elevação não é girada nestes testes"),
        }
    }
    nova
}

fn guid(n: u32) -> String {
    format!("0{n:021}")
}

struct Ifc(Vec<String>);

impl Ifc {
    fn add(&mut self, corpo: String) -> u32 {
        let id = self.0.len() as u32 + 1;
        self.0.push(format!("#{id}={corpo};"));
        id
    }

    fn perfil(&mut self, pontos: &[[f64; 2]]) -> u32 {
        let mut ids: Vec<String> = pontos
            .iter()
            .map(|p| {
                format!(
                    "#{}",
                    self.add(format!("IFCCARTESIANPOINT(({:.6},{:.6}))", p[0], p[1]))
                )
            })
            .collect();
        ids.push(ids[0].clone());
        let linha = self.add(format!("IFCPOLYLINE(({}))", ids.join(",")));
        self.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{linha})"))
    }

    /// Extrusão do perfil a partir de `origem`, com o eixo e o x do plano dados.
    fn extrusao(&mut self, perfil: u32, origem: [f64; 3], eixo: &str, x: &str, altura: f64) -> u32 {
        let o = self.add(format!(
            "IFCCARTESIANPOINT(({:.6},{:.6},{:.6}))",
            origem[0], origem[1], origem[2]
        ));
        let z = self.add(format!("IFCDIRECTION(({eixo}))"));
        let x = self.add(format!("IFCDIRECTION(({x}))"));
        let pos = self.add(format!("IFCAXIS2PLACEMENT3D(#{o},#{z},#{x})"));
        let dir = self.add("IFCDIRECTION((0.,0.,1.))".to_string());
        self.add(format!(
            "IFCEXTRUDEDAREASOLID(#{perfil},#{pos},#{dir},{altura:.6})"
        ))
    }

    fn forma(&mut self, forma: &Forma) -> u32 {
        match forma {
            Forma::Prisma(p, z0, z1) => {
                let perfil = self.perfil(p);
                self.extrusao(perfil, [0.0, 0.0, *z0], "0.,0.,1.", "1.,0.,0.", z1 - z0)
            }
            // Plano (x, z): o eixo da extrusão é -y, e sai de y1.
            Forma::Elevacao(p, y0, y1) => {
                let perfil = self.perfil(p);
                self.extrusao(perfil, [0.0, *y1, 0.0], "0.,-1.,0.", "1.,0.,0.", y1 - y0)
            }
            Forma::Malha(t) => {
                let pontos: Vec<String> = t
                    .iter()
                    .flatten()
                    .map(|p| format!("({:.6},{:.6},{:.6})", p[0], p[1], p[2]))
                    .collect();
                let faces: Vec<String> = (0..t.len())
                    .map(|k| format!("({},{},{})", 3 * k + 1, 3 * k + 2, 3 * k + 3))
                    .collect();
                let lista = self.add(format!("IFCCARTESIANPOINTLIST3D(({}))", pontos.join(",")));
                self.add(format!(
                    "IFCTRIANGULATEDFACESET(#{lista},$,$,({}),$)",
                    faces.join(",")
                ))
            }
        }
    }
}

/// O IFC da cena: um pavimento, elementos com placement na origem.
fn ifc(cena: &[Elemento]) -> String {
    let mut f = Ifc(Vec::new());
    let u = f.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)".to_string());
    let us = f.add(format!("IFCUNITASSIGNMENT((#{u}))"));
    let o = f.add("IFCCARTESIANPOINT((0.,0.,0.))".to_string());
    let eixo = f.add(format!("IFCAXIS2PLACEMENT3D(#{o},$,$)"));
    let ctx = f.add(format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#{eixo},$)"
    ));
    let projeto = f.add(format!(
        "IFCPROJECT('{}',$,'P',$,$,$,$,(#{ctx}),#{us})",
        guid(900)
    ));
    let pl = f.add(format!("IFCLOCALPLACEMENT($,#{eixo})"));
    let site = f.add(format!(
        "IFCSITE('{}',$,'S',$,$,#{pl},$,$,.ELEMENT.,$,$,$,$,$)",
        guid(901)
    ));
    let predio = f.add(format!(
        "IFCBUILDING('{}',$,'E',$,$,#{pl},$,$,.ELEMENT.,$,$,$)",
        guid(902)
    ));
    let piso = f.add(format!(
        "IFCBUILDINGSTOREY('{}',$,'Terreo',$,$,#{pl},$,$,.ELEMENT.,0.)",
        guid(903)
    ));
    for (k, (pai, filho)) in [(projeto, site), (site, predio), (predio, piso)]
        .into_iter()
        .enumerate()
    {
        f.add(format!(
            "IFCRELAGGREGATES('{}',$,$,$,#{pai},(#{filho}))",
            guid(910 + k as u32)
        ));
    }
    let mut ids = Vec::new();
    for e in cena {
        let itens: Vec<String> = e
            .formas
            .iter()
            .map(|s| format!("#{}", f.forma(s)))
            .collect();
        let tipo = match e.formas[0] {
            Forma::Malha(_) => "Tessellation",
            _ => "SweptSolid",
        };
        let rep = f.add(format!(
            "IFCSHAPEREPRESENTATION(#{ctx},'Body','{tipo}',({}))",
            itens.join(",")
        ));
        let pds = f.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
        ids.push(format!(
            "#{}",
            f.add(format!(
                "{}('{}',$,'X',$,$,#{pl},#{pds},$,$)",
                e.classe,
                guid(e.guid)
            ))
        ));
    }
    f.add(format!(
        "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#{piso})",
        guid(920),
        ids.join(",")
    ));
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
FILE_NAME('t.ifc','2026-01-01T00:00:00',(''),(''),'','T','');\nFILE_SCHEMA(('IFC4'));\n\
ENDSEC;\nDATA;\n{}\nENDSEC;\nEND-ISO-10303-21;\n",
        f.0.join("\n")
    )
}

fn resultado(teste: &[Elemento], referencia: &[Elemento]) -> Resultado {
    let ler = |cena: &[Elemento]| {
        let l = ler_bytes(
            ifc(cena).into_bytes(),
            &Opcoes {
                gerar_geometria: true,
                leituras_simultaneas_maximas: usize::MAX,
                ..Opcoes::default()
            },
        )
        .expect("ler o IFC de teste");
        let c = converter(
            &l,
            &OpcoesConversao {
                leituras_simultaneas_maximas: usize::MAX,
                ..OpcoesConversao::default()
            },
        )
        .expect("converter o IFC de teste");
        assert_eq!(
            l.malhas.len(),
            cena.len(),
            "todo elemento da cena tem malha"
        );
        (l, c)
    };
    let (lt, ct) = ler(teste);
    let (lr, cr) = ler(referencia);
    comparar(
        Lado {
            leitura: &lt,
            conversao: &ct,
        },
        Lado {
            leitura: &lr,
            conversao: &cr,
        },
        &BTreeSet::new(),
        &Tolerancias::default(),
    )
    .expect("comparar")
}

fn medir(teste: &[Elemento], referencia: &[Elemento]) -> MesmoEspaco {
    resultado(teste, referencia).mesmo_espaco
}

/// A única errada da medida.
fn unica(m: &MesmoEspaco) -> &ParedeErrada {
    assert_eq!(m.erradas.len(), 1, "{:?}", m.erradas);
    &m.erradas[0]
}

fn perto(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

const ALTURA: [f64; 2] = [0.0, 3000.0];

/// Canto em L com paredes de 200 mm: a horizontal vai até a face de fora e a vertical para nela.
fn canto() -> Vec<Elemento> {
    vec![
        parede(1, vec![caixa([0.0, 4000.0], [0.0, 200.0], ALTURA)]),
        parede(2, vec![caixa([3800.0, 4000.0], [200.0, 3000.0], ALTURA)]),
    ]
}

/// O mesmo canto repartido ao contrário: a vertical vai até a face de fora.
fn canto_trocado() -> Vec<Elemento> {
    vec![
        parede(1, vec![caixa([0.0, 3800.0], [0.0, 200.0], ALTURA)]),
        parede(2, vec![caixa([3800.0, 4000.0], [0.0, 3000.0], ALTURA)]),
    ]
}

#[test]
fn cena_igual_esta_toda_certa() {
    let m = medir(&canto(), &canto());
    assert_eq!((m.certas, m.total(), m.certas_com_outra_caixa), (2, 2, 0));
    assert!(m.erradas.is_empty(), "{:?}", m.erradas);
    assert_eq!(m.percentual(), Some(100.0));
    assert_eq!((m.sobreposicoes_teste, m.sobreposicoes_referencia), (0, 0));
}

#[test]
fn canto_trocado_passa_e_a_medida_antiga_so_informa() {
    let r = resultado(&canto_trocado(), &canto());
    let m = &r.mesmo_espaco;
    assert_eq!((m.certas, m.certas_com_outra_caixa), (2, 2));
    // A medida antiga continua dizendo que as duas não batem, sem reprovar.
    assert_eq!(r.grupos[0].casados, 0);
    assert_eq!(r.erros_por_classe.get("parede"), Some(&2));
    assert_eq!(r.erros_silenciosos_que_reprovam(), 0);
    let motivos = r.reprovacoes();
    assert!(
        !motivos
            .iter()
            .any(|x| x.starts_with("parede:") || x.contains("silencioso")),
        "{motivos:?}"
    );
}

#[test]
fn canto_trocado_passa_na_diagonal() {
    for graus in [17.0, 45.0, 73.5, 211.0] {
        let lugar = [12_345.6, -7_654.3];
        let m = medir(
            &girada(&canto_trocado(), graus, lugar),
            &girada(&canto(), graus, lugar),
        );
        assert_eq!(m.certas, 2, "a {graus} graus: {:?}", m.erradas);
    }
}

/// O limite é o mesmo em qualquer direção e em qualquer alinhamento com as linhas da conta.
#[test]
fn limite_de_10_mm_em_qualquer_direcao_e_alinhamento() {
    let referencia = vec![parede(1, vec![caixa([0.0, 1500.0], [0.0, 100.0], ALTURA)])];
    for graus in [0.0, 17.0, 45.0, 133.3] {
        for fracao in [0.0, 0.13, 0.4] {
            let lugar = [100.0 + fracao, 7.0 * fracao];
            let r = girada(&referencia, graus, lugar);
            for (desvio, certas) in [
                (9.9, 1),
                (10.0, 1),
                (10.1, 0),
                (10.2, 0),
                (10.5, 0),
                (15.0, 0),
            ] {
                for (dx, dy) in [(desvio, 0.0), (0.0, desvio)] {
                    let mut t = referencia.clone();
                    t[0].formas = vec![caixa([dx, 1500.0 + dx], [dy, 100.0 + dy], ALTURA)];
                    let m = medir(&girada(&t, graus, lugar), &r);
                    assert_eq!(
                        m.certas, certas,
                        "{graus} graus, fração {fracao}, desvio ({dx}, {dy}): {:?}",
                        m.erradas
                    );
                }
            }
        }
    }
}

#[test]
fn parede_deslocada_diz_o_comprimento_a_largura_e_o_envelope() {
    let referencia = vec![parede(1, vec![caixa([0.0, 4000.0], [0.0, 200.0], ALTURA)])];
    let teste = vec![parede(1, vec![caixa([0.0, 4000.0], [30.0, 230.0], ALTURA)])];
    let m = medir(&teste, &referencia);
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::FaltaESobra);
    assert!(perto(e.comprimento_mm, 4000.0, 2.0), "{e:?}");
    assert!(perto(e.largura_mm.unwrap_or(0.0), 30.0, 2.0), "{e:?}");
    assert!(perto(e.envelope_mm.unwrap_or(0.0), 30.0, 0.1), "{e:?}");
    assert!(perto(m.maior_comprimento_mm(), 4000.0, 2.0));
}

#[test]
fn parede_ausente_e_a_mais_contam_como_erro() {
    let so_uma = vec![canto()[0].clone()];
    let m = medir(&so_uma, &canto());
    let e = unica(&m);
    assert_eq!((e.motivo, e.envelope_mm), (Motivo::Ausente, None));
    assert!(perto(e.comprimento_mm, 2800.0, 0.1), "{e:?}");
    assert_eq!((m.certas, m.total()), (1, 2));

    let m = medir(&canto(), &so_uma);
    let e = unica(&m);
    assert_eq!((e.motivo, e.envelope_mm), (Motivo::AMais, None));
    assert_eq!((m.certas, m.referencia, m.a_mais, m.total()), (1, 1, 1, 2));
}

/// A ausente conta como erro mesmo com o espaço dela coberto por outra parede.
#[test]
fn ausente_coberta_por_outra_ainda_e_erro() {
    let referencia = vec![
        parede(1, vec![caixa([0.0, 2000.0], [0.0, 200.0], ALTURA)]),
        parede(2, vec![caixa([2000.0, 4000.0], [0.0, 200.0], ALTURA)]),
    ];
    let teste = vec![parede(1, vec![caixa([0.0, 4000.0], [0.0, 200.0], ALTURA)])];
    let m = medir(&teste, &referencia);
    assert_eq!((m.certas, unica(&m).motivo), (1, Motivo::Ausente));
}

#[test]
fn parede_mais_alta_nao_passa() {
    let referencia = vec![parede(1, vec![caixa([0.0, 4000.0], [0.0, 200.0], ALTURA)])];
    let com_topo = |z: f64| {
        vec![parede(
            1,
            vec![caixa([0.0, 4000.0], [0.0, 200.0], [0.0, z])],
        )]
    };
    assert_eq!(medir(&com_topo(3004.0), &referencia).certas, 1);
    for topo in [3007.0, 3030.0, 2970.0] {
        let m = medir(&com_topo(topo), &referencia);
        let e = unica(&m);
        assert_eq!(e.motivo, Motivo::Altura, "topo {topo}");
        assert!(
            perto(e.comprimento_mm, 4000.0, 2.0),
            "topo {topo}: o trecho é a parede inteira, {e:?}"
        );
    }
}

/// Base e topo, cada um sozinho e nos dois sentidos, com o tamanho e o sinal da diferença.
#[test]
fn base_ou_topo_fora_do_lugar_nao_passa_e_diz_quanto() {
    let com = |z: [f64; 2]| vec![parede(1, vec![caixa([0.0, 4000.0], [0.0, 200.0], z)])];
    let referencia = com([100.0, 3000.0]);
    // 5 mm exatos passam, mesmo com o arredondamento da malha.
    for z in [
        [105.0, 3000.0],
        [95.0, 3000.0],
        [100.0, 3005.0],
        [95.0, 2995.0],
    ] {
        let m = medir(&com(z), &referencia);
        assert_eq!(m.certas, 1, "{z:?}: {:?}", m.erradas);
        assert!(perto(m.maior_envelope_certas_mm.unwrap_or(0.0), 5.0, 0.01));
    }
    for (base, topo) in [
        (5.1, 0.0),
        (-5.1, 0.0),
        (7.0, 0.0),
        (-7.0, 0.0),
        (40.0, 0.0),
        (-40.0, 0.0),
        (0.0, 5.1),
        (0.0, -40.0),
        (30.0, 30.0),
    ] {
        let m = medir(&com([100.0 + base, 3000.0 + topo]), &referencia);
        let e = unica(&m);
        assert_eq!(e.motivo, Motivo::Altura, "base {base}, topo {topo}");
        let [b, t] = e.base_topo_mm.expect("a altura diz a diferença");
        assert!(perto(b, base, 0.01) && perto(t, topo, 0.01), "{e:?}");
        assert_eq!(m.maior_envelope_certas_mm, None);
    }
    // Nos outros motivos a diferença não sai.
    let ao_lado = vec![parede(
        1,
        vec![caixa([0.0, 4000.0], [30.0, 230.0], [100.0, 3000.0])],
    )];
    assert_eq!(unica(&medir(&ao_lado, &referencia)).base_topo_mm, None);
}

/// Parede fina de `espessura` mm e 4 m, deslocada, com o comprimento dado.
fn fina(espessura: f64, desloca: [f64; 2], comprimento: f64) -> Vec<Elemento> {
    let [dx, dy] = desloca;
    vec![parede(
        1,
        vec![caixa([dx, dx + comprimento], [dy, dy + espessura], ALTURA)],
    )]
}

/// Numa parede de até 10 mm não cabe o disco da medida: a caixa decide.
#[test]
fn parede_fina_e_decidida_pela_caixa() {
    for graus in [0.0, 17.0, 45.0, 133.3] {
        let lugar = [12_345.6, -7_654.3];
        for espessura in [8.0, 10.0] {
            let referencia = girada(&fina(espessura, [0.0; 2], 4000.0), graus, lugar);
            let m = |t: Vec<Elemento>| medir(&girada(&t, graus, lugar), &referencia);
            let certa = m(fina(espessura, [0.0; 2], 4000.0));
            assert_eq!(certa.certas, 1, "{graus} graus, {espessura} mm");
            assert_eq!((certa.finas_teste, certa.finas_referencia), (1, 1));
            // Até 10 mm em cada face, na direção da parede.
            for d in [[10.0, 0.0], [0.0, 10.0], [10.0, 10.0], [-10.0, 10.0]] {
                let m = m(fina(espessura, d, 4000.0));
                assert_eq!(m.certas, 1, "{graus} graus, {d:?}: {:?}", m.erradas);
            }
            for (t, caso) in [
                (fina(espessura, [0.0, 3000.0], 4000.0), "3 m para o lado"),
                (fina(espessura, [3000.0, 0.0], 4000.0), "3 m ao longo"),
                (fina(espessura, [0.0, 10.1], 4000.0), "10,1 mm para o lado"),
                (fina(espessura, [10.1, 0.0], 4000.0), "10,1 mm ao longo"),
                (fina(espessura, [0.0; 2], 2000.0), "metade do comprimento"),
                (fina(espessura, [2000.0, 0.0], 2000.0), "a outra metade"),
            ] {
                let m = m(t);
                let e = unica(&m);
                assert_eq!(
                    e.motivo,
                    Motivo::FinaForaDoLugar,
                    "{graus} graus, {espessura} mm, {caso}"
                );
                assert!(perto(e.comprimento_mm, 4000.0, 0.1), "{caso}: {e:?}");
                assert!(e.envelope_mm.unwrap_or(0.0) > 10.0, "{caso}: {e:?}");
            }
        }
    }
}

/// A mesma caixa nos eixos do mundo, com a parede na outra diagonal.
#[test]
fn parede_fina_na_outra_diagonal_nao_passa() {
    let centrada = fina(8.0, [-2000.0, -4.0], 4000.0);
    let m = medir(
        &girada(&centrada, -45.0, [0.0; 2]),
        &girada(&centrada, 45.0, [0.0; 2]),
    );
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::FinaForaDoLugar);
    assert!(e.envelope_mm.unwrap_or(0.0) > 1000.0, "{e:?}");
}

/// Chapa fina em L: a caixa é larga, mas o disco também não cabe em lugar nenhum.
#[test]
fn chapa_fina_em_l_tambem_e_decidida_pela_caixa() {
    let l = |dx: f64| {
        vec![parede(
            1,
            vec![Forma::Prisma(
                [
                    [0.0, 0.0],
                    [2000.0, 0.0],
                    [2000.0, 8.0],
                    [8.0, 8.0],
                    [8.0, 1000.0],
                    [0.0, 1000.0],
                ]
                .iter()
                .map(|p| [p[0] + dx, p[1]])
                .collect(),
                0.0,
                3000.0,
            )],
        )]
    };
    let m = medir(&l(0.0), &l(0.0));
    assert_eq!((m.certas, m.finas_teste, m.finas_referencia), (1, 1, 1));
    assert_eq!(
        unica(&medir(&l(3000.0), &l(0.0))).motivo,
        Motivo::FinaForaDoLugar
    );
}

/// Só um dos lados é fino. A sobra da parede grossa cai em outra parede da referência, e a falta da
/// fina não se vê: sem a caixa, passaria.
#[test]
fn um_lado_fino_ja_chama_a_caixa() {
    let referencia = vec![
        fina(8.0, [0.0; 2], 4000.0).remove(0),
        parede(2, vec![caixa([0.0, 4000.0], [3000.0, 3200.0], ALTURA)]),
    ];
    let mut teste = referencia.clone();
    teste[0].formas = vec![caixa([0.0, 4000.0], [3000.0, 3200.0], ALTURA)];
    let m = medir(&teste, &referencia);
    assert_eq!(unica(&m).motivo, Motivo::FinaForaDoLugar);
    assert_eq!((m.finas_teste, m.finas_referencia), (0, 1));
    // 8 mm contra 12 mm no mesmo lugar está dentro da tolerância; 12 mm já não é fina.
    let m = medir(&fina(12.0, [0.0; 2], 4000.0), &fina(8.0, [0.0; 2], 4000.0));
    assert_eq!((m.certas, m.finas_teste, m.finas_referencia), (1, 0, 1));
    let m = medir(
        &fina(12.0, [0.0, 3000.0], 4000.0),
        &fina(12.0, [0.0; 2], 4000.0),
    );
    assert_eq!(unica(&m).motivo, Motivo::FaltaESobra);
    assert_eq!((m.finas_teste, m.finas_referencia), (0, 0));
}

/// Altura errada continua sendo o motivo da parede fina com a base ou o topo fora do lugar.
#[test]
fn parede_fina_com_o_topo_fora_e_altura() {
    let mut teste = fina(8.0, [0.0; 2], 4000.0);
    teste[0].formas = vec![caixa([0.0, 4000.0], [0.0, 8.0], [0.0, 2900.0])];
    let m = medir(&teste, &fina(8.0, [0.0; 2], 4000.0));
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::Altura);
    assert!(perto(e.comprimento_mm, 4000.0, 0.1), "{e:?}");
}

/// Parte fina de uma parede normal é tolerância: ressalto na face e aba na ponta, a mais ou a menos. A aba
/// comprida aparece na maior diferença de envelope das certas.
#[test]
fn parte_fina_de_parede_normal_continua_na_tolerancia() {
    let corpo = caixa([0.0, 4000.0], [0.0, 200.0], ALTURA);
    let lisa = vec![parede(1, vec![corpo.clone()])];
    for (parte, envelope) in [
        (caixa([1000.0, 3000.0], [200.0, 208.0], ALTURA), 8.0),
        (caixa([1000.0, 3000.0], [200.0, 210.0], ALTURA), 10.0),
        (caixa([4000.0, 4500.0], [0.0, 8.0], ALTURA), 500.0),
    ] {
        let com = vec![parede(1, vec![corpo.clone(), parte])];
        for (t, r) in [(&com, &lisa), (&lisa, &com)] {
            let m = medir(t, r);
            assert_eq!(m.certas, 1, "{:?}", m.erradas);
            assert_eq!((m.finas_teste, m.finas_referencia), (0, 0));
            assert!(perto(
                m.maior_envelope_certas_mm.unwrap_or(0.0),
                envelope,
                0.01
            ));
        }
    }
    // Acima da tolerância, não.
    let grosso = vec![parede(
        1,
        vec![corpo, caixa([1000.0, 3000.0], [200.0, 210.1], ALTURA)],
    )];
    assert_eq!(unica(&medir(&grosso, &lisa)).motivo, Motivo::Sobra);
}

/// O erro no meio da parede é aceito até 10 mm de altura, e 10,1 mm não.
#[test]
fn limite_de_10_mm_na_altura_do_erro() {
    let y = [0.0, 200.0];
    let referencia = vec![parede(1, vec![caixa([0.0, 4000.0], y, ALTURA)])];
    for (altura, certas) in [(9.9, 1), (10.0, 1), (10.1, 0), (11.0, 0)] {
        let teste = vec![parede(
            1,
            vec![
                caixa([0.0, 4000.0], y, [0.0, 1000.0]),
                caixa([0.0, 3000.0], y, [1000.0, 1000.0 + altura]),
                caixa([0.0, 4000.0], y, [1000.0 + altura, 3000.0]),
            ],
        )];
        assert_eq!(medir(&teste, &referencia).certas, certas, "{altura} mm");
    }
}

#[test]
fn sobra_fora_de_outra_parede_nao_passa() {
    let mut teste = canto();
    teste[1].formas = vec![caixa([3800.0, 4000.0], [200.0, 3300.0], ALTURA)];
    let m = medir(&teste, &canto());
    let e = unica(&m);
    assert_eq!(
        (e.guid.as_str(), e.motivo),
        (guid(2).as_str(), Motivo::Sobra)
    );
    assert!(perto(e.comprimento_mm, 300.0, 2.0), "{e:?}");
    assert!(perto(e.envelope_mm.unwrap_or(0.0), 300.0, 0.1), "{e:?}");
}

/// Parede em quatro pedaços em volta de uma janela que começa em `x`.
fn com_janela(x: f64) -> Vec<Elemento> {
    let y = [0.0, 200.0];
    vec![parede(
        1,
        vec![
            caixa([0.0, x], y, ALTURA),
            caixa([x + 1200.0, 4000.0], y, ALTURA),
            caixa([x, x + 1200.0], y, [0.0, 900.0]),
            caixa([x, x + 1200.0], y, [2100.0, 3000.0]),
        ],
    )]
}

#[test]
fn vao_fora_do_lugar_nao_passa() {
    assert_eq!(medir(&com_janela(1000.0), &com_janela(1000.0)).certas, 1);
    let m = medir(&com_janela(1050.0), &com_janela(1000.0));
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::FaltaESobra);
    assert!(perto(e.largura_mm.unwrap_or(0.0), 50.0, 3.0), "{e:?}");
    assert!(
        perto(e.envelope_mm.unwrap_or(9.0), 0.0, 0.1),
        "a caixa não vê: {e:?}"
    );
    // E a parede sem o vão.
    let cheia = vec![parede(1, vec![caixa([0.0, 4000.0], [0.0, 200.0], ALTURA)])];
    let m = medir(&cheia, &com_janela(1000.0));
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::Sobra);
    assert!(perto(e.comprimento_mm, 1200.0, 2.0), "{e:?}");
}

/// Um rebaixo entre 400 e 900 mm: o medidor do protótipo cortava a 150 mm da base, no meio e a 150 mm
/// do topo, e não o via.
#[test]
fn erro_entre_as_alturas_do_prototipo_nao_passa() {
    let y = [0.0, 200.0];
    let referencia = vec![parede(1, vec![caixa([0.0, 4000.0], y, ALTURA)])];
    let teste = vec![parede(
        1,
        vec![
            caixa([0.0, 4000.0], y, [0.0, 400.0]),
            caixa([0.0, 3000.0], y, [400.0, 900.0]),
            caixa([0.0, 4000.0], y, [900.0, 3000.0]),
        ],
    )];
    let m = medir(&teste, &referencia);
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::Falta);
    assert!(perto(e.comprimento_mm, 1000.0, 2.0), "{e:?}");
}

/// Rebaixo de até 10 mm de altura passa, mesmo repartido em faixas finas; acima disso, não.
#[test]
fn altura_do_erro_soma_as_faixas_finas() {
    let y = [0.0, 200.0];
    let referencia = vec![parede(1, vec![caixa([0.0, 4000.0], y, ALTURA)])];
    // Três degraus de `passo` mm, cada um mais fundo que o outro.
    let teste = |passo: f64| {
        let z = |k: f64| 1000.0 + k * passo;
        vec![parede(
            1,
            vec![
                caixa([0.0, 4000.0], y, [0.0, z(0.0)]),
                caixa([0.0, 3000.0], y, [z(0.0), z(1.0)]),
                caixa([0.0, 2900.0], y, [z(1.0), z(2.0)]),
                caixa([0.0, 2800.0], y, [z(2.0), z(3.0)]),
                caixa([0.0, 4000.0], y, [z(3.0), 3000.0]),
            ],
        )]
    };
    assert_eq!(medir(&teste(3.0), &referencia).certas, 1);
    let m = medir(&teste(4.0), &referencia);
    assert_eq!(unica(&m).motivo, Motivo::Falta);
}

/// A vizinha só cobre a falta até 1600 mm, acima do meio da parede: o corte tem de sair das cotas dela.
#[test]
fn vizinha_que_cobre_so_ate_certa_altura_nao_basta() {
    let mut teste = canto_trocado();
    assert_eq!(medir(&teste, &canto()).certas, 2);
    teste[1].formas = vec![
        caixa([3800.0, 4000.0], [0.0, 3000.0], [0.0, 1600.0]),
        caixa([3800.0, 4000.0], [200.0, 3000.0], [1600.0, 3000.0]),
    ];
    let m = medir(&teste, &canto());
    let e = unica(&m);
    assert_eq!(
        (e.guid.as_str(), e.motivo),
        (guid(1).as_str(), Motivo::Falta)
    );
    assert!(perto(e.comprimento_mm, 200.0, 2.0), "{e:?}");
}

/// Parede de 4 m com o topo indo de `z0` a `z1`.
fn inclinada(z0: f64, z1: f64) -> Vec<Elemento> {
    vec![parede(
        1,
        vec![Forma::Elevacao(
            vec![[0.0, 0.0], [4000.0, 0.0], [4000.0, z1], [0.0, z0]],
            0.0,
            200.0,
        )],
    )]
}

#[test]
fn topo_inclinado() {
    assert_eq!(
        medir(&inclinada(2000.0, 3000.0), &inclinada(2000.0, 3000.0)).certas,
        1
    );
    // 4 mm mais alta em toda a linha: a diferença na horizontal é de 16 mm, e na altura é aceita.
    assert_eq!(
        medir(&inclinada(2004.0, 3004.0), &inclinada(2000.0, 3000.0)).certas,
        1
    );
    // Mesma caixa, inclinada para o outro lado: falta de um lado e sobra do outro.
    let m = medir(&inclinada(3000.0, 2000.0), &inclinada(2000.0, 3000.0));
    assert_eq!(unica(&m).motivo, Motivo::FaltaESobra);
    // Mesma caixa, topo reto.
    let m = medir(&inclinada(3000.0, 3000.0), &inclinada(2000.0, 3000.0));
    let e = unica(&m);
    assert_eq!(e.motivo, Motivo::Sobra);
    assert!(
        e.comprimento_mm > 3900.0,
        "a sobra vai quase de ponta a ponta: {e:?}"
    );
}

#[test]
fn parede_baixa_e_medida_como_as_outras() {
    let com = |y: f64| {
        vec![parede(
            1,
            vec![caixa([0.0, 2000.0], [y, y + 200.0], [0.0, 100.0])],
        )]
    };
    assert_eq!(medir(&com(0.0), &com(0.0)).certas, 1);
    let m = medir(&com(40.0), &com(0.0));
    assert_eq!(unica(&m).motivo, Motivo::FaltaESobra);
}

#[test]
fn malha_aberta_ou_com_face_virada_e_recusada_e_contada() {
    let (x, y) = ([0.0, 4000.0], [0.0, 200.0]);
    let fechada = triangulos(x, y, ALTURA);
    let com = |t: Vec<[[f64; 3]; 3]>| vec![parede(1, vec![Forma::Malha(t)])];
    assert_eq!(
        medir(&com(fechada.clone()), &com(fechada.clone())).certas,
        1
    );
    // Sem cada uma das seis faces (dois triângulos cada).
    for face in 0..6 {
        let mut t = fechada.clone();
        t.drain(2 * face..2 * face + 2);
        let m = medir(&com(t), &com(fechada.clone()));
        let e = unica(&m);
        assert_eq!(e.motivo, Motivo::MalhaAberta, "sem a face {face}");
        assert!(perto(e.comprimento_mm, 4000.0, 0.1), "{e:?}");
        assert_eq!(
            (m.malhas_abertas_teste, m.malhas_abertas_referencia),
            (1, 0)
        );
    }
    // Aberta na referência também não passa, nem com as duas iguais.
    let aberta = com(fechada[..10].to_vec());
    let m = medir(&aberta, &aberta);
    assert_eq!(unica(&m).motivo, Motivo::MalhaAberta);
    assert_eq!(
        (m.malhas_abertas_teste, m.malhas_abertas_referencia),
        (1, 1)
    );
    // Um triângulo virado.
    let mut virada = fechada.clone();
    virada[10].swap(0, 1);
    let m = medir(&com(virada), &com(fechada));
    assert_eq!(unica(&m).motivo, Motivo::MalhaAberta);
}

/// Malha aberta não cobre a falta da vizinha.
#[test]
fn malha_aberta_nao_cobre_a_vizinha() {
    let mut teste = canto_trocado();
    let mut t = triangulos([3800.0, 4000.0], [0.0, 3000.0], ALTURA);
    t.truncate(10);
    teste[1].formas = vec![Forma::Malha(t)];
    let m = medir(&teste, &canto());
    let mut motivos: Vec<Motivo> = m.erradas.iter().map(|e| e.motivo).collect();
    motivos.sort();
    assert_eq!(motivos, vec![Motivo::MalhaAberta, Motivo::Falta]);
}

#[test]
fn paredes_sobrepostas_sao_contadas() {
    // As duas vão até a face de fora: o canto está em dobro, e a medida sozinha não vê.
    let teste = vec![canto()[0].clone(), canto_trocado()[1].clone()];
    let m = medir(&teste, &canto());
    assert_eq!(m.certas, 2);
    assert_eq!((m.sobreposicoes_teste, m.sobreposicoes_referencia), (1, 0));
    let m = medir(&canto(), &teste);
    assert_eq!((m.sobreposicoes_teste, m.sobreposicoes_referencia), (0, 1));
}

/// Dois sólidos que se cruzam na mesma parede somam. Por par e ímpar, o cruzamento sairia vazio.
#[test]
fn solidos_cruzados_da_mesma_parede_somam() {
    let y = [0.0, 200.0];
    let inteira = vec![parede(1, vec![caixa([0.0, 4000.0], y, ALTURA)])];
    let cruzados = vec![parede(
        1,
        vec![
            caixa([0.0, 2500.0], y, ALTURA),
            caixa([1500.0, 4000.0], y, ALTURA),
        ],
    )];
    assert_eq!(medir(&cruzados, &inteira).certas, 1);
    assert_eq!(medir(&inteira, &cruzados).certas, 1);
}

/// Camadas encostadas não escondem uma falta: a fresta entre elas não parte o trecho em dois estreitos.
/// Uma vez com a fresta ao longo da parede, outra atravessada.
#[test]
fn camadas_encostadas_nao_escondem_a_falta() {
    let (inteiro, espessura) = ([0.0, 1000.0], [0.0, 200.0]);
    for (fresta, borda) in [(0.3, 16.0), (0.05, 16.0), (0.3, 11.0)] {
        let (a, b, c) = (
            [0.0, 0.5 * borda],
            [0.5 * borda + fresta, 1000.0],
            [borda, 1000.0],
        );
        let casos = [
            (
                vec![caixa(inteiro, a, ALTURA), caixa(inteiro, b, ALTURA)],
                caixa(inteiro, c, ALTURA),
            ),
            (
                vec![caixa(a, espessura, ALTURA), caixa(b, espessura, ALTURA)],
                caixa(c, espessura, ALTURA),
            ),
        ];
        for (camadas, resto) in casos {
            let m = medir(&[parede(1, vec![resto])], &[parede(1, camadas)]);
            assert_eq!(unica(&m).motivo, Motivo::Falta, "fresta de {fresta}");
        }
    }
}

fn pilar(x: [f64; 2], y: [f64; 2]) -> Elemento {
    Elemento {
        classe: "IFCCOLUMN",
        guid: 50,
        formas: vec![caixa(x, y, ALTURA)],
    }
}

#[test]
fn sobra_dentro_de_pilar_tem_categoria_propria_e_nao_e_certa() {
    // Na referência a parede é recortada pelo pilar; no teste ela o atravessa.
    let y = [0.0, 200.0];
    let recortada = parede(
        1,
        vec![
            caixa([0.0, 1000.0], y, ALTURA),
            caixa([1300.0, 4000.0], y, ALTURA),
        ],
    );
    let teste = vec![parede(1, vec![caixa([0.0, 4000.0], y, ALTURA)])];
    let com_pilar = vec![recortada.clone(), pilar([1000.0, 1300.0], [-50.0, 250.0])];
    let r = resultado(&teste, &com_pilar);
    let m = &r.mesmo_espaco;
    let e = unica(m);
    assert_eq!(e.motivo, Motivo::SobrepostaAOutroElemento);
    assert_eq!(e.elementos, BTreeSet::from(["IFCCOLUMN".to_string()]));
    assert!(perto(e.comprimento_mm, 300.0, 2.0), "{e:?}");
    assert_eq!((m.certas, m.sobrepostas_a_outro_elemento), (0, 1));
    assert!(
        r.reprovacoes().iter().any(|x| x
            == "parede: 0 de 1 no mesmo espaço (0.0%), abaixo de 95%; 1 sobreposta(s) a outro elemento, fora das certas"),
        "{:?}",
        r.reprovacoes()
    );

    // Pilar que não enche a sobra inteira, ou nenhum pilar: é sobra.
    let menor = vec![recortada.clone(), pilar([1000.0, 1200.0], [-50.0, 250.0])];
    assert_eq!(unica(&medir(&teste, &menor)).motivo, Motivo::Sobra);
    let m = medir(&teste, &[recortada]);
    assert_eq!(unica(&m).motivo, Motivo::Sobra);
    assert_eq!(m.sobrepostas_a_outro_elemento, 0);
}

#[test]
fn guid_novo_casa_por_posicao_e_so_ai() {
    let mut teste = canto();
    teste[0].guid = 77;
    let m = medir(&teste, &canto());
    assert_eq!((m.certas, m.a_mais), (2, 0));
    // Longe demais para casar: ausente e a mais.
    teste[0].formas = vec![caixa([100.0, 4100.0], [0.0, 200.0], ALTURA)];
    let m = medir(&teste, &canto());
    assert_eq!((m.certas, m.a_mais, m.total()), (1, 1, 3));
}

#[test]
fn a_ordem_dos_elementos_nao_muda_o_resultado() {
    let mut teste = canto_trocado();
    teste[1].formas = vec![caixa([3800.0, 4000.0], [0.0, 3300.0], ALTURA)];
    let direto = medir(&teste, &canto());
    teste.reverse();
    let mut referencia = canto();
    referencia.reverse();
    assert_eq!(medir(&teste, &referencia), direto);
}

/// O critério é 95% de certas, com as paredes a mais no denominador.
#[test]
fn criterio_de_95_por_cento() {
    let fila = |n: u32| -> Vec<Elemento> {
        (0..n)
            .map(|k| {
                let x = 1000.0 * f64::from(k);
                parede(k + 1, vec![caixa([x, x + 200.0], [0.0, 2000.0], ALTURA)])
            })
            .collect()
    };
    let reprova = |teste: u32, referencia: u32| {
        resultado(&fila(teste), &fila(referencia))
            .reprovacoes()
            .iter()
            .any(|m| m.contains("no mesmo espaço"))
    };
    assert!(!reprova(19, 20), "19 de 20 são 95%");
    assert!(reprova(18, 19), "18 de 19 são 94,7%");
    assert!(!reprova(20, 19), "19 certas e 1 a mais são 95%");
    assert!(reprova(21, 19), "19 certas e 2 a mais são 90,5%");
}
