//! Seleção (`cad2d::selecao`): porte de `teste.selecao.pas` e da parte de seleção de
//! `teste.edicao.pas`, mais os casos S1 a S5 da especificação de comportamento.
//!
//! A referência é o AutoCAD 2020: `autocad-2020-cad20-resultado.txt` e `...cad21-resultado.txt`
//! trazem o que `ssget "_W"` e `"_C"` devolveram para cada caso.

mod comum;

use std::time::Instant;

use cad2d::documento::{
    Bloco, Camada, Documento2D, Entidade2D, Forma2D, Id, Insercao, Linha, Ponto2D, Propriedades,
    Vetor3D,
};
use cad2d::exibicao::{CorExibicao, Exibicao, FormaPrimitiva, OpcoesExibicao, Primitiva};
use cad2d::indice::IndiceEntidades;
use cad2d::selecao::{
    Cenario, LIMITE_ENTIDADES_COM_ALCAS, RetanguloSelecao, Selecao, caixa_da_primitiva,
    distancia_da_primitiva, e_cruzada, primitiva_cruza, primitiva_dentro,
};

use comum::{doc, gravar};

fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

fn montar(d: &Documento2D) -> Exibicao {
    Exibicao::montar(d, &OpcoesExibicao::default())
}

fn montar_folha(d: &Documento2D, n: usize) -> Exibicao {
    Exibicao::montar_folha(d, &d.folhas[n], &OpcoesExibicao::default())
}

fn primitiva(forma: FormaPrimitiva) -> Primitiva {
    Primitiva {
        camada: "0".into(),
        cor: CorExibicao::de_aci(7),
        espessura: 25,
        origem: Some(Id::novo()),
        recorte: None,
        forma,
    }
}

fn segmento(x1: f64, y1: f64, x2: f64, y2: f64) -> Primitiva {
    primitiva(FormaPrimitiva::Segmento {
        a: pt(x1, y1),
        b: pt(x2, y2),
    })
}

fn linha_vertical(x: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x, 0.0, 0.0),
        fim: Vetor3D::novo(x, 5.0, 0.0),
    }))
}

/// "x,y" com ponto decimal.
fn ler_ponto(s: &str) -> Ponto2D {
    let (x, y) = s.split_once(',').expect("x,y");
    pt(x.parse().expect("x"), y.parse().expect("y"))
}

/// Índices no modelo, em ordem crescente, no formato do arquivo do AutoCAD (`"4 5 "`).
fn ordinais(d: &Documento2D, achadas: &[Id<Entidade2D>]) -> String {
    let mut s = String::new();
    for (k, e) in d.modelo.iter().enumerate() {
        if achadas.contains(&e.id) {
            s.push_str(&format!("{k} "));
        }
    }
    s
}

/// Todos os casos de um arquivo de resultado do AutoCAD. A lista `conhecidas` é exata: diferença
/// fora dela falha, e conhecida que passa a bater também falha (para sair da lista).
fn comparar(cad: &str, conhecidas: &[&str], n_casos: usize) {
    let d = doc(&format!("autocad-2020-{cad}-r2018.dxf"));
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    let texto =
        std::fs::read_to_string(comum::pasta().join(format!("autocad-2020-{cad}-resultado.txt")))
            .expect("resultado");
    let mut casos = 0;
    let mut diferencas: Vec<String> = Vec::new();
    let mut mensagens = String::new();
    for linha in texto.lines() {
        let c: Vec<&str> = linha.split(';').collect();
        if c.len() < 6 || (c[1] != "W" && c[1] != "C") {
            continue;
        }
        casos += 1;
        let achadas = cenario.entidades_na_janela(ler_ponto(c[2]), ler_ponto(c[3]), c[1] == "C");
        let nossa = ordinais(&d, &achadas);
        if nossa != c[4] {
            diferencas.push(c[0].to_owned());
            mensagens.push_str(&format!(
                "\n  {}: AutoCAD [{}], programa [{nossa}]",
                c[0], c[4]
            ));
        }
    }
    assert_eq!(casos, n_casos, "casos no arquivo");
    assert_eq!(
        diferencas.join(" "),
        conhecidas.join(" "),
        "diferenças:{mensagens}"
    );
}

/// Entidade de linha numa camada.
fn linha_na_camada(x: f64, camada: &str) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x, 0.0, 0.0),
            fim: Vetor3D::novo(x, 5.0, 0.0),
        }),
        Propriedades {
            camada: camada.to_owned(),
            ..Propriedades::default()
        },
    )
}

/// A `ordem`-ésima cota do modelo (contando de 1).
fn cota_n(d: &Documento2D, k: usize) -> Id<Entidade2D> {
    d.modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .nth(k - 1)
        .map(|e| e.id)
        .unwrap_or_else(|| panic!("cota {k} não existe"))
}

fn centro_da_caixa(p: &Primitiva) -> Ponto2D {
    let (mn, mx) = caixa_da_primitiva(p).expect("caixa");
    pt((mn.x + mx.x) / 2.0, (mn.y + mx.y) / 2.0)
}

// ---------------------------------------------------------------------------------------
// teste.selecao.pas
// ---------------------------------------------------------------------------------------

/// teste.selecao.pas: `JanelaECruzadaComoAutoCadCad20`. As duas diferenças são as do original:
/// `linha_w_quase` (a linha sai 0,001 da janela, 0,03 pixel, e o AutoCAD aceita; aqui é exato) e
/// `texto_w_caixa` (a janela é justa na caixa das letras do AutoCAD; a nossa caixa começa no ponto
/// de inserção, 0,33 antes).
// Pascal: TTesteSelecao.JanelaECruzadaComoAutoCadCad20
#[test]
fn janela_e_cruzada_como_autocad_cad20() {
    comparar("cad20", &["linha_w_quase", "texto_w_caixa"], 47);
}

/// teste.selecao.pas: `CruzadaNoTextoComoAutoCadCad21`. Texto TTF e SHX, TEXT e MTEXT. Conhecidas:
/// a janela toca a borda da caixa num canto ou lado sem traço; o AutoCAD não seleciona e o
/// programa sim (12 dos 28 casos, as mesmas do original).
// Pascal: TTesteSelecao.CruzadaNoTextoComoAutoCadCad21
#[test]
fn cruzada_no_texto_como_autocad_cad21() {
    comparar(
        "cad21",
        &[
            "TTF0_canto_vazio_da_caixa",
            "TTF0_lado_da_caixa_vazio",
            "TTF1_canto_vazio_da_caixa",
            "TTF1_faixa_baixo_vazio",
            "TTF2_canto_vazio_da_caixa",
            "TTFM_lado_vazio",
            "SHX0_canto_vazio_da_caixa",
            "SHX0_lado_da_caixa_vazio",
            "SHX1_canto_vazio_da_caixa",
            "SHX1_faixa_baixo_vazio",
            "SHX2_canto_vazio_da_caixa",
            "SHXM_lado_vazio",
        ],
        28,
    );
}

/// teste.selecao.pas: `SentidoDoArrastoDecideOModo`.
// Pascal: TTesteSelecao.SentidoDoArrastoDecideOModo
#[test]
fn sentido_do_arrasto_decide_o_modo() {
    assert!(
        !e_cruzada(pt(0.0, 0.0), pt(5.0, -5.0)),
        "para a direita, descendo"
    );
    assert!(
        !e_cruzada(pt(0.0, 0.0), pt(5.0, 5.0)),
        "para a direita, subindo"
    );
    assert!(
        e_cruzada(pt(0.0, 0.0), pt(-5.0, -5.0)),
        "para a esquerda, descendo"
    );
    assert!(
        e_cruzada(pt(0.0, 0.0), pt(-5.0, 5.0)),
        "para a esquerda, subindo"
    );
    assert!(
        !e_cruzada(pt(0.0, 0.0), pt(0.0, 5.0)),
        "na vertical é janela"
    );
}

/// teste.selecao.pas: `CantosEmQualquerOrdem`.
// Pascal: TTesteSelecao.CantosEmQualquerOrdem
#[test]
fn cantos_em_qualquer_ordem() {
    let p = segmento(1.0, 1.0, 9.0, 4.0);
    let cantos = [
        (pt(0.0, 0.0), pt(10.0, 5.0)),
        (pt(10.0, 5.0), pt(0.0, 0.0)),
        (pt(0.0, 5.0), pt(10.0, 0.0)),
        (pt(10.0, 0.0), pt(0.0, 5.0)),
    ];
    for (k, (a, b)) in cantos.iter().enumerate() {
        let r = RetanguloSelecao::de(*a, *b);
        assert!(primitiva_dentro(&p, &r), "dentro {k}");
        assert!(primitiva_cruza(&p, &r), "cruza {k}");
    }
    // Atravessa sem ponta dentro; e passa perto do canto sem tocar (a caixa envolvente toca).
    let r = RetanguloSelecao::de(pt(0.0, 0.0), pt(10.0, 5.0));
    assert!(
        primitiva_cruza(&segmento(-5.0, 2.0, 15.0, 3.0), &r),
        "atravessa"
    );
    assert!(
        !primitiva_dentro(&segmento(-5.0, 2.0, 15.0, 3.0), &r),
        "atravessa não é dentro"
    );
    assert!(
        !primitiva_cruza(&segmento(8.0, 10.0, 15.0, 3.0), &r),
        "passa do lado do canto"
    );
}

/// Arco de 350 a 10 graus: passa pelo quadrante 0, e a caixa tem de contar isso.
/// teste.selecao.pas: `ArcoQuePassaDoZero`.
// Pascal: TTesteSelecao.ArcoQuePassaDoZero
#[test]
fn arco_que_passa_do_zero() {
    let p = primitiva(FormaPrimitiva::Arco {
        centro: pt(0.0, 0.0),
        raio: 10.0,
        angulo_inicio: 350.0,
        angulo_fim: 10.0,
        circulo: false,
    });
    let (mn, mx) = caixa_da_primitiva(&p).expect("caixa");
    assert!((mx.x - 10.0).abs() < 1e-9, "x máximo {}", mx.x);
    assert!(
        (mn.x - 10.0 * 10.0_f64.to_radians().cos()).abs() < 1e-9,
        "x mínimo {}",
        mn.x
    );
    let r = |a, b, c, d| RetanguloSelecao::de(pt(a, b), pt(c, d));
    assert!(!primitiva_dentro(&p, &r(9.0, -3.0, 9.9, 3.0)), "bojo fora");
    assert!(
        primitiva_dentro(&p, &r(9.0, -3.0, 10.0, 3.0)),
        "todo dentro"
    );
    assert!(
        primitiva_cruza(&p, &r(9.95, -1.0, 11.0, 1.0)),
        "cruza só o bojo"
    );
    assert!(
        !primitiva_cruza(&p, &r(-11.0, -1.0, -9.0, 1.0)),
        "lado oposto do círculo"
    );
}

/// teste.selecao.pas: `PoligonoComFuro`.
// Pascal: TTesteSelecao.PoligonoComFuro
#[test]
fn poligono_com_furo() {
    let p = primitiva(FormaPrimitiva::Poligono {
        pontos: vec![
            pt(0.0, 0.0),
            pt(30.0, 0.0),
            pt(30.0, 30.0),
            pt(0.0, 30.0),
            pt(10.0, 10.0),
            pt(20.0, 10.0),
            pt(20.0, 20.0),
            pt(10.0, 20.0),
        ],
        inicio_aneis: vec![0, 4],
    });
    let r = |a, b, c, d| RetanguloSelecao::de(pt(a, b), pt(c, d));
    assert!(
        primitiva_cruza(&p, &r(2.0, 2.0, 4.0, 4.0)),
        "na parte cheia"
    );
    assert!(!primitiva_cruza(&p, &r(13.0, 13.0, 17.0, 17.0)), "no furo");
    assert!(
        primitiva_cruza(&p, &r(9.0, 13.0, 11.0, 17.0)),
        "na borda do furo"
    );
    assert!(
        !primitiva_dentro(&p, &r(-1.0, -1.0, 29.0, 31.0)),
        "não é tudo"
    );
    assert!(primitiva_dentro(&p, &r(-1.0, -1.0, 31.0, 31.0)), "tudo");
}

/// Conteúdo da janela do papel (`origem == None`) não se seleciona, nem por janela nem na mira.
/// teste.selecao.pas: `SemOrigemNaoSeleciona`.
// Pascal: TTesteSelecao.SemOrigemNaoSeleciona
#[test]
fn sem_origem_nao_seleciona() {
    let d = doc("autocad-2020-cad17-r2018.dxf");
    let x = montar_folha(&d, 0);
    let cenario = Cenario::novo(&d, &x);
    let da_folha: Vec<Id<Entidade2D>> = d.folhas[0].entidades.iter().map(|e| e.id).collect();
    let mut sem_origem = 0;
    for pr in &x.primitivas {
        if pr.origem.is_none() {
            sem_origem += 1;
            if let Some((mn, _)) = caixa_da_primitiva(pr) {
                for id in cenario.candidatas_na_mira(mn, 0.01) {
                    assert!(da_folha.contains(&id), "a mira só pega o que é da folha");
                }
            }
        }
    }
    assert!(sem_origem > 0, "a folha tem conteúdo de janela");
    for cruzada in [false, true] {
        let l = cenario.entidades_na_janela(pt(-1e6, -1e6), pt(1e6, 1e6), cruzada);
        assert!(!l.is_empty(), "pega algo");
        for id in l {
            assert!(da_folha.contains(&id), "só da folha");
        }
    }
    // Sem exibição.
    let vazia = Exibicao::nova();
    let nenhuma = Cenario::sem_camadas(&vazia);
    assert!(
        nenhuma
            .entidades_na_janela(pt(0.0, 0.0), pt(1.0, 1.0), true)
            .is_empty()
    );
    assert!(nenhuma.achar_entidade(pt(0.0, 0.0), 1.0).is_none());
    assert!(nenhuma.candidatas_na_mira(pt(0.0, 0.0), 1.0).is_empty());
}

/// teste.selecao.pas: `SomarETirar` (a parte da seleção; "selecionar não modifica" compara o DXF
/// gravado antes e depois).
// Pascal: TTesteSelecao.SomarETirar
#[test]
fn somar_e_tirar() {
    let d = doc("autocad-2020-cad20-r2018.dxf");
    let antes = gravar(&d);
    let (a, b, c) = (d.modelo[0].id, d.modelo[1].id, d.modelo[2].id);
    let mut s = Selecao::nova();
    assert!(s.esta_vazia());
    s.somar(a);
    s.somar(a);
    assert_eq!(s.quantidade(), 1, "não repete");
    assert_eq!(s.unica(), Some(a), "a única");
    s.somar_varias(&[b, a, c]);
    assert_eq!(s.quantidade(), 3);
    assert_eq!(s.unica(), None, "mais de uma");
    assert_eq!(s.ids(), &[a, b, c], "ordem de entrada");
    s.tirar_varias(&[a, c]);
    assert_eq!(s.unica(), Some(b), "sobra a do meio");
    assert!(!s.esta_selecionada(a));
    s.tirar(a);
    assert_eq!(s.quantidade(), 1, "tirar a que não está não muda");
    s.tirar(b);
    assert_eq!(s.quantidade(), 0);
    s.somar_varias(&[a, b]);
    s.definir(Some(c));
    assert!(
        s.quantidade() == 1 && s.unica() == Some(c),
        "atribuir troca tudo"
    );
    s.definir(None);
    assert_eq!(s.quantidade(), 0, "nada limpa");
    assert_eq!(gravar(&d), antes, "selecionar não modifica");
}

/// teste.selecao.pas: `CliqueNaMiraSomaETira`.
// Pascal: TTesteSelecao.CliqueNaMiraSomaETira
#[test]
fn clique_na_mira_soma_e_tira() {
    let d = doc("autocad-2020-cad20-r2018.dxf");
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    let mut s = Selecao::nova();
    let m = |k: usize| d.modelo[k].id;
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(5.0, 0.05), 0.1, false),
        Some(m(0)),
        "L1"
    );
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(5.0, -50.0), 0.1, false),
        Some(m(1)),
        "L2 soma"
    );
    assert_eq!(s.quantidade(), 2);
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(5.0, -25.0), 0.1, false),
        None,
        "vazio"
    );
    assert_eq!(s.quantidade(), 2, "vazio não limpa");
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(5.0, 0.2), 0.1, false),
        None,
        "fora da mira"
    );
    // Uma candidata só, clique repetido: continua selecionada.
    s.clicar_na_mira(&cenario, pt(5.0, -50.0), 0.1, false);
    s.clicar_na_mira(&cenario, pt(5.0, -50.0), 0.1, false);
    assert!(s.esta_selecionada(m(1)), "repetido com uma só");
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(5.0, 0.0), 0.1, true),
        Some(m(0)),
        "Shift tira"
    );
    assert_eq!(s.unica(), Some(m(1)), "sobra a L2");
    s.clicar_na_mira(&cenario, pt(5.0, 0.0), 0.1, true);
    assert_eq!(s.unica(), Some(m(1)), "Shift na que não está não soma");
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(102.0, 3.0), 0.01, false),
        Some(m(2)),
        "texto pela área"
    );
    assert_eq!(
        cenario.candidatas_na_mira(pt(102.0, -2.5), 0.01).len(),
        1,
        "perna da letra"
    );
    assert_eq!(
        cenario.candidatas_na_mira(pt(102.0, -3.5), 0.01).len(),
        0,
        "abaixo da perna"
    );
}

/// Em (240, 20), no cad20, a polilinha e a hachura sólida estão na mesma mira.
/// teste.selecao.pas: `CliqueRepetidoTrocaPelaDeBaixo`.
// Pascal: TTesteSelecao.CliqueRepetidoTrocaPelaDeBaixo
#[test]
fn clique_repetido_troca_pela_de_baixo() {
    let d = doc("autocad-2020-cad20-r2018.dxf");
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    let mut s = Selecao::nova();
    let p = pt(240.0, 20.0);
    let cand = cenario.candidatas_na_mira(p, 0.1);
    assert_eq!(cand.len(), 2, "duas na mira");
    assert_eq!(
        s.clicar_na_mira(&cenario, p, 0.1, false),
        Some(cand[0]),
        "a de cima primeiro"
    );
    assert_eq!(
        s.clicar_na_mira(&cenario, p, 0.1, false),
        Some(cand[1]),
        "a de baixo depois"
    );
    assert_eq!(s.unica(), Some(cand[1]), "só a de baixo");
    assert_eq!(
        s.clicar_na_mira(&cenario, p, 0.1, false),
        Some(cand[0]),
        "volta à de cima"
    );
    assert_eq!(s.unica(), Some(cand[0]), "só a de cima");
    // Outra ação no meio esquece o ciclo.
    s.zerar_ciclo();
    s.clicar_na_mira(&cenario, p, 0.1, false);
    assert_eq!(s.unica(), Some(cand[0]), "sem ciclo, a de cima fica");
    // Com a de baixo já selecionada antes, o ciclo não a tira.
    s.definir(Some(cand[1]));
    s.clicar_na_mira(&cenario, p, 0.1, false);
    assert_eq!(s.quantidade(), 2);
    s.clicar_na_mira(&cenario, p, 0.1, false);
    assert!(s.esta_selecionada(cand[1]), "a que já estava continua");
    // Com a de cima já selecionada antes, o segundo clique chega à de baixo.
    s.definir(Some(cand[0]));
    s.clicar_na_mira(&cenario, p, 0.1, false);
    assert_eq!(
        s.clicar_na_mira(&cenario, p, 0.1, false),
        Some(cand[1]),
        "chega à de baixo"
    );
    assert_eq!(s.quantidade(), 2, "a de cima fica");
    // Tremida menor que meia caixa é o mesmo ponto; maior, é outro.
    s.limpar();
    s.clicar_na_mira(&cenario, p, 0.1, false);
    s.clicar_na_mira(&cenario, pt(p.x + 0.04, p.y), 0.1, false);
    assert_eq!(s.unica(), Some(cand[1]), "tremida troca");
    s.limpar();
    s.clicar_na_mira(&cenario, p, 0.1, false);
    s.clicar_na_mira(&cenario, pt(p.x, p.y - 0.2), 0.1, false);
    assert!(s.esta_selecionada(cand[0]), "outro ponto não troca");
    // Shift tira a de baixo, mesmo com outra (não selecionada) por cima.
    s.definir(Some(cand[1]));
    assert_eq!(
        s.clicar_na_mira(&cenario, p, 0.1, true),
        Some(cand[1]),
        "Shift acha a selecionada"
    );
    assert_eq!(s.quantidade(), 0, "tirou");
}

/// Parte de seleção de `DesfazerTiraDaSelecaoOQueSaiu` (o desfazer em si é da parte B):
/// `FiltrarSelecao` tira o que não está mais no documento.
// Pascal: TTesteSelecao.DesfazerTiraDaSelecaoOQueSaiu (parte da seleção)
#[test]
fn filtrar_tira_da_selecao_o_que_saiu_do_documento() {
    let mut d = doc("autocad-2020-cad20-r2018.dxf");
    let (a, b, c) = (d.modelo[0].id, d.modelo[1].id, d.modelo[2].id);
    let mut s = Selecao::nova();
    s.somar_varias(&[a, b, c]);
    assert!(s.filtrar(&d).is_empty(), "tudo existe");
    assert_eq!(s.quantidade(), 3);
    d.modelo.retain(|e| e.id != a);
    let indice = IndiceEntidades::novo(&d);
    let mut com_indice = s.clone();
    assert_eq!(s.filtrar(&d), vec![a]);
    assert_eq!(s.ids(), &[b, c], "a ordem dos que ficam é a de entrada");
    assert!(!s.esta_selecionada(a));
    assert_eq!(com_indice.filtrar_com_indice(&d, &indice), vec![a]);
    assert_eq!(com_indice.ids(), &[b, c]);
    // Um Id que só existe dentro de um bloco não vale (o original só olha o modelo e as folhas).
    let de_bloco = Id::<Entidade2D>::novo();
    let mut bl = Bloco::novo("B");
    let mut e = linha_vertical(0.0);
    e.id = de_bloco;
    bl.entidades.push(e);
    d.blocos.push(bl);
    s.somar(de_bloco);
    let indice = IndiceEntidades::novo(&d);
    let mut outra = s.clone();
    assert_eq!(s.filtrar(&d), vec![de_bloco]);
    assert_eq!(outra.filtrar_com_indice(&d, &indice), vec![de_bloco]);
}

/// Parte de seleção de `AlcasDeVariasELimite` e `TextoSoMudaComUmaCota` (as alças e o texto são da
/// parte B): o limite de alças e a "única selecionada".
// Pascal: TTesteSelecao.AlcasDeVariasELimite e TTesteSelecao.TextoSoMudaComUmaCota (parte da seleção)
#[test]
fn limite_de_alcas_e_unica_selecionada() {
    assert_eq!(LIMITE_ENTIDADES_COM_ALCAS, 100);
    let ids: Vec<Id<Entidade2D>> = (0..=LIMITE_ENTIDADES_COM_ALCAS)
        .map(|_| Id::novo())
        .collect();
    let mut s = Selecao::nova();
    s.somar_varias(&ids[..LIMITE_ENTIDADES_COM_ALCAS]);
    assert!(s.cabem_alcas(), "no limite ainda cabem");
    assert_eq!(s.ids()[3], ids[3], "a quarta é a quarta");
    s.somar(ids[LIMITE_ENTIDADES_COM_ALCAS]);
    assert!(!s.cabem_alcas(), "acima do limite, nenhuma");
    assert_eq!(
        s.quantidade(),
        LIMITE_ENTIDADES_COM_ALCAS + 1,
        "a seleção continua"
    );
    // Cota e linha selecionadas: não há "única"; tirando a linha, sobra a cota.
    let mut t = Selecao::nova();
    t.somar_varias(&[ids[0], ids[1]]);
    assert_eq!(t.unica(), None);
    t.tirar(ids[1]);
    assert_eq!(t.unica(), Some(ids[0]));
}

/// 20 mil linhas: janela, somar e tirar em lote, apagar todas e desfazer. O limite é folgado (só
/// pega custo quadrático).
/// teste.selecao.pas: `MuitasEntidadesEmTempoLinear` (o apagar e o desfazer entram desde a 3C).
// Pascal: TTesteSelecao.MuitasEntidadesEmTempoLinear
#[test]
fn muitas_entidades_em_tempo_linear() {
    const N: usize = 20_000;
    let mut d = Documento2D::novo();
    for k in 0..N {
        d.modelo.push(linha_vertical(k as f64));
    }
    let x = montar(&d);
    let t = Instant::now();
    let cenario = Cenario::novo(&d, &x);
    let l = cenario.entidades_na_janela(pt(-1.0, -1.0), pt(N as f64, 6.0), false);
    assert_eq!(l.len(), N);
    let mut s = Selecao::nova();
    s.somar_varias(&l);
    assert_eq!(s.quantidade(), N);
    s.tirar_varias(&l);
    assert_eq!(s.quantidade(), 0);
    s.somar_varias(&l);
    assert_eq!(cenario.selecionar_tudo().len(), N);
    // O cruzamento e a mira também.
    assert_eq!(
        cenario
            .entidades_na_janela(pt(-1.0, -1.0), pt(N as f64, 6.0), true)
            .len(),
        N
    );
    assert!(
        s.clicar_na_mira(&cenario, pt(100.0, 2.0), 0.1, false)
            .is_some()
    );
    // Apagar todas (um passo) e desfazer, pela edição de verdade.
    let mut c = comum::edicao::Cena::nova(d.clone());
    let r = c.editar("Apagar", |d| cad2d::edicao::apagar_entidades(d, &s));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(c.doc().modelo.len(), 0);
    assert!(c.desfazer());
    assert_eq!(c.doc().modelo.len(), N);
    let ms = t.elapsed().as_millis();
    assert!(ms < 3000, "levou {ms} ms");
}

// ---------------------------------------------------------------------------------------
// teste.edicao.pas (a parte de seleção)
// ---------------------------------------------------------------------------------------

/// teste.edicao.pas: `ExibicaoSabeAEntidadeDeOrigem`.
// Pascal: TTesteEdicao.ExibicaoSabeAEntidadeDeOrigem
#[test]
fn exibicao_sabe_a_entidade_de_origem() {
    let d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let x = montar(&d);
    let c1 = cota_n(&d, 1);
    let mut com_cota = 0;
    for pr in &x.primitivas {
        let origem = pr.origem.expect("toda primitiva do modelo tem origem");
        assert!(d.modelo.iter().any(|e| e.id == origem), "origem é de topo");
        if origem == c1 {
            com_cota += 1;
        }
    }
    // Linha de cota, duas de chamada, duas setas e o texto.
    assert!(com_cota >= 6, "primitivas da cota 1: {com_cota}");
}

/// teste.edicao.pas: `AcharEntidadePeloPonto`.
// Pascal: TTesteEdicao.AcharEntidadePeloPonto
#[test]
fn achar_entidade_pelo_ponto() {
    let d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let antes = gravar(&d);
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    // Na linha de cota da c1 (y = 30), no texto dela (50, 30) e numa linha de chamada (x = 0).
    assert_eq!(
        cenario.achar_entidade(pt(20.0, 30.2), 1.0),
        Some(cota_n(&d, 1)),
        "linha de cota"
    );
    assert_eq!(
        cenario.achar_entidade(pt(50.0, 30.5), 1.0),
        Some(cota_n(&d, 1)),
        "texto"
    );
    assert_eq!(
        cenario.achar_entidade(pt(0.3, 15.0), 1.0),
        Some(cota_n(&d, 1)),
        "linha de chamada"
    );
    assert_eq!(cenario.achar_entidade(pt(50.0, 10.0), 1.0), None, "vazio");
    assert_eq!(
        cenario.achar_entidade(pt(220.0, 30.0), 1.0),
        Some(cota_n(&d, 2)),
        "cota 2"
    );
    let mut s = Selecao::nova();
    assert_eq!(
        s.selecionar(&cenario, pt(220.0, 30.0), 1.0),
        Some(cota_n(&d, 2)),
        "Selecionar guarda"
    );
    assert_eq!(s.unica(), Some(cota_n(&d, 2)), "seleção");
    s.limpar();
    assert_eq!(s.unica(), None, "limpou");
    assert_eq!(gravar(&d), antes, "selecionar não modifica");
}

/// teste.edicao.pas: `DistanciaDasPrimitivas`.
// Pascal: TTesteEdicao.DistanciaDasPrimitivas
#[test]
fn distancia_das_primitivas() {
    const TOL: f64 = 1e-6;
    let perto = |esperado: f64, atual: f64, nome: &str| {
        assert!(
            (esperado - atual).abs() < TOL,
            "{nome}: esperado {esperado}, veio {atual}"
        );
    };
    let p = segmento(0.0, 0.0, 10.0, 0.0);
    perto(
        2.0,
        distancia_da_primitiva(&p, pt(5.0, 2.0), 0.0),
        "segmento meio",
    );
    perto(
        5.0,
        distancia_da_primitiva(&p, pt(13.0, 4.0), 0.0),
        "segmento ponta",
    );
    let arco = |circulo| {
        primitiva(FormaPrimitiva::Arco {
            centro: pt(0.0, 0.0),
            raio: 10.0,
            angulo_inicio: 0.0,
            angulo_fim: 90.0,
            circulo,
        })
    };
    let a = arco(false);
    perto(
        2.0,
        distancia_da_primitiva(&a, pt(0.0, 12.0), 0.0),
        "arco dentro do ângulo",
    );
    perto(
        10.0_f64.hypot(10.0),
        distancia_da_primitiva(&a, pt(0.0, -10.0), 0.0),
        "arco fora: ponta mais perto",
    );
    perto(
        3.0,
        distancia_da_primitiva(&arco(true), pt(0.0, -7.0), 0.0),
        "círculo",
    );
    let quadrado = primitiva(FormaPrimitiva::Poligono {
        pontos: vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)],
        inicio_aneis: Vec::new(),
    });
    perto(
        0.5,
        distancia_da_primitiva(&quadrado, pt(5.0, 5.0), 0.5),
        "dentro do cheio",
    );
    perto(
        2.0,
        distancia_da_primitiva(&quadrado, pt(12.0, 5.0), 0.5),
        "fora do polígono",
    );
    let texto = primitiva(FormaPrimitiva::Texto(cad2d::exibicao::TextoDesenhado {
        texto: "X".into(),
        base: pt(0.0, 0.0),
        altura: 2.5,
        largura: 10.0,
        rotacao: 90.0,
        espelhado: false,
    }));
    perto(
        0.0,
        distancia_da_primitiva(&texto, pt(-1.0, 5.0), 0.0),
        "dentro do texto girado",
    );
    perto(
        3.0,
        distancia_da_primitiva(&texto, pt(-1.0, 13.0), 0.0),
        "fora do texto girado",
    );
}

/// Arquivo com folha (cad14): numa folha, o que é da folha se seleciona; o conteúdo da janela do
/// papel (modelo visto pela janela) não. teste.edicao.pas: `SelecionarEntidadeDeFolhaDoCad14`
/// (as alças que o original conferia ali são da parte B).
// Pascal: TTesteEdicao.SelecionarEntidadeDeFolhaDoCad14 (parte da seleção)
#[test]
fn selecionar_entidade_de_folha_do_cad14() {
    let d = doc("autocad-2020-cad14-r2018.dxf");
    let antes = gravar(&d);
    assert!(!d.folhas.is_empty(), "tem folha");
    let x = montar_folha(&d, 0);
    let cenario = Cenario::novo(&d, &x);
    let meio = |pr: &Primitiva| match &pr.forma {
        FormaPrimitiva::Segmento { a, b } => Some(pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)),
        _ => None,
    };
    let (mut da_folha, mut de_janela): (Option<Ponto2D>, Option<Ponto2D>) = (None, None);
    for pr in &x.primitivas {
        let Some(q) = meio(pr) else { continue };
        if pr.origem.is_some() && da_folha.is_none() {
            da_folha = Some(q);
        } else if pr.origem.is_none() && de_janela.is_none() {
            let perto = x
                .primitivas
                .iter()
                .any(|o| o.origem.is_some() && distancia_da_primitiva(o, q, 0.99) <= 2.0);
            if !perto {
                de_janela = Some(q);
            }
        }
    }
    let da_folha = da_folha.expect("achou um segmento da folha");
    let de_janela = de_janela.expect("achou um segmento de conteúdo de janela");
    let mut s = Selecao::nova();
    assert!(
        s.selecionar(&cenario, da_folha, 1.0).is_some(),
        "o da folha se seleciona"
    );
    assert_eq!(s.quantidade(), 1);
    s.limpar();
    assert!(
        s.selecionar(&cenario, de_janela, 1.0).is_none(),
        "conteúdo de janela não se seleciona"
    );
    assert_eq!(gravar(&d), antes, "selecionar não modifica");
}

/// Selecionar muitas vezes (cliques em 50 pontos do cad8) não muda o arquivo gravado: os bytes do
/// DXF são os mesmos. teste.edicao.pas: `SelecionarNaoMudaOArquivo` (as alças são da parte B).
// Pascal: TTesteEdicao.SelecionarNaoMudaOArquivo (parte da seleção)
#[test]
fn selecionar_nao_muda_o_arquivo() {
    let a = gravar(&doc("autocad-2020-cad8-r2018.dxf"));
    let d = doc("autocad-2020-cad8-r2018.dxf");
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    let mut s = Selecao::nova();
    let n = x.primitivas.len();
    assert!(n > 51);
    let mut escolheu = 0;
    for k in 0..=50 {
        let alvo = &x.primitivas[k * (n / 51)];
        let q = match &alvo.forma {
            FormaPrimitiva::Texto(t) => t.centro(),
            _ => centro_da_caixa(alvo),
        };
        if s.selecionar(&cenario, q, 1.0).is_some() {
            escolheu += 1;
        }
        s.clicar_na_mira(&cenario, q, 0.5, k % 3 == 0);
        s.somar_arrasto(&cenario, pt(q.x - 5.0, q.y - 5.0), pt(q.x + 5.0, q.y + 5.0));
        s.somar_arrasto(&cenario, pt(q.x + 5.0, q.y + 5.0), pt(q.x - 5.0, q.y - 5.0));
    }
    assert!(
        escolheu > 10,
        "os cliques escolhem alguma coisa ({escolheu})"
    );
    assert_eq!(a, gravar(&d), "igual byte a byte");
}

// ---------------------------------------------------------------------------------------
// Casos S1 a S5 da especificação de comportamento
// ---------------------------------------------------------------------------------------

fn documento_com_linha_de_0_a_100() -> (Documento2D, Id<Entidade2D>) {
    let mut d = Documento2D::novo();
    let e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(100.0, 0.0, 0.0),
    }));
    let id = e.id;
    d.modelo.push(e);
    (d, id)
}

/// S1: linha de (0,0) a (100,0); janela da esquerda para a direita de (-10,-10) a (50,10): nada
/// selecionado (a linha não está inteira dentro).
#[test]
fn caso_s1_janela_da_esquerda_para_a_direita_nao_pega_a_linha_que_cruza() {
    let (d, _) = documento_com_linha_de_0_a_100();
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    assert!(
        cenario
            .entidades_no_arrasto(pt(-10.0, -10.0), pt(50.0, 10.0))
            .is_empty()
    );
    assert!(
        cenario
            .entidades_na_janela(pt(-10.0, -10.0), pt(50.0, 10.0), false)
            .is_empty()
    );
    // O que está inteiro dentro é pego.
    assert_eq!(
        cenario
            .entidades_no_arrasto(pt(-10.0, -10.0), pt(110.0, 10.0))
            .len(),
        1
    );
}

/// S2: a mesma linha; janela da direita para a esquerda, mesmos cantos: a linha é selecionada
/// (cruzamento).
#[test]
fn caso_s2_janela_da_direita_para_a_esquerda_e_cruzamento() {
    let (d, id) = documento_com_linha_de_0_a_100();
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    assert_eq!(
        cenario.entidades_no_arrasto(pt(50.0, 10.0), pt(-10.0, -10.0)),
        vec![id]
    );
    // O sentido é o do eixo X, qualquer que seja o do Y.
    assert_eq!(
        cenario.entidades_no_arrasto(pt(50.0, -10.0), pt(-10.0, 10.0)),
        vec![id]
    );
    let mut s = Selecao::nova();
    assert_eq!(
        s.somar_arrasto(&cenario, pt(50.0, 10.0), pt(-10.0, -10.0)),
        1
    );
    assert_eq!(s.unica(), Some(id));
    // Somar de novo a mesma não conta.
    assert_eq!(
        s.somar_arrasto(&cenario, pt(50.0, 10.0), pt(-10.0, -10.0)),
        0
    );
}

/// Documento com camadas: `DESL` desligada, `CONG` congelada, `TRAV` travada e as outras normais.
fn documento_com_camadas() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut desl = Camada::nova("DESL");
    desl.ligada = false;
    let mut cong = Camada::nova("CONG");
    cong.congelada = true;
    let mut trav = Camada::nova("TRAV");
    trav.travada = true;
    d.camadas.extend([desl, cong, trav]);
    d
}

/// S3: Ctrl+A com um objeto em camada desligada e um em congelada, mais 3 normais: 3
/// selecionados.
#[test]
fn caso_s3_selecionar_tudo_ignora_camada_desligada_e_congelada() {
    let mut d = documento_com_camadas();
    d.modelo = vec![
        linha_na_camada(0.0, "DESL"),
        linha_na_camada(1.0, "CONG"),
        linha_na_camada(2.0, "0"),
        linha_na_camada(3.0, "0"),
        linha_na_camada(4.0, "0"),
    ];
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    let tudo = cenario.selecionar_tudo();
    assert_eq!(tudo, vec![d.modelo[2].id, d.modelo[3].id, d.modelo[4].id]);
    let mut s = Selecao::nova();
    s.somar(d.modelo[0].id);
    s.selecionar_tudo(&cenario);
    assert_eq!(s.quantidade(), 3, "troca a seleção inteira");
    // Com o índice já montado dá o mesmo.
    let indice = IndiceEntidades::novo(&d);
    let c2 = Cenario::com_indice(&d, &indice, &x);
    assert_eq!(c2.selecionar_tudo(), tudo);
}

/// S3, o caso que só o documento sabe: a inserção em camada desligada a exibição desenha (o que
/// está em outra camada dentro do bloco continua visível), mas "selecionar tudo" a deixa de fora.
/// Por clique ela se escolhe, porque se vê.
#[test]
fn caso_s3_insercao_em_camada_desligada_fica_fora_do_selecionar_tudo() {
    let mut d = documento_com_camadas();
    let mut b = Bloco::novo("QUADRO");
    b.entidades.push(linha_na_camada(0.0, "0"));
    let mut dentro = linha_na_camada(0.0, "TRAV");
    dentro.comuns.camada = "OUTRA".into();
    b.entidades.push(dentro);
    d.blocos.push(b);
    let ins = Entidade2D::com_propriedades(
        Forma2D::Insercao(Insercao {
            nome_bloco: "QUADRO".into(),
            ..Insercao::default()
        }),
        Propriedades {
            camada: "DESL".into(),
            ..Propriedades::default()
        },
    );
    let id_ins = ins.id;
    d.modelo = vec![ins, linha_na_camada(50.0, "0")];
    let x = montar(&d);
    assert!(
        x.primitivas.iter().any(|p| p.origem == Some(id_ins)),
        "a exibição desenha o que está em outra camada dentro do bloco"
    );
    let cenario = Cenario::novo(&d, &x);
    assert_eq!(cenario.selecionar_tudo(), vec![d.modelo[1].id]);
    assert_eq!(cenario.achar_entidade(pt(0.0, 2.0), 0.1), Some(id_ins));
}

/// S4: clique num objeto de camada travada: não seleciona; a captura de pontos nele continua
/// (aqui só o gancho: `achar_para_captura` e `travada`; a captura em si é da etapa 5). Vale para a
/// camada da própria entidade de topo, também numa inserção cujo conteúdo herda a camada da
/// inserção (camada 0 dentro do bloco).
#[test]
fn caso_s4_camada_travada_nao_seleciona_mas_continua_visivel_e_capturavel() {
    let mut d = documento_com_camadas();
    // Camada com o nome em maiúsculas diferentes: vale a mesma comparação do resto do programa.
    let travada = linha_na_camada(0.0, "trav");
    let id_travada = travada.id;
    let normal = linha_na_camada(10.0, "0");
    let id_normal = normal.id;
    // Bloco com uma linha na camada 0 (herda a da inserção) e outra na camada TRAV (que não
    // trava a inserção, que está em camada livre).
    let mut b = Bloco::novo("QUADRO");
    b.entidades.push(linha_na_camada(0.0, "0"));
    b.entidades.push(linha_na_camada(2.0, "TRAV"));
    d.blocos.push(b);
    let ins_travada = Entidade2D::com_propriedades(
        Forma2D::Insercao(Insercao {
            nome_bloco: "QUADRO".into(),
            posicao: Vetor3D::novo(100.0, 0.0, 0.0),
            ..Insercao::default()
        }),
        Propriedades {
            camada: "TRAV".into(),
            ..Propriedades::default()
        },
    );
    let id_ins_travada = ins_travada.id;
    let ins_livre = Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "QUADRO".into(),
        posicao: Vetor3D::novo(200.0, 0.0, 0.0),
        ..Insercao::default()
    }));
    let id_ins_livre = ins_livre.id;
    d.modelo = vec![travada, normal, ins_travada, ins_livre];
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    // Continua visível.
    assert!(
        x.primitivas.iter().any(|p| p.origem == Some(id_travada)),
        "visível"
    );
    assert!(cenario.travada(id_travada));
    assert!(cenario.travada(id_ins_travada));
    assert!(!cenario.travada(id_normal));
    assert!(
        !cenario.travada(id_ins_livre),
        "o que está dentro do bloco não trava a inserção"
    );
    // Não seleciona: clique, mira, janela, cruzamento e tudo.
    let mut s = Selecao::nova();
    assert_eq!(cenario.achar_entidade(pt(0.0, 2.0), 0.5), None);
    assert_eq!(s.selecionar(&cenario, pt(0.0, 2.0), 0.5), None);
    assert!(
        s.clicar_na_mira(&cenario, pt(0.0, 2.0), 0.5, false)
            .is_none()
    );
    assert!(s.esta_vazia());
    assert!(cenario.candidatas_na_mira(pt(0.0, 2.0), 0.5).is_empty());
    assert!(
        cenario.candidatas_na_mira(pt(100.0, 2.0), 0.5).is_empty(),
        "inserção travada"
    );
    for cruzada in [false, true] {
        let l = cenario.entidades_na_janela(pt(-5.0, -5.0), pt(300.0, 10.0), cruzada);
        assert!(!l.contains(&id_travada), "janela, cruzada={cruzada}");
        assert!(!l.contains(&id_ins_travada), "janela, cruzada={cruzada}");
        assert!(
            l.contains(&id_normal) && l.contains(&id_ins_livre),
            "cruzada={cruzada}"
        );
    }
    let tudo = cenario.selecionar_tudo();
    assert!(!tudo.contains(&id_travada) && !tudo.contains(&id_ins_travada));
    assert!(tudo.contains(&id_normal) && tudo.contains(&id_ins_livre));
    // A inserção livre se escolhe pela linha dela, mesmo a que está na camada travada.
    assert_eq!(
        cenario.achar_entidade(pt(202.0, 2.0), 0.5),
        Some(id_ins_livre)
    );
    // A captura de pontos vê a travada (gancho para a etapa 5).
    assert_eq!(
        cenario.achar_para_captura(pt(0.0, 2.0), 0.5),
        Some(id_travada)
    );
    assert_eq!(
        cenario.achar_para_captura(pt(100.0, 2.0), 0.5),
        Some(id_ins_travada)
    );
    assert_eq!(cenario.entidades_travadas().count(), 2);
}

/// S5: selecionar A e depois Shift+clique em A: seleção vazia.
#[test]
fn caso_s5_shift_clique_na_selecionada_deixa_a_selecao_vazia() {
    let (d, id) = documento_com_linha_de_0_a_100();
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    let mut s = Selecao::nova();
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(50.0, 0.0), 0.5, false),
        Some(id)
    );
    assert_eq!(s.unica(), Some(id));
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(50.0, 0.0), 0.5, true),
        Some(id)
    );
    assert!(s.esta_vazia(), "Shift+clique em A tira A");
    // Pelo clique que troca a seleção, também.
    assert_eq!(s.selecionar(&cenario, pt(50.0, 0.0), 0.5), Some(id));
    assert_eq!(
        s.clicar_na_mira(&cenario, pt(50.0, 0.0), 0.5, true),
        Some(id)
    );
    assert!(s.esta_vazia());
}

// ---------------------------------------------------------------------------------------
// Robustez
// ---------------------------------------------------------------------------------------

#[test]
fn ponto_ou_tolerancia_nao_finitos_nao_escolhem_nada() {
    let (d, _) = documento_com_linha_de_0_a_100();
    let x = montar(&d);
    let cenario = Cenario::novo(&d, &x);
    for p in [pt(f64::NAN, 0.0), pt(0.0, f64::INFINITY)] {
        assert_eq!(cenario.achar_entidade(p, 1.0), None);
        assert!(cenario.candidatas_na_mira(p, 1.0).is_empty());
        assert!(
            cenario
                .entidades_na_janela(p, pt(1.0, 1.0), true)
                .is_empty()
        );
        assert!(
            cenario
                .entidades_na_janela(pt(0.0, 0.0), p, false)
                .is_empty()
        );
    }
    assert_eq!(cenario.achar_entidade(pt(50.0, 0.0), f64::NAN), None);
    assert!(
        cenario
            .candidatas_na_mira(pt(50.0, 0.0), f64::NAN)
            .is_empty()
    );
}

#[test]
fn poligono_com_aneis_fora_do_limite_nao_da_panico() {
    let r = RetanguloSelecao::de(pt(0.0, 0.0), pt(10.0, 10.0));
    for inicio_aneis in [vec![0, 99, 3], vec![50], vec![4, 2, 0], vec![0, 0, 0]] {
        let p = primitiva(FormaPrimitiva::Poligono {
            pontos: vec![pt(1.0, 1.0), pt(20.0, 1.0), pt(20.0, 20.0)],
            inicio_aneis,
        });
        let _ = primitiva_cruza(&p, &r);
        let _ = primitiva_dentro(&p, &r);
        let _ = distancia_da_primitiva(&p, pt(5.0, 5.0), 1.0);
        let _ = caixa_da_primitiva(&p);
    }
    let vazio = primitiva(FormaPrimitiva::Poligono {
        pontos: Vec::new(),
        inicio_aneis: Vec::new(),
    });
    assert!(!primitiva_cruza(&vazio, &r));
    assert!(!primitiva_dentro(&vazio, &r));
    assert!(caixa_da_primitiva(&vazio).is_none());
    assert!(distancia_da_primitiva(&vazio, pt(0.0, 0.0), 1.0) > 1e200);
}

#[test]
fn todas_as_referencias_selecionam_sem_panico() {
    // Janela e cruzamento gigantes e cliques em todo DXF de referência (modelo e folhas).
    for nome in [
        "autocad-2020-cad8-r2018.dxf",
        "autocad-2020-cad13-r2018.dxf",
        "autocad-2020-cad16-antes-r2018.dxf",
        "autocad-2020-cad17-r2018.dxf",
        "autocad-2020-cad19-r2018.dxf",
        "autocad-2020-cad22-r2018.dxf",
    ] {
        let d = doc(nome);
        let antes = gravar(&d);
        let mut exibicoes = vec![montar(&d)];
        for n in 0..d.folhas.len() {
            exibicoes.push(montar_folha(&d, n));
        }
        for x in &exibicoes {
            let c = Cenario::novo(&d, x);
            let tudo = c.selecionar_tudo();
            let janela = c.entidades_na_janela(pt(-1e9, -1e9), pt(1e9, 1e9), false);
            let cruz = c.entidades_na_janela(pt(1e9, 1e9), pt(-1e9, -1e9), true);
            assert!(cruz.len() >= janela.len(), "{nome}");
            assert!(janela.iter().all(|id| cruz.contains(id)), "{nome}");
            assert!(tudo.iter().all(|id| cruz.contains(id)), "{nome}");
            for pr in x.primitivas.iter().step_by(7) {
                let q = centro_da_caixa(pr);
                let _ = c.achar_entidade(q, 1.0);
                let _ = c.candidatas_na_mira(q, 0.5);
            }
        }
        assert_eq!(gravar(&d), antes, "{nome}: selecionar não muda o arquivo");
    }
}
