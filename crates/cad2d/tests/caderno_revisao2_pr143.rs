//! Caderno, 2ª revisão do PR 143 (D7, parte 2): um bloco de testes por achado (S1 a S5). Cada
//! achado tem teste que falha antes da correção e passa depois. As sondas do revisor
//! (`sonda_pr143b.rs`) viraram testes aqui.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, gerar};
use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, gerar_corte};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, ETIQUETA_A_DEFINIR_ALTURA,
    ETIQUETA_A_DEFINIR_PE_DIREITO, ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase, Forma2D, Id,
    IdQualquer, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta, Projeto, TipoAbertura,
    TipoDaVista, TipoDePonto,
};

const TOL: f64 = 1e-6;

fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64), altura: f64) -> Parede {
    Parede {
        ambiente: amb,
        nivel: None,
        inicio: PontoPlanta::novo(a.0, a.1),
        fim: PontoPlanta::novo(b.0, b.1),
        espessura: 150.0,
        altura,
        lado_referencia: LadoReferencia::Centro,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

fn etiqueta(nome: &str) -> Etiqueta {
    Etiqueta {
        nome: nome.to_owned(),
        cor: [230, 126, 34],
        visivel: false,
    }
}

/// Uma cota vertical de uma vista: a linha no `x` do desenho, de `z0` a `z1` (mm), com a medida e
/// o texto que sai no lugar do número.
#[derive(Debug)]
struct CotaVertical {
    x: f64,
    z0: f64,
    z1: f64,
    medida: f64,
    texto: String,
}

fn verticais(v: &Vista) -> Vec<CotaVertical> {
    let mut out = Vec::new();
    for e in &v.documento.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            let (a, b) = (c.ponto13, c.ponto14);
            if (a.x - b.x).abs() < TOL && (a.y - b.y).abs() > TOL {
                out.push(CotaVertical {
                    x: c.ponto_definicao.x,
                    z0: a.y.min(b.y),
                    z1: a.y.max(b.y),
                    medida: c.medida,
                    texto: c.texto.clone(),
                });
            }
        }
    }
    out.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.z0.total_cmp(&b.z0)));
    out
}

/// Sala 4000 x 3000 com paredes de 2700 e pé-direito do ambiente marcado "A DEFINIR". A janela da
/// parede sul vai de x 1000 a 2200, com peitoril 900 e altura 1100 (verga de 2000 a 2700). As
/// `marcas_da_janela` são etiquetas da janela. Com `forro`, uma laje de topo nessa altura cobre a sala.
fn sala(forro: Option<f64>, marcas_da_janela: &[&str]) -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("Sala");
    let n = p
        .transacao("sala", |tx| {
            let pe = tx.inserir(etiqueta(ETIQUETA_A_DEFINIR_PE_DIREITO));
            let marcas: Vec<Id<Etiqueta>> = marcas_da_janela
                .iter()
                .map(|nome| tx.inserir(etiqueta(nome)))
                .collect();
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![pe],
                codigo: 1,
            });
            let sul = tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0), 2700.0));
            tx.inserir(parede(amb, (4000.0, 0.0), (4000.0, 3000.0), 2700.0));
            tx.inserir(parede(amb, (4000.0, 3000.0), (0.0, 3000.0), 2700.0));
            tx.inserir(parede(amb, (0.0, 3000.0), (0.0, 0.0), 2700.0));
            tx.inserir(Abertura {
                parede: sul,
                tipo: TipoAbertura::Janela,
                posicao: 1000.0,
                largura: 1200.0,
                altura: 1100.0,
                peitoril: 900.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: marcas,
            });
            if let Some(h) = forro {
                tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel: n,
                    ambiente: Some(amb),
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(4000.0, 0.0),
                        PontoPlanta::novo(4000.0, 3000.0),
                        PontoPlanta::novo(0.0, 3000.0),
                    ],
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                });
                tx.inserir(modelo::Laje {
                    nome: "Laje do teto".into(),
                    nivel: n,
                    ambiente: None,
                    material: None,
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(4000.0, 0.0),
                        PontoPlanta::novo(4000.0, 3000.0),
                        PontoPlanta::novo(0.0, 3000.0),
                    ],
                    aberturas: vec![],
                    elevacao_topo: h,
                    espessura: 120.0,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(n)
        })
        .expect("sala")
        .0;
    (p, n)
}

/// O corte de nível da sala em x = 1600: atravessa a janela (x 1000..2200) e o forro.
fn corte_da_sala(p: &Projeto, n: Id<Nivel>) -> Vista {
    gerar_corte(
        p,
        Escopo::Nivel(Some(n)),
        PontoPlanta::novo(1600.0, -1000.0),
        PontoPlanta::novo(1600.0, 4000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
}

// ---------------------------------------------------------------------------------------
// S1 (IMPORTANTE): peitoril e verga de abertura marcada "A DEFINIR" saem como "A DEFINIR" no
// corte (e na tela, que usa o mesmo `gerar_corte`), como a elevação. Nunca o número do perfil.
// ---------------------------------------------------------------------------------------

/// O peitoril (0 a 900) de uma janela com a marca de peitoril sai "A DEFINIR", não o número 900.
#[test]
fn s1_peitoril_a_definir_sai_como_a_definir_no_corte() {
    let (p, n) = sala(None, &[ETIQUETA_A_DEFINIR_PEITORIL]);
    let vs = verticais(&corte_da_sala(&p, n));
    let peitoril: Vec<_> = vs
        .iter()
        .filter(|c| c.z0.abs() < TOL && (c.z1 - 900.0).abs() < TOL)
        .collect();
    assert!(!peitoril.is_empty(), "sem cota de peitoril: {vs:?}");
    assert!(
        peitoril.iter().all(|c| c.texto == "A DEFINIR"),
        "peitoril do perfil sai com número no corte: {peitoril:?}"
    );
}

/// A verga (2000 a 2700) de uma janela com a marca de altura sai "A DEFINIR".
#[test]
fn s1_verga_a_definir_sai_como_a_definir_no_corte() {
    let (p, n) = sala(None, &[ETIQUETA_A_DEFINIR_ALTURA]);
    let vs = verticais(&corte_da_sala(&p, n));
    let verga: Vec<_> = vs
        .iter()
        .filter(|c| (c.z0 - 2000.0).abs() < TOL && (c.z1 - 2700.0).abs() < TOL)
        .collect();
    assert!(!verga.is_empty(), "sem cota de verga: {vs:?}");
    assert!(
        verga.iter().all(|c| c.texto == "A DEFINIR"),
        "verga do perfil sai com número no corte: {verga:?}"
    );
}

/// Controle: sem marca, o peitoril e a verga saem com o número (medida 900 e 700), não com o texto.
#[test]
fn s1_controle_sem_marca_peitoril_e_verga_saem_com_o_numero() {
    let (p, n) = sala(None, &[]);
    let vs = verticais(&corte_da_sala(&p, n));
    let peitoril = vs
        .iter()
        .find(|c| c.z0.abs() < TOL && (c.z1 - 900.0).abs() < TOL)
        .expect("cota de peitoril");
    let verga = vs
        .iter()
        .find(|c| (c.z0 - 2000.0).abs() < TOL && (c.z1 - 2700.0).abs() < TOL)
        .expect("cota de verga");
    assert_eq!(peitoril.texto, "", "peitoril sem marca leva o número");
    assert!((peitoril.medida - 900.0).abs() < 0.5, "{peitoril:?}");
    assert_eq!(verga.texto, "", "verga sem marca leva o número");
    assert!((verga.medida - 700.0).abs() < 0.5, "{verga:?}");
}

// ---------------------------------------------------------------------------------------
// S2 (MENOR): a deduplicação de cotas verticais iguais (R6) nunca descarta um "A DEFINIR". Se
// qualquer das cotas iguais tem a marca, a que fica leva a marca.
// ---------------------------------------------------------------------------------------

/// Controle: sem laje, o pé-direito "A DEFINIR" (0 a 2700) sai no corte.
#[test]
fn s2_controle_sem_laje_pe_direito_a_definir_aparece() {
    let (p, n) = sala(None, &[]);
    let vs = verticais(&corte_da_sala(&p, n));
    // A pilha da esquerda (x < 0) é a do pé-direito total; a do nível fica à direita.
    let pe: Vec<_> = vs
        .iter()
        .filter(|c| c.x < 0.0 && c.z0.abs() < TOL && (c.z1 - 2700.0).abs() < TOL)
        .collect();
    assert!(
        pe.iter().any(|c| c.texto == "A DEFINIR"),
        "pé-direito A DEFINIR sem laje: {vs:?}"
    );
}

/// Uma laje de topo 2700 (o mesmo intervalo 0 a 2700 do pé-direito) vem antes na pilha. A
/// deduplicação fica com a cota da laje, e o "A DEFINIR" do pé-direito tem de sobreviver nela.
#[test]
fn s2_laje_no_topo_nao_engole_o_a_definir_do_pe_direito() {
    let (p, n) = sala(Some(2700.0), &[]);
    let vs = verticais(&corte_da_sala(&p, n));
    // Só a pilha da esquerda (x < 0): a cota do nível, à direita, tem o mesmo intervalo por outro motivo.
    let no_intervalo: Vec<_> = vs
        .iter()
        .filter(|c| c.x < 0.0 && c.z0.abs() < TOL && (c.z1 - 2700.0).abs() < TOL)
        .collect();
    assert_eq!(
        no_intervalo.len(),
        1,
        "o intervalo 0 a 2700 sai uma vez só: {vs:?}"
    );
    assert_eq!(
        no_intervalo[0].texto, "A DEFINIR",
        "a cota que ficou perdeu o A DEFINIR do pé-direito: {vs:?}"
    );
}

// ---------------------------------------------------------------------------------------
// S3 (MENOR): o teste de lado do cômodo nas elevações usa a mesma tolerância da aresta (meia
// espessura + 20 mm). Se mesmo assim uma parede do cômodo molhado não gera elevação, sai aviso, que
// chega ao caderno.
// ---------------------------------------------------------------------------------------

/// Casa com quatro paredes de 150 mm no eixo de (0,0) a (4000,3000), e um cômodo molhado
/// "Cozinha" cujo contorno fica a `recuo` mm do eixo de cada parede (dentro da face, na faixa que a
/// aresta aceita: meia espessura + 20 mm). `contorno` pode trocar o contorno do cômodo.
fn casa_com_comodo_molhado(contorno: Vec<PontoPlanta>, nome: &str) -> Projeto {
    let mut p = Projeto::novo("Cozinha");
    p.transacao("casa", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Casa".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0), 2800.0));
        tx.inserir(parede(amb, (4000.0, 0.0), (4000.0, 3000.0), 2800.0));
        tx.inserir(parede(amb, (4000.0, 3000.0), (0.0, 3000.0), 2800.0));
        tx.inserir(parede(amb, (0.0, 3000.0), (0.0, 0.0), 2800.0));
        tx.inserir(Comodo {
            nome: nome.into(),
            nivel: n,
            ambiente: Some(amb),
            contorno,
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        Ok(())
    })
    .expect("casa");
    p
}

fn contorno_a_recuo(recuo: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(recuo, recuo),
        PontoPlanta::novo(4000.0 - recuo, recuo),
        PontoPlanta::novo(4000.0 - recuo, 3000.0 - recuo),
        PontoPlanta::novo(recuo, 3000.0 - recuo),
    ]
}

/// Avisos do caderno que falam de elevação de parede.
fn avisos_de_elevacao(plano: &cad2d::caderno::PlanoDoCaderno) -> Vec<&String> {
    plano
        .avisos
        .iter()
        .filter(|a| {
            let minusculas = a.to_lowercase();
            minusculas.contains("elevação") && minusculas.contains("parede")
        })
        .collect()
}

/// O contorno do cômodo a 75, 84, 86 e 90 mm do eixo (dentro da faixa que a aresta aceita): as
/// quatro paredes saem em elevação, sem aviso. Antes, de 86 mm para cima o teste de lado (meia + 10
/// = 85) caía fora do contorno e nenhuma elevação saía, em silêncio.
#[test]
fn s3_contorno_na_faixa_da_aresta_gera_as_quatro_elevacoes() {
    for recuo in [75.0, 84.0, 86.0, 90.0] {
        let p = casa_com_comodo_molhado(contorno_a_recuo(recuo), "Cozinha");
        let plano = gerar(&p, &OpcoesDoCaderno::default());
        let elevacoes = plano
            .vistas
            .iter()
            .filter(|v| matches!(v.definicao.tipo, TipoDaVista::Elevacao { .. }))
            .count();
        assert_eq!(elevacoes, 4, "recuo {recuo} mm: elevações {elevacoes}");
        assert!(
            avisos_de_elevacao(&plano).is_empty(),
            "recuo {recuo} mm: aviso sem motivo: {:?}",
            plano.avisos
        );
    }
}

/// Na borda exata da tolerância (contorno a 95 mm = meia + 20), o ponto do teste de lado cai sobre
/// o contorno e pode não sair elevação. Então cada parede tem de sair em elevação ou ter aviso: a
/// soma dá as 4 paredes, e nenhuma some em silêncio.
#[test]
fn s3_contorno_na_borda_da_tolerancia_nao_some_sem_aviso() {
    let p = casa_com_comodo_molhado(contorno_a_recuo(95.0), "Cozinha");
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let elevacoes = plano
        .vistas
        .iter()
        .filter(|v| matches!(v.definicao.tipo, TipoDaVista::Elevacao { .. }))
        .count();
    let avisos = avisos_de_elevacao(&plano).len();
    assert_eq!(
        elevacoes + avisos,
        4,
        "elevações {elevacoes} e avisos {avisos}: uma parede sumiu sem aviso: {:?}",
        plano.avisos
    );
}

/// Um cômodo molhado cujo contorno cola na parede por dentro, mas só 7 mm de largura: nenhum dos
/// dois lados do eixo fica dentro dele a meia + 20 mm. A aresta casa com a parede, então ela é do
/// cômodo, e a elevação não pode sumir sem aviso.
#[test]
fn s3_parede_do_comodo_sem_lado_que_cabe_vira_aviso() {
    let mut p = Projeto::novo("Faixa");
    p.transacao("faixa", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Casa".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0), 2800.0));
        tx.inserir(Comodo {
            nome: "Banheiro".into(),
            nivel: n,
            ambiente: Some(amb),
            contorno: vec![
                PontoPlanta::novo(0.0, 85.0),
                PontoPlanta::novo(4000.0, 85.0),
                PontoPlanta::novo(4000.0, 92.0),
                PontoPlanta::novo(0.0, 92.0),
            ],
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        Ok(())
    })
    .expect("faixa");
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let elevacoes = plano
        .vistas
        .iter()
        .filter(|v| matches!(v.definicao.tipo, TipoDaVista::Elevacao { .. }))
        .count();
    assert_eq!(elevacoes, 0, "a faixa não tem lado: nenhuma elevação");
    assert_eq!(
        avisos_de_elevacao(&plano).len(),
        1,
        "a parede do cômodo sem elevação tem de avisar: {:?}",
        plano.avisos
    );
}

// ---------------------------------------------------------------------------------------
// S4 (MENOR): a pendência de ponto apoiado no piso cita a prancha real ("Força - <nível>" (a tomada baixa do teste) quando
// existe; senão a planta do nível), inclusive a pendência de altura do ponto.
// ---------------------------------------------------------------------------------------

/// A casa completa com um ponto apoiado no piso, no centro do primeiro cômodo, sem altura. Devolve o
/// projeto, o id do ponto e o nome do nível do cômodo.
fn casa_com_ponto_no_piso() -> (Projeto, Id<Ponto>, String) {
    let casa = casa_d7::montar_casa_d7_completa();
    let mut p = casa.projeto.clone();
    let (comodo, centro, nivel) = {
        let (id, c) = p.comodos().iter().next().expect("um cômodo");
        let k = c.contorno.len() as f64;
        let x = c.contorno.iter().map(|q| q.x).sum::<f64>() / k;
        let y = c.contorno.iter().map(|q| q.y).sum::<f64>() / k;
        (id, PontoPlanta::novo(x, y), c.nivel)
    };
    let nome = p.obter(nivel).expect("nível do cômodo").nome.clone();
    let ponto = p
        .transacao("ponto no piso", |tx| {
            Ok(tx.inserir(Ponto {
                tipo: TipoDePonto::TomadaBaixa,
                apoio: ApoioDoPonto::Piso {
                    comodo,
                    ponto: centro,
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: "ralo".into(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("ponto")
        .0;
    (p, ponto, nome)
}

/// A pendência de altura do ponto no piso cita "Força - <nível>" (a tomada baixa, na folha de força do
/// nível), a prancha em que o ponto aparece (E3: antes era "Pontos - <nível>").
/// Antes, o piso não tinha braço no `match` do nível, e a pendência citava "Planta Baixa", que a casa
/// com níveis não tem.
#[test]
fn s4_pendencia_de_altura_do_ponto_no_piso_cita_os_pontos_do_nivel() {
    let (p, ponto, nivel) = casa_com_ponto_no_piso();
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let altura: Vec<_> = plano
        .pendencias
        .iter()
        .filter(|pd| pd.campo == "altura" && pd.objeto == Some(IdQualquer::de(ponto)))
        .collect();
    assert_eq!(altura.len(), 1, "uma pendência de altura: {altura:?}");
    assert_eq!(altura[0].prancha, format!("Força - {nivel}"), "{altura:?}");
}

/// Toda prancha citada nas pendências do ponto no piso é uma prancha que o plano tem.
#[test]
fn s4_pendencias_do_ponto_no_piso_citam_pranchas_do_plano() {
    let (p, ponto, _) = casa_com_ponto_no_piso();
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let nomes: Vec<&str> = plano.pranchas.iter().map(|x| x.nome.as_str()).collect();
    let do_ponto: Vec<_> = plano
        .pendencias
        .iter()
        .filter(|pd| pd.objeto == Some(IdQualquer::de(ponto)))
        .collect();
    assert!(!do_ponto.is_empty(), "o ponto tem pendência de altura");
    for pd in do_ponto {
        for trecho in pd.prancha.split(", ") {
            assert!(
                nomes.contains(&trecho),
                "{} cita {trecho}, que o plano não tem: {nomes:?}",
                pd.campo
            );
        }
    }
}
