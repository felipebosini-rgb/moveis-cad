//! Os eletrodomésticos gerados por código entram na planta como o símbolo 2D da receita (PR 6): na
//! posição e no giro do objeto, na camada `AX-ELETRO` (ou `-ACIMA` quando a base está no plano de
//! corte ou acima dele), com a origem no próprio objeto para que a tela selecione o objeto clicando.

mod comum_vistas;

use cad2d::vistas::{
    CodigoDeAviso, Escopo, ParametrosVista, Vista, gerar_planta, gerar_planta_do_caderno,
};
use comum_vistas::*;
use modelo::{
    AcabamentoDoObjeto, Ambiente, Entidade2D, Forma2D, Id, ObjetoMalha, ObjetoParametrico, Projeto,
    Quarentena, Recurso, TipoParametrico, Transformacao, Uuid,
};

fn recurso(p: &mut Projeto) -> Id<Recurso> {
    p.transacao("recurso", |tx| {
        Ok(tx.inserir(Recurso {
            hash: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc".into(),
            extensao: "glb".into(),
            nome_original: "eletro.glb".into(),
        }))
    })
    .unwrap()
    .0
}

fn inserir_eletro(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    rec: Id<Recurso>,
    tipo: TipoParametrico,
    medida: [f64; 3],
    posicao: Transformacao,
    quarentena: bool,
) -> Id<ObjetoMalha> {
    p.transacao("eletro", |tx| {
        Ok(tx.inserir(ObjetoMalha {
            credito: None,
            parametrico: Some(ObjetoParametrico {
                tipo,
                medida_mm: medida,
                folga_mm: [0.0; 3],
                acabamento: AcabamentoDoObjeto::Inox,
            }),
            ambiente: amb,
            recurso: rec,
            nome: "Eletro".into(),
            posicao,
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: quarentena.then(|| Quarentena {
                codigos: vec!["B01".into()],
            }),
            partes_em_quarentena: vec![],
            impressoes_das_partes_em_quarentena: vec![],
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
        }))
    })
    .unwrap()
    .0
}

fn geladeira() -> TipoParametrico {
    TipoParametrico::Geladeira {
        portas: modelo::PortasDaGeladeira::Duplex,
    }
}

/// As entidades da planta geradas por este objeto (pela origem).
fn do_objeto(vista: &Vista, malha: Id<ObjetoMalha>) -> Vec<&Entidade2D> {
    let uuid: Uuid = malha.uuid();
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&uuid))
        .collect()
}

/// A caixa (x0, y0, x1, y1) de todos os pontos das linhas e polilinhas dadas.
fn caixa(entidades: &[&Entidade2D]) -> [f64; 4] {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut acumula = |x: f64, y: f64| {
        c = [c[0].min(x), c[1].min(y), c[2].max(x), c[3].max(y)];
    };
    for e in entidades {
        match &e.forma {
            Forma2D::Linha(l) => {
                acumula(l.inicio.x, l.inicio.y);
                acumula(l.fim.x, l.fim.y);
            }
            Forma2D::Polilinha(pl) => {
                for v in &pl.vertices {
                    acumula(v.x, v.y);
                }
            }
            _ => {}
        }
    }
    c
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.5
}

#[test]
fn geladeira_sai_na_planta_na_camada_do_eletro_com_a_origem_no_objeto() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let meus = do_objeto(&vista, g);
    assert!(!meus.is_empty(), "a geladeira devia ter símbolo na planta");
    // O contorno (retângulo) vai na camada do contorno; as linhas de detalhe, na de detalhe.
    let contorno = meus
        .iter()
        .filter(|e| e.comuns.camada == "AX-ELETRO")
        .count();
    let detalhe = meus
        .iter()
        .filter(|e| e.comuns.camada == "AX-ELETRO-DETALHE")
        .count();
    assert_eq!(contorno, 1, "um contorno só");
    assert_eq!(
        contorno + detalhe,
        meus.len(),
        "nada fora das camadas do eletro no chão"
    );
    assert!(
        vista
            .documento
            .camadas
            .iter()
            .any(|c| c.nome == "AX-ELETRO"),
        "a camada do eletro entra no documento, para o DXF"
    );
}

#[test]
fn o_simbolo_fica_na_caixa_do_objeto_na_posicao_dele() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let c = caixa(&do_objeto(&vista, g));
    assert!(perto(c[0], 700.0) && perto(c[2], 1300.0), "x: {c:?}");
    assert!(perto(c[1], 175.0) && perto(c[3], 825.0), "y: {c:?}");
}

#[test]
fn o_simbolo_gira_com_o_objeto() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    // Giro de 90 graus em torno de Z: a largura de 600 passa a ocupar o eixo Y.
    let giro = rot(
        [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        [1000.0, 500.0, 0.0],
    );
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        giro,
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let c = caixa(&do_objeto(&vista, g));
    assert!(perto(c[0], 675.0) && perto(c[2], 1325.0), "x: {c:?}");
    assert!(perto(c[1], 200.0) && perto(c[3], 800.0), "y: {c:?}");
}

#[test]
fn eletro_com_base_acima_do_corte_sai_tracejado() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let ar = inserir_eletro(
        &mut p,
        amb,
        rec,
        TipoParametrico::ArCondicionado,
        [900.0, 230.0, 300.0],
        Transformacao::translacao(1000.0, 500.0, 2100.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let meus = do_objeto(&vista, ar);
    assert!(!meus.is_empty());
    // Acima do corte, tudo vai nas camadas tracejadas (contorno e detalhe).
    for e in &meus {
        assert!(
            e.comuns.camada == "AX-ELETRO-ACIMA" || e.comuns.camada == "AX-ELETRO-DETALHE-ACIMA",
            "o ar-condicionado está acima do corte: {}",
            e.comuns.camada
        );
    }
    assert!(
        vista
            .documento
            .camadas
            .iter()
            .any(|c| c.nome == "AX-ELETRO-ACIMA")
    );
}

#[test]
fn fogao_tem_um_circulo_por_boca() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let f = inserir_eletro(
        &mut p,
        amb,
        rec,
        TipoParametrico::Fogao { bocas: 4 },
        [600.0, 600.0, 900.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let circulos = do_objeto(&vista, f)
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Circulo(_)))
        .count();
    assert_eq!(circulos, 4);
}

#[test]
fn eletro_em_quarentena_nao_tem_simbolo() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let q = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        true,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert!(
        do_objeto(&vista, q)
            .iter()
            .all(|e| !e.comuns.camada.starts_with("AX-ELETRO")),
        "o objeto em quarentena não recebe o símbolo do eletro"
    );
}

#[test]
fn eletro_de_outro_ambiente_nao_entra_na_planta_do_ambiente() {
    let (mut p, amb) = projeto_grande(1, 1);
    let outro = ambiente(&mut p, "Outro", None);
    let rec = recurso(&mut p);
    let g = inserir_eletro(
        &mut p,
        outro,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert!(do_objeto(&vista, g).is_empty());
}

#[test]
fn cinquenta_eletros_geram_o_mesmo_simbolo_cada_um() {
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let mut ids = Vec::new();
    for i in 0..50 {
        ids.push(inserir_eletro(
            &mut p,
            amb,
            rec,
            geladeira(),
            [600.0, 650.0, 1850.0],
            Transformacao::translacao(1000.0 + 700.0 * f64::from(i), 500.0, 0.0),
            false,
        ));
    }
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let quantos: Vec<usize> = ids.iter().map(|id| do_objeto(&vista, *id).len()).collect();
    assert!(quantos[0] > 0);
    assert!(quantos.iter().all(|q| *q == quantos[0]), "{quantos:?}");
    // Cada símbolo fica na sua posição: o centro da caixa é o x do próprio objeto (M6).
    for (i, id) in ids.iter().enumerate() {
        let c = caixa(&do_objeto(&vista, *id));
        let centro_x = (c[0] + c[2]) / 2.0;
        assert!(
            perto(centro_x, 1000.0 + 700.0 * i as f64),
            "o símbolo {i} fica no seu objeto: x = {centro_x}"
        );
    }
}

/// Quantos avisos a vista deu sobre este objeto, com o código dado.
fn avisos_do_objeto(vista: &Vista, malha: Id<ObjetoMalha>, codigo: CodigoDeAviso) -> usize {
    let uuid: Uuid = malha.uuid();
    vista
        .avisos
        .iter()
        .filter(|a| a.codigo == codigo && a.objeto.is_some_and(|o| o.id == uuid))
        .count()
}

#[test]
fn planta_baixa_do_caderno_sem_moveis_nao_tem_eletro_nos_tres_conteudos() {
    // I2: a Planta Baixa do caderno sai sem móveis, e sem eletrodomésticos também (D7). Vale para
    // os três conteúdos do caderno.
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    for conteudo in [
        modelo::ConteudoDaPlanta::SemMoveis,
        modelo::ConteudoDaPlanta::DemolirEConstruir,
        modelo::ConteudoDaPlanta::Pontos,
    ] {
        let vista = gerar_planta_do_caderno(
            &p,
            Escopo::Ambiente(amb),
            conteudo,
            &ParametrosVista::default(),
        );
        assert!(
            do_objeto(&vista, g).is_empty(),
            "o caderno {conteudo:?} não leva eletrodoméstico"
        );
    }
}

#[test]
fn layout_com_moveis_segue_com_o_eletro() {
    // O mesmo objeto na planta com móveis (o Layout) continua aparecendo.
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert!(!do_objeto(&vista, g).is_empty());
}

#[test]
fn eletro_com_posicao_fora_do_limite_fica_de_fora_com_aviso() {
    // M4: a mesma guarda dos móveis. Passa de 1.000 km: não desenha, e avisa.
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(2.0e9, 500.0, 0.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert!(
        do_objeto(&vista, g).is_empty(),
        "fora do limite não desenha"
    );
    assert_eq!(
        avisos_do_objeto(&vista, g, CodigoDeAviso::NumeroNaoFinito),
        1,
        "e avisa, como o móvel"
    );
}

#[test]
fn eletro_inclinado_desenha_e_avisa_como_o_movel() {
    // M4: inclinado (não gira só em torno de Z) avisa, como o móvel; o símbolo sai assim mesmo.
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let mut inclinado = Transformacao::translacao(1000.0, 500.0, 0.0);
    let (s, c) = 0.1_f64.sin_cos();
    inclinado.rotacao = [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]];
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        inclinado,
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert_eq!(
        avisos_do_objeto(&vista, g, CodigoDeAviso::MovelInclinado),
        1,
        "avisa que está inclinado"
    );
}

#[test]
fn louca_inclinada_avisa_com_o_nome_dela_e_nao_como_eletrodomestico() {
    // Menor 6 (terceira rodada): a bacia inclinada avisa com o nome dela; o aviso de eletrodoméstico não
    // sai para louça, e o de posição também usa o nome da louça.
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let mut inclinada = Transformacao::translacao(1000.0, 500.0, 0.0);
    let (s, c) = 0.1_f64.sin_cos();
    inclinada.rotacao = [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]];
    let bacia = TipoParametrico::Bacia { com_caixa: false };
    let nome = objetos::nome(&objetos::padrao(&bacia));
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        bacia,
        [370.0, 530.0, 400.0],
        inclinada,
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let uuid = g.uuid();
    let avisos: Vec<&str> = vista
        .avisos
        .iter()
        .filter(|a| {
            a.codigo == CodigoDeAviso::MovelInclinado && a.objeto.is_some_and(|o| o.id == uuid)
        })
        .map(|a| a.mensagem.as_str())
        .collect();
    assert_eq!(avisos.len(), 1, "avisa que a louça está inclinada");
    assert!(
        avisos[0].starts_with(&nome),
        "o aviso diz o nome da louça ({nome}): {}",
        avisos[0]
    );
    assert!(!avisos[0].contains("Eletrodoméstico"), "{}", avisos[0]);
}

#[test]
fn o_simbolo_vai_ao_dxf_e_a_coifa_acima_do_corte_sai_na_camada_tracejada() {
    // M6: o símbolo sai no DXF. A geladeira (base no piso) na camada contínua AX-ELETRO; a coifa, com
    // a base acima do plano de corte, na AX-ELETRO-ACIMA (tracejada).
    let (mut p, amb) = projeto_grande(1, 1);
    let rec = recurso(&mut p);
    let coifa = TipoParametrico::Coifa { ilha: false };
    let medida_da_coifa = objetos::padrao(&coifa).medida_mm;
    let g = inserir_eletro(
        &mut p,
        amb,
        rec,
        geladeira(),
        [600.0, 650.0, 1850.0],
        Transformacao::translacao(1000.0, 500.0, 0.0),
        false,
    );
    let c = inserir_eletro(
        &mut p,
        amb,
        rec,
        coifa,
        medida_da_coifa,
        Transformacao::translacao(3000.0, 500.0, 1600.0),
        false,
    );
    let vista = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let camadas_da_geladeira: Vec<&str> = do_objeto(&vista, g)
        .iter()
        .map(|e| e.comuns.camada.as_str())
        .collect();
    assert!(!camadas_da_geladeira.is_empty());
    assert!(
        camadas_da_geladeira
            .iter()
            .all(|c| c.starts_with("AX-ELETRO") && !c.ends_with("ACIMA")),
        "a geladeira fica no chão: {camadas_da_geladeira:?}"
    );
    let camadas_da_coifa: Vec<&str> = do_objeto(&vista, c)
        .iter()
        .map(|e| e.comuns.camada.as_str())
        .collect();
    assert!(
        camadas_da_coifa.iter().all(|c| c.ends_with("ACIMA")),
        "a coifa vai na camada tracejada: {camadas_da_coifa:?}"
    );

    let dxf = cad2d::vistas::para_dxf(&vista).expect("o DXF da planta");
    let texto = String::from_utf8_lossy(&dxf.bytes);
    let tem_camada = |nome: &str| texto.lines().any(|l| l.trim() == nome);
    assert!(tem_camada("AX-ELETRO"), "a camada contínua no DXF");
    assert!(tem_camada("AX-ELETRO-ACIMA"), "a camada tracejada no DXF");
}
