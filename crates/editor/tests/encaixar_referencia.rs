//! Testes do encaixe da referência do arquiteto na obra (B2a2-a), pela sessão: clicar no modelo e no
//! lugar dele na obra, confirmar, desfazer. A malha vem de um cubo de 300 mm em OBJ, inventado.

use editor::PontoDePartida;
use editor::sessao::encaixar::PassoDoEncaixe;
use editor::{
    DadosDaRemessa, Ferramenta, Modificadores, Sessao, TipoProjecao, TipoSnap, VistaPronta,
};
use importador::recursos::SemRecursos;
use modelo::{Ambiente, Id, Nivel, ObjetoMalha, Projeto, Remessa, Vetor3D};
use serde_json::json;

/// Um cubo de 300 mm em OBJ, com a origem no canto de baixo.
const CUBO: &str = "o Cubo\n\
    v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
    v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2026-12-31".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Importa o cubo como remessa do arquiteto, com a vista de cima e a câmera ortogonal.
fn sessao_com_referencia() -> (Sessao, Id<Remessa>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let feito = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto");
    (s, feito.remessa.expect("remessa criada"))
}

fn malha_da_remessa(s: &Sessao, remessa: Id<Remessa>) -> Id<ObjetoMalha> {
    s.projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha")
}

/// Pixel de um ponto da obra (mm, Z para cima) na vista da sessão.
fn pixel(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(p, w, h)
        .expect("ponto visível na câmera");
    (x, y)
}

/// Um clique com a ferramenta de encaixe no ponto (mm).
fn clicar_no(s: &mut Sessao, p: [f64; 3]) {
    let (x, y) = pixel(s, p);
    s.fita_mover(x, y);
    s.clicar_em(0, x, y, Modificadores::default());
}

/// Os cantos do cubo no arquivo que servem de pontos do modelo: o topo, que não se esconde.
const A_NO_ARQUIVO: [f64; 3] = [0.0, 0.0, 300.0];
const B_NO_ARQUIVO: [f64; 3] = [300.0, 0.0, 300.0];

/// Passo inteiro com a conta feita: A no modelo e na obra, B no modelo e na obra.
fn encaixar_dois_pares(s: &mut Sessao, remessa: Id<Remessa>, obra_b: [f64; 3]) {
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(s, A_NO_ARQUIVO);
    clicar_no(s, [600.0, 0.0, 0.0]);
    clicar_no(s, B_NO_ARQUIVO);
    clicar_no(s, obra_b);
}

fn passo(s: &Sessao) -> PassoDoEncaixe {
    s.encaixando().expect("há encaixe em curso").passo
}

#[test]
fn quatro_cliques_a_zero_noventa_e_trinta_e_sete_graus_levam_os_cantos_para_a_obra() {
    // Cada caso: o B na obra, a 300 mm do A (600, 0, 0) e a `giro` graus dele.
    for giro in [0.0_f64, 90.0, 37.0] {
        let (mut s, remessa) = sessao_com_referencia();
        let r = giro.to_radians();
        let obra_b = [600.0 + 300.0 * r.cos(), 300.0 * r.sin(), 0.0];
        encaixar_dois_pares(&mut s, remessa, obra_b);
        assert_eq!(passo(&s), PassoDoEncaixe::Pronto, "giro {giro}");
        let calculado = s.encaixando().unwrap().calculado.expect("calculado");
        // O giro vem dos cliques, então tem o erro do pixel; a exatidão do encaixe é o teste dos cantos.
        assert!(
            (calculado.giro_graus - giro).abs() < 1e-3,
            "giro {giro}: calculado {} graus, sobra {} mm, B da obra {obra_b:?}",
            calculado.giro_graus,
            calculado.residuo_mm
        );
        // O clique cai num pixel: a sobra fica no erro do pixel (poucos micrômetros), não em zero exato.
        assert!(
            calculado.residuo_mm < 0.01,
            "giro {giro}: sobra {} mm",
            calculado.residuo_mm
        );

        s.confirmar_encaixe(false).expect("confirma");
        let encaixe = s
            .projeto()
            .remessas()
            .obter(remessa)
            .unwrap()
            .encaixe
            .unwrap();
        let d = s.projeto().remessas().obter(remessa).unwrap().deslocamento;
        let objeto = s
            .projeto()
            .malhas()
            .obter(malha_da_remessa(&s, remessa))
            .unwrap();
        let posicao = s.projeto().posicao_da_malha_na_obra(objeto);
        for canto in [[0.0, 0.0, 0.0], [300.0, 300.0, 300.0], [0.0, 300.0, 0.0]] {
            let na_obra = posicao.aplicar(canto);
            let no_arquivo = [canto[0] + d.x, canto[1] + d.y, canto[2] + d.z];
            let do_arquivo = encaixe.aplicar(no_arquivo);
            for i in 0..3 {
                assert!(
                    (na_obra[i] - do_arquivo[i]).abs() < 1e-6,
                    "giro {giro}, canto {canto:?}: {na_obra:?} != {do_arquivo:?}"
                );
            }
        }
    }
}

#[test]
fn quatro_cliques_gravam_um_passo_e_desfazer_e_refazer_voltam() {
    let (mut s, remessa) = sessao_com_referencia();
    let antes = s.projeto().remessas().obter(remessa).unwrap().clone();
    encaixar_dois_pares(&mut s, remessa, [600.0 + 300.0, 0.0, 0.0]);
    s.confirmar_encaixe(false).expect("confirma");
    let depois = s.projeto().remessas().obter(remessa).unwrap().clone();
    assert!(depois.travada);
    assert!(depois.encaixe.is_some());

    let nome = s.desfazer().expect("há passo");
    assert_eq!(nome, "Encaixar projeto do arquiteto arquiteto.obj");
    assert_eq!(s.projeto().remessas().obter(remessa).unwrap(), &antes);
    s.refazer().expect("há passo para refazer");
    assert_eq!(s.projeto().remessas().obter(remessa).unwrap(), &depois);
}

#[test]
fn sobra_de_cinco_grava_direto_e_de_cinco_e_um_pede_confirmacao() {
    // Com A na obra em (600, 0, 0), o B do arquivo cai em (900, 0, 0): B da obra em 905,0 dá sobra 5,0 e em 905,1 dá sobra 5,1.
    let (mut s, remessa) = sessao_com_referencia();
    encaixar_dois_pares(&mut s, remessa, [905.0, 0.0, 0.0]);
    s.confirmar_encaixe(false).expect("5,0 grava direto");
    assert!(s.projeto().remessas().obter(remessa).unwrap().travada);

    let (mut s, remessa) = sessao_com_referencia();
    let antes = s.projeto().remessas().obter(remessa).unwrap().clone();
    encaixar_dois_pares(&mut s, remessa, [905.1, 0.0, 0.0]);
    let erro = s
        .confirmar_encaixe(false)
        .expect_err("5,1 pede confirmação");
    assert!(matches!(
        erro,
        editor::sessao::encaixar::ErroDeEncaixar::PrecisaConfirmar { .. }
    ));
    assert_eq!(s.projeto().remessas().obter(remessa).unwrap(), &antes);
    s.confirmar_encaixe(true).expect("aceitando, grava");
    assert!(s.projeto().remessas().obter(remessa).unwrap().travada);
}

#[test]
fn encaixar_de_novo_uma_ja_travada_troca_o_encaixe_em_um_passo() {
    let (mut s, remessa) = sessao_com_referencia();
    encaixar_dois_pares(&mut s, remessa, [900.0, 0.0, 0.0]);
    s.confirmar_encaixe(false).expect("primeiro");
    let primeiro = s.projeto().remessas().obter(remessa).unwrap().encaixe;
    let versao = s.versao_do_projeto();
    s.comecar_a_encaixar(remessa).expect("de novo");
    // A malha já está encaixada: o modelo está onde o encaixe a pôs, e é ali que se clica.
    let agora = s
        .projeto()
        .remessas()
        .obter(remessa)
        .unwrap()
        .encaixe
        .unwrap();
    clicar_no(&mut s, agora.aplicar(A_NO_ARQUIVO));
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.encaixar_pelo_giro(90.0).expect("pelo giro");
    s.confirmar_encaixe(false).expect("segundo");
    assert_ne!(
        s.projeto().remessas().obter(remessa).unwrap().encaixe,
        primeiro
    );
    assert_eq!(s.versao_do_projeto(), versao + 1, "um passo só");
}

#[test]
fn so_ponto_e_giro_grava_com_a_rotacao_pedida() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.encaixar_pelo_giro(90.0).expect("giro");
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);
    s.confirmar_encaixe(false).expect("confirma");
    let encaixe = s
        .projeto()
        .remessas()
        .obter(remessa)
        .unwrap()
        .encaixe
        .unwrap();
    assert_eq!(
        encaixe.rotacao,
        [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
    );
}

#[test]
fn clique_fora_do_modelo_nao_avanca_e_avisa() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    // Longe do cubo: só o piso, que não serve como ponto do modelo.
    clicar_no(&mut s, [2000.0, 2000.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloA);
    assert_eq!(s.mensagem(), "Clique num ponto do modelo do arquiteto.");
}

#[test]
fn esc_sem_pontos_cancela_e_troca_de_ferramenta_tambem() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    s.tecla_esc();
    assert!(s.encaixando().is_none());
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);

    s.comecar_a_encaixar(remessa).expect("começa de novo");
    clicar_no(&mut s, A_NO_ARQUIVO);
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(s.encaixando().is_none());
}

#[test]
fn camera_no_meio_guarda_o_encaixe_e_a_ferramenta_retoma() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    s.definir_ferramenta(Ferramenta::Orbitar);
    let situacao = s.encaixando().expect("continua guardado com a câmera");
    assert!(situacao.parado);
    s.definir_ferramenta(Ferramenta::Encaixar);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraA);
}

#[test]
fn desfazer_no_meio_acaba_o_encaixe_em_curso() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    // O encaixe em curso não é passo do histórico: o desfazer desfaz a importação, e o encaixe acaba.
    let nome = s.desfazer().expect("há passo");
    assert_eq!(nome, "Importar projeto do arquiteto arquiteto.obj");
    assert!(s.encaixando().is_none());
}

#[test]
fn a_ferramenta_de_encaixe_nao_apaga_a_malha() {
    let (mut s, remessa) = sessao_com_referencia();
    let malha = malha_da_remessa(&s, remessa);
    s.comecar_a_encaixar(remessa).expect("começa");
    assert!(s.projeto().malhas().obter(malha).is_some());
}

/// Os oito vértices e as doze faces de um cubo de 300 mm, como no `CUBO`, deslocado no espaço.
const VERTICES: [[f64; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [300.0, 0.0, 0.0],
    [300.0, 300.0, 0.0],
    [0.0, 300.0, 0.0],
    [0.0, 0.0, 300.0],
    [300.0, 0.0, 300.0],
    [300.0, 300.0, 300.0],
    [0.0, 300.0, 300.0],
];
const FACES: [[usize; 3]; 12] = [
    [0, 3, 2],
    [0, 2, 1],
    [4, 5, 6],
    [4, 6, 7],
    [0, 1, 5],
    [0, 5, 4],
    [2, 3, 7],
    [2, 7, 6],
    [0, 4, 7],
    [0, 7, 3],
    [1, 2, 6],
    [1, 6, 5],
];

/// Um cubo de 300 mm em OBJ, com a origem em `(dx, dy, dz)` mm (inventado).
fn cubo_deslocado(dx: f64, dy: f64, dz: f64) -> String {
    let mut obj = String::from("o Cubo\n");
    for v in VERTICES {
        obj.push_str(&format!("v {} {} {}\n", v[0] + dx, v[1] + dy, v[2] + dz));
    }
    for f in FACES {
        obj.push_str(&format!("f {} {} {}\n", f[0] + 1, f[1] + 1, f[2] + 1));
    }
    obj
}

/// Importa `obj` como remessa do arquiteto na sessão, com a vista de cima e a câmera ortogonal.
fn importar_com_vista(s: &mut Sessao, obj: &str) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(obj.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let remessa = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada");
    // A vista depois da importação: a câmera enquadra a malha que acabou de entrar.
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    remessa
}

/// Onde a malha da remessa está agora, na obra, para o ponto `arquivo` do arquivo original.
fn no_modelo_atual(s: &Sessao, remessa: Id<Remessa>, arquivo: [f64; 3]) -> [f64; 3] {
    let r = s.projeto().remessas().obter(remessa).expect("remessa");
    let d = r.deslocamento;
    let objeto = s
        .projeto()
        .malhas()
        .obter(r.malha.expect("malha"))
        .expect("objeto da malha");
    s.projeto().posicao_da_malha_na_obra(objeto).aplicar([
        arquivo[0] - d.x,
        arquivo[1] - d.y,
        arquivo[2] - d.z,
    ])
}

/// Um pavimento com nível na cota `cota` e uma sala nele; a remessa cai nessa sala.
fn sessao_no_pavimento(cota: f64) -> Sessao {
    let mut projeto = Projeto::novo("Teste");
    projeto
        .transacao("Pavimento", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: cota,
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("pavimento");
    Sessao::com_projeto(projeto)
}

fn recursos_do_arquivo(s: &Sessao) -> std::collections::BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

#[test]
fn ponto_do_modelo_cai_no_z_absoluto_clicado_a_2800() {
    let mut s = sessao_no_pavimento(2800.0);
    // Uma placa de 800 mm no ambiente elevado: a face de cima fica em z = 2800 na obra.
    s.importar_decoracao(
        &glb_placa(0.8, 0.8, 0.0, [-0.4, -0.4, 0.0]),
        "placa.glb",
        &SemRecursos,
    )
    .expect("placa no ambiente elevado");
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    s.comecar_a_encaixar(remessa).expect("começa");
    let pa = no_modelo_atual(&s, remessa, A_NO_ARQUIVO);
    clicar_no(&mut s, pa);
    // Obra A em cima da placa: o clique cai na face de z = 2800.
    clicar_no(&mut s, [300.0, 0.0, 2800.0]);
    let pb = no_modelo_atual(&s, remessa, B_NO_ARQUIVO);
    clicar_no(&mut s, pb);
    clicar_no(&mut s, [300.0, 300.0, 2800.0]);
    s.confirmar_encaixe(false).expect("confirma");

    let r = s.projeto().remessas().obter(remessa).unwrap();
    let encaixe = r.encaixe.expect("encaixe");
    let d = r.deslocamento;
    let objeto = s.projeto().malhas().obter(r.malha.unwrap()).unwrap();
    let cota = s.projeto().cota_do_ambiente(objeto.ambiente);
    assert!((cota - 2800.0).abs() < 1e-9, "cota do ambiente: {cota}");
    // O ponto A do arquivo cai na obra em z = 2800, a altura absoluta clicada (a menos do pixel).
    let a_na_obra = encaixe.aplicar(A_NO_ARQUIVO);
    assert!(
        (a_na_obra[2] - 2800.0).abs() < 0.01,
        "z de A na obra: {}",
        a_na_obra[2]
    );
    // A malha está nesse ponto de fato, e a posição guardada é relativa ao piso (menos a cota).
    let posicao = s.projeto().posicao_da_malha_na_obra(objeto);
    let local_a = [
        A_NO_ARQUIVO[0] - d.x,
        A_NO_ARQUIVO[1] - d.y,
        A_NO_ARQUIVO[2] - d.z,
    ];
    let na_malha = posicao.aplicar(local_a);
    for i in 0..3 {
        assert!(
            (na_malha[i] - a_na_obra[i]).abs() < 1e-6,
            "eixo {i}: {na_malha:?} != {a_na_obra:?}"
        );
    }
    assert!(
        (objeto.posicao.translacao[2] - (encaixe.translacao[2] - cota)).abs() < 1e-6,
        "posição guardada {} com encaixe {} e cota {cota}",
        objeto.posicao.translacao[2],
        encaixe.translacao[2]
    );
}

/// A caixa da malha na cena da obra (mm): mínimo e máximo.
fn caixa_da_malha(s: &mut Sessao, remessa: Id<Remessa>) -> ([f64; 3], [f64; 3]) {
    let malha = malha_da_remessa(s, remessa);
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, vista3d::ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("malha na cena");
    (o.caixa.min, o.caixa.max)
}

#[test]
fn deslocamento_com_y_e_z_nao_zero_encaixa_nos_tres_eixos() {
    let mut s = Sessao::nova();
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    let d = Vetor3D {
        x: 50_000_000.0,
        y: -700.0,
        z: 300.0,
    };
    // Muda só o deslocamento (o arquivo guardado); a malha na obra não se mexe.
    let (mn, mx) = caixa_da_malha(&mut s, remessa);
    let inversa = {
        let objeto = s
            .projeto()
            .malhas()
            .obter(malha_da_remessa(&s, remessa))
            .expect("objeto da malha");
        s.projeto().posicao_da_malha_na_obra(objeto).inversa()
    };
    s.aplicar_no_projeto(|p| {
        p.transacao("Deslocar a remessa do teste", |tx| {
            tx.alterar(remessa, |r| r.deslocamento = d)?;
            Ok(())
        })
    })
    .expect("muda o deslocamento");
    s.comecar_a_encaixar(remessa).expect("começa");
    // Dois cantos de cima da malha, como estão na obra, e os guardados correspondentes.
    let obra_a = [mn[0], mn[1], mx[2]];
    let obra_b = [mx[0], mn[1], mx[2]];
    let guardado_a = inversa.aplicar(obra_a);
    let guardado_b = inversa.aplicar(obra_b);
    let no_arquivo = |p: [f64; 3]| [p[0] + d.x, p[1] + d.y, p[2] + d.z];
    clicar_no(&mut s, obra_a);
    clicar_no(&mut s, [100.0, -100.0, 0.0]);
    clicar_no(&mut s, obra_b);
    clicar_no(&mut s, [100.0, 200.0, 0.0]);
    s.confirmar_encaixe(false).expect("confirma");

    let r = s.projeto().remessas().obter(remessa).unwrap();
    let encaixe = r.encaixe.expect("encaixe");
    assert_eq!(r.deslocamento, d);
    // Os cantos clicados caem nos pontos da obra, a menos do pixel.
    for (arquivo, clicado) in [
        (no_arquivo(guardado_a), [100.0, -100.0, 0.0]),
        (no_arquivo(guardado_b), [100.0, 200.0, 0.0]),
    ] {
        let na_obra = encaixe.aplicar(arquivo);
        for i in 0..3 {
            assert!(
                (na_obra[i] - clicado[i]).abs() < 0.01,
                "{arquivo:?}: {na_obra:?} != {clicado:?}"
            );
        }
    }
    // Para todo canto da caixa: encaixe(guardado + deslocamento) é o lugar dele na obra, em 1e-6.
    let objeto = s.projeto().malhas().obter(r.malha.unwrap()).unwrap();
    let posicao = s.projeto().posicao_da_malha_na_obra(objeto);
    for x in [mn[0], mx[0]] {
        for y in [mn[1], mx[1]] {
            for z in [mn[2], mx[2]] {
                let guardado = inversa.aplicar([x, y, z]);
                let na_obra = posicao.aplicar(guardado);
                let esperado = encaixe.aplicar(no_arquivo(guardado));
                for i in 0..3 {
                    assert!(
                        (na_obra[i] - esperado[i]).abs() < 1e-6,
                        "canto {guardado:?}, eixo {i}: {na_obra:?} != {esperado:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn voltar_do_giro_e_outro_canto_do_modelo_pede_a_obra_sem_calculo() {
    let (mut s, remessa) = sessao_com_referencia();
    encaixar_dois_pares(&mut s, remessa, [900.0, 0.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);
    s.encaixar_pelo_giro(90.0).expect("giro");
    s.voltar_um_ponto_do_encaixe();
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloB);
    // Outro ponto do modelo, a 300 mm do A (o canto de B): o par B antigo não volta.
    clicar_no(&mut s, B_NO_ARQUIVO);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraB);
    assert!(s.encaixando().unwrap().calculado.is_none());
}

#[test]
fn segundo_canto_perto_demais_e_recusado_no_modelo_e_na_obra() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    // 50 mm do A no modelo (dentro da face de cima): recusado no 3º clique, e o passo fica no modelo.
    clicar_no(&mut s, [35.355, 35.355, 300.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloB);
    assert!(s.mensagem().contains("100 mm"), "{}", s.mensagem());
    clicar_no(&mut s, B_NO_ARQUIVO);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraB);
    // 50 mm do A na obra: recusado no 4º clique.
    clicar_no(&mut s, [650.0, 0.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraB);
    assert!(s.mensagem().contains("100 mm"), "{}", s.mensagem());
    clicar_no(&mut s, [900.0, 0.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::Pronto);
}

#[test]
fn encaixe_acaba_ao_trocar_para_selecionar_com_a_camera_no_meio() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    s.definir_ferramenta(Ferramenta::Orbitar);
    assert!(s.encaixando().is_some(), "a câmera guarda o encaixe");
    s.definir_ferramenta(Ferramenta::Selecionar);
    assert!(s.encaixando().is_none());
}

#[test]
fn encaixe_acaba_ao_trocar_para_a_fita_com_a_camera_no_meio() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    s.definir_ferramenta(Ferramenta::Orbitar);
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    assert!(s.encaixando().is_none());
}

#[test]
fn esc_com_a_camera_volta_para_o_encaixe_sem_perder_pontos() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.definir_ferramenta(Ferramenta::Orbitar);
    s.tecla_esc();
    assert_eq!(s.ferramenta(), Ferramenta::Encaixar);
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloB);
}

#[test]
fn encaixe_acaba_ao_entrar_na_edicao_livre() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    let id = s.inserir_modelo_livre().expect("inserir");
    s.posicionar_modelo_livre(id, 0.0, 0.0, 0.0, 0.0)
        .expect("posicionar");
    s.entrar_na_edicao_livre(id).expect("entrar");
    assert!(s.encaixando().is_none());
}

#[test]
fn encaixe_acaba_ao_desfazer() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    s.desfazer().expect("há passo");
    assert!(s.encaixando().is_none());
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert!(
        s.mensagem()
            .ends_with("O encaixe em andamento foi cancelado."),
        "{}",
        s.mensagem()
    );
}

#[test]
fn encaixe_acaba_ao_refazer() {
    let mut s = Sessao::nova();
    let r1 = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    s.desfazer().expect("desfaz a segunda importação");
    s.comecar_a_encaixar(r1).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    s.refazer().expect("refaz a segunda importação");
    assert!(s.encaixando().is_none());
    assert!(
        s.mensagem()
            .ends_with("O encaixe em andamento foi cancelado."),
        "{}",
        s.mensagem()
    );
}

#[test]
fn encaixe_acaba_ao_entrar_na_edicao_do_movel() {
    let (mut s, remessa) = sessao_com_referencia();
    let c = fixture_movel::catalogo();
    s.inserir_movel_de_partida(&fixture_movel::pedido(PontoDePartida::Balcao), &c)
        .expect("móvel");
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    assert!(s.entrar_na_edicao_do_movel());
    assert!(s.encaixando().is_none());
}

#[test]
fn clique_no_modelo_a_5_px_do_eixo_da_obra_avanca_o_passo() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    // Na cena o cubo do modelo vai de y = -300 a 0 mm; o eixo X da obra (y = -100) corta a face de cima.
    clicar_no(&mut s, [600.0, -100.0, 0.0]);
    assert_eq!(passo(&s), PassoDoEncaixe::ModeloB);
    // Ponto na face de cima, longe de vértices, pontos médios e arestas, e 5 px do eixo X.
    let y_eixo = pixel(&mut s, [600.0, -100.0, 0.0]).1;
    let px_por_mm =
        (pixel(&mut s, [240.0, -100.0, 300.0]).1 - pixel(&mut s, [240.0, -200.0, 300.0]).1).abs()
            / 100.0;
    let ponto = [240.0, -100.0 - 5.0 / px_por_mm, 300.0];
    let distancia_px = (pixel(&mut s, ponto).1 - y_eixo).abs();
    assert!(
        (4.9..5.1).contains(&distancia_px),
        "distância {distancia_px}"
    );
    clicar_no(&mut s, ponto);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraB);
}

#[test]
fn encaixe_completo_na_isometrica_e_na_perspectiva_grava_os_cantos() {
    // Os mesmos quatro cliques, em outra vista e com a câmera em perspectiva.
    for (nome, vista, projecao) in [
        (
            "isometrica",
            VistaPronta::Isometrica,
            TipoProjecao::Paralela,
        ),
        ("perspectiva", VistaPronta::Topo, TipoProjecao::Perspectiva),
    ] {
        let (mut s, remessa) = sessao_com_referencia();
        s.definir_vista(vista);
        s.definir_projecao(projecao);
        let r = 37.0_f64.to_radians();
        let obra_b = [600.0 + 300.0 * r.cos(), 300.0 * r.sin(), 0.0];
        encaixar_dois_pares(&mut s, remessa, obra_b);
        assert_eq!(passo(&s), PassoDoEncaixe::Pronto, "{nome}");
        let calculado = s.encaixando().unwrap().calculado.expect("calculado");
        assert!(
            (calculado.giro_graus - 37.0).abs() < 1e-2,
            "{nome}: giro {} graus",
            calculado.giro_graus
        );
        s.confirmar_encaixe(false).expect("confirma");
        let encaixe = s
            .projeto()
            .remessas()
            .obter(remessa)
            .unwrap()
            .encaixe
            .expect("encaixe gravado");
        let canto = encaixe.aplicar([0.0, 0.0, 300.0]);
        assert!(
            (canto[0] - 600.0).abs() < 1.0 && canto[1].abs() < 1.0,
            "{nome}: canto {canto:?}"
        );
    }
}

/// Uma caixa maciça de `c` × `c` mm (em metros no glTF) com a base no piso e o topo em `h` metros
/// (o glTF tem Y para cima).
fn glb_caixa(c: f64, h: f64) -> Vec<u8> {
    let (a, b) = (-c / 2.0, c / 2.0);
    let posicoes = [
        [a, 0.0, a],
        [b, 0.0, a],
        [b, 0.0, b],
        [a, 0.0, b],
        [a, h, a],
        [b, h, a],
        [b, h, b],
        [a, h, b],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, // base
        4, 5, 6, 4, 6, 7, // topo
        0, 1, 5, 0, 5, 4, // lados
        1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [a, 0.0, a], "max": [b, h, b]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72}
        ],
        "buffers": [{"byteLength": 168}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

/// Encaixa o cubo no topo de uma caixa de 800 mm, com a base no piso do ambiente de cota `cota` (mm) e
/// o topo a `altura_m` metros dele. Devolve a base da malha ao piso.
fn base_da_placa(cota: f64, altura_m: f64) -> f64 {
    let mut s = sessao_no_pavimento(cota);
    s.importar_decoracao(&glb_caixa(0.8, altura_m), "caixa.glb", &SemRecursos)
        .expect("caixa");
    let topo = cota + altura_m * 1000.0;
    // Antes de clicar: a caixa vai do piso ao topo pedido e cobre os dois pontos da obra.
    let cena = s.cena();
    let caixa = cena
        .objetos
        .iter()
        .find(|o| (o.caixa.max[2] - topo).abs() < 0.01 && (o.caixa.min[2] - cota).abs() < 0.01)
        .expect("caixa do piso ao topo pedido")
        .caixa;
    for p in [[300.0, 0.0], [300.0, 300.0]] {
        assert!(
            caixa.min[0] <= p[0]
                && p[0] <= caixa.max[0]
                && caixa.min[1] <= p[1]
                && p[1] <= caixa.max[1],
            "a caixa não cobre {p:?}: {caixa:?}"
        );
    }
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    s.comecar_a_encaixar(remessa).expect("começa");
    let pa = no_modelo_atual(&s, remessa, A_NO_ARQUIVO);
    clicar_no(&mut s, pa);
    clicar_no(&mut s, [300.0, 0.0, topo]);
    let pb = no_modelo_atual(&s, remessa, B_NO_ARQUIVO);
    clicar_no(&mut s, pb);
    clicar_no(&mut s, [300.0, 300.0, topo]);
    s.encaixando()
        .expect("em curso")
        .base_ao_piso_mm
        .expect("base no Pronto")
}

#[test]
fn base_no_piso_com_a_placa_a_30_cm_da_zero() {
    // A placa a 0,3 m do piso: a base do cubo, 300 mm abaixo do canto de cima, fica no piso.
    let base = base_da_placa(0.0, 0.3);
    assert!(base.abs() < 0.01, "base {base}");
}

#[test]
fn base_sobe_com_a_obra_a_2700_mm() {
    let base = base_da_placa(0.0, 3.0);
    assert!((base - 2700.0).abs() < 0.01, "base {base}");
}

#[test]
fn base_em_nivel_elevado_e_zero_no_piso_do_nivel() {
    // Nível a 2800 mm, placa a 0,3 m dele: a base fica no piso do nível, não no zero do projeto.
    let base = base_da_placa(2800.0, 0.3);
    assert!(base.abs() < 0.01, "base {base}");
}

#[test]
fn caixa_de_10000_por_8000_fica_reta_no_encaixe_seguinte() {
    // Primeiro encaixe a 37 graus; no segundo, o modelo já está girado e a caixa tem que sair reta.
    // No importador o Z do OBJ vira altura: a planta (X e Y da cena) fica com 10000 e 8000.
    let caixa = "o Caixa\nv 0 0 0\nv 10000 0 0\nv 10000 2000 0\nv 0 2000 0\n\
        v 0 0 8000\nv 10000 0 8000\nv 10000 2000 8000\nv 0 2000 8000\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";
    let mut s = Sessao::nova();
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    let remessa = importar_com_vista(&mut s, caixa);
    let topo_a = [0.0, 0.0, 2000.0];
    s.comecar_a_encaixar(remessa).expect("começa");
    let pa = no_modelo_atual(&s, remessa, topo_a);
    clicar_no(&mut s, pa);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.encaixar_pelo_giro(37.0).expect("gira 37");
    s.confirmar_encaixe(false).expect("confirma");

    s.comecar_a_encaixar(remessa).expect("começa de novo");
    let pa = no_modelo_atual(&s, remessa, topo_a);
    clicar_no(&mut s, pa);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    s.encaixar_pelo_giro(0.0).expect("gira 0");

    let azul = [0x2a, 0x7d, 0xe1, 0xff];
    let pontos: Vec<[f64; 3]> = s
        .anotacoes()
        .iter()
        .filter(|l| l.cor == azul)
        .flat_map(|l| [l.a, l.b])
        .collect();
    assert!(!pontos.is_empty(), "sem caixa azul");
    let x = pontos.iter().map(|p| p[0]);
    let y = pontos.iter().map(|p| p[1]);
    let largura = x.clone().fold(f64::MIN, f64::max) - x.fold(f64::MAX, f64::min);
    let altura = y.clone().fold(f64::MIN, f64::max) - y.fold(f64::MAX, f64::min);
    assert!((largura - 10000.0).abs() < 0.01, "largura {largura}");
    assert!((altura - 8000.0).abs() < 0.01, "altura {altura}");
}

#[test]
fn arquivo_a_50_km_encaixa_os_cantos_do_arquivo_na_obra() {
    // Cubo a 50 km no X (o deslocamento que a importação guarda). Y e Z ficam no zero: com Y e Z
    // diferentes, a importação muda a posição do modelo na obra e a vista não o alcança.
    let mut s = Sessao::nova();
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(50_000_000.0, 0.0, 0.0));
    s.comecar_a_encaixar(remessa).expect("começa");
    let a_arquivo = [50_000_000.0, 0.0, 300.0];
    let b_arquivo = [50_000_300.0, 0.0, 300.0];
    let pa = no_modelo_atual(&s, remessa, a_arquivo);
    clicar_no(&mut s, pa);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    let pb = no_modelo_atual(&s, remessa, b_arquivo);
    clicar_no(&mut s, pb);
    clicar_no(&mut s, [900.0, 0.0, 0.0]);
    // Confirma sem aceitar sobra (false): o erro do pixel fica dentro do limite.
    s.confirmar_encaixe(false).expect("confirma");

    let r = s.projeto().remessas().obter(remessa).unwrap();
    let encaixe = r.encaixe.expect("encaixe");
    let d = r.deslocamento;
    // Os cantos clicados caem nos pontos clicados na obra, a menos do erro do pixel.
    for (arquivo, clicado) in [
        (a_arquivo, [600.0, 0.0, 0.0]),
        (b_arquivo, [900.0, 0.0, 0.0]),
    ] {
        let na_obra = encaixe.aplicar(arquivo);
        for i in 0..3 {
            assert!(
                (na_obra[i] - clicado[i]).abs() < 0.01,
                "{arquivo:?}: {na_obra:?} != {clicado:?}"
            );
        }
    }
    // A malha está onde o encaixe a põe, para todo canto do arquivo (independe da forma da malha).
    let objeto = s.projeto().malhas().obter(r.malha.unwrap()).unwrap();
    let posicao = s.projeto().posicao_da_malha_na_obra(objeto);
    for canto in VERTICES {
        let arquivo = [canto[0] + 50_000_000.0, canto[1], canto[2]];
        let local = [arquivo[0] - d.x, arquivo[1] - d.y, arquivo[2] - d.z];
        let na_obra = posicao.aplicar(local);
        let esperado = encaixe.aplicar(arquivo);
        for i in 0..3 {
            assert!(
                (na_obra[i] - esperado[i]).abs() < 1e-6,
                "canto {canto:?}: {na_obra:?} != {esperado:?}"
            );
        }
    }
}

#[test]
fn obra_coberta_pela_referencia_ainda_e_atraida_pela_obra() {
    let mut s = Sessao::nova();
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    // O topo do cubo cobre o piso, mas a obra ignora a referência: o ponto atraído é o piso, z = 0.
    let (x, y) = pixel(&mut s, [150.0, 150.0, 300.0]);
    let snap = s.fita_mover(x, y).expect("a obra atrai algo");
    assert_eq!(snap.tipo, TipoSnap::Piso);
    assert!(
        snap.ponto[2].abs() < 1e-6,
        "z do ponto atraído: {}",
        snap.ponto[2]
    );
}

#[test]
fn salvar_e_reabrir_mantem_encaixe_trava_e_posicao() {
    let mut s = Sessao::nova();
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    encaixar_dois_pares(&mut s, remessa, [900.0, 0.0, 0.0]);
    s.confirmar_encaixe(false).expect("confirma");
    let antes = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(antes.clone(), &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(s2.projeto() == &antes);
    let r2 = s2.projeto().remessas().obter(remessa).unwrap();
    assert!(r2.travada);
    assert_eq!(r2.encaixe, antes.remessas().obter(remessa).unwrap().encaixe);
    assert!(s2.encaixando().is_none());
}

#[test]
fn somente_leitura_recusa_comecar_e_confirmar_sem_mudar_nada() {
    let mut s = Sessao::nova();
    let remessa = importar_com_vista(&mut s, &cubo_deslocado(0.0, 0.0, 0.0));
    let antes = s.projeto().clone();
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.comecar_a_encaixar(remessa),
        Err(editor::sessao::encaixar::ErroDeEncaixar::SomenteLeitura)
    ));
    assert!(s.encaixando().is_none());
    assert!(s.projeto() == &antes);
    assert!(matches!(
        s.confirmar_encaixe(false),
        Err(editor::sessao::encaixar::ErroDeEncaixar::SomenteLeitura)
    ));
    assert!(s.projeto() == &antes);
}

/// Uma placa plana de `c` × `l` m, deitada no plano XZ do arquivo (Y para cima, como no GLB), com a
/// `translacao` em metros. Vira uma face horizontal na obra.
fn glb_placa(c: f64, l: f64, _e: f64, translacao: [f64; 3]) -> Vec<u8> {
    let posicoes = [[0.0, 0.0, 0.0], [c, 0.0, 0.0], [c, 0.0, l], [0.0, 0.0, l]];
    let indices: [u16; 12] = [0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "translation": translacao}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [c, 0.0, l]},
            {"bufferView": 1, "componentType": 5123, "count": 12, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 48},
            {"buffer": 0, "byteOffset": 48, "byteLength": 24}
        ],
        "buffers": [{"byteLength": 72}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

mod fixture_movel {
    //! A edição do móvel pela sessão: a elevação frontal 2D com seleção ligada ao 3D (só seleção e
    //! realce; nada aqui muda o projeto).

    use catalogo::CatalogoDaEmpresa;
    use editor::{PedidoDeInsercao, PontoDePartida};
    use modelo::{ItemFerragem, Material, Medida, RegraFuracao, TipoMaterial};

    fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(espessura_mm * 10),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: veio,
                refilo: Medida::ZERO,
            },
            cor: Some([200, 200, 200]),
            textura: None,
            aparencia: None,
        }
    }

    fn fita(codigo: &str) -> Material {
        Material {
            nome: "Fita branca".into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: Medida::de_decimos(220),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: codigo.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        }
    }

    pub fn catalogo() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("MDF-B18", "MDF Branco 18", 18, false),
                chapa("MDF-B06", "MDF Branco 6", 6, false),
                chapa("MDF-M18", "MDF Madeirado 18", 18, true),
                fita("FITA-B"),
            ],
            itens: vec![
                item("MINIFIX", RegraFuracao::minifix()),
                item("CAVILHA", RegraFuracao::cavilha()),
                item("SUPORTE", RegraFuracao::suporte_prateleira()),
                item("DOB-35", RegraFuracao::dobradica_caneco()),
                item("PUX-128", RegraFuracao::puxador()),
                item("PIS-80", RegraFuracao::pistao()),
                item("COR-45", RegraFuracao::corredica_telescopica()),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    pub fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
        PedidoDeInsercao {
            partida,
            nome: None,
            ambiente: None,
            material_caixa: "MDF-B18".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-M18".into(),
            fita_caixa: Some("FITA-B".into()),
            fita_frente: Some("FITA-B".into()),
            minifix: Some("MINIFIX".into()),
            cavilha: Some("CAVILHA".into()),
            parafuso: None,
            suporte_prateleira: Some("SUPORTE".into()),
            dobradica: Some("DOB-35".into()),
            puxador: Some("PUX-128".into()),
            pistao: Some("PIS-80".into()),
            corredica: Some("COR-45".into()),
            trilho: None,
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: None,
            larguras: [None; 3],
        }
    }
}

/// Entrar na edição do móvel sem móvel para abrir não acaba o encaixe: devolve falso e os pontos continuam.
#[test]
fn entrar_na_edicao_sem_movel_nao_acaba_o_encaixe() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    assert_eq!(passo(&s), PassoDoEncaixe::ObraA);
    assert!(!s.entrar_na_edicao_do_movel(), "sem móvel, nada muda");
    assert_eq!(
        passo(&s),
        PassoDoEncaixe::ObraA,
        "o encaixe continua com os pontos"
    );
}

/// Entrar na edição de um modelo livre que não existe não acaba o encaixe: o erro deixa tudo como estava.
#[test]
fn entrar_na_edicao_livre_inexistente_nao_acaba_o_encaixe() {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    assert!(
        s.entrar_na_edicao_livre(Id::novo()).is_err(),
        "o modelo não existe"
    );
    assert_eq!(
        passo(&s),
        PassoDoEncaixe::ObraA,
        "o encaixe continua com os pontos"
    );
}

/// Um encaixe com os dois pares (A e B, no modelo e na obra), ainda sem confirmar.
fn encaixe_com_dois_pontos() -> (Sessao, Id<Remessa>) {
    let (mut s, remessa) = sessao_com_referencia();
    s.comecar_a_encaixar(remessa).expect("começa");
    clicar_no(&mut s, A_NO_ARQUIVO);
    clicar_no(&mut s, [600.0, 0.0, 0.0]);
    clicar_no(&mut s, B_NO_ARQUIVO);
    clicar_no(&mut s, [900.0, 0.0, 0.0]);
    (s, remessa)
}

/// Uma mudança de verdade no projeto (a observação da remessa), pelo que a planta ou a prancha chama.
/// Não mexe na trava: ela só vale depois de encaixada.
fn mudar_a_remessa(tx: &mut modelo::Tx<'_>, remessa: Id<Remessa>) -> Result<(), modelo::Erro> {
    tx.alterar(remessa, |r| r.observacao = "Mudança de teste.".to_owned())?;
    Ok(())
}

#[test]
fn mudanca_pela_planta_cancela_o_encaixe_com_aviso() {
    let (mut s, remessa) = encaixe_com_dois_pontos();
    s.planta_com(|_, m| m.transacao("Mudar a remessa", |tx| mudar_a_remessa(tx, remessa)))
        .expect("a mudança vale");
    assert!(
        s.encaixando().is_none(),
        "a mudança pela planta acaba o encaixe"
    );
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert!(
        s.mensagem()
            .contains("O encaixe em andamento foi cancelado.")
    );
}

#[test]
fn mudanca_pela_prancha_cancela_o_encaixe_com_aviso() {
    let (mut s, remessa) = encaixe_com_dois_pontos();
    s.prancha_com(|_, m| m.transacao("Mudar a remessa", |tx| mudar_a_remessa(tx, remessa)))
        .expect("a mudança vale");
    assert!(
        s.encaixando().is_none(),
        "a mudança pela prancha acaba o encaixe"
    );
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert!(
        s.mensagem()
            .contains("O encaixe em andamento foi cancelado.")
    );
}

#[test]
fn planta_e_prancha_sem_mudanca_deixam_o_encaixe_em_curso() {
    let (mut s, _) = encaixe_com_dois_pontos();
    s.planta_com(|_, _| ());
    assert!(
        s.encaixando().is_some(),
        "sem mudança pela planta, o encaixe continua"
    );
    s.prancha_com(|_, _| ());
    assert!(
        s.encaixando().is_some(),
        "sem mudança pela prancha, o encaixe continua"
    );
    assert_eq!(s.ferramenta(), Ferramenta::Encaixar);
}

#[test]
fn trocar_o_modo_de_trabalho_cancela_o_encaixe_com_aviso() {
    let (mut s, _) = encaixe_com_dois_pontos();
    s.escolher_modo_de_trabalho(editor::ModoDeTrabalho::Arquitetura);
    assert!(s.encaixando().is_none(), "trocar de modo acaba o encaixe");
    assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
    assert!(
        s.mensagem()
            .contains("O encaixe em andamento foi cancelado.")
    );
}
