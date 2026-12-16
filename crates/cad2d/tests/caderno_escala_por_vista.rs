//! Escala e folha por tipo de vista no caderno (PR 9b, item 1). Cada tipo (planta, corte, fachada,
//! cobertura, situação, elevação) leva `Automática` (padrão) ou um denominador fixo; a folha, `Automática`
//! ou um formato fixo. Mistura permitida. Vista fixa que não cabe na folha vira `NAO_CABE` (pendência,
//! o PDF final fica recusado), com a escala pedida mantida: nunca troca em silêncio.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    ConfigDaVista, ConfiguracaoDasVistas, EscalaPedida, FolhaPedida, OpcoesDoCaderno,
    TipoDePendencia, aplicar, carregar_opcoes, gerar, pode_exportar_pdf_final, salvar_opcoes,
};
use modelo::{
    Abertura, Ambiente, Fase, FormatoDaPrancha, LadoReferencia, Nivel, Orientacao, Parede,
    PontoPlanta, Projeto, SerieDePapel, TipoAbertura,
};

fn a1() -> FormatoDaPrancha {
    FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A1,
        orientacao: Orientacao::Paisagem,
    }
}

fn a3() -> FormatoDaPrancha {
    FormatoDaPrancha::A3_PAISAGEM
}

/// Um ambiente com uma parede de `comprimento` mm sobre o eixo X (com uma janela), para medir a vista
/// da planta com um tamanho conhecido.
fn parede_de(comprimento: f64) -> Projeto {
    let mut p = Projeto::novo("Parede");
    p.transacao("parede", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(comprimento, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Janela,
            posicao: comprimento / 2.0,
            largura: 1000.0,
            altura: 1200.0,
            peitoril: 1000.0,
            sentido: None,
            detalhe: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("projeto");
    p
}

fn planta_do_plano<'a>(
    plano: &'a cad2d::caderno::PlanoDoCaderno,
    nome_comeca: &str,
) -> &'a cad2d::caderno::VistaPlanejada {
    plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome.starts_with(nome_comeca))
        .expect("vista do plano")
}

#[test]
fn padrao_e_tudo_automatico() {
    let v = OpcoesDoCaderno::default().vistas;
    for cfg in [
        v.planta,
        v.corte,
        v.fachada,
        v.cobertura,
        v.situacao,
        v.elevacao,
    ] {
        assert_eq!(cfg, ConfigDaVista::default());
        assert_eq!(cfg.escala, EscalaPedida::Automatica);
        assert_eq!(cfg.folha, FolhaPedida::Automatica);
    }
}

#[test]
fn planta_fixa_e_o_resto_segue_automatico() {
    let casa = casa_d7::montar_casa_d7();
    let mut op = OpcoesDoCaderno::default();
    op.vistas.planta.escala = EscalaPedida::Fixa(50);
    let plano = gerar(&casa.projeto, &op);
    for vista in plano
        .vistas
        .iter()
        .filter(|v| v.definicao.nome.starts_with("Planta - "))
    {
        assert_eq!(
            vista.definicao.escala.denominador(),
            50,
            "{} segue a escala fixa 1:50",
            vista.definicao.nome
        );
    }
    let corte = planta_do_plano(&plano, "Corte AA");
    assert!(
        (50..=100).contains(&corte.definicao.escala.denominador()),
        "o corte segue a regra automática (faixa de 1:50 a 1:100): 1:{}",
        corte.definicao.escala.denominador()
    );
}

#[test]
fn folha_fixa_vale_so_para_o_tipo() {
    let casa = casa_d7::montar_casa_d7();
    let mut op = OpcoesDoCaderno::default();
    op.vistas.planta.folha = FolhaPedida::Fixa(a1());
    let plano = gerar(&casa.projeto, &op);
    for prancha in plano
        .pranchas
        .iter()
        .filter(|p| p.nome.starts_with("Planta - "))
    {
        assert_eq!(prancha.formato, a1(), "{} sai em A1", prancha.nome);
    }
    let corte = plano
        .pranchas
        .iter()
        .find(|p| p.nome == "Corte AA")
        .expect("corte");
    assert_ne!(corte.formato, a1(), "o corte segue a folha automática");
}

#[test]
fn vista_fixa_que_nao_cabe_vira_nao_cabe_e_mantem_a_escala() {
    // 600 m de parede: em 1:50 não cabe em A3 (nem em A0 a 1:50). A escala fixa fica 1:50.
    let p = parede_de(600_000.0);
    let mut op = OpcoesDoCaderno::default();
    op.vistas.planta.escala = EscalaPedida::Fixa(50);
    op.vistas.planta.folha = FolhaPedida::Fixa(a3());
    let plano = gerar(&p, &op);
    let planta = planta_do_plano(&plano, "Planta - ");
    assert_eq!(
        planta.definicao.escala.denominador(),
        50,
        "a escala fixa não muda em silêncio"
    );
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("Planta - Térreo") && a.contains("não cabe")),
        "aviso da vista que não cabe: {:?}",
        plano.avisos
    );
    assert!(
        plano.avisos.iter().all(|a| !a.contains("passou de")),
        "nenhuma troca de escala: {:?}",
        plano.avisos
    );
    let mut projeto = p.clone();
    aplicar(&mut projeto, &plano).expect("aplicar");
    assert!(
        plano
            .pendencias
            .iter()
            .chain(cad2d::caderno::pendencias(&projeto).iter())
            .any(|x| x.tipo == TipoDePendencia::VistaNaoCabe),
        "vista fixa que não cabe é pendência"
    );
    assert!(
        pode_exportar_pdf_final(&projeto).is_err(),
        "a pendência recusa o PDF final"
    );
}

#[test]
fn caderno_json_manual_antigo_vira_tudo_fixo() {
    let dir = std::env::temp_dir().join(format!("caderno_pr9b_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta");
    let arq = dir.join("caderno.json");
    std::fs::write(
        &arq,
        r#"{"automatico": false, "formato": {"tipo": "normalizado", "serie": "a1", "orientacao": "paisagem"}, "escala_planta": 75, "escala_corte": 100}"#,
    )
    .expect("gravar");
    let lido = carregar_opcoes(&arq).expect("ler");
    assert_eq!(lido.vistas.planta.escala, EscalaPedida::Fixa(75));
    assert_eq!(lido.vistas.corte.escala, EscalaPedida::Fixa(100));
    assert_eq!(lido.vistas.fachada.escala, EscalaPedida::Fixa(50));
    assert_eq!(lido.vistas.cobertura.escala, EscalaPedida::Fixa(100));
    assert_eq!(lido.vistas.situacao.escala, EscalaPedida::Fixa(200));
    for cfg in [
        lido.vistas.planta,
        lido.vistas.corte,
        lido.vistas.fachada,
        lido.vistas.cobertura,
        lido.vistas.situacao,
        lido.vistas.elevacao,
    ] {
        assert_eq!(
            cfg.folha,
            FolhaPedida::Fixa(a1()),
            "a folha do manual vale para todos"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn campo_invalido_em_uma_vista_volta_a_automatica_com_aviso() {
    let dir = std::env::temp_dir().join(format!("caderno_pr9b_inv_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta");
    let arq = dir.join("caderno.json");
    std::fs::write(
        &arq,
        r#"{"vistas": {"corte": {"escala": 33, "folha": "x"}, "planta": {"escala": 75, "folha": "automatica"}}}"#,
    )
    .expect("gravar");
    let lido = carregar_opcoes(&arq).expect("ler");
    assert_eq!(
        lido.vistas.corte,
        ConfigDaVista::default(),
        "inválido volta ao padrão"
    );
    assert_eq!(
        lido.vistas.planta.escala,
        EscalaPedida::Fixa(75),
        "o válido fica"
    );
    assert!(
        lido.avisos_de_carga.iter().any(|a| a.contains("corte")),
        "aviso do campo: {:?}",
        lido.avisos_de_carga
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn configuracao_das_vistas_vai_e_volta_pelo_json() {
    let dir = std::env::temp_dir().join(format!("caderno_pr9b_rt_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta");
    let arq = dir.join("caderno.json");
    let mut op = OpcoesDoCaderno {
        vistas: ConfiguracaoDasVistas::todas_fixas(a1(), 50, 75, 50, 100, 200),
        ..OpcoesDoCaderno::default()
    };
    op.vistas.situacao.folha = FolhaPedida::Automatica;
    salvar_opcoes(&arq, &op).expect("salvar");
    let texto = std::fs::read_to_string(&arq).expect("ler texto");
    assert!(
        texto.contains("\"automatica\""),
        "a escala automática se grava: {texto}"
    );
    let lido = carregar_opcoes(&arq).expect("carregar");
    assert_eq!(lido.vistas, op.vistas);
    let _ = std::fs::remove_dir_all(&dir);
}
