//! Cotas criadas e redesenhadas pelo programa: `nova_cota_linear`, `texto_da_cota`,
//! `gerar_bloco_cota`, setas, largura do texto e os ganchos reais. Portado de `TTesteDxf` e,
//! no que não precisa de tela, de `TTesteExibicao` do original em Pascal (base 4bdf0eb,
//! dxf16-dimassoc).
//!
//! O que o original conferia na tela (`TExibicao`: primitivas, centro do texto desenhado) é da
//! etapa 2 parte B e está listado em `docs/cad2d-rastreio.md`; aqui vale o bloco `*D`.

mod comum;

use cad2d::cotas::{
    GanchosCotas, atualizar_cotas, gerar_bloco_cota, gravar_dxf_com_cotas, largura_do_texto,
    metade_da_caixa_do_texto, nova_cota_alinhada, nova_cota_linear, texto_da_cota,
};
use cad2d::documento::{
    Cota, CotaExt, Documento2D, Entidade2D, EstiloCota, Forma2D, Ganchos, GanchosPadrao, Id,
    TipoCota, fator_de_escala_linear, limites,
};
use cad2d::setas::garantir_bloco_de_seta;
use comum::cotas::*;
use comum::*;

fn nova(
    d: &mut Documento2D,
    p1: (f64, f64),
    p2: (f64, f64),
    linha: (f64, f64),
    rotacao: f64,
) -> Id<Entidade2D> {
    nova_cota_linear(d, p1, p2, linha, rotacao, "Standard")
        .expect("cota nova")
        .id
}

fn texto_do_estilo(e: &EstiloCota, codigo: i32) -> String {
    e.valor(codigo).unwrap_or("(sem)").to_owned()
}

fn numero_do_ajuste(c: &Cota, codigo: i32) -> f64 {
    c.ajuste(codigo)
        .unwrap_or_else(|| panic!("cota sem ajuste {codigo}"))
        .trim()
        .parse()
        .expect("número")
}

/// A `n`-ésima cota do modelo (de 0).
fn cota_numero(d: &Documento2D, n: usize) -> &Cota {
    cota(achar(&d.modelo, "DIMENSION", n))
}

// Pascal: TTesteDxf.CotaLinearCriadaNoPrograma
#[test]
fn cota_linear_criada_no_programa() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 200.0), (300.0, 500.0), 0.0);
    let c = cota_de(&d, id);
    perto(1000.0, c.medida, 1e-9); // medida horizontal
    perto(1000.0, c.ponto_definicao.x, 1e-9); // ponto de definição no pé de P2
    perto(500.0, c.ponto_definicao.y, 1e-9);
    let b = d.bloco(&c.nome_bloco).expect("bloco criado");
    assert!(b.anonimo, "anônimo");
    assert_eq!(contar(&b.entidades, "LINE"), 3, "chamadas e linha de cota");
    assert_eq!(contar(&b.entidades, "SOLID"), 2, "setas");
    assert_eq!(contar(&b.entidades, "POINT"), 3, "pontos");
    let m = mtexto_da_cota(&d, &c);
    assert_eq!(m.valor, "1000", "texto");
    // Texto acima da linha: gap + 0,5106 x altura, como o AutoCAD.
    perto(500.0 + 0.625 + 0.5105729877 * 2.5, m.posicao.y, 1e-9);
    assert!(!d.camada("Defpoints").expect("Defpoints").imprime);
    let caixa = limites(&d).expect("limites");
    assert!(caixa.max.y > 500.0 + 1.25, "acima da linha de cota");
    // Estilo com uma casa e vírgula.
    let s = d.estilo_cota_mut("Standard").expect("Standard");
    s.definir(271, "1");
    s.definir(278, "44");
    let mut c = c;
    c.medida = 12.34;
    assert_eq!(texto_da_cota(&d, &c), "12,3");
    c.texto = "L=<> mm".into();
    assert_eq!(texto_da_cota(&d, &c), "L=12,3 mm");
    c.texto.clear();
    c.medida = 1000.0;
    guardar_cota(&mut d, id, c);
    let v = volta_com_cotas(&d).documento;
    let cv = cota_numero(&v, 0);
    assert!(v.bloco(&cv.nome_bloco).is_some(), "volta com bloco");
    perto(1000.0, cv.medida, 1e-9);
    perto(
        1.0,
        v.estilo_cota("Standard")
            .expect("Standard")
            .numero(271, 0.0),
        1e-9,
    ); // DIMDEC voltou
}

// Pascal: TTesteDxf.CotaSemBlocoGanhaBloco
// Os ganchos reais geram o bloco da cota alinhada sem bloco e o estilo que não existe vira o
// Standard; o raio sem bloco não tem como ser desenhado e não é gravado (com aviso).
#[test]
fn cota_sem_bloco_ganha_bloco() {
    let mut d = Documento2D::novo();
    let mut c = Cota {
        tipo: TipoCota::Alinhada,
        estilo: "NAO-EXISTE".into(),
        ponto13: v3(0.0, 0.0),
        ponto14: v3(300.0, 400.0),
        ponto_definicao: v3(-80.0, 60.0),
        ..Cota::default()
    };
    c.ajustar(271, "0");
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    let r = Cota {
        tipo: TipoCota::Raio,
        ..Cota::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(r)));
    let g = gravar_dxf_com_cotas(&d).expect("gravar");
    let v = cad2d::ler_dxf(&g.bytes).expect("ler").documento;
    assert_eq!(contar(&v.modelo, "DIMENSION"), 1, "raio sem bloco caiu");
    let cv = cota_numero(&v, 0);
    perto(500.0, cv.medida, 1e-9); // alinhada
    assert_eq!(cv.estilo, "Standard");
    assert!(v.bloco(&cv.nome_bloco).is_some(), "bloco gerado");
    let avisos = texto_dos_avisos(&g.avisos);
    assert!(
        avisos.contains("Estilo de cota NAO-EXISTE"),
        "aviso do estilo: {avisos}"
    );
    assert!(
        avisos.contains("Cota sem o bloco"),
        "aviso do raio: {avisos}"
    );
    // O documento dado não muda: continua com as duas cotas, sem bloco.
    assert_eq!(contar(&d.modelo, "DIMENSION"), 2);
    assert!(cota_numero(&d, 0).nome_bloco.is_empty());
}

// Pascal: TTesteDxf.AjusteValeMaisQueOEstilo
#[test]
fn ajuste_vale_mais_que_o_estilo() {
    let mut d = Documento2D::novo();
    let mut c = Cota {
        ponto13: v3(0.0, 0.0),
        ponto14: v3(12.34, 0.0),
        ponto_definicao: v3(5.0, 10.0),
        ..Cota::default()
    };
    c.ajustar(140, "10");
    c.ajustar(271, "0");
    c.ajustar(271, "1"); // o segundo troca o primeiro
    assert_eq!(c.ajustes.len(), 2, "sem repetir");
    gerar_bloco_cota(&mut d, &mut c).expect("gerou");
    let nome = c.nome_bloco.clone();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    let b = d.bloco(&nome).expect("bloco");
    let m = mtexto(achar(&b.entidades, "MTEXT", 0));
    perto(10.0, m.altura, 1e-9); // altura do ajuste
    assert_eq!(m.valor, "12.3", "casas do ajuste");
    assert_eq!(
        d.estilo_cota("Standard").expect("Standard").variaveis.len(),
        11,
        "estilo sem mudar (78, 271, 278, DIMTIH, DIMTOH, DIMTAD e os 5 valores em mm)"
    );
    let v = volta_com_cotas(&d).documento;
    let cv = cota_numero(&v, 0);
    perto(10.0, numero_do_ajuste(cv, 140), 1e-9); // DIMTXT voltou
    perto(1.0, numero_do_ajuste(cv, 271), 1e-9); // DIMDEC voltou
}

// ---- posição do texto da cota (cad7 a cad10) ----

// Pascal: TTesteDxf.TextoMovidoEmLinhaVertical
// DIMTMOVE 1 com a linha vertical e os pontos à esquerda (cad10 E3 92): o texto sobe ao longo de
// +X 4,117070 + 2,554570, com chamada, pouso de 2 DIMGAP e grupo 11 a 3 DIMGAP da ponta.
#[test]
fn texto_movido_em_linha_vertical() {
    let mut d = Documento2D::novo();
    let id = cota_com_ajustes(&mut d, (0.0, 0.0), (0.0, 3.0), (5.0, 1.5), 90.0, &["279=1"]);
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    let tt = 1.25 + 0.3125 + 2.0 * 1.02182810368249 * 2.5;
    assert!(tem_linha_perto(b, 5.0, 1.5, 5.0 + tt, 1.5), "chamada");
    assert!(
        tem_linha_perto(b, 5.0 + tt, 1.5, 5.0 + tt + 1.25, 1.5),
        "pouso"
    );
    assert!(tem_linha_perto(b, 5.0, 0.0, 5.0, 3.0), "linha de cota");
    perto(5.0 + tt + 1.875, c.ponto_texto.x, 1e-6); // X do grupo 11
    perto(1.5, c.ponto_texto.y, 1e-6); // Y do grupo 11
}

// Pascal: TTesteDxf.TextoMovidoSemChamada
// DIMTMOVE 1 com DIMASZ 4: o texto sobe 4,117070, menos que DIMASZ + DIMGAP; sem chamada, sem
// linha de cota e o texto no grupo 11 (cad10 E1 asz 4, cota 3).
#[test]
fn texto_movido_sem_chamada() {
    let mut d = Documento2D::novo();
    let id = cota_com_ajustes(
        &mut d,
        (0.0, 0.0),
        (2.0, 0.0),
        (1.0, 10.0),
        0.0,
        &["279=1", "41=4"],
    );
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(
        contar(&b.entidades, "LINE"),
        4,
        "duas chamadas e as duas caudas"
    );
    assert!(
        !tem_linha_perto(b, 0.0, 10.0, 2.0, 10.0),
        "sem linha de cota"
    );
    let m = mtexto(achar(&b.entidades, "MTEXT", 0));
    perto(1.0 + 1.875, m.posicao.x, 1e-6); // X do texto
    // A caixa é a do texto ('2': topo 1472, base 0, 1472 / 1466).
    perto(
        10.0 + 1.25 + 0.3125 + 1472.0 / 1466.0 * 2.5,
        m.posicao.y,
        1e-6,
    );
    perto(m.posicao.x, c.ponto_texto.x, 1e-9); // X do grupo 11
}

// Pascal: TTesteDxf.TextoNaLinhaDeChamada
// DIMJUST 3 e 4 (cad10 E4): texto girado na direção da linha de chamada, centro a DIMEXE +
// DIMGAP + largura / 2 da linha de cota; com DIMTAD 1 anda DIMGAP + meia caixa para trás e a
// linha de chamada vai até o fim do texto.
#[test]
fn texto_na_linha_de_chamada() {
    let mut d = Documento2D::novo();
    let id = cota_com_ajustes(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 10.0),
        0.0,
        &["280=3"],
    );
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    let w = largura_do_texto(&texto_da_cota(&d, &c), 2.5);
    let m = mtexto(achar(&b.entidades, "MTEXT", 0));
    perto(0.0, m.posicao.x, 1e-6);
    perto(10.0 + 1.875 + w / 2.0, m.posicao.y, 1e-6);
    perto(90.0, m.rotacao, 1e-9); // ângulo
    assert!(
        tem_linha_perto(b, 2.5, 10.0, 97.5, 10.0),
        "linha de cota inteira com as setas dentro"
    );
    assert!(
        tem_linha_perto(b, 0.0, 0.625, 0.0, 11.25),
        "chamada 1 normal"
    );

    let id = cota_com_ajustes(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 10.0),
        0.0,
        &["280=4", "77=1"],
    );
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    let m = mtexto(achar(&b.entidades, "MTEXT", 0));
    perto(100.0 - 0.625 - 0.5105729877 * 2.5, m.posicao.x, 1e-6); // X com DIMTAD 1
    assert!(
        tem_linha_perto(b, 100.0, 0.625, 100.0, 10.0 + 1.25 + 1.25 + w),
        "chamada 2 até o fim do texto"
    );
    assert!(
        tem_linha_perto(b, 0.0, 0.625, 0.0, 11.25),
        "chamada 1 normal"
    );
}

// Pascal: TTesteDxf.TextoForaDaLinhaComTad2NaoParalelo
// DIMTAD 2 com texto horizontal numa linha vertical (cad8 C2: 5,692360 com 100.00): o texto sai
// da linha para o lado oposto ao dos pontos, a largura / 2 + DIMGAP, e a linha não se quebra.
#[test]
fn texto_fora_da_linha_com_tad2_nao_paralelo() {
    let mut d = Documento2D::novo();
    let id = cota_com_ajustes(
        &mut d,
        (0.0, 0.0),
        (0.0, 100.0),
        (10.0, 50.0),
        90.0,
        &["77=2"],
    );
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    let w = largura_do_texto(&texto_da_cota(&d, &c), 2.5);
    let m = mtexto(achar(&b.entidades, "MTEXT", 0));
    perto(10.0 + w / 2.0 + 0.625, m.posicao.x, 1e-6);
    perto(50.0, m.posicao.y, 1e-6);
    perto(0.0, m.rotacao, 1e-9); // ângulo
    assert!(tem_linha_perto(b, 10.0, 2.5, 10.0, 97.5), "linha inteira");
    assert_eq!(contar(&b.entidades, "LINE"), 3, "duas chamadas e a linha");
}

// Pascal: TTesteDxf.LinhaInteiraComToflESoxd
// DIMTOFL 1 com DIMSOXD 1, DIMTIX 1 e DIMATFIT 0, texto 123.45 (cad10 E6 273 e 274): sem setas
// e a linha de cota inteira quando o texto cobre o vão todo (E6 275, vão 13, quebra a linha
// pelo texto).
#[test]
fn linha_inteira_com_tofl_e_soxd() {
    let mut d = Documento2D::novo();
    let id = cota_com_ajustes(
        &mut d,
        (0.0, 0.0),
        (8.0, 0.0),
        (4.0, 10.0),
        0.0,
        &["172=1", "175=1", "174=1", "289=0"],
    );
    let mut c = cota_de(&d, id);
    c.texto = "123.45".into();
    gerar_bloco_cota(&mut d, &mut c).expect("refez com o texto");
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "SOLID"), 0, "sem setas");
    assert!(tem_linha_perto(b, 0.0, 10.0, 8.0, 10.0), "linha inteira");
    assert_eq!(contar(&b.entidades, "LINE"), 3, "duas chamadas e a linha");
}

// ---- caixa e largura do texto ----

// Pascal: TTesteDxf.CaixaDoTextoPelaFonte
// A caixa e a largura do texto saem da fonte (1466 unidades por altura), com a tinta que o
// AutoCAD mede para o Arial (ver `fonte::ModoDeMedida`).
#[test]
fn caixa_do_texto_pela_fonte() {
    // Caixa de 100.00 (valor fixo de antes).
    perto(0.5105729877, metade_da_caixa_do_texto("100.00"), 1e-9);
    perto(
        1498.0 / 2.0 / 1466.0,
        metade_da_caixa_do_texto("123.45"),
        1e-12,
    );
    // Caixa de 5 (cad10 324 a 334).
    perto(1491.0 / 2.0 / 1466.0, metade_da_caixa_do_texto("5"), 1e-12);
    // Caixa de 4 (sem tinta fora da altura).
    perto(0.5, metade_da_caixa_do_texto("4"), 1e-12);
    perto(0.5105729877, metade_da_caixa_do_texto(""), 1e-12); // texto vazio
    perto(0.5, metade_da_caixa_do_texto("%%d"), 1e-12); // o ° não sobe, cad19
    perto(
        (1520.0 + 59.0) / 2.0 / 1466.0,
        metade_da_caixa_do_texto("%%c8"),
        1e-12,
    ); // o Ø sobe e desce, cad19
    perto(
        5959.0 / 1466.0 * 2.5,
        largura_do_texto("123.45", 2.5),
        1e-12,
    ); // largura de 123.45 (cad10 318 a 321)
}

/// X do MTEXT de uma cota com DIMJUST 1 e o texto digitado: a posição depende da largura do
/// texto.
fn x_do_texto_justificado(d: &mut Documento2D, texto: &str) -> f64 {
    let id = nova(d, (0.0, 0.0), (200.0, 0.0), (100.0, -10.0), 0.0);
    let mut c = cota_de(d, id);
    c.texto = texto.to_owned();
    c.ajustar(280, "1");
    gerar_bloco_cota(d, &mut c).expect("gerou");
    mtexto_da_cota(d, &c).posicao.x
}

// Pascal: TTesteDxf.LarguraDoTextoSemCodigos
// Os códigos de formatação do MTEXT não contam na largura do texto.
#[test]
fn largura_do_texto_sem_codigos() {
    let mut d = Documento2D::novo();
    let x = x_do_texto_justificado(&mut d, "12");
    perto(x, x_do_texto_justificado(&mut d, "{12}"), 1e-9); // chaves
    perto(x, x_do_texto_justificado(&mut d, "\\fArial|b0;12"), 1e-9); // fonte
    perto(x, x_do_texto_justificado(&mut d, "%%u12"), 1e-9); // sublinhado
    // %%p é o ± medido no cad18, igual a \U+00B1; %%% conta um caractere (o %).
    perto(
        x_do_texto_justificado(&mut d, "\\U+00B112"),
        x_do_texto_justificado(&mut d, "%%p12"),
        1e-9,
    );
    assert!(
        (x_do_texto_justificado(&mut d, "%%%12") - x).abs() > 0.01,
        "%%% conta um caractere"
    );
    assert!(
        (x_do_texto_justificado(&mut d, " 12") - x).abs() > 0.01,
        "o espaço conta"
    );
}

// Pascal: TTesteDxf.TextoSuprimidoENaoCortaALinha
// Texto " " (um espaço) é texto suprimido: sem MTEXT e a linha de cota inteira.
#[test]
fn texto_suprimido_e_nao_corta_a_linha() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (200.0, 0.0), (100.0, -10.0), 0.0);
    let mut c = cota_de(&d, id);
    c.texto = " ".into();
    c.ajustar(77, "0");
    gerar_bloco_cota(&mut d, &mut c).expect("gerou");
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "MTEXT"), 0, "sem MTEXT");
    assert_eq!(
        contar(&b.entidades, "LINE"),
        3,
        "duas chamadas e a linha inteira"
    );
}

// Pascal: TTesteDxf.TextoDaCotaDoProgramaFicaAcima
// Estilo Standard do programa: texto acima da linha, na mesma direção dela (DIMTAD 1, DIMTIH 0).
// A distância é a do AutoCAD, gap + 0,5106 x altura.
#[test]
fn texto_da_cota_do_programa_fica_acima() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, -10.0), 0.0);
    let m = mtexto_da_cota(&d, &cota_de(&d, id));
    perto(50.0, m.posicao.x, 1e-6);
    perto(-10.0 + 0.625 + 0.5105729877 * 2.5, m.posicao.y, 1e-6);
    perto(0.0, m.rotacao, 1e-9);
    // Linha vertical: o texto gira 90 graus e fica à esquerda da linha, lido de baixo para cima.
    let id = nova(&mut d, (0.0, 0.0), (0.0, 100.0), (-10.0, 50.0), 90.0);
    let m = mtexto_da_cota(&d, &cota_de(&d, id));
    perto(-10.0 - 0.625 - 0.5105729877 * 2.5, m.posicao.x, 1e-6);
    perto(50.0, m.posicao.y, 1e-6);
    perto(90.0, m.rotacao, 1e-9);
}

// ---- número da cota criada no programa (cad6) ----

// Pascal: TTesteDxf.NumeroDaCotaCriadaNoPrograma
// Casos confirmados no AutoCAD 2020 (cad6). Estilo COTA-6: DIMDEC 4, DIMZIN 0, DIMDSEP '.'.
// O 3,14159 é o número digitado no AutoCAD, não o pi.
#[test]
#[allow(clippy::approx_constant)]
fn numero_da_cota_criada_no_programa() {
    let mut d = Documento2D::novo();
    // O estilo do programa traz DIMZIN 8, DIMDEC 2 e DIMDSEP '.' explícitos.
    let s = d.estilo_cota("Standard").expect("Standard");
    perto(8.0, s.numero(78, -1.0), 1e-9);
    perto(2.0, s.numero(271, -1.0), 1e-9);
    perto(46.0, s.numero(278, -1.0), 1e-9);
    assert_eq!(
        texto_de_cota_nova(&mut d, 1000.0, &[], "", "Standard"),
        "1000"
    );
    assert_eq!(
        texto_de_cota_nova(&mut d, 12.3, &[], "", "Standard"),
        "12.3"
    );
    assert_eq!(
        texto_de_cota_nova(&mut d, 12.3, &[], "L=<> mm", "Standard"),
        "L=12.3 mm"
    );
    assert_eq!(
        texto_de_cota_nova(&mut d, 1000.0, &["3=<>mm", "271=1"], "", "Standard"),
        "1000mm"
    );
    assert_eq!(
        texto_de_cota_nova(&mut d, 1280.62484748657, &["278=44"], "", "Standard"),
        "1280,62"
    );
    // Estilo sem variável nenhuma: padrão do AutoCAD (DIMDEC 4, DIMZIN 0, DIMDSEP '.').
    d.estilos_cota.push(EstiloCota::novo("VAZIO"));
    assert_eq!(texto_de_cota_nova(&mut d, 5.0, &[], "", "VAZIO"), "5.0000");
    assert_eq!(texto_de_cota_nova(&mut d, 0.5, &[], "", "VAZIO"), "0.5000");
    let mut e = EstiloCota::novo("COTA-6");
    e.definir(271, "4");
    e.definir(78, "0");
    e.definir(278, "46");
    d.estilos_cota.push(e);

    let mut t = |esperado: &str, medida: f64, ajustes: &[&str], texto: &str| {
        assert_eq!(
            texto_de_cota_nova(&mut d, medida, ajustes, texto, "COTA-6"),
            esperado,
            "{medida} {texto}"
        );
    };
    // DIMZIN
    t("0.5000", 0.5, &["78=0"], "");
    t("0.5000", 0.5, &["78=1"], "");
    t("0.5000", 0.5, &["78=2"], "");
    t("0.5000", 0.5, &["78=3"], "");
    t(".5000", 0.5, &["78=4"], "");
    t("0.5", 0.5, &["78=8"], "");
    t(".5", 0.5, &["78=12"], "");
    t("12.0000", 12.0, &["78=0"], "");
    t("12", 12.0, &["78=8"], "");
    t("12", 12.0, &["78=12"], "");
    t("12.5000", 12.5, &["78=4"], "");
    t("0.00", 0.004, &["271=2"], "");
    t(".00", 0.004, &["271=2", "78=4"], "");
    t("0", 0.004, &["271=2", "78=8"], "");
    t("0", 0.004, &["271=2", "78=12"], "");
    t("1000", 1000.0, &["271=0", "78=8"], "");
    t("1000", 1000.0, &["271=2", "78=8"], "");
    t(",5000", 0.5, &["78=4", "278=44"], "");
    // DIMRND (depois de DIMLFAC; o meio exato vai para o par)
    t("1.3330", 1.333, &[], "");
    t("1.3330", 1.333, &["45=0"], "");
    t("1.2500", 1.333, &["45=0.25"], "");
    t("1.5000", 1.333, &["45=0.5"], "");
    t("1.0000", 1.333, &["45=1"], "");
    t("4.0000", 1.333, &["144=3", "45=0.25"], "");
    t("1.25", 1.333, &["45=0.25", "78=8"], "");
    t("1.3", 1.333, &["45=0.25", "271=1"], "");
    t("1.0000", 1.125, &["45=0.25"], "");
    t("0.5000", 0.375, &["45=0.25"], "");
    t("0.5000", 0.625, &["45=0.25"], "");
    t("0.0000", 0.125, &["45=0.25"], "");
    t("1.0000", 0.875, &["45=0.25"], "");
    t("0.0000", 0.5, &["45=1"], "");
    t("2.0000", 2.5, &["45=1"], "");
    t("4.0000", 3.5, &["45=1"], "");
    t("0.2000", 0.15, &["45=0.1"], "");
    // DIMDEC (meio para cima)
    t("3", 3.14159, &["271=0"], "");
    t("3.1", 3.14159, &["271=1"], "");
    t("3.14", 3.14159, &["271=2"], "");
    t("3.1416", 3.14159, &["271=4"], "");
    t("0.13", 0.125, &["271=2"], "");
    t("0.63", 0.625, &["271=2"], "");
    t("2.68", 2.675, &["271=2"], "");
    t("3", 2.5, &["271=0"], "");
    t("1.01", 1.005, &["271=2"], "");
    t("0.29", 0.285, &["271=2"], "");
    // DIMPOST
    t("5.0000mm", 5.0, &["3=<>mm"], "");
    t("R5.0000", 5.0, &["3=R<>"], "");
    t("5.0000\"", 5.0, &["3=<>\""], "");
    t("%%c5.0000", 5.0, &["3=%%c<>"], "");
    t("5.0000mm", 5.0, &["3=mm"], "");
    t("12,5mm", 12.5, &["78=8", "278=44", "3=<>mm"], "");
    // DIMLFAC (negativo = 1 no modelo)
    t("20.0000", 10.0, &["144=2"], "");
    t("254.0000", 25.4, &["144=10"], "");
    t("10.0000", 10.0, &["144=-2"], "");
    // Texto digitado: só o primeiro <> vira o número; o DIMPOST vale para esse número.
    t("L=5.0000mm", 5.0, &["3=<>mm"], "L=<>");
    t("abc", 5.0, &["3=<>mm"], "abc");
    t("5.0000mmx<>", 5.0, &["3=<>mm"], "<>x<>");
    t("5.0000x<>", 5.0, &[], "<>x<>");
    t("L=12.3400 mm", 12.34, &[], "L=<> mm");
    // Sinal na frente, depois do formato (medida negativa só vem de `medida` à mão).
    assert_eq!(texto_da_cota_com_medida(&d, -0.05, &["271=2"]), "-0.05");
    assert_eq!(texto_da_cota_com_medida(&d, -0.5, &["78=4"]), "-.5000");
    assert_eq!(texto_da_cota_com_medida(&d, -0.001, &["271=2"]), "0.00");
}

// Pascal: TTesteDxf.ArredondamentoComNumeroGrande
// Números grandes e folga do arredondamento, medidos no AutoCAD 2020 (cad9). Os valores são
// digitados em texto, como no script (o DXF só guarda 16 algarismos). A parte do arquivo
// inteiro do AutoCAD (48 cotas) está em `cotas_autocad.rs`.
#[test]
fn arredondamento_com_numero_grande() {
    let mut d = Documento2D::novo();
    d.estilos_cota.push(EstiloCota::novo("VAZIO"));
    let mut t = |esperado: &str, medida: &str, ajustes: &[&str]| {
        let m: f64 = medida.parse().expect("número");
        assert_eq!(
            texto_de_cota_nova(&mut d, m, ajustes, "", "VAZIO"),
            esperado,
            "{medida} -> {esperado}"
        );
    };
    // DIMDEC 2: meio para cima, com a folga do AutoCAD (parte fixa e parte relativa ao tamanho
    // do número).
    t("123456789.13", "123456789.125", &["271=2"]);
    t("123456789.14", "123456789.135", &["271=2"]);
    t("123456789.13", "123456789.134999", &["271=2"]);
    t("123456789.14", "123456789.1349999", &["271=2"]);
    t("12345.68", "12345.675", &["271=2"]);
    t("100000.00", "99999.995", &["271=2"]);
    t("1234567.89", "1234567.885", &["271=2"]);
    t("2.68", "2.675", &["271=2"]);
    t("1.01", "1.005", &["271=2"]);
    t("1.00", "1.004999999", &["271=2"]);
    t("1.01", "1.0049999999", &["271=2"]);
    t("1000000.01", "1000000.004999999", &["271=2"]);
    t("1000000.01", "1000000.005", &["271=2"]);
    // DIMDEC 0
    t("3", "2.5", &["271=0"]);
    t("123456790", "123456789.5", &["271=0"]);
    // DIMRND 0,1 (meio para o par, resto exato): números grandes caem como no AutoCAD.
    t("0.2000", "0.15", &["45=0.1"]);
    t("0.4000", "0.35", &["45=0.1"]);
    t("123456789.1000", "123456789.15", &["45=0.1"]);
    t("123456789.3000", "123456789.35", &["45=0.1"]);
    // Mais de 2^31 passos de DIMRND (antes davam número negativo) e folga limitada (valores
    // exatos, não medidos).
    t("123456789.15", "123456789.15", &["271=2", "45=0.01"]);
    t("3000000000", "3000000000", &["271=0", "45=1"]);
    t("25000.00000", "25000", &["271=5", "45=0.00001"]);
    t("2000000.00000000", "2000000", &["271=8"]);
    t("200000000.000000", "200000000", &["271=6"]);
    t("2.00", "2", &["271=2", "45=0.01"]);
}

// ---- DIMLFAC ----

// Pascal: TTesteDxf.DimlfacNoLeitorEIdaEVolta
// Grupo 42 com DIMLFAC: o leitor divide (o fator é o do ajuste da cota, senão o do estilo; zero ou
// negativo = 1) e o gravador multiplica, como o AutoCAD. Cotas 42 a 47 do cad9.
#[test]
fn dimlfac_no_leitor_e_ida_e_volta() {
    let textos = [
        "20.0000",
        "30.0000",
        "5.0000",
        "10.0000",
        "40.0000",
        "246913578.27",
    ];
    let fatores = [2.0, 3.0, 0.5, 1.0, 4.0, 2.0];
    for arq in ["autocad-2020-cad9-r2000.dxf", "autocad-2020-cad9-r2018.dxf"] {
        let d = doc(arq);
        for k in 0..6 {
            let c = cota_numero(&d, 42 + k);
            if k < 5 {
                perto(10.0, c.medida, 1e-9);
            } else {
                perto(123456789.135, c.medida, 1e-6);
            }
            perto(fatores[k], fator_de_escala_linear(&d, c), 1e-12);
            let texto = texto_do_bloco_da_cota(&d, c);
            assert_eq!(texto, textos[k], "{arq}, cota {}: texto do AutoCAD", 42 + k);
            assert_eq!(
                texto_da_cota(&d, c),
                texto,
                "{arq}, cota {}: texto do programa",
                42 + k
            );
        }
        // Ida e volta: a medida e o texto ficam; se o 42 fosse gravado sem o fator, voltaria
        // dividido de novo.
        let v = volta_com_cotas(&d).documento;
        for (k, texto) in textos.iter().enumerate() {
            let c = cota_numero(&v, 42 + k);
            perto(cota_numero(&d, 42 + k).medida, c.medida, 1e-9);
            assert_eq!(
                texto_da_cota(&v, c),
                *texto,
                "{arq}, cota {}: texto na volta",
                42 + k
            );
        }
    }
    // Cota criada no programa: estilo com DIMLFAC 2, ajuste 3 e fator negativo.
    let mut d = Documento2D::novo();
    let s = d.estilo_cota_mut("Standard").expect("Standard");
    s.definir(144, "2");
    s.definir(271, "0");
    let id = nova(&mut d, (0.0, 0.0), (10.0, 0.0), (5.0, -10.0), 0.0);
    let c = cota_de(&d, id);
    perto(10.0, c.medida, 1e-9);
    assert_eq!(texto_da_cota(&d, &c), "20");
    let id2 = nova(&mut d, (0.0, 20.0), (10.0, 20.0), (5.0, 10.0), 0.0);
    let mut c = cota_de(&d, id2);
    c.ajustar(144, "3");
    assert_eq!(texto_da_cota(&d, &c), "30", "texto com ajuste");
    guardar_cota(&mut d, id2, c);
    let r = nova_cota_alinhada(&mut d, (0.0, 40.0), (6.0, 48.0), (3.0, 40.0), "Standard")
        .expect("alinhada");
    let c = cota_de(&d, r.id);
    perto(10.0, c.medida, 1e-9); // alinhada: medida
    assert_eq!(texto_da_cota(&d, &c), "20", "alinhada: texto");
    let v = volta_com_cotas(&d).documento;
    perto(10.0, cota_numero(&v, 0).medida, 1e-9);
    assert_eq!(texto_da_cota(&v, cota_numero(&v, 0)), "20", "volta 1 texto");
    perto(10.0, cota_numero(&v, 1).medida, 1e-9);
    assert_eq!(texto_da_cota(&v, cota_numero(&v, 1)), "30", "volta 2 texto");
    perto(10.0, cota_numero(&v, 2).medida, 1e-9);
    d.estilo_cota_mut("Standard")
        .expect("Standard")
        .definir(144, "-2");
    let id4 = nova(&mut d, (0.0, 60.0), (10.0, 60.0), (5.0, 50.0), 0.0);
    let c = cota_de(&d, id4);
    assert_eq!(texto_da_cota(&d, &c), "10", "fator negativo = 1");
    perto(1.0, fator_de_escala_linear(&d, &c), 1e-12);
}

// ---- estilo padrão do programa e padrões do AutoCAD ----

// Pascal: TTesteDxf.PadroesAusentesIguaisAoAutoCad
// Estilo sem variável nenhuma (cad9): o bloco refeito pelo programa é igual ao do AutoCAD.
#[test]
fn padroes_ausentes_iguais_ao_autocad() {
    for arq in ["autocad-2020-cad9-r2000.dxf", "autocad-2020-cad9-r2018.dxf"] {
        let mut d = doc(arq);
        assert_eq!(
            d.estilo_cota("Standard").expect("Standard").variaveis.len(),
            0,
            "{arq}: Standard sem variáveis"
        );
        assert_eq!(
            d.estilo_cota("VAZIO").expect("VAZIO").variaveis.len(),
            0,
            "{arq}: VAZIO sem variáveis"
        );
        for k in 0..3 {
            let mut c = cota_numero(&d, k).clone();
            let ba = d.bloco(&c.nome_bloco).expect("bloco do AutoCAD").clone();
            let ma = mtexto(achar(&ba.entidades, "MTEXT", 0)).clone();
            perto(0.18, ma.altura, 1e-9); // altura do AutoCAD
            gerar_bloco_cota(&mut d, &mut c).expect("refez");
            let bd = d.bloco(&c.nome_bloco).expect("bloco novo").clone();
            conferir_desenho(&format!("{arq}, cota {k}"), &ba, &bd, 1e-3, (1.0, 0.0))
                .unwrap_or_else(|m| panic!("{m}"));
            let md = mtexto(achar(&bd.entidades, "MTEXT", 0));
            perto(ma.altura, md.altura, 1e-9);
            perto(ma.posicao.x, md.posicao.x, 1e-3);
            perto(ma.posicao.y, md.posicao.y, 1e-3);
        }
    }
}

// Pascal: TTesteDxf.StandardDoProgramaLevaOsMm
// O Standard que o programa cria leva os mm que o programa sempre usou, e a cota sai como antes:
// texto 2,5, chamada de 0,625 a 1,25 além da linha, seta de 2,5. Estilo vazio: o padrão do
// AutoCAD.
#[test]
fn standard_do_programa_leva_os_mm() {
    let mut d = Documento2D::novo();
    let s = d.estilo_cota("Standard").expect("Standard");
    perto(2.5, s.numero(41, -1.0), 1e-12); // DIMASZ
    perto(0.625, s.numero(42, -1.0), 1e-12); // DIMEXO
    perto(1.25, s.numero(44, -1.0), 1e-12); // DIMEXE
    perto(2.5, s.numero(140, -1.0), 1e-12); // DIMTXT
    perto(0.625, s.numero(147, -1.0), 1e-12); // DIMGAP
    let id = nova(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, -10.0), 0.0);
    let c = cota_de(&d, id);
    perto(2.5, mtexto_da_cota(&d, &c).altura, 1e-12); // texto 2,5
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert!(
        tem_linha(b, 0.0, -0.625, 0.0, -11.25),
        "chamada de -0,625 a -11,25"
    );
    // Ida e volta: o Standard volta com os mm.
    let v = volta_com_cotas(&d).documento;
    let sv = v.estilo_cota("Standard").expect("Standard");
    perto(2.5, sv.numero(41, -1.0), 1e-12);
    perto(0.625, sv.numero(147, -1.0), 1e-12);
    // Estilo sem variável: padrão do AutoCAD.
    d.estilos_cota.push(EstiloCota::novo("VAZIO"));
    let id = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, -10.0),
        0.0,
        "VAZIO",
    )
    .expect("cota")
    .id;
    let mut c = cota_de(&d, id);
    perto(0.18, mtexto_da_cota(&d, &c).altura, 1e-12); // texto 0,18
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert!(
        tem_linha(b, 0.0, -0.0625, 0.0, -10.18),
        "chamada de -0,0625 a -10,18"
    );
    // Ajuste da cota vale mais que o padrão.
    c.ajustar(140, "4");
    gerar_bloco_cota(&mut d, &mut c).expect("refez");
    perto(4.0, mtexto_da_cota(&d, &c).altura, 1e-12);
}

// ---- setas ----

/// Linha de cota (a de Y = -300) do bloco da cota.
fn linha_de_cota(b: &cad2d::documento::Bloco) -> Option<&cad2d::documento::Linha> {
    b.entidades.iter().find_map(|e| match &e.forma {
        Forma2D::Linha(l)
            if (l.inicio.y + 300.0).abs() < 1e-9 && (l.fim.y + 300.0).abs() < 1e-9 =>
        {
            Some(l)
        }
        _ => None,
    })
}

// Pascal: TTesteDxf.CotaComSetasDoPrograma
// Mesmas medidas do cad5 do AutoCAD (DIMASZ 40): seta cheia e _Open encurtam a linha (40..960);
// _ArchTick não encurta; _None não desenha nada.
#[test]
fn cota_com_setas_do_programa() {
    let mut d = Documento2D::novo();
    let mut e = EstiloCota::novo("SETAS");
    e.definir(41, "40");
    e.definir(77, "1"); // texto acima: a linha de cota não é quebrada
    e.definir(173, "1");
    e.definir(343, "open");
    e.definir(344, "_ARCHTICK");
    d.estilos_cota.push(e);
    d.estilo_cota_mut("Standard")
        .expect("Standard")
        .definir(41, "40");
    // Padrão: seta cheia, linha encurtada.
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 0.0), (500.0, -300.0), 0.0);
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "SOLID"), 2, "setas cheias");
    let l = linha_de_cota(b).expect("linha de cota");
    perto(40.0, l.inicio.x, 1e-9); // encurtada no início
    perto(960.0, l.fim.x, 1e-9); // encurtada no fim
    // Setas diferentes nas pontas.
    let id = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (1000.0, 0.0),
        (500.0, -300.0),
        0.0,
        "SETAS",
    )
    .expect("cota")
    .id;
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "SOLID"), 0, "sem SOLID");
    assert_eq!(contar(&b.entidades, "INSERT"), 2, "duas inserções");
    let i = insercao(achar(&b.entidades, "INSERT", 0));
    assert_eq!(i.nome_bloco, "_Open");
    perto(0.0, i.posicao.x, 1e-9); // ponta 1
    perto(-300.0, i.posicao.y, 1e-9);
    perto(40.0, i.escala.x, 1e-9);
    perto(40.0, i.escala.y, 1e-9);
    perto(180.0, i.rotacao, 1e-9); // virada para trás
    let i = insercao(achar(&b.entidades, "INSERT", 1));
    assert_eq!(i.nome_bloco, "_ArchTick");
    perto(1000.0, i.posicao.x, 1e-9); // ponta 2
    perto(0.0, i.rotacao, 1e-9); // para a frente
    let l = linha_de_cota(b).expect("linha de cota");
    perto(40.0, l.inicio.x, 1e-9); // _Open encurta
    perto(1000.0, l.fim.x, 1e-9); // _ArchTick não encurta
    assert!(d.bloco("_Open").is_some(), "bloco _Open criado");
    assert!(d.bloco("_ArchTick").is_some(), "bloco _ArchTick criado");
    // Sem seta, por ajuste.
    let id_none = nova(&mut d, (0.0, 0.0), (1000.0, 0.0), (500.0, -300.0), 0.0);
    let mut c = cota_de(&d, id_none);
    c.ajustar(342, "_None");
    gerar_bloco_cota(&mut d, &mut c).expect("refez");
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "SOLID"), 0, "sem SOLID");
    assert_eq!(contar(&b.entidades, "INSERT"), 0, "sem inserção");
    let l = linha_de_cota(b).expect("linha de cota");
    perto(0.0, l.inicio.x, 1e-9); // _None não encurta
    guardar_cota(&mut d, id_none, c);
    // Ida e volta: nomes viram handles e voltam.
    let v = volta_com_cotas(&d).documento;
    let e = v.estilo_cota("SETAS").expect("SETAS");
    assert_eq!(texto_do_estilo(e, 343), "_Open", "DIMBLK1 voltou");
    assert_eq!(texto_do_estilo(e, 344), "_ArchTick", "DIMBLK2 voltou");
    assert_eq!(
        texto_do_estilo(v.estilo_cota("Standard").expect("Standard"), 342),
        "(sem)",
        "cheia não é gravada"
    );
    let c = cota_numero(&v, 2);
    assert_eq!(c.ajuste(342), Some("_None"), "ajuste voltou");
}

// Pascal: TTesteDxf.SetaQueNaoExisteViraCheia
// Bloco do usuário que não existe: a cota desenha a seta cheia e a gravação tira o nome.
#[test]
fn seta_que_nao_existe_vira_cheia() {
    let mut d = Documento2D::novo();
    d.estilo_cota_mut("Standard")
        .expect("Standard")
        .definir(342, "MINHA-SETA");
    let n = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (1000.0, 0.0),
        (500.0, -300.0),
        0.0,
        "Standard",
    )
    .expect("cota");
    let mut c = cota_de(&d, n.id);
    c.ajustar(343, "OUTRA-SETA");
    guardar_cota(&mut d, n.id, c.clone());
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "SOLID"), 2, "seta cheia");
    assert!(
        n.bloco.avisos.iter().any(|a| a.contains("MINHA-SETA")),
        "aviso ao desenhar: {:?}",
        n.bloco.avisos
    );
    assert!(!garantir_bloco_de_seta(&mut d, "MINHA-SETA"));
    let g = gravar_dxf_com_cotas(&d).expect("gravar");
    let v = cad2d::ler_dxf(&g.bytes).expect("ler").documento;
    let avisos = texto_dos_avisos(&g.avisos);
    assert!(avisos.contains("OUTRA-SETA"), "aviso do ajuste: {avisos}");
    assert_eq!(
        texto_do_estilo(v.estilo_cota("Standard").expect("Standard"), 342),
        "(sem)",
        "estilo sem a seta"
    );
    assert!(cota_numero(&v, 0).ajuste(343).is_none(), "ajuste tirado");
}

// ---- estilo Standard que falta ----

// Pascal: TTesteDxf.GravaSemStandardQuandoOArquivoNaoTinha
// Documento lido de um DXF sem o DIMSTYLE Standard é gravado sem ele. Cota que aponta para estilo
// inexistente faz o Standard entrar. (O original também gravava `cad9-sem-standard.dxf` para a
// auditoria no AutoCAD; aqui a auditoria é a do ezdxf, `auditar_ezdxf.py`.)
#[test]
fn grava_sem_standard_quando_o_arquivo_nao_tinha() {
    // Documento novo: nasce com o Standard e o grava.
    let mut d = Documento2D::novo();
    assert!(d.estilo_cota("Standard").is_some(), "novo tem Standard");
    assert!(
        volta_com_cotas(&d)
            .documento
            .estilo_cota("Standard")
            .is_some(),
        "novo grava o Standard"
    );
    // Arquivo sem Standard, cota no estilo COTA-X.
    d.estilos_cota.clear();
    let mut e = EstiloCota::novo("COTA-X");
    e.definir(271, "1");
    d.estilos_cota.push(e);
    nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, -10.0),
        0.0,
        "COTA-X",
    )
    .expect("cota");
    let v1 = volta_com_cotas(&d).documento;
    assert_eq!(v1.estilos_cota.len(), 1, "1 estilo no arquivo");
    assert!(v1.estilo_cota("Standard").is_none(), "sem Standard ao ler");
    assert_eq!(cota_numero(&v1, 0).estilo, "COTA-X", "estilo da cota");
    let v2 = volta_com_cotas(&v1).documento;
    assert_eq!(v2.estilos_cota.len(), 1, "segunda volta: 1 estilo");
    assert!(
        v2.estilo_cota("Standard").is_none(),
        "segunda volta: sem Standard"
    );
    assert_eq!(
        cota_numero(&v2, 0).estilo,
        "COTA-X",
        "segunda volta: estilo da cota"
    );
    // Cota nova do programa num documento sem Standard: o Standard do programa (em mm) entra.
    d.estilos_cota.clear();
    let id = nova(&mut d, (0.0, 20.0), (100.0, 20.0), (50.0, 10.0), 0.0);
    let s = d.estilo_cota("Standard").expect("Standard criado");
    perto(2.5, s.numero(140, -1.0), 1e-12); // Standard em mm
    assert_eq!(cota_de(&d, id).estilo, "Standard", "cota no Standard");

    // Cota no Standard que falta: o Standard entra no arquivo.
    let mut d = Documento2D::novo();
    nova(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, -10.0), 0.0);
    d.estilos_cota.clear();
    let v = volta_com_cotas(&d).documento;
    assert!(v.estilo_cota("Standard").is_some(), "Standard entrou");
    assert_eq!(cota_numero(&v, 0).estilo, "Standard", "cota no Standard");

    // Estilo inexistente: a cota vai para o Standard, que entra no arquivo.
    let mut d = Documento2D::novo();
    d.estilos_cota.clear();
    let fantasma = Cota {
        estilo: "FANTASMA".into(),
        ponto13: v3(0.0, 0.0),
        ponto14: v3(100.0, 0.0),
        ponto_definicao: v3(50.0, -10.0),
        ..Cota::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(fantasma)));
    let v = volta_com_cotas(&d).documento;
    assert!(v.estilo_cota("Standard").is_some(), "Standard entrou");
    assert_eq!(cota_numero(&v, 0).estilo, "Standard", "cota no Standard");
    // O Standard que entra para a cota que sobrou é o vazio (padrão do AutoCAD, como na
    // leitura): 0,18 e não 2,5.
    assert_eq!(
        v.estilo_cota("Standard").expect("Standard").variaveis.len(),
        0,
        "Standard vazio"
    );

    // Revisão: documento lido sem Standard, cota em estilo inexistente: mesma altura de texto
    // antes e depois de gravar e ler, com o bloco já feito (0) e sem bloco (1, o gravador refaz).
    for caso in 0..2 {
        let mut d = Documento2D::novo();
        d.estilos_cota.clear();
        let mut c = Cota {
            estilo: "FANTASMA".into(),
            ponto13: v3(0.0, 0.0),
            ponto14: v3(100.0, 0.0),
            ponto_definicao: v3(50.0, -10.0),
            ..Cota::default()
        };
        let mut alt_antes = 0.18;
        if caso == 0 {
            gerar_bloco_cota(&mut d, &mut c).expect("gerou");
            alt_antes = mtexto_da_cota(&d, &c).altura;
            perto(0.18, alt_antes, 1e-12); // antes: padrão do AutoCAD
        }
        d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
        let v = volta_com_cotas(&d).documento;
        let cv = cota_numero(&v, 0);
        perto(alt_antes, mtexto_da_cota(&v, cv).altura, 1e-12); // altura depois
    }
}

// ---- ganchos reais e a gravação ----

// Extra (etapa 2, item 4): a cota marcada como desatualizada é redesenhada ao gravar com os
// ganchos reais, no mesmo bloco, e o documento dado não muda (o gravador trabalha numa cópia).
#[test]
fn gravar_com_os_ganchos_redesenha_a_cota_desatualizada() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    let c = cota_por_id_mut_de(&mut d, id);
    assert!(c.mudar_ponto(14, v3(60.9, 100.0)));
    assert!(c.desatualizada);
    let v = volta_com_cotas(&d).documento;
    let cv = cota_d1_de(&v);
    perto(60.9, cv.ponto14.x, 1e-6);
    perto(60.9, cv.medida, 1e-6);
    assert!(
        linha_vertical_no_bloco(v.bloco("*D1").expect("*D1"), 60.9),
        "bloco gravado com a chamada nova"
    );
    assert!(
        !linha_vertical_no_bloco(v.bloco("*D1").expect("*D1"), 40.9),
        "sem a chamada antiga"
    );
    // O documento dado continua com a cota marcada (o original refazia no próprio documento; aqui
    // `atualizar_cotas` é que faz isso).
    let Forma2D::Cota(c) = &d.modelo[posicao_da_cota(&d, id)].forma else {
        unreachable!()
    };
    assert!(c.desatualizada);
}

fn cota_d1(d: &Documento2D) -> Id<Entidade2D> {
    d.modelo
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Cota(c) if c.nome_bloco == "*D1"))
        .expect("cota *D1")
        .id
}

fn cota_d1_de(d: &Documento2D) -> &Cota {
    d.modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.nome_bloco == "*D1" => Some(c),
            _ => None,
        })
        .expect("cota *D1")
}

fn cota_por_id_mut_de(d: &mut Documento2D, id: Id<Entidade2D>) -> &mut Cota {
    cad2d::documento::cota_por_id_mut(d, id).expect("cota")
}

fn posicao_da_cota(d: &Documento2D, id: Id<Entidade2D>) -> usize {
    d.modelo.iter().position(|e| e.id == id).expect("cota")
}

/// O bloco tem uma linha vertical em `px` com mais de 1 mm de altura.
fn linha_vertical_no_bloco(b: &cad2d::documento::Bloco, px: f64) -> bool {
    b.entidades.iter().any(|e| match &e.forma {
        Forma2D::Linha(l) => {
            (l.inicio.x - px).abs() < 1e-6
                && (l.fim.x - px).abs() < 1e-6
                && (l.inicio.y - l.fim.y).abs() > 1.0
        }
        _ => false,
    })
}

// ---- do original TTesteExibicao (a parte que não precisa de tela) ----

// Pascal: TTesteExibicao.CotaLinearDoPrograma
// Parte do bloco: 3 linhas, 2 setas, 3 pontos e um MTEXT cujo ponto é o grupo 11 da cota, com a
// altura e o texto da cota. As primitivas da tela (6, sem a Defpoints; centro do texto
// desenhado) são da etapa 2 parte B.
#[test]
fn cota_linear_do_programa() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 200.0), (300.0, 500.0), 0.0);
    let c = cota_de(&d, id);
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(contar(&b.entidades, "LINE"), 3, "chamadas e linha de cota");
    assert_eq!(contar(&b.entidades, "SOLID"), 2, "duas setas cheias");
    assert_eq!(contar(&b.entidades, "MTEXT"), 1, "um texto");
    assert_eq!(b.entidades.len(), 9, "nada mais (3 pontos na Defpoints)");
    let mut pontas = 0;
    for e in &b.entidades {
        if let Forma2D::Solido(s) = &e.forma {
            let p = s.cantos[2];
            if ((p.x - 0.0).abs() < 1e-6 || (p.x - 1000.0).abs() < 1e-6)
                && (p.y - 500.0).abs() < 1e-6
            {
                pontas += 1;
            }
        }
        if let Forma2D::Ponto(_) = &e.forma {
            assert_eq!(e.comuns.camada, "Defpoints", "pontos na Defpoints");
        }
    }
    assert_eq!(pontas, 2, "ponta das setas no fim da linha de cota");
    let m = mtexto_da_cota(&d, &c);
    assert_eq!(m.valor, texto_da_cota(&d, &c), "texto da cota");
    perto(c.ponto_texto.x, m.posicao.x, 1e-6); // ponto do texto = grupo 11
    perto(c.ponto_texto.y, m.posicao.y, 1e-6);
    assert_eq!(m.anexo, 5, "anexo no meio do texto");
}

// Pascal: TTesteExibicao.CotaComTextoNoMeioQuebraALinha
#[test]
fn cota_com_texto_no_meio_quebra_a_linha() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 0.0), (500.0, -100.0), 0.0);
    let mut c = cota_de(&d, id);
    c.ajustar(77, "0");
    gerar_bloco_cota(&mut d, &mut c).expect("gerou");
    let b = d.bloco(&c.nome_bloco).expect("bloco");
    assert_eq!(
        contar(&b.entidades, "LINE"),
        4,
        "DIMTAD 0: linha de cota em dois pedaços"
    );
    assert_eq!(contar(&b.entidades, "SOLID"), 2);
    assert_eq!(contar(&b.entidades, "MTEXT"), 1);
}

// Pascal: TTesteExibicao.CotaGiradaEAlinhadaGiramOTexto
// Parte do bloco: o ângulo do MTEXT é o da linha de cota e o ponto dele é o grupo 11 da cota.
#[test]
fn cota_girada_e_alinhada_giram_o_texto() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 600.0), (200.0, 700.0), 30.0);
    let c = cota_de(&d, id);
    let m = mtexto_da_cota(&d, &c);
    perto(30.0, m.rotacao.rem_euclid(360.0), 1e-9);
    perto(c.ponto_texto.x, m.posicao.x, 1e-6);
    perto(c.ponto_texto.y, m.posicao.y, 1e-6);
    assert!(m.rotacao > 1.0, "girada tem ângulo");
    let r = nova_cota_alinhada(
        &mut d,
        (0.0, 0.0),
        (-300.0, 800.0),
        (-500.0, 300.0),
        "Standard",
    )
    .expect("alinhada");
    let c = cota_de(&d, r.id);
    let m = mtexto_da_cota(&d, &c);
    // O texto lê da esquerda para a direita: a direção dos pontos (-300, 800) reduzida a
    // -90 e 90 graus, normalizada em 0 a 360.
    let esperado = (800.0f64).atan2(-300.0).to_degrees();
    let esperado = if esperado > 90.0 {
        esperado - 180.0
    } else {
        esperado
    };
    perto(
        esperado.rem_euclid(360.0),
        m.rotacao.rem_euclid(360.0),
        1e-6,
    );
    perto(c.ponto_texto.x, m.posicao.x, 1e-6);
    perto(c.ponto_texto.y, m.posicao.y, 1e-6);
    assert!(m.rotacao.rem_euclid(360.0) > 1.0, "alinhada tem ângulo");
}

// Pascal: TTesteExibicao.CotasDoAutoCadCad3 e CotasDoAutoCadCad6
// Parte dos dados: o texto do AutoCAD de cada cota é o mesmo que a tela mostrava (∅800 no cad3,
// %%c5.0000 no cad6, que a tela troca por Ø5.0000: a troca é da etapa 2 parte B).
#[test]
fn cotas_do_autocad_cad3() {
    let d = doc("autocad-2020-cad3-r2018.dxf");
    let achou = d.blocos.iter().any(|b| {
        b.entidades.iter().any(|e| match &e.forma {
            Forma2D::TextoMultilinha(m) => m.valor.contains("\u{2205}800"),
            _ => false,
        })
    });
    assert!(achou, "∅800 passa igual");
}

// Pascal: TTesteExibicao.CotasDoAutoCadCad6
#[test]
fn cotas_do_autocad_cad6() {
    let d = doc("autocad-2020-cad6-r2000.dxf");
    let achou = d.blocos.iter().any(|b| {
        b.entidades.iter().any(|e| match &e.forma {
            Forma2D::TextoMultilinha(m) => m.valor.contains("%%c5.0000"),
            _ => false,
        })
    });
    assert!(achou, "%%c5.0000 está no bloco");
}

// Pascal: TTesteExibicao.SetasPorInsercao
// Parte dos dados do arquivo de setas (DIMASZ 40): a cota *D3 insere _ClosedBlank em
// (2000,-300), escala 40, giro 180; a *D7 insere _Dot em (6000,-300) e (7000,-300). O desenho
// das setas na tela é da etapa 2 parte B.
#[test]
fn setas_por_insercao() {
    let d = doc("autocad-2020-setas-r2000.dxf");
    let b3 = d.bloco("*D3").expect("*D3");
    assert_eq!(contar(&b3.entidades, "LINE"), 3, "3 linhas da cota");
    let i = insercao(achar(&b3.entidades, "INSERT", 0));
    assert_eq!(i.nome_bloco, "_ClosedBlank");
    perto(2000.0, i.posicao.x, 1e-6);
    perto(-300.0, i.posicao.y, 1e-6);
    perto(40.0, i.escala.x, 1e-9);
    perto(180.0, i.rotacao, 1e-9);
    let closed = d.bloco("_ClosedBlank").expect("_ClosedBlank");
    assert_eq!(
        contar(&closed.entidades, "LINE"),
        3,
        "3 de cada _ClosedBlank"
    );
    let b7 = d.bloco("*D7").expect("*D7");
    assert_eq!(contar(&b7.entidades, "INSERT"), 2);
    for (k, x) in [6000.0, 7000.0].into_iter().enumerate() {
        let i = insercao(achar(&b7.entidades, "INSERT", k));
        assert_eq!(i.nome_bloco, "_Dot");
        perto(x, i.posicao.x, 1e-6);
        perto(-300.0, i.posicao.y, 1e-6);
    }
}

/// Ganchos que dizem redesenhar mas cuja rotina de desenho falha.
struct RedesenhoQueFalha;

impl Ganchos for RedesenhoQueFalha {
    fn redesenha_cotas(&self) -> bool {
        true
    }
    fn redesenhar_cota(&self, _d: &mut Documento2D, _c: Id<Entidade2D>) -> bool {
        false
    }
}

/// Documento com o bloco `nome` de uma linha e uma cota do tipo dado ligada a ele.
fn documento_com_bloco_de_uma_linha(nome: &str, tipo: TipoCota) -> (Documento2D, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let mut b = cad2d::documento::Bloco::novo(nome);
    b.entidades.push(Entidade2D::nova(Forma2D::Linha(
        cad2d::documento::Linha::default(),
    )));
    d.blocos.push(b);
    let c = Cota {
        tipo,
        nome_bloco: nome.into(),
        ..Cota::default()
    };
    let e = Entidade2D::nova(Forma2D::Cota(c));
    let id = e.id;
    d.modelo.push(e);
    (d, id)
}

// Pascal: TTesteExibicao.CotaLinearQueNaoSeRedesenhaAvisa
// Cota linear marcada cuja rotina de desenho falha fica com o desenho antigo e avisa.
#[test]
fn cota_linear_que_nao_se_redesenha_avisa() {
    let (mut d, id) = documento_com_bloco_de_uma_linha("*D8", TipoCota::Linear);
    assert!(cota_por_id_mut_de(&mut d, id).mudar_ponto(14, v3(10.0, 0.0)));
    assert!(cota_de(&d, id).desatualizada, "marcada");
    let r = cad2d::documento::atualizar_cotas(&mut d, &RedesenhoQueFalha);
    assert_eq!(r.refeitas, 0, "nada refeito");
    assert!(
        !cota_de(&d, id).desatualizada,
        "não fica marcada para sempre"
    );
    assert_eq!(
        d.bloco("*D8").expect("*D8").entidades.len(),
        1,
        "desenho antigo fica"
    );
    let avisos = texto_dos_avisos(&r.avisos);
    assert!(avisos.contains("não pôde ser gerado"), "aviso: {avisos}");
    assert!(avisos.contains("*D8"), "aviso com o bloco: {avisos}");
}

// Pascal: TTesteExibicao.CotaMudadaRedesenhaNaTelaENoArquivo
// Sem tela: `atualizar_cotas` faz o que `X.Montar` fazia. O que a tela mostrava (a linha de
// chamada no ponto novo) é conferido no bloco; a parte da tela é da etapa 2 parte B.
#[test]
fn cota_mudada_redesenha_na_tela_e_no_arquivo() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    let c = cota_de(&d, id);
    assert_eq!(c.tipo, TipoCota::Linear, "linear");
    perto(0.0, c.ponto13.x, 1e-6);
    perto(0.9, c.ponto14.x, 1e-6);
    assert!(!c.desatualizada, "lida não fica desatualizada");
    // Quantas entidades cada bloco tem antes: só o *D1 pode mudar.
    let antes: Vec<(String, usize)> = d
        .blocos
        .iter()
        .map(|b| (b.nome.clone(), b.entidades.len()))
        .collect();
    let n = d.blocos.len();
    assert!(!linha_vertical_no_bloco(d.bloco("*D1").expect("*D1"), 40.9));

    let c = cota_por_id_mut_de(&mut d, id);
    assert!(!c.mudar_ponto(12, v3(1.0, 2.0)), "grupo errado não muda");
    assert!(!c.desatualizada, "grupo errado não marca");
    assert!(c.mudar_ponto(14, v3(40.9, 100.0)));
    assert!(c.desatualizada, "marcada");

    // O que a tela fazia: a linha de chamada vai para o ponto novo e a medida acompanha.
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 1, "refeita");
    let c = cota_de(&d, id);
    assert!(!c.desatualizada, "refeita");
    assert_eq!(c.nome_bloco, "*D1", "mesmo nome do bloco");
    assert_eq!(d.blocos.len(), n, "nenhum bloco a mais");
    perto(40.9, c.medida, 1e-6);
    assert!(
        linha_vertical_no_bloco(d.bloco("*D1").expect("*D1"), 40.9),
        "linha de chamada no ponto novo"
    );
    assert!(
        !linha_vertical_no_bloco(d.bloco("*D1").expect("*D1"), 0.9),
        "linha de chamada antiga sumiu"
    );
    for (nome, qtd) in &antes {
        if nome != "*D1" {
            assert_eq!(
                d.bloco(nome).expect("bloco").entidades.len(),
                *qtd,
                "bloco {nome} intacto"
            );
        }
    }
    // Arquivo: muda de novo (sem atualizar) e grava; a leitura traz o desenho novo.
    assert!(cota_por_id_mut_de(&mut d, id).mudar_ponto(14, v3(60.9, 100.0)));
    let v = volta_com_cotas(&d).documento;
    let cv = cota_d1_de(&v);
    perto(60.9, cv.ponto14.x, 1e-6); // 14 gravado
    perto(60.9, cv.medida, 1e-6); // medida gravada
    assert!(linha_vertical_no_bloco(v.bloco("*D1").expect("*D1"), 60.9));
    assert!(!linha_vertical_no_bloco(v.bloco("*D1").expect("*D1"), 40.9));
}

// Pascal: TTesteExibicao.CotaMudadaQueNaoSabeRedesenharAvisa
#[test]
fn cota_mudada_que_nao_sabe_redesenhar_avisa() {
    let (mut d, id) = documento_com_bloco_de_uma_linha("*D7", TipoCota::Raio);
    assert!(cota_por_id_mut_de(&mut d, id).mudar_ponto(15, v3(10.0, 0.0)));
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 0, "nada refeito");
    assert!(
        !cota_de(&d, id).desatualizada,
        "não fica marcada para sempre"
    );
    assert_eq!(
        d.bloco("*D7").expect("*D7").entidades.len(),
        1,
        "desenho antigo fica"
    );
    let avisos = texto_dos_avisos(&r.avisos);
    assert!(avisos.contains("não foi redesenhada"), "aviso: {avisos}");
}

// Pascal: TTesteExibicao.CotaMudadaPeloTextoEPeloAjuste
// cad8, cota *D1: mudar o texto e o ajuste DIMTXT (140) pela API refaz o bloco no documento e no
// arquivo. A altura do texto acompanha o DIMTXT (dobrar o ajuste dobra a altura).
#[test]
fn cota_mudada_pelo_texto_e_pelo_ajuste() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    let altura = |d: &Documento2D| mtexto_da_cota(d, cota_d1_de(d)).altura;
    cota_por_id_mut_de(&mut d, id).mudar_texto("Q<>Z");
    assert!(cota_de(&d, id).desatualizada, "texto marca");
    assert_eq!(atualizar_cotas(&mut d).refeitas, 1);
    assert!(!cota_de(&d, id).desatualizada, "refeita");
    let m = mtexto_da_cota(&d, cota_d1_de(&d));
    assert!(
        m.valor.contains('Q') && m.valor.contains('Z'),
        "texto novo no bloco: {}",
        m.valor
    );

    cota_por_id_mut_de(&mut d, id).mudar_ajuste(140, "0.5");
    assert!(cota_de(&d, id).desatualizada, "ajuste marca");
    atualizar_cotas(&mut d);
    let h1 = altura(&d);
    cota_por_id_mut_de(&mut d, id).mudar_ajuste(140, "1.0");
    atualizar_cotas(&mut d);
    let h2 = altura(&d);
    assert!(h1 > 0.0, "altura positiva");
    perto(2.0 * h1, h2, 1e-9); // dobrar o DIMTXT dobra a altura

    // Arquivo: o bloco gravado traz o texto e a altura novos.
    let v = volta_com_cotas(&d).documento;
    let m = mtexto_da_cota(&v, cota_d1_de(&v));
    assert!(m.valor.contains('Q'), "texto gravado novo");
    perto(h2, m.altura, 1e-9); // altura gravada
    assert_eq!(cota_d1_de(&v).texto, "Q<>Z", "texto da cota gravado");

    // Tirar o ajuste marca; tirar o que não existe não marca.
    cota_por_id_mut_de(&mut d, id).tirar_ajuste(140);
    assert!(cota_de(&d, id).desatualizada, "tirar marca");
    atualizar_cotas(&mut d);
    cota_por_id_mut_de(&mut d, id).tirar_ajuste(140);
    assert!(
        !cota_de(&d, id).desatualizada,
        "tirar o que não há não marca"
    );
    let estilo = cota_de(&d, id).estilo;
    cota_por_id_mut_de(&mut d, id).mudar_estilo(&estilo);
    assert!(!cota_de(&d, id).desatualizada, "mesmo estilo não marca");
    cota_por_id_mut_de(&mut d, id).mudar_estilo(&format!("{estilo}X"));
    assert!(cota_de(&d, id).desatualizada, "estilo marca");
}

// Pascal: TTesteExibicao.CotaMudadaSemDiferencaNaoMarca
// Mudar para o mesmo valor não marca, e o arquivo gravado continua igual byte a byte.
#[test]
fn cota_mudada_sem_diferenca_nao_marca() {
    let lido = doc("autocad-2020-cad8-r2018.dxf");
    let b0 = gravar_dxf_com_cotas(&lido).expect("gravar").bytes;
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    let atual = cota_de(&d, id);
    let c = cota_por_id_mut_de(&mut d, id);
    assert!(c.mudar_ponto(14, atual.ponto14));
    assert!(c.mudar_ponto(10, atual.ponto_definicao));
    c.mudar_texto(&atual.texto);
    if let Some(v) = atual.ajuste(140) {
        c.mudar_ajuste(140, v);
    }
    assert!(!c.desatualizada, "nada mudou, nada marcado");
    let b1 = gravar_dxf_com_cotas(&d).expect("gravar").bytes;
    assert!(b0 == b1, "arquivo igual byte a byte");
}

// Pascal: TTesteExibicao.CotaMudadaSemRotinaDeRedesenhoAvisa
// Sem os ganchos reais o aviso diz isso, e não "não é linear nem alinhada".
#[test]
fn cota_mudada_sem_rotina_de_redesenho_avisa() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    assert!(cota_por_id_mut_de(&mut d, id).mudar_ponto(14, v3(40.9, 100.0)));
    let r = cad2d::documento::atualizar_cotas(&mut d, &GanchosPadrao);
    assert_eq!(r.refeitas, 0, "nada refeito");
    let avisos = texto_dos_avisos(&r.avisos);
    assert!(
        avisos.contains("sem a rotina de redesenho"),
        "aviso da rotina: {avisos}"
    );
    assert!(
        !avisos.contains("nem alinhada"),
        "sem o aviso do tipo: {avisos}"
    );
    // O desenho antigo ficou; com os ganchos reais a mesma mudança é refeita.
    assert!(cota_por_id_mut_de(&mut d, id).mudar_ponto(14, v3(50.9, 100.0)));
    let r = cad2d::documento::atualizar_cotas(&mut d, &GanchosCotas::default());
    assert_eq!(r.refeitas, 1, "com os ganchos reais é refeita");
}

// ---------------------------------------------------------------------------------------
// Revisão do PR 32, achado I2: o redesenho "no mesmo bloco" só pode trocar o conteúdo de um
// `*D` que é só daquela cota. Um bloco de usuário ("PORTA") ou um `*D` dividido com outra cota
// (o DXF lê assim, e a cópia de entidade feita por fora também) perdia o desenho (sondas s08 e
// s09). Agora a cota ganha um bloco próprio, com aviso, e o bloco antigo fica como estava.
// ---------------------------------------------------------------------------------------

fn texto_do_bloco(d: &Documento2D, nome: &str) -> Option<String> {
    d.bloco(nome)?
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::TextoMultilinha(m) => Some(m.valor.clone()),
            _ => None,
        })
}

#[test]
fn redesenho_nao_sobrescreve_bloco_de_usuario() {
    use cad2d::documento::{Bloco, Insercao, Linha};
    let mut d = Documento2D::novo();
    let mut porta = Bloco::novo("PORTA");
    porta.entidades.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(0.0, 0.0),
        fim: v3(0.0, 900.0),
    })));
    d.blocos.push(porta);
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "PORTA".into(),
        ..Insercao::default()
    })));
    let id = nova(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, 10.0), 0.0);
    let antigo = cota_de(&d, id).nome_bloco.clone();
    // A cota passa a apontar o bloco PORTA (um DXF de outro programa, ou a API, permite).
    {
        let c = cad2d::documento::cota_por_id_mut(&mut d, id).unwrap();
        c.nome_bloco = "PORTA".into();
        c.mudar_texto("<> mm");
    }
    let blocos_antes = d.blocos.len();
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 1);
    // O bloco do usuário ficou como estava: uma linha, a da porta.
    let porta = d.bloco("PORTA").unwrap();
    assert_eq!(porta.entidades.len(), 1);
    assert!(matches!(&porta.entidades[0].forma, Forma2D::Linha(l) if l.fim.y == 900.0));
    // A cota ganhou um bloco `*D` próprio, com o texto novo.
    assert_eq!(d.blocos.len(), blocos_antes + 1);
    let nome = cota_de(&d, id).nome_bloco.clone();
    assert!(nome.starts_with("*D"), "{nome}");
    assert_ne!(nome, "PORTA");
    assert!(texto_do_bloco(&d, &nome).unwrap().contains("mm"));
    // O `*D` que a cota tinha no começo ninguém usa mais; segue no documento (não se apaga
    // bloco por conta própria).
    assert!(d.bloco(&antigo).is_some());
    // A função avisa a troca.
    let mut d2 = Documento2D::novo();
    let mut porta = Bloco::novo("PORTA");
    porta
        .entidades
        .push(Entidade2D::nova(Forma2D::Linha(Linha::default())));
    d2.blocos.push(porta);
    let id2 = nova(&mut d2, (0.0, 0.0), (100.0, 0.0), (50.0, 10.0), 0.0);
    let mut c = cota_de(&d2, id2).clone();
    c.nome_bloco = "PORTA".into();
    let g = cad2d::cotas::redesenhar_bloco_cota(&mut d2, &mut c).unwrap();
    assert!(g.nome.starts_with("*D") && c.nome_bloco == g.nome);
    assert!(
        texto_dos_avisos(&g.avisos).contains("ganhou o bloco próprio"),
        "{:?}",
        g.avisos
    );
    assert_eq!(d2.bloco("PORTA").unwrap().entidades.len(), 1);
}

#[test]
fn redesenho_de_cota_que_divide_o_bloco_nao_muda_a_outra() {
    let mut d = Documento2D::novo();
    let a = nova(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, 10.0), 0.0);
    // Cópia da entidade por fora: as duas cotas apontam o mesmo `*D1`.
    let mut copia = d.modelo.last().unwrap().clone();
    copia.id = Id::novo();
    let b = copia.id;
    d.modelo.push(copia);
    let compartilhado = cota_de(&d, a).nome_bloco.clone();
    assert_eq!(cota_de(&d, b).nome_bloco, compartilhado);
    let texto_b_antes = texto_do_bloco(&d, &compartilhado).unwrap();
    {
        let c = cad2d::documento::cota_por_id_mut(&mut d, a).unwrap();
        assert!(c.mudar_ponto(14, v3(300.0, 0.0)));
    }
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 1);
    // A cota A ganhou um bloco só dela, com a medida nova...
    let nome_a = cota_de(&d, a).nome_bloco.clone();
    assert_ne!(nome_a, compartilhado);
    assert!(
        texto_do_bloco(&d, &nome_a).unwrap().contains("300"),
        "{:?}",
        texto_do_bloco(&d, &nome_a)
    );
    // ... e a B continua no bloco antigo, intacto, mostrando a medida dela.
    assert_eq!(cota_de(&d, b).nome_bloco, compartilhado);
    assert_eq!(texto_do_bloco(&d, &compartilhado).unwrap(), texto_b_antes);
    assert!(texto_b_antes.contains("100"), "{texto_b_antes}");
    // Cada uma tem o seu: a próxima mudança da A refaz no bloco dela, sem trocar de novo.
    {
        let c = cad2d::documento::cota_por_id_mut(&mut d, a).unwrap();
        assert!(c.mudar_ponto(14, v3(400.0, 0.0)));
    }
    let blocos = d.blocos.len();
    atualizar_cotas(&mut d);
    assert_eq!(d.blocos.len(), blocos, "sem bloco novo");
    assert_eq!(cota_de(&d, a).nome_bloco, nome_a);
    assert!(texto_do_bloco(&d, &nome_a).unwrap().contains("400"));
    assert_eq!(texto_do_bloco(&d, &compartilhado).unwrap(), texto_b_antes);
}

#[test]
fn redesenho_nao_mexe_em_bloco_usado_por_insercao() {
    use cad2d::documento::Insercao;
    let mut d = Documento2D::novo();
    let a = nova(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, 10.0), 0.0);
    let bloco = cota_de(&d, a).nome_bloco.clone();
    // Uma inserção do `*D` (num bloco de usuário, por exemplo) também o usa.
    let mut b = cad2d::documento::Bloco::novo("QUADRO");
    b.entidades
        .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: bloco.clone(),
            ..Insercao::default()
        })));
    d.blocos.push(b);
    let antes = texto_do_bloco(&d, &bloco).unwrap();
    {
        let c = cad2d::documento::cota_por_id_mut(&mut d, a).unwrap();
        assert!(c.mudar_ponto(14, v3(300.0, 0.0)));
    }
    atualizar_cotas(&mut d);
    assert_eq!(texto_do_bloco(&d, &bloco).unwrap(), antes);
    assert_ne!(cota_de(&d, a).nome_bloco, bloco);
}
