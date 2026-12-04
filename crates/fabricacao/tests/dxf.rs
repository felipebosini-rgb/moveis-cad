//! DXF por peça: leitura de volta com o leitor mínimo de testes (`comum::leitor_dxf`).
//!
//! Ouro em `tests/dados/dxf/`; regravar com `REGRAVAR_OURO=1 cargo test -p fabricacao --test dxf`.

mod comum;

use std::collections::BTreeSet;
use std::path::PathBuf;

use comum::leitor_dxf::{Dxf, ler};
use fabricacao::perfil::{
    Canto, FerramentaRasgo, LadoDaPeca, MomentoDaUsinagem, validar_nome_de_camada,
};
use fabricacao::{
    ErroExportacao, FitaDaBorda, FitasDaPeca, PecaFabricacao, Perfil, dxf_da_peca, exportar,
    gerar_dxf, perfis_de_fabrica, sha256_hex, usinagem_em_coordenadas_de_corte,
};
use modelo::{Borda, Face, Id, Material, Medida, OrigemUsinagem, Ponto2, Usinagem, Uuid, Veio};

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
        numero_movel: 1,
        nome_ambiente: "Cozinha".into(),
        nome_movel: "Balcão".into(),
        nome: "Peça".into(),
        chave: None,
        material: id(4),
        espessura: mm(18.0),
        comprimento_final: mm(comp),
        largura_final: mm(larg),
        comprimento_corte: mm(comp) - dl1 - dl2 + mm(sobra),
        largura_corte: mm(larg) - dc1 - dc2 + mm(sobra),
        fitas,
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
    assert!(texto.contains("37.0\r\n"), "furo em x = 37 - 1 de fita... ");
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
    // 10 peças, duas prateleiras iguais num arquivo só (o da primeira).
    assert_eq!(dxfs.len(), 9, "{dxfs:?}");
    assert!(dxfs.contains(&"dxf/A-01-04.dxf") && !dxfs.contains(&"dxf/A-01-05.dxf"));
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("resumo");
    assert!(resumo.contains("DXF: 9 arquivo(s)"), "{resumo}");
    assert!(
        resumo.contains("- A-01-04: o arquivo vale também para A-01-05"),
        "{resumo}"
    );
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
