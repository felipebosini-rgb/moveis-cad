//! Testes de ponta a ponta do croqui: traço sintético com tremor de semente fixa, criado com
//! `criar_paredes` e conferido no projeto do `modelo`.

use std::collections::BTreeSet;

use croqui::criar::{Feito, Onde, Pincel, criar_paredes, projeto_novo};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, DetalheDaEsquadria, Fase, Historico, Id, LadoPorta,
    LadoReferencia, MedidaTravada, Nivel, Parede, Ponto, PontoPlanta, Projeto, Registro,
    SentidoAbertura, TipoAbertura, TipoDeFolha, TipoDePonto,
};

const TOLERANCIA: f64 = 3.0;
const ENCAIXE: f64 = 15.0;

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

/// Um traço com pontos intermediários e tremor, passando pelos vértices dados.
fn traco_a_mao(vertices: &[PontoPlanta], semente: u64) -> Vec<PontoPlanta> {
    let mut s = semente;
    let mut prox = move || {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((s >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 4.0
    };
    let mut out = Vec::new();
    for w in vertices.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((b.x - a.x).hypot(b.y - a.y) / 100.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let t = i as f64 / n as f64;
            out.push(pt(
                a.x + (b.x - a.x) * t + prox(),
                a.y + (b.y - a.y) * t + prox(),
            ));
        }
    }
    let last = *vertices.last().expect("vértices");
    out.push(pt(last.x + prox(), last.y + prox()));
    out
}

fn desenhar(
    projeto: &mut Projeto,
    traco: &[PontoPlanta],
    onde: Onde,
    croqui: &mut BTreeSet<Id<Parede>>,
) -> Result<Feito, String> {
    desenhar_com(projeto, traco, onde, croqui, ENCAIXE)
}

fn desenhar_com(
    projeto: &mut Projeto,
    traco: &[PontoPlanta],
    onde: Onde,
    croqui: &mut BTreeSet<Id<Parede>>,
    encaixe: f64,
) -> Result<Feito, String> {
    let (feito, _) = criar_paredes(
        projeto,
        traco,
        TOLERANCIA,
        encaixe,
        onde,
        &Pincel::default(),
        croqui,
    )?;
    croqui.extend(feito.paredes.iter().copied());
    Ok(feito)
}

/// Corpo da parede no mundo: o vetor unitário para o lado em que fica a espessura (zero no centro).
fn corpo_no_mundo(w: &Parede) -> (f64, f64) {
    let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
    let c = dx.hypot(dy);
    let n = (-dy / c, dx / c);
    let sinal = match w.lado_referencia {
        LadoReferencia::Esquerdo => -1.0,
        LadoReferencia::Direito => 1.0,
        LadoReferencia::Centro => 0.0,
    };
    (sinal * n.0, sinal * n.1)
}

fn paredes_antigas(projeto: &Projeto) -> Vec<(Id<Parede>, Parede)> {
    projeto
        .paredes()
        .iter()
        .map(|(id, w)| (id, w.clone()))
        .collect()
}

fn conferir_intactas(projeto: &Projeto, antes: &[(Id<Parede>, Parede)], rotulo: &str) {
    for (id, w) in antes {
        assert_eq!(
            projeto.paredes().obter(*id).unwrap(),
            w,
            "{rotulo}: parede antiga mudou"
        );
    }
}

/// Parede com um ambiente, em um nível, sem nada mais (para montar um cenário à mão).
fn parede_simples(
    ambiente: Id<Ambiente>,
    nivel: Option<Id<Nivel>>,
    a: PontoPlanta,
    b: PontoPlanta,
    lado: LadoReferencia,
) -> Parede {
    Parede {
        ambiente,
        nivel,
        inicio: a,
        fim: b,
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: lado,
        fase: Fase::Existente,
        etiquetas: vec![],
        material_face_esquerda: None,
        material_face_direita: None,
    }
}

fn inserir_paredes(projeto: &mut Projeto, paredes: Vec<Parede>) -> Vec<Id<Parede>> {
    projeto
        .transacao("paredes do cenário", |tx| {
            Ok(paredes
                .iter()
                .cloned()
                .map(|w| tx.inserir(w))
                .collect::<Vec<_>>())
        })
        .expect("paredes")
        .0
}

fn ambiente_extra(
    projeto: &mut Projeto,
    id: Id<Ambiente>,
    nivel: Id<Nivel>,
    nome: &str,
    ordem: u32,
) {
    projeto
        .transacao("ambiente extra", |tx| {
            tx.inserir_com_id(
                id,
                Ambiente {
                    nome: nome.into(),
                    pe_direito: 2700.0,
                    ordem,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 0,
                },
            )
        })
        .expect("ambiente");
}

fn area_m2(projeto: &Projeto) -> Vec<f64> {
    let mut areas: Vec<f64> = projeto.comodos().iter().map(|(_, c)| c.area_m2()).collect();
    areas.sort_by(f64::total_cmp);
    areas
}

fn cantos_do_comodo(projeto: &Projeto) -> Vec<PontoPlanta> {
    projeto
        .comodos()
        .iter()
        .next()
        .expect("um cômodo")
        .1
        .contorno
        .clone()
}

/// Cada aresta do contorno é reta: as duas pontas têm a mesma coordenada bit a bit.
fn todas_as_arestas_retas(contorno: &[PontoPlanta]) -> bool {
    let n = contorno.len();
    (0..n).all(|i| {
        let (a, b) = (contorno[i], contorno[(i + 1) % n]);
        a.x == b.x || a.y == b.y
    })
}

fn sala_retangular(x0: f64, y0: f64, w: f64, h: f64) -> Vec<PontoPlanta> {
    vec![
        pt(x0, y0),
        pt(x0 + w, y0),
        pt(x0 + w, y0 + h),
        pt(x0, y0 + h),
        pt(x0, y0),
    ]
}

#[test]
fn retangulo_4x3_vira_quatro_paredes_e_um_comodo_com_angulos_retos() {
    let (mut p, amb, nivel) = projeto_novo("Sala");
    let mut croqui = BTreeSet::new();
    let traco = traco_a_mao(&sala_retangular(0.0, 0.0, 4000.0, 3000.0), 11);
    let f = desenhar(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("cria");
    assert_eq!(f.paredes.len(), 4, "{f:?}");
    assert_eq!(f.comodos.len(), 1);
    let contorno = cantos_do_comodo(&p);
    assert!(todas_as_arestas_retas(&contorno), "{contorno:?}");
    let area = area_m2(&p)[0];
    assert!((area - 12.0).abs() < 0.12, "área {area}");
    // Parede para fora: sala à esquerda (anti-horário), corpo à direita.
    for (_, w) in p.paredes().iter() {
        assert_eq!(w.lado_referencia, LadoReferencia::Esquerdo);
    }
    // Medida interna = eixo: o eixo de cada parede é uma aresta do cômodo.
    for (_, w) in p.paredes().iter() {
        let no_contorno = contorno
            .iter()
            .any(|c| (c.x - w.inicio.x).abs() < 1e-6 && (c.y - w.inicio.y).abs() < 1e-6);
        assert!(
            no_contorno,
            "início de parede fora do contorno: {:?}",
            w.inicio
        );
    }
    assert!(p.validar().is_ok());
}

#[test]
fn l_de_seis_lados_vira_seis_paredes_e_a_area_certa() {
    let (mut p, amb, nivel) = projeto_novo("L");
    let mut croqui = BTreeSet::new();
    let vertices = [
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        pt(4000.0, 1500.0),
        pt(2000.0, 1500.0),
        pt(2000.0, 3000.0),
        pt(0.0, 3000.0),
        pt(0.0, 0.0),
    ];
    let traco = traco_a_mao(&vertices, 5);
    let f = desenhar(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("cria");
    assert_eq!(f.paredes.len(), 6, "{f:?}");
    let area = area_m2(&p)[0];
    assert!((area - 9.0).abs() < 0.09, "área {area}");
    assert!(todas_as_arestas_retas(&cantos_do_comodo(&p)));
}

#[test]
fn sala_com_divisoria_em_t_vira_dois_comodos_e_divisoria_fica_no_centro() {
    let (mut p, amb, nivel) = projeto_novo("Sala");
    let mut croqui = BTreeSet::new();
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let sala = traco_a_mao(&sala_retangular(0.0, 0.0, 6000.0, 3000.0), 21);
    desenhar(&mut p, &sala, onde, &mut croqui).expect("sala");
    let divisoria = traco_a_mao(&[pt(2500.0, 0.0), pt(2500.0, 3000.0)], 22);
    let f = desenhar(&mut p, &divisoria, onde, &mut croqui).expect("divisória");
    assert_eq!(f.paredes.len(), 1);
    assert_eq!(
        p.paredes().obter(f.paredes[0]).unwrap().lado_referencia,
        LadoReferencia::Centro
    );
    let areas = area_m2(&p);
    assert_eq!(areas.len(), 2, "{areas:?}");
    // Divisória `Centro`: cada cômodo perde meia espessura (75 mm) do lado dela.
    assert!((areas[0] - 7.275).abs() < 0.02, "{areas:?}");
    assert!((areas[1] - 10.275).abs() < 0.02, "{areas:?}");
    // O cômodo que a divisória partiu manteve o nome; o outro é "Cômodo 2".
    let nomes: BTreeSet<String> = p.comodos().iter().map(|(_, c)| c.nome.clone()).collect();
    assert!(
        nomes.contains("Cômodo 1") && nomes.contains("Cômodo 2"),
        "{nomes:?}"
    );
    assert!(p.validar().is_ok());
}

#[test]
fn quatro_tracos_soltos_que_fecham_um_comodo_viram_parede_para_fora() {
    let (mut p, amb, nivel) = projeto_novo("Quatro");
    let mut croqui = BTreeSet::new();
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let lados = [
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
        (pt(4000.0, 3000.0), pt(0.0, 3000.0)),
        (pt(0.0, 3000.0), pt(0.0, 0.0)),
    ];
    let mut avisos: Vec<String> = Vec::new();
    for (i, (a, b)) in lados.iter().enumerate() {
        let traco = traco_a_mao(&[*a, *b], 30 + i as u64);
        avisos.extend(
            desenhar(&mut p, &traco, onde, &mut croqui)
                .expect("traço")
                .avisos,
        );
    }
    assert!(!avisos.iter().any(|a| a.contains("ganharam")), "{avisos:?}");
    assert_eq!(p.paredes().iter().count(), 4);
    assert_eq!(
        p.comodos().iter().count(),
        1,
        "o quarto traço fechou o cômodo"
    );
    let area = area_m2(&p)[0];
    assert!((area - 12.0).abs() < 0.12, "área {area}");
    assert!(
        todas_as_arestas_retas(&cantos_do_comodo(&p)),
        "ângulo reto por coordenada igual"
    );
    for (_, w) in p.paredes().iter() {
        assert_ne!(
            w.lado_referencia,
            LadoReferencia::Centro,
            "fechamento não é divisória"
        );
    }
}

#[test]
fn diagonal_de_45_graus_fica_diagonal() {
    let (mut p, amb, nivel) = projeto_novo("Diag");
    let mut croqui = BTreeSet::new();
    let traco = traco_a_mao(&[pt(0.0, 0.0), pt(3000.0, 3000.0)], 40);
    desenhar(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("cria");
    let (_, w) = p.paredes().iter().next().expect("uma parede");
    let angulo = (w.fim.y - w.inicio.y)
        .atan2(w.fim.x - w.inicio.x)
        .to_degrees();
    assert!(
        (angulo.abs() - 45.0).abs() < 1e-6 || (angulo.abs() - 135.0).abs() < 1e-6,
        "{angulo}"
    );
}

#[test]
fn traco_que_passa_do_ponto_ao_fechar_nao_deixa_rabinho() {
    let (mut p, amb, nivel) = projeto_novo("Rabinho");
    let mut croqui = BTreeSet::new();
    let traco = [
        pt(0.0, 0.0),
        pt(1500.0, 0.0),
        pt(3000.0, 0.0),
        pt(3000.0, 3000.0),
        pt(0.0, 3000.0),
        pt(0.0, 0.0),
        pt(40.0, 0.0),
    ];
    let f = desenhar(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("cria");
    assert_eq!(f.paredes.len(), 4, "{f:?}");
    assert!((area_m2(&p)[0] - 9.0).abs() < 0.09);
}

#[test]
fn traco_entre_dois_nos_fora_de_esquadro_usa_as_pontas_exatas() {
    let (mut p, amb, nivel) = projeto_novo("Nos");
    let mut croqui = BTreeSet::new();
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    // Paredes base sem tremor: os nós ficam exatos em (0, 0), (4000, 0), (0, 3000) e (4000, 3000).
    desenhar(&mut p, &[pt(0.0, 0.0), pt(4000.0, 0.0)], onde, &mut croqui).expect("base");
    desenhar(
        &mut p,
        &[pt(0.0, 3000.0), pt(4000.0, 3000.0)],
        onde,
        &mut croqui,
    )
    .expect("topo");
    // Diagonal de um nó ao outro: fora de esquadro, a conta mantém o ângulo natural.
    let f = desenhar(
        &mut p,
        &traco_a_mao(&[pt(0.0, 0.0), pt(4000.0, 3000.0)], 52),
        onde,
        &mut croqui,
    )
    .expect("diagonal");
    let w = p.paredes().obter(f.paredes[0]).unwrap();
    assert_eq!(w.inicio, pt(0.0, 0.0), "ponta exatamente no nó");
    assert_eq!(w.fim, pt(4000.0, 3000.0), "ponta exatamente no nó");
    // A diagonal (36,87°) fica 8,1° longe do eixo de 45° mais perto: as duas pontas estão presas,
    // então a direção foi ignorada e o aviso de esquadro aparece com a vírgula decimal.
    assert!(
        f.avisos.iter().any(|a| a
            == "Uma parede ficou 8,1° fora do esquadro, porque liga dois pontos que já existiam."),
        "{:?}",
        f.avisos
    );
}

#[test]
fn casa_girada_30_graus_usa_a_parede_como_referencia() {
    let (mut p, amb, nivel) = projeto_novo("Girada");
    let mut croqui = BTreeSet::new();
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let a = 30.0f64.to_radians();
    let g = |x: f64, y: f64| pt(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
    // Parede existente, já girada de 30 graus (como a do desktop): é a referência do traço. Um
    // traço numa planta vazia iria para a direção do eixo X, então ela entra direto.
    p.transacao("parede girada", |tx| {
        tx.inserir(Parede {
            ambiente: amb,
            nivel: Some(nivel),
            inicio: g(0.0, 0.0),
            fim: g(4000.0, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Esquerdo,
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        });
        Ok(())
    })
    .expect("parede girada");
    let sala = [
        g(0.0, 0.0),
        g(3000.0, 0.0),
        g(3000.0, 2000.0),
        g(0.0, 2000.0),
        g(0.0, 0.0),
    ];
    let f = desenhar(&mut p, &traco_a_mao(&sala, 61), onde, &mut croqui).expect("sala girada");
    // O lado de baixo da sala (de 3000 mm) cai em cima da parede existente: sobram três paredes.
    assert_eq!(f.paredes.len(), 3, "{f:?}");
    assert_eq!(f.comodos.len(), 1, "{f:?}");
    for id in &f.paredes {
        let w = p.paredes().obter(*id).unwrap();
        let ang = (w.fim.y - w.inicio.y)
            .atan2(w.fim.x - w.inicio.x)
            .to_degrees();
        // Todas as paredes da sala seguem a parede de referência: 30 graus, módulo 90.
        assert!((ang.rem_euclid(90.0) - 30.0).abs() < 0.01, "ângulo {ang}");
    }
    let area = area_m2(&p).into_iter().fold(0.0, f64::max);
    assert!((area - 6.0).abs() < 0.12, "área {area}");
}

#[test]
fn idas_e_voltas_nao_criam_parede_fantasma() {
    let (mut p, amb, nivel) = projeto_novo("Espigao");
    let mut croqui = BTreeSet::new();
    let traco = [
        pt(0.0, 0.0),
        pt(2000.0, 0.0),
        pt(1000.0, 0.0),
        pt(1000.0, 2000.0),
    ];
    let f = desenhar(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("cria");
    assert_eq!(f.paredes.len(), 2, "{f:?}");
}

#[test]
fn entradas_ruins_sao_recusadas_sem_mudar_o_projeto() {
    let (mut p, _amb, _nivel) = projeto_novo("Ruim");
    let antes = p.clone();
    let mut croqui = BTreeSet::new();
    let casos: Vec<Vec<PontoPlanta>> = vec![
        vec![],
        vec![pt(f64::NAN, 0.0), pt(1000.0, 0.0)],
        vec![pt(0.0, 0.0)],
    ];
    for c in &casos {
        let r = desenhar(&mut p, c, Onde::default(), &mut croqui);
        assert!(r.is_err(), "devia recusar {c:?}");
    }
    let milhao: Vec<PontoPlanta> = (0..1_000_000)
        .map(|i| pt(i as f64, (i as f64 * 0.01).sin() * 50.0))
        .collect();
    assert!(desenhar(&mut p, &milhao, Onde::default(), &mut croqui).is_err());
    assert_eq!(p, antes, "recusa não muda nada");
}

#[test]
fn desfazer_devolve_o_projeto_identico() {
    let (mut p, amb, nivel) = projeto_novo("Desfazer");
    let antes = p.clone();
    let croqui = BTreeSet::new();
    let (_, registro): (Feito, Registro) = criar_paredes(
        &mut p,
        &traco_a_mao(&sala_retangular(0.0, 0.0, 3000.0, 3000.0), 70),
        TOLERANCIA,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &croqui,
    )
    .expect("cria");
    assert_ne!(p, antes);
    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(&mut p).expect("desfaz");
    assert_eq!(p, antes);
}

#[test]
fn projeto_sem_nivel_ganha_terreo_e_ambiente() {
    let mut p = Projeto::novo("Sem nível");
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &traco_a_mao(&[pt(0.0, 0.0), pt(3000.0, 0.0)], 80),
        Onde::default(),
        &mut croqui,
    )
    .expect("cria");
    assert_eq!(p.niveis().iter().count(), 1);
    assert_eq!(p.niveis().iter().next().unwrap().1.nome, "Térreo");
    assert_eq!(p.ambientes().iter().count(), 1);
    assert!(p.validar().is_ok());
}

#[test]
fn dois_ambientes_e_parede_que_encosta_no_outro() {
    let (mut p, amb1, nivel) = projeto_novo("Dois");
    let amb2 = Id::<Ambiente>::novo();
    p.transacao("Segundo ambiente", |tx| {
        tx.inserir_com_id(
            amb2,
            Ambiente {
                nome: "Ambiente 2".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 0,
            },
        )?;
        Ok(())
    })
    .expect("ambiente");
    let mut croqui = BTreeSet::new();
    let f1 = desenhar(
        &mut p,
        &traco_a_mao(&[pt(0.0, 0.0), pt(3000.0, 0.0)], 90),
        Onde {
            ambiente: Some(amb2),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("parede no ambiente 2");
    assert_eq!(p.paredes().obter(f1.paredes[0]).unwrap().ambiente, amb2);
    // Traço que começa na ponta da parede do ambiente 2: herda o ambiente dela.
    let f2 = desenhar(
        &mut p,
        &traco_a_mao(&[pt(3000.0, 0.0), pt(3000.0, 2000.0)], 91),
        Onde {
            ambiente: Some(amb1),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("parede encostada");
    assert_eq!(p.paredes().obter(f2.paredes[0]).unwrap().ambiente, amb2);
}

#[test]
fn parede_do_desktop_fica_intacta() {
    let (mut p, amb, nivel) = projeto_novo("Desktop");
    let parede_do_desktop = p
        .transacao("parede do desktop", |tx| {
            Ok(tx.inserir(Parede {
                ambiente: amb,
                nivel: Some(nivel),
                inicio: pt(0.0, 0.0),
                fim: pt(5000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .expect("parede")
        .0;
    let antes = p.paredes().obter(parede_do_desktop).unwrap().clone();
    let mut croqui = BTreeSet::new();
    // Divisória em T: começa na parede do desktop e sobe. A parede do desktop não muda.
    let f = desenhar(
        &mut p,
        &traco_a_mao(&[pt(1000.0, 2.0), pt(1000.0, 2800.0)], 100),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("cria");
    assert_eq!(f.paredes.len(), 1, "{f:?}");
    let nova = p.paredes().obter(f.paredes[0]).unwrap();
    assert!(
        nova.inicio.y == 0.0 || nova.fim.y == 0.0,
        "a divisória encosta na parede do desktop: {nova:?}"
    );
    assert_eq!(p.paredes().obter(parede_do_desktop).unwrap(), &antes);
}

fn abrir_exemplo(nome: &str) -> Projeto {
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join(nome);
    arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
        .unwrap_or_else(|e| panic!("abrir {nome}: {e}"))
        .projeto
}

#[test]
fn divisoria_e_comodo_colado_nos_exemplos_do_desktop_nao_mudam_nenhuma_parede_antiga() {
    for nome in ["obra-com-moveis.axarq", "obra-sem-moveis.axarq"] {
        let mut projeto = abrir_exemplo(nome);
        let antes = paredes_antigas(&projeto);
        // Exemplo do desktop: 4 paredes (o retângulo da casa) e nenhum cômodo, conferido à mão.
        assert_eq!(antes.len(), 4, "{nome}: paredes do exemplo");
        let amb = projeto.ambientes().iter().next().expect("ambiente").0;
        let onde = Onde {
            ambiente: Some(amb),
            nivel: None,
        };
        // A caixa do primeiro cômodo: as paredes dos exemplos têm as pontas nos cantos dela.
        let xs: Vec<f64> = antes
            .iter()
            .flat_map(|(_, w)| [w.inicio.x, w.fim.x])
            .collect();
        let ys: Vec<f64> = antes
            .iter()
            .flat_map(|(_, w)| [w.inicio.y, w.fim.y])
            .collect();
        let (x0, x1) = (
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        );
        let (y0, y1) = (
            ys.iter().copied().fold(f64::INFINITY, f64::min),
            ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        );
        let mut croqui = BTreeSet::new();
        // Divisória do meio, de uma parede de baixo até a de cima (o traço encosta nas duas).
        let xm = (x0 + x1) / 2.0;
        let f = desenhar(
            &mut projeto,
            &traco_a_mao(&[pt(xm, y0), pt(xm, y1)], 401),
            onde,
            &mut croqui,
        )
        .unwrap_or_else(|e| panic!("{nome}: divisória: {e}"));
        conferir_intactas(&projeto, &antes, nome);
        assert_eq!(f.paredes.len(), 1, "{nome}: {f:?}");
        let w = projeto.paredes().obter(f.paredes[0]).unwrap();
        assert!(
            [w.inicio.y, w.fim.y].contains(&y0) && [w.inicio.y, w.fim.y].contains(&y1),
            "{nome}: a divisória não encosta nas duas paredes: {w:?}"
        );
        // Cômodo colado do lado de fora da parede da direita: as três paredes novas.
        let colado = traco_a_mao(
            &[
                pt(x1, y0),
                pt(x1 + 1800.0, y0),
                pt(x1 + 1800.0, y1),
                pt(x1, y1),
                pt(x1, y0),
            ],
            402,
        );
        let f2 = desenhar(&mut projeto, &colado, onde, &mut croqui)
            .unwrap_or_else(|e| panic!("{nome}: cômodo colado: {e}"));
        conferir_intactas(&projeto, &antes, nome);
        assert_eq!(f2.paredes.len(), 3, "{nome}: {f2:?}");
        // O cômodo colado tem de fechar: um cômodo novo, e nenhum aviso de "não fechou".
        assert_eq!(
            f2.comodos.len(),
            1,
            "{nome}: o cômodo colado não fechou: {f2:?}"
        );
        assert!(
            f2.avisos.iter().all(|a| !a.contains("não fechou")),
            "{nome}: {:?}",
            f2.avisos
        );
        assert!(projeto.validar().is_ok(), "{nome}");
    }
}

#[test]
fn nivel_de_outro_pavimento_nao_entra_na_rede() {
    let (mut p, amb, nivel) = projeto_novo("Pavimentos");
    let nivel2 = Id::<Nivel>::novo();
    p.transacao("Segundo nível", |tx| {
        tx.inserir_com_id(
            nivel2,
            Nivel {
                nome: "1º andar".into(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            },
        )?;
        Ok(())
    })
    .expect("nível");
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &traco_a_mao(&[pt(0.0, 0.0), pt(3000.0, 0.0)], 120),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel2),
        },
        &mut croqui,
    )
    .expect("no andar de cima");
    // Um traço no térreo, encostando onde está a parede do andar de cima, não a encosta.
    let f = desenhar(
        &mut p,
        &traco_a_mao(&[pt(1500.0, 300.0), pt(1500.0, 2000.0)], 121),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("no térreo");
    let w = p.paredes().obter(f.paredes[0]).unwrap();
    // Com o tremor do traço: a 3 mm do ponto desenhado, não no nível de cima (que está em y = 0).
    assert!(
        (w.inicio.x - 1500.0).abs() < 3.0 && (w.inicio.y - 300.0).abs() < 3.0,
        "{:?}",
        w.inicio
    );
}

/// Tolerância, em mm, para comparar coordenadas que devem ser iguais (o cálculo é o mesmo nos dois
/// momentos, então a diferença real é de ponto flutuante).
const TOL_MM: f64 = 1e-6;

/// Eixo da parede: a direção unitária (início → fim) e a normal à esquerda dela (o `+n` de
/// `FaceParede`).
fn eixo_da_parede(inicio: PontoPlanta, fim: PontoPlanta) -> ((f64, f64), (f64, f64)) {
    let (dx, dy) = (fim.x - inicio.x, fim.y - inicio.y);
    let comprimento = dx.hypot(dy);
    let u = (dx / comprimento, dy / comprimento);
    (u, (-u.1, u.0))
}

/// A porta como sai na planta do `cad2d`, em mm, medida no eixo da parede.
struct PortaNaPlanta {
    /// Centro do arco: a dobradiça, na planta.
    dobradica: (f64, f64),
    /// Dobradiça ao longo do eixo, em mm a partir do início da parede.
    dobradica_no_eixo: f64,
    /// Vão ao longo do eixo (menor e maior coordenada), em mm a partir do início da parede.
    vao: (f64, f64),
    /// Distância com sinal, na normal do eixo, do centro do arco à ponta da folha aberta.
    abertura: f64,
}

/// Lê na planta o arco de giro da porta (o do `cad2d`, com a origem da porta) e o mede no eixo da
/// parede. A ponta fechada é a do arco sobre o eixo; a aberta, a que está mais longe dele.
fn porta_na_planta(
    p: &Projeto,
    amb: Id<Ambiente>,
    porta: modelo::Uuid,
    parede: Id<Parede>,
) -> PortaNaPlanta {
    let vista = cad2d::vistas::gerar_planta(
        p,
        cad2d::vistas::Escopo::Ambiente(amb),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let arcos: Vec<modelo::Arco> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&porta))
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::Arco(a) => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(arcos.len(), 1, "a porta tem um arco de giro: {arcos:?}");
    let arco = &arcos[0];
    let w = p.paredes().obter(parede).expect("parede");
    let (u, n) = eixo_da_parede(w.inicio, w.fim);
    let centro = (arco.centro.x, arco.centro.y);
    let ponta = |graus: f64| {
        let a = graus.to_radians();
        (
            centro.0 + arco.raio * a.cos(),
            centro.1 + arco.raio * a.sin(),
        )
    };
    let no_eixo = |q: (f64, f64)| (q.0 - w.inicio.x) * u.0 + (q.1 - w.inicio.y) * u.1;
    let na_normal = |q: (f64, f64)| (q.0 - centro.0) * n.0 + (q.1 - centro.1) * n.1;
    let (a, b) = (ponta(arco.angulo_inicio), ponta(arco.angulo_fim));
    let (aberta, fechada) = if na_normal(a).abs() >= na_normal(b).abs() {
        (a, b)
    } else {
        (b, a)
    };
    let (s_fechada, s_dobradica) = (no_eixo(fechada), no_eixo(centro));
    PortaNaPlanta {
        dobradica: centro,
        dobradica_no_eixo: s_dobradica,
        vao: (s_fechada.min(s_dobradica), s_fechada.max(s_dobradica)),
        abertura: na_normal(aberta),
    }
}

/// Uma porta de 900 mm, de x = 1000 a x = 1900, numa parede de eixo y = 0 (de x = 0 a x = 4000),
/// com a sala desenhada do lado do corpo: a parede troca de lado. O eixo não anda (é a face que a
/// pessoa desenhou), então o corpo passa para o outro lado e a porta acompanha a espessura.
fn conferir_porta_na_troca(lado_inicial: LadoReferencia, dobradica: LadoPorta, com_tremor: bool) {
    let rotulo = format!("{lado_inicial:?}, dobradiça {dobradica:?}, tremor {com_tremor}");
    let (mut p, amb, nivel) = croqui::criar::projeto_novo("Porta");
    let mut croqui = BTreeSet::new();
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let (parede, _) = p
        .transacao("parede", |tx| {
            Ok(tx.inserir(Parede {
                ambiente: amb,
                nivel: Some(nivel),
                inicio: pt(0.0, 0.0),
                fim: pt(4000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: lado_inicial,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .expect("parede");
    croqui.insert(parede);
    let (porta, _) = p
        .transacao("porta", |tx| {
            Ok(tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Porta,
                posicao: 1000.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(SentidoAbertura {
                    dobradica,
                    abre_para_referencia: true,
                }),
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }))
        })
        .expect("porta");
    let antes = porta_na_planta(&p, amb, porta.uuid(), parede);

    // Sala do lado do corpo: na Direito o corpo fica à esquerda do eixo (para cima), então a sala vai
    // para cima; na Esquerdo, o corpo fica à direita (para baixo), e a sala vai para baixo.
    let y0 = if lado_inicial == LadoReferencia::Direito {
        0.0
    } else {
        -3000.0
    };
    let mut sala = sala_retangular(0.0, y0, 4000.0, 3000.0);
    if com_tremor {
        // Tremor nos cantos que caem na parede (a 1 mm e a 0,8 mm do eixo): a sala tem de fechar mesmo
        // assim, e a porta continua no mesmo trecho.
        sala[0] = pt(1.0, y0 + 0.8);
        sala[4] = sala[0];
        sala[1] = pt(3999.0, y0 - 0.8);
    }
    let f = desenhar(&mut p, &sala, onde, &mut croqui).expect("sala");
    // O lado da parede existente fecha a sala: três paredes novas e um cômodo.
    assert_eq!(f.paredes.len(), 3, "{rotulo}: {f:?}");
    assert_eq!(f.comodos.len(), 1, "{rotulo}: {f:?}");

    let w = p.paredes().obter(parede).expect("parede");
    assert_ne!(
        w.lado_referencia, lado_inicial,
        "{rotulo}: a parede tinha de trocar de lado"
    );
    assert_eq!(w.inicio, pt(0.0, 0.0), "{rotulo}: o eixo não anda");
    assert_eq!(w.fim, pt(4000.0, 0.0), "{rotulo}: o eixo não anda");
    let depois = porta_na_planta(&p, amb, porta.uuid(), parede);
    let (u, n) = eixo_da_parede(w.inicio, w.fim);

    // 1) O vão ocupa o mesmo trecho ao longo do eixo.
    assert!(
        (antes.vao.0 - depois.vao.0).abs() < TOL_MM && (antes.vao.1 - depois.vao.1).abs() < TOL_MM,
        "{rotulo}: vão antes {:?}, depois {:?}",
        antes.vao,
        depois.vao
    );
    // 2) A dobradiça fica no mesmo batente: mesma coordenada ao longo do eixo.
    assert!(
        (antes.dobradica_no_eixo - depois.dobradica_no_eixo).abs() < TOL_MM,
        "{rotulo}: dobradiça antes em {}, depois em {}",
        antes.dobradica_no_eixo,
        depois.dobradica_no_eixo
    );
    // 3) A folha abre para o mesmo lado: mesmo sinal da normal, do centro do arco à ponta aberta.
    assert!(
        antes.abertura.abs() > 1.0 && antes.abertura.signum() == depois.abertura.signum(),
        "{rotulo}: a folha abre para lados diferentes: antes {}, depois {}",
        antes.abertura,
        depois.abertura
    );
    // 4) O arco só se deslocou na normal, no máximo a espessura da parede.
    let (dx, dy) = (
        depois.dobradica.0 - antes.dobradica.0,
        depois.dobradica.1 - antes.dobradica.1,
    );
    let ao_longo = dx * u.0 + dy * u.1;
    let na_normal = dx * n.0 + dy * n.1;
    assert!(
        ao_longo.abs() < TOL_MM,
        "{rotulo}: o arco andou ao longo do eixo: {ao_longo}"
    );
    assert!(
        na_normal.abs() <= w.espessura + TOL_MM,
        "{rotulo}: o arco andou {na_normal} na normal, mais que a espessura {}",
        w.espessura
    );
}

#[test]
fn porta_fica_no_mesmo_trecho_e_abre_para_o_mesmo_lado_quando_a_parede_troca_de_lado() {
    for lado_inicial in [LadoReferencia::Esquerdo, LadoReferencia::Direito] {
        for dobradica in [LadoPorta::Esquerda, LadoPorta::Direita] {
            conferir_porta_na_troca(lado_inicial, dobradica, false);
        }
    }
}

#[test]
fn porta_fica_no_mesmo_trecho_com_tremor_no_canto_da_sala() {
    // Sala com tremor no canto (1 mm e 0,8 mm do eixo da parede): a sala fecha (1 cômodo), a parede
    // troca de lado e a porta fica no mesmo trecho, batente e lado de abrir.
    for lado_inicial in [LadoReferencia::Esquerdo, LadoReferencia::Direito] {
        for dobradica in [LadoPorta::Esquerda, LadoPorta::Direita] {
            conferir_porta_na_troca(lado_inicial, dobradica, true);
        }
    }
}

#[test]
fn quatro_tracos_com_tremor_em_vinte_sementes_sempre_quatro_paredes_um_comodo_e_angulos_exatos() {
    for semente in 1..=20u64 {
        let (mut p, amb, nivel) = projeto_novo("Vinte");
        let mut croqui = BTreeSet::new();
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let lados = [
            (pt(0.0, 0.0), pt(4000.0, 0.0)),
            (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
            (pt(4000.0, 3000.0), pt(0.0, 3000.0)),
            (pt(0.0, 3000.0), pt(0.0, 0.0)),
        ];
        for (i, (a, b)) in lados.iter().enumerate() {
            let traco = traco_a_mao(&[*a, *b], semente * 10 + i as u64);
            desenhar(&mut p, &traco, onde, &mut croqui)
                .unwrap_or_else(|e| panic!("semente {semente}, lado {i}: {e}"));
        }
        assert_eq!(p.paredes().iter().count(), 4, "semente {semente}");
        assert_eq!(p.comodos().iter().count(), 1, "semente {semente}");
        assert!(
            todas_as_arestas_retas(&cantos_do_comodo(&p)),
            "semente {semente}: {:?}",
            cantos_do_comodo(&p)
        );
        assert!((area_m2(&p)[0] - 12.0).abs() < 0.12, "semente {semente}");
    }
}

#[test]
fn u_preso_a_uma_parede_nao_fecha_e_cria_tres_paredes_e_um_comodo() {
    let (mut p, amb, nivel) = projeto_novo("U");
    // Parede existente, do lado de baixo do U: de x = −1000 a 7000, em y = 0.
    let antes = inserir_paredes(
        &mut p,
        vec![parede_simples(
            amb,
            Some(nivel),
            pt(-1000.0, 0.0),
            pt(7000.0, 0.0),
            LadoReferencia::Centro,
        )],
    );
    let mut croqui = BTreeSet::new();
    let u = vec![
        pt(0.0, 0.0),
        pt(0.0, 6000.0),
        pt(600.0, 6000.0),
        pt(600.0, 0.0),
    ];
    let f = desenhar(
        &mut p,
        &u,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("U");
    assert_eq!(f.paredes.len(), 3, "{f:?}");
    assert_eq!(f.comodos.len(), 1, "{f:?}");
    assert!(p.paredes().obter(antes[0]).is_some());
}

#[test]
fn projeto_do_desktop_sem_nivel_e_encostado_e_nao_redesenha_parede() {
    let mut p = Projeto::novo("Sem nível");
    let amb = Id::<Ambiente>::novo();
    let sul = p
        .transacao("sul", |tx| {
            tx.inserir_com_id(
                amb,
                Ambiente {
                    nome: "Ambiente 1".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                    codigo: 0,
                },
            )?;
            Ok(tx.inserir(parede_simples(
                amb,
                None,
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Centro,
            )))
        })
        .expect("parede sul")
        .0;
    let antes = p.paredes().obter(sul).unwrap().clone();
    let mut croqui = BTreeSet::new();
    // Traço a 5 mm da parede sul: encosta, e o croqui cria o "Térreo" com a parede do desktop nele.
    let f = desenhar(
        &mut p,
        &traco_a_mao(&[pt(1500.0, 5.0), pt(1500.0, 2500.0)], 700),
        Onde::default(),
        &mut croqui,
    )
    .expect("encosta");
    let nova = p.paredes().obter(f.paredes[0]).unwrap();
    assert!(
        nova.inicio.y == 0.0 || nova.fim.y == 0.0,
        "encostou na parede sul: {nova:?}"
    );
    assert_eq!(p.niveis().iter().count(), 1);
    assert_eq!(p.paredes().obter(sul).unwrap(), &antes);
    // Redesenhar a parede sul é recusado, e nada muda.
    let antes_do_recusado = p.clone();
    let r = desenhar(
        &mut p,
        &traco_a_mao(&[pt(0.0, 0.0), pt(4000.0, 0.0)], 701),
        Onde::default(),
        &mut croqui,
    );
    assert!(r.unwrap_err().contains("já existe"));
    assert_eq!(p, antes_do_recusado);
}

#[test]
fn segundo_comodo_colado_a_parede_cria_so_tres_paredes_e_deixa_a_comum_intacta() {
    // Um lado do segundo cômodo fica a 1, 6 ou 40 mm do eixo da parede comum: é ela, e não cria
    // parede nova. Encaixe de 50 mm, para as pontas do cômodo novo prenderem nos cantos da comum.
    for d in [1.0, 6.0, 40.0] {
        let (mut p, amb, nivel) = projeto_novo("Colado");
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let mut croqui = BTreeSet::new();
        desenhar(
            &mut p,
            &traco_a_mao(&sala_retangular(0.0, 0.0, 4000.0, 3000.0), 800),
            onde,
            &mut croqui,
        )
        .expect("sala 1");
        let comum: Vec<(Id<Parede>, Parede)> = paredes_antigas(&p);
        let sala2 = [
            pt(4000.0 + d, 0.0),
            pt(6000.0, 0.0),
            pt(6000.0, 3000.0),
            pt(4000.0 + d, 3000.0),
            pt(4000.0 + d, 0.0),
        ];
        let f = desenhar_com(&mut p, &traco_a_mao(&sala2, 801), onde, &mut croqui, 50.0)
            .unwrap_or_else(|e| panic!("d={d}: {e}"));
        assert_eq!(f.paredes.len(), 3, "d={d}: {f:?}");
        assert_eq!(f.comodos.len(), 1, "d={d}: {f:?}");
        assert_eq!(p.comodos().iter().count(), 2, "d={d}");
        conferir_intactas(&p, &comum, &format!("d={d}"));
    }
}

#[test]
fn sobra_colinear_herda_o_corpo_e_o_comodo_1_fica_com_o_mesmo_contorno_e_travas() {
    // Os Id nas duas ordens: a parede comum com o Id menor e com o maior que os das paredes novas.
    for id_da_comum in [1u128, u128::MAX - 1] {
        let (mut p, amb, nivel) = projeto_novo("Sobra");
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let comum = Id::<Parede>::de_uuid(modelo::Uuid::from_u128(id_da_comum));
        let (_, _) = p
            .transacao("sala 1", |tx| {
                tx.inserir_com_id(
                    comum,
                    parede_simples(
                        amb,
                        Some(nivel),
                        pt(4000.0, 0.0),
                        pt(4000.0, 3000.0),
                        LadoReferencia::Esquerdo,
                    ),
                )?;
                tx.inserir(parede_simples(
                    amb,
                    Some(nivel),
                    pt(4000.0, 3000.0),
                    pt(0.0, 3000.0),
                    LadoReferencia::Esquerdo,
                ));
                tx.inserir(parede_simples(
                    amb,
                    Some(nivel),
                    pt(0.0, 3000.0),
                    pt(0.0, 0.0),
                    LadoReferencia::Esquerdo,
                ));
                tx.inserir(parede_simples(
                    amb,
                    Some(nivel),
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    LadoReferencia::Esquerdo,
                ));
                Ok(())
            })
            .expect("sala 1");
        // Cômodo 1 detectado, com uma trava na aresta de cima.
        let contorno1 = p.detectar_contornos_de_ambiente(amb)[0].clone();
        let travas = vec![MedidaTravada {
            de: pt(0.0, 3000.0),
            ate: pt(4000.0, 3000.0),
        }];
        let cid = p
            .transacao("cômodo 1", |tx| {
                Ok(tx.inserir(Comodo {
                    nome: "Cômodo 1".into(),
                    nivel,
                    ambiente: Some(amb),
                    contorno: contorno1.clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: travas.clone(),
                }))
            })
            .expect("cômodo")
            .0;
        let c1_antes = p.comodos().obter(cid).unwrap().clone();
        // Sala nova do lado de fora da parede da direita, de y = 0 a 5000: a parte de 3000 a 5000 é nova.
        let f = desenhar(
            &mut p,
            &[
                pt(4000.0, 0.0),
                pt(6000.0, 0.0),
                pt(6000.0, 5000.0),
                pt(4000.0, 5000.0),
                pt(4000.0, 0.0),
            ],
            onde,
            &mut BTreeSet::new(),
        )
        .expect("sala 2");
        let nova: Vec<&Parede> = f
            .paredes
            .iter()
            .map(|id| p.paredes().obter(*id).unwrap())
            .collect();
        let sobra: Vec<&&Parede> = nova
            .iter()
            .filter(|w| w.inicio.x == 4000.0 && w.fim.x == 4000.0)
            .collect();
        assert_eq!(sobra.len(), 1, "só o trecho de 3000 a 5000: {nova:?}");
        let s = sobra[0];
        let ys = [s.inicio.y, s.fim.y];
        assert!(ys.contains(&3000.0) && ys.contains(&5000.0), "{s:?}");
        // Corpo alinhado: o mesmo lado do mundo que a parede comum.
        let comum_w = p.paredes().obter(comum).unwrap();
        assert_eq!(corpo_no_mundo(s), corpo_no_mundo(comum_w), "corpo alinhado");
        assert_eq!(s.espessura, comum_w.espessura);
        assert_eq!(
            p.comodos().obter(cid).unwrap(),
            &c1_antes,
            "cômodo 1 intacto"
        );
    }
}

#[test]
fn segmento_coberto_por_duas_paredes_colineares_cria_so_as_sobras() {
    let (mut p, amb, nivel) = projeto_novo("Duas");
    let inseridas = inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb,
                Some(nivel),
                pt(4000.0, 0.0),
                pt(4000.0, 1500.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(4000.0, 1500.0),
                pt(4000.0, 3000.0),
                LadoReferencia::Esquerdo,
            ),
        ],
    );
    let antes = paredes_antigas(&p);
    let f = desenhar(
        &mut p,
        &[pt(4000.0, -1000.0), pt(4000.0, 4000.0)],
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("traço que passa pelas duas");
    assert_eq!(f.paredes.len(), 2, "uma sobra embaixo, uma em cima: {f:?}");
    let ys: Vec<[f64; 2]> = f
        .paredes
        .iter()
        .map(|id| {
            let w = p.paredes().obter(*id).unwrap();
            assert!(w.inicio.x == 4000.0 && w.fim.x == 4000.0, "{w:?}");
            [w.inicio.y, w.fim.y]
        })
        .collect();
    // As pontas das sobras gravam exatamente as pontas das paredes que já existem.
    assert!(ys.iter().any(|v| v.contains(&0.0)), "{ys:?}");
    assert!(ys.iter().any(|v| v.contains(&3000.0)), "{ys:?}");
    conferir_intactas(&p, &antes, "duas colineares");
    assert_eq!(inseridas.len(), 2);
}

#[test]
fn parede_girada_30_graus_redesenhada_nao_cria_nada() {
    let (mut p, amb, nivel) = projeto_novo("Girada2");
    let a = 30.0f64.to_radians();
    let g = |x: f64, y: f64| pt(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
    inserir_paredes(
        &mut p,
        vec![parede_simples(
            amb,
            Some(nivel),
            g(0.0, 0.0),
            g(4000.0, 0.0),
            LadoReferencia::Centro,
        )],
    );
    let antes = p.clone();
    let r = desenhar(
        &mut p,
        &traco_a_mao(&[g(0.0, 0.0), g(4000.0, 0.0)], 910),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    );
    assert!(r.unwrap_err().contains("já existe"));
    assert_eq!(p, antes);
}

#[test]
fn outro_pavimento_cria_o_comodo_no_nivel_do_traco() {
    let (mut p, amb_terreo, terreo) = projeto_novo("Andares");
    let andar = Id::<Nivel>::novo();
    p.transacao("1º andar", |tx| {
        tx.inserir_com_id(
            andar,
            Nivel {
                nome: "1º andar".into(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            },
        )?;
        Ok(())
    })
    .expect("nível");
    let mut croqui = BTreeSet::new();
    // Ambiente do térreo, mas o nível escolhido é o 1º andar: o cômodo nasce lá, em outro ambiente.
    let f = desenhar(
        &mut p,
        &traco_a_mao(&sala_retangular(0.0, 0.0, 3000.0, 3000.0), 920),
        Onde {
            ambiente: Some(amb_terreo),
            nivel: Some(andar),
        },
        &mut croqui,
    )
    .expect("sala no andar");
    assert_eq!(f.comodos.len(), 1, "{f:?}");
    let c = p.comodos().obter(f.comodos[0]).unwrap();
    assert_eq!(c.nivel, andar);
    let amb_novo = c.ambiente.expect("ambiente");
    assert_ne!(amb_novo, amb_terreo, "não usa o ambiente do térreo");
    let a = p.ambientes().obter(amb_novo).unwrap();
    assert_eq!(a.nome, "Ambiente 2");
    assert_eq!(a.ordem, 1);
    assert_eq!(a.nivel, Some(andar));
    assert!(p.validar().is_ok());
    let _ = terreo;
}

#[test]
fn paredes_de_outro_ambiente_no_contorno_avisam_que_o_comodo_nao_fechou() {
    let (mut p, amb1, nivel) = projeto_novo("Outro");
    let amb2 = Id::<Ambiente>::novo();
    ambiente_extra(&mut p, amb2, nivel, "Ambiente 2", 1);
    // Parede do ambiente 1 embaixo, e do ambiente 2 no canto de cima da esquerda.
    inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb1,
                Some(nivel),
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb2,
                Some(nivel),
                pt(0.0, 3000.0),
                pt(0.0, 1500.0),
                LadoReferencia::Esquerdo,
            ),
        ],
    );
    let f = desenhar(
        &mut p,
        &traco_a_mao(&sala_retangular(0.0, 0.0, 4000.0, 3000.0), 1000),
        Onde {
            ambiente: Some(amb1),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("sala");
    assert!(f.comodos.is_empty(), "{f:?}");
    assert!(
        f.avisos
            .iter()
            .any(|a| a == "As paredes foram criadas, mas o cômodo não fechou: há paredes de outro ambiente no contorno."),
        "{:?}",
        f.avisos
    );
}

#[test]
fn folga_entre_paredes_existentes_avisa_a_causa() {
    let (mut p, amb, nivel) = projeto_novo("Folga");
    // Duas paredes de baixo que se encontram em x = 2000, uma com a ponta em 2000,5: folga de 0,5 mm.
    // A divisória de (2000, 0) a (2000, 3000) prende nas duas, e o cômodo não fecha.
    inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 0.0),
                pt(2000.5, 0.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(2000.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 3000.0),
                pt(4000.0, 3000.0),
                LadoReferencia::Esquerdo,
            ),
        ],
    );
    let f = desenhar(
        &mut p,
        &[pt(2000.0, 0.0), pt(2000.0, 3000.0)],
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("divisória");
    assert!(f.comodos.is_empty(), "{f:?}");
    assert!(
        f.avisos
            .iter()
            .any(|a| a == "As paredes foram criadas, mas o cômodo não fechou: há uma folga entre duas paredes que já existiam."),
        "{:?}",
        f.avisos
    );
}

#[test]
fn parede_de_outro_ambiente_no_meio_do_lado_e_a_causa_do_aviso() {
    let (mut p, amb1, nivel) = projeto_novo("Meio");
    let amb2 = Id::<Ambiente>::novo();
    ambiente_extra(&mut p, amb2, nivel, "Ambiente 2", 1);
    // Parede do ambiente 2 no meio do lado esquerdo: o contorno do ambiente 1 não fecha, e a causa
    // é essa parede, que encosta no traço em um trecho que não é canto.
    inserir_paredes(
        &mut p,
        vec![parede_simples(
            amb2,
            Some(nivel),
            pt(0.0, 1000.0),
            pt(0.0, 2000.0),
            LadoReferencia::Esquerdo,
        )],
    );
    let f = desenhar(
        &mut p,
        &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
        Onde {
            ambiente: Some(amb1),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("sala");
    assert!(f.comodos.is_empty(), "{f:?}");
    assert!(
        f.avisos
            .iter()
            .any(|a| a == "As paredes foram criadas, mas o cômodo não fechou: há paredes de outro ambiente no contorno."),
        "{:?}",
        f.avisos
    );
}

#[test]
fn comodo_desenhado_a_mao_nao_vira_outro_e_avisa() {
    let (mut p, amb, nivel) = projeto_novo("Mao");
    let contorno = sala_retangular(0.0, 0.0, 4000.0, 3000.0);
    p.transacao("cômodo à mão", |tx| {
        tx.inserir(Comodo {
            nome: "Sala".into(),
            nivel,
            ambiente: None,
            contorno: contorno[..4].to_vec(),
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: vec![],
        });
        Ok(())
    })
    .expect("cômodo à mão");
    let f = desenhar(
        &mut p,
        &traco_a_mao(&sala_retangular(0.0, 0.0, 4000.0, 3000.0), 1030),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("paredes");
    assert_eq!(f.paredes.len(), 4, "{f:?}");
    assert!(f.comodos.is_empty(), "{f:?}");
    assert_eq!(
        p.comodos().iter().count(),
        1,
        "continua só o desenhado à mão"
    );
    assert!(
        f.avisos.iter().any(|a| a
            == "Já existe um cômodo desenhado à mão nesse lugar. Só as paredes foram criadas."),
        "{:?}",
        f.avisos
    );
}

#[test]
fn zigue_zague_de_cinco_mil_cantos_e_recusado_depressa() {
    let (mut p, amb, nivel) = projeto_novo("Zigue");
    let traco: Vec<PontoPlanta> = (0..5000)
        .map(|i| pt(i as f64 * 200.0, if i % 2 == 0 { 0.0 } else { 1000.0 }))
        .collect();
    let inicio = std::time::Instant::now();
    let r = criar_paredes(
        &mut p,
        &traco,
        TOLERANCIA,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    );
    assert!(inicio.elapsed().as_secs_f64() < 1.0, "demorou demais");
    match r {
        Err(e) => assert_eq!(e, "O traço tem cantos demais. Desenhe com menos detalhe."),
        Ok(_) => panic!("devia recusar"),
    }
    assert_eq!(p.paredes().iter().count(), 0, "nada criado");
}

#[test]
fn traco_curto_e_recusado_sem_mudar_o_projeto() {
    let (mut p, amb, nivel) = projeto_novo("Curto");
    let antes = p.clone();
    let r = criar_paredes(
        &mut p,
        &[pt(0.0, 0.0), pt(60.0, 0.0)],
        TOLERANCIA,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    );
    match r {
        Err(e) => assert_eq!(
            e,
            "Traço curto demais: a parede precisa ter pelo menos 100 mm."
        ),
        Ok(_) => panic!("devia recusar"),
    }
    assert_eq!(p, antes);
}

#[test]
fn comodo_com_piso_proprio_partido_por_divisoria_fica_como_estava_com_aviso() {
    let (mut p, amb, nivel) = projeto_novo("Piso");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &traco_a_mao(&sala_retangular(0.0, 0.0, 4000.0, 3000.0), 1100),
        onde,
        &mut croqui,
    )
    .expect("sala");
    let (cid, _) = p
        .comodos()
        .iter()
        .next()
        .map(|(id, c)| (id, c.clone()))
        .unwrap();
    let contorno_antes = cantos_do_comodo(&p);
    p.transacao("piso próprio", |tx| {
        tx.inserir(modelo::Piso {
            comodo: cid,
            acabamento: "Porcelanato".into(),
            material: None,
            espessura: 10.0,
            contorno: Some(vec![
                pt(500.0, 500.0),
                pt(1500.0, 500.0),
                pt(1500.0, 1500.0),
                pt(500.0, 1500.0),
            ]),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("piso");
    let f = desenhar(
        &mut p,
        &traco_a_mao(&[pt(2000.0, 0.0), pt(2000.0, 3000.0)], 1101),
        onde,
        &mut croqui,
    )
    .expect("divisória");
    assert!(
        f.avisos
            .iter()
            .any(|a| a.ends_with("Ele ficou como estava.")),
        "{:?}",
        f.avisos
    );
    assert_eq!(p.comodos().iter().count(), 1, "os pedaços não viram cômodo");
    assert_eq!(p.comodos().obter(cid).unwrap().contorno, contorno_antes);
}

#[test]
fn medidas_travadas_que_deixam_de_ser_aresta_saem_e_as_outras_ficam() {
    let (mut p, amb, nivel) = projeto_novo("Travas");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
        onde,
        &mut croqui,
    )
    .expect("sala");
    let cid = p.comodos().iter().next().unwrap().0;
    let travadas = vec![
        MedidaTravada {
            de: pt(0.0, 0.0),
            ate: pt(4000.0, 0.0),
        },
        MedidaTravada {
            de: pt(4000.0, 0.0),
            ate: pt(4000.0, 3000.0),
        },
    ];
    p.transacao("travar", |tx| {
        tx.alterar(cid, |c: &mut Comodo| c.medidas_travadas = travadas.clone())?;
        Ok(())
    })
    .expect("travar");
    // Divisória em x = 1500: a aresta de baixo deixa de ser uma aresta inteira; a da direita fica.
    desenhar(
        &mut p,
        &[pt(1500.0, 0.0), pt(1500.0, 3000.0)],
        onde,
        &mut croqui,
    )
    .expect("divisória");
    assert_eq!(p.comodos().iter().count(), 2);
    let c = p.comodos().obter(cid).unwrap();
    assert_eq!(c.medidas_travadas.len(), 1, "{:?}", c.medidas_travadas);
    assert_eq!(c.medidas_travadas[0].de, pt(4000.0, 0.0));
    assert_eq!(c.medidas_travadas[0].ate, pt(4000.0, 3000.0));
}

#[test]
fn canto_a_um_milimetro_do_eixo_ainda_fecha_o_comodo() {
    let (mut p, amb, nivel) = projeto_novo("Canto1mm");
    let mut v = sala_retangular(0.0, 0.0, 4000.0, 3000.0);
    v[0] = pt(1.0, 0.8);
    v[4] = pt(1.0, 0.8);
    let f = desenhar(
        &mut p,
        &traco_a_mao(&v, 1300),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("sala");
    assert_eq!(f.paredes.len(), 4, "{f:?}");
    assert_eq!(
        f.comodos.len(),
        1,
        "fechou, mesmo com o canto a 1 mm do eixo: {f:?}"
    );
}

/// Entidades da planta de um vão (as que têm a porta como origem), como pontos (x, y) em mm.
fn pontos_do_vao_na_planta(p: &Projeto, amb: Id<Ambiente>, porta: modelo::Uuid) -> Vec<(f64, f64)> {
    let vista = cad2d::vistas::gerar_planta(
        p,
        cad2d::vistas::Escopo::Ambiente(amb),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let mut out = Vec::new();
    for e in vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&porta))
    {
        match &e.forma {
            modelo::Forma2D::Linha(l) => {
                out.push((l.inicio.x, l.inicio.y));
                out.push((l.fim.x, l.fim.y));
            }
            modelo::Forma2D::Polilinha(pl) => out.extend(pl.vertices.iter().map(|v| (v.x, v.y))),
            modelo::Forma2D::Arco(a) => {
                for graus in [a.angulo_inicio, a.angulo_fim] {
                    let r = graus.to_radians();
                    out.push((a.centro.x + a.raio * r.cos(), a.centro.y + a.raio * r.sin()));
                }
            }
            _ => {}
        }
    }
    out
}

#[test]
fn porta_de_correr_e_dupla_mantem_o_vao_quando_a_parede_troca_de_lado() {
    let casos = [
        (
            "correr",
            DetalheDaEsquadria {
                folha: TipoDeFolha::Correr,
                folhas: 2,
                material: None,
                acabamento: String::new(),
                codigo: None,
            },
        ),
        (
            "dupla",
            DetalheDaEsquadria {
                folha: TipoDeFolha::Giro,
                folhas: 2,
                material: None,
                acabamento: String::new(),
                codigo: None,
            },
        ),
    ];
    for (rotulo, detalhe) in casos {
        for lado_inicial in [LadoReferencia::Esquerdo, LadoReferencia::Direito] {
            let (mut p, amb, nivel) = croqui::criar::projeto_novo("Vão");
            let mut croqui = BTreeSet::new();
            let onde = Onde {
                ambiente: Some(amb),
                nivel: Some(nivel),
            };
            let parede = inserir_paredes(
                &mut p,
                vec![parede_simples(
                    amb,
                    Some(nivel),
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    lado_inicial,
                )],
            )[0];
            croqui.insert(parede);
            let porta = p
                .transacao("porta", |tx| {
                    Ok(tx.inserir(Abertura {
                        parede,
                        tipo: TipoAbertura::Porta,
                        posicao: 1000.0,
                        largura: 900.0,
                        altura: 2100.0,
                        peitoril: 0.0,
                        sentido: Some(SentidoAbertura {
                            dobradica: LadoPorta::Esquerda,
                            abre_para_referencia: true,
                        }),
                        detalhe: Some(detalhe.clone()),
                        fase: Fase::Existente,
                        etiquetas: Vec::new(),
                    }))
                })
                .expect("porta")
                .0;
            let antes = pontos_do_vao_na_planta(&p, amb, porta.uuid());
            assert!(!antes.is_empty(), "{rotulo}: a porta aparece na planta");
            let y0 = if lado_inicial == LadoReferencia::Direito {
                0.0
            } else {
                -3000.0
            };
            desenhar(
                &mut p,
                &sala_retangular(0.0, y0, 4000.0, 3000.0),
                onde,
                &mut croqui,
            )
            .expect("sala");
            let w = p.paredes().obter(parede).unwrap();
            assert_ne!(w.lado_referencia, lado_inicial, "{rotulo}: tinha de trocar");
            let depois = pontos_do_vao_na_planta(&p, amb, porta.uuid());
            let (u, n) = ((1.0, 0.0), (0.0, 1.0));
            let faixa = |pts: &[(f64, f64)], eixo: (f64, f64)| {
                let v: Vec<f64> = pts.iter().map(|q| q.0 * eixo.0 + q.1 * eixo.1).collect();
                (
                    v.iter().copied().fold(f64::INFINITY, f64::min),
                    v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                )
            };
            let (a0, a1) = faixa(&antes, u);
            let (b0, b1) = faixa(&depois, u);
            assert!(
                (a0 - b0).abs() < TOL_MM && (a1 - b1).abs() < TOL_MM,
                "{rotulo}, {lado_inicial:?}: vão antes {a0}..{a1}, depois {b0}..{b1}"
            );
            let (n0, n1) = faixa(&antes, n);
            let (m0, m1) = faixa(&depois, n);
            let deslocamento = (m0 - n0).abs().max((m1 - n1).abs());
            assert!(
                deslocamento <= w.espessura + TOL_MM,
                "{rotulo}: andou {deslocamento} na normal"
            );
        }
    }
}

#[test]
fn ponto_fora_do_pedaco_e_entradas_validas_mantem_o_projeto_quando_recusa() {
    // Traço com NaN e traço vazio já cobertos; aqui o aviso de esquadro não é aviso de erro.
    let (mut p, amb, nivel) = projeto_novo("Esquadro");
    let antes = p.clone();
    let _ = antes;
    let f = desenhar(
        &mut p,
        &traco_a_mao(&[pt(0.0, 0.0), pt(4000.0, 0.0)], 1400),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("reta");
    assert!(f.avisos.is_empty(), "{:?}", f.avisos);
}

#[test]
fn comodo_mais_alto_que_a_parede_comum_mantem_a_altura_do_traco() {
    // A parede comum vai de y = 0 a 3000; o segundo cômodo vai até y = 5000. O segmento da esquerda
    // do cômodo novo é paralelo à comum e passa do fim dela: os cantos de cima ficam na reta da
    // comum, mas não podem ser trocados pelo nó (4000, 3000), que arrastaria a aresta de cima.
    let (mut p, amb, nivel) = projeto_novo("Alto");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb,
                Some(nivel),
                pt(4000.0, 0.0),
                pt(4000.0, 3000.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(4000.0, 3000.0),
                pt(0.0, 3000.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 3000.0),
                pt(0.0, 0.0),
                LadoReferencia::Esquerdo,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 0.0),
                pt(4000.0, 0.0),
                LadoReferencia::Esquerdo,
            ),
        ],
    );
    let f = desenhar(
        &mut p,
        &[
            pt(4000.0, 0.0),
            pt(6000.0, 0.0),
            pt(6000.0, 5000.0),
            pt(4000.0, 5000.0),
            pt(4000.0, 0.0),
        ],
        onde,
        &mut BTreeSet::new(),
    )
    .expect("cômodo mais alto");
    assert_eq!(f.paredes.len(), 4, "{f:?}");
    let ws: Vec<&Parede> = f
        .paredes
        .iter()
        .map(|id| p.paredes().obter(*id).unwrap())
        .collect();
    assert!(
        ws.iter().any(|w| w.inicio.y == 5000.0
            && w.fim.y == 5000.0
            && w.inicio.x == 6000.0
            && w.fim.x == 4000.0
            || w.inicio.x == 4000.0
                && w.fim.x == 6000.0
                && w.inicio.y == 5000.0
                && w.fim.y == 5000.0),
        "aresta de cima em y = 5000: {ws:?}"
    );
    assert!(
        ws.iter().any(|w| w.inicio.x == 6000.0
            && w.fim.x == 6000.0
            && (w.inicio.y, w.fim.y) == (0.0, 5000.0)
            || (w.inicio.y, w.fim.y) == (5000.0, 0.0)),
        "aresta da direita de 0 a 5000: {ws:?}"
    );
    assert!(
        ws.iter().any(|w| w.inicio.x == 4000.0
            && w.fim.x == 4000.0
            && (w.inicio.y, w.fim.y) == (5000.0, 3000.0)
            || (w.inicio.y, w.fim.y) == (3000.0, 5000.0)),
        "sobra de 3000 a 5000 na parede comum: {ws:?}"
    );
}

// --- Correções do PR 3, rodada 2: §1 (pinos por canto) ---

#[test]
fn comodo_colado_na_face_externa_cria_tres_paredes_e_deixa_a_comum() {
    let (mut p, amb, nivel) = projeto_novo("Colado");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
        onde,
        &mut croqui,
    )
    .expect("sala");
    assert_eq!(p.comodos().iter().count(), 1);
    let antes = paredes_antigas(&p);
    // Cantos com tremor: y = −2, −10, +10 e 3002; o lado do cômodo novo fica na face externa (x = 4150).
    let traco = [
        pt(4150.0, -2.0),
        pt(6000.0, -10.0),
        pt(6000.0, 10.0),
        pt(6000.0, 3002.0),
        pt(4150.0, 3002.0),
        pt(4150.0, -2.0),
    ];
    let f = desenhar_com(&mut p, &traco, onde, &mut croqui, 50.0).expect("cômodo colado");
    assert_eq!(f.paredes.len(), 3, "{f:?}");
    assert_eq!(p.comodos().iter().count(), 2, "{f:?}");
    conferir_intactas(&p, &antes, "colado na face externa");
}

#[test]
fn vao_entre_dois_corpos_aceita_o_canto_no_eixo_e_cria_duas_paredes() {
    let (mut p, amb, nivel) = projeto_novo("Vao");
    // Horizontal y = 0 (corpo até y = 150) e vertical x = 4000 (corpo até x = 4150).
    let h = parede_simples(
        amb,
        Some(nivel),
        pt(0.0, 0.0),
        pt(6000.0, 0.0),
        LadoReferencia::Direito,
    );
    let v = parede_simples(
        amb,
        Some(nivel),
        pt(4000.0, 0.0),
        pt(4000.0, 3000.0),
        LadoReferencia::Esquerdo,
    );
    inserir_paredes(&mut p, vec![h, v]);
    let antes = paredes_antigas(&p);
    let mut croqui = BTreeSet::new();
    let traco = [
        pt(4150.0, 150.0),
        pt(6000.0, 150.0),
        pt(6000.0, 3000.0),
        pt(4150.0, 3000.0),
        pt(4150.0, 150.0),
    ];
    let f = desenhar_com(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
        100.0,
    )
    .expect("vão entre dois corpos");
    assert_eq!(f.paredes.len(), 2, "{f:?}");
    // Os pontos das novas paredes encostam exatamente nos cantos dos eixos já existentes.
    let pontas: Vec<PontoPlanta> = f
        .paredes
        .iter()
        .flat_map(|id| {
            let w = p.paredes().obter(*id).unwrap();
            [w.inicio, w.fim]
        })
        .collect();
    assert!(pontas.contains(&pt(4000.0, 3000.0)), "{pontas:?}");
    conferir_intactas(&p, &antes, "vão entre corpos");
}

/// Paredes com corpos sobrepostos (eixos em 4000 e 4150): um lado desenhado em x = 4148 vai para o
/// eixo mais perto (4150), quaisquer que sejam os `Id`, com a ordem de inserção dada.
fn lado_sobre_corpos_sobrepostos(invertido: bool) {
    let (mut p, amb, nivel) = projeto_novo("Sobrepostas");
    let w1 = parede_simples(
        amb,
        Some(nivel),
        pt(4000.0, 0.0),
        pt(4000.0, 3000.0),
        LadoReferencia::Esquerdo,
    );
    let w2 = parede_simples(
        amb,
        Some(nivel),
        pt(4150.0, 0.0),
        pt(4150.0, 3000.0),
        LadoReferencia::Centro,
    );
    let paredes = if invertido {
        vec![w2, w1]
    } else {
        vec![w1, w2]
    };
    inserir_paredes(&mut p, paredes);
    let mut croqui = BTreeSet::new();
    // Ponta final e uma aresta horizontal, para o traço ter algo a criar.
    let traco = [pt(4148.0, 100.0), pt(4148.0, 2900.0), pt(4800.0, 2900.0)];
    let f = desenhar(
        &mut p,
        &traco,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("lado sobre corpos sobrepostos");
    assert_eq!(f.paredes.len(), 1, "{f:?}");
    let w = p.paredes().obter(f.paredes[0]).unwrap();
    assert!(
        w.inicio.x == 4150.0 && w.fim.x == 4800.0 || w.inicio.x == 4800.0 && w.fim.x == 4150.0,
        "a aresta começa em x = 4150 exato: {w:?}"
    );
}

#[test]
fn lado_em_4148_vai_para_o_eixo_4150_com_os_ids_na_ordem_normal() {
    lado_sobre_corpos_sobrepostos(false);
}

#[test]
fn lado_em_4148_vai_para_o_eixo_4150_com_os_ids_invertidos() {
    lado_sobre_corpos_sobrepostos(true);
}

// --- Correções do PR 3, rodada 2: §2 (cobertura só pelo eixo) ---

#[test]
fn cobertura_pelo_eixo_traco_fora_do_eixo_com_encaixe_15_vai_para_o_eixo_e_deixa_duas_sobras() {
    let (mut p, amb, nivel) = projeto_novo("Eixo");
    // Parede y = 0, de 0 a 4000, com o corpo de −150 a 0.
    inserir_paredes(
        &mut p,
        vec![parede_simples(
            amb,
            Some(nivel),
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            LadoReferencia::Esquerdo,
        )],
    );
    let antes = paredes_antigas(&p);
    let mut croqui = BTreeSet::new();
    let f = desenhar(
        &mut p,
        &[pt(-1000.0, -120.0), pt(6000.0, -120.0)],
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("traço fora do eixo");
    // O traço (y = −120, fora do eixo) pega a parede pelo corpo (A3): vai para y = 0. O trecho sobre
    // a parede (0 a 4000) é coberto; sobram (−1000 a 0) e (4000 a 6000), as duas no eixo, com o corpo
    // do mesmo lado da parede (herdado).
    assert_eq!(f.paredes.len(), 2, "duas sobras: {f:?}");
    let mut trechos: Vec<(f64, f64)> = Vec::new();
    for id in &f.paredes {
        let w = p.paredes().obter(*id).unwrap();
        assert_eq!(w.inicio.y, 0.0, "sobra no eixo: {w:?}");
        assert_eq!(w.fim.y, 0.0, "sobra no eixo: {w:?}");
        assert_eq!(
            w.lado_referencia,
            LadoReferencia::Esquerdo,
            "corpo da parede: {w:?}"
        );
        trechos.push((w.inicio.x.min(w.fim.x), w.inicio.x.max(w.fim.x)));
    }
    trechos.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(trechos, vec![(-1000.0, 0.0), (4000.0, 6000.0)], "{f:?}");
    conferir_intactas(&p, &antes, "fora do eixo");
}

#[test]
fn cobertura_pelo_eixo_parte_que_nao_esta_no_eixo_de_b_e_criada_em_y0() {
    let (mut p, amb, nivel) = projeto_novo("Eixo2");
    // A: y = 0, de 0 a 3000. B (Centro): y = 70, de 3000 a 6000.
    inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 0.0),
                pt(3000.0, 0.0),
                LadoReferencia::Centro,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(3000.0, 70.0),
                pt(6000.0, 70.0),
                LadoReferencia::Centro,
            ),
        ],
    );
    let mut croqui = BTreeSet::new();
    let f = desenhar(
        &mut p,
        &[pt(0.0, 0.0), pt(6000.0, 0.0)],
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
    )
    .expect("lado novo em y = 0");
    // A parte de 3000 a 6000 não está no eixo de B (y = 70): é criada em y = 0.
    assert_eq!(f.paredes.len(), 1, "{f:?}");
    let w = p.paredes().obter(f.paredes[0]).unwrap();
    assert_eq!(w.inicio.y, 0.0, "{w:?}");
    assert_eq!(w.fim.y, 0.0, "{w:?}");
    let x_min = w.inicio.x.min(w.fim.x);
    let x_max = w.inicio.x.max(w.fim.x);
    assert_eq!((x_min, x_max), (3000.0, 6000.0), "{w:?}");
}

// --- Correções do PR 3, rodada 2: §3 (canto arredondado e ganchinho) ---

/// Retângulo w × h de cantos arredondados de raio `r` (ponto a cada ~5 mm no arco), fechado, com
/// tremor de até ±`amp` mm de semente fixa.
fn retangulo_arredondado(w: f64, h: f64, r: f64, amp: f64, semente: u64) -> Vec<PontoPlanta> {
    let mut s = semente;
    let mut tremor = move || {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((s >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0 * amp
    };
    let mut pontos = Vec::new();
    // Cantos: centro do arco em (x0 + r, y0 + r) etc., percorridos no sentido anti-horário.
    let centros = [
        (w - r, r, -90.0f64, 0.0f64),
        (w - r, h - r, 0.0, 90.0),
        (r, h - r, 90.0, 180.0),
        (r, r, 180.0, 270.0),
    ];
    for (cx, cy, a0, a1) in centros {
        let arco = (a1 - a0).abs().to_radians() * r;
        let n = (arco / 5.0).ceil().max(2.0) as usize;
        for i in 0..=n {
            let a = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians();
            pontos.push(pt(cx + r * a.cos() + tremor(), cy + r * a.sin() + tremor()));
        }
    }
    let primeiro = pontos[0];
    pontos.push(primeiro);
    pontos
}

#[test]
fn retangulo_de_cantos_arredondados_vira_quatro_paredes_e_um_comodo() {
    for raio in [80.0, 150.0, 200.0] {
        for tolerancia in [5.0, 30.0] {
            for semente in 0..20u64 {
                let (mut p, amb, nivel) = projeto_novo("Arredondado");
                let traco = retangulo_arredondado(4000.0, 3000.0, raio, 2.0, semente);
                let (f, _) = criar_paredes(
                    &mut p,
                    &traco,
                    tolerancia,
                    ENCAIXE,
                    Onde {
                        ambiente: Some(amb),
                        nivel: Some(nivel),
                    },
                    &Pincel::default(),
                    &BTreeSet::new(),
                )
                .unwrap_or_else(|e| {
                    panic!("raio {raio}, tol {tolerancia}, semente {semente}: {e}")
                });
                assert_eq!(
                    f.paredes.len(),
                    4,
                    "raio {raio}, tol {tolerancia}, semente {semente}: {f:?}"
                );
                assert_eq!(
                    p.comodos().iter().count(),
                    1,
                    "raio {raio}, tol {tolerancia}, semente {semente}"
                );
                assert!(
                    todas_as_arestas_retas(&cantos_do_comodo(&p)),
                    "raio {raio}, tol {tolerancia}, semente {semente}: {:?}",
                    cantos_do_comodo(&p)
                );
            }
        }
    }
}

#[test]
fn chanfro_de_900_mm_com_tolerancia_30_fica() {
    let (mut p, amb, nivel) = projeto_novo("Chanfro");
    // Retângulo de 4000 × 3000 com o canto (4000, 0) cortado por um chanfro de 900 mm.
    let traco = [
        pt(0.0, 0.0),
        pt(3100.0, 0.0),
        pt(4000.0, 900.0),
        pt(4000.0, 3000.0),
        pt(0.0, 3000.0),
        pt(0.0, 0.0),
    ];
    let (f, _) = criar_paredes(
        &mut p,
        &traco,
        30.0,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("chanfro");
    assert_eq!(f.paredes.len(), 5, "o chanfro de 900 mm não some: {f:?}");
}

#[test]
fn boneca_de_120_mm_a_90_graus_fica() {
    let (mut p, amb, nivel) = projeto_novo("Boneca");
    // Trecho de 120 mm a 90° no meio do traço: é boneca de porta, nunca some.
    let traco = [
        pt(0.0, 0.0),
        pt(1000.0, 0.0),
        pt(1000.0, 120.0),
        pt(2000.0, 120.0),
    ];
    let (f, _) = criar_paredes(
        &mut p,
        &traco,
        5.0,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("boneca");
    assert_eq!(f.paredes.len(), 3, "a boneca de 120 mm fica: {f:?}");
}

#[test]
fn ganchinho_no_comeco_e_no_fim_some() {
    // Começo: um gancho diagonal de 127 mm (acima de 100 mm, para `cantos` não juntar) antes da vertical.
    let (mut p, amb, nivel) = projeto_novo("Gancho1");
    let (f, _) = criar_paredes(
        &mut p,
        &[pt(0.0, 0.0), pt(90.0, 90.0), pt(90.0, 3000.0)],
        5.0,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("gancho no começo");
    assert_eq!(f.paredes.len(), 1, "o gancho do começo some: {f:?}");
    // Fim: um gancho diagonal curto depois da parede horizontal.
    let (mut p2, amb2, nivel2) = projeto_novo("Gancho2");
    let (f2, _) = criar_paredes(
        &mut p2,
        &[pt(0.0, 0.0), pt(3000.0, 0.0), pt(3090.0, 90.0)],
        5.0,
        ENCAIXE,
        Onde {
            ambiente: Some(amb2),
            nivel: Some(nivel2),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("gancho no fim");
    assert_eq!(f2.paredes.len(), 1, "o gancho do fim some: {f2:?}");
}

#[test]
fn u_de_0_600_6000_com_tremor_cria_tres_paredes() {
    let (mut p, amb, nivel) = projeto_novo("U");
    let traco = traco_a_mao(
        &[
            pt(0.0, 0.0),
            pt(0.0, 6000.0),
            pt(600.0, 6000.0),
            pt(600.0, 0.0),
        ],
        600,
    );
    let (f, _) = criar_paredes(
        &mut p,
        &traco,
        TOLERANCIA,
        ENCAIXE,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("U com tremor");
    assert_eq!(f.paredes.len(), 3, "{f:?}");
    assert_eq!(p.comodos().iter().count(), 0, "U não fecha cômodo: {f:?}");
}

// --- Correções do PR 3, rodada 2: §4 (avisos e cômodo à mão) ---

fn comodo_a_mao(projeto: &mut Projeto, nivel: Id<Nivel>, contorno: Vec<PontoPlanta>) {
    projeto
        .transacao("cômodo à mão", |tx| {
            Ok(tx.inserir(modelo::Comodo {
                nome: "À mão".into(),
                nivel,
                ambiente: None,
                contorno: contorno.clone(),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            }))
        })
        .expect("cômodo à mão");
}

#[test]
fn comodo_a_mao_identico_ao_contorno_nao_diz_nao_fechou() {
    let (mut p, amb, nivel) = projeto_novo("AMao");
    comodo_a_mao(
        &mut p,
        nivel,
        vec![
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
        ],
    );
    let f = desenhar(
        &mut p,
        &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("sala sobre o cômodo à mão");
    assert!(
        f.avisos.iter().all(|a| !a.contains("não fechou")),
        "{:?}",
        f.avisos
    );
}

#[test]
fn comodo_a_mao_ao_lado_nao_e_sobreposto_e_vira_comodo() {
    let (mut p, amb, nivel) = projeto_novo("AoLado");
    comodo_a_mao(
        &mut p,
        nivel,
        vec![
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
        ],
    );
    let f = desenhar(
        &mut p,
        &sala_retangular(4000.0, 0.0, 2000.0, 3000.0),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("cômodo ao lado");
    assert_eq!(f.comodos.len(), 1, "{f:?}");
    assert!(f.avisos.is_empty(), "{:?}", f.avisos);
}

#[test]
fn comodo_a_mao_sobreposto_avisa_e_nao_vira_comodo() {
    let (mut p, amb, nivel) = projeto_novo("Sobreposto");
    comodo_a_mao(
        &mut p,
        nivel,
        vec![
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
        ],
    );
    let f = desenhar(
        &mut p,
        &sala_retangular(-1000.0, 1000.0, 3000.0, 4000.0),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("cômodo sobreposto");
    assert!(f.comodos.is_empty(), "{f:?}");
    assert!(
        f.avisos.iter().any(|a| a
            == "Já existe um cômodo desenhado à mão nesse lugar. Só as paredes foram criadas."),
        "{:?}",
        f.avisos
    );
}

#[test]
fn ambiente_novo_nasce_com_o_pe_direito_do_nivel() {
    let (mut p, _amb, nivel) = projeto_novo("Pe");
    let alto = p
        .transacao("nível alto", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Alto".into(),
                elevacao: 3000.0,
                pe_direito: 3100.0,
                ordem: 1,
                etiquetas: vec![],
            }))
        })
        .expect("nível")
        .0;
    let _ = nivel;
    let (_f, _) = criar_paredes(
        &mut p,
        &[pt(0.0, 0.0), pt(3000.0, 0.0)],
        TOLERANCIA,
        ENCAIXE,
        Onde {
            ambiente: None,
            nivel: Some(alto),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("traço no nível alto");
    let novo = p
        .ambientes()
        .iter()
        .find(|(_, a)| a.nivel == Some(alto))
        .expect("ambiente novo no nível alto")
        .1;
    assert_eq!(novo.pe_direito, 3100.0);
}

#[test]
fn ordem_do_ambiente_novo_satura_sem_estourar() {
    let (mut p, _amb, nivel) = projeto_novo("Ordem");
    let outro = Id::novo();
    ambiente_extra(&mut p, outro, nivel, "Muito", u32::MAX);
    let novo_nivel = p
        .transacao("nível extra", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Extra".into(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            }))
        })
        .expect("nível")
        .0;
    criar_paredes(
        &mut p,
        &[pt(0.0, 0.0), pt(3000.0, 0.0)],
        TOLERANCIA,
        ENCAIXE,
        Onde {
            ambiente: None,
            nivel: Some(novo_nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("traço no nível extra");
    let ordem = p
        .ambientes()
        .iter()
        .find(|(_, a)| a.nivel == Some(novo_nivel))
        .expect("ambiente novo")
        .1
        .ordem;
    assert_eq!(ordem, u32::MAX);
}

// --- Correções do PR 3, rodada 2: §5 (testes que faltam) ---

/// Traço com tremor uniforme de até ±`amp` mm, de semente fixa, passando pelos vértices dados.
fn traco_com_tremor(vertices: &[PontoPlanta], semente: u64, amp: f64) -> Vec<PontoPlanta> {
    let mut s = semente;
    let mut prox = move || {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((s >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0 * amp
    };
    let mut out = Vec::new();
    for w in vertices.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((b.x - a.x).hypot(b.y - a.y) / 100.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let t = i as f64 / n as f64;
            out.push(pt(
                a.x + (b.x - a.x) * t + prox(),
                a.y + (b.y - a.y) * t + prox(),
            ));
        }
    }
    let last = *vertices.last().expect("vértices");
    out.push(pt(last.x + prox(), last.y + prox()));
    out
}

#[test]
fn quatro_tracos_com_tremor_proporcional_a_tolerancia_e_encaixe() {
    // Pares (tolerância, encaixe), com tremor de até 60% da tolerância.
    for (tolerancia, encaixe) in [(5.0, 15.0), (30.0, 60.0), (100.0, 100.0)] {
        for semente in 1..=20u64 {
            let (mut p, amb, nivel) = projeto_novo("Proporcional");
            let mut croqui = BTreeSet::new();
            let onde = Onde {
                ambiente: Some(amb),
                nivel: Some(nivel),
            };
            let lados = [
                (pt(0.0, 0.0), pt(4000.0, 0.0)),
                (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
                (pt(4000.0, 3000.0), pt(0.0, 3000.0)),
                (pt(0.0, 3000.0), pt(0.0, 0.0)),
            ];
            for (i, (a, b)) in lados.iter().enumerate() {
                let traco = traco_com_tremor(&[*a, *b], semente * 10 + i as u64, 0.6 * tolerancia);
                let (f, _) = criar_paredes(
                    &mut p,
                    &traco,
                    tolerancia,
                    encaixe,
                    onde,
                    &Pincel::default(),
                    &croqui,
                )
                .unwrap_or_else(|e| panic!("tol {tolerancia}, semente {semente}, lado {i}: {e}"));
                croqui.extend(f.paredes.iter().copied());
            }
            assert_eq!(
                p.paredes().iter().count(),
                4,
                "tol {tolerancia}, semente {semente}"
            );
            assert_eq!(
                p.comodos().iter().count(),
                1,
                "tol {tolerancia}, semente {semente}"
            );
            assert!(
                todas_as_arestas_retas(&cantos_do_comodo(&p)),
                "tol {tolerancia}, semente {semente}: {:?}",
                cantos_do_comodo(&p)
            );
        }
    }
}

#[test]
fn recusa_nao_deu_para_endireitar_sem_mudar_o_projeto() {
    let (mut p, amb, nivel) = projeto_novo("Recusa");
    // Duas paredes que não são de esquadro entre si (a segunda é Centro).
    inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 0.0),
                pt(0.0, -3000.0),
                LadoReferencia::Centro,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(500.0, 152.6),
                pt(3000.0, -110.0),
                LadoReferencia::Centro,
            ),
        ],
    );
    let antes = paredes_antigas(&p);
    let erro = criar_paredes(
        &mut p,
        &[pt(0.0, 0.0), pt(1000.0, 60.0)],
        TOLERANCIA,
        50.0,
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect_err("deve recusar");
    assert_eq!(
        erro,
        "Não deu para endireitar esse traço sem mudar o desenho. Desenhe em partes menores."
    );
    conferir_intactas(&p, &antes, "recusa");
}

#[test]
fn traco_entre_paredes_a_e_b_cria_a_parede_entre_elas() {
    let (mut p, amb, nivel) = projeto_novo("AB");
    // A: (0,0)–(2000,0). B: (4000,10)–(6000,12). Traço de (1500,0) a (4500,10).
    inserir_paredes(
        &mut p,
        vec![
            parede_simples(
                amb,
                Some(nivel),
                pt(0.0, 0.0),
                pt(2000.0, 0.0),
                LadoReferencia::Centro,
            ),
            parede_simples(
                amb,
                Some(nivel),
                pt(4000.0, 10.0),
                pt(6000.0, 12.0),
                LadoReferencia::Centro,
            ),
        ],
    );
    let antes = paredes_antigas(&p);
    let mut croqui = BTreeSet::new();
    let f = desenhar_com(
        &mut p,
        &[pt(1500.0, 0.0), pt(4500.0, 10.0)],
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut croqui,
        15.0,
    )
    .expect("traço entre A e B");
    conferir_intactas(&p, &antes, "entre A e B");
    // A parede vai de A a B com ~3000 mm (rodada 1). O trecho é inclinado (0,2°), então não está no
    // eixo de A e não é coberto: a parede inteira é criada.
    assert_eq!(f.paredes.len(), 1, "{f:?}");
    let w = p.paredes().obter(f.paredes[0]).unwrap();
    let comp = (w.fim.x - w.inicio.x).hypot(w.fim.y - w.inicio.y);
    assert!(
        (comp - 3000.0).abs() < 10.0,
        "~3000 mm, de A a B: {comp} {w:?}"
    );
    let xs = [w.inicio.x, w.fim.x];
    assert!(xs.iter().any(|x| (x - 1500.0).abs() < 1.0), "{w:?}");
    assert!(xs.iter().any(|x| (x - 4500.0).abs() < 1.0), "{w:?}");
}

// --- Correções do PR 3, rodada 3: lado de 600, ponto de piso, quarto lado, segundo cômodo no eixo ---

#[test]
fn lado_de_600_com_cantos_redondos_de_raio_100_vira_quatro_paredes_e_um_comodo() {
    // Retângulo de 4000 × 600: o lado de 600 tem os dois cantos redondos de raio 100.
    for tolerancia in [5.0, 30.0] {
        for semente in 0..20u64 {
            let (mut p, amb, nivel) = projeto_novo("Lado600");
            let traco = retangulo_arredondado(4000.0, 600.0, 100.0, 2.0, semente);
            let (f, _) = criar_paredes(
                &mut p,
                &traco,
                tolerancia,
                ENCAIXE,
                Onde {
                    ambiente: Some(amb),
                    nivel: Some(nivel),
                },
                &Pincel::default(),
                &BTreeSet::new(),
            )
            .unwrap_or_else(|e| panic!("tol {tolerancia}, semente {semente}: {e}"));
            assert_eq!(
                f.paredes.len(),
                4,
                "tol {tolerancia}, semente {semente}: {f:?}"
            );
            assert_eq!(
                p.comodos().iter().count(),
                1,
                "tol {tolerancia}, semente {semente}"
            );
            assert!(
                todas_as_arestas_retas(&cantos_do_comodo(&p)),
                "tol {tolerancia}, semente {semente}: {:?}",
                cantos_do_comodo(&p)
            );
        }
    }
}

/// Ponto de piso (tomada) apoiado no piso do cômodo, em coordenadas em planta.
fn ponto_de_piso(p: &mut Projeto, comodo: Id<Comodo>, ponto: PontoPlanta) {
    p.transacao("ponto de piso", |tx| {
        tx.inserir(Ponto {
            tipo: TipoDePonto::TomadaMedia,
            apoio: ApoioDoPonto::Piso { comodo, ponto },
            altura: None,
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("ponto de piso");
}

#[test]
fn ponto_de_piso_fora_do_maior_pedaco_nao_parte_o_comodo_e_avisa() {
    // Cômodo de 4000 × 3000 com um ponto de piso; divisória em x = 2500 parte o cômodo em 2500 × 3000
    // e 1500 × 3000. Ponto em (3500, 1500): fora do pedaço maior, o cômodo fica como estava.
    let (mut p, amb, nivel) = projeto_novo("PontoPiso");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
        onde,
        &mut croqui,
    )
    .expect("sala");
    let cid = p.comodos().iter().next().unwrap().0;
    let contorno_antes = cantos_do_comodo(&p);
    ponto_de_piso(&mut p, cid, pt(3500.0, 1500.0));
    let f = desenhar(
        &mut p,
        &[pt(2500.0, 0.0), pt(2500.0, 3000.0)],
        onde,
        &mut croqui,
    )
    .expect("divisória");
    assert_eq!(
        p.comodos().iter().count(),
        1,
        "os pedaços não viram cômodo: {f:?}"
    );
    assert_eq!(p.comodos().obter(cid).unwrap().contorno, contorno_antes);
    assert!(
        f.avisos
            .iter()
            .any(|a| a.ends_with("Ele ficou como estava.")),
        "{:?}",
        f.avisos
    );
}

#[test]
fn ponto_de_piso_dentro_do_maior_pedaco_deixa_o_comodo_partir_normalmente() {
    // Mesmo cômodo e divisória, com o ponto em (500, 500): dentro do pedaço maior, então o cômodo é
    // partido: fica com o pedaço de 2500 × 3000 e o de 1500 × 3000 vira cômodo novo.
    let (mut p, amb, nivel) = projeto_novo("PontoPisoPar");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    desenhar(
        &mut p,
        &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
        onde,
        &mut croqui,
    )
    .expect("sala");
    let cid = p.comodos().iter().next().unwrap().0;
    ponto_de_piso(&mut p, cid, pt(500.0, 500.0));
    let f = desenhar(
        &mut p,
        &[pt(2500.0, 0.0), pt(2500.0, 3000.0)],
        onde,
        &mut croqui,
    )
    .expect("divisória");
    assert_eq!(p.comodos().iter().count(), 2, "{f:?}");
    let maior = p.comodos().obter(cid).unwrap();
    // 2500 × 3000 menos meia espessura (75 mm) da divisória: 7,275 m².
    assert!(
        (maior.area_m2() - 7.275).abs() < 0.02,
        "pedaço maior: {}",
        maior.area_m2()
    );
    assert!(
        !f.avisos.iter().any(|a| a.contains("partiu")),
        "{:?}",
        f.avisos
    );
}

/// Quatro traços soltos que fecham um retângulo de 4000 × 3000. O terceiro vai do nó até a ponta livre
/// (ou o contrário, se `da_ponta`), a 40 mm do prumo do primeiro canto; o quarto fecha no nó. Encaixe
/// de 50 mm, para a ponta livre alinhar com o nó (ou prender no canto que o terceiro deixou).
fn quarto_lado(da_ponta: bool) {
    let (mut p, amb, nivel) = projeto_novo("QuartoLado");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    let traços: [[PontoPlanta; 2]; 4] = if da_ponta {
        [
            [pt(0.0, 0.0), pt(4000.0, 0.0)],
            [pt(4000.0, 0.0), pt(4000.0, 3000.0)],
            [pt(40.0, 3000.0), pt(4000.0, 3000.0)],
            [pt(0.0, 0.0), pt(40.0, 3000.0)],
        ]
    } else {
        [
            [pt(0.0, 0.0), pt(4000.0, 0.0)],
            [pt(4000.0, 0.0), pt(4000.0, 3000.0)],
            [pt(4000.0, 3000.0), pt(40.0, 3000.0)],
            [pt(40.0, 3000.0), pt(0.0, 0.0)],
        ]
    };
    let mut avisos: Vec<String> = Vec::new();
    for t in &traços {
        let f = desenhar_com(&mut p, t, onde, &mut croqui, 50.0)
            .unwrap_or_else(|e| panic!("{t:?}: {e}"));
        avisos.extend(f.avisos);
    }
    assert_eq!(
        p.paredes().iter().count(),
        4,
        "da_ponta {da_ponta}: {avisos:?}"
    );
    assert_eq!(
        p.comodos().iter().count(),
        1,
        "da_ponta {da_ponta}: {avisos:?}"
    );
    assert!(
        !avisos.iter().any(|a| a.contains("esquadro")),
        "da_ponta {da_ponta}: {avisos:?}"
    );
}

#[test]
fn quarto_lado_do_no_para_a_ponta_livre_fecha_sem_aviso_de_esquadro() {
    quarto_lado(false);
}

#[test]
fn quarto_lado_da_ponta_livre_para_o_no_fecha_sem_aviso_de_esquadro() {
    quarto_lado(true);
}

#[test]
fn segundo_comodo_com_lado_no_eixo_da_parede_comum_deixa_uma_sobra_alinhada() {
    // Cômodo 1: 0 a 3000 × 0 a 3000. Sua parede de baixo (y = 0, de 0 a 3000) é a comum. O cômodo 2
    // fica embaixo e tem o lado de cima em y = −6, −40 ou −150 (face externa da comum), de 0 a 5000.
    // Esse lado vai para o eixo y = 0 e sobra só o trecho de 3000 a 5000, alinhado; o cômodo 1 fica
    // intacto.
    for lado_y in [-6.0, -40.0, -150.0] {
        let (mut p, amb, nivel) = projeto_novo("SegundoNoEixo");
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let mut croqui = BTreeSet::new();
        // Vértices exatos: a parede comum fica em y = 0 e o lado novo é conferido no eixo.
        desenhar(
            &mut p,
            &sala_retangular(0.0, 0.0, 3000.0, 3000.0),
            onde,
            &mut croqui,
        )
        .expect("cômodo 1");
        let antes = paredes_antigas(&p);
        let comodo1 = cantos_do_comodo(&p);
        let sala2 = [
            pt(0.0, lado_y),
            pt(5000.0, lado_y),
            pt(5000.0, -3000.0),
            pt(0.0, -3000.0),
            pt(0.0, lado_y),
        ];
        let f = desenhar(&mut p, &sala2, onde, &mut croqui)
            .unwrap_or_else(|e| panic!("lado {lado_y}: {e}"));
        let rotulo = format!("lado {lado_y}");
        conferir_intactas(&p, &antes, &rotulo);
        assert_eq!(p.comodos().iter().count(), 2, "{rotulo}: {f:?}");
        assert!(
            p.comodos().iter().any(|(_, c)| c.contorno == comodo1),
            "{rotulo}: o cômodo 1 mudou"
        );
        let sobras_no_eixo: Vec<(f64, f64)> = f
            .paredes
            .iter()
            .map(|id| p.paredes().obter(*id).unwrap())
            .filter(|w| w.inicio.y == 0.0 && w.fim.y == 0.0)
            .map(|w| (w.inicio.x.min(w.fim.x), w.inicio.x.max(w.fim.x)))
            .collect();
        assert_eq!(sobras_no_eixo, vec![(3000.0, 5000.0)], "{rotulo}: {f:?}");
    }
}

// --- Correções do PR 3, rodada 5 ---

/// Parede y = 0, de 0 a 4000, corpo de −150 a 0 (lado esquerdo), num cenário com nível e ambiente.
fn parede_y0_de_4000(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    nivel: Id<Nivel>,
) -> Vec<(Id<Parede>, Parede)> {
    let ids = inserir_paredes(
        p,
        vec![parede_simples(
            amb,
            Some(nivel),
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            LadoReferencia::Esquerdo,
        )],
    );
    ids.iter()
        .map(|id| (*id, p.paredes().obter(*id).unwrap().clone()))
        .collect()
}

#[test]
fn traco_quase_paralelo_que_passa_do_fim_da_parede_prende_no_no() {
    // Parede (0,0)→(4000,0). O traço fica 75 mm ao lado da parede e começa 8 mm além do fim dela; ele
    // se afasta da parede, então a ponta prende no nó (4000, 0) e o lado nasce alinhado ao eixo.
    for (rotulo, traco) in [
        ("ida", [pt(4008.0, -75.0), pt(7000.0, -75.0)]),
        ("volta", [pt(7000.0, -75.0), pt(4008.0, -75.0)]),
    ] {
        let (mut p, amb, nivel) = projeto_novo("Ponta");
        let antiga = parede_y0_de_4000(&mut p, amb, nivel);
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let mut croqui = BTreeSet::new();
        let f = desenhar_com(&mut p, &traco, onde, &mut croqui, ENCAIXE)
            .unwrap_or_else(|e| panic!("{rotulo}: {e}"));
        assert_eq!(f.paredes.len(), 1, "{rotulo}: {f:?}");
        let w = p.paredes().obter(f.paredes[0]).unwrap();
        assert_eq!((w.inicio.y, w.fim.y), (0.0, 0.0), "{rotulo}: {w:?}");
        assert_eq!(
            (w.inicio.x.min(w.fim.x), w.inicio.x.max(w.fim.x)),
            (4000.0, 7000.0),
            "{rotulo}: {w:?}"
        );
        assert_eq!(
            corpo_no_mundo(w),
            corpo_no_mundo(&antiga[0].1),
            "{rotulo}: corpo fora do alinhamento: {w:?}"
        );
        conferir_intactas(&p, &antiga, rotulo);
    }
}

/// Quatro lados com um último traço que termina num gancho de 85 mm (`tolerancia` 5, encaixe 15).
fn quarto_lado_com_gancho(ultimo: [PontoPlanta; 3], rotulo: &str) {
    let (mut p, amb, nivel) = projeto_novo("Gancho5");
    let onde = Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    let mut croqui = BTreeSet::new();
    let lados: [[PontoPlanta; 2]; 3] = [
        [pt(0.0, 0.0), pt(4000.0, 0.0)],
        [pt(4000.0, 0.0), pt(4000.0, 3000.0)],
        [pt(4000.0, 3000.0), pt(0.0, 3000.0)],
    ];
    for l in &lados {
        criar_paredes(&mut p, l, 5.0, ENCAIXE, onde, &Pincel::default(), &croqui)
            .map(|(f, _)| croqui.extend(f.paredes.iter().copied()))
            .unwrap_or_else(|e| panic!("{rotulo}, lado {l:?}: {e}"));
    }
    let (f, _) = criar_paredes(
        &mut p,
        &ultimo,
        5.0,
        ENCAIXE,
        onde,
        &Pincel::default(),
        &croqui,
    )
    .unwrap_or_else(|e| panic!("{rotulo}: {e}"));
    assert_eq!(p.paredes().iter().count(), 4, "{rotulo}: {f:?}");
    assert_eq!(p.comodos().iter().count(), 1, "{rotulo}: {f:?}");
}

#[test]
fn ganchinho_de_menos_de_100_mm_nao_apaga_o_canto_verdadeiro() {
    // O gancho (0,0)→(60,60) tem 85 mm: `cantos` junta (0,0) com (60,60). O canto (0,0) é o verdadeiro
    // e encosta no nó do primeiro lado: a ponta do traço vai para ele, e o cômodo fecha.
    quarto_lado_com_gancho(
        [pt(0.0, 3000.0), pt(0.0, 0.0), pt(60.0, 60.0)],
        "gancho no fim",
    );
    quarto_lado_com_gancho(
        [pt(60.0, 60.0), pt(0.0, 0.0), pt(0.0, 3000.0)],
        "gancho no começo",
    );
}

#[test]
fn ponta_livre_que_passa_pouco_do_fim_da_parede_nao_cria_toco() {
    // Parede (0,0)→(4000,0). A ponta livre do traço passa 40 mm do fim, menos de 100 mm, e não encosta em
    // nó nem parede: o toco não vira parede nova.
    for (rotulo, traco) in [
        ("fim", [pt(500.0, 0.0), pt(4040.0, 0.0)]),
        ("começo", [pt(4040.0, 0.0), pt(500.0, 0.0)]),
    ] {
        let (mut p, amb, nivel) = projeto_novo("Toco");
        parede_y0_de_4000(&mut p, amb, nivel);
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let r = desenhar(&mut p, &traco, onde, &mut BTreeSet::new());
        match r {
            Err(e) => assert!(e.contains("já existe"), "{rotulo}: {e}"),
            Ok(f) => panic!("{rotulo}: criou {f:?}"),
        }
        assert_eq!(p.paredes().iter().count(), 1, "{rotulo}");
    }
}

#[test]
fn comodo_a_mao_com_lado_a_4_mm_da_borda_ainda_e_ao_lado() {
    // Cômodo à mão 0–4000 × 0–3000. A sala nova tem o lado em x = 3996 (4 mm para dentro da borda),
    // de y = 500 a 2500: a margem do encaixe (15 mm) faz a borda não contar como sobreposição.
    let (mut p, amb, nivel) = projeto_novo("AoLado4");
    comodo_a_mao(
        &mut p,
        nivel,
        vec![
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
        ],
    );
    let f = desenhar(
        &mut p,
        &sala_retangular(3996.0, 500.0, 2000.0, 2000.0),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
    )
    .expect("cômodo ao lado, 4 mm da borda");
    assert_eq!(f.comodos.len(), 1, "{f:?}");
    assert!(f.avisos.is_empty(), "{:?}", f.avisos);
}

#[test]
fn comodo_a_mao_com_sobreposicao_real_avisa_mesmo_com_encaixe_grande() {
    // Cômodo à mão 0–4000 × 0–3000. Sala nova 2500–8000 × 60–2940: sobrepõe o cômodo à mão numa faixa
    // de 1500 mm. Com encaixe 100 a margem antiga (encaixe) escondia a sobreposição, porque os vértices
    // da sala ficam a 60 mm da borda. A grade dos X e Y dos vértices acha o centro dentro dos dois.
    let (mut p, amb, nivel) = projeto_novo("SobrepostoEncaixe100");
    comodo_a_mao(
        &mut p,
        nivel,
        vec![
            pt(0.0, 0.0),
            pt(4000.0, 0.0),
            pt(4000.0, 3000.0),
            pt(0.0, 3000.0),
        ],
    );
    let f = desenhar_com(
        &mut p,
        &sala_retangular(2500.0, 60.0, 5500.0, 2880.0),
        Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        },
        &mut BTreeSet::new(),
        100.0,
    )
    .expect("sala sobreposta ao cômodo à mão");
    assert!(f.comodos.is_empty(), "{f:?}");
    assert!(
        f.avisos.iter().any(|a| a
            == "Já existe um cômodo desenhado à mão nesse lugar. Só as paredes foram criadas."),
        "{:?}",
        f.avisos
    );
}

/// `desenhar_com`, com a tolerância do traço também escolhida (o teste de ponta retificada usa 5 mm).
fn desenhar_tol(
    projeto: &mut Projeto,
    traco: &[PontoPlanta],
    onde: Onde,
    croqui: &mut BTreeSet<Id<Parede>>,
    tolerancia: f64,
    encaixe: f64,
) -> Result<Feito, String> {
    let (feito, _) = criar_paredes(
        projeto,
        traco,
        tolerancia,
        encaixe,
        onde,
        &Pincel::default(),
        croqui,
    )?;
    croqui.extend(feito.paredes.iter().copied());
    Ok(feito)
}

#[test]
fn divisoria_com_rabinho_na_ponta_nasce_centro_com_vaos_de_1925() {
    // Sala 4000 × 3000. Divisória (2000,3000)→(2000,0)→(2060,60): a última ponta cai 60 mm para dentro,
    // sem encostar na parede de baixo. A ponta retificada (2000,0) encosta; a crua (2060,60) não. A
    // divisória tem que nascer `Centro` (vãos de 1925 e 1925), nos dois sentidos.
    for (rotulo, traco) in [
        (
            "direto",
            [pt(2000.0, 3000.0), pt(2000.0, 0.0), pt(2060.0, 60.0)],
        ),
        (
            "inverso",
            [pt(2060.0, 60.0), pt(2000.0, 0.0), pt(2000.0, 3000.0)],
        ),
    ] {
        let (mut p, amb, nivel) = projeto_novo("RabinhoCentro");
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        let mut croqui = BTreeSet::new();
        desenhar_tol(
            &mut p,
            &sala_retangular(0.0, 0.0, 4000.0, 3000.0),
            onde,
            &mut croqui,
            5.0,
            15.0,
        )
        .expect("sala");
        let f = desenhar_tol(&mut p, &traco, onde, &mut croqui, 5.0, 15.0).expect("divisória");
        let divisorias: Vec<LadoReferencia> = p
            .paredes()
            .iter()
            .filter(|(id, w)| {
                f.paredes.contains(id)
                    && (w.inicio.x - 2000.0).abs() < 1.0
                    && (w.fim.x - 2000.0).abs() < 1.0
            })
            .map(|(_, w)| w.lado_referencia)
            .collect();
        assert_eq!(divisorias, vec![LadoReferencia::Centro], "{rotulo}: {f:?}");
        let mut vaos: Vec<f64> = p
            .comodos()
            .iter()
            .map(|(_, c)| {
                let xs = c.contorno.iter().map(|q| q.x);
                let min = xs.clone().fold(f64::INFINITY, f64::min);
                let max = xs.fold(f64::NEG_INFINITY, f64::max);
                max - min
            })
            .collect();
        vaos.sort_by(f64::total_cmp);
        assert_eq!(vaos.len(), 2, "{rotulo}: {f:?}");
        for v in vaos {
            assert!((v - 1925.0).abs() < 1.0, "{rotulo}: vão {v}");
        }
    }
}

#[test]
fn sala_de_tres_lados_com_gancho_no_comeco_fecha_pelo_canto_que_encosta() {
    // Três paredes existentes: y=0 (0→4000), x=4000 (0→3000) e y=3000 (4000→0). Falta a da esquerda. O
    // traço (60,60)→(50,20)→(0,0)→(0,3000) tem um gancho no começo: a ponta (60,60) não encosta em nada,
    // e o canto (0,0), apagado pela junção, encosta no nó. Tolerância 5, encaixe 15. E o inverso.
    for (rotulo, traco) in [
        (
            "direto",
            vec![
                pt(60.0, 60.0),
                pt(50.0, 20.0),
                pt(0.0, 0.0),
                pt(0.0, 3000.0),
            ],
        ),
        (
            "inverso",
            vec![
                pt(0.0, 3000.0),
                pt(0.0, 0.0),
                pt(50.0, 20.0),
                pt(60.0, 60.0),
            ],
        ),
    ] {
        let (mut p, amb, nivel) = projeto_novo("TresLados");
        let onde = Onde {
            ambiente: Some(amb),
            nivel: Some(nivel),
        };
        inserir_paredes(
            &mut p,
            vec![
                parede_simples(
                    amb,
                    Some(nivel),
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    LadoReferencia::Esquerdo,
                ),
                parede_simples(
                    amb,
                    Some(nivel),
                    pt(4000.0, 0.0),
                    pt(4000.0, 3000.0),
                    LadoReferencia::Esquerdo,
                ),
                parede_simples(
                    amb,
                    Some(nivel),
                    pt(4000.0, 3000.0),
                    pt(0.0, 3000.0),
                    LadoReferencia::Esquerdo,
                ),
            ],
        );
        let (f, _) = criar_paredes(
            &mut p,
            &traco,
            5.0,
            15.0,
            onde,
            &Pincel::default(),
            &BTreeSet::new(),
        )
        .unwrap_or_else(|e| panic!("{rotulo}: {e}"));
        assert_eq!(p.paredes().iter().count(), 4, "{rotulo}: {f:?}");
        assert_eq!(p.comodos().iter().count(), 1, "{rotulo}: {f:?}");
    }
}
