//! Ficha de peça, M7a (D8): a face principal, a oposta e as bordas com os furos, rasgos, rebaixos e
//! recortes cotados a partir do zero; as letras por tipo e a legenda; o cabeçalho; as cotas totais
//! ligadas à chapa; e os avisos. Cada número vem de uma conta feita à mão no teste.

mod comum_prancha;
mod comum_vistas;

use std::collections::BTreeSet;

use cad2d::cotas::largura_do_texto;
use cad2d::vistas::{
    CodigoDeAviso, ParametrosVista, ProjecaoDaVista, Vista, camadas, gerar_detalhe_de_marcenaria,
    religar_cotas,
};
use comum_vistas::*;
use modelo::{
    Ambiente, Chapa, ConteudoDaMarcenaria, Cota, Documento2D, Entidade2D, Face, Forma2D, Id,
    IdQualquer, LigacaoObjeto, Material, Medida, Movel, NomeTabela, OrigemUsinagem, Papel, Ponto2,
    Projeto, ReferenciaObjeto, TipoCota, TipoMaterial, Usinagem, Vetor3D,
};

/// Escala do desenho de 1:5 (o exemplo do contrato).
const E5: f64 = 5.0;

/// Um móvel de 720 x 560 x 800 (a base tem 720 de comprimento, 560 de largura e 18 de espessura).
/// Devolve o móvel e a chapa da base, que é a chapa do exemplo.
fn movel_com_base(p: &mut Projeto) -> (Id<Movel>, Id<Chapa>) {
    let amb: Id<Ambiente> = ambiente(p, "A", None);
    let m = movel_em(p, amb, "Armário", 0.0, 0.0, (720.0, 560.0, 800.0));
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("chapa da base");
    (m, base)
}

fn usinar(p: &mut Projeto, chapa: Id<Chapa>, usinagens: Vec<Usinagem>) {
    p.transacao("usinagens da ficha", |tx| {
        tx.alterar(chapa, |ch: &mut Chapa| ch.usinagens = usinagens)
    })
    .expect("usinagens");
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

fn ponto(x: f64, y: f64) -> Ponto2 {
    Ponto2::novo(mm(x), mm(y))
}

/// Furo manual de diâmetro `d` e profundidade `prof` (mm), no ponto `(x, y)` da face.
fn furo(face: Face, x: f64, y: f64, d: f64, prof: f64) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(prof),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

/// Rasgo reto de `(x0, y0)` a `(x1, y1)`, largura `largura` e profundidade 8 (mm).
fn rasgo(face: Face, x0: f64, y0: f64, x1: f64, y1: f64, largura: f64) -> Usinagem {
    Usinagem::Rasgo {
        face,
        de: ponto(x0, y0),
        ate: ponto(x1, y1),
        largura: mm(largura),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Manual,
    }
}

fn ficha(p: &Projeto, m: Id<Movel>, chapa: Id<Chapa>, escala: f64) -> Vista {
    let parametros = ParametrosVista {
        escala,
        ..ParametrosVista::default()
    };
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::FichaDePeca { chapa },
        &parametros,
    )
}

/// Um texto do desenho, com a camada e a altura.
#[derive(Clone, Debug)]
struct Txt {
    x: f64,
    y: f64,
    valor: String,
    rot: f64,
    camada: String,
    altura: f64,
}

fn textos(v: &Vista) -> Vec<Txt> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(Txt {
                x: t.posicao.x,
                y: t.posicao.y,
                valor: t.valor.clone(),
                rot: t.rotacao,
                camada: e.comuns.camada.clone(),
                altura: t.altura,
            }),
            _ => None,
        })
        .collect()
}

/// As linhas (início, fim) de uma camada.
fn linhas(v: &Vista, camada: &str) -> Vec<((f64, f64), (f64, f64))> {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .collect()
}

/// O y do título com o texto dado (o título de cada bloco é único).
fn y_do_titulo(v: &Vista, titulo: &str) -> Option<f64> {
    textos(v).iter().find(|t| t.valor == titulo).map(|t| t.y)
}

/// Os valores de um bloco: os textos de cota (camada COTA) que estão na região dele, entre 13 mm de
/// papel abaixo do contorno e o topo. O topo é o título menos o recuo dele (em mm de papel).
fn valores_do_bloco(
    v: &Vista,
    titulo: &str,
    recuo_papel: f64,
    ty_doc: f64,
    e: f64,
) -> Option<(Vec<Txt>, Vec<Txt>)> {
    let y_t = y_do_titulo(v, titulo)?;
    let topo = y_t - recuo_papel * e;
    let oy = topo - ty_doc;
    let (lo, hi) = (oy - 13.0 * e, topo + 0.5);
    let na_regiao: Vec<Txt> = textos(v)
        .into_iter()
        .filter(|t| t.camada == camadas::COTA && t.y >= lo && t.y <= hi)
        .collect();
    let x: Vec<Txt> = na_regiao
        .iter()
        .filter(|t| t.rot == 90.0)
        .cloned()
        .collect();
    let y: Vec<Txt> = na_regiao.iter().filter(|t| t.rot == 0.0).cloned().collect();
    Some((x, y))
}

fn conjunto(ts: &[Txt]) -> BTreeSet<String> {
    ts.iter().map(|t| t.valor.clone()).collect()
}

fn esperado(v: &[&str]) -> BTreeSet<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// Os valores de um eixo não se tocam: posições vizinhas separadas por pelo menos o passo (2,8 mm de
/// papel, que é mais que a altura do texto).
fn nao_se_tocam(ts: &[Txt], pelo_eixo_x: bool, e: f64) {
    let mut pos: Vec<f64> = ts
        .iter()
        .map(|t| if pelo_eixo_x { t.x } else { t.y })
        .collect();
    pos.sort_by(f64::total_cmp);
    for par in pos.windows(2) {
        assert!(
            par[1] - par[0] >= 2.8 * e - 1e-6,
            "textos de valor se tocam: {par:?}"
        );
    }
}

/// Os valores de cada eixo do exemplo do contrato, conferidos à mão.
#[test]
fn exemplo_do_contrato_tem_os_valores_as_letras_e_a_legenda() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 9.0, 50.0, 5.0, 11.0),
            furo(Face::Principal, 9.0, 82.0, 8.0, 11.0),
            furo(Face::Principal, 37.0, 498.8, 5.0, 11.0),
            furo(Face::Verso, 100.0, 22.5, 15.0, 13.5),
            furo(Face::L1, 280.0, 9.0, 8.0, 34.0),
        ],
    );
    // Sem número, a peça sai com o aviso de dado a definir (e só ele).
    let v = ficha(&p, m, base, E5);
    let outros: Vec<_> = v
        .avisos
        .iter()
        .filter(|a| a.codigo != CodigoDeAviso::DadoADefinir)
        .collect();
    assert!(outros.is_empty(), "{:?}", v.avisos);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::DadoADefinir)
    );

    // Blocos: principal no topo (largura 560, zero em y = 0); oposta e L1 abaixo.
    let (px, py) = valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, 560.0, E5).expect("principal");
    assert_eq!(conjunto(&px), esperado(&["0", "9", "37"]));
    assert_eq!(conjunto(&py), esperado(&["0", "50", "82", "498,8"]));
    let (ox, oy_v) =
        valores_do_bloco(&v, "FACE OPOSTA (peça virada)", 5.5, 560.0, E5).expect("oposta");
    assert_eq!(conjunto(&ox), esperado(&["0", "100"]));
    assert_eq!(conjunto(&oy_v), esperado(&["0", "22,5"]));
    let (lx, _) = valores_do_bloco(&v, &titulo_da_borda("L1"), 5.5, 18.0, E5).expect("L1");
    assert_eq!(conjunto(&lx), esperado(&["0", "280", "560"]));

    // Leque: o 9 (1,8 mm de papel) vai para 2,8 mm de papel (14 no documento); 0 e 37 ficam.
    let x_principal: Vec<(String, f64)> = {
        let mut v2: Vec<(String, f64)> = px.iter().map(|t| (t.valor.clone(), t.x)).collect();
        v2.sort_by(|a, b| a.1.total_cmp(&b.1));
        v2
    };
    assert_eq!(
        x_principal,
        vec![
            ("0".to_owned(), 0.0),
            ("9".to_owned(), 14.0),
            ("37".to_owned(), 37.0)
        ]
    );
    // A oposta é espelhada: o furo de x = 100 sai em 720 - 100 = 620 e o zero em 720.
    let x_oposta: Vec<(String, f64)> = {
        let mut v2: Vec<(String, f64)> = ox.iter().map(|t| (t.valor.clone(), t.x)).collect();
        v2.sort_by(|a, b| a.1.total_cmp(&b.1));
        v2
    };
    assert_eq!(
        x_oposta,
        vec![("100".to_owned(), 620.0), ("0".to_owned(), 720.0)]
    );

    // Círculos: os furos da principal no centro certo; o da oposta em x = 620, com o raio de 15 mm.
    let oy_oposta = y_do_titulo(&v, "FACE OPOSTA (peça virada)").expect("titulo") - 560.0 - 27.5;
    let circulos: Vec<(f64, f64, f64)> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::CHAPA)
        .filter_map(|e| match &e.forma {
            Forma2D::Circulo(c) => Some((c.centro.x, c.centro.y, c.raio)),
            _ => None,
        })
        .collect();
    let tem = |x: f64, y: f64, r: f64| {
        circulos
            .iter()
            .any(|c| (c.0 - x).abs() < 1e-6 && (c.1 - y).abs() < 1e-6 && (c.2 - r).abs() < 1e-6)
    };
    assert!(tem(9.0, 50.0, 2.5), "{circulos:?}");
    assert!(tem(9.0, 82.0, 4.0), "{circulos:?}");
    assert!(tem(37.0, 498.8, 2.5), "{circulos:?}");
    assert!(tem(620.0, oy_oposta + 22.5, 7.5), "{circulos:?}");

    // Letras: A (Ø5 prof. 11, 2x), B (Ø8 prof. 11), C (Ø15 prof. 13,5), D (Ø8 prof. 34, altura 9).
    let letras: Vec<String> = textos(&v)
        .into_iter()
        .filter(|t| t.camada == camadas::TEXTO && (t.altura - 9.0).abs() < 1e-6)
        .map(|t| t.valor)
        .collect();
    for esperada in ["A", "B", "C", "D"] {
        assert!(
            letras.iter().any(|l| l == esperada),
            "{esperada} em {letras:?}"
        );
    }

    // Legenda: letra, face, quantidade e descrição, na ordem das faces.
    let legenda: Vec<Txt> = textos(&v)
        .into_iter()
        .filter(|t| t.camada == camadas::TEXTO && (t.altura - 11.0).abs() < 1e-6)
        .collect();
    let linha_de = |letra: &str, face: &str, qtd: &str, desc: &str| {
        let achou = |valor: &str| legenda.iter().any(|t| t.valor == valor);
        achou(letra) && achou(face) && achou(qtd) && achou(desc)
    };
    assert!(linha_de("A", "Face principal", "2x", "Furo Ø5 prof. 11"));
    assert!(linha_de("B", "Face principal", "1x", "Furo Ø8 prof. 11"));
    assert!(linha_de("C", "Face oposta", "1x", "Furo Ø15 prof. 13,5"));
    assert!(linha_de(
        "D",
        "Borda L1",
        "1x",
        "Furo Ø8 prof. 34, altura 9 a partir da face oposta"
    ));

    // O cabeçalho tem o móvel e as medidas finais, com o material (A DEFINIR, sem material).
    let cabecalho: Vec<String> = textos(&v)
        .into_iter()
        .map(|t| t.valor)
        .filter(|s| s.contains("medida final") || s.starts_with("Fita:"))
        .collect();
    assert_eq!(cabecalho.len(), 2, "{cabecalho:?}");
    assert!(
        cabecalho[0].contains("720 x 560 x 18 mm (medida final)"),
        "{cabecalho:?}"
    );
}

/// Todo valor escrito bate com as usinagens, por uma conta feita no teste, em todas as chapas do
/// móvel; e nenhum texto de valor se toca, a 1:5 e a 1:10.
#[test]
fn todo_valor_bate_com_as_usinagens_em_todas_as_chapas_e_nao_se_toca() {
    for escala in [5.0, 10.0] {
        let mut p = Projeto::novo("t");
        let amb = ambiente(&mut p, "A", None);
        let m = movel(
            &mut p,
            amb,
            "Armário",
            modelo::Transformacao::identidade(),
            (900.0, 600.0, 800.0),
        );
        let chapas: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
        for chapa in chapas {
            usinar(
                &mut p,
                chapa,
                vec![
                    furo(Face::Principal, 100.0, 100.0, 5.0, 11.0),
                    rasgo(Face::Principal, 200.0, 300.0, 400.0, 300.0, 6.0),
                    furo(Face::Principal, 300.0, 450.0, 5.0, 11.0),
                    furo(Face::Principal, 1.0, 50.0, 5.0, 11.0),
                    furo(Face::Principal, 2.0, 60.0, 5.0, 11.0),
                    furo(Face::Principal, 3.0, 70.0, 5.0, 11.0),
                    furo(Face::Verso, 150.0, 200.0, 8.0, 13.0),
                ],
            );
            let v = ficha(&p, m, chapa, escala);
            assert!(
                !v.avisos.iter().any(|a| matches!(
                    a.codigo,
                    CodigoDeAviso::CotasIncompletas | CodigoDeAviso::EtiquetaSemLugar
                )),
                "{:?}",
                v.avisos
            );
            let ty = f64::from(p.obter(chapa).expect("chapa").largura.um()) / 1000.0;
            let (px, py) =
                valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, ty, escala).expect("principal");
            assert_eq!(
                conjunto(&px),
                esperado(&["0", "1", "2", "3", "100", "200", "300", "400"]),
                "chapa {chapa:?} a 1:{escala}"
            );
            assert_eq!(
                conjunto(&py),
                esperado(&["0", "50", "60", "70", "100", "297", "303", "450"]),
                "chapa {chapa:?} a 1:{escala}"
            );
            let (ox, oy_v) =
                valores_do_bloco(&v, "FACE OPOSTA (peça virada)", 5.5, ty, escala).expect("oposta");
            assert_eq!(conjunto(&ox), esperado(&["0", "150"]));
            assert_eq!(conjunto(&oy_v), esperado(&["0", "200"]));
            nao_se_tocam(&px, true, escala);
            nao_se_tocam(&py, false, escala);
            nao_se_tocam(&ox, true, escala);
        }
    }
}

/// Mesma letra para o mesmo tipo em faces diferentes; alturas diferentes saem em linhas diferentes.
#[test]
fn mesma_letra_para_o_mesmo_tipo_em_faces_diferentes_e_altura_em_linha_propria() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 50.0, 50.0, 5.0, 11.0),
            furo(Face::L1, 100.0, 9.0, 5.0, 11.0),
            furo(Face::L1, 200.0, 9.0, 8.0, 34.0),
            furo(Face::L1, 300.0, 12.0, 8.0, 34.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    let legenda: Vec<String> = textos(&v)
        .into_iter()
        .filter(|t| t.camada == camadas::TEXTO && (t.altura - 11.0).abs() < 1e-6)
        .map(|t| t.valor)
        .collect();
    // O Ø5 da principal e o da L1 são o mesmo tipo: a mesma letra A, e a legenda diz "2x" para a L1
    // (a linha da L1 é a da borda, com a altura).
    assert!(
        legenda.iter().filter(|s| *s == "A").count() == 2,
        "{legenda:?}"
    );
    // Os dois Ø8 da L1 em alturas diferentes: a mesma letra B, em duas linhas.
    assert_eq!(
        legenda.iter().filter(|s| *s == "B").count(),
        2,
        "{legenda:?}"
    );
    assert!(
        legenda
            .iter()
            .any(|s| s == "Furo Ø8 prof. 34, altura 9 a partir da face oposta")
    );
    assert!(
        legenda
            .iter()
            .any(|s| s == "Furo Ø8 prof. 34, altura 12 a partir da face oposta")
    );
}

/// Rasgo que passa da borda: os valores fora de 0 e 720 não entram e sai o aviso. Rasgo de ponta a
/// ponta exata (0 a 720): sem aviso.
#[test]
fn rasgo_que_passa_da_borda_avisa_e_o_de_ponta_a_ponta_nao() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![rasgo(Face::Principal, -8.0, 300.0, 728.0, 300.0, 6.0)],
    );
    let v = ficha(&p, m, base, E5);
    let (px, _) = valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, 560.0, E5).expect("principal");
    assert_eq!(conjunto(&px), esperado(&["0"]));
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas
                && a.mensagem == "1 usinagem(ns) passam da borda da peça: confira a furação.")
    );

    usinar(
        &mut p,
        base,
        vec![rasgo(Face::Principal, 0.0, 300.0, 720.0, 300.0, 6.0)],
    );
    let v = ficha(&p, m, base, E5);
    assert!(
        !v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas)
    );
    let (px, py) = valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, 560.0, E5).expect("principal");
    assert_eq!(conjunto(&px), esperado(&["0"]));
    assert_eq!(conjunto(&py), esperado(&["0", "297", "303"]));
}

/// Recorte de canto e chanfro: o contorno segue o recorte na principal e, espelhado, na oposta.
#[test]
fn recorte_de_canto_e_chanfro_seguem_o_contorno_e_espelham_na_oposta() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let canto = Usinagem::Recorte {
        contorno: vec![
            ponto(0.0, 0.0),
            ponto(100.0, 0.0),
            ponto(100.0, 50.0),
            ponto(0.0, 50.0),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    let chanfro = Usinagem::Recorte {
        contorno: vec![
            ponto(700.0, 560.0),
            ponto(720.0, 540.0),
            ponto(720.0, 560.0),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    // Uma furação na oposta faz a face oposta sair, com a mesma conta espelhada.
    let furo_oposto = furo(Face::Verso, 150.0, 200.0, 8.0, 13.0);
    usinar(&mut p, base, vec![canto, chanfro, furo_oposto]);
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::PecaNaoDesenhada)
    );

    // Principal: o lado x = 100 do recorte de canto mede 50, de y = 0 a 50.
    let na_principal = |a: ((f64, f64), (f64, f64))| {
        let (p0, p1) = a;
        (p0.0 - 100.0).abs() < 1e-6 && (p1.0 - 100.0).abs() < 1e-6
    };
    let comprimento_x100: f64 = linhas(&v, camadas::MOVEL)
        .into_iter()
        .filter(|a| na_principal(*a))
        .map(|((_, y0), (_, y1))| (y1 - y0).abs())
        .sum();
    assert!((comprimento_x100 - 50.0).abs() < 1e-3, "{comprimento_x100}");

    // Oposta: o mesmo lado sai em x = 720 - 100 = 620.
    let oy_oposta = y_do_titulo(&v, "FACE OPOSTA (peça virada)").expect("titulo") - 560.0 - 27.5;
    let comprimento_espelhado: f64 = linhas(&v, camadas::MOVEL)
        .into_iter()
        .filter(|((x0, _), (x1, _))| (x0 - 620.0).abs() < 1e-6 && (x1 - 620.0).abs() < 1e-6)
        .map(|((_, y0), (_, y1))| {
            assert!(y0 >= oy_oposta - 1e-6 && y1 <= oy_oposta + 50.0 + 1e-6);
            (y1 - y0).abs()
        })
        .sum();
    assert!(
        (comprimento_espelhado - 50.0).abs() < 1e-3,
        "{comprimento_espelhado}"
    );

    // Chanfro: a hipotenusa (x + y = 1260 na principal) mede 20 * raiz(2).
    let hipotenusa: f64 = linhas(&v, camadas::MOVEL)
        .into_iter()
        .filter(|((x0, y0), (x1, y1))| {
            ((x0 + y0) - 1260.0).abs() < 1e-3 && ((x1 + y1) - 1260.0).abs() < 1e-3
        })
        .map(|((x0, y0), (x1, y1))| ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt())
        .sum();
    assert!(
        (hipotenusa - 20.0 * 2f64.sqrt()).abs() < 1e-3,
        "{hipotenusa}"
    );
}

/// Furo passante sai só na face gravada: sem oposta. Chapa sem usinagem: sem oposta, e a legenda
/// diz que não há furo.
#[test]
fn passante_sai_so_na_face_gravada_e_sem_usinagem_diz_isso() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![Usinagem::Furo {
            face: Face::Principal,
            x: mm(50.0),
            y: mm(50.0),
            diametro: mm(5.0),
            profundidade: mm(18.0),
            passante: true,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }],
    );
    let v = ficha(&p, m, base, E5);
    assert!(y_do_titulo(&v, "FACE OPOSTA (peça virada)").is_none());
    assert!(textos(&v).iter().any(|t| t.valor == "Furo Ø5 passante"));

    usinar(&mut p, base, vec![]);
    let v = ficha(&p, m, base, E5);
    assert!(y_do_titulo(&v, "FACE OPOSTA (peça virada)").is_none());
    assert!(
        textos(&v)
            .iter()
            .any(|t| t.valor == "Sem furo, rasgo ou recorte.")
    );
}

/// Chapa de medida zero sai vazia com o aviso; usinagem de diâmetro zero fica de fora com o aviso.
#[test]
fn chapa_sem_corpo_e_usinagem_invalida_saem_com_aviso() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    p.transacao("comprimento zero", |tx| {
        tx.alterar(base, |ch: &mut Chapa| ch.comprimento = mm(0.0))
    })
    .expect("comprimento zero");
    let v = ficha(&p, m, base, E5);
    assert!(v.documento.modelo.is_empty());
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::PecaNaoDesenhada
                && a.mensagem == "A peça não tem corpo: confira as medidas dela.")
    );

    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![furo(Face::Principal, 50.0, 50.0, 0.0, 11.0)],
    );
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::PecaNaoDesenhada
                && a.mensagem == "1 usinagem(ns) com medida inválida ficaram fora da ficha.")
    );
}

/// Cem por cento de teto: 200 valores saem 150, com o aviso.
#[test]
fn duzentos_valores_saem_cento_e_cinquenta_com_aviso() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let usinagens: Vec<Usinagem> = (1..=200)
        .map(|i| furo(Face::Principal, 3.0 * f64::from(i), 50.0, 5.0, 11.0))
        .collect();
    usinar(&mut p, base, usinagens);
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas
                && a.mensagem
                    == "Nem todas as medidas couberam na ficha: confira a furação no programa.")
    );
    let (px, _) = valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, 560.0, E5).expect("principal");
    assert_eq!(px.len(), 150);
}

/// A cota total liga ao canto da chapa: depois de mudar o comprimento para 800, `religar_cotas` leva a
/// cota a 800, sem aviso.
#[test]
fn cota_total_acompanha_a_chapa_sem_aviso() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let v = ficha(&p, m, base, E5);
    let mut doc: Documento2D = v.documento.clone();
    p.transacao("comprimento 800", |tx| {
        tx.alterar(base, |ch: &mut Chapa| ch.comprimento = mm(800.0))
    })
    .expect("comprimento");
    let projecao = ProjecaoDaVista::DetalheDeMarcenaria {
        movel: m,
        conteudo: ConteudoDaMarcenaria::FichaDePeca { chapa: base },
    };
    let avisos = religar_cotas(&p, &mut doc, &projecao, &ParametrosVista::default());
    assert!(avisos.is_empty(), "{avisos:?}");
    let cota = doc
        .modelo
        .iter()
        .find_map(|e: &Entidade2D| match &e.forma {
            Forma2D::Cota(c) if c.ligacoes[0].objeto.is_some() => Some(c.clone()),
            _ => None,
        })
        .expect("cota ligada");
    assert!((cota.ponto14.x - 800.0).abs() < 1e-6, "{:?}", cota.ponto14);
}

/// Determinismo: duas gerações iguais; os ids de antes continuam depois de acrescentar um furo no fim.
#[test]
fn gerar_duas_vezes_e_ids_estaveis_ao_acrescentar_furo() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 50.0, 50.0, 5.0, 11.0),
            furo(Face::Verso, 60.0, 30.0, 8.0, 13.0),
        ],
    );
    let a = ficha(&p, m, base, E5);
    let b = ficha(&p, m, base, E5);
    assert_eq!(format!("{:?}", a.documento), format!("{:?}", b.documento));

    let ids = |v: &Vista| -> BTreeSet<String> {
        v.documento
            .modelo
            .iter()
            .map(|e| format!("{:?}", e.id))
            .collect()
    };
    let antes = ids(&a);
    let mut usinagens: Vec<Usinagem> = p.obter(base).expect("chapa").usinagens.clone();
    usinagens.push(furo(Face::Principal, 120.0, 120.0, 5.0, 11.0));
    usinar(&mut p, base, usinagens);
    let depois = ids(&ficha(&p, m, base, E5));
    assert!(antes.is_subset(&depois), "ids de antes sumiram");
}

// ---------------------------------------------------------------------------------------------
// Correções 1 (M7a): bordas, nomes das pontas, altura na borda, teto, cabeçalho, avisos e provas.
// ---------------------------------------------------------------------------------------------

use std::collections::BTreeMap;

/// O título de uma borda na ficha (correção 1): "BORDA {nome} (vista de frente, face oposta embaixo)".
fn titulo_da_borda(nome: &str) -> String {
    format!("BORDA {nome} (vista de frente, face oposta embaixo)")
}

/// Os círculos de uma camada, como (x, y, raio).
fn circulos(v: &Vista, camada: &str) -> Vec<(f64, f64, f64)> {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Circulo(c) => Some((c.centro.x, c.centro.y, c.raio)),
            _ => None,
        })
        .collect()
}

/// As polilinhas de uma camada, como (vértices, fechada).
fn polilinhas(v: &Vista, camada: &str) -> Vec<(Vec<(f64, f64)>, bool)> {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => {
                Some((pl.vertices.iter().map(|q| (q.x, q.y)).collect(), pl.fechada))
            }
            _ => None,
        })
        .collect()
}

/// A caixa (x0, y0, x1, y1) de um texto em mm do documento: a largura pelo visor, a altura, a
/// posição do alinhamento (horizontal 0 esquerda, 1 centro, 2 direita; vertical 0 base, 1 meio, 2
/// topo) e a rotação em graus (90 lê de baixo para cima, então a largura vai na vertical).
fn caixa(valor: &str, altura: f64, (ax, ay): (f64, f64), rotacao: f64, h: u8, v: u8) -> [f64; 4] {
    let w = largura_do_texto(valor, altura);
    let (u0, u1) = match h {
        1 => (-w / 2.0, w / 2.0),
        2 => (-w, 0.0),
        _ => (0.0, w),
    };
    let (v0, v1) = match v {
        1 => (-altura / 2.0, altura / 2.0),
        2 => (-altura, 0.0),
        _ => (0.0, altura),
    };
    if rotacao == 90.0 {
        [ax - v1, ay + u0, ax - v0, ay + u1]
    } else {
        [ax + u0, ay + v0, ax + u1, ay + v1]
    }
}

/// As caixas de todos os textos da vista: os do desenho, e os das cotas, que ficam no bloco `*D` de
/// cada uma (a cota escreve o número como texto de várias linhas, com o anexo: 1 a 9, em cima à
/// esquerda, meio, embaixo à direita).
fn caixas_dos_textos(v: &Vista) -> Vec<(String, [f64; 4])> {
    let mut saida = Vec::new();
    let do_desenho = v.documento.modelo.iter();
    let dos_blocos = v.documento.blocos.iter().flat_map(|b| b.entidades.iter());
    for e in do_desenho.chain(dos_blocos) {
        match &e.forma {
            Forma2D::Texto(t) => {
                let h = match t.alinhamento_h {
                    1 => 1,
                    2 => 2,
                    _ => 0,
                };
                let vert = match t.alinhamento_v {
                    2 => 1,
                    3 => 2,
                    _ => 0,
                };
                let c = caixa(
                    &t.valor,
                    t.altura,
                    (t.posicao.x, t.posicao.y),
                    t.rotacao,
                    h,
                    vert,
                );
                saida.push((t.valor.clone(), c));
            }
            Forma2D::TextoMultilinha(t) => {
                // anexo 1 a 9: a coluna é (anexo - 1) % 3 (0 esquerda, 1 centro, 2 direita) e a
                // linha é (anexo - 1) / 3 (0 em cima, 1 meio, 2 embaixo).
                let coluna = ((t.anexo - 1) % 3) as u8;
                let linha = 2 - ((t.anexo - 1) / 3) as u8;
                let vert = match linha {
                    2 => 2,
                    1 => 1,
                    _ => 0,
                };
                let c = caixa(
                    &t.valor,
                    t.altura,
                    (t.posicao.x, t.posicao.y),
                    t.rotacao,
                    coluna,
                    vert,
                );
                saida.push((t.valor.clone(), c));
            }
            _ => {}
        }
    }
    saida
}

/// Nenhuma caixa de texto da vista toca a de outro (encostar não conta).
fn nenhum_texto_toca_outro(v: &Vista, quem: &str) {
    let caixas = caixas_dos_textos(v);
    for (i, (ta, a)) in caixas.iter().enumerate() {
        for (tb, b) in &caixas[i + 1..] {
            let toca = a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
            assert!(!toca, "{quem}: {ta:?} {a:?} toca {tb:?} {b:?}");
        }
    }
}

/// Uma letra de furo: uma ou duas letras maiúsculas (A, B... Z, AA...), como as da legenda.
fn e_letra(valor: &str) -> bool {
    !valor.is_empty() && valor.len() <= 2 && valor.chars().all(|c| c.is_ascii_uppercase())
}

/// Distância de um ponto (cx, cy) até uma caixa (x0, y0, x1, y1); zero se ele está dentro.
fn distancia_ate_caixa(cx: f64, cy: f64, b: [f64; 4]) -> f64 {
    let dx = (b[0] - cx).max(cx - b[2]).max(0.0);
    let dy = (b[1] - cy).max(cy - b[3]).max(0.0);
    dx.hypot(dy)
}

/// Correção 5 (7a2): nas faces largas, cada letra de furo que está na principal ou na oposta fica inteira
/// dentro do retângulo da face, com 0,3 mm de papel de folga; e os nomes das pontas das bordas não
/// encostam no círculo do zero (raio de 1 mm de papel). `comprimento` e `largura` em mm do modelo; `e`
/// é a escala. A face oposta sai em cima do título dela: o topo é o título menos 5,5 mm de papel.
fn letras_e_pontas_no_lugar(
    v: &Vista,
    comprimento: f64,
    largura: f64,
    e: f64,
    quem: &str,
    letras_dentro: bool,
) {
    let ts = caixas_dos_textos(v);
    let base_do = |titulo: &str| ts.iter().find(|(t, _)| t == titulo).map(|(_, c)| c[1]);
    let topo_principal = base_do("FACE PRINCIPAL").expect("título da principal") - 11.0 * e;
    let mut faces = vec![[0.0, topo_principal - largura, comprimento, topo_principal]];
    if let Some(y) = base_do("FACE OPOSTA (peça virada)") {
        let topo_oposta = y - 5.5 * e;
        faces.push([0.0, topo_oposta - largura, comprimento, topo_oposta]);
    }
    let folga = 0.3 * e;
    // Uma letra é "da face" quando o centro dela está a até 2 mm de papel do retângulo (ou dentro).
    let perto = 2.0 * e;
    for (valor, c) in &ts {
        if !e_letra(valor) {
            continue;
        }
        let (cx, cy) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
        for r in &faces {
            let da_face = cx >= r[0] - perto
                && cx <= r[2] + perto
                && cy >= r[1] - perto
                && cy <= r[3] + perto;
            if da_face && letras_dentro {
                let dentro = c[0] >= r[0] + folga
                    && c[1] >= r[1] + folga
                    && c[2] <= r[2] - folga
                    && c[3] <= r[3] - folga;
                assert!(
                    dentro,
                    "{quem}: a letra {valor:?} {c:?} não cabe inteira na face {r:?} com 0,3 mm de folga"
                );
            }
        }
    }
    // O círculo do zero é o de raio 1 mm de papel (a única marca TEXTO com esse raio).
    let zeros: Vec<(f64, f64, f64)> = circulos(v, camadas::TEXTO)
        .into_iter()
        .filter(|(_, _, r)| (r - e).abs() < 1e-9)
        .collect();
    for (valor, c) in &ts {
        if !["C1", "C2", "L1", "L2"].contains(&valor.as_str()) {
            continue;
        }
        for &(x, y, r) in &zeros {
            let d = distancia_ate_caixa(x, y, *c);
            assert!(
                d >= r,
                "{quem}: o nome {valor:?} {c:?} encosta no círculo do zero em ({x}, {y}): {d} < {r}"
            );
        }
    }
}

/// Furo passante de `(x, y)` Ø `d`, na face (mm).
fn furo_passante(face: Face, x: f64, y: f64, d: f64, prof: f64) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(prof),
        passante: true,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

/// Mede a chapa do móvel (comprimento, largura) em mm.
fn medidas_da_peca(p: &mut Projeto, chapa: Id<Chapa>, comprimento: f64, largura: f64) {
    p.transacao("medidas da peça", |tx| {
        tx.alterar(chapa, |ch: &mut Chapa| {
            ch.comprimento = mm(comprimento);
            ch.largura = mm(largura);
        })
    })
    .expect("medidas da peça");
}

/// As peças reais (comprimento, largura e furação), em mm. Lateral com a base padrão (720 x 560); base
/// 764 x 560 com o rasgo de 6,5 da face principal (535,55 a 542,05); divisória 684 x 535,8; porta 717 x 397;
/// e, da correção 3 (7a3), a peça estreita 177,8 x 597, a travessa 564 x 80 com rasgo no verso e a peça
/// de 60 x 60 com um furo no meio (diâmetro e profundidade dele são de teste). Da rodada 4 (7a4), a torre
/// lateral 2100 x 560, a base do L 1464 x 560 (a base real com o Ø15 em x = 1430 e as furações do L), e a
/// divisória com L2 de mais três furos.
fn peca_real(nome: &str) -> (f64, f64, Vec<Usinagem>) {
    let mut u: Vec<Usinagem> = Vec::new();
    let mut furos = |face: Face, pontos: &[(f64, f64)], d: f64, prof: f64| {
        for &(x, y) in pontos {
            u.push(furo(face, x, y, d, prof));
        }
    };
    match nome {
        "lateral" => {
            furos(
                Face::Principal,
                &[
                    (9.0, 50.0),
                    (9.0, 280.0),
                    (9.0, 510.0),
                    (711.0, 24.0),
                    (711.0, 520.0),
                ],
                5.0,
                11.0,
            );
            furos(
                Face::Principal,
                &[(9.0, 82.0), (9.0, 312.0), (9.0, 478.0), (711.0, 56.0)],
                8.0,
                11.0,
            );
            furos(
                Face::Principal,
                &[(85.5, 37.0), (117.5, 37.0), (602.5, 37.0), (634.5, 37.0)],
                5.0,
                12.0,
            );
            for x in [276.0, 308.0, 340.0, 372.0, 404.0, 436.0, 468.0] {
                furos(Face::Principal, &[(x, 37.0), (x, 498.8)], 5.0, 10.0);
            }
            u.push(rasgo(Face::Principal, 0.0, 545.0, 720.0, 545.0, 6.0));
            (720.0, 560.0, u)
        }
        "base" => {
            furos(
                Face::Principal,
                &[
                    (34.0, 50.0),
                    (34.0, 280.0),
                    (34.0, 510.0),
                    (730.0, 50.0),
                    (730.0, 280.0),
                    (730.0, 510.0),
                ],
                15.0,
                13.5,
            );
            for face in [Face::L1, Face::L2] {
                furos(face, &[(50.0, 9.0), (280.0, 9.0), (510.0, 9.0)], 8.0, 34.0);
                furos(face, &[(82.0, 9.0), (312.0, 9.0), (478.0, 9.0)], 8.0, 20.0);
            }
            u.push(rasgo(Face::Principal, 0.0, 538.8, 764.0, 538.8, 6.5));
            (764.0, 560.0, u)
        }
        "estreita" => {
            furos(Face::Principal, &[(88.9, 234.5), (88.9, 362.5)], 5.0, 18.0);
            (177.8, 597.0, u)
        }
        "travessa" => {
            furos(Face::Verso, &[(34.0, 40.0), (530.0, 40.0)], 15.0, 13.5);
            for face in [Face::L1, Face::L2] {
                furos(face, &[(40.0, 9.0)], 8.0, 34.0);
            }
            u.push(rasgo(Face::Verso, 0.0, 58.8, 564.0, 58.8, 6.5));
            (564.0, 80.0, u)
        }
        "pequena" => {
            u.push(furo(Face::Principal, 30.0, 30.0, 5.0, 11.0));
            (60.0, 60.0, u)
        }
        "torre" => {
            furos(
                Face::Principal,
                &[
                    (9.0, 50.0),
                    (9.0, 280.0),
                    (9.0, 510.0),
                    (2091.0, 50.0),
                    (2091.0, 280.0),
                    (2091.0, 510.0),
                ],
                5.0,
                11.0,
            );
            furos(
                Face::Principal,
                &[
                    (9.0, 82.0),
                    (9.0, 312.0),
                    (9.0, 478.0),
                    (2091.0, 82.0),
                    (2091.0, 312.0),
                    (2091.0, 478.0),
                ],
                8.0,
                11.0,
            );
            for x in [
                85.5, 117.5, 559.7, 591.7, 1034.0, 1066.0, 1508.2, 1540.2, 1982.5, 2014.5,
            ] {
                furos(Face::Principal, &[(x, 37.0)], 5.0, 12.0);
            }
            for i in 0..7 {
                let i = f64::from(i);
                for x in [341.4, 757.8, 1174.2, 1590.6] {
                    furos(
                        Face::Principal,
                        &[(x + 32.0 * i, 37.0), (x + 32.0 * i, 498.8)],
                        5.0,
                        10.0,
                    );
                }
            }
            u.push(rasgo(Face::Principal, 0.0, 538.8, 2100.0, 538.8, 6.5));
            (2100.0, 560.0, u)
        }
        "base_l" => {
            furos(
                Face::Principal,
                &[
                    (34.0, 50.0),
                    (34.0, 280.0),
                    (34.0, 510.0),
                    (1430.0, 50.0),
                    (1430.0, 280.0),
                    (1430.0, 510.0),
                ],
                15.0,
                13.5,
            );
            for face in [Face::L1, Face::L2] {
                furos(face, &[(50.0, 9.0), (280.0, 9.0), (510.0, 9.0)], 8.0, 34.0);
                furos(face, &[(82.0, 9.0), (312.0, 9.0), (478.0, 9.0)], 8.0, 20.0);
            }
            furos(
                Face::Principal,
                &[(895.0, 50.0), (895.0, 267.9), (895.0, 485.8)],
                5.0,
                11.0,
            );
            furos(
                Face::Principal,
                &[(895.0, 82.0), (895.0, 299.9), (895.0, 453.8)],
                8.0,
                11.0,
            );
            u.push(rasgo(Face::Principal, 0.0, 538.8, 1464.0, 538.8, 6.5));
            (1464.0, 560.0, u)
        }
        "divisoria" => {
            furos(Face::L1, &[(50.0, 9.0), (485.8, 9.0)], 8.0, 34.0);
            furos(
                Face::L2,
                &[(24.0, 9.0), (50.0, 9.0), (485.8, 9.0), (507.9, 9.0)],
                8.0,
                34.0,
            );
            furos(Face::L2, &[(56.0, 9.0)], 8.0, 20.0);
            for x in [234.0, 266.0, 298.0, 330.0, 362.0, 394.0, 426.0] {
                furos(Face::Principal, &[(x, 37.0), (x, 498.8)], 5.0, 10.0);
                furos(Face::Verso, &[(x, 69.0), (x, 466.8)], 5.0, 10.0);
            }
            (684.0, 535.8, u)
        }
        _ => {
            furos(Face::Principal, &[(100.0, 22.5), (617.0, 22.5)], 35.0, 12.5);
            u.push(furo_passante(Face::Principal, 539.0, 347.0, 5.0, 18.0));
            u.push(furo_passante(Face::Principal, 667.0, 347.0, 5.0, 18.0));
            (717.0, 397.0, u)
        }
    }
}

/// Correção 1: as quatro bordas com furo a 50 mm do zero. C2 e L1 são espelhadas (zero à direita).
#[test]
fn bordas_c2_e_l1_sao_espelhadas_e_o_zero_fica_a_direita() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::C1, 50.0, 9.0, 5.0, 11.0),
            furo(Face::C2, 50.0, 9.0, 5.0, 11.0),
            furo(Face::L1, 50.0, 9.0, 5.0, 11.0),
            furo(Face::L2, 50.0, 9.0, 5.0, 11.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    // (borda, x do centro do furo, x do zero, vizinha à esquerda, vizinha à direita, comprimento)
    let casos = [
        ("C1", 50.0, 0.0, "L1", "L2", 720.0),
        ("C2", 670.0, 720.0, "L2", "L1", 720.0),
        ("L1", 510.0, 560.0, "C2", "C1", 560.0),
        ("L2", 50.0, 0.0, "C1", "C2", 560.0),
    ];
    for (nome, centro_x, zero_x, esquerda, direita, tx) in casos {
        let titulo = titulo_da_borda(nome);
        let y_titulo = y_do_titulo(&v, &titulo).unwrap_or_else(|| panic!("sem {titulo}"));
        // Espessura 18 e recuo do título de 5,5 mm de papel: o zero da faixa fica nesse y.
        let oy = y_titulo - 18.0 - 5.5 * E5;
        let meio = oy + 9.0;
        assert!(
            circulos(&v, camadas::CHAPA)
                .iter()
                .any(|c| (c.0 - centro_x).abs() < 1e-6
                    && (c.1 - meio).abs() < 1e-6
                    && (c.2 - 2.5).abs() < 1e-6),
            "{nome}: o furo sai em x = {centro_x}"
        );
        assert!(
            circulos(&v, camadas::TEXTO)
                .iter()
                .any(|c| (c.0 - zero_x).abs() < 1e-6
                    && (c.1 - oy).abs() < 1e-6
                    && (c.2 - E5).abs() < 1e-6),
            "{nome}: a marca do zero sai em x = {zero_x}"
        );
        let (valores_x, _) = valores_do_bloco(&v, &titulo, 5.5, 18.0, E5).expect(nome);
        assert!(
            valores_x
                .iter()
                .any(|t| t.valor == "50" && (t.x - centro_x).abs() < 1e-6),
            "{nome}: o texto 50 sai no centro do furo: {valores_x:?}"
        );
        assert!(
            valores_x
                .iter()
                .any(|t| t.valor == "0" && (t.x - zero_x).abs() < 1e-6),
            "{nome}: o zero sai do lado do zero: {valores_x:?}"
        );
        let nome_em = |quem: &str, x: f64| {
            textos(&v)
                .iter()
                .any(|t| t.valor == quem && (t.x - x).abs() < 1e-6 && (t.y - meio).abs() < 1e-6)
        };
        // Correção 4 (7a2): o nome da ponta fica a 4,5 mm de papel do contorno (22,5 mm a 1:5).
        assert!(nome_em(esquerda, -22.5), "{nome}: {esquerda} à esquerda");
        assert!(nome_em(direita, tx + 22.5), "{nome}: {direita} à direita");
    }
}

/// Correção 2: na principal, L2 a 11 mm de papel à direita do contorno e C2 a 11 mm acima, no meio.
#[test]
fn l2_e_c2_da_principal_ficam_longe_da_cota_e_c2_vai_para_o_lado_do_titulo_quando_estreita() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let v = ficha(&p, m, base, E5);
    let l2 = textos(&v)
        .into_iter()
        .find(|t| t.valor == "L2")
        .expect("L2");
    assert!((l2.x - 775.0).abs() < 1e-6, "L2 em x = {}", l2.x);
    assert!((l2.y - 280.0).abs() < 1e-6, "L2 em y = {}", l2.y);
    let c2 = textos(&v)
        .into_iter()
        .find(|t| t.valor == "C2")
        .expect("C2");
    assert!((c2.x - 360.0).abs() < 1e-6, "C2 no meio: {}", c2.x);
    // Correção 2 (7a2): o C2 fica a 12,5 mm de papel acima do contorno (560 + 12,5 x 5), e o L2 a 11.
    assert!((c2.y - 622.5).abs() < 1e-6, "C2 a 12,5 mm acima: {}", c2.y);

    // Peça estreita (200 de comprimento): o centro do C2 sai no maior entre o meio e o fim do título
    // mais 4 mm de papel (correção 1, 7a3: regra única, sem a condição de caber lado a lado).
    medidas_da_peca(&mut p, base, 200.0, 560.0);
    let v = ficha(&p, m, base, E5);
    let titulo = "FACE PRINCIPAL";
    let fim_do_titulo = largura_do_texto(titulo, 2.5 * E5);
    let w_c2 = largura_do_texto("C2", 2.5 * E5);
    assert!(
        100.0 - w_c2 / 2.0 < fim_do_titulo + 4.0 * E5,
        "a peça precisa ser estreita para o teste valer"
    );
    let c2 = textos(&v)
        .into_iter()
        .find(|t| t.valor == "C2")
        .expect("C2");
    assert!(
        (c2.x - (fim_do_titulo + 4.0 * E5)).abs() < 1e-6,
        "o centro do C2 devia estar em {}, e está em {}",
        fim_do_titulo + 4.0 * E5,
        c2.x
    );
    nenhum_texto_toca_outro(&v, "peça estreita");
}

/// Correção 3: furo de borda com centro fora da espessura passa da borda e avisa; dentro, não.
#[test]
fn furo_de_borda_fora_da_espessura_avisa_e_o_de_dentro_nao() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(&mut p, base, vec![furo(Face::C1, 100.0, 25.0, 5.0, 11.0)]);
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas
                && a.mensagem == "1 usinagem(ns) passam da borda da peça: confira a furação."),
        "{:?}",
        v.avisos
    );
    usinar(&mut p, base, vec![furo(Face::C1, 100.0, 9.0, 5.0, 11.0)]);
    let v = ficha(&p, m, base, E5);
    assert!(
        !v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas),
        "{:?}",
        v.avisos
    );
}

/// Correção 4: altura de rebaixo e de rasgo na borda. Y que varia sai em faixa; no eixo, um número.
#[test]
fn altura_na_borda_sai_em_faixa_quando_o_y_varia() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let rebaixo = Usinagem::Rebaixo {
        face: Face::L1,
        contorno: vec![
            ponto(100.0, 4.0),
            ponto(200.0, 4.0),
            ponto(200.0, 14.0),
            ponto(100.0, 14.0),
        ],
        profundidade: mm(3.0),
        origem: OrigemUsinagem::Manual,
    };
    usinar(
        &mut p,
        base,
        vec![
            rebaixo,
            rasgo(Face::L2, 100.0, 4.0, 100.0, 14.0, 6.0),
            rasgo(Face::L1, 100.0, 9.0, 300.0, 9.0, 6.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    let legenda: Vec<String> = textos(&v).into_iter().map(|t| t.valor).collect();
    for esperado in [
        "Rebaixo prof. 3, altura 4 a 14 a partir da face oposta",
        "Rasgo larg. 6 prof. 8, altura 4 a 14 a partir da face oposta",
        "Rasgo larg. 6 prof. 8, altura 9 a partir da face oposta",
    ] {
        assert!(
            legenda.iter().any(|s| s == esperado),
            "{esperado} em {legenda:?}"
        );
    }
}

/// Correção 5: recorte que a união ignora (contorno que se cruza, em 8) sai na principal com letra
/// e, espelhado e sem letra, na oposta.
#[test]
fn recorte_ignorado_sai_na_principal_e_espelhado_na_oposta_sem_letra() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    // Contorno em 8: não tem os quatro cantos de um retângulo (senão conta como retângulo).
    // As arestas (250,200)-(350,300) e (350,220)-(250,300) se cruzam em (305,6; 255,6).
    let em_oito = vec![
        ponto(250.0, 200.0),
        ponto(350.0, 300.0),
        ponto(350.0, 220.0),
        ponto(250.0, 300.0),
    ];
    usinar(
        &mut p,
        base,
        vec![
            Usinagem::Recorte {
                contorno: em_oito,
                origem: OrigemUsinagem::Manual,
                fita: None,
            },
            furo(Face::Verso, 150.0, 200.0, 8.0, 13.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    let contem_x = |pl: &(Vec<(f64, f64)>, bool), xs: &[f64]| {
        pl.1 && pl.0.len() == 4
            && xs
                .iter()
                .all(|x| pl.0.iter().any(|q| (q.0 - x).abs() < 1e-6))
    };
    let todas = polilinhas(&v, camadas::CHAPA);
    assert!(
        todas.iter().any(|pl| contem_x(pl, &[250.0, 350.0])),
        "contorno em 8 na principal: {todas:?}"
    );
    assert!(
        todas.iter().any(|pl| contem_x(pl, &[370.0, 470.0])),
        "contorno em 8 espelhado na oposta (720 - x): {todas:?}"
    );
    let letra_a = textos(&v)
        .iter()
        .filter(|t| t.camada == camadas::TEXTO && t.valor == "A" && (t.altura - 9.0).abs() < 1e-6)
        .count();
    assert_eq!(letra_a, 1, "o recorte tem letra só na principal");
}

/// Losango no meio da peça: a união o recorta (não é mais recorte ignorado), então as quatro
/// arestas dele saem no contorno da peça, sem polilinha de recorte e sem o aviso de limite.
#[test]
fn losango_no_meio_faz_parte_do_contorno_da_peca() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let losango = vec![
        ponto(300.0, 200.0),
        ponto(350.0, 250.0),
        ponto(300.0, 300.0),
        ponto(250.0, 250.0),
    ];
    usinar(
        &mut p,
        base,
        vec![Usinagem::Recorte {
            contorno: losango,
            origem: OrigemUsinagem::Manual,
            fita: None,
        }],
    );
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos
            .iter()
            .all(|a| a.codigo != CodigoDeAviso::LimiteDeTrabalho),
        "{:?}",
        v.avisos
    );
    // Nenhuma polilinha de quatro pontos é o losango como recorte ignorado.
    let losango_como_polilinha = polilinhas(&v, camadas::CHAPA)
        .iter()
        .any(|pl| pl.1 && pl.0.len() == 4 && pl.0.iter().any(|q| (q.0 - 250.0).abs() < 1e-6));
    assert!(
        !losango_como_polilinha,
        "losango saiu como recorte ignorado"
    );
    // As quatro arestas do losango estão no contorno (ponta com ponta, nos dois sentidos).
    let arestas = linhas(&v, camadas::MOVEL);
    let tem = |a: (f64, f64), b: (f64, f64)| {
        arestas.iter().any(|&(x, y)| {
            (x == a && y == b)
                || (x == b && y == a)
                || ((x.0 - a.0).abs() < 1e-6
                    && (x.1 - a.1).abs() < 1e-6
                    && (y.0 - b.0).abs() < 1e-6
                    && (y.1 - b.1).abs() < 1e-6)
                || ((x.0 - b.0).abs() < 1e-6
                    && (x.1 - b.1).abs() < 1e-6
                    && (y.0 - a.0).abs() < 1e-6
                    && (y.1 - a.1).abs() < 1e-6)
        })
    };
    let pontos = [
        (300.0, 200.0),
        (350.0, 250.0),
        (300.0, 300.0),
        (250.0, 250.0),
    ];
    for k in 0..4 {
        let (a, b) = (pontos[k], pontos[(k + 1) % 4]);
        assert!(
            tem(a, b),
            "aresta do losango {a:?}-{b:?} faltando no contorno"
        );
    }
}

/// Correção 6 (com o item 8): teste de rebaixo na principal, com letra e legenda.
#[test]
fn rebaixo_da_principal_sai_com_polilinha_letra_e_legenda() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let contorno = vec![
        ponto(100.0, 100.0),
        ponto(200.0, 100.0),
        ponto(200.0, 150.0),
        ponto(100.0, 150.0),
    ];
    usinar(
        &mut p,
        base,
        vec![Usinagem::Rebaixo {
            face: Face::Principal,
            contorno,
            profundidade: mm(3.0),
            origem: OrigemUsinagem::Manual,
        }],
    );
    let v = ficha(&p, m, base, E5);
    assert!(
        polilinhas(&v, camadas::CHAPA)
            .iter()
            .any(|pl| pl.1 && pl.0.len() == 4),
        "polilinha fechada do rebaixo"
    );
    let (px, py) = valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, 560.0, E5).expect("principal");
    assert_eq!(conjunto(&px), esperado(&["0", "100", "200"]));
    assert_eq!(conjunto(&py), esperado(&["0", "100", "150"]));
    assert!(
        textos(&v)
            .iter()
            .any(|t| t.valor == "A" && t.camada == camadas::TEXTO)
    );
    assert!(textos(&v).iter().any(|t| t.valor == "Rebaixo prof. 3"));
}

/// Teste do rasgo inclinado: os dois extremos cotados em x e em y; o retângulo com a largura centrada.
#[test]
fn rasgo_inclinado_cota_os_extremos_e_o_retangulo_fica_centrado_no_eixo() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![rasgo(Face::Principal, 100.0, 100.0, 300.0, 200.0, 6.0)],
    );
    let v = ficha(&p, m, base, E5);
    let (px, py) = valores_do_bloco(&v, "FACE PRINCIPAL", 11.0, 560.0, E5).expect("principal");
    assert_eq!(conjunto(&px), esperado(&["0", "100", "300"]));
    assert_eq!(conjunto(&py), esperado(&["0", "100", "200"]));
    let (pontos, fechada) = polilinhas(&v, camadas::CHAPA)
        .into_iter()
        .find(|(pts, _)| pts.len() == 4)
        .expect("retângulo do rasgo");
    assert!(fechada);
    let (ax, ay, bx, by): (f64, f64, f64, f64) = (100.0, 100.0, 300.0, 200.0);
    let comprimento = ((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt();
    for (x, y) in pontos {
        let dist = ((bx - ax) * (ay - y) - (ax - x) * (by - ay)).abs() / comprimento;
        assert!((dist - 3.0).abs() < 1e-6, "vértice a {dist} do eixo");
    }
    assert!(
        textos(&v)
            .iter()
            .any(|t| t.valor == "Rasgo larg. 6 prof. 8")
    );
}

/// Correção 7: o cabeçalho corta só o nome da peça e o nome do móvel; a linha 2 começa pelas medidas.
#[test]
fn cabecalho_corta_so_o_nome_da_peca_e_o_nome_do_movel() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let nome_do_movel = "Armário de cozinha ".repeat(12);
    let m = movel_em(&mut p, amb, &nome_do_movel, 0.0, 0.0, (720.0, 560.0, 800.0));
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("chapa da base");
    p.transacao("nome da peça", |tx| {
        tx.alterar(base, |ch: &mut Chapa| {
            ch.nome = Some("Lateral com nome muito comprido ".repeat(8));
        })
    })
    .expect("nome");
    let v = ficha(&p, m, base, E5);
    let cabecalho = |y: f64| -> String {
        textos(&v)
            .into_iter()
            .find(|t| {
                (t.y - y).abs() < 1e-6
                    && t.camada == camadas::TEXTO
                    && (t.altura - 12.5).abs() < 1e-6
            })
            .map(|t| t.valor)
            .unwrap_or_default()
    };
    let linha1 = cabecalho(690.0);
    let linha2 = cabecalho(667.5);
    let linha3 = cabecalho(645.0);
    assert!(linha1.starts_with("A DEFINIR  "), "{linha1}");
    assert!(
        linha1.contains('\u{2026}'),
        "o nome da peça sai cortado: {linha1}"
    );
    assert!(
        linha2.starts_with("720 x 560 x 18 mm (medida final) · "),
        "{linha2}"
    );
    assert!(
        linha2.contains('\u{2026}'),
        "o nome do móvel sai cortado: {linha2}"
    );
    assert!(linha3.starts_with("Fita: "), "{linha3}");
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::TextoCortado),
        "{:?}",
        v.avisos
    );
}

/// Rodada 4 (7a4): material de 80 caracteres deixa a medida final (que não corta) mais larga que a
/// coluna. A linha 2 então corta a linha inteira pelo fim, e continua começando pela medida final.
#[test]
fn cabecalho_com_material_de_oitenta_caracteres_corta_a_linha_inteira_pelo_fim() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_em(&mut p, amb, "Armário", 0.0, 0.0, (720.0, 560.0, 800.0));
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("chapa da base");
    let nome: String = "Laminado melamínico texturizado de alta resistência, linha premium "
        .chars()
        .cycle()
        .take(80)
        .collect();
    assert_eq!(nome.chars().count(), 80);
    let material = inserir(
        &mut p,
        Material {
            nome: nome.clone(),
            codigo: "LAM-80".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio: false,
                refilo: mm(0.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        },
    );
    p.transacao("material da peça", |tx| {
        tx.alterar(base, |ch: &mut Chapa| ch.material = material)
    })
    .expect("material");
    let v = ficha(&p, m, base, E5);
    let linha2 = textos(&v)
        .into_iter()
        .find(|t| {
            (t.y - 667.5).abs() < 1e-6
                && t.camada == camadas::TEXTO
                && (t.altura - 12.5).abs() < 1e-6
        })
        .map(|t| t.valor)
        .unwrap_or_default();
    assert!(
        linha2.starts_with("720 x 560 x 18 mm (medida final)"),
        "a linha 2 devia começar pela medida final: {linha2:?}"
    );
    assert!(
        linha2.contains('\u{2026}') && linha2.chars().count() < 120,
        "a linha 2 devia sair cortada pelo fim: {linha2:?}"
    );
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::TextoCortado),
        "{:?}",
        v.avisos
    );
}

/// Correção 8: profundidade ≤ 0 ou ≥ a espessura atravessada avisa; a usinagem continua desenhada. O
/// passante não conta.
#[test]
fn profundidade_fora_da_espessura_avisa_e_continua_desenhada() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 50.0, 50.0, 5.0, 0.0),
            furo(Face::Principal, 100.0, 50.0, 5.0, 18.0),
            furo_passante(Face::Principal, 150.0, 50.0, 5.0, 18.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos.iter().any(|a| a.codigo == CodigoDeAviso::CotasIncompletas
            && a.mensagem
                == "2 usinagem(ns) com profundidade fora da espessura da peça: confira a furação."),
        "{:?}",
        v.avisos
    );
    assert_eq!(
        circulos(&v, camadas::CHAPA).len(),
        3,
        "as três continuam desenhadas"
    );
}

/// Correção 9: a ficha não tem origens (nenhum balão a clicar).
#[test]
fn origens_da_ficha_saem_vazias() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![furo(Face::Principal, 50.0, 50.0, 5.0, 11.0)],
    );
    let v = ficha(&p, m, base, E5);
    assert!(v.origens.is_empty(), "{:?}", v.origens);
}

/// Correção 10: com cotas desligadas somem só as duas cotas totais; os valores ficam.
#[test]
fn com_cotas_desligadas_somem_so_as_totais_e_os_valores_ficam() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 50.0, 50.0, 5.0, 11.0),
            furo(Face::Verso, 60.0, 30.0, 8.0, 13.0),
        ],
    );
    let com = ficha(&p, m, base, E5);
    let sem = gerar_detalhe_de_marcenaria(
        &p,
        m,
        ConteudoDaMarcenaria::FichaDePeca { chapa: base },
        &ParametrosVista {
            escala: E5,
            cotas: false,
            ..ParametrosVista::default()
        },
    );
    let cotas_no_desenho = |v: &Vista| {
        v.documento
            .modelo
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
            .count()
    };
    assert_eq!(cotas_no_desenho(&com), 2);
    assert_eq!(cotas_no_desenho(&sem), 0);
    assert_eq!(com.cotas, 2);
    assert_eq!(sem.cotas, 0);
    let valores = |v: &Vista| {
        let mut s: Vec<String> = textos(v)
            .into_iter()
            .filter(|t| t.camada == camadas::COTA)
            .map(|t| t.valor)
            .collect();
        s.sort();
        s
    };
    assert_eq!(valores(&com), valores(&sem));
    assert!(!valores(&sem).is_empty());
}

/// Correção 11: a legenda tem as quatro colunas na mesma linha (mesmo y), nas posições 0, 8, 38 e
/// 50 mm de papel.
#[test]
fn legenda_tem_as_quatro_colunas_na_mesma_linha() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 9.0, 50.0, 5.0, 11.0),
            furo(Face::Principal, 9.0, 82.0, 8.0, 11.0),
            furo(Face::Verso, 100.0, 22.5, 15.0, 13.5),
            furo(Face::L1, 280.0, 9.0, 8.0, 34.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    let mut linhas: BTreeMap<i64, Vec<(f64, String)>> = BTreeMap::new();
    for t in textos(&v) {
        if t.camada == camadas::TEXTO && (t.altura - 11.0).abs() < 1e-6 {
            linhas
                .entry((t.y * 1000.0).round() as i64)
                .or_default()
                .push((t.x, t.valor));
        }
    }
    assert_eq!(
        linhas.len(),
        4,
        "uma linha por (face, letra, altura): {linhas:?}"
    );
    for (y, mut colunas) in linhas {
        colunas.sort_by(|a, b| a.0.total_cmp(&b.0));
        let xs: Vec<f64> = colunas.iter().map(|c| c.0).collect();
        assert_eq!(
            xs,
            vec![0.0, 40.0, 190.0, 250.0],
            "linha em y {y}: {colunas:?}"
        );
        assert_eq!(colunas.len(), 4);
    }
}

/// Correção 11: a letra de cada furo é a mais perto do centro dele e é a do tipo dele.
#[test]
fn letra_de_cada_furo_e_a_mais_perto_dele_e_a_do_seu_tipo() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![
            furo(Face::Principal, 9.0, 50.0, 5.0, 11.0),
            furo(Face::Principal, 9.0, 82.0, 8.0, 11.0),
            furo(Face::Principal, 37.0, 498.8, 5.0, 11.0),
            furo(Face::Verso, 100.0, 22.5, 15.0, 13.5),
            furo(Face::L1, 280.0, 9.0, 8.0, 34.0),
        ],
    );
    let v = ficha(&p, m, base, E5);
    let oy_oposta = y_do_titulo(&v, "FACE OPOSTA (peça virada)").expect("oposta") - 560.0 - 27.5;
    let oy_l1 = y_do_titulo(&v, &titulo_da_borda("L1")).expect("L1") - 18.0 - 27.5;
    let letras: Vec<Txt> = textos(&v)
        .into_iter()
        .filter(|t| t.camada == camadas::TEXTO && (t.altura - 9.0).abs() < 1e-6)
        .collect();
    // (centro do furo no documento, letra esperada): A = Ø5 p11, B = Ø8 p11, C = Ø15, D = Ø8 p34.
    let casos = [
        ((9.0, 50.0), "A"),
        ((9.0, 82.0), "B"),
        ((37.0, 498.8), "A"),
        ((620.0, oy_oposta + 22.5), "C"),
        ((560.0 - 280.0, oy_l1 + 9.0), "D"),
    ];
    for ((x, y), esperada) in casos {
        let mais_perto = letras
            .iter()
            .min_by(|a, b| {
                let da = (a.x - x).hypot(a.y - y);
                let db = (b.x - x).hypot(b.y - y);
                da.total_cmp(&db)
            })
            .expect("letra");
        assert_eq!(mais_perto.valor, esperada, "furo em ({x}; {y})");
        assert!(
            (mais_perto.x - x).hypot(mais_perto.y - y) < 30.0,
            "a letra fica perto do furo"
        );
    }
}

/// Correção 11: escareado tem o segundo círculo (raio × 2) e a legenda diz "escareado".
#[test]
fn furo_escareado_tem_o_segundo_circulo_e_a_legenda() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![Usinagem::Furo {
            face: Face::Principal,
            x: mm(50.0),
            y: mm(50.0),
            diametro: mm(5.0),
            profundidade: mm(11.0),
            passante: false,
            escareado: true,
            origem: OrigemUsinagem::Manual,
        }],
    );
    let v = ficha(&p, m, base, E5);
    let cs = circulos(&v, camadas::CHAPA);
    assert!(cs.iter().any(|c| (c.2 - 2.5).abs() < 1e-6), "{cs:?}");
    assert!(cs.iter().any(|c| (c.2 - 5.0).abs() < 1e-6), "{cs:?}");
    assert!(
        textos(&v)
            .iter()
            .any(|t| t.valor == "Furo Ø5 prof. 11, escareado")
    );
}

/// Correção 11: o teto de letras é 600; a 601ª usinagem fica sem letra, com o aviso.
#[test]
fn teto_de_seiscentas_letras_e_o_aviso() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let usinagens: Vec<Usinagem> = (1..=601)
        .map(|i| furo(Face::Principal, f64::from(i), 50.0, 5.0, 11.0))
        .collect();
    usinar(&mut p, base, usinagens);
    let v = ficha(&p, m, base, E5);
    let letras_a = textos(&v)
        .iter()
        .filter(|t| t.camada == camadas::TEXTO && t.valor == "A" && (t.altura - 9.0).abs() < 1e-6)
        .count();
    assert_eq!(letras_a, 600);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas
                && a.mensagem
                    == "Nem todas as medidas couberam na ficha: confira a furação no programa."),
        "{:?}",
        v.avisos
    );
}

/// Correção 11: `i32::MAX` numa coordenada não derruba a ficha; o furo passa da borda e avisa.
#[test]
fn coordenada_i32_max_nao_derruba_a_ficha() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    usinar(
        &mut p,
        base,
        vec![Usinagem::Furo {
            face: Face::Principal,
            x: Medida::de_um(i32::MAX),
            y: mm(50.0),
            diametro: mm(5.0),
            profundidade: mm(11.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }],
    );
    let v = ficha(&p, m, base, E5);
    assert!(
        v.avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::CotasIncompletas
                && a.mensagem == "1 usinagem(ns) passam da borda da peça: confira a furação."),
        "{:?}",
        v.avisos
    );
}

/// Documento com uma cota só, ligada à chapa pela `lig`.
fn documento_com_cota_ligada(lig: LigacaoObjeto) -> Documento2D {
    let mut cota = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(100.0, 0.0, 0.0),
        ..Cota::default()
    };
    cota.ligacoes[0].objeto = Some(lig);
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(cota)));
    d
}

/// Correção 11: a projeção da ficha só vale para a chapa dela na vista 0; a outra vista ou a outra
/// chapa devolvem `None` e a ligação fica como está.
#[test]
fn projetar_so_vale_para_a_chapa_da_ficha_na_vista_zero() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let outra = p
        .chapas_do_movel(m)
        .map(|(id, _)| id)
        .find(|id| *id != base)
        .expect("outra chapa");
    let projecao = ProjecaoDaVista::DetalheDeMarcenaria {
        movel: m,
        conteudo: ConteudoDaMarcenaria::FichaDePeca { chapa: base },
    };
    let ligacao = |chapa: Id<Chapa>, vista: u8| LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Chapas,
            id: chapa.uuid(),
        },
        referencia: ReferenciaObjeto::Chapa {
            x_max: true,
            y_max: true,
            z_max: true,
        },
        vista,
    };
    for (quem, lig) in [
        ("vista 1 da mesma chapa", ligacao(base, 1)),
        ("outra chapa, vista 0", ligacao(outra, 0)),
    ] {
        let mut doc = documento_com_cota_ligada(lig);
        let avisos = religar_cotas(&p, &mut doc, &projecao, &ParametrosVista::default());
        assert_eq!(avisos.len(), 1, "{quem}: {avisos:?}");
        assert_eq!(
            avisos[0].codigo,
            CodigoDeAviso::LigacaoNaoAvaliavel,
            "{quem}"
        );
    }
}

/// Rodada 4 (7a4): as letras de furo, em toda peça real, ficam longe do resto. Nenhuma toca outra
/// caixa de texto (isso já é de `nenhum_texto_toca_outro`), o círculo do zero, o furo de outra
/// caixa ou o contorno de uma faixa de borda, com a letra dentro dela ou acima. Os nomes de borda e
/// as letras de rasgo não entram nas contas de furo: só as letras de 1,8 mm de papel.
fn letras_de_furo_longe_do_resto(v: &Vista, e: f64, quem: &str) {
    let ts = caixas_dos_textos(v);
    let zeros: Vec<(f64, f64, f64)> = circulos(v, camadas::TEXTO)
        .into_iter()
        .filter(|(_, _, r)| (r - e).abs() < 1e-9)
        .collect();
    let furos: Vec<[f64; 4]> = circulos(v, camadas::CHAPA)
        .into_iter()
        .map(|(x, y, r)| {
            // O braço da cruz e o círculo: a caixa do furo é a maior das duas, como no desenho.
            let braco = (r + 0.8 * e).max(1.2 * e);
            let m = r.max(braco);
            [x - m, y - m, x + m, y + m]
        })
        .collect();
    let faixas: Vec<[f64; 4]> = polilinhas(v, camadas::MOVEL)
        .into_iter()
        .filter(|(pts, fechada)| *fechada && pts.len() == 4 && eixo_alinhado(pts))
        .map(|(pts, _)| caixa_de_pontos(&pts))
        .collect();
    for (valor, c) in &ts {
        if !e_letra(valor) {
            continue;
        }
        let (cx, cy) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
        for &(x, y, r) in &zeros {
            let d = distancia_ate_caixa(x, y, *c);
            assert!(
                d >= r - 1e-9,
                "{quem}: a letra {valor:?} {c:?} toca o círculo do zero em ({x}; {y})"
            );
        }
        for f in &furos {
            assert!(
                !toca_caixa(*c, *f),
                "{quem}: a letra {valor:?} {c:?} toca o furo {f:?}"
            );
        }
        for r in &faixas {
            let cabe = c[0] >= r[0] && c[1] >= r[1] && c[2] <= r[2] && c[3] <= r[3];
            assert!(
                !toca_caixa(*c, *r) || cabe,
                "{quem}: a letra {valor:?} em ({cx}; {cy}) {c:?} toca o contorno da faixa {r:?}"
            );
        }
    }
}

/// Chave do tipo de um furo, como a legenda separa: diâmetro, profundidade (zero se passante),
/// passante e escareado.
fn chave_do_furo(u: &Usinagem) -> Option<(i32, i32, bool, bool)> {
    match u {
        Usinagem::Furo {
            diametro,
            profundidade,
            passante,
            escareado,
            ..
        } => Some((
            diametro.um(),
            if *passante { 0 } else { profundidade.um() },
            *passante,
            *escareado,
        )),
        _ => None,
    }
}

/// Um ponto (x, y) de uma face da peça, no documento (mm do modelo), pela conta do desenho, à mão: a
/// principal em (x; topo - largura + y), com o topo 11 mm de papel abaixo do título; a oposta espelhada
/// (comprimento - x), com o título 5,5 mm de papel acima do topo; e cada borda com o título 5,5 mm de
/// papel acima da faixa de 18 mm, a C2 e a L1 espelhadas (zero à direita).
fn ponto_no_documento(
    v: &Vista,
    comprimento: f64,
    largura: f64,
    e: f64,
    face: Face,
    (x, y): (f64, f64),
) -> (f64, f64) {
    let oy_principal =
        y_do_titulo(v, "FACE PRINCIPAL").expect("título da principal") - 11.0 * e - largura;
    let oy_oposta = || {
        y_do_titulo(v, "FACE OPOSTA (peça virada)").expect("título da oposta") - 5.5 * e - largura
    };
    let oy_borda = |nome: &str| {
        y_do_titulo(v, &titulo_da_borda(nome)).expect("título da borda") - 18.0 - 5.5 * e
    };
    match face {
        Face::Principal => (x, oy_principal + y),
        Face::Verso => (comprimento - x, oy_oposta() + y),
        Face::C1 => (x, oy_borda("C1") + y),
        Face::C2 => (comprimento - x, oy_borda("C2") + y),
        Face::L1 => (largura - x, oy_borda("L1") + y),
        Face::L2 => (x, oy_borda("L2") + y),
    }
}

/// Um furo no documento: centro, chave do tipo e raio.
type FuroNoDocumento = ((f64, f64), (i32, i32, bool, bool), f64);

/// Os furos da peça no documento: centro, chave do tipo e raio (mm do documento).
fn furos_no_documento(
    v: &Vista,
    comprimento: f64,
    largura: f64,
    e: f64,
    usinagens: &[Usinagem],
) -> Vec<FuroNoDocumento> {
    let mut saida = Vec::new();
    for u in usinagens {
        let Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            ..
        } = u
        else {
            continue;
        };
        let xy = (x.um() as f64 / 1000.0, y.um() as f64 / 1000.0);
        let centro = ponto_no_documento(v, comprimento, largura, e, *face, xy);
        let r = diametro.um() as f64 / 2000.0;
        saida.push((centro, chave_do_furo(u).expect("furo"), r));
    }
    saida
}

/// Onde a letra de cada rasgo sai no documento: no meio, e, se o rasgo tem menos de 2,6 mm de papel, de
/// um lado ou do outro do eixo (meia largura mais 1,8 mm de papel). Essas letras não são de furo.
fn letras_de_rasgo_no_documento(
    v: &Vista,
    comprimento: f64,
    largura: f64,
    e: f64,
    usinagens: &[Usinagem],
) -> Vec<(f64, f64)> {
    let mut saida = Vec::new();
    for u in usinagens {
        let Usinagem::Rasgo {
            face,
            de,
            ate,
            largura: w,
            ..
        } = u
        else {
            continue;
        };
        let p1 = ponto_no_documento(
            v,
            comprimento,
            largura,
            e,
            *face,
            (mm_de(de.x), mm_de(de.y)),
        );
        let p2 = ponto_no_documento(
            v,
            comprimento,
            largura,
            e,
            *face,
            (mm_de(ate.x), mm_de(ate.y)),
        );
        let meio = ((p1.0 + p2.0) / 2.0, (p1.1 + p2.1) / 2.0);
        saida.push(meio);
        let w = w.um() as f64 / 1000.0;
        if w < 2.6 * e {
            let (dx, dy) = (p2.0 - p1.0, p2.1 - p1.1);
            let comp = dx.hypot(dy);
            let (nx, ny) = (-dy / comp, dx / comp);
            let d = w / 2.0 + 1.8 * e;
            saida.push((meio.0 + nx * d, meio.1 + ny * d));
            saida.push((meio.0 - nx * d, meio.1 - ny * d));
        }
    }
    saida
}

/// Um valor de `Medida` em mm, para a conta de documento.
fn mm_de(m: Medida) -> f64 {
    m.um() as f64 / 1000.0
}

/// Rodada 4 (7a4), (i): para cada letra de furo, o furo mais perto dela (centro a centro) é do tipo
/// dela. O tipo de uma letra é o que as instâncias dela dizem: todas têm o furo mais perto da mesma
/// chave, e letras diferentes têm chaves diferentes. Letra de rasgo, que fica longe de todo furo, não
/// entra. Com a letra de um tipo posta do lado de outro, este teste cai.
fn letra_de_cada_furo_e_a_do_seu_tipo(
    v: &Vista,
    comprimento: f64,
    largura: f64,
    e: f64,
    usinagens: &[Usinagem],
    quem: &str,
) {
    let furos = furos_no_documento(v, comprimento, largura, e, usinagens);
    assert!(!furos.is_empty(), "{quem}: a peça devia ter furos");
    let dist = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
    let mais_perto = |pos: (f64, f64)| {
        furos
            .iter()
            .map(|(c, k, r)| (*c, *k, *r, dist(pos, *c)))
            .min_by(|a, b| a.3.total_cmp(&b.3))
            .expect("furo")
    };
    let letras_de_rasgo = letras_de_rasgo_no_documento(v, comprimento, largura, e, usinagens);
    let mut tipo_da_letra: BTreeMap<String, (i32, i32, bool, bool)> = BTreeMap::new();
    for t in textos(v) {
        if t.camada != camadas::TEXTO || (t.altura - 1.8 * e).abs() > 1e-6 || !e_letra(&t.valor) {
            continue;
        }
        let pos = (t.x, t.y);
        if letras_de_rasgo.iter().any(|q| dist(pos, *q) < 1e-6) {
            continue;
        }
        // A letra de furo sai a raio + (1,6 a 5,6) mm de papel do centro do próprio furo (o passo k de
        // 0 a 4). Sem furo nessa faixa, é letra de rasgo ou de legenda, e não entra.
        let na_faixa = furos.iter().any(|(c, _, r)| {
            let d = dist(pos, *c);
            d >= r + 1.6 * e - 1e-6 && d <= r + 5.6 * e + 1e-6
        });
        if !na_faixa {
            continue;
        }
        let (_, chave, _, _) = mais_perto(pos);
        if let Some(antes) = tipo_da_letra.insert(t.valor.clone(), chave) {
            assert_eq!(
                antes, chave,
                "{quem}: a letra {:?} em {pos:?} tem o furo mais perto de outro tipo",
                t.valor
            );
        }
    }
    assert!(!tipo_da_letra.is_empty(), "{quem}: nenhuma letra de furo");
    let tipos: BTreeSet<(i32, i32, bool, bool)> = tipo_da_letra.values().copied().collect();
    assert_eq!(
        tipos.len(),
        tipo_da_letra.len(),
        "{quem}: duas letras de furo com o mesmo tipo: {tipo_da_letra:?}"
    );
}

/// Correção 11 e correção 5 (7a2), rodada 4 (7a4): as peças reais (item 12, e a torre e a base do L) não têm
/// texto sobre texto, a 1:5 e a 1:10; cada letra de furo é a do tipo dele e nenhuma sai sem lugar;
/// as letras de furo das faces ficam inteiras dentro delas, e os nomes das pontas longe do zero. Com o
/// L2 no lugar antigo (3 mm de papel) ou a letra na beira, este teste cai.
#[test]
fn pecas_reais_nenhum_texto_toca_outro_a_1_5_e_a_1_10() {
    for escala in [E5, 10.0] {
        for nome in [
            "lateral",
            "base",
            "divisoria",
            "porta",
            "estreita",
            "travessa",
            "pequena",
            "torre",
            "base_l",
        ] {
            let mut p = Projeto::novo("t");
            let (m, base) = movel_com_base(&mut p);
            let (comprimento, largura, usinagens) = peca_real(nome);
            medidas_da_peca(&mut p, base, comprimento, largura);
            usinar(&mut p, base, usinagens.clone());
            let v = ficha(&p, m, base, escala);
            let quem = format!("{nome} a 1:{escala}");
            nenhum_texto_toca_outro(&v, &quem);
            letras_de_furo_longe_do_resto(&v, escala, &quem);
            letra_de_cada_furo_e_a_do_seu_tipo(&v, comprimento, largura, escala, &usinagens, &quem);
            assert!(
                !v.avisos
                    .iter()
                    .any(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar),
                "{quem}: letra sem lugar: {:?}",
                v.avisos
            );
            // A peça de 60 x 60 a 1:10 tem 6 mm de papel de face: com o furo do meio (±1,2 mm de papel) e a
            // letra (±1,0 mm mais 0,3 de folga), nenhum dos 40 lugares cabe inteiro dentro dela. Pelo plano,
            // a letra sai da face como antes; aqui só essa conferência é dispensada, as outras valem.
            let letras_dentro = !(nome == "pequena" && escala > 5.0);
            letras_e_pontas_no_lugar(&v, comprimento, largura, escala, &quem, letras_dentro);
        }
    }
}

/// Correção 2 (7a3): a letra de furo não toca o retângulo de um rasgo paralelo a um eixo, na Base e na
/// travessa reais, a 1:5 e a 1:10. A letra do próprio rasgo fica no centro dele, de propósito: essa não conta.
#[test]
fn letra_de_furo_nao_toca_rasgo_na_base_e_na_travessa() {
    for escala in [E5, 10.0] {
        for nome in ["base", "travessa"] {
            let mut p = Projeto::novo("t");
            let (m, base) = movel_com_base(&mut p);
            let (comprimento, largura, usinagens) = peca_real(nome);
            medidas_da_peca(&mut p, base, comprimento, largura);
            usinar(&mut p, base, usinagens);
            let v = ficha(&p, m, base, escala);
            let quem = format!("{nome} a 1:{escala}");
            let rasgos: Vec<[f64; 4]> = polilinhas(&v, camadas::CHAPA)
                .into_iter()
                .filter(|(pts, fechada)| *fechada && pts.len() == 4 && eixo_alinhado(pts))
                .map(|(pts, _)| caixa_de_pontos(&pts))
                .collect();
            assert!(!rasgos.is_empty(), "{quem}: o rasgo devia ser desenhado");
            for (valor, c) in caixas_dos_textos(&v) {
                if !e_letra(&valor) {
                    continue;
                }
                let centro = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
                for r in &rasgos {
                    let do_rasgo = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
                    if (centro.0 - do_rasgo.0).hypot(centro.1 - do_rasgo.1) < 1e-6 {
                        continue;
                    }
                    assert!(
                        !toca_caixa(c, *r),
                        "{quem}: a letra {valor:?} {c:?} toca o rasgo {r:?}"
                    );
                }
            }
        }
    }
}

/// Correção 1 (7a3): o centro do C2 da principal sai no maior entre o meio da peça e o fim do título
/// ("FACE PRINCIPAL") mais 4 mm de papel. Na peça de 177,8 o título passa da metade: o C2 vai depois dele.
/// Com o C2 sempre no meio, este teste cai.
#[test]
fn c2_da_principal_sai_depois_do_titulo_na_peca_estreita() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    let (comprimento, largura, usinagens) = peca_real("estreita");
    medidas_da_peca(&mut p, base, comprimento, largura);
    usinar(&mut p, base, usinagens);
    let v = ficha(&p, m, base, E5);
    let ts = caixas_dos_textos(&v);
    let titulo = ts
        .iter()
        .find(|(t, _)| t == "FACE PRINCIPAL")
        .expect("título da principal")
        .1;
    let c2 = ts.iter().find(|(t, _)| t == "C2").expect("C2").1;
    let centro = (c2[0] + c2[2]) / 2.0;
    let depois_do_titulo = titulo[2] + 4.0 * E5;
    assert!(
        depois_do_titulo > comprimento / 2.0,
        "a peça tem de ser estreita para o teste valer"
    );
    assert!(
        (centro - depois_do_titulo).abs() < 1e-6,
        "o C2 devia ficar em {depois_do_titulo} e está em {centro}"
    );
}

/// Caixa (x0, y0, x1, y1) dos pontos de uma lista.
fn caixa_de_pontos(pts: &[(f64, f64)]) -> [f64; 4] {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for &(x, y) in pts {
        c[0] = c[0].min(x);
        c[1] = c[1].min(y);
        c[2] = c[2].max(x);
        c[3] = c[3].max(y);
    }
    c
}

/// Se o contorno fechado tem só arestas paralelas a um eixo (é um retângulo alinhado).
fn eixo_alinhado(pts: &[(f64, f64)]) -> bool {
    (0..pts.len()).all(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        (a.0 - b.0).abs() < 1e-9 || (a.1 - b.1).abs() < 1e-9
    })
}

/// Se duas caixas se tocam (encostar não conta).
fn toca_caixa(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Correção 4 (7a2): rasgo de 2 mm (menos de 2,6 mm de papel a 1:5) não cabe a letra em cima dele: a letra
/// sai na perpendicular, a 1 mm (meia largura) + 9 mm (1,8 mm de papel x 5) do eixo, do lado do centro da
/// face. Aqui o rasgo está em y = 545 (perto da borda de cima, centro em y = 280), então a letra vai para
/// baixo: em y = 535, no meio do comprimento.
#[test]
fn rasgo_estreito_tem_a_letra_fora_do_eixo_do_lado_do_centro() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    medidas_da_peca(&mut p, base, 720.0, 560.0);
    usinar(
        &mut p,
        base,
        vec![rasgo(Face::Principal, 0.0, 545.0, 720.0, 545.0, 2.0)],
    );
    let v = ficha(&p, m, base, E5);
    let letras: Vec<Txt> = textos(&v)
        .into_iter()
        .filter(|t| e_letra(&t.valor))
        .collect();
    assert!(
        letras
            .iter()
            .any(|t| (t.x - 360.0).abs() < 1e-6 && (t.y - 535.0).abs() < 1e-6),
        "a letra do rasgo estreito devia estar em (360; 535): {letras:?}"
    );
    assert!(
        !letras
            .iter()
            .any(|t| (t.x - 360.0).abs() < 1e-6 && (t.y - 545.0).abs() < 1e-6),
        "a letra não pode ficar em cima do rasgo estreito"
    );
    nenhum_texto_toca_outro(&v, "rasgo estreito");
}

/// Correção 4 (7a2), o outro lado: rasgo de 14 mm (2,8 mm de papel a 1:5, mais que 2,6) leva a letra no
/// centro dele. (Rasgo de 6 mm tem 1,2 mm de papel: é estreito, e a letra sai do eixo.)
#[test]
fn rasgo_largo_tem_a_letra_no_centro() {
    let mut p = Projeto::novo("t");
    let (m, base) = movel_com_base(&mut p);
    medidas_da_peca(&mut p, base, 720.0, 560.0);
    usinar(
        &mut p,
        base,
        vec![rasgo(Face::Principal, 0.0, 545.0, 720.0, 545.0, 14.0)],
    );
    let v = ficha(&p, m, base, E5);
    let letras: Vec<Txt> = textos(&v)
        .into_iter()
        .filter(|t| e_letra(&t.valor))
        .collect();
    assert!(
        letras
            .iter()
            .any(|t| (t.x - 360.0).abs() < 1e-6 && (t.y - 545.0).abs() < 1e-6),
        "a letra do rasgo largo devia estar no centro dele: {letras:?}"
    );
}
