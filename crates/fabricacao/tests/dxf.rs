//! DXF por peça: leitura de volta com o leitor mínimo de testes (`comum::leitor_dxf`).
//!
//! Ouro em `tests/dados/dxf/`; regravar com `REGRAVAR_OURO=1 cargo test -p fabricacao --test dxf`.

mod comum;

use std::collections::BTreeSet;
use std::path::PathBuf;

use comum::leitor_dxf::{Dxf, ler};
use fabricacao::para_testes::{dxf_da_peca, gerar_dxf};
use fabricacao::perfil::{
    ArquivoPor, Canto, FerramentaRasgo, LadoDaPeca, MomentoDaUsinagem, OrigemPeca, SobraSaiEm,
    validar_nome_de_camada,
};
use fabricacao::{
    BordaInclinada, ErroExportacao, FitaDaBorda, FitasDaPeca, Nivel, PecaFabricacao, Perfil,
    exportar, perfis_de_fabrica, sha256_hex, usinagem_em_coordenadas_de_corte, verificar,
};
use modelo::{
    Borda, Face, Id, Material, Medida, OrigemUsinagem, Ponto2, Projeto, Usinagem, Uuid, Veio,
};

const DATA: &str = "2026-12-04";

fn mm(v: f64) -> Medida {
    comum::mm(v)
}

fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn fita(espessura: f64) -> FitaDaBorda {
    FitaDaBorda {
        material: id::<Material>(9),
        espessura: mm(espessura),
        largura: mm(22.0),
        descontada: mm(espessura),
    }
}

fn furo(face: Face, x: f64, y: f64, d: f64, p: f64) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(p),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

/// Peça de corte a partir das medidas finais, das fitas e das usinagens do projeto (medida
/// final), levadas para coordenadas de corte pela mesma função que o motor usa.
fn peca(
    numero: &str,
    (comp, larg): (f64, f64),
    fitas: FitasDaPeca,
    sobra: f64,
    usinagens: Vec<Usinagem>,
) -> PecaFabricacao {
    let (dl1, dl2) = (fitas.descontada(Borda::L1), fitas.descontada(Borda::L2));
    let (dc1, dc2) = (fitas.descontada(Borda::C1), fitas.descontada(Borda::C2));
    PecaFabricacao {
        numero: numero.to_owned(),
        chapa: id(1),
        movel: id(2),
        ambiente: id(3),
        codigo_ambiente: 1,
        numero_movel: 1,
        numero_na_peca: 1,
        nome_ambiente: "Cozinha".into(),
        nome_movel: "Balcão".into(),
        nome: "Peça".into(),
        nome_do_usuario: false,
        chave: None,
        material: id(4),
        espessura: mm(18.0),
        comprimento_final: mm(comp),
        largura_final: mm(larg),
        comprimento_corte: mm(comp) - dl1 - dl2 + mm(sobra),
        largura_corte: mm(larg) - dc1 - dc2 + mm(sobra),
        fitas,
        bordas_inclinadas: vec![],
        so_tem_chanfro: true,
        veio: Veio::Indiferente,
        usinagens: usinagens
            .iter()
            .map(|u| usinagem_em_coordenadas_de_corte(u, dl1, dc1))
            .collect(),
    }
}

fn so_em(borda: Borda, espessura: f64) -> FitasDaPeca {
    let mut f = FitasDaPeca::default();
    let f1 = Some(fita(espessura));
    match borda {
        Borda::C1 => f.c1 = f1,
        Borda::C2 => f.c2 = f1,
        Borda::L1 => f.l1 = f1,
        Borda::L2 => f.l2 = f1,
    }
    f
}

/// Perfil de máquina que usina tudo e aceita furo de borda.
fn perfil() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.usinagem.aceita_furo_de_borda = true;
    p.usinagem.faces_usinadas = Face::TODAS.to_vec();
    p
}

fn principal(p: &Perfil, peca: &PecaFabricacao) -> Dxf {
    ler(&dxf_da_peca(p, peca).expect("dxf").principal)
}

fn verso(p: &Perfil, peca: &PecaFabricacao) -> Dxf {
    ler(&dxf_da_peca(p, peca).expect("dxf").verso.expect("verso"))
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn centro(e: &comum::leitor_dxf::Entidade) -> (f64, f64) {
    (e.num(10), e.num(20))
}

fn circulos(d: &Dxf) -> Vec<(f64, f64)> {
    d.de_tipo("CIRCLE").into_iter().map(centro).collect()
}

#[test]
fn estrutura_r12_e_numeros_com_ponto() {
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        so_em(Borda::L1, 1.0),
        0.0,
        vec![furo(Face::Principal, 37.0, 37.0, 8.0, 12.0)],
    );
    let bytes = dxf_da_peca(&perfil(), &pc).expect("dxf").principal;
    let texto = String::from_utf8(bytes.clone()).expect("texto");
    assert!(texto.contains("$ACADVER\r\n  1\r\nAC1009\r\n"), "{texto}");
    assert!(texto.ends_with("  0\r\nEOF\r\n"));
    assert!(!texto.contains(',') && !texto.replace("\r\n", "\n").contains("\r "));
    let d = ler(&bytes);
    assert_eq!(d.versao, "AC1009");
    assert_eq!(d.extmin, (0.0, 0.0));
    assert_eq!(d.extmax, (599.0, 400.0));
    // Todo circulo e todo contorno estão numa camada da tabela, e cada camada é válida em R12.
    assert_eq!(d.camadas, ["CONTORNO", "FURO_D8_P12"]);
    for e in &d.entidades {
        assert!(d.camadas.contains(&e.camada), "{e:?}");
    }
    for c in &d.camadas {
        validar_nome_de_camada(c, fabricacao::perfil::VersaoDxf::R12).expect("camada R12");
    }
    let c = &d.de_tipo("CIRCLE")[0];
    assert!(perto(c.num(40), 4.0));
    // x = 37 menos 1 de fita em L1; y = 37 (sem fita em C1).
    assert_eq!(centro(c), (36.0, 37.0));
}

#[test]
fn todo_furo_cai_dentro_do_contorno() {
    let usinagens = vec![
        furo(Face::Principal, 37.0, 37.0, 8.0, 12.0),
        furo(Face::Principal, 563.0, 363.0, 8.0, 12.0),
        furo(Face::Verso, 100.0, 50.0, 5.0, 10.0),
        furo(Face::Verso, 500.0, 350.0, 5.0, 10.0),
    ];
    let mut f = so_em(Borda::L1, 2.0);
    f.c1 = Some(fita(2.0));
    f.l2 = Some(fita(1.0));
    let pc = peca("A-01-01", (600.0, 400.0), f, 0.0, usinagens);
    for lado in [LadoDaPeca::Largura, LadoDaPeca::Comprimento] {
        for canto in [
            Canto::InferiorEsquerdo,
            Canto::InferiorDireito,
            Canto::SuperiorEsquerdo,
            Canto::SuperiorDireito,
        ] {
            for eixo in [LadoDaPeca::Comprimento, LadoDaPeca::Largura] {
                let mut p = perfil();
                p.usinagem.virar_em_torno_de = lado;
                p.usinagem.origem.canto = canto;
                p.usinagem.origem.eixo_x = eixo;
                for d in [principal(&p, &pc), verso(&p, &pc)] {
                    let (x0, y0, x1, y1) = d.caixa("CONTORNO");
                    // A origem é sempre o canto: a caixa vai de 0 ao tamanho da peça.
                    assert_eq!((x0, y0), (0.0, 0.0), "{canto:?} {eixo:?}");
                    let esperado = if eixo == LadoDaPeca::Comprimento {
                        (597.0, 398.0)
                    } else {
                        (398.0, 597.0)
                    };
                    assert_eq!((x1, y1), esperado, "{canto:?} {eixo:?}");
                    for (cx, cy) in circulos(&d) {
                        assert!(
                            cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1,
                            "furo fora: {cx},{cy} em {canto:?} {eixo:?} {lado:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn fita_desloca_o_furo_nas_quatro_bordas() {
    // Furo a 37 mm da borda, na medida final, em cada borda; a fita de 2 mm só nela.
    let x_final = |b: Borda| match b {
        Borda::L1 => 37.0,
        Borda::L2 => 600.0 - 37.0,
        _ => 300.0,
    };
    let y_final = |b: Borda| match b {
        Borda::C1 => 37.0,
        Borda::C2 => 400.0 - 37.0,
        _ => 200.0,
    };
    for b in Borda::TODAS {
        let pc = peca(
            "A-01-01",
            (600.0, 400.0),
            so_em(b, 2.0),
            0.0,
            vec![furo(Face::Principal, x_final(b), y_final(b), 8.0, 12.0)],
        );
        let d = principal(&perfil(), &pc);
        let (_, _, comp, larg) = d.caixa("CONTORNO");
        let (cx, cy) = circulos(&d)[0];
        match b {
            Borda::L1 | Borda::L2 => {
                assert_eq!((comp, larg), (598.0, 400.0), "{b:?}");
                // A 37 mm da borda acabada = 35 mm da borda cortada (a fita come 2 mm).
                let dist = if b == Borda::L1 { cx } else { comp - cx };
                assert!(perto(dist, 35.0), "{b:?}: {dist}");
                assert!(perto(cy, 200.0));
            }
            Borda::C1 | Borda::C2 => {
                assert_eq!((comp, larg), (600.0, 398.0), "{b:?}");
                let dist = if b == Borda::C1 { cy } else { larg - cy };
                assert!(perto(dist, 35.0), "{b:?}: {dist}");
                assert!(perto(cx, 300.0));
            }
        }
    }
}

#[test]
fn furo_de_borda_desconta_a_fita_so_antes_da_fita() {
    // Furo de borda de 8 x 12 mm em cada borda, a fita de 2 mm só nela.
    for b in Borda::TODAS {
        let u = furo(b.face(), 100.0, 9.0, 8.0, 12.0);
        let pc = peca(
            "A-01-01",
            (600.0, 400.0),
            so_em(b, 2.0),
            0.0,
            vec![u.clone()],
        );
        let d = principal(&perfil(), &pc);
        let (_, _, comp, larg) = d.caixa("CONTORNO");
        // Antes da fita: profundidade 12 - 2 = 10, no nome da camada e no comprimento da linha.
        let linhas = d.de_tipo("LINE");
        assert_eq!(linhas.len(), 1, "{b:?}");
        let l = linhas[0];
        assert_eq!(l.camada, "FURO_BORDA_D8_P10", "{b:?}");
        let comprimento = (l.num(11) - l.num(10)).hypot(l.num(21) - l.num(20));
        assert!(perto(comprimento, 10.0), "{b:?}: {comprimento}");
        assert!(perto(l.num(30), 9.0) && perto(l.num(31), 9.0), "Z = altura");
        // Começa na borda cortada, perpendicular a ela, e termina onde a peça pronta termina.
        let (a, f) = ((l.num(10), l.num(20)), (l.num(11), l.num(21)));
        match b {
            Borda::C1 => assert_eq!((a, f), ((100.0, 0.0), (100.0, 10.0))),
            Borda::C2 => assert_eq!((a, f), ((100.0, larg), (100.0, larg - 10.0))),
            Borda::L1 => assert_eq!((a, f), ((0.0, 100.0), (10.0, 100.0))),
            Borda::L2 => assert_eq!((a, f), ((comp, 100.0), (comp - 10.0, 100.0))),
        }
        // O ponto de chegada é o da peça pronta: 12 mm da face acabada.
        let (fim_final, tam_final) = match b {
            Borda::C1 | Borda::C2 => (f.1, 400.0),
            _ => (f.0, 600.0),
        };
        let esperado = match b {
            Borda::C1 | Borda::L1 => 12.0 - 2.0,
            _ => tam_final - 12.0,
        };
        assert!(perto(fim_final, esperado), "{b:?}");

        // Depois da fita: medida final, profundidade 12 intacta.
        let mut p = perfil();
        p.usinagem.momento = MomentoDaUsinagem::DepoisDaFita;
        let d = principal(&p, &pc);
        assert_eq!(d.caixa("CONTORNO"), (0.0, 0.0, 600.0, 400.0), "{b:?}");
        let l = d.de_tipo("LINE")[0];
        assert_eq!(l.camada, "FURO_BORDA_D8_P12", "{b:?}");
        let comprimento = (l.num(11) - l.num(10)).hypot(l.num(21) - l.num(20));
        assert!(perto(comprimento, 12.0), "{b:?}");
    }
}

#[test]
fn furo_de_borda_em_borda_sem_fita_nao_muda() {
    // Fita só em C1; furo na L1 (sem fita): profundidade do projeto.
    let u = furo(Face::L1, 100.0, 9.0, 8.0, 12.0);
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        so_em(Borda::C1, 2.0),
        0.0,
        vec![u],
    );
    let d = principal(&perfil(), &pc);
    let l = d.de_tipo("LINE")[0];
    assert_eq!(l.camada, "FURO_BORDA_D8_P12");
    // A posição ao longo da L1 vem da fita de C1: 100 - 2.
    assert!(perto(l.num(20), 98.0));
    // Fita fina que não desconta: nada muda.
    let mut fina = so_em(Borda::L1, 0.45);
    fina.l1 = fina.l1.map(|f| FitaDaBorda {
        descontada: Medida::ZERO,
        ..f
    });
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        fina,
        0.0,
        vec![furo(Face::L1, 100.0, 9.0, 8.0, 12.0)],
    );
    assert_eq!(
        principal(&perfil(), &pc).de_tipo("LINE")[0].camada,
        "FURO_BORDA_D8_P12"
    );
}

#[test]
fn furo_de_borda_que_nao_alcanca_a_peca_cortada_fica_fora_e_o_resumo_avisa() {
    let pc = peca(
        "A-01-07",
        (600.0, 400.0),
        so_em(Borda::C1, 2.0),
        0.0,
        vec![furo(Face::C1, 100.0, 9.0, 8.0, 1.5)],
    );
    let d = dxf_da_peca(&perfil(), &pc).expect("dxf");
    assert!(ler(&d.principal).de_tipo("LINE").is_empty());
    assert!(
        d.observacoes.iter().any(|o| o.contains("não alcança")),
        "{:?}",
        d.observacoes
    );
}

#[test]
fn sobra_so_aumenta_a_profundidade_na_borda_l2_ou_c2() {
    // Sobra de 3 mm do lado de L2: o contorno tem 3 mm a mais; o furo termina no mesmo ponto.
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        so_em(Borda::L2, 2.0),
        3.0,
        vec![furo(Face::L2, 100.0, 9.0, 8.0, 12.0)],
    );
    let d = principal(&perfil(), &pc);
    let (_, _, comp, _) = d.caixa("CONTORNO");
    assert!(perto(comp, 601.0));
    let l = d.de_tipo("LINE")[0];
    // 12 - 2 (fita) + 3 (sobra) = 13 mm a partir da borda do DXF.
    assert_eq!(l.camada, "FURO_BORDA_D8_P13");
    assert!(perto(l.num(11), 601.0 - 13.0));
}

#[test]
fn verso_espelhado_conforme_o_perfil() {
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![
            furo(Face::Principal, 100.0, 50.0, 8.0, 12.0),
            furo(Face::Verso, 100.0, 50.0, 5.0, 10.0),
        ],
    );
    let mut p = perfil();
    // Página de livro (padrão): o comprimento se espelha.
    assert_eq!(p.usinagem.virar_em_torno_de, LadoDaPeca::Largura);
    let principal_ = principal(&p, &pc);
    assert_eq!(circulos(&principal_), [(100.0, 50.0)]);
    let v = verso(&p, &pc);
    assert_eq!(circulos(&v), [(500.0, 50.0)]);
    assert_eq!(v.da_camada("FURO_D5_P10").len(), 1);
    // O verso não leva o furo da face principal, nem a principal o do verso.
    assert!(principal_.da_camada("FURO_D5_P10").is_empty());
    assert!(v.da_camada("FURO_D8_P12").is_empty());
    // Em torno do comprimento: a largura se espelha.
    p.usinagem.virar_em_torno_de = LadoDaPeca::Comprimento;
    assert_eq!(circulos(&verso(&p, &pc)), [(100.0, 350.0)]);
    // Sem usinagem no verso não há arquivo de verso.
    let sem = peca(
        "A-01-02",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![],
    );
    assert!(dxf_da_peca(&p, &sem).expect("dxf").verso.is_none());
}

#[test]
fn origem_do_perfil_em_cada_canto() {
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Principal, 100.0, 50.0, 8.0, 12.0)],
    );
    let casos = [
        (
            Canto::InferiorEsquerdo,
            LadoDaPeca::Comprimento,
            (100.0, 50.0),
        ),
        (
            Canto::InferiorDireito,
            LadoDaPeca::Comprimento,
            (500.0, 50.0),
        ),
        (
            Canto::SuperiorEsquerdo,
            LadoDaPeca::Comprimento,
            (100.0, 350.0),
        ),
        (
            Canto::SuperiorDireito,
            LadoDaPeca::Comprimento,
            (500.0, 350.0),
        ),
        (Canto::InferiorEsquerdo, LadoDaPeca::Largura, (50.0, 100.0)),
        (Canto::SuperiorDireito, LadoDaPeca::Largura, (350.0, 500.0)),
    ];
    for (canto, eixo, esperado) in casos {
        let mut p = perfil();
        p.usinagem.origem.canto = canto;
        p.usinagem.origem.eixo_x = eixo;
        assert_eq!(
            circulos(&principal(&p, &pc)),
            [esperado],
            "{canto:?} {eixo:?}"
        );
    }
}

fn usinagens_variadas() -> Vec<Usinagem> {
    vec![
        Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(10.0), mm(100.0)),
            ate: Ponto2::novo(mm(590.0), mm(100.0)),
            largura: mm(6.0),
            profundidade: mm(8.0),
            origem: OrigemUsinagem::Receita,
        },
        Usinagem::Rebaixo {
            face: Face::Verso,
            contorno: vec![
                Ponto2::novo(mm(10.0), mm(10.0)),
                Ponto2::novo(mm(60.0), mm(10.0)),
                Ponto2::novo(mm(60.0), mm(40.0)),
                Ponto2::novo(mm(10.0), mm(40.0)),
            ],
            profundidade: mm(5.5),
            origem: OrigemUsinagem::Manual,
        },
        Usinagem::Recorte {
            contorno: vec![
                Ponto2::novo(mm(500.0), mm(300.0)),
                Ponto2::novo(mm(600.0), mm(300.0)),
                Ponto2::novo(mm(600.0), mm(400.0)),
            ],
            origem: OrigemUsinagem::Manual,
            fita: None,
        },
        furo(Face::Principal, 100.0, 200.0, 35.0, 12.5),
    ]
}

#[test]
fn rasgo_serra_linha_e_fresa_retangulo_rebaixo_e_recorte_poligonos() {
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        usinagens_variadas(),
    );
    let mut p = perfil();
    p.usinagem.rasgo = FerramentaRasgo::Fresa;
    let d = principal(&p, &pc);
    let rasgo = d.da_camada("RASGO_L6_P8");
    assert_eq!(rasgo.len(), 1);
    assert!(rasgo[0].fechada);
    assert_eq!(
        rasgo[0].vertices,
        [(10.0, 103.0), (590.0, 103.0), (590.0, 97.0), (10.0, 97.0)]
    );
    let recorte = d.da_camada("RECORTE");
    assert_eq!(recorte.len(), 1);
    assert!(recorte[0].fechada && recorte[0].vertices.len() == 3);
    assert!(d.da_camada("REBAIXO_P5_5").is_empty(), "rebaixo é do verso");
    assert_eq!(d.da_camada("FURO_D35_P12_5").len(), 1);

    p.usinagem.rasgo = FerramentaRasgo::Serra;
    let d = principal(&p, &pc);
    let linha = d.de_tipo("LINE");
    assert_eq!(linha.len(), 1);
    assert_eq!(linha[0].camada, "RASGO_L6_P8");
    assert_eq!(
        (
            linha[0].num(10),
            linha[0].num(20),
            linha[0].num(11),
            linha[0].num(21)
        ),
        (10.0, 100.0, 590.0, 100.0)
    );

    // O verso leva o rebaixo, espelhado, e nem o recorte nem o rasgo da face principal.
    let v = verso(&p, &pc);
    let rebaixo = v.da_camada("REBAIXO_P5_5");
    assert_eq!(rebaixo.len(), 1);
    assert_eq!(
        rebaixo[0].vertices,
        [(590.0, 10.0), (540.0, 10.0), (540.0, 40.0), (590.0, 40.0)]
    );
    assert!(v.da_camada("RECORTE").is_empty() && v.da_camada("RASGO_L6_P8").is_empty());
    assert_eq!(v.da_camada("CONTORNO").len(), 1);
}

#[test]
fn nomes_de_camada_seguem_o_perfil_com_variaveis() {
    let pc = peca("A-01-01", (600.0, 400.0), so_em(Borda::C1, 1.0), 0.0, {
        let mut u = usinagens_variadas();
        u.push(furo(Face::C1, 50.0, 9.0, 8.0, 12.0));
        u
    });
    let mut p = perfil();
    p.usinagem.rasgo = FerramentaRasgo::Fresa;
    p.usinagem.camadas.furo_face = "F_{face}_{diametro}_{passante}".into();
    p.usinagem.camadas.furo_borda = "B_{face}_{diametro}_{profundidade}".into();
    p.usinagem.camadas.rasgo = "R_{ferramenta}_{largura}_{profundidade}".into();
    p.usinagem.camadas.recorte = "CORTE".into();
    p.usinagem.camadas.contorno = "PECA_{face}".into();
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    let d = principal(&p, &pc);
    assert_eq!(
        d.camadas,
        [
            "B_C1_8_11",
            "CORTE",
            "F_PRINCIPAL_35_CEGO",
            "PECA_PRINCIPAL",
            "R_FRESA_6_8"
        ]
    );
    assert_eq!(verso(&p, &pc).camadas, ["PECA_VERSO", "REBAIXO_P5_5"]);
    // Nome inválido para o valor é erro, não camada gravada errada.
    p.usinagem.camadas.furo_face = "furo_{diametro}".into();
    let e = dxf_da_peca(&p, &pc).expect_err("minúscula em R12");
    assert!(e.contains("furo_"), "{e}");
}

#[test]
fn furo_de_borda_recusado_pela_maquina_vira_furo_de_bancada() {
    let pc = peca(
        "A-01-04",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![
            furo(Face::C2, 50.0, 9.0, 8.0, 12.0),
            furo(Face::Principal, 50.0, 50.0, 8.0, 12.0),
        ],
    );
    let mut p = perfil();
    p.usinagem.aceita_furo_de_borda = false;
    let d = dxf_da_peca(&p, &pc).expect("dxf");
    let lido = ler(&d.principal);
    assert!(lido.de_tipo("LINE").is_empty() && lido.de_tipo("CIRCLE").len() == 1);
    assert!(
        d.observacoes
            .iter()
            .any(|o| o.starts_with("furo de bancada: 1"))
    );
    let saida = gerar_dxf(&p, &[pc]).expect("gerar");
    assert!(
        saida
            .linhas
            .iter()
            .any(|l| l.contains("A-01-04") && l.contains("furo de bancada")),
        "{:?}",
        saida.linhas
    );
    // Face que a máquina não usina também fica de fora (usinagem de bancada).
    let mut so_verso = perfil();
    so_verso.usinagem.faces_usinadas = vec![Face::Verso];
    let pc = peca(
        "A-01-05",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Principal, 50.0, 50.0, 8.0, 12.0)],
    );
    let d = dxf_da_peca(&so_verso, &pc).expect("dxf");
    assert!(ler(&d.principal).de_tipo("CIRCLE").is_empty());
    assert!(
        d.observacoes
            .iter()
            .any(|o| o.starts_with("usinagem de bancada"))
    );
}

#[test]
fn r2000_ainda_nao_e_suportado() {
    let mut p = perfil();
    p.usinagem.versao_dxf = fabricacao::perfil::VersaoDxf::R2000;
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![],
    );
    assert!(
        dxf_da_peca(&p, &pc)
            .expect_err("R2000")
            .contains("R2000 ainda não suportado")
    );
    let e = comum::exemplo();
    let Err(ErroExportacao::PerfilInvalido(erros)) =
        exportar(&e.projeto, &p, DATA, &BTreeSet::new())
    else {
        panic!("devia recusar o perfil");
    };
    assert!(
        erros
            .iter()
            .any(|e| e.mensagem.contains("R2000 ainda não suportado"))
    );
}

#[test]
fn determinismo_dos_bytes() {
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        so_em(Borda::L1, 1.0),
        0.0,
        usinagens_variadas(),
    );
    let a = dxf_da_peca(&perfil(), &pc).expect("a");
    let b = dxf_da_peca(&perfil(), &pc).expect("b");
    assert_eq!(a, b);
}

#[test]
fn exportacao_gera_um_arquivo_por_peca_diferente_e_entra_no_resumo() {
    let e = comum::exemplo();
    let padrao = perfis_de_fabrica().remove(2);
    let x = exportar(&e.projeto, &padrao, DATA, &BTreeSet::new()).expect("exporta");
    assert!(x.geradas.dxf);
    let dxfs: Vec<&str> = x
        .arquivos
        .keys()
        .map(String::as_str)
        .filter(|k| k.starts_with("dxf/"))
        .collect();
    // Padrão `arquivo_por = peca`: 10 peças, 10 arquivos (as duas prateleiras iguais têm um
    // cada, para o código de barras da etiqueta achar o programa).
    assert_eq!(dxfs.len(), 10, "{dxfs:?}");
    assert!(dxfs.contains(&"dxf/A-01-04.dxf") && dxfs.contains(&"dxf/A-01-05.dxf"));
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("resumo");
    assert!(resumo.contains("DXF: 10 arquivo(s)"), "{resumo}");
    assert!(!resumo.contains("o arquivo vale também"), "{resumo}");
    for nome in &dxfs {
        let linha = format!("{}  {nome}", sha256_hex(&x.arquivos[*nome]));
        assert!(resumo.contains(&linha), "{nome} fora do resumo");
        ler(&x.arquivos[*nome]);
    }
    // Sem o DXF ligado (perfil 1), nada de dxf/.
    let so_lista = exportar(
        &e.projeto,
        &perfis_de_fabrica().remove(0),
        DATA,
        &BTreeSet::new(),
    )
    .expect("exporta");
    assert!(so_lista.arquivos.keys().all(|k| !k.starts_with("dxf/")));
    assert!(!so_lista.geradas.dxf);
    // Mesma entrada, mesmos bytes.
    let y = exportar(&e.projeto, &padrao, DATA, &BTreeSet::new()).expect("exporta");
    assert_eq!(x.arquivos, y.arquivos);
    // Furo da lateral esquerda (fita C1 de 1 mm): (37, 37) final => (37, 36) no corte.
    let lateral = ler(&x.arquivos["dxf/A-01-01.dxf"]);
    assert_eq!(circulos(&lateral), [(37.0, 36.0)]);
    assert_eq!(lateral.caixa("CONTORNO"), (0.0, 0.0, 720.0, 559.0));
}

#[test]
fn arquivo_por_grupo_junta_pecas_iguais_da_lista() {
    let e = comum::exemplo();
    let mut p = perfis_de_fabrica().remove(2);
    p.usinagem.arquivo_por = ArquivoPor::Grupo;
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exporta");
    let dxfs: Vec<&str> = x
        .arquivos
        .keys()
        .map(String::as_str)
        .filter(|k| k.starts_with("dxf/"))
        .collect();
    // 10 peças, duas prateleiras iguais num arquivo só (o da primeira).
    assert_eq!(dxfs.len(), 9, "{dxfs:?}");
    assert!(dxfs.contains(&"dxf/A-01-04.dxf") && !dxfs.contains(&"dxf/A-01-05.dxf"));
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("resumo");
    assert!(resumo.contains("DXF: 9 arquivo(s)"), "{resumo}");
    assert!(
        resumo.contains("- A-01-04: o arquivo vale também para A-01-05"),
        "{resumo}"
    );
}

#[test]
fn sobra_sai_em_decide_de_que_lado_a_peca_pronta_fica_no_contorno() {
    // 600 x 400 final, sobra de 3 mm em cada dimensão, fita só em L1 (2 mm): o contorno do corte
    // tem 601 x 403 em qualquer modo; muda onde a peça pronta (e o furo) está dentro dele.
    let furos = vec![
        furo(Face::Principal, 100.0, 100.0, 8.0, 12.0),
        furo(Face::L1, 50.0, 9.0, 8.0, 12.0),
        furo(Face::L2, 60.0, 9.0, 8.0, 12.0),
    ];
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        so_em(Borda::L1, 2.0),
        3.0,
        furos.clone(),
    );
    let com = |modo: SobraSaiEm, pc: &PecaFabricacao, comp: f64| {
        let mut p = perfil();
        p.usinagem.camadas.furo_borda = "B_{face}_{profundidade}".into();
        p.medidas.sobra_sai_em = modo;
        assert!(p.validar().is_empty(), "{:?}", p.validar());
        let d = principal(&p, pc);
        assert_eq!(d.caixa("CONTORNO"), (0.0, 0.0, comp, 403.0), "{modo:?}");
        let mut camadas: Vec<String> = d.de_tipo("LINE").iter().map(|l| l.camada.clone()).collect();
        camadas.sort();
        (circulos(&d), camadas)
    };
    // Padrão: toda a sobra em L2 e C2 (o furo de face fica onde estaria sem sobra).
    assert_eq!(perfil().medidas.sobra_sai_em, SobraSaiEm::BordasL2C2);
    let (c, linhas) = com(SobraSaiEm::BordasL2C2, &pc, 601.0);
    assert_eq!(c, [(98.0, 100.0)]);
    // L1: 12 - 2; L2: 12 + 3 (sobra) sem fita.
    assert_eq!(linhas, ["B_L1_10", "B_L2_15"]);
    // Com fita: a sobra de L fica em L1 (só ela tem fita); C não tem fita: C2.
    let (c, linhas) = com(SobraSaiEm::BordasComFita, &pc, 601.0);
    assert_eq!(c, [(101.0, 100.0)]);
    assert_eq!(linhas, ["B_L1_13", "B_L2_12"]);
    // Dividida: metade de cada lado, nas duas dimensões.
    let (c, linhas) = com(SobraSaiEm::Dividida, &pc, 601.0);
    assert_eq!(c, [(99.5, 101.5)]);
    assert_eq!(linhas, ["B_L1_11_5", "B_L2_13_5"]);
    // Fita nas duas bordas de L: metade em cada uma também em `bordas_com_fita`.
    let mut f = so_em(Borda::L1, 2.0);
    f.l2 = Some(fita(2.0));
    let pc2 = peca("A-01-01", (600.0, 400.0), f, 3.0, furos);
    // (o contorno tem 599: 600 - 2 - 2 + 3).
    let (c, _) = com(SobraSaiEm::BordasComFita, &pc2, 599.0);
    assert_eq!(c, [(99.5, 100.0)]);
}

#[test]
fn contorno_no_verso_desligado_deixa_so_as_usinagens_do_verso() {
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Verso, 100.0, 100.0, 8.0, 12.0)],
    );
    let ligado = verso(&perfil(), &pc);
    assert_eq!(
        ligado.de_tipo("POLYLINE").len() + ligado.de_tipo("LWPOLYLINE").len(),
        1
    );
    let mut p = perfil();
    p.usinagem.contorno_no_verso = false;
    let d = verso(&p, &pc);
    assert!(
        !d.camadas.iter().any(|c| c == "CONTORNO"),
        "{:?}",
        d.camadas
    );
    assert_eq!(d.de_tipo("CIRCLE").len(), 1);
    // Sem usinagem no verso não há arquivo do verso, com ou sem contorno.
    let sem = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![],
    );
    assert!(dxf_da_peca(&p, &sem).expect("dxf").verso.is_none());
    assert!(dxf_da_peca(&perfil(), &sem).expect("dxf").verso.is_none());
    // O principal sempre leva o contorno.
    assert!(principal(&p, &pc).camadas.iter().any(|c| c == "CONTORNO"));
}

#[test]
fn variavel_altura_e_variaveis_que_nao_se_aplicam() {
    // {altura}: altura do eixo do furo de borda, contada do verso (9 mm aqui).
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        so_em(Borda::C1, 1.0),
        0.0,
        vec![furo(Face::C1, 50.0, 9.0, 8.0, 12.0)],
    );
    let mut p = perfil();
    p.usinagem.camadas.furo_borda = "B_{altura}_{diametro}".into();
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    assert_eq!(principal(&p, &pc).de_tipo("LINE")[0].camada, "B_9_8");
    // Contorno e recorte: profundidade = espessura (18) e passante.
    p.usinagem.camadas.contorno = "C_{profundidade}_{passante}_{ferramenta}".into();
    p.usinagem.camadas.recorte = "R_{profundidade}_{passante}".into();
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    assert!(
        principal(&p, &pc)
            .camadas
            .contains(&"C_18_PASSANTE_FRESA".to_owned())
    );
    // Variável que a operação não preenche é erro do perfil, no campo certo.
    let casos = [
        ("furo_face", "F_{altura}"),
        ("furo_escareado", "E_{altura}"),
        ("rasgo", "R_{diametro}"),
        ("rebaixo", "R_{largura}"),
        ("recorte", "R_{diametro}"),
        ("contorno", "C_{diametro}"),
        ("contorno", "C_{largura}"),
        ("contorno", "C_{altura}"),
    ];
    for (campo, modelo) in casos {
        let mut p = perfil();
        let c = &mut p.usinagem.camadas;
        match campo {
            "furo_face" => c.furo_face = modelo.into(),
            "furo_escareado" => c.furo_escareado = modelo.into(),
            "rasgo" => c.rasgo = modelo.into(),
            "rebaixo" => c.rebaixo = modelo.into(),
            "recorte" => c.recorte = modelo.into(),
            _ => c.contorno = modelo.into(),
        }
        let erros = p.validar();
        let caminho = format!("usinagem.camadas.{campo}");
        assert!(
            erros
                .iter()
                .any(|e| e.campo == caminho && e.mensagem.contains("não existe nessa operação")),
            "{campo} {modelo}: {erros:?}"
        );
    }
}

#[test]
fn camada_invalida_para_o_valor_falha_so_o_dxf() {
    // Sem validar o perfil (o `exportar` sempre valida, então este caminho é a última defesa):
    // o escritor devolve o erro, nunca camada errada gravada. Quem chama (`exportar`) trata como
    // falha só do DXF: lista e orçamento saem e o resumo diz o motivo.
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Principal, 37.0, 37.0, 8.0, 12.0)],
    );
    let mut p = perfil();
    p.usinagem.camadas.furo_face = "furo_{diametro}".into();
    let erro = gerar_dxf(&p, &[pc]).expect_err("minúscula em R12");
    assert!(erro.contains("A-01-01") && erro.contains("furo_"), "{erro}");
}

fn conferir_com_o_ouro(nome: &str, bytes: &[u8]) {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("dados")
        .join("dxf")
        .join(nome);
    if std::env::var_os("REGRAVAR_OURO").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(caminho.parent().expect("pasta")).expect("criar pasta");
        std::fs::write(&caminho, bytes).expect("regravar ouro");
        return;
    }
    let ouro = std::fs::read(&caminho).unwrap_or_else(|e| panic!("sem ouro {nome}: {e}"));
    assert!(
        ouro == bytes,
        "{nome} difere do ouro.\n--- ouro ---\n{}\n--- gerado ---\n{}",
        String::from_utf8_lossy(&ouro),
        String::from_utf8_lossy(bytes)
    );
}

#[test]
fn ouro_do_exemplo_e_da_peca_completa() {
    let e = comum::exemplo();
    let padrao = perfis_de_fabrica().remove(2);
    let x = exportar(&e.projeto, &padrao, DATA, &BTreeSet::new()).expect("exporta");
    // Lateral esquerda (fita em C1, furo na face principal) e porta (fita nas quatro bordas).
    conferir_com_o_ouro("A-01-01.dxf", &x.arquivos["dxf/A-01-01.dxf"]);
    conferir_com_o_ouro("A-02-02.dxf", &x.arquivos["dxf/A-02-02.dxf"]);

    // Peça sintética com tudo: rasgo, rebaixo no verso, recorte e furos de face e de borda.
    let mut f = so_em(Borda::L1, 2.0);
    f.c1 = Some(fita(1.0));
    let mut u = usinagens_variadas();
    u.push(furo(Face::Verso, 150.0, 80.0, 8.0, 12.0));
    u.push(furo(Face::L1, 80.0, 9.0, 8.0, 30.0));
    u.push(furo(Face::C1, 300.0, 9.0, 5.0, 20.0));
    let pc = peca("A-09-01", (600.0, 400.0), f, 0.0, u);
    let mut p = perfil();
    p.usinagem.rasgo = FerramentaRasgo::Fresa;
    let d = dxf_da_peca(&p, &pc).expect("dxf");
    conferir_com_o_ouro("sintetica.dxf", &d.principal);
    conferir_com_o_ouro("sintetica_verso.dxf", &d.verso.expect("verso"));
}

// ---------------------------------------------------------------------------------------------
// Testes de VALOR, com as coordenadas esperadas calculadas à mão (nunca pela função testada).
// ---------------------------------------------------------------------------------------------

fn extremos(l: &comum::leitor_dxf::Entidade) -> ((f64, f64, f64), (f64, f64, f64)) {
    (
        (l.num(10), l.num(20), l.num(30)),
        (l.num(11), l.num(21), l.num(31)),
    )
}

/// Fitas de 2 mm em L1 e de 1 mm em C1; L2 e C2 sem fita: corte 598 x 399.
fn fitas_l1_2_c1_1() -> FitasDaPeca {
    let mut f = so_em(Borda::L1, 2.0);
    f.c1 = Some(fita(1.0));
    f
}

fn depois_da_fita() -> Perfil {
    let mut p = perfil();
    p.usinagem.momento = MomentoDaUsinagem::DepoisDaFita;
    p
}

#[test]
fn depois_da_fita_o_furo_de_face_volta_para_a_posicao_do_projeto() {
    // Projeto (medida final): furo em (37, 41); corte = (35, 40) porque L1 tem 2 mm e C1 1 mm.
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        fitas_l1_2_c1_1(),
        0.0,
        vec![
            furo(Face::Principal, 37.0, 41.0, 8.0, 12.0),
            furo(Face::Verso, 100.0, 50.0, 5.0, 10.0),
        ],
    );
    // A conta do teste: o motor guardou (35, 40) e o DXF depois da fita soma (2, 1) de volta.
    assert_eq!(
        pc.usinagens[0],
        furo(Face::Principal, 35.0, 40.0, 8.0, 12.0)
    );
    let d = principal(&depois_da_fita(), &pc);
    assert_eq!(d.caixa("CONTORNO"), (0.0, 0.0, 600.0, 400.0));
    assert_eq!(circulos(&d), [(37.0, 41.0)]);
    // Antes da fita o mesmo furo fica em (35, 40) numa peça de 598 x 399.
    let a = principal(&perfil(), &pc);
    assert_eq!(a.caixa("CONTORNO"), (0.0, 0.0, 598.0, 399.0));
    assert_eq!(circulos(&a), [(35.0, 40.0)]);
    // Verso depois da fita, virando em torno da largura: x' = 600 - 100 = 500, y = 50.
    assert_eq!(circulos(&verso(&depois_da_fita(), &pc)), [(500.0, 50.0)]);
    // Verso antes da fita: (100, 50) final = (98, 49) de corte; x' = 598 - 98 = 500, y = 49.
    assert_eq!(circulos(&verso(&perfil(), &pc)), [(500.0, 49.0)]);
}

#[test]
fn depois_da_fita_furo_de_borda_nas_quatro_bordas() {
    // Furos de 8 x 12 mm; ao longo da borda: x = 250 (C1, C2) e y = 100 (L1, L2), medida final.
    let casos = [
        (Face::C1, 250.0, ((250.0, 0.0), (250.0, 12.0))),
        (Face::C2, 250.0, ((250.0, 400.0), (250.0, 388.0))),
        (Face::L1, 100.0, ((0.0, 100.0), (12.0, 100.0))),
        (Face::L2, 100.0, ((600.0, 100.0), (588.0, 100.0))),
    ];
    for (face, ao_longo, ((x0, y0), (x1, y1))) in casos {
        let pc = peca(
            "A-01-01",
            (600.0, 400.0),
            fitas_l1_2_c1_1(),
            0.0,
            vec![furo(face, ao_longo, 9.0, 8.0, 12.0)],
        );
        let d = principal(&depois_da_fita(), &pc);
        let l = d.de_tipo("LINE");
        assert_eq!(l.len(), 1, "{face:?}");
        assert_eq!(l[0].camada, "FURO_BORDA_D8_P12", "{face:?}");
        assert_eq!(
            extremos(l[0]),
            ((x0, y0, 9.0), (x1, y1, 9.0)),
            "{face:?} depois da fita"
        );
    }
    // Antes da fita (corte 598 x 399), o mesmo projeto: o ponto ao longo da borda perde a fita
    // de L1 (C1, C2) ou a de C1 (L1, L2) e o fundo cai onde a peça pronta o põe.
    let casos = [
        // C1: fita de 1 mm desconta da profundidade (12 - 1 = 11): fundo em y = 11.
        (
            Face::C1,
            250.0,
            "FURO_BORDA_D8_P11",
            ((248.0, 0.0), (248.0, 11.0)),
        ),
        // C2 sem fita: o fundo fica a 12 da face acabada (y final 388 = y de corte 387) e o
        // contorno vai até y = 399: a linha tem 12.
        (
            Face::C2,
            250.0,
            "FURO_BORDA_D8_P12",
            ((248.0, 399.0), (248.0, 387.0)),
        ),
        // L1: fita de 2 mm: P10, fundo em x = 10.
        (
            Face::L1,
            100.0,
            "FURO_BORDA_D8_P10",
            ((0.0, 99.0), (10.0, 99.0)),
        ),
        // L2 sem fita: fundo em x final 588 = x de corte 586; o contorno vai até x = 598.
        (
            Face::L2,
            100.0,
            "FURO_BORDA_D8_P12",
            ((598.0, 99.0), (586.0, 99.0)),
        ),
    ];
    for (face, ao_longo, camada, ((x0, y0), (x1, y1))) in casos {
        let pc = peca(
            "A-01-01",
            (600.0, 400.0),
            fitas_l1_2_c1_1(),
            0.0,
            vec![furo(face, ao_longo, 9.0, 8.0, 12.0)],
        );
        let d = principal(&perfil(), &pc);
        let l = d.de_tipo("LINE");
        assert_eq!(l[0].camada, camada, "{face:?}");
        assert_eq!(
            extremos(l[0]),
            ((x0, y0, 9.0), (x1, y1, 9.0)),
            "{face:?} antes da fita"
        );
    }
}

#[test]
fn rasgo_rebaixo_e_recorte_seguem_a_fita_nos_dois_momentos() {
    let projeto = vec![
        Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(10.0), mm(100.0)),
            ate: Ponto2::novo(mm(590.0), mm(100.0)),
            largura: mm(6.0),
            profundidade: mm(8.0),
            origem: OrigemUsinagem::Receita,
        },
        Usinagem::Rebaixo {
            face: Face::Principal,
            contorno: vec![
                Ponto2::novo(mm(10.0), mm(10.0)),
                Ponto2::novo(mm(60.0), mm(10.0)),
                Ponto2::novo(mm(60.0), mm(40.0)),
                Ponto2::novo(mm(10.0), mm(40.0)),
            ],
            profundidade: mm(5.0),
            origem: OrigemUsinagem::Manual,
        },
        Usinagem::Recorte {
            contorno: vec![
                Ponto2::novo(mm(500.0), mm(300.0)),
                Ponto2::novo(mm(590.0), mm(300.0)),
                Ponto2::novo(mm(590.0), mm(390.0)),
            ],
            origem: OrigemUsinagem::Manual,
            fita: None,
        },
    ];
    let pc = peca("A-01-01", (600.0, 400.0), fitas_l1_2_c1_1(), 0.0, projeto);
    // Depois da fita: tudo nas coordenadas do projeto.
    let d = principal(&depois_da_fita(), &pc);
    assert_eq!(
        d.da_camada("RASGO_L6_P8")[0].vertices,
        [(10.0, 103.0), (590.0, 103.0), (590.0, 97.0), (10.0, 97.0)]
    );
    assert_eq!(
        d.da_camada("REBAIXO_P5")[0].vertices,
        [(10.0, 10.0), (60.0, 10.0), (60.0, 40.0), (10.0, 40.0)]
    );
    assert_eq!(
        d.da_camada("RECORTE")[0].vertices,
        [(500.0, 300.0), (590.0, 300.0), (590.0, 390.0)]
    );
    // Antes da fita: menos 2 em x e menos 1 em y.
    let a = principal(&perfil(), &pc);
    assert_eq!(
        a.da_camada("RASGO_L6_P8")[0].vertices,
        [(8.0, 102.0), (588.0, 102.0), (588.0, 96.0), (8.0, 96.0)]
    );
    assert_eq!(
        a.da_camada("REBAIXO_P5")[0].vertices,
        [(8.0, 9.0), (58.0, 9.0), (58.0, 39.0), (8.0, 39.0)]
    );
    assert_eq!(
        a.da_camada("RECORTE")[0].vertices,
        [(498.0, 299.0), (588.0, 299.0), (588.0, 389.0)]
    );
}

const CANTOS: [Canto; 4] = [
    Canto::InferiorEsquerdo,
    Canto::InferiorDireito,
    Canto::SuperiorEsquerdo,
    Canto::SuperiorDireito,
];

#[test]
fn origem_e_eixo_nos_oito_casos_com_valores_escritos_a_mao() {
    // Peça 600 x 400 sem fita, furo na face principal em (100, 50).
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Principal, 100.0, 50.0, 8.0, 12.0)],
    );
    // (canto, eixo X ao longo do comprimento, eixo X ao longo da largura)
    let tabela = [
        (CANTOS[0], (100.0, 50.0), (50.0, 100.0)),
        (CANTOS[1], (500.0, 50.0), (50.0, 500.0)),
        (CANTOS[2], (100.0, 350.0), (350.0, 100.0)),
        (CANTOS[3], (500.0, 350.0), (350.0, 500.0)),
    ];
    for (canto, comp, larg) in tabela {
        for (eixo, esperado) in [(LadoDaPeca::Comprimento, comp), (LadoDaPeca::Largura, larg)] {
            let mut p = perfil();
            p.usinagem.origem.canto = canto;
            p.usinagem.origem.eixo_x = eixo;
            assert_eq!(
                circulos(&principal(&p, &pc)),
                [esperado],
                "{canto:?} {eixo:?}"
            );
        }
    }
}

#[test]
fn verso_nas_dezesseis_combinacoes_com_valores_escritos_a_mao() {
    // Furo assimétrico no verso em (100, 50) numa peça 600 x 400 sem fita.
    //
    // Virando em torno da LARGURA o comprimento se espelha: (500, 50).
    // Virando em torno do COMPRIMENTO a largura se espelha: (100, 350).
    // Depois, a origem do perfil sobre esse ponto (distâncias a partir do canto).
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Verso, 100.0, 50.0, 5.0, 10.0)],
    );
    use LadoDaPeca::{Comprimento as C, Largura as L};
    // (virar em torno de, canto, eixo X, esperado)
    let tabela = [
        (L, CANTOS[0], C, (500.0, 50.0)),
        (L, CANTOS[0], L, (50.0, 500.0)),
        (L, CANTOS[1], C, (100.0, 50.0)),
        (L, CANTOS[1], L, (50.0, 100.0)),
        (L, CANTOS[2], C, (500.0, 350.0)),
        (L, CANTOS[2], L, (350.0, 500.0)),
        (L, CANTOS[3], C, (100.0, 350.0)),
        (L, CANTOS[3], L, (350.0, 100.0)),
        (C, CANTOS[0], C, (100.0, 350.0)),
        (C, CANTOS[0], L, (350.0, 100.0)),
        (C, CANTOS[1], C, (500.0, 350.0)),
        (C, CANTOS[1], L, (350.0, 500.0)),
        (C, CANTOS[2], C, (100.0, 50.0)),
        (C, CANTOS[2], L, (50.0, 100.0)),
        (C, CANTOS[3], C, (500.0, 50.0)),
        (C, CANTOS[3], L, (50.0, 500.0)),
    ];
    assert_eq!(tabela.len(), 16);
    for (virar, canto, eixo, esperado) in tabela {
        let mut p = perfil();
        p.usinagem.virar_em_torno_de = virar;
        p.usinagem.origem.canto = canto;
        p.usinagem.origem.eixo_x = eixo;
        assert_eq!(
            circulos(&verso(&p, &pc)),
            [esperado],
            "virar {virar:?}, {canto:?}, eixo {eixo:?}"
        );
    }
}

#[test]
fn furo_de_borda_com_canto_e_eixo_diferentes_do_padrao() {
    // Origem no canto superior direito; furos de 8 x 12 mm, sem fita, ao longo da borda em
    // x = 250 (C1, C2) e y = 100 (L1, L2). No quadro do corte (600 x 400) a linha vai da borda
    // até o fundo; depois x' = 600 - x e y' = 400 - y.
    let casos = [
        (
            Face::C1,
            LadoDaPeca::Comprimento,
            ((350.0, 400.0), (350.0, 388.0)),
        ),
        (
            Face::C2,
            LadoDaPeca::Comprimento,
            ((350.0, 0.0), (350.0, 12.0)),
        ),
        (
            Face::L1,
            LadoDaPeca::Comprimento,
            ((600.0, 300.0), (588.0, 300.0)),
        ),
        (
            Face::L2,
            LadoDaPeca::Comprimento,
            ((0.0, 300.0), (12.0, 300.0)),
        ),
        // Com o eixo X ao longo da largura, X e Y trocam.
        (
            Face::C1,
            LadoDaPeca::Largura,
            ((400.0, 350.0), (388.0, 350.0)),
        ),
        (Face::C2, LadoDaPeca::Largura, ((0.0, 350.0), (12.0, 350.0))),
        (
            Face::L1,
            LadoDaPeca::Largura,
            ((300.0, 600.0), (300.0, 588.0)),
        ),
        (Face::L2, LadoDaPeca::Largura, ((300.0, 0.0), (300.0, 12.0))),
    ];
    for (face, eixo, ((x0, y0), (x1, y1))) in casos {
        let ao_longo = if matches!(face, Face::C1 | Face::C2) {
            250.0
        } else {
            100.0
        };
        let pc = peca(
            "A-01-01",
            (600.0, 400.0),
            FitasDaPeca::default(),
            0.0,
            vec![furo(face, ao_longo, 9.0, 8.0, 12.0)],
        );
        let mut p = perfil();
        p.usinagem.origem.canto = Canto::SuperiorDireito;
        p.usinagem.origem.eixo_x = eixo;
        let d = principal(&p, &pc);
        let l = d.de_tipo("LINE");
        assert_eq!(
            extremos(l[0]),
            ((x0, y0, 9.0), (x1, y1, 9.0)),
            "{face:?} {eixo:?}"
        );
    }
}

#[test]
fn furo_escareado_vai_na_camada_propria_do_perfil_de_face_e_de_borda() {
    // O DXF não tem como marcar o escareado de outro jeito: camada própria (caso r3).
    let escareado = |face, x, y| match furo(face, x, y, 8.0, 12.0) {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            origem,
            ..
        } => Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            escareado: true,
            origem,
        },
        outra => outra,
    };
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![
            furo(Face::Principal, 100.0, 50.0, 8.0, 12.0),
            escareado(Face::Principal, 200.0, 50.0),
            escareado(Face::C2, 250.0, 9.0),
        ],
    );
    let d = principal(&perfil(), &pc);
    assert_eq!(d.da_camada("FURO_D8_P12").len(), 1);
    // Padrão de fábrica.
    assert_eq!(d.da_camada("ESCAREADO_D8_P12").len(), 2);
    // O perfil escolhe o nome.
    let mut p = perfil();
    p.usinagem.camadas.furo_escareado = "ESC_{diametro}".into();
    assert!(p.validar().is_empty(), "{:?}", p.validar());
    let d = principal(&p, &pc);
    assert_eq!(d.da_camada("ESC_8").len(), 2);
    assert_eq!(d.da_camada("FURO_D8_P12").len(), 1);
    // Variável desconhecida no modelo novo é erro de perfil, como nos outros.
    p.usinagem.camadas.furo_escareado = "ESC_{nada}".into();
    assert!(!p.validar().is_empty());
}

#[test]
fn recorte_que_passa_do_contorno_sai_recortado_r1() {
    // Peça 600 x 400 com fita de 2 mm em L1, L2 e C2: corte 596 x 398. O recorte do projeto
    // (500,300)-(600,300)-(600,400) vira (498,300), (598,300), (598,400) no quadro (L1 desloca
    // 2) e é recortado em x <= 596 e y <= 398: sobra o triângulo (498,300), (596,300), (596,398).
    let f = FitasDaPeca {
        l1: Some(fita(2.0)),
        l2: Some(fita(2.0)),
        c2: Some(fita(2.0)),
        ..Default::default()
    };
    let recorte = Usinagem::Recorte {
        contorno: vec![
            Ponto2::novo(mm(500.0), mm(300.0)),
            Ponto2::novo(mm(600.0), mm(300.0)),
            Ponto2::novo(mm(600.0), mm(400.0)),
        ],
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    let pc = peca("A-01-01", (600.0, 400.0), f, 0.0, vec![recorte]);
    let saida = dxf_da_peca(&perfil(), &pc).expect("dxf");
    let d = ler(&saida.principal);
    let r = d.da_camada("RECORTE");
    assert_eq!(r.len(), 1);
    assert_eq!(
        r[0].vertices,
        [(498.0, 300.0), (596.0, 300.0), (596.0, 398.0)]
    );
    assert!(
        saida
            .observacoes
            .iter()
            .any(|o| o.contains("recorte recortado")),
        "{:?}",
        saida.observacoes
    );
}

#[test]
fn rasgo_de_ponta_a_ponta_e_recortado_pelo_contorno_com_serra_e_com_fresa() {
    // Fita de 1 mm em L1 e L2: corte 598 x 400. Rasgo do projeto de 0 a 600: no quadro vai de
    // 1 a 601 e é preso em 0 e 598.
    let f = FitasDaPeca {
        l1: Some(fita(1.0)),
        l2: Some(fita(1.0)),
        ..Default::default()
    };
    let rasgo = Usinagem::Rasgo {
        face: Face::Principal,
        de: Ponto2::novo(mm(0.0), mm(100.0)),
        ate: Ponto2::novo(mm(600.0), mm(100.0)),
        largura: mm(6.0),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Receita,
    };
    let pc = peca("A-01-01", (600.0, 400.0), f, 0.0, vec![rasgo]);
    let mut p = perfil();
    p.usinagem.rasgo = FerramentaRasgo::Serra;
    let d = principal(&p, &pc);
    let linha = d.de_tipo("LINE");
    assert_eq!(linha.len(), 1);
    assert_eq!(
        (
            linha[0].num(10),
            linha[0].num(20),
            linha[0].num(11),
            linha[0].num(21)
        ),
        (0.0, 100.0, 598.0, 100.0)
    );
    p.usinagem.rasgo = FerramentaRasgo::Fresa;
    let d = principal(&p, &pc);
    let r = d.da_camada("RASGO_L6_P8");
    assert_eq!(r.len(), 1);
    assert_eq!(
        r[0].vertices,
        [(0.0, 103.0), (598.0, 103.0), (598.0, 97.0), (0.0, 97.0)]
    );
}

#[test]
fn rasgo_rente_a_borda_tem_a_lateral_da_fresa_recortada() {
    // Eixo a 2 mm da borda C1 com fresa de 6 mm: a lateral passaria 1 mm do contorno.
    let rasgo = Usinagem::Rasgo {
        face: Face::Principal,
        de: Ponto2::novo(mm(10.0), mm(2.0)),
        ate: Ponto2::novo(mm(590.0), mm(2.0)),
        largura: mm(6.0),
        profundidade: mm(8.0),
        origem: OrigemUsinagem::Manual,
    };
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![rasgo],
    );
    let mut p = perfil();
    p.usinagem.rasgo = FerramentaRasgo::Fresa;
    let d = principal(&p, &pc);
    let r = d.da_camada("RASGO_L6_P8");
    assert_eq!(r.len(), 1);
    assert_eq!(
        r[0].vertices,
        [(10.0, 5.0), (590.0, 5.0), (590.0, 0.0), (10.0, 0.0)]
    );
}

#[test]
fn escritor_nao_desenha_o_furo_fora_do_contorno_nem_o_que_some_no_recorte() {
    // Mutação M7: o escritor chamado direto (sem as travas) não desenha o furo que não cabe
    // no contorno, e a observação diz por quê; rasgo e rebaixo inteiros fora também somem.
    let f = so_em(Borda::L1, 2.0);
    let rebaixo = Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: vec![
            Ponto2::novo(mm(0.2), mm(100.0)),
            Ponto2::novo(mm(1.0), mm(100.0)),
            Ponto2::novo(mm(1.0), mm(150.0)),
        ],
        profundidade: mm(5.0),
        origem: OrigemUsinagem::Manual,
    };
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        f,
        0.0,
        vec![
            furo(Face::Principal, 10.0, 200.0, 35.0, 13.0),
            furo(Face::Principal, 100.0, 200.0, 8.0, 12.0),
            rebaixo,
        ],
    );
    let saida = dxf_da_peca(&perfil(), &pc).expect("dxf");
    let d = ler(&saida.principal);
    // Só o furo de Ø8 (centro em 100 - 0 = 100 no quadro: L1 não desloca antes da fita).
    assert_eq!(d.de_tipo("CIRCLE").len(), 1, "{:?}", d.camadas);
    assert!(!d.camadas.iter().any(|c| c.starts_with("FURO_D35")));
    assert!(!d.camadas.iter().any(|c| c.starts_with("REBAIXO")));
    assert!(
        saida
            .observacoes
            .iter()
            .any(|o| o.contains("sai do contorno de corte") && o.contains("fora do DXF")),
        "{:?}",
        saida.observacoes
    );
}

/// Rebaixo de contorno dado, na face principal, com profundidade 5,5 mm.
fn rebaixo_principal(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: pontos
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        profundidade: mm(5.5),
        origem: OrigemUsinagem::Manual,
    }
}

fn alivios(d: &Dxf) -> Vec<((f64, f64), f64)> {
    d.de_tipo("CIRCLE")
        .into_iter()
        .map(|e| (centro(e), e.num(40)))
        .collect()
}

#[test]
fn alivio_de_canto_pe_um_circulo_do_diametro_da_fresa_em_cada_canto_interno() {
    // Rebaixo retangular inteiro dentro do contorno: os 4 cantos são convexos para dentro dele.
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![rebaixo_principal(&[
            (100.0, 100.0),
            (200.0, 100.0),
            (200.0, 200.0),
            (100.0, 200.0),
        ])],
    );
    let mut p = perfil();
    p.usinagem.alivio_de_canto = Some(mm(3.0));
    let d = principal(&p, &pc);
    // CIRCLE grava o raio (código 40): o raio da fresa, 3 mm.
    let mut cantos = alivios(&d);
    cantos.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(
        cantos,
        vec![
            ((100.0, 100.0), 3.0),
            ((100.0, 200.0), 3.0),
            ((200.0, 100.0), 3.0),
            ((200.0, 200.0), 3.0),
        ]
    );
    // Os círculos seguem a camada do rebaixo, como qualquer outra usinagem dele.
    let do_rebaixo = d.da_camada("REBAIXO_P5_5");
    assert_eq!(do_rebaixo.len(), 5, "o rebaixo mais os 4 círculos");

    // Sem o alívio (padrão), nenhum círculo a mais.
    let sem = principal(&perfil(), &pc);
    assert!(alivios(&sem).is_empty());
}

#[test]
fn alivio_de_canto_nao_vai_para_canto_sobre_o_contorno_nem_para_canto_reentrante() {
    // Rebaixo encostado na borda esquerda (x = 0): os dois cantos da borda ficam abertos e não
    // ganham alívio; o canto de dentro sim.
    let encostado = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![rebaixo_principal(&[
            (0.0, 100.0),
            (50.0, 100.0),
            (50.0, 200.0),
            (0.0, 200.0),
        ])],
    );
    let mut p = perfil();
    p.usinagem.alivio_de_canto = Some(mm(3.0));
    let mut cantos = alivios(&principal(&p, &encostado));
    cantos.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(cantos, vec![((50.0, 100.0), 3.0), ((50.0, 200.0), 3.0)]);

    // Rebaixo em L: o canto reentrante (150, 150) não é canto de alívio; os outros 5 são.
    let em_l = peca(
        "A-01-02",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![rebaixo_principal(&[
            (100.0, 100.0),
            (300.0, 100.0),
            (300.0, 150.0),
            (150.0, 150.0),
            (150.0, 300.0),
            (100.0, 300.0),
        ])],
    );
    let cantos = alivios(&principal(&p, &em_l));
    assert_eq!(cantos.len(), 5);
    assert!(!cantos.iter().any(|(c, _)| *c == (150.0, 150.0)));
}

#[test]
fn alivio_de_canto_zero_e_erro_de_validacao() {
    let mut p = perfil();
    p.usinagem.alivio_de_canto = Some(Medida::ZERO);
    assert!(
        p.validar()
            .iter()
            .any(|e| e.campo == "usinagem.alivio_de_canto")
    );
    p.usinagem.alivio_de_canto = Some(mm(3.0));
    assert!(
        !p.validar()
            .iter()
            .any(|e| e.campo == "usinagem.alivio_de_canto")
    );
}

#[test]
fn alivio_de_canto_nao_depende_do_sentido_do_contorno() {
    // Mesmo rebaixo em L, descrito no sentido horário: os mesmos 5 cantos convexos.
    let anti = [
        (100.0, 100.0),
        (300.0, 100.0),
        (300.0, 150.0),
        (150.0, 150.0),
        (150.0, 300.0),
        (100.0, 300.0),
    ];
    let horario: Vec<(f64, f64)> = anti.iter().rev().copied().collect();
    let mut p = perfil();
    p.usinagem.alivio_de_canto = Some(mm(3.0));
    let pecas = |pontos: &[(f64, f64)]| {
        peca(
            "A-01-03",
            (600.0, 400.0),
            FitasDaPeca::default(),
            0.0,
            vec![rebaixo_principal(pontos)],
        )
    };
    let mut a = alivios(&principal(&p, &pecas(&anti)));
    let mut b = alivios(&principal(&p, &pecas(&horario)));
    a.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    b.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    assert_eq!(a.len(), 5);
    assert_eq!(a, b);
}

// ---- I3: fita da borda inclinada (canto diagonal) no DXF antes da fita ----

/// Peça de 600 x 400 com um recorte cujas arestas internas levam fita. `desconto` é o que a fita
/// tira da medida de corte (ver `BordaInclinada::descontada`): a espessura, se o perfil desconta.
fn peca_com_recorte_de_fita(contorno: &[(f64, f64)], desconto: f64) -> PecaFabricacao {
    let recorte = Usinagem::Recorte {
        contorno: contorno
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: Some(id(9)),
    };
    let mut pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![recorte],
    );
    pc.bordas_inclinadas = vec![BordaInclinada {
        material: id(9),
        comprimento: mm(0.0),
        descontada: mm(desconto),
    }];
    pc
}

/// Mesma peça, sem a fita na borda inclinada (o recorte como ele é, sem `fita`).
fn peca_sem_fita(contorno: &[(f64, f64)]) -> PecaFabricacao {
    let recorte = Usinagem::Recorte {
        contorno: contorno
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    };
    peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![recorte],
    )
}

fn perfil_com(momento: MomentoDaUsinagem) -> Perfil {
    let mut p = perfil();
    p.usinagem.momento = momento;
    p
}

/// Os vértices do recorte no DXF principal, na ordem do contorno.
fn vertices_do_recorte(p: &Perfil, pc: &PecaFabricacao) -> Vec<(f64, f64)> {
    let d = ler(&dxf_da_peca(p, pc).expect("dxf").principal);
    let r = d.da_camada("RECORTE");
    assert_eq!(r.len(), 1, "um recorte no DXF");
    r[0].vertices.clone()
}

/// Distância de `p` à reta que passa por `a` e `b`.
fn distancia_a_reta(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / (dx * dx + dy * dy).sqrt()
}

/// Dois pontos iguais dentro de 1,5 µm (o DXF escreve 3 casas em mm, cada vértice arredondado).
fn mesmo_ponto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 0.0015 && (a.1 - b.1).abs() < 0.0015
}

fn quase(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.002
}

#[test]
fn canto_de_45_graus_com_fita_desloca_a_hipotenusa_a_espessura_para_dentro() {
    let tri = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
    let sem = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, 0.0));
    assert_eq!(sem, vec![(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
    for d in [1.0, 2.0] {
        let com = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, d));
        // Os catetos ficam sobre a borda da chapa, e a hipotenusa anda `d` para dentro da peça:
        // os vértices novos são onde ela corta os catetos estendidos.
        let r2 = d * 2f64.sqrt();
        let esperado = [(0.0, 0.0), (100.0 + r2, 0.0), (0.0, 100.0 + r2)];
        for (got, exp) in com.iter().zip(esperado) {
            assert!(mesmo_ponto(*got, exp), "d {d}: {got:?} != {exp:?}");
        }
        // Prova geométrica: a distância entre a aresta do DXF e a aresta final é a espessura.
        assert!(quase(distancia_a_reta(com[1], com[2], sem[1]), d), "d {d}");
        assert!(quase(distancia_a_reta(com[1], com[2], sem[2]), d), "d {d}");
    }
}

#[test]
fn canto_de_outro_angulo_com_fita_mantem_os_catetos_e_desloca_a_hipotenusa() {
    let tri = [(0.0, 0.0), (300.0, 0.0), (0.0, 350.0)];
    let sem = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, 0.0));
    for d in [1.0, 2.0] {
        let com = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, d));
        assert_eq!(com[0], sem[0], "o canto da origem não se mexe");
        assert!(quase(com[1].1, 0.0), "cateto sobre y = 0: {:?}", com[1]);
        assert!(quase(com[2].0, 0.0), "cateto sobre x = 0: {:?}", com[2]);
        assert!(quase(distancia_a_reta(com[1], com[2], sem[1]), d), "d {d}");
        assert!(quase(distancia_a_reta(com[1], com[2], sem[2]), d), "d {d}");
        assert!(
            com[1].0 > 300.0 && com[2].1 > 350.0,
            "anda para dentro: {com:?}"
        );
    }
}

/// Os quatro cantos da chapa: a ponta fica no canto, e os dois catetos estendidos (`c + d√2`)
/// são os vértices novos, sobre as bordas da chapa.
#[test]
fn canto_diagonal_nos_quatro_cantos_da_chapa() {
    let r2 = 2f64.sqrt();
    // (canto, ponta de um cateto, ponta do outro cateto); a hipotenusa liga as duas pontas.
    let cantos = [
        ((0.0, 0.0), (100.0, 0.0), (0.0, 100.0)),
        ((600.0, 0.0), (500.0, 0.0), (600.0, 100.0)),
        ((600.0, 400.0), (500.0, 400.0), (600.0, 300.0)),
        ((0.0, 400.0), (100.0, 400.0), (0.0, 300.0)),
    ];
    for (c, a, b) in cantos {
        let tri = [c, a, b];
        let sem = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, 0.0));
        let d = 1.0;
        let com = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, d));
        let unit = |de: (f64, f64), ate: (f64, f64)| {
            let (dx, dy) = (ate.0 - de.0, ate.1 - de.1);
            let n = (dx * dx + dy * dy).sqrt();
            (dx / n, dy / n)
        };
        let (ua, ub) = (unit(c, a), unit(c, b));
        let ext = 100.0 + d * r2;
        let exp_a = (c.0 + ua.0 * ext, c.1 + ua.1 * ext);
        let exp_b = (c.0 + ub.0 * ext, c.1 + ub.1 * ext);
        assert!(mesmo_ponto(com[0], c), "canto {c:?}: {:?}", com[0]);
        assert!(
            mesmo_ponto(com[1], exp_a),
            "canto {c:?}: {:?} != {exp_a:?}",
            com[1]
        );
        assert!(
            mesmo_ponto(com[2], exp_b),
            "canto {c:?}: {:?} != {exp_b:?}",
            com[2]
        );
        assert!(
            quase(distancia_a_reta(com[1], com[2], sem[1]), d),
            "canto {c:?}"
        );
        assert!(
            quase(distancia_a_reta(com[1], com[2], sem[2]), d),
            "canto {c:?}"
        );
    }
}

/// Retângulo de canto (200 x 150) com fita nas duas arestas internas, nos quatro cantos da
/// chapa. As arestas da borda da chapa ficam; as internas andam 1 mm para dentro da peça.
#[test]
fn retangulo_de_canto_com_fita_nas_arestas_internas_nos_quatro_cantos() {
    type Caso<'a> = (&'a [(f64, f64)], [(f64, f64); 4]);
    let casos: [Caso; 4] = [
        (
            &[(0.0, 0.0), (200.0, 0.0), (200.0, 150.0), (0.0, 150.0)],
            [(0.0, 0.0), (201.0, 0.0), (201.0, 151.0), (0.0, 151.0)],
        ),
        (
            &[(400.0, 0.0), (600.0, 0.0), (600.0, 150.0), (400.0, 150.0)],
            [(399.0, 0.0), (600.0, 0.0), (600.0, 151.0), (399.0, 151.0)],
        ),
        (
            &[
                (400.0, 250.0),
                (600.0, 250.0),
                (600.0, 400.0),
                (400.0, 400.0),
            ],
            [
                (399.0, 249.0),
                (600.0, 249.0),
                (600.0, 400.0),
                (399.0, 400.0),
            ],
        ),
        (
            &[(0.0, 250.0), (200.0, 250.0), (200.0, 400.0), (0.0, 400.0)],
            [(0.0, 249.0), (201.0, 249.0), (201.0, 400.0), (0.0, 400.0)],
        ),
    ];
    for (contorno, esperado) in casos {
        let com = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(contorno, 1.0));
        for (got, exp) in com.iter().zip(esperado) {
            assert!(mesmo_ponto(*got, exp), "{contorno:?}: {got:?} != {exp:?}");
        }
    }
}

/// Contorno com um ponto colinear no meio da hipotenusa: as duas arestas que se encontram ali são
/// da mesma reta e se deslocam juntas. O vértice do meio vai para a reta deslocada, e o contorno
/// segue com quatro vértices.
#[test]
fn contorno_com_meio_colinear_desloca_as_duas_arestas_juntas() {
    // O ponto (50, 50) está no meio da hipotenusa: as duas arestas são da mesma reta.
    let tri = [(0.0, 0.0), (100.0, 0.0), (50.0, 50.0), (0.0, 100.0)];
    let com = vertices_do_recorte(&perfil(), &peca_com_recorte_de_fita(&tri, 1.0));
    let r2 = 2f64.sqrt();
    let esperado = [
        (0.0, 0.0),
        (100.0 + r2, 0.0),
        (50.0 + 1.0 / r2, 50.0 + 1.0 / r2),
        (0.0, 100.0 + r2),
    ];
    for (got, exp) in com.iter().zip(esperado) {
        assert!(mesmo_ponto(*got, exp), "{got:?} != {exp:?}");
    }
}

/// Contorno côncavo com uma fenda de 98 mm: as paredes da fenda andam 1 mm cada uma (a fenda
/// fica 2 mm mais estreita), e o desenho sai sem cruzar.
#[test]
fn recorte_concavo_com_fita_nas_paredes_da_fenda_desloca_as_paredes() {
    let u = [
        (0.0, 0.0),
        (300.0, 0.0),
        (300.0, 200.0),
        (200.0, 200.0),
        (200.0, 100.0),
        (100.0, 100.0),
        (100.0, 200.0),
        (0.0, 200.0),
    ];
    let recorte = |desconto: f64| {
        let mut pc = peca_com_recorte_de_fita(&u, desconto);
        pc.comprimento_final = mm(300.0);
        pc.largura_final = mm(200.0);
        pc.comprimento_corte = mm(300.0);
        pc.largura_corte = mm(200.0);
        pc
    };
    let com = vertices_do_recorte(&perfil(), &recorte(1.0));
    let esperado = [
        (0.0, 0.0),
        (300.0, 0.0),
        (300.0, 200.0),
        (199.0, 200.0),
        (199.0, 101.0),
        (101.0, 101.0),
        (101.0, 200.0),
        (0.0, 200.0),
    ];
    for (got, exp) in com.iter().zip(esperado) {
        assert!(mesmo_ponto(*got, exp), "{got:?} != {exp:?}");
    }
}

/// Fenda de 1 mm com fita de 2 mm: as paredes se cruzariam. O contorno sai como hoje (sem o
/// deslocamento) e a verificação `FB017` avisa para descontar no fornecedor.
#[test]
fn fita_mais_grossa_que_a_fenda_mantem_o_contorno_e_avisa() {
    let fenda = [
        (0.0, 0.0),
        (300.0, 0.0),
        (300.0, 200.0),
        (200.0, 200.0),
        (200.0, 100.0),
        (199.0, 100.0),
        (199.0, 200.0),
        (0.0, 200.0),
    ];
    let pc = peca_com_recorte_de_fita(&fenda, 2.0);
    let sem = vertices_do_recorte(&perfil(), &peca_sem_fita(&fenda));
    assert_eq!(vertices_do_recorte(&perfil(), &pc), sem);
    let avisos: Vec<_> = verificar(&Projeto::novo("Obra"), &perfil(), std::slice::from_ref(&pc))
        .into_iter()
        .filter(|v| v.codigo == "FB017")
        .collect();
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].nivel, Nivel::Aviso);
    assert!(
        avisos[0].mensagem.contains("descont"),
        "{}",
        avisos[0].mensagem
    );
    // Só com o DXF por chapa, o recorte sai do mesmo jeito: o aviso também vale.
    let mut so_chapas = perfil();
    so_chapas.identificacao.saidas.dxf = false;
    so_chapas.identificacao.saidas.chapas = true;
    let avisa = verificar(&Projeto::novo("Obra"), &so_chapas, &[pc])
        .iter()
        .any(|v| v.codigo == "FB017");
    assert!(avisa, "FB017 com o DXF por chapa");
}

/// Sem desconto (a fita de 0,45 mm não desconta) a saída é a de hoje, byte a byte: o recorte
/// com fita e o recorte sem fita saem iguais, e nenhum FB017.
#[test]
fn fita_que_nao_desconta_sai_igual_ao_recorte_sem_fita() {
    let tri = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
    let com = peca_com_recorte_de_fita(&tri, 0.0);
    let sem = peca_sem_fita(&tri);
    let p = perfil();
    assert_eq!(
        dxf_da_peca(&p, &com).unwrap().principal,
        dxf_da_peca(&p, &sem).unwrap().principal
    );
    assert!(
        verificar(&Projeto::novo("Obra"), &p, std::slice::from_ref(&com))
            .iter()
            .all(|v| v.codigo != "FB017")
    );
}

/// FB019: a frase "o arquivo é o do primeiro número do grupo" só vale com o DXF por grupo
/// (`arquivo_por = Grupo`) e com as peças iguais juntas na lista. Sem o agrupamento, cada peça
/// tem o seu arquivo, e a frase seria falsa.
#[test]
fn fb019_so_diz_o_arquivo_do_grupo_com_o_agrupamento_ligado() {
    let mut p = perfil();
    p.identificacao.saidas.dxf = true;
    p.identificacao.saidas.chapas = true;
    p.plano.nesting = Some(fabricacao::perfil::ConfigNesting {
        diametro_da_fresa: Some(mm(6.0)),
        folga: Medida::ZERO,
    });
    p.usinagem.arquivo_por = ArquivoPor::Grupo;
    let pc = peca(
        "A-01-01",
        (600.0, 400.0),
        FitasDaPeca::default(),
        0.0,
        vec![furo(Face::Verso, 100.0, 50.0, 5.0, 10.0)],
    );
    let aviso_019 = |perfil: &Perfil| -> String {
        let fb: Vec<_> = verificar(&Projeto::novo("Obra"), perfil, std::slice::from_ref(&pc))
            .into_iter()
            .filter(|v| v.codigo == "FB019")
            .collect();
        assert_eq!(fb.len(), 1, "{fb:?}");
        fb[0].mensagem.clone()
    };
    let mut sem_agrupar = p.clone();
    sem_agrupar.lista.agrupar_iguais = false;
    let m = aviso_019(&sem_agrupar);
    assert!(!m.contains("primeiro número do grupo"), "{m}");
    assert!(m.contains("No DXF por peça elas estão em dxf/"), "{m}");
    let mut agrupado = p.clone();
    agrupado.lista.agrupar_iguais = true;
    let m = aviso_019(&agrupado);
    assert!(
        m.contains("(com o DXF por grupo, o arquivo é o do primeiro número do grupo)"),
        "{m}"
    );
    let mut por_peca = agrupado.clone();
    por_peca.usinagem.arquivo_por = ArquivoPor::Peca;
    assert!(!aviso_019(&por_peca).contains("primeiro número do grupo"));
}

/// MEN-2: "passa pela fita" é do recorte que já passava do contorno de corte. Com o desconto da
/// borda inclinada, um recorte que passa continua com a observação; sem passar, não aparece.
#[test]
fn observacao_de_passa_pela_fita_so_quando_o_recorte_ja_passava() {
    let passa = [(0.0, 0.0), (700.0, 0.0), (0.0, 100.0)];
    let obs = |pc: &PecaFabricacao| dxf_da_peca(&perfil(), pc).unwrap().observacoes;
    for pc in [peca_com_recorte_de_fita(&passa, 1.0), peca_sem_fita(&passa)] {
        let o = obs(&pc);
        assert!(o.iter().any(|t| t.contains("passa pela fita")), "{o:?}");
    }
    let dentro = [(0.0, 0.0), (300.0, 0.0), (0.0, 100.0)];
    let o = obs(&peca_com_recorte_de_fita(&dentro, 1.0));
    assert!(!o.iter().any(|t| t.contains("passa pela fita")), "{o:?}");
}

/// MEN-3: um vértice repetido no contorno (o último igual ao primeiro, ou dois pontos iguais
/// seguidos) não impede o desconto da fita. O DXF sai igual ao do contorno sem repetição, e não
/// há FB017.
#[test]
fn vertice_repetido_no_contorno_nao_impede_o_desconto_da_fita() {
    let limpo = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
    let fechado = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0), (0.0, 0.0)];
    let no_meio = [(0.0, 0.0), (100.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
    let p = perfil();
    let esperado = vertices_do_recorte(&p, &peca_com_recorte_de_fita(&limpo, 1.0));
    assert_ne!(
        esperado,
        vertices_do_recorte(&p, &peca_sem_fita(&limpo)),
        "o desconto move a hipotenusa"
    );
    // As observações também são as do contorno limpo (o triângulo inteiro dentro da peça não
    // passa pela fita, com ou sem o ponto repetido).
    let obs = |pc: &PecaFabricacao| dxf_da_peca(&p, pc).unwrap().observacoes;
    let obs_limpo = obs(&peca_com_recorte_de_fita(&limpo, 1.0));
    let obs_limpo_sem_fita = obs(&peca_sem_fita(&limpo));
    for contorno in [&fechado, &no_meio] {
        let pc = peca_com_recorte_de_fita(contorno, 1.0);
        assert_eq!(vertices_do_recorte(&p, &pc), esperado, "{contorno:?}");
        assert_eq!(obs(&pc), obs_limpo, "{contorno:?}");
        assert_eq!(
            obs(&peca_sem_fita(contorno)),
            obs_limpo_sem_fita,
            "{contorno:?}"
        );
        assert!(
            verificar(&Projeto::novo("Obra"), &p, std::slice::from_ref(&pc))
                .iter()
                .all(|v| v.codigo != "FB017"),
            "{contorno:?}"
        );
    }
}

/// Depois da fita o contorno já é o final: com o desconto, o DXF não muda nada.
#[test]
fn depois_da_fita_o_recorte_com_fita_nao_muda() {
    let tri = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
    let p = perfil_com(MomentoDaUsinagem::DepoisDaFita);
    assert_eq!(
        dxf_da_peca(&p, &peca_com_recorte_de_fita(&tri, 1.0))
            .unwrap()
            .principal,
        dxf_da_peca(&p, &peca_sem_fita(&tri)).unwrap().principal
    );
}

/// Furo perto da diagonal: a posição dele é a mesma com e sem o desconto da fita inclinada.
#[test]
fn furo_perto_da_diagonal_nao_muda_com_o_desconto_da_fita() {
    let tri = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)];
    let com_furo = |desconto: f64| {
        let mut pc = peca_com_recorte_de_fita(&tri, desconto);
        pc.usinagens
            .push(furo(Face::Principal, 60.0, 60.0, 8.0, 18.0));
        pc
    };
    let p = perfil();
    let centros = |pc: &PecaFabricacao| circulos(&ler(&dxf_da_peca(&p, pc).unwrap().principal));
    assert_eq!(centros(&com_furo(0.0)), centros(&com_furo(1.0)));
}

/// Área com sinal (fórmula dos cadarços) de uma lista de vértices.
fn area_com_sinal(v: &[(f64, f64)]) -> f64 {
    let n = v.len();
    (0..n)
        .map(|i| {
            let (a, b) = (v[i], v[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0
}

/// Prova geométrica do aviso FB018: nas oito origens, a figura do DXF tem a mesma área, e o sinal
/// da área só troca (é espelho) nos quatro cantos que `espelha_a_figura` aponta. Os outros quatro
/// só giram.
#[test]
fn origem_espelha_a_figura_exatamente_onde_o_fb018_avisa() {
    let pc = peca_sem_fita(&[(0.0, 0.0), (100.0, 0.0), (0.0, 50.0)]);
    let base = area_com_sinal(&vertices_do_recorte(&perfil(), &pc));
    assert!(base > 0.0, "área de referência: {base}");
    let cantos = [
        Canto::InferiorEsquerdo,
        Canto::InferiorDireito,
        Canto::SuperiorEsquerdo,
        Canto::SuperiorDireito,
    ];
    let eixos = [LadoDaPeca::Comprimento, LadoDaPeca::Largura];
    let mut espelhados = Vec::new();
    for canto in cantos {
        for eixo in eixos {
            let mut p = perfil();
            p.usinagem.origem = OrigemPeca {
                canto,
                eixo_x: eixo,
            };
            let area = area_com_sinal(&vertices_do_recorte(&p, &pc));
            assert!(
                (area.abs() - base).abs() < 0.01,
                "{canto:?} {eixo:?}: {area}"
            );
            let espelha = area.signum() != base.signum();
            assert_eq!(
                p.usinagem.origem.espelha_a_figura(),
                espelha,
                "{canto:?} {eixo:?}"
            );
            if espelha {
                espelhados.push((canto, eixo));
            }
        }
    }
    assert_eq!(
        espelhados,
        vec![
            (Canto::InferiorEsquerdo, LadoDaPeca::Largura),
            (Canto::InferiorDireito, LadoDaPeca::Comprimento),
            (Canto::SuperiorEsquerdo, LadoDaPeca::Comprimento),
            (Canto::SuperiorDireito, LadoDaPeca::Largura),
        ]
    );
}
