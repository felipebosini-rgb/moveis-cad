//! Hachura (HATCH) e texto de várias linhas (MTEXT): leitura dos arquivos do AutoCAD, ida e
//! volta, criação no programa e limites. Portados de `TTesteDxf` do original em Pascal.

mod comum;

use cad2d::documento::{
    BordaHachura, Documento2D, Entidade2D, Forma2D, Hachura, Polilinha, Ponto2D, TextoMultilinha,
    TextoMultilinhaExt, limites,
};
use cad2d::ler_dxf;
use comum::*;

const TEXTO_LONGO: &str = "Linha longa para passar de duzentos e cinquenta caracteres no mesmo grupo \
do DXF, e assim obrigar a divisão em grupos 3 seguidos de um grupo 1 no fim: \
tubulação de água gelada, retorno paralelo, bomba centrífuga, trocador de placas, \
tanque pulmão, válvula de três vias, termômetro e manômetro na saída.";

/// Confere o arquivo `gerar-autocad-cad2.scr` (8 hachuras e 3 MTEXT).
fn conferir_cad2(d: &Documento2D) {
    assert_eq!(contar(&d.modelo, "HATCH"), 8, "hachuras");
    assert_eq!(contar(&d.modelo, "MTEXT"), 3, "mtext");

    let h = hachura(achar(&d.modelo, "HATCH", 0));
    assert_eq!(h.nome_padrao, "SOLID");
    assert!(h.solida, "sólida");
    assert_eq!(h.contornos.len(), 1, "1 contorno");
    assert_eq!(h.contornos[0].bordas.len(), 4, "4 bordas");
    let BordaHachura::Linha { inicio, fim } = &h.contornos[0].bordas[1] else {
        panic!("a borda 1 devia ser linha");
    };
    perto(1000.0, inicio.x, TOL);
    perto(1000.0, fim.y, TOL);
    assert!(h.linhas.is_empty(), "sem linhas de padrão");

    let h = hachura(achar(&d.modelo, "HATCH", 1));
    assert_eq!(h.nome_padrao, "ANSI31");
    assert!(!h.solida);
    assert_eq!(h.tipo_padrao, 1, "predefinido");
    perto(10.0, h.escala, TOL);
    assert_eq!(h.linhas.len(), 1, "1 linha");
    perto(45.0, h.linhas[0].angulo, TOL);
    perto(22.45064030267288, h.linhas[0].deslocamento.y, 1e-9);

    let h = hachura(achar(&d.modelo, "HATCH", 2));
    assert_eq!(h.nome_padrao, "_USER");
    assert_eq!(h.tipo_padrao, 0, "do usuário");
    assert!(h.dupla, "dupla");
    perto(50.0, h.escala, TOL);
    assert_eq!(h.linhas.len(), 2);
    perto(135.0, h.linhas[1].angulo, TOL);

    let h = hachura(achar(&d.modelo, "HATCH", 3));
    assert_eq!(h.nome_padrao, "ANSI37");
    perto(15.0, h.angulo, TOL);
    let BordaHachura::Arco {
        raio,
        angulo_fim,
        anti_horario,
        ..
    } = &h.contornos[0].bordas[0]
    else {
        panic!("a borda 0 devia ser arco");
    };
    perto(400.0, *raio, TOL);
    perto(360.0, *angulo_fim, TOL);
    assert!(*anti_horario);

    let h = hachura(achar(&d.modelo, "HATCH", 5));
    assert_eq!(
        h.contornos[0].bordas.len(),
        4,
        "polilinha com arco: 4 bordas"
    );
    let BordaHachura::Arco { angulo_fim, .. } = &h.contornos[0].bordas[1] else {
        panic!("arco da polilinha");
    };
    perto(450.0, *angulo_fim, TOL);

    let h = hachura(achar(&d.modelo, "HATCH", 6));
    let BordaHachura::Elipse {
        centro,
        eixo_maior,
        razao,
        ..
    } = &h.contornos[0].bordas[0]
    else {
        panic!("elipse");
    };
    perto(11300.0, centro.x, TOL);
    perto(-300.0, eixo_maior.x, TOL);
    perto(2.0 / 3.0, *razao, 1e-12);

    let h = hachura(achar(&d.modelo, "HATCH", 7));
    let BordaHachura::Spline {
        grau,
        nos,
        controle,
        ..
    } = &h.contornos[0].bordas[0]
    else {
        panic!("spline");
    };
    assert_eq!(*grau, 3, "grau");
    assert_eq!(nos.len(), 11, "nós");
    assert_eq!(controle.len(), 7, "controle");
    perto(14261.47069177196, controle[3].x, 1e-9);
    perto(3301.009788784416, nos[10], 1e-9);
    assert_eq!(h.sementes.len(), 1, "semente");

    let m = mtexto(achar(&d.modelo, "MTEXT", 0));
    assert_eq!(
        m.valor,
        "Memorial descritivo ação nº 2\\PSegunda linha com Ø 50 mm"
    );
    assert_eq!(
        m.texto_simples(),
        "Memorial descritivo ação nº 2\nSegunda linha com Ø 50 mm"
    );
    perto(100.0, m.altura, TOL);
    perto(2000.0, m.largura_caixa, TOL);
    assert_eq!(m.anexo, 1);
    perto(-1000.0, m.posicao.y, TOL);
    perto(0.0, m.rotacao, TOL);

    let m = mtexto(achar(&d.modelo, "MTEXT", 1));
    assert_eq!(m.valor, "Texto girado 30 graus");
    perto(30.0, m.rotacao, 1e-9);

    let m = mtexto(achar(&d.modelo, "MTEXT", 2));
    assert_eq!(m.valor, TEXTO_LONGO, "texto longo inteiro");
}

// Pascal: TTesteDxf.LeHachuraEMTextR2018
// Diferença intencional: a ELLIPSE e a SPLINE do arquivo agora são entidades guardadas, não
// mais um aviso de entidade não lida.
#[test]
fn le_hachura_e_mtext_r2018() {
    let l = ler("autocad-2020-cad2-r2018.dxf");
    assert_eq!(l.documento.versao_lida, "AC1032");
    conferir_cad2(&l.documento);
    assert!(
        contar(&l.documento.modelo, "ELLIPSE") >= 1,
        "elipse guardada"
    );
    assert!(
        !texto_dos_avisos(&l.avisos).contains("ELLIPSE"),
        "elipse não é mais avisada: {:?}",
        l.avisos
    );
}

// Pascal: TTesteDxf.LeHachuraEMTextR2000
#[test]
fn le_hachura_e_mtext_r2000() {
    let d = doc("autocad-2020-cad2-r2000.dxf");
    assert_eq!(d.versao_lida, "AC1015");
    conferir_cad2(&d);
}

// Pascal: TTesteDxf.IdaEVoltaHachuraEMText
#[test]
fn ida_e_volta_hachura_e_mtext() {
    let d = doc("autocad-2020-cad2-r2018.dxf");
    let v = volta(&d).documento;
    assert_eq!(v.versao_lida, "AC1015");
    conferir_cad2(&v);
}

// Pascal: TTesteDxf.TextoSimplesTiraCodigos
#[test]
fn texto_simples_tira_codigos() {
    let m = |v: &str| {
        TextoMultilinha {
            valor: v.to_owned(),
            ..TextoMultilinha::default()
        }
        .texto_simples()
    };
    assert_eq!(
        m("{\\fArial|b1|i0|c0|p34;\\H2.5x;Título}\\PLinha \\Lsublinhada\\l e \\C1;vermelha"),
        "Título\nLinha sublinhada e vermelha"
    );
    assert_eq!(
        m("Ø\\S1^2; pol, 25%%d, \\\\barra, \\{chave\\}, a\\~b"),
        "Ø1/2 pol, 25°, \\barra, {chave}, a b"
    );
    assert_eq!(m("fim com barra \\"), "fim com barra \\");
}

// Pascal: TTesteDxf.MTextLongoNaoParteCodigo
#[test]
fn mtext_longo_nao_parte_codigo() {
    let mut d = Documento2D::novo();
    // 120 setas (fora do 1252) = 840 bytes em \U+2192, mais uma quebra de linha.
    let setas = "→".repeat(120);
    d.modelo.push(Entidade2D::nova(Forma2D::TextoMultilinha(
        TextoMultilinha {
            altura: 10.0,
            valor: format!("início\n{setas}"),
            ..TextoMultilinha::default()
        },
    )));
    let bytes = gravar(&d);
    let linhas = linhas_de(&bytes);
    let mut grupos = 0;
    for k in 0..linhas.len() - 1 {
        if linhas[k].trim() == "3" && linhas[k + 1].contains("\\U+2192") {
            grupos += 1;
            assert!(linhas[k + 1].len() <= 250, "pedaço até 250");
            assert!(
                linhas[k + 1].ends_with("\\U+2192"),
                "termina em código inteiro"
            );
        }
    }
    assert!(grupos >= 3, "dividido em grupos 3: {grupos}");
    let v = ler_dxf(&bytes).unwrap().documento;
    let m = mtexto(achar(&v.modelo, "MTEXT", 0));
    assert_eq!(m.valor, format!("início\\P{setas}"));
    assert_eq!(m.texto_simples(), format!("início\n{setas}"));
}

// Pascal: TTesteDxf.HachuraDoUsuarioIgualAoAutoCad
#[test]
fn hachura_do_usuario_igual_ao_autocad() {
    let mut h = Hachura::default();
    // O mesmo que -HATCH P U 45 50 Y no AutoCAD 2020 (hachura #3 do cad2).
    h.definir_usuario(45.0, 50.0, true);
    assert_eq!(h.nome_padrao, "_USER");
    assert_eq!(h.linhas.len(), 2);
    perto(45.0, h.linhas[0].angulo, TOL);
    perto(-35.35533905932738, h.linhas[0].deslocamento.x, 1e-9);
    perto(35.35533905932738, h.linhas[0].deslocamento.y, 1e-9);
    perto(135.0, h.linhas[1].angulo, TOL);
    perto(-35.35533905932738, h.linhas[1].deslocamento.x, 1e-9);
    perto(-35.35533905932737, h.linhas[1].deslocamento.y, 1e-9);
    h.definir_solida();
    assert!(h.solida);
    assert!(h.linhas.is_empty());
}

fn polilinha_com_arco() -> Polilinha {
    let mut p = Polilinha::default();
    p.acrescentar(0.0, 0.0, 0.0);
    p.acrescentar(100.0, 0.0, 1.0); // meio círculo até (100, 100)
    p.acrescentar(100.0, 100.0, 0.0);
    p.acrescentar(0.0, 100.0, 0.0);
    p
}

// Pascal: TTesteDxf.HachuraCriadaNoProgramaVolta
#[test]
fn hachura_criada_no_programa_volta() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.definir_usuario(30.0, 5.0, false);
    h.acrescentar_polilinha(&polilinha_com_arco(), true);
    h.acrescentar_circulo(Ponto2D::novo(50.0, 50.0), 20.0, false);
    d.modelo.push(em_camada(Forma2D::Hachura(h), "HACH"));
    // Predefinida sem linhas: grava, mas avisa.
    let mut h = Hachura {
        nome_padrao: "ANSI31".into(),
        solida: false,
        ..Hachura::default()
    };
    h.acrescentar_circulo(Ponto2D::novo(500.0, 0.0), 10.0, true);
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));

    let g = cad2d::gravar_dxf(&d).unwrap();
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert!(
        texto_dos_avisos(&g.avisos).contains("ANSI31 sem as linhas"),
        "aviso de padrão sem linhas: {:?}",
        g.avisos
    );
    assert_eq!(contar(&v.modelo, "HATCH"), 2);
    let e = achar(&v.modelo, "HATCH", 0);
    let h = hachura(e);
    assert_eq!(e.comuns.camada, "HACH");
    assert_eq!(h.contornos.len(), 2);
    assert!(h.contornos[0].e_polilinha(), "polilinha");
    assert_eq!(h.contornos[0].vertices.len(), 4);
    perto(1.0, h.contornos[0].vertices[1].bojo, TOL);
    perto(0.0, h.contornos[0].vertices[2].bojo, TOL);
    assert!(h.contornos[0].fechado);
    assert!(!h.contornos[1].e_polilinha(), "ilha");
    assert_eq!(h.contornos[1].flags & 1, 0, "ilha não externa");
    let BordaHachura::Arco { raio, .. } = &h.contornos[1].bordas[0] else {
        panic!("arco");
    };
    perto(20.0, *raio, TOL);
    assert_eq!(h.linhas.len(), 1);
    perto(30.0, h.linhas[0].angulo, TOL);
    perto(
        -5.0 * (std::f64::consts::PI / 6.0).sin(),
        h.linhas[0].deslocamento.x,
        1e-12,
    );
}

// Pascal: TTesteDxf.LimitesDeHachuraEMText
#[test]
fn limites_de_hachura_e_mtext() {
    let mut d = Documento2D::novo();
    let mut h = Hachura::default();
    h.acrescentar_polilinha(&polilinha_com_arco(), true);
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
    let c = limites(&d).expect("limites");
    perto(150.0, c.max.x, 1e-9); // arco do bojo para a direita
    perto(0.0, c.min.y, 1e-9);
    d.modelo.push(Entidade2D::nova(Forma2D::TextoMultilinha(
        TextoMultilinha {
            posicao: v3(0.0, 0.0),
            altura: 10.0,
            largura_caixa: 400.0,
            anexo: 1, // em cima à esquerda: a caixa fica para baixo
            valor: "uma\\Pduas".into(),
            ..TextoMultilinha::default()
        },
    )));
    let c = limites(&d).expect("limites");
    perto(400.0, c.max.x, 1e-9);
    assert!(c.min.y < -20.0, "desce abaixo de zero: {}", c.min.y);
}

/// DXF mínimo com uma hachura cuja borda é uma spline racional de 4 pontos de controle. Com
/// `com_pesos`, cada ponto leva o seu peso (código 42); sem, o arquivo omite os pesos.
fn dxf_de_hachura_racional(com_pesos: bool) -> Vec<u8> {
    let mut pares: Vec<(&str, String)> = vec![
        ("0", "SECTION".into()),
        ("2", "ENTITIES".into()),
        ("0", "HATCH".into()),
        ("8", "0".into()),
        ("100", "AcDbHatch".into()),
        ("2", "SOLID".into()),
        ("70", "1".into()),
        ("71", "0".into()),
        ("91", "1".into()),
        ("92", "1".into()),
        ("93", "1".into()),
        ("72", "4".into()),
        ("94", "3".into()),
        ("73", "1".into()),
        ("74", "0".into()),
        ("95", "8".into()),
        ("96", "4".into()),
    ];
    for nó in [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0] {
        pares.push(("40", nó.to_string()));
    }
    for (x, y, peso) in [
        (0.0, 0.0, 2.0),
        (1000.0, 2000.0, 1.0),
        (2000.0, 2000.0, 1.0),
        (3000.0, 0.0, 0.5),
    ] {
        pares.push(("10", x.to_string()));
        pares.push(("20", y.to_string()));
        if com_pesos {
            pares.push(("42", peso.to_string()));
        }
    }
    // Objetos de origem da associação: nenhum.
    pares.push(("97", "0".into()));
    pares.push(("0", "ENDSEC".into()));
    pares.push(("0", "EOF".into()));
    pares
        .iter()
        .map(|(codigo, valor)| format!("{codigo}\n{valor}\n"))
        .collect::<String>()
        .into_bytes()
}

fn pesos_da_borda_da_hachura(bytes: &[u8]) -> Vec<f64> {
    let d = ler_dxf(bytes).expect("ler o DXF").documento;
    let h = hachura(achar(&d.modelo, "HATCH", 0));
    let BordaHachura::Spline { pesos, .. } = &h.contornos[0].bordas[0] else {
        panic!("a borda devia ser spline");
    };
    pesos.clone()
}

/// M14: a spline racional sem o peso no arquivo toma 1.0, o peso neutro. Com 0.0 o ponto seria
/// ignorado na curva. Com os pesos no arquivo, eles são lidos como estão.
#[test]
fn spline_racional_sem_peso_no_arquivo_toma_um() {
    assert_eq!(
        pesos_da_borda_da_hachura(&dxf_de_hachura_racional(true)),
        vec![2.0, 1.0, 1.0, 0.5]
    );
    assert_eq!(
        pesos_da_borda_da_hachura(&dxf_de_hachura_racional(false)),
        vec![1.0, 1.0, 1.0, 1.0]
    );
}
