//! A exibição das cotas (etapa 2, parte B): o bloco `*D` da cota virando primitivas de tela.
//! Portado de `TTesteExibicao` do original em Pascal (base 4bdf0eb); a parte dos dados (bloco
//! gerado, texto, ganchos) está em `cotas_programa.rs`.

mod comum;

use cad2d::cotas::{
    GanchosCotas, gravar_dxf_com_cotas, largura_do_texto, nova_cota_alinhada, nova_cota_linear,
    texto_da_cota,
};
use cad2d::documento::{
    Bloco, CotaExt, Documento2D, Entidade2D, Forma2D, Id, cota_por_id_mut, mesmo_nome,
};
use cad2d::exibicao::{Exibicao, FormaPrimitiva, TipoPrimitiva};
use comum::cotas::*;
use comum::vista::*;
use comum::*;

fn nova(
    d: &mut Documento2D,
    p1: (f64, f64),
    p2: (f64, f64),
    linha: (f64, f64),
    rotacao: f64,
) -> Id<Entidade2D> {
    nova_cota_linear(d, p1, p2, linha, rotacao, "Standard")
        .expect("cota nova")
        .id
}

fn cota_d1(d: &Documento2D) -> Id<Entidade2D> {
    d.modelo
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Cota(c) if c.nome_bloco == "*D1"))
        .expect("cota *D1")
        .id
}

fn linha_vertical_no_bloco(b: &Bloco, px: f64) -> bool {
    b.entidades.iter().any(|e| match &e.forma {
        Forma2D::Linha(l) => {
            (l.inicio.x - px).abs() < 1e-6
                && (l.fim.x - px).abs() < 1e-6
                && (l.inicio.y - l.fim.y).abs() > 1.0
        }
        _ => false,
    })
}

// Pascal: TTesteExibicao.CotaLinearDoPrograma
#[test]
fn cota_linear_do_programa() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 200.0), (300.0, 500.0), 0.0);
    let c = cota_de(&d, id);
    let x = montar(&d);
    assert_eq!(
        x.quantos(TipoPrimitiva::Segmento),
        3,
        "chamadas e linha de cota"
    );
    assert_eq!(x.quantos(TipoPrimitiva::Poligono), 2, "duas setas cheias");
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 1, "um texto");
    assert_eq!(x.quantidade(), 6, "nada mais (Defpoints fica de fora)");
    let mut pontas = 0;
    for p in &x.primitivas {
        assert!(!mesmo_nome(&p.camada, "Defpoints"), "nada na Defpoints");
        if let FormaPrimitiva::Poligono { pontos, .. } = &p.forma {
            assert_eq!(pontos.len(), 3, "triângulo");
            if perto_de(pontos[2], 0.0, 500.0) || perto_de(pontos[2], 1000.0, 500.0) {
                pontas += 1;
            }
        }
    }
    assert_eq!(pontas, 2, "ponta das setas no fim da linha de cota");
    let t = primeiro_texto(&x);
    assert_eq!(t.texto, texto_da_cota(&d, &c), "texto da cota");
    let centro = t.centro();
    perto(c.ponto_texto.x, centro.x, 1e-6); // centro X = ponto do texto
    perto(c.ponto_texto.y, centro.y, 1e-6);
    let m = mtexto_da_cota(&d, &c);
    perto(m.altura, t.altura, 1e-9); // altura do MTEXT
    perto(largura_do_texto(&m.valor, m.altura), t.largura, 1e-9); // largura pela tabela
}

// Pascal: TTesteExibicao.CotaComTextoNoMeioQuebraALinha
#[test]
fn cota_com_texto_no_meio_quebra_a_linha() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 0.0), (500.0, -100.0), 0.0);
    let mut c = cota_de(&d, id);
    c.ajustar(77, "0");
    cad2d::cotas::gerar_bloco_cota(&mut d, &mut c).expect("gerou");
    // O bloco novo é o da cota ajustada: a cota do modelo passa a apontar para ele.
    guardar_cota(&mut d, id, c);
    let x = montar(&d);
    assert_eq!(
        x.quantos(TipoPrimitiva::Segmento),
        4,
        "DIMTAD 0: linha de cota em dois pedaços"
    );
    assert_eq!(x.quantos(TipoPrimitiva::Poligono), 2);
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 1);
}

// Pascal: TTesteExibicao.CotaGiradaEAlinhadaGiramOTexto
#[test]
fn cota_girada_e_alinhada_giram_o_texto() {
    let mut d = Documento2D::novo();
    let id = nova(&mut d, (0.0, 0.0), (1000.0, 600.0), (200.0, 700.0), 30.0);
    let conferir = |d: &Documento2D, id: Id<Entidade2D>, nome: &str| -> f64 {
        let c = cota_de(d, id);
        let x = montar_uma(d, entidade_de(d, id));
        let m = mtexto_da_cota(d, &c);
        let t = primeiro_texto(&x);
        perto(m.rotacao.rem_euclid(360.0), t.rotacao, 1e-9); // ângulo do texto = ângulo do MTEXT
        let centro = t.centro();
        assert!(
            perto_tol(centro, m.posicao.x, m.posicao.y, 1e-6),
            "{nome}: centro no ponto do texto"
        );
        t.rotacao
    };
    assert!(conferir(&d, id, "girada 30") > 1.0, "girada tem ângulo");
    let r = nova_cota_alinhada(
        &mut d,
        (0.0, 0.0),
        (-300.0, 800.0),
        (-500.0, 300.0),
        "Standard",
    )
    .expect("alinhada");
    assert!(conferir(&d, r.id, "alinhada") > 1.0, "alinhada tem ângulo");
}

/// Para cada cota do arquivo sem inserção de seta no bloco: segmentos = LINE, polígonos = SOLID,
/// textos = MTEXT (de uma linha só, sem empilhado). Devolve se algum texto igual a `procura`
/// apareceu.
fn conferir_cotas_do_arquivo(arquivo: &str, procura: &str) -> bool {
    let d = doc(arquivo);
    let mut achou = false;
    let mut conferidas = 0;
    for e in &d.modelo {
        let Forma2D::Cota(c) = &e.forma else { continue };
        let Some(b) = d.bloco(&c.nome_bloco) else {
            continue;
        };
        let mut simples = true;
        let mut textos_do_bloco = 0;
        for f in &b.entidades {
            match &f.forma {
                Forma2D::Insercao(_)
                | Forma2D::Polilinha(_)
                | Forma2D::Arco(_)
                | Forma2D::Circulo(_) => {
                    simples = false;
                }
                Forma2D::TextoMultilinha(m) => {
                    if m.valor.contains("\\P") || m.valor.contains("\\S") {
                        simples = false;
                    }
                    textos_do_bloco += 1;
                }
                _ => {}
            }
        }
        if !simples {
            continue;
        }
        let x = montar_uma(&d, e);
        let nome = &b.nome;
        assert_eq!(
            x.quantos(TipoPrimitiva::Segmento),
            contar(&b.entidades, "LINE"),
            "{arquivo} {nome} segmentos"
        );
        assert_eq!(
            x.quantos(TipoPrimitiva::Poligono),
            contar(&b.entidades, "SOLID"),
            "{arquivo} {nome} polígonos"
        );
        assert_eq!(
            x.quantos(TipoPrimitiva::Texto),
            textos_do_bloco,
            "{arquivo} {nome} textos"
        );
        if textos(&x).iter().any(|t| t.texto == procura) {
            achou = true;
        }
        // Valores: na ordem do bloco, LINE = segmento igual, SOLID = cantos 1, 2, 4, 3 e MTEXT
        // de anexo 5 = centro do trecho na posição.
        let mut idx = 0;
        for f in &b.entidades {
            if matches!(f.forma, Forma2D::Ponto(_)) && mesmo_nome(&f.comuns.camada, "Defpoints") {
                continue;
            }
            assert!(idx < x.quantidade(), "{nome}: primitiva para cada entidade");
            let p = &x.primitivas[idx];
            idx += 1;
            match &f.forma {
                Forma2D::Linha(l) => {
                    let FormaPrimitiva::Segmento { a, b: fim } = &p.forma else {
                        panic!("{nome}: LINE sem segmento");
                    };
                    assert!(
                        perto_de(*a, l.inicio.x, l.inicio.y),
                        "{nome}: início da linha"
                    );
                    assert!(perto_de(*fim, l.fim.x, l.fim.y), "{nome}: fim da linha");
                }
                Forma2D::Solido(s) => {
                    let FormaPrimitiva::Poligono { pontos, .. } = &p.forma else {
                        panic!("{nome}: SOLID sem polígono");
                    };
                    let q = &s.cantos;
                    assert!(perto_de(pontos[0], q[0].x, q[0].y), "{nome}: canto 1");
                    assert!(perto_de(pontos[1], q[1].x, q[1].y), "{nome}: canto 2");
                    if pontos.len() == 4 {
                        assert!(perto_de(pontos[2], q[3].x, q[3].y), "{nome}: canto 4");
                        assert!(perto_de(pontos[3], q[2].x, q[2].y), "{nome}: canto 3");
                    } else {
                        assert!(perto_de(pontos[2], q[2].x, q[2].y), "{nome}: canto 3");
                    }
                }
                Forma2D::TextoMultilinha(m) => {
                    let FormaPrimitiva::Texto(t) = &p.forma else {
                        panic!("{nome}: MTEXT sem texto");
                    };
                    perto(m.altura, t.altura, 1e-9);
                    if m.anexo == 5 {
                        assert!(
                            perto_de(t.centro(), m.posicao.x, m.posicao.y),
                            "{nome}: centro do texto"
                        );
                    }
                }
                _ => {}
            }
        }
        assert_eq!(x.quantidade(), idx, "{nome}: nada sobrando");
        conferidas += 1;
    }
    assert!(
        conferidas >= 5,
        "{arquivo}: cotas conferidas ({conferidas})"
    );
    achou
}

// Pascal: TTesteExibicao.CotasDoAutoCadCad3
#[test]
fn cotas_do_autocad_cad3() {
    assert!(
        conferir_cotas_do_arquivo("autocad-2020-cad3-r2018.dxf", "\u{2205}800"),
        "∅800 passa igual"
    );
}

// Pascal: TTesteExibicao.CotasDoAutoCadCad6
#[test]
fn cotas_do_autocad_cad6() {
    assert!(
        conferir_cotas_do_arquivo("autocad-2020-cad6-r2000.dxf", "Ø5.0000"),
        "%%c5.0000 vira Ø5.0000"
    );
}

// Pascal: TTesteExibicao.SetasPorInsercao
// Arquivo de setas (DIMASZ 40): a cota *D3 insere _ClosedBlank em (2000,-300), escala 40, giro
// 180; a *D7 insere _Dot em (6000,-300) e (7000,-300).
#[test]
fn setas_por_insercao() {
    let d = doc("autocad-2020-setas-r2000.dxf");
    let acha = |nome: &str| {
        d.modelo
            .iter()
            .find(|e| matches!(&e.forma, Forma2D::Cota(c) if mesmo_nome(&c.nome_bloco, nome)))
            .expect("cota")
    };
    let x = montar_uma(&d, acha("*D3"));
    assert_eq!(
        x.quantos(TipoPrimitiva::Segmento),
        9,
        "3 linhas da cota + 3 de cada _ClosedBlank"
    );
    assert_eq!(x.quantos(TipoPrimitiva::Poligono), 0);
    // Linha (-1, 1/6)-(0,0) de _ClosedBlank: x 40, giro 180, mais (2000,-300) =
    // (2040; -306,667)-(2000;-300).
    assert!(
        segmentos(&x).iter().any(|(a, b)| {
            perto_de(*a, 2040.0, -300.0 - 40.0 / 6.0) && perto_de(*b, 2000.0, -300.0)
        }),
        "vértice da seta conferido à mão"
    );
    let x = montar_uma(&d, acha("*D7"));
    assert_eq!(
        x.quantos(TipoPrimitiva::Poligono),
        4,
        "_Dot: a polilinha larga vira polígonos cheios"
    );
    for (_, pontos) in poligonos(&x) {
        assert!(pontos.len() >= 6, "polígono com área");
        for p in pontos {
            let a = (p.x - 6000.0).hypot(p.y + 300.0);
            let b = (p.x - 7000.0).hypot(p.y + 300.0);
            assert!(a.min(b) <= 20.0 + 1e-6, "dentro do disco de raio 20");
        }
    }
}

// Pascal: TTesteExibicao.CotaMudadaRedesenhaNaTelaENoArquivo
#[test]
fn cota_mudada_redesenha_na_tela_e_no_arquivo() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    let c = cota_de(&d, id);
    perto(0.0, c.ponto13.x, 1e-6);
    perto(0.9, c.ponto14.x, 1e-6);
    assert!(!c.desatualizada, "lida não fica desatualizada");
    let antes: Vec<(String, usize)> = d
        .blocos
        .iter()
        .map(|b| (b.nome.clone(), b.entidades.len()))
        .collect();
    let n = d.blocos.len();
    let x = montar_uma(&d, entidade_de(&d, id));
    assert!(!tem_vertical_em(&x, 40.9), "antes não há linha em 40.9");

    let c = cota_por_id_mut(&mut d, id).expect("cota");
    assert!(!c.mudar_ponto(12, v3(1.0, 2.0)), "grupo errado não muda");
    assert!(!c.desatualizada, "grupo errado não marca");
    assert!(c.mudar_ponto(14, v3(40.9, 100.0)));
    assert!(c.desatualizada, "marcada");

    // Tela: a linha de chamada vai para o ponto novo e a medida acompanha.
    let x = Exibicao::montar_com_cotas(&mut d, &opcoes());
    let c = cota_de(&d, id);
    assert!(!c.desatualizada, "refeita");
    assert_eq!(c.nome_bloco, "*D1", "mesmo nome do bloco");
    assert_eq!(d.blocos.len(), n, "nenhum bloco a mais");
    perto(40.9, c.medida, 1e-6);
    assert!(tem_vertical_em(&x, 40.9), "linha de chamada no ponto novo");
    assert!(!tem_vertical_em(&x, 0.9), "linha de chamada antiga sumiu");
    assert!(
        linha_vertical_no_bloco(d.bloco("*D1").expect("*D1"), 40.9),
        "bloco tem a chamada nova"
    );
    for (nome, qtd) in &antes {
        if nome != "*D1" {
            assert_eq!(
                d.bloco(nome).expect("bloco").entidades.len(),
                *qtd,
                "bloco {nome} intacto"
            );
        }
    }
    // Arquivo: muda de novo (sem passar pela tela) e grava; a leitura traz o desenho novo.
    assert!(
        cota_por_id_mut(&mut d, id)
            .expect("cota")
            .mudar_ponto(14, v3(60.9, 100.0))
    );
    let bytes = gravar_dxf_com_cotas(&d).expect("gravar").bytes;
    // `gravar_dxf_com_cotas` recebe o documento só para ler: refaz numa cópia, o original
    // continua marcado (no Pascal a gravação limpava a marca).
    let v = cad2d::ler_dxf(&bytes).expect("ler").documento;
    let cv = cota_de(&v, cota_d1(&v));
    perto(60.9, cv.ponto14.x, 1e-6); // 14 gravado
    perto(60.9, cv.medida, 1e-6); // medida gravada
    assert!(linha_vertical_no_bloco(v.bloco("*D1").expect("*D1"), 60.9));
    assert!(!linha_vertical_no_bloco(v.bloco("*D1").expect("*D1"), 40.9));
}

// Pascal: TTesteExibicao.CotaMudadaPeloTextoEPeloAjuste
// A tela refaz o bloco da cota mudada (a altura do texto desenhado acompanha o DIMTXT).
#[test]
fn cota_mudada_pelo_texto_e_pelo_ajuste() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    cota_por_id_mut(&mut d, id)
        .expect("cota")
        .mudar_texto("Q<>Z");
    assert!(cota_de(&d, id).desatualizada, "texto marca");
    let x = Exibicao::montar_com_cotas(&mut d, &opcoes());
    assert!(!cota_de(&d, id).desatualizada, "refeita");
    // Na tela: a cota mostra o texto novo (com Q e Z) e nenhum aviso de falha de redesenho.
    let da_cota: Vec<&str> = textos(&x).iter().map(|t| t.texto.as_str()).collect();
    assert!(
        da_cota.iter().any(|t| t.contains('Q') && t.contains('Z')),
        "texto novo na tela: {da_cota:?}"
    );
    let altura_do_texto = |d: &mut Documento2D| -> f64 {
        let x = Exibicao::montar_com_cotas(d, &opcoes());
        textos(&x)
            .iter()
            .find(|t| t.texto.contains('Q'))
            .expect("texto da cota na tela")
            .altura
    };
    cota_por_id_mut(&mut d, id)
        .expect("cota")
        .mudar_ajuste(140, "0.5");
    assert!(cota_de(&d, id).desatualizada, "ajuste marca");
    let h1 = altura_do_texto(&mut d);
    cota_por_id_mut(&mut d, id)
        .expect("cota")
        .mudar_ajuste(140, "1.0");
    let h2 = altura_do_texto(&mut d);
    assert!(h1 > 0.0, "altura positiva");
    perto(2.0 * h1, h2, 1e-9); // dobrar o DIMTXT dobra a altura
}

// Pascal: TTesteExibicao.CotaMudadaQueNaoSabeRedesenharAvisa
// Na tela: a cota que não sabe redesenhar fica com o desenho antigo e o aviso vai para a lista
// da exibição.
#[test]
fn cota_mudada_que_nao_sabe_redesenhar_avisa_na_tela() {
    let mut d = doc("autocad-2020-cad8-r2018.dxf");
    let id = cota_d1(&d);
    assert!(
        cota_por_id_mut(&mut d, id)
            .expect("cota")
            .mudar_ponto(14, v3(40.9, 100.0))
    );
    let sem_redesenho = cad2d::documento::GanchosPadrao;
    let x = Exibicao::montar_atualizando(&mut d, &sem_redesenho, &opcoes());
    let avisos = texto_dos_avisos(&x.avisos);
    assert!(
        avisos.contains("sem a rotina de redesenho"),
        "aviso da rotina na tela: {avisos}"
    );
    assert!(!tem_vertical_em(&x, 40.9), "o desenho antigo fica");
    let _ = GanchosCotas::novo();
}
