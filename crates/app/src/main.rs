//! Axiordos Arq: o programa. É o **único** pacote que conhece o Slint e o sistema
//! operacional (pasta de configuração, diálogo de arquivo, janela).
//!
//! O Slint cria o dispositivo wgpu; o `vista3d` desenha a cena numa textura e o Slint a
//! mostra como `Image`. Tudo o que decide o que acontece (câmera, seleção, fita, abas)
//! mora no pacote `editor`; aqui só se traduzem eventos e se espelha o estado na tela.
//!
//! A aba **Planta** (etapa 5D-1) segue o mesmo desenho: o `Renderizador2D` do `vista3d` pinta o
//! `Quadro` do `editor::planta` numa textura do tamanho da área, e `planta_ui` guarda o estado da
//! aba (renderizador, conversor, relógio do duplo clique) e traduz o ponteiro, a roda e o seletor.
//! Na etapa 5D-2 a aba ganhou a **linha de comando** (mensagens, pedido, campo de texto, opções), o
//! teclado (`teclado.rs`: para onde cada tecla vai, com as regras de foco), os botões da paleta e
//! da faixa PLANTA 2D (`planta_botoes.rs`) e a barra de modos (ORTO, POLAR, CAPTURA, GRADE, SALTO,
//! DIN). Os eventos da janela passam por `tratar_tecla` e pelos `on_planta_*`, e tudo o que muda
//! o projeto vai para o arquivo por `depois_da_planta`.

// No Windows, a versão de release é um programa de janela (sem a janela de console atrás).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod a_conferir_ui;
mod a_definir_ui;
mod abertura_fundo;
mod abertura_gpu;
#[cfg(test)]
mod acervo_aparencia_teste;
mod acervo_app;
mod acervo_tela;
#[cfg(test)]
mod acervo_teste;
mod acervo_ui;
mod arquivo_ui;
#[cfg(test)]
mod avisos_da_eletrica_teste;
mod avisos_da_eletrica_ui;
#[cfg(test)]
mod avisos_dialogo_teste;
mod biblioteca_tela;
mod biblioteca_ui;
#[cfg(test)]
#[path = "../build_icone.rs"]
mod build_icone;
#[cfg(test)]
mod cabideiro_teste;
mod caderno_moveis_ui;
#[cfg(test)]
mod caixa_de_opcoes_teste;
mod caminho_ui;
#[cfg(test)]
mod capturas_canto_teste;
mod carimbo_disco;
mod catalogo_ui;
mod centralizacao_janela;
mod ceu_ui;
mod chapa_livre_ui;
#[cfg(test)]
mod codigos_sistema_teste;
mod completar_ui;
mod conferir_planta_ui;
mod configuracao_disco;
mod correr_ui;
mod corte_3d;
#[cfg(test)]
mod corte_3d_teste;
#[cfg(test)]
mod dados_escritorio_teste;
mod dados_escritorio_ui;
mod dados_projeto_ui;
mod decoracao_ui;
#[cfg(test)]
mod dialogo_na_frente_teste;
#[cfg(test)]
mod dialogos_rolagem_teste;
mod edicao_livre_ui;
mod edicao_movel_ui;
mod eletro_ui;
mod eletrodutos_ui;
#[cfg(test)]
mod eletrodutos_ui_teste;
#[cfg(test)]
mod encaixe_teste;
mod encaixe_ui;
mod exportacao_ui;
mod faxina_projeto_ui;
mod filtro_da_janela;
mod formato;
mod foto_final;
mod foto_final_ui;
mod gaveteiro_ui;
#[cfg(test)]
mod icone_teste;
mod ifc_ui;
mod imagem_ui;
#[cfg(test)]
mod importacao_arquiteto_teste;
mod importacao_fundo;
mod importacao_ui;
mod indireta_ui;
mod inserir_ui;
#[cfg(test)]
mod instalacoes_ui_teste;
#[cfg(feature = "rvt")]
mod leitura_rvt;
mod maquina_ui;
#[cfg(test)]
mod marcenaria_quadros_teste;
mod memoria_do_sistema;
mod miniatura_objeto;
#[cfg(test)]
mod modelo_arquiteto_teste;
mod modelo_arquiteto_ui;
#[cfg(test)]
mod modelos_de_canto_teste;
#[cfg(test)]
mod modelos_em_l_teste;
mod movel_ui;
mod niveis_ui;
mod obra_objetos_ui;
mod obra_ui;
mod peca_ui;
mod perfil_arquivo_ui;
mod perfil_dxf_ui;
mod peso_projeto_ui;
mod planta_botoes;
#[cfg(test)]
mod planta_interacao;
#[cfg(test)]
mod planta_simples;
#[cfg(test)]
mod planta_teste;
mod planta_ui;
#[cfg(test)]
mod ponto_de_instalacao_teste;
#[cfg(test)]
mod prancha_carimbo_teste;
#[cfg(any(test, debug_assertions))]
mod prancha_teste;
mod prancha_ui;
mod projeto_aberto;
mod propriedades_objeto_ui;
mod quarentena_ui;
mod reconhecimento_disco;
#[cfg(feature = "rvt")]
mod revit_ui;
mod saida_disco;
mod saidas_arquitetura_ui;
mod seta_corte_ui;
mod simplificacao_ui;
mod tabelas_disco;
mod teclado;
mod tipo_de_arquivo;
mod trabalho_de_bloco;
#[cfg(test)]
mod virar_chapa_teste;
mod virar_chapa_ui;
mod vista_corte_ui;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::arquivo_ui::{faixa_da_troca, juntar_faixa};
use crate::importacao_ui::{AchadoTela, Pedido, TelaArquivoNaoAbre, TelaDeImportacao};
use crate::projeto_aberto::ProjetoAberto;
use crate::teclado::{
    AtalhoDeArquivo, Destino, EstadoDaTela, EstadoDoCampo, Foco, foco_da_aba, rotear,
};
use crate::tipo_de_arquivo::{Rota, TipoDeArquivo};
use editor::bandejas::{self, TipoSelecao};
use editor::exemplo::projeto_de_exemplo_com_obra;
use editor::{
    AcaoCamera, Botoes, Contexto, EsquemaMouse, Ferramenta, Item, Modificadores, ModoDeTrabalho,
    PASSO_DE_GIRO_DECORACAO_GRAUS, Sessao, TipoProjecao, VistaPronta,
};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use vista3d::desenho2d::Renderizador2D;
use vista3d::realista::ModoCompatibilidade;
use vista3d::{
    FUNDO_MAQUETE, ModoVista, OpcoesDesenho, OpcoesRealista, OrigemDoSol, Renderizador,
    VarianteMaquete,
};

slint::include_modules!();

/// Tempo máximo entre dois cliques para valer como duplo clique.
const DUPLO_CLIQUE: Duration = Duration::from_millis(400);
/// Distância (px lógicos) a partir da qual um arrasto com o botão esquerdo vira caixa de seleção.
const LIMIAR_DE_ARRASTO: f64 = 4.0;
/// Pixels de rolagem do Slint por passo de roda (uma "marca" da roda vale 60 px no Slint).
const PIXELS_POR_PASSO: f64 = 60.0;

struct Estado {
    projeto: ProjetoAberto,
    render: Option<Renderizador>,
    versao_da_cena: u64,
    /// Quantas vezes o projeto aberto foi trocado (novo, abrir, fechar). A tela de exportação
    /// descarta a conferência quando este número muda.
    trocas_de_projeto: u64,
    sujo: bool,
    /// Luz indireta do Realista: a placa a permite e o relógio da câmera parada (ver
    /// `indireta_ui`).
    indireta_disponivel: bool,
    relogio: indireta_ui::RelogioDaParada,
    /// O diagnóstico da luz indireta no terminal (`AXIORDOS_DIAGNOSTICO_INDIRETA=1`).
    diagnostico_no_terminal: indireta_ui::DiagnosticoNoTerminal,
    /// Avisos do Realista que já foram para o terminal (cada um sai uma vez).
    avisos_impressos: Vec<String>,
    botoes: Botoes,
    /// A máquina do Ctrl da cópia no Mover (2D-5): o Ctrl apertado e solto sozinho alterna a cópia.
    ctrl_da_copia: teclado::EstadoDoCtrl,
    cursor: (f64, f64),
    pressionado_em: (f64, f64),
    camera_arrastada: bool,
    caixa_inicio: Option<(f64, f64)>,
    /// Objeto já selecionado (decoração ou modelo livre) sobre o qual o botão esquerdo foi pressionado (candidato
    /// a arrasto).
    decoracao_pressionada: Option<editor::Alvo>,
    /// Arrasto de decoração cancelado por `Esc` enquanto o botão esquerdo ainda estava pressionado:
    /// evita disparar caixa de seleção ou clique ao mover/soltar o botão (AC5).
    arrasto_decoracao_cancelado: bool,
    ultimo_clique: Option<(Instant, (f64, f64))>,
    /// Os cliques na vista no modo de edição do modelo livre (a contagem de 1 a 3 cliques seguidos).
    ultimo_clique_livre: Option<editor::escolha::UltimoClique>,
    /// Base do relógio desses cliques (segundos desde aqui).
    relogio_livre: Instant,
    ultimo_meio: Option<Instant>,
    arquivo_de_configuracao: Option<PathBuf>,
    /// O que as bandejas mostram foi calculado para esta versão da cena e esta seleção.
    chave_das_bandejas: Option<(u64, Vec<Item>, Contexto)>,
    /// A seleção que o painel e a vista 3D mostram (`redesenhar` a grava). Quando a planta muda a
    /// seleção, `depois_da_planta` compara com ela para refazer o painel. Nasce sem nada.
    selecao_na_tela: Option<planta_ui::ChaveDaSelecao>,
    /// Opções do modo Realista (hora do sol, norte do projeto): preferência de vista, não do
    /// projeto. Qualidade de navegação; a imagem final fica para o PR 3.
    realista: OpcoesRealista,
    /// Configuração do pacote `arquivo` (relógio, recuperação, limites).
    cfg: arquivo::Configuracao,
    /// O diálogo de arquivo aberto (travado, recuperação, salvar alterações, erros).
    dialogo: Option<arquivo_ui::DialogoAtivo>,
    /// Aviso discreto sob as abas (some ao ser dispensado).
    faixa: String,
    /// O painel "Modelo do arquiteto" (B3a-b): as setas, a busca, a recusa e o último espelho.
    modelo_arquiteto: modelo_arquiteto_ui::EstadoDoPainel,
    /// O programa abriu pelo processador (sem placa de vídeo usável): o aviso volta a cada troca
    /// de projeto, por último na faixa.
    aviso_sem_placa: bool,
    /// Quando a trava da recuperação pendente foi renovada pela última vez.
    renovada_em: Instant,
    /// A trava foi perdida enquanto outro diálogo estava aberto: o aviso espera ele fechar.
    trava_perdida_pendente: Option<Option<String>>,
    /// A tela de importação aberta (o modelo já lido e medido; o projeto ainda não mudou).
    importacao: Option<TelaDeImportacao>,
    /// Tela dedicada B18 quando um arquivo escolhido para importar não abriu.
    arquivo_nao_abre: Option<TelaArquivoNaoAbre>,
    /// A importação de IFC (leitura em segundo plano e a tela de níveis e diferenças).
    ifc: ifc_ui::EstadoIfc,
    saidas: saidas_arquitetura_ui::EstadoSaidas,
    /// O caderno dos móveis (M6b): a tela, a prévia em segundo plano e o pronto para aplicar.
    caderno_moveis: caderno_moveis_ui::EstadoDoCadernoMoveis,
    a_conferir: a_conferir_ui::EstadoAConferir,
    a_definir: a_definir_ui::EstadoADefinir,
    planta_dwg: conferir_planta_ui::EstadoPlantaDwg,
    /// O segundo `Renderizador`, o da prévia 3D da tela de importação.
    render_previa: Option<Renderizador>,
    /// Versão da cena da prévia que o `render_previa` tem (0 = nenhuma).
    versao_da_previa: u64,
    /// A prévia precisa de um quadro novo.
    previa_suja: bool,
    /// O modelo das linhas da árvore da tela de importação. Fica o mesmo enquanto a tela está
    /// aberta: só as linhas que mudaram são atualizadas (trocar o modelo inteiro instancia de
    /// novo todas as linhas da árvore, que não é virtualizada).
    linhas_importacao: Option<Rc<VecModel<LinhaImpUi>>>,
    /// A importação lendo em segundo plano (ver `importacao_fundo`). Enquanto há uma, o botão
    /// Importar fica desligado e o painel de progresso aparece.
    leitura_em_curso: Option<importacao_fundo::LeituraEmCurso>,
    /// O trabalho pesado de um bloco (Corrigir, aplicar simplificação, reduzir texturas) em segundo
    /// plano (ver `trabalho_de_bloco`). Só um por vez.
    trabalho_de_bloco: Option<trabalho_de_bloco::EmCurso>,
    /// A abertura de um projeto lendo em segundo plano (ver `abertura_fundo`). Enquanto há uma, o
    /// painel modal de abertura está na tela e nada troca nem grava o projeto.
    abertura_em_curso: Option<abertura_fundo::AberturaEmCurso>,
    /// A recuperação do início do programa espera a abertura em curso terminar (ver
    /// `arquivo_ui::iniciar_recuperacoes`).
    recuperacoes_adiadas: bool,
    /// O catálogo da empresa em uso e a tela dele.
    catalogo: catalogo_ui::EstadoDoCatalogo,
    /// A tela do acervo e os créditos (PR 3).
    acervo: acervo_ui::EstadoDoAcervo,
    /// A biblioteca da empresa (PR 9): a pasta lida, os diálogos de guardar, editar e excluir.
    biblioteca: biblioteca_ui::EstadoDaBiblioteca,
    /// O céu do Realista escolhido do acervo (PR 4): o HDR na memória e a leitura em curso.
    ceu: ceu_ui::EstadoDoCeu,
    /// O painel "Propriedades do móvel" da bandeja direita.
    painel_movel: movel_ui::EstadoDoPainel,
    painel_peca: peca_ui::EstadoDaPeca,
    /// O painel "Chapa livre" da bandeja direita (E1).
    chapa_livre: chapa_livre_ui::EstadoDaChapaLivre,
    /// O painel "Peso do projeto" (etapa Q8a).
    peso_projeto: peso_projeto_ui::EstadoDoPesoProjeto,
    faxina_projeto: faxina_projeto_ui::EstadoDaFaxinaProjeto,
    /// O diálogo "Gerar vista 2D do corte" (menu Exibir, com o corte 3D ligado).
    vista_corte: vista_corte_ui::EstadoDaVistaCorte,
    /// A aba "Corte 3D" (PR 3): aberta ou recolhida, a faixa do arrasto e o pedido de teste.
    corte_3d: corte_3d::EstadoDoCorte3d,
    /// A janela de prévia de simplificação de blocos (etapa Q8c).
    simplificacao: simplificacao_ui::EstadoDaSimplificacao,
    /// O painel "Gaveteiro" (medidas de construção das gavetas e a prévia 3D).
    gaveteiro: gaveteiro_ui::EstadoDoGaveteiro,
    correr: correr_ui::EstadoDoCorrer,
    /// O diálogo "Inserir móvel".
    insercao: inserir_ui::EstadoDeInsercao,
    /// O diálogo "Completar com o catálogo" (o que falta no móvel do iPad).
    completar: completar_ui::EstadoDeCompletar,
    /// A janela "Virar chapa" (V3a): a escolha da pessoa; a conversão é a da `Sessao`.
    virar_chapa: virar_chapa_ui::EstadoDeVirarChapa,
    /// O diálogo "Inserir eletrodoméstico" e a bandeja do eletrodoméstico selecionado (PR 5).
    eletro: eletro_ui::EstadoDoEletro,
    /// A exportação de imagem (o dispositivo do Slint e a thread de exportação).
    imagem: imagem_ui::EstadoDaImagem,
    /// A foto final (Cycles): uma por vez, e o pedido de cancelar.
    foto: foto_final_ui::EstadoDaFoto,
    /// Níveis de detalhe das decorações pesadas, gerados fora da thread da interface.
    niveis: niveis_ui::EstadoDosNiveis,
    /// O nível e o cômodo abertos no painel de obra do Modo Arquitetura (etapa B2).
    obra: obra_ui::EstadoDaObra,
    /// A aba Planta (o renderizador 2D, o conversor do quadro e o relógio do duplo clique).
    planta: planta_ui::EstadoDaPlanta,
    /// A elevação da edição do móvel (metade esquerda da área de vistas).
    elevacao: edicao_movel_ui::EstadoDaElevacao,
    /// A janela "Caminho da fresa", se aberta.
    caminho: caminho_ui::Compartilhado,
    /// A aba Prancha (o renderizador 2D da folha, os painéis, os diálogos e as tabelas de penas).
    prancha: prancha_ui::EstadoDaAbaPrancha,
}

type Compartilhado = Rc<RefCell<Estado>>;

fn modo_da_tela(i: i32) -> ModoVista {
    match i {
        0 => ModoVista::Sombreado,
        2 => ModoVista::RaioX,
        3 => ModoVista::SoArestas,
        4 => ModoVista::Maquete {
            variante: VarianteMaquete::Colorida,
        },
        5 => ModoVista::Maquete {
            variante: VarianteMaquete::Branca,
        },
        6 => ModoVista::Maquete {
            variante: VarianteMaquete::Esboco,
        },
        7 => ModoVista::Realista,
        _ => ModoVista::SombreadoComArestas,
    }
}

fn indice_do_modo(m: ModoVista) -> i32 {
    match m {
        ModoVista::Sombreado => 0,
        ModoVista::SombreadoComArestas => 1,
        ModoVista::RaioX => 2,
        ModoVista::SoArestas => 3,
        ModoVista::Maquete { variante } => 4 + variante as i32,
        ModoVista::Realista => 7,
    }
}

/// "15:30" a partir da hora local do sol (a direção manual não tem hora: "manual").
fn hora_em_texto(o: &OpcoesRealista) -> String {
    match o.sol.origem {
        OrigemDoSol::Geografica(l) => {
            let minutos = (l.hora_local.rem_euclid(24.0) * 60.0).round() as i32 % 1440;
            format!("{:02}:{:02}", minutos / 60, minutos % 60)
        }
        OrigemDoSol::Manual { .. } => "manual".to_string(),
    }
}

/// O texto do botão do relevo das fotos (a opção `relevo_das_fotos` do Realista).
fn relevo_em_texto(ligado: bool) -> &'static str {
    if ligado {
        "Relevo das texturas: ligado"
    } else {
        "Relevo das texturas: desligado"
    }
}

/// O texto do botão do modo de compatibilidade do Realista.
fn compatibilidade_em_texto(m: ModoCompatibilidade) -> &'static str {
    match m {
        ModoCompatibilidade::Automatico => "Compat.: auto",
        ModoCompatibilidade::Normal => "Compat.: normal",
        ModoCompatibilidade::Compativel => "Compat.: ligado",
    }
}

/// O próximo modo de compatibilidade na ordem automático, normal, ligado.
fn proxima_compatibilidade(m: ModoCompatibilidade) -> ModoCompatibilidade {
    match m {
        ModoCompatibilidade::Automatico => ModoCompatibilidade::Normal,
        ModoCompatibilidade::Normal => ModoCompatibilidade::Compativel,
        ModoCompatibilidade::Compativel => ModoCompatibilidade::Automatico,
    }
}

fn esquema_da_tela(i: i32) -> EsquemaMouse {
    match i {
        1 => EsquemaMouse::Promob,
        2 => EsquemaMouse::AutoCad,
        _ => EsquemaMouse::SketchUp,
    }
}

fn indice_do_esquema(e: EsquemaMouse) -> i32 {
    match e {
        EsquemaMouse::SketchUp => 0,
        EsquemaMouse::Promob => 1,
        EsquemaMouse::AutoCad => 2,
    }
}

/// Índice do modo de trabalho na tela: 0 marcenaria, 1 arquitetura (o mesmo da barra do
/// cabeçalho).
fn modo_de_trabalho_da_tela(i: i32) -> ModoDeTrabalho {
    match i {
        1 => ModoDeTrabalho::Arquitetura,
        _ => ModoDeTrabalho::Marcenaria,
    }
}

fn indice_do_modo_de_trabalho(m: ModoDeTrabalho) -> i32 {
    match m {
        ModoDeTrabalho::Marcenaria => 0,
        ModoDeTrabalho::Arquitetura => 1,
    }
}

fn vista_da_tela(i: i32) -> VistaPronta {
    VistaPronta::TODAS[(i.max(0) as usize).min(VistaPronta::TODAS.len() - 1)]
}

/// Nome da vista pronta em que a câmera está, ou "Livre".
fn nome_da_vista(s: &Sessao) -> &'static str {
    let c = s.camera();
    VistaPronta::TODAS
        .into_iter()
        .find(|v| {
            let (az, el) = v.angulos();
            let dif_az = (c.azimute - az).rem_euclid(360.0);
            !(0.01..=359.99).contains(&dif_az) && (c.elevacao - el).abs() < 0.01
        })
        .map_or("Livre", |v| match v {
            VistaPronta::Isometrica => "Iso",
            outra => outra.nome(),
        })
}

/// "1 móvel selecionado", "3 objetos selecionados"; vazio sem seleção.
fn legenda_da_selecao(s: &Sessao) -> String {
    let itens: Vec<Item> = s.selecao().itens().collect();
    let so = |f: fn(&Item) -> bool| itens.iter().all(f);
    match itens.len() {
        0 => String::new(),
        n if so(|i| matches!(i, Item::Movel(_))) => {
            format!(
                "{n} {} selecionado{}",
                if n == 1 { "móvel" } else { "móveis" },
                if n == 1 { "" } else { "s" }
            )
        }
        n if so(|i| matches!(i, Item::Chapa(_))) => {
            format!(
                "{n} chapa{} selecionada{}",
                if n == 1 { "" } else { "s" },
                if n == 1 { "" } else { "s" }
            )
        }
        n if so(|i| matches!(i, Item::Decoracao(_))) => {
            format!(
                "{n} decoraç{} selecionada{}",
                if n == 1 { "ão" } else { "ões" },
                if n == 1 { "" } else { "s" }
            )
        }
        n if so(|i| matches!(i, Item::Luminaria(_))) => {
            format!(
                "{n} luminária{} selecionada{}",
                if n == 1 { "" } else { "s" },
                if n == 1 { "" } else { "s" }
            )
        }
        n if so(|i| matches!(i, Item::ModeloLivre(_))) => format!(
            "{n} {} selecionado{}",
            if n == 1 {
                "modelo livre"
            } else {
                "modelos livres"
            },
            if n == 1 { "" } else { "s" }
        ),
        n => format!("{n} objetos selecionados"),
    }
}

/// Espelha as bandejas da direita (móvel selecionado, chapas, estrutura).
fn sincronizar_bandejas(app: &Janela, e: &mut Estado) {
    let chave = (
        e.projeto.sessao.versao_da_cena(),
        e.projeto.sessao.selecao().itens().collect::<Vec<_>>(),
        e.projeto.sessao.selecao().contexto(),
    );
    if e.chave_das_bandejas.as_ref() == Some(&chave) {
        return;
    }
    // As medidas do modelo livre saem da malha em cache: ela sai em dia aqui, antes da leitura.
    e.projeto.sessao.atualizar_modelos_livres();
    let (projeto, selecao) = (e.projeto.sessao.projeto(), e.projeto.sessao.selecao());
    let sessao = &e.projeto.sessao;
    let resumo = bandejas::resumo_da_selecao_com(
        projeto,
        selecao,
        |id| sessao.posicao_da_decoracao(id),
        |id| {
            let medidas = sessao.medidas_do_modelo_livre(id)?;
            let posicao = sessao.posicao_do_alvo(editor::Alvo::ModeloLivre(id))?;
            Some((medidas, posicao))
        },
    );
    decoracao_ui::espelhar(app, resumo.posicao_da_decoracao);
    decoracao_ui::espelhar_identidade(app, &resumo);
    biblioteca_ui::espelhar_menu(app, sessao);
    decoracao_ui::espelhar_quarentena_e_b14(app, sessao);
    quarentena_ui::espelhar(app, sessao);
    eletro_ui::espelhar_bandeja(app, sessao, &mut e.eletro);
    app.set_sel_tipo(match resumo.tipo {
        TipoSelecao::Nada => 0,
        TipoSelecao::Movel => 1,
        TipoSelecao::Chapa => 2,
        // O modelo livre usa a categoria da decoração no Slint (um objeto 3D sem móvel).
        TipoSelecao::Decoracao | TipoSelecao::ModeloLivre => 3,
        TipoSelecao::Varios => 4,
    });
    app.set_sel_rotulo(
        match resumo.tipo {
            TipoSelecao::Nada | TipoSelecao::Movel => "MÓVEL SELECIONADO",
            TipoSelecao::Chapa => "CHAPA SELECIONADA",
            TipoSelecao::Decoracao => "DECORAÇÃO SELECIONADA",
            TipoSelecao::ModeloLivre => "MODELO LIVRE",
            TipoSelecao::Varios => "SELEÇÃO",
        }
        .into(),
    );
    app.set_sel_titulo(resumo.titulo.into());
    app.set_sel_selo(resumo.selo.into());
    let rotulos = if resumo.tipo == TipoSelecao::Chapa {
        ["Comprimento (mm)", "Largura (mm)", "Espessura (mm)"]
    } else {
        ["Largura (mm)", "Profundidade (mm)", "Altura (mm)"]
    };
    let campos: Vec<CampoUi> = resumo
        .dimensoes
        .map(|d| {
            rotulos
                .iter()
                .zip(d)
                .map(|(r, v)| CampoUi {
                    rotulo: (*r).into(),
                    valor: formato::mm(v).into(),
                })
                .collect()
        })
        .unwrap_or_default();
    app.set_sel_campos(ModelRc::new(VecModel::from(campos)));
    let materiais: Vec<MaterialUi> = resumo
        .materiais
        .iter()
        .map(|m| MaterialUi {
            nome: m.nome.as_str().into(),
            cor: m
                .cor
                .map_or(Color::from_rgb_u8(0xee, 0xf4, 0xf3), |[r, g, b]| {
                    Color::from_rgb_u8(r, g, b)
                }),
            tem_cor: m.cor.is_some(),
            espessura: m.espessura.as_str().into(),
        })
        .collect();
    app.set_sel_materiais(ModelRc::new(VecModel::from(materiais)));
    app.set_sel_aviso(
        match resumo.ajustes_manuais {
            0 => String::new(),
            1 => "1 ajuste manual preservado.".into(),
            n => format!("{n} ajustes manuais preservados."),
        }
        .into(),
    );
    let linhas = bandejas::chapas_do_selecionado(projeto, selecao);
    let total: usize = linhas.iter().map(|l| l.quantidade).sum();
    app.set_chapas_total(if linhas.is_empty() {
        SharedString::new()
    } else {
        formato::pecas(total).into()
    });
    let chapas: Vec<ChapaUi> = linhas
        .iter()
        .map(|l| ChapaUi {
            nome: l.rotulo().into(),
            quantidade: l.quantidade.to_string().into(),
            medida: format!(
                "{} × {}",
                formato::mm(l.comprimento_mm),
                formato::mm(l.largura_mm)
            )
            .into(),
        })
        .collect();
    app.set_chapas(ModelRc::new(VecModel::from(chapas)));
    let estrutura: Vec<EstruturaUi> = bandejas::estrutura(projeto, selecao)
        .into_iter()
        .map(|l| EstruturaUi {
            texto: l.texto.into(),
            detalhe: l.detalhe.into(),
            nivel: i32::from(l.nivel),
            selecionado: l.selecionado,
        })
        .collect();
    app.set_estrutura(ModelRc::new(VecModel::from(estrutura)));
    e.chave_das_bandejas = Some(chave);
}

/// Espelha o estado da sessão nas propriedades da janela.
fn sincronizar(app: &Janela, e: &mut Estado) {
    propriedades_objeto_ui::ao_mudar_selecao(app, &e.projeto.sessao);
    let s = &e.projeto.sessao;
    let info = formato::info(s.ferramenta(), s.esquema());
    app.set_ferramenta_id(info.id.into());
    app.set_ferramenta_nome(info.nome.into());
    // A dica do rodapé: a mensagem em andamento (a fita fala o que fazer a seguir; uma
    // importação diz o que aconteceu) ou, sem ela, a dica da ferramenta.
    let mensagem = s.status();
    app.set_ferramenta_dica(if mensagem.is_empty() {
        info.dica.into()
    } else {
        mensagem.into()
    });
    let pendentes = s.laudos_pendentes().len();
    app.set_laudos_pendentes_texto(match pendentes {
        0 => "".into(),
        1 => "1 bloco com problemas encontrados".into(),
        n => format!("{n} blocos com problemas encontrados").into(),
    });
    app.set_medida_rotulo(info.medida.into());
    app.set_paralela(s.camera().projecao == TipoProjecao::Paralela);
    app.set_camera_legenda(
        format!(
            "{} · {}",
            if s.camera().projecao == TipoProjecao::Paralela {
                "Paralela"
            } else {
                "Perspectiva"
            },
            nome_da_vista(s)
        )
        .into(),
    );
    app.set_selecao_legenda(legenda_da_selecao(s).into());
    app.set_nome_projeto(s.projeto().meta().nome.as_str().into());
    app.set_modo_vista(indice_do_modo(s.modo_vista()));
    app.set_corte_ligado(s.corte_3d().is_some());
    app.set_mostrar_a_demolir(s.mostrar_a_demolir());
    app.set_tem_a_demolir(s.tem_a_demolir());
    app.set_mostrar_modelo_do_arquiteto(s.mostrar_modelo_do_arquiteto());
    app.set_tem_modelo_do_arquiteto(s.tem_modelo_do_arquiteto());
    app.set_realista_hora(hora_em_texto(&e.realista).into());
    app.set_realista_norte(format!("{}°", e.realista.sol.norte_graus.round() as i32).into());
    app.set_realista_compat(compatibilidade_em_texto(e.realista.compatibilidade).into());
    app.set_realista_relevo(relevo_em_texto(e.realista.relevo_das_fotos).into());
    ceu_ui::espelhar(app, e);
    indireta_ui::atualizar_texto(app, e);
    obra_ui::espelhar(app, e);
    app.set_aba_ativa(match s.abas().ativa() {
        editor::Aba::Planta => 0,
        editor::Aba::Vista3d => 1,
        editor::Aba::Prancha => 2,
    });
    app.set_dividida(s.abas().dividida());
    app.set_pode_desfazer(s.pode_desfazer());
    app.set_pode_refazer(s.pode_refazer());
    app.set_esquema(indice_do_esquema(s.esquema()));
    app.set_modo_trabalho(indice_do_modo_de_trabalho(
        s.configuracao().modo_de_trabalho(),
    ));
    // No modo de edição do modelo livre, o campo do rodapé é a caixa do modo; na fita, o texto da fita.
    if let Some(texto) = s.caixa_de_medidas_livre() {
        app.set_medida_texto(texto.into());
    } else if s.ferramenta() == Ferramenta::FitaMetrica {
        app.set_medida_texto(s.fita().texto_digitado().into());
    } else {
        app.set_medida_texto("".into());
    }
    sincronizar_bandejas(app, e);
    edicao_movel_ui::espelhar(app, &mut e.projeto.sessao, &mut e.elevacao);
    movel_ui::espelhar(app, e);
    let _ = e.projeto.sessao.versao_da_cena();
    app.set_aviso_ferragens_3d(e.projeto.sessao.resumo_avisos_ferragens_3d().into());
    peca_ui::espelhar(app, e);
    chapa_livre_ui::espelhar(app, e);
    gaveteiro_ui::espelhar(app, e);
    correr_ui::espelhar(app, e);
    peso_projeto_ui::espelhar(app, e);
    faxina_projeto_ui::espelhar(app, e);
    simplificacao_ui::espelhar(app, e);
    // O diálogo da vista 2D: ao trocar de projeto, ele sai de "calculando" junto com o cálculo solto (R1).
    vista_corte_ui::espelhar(app, e);
    encaixe_ui::espelhar_com_quarentena(app, &e.projeto.sessao);
    modelo_arquiteto_ui::espelhar(app, e);
    a_conferir_ui::espelhar(app, &e.projeto.sessao);
    arquivo_ui::espelhar(app, e);
    corte_3d::espelhar(app, e);
}

/// Pede um quadro novo.
fn redesenhar(app: &Janela, e: &mut Estado) {
    e.sujo = true;
    // O que a sessão aplicou ao projeto (importar, desfazer, refazer) vai para o arquivo. Sem
    // esperar: se a thread de trabalho está com o documento, fica para o próximo tique.
    let eventos = e.projeto.drenar();
    arquivo_ui::tratar_eventos(app, e, eventos);
    // O céu do Realista segue o projeto (escolha, giro, desfazer, abrir): antes da tela, que o mostra.
    ceu_ui::sincronizar(e);
    edicao_livre_ui::sincronizar(app, &mut e.projeto.sessao);
    virar_chapa_ui::sincronizar(app, e);
    sincronizar(app, e);
    e.selecao_na_tela = Some(planta_ui::chave_da_selecao(&e.projeto.sessao));
    // O que se pode aplicar na tela do acervo depende do projeto: um desfazer ou refazer muda isso.
    acervo_ui::atualizar_se_aberta(app, e);
    // O caminho da fresa é do projeto de quando a janela abriu: com outro, ela fecha.
    caminho_ui::conferir(app, e, None);
    app.window().request_redraw();
}

fn definir_caixa(app: &Janela, inicio: Option<(f64, f64)>, fim: (f64, f64)) {
    match inicio {
        None => app.set_caixa_visivel(false),
        Some(i) => {
            let k = f64::from(app.window().scale_factor());
            let (x0, y0) = (i.0.min(fim.0) / k, i.1.min(fim.1) / k);
            let (x1, y1) = (i.0.max(fim.0) / k, i.1.max(fim.1) / k);
            app.set_caixa_x(x0 as f32);
            app.set_caixa_y(y0 as f32);
            app.set_caixa_largura((x1 - x0) as f32);
            app.set_caixa_altura((y1 - y0) as f32);
            app.set_caixa_toca(fim.0 < i.0);
            app.set_caixa_visivel(true);
        }
    }
}

fn id_sob_o_cursor(e: &Estado, pos: (f64, f64)) -> u32 {
    match (&e.render, pos.0 >= 0.0 && pos.1 >= 0.0) {
        (Some(r), true) => r.ler_id_em(pos.0 as u32, pos.1 as u32),
        _ => 0,
    }
}

/// Passa a escala da tela (pixels físicos por pixel lógico) à sessão.
fn atualizar_escala(app: &Janela, e: &mut Estado) {
    e.projeto
        .sessao
        .definir_escala(f64::from(app.window().scale_factor()));
}

fn ao_mover_o_ponteiro(app: &Janela, e: &mut Estado, pos: (f64, f64), mods: Modificadores) {
    atualizar_escala(app, e);
    let k = e.projeto.sessao.escala();
    let (dx, dy) = (pos.0 - e.cursor.0, pos.1 - e.cursor.1);
    let antes = e.cursor;
    e.cursor = pos;
    let tem_botao = e.botoes.esquerdo || e.botoes.meio || e.botoes.direito;
    // Depois do Esc, ou de um arrasto da seta cancelado pelo botão do meio ou direito, o resto do clique esquerdo
    // não faz nada.
    if e.corte_3d.seta_cancelada && e.botoes.esquerdo {
        return;
    }
    if e.projeto.sessao.corte_ajustavel().ligado() {
        crate::seta_corte_ui::espelhar(app, &mut e.projeto.sessao, pos, !tem_botao);
    }
    if e.projeto.sessao.arrastando_alca_corte() {
        if !e.botoes.esquerdo {
            // O soltar se perdeu: a alça não segue o ponteiro sem botão.
            e.projeto.sessao.soltar_alca_do_corte();
            corte_3d::parar_parada(e);
            redesenhar(app, e);
        } else {
            if e.projeto.sessao.arrastar_alca_do_corte(pos, mods.ctrl) {
                redesenhar(app, e);
                corte_3d::armar_parada(app, e);
            }
            return;
        }
    }
    if tem_botao && (dx != 0.0 || dy != 0.0) {
        let botoes = e.botoes;
        let acao = e
            .projeto
            .sessao
            .arrastar_camera_em(antes, botoes, mods, dx, dy);
        if acao != AcaoCamera::Nada {
            // A câmera cancela a borracha no meio do arrasto (B5).
            e.projeto.sessao.cancelar_borracha();
            e.camera_arrastada = true;
            e.decoracao_pressionada = None;
            e.projeto.sessao.cancelar_arrasto_decoracao();
            definir_caixa(app, None, pos);
            e.caixa_inicio = None;
            redesenhar(app, e);
            return;
        }
        if botoes.esquerdo
            && !botoes.meio
            && !e.camera_arrastada
            && e.projeto.sessao.arrastando_decoracao()
        {
            if e.projeto.sessao.atualizar_arrasto_decoracao(pos.0, pos.1) {
                redesenhar(app, e);
            }
            return;
        }
        // O Puxar e o Contorno pegam a face, e o Mover, o Girar e a Escala marcam o primeiro ponto, quando o arrasto
        // passa do limiar; a prévia e a distância acompanham o cursor (D3).
        if botoes.esquerdo
            && !botoes.meio
            && !e.camera_arrastada
            && matches!(
                e.projeto.sessao.ferramenta(),
                Ferramenta::Puxar
                    | Ferramenta::Offset
                    | Ferramenta::Mover
                    | Ferramenta::Girar
                    | Ferramenta::Escala
            )
        {
            e.projeto.sessao.arrastar_puxar(pos, LIMIAR_DE_ARRASTO * k);
            redesenhar(app, e);
            return;
        }
        // A borracha marca as arestas que o cursor cruza com o botão apertado (B5).
        if botoes.esquerdo
            && !botoes.meio
            && !e.camera_arrastada
            && e.projeto.sessao.ferramenta() == Ferramenta::Borracha
        {
            e.projeto.sessao.borracha_arrastar(antes, pos);
            redesenhar(app, e);
            return;
        }
        let selecionando = botoes.esquerdo
            && !botoes.meio
            && !e.camera_arrastada
            && !e.arrasto_decoracao_cancelado
            && e.projeto.sessao.ferramenta() == Ferramenta::Selecionar;
        if selecionando {
            let d = ((pos.0 - e.pressionado_em.0).powi(2) + (pos.1 - e.pressionado_em.1).powi(2))
                .sqrt();
            if let Some(alvo) = e
                .decoracao_pressionada
                .filter(|_| !mods.ctrl && !mods.shift && !mods.alt)
            {
                if d > LIMIAR_DE_ARRASTO * k {
                    let inicio = e.pressionado_em;
                    if e.projeto
                        .sessao
                        .iniciar_arrasto(alvo, inicio.0, inicio.1)
                        .is_ok()
                    {
                        e.projeto.sessao.atualizar_arrasto_decoracao(pos.0, pos.1);
                        redesenhar(app, e);
                    } else {
                        e.decoracao_pressionada = None;
                    }
                }
            } else if e.caixa_inicio.is_some() || d > LIMIAR_DE_ARRASTO * k {
                let inicio = *e.caixa_inicio.get_or_insert(e.pressionado_em);
                definir_caixa(app, Some(inicio), pos);
            }
        }
    }
    if e.projeto.sessao.ferramenta() == Ferramenta::FitaMetrica
        || e.projeto.sessao.ferramenta() == Ferramenta::Encaixar
        || e.projeto.sessao.editando_livre().is_some()
    {
        e.projeto.sessao.fita_mover(pos.0, pos.1);
        redesenhar(app, e);
    }
}

fn ao_apertar(app: &Janela, e: &mut Estado, botao: i32, pos: (f64, f64)) {
    passo_da_copia(e, teclado::EventoDoCtrl::Mouse);
    match botao {
        0 => e.botoes.esquerdo = true,
        1 => e.botoes.meio = true,
        2 => e.botoes.direito = true,
        _ => return,
    }
    if botao == 0 {
        e.corte_3d.seta_cancelada = false;
    } else if e.projeto.sessao.arrastando_alca_corte() {
        // Meio ou direito no meio do arrasto da seta: o arrasto termina e o resto deste clique não faz nada.
        e.projeto.sessao.soltar_alca_do_corte();
        e.corte_3d.seta_cancelada = true;
        redesenhar(app, e);
        return;
    }
    // Um arrasto novo da câmera: o deslocar põe a âncora no cursor de novo.
    e.projeto.sessao.comecar_arrasto_da_camera();
    e.pressionado_em = pos;
    e.cursor = pos;
    e.caixa_inicio = None;
    e.decoracao_pressionada = None;
    e.arrasto_decoracao_cancelado = false;
    // Um arrasto da alça que ficou pendente (soltar perdido) termina aqui, antes de tudo.
    e.projeto.sessao.soltar_alca_do_corte();
    // A alça do plano de corte tem prioridade: pegá-la não seleciona nem arrasta a câmera.
    if botao == 0 && e.projeto.sessao.pegar_alca_do_corte(pos) {
        // A seta pegou: o texto digitado e não aplicado (sem Enter) é descartado, para o foco que sai não o aplicar.
        corte_3d::descartar_pendente(app, e);
        corte_3d::armar_parada(app, e);
        return;
    }
    // A borracha só marca enquanto o botão está apertado: o aperto começa o arrasto dela.
    if botao == 0 && e.projeto.sessao.ferramenta() == Ferramenta::Borracha {
        if e.projeto.sessao.editando_livre().is_some() {
            e.projeto.sessao.borracha_apertar(pos);
            redesenhar(app, e);
        }
        return;
    }
    // Com uma ferramenta de desenho, a captura do aperto fica guardada: o soltar pode vir de outro pixel (B6).
    if botao == 0 {
        e.projeto.sessao.desenho_apertar(pos);
    }
    if botao == 0 {
        let id = id_sob_o_cursor(e, pos);
        e.decoracao_pressionada = e.projeto.sessao.alvo_arrastavel_no_id(id);
    }
    if botao == 1 {
        let agora = Instant::now();
        if e.ultimo_meio
            .is_some_and(|t| agora.duration_since(t) < DUPLO_CLIQUE)
        {
            if e.projeto.sessao.duplo_clique_do_meio() != AcaoCamera::Nada {
                redesenhar(app, e);
            }
            e.ultimo_meio = None;
        } else {
            e.ultimo_meio = Some(agora);
        }
    }
}

/// Solta a câmera e a decoração quando nenhum botão ficou apertado (fim de um arrasto da seta ou de um clique cancelado).
fn zerar_arrastos_sem_botao(e: &mut Estado) {
    if !(e.botoes.esquerdo || e.botoes.meio || e.botoes.direito) {
        e.camera_arrastada = false;
        e.arrasto_decoracao_cancelado = false;
    }
}

fn ao_soltar(app: &Janela, e: &mut Estado, botao: i32, pos: (f64, f64), mods: Modificadores) {
    // Soltar o botão com o Ctrl apertado também o desarma: o Ctrl segurado no fim de um arrasto não liga a cópia depois.
    passo_da_copia(e, teclado::EventoDoCtrl::Mouse);
    match botao {
        0 => e.botoes.esquerdo = false,
        1 => e.botoes.meio = false,
        2 => e.botoes.direito = false,
        _ => return,
    }
    if botao == 0 && e.corte_3d.seta_cancelada {
        // A trava: depois do Esc, ou do botão do meio ou direito que cancelou a seta, o soltar do esquerdo não seleciona
        // nem arrasta.
        e.corte_3d.seta_cancelada = false;
        zerar_arrastos_sem_botao(e);
        return;
    }
    if botao == 0 && e.projeto.sessao.arrastando_alca_corte() {
        e.projeto.sessao.soltar_alca_do_corte();
        corte_3d::parar_parada(e);
        zerar_arrastos_sem_botao(e);
        redesenhar(app, e);
        return;
    }
    if botao == 0 {
        e.decoracao_pressionada = None;
    }
    if botao == 0 && e.projeto.sessao.ferramenta() == Ferramenta::Borracha {
        // Soltar a borracha apaga as marcas num passo só. Se a câmera mexeu, a borracha foi cancelada.
        if e.camera_arrastada {
            e.projeto.sessao.cancelar_borracha();
        }
        e.projeto.sessao.borracha_soltar();
        redesenhar(app, e);
    } else if botao == 0 && !e.camera_arrastada && !e.arrasto_decoracao_cancelado {
        if e.projeto.sessao.arrastando_decoracao() {
            if let Err(erro) = e.projeto.sessao.finalizar_arrasto_decoracao() {
                e.projeto
                    .sessao
                    .definir_mensagem(format!("Não foi possível mover o objeto: {erro}"));
            }
        } else if let Some(inicio) = e.caixa_inicio.take() {
            if e.projeto.sessao.editando_livre().is_some() {
                e.projeto
                    .sessao
                    .selecionar_caixa_na_edicao(inicio, pos, mods);
            } else {
                e.projeto.sessao.selecionar_caixa(inicio, pos, mods);
            }
            definir_caixa(app, None, pos);
        } else if e.projeto.sessao.editando_livre().is_some() {
            // No modo de edição do modelo livre, um, dois ou três cliques seguidos escolhem (ver `escolha`).
            let id = id_sob_o_cursor(e, pos);
            let quando = e.relogio_livre.elapsed().as_secs_f64();
            let clique = editor::escolha::contar_clique(e.ultimo_clique_livre, quando, pos);
            e.ultimo_clique_livre = Some(clique);
            if e.projeto.sessao.ferramenta() == Ferramenta::Selecionar {
                let saiu_para_outro =
                    e.projeto
                        .sessao
                        .clicar_na_edicao_livre(pos, mods, clique.contagem);
                // O clique em outro objeto já saiu do modo: guarda-o para o duplo clique seguinte (fora do modo),
                // que passa a editar esse outro (M9).
                if saiu_para_outro {
                    e.ultimo_clique = Some((Instant::now(), pos));
                }
            } else if e.projeto.sessao.ferramenta().e_de_desenho() {
                // B6: arrastar com a ferramenta de desenho não é um clique só. Sem início ainda, o ponto do aperto
                // vira o primeiro clique, e o soltar, o segundo. Com início, vale só o soltar.
                e.projeto.sessao.soltar_com_desenho(
                    id,
                    e.pressionado_em,
                    pos,
                    mods,
                    LIMIAR_DE_ARRASTO,
                );
            } else {
                e.projeto.sessao.clicar_em(id, pos.0, pos.1, mods);
            }
        } else {
            let id = id_sob_o_cursor(e, pos);
            let agora = Instant::now();
            // Duplo clique só vale com a ferramenta de seleção: com a fita, dois cliques
            // rápidos (por exemplo, encadeando medidas) são dois pontos.
            let k = e.projeto.sessao.escala();
            let duplo = e.projeto.sessao.ferramenta() == Ferramenta::Selecionar
                && e.ultimo_clique.is_some_and(|(t, p)| {
                    agora.duration_since(t) < DUPLO_CLIQUE
                        && ((p.0 - pos.0).powi(2) + (p.1 - pos.1).powi(2)).sqrt() < 6.0 * k
                });
            if duplo {
                e.ultimo_clique = None;
                e.projeto.sessao.duplo_clique_em(id, pos.0, pos.1);
            } else {
                e.ultimo_clique = Some((agora, pos));
                e.projeto.sessao.clicar_em(id, pos.0, pos.1, mods);
            }
        }
        redesenhar(app, e);
    }
    if !(e.botoes.esquerdo || e.botoes.meio || e.botoes.direito) {
        e.camera_arrastada = false;
        e.arrasto_decoracao_cancelado = false;
    }
}

/// O que uma tecla de atalho da barra de ferramentas pede.
#[derive(Debug, PartialEq)]
enum Atalho {
    Ferramenta(Ferramenta),
    EnquadrarTudo,
}

/// Atalhos de uma letra das ferramentas que já existem: Espaço seleciona, T fita métrica,
/// O orbitar, H panorâmica, Z zoom, Shift+Z zoom extensões. Com uma medida sendo digitada na
/// fita, as letras são da medida (por exemplo o "m" de "1,2m"), não atalhos.
fn atalho_de_ferramenta(e: &Estado, texto: &str, ctrl: bool, shift: bool) -> Option<Atalho> {
    if ctrl {
        return None;
    }
    let digitando = e.projeto.sessao.ferramenta() == Ferramenta::FitaMetrica
        && !e.projeto.sessao.fita().texto_digitado().is_empty();
    if digitando {
        return None;
    }
    atalho_da_letra(texto, shift)
}

/// A letra (ou o Espaço) de um atalho. Quem decide entre Zoom e Zoom extensões é o Shift, e
/// não a caixa da letra: com Caps Lock ligado o texto é "Z" sem Shift, e isso é Zoom.
fn atalho_da_letra(texto: &str, shift: bool) -> Option<Atalho> {
    Some(match texto {
        " " => Atalho::Ferramenta(Ferramenta::Selecionar),
        "t" | "T" => Atalho::Ferramenta(Ferramenta::FitaMetrica),
        "o" | "O" => Atalho::Ferramenta(Ferramenta::Orbitar),
        "h" | "H" => Atalho::Ferramenta(Ferramenta::Panoramica),
        "z" | "Z" if shift => Atalho::EnquadrarTudo,
        "z" | "Z" => Atalho::Ferramenta(Ferramenta::Zoom),
        _ => return None,
    })
}

fn ao_digitar(app: &Janela, e: &mut Estado, texto: &str, ctrl: bool, shift: bool) {
    // Esc com o arrasto da seta em curso: o corte volta à cota do começo, e o Esc não vai para o resto. Com a trava e
    // o botão esquerdo ainda apertado, o Esc repetido (a tecla repete sozinha) também não chega ao resto: o segundo
    // Esc limparia a seleção.
    if texto == "\u{1b}" {
        if e.projeto.sessao.arrastando_alca_corte() {
            e.projeto.sessao.cancelar_alca_do_corte();
            corte_3d::parar_parada(e);
            e.corte_3d.seta_cancelada = true;
            redesenhar(app, e);
            return;
        }
        if e.corte_3d.seta_cancelada && e.botoes.esquerdo {
            return;
        }
    }
    let eh = |alvos: &[&str]| alvos.contains(&texto);
    // No modo de edição do modelo livre, setas, Enter, Delete e os dígitos são do modo (ver `edicao_livre_ui`).
    if !ctrl && edicao_livre_ui::tecla(&mut e.projeto.sessao, texto) {
        redesenhar(app, e);
        return;
    }
    // G agrupa e Shift + G desagrupa, no modo e com a caixa vazia. Vale com qualquer ferramenta: com uma operação no
    // meio, a sessão não faz nada.
    if let Some(c) = edicao_livre_ui::comando_de_grupo(&e.projeto.sessao, texto, shift)
        && !ctrl
    {
        edicao_livre_ui::executar_comando_de_grupo(&mut e.projeto.sessao, c);
        redesenhar(app, e);
        return;
    }
    // No modo de edição, com a caixa vazia e sem Ctrl, L, R, C, E, P, F, M, Q, S e B trocam de ferramenta (linha,
    // retângulo, círculo, borracha, puxar, contorno, mover, girar, escala e pintar). G e Shift + G são de grupo, e vêm antes.
    // O Ctrl+S é o de salvar, e não entra aqui.
    if let Some(f) = edicao_livre_ui::ferramenta_da_letra(&e.projeto.sessao, texto)
        && !ctrl
    {
        e.projeto.sessao.definir_ferramenta(f);
        redesenhar(app, e);
        return;
    }
    // Enter livre na vista 3D com um modelo livre selecionado abre o modo de edição.
    if !ctrl
        && eh(&["\n", "\r"])
        && app.get_planta_linha_texto().is_empty()
        && edicao_livre_ui::entrar_pelo_enter(&mut e.projeto.sessao)
    {
        redesenhar(app, e);
        return;
    }
    if ctrl && eh(&["z", "\u{1a}"]) {
        if shift {
            e.projeto.sessao.refazer();
        } else {
            e.projeto.sessao.desfazer();
        }
    } else if ctrl && eh(&["y", "\u{19}"]) {
        e.projeto.sessao.refazer();
    } else if eh(&["\u{1b}"]) {
        if e.projeto.sessao.arrastando_decoracao() && e.botoes.esquerdo {
            e.arrasto_decoracao_cancelado = true;
        }
        e.decoracao_pressionada = None;
        e.projeto.sessao.tecla_esc();
    } else if !ctrl
        && eh(&["r", "R"])
        && e.projeto.sessao.encaixando().is_none()
        && !(e.projeto.sessao.ferramenta() == Ferramenta::FitaMetrica
            && !e.projeto.sessao.fita().texto_digitado().is_empty())
    {
        let graus = if shift {
            -PASSO_DE_GIRO_DECORACAO_GRAUS
        } else {
            PASSO_DE_GIRO_DECORACAO_GRAUS
        };
        match e.projeto.sessao.girar_decoracao_ativa(graus) {
            Ok(true) => {}
            Ok(false) => return,
            Err(erro) => {
                e.projeto
                    .sessao
                    .definir_mensagem(format!("Não foi possível girar o objeto: {erro}"));
            }
        }
    } else if let Some(atalho) = atalho_de_ferramenta(e, texto, ctrl, shift) {
        match atalho {
            Atalho::Ferramenta(f) => e.projeto.sessao.definir_ferramenta(f),
            Atalho::EnquadrarTudo => e.projeto.sessao.enquadrar_tudo(),
        }
    } else if e.projeto.sessao.ferramenta() == Ferramenta::FitaMetrica {
        // Inclusive o Delete (\u{7f}): apaga o dígito da medida, e nunca um objeto (ver `rotear`).
        if eh(&["\u{8}", "\u{7f}"]) {
            e.projeto.sessao.fita_apagar();
        } else if eh(&["\n", "\r"]) {
            let _ = e.projeto.sessao.fita_enter();
        } else {
            for c in texto.chars().filter(|c| !ctrl && !c.is_control()) {
                e.projeto.sessao.fita_digitar(c);
            }
        }
    } else {
        return;
    }
    redesenhar(app, e);
}

/// Abre o diálogo de arquivo **sem bloquear** o laço de eventos: o `await` devolve o controle
/// ao Slint enquanto o diálogo está aberto (no Linux o `rfd` o roda numa thread própria e acorda
/// o executor ao terminar), então a janela continua a repintar e a responder. Como o estado só é
/// emprestado depois do `await`, não há empréstimo aberto durante o diálogo.
///
/// O "Trazer arquivo para este projeto": os formatos do Abrir, menos o projeto (ver
/// `tipo_de_arquivo::aplicar_filtros`).
async fn escolher_arquivo_para_trazer() -> Option<PathBuf> {
    // Só nas compilações de teste: sob Xvfb não há diálogo de arquivo do sistema.
    if cfg!(debug_assertions)
        && let Some(c) = std::env::var_os("AXIORDOS_TESTE_MODELO").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(c));
    }
    let dialogo = rfd::AsyncFileDialog::new().set_title("Trazer arquivo para este projeto");
    tipo_de_arquivo::aplicar_filtros(dialogo, false)
        .pick_file()
        .await
        .map(|arquivo| arquivo.path().to_path_buf())
}

/// "Trazer arquivo para este projeto": o arquivo escolhido (pela extensão) vai para a tela de
/// importação dele, no projeto aberto. Um `.axarq` não entra num projeto: é o Abrir.
fn trazer_para_o_projeto(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    if tipo_de_arquivo::skp_sem_leitor(&caminho, cfg!(feature = "skp")) {
        e.projeto.sessao.definir_mensagem(
            "Este programa foi compilado sem o leitor de .skp: não dá para trazer este arquivo.",
        );
    } else {
        match tipo_de_arquivo::tipo_do_arquivo(&caminho) {
            Some(TipoDeArquivo::Projeto) => e.projeto.sessao.definir_mensagem(
                "Um projeto (.axarq) não entra em outro: abra-o com Arquivo > Abrir.",
            ),
            Some(tipo) => comecar_importacao(app, e, caminho, tipo),
            None => {
                let nome = caminho
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                e.projeto.sessao.definir_mensagem(format!(
                    "Não sei trazer «{nome}»: os formatos são modelos 3D, IFC{} e plantas (DWG, DXF).",
                    if cfg!(feature = "rvt") { ", Revit" } else { "" }
                ));
            }
        }
    }
    redesenhar(app, e);
}

/// Começa a importação de `caminho` (já reconhecido como `tipo`) no projeto aberto: a tela certa
/// para cada formato. Nada entra no projeto antes de a pessoa confirmar a tela.
pub(crate) fn comecar_importacao(
    app: &Janela,
    e: &mut Estado,
    caminho: PathBuf,
    tipo: TipoDeArquivo,
) {
    match tipo_de_arquivo::rota_de_importacao(tipo) {
        Some(Rota::Modelo3d) => abrir_importacao(app, e, caminho),
        Some(Rota::Ifc) => ifc_ui::comecar(app, e, caminho),
        #[cfg(feature = "rvt")]
        Some(Rota::Revit) => ifc_ui::comecar_revit(app, e, caminho, None),
        Some(Rota::Planta) => conferir_planta_ui::comecar(app, e, caminho),
        None => {}
    }
}

/// Lê o modelo do arquivo `caminho`, mede e abre a tela de importação. **Nada entra no
/// projeto** até a pessoa confirmar a tela: um erro de leitura (ou do arquivo) vai para a barra
/// de status e a tela não abre.
fn abrir_importacao(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    // A leitura e a medição rodam numa thread de trabalho (ver `importacao_fundo`): a janela segue
    // respondendo, e o tique abre a tela de importação quando a leitura termina. Os limites de
    // espessura de chapa vêm do padrão construtivo da sessão (`Sessao::padrao_da_empresa`).
    importacao_fundo::comecar(app, e, caminho);
}

/// Aplica `f` à tela de importação aberta e atualiza a tela.
fn mudar_importacao(app: &Janela, e: &mut Estado, f: impl FnOnce(&mut TelaDeImportacao)) {
    if let Some(tela) = e.importacao.as_mut() {
        f(tela);
    }
    espelhar_importacao(app, e, "");
    app.window().request_redraw();
}

/// Aplica `f` à tela de importação aberta, que pode recusar a mudança (a importação está sendo
/// recalculada): a recusa vai para a faixa de erro da tela, e a tela segue como estava.
fn mudar_importacao_recusavel(
    app: &Janela,
    e: &mut Estado,
    f: impl FnOnce(&mut TelaDeImportacao) -> Result<(), String>,
) {
    let mut erro = String::new();
    if let Some(tela) = e.importacao.as_mut()
        && let Err(recusa) = f(tela)
    {
        erro = recusa;
    }
    espelhar_importacao(app, e, &erro);
    app.window().request_redraw();
}

/// Aplica `f` à tela de importação aberta quando só a **câmera** da prévia muda (roda do mouse,
/// reenquadrar): nada do que a tela espelha (árvore, detalhe, tamanho) muda, então só a prévia
/// é redesenhada.
fn mudar_camera_da_importacao(app: &Janela, e: &mut Estado, f: impl FnOnce(&mut TelaDeImportacao)) {
    if let Some(tela) = e.importacao.as_mut() {
        f(tela);
    }
    e.previa_suja = true;
    app.window().request_redraw();
}

/// Fecha a tela de importação sem pôr nada no projeto.
fn cancelar_importacao(app: &Janela, e: &mut Estado) {
    fechar_importacao(app, e);
}

fn fechar_importacao(app: &Janela, e: &mut Estado) {
    // Fechar a tela com uma resposta ou troca de unidade calculando descarta o cálculo: a barra não
    // pode continuar dizendo que trabalha.
    if e.importacao
        .as_ref()
        .is_some_and(TelaDeImportacao::trabalhando)
    {
        e.projeto.sessao.definir_mensagem(String::new());
    }
    e.importacao = None;
    e.projeto.sessao.cancelar_troca();
    e.linhas_importacao = None;
    e.versao_da_previa = 0;
    espelhar_importacao(app, e, "");
    // O teclado volta para a vista 3D (a tela tinha o foco).
    app.invoke_focar_vista();
    redesenhar(app, e);
}

/// Confirma a tela: põe o modelo no projeto como a pessoa escolheu. Se a sessão recusar (limite
/// de bytes do projeto, por exemplo), a tela continua aberta e diz por quê.
fn confirmar_importacao(app: &Janela, e: &mut Estado) {
    let Some(tela) = e.importacao.as_ref() else {
        return;
    };
    // A importação está sendo recalculada (uma decisão ou a unidade): confirmar agora deixaria
    // de fora a resposta que ainda não chegou.
    if tela.trabalhando() {
        e.projeto.sessao.definir_mensagem(
            "A importação está sendo recalculada; espere ela terminar e confirme depois."
                .to_string(),
        );
        redesenhar(app, e);
        return;
    }
    // "Simplificar depois de importar": depois de confirmar, a prévia de simplificação abre sobre o bloco.
    let simplificar = tela.simplificar_depois();
    // Com um bloco à espera ("Trocar por outro arquivo"), o arquivo troca o recurso dele em vez de
    // entrar como bloco novo. O alvo veio com a leitura e está na tela (não numa marca da sessão).
    // O resultado leva o recurso do bloco que entrou (`None` quando tudo virou chapa).
    let resultado = match tela.troca() {
        Some(bloco) => tela
            .confirmar_troca(&mut e.projeto.sessao, bloco)
            .map(|()| {
                e.projeto
                    .sessao
                    .projeto()
                    .malhas()
                    .obter(bloco)
                    .map(|objeto| objeto.recurso)
            }),
        None => tela.confirmar(&mut e.projeto.sessao).map(|resultado| {
            resultado.decoracao.and_then(|id| {
                e.projeto
                    .sessao
                    .projeto()
                    .malhas()
                    .obter(id)
                    .map(|objeto| objeto.recurso)
            })
        }),
    };
    match resultado {
        Ok(recurso) => {
            e.projeto.sessao.enquadrar_tudo();
            fechar_importacao(app, e);
            if simplificar {
                match recurso {
                    Some(recurso) => {
                        simplificacao_ui::abrir_para_recurso(app, e, recurso);
                        if !e.simplificacao.aberta {
                            e.projeto.sessao.definir_mensagem(
                                "Não foi possível abrir a simplificação. Use «Peso do projeto…» → «Simplificar».".to_owned(),
                            );
                            redesenhar(app, e);
                        }
                    }
                    None => {
                        e.projeto.sessao.definir_mensagem(
                            "Tudo virou chapa: não há bloco para simplificar.".to_owned(),
                        );
                        redesenhar(app, e);
                    }
                }
            }
        }
        Err(erro) => {
            espelhar_importacao(app, e, &erro.to_string());
            redesenhar(app, e);
        }
    }
}

/// A lista da interface já tem exatamente estes textos (para não trocar o modelo, e com ele
/// recriar os itens, quando nada mudou).
fn mesma_lista(modelo: &ModelRc<SharedString>, textos: &[SharedString]) -> bool {
    modelo.row_count() == textos.len()
        && textos
            .iter()
            .enumerate()
            .all(|(i, t)| modelo.row_data(i).as_ref() == Some(t))
}

/// Espelha a tela de importação (ou o fato de não haver nenhuma) na interface. `erro` é o
/// texto de uma recusa da confirmação, vazio quando não há.
pub(crate) fn espelhar_importacao(app: &Janela, e: &mut Estado, erro: &str) {
    let ui = app.global::<ImportacaoUi>();
    e.previa_suja = true;
    // Com a tela aberta, a previsão do teto acompanha a cena (só recalcula quando ela muda).
    if let Some(tela) = e.importacao.as_mut() {
        tela.atualizar_previsao(&e.projeto.sessao);
    }
    match e.arquivo_nao_abre.as_ref() {
        Some(b18) => {
            ui.set_b18_visivel(true);
            ui.set_b18_nome_arquivo(b18.nome_arquivo.as_str().into());
            ui.set_b18_o_que_e(b18.o_que_e.as_str().into());
            ui.set_b18_o_que_acontece(b18.o_que_acontece.as_str().into());
            ui.set_b18_o_que_fazer(b18.o_que_fazer.as_str().into());
        }
        None => {
            ui.set_b18_visivel(false);
        }
    }
    let Some(tela) = e.importacao.as_ref() else {
        ui.set_aberta(false);
        ui.set_previa_textura(slint::Image::default());
        ui.set_linhas(ModelRc::default());
        ui.set_avisos(ModelRc::default());
        ui.set_saude_perguntas(ModelRc::default());
        ui.set_saude_achados(ModelRc::default());
        ui.set_saude_detalhes(ModelRc::default());
        e.linhas_importacao = None;
        return;
    };
    ui.set_aberta(true);
    ui.set_titulo(tela.titulo().into());
    ui.set_formato(tela.formato().into());
    ui.set_resumo(tela.resumo().into());
    ui.set_erro(erro.into());
    let linhas: Vec<LinhaImpUi> = tela
        .linhas_tela()
        .into_iter()
        .map(|l| LinhaImpUi {
            nome: l.nome.into(),
            nivel: l.nivel,
            tem_sugestao: l.tem_sugestao,
            marcada: l.marcada,
            travada: l.travada,
            selecionada: l.selecionada,
            detalhe: l.detalhe.into(),
            so_grupo: l.so_grupo,
        })
        .collect();
    match &e.linhas_importacao {
        // Mesma quantidade de linhas: atualiza só as que mudaram (marcar, selecionar).
        Some(modelo) if modelo.row_count() == linhas.len() => {
            for (i, linha) in linhas.into_iter().enumerate() {
                if modelo.row_data(i).as_ref() != Some(&linha) {
                    modelo.set_row_data(i, linha);
                }
            }
        }
        // Tela nova ou estrutura nova (outra unidade): um modelo novo.
        _ => {
            let modelo = Rc::new(VecModel::from(linhas));
            ui.set_linhas(ModelRc::from(Rc::clone(&modelo)));
            e.linhas_importacao = Some(modelo);
        }
    }
    ui.set_linha_selecionada(tela.selecionada().map_or(-1, |i| i as i32));
    ui.set_pedidos_de_rolagem(tela.pedidos_de_rolagem());
    let avisos: Vec<SharedString> = tela.avisos().iter().map(|a| a.as_str().into()).collect();
    if !mesma_lista(&ui.get_avisos(), &avisos) {
        ui.set_avisos(ModelRc::new(VecModel::from(avisos)));
    }
    ui.set_pode_trocar_unidade(tela.importacao().pode_trocar_unidade());
    let unidades: Vec<SharedString> = TelaDeImportacao::nomes_das_unidades()
        .into_iter()
        .map(Into::into)
        .collect();
    if !mesma_lista(&ui.get_unidades(), &unidades) {
        ui.set_unidades(ModelRc::new(VecModel::from(unidades)));
    }
    ui.set_unidade(tela.indice_da_unidade().map_or(-1, |i| i as i32));
    ui.set_unidade_texto(tela.texto_da_unidade_informada().into());
    ui.set_tamanho_total(tela.importacao().tamanho_total_texto().into());
    match tela.detalhe() {
        Some(d) => {
            ui.set_tem_detalhe(true);
            ui.set_det_nome(d.nome.into());
            ui.set_det_espessura(d.espessura.into());
            ui.set_det_largura(d.largura.into());
            ui.set_det_comprimento(d.comprimento.into());
            ui.set_det_material(d.material.into());
            ui.set_det_tem_cor(d.cor.is_some());
            if let Some([r, g, b]) = d.cor {
                ui.set_det_cor(Color::from_rgb_u8(r, g, b));
            }
            ui.set_det_veio(d.veio.into());
            ui.set_det_pode_girar(d.pode_girar_veio);
            ui.set_det_pode_girar_material(d.pode_girar_veio_do_material);
            ui.set_det_aviso(d.aviso.into());
            ui.set_det_travada(d.travada);
            ui.set_det_motivo(d.motivo.into());
        }
        None => ui.set_tem_detalhe(false),
    }
    ui.set_entrar_como(tela.entrada());
    ui.set_pode_ser_do_arquiteto(tela.troca().is_none());
    // Só escreve quando o valor difere: digitar não pode perder o cursor.
    let (de_quem, observacao) = tela.dados_do_arquiteto();
    if ui.get_arquiteto_de_quem().as_str() != de_quem {
        ui.set_arquiteto_de_quem(de_quem.into());
    }
    if ui.get_arquiteto_observacao().as_str() != observacao {
        ui.set_arquiteto_observacao(observacao.into());
    }
    ui.set_marcadas(tela.marcadas() as i32);
    ui.set_contagem_marcadas(tela.contagem_de_marcadas().into());
    let lotes = tela.lotes();
    ui.set_pode_marcar_todas(lotes.marcar_todas);
    ui.set_pode_desmarcar_todas(lotes.desmarcar_todas);
    ui.set_pode_marcar_material(lotes.marcar_material);
    ui.set_pode_marcar_grupo(lotes.marcar_grupo);
    ui.set_pode_desmarcar_grupo(lotes.desmarcar_grupo);

    let saude = tela.saude();
    let converter = |a: AchadoTela| AchadoSaudeUi {
        codigo: a.codigo.into(),
        gravidade: a.gravidade.into(),
        corrigido_automaticamente: a.corrigido_automaticamente,
        pede_confirmacao: a.pede_confirmacao,
        indice_decisao: a.indice_decisao,
        resposta_decisao: a.resposta_decisao,
        o_que_e: a.o_que_e.into(),
        o_que_acontece: a.o_que_acontece.into(),
        o_que_fazer: a.o_que_fazer.into(),
        rotulo_aplicar: a.rotulo_aplicar.into(),
        rotulo_manter: a.rotulo_manter.into(),
        aplicar_desabilitado: a.aplicar_desabilitado,
        dica_aplicar: a.dica_aplicar.into(),
    };
    ui.set_saude_nivel(saude.nivel.into());
    ui.set_saude_frase(saude.frase_topo.into());
    ui.set_saude_aviso_exame(saude.aviso_exame.into());
    ui.set_saude_pode_confirmar(saude.pode_confirmar);
    ui.set_saude_decisoes_pendentes(saude.decisoes_pendentes as i32);
    ui.set_saude_motivo_do_bloqueio(saude.motivo_do_bloqueio.into());
    let perguntas: Vec<AchadoSaudeUi> = saude.perguntas.into_iter().map(converter).collect();
    let principais: Vec<AchadoSaudeUi> = saude
        .achados_principais
        .into_iter()
        .map(converter)
        .collect();
    let detalhes: Vec<AchadoSaudeUi> = saude
        .achados_informacao
        .into_iter()
        .map(converter)
        .collect();
    ui.set_saude_perguntas(ModelRc::new(VecModel::from(perguntas)));
    ui.set_saude_achados(ModelRc::new(VecModel::from(principais)));
    ui.set_saude_detalhes(ModelRc::new(VecModel::from(detalhes)));
}

/// Desenha a prévia 3D da tela de importação (o segundo `Renderizador`), se ela está aberta e
/// algo mudou.
fn desenhar_previa(app: &Janela, e: &mut Estado) {
    let ui = app.global::<ImportacaoUi>();
    let (largura, altura) = (
        ui.get_previa_largura().max(0) as u32,
        ui.get_previa_altura().max(0) as u32,
    );
    let Estado {
        importacao,
        render_previa,
        versao_da_previa,
        previa_suja,
        ..
    } = e;
    let (Some(tela), Some(render)) = (importacao.as_ref(), render_previa.as_mut()) else {
        return;
    };
    if largura == 0 || altura == 0 {
        return;
    }
    if !*previa_suja
        && render.tamanho() == Some((largura, altura))
        && *versao_da_previa == tela.versao_da_cena()
    {
        return;
    }
    let camera = tela.camera(f64::from(largura) / f64::from(altura));
    if *versao_da_previa != tela.versao_da_cena() {
        render.definir_cena(tela.cena(), camera.alvo);
        *versao_da_previa = tela.versao_da_cena();
        // Um arquivo acima do teto total de triângulos do desenho (8 milhões) aparece sem a parte
        // mais pesada: a prévia diz o que ficou de fora em vez de sair vazia.
        ui.set_previa_aviso(
            render
                .malha_acima_do_limite()
                .map(|e| format!("{} A prévia não mostra essa parte.", e.resumo()))
                .unwrap_or_default()
                .into(),
        );
    }
    let selecionados = tela.ids_destacados();
    // A prévia nunca tem o corte da vista 3D (o renderizador pode ser o mesmo).
    render.definir_corte(None);
    let textura = render.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: ModoVista::SombreadoComArestas,
            selecionados,
            anotacoes: tela.anotacoes(),
            veu: None,
            destaques: &[],
            fundo: FUNDO_MAQUETE,
            realista: None,
        },
        largura,
        altura,
    );
    if let Ok(imagem) = slint::Image::try_from(textura) {
        ui.set_previa_textura(imagem);
    }
    *previa_suja = false;
}

/// Liga os callbacks da tela "Conferir planta" (importação DWG/DXF, etapa D3).
fn ligar_conferir_planta(app: &Janela, estado: &Compartilhado) {
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>()
            .on_alterar_classe_camada(move |camada, classe| {
                if let Some(app) = fraco.upgrade() {
                    let mut e = estado.borrow_mut();
                    conferir_planta_ui::alterar_classe_camada(
                        &app,
                        &mut e,
                        camada.as_str(),
                        classe,
                    );
                }
            });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>()
            .on_alternar_item(move |cat, idx, est| {
                if let Some(app) = fraco.upgrade() {
                    let mut e = estado.borrow_mut();
                    conferir_planta_ui::alternar_item(&app, &mut e, cat, idx, est);
                }
            });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>()
            .on_aceitar_todas_duvidas(move || {
                if let Some(app) = fraco.upgrade() {
                    let mut e = estado.borrow_mut();
                    conferir_planta_ui::aceitar_todas_duvidas(&app, &mut e);
                }
            });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>()
            .on_alternar_referencia(move || {
                if let Some(app) = fraco.upgrade() {
                    let mut e = estado.borrow_mut();
                    conferir_planta_ui::alternar_referencia(&app, &mut e);
                }
            });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>().on_salvar_perfil(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                conferir_planta_ui::salvar_perfil(&app, &mut e);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>().on_aplicar(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                conferir_planta_ui::aplicar(&app, &mut e);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<ConferirPlantaUi>().on_cancelar(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                conferir_planta_ui::cancelar(&app, &mut e);
            }
        });
    }
    conferir_planta_ui::ligar_edicao(app, estado);
}

/// Liga os callbacks da tela de importação de IFC.
fn ligar_ifc(app: &Janela, estado: &Compartilhado) {
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<IfcUi>().on_alternar_nivel(move |i| {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                ifc_ui::alternar_nivel(&app, &mut e, i.max(0) as usize);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<IfcUi>().on_confirmar(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                ifc_ui::pedir_importacao(&app, &mut e);
            }
        });
    }
    {
        let estado = Rc::clone(estado);
        let fraco = app.as_weak();
        app.global::<IfcUi>().on_cancelar(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                ifc_ui::cancelar(&app, &mut e);
            }
        });
    }
}

/// Liga os callbacks da tela de importação.
fn ligar_importacao(app: &Janela, estado: &Compartilhado) {
    macro_rules! ligar_imp {
        ($metodo:ident, |$app:ident, $e:ident $(, $arg:ident)*| $corpo:block) => {{
            let estado = Rc::clone(estado);
            let fraco = app.as_weak();
            app.global::<ImportacaoUi>().$metodo(move |$($arg),*| {
                if let Some($app) = fraco.upgrade() {
                    let mut $e = estado.borrow_mut();
                    let $e = &mut *$e;
                    $corpo
                }
            });
        }};
    }
    ligar_imp!(on_selecionar, |app, e, i| {
        mudar_importacao(&app, e, |t| t.selecionar(i.max(0) as usize));
    });
    ligar_imp!(on_marcar, |app, e, i, marcada| {
        mudar_importacao_recusavel(&app, e, |t| t.marcar(i.max(0) as usize, marcada).map(drop));
    });
    ligar_imp!(on_girar_veio, |app, e| {
        mudar_importacao_recusavel(&app, e, |t| t.girar_veio().map(drop));
    });
    ligar_imp!(on_girar_veio_do_material, |app, e| {
        mudar_importacao_recusavel(&app, e, |t| t.girar_veio_do_material().map(drop));
    });
    ligar_imp!(on_marcar_todas, |app, e, marcada| {
        mudar_importacao_recusavel(&app, e, |t| t.marcar_todas(marcada).map(drop));
    });
    ligar_imp!(on_marcar_do_material, |app, e| {
        mudar_importacao_recusavel(&app, e, |t| t.marcar_do_material(true).map(drop));
    });
    ligar_imp!(on_marcar_do_grupo, |app, e, marcada| {
        mudar_importacao_recusavel(&app, e, |t| t.marcar_do_grupo(marcada).map(drop));
    });
    ligar_imp!(on_escolher_unidade, |app, e, i| {
        // A troca relê o arquivo: roda em segundo plano (ver `trabalho_de_bloco`).
        let mut erro = String::new();
        if let Some(t) = e.importacao.as_mut() {
            match t.iniciar_unidade(i.max(0) as usize) {
                Ok(()) => e.projeto.sessao.definir_mensagem(
                    "Trocando a unidade… (pode levar alguns segundos)".to_owned(),
                ),
                Err(falha) => erro = falha,
            }
        }
        espelhar_importacao(&app, e, &erro);
        app.window().request_redraw();
    });
    ligar_imp!(on_escolher_como, |app, e, i| {
        mudar_importacao(&app, e, |t| t.escolher_entrada(i));
    });
    ligar_imp!(
        on_mudar_dados_do_arquiteto,
        |app, e, de_quem, observacao| {
            importacao_ui::mudar_dados_do_arquiteto_na_janela(
                &app,
                e.importacao.as_mut(),
                de_quem.as_str(),
                observacao.as_str(),
            );
        }
    );
    ligar_imp!(on_responder_decisao, |app, e, indice, aplicar| {
        let indice = indice.max(0) as usize;
        let codigo = e
            .importacao
            .as_ref()
            .and_then(|t| t.importacao().decisoes().get(indice).map(|d| d.codigo));
        // B12 "Ver versão mais leve" abre a prévia de simplificação sobre a cena da importação; a
        // decisão segue pendente até "Manter assim".
        // Com excesso de triângulos (a previsão do teto), o B12 não abre a prévia: responde por
        // "Simplificar depois de importar" (aplicar) ou "Importar assim mesmo".
        let com_excesso = e
            .importacao
            .as_ref()
            .is_some_and(|t| t.previsao().is_some());
        let previa_leve = codigo
            .is_some_and(|c| importacao_ui::decisao_abre_previa_leve(c, aplicar, com_excesso));
        let excesso = com_excesso && codigo == Some(inspecao::Codigo::B12);
        if previa_leve {
            if let Some(t) = e.importacao.as_ref() {
                let (cena, mm, nome) = simplificacao_ui::dados_para_a_previa(t.importacao());
                simplificacao_ui::abrir_para_importacao(&app, e, cena, mm, nome);
            }
        } else if excesso {
            let mut erro = String::new();
            if let Some(t) = e.importacao.as_mut()
                && let Err(falha) = t.responder_excesso(indice, aplicar)
            {
                erro = falha;
            }
            espelhar_importacao(&app, e, &erro);
        } else {
            // "Aplicar" recalcula a importação em segundo plano (ver `trabalho_de_bloco`); "Manter"
            // sai na hora.
            let mut erro = String::new();
            if let Some(t) = e.importacao.as_mut() {
                match t.iniciar_decisao(indice, aplicar) {
                    Ok(()) if aplicar => e.projeto.sessao.definir_mensagem(
                        "Aplicando a correção… (pode levar alguns segundos)".to_owned(),
                    ),
                    Ok(()) => {}
                    Err(falha) => erro = falha,
                }
            }
            espelhar_importacao(&app, e, &erro);
        }
        app.window().request_redraw();
    });
    ligar_imp!(on_fechar_b18, |app, e| {
        e.arquivo_nao_abre = None;
        espelhar_importacao(&app, e, "");
        app.window().request_redraw();
    });
    ligar_imp!(on_cancelar, |app, e| {
        cancelar_importacao(&app, e);
    });
    ligar_imp!(on_confirmar, |app, e| {
        confirmar_importacao(&app, e);
    });
    ligar_imp!(on_reenquadrar, |app, e| {
        mudar_camera_da_importacao(&app, e, TelaDeImportacao::reenquadrar);
    });
    ligar_imp!(on_roda, |app, e, delta| {
        let passos = (f64::from(delta) / PIXELS_POR_PASSO).clamp(-5.0, 5.0);
        mudar_camera_da_importacao(&app, e, |t| t.rolar(passos));
    });
    ligar_imp!(on_ponteiro, |app, e, _botao, tipo, x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let Some(tela) = e.importacao.as_mut() else {
            return;
        };
        let pedido = match tipo {
            0 => {
                tela.apertar(x, y);
                Pedido::Nada
            }
            1 => tela.soltar(x, y),
            _ => tela.mover(x, y),
        };
        match pedido {
            Pedido::Nada => {}
            Pedido::Redesenhar => {
                e.previa_suja = true;
                app.window().request_redraw();
            }
            Pedido::Escolher(px, py) => {
                // O id do pixel vem do último quadro desenhado da prévia.
                let id = e.render_previa.as_ref().map_or(0, |r| r.ler_id_em(px, py));
                mudar_importacao(&app, e, |t| {
                    t.escolher_id(id);
                });
            }
        }
    });
}

/// Mostra o motivo de o programa não abrir e sai com código 1. No programa entregue
/// (`windows_subsystem = "windows"`) o `eprintln!` ninguém vê; no Windows, por isso, também abre
/// uma janela de mensagem.
fn avisar_e_sair(titulo: &str, texto: &str) -> ! {
    eprintln!("{texto}");
    #[cfg(windows)]
    {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(titulo)
            .set_description(texto)
            .show();
    }
    #[cfg(not(windows))]
    let _ = titulo;
    std::process::exit(1);
}

/// O texto que a janela de erro mostra quando o programa fecha por um problema de vídeo (o
/// `app.run()` falhou): diz o que fazer e o que pode ter ficado para trás, e põe o erro técnico no fim.
fn texto_do_erro_de_video(erro: &str) -> String {
    format!(
        "O programa precisou fechar por um problema de vídeo. Se ele nem chegou a abrir, atualize o driver da placa de vídeo e tente de novo.\n\nSe havia alterações não salvas, o salvamento automático as oferece quando você abrir o programa ou, se o projeto já tinha arquivo, quando abrir esse arquivo. Se o programa avisou que o salvamento automático estava parado, elas podem ter se perdido.\n\nDetalhe técnico: {erro}"
    )
}

/// Sai com o aviso de que o programa não conseguiu iniciar a vista 3D ou a janela.
fn falha_ao_abrir(erro: impl std::fmt::Display) -> ! {
    avisar_e_sair(
        "Axiordos Arq",
        &format!(
            "O programa não conseguiu iniciar a vista 3D neste computador. Atualize o driver da placa de vídeo e tente de novo.\n\nDetalhe técnico: {erro}"
        ),
    )
}

fn main() {
    // Antes de tudo: chamado por ele mesmo para ler um .rvt, o programa só lê e sai.
    #[cfg(feature = "rvt")]
    if let Some(codigo) = leitura_rvt::desviar(std::env::args_os()) {
        std::process::exit(codigo);
    }
    let configuracao_arquivo = configuracao_disco::caminho_do_arquivo();
    let configuracao = configuracao_disco::carregar(configuracao_arquivo.as_deref());
    let primeira_abertura = configuracao.e_primeira_abertura();
    // O dispositivo é aberto aqui (e não pelo Slint) para pedir compute e armazenamento à placa que
    // os tem: a luz indireta do Realista precisa. Sem eles, abre como sempre e o aviso fica discreto.
    let abertura = abertura_gpu::abrir();
    if let Some(aviso) = &abertura.aviso {
        eprintln!("{aviso}");
    }
    // Antes do `select`: o Slint lê a variável nesse momento.
    abertura_gpu::liberar_processador(abertura.sem_placa);
    slint::BackendSelector::new()
        .require_wgpu_30(abertura.configuracao)
        .select()
        .unwrap_or_else(|erro| falha_ao_abrir(erro));

    // O projeto (e a recuperação dele) só nascem depois de a vista 3D ter iniciado: sair antes
    // não deixa arquivos para trás.
    let cfg_arquivo = arquivo::Configuracao::padrao();
    let (mut projeto, aviso_inicial) =
        ProjetoAberto::novo(projeto_de_exemplo_com_obra(), &cfg_arquivo);
    projeto.sessao.definir_configuracao(configuracao);
    // A faixa inicial traz só os textos. O aviso sem placa entra por último depois que as tabelas
    // e o carimbo forem lidos (bloco logo abaixo do `Estado`).
    let faixa_inicial = aviso_inicial.unwrap_or_default();

    let app = Janela::new().unwrap_or_else(|erro| falha_ao_abrir(erro));
    // A janela nasce no tamanho preferido (1440×900 lógicos), sem ser centralizada. Em tela com
    // escala de 125% ela já passa da área de trabalho e parece solta. Maximizada, o sistema a põe
    // na área útil do monitor, desde que ela comporte o tamanho mínimo (1280×620 lógicos). Não vale
    // para a captura de testes (AXIORDOS_TESTE_JANELA), que fixa o tamanho sob Xvfb.
    // No Windows não se maximiza aqui: antes do primeiro `show` o Slint redimensiona a janela para o
    // tamanho preferido (1440×900 lógicos). A janela continua maximizada para o Windows, mas com esse
    // tamanho errado. Quem maximiza no Windows é `centralizacao_janela`, depois de a janela aparecer.
    let captura_com_tamanho_fixo =
        cfg!(debug_assertions) && std::env::var_os("AXIORDOS_TESTE_JANELA").is_some();
    if !captura_com_tamanho_fixo && !cfg!(target_os = "windows") {
        app.window().set_maximized(true);
    }
    // A tela Sobre põe o crédito da OpenSKP só quando o programa leva o leitor de .skp.
    app.set_leitor_skp_presente(cfg!(feature = "skp"));
    // E o da rvt, com o aviso inteiro dela, só com o leitor de .rvt.
    #[cfg(feature = "rvt")]
    app.set_aviso_da_rvt(leitor_rvt::AVISO_DA_RVT.trim_end().into());
    let estado: Compartilhado = Rc::new(RefCell::new(Estado {
        modelo_arquiteto: Default::default(),
        projeto,
        render: None,
        versao_da_cena: 0,
        trocas_de_projeto: 0,
        sujo: true,
        indireta_disponivel: abertura.indireta_disponivel,
        relogio: indireta_ui::RelogioDaParada::novo(Instant::now()),
        diagnostico_no_terminal: indireta_ui::DiagnosticoNoTerminal::do_ambiente(),
        avisos_impressos: Vec::new(),
        botoes: Botoes::NENHUM,
        ctrl_da_copia: teclado::EstadoDoCtrl::default(),
        cursor: (0.0, 0.0),
        pressionado_em: (0.0, 0.0),
        camera_arrastada: false,
        caixa_inicio: None,
        decoracao_pressionada: None,
        arrasto_decoracao_cancelado: false,
        ultimo_clique: None,
        ultimo_clique_livre: None,
        relogio_livre: Instant::now(),
        ultimo_meio: None,
        arquivo_de_configuracao: configuracao_arquivo,
        chave_das_bandejas: None,
        selecao_na_tela: None,
        realista: OpcoesRealista::default(),
        cfg: cfg_arquivo,
        dialogo: None,
        faixa: faixa_inicial,
        aviso_sem_placa: abertura.sem_placa,
        renovada_em: Instant::now(),
        trava_perdida_pendente: None,
        importacao: None,
        arquivo_nao_abre: None,
        ifc: ifc_ui::EstadoIfc::default(),
        saidas: saidas_arquitetura_ui::EstadoSaidas::default(),
        caderno_moveis: caderno_moveis_ui::EstadoDoCadernoMoveis::default(),
        a_conferir: a_conferir_ui::EstadoAConferir::default(),
        a_definir: a_definir_ui::EstadoADefinir::default(),
        planta_dwg: conferir_planta_ui::EstadoPlantaDwg::default(),
        render_previa: None,
        versao_da_previa: 0,
        previa_suja: false,
        linhas_importacao: None,
        leitura_em_curso: None,
        trabalho_de_bloco: None,
        abertura_em_curso: None,
        recuperacoes_adiadas: false,
        // O acervo é lido uma vez, aqui; quem precisa (a sessão, a planilha) pede a mesma cópia.
        catalogo: {
            let _ = acervo_app::instalado();
            catalogo_ui::EstadoDoCatalogo::carregar(
                configuracao_disco::pasta_de_configuracao().as_deref(),
            )
        },
        painel_movel: movel_ui::EstadoDoPainel::default(),
        painel_peca: peca_ui::EstadoDaPeca::default(),
        chapa_livre: chapa_livre_ui::EstadoDaChapaLivre::default(),
        peso_projeto: peso_projeto_ui::EstadoDoPesoProjeto::default(),
        faxina_projeto: faxina_projeto_ui::EstadoDaFaxinaProjeto::default(),
        vista_corte: vista_corte_ui::EstadoDaVistaCorte::default(),
        corte_3d: corte_3d::EstadoDoCorte3d::default(),
        simplificacao: simplificacao_ui::EstadoDaSimplificacao::default(),
        gaveteiro: gaveteiro_ui::EstadoDoGaveteiro::default(),
        correr: correr_ui::EstadoDoCorrer::default(),
        insercao: inserir_ui::EstadoDeInsercao::default(),
        completar: completar_ui::EstadoDeCompletar::default(),
        virar_chapa: virar_chapa_ui::EstadoDeVirarChapa::default(),
        eletro: eletro_ui::EstadoDoEletro::default(),
        acervo: acervo_ui::EstadoDoAcervo::default(),
        biblioteca: biblioteca_ui::EstadoDaBiblioteca::default(),
        ceu: ceu_ui::EstadoDoCeu::default(),
        imagem: imagem_ui::EstadoDaImagem::default(),
        foto: foto_final_ui::EstadoDaFoto::default(),
        niveis: niveis_ui::EstadoDosNiveis::default(),
        obra: obra_ui::EstadoDaObra::default(),
        planta: planta_ui::EstadoDaPlanta::default(),
        elevacao: edicao_movel_ui::EstadoDaElevacao::default(),
        caminho: caminho_ui::Compartilhado::default(),
        prancha: prancha_ui::EstadoDaAbaPrancha::novo(
            tabelas_disco::caminho_do_arquivo(),
            carimbo_disco::caminho_do_arquivo(),
        ),
    }));
    // As tabelas de penas da empresa, do disco para a sessão (o arquivo com defeito vira aviso).
    {
        let mut e = estado.borrow_mut();
        let e = &mut *e;
        let caminho = e.prancha.caminho_das_tabelas.clone();
        let mut avisos = tabelas_disco::carregar(&mut e.projeto.sessao, caminho.as_deref());
        // O carimbo da empresa, também do disco (par que não confere vira aviso e cai no padrão).
        let caminho_do_carimbo = e.prancha.caminho_do_carimbo.clone();
        avisos.extend(carimbo_disco::carregar(
            &mut e.projeto.sessao,
            caminho_do_carimbo.as_deref(),
        ));
        // Os avisos das tabelas e do carimbo entram depois do que já está na faixa; o aviso sem
        // placa continua por último (é o que a faixa corta, se faltar espaço).
        let antes = std::mem::take(&mut e.faixa);
        let textos = juntar_faixa(&antes, &avisos.join(" "));
        e.faixa = faixa_da_troca(e.aviso_sem_placa, &[textos]);
    }
    let ctx = arquivo_ui::Ctx {
        estado: Rc::clone(&estado),
        app: app.as_weak(),
        ocupado: Rc::new(Cell::new(false)),
    };
    // Os atalhos do arquivo valem com o foco em qualquer campo (ver `filtro_da_janela`). A primeira
    // vez restaurada também é tratada no mesmo filtro, e só fora da captura de testes.
    filtro_da_janela::ligar(&ctx, !captura_com_tamanho_fixo);

    prancha_ui::ligar(&ctx);
    app.set_mostrar_escolha(primeira_abertura);
    app.set_resumo_esquema_1(EsquemaMouse::SketchUp.resumo().into());
    app.set_resumo_esquema_2(EsquemaMouse::Promob.resumo().into());
    app.set_resumo_esquema_3(EsquemaMouse::AutoCad.resumo().into());
    sincronizar(&app, &mut estado.borrow_mut());

    // ---- desenho
    {
        let estado = Rc::clone(&estado);
        let fraco = app.as_weak();
        app.window()
            .set_rendering_notifier(move |fase, api| match fase {
                slint::RenderingState::RenderingSetup => {
                    if let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api {
                        let mut e = estado.borrow_mut();
                        e.render = Some(Renderizador::novo(device, queue));
                        e.niveis.renderizador_novo();
                        e.render_previa = Some(Renderizador::novo(device, queue));
                        e.planta.render = Some(Renderizador2D::novo(device, queue));
                        e.planta.suja = true;
                        e.elevacao.render = Some(Renderizador2D::novo(device, queue));
                        e.elevacao.suja = true;
                        e.prancha.render = Some(Renderizador2D::novo(device, queue));
                        e.prancha.suja = true;
                        e.imagem.gpu = Some((device.clone(), queue.clone()));
                        e.versao_da_cena = 0;
                        e.versao_da_previa = 0;
                        e.previa_suja = true;
                        e.sujo = true;
                    }
                    if let Some(app) = fraco.upgrade() {
                        let mut e = estado.borrow_mut();
                        acervo_ui::marcar_superficie_pronta(&app, &mut e);
                    }
                }
                slint::RenderingState::BeforeRendering => {
                    let Some(app) = fraco.upgrade() else { return };
                    let mut e = estado.borrow_mut();
                    desenhar_quadro(&app, &mut e);
                    desenhar_previa(&app, &mut e);
                    gaveteiro_ui::desenhar_previa(&app, &mut e);
                    simplificacao_ui::desenhar_previas(&app, &mut e);
                    desenhar_planta(&app, &mut e);
                    desenhar_prancha(&app, &mut e);
                    desenhar_elevacao(&app, &mut e);
                }
                slint::RenderingState::RenderingTeardown => {
                    let mut e = estado.borrow_mut();
                    e.render = None;
                    e.render_previa = None;
                    e.planta.render = None;
                    e.elevacao.render = None;
                    e.prancha.render = None;
                    e.imagem.gpu = None;
                    gaveteiro_ui::soltar_gpu(&mut e);
                    simplificacao_ui::soltar_gpu(&mut e);
                }
                _ => {}
            })
            .unwrap_or_else(|erro| falha_ao_abrir(erro));
    }

    // ---- eventos
    macro_rules! ligar {
        ($metodo:ident, |$app:ident, $e:ident $(, $arg:ident)*| $corpo:block) => {{
            let estado = Rc::clone(&estado);
            let fraco = app.as_weak();
            app.$metodo(move |$($arg),*| {
                if let Some($app) = fraco.upgrade() {
                    let mut $e = estado.borrow_mut();
                    let $e = &mut *$e;
                    $corpo
                }
            });
        }};
    }

    ligar_importacao(&app, &estado);
    ligar_ifc(&app, &estado);
    ligar_conferir_planta(&app, &estado);
    catalogo_ui::ligar(&ctx);
    movel_ui::ligar(&ctx);
    peca_ui::ligar(&ctx);
    chapa_livre_ui::ligar(&ctx);
    gaveteiro_ui::ligar(&ctx);
    correr_ui::ligar(&ctx);
    inserir_ui::ligar(&ctx);
    completar_ui::ligar(&ctx);
    virar_chapa_ui::ligar(&ctx);
    eletro_ui::ligar(&ctx);
    acervo_ui::ligar(&ctx);
    biblioteca_ui::ligar(&ctx);
    decoracao_ui::ligar(&ctx);
    quarentena_ui::ligar(&ctx);
    propriedades_objeto_ui::ligar(&ctx);
    dados_escritorio_ui::ligar(&ctx);
    dados_projeto_ui::ligar(&ctx);
    ceu_ui::ligar(&ctx);
    imagem_ui::ligar(&ctx);
    foto_final_ui::ligar(&ctx);
    peso_projeto_ui::ligar(&ctx);
    faxina_projeto_ui::ligar(&ctx);
    vista_corte_ui::ligar(&ctx);
    corte_3d::ligar(&ctx);
    obra_ui::ligar(&ctx);
    simplificacao_ui::ligar(&ctx);
    ligar!(on_ponteiro, |app,
                         e,
                         botao,
                         tipo,
                         x,
                         y,
                         shift,
                         ctrl,
                         alt| {
        // Com a tela de importação aberta, a vista de baixo não responde.
        if e.importacao.is_some() {
            return;
        }
        let pos = (f64::from(x), f64::from(y));
        let mods = Modificadores { shift, ctrl, alt };
        match tipo {
            0 => ao_apertar(&app, e, botao, pos),
            1 => ao_soltar(&app, e, botao, pos, mods),
            2 => ao_mover_o_ponteiro(&app, e, pos, mods),
            _ => {
                e.botoes = Botoes::NENHUM;
                e.corte_3d.seta_cancelada = false;
                if e.projeto.sessao.arrastando_alca_corte() {
                    e.projeto.sessao.soltar_alca_do_corte();
                    redesenhar(&app, e);
                }
                e.camera_arrastada = false;
                e.caixa_inicio = None;
                e.decoracao_pressionada = None;
                // O ponteiro perdido cancela a borracha no meio do arrasto (B5): nada marca até o próximo aperto.
                e.projeto.sessao.cancelar_borracha();
                definir_caixa(&app, None, pos);
                if e.projeto.sessao.cancelar_arrasto_decoracao() {
                    redesenhar(&app, e);
                }
            }
        }
    });
    ligar!(on_roda, |app, e, delta, x, y| {
        passo_da_copia(e, teclado::EventoDoCtrl::Mouse);
        if e.importacao.is_some() {
            return;
        }
        let passos = (f64::from(delta) / PIXELS_POR_PASSO).clamp(-5.0, 5.0);
        e.projeto.sessao.roda(passos, (f64::from(x), f64::from(y)));
        redesenhar(&app, e);
    });
    // ---- aba Planta: o ponteiro e a roda passam pela sessão (`Sessao::planta_com`)
    app.set_planta_opcoes(ModelRc::new(VecModel::from(
        editor::planta::OpcaoDeVista::TODAS
            .iter()
            .map(|o| SharedString::from(o.rotulo()))
            .collect::<Vec<_>>(),
    )));
    ligar!(on_planta_ponteiro, |app,
                                e,
                                botao,
                                tipo,
                                x,
                                y,
                                shift,
                                ctrl,
                                alt| {
        if e.importacao.is_some() {
            return;
        }
        let mods = Modificadores { shift, ctrl, alt };
        let desenhar = if na_prancha(e) {
            e.prancha.ponteiro(
                &mut e.projeto.sessao,
                botao,
                tipo,
                f64::from(x),
                f64::from(y),
                mods,
                Instant::now(),
            )
        } else {
            e.planta.ponteiro(
                &mut e.projeto.sessao,
                botao,
                tipo,
                f64::from(x),
                f64::from(y),
                mods,
                Instant::now(),
            )
        };
        if desenhar {
            depois_da_planta(&app, e);
        }
    });
    ligar!(on_planta_roda, |app, e, delta, x, y| {
        if e.importacao.is_some() {
            return;
        }
        let (delta, x, y) = (f64::from(delta), f64::from(x), f64::from(y));
        let mexeu = if na_prancha(e) {
            e.prancha.roda(&mut e.projeto.sessao, delta, x, y)
        } else {
            e.planta.roda(&mut e.projeto.sessao, delta, x, y)
        };
        if mexeu {
            app.window().request_redraw();
        }
    });
    // ---- edição do móvel: a elevação à esquerda e o 3D isolado à direita
    ligar!(on_editar_movel, |app, e| {
        entrar_na_edicao(&app, e);
    });
    ligar!(on_concluir_edicao_livre, |app, e| {
        e.projeto.sessao.sair_da_edicao_livre();
        redesenhar(&app, e);
    });
    ligar!(on_apagar_guias, |app, e| {
        e.projeto.sessao.apagar_guias_livres();
        redesenhar(&app, e);
    });
    ligar!(on_juntar_livres, |app, e| {
        e.projeto.sessao.juntar_livres();
        redesenhar(&app, e);
    });
    // O Juntar do painel (decoracao.slint) faz o mesmo que o da barra.
    {
        let estado = Rc::clone(&estado);
        let fraco = app.as_weak();
        app.global::<crate::DecoracaoUi>().on_juntar(move || {
            if let Some(app) = fraco.upgrade() {
                let mut e = estado.borrow_mut();
                let e = &mut *e;
                e.projeto.sessao.juntar_livres();
                redesenhar(&app, e);
            }
        });
    }
    ligar!(on_concluir_edicao, |app, e| {
        e.elevacao.sair(&mut e.projeto.sessao);
        depois_da_edicao(&app, e);
    });
    ligar!(on_elevacao_escolher_trecho, |app, e, i| {
        if e.projeto
            .sessao
            .escolher_trecho_da_elevacao(i.max(0) as usize)
        {
            e.elevacao.suja = true;
            depois_da_edicao(&app, e);
        }
    });
    ligar!(on_elevacao_alternar_frentes, |app, e| {
        e.projeto.sessao.alternar_frentes_na_elevacao();
        e.elevacao.suja = true;
        depois_da_edicao(&app, e);
    });
    ligar!(on_elevacao_alternar_correr, |app, e| {
        e.projeto.sessao.alternar_portas_de_correr_abertas();
        e.elevacao.suja = true;
        depois_da_edicao(&app, e);
    });
    ligar!(on_elevacao_alternar_ocultar_correr, |app, e| {
        e.projeto.sessao.alternar_portas_de_correr_ocultas();
        e.elevacao.suja = true;
        depois_da_edicao(&app, e);
    });
    ligar!(on_elevacao_alternar_cabideiro, |app, e| {
        // A recusa (sem vão escolhido, vão que não aceita) vai para a mensagem da sessão.
        let _ = e.projeto.sessao.alternar_cabideiro_na_elevacao();
        e.elevacao.suja = true;
        depois_da_edicao(&app, e);
    });
    ligar!(
        on_elevacao_ponteiro,
        |app, e, botao, tipo, x, y, shift, ctrl, alt| {
            if e.importacao.is_some() {
                return;
            }
            let mods = Modificadores { shift, ctrl, alt };
            e.elevacao
                .definir_escala(f64::from(app.window().scale_factor()));
            if e.elevacao.ponteiro(
                &mut e.projeto.sessao,
                botao,
                tipo,
                f64::from(x),
                f64::from(y),
                mods,
            ) {
                // O clique muda a seleção (e o 3D acompanha); deslocar só refaz a elevação.
                if tipo == 0 && botao == 0 {
                    // O duplo clique numa gaveta abre o painel do gaveteiro.
                    if let Some(g) = e.elevacao.gaveteiro_pedido() {
                        let da_selecao = e.projeto.sessao.gaveteiro_da_selecao();
                        e.gaveteiro.abrir(g, da_selecao);
                    }
                    depois_da_edicao(&app, e);
                } else {
                    // O mouse andando com uma ferramenta de inserir muda os campos (a medida
                    // do cursor), não só o desenho.
                    edicao_movel_ui::espelhar(&app, &mut e.projeto.sessao, &mut e.elevacao);
                    app.window().request_redraw();
                }
            }
        }
    );
    ligar!(on_elevacao_escolher_ferramenta, |app, e, i| {
        if let Some(f) =
            editor::edicao_movel::insercao::FerramentaDaElevacao::do_indice(i.max(0) as usize)
            && e.projeto.sessao.escolher_ferramenta_da_elevacao(f)
        {
            e.elevacao.suja = true;
            depois_da_edicao(&app, e);
        }
    });
    // Cada tecla num campo: a medida digitada vale no vão realçado e o outro campo se ajusta
    // (sem aplicar; só o Enter aplica).
    ligar!(on_elevacao_campo_editado, |app, e, campo, texto| {
        if let Some(lado) = edicao_movel_ui::lado_do_campo(campo) {
            // O texto que ainda não é medida deixa tudo como estava (a pessoa está digitando).
            let _ = e.projeto.sessao.digitar_na_elevacao(lado, texto.as_str());
            e.elevacao.suja = true;
            depois_da_edicao(&app, e);
        }
    });
    ligar!(on_elevacao_campo_aceito, |app, e, campo, texto| {
        if let Some(lado) = edicao_movel_ui::lado_do_campo(campo) {
            // A recusa (limite, vão ocupado) fica na mensagem do rodapé e na dica da faixa.
            let _ = e
                .projeto
                .sessao
                .aplicar_campo_da_elevacao(lado, texto.as_str());
            e.elevacao.suja = true;
            depois_da_edicao(&app, e);
        }
    });
    ligar!(on_elevacao_aplicar_selecionadas, |app, e| {
        let _ = e.projeto.sessao.aplicar_as_selecionadas_da_elevacao();
        e.elevacao.suja = true;
        depois_da_edicao(&app, e);
    });
    ligar!(on_elevacao_mouse_saiu, |app, e| {
        if e.elevacao.mouse_saiu(&mut e.projeto.sessao) {
            edicao_movel_ui::espelhar(&app, &mut e.projeto.sessao, &mut e.elevacao);
            app.window().request_redraw();
        }
    });
    ligar!(on_elevacao_roda, |app, e, delta, x, y| {
        if e.importacao.is_none()
            && e.elevacao
                .roda(f64::from(delta), f64::from(x), f64::from(y))
        {
            app.window().request_redraw();
        }
    });
    ligar!(on_planta_escolher_vista, |app, e, i| {
        if na_prancha(e) {
            return;
        }
        e.planta.escolher_vista(&mut e.projeto.sessao, i);
        app.window().request_redraw();
    });
    // O seletor de desenho da Planta: o desenho livre ou uma vista de corte gravada.
    ligar!(on_planta_escolher_desenho, |app, e, i| {
        if na_prancha(e) {
            return;
        }
        e.planta.escolher_desenho(&mut e.projeto.sessao, i);
        app.window().request_redraw();
    });
    ligar!(on_planta_enquadrar, |app, e| {
        if na_prancha(e) {
            e.prancha.ajustar_a_tela(&mut e.projeto.sessao);
        } else {
            e.planta.enquadrar_tudo(&mut e.projeto.sessao);
        }
        app.window().request_redraw();
    });
    ligar!(on_planta_acionar, |app, e, i| {
        let i = i.max(0) as usize;
        let agiu = e.importacao.is_none()
            && if na_prancha(e) {
                e.prancha.acionar_desenhado(&mut e.projeto.sessao, i)
            } else {
                e.planta.acionar_desenhado(&mut e.projeto.sessao, i)
            };
        if agiu {
            depois_da_planta(&app, e);
        }
    });
    ligar!(on_planta_acionar_extra, |app, e, i| {
        let i = i.max(0) as usize;
        let agiu = e.importacao.is_none()
            && if na_prancha(e) {
                e.prancha.acionar_extra(&mut e.projeto.sessao, i)
            } else {
                e.planta.acionar_extra(&mut e.projeto.sessao, i)
            };
        if agiu {
            depois_da_planta(&app, e);
        }
    });
    ligar!(on_planta_alternar_modo, |app, e, i| {
        let i = i.max(0) as usize;
        let agiu = if na_prancha(e) {
            e.prancha.alternar_modo(&mut e.projeto.sessao, i)
        } else {
            e.planta.alternar_modo(&mut e.projeto.sessao, i)
        };
        if agiu {
            depois_da_planta(&app, e);
        }
    });
    ligar!(on_planta_escolher_opcao, |app, e, letra| {
        if na_prancha(e) {
            e.prancha.linha_enter(&mut e.projeto.sessao, letra.as_str());
        } else {
            e.planta
                .escolher_opcao(&mut e.projeto.sessao, letra.as_str());
        }
        depois_da_planta(&app, e);
    });
    // A faixa do ponto de instalação (só na aba Planta): o tipo e a altura do próximo ponto.
    ligar!(on_planta_ponto_escolher_tipo, |app, e, indice| {
        if na_prancha(e) {
            return;
        }
        e.planta
            .escolher_tipo_do_ponto(&mut e.projeto.sessao, indice);
        depois_da_planta(&app, e);
    });
    ligar!(on_planta_escolher_instalacao, |app, e, indice| {
        if na_prancha(e) {
            return;
        }
        e.planta.escolher_instalacao(&mut e.projeto.sessao, indice);
        depois_da_planta(&app, e);
    });
    ligar!(on_planta_escolher_tecla_comanda, |app, e, indice| {
        if na_prancha(e) {
            return;
        }
        e.planta
            .escolher_tecla_da_comanda(&mut e.projeto.sessao, indice);
        planta_ui::regravar_tecla_da_comanda(&app, &e.projeto.sessao);
        depois_da_planta(&app, e);
    });
    ligar!(on_planta_ponto_editar_altura, |app, e, texto| {
        if na_prancha(e) {
            return;
        }
        let aviso = e
            .planta
            .editar_altura_do_ponto(&mut e.projeto.sessao, texto.as_str());
        app.set_planta_ponto_aviso(aviso.into());
        depois_da_planta(&app, e);
    });
    // Os avisos da elétrica (E6d): o botão, o diálogo (abrir, fechar, tocar).
    avisos_da_eletrica_ui::ligar(&app, &estado);
    // A faixa dos eletrodutos (E6c): cada botão chama `eletrodutos_ui`, que refaz a faixa.
    ligar!(on_planta_eletrodutos_sugerir_clique, |app, e| {
        if !na_prancha(e) {
            eletrodutos_ui::sugerir(&app, e);
        }
    });
    ligar!(on_planta_eletrodutos_ligar_clique, |app, e| {
        if !na_prancha(e) {
            eletrodutos_ui::ligar(&app, e);
        }
    });
    ligar!(on_planta_eletrodutos_esquecer_clique, |app, e| {
        if !na_prancha(e) {
            eletrodutos_ui::esquecer_apagados(&app, e);
        }
    });
    ligar!(on_planta_eletrodutos_escolher_percurso, |app, e, rotulo| {
        if !na_prancha(e) {
            eletrodutos_ui::escolher_percurso(&app, e, rotulo.as_str());
        }
    });
    ligar!(on_planta_eletrodutos_apagar_clique, |app, e| {
        if !na_prancha(e) {
            eletrodutos_ui::apagar(&app, e);
        }
    });
    ligar!(on_planta_executar, |app, e, id| {
        // O nome lógico do ícone (`apagar`, `selecionar-tudo`, `linha`...).
        if let Some(f) = editor::planta::Ferramenta2D::TODAS
            .iter()
            .copied()
            .find(|f| f.icone() == id.as_str())
        {
            if na_prancha(e) {
                e.prancha.acionar(&mut e.projeto.sessao, f);
            } else {
                e.planta.acionar(&mut e.projeto.sessao, f);
            }
            depois_da_planta(&app, e);
        }
    });
    {
        let ctx = ctx.clone();
        // O teclado da linha de comando: devolve `true` se a planta tratou a tecla; `false` deixa o
        // campo de texto receber (letras, números, edição). Ver `teclado.rs`.
        app.on_planta_tecla(move |texto, ctrl, shift, alt| {
            tratar_tecla(&ctx, texto.as_str(), ctrl, shift, alt, true)
        });
    }
    {
        let ctx = ctx.clone();
        app.on_tecla(move |texto, ctrl, shift| {
            // A vista 3D tem o foco (ou a planta o tem por engano: aba da planta e o foco ficou aqui).
            tratar_tecla(&ctx, texto.as_str(), ctrl, shift, false, false);
        });
    }
    {
        let ctx = ctx.clone();
        app.on_tecla_solta(move |texto| ao_soltar_tecla(&ctx, texto.as_str()));
    }
    {
        let ctx = ctx.clone();
        app.on_vista_perdeu_o_foco(move || {
            if let Ok(mut e) = ctx.estado.try_borrow_mut() {
                passo_da_copia(&mut e, teclado::EventoDoCtrl::DialogoOuFoco);
            }
        });
    }
    {
        let ctx = ctx.clone();
        app.on_novo(move || arquivo_ui::pedir(&ctx, arquivo_ui::Depois::Novo));
    }
    {
        let ctx = ctx.clone();
        app.on_abrir(move || arquivo_ui::pedir_abrir(&ctx));
    }
    {
        let ctx = ctx.clone();
        app.on_salvar(move || arquivo_ui::pedir_salvar(&ctx));
    }
    {
        let ctx = ctx.clone();
        app.on_salvar_como(move || arquivo_ui::pedir_salvar_como(&ctx, None));
    }
    {
        let ctx = ctx.clone();
        app.on_fechar_projeto(move || arquivo_ui::pedir(&ctx, arquivo_ui::Depois::Fechar));
    }
    {
        let ctx = ctx.clone();
        app.on_dialogo_botao(move |i| arquivo_ui::botao_do_dialogo(&ctx, i.max(0) as usize));
    }
    ligar!(on_fechar_faixa, |app, e| {
        e.faixa.clear();
        arquivo_ui::espelhar(&app, e);
    });
    {
        let ctx = ctx.clone();
        app.window().on_close_requested(move || {
            if arquivo_ui::janela_pode_fechar(&ctx) {
                // Uma importação em segundo plano já não tem quem espere o resultado.
                ctx.com_estado_e_janela(|_, e| importacao_fundo::abandonar(e));
                slint::CloseRequestResponse::HideWindow
            } else {
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
    }
    // Entrega o trabalho ao arquivo, mostra o que a thread de trabalho encontrou e mantém o
    // cabeçalho em dia.
    let tique = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique.start(slint::TimerMode::Repeated, arquivo_ui::TIQUE, move || {
            ctx.com_estado_e_janela(arquivo_ui::tique);
        });
    }
    // A luz indireta: dá a câmera por parada e pede os quadros que acumulam.
    let tique_da_indireta = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_indireta.start(slint::TimerMode::Repeated, indireta_ui::TIQUE, move || {
            ctx.com_estado_e_janela(indireta_ui::tique);
        });
    }
    // A leitura de IFC em segundo plano: a tela abre quando a leitura termina.
    let tique_do_ifc = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_do_ifc.start(slint::TimerMode::Repeated, ifc_ui::TIQUE, move || {
            ctx.com_estado_e_janela(ifc_ui::tique);
        });
    }
    // A leitura de planta DWG/DXF em segundo plano (etapa D3).
    let tique_da_planta_dwg = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_planta_dwg.start(
            slint::TimerMode::Repeated,
            conferir_planta_ui::TIQUE,
            move || {
                ctx.com_estado_e_janela(conferir_planta_ui::tique);
            },
        );
    }
    // A importação em segundo plano: o painel de progresso e o resultado chegam por este tique.
    let tique_da_importacao = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_importacao.start(
            slint::TimerMode::Repeated,
            importacao_fundo::TIQUE,
            move || {
                ctx.com_estado_e_janela(importacao_fundo::tique);
            },
        );
    }
    // O céu do Realista (do acervo): a leitura do HDR chega por este tique, fora da interface.
    let tique_do_ceu = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_do_ceu.start(slint::TimerMode::Repeated, ceu_ui::TIQUE, move || {
            ctx.com_estado_e_janela(ceu_ui::tique);
        });
    }
    // A biblioteca da empresa (PR 9): as leituras da pasta e as gravações em segundo plano chegam por este tique.
    let tique_da_biblioteca = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_biblioteca.start(
            slint::TimerMode::Repeated,
            biblioteca_ui::TIQUE,
            move || {
                biblioteca_ui::tique(&ctx);
            },
        );
    }
    let tique_da_faxina = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_faxina.start(
            slint::TimerMode::Repeated,
            faxina_projeto_ui::TIQUE,
            move || {
                faxina_projeto_ui::tique(&ctx);
            },
        );
    }
    // A vista 2D do corte (PR 2): o tempo do cálculo e a entrega do desenho chegam por este tique.
    let tique_da_vista_corte = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_vista_corte.start(
            slint::TimerMode::Repeated,
            vista_corte_ui::TIQUE,
            move || {
                vista_corte_ui::tique(&ctx);
            },
        );
    }
    // O gancho de captura do corte 3D (`AXIORDOS_TESTE_CORTE`) roda uma vez, depois de o arquivo da linha de comando
    // abrir. Só existe em compilações de depuração.
    #[cfg(debug_assertions)]
    let tique_do_gancho_do_corte = slint::Timer::default();
    #[cfg(debug_assertions)]
    {
        let ctx = ctx.clone();
        tique_do_gancho_do_corte.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(200),
            move || {
                ctx.com_estado_e_janela(corte_3d::tique_do_gancho);
            },
        );
    }
    // A simplificação de blocos em segundo plano (etapa Q8c): progresso e prévia chegam por este tique.
    let tique_da_simplificacao = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_da_simplificacao.start(
            slint::TimerMode::Repeated,
            simplificacao_ui::TIQUE,
            move || {
                ctx.com_estado_e_janela(simplificacao_ui::tique);
            },
        );
    }
    // O trabalho pesado de um bloco e a resposta da importação em segundo plano: o resultado chega
    // por este tique, sem travar a janela.
    let tique_do_trabalho = slint::Timer::default();
    {
        let ctx = ctx.clone();
        tique_do_trabalho.start(
            slint::TimerMode::Repeated,
            trabalho_de_bloco::TIQUE,
            move || {
                ctx.com_estado_e_janela(trabalho_de_bloco::tique);
            },
        );
    }
    ligar!(on_escolher_ferramenta, |app, e, id| {
        // As ferramentas que ainda não existem aparecem desabilitadas e não chegam aqui.
        if let Some(f) = formato::ferramenta_do_id(id.as_str()) {
            e.projeto.sessao.definir_ferramenta(f);
            redesenhar(&app, e);
        }
    });
    ligar!(on_escolher_vista, |app, e, i| {
        e.projeto.sessao.definir_vista(vista_da_tela(i));
        redesenhar(&app, e);
    });
    ligar!(on_alternar_projecao, |app, e| {
        e.projeto.sessao.alternar_projecao();
        redesenhar(&app, e);
    });
    ligar!(on_enquadrar_tudo, |app, e| {
        e.projeto.sessao.enquadrar_tudo();
        redesenhar(&app, e);
    });
    ligar!(on_enquadrar_selecao, |app, e| {
        e.projeto.sessao.enquadrar_selecao();
        redesenhar(&app, e);
    });
    ligar!(on_escolher_modo, |app, e, i| {
        e.projeto.sessao.definir_modo_vista(modo_da_tela(i));
        redesenhar(&app, e);
    });
    ligar!(on_alternar_corte, |app, e| {
        corte_3d::alternar_ligado(&app, e);
    });
    ligar!(on_inverter_corte, |app, e| {
        e.projeto.sessao.inverter_corte_3d();
        redesenhar(&app, e);
    });
    ligar!(on_alternar_mostrar_a_demolir, |app, e| {
        e.projeto.sessao.alternar_mostrar_a_demolir();
        redesenhar(&app, e);
    });
    ligar!(on_alternar_modelo_do_arquiteto, |app, e| {
        e.projeto.sessao.alternar_modelo_do_arquiteto();
        redesenhar(&app, e);
    });
    ligar!(on_ajustar_hora, |app, e, delta| {
        if let OrigemDoSol::Geografica(l) = &mut e.realista.sol.origem {
            l.hora_local = (l.hora_local + f64::from(delta)).rem_euclid(24.0);
        }
        indireta_ui::marcar_movimento(e);
        redesenhar(&app, e);
    });
    ligar!(on_alternar_indireta, |app, e| {
        indireta_ui::alternar(&app, e);
        redesenhar(&app, e);
    });
    ligar!(on_fusivel_isolar, |app, e| {
        indireta_ui::isolar_suspeito(&app, e);
    });
    ligar!(on_fusivel_ignorar, |app, e| {
        indireta_ui::ignorar_suspeito(&app, e);
    });
    ligar!(on_alternar_relevo, |app, e| {
        e.realista.relevo_das_fotos = !e.realista.relevo_das_fotos;
        app.set_realista_relevo(relevo_em_texto(e.realista.relevo_das_fotos).into());
        indireta_ui::marcar_movimento(e);
        redesenhar(&app, e);
    });
    ligar!(on_alternar_compatibilidade, |app, e| {
        e.realista.compatibilidade = proxima_compatibilidade(e.realista.compatibilidade);
        app.set_realista_compat(compatibilidade_em_texto(e.realista.compatibilidade).into());
        indireta_ui::marcar_movimento(e);
        redesenhar(&app, e);
    });
    ligar!(on_ajustar_norte, |app, e, delta| {
        e.realista.sol.norte_graus =
            (e.realista.sol.norte_graus + f64::from(delta)).rem_euclid(360.0);
        indireta_ui::marcar_movimento(e);
        redesenhar(&app, e);
    });
    ligar!(on_escolher_aba, |app, e, i| {
        trocar_de_aba(
            &app,
            e,
            match i {
                0 => editor::Aba::Planta,
                2 => editor::Aba::Prancha,
                _ => editor::Aba::Vista3d,
            },
        );
    });
    ligar!(on_alternar_divisao, |app, e| {
        e.projeto.sessao.abas_mut().alternar_divisao();
        redesenhar(&app, e);
    });
    // O diálogo de arquivo roda no executor do Slint, fora de qualquer empréstimo do estado
    // (ver `escolher_arquivo_para_trazer`). Enquanto um diálogo de arquivo está aberto, ou uma
    // importação ou abertura está em curso, outro pedido é ignorado.
    {
        let ctx = ctx.clone();
        app.on_trazer_arquivo(move || {
            // Sem diálogo, a marca de "Trocar por outro arquivo" não tem arquivo que a cumpra: sai.
            // Um arquivo que não abre, uma leitura que falha ou é cancelada e um comecar recusado
            // também a tiram (em `importacao_fundo`).
            // O bloco à espera de troca (se há) vai com o diálogo: sai da sessão aqui, e um clique recusado
            // em "Trazer arquivo" depois não o apaga (S4). Se este pedido for recusado, o alvo some com ele.
            let mut alvo_do_dialogo = None;
            let liberado = match ctx.estado.try_borrow_mut() {
                Ok(mut e) => {
                    let ocupado = e.projeto.sessao.somente_leitura()
                        || e.dialogo.is_some()
                        || e.importacao.is_some()
                        || e.leitura_em_curso.is_some()
                        || e.abertura_em_curso.is_some()
                        || e.ifc.ocupado()
                        || e.planta_dwg.ocupado();
                    if ocupado {
                        e.projeto.sessao.cancelar_troca();
                    } else {
                        alvo_do_dialogo = e.projeto.sessao.tomar_troca_pendente();
                    }
                    !ocupado
                }
                Err(_) => false,
            };
            if !liberado {
                return;
            }
            if ctx.ocupado.replace(true) {
                if let Ok(mut e) = ctx.estado.try_borrow_mut() {
                    e.projeto.sessao.cancelar_troca();
                }
                return;
            }
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let escolhido = escolher_arquivo_para_trazer().await;
                ctx2.ocupado.set(false);
                match (escolhido, ctx2.app.upgrade()) {
                    (Some(caminho), Some(app)) => {
                        let mut e = ctx2.estado.borrow_mut();
                        // Só um modelo 3D pode trocar o bloco: outro arquivo cancela a troca. Um modelo 3D
                        // leva o bloco de volta à sessão só para a leitura tomá-lo (`comecar`).
                        if !matches!(
                            tipo_de_arquivo::tipo_do_arquivo(&caminho),
                            Some(TipoDeArquivo::Modelo3d)
                        ) {
                            e.projeto.sessao.cancelar_troca();
                        } else if let Some(bloco) = alvo_do_dialogo {
                            e.projeto.sessao.pedir_troca(bloco);
                        }
                        trazer_para_o_projeto(&app, &mut e, caminho);
                    }
                    _ => ctx2.estado.borrow_mut().projeto.sessao.cancelar_troca(),
                }
            });
            if lancado.is_err() {
                // Sem laço de eventos não há diálogo: nada a fazer, e o item volta a valer.
                ctx.ocupado.set(false);
            }
        });
    }
    ligar!(on_cancelar_importacao, |app, e| {
        importacao_fundo::cancelar_em_curso(&app, e);
        redesenhar(&app, e);
    });
    ligar!(on_continuar_importacao, |app, e| {
        importacao_fundo::continuar_em_curso(&app, e);
        redesenhar(&app, e);
    });
    ligar!(on_cancelar_abertura, |app, e| {
        arquivo_ui::cancelar_abertura(e);
        redesenhar(&app, e);
    });
    ligar!(on_pular_modelo_abertura, |app, e| {
        arquivo_ui::pular_modelo_abertura(e);
        redesenhar(&app, e);
    });
    ligar!(on_desfazer, |app, e| {
        // Com a planta recebendo o teclado, o desfazer passa por ela (a seleção e a linha de
        // comando ficam em dia); o passo é o mesmo do histórico do projeto.
        let foco = foco_da_janela(&app, e);
        if foco == Foco::Prancha {
            e.prancha.desfazer(&mut e.projeto.sessao);
        } else if foco == Foco::Planta {
            e.planta.desfazer(&mut e.projeto.sessao);
        } else {
            e.projeto.sessao.desfazer();
        }
        redesenhar(&app, e);
    });
    ligar!(on_refazer, |app, e| {
        let foco = foco_da_janela(&app, e);
        if foco == Foco::Prancha {
            e.prancha.refazer(&mut e.projeto.sessao);
        } else if foco == Foco::Planta {
            e.planta.refazer(&mut e.projeto.sessao);
        } else {
            e.projeto.sessao.refazer();
        }
        redesenhar(&app, e);
    });
    ligar!(on_medida_editada, |app, e, texto| {
        e.projeto.sessao.fita_definir_texto(texto.as_str());
        redesenhar(&app, e);
    });
    ligar!(on_medida_aceita, |app, e, texto| {
        e.projeto.sessao.fita_definir_texto(texto.as_str());
        // O Enter do rodapé despacha pela ferramenta ativa (B1): com uma de desenho, é a dela.
        e.projeto.sessao.enter_do_rodape();
        redesenhar(&app, e);
    });
    ligar!(on_escolher_esquema, |app, e, i| {
        let configuracao = e
            .projeto
            .sessao
            .escolher_esquema(esquema_da_tela(i))
            .clone();
        if let Some(caminho) = &e.arquivo_de_configuracao
            && let Err(erro) = configuracao_disco::gravar(caminho, &configuracao)
        {
            e.projeto
                .sessao
                .definir_mensagem(format!("Não foi possível gravar a configuração: {erro}"));
        }
        app.set_mostrar_escolha(false);
        sincronizar(&app, e);
    });
    // O seletor Marcenaria/Arquitetura do cabeçalho: muda o modo da pessoa (não do projeto) e
    // grava na configuração do usuário, como o esquema de mouse.
    ligar!(on_escolher_modo_trabalho, |app, e, i| {
        let configuracao = e
            .projeto
            .sessao
            .escolher_modo_de_trabalho(modo_de_trabalho_da_tela(i))
            .clone();
        if let Some(caminho) = &e.arquivo_de_configuracao
            && let Err(erro) = configuracao_disco::gravar(caminho, &configuracao)
        {
            e.projeto
                .sessao
                .definir_mensagem(format!("Não foi possível gravar a configuração: {erro}"));
        }
        redesenhar(&app, e);
    });
    caminho_ui::ligar(&ctx);
    exportacao_ui::ligar(&ctx);
    saidas_arquitetura_ui::ligar(&ctx);
    caderno_moveis_ui::ligar(&ctx);
    a_conferir_ui::ligar(&ctx);
    a_definir_ui::ligar(&ctx);
    {
        let ctx = ctx.clone();
        app.on_sair(move || arquivo_ui::pedir(&ctx, arquivo_ui::Depois::Sair));
    }

    // Um `.axarq` na linha de comando (a associação de arquivos) abre como o item Abrir: o mesmo
    // pedido, sem o diálogo de escolher o arquivo. Vem antes da recuperação, que espera a janela
    // livre de diálogos.
    if let Some(caminho) = arquivo_ui::arquivo_da_linha_de_comando(std::env::args_os()) {
        arquivo_ui::pedir(&ctx, arquivo_ui::Depois::Abrir(caminho));
    }

    // Só em compilações de teste: `AXIORDOS_TESTE_ABRIR=1` pede o Abrir sem clicar (o arquivo vem
    // de `AXIORDOS_TESTE_ARQUIVO`, como no diálogo sob Xvfb).
    if cfg!(debug_assertions) && std::env::var_os("AXIORDOS_TESTE_ABRIR").is_some() {
        arquivo_ui::pedir_abrir(&ctx);
    }

    // A pasta temporária de uma leitura de .rvt que uma queda deixou. Fora da thread da janela, e sem ela
    // (a thread não nasceu), a sobra espera a próxima abertura.
    #[cfg(feature = "rvt")]
    let _ = std::thread::Builder::new()
        .name("limpeza-leitura-revit".into())
        .spawn(leitura_rvt::limpar_sobras);
    // As pastas de foto que uma queda deixou. Igual à do Revit: fora da thread da janela, sem a feature rvt.
    let _ = std::thread::Builder::new()
        .name("limpeza-foto-final".into())
        .spawn(foto_final::pasta::limpar_sobras);

    // Recuperação de projetos que nunca foram gravados e que uma queda deixou para trás.
    {
        let mut e = estado.borrow_mut();
        arquivo_ui::iniciar_recuperacoes(&app, &mut e);
    }

    // Só em compilações de teste: `AXIORDOS_TESTE_JANELA=1440x2000` muda o tamanho da janela
    // (para capturar a bandeja inteira sob Xvfb).
    if cfg!(debug_assertions)
        && let Some(t) = std::env::var("AXIORDOS_TESTE_JANELA").ok()
        && let Some((l, a)) = t.split_once('x')
        && let (Ok(l), Ok(a)) = (l.parse::<u32>(), a.parse::<u32>())
    {
        app.window().set_size(slint::PhysicalSize::new(l, a));
    }
    // Só em compilações de teste: `AXIORDOS_TESTE_ABA=planta|dividida|3d` abre a área de vistas
    // na aba pedida e `AXIORDOS_TESTE_PLANTA_VISTA=<índice do seletor>` escolhe a vista da
    // planta (para capturar a tela sob Xvfb, sem clicar).
    if cfg!(debug_assertions) {
        let mut e = estado.borrow_mut();
        // `AXIORDOS_TESTE_CORTE=1|deitado|frente|lado|inclinado|recolhida` liga o corte 3D para a captura. Roda
        // depois de o arquivo da linha de comando abrir (`corte_3d::tique_do_gancho`), porque abrir o projeto cria
        // outra sessão e o corte ligado aqui se perderia.
        #[cfg(debug_assertions)]
        if let Some(texto) = std::env::var("AXIORDOS_TESTE_CORTE")
            .ok()
            .filter(|v| !v.is_empty())
        {
            let arquivo = arquivo_ui::arquivo_da_linha_de_comando(std::env::args_os());
            corte_3d::pedir_gancho(&mut e, &texto, arquivo);
        }
        match std::env::var("AXIORDOS_TESTE_ABA").as_deref() {
            Ok("planta") => e.projeto.sessao.abas_mut().selecionar(editor::Aba::Planta),
            Ok("prancha") => {
                e.projeto.sessao.abas_mut().selecionar(editor::Aba::Prancha);
                let Estado {
                    projeto, prancha, ..
                } = &mut *e;
                prancha.ao_abrir_a_aba(&mut projeto.sessao);
            }
            Ok("dividida") => {
                e.projeto.sessao.abas_mut().selecionar(editor::Aba::Planta);
                e.projeto.sessao.abas_mut().dividir();
            }
            _ => {}
        }
        // `AXIORDOS_TESTE_PRANCHA=montada|janela|dentro|penas|exportar|imprimir|exportar-dxf|
        // carimbo-importar|carimbo-empresa|carimbo-empresa-zoom`: abre a aba Prancha
        // e monta a prancha do cenário pelos eventos da mesa de testes (no primeiro quadro, quando
        // o tamanho da área já é conhecido).
        #[cfg(debug_assertions)]
        if let Ok(nome) = std::env::var("AXIORDOS_TESTE_PRANCHA")
            && !nome.is_empty()
        {
            e.projeto.sessao.abas_mut().selecionar(editor::Aba::Prancha);
            let Estado {
                projeto, prancha, ..
            } = &mut *e;
            prancha.ao_abrir_a_aba(&mut projeto.sessao);
            prancha.cenario = Some(nome);
        }
        if let Some(i) = std::env::var("AXIORDOS_TESTE_PLANTA_VISTA")
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
        {
            let Estado { planta, .. } = &mut *e;
            planta.pedir_vista_inicial(i);
        }
        sincronizar(&app, &mut e);
        focar_aba(&app, &e);
    }
    // Só em compilações de teste (`debug_assertions`; fora do binário de release):
    // `AXIORDOS_TESTE_EDITAR_MOVEL=abrir|selecionar|sem_frentes` entra na edição do móvel (o
    // primeiro da obra com porta, ou insere o de partida), além disso escolhe uma chapa, além
    // disso oculta as frentes (capturas sob Xvfb). `gaveteiro`, `gaveteiro_ajustado`,
    // `gaveteiro_sem_frentes` e `gaveteiro_peca` entram na edição do móvel com gaveteiro (ou inserem um balcão
    // gaveteiro) e abrem o painel do gaveteiro. `correr` entra na edição do móvel com porta de
    // correr (ou insere o roupeiro de correr) e seleciona as folhas: abre o painel das portas.
    // `cabideiro` põe um cabideiro no primeiro vão livre vazio (ver `gancho_do_cabideiro`).
    // `tamponamento` insere um aéreo e marca os quatro lados do tamponamento (ver
    // `gancho_do_tamponamento`). `arremate` marca o arremate esquerdo e o superior do móvel da
    // edição (ver `gancho_do_arremate`).
    #[cfg(debug_assertions)]
    if let Ok(modo) = std::env::var("AXIORDOS_TESTE_EDITAR_MOVEL") {
        let mut e = estado.borrow_mut();
        gancho_editar_movel(&mut e, &modo);
        sincronizar(&app, &mut e);
        focar_aba(&app, &e);
    }
    // Só em compilações de teste: `AXIORDOS_TESTE_CANTO=l|rl|u` põe o balcão em L, o roupeiro em
    // L (`rl`) ou o roupeiro em U encaixado no canto da obra, com o móvel selecionado e o painel
    // aberto.
    #[cfg(debug_assertions)]
    if let Ok(modo) = std::env::var("AXIORDOS_TESTE_CANTO") {
        let mut e = estado.borrow_mut();
        gancho_canto(&mut e, &modo);
        sincronizar(&app, &mut e);
        focar_aba(&app, &e);
    }
    // Só em compilações de teste: `AXIORDOS_TESTE_ELETRO=dialogo|bandeja` abre o diálogo do
    // eletrodoméstico ou insere um fogão selecionado (ver `eletro_ui::gancho_de_teste`).
    #[cfg(debug_assertions)]
    if let Ok(modo) = std::env::var("AXIORDOS_TESTE_ELETRO") {
        let mut e = estado.borrow_mut();
        eletro_ui::gancho_de_teste(&app, &mut e, &modo);
        sincronizar(&app, &mut e);
        focar_aba(&app, &e);
    }
    // Só em compilações de teste: `AXIORDOS_TESTE_CAMERA=selecao` enquadra o móvel selecionado
    // (o canto de perto, para a captura); `olhos` faz o mesmo e baixa a câmera para a altura dos
    // olhos (elevação de 5°, mesmo azimute e alvo). Depois de 1,5 s: o primeiro tamanho da vista
    // enquadra a obra toda e desfaria um enquadramento feito antes.
    #[cfg(debug_assertions)]
    {
        let modo = std::env::var("AXIORDOS_TESTE_CAMERA").unwrap_or_default();
        if modo == "selecao" || modo == "olhos" {
            let (estado_do_tempo, janela) = (Rc::clone(&estado), app.as_weak());
            slint::Timer::single_shot(Duration::from_millis(1500), move || {
                if let Some(app) = janela.upgrade() {
                    let mut e = estado_do_tempo.borrow_mut();
                    e.projeto.sessao.enquadrar_selecao();
                    if modo == "olhos" {
                        e.projeto.sessao.definir_elevacao_da_camera(5.0);
                    }
                    redesenhar(&app, &mut e);
                }
            });
        }
    }
    if let Err(erro) = app.run() {
        // Sair sem `encerrar` deixaria o que não foi salvo sem a recuperação. Se a memória do
        // programa estiver emprestada agora, não há como encerrar: a mensagem sai mesmo assim.
        if let Ok(mut e) = estado.try_borrow_mut() {
            let _ = e.projeto.encerrar(false);
            e.ifc.encerrar();
            foto_final_ui::encerrar(&mut e.foto);
        }
        avisar_e_sair("Axiordos Arq", &texto_do_erro_de_video(&erro.to_string()));
    }
    // O X da janela já encerrou o projeto; isto cobre as outras formas de a janela sumir.
    {
        let mut e = estado.borrow_mut();
        let _ = e.projeto.encerrar(false);
        // Uma leitura do Revit em curso: mata o processo dela e apaga a pasta temporária.
        e.ifc.encerrar();
        // A foto final em andamento: pede o cancelamento e espera até 1 s.
        foto_final_ui::encerrar(&mut e.foto);
    }
    drop(tique);
    drop(tique_da_importacao);
    drop(tique_do_ceu);
}

/// Só em compilações de teste: `gancho_canto(e, "l")` põe um balcão em L, `"rl"` um roupeiro em L
/// e `"u"` um roupeiro em U no canto de cima à direita da obra (NE, o de maior `x + y`), e a
/// câmera da vista 3D gira para o azimute 315 (olho em −x, −y), para ver as duas frentes do
/// móvel. Fica encaixado e selecionado
/// (o painel dele abre à direita). O canto NE é o que não tem a porta da cozinha na frente.
#[cfg(debug_assertions)]
fn gancho_canto(e: &mut Estado, modo: &str) {
    let partida = match modo {
        "l" => editor::PontoDePartida::BalcaoEmL,
        "rl" => editor::PontoDePartida::RoupeiroEmL,
        "u" => editor::PontoDePartida::RoupeiroEmU,
        _ => return,
    };
    let Some(i) = editor::PontoDePartida::TODOS
        .iter()
        .position(|p| *p == partida)
    else {
        return;
    };
    e.insercao.abrir(e.catalogo.catalogo());
    e.insercao.escolher_partida(i);
    let Ok(pedido) = e.insercao.pedido() else {
        return;
    };
    let Ok(movel) = e
        .projeto
        .sessao
        .inserir_movel_de_partida(&pedido, e.catalogo.catalogo())
    else {
        return;
    };
    e.insercao.fechar();
    let canto = e
        .projeto
        .sessao
        .encaixes_no_canto(movel)
        .into_iter()
        .max_by(|a, b| (a.ponto[0] + a.ponto[1]).total_cmp(&(b.ponto[0] + b.ponto[1])));
    if let Some(c) = canto {
        let _ = e
            .projeto
            .sessao
            .encaixar_no_canto(movel, c.parede_do_fundo, c.parede_do_lado);
    }
    // Olho em −x, −y: as frentes (que olham para −y e −x neste canto) viram para a câmera.
    e.projeto.sessao.definir_azimute_da_camera(315.0);
    let porta = e
        .projeto
        .sessao
        .projeto()
        .chapas_do_movel(movel)
        .find(|(_, c)| c.papel == modelo::Papel::Porta)
        .map(|(id, _)| id);
    // O móvel fica selecionado (não a porta): selecionar a porta e dar Esc sai da chapa e deixa o
    // móvel, e o painel do móvel abre à direita (CANTO e POSIÇÃO). Não se entra na elevação, para a
    // planta e a vista 3D ficarem à vista na captura.
    if let Some(porta) = porta {
        e.projeto.sessao.selecionar_chapa(movel, porta);
        e.projeto.sessao.tecla_esc();
    }
}

/// Só em compilações de teste: `AXIORDOS_TESTE_PORTAS=ocultas` tira da vista 3D as portas (de
/// abrir e de correr), para ver o que está atrás delas (o canto, a prateleira em L). É só a cena
/// que o desenho recebe: nada muda no projeto, e a seleção por clique passa a ver os ids
/// renumerados, então o gancho é para captura, não para usar com o mouse.
#[cfg(debug_assertions)]
fn cena_de_teste(
    cena: std::sync::Arc<vista3d::CenaVista>,
    projeto: &modelo::Projeto,
) -> std::sync::Arc<vista3d::CenaVista> {
    if std::env::var("AXIORDOS_TESTE_PORTAS").as_deref() != Ok("ocultas") {
        return cena;
    }
    let portas = |chapa: modelo::Id<modelo::Chapa>| {
        projeto
            .obter(chapa)
            .is_some_and(|c| matches!(c.papel, modelo::Papel::Porta | modelo::Papel::PortaCorrer))
    };
    std::sync::Arc::new(cena.filtrada(|o| match o.referencia {
        vista3d::ReferenciaObjeto::Chapa { chapa, .. } => !portas(chapa),
        _ => true,
    }))
}

/// Sem o gancho de teste, a cena segue como o editor a montou.
#[cfg(not(debug_assertions))]
fn cena_de_teste(
    cena: std::sync::Arc<vista3d::CenaVista>,
    _projeto: &modelo::Projeto,
) -> std::sync::Arc<vista3d::CenaVista> {
    cena
}

/// Quem recebe o teclado agora (ver `teclado.rs`).
fn foco_da_janela(app: &Janela, e: &Estado) -> Foco {
    let abas = e.projeto.sessao.abas();
    // Com a edição do móvel o teclado é do 3D (a Planta está escondida).
    if e.projeto.sessao.edicao_do_movel().is_some() {
        return Foco::Vista3d;
    }
    foco_da_aba(
        abas.ativa(),
        abas.dividida(),
        app.get_planta_linha_com_foco(),
    )
}

/// A aba Prancha é a que está aberta (ela nunca divide a área com o 3D).
fn na_prancha(e: &Estado) -> bool {
    e.projeto.sessao.abas().ativa() == editor::Aba::Prancha
}

/// Troca a aba ativa e leva o teclado a quem ela mostra.
fn trocar_de_aba(app: &Janela, e: &mut Estado, aba: editor::Aba) {
    e.projeto.sessao.abas_mut().selecionar(aba);
    if aba == editor::Aba::Prancha {
        e.prancha.ao_abrir_a_aba(&mut e.projeto.sessao);
    }
    e.prancha.esquecer_o_que_a_janela_mostra();
    e.planta.espelhados = None;
    redesenhar(app, e);
    // O teclado vai para quem a aba mostra (linha de comando ou vista 3D).
    sincronizar(app, e);
    focar_aba(app, e);
}

/// Leva o teclado a quem a aba ativa mostra.
fn focar_aba(app: &Janela, e: &Estado) {
    let abas = e.projeto.sessao.abas();
    if e.projeto.sessao.edicao_do_movel().is_some() {
        app.invoke_focar_vista();
        return;
    }
    if abas.dividida() {
        return;
    }
    if matches!(abas.ativa(), editor::Aba::Planta | editor::Aba::Prancha) {
        app.invoke_focar_area();
    } else {
        app.invoke_focar_vista();
    }
}

/// Depois de a planta agir (mouse, teclado, botão): o que mudou no projeto vai para o arquivo, a
/// seleção que a planta mudou vai para o painel e a vista 3D (refazendo a tela), e a janela pede
/// um quadro.
fn depois_da_planta(app: &Janela, e: &mut Estado) {
    if planta_ui::precisa_refazer_a_tela(e.selecao_na_tela.as_ref(), &e.projeto.sessao) {
        redesenhar(app, e);
    } else {
        app.window().request_redraw();
    }
}

/// `AXIORDOS_TESTE_EDITAR_MOVEL=tamponamento`: marca os quatro lados do tamponamento do trecho A
/// do móvel da edição (o aéreo), para a captura da tela.
#[cfg(debug_assertions)]
fn gancho_do_tamponamento(e: &mut Estado) {
    let Some(movel) = e.projeto.sessao.edicao_do_movel().map(|x| x.movel()) else {
        return;
    };
    for lado in modelo::LadoDoTamponamento::TODOS {
        let _ = e.projeto.sessao.alternar_tamponamento(movel, 0, lado);
    }
}

/// `AXIORDOS_TESTE_EDITAR_MOVEL=arremate`: marca o arremate esquerdo (folga 40 mm) e o superior
/// (folga 180 mm) do trecho A do móvel da edição, para a captura da tela. O que o modelo recusar
/// fica de fora.
#[cfg(debug_assertions)]
fn gancho_do_arremate(e: &mut Estado) {
    let Some(movel) = e.projeto.sessao.edicao_do_movel().map(|x| x.movel()) else {
        return;
    };
    let esquerdo = modelo::LadoDoArremate::Esquerdo;
    let superior = modelo::LadoDoArremate::Superior;
    let _ = e.projeto.sessao.alternar_arremate(movel, 0, esquerdo, None);
    let _ = e
        .projeto
        .sessao
        .mudar_folga_do_arremate(movel, 0, esquerdo, 40.0);
    let _ = e.projeto.sessao.alternar_arremate(movel, 0, superior, None);
    let _ = e
        .projeto
        .sessao
        .mudar_folga_do_arremate(movel, 0, superior, 180.0);
}

/// `AXIORDOS_TESTE_EDITAR_MOVEL=cabideiro`: põe o tubo e o suporte do catálogo no projeto (se ele
/// não os tem) e um cabideiro no primeiro vão livre vazio da edição, para a captura da tela.
#[cfg(debug_assertions)]
fn gancho_do_cabideiro(e: &mut Estado) {
    let cat = e.catalogo.catalogo();
    let codigos: Vec<String> = cat
        .itens
        .iter()
        .filter(|i| {
            matches!(
                i.regra,
                modelo::RegraFuracao::TuboCabideiro(_) | modelo::RegraFuracao::SuporteCabideiro(_)
            )
        })
        .map(|i| i.codigo.clone())
        .collect();
    for codigo in &codigos {
        let _ = e.projeto.sessao.trazer_item_do_catalogo(cat, codigo);
    }
    let Some(movel) = e.projeto.sessao.edicao_do_movel().map(|x| x.movel()) else {
        return;
    };
    let vao = e.projeto.sessao.parametros_do_movel(movel).and_then(|p| {
        p.vaos
            .iter()
            .find(|v| {
                matches!(&v.conteudo, editor::movel::ConteudoDoVao::Livre(itens) if itens.is_empty())
            })
            .map(|v| v.no)
    });
    if let Some(no) = vao {
        let _ = e.projeto.sessao.alternar_cabideiro(no);
    }
}

/// O gancho de captura (só `debug_assertions`): insere o móvel de partida (balcão com portas),
/// entra na edição e, conforme `modo`, escolhe uma chapa e oculta as frentes.
#[cfg(debug_assertions)]
fn gancho_editar_movel(e: &mut Estado, modo: &str) {
    // Os modos `gaveteiro*` procuram o móvel com gaveteiro (frente de gaveta) em vez do com porta.
    let de_gaveteiro = modo.starts_with("gaveteiro");
    // O modo `correr` procura o móvel com folha de correr (ou insere o roupeiro de correr).
    let de_correr = modo == "correr";
    let papel_procurado = |p: &modelo::Papel| {
        if de_correr {
            matches!(p, modelo::Papel::PortaCorrer)
        } else if de_gaveteiro {
            matches!(p, modelo::Papel::FrenteGaveta)
        } else {
            matches!(p, modelo::Papel::Porta)
        }
    };
    // O primeiro móvel da obra que tem porta (o de exemplo tem); sem nenhum, insere o de partida.
    // O modo `tamponamento` insere um aéreo (é o que tem o inferior), em vez de achar um móvel.
    let com_peca = if modo == "tamponamento" {
        None
    } else {
        let p = e.projeto.sessao.projeto();
        p.moveis().iter().map(|(id, _)| id).find(|m| {
            p.chapas_do_movel(*m)
                .any(|(_, c)| papel_procurado(&c.papel))
        })
    };
    if let Some(movel) = com_peca {
        let chapa = e
            .projeto
            .sessao
            .projeto()
            .chapas_do_movel(movel)
            .find(|(_, c)| papel_procurado(&c.papel))
            .map(|(id, _)| id);
        if let Some(chapa) = chapa {
            e.projeto.sessao.selecionar_chapa(movel, chapa);
        }
    } else {
        e.insercao.abrir(e.catalogo.catalogo());
        let partida = if modo == "tamponamento" {
            Some(editor::PontoDePartida::Aereo)
        } else if de_correr {
            Some(editor::PontoDePartida::RoupeiroDeCorrer)
        } else if de_gaveteiro {
            Some(editor::PontoDePartida::Gaveteiro)
        } else {
            None
        };
        if let Some(partida) = partida
            && let Some(i) = editor::PontoDePartida::TODOS
                .iter()
                .position(|p| *p == partida)
        {
            e.insercao.escolher_partida(i);
        }
        if let Ok(pedido) = e.insercao.pedido()
            && e.projeto
                .sessao
                .inserir_movel_de_partida(&pedido, e.catalogo.catalogo())
                .is_ok()
        {
            e.insercao.fechar();
        }
    }
    if !e.elevacao.entrar(&mut e.projeto.sessao) {
        return;
    }
    if modo == "abrir" {
        // Primeiro tempo do Esc: limpa a chapa e continua na edição.
        e.projeto.sessao.tecla_esc();
    }
    if de_gaveteiro {
        gancho_do_gaveteiro(e, modo);
    }
    if modo == "tamponamento" {
        gancho_do_tamponamento(e);
    }
    if modo == "arremate" {
        gancho_do_arremate(e);
    }
    if modo == "cabideiro" {
        gancho_do_cabideiro(e);
    }
    if de_correr && let Some(edicao) = e.projeto.sessao.edicao_do_movel() {
        // As folhas da primeira frente de correr ficam selecionadas: abre o painel das portas.
        let movel = edicao.movel();
        let frente = e
            .projeto
            .sessao
            .projeto()
            .chapas_do_movel(movel)
            .find_map(|(_, c)| c.chave().filter(|k| k.papel == modelo::Papel::PortaCorrer))
            .map(|k| k.no);
        if let Some(c) = frente.and_then(|f| e.projeto.sessao.correr_da_frente(movel, f)) {
            e.projeto.sessao.selecionar_folhas_da_correr(c);
        }
    }
    if matches!(modo, "selecionar" | "sem_frentes")
        && let Some(edicao) = e.projeto.sessao.edicao_do_movel()
    {
        let movel = edicao.movel();
        let chapa = e
            .projeto
            .sessao
            .projeto()
            .chapas_do_movel(movel)
            // Com as frentes ocultas, uma prateleira (as frentes saem da seleção).
            .find(|(_, c)| {
                if modo == "sem_frentes" {
                    matches!(
                        c.papel,
                        modelo::Papel::PrateleiraFixa | modelo::Papel::PrateleiraRegulavel
                    )
                } else {
                    matches!(c.papel, modelo::Papel::Porta)
                }
            })
            .map(|(id, _)| id);
        if modo == "sem_frentes" {
            e.projeto.sessao.alternar_frentes_na_elevacao();
        }
        if let Some(chapa) = chapa {
            e.projeto.sessao.selecionar_chapa(movel, chapa);
        }
    }
    e.elevacao.suja = true;
}

/// Os modos do gancho que abrem o painel do gaveteiro (só `debug_assertions`):
/// `gaveteiro` abre o painel do gaveteiro da frente de gaveta selecionada; `gaveteiro_ajustado`
/// põe antes duas medidas sobrescritas (a marca laranja), `gaveteiro_sem_frentes` abre com a
/// prévia sem as frentes, `gaveteiro_peca` deixa só a frente selecionada (painel da peça com o
/// botão que abre o do gaveteiro; o painel do móvel, mais abaixo, tem o botão "Medidas…").
#[cfg(debug_assertions)]
fn gancho_do_gaveteiro(e: &mut Estado, modo: &str) {
    // O móvel recém-inserido chega selecionado inteiro: escolhe a frente de uma gaveta.
    if let Some(edicao) = e.projeto.sessao.edicao_do_movel() {
        let movel = edicao.movel();
        let chapa = e
            .projeto
            .sessao
            .projeto()
            .chapas_do_movel(movel)
            .find(|(_, c)| matches!(c.papel, modelo::Papel::FrenteGaveta))
            .map(|(id, _)| id);
        if let Some(chapa) = chapa {
            e.projeto.sessao.selecionar_chapa(movel, chapa);
        }
    }
    let Some(g) = e.projeto.sessao.gaveteiro_da_selecao() else {
        return;
    };
    if modo == "gaveteiro_ajustado" {
        let _ = e.projeto.sessao.aplicar_campo_do_gaveteiro(
            g,
            editor::MedidaDoGaveteiro::RecuoFrontal,
            "30",
        );
        let _ = e.projeto.sessao.aplicar_campo_do_gaveteiro(
            g,
            editor::MedidaDoGaveteiro::FolgaEntreFrentes,
            "5",
        );
    }
    // Só a frente de gaveta selecionada: o painel da peça com o botão "Medidas da gaveta…".
    if modo == "gaveteiro_peca" {
        return;
    }
    let da_selecao = e.projeto.sessao.gaveteiro_da_selecao();
    e.gaveteiro.abrir(g, da_selecao);
    if modo == "gaveteiro_sem_frentes" {
        e.gaveteiro.alternar_frentes();
    }
}

/// Abre a edição do móvel selecionado (botão, menu Móveis). Sem móvel selecionável nada muda.
fn entrar_na_edicao(app: &Janela, e: &mut Estado) {
    if e.elevacao.entrar(&mut e.projeto.sessao) {
        depois_da_edicao(app, e);
        app.invoke_focar_vista();
    }
}

/// Depois de a elevação agir (clique, aba, frentes, concluir): a seleção mudou no 3D também.
fn depois_da_edicao(app: &Janela, e: &mut Estado) {
    redesenhar(app, e);
}

fn executar_atalho_de_arquivo(ctx: &arquivo_ui::Ctx, atalho: AtalhoDeArquivo) {
    match atalho {
        AtalhoDeArquivo::Novo => arquivo_ui::pedir(ctx, arquivo_ui::Depois::Novo),
        AtalhoDeArquivo::Abrir => arquivo_ui::pedir_abrir(ctx),
        AtalhoDeArquivo::Salvar => arquivo_ui::pedir_salvar(ctx),
        AtalhoDeArquivo::SalvarComo => arquivo_ui::pedir_salvar_como(ctx, None),
        AtalhoDeArquivo::Fechar => arquivo_ui::pedir(ctx, arquivo_ui::Depois::Fechar),
    }
}

/// Algum diálogo ou tela por cima da vista está aberto, e então o teclado é dele: a vista 3D e a planta não recebem
/// tecla (ver `EstadoDaTela`). Cobre os diálogos do estado (arquivo, importação, abertura em curso, exportação) e
/// todo overlay da raiz do `principal.slint`. O teste `todo_overlay_da_raiz_do_principal_esta_na_checagem_de_dialogo`
/// falha se um overlay novo não estiver aqui. Os diálogos da prancha (`PranchaUi`) estão na lista pelos flags do Slint.
/// O gaveteiro é um painel lateral, não um diálogo, e fica de fora.
fn algum_dialogo_aberto(app: &Janela, e: &Estado) -> bool {
    e.dialogo.is_some()
        || e.importacao.is_some()
        || e.abertura_em_curso.is_some()
        || app.get_dlg_visivel()
        || app.get_mostrar_escolha()
        || app.get_mostrar_config()
        || app.get_mostrar_sobre()
        || app.get_imagem_dialogo()
        || app.global::<FotoFinal>().get_dialogo()
        || app.get_importando()
        || app.get_abrindo()
        || app.global::<Exportacao>().get_visivel()
        || app.global::<Exportacao>().get_importando_maquina()
        || app.global::<Exportacao>().get_importando_perfil()
        || app.global::<CaminhoUi>().get_aberta()
        || app.global::<ImportacaoUi>().get_aberta()
        || app.global::<ImportacaoUi>().get_b18_visivel()
        || app.global::<IfcUi>().get_aberta()
        || app.global::<ConferirPlantaUi>().get_aberta()
        || app.global::<CatalogoUi>().get_aberta()
        || app.global::<InserirUi>().get_aberta()
        || app.global::<CompletarUi>().get_aberta()
        || app.global::<VirarChapaUi>().get_aberta()
        || app.global::<EletroUi>().get_aberta()
        || app.global::<AcervoUi>().get_aberta()
        || app.global::<CreditosUi>().get_aberta()
        || app.global::<PesoProjetoUi>().get_aberta()
        || app.global::<FaxinaProjetoUi>().get_aberta()
        || app.global::<VistaCorteUi>().get_aberta()
        || app.global::<SimplificacaoUi>().get_aberta()
        || app.global::<SaidasArquitetura>().get_aberta()
        || app.global::<SaidasArquitetura>().get_caderno_aberto()
        || app.global::<CadernoMoveisUi>().get_aberta()
        || app.global::<QuarentenaUi>().get_aberto()
        || app.global::<PropriedadesObjetoUi>().get_aberto()
        || app.global::<AConferirUi>().get_aberto()
        || app.global::<ADefinirUi>().get_aberto()
        || app.global::<AvisosDaEletricaUi>().get_aberta()
        || app.global::<BibliotecaUi>().get_guardar_aberto()
        || app.global::<BibliotecaUi>().get_editar_aberto()
        || app.global::<BibliotecaUi>().get_excluir_aberto()
        || app.global::<DadosEscritorioUi>().get_aberto()
        || app.global::<DadosProjetoUi>().get_aberto()
        || app.global::<PranchaUi>().get_nova_aberta()
        || app.global::<PranchaUi>().get_exportar_aberta()
        || app.global::<PranchaUi>().get_imprimir_aberta()
        || app.global::<PranchaUi>().get_penas_aberta()
        || app.global::<PranchaUi>().get_carimbo_importar_aberta()
}

/// Um passo da máquina do Ctrl da cópia: guarda o estado novo e devolve se a cópia do Mover deve alternar.
fn passo_da_copia(e: &mut Estado, evento: teclado::EventoDoCtrl) -> bool {
    let (novo, alterna) = teclado::passo_do_ctrl(e.ctrl_da_copia, evento);
    e.ctrl_da_copia = novo;
    alterna
}

/// Uma tecla foi solta na vista. Só o Ctrl conta. Se o passo manda alternar a cópia, a troca vai
/// para um temporizador zero: a janela manda um "soltar" falso do Ctrl antes do aviso de perda de
/// foco, e no temporizador o foco já é o de verdade (medido 5 em 5). Não use `on_winit_window_event`
/// (ver `centralizacao_janela.rs`).
fn ao_soltar_tecla(ctx: &arquivo_ui::Ctx, texto: &str) {
    if !teclado::e_ctrl(texto) {
        return;
    }
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let evento = match ctx.estado.try_borrow() {
        Ok(e) if algum_dialogo_aberto(&app, &e) => teclado::EventoDoCtrl::DialogoOuFoco,
        Ok(_) => teclado::EventoDoCtrl::CtrlSolto,
        Err(_) => return,
    };
    let alterna = match ctx.estado.try_borrow_mut() {
        Ok(mut e) => passo_da_copia(&mut e, evento),
        Err(_) => false,
    };
    if alterna {
        let ctx = ctx.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            let Some(app) = ctx.app.upgrade() else {
                return;
            };
            // Se a janela perdeu o foco de verdade, o Ctrl solto não é da vista.
            if !app.get_foco_na_vista() {
                return;
            }
            if let Ok(mut e) = ctx.estado.try_borrow_mut() {
                e.projeto.sessao.alternar_copia_livre();
                redesenhar(&app, &mut e);
            }
        });
    }
}

/// Uma tecla: para onde ela vai (a decisão é [`teclado::rotear`]) e o que acontece lá. `da_linha`
/// diz que ela veio do campo de texto da planta (a planta tem o foco). Devolve `true` se a tecla foi
/// tratada; `false` deixa o campo de texto da linha de comando recebê-la.
fn tratar_tecla(
    ctx: &arquivo_ui::Ctx,
    texto: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
    da_linha: bool,
) -> bool {
    // A máquina do Ctrl da cópia vê toda tecla antes de qualquer `return`. Com a linha de comando
    // com o foco, ou um diálogo aberto, a tecla não é da vista: o Ctrl não conta.
    {
        let app = ctx.app.upgrade();
        let na_vista = match (&app, ctx.estado.try_borrow()) {
            (Some(app), Ok(e)) => !da_linha && !algum_dialogo_aberto(app, &e),
            _ => false,
        };
        if let Ok(mut e) = ctx.estado.try_borrow_mut() {
            passo_da_copia(&mut e, teclado::evento_da_tecla(texto, na_vista));
        }
    }
    // Com a importação, o IFC ou a faxina em conta, o teclado fica parado.
    if ctx
        .com_estado(|e| e.ifc.ocupado() || e.faxina_projeto.calculando())
        .unwrap_or(true)
    {
        return true;
    }
    let Some(app) = ctx.app.upgrade() else {
        return true;
    };
    // Um diálogo aberto por cima da vista toma o teclado (o que cobre cada um está em `algum_dialogo_aberto`).
    let dialogo = match ctx.estado.try_borrow() {
        Ok(e) => algum_dialogo_aberto(&app, &e),
        Err(_) => return true,
    };
    // Com um diálogo da prancha aberto o teclado é dele: Esc o fecha; o resto fica com o diálogo.
    if let Ok(mut e) = ctx.estado.try_borrow_mut()
        && na_prancha(&e)
        && e.prancha.tem_dialogo()
    {
        if texto == "\u{1b}" && e.prancha.fechar_dialogo_do_topo() {
            redesenhar(&app, &mut e);
            drop(e);
            if let Ok(e) = ctx.estado.try_borrow() {
                focar_aba(&app, &e);
            }
        }
        return da_linha;
    }
    // O painel do gaveteiro aberto: o Esc o fecha e volta ao painel anterior (antes de o Esc
    // sair da edição do móvel).
    if texto == "\u{1b}"
        && !dialogo
        && let Ok(mut e) = ctx.estado.try_borrow_mut()
        && e.gaveteiro.esta_aberto()
    {
        e.gaveteiro.fechar();
        redesenhar(&app, &mut e);
        return true;
    }
    let linha = app.get_planta_linha_texto().to_string();
    let destino = {
        let Ok(e) = ctx.estado.try_borrow() else {
            return true;
        };
        let foco = if da_linha && na_prancha(&e) {
            Foco::Prancha
        } else if da_linha {
            Foco::Planta
        } else {
            foco_da_janela(&app, &e)
        };
        let tela = EstadoDaTela {
            dialogo_aberto: dialogo,
            fita_ativa: matches!(
                e.projeto.sessao.ferramenta(),
                Ferramenta::FitaMetrica | Ferramenta::Encaixar
            ),
        };
        rotear(
            foco,
            texto,
            ctrl,
            shift,
            alt,
            EstadoDoCampo {
                vazio: linha.is_empty(),
                pedindo_texto: if na_prancha(&e) {
                    e.projeto.sessao.prancha().planta().pedindo_texto()
                } else {
                    e.projeto.sessao.planta().pedindo_texto()
                },
            },
            tela,
        )
    };
    match destino {
        Destino::Ignorada => true,
        Destino::ApagarNaVista => {
            let mut e = ctx.estado.borrow_mut();
            if e.projeto.sessao.editando_livre().is_some() {
                edicao_livre_ui::tecla(&mut e.projeto.sessao, "\u{7f}");
            } else if let Some(Err(motivo)) = decoracao_ui::apagar_pela_tecla(&mut e.projeto.sessao)
            {
                e.projeto
                    .sessao
                    .definir_mensagem(format!("Não foi possível apagar o modelo livre: {motivo}"));
            }
            redesenhar(&app, &mut e);
            true
        }
        Destino::Arquivo(a) => {
            executar_atalho_de_arquivo(ctx, a);
            true
        }
        Destino::Vista3d => {
            let mut e = ctx.estado.borrow_mut();
            ao_digitar(&app, &mut e, texto, ctrl, shift);
            true
        }
        Destino::CampoDeTexto => {
            if da_linha {
                return false;
            }
            // A planta é a vista ativa, mas o foco ficou na vista 3D: o caractere vai para a linha
            // de comando e o foco também.
            if !ctrl && !alt && texto.chars().count() == 1 && !texto.chars().any(char::is_control) {
                app.set_planta_linha_texto(format!("{linha}{texto}").into());
                app.invoke_focar_area();
            }
            true
        }
        d @ (Destino::Planta(_) | Destino::EnviarLinha) => {
            let mut e = ctx.estado.borrow_mut();
            let e = &mut *e;
            let texto = if na_prancha(e) {
                e.prancha.destino(&mut e.projeto.sessao, d, &linha)
            } else {
                e.planta.destino(&mut e.projeto.sessao, d, &linha).texto
            };
            if let Some(t) = texto {
                app.set_planta_linha_texto(t.into());
            }
            depois_da_planta(&app, e);
            true
        }
    }
}

/// Desenha um quadro da vista 3D se algo mudou (ou se a janela mudou de tamanho).
fn desenhar_quadro(app: &Janela, e: &mut Estado) {
    let (largura, altura) = (
        app.get_vista_largura().max(0) as u32,
        app.get_vista_altura().max(0) as u32,
    );
    if largura == 0 || altura == 0 {
        return;
    }
    let Estado {
        projeto,
        render,
        versao_da_cena,
        sujo,
        realista,
        niveis,
        relogio,
        avisos_impressos,
        botoes,
        cursor,
        ..
    } = e;
    let sessao = &mut projeto.sessao;
    let Some(render) = render.as_mut() else {
        return;
    };
    // Os níveis de detalhe que a thread de geração acabou de entregar.
    if let Some(prontos) = niveis.receber() {
        render.definir_niveis(prontos);
        *sujo = true;
    }
    let mudou = *sujo || render.tamanho() != Some((largura, altura));
    // A luz indireta: sem mudança, só desenha de novo para acumular (ou no quadro da parada).
    if !mudou && !relogio.quadro_extra() && !render.pede_novo_quadro() {
        return;
    }
    sessao.definir_escala(f64::from(app.window().scale_factor()));
    sessao.definir_viewport(f64::from(largura), f64::from(altura));
    // A seta segue a vista: a câmera pode ter girado desde o último quadro.
    let sem_botao = !(botoes.esquerdo || botoes.meio || botoes.direito);
    crate::seta_corte_ui::espelhar(app, sessao, *cursor, sem_botao);
    let camera = sessao.camera_vista();
    let versao = sessao.versao_da_cena();
    // Só uma vista diferente da do quadro anterior (câmera, tamanho, cena) tira a câmera da parada:
    // um redesenho qualquer (selecionar, trocar de ferramenta) mantém a imagem composta.
    let parada = relogio.ao_desenhar(
        indireta_ui::VistaDoQuadro {
            camera,
            tamanho: (largura, altura),
            versao_da_cena: versao,
        },
        Instant::now(),
    );
    render.definir_camera_parada(parada);
    if versao != *versao_da_cena {
        let cena = cena_de_teste(sessao.cena(), sessao.projeto());
        let excluidos = sessao.ids_vista_excluidos_pelo_fusivel(&cena);
        render.definir_cena(cena, camera.alvo);
        render.definir_objetos_excluidos_indireta(excluidos);
        // A geração de níveis da cena velha (se houver) segue até o fim do objeto em curso se ele
        // ainda está na cena nova, e para entre objetos.
        *versao_da_cena = versao;
        // O aviso persistente de blocos fora do desenho por excesso fica na barra de status
        // (`PesoProjetoUi.aviso_status`), atualizado em `peso_projeto_ui::espelhar`.
    }
    // As decorações pesadas ganham níveis de detalhe, gerados em segundo plano, **só no Realista**
    // (os outros modos não os desenham): ao entrar nele com a cena que mudou nesse meio tempo, o
    // pedido sai agora; ao sair, a geração em curso é cancelada.
    // Os níveis saem da cena que o renderizador **desenha**, sem o que ficou de fora pelo teto total
    // de triângulos (decorações e peças; simplificá-las seria CPU jogada fora).
    niveis.atualizar(
        app,
        sessao.modo_vista() == ModoVista::Realista,
        versao,
        || render.cena_desenhada(),
    );
    let selecionados = sessao.ids_destacados();
    let anotacoes = sessao.anotacoes();
    // A escolha do modo de edição do modelo livre (faces, arestas, pontas) por cima da cena.
    let destaques = sessao.destaques_livres();
    // O véu do grupo aberto sai antes das anotações (ver `OpcoesDesenho::veu`).
    let veu = sessao.veu_livre();
    render.definir_corte(sessao.corte_3d());
    let textura = render.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: sessao.modo_vista(),
            selecionados: &selecionados,
            anotacoes: &anotacoes,
            veu: Some(&veu),
            destaques: destaques.as_slice(),
            fundo: FUNDO_MAQUETE,
            realista: Some(realista),
        },
        largura,
        altura,
    );
    if let Ok(imagem) = slint::Image::try_from(textura) {
        app.set_textura(imagem);
    }
    *sujo = false;
    relogio.quadro_desenhado();
    // Os avisos do Realista (a luz indireta indisponível e por quê, luzes cortadas, texturas
    // reduzidas) vão para o terminal, cada um uma vez.
    for aviso in indireta_ui::avisos_novos(&render.avisos_realista(), avisos_impressos) {
        eprintln!("Aviso: {aviso}");
    }
    // Acumulando: o próximo quadro já (a montagem da BVH é acompanhada pelo relógio).
    if matches!(
        render.estado_da_indireta(),
        vista3d::realista::EstadoDaIndireta::Acumulando { .. }
    ) {
        app.window().request_redraw();
    }
}

/// Desenha a aba Planta se ela está visível e algo mudou (mouse, roda, seletor, tamanho da área,
/// modelo). O tamanho vem da própria área (pixels físicos); a textura 2D é a que o Slint mostra.
fn desenhar_planta(app: &Janela, e: &mut Estado) {
    let tamanho = if na_prancha(e) {
        None
    } else {
        planta_ui::tamanho_da_area(app.get_planta_largura(), app.get_planta_altura())
    };
    let Some(tamanho) = tamanho else {
        // Aba escondida: solta a textura 2D da GPU (e a imagem que o Slint segura).
        if e.planta.area_escondida() {
            app.set_planta_textura(slint::Image::default());
        }
        return;
    };
    if e.planta.render.is_none() {
        return;
    }
    let trocas = e.trocas_de_projeto;
    if !e.planta.precisa_de_quadro(&e.projeto.sessao, tamanho) {
        return;
    }
    let escala = f64::from(app.window().scale_factor());
    let Some((textura, rotulos)) =
        e.planta
            .desenhar(&mut e.projeto.sessao, trocas, tamanho, escala)
    else {
        return;
    };
    if let Ok(imagem) = slint::Image::try_from(textura) {
        app.set_planta_textura(imagem);
    }
    eletrodutos_ui::atualizar(app, e);
    let planta = &mut e.planta;
    planta_ui::espelhar(
        app,
        &rotulos,
        planta.espelhados.as_ref(),
        &mut planta.versao_das_linhas,
    );
    planta.espelhados = Some(rotulos);
}

/// Desenha a aba Prancha se ela está aberta e algo mudou (mouse, roda, ação de um painel, tamanho
/// da área, modelo). A folha ocupa o mesmo retângulo da Planta (menos a barra de cima); os
/// painéis, os diálogos e a linha de comando são espelhados junto, pelo que mudou.
fn desenhar_prancha(app: &Janela, e: &mut Estado) {
    let tamanho = if na_prancha(e) {
        planta_ui::tamanho_da_area(app.get_planta_largura(), app.get_planta_altura())
    } else {
        None
    };
    let Some(tamanho) = tamanho else {
        if e.prancha.area_escondida() {
            app.set_prancha_textura(slint::Image::default());
        }
        return;
    };
    if e.prancha.render.is_none() {
        return;
    }
    #[cfg(debug_assertions)]
    if let Some(nome) = e.prancha.cenario.take() {
        let Estado {
            projeto, prancha, ..
        } = &mut *e;
        let mut mesa = prancha_teste::Mesa::nova(&mut projeto.sessao, prancha);
        mesa.tamanho = tamanho;
        if let Err(erro) = prancha_teste::cenario(&nome, &mut mesa) {
            eprintln!("AXIORDOS_TESTE_PRANCHA: {erro}");
        }
        e.prancha.suja = true;
        if let Some(i) = std::env::var("AXIORDOS_TESTE_PRANCHA_PAINEL")
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
        {
            app.global::<PranchaUi>().set_painel(i);
        }
        redesenhar(app, e);
    }
    let versao = e.projeto.sessao.versao_do_projeto();
    if !e.prancha.precisa_de_quadro(versao, tamanho) {
        return;
    }
    let escala = f64::from(app.window().scale_factor());
    let Some((textura, preparado)) = e.prancha.desenhar(&mut e.projeto.sessao, tamanho, escala)
    else {
        return;
    };
    if let Ok(imagem) = slint::Image::try_from(textura) {
        app.set_prancha_textura(imagem);
    }
    // O que a janela acabou de receber só aparece no quadro seguinte: pede mais um (se nada mais
    // mudar, ele não redesenha e a cadeia acaba).
    if e.prancha.espelhar(app, preparado) {
        app.window().request_redraw();
    }
}

/// Desenha a elevação da edição do móvel se ela está aberta e algo mudou. O tamanho vem da
/// própria área (pixels físicos); a textura 2D é a que o Slint mostra.
fn desenhar_elevacao(app: &Janela, e: &mut Estado) {
    let sessao = &mut e.projeto.sessao;
    sessao.sincronizar_edicao_do_movel();
    let aberta = sessao.edicao_do_movel().is_some();
    if app.get_edicao_ativa() != aberta {
        // A edição abriu ou fechou fora dos botões (Esc, móvel removido, desfazer). O espelho
        // (dentro do `sincronizar`) é quem solta o estado da elevação ao fechar.
        sincronizar(app, e);
    }
    let tamanho = planta_ui::tamanho_da_area(app.get_elevacao_largura(), app.get_elevacao_altura());
    let Some(tamanho) = tamanho.filter(|_| aberta) else {
        if e.elevacao.area_escondida() {
            app.set_elevacao_textura(slint::Image::default());
        }
        return;
    };
    if e.elevacao.render.is_none() {
        return;
    }
    let escala = f64::from(app.window().scale_factor());
    if !e
        .elevacao
        .precisa_de_quadro(&mut e.projeto.sessao, tamanho, escala)
    {
        return;
    }
    let Some(textura) = e.elevacao.desenhar(&mut e.projeto.sessao, tamanho, escala) else {
        return;
    };
    if let Ok(imagem) = slint::Image::try_from(textura) {
        app.set_elevacao_textura(imagem);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn juntar_faixa_nao_perde_o_aviso_que_ja_estava() {
        assert_eq!(juntar_faixa("", ""), "");
        assert_eq!(juntar_faixa("um", ""), "um");
        assert_eq!(juntar_faixa("", "dois"), "dois");
        assert_eq!(juntar_faixa("um", "dois"), "um dois");
    }

    #[test]
    fn texto_do_erro_de_video_comeca_dizendo_o_problema_e_o_driver() {
        let texto = texto_do_erro_de_video("dispositivo perdido");
        assert!(texto.starts_with(
            "O programa precisou fechar por um problema de vídeo. Se ele nem chegou a abrir, atualize o driver da placa de vídeo e tente de novo.\n\nSe havia alterações não salvas, o salvamento automático as oferece"
        ));
    }

    #[test]
    fn texto_do_erro_de_video_termina_com_o_detalhe_tecnico() {
        let texto = texto_do_erro_de_video("dispositivo perdido");
        assert!(texto.ends_with(
            "Se o programa avisou que o salvamento automático estava parado, elas podem ter se perdido.\n\nDetalhe técnico: dispositivo perdido"
        ));
    }

    #[test]
    fn o_botao_de_compatibilidade_passa_pelos_tres_modos_e_volta() {
        let a = ModoCompatibilidade::Automatico;
        let b = proxima_compatibilidade(a);
        let c = proxima_compatibilidade(b);
        assert_eq!(b, ModoCompatibilidade::Normal);
        assert_eq!(c, ModoCompatibilidade::Compativel);
        assert_eq!(proxima_compatibilidade(c), a);
        let textos = [a, b, c].map(compatibilidade_em_texto);
        assert_eq!(textos[0], "Compat.: auto");
        assert!(textos[0] != textos[1] && textos[1] != textos[2]);
    }

    #[test]
    fn caps_lock_nao_troca_o_zoom_pelo_zoom_extensoes() {
        let zoom = Some(Atalho::Ferramenta(Ferramenta::Zoom));
        let extensoes = Some(Atalho::EnquadrarTudo);
        assert_eq!(atalho_da_letra("z", false), zoom);
        // Caps Lock: letra maiúscula sem Shift.
        assert_eq!(atalho_da_letra("Z", false), zoom);
        // Shift+Z (maiúscula com Shift) e Shift+Z com Caps Lock (minúscula com Shift).
        assert_eq!(atalho_da_letra("Z", true), extensoes);
        assert_eq!(atalho_da_letra("z", true), extensoes);
        assert_eq!(atalho_da_letra("q", false), None);
    }

    /// M2: a legenda da seleção fala do modelo livre (e não de "1 objetos selecionados").
    #[test]
    fn legenda_do_modelo_livre_selecionado() {
        let mut s = Sessao::nova();
        s.inserir_modelo_livre().expect("inserir");
        assert_eq!(legenda_da_selecao(&s), "1 modelo livre selecionado");
    }

    /// O botão "Apagar guias" da tela chama o callback `apagar-guias`, e o `main.rs` o liga ao comando.
    #[test]
    fn apagar_guias_do_botao_chega_ao_comando() {
        let principal = include_str!("../ui/principal.slint");
        let codigo = include_str!("main.rs");
        assert!(principal.contains("callback apagar-guias();"));
        assert!(principal.contains("root.apagar-guias();"));
        assert!(principal.contains("in property <bool> livre-tem-guias;"));
        assert!(codigo.contains("ligar!(on_apagar_guias"));
    }

    /// O Juntar da barra e o do painel chegam a `juntar_livres` e redesenham (prova de fonte, como o Apagar guias).
    /// A busca é só no código antes do `mod testes`, para o próprio teste não se provar a si mesmo.
    #[test]
    fn juntar_do_botao_e_do_painel_chega_ao_comando() {
        // Lê o corpo de uma ligação do início da marca até o fim dela.
        fn corpo_da_ligacao<'a>(codigo: &'a str, marca: &str, fim: &str) -> &'a str {
            let inicio = codigo
                .find(marca)
                .unwrap_or_else(|| panic!("{marca} não existe"));
            let resto = &codigo[inicio..];
            &resto[..resto.find(fim).expect("o fim da ligação")]
        }
        let principal = include_str!("../ui/principal.slint");
        let painel = include_str!("../ui/decoracao.slint");
        let todo = include_str!("main.rs");
        let codigo = &todo[..todo
            .find(
                "#[cfg(test)]
mod testes",
            )
            .expect("o mod testes")];
        assert!(principal.contains("callback juntar-livres();"));
        assert!(principal.contains("root.juntar-livres();"));
        assert!(principal.contains("in property <bool> livre-pode-juntar;"));
        assert!(principal.contains("icones/juntar.svg"));
        assert!(principal.contains("Juntar: escolha uma face de cada peça"));
        assert!(principal.contains("Juntar: dentro de um modelo livre"));
        assert!(painel.contains("in property <bool> pode-juntar: false;"));
        assert!(painel.contains("callback juntar();"));
        assert!(painel.contains("DecoracaoUi.juntar();"));
        // A barra e o painel: cada ligação tem o comando e o redesenho dentro do próprio corpo.
        let barra = corpo_da_ligacao(codigo, "ligar!(on_juntar_livres", "\n    });\n");
        let do_painel = corpo_da_ligacao(codigo, "on_juntar(move ||", "\n        });\n");
        for ligacao in [barra, do_painel] {
            assert!(
                ligacao.contains("juntar_livres();"),
                "sem o comando: {ligacao}"
            );
            assert!(
                ligacao.contains("redesenhar("),
                "sem o redesenho: {ligacao}"
            );
        }
    }

    /// 2D-5, passo 14: a máquina do Ctrl da cópia está ligada na janela. O `Estado` não se monta em teste, então
    /// a prova é de fonte: cada corpo é lido até o fim da sua função (o do próprio teste também está no arquivo).
    #[test]
    fn a_maquina_do_ctrl_da_copia_esta_ligada_na_janela() {
        let principal = include_str!("../ui/principal.slint");
        let codigo = include_str!("main.rs");
        // O primeiro `return` de código (o texto de comentário que cita a palavra não conta).
        let primeiro_return = |corpo: &str| {
            ["return;", "return "]
                .iter()
                .filter_map(|p| corpo.find(p))
                .min()
        };
        let fim_de_funcao = |assinatura: &str| -> &str {
            let inicio = codigo
                .find(assinatura)
                .unwrap_or_else(|| panic!("{assinatura} não existe"));
            let resto = &codigo[inicio..];
            &resto[..resto.find("\n}\n").expect("o fim da função")]
        };
        // tratar_tecla: o evento do Ctrl sai antes do primeiro `return`.
        let tecla = fim_de_funcao("fn tratar_tecla(");
        let evento = tecla
            .find("teclado::evento_da_tecla(")
            .expect("tratar_tecla passa a tecla pela máquina do Ctrl");
        assert!(
            primeiro_return(tecla).is_none_or(|r| evento < r),
            "o Ctrl vem depois de um return de tratar_tecla"
        );
        // ao_apertar: clique desarma o Ctrl, antes do primeiro `return`.
        let apertar = fim_de_funcao("fn ao_apertar(");
        let mouse = apertar
            .find("teclado::EventoDoCtrl::Mouse")
            .expect("ao_apertar desarma o Ctrl");
        assert!(primeiro_return(apertar).is_none_or(|r| mouse < r));
        // ao_soltar: o Ctrl apertado no meio do arrasto e solto depois do botão não liga a cópia.
        let soltar = fim_de_funcao("fn ao_soltar(");
        let mouse = soltar
            .find("teclado::EventoDoCtrl::Mouse")
            .expect("ao_soltar desarma o Ctrl");
        assert!(primeiro_return(soltar).is_none_or(|r| mouse < r));
        // A roda da vista também desarma o Ctrl, na primeira linha do corpo.
        let roda = codigo
            .split("    ligar!(on_roda, |app, e, delta, x, y| {\n")
            .nth(1)
            .and_then(|r| r.split("\n    });\n").next())
            .expect("o on_roda da vista");
        assert!(
            roda.trim_start()
                .starts_with("passo_da_copia(e, teclado::EventoDoCtrl::Mouse);")
        );
        // A soltura e a perda de foco chegam à máquina; a troca vai para um temporizador zero.
        assert!(codigo.contains("app.on_tecla_solta(move |texto|"));
        assert!(codigo.contains("app.on_vista_perdeu_o_foco(move ||"));
        assert!(fim_de_funcao("fn ao_soltar_tecla(").contains("single_shot(Duration::ZERO"));
        // A janela: o foco da vista avisa a perda, e a tecla solta chega ao Slint.
        assert!(principal.contains("callback tecla-solta(string);"));
        assert!(principal.contains("callback vista-perdeu-o-foco();"));
        assert!(principal.contains("out property <bool> foco-na-vista: foco.has-focus;"));
        assert!(principal.contains("key-released(evento) => {"));
        assert!(principal.contains("changed has-focus => {"));
    }

    /// PR 4c: a trava da seta vem antes da seleção e da câmera, e o Esc cancela a seta antes da tecla do modo de edição.
    /// Prova de fonte, como a de Q e S.
    #[test]
    fn trava_da_seta_vem_antes_da_selecao_e_da_camera() {
        let codigo = include_str!("main.rs");
        let fim_de_funcao = |assinatura: &str| -> &str {
            let inicio = codigo
                .find(assinatura)
                .unwrap_or_else(|| panic!("{assinatura} não existe"));
            let resto = &codigo[inicio..];
            &resto[..resto.find("\n}\n").expect("o fim da função")]
        };
        let digitar = fim_de_funcao("fn ao_digitar(");
        let esc = digitar
            .find("cancelar_alca_do_corte()")
            .expect("o Esc cancela o arrasto da seta");
        let tecla = digitar
            .find("edicao_livre_ui::tecla(")
            .expect("ao_digitar chama edicao_livre_ui::tecla");
        assert!(esc < tecla, "o Esc da seta vem depois da tecla do modo");
        let soltar = fim_de_funcao("fn ao_soltar(");
        let trava = soltar
            .find("seta_cancelada")
            .expect("ao_soltar tem a trava da seta");
        for alvo in ["selecionar_caixa(", "clicar_em("] {
            let i = soltar
                .find(alvo)
                .unwrap_or_else(|| panic!("ao_soltar chama {alvo}"));
            assert!(trava < i, "a trava vem depois de {alvo}");
        }
        let mover = fim_de_funcao("fn ao_mover_o_ponteiro(");
        let trava = mover
            .find("seta_cancelada")
            .expect("ao_mover_o_ponteiro tem a trava da seta");
        let camera = mover
            .find("arrastar_camera_em(")
            .expect("ao_mover_o_ponteiro arrasta a câmera");
        assert!(trava < camera, "a trava vem depois da câmera");
        assert!(
            mover.contains("arrastar_alca_do_corte(pos, mods.ctrl)"),
            "o arrasto da alça não passa o Ctrl como giro fino"
        );
        // O aperto que pega a seta descarta o texto pendente do campo, antes de o arrasto começar.
        let apertar = fim_de_funcao("fn ao_apertar(");
        let pega = apertar
            .find("pegar_alca_do_corte(pos)")
            .expect("ao_apertar pega a seta");
        let bloco = &apertar[pega..];
        let bloco = &bloco[..bloco.find("\n    }\n").expect("o fim do bloco da seta")];
        assert!(
            bloco.contains("corte_3d::descartar_pendente("),
            "o aperto que pega a seta não descarta o texto pendente"
        );
        // O soltar perdido encerra o arrasto, para a parada e redesenha (o redesenhar já espelha a seta).
        let encerra = mover
            .find("soltar_alca_do_corte()")
            .expect("o soltar perdido encerra o arrasto");
        let perdido = &mover[encerra..];
        let perdido = &perdido[..perdido.find("} else {").expect("o ramo do soltar perdido")];
        assert!(
            perdido.contains("corte_3d::parar_parada(e)") && perdido.contains("redesenhar(app, e)"),
            "o soltar perdido não para a parada e redesenha depois de encerrar"
        );
        // Esc repetido com a trava e o botão esquerdo apertado não chega ao resto (a tecla repete sozinha).
        let engole = digitar
            .find("e.corte_3d.seta_cancelada && e.botoes.esquerdo")
            .expect("o Esc repetido com a trava é engolido");
        assert!(engole < tecla, "o Esc repetido vem depois da tecla do modo");
        // No `_` do ponteiro perdido, havendo arrasto da seta, a vista é redesenhada antes da caixa.
        let principal = fim_de_funcao("fn main(");
        let perdido = principal
            .find("e.botoes = Botoes::NENHUM;")
            .expect("o ponteiro perdido zera os botões");
        let arm = &principal[perdido..];
        let encerra = arm
            .find("soltar_alca_do_corte()")
            .expect("o ponteiro perdido encerra o arrasto da seta");
        let caixa = arm
            .find("definir_caixa(")
            .expect("o ponteiro perdido limpa a caixa");
        assert!(
            arm[encerra..caixa].contains("redesenhar(&app, e)"),
            "o ponteiro perdido não redesenha depois de encerrar a seta"
        );
    }

    /// 2E-6c (G): o `ao_digitar` chama `comando_de_grupo` com o Shift, e só sem Ctrl. Prova de fonte, como a de Q e S.
    #[test]
    fn g_chama_o_comando_de_grupo_com_shift_e_sem_ctrl() {
        let codigo = include_str!("main.rs");
        let inicio = codigo.find("fn ao_digitar(").expect("ao_digitar existe");
        let resto = &codigo[inicio..];
        let digitar = &resto[..resto.find("\n}\n").expect("o fim da função")];
        let chamada = digitar
            .find("edicao_livre_ui::comando_de_grupo(&e.projeto.sessao, texto, shift)")
            .expect("ao_digitar chama comando_de_grupo com o Shift");
        let condicao = &digitar[chamada..];
        let condicao = &condicao[..condicao.find(" {\n").expect("o corpo do if")];
        assert!(
            condicao.contains("&& !ctrl"),
            "o G vale com Ctrl: {condicao}"
        );
        assert!(
            digitar
                .contains("edicao_livre_ui::executar_comando_de_grupo(&mut e.projeto.sessao, c)"),
            "o G manda o comando para executar_comando_de_grupo"
        );
    }

    /// 2D-6c (Q e S): o `ao_digitar` só chama `ferramenta_da_letra` sem Ctrl, para o Ctrl+S ser o de salvar; e o
    /// `ao_mover_o_ponteiro` põe o Girar e a Escala na lista do arrasto que marca o primeiro ponto. Prova de fonte: cada
    /// corpo é lido até o fim da própria função.
    #[test]
    fn q_e_s_nao_trocam_com_ctrl_e_o_arrasto_do_girar_e_da_escala_esta_na_lista() {
        let codigo = include_str!("main.rs");
        let fim_de_funcao = |assinatura: &str| -> &str {
            let inicio = codigo
                .find(assinatura)
                .unwrap_or_else(|| panic!("{assinatura} não existe"));
            let resto = &codigo[inicio..];
            &resto[..resto.find("\n}\n").expect("o fim da função")]
        };
        // ao_digitar: a condição que chama ferramenta_da_letra tem `!ctrl`.
        let digitar = fim_de_funcao("fn ao_digitar(");
        let chamada = "if let Some(f) = edicao_livre_ui::ferramenta_da_letra(";
        let inicio = digitar
            .find(chamada)
            .expect("ao_digitar chama ferramenta_da_letra");
        let condicao = &digitar[inicio..];
        let condicao = &condicao[..condicao.find("\n    {\n").expect("o corpo do if")];
        assert!(
            condicao.contains("&& !ctrl"),
            "a letra de ferramenta vale com Ctrl: {condicao}"
        );
        // ao_mover_o_ponteiro: o Girar e a Escala estão na lista antes do arrasto.
        let mover = fim_de_funcao("fn ao_mover_o_ponteiro(");
        let arrasto = mover
            .find("e.projeto.sessao.arrastar_puxar(")
            .expect("o arrasto do Puxar, do Contorno, do Mover, do Girar e da Escala");
        let lista = &mover[..arrasto];
        assert!(lista.contains("Ferramenta::Girar"), "o Girar não arrasta");
        assert!(lista.contains("Ferramenta::Escala"), "a Escala não arrasta");
    }

    /// B2: todo overlay da raiz do `principal.slint` (uma linha `    if <tela>: Tela/Painel/Dialogo`) tem de estar na
    /// checagem `algum_dialogo_aberto`, que decide se a vista 3D e a planta recebem as teclas. Um diálogo novo sem a
    /// checagem falha aqui, em vez de deixar o Delete apagar o objeto atrás dele.
    #[test]
    fn todo_overlay_da_raiz_do_principal_esta_na_checagem_de_dialogo() {
        let principal = include_str!("../ui/principal.slint");
        let codigo = include_str!("main.rs");
        let inicio = codigo
            .find("fn algum_dialogo_aberto(")
            .expect("a checagem algum_dialogo_aberto existe");
        let corpo = &codigo[inicio..];
        let corpo = &corpo[..corpo.find("\n}\n").expect("fim da função")];
        let mut conferidos = 0;
        let mut faltam = Vec::new();
        for linha in principal.lines() {
            // Só os overlays da raiz: quatro espaços e um `if`, sem aninhamento.
            let Some(resto) = linha.strip_prefix("    if ") else {
                continue;
            };
            let Some((condicao, componente)) = resto.split_once(": ") else {
                continue;
            };
            let eh_dialogo = componente.contains("Dialogo")
                || componente.contains("Tela")
                || componente.contains("Painel");
            if !eh_dialogo {
                continue;
            }
            conferidos += 1;
            let flag = match condicao.split_once('.') {
                Some(("root", f)) => format!("app.get_{}()", f.replace('-', "_")),
                Some((global, f)) => format!("{global}>().get_{}()", f.replace('-', "_")),
                None => condicao.to_string(),
            };
            if !corpo.contains(&flag) {
                faltam.push(condicao.to_string());
            }
        }
        assert!(
            conferidos >= 20,
            "só {conferidos} overlays achados no principal.slint"
        );
        assert!(
            faltam.is_empty(),
            "overlays sem checagem de teclado: {faltam:?}"
        );
    }
}
