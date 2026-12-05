//! Regressões dos achados da revisão do PR 18 (etapa 1 do CAD 2D). Cada teste traz o código
//! do achado (B1, B2, I1...) e parte da sonda que o reproduziu. Sem equivalente no Pascal.

mod comum;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use cad2d::documento::{
    Bloco, Camada, Documento2D, Entidade2D, Forma2D, GrupoDxf, Hachura, Insercao, Linha, Vetor3D,
    limites,
};
use cad2d::{ErroDxf, OpcoesLeitura, gravar_dxf, ler_dxf, ler_dxf_com};
use comum::*;

/// Roda `f` numa thread e devolve o resultado, ou falha se passar de `prazo` (para um
/// laço que não termina não travar a suíte).
fn com_prazo<T: Send + 'static>(prazo: Duration, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(prazo)
        .unwrap_or_else(|_| panic!("não terminou em {prazo:?}"))
}

fn linha_de(x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x1, y1, 0.0),
        fim: Vetor3D::novo(x2, y2, 0.0),
    }))
}

fn insercao_de(bloco: &str, x: f64, y: f64) -> Entidade2D {
    insercao_com(bloco, x, y, 1.0, 0.0)
}

fn insercao_com(bloco: &str, x: f64, y: f64, escala: f64, rotacao: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: bloco.into(),
        posicao: Vetor3D::novo(x, y, 0.0),
        escala: Vetor3D::novo(escala, escala, 1.0),
        rotacao,
        ..Insercao::default()
    }))
}

fn texto_de(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

// ---------------------------------------------------------------------------------------
// B1: contagens da HATCH não multiplicam memória
// ---------------------------------------------------------------------------------------

fn hachura_do(bytes: &[u8]) -> (Hachura, Vec<String>) {
    let l = ler_dxf(bytes).expect("lê");
    let Forma2D::Hachura(h) = &l.documento.modelo[0].forma else {
        panic!("não é hachura")
    };
    (h.clone(), l.avisos)
}

/// Total de itens criados (contornos, vértices, bordas, nós, controles, linhas, traços, sementes).
fn itens(h: &Hachura) -> usize {
    use cad2d::documento::BordaHachura;
    let mut n = h.contornos.len() + h.linhas.len() + h.sementes.len();
    for c in &h.contornos {
        n += c.vertices.len() + c.bordas.len();
        for b in &c.bordas {
            if let BordaHachura::Spline { nos, controle, .. } = b {
                n += nos.len() + controle.len();
            }
        }
    }
    for l in &h.linhas {
        n += l.tracos.len();
    }
    n
}

// Sonda s1: `78 n` seguido de n pares `79 n`.
// Pascal: sem equivalente (o Pascal tinha o mesmo padrão, sem limite).
#[test]
fn b1_linhas_de_padrao_nao_multiplicam_tracos() {
    for n in [1000usize, 4000, 40_000] {
        let mut s =
            String::from("0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n70\n0\n91\n0\n78\n");
        s.push_str(&format!("{n}\n"));
        for _ in 0..n {
            s.push_str(&format!("79\n{n}\n"));
        }
        s.push_str("0\nENDSEC\n0\nEOF\n");
        let pares = s.lines().count() / 2;
        let (h, avisos) = hachura_do(s.as_bytes());
        assert!(
            itens(&h) <= pares,
            "n={n}: {} itens para {pares} pares",
            itens(&h)
        );
        assert!(
            avisos.iter().any(|a| a.contains("Hachura com contagens")),
            "avisa: {avisos:?}"
        );
    }
}

// Sonda s1b: `91 n` e depois n vezes `92 2` / `93 2n`.
#[test]
fn b1_contornos_nao_multiplicam_vertices() {
    for n in [3000usize, 40_000] {
        let mut s = format!("0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n91\n{n}\n");
        for _ in 0..n {
            s.push_str(&format!("92\n2\n93\n{}\n", 2 * n));
        }
        s.push_str("0\nENDSEC\n0\nEOF\n");
        let pares = s.lines().count() / 2;
        let (h, avisos) = hachura_do(s.as_bytes());
        assert!(
            itens(&h) <= pares,
            "n={n}: {} itens para {pares} pares",
            itens(&h)
        );
        assert!(!avisos.is_empty());
    }
}

#[test]
fn b1_bordas_com_spline_nao_multiplicam_nos_e_controles() {
    // Contorno com n bordas `72 4` cada uma dizendo ter n nós e n pontos de controle.
    let n = 20_000usize;
    let mut s =
        String::from("0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n91\n1\n92\n0\n93\n");
    s.push_str(&format!("{n}\n"));
    for _ in 0..n {
        s.push_str(&format!("72\n4\n94\n3\n73\n0\n74\n0\n95\n{n}\n96\n{n}\n"));
    }
    s.push_str("0\nENDSEC\n0\nEOF\n");
    let pares = s.lines().count() / 2;
    let (h, _) = hachura_do(s.as_bytes());
    assert!(itens(&h) <= pares, "{} itens para {pares} pares", itens(&h));
}

// A sonda s7: o teste antigo não tinha `100 AcDbHatch`; aqui as contagens enormes valem.
#[test]
fn b1_contagem_enorme_com_marcador_e_limitada() {
    let texto = "  0\r\nSECTION\r\n  2\r\nENTITIES\r\n  0\r\nHATCH\r\n100\r\nAcDbHatch\r\n 91\r\n2000000000\r\n 92\r\n2\r\n 93\r\n2000000000\r\n 78\r\n2000000000\r\n 98\r\n2000000000\r\n  0\r\nENDSEC\r\n  0\r\nEOF\r\n";
    let pares = texto.lines().count() / 2;
    let (h, _) = hachura_do(texto.as_bytes());
    assert!(itens(&h) <= pares);
}

#[test]
fn b1_hachura_legitima_nao_perde_nada_nem_avisa() {
    // Todas as hachuras dos arquivos de referência passam sem o aviso de contagem.
    for nome in [
        "autocad-2020-cad14-r2018.dxf",
        "autocad-2020-cad3-r2018.dxf",
    ] {
        let l = ler(nome);
        assert!(
            !l.avisos.iter().any(|a| a.contains("Hachura com contagens")),
            "{nome}: {:?}",
            l.avisos
        );
    }
}

// ---------------------------------------------------------------------------------------
// B2: bloco que se insere a si mesmo, e blocos em cadeia
// ---------------------------------------------------------------------------------------

/// Bloco `A` com uma linha e `k` inserções de si mesmo; uma inserção de `A` no modelo
/// (sonda s2).
fn bloco_recursivo(k: usize) -> Documento2D {
    let mut d = Documento2D::novo();
    let mut b = Bloco::novo("A");
    b.entidades.push(linha_de(0.0, 0.0, 1.0, 1.0));
    for i in 0..k {
        b.entidades.push(insercao_de("A", i as f64, 0.0));
    }
    d.blocos.push(b);
    d.modelo.push(insercao_de("A", 0.0, 0.0));
    d
}

#[test]
fn b2_bloco_que_se_insere_a_si_mesmo_grava_rapido_e_avisa() {
    for k in [1usize, 2, 4, 10] {
        let t = Instant::now();
        let g = com_prazo(Duration::from_secs(10), move || {
            gravar_dxf(&bloco_recursivo(k)).expect("grava")
        });
        assert!(
            t.elapsed() < Duration::from_secs(1),
            "K={k}: {:?}",
            t.elapsed()
        );
        // Segunda passada (M-N6): a inserção que fecha o ciclo não é gravada, com aviso.
        assert!(
            g.avisos
                .iter()
                .any(|a| a.contains("Inserção do bloco A no bloco A não gravada")),
            "K={k}: {:?}",
            g.avisos
        );
    }
}

// Sonda s2b: o DXF de 271 bytes. A leitura avisa e a gravação termina.
#[test]
fn b2_dxf_com_bloco_que_se_insere_avisa_na_leitura_e_grava() {
    let mut s = String::from(
        "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n70\n0\n10\n0\n20\n0\n30\n0\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n1\n",
    );
    for i in 0..4 {
        s.push_str(&format!("0\nINSERT\n8\n0\n2\nA\n10\n{i}\n20\n0\n"));
    }
    s.push_str(
        "0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n8\n0\n2\nA\n10\n0\n20\n0\n0\nENDSEC\n0\nEOF\n",
    );
    let l = ler_dxf(s.as_bytes()).expect("lê");
    assert!(
        l.avisos
            .iter()
            .any(|a| a.contains("Bloco A se insere a si mesmo")),
        "{:?}",
        l.avisos
    );
    let doc = l.documento;
    let t = Instant::now();
    let g = com_prazo(Duration::from_secs(10), move || {
        gravar_dxf(&doc).expect("grava")
    });
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    // O que foi gravado relê sem ciclo: as quatro inserções circulares saíram (M-N6), com aviso.
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("fecharia um ciclo de blocos"))
    );
    let l2 = ler_dxf(&g.bytes).expect("relê");
    assert_eq!(contar(&l2.documento.blocos[0].entidades, "INSERT"), 0);
    assert_eq!(contar(&l2.documento.blocos[0].entidades, "LINE"), 1);
}

// Referência indireta: A insere B e B insere A.
#[test]
fn b2_ciclo_indireto_e_detectado() {
    let mut d = Documento2D::novo();
    let mut a = Bloco::novo("A");
    a.entidades.push(linha_de(0.0, 0.0, 1.0, 1.0));
    a.entidades.push(insercao_de("B", 5.0, 0.0));
    let mut b = Bloco::novo("B");
    b.entidades.push(insercao_de("A", 0.0, 5.0));
    let mut livre = Bloco::novo("Livre");
    livre.entidades.push(linha_de(0.0, 0.0, 1.0, 1.0));
    d.blocos = vec![a, b, livre];
    d.modelo.push(insercao_de("A", 0.0, 0.0));
    assert_eq!(
        cad2d::documento::blocos_com_referencia_circular(&d),
        vec!["A".to_owned(), "B".to_owned()]
    );
    let c = limites(&d).expect("tem caixa");
    assert!(c.max.x.is_finite() && c.max.x >= 1.0);
}

// Cadeia legítima de 16 blocos, cada um com 10 inserções do seguinte: 10^16 visitas antes.
#[test]
fn b2_cadeia_de_16_blocos_com_10_insercoes_mede_rapido() {
    let mut d = Documento2D::novo();
    for i in 0..16 {
        let mut b = Bloco::novo(format!("B{i}"));
        if i == 15 {
            b.entidades.push(linha_de(0.0, 0.0, 1.0, 1.0));
        } else {
            for j in 0..10 {
                b.entidades
                    .push(insercao_de(&format!("B{}", i + 1), j as f64, 0.0));
            }
        }
        d.blocos.push(b);
    }
    d.modelo.push(insercao_de("B0", 0.0, 0.0));
    let t = Instant::now();
    let (c, g) = com_prazo(Duration::from_secs(10), move || {
        let c = limites(&d).expect("caixa");
        (c, gravar_dxf(&d).expect("grava"))
    });
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    // Cada nível desloca até 9 em x, 15 níveis: 9 * 15 + 1 de largura.
    perto(136.0, c.max.x, TOL);
    perto(0.0, c.min.x, TOL);
    assert!(g.avisos.is_empty(), "{:?}", g.avisos);
}

// Blocos aninhados medem como antes (escala, posição, ponto base).
#[test]
fn b2_limites_de_blocos_aninhados_sao_exatos() {
    let mut d = Documento2D::novo();
    let mut a = Bloco::novo("A");
    a.entidades.push(linha_de(0.0, 0.0, 10.0, 5.0));
    let mut b = Bloco::novo("B");
    b.entidades.push(insercao_com("A", 100.0, 0.0, 2.0, 0.0));
    b.entidades.push(insercao_de("A", 0.0, 50.0));
    d.blocos = vec![a, b];
    d.modelo.push(insercao_de("B", 1000.0, 1000.0));
    let c = limites(&d).unwrap();
    perto(1000.0, c.min.x, TOL);
    perto(1000.0, c.min.y, TOL);
    perto(1000.0 + 120.0, c.max.x, TOL);
    perto(1000.0 + 55.0, c.max.y, TOL);
    // Girado 90 graus: a caixa gira junto.
    let mut d2 = d.clone();
    d2.modelo = vec![insercao_com("B", 0.0, 0.0, 1.0, 90.0)];
    let c2 = limites(&d2).unwrap();
    perto(-55.0, c2.min.x, 1e-9);
    perto(0.0, c2.max.x, 1e-9);
    perto(0.0, c2.min.y, 1e-9);
    perto(120.0, c2.max.y, 1e-9);
}

// ---------------------------------------------------------------------------------------
// I1: o ponto fixo da gravação não apaga nada sem aviso
// ---------------------------------------------------------------------------------------

// Sonda s6: dois blocos de mesmo nome (sem diferença de maiúsculas).
#[test]
fn i1_bloco_repetido_e_renomeado_com_aviso_e_nao_some() {
    let mut d = Documento2D::novo();
    d.blocos.push(Bloco::novo("Porta"));
    let mut b2 = Bloco::novo("PORTA");
    let mut linha = linha_de(0.0, 0.0, 7.0, 7.0);
    linha.comuns.camada = "SO_NO_SEGUNDO".into();
    d.garantir_camada("SO_NO_SEGUNDO");
    b2.entidades.push(linha);
    d.blocos.push(b2);
    let g = gravar_dxf(&d).expect("grava");
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("Bloco com nome vazio, reservado ou repetido")),
        "{:?}",
        g.avisos
    );
    let l = ler_dxf(&g.bytes).unwrap();
    assert_eq!(l.documento.blocos.len(), 2, "{:?}", l.avisos);
    assert!(
        l.avisos.is_empty(),
        "o arquivo gravado não tem mais repetição: {:?}",
        l.avisos
    );
    // A linha do segundo bloco está no arquivo.
    let segundo = &l.documento.blocos[1];
    assert_eq!(segundo.nome, "PORTA_2");
    assert_eq!(contar(&segundo.entidades, "LINE"), 1);
    // O documento dado não muda.
    assert_eq!(d.blocos[1].nome, "PORTA");
}

#[test]
fn i1_bloco_de_nome_vazio_ou_reservado_e_renomeado() {
    let mut d = Documento2D::novo();
    for nome in ["", "*Model_Space", "*paper_space7"] {
        let mut b = Bloco::novo(nome);
        b.entidades.push(linha_de(0.0, 0.0, 1.0, 1.0));
        d.blocos.push(b);
    }
    let g = gravar_dxf(&d).expect("grava");
    assert!(
        g.avisos.iter().any(|a| a.contains("Bloco com nome")),
        "{:?}",
        g.avisos
    );
    let l = ler_dxf(&g.bytes).unwrap();
    assert_eq!(l.documento.blocos.len(), 3, "{:?}", l.avisos);
    for b in &l.documento.blocos {
        assert_eq!(contar(&b.entidades, "LINE"), 1);
    }
}

#[test]
fn i1_camada_repetida_sai_com_aviso() {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("Parede"));
    d.camadas.push(Camada::nova("PAREDE"));
    let g = gravar_dxf(&d).expect("grava");
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("Registro de camada sem nome, reservado ou repetido")),
        "{:?}",
        g.avisos
    );
    let l = ler_dxf(&g.bytes).unwrap();
    assert_eq!(
        l.documento
            .camadas
            .iter()
            .filter(|c| c.nome.eq_ignore_ascii_case("parede"))
            .count(),
        1
    );
}

// Sonda s8: guardada de tipo que o leitor não guarda.
#[test]
fn i1_guardada_de_tipo_desconhecido_sai_com_aviso() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Guardada {
        tipo: "LEADER".into(),
        grupos: vec![
            GrupoDxf::novo(100, "AcDbLeader"),
            GrupoDxf::novo(10, "0"),
            GrupoDxf::novo(20, "0"),
        ],
    }));
    let g = gravar_dxf(&d).expect("grava");
    assert!(!texto_de(&g.bytes).contains("LEADER"));
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("Entidade guardada de tipo LEADER")),
        "{:?}",
        g.avisos
    );
}

// ---------------------------------------------------------------------------------------
// I2: grupos crus validados
// ---------------------------------------------------------------------------------------

fn elipse_com(grupos: &[(i32, &str)]) -> Entidade2D {
    Entidade2D::nova(Forma2D::Guardada {
        tipo: "ELLIPSE".into(),
        grupos: grupos.iter().map(|(c, v)| GrupoDxf::novo(*c, *v)).collect(),
    })
}

const ELIPSE_BOA: [(i32, &str); 8] = [
    (10, "0"),
    (20, "0"),
    (30, "0"),
    (11, "5"),
    (21, "0"),
    (31, "0"),
    (40, "0.5"),
    (42, "6.283185307179586"),
];

fn elipse_dxf(grupo_10: &str) -> Vec<u8> {
    format!(
        "0\nSECTION\n2\nENTITIES\n0\nELLIPSE\n8\n0\n100\nAcDbEllipse\n10\n{grupo_10}\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n40\n0.5\n41\n0\n42\n6.283185307179586\n0\nENDSEC\n0\nEOF\n"
    )
    .into_bytes()
}

// Sonda s4: `10 abc` numa ELLIPSE.
#[test]
fn i2_leitura_estrita_recusa_numero_ruim_em_guardada() {
    let e = ler_dxf(&elipse_dxf("abc")).unwrap_err();
    assert!(
        matches!(e, ErroDxf::NumeroInvalido { grupo: 10, .. }),
        "{e:?}"
    );
    // Valor bom continua passando.
    assert!(ler_dxf(&elipse_dxf("1.5")).is_ok());
}

#[test]
fn i2_leitura_de_recuperacao_pula_a_guardada_com_numero_ruim() {
    let l = ler_dxf_com(&elipse_dxf("abc"), &OpcoesLeitura { recuperar: true }).unwrap();
    assert_eq!(contar(&l.documento.modelo, "ELLIPSE"), 0);
    assert!(
        l.avisos
            .iter()
            .any(|a| a.contains("Recuperação") && a.contains("ELLIPSE")),
        "{:?}",
        l.avisos
    );
}

// Sonda s5: código 0 dentro dos grupos de uma guardada (documento vindo do JSON).
#[test]
fn i2_codigo_zero_numa_guardada_do_json_nao_injeta_entidade() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Guardada {
        tipo: "ELLIPSE".into(),
        grupos: vec![
            GrupoDxf::novo(0, "LINE"),
            GrupoDxf::novo(8, "INJETADA"),
            GrupoDxf::novo(10, "0"),
            GrupoDxf::novo(20, "0"),
            GrupoDxf::novo(11, "5"),
            GrupoDxf::novo(21, "5"),
        ],
    }));
    let json = serde_json::to_string(&d).unwrap();
    let volta: Documento2D = serde_json::from_str(&json).unwrap();
    let g = gravar_dxf(&volta).expect("grava");
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("Grupo 0 de entidade ELLIPSE")),
        "{:?}",
        g.avisos
    );
    let relido = ler_dxf(&g.bytes).unwrap();
    let tipos: Vec<&str> = relido
        .documento
        .modelo
        .iter()
        .map(|e| e.nome_dxf())
        .collect();
    assert_eq!(tipos, vec!["ELLIPSE"]);
}

#[test]
fn i2_grupos_de_handle_dono_e_dados_estendidos_nao_vao_para_o_arquivo() {
    let mut d = Documento2D::novo();
    let mut grupos = ELIPSE_BOA.to_vec();
    grupos.extend([
        (5, "FFFF"),
        (330, "1"),
        (102, "{X"),
        (360, "7"),
        (1001, "APP"),
    ]);
    d.modelo.push(elipse_com(&grupos));
    let g = gravar_dxf(&d).unwrap();
    let t = texto_de(&g.bytes);
    assert!(
        !t.contains("\r\nAPP\r\n") && !t.contains("{X"),
        "estrutura injetada"
    );
    for c in [5, 330, 102, 360, 1001] {
        assert!(
            g.avisos
                .iter()
                .any(|a| a.contains(&format!("Grupo {c} de entidade ELLIPSE"))),
            "{c}: {:?}",
            g.avisos
        );
    }
    let l = ler_dxf(&g.bytes).unwrap();
    assert_eq!(contar(&l.documento.modelo, "ELLIPSE"), 1);
}

// Valor que não bate com o tipo do código (API): descartado com aviso, e o arquivo relê.
#[test]
fn i2_valor_que_nao_bate_com_o_tipo_do_codigo_tira_a_entidade_com_aviso() {
    // Segunda passada (M-N2): a entidade sai inteira em vez de ficar sem o grupo ruim.
    for (grupo, trecho) in [
        ((10, "abc"), "grupo 10 com valor que não é número real"),
        ((70, "1.5"), "grupo 70 com valor que não é número inteiro"),
    ] {
        let mut d = Documento2D::novo();
        let mut grupos = ELIPSE_BOA.to_vec();
        grupos.push(grupo);
        d.modelo.push(elipse_com(&grupos));
        let g = gravar_dxf(&d).unwrap();
        assert!(!texto_de(&g.bytes).contains("abc"));
        assert!(
            g.avisos
                .iter()
                .any(|a| a.contains("Entidade guardada ELLIPSE") && a.contains(trecho)),
            "{trecho}: {:?}",
            g.avisos
        );
        let volta = ler_dxf(&g.bytes).unwrap();
        assert_eq!(contar(&volta.documento.modelo, "ELLIPSE"), 0);
    }
}

#[test]
fn i2_tipo_com_quebra_de_linha_nao_e_gravado() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Guardada {
        tipo: "ELLIPSE\r\n  0\r\nLINE".into(),
        grupos: vec![],
    }));
    let g = gravar_dxf(&d).unwrap();
    assert!(!texto_de(&g.bytes).contains("LINE"));
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("Entidade guardada de tipo"))
    );
}

#[test]
fn i2_grupos_da_janela_e_do_estilo_de_cota_tambem_sao_conferidos() {
    use cad2d::documento::{Folha, Janela, VariavelCota};
    let mut d = Documento2D::novo();
    let mut f = Folha::nova("Layout1");
    let j = Janela {
        grupos: vec![GrupoDxf::novo(0, "LINE"), GrupoDxf::novo(40, "xyz")],
        ..Janela::default()
    };
    f.entidades.push(Entidade2D::nova(Forma2D::Janela(j)));
    f.grupos = vec![
        GrupoDxf::novo(100, "AcDbPlotSettings"),
        GrupoDxf::novo(40, "nada"),
    ];
    d.folhas.push(f);
    d.estilo_cota_mut("Standard")
        .unwrap()
        .variaveis
        .push(VariavelCota {
            codigo: 0,
            valor: "LINE".into(),
        });
    d.estilo_cota_mut("Standard")
        .unwrap()
        .variaveis
        .push(VariavelCota {
            codigo: 140,
            valor: "texto".into(),
        });
    let g = gravar_dxf(&d).unwrap();
    for trecho in [
        "janela na folha Layout1",
        "folha Layout1",
        "estilo de cota Standard",
    ] {
        assert!(
            g.avisos.iter().any(|a| a.contains(trecho)),
            "{trecho}: {:?}",
            g.avisos
        );
    }
    assert!(ler_dxf(&g.bytes).is_ok());
}

#[test]
fn i2_guardadas_dos_dxf_de_referencia_passam_sem_aviso_de_grupo() {
    // A conferência nova não descarta nada do que o AutoCAD gravou.
    for e in std::fs::read_dir(pasta()).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "dxf") {
            continue;
        }
        let l = ler_dxf(&std::fs::read(&p).unwrap()).unwrap();
        let g = gravar_dxf(&l.documento).unwrap();
        let ruins: Vec<&String> = g
            .avisos
            .iter()
            .filter(|a| {
                a.starts_with("Grupo ")
                    || a.starts_with("Bloco com nome")
                    || a.starts_with("Registro de ")
            })
            .collect();
        assert!(ruins.is_empty(), "{}: {ruins:?}", p.display());
    }
}

// ---------------------------------------------------------------------------------------
// M8: bytes inválidos em DXF UTF-8
// ---------------------------------------------------------------------------------------

#[test]
fn m8_byte_invalido_em_dxf_utf8_e_lido_como_1252_com_aviso() {
    let mut b = b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n2.5\n1\nA\xE7\xE3o\n0\nENDSEC\n0\nEOF\n".to_vec();
    let l = ler_dxf(&b).unwrap();
    let t = texto(achar(&l.documento.modelo, "TEXT", 0));
    assert_eq!(t.valor, "Ação", "sem U+FFFD");
    assert!(
        l.avisos.iter().any(|a| a.contains("não são UTF-8 válido")),
        "{:?}",
        l.avisos
    );
    // UTF-8 válido não avisa.
    let pos = b.windows(2).position(|w| w == [0xE7, 0xE3]).unwrap();
    b.splice(pos..pos + 2, "çã".bytes());
    let l = ler_dxf(&b).unwrap();
    assert_eq!(texto(achar(&l.documento.modelo, "TEXT", 0)).valor, "Ação");
    assert!(l.avisos.is_empty(), "{:?}", l.avisos);
}

// ---------------------------------------------------------------------------------------
// M9: versão do DXF comparada sem diferença de maiúsculas
// ---------------------------------------------------------------------------------------

#[test]
fn m9_versao_em_minusculas_decide_igual_a_maiusculas_sobre_os_dados_de_ajuste() {
    // Spline de contorno de hachura; depois dela, `97 n`: em R2010 em diante é a contagem dos
    // pontos de ajuste (11/21); antes, é a contagem dos objetos de origem (330).
    let spline = "0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n70\n0\n91\n2\n\
        92\n1\n93\n1\n72\n4\n94\n3\n73\n0\n74\n0\n95\n2\n96\n2\n40\n0\n40\n1\n10\n0\n20\n0\n10\n1\n20\n1\n";
    let fim =
        "92\n1\n93\n1\n72\n1\n10\n0\n20\n0\n11\n1\n21\n1\n97\n0\n75\n0\n76\n1\n0\nENDSEC\n0\nEOF\n";
    let novo = format!("{spline}97\n1\n11\n0.5\n21\n0.5\n97\n0\n{fim}");
    let velho = format!("{spline}97\n1\n330\nABC\n{fim}");
    for (versao, corpo) in [
        ("AC1024", &novo),
        ("ac1024", &novo),
        ("AC1015", &velho),
        ("ac1015", &velho),
        ("ac1009", &velho),
    ] {
        let t = format!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{versao}\n0\nENDSEC\n{corpo}");
        let l = ler_dxf(t.as_bytes()).unwrap();
        let h = hachura(&l.documento.modelo[0]);
        assert_eq!(h.contornos.len(), 2, "{versao}");
        assert_eq!(
            h.contornos[1].bordas.len(),
            1,
            "{versao}: segundo contorno intacto"
        );
    }
}

// ---------------------------------------------------------------------------------------
// M1: DIMLFAC minúsculo e coordenadas enormes
// ---------------------------------------------------------------------------------------

// Sonda s3.
#[test]
fn m1_dimlfac_minusculo_nao_estoura_a_medida() {
    let b = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nDIMSTYLE\n0\nDIMSTYLE\n2\nStandard\n70\n0\n144\n1e-300\n0\nENDTAB\n0\nENDSEC\n\
        0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\n*D1\n70\n1\n10\n0\n20\n0\n30\n0\n0\nENDBLK\n0\nENDSEC\n\
        0\nSECTION\n2\nENTITIES\n0\nDIMENSION\n2\n*D1\n3\nStandard\n70\n32\n42\n1e10\n0\nENDSEC\n0\nEOF\n";
    let l = ler_dxf(b.as_bytes()).expect("lê");
    let c = cota(&l.documento.modelo[0]);
    assert!(c.medida.is_finite());
    perto(1e10, c.medida, 1.0);
    assert!(
        l.avisos
            .iter()
            .any(|a| a.contains("DIMLFAC") && a.contains("minúsculo")),
        "{:?}",
        l.avisos
    );
    assert!(l.documento.primeiro_numero_invalido().is_none());
    gravar_dxf(&l.documento).expect("o documento lido grava");
}

#[test]
fn m1_coordenadas_perto_do_limite_do_f64_gravam() {
    let mut d = Documento2D::novo();
    d.modelo
        .push(linha_de(-1.5e308, -1.5e308, 1.5e308, 1.5e308));
    assert!(d.primeiro_numero_invalido().is_none());
    let c = limites(&d).expect("caixa");
    assert!(c.max.x.is_finite());
    let g = gravar_dxf(&d).expect("grava");
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("Limites do desenho grandes demais")),
        "{:?}",
        g.avisos
    );
    // Inserção com escala que estoura: a caixa ignora o ponto.
    let mut d = Documento2D::novo();
    let mut b = Bloco::novo("B");
    b.entidades.push(linha_de(0.0, 0.0, 1.0e300, 1.0e300));
    d.blocos.push(b);
    d.modelo.push(insercao_com("B", 0.0, 0.0, 1.0e300, 0.0));
    d.modelo.push(linha_de(0.0, 0.0, 5.0, 5.0));
    let c = limites(&d).expect("caixa");
    assert!(c.min.x.is_finite() && c.max.x.is_finite() && c.max.y.is_finite());
    gravar_dxf(&d).expect("grava");
}

// ---------------------------------------------------------------------------------------
// M2: gravar_dxf_arquivo
// ---------------------------------------------------------------------------------------

/// Pasta nova e vazia dentro da temporária do sistema (sem dependência de pacote de terceiros).
struct PastaTemp(std::path::PathBuf);

impl PastaTemp {
    fn nova(nome: &str) -> Self {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "cad2d-{nome}-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        PastaTemp(p)
    }
    fn caminho(&self, nome: &str) -> std::path::PathBuf {
        self.0.join(nome)
    }
    fn nomes(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

impl Drop for PastaTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn m2_gravar_arquivo_nao_deixa_temporario_e_nao_toca_arquivo_do_usuario() {
    use cad2d::{Sobrescrever, gravar_dxf_arquivo};
    let pasta = PastaTemp::nova("m2a");
    let alvo = pasta.caminho("desenho.dxf");
    // Um arquivo do usuário com o nome do antigo temporário fixo não é tocado.
    let do_usuario = pasta.caminho("desenho.dxf.gravando");
    std::fs::write(&do_usuario, b"meu arquivo").unwrap();
    let d = documento_exemplo();
    gravar_dxf_arquivo(&d, &alvo, Sobrescrever::Nao).expect("cria");
    assert_eq!(std::fs::read(&do_usuario).unwrap(), b"meu arquivo");
    assert_eq!(pasta.nomes(), vec!["desenho.dxf", "desenho.dxf.gravando"]);
    assert!(ler_dxf(&std::fs::read(&alvo).unwrap()).is_ok());
    // Sem sobrescrever, recusa e não muda nada.
    let antes = std::fs::read(&alvo).unwrap();
    let e = gravar_dxf_arquivo(&Documento2D::novo(), &alvo, Sobrescrever::Nao).unwrap_err();
    assert!(matches!(e, ErroDxf::ArquivoExiste { .. }), "{e:?}");
    assert_eq!(std::fs::read(&alvo).unwrap(), antes);
    assert_eq!(pasta.nomes(), vec!["desenho.dxf", "desenho.dxf.gravando"]);
    // Com sobrescrever, troca.
    gravar_dxf_arquivo(&Documento2D::novo(), &alvo, Sobrescrever::Sim).expect("troca");
    assert_ne!(std::fs::read(&alvo).unwrap(), antes);
    assert_eq!(pasta.nomes(), vec!["desenho.dxf", "desenho.dxf.gravando"]);
}

// No Windows, duas trocas simultâneas por cima do mesmo arquivo podem recusar (acesso negado)
// enquanto a outra termina; o contrato (arquivo sempre inteiro) vale, mas o teste não.
#[cfg(unix)]
#[test]
fn m2_gravacoes_simultaneas_no_mesmo_caminho_nao_se_misturam() {
    use cad2d::{Sobrescrever, gravar_dxf_arquivo};
    let pasta = PastaTemp::nova("m2b");
    let alvo = pasta.caminho("desenho.dxf");
    let d = std::sync::Arc::new(documento_exemplo());
    let mut ts = Vec::new();
    for _ in 0..8 {
        let (d, alvo) = (d.clone(), alvo.clone());
        ts.push(std::thread::spawn(move || {
            for _ in 0..5 {
                gravar_dxf_arquivo(&d, &alvo, Sobrescrever::Sim).expect("grava");
            }
        }));
    }
    for t in ts {
        t.join().unwrap();
    }
    assert_eq!(
        pasta.nomes(),
        vec!["desenho.dxf"],
        "nenhum temporário sobrou"
    );
    let l = ler_dxf(&std::fs::read(&alvo).unwrap()).unwrap();
    assert_eq!(l.documento.modelo.len(), d.modelo.len());
}

// Sem sobrescrever, só uma das gravações simultâneas cria o arquivo; as outras recusam.
#[test]
fn m2_sem_sobrescrever_so_uma_gravacao_simultanea_vence() {
    use cad2d::{Sobrescrever, gravar_dxf_arquivo};
    let pasta = PastaTemp::nova("m2c");
    let alvo = pasta.caminho("novo.dxf");
    let d = std::sync::Arc::new(documento_exemplo());
    let barreira = std::sync::Arc::new(std::sync::Barrier::new(6));
    let ts: Vec<_> = (0..6)
        .map(|_| {
            let (d, alvo, b) = (d.clone(), alvo.clone(), barreira.clone());
            std::thread::spawn(move || {
                b.wait();
                gravar_dxf_arquivo(&d, &alvo, Sobrescrever::Nao)
            })
        })
        .collect();
    let resultados: Vec<_> = ts.into_iter().map(|t| t.join().unwrap()).collect();
    let ok = resultados.iter().filter(|r| r.is_ok()).count();
    assert_eq!(ok, 1, "{resultados:?}");
    assert!(
        resultados
            .iter()
            .filter_map(|r| r.as_ref().err())
            .all(|e| matches!(e, ErroDxf::ArquivoExiste { .. }))
    );
    assert_eq!(pasta.nomes(), vec!["novo.dxf"]);
}

#[test]
fn m2_pasta_que_nao_existe_e_erro_de_arquivo() {
    use cad2d::{Sobrescrever, gravar_dxf_arquivo};
    let pasta = PastaTemp::nova("m2d");
    let alvo = pasta.caminho("nao_existe").join("d.dxf");
    let e = gravar_dxf_arquivo(&Documento2D::novo(), &alvo, Sobrescrever::Sim).unwrap_err();
    assert!(matches!(e, ErroDxf::Arquivo { .. }), "{e:?}");
}
