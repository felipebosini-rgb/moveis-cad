//! Teste de aceite do PR 6A (parte 2): prancha A3 com a planta 1:50 e a elevação 1:25 de um
//! projeto com paredes. Confere em **mm de papel** o tamanho de uma parede de 5000 mm nas duas
//! janelas, que mudar a parede (pelo `Historico`) muda as duas janelas e as cotas ligadas
//! (automáticas e à mão), e que desfazer volta tudo.

mod comum_prancha;
mod comum_vistas;

use cad2d::GanchosCotas;
use cad2d::comandos::Contexto;
use cad2d::comandos::desenho::{PontoDaCota, cota_linear};
use cad2d::exibicao::Exibicao;
use cad2d::prancha::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Desenho2D, DirecaoCardeal, EscopoDaVista, Forma2D, Historico, Id, IdQualquer, LadoReferencia,
    LigacaoObjeto, Parede, Ponto2D, Prancha, Projeto, ReferenciaObjeto, TipoDaVista,
};

struct Cenario {
    p: Projeto,
    h: Historico,
    versao: u64,
    prancha: Id<Prancha>,
    parede: Id<Parede>,
    planta: Id<modelo::DefinicaoDeVista>,
    elevacao: Id<modelo::DefinicaoDeVista>,
    cache: CacheDeVistas,
}

/// A cota à mão de `a` a `b` na vista `denominador`, ligada às duas pontas da parede (eixo, piso).
fn cota_a_mao(parede: Id<Parede>, denominador: u32, linha: (f64, f64)) -> modelo::Documento2D {
    let ganchos = GanchosCotas::novo();
    let ctx = Contexto::novo(&ganchos).na_escala_da_vista(denominador);
    let mut doc = modelo::Documento2D::novo();
    let r = cota_linear(
        &mut doc,
        PontoDaCota::solto(Ponto2D::novo(0.0, 0.0)),
        PontoDaCota::solto(Ponto2D::novo(5000.0, 0.0)),
        Ponto2D::novo(linha.0, linha.1),
        0.0,
        "Standard",
        &ctx,
    );
    assert!(r.mudou, "{:?}", r.recusa);
    for e in &mut doc.modelo {
        if let Forma2D::Cota(c) = &mut e.forma {
            for (k, fim) in [(0usize, false), (1, true)] {
                c.ligacoes[k].objeto = Some(LigacaoObjeto {
                    objeto: IdQualquer::de(parede),
                    referencia: ReferenciaObjeto::Parede {
                        fim,
                        face: 2,
                        topo: false,
                    },
                    vista: 0,
                });
            }
        }
    }
    doc
}

fn montar_cenario() -> Cenario {
    let mut p = Projeto::novo("Casa dos testes");
    let amb = ambiente(&mut p, "Sala", None);
    let a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    // Uma segunda parede, solta, só para a planta ter mais de uma.
    parede(
        &mut p,
        amb,
        (1000.0, 3000.0),
        (4000.0, 3000.0),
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
            parede: a,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    // O desenho livre das duas vistas: uma cota à mão ligada à parede.
    for (vista, escala, linha) in [(planta, 50, (0.0, -600.0)), (elevacao, 25, (0.0, -400.0))] {
        let doc = cota_a_mao(a, escala, linha);
        p.transacao("desenho da vista", |tx| {
            let d = tx.garantir_desenho_da_vista(vista)?;
            tx.alterar(d, |x: &mut Desenho2D| x.documento = doc)
        })
        .unwrap();
    }
    let (prancha, desenho) = criar_prancha(&mut p, "Planta e elevação", 1);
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
        h: Historico::novo(100),
        versao: 1,
        prancha,
        parede: a,
        planta,
        elevacao,
        cache: CacheDeVistas::novo(),
    }
}

impl Cenario {
    fn montar(&mut self) -> ExibicaoDaPrancha {
        montar_prancha(
            &self.p,
            self.prancha,
            versao(self.versao),
            &mut self.cache,
            &OpcoesDaPrancha::default(),
        )
        .expect("montar a prancha")
    }

    /// Muda o comprimento da parede num passo do `Historico` (e sobe a versão do modelo).
    fn alongar_parede(&mut self, fim_x: f64) {
        let parede = self.parede;
        let ((), registro) = self
            .p
            .transacao("mudar a parede", |tx| {
                tx.alterar(parede, |x: &mut Parede| x.fim.x = fim_x)
            })
            .unwrap();
        self.h.registrar(registro);
        self.versao += 1;
    }

    fn desfazer(&mut self) {
        self.h.desfazer(&mut self.p).unwrap().expect("há passo");
        self.versao += 1;
    }

    fn refazer(&mut self) {
        self.h.refazer(&mut self.p).unwrap().expect("há passo");
        self.versao += 1;
    }
}

fn largura(c: Option<(f64, f64, f64, f64)>) -> f64 {
    let (x0, _, x1, _) = c.expect("a camada tem primitivas na janela");
    x1 - x0
}

fn altura(c: Option<(f64, f64, f64, f64)>) -> f64 {
    let (_, y0, _, y1) = c.expect("a camada tem primitivas na janela");
    y1 - y0
}

const PLANTA: (f64, f64) = (30.0, 100.0); // canto inferior esquerdo da janela da planta
const ELEVACAO: (f64, f64) = (170.0, 110.0);

fn quantos(x: &Exibicao, texto: &str) -> usize {
    textos(x).iter().filter(|t| *t == texto).count()
}

#[test]
fn parede_de_5000_mm_mede_100_mm_a_1_50_e_200_mm_a_1_25() {
    let mut c = montar_cenario();
    let r = c.montar();
    assert!(
        r.avisos.is_empty(),
        "a prancha montou com avisos: {:?}",
        r.avisos
    );
    assert_eq!(r.papel, (420.0, 297.0));
    let planta = largura(caixa_da_camada(&r.exibicao, "AX-PAREDE", PLANTA));
    let elevacao = largura(caixa_da_camada(&r.exibicao, "AX-PAREDE", ELEVACAO));
    assert!((planta - 100.0).abs() < 0.05, "planta 1:50: {planta} mm");
    assert!(
        (elevacao - 200.0).abs() < 0.05,
        "elevação 1:25: {elevacao} mm"
    );
    // A altura da parede (2700 mm) na elevação 1:25: 108 mm.
    let alt = altura(caixa_da_camada(&r.exibicao, "AX-PAREDE", ELEVACAO));
    assert!((alt - 108.0).abs() < 0.05, "altura 1:25: {alt} mm");
    // A espessura (150 mm) da parede na planta 1:50: 3 mm; a planta tem as duas paredes (3000 mm
    // de afastamento em y mais a espessura: 63 mm).
    let alt = altura(caixa_da_camada(&r.exibicao, "AX-PAREDE", PLANTA));
    assert!((alt - 63.0).abs() < 0.05, "altura da planta 1:50: {alt} mm");
    // Cada janela está dentro do próprio retângulo no papel (o centro da vista no meio dela).
    let (x0, _, x1, _) = caixa_da_camada(&r.exibicao, "AX-PAREDE", ELEVACAO).unwrap();
    assert!(((x0 + x1) / 2.0 - 290.0).abs() < 0.05);
    let (x0, _, x1, _) = caixa_da_camada(&r.exibicao, "AX-PAREDE", PLANTA).unwrap();
    assert!(((x0 + x1) / 2.0 - 95.0).abs() < 0.05);
    // As duas vistas foram geradas, uma vez cada.
    assert_eq!((r.vistas_geradas, r.vistas_do_cache), (2, 0));
}

#[test]
fn mudar_a_parede_pelo_historico_muda_as_duas_janelas_e_as_cotas_e_desfazer_volta() {
    let mut c = montar_cenario();
    let antes = c.montar();
    // Medidas "5000" no papel: na planta 1 a mão e 2 automáticas (externa e interna); na
    // elevação 1 a mão e 1 automática (o comprimento; a outra cota da elevação é a altura).
    assert_eq!(
        quantos(&antes.exibicao, "5000"),
        5,
        "{:?}",
        textos(&antes.exibicao)
    );
    assert_eq!(quantos(&antes.exibicao, "6000"), 0);
    let esperado = (100.0, 200.0);
    let planta = largura(caixa_da_camada(&antes.exibicao, "AX-PAREDE", PLANTA));
    let elev = largura(caixa_da_camada(&antes.exibicao, "AX-PAREDE", ELEVACAO));
    assert!((planta - esperado.0).abs() < 0.05 && (elev - esperado.1).abs() < 0.05);

    c.alongar_parede(6000.0);
    let depois = c.montar();
    assert_eq!(
        depois.vistas_geradas, 2,
        "o modelo mudou: as duas vistas refeitas"
    );
    let planta = largura(caixa_da_camada(&depois.exibicao, "AX-PAREDE", PLANTA));
    let elev = largura(caixa_da_camada(&depois.exibicao, "AX-PAREDE", ELEVACAO));
    assert!((planta - 120.0).abs() < 0.05, "planta depois: {planta}");
    assert!((elev - 240.0).abs() < 0.05, "elevação depois: {elev}");
    // As cotas, as automáticas e as à mão, acompanharam: nenhuma "5000" sobrou.
    assert_eq!(
        quantos(&depois.exibicao, "5000"),
        0,
        "{:?}",
        textos(&depois.exibicao)
    );
    assert_eq!(quantos(&depois.exibicao, "6000"), 5);
    // A cota à mão está **no desenho da vista** (gravado) com a medida velha: quem acompanha é a
    // exibição, que religou. Gerar as cotas de novo dá a mesma conta.
    let livre = gerar_documentos_da_vista(&c.p, c.planta, Default::default())
        .livre
        .expect("a planta tem desenho livre");
    let medida_na_exibicao = livre
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(x) => Some(x.medida),
            _ => None,
        })
        .unwrap();
    assert_eq!(medida_na_exibicao, 6000.0);
    let gravada =
        c.p.vista()
            .desenho_da_vista(c.planta)
            .unwrap()
            .1
            .documento
            .modelo
            .iter()
            .find_map(|e| match &e.forma {
                Forma2D::Cota(x) => Some(x.medida),
                _ => None,
            })
            .unwrap();
    assert_eq!(gravada, 5000.0, "a exibição não grava a religação");

    // Desfazer volta tudo, primitiva por primitiva.
    c.desfazer();
    let desfeito = c.montar();
    assert_eq!(desfeito.exibicao.primitivas, antes.exibicao.primitivas);
    assert_eq!(quantos(&desfeito.exibicao, "5000"), 5);
    // Refazer leva de novo.
    c.refazer();
    let refeito = c.montar();
    assert_eq!(refeito.exibicao.primitivas, depois.exibicao.primitivas);
}

#[test]
fn a_mesma_versao_nao_gera_de_novo_e_a_mesma_vista_em_varias_janelas_gera_uma_vez() {
    let mut c = montar_cenario();
    // Uma terceira janela mostra a planta de novo (um detalhe), e uma quarta a elevação.
    let desenho = c.p.vista().desenho_da_prancha(c.prancha).unwrap().0;
    pr_na_folha(
        &mut c.p,
        desenho,
        janela_de_vista(4, Some(c.planta), (60.0, 60.0), (40.0, 40.0), (500.0, 0.0)),
    );
    pr_na_folha(
        &mut c.p,
        desenho,
        janela_de_vista(
            5,
            Some(c.elevacao),
            (330.0, 80.0),
            (60.0, 40.0),
            (500.0, 500.0),
        ),
    );
    c.versao += 1;
    let r1 = c.montar();
    assert_eq!(
        (r1.vistas_geradas, r1.vistas_do_cache),
        (2, 0),
        "4 janelas, 2 vistas"
    );
    assert_eq!(c.cache.geradas(), 2);
    let r2 = c.montar();
    assert_eq!((r2.vistas_geradas, r2.vistas_do_cache), (0, 2));
    assert_eq!(r2.exibicao.primitivas, r1.exibicao.primitivas);
    // Versão nova: gera de novo (uma vez cada).
    c.versao += 1;
    let r3 = c.montar();
    assert_eq!((r3.vistas_geradas, r3.vistas_do_cache), (2, 0));
    // As janelas 4 e 5 mostram a mesma vista, na mesma escala: 5000 mm a 1:50 são 100 mm.
    // (A janela 4 é pequena: o conteúdo é recortado, mas as primitivas estão lá.)
    let pequena = caixa_da_camada(&r3.exibicao, "AX-PAREDE", (40.0, 40.0)).unwrap();
    assert!(pequena.2 - pequena.0 >= 99.9, "{pequena:?}");
}

/// O4 da revisão do 6A: a área visível é em mm e a janela está na unidade do desenho; com o desenho
/// da prancha em metros (`$INSUNITS` 6) a janela de 0,13 m x 0,12 m em (0,095; 0,16) é a de 130 x
/// 120 mm em (95; 160) e cruza a área de 0 a 165 mm. Antes comparava metros com mm.
#[test]
fn area_visivel_em_mm_com_o_desenho_da_prancha_em_metros() {
    let mut c = montar_cenario();
    let desenho = c.p.vista().desenho_da_prancha(c.prancha).unwrap().0;
    c.p.transacao("metros", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| {
            d.documento.unidade = 6;
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma {
                    j.centro.x /= 1000.0;
                    j.centro.y /= 1000.0;
                    j.largura /= 1000.0;
                    j.altura /= 1000.0;
                }
            }
        })
    })
    .unwrap();
    let opcoes = OpcoesDaPrancha {
        area_visivel: Some([0.0, 0.0, 165.0, 297.0]),
        ..OpcoesDaPrancha::default()
    };
    let r = montar_prancha(&c.p, c.prancha, versao(1), &mut c.cache, &opcoes).unwrap();
    let sit: Vec<_> = r.janelas.iter().map(|j| (j.numero, j.situacao)).collect();
    assert_eq!(
        sit,
        vec![
            (2, SituacaoDaJanela::Desenhada),
            (3, SituacaoDaJanela::ForaDaArea)
        ],
        "a janela da planta cruza a área; a da elevação (x a partir de 170 mm) não"
    );
}

#[test]
fn janela_fora_da_area_visivel_nao_e_gerada() {
    let mut c = montar_cenario();
    let opcoes = OpcoesDaPrancha {
        // Só a metade esquerda do papel: a janela da elevação (x de 170 a 410) cruza até 210; a
        // da planta (30 a 160) também; então corta mais: só a planta.
        area_visivel: Some([0.0, 0.0, 165.0, 297.0]),
        ..OpcoesDaPrancha::default()
    };
    let r = montar_prancha(&c.p, c.prancha, versao(1), &mut c.cache, &opcoes).unwrap();
    assert_eq!(r.vistas_geradas, 1);
    assert!(c.cache.vale(
        &c.p,
        c.planta,
        versao(1),
        Default::default(),
        &Default::default()
    ));
    assert!(
        !c.cache.vale(
            &c.p,
            c.elevacao,
            versao(1),
            Default::default(),
            &Default::default()
        ),
        "a elevação nem entrou no cache"
    );
    assert!(caixa_da_camada(&r.exibicao, "AX-PAREDE", PLANTA).is_some());
    assert!(caixa_da_camada(&r.exibicao, "AX-PAREDE", ELEVACAO).is_none());
    let sit: Vec<_> = r.janelas.iter().map(|j| (j.numero, j.situacao)).collect();
    assert_eq!(
        sit,
        vec![
            (2, SituacaoDaJanela::Desenhada),
            (3, SituacaoDaJanela::ForaDaArea)
        ]
    );
    // Sem aviso: a janela fora da tela não é um problema.
    assert!(
        r.avisos
            .iter()
            .all(|a| a.codigo != CodigoDoAvisoDaPrancha::VistaIndisponivel)
    );
    // Mostrando tudo depois, a elevação é gerada na hora.
    let tudo = montar_prancha(
        &c.p,
        c.prancha,
        versao(1),
        &mut c.cache,
        &OpcoesDaPrancha::default(),
    )
    .unwrap();
    assert_eq!((tudo.vistas_geradas, tudo.vistas_do_cache), (1, 1));
}
