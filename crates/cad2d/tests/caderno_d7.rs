//! Suíte de testes e geração de artefatos de aceite do D7 (Caderno de arquitetura automático).

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use std::path::PathBuf;
use std::time::Instant;

use cad2d::caderno::{
    CAMPO_ORIGEM_CADERNO, CARIMBO_PENDENCIA, ETIQUETA_EDITADO, ErroExportacaoCaderno,
    OpcoesDoCaderno, RotuloCandidato, TipoDePendencia, aplicar, caminho_padrao, carregar_opcoes,
    exportar_pdf_caderno, gerar, gerar_quadros_arquitetura, marcar_prancha_editada, pendencias,
    pode_exportar_pdf_final, posicionar_rotulos_sem_sobreposicao, salvar_opcoes,
    verificar_sobreposicao_textos,
};
use cad2d::prancha::OpcoesDaPrancha;
use cad2d::saida::dxf::{OpcoesDoDxf, gerar_dxf_das_pranchas};
use cad2d::saida::pdf::OpcoesDoPdf;
use cad2d::vistas::{
    ParametrosVista, camadas, gerar_cobertura, gerar_fachada, gerar_situacao, para_svg,
};
use modelo::{
    Ambiente, DirecaoCardeal, Fase, Forma2D, LadoReferencia, Movel, Nivel, Parede, PontoPlanta,
    Projeto, Transformacao,
};

fn dir_aceite_d7() -> Option<PathBuf> {
    if std::env::var("AX_GRAVAR_ACEITE_D7").ok().as_deref() != Some("1") {
        return None;
    }
    // B9: a pasta de aceite fica na pasta de testes do cargo, não num caminho de outra máquina.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("aceite-d7");
    std::fs::create_dir_all(&dir).expect("criar pasta aceite-d7");
    Some(dir)
}

#[test]
fn vistas_arquitetonicas_fachada_cobertura_situacao_e_determinismo() {
    let casa = casa_d7::montar_casa_d7();
    let p = ParametrosVista::default();

    let mut fach1 = gerar_fachada(&casa.projeto, DirecaoCardeal::Norte, &p);
    let fach2 = gerar_fachada(&casa.projeto, DirecaoCardeal::Norte, &p);
    assert_eq!(fach1.documento, fach2.documento, "fachada determinística");
    // Só as paredes externas que se veem do norte: a face sul do térreo e a do superior (a face norte
    // fica atrás delas, e as divisórias internas não entram na fachada).
    assert_eq!(fach1.paredes, 2, "paredes externas visíveis da fachada");
    assert!(fach1.aberturas >= 2, "deve projetar aberturas na fachada");
    assert!(
        fach1
            .documento
            .modelo
            .iter()
            .any(|e| e.comuns.camada == camadas::COBERTURA),
        "fachada deve conter cobertura"
    );

    let mut cob1 = gerar_cobertura(&casa.projeto, &p);
    let cob2 = gerar_cobertura(&casa.projeto, &p);
    assert_eq!(cob1.documento, cob2.documento, "cobertura determinística");
    assert!(
        cob1.documento.modelo.iter().any(|e| matches!(
            &e.forma,
            Forma2D::Texto(t) if t.valor.contains("A DEFINIR")
        )),
        "cobertura deve mostrar 'A DEFINIR' na água sem caimento"
    );
    assert!(
        cob1.documento.modelo.iter().any(|e| matches!(
            &e.forma,
            Forma2D::Texto(t) if t.valor.contains("30%")
        )),
        "cobertura deve mostrar '30%' nas águas com caimento"
    );

    let mut sit1 = gerar_situacao(&casa.projeto, &p);
    let sit2 = gerar_situacao(&casa.projeto, &p);
    assert_eq!(sit1.documento, sit2.documento, "situação determinística");
    assert!(
        sit1.documento.modelo.iter().any(|e| matches!(
            &e.forma,
            Forma2D::Texto(t) if t.valor == "N"
        )),
        "situação deve conter seta de Norte"
    );
    assert!(sit1.cotas >= 4, "situação deve cotar os 4 recuos do lote");

    if let Some(dir) = dir_aceite_d7() {
        std::fs::write(
            dir.join("d7-casa-fachada-norte.svg"),
            para_svg(&mut fach1.documento, 50.0),
        )
        .expect("gravar fachada svg");
        std::fs::write(
            dir.join("d7-casa-cobertura.svg"),
            para_svg(&mut cob1.documento, 100.0),
        )
        .expect("gravar cobertura svg");
        std::fs::write(
            dir.join("d7-casa-situacao.svg"),
            para_svg(&mut sit1.documento, 200.0),
        )
        .expect("gravar situacao svg");
    }
}

#[test]
fn caderno_completo_pendencias_bloqueio_pdf_e_exportacao_dxf() {
    let mut casa = casa_d7::montar_casa_d7();
    let opcoes = OpcoesDoCaderno::default();

    // 1. Pendências: 1 água sem caimento + 3 pontos sem altura + 2 do Banheiro Superior sem
    // piso e sem forro (A10: o quadro mostra "A DEFINIR" para ele, então a pendência também existe)
    // = 6. As 8 esquadrias sem detalhe NÃO entram (P2 da revisão do PR 143: a folha fica em branco
    // no quadro, sem pendência). Os módulos de piso (um por nível com piso, a paginação não tem
    // módulo no modelo) são outra pendência, de campo `modulo_piso`, e ficam fora desta conta.
    let pends = pendencias(&casa.projeto);
    let vazios: Vec<_> = pends
        .iter()
        .filter(|p| p.tipo == TipoDePendencia::CampoVazio && p.campo != "modulo_piso")
        .collect();
    assert_eq!(
        vazios.len(),
        6,
        "esperava 6 campos vazios (1 caimento + 3 alturas + piso e forro do Banheiro Superior), vieram: {vazios:?}"
    );
    assert!(pode_exportar_pdf_final(&casa.projeto).is_err());

    // 2. Planejar e aplicar em uma única transação.
    let plano1 = gerar(&casa.projeto, &opcoes);
    let plano2 = gerar(&casa.projeto, &opcoes);
    assert_eq!(plano1, plano2, "gerar() deve ser puramente determinístico");
    assert!(plano1.tem_carimbo_conferir);
    // D7 (distribuição): uma vista principal por prancha, mais os quadros em prancha própria (A8):
    // 10 vistas (situação, 2 plantas, cobertura, 2 cortes do prédio AA e BB, 4 fachadas), 2 plantas de
    // piso (R1, um por nível com cômodo), 2 plantas de forro (um por nível com forro) e os quadros =
    // 15 pranchas, mais 4 folhas de instalação (E3, no lugar das 2 plantas de pontos de D7 item 5:
    // Térreo com Luz, Força e Hidráulica = 3, Superior com Força = 1) = 19, mais 2 pranchas de
    // elevações dos molhados (D7 item 6: 12 elevações em linhas, 2 pranchas em A2, R1) = 21.
    assert_eq!(plano1.pranchas.len(), 21);

    let res = aplicar(&mut casa.projeto, &plano1).expect("aplicar caderno");
    assert_eq!(res.pranchas_criadas.len(), 21);
    assert!(res.pranchas_preservadas.is_empty());

    // Carimbo das pranchas deve carregar CONFERIR.
    for &id_pr in &res.pranchas_criadas {
        let pr = casa.projeto.obter(id_pr).expect("prancha existe");
        assert_eq!(
            pr.carimbo.campos.get("OBSERVACOES").map(String::as_str),
            Some(CARIMBO_PENDENCIA)
        );
    }

    // Quadros na camada AX-QUADRO devem incluir A DEFINIR (Banheiro Superior sem piso/forro).
    let quadros = gerar_quadros_arquitetura(&casa.projeto, (0.0, 0.0), 1.0);
    assert!(
        quadros
            .modelo
            .iter()
            .all(|e| e.comuns.camada == camadas::QUADRO),
        "todos os itens dos quadros devem estar em AX-QUADRO"
    );
    assert!(
        quadros
            .modelo
            .iter()
            .any(|e| matches!(&e.forma, Forma2D::Texto(t) if t.valor == "A DEFINIR")),
        "quadro de acabamentos deve marcar A DEFINIR nos campos ausentes"
    );

    // 3. PDF final bloqueado enquanto houver pendências.
    let op_pr = OpcoesDaPrancha::default();
    let op_pdf = OpcoesDoPdf::default();
    let bloqueado =
        exportar_pdf_caderno(&casa.projeto, &res.pranchas_criadas, &op_pr, &op_pdf, false);
    assert!(matches!(
        bloqueado,
        Err(ErroExportacaoCaderno::PendenciasEmAberto(ref v)) if v.len() == 6
    ));

    // 4. PDF rascunho NUNCA bloqueia e gera PDF 1.7 válido.
    let pdf = exportar_pdf_caderno(&casa.projeto, &res.pranchas_criadas, &op_pr, &op_pdf, true)
        .expect("PDF rascunho deve exportar mesmo com pendências");
    assert!(pdf.bytes.starts_with(b"%PDF-1.7"));
    assert!(pdf.bytes.len() > 2_000);

    // 5. DXF multi-prancha do caderno.
    let dxf = gerar_dxf_das_pranchas(
        &casa.projeto,
        &res.pranchas_criadas,
        &OpcoesDoDxf::default(),
    )
    .expect("gerar DXF do caderno");
    let dxf_txt = String::from_utf8_lossy(&dxf.bytes);
    assert!(dxf_txt.contains("SECTION"));
    assert!(dxf_txt.contains("AX-QUADRO"));
    assert!(dxf_txt.contains("EOF"));

    if let Some(dir) = dir_aceite_d7() {
        std::fs::write(dir.join("d7-casa-caderno.pdf"), &pdf.bytes).expect("gravar pdf aceite");
        std::fs::write(dir.join("d7-casa-caderno.dxf"), &dxf.bytes).expect("gravar dxf aceite");
    }
}

#[test]
fn rotulos_sem_sobreposicao_e_chamada_com_seta() {
    let casa = casa_d7::montar_casa_d7();
    let doc_cotas = etiquetas_da_planta(&casa.projeto, Some(casa.nivel_terreo));
    let colisoes = verificar_sobreposicao_textos(&doc_cotas);
    let doc_cotas_sup = etiquetas_da_planta(&casa.projeto, Some(casa.nivel_superior));
    assert!(
        verificar_sobreposicao_textos(&doc_cotas_sup).is_empty(),
        "sem sobreposição no pavimento superior"
    );
    assert!(
        colisoes.is_empty(),
        "não deve haver textos sobrepostos na cotagem arquitetônica: {colisoes:?}"
    );

    // Teste de estresse com 15 rótulos na mesma âncora: 0 sobreposições e chamada ativada.
    let candidatos: Vec<RotuloCandidato> = (0..15)
        .map(|i| RotuloCandidato {
            rotacao: 0.0,
            ancora: (1000.0, 1000.0),
            texto: format!("CÔMODO {i:02} (12,50 m²)"),
            altura_modelo: 110.0,
            reduzido: None,
            quebra: Vec::new(),
        })
        .collect();
    let pos = posicionar_rotulos_sem_sobreposicao(&candidatos, 50.0);
    assert_eq!(pos.len(), 15);
    assert!(
        pos.iter().any(|r| r.chamada.is_some()),
        "aglomerado denso deve acionar linha de chamada após 10 passos"
    );
}

#[test]
fn regeneracao_preserva_prancha_editada_e_opcoes_json() {
    let mut casa = casa_d7::montar_casa_d7();
    let opcoes = OpcoesDoCaderno::default();
    let plano = gerar(&casa.projeto, &opcoes);
    let res1 = aplicar(&mut casa.projeto, &plano).expect("primeira aplicação");
    let id_editada = res1.pranchas_criadas[0];

    marcar_prancha_editada(&mut casa.projeto, id_editada).expect("marcar editada");
    let pr_edit = casa.projeto.obter(id_editada).unwrap();
    assert_eq!(
        pr_edit
            .carimbo
            .campos
            .get(CAMPO_ORIGEM_CADERNO)
            .map(String::as_str),
        Some(ETIQUETA_EDITADO)
    );

    // Regenerar: a prancha editada permanece intacta e as demais são recriadas.
    let plano2 = gerar(&casa.projeto, &opcoes);
    let res2 = aplicar(&mut casa.projeto, &plano2).expect("regeneração");
    assert_eq!(res2.pranchas_preservadas, vec![id_editada]);
    assert!(casa.projeto.obter(id_editada).is_some());

    // Persistência JSON de OpcoesDoCaderno.
    let tmp = std::env::temp_dir().join("axiordos_d7_teste_opcoes");
    let arq = caminho_padrao(&tmp);
    assert!(arq.ends_with("AxiordosArq/caderno.json"));
    let mut custom = OpcoesDoCaderno {
        modo_rascunho: true,
        ..OpcoesDoCaderno::default()
    };
    custom.vistas.planta.escala = cad2d::caderno::EscalaPedida::Fixa(75);
    salvar_opcoes(&arq, &custom).expect("salvar opcoes");
    let lidas = carregar_opcoes(&arq).expect("carregar opcoes");
    assert_eq!(lidas, custom);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Bancada de desempenho (PR 9a, item 8): 500 paredes e 5 mil móveis geram o plano em menos de
/// 5 s em release. Fica `#[ignore]` (é medida, não teste de regressão); rodar uma vez com
/// `cargo test --release -p cad2d --test caderno_d7 -- --ignored --nocapture`.
#[test]
#[ignore = "bancada de desempenho: rodar em release com --ignored --nocapture"]
fn desempenho_500_paredes_e_5000_moveis_abaixo_de_5s() {
    let mut projeto = Projeto::novo("Desempenho D7");
    let (_nivel, _) = projeto
        .transacao("criar 500 paredes e 5000 móveis", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Galpão".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![],
                codigo: 1,
            });
            for i in 0..500usize {
                let x = (i % 50) as f64 * 1000.0;
                let y = (i / 50) as f64 * 1000.0;
                tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(x, y),
                    fim: PontoPlanta::novo(x + 900.0, y),
                    espessura: 150.0,
                    altura: 3000.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            for m in 0..5000usize {
                let x = (m % 100) as f64 * 600.0 + 100.0;
                let y = (m / 100) as f64 * 600.0 + 100.0;
                tx.inserir_movel(Movel {
                    ambiente: amb,
                    nome: format!("M{m}"),
                    posicao: Transformacao::translacao(x, y, 0.0),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 1,
                    bancada: None,
                });
            }
            Ok(n)
        })
        .expect("montar projeto estresse");

    let inicio = Instant::now();
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let _quadros = gerar_quadros_arquitetura(&projeto, (0.0, 0.0), 1.0);
    let duracao = inicio.elapsed();
    println!(
        "BANCADA D7: gerar caderno (500 paredes, 5000 móveis) = {:.3} s",
        duracao.as_secs_f64()
    );
    assert!(!plano.pranchas.is_empty());
    assert!(
        duracao.as_secs_f64() < 5.0,
        "geração do caderno demorou {:.2}s (limite 5s)",
        duracao.as_secs_f64()
    );
}

#[test]
fn regeneracao_nao_falha_com_vista_que_tem_desenho_proprio() {
    // Uma vista anotada pela planta (desenho próprio) não pode travar a geração: antes, o
    // caderno recusava a remoção e a geração inteira falhava.
    let mut casa = casa_d7::montar_casa_d7();
    let opcoes = OpcoesDoCaderno::default();
    let plano = gerar(&casa.projeto, &opcoes);
    let primeiro = aplicar(&mut casa.projeto, &plano).expect("primeira geração");
    let vista = primeiro.vistas_criadas[0];
    casa.projeto
        .transacao("desenho na vista", |tx| {
            tx.garantir_desenho_da_vista(vista).map(|_| ())
        })
        .expect("anotar a vista");
    let plano2 = gerar(&casa.projeto, &opcoes);
    aplicar(&mut casa.projeto, &plano2).expect("regenerar com a vista anotada");
    assert!(
        casa.projeto.obter(vista).is_some(),
        "a vista anotada fica no projeto"
    );
}

/// As etiquetas de cômodo do nível (as da planta do caderno: nome, área | N.A. nível | piso).
fn etiquetas_da_planta(
    projeto: &modelo::Projeto,
    nivel: Option<modelo::Id<modelo::Nivel>>,
) -> modelo::Documento2D {
    cad2d::vistas::gerar_planta(
        projeto,
        cad2d::vistas::Escopo::Nivel(nivel),
        &cad2d::vistas::ParametrosVista {
            etiquetas: cad2d::vistas::EtiquetasDeComodo::Caderno,
            ..cad2d::vistas::ParametrosVista::default()
        },
    )
    .documento
}
