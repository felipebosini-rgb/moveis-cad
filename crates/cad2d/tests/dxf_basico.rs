//! Leitura e gravação do básico: o arquivo do AutoCAD, o documento de exemplo, texto, números,
//! erros, limites. Portados de `TTesteDxf` do original em Pascal (`// Pascal: TTesteDxf.X`).

mod comum;

use cad2d::documento::{
    Bloco, Documento2D, Entidade2D, Forma2D, Insercao, Linha, Vetor3D, limites,
};
use cad2d::dxf::texto::{cp1252_para_utf8, decodificar_u, numero_dxf, utf8_para_dxf_ansi};
use cad2d::{ErroDxf, ler_dxf};
use comum::*;

fn conferir_autocad(d: &Documento2D, com_rgb: bool) {
    assert_eq!(contar(&d.modelo, "LINE"), 2, "linhas");
    assert_eq!(contar(&d.modelo, "LWPOLYLINE"), 1, "polilinhas");
    assert_eq!(contar(&d.modelo, "CIRCLE"), 1, "círculos");
    assert_eq!(contar(&d.modelo, "ARC"), 1, "arcos");
    assert_eq!(contar(&d.modelo, "TEXT"), 2, "textos");
    assert_eq!(contar(&d.modelo, "INSERT"), 2, "inserções");
    assert_eq!(d.modelo.len(), 9, "total no modelo");
    assert_eq!(d.unidade, 4, "unidade mm");

    let e = achar(&d.modelo, "LWPOLYLINE", 0);
    let p = polilinha(e);
    assert_eq!(p.vertices.len(), 4, "vértices");
    assert!(p.fechada, "fechada");
    perto(1.0, p.vertices[1].bojo, 1e-9);
    assert_eq!(e.comuns.camada, "PAREDES");

    let a = arco(achar(&d.modelo, "ARC", 0));
    perto(2000.0, a.centro.x, TOL);
    perto(300.0, a.raio, TOL);
    perto(0.0, a.angulo_inicio, TOL);
    perto(90.0, a.angulo_fim, TOL);

    let e = achar(&d.modelo, "TEXT", 0);
    let t = texto(e);
    assert_eq!(t.valor, "Planta baixa ação nº 1", "acento");
    perto(100.0, t.altura, TOL);
    assert_eq!(e.comuns.camada, "TEXTO");
    let t = texto(achar(&d.modelo, "TEXT", 1));
    assert_eq!(t.valor, "Centro");
    assert_eq!(t.alinhamento_h, 1, "centro");
    assert_eq!(t.alinhamento_v, 2, "meio");
    perto(500.0, t.ponto_alinhamento.x, TOL);
    perto(-600.0, t.ponto_alinhamento.y, TOL);
    perto(15.0, t.rotacao, TOL);

    let i = insercao(achar(&d.modelo, "INSERT", 0));
    assert_eq!(i.nome_bloco, "BOMBA");
    perto(3000.0, i.posicao.x, TOL);
    assert_eq!(i.atributos.len(), 1);
    assert_eq!(i.atributo("TAG").unwrap().texto.valor, "B-07");
    perto(40.0, i.atributo("tag").unwrap().texto.altura, TOL);
    let i = insercao(achar(&d.modelo, "INSERT", 1));
    perto(2.0, i.escala.x, TOL);
    perto(30.0, i.rotacao, TOL);
    assert_eq!(i.atributo("TAG").unwrap().texto.valor, "Bomba ç");
    perto(
        3913.397459621556,
        i.atributo("TAG").unwrap().texto.posicao.x,
        1e-9,
    );

    let b = d.bloco("BOMBA").expect("bloco BOMBA");
    // O AutoCAD move o conteúdo para a origem e grava a base em 0,0.
    perto(0.0, b.ponto_base.x, TOL);
    assert!(b.tem_atributos(), "bloco tem atributo");
    let def = definicao(achar(&b.entidades, "ATTDEF", 0));
    assert_eq!(def.etiqueta, "TAG");
    assert_eq!(def.pergunta, "Tag do equipamento");
    assert_eq!(def.texto.valor, "B-01");
    assert_eq!(contar(&b.entidades, "LWPOLYLINE"), 1);
    assert!(
        d.bloco("*Model_Space").is_none(),
        "espaço do modelo não vira bloco"
    );

    let c = d.camada("PAREDES").unwrap();
    assert_eq!(c.cor, 1);
    assert_eq!(c.tipo_linha, "DASHED");
    let dashed = d.tipo_linha("DASHED").expect("tipo DASHED");
    assert!(dashed.elementos.len() >= 2, "DASHED tem traços");
    let c = d.camada("TEXTO").unwrap();
    assert_eq!(c.espessura, 35);
    assert_eq!(c.cor, 152);
    if com_rgb {
        assert_eq!(c.cor_rgb, Some(0x0A78C8), "cor verdadeira");
    }
    assert!(d.camada("CONGELADA").unwrap().congelada, "congelada");
    assert!(!d.camada("0").unwrap().congelada, "0 não congelada");
}

// Pascal: TTesteDxf.LeR2018DoAutoCad
#[test]
fn le_r2018_do_autocad() {
    let d = doc("autocad-2020-r2018.dxf");
    assert_eq!(d.versao_lida, "AC1032");
    conferir_autocad(&d, true);
}

// Pascal: TTesteDxf.LeR2000DoAutoCad
#[test]
fn le_r2000_do_autocad() {
    let d = doc("autocad-2020-r2000.dxf");
    assert_eq!(d.versao_lida, "AC1015");
    conferir_autocad(&d, false);
}

// Pascal: TTesteDxf.GravaR2000ComCabecalhoEHandles
#[test]
fn grava_r2000_com_cabecalho_e_handles() {
    let bytes = gravar(&documento_exemplo());
    assert!(bytes.ends_with(b"EOF\r\n"), "termina em EOF");
    let linhas = linhas_de(&bytes);
    assert_eq!(linhas[0], "  0");
    let depois = |nome: &str| {
        let k = linhas
            .iter()
            .position(|l| l == nome)
            .unwrap_or_else(|| panic!("sem {nome}"));
        linhas[k + 2].clone()
    };
    assert_eq!(depois("$ACADVER"), "AC1015");
    assert_eq!(depois("$DWGCODEPAGE"), "ANSI_1252");
    let semente = u64::from_str_radix(&depois("$HANDSEED"), 16).unwrap();
    // Todo handle (grupo 5 ou 105) é único e menor que $HANDSEED.
    let mut vistos = std::collections::BTreeSet::new();
    let mut maior = 0;
    let mut k = 0;
    while k + 1 < linhas.len() {
        if (linhas[k] == "  5" || linhas[k] == "105") && (k == 0 || linhas[k - 1] != "$HANDSEED") {
            let h = u64::from_str_radix(&linhas[k + 1], 16).unwrap();
            assert!(
                vistos.insert(linhas[k + 1].clone()),
                "handle repetido {}",
                linhas[k + 1]
            );
            maior = maior.max(h);
        }
        k += 2;
    }
    assert!(vistos.len() > 30, "há handles");
    assert!(semente > maior, "semente maior que todos");
    assert!(
        !String::from_utf8_lossy(&bytes).contains("0,5"),
        "nada de vírgula decimal"
    );
}

// Pascal: TTesteDxf.IdaEVoltaMantemTudo
#[test]
fn ida_e_volta_mantem_tudo() {
    let d = documento_exemplo();
    let leitura = volta(&d);
    let v = &leitura.documento;
    assert_eq!(d.modelo.len(), v.modelo.len(), "mesma quantidade");
    let l = linha(achar(&v.modelo, "LINE", 0));
    perto(1000.5, l.fim.x, TOL);
    perto(250.25, l.fim.y, TOL);
    assert_eq!(achar(&v.modelo, "LINE", 0).comuns.camada, "TUBULAÇÃO");
    assert_eq!(achar(&v.modelo, "LINE", 0).comuns.cor, 1);
    let p = polilinha(achar(&v.modelo, "LWPOLYLINE", 0));
    assert_eq!(p.vertices.len(), 3);
    perto(1.0, p.vertices[1].bojo, TOL);
    perto(2.0, p.largura_constante, TOL);
    assert!(p.fechada);
    perto(270.0, arco(achar(&v.modelo, "ARC", 0)).angulo_fim, TOL);
    perto(25.0, circulo(achar(&v.modelo, "CIRCLE", 0)).raio, TOL);
    let t = texto(achar(&v.modelo, "TEXT", 0));
    assert_eq!(t.valor, "Válvula Ø50 — €");
    perto(10.0, t.rotacao, TOL);
    let t = texto(achar(&v.modelo, "TEXT", 1));
    assert_eq!(t.alinhamento_h, 1);
    assert_eq!(t.alinhamento_v, 2);
    perto(20.0, t.ponto_alinhamento.x, TOL);
    let i = insercao(achar(&v.modelo, "INSERT", 0));
    assert_eq!(i.nome_bloco, "VÁLVULA");
    perto(2.0, i.escala.x, TOL);
    perto(1.0, i.escala.z, TOL);
    perto(90.0, i.rotacao, TOL);
    assert_eq!(i.atributo("TAG").unwrap().texto.valor, "V-12 ç");
    perto(90.0, i.atributo("TAG").unwrap().texto.rotacao, TOL);
    let b = v.bloco("VÁLVULA").unwrap();
    let def = definicao(achar(&b.entidades, "ATTDEF", 0));
    assert_eq!(def.pergunta, "Tag da válvula");
    assert_eq!(def.texto.valor, "V-01");
    perto(5.0, b.ponto_base.x, TOL);
    assert_eq!(achar(&b.entidades, "LINE", 0).comuns.cor, 0, "por bloco");
    let c = v.camada("TUBULAÇÃO").unwrap();
    assert_eq!(c.cor, 5);
    assert_eq!(c.tipo_linha, "TRACO");
    assert_eq!(c.espessura, 50);
    let c = v.camada("OCULTA").unwrap();
    assert!(!c.ligada, "desligada");
    assert!(c.travada, "travada");
    assert!(!c.imprime, "não imprime");
    let tl = v.tipo_linha("TRACO").unwrap();
    assert_eq!(tl.elementos.len(), 2);
    perto(-6.35, tl.elementos[1], TOL);
    assert_eq!(tl.descricao, "Traço __ __");
    assert!(
        leitura.avisos.is_empty(),
        "sem avisos: {:?}",
        leitura.avisos
    );
}

// Pascal: TTesteDxf.IdaEVoltaDoArquivoDoAutoCad
#[test]
fn ida_e_volta_do_arquivo_do_autocad() {
    let d = doc("autocad-2020-r2018.dxf");
    let v = volta(&d).documento;
    conferir_autocad(&v, false);
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

// Pascal: TTesteDxf.AcentoVira1252EForaViraU
#[test]
fn acento_vira_1252_e_fora_vira_u() {
    assert_eq!(hex(&utf8_para_dxf_ansi("ação")), "61E7E36F");
    assert_eq!(hex(&utf8_para_dxf_ansi("€—")), "8097");
    assert_eq!(
        hex(&utf8_para_dxf_ansi("Ø50 \\U+2265 1")),
        "D83530205C552B323236352031"
    );
    assert_eq!(
        hex(&utf8_para_dxf_ansi("Ø ≥")),
        format!("D8{}", hex(b" \\U+2265"))
    );
    assert_eq!(hex(&utf8_para_dxf_ansi("a\r\nb")), "61202062");
    assert_eq!(cp1252_para_utf8(b"a\xE7\xE3o"), "ação");
    assert_eq!(cp1252_para_utf8(b"\x80"), "€");
    assert_eq!(decodificar_u("\\U+2265 1"), "≥ 1");
    assert_eq!(decodificar_u("sem código"), "sem código");
}

// Pascal: TTesteDxf.LeUtf8EmArquivoAntigo
#[test]
fn le_utf8_em_arquivo_antigo() {
    let cabeca: &[u8] = b"  0\nSECTION\n  2\nHEADER\n  9\n$ACADVER\n  1\nAC1015\n  0\nENDSEC\n  0\nSECTION\n  2\nENTITIES\n  0\nTEXT\n  8\n0\n 10\n0\n 20\n0\n 40\n1\n  1\n";
    // Programas que gravam R2000 em UTF-8 por engano: o texto continua certo.
    let mut a = cabeca.to_vec();
    a.extend_from_slice("Válvula\n  0\nENDSEC\n  0\nEOF\n".as_bytes());
    let d = ler_dxf(&a).unwrap().documento;
    assert_eq!(texto(&d.modelo[0]).valor, "Válvula");
    let mut b = cabeca.to_vec();
    b.extend_from_slice(b"V\xE1lvula\r\n  0\nENDSEC\n  0\nEOF");
    let d = ler_dxf(&b).unwrap().documento;
    assert_eq!(texto(&d.modelo[0]).valor, "Válvula");
}

// Pascal: TTesteDxf.NumeroInvariante
#[test]
fn numero_invariante() {
    let n = |v: f64| numero_dxf(v).unwrap();
    assert_eq!(n(0.0), "0.0");
    assert_eq!(n(1.0), "1.0");
    assert_eq!(n(-2.5), "-2.5");
    assert_eq!(n(1000.5), "1000.5");
    assert_eq!(n(0.1), "0.1");
    assert_eq!(n(3913.397459621556), "3913.39745962156");
    assert_eq!(n(-1e-15), "0.0");
    assert_eq!(n(123456789012.0), "123456789012.0");
}

// Pascal: TTesteDxf.RecusaBinarioEIncompleto
#[test]
fn recusa_binario_e_incompleto() {
    assert_eq!(
        ler_dxf(b"AutoCAD Binary DXF\r\n\x1a\0").unwrap_err(),
        ErroDxf::Binario
    );
    assert!(matches!(
        ler_dxf(b"  0\nSECTION\n  2").unwrap_err(),
        ErroDxf::Incompleto { .. }
    ));
    assert!(matches!(
        ler_dxf(b"abc\nSECTION\n").unwrap_err(),
        ErroDxf::CodigoInvalido { .. }
    ));
}

// Pascal: TTesteDxf.AvisaEntidadeNaoLida
// Diferença intencional: ELLIPSE e SPLINE agora são entidades guardadas (lidas e regravadas);
// o aviso de tipo não lido vale para os que continuam fora (MLEADER, IMAGE).
#[test]
fn avisa_entidade_nao_lida() {
    let l = ler_dxf(
        b"  0\nSECTION\n  2\nENTITIES\n\
          \x20 0\nIMAGE\n  8\n0\n  0\nMLEADER\n  8\n0\n  0\nIMAGE\n  8\n0\n\
          \x20 0\nLINE\n  8\n0\n 67\n1\n\
          \x20 0\nLINE\n  8\nA\n 11\n5\n\
          \x20 0\nENDSEC\n  0\nEOF\n",
    )
    .unwrap();
    assert_eq!(l.documento.modelo.len(), 1, "só a linha do modelo");
    perto(5.0, linha(&l.documento.modelo[0]).fim.x, TOL);
    let avisos = texto_dos_avisos(&l.avisos);
    assert!(
        avisos.contains("IMAGE: 2, MLEADER: 1"),
        "aviso de tipos: {avisos}"
    );
    assert!(
        avisos.contains("espaço do papel"),
        "aviso do papel: {avisos}"
    );
}

// Pascal: TTesteDxf.InsercaoSemBlocoNaoEGravada
#[test]
fn insercao_sem_bloco_nao_e_gravada() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "NAO_EXISTE".into(),
        ..Insercao::default()
    })));
    let mut l = em_camada(Forma2D::Linha(Linha::default()), "NOVA");
    l.comuns.tipo_linha = "SUMIU".into();
    d.modelo.push(l);
    let g = cad2d::gravar_dxf(&d).unwrap();
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert_eq!(v.modelo.len(), 1);
    assert!(v.camada("NOVA").is_some(), "camada criada");
    assert_eq!(v.modelo[0].comuns.tipo_linha, "");
    let avisos = texto_dos_avisos(&g.avisos);
    assert!(avisos.contains("NAO_EXISTE"), "{avisos}");
    assert!(avisos.contains("SUMIU"), "{avisos}");
    // O documento dado não muda.
    assert_eq!(d.modelo.len(), 2);
}

// Pascal: TTesteDxf.LimitesComBlocoGirado
#[test]
fn limites_com_bloco_girado() {
    let mut d = Documento2D::novo();
    assert!(limites(&d).is_none(), "vazio");
    let mut b = Bloco::novo("B");
    b.ponto_base = v3(10.0, 0.0);
    b.entidades.push(Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(10.0, 0.0),
        fim: v3(20.0, 0.0),
    })));
    d.blocos.push(b);
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "B".into(),
        posicao: v3(100.0, 100.0),
        escala: Vetor3D::novo(2.0, 2.0, 1.0),
        rotacao: 90.0,
        atributos: vec![],
    })));
    let c = limites(&d).expect("tem limites");
    perto(100.0, c.min.x, 1e-9);
    perto(100.0, c.max.x, 1e-9);
    perto(100.0, c.min.y, 1e-9);
    perto(120.0, c.max.y, 1e-9);
}
