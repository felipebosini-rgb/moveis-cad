//! Provas da revisão do PR 3 com o simulador de revisão (`comum::simulador_de_revisao`): uma grade
//! de alturas da chapa inteira, independente da conta de produção. Cada caso direcionado vira um
//! teste: a trajetória ou sai sem defeito (nada cortado onde não se devia, nada sobrando, sem
//! mergulho em cheio, sem avanço errado na descida, sem peça vizinha cortada), ou é recusada com a
//! trava certa. Nunca sai trajetória silenciosamente errada.

mod comum;

use comum::simulador_de_revisao::{defeitos, erros, exige_limpo, exige_limpo_com_celula, provar};
use comum::{mm, projeto_de_pecas_com_usinagens, projeto_de_uma_peca};
use fabricacao::maquina::{ConfigCorte, EixoDaMesa, SentidoDoCorte};
use fabricacao::perfil::{ConfigNesting, SobraSaiEm};
use fabricacao::trajetoria::{Trajetorias, trajetorias_do_projeto};
use fabricacao::{Perfil, perfis_de_fabrica};
use modelo::{
    Chapa, Face, Fitas, Material, OrigemUsinagem, Ponto2, Projeto, TipoMaterial, Usinagem,
};

const O: OrigemUsinagem = OrigemUsinagem::Manual;

/// Perfil dos testes: o de furos com o cadastro de máquina e o arranjo livre da fresa de contorno.
fn perfil() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.maquina = Some(comum::cadastro_de_maquina());
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    p
}

fn com(mut p: Perfil, f: impl FnOnce(&mut Perfil)) -> Perfil {
    f(&mut p);
    p
}

fn corte(p: &mut Perfil) -> &mut ConfigCorte {
    p.maquina
        .as_mut()
        .and_then(|m| m.corte.as_mut())
        .expect("o cadastro de teste tem corte")
}

/// A ferramenta de posição `pos` do cadastro de teste.
fn ferr(p: &mut Perfil, pos: u32) -> &mut fabricacao::maquina::Ferramenta {
    p.maquina
        .as_mut()
        .expect("cadastro")
        .ferramentas
        .iter_mut()
        .find(|f| f.posicao == pos)
        .expect("ferramenta do teste")
}

fn pts(p: &[(f64, f64)]) -> Vec<Ponto2> {
    p.iter().map(|&(x, y)| Ponto2::novo(mm(x), mm(y))).collect()
}

fn rasgo(a: (f64, f64), b: (f64, f64), largura: f64, prof: f64) -> Usinagem {
    Usinagem::Rasgo {
        face: Face::Principal,
        de: Ponto2::novo(mm(a.0), mm(a.1)),
        ate: Ponto2::novo(mm(b.0), mm(b.1)),
        largura: mm(largura),
        profundidade: mm(prof),
        origem: O,
    }
}

fn rebaixo(p: &[(f64, f64)], prof: f64) -> Usinagem {
    Usinagem::Rebaixo {
        face: Face::Principal,
        contorno: pts(p),
        profundidade: mm(prof),
        origem: O,
    }
}

fn recorte(p: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pts(p),
        origem: O,
        fita: None,
    }
}

fn furo(x: f64, y: f64, d: f64, prof: f64, passante: bool) -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(prof),
        passante,
        escareado: false,
        origem: O,
    }
}

fn ret(x: f64, y: f64, w: f64, h: f64) -> Vec<(f64, f64)> {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

fn nmov(t: &Trajetorias) -> usize {
    t.chapas
        .iter()
        .flat_map(|c| &c.operacoes)
        .map(|o| o.movimentos.len())
        .sum()
}

/// A trajetória é recusada, e a recusa traz o código dado.
fn recusa(nome: &str, pr: &Projeto, p: &Perfil, codigo: &str) {
    let t = trajetorias_do_projeto(pr, p);
    assert!(t.chapas.is_empty(), "{nome}: saiu sem recusar");
    assert!(
        erros(&t).iter().any(|e| e.starts_with(codigo)),
        "{nome}: esperava {codigo}, veio {:?}",
        erros(&t)
    );
}

/// Trajetória de uma só peça de `comprimento` por `largura` com as usinagens dadas.
fn uma(usinagens: Vec<Usinagem>, comprimento: f64, largura: f64, espessura: f64) -> Projeto {
    projeto_de_uma_peca(usinagens, comprimento, largura, espessura)
}

/// Peças iguais com usinagens próprias, na chapa de 400 x 300.
fn pecas(usinagens: Vec<Vec<Usinagem>>) -> Projeto {
    projeto_de_pecas_com_usinagens(usinagens, 300.0, 100.0, 18.0)
}

// ---------------------------------------------------------------------------------------------
// M2: a oval com pontos de sobra não pode derrubar o programa em debug.
// ---------------------------------------------------------------------------------------------

/// Oval (polígono de `m` pontos de `a` por `b` mm) no centro (200, 100).
fn oval(a: f64, b: f64, m: usize) -> Vec<(f64, f64)> {
    (0..m)
        .map(|k| {
            let t = k as f64 / m as f64 * std::f64::consts::TAU;
            (200.0 + a / 2.0 * t.cos(), 100.0 + b / 2.0 * t.sin())
        })
        .collect()
}

#[test]
fn oval_que_derrubava_a_biblioteca_em_debug_sai_limpa() {
    // A `cavalier_contours` tinha um `debug_assert` que entrava em pânico nesta oval. O perfil de
    // dependências do Cargo.toml desliga essa asserção; o teste roda com o perfil de teste.
    for (a, b, m, rebaixo_de_oval) in [
        (68.0, 82.0, 64, false),
        (66.0, 88.0, 72, true),
        (90.0, 118.0, 64, true),
    ] {
        let c = oval(a, b, m);
        let u = if rebaixo_de_oval {
            rebaixo(&c, 5.0)
        } else {
            recorte(&c)
        };
        let pr = uma(vec![u], 400.0, 200.0, 18.0);
        let p = com(perfil(), |p| {
            if !rebaixo_de_oval {
                corte(p).area_da_peca_pequena = 1000;
                corte(p).pele = mm(1.0);
            }
        });
        exige_limpo(&format!("oval {a}x{b} {m} pontos"), &pr, &p);
    }
}

// ---------------------------------------------------------------------------------------------
// M4: passada muito pequena é erro de cadastro, não trava a trajetória.
// ---------------------------------------------------------------------------------------------

#[test]
fn passada_de_menos_de_um_decimo_de_mm_e_pf001() {
    // Passada de 0,01 mm fazia 1,5 milhão de movimentos (37 s). Agora o perfil não valida.
    let p = com(perfil(), |p| ferr(p, 5).profundidade_por_passada = mm(0.01));
    let erros_do_perfil = p.validar();
    assert!(
        erros_do_perfil
            .iter()
            .any(|e| e.campo == "maquina.ferramentas[4].profundidade_por_passada"),
        "{erros_do_perfil:?}"
    );
    let pr = uma(
        vec![rebaixo(&ret(50.0, 50.0, 600.0, 400.0), 5.0)],
        700.0,
        500.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&pr, &p);
    assert!(t.chapas.is_empty());
    assert!(erros(&t).iter().any(|e| e.starts_with("PF001")));
    let passada_limite = com(perfil(), |p| ferr(p, 5).profundidade_por_passada = mm(0.1));
    assert!(passada_limite.validar().is_empty(), "0,1 mm é o limite");
}

// ---------------------------------------------------------------------------------------------
// B1 e I4: o furo em hélice desce em material com o avanço de entrada, pela rampa, e segue o
// sentido do cadastro (concordante: anti-horário no furo; discordante: horário).
// ---------------------------------------------------------------------------------------------

#[test]
fn helice_do_furo_desce_so_com_avanco_de_entrada() {
    // Furo de 15 com fresa de 12: a fresa descia em material com o avanço de corte (6000) e a
    // revisão mediu 4 mm em 9,4 mm de caminho. Com a rampa e o avanço de entrada, não.
    let pr = uma(
        vec![
            furo(60.0, 60.0, 15.0, 12.0, false),
            furo(150.0, 60.0, 12.5, 12.0, false),
            furo(60.0, 150.0, 12.01, 12.0, false),
            furo(150.0, 150.0, 35.0, 12.0, true),
        ],
        200.0,
        180.0,
        18.0,
    );
    let p = com(perfil(), |p| ferr(p, 4).diametro = mm(12.0));
    exige_limpo("hélice de furos com fresa de 12", &pr, &p);
}

#[test]
fn helice_do_furo_segue_o_sentido_do_cadastro() {
    for sentido in [SentidoDoCorte::Concordante, SentidoDoCorte::Discordante] {
        let pr = uma(
            vec![furo(100.0, 100.0, 35.0, 12.0, false)],
            200.0,
            200.0,
            18.0,
        );
        let p = com(perfil(), |p| {
            ferr(p, 4).diametro = mm(12.0);
            corte(p).sentido = sentido;
        });
        exige_limpo(&format!("hélice com {sentido:?}"), &pr, &p);
    }
}

#[test]
fn helice_do_furo_conferida_com_grade_de_0_1_mm() {
    // Furos de 12,5, 20 e 35 com fresa de 12 numa peça pequena (130 x 80), com grade de 0,1 mm: a
    // hélice de cada um desce com o avanço de entrada e o simulador não acusa nada.
    let pr = uma(
        vec![
            furo(25.0, 40.0, 12.5, 12.0, false),
            furo(60.0, 40.0, 20.0, 12.0, false),
            furo(105.0, 40.0, 35.0, 12.0, false),
        ],
        130.0,
        80.0,
        18.0,
    );
    let p = com(perfil(), |p| ferr(p, 4).diametro = mm(12.0));
    exige_limpo_com_celula(
        "hélice de 12,5, 20 e 35 com fresa de 12, grade de 0,1",
        &pr,
        &p,
        0.1,
    );
}

// ---------------------------------------------------------------------------------------------
// I3: arco que acaba onde começou, lido como volta inteira.
// ---------------------------------------------------------------------------------------------

/// Quantos arcos da trajetória acabam no ponto de onde começaram (volta inteira para G2/G3).
fn arcos_de_volta_inteira(t: &Trajetorias) -> usize {
    let mut n = 0;
    for op in t.chapas.iter().flat_map(|c| &c.operacoes) {
        let mut atual = None;
        for m in &op.movimentos {
            let (x, y) = match *m {
                fabricacao::trajetoria::Movimento::Rapido { x, y, .. }
                | fabricacao::trajetoria::Movimento::Corte { x, y, .. }
                | fabricacao::trajetoria::Movimento::Arco { x, y, .. } => (x, y),
            };
            if matches!(m, fabricacao::trajetoria::Movimento::Arco { .. }) && atual == Some((x, y))
            {
                n += 1;
            }
            atual = Some((x, y));
        }
    }
    n
}

#[test]
fn rampa_que_acaba_perto_do_inicio_do_arco_nao_vira_volta_inteira() {
    // Peça de 39,999 x 30 com rampa de 20: o pedaço do arco saía com fim igual ao início, e G2/G3
    // leem um círculo de raio 3 com centro no canto da peça (cinco círculos na revisão).
    let casos = [
        (39.999, 30.0, 20.0),
        (40.0, 30.0, 20.0),
        (40.001, 30.0, 20.0),
        (30.0, 30.575, 20.0),
        (49.999, 30.0, 25.0),
    ];
    for (c, l, rampa) in casos {
        let pr = uma(vec![], c, l, 18.0);
        let p = com(perfil(), |p| corte(p).comprimento_da_rampa = mm(rampa));
        let t = trajetorias_do_projeto(&pr, &p);
        assert_eq!(
            arcos_de_volta_inteira(&t),
            0,
            "peça {c} x {l}, rampa {rampa}"
        );
        exige_limpo(&format!("peça {c} x {l} com rampa {rampa}"), &pr, &p);
    }
}

// ---------------------------------------------------------------------------------------------
// B5: a pele é o fundo que fica preso à chapa; a primeira volta vai até `espessura - pele`.
// ---------------------------------------------------------------------------------------------

/// Menor `z` (µm) dos movimentos de operações do tipo `tipo`.
fn fundo_do_tipo(t: &Trajetorias, tipo: fabricacao::trajetoria::TipoDeOperacao) -> Option<i64> {
    t.chapas
        .iter()
        .flat_map(|c| &c.operacoes)
        .filter(|o| o.tipo == tipo)
        .flat_map(|o| &o.movimentos)
        .map(|m| match *m {
            fabricacao::trajetoria::Movimento::Rapido { z, .. }
            | fabricacao::trajetoria::Movimento::Corte { z, .. }
            | fabricacao::trajetoria::Movimento::Arco { z, .. } => z,
        })
        .min()
}

#[test]
fn pele_deixa_a_espessura_dela_presa_a_chapa() {
    // Chapa de 18 com passar de 0,5 e pele de 0,5: a primeira volta vai a 17,5 mm e a volta leve, a
    // 18,5 mm. Sobram 0,5 mm presos (a pele). A revisão achou a peça solta, com pele de 0,0 mm.
    let pr = uma(vec![], 150.0, 100.0, 18.0);
    let p = com(perfil(), |p| {
        let c = corte(p);
        c.area_da_peca_pequena = 400;
        c.pele = mm(0.5);
        c.passar_da_chapa = mm(0.5);
    });
    let t = trajetorias_do_projeto(&pr, &p);
    assert!(!t.chapas.is_empty(), "{:?}", erros(&t));
    let primeira = fundo_do_tipo(&t, fabricacao::trajetoria::TipoDeOperacao::Contorno);
    assert_eq!(primeira, Some(-17_500), "a primeira volta para na pele");
    let leve = fundo_do_tipo(&t, fabricacao::trajetoria::TipoDeOperacao::SoltarPele);
    assert_eq!(leve, Some(-18_500), "a volta leve passa a chapa");
    exige_limpo("peça pequena com pele de 0,5", &pr, &p);
}

#[test]
fn pele_que_nao_e_menor_que_a_chapa_sai_sem_pele_com_fb022() {
    // Chapa de 3: a pele de 3 ou de 5 mm não deixa nada preso. A peça sai sem pele, com o aviso.
    for pele in [3.0, 5.0] {
        let pr = uma(vec![], 150.0, 100.0, 3.0);
        let p = com(perfil(), |p| {
            let c = corte(p);
            c.area_da_peca_pequena = 400;
            c.pele = mm(pele);
        });
        let t = trajetorias_do_projeto(&pr, &p);
        assert!(!t.chapas.is_empty(), "pele {pele}: {:?}", erros(&t));
        let aviso = t
            .verificacoes
            .iter()
            .find(|v| v.codigo == "FB022")
            .unwrap_or_else(|| panic!("pele {pele}: sem FB022"));
        assert!(aviso.mensagem.contains("pele"), "{}", aviso.mensagem);
        assert_eq!(
            fundo_do_tipo(&t, fabricacao::trajetoria::TipoDeOperacao::SoltarPele),
            None,
            "pele {pele}: não há volta leve"
        );
        exige_limpo(&format!("chapa de 3 com pele {pele}"), &pr, &p);
    }
}

// ---------------------------------------------------------------------------------------------
// B3 e B4: o alívio de canto só vai ao vértice real do desenho, e nunca sobre a borda da peça
// (nem fora dela, na ponta de rasgo aberto que a fresa passa).
// ---------------------------------------------------------------------------------------------

fn com_alivio(mut p: Perfil) -> Perfil {
    p.usinagem.alivio_de_canto = Some(mm(6.0));
    p
}

#[test]
fn alivio_no_rasgo_aberto_nao_corta_a_peca_vizinha() {
    // Rasgo de 13 de ponta a ponta numa peça e peças vizinhas sem rasgo, fresa do rasgo de 8, 10 e 12,
    // alívio ligado. A revisão achou a fresa de 12 entrando 1,76 mm na vizinha.
    let com_rasgo = || vec![rasgo((0.0, 50.0), (300.0, 50.0), 13.0, 8.0)];
    let pr = pecas(vec![
        vec![],
        com_rasgo(),
        vec![],
        com_rasgo(),
        vec![],
        com_rasgo(),
        vec![],
    ]);
    for d in [8.0, 10.0, 12.0] {
        let p = com_alivio(com(perfil(), |p| ferr(p, 5).diametro = mm(d)));
        exige_limpo(&format!("rasgo aberto com fresa {d}, vizinhas"), &pr, &p);
    }
}

#[test]
fn alivio_nao_passa_do_vertice_do_chanfro_arredondado_e_trapezio_largo() {
    // Provas da revisão (B4): o alívio ia ao vértice virtual de um canto que o desenho não tem, e a
    // fresa cortava a peça pronta (7,1 mm além do topo de 4 mm; canto chanfrado ou arredondado cortado
    // até o canto vivo). Com o vértice real como única referência, nenhum corte passa do desenho. A
    // sobra que fica no canto (fresa maior que o detalhe) é do teste de área (B2), não deste.
    let chanfro = vec![
        (100.0, 50.0),
        (200.0, 50.0),
        (200.0, 148.0),
        (198.0, 150.0),
        (100.0, 150.0),
    ];
    let mut arredondado = vec![(100.0, 50.0), (200.0, 50.0)];
    for k in 0..=8 {
        let a = f64::from(k) * std::f64::consts::FRAC_PI_2 / 8.0;
        arredondado.push((197.5 + 2.5 * a.cos(), 147.5 + 2.5 * a.sin()));
    }
    arredondado.push((100.0, 150.0));
    let trapezio = |topo: f64| {
        vec![
            (100.0, 50.0),
            (160.0, 50.0),
            (130.0 + topo / 2.0, 150.0),
            (130.0 - topo / 2.0, 150.0),
        ]
    };
    let p = com_alivio(perfil());
    // Entalhe de borda trapezoidal de topo 4 (o "entalhe de topo 4" de rev4.rs), na borda de cima de
    // uma chapa de 400 x 200: a boca de 60 mm na borda, o topo de 4 mm a 100 mm dentro. Tem de sair.
    let entalhe_de_topo_4 = vec![
        (100.0, 200.0),
        (160.0, 200.0),
        (132.0, 100.0),
        (128.0, 100.0),
    ];
    let casos = [
        ("chanfro de 2", chanfro),
        ("arredondado de 2,5", arredondado),
        ("entalhe de borda trapezoidal de topo 4", entalhe_de_topo_4),
    ];
    for (nome, c) in casos {
        let pr = uma(vec![recorte(&c)], 400.0, 200.0, 18.0);
        let t = trajetorias_do_projeto(&pr, &p);
        assert!(
            !t.chapas.is_empty(),
            "{nome}: a trajetória não saiu: {:?}",
            erros(&t)
        );
        let achados = provar(nome, &pr, &p, 0.25);
        let cortou_fora: Vec<&String> = achados
            .keys()
            .filter(|k| k.contains("CORTE NA PECA PRONTA"))
            .collect();
        assert!(
            cortou_fora.is_empty(),
            "{nome}: o alívio passou do desenho: {cortou_fora:?}"
        );
    }
    // Topo de 5 mm sob fresa de 8: o gargalo não deixa a fresa entrar, então a recusa (FB021) é a
    // saída certa. O rebaixo do entalhe de fundo 6 deixa sobra e vai para o teste de área (B2).
    recusa(
        "rebaixo trapézio de topo 5 com alívio",
        &uma(vec![rebaixo(&trapezio(5.0), 6.0)], 400.0, 200.0, 18.0),
        &p,
        "FB021",
    );
}

#[test]
fn entalhe_de_borda_de_topo_4_sai_com_o_redondo_da_fresa_nos_cantos() {
    // O topo de 4 é mais estreito que a fresa de 6, mas os lados abrem: a ponta fica a 1,46 mm da
    // fresa, dentro do meio raio de `ALCANCE_DO_CANTO_CURTO`. O alívio não age, porque a fresa não
    // chega a nenhum dos dois vértices do topo sem cortar o lado.
    let entalhe_de_topo_4 = vec![
        (100.0, 200.0),
        (160.0, 200.0),
        (132.0, 100.0),
        (128.0, 100.0),
    ];
    let pr = uma(vec![recorte(&entalhe_de_topo_4)], 400.0, 200.0, 18.0);
    exige_limpo("entalhe de borda de topo 4", &pr, &perfil());
}

#[test]
fn haltere_com_gargalo_de_4_mm_e_recusado_com_fb021() {
    // Recorte interno em haltere: o gargalo de 4 mm não deixa a fresa de 6 passar, e o caminho se
    // partia em dois. Antes, saía só um dos lados, com zero erros (B2).
    let haltere = vec![
        (100.0, 50.0),
        (130.0, 50.0),
        (130.0, 73.0),
        (140.0, 73.0),
        (140.0, 50.0),
        (170.0, 50.0),
        (170.0, 90.0),
        (140.0, 90.0),
        (140.0, 77.0),
        (130.0, 77.0),
        (130.0, 90.0),
        (100.0, 90.0),
    ];
    let pr = uma(vec![recorte(&haltere)], 400.0, 200.0, 18.0);
    recusa("haltere com gargalo de 4 mm", &pr, &perfil(), "FB021");
}

#[test]
fn entalhe_de_borda_de_5_por_50_com_fresa_de_6_e_recusado() {
    // Entalhe na borda de 5 mm de boca e 50 mm de fundo: a fresa de 6 não entra e o entalhe não sai.
    let entalhe = ret(0.0, 80.0, 50.0, 5.0);
    let pr = uma(vec![recorte(&entalhe)], 400.0, 200.0, 18.0);
    recusa("entalhe de borda de 5 por 50", &pr, &perfil(), "FB021");
}

#[test]
fn entalhe_em_t_com_boca_de_5_mm_e_recusado() {
    // Boca de 5 mm na borda e cabeça de 20 por 25 mm atrás dela: a cabeça inteira fica para trás.
    let t = vec![
        (0.0, 80.0),
        (30.0, 80.0),
        (30.0, 70.0),
        (50.0, 70.0),
        (50.0, 95.0),
        (30.0, 95.0),
        (30.0, 85.0),
        (0.0, 85.0),
    ];
    let pr = uma(vec![recorte(&t)], 400.0, 200.0, 18.0);
    recusa("entalhe em T com boca de 5 mm", &pr, &perfil(), "FB021");
}

#[test]
fn recorte_interno_de_6_mm_com_fresa_de_6_e_fenda_de_5_9_recusada() {
    // As fendas de 6 e de 6,02 mm saem limpas com a fresa de 6 (o raio é exato na de 6). A de 5,9 mm
    // é mais estreita que a fresa e tem de ser recusada com FB021.
    for (largura, o_que) in [(6.0, "6"), (6.02, "6,02")] {
        let fenda = ret(100.0, 50.0, 100.0, largura);
        let pr = uma(vec![recorte(&fenda)], 400.0, 200.0, 18.0);
        exige_limpo(&format!("recorte interno de {o_que} mm"), &pr, &perfil());
    }
    let fina = ret(100.0, 50.0, 100.0, 5.9);
    recusa(
        "recorte interno de 5,9 mm",
        &uma(vec![recorte(&fina)], 400.0, 200.0, 18.0),
        &perfil(),
        "FB021",
    );
}

#[test]
fn rebaixo_em_l_com_paredes_largas_sai_limpo() {
    // Com paredes de 20 mm ou mais, a fresa de 8 alcança tudo: o L sai sem erro e sem sobra. (O U
    // é do teste de mergulho, I5.)
    let l = vec![
        (100.0, 50.0),
        (220.0, 50.0),
        (220.0, 70.0),
        (120.0, 70.0),
        (120.0, 130.0),
        (100.0, 130.0),
    ];
    exige_limpo(
        "rebaixo em L com fresa de 8",
        &uma(vec![rebaixo(&l, 6.0)], 400.0, 200.0, 18.0),
        &perfil(),
    );
}

#[test]
fn trapezios_de_topo_4_2_1_em_rebaixo_com_fresa_de_8_sao_recusados_com_fb021() {
    // Rebaixo de trapézio com alívio ligado, fresa de 8 (a do rebaixo no cadastro de teste). Em todos,
    // o topo de 4, 2 ou 1 mm é mais estreito que a fresa: o gargalo não cabe, e a recusa é FB021.
    let p = com_alivio(perfil());
    for topo in [4.0, 2.0, 1.0] {
        let trapezio = vec![
            (100.0, 50.0),
            (160.0, 50.0),
            (130.0 + topo / 2.0, 150.0),
            (130.0 - topo / 2.0, 150.0),
        ];
        recusa(
            &format!("rebaixo trapézio de topo {topo} com alívio"),
            &uma(vec![rebaixo(&trapezio, 6.0)], 400.0, 200.0, 18.0),
            &p,
            "FB021",
        );
    }
}

#[test]
fn dente_de_5_por_7_num_rebaixo_grande_com_fresa_de_8_e_recusado() {
    // Rebaixo de 580 x 380 com um dente de 5 x 7 mm (a fresa de 8 não entra): o dente é um gargalo
    // e tem de ser recusado. A folga do FB021 não pode crescer com o perímetro e engolir o dente (I6).
    let rebaixo_com_dente = vec![
        (10.0, 10.0),
        (590.0, 10.0),
        (590.0, 390.0),
        (305.0, 390.0),
        (305.0, 397.0),
        (300.0, 397.0),
        (300.0, 390.0),
        (10.0, 390.0),
    ];
    let pr = uma(vec![rebaixo(&rebaixo_com_dente, 6.0)], 600.0, 400.0, 18.0);
    recusa(
        "rebaixo 600 x 400 com dente de 5 x 7",
        &pr,
        &perfil(),
        "FB021",
    );
}

#[test]
fn dente_de_7_por_15_num_rebaixo_de_1960_por_960_com_fresa_de_8_e_recusado() {
    let dente = vec![
        (10.0, 10.0),
        (1950.0, 10.0),
        (1950.0, 950.0),
        (1000.0, 950.0),
        (1000.0, 965.0),
        (993.0, 965.0),
        (993.0, 950.0),
        (10.0, 950.0),
    ];
    let pr = uma(vec![rebaixo(&dente, 6.0)], 1960.0, 960.0, 18.0);
    recusa(
        "rebaixo 1960 x 960 com dente de 7 x 15",
        &pr,
        &perfil(),
        "FB021",
    );
}

#[test]
fn rebaixo_em_u_com_fresa_de_8_nao_mergulha_em_cheio() {
    // Ao trocar de braço, a varredura não pode mergulhar reto em material cheio (26 mergulhos, os
    // primeiros de 4 mm em cheio, na prova da revisão). Reentra pela rampa sobre a volta (I5).
    let u = vec![
        (100.0, 50.0),
        (160.0, 50.0),
        (160.0, 110.0),
        (200.0, 110.0),
        (200.0, 50.0),
        (260.0, 50.0),
        (260.0, 140.0),
        (100.0, 140.0),
    ];
    exige_limpo(
        "rebaixo em U com fresa de 8",
        &uma(vec![rebaixo(&u, 6.0)], 400.0, 200.0, 18.0),
        &perfil(),
    );
}

#[test]
fn rebaixo_quadrado_de_28_004_com_rampa_de_500_nao_gira_em_anel_minusculo() {
    // Anel interno de 0,004 mm com rampa de 500 mm (312 mil movimentos, quase todos no mesmo ponto,
    // na prova da revisão). O anel que a volta de fora já cobre é descartado (M3). Limite folgado,
    // bem abaixo dos 312 mil.
    let quadrado = ret(50.0, 50.0, 28.004, 28.004);
    let mut p = perfil();
    corte(&mut p).comprimento_da_rampa = mm(500.0);
    corte(&mut p).passo_lateral = 25;
    let pr = uma(vec![rebaixo(&quadrado, 6.0)], 400.0, 200.0, 18.0);
    let t = trajetorias_do_projeto(&pr, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    let n = nmov(&t);
    assert!(n < 20_000, "o rebaixo deu {n} movimentos");
    exige_limpo("rebaixo quadrado de 28,004", &pr, &p);
}

#[test]
fn mesa_com_comprimento_da_chapa_em_y_aceita_chapa_de_2750_por_1850() {
    // Mesa de 1850 (X) por 2750 (Y), chapa de 2750 de comprimento no eixo Y: a peça cabe, e a fresa
    // não sai da mesa. O limite do lado comprido tem de ser o de Y (I2).
    let p = com(perfil(), |p| {
        let mesa = &mut p.maquina.as_mut().expect("maquina").mesa;
        mesa.tamanho_x = mm(1850.0);
        mesa.tamanho_y = mm(2750.0);
        mesa.comprimento_da_chapa_em = EixoDaMesa::Y;
    });
    // A peça de 2600 por 1700 chega até 2600 mm no eixo Y, bem além do lado curto (1850 mm) da mesa.
    let pr = uma(vec![], 2600.0, 1700.0, 18.0);
    let t = trajetorias_do_projeto(&pr, &p);
    assert!(erros(&t).is_empty(), "{:?}", t.verificacoes);
    assert!(!t.chapas.is_empty());
}

#[test]
fn furo_de_face_que_a_maquina_nao_usina_nao_vira_trajetoria() {
    // A face principal não está em `faces_usinadas`: o furo é de bancada (FB006) e a trajetória não
    // o fura, como o DXF também não desenha (M1).
    let pr = uma(vec![furo(50.0, 50.0, 8.0, 18.0, true)], 400.0, 200.0, 18.0);
    let p = com(perfil(), |p| p.usinagem.faces_usinadas = vec![Face::Verso]);
    let t = trajetorias_do_projeto(&pr, &p);
    assert!(
        t.verificacoes.iter().any(|v| v.codigo == "FB006"),
        "{:?}",
        t.verificacoes
    );
    assert!(
        fundo_do_tipo(&t, fabricacao::trajetoria::TipoDeOperacao::Furo).is_none(),
        "a trajetória furou uma face que a máquina não usina"
    );
}

/// Gerador de sementes fixas (um LCG de 64 bits): a mesma semente sorteia a mesma peça sempre.
struct Gerador(u64);

impl Gerador {
    fn proximo(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        // Meio milímetro, para as medidas não caírem em tolerância.
        ((a + (b - a) * self.proximo()) * 2.0).round() / 2.0
    }

    fn escolhe<T: Copy>(&mut self, opcoes: &[T]) -> T {
        let i = ((self.proximo() * opcoes.len() as f64) as usize).min(opcoes.len() - 1);
        opcoes[i]
    }
}

/// Uma peça da amostra: entalhe de borda, corte inclinado, rasgo aberto de borda a borda e fita nas
/// bordas. Os sorteios vêm de `rev4.rs` (entalhes de borda, trapézio de boca larga, lateral inclinada)
/// e de `rev3.rs` (rasgo aberto, fita nas bordas e faixa de borda). Devolve as usinagens e as fitas
/// (`[c1, c2, l1, l2]`).
fn peca_da_amostra(g: &mut Gerador, c: f64, l: f64, esp: f64) -> (Vec<Usinagem>, [bool; 4]) {
    let mut us = vec![];
    if g.proximo() < 0.6 {
        // Entalhe na borda de baixo: faixa reta ou trapézio de boca larga, de 30 a 90 mm de boca.
        let k = g.entre(30.0, 90.0);
        let x0 = g.entre(15.0, c - k - 15.0);
        let m = g.escolhe(&[20.0, 30.0, 50.0, 70.0]);
        let entalhe = if g.proximo() < 0.5 {
            ret(x0, 0.0, k, m)
        } else {
            vec![(x0, 0.0), (x0 + k, 0.0), (x0 + k - 10.0, m), (x0 + 10.0, m)]
        };
        us.push(recorte(&entalhe));
    }
    if g.proximo() < 0.5 {
        // Corte inclinado no canto de cima e da direita, como a lateral inclinada de `rev4.rs`.
        let (a, b) = (g.entre(60.0, 0.4 * c), g.entre(60.0, 0.4 * l));
        us.push(recorte(&[(c - a, l), (c, l - b), (c, l)]));
    }
    if g.proximo() < 0.6 {
        // Rasgo aberto de borda a borda, no meio da peça (`rev3.rs`). Largura menor que a fresa é recusa.
        let (largura, prof) = (g.escolhe(&[6.0, 8.0, 10.0, 12.0]), g.entre(2.0, esp - 2.0));
        us.push(rasgo((0.0, l / 2.0), (c, l / 2.0), largura, prof));
    }
    let fitas = [0; 4].map(|_| g.proximo() < 0.3);
    (us, fitas)
}

#[test]
fn amostra_de_sementes_fixas_tem_projetos_que_saem_e_nenhum_defeito_nos_que_saem() {
    // Amostra com sementes fixas: cada projeto tem de duas a quatro peças com entalhe de borda, corte
    // inclinado, fita e rasgo aberto, e espessura, fresa, rampa, passo, sentido, peça pequena, pele e
    // alívio sorteados. Cada projeto sai, ou é recusado com um código FB (contado abaixo). Nos que
    // saem não pode haver defeito no simulador, com grade de 0,5 mm (a do fuzz de `rev3.rs`, para
    // caber no tempo do teste em debug).
    const SEMENTES: u64 = 20;
    // Medido com as sementes fixas: 16 de 20 saem; as 4 recusas são FB021 (rasgo de 6 mm com a única
    // fresa de uso rasgo de 8 mm, que não entra), e nenhum dos 16 que saem tem defeito.
    const MINIMO_QUE_SAEM: usize = 16;
    let mut saiu = 0;
    let mut recusados: Vec<String> = vec![];
    let mut defeitos_achados: Vec<String> = vec![];
    for semente in 1..=SEMENTES {
        let mut g = Gerador(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let esp = g.escolhe(&[15.0, 18.0]);
        let (c, l) = (g.entre(300.0, 450.0), g.entre(200.0, 350.0));
        let n = 2 + (g.proximo() * 3.0) as usize;
        let (mut pecas, mut fitas) = (vec![], vec![]);
        for _ in 0..n {
            let (us, f) = peca_da_amostra(&mut g, c, l, esp);
            pecas.push(us);
            fitas.push(f);
        }
        let pr = com_bordas(projeto_de_pecas_com_usinagens(pecas, c, l, esp), &fitas);
        let mut p = perfil();
        ferr(&mut p, 5).diametro = mm(g.escolhe(&[6.0, 8.0]));
        let alivio = g.proximo() < 0.35;
        if alivio {
            p.usinagem.alivio_de_canto = Some(mm(6.0));
        }
        let cfg = corte(&mut p);
        cfg.comprimento_da_rampa = mm(g.escolhe(&[5.0, 20.0, 50.0]));
        cfg.passo_lateral = g.escolhe(&[20u8, 40, 50]);
        cfg.sentido = g.escolhe(&[SentidoDoCorte::Concordante, SentidoDoCorte::Discordante]);
        cfg.area_da_peca_pequena = g.escolhe(&[0, 60]);
        cfg.pele = mm(g.escolhe(&[0.0, 1.5]));
        let t = trajetorias_do_projeto(&pr, &p);
        if t.chapas.is_empty() {
            let codigo = erros(&t)
                .first()
                .and_then(|e| e.split(' ').next().map(str::to_string))
                .unwrap_or_default();
            assert!(
                codigo.starts_with("FB"),
                "semente {semente}: recusado sem código FB: {:?}",
                erros(&t)
            );
            let motivo: String = erros(&t).join(" | ").chars().take(160).collect();
            recusados.push(format!("semente {semente}: {motivo}"));
        } else {
            saiu += 1;
            let achados = provar(&format!("amostra semente {semente}"), &pr, &p, 0.5);
            for d in defeitos(&achados, alivio) {
                defeitos_achados.push(format!("semente {semente}: {d}"));
            }
        }
    }
    println!("amostra: {saiu} de {SEMENTES} projetos saíram; recusados: {recusados:?}");
    assert!(
        defeitos_achados.is_empty(),
        "projetos que saíram com defeito: {defeitos_achados:#?}"
    );
    assert!(
        saiu >= MINIMO_QUE_SAEM,
        "{saiu} de {SEMENTES} projetos saíram, abaixo do mínimo de {MINIMO_QUE_SAEM}; recusados: {recusados:#?}"
    );
}

// ---------------------------------------------------------------------------------------------
// I1: rasgo e rebaixo que vão até a fita partem da geometria já recortada pelo contorno de corte
// (`plano_dxf::planejar`), e não das medidas finais cruas.
// ---------------------------------------------------------------------------------------------

/// Põe fita nas bordas marcadas (`[c1, c2, l1, l2]`) de cada peça do projeto, em `ordem` das peças.
/// A fita tem 1 mm: a ponta do rasgo ou do rebaixo que vai até a borda cai nela.
fn com_bordas(mut p: Projeto, bordas: &[[bool; 4]]) -> Projeto {
    let ids: Vec<_> = p.chapas().iter().map(|(i, _)| i).collect();
    p.transacao("fitas da peça de teste", |tx| {
        let fita = tx.inserir(Material {
            nome: "Fita 1".into(),
            codigo: "FITA1".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: mm(22.0),
                espessura: mm(1.0),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        for (id, b) in ids.iter().zip(bordas) {
            let com = |on: bool| on.then_some(fita);
            tx.alterar(*id, |ch: &mut Chapa| {
                ch.fitas = Fitas {
                    c1: com(b[0]),
                    c2: com(b[1]),
                    l1: com(b[2]),
                    l2: com(b[3]),
                };
            })?;
        }
        Ok(())
    })
    .expect("fitas da peça de teste");
    p
}

#[test]
fn rasgo_que_vai_ate_a_fita_sai_com_a_boca_inteira() {
    // Rasgo de 6,5 de ponta a ponta, com fita nas pontas: a fresa de 5 e a de 6 cortam a boca toda.
    for d in [5.0, 6.0] {
        let p = com(perfil(), |p| ferr(p, 5).diametro = mm(d));
        let pr = com_bordas(
            uma(
                vec![rasgo((0.0, 540.0), (720.0, 540.0), 6.5, 8.0)],
                720.0,
                560.0,
                18.0,
            ),
            &[[true, false, true, true]],
        );
        exige_limpo(&format!("rasgo 6,5 ate a fita, fresa {d}"), &pr, &p);
    }
}

#[test]
fn rasgo_de_12_5_e_rebaixo_aberto_na_borda_com_fita_saem_sem_resto() {
    let p = com(perfil(), |p| ferr(p, 5).diametro = mm(12.0));
    let pr = com_bordas(
        uma(
            vec![rasgo((0.0, 540.0), (720.0, 540.0), 12.5, 8.0)],
            720.0,
            560.0,
            18.0,
        ),
        &[[true, false, true, true]],
    );
    exige_limpo("rasgo 12,5 com fresa de 12 ate a fita", &pr, &p);
    let pr = com_bordas(
        uma(
            vec![rebaixo(&ret(0.0, 100.0, 60.0, 100.0), 6.0)],
            720.0,
            560.0,
            18.0,
        ),
        &[[true, true, true, true]],
    );
    exige_limpo("rebaixo aberto na borda com fita, fresa de 12", &pr, &p);
}

#[test]
fn sobra_dividida_mantem_o_rasgo_no_lugar_da_peca() {
    let mut p = com(perfil(), |p| ferr(p, 5).diametro = mm(6.0));
    p.medidas.sobra_esquadrejar = mm(3.0);
    p.medidas.sobra_sai_em = SobraSaiEm::Dividida;
    let pr = com_bordas(
        uma(
            vec![rasgo((0.0, 540.0), (720.0, 540.0), 6.5, 8.0)],
            720.0,
            560.0,
            18.0,
        ),
        &[[true, false, true, true]],
    );
    exige_limpo("sobra dividida com rasgo ate a fita", &pr, &p);
}

#[test]
fn peca_girada_com_rasgo_ate_a_fita_sai_sem_resto() {
    let pecas: Vec<Vec<Usinagem>> = (0..8)
        .map(|_| vec![rasgo((0.0, 540.0), (720.0, 540.0), 6.5, 8.0)])
        .collect();
    let pr = com_bordas(
        projeto_de_pecas_com_usinagens(pecas, 720.0, 560.0, 18.0),
        &[[true, false, true, true]; 8],
    );
    let p = com(perfil(), |p| ferr(p, 5).diametro = mm(6.0));
    let t = trajetorias_do_projeto(&pr, &p);
    let girada = t
        .plano
        .as_ref()
        .is_some_and(|pl| pl.chapas.iter().any(|c| c.pecas.iter().any(|pc| pc.girada)));
    assert!(
        girada,
        "o arranjo não girou nenhuma peça: o caso não foi exercido"
    );
    exige_limpo("peças giradas com rasgo ate a fita", &pr, &p);
}

// ---------------------------------------------------------------------------------------------
// Terceira rodada, R2: a reentrada desce reto até o topo da passada (já limpo) e só então rampa.
// Nenhuma descida em material pode ser mais inclinada que passada / rampa do cadastro.
// ---------------------------------------------------------------------------------------------

/// O perfil de teste com a altura segura dada (mm).
fn com_altura_segura(mut p: Perfil, altura: f64) -> Perfil {
    p.maquina.as_mut().expect("maquina").mesa.altura_segura = mm(altura);
    p
}

#[test]
fn r2_rebaixo_em_u_nao_desce_mais_inclinado_que_a_rampa_com_altura_segura_10_30_e_50() {
    // Rebaixo em U com fresa de 8 e rampa de 20 (o cadastro dá 14 graus). A altura segura não pode
    // mudar a inclinação da reentrada: antes a rampa começava no alto e a fresa descia quase a pique.
    let u = vec![
        (100.0, 50.0),
        (160.0, 50.0),
        (160.0, 110.0),
        (200.0, 110.0),
        (200.0, 50.0),
        (260.0, 50.0),
        (260.0, 140.0),
        (100.0, 140.0),
    ];
    for altura in [10.0, 30.0, 50.0] {
        exige_limpo(
            &format!("R2, rebaixo em U com altura segura de {altura} mm"),
            &uma(vec![rebaixo(&u, 6.0)], 400.0, 200.0, 18.0),
            &com_altura_segura(perfil(), altura),
        );
    }
}

#[test]
fn r2_miolo_pequeno_em_u_passante_em_18_mm_nao_desce_mais_inclinado_que_a_rampa() {
    // Miolo pequeno em U, passante em 18 mm: a varredura tira o miolo inteiro, e a reentrada também
    // desce reto até o topo da passada antes de rampar.
    let miolo = vec![
        (100.0, 50.0),
        (118.0, 50.0),
        (118.0, 80.0),
        (130.0, 80.0),
        (130.0, 50.0),
        (146.0, 50.0),
        (146.0, 90.0),
        (100.0, 90.0),
    ];
    let mut p = perfil();
    corte(&mut p).area_da_peca_pequena = 100_000;
    exige_limpo(
        "R2, miolo pequeno em U passante em 18 mm",
        &uma(vec![recorte(&miolo)], 400.0, 200.0, 18.0),
        &p,
    );
}

// ---------------------------------------------------------------------------------------------
// Terceira rodada, R5 e R7: escolha da fresa de contorno e mensagens da trajetória.
// ---------------------------------------------------------------------------------------------

/// O perfil de teste com uma fresa de contorno de 4 mm depois da de 6 (cadastro em ordem: [6, 4]).
/// A de 4 mm tem a posição 6.
fn com_fresa_de_contorno_de_4(mut p: Perfil) -> Perfil {
    let maquina = p.maquina.as_mut().expect("maquina");
    let mut f = maquina
        .ferramentas
        .iter()
        .find(|f| f.posicao == 1)
        .expect("a fresa 6 do cadastro de teste")
        .clone();
    f.posicao = 6;
    f.nome = "Fresa 4 contorno".into();
    f.diametro = mm(4.0);
    f.usos = vec![fabricacao::maquina::UsoDaFresa::Contorno];
    maquina.ferramentas.push(f);
    p
}

/// As posições das ferramentas usadas pelas operações do tipo dado, na ordem da trajetória.
fn ferramentas_do_tipo(
    pr: &Projeto,
    p: &Perfil,
    tipo: fabricacao::trajetoria::TipoDeOperacao,
) -> Vec<u32> {
    trajetorias_do_projeto(pr, p)
        .chapas
        .iter()
        .flat_map(|c| &c.operacoes)
        .filter(|o| o.tipo == tipo)
        .map(|o| o.ferramenta)
        .collect()
}

#[test]
fn r5_entalhe_de_borda_de_5_por_50_com_fresas_6_e_4_sai_com_a_de_4_no_contorno() {
    // A fresa de 6 não faz o entalhe de 5 por 50; a de 4, a seguinte do cadastro, faz. O contorno
    // inteiro usa uma fresa só: a de 4 (posição 6).
    use fabricacao::trajetoria::TipoDeOperacao;
    let p = com_fresa_de_contorno_de_4(perfil());
    let pr = uma(
        vec![recorte(&ret(0.0, 80.0, 50.0, 5.0))],
        400.0,
        200.0,
        18.0,
    );
    exige_limpo(
        "R5, entalhe de borda de 5 por 50 com fresas [6, 4]",
        &pr,
        &p,
    );
    assert_eq!(
        ferramentas_do_tipo(&pr, &p, TipoDeOperacao::Contorno),
        vec![6]
    );
}

#[test]
fn r5_recorte_interno_de_5_por_50_com_fresas_6_e_4_sai_com_a_de_4_so_nele() {
    // O recorte interno tenta as fresas de contorno em ordem, como o rebaixo: a de 6 não entra, a de 4
    // entra. O contorno da peça continua com a de 6 (é reto e sai com ela).
    use fabricacao::trajetoria::TipoDeOperacao;
    let p = com_fresa_de_contorno_de_4(perfil());
    let pr = uma(
        vec![recorte(&ret(100.0, 100.0, 50.0, 5.0))],
        400.0,
        200.0,
        18.0,
    );
    exige_limpo("R5, recorte interno de 5 por 50 com fresas [6, 4]", &pr, &p);
    assert_eq!(
        ferramentas_do_tipo(&pr, &p, TipoDeOperacao::Recorte),
        vec![6]
    );
    assert_eq!(
        ferramentas_do_tipo(&pr, &p, TipoDeOperacao::Contorno),
        vec![1]
    );
}

#[test]
fn r5_fb021_de_fresa_que_nao_entra_diz_o_tamanho_da_fresa_e_o_que_fazer() {
    // Com só a fresa de 6, o entalhe de 5 por 50 é FB021, e a mensagem diz o tamanho da fresa e o que
    // fazer: usar fresa menor ou alargar o desenho.
    let pr = uma(
        vec![recorte(&ret(0.0, 80.0, 50.0, 5.0))],
        400.0,
        200.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&pr, &perfil());
    let msg = erros(&t).join(" | ");
    assert!(msg.starts_with("FB021"), "{msg}");
    assert!(msg.contains("6 mm"), "{msg}");
    assert!(
        msg.contains("fresa menor") && msg.contains("alargue"),
        "{msg}"
    );
}

#[test]
fn r7_rasgo_sem_uso_na_fresa_que_serve_diz_largura_profundidade_e_que_basta_marcar_o_uso() {
    // Rasgo de 6 mm de largura e 5 de profundidade, e nenhuma fresa do cadastro com o uso rasgo. A
    // fresa de 6 serve (diâmetro e comprimento), só falta o uso: a mensagem diz isso.
    let mut p = perfil();
    ferr(&mut p, 5).usos = vec![fabricacao::maquina::UsoDaFresa::Rebaixo];
    let pr = uma(
        vec![rasgo((50.0, 50.0), (150.0, 50.0), 6.0, 5.0)],
        400.0,
        200.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&pr, &p);
    let msg = erros(&t).join(" | ");
    assert!(msg.starts_with("FB020"), "{msg}");
    assert!(
        msg.contains("6 mm de largura") && msg.contains("5 mm de profundidade"),
        "{msg}"
    );
    assert!(
        msg.contains("Fresa 6") && msg.contains("marcar o uso rasgo"),
        "{msg}"
    );
}

#[test]
fn r7_rebaixo_sem_uso_na_fresa_que_serve_diz_largura_profundidade_e_que_basta_marcar_o_uso() {
    // Rebaixo de 30 mm de menor lado e 5 de profundidade, sem fresa do uso rebaixo: a de 6 serve e
    // só falta o uso.
    let mut p = perfil();
    ferr(&mut p, 5).usos = vec![fabricacao::maquina::UsoDaFresa::Rasgo];
    let pr = uma(
        vec![rebaixo(&ret(100.0, 50.0, 60.0, 30.0), 5.0)],
        400.0,
        200.0,
        18.0,
    );
    let t = trajetorias_do_projeto(&pr, &p);
    let msg = erros(&t).join(" | ");
    assert!(msg.starts_with("FB020"), "{msg}");
    assert!(
        msg.contains("30 mm de largura") && msg.contains("5 mm de profundidade"),
        "{msg}"
    );
    assert!(
        msg.contains("Fresa 6") && msg.contains("marcar o uso rebaixo"),
        "{msg}"
    );
}

// ---------------------------------------------------------------------------------------------
// Terceira rodada, R1 a R4: o que a fresa não alcança sai pela classificação de cada região que
// sobra, e não pela soma das áreas contra a fórmula do canto. Canto redondo ou chanfrado menor que
// a fresa sai; gargalo, bico e fenda recusados com FB021.
// ---------------------------------------------------------------------------------------------

/// Canto de um retângulo nos quatro vértices: arredondado (raio) ou chanfrado (cateto).
#[derive(Clone, Copy)]
enum CantoDoRetangulo {
    Redondo(f64),
    Chanfro(f64),
}

/// Contorno de um retângulo (x0, y0, w, h) com os quatro cantos dados, em 8 segmentos por arco.
fn retangulo_com_cantos(
    x0: f64,
    y0: f64,
    w: f64,
    h: f64,
    canto: CantoDoRetangulo,
) -> Vec<(f64, f64)> {
    let (x1, y1) = (x0 + w, y0 + h);
    match canto {
        CantoDoRetangulo::Chanfro(c) => vec![
            (x0 + c, y0),
            (x1 - c, y0),
            (x1, y0 + c),
            (x1, y1 - c),
            (x1 - c, y1),
            (x0 + c, y1),
            (x0, y1 - c),
            (x0, y0 + c),
        ],
        CantoDoRetangulo::Redondo(r) => {
            let arcos = [
                ((x0 + r, y0 + r), 180.0),
                ((x1 - r, y0 + r), 270.0),
                ((x1 - r, y1 - r), 0.0),
                ((x0 + r, y1 - r), 90.0),
            ];
            let mut v = Vec::new();
            for ((cx, cy), a0) in arcos {
                for k in 0..=8 {
                    let a = (a0 + 90.0 * k as f64 / 8.0_f64).to_radians();
                    v.push((cx + r * a.cos(), cy + r * a.sin()));
                }
            }
            v
        }
    }
}

/// Canto de 50 mm arredondado de um retângulo de 50 por 50 no canto (0, 0) de uma peça: o entalhe
/// é o que sobra do canto fora do arco (R50).
fn entalhe_de_canto_r50() -> Vec<(f64, f64)> {
    let mut v = vec![(0.0, 0.0), (50.0, 0.0)];
    for k in 0..=16 {
        let a = (270.0 - 90.0 * k as f64 / 16.0_f64).to_radians();
        v.push((50.0 + 50.0 * a.cos(), 50.0 + 50.0 * a.sin()));
    }
    v
}

#[test]
fn r1_tabela_de_entalhes_de_borda_sai_limpa() {
    // A tabela da revisão, com fresa de 6 na peça de 400 x 300. Cada entalhe encosta na borda e
    // tem o canto que a fresa deixa para trás: nenhum deles pode mais dar FB021 (era o FB019 falso).
    let entalhes: Vec<(&str, Vec<(f64, f64)>)> = vec![
        (
            "corte de 45 graus no canto, 90 x 90",
            vec![(0.0, 0.0), (90.0, 0.0), (0.0, 90.0)],
        ),
        ("canto reto 90 x 70", ret(0.0, 0.0, 90.0, 70.0)),
        (
            "corte de canto 90 x 70",
            vec![(0.0, 0.0), (90.0, 0.0), (0.0, 70.0)],
        ),
        (
            "lateral inclinada 300 x 150",
            vec![(0.0, 0.0), (300.0, 0.0), (0.0, 150.0)],
        ),
        ("canto arredondado R50", entalhe_de_canto_r50()),
        ("faixa de 2 mm na borda toda", ret(0.0, 0.0, 400.0, 2.0)),
        ("faixa de 2 x 100 na borda", ret(100.0, 0.0, 100.0, 2.0)),
    ];
    for (nome, entalhe) in entalhes {
        let pr = uma(vec![recorte(&entalhe)], 400.0, 300.0, 18.0);
        exige_limpo(&format!("R1, {nome}"), &pr, &perfil());
    }
}

#[test]
fn r1_cantos_de_recorte_200_por_100_com_fresa_de_6_saem_limpos() {
    // Recorte interno de 200 x 100 com fresa de 6: os cantos R1, R2, R2,5 e R3 e os chanfros de 1 e
    // 2 saem limpos. A fresa de 6 não entra no canto R1, e o que sobra é o canto da fórmula.
    let cantos = [
        ("R1", CantoDoRetangulo::Redondo(1.0)),
        ("R2", CantoDoRetangulo::Redondo(2.0)),
        ("R2,5", CantoDoRetangulo::Redondo(2.5)),
        ("R3", CantoDoRetangulo::Redondo(3.0)),
        ("chanfro 1", CantoDoRetangulo::Chanfro(1.0)),
        ("chanfro 2", CantoDoRetangulo::Chanfro(2.0)),
    ];
    for (nome, canto) in cantos {
        let recorte_com_canto = retangulo_com_cantos(100.0, 50.0, 200.0, 100.0, canto);
        let pr = uma(vec![recorte(&recorte_com_canto)], 400.0, 300.0, 18.0);
        exige_limpo(
            &format!("R1, recorte 200 x 100 com canto {nome}"),
            &pr,
            &perfil(),
        );
    }
}

#[test]
fn r1_cantos_de_rebaixo_200_por_100_com_fresa_de_12_saem_limpos() {
    // Rebaixo de 200 x 100 com fresa de 12 (a de rebaixo do cadastro de teste): R2, R3 e R5 nos
    // cantos. Eram recusados com FB019 falso.
    let mut p = perfil();
    ferr(&mut p, 5).diametro = mm(12.0);
    let cantos = [
        ("R2", CantoDoRetangulo::Redondo(2.0)),
        ("R3", CantoDoRetangulo::Redondo(3.0)),
        ("R5", CantoDoRetangulo::Redondo(5.0)),
    ];
    for (nome, canto) in cantos {
        let rebaixo_com_canto = retangulo_com_cantos(100.0, 50.0, 200.0, 100.0, canto);
        let pr = uma(vec![rebaixo(&rebaixo_com_canto, 6.0)], 400.0, 300.0, 18.0);
        exige_limpo(
            &format!("R1, rebaixo 200 x 100 com canto {nome}, fresa de 12"),
            &pr,
            &p,
        );
    }
}

#[test]
fn r1_rebaixo_triangular_no_canto_e_faixa_de_10_na_borda_com_fresa_de_12_saem_limpos() {
    // Os dois rebaixos abertos na borda que davam FB019 falso: triângulo no canto e faixa de 10 mm
    // ao longo da borda, com fresa de 12 (a faixa é mais estreita que a fresa, e a borda a deixa
    // entrar pelo lado de fora da peça).
    let mut p = perfil();
    ferr(&mut p, 5).diametro = mm(12.0);
    let triangulo = vec![(0.0, 0.0), (60.0, 0.0), (0.0, 60.0)];
    let pr = uma(vec![rebaixo(&triangulo, 6.0)], 400.0, 300.0, 18.0);
    exige_limpo("R1, rebaixo triangular no canto com fresa de 12", &pr, &p);
    let faixa = ret(50.0, 0.0, 300.0, 10.0);
    let pr = uma(vec![rebaixo(&faixa, 6.0)], 400.0, 300.0, 18.0);
    exige_limpo(
        "R1, rebaixo de 10 mm ao longo da borda com fresa de 12",
        &pr,
        &p,
    );
}

#[test]
fn r3_fendas_v_e_bico_estreito_sao_recusados_com_fb021() {
    // O que a fresa não alcança de verdade: a fenda interna de 5 por 50, dois V de boca 5 (de 20 e
    // de 40 de fundo) na borda com fresa de 6, e o rebaixo em V de 9 por 60 com fresa de 8. Nenhum
    // deles pode sair com o canto calado (R3): tem de ser FB021.
    recusa(
        "R3, fenda interna de 5 por 50 com fresa de 6",
        &uma(
            vec![recorte(&ret(100.0, 100.0, 50.0, 5.0))],
            400.0,
            300.0,
            18.0,
        ),
        &perfil(),
        "FB021",
    );
    for fundo in [20.0, 40.0] {
        let v = vec![(100.0, 0.0), (105.0, 0.0), (102.5, fundo)];
        recusa(
            &format!("R3, V de 5 por {fundo} na borda com fresa de 6"),
            &uma(vec![recorte(&v)], 400.0, 300.0, 18.0),
            &perfil(),
            "FB021",
        );
    }
    let mut p = perfil();
    ferr(&mut p, 5).diametro = mm(8.0);
    let v_de_rebaixo = vec![(100.0, 50.0), (109.0, 50.0), (104.5, 110.0)];
    recusa(
        "R3, rebaixo em V de 9 por 60 com fresa de 8",
        &uma(vec![rebaixo(&v_de_rebaixo, 6.0)], 400.0, 300.0, 18.0),
        &p,
        "FB021",
    );
}

/// Retângulo com os quatro cantos de raio `r` em `n` segmentos cada.
fn retangulo_redondo(x: f64, y: f64, w: f64, h: f64, r: f64, n: usize) -> Vec<(f64, f64)> {
    let centros = [
        (x + w - r, y + h - r),
        (x + r, y + h - r),
        (x + r, y + r),
        (x + w - r, y + r),
    ];
    let mut v = Vec::new();
    for (q, c) in centros.into_iter().enumerate() {
        for k in 0..=n {
            let a = (q as f64 + k as f64 / n as f64) * std::f64::consts::FRAC_PI_2;
            v.push((c.0 + r * a.cos(), c.1 + r * a.sin()));
        }
    }
    v
}

#[test]
fn n1_entalhe_de_borda_com_canto_redondo_do_raio_da_fresa_sai_limpo() {
    // Com as tolerâncias padrão da biblioteca, o deslocamento sumia ou saía errado sem aviso.
    for n in [16, 24, 32, 48] {
        for r in [3.0, 3.01, 3.1] {
            let mut entalhe = vec![(100.0, 0.0)];
            for k in 0..=n {
                let a = std::f64::consts::FRAC_PI_2 * (2.0 - k as f64 / n as f64);
                entalhe.push((100.0 + r + r * a.cos(), 40.0 - r + r * a.sin()));
            }
            // `a` vai de 180 a 90 graus: o canto do fundo à esquerda. O da direita é vivo.
            entalhe.extend([(180.0, 40.0), (180.0, 0.0)]);
            let pr = uma(vec![recorte(&entalhe)], 300.0, 120.0, 18.0);
            exige_limpo(&format!("N1, canto R{r} em {n} segmentos"), &pr, &perfil());
        }
    }
}

#[test]
fn n2_n3_rebaixo_e_recortes_com_canto_do_raio_da_fresa_saem_limpos() {
    for n in [24, 32, 48] {
        let mut p = perfil();
        p.maquina
            .as_mut()
            .and_then(|m| m.corte.as_mut())
            .expect("corte")
            .passo_lateral = 50;
        // Rebaixo com canto de raio 8 e fresa de 8: a volta do meio sumia (N2).
        let area = retangulo_redondo(20.0, 20.0, 200.0, 100.0, 8.0, n);
        let pr = uma(vec![rebaixo(&area, 6.0)], 260.0, 140.0, 18.0);
        exige_limpo(&format!("N2, rebaixo R8 em {n} segmentos"), &pr, &p);
        // Recorte grande e miolo pequeno com o raio da fresa de 6: recusa falsa e bloco solto (N3).
        for (w, h) in [(200.0, 100.0), (60.0, 50.0)] {
            let area = retangulo_redondo(20.0, 20.0, w, h, 3.0, n);
            let pr = uma(vec![recorte(&area)], 260.0, 140.0, 18.0);
            exige_limpo(
                &format!("N3, recorte {w} x {h} R3 em {n} segmentos"),
                &pr,
                &p,
            );
        }
    }
}

/// Boca, braço ou base da largura exata da fresa, com o fundo chanfrado: o centro da fresa anda por uma
/// linha sem área, e a trava recusava o que a fresa faz (T2 a T4 da quarta revisão).
#[test]
fn t2_t3_t4_braco_da_largura_da_fresa_com_chanfro_sai_limpo() {
    let entalhe = vec![
        (100.0, 0.0),
        (100.0, 39.0),
        (101.0, 40.0),
        (105.0, 40.0),
        (106.0, 39.0),
        (106.0, 0.0),
    ];
    let pr = uma(vec![recorte(&entalhe)], 300.0, 120.0, 18.0);
    exige_limpo("T2, entalhe de 6 com chanfro de 1", &pr, &perfil());

    // Base 80 x 30 com braço 30 x 30 a 10 mm da ponta, cantos do braço com chanfro de 2 ou 5.
    for c in [2.0, 5.0] {
        let t = vec![
            (20.0, 20.0),
            (100.0, 20.0),
            (100.0, 50.0),
            (60.0, 50.0),
            (60.0, 80.0 - c),
            (60.0 - c, 80.0),
            (30.0 + c, 80.0),
            (30.0, 80.0 - c),
            (30.0, 50.0),
            (20.0, 50.0),
        ];
        for passo in [20, 25, 50] {
            let mut p = perfil();
            ferr(&mut p, 5).diametro = mm(6.0);
            p.maquina
                .as_mut()
                .and_then(|m| m.corte.as_mut())
                .expect("corte")
                .passo_lateral = passo;
            let pr = uma(vec![rebaixo(&t, 6.0)], 300.0, 120.0, 18.0);
            exige_limpo(&format!("T3, T com chanfro {c}, passo {passo}%"), &pr, &p);
        }
    }
}
