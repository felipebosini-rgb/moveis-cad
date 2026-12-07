//! O PDF da prancha, com pranchas montadas à mão: geometria, penas, recorte, camadas, texto,
//! folhas e entrada hostil. O teste com a prancha de verdade (planta 1:50 e elevação 1:25) está em
//! `saida_pdf_aceite.rs`. A leitura do PDF é a do extrator de teste (`comum_pdf`).

mod comum_pdf;

use std::sync::Arc;

use cad2d::exibicao::{CorExibicao, FormaPrimitiva, Primitiva, Recorte};
use cad2d::penas::{CorDaPena, EspessuraDaPena, Pena, TabelaDePenas};
use cad2d::saida::pdf::*;
use comum_pdf::*;
use modelo::{FormatoDaPrancha, Orientacao, Prancha, SerieDePapel};

fn ler(s: &SaidaDoPdf) -> Documento {
    Documento::ler(&s.bytes)
}

fn operadores_do(pg: &Pagina, op: &str) -> usize {
    pg.operadores.iter().filter(|o| *o == op).count()
}

// ---------------------------------------------------------------------------------------
// Retas e agrupamento
// ---------------------------------------------------------------------------------------

#[test]
fn segmentos_ligados_viram_um_subcaminho_e_penas_iguais_um_traco_so() {
    let prim = vec![
        segmento("A", 7, 50, (10.0, 10.0), (20.0, 10.0)),
        segmento("A", 7, 50, (20.0, 10.0), (20.0, 20.0)), // continua o anterior
        segmento("A", 7, 50, (40.0, 40.0), (50.0, 40.0)), // novo subcaminho, mesmo `S`
        segmento("A", 7, 25, (60.0, 60.0), (70.0, 60.0)), // outra espessura: outro `S`
    ];
    let p = prancha_de((210.0, 297.0), prim);
    let pdf = pdf_de(&p, &tabela_abnt());
    let d = ler(&pdf);
    let pg = &d.paginas[0];
    assert_eq!(operadores_do(pg, "S"), 2, "{:?}", pg.operadores);
    assert_eq!(operadores_do(pg, "w"), 2);
    assert_eq!(operadores_do(pg, "RG"), 1, "a cor não mudou");
    let t0 = &pg.desenhos[0];
    assert_eq!(t0.caminho.subs.len(), 2);
    assert_eq!(t0.caminho.subs[0].segs.len(), 2);
    assert!((t0.caminho.comprimento() - 30.0).abs() < 0.002);
}

#[test]
fn ponto_e_segmento_de_comprimento_zero_vira_ponto_com_ponta_redonda() {
    let p = prancha_de(
        (100.0, 100.0),
        vec![segmento("A", 7, 50, (30.0, 30.0), (30.0, 30.0))],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    let t = &d.paginas[0].desenhos[0];
    assert_eq!(t.caminho.subs.len(), 1);
    assert_eq!(t.caminho.subs[0].inicio, t.caminho.subs[0].segs[0].fim());
    assert_eq!((t.ponta, t.canto), (1, 1));
}

#[test]
fn caminho_longo_e_partido_a_cada_2000_operadores() {
    let prim: Vec<Primitiva> = (0..5000)
        .map(|i| {
            segmento(
                "A",
                7,
                25,
                (f64::from(i) * 0.02, 5.0),
                (f64::from(i) * 0.02 + 0.01, 5.0),
            )
        })
        .collect();
    let p = prancha_de((210.0, 297.0), prim);
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    let pg = &d.paginas[0];
    // 5000 segmentos soltos, 2 operadores (`m` e `l`) cada: 10 000 operadores, 5 caminhos.
    assert_eq!(operadores_do(pg, "S"), 5);
    let total: usize = pg.tracos().map(|t| t.caminho.n_segmentos()).sum();
    assert_eq!(total, 5000);
}

// ---------------------------------------------------------------------------------------
// Curvas
// ---------------------------------------------------------------------------------------

/// O maior desvio radial (mm) dos pontos amostrados em relação ao círculo de centro `c` e raio `r`.
fn desvio_radial(pontos: &[(f64, f64)], c: (f64, f64), r: f64) -> f64 {
    pontos
        .iter()
        .map(|p| (((p.0 - c.0).powi(2) + (p.1 - c.1).powi(2)).sqrt() - r).abs())
        .fold(0.0, f64::max)
}

#[test]
fn circulo_no_pdf_tem_erro_menor_que_0_01_mm_em_qualquer_raio() {
    for &r in &[0.05, 0.5, 5.0, 50.0, 500.0, 2000.0, 4000.0] {
        let c = (2500.0, 2500.0);
        let p = prancha_de((5000.0, 5000.0), vec![circulo("A", 7, c, r)]);
        let d = ler(&pdf_de(&p, &tabela_abnt()));
        let t = &d.paginas[0].desenhos[0];
        let n = t.caminho.n_segmentos();
        assert!(n >= 4, "raio {r}: {n} curvas");
        let erro = desvio_radial(&t.caminho.amostrar(200), c, r);
        assert!(erro <= 0.01, "raio {r} mm: desvio {erro} mm com {n} curvas");
        // Fechado nas pontas.
        let s = &t.caminho.subs[0];
        assert!((s.inicio.0 - s.segs.last().unwrap().fim().0).abs() < 0.001);
        assert!((s.inicio.1 - s.segs.last().unwrap().fim().1).abs() < 0.001);
    }
}

#[test]
fn arco_vai_no_sentido_anti_horario_e_passa_por_zero_grau() {
    let (c, r) = ((100.0, 100.0), 40.0);
    let arco = |ini: f64, fim: f64| {
        primitiva(
            "A",
            7,
            25,
            FormaPrimitiva::Arco {
                centro: p2(c.0, c.1),
                raio: r,
                angulo_inicio: ini,
                angulo_fim: fim,
                circulo: false,
            },
        )
    };
    // De 300 a 60 graus: varre 120, passando por 0.
    let p = prancha_de((300.0, 300.0), vec![arco(300.0, 60.0), arco(30.0, 200.0)]);
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    // Os dois arcos têm a mesma pena: um traço só, com dois subcaminhos.
    let t = &d.paginas[0].desenhos[0];
    assert_eq!(t.caminho.subs.len(), 2);
    let primeiro = Caminho {
        subs: vec![t.caminho.subs[0].clone()],
    };
    let pts = primeiro.amostrar(50);
    let (a0, a1) = (300.0_f64.to_radians(), 60.0_f64.to_radians());
    let ponta = |a: f64| (c.0 + r * a.cos(), c.1 + r * a.sin());
    assert!((pts[0].0 - ponta(a0).0).abs() < 0.001 && (pts[0].1 - ponta(a0).1).abs() < 0.001);
    let u = pts.last().unwrap();
    assert!((u.0 - ponta(a1).0).abs() < 0.001 && (u.1 - ponta(a1).1).abs() < 0.001);
    // O ponto do meio do arco está em 0 grau (x = c + r), não do outro lado do círculo.
    assert!(
        pts.iter()
            .any(|q| (q.0 - (c.0 + r)).abs() < 0.05 && (q.1 - c.1).abs() < 1.0)
    );
    assert!(
        pts.iter().all(|q| q.0 > c.0 - 0.01),
        "o arco de 120 graus fica à direita do centro"
    );
    assert!(desvio_radial(&pts, c, r) <= 0.01);
    // 120 graus: 2 curvas (nenhuma passa de 90).
    assert_eq!(primeiro.n_segmentos(), 2);
}

#[test]
fn arco_de_raio_zero_ou_nao_finito_e_descartado_com_aviso() {
    let ruim = |raio: f64| {
        primitiva(
            "A",
            7,
            25,
            FormaPrimitiva::Arco {
                centro: p2(10.0, 10.0),
                raio,
                angulo_inicio: 0.0,
                angulo_fim: 90.0,
                circulo: false,
            },
        )
    };
    let p = prancha_de(
        (100.0, 100.0),
        vec![
            ruim(0.0),
            ruim(f64::NAN),
            ruim(f64::INFINITY),
            ruim(-5.0),
            circulo("A", 7, (50.0, 50.0), 5.0),
        ],
    );
    let s = pdf_de(&p, &tabela_abnt());
    assert_eq!(s.avisos.len(), 1, "{:?}", s.avisos);
    assert!(
        s.avisos[0].mensagem.contains("4 primitiva"),
        "{:?}",
        s.avisos
    );
    assert_eq!(ler(&s).paginas[0].desenhos.len(), 1);
}

// ---------------------------------------------------------------------------------------
// Preenchimentos
// ---------------------------------------------------------------------------------------

fn quadrado(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<modelo::Ponto2D> {
    vec![p2(x0, y0), p2(x1, y0), p2(x1, y1), p2(x0, y1)]
}

#[test]
fn hachura_solida_com_furo_vira_um_preenchimento_par_impar_na_cor_da_pena() {
    let mut pontos = quadrado(10.0, 10.0, 60.0, 60.0);
    pontos.extend(quadrado(20.0, 20.0, 30.0, 30.0));
    let hachura = primitiva(
        "AX-HACHURA",
        1, // vermelho
        25,
        FormaPrimitiva::Poligono {
            pontos,
            inicio_aneis: vec![0, 4],
        },
    );
    let p = prancha_de((100.0, 100.0), vec![hachura]);
    // Pena do objeto (cores do desenho): vermelho.
    let cores = TabelaDePenas::uniforme("cores", "", Pena::DO_OBJETO);
    let d = ler(&pdf_de(&p, &cores));
    let f = &d.paginas[0].desenhos[0];
    assert_eq!(f.tipo, Tipo::Preenchimento { par_impar: true });
    assert_eq!(f.rgb, 0xFF0000);
    assert_eq!(f.caminho.subs.len(), 2);
    assert!(f.caminho.subs.iter().all(|s| s.fechado));
    let c = f.caminho.caixa().unwrap();
    assert!((c.0 - 10.0).abs() < 0.001 && (c.2 - 60.0).abs() < 0.001);
    // Tabela ABNT: sai preta.
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    assert_eq!(d.paginas[0].desenhos[0].rgb, 0x000000);
}

#[test]
fn intensidade_mistura_a_cor_com_o_branco() {
    let mut t = TabelaDePenas::uniforme("t", "", Pena::DO_OBJETO);
    t.penas[0] = Pena {
        cor: CorDaPena::PRETO,
        espessura: EspessuraDaPena::DoObjeto,
        intensidade: 50,
    };
    let p = prancha_de(
        (100.0, 100.0),
        vec![segmento("A", 1, 50, (10.0, 10.0), (50.0, 10.0))],
    );
    let d = ler(&pdf_de(&p, &t));
    // 50% de preto: cinza 128 (0x80).
    assert_eq!(d.paginas[0].desenhos[0].rgb, 0x808080);
}

// ---------------------------------------------------------------------------------------
// Penas
// ---------------------------------------------------------------------------------------

#[test]
fn cada_uma_das_255_penas_sai_com_a_espessura_e_a_cor_dela() {
    let mut t = TabelaDePenas::uniforme("255", "", Pena::DO_OBJETO);
    for (i, pena) in t.penas.iter_mut().enumerate() {
        let aci = i as u32 + 1;
        *pena = Pena {
            cor: CorDaPena::Fixa((aci * 0x01_02_03) & 0xFF_FFFF),
            espessura: EspessuraDaPena::Mm(0.05 + 0.09 * f64::from(aci)),
            intensidade: 100 - (i % 50) as u8,
        };
    }
    assert_eq!(t.validar(), Ok(()));
    let prim: Vec<Primitiva> = (1..=255)
        .map(|aci| {
            segmento(
                "A",
                aci,
                25,
                (10.0, 5.0 + f64::from(aci) * 0.9),
                (90.0, 5.0 + f64::from(aci) * 0.9),
            )
        })
        .collect();
    let p = prancha_de((100.0, 297.0), prim);
    let d = ler(&pdf_de(&p, &t));
    let tracos: Vec<&Desenho> = d.paginas[0].tracos().collect();
    // Cada caminho tem um `S` por pena (todas são diferentes): 255 traços.
    assert_eq!(tracos.len(), 255);
    for (i, tr) in tracos.iter().enumerate() {
        let aci = i as i32 + 1;
        let esperado = t.aplicar(CorExibicao::de_aci(aci), 25);
        assert!(
            (tr.largura_mm - esperado.espessura_mm).abs() < 0.0001,
            "pena {aci}: {} contra {}",
            tr.largura_mm,
            esperado.espessura_mm
        );
        assert_eq!(tr.rgb, esperado.rgb_com_intensidade(), "cor da pena {aci}");
    }
}

#[test]
fn pena_de_intensidade_zero_nao_sai_nem_o_texto_nem_a_camada() {
    let mut t = TabelaDePenas::uniforme("t", "", Pena::DO_OBJETO);
    t.penas[0].intensidade = 0; // ACI 1 invisível
    let p = prancha_de(
        (100.0, 100.0),
        vec![
            segmento("INVISIVEL", 1, 50, (10.0, 10.0), (50.0, 10.0)),
            texto("INVISIVEL", 1, "oculto", (10.0, 20.0), 3.0, 20.0),
            segmento("VISIVEL", 2, 50, (10.0, 30.0), (50.0, 30.0)),
        ],
    );
    let d = ler(&pdf_de(&p, &t));
    assert_eq!(d.paginas[0].desenhos.len(), 1);
    assert!(d.paginas[0].textos.is_empty());
    assert_eq!(d.ocgs, vec!["VISIVEL"]);
}

#[test]
fn cor_verdadeira_usa_a_pena_do_aci_mais_proximo() {
    let mut t = TabelaDePenas::uniforme("t", "", Pena::DO_OBJETO);
    t.penas[0] = Pena {
        cor: CorDaPena::Fixa(0x112233),
        espessura: EspessuraDaPena::Mm(1.0),
        intensidade: 100,
    };
    let mut prim = segmento("A", 1, 25, (10.0, 10.0), (50.0, 10.0));
    prim.cor = CorExibicao::de_rgb(0xFE0101); // quase vermelho: ACI 1
    let d = ler(&pdf_de(&prancha_de((100.0, 100.0), vec![prim]), &t));
    let tr = &d.paginas[0].desenhos[0];
    assert_eq!(tr.rgb, 0x112233);
    assert!((tr.largura_mm - 1.0).abs() < 0.0001);
}

// ---------------------------------------------------------------------------------------
// Recorte, estado e camadas
// ---------------------------------------------------------------------------------------

/// Um gerador congruencial simples: o teste é o mesmo em toda máquina.
struct Sorteio(u64);
impl Sorteio {
    fn prox(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

#[test]
fn estado_recorte_e_camada_acompanham_cada_primitiva_numa_sequencia_aleatoria() {
    let janela_a = Recorte {
        min: p2(10.0, 10.0),
        max: p2(100.0, 100.0),
        poligono: None,
    };
    let janela_b = Recorte {
        min: p2(120.0, 10.0),
        max: p2(200.0, 100.0),
        poligono: Some(Arc::new(vec![
            p2(120.0, 10.0),
            p2(200.0, 10.0),
            p2(160.0, 100.0),
        ])),
    };
    let recortes = [None, Some(janela_a), Some(janela_b)];
    let camadas = ["L0", "Ç(1)", "L2"];
    let mut s = Sorteio(7);
    let mut prim = Vec::new();
    let mut esperado = Vec::new(); // (a, b, aci, espessura, camada, recorte)
    for i in 0..600 {
        let aci = [1, 3, 5][s.prox(3) as usize];
        let esp = [25, 50, 100][s.prox(3) as usize];
        let camada = camadas[s.prox(3) as usize];
        let rec = recortes[s.prox(3) as usize].clone();
        let a = (f64::from(i) * 0.3, 20.0 + s.prox(50) as f64);
        let b = (a.0 + 5.0, a.1 + 3.0);
        let mut pr = segmento(camada, aci, esp, a, b);
        pr.recorte = rec.clone();
        esperado.push((a, b, aci, esp, camada, rec));
        prim.push(pr);
    }
    let tabela = TabelaDePenas::uniforme("t", "", Pena::DO_OBJETO);
    let p = prancha_de((300.0, 200.0), prim);
    let d = ler(&pdf_de(&p, &tabela)); // o extrator confere q/Q, BDC/EMC e BT/ET
    let pg = &d.paginas[0];
    // Cada segmento do arquivo, na ordem, é uma primitiva.
    let mut achados = Vec::new();
    for t in pg.tracos() {
        for sub in &t.caminho.subs {
            let mut ini = sub.inicio;
            for g in &sub.segs {
                achados.push((
                    ini,
                    g.fim(),
                    t.rgb,
                    t.largura_mm,
                    t.camada.clone(),
                    t.recortes.clone(),
                ));
                ini = g.fim();
            }
        }
    }
    assert_eq!(achados.len(), esperado.len());
    for (k, (x, e)) in achados.iter().zip(&esperado).enumerate() {
        let (a, b, aci, esp, camada, rec) = e;
        assert!(
            (x.0.0 - a.0).abs() < 0.001 && (x.0.1 - a.1).abs() < 0.001,
            "início {k}"
        );
        assert!(
            (x.1.0 - b.0).abs() < 0.001 && (x.1.1 - b.1).abs() < 0.001,
            "fim {k}"
        );
        let cor = CorExibicao::de_aci(*aci).rgb;
        assert_eq!(x.2, cor, "cor {k}");
        assert!(
            (x.3 - f64::from(*esp) / 100.0).abs() < 0.0001,
            "espessura {k}"
        );
        assert_eq!(x.4.as_deref(), Some(*camada), "camada {k}");
        match rec {
            None => assert!(x.5.is_empty(), "primitiva {k} sem recorte saiu recortada"),
            Some(r) => {
                assert!(!x.5.is_empty(), "primitiva {k} perdeu o recorte");
                let c = x.5[0].caminho.caixa().unwrap();
                assert!((c.0 - r.min.x).abs() < 0.001 && (c.2 - r.max.x).abs() < 0.001);
                assert_eq!(x.5.len(), 1 + usize::from(r.poligono.is_some()));
                if let Some(pol) = &r.poligono {
                    assert!(x.5[1].par_impar, "o polígono recorta pelo par-ímpar (W*)");
                    assert_eq!(x.5[1].caminho.subs[0].segs.len(), pol.len() - 1);
                }
            }
        }
    }
    // O agrupamento funciona: menos `RG` que primitivas (a cor só muda em 2 de cada 3).
    assert!(operadores_do(pg, "RG") < 500, "{}", operadores_do(pg, "RG"));
    assert_eq!(operadores_do(pg, "q"), operadores_do(pg, "Q"));
}

#[test]
fn varias_primitivas_da_mesma_janela_dividem_um_recorte() {
    let j = Recorte {
        min: p2(10.0, 10.0),
        max: p2(100.0, 100.0),
        poligono: None,
    };
    let mut prim = Vec::new();
    for i in 0..10 {
        let mut pr = segmento(
            ["A", "B"][i % 2],
            7,
            25,
            (20.0, 20.0 + i as f64),
            (80.0, 20.0 + i as f64),
        );
        pr.recorte = Some(j.clone());
        prim.push(pr);
    }
    let d = ler(&pdf_de(&prancha_de((200.0, 200.0), prim), &tabela_abnt()));
    let pg = &d.paginas[0];
    assert_eq!(
        operadores_do(pg, "q"),
        1,
        "um recorte só, com a camada por dentro"
    );
    assert_eq!(operadores_do(pg, "W"), 1);
    assert_eq!(operadores_do(pg, "BDC"), 10, "10 trocas de camada");
}

#[test]
fn camadas_estranhas_sao_seguras_e_distintas() {
    let nomes = [
        "",
        "(sem nome)",
        "A(B)",
        "C\\D",
        "a\0b",
        "Ação çã",
        "X",
        "X",
        "(",
        ")",
        "\\)(",
        "/Nome#20",
        "<<>>",
        "%comentario",
        "a\nb",
    ];
    let prim: Vec<Primitiva> = nomes
        .iter()
        .enumerate()
        .map(|(i, n)| segmento(n, 7, 25, (10.0, 10.0 + i as f64), (50.0, 10.0 + i as f64)))
        .collect();
    let d = ler(&pdf_de(&prancha_de((100.0, 100.0), prim), &tabela_abnt()));
    // "X" repetido é um OCG só; "" e "(sem nome)" não colidem no painel.
    assert_eq!(d.ocgs.len(), nomes.len() - 1, "{:?}", d.ocgs);
    assert_eq!(d.ocgs[0], "(sem nome)");
    assert_eq!(d.ocgs[1], "(sem nome) (2)");
    assert_eq!(d.ocgs[2], "A(B)");
    assert_eq!(d.ocgs[3], "C\\D");
    assert_eq!(d.ocgs[4], "a b", "caractere de controle vira espaço");
    assert_eq!(d.ocgs[5], "Ação çã");
    assert_eq!(d.ocgs[7], "(");
    assert_eq!(d.ocgs[9], "\\)(");
    assert_eq!(d.ocgs[11], "<<>>");
    assert_eq!(d.ocgs[12], "%comentario");
    assert_eq!(
        d.ocgs[13], "a b (2)",
        "colide com a camada de controle e ganha sufixo"
    );
    // O mesmo OCG da primitiva está no desenho.
    assert_eq!(
        d.paginas[0].desenhos[0].camada.as_deref(),
        Some("(sem nome)")
    );
    assert_eq!(
        d.paginas[0].desenhos[1].camada.as_deref(),
        Some("(sem nome) (2)")
    );
    let subs_de_x: usize = d.paginas[0]
        .da_camada("X")
        .map(|t| t.caminho.subs.len())
        .sum();
    assert_eq!(subs_de_x, 2);
}

#[test]
fn camada_gigante_e_cortada_no_nome() {
    let p = prancha_de(
        (100.0, 100.0),
        vec![segmento(
            &"W".repeat(100_000),
            7,
            25,
            (1.0, 1.0),
            (2.0, 2.0),
        )],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    assert_eq!(d.ocgs[0].chars().count(), 120);
}

// ---------------------------------------------------------------------------------------
// Texto
// ---------------------------------------------------------------------------------------

#[test]
fn texto_sai_como_contorno_e_como_linha_invisivel_que_cobre_a_caixa() {
    let t = "Cozinha ção º é Ø";
    let p = prancha_de(
        (210.0, 297.0),
        vec![texto("TEXTO", 7, t, (20.0, 100.0), 5.0, 60.0)],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    let pg = &d.paginas[0];
    // O contorno: um preenchimento par-ímpar por letra com tinta (o espaço não tem), dentro da
    // caixa do texto.
    let letras_com_tinta = t.chars().filter(|c| !c.is_whitespace()).count();
    let cheios: Vec<&Desenho> = pg.preenchimentos().collect();
    assert_eq!(cheios.len(), letras_com_tinta);
    let pontos: Vec<(f64, f64)> = cheios.iter().flat_map(|f| f.caminho.amostrar(8)).collect();
    let c = caixa_de(&pontos).unwrap();
    assert!(
        (c.0 - 20.0).abs() < 0.6 && (c.2 - 80.0).abs() < 0.6,
        "{c:?}"
    );
    assert!(c.1 > 98.0 && c.3 < 107.5, "{c:?}");
    // A linha invisível, na WinAnsi: ç=E7, ã=E3, º=BA, é=E9, Ø=D8.
    assert_eq!(pg.textos.len(), 1);
    let l = &pg.textos[0];
    assert_eq!(l.modo, 3);
    assert_eq!(l.bytes, b"Cozinha \xE7\xE3o \xBA \xE9 \xD8".to_vec());
    assert_eq!(l.fonte, "F1");
    // Base e corpo: a maiúscula da Helvetica (0,718 do corpo) tem a altura do texto (5 mm).
    assert!((l.matriz[4] - 20.0).abs() < 0.002 && (l.matriz[5] - 100.0).abs() < 0.002);
    assert!((l.tamanho_mm * 0.718 - 5.0).abs() < 0.003);
    assert_eq!(&l.matriz[..4], &[1.0, 0.0, 0.0, 1.0]);
    // A escala horizontal é razoável (a Liberation e a Helvetica têm larguras parecidas).
    assert!((60.0..140.0).contains(&l.tz), "Tz {}", l.tz);
}

#[test]
fn tz_casa_a_largura_da_linha_com_a_do_texto() {
    // "AAAA": 4 x 667 milésimos na Helvetica.
    let altura = 4.0;
    let largura = 30.0;
    let p = prancha_de(
        (100.0, 100.0),
        vec![texto("T", 7, "AAAA", (10.0, 10.0), altura, largura)],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    let l = &d.paginas[0].textos[0];
    let corpo = altura / 0.718;
    let natural = 4.0 * 0.667 * corpo;
    let esperado = largura / natural * 100.0;
    assert!(
        (l.tz - esperado).abs() < 0.02,
        "Tz {} contra {esperado}",
        l.tz
    );
    // A largura que o leitor vai usar (natural x Tz) é a do texto: 30 mm.
    assert!((natural * l.tz / 100.0 - largura).abs() < 0.01);
}

#[test]
fn texto_girado_e_espelhado_leva_a_matriz_certa() {
    let mut p90 = texto("T", 7, "Girado", (50.0, 50.0), 3.0, 20.0);
    let mut esp = texto("T", 7, "Espelhado", (80.0, 50.0), 3.0, 25.0);
    if let FormaPrimitiva::Texto(t) = &mut p90.forma {
        t.rotacao = 90.0;
    }
    if let FormaPrimitiva::Texto(t) = &mut esp.forma {
        t.espelhado = true;
    }
    let d = ler(&pdf_de(
        &prancha_de((100.0, 100.0), vec![p90, esp]),
        &tabela_abnt(),
    ));
    let m = &d.paginas[0].textos[0].matriz;
    assert!(
        (m[0]).abs() < 1e-4
            && (m[1] - 1.0).abs() < 1e-4
            && (m[2] + 1.0).abs() < 1e-4
            && (m[3]).abs() < 1e-4
    );
    let e = &d.paginas[0].textos[1].matriz;
    assert!(
        (e[3] + 1.0).abs() < 1e-4,
        "o para-cima fica invertido: {e:?}"
    );
}

#[test]
fn texto_vazio_ou_so_de_espacos_nao_deixa_linha_invisivel() {
    let p = prancha_de(
        (100.0, 100.0),
        vec![
            texto("T", 7, "", (10.0, 10.0), 3.0, 10.0),
            texto("T", 7, "   ", (10.0, 20.0), 3.0, 10.0),
            texto("T", 7, "ok", (10.0, 30.0), 3.0, 10.0),
        ],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    assert_eq!(d.paginas[0].textos.len(), 1);
    assert_eq!(d.paginas[0].textos[0].bytes, b"ok".to_vec());
}

#[test]
fn caractere_fora_da_win_ansi_vira_interrogacao_e_avisa_uma_vez_so() {
    let p = prancha_de(
        (100.0, 100.0),
        vec![
            texto("T", 7, "seta →", (10.0, 10.0), 3.0, 20.0),
            texto("T", 7, "outra ≥ e ∞", (10.0, 30.0), 3.0, 30.0),
        ],
    );
    let tabela = tabela_abnt();
    let pagina = PaginaDoPdf {
        prancha: &p,
        tabela: &tabela,
    };
    let s = gerar_pdf(&[pagina, pagina], &OpcoesDoPdf::default()).unwrap();
    let avisos: Vec<_> = s
        .avisos
        .iter()
        .filter(|a| a.mensagem.contains("codificação"))
        .collect();
    assert_eq!(avisos.len(), 1, "{:?}", s.avisos);
    assert!(avisos[0].mensagem.contains('→'));
    let d = ler(&s);
    assert_eq!(d.paginas[0].textos[0].bytes, b"seta ?".to_vec());
    assert_eq!(d.paginas[0].textos[1].bytes, b"outra ? e ?".to_vec());
}

#[test]
fn texto_com_numero_ruim_e_descartado() {
    let mut ruim = texto("T", 7, "ruim", (f64::NAN, 10.0), 3.0, 10.0);
    let mut ruim2 = texto("T", 7, "ruim2", (10.0, 10.0), f64::INFINITY, 10.0);
    if let FormaPrimitiva::Texto(t) = &mut ruim2.forma {
        t.rotacao = f64::NAN;
    }
    let bom = texto("T", 7, "bom", (10.0, 30.0), 3.0, 10.0);
    ruim.origem = None;
    let s = pdf_de(
        &prancha_de((100.0, 100.0), vec![ruim, ruim2, bom]),
        &tabela_abnt(),
    );
    assert_eq!(s.avisos.len(), 1);
    let d = ler(&s);
    assert_eq!(d.paginas[0].textos.len(), 1);
}

#[test]
fn letras_ficam_no_mesmo_lugar_da_tela() {
    use cad2d::exibicao::contornos_do_texto;
    // Os mesmos contornos que a tela desenha (ligados em retas), contra as letras do PDF.
    let variantes = [
        (0.0, false),
        (33.0, false),
        (90.0, false),
        (0.0, true),
        (200.0, true),
    ];
    for (rotacao, espelhado) in variantes {
        let t = cad2d::exibicao::TextoDesenhado {
            texto: "Planta baixa - Cozinha ção 1:50".into(),
            base: p2(40.0, 60.0),
            altura: 6.0,
            largura: 90.0,
            rotacao,
            espelhado,
        };
        let tela: Vec<(f64, f64)> = contornos_do_texto(&t, 0.002)
            .iter()
            .flatten()
            .map(|q| (q.x, q.y))
            .collect();
        let prim = primitiva("T", 7, 25, FormaPrimitiva::Texto(t));
        let d = ler(&pdf_de(
            &prancha_de((300.0, 300.0), vec![prim]),
            &tabela_abnt(),
        ));
        let pdf: Vec<(f64, f64)> = d.paginas[0]
            .preenchimentos()
            .flat_map(|f| f.caminho.amostrar(16))
            .collect();
        let (a, b) = (caixa_de(&tela).unwrap(), caixa_de(&pdf).unwrap());
        for (x, y) in [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)] {
            assert!(
                (x - y).abs() < 0.02,
                "giro {rotacao}, espelhado {espelhado}: tela {a:?}, PDF {b:?}"
            );
        }
    }
}

#[test]
fn cada_letra_e_uma_chamada_de_uma_forma_que_se_reaproveita() {
    let p = prancha_de(
        (200.0, 100.0),
        vec![
            texto("T", 7, "banana", (10.0, 10.0), 5.0, 30.0),
            texto("T", 7, "ana na banana", (10.0, 30.0), 5.0, 60.0),
        ],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    let pg = &d.paginas[0];
    // 6 + 11 letras com tinta (os 2 espaços não contam), 3 formas (b, a, n).
    assert_eq!(pg.chamadas_de_forma, 17);
    assert_eq!(pg.formas_nos_recursos, 3);
    assert_eq!(pg.preenchimentos().count(), 17);
    // O conteúdo da página não repete o contorno: poucas dezenas de bytes por letra.
    assert!(
        pg.conteudo.len() < 17 * 120 + 600,
        "{} bytes",
        pg.conteudo.len()
    );
}

#[test]
fn texto_enorme_e_cortado_nas_10000_letras_sem_estourar() {
    let p = prancha_de(
        (300.0, 300.0),
        vec![texto("T", 7, &"W".repeat(25_000), (1.0, 1.0), 2.0, 250.0)],
    );
    let s = pdf_de(&p, &tabela_abnt());
    let d = ler(&s);
    assert_eq!(d.paginas[0].chamadas_de_forma, 10_000);
    assert_eq!(d.paginas[0].formas_nos_recursos, 1);
}

// ---------------------------------------------------------------------------------------
// Folhas
// ---------------------------------------------------------------------------------------

#[test]
fn folhas_a0_a4_em_retrato_e_paisagem_tem_o_tamanho_exato() {
    let esperado = [
        (SerieDePapel::A0, 841.0, 1189.0),
        (SerieDePapel::A1, 594.0, 841.0),
        (SerieDePapel::A2, 420.0, 594.0),
        (SerieDePapel::A3, 297.0, 420.0),
        (SerieDePapel::A4, 210.0, 297.0),
    ];
    for (serie, l, a) in esperado {
        for (orientacao, w, h) in [(Orientacao::Retrato, l, a), (Orientacao::Paisagem, a, l)] {
            let formato = FormatoDaPrancha::Normalizado { serie, orientacao };
            let prancha = Prancha::nova("p", 1, formato);
            let papel = prancha.formato.dimensoes();
            assert_eq!(papel, (w, h));
            // A moldura do papel, de ponta a ponta.
            let moldura = vec![
                segmento("PAPEL", 7, 25, (0.0, 0.0), (w, 0.0)),
                segmento("PAPEL", 7, 25, (w, 0.0), (w, h)),
                segmento("PAPEL", 7, 25, (w, h), (0.0, h)),
                segmento("PAPEL", 7, 25, (0.0, h), (0.0, 0.0)),
            ];
            let d = ler(&pdf_de(&prancha_de(papel, moldura), &tabela_abnt()));
            let pg = &d.paginas[0];
            assert!(
                (pg.largura_mm - w).abs() < 0.001,
                "{serie:?} {orientacao:?}: {}",
                pg.largura_mm
            );
            assert!(
                (pg.altura_mm - h).abs() < 0.001,
                "{serie:?} {orientacao:?}: {}",
                pg.altura_mm
            );
            // Em pontos: 1 mm = 72/25,4 pt.
            assert_eq!(pg.media_box_pt[0], 0.0);
            assert!((pg.media_box_pt[2] - w * 72.0 / 25.4).abs() < 0.0002);
            assert!((pg.media_box_pt[3] - h * 72.0 / 25.4).abs() < 0.0002);
            // A moldura cobre a folha inteira.
            let c = pg
                .tracos()
                .flat_map(|t| t.caminho.pontos())
                .fold(None, |acc: Option<(f64, f64, f64, f64)>, p| {
                    Some(match acc {
                        None => (p.0, p.1, p.0, p.1),
                        Some((a, b, c, d)) => (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
                    })
                })
                .unwrap();
            assert!(
                c.0.abs() < 0.001
                    && c.1.abs() < 0.001
                    && (c.2 - w).abs() < 0.001
                    && (c.3 - h).abs() < 0.001
            );
        }
    }
}

#[test]
fn a4_retrato_em_pontos_e_o_valor_conhecido() {
    let d = ler(&pdf_de(&prancha_de((210.0, 297.0), vec![]), &tabela_abnt()));
    let m = d.paginas[0].media_box_pt;
    assert!(
        (m[2] - 595.2756).abs() < 0.0002 && (m[3] - 841.8898).abs() < 0.0002,
        "{m:?}"
    );
}

#[test]
fn folha_gigante_de_5000_mm_mede_certo_e_acima_de_5080_avisa() {
    let linha = |w: f64, h: f64| vec![segmento("A", 7, 25, (0.0, 0.0), (w, h))];
    let s = pdf_de(
        &prancha_de((5000.0, 5000.0), linha(5000.0, 5000.0)),
        &tabela_abnt(),
    );
    assert!(s.avisos.is_empty(), "{:?}", s.avisos);
    let d = ler(&s);
    let pg = &d.paginas[0];
    assert!((pg.largura_mm - 5000.0).abs() < 0.001);
    let t = &pg.desenhos[0];
    let p = t.caminho.pontos();
    assert!((p[1].0 - 5000.0).abs() < 0.001 && (p[1].1 - 5000.0).abs() < 0.001);
    // Passou do máximo do Acrobat: sai, com aviso.
    let s = pdf_de(
        &prancha_de((6000.0, 4000.0), linha(6000.0, 4000.0)),
        &tabela_abnt(),
    );
    assert_eq!(s.avisos.len(), 1);
    assert!(s.avisos[0].mensagem.contains("5080"));
    assert!((ler(&s).paginas[0].largura_mm - 6000.0).abs() < 0.001);
}

#[test]
fn folha_fora_da_faixa_util_e_erro_e_nunca_vira_media_box_com_inf_ou_zero() {
    // [M1] Antes: 2e38 e 1e300 mm saíam `/MediaBox [0 0 inf ...]` e 1e-9 mm saía `[0 0 0 0]`.
    let tabela = tabela_abnt();
    for papel in [
        (0.5, 297.0),
        (297.0, 0.999),
        (1e-9, 1e-9),
        (1e300, 297.0),
        (297.0, 2e38),
        (f64::MAX, f64::MAX),
        (1_000_000.5, 100.0),
    ] {
        let p = prancha_de(papel, vec![]);
        let pagina = PaginaDoPdf {
            prancha: &p,
            tabela: &tabela,
        };
        let r = gerar_pdf(&[pagina], &OpcoesDoPdf::default());
        assert!(
            matches!(r, Err(ErroDoPdf::FolhaInvalida { pagina: 0, .. })),
            "{papel:?}: {r:?}"
        );
        let r = gerar_pdfs_separados(&[pagina], &OpcoesDoPdf::default());
        assert!(
            matches!(r, Err(ErroDoPdf::FolhaInvalida { pagina: 0, .. })),
            "{papel:?}: {r:?}"
        );
    }
    let msg = ErroDoPdf::FolhaInvalida {
        pagina: 0,
        largura: 0.5,
        altura: 297.0,
    }
    .to_string();
    assert!(msg.contains('1') && msg.contains("1000000"), "{msg}");
    // Os extremos da faixa saem, com a `MediaBox` finita.
    for papel in [(1.0, 1.0), (1_000_000.0, 1_000_000.0)] {
        let p = prancha_de(papel, vec![]);
        let s = pdf_de(&p, &tabela);
        let d = ler(&s);
        let m = d.paginas[0].media_box_pt;
        assert!(
            m.iter().all(|v| v.is_finite()) && m[2] > 0.0 && m[3] > 0.0,
            "{m:?}"
        );
        assert!(
            (d.paginas[0].largura_mm - papel.0).abs() < 0.001
                || (d.paginas[0].largura_mm - papel.0).abs() / papel.0 < 1e-6,
            "{papel:?} {m:?} {}",
            d.paginas[0].largura_mm
        );
    }
}

#[test]
fn folha_invalida_e_lista_vazia_sao_erros_tipados() {
    let tabela = tabela_abnt();
    for papel in [
        (0.0, 297.0),
        (210.0, -1.0),
        (f64::NAN, 297.0),
        (210.0, f64::INFINITY),
    ] {
        let p = prancha_de(papel, vec![]);
        let r = gerar_pdf(
            &[PaginaDoPdf {
                prancha: &p,
                tabela: &tabela,
            }],
            &OpcoesDoPdf::default(),
        );
        assert!(
            matches!(r, Err(ErroDoPdf::FolhaInvalida { pagina: 0, .. })),
            "{papel:?}: {r:?}"
        );
    }
    assert_eq!(
        gerar_pdf(&[], &OpcoesDoPdf::default()),
        Err(ErroDoPdf::SemPaginas)
    );
    assert_eq!(
        gerar_pdfs_separados(&[], &OpcoesDoPdf::default()),
        Err(ErroDoPdf::SemPaginas)
    );
    // A segunda é a inválida: o erro diz qual.
    let boa = prancha_de((210.0, 297.0), vec![]);
    let ruim = prancha_de((0.0, 0.0), vec![]);
    let r = gerar_pdf(
        &[
            PaginaDoPdf {
                prancha: &boa,
                tabela: &tabela,
            },
            PaginaDoPdf {
                prancha: &ruim,
                tabela: &tabela,
            },
        ],
        &OpcoesDoPdf::default(),
    );
    assert!(matches!(r, Err(ErroDoPdf::FolhaInvalida { pagina: 1, .. })));
    assert!(r.unwrap_err().to_string().contains("prancha 2"));
}

// ---------------------------------------------------------------------------------------
// Entrada hostil
// ---------------------------------------------------------------------------------------

#[test]
fn recorte_com_min_igual_a_max_e_sem_area_e_descartado_com_aviso() {
    // [M2] `min == max` em um eixo (ou nos dois) não tem área: a primitiva da janela não sai.
    let mut a = segmento("A", 7, 25, (1.0, 1.0), (2.0, 2.0));
    a.recorte = Some(Recorte {
        min: p2(10.0, 10.0),
        max: p2(10.0, 50.0),
        poligono: None,
    });
    let mut b = segmento("A", 7, 25, (1.0, 1.0), (2.0, 2.0));
    b.recorte = Some(Recorte {
        min: p2(10.0, 20.0),
        max: p2(50.0, 20.0),
        poligono: None,
    });
    let mut c = segmento("A", 7, 25, (1.0, 1.0), (2.0, 2.0));
    c.recorte = Some(Recorte {
        min: p2(5.0, 5.0),
        max: p2(5.0, 5.0),
        poligono: None,
    });
    let boa = segmento("A", 7, 25, (10.0, 10.0), (20.0, 20.0));
    let s = pdf_de(
        &prancha_de((100.0, 100.0), vec![a, b, c, boa]),
        &tabela_abnt(),
    );
    let d = ler(&s);
    assert_eq!(d.paginas[0].desenhos.len(), 1, "só a primitiva sem janela");
    assert!(d.paginas[0].desenhos[0].recortes.is_empty());
    assert_eq!(s.avisos.len(), 1, "{:?}", s.avisos);
    assert!(
        s.avisos[0].mensagem.starts_with("3 primitiva"),
        "{:?}",
        s.avisos
    );
    assert!(s.avisos[0].mensagem.contains("sem área"));
}

#[test]
fn texto_invisivel_sem_os_espacos_das_pontas_alinha_com_a_tinta() {
    // [M3] A tinta do trecho vai de `base` a `base + largura`: os espaços das pontas não têm
    // tinta. Antes eles entravam na linha invisível (e na conta do `Tz`) e a seleção ficava
    // deslocada (4 mm no exemplo da revisão).
    let (altura, largura) = (4.0, 50.0);
    let com = prancha_de(
        (200.0, 100.0),
        vec![texto(
            "T",
            7,
            "  com espaço  ",
            (20.0, 50.0),
            altura,
            largura,
        )],
    );
    let sem = prancha_de(
        (200.0, 100.0),
        vec![texto("T", 7, "com espaço", (20.0, 50.0), altura, largura)],
    );
    let a = ler(&pdf_de(&com, &tabela_abnt()));
    let b = ler(&pdf_de(&sem, &tabela_abnt()));
    let (ta, tb) = (&a.paginas[0].textos[0], &b.paginas[0].textos[0]);
    assert_eq!(ta.bytes, b"com espa\xE7o".to_vec());
    assert_eq!(ta.bytes, tb.bytes);
    assert!(
        (ta.tz - tb.tz).abs() < 1e-9,
        "Tz {} contra {}",
        ta.tz,
        tb.tz
    );
    assert_eq!(ta.matriz, tb.matriz, "começa na base, na primeira letra");
}

#[test]
fn texto_muito_longo_nao_estoura_a_soma_e_para_nas_10000_letras_do_visivel() {
    // [M4] 4,3 milhões de `@` (1015 milésimos cada): a soma em `u32` estourava (pânico em debug;
    // em release saía `1 Tz` com uma string de 4,3 MB). O texto invisível para nas mesmas
    // 10 000 letras do visível.
    let longo = "@".repeat(4_300_000);
    let p = prancha_de(
        (300.0, 100.0),
        vec![texto("T", 7, &longo, (10.0, 50.0), 3.0, 40_000.0)],
    );
    let d = ler(&pdf_de(&p, &tabela_abnt()));
    let t = &d.paginas[0].textos[0];
    assert_eq!(t.bytes.len(), 10_000);
    let natural = 10_000.0 * 1.015 * (3.0 / 0.718);
    let esperado = 40_000.0 / natural * 100.0;
    assert!(
        t.tz >= 1.0 && (t.tz - esperado).abs() < 0.02,
        "Tz {} contra {esperado}",
        t.tz
    );
}

#[test]
fn texto_de_largura_zero_nao_gera_matriz_singular_nem_linha_invisivel() {
    // [O1] Largura 0 dava `0 0 0 8.5 x y cm` (matriz singular) e uma linha invisível a 100 %.
    let p = prancha_de(
        (100.0, 100.0),
        vec![
            texto("T", 7, "sem largura", (10.0, 10.0), 3.0, 0.0),
            texto("T", 7, "negativa", (10.0, 20.0), 3.0, -5.0),
            texto("T", 7, "ok", (10.0, 30.0), 3.0, 10.0),
        ],
    );
    let s = pdf_de(&p, &tabela_abnt());
    let d = ler(&s);
    assert_eq!(d.paginas[0].textos.len(), 1);
    assert_eq!(d.paginas[0].textos[0].bytes, b"ok".to_vec());
    assert!(s.avisos.is_empty(), "{:?}", s.avisos);
    // Só o texto "ok" desenha letras: um `cm` do trecho e um por letra (2).
    assert_eq!(operadores_do(&d.paginas[0], "cm"), 3);
}

#[test]
fn prancha_vazia_gera_pdf_valido_sem_camadas() {
    let d = ler(&pdf_de(&prancha_de((297.0, 420.0), vec![]), &tabela_abnt()));
    assert_eq!(d.paginas.len(), 1);
    assert!(d.paginas[0].desenhos.is_empty() && d.paginas[0].textos.is_empty());
    assert!(d.ocgs.is_empty());
    assert!(d.catalogo.pega("OCProperties").is_none());
    assert_eq!(d.paginas[0].operadores, vec!["J", "j"]);
}

fn arco_de(camada: &str, c: (f64, f64), raio: f64, ini: f64, fim: f64) -> Primitiva {
    primitiva(
        camada,
        7,
        25,
        FormaPrimitiva::Arco {
            centro: p2(c.0, c.1),
            raio,
            angulo_inicio: ini,
            angulo_fim: fim,
            circulo: false,
        },
    )
}

#[test]
fn arco_com_angulos_finitos_e_enormes_nao_escreve_nan() {
    // [I1] Todos estouram a diferença de ângulos ou a conta de módulo; nenhum pode escrever
    // `NaN` ou `inf`, e cada arco sai como curva finita sobre o círculo do raio dele.
    let (c, r) = ((100.0, 100.0), 20.0);
    let angulos = [
        (-1e308, 1e308),
        (1e308, -1e308),
        (-1e300, 1e300),
        (f64::MIN, f64::MAX),
        (f64::MAX, f64::MIN),
        (1e300, 0.0),
        (0.0, -1e308),
    ];
    for (ini, fim) in angulos {
        let p = prancha_de((300.0, 300.0), vec![arco_de("A", c, r, ini, fim)]);
        let s = pdf_de(&p, &tabela_abnt());
        let d = ler(&s);
        let texto = String::from_utf8_lossy(&d.paginas[0].conteudo).to_lowercase();
        assert!(
            !texto.contains("nan") && !texto.contains("inf"),
            "{ini} {fim}: {texto}"
        );
        assert!(s.avisos.is_empty(), "{ini} {fim}: {:?}", s.avisos);
        let t = &d.paginas[0].desenhos[0];
        assert!(t.caminho.n_segmentos() >= 1, "{ini} {fim}");
        assert!(
            desvio_radial(&t.caminho.amostrar(50), c, r) <= 0.01,
            "{ini} {fim}: fora do círculo"
        );
    }
}

#[test]
fn numeros_ruins_nunca_chegam_ao_arquivo() {
    let nan = f64::NAN;
    let inf = f64::INFINITY;
    let mut prim = vec![
        segmento("A", 7, 25, (nan, 0.0), (10.0, 10.0)),
        segmento("A", 7, 25, (0.0, inf), (10.0, 10.0)),
        segmento("A", 7, 25, (0.0, 0.0), (-inf, 10.0)),
        segmento("A", 7, 25, (0.0, 0.0), (1e300, 10.0)),
        segmento("A", 7, 25, (0.0, 0.0), (2.0e6, 0.0)),
        primitiva(
            "A",
            7,
            25,
            FormaPrimitiva::Poligono {
                pontos: vec![p2(0.0, 0.0), p2(10.0, 0.0), p2(nan, 10.0)],
                inicio_aneis: vec![],
            },
        ),
        circulo("A", 7, (nan, 5.0), 5.0),
        texto("A", 7, "texto", (nan, 5.0), 3.0, 10.0),
        arco_de("A", (50.0, 50.0), 5.0, nan, 90.0),
        arco_de("A", (50.0, 50.0), 5.0, 0.0, inf),
        segmento("A", 7, 25, (10.0, 10.0), (20.0, 20.0)), // a única boa
        // [I1 da revisão do PR 46] Ângulos finitos e opostos: a diferença estoura para `inf` e
        // virava `NaN` no conteúdo. Agora os ângulos são levados a 0..360 e o arco sai inteiro.
        arco_de("A", (60.0, 60.0), 5.0, -1e308, 1e308),
    ];
    // Janela com recorte ruim.
    let mut com_recorte_ruim = segmento("A", 7, 25, (1.0, 1.0), (2.0, 2.0));
    com_recorte_ruim.recorte = Some(Recorte {
        min: p2(nan, 0.0),
        max: p2(10.0, 10.0),
        poligono: None,
    });
    let mut sem_area = segmento("A", 7, 25, (1.0, 1.0), (2.0, 2.0));
    sem_area.recorte = Some(Recorte {
        min: p2(10.0, 10.0),
        max: p2(5.0, 5.0),
        poligono: None,
    });
    let mut poligono_ruim = segmento("A", 7, 25, (1.0, 1.0), (2.0, 2.0));
    poligono_ruim.recorte = Some(Recorte {
        min: p2(0.0, 0.0),
        max: p2(50.0, 50.0),
        poligono: Some(Arc::new(vec![p2(0.0, 0.0), p2(inf, 3.0), p2(4.0, 4.0)])),
    });
    prim.extend([com_recorte_ruim, sem_area, poligono_ruim]);
    let s = pdf_de(&prancha_de((100.0, 100.0), prim), &tabela_abnt());
    let d = ler(&s);
    assert_eq!(
        d.paginas[0].desenhos.len(),
        1,
        "a primitiva boa e o arco de ângulos enormes (mesma pena: um traço só)"
    );
    assert_eq!(d.paginas[0].desenhos[0].caminho.subs.len(), 2);
    assert!(d.paginas[0].textos.is_empty());
    assert_eq!(s.avisos.len(), 2, "{:?}", s.avisos);
    assert!(
        s.avisos[0].mensagem.starts_with("10 primitiva"),
        "{:?}",
        s.avisos
    );
    assert!(
        s.avisos[1].mensagem.starts_with("3 primitiva"),
        "{:?}",
        s.avisos
    );
    let texto = String::from_utf8_lossy(&d.paginas[0].conteudo).to_lowercase();
    assert!(!texto.contains("nan") && !texto.contains("inf"), "{texto}");
    assert!(!tem_notacao_cientifica(&d.paginas[0].conteudo));
}

#[test]
fn numeros_minusculos_e_gigantes_saem_em_notacao_decimal() {
    let prim = vec![
        segmento("A", 7, 25, (1e-9, 2e-7), (1e-6, 3e-6)),
        segmento("A", 7, 25, (999_999.0, 0.0), (0.000_1, 999_000.0)),
        texto("A", 7, "x", (5.0, 5.0), 0.005, 0.0001),
        {
            let mut t = texto("A", 7, "g", (5.0, 5.0), 4.0, 4.0);
            if let FormaPrimitiva::Texto(x) = &mut t.forma {
                x.rotacao = 0.000_01;
            }
            t
        },
    ];
    let mut p = prancha_de((5000.0, 5000.0), prim);
    p.exibicao
        .primitivas
        .push(circulo("A", 7, (0.0, 0.0), 1e-7));
    let s = pdf_de(&p, &tabela_abnt());
    let d = ler(&s);
    assert!(
        !tem_notacao_cientifica(&d.paginas[0].conteudo),
        "{}",
        String::from_utf8_lossy(&d.paginas[0].conteudo)
    );
}

#[test]
fn compressao_nao_muda_o_conteudo() {
    let prim: Vec<Primitiva> = (0..500)
        .map(|i| segmento("A", 7, 25, (f64::from(i), 1.0), (f64::from(i), 50.0)))
        .collect();
    let p = prancha_de((600.0, 100.0), prim);
    let tabela = tabela_abnt();
    let pagina = PaginaDoPdf {
        prancha: &p,
        tabela: &tabela,
    };
    let c = gerar_pdf(&[pagina], &OpcoesDoPdf::default()).unwrap();
    let n = gerar_pdf(
        &[pagina],
        &OpcoesDoPdf {
            comprimir: false,
            ..OpcoesDoPdf::default()
        },
    )
    .unwrap();
    assert!(c.bytes.len() < n.bytes.len());
    assert_eq!(ler(&c).paginas[0].conteudo, ler(&n).paginas[0].conteudo);
}

#[test]
fn pdfs_separados_levam_so_as_camadas_da_propria_prancha() {
    let a = prancha_de(
        (100.0, 100.0),
        vec![segmento("SO-NA-A", 7, 25, (1.0, 1.0), (9.0, 9.0))],
    );
    let b = prancha_de(
        (100.0, 100.0),
        vec![segmento("SO-NA-B", 7, 25, (1.0, 1.0), (9.0, 9.0))],
    );
    let tabela = tabela_abnt();
    let paginas = [
        PaginaDoPdf {
            prancha: &a,
            tabela: &tabela,
        },
        PaginaDoPdf {
            prancha: &b,
            tabela: &tabela,
        },
    ];
    let separados = gerar_pdfs_separados(&paginas, &OpcoesDoPdf::default()).unwrap();
    assert_eq!(ler(&separados[0]).ocgs, vec!["SO-NA-A"]);
    assert_eq!(ler(&separados[1]).ocgs, vec!["SO-NA-B"]);
    let junto = gerar_pdf(&paginas, &OpcoesDoPdf::default()).unwrap();
    assert_eq!(ler(&junto).ocgs, vec!["SO-NA-A", "SO-NA-B"]);
    // Cada página só enxerga as camadas que usa.
    assert_eq!(ler(&junto).paginas[1].camadas_dos_recursos, vec!["SO-NA-B"]);
}

#[test]
fn data_com_dia_que_nao_existe_no_mes_e_ignorada_com_aviso() {
    // [O2] 31/02 passava na conferência (só olhava 1 a 31). Bissexto: 29/02/2024 e 2000 existem;
    // 1900 e 2026 não.
    let p = prancha_de((100.0, 100.0), vec![]);
    let tabela = tabela_abnt();
    let gera = |ano: u16, mes: u8, dia: u8| {
        gerar_pdf(
            &[PaginaDoPdf {
                prancha: &p,
                tabela: &tabela,
            }],
            &OpcoesDoPdf {
                metadados: MetadadosDoPdf {
                    data: Some(DataDoPdf {
                        ano,
                        mes,
                        dia,
                        hora: 12,
                        minuto: 0,
                        segundo: 0,
                    }),
                    ..MetadadosDoPdf::default()
                },
                ..OpcoesDoPdf::default()
            },
        )
        .unwrap()
    };
    for (ano, mes, dia) in [
        (2026, 2, 31),
        (2026, 4, 31),
        (2026, 2, 29),
        (1900, 2, 29),
        (2026, 11, 31),
        (2026, 6, 0),
    ] {
        let s = gera(ano, mes, dia);
        assert_eq!(s.avisos.len(), 1, "{dia}/{mes}/{ano}: {:?}", s.avisos);
        assert!(ler(&s).informacao.unwrap().pega("CreationDate").is_none());
    }
    for (ano, mes, dia) in [
        (2024, 2, 29),
        (2000, 2, 29),
        (2026, 2, 28),
        (2026, 4, 30),
        (2026, 12, 31),
    ] {
        let s = gera(ano, mes, dia);
        assert!(s.avisos.is_empty(), "{dia}/{mes}/{ano}: {:?}", s.avisos);
        assert!(ler(&s).informacao.unwrap().pega("CreationDate").is_some());
    }
}

#[test]
fn data_invalida_nos_metadados_e_ignorada_com_aviso() {
    let p = prancha_de((100.0, 100.0), vec![]);
    let tabela = tabela_abnt();
    let s = gerar_pdf(
        &[PaginaDoPdf {
            prancha: &p,
            tabela: &tabela,
        }],
        &OpcoesDoPdf {
            metadados: MetadadosDoPdf {
                data: Some(DataDoPdf {
                    ano: 2026,
                    mes: 13,
                    dia: 1,
                    hora: 0,
                    minuto: 0,
                    segundo: 0,
                }),
                titulo: Some(String::new()),
                ..MetadadosDoPdf::default()
            },
            ..OpcoesDoPdf::default()
        },
    )
    .unwrap();
    assert_eq!(s.avisos.len(), 1);
    let d = ler(&s);
    let info = d.informacao.unwrap();
    assert!(info.pega("CreationDate").is_none() && info.pega("Title").is_none());
}
