//! Testes de `croqui::itens`: porta, janela e vão no toque, virar a porta, apagar parede ou abertura
//! por toque. As plantas são montadas direto no `modelo`, sem passar pelo `criar`.

use croqui::itens::{self, Item, ModeloDeAbertura};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, DefinicaoDeVista, DirecaoCardeal,
    ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, EscalaDaVista, Etiqueta, Fase,
    Historico, Id, LadoPorta, LadoReferencia, Movel, Nivel, Parede, Piso, Ponto, PontoPlanta,
    Projeto, SentidoAbertura, TipoAbertura, TipoDaVista, Transformacao,
};

const E: f64 = 150.0;

/// Apaga pelo `itens::apagar` e confere que o previsto (`vai_junto`) é o que aconteceu: os cômodos que
/// sumiram são `saem`, os que mudaram de contorno são `crescem`, e os de `ficam` continuam iguais.
fn apagar_conferido(
    projeto: &mut Projeto,
    item: Item,
) -> Result<(itens::Apagado, modelo::Registro), String> {
    let antes = projeto.clone();
    let previsto = itens::vai_junto(projeto, item);
    let resultado = itens::apagar(projeto, item)?;
    let mut saiu = Vec::new();
    let mut cresceu = Vec::new();
    let mut ficou = Vec::new();
    for (id, antigo) in antes.comodos().iter() {
        match projeto.comodos().obter(id) {
            None => saiu.push(antigo.nome.clone()),
            Some(novo) if novo.contorno != antigo.contorno => cresceu.push(antigo.nome.clone()),
            Some(_) => ficou.push(antigo.nome.clone()),
        }
    }
    let ordenado = |v: &[String]| {
        let mut v = v.to_vec();
        v.sort();
        v
    };
    assert_eq!(
        ordenado(&previsto.saem),
        ordenado(&saiu),
        "saem: o previsto e o feito"
    );
    assert_eq!(
        ordenado(&previsto.crescem),
        ordenado(&cresceu),
        "crescem: o previsto e o feito"
    );
    for nome in &previsto.ficam {
        assert!(
            !saiu.contains(nome) && !cresceu.contains(nome),
            "{nome} fica como estava, mas mudou"
        );
        assert!(
            ficou.contains(nome),
            "{nome} ficou como estava: confere o nome"
        );
    }
    Ok(resultado)
}

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

struct Casa {
    projeto: Projeto,
    nivel: Id<Nivel>,
    ambiente: Id<Ambiente>,
    paredes: Vec<Id<Parede>>,
}

/// Projeto com um nível, um ambiente e as paredes dadas, e um cômodo por contorno detectado.
fn casa(paredes: &[(PontoPlanta, PontoPlanta, LadoReferencia, f64)], altura: f64) -> Casa {
    let mut projeto = Projeto::novo("teste");
    let nivel = Id::novo();
    let ambiente = Id::novo();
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
            tx.inserir_com_id(
                ambiente,
                Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 0,
                },
            )?;
            for (a, b, lado, espessura) in paredes {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: *a,
                    fim: *b,
                    espessura: *espessura,
                    altura,
                    lado_referencia: *lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                }));
            }
            Ok(())
        })
        .expect("transação de teste");
    let contornos = projeto.detectar_contornos_de_ambiente(ambiente);
    projeto
        .transacao("cômodos", |tx| {
            for (i, c) in contornos.iter().enumerate() {
                tx.inserir(Comodo {
                    nome: format!("Cômodo {}", i + 1),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: c.clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: vec![],
                });
            }
            Ok(())
        })
        .expect("cômodos de teste");
    Casa {
        projeto,
        nivel,
        ambiente,
        paredes: ids,
    }
}

fn centro(w: f64, h: f64) -> Vec<(PontoPlanta, PontoPlanta, LadoReferencia, f64)> {
    retangulo_com(w, h, LadoReferencia::Centro)
}

fn retangulo_com(
    w: f64,
    h: f64,
    lado: LadoReferencia,
) -> Vec<(PontoPlanta, PontoPlanta, LadoReferencia, f64)> {
    vec![
        (pt(0.0, 0.0), pt(w, 0.0), lado, E),
        (pt(w, 0.0), pt(w, h), lado, E),
        (pt(w, h), pt(0.0, h), lado, E),
        (pt(0.0, h), pt(0.0, 0.0), lado, E),
    ]
}

fn inserir(
    c: &mut Casa,
    ponto: PontoPlanta,
    modelo: &ModeloDeAbertura,
) -> Result<Id<Abertura>, String> {
    itens::inserir_abertura(
        &mut c.projeto,
        c.nivel,
        ponto,
        200.0,
        modelo,
        LadoPorta::Esquerda,
        Fase::Existente,
    )
    .map(|(id, _)| id)
}

fn abertura(c: &Casa, id: Id<Abertura>) -> Abertura {
    c.projeto.aberturas().obter(id).cloned().expect("abertura")
}

/// Abertura de teste, com posição e largura dadas (sem conferir nada).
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

fn inserir_direto(c: &mut Casa, ab: Abertura) -> Id<Abertura> {
    c.projeto
        .transacao("abertura de teste", |tx| Ok(tx.inserir(ab)))
        .expect("abertura de teste")
        .0
}

/// Lado da planta em que a folha da porta está: `true` é o lado esquerdo do eixo (início → fim).
/// Pega a polilinha de quatro vértices que a planta gerada atribui à abertura.
fn folha_esta_do_lado_esquerdo(c: &Casa, id: Id<Abertura>) -> bool {
    let vista = cad2d::vistas::gerar_planta(
        &c.projeto,
        cad2d::vistas::Escopo::Nivel(Some(c.nivel)),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let dono = id.uuid();
    let folhas: Vec<Vec<(f64, f64)>> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&dono))
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::Polilinha(pl) if pl.vertices.len() == 4 => {
                Some(pl.vertices.iter().map(|v| (v.x, v.y)).collect())
            }
            _ => None,
        })
        .collect();
    assert_eq!(folhas.len(), 1, "uma folha desenhada para a abertura");
    let vertices = &folhas[0];
    let n = vertices.len() as f64;
    let (sx, sy) = vertices
        .iter()
        .fold((0.0, 0.0), |(ax, ay), (x, y)| (ax + x, ay + y));
    let meio = (sx / n, sy / n);
    let abertura = abertura(c, id);
    let parede = c.projeto.paredes().obter(abertura.parede).expect("parede");
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let cruz = dx * (meio.1 - parede.inicio.y) - dy * (meio.0 - parede.inicio.x);
    cruz > 0.0
}

/// Mesmo critério que [`folha_esta_do_lado_esquerdo`], para o ponto do toque.
fn toque_do_lado_esquerdo(parede: &Parede, toque: PontoPlanta) -> bool {
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    dx * (toque.y - parede.inicio.y) - dy * (toque.x - parede.inicio.x) > 0.0
}

fn comodo_com_ponto(c: &Casa, x: f64, y: f64) -> Id<Comodo> {
    c.projeto
        .comodos()
        .iter()
        .find(|(_, cm)| {
            let (min_x, max_x) = cm
                .contorno
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
            let (min_y, max_y) = cm
                .contorno
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
            x > min_x && x < max_x && y > min_y && y < max_y
        })
        .map(|(id, _)| id)
        .expect("cômodo que contém o ponto")
}

// ---------------------------------------------------------------------------------------------
// Inserir: lado da folha, margens, empurrar, folgas, não cabe, topo.
// ---------------------------------------------------------------------------------------------

#[test]
fn porta_abre_para_o_lado_do_toque_nos_tres_lados_da_parede() {
    for lado in [
        LadoReferencia::Esquerdo,
        LadoReferencia::Direito,
        LadoReferencia::Centro,
    ] {
        for y in [60.0_f64, -60.0] {
            let mut c = casa(&[(pt(0.0, 0.0), pt(4000.0, 0.0), lado, E)], 2700.0);
            let toque = pt(2000.0, y);
            let id = inserir(&mut c, toque, &ModeloDeAbertura::porta()).expect("porta");
            let parede = c
                .projeto
                .paredes()
                .obter(c.paredes[0])
                .expect("parede")
                .clone();
            let sentido: SentidoAbertura = abertura(&c, id).sentido.expect("porta tem sentido");
            let do_esquerdo = toque_do_lado_esquerdo(&parede, toque);
            // Abre para o lado do toque: a folha desenhada fica do lado do toque.
            assert_eq!(
                folha_esta_do_lado_esquerdo(&c, id),
                do_esquerdo,
                "folha de {lado:?} tocada em y={y}"
            );
            // E o sentido diz o mesmo, pela convenção de referência do desktop.
            let esquerda_e_referencia = lado != LadoReferencia::Direito;
            assert_eq!(
                sentido.abre_para_referencia,
                do_esquerdo == esquerda_e_referencia,
                "sentido de {lado:?} tocada em y={y}"
            );
        }
    }
}

#[test]
fn porta_no_canto_comeca_a_75_do_eixo_da_parede_vizinha() {
    // Parede Centro de 150 que chega no canto da de baixo: a porta não pode invadir o corpo dela.
    let mut c = casa(
        &[
            (pt(0.0, 0.0), pt(4000.0, 0.0), LadoReferencia::Centro, E),
            (pt(0.0, 0.0), pt(0.0, 3000.0), LadoReferencia::Centro, E),
        ],
        2700.0,
    );
    let id = inserir(&mut c, pt(100.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    assert!(
        (abertura(&c, id).posicao - 75.0).abs() < 1e-6,
        "{}",
        abertura(&c, id).posicao
    );
}

#[test]
fn porta_no_t_respeita_a_margem_da_parede_que_chega() {
    // Divisória Centro de 150 que nasce do eixo da parede de baixo (T no meio dela).
    let mut c = casa(
        &[
            (pt(0.0, 0.0), pt(4000.0, 0.0), LadoReferencia::Centro, E),
            (
                pt(2000.0, 0.0),
                pt(2000.0, 2000.0),
                LadoReferencia::Centro,
                E,
            ),
        ],
        2700.0,
    );
    // Toque em x=1900, trecho que vai até o T (x=2000): a porta fica até 75 antes dele.
    let id = inserir(&mut c, pt(1900.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    let ab = abertura(&c, id);
    assert!((ab.posicao - 1125.0).abs() < 1e-6, "posição {}", ab.posicao);
    assert!(
        ab.posicao + ab.largura <= 1925.0 + 1e-6,
        "passa da margem do T"
    );
}

#[test]
fn toque_empurra_a_porta_para_dentro_do_espaco_util() {
    // Toque perto da ponta da parede de baixo: a porta centrada sairia para fora do canto, então
    // entra. O canto tem a parede da esquerda (Centro de 150), e a porta começa 75 mm depois do eixo.
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let base = c.paredes[0];
    let id = inserir(&mut c, pt(10.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    let ab = abertura(&c, id);
    assert_eq!(ab.parede, base);
    assert!((ab.posicao - 75.0).abs() < 1e-6, "{}", ab.posicao);
}

#[test]
fn folga_entre_duas_portas_e_a_posicao_livre_mais_perto_do_toque() {
    let mut c = casa(
        &[(pt(0.0, 0.0), pt(4000.0, 0.0), LadoReferencia::Centro, E)],
        2700.0,
    );
    let primeira = inserir(&mut c, pt(900.0, 0.0), &ModeloDeAbertura::porta()).expect("1ª");
    assert!((abertura(&c, primeira).posicao - 500.0).abs() < 1e-6);
    // Toque em 1000: a porta centrada (600..1400) cai sobre a primeira (500..1300); a folga mais
    // perto começa em 1300.
    let segunda = inserir(&mut c, pt(1000.0, 0.0), &ModeloDeAbertura::porta()).expect("2ª");
    assert!(
        (abertura(&c, segunda).posicao - 1300.0).abs() < 1e-6,
        "{}",
        abertura(&c, segunda).posicao
    );
}

#[test]
fn sem_folga_no_trecho_recusa_sem_mudar_nada() {
    let mut c = casa(
        &[(pt(0.0, 0.0), pt(2000.0, 0.0), LadoReferencia::Centro, E)],
        2700.0,
    );
    let base = c.paredes[0];
    inserir_direto(&mut c, porta_em(base, 300.0, 800.0));
    inserir_direto(&mut c, porta_em(base, 1100.0, 800.0));
    let antes = c.projeto.clone();
    let erro =
        inserir(&mut c, pt(1000.0, 0.0), &ModeloDeAbertura::porta()).expect_err("sem espaço");
    assert_eq!(erro, "Não há espaço livre nesse trecho da parede.");
    assert!(c.projeto == antes, "recusa deixa o projeto idêntico");
}

#[test]
fn porta_que_nao_cabe_no_trecho_diz_quanto_sobra() {
    let mut c = casa(
        &[(pt(0.0, 0.0), pt(700.0, 0.0), LadoReferencia::Centro, E)],
        2700.0,
    );
    let antes = c.projeto.clone();
    let erro = inserir(&mut c, pt(350.0, 0.0), &ModeloDeAbertura::porta()).expect_err("não cabe");
    assert_eq!(
        erro,
        "Uma porta de 800 mm não cabe nesse trecho, que tem 700 mm livres."
    );
    assert!(c.projeto == antes);
}

#[test]
fn abertura_que_passa_do_topo_da_parede_recusa() {
    let mut c = casa(&centro(4000.0, 3000.0), 2100.0);
    let antes = c.projeto.clone();
    let erro = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::janela()).expect_err("topo");
    assert_eq!(
        erro,
        "A abertura (peitoril 1000 + altura 1200 = 2200 mm) passa do topo da parede (2100 mm)."
    );
    assert!(c.projeto == antes);
}

#[test]
fn medida_fora_do_limite_recusa() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let mut modelo = ModeloDeAbertura::porta();
    modelo.largura = 40.0;
    let erro = inserir(&mut c, pt(2000.0, 0.0), &modelo).expect_err("largura");
    assert_eq!(
        erro,
        "A largura da abertura precisa estar entre 50 e 10000 mm."
    );
}

#[test]
fn toque_longe_de_parede_recusa() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let erro = inserir(&mut c, pt(2000.0, 1500.0), &ModeloDeAbertura::porta()).expect_err("longe");
    assert_eq!(erro, "Toque sobre uma parede.");
}

#[test]
fn parede_girada_30_graus_recebe_a_porta_centrada_no_toque() {
    let (s, co) = 30.0_f64.to_radians().sin_cos();
    let fim = pt(4000.0 * co, 4000.0 * s);
    let mut c = casa(&[(pt(0.0, 0.0), fim, LadoReferencia::Centro, E)], 2700.0);
    // Toque 40 mm para o lado de dentro (esquerdo), sobre o ponto a 2000 mm do início.
    let sobre = pt(2000.0 * co - 40.0 * s, 2000.0 * s + 40.0 * co);
    let id = inserir(&mut c, sobre, &ModeloDeAbertura::porta()).expect("porta");
    assert!(
        (abertura(&c, id).posicao - 1600.0).abs() < 1.0,
        "{}",
        abertura(&c, id).posicao
    );
    let parede = c
        .projeto
        .paredes()
        .obter(c.paredes[0])
        .expect("parede")
        .clone();
    assert_eq!(
        folha_esta_do_lado_esquerdo(&c, id),
        toque_do_lado_esquerdo(&parede, sobre)
    );
}

#[test]
fn posicao_arredondada_para_o_milimetro() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.4, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    // Centrada em 2000,4: início em 1600,4, arredondado a 1600.
    assert!((abertura(&c, id).posicao - 1600.0).abs() < 1e-9);
}

// ---------------------------------------------------------------------------------------------
// Alterar, virar porta, item sob o toque.
// ---------------------------------------------------------------------------------------------

#[test]
fn alterar_mantem_o_centro_da_abertura() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(1400.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    assert!((abertura(&c, id).posicao - 1000.0).abs() < 1e-9);
    let mut maior = ModeloDeAbertura::porta();
    maior.largura = 1000.0;
    itens::alterar_abertura(&mut c.projeto, id, &maior).expect("alterar");
    let ab = abertura(&c, id);
    assert!((ab.largura - 1000.0).abs() < 1e-9);
    assert!(
        (ab.posicao + ab.largura / 2.0 - 1400.0).abs() < 1e-9,
        "centro"
    );
}

#[test]
fn virar_porta_duas_vezes_volta_igual() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 60.0), &ModeloDeAbertura::porta()).expect("porta");
    let original = abertura(&c, id).sentido;
    itens::virar_porta(&mut c.projeto, id, true, false).expect("vira dobradiça");
    assert_ne!(abertura(&c, id).sentido, original);
    itens::virar_porta(&mut c.projeto, id, true, false).expect("vira dobradiça de novo");
    assert_eq!(abertura(&c, id).sentido, original);
    itens::virar_porta(&mut c.projeto, id, false, true).expect("vira lado");
    itens::virar_porta(&mut c.projeto, id, false, true).expect("vira lado de novo");
    assert_eq!(abertura(&c, id).sentido, original);
}

#[test]
fn virar_janela_recusa() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::janela()).expect("janela");
    let antes = c.projeto.clone();
    assert!(itens::virar_porta(&mut c.projeto, id, true, true).is_err());
    assert!(c.projeto == antes);
}

#[test]
fn item_em_prefere_a_abertura_e_cai_na_parede_fora_dela() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    assert_eq!(
        itens::item_em(&c.projeto, c.nivel, pt(2000.0, 0.0), 50.0),
        Some(Item::Abertura(id))
    );
    assert_eq!(
        itens::item_em(&c.projeto, c.nivel, pt(500.0, 0.0), 50.0),
        Some(Item::Parede(c.paredes[0]))
    );
    assert_eq!(
        itens::item_em(&c.projeto, c.nivel, pt(2000.0, 900.0), 50.0),
        None
    );
}

// ---------------------------------------------------------------------------------------------
// Apagar: divisória, parede externa, piso, ponto e móvel, vista de elevação, desfazer.
// ---------------------------------------------------------------------------------------------

/// Retângulo 4000 × 3000 com uma divisória em x = 1500. Salas: esquerda (75–1425) e direita (1575–3925).
fn com_divisoria() -> Casa {
    let mut paredes = centro(4000.0, 3000.0);
    paredes.push((
        pt(1500.0, 0.0),
        pt(1500.0, 3000.0),
        LadoReferencia::Centro,
        E,
    ));
    casa(&paredes, 2700.0)
}

#[test]
fn apagar_divisoria_junta_os_comodos_no_maior() {
    let mut c = com_divisoria();
    assert_eq!(c.projeto.comodos().len(), 2);
    let direita = comodo_com_ponto(&c, 2500.0, 1500.0);
    let esquerda = comodo_com_ponto(&c, 800.0, 1500.0);
    let divisoria = c.paredes[4];

    // Travas: na parede externa da direita (fica) e na face da divisória (sai com ela).
    c.projeto
        .transacao("travas", |tx| {
            tx.alterar(direita, |cm| {
                cm.medidas_travadas = vec![
                    modelo::MedidaTravada {
                        de: pt(3925.0, 75.0),
                        ate: pt(3925.0, 2925.0),
                    },
                    modelo::MedidaTravada {
                        de: pt(1575.0, 75.0),
                        ate: pt(1575.0, 2925.0),
                    },
                ];
            })?;
            tx.alterar(esquerda, |cm| {
                cm.medidas_travadas = vec![modelo::MedidaTravada {
                    de: pt(1425.0, 75.0),
                    ate: pt(1425.0, 2925.0),
                }];
            })?;
            Ok(())
        })
        .expect("travas");

    let junto = itens::vai_junto(&c.projeto, Item::Parede(divisoria));
    let nome_da_esquerda = c
        .projeto
        .comodos()
        .obter(esquerda)
        .expect("esquerda")
        .nome
        .clone();
    assert_eq!(junto.saem, vec![nome_da_esquerda], "sai só o menor");

    let (apagado, _) = apagar_conferido(&mut c.projeto, Item::Parede(divisoria)).expect("apagar");
    assert!(apagado.avisos.is_empty());
    assert_eq!(
        c.projeto.comodos().len(),
        1,
        "um cômodo só depois de juntar"
    );
    let (_, unico) = c.projeto.comodos().iter().next().expect("cômodo");
    assert_eq!(
        unico.nome,
        c.projeto.comodos().obter(direita).expect("direita").nome,
        "nome do maior"
    );
    assert!(
        (unico.area() - 3850.0 * 2850.0).abs() < 1.0,
        "área {}",
        unico.area()
    );
    assert_eq!(
        unico.medidas_travadas,
        vec![modelo::MedidaTravada {
            de: pt(3925.0, 75.0),
            ate: pt(3925.0, 2925.0)
        }],
        "fica só a trava que ainda é aresta"
    );
}

#[test]
fn divisoria_com_piso_em_um_dos_comodos_nao_muda_o_grupo() {
    let mut c = com_divisoria();
    let esquerda = comodo_com_ponto(&c, 800.0, 1500.0);
    let nome_da_esquerda = c
        .projeto
        .comodos()
        .obter(esquerda)
        .expect("esquerda")
        .nome
        .clone();
    c.projeto
        .transacao("piso", |tx| {
            tx.inserir(Piso {
                comodo: esquerda,
                acabamento: "Porcelanato".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("piso");
    let antes_comodos = c.projeto.comodos().clone();
    let divisoria = c.paredes[4];
    let (apagado, _) = apagar_conferido(&mut c.projeto, Item::Parede(divisoria)).expect("apagar");
    assert_eq!(
        apagado.avisos,
        vec![format!(
            "O cômodo \"{nome_da_esquerda}\" tem piso, forro ou ponto e ficou como estava. Confira o contorno dele."
        )]
    );
    assert!(
        c.projeto.comodos() == &antes_comodos,
        "nenhum cômodo do grupo muda"
    );
    assert!(!c.projeto.paredes().contem(divisoria), "a parede sai");
}

#[test]
fn apagar_parede_externa_remove_o_comodo_que_abriu() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    assert_eq!(c.projeto.comodos().len(), 1);
    let nome = c
        .projeto
        .comodos()
        .iter()
        .next()
        .expect("cômodo")
        .1
        .nome
        .clone();
    let topo = c.paredes[2];
    let junto = itens::vai_junto(&c.projeto, Item::Parede(topo));
    assert_eq!(junto.saem, vec![nome]);
    let (apagado, _) = apagar_conferido(&mut c.projeto, Item::Parede(topo)).expect("apagar");
    assert!(apagado.avisos.is_empty());
    assert!(c.projeto.comodos().is_empty(), "cômodo sem contorno sai");
}

#[test]
fn comodo_com_piso_fica_como_estava_com_aviso() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let (comodo, nome) = {
        let (id, cm) = c.projeto.comodos().iter().next().expect("cômodo");
        (id, cm.nome.clone())
    };
    c.projeto
        .transacao("piso", |tx| {
            tx.inserir(Piso {
                comodo,
                acabamento: "Porcelanato".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("piso");
    let antes_comodos = c.projeto.comodos().clone();
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(c.paredes[2])).expect("apagar");
    assert_eq!(
        apagado.avisos,
        vec![format!(
            "O cômodo \"{nome}\" tem piso, forro ou ponto e ficou como estava. Confira o contorno dele."
        )]
    );
    assert!(c.projeto.comodos() == &antes_comodos, "o cômodo não muda");
}

#[test]
fn ponto_na_parede_sai_com_ela_e_movel_encostado_fica_solto() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let topo = c.paredes[2];
    c.projeto
        .transacao("ponto e móvel", |tx| {
            tx.inserir(Ponto {
                tipo: modelo::TipoDePonto::TomadaMedia,
                apoio: ApoioDoPonto::Parede {
                    parede: topo,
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
            });
            tx.inserir_movel(Movel {
                ambiente: c.ambiente,
                nome: "Armário".into(),
                posicao: Transformacao::translacao(2000.0, 2800.0, 0.0),
                receita: None,
                ajustes: vec![],
                encostado_em: Some(topo),
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            Ok(())
        })
        .expect("ponto e móvel");
    let junto = itens::vai_junto(&c.projeto, Item::Parede(topo));
    assert_eq!((junto.pontos, junto.moveis), (1, 1));
    let (_, movel) = {
        let (id, m) = c.projeto.moveis().iter().next().expect("móvel");
        (id, m.clone())
    };
    apagar_conferido(&mut c.projeto, Item::Parede(topo)).expect("apagar");
    assert!(c.projeto.pontos().is_empty(), "o ponto da parede sai");
    let depois = c.projeto.moveis().iter().next().expect("móvel continua").1;
    assert_eq!(depois.encostado_em, None);
    assert_eq!(depois.nome, movel.nome);
}

#[test]
fn vista_de_elevacao_da_parede_e_contada_e_fica() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let topo = c.paredes[2];
    let escala = EscalaDaVista::nova(50).expect("escala");
    c.projeto
        .transacao("vista", |tx| {
            tx.inserir(DefinicaoDeVista::nova(
                "Elevação do topo",
                escala,
                TipoDaVista::Elevacao {
                    parede: topo,
                    olhando_para: DirecaoCardeal::Norte,
                },
            ));
            Ok(())
        })
        .expect("vista");
    assert_eq!(itens::vai_junto(&c.projeto, Item::Parede(topo)).vistas, 1);
    apagar_conferido(&mut c.projeto, Item::Parede(topo)).expect("apagar");
    assert_eq!(c.projeto.vistas().len(), 1, "a vista não é apagada");
}

#[test]
fn apagar_abertura_so_a_remove() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    let paredes_antes = c.projeto.paredes().len();
    let (apagado, _) = apagar_conferido(&mut c.projeto, Item::Abertura(id)).expect("apagar");
    assert!(apagado.avisos.is_empty());
    assert!(!c.projeto.aberturas().contem(id));
    assert_eq!(c.projeto.paredes().len(), paredes_antes);
}

#[test]
fn desfazer_devolve_o_projeto_identico_em_todas_as_acoes() {
    // Inserir, alterar, virar, apagar abertura e apagar parede com cômodos: cada uma desfeita.
    let mut c = com_divisoria();
    let mut historico = Historico::novo(100);

    let antes = c.projeto.clone();
    let (id, reg) = itens::inserir_abertura(
        &mut c.projeto,
        c.nivel,
        pt(2000.0, 0.0),
        200.0,
        &ModeloDeAbertura::porta(),
        LadoPorta::Esquerda,
        Fase::Existente,
    )
    .expect("inserir");
    historico.registrar(reg);
    historico
        .desfazer(&mut c.projeto)
        .expect("desfazer inserir");
    assert!(c.projeto == antes, "inserir");

    let (id2, reg) = itens::inserir_abertura(
        &mut c.projeto,
        c.nivel,
        pt(2000.0, 0.0),
        200.0,
        &ModeloDeAbertura::porta(),
        LadoPorta::Esquerda,
        Fase::Existente,
    )
    .expect("inserir de novo");
    historico.registrar(reg);
    let antes_alterar = c.projeto.clone();
    let reg =
        itens::alterar_abertura(&mut c.projeto, id2, &ModeloDeAbertura::vao()).expect("alterar");
    historico.registrar(reg);
    historico
        .desfazer(&mut c.projeto)
        .expect("desfazer alterar");
    assert!(c.projeto == antes_alterar, "alterar");

    let reg = itens::virar_porta(&mut c.projeto, id2, true, true).expect("virar");
    historico.registrar(reg);
    historico.desfazer(&mut c.projeto).expect("desfazer virar");
    assert!(c.projeto == antes_alterar, "virar");

    let antes_abertura = c.projeto.clone();
    let (_, reg) = apagar_conferido(&mut c.projeto, Item::Abertura(id2)).expect("apagar abertura");
    historico.registrar(reg);
    historico
        .desfazer(&mut c.projeto)
        .expect("desfazer apagar abertura");
    assert!(c.projeto == antes_abertura, "apagar abertura");
    let _ = id;

    let antes_parede = c.projeto.clone();
    let (_, reg) =
        apagar_conferido(&mut c.projeto, Item::Parede(c.paredes[4])).expect("apagar parede");
    historico.registrar(reg);
    historico
        .desfazer(&mut c.projeto)
        .expect("desfazer apagar parede");
    assert!(c.projeto == antes_parede, "apagar parede com divisória");
}

// ---------------------------------------------------------------------------------------------
// Obras de verdade (exemplos do desktop): inserir porta e apagar parede não mexem no resto.
// ---------------------------------------------------------------------------------------------

fn abrir_exemplo(nome: &str) -> Projeto {
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join(nome);
    arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
        .unwrap_or_else(|e| panic!("abrir {nome}: {e}"))
        .projeto
}

/// Nível de um projeto de exemplo. Os exemplos do desktop não têm nível (as paredes valem para o
/// nível mais baixo, que não existe). O croqui cria um "Térreo" para isso: a mesma coisa aqui.
fn nivel_do_exemplo(projeto: &mut Projeto) -> Id<Nivel> {
    if let Some(n) = projeto.vista().nivel_mais_baixo() {
        return n;
    }
    let nivel = Id::novo();
    projeto
        .transacao("Térreo de teste", |tx| {
            tx.inserir_com_id(
                nivel,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )
        })
        .expect("nível de teste");
    nivel
}

#[test]
fn exemplos_da_obra_inserir_porta_e_apagar_parede_nao_mexem_no_resto() {
    for nome in ["obra-sem-moveis.axarq", "obra-com-moveis.axarq"] {
        let mut projeto = abrir_exemplo(nome);
        // A parede mais comprida recebe a porta no meio; outra parede (a mais curta) é apagada.
        let (maior_id, maior) = projeto
            .paredes()
            .iter()
            .max_by(|a, b| {
                let ca = (a.1.fim.x - a.1.inicio.x).hypot(a.1.fim.y - a.1.inicio.y);
                let cb = (b.1.fim.x - b.1.inicio.x).hypot(b.1.fim.y - b.1.inicio.y);
                ca.total_cmp(&cb)
            })
            .map(|(id, p)| (id, p.clone()))
            .expect("parede");
        let nivel = nivel_do_exemplo(&mut projeto);
        let meio = pt(
            (maior.inicio.x + maior.fim.x) / 2.0,
            (maior.inicio.y + maior.fim.y) / 2.0,
        );
        let antes = projeto.clone();
        let (porta, _) = itens::inserir_abertura(
            &mut projeto,
            nivel,
            meio,
            100.0,
            &ModeloDeAbertura::porta(),
            LadoPorta::Esquerda,
            Fase::Existente,
        )
        .unwrap_or_else(|e| panic!("{nome}: porta: {e}"));
        assert_eq!(projeto.aberturas().len(), antes.aberturas().len() + 1);
        assert_eq!(
            projeto.aberturas().obter(porta).expect("porta").parede,
            maior_id
        );
        assert!(
            projeto.moveis() == antes.moveis(),
            "{nome}: móveis iguais depois de inserir"
        );
        assert!(
            projeto.pontos() == antes.pontos(),
            "{nome}: pontos iguais depois de inserir"
        );

        let (alvo, _) = projeto
            .paredes()
            .iter()
            .filter(|(id, _)| *id != maior_id)
            .min_by(|a, b| {
                let ca = (a.1.fim.x - a.1.inicio.x).hypot(a.1.fim.y - a.1.inicio.y);
                let cb = (b.1.fim.x - b.1.inicio.x).hypot(b.1.fim.y - b.1.inicio.y);
                ca.total_cmp(&cb)
            })
            .map(|(id, p)| (id, p.clone()))
            .expect("outra parede");
        let antes_apagar = projeto.clone();
        apagar_conferido(&mut projeto, Item::Parede(alvo))
            .unwrap_or_else(|e| panic!("{nome}: apagar: {e}"));
        assert!(!projeto.paredes().contem(alvo));
        for (id, p) in antes_apagar.paredes().iter() {
            if id != alvo {
                assert!(
                    projeto.paredes().obter(id) == Some(p),
                    "{nome}: parede {id:?} mudou"
                );
            }
        }
        assert!(
            projeto
                .moveis()
                .iter()
                .zip(antes_apagar.moveis().iter())
                .all(|((_, a), (_, b))| {
                    a.nome == b.nome
                        && a.posicao == b.posicao
                        && (a.encostado_em == b.encostado_em || a.encostado_em == Some(alvo))
                }),
            "{nome}: móveis só mudam se estavam na parede apagada"
        );
        assert!(projeto.pontos().len() <= antes_apagar.pontos().len());
    }
}

// ---------------------------------------------------------------------------------------------
// Correções da rodada 1 (correcoes-pr4b.md).
// ---------------------------------------------------------------------------------------------

fn rot(p: PontoPlanta, graus: f64) -> PontoPlanta {
    let (s, c) = graus.to_radians().sin_cos();
    pt(p.x * c - p.y * s, p.x * s + p.y * c)
}

fn janela_de_teste(parede: Id<Parede>, posicao: f64, largura: f64, altura: f64) -> Abertura {
    Abertura {
        parede,
        tipo: TipoAbertura::Janela,
        posicao,
        largura,
        altura,
        peitoril: 1000.0,
        sentido: None,
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn comodo_por_nome(c: &Casa, nome: &str) -> Id<Comodo> {
    c.projeto
        .comodos()
        .iter()
        .find(|(_, cm)| cm.nome == nome)
        .map(|(id, _)| id)
        .expect("cômodo pelo nome")
}

fn renomear(c: &mut Casa, id: Id<Comodo>, nome: &str) {
    c.projeto
        .transacao("nome", |tx| {
            tx.alterar(id, |cm| cm.nome = nome.to_owned())?;
            Ok(())
        })
        .expect("renomear");
}

// (3) Margem no T pela face da parede, e a partir da ponta real da própria divisória.

#[test]
fn margem_no_t_pela_face_de_parede_esquerdo_a_30_graus() {
    for graus in [0.0_f64, 30.0] {
        let mut c = casa(
            &[
                (
                    rot(pt(0.0, 0.0), graus),
                    rot(pt(4000.0, 0.0), graus),
                    LadoReferencia::Esquerdo,
                    E,
                ),
                (
                    rot(pt(2000.0, -150.5), graus),
                    rot(pt(2000.0, -2000.0), graus),
                    LadoReferencia::Centro,
                    E,
                ),
            ],
            2700.0,
        );
        let id = inserir(
            &mut c,
            rot(pt(1900.0, 0.0), graus),
            &ModeloDeAbertura::porta(),
        )
        .expect("porta");
        let ab = abertura(&c, id);
        assert!(
            ab.posicao + ab.largura <= 1925.0 + 1e-6,
            "{graus}°: a porta termina em {}",
            ab.posicao + ab.largura
        );
    }
}

#[test]
fn margem_da_divisoria_mede_da_ponta_real_que_comeca_na_face() {
    // Divisória Centro de 900 que começa em y = −75, na face oposta da parede de baixo: os 150 mm
    // são o corpo inteiro da parede, da face oposta à próxima (y = 75). Sobram 750 e a porta de 800
    // não cabe.
    for graus in [0.0_f64, 30.0] {
        let mut c = casa(
            &[
                (
                    rot(pt(0.0, 0.0), graus),
                    rot(pt(4000.0, 0.0), graus),
                    LadoReferencia::Centro,
                    E,
                ),
                (
                    rot(pt(2000.0, -75.0), graus),
                    rot(pt(2000.0, 825.0), graus),
                    LadoReferencia::Centro,
                    E,
                ),
            ],
            2700.0,
        );
        let antes = c.projeto.clone();
        let erro = inserir(
            &mut c,
            rot(pt(2000.0, 400.0), graus),
            &ModeloDeAbertura::porta(),
        )
        .expect_err("não cabe na divisória");
        assert_eq!(
            erro, "Uma porta de 800 mm não cabe nesse trecho, que tem 750 mm livres.",
            "{graus}°"
        );
        assert!(c.projeto == antes, "recusa deixa o projeto idêntico");

        // Divisória que começa na face próxima (y = 75): os 900 mm estão livres, e a porta de 850
        // cabe. Nada da parede de baixo entra no espaço útil.
        let mut c = casa(
            &[
                (
                    rot(pt(0.0, 0.0), graus),
                    rot(pt(4000.0, 0.0), graus),
                    LadoReferencia::Centro,
                    E,
                ),
                (
                    rot(pt(2000.0, 75.0), graus),
                    rot(pt(2000.0, 975.0), graus),
                    LadoReferencia::Centro,
                    E,
                ),
            ],
            2700.0,
        );
        let mut porta_850 = ModeloDeAbertura::porta();
        porta_850.largura = 850.0;
        let id = inserir(&mut c, rot(pt(2000.0, 500.0), graus), &porta_850).unwrap_or_else(|e| {
            panic!("{graus}°: porta de 850 na divisória que começa na face: {e}")
        });
        let ab = abertura(&c, id);
        assert!(
            ab.posicao >= -1e-6 && ab.posicao + ab.largura <= 900.0 + 1e-6,
            "{graus}°: posição {} com largura {}",
            ab.posicao,
            ab.largura
        );
    }
}

// (4) Alterar só altura ou peitoril não move nem recusa.

#[test]
fn alterar_so_altura_nao_move_nem_recusa_a_abertura() {
    let mut c = casa(
        &[
            (pt(0.0, 0.0), pt(1300.0, 0.0), LadoReferencia::Centro, E),
            (pt(0.0, 0.0), pt(0.0, 3000.0), LadoReferencia::Centro, E),
            (
                pt(1300.0, 0.0),
                pt(1300.0, 3000.0),
                LadoReferencia::Centro,
                E,
            ),
        ],
        2700.0,
    );
    let base = c.paredes[0];
    // Janela de 1200 em parede de 1300 entre cantos Centro: não cabe com as margens, mas a largura
    // não mudou, então a posição fica.
    let id = inserir_direto(&mut c, janela_de_teste(base, 50.0, 1200.0, 1200.0));
    let mut mais_alta = ModeloDeAbertura::janela();
    mais_alta.altura = 1500.0;
    itens::alterar_abertura(&mut c.projeto, id, &mais_alta).expect("alterar só a altura");
    let ab = abertura(&c, id);
    assert!((ab.posicao - 50.0).abs() < 1e-9, "posição {}", ab.posicao);
    assert!((ab.altura - 1500.0).abs() < 1e-9);

    // Topo continua valendo: 1000 + 1800 passa de 2700.
    let mut alta_demais = ModeloDeAbertura::janela();
    alta_demais.altura = 1800.0;
    let erro = itens::alterar_abertura(&mut c.projeto, id, &alta_demais).expect_err("topo");
    assert_eq!(
        erro,
        "A abertura (peitoril 1000 + altura 1800 = 2800 mm) passa do topo da parede (2700 mm)."
    );

    // Porta a 30 mm do canto (inserida direto): mudar só a altura não a empurra para o centro.
    let mut c2 = casa(&centro(4000.0, 3000.0), 2700.0);
    let base2 = c2.paredes[0];
    let porta = inserir_direto(&mut c2, porta_em(base2, 30.0, 800.0));
    let mut outra_altura = ModeloDeAbertura::porta();
    outra_altura.altura = 2200.0;
    itens::alterar_abertura(&mut c2.projeto, porta, &outra_altura).expect("altura");
    assert!((abertura(&c2, porta).posicao - 30.0).abs() < 1e-9);
}

// (5) Sentido: tipo igual mantém; vira porta usa o padrão; sai de porta, some; virar sem sentido.

#[test]
fn sentido_da_porta_segue_o_tipo_na_alteracao() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let base = c.paredes[0];
    // Porta sem sentido (projeto antigo): mesma tipo, continua sem sentido.
    let sem = inserir_direto(&mut c, porta_em(base, 1000.0, 800.0));
    let mut maior = ModeloDeAbertura::porta();
    maior.largura = 900.0;
    itens::alterar_abertura(&mut c.projeto, sem, &maior).expect("alterar porta sem sentido");
    assert_eq!(abertura(&c, sem).sentido, None);

    // Porta com sentido não padrão: mesmo tipo mantém; vira vão sai; de vão volta a porta, padrão.
    let mut com = porta_em(base, 2500.0, 800.0);
    com.sentido = Some(SentidoAbertura {
        dobradica: LadoPorta::Direita,
        abre_para_referencia: false,
    });
    let com = inserir_direto(&mut c, com);
    itens::alterar_abertura(&mut c.projeto, com, &maior).expect("mesmo tipo");
    assert_eq!(
        abertura(&c, com).sentido,
        Some(SentidoAbertura {
            dobradica: LadoPorta::Direita,
            abre_para_referencia: false,
        })
    );
    itens::alterar_abertura(&mut c.projeto, com, &ModeloDeAbertura::vao()).expect("vira vão");
    assert_eq!(abertura(&c, com).sentido, None);
    itens::alterar_abertura(&mut c.projeto, com, &ModeloDeAbertura::porta()).expect("vira porta");
    assert_eq!(
        abertura(&c, com).sentido,
        Some(SentidoAbertura {
            dobradica: LadoPorta::Esquerda,
            abre_para_referencia: true,
        })
    );
}

#[test]
fn virar_porta_sem_sentido_parte_do_padrao() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let base = c.paredes[0];
    let sem = inserir_direto(&mut c, porta_em(base, 1000.0, 800.0));
    itens::virar_porta(&mut c.projeto, sem, true, false).expect("vira dobradiça");
    assert_eq!(
        abertura(&c, sem).sentido,
        Some(SentidoAbertura {
            dobradica: LadoPorta::Direita,
            abre_para_referencia: true,
        })
    );
}

// (6) "A DEFINIR": a planta não tira marca. A marca sai na vista da parede, quando tudo foi conferido.

#[test]
fn alterar_na_planta_nao_tira_marca() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let base = c.paredes[0];
    let ((marca_altura, marca_peitoril, outra), _) = c
        .projeto
        .transacao("marcas", |tx| {
            let mut nova = |nome: &str| {
                tx.inserir(Etiqueta {
                    nome: nome.into(),
                    cor: [0, 0, 0],
                    visivel: true,
                })
            };
            Ok((
                nova(ETIQUETA_A_DEFINIR_ALTURA),
                nova(ETIQUETA_A_DEFINIR_PEITORIL),
                nova("Obra"),
            ))
        })
        .expect("marcas");
    let id = inserir_direto(
        &mut c,
        Abertura {
            etiquetas: vec![marca_altura, marca_peitoril, outra],
            ..janela_de_teste(base, 1000.0, 1200.0, 1200.0)
        },
    );
    let mut so_altura = ModeloDeAbertura::janela();
    so_altura.altura = 1300.0;
    itens::alterar_abertura(&mut c.projeto, id, &so_altura).expect("altura");
    // Mudar só a altura na planta não tira nenhuma das marcas, nem a da altura.
    assert_eq!(
        abertura(&c, id).etiquetas,
        vec![marca_altura, marca_peitoril, outra]
    );
}

// (7) "A DEFINIR" ao criar: a altura nasce marcada; a janela leva também a do peitoril.

/// Nomes das etiquetas da abertura, na ordem em que ela as leva.
fn nomes_da_abertura(c: &Casa, id: Id<Abertura>) -> Vec<String> {
    abertura(c, id)
        .etiquetas
        .iter()
        .map(|e| {
            c.projeto
                .etiquetas()
                .obter(*e)
                .expect("etiqueta")
                .nome
                .clone()
        })
        .collect()
}

/// Id da primeira etiqueta de mesmo nome que o projeto tem.
fn id_da_etiqueta(c: &Casa, nome: &str) -> Id<Etiqueta> {
    c.projeto
        .etiquetas()
        .iter()
        .find(|(_, e)| e.nome == nome)
        .map(|(id, _)| id)
        .expect("etiqueta do nome")
}

#[test]
fn porta_pelo_toque_nasce_com_a_marca_da_altura() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    assert_eq!(nomes_da_abertura(&c, id), vec![ETIQUETA_A_DEFINIR_ALTURA]);
    let nova = c
        .projeto
        .etiquetas()
        .obter(abertura(&c, id).etiquetas[0])
        .expect("etiqueta");
    assert_eq!(nova.cor, [230, 126, 34]);
    assert!(!nova.visivel);
}

#[test]
fn janela_pelo_toque_leva_altura_e_peitoril_nessa_ordem() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::janela()).expect("janela");
    assert_eq!(
        nomes_da_abertura(&c, id),
        vec![ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL]
    );
}

#[test]
fn vao_pelo_toque_leva_so_a_marca_da_altura() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::vao()).expect("vão");
    assert_eq!(nomes_da_abertura(&c, id), vec![ETIQUETA_A_DEFINIR_ALTURA]);
}

#[test]
fn duas_portas_e_uma_janela_usam_uma_marca_de_altura_e_uma_de_peitoril() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let porta_1 = inserir(&mut c, pt(500.0, 0.0), &ModeloDeAbertura::porta()).expect("porta 1");
    let porta_2 = inserir(&mut c, pt(3000.0, 0.0), &ModeloDeAbertura::porta()).expect("porta 2");
    let janela = inserir(&mut c, pt(2000.0, 3000.0), &ModeloDeAbertura::janela()).expect("janela");
    let altura = id_da_etiqueta(&c, ETIQUETA_A_DEFINIR_ALTURA);
    let peitoril = id_da_etiqueta(&c, ETIQUETA_A_DEFINIR_PEITORIL);
    assert_eq!(
        c.projeto
            .etiquetas()
            .iter()
            .filter(|(_, e)| e.nome == ETIQUETA_A_DEFINIR_ALTURA)
            .count(),
        1,
        "uma etiqueta de altura no projeto"
    );
    assert_eq!(
        c.projeto
            .etiquetas()
            .iter()
            .filter(|(_, e)| e.nome == ETIQUETA_A_DEFINIR_PEITORIL)
            .count(),
        1,
        "uma etiqueta de peitoril no projeto"
    );
    assert_eq!(abertura(&c, porta_1).etiquetas, vec![altura]);
    assert_eq!(abertura(&c, porta_2).etiquetas, vec![altura]);
    assert_eq!(abertura(&c, janela).etiquetas, vec![altura, peitoril]);
}

#[test]
fn etiqueta_de_altura_que_ja_existe_no_projeto_e_usada_sem_mudar() {
    // Vem de um DWG, com outra cor. Com visibilidade falsa ou verdadeira, a regra é a mesma.
    for visivel in [false, true] {
        let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
        let existente = c
            .projeto
            .transacao("etiqueta do DWG", |tx| {
                Ok(tx.inserir(Etiqueta {
                    nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                    cor: [1, 2, 3],
                    visivel,
                }))
            })
            .expect("etiqueta")
            .0;
        let total = c.projeto.etiquetas().iter().count();
        let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
        assert_eq!(
            abertura(&c, id).etiquetas,
            vec![existente],
            "visivel {visivel}"
        );
        assert_eq!(
            c.projeto.etiquetas().iter().count(),
            total,
            "nenhuma etiqueta nova (visivel {visivel})"
        );
        let e = c.projeto.etiquetas().obter(existente).expect("etiqueta");
        assert_eq!(e.cor, [1, 2, 3], "a cor não muda (visivel {visivel})");
        assert_eq!(e.visivel, visivel, "a visibilidade não muda");
    }
}

#[test]
fn desfazer_a_primeira_porta_tira_a_etiqueta_e_refazer_volta() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let mut historico = Historico::novo(100);
    let antes = c.projeto.clone();
    let (_, reg) = itens::inserir_abertura(
        &mut c.projeto,
        c.nivel,
        pt(2000.0, 0.0),
        200.0,
        &ModeloDeAbertura::porta(),
        LadoPorta::Esquerda,
        Fase::Existente,
    )
    .expect("porta");
    historico.registrar(reg);
    let depois = c.projeto.clone();
    historico.desfazer(&mut c.projeto).expect("desfazer");
    assert!(c.projeto == antes, "desfazer: projeto idêntico ao de antes");
    assert_eq!(
        c.projeto.etiquetas().iter().count(),
        0,
        "sem etiqueta sobrando"
    );
    historico.refazer(&mut c.projeto).expect("refazer");
    assert!(
        c.projeto == depois,
        "refazer: projeto idêntico ao de depois"
    );
}

#[test]
fn inserir_recusada_nao_cria_etiqueta() {
    let mut c = casa(
        &[(pt(0.0, 0.0), pt(700.0, 0.0), LadoReferencia::Centro, E)],
        2700.0,
    );
    let antes = c.projeto.clone();
    inserir(&mut c, pt(350.0, 0.0), &ModeloDeAbertura::porta()).expect_err("não cabe");
    assert!(c.projeto == antes, "recusa deixa o projeto idêntico");
}

// (8) "A DEFINIR" na planta: não tira marca; o tipo que deixa de ser janela tira a do peitoril.

#[test]
fn alterar_janela_com_altura_e_peitoril_novos_mantem_as_duas_marcas() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::janela()).expect("janela");
    let mut novo = ModeloDeAbertura::janela();
    novo.altura = 1500.0;
    novo.peitoril = 900.0;
    itens::alterar_abertura(&mut c.projeto, id, &novo).expect("alterar");
    assert_eq!(
        nomes_da_abertura(&c, id),
        vec![ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL]
    );
}

#[test]
fn janela_que_vira_porta_perde_so_a_marca_do_peitoril() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::janela()).expect("janela");
    let largura = abertura(&c, id).largura;
    let porta = ModeloDeAbertura {
        largura,
        ..ModeloDeAbertura::porta()
    };
    itens::alterar_abertura(&mut c.projeto, id, &porta).expect("vira porta");
    assert_eq!(abertura(&c, id).tipo, TipoAbertura::Porta);
    assert_eq!(nomes_da_abertura(&c, id), vec![ETIQUETA_A_DEFINIR_ALTURA]);
}

#[test]
fn virar_porta_mantem_a_marca_da_altura() {
    let mut c = casa(&centro(4000.0, 3000.0), 2700.0);
    let id = inserir(&mut c, pt(2000.0, 0.0), &ModeloDeAbertura::porta()).expect("porta");
    itens::virar_porta(&mut c.projeto, id, true, false).expect("vira");
    assert_eq!(nomes_da_abertura(&c, id), vec![ETIQUETA_A_DEFINIR_ALTURA]);
}

// (1) Apagar parede do térreo não mexe no cômodo de cima com a mesma planta.

#[test]
fn apagar_parede_do_terreo_nao_mexe_no_comodo_de_cima() {
    for mesmo_ambiente in [false, true] {
        let mut projeto = Projeto::novo("teste");
        let terreo = Id::novo();
        let superior = Id::novo();
        let amb_terreo = Id::novo();
        let amb_superior = Id::novo();
        let planta = [
            (pt(0.0, 0.0), pt(4000.0, 0.0)),
            (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
            (pt(4000.0, 3000.0), pt(0.0, 3000.0)),
            (pt(0.0, 3000.0), pt(0.0, 0.0)),
            (pt(1500.0, 0.0), pt(1500.0, 3000.0)),
        ];
        projeto
            .transacao("dois níveis", |tx| {
                tx.inserir_com_id(
                    terreo,
                    Nivel {
                        nome: "Térreo".into(),
                        elevacao: 0.0,
                        pe_direito: 2700.0,
                        ordem: 0,
                        etiquetas: vec![],
                    },
                )?;
                tx.inserir_com_id(
                    superior,
                    Nivel {
                        nome: "Superior".into(),
                        elevacao: 2800.0,
                        pe_direito: 2700.0,
                        ordem: 1,
                        etiquetas: vec![],
                    },
                )?;
                for (id, nome, nivel) in [
                    (amb_terreo, "Sala", terreo),
                    (amb_superior, "Sala de cima", superior),
                ] {
                    if id == amb_superior && mesmo_ambiente {
                        continue;
                    }
                    tx.inserir_com_id(
                        id,
                        Ambiente {
                            nome: nome.into(),
                            pe_direito: 2700.0,
                            ordem: 0,
                            nivel: Some(nivel),
                            etiquetas: vec![],
                            codigo: 0,
                        },
                    )?;
                }
                for (a, b) in planta {
                    tx.inserir(Parede {
                        ambiente: amb_terreo,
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
                for (a, b) in planta {
                    let (ambiente, nivel) = if mesmo_ambiente {
                        (amb_terreo, Some(superior))
                    } else {
                        (amb_superior, None)
                    };
                    tx.inserir(Parede {
                        ambiente,
                        nivel,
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
            .expect("planta");
        let contornos = projeto.detectar_contornos_de_ambiente(amb_terreo);
        assert_eq!(contornos.len(), 2, "dois cômodos no térreo");
        let mut de_cima = Vec::new();
        projeto
            .transacao("cômodos", |tx| {
                for (i, contorno) in contornos.iter().enumerate() {
                    tx.inserir(Comodo {
                        nome: format!("Térreo {}", i + 1),
                        nivel: terreo,
                        ambiente: Some(amb_terreo),
                        contorno: contorno.clone(),
                        pe_direito: None,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    });
                    de_cima.push(tx.inserir(Comodo {
                        nome: format!("Cima {}", i + 1),
                        nivel: superior,
                        ambiente: Some(if mesmo_ambiente {
                            amb_terreo
                        } else {
                            amb_superior
                        }),
                        contorno: contorno.clone(),
                        pe_direito: None,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    }));
                }
                Ok(())
            })
            .expect("cômodos");
        let antes = projeto.clone();
        let paredes_terreo: Vec<Id<Parede>> = projeto
            .paredes()
            .iter()
            .filter(|(_, p)| p.ambiente == amb_terreo && p.nivel.is_none())
            .map(|(id, _)| id)
            .collect();
        let divisoria = paredes_terreo[4];
        let topo = paredes_terreo[2];
        let mut c = Casa {
            projeto,
            nivel: terreo,
            ambiente: amb_terreo,
            paredes: paredes_terreo.clone(),
        };
        apagar_conferido(&mut c.projeto, Item::Parede(divisoria)).expect("divisória");
        for id in &de_cima {
            assert!(
                c.projeto.comodos().obter(*id) == antes.comodos().obter(*id),
                "mesmo ambiente = {mesmo_ambiente}: cômodo de cima mudou depois da divisória"
            );
        }
        apagar_conferido(&mut c.projeto, Item::Parede(topo)).expect("parede externa");
        for id in &de_cima {
            assert!(
                c.projeto.comodos().obter(*id) == antes.comodos().obter(*id),
                "mesmo ambiente = {mesmo_ambiente}: cômodo de cima mudou depois da externa"
            );
        }
    }
}

// (2) Cômodo que cresceria por cima de outro fica como estava, com aviso. Cenário da rodada 2:
// A 4000 | B 2000 com piso próprio | C 3000, em fila. O piso de B segura a junção dos dois lados.

#[test]
fn a_4000_b_2000_com_piso_c_3000_b_nao_sai_e_avisa() {
    let mut paredes = caixa(0.0, 0.0, 9000.0, 3000.0);
    paredes.push((
        pt(4000.0, 0.0),
        pt(4000.0, 3000.0),
        LadoReferencia::Centro,
        E,
    ));
    paredes.push((
        pt(6000.0, 0.0),
        pt(6000.0, 3000.0),
        LadoReferencia::Centro,
        E,
    ));
    let mut c = casa(&paredes, 2700.0);
    let id_a = comodo_mais_justo(&c, 2000.0, 1500.0);
    renomear(&mut c, id_a, "Sala A");
    let id_b = comodo_mais_justo(&c, 5000.0, 1500.0);
    renomear(&mut c, id_b, "Sala B");
    let id_c = comodo_mais_justo(&c, 7500.0, 1500.0);
    renomear(&mut c, id_c, "Sala C");
    c.projeto
        .transacao("piso de B", |tx| {
            tx.inserir(Piso {
                comodo: id_b,
                acabamento: "Porcelanato".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("piso de B");
    let antes = c.projeto.clone();
    let divisoria_ab = c.paredes[4];
    let junto = itens::vai_junto(&c.projeto, Item::Parede(divisoria_ab));
    let mut nomes = junto.ficam.clone();
    nomes.sort();
    assert_eq!(nomes, vec!["Sala A".to_owned(), "Sala B".to_owned()]);
    assert!(
        junto.saem.is_empty() && junto.crescem.is_empty(),
        "com piso, nada muda"
    );
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(divisoria_ab)).expect("apagar A|B");
    assert_eq!(
        apagado.avisos,
        vec!["O cômodo \"Sala B\" tem piso, forro ou ponto e ficou como estava. Confira o contorno dele."
            .to_owned()]
    );
    for nome in ["Sala A", "Sala B", "Sala C"] {
        let id = comodo_por_nome(&c, nome);
        assert!(
            c.projeto.comodos().obter(id) == antes.comodos().obter(id),
            "{nome} não muda"
        );
    }
    // Depois, B|C: a parede de A|B já saiu (a junção foi recusada, não a parede). Sobra C sozinha
    // para crescer até 0–9000, por cima de A, que fica como estava.
    let divisoria_bc = c.paredes[5];
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(divisoria_bc)).expect("apagar B|C");
    assert_eq!(
        apagado.avisos,
        vec!["O cômodo \"Sala C\" ficou como estava, porque já há outro cômodo no lugar. Confira o contorno dele."
            .to_owned()]
    );
    for nome in ["Sala A", "Sala B", "Sala C"] {
        let id = comodo_por_nome(&c, nome);
        assert!(
            c.projeto.comodos().obter(id) == antes.comodos().obter(id),
            "{nome} não muda"
        );
    }
}

// (8a) As travas dos cômodos que se juntam, que ainda são arestas, vão para o que fica, sem repetir.

#[test]
fn travas_dos_comodos_que_se_juntam_vao_para_o_que_fica_sem_repetir() {
    let mut c = com_divisoria();
    let direita = comodo_com_ponto(&c, 2500.0, 1500.0);
    let esquerda = comodo_com_ponto(&c, 800.0, 1500.0);
    let aresta_esquerda = modelo::MedidaTravada {
        de: pt(75.0, 75.0),
        ate: pt(75.0, 2925.0),
    };
    let aresta_direita = modelo::MedidaTravada {
        de: pt(3925.0, 75.0),
        ate: pt(3925.0, 2925.0),
    };
    c.projeto
        .transacao("travas", |tx| {
            // A esquerda tem a aresta de fora e a da divisória (que sai); a direita tem a sua.
            tx.alterar(esquerda, |cm| {
                cm.medidas_travadas = vec![aresta_esquerda, aresta_direita]
            })?;
            tx.alterar(direita, |cm| cm.medidas_travadas = vec![aresta_direita])?;
            Ok(())
        })
        .expect("travas");
    apagar_conferido(&mut c.projeto, Item::Parede(c.paredes[4])).expect("apagar divisória");
    let (_, unico) = c.projeto.comodos().iter().next().expect("um cômodo");
    assert_eq!(
        unico.medidas_travadas.len(),
        2,
        "{:?}",
        unico.medidas_travadas
    );
    assert!(unico.medidas_travadas.contains(&aresta_esquerda));
    assert!(unico.medidas_travadas.contains(&aresta_direita));
}

// (7) Projeto do desktop, sem nível: tocar, inserir, alterar, virar e apagar com um nível provisório.

#[test]
fn exemplos_sem_nivel_tocar_inserir_alterar_virar_e_apagar() {
    for nome in ["obra-sem-moveis.axarq", "obra-com-moveis.axarq"] {
        let mut projeto = abrir_exemplo(nome);
        let nivel_provisorio = Id::novo();
        let (maior_id, maior) = projeto
            .paredes()
            .iter()
            .max_by(|a, b| {
                let ca = (a.1.fim.x - a.1.inicio.x).hypot(a.1.fim.y - a.1.inicio.y);
                let cb = (b.1.fim.x - b.1.inicio.x).hypot(b.1.fim.y - b.1.inicio.y);
                ca.total_cmp(&cb)
            })
            .map(|(id, p)| (id, p.clone()))
            .expect("parede");
        let meio = pt(
            (maior.inicio.x + maior.fim.x) / 2.0,
            (maior.inicio.y + maior.fim.y) / 2.0,
        );
        assert_eq!(
            itens::item_em(&projeto, nivel_provisorio, meio, 50.0),
            Some(Item::Parede(maior_id)),
            "{nome}: toque"
        );
        let (porta, _) = itens::inserir_abertura(
            &mut projeto,
            nivel_provisorio,
            meio,
            100.0,
            &ModeloDeAbertura::porta(),
            LadoPorta::Esquerda,
            Fase::Existente,
        )
        .unwrap_or_else(|e| panic!("{nome}: inserir: {e}"));
        assert_eq!(
            itens::item_em(&projeto, nivel_provisorio, meio, 50.0),
            Some(Item::Abertura(porta)),
            "{nome}: a porta fica sob o toque"
        );
        let mut mais_larga = ModeloDeAbertura::porta();
        mais_larga.largura = 700.0;
        itens::alterar_abertura(&mut projeto, porta, &mais_larga)
            .unwrap_or_else(|e| panic!("{nome}: alterar: {e}"));
        itens::virar_porta(&mut projeto, porta, true, true)
            .unwrap_or_else(|e| panic!("{nome}: virar: {e}"));
        apagar_conferido(&mut projeto, Item::Abertura(porta))
            .unwrap_or_else(|e| panic!("{nome}: apagar abertura: {e}"));
        let outra = projeto
            .paredes()
            .iter()
            .find(|(id, _)| *id != maior_id)
            .map(|(id, _)| id)
            .expect("outra parede");
        apagar_conferido(&mut projeto, Item::Parede(outra))
            .unwrap_or_else(|e| panic!("{nome}: apagar parede: {e}"));
    }
}

// ---------------------------------------------------------------------------------------------
// Correções 2 (correcoes2-pr4b.md): D1 (menor área entre os contornos novos), D2 (cômodo solto
// dentro de um que sai não impede a junção), T3 (duas paredes no mesmo eixo, de 100 e 200).
// ---------------------------------------------------------------------------------------------

/// Retângulo de paredes Centro entre (x0, y0) e (x1, y1).
fn caixa(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> Vec<(PontoPlanta, PontoPlanta, LadoReferencia, f64)> {
    vec![
        (pt(x0, y0), pt(x1, y0), LadoReferencia::Centro, E),
        (pt(x1, y0), pt(x1, y1), LadoReferencia::Centro, E),
        (pt(x1, y1), pt(x0, y1), LadoReferencia::Centro, E),
        (pt(x0, y1), pt(x0, y0), LadoReferencia::Centro, E),
    ]
}

/// (min x, max x, min y, max y) do contorno.
fn caixa_do(contorno: &[PontoPlanta]) -> (f64, f64, f64, f64) {
    contorno.iter().fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(a0, a1, b0, b1), p| (a0.min(p.x), a1.max(p.x), b0.min(p.y), b1.max(p.y)),
    )
}

/// Caixa igual até 1 mm em cada lado.
fn mesma_caixa(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3]
        .iter()
        .all(|d| d.abs() < 1.0)
}

/// O cômodo de menor caixa que contém o ponto (o bloco dentro da sala, e não a sala).
fn comodo_mais_justo(c: &Casa, x: f64, y: f64) -> Id<Comodo> {
    let area_da_caixa = |cm: &Comodo| {
        let (a0, a1, b0, b1) = caixa_do(&cm.contorno);
        (a1 - a0) * (b1 - b0)
    };
    c.projeto
        .comodos()
        .iter()
        .filter(|(_, cm)| {
            let (a0, a1, b0, b1) = caixa_do(&cm.contorno);
            x > a0 && x < a1 && y > b0 && y < b1
        })
        .min_by(|a, b| area_da_caixa(a.1).total_cmp(&area_da_caixa(b.1)))
        .map(|(id, _)| id)
        .expect("cômodo que contém o ponto")
}

/// Sala 8000 × 6000 com um bloco solto no meio (x 3000–5000, y 2000–4000), fechado por paredes.
/// Com `dividido`, uma divisória em x = 4000 parte o bloco em P (esquerda) e Q (direita). As
/// paredes são: 0–3 a sala, 4–7 o bloco, 8 a divisória.
fn sala_com_bloco(dividido: bool) -> Casa {
    let mut paredes = caixa(0.0, 0.0, 8000.0, 6000.0);
    paredes.extend(caixa(3000.0, 2000.0, 5000.0, 4000.0));
    if dividido {
        paredes.push((
            pt(4000.0, 2000.0),
            pt(4000.0, 4000.0),
            LadoReferencia::Centro,
            E,
        ));
    }
    casa(&paredes, 2700.0)
}

// (D1a) Apagar P|Q junta os dois no tamanho do bloco; a sala não muda e não há aviso.

#[test]
fn bloco_dividido_apagar_a_divisoria_junta_p_e_q_no_tamanho_do_bloco() {
    let mut c = sala_com_bloco(true);
    let sala = comodo_mais_justo(&c, 1000.0, 1000.0);
    let p = comodo_mais_justo(&c, 3500.0, 3000.0);
    let q = comodo_mais_justo(&c, 4500.0, 3000.0);
    assert_eq!(c.projeto.comodos().len(), 3, "sala, P e Q");
    let caixa_p = caixa_do(&c.projeto.comodos().obter(p).expect("P").contorno);
    let caixa_q = caixa_do(&c.projeto.comodos().obter(q).expect("Q").contorno);
    let esperada = (caixa_p.0, caixa_q.1, caixa_p.2, caixa_p.3);
    let antes = c.projeto.clone();
    let divisoria = c.paredes[8];
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(divisoria)).expect("apagar P|Q");
    assert!(apagado.avisos.is_empty(), "{:?}", apagado.avisos);
    assert!(
        c.projeto.comodos().obter(sala) == antes.comodos().obter(sala),
        "a sala não muda"
    );
    assert_eq!(c.projeto.comodos().len(), 2, "sala e um cômodo do bloco");
    let bloco = comodo_mais_justo(&c, 4000.0, 3000.0);
    let depois = caixa_do(&c.projeto.comodos().obter(bloco).expect("bloco").contorno);
    assert!(
        mesma_caixa(depois, esperada),
        "bloco {depois:?}, esperado {esperada:?}"
    );
}

// (D1b) Um cômodo só no bloco: apagar uma parede externa dele remove o cômodo; a sala fica igual.

#[test]
fn bloco_com_um_comodo_apagar_parede_externa_remove_o_comodo_do_bloco() {
    let mut c = sala_com_bloco(false);
    let sala = comodo_mais_justo(&c, 1000.0, 1000.0);
    let bloco = comodo_mais_justo(&c, 4000.0, 3000.0);
    assert_eq!(c.projeto.comodos().len(), 2, "sala e bloco");
    let antes = c.projeto.clone();
    let externa = c.paredes[4];
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(externa)).expect("apagar parede externa");
    assert!(apagado.avisos.is_empty(), "{:?}", apagado.avisos);
    assert!(
        c.projeto.comodos().obter(bloco).is_none(),
        "o cômodo do bloco sai"
    );
    assert!(
        c.projeto.comodos().obter(sala) == antes.comodos().obter(sala),
        "a sala fica igual"
    );
    assert_eq!(c.projeto.comodos().len(), 1, "só a sala");
}

// (D1c) Como (D1a), mas a sala sem cômodo: P não cresce até a sala.

#[test]
fn bloco_dividido_sem_comodo_da_sala_p_nao_cresce_ate_a_sala() {
    let mut c = sala_com_bloco(true);
    let sala = comodo_mais_justo(&c, 1000.0, 1000.0);
    let p = comodo_mais_justo(&c, 3500.0, 3000.0);
    let q = comodo_mais_justo(&c, 4500.0, 3000.0);
    let caixa_p = caixa_do(&c.projeto.comodos().obter(p).expect("P").contorno);
    let caixa_q = caixa_do(&c.projeto.comodos().obter(q).expect("Q").contorno);
    let esperada = (caixa_p.0, caixa_q.1, caixa_p.2, caixa_p.3);
    c.projeto
        .transacao("sala sem cômodo", |tx| tx.remover(sala).map(|_| ()))
        .expect("remover o cômodo da sala");
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(c.paredes[8])).expect("apagar P|Q");
    assert!(apagado.avisos.is_empty(), "{:?}", apagado.avisos);
    assert_eq!(c.projeto.comodos().len(), 1, "P e Q viram um");
    let (_, unico) = c.projeto.comodos().iter().next().expect("cômodo");
    assert!(
        mesma_caixa(caixa_do(&unico.contorno), esperada),
        "P cresceu até {:?}, esperado {esperada:?}",
        caixa_do(&unico.contorno)
    );
}

// (D2) Lavabo solto dentro de um cômodo que sai não impede a junção, e continua igual.

#[test]
fn lavabo_solto_dentro_de_comodo_que_sai_nao_impede_a_juncao() {
    // X 4000 × 6000 e Y 5000 × 6000, lado a lado; um lavabo solto 1500 × 1500 dentro de X.
    let mut paredes = caixa(0.0, 0.0, 9000.0, 6000.0);
    paredes.push((
        pt(4000.0, 0.0),
        pt(4000.0, 6000.0),
        LadoReferencia::Centro,
        E,
    ));
    let mut c = casa(&paredes, 2700.0);
    let x = comodo_mais_justo(&c, 3500.0, 3000.0);
    let y = comodo_mais_justo(&c, 6000.0, 3000.0);
    let lavabo = c
        .projeto
        .transacao("lavabo solto", |tx| {
            Ok(tx.inserir(Comodo {
                nome: "Lavabo".into(),
                nivel: c.nivel,
                ambiente: Some(c.ambiente),
                contorno: vec![
                    pt(1000.0, 1000.0),
                    pt(2500.0, 1000.0),
                    pt(2500.0, 2500.0),
                    pt(1000.0, 2500.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            }))
        })
        .expect("lavabo")
        .0;
    let antes = c.projeto.clone();
    let (apagado, _) =
        apagar_conferido(&mut c.projeto, Item::Parede(c.paredes[4])).expect("apagar X|Y");
    assert!(apagado.avisos.is_empty(), "{:?}", apagado.avisos);
    assert!(c.projeto.comodos().obter(x).is_none(), "X sai junto");
    assert!(
        mesma_caixa(
            caixa_do(&c.projeto.comodos().obter(y).expect("Y").contorno),
            // Faces internas das paredes de 150 (Centro): 75 mm de cada lado do eixo.
            (75.0, 8925.0, 75.0, 5925.0)
        ),
        "Y junta X e Y"
    );
    assert!(
        c.projeto.comodos().obter(lavabo) == antes.comodos().obter(lavabo),
        "o lavabo continua igual"
    );
}

// (T3) Duas paredes no mesmo eixo, de 100 e 200, ambas Centro: apagar a que define a face atual
// refaz o cômodo com o contorno novo; não o remove.

#[test]
fn duas_paredes_no_mesmo_eixo_de_100_e_200_apagar_a_da_face_refaz_o_comodo() {
    let mut paredes = caixa(0.0, 0.0, 4000.0, 3000.0);
    paredes.push((
        pt(4000.0, 3000.0),
        pt(0.0, 3000.0),
        LadoReferencia::Centro,
        200.0,
    ));
    paredes.push((
        pt(4000.0, 3000.0),
        pt(0.0, 3000.0),
        LadoReferencia::Centro,
        100.0,
    ));
    let mut c = casa(&paredes, 2700.0);
    let sala = comodo_mais_justo(&c, 2000.0, 1500.0);
    // O contorno para na face da de 100 (y = 2950), não na da de 200: é a de 100 que define a face.
    let da_face = c.paredes[5];
    assert_eq!(
        c.projeto
            .paredes()
            .obter(da_face)
            .expect("parede")
            .espessura,
        100.0
    );
    let (apagado, _) = apagar_conferido(&mut c.projeto, Item::Parede(da_face)).expect("apagar");
    assert!(apagado.avisos.is_empty(), "{:?}", apagado.avisos);
    let refeito = c
        .projeto
        .comodos()
        .obter(sala)
        .expect("o cômodo é refeito, não removido");
    let novo = c.projeto.detectar_contornos_de_ambiente(c.ambiente);
    assert_eq!(novo.len(), 1, "um contorno depois");
    assert!(
        mesma_caixa(caixa_do(&refeito.contorno), caixa_do(&novo[0])),
        "cômodo com contorno {:?}, esperado {:?}",
        caixa_do(&refeito.contorno),
        caixa_do(&novo[0])
    );
    // Não se afirma aqui se o contorno encolhe: com duas paredes coincidentes, a detecção escolhe a
    // face de uma delas por ordem de Id, e a face antes varia entre execuções (ver o relatório).
}
