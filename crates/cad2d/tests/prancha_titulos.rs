//! Revisão do PR 6C, I1 e O4: cada janela de vista da prancha escreve embaixo o **nome da vista** e
//! "ESC. 1:n" (a planta também), sem duplicar o título que o gerador das vistas verticais
//! escreve; e a borda das janelas some na montagem do papel (`bordas_das_janelas: false`).

mod comum_prancha;
mod comum_vistas;

use cad2d::exibicao::{Exibicao, FormaPrimitiva, Primitiva};
use cad2d::prancha::*;
use cad2d::vistas::{Olhar, ParametrosVista, gerar_elevacao};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    DirecaoCardeal, EscopoDaVista, Forma2D, Id, LadoReferencia, Prancha, Projeto, TipoDaVista,
};

struct Cenario {
    p: Projeto,
    prancha: Id<Prancha>,
    parede: Id<modelo::Parede>,
    planta: Id<modelo::DefinicaoDeVista>,
    #[allow(dead_code)]
    elevacao: Id<modelo::DefinicaoDeVista>,
    cache: CacheDeVistas,
}

/// Planta 1:50 («Planta baixa»), em (30,100) de 130 x 120, e elevação 1:25 («Elevação parede sul»),
/// em (170,110) de 240 x 130.
fn cenario() -> Cenario {
    let mut p = Projeto::novo("Casa");
    let amb = ambiente(&mut p, "Sala", None);
    let parede = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elevacao = vista_nova(
        &mut p,
        "Elevação parede sul",
        25,
        TipoDaVista::Elevacao {
            parede,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (prancha, desenho) = criar_prancha(&mut p, "Prancha", 1);
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            3,
            Some(elevacao),
            (290.0, 175.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    Cenario {
        p,
        prancha,
        parede,
        planta,
        elevacao,
        cache: CacheDeVistas::novo(),
    }
}

impl Cenario {
    fn montar_com(&mut self, opcoes: &OpcoesDaPrancha) -> ExibicaoDaPrancha {
        montar_prancha(&self.p, self.prancha, versao(1), &mut self.cache, opcoes)
            .expect("montar a prancha")
    }

    fn montar(&mut self) -> ExibicaoDaPrancha {
        self.montar_com(&OpcoesDaPrancha::default())
    }
}

fn texto<'a>(x: &'a Exibicao, valor: &str) -> Vec<&'a Primitiva> {
    x.primitivas
        .iter()
        .filter(|p| matches!(&p.forma, FormaPrimitiva::Texto(t) if t.texto == valor))
        .collect()
}

fn base(p: &Primitiva) -> (f64, f64, f64, f64) {
    match &p.forma {
        FormaPrimitiva::Texto(t) => (t.base.x, t.base.y, t.largura, t.altura),
        _ => panic!("não é texto"),
    }
}

#[test]
fn cada_janela_escreve_o_nome_e_a_escala_da_vista_embaixo_dela() {
    let mut c = cenario();
    let r = c.montar();
    // A planta (que o gerador nunca titulou) ganha nome e escala, na faixa de baixo da janela
    // (30..160 x 100..220): o nome de 6,5 a 10 mm acima da borda, a escala logo abaixo.
    let nome = texto(&r.exibicao, "Planta baixa");
    let escala = texto(&r.exibicao, "ESC. 1:50");
    assert_eq!((nome.len(), escala.len()), (1, 1));
    let (nx, ny, nl, _) = base(nome[0]);
    let (ex, ey, el, _) = base(escala[0]);
    assert!(
        (nx + nl / 2.0 - 95.0).abs() < 0.1,
        "centrado na janela: {nx} + {nl}/2"
    );
    assert!((ex + el / 2.0 - 95.0).abs() < 0.1);
    assert!((ny - 106.5).abs() < 0.01 && (ey - 102.5).abs() < 0.01);
    assert_eq!(&*nome[0].camada, "AX-TITULO-VISTA");
    assert!(nome[0].recorte.is_none(), "não é cortado pela janela");
    // A elevação usa o nome que o usuário deu, não o genérico.
    assert_eq!(texto(&r.exibicao, "Elevação parede sul").len(), 1);
    assert_eq!(texto(&r.exibicao, "ESC. 1:25").len(), 1);
    let (_, ny, _, _) = base(texto(&r.exibicao, "ESC. 1:25")[0]);
    assert!(
        (ny - 112.5).abs() < 0.01,
        "janela da elevação em y 110: {ny}"
    );
}

#[test]
fn o_titulo_generico_do_gerador_nao_duplica_na_prancha() {
    let mut c = cenario();
    let r = c.montar();
    assert!(
        texto(&r.exibicao, "ELEVAÇÃO").is_empty(),
        "o título genérico saiu da elevação na prancha"
    );
    // Só um "ESC. 1:25" e um "ESC. 1:50" na folha inteira (o do carimbo diz "Indicadas").
    for t in ["ESC. 1:25", "ESC. 1:50"] {
        assert_eq!(texto(&r.exibicao, t).len(), 1, "{t}");
    }
    assert_eq!(texto(&r.exibicao, "Indicadas").len(), 1, "o carimbo");
    // Fora da prancha a elevação continua com o título do gerador (a saída das vistas não muda).
    let vista = gerar_elevacao(
        &c.p,
        c.parede,
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let x = Exibicao::montar(
        &vista.documento,
        &cad2d::exibicao::OpcoesExibicao::default(),
    );
    assert_eq!(texto(&x, "ELEVAÇÃO").len(), 1);
    assert_eq!(texto(&x, "ESC. 1:50").len(), 1);
}

#[test]
fn titulos_das_janelas_desligado_nao_escreve() {
    let mut c = cenario();
    let r = c.montar_com(&OpcoesDaPrancha {
        titulos_das_janelas: false,
        ..OpcoesDaPrancha::default()
    });
    assert!(texto(&r.exibicao, "Planta baixa").is_empty());
    assert!(texto(&r.exibicao, "ESC. 1:50").is_empty());
}

#[test]
fn nome_comprido_de_vista_cabe_na_janela() {
    let mut c = cenario();
    let longa = "Planta baixa do pavimento térreo com a cozinha integrada ".repeat(3);
    let planta = c.planta;
    c.p.transacao("nomes", |tx| {
        tx.alterar(planta, |d: &mut modelo::DefinicaoDeVista| {
            d.nome = longa.clone()
        })
    })
    .unwrap();
    let r = c.montar();
    // O nome comprido foi cortado com "..." e cabe nos 130 mm da janela da planta (menos 2 de folga).
    let cortado: Vec<_> = r
        .exibicao
        .primitivas
        .iter()
        .filter(|p| &*p.camada == "AX-TITULO-VISTA")
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) if t.texto.ends_with("...") => Some(t.largura),
            _ => None,
        })
        .collect();
    assert_eq!(cortado.len(), 1);
    assert!(cortado[0] <= 128.0 + 1e-6, "largura {}", cortado[0]);
}

#[test]
fn janela_baixa_leva_uma_linha_e_a_muito_baixa_nenhuma() {
    let mut p = Projeto::novo("Casa");
    let amb = ambiente(&mut p, "Sala", None);
    let parede = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elev = vista_nova(
        &mut p,
        "Raso",
        25,
        TipoDaVista::Elevacao {
            parede,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (prancha, desenho) = criar_prancha(&mut p, "P", 1);
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 100.0),
            (130.0, 8.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            3,
            Some(elev),
            (290.0, 100.0),
            (130.0, 4.0),
            (2500.0, 1500.0),
        ),
    );
    let mut cache = CacheDeVistas::novo();
    let r = montar_prancha(
        &p,
        prancha,
        versao(1),
        &mut cache,
        &OpcoesDaPrancha::default(),
    )
    .unwrap();
    assert_eq!(texto(&r.exibicao, "Baixa  ESC. 1:50").len(), 1);
    assert!(texto(&r.exibicao, "Raso  ESC. 1:25").is_empty());
    assert!(texto(&r.exibicao, "ESC. 1:25").is_empty());
}

#[test]
fn janela_indisponivel_ou_desligada_nao_leva_titulo() {
    let mut c = cenario();
    // Apaga a parede: a elevação fica indisponível (só a borda).
    let parede = c.parede;
    c.p.transacao("apagar", |tx| tx.remover(parede)).unwrap();
    let r = c.montar();
    assert!(texto(&r.exibicao, "Elevação parede sul").is_empty());
    assert!(texto(&r.exibicao, "ESC. 1:25").is_empty());
    assert_eq!(texto(&r.exibicao, "Planta baixa").len(), 1);
}

/// As primitivas que são borda de janela: segmentos que vêm de uma entidade janela da folha.
fn bordas(c: &Cenario, x: &Exibicao) -> usize {
    let (_, d) = c.p.vista().desenho_da_prancha(c.prancha).unwrap();
    let janelas: Vec<_> = d.documento.folhas[0]
        .entidades
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Janela(_)))
        .map(|e| e.id)
        .collect();
    x.primitivas
        .iter()
        .filter(|p| p.origem.is_some_and(|o| janelas.contains(&o)))
        .count()
}

#[test]
fn a_borda_das_janelas_aparece_na_tela_e_some_no_papel() {
    let mut c = cenario();
    let tela = c.montar();
    // Quatro lados por janela.
    assert_eq!(bordas(&c, &tela.exibicao), 8, "tela: 2 janelas x 4 lados");
    let papel = c.montar_com(&OpcoesDaPrancha {
        bordas_das_janelas: false,
        ..OpcoesDaPrancha::default()
    });
    assert_eq!(bordas(&c, &papel.exibicao), 0, "papel: sem bordas");
    // O resto fica igual: o conteúdo das vistas (paredes), os títulos, a moldura e o carimbo.
    let conta = |x: &Exibicao| x.primitivas.len();
    assert_eq!(conta(&tela.exibicao) - 8, conta(&papel.exibicao));
    assert_eq!(texto(&papel.exibicao, "ESC. 1:50").len(), 1);
    assert!(
        caixa_da_camada(&papel.exibicao, "AX-PAREDE", (30.0, 100.0)).is_some(),
        "a planta continua desenhada"
    );
    assert!(
        papel
            .exibicao
            .primitivas
            .iter()
            .any(|p| &*p.camada == "AX-MOLDURA"),
        "a moldura continua"
    );
}

#[test]
fn janela_que_passa_da_folha_ganha_aviso_da_montagem() {
    let mut c = cenario();
    let sem_aviso = c.montar();
    assert!(
        sem_aviso
            .avisos
            .iter()
            .all(|a| a.codigo != CodigoDoAvisoDaPrancha::JanelaForaDaFolha),
        "{:?}",
        sem_aviso.avisos
    );
    // Uma terceira janela com o centro perto da borda direita da A3 (420 mm): 130 mm de largura
    // passam da folha.
    let desenho = c.p.vista().desenho_da_prancha(c.prancha).unwrap().0;
    pr_na_folha(
        &mut c.p,
        desenho,
        janela_de_vista(4, None, (400.0, 50.0), (130.0, 40.0), (0.0, 0.0)),
    );
    let r = c.montar();
    let fora: Vec<_> = r
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDoAvisoDaPrancha::JanelaForaDaFolha)
        .collect();
    assert_eq!(fora.len(), 1, "{:?}", r.avisos);
    assert!(
        fora[0].mensagem.starts_with("Janela 4:"),
        "{}",
        fora[0].mensagem
    );
}
