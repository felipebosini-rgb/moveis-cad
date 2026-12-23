//! Testes da etapa 6D, parte 2, na aba Prancha: exportar DXF (o mesmo diálogo do PDF, com a
//! geração numa thread), importar o carimbo da empresa de um DXF (a janela do casamento das
//! etiquetas), aplicar numa prancha ou em todas, voltar ao padrão e o carimbo da empresa guardado
//! no disco. Tudo pelos mesmos métodos que os callbacks do Slint chamam.

use std::path::PathBuf;

use editor::Sessao;
use editor::exemplo::{dxf_do_carimbo_da_empresa, projeto_de_exemplo_com_obra};
use editor::prancha::operacoes::janelas_da_prancha;
use modelo::{FormatoDaPrancha, ModeloDoCarimbo};

use crate::prancha_teste::{Banco, Mesa, a3_montada};
use crate::prancha_ui::opcoes_de_destino;

fn banco() -> Banco {
    Banco::novo(Sessao::com_projeto(projeto_de_exemplo_com_obra()))
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("axiordos-6d-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    p
}

fn modelo_da_ativa(m: &Mesa<'_>) -> ModeloDoCarimbo {
    let id = m.sessao.prancha().prancha_ativa().expect("prancha aberta");
    m.sessao.projeto().obter(id).unwrap().carimbo.modelo.clone()
}

fn importar_o_exemplo(m: &mut Mesa<'_>) {
    m.ui.importar_carimbo(&dxf_do_carimbo_da_empresa(), "/qualquer/pasta/carimbo.dxf");
}

// ---------------------------------------------------------------------------------------
// Exportar DXF
// ---------------------------------------------------------------------------------------

#[test]
fn exportar_dxf_usa_o_mesmo_dialogo_confere_e_mostra_os_layouts() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.ui.abrir_exportar_dxf(m.sessao);
    let q = m.quadro();
    assert!(q.dialogos.exportar && q.dialogos.exportar_dxf && !q.dialogos.exportar_pronto);
    assert!(m.ui.exportar_e_dxf());
    assert_eq!(q.dialogos.exportar_pranchas.len(), 1);
    m.ui.gerar_exportacao(m.sessao);
    let q = m.quadro();
    assert!(
        q.dialogos.exportar_pronto,
        "{:?}",
        q.dialogos.exportar_mensagem
    );
    assert!(
        q.dialogos.exportar_resumo.contains("1 arquivo"),
        "{}",
        q.dialogos.exportar_resumo
    );
    assert!(
        q.dialogos.exportar_resumo.contains("layout(s)"),
        "{}",
        q.dialogos.exportar_resumo
    );
    let saida = m.ui.saida_gerada_para_teste().expect("gerada");
    assert_eq!(saida.arquivos.len(), 1);
    assert!(saida.arquivos[0].nome_sugerido.ends_with(".dxf"));
    // É um DXF de verdade, com o layout da prancha.
    let doc = folhas_e_janelas(&saida.arquivos[0].bytes);
    assert_eq!(doc.0, 1, "uma folha (layout)");
    assert_eq!(doc.1, 2, "duas janelas (planta e elevação)");
    // O diálogo do PDF não mostra o do DXF.
    m.ui.fechar_exportar();
    m.ui.abrir_exportar(m.sessao);
    let q = m.quadro();
    assert!(!q.dialogos.exportar_dxf);
}

/// O texto do DXF com as quebras de linha normalizadas (o gravador usa CRLF).
fn texto_do_dxf(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// (folhas, janelas) do DXF, contando o texto (o `app` não depende do `cad2d`): cada layout tem um
/// `AcDbLayout` (o do espaço do modelo, "Model", não é folha) e uma janela de sistema (a de número
/// 1), que também não conta.
fn folhas_e_janelas(bytes: &[u8]) -> (usize, usize) {
    let texto = texto_do_dxf(bytes);
    let layouts = texto.matches("\nAcDbLayout\n").count();
    let folhas = layouts.saturating_sub(1);
    let janelas = texto.matches("\nVIEWPORT\n").count();
    (folhas, janelas.saturating_sub(folhas))
}

#[test]
fn exportar_dxf_sem_prancha_marcada_recusa_e_um_dxf_por_prancha_nomeia_cada_arquivo() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.nova_prancha("Detalhes", FormatoDaPrancha::A3_PAISAGEM);
    m.ui.abrir_exportar_dxf(m.sessao);
    m.ui.marcar_todas_para_exportar(false);
    assert!(m.ui.iniciar_exportacao_dxf(m.sessao).is_none());
    assert!(m.quadro().dialogos.exportar_mensagem.contains("Marque"));
    m.ui.marcar_todas_para_exportar(true);
    m.ui.como_sai(true);
    m.ui.gerar_exportacao(m.sessao);
    let saida = m.ui.saida_gerada_para_teste().expect("gerada");
    assert_eq!(saida.arquivos.len(), 2);
    assert!(
        saida
            .arquivos
            .iter()
            .all(|a| a.nome_sugerido.ends_with(".dxf"))
    );
    // Na pasta, sem sobrescrever: o nome livre mantém a extensão `.dxf`.
    let pasta = pasta_temporaria("dxfs");
    let primeira = crate::saida_disco::gravar_pdfs_na_pasta(&pasta, &saida.arquivos).unwrap();
    let segunda = crate::saida_disco::gravar_pdfs_na_pasta(&pasta, &saida.arquivos).unwrap();
    assert_eq!(primeira.len(), 2);
    for c in &segunda {
        assert!(!primeira.contains(c));
        assert!(c.to_string_lossy().ends_with(").dxf"), "{}", c.display());
    }
    m.ui.exportacao_gravada(Ok(primeira), None);
    assert!(
        m.quadro()
            .dialogos
            .exportar_mensagem
            .contains("2 DXFs gravados")
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn o_dxf_gerado_na_thread_chega_igual_ao_gerado_na_hora() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.ui.abrir_exportar_dxf(m.sessao);
    m.ui.gerar_exportacao(m.sessao);
    let na_hora = m.ui.saida_gerada_para_teste().expect("gerada");
    // Agora pelo caminho da janela: o trabalho vai para uma thread de verdade.
    m.ui.marcar_todas_para_exportar(true);
    assert!(
        m.ui.saida_gerada_para_teste().is_none(),
        "mudar o pedido limpa o que estava gerado"
    );
    let trabalho = m.ui.iniciar_exportacao_dxf(m.sessao).expect("trabalho");
    let q = m.quadro();
    assert!(q.dialogos.exportar_gerando && !q.dialogos.exportar_pronto);
    // Enquanto gera, outro pedido não começa.
    assert!(m.ui.iniciar_exportacao_dxf(m.sessao).is_none());
    std::thread::spawn(move || trabalho.executar())
        .join()
        .unwrap();
    m.ui.concluir_exportacao_dxf();
    let q = m.quadro();
    assert!(!q.dialogos.exportar_gerando && q.dialogos.exportar_pronto);
    let da_thread = m.ui.saida_gerada_para_teste().expect("gerada");
    assert_eq!(da_thread.arquivos, na_hora.arquivos);
    assert_eq!(da_thread.avisos, na_hora.avisos);
    // Chamar de novo sem resposta nova não muda nada.
    m.ui.concluir_exportacao_dxf();
    assert!(m.ui.saida_gerada_para_teste().is_some());
}

#[test]
fn resposta_da_thread_que_chega_depois_de_o_dialogo_mudar_e_ignorada() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    // Mudou a marcação no meio.
    m.ui.abrir_exportar_dxf(m.sessao);
    let trabalho = m.ui.iniciar_exportacao_dxf(m.sessao).unwrap();
    m.ui.como_sai(true);
    trabalho.executar();
    m.ui.concluir_exportacao_dxf();
    let q = m.quadro();
    assert!(!q.dialogos.exportar_pronto && !q.dialogos.exportar_gerando);
    // Fechou o diálogo no meio.
    m.ui.abrir_exportar_dxf(m.sessao);
    let trabalho = m.ui.iniciar_exportacao_dxf(m.sessao).unwrap();
    m.ui.fechar_exportar();
    trabalho.executar();
    m.ui.concluir_exportacao_dxf();
    assert!(m.ui.saida_gerada_para_teste().is_none());
    // Fechou e abriu outro: a resposta do pedido velho também não vale.
    m.ui.abrir_exportar_dxf(m.sessao);
    let velho = m.ui.iniciar_exportacao_dxf(m.sessao).unwrap();
    m.ui.fechar_exportar();
    m.ui.abrir_exportar_dxf(m.sessao);
    let novo = m.ui.iniciar_exportacao_dxf(m.sessao).unwrap();
    velho.executar();
    m.ui.concluir_exportacao_dxf();
    assert!(
        m.ui.saida_gerada_para_teste().is_none(),
        "a resposta velha não vale"
    );
    assert!(
        m.quadro().dialogos.exportar_gerando,
        "o pedido novo continua"
    );
    novo.executar();
    m.ui.concluir_exportacao_dxf();
    assert!(m.ui.saida_gerada_para_teste().is_some());
}

#[test]
fn falha_ao_iniciar_a_thread_do_dxf_volta_o_dialogo_ao_normal() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.ui.abrir_exportar_dxf(m.sessao);
    let _perdido = m.ui.iniciar_exportacao_dxf(m.sessao).unwrap();
    m.ui.falha_ao_gerar_dxf("Não deu para iniciar a geração do DXF.".to_owned());
    let q = m.quadro();
    assert!(!q.dialogos.exportar_gerando);
    assert!(q.dialogos.exportar_mensagem.contains("Não deu"));
    // E dá para tentar de novo.
    assert!(m.ui.iniciar_exportacao_dxf(m.sessao).is_some());
}

// ---------------------------------------------------------------------------------------
// Importar o carimbo
// ---------------------------------------------------------------------------------------

#[test]
fn importar_abre_a_janela_com_o_casamento_sugerido_e_o_usuario_troca() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    importar_o_exemplo(&mut m);
    assert!(m.ui.tem_dialogo());
    let q = m.quadro();
    let d = &q.dialogos;
    assert!(d.carimbo_importar);
    assert_eq!(d.carimbo_arquivo, "carimbo.dxf", "sem a pasta");
    assert_eq!(d.carimbo_blocos.len(), 1);
    assert!(
        d.carimbo_blocos[0].contains("CARIMBO-EMPRESA"),
        "{:?}",
        d.carimbo_blocos
    );
    assert!(d.carimbo_info.contains("175 x 80 mm"), "{}", d.carimbo_info);
    assert!(d.carimbo_info.contains("4 campo"));
    let opcoes = opcoes_de_destino();
    assert_eq!(opcoes.len(), 10);
    assert_eq!(opcoes[0], "Preenchido à mão");
    let etiquetas: Vec<String> = d
        .carimbo_campos
        .iter()
        .map(|c| c.etiqueta.to_string())
        .collect();
    assert_eq!(etiquetas, ["OBRA", "Proprietário", "DESENHISTA", "TITULO"]);
    let destinos: Vec<&str> = d
        .carimbo_campos
        .iter()
        .map(|c| opcoes[c.destino as usize].as_str())
        .collect();
    assert_eq!(
        destinos,
        [
            "Projeto (automático)",
            "Cliente (automático)",
            "Preenchido à mão",
            "Título (automático)"
        ]
    );
    // OBRA e Proprietário casaram pelo apelido; as outras, não.
    assert_eq!(d.carimbo_campos[0].nota, "casada pelo apelido");
    assert_eq!(d.carimbo_campos[1].nota, "casada pelo apelido");
    assert_eq!(d.carimbo_campos[2].nota, "");
    // A pessoa troca: DESENHISTA passa a ser o Responsável; o Cliente, à mão.
    let responsavel = opcoes
        .iter()
        .position(|o| o.starts_with("Responsável"))
        .unwrap();
    m.ui.destino_do_campo_do_carimbo(2, responsavel);
    m.ui.destino_do_campo_do_carimbo(1, 0);
    // Índice fora da lista e campo que não existe não fazem nada.
    m.ui.destino_do_campo_do_carimbo(2, 99);
    m.ui.destino_do_campo_do_carimbo(99, 1);
    let q = m.quadro();
    let escolhido = |i: usize| opcoes[q.dialogos.carimbo_campos[i].destino as usize].clone();
    assert_eq!(escolhido(2), "Responsável (automático)");
    assert_eq!(escolhido(1), "Preenchido à mão");
    // Cancelar fecha e não muda a prancha.
    m.ui.fechar_importar_carimbo();
    assert!(!m.ui.tem_dialogo());
    assert_eq!(modelo_da_ativa(&m), ModeloDoCarimbo::AxiordosPadrao);
}

#[test]
fn aplicar_poe_o_carimbo_na_prancha_aberta_o_painel_mostra_o_campo_livre_e_desfazer_volta() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    importar_o_exemplo(&mut m);
    m.ui.aplicar_carimbo_importado(m.sessao);
    let q = m.quadro();
    assert!(!q.dialogos.carimbo_importar, "a janela fechou");
    assert_eq!(
        modelo_da_ativa(&m),
        ModeloDoCarimbo::Bloco {
            nome: "CARIMBO-EMPRESA".into()
        }
    );
    // O painel do carimbo: os automáticos e o campo livre DESENHISTA, vazio e editável.
    let p = q.paineis;
    assert!(p.carimbo_e_bloco);
    assert!(
        p.carimbo_modelo.contains("CARIMBO-EMPRESA"),
        "{}",
        p.carimbo_modelo
    );
    assert!(
        p.carimbo_empresa.contains("Sem carimbo da empresa"),
        "{}",
        p.carimbo_empresa
    );
    // Só os campos automáticos que o bloco tem (PROJETO, CLIENTE, TITULO), mais o livre.
    let etiquetas: Vec<String> = p.carimbo.iter().map(|c| c.etiqueta.to_string()).collect();
    assert_eq!(etiquetas, ["PROJETO", "CLIENTE", "TITULO", "DESENHISTA"]);
    let livre = p
        .carimbo
        .iter()
        .find(|c| c.etiqueta == "DESENHISTA")
        .expect("o campo livre do bloco aparece no painel");
    assert!(!livre.automatico && livre.valor.is_empty());
    m.ui.campo_do_carimbo(m.sessao, "DESENHISTA", "Fulano");
    let p = m.quadro().paineis;
    assert_eq!(
        p.carimbo
            .iter()
            .find(|c| c.etiqueta == "DESENHISTA")
            .unwrap()
            .valor,
        "Fulano"
    );
    // Um passo do desfazer para o "aplicar" (o do campo é outro).
    m.ui.desfazer(m.sessao);
    m.ui.desfazer(m.sessao);
    assert_eq!(modelo_da_ativa(&m), ModeloDoCarimbo::AxiordosPadrao);
    m.ui.refazer(m.sessao);
    assert!(matches!(modelo_da_ativa(&m), ModeloDoCarimbo::Bloco { .. }));
}

#[test]
fn aplicar_em_todas_as_pranchas_e_um_passo_so() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.nova_prancha("Detalhes", FormatoDaPrancha::A3_PAISAGEM);
    importar_o_exemplo(&mut m);
    m.ui.escopo_do_carimbo(true);
    assert!(m.quadro().dialogos.carimbo_todas);
    m.ui.aplicar_carimbo_importado(m.sessao);
    let usam = |m: &Mesa<'_>| {
        m.sessao
            .projeto()
            .vista()
            .pranchas_em_ordem()
            .into_iter()
            .filter(|(_, p)| matches!(p.carimbo.modelo, ModeloDoCarimbo::Bloco { .. }))
            .count()
    };
    assert_eq!(usam(&m), 2);
    m.ui.desfazer(m.sessao);
    assert_eq!(usam(&m), 0);
    // Voltar ao padrão em todas: um passo, e sem nada a fazer recusa sem passo.
    m.ui.refazer(m.sessao);
    assert_eq!(usam(&m), 2);
    m.ui.voltar_ao_carimbo_padrao(m.sessao, true);
    assert_eq!(usam(&m), 0);
    m.ui.voltar_ao_carimbo_padrao(m.sessao, true);
    assert!(m.quadro().paineis.carimbo_modelo.contains("padrão"));
    m.ui.desfazer(m.sessao);
    assert_eq!(usam(&m), 2);
    // Só nesta prancha.
    m.ui.voltar_ao_carimbo_padrao(m.sessao, false);
    assert_eq!(usam(&m), 1);
}

#[test]
fn aplicar_sem_guardar_nao_cria_carimbo_da_empresa_e_o_exportar_dxf_leva_o_bloco() {
    let mut b = banco();
    b.ui.caminho_do_carimbo =
        Some(pasta_temporaria("sem-guardar").join(crate::carimbo_disco::ARQUIVO_JSON));
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    importar_o_exemplo(&mut m);
    m.ui.aplicar_carimbo_importado(m.sessao);
    assert!(m.sessao.prancha().carimbo_da_empresa().is_none());
    assert!(!m.sessao.prancha().carimbo_da_empresa_alterado());
    assert!(!m.quadro().paineis.tem_carimbo_da_empresa);
    // O DXF da prancha leva o INSERT do bloco da empresa, com os atributos reescritos.
    m.ui.abrir_exportar_dxf(m.sessao);
    m.ui.gerar_exportacao(m.sessao);
    let saida = m.ui.saida_gerada_para_teste().expect("gerada");
    let texto = texto_do_dxf(&saida.arquivos[0].bytes);
    assert!(texto.contains("CARIMBO-EMPRESA"));
    // A etiqueta do ATTDEF (grupo 2) foi reescrita; o texto do «prompt» (grupo 3) continua o de origem.
    assert!(texto.contains("\n  2\nDESENHISTA\n"));
    assert!(texto.contains("\n  2\nPROJETO\n"));
    assert!(!texto.contains("\n  2\nOBRA\n"), "a etiqueta foi reescrita");
}

#[test]
fn guardar_como_da_empresa_grava_no_disco_e_a_prancha_nova_nasce_com_o_carimbo() {
    let pasta = pasta_temporaria("empresa");
    let json = pasta.join(crate::carimbo_disco::ARQUIVO_JSON);
    let mut b = banco();
    b.ui.caminho_do_carimbo = Some(json.clone());
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    importar_o_exemplo(&mut m);
    m.ui.guardar_carimbo_da_empresa(true);
    assert!(m.quadro().dialogos.carimbo_guardar);
    m.ui.aplicar_carimbo_importado(m.sessao);
    assert!(
        json.exists()
            && json
                .with_file_name(crate::carimbo_disco::ARQUIVO_DXF)
                .exists()
    );
    let q = m.quadro();
    assert!(q.paineis.tem_carimbo_da_empresa);
    assert!(q.paineis.carimbo_empresa.contains("CARIMBO-EMPRESA"));
    assert!(
        !m.sessao.prancha().carimbo_da_empresa_alterado(),
        "já gravou"
    );
    // Uma prancha NOVA nasce com ele.
    m.nova_prancha("Detalhes", FormatoDaPrancha::A3_PAISAGEM);
    assert!(matches!(modelo_da_ativa(&m), ModeloDoCarimbo::Bloco { .. }));
    // Outro programa (sessão nova) lê o carimbo do disco e também usa nas pranchas novas.
    let mut b2 = banco();
    b2.ui.caminho_do_carimbo = Some(json.clone());
    assert!(crate::carimbo_disco::carregar(&mut b2.sessao, Some(&json)).is_empty());
    let mut m2 = b2.mesa();
    m2.nova_prancha("Nova", FormatoDaPrancha::A3_PAISAGEM);
    assert!(matches!(
        modelo_da_ativa(&m2),
        ModeloDoCarimbo::Bloco { .. }
    ));
    // As janelas das pranchas antigas não mudam por causa disso (a nova está vazia).
    let id = m2.sessao.prancha().prancha_ativa().unwrap();
    assert!(janelas_da_prancha(m2.sessao.projeto(), id).is_empty());
    // Esquecer: as pranchas novas voltam ao padrão e os arquivos somem.
    m.ui.esquecer_carimbo_da_empresa(m.sessao);
    assert!(!json.exists());
    assert!(
        !json
            .with_file_name(crate::carimbo_disco::ARQUIVO_DXF)
            .exists()
    );
    assert!(!m.quadro().paineis.tem_carimbo_da_empresa);
    m.nova_prancha("Outra", FormatoDaPrancha::A3_PAISAGEM);
    assert_eq!(modelo_da_ativa(&m), ModeloDoCarimbo::AxiordosPadrao);
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn guardar_que_falha_no_disco_aplica_mesmo_assim_avisa_e_tenta_de_novo() {
    let pasta = pasta_temporaria("falha-guardar");
    std::fs::create_dir_all(&pasta).unwrap();
    let json = pasta.join(crate::carimbo_disco::ARQUIVO_JSON);
    std::fs::create_dir_all(&json).unwrap(); // o JSON é uma pasta: gravar falha
    let mut b = banco();
    b.ui.caminho_do_carimbo = Some(json.clone());
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    importar_o_exemplo(&mut m);
    m.ui.guardar_carimbo_da_empresa(true);
    m.ui.aplicar_carimbo_importado(m.sessao);
    assert!(matches!(modelo_da_ativa(&m), ModeloDoCarimbo::Bloco { .. }));
    assert!(
        m.sessao.prancha().carimbo_da_empresa_alterado(),
        "ficou por gravar"
    );
    let aviso = m.quadro().rotulos.aviso;
    assert!(
        aviso.contains("Não deu para gravar o carimbo da empresa"),
        "{aviso}"
    );
    assert!(aviso.contains("aplicado em 1 prancha"), "{aviso}");
    std::fs::remove_dir_all(&json).unwrap();
    m.ui.gravar_carimbo_pendente(m.sessao, true);
    assert!(!m.sessao.prancha().carimbo_da_empresa_alterado());
    assert!(json.exists());
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn arquivo_hostil_vira_mensagem_e_a_janela_nao_abre() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    for ruim in [
        &[0xFFu8, 0x00, 0x13, 0x37][..],
        b"",
        b"isto nao e um dxf\nnem de longe\n",
        b"AutoCAD Binary DXF\r\n\x1a\x00\x00\x00",
    ] {
        m.ui.importar_carimbo(ruim, "ruim.dxf");
        assert!(!m.ui.tem_dialogo(), "{ruim:?}");
        let q = m.quadro();
        assert!(!q.dialogos.carimbo_importar);
        assert!(
            q.rotulos
                .aviso
                .contains("Não deu para importar o carimbo de «ruim.dxf»"),
            "{ruim:?}: {}",
            q.rotulos.aviso
        );
    }
    assert_eq!(modelo_da_ativa(&m), ModeloDoCarimbo::AxiordosPadrao);
    // A falha de leitura do arquivo (grande demais, pasta) também vira mensagem.
    m.ui.falha_ao_ler_o_carimbo("O arquivo tem mais de 32 MB.".to_owned());
    assert!(!m.ui.tem_dialogo());
    assert!(m.quadro().rotulos.aviso.contains("32 MB"));
}

#[test]
fn esc_fecha_a_janela_do_carimbo_antes_dos_outros() {
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.ui.abrir_exportar(m.sessao);
    importar_o_exemplo(&mut m);
    assert!(m.ui.fechar_dialogo_do_topo());
    let q = m.quadro();
    assert!(!q.dialogos.carimbo_importar && q.dialogos.exportar);
}

#[test]
fn carimbo_da_empresa_estragado_cai_no_padrao_e_a_prancha_nova_nao_quebra() {
    let pasta = pasta_temporaria("estragado-ui");
    let json = pasta.join(crate::carimbo_disco::ARQUIVO_JSON);
    let mut b = banco();
    b.ui.caminho_do_carimbo = Some(json.clone());
    {
        let mut m = b.mesa();
        a3_montada(&mut m).unwrap();
        importar_o_exemplo(&mut m);
        m.ui.guardar_carimbo_da_empresa(true);
        m.ui.aplicar_carimbo_importado(m.sessao);
    }
    std::fs::write(&json, "{ estragado").unwrap();
    let mut b2 = banco();
    let avisos = crate::carimbo_disco::carregar(&mut b2.sessao, Some(&json));
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    let mut m2 = b2.mesa();
    m2.nova_prancha("Nova", FormatoDaPrancha::A3_PAISAGEM);
    assert_eq!(modelo_da_ativa(&m2), ModeloDoCarimbo::AxiordosPadrao);
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn varios_blocos_no_arquivo_o_usuario_escolhe_e_os_destinos_voltam_ao_sugerido() {
    // Um DXF com dois blocos de carimbo: o do exemplo e outro, com outros campos (montado pelo
    // texto do DXF do exemplo, trocando o nome e uma etiqueta do bloco, dentro do mesmo arquivo).
    let bytes = dxf_com_dois_blocos();
    let mut b = banco();
    let mut m = b.mesa();
    a3_montada(&mut m).unwrap();
    m.ui.importar_carimbo(&bytes, "dois.dxf");
    let q = m.quadro();
    assert_eq!(
        q.dialogos.carimbo_blocos.len(),
        2,
        "{:?}",
        q.dialogos.carimbo_blocos
    );
    let outro = q
        .dialogos
        .carimbo_blocos
        .iter()
        .position(|b| b.contains("SEGUNDO"))
        .expect("o segundo bloco");
    m.ui.destino_do_campo_do_carimbo(0, 0);
    m.ui.escolher_bloco_do_carimbo(outro);
    let q = m.quadro();
    assert_eq!(q.dialogos.carimbo_bloco as usize, outro);
    // Trocar de bloco refaz os destinos (o `OBRA` à mão de antes não vale para o outro bloco).
    assert!(
        q.dialogos
            .carimbo_campos
            .iter()
            .any(|c| c.etiqueta == "CLIENTE")
    );
    m.ui.escolher_bloco_do_carimbo(99);
    assert_eq!(
        m.quadro().dialogos.carimbo_bloco as usize,
        outro,
        "índice ruim não muda nada"
    );
    m.ui.aplicar_carimbo_importado(m.sessao);
    assert_eq!(
        modelo_da_ativa(&m),
        ModeloDoCarimbo::Bloco {
            nome: "SEGUNDO".into()
        }
    );
}

fn dxf_com_dois_blocos() -> Vec<u8> {
    editor::exemplo::dxf_com_dois_carimbos()
}
