//! Leitura de OBJ: cada erro, com o número da linha.

use importador::cena::{ErroCena, Opcoes};
use importador::obj::{ErroObj, ler_obj};
use importador::recursos::SemRecursos;

fn erro(texto: &str) -> ErroObj {
    erro_com(texto, &Opcoes::default())
}

fn erro_com(texto: &str, opcoes: &Opcoes) -> ErroObj {
    ler_obj(texto.as_bytes(), &SemRecursos, opcoes).expect_err("deveria dar erro")
}

const BASE: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nvt 0 0\nvn 0 0 1\n";

#[test]
fn numero_invalido_na_linha() {
    for texto in [
        "v 0 0 0\nv 1 abc 0\n",
        "v 0 0 0\nv 1 0 inf\n",
        "v 0 0 0\nv 1 0 NaN\n",
        "v 0 0 0\nv 1 0 1e999\n",
        "v 0 0 0\nv 1 0 0x10\n",
        "v 0 0 0\nv 1 0 --1\n",
    ] {
        match erro(texto) {
            ErroObj::NumeroInvalido { linha, .. } => assert_eq!(linha, 2, "{texto:?}"),
            outro => panic!("{texto:?}: {outro:?}"),
        }
    }
    assert!(matches!(
        erro("# a\n\nvt 0 x\n"),
        ErroObj::NumeroInvalido { linha: 3, .. }
    ));
    // Bytes que não são UTF-8 também não são número.
    let mut bytes = b"v 0 0 ".to_vec();
    bytes.extend([0xFF, 0xFE, b'\n']);
    let e = ler_obj(&bytes, &SemRecursos, &Opcoes::default()).unwrap_err();
    assert!(
        matches!(e, ErroObj::NumeroInvalido { linha: 1, .. }),
        "{e:?}"
    );
}

#[test]
fn numero_na_linha_continuada_conta_a_primeira_linha() {
    assert!(matches!(
        erro("v 0 0 0\nv 1 \\\n0 \\\nx\n"),
        ErroObj::NumeroInvalido { linha: 2, .. }
    ));
    // As linhas depois da continuação continuam contadas corretamente.
    assert!(matches!(
        erro("v 0 \\\n0 0\nv 1 y 0\n"),
        ErroObj::NumeroInvalido { linha: 3, .. }
    ));
}

#[test]
fn linha_incompleta() {
    assert_eq!(
        erro("v 1 2\n"),
        ErroObj::LinhaIncompleta {
            linha: 1,
            diretiva: "v"
        }
    );
    assert_eq!(
        erro("v 0 0 0\nvt\n"),
        ErroObj::LinhaIncompleta {
            linha: 2,
            diretiva: "vt"
        }
    );
    assert_eq!(
        erro(&format!("{BASE}f\n")),
        ErroObj::FaceCurta {
            linha: 6,
            vertices: 0
        }
    );
}

#[test]
fn indice_de_face_invalido() {
    for face in [
        "f 1 2 x",
        "f 1 2 1.5",
        "f 1 2 0",
        "f 1 2 -0",
        "f 1 2 3/x",
        "f 1 2 3//y",
    ] {
        match erro(&format!("{BASE}{face}\n")) {
            ErroObj::IndiceInvalido { linha, .. } => assert_eq!(linha, 6, "{face}"),
            outro => panic!("{face}: {outro:?}"),
        }
    }
    // Estoura i64: também é inválido, não pânico.
    assert!(matches!(
        erro(&format!("{BASE}f 1 2 99999999999999999999999\n")),
        ErroObj::IndiceInvalido { linha: 6, .. }
    ));
}

#[test]
fn indice_de_face_fora_do_intervalo() {
    assert_eq!(
        erro(&format!("{BASE}f 1 2 4\n")),
        ErroObj::IndiceForaDoIntervalo {
            linha: 6,
            o_que: "vértice",
            indice: 4,
            total: 3
        }
    );
    assert_eq!(
        erro(&format!("{BASE}f 1 2 -4\n")),
        ErroObj::IndiceForaDoIntervalo {
            linha: 6,
            o_que: "vértice",
            indice: -4,
            total: 3
        }
    );
    assert_eq!(
        erro(&format!("{BASE}f 1/1 2/2 3/1\n")),
        ErroObj::IndiceForaDoIntervalo {
            linha: 6,
            o_que: "coordenada de textura",
            indice: 2,
            total: 1
        }
    );
    assert_eq!(
        erro(&format!("{BASE}f 1//1 2//2 3//1\n")),
        ErroObj::IndiceForaDoIntervalo {
            linha: 6,
            o_que: "normal",
            indice: 2,
            total: 1
        }
    );
    // Um vértice que só é lido depois da face não vale.
    assert!(matches!(
        erro("v 0 0 0\nv 1 0 0\nf 1 2 3\nv 1 1 0\n"),
        ErroObj::IndiceForaDoIntervalo { linha: 3, .. }
    ));
    // O índice extremo não estoura.
    assert!(matches!(
        erro(&format!("{BASE}f 1 2 -9223372036854775808\n")),
        ErroObj::IndiceForaDoIntervalo { linha: 6, .. }
    ));
}

#[test]
fn face_com_menos_de_tres_vertices() {
    assert_eq!(
        erro(&format!("{BASE}f 1 2\n")),
        ErroObj::FaceCurta {
            linha: 6,
            vertices: 2
        }
    );
    assert!(matches!(
        erro(&format!("{BASE}f 1\n")),
        ErroObj::FaceCurta { vertices: 1, .. }
    ));
}

#[test]
fn face_com_vertices_demais() {
    let mut texto = String::from("v 0 0 0\nv 1 0 0\nv 1 1 0\nf");
    for _ in 0..100_001 {
        texto += " 1";
    }
    texto += "\n";
    assert_eq!(
        erro(&texto),
        ErroObj::FaceGrandeDemais {
            linha: 4,
            maximo: 100_000
        }
    );
}

#[test]
fn curvas_e_superficies_livres_sao_recusadas() {
    for diretiva in [
        "curv", "curv2", "surf", "cstype", "parm", "trim", "hole", "scrv", "sp", "end", "bmat",
        "step", "deg", "vp",
    ] {
        let texto = format!("{BASE}\n{diretiva} 0 1 2\n");
        match erro(&texto) {
            ErroObj::RecursoNaoSuportado { linha, o_que } => {
                assert_eq!(linha, 7, "{diretiva}");
                assert!(o_que.contains(diretiva), "{o_que}");
            }
            outro => panic!("{diretiva}: {outro:?}"),
        }
    }
}

#[test]
fn diretivas_ignoradas_e_desconhecidas_nao_dao_erro() {
    let texto = format!("{BASE}l 1 2\np 1\ns 1\nvn 0 0 1\nfoo bar\nmaplib x.map\nf 1 2 3\n");
    assert!(ler_obj(texto.as_bytes(), &SemRecursos, &Opcoes::default()).is_ok());
}

#[test]
fn unidade_padrao_invalida() {
    for valor in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let opcoes = Opcoes {
            mm_por_unidade_padrao: valor,
            ..Opcoes::default()
        };
        let e = erro_com(&format!("{BASE}f 1 2 3\n"), &opcoes);
        assert!(matches!(e, ErroObj::UnidadePadraoInvalida { .. }), "{e:?}");
    }
}

#[test]
fn limites_de_tamanho_nos_e_triangulos() {
    let texto = format!("{BASE}f 1 2 3\n");
    let mut opcoes = Opcoes::default();
    opcoes.limites.tamanho_max_bytes = texto.len() - 1;
    assert!(matches!(
        erro_com(&texto, &opcoes),
        ErroObj::Cena(ErroCena::LimiteExcedido { .. })
    ));
    // Exatamente no limite passa.
    opcoes.limites.tamanho_max_bytes = texto.len();
    assert!(ler_obj(texto.as_bytes(), &SemRecursos, &opcoes).is_ok());

    let mut opcoes = Opcoes::default();
    opcoes.limites.max_nos = 1;
    let dois_nos = format!("{BASE}o A\nf 1 2 3\no B\nf 1 2 3\n");
    assert!(matches!(
        erro_com(&dois_nos, &opcoes),
        ErroObj::Cena(ErroCena::LimiteExcedido {
            limite: "o número de nós",
            valor: 2,
            maximo: 1
        })
    ));

    let mut opcoes = Opcoes::default();
    opcoes.limites.max_triangulos_lidos = 2;
    // Um quadrilátero dá 2 triângulos (cabe); mais um passa do limite.
    let quad = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
    assert!(ler_obj(quad.as_bytes(), &SemRecursos, &opcoes).is_ok());
    let tres = format!("{quad}f 1 2 3\n");
    assert!(matches!(
        erro_com(&tres, &opcoes),
        ErroObj::Cena(ErroCena::LimiteExcedido {
            valor: 3,
            maximo: 2,
            ..
        })
    ));
}

#[test]
fn mensagens_em_portugues_com_a_linha() {
    let mensagem = erro("v 0 0 0\nv 1 oi 0\n").to_string();
    assert!(mensagem.contains("Linha 2"), "{mensagem}");
    assert!(mensagem.contains("oi"), "{mensagem}");
    let mensagem = erro(&format!("{BASE}f 1 2 9\n")).to_string();
    assert!(mensagem.contains("Linha 6"), "{mensagem}");
}
