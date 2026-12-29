//! A cota feita à mão na planta: ao capturar um canto de parede ou a borda de uma porta, a ponta da
//! cota segue o objeto. Cota sem objeto não muda. A porta anda pelo histórico (`Mundo::transacao`),
//! e o desfazer volta a medida.

mod planta_comum;

use cad2d::exibicao::FormaPrimitiva;
use cad2d::vistas::LimitesDaVista;
use cad2d::vistas::{Escopo, desenho_livre_religado};
use editor::planta::AlvoDaEdicao;
use editor::planta::vista::QueMostrar;
use editor::planta::{Quadro, TeclaDeComando};
use modelo::{
    Abertura, Ambiente, DefinicaoDeVista, DirecaoCardeal, DonoDesenho, Entidade2D, EscalaDaVista,
    EscopoDaVista, Fase, Forma2D, Id, LadoReferencia, OrigemDesenho, Parede, PontoPlanta, Projeto,
    TipoAbertura, TipoDaVista,
};
use planta_comum::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// A versão do projeto para a planta (o `Mundo` da sessão a sobe a cada mudança; aqui, um número
/// novo a cada mudança, para que o quadro refaça os caches).
static VERSAO: AtomicU64 = AtomicU64::new(1);

fn proxima_versao() -> u64 {
    VERSAO.fetch_add(1, Ordering::SeqCst) + 1
}

/// Sala com W1 (0,0)-(5000,0) e W2 (0,0)-(0,3000), paredes de 150 no eixo; porta em W1 com a
/// borda em x = 2000 (vão de 900). A planta mostra a planta do ambiente, enquadrada.
fn cena() -> (Banca, Id<Ambiente>, Id<Abertura>) {
    let mut b = Banca::nova();
    let amb = b
        .projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            }))
        })
        .expect("ambiente")
        .0;
    let parede = |de: (f64, f64), ate: (f64, f64)| Parede {
        ambiente: amb,
        nivel: None,
        inicio: PontoPlanta::novo(de.0, de.1),
        fim: PontoPlanta::novo(ate.0, ate.1),
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: LadoReferencia::Centro,
        fase: Fase::Existente,
        etiquetas: vec![],
        material_face_esquerda: None,
        material_face_direita: None,
    };
    let w1 = b
        .projeto
        .transacao("w1", |tx| Ok(tx.inserir(parede((0.0, 0.0), (5000.0, 0.0)))))
        .expect("w1")
        .0;
    b.projeto
        .transacao("w2", |tx| Ok(tx.inserir(parede((0.0, 0.0), (0.0, 3000.0)))))
        .expect("w2");
    let porta = b
        .projeto
        .transacao("porta", |tx| {
            Ok(tx.inserir(Abertura {
                parede: w1,
                tipo: TipoAbertura::Porta,
                posicao: 2000.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: None,
            }))
        })
        .expect("porta")
        .0;
    b.com(|pl, m| {
        pl.mostrar(QueMostrar::Planta(Escopo::Ambiente(amb)));
        pl.enquadrar_tudo(m);
    });
    (b, amb, porta)
}

/// O desenho livre do projeto (o que se edita).
fn desenho_livre(projeto: &Projeto) -> &modelo::Documento2D {
    let (_, d) = projeto
        .desenhos()
        .iter()
        .find(|(_, d)| matches!(d.dono, DonoDesenho::Projeto) && d.origem == OrigemDesenho::Livre)
        .expect("o desenho livre");
    &d.documento
}

fn medidas_do(modelo: &[Entidade2D]) -> Vec<i64> {
    let mut m: Vec<i64> = modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.medida.round() as i64),
            _ => None,
        })
        .collect();
    m.sort_unstable();
    m
}

/// As medidas das cotas do desenho livre, como estão gravadas.
fn medidas_gravadas(b: &Banca) -> Vec<i64> {
    medidas_do(&desenho_livre(&b.projeto).modelo)
}

/// As medidas das cotas do desenho livre religado às posições atuais do projeto.
fn medidas_religadas(b: &Banca) -> Vec<i64> {
    let religado = desenho_livre_religado(&b.projeto, desenho_livre(&b.projeto))
        .expect("há cota ligada a objeto");
    medidas_do(&religado.modelo)
}

/// Os textos que o quadro mostra no desenho livre (o quadro atualiza os caches).
fn textos_do_quadro(b: &mut Banca) -> Vec<String> {
    b.com(|pl, m| textos_de(&pl.quadro(m)))
}

fn textos_de(q: &Quadro) -> Vec<String> {
    q.desenho
        .primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) => Some(t.texto.clone()),
            _ => None,
        })
        .collect()
}

/// Move a porta `dx` mm pelo histórico (`Mundo::transacao`) e devolve os textos do quadro.
fn mover_porta(b: &mut Banca, porta: Id<Abertura>, dx: f64) -> Vec<String> {
    b.com(|pl, m| {
        m.transacao("mover porta", |tx| {
            tx.alterar(porta, |a: &mut Abertura| a.posicao += dx)
        })
        .expect("mover a porta");
        m.versao = proxima_versao();
        textos_de(&pl.quadro(m))
    })
}

/// Desfaz o último passo do histórico e devolve os textos do quadro.
fn desfazer(b: &mut Banca) -> Vec<String> {
    b.com(|pl, m| {
        m.desfazer().expect("desfazer");
        m.versao = proxima_versao();
        textos_de(&pl.quadro(m))
    })
}

fn tem(textos: &[String], texto: &str) -> bool {
    textos.iter().any(|t| t == texto)
}

/// Cota de 1925: origem no canto interno (75, 75) de W1 e na borda da porta em x = 2000.
fn cota_da_porta(b: &mut Banca) {
    b.digitar("DLI");
    b.clicar(p(75.0, 75.0));
    b.clicar(p(2000.0, 75.0));
    b.clicar(p(1000.0, 600.0));
}

#[test]
fn cota_feita_a_mao_acompanha_a_borda_da_porta() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    assert!(tem(&textos_do_quadro(&mut b), "1925"));
    assert_eq!(medidas_gravadas(&b), vec![1925]);
    let passos = b.passos_de_desfazer();

    // A porta anda 200 mm: a cota religada passa a 2125; o gravado não muda; o histórico ganha só
    // o passo da porta.
    let textos = mover_porta(&mut b, porta, 200.0);
    assert!(tem(&textos, "2125"), "{textos:?}");
    assert!(!tem(&textos, "1925"), "{textos:?}");
    assert_eq!(medidas_religadas(&b), vec![2125]);
    assert_eq!(medidas_gravadas(&b), vec![1925], "o gravado não muda");
    assert_eq!(b.passos_de_desfazer(), passos + 1);

    // Desfazer a porta: a cota volta a 1925.
    let textos = desfazer(&mut b);
    assert!(tem(&textos, "1925"), "{textos:?}");
    assert!(!tem(&textos, "2125"), "{textos:?}");
    assert_eq!(b.passos_de_desfazer(), passos);
}

#[test]
fn cota_encadeada_acompanha_pelo_ponto_da_cota_anterior() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    // A segunda cota começa no mesmo ponto da primeira (a borda da porta) e termina no vazio.
    b.digitar("DLI");
    b.clicar(p(2000.0, 75.0));
    b.clicar(p(3950.0, 75.0));
    b.clicar(p(3000.0, 300.0));
    assert_eq!(medidas_gravadas(&b), vec![1925, 1950]);
    mover_porta(&mut b, porta, 200.0);
    // A primeira vai a 2125; a segunda tem a origem na porta (anda 200, para 2200) e o fim no vazio
    // (fica em 3950): 1750.
    assert_eq!(medidas_religadas(&b), vec![1750, 2125]);
}

#[test]
fn uma_ponta_em_objeto_e_outra_no_vazio_so_anda_a_ligada() {
    let (mut b, _amb, porta) = cena();
    b.digitar("DLI");
    b.clicar(p(2000.0, 75.0));
    b.clicar(p(4000.0, 1500.0));
    b.clicar(p(3000.0, 2000.0));
    assert_eq!(medidas_gravadas(&b), vec![2000]);
    mover_porta(&mut b, porta, 200.0);
    // A origem na porta anda 200; a do vazio fica em x = 4000: 4000 - 2200.
    assert_eq!(medidas_religadas(&b), vec![1800]);
}

#[test]
fn porta_apagada_deixa_a_cota_onde_estava_e_desfazer_volta_a_acompanhar() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    b.com(|_pl, m| {
        m.transacao("apagar porta", |tx| tx.remover(porta).map(|_| ()))
            .expect("apagar a porta");
        m.versao = proxima_versao();
    });
    // Sem a porta: a cota não some nem dá pânico; o texto continua 1925.
    assert!(tem(&textos_do_quadro(&mut b), "1925"));
    // Desfazer: a porta volta e a cota acompanha de novo.
    desfazer(&mut b);
    let textos = mover_porta(&mut b, porta, 200.0);
    assert!(tem(&textos, "2125"), "{textos:?}");
}

#[test]
fn captura_sem_referencia_deixa_a_cota_solta_com_aviso() {
    let (mut b, _amb, _porta) = cena();
    // Meio da face de W1 entre o canto (75) e a borda da porta (2000): não há referência ali.
    b.digitar("DLI");
    b.clicar(p(1037.5, 75.0));
    b.clicar(p(1500.0, 1500.0));
    b.clicar(p(1200.0, 2000.0));
    assert!(
        b.mensagens()
            .contains("Cota solta: não acompanha o projeto.")
    );
}

#[test]
fn coordenada_digitada_deixa_a_cota_solta_sem_aviso() {
    let (mut b, _amb, porta) = cena();
    b.digitar("DLI");
    b.digitar("75,75");
    b.digitar("2000,75");
    b.digitar("1000,600");
    assert!(!b.mensagens().contains("Cota solta"));
    mover_porta(&mut b, porta, 200.0);
    assert!(!b.planta.desenho_livre_esta_religado());
}

#[test]
fn desenho_em_metros_deixa_a_cota_solta_com_aviso() {
    let (mut b, _amb, porta) = cena();
    // Um traço cria o desenho livre; depois a unidade dele vira metros (6 em $INSUNITS).
    b.digitar("L");
    b.digitar("0,0");
    b.digitar("10,0");
    b.digitar("");
    let mut v = serde_json::to_value(&b.projeto).expect("serializa");
    let trocados = trocar_unidade(&mut v, 6);
    assert!(trocados >= 1, "o JSON tem a unidade do desenho");
    b.projeto = serde_json::from_value(v).expect("lê");
    b.planta.invalidar();
    cota_da_porta(&mut b);
    assert!(b.mensagens().contains("Cota solta"));
    mover_porta(&mut b, porta, 200.0);
    assert!(!b.planta.desenho_livre_esta_religado());
}

/// Troca o campo `unidade` de todo objeto do JSON; devolve quantos trocou.
fn trocar_unidade(v: &mut serde_json::Value, nova: i64) -> usize {
    match v {
        serde_json::Value::Object(m) => {
            let mut n = 0;
            if let Some(u) = m.get_mut("unidade") {
                *u = serde_json::Value::from(nova);
                n += 1;
            }
            for filho in m.values_mut() {
                n += trocar_unidade(filho, nova);
            }
            n
        }
        serde_json::Value::Array(a) => a.iter_mut().map(|f| trocar_unidade(f, nova)).sum(),
        _ => 0,
    }
}

#[test]
fn cota_acompanha_depois_de_salvar_e_reabrir() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    let texto = serde_json::to_string(&b.projeto).expect("salva");
    b.projeto = serde_json::from_str(&texto).expect("reabre");
    b.planta.invalidar();
    let textos = mover_porta(&mut b, porta, 200.0);
    assert!(tem(&textos, "2125"), "{textos:?}");
    assert_eq!(medidas_religadas(&b), vec![2125]);
}

#[test]
fn cota_antiga_sem_objeto_nao_muda() {
    let (mut b, _amb, porta) = cena();
    // Origens em pontos vazios da planta: a cota não liga a nada.
    b.digitar("DLI");
    b.clicar(p(6000.0, 500.0));
    b.clicar(p(6000.0, 900.0));
    b.clicar(p(6500.0, 1200.0));
    assert_eq!(medidas_gravadas(&b).len(), 1);
    mover_porta(&mut b, porta, 200.0);
    assert!(
        !b.planta.desenho_livre_esta_religado(),
        "sem objeto, nada é religado"
    );
}

#[test]
fn cota_na_vista_de_planta_acompanha_e_a_prancha_tambem() {
    let (mut b, _amb, porta) = cena();
    // Uma vista de planta do nível do ambiente (1:50), aberta como alvo da planta.
    let vista = b
        .projeto
        .transacao("vista", |tx| {
            Ok(tx.inserir(DefinicaoDeVista::nova(
                "Planta",
                EscalaDaVista::nova(50).expect("escala"),
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )))
        })
        .expect("vista")
        .0;
    b.com(|pl, m| {
        pl.definir_alvo(AlvoDaEdicao::Vista {
            vista,
            denominador: 50,
        });
        pl.enquadrar_tudo(m);
    });
    b.digitar("DLI");
    b.clicar(p(75.0, 75.0));
    b.clicar(p(2000.0, 75.0));
    b.clicar(p(1000.0, 600.0));
    let gravado = |b: &Banca| {
        let (_, d) = b
            .projeto
            .vista()
            .desenho_da_vista(vista)
            .expect("o desenho da vista");
        medidas_do(&d.documento.modelo)
    };
    assert_eq!(gravado(&b), vec![1925]);

    // A porta anda 200 mm: a vista da planta mostra 2125 (o quadro) e a prancha também.
    let textos = mover_porta(&mut b, porta, 200.0);
    assert!(tem(&textos, "2125"), "{textos:?}");
    assert_eq!(gravado(&b), vec![1925], "o gravado não muda");
    let prancha =
        cad2d::prancha::gerar_documentos_da_vista(&b.projeto, vista, LimitesDaVista::default());
    let livre = prancha.livre.expect("a vista tem desenho livre");
    assert_eq!(medidas_do(&livre.modelo), vec![2125]);
}

/// As alças da seleção de agora (a cota selecionada por um clique na linha dela).
fn alcas(b: &mut Banca) -> Vec<(f64, f64)> {
    b.com(|pl, m| pl.alcas_da_selecao(m))
        .iter()
        .map(|a| (a.alca.ponto.x, a.alca.ponto.y))
        .collect()
}

fn tem_alca_em(pontos: &[(f64, f64)], x: f64, y: f64) -> bool {
    pontos
        .iter()
        .any(|(px, py)| (px - x).abs() < 1e-6 && (py - y).abs() < 1e-6)
}

/// As pontas (1ª e 2ª origem) da única cota do desenho livre: ligadas a objeto ou não.
fn pontas_da_unica_cota(b: &Banca) -> Vec<bool> {
    pontas_da_unica_cota_de(desenho_livre(&b.projeto))
}

/// As pontas da única cota de `documento`.
fn pontas_da_unica_cota_de(documento: &modelo::Documento2D) -> Vec<bool> {
    let cotas: Vec<_> = documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(cotas.len(), 1, "uma cota só");
    vec![
        cotas[0].ligacoes[0].objeto.is_some(),
        cotas[0].ligacoes[1].objeto.is_some(),
    ]
}

/// Quantas pontas da cota gravada (a 1ª e a 2ª origem) estão ligadas a objeto.
fn pontas_ligadas(b: &Banca, medida: i64) -> Vec<bool> {
    let (_, c) = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.medida.round() as i64 == medida => Some((e, c)),
            _ => None,
        })
        .expect("a cota gravada");
    vec![
        c.ligacoes[0].objeto.is_some(),
        c.ligacoes[1].objeto.is_some(),
    ]
}

#[test]
fn comando_depois_da_porta_grava_a_cota_religada_num_passo_so() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    mover_porta(&mut b, porta, 200.0);
    let antes = b.passos_de_desfazer();
    b.digitar_tudo(&["L", "0,500", "100,500", ""]);
    // O comando grava a cota já religada (2125) no mesmo passo de desfazer da linha.
    assert_eq!(medidas_gravadas(&b), vec![2125]);
    assert_eq!(b.passos_de_desfazer(), antes + 1);
    // Ctrl+Z desfaz a linha e a religação; a tela continua mostrando 2125 (a porta segue em 2200).
    b.tecla(TeclaDeComando::CtrlZ);
    let textos = textos_do_quadro(&mut b);
    assert!(tem(&textos, "2125"), "{textos:?}");
    assert_eq!(medidas_gravadas(&b), vec![1925]);
}

#[test]
fn comando_recusado_depois_da_porta_nao_grava_nada() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    mover_porta(&mut b, porta, 200.0);
    let passos = b.passos_de_desfazer();
    let gravado = medidas_gravadas(&b);
    // Linha de comprimento zero: o comando é recusado.
    b.digitar_tudo(&["L", "500,500", "500,500", ""]);
    assert_eq!(b.passos_de_desfazer(), passos, "histórico igual");
    assert_eq!(
        medidas_gravadas(&b),
        gravado,
        "nada gravado, nem a religação"
    );
}

#[test]
fn alcas_da_cota_seguem_a_porta_e_a_alca_da_linha_nao_solta() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    mover_porta(&mut b, porta, 200.0);
    b.clicar(p(1000.0, 600.0));
    let pontos = alcas(&mut b);
    assert!(tem_alca_em(&pontos, 75.0, 75.0), "{pontos:?}");
    assert!(tem_alca_em(&pontos, 2200.0, 75.0), "{pontos:?}");
    // Arrasta a alça da linha de cota (para cima, a 300 mm): a medida fica, e as duas pontas seguem
    // ligadas. A porta anda mais 100: a cota vai a 2225.
    let linha = pontos
        .iter()
        .copied()
        .find(|(_, y)| (y - 600.0).abs() < 1e-6)
        .expect("a alça da linha de cota");
    b.arrastar(p(linha.0, linha.1), p(linha.0, linha.1 + 300.0));
    assert_eq!(medidas_gravadas(&b), vec![2125]);
    assert_eq!(pontas_ligadas(&b, 2125), vec![true, true]);
    mover_porta(&mut b, porta, 100.0);
    assert_eq!(medidas_religadas(&b), vec![2225]);
}

#[test]
fn arrastar_a_segunda_origem_solta_so_ela() {
    let (mut b, _amb, _porta) = cena();
    cota_da_porta(&mut b);
    b.clicar(p(1000.0, 600.0));
    let pontos = alcas(&mut b);
    assert!(tem_alca_em(&pontos, 2000.0, 75.0), "{pontos:?}");
    b.arrastar(p(2000.0, 75.0), p(3000.0, 75.0));
    // O destino (3000, 75) é capturado pela planta (a outra borda da porta, em 2900): o que importa
    // aqui é só a ligação da ponta arrastada, que fica solta, e a da outra, que segue ligada.
    assert_eq!(pontas_da_unica_cota(&b), vec![true, false]);
}

#[test]
fn mover_so_a_linha_da_cota_nao_solta_nada() {
    let (mut b, _amb, _porta) = cena();
    cota_da_porta(&mut b);
    b.clicar(p(1000.0, 600.0));
    let linha = alcas(&mut b)
        .into_iter()
        .find(|(_, y)| (y - 600.0).abs() < 1e-6)
        .expect("a alça da linha");
    b.arrastar(p(linha.0, linha.1), p(linha.0, linha.1 + 300.0));
    assert_eq!(pontas_ligadas(&b, 1925), vec![true, true]);
}

/// A cota da porta, selecionada, e a sequência do `MOVE` dela 500 mm para cima.
fn mover_cota_500_para_cima(b: &mut Banca) {
    b.clicar(p(1000.0, 600.0));
    b.digitar("M");
    b.digitar("");
    b.clicar(p(1000.0, 600.0));
    b.clicar(p(1000.0, 1100.0));
}

#[test]
fn mover_a_cota_inteira_solta_e_nao_volta_quando_a_porta_anda() {
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    mover_cota_500_para_cima(&mut b);
    // Mede o mesmo, ficou no lugar novo e solta.
    assert_eq!(medidas_gravadas(&b), vec![1925]);
    assert_eq!(
        pontas_da_unica_cota(&b),
        vec![false, false],
        "{}",
        b.mensagens()
    );
    // A porta anda: a cota solta não volta para o lugar antigo.
    mover_porta(&mut b, porta, 200.0);
    assert!(!b.planta.desenho_livre_esta_religado());
    assert_eq!(medidas_gravadas(&b), vec![1925]);
}

#[test]
fn copiar_a_cota_deixa_a_copia_solta_e_a_original_ligada() {
    let (mut b, _amb, _porta) = cena();
    cota_da_porta(&mut b);
    b.clicar(p(1000.0, 600.0));
    b.digitar("CO");
    b.digitar("");
    b.clicar(p(1000.0, 600.0));
    b.clicar(p(1000.0, 1100.0));
    // A cópia fica marcada até o Enter (Sair): só então grava.
    b.digitar("");
    let cotas: Vec<Vec<bool>> = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(vec![
                c.ligacoes[0].objeto.is_some(),
                c.ligacoes[1].objeto.is_some(),
            ]),
            _ => None,
        })
        .collect();
    assert_eq!(cotas.len(), 2, "{cotas:?} {}", b.mensagens());
    assert!(cotas.contains(&vec![true, true]), "{cotas:?}");
    assert!(cotas.contains(&vec![false, false]), "{cotas:?}");
}

#[test]
fn clicar_na_cota_na_posicao_nova_seleciona_e_apagar_a_apaga() {
    let (mut b, _amb, _porta) = cena();
    cota_da_porta(&mut b);
    mover_cota_500_para_cima(&mut b);
    // Na posição nova (linha em y = 1100) a cota é selecionada; na velha, não.
    b.clicar(p(1000.0, 1100.0));
    assert!(
        !alcas(&mut b).is_empty(),
        "a cota na posição nova seleciona"
    );
    b.clicar(p(1000.0, 600.0));
    assert!(alcas(&mut b).is_empty(), "a posição velha não acha a cota");
    // Apagar: a cota some.
    b.clicar(p(1000.0, 1100.0));
    b.digitar("E");
    b.digitar("");
    let cotas = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .count();
    assert_eq!(cotas, 0, "{}", b.mensagens());
}

/// Abre uma vista de planta do nível do ambiente (1:50) como alvo da planta.
fn abrir_vista(b: &mut Banca) -> Id<DefinicaoDeVista> {
    let vista = b
        .projeto
        .transacao("vista", |tx| {
            Ok(tx.inserir(DefinicaoDeVista::nova(
                "Planta",
                EscalaDaVista::nova(50).expect("escala"),
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )))
        })
        .expect("vista")
        .0;
    b.com(|pl, m| {
        pl.definir_alvo(AlvoDaEdicao::Vista {
            vista,
            denominador: 50,
        });
        pl.enquadrar_tudo(m);
    });
    vista
}

/// As medidas das cotas do desenho da vista, como estão gravadas.
fn medidas_da_vista(b: &Banca, vista: Id<DefinicaoDeVista>) -> Vec<i64> {
    let (_, d) = b
        .projeto
        .vista()
        .desenho_da_vista(vista)
        .expect("o desenho da vista");
    medidas_do(&d.documento.modelo)
}

#[test]
fn na_vista_de_planta_a_linha_grava_a_cota_religada_e_o_desfazer_mantem_a_tela() {
    let (mut b, _amb, porta) = cena();
    let vista = abrir_vista(&mut b);
    cota_da_porta(&mut b);
    assert_eq!(medidas_da_vista(&b, vista), vec![1925]);
    mover_porta(&mut b, porta, 200.0);
    b.digitar_tudo(&["L", "0,500", "100,500", ""]);
    assert_eq!(medidas_da_vista(&b, vista), vec![2125]);
    b.tecla(TeclaDeComando::CtrlZ);
    let textos = textos_do_quadro(&mut b);
    assert!(tem(&textos, "2125"), "{textos:?}");
}

#[test]
fn na_vista_de_planta_as_alcas_seguem_a_porta_e_a_linha_nao_solta() {
    let (mut b, _amb, porta) = cena();
    let vista = abrir_vista(&mut b);
    cota_da_porta(&mut b);
    mover_porta(&mut b, porta, 200.0);
    b.clicar(p(1000.0, 600.0));
    let pontos = alcas(&mut b);
    assert!(tem_alca_em(&pontos, 75.0, 75.0), "{pontos:?}");
    assert!(tem_alca_em(&pontos, 2200.0, 75.0), "{pontos:?}");
    let linha = pontos
        .iter()
        .copied()
        .find(|(_, y)| (y - 600.0).abs() < 1e-6)
        .expect("a alça da linha de cota");
    b.arrastar(p(linha.0, linha.1), p(linha.0, linha.1 + 300.0));
    assert_eq!(medidas_da_vista(&b, vista), vec![2125]);
    let (_, d) = b
        .projeto
        .vista()
        .desenho_da_vista(vista)
        .expect("o desenho da vista");
    assert_eq!(pontas_da_unica_cota_de(&d.documento), vec![true, true]);
}

/// As entidades selecionadas (o que o quadro mostra como selecionado).
fn selecionadas(b: &mut Banca) -> usize {
    b.com(|pl, m| pl.quadro(m).selecionadas.len())
}

#[test]
fn desfazer_a_linha_tira_a_selecao_mesmo_com_cota_ligada() {
    // Item 1 da revisão: a seleção é filtrada pelo documento gravado, não pelo religado do cache.
    let (mut b, _amb, _porta) = cena();
    cota_da_porta(&mut b);
    b.digitar_tudo(&["L", "0,500", "100,500", ""]);
    b.clicar(p(50.0, 500.0));
    assert_eq!(selecionadas(&mut b), 1, "a linha é selecionada");
    b.tecla(TeclaDeComando::CtrlZ);
    assert_eq!(
        selecionadas(&mut b),
        0,
        "a linha desfeita não fica selecionada"
    );
}

#[test]
fn cota_num_vista_de_corte_gravada_nao_liga_e_avisa() {
    // Item 2 da revisão: a cota só liga onde se religa (o livre do projeto ou uma vista de planta).
    let (mut b, _amb, _porta) = cena();
    let corte = b
        .projeto
        .transacao("corte", |tx| {
            Ok(tx.inserir(modelo::Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Corte AA".into(),
                documento: modelo::Documento2D::novo(),
                origem: OrigemDesenho::VistaDeCorte,
            }))
        })
        .expect("o corte")
        .0;
    b.com(|pl, _m| pl.escolher_desenho(Some(corte)));
    cota_da_porta(&mut b);
    assert!(
        b.mensagens()
            .contains("Cota solta: não acompanha o projeto."),
        "{}",
        b.mensagens()
    );
    let d = b.projeto.desenhos().obter(corte).expect("o corte");
    let ligada = d.documento.modelo.iter().any(|e| match &e.forma {
        Forma2D::Cota(c) => c.ligacoes.iter().any(|l| l.objeto.is_some()),
        _ => false,
    });
    assert!(!ligada, "a cota do corte não liga a objeto");
}

#[test]
fn ponto_de_entidade_do_livre_nao_avisa_cota_solta() {
    // Item 6 da revisão: a cota se liga à linha (entidade do desenho livre) no ponto dela, e o aviso
    // "Cota solta" não faz sentido.
    let (mut b, _amb, _porta) = cena();
    b.digitar_tudo(&["L", "1037.5,75", "1037.5,500", ""]);
    b.digitar("DLI");
    b.clicar(p(1037.5, 75.0));
    b.clicar(p(1500.0, 1500.0));
    b.clicar(p(1200.0, 2000.0));
    assert!(!b.mensagens().contains("Cota solta"), "{}", b.mensagens());
    let ligada_a_linha = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .any(|e| match &e.forma {
            Forma2D::Cota(c) => c.ligacoes[0].entidade.is_some(),
            _ => false,
        });
    assert!(ligada_a_linha, "a cota se liga à linha");
}

#[test]
fn linha_de_chamada_nova_seleciona_e_apagar_pela_posicao_nova() {
    // Item 3 da revisão: a seleção e o apagar acham a cota na posição nova (a linha de chamada em
    // x = 2200), não na velha (x = 2000).
    let (mut b, _amb, porta) = cena();
    cota_da_porta(&mut b);
    mover_porta(&mut b, porta, 200.0);
    b.clicar(p(2200.0, 300.0));
    assert!(
        !alcas(&mut b).is_empty(),
        "a linha de chamada nova seleciona a cota"
    );
    b.clicar(p(2000.0, 300.0));
    assert!(alcas(&mut b).is_empty(), "a posição velha não seleciona");
    b.clicar(p(2200.0, 300.0));
    b.digitar("E");
    b.digitar("");
    let cotas = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .count();
    assert_eq!(cotas, 0, "{}", b.mensagens());
}

#[test]
fn cota_numa_elevacao_fica_solta_e_avisa() {
    // Item 7 da revisão: numa vista de elevação a cota não liga a objeto, e a pessoa é avisada.
    let (mut b, _amb, _porta) = cena();
    // A parede W1, de (0,0) a (5000,0). Não se pega a primeira do iter: a ordem dos Ids não é fixa.
    let parede = b
        .projeto
        .paredes()
        .iter()
        .find(|(_, p)| p.inicio.x == 0.0 && p.fim.x == 5000.0 && p.fim.y == 0.0)
        .map(|(id, _)| id)
        .expect("a parede W1");
    let vista = b
        .projeto
        .transacao("elevacao", |tx| {
            Ok(tx.inserir(DefinicaoDeVista::nova(
                "Elevação Sul",
                EscalaDaVista::nova(50).expect("escala"),
                TipoDaVista::Elevacao {
                    parede,
                    olhando_para: DirecaoCardeal::Sul,
                },
            )))
        })
        .expect("a vista")
        .0;
    b.com(|pl, m| {
        pl.definir_alvo(AlvoDaEdicao::Vista {
            vista,
            denominador: 50,
        });
        pl.enquadrar_tudo(m);
    });
    let (_, docs) =
        cad2d::prancha::estado_e_documentos_da_vista(&b.projeto, vista, LimitesDaVista::default());
    // A linha horizontal mais comprida da elevação: os cliques caem nas pontas dela.
    let (x0, x1, y) = docs
        .gerada
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) if (l.inicio.y - l.fim.y).abs() < 1e-6 => {
                Some((l.inicio.x, l.fim.x, l.inicio.y))
            }
            _ => None,
        })
        .max_by(|u, v| (u.1 - u.0).abs().total_cmp(&(v.1 - v.0).abs()))
        .expect("uma linha horizontal na elevação");
    b.digitar("DLI");
    b.clicar(p(x0, y));
    b.clicar(p(x1, y));
    b.clicar(p(x0, y + 300.0));
    assert!(
        b.mensagens()
            .contains("Cota solta: não acompanha o projeto."),
        "{}",
        b.mensagens()
    );
    let (_, d) = b
        .projeto
        .vista()
        .desenho_da_vista(vista)
        .expect("o desenho da vista");
    assert_eq!(pontas_da_unica_cota_de(&d.documento), vec![false, false]);
}

#[test]
fn cota_no_meio_da_linha_livre_avisa_cota_solta() {
    // Item 1 da 2ª revisão: a linha não tem ponto no meio. A cota não liga a ela e a pessoa é avisada.
    let (mut b, _amb, _porta) = cena();
    b.digitar_tudo(&["L", "75,75", "2000,75", ""]);
    b.digitar("DLI");
    b.clicar(p(1037.5, 75.0));
    b.clicar(p(1500.0, 1500.0));
    b.clicar(p(1200.0, 2000.0));
    let cotas = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .count();
    assert_eq!(cotas, 1, "a cota foi criada");
    assert!(
        b.mensagens()
            .contains("Cota solta: não acompanha o projeto."),
        "{}",
        b.mensagens()
    );
}

#[test]
fn cota_na_ponta_da_linha_livre_nao_avisa() {
    // Item 1 da 2ª revisão: na ponta da linha a cota liga a ela, e não há o que avisar.
    let (mut b, _amb, _porta) = cena();
    b.digitar_tudo(&["L", "75,75", "2000,75", ""]);
    b.digitar("DLI");
    b.clicar(p(75.0, 75.0));
    b.clicar(p(1500.0, 1500.0));
    b.clicar(p(1200.0, 2000.0));
    assert!(!b.mensagens().contains("Cota solta"), "{}", b.mensagens());
    let ligada_a_linha = desenho_livre(&b.projeto)
        .modelo
        .iter()
        .any(|e| match &e.forma {
            Forma2D::Cota(c) => c.ligacoes[0].entidade.is_some(),
            _ => false,
        });
    assert!(ligada_a_linha, "a cota liga à linha na ponta");
}

#[test]
fn alca_numa_vista_indisponivel_recusa_e_nao_grava() {
    // Item 2 da 2ª revisão: a elevação da W1 some quando a W1 é apagada. A alça da linha livre da
    // vista recusa, sem gravar nada e sem passo novo de desfazer.
    let (mut b, _amb, porta) = cena();
    let parede = b
        .projeto
        .paredes()
        .iter()
        .find(|(_, p)| p.inicio.x == 0.0 && p.fim.x == 5000.0 && p.fim.y == 0.0)
        .map(|(id, _)| id)
        .expect("a parede W1");
    let vista = b
        .projeto
        .transacao("elevacao", |tx| {
            Ok(tx.inserir(DefinicaoDeVista::nova(
                "Elevação Sul",
                EscalaDaVista::nova(50).expect("escala"),
                TipoDaVista::Elevacao {
                    parede,
                    olhando_para: DirecaoCardeal::Sul,
                },
            )))
        })
        .expect("a vista")
        .0;
    b.com(|pl, m| {
        pl.definir_alvo(AlvoDaEdicao::Vista {
            vista,
            denominador: 50,
        });
        pl.enquadrar_tudo(m);
    });
    b.digitar_tudo(&["L", "100,100", "1000,100", ""]);
    b.com(|pl, m| {
        // A porta é da W1: apaga-se junto, como o programa faz ao apagar a parede.
        m.transacao("apagar a W1", |tx| {
            tx.remover(porta)?;
            tx.remover(parede).map(|_| ())
        })
        .expect("apagar a parede");
        m.versao = proxima_versao();
        pl.quadro(m);
    });
    b.clicar(p(500.0, 100.0));
    assert_eq!(selecionadas(&mut b), 1);
    let pontos = alcas(&mut b);
    assert!(tem_alca_em(&pontos, 1000.0, 100.0), "{pontos:?}");
    let antes = b
        .projeto
        .vista()
        .desenho_da_vista(vista)
        .expect("o desenho da vista")
        .1
        .documento
        .clone();
    let passos = b.passos_de_desfazer();
    b.arrastar(p(1000.0, 100.0), p(1200.0, 300.0));
    assert!(
        b.mensagens().contains("está indisponível"),
        "{}",
        b.mensagens()
    );
    let depois = &b
        .projeto
        .vista()
        .desenho_da_vista(vista)
        .expect("o desenho da vista")
        .1
        .documento;
    assert!(antes == *depois, "o documento não pode mudar");
    assert_eq!(b.passos_de_desfazer(), passos);
}
