//! Juntar na tela do modelo livre (etapa 2E, PR 5): as provas U1 a U10 do contrato 2E-5. As caixas são de medidas
//! inventadas, em metros, e cada uma fica no próprio grupo (como no Juntar da conta). A escolha é por clique, com Ctrl
//! para somar, ou pela caixa de seleção (U5).

use std::collections::BTreeSet;

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::{Ferramenta, Modificadores, Sessao};
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{DVec3, ModeloLivre, de_geometria, desenho, para_geometria, puxar};
use vista3d::ReferenciaObjeto;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Caixa de `l` metros (x, y, z) com canto mínimo em `o`, em grupo próprio, como as peças do Juntar.
fn caixa(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) {
    let antes: BTreeSet<_> = m.modelo().faces.keys().copied().collect();
    let cantos = [
        o,
        o + v(l[0], 0.0, 0.0),
        o + v(l[0], l[1], 0.0),
        o + v(0.0, l[1], 0.0),
    ];
    let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo da caixa");
    let face = d.faces[0];
    let altura = if m.modelo().normal(face).z > 0.0 {
        l[2]
    } else {
        -l[2]
    };
    puxar::puxar(m, face, altura, None).expect("puxar a caixa");
    let novas: Vec<_> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    m.operar(None, |x| {
        x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar a caixa");
}

/// Cilindro de 180 lados, raio 0,05 m e 0,5 m de comprimento, com a base no círculo de centro `c` e normal `eixo` (o
/// comprimento vai no sentido de `eixo`), em grupo próprio, como as peças do Juntar.
fn cilindro(m: &mut ModeloLivre, c: DVec3, eixo: DVec3) {
    let antes: BTreeSet<_> = m.modelo().faces.keys().copied().collect();
    let d = desenho::desenhar_circulo(m, None, c, eixo, v(0.0, 0.0, 1.0), 0.05, 180, None)
        .expect("círculo do cilindro");
    let face = d.faces[0];
    let distancia = if m.modelo().normal(face).dot(eixo) > 0.0 {
        0.5
    } else {
        -0.5
    };
    puxar::puxar(m, face, distancia, None).expect("puxar o cilindro");
    let novas: Vec<_> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    m.operar(None, |x| {
        x.group(&novas, "Peca".into())?;
        Ok(())
    })
    .expect("agrupar o cilindro");
}

/// U13: dois cilindros de 180 lados que se cruzam no meio, com os eixos x e y, como os de `juntar_prazo.rs`. A conta de
/// hoje recusa este par.
fn cilindros_cruzados() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    cilindro(&mut m, v(0.0, 0.25, 0.25), v(1.0, 0.0, 0.0));
    cilindro(&mut m, v(0.25, 0.0, 0.25), v(0.0, 1.0, 0.0));
    m
}

/// U1 a U3 e U6 a U10: a caixa de 0,6 × 0,5 × 0,7 m e a de 0,2 × 0,5 × 0,7 m encostada nela, na face x = 0,6.
fn duas_encostadas() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa(&mut m, v(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    caixa(&mut m, v(0.6, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m
}

/// U4: a mesma, mas a segunda 0,1 m depois da primeira (x = 0,7).
fn duas_afastadas() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa(&mut m, v(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    caixa(&mut m, v(0.7, 0.0, 0.0), [0.2, 0.5, 0.7]);
    m
}

/// U5: uma caixa de 0,2 m inteira dentro da de 0,6 × 0,5 × 0,7 m.
fn caixa_dentro_de_outra() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    caixa(&mut m, v(0.0, 0.0, 0.0), [0.6, 0.5, 0.7]);
    caixa(&mut m, v(0.1, 0.1, 0.1), [0.2, 0.2, 0.2]);
    m
}

/// Abre o modelo na sessão, sem entrar nele.
fn criar_sessao(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().expect("inserir");
    let geometria = para_geometria(m).expect("geometria");
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).expect("objeto").ambiente;
    projeto
        .transacao("juntar na tela", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "P".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = Transformacao::identidade();
            })?;
            Ok(())
        })
        .expect("transação");
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    (s, id)
}

/// Abre o modelo na sessão e entra nele, com a vista enquadrada.
fn sessao_com(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    let (mut s, id) = criar_sessao(m);
    let cena = id_na_cena(&mut s, id);
    s.duplo_clique(cena);
    assert_eq!(s.editando_livre(), Some(id), "o duplo clique entra no modo");
    s.enquadrar_selecao();
    (s, id)
}

fn id_na_cena(s: &mut Sessao, id: Id<ObjetoLivre>) -> u32 {
    s.cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena")
}

/// O pixel (lógico) onde o ponto `p` (metros, no objeto) aparece na vista.
fn pixel_do_ponto(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3) -> (f64, f64) {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).expect("objeto"),
    );
    let (w, h) = s.viewport();
    let matriz = s.camera_vista().matriz_visao_projecao(w / h);
    let (x, y, _) =
        vista3d::projetar_com(&matriz, editor::inferencia::mundo_de_metros(&t, p), w, h)
            .expect("ponto visível");
    (x, y)
}

/// Clica na face sob `p` (metros) com o Selecionar. Com `ctrl`, soma à escolha em vez de trocá-la.
fn escolher(s: &mut Sessao, id: Id<ObjetoLivre>, p: DVec3, ctrl: bool) {
    let q = pixel_do_ponto(s, id, p);
    s.definir_ferramenta(Ferramenta::Selecionar);
    s.fita_mover(q.0, q.1);
    s.clicar_na_edicao_livre(
        q,
        Modificadores {
            ctrl,
            ..Modificadores::default()
        },
        1,
    );
}

/// Escolhe o topo de cada caixa de `duas_encostadas` (uma face de cada peça) e junta.
fn juntar_as_duas(s: &mut Sessao, id: Id<ObjetoLivre>) {
    escolher(s, id, v(0.3, 0.25, 0.7), false);
    escolher(s, id, v(0.7, 0.25, 0.7), true);
    assert!(
        s.juntar_livres(),
        "o Juntar das duas peças: {}",
        s.mensagem()
    );
}

fn geometria_de(s: &Sessao, id: Id<ObjetoLivre>) -> modelo::GeometriaLivre {
    s.projeto()
        .modelos_livres()
        .obter(id)
        .expect("objeto")
        .geometria
        .clone()
}

fn modelo_de(s: &Sessao, id: Id<ObjetoLivre>) -> ModeloLivre {
    de_geometria(&geometria_de(s, id)).expect("abre").0
}

fn faces_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> usize {
    modelo_de(s, id).modelo().faces.len()
}

fn grupos_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> usize {
    modelo_de(s, id).modelo().groups.len()
}

fn volume_do_objeto(s: &Sessao, id: Id<ObjetoLivre>) -> f64 {
    let m = modelo_de(s, id);
    let md = m.modelo();
    let mut total = 0.0;
    for f in md.faces.values() {
        let p: Vec<DVec3> = f.outer.iter().map(|i| md.vertices[i].p).collect();
        for k in 1..p.len() - 1 {
            total += p[0].dot(p[k].cross(p[k + 1])) / 6.0;
        }
    }
    total
}

/// O retângulo da tela que envolve a caixa de 0,6 × 0,5 × 0,7 m da origem, com 10 px de folga.
fn retangulo_da_caixa_maior(s: &mut Sessao, id: Id<ObjetoLivre>) -> ((f64, f64), (f64, f64)) {
    let mut pontos = Vec::new();
    for x in [0.0, 0.6] {
        for y in [0.0, 0.5] {
            for z in [0.0, 0.7] {
                pontos.push(pixel_do_ponto(s, id, v(x, y, z)));
            }
        }
    }
    let minx = pontos.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let miny = pontos.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let maxx = pontos.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let maxy = pontos.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    ((minx - 10.0, miny - 10.0), (maxx + 10.0, maxy + 10.0))
}

#[test]
fn u1_duas_pecas_encostadas_viram_uma_num_passo() {
    let (mut s, id) = sessao_com(&duas_encostadas());
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    escolher(&mut s, id, v(0.7, 0.25, 0.7), true);
    assert_eq!(s.escolhidos_para_juntar(), 2, "uma face de cada");
    let passos = s.historico().passos_desfazer();
    assert!(s.juntar_livres(), "o Juntar devolve true");
    assert_eq!(s.historico().passos_desfazer(), passos + 1, "um passo novo");
    assert_eq!(faces_do_objeto(&s, id), 6, "a união tem 6 faces");
    assert!(s.escolhidos_livres().is_empty(), "a escolha sai");
    assert_eq!(
        s.historico().proximo_desfazer(),
        Some("Juntar"),
        "o passo de desfazer se chama Juntar"
    );
    assert!(
        s.mensagem().contains("As peças agora são uma só."),
        "status: {}",
        s.mensagem()
    );
}

#[test]
fn u2_desfazer_volta_as_duas_e_refazer_a_uniao() {
    let (mut s, id) = sessao_com(&duas_encostadas());
    let antes = geometria_de(&s, id);
    juntar_as_duas(&mut s, id);
    assert!(s.desfazer().is_some(), "o Juntar é um passo");
    assert_eq!(faces_do_objeto(&s, id), 12, "as duas caixas, 6 faces cada");
    assert_eq!(grupos_do_objeto(&s, id), 2, "nos 2 grupos de antes");
    assert_eq!(geometria_de(&s, id), antes, "a geometria volta como era");
    assert!(s.refazer().is_some(), "o refazer devolve a união");
    assert_eq!(faces_do_objeto(&s, id), 6);
}

#[test]
fn u3_uma_face_so_e_nenhuma_recusam_sem_passo() {
    // Uma face só.
    let (mut s, id) = sessao_com(&duas_encostadas());
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    let passos = s.historico().passos_desfazer();
    let versao = s.versao_do_projeto();
    assert!(!s.juntar_livres(), "uma face só não junta");
    assert!(
        s.mensagem().starts_with("Escolha uma face de cada peça"),
        "status: {}",
        s.mensagem()
    );
    assert_eq!(s.historico().passos_desfazer(), passos, "sem passo");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "a versão do projeto é a mesma"
    );

    // Nada escolhido.
    let (mut s, id) = sessao_com(&duas_encostadas());
    let passos = s.historico().passos_desfazer();
    let versao = s.versao_do_projeto();
    assert!(!s.juntar_livres(), "sem escolha não junta");
    assert!(
        s.mensagem().starts_with("Escolha uma face de cada peça"),
        "status: {}",
        s.mensagem()
    );
    assert_eq!(s.historico().passos_desfazer(), passos, "sem passo");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "a versão do projeto é a mesma"
    );
    assert_eq!(faces_do_objeto(&s, id), 12, "o modelo não muda");
}

#[test]
fn u4_pecas_afastadas_recusam_e_a_escolha_fica() {
    let (mut s, id) = sessao_com(&duas_afastadas());
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    escolher(&mut s, id, v(0.8, 0.25, 0.7), true);
    let passos = s.historico().passos_desfazer();
    let geometria = geometria_de(&s, id);
    assert!(!s.juntar_livres(), "afastadas não juntam");
    assert!(
        s.mensagem().starts_with("As peças não se encostam todas"),
        "status: {}",
        s.mensagem()
    );
    assert_eq!(s.escolhidos_para_juntar(), 2, "a escolha continua");
    assert_eq!(s.historico().passos_desfazer(), passos, "sem passo");
    assert_eq!(geometria_de(&s, id), geometria, "o modelo não muda");
}

#[test]
fn u5_caixa_dentro_de_outra_some_na_uniao() {
    let (mut s, id) = sessao_com(&caixa_dentro_de_outra());
    let (inicio, fim) = retangulo_da_caixa_maior(&mut s, id);
    s.selecionar_caixa_na_edicao(inicio, fim, Modificadores::default());
    assert!(
        s.escolhidos_para_juntar() >= 2,
        "a caixa de seleção pega as duas peças"
    );
    let passos = s.historico().passos_desfazer();
    assert!(
        s.juntar_livres(),
        "o Juntar com a caixa dentro: {}",
        s.mensagem()
    );
    assert_eq!(faces_do_objeto(&s, id), 6, "a união tem 6 faces");
    assert_eq!(s.historico().passos_desfazer(), passos + 1, "um passo só");
    assert!(
        s.mensagem()
            .contains("Uma delas estava inteira dentro de outra e sumiu."),
        "status: {}",
        s.mensagem()
    );
}

#[test]
fn u6_com_o_mover_no_meio_o_juntar_nao_pode_e_nao_muda() {
    let (mut s, id) = sessao_com(&duas_encostadas());
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    escolher(&mut s, id, v(0.7, 0.25, 0.7), true);
    let geometria = geometria_de(&s, id);
    let versao = s.versao_do_projeto();
    let escolhidos = s.escolhidos_livres();
    // Primeiro clique do Mover na ponta (0; 0; 0,7 m): deixa a pegada marcada.
    let q = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.7));
    let cena = id_na_cena(&mut s, id);
    s.definir_ferramenta(Ferramenta::Mover);
    s.fita_mover(q.0, q.1);
    s.clicar_em(cena, q.0, q.1, Modificadores::default());
    assert!(s.mover_tem_pegada(), "a pegada do Mover não foi marcada");
    assert!(!s.pode_juntar_livres(), "com o Mover no meio, não pode");
    assert!(!s.juntar_livres(), "com o Mover no meio, não junta");
    assert_eq!(geometria_de(&s, id), geometria, "o modelo não muda");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "a versão do projeto é a mesma"
    );
    assert_eq!(s.escolhidos_livres(), escolhidos, "a escolha fica");
}

#[test]
fn u7_so_leitura_recusa_e_o_modelo_fica() {
    let (mut s, id) = sessao_com(&duas_encostadas());
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    escolher(&mut s, id, v(0.7, 0.25, 0.7), true);
    s.definir_somente_leitura(true);
    assert_eq!(s.editando_livre(), Some(id), "o modo continua aberto");
    let geometria = geometria_de(&s, id);
    let versao = s.versao_do_projeto();
    assert!(!s.juntar_livres(), "só leitura não junta");
    assert!(
        s.mensagem()
            .starts_with("O projeto está aberto só para leitura"),
        "status: {}",
        s.mensagem()
    );
    assert_eq!(geometria_de(&s, id), geometria, "o modelo não muda");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "a versão do projeto é a mesma"
    );
    assert_eq!(s.escolhidos_para_juntar(), 2, "a escolha fica");
}

#[test]
fn u8_fora_do_modo_nada_muda() {
    let (mut s, id) = criar_sessao(&duas_encostadas());
    let geometria = geometria_de(&s, id);
    let versao = s.versao_do_projeto();
    assert!(!s.pode_juntar_livres(), "fora do modo não pode");
    assert!(!s.juntar_livres(), "fora do modo não junta");
    assert_eq!(s.escolhidos_para_juntar(), 0);
    assert_eq!(geometria_de(&s, id), geometria, "o modelo não muda");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "a versão do projeto é a mesma"
    );
}

#[test]
fn u9_depois_da_uniao_o_puxar_do_topo_chega_a_0_32_m3() {
    let (mut s, id) = sessao_com(&duas_encostadas());
    juntar_as_duas(&mut s, id);
    s.definir_ferramenta(Ferramenta::Puxar);
    let q = pixel_do_ponto(&mut s, id, v(0.3, 0.25, 0.7));
    let cena = id_na_cena(&mut s, id);
    s.fita_mover(q.0, q.1);
    s.clicar_em(cena, q.0, q.1, Modificadores::default());
    s.fita_definir_texto("100");
    s.enter_de_desenho();
    let volume = volume_do_objeto(&s, id);
    assert!(
        (volume - 0.32).abs() < 1e-9,
        "volume {volume} m³, esperado 0,32"
    );
}

#[test]
fn u10_salvar_e_abrir_depois_da_uniao_devolve_a_mesma_geometria() {
    let (mut s, id) = sessao_com(&duas_encostadas());
    juntar_as_duas(&mut s, id);
    let antes = geometria_de(&s, id);
    let pasta = std::env::temp_dir().join(format!(
        "axiordos-2e5-u10-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("obra.axarq");
    let mut doc = Documento::novo(s.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, s.projeto()).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let o = aberto
        .projeto
        .modelos_livres()
        .obter(id)
        .expect("o objeto volta do arquivo");
    let (m, reparos) = de_geometria(&o.geometria).expect("abre a geometria");
    assert!(reparos.is_empty(), "sem reparo: {reparos:?}");
    assert_eq!(o.geometria, antes, "a geometria volta igual");
    assert_eq!(m.modelo().faces.len(), 6);
    aberto
        .documento
        .fechar()
        .expect("fechar o documento aberto");
    let _ = std::fs::remove_dir_all(&pasta);
}

/// U11: com o Puxar ou o Contorno ligado, a frase do Juntar (certa ou recusada) fica no rodapé depois do cursor.
fn frase_do_juntar_sobrevive_ao_cursor(ferramenta: Ferramenta, afastadas: bool) {
    let m = if afastadas {
        duas_afastadas()
    } else {
        duas_encostadas()
    };
    let (mut s, id) = sessao_com(&m);
    let segunda = if afastadas {
        v(0.8, 0.25, 0.7)
    } else {
        v(0.7, 0.25, 0.7)
    };
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    escolher(&mut s, id, segunda, true);
    s.definir_ferramenta(ferramenta);
    let perto = pixel_do_ponto(&mut s, id, v(0.0, 0.5, 0.35));
    s.fita_mover(perto.0, perto.1);
    let junta = s.juntar_livres();
    assert_eq!(junta, !afastadas, "o resultado do Juntar: {}", s.mensagem());
    let frase = if afastadas {
        "As peças não se encostam todas"
    } else {
        "As peças agora são uma só."
    };
    assert!(s.mensagem().contains(frase), "a mensagem: {}", s.mensagem());
    let _ = s.marca_da_edicao_livre();
    let outro = pixel_do_ponto(&mut s, id, v(0.0, 0.0, 0.0));
    s.fita_mover(outro.0, outro.1);
    assert!(
        s.status().contains(frase),
        "o movimento do cursor apagou a frase: {}",
        s.status()
    );
}

#[test]
fn u11_com_o_puxar_a_frase_do_juntar_certo_fica() {
    frase_do_juntar_sobrevive_ao_cursor(Ferramenta::Puxar, false);
}

#[test]
fn u11_com_o_puxar_a_frase_do_juntar_recusado_fica() {
    frase_do_juntar_sobrevive_ao_cursor(Ferramenta::Puxar, true);
}

#[test]
fn u11_com_o_contorno_a_frase_do_juntar_certo_fica() {
    frase_do_juntar_sobrevive_ao_cursor(Ferramenta::Offset, false);
}

#[test]
fn u11_com_o_contorno_a_frase_do_juntar_recusado_fica() {
    frase_do_juntar_sobrevive_ao_cursor(Ferramenta::Offset, true);
}

/// U12: com uma operação no meio (o primeiro clique da ferramenta, ou a borracha apertada), o Juntar não pode e nada muda.
fn operacao_no_meio_nao_deixa_juntar(ferramenta: Ferramenta, nome: &str) {
    let (mut s, id) = sessao_com(&duas_encostadas());
    escolher(&mut s, id, v(0.3, 0.25, 0.7), false);
    escolher(&mut s, id, v(0.7, 0.25, 0.7), true);
    let geometria = geometria_de(&s, id);
    let versao = s.versao_do_projeto();
    let escolhidos = s.escolhidos_livres();
    let cena = id_na_cena(&mut s, id);
    let q = pixel_do_ponto(&mut s, id, v(0.3, 0.25, 0.7));
    s.definir_ferramenta(ferramenta);
    s.fita_mover(q.0, q.1);
    if ferramenta == Ferramenta::Borracha {
        s.borracha_apertar(q);
    } else {
        s.clicar_em(cena, q.0, q.1, Modificadores::default());
    }
    assert!(
        !s.pode_juntar_livres(),
        "{nome}: com a operação no meio, não pode"
    );
    assert!(
        !s.juntar_livres(),
        "{nome}: com a operação no meio, não junta"
    );
    assert_eq!(geometria_de(&s, id), geometria, "{nome}: o modelo não muda");
    assert_eq!(
        s.versao_do_projeto(),
        versao,
        "{nome}: a versão do projeto é a mesma"
    );
    assert_eq!(s.escolhidos_livres(), escolhidos, "{nome}: a escolha fica");
}

#[test]
fn u12_com_uma_operacao_no_meio_o_juntar_nao_pode() {
    for (ferramenta, nome) in [
        (Ferramenta::Mover, "Mover"),
        (Ferramenta::Girar, "Girar"),
        (Ferramenta::Escala, "Escala"),
        (Ferramenta::Puxar, "Puxar"),
        (Ferramenta::Offset, "Contorno"),
        (Ferramenta::Linha, "Linha"),
        (Ferramenta::FitaMetrica, "Trena"),
        (Ferramenta::Borracha, "Borracha"),
    ] {
        operacao_no_meio_nao_deixa_juntar(ferramenta, nome);
    }
}

/// U13: os dois cilindros que se cruzam viram uma peça num passo só. O volume fica entre o de um cilindro e a soma dos
/// dois; desfazer volta a geometria de antes, e refazer devolve a união.
#[test]
fn u13_cilindros_cruzados_viram_uma_peca_num_passo() {
    let (mut s, id) = sessao_com(&cilindros_cruzados());
    let antes = geometria_de(&s, id);
    let soma = volume_do_objeto(&s, id);
    let um_cilindro = 0.5 * 180.0 * 0.05_f64.powi(2) * (std::f64::consts::TAU / 180.0).sin() * 0.5;
    escolher(&mut s, id, v(0.5, 0.25, 0.25), false);
    escolher(&mut s, id, v(0.25, 0.5, 0.25), true);
    let passos = s.historico().passos_desfazer();
    assert!(
        s.juntar_livres(),
        "o Juntar dos cilindros: {}",
        s.mensagem()
    );
    assert!(
        s.mensagem().contains("As peças agora são uma só."),
        "status: {}",
        s.mensagem()
    );
    assert_eq!(s.historico().passos_desfazer(), passos + 1, "um passo só");
    assert_eq!(grupos_do_objeto(&s, id), 1, "um grupo só");
    let volume = volume_do_objeto(&s, id);
    assert!(
        volume > um_cilindro && volume < soma,
        "volume {volume} m³: tem de ficar entre {um_cilindro} m³ e {soma} m³"
    );
    let depois = geometria_de(&s, id);
    assert!(s.desfazer().is_some(), "o Juntar é um passo");
    assert_eq!(geometria_de(&s, id), antes, "a geometria volta como era");
    assert!(s.refazer().is_some(), "o refazer devolve a união");
    assert_eq!(
        geometria_de(&s, id),
        depois,
        "o refazer devolve a mesma união"
    );
}
