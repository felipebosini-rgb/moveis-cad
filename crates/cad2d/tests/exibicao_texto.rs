//! Texto na exibição (etapa 2, parte B): MTEXT (códigos, quebra, anexos), texto empilhado
//! contra o MTEXT explodido pelo AutoCAD 2020 (`cad13`, `cad18`), símbolos `%%` e texto
//! alinhado ou ajustado. Portado de `TTesteExibicao` do original em Pascal (base 4bdf0eb).

mod comum;

use cad2d::cotas::{largura_do_texto, recuo_do_texto};
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Texto, TextoMultilinha, Vetor3D};
use cad2d::exibicao::{Exibicao, TipoPrimitiva, trocar_porcentos};
use comum::vista::*;
use comum::*;

fn novo_mtexto(valor: &str, anexo: i32, rotacao: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::TextoMultilinha(TextoMultilinha {
        valor: valor.into(),
        altura: 10.0,
        anexo,
        rotacao,
        posicao: Vetor3D::novo(0.0, 0.0, 0.0),
        ..TextoMultilinha::default()
    }))
}

fn avanco(texto: &str, altura: f64) -> f64 {
    cad2d::cotas::avanco_do_texto(texto, altura)
}

// Pascal: TTesteExibicao.TextoMultilinhaMontado
#[test]
fn texto_multilinha_montado() {
    let d = Documento2D::novo();
    // %%d e %%p
    let e = novo_mtexto("%%d45 %%p0.1", 1, 0.0);
    let x = montar_uma(&d, &e);
    let t = primeiro_texto(&x);
    assert_eq!(t.texto, "°45 ±0.1");
    // Anexo 1: a caixa desce da posição; a linha de base fica uma altura abaixo.
    assert!(perto_de(t.base, 0.0, -10.0), "anexo 1: {:?}", t.base);

    // \P quebra a linha: 5/3 da altura entre as linhas.
    let e = novo_mtexto("AB\\PCD", 1, 0.0);
    let x = montar_uma(&d, &e);
    let ts = textos(&x);
    assert_eq!(ts.len(), 2, "duas linhas");
    assert_eq!(ts[0].texto, "AB");
    assert_eq!(ts[1].texto, "CD");
    assert!(
        perto_de(ts[1].base, 0.0, -10.0 - 50.0 / 3.0),
        "segunda linha: {:?}",
        ts[1].base
    );

    // Anexo 9: canto de baixo à direita na posição.
    let e = novo_mtexto("ABC", 9, 0.0);
    let x = montar_uma(&d, &e);
    let w = largura_do_texto("ABC", 10.0);
    let t = primeiro_texto(&x);
    perto(w, t.largura, 1e-9);
    assert!(perto_de(t.base, -w, 0.0), "anexo 9: {:?}", t.base);

    // Anexo 5: meio da caixa na posição.
    let e = novo_mtexto("ABC", 5, 0.0);
    let x = montar_uma(&d, &e);
    assert!(perto_de(primeiro_texto(&x).centro(), 0.0, 0.0), "anexo 5");

    // Giro 90, anexo 1: a base (0,-10) gira para (10,0). A tinta do A começa no recuo dele
    // (negativo), que girado vira o y.
    let e = novo_mtexto("A", 1, 90.0);
    let x = montar_uma(&d, &e);
    let t = primeiro_texto(&x);
    perto(90.0, t.rotacao, 1e-9);
    assert!(
        perto_de(t.base, 10.0, recuo_do_texto("A", 10.0)),
        "base girada: {:?}",
        t.base
    );
}

// Pascal: TTesteExibicao.TextoEmpilhado
// `\S+0.1^-0.2;`: dois trechos, um acima e outro abaixo do meio da linha. [CONFERIR]
#[test]
fn texto_empilhado() {
    let d = Documento2D::novo();
    let mut e = novo_mtexto("10\\S+0.1^-0.2;", 7, 0.0);
    let x = montar_uma(&d, &e);
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 3, "três trechos");
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 0, "sem traço no ^");
    let mut menores = 0;
    let (mut y_cima, mut y_baixo) = (f64::NAN, f64::NAN);
    for t in textos(&x) {
        if t.texto == "10" {
            perto(10.0, t.altura, 1e-9); // altura normal
            continue;
        }
        menores += 1;
        // AutoCAD 2020 (cad13): \S sem \H fica com a altura cheia.
        perto(10.0, t.altura, 1e-9);
        // Etapa 13 (cad18): a tinta das partes do ^ começa na pena depois do 10.
        perto(
            avanco("10", 10.0) - recuo_do_texto("10", 10.0),
            t.base.x,
            1e-6,
        );
        if t.texto == "+0.1" {
            y_cima = t.base.y;
        }
        if t.texto == "-0.2" {
            y_baixo = t.base.y;
        }
    }
    assert_eq!(menores, 2);
    // cad13: base de cima menos base de baixo = 23,4152 - 10,0409 = 13,3743 com altura 10.
    perto(0.0, y_baixo, 1e-9); // -0.2 na base da linha, que é a do 10
    perto(13.3743, y_cima - y_baixo, 1e-3); // +0.1 acima

    // Fração com /: traço no meio.
    if let Forma2D::TextoMultilinha(m) = &mut e.forma {
        m.valor = "\\S1/2;".into();
    }
    let x = montar_uma(&d, &e);
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 2);
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 1, "traço da fração");
}

// Pascal: TTesteExibicao.CodigosDoMText
// Códigos que somem (\f, \H, chaves), espaço fixo (\~), barras escapadas e \U+.
#[test]
fn codigos_do_mtext() {
    let d = Documento2D::novo();
    let mut e = novo_mtexto("{\\fArial|b0|i0;\\H1.2x;AB}\\~C\\\\D\\{\\U+00D8", 1, 0.0);
    let montar_valor = |e: &mut Entidade2D, v: &str| -> Exibicao {
        if let Forma2D::TextoMultilinha(m) = &mut e.forma {
            m.valor = v.into();
        }
        montar_uma(&d, e)
    };
    let x = montar_uma(&d, &e);
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 1);
    assert_eq!(textos(&x)[0].texto, "AB C\\D{Ø");
    let x = montar_valor(&mut e, "%%%%%c");
    assert_eq!(textos(&x)[0].texto, "%Ø", "%%%");
    // Revisão das etapas 13 e 14: \U+0000 não vira NUL no texto, \U+D800 a \U+DFFF (substituto)
    // não vira caractere e \U inválido fica literal; a largura conta o mesmo que o visor desenha.
    for valor in [
        "\\U+0000",
        "\\U+D800",
        "\\U+DBFF",
        "\\U+dfff",
        "\\U",
        "\\Ux",
        "\\U+12",
        "\\U+12G4",
        "\\U+0000AB",
    ] {
        let x = montar_valor(&mut e, valor);
        let t = textos(&x)[0].texto.clone();
        assert_eq!(t, valor, "literal: {valor}");
        assert!(!t.contains('\0'), "sem NUL: {valor}");
        perto(
            largura_do_texto(&valor.replace('\\', "\\\\"), 10.0),
            largura_do_texto(valor, 10.0),
            1e-9,
        );
    }
    let x = montar_valor(&mut e, "\\U+00D8\\U+0041");
    assert_eq!(textos(&x)[0].texto, "ØA", "códigos válidos");
}

// Pascal: TTesteExibicao.TextoAlinhadoAjustaAAltura
// TEXT alinhado (72 = 3): ocupa de 0 a 100 e a altura cresce na mesma proporção da largura.
// Ajustado (72 = 5): a altura fica.
#[test]
fn texto_alinhado_ajusta_a_altura() {
    let mut t = Texto {
        valor: "12".into(),
        altura: 2.0,
        alinhamento_h: 3,
        posicao: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto_alinhamento: Vetor3D::novo(100.0, 0.0, 0.0),
        ..Texto::default()
    };
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Texto(t.clone())));
    let w = largura_do_texto("12", 2.0) * t.fator_largura;
    let x = montar(&d);
    let p = primeiro_texto(&x);
    perto(100.0, p.largura, 1e-9);
    perto(2.0 * 100.0 / w, p.altura, 1e-9); // altura proporcional
    t.alinhamento_h = 5;
    d.modelo[0] = Entidade2D::nova(Forma2D::Texto(t));
    let x = montar(&d);
    perto(2.0, primeiro_texto(&x).altura, 1e-9); // ajustado: altura igual
}

// Pascal: TTesteExibicao.AtributoPorBloco
// Atributo "por bloco" sai na cor da inserção.
#[test]
fn atributo_por_bloco() {
    use cad2d::documento::{Atributo, Insercao, Propriedades};
    let mut d = Documento2D::novo();
    let a = Atributo {
        comuns: Propriedades {
            cor: 0, // por bloco
            ..Propriedades::default()
        },
        texto: Texto {
            valor: "X1".into(),
            altura: 2.0,
            ..Texto::default()
        },
        ..Atributo::default()
    };
    let mut e = Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "NAO-EXISTE".into(),
        atributos: vec![a],
        ..Insercao::default()
    }));
    e.comuns.cor = 4;
    d.modelo.push(e);
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 1);
    assert_eq!(x.primitivas[0].cor.aci, 4, "cor da inserção");
}

// Pascal: TTesteExibicao.EmpilhadoDoAutoCadCad13
// cad13 (AutoCAD 2020): MTEXT com \S (/, ^, #), duas linhas e anexo 5, contra o MTEXT explodido
// pelo próprio AutoCAD. Confere a altura de cada parte e a posição vertical (base) a 0,001 e os
// traços (altura e comprimento do traço da fração; vetor da diagonal). O "345" fica fora da
// conta fina: o topo do 5 é mais alto que o dos outros algarismos (0,18 com altura 10).
#[test]
fn empilhado_do_autocad_cad13() {
    const TOL_Y: f64 = 0.001;
    let d = doc("autocad-2020-cad13-r2018.dxf");
    let exp = doc("autocad-2020-cad13-explodido-r2018.dxf");
    let x = montar(&d);
    let (mut n_textos, mut n_tracos) = (0, 0);
    for e in &exp.modelo {
        match &e.forma {
            Forma2D::Texto(t) if t.posicao.y > -50.0 => {
                if t.valor == "°±Ø" {
                    assert!(
                        textos(&x).iter().any(|p| p.texto == "°±Ø"),
                        "%%d%%p%%c vira °±Ø"
                    );
                    continue;
                }
                let achou = textos(&x).iter().any(|p| {
                    if p.texto != t.valor {
                        return false;
                    }
                    // Etapa 13: x da tinta = origem + recuo, a 0,001.
                    if (p.base.x - (t.posicao.x + recuo_do_texto(&p.texto, t.altura))).abs() > 0.001
                    {
                        return false;
                    }
                    assert!(
                        (p.altura - t.altura).abs() < 1e-9,
                        "altura de {}: {} contra {}",
                        p.texto,
                        p.altura,
                        t.altura
                    );
                    if p.texto == "345" {
                        (p.base.y - t.posicao.y).abs() < 0.2
                    } else {
                        (p.base.y - t.posicao.y).abs() <= TOL_Y
                    }
                });
                assert!(
                    achou,
                    "texto {} em y {:.4} (x {:.2})",
                    t.valor, t.posicao.y, t.posicao.x
                );
                n_textos += 1;
            }
            Forma2D::Linha(l) => {
                let (ya, yb) = (l.inicio.y, l.fim.y);
                let comp = (l.fim.x - l.inicio.x).hypot(yb - ya);
                let achou = segmentos(&x).iter().any(|(a, b)| {
                    (a.x - l.inicio.x).abs() <= 0.001
                        && (a.y.min(b.y) - ya.min(yb)).abs() <= TOL_Y
                        && (a.y.max(b.y) - ya.max(yb)).abs() <= TOL_Y
                        && ((b.x - a.x).hypot(b.y - a.y) - comp).abs() <= TOL_Y
                });
                assert!(
                    achou,
                    "traço ({:.4},{:.4})-({:.4},{:.4})",
                    l.inicio.x, ya, l.fim.x, yb
                );
                n_tracos += 1;
            }
            _ => {}
        }
    }
    assert_eq!(n_textos, 20, "textos conferidos");
    assert_eq!(n_tracos, 5, "traços conferidos");
}

/// Casos do cad18 em que o y da tela ainda não bate com o do AutoCAD (o AutoCAD usa a altura real
/// dos glifos; [CONFERIR], pendência registrada em `docs/cad2d-rastreio.md`). Cada linha trava o
/// desvio atual (y da tela menos y do TEXT ou do traço explodido) para o caso não piorar sem
/// ninguém ver; folga de 0,002. X e Y são a origem do TEXT ou o início do traço (traço: X é o
/// menor x).
const DESVIOS_DO_CAD18: [(f64, f64, f64); 39] = [
    (-0.532, -15.503, -7.9126),
    (0.000, -5.452, -6.2551),
    (0.535, -3.786, -6.2551),
    (99.127, -17.890, -5.5252),
    (99.434, -10.771, 0.7299),
    (199.468, -8.383, -1.6575),
    (202.534, -16.575, -1.6575),
    (209.370, -19.154, -0.9276),
    (299.621, -23.715, 0.3002),
    (299.823, -10.171, 0.1296),
    (300.000, -11.837, 0.1296),
    (360.225, -223.756, 0.3411),
    (374.986, -210.211, 0.1706),
    (375.321, -223.756, 0.3411),
    (399.468, -15.503, -7.9126),
    (400.000, -5.452, -6.2551),
    (400.535, -3.786, -6.2551),
    (499.222, -112.019, 1.9782),
    (499.420, -24.316, 0.9005),
    (499.557, -127.372, 3.9564),
    (506.623, -10.771, 0.7299),
    (507.190, -12.437, 0.7299),
    (508.240, -24.316, 0.9005),
    (517.640, -24.316, 0.9005),
    (524.905, -127.372, 3.9564),
    (598.479, -123.756, 0.3411),
    (613.240, -110.211, 0.1706),
    (613.574, -123.756, 0.3411),
    (638.922, -123.756, 0.3411),
    (699.591, -123.552, 0.1365),
    (699.949, -110.177, 0.1365),
    (700.000, -111.844, 0.1365),
    (706.889, -110.218, 0.1774),
    (707.115, -123.552, 0.1365),
    (707.292, -111.885, 0.1774),
    (1099.413, -123.593, 0.1774),
    (1100.000, -111.708, 0.0000),
    (1102.920, -110.041, 0.0000),
    (1122.831, -123.593, 0.1774),
];

fn desvio_do_cad18(ax: f64, ay: f64) -> Option<f64> {
    DESVIOS_DO_CAD18
        .iter()
        .find(|(x, y, _)| (x - ax).abs() <= 0.002 && (y - ay).abs() <= 0.002)
        .map(|(_, _, d)| *d)
}

fn pula_y(ax: f64, ay: f64) -> bool {
    ay > -50.0
        || (ay < -50.0
            && ay > -150.0
            && ((ax > 490.0 && ax < 690.0) || (ax > 690.0 && ax < 790.0) || ax > 1090.0))
        || (ay < -150.0 && ax > 350.0 && ax < 450.0)
}

// Pascal: TTesteExibicao.EmpilhadoDoAutoCadCad18
// Etapa 13: posição horizontal do MTEXT com empilhado contra o MTEXT explodido do AutoCAD 2020
// (cad18). O TEXT explodido tem a origem do glifo; a tela guarda o começo da tinta (origem +
// recuo). Confere x a 0,001 em todos os textos e traços, salvo "\S1^ 2;X" (espaço extra na
// tolerância, [CONFERIR]). O y só é conferido onde o modelo vertical já valia (algarismos com '/'
// e '#'); com o '^', com duas pilhas, com símbolos e com "345" o AutoCAD usa a altura real dos
// glifos (pendência): esses casos têm o desvio atual travado em `DESVIOS_DO_CAD18`.
#[test]
fn empilhado_do_autocad_cad18() {
    const TOL: f64 = 0.001;
    let d = doc("autocad-2020-cad18-r2018.dxf");
    let exp = doc("autocad-2020-cad18-explodido-r2018.dxf");
    let x = montar(&d);
    let (mut n_textos, mut n_tracos) = (0, 0);
    for e in &exp.modelo {
        if e.comuns.camada != "T" {
            continue;
        }
        match &e.forma {
            Forma2D::Texto(t) => {
                let (ox, oy) = (t.posicao.x, t.posicao.y);
                // "\S1^ 2;X" em (1000, -100): fora.
                if ox > 990.0 && ox < 1090.0 && oy < -50.0 && oy > -150.0 {
                    continue;
                }
                let valor = trocar_porcentos(&t.valor);
                let confere_y = !pula_y(ox, oy);
                let achou = textos(&x).iter().any(|p| {
                    if p.texto != valor {
                        return false;
                    }
                    if (p.base.x - (ox + recuo_do_texto(&valor, 10.0))).abs() > TOL {
                        return false;
                    }
                    if confere_y {
                        (p.base.y - oy).abs() <= TOL
                    } else {
                        desvio_do_cad18(ox, oy)
                            .is_some_and(|dv| (p.base.y - oy - dv).abs() <= 0.002)
                    }
                });
                assert!(achou, "texto {valor} com origem ({ox:.4}, {oy:.4})");
                n_textos += 1;
            }
            Forma2D::Linha(l) => {
                let xa = l.inicio.x.min(l.fim.x);
                let xb = l.inicio.x.max(l.fim.x);
                let confere_y = !pula_y(xa, l.inicio.y);
                let achou = segmentos(&x).iter().any(|(a, b)| {
                    if (a.x.min(b.x) - xa).abs() > TOL || (a.x.max(b.x) - xb).abs() > TOL {
                        return false;
                    }
                    if confere_y {
                        (a.y.min(b.y) - l.inicio.y.min(l.fim.y)).abs() <= TOL
                            && (a.y.max(b.y) - l.inicio.y.max(l.fim.y)).abs() <= TOL
                    } else {
                        desvio_do_cad18(xa, l.inicio.y).is_some_and(|dv| {
                            (a.y - l.inicio.y - dv).abs() <= 0.002
                                && (b.y - l.fim.y - dv).abs() <= 0.002
                        })
                    }
                });
                assert!(achou, "traço de x {xa:.4} a {xb:.4} (y {:.4})", l.inicio.y);
                n_tracos += 1;
            }
            _ => {}
        }
    }
    assert_eq!(n_textos, 69, "textos conferidos");
    assert_eq!(n_tracos, 19, "traços conferidos");
}

// Pascal: TTesteExibicao.SimbolosNoEmpilhadoCad18
// Etapa 13, item 2: %%d, %%p e %%c dentro de \S. O AutoCAD 2020 desenha os símbolos (cad18) com
// a largura deles: "\S%%d/%%p;" tem traço de 6,603 (a tinta do ±). Ao explodir ele grava U+F8FE,
// U+F8FD e U+F8FC (área de uso privado); a tela mostra os comuns. Maiúsculas valem igual.
#[test]
fn simbolos_no_empilhado_cad18() {
    assert_eq!(trocar_porcentos("\u{F8FE}"), "°", "U+F8FE vira °");
    assert_eq!(trocar_porcentos("\u{F8FD}"), "±", "U+F8FD vira ±");
    assert_eq!(trocar_porcentos("\u{F8FC}"), "Ø", "U+F8FC vira Ø");
    assert_eq!(
        trocar_porcentos("\u{F8FB}"),
        "\u{F8FB}",
        "outro da área privada fica"
    );
    perto(3.78582, largura_do_texto("%%d", 10.0), 1e-4); // largura do ° da tabela
    perto(6.60300, largura_do_texto("%%p", 10.0), 1e-4); // largura do ± da tabela
    perto(9.78172, largura_do_texto("%%c", 10.0), 1e-4); // largura do Ø da tabela
    perto(20.45703 - 0.57981, largura_do_texto("0%%d0", 10.0), 1e-3);
    perto(22.53752 - 0.57981, largura_do_texto("0%%p0", 10.0), 1e-3);
    perto(25.73670 - 0.57981, largura_do_texto("0%%c0", 10.0), 1e-3);
    let d = Documento2D::novo();
    let e = novo_mtexto("\\S%%D/%%P;", 1, 0.0);
    let x = montar_uma(&d, &e);
    let graus = textos(&x).iter().filter(|t| t.texto == "°").count();
    let mais = textos(&x).iter().filter(|t| t.texto == "±").count();
    let comp = segmentos(&x).last().map_or(0.0, |(a, b)| (b.x - a.x).abs());
    assert_eq!(graus, 1, "°");
    assert_eq!(mais, 1, "±");
    perto(6.60300, comp, 1e-3); // traço da largura do ±
}
