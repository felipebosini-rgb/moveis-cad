//! Testes da correção de medidas (`croqui::medidas`). As plantas são montadas direto no `modelo`,
//! sem passar pelo `criar`.

use std::collections::BTreeSet;
use std::time::Instant;

use croqui::medidas::{self, Alvo, Cota, Trava};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Fase, Historico, Id, LadoReferencia, Nivel, Parede, Ponto,
    PontoPlanta, Projeto, TipoAbertura,
};

const E: f64 = 150.0;

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

struct Planta {
    projeto: Projeto,
    nivel: Id<Nivel>,
    ambiente: Id<Ambiente>,
    paredes: Vec<Id<Parede>>,
}

/// Projeto com um nível, um ambiente e as paredes dadas (`Centro` de 150 mm, salvo indicação).
fn planta(eixos: &[(PontoPlanta, PontoPlanta)]) -> Planta {
    planta_com(
        &eixos
            .iter()
            .map(|(a, b)| (*a, *b, LadoReferencia::Centro, E))
            .collect::<Vec<_>>(),
    )
}

fn planta_com(paredes: &[(PontoPlanta, PontoPlanta, LadoReferencia, f64)]) -> Planta {
    planta_em_ambientes(&[paredes.to_vec()])
}

/// Um ambiente por grupo de paredes, no mesmo nível.
fn planta_em_ambientes(grupos: &[Vec<(PontoPlanta, PontoPlanta, LadoReferencia, f64)>]) -> Planta {
    let mut projeto = Projeto::novo("teste");
    let nivel = Id::novo();
    let ambientes: Vec<Id<Ambiente>> = grupos.iter().map(|_| Id::novo()).collect();
    let mut ids = Vec::new();
    projeto
        .transacao("montar", |tx| {
            tx.inserir_com_id(
                nivel,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )?;
            for (i, (ambiente, paredes)) in ambientes.iter().zip(grupos).enumerate() {
                tx.inserir_com_id(
                    *ambiente,
                    Ambiente {
                        nome: if i == 0 {
                            "Sala".into()
                        } else {
                            format!("Ambiente {}", i + 1)
                        },
                        pe_direito: 2700.0,
                        ordem: i as u32,
                        nivel: Some(nivel),
                        etiquetas: vec![],
                        codigo: 0,
                    },
                )?;
                for (a, b, lado, espessura) in paredes {
                    ids.push(tx.inserir(Parede {
                        ambiente: *ambiente,
                        nivel: None,
                        inicio: *a,
                        fim: *b,
                        espessura: *espessura,
                        altura: 2700.0,
                        lado_referencia: *lado,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    }));
                }
            }
            Ok(())
        })
        .expect("transação de teste");
    // Um cômodo por contorno detectado, como o croqui cria: sem cômodo não há trava.
    let mut comodos = Vec::new();
    for ambiente in &ambientes {
        for c in projeto.detectar_contornos_de_ambiente(*ambiente) {
            comodos.push((*ambiente, c));
        }
    }
    projeto
        .transacao("comodos", |tx| {
            for (i, (ambiente, c)) in comodos.iter().enumerate() {
                tx.inserir(modelo::Comodo {
                    nome: format!("Cômodo {}", i + 1),
                    nivel,
                    ambiente: Some(*ambiente),
                    contorno: c.clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: vec![],
                });
            }
            Ok(())
        })
        .expect("cômodos de teste");
    Planta {
        projeto,
        nivel,
        ambiente: ambientes[0],
        paredes: ids,
    }
}

fn retangulo(w: f64, h: f64) -> Vec<(PontoPlanta, PontoPlanta)> {
    vec![
        (pt(0.0, 0.0), pt(w, 0.0)),
        (pt(w, 0.0), pt(w, h)),
        (pt(w, h), pt(0.0, h)),
        (pt(0.0, h), pt(0.0, 0.0)),
    ]
}

fn vazio() -> BTreeSet<Id<Parede>> {
    BTreeSet::new()
}

fn cotas(p: &Planta) -> Vec<Cota> {
    medidas::medidas_da_planta(&p.projeto, p.nivel)
}

fn cota_de(p: &Planta, valor: f64) -> Cota {
    cotas(p)
        .into_iter()
        .find(|c| matches!(c.alvo, Alvo::Aresta { .. }) && (c.valor - valor).abs() < 1e-6)
        .unwrap_or_else(|| panic!("nenhuma aresta de {valor} mm"))
}

fn alvo_de(c: &Cota) -> Alvo {
    c.alvo.clone()
}

/// Cada parede do projeto: (início, fim).
fn trechos_do_projeto(p: &Planta) -> Vec<(PontoPlanta, PontoPlanta)> {
    p.projeto
        .vista()
        .paredes()
        .iter()
        .map(|(_, w)| (w.inicio, w.fim))
        .collect()
}

#[test]
fn retangulo_muda_um_lado_e_o_oposto_acompanha() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    // Medida interna do retângulo: 4000 − 150 = 3850 de largura.
    let c = cota_de(&p, 3850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3950.0,
        false,
        &vazio(),
    )
    .expect("corrigir");

    let depois = cotas(&p);
    let larguras: Vec<f64> = depois
        .iter()
        .filter(|c| matches!(c.alvo, Alvo::Aresta { .. }))
        .map(|c| c.valor)
        .collect();
    // Os dois lados horizontais estão em 3950; os verticais continuam em 2850.
    assert_eq!(
        larguras
            .iter()
            .filter(|v| (**v - 3950.0).abs() < 1e-6)
            .count(),
        2
    );
    assert_eq!(
        larguras
            .iter()
            .filter(|v| (**v - 2850.0).abs() < 1e-6)
            .count(),
        2
    );

    // Ângulo reto exato: paredes verticais com x igual bit a bit, horizontais com y igual.
    for (a, b) in trechos_do_projeto(&p) {
        if a.x == b.x {
            assert_eq!(a.x.to_bits(), b.x.to_bits());
        } else {
            assert_eq!(a.y.to_bits(), b.y.to_bits());
        }
    }
}

#[test]
fn valor_da_medida_fica_exato_a_1e_menos_6() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let c = cota_de(&p, 3850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3977.25,
        false,
        &vazio(),
    )
    .expect("corrigir");
    let achou = cotas(&p)
        .into_iter()
        .any(|c| matches!(c.alvo, Alvo::Aresta { .. }) && (c.valor - 3977.25).abs() < 1e-6);
    assert!(achou, "a medida pedida precisa aparecer a 1e-6");
}

#[test]
fn angulo_de_30_graus_nao_muda() {
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let giro = |p: PontoPlanta| pt(p.x * c - p.y * s, p.x * s + p.y * c);
    let eixos: Vec<_> = retangulo(4000.0, 3000.0)
        .into_iter()
        .map(|(a, b)| (giro(a), giro(b)))
        .collect();
    let mut p = planta(&eixos);
    let angulos_antes: Vec<f64> = trechos_do_projeto(&p)
        .iter()
        .map(|(a, b)| (b.y - a.y).atan2(b.x - a.x))
        .collect();
    let c0 = cota_de(&p, 3850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c0),
        3900.0,
        false,
        &vazio(),
    )
    .expect("corrigir");
    let angulos: Vec<f64> = trechos_do_projeto(&p)
        .iter()
        .map(|(a, b)| (b.y - a.y).atan2(b.x - a.x))
        .collect();
    for (antes, depois) in angulos_antes.iter().zip(&angulos) {
        assert!(
            (antes - depois).abs() < 1e-9
                || ((antes - depois).abs() - std::f64::consts::PI).abs() < 1e-9,
            "ângulo mudou: {antes} -> {depois}"
        );
    }
}

/// L: lado de 5000 embaixo; em cima, 3000 + 2000 (degrau no meio).
fn planta_em_l() -> Planta {
    planta(&[
        (pt(0.0, 0.0), pt(5000.0, 0.0)),
        (pt(5000.0, 0.0), pt(5000.0, 2000.0)),
        (pt(5000.0, 2000.0), pt(2000.0, 2000.0)),
        (pt(2000.0, 2000.0), pt(2000.0, 4000.0)),
        (pt(2000.0, 4000.0), pt(0.0, 4000.0)),
        (pt(0.0, 4000.0), pt(0.0, 0.0)),
    ])
}

#[test]
fn l_corrige_o_pe_e_o_fundo_absorve() {
    let mut p = planta_em_l();
    // Medidas internas: fundo 4850, pé (degrau) 3000, topo à esquerda 1850.
    let pe = cota_de(&p, 3000.0);
    let topo = cota_de(&p, 1850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&pe),
        3100.0,
        false,
        &vazio(),
    )
    .expect("corrigir o pé");
    let depois = cotas(&p);
    assert!(
        depois.iter().any(|c| (c.valor - 3100.0).abs() < 1e-6),
        "pé em 3100"
    );
    // O fundo absorve os 100 mm (4850 vira 4950); o topo à esquerda não muda.
    assert!(
        depois.iter().any(|c| (c.valor - 4950.0).abs() < 1e-6),
        "fundo em 4950"
    );
    assert!(
        depois.iter().any(|c| (c.valor - topo.valor).abs() < 1e-6),
        "topo em 1850"
    );
}

#[test]
fn l_com_1850_e_4850_travados_recusa_e_cita_as_duas() {
    let mut p = planta_em_l();
    let fundo = cota_de(&p, 4850.0);
    // 1850 aparece duas vezes: o lado direito (vertical) e o topo à esquerda (horizontal, y = 3925).
    let topo = cotas(&p)
        .into_iter()
        .find(|c| {
            (c.valor - 1850.0).abs() < 1e-6
                && matches!(c.alvo, Alvo::Aresta { .. })
                && (c.de.y - 3925.0).abs() < 1e-6
        })
        .expect("topo à esquerda");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&fundo), true).expect("travar fundo");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&topo), true).expect("travar topo");
    let antes = p.projeto.clone();
    let pe = cota_de(&p, 3000.0);
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&pe),
        3100.0,
        false,
        &vazio(),
    )
    .expect_err("deve recusar");
    assert!(
        erro.contains("1850") && erro.contains("4850"),
        "cita as duas: {erro}"
    );
    assert!(erro.contains("100 mm"), "diferença de 100 mm: {erro}");
    assert!(p.projeto == antes, "recusa deixa o projeto idêntico");
}

/// L do contrato: lado de 5000 (medida interna) = pé de 3000 + 2000 do topo à esquerda.
fn planta_em_l_do_contrato() -> Planta {
    planta(&[
        (pt(0.0, 0.0), pt(5150.0, 0.0)),
        (pt(5150.0, 0.0), pt(5150.0, 2000.0)),
        (pt(5150.0, 2000.0), pt(2150.0, 2000.0)),
        (pt(2150.0, 2000.0), pt(2150.0, 4000.0)),
        (pt(2150.0, 4000.0), pt(0.0, 4000.0)),
        (pt(0.0, 4000.0), pt(0.0, 0.0)),
    ])
}

#[test]
fn l_do_contrato_corrigir_o_pe_da_5100_e_mantem_2000() {
    let mut p = planta_em_l_do_contrato();
    assert!((cota_de(&p, 5000.0).valor - 5000.0).abs() < 1e-6);
    let pe = alvo_de(&cota_de(&p, 3000.0));
    medidas::definir(&mut p.projeto, p.nivel, &pe, 3100.0, false, &vazio()).expect("corrigir o pé");
    assert!(
        (cota_de(&p, 5100.0).valor - 5100.0).abs() < 1e-6,
        "fundo em 5100"
    );
    assert!(
        (aresta_em(&p, 3925.0, 75.0, 2075.0).valor - 2000.0).abs() < 1e-6,
        "topo em 2000"
    );
}

#[test]
fn l_com_2000_e_5000_travados_recusa_e_cita_as_duas() {
    let mut p = planta_em_l_do_contrato();
    let fundo = cota_de(&p, 5000.0);
    let topo = aresta_em(&p, 3925.0, 75.0, 2075.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&fundo), true).expect("travar fundo");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&topo), true).expect("travar topo");
    let antes = p.projeto.clone();
    let pe = cota_de(&p, 3000.0);
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&pe),
        3100.0,
        false,
        &vazio(),
    )
    .expect_err("deve recusar");
    assert!(
        erro.contains("2000") && erro.contains("5000"),
        "cita as duas: {erro}"
    );
    assert!(erro.contains("100 mm"), "diferença de 100 mm: {erro}");
    assert!(p.projeto == antes, "recusa deixa o projeto idêntico");
}

#[test]
fn desfazer_devolve_o_projeto_identico() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let antes = p.projeto.clone();
    let c = cota_de(&p, 3850.0);
    let (_, registro) = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3950.0,
        true,
        &vazio(),
    )
    .expect("corrigir");
    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(&mut p.projeto).expect("desfaz");
    assert!(p.projeto == antes, "desfazer volta ao projeto idêntico");
}

#[test]
fn previa_e_igual_a_definir() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let c = cota_de(&p, 3850.0);
    let antes = cotas(&p);
    let previa =
        medidas::prever(&p.projeto, p.nivel, &alvo_de(&c), 3950.0, &vazio()).expect("prever");
    let (depois_previa, _) = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3950.0,
        false,
        &vazio(),
    )
    .expect("definir");
    assert_eq!(previa, depois_previa);
    // As mudanças da prévia são as cotas que mudaram de fato, nos valores de antes e de depois.
    let depois = cotas(&p);
    assert_eq!(antes.len(), depois.len());
    let mudaram: Vec<(f64, f64)> = antes
        .iter()
        .zip(&depois)
        .filter(|(a, _)| !(perto_de(a.de, c.de) && perto_de(a.ate, c.ate)))
        .filter(|(a, b)| (a.valor - b.valor).abs() > 0.05)
        .map(|(a, b)| (a.valor, b.valor))
        .collect();
    assert_eq!(
        previa.mudancas.len(),
        mudaram.len(),
        "prévia {:?}",
        previa.mudancas
    );
    for m in &previa.mudancas {
        assert!(
            mudaram
                .iter()
                .any(|(de, para)| (de - m.de).abs() < 1e-6 && (para - m.para).abs() < 1e-6),
            "mudança {:?} não aconteceu",
            (m.de, m.para)
        );
    }
}

#[test]
fn medida_igual_so_trava_sem_mexer_na_parede() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let c = cota_de(&p, 3850.0);
    let antes = trechos_do_projeto(&p);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3850.02,
        true,
        &vazio(),
    )
    .expect("só travar");
    assert_eq!(trechos_do_projeto(&p), antes);
    let travada = cotas(&p)
        .into_iter()
        .any(|c| c.trava == Trava::Travada && (c.valor - 3850.0).abs() < 1e-6);
    assert!(travada);
}

#[test]
fn valores_fora_da_faixa_recusam() {
    let p = planta(&retangulo(4000.0, 3000.0));
    let c = cota_de(&p, 3850.0);
    for v in [50.0, 100_001.0, f64::NAN, f64::INFINITY] {
        let erro = medidas::prever(&p.projeto, p.nivel, &alvo_de(&c), v, &vazio())
            .expect_err("fora da faixa");
        assert_eq!(erro, "A medida precisa ficar entre 100 mm e 100 000 mm.");
    }
}

#[test]
fn parede_solta_corrige_pelo_eixo() {
    let p0 = planta(&[(pt(0.0, 0.0), pt(3000.0, 0.0))]);
    let mut p = p0;
    let c = cotas(&p)
        .into_iter()
        .find(|c| matches!(c.alvo, Alvo::Eixo { .. }))
        .expect("eixo da parede solta");
    assert!((c.valor - 3000.0).abs() < 1e-6);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3200.0,
        false,
        &vazio(),
    )
    .expect("corrigir eixo");
    let depois = trechos_do_projeto(&p);
    let comp = (depois[0].1.x - depois[0].0.x).hypot(depois[0].1.y - depois[0].0.y);
    assert!((comp - 3200.0).abs() < 1e-6);
}

#[test]
fn abertura_anda_com_a_parede_e_a_que_nao_cabe_recusa() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let base = p.paredes[0];
    let janela = p
        .projeto
        .transacao("janela", |tx| {
            Ok(tx.inserir(Abertura {
                parede: base,
                tipo: TipoAbertura::Janela,
                posicao: 3000.0,
                largura: 900.0,
                altura: 1000.0,
                peitoril: 1000.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("janela")
        .0;
    // Cresce a parede de baixo: a janela fica à mesma distância do início (3000).
    let c = cota_de(&p, 3850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3950.0,
        false,
        &vazio(),
    )
    .expect("corrigir");
    let nova = p
        .projeto
        .vista()
        .aberturas()
        .obter(janela)
        .expect("abertura")
        .posicao;
    assert!((nova - 3000.0).abs() < 1e-6, "posição {nova}");
    // Encolhe a parede de baixo para 100 mm de medida interna: a janela não cabe mais.
    let c = cota_de(&p, 3950.0);
    let antes = p.projeto.clone();
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        100.0,
        false,
        &vazio(),
    )
    .expect_err("a janela não cabe");
    assert!(erro.contains("não cabe"), "{erro}");
    assert!(p.projeto == antes, "recusa deixa o projeto idêntico");
}

#[test]
fn ponto_de_piso_fora_do_contorno_recusa() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    // Cômodo sobre o contorno detectado, com um ponto de piso dentro.
    let comodo = p
        .projeto
        .vista()
        .comodos()
        .iter()
        .next()
        .expect("cômodo criado pelo helper")
        .0;
    // Um ponto junto de cada parede lateral: a medida pode tirar 850 mm de qualquer um dos lados
    // (o que anda é escolha do croqui), então um dos dois pontos sempre fica de fora.
    p.projeto
        .transacao("piso", |tx| {
            for x in [100.0, 3900.0] {
                tx.inserir(Ponto {
                    tipo: modelo::TipoDePonto::TomadaMedia,
                    apoio: ApoioDoPonto::Piso {
                        comodo,
                        ponto: pt(x, 1500.0),
                    },
                    altura: None,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("pontos");
    let c = cota_de(&p, 3850.0);
    let erro = medidas::prever(&p.projeto, p.nivel, &alvo_de(&c), 3000.0, &vazio())
        .expect_err("ponto de piso fora");
    assert_eq!(
        erro,
        "Há um ponto de piso ou forro que ficaria fora do cômodo."
    );
}

#[test]
fn trava_vencida_vira_conferir_e_nao_atrapalha() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    // Trava com pontas que não existem na planta.
    p.projeto
        .transacao("trava", |tx| {
            tx.inserir(modelo::Comodo {
                nome: "Sala".into(),
                nivel: p.nivel,
                ambiente: Some(p.ambiente),
                contorno: vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![modelo::MedidaTravada {
                    de: pt(500.0, 500.0),
                    ate: pt(1500.0, 500.0),
                }],
            });
            Ok(())
        })
        .expect("comodo com trava");
    let extras: Vec<_> = cotas(&p)
        .into_iter()
        .filter(|c| c.trava == Trava::Conferir)
        .collect();
    assert_eq!(extras.len(), 1);
    assert!(!extras[0].editavel);
    let c = cota_de(&p, 3850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3950.0,
        false,
        &vazio(),
    )
    .expect("a trava vencida não atrapalha");
}

#[test]
fn medidas_da_planta_e_determinista() {
    let p = planta_em_l();
    assert_eq!(cotas(&p), cotas(&p));
}

/// Gerador de números de semente fixa (determinístico).
struct Semente(u64);
impl Semente {
    fn prox(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn entre(&mut self, a: u64, b: u64) -> u64 {
        a + self.prox() % (b - a + 1)
    }
}

/// Retângulo com `k` divisórias verticais de baixo a cima.
fn retangulo_com_divisorias(w: f64, h: f64, xs: &[f64]) -> Vec<(PontoPlanta, PontoPlanta)> {
    let mut v = retangulo(w, h);
    for &x in xs {
        v.push((pt(x, 0.0), pt(x, h)));
    }
    v
}

#[test]
fn trinta_plantas_de_semente_fixa() {
    let mut semente = Semente(20261223);
    for caso in 0..30u64 {
        let w = semente.entre(40, 60) as f64 * 100.0;
        let h = semente.entre(25, 50) as f64 * 100.0;
        let k = semente.entre(1, 4) as usize;
        // Divisórias em posições múltiplas de 100, separadas de pelo menos 600 mm e de 500 mm das
        // paredes laterais (com limite de sorteios, para o gerador nunca travar).
        let mut xs: Vec<f64> = Vec::new();
        for _ in 0..10_000 {
            if xs.len() == k {
                break;
            }
            let x = semente.entre(5, (w / 100.0) as u64 - 5) as f64 * 100.0;
            if xs.iter().all(|y| (y - x).abs() >= 600.0) {
                xs.push(x);
            }
        }
        assert_eq!(xs.len(), k, "caso {caso}: divisórias sorteadas");
        let mut p = planta(&retangulo_com_divisorias(w, h, &xs));
        // Trava numa aresta horizontal, e corrige outra.
        let todas: Vec<Cota> = cotas(&p)
            .into_iter()
            .filter(|c| matches!(c.alvo, Alvo::Aresta { .. }) && c.editavel)
            .collect();
        assert!(todas.len() >= 2, "caso {caso}: arestas");
        let trava = todas[0].clone();
        medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&trava), true)
            .unwrap_or_else(|e| panic!("caso {caso}: travar: {e}"));
        let alvo = todas
            .iter()
            .find(|c| (c.valor - trava.valor).abs() > 1.0 && c.valor > 400.0)
            .cloned()
            .unwrap_or_else(|| todas[1].clone());
        // Delta zero seria "essa medida já é essa", que agora é recusada: sorteia outro.
        let delta = (semente.entre(0, 40) as f64 - 20.0) * 10.0;
        let delta = if delta == 0.0 { 10.0 } else { delta };
        let novo = (alvo.valor + delta).max(300.0);
        let antes_trechos = trechos_do_projeto(&p);
        medidas::definir(
            &mut p.projeto,
            p.nivel,
            &alvo_de(&alvo),
            novo,
            false,
            &vazio(),
        )
        .unwrap_or_else(|e| panic!("caso {caso} (w={w}, h={h}, xs={xs:?}): {e}"));

        // A cota pedida fica exata.
        assert!(
            cotas(&p)
                .iter()
                .any(|c| matches!(c.alvo, Alvo::Aresta { .. }) && (c.valor - novo).abs() < 1e-6),
            "caso {caso}: cota {novo} não apareceu"
        );
        // Ângulos: paredes continuam horizontais ou verticais, bit a bit.
        for ((a0, b0), (a1, b1)) in antes_trechos.iter().zip(trechos_do_projeto(&p)) {
            let vertical = a0.x == b0.x;
            if vertical {
                assert_eq!(
                    a1.x.to_bits(),
                    b1.x.to_bits(),
                    "caso {caso}: parede deixou de ser vertical"
                );
            } else {
                assert_eq!(
                    a1.y.to_bits(),
                    b1.y.to_bits(),
                    "caso {caso}: parede deixou de ser horizontal"
                );
            }
        }
        // A trava vale.
        let travada = cotas(&p)
            .into_iter()
            .find(|c| c.trava == Trava::Travada)
            .expect("trava");
        assert!(
            (travada.valor - trava.valor).abs() <= 0.5,
            "caso {caso}: trava {} != {}",
            travada.valor,
            trava.valor
        );
    }
}

#[test]
fn sessenta_paredes_medidas_e_tempo() {
    // Planta com 60 paredes: 1 retângulo e 56 divisórias verticais de 100 mm em 100 mm.
    let w = 6000.0;
    let h = 3000.0;
    let xs: Vec<f64> = (1..=56).map(|i| 100.0 * i as f64).collect();
    let mut p = planta(&retangulo_com_divisorias(w, h, &xs));
    let c = cotas(&p)
        .into_iter()
        .find(|c| matches!(c.alvo, Alvo::Aresta { .. }) && c.editavel && c.valor > 60.0)
        .expect("aresta");
    // Trava uma outra aresta editável antes de corrigir: a trava tem de continuar valendo.
    let trava = cotas(&p)
        .into_iter()
        .find(|o| {
            matches!(o.alvo, Alvo::Aresta { .. }) && o.editavel && (o.valor - c.valor).abs() > 1.0
        })
        .expect("outra aresta");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&trava), true).expect("travar outra aresta");
    let valor_trava = trava.valor;
    let inicio = Instant::now();
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        c.valor + 20.0,
        false,
        &vazio(),
    )
    .expect("corrigir na planta grande");
    let decorrido = inicio.elapsed();
    eprintln!("planta de 60 paredes: {decorrido:?}");
    assert!(
        cotas(&p)
            .iter()
            .any(|o| (o.valor - (c.valor + 20.0)).abs() < 1e-6),
        "o valor pedido não apareceu"
    );
    assert!(
        cotas(&p)
            .iter()
            .any(|o| o.trava == Trava::Travada && (o.valor - valor_trava).abs() < 0.5),
        "a trava não valeu depois da correção"
    );
}

/// Aresta medida do cômodo entre dois x, numa linha horizontal `y` (cotas do contorno).
fn aresta_em(p: &Planta, y: f64, x0: f64, x1: f64) -> Cota {
    cotas(p)
        .into_iter()
        .find(|c| {
            matches!(c.alvo, Alvo::Aresta { .. })
                && (c.de.y - y).abs() < 0.5
                && (c.ate.y - y).abs() < 0.5
                && (c.de.x.min(c.ate.x) - x0).abs() < 0.5
                && (c.de.x.max(c.ate.x) - x1).abs() < 0.5
        })
        .unwrap_or_else(|| panic!("nenhuma aresta em y={y} de x={x0} a x={x1}"))
}

fn espessuras(p: &Planta) -> Vec<f64> {
    p.projeto
        .vista()
        .paredes()
        .iter()
        .map(|(_, w)| w.espessura)
        .collect()
}

#[test]
fn divisoria_em_t_trava_uma_metade_corrige_a_outra_e_a_fachada_absorve() {
    let mut eixos = retangulo(4000.0, 3000.0);
    eixos.push((pt(2000.0, 0.0), pt(2000.0, 3000.0)));
    let mut p = planta(&eixos);
    let esquerda = aresta_em(&p, 75.0, 75.0, 1925.0);
    let direita = aresta_em(&p, 75.0, 2075.0, 3925.0);
    assert!(
        (esquerda.valor - 1850.0).abs() < 1e-6,
        "esquerda {}",
        esquerda.valor
    );
    assert!(
        (direita.valor - 1850.0).abs() < 1e-6,
        "direita {}",
        direita.valor
    );
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&esquerda), true).expect("travar");
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&direita),
        1950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a metade da direita");
    let esquerda = aresta_em(&p, 75.0, 75.0, 1925.0);
    assert!(
        (esquerda.valor - 1850.0).abs() < 1e-6,
        "a trava segurou a esquerda: {}",
        esquerda.valor
    );
    assert_eq!(esquerda.trava, Trava::Travada);
    let direita = aresta_em(&p, 75.0, 2075.0, 4025.0);
    assert!(
        (direita.valor - 1950.0).abs() < 1e-6,
        "direita {}",
        direita.valor
    );
    // A divisória fica no lugar; a fachada da direita é que anda 100 mm.
    let verticais: Vec<f64> = trechos_do_projeto(&p)
        .iter()
        .filter(|(a, b)| a.x == b.x)
        .map(|(a, _)| a.x)
        .collect();
    assert!(
        verticais.iter().any(|x| (x - 2000.0).abs() < 1e-6),
        "{verticais:?}"
    );
    assert!(
        verticais.iter().any(|x| (x - 4100.0).abs() < 1e-6),
        "{verticais:?}"
    );
}

/// Limite conhecido, relatado: a rede deduz um T quando a ponta da divisória encosta na face da
/// parede de baixo (y = 75), mas a detecção de cômodos do `modelo` só divide o contorno onde a
/// parede encosta no eixo. Por isso a sala continua um cômodo só, e a medida de baixo é a inteira.
/// Quando o `modelo` passar a dividir por face, este teste deve ser trocado pelo das metades.
#[test]
fn divisoria_que_encosta_na_face_ainda_nao_divide_o_comodo_detectado() {
    let mut eixos = retangulo(4000.0, 3000.0);
    eixos.push((pt(2000.0, 75.0), pt(2000.0, 3000.0)));
    let mut p = planta(&eixos);
    let base = aresta_em(&p, 75.0, 75.0, 3925.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&base),
        3950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a medida de baixo");
    assert!((aresta_em(&p, 75.0, 75.0, 4025.0).valor - 3950.0).abs() < 1e-6);
}

#[test]
fn lado_a_45_graus_nao_muda_de_direcao() {
    let eixos = vec![
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
        (pt(4000.0, 3000.0), pt(1000.0, 3000.0)),
        (pt(1000.0, 3000.0), pt(0.0, 2000.0)),
        (pt(0.0, 2000.0), pt(0.0, 0.0)),
    ];
    let mut p = planta(&eixos);
    let diagonal = |p: &Planta| {
        trechos_do_projeto(p)
            .into_iter()
            .find(|(a, b)| a.x != b.x && a.y != b.y)
            .expect("parede a 45 graus")
    };
    let (a0, b0) = diagonal(&p);
    let angulo0 = (b0.y - a0.y).atan2(b0.x - a0.x);
    let base = aresta_em(&p, 75.0, 75.0, 3925.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&base),
        3950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a base");
    let (a1, b1) = diagonal(&p);
    let angulo1 = (b1.y - a1.y).atan2(b1.x - a1.x);
    assert!(
        (angulo0 - angulo1).abs() < 1e-9,
        "a parede a 45 graus mudou de ângulo: {angulo0} -> {angulo1}"
    );
    assert!((aresta_em(&p, 75.0, 75.0, 4025.0).valor - 3950.0).abs() < 1e-6);
}

#[test]
fn paredes_de_espessuras_diferentes_medem_a_face_certa() {
    let paredes = vec![
        (pt(0.0, 0.0), pt(4000.0, 0.0), LadoReferencia::Centro, E),
        (
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            LadoReferencia::Centro,
            E,
        ),
        (
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
            LadoReferencia::Centro,
            E,
        ),
        (pt(0.0, 3000.0), pt(0.0, 0.0), LadoReferencia::Centro, 300.0),
    ];
    let mut p = planta_com(&paredes);
    // Parede da esquerda de 300 mm: a medida de baixo começa na face dela, em x = 150.
    let c = aresta_em(&p, 75.0, 150.0, 3925.0);
    assert!(
        (c.valor - 3775.0).abs() < 1e-6,
        "medida de baixo {}",
        c.valor
    );
    let antes = espessuras(&p);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3900.0,
        false,
        &vazio(),
    )
    .expect("corrigir");
    assert!((cota_de(&p, 3900.0).valor - 3900.0).abs() < 1e-6);
    assert_eq!(espessuras(&p), antes, "a espessura das paredes não muda");
}

#[test]
fn dois_ambientes_no_nivel_cada_um_mede_o_seu() {
    let caixa = |dx: f64| -> Vec<(PontoPlanta, PontoPlanta, LadoReferencia, f64)> {
        retangulo(3000.0, 3000.0)
            .into_iter()
            .map(|(a, b)| {
                (
                    pt(a.x + dx, a.y),
                    pt(b.x + dx, b.y),
                    LadoReferencia::Centro,
                    E,
                )
            })
            .collect()
    };
    let mut p = planta_em_ambientes(&[caixa(0.0), caixa(5000.0)]);
    assert!((aresta_em(&p, 75.0, 75.0, 2925.0).valor - 2850.0).abs() < 1e-6);
    assert!((aresta_em(&p, 75.0, 5075.0, 7925.0).valor - 2850.0).abs() < 1e-6);
    let c = aresta_em(&p, 75.0, 75.0, 2925.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        2950.0,
        false,
        &vazio(),
    )
    .expect("corrigir o primeiro ambiente");
    assert!((cota_de(&p, 2950.0).valor - 2950.0).abs() < 1e-6);
    assert!(
        (aresta_em(&p, 75.0, 5075.0, 7925.0).valor - 2850.0).abs() < 1e-6,
        "o segundo ambiente não devia mudar"
    );
}

#[test]
fn sem_nivel_no_projeto_o_nivel_vem_de_quem_chama() {
    // Projeto sem nenhum nível: paredes e ambiente sem nível, e quem chama passa um nível qualquer.
    let mut projeto = Projeto::novo("teste");
    let nivel: Id<Nivel> = Id::novo();
    let ambiente: Id<Ambiente> = Id::novo();
    projeto
        .transacao("montar", |tx| {
            tx.inserir_com_id(
                ambiente,
                Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                    codigo: 0,
                },
            )?;
            for (a, b) in retangulo(4000.0, 3000.0) {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: a,
                    fim: b,
                    espessura: E,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok(())
        })
        .expect("montar");
    let cotas = medidas::medidas_da_planta(&projeto, nivel);
    let base = cotas
        .iter()
        .find(|c| matches!(c.alvo, Alvo::Aresta { .. }) && (c.valor - 3850.0).abs() < 1e-6)
        .expect("medida de baixo")
        .alvo
        .clone();
    medidas::definir(&mut projeto, nivel, &base, 3950.0, false, &vazio())
        .expect("corrigir sem nível no projeto");
    assert!(
        medidas::medidas_da_planta(&projeto, nivel)
            .iter()
            .any(|c| (c.valor - 3950.0).abs() < 1e-6)
    );
}

#[test]
fn ponto_de_parede_anda_com_a_parede() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let base = p.paredes[0];
    let ponto = p
        .projeto
        .transacao("ponto", |tx| {
            Ok(tx.inserir(Ponto {
                tipo: modelo::TipoDePonto::TomadaMedia,
                apoio: ApoioDoPonto::Parede {
                    parede: base,
                    posicao: 1000.0,
                    lado_referencia: false,
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("ponto")
        .0;
    let c = cota_de(&p, 3850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3950.0,
        false,
        &vazio(),
    )
    .expect("corrigir");
    let w = p
        .projeto
        .vista()
        .paredes()
        .obter(base)
        .expect("parede")
        .clone();
    let comprimento = (w.fim.x - w.inicio.x).abs();
    assert!(
        w.inicio.y == 0.0 && w.fim.y == 0.0,
        "a parede de baixo saiu do eixo"
    );
    let pos = match p
        .projeto
        .vista()
        .pontos()
        .obter(ponto)
        .expect("ponto")
        .apoio
    {
        ApoioDoPonto::Parede { posicao, .. } => posicao,
        _ => panic!("o ponto deixou de estar na parede"),
    };
    // Fica à mesma distância do início ou do fim da parede.
    let do_inicio = (pos - 1000.0).abs() < 1e-6;
    let do_fim = ((comprimento - pos) - 3000.0).abs() < 1e-6;
    assert!(
        do_inicio || do_fim,
        "posição {pos} na parede de {comprimento}"
    );
}

#[test]
fn movel_no_ambiente_e_contado_na_previa() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let ambiente = p.ambiente;
    p.projeto
        .transacao("movel", |tx| {
            tx.inserir_movel(modelo::Movel {
                ambiente,
                nome: "Armário".into(),
                posicao: modelo::Transformacao::default(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            Ok(())
        })
        .expect("móvel");
    let c = cota_de(&p, 3850.0);
    let previa =
        medidas::prever(&p.projeto, p.nivel, &alvo_de(&c), 3950.0, &vazio()).expect("prever");
    assert_eq!(previa.moveis_no_ambiente, 1);
}

#[test]
fn retangulo_com_parede_para_fora_e_com_centro_mede_exato_e_mantem_angulo_reto() {
    for lado in [
        LadoReferencia::Centro,
        LadoReferencia::Esquerdo,
        LadoReferencia::Direito,
    ] {
        let paredes: Vec<_> = retangulo(4000.0, 3000.0)
            .into_iter()
            .map(|(a, b)| (a, b, lado, E))
            .collect();
        let mut p = planta_com(&paredes);
        let c = cotas(&p)
            .into_iter()
            .find(|c| matches!(c.alvo, Alvo::Aresta { .. }) && c.editavel)
            .expect("aresta editável");
        let novo = c.valor + 50.0;
        medidas::definir(&mut p.projeto, p.nivel, &alvo_de(&c), novo, false, &vazio())
            .unwrap_or_else(|e| panic!("{lado:?}: {e}"));
        assert!(
            cotas(&p)
                .iter()
                .any(|x| matches!(x.alvo, Alvo::Aresta { .. }) && (x.valor - novo).abs() < 1e-6),
            "{lado:?}: a medida {novo} não apareceu"
        );
        for (a, b) in trechos_do_projeto(&p) {
            assert!(
                a.x == b.x || a.y == b.y,
                "{lado:?}: parede fora do eixo: {a:?} -> {b:?}"
            );
        }
    }
}

#[test]
fn exemplos_do_desktop_medem_e_a_primeira_editavel_mais_50_corrige_ou_recusa() {
    for nome in ["obra-com-moveis.axarq", "obra-sem-moveis.axarq"] {
        let mut projeto = abrir_exemplo(nome);
        // Os exemplos antigos podem não ter nível: quem chama passa um, como o desktop faz.
        let nivel = projeto
            .niveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .unwrap_or_else(Id::novo);
        let cotas = medidas::medidas_da_planta(&projeto, nivel);
        assert!(!cotas.is_empty(), "{nome}: nenhuma cota");
        let c = cotas
            .iter()
            .find(|c| c.editavel)
            .expect("alguma editável")
            .clone();
        let novo = c.valor + 50.0;
        match medidas::definir(&mut projeto, nivel, &c.alvo, novo, false, &vazio()) {
            Ok(_) => assert!(
                medidas::medidas_da_planta(&projeto, nivel)
                    .iter()
                    .any(|x| (x.valor - novo).abs() < 1e-6),
                "{nome}: a medida {novo} não apareceu"
            ),
            Err(e) => {
                assert!(!e.is_empty(), "{nome}: recusa sem mensagem");
                eprintln!("{nome}: recusou com a mensagem: {e}");
            }
        }
    }
}

fn abrir_exemplo(nome: &str) -> Projeto {
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join(nome);
    arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
        .unwrap_or_else(|e| panic!("abrir {nome}: {e}"))
        .projeto
}

// ---------------------------------------------------------------------------------------------
// Rodada de correções 1 do PR 4a: cada teste abaixo falha sem a correção do seu item.
// ---------------------------------------------------------------------------------------------

fn dist(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn inserir_abertura(p: &mut Planta, ab: Abertura) -> Id<Abertura> {
    p.projeto
        .transacao("abertura", |tx| Ok(tx.inserir(ab)))
        .expect("abertura de teste")
        .0
}

fn inserir_ponto(p: &mut Planta, ponto: Ponto) -> Id<Ponto> {
    p.projeto
        .transacao("ponto", |tx| Ok(tx.inserir(ponto)))
        .expect("ponto de teste")
        .0
}

fn porta_em(parede: Id<Parede>, posicao: f64, largura: f64) -> Abertura {
    Abertura {
        parede,
        tipo: TipoAbertura::Porta,
        posicao,
        largura,
        altura: 2100.0,
        peitoril: 0.0,
        sentido: None,
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn ponto_em_parede(parede: Id<Parede>, posicao: f64) -> Ponto {
    Ponto {
        tipo: modelo::TipoDePonto::TomadaMedia,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: false,
        },
        altura: None,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn posicao_da_abertura(p: &Planta, id: Id<Abertura>) -> f64 {
    p.projeto
        .vista()
        .aberturas()
        .obter(id)
        .expect("abertura")
        .posicao
}

fn posicao_do_ponto(p: &Planta, id: Id<Ponto>) -> f64 {
    match &p.projeto.vista().pontos().obter(id).expect("ponto").apoio {
        ApoioDoPonto::Parede { posicao, .. } => *posicao,
        _ => panic!("ponto que não está numa parede"),
    }
}

fn gira(eixos: &[(PontoPlanta, PontoPlanta)], graus: f64) -> Vec<(PontoPlanta, PontoPlanta)> {
    let (s, c) = graus.to_radians().sin_cos();
    let r = |q: PontoPlanta| pt(q.x * c - q.y * s, q.x * s + q.y * c);
    eixos.iter().map(|(a, b)| (r(*a), r(*b))).collect()
}

fn ponta_da_parede(p: &Planta, id: Id<Parede>) -> (PontoPlanta, PontoPlanta) {
    let w = p.projeto.vista().paredes().obter(id).expect("parede");
    (w.inicio, w.fim)
}

fn perto_de(a: PontoPlanta, b: PontoPlanta) -> bool {
    dist(a, b) < 0.5
}

#[test]
fn porta_e_ponto_na_divisoria_em_t_na_face_nao_andam() {
    // Divisória de face a face: as pontas dela ficam nas faces das paredes de cima e de baixo.
    let mut eixos = retangulo(4000.0, 3000.0);
    eixos.push((pt(2000.0, 75.0), pt(2000.0, 2925.0)));
    let mut p = planta(&eixos);
    let divisoria = p.paredes[4];
    let porta = inserir_abertura(&mut p, porta_em(divisoria, 1000.0, 900.0));
    let ponto = inserir_ponto(&mut p, ponto_em_parede(divisoria, 500.0));
    // Mesma planta, com a porta encostada na ponta de baixo da divisória.
    let mut q = planta(&eixos);
    let divisoria_q = q.paredes[4];
    let porta_q = inserir_abertura(&mut q, porta_em(divisoria_q, 0.0, 900.0));

    // O lado de 2850, o da esquerda (o que a trena mede por dentro).
    let lado = |p: &Planta| {
        cotas(p)
            .into_iter()
            .find(|c| {
                matches!(c.alvo, Alvo::Aresta { .. })
                    && (c.de.x - 75.0).abs() < 0.5
                    && (c.ate.x - 75.0).abs() < 0.5
                    && (c.valor - 2850.0).abs() < 1e-6
            })
            .expect("lado de 2850")
    };
    let alvo_p = alvo_de(&lado(&p));
    medidas::definir(&mut p.projeto, p.nivel, &alvo_p, 2950.0, false, &vazio())
        .expect("corrigir o lado de 2850 para 2950");
    let alvo_q = alvo_de(&lado(&q));
    medidas::definir(&mut q.projeto, q.nivel, &alvo_q, 2950.0, false, &vazio())
        .expect("corrigir na outra planta");

    let depois = posicao_da_abertura(&p, porta);
    assert!((depois - 1000.0).abs() < 1e-6, "porta andou: {depois}");
    let depois = posicao_do_ponto(&p, ponto);
    assert!((depois - 500.0).abs() < 1e-6, "ponto andou: {depois}");
    let depois = posicao_da_abertura(&q, porta_q);
    assert!(
        (depois - 0.0).abs() < 1e-6,
        "porta encostada na ponta andou: {depois}"
    );
    // A divisória mede o que a trena mede (de face a ponta), e cresceu com a sala.
    let (ini, fim) = ponta_da_parede(&p, divisoria);
    let comprimento = dist(ini, fim);
    assert!(
        (comprimento - 2950.0).abs() < 1e-6,
        "divisória com {comprimento}"
    );
}

#[test]
fn colineares_de_espessura_diferente_travam_o_pedaco_de_cima() {
    // Lado de cima: 4000 com parede de 150 mm, e mais 2000 com parede de 300 mm, no mesmo eixo.
    let mut p = planta_com(&[
        (pt(0.0, 0.0), pt(6000.0, 0.0), LadoReferencia::Centro, 150.0),
        (
            pt(6000.0, 0.0),
            pt(6000.0, 3000.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (
            pt(6000.0, 3000.0),
            pt(4000.0, 3000.0),
            LadoReferencia::Centro,
            300.0,
        ),
        (
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (pt(0.0, 3000.0), pt(0.0, 0.0), LadoReferencia::Centro, 150.0),
    ]);
    // O degrau em x = 4000 não tem parede: o pedaço de cima à esquerda precisa de nós nas pontas.
    let topo = aresta_em(&p, 2925.0, 75.0, 4000.0);
    assert!((topo.valor - 3925.0).abs() < 1e-6, "topo {}", topo.valor);
    assert!(topo.editavel, "pedaço de cima precisa ser editável");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&topo), true)
        .expect("travar o pedaço de cima à esquerda");

    // Corrige a base em +100: o pedaço de cima continua em 3925.
    let base = cota_de(&p, 5850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&base),
        5950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a base em +100");
    let travada = cotas(&p)
        .into_iter()
        .find(|c| c.trava == Trava::Travada)
        .expect("trava do pedaço de cima");
    assert!(
        (travada.valor - 3925.0).abs() < 1e-6,
        "trava {} não ficou em 3925",
        travada.valor
    );

    // Aumenta em 100 o lado direito: funciona.
    let direito = cota_de(&p, 2775.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&direito),
        2875.0,
        false,
        &vazio(),
    )
    .expect("aumentar o lado direito em 100");
    assert!(cotas(&p).iter().any(|c| (c.valor - 2875.0).abs() < 1e-6));
}

#[test]
fn t_a_80_mm_do_canto_corrige_para_mais_e_para_menos_girada() {
    // Retângulo com uma parede que nasce a 80 mm do canto (um T). O trecho de 80 mm faz parte do
    // laço do retângulo; o ruído de ponto flutuante dele não pode recusar a correção de outra medida.
    for graus in [0.0, 30.0] {
        for delta in [50.0, -50.0] {
            let mut eixos = retangulo(3685.0, 2500.0);
            eixos.push((pt(80.0, 0.0), pt(80.0, 1200.0)));
            let mut p = planta(&gira(&eixos, graus));
            let alvo = cotas(&p)
                .into_iter()
                .filter(|c| c.editavel && matches!(c.alvo, Alvo::Aresta { .. }))
                .max_by(|a, b| a.valor.total_cmp(&b.valor))
                .expect("aresta editável");
            let novo = alvo.valor + delta;
            medidas::definir(
                &mut p.projeto,
                p.nivel,
                &alvo_de(&alvo),
                novo,
                false,
                &vazio(),
            )
            .unwrap_or_else(|e| panic!("girada {graus}° com {delta:+}: {e}"));
            assert!(
                cotas(&p).iter().any(|c| (c.valor - novo).abs() < 1e-6),
                "girada {graus}° com {delta:+}: a medida {novo} não apareceu"
            );
        }
    }
}

#[test]
fn conflito_com_uma_trava_diz_o_valor_que_a_medida_teria() {
    // Base travada em 3012 (medida interna). Em cima, digitado 3015: a de cima tem de ser 3012.
    let mut p = planta(&retangulo(3162.0, 3000.0));
    let base = aresta_em(&p, 75.0, 75.0, 3087.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&base), true).expect("travar a base");
    let topo = aresta_em(&p, 2925.0, 75.0, 3087.0);
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&topo),
        3015.0,
        false,
        &vazio(),
    )
    .expect_err("não fecha");
    assert_eq!(
        erro,
        "Não fecha com a medida travada (3012 mm) por 3 mm. Com ela, esta medida seria 3012 mm. Use esse valor, destrave-a ou confira a espessura das paredes."
    );
}

#[test]
fn conflito_de_menos_de_um_milimetro_usa_uma_casa_com_virgula() {
    let mut p = planta(&retangulo(3162.0, 3000.0));
    let base = aresta_em(&p, 75.0, 75.0, 3087.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&base), true).expect("travar a base");
    let topo = aresta_em(&p, 2925.0, 75.0, 3087.0);
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&topo),
        3012.6,
        false,
        &vazio(),
    )
    .expect_err("não fecha");
    assert_eq!(
        erro,
        "Não fecha com a medida travada (3012 mm) por 0,6 mm. Com ela, esta medida seria 3012 mm. Use esse valor, destrave-a ou confira a espessura das paredes."
    );
}

#[test]
fn esquadro_com_espessuras_125_e_150_fica_bit_a_bit() {
    // Paredes de cima e de baixo com 125 mm, as da esquerda e da direita com 150 mm.
    let (w0, h0) = (5150.0, 3125.0);
    let mut p = planta_com(&[
        (pt(0.0, 0.0), pt(w0, 0.0), LadoReferencia::Centro, 125.0),
        (pt(w0, 0.0), pt(w0, h0), LadoReferencia::Centro, 150.0),
        (pt(w0, h0), pt(0.0, h0), LadoReferencia::Centro, 125.0),
        (pt(0.0, h0), pt(0.0, 0.0), LadoReferencia::Centro, 150.0),
    ]);
    // Interior: 5000 por 3000. Corrige e trava 3012 na altura, depois 4987 na largura.
    let altura = cota_de(&p, 3000.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&altura),
        3012.0,
        true,
        &vazio(),
    )
    .expect("altura 3012");
    let largura = cota_de(&p, 5000.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&largura),
        4987.0,
        true,
        &vazio(),
    )
    .expect("largura 4987");

    let paredes: Vec<(PontoPlanta, PontoPlanta)> = p
        .projeto
        .vista()
        .paredes()
        .iter()
        .map(|(_, w)| (w.inicio, w.fim))
        .collect();
    for (a, b) in &paredes {
        if a.x == b.x {
            assert_eq!(
                a.x.to_bits(),
                b.x.to_bits(),
                "vertical deixou de ser vertical"
            );
        } else {
            assert_eq!(
                a.y.to_bits(),
                b.y.to_bits(),
                "horizontal deixou de ser horizontal"
            );
        }
    }
    // Pontas no mesmo lugar (nó compartilhado) são iguais bit a bit.
    let pontas: Vec<PontoPlanta> = paredes.iter().flat_map(|(a, b)| [*a, *b]).collect();
    for x in &pontas {
        for y in &pontas {
            if dist(*x, *y) < 1e-3 {
                assert_eq!(
                    (x.x.to_bits(), x.y.to_bits()),
                    (y.x.to_bits(), y.y.to_bits())
                );
            }
        }
    }
    let travadas: Vec<f64> = cotas(&p)
        .iter()
        .filter(|c| c.trava == Trava::Travada)
        .map(|c| c.valor)
        .collect();
    assert!(
        travadas.iter().any(|v| (v - 3012.0).abs() < 1e-6),
        "{travadas:?}"
    );
    assert!(
        travadas.iter().any(|v| (v - 4987.0).abs() < 1e-6),
        "{travadas:?}"
    );
}

#[test]
fn parede_quase_horizontal_nao_puxa_a_exata() {
    // Parede de 10 000 com 5 mm de desvio (quase horizontal) e outra exata em y = 3000.
    let mut p = planta(&[
        (pt(0.0, 0.0), pt(10000.0, 5.0)),
        (pt(0.0, 3000.0), pt(10000.0, 3000.0)),
    ]);
    let exata = cotas(&p)
        .into_iter()
        .find(|c| matches!(c.alvo, Alvo::Eixo { .. }) && c.de.y > 2000.0)
        .expect("parede exata");
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&exata),
        exata.valor + 200.0,
        false,
        &vazio(),
    )
    .expect("crescer 200");
    let (ini, fim) = ponta_da_parede(&p, p.paredes[1]);
    assert_eq!(
        ini.y.to_bits(),
        3000.0f64.to_bits(),
        "início saiu de y=3000"
    );
    assert_eq!(fim.y.to_bits(), 3000.0f64.to_bits(), "fim saiu de y=3000");
}

#[test]
fn ponta_a_0_6_mm_do_no_fica_bit_a_bit_quando_o_no_para() {
    // Parede de baixo começa a 0,6 mm do canto (dentro da folga do nó). Sem sala: a medida é a do
    // eixo, e o canto (que não anda) fica no lugar.
    let mut p = planta(&[
        (pt(0.0, 3000.0), pt(0.0, 0.0)),
        (pt(0.6, 0.0), pt(4000.0, 0.0)),
    ]);
    let fundo = cotas(&p)
        .into_iter()
        .find(|c| matches!(c.alvo, Alvo::Eixo { .. }) && c.de.x > 0.5)
        .expect("eixo do fundo");
    assert!((fundo.valor - 3999.4).abs() < 1e-6, "fundo {}", fundo.valor);
    let novo = fundo.valor + 100.0;
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&fundo),
        novo,
        false,
        &vazio(),
    )
    .expect("crescer o fundo");
    let (ini, _) = ponta_da_parede(&p, p.paredes[1]);
    assert_eq!(
        ini.x.to_bits(),
        0.6f64.to_bits(),
        "ponta saiu do lugar: {}",
        ini.x
    );
    assert_eq!(ini.y.to_bits(), 0.0f64.to_bits());
}

#[test]
fn definir_com_o_mesmo_valor_recusa_sem_mexer() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let c = cota_de(&p, 3850.0);
    let antes = p.projeto.clone();
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        3850.0,
        false,
        &vazio(),
    )
    .expect_err("valor igual");
    assert_eq!(erro, "Essa medida já é essa.");
    assert!(p.projeto == antes, "recusa deixa o projeto idêntico");
}

#[test]
fn eixo_com_t_na_face_mede_o_trecho_real() {
    // Parede de baixo e uma divisória que chega à face dela: o eixo mede de face a ponta.
    let mut p = planta(&[
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(2000.0, 75.0), pt(2000.0, 2925.0)),
    ]);
    let eixo_da_divisoria = |p: &Planta| {
        cotas(p)
            .into_iter()
            .find(|c| {
                matches!(c.alvo, Alvo::Eixo { .. })
                    && (c.de.x - 2000.0).abs() < 0.5
                    && (c.ate.x - 2000.0).abs() < 0.5
            })
            .expect("eixo da divisória")
    };
    let divisoria = eixo_da_divisoria(&p);
    assert!(
        (divisoria.valor - 2850.0).abs() < 1e-6,
        "valor {}",
        divisoria.valor
    );
    assert!((divisoria.de.y - 75.0).abs() < 1e-6 && (divisoria.ate.y - 2925.0).abs() < 1e-6);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&divisoria),
        2950.0,
        false,
        &vazio(),
    )
    .expect("digitar 2950");
    let depois = eixo_da_divisoria(&p);
    assert!(
        (depois.valor - 2950.0).abs() < 1e-6,
        "valor depois {}",
        depois.valor
    );
}

/// Cômodo com o contorno desenhado (não é o detectado): tem um degrau na face da parede da direita.
fn contorno_desenhado() -> Vec<PontoPlanta> {
    vec![
        pt(75.0, 75.0),
        pt(3925.0, 75.0),
        pt(3925.0, 1000.0),
        pt(3500.0, 1500.0),
        pt(3925.0, 2000.0),
        pt(3925.0, 2925.0),
        pt(75.0, 2925.0),
    ]
}

#[test]
fn comodo_que_nao_acompanha_e_contado_na_previa() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    let rect = cota_de(&p, 3850.0);
    let (nivel, ambiente) = (p.nivel, p.ambiente);
    p.projeto
        .transacao("cômodo desenhado", |tx| {
            Ok(tx.inserir(modelo::Comodo {
                nome: "Desenhado".into(),
                nivel,
                ambiente: Some(ambiente),
                contorno: contorno_desenhado(),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            }))
        })
        .expect("cômodo desenhado");
    // Piso com contorno próprio no cômodo retangular, que é o que muda.
    let retangular = p
        .projeto
        .vista()
        .comodos()
        .iter()
        .find(|(_, c)| c.contorno.len() == 4)
        .map(|(id, _)| id)
        .expect("cômodo retangular");
    p.projeto
        .transacao("piso com contorno", |tx| {
            Ok(tx.inserir(modelo::Piso {
                comodo: retangular,
                acabamento: "Porcelanato".into(),
                material: None,
                espessura: 10.0,
                contorno: Some(vec![
                    pt(75.0, 75.0),
                    pt(3925.0, 75.0),
                    pt(3925.0, 2925.0),
                    pt(75.0, 2925.0),
                ]),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("piso");
    let previa =
        medidas::prever(&p.projeto, p.nivel, &alvo_de(&rect), 3950.0, &vazio()).expect("prever");
    assert_eq!(
        previa.comodos_que_nao_acompanham, 2,
        "o cômodo desenhado e o piso com contorno próprio"
    );
}

#[derive(Clone, Copy)]
enum Lado {
    Baixo,
    Cima,
    Esquerda,
    Direita,
}

/// Cota da aresta do cômodo que contém `ponto` (pelo contorno) de um lado dele.
fn aresta_do_comodo(p: &Planta, ponto: (f64, f64), lado: Lado) -> Cota {
    let comodo = p
        .projeto
        .vista()
        .comodos()
        .iter()
        .find(|(_, c)| {
            let (x0, x1) = c
                .contorno
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
            let (y0, y1) = c
                .contorno
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)));
            ponto.0 > x0 && ponto.0 < x1 && ponto.1 > y0 && ponto.1 < y1
        })
        .map(|(id, _)| id)
        .expect("cômodo do ponto");
    let do_comodo: Vec<Cota> = cotas(p)
        .into_iter()
        .filter(|c| c.comodo == Some(comodo) && matches!(c.alvo, Alvo::Aresta { .. }))
        .collect();
    let horizontal = matches!(lado, Lado::Baixo | Lado::Cima);
    let escolhida = do_comodo
        .iter()
        .filter(|c| {
            let h = (c.de.y - c.ate.y).abs() < 0.5;
            h == horizontal
        })
        .min_by(|a, b| {
            let (ka, kb) = match lado {
                Lado::Baixo => ((a.de.y + a.ate.y), (b.de.y + b.ate.y)),
                Lado::Cima => (-(a.de.y + a.ate.y), -(b.de.y + b.ate.y)),
                Lado::Esquerda => ((a.de.x + a.ate.x), (b.de.x + b.ate.x)),
                Lado::Direita => (-(a.de.x + a.ate.x), -(b.de.x + b.ate.x)),
            };
            ka.total_cmp(&kb)
        })
        .expect("aresta do lado pedido");
    escolhida.clone()
}

#[test]
fn casa_com_cinco_comodos_oito_correcoes_seguidas() {
    // Casa de 9000 x 6000 com cinco cômodos: paredes de 150 mm, divisórias de face a face.
    //   A (esquerda) | B C (embaixo) | D E (em cima)
    let mut p = planta(&[
        (pt(0.0, 0.0), pt(9000.0, 0.0)),
        (pt(9000.0, 0.0), pt(9000.0, 6000.0)),
        (pt(9000.0, 6000.0), pt(0.0, 6000.0)),
        (pt(0.0, 6000.0), pt(0.0, 0.0)),
        (pt(3000.0, 0.0), pt(3000.0, 6000.0)),
        (pt(6000.0, 0.0), pt(6000.0, 6000.0)),
        (pt(3000.0, 3000.0), pt(9000.0, 3000.0)),
    ]);
    assert_eq!(
        p.projeto.vista().comodos().iter().count(),
        5,
        "cinco cômodos"
    );
    // Geometria final, consistente: x1 = 2961,5; x2 = 6083,25; x3 = 9042,75; y3 = 3117,5; H = 6226,25.
    // (Medida interna = distância entre faces; cada parede tem 150 mm, então a medida é o vão − 150.)
    let passos: [((f64, f64), Lado, f64); 8] = [
        ((1500.0, 3000.0), Lado::Baixo, 2811.5), // A, por baixo: x1 − 150
        ((4500.0, 1500.0), Lado::Baixo, 2971.75), // B, por baixo: x2 − x1 − 150
        ((7500.0, 1500.0), Lado::Baixo, 2809.5), // C, por baixo: x3 − x2 − 150
        ((1500.0, 3000.0), Lado::Esquerda, 6076.25), // A, altura: H − 150
        ((4500.0, 1500.0), Lado::Direita, 2967.5), // B, altura: y3 − 150 (pela direita)
        ((4500.0, 4500.0), Lado::Baixo, 2971.75), // D, por baixo (já implicado)
        ((4500.0, 4500.0), Lado::Esquerda, 2958.75), // D, altura: H − y3 − 150 (já implicado)
        ((7500.0, 4500.0), Lado::Cima, 2809.5),  // E, por cima (já implicado)
    ];
    let mut travados: Vec<f64> = Vec::new();
    for (passo, (ponto, lado, valor)) in passos.into_iter().enumerate() {
        let antes = trechos_do_projeto(&p);
        let cotas_antes = cotas(&p);
        let cota = aresta_do_comodo(&p, ponto, lado);
        let indice = cotas_antes
            .iter()
            .position(|c| c.de == cota.de && c.ate == cota.ate)
            .expect("índice da cota");
        let previa = medidas::prever(&p.projeto, p.nivel, &alvo_de(&cota), valor, &vazio())
            .unwrap_or_else(|e| panic!("passo {}: prever: {e}", passo + 1));
        medidas::definir(
            &mut p.projeto,
            p.nivel,
            &alvo_de(&cota),
            valor,
            true,
            &vazio(),
        )
        .unwrap_or_else(|e| panic!("passo {}: {e}", passo + 1));
        travados.push(valor);
        // O que a prévia disse que mudaria é o que mudou. A ordem das cotas pode mudar quando os
        // contornos andam, então compara-se o conjunto de valores: antes, menos o alvo e os `de` da
        // prévia, mais o alvo com o valor pedido e os `para`, tem de ser o conjunto depois.
        let cotas_depois = cotas(&p);
        assert_eq!(cotas_antes.len(), cotas_depois.len(), "passo {}", passo + 1);
        let mut esperado: Vec<f64> = cotas_antes.iter().map(|c| c.valor).collect();
        esperado.remove(indice);
        esperado.push(valor);
        for m in &previa.mudancas {
            let k = esperado
                .iter()
                .position(|v| (v - m.de).abs() < 1e-6)
                .unwrap_or_else(|| panic!("passo {}: de {} não estava nas cotas", passo + 1, m.de));
            esperado.remove(k);
            esperado.push(m.para);
        }
        let mut real: Vec<f64> = cotas_depois.iter().map(|c| c.valor).collect();
        esperado.sort_by(|a, b| a.total_cmp(b));
        real.sort_by(|a, b| a.total_cmp(b));
        for (e, r) in esperado.iter().zip(&real) {
            assert!(
                (e - r).abs() < 0.01,
                "passo {}: prévia {:?} não bate com o que mudou: esperado {esperado:?}, real {real:?}",
                passo + 1,
                previa.mudancas
            );
        }
        // Ângulos retos exatos.
        for (a, b) in trechos_do_projeto(&p) {
            if a.x == b.x {
                assert_eq!(
                    a.x.to_bits(),
                    b.x.to_bits(),
                    "passo {}: vertical",
                    passo + 1
                );
            } else {
                assert_eq!(
                    a.y.to_bits(),
                    b.y.to_bits(),
                    "passo {}: horizontal",
                    passo + 1
                );
            }
        }
        // Cada medida travada até aqui aparece em cota Travada, com o valor gravado (0,5 mm).
        let travadas_agora: Vec<f64> = cotas(&p)
            .iter()
            .filter(|c| c.trava == Trava::Travada)
            .map(|c| c.valor)
            .collect();
        for v in &travados {
            assert!(
                travadas_agora.iter().any(|t| (t - v).abs() <= 0.5),
                "passo {}: a trava {v} não aparece em cota Travada: {travadas_agora:?}",
                passo + 1
            );
        }
        // Pontas de parede que andaram (nó que mudou). Parede sem nenhuma ponta dessas fica igual, bit a bit.
        let depois = trechos_do_projeto(&p);
        assert_eq!(antes.len(), depois.len());
        let pontas_que_andaram: Vec<PontoPlanta> = antes
            .iter()
            .zip(&depois)
            .flat_map(|((a, b), (c, d))| {
                let mut v = Vec::new();
                if dist(*a, *c) > 1e-9 {
                    v.push(*a);
                }
                if dist(*b, *d) > 1e-9 {
                    v.push(*b);
                }
                v
            })
            .collect();
        for (k, ((a, b), (c, d))) in antes.iter().zip(&depois).enumerate() {
            let toca_no_que_andou = [*a, *b]
                .iter()
                .any(|p| pontas_que_andaram.iter().any(|q| dist(*p, *q) <= 1.0));
            if toca_no_que_andou {
                continue;
            }
            assert_eq!(
                (a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()),
                (c.x.to_bits(), c.y.to_bits(), d.x.to_bits(), d.y.to_bits()),
                "passo {}: parede {k} sem ponta em nó que andou mudou",
                passo + 1
            );
        }
    }
}

#[test]
fn conflito_com_duas_travas_cita_as_duas_e_a_medida_teria_o_valor_certo() {
    // L do contrato: fundo 5150 (interior 5000) e topo 2000 travados; o pé pedido em 3100 teria 3000.
    let mut p = planta_em_l_do_contrato();
    let fundo = cota_de(&p, 5000.0);
    let topo = aresta_em(&p, 3925.0, 75.0, 2075.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&fundo), true).expect("travar fundo");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&topo), true).expect("travar topo");
    let pe = cota_de(&p, 3000.0);
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&pe),
        3100.0,
        false,
        &vazio(),
    )
    .expect_err("não fecha");
    assert_eq!(
        erro,
        "Não fecha com as medidas travadas (2000 e 5000 mm) por 100 mm. Com elas, esta medida seria 3000 mm. Use esse valor, destrave uma delas ou confira a espessura das paredes."
    );
}

#[test]
fn porta_e_ponto_andam_com_o_inicio_da_parede_mesmo_com_o_trecho_parado() {
    // Sala 4000x3000 com divisória de eixo a eixo em x = 2000. A parede de baixo vai de (0,0) a
    // (4000,0). Corrige-se a metade esquerda (1850) para 1950: o canto esquerdo vai para −100 e o
    // trecho da porta (à direita da divisória) não tem nó que ande. A posição é medida do início da
    // parede, então ela tem de acompanhar o início: 2600 e 3100, e a posição absoluta não muda.
    let mut eixos = retangulo(4000.0, 3000.0);
    eixos.push((pt(2000.0, 0.0), pt(2000.0, 3000.0)));
    let mut p = planta(&eixos);
    let fundo = p.paredes[0];
    let porta = inserir_abertura(&mut p, porta_em(fundo, 2500.0, 900.0));
    let ponto = inserir_ponto(&mut p, ponto_em_parede(fundo, 3000.0));
    let metade = aresta_em(&p, 75.0, 75.0, 1925.0);
    assert!(
        (metade.valor - 1850.0).abs() < 1e-6,
        "metade {}",
        metade.valor
    );
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&metade),
        1950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a metade esquerda para 1950");

    let (ini, _) = ponta_da_parede(&p, fundo);
    assert!((ini.x + 100.0).abs() < 1e-6, "canto esquerdo em {}", ini.x);
    let pos_porta = posicao_da_abertura(&p, porta);
    assert!(
        (pos_porta - 2600.0).abs() < 1e-6,
        "porta na posição {pos_porta}"
    );
    assert!(
        (ini.x + pos_porta - 2500.0).abs() < 1e-6,
        "porta saiu do lugar: {}",
        ini.x + pos_porta
    );
    let pos_ponto = posicao_do_ponto(&p, ponto);
    assert!(
        (pos_ponto - 3100.0).abs() < 1e-6,
        "ponto na posição {pos_ponto}"
    );
    assert!(
        (ini.x + pos_ponto - 3000.0).abs() < 1e-6,
        "ponto saiu do lugar: {}",
        ini.x + pos_ponto
    );
}

#[test]
fn porta_e_ponto_andam_com_o_inicio_da_parede_no_sentido_contrario() {
    // Mesma sala, com a parede de baixo no sentido contrário: começa em (4000,0). Corrige-se a metade
    // direita (1850 para 1950): o início vai para 4100 e o trecho da porta (à esquerda da divisória)
    // fica parado. A posição, medida do início (agora 4100), vai para 2600 e 3100; a absoluta não muda.
    let mut eixos = vec![
        (pt(4000.0, 0.0), pt(0.0, 0.0)),
        (pt(0.0, 0.0), pt(0.0, 3000.0)),
        (pt(0.0, 3000.0), pt(4000.0, 3000.0)),
        (pt(4000.0, 3000.0), pt(4000.0, 0.0)),
    ];
    eixos.push((pt(2000.0, 0.0), pt(2000.0, 3000.0)));
    let mut p = planta(&eixos);
    let fundo = p.paredes[0];
    let porta = inserir_abertura(&mut p, porta_em(fundo, 2500.0, 900.0));
    let ponto = inserir_ponto(&mut p, ponto_em_parede(fundo, 3000.0));
    let metade = aresta_em(&p, 75.0, 2075.0, 3925.0);
    assert!(
        (metade.valor - 1850.0).abs() < 1e-6,
        "metade {}",
        metade.valor
    );
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&metade),
        1950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a metade direita para 1950");

    let (ini, _) = ponta_da_parede(&p, fundo);
    assert!((ini.x - 4100.0).abs() < 1e-6, "canto direito em {}", ini.x);
    // Sentido contrário: a posição cresce para a esquerda, então a distância absoluta é ini − posição.
    let pos_porta = posicao_da_abertura(&p, porta);
    assert!(
        (pos_porta - 2600.0).abs() < 1e-6,
        "porta na posição {pos_porta}"
    );
    assert!(
        (ini.x - pos_porta - 1500.0).abs() < 1e-6,
        "porta saiu do lugar: {}",
        ini.x - pos_porta
    );
    let pos_ponto = posicao_do_ponto(&p, ponto);
    assert!(
        (pos_ponto - 3100.0).abs() < 1e-6,
        "ponto na posição {pos_ponto}"
    );
    assert!(
        (ini.x - pos_ponto - 1000.0).abs() < 1e-6,
        "ponto saiu do lugar: {}",
        ini.x - pos_ponto
    );
}

#[test]
fn ponta_a_0_6_mm_do_no_acompanha_o_no_que_anda() {
    // Sala 4000x3000. A parede de baixo termina em (4000.6, 0): 0,6 mm além do canto (4000,0), que é
    // o nó da parede da direita. Corrige-se o fundo (3850 para 3950): o canto anda para 4100 e a ponta
    // tem de ir junto, com a folga de 0,6 mm. As paredes horizontais continuam horizontais, bit a bit.
    let mut p = planta_com(&[
        (
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            LadoReferencia::Centro,
            E,
        ),
        (
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
            LadoReferencia::Centro,
            E,
        ),
        (pt(0.0, 3000.0), pt(0.0, 0.0), LadoReferencia::Centro, E),
        (pt(0.0, 0.0), pt(4000.6, 0.0), LadoReferencia::Centro, E),
    ]);
    let fundo = aresta_em(&p, 75.0, 75.0, 3925.0);
    assert!((fundo.valor - 3850.0).abs() < 1e-6, "fundo {}", fundo.valor);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&fundo),
        3950.0,
        false,
        &vazio(),
    )
    .expect("corrigir o fundo para 3950");

    let (ini_fundo, fim_fundo) = ponta_da_parede(&p, p.paredes[3]);
    let (dir_canto, _) = ponta_da_parede(&p, p.paredes[0]);
    assert!(
        ((fim_fundo.x - dir_canto.x) - 0.6).abs() < 1e-6,
        "folga da ponta mudou: {}",
        fim_fundo.x - dir_canto.x
    );
    assert!(
        (dir_canto.x - 4100.0).abs() < 1e-6,
        "canto em {}",
        dir_canto.x
    );
    assert_eq!(
        ini_fundo.y.to_bits(),
        fim_fundo.y.to_bits(),
        "fundo deixou de ser horizontal"
    );
    assert_eq!(fim_fundo.y.to_bits(), 0.0f64.to_bits());
    // Com a ponta a 0,6 mm do nó, a cota pedida fica a até 1 mm do valor.
    let nova = aresta_em(&p, 75.0, 75.0, 4025.0).valor;
    assert!((nova - 3950.0).abs() <= 1.0, "cota depois {nova}");
}

#[test]
fn colineares_com_divisoria_na_emenda_travada_vale_e_o_degrau_nao_e_editavel() {
    // Lado de cima: 4000 (parede de 150) e 2000 (parede de 300), com uma divisória de (4000,0) até a
    // face da parede de cima, na emenda. O pedaço de cima à esquerda, de 3925, é travado. Corrigir a
    // base vale, e a trava continua em 3925. O degrau de 75 mm na emenda tem os dois vértices no
    // mesmo nó: não é editável, nem travável.
    let mut p = planta_com(&[
        (pt(0.0, 0.0), pt(6000.0, 0.0), LadoReferencia::Centro, 150.0),
        (
            pt(6000.0, 0.0),
            pt(6000.0, 3000.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (
            pt(6000.0, 3000.0),
            pt(4000.0, 3000.0),
            LadoReferencia::Centro,
            300.0,
        ),
        (
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (pt(0.0, 3000.0), pt(0.0, 0.0), LadoReferencia::Centro, 150.0),
        (
            pt(4000.0, 0.0),
            pt(4000.0, 2925.0),
            LadoReferencia::Centro,
            150.0,
        ),
    ]);
    let degrau = aresta_em_x(&p, 4000.0, 2850.0, 2925.0);
    assert!(!degrau.editavel, "degrau na emenda não pode ser editável");
    let erro = medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&degrau), true)
        .expect_err("degrau não pode ser travado");
    assert_eq!(erro, "Essa medida não pode ser travada aqui.");
    let erro = medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&degrau),
        100.0,
        false,
        &vazio(),
    )
    .expect_err("degrau não pode ser corrigido");
    assert_eq!(erro, "Essa medida não pode ser corrigida aqui.");

    let topo = aresta_em(&p, 2925.0, 75.0, 4000.0);
    assert!((topo.valor - 3925.0).abs() < 1e-6, "topo {}", topo.valor);
    assert!(topo.editavel, "pedaço de cima precisa ser editável");
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&topo), true)
        .expect("travar o pedaço de cima");

    let base = cota_de(&p, 5850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&base),
        5950.0,
        false,
        &vazio(),
    )
    .expect("corrigir a base em +100");
    let travadas: Vec<Cota> = cotas(&p)
        .into_iter()
        .filter(|c| c.trava == Trava::Travada)
        .collect();
    assert!(
        travadas.iter().any(|c| (c.valor - 3925.0).abs() < 1e-6),
        "trava do pedaço de cima perdeu o valor: {:?}",
        travadas.iter().map(|c| c.valor).collect::<Vec<_>>()
    );
    assert!(cotas(&p).iter().any(|c| (c.valor - 5950.0).abs() < 1e-6));
}

/// Aresta horizontal sobre `y` cuja ponta esquerda está em `x`, com a outra ponta em `y2` (vertical).
/// Serve para o degrau vertical da emenda, que vai de (x, y1) a (x, y2).
fn aresta_em_x(p: &Planta, x: f64, y1: f64, y2: f64) -> Cota {
    cotas(p)
        .into_iter()
        .find(|c| {
            matches!(c.alvo, Alvo::Aresta { .. })
                && (c.de.x - x).abs() < 0.5
                && (c.ate.x - x).abs() < 0.5
                && (c.de.y.min(c.ate.y) - y1).abs() < 0.5
                && (c.de.y.max(c.ate.y) - y2).abs() < 0.5
        })
        .unwrap_or_else(|| panic!("nenhuma aresta vertical em x={x}"))
}

// ---------------------------------------------------------------------------------------------
// Aberturas empilhadas (PR 4b): uma sobreposição que já existia (projeto importado) não trava a
// correção; só recusa se a sobreposição cresceu.
// ---------------------------------------------------------------------------------------------

#[test]
fn aberturas_ja_sobrepostas_nao_travam_a_correcao() {
    let mut p = planta(&retangulo_com_divisorias(4000.0, 3000.0, &[2000.0]));
    let topo = p.paredes[2];
    // Duas portas de 800 mm que já se sobrepõem em 300 mm (projeto importado). Ambas estão no trecho
    // da parede que a correção desloca, então as duas andam juntas e a sobreposição não cresce.
    let a = inserir_abertura(&mut p, porta_em(topo, 2200.0, 800.0));
    let b = inserir_abertura(&mut p, porta_em(topo, 2700.0, 800.0));
    let c = cota_de_aresta(&p, 3925.0, 2925.0, 1850.0);
    medidas::definir(
        &mut p.projeto,
        p.nivel,
        &alvo_de(&c),
        1950.0,
        false,
        &vazio(),
    )
    .expect("sobreposição que já existia não recusa a correção");
    let pa = posicao_da_abertura(&p, a);
    let pb = posicao_da_abertura(&p, b);
    assert!((pa - 2300.0).abs() < 1e-6, "posição de a: {pa}");
    assert!((pb - 2800.0).abs() < 1e-6, "posição de b: {pb}");
}

/// A cota (aresta do contorno) que começa em `(x, y)` e tem o valor dado.
fn cota_de_aresta(p: &Planta, x: f64, y: f64, valor: f64) -> Cota {
    cotas(p)
        .into_iter()
        .find(|c| {
            matches!(&c.alvo, Alvo::Aresta { de, .. } if (de.x - x).abs() < 1e-6 && (de.y - y).abs() < 1e-6)
                && (c.valor - valor).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("nenhuma aresta de {valor} mm a partir de ({x}, {y})"))
}

// ---------------------------------------------------------------------------------------------
// Situação de cada cota (P0a): conferida, calculada ou estimada.
// ---------------------------------------------------------------------------------------------

use croqui::medidas::Situacao::{Calculada, Conferir, Estimada};

fn situacoes(p: &Planta) -> Vec<(Cota, medidas::Situacao)> {
    medidas::cotas_com_situacao(&p.projeto, p.nivel)
}

/// Quantas cotas estão (conferidas, calculadas, estimadas).
fn contagem(p: &Planta) -> (usize, usize, usize) {
    let s = situacoes(p);
    let conta = |x: medidas::Situacao| s.iter().filter(|(_, v)| *v == x).count();
    (
        conta(medidas::Situacao::Conferida),
        conta(Calculada),
        conta(Estimada),
    )
}

/// A cota de aresta cujas pontas são `a` e `b`, em qualquer ordem (a até 0,5 mm).
fn entre(c: &Cota, a: PontoPlanta, b: PontoPlanta) -> bool {
    matches!(c.alvo, Alvo::Aresta { .. })
        && ((perto_de(c.de, a) && perto_de(c.ate, b)) || (perto_de(c.de, b) && perto_de(c.ate, a)))
}

fn cota_entre(p: &Planta, a: PontoPlanta, b: PontoPlanta) -> Cota {
    cotas(p)
        .into_iter()
        .find(|c| entre(c, a, b))
        .unwrap_or_else(|| panic!("nenhuma aresta entre {a:?} e {b:?}"))
}

fn situacao_entre(p: &Planta, a: PontoPlanta, b: PontoPlanta) -> medidas::Situacao {
    situacoes(p)
        .into_iter()
        .find(|(c, _)| entre(c, a, b))
        .map(|(_, s)| s)
        .unwrap_or_else(|| panic!("nenhuma aresta entre {a:?} e {b:?}"))
}

fn travar_entre(p: &mut Planta, a: PontoPlanta, b: PontoPlanta) {
    let c = cota_entre(p, a, b);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&c), true).expect("travar medida");
}

#[test]
fn situacao_do_retangulo_vai_de_4_a_2_a_0_estimadas() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    assert_eq!(contagem(&p), (0, 0, 4));
    // Trava uma 2850 (vertical): ela fica conferida, a outra 2850 calculada, as 3850 estimadas.
    let vertical = cota_de(&p, 2850.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&vertical), true).expect("travar 2850");
    assert_eq!(contagem(&p), (1, 1, 2));
    let s = situacoes(&p);
    let com_valor = |v: f64, sit: medidas::Situacao| {
        s.iter()
            .filter(|(c, x)| (c.valor - v).abs() < 1e-6 && *x == sit)
            .count()
    };
    assert_eq!(com_valor(2850.0, Calculada), 1);
    assert_eq!(com_valor(3850.0, Estimada), 2);
    // Trava uma 3850: nenhuma estimada sobra.
    let horizontal = cota_de(&p, 3850.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&horizontal), true).expect("travar 3850");
    assert_eq!(contagem(&p), (2, 2, 0));
}

#[test]
fn situacao_do_l_precisa_de_quatro_travas() {
    let mut p = planta(&[
        (pt(0.0, 0.0), pt(5000.0, 0.0)),
        (pt(5000.0, 0.0), pt(5000.0, 2000.0)),
        (pt(5000.0, 2000.0), pt(3000.0, 2000.0)),
        (pt(3000.0, 2000.0), pt(3000.0, 5000.0)),
        (pt(3000.0, 5000.0), pt(0.0, 5000.0)),
        (pt(0.0, 5000.0), pt(0.0, 0.0)),
    ]);
    // Paredes de 150 mm no eixo: a face de dentro fica a 75 mm dele.
    let direita_1850 = (pt(4925.0, 75.0), pt(4925.0, 1925.0));
    let topo_2000 = (pt(4925.0, 1925.0), pt(2925.0, 1925.0));
    let degrau_3000 = (pt(2925.0, 1925.0), pt(2925.0, 4925.0));
    let topo_2850 = (pt(2925.0, 4925.0), pt(75.0, 4925.0));
    let esquerda_4850 = (pt(75.0, 75.0), pt(75.0, 4925.0));
    let fundo_4850 = (pt(75.0, 75.0), pt(4925.0, 75.0));
    assert_eq!(contagem(&p), (0, 0, 6));
    travar_entre(&mut p, direita_1850.0, direita_1850.1);
    assert_eq!(contagem(&p), (1, 0, 5));
    travar_entre(&mut p, topo_2000.0, topo_2000.1);
    assert_eq!(contagem(&p), (2, 0, 4));
    travar_entre(&mut p, degrau_3000.0, degrau_3000.1);
    // Depois da terceira, a vertical de 4850 já é decidida pelas outras.
    assert_eq!(
        situacao_entre(&p, esquerda_4850.0, esquerda_4850.1),
        Calculada
    );
    assert_eq!(contagem(&p), (3, 1, 2));
    travar_entre(&mut p, topo_2850.0, topo_2850.1);
    // Depois da quarta, a horizontal de 4850 também.
    assert_eq!(situacao_entre(&p, fundo_4850.0, fundo_4850.1), Calculada);
    assert_eq!(contagem(&p), (4, 2, 0));
}

#[test]
fn situacao_atravessa_a_parede_comum() {
    let mut p = planta(&retangulo_com_divisorias(6000.0, 3000.0, &[2500.0]));
    assert_eq!(cotas(&p).len(), 8);
    // Trava a 2850 da esquerda: as outras três 2850 se decidem, inclusive as do outro cômodo.
    travar_entre(&mut p, pt(75.0, 75.0), pt(75.0, 2925.0));
    assert_eq!(contagem(&p), (1, 3, 4));
    for (a, b) in [
        (pt(2425.0, 75.0), pt(2425.0, 2925.0)),
        (pt(2575.0, 75.0), pt(2575.0, 2925.0)),
        (pt(5925.0, 75.0), pt(5925.0, 2925.0)),
    ] {
        assert_eq!(situacao_entre(&p, a, b), Calculada);
    }
    // As de 2350 e 3350 continuam estimadas.
    for (a, b) in [
        (pt(75.0, 75.0), pt(2425.0, 75.0)),
        (pt(75.0, 2925.0), pt(2425.0, 2925.0)),
        (pt(2575.0, 75.0), pt(5925.0, 75.0)),
        (pt(2575.0, 2925.0), pt(5925.0, 2925.0)),
    ] {
        assert_eq!(situacao_entre(&p, a, b), Estimada);
    }
}

#[test]
fn situacao_com_paredes_em_linha() {
    let mut p = planta(&[
        (pt(0.0, 0.0), pt(2500.0, 0.0)),
        (pt(2500.0, 0.0), pt(6000.0, 0.0)),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0)),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0)),
        (pt(0.0, 3000.0), pt(0.0, 0.0)),
    ]);
    // Lado de baixo: duas cotas, 2425 e 3425.
    let fundo_2425 = (pt(75.0, 75.0), pt(2500.0, 75.0));
    let fundo_3425 = (pt(2500.0, 75.0), pt(5925.0, 75.0));
    let topo_5850 = (pt(5925.0, 2925.0), pt(75.0, 2925.0));
    assert_eq!(cotas(&p).len(), 5);
    travar_entre(&mut p, fundo_3425.0, fundo_3425.1);
    assert_eq!(situacao_entre(&p, fundo_2425.0, fundo_2425.1), Estimada);
    assert_eq!(situacao_entre(&p, topo_5850.0, topo_5850.1), Estimada);
    assert_eq!(contagem(&p), (1, 0, 4));
    travar_entre(&mut p, topo_5850.0, topo_5850.1);
    assert_eq!(situacao_entre(&p, fundo_2425.0, fundo_2425.1), Calculada);
    assert_eq!(contagem(&p), (2, 1, 2));
}

#[test]
fn situacao_da_cota_de_eixo() {
    let p = planta(&[(pt(0.0, 0.0), pt(3000.0, 0.0))]);
    let s = situacoes(&p);
    assert_eq!(s.len(), 1);
    assert!(matches!(s[0].0.alvo, Alvo::Eixo { .. }));
    assert_eq!(s[0].1, Estimada);
}

#[test]
fn situacao_da_trava_vencida_e_conferir() {
    let mut p = planta(&retangulo(4000.0, 3000.0));
    // Mesma trava vencida de `trava_vencida_vira_conferir_e_nao_atrapalha`: as pontas não existem.
    p.projeto
        .transacao("trava", |tx| {
            tx.inserir(modelo::Comodo {
                nome: "Sala".into(),
                nivel: p.nivel,
                ambiente: Some(p.ambiente),
                contorno: vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![modelo::MedidaTravada {
                    de: pt(500.0, 500.0),
                    ate: pt(1500.0, 500.0),
                }],
            });
            Ok(())
        })
        .expect("comodo com trava");
    let vencidas = situacoes(&p).iter().filter(|(_, s)| *s == Conferir).count();
    assert_eq!(vencidas, 1);
    // A trava vencida não determina nenhuma das outras: as quatro continuam estimadas.
    assert_eq!(contagem(&p), (0, 0, 4));
}

#[test]
fn situacao_nao_depende_do_angulo() {
    let eixos = gira(&retangulo_com_divisorias(6000.0, 3000.0, &[2500.0]), 30.0);
    let mut p = planta(&eixos);
    assert_eq!(contagem(&p), (0, 0, 8));
    let c = cota_de(&p, 2850.0);
    medidas::travar(&mut p.projeto, p.nivel, &alvo_de(&c), true).expect("travar 2850 girada");
    assert_eq!(contagem(&p), (1, 3, 4));
}

#[test]
fn cotas_com_situacao_traz_as_cotas_na_ordem() {
    let mut cenarios = vec![
        planta(&retangulo(4000.0, 3000.0)),
        planta_em_l(),
        planta(&retangulo_com_divisorias(6000.0, 3000.0, &[2500.0])),
        planta(&gira(
            &retangulo_com_divisorias(6000.0, 3000.0, &[2500.0]),
            30.0,
        )),
        planta(&[(pt(0.0, 0.0), pt(3000.0, 0.0))]),
    ];
    let mut travada = planta(&retangulo(4000.0, 3000.0));
    let c = cota_de(&travada, 2850.0);
    medidas::travar(&mut travada.projeto, travada.nivel, &alvo_de(&c), true).expect("travar");
    cenarios.push(travada);
    for p in &cenarios {
        let com: Vec<Cota> = situacoes(p).into_iter().map(|(c, _)| c).collect();
        assert_eq!(com, cotas(p));
        let (primeira, segunda) = (situacoes(p), situacoes(p));
        assert_eq!(primeira, segunda);
    }
    let vazio_p = Projeto::novo("vazio");
    assert!(medidas::cotas_com_situacao(&vazio_p, Id::novo()).is_empty());
    for nome in ["obra-com-moveis.axarq", "obra-sem-moveis.axarq"] {
        let projeto = abrir_exemplo(nome);
        let nivel = projeto
            .niveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .unwrap_or_else(Id::novo);
        let com: Vec<Cota> = medidas::cotas_com_situacao(&projeto, nivel)
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        assert_eq!(com, medidas::medidas_da_planta(&projeto, nivel), "{nome}");
    }
}

#[test]
fn situacao_de_muitas_paredes_em_tempo_razoavel() {
    // Grade de 12 x 7 cômodos de 1000 mm: 13 paredes verticais e 8 horizontais, 84 cômodos.
    let mut eixos: Vec<(PontoPlanta, PontoPlanta)> = Vec::new();
    for i in 0..=12 {
        let x = 1000.0 * f64::from(i);
        eixos.push((pt(x, 0.0), pt(x, 7000.0)));
    }
    for j in 0..=7 {
        let y = 1000.0 * f64::from(j);
        eixos.push((pt(0.0, y), pt(12000.0, y)));
    }
    let p = planta(&eixos);
    let inicio = Instant::now();
    let s = situacoes(&p);
    let decorrido = inicio.elapsed();
    eprintln!("grade de 21 paredes: {} cotas em {decorrido:?}", s.len());
    assert_eq!(s.len(), 336);
    assert!(decorrido.as_secs_f64() < 5.0, "demorou {decorrido:?}");
}

#[test]
fn sem_trava_a_resposta_e_direta() {
    // Mesma grade de 12 x 7 cômodos, sem nenhuma cota travada: toda cota é palpite do desenho.
    let mut eixos: Vec<(PontoPlanta, PontoPlanta)> = Vec::new();
    for i in 0..=12 {
        let x = 1000.0 * f64::from(i);
        eixos.push((pt(x, 0.0), pt(x, 7000.0)));
    }
    for j in 0..=7 {
        let y = 1000.0 * f64::from(j);
        eixos.push((pt(0.0, y), pt(12000.0, y)));
    }
    let p = planta(&eixos);
    let inicio = Instant::now();
    let s = situacoes(&p);
    let decorrido = inicio.elapsed();
    eprintln!(
        "sem trava, grade de 21 paredes: {} cotas em {decorrido:?}",
        s.len()
    );
    assert_eq!(s.len(), 336);
    assert!(
        s.iter().all(|(_, v)| *v == Estimada),
        "sem trava, toda cota é estimada"
    );
}
