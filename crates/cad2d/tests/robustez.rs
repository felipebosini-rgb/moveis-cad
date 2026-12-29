//! Erros, entrada truncada ou corrompida (erro ou aviso, nunca pânico), JSON do documento,
//! entidades guardadas e ganchos das etapas 2 e 3. Etapa 1 do CAD 2D; sem equivalente direto no
//! Pascal (que levantava exceção em vez de devolver `Result`).

mod comum;

use std::cell::Cell;

use cad2d::documento::{
    Cota, Documento2D, Entidade2D, Forma2D, Ganchos, GrupoDxf, Id, TipoCota, Vetor3D,
};
use cad2d::{ErroDxf, gravar_dxf, gravar_dxf_com, ler_dxf};
use comum::*;
use proptest::prelude::*;

// ---- erros ----

#[test]
fn entrada_vazia_ou_so_espacos_e_erro() {
    assert!(matches!(ler_dxf(b""), Err(ErroDxf::Vazio)));
    assert!(ler_dxf(b"   \r\n\r\n").is_err());
}

#[test]
fn dxf_binario_e_recusado() {
    let mut b = b"AutoCAD Binary DXF\r\n\x1a\x00".to_vec();
    b.extend_from_slice(&[0u8; 64]);
    assert!(matches!(ler_dxf(&b), Err(ErroDxf::Binario)));
}

#[test]
fn codigo_ou_numero_invalido_e_erro_com_a_linha() {
    let e = ler_dxf(b"abc\r\nSECTION\r\n0\r\nEOF\r\n").unwrap_err();
    assert!(matches!(e, ErroDxf::CodigoInvalido { .. }), "{e:?}");
    assert!(e.to_string().contains('1'), "diz a linha: {e}");
    // Número onde se espera número (grupo 10 de uma linha).
    let texto = "  0\r\nSECTION\r\n  2\r\nENTITIES\r\n  0\r\nLINE\r\n 10\r\nxyz\r\n 20\r\n0.0\r\n  0\r\nENDSEC\r\n  0\r\nEOF\r\n";
    let e = ler_dxf(texto.as_bytes()).unwrap_err();
    assert!(matches!(e, ErroDxf::NumeroInvalido { .. }), "{e:?}");
}

#[test]
fn secao_sem_nome_e_erro() {
    let texto = "  0\r\nSECTION\r\n  0\r\nENDSEC\r\n  0\r\nEOF\r\n";
    assert!(matches!(
        ler_dxf(texto.as_bytes()),
        Err(ErroDxf::SecaoSemNome { .. })
    ));
}

#[test]
fn arquivo_que_acaba_no_meio_de_um_par_e_erro() {
    let texto = "  0\r\nSECTION\r\n  2\r\n";
    assert!(matches!(
        ler_dxf(texto.as_bytes()),
        Err(ErroDxf::Incompleto { .. })
    ));
}

#[test]
fn numero_nao_finito_nao_e_gravado() {
    let mut d = Documento2D::novo();
    d.modelo.push(em_camada(
        Forma2D::Linha(cad2d::documento::Linha {
            inicio: Vetor3D::novo(f64::NAN, 0.0, 0.0),
            fim: Vetor3D::novo(1.0, 0.0, 0.0),
        }),
        "0",
    ));
    assert!(matches!(gravar_dxf(&d), Err(ErroDxf::NumeroNaoFinito)));
    d.modelo.clear();
    d.unidade = 4;
    d.escala_tipos_linha = f64::INFINITY;
    assert!(matches!(gravar_dxf(&d), Err(ErroDxf::NumeroNaoFinito)));
}

#[test]
fn arquivo_que_nao_existe_e_erro_de_arquivo() {
    let e = cad2d::dxf::ler_dxf_de_arquivo(&pasta().join("nao-existe.dxf")).unwrap_err();
    assert!(matches!(e, ErroDxf::Arquivo { .. }), "{e:?}");
}

// ---- truncamento e corrupção: erro ou aviso, nunca pânico ----

/// Gerador de números pseudo-aleatórios determinístico (para os testes serem repetíveis).
struct Sorteio(u64);
impl Sorteio {
    fn proximo(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn arquivo_truncado_nunca_da_panico() {
    for nome in [
        "autocad-2020-cad14-r2018.dxf",
        "autocad-2020-cad17-r2000.dxf",
        "autocad-2020-cad3-r2000.dxf",
        "autocad-2020-cad2-r2018.dxf",
    ] {
        let b = bytes_de(nome);
        // Em 300 pontos espalhados, mais todo o começo (cabeçalho e tabelas).
        let passo = (b.len() / 300).max(1);
        let mut cortes: Vec<usize> = (0..b.len()).step_by(passo).collect();
        cortes.extend(0..200.min(b.len()));
        for n in cortes {
            let _ = ler_dxf(&b[..n]);
        }
    }
}

#[test]
fn arquivo_corrompido_nunca_da_panico() {
    let mut sorteio = Sorteio(7);
    for nome in [
        "autocad-2020-cad14-r2018.dxf",
        "autocad-2020-cad3-r2000.dxf",
        "autocad-2020-cad2-r2000.dxf",
    ] {
        let original = bytes_de(nome);
        for _ in 0..60 {
            let mut b = original.clone();
            for _ in 0..1 + sorteio.proximo() % 20 {
                let i = sorteio.proximo() as usize % b.len();
                b[i] = match sorteio.proximo() % 4 {
                    0 => b'0' + (sorteio.proximo() % 10) as u8,
                    1 => b'\n',
                    2 => 0xFF,
                    _ => sorteio.proximo() as u8,
                };
            }
            // Se leu, o que leu tem de poder ser gravado (ou dar erro), sem pânico.
            if let Ok(l) = ler_dxf(&b) {
                let _ = gravar_dxf(&l.documento);
            }
        }
    }
}

#[test]
fn contagem_enorme_nao_estoura_a_memoria() {
    // LWPOLYLINE que diz ter 2 bilhões de vértices e HATCH (com o marcador `100 AcDbHatch`, sem
    // o qual o leitor nem olha as contagens) com 2 bilhões de contornos, vértices, linhas de
    // padrão e sementes: a leitura limita tudo ao que sobra no arquivo.
    let texto = "  0\r\nSECTION\r\n  2\r\nENTITIES\r\n  0\r\nLWPOLYLINE\r\n 90\r\n2000000000\r\n 10\r\n0.0\r\n 20\r\n0.0\r\n  0\r\nHATCH\r\n100\r\nAcDbHatch\r\n 91\r\n2000000000\r\n 92\r\n2\r\n 93\r\n2000000000\r\n 10\r\n0.0\r\n 20\r\n0.0\r\n 78\r\n2000000000\r\n 98\r\n2000000000\r\n  0\r\nENDSEC\r\n  0\r\nEOF\r\n";
    let pares = texto.lines().count() / 2;
    let l = ler_dxf(texto.as_bytes()).expect("lê");
    assert_eq!(
        contar(&l.documento.modelo, "HATCH"),
        1,
        "a hachura foi lida"
    );
    let Forma2D::Hachura(h) = &achar(&l.documento.modelo, "HATCH", 0).forma else {
        panic!("não é hachura");
    };
    let itens = h.contornos.len()
        + h.contornos.iter().map(|c| c.vertices.len()).sum::<usize>()
        + h.linhas.len()
        + h.sementes.len();
    assert!(itens <= pares, "{itens} itens para {pares} pares");
    assert_eq!(
        h.contornos.len(),
        1,
        "o contorno que o arquivo traz foi lido"
    );
}

// ---- JSON ----

#[test]
fn documento_vai_e_volta_pelo_json() {
    for d in [
        documento_exemplo(),
        doc("autocad-2020-cad14-r2018.dxf"),
        doc("autocad-2020-cad3-r2018.dxf"),
        doc("autocad-2020-cad2-r2018.dxf"),
    ] {
        let json = serde_json::to_string(&d).unwrap();
        let volta: Documento2D = serde_json::from_str(&json).unwrap();
        assert!(volta == d, "o JSON não devolveu o mesmo documento");
        // Os mesmos bytes de DXF, e o JSON da volta é o mesmo texto.
        assert!(gravar(&volta) == gravar(&d));
        assert_eq!(serde_json::to_string(&volta).unwrap(), json);
    }
}

// ---- entidades guardadas ----

fn guardada(tipo: &str, grupos: &[(i32, &str)]) -> Entidade2D {
    em_camada(
        Forma2D::Guardada {
            tipo: tipo.into(),
            grupos: grupos.iter().map(|(c, v)| GrupoDxf::novo(*c, *v)).collect(),
        },
        "0",
    )
}

#[test]
fn entidade_guardada_volta_com_os_mesmos_grupos() {
    let mut d = Documento2D::novo();
    let grupos = [
        (10, "1.5"),
        (20, "2.5"),
        (30, "0.0"),
        (11, "10.0"),
        (21, "0.0"),
        (31, "0.0"),
        (40, "0.5"),
        (41, "0.0"),
        (42, "6.283185307179586"),
    ];
    d.modelo.push(guardada("ELLIPSE", &grupos));
    let v = volta(&d);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(contar(&v.documento.modelo, "ELLIPSE"), 1);
    match &v.documento.modelo[0].forma {
        Forma2D::Guardada {
            tipo,
            grupos: lidos,
        } => {
            assert_eq!(tipo, "ELLIPSE");
            let codigos: Vec<i32> = lidos.iter().map(|g| g.codigo).collect();
            for (c, _) in grupos {
                assert!(codigos.contains(&c), "grupo {c} perdido: {codigos:?}");
            }
        }
        outra => panic!("virou {outra:?}"),
    }
    assert!(gravar(&v.documento) == gravar(&d), "ponto fixo");
}

#[test]
fn guardada_nao_leva_handle_nem_dono_do_original() {
    // Os grupos 5, 330 e 102...102 do arquivo de origem não são guardados: o gravador põe os
    // dele. Confere nos arquivos de referência.
    for nome in std::fs::read_dir(pasta())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
    {
        if !nome.ends_with("-r2018.dxf") {
            continue;
        }
        let d = doc(&nome);
        for lista in d.listas() {
            for e in lista {
                if let Forma2D::Guardada { tipo, grupos } = &e.forma {
                    for g in grupos {
                        assert!(
                            !matches!(g.codigo, 5 | 330 | 360 | 102) && g.codigo < 1000,
                            "{nome}: {tipo} guarda o grupo {}",
                            g.codigo
                        );
                    }
                }
            }
        }
    }
}

// ---- ganchos (etapas 2 e 3) ----

#[derive(Default)]
struct Contador {
    redesenhos: Cell<usize>,
}

impl Ganchos for Contador {
    fn redesenha_cotas(&self) -> bool {
        true
    }
    fn redesenhar_cota(&self, _d: &mut Documento2D, _id: Id<Entidade2D>) -> bool {
        self.redesenhos.set(self.redesenhos.get() + 1);
        true
    }
}

#[test]
fn cota_desatualizada_chama_o_gancho_de_redesenho() {
    let mut d = doc("autocad-2020-cad3-r2018.dxf");
    let mut marcadas = 0;
    for e in &mut d.modelo {
        if let Forma2D::Cota(c) = &mut e.forma
            && marcadas < 3
        {
            c.desatualizada = true;
            marcadas += 1;
        }
    }
    // Ganchos padrão: grava com o desenho antigo e avisa.
    let g = gravar_dxf(&d).unwrap();
    assert!(
        texto_dos_avisos(&g.avisos).contains("não foi redesenhada"),
        "{:?}",
        g.avisos
    );
    // Ganchos da etapa 2: o gravador pede o redesenho de cada cota marcada, uma vez (a primeira
    // gravação; as passadas seguintes, do ponto fixo, são sobre o documento relido, já limpo).
    let contador = Contador::default();
    let g = gravar_dxf_com(&d, &contador).unwrap();
    assert_eq!(contador.redesenhos.get(), 3);
    assert!(!texto_dos_avisos(&g.avisos).contains("não foi redesenhada"));
    // O documento dado não é mudado pela gravação.
    assert!(
        d.modelo
            .iter()
            .any(|e| matches!(&e.forma, Forma2D::Cota(c) if c.desatualizada))
    );
}

#[test]
fn ganchos_padrao_so_aceitam_seta_que_existe() {
    let mut d = Documento2D::novo();
    let mut e = cad2d::documento::EstiloCota::novo("X");
    e.definir(342, "SETA-DO-USUARIO");
    d.estilos_cota.push(e);
    let g = gravar_dxf(&d).unwrap();
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert!(
        texto_dos_avisos(&g.avisos).contains("SETA-DO-USUARIO"),
        "aviso da seta: {:?}",
        g.avisos
    );
    // Sem o bloco, cai para a seta cheia: o estilo volta sem o DIMBLK.
    assert!(v.estilo_cota("X").unwrap().valor(342).is_none());
}

#[test]
fn cota_sem_bloco_e_de_tipo_qualquer_nao_e_gravada() {
    let mut d = Documento2D::novo();
    for tipo in [TipoCota::Linear, TipoCota::Raio, TipoCota::Ordenada] {
        d.modelo.push(Entidade2D::nova(Forma2D::Cota(Cota {
            tipo,
            ..Cota::default()
        })));
    }
    let g = gravar_dxf(&d).unwrap();
    assert_eq!(
        contar(&ler_dxf(&g.bytes).unwrap().documento.modelo, "DIMENSION"),
        0
    );
    assert!(texto_dos_avisos(&g.avisos).contains("Cota sem o bloco"));
}

// ---- proptest ----

fn numero() -> impl Strategy<Value = f64> {
    prop_oneof![
        (-1.0e6..1.0e6f64),
        (-1.0e3..1.0e3f64).prop_map(|x| (x * 100.0).round() / 100.0),
        Just(0.0),
    ]
}

fn ponto() -> impl Strategy<Value = Vetor3D> {
    (numero(), numero()).prop_map(|(x, y)| Vetor3D::novo(x, y, 0.0))
}

fn texto_qualquer() -> impl Strategy<Value = String> {
    // ASCII, acentuados do 1252 e fora do 1252 (vão como `\U+XXXX`).
    proptest::collection::vec(
        prop_oneof![
            proptest::char::range('a', 'z'),
            proptest::char::range('0', '9'),
            Just(' '),
            Just('ç'),
            Just('ã'),
            Just('é'),
            Just('°'),
            Just('Ø'),
            Just('€'),
            Just('Ω'),
            Just('中'),
        ],
        0..30,
    )
    .prop_map(|v| v.into_iter().collect::<String>().trim().to_owned())
}

/// Cada alternativa vai numa caixa (`boxed`): sem isso a árvore de valores da união é um tipo
/// enorme e o `new_tree` estoura a pilha de 512 KiB dos testes em debug (passo "Testes" do CI, com pilha reduzida).
fn entidade() -> impl Strategy<Value = Entidade2D> {
    use cad2d::documento::{Arco, Circulo, Linha, Polilinha, Texto};
    prop_oneof![
        (ponto(), ponto())
            .prop_map(|(a, b)| em_camada(Forma2D::Linha(Linha { inicio: a, fim: b }), "0"))
            .boxed(),
        (ponto(), 0.001..1.0e5f64)
            .prop_map(|(c, r)| em_camada(Forma2D::Circulo(Circulo { centro: c, raio: r }), "0"))
            .boxed(),
        (ponto(), 0.001..1.0e4f64, 0.0..360.0f64, 0.0..360.0f64)
            .prop_map(|(c, r, a, b)| em_camada(
                Forma2D::Arco(Arco {
                    centro: c,
                    raio: r,
                    angulo_inicio: a,
                    angulo_fim: b,
                }),
                "0"
            ))
            .boxed(),
        (
            proptest::collection::vec((numero(), numero(), -2.0..2.0f64), 2..8),
            any::<bool>()
        )
            .prop_map(|(v, fechada)| {
                let mut p = Polilinha {
                    fechada,
                    ..Polilinha::default()
                };
                for (x, y, b) in v {
                    p.acrescentar(x, y, b);
                }
                em_camada(Forma2D::Polilinha(p), "0")
            })
            .boxed(),
        (ponto(), 0.1..100.0f64, texto_qualquer())
            .prop_map(|(p, h, t)| em_camada(
                // Sem alinhamento, o leitor põe o ponto de alinhamento na posição.
                Forma2D::Texto(Texto {
                    posicao: p,
                    ponto_alinhamento: p,
                    altura: h,
                    valor: t,
                    ..Texto::default()
                }),
                "0"
            ))
            .boxed(),
        hachura().boxed(),
        insercao().boxed(),
        cota_linear().boxed(),
        guardada_elipse().boxed(),
    ]
}

/// Hachura sólida ou de padrão do usuário, com um contorno em polilinha.
fn hachura() -> impl Strategy<Value = Entidade2D> {
    use cad2d::documento::{Hachura, Polilinha};
    (
        proptest::collection::vec((numero(), numero(), -1.0..1.0f64), 3..6),
        any::<bool>(),
        0.0..180.0f64,
        0.5..50.0f64,
        any::<bool>(),
    )
        .prop_map(|(v, solida, angulo, esp, dupla)| {
            let mut p = Polilinha {
                fechada: true,
                ..Polilinha::default()
            };
            for (x, y, b) in v {
                p.acrescentar(x, y, b);
            }
            let mut h = Hachura::default();
            if !solida {
                h.definir_usuario(angulo, esp, dupla);
            }
            h.acrescentar_polilinha(&p, true);
            em_camada(Forma2D::Hachura(h), "0")
        })
}

/// Inserção do bloco `BLK` (que o documento do teste tem).
fn insercao() -> impl Strategy<Value = Entidade2D> {
    use cad2d::documento::Insercao;
    (ponto(), 0.1..10.0f64, 0.1..10.0f64, 0.0..360.0f64).prop_map(|(p, ex, ey, r)| {
        em_camada(
            Forma2D::Insercao(Insercao {
                nome_bloco: "BLK".into(),
                posicao: p,
                escala: Vetor3D::novo(ex, ey, 1.0),
                rotacao: r,
                atributos: Vec::new(),
            }),
            "0",
        )
    })
}

/// Cota linear com o bloco `*D1` (que o documento do teste tem).
fn cota_linear() -> impl Strategy<Value = Entidade2D> {
    (
        ponto(),
        ponto(),
        ponto(),
        ponto(),
        0.1..1.0e4f64,
        0.0..360.0f64,
    )
        .prop_map(|(def, txt, p13, p14, medida, rot)| {
            em_camada(
                Forma2D::Cota(Cota {
                    tipo: TipoCota::Linear,
                    nome_bloco: "*D1".into(),
                    ponto_definicao: def,
                    ponto_texto: txt,
                    ponto13: p13,
                    ponto14: p14,
                    medida,
                    rotacao: rot,
                    ..Cota::default()
                }),
                "0",
            )
        })
}

/// Entidade guardada (ELLIPSE) com grupos numéricos.
fn guardada_elipse() -> impl Strategy<Value = Entidade2D> {
    (ponto(), ponto(), 0.01..1.0f64).prop_map(|(c, eixo, razao)| {
        let g = |cod: i32, v: f64| GrupoDxf::novo(cod, cad2d::dxf::numero_dxf(v).unwrap());
        em_camada(
            Forma2D::Guardada {
                tipo: "ELLIPSE".into(),
                grupos: vec![
                    GrupoDxf::novo(100, "AcDbEllipse"),
                    g(10, c.x),
                    g(20, c.y),
                    g(30, 0.0),
                    g(11, eixo.x + 1.0),
                    g(21, eixo.y),
                    g(31, 0.0),
                    g(40, razao),
                    g(41, 0.0),
                    g(42, std::f64::consts::TAU),
                ],
            },
            "0",
        )
    })
}

/// Documento do teste: os blocos que as inserções e as cotas citam, mais as entidades.
fn documento_com(entidades: Vec<Entidade2D>) -> Documento2D {
    use cad2d::documento::{Bloco, Circulo, Linha};
    let mut d = Documento2D::novo();
    let mut blk = Bloco::novo("BLK");
    blk.entidades.push(em_camada(
        Forma2D::Linha(Linha {
            inicio: v3(0.0, 0.0),
            fim: v3(3.0, 4.0),
        }),
        "0",
    ));
    blk.entidades.push(em_camada(
        Forma2D::Circulo(Circulo {
            centro: v3(1.0, 1.0),
            raio: 2.0,
        }),
        "0",
    ));
    d.blocos.push(blk);
    let mut cota = Bloco::novo("*D1");
    cota.anonimo = true;
    cota.entidades.push(em_camada(
        Forma2D::Linha(Linha {
            inicio: v3(0.0, 0.0),
            fim: v3(10.0, 0.0),
        }),
        "0",
    ));
    d.blocos.push(cota);
    d.modelo = entidades;
    d
}

/// A forma de cada entidade sem o `Id` (que muda a cada leitura), como JSON.
fn formas_json(lista: &[Entidade2D]) -> Vec<serde_json::Value> {
    lista
        .iter()
        .map(|e| {
            let mut v = serde_json::to_value(e).unwrap();
            tirar_ids(&mut v);
            v
        })
        .collect()
}

fn tirar_ids(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(m) => {
            m.remove("id");
            m.values_mut().for_each(tirar_ids);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(tirar_ids),
        _ => {}
    }
}

/// Igualdade de JSON com tolerância relativa de 1e-9 nos números (o arquivo guarda 15
/// algarismos).
fn json_proximo(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value::*;
    match (a, b) {
        (Number(x), Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
            _ => x == y,
        },
        (Array(x), Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_proximo(p, q))
        }
        (Object(x), Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, p)| y.get(k).is_some_and(|q| json_proximo(p, q)))
        }
        _ => a == b,
    }
}

/// A forma de cada entidade (sem o `Id`, que muda a cada leitura), em JSON.
fn formas(lista: &[Entidade2D]) -> Vec<String> {
    lista
        .iter()
        .map(|e| serde_json::to_string(&e.forma).unwrap())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, failure_persistence: None, ..ProptestConfig::default() })]

    // Documento pequeno qualquer: grava, relê, e o que foi lido é o que foi dado (campo a campo,
    // com a tolerância dos 15 algarismos do arquivo), sem aviso, e os bytes se mantêm.
    #[test]
    fn documento_qualquer_vai_e_volta(entidades in proptest::collection::vec(entidade(), 0..20)) {
        let d = documento_com(entidades);
        let g = gravar_dxf(&d).unwrap();
        let l = ler_dxf(&g.bytes).unwrap();
        prop_assert!(l.avisos.is_empty(), "{:?}", l.avisos);
        prop_assert!(g.avisos.is_empty(), "{:?}", g.avisos);
        let (esperado, lido) = (formas_json(&d.modelo), formas_json(&l.documento.modelo));
        prop_assert_eq!(esperado.len(), lido.len());
        for (i, (a, b)) in esperado.iter().zip(&lido).enumerate() {
            prop_assert!(json_proximo(a, b), "entidade {}: esperado {} lido {}", i, a, b);
        }
        let (esperado, lido) = (
            d.blocos.iter().map(|b| formas_json(&b.entidades)).collect::<Vec<_>>(),
            l.documento.blocos.iter().map(|b| formas_json(&b.entidades)).collect::<Vec<_>>(),
        );
        prop_assert!(json_proximo(&serde_json::json!(esperado), &serde_json::json!(lido)));
        // Números com 15 algarismos: a segunda volta não muda mais nada.
        let g2 = gravar_dxf(&l.documento).unwrap();
        prop_assert!(g.bytes == g2.bytes);
        let l2 = ler_dxf(&g2.bytes).unwrap();
        prop_assert_eq!(formas(&l.documento.modelo), formas(&l2.documento.modelo));
    }

    // Qualquer sequência de bytes dá erro ou documento, nunca pânico.
    #[test]
    fn bytes_quaisquer_nao_dao_panico(b in proptest::collection::vec(any::<u8>(), 0..400)) {
        let _ = ler_dxf(&b);
    }

    // Texto qualquer num TEXT: volta igual (acentos do 1252 direto, o resto como `\U+XXXX`).
    #[test]
    fn texto_qualquer_volta_igual(t in texto_qualquer()) {
        use cad2d::documento::Texto;
        let mut d = Documento2D::novo();
        d.modelo.push(em_camada(
            Forma2D::Texto(Texto { valor: t.clone(), altura: 2.5, ..Texto::default() }),
            "0",
        ));
        let v = volta(&d).documento;
        prop_assert_eq!(&texto(achar(&v.modelo, "TEXT", 0)).valor, &t);
    }
}
