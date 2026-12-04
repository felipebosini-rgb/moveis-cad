//! Axiordos Arq: o programa. É o **único** pacote que conhece o Slint e o sistema
//! operacional (pasta de configuração, diálogo de arquivo, janela).
//!
//! O Slint cria o dispositivo wgpu; o `vista3d` desenha a cena numa textura e o Slint a
//! mostra como `Image`. Tudo o que decide o que acontece (câmera, seleção, fita, abas)
//! mora no pacote `editor`; aqui só se traduzem eventos e se espelha o estado na tela.

// No Windows, a versão de release é um programa de janela (sem a janela de console atrás).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod configuracao_disco;
mod formato;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use editor::bandejas::{self, TipoSelecao};
use editor::exemplo::projeto_de_exemplo;
use editor::{
    AcaoCamera, Botoes, Contexto, EsquemaMouse, Ferramenta, Item, Modificadores, Sessao,
    TipoProjecao, VistaPronta,
};
use slint::wgpu_30::{WGPUConfiguration, WGPUSettings};
use slint::{Color, ModelRc, SharedString, VecModel};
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
    sessao: Sessao,
    render: Option<Renderizador>,
    versao_da_cena: u64,
    sujo: bool,
    botoes: Botoes,
    cursor: (f64, f64),
    pressionado_em: (f64, f64),
    camera_arrastada: bool,
    caixa_inicio: Option<(f64, f64)>,
    ultimo_clique: Option<(Instant, (f64, f64))>,
    ultimo_meio: Option<Instant>,
    arquivo_de_configuracao: Option<PathBuf>,
    /// O que as bandejas mostram foi calculado para esta versão da cena e esta seleção.
    chave_das_bandejas: Option<(u64, Vec<Item>, Contexto)>,
    /// Opções do modo Realista (hora do sol, norte do projeto): preferência de vista, não do
    /// projeto. Qualidade de navegação; a imagem final fica para o PR 3.
    realista: OpcoesRealista,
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
        n => format!("{n} objetos selecionados"),
    }
}

/// Espelha as bandejas da direita (móvel selecionado, chapas, estrutura).
fn sincronizar_bandejas(app: &Janela, e: &mut Estado) {
    let chave = (
        e.sessao.versao_da_cena(),
        e.sessao.selecao().itens().collect::<Vec<_>>(),
        e.sessao.selecao().contexto(),
    );
    if e.chave_das_bandejas.as_ref() == Some(&chave) {
        return;
    }
    let (projeto, selecao) = (e.sessao.projeto(), e.sessao.selecao());
    let resumo = bandejas::resumo_da_selecao(projeto, selecao);
    app.set_sel_tipo(match resumo.tipo {
        TipoSelecao::Nada => 0,
        TipoSelecao::Movel => 1,
        TipoSelecao::Chapa => 2,
        TipoSelecao::Decoracao => 3,
        TipoSelecao::Varios => 4,
    });
    app.set_sel_rotulo(
        match resumo.tipo {
            TipoSelecao::Nada | TipoSelecao::Movel => "MÓVEL SELECIONADO",
            TipoSelecao::Chapa => "CHAPA SELECIONADA",
            TipoSelecao::Decoracao => "DECORAÇÃO SELECIONADA",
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
    let s = &e.sessao;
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
    app.set_realista_hora(hora_em_texto(&e.realista).into());
    app.set_realista_norte(format!("{}°", e.realista.sol.norte_graus.round() as i32).into());
    app.set_aba_ativa(match s.abas().ativa() {
        editor::Aba::Planta => 0,
        editor::Aba::Vista3d => 1,
    });
    app.set_dividida(s.abas().dividida());
    app.set_pode_desfazer(s.pode_desfazer());
    app.set_pode_refazer(s.pode_refazer());
    app.set_esquema(indice_do_esquema(s.esquema()));
    if s.ferramenta() == Ferramenta::FitaMetrica {
        app.set_medida_texto(s.fita().texto_digitado().into());
    } else {
        app.set_medida_texto("".into());
    }
    sincronizar_bandejas(app, e);
}

/// Pede um quadro novo.
fn redesenhar(app: &Janela, e: &mut Estado) {
    e.sujo = true;
    sincronizar(app, e);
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
    e.sessao
        .definir_escala(f64::from(app.window().scale_factor()));
}

fn ao_mover_o_ponteiro(app: &Janela, e: &mut Estado, pos: (f64, f64), mods: Modificadores) {
    atualizar_escala(app, e);
    let k = e.sessao.escala();
    let (dx, dy) = (pos.0 - e.cursor.0, pos.1 - e.cursor.1);
    e.cursor = pos;
    let tem_botao = e.botoes.esquerdo || e.botoes.meio || e.botoes.direito;
    if tem_botao && (dx != 0.0 || dy != 0.0) {
        let botoes = e.botoes;
        let acao = e.sessao.arrastar_camera(botoes, mods, dx, dy);
        if acao != AcaoCamera::Nada {
            e.camera_arrastada = true;
            definir_caixa(app, None, pos);
            e.caixa_inicio = None;
            redesenhar(app, e);
            return;
        }
        let selecionando = botoes.esquerdo
            && !botoes.meio
            && !e.camera_arrastada
            && e.sessao.ferramenta() == Ferramenta::Selecionar;
        if selecionando {
            let d = ((pos.0 - e.pressionado_em.0).powi(2) + (pos.1 - e.pressionado_em.1).powi(2))
                .sqrt();
            if e.caixa_inicio.is_some() || d > LIMIAR_DE_ARRASTO * k {
                let inicio = *e.caixa_inicio.get_or_insert(e.pressionado_em);
                definir_caixa(app, Some(inicio), pos);
            }
        }
    }
    if e.sessao.ferramenta() == Ferramenta::FitaMetrica {
        e.sessao.fita_mover(pos.0, pos.1);
        redesenhar(app, e);
    }
}

fn ao_apertar(app: &Janela, e: &mut Estado, botao: i32, pos: (f64, f64)) {
    match botao {
        0 => e.botoes.esquerdo = true,
        1 => e.botoes.meio = true,
        2 => e.botoes.direito = true,
        _ => return,
    }
    e.pressionado_em = pos;
    e.cursor = pos;
    e.caixa_inicio = None;
    if botao == 1 {
        let agora = Instant::now();
        if e.ultimo_meio
            .is_some_and(|t| agora.duration_since(t) < DUPLO_CLIQUE)
        {
            if e.sessao.duplo_clique_do_meio() != AcaoCamera::Nada {
                redesenhar(app, e);
            }
            e.ultimo_meio = None;
        } else {
            e.ultimo_meio = Some(agora);
        }
    }
}

fn ao_soltar(app: &Janela, e: &mut Estado, botao: i32, pos: (f64, f64), mods: Modificadores) {
    match botao {
        0 => e.botoes.esquerdo = false,
        1 => e.botoes.meio = false,
        2 => e.botoes.direito = false,
        _ => return,
    }
    if botao == 0 && !e.camera_arrastada {
        if let Some(inicio) = e.caixa_inicio.take() {
            e.sessao.selecionar_caixa(inicio, pos, mods);
            definir_caixa(app, None, pos);
        } else {
            let id = id_sob_o_cursor(e, pos);
            let agora = Instant::now();
            // Duplo clique só vale com a ferramenta de seleção: com a fita, dois cliques
            // rápidos (por exemplo, encadeando medidas) são dois pontos.
            let k = e.sessao.escala();
            let duplo = e.sessao.ferramenta() == Ferramenta::Selecionar
                && e.ultimo_clique.is_some_and(|(t, p)| {
                    agora.duration_since(t) < DUPLO_CLIQUE
                        && ((p.0 - pos.0).powi(2) + (p.1 - pos.1).powi(2)).sqrt() < 6.0 * k
                });
            if duplo {
                e.ultimo_clique = None;
                e.sessao.duplo_clique(id);
            } else {
                e.ultimo_clique = Some((agora, pos));
                e.sessao.clicar(id, mods);
            }
        }
        redesenhar(app, e);
    }
    if !(e.botoes.esquerdo || e.botoes.meio || e.botoes.direito) {
        e.camera_arrastada = false;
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
    let digitando = e.sessao.ferramenta() == Ferramenta::FitaMetrica
        && !e.sessao.fita().texto_digitado().is_empty();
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
    let eh = |alvos: &[&str]| alvos.contains(&texto);
    if ctrl && eh(&["z", "\u{1a}"]) {
        if shift {
            e.sessao.refazer();
        } else {
            e.sessao.desfazer();
        }
    } else if ctrl && eh(&["y", "\u{19}"]) {
        e.sessao.refazer();
    } else if eh(&["\u{1b}"]) {
        e.sessao.tecla_esc();
    } else if let Some(atalho) = atalho_de_ferramenta(e, texto, ctrl, shift) {
        match atalho {
            Atalho::Ferramenta(f) => e.sessao.definir_ferramenta(f),
            Atalho::EnquadrarTudo => e.sessao.enquadrar_tudo(),
        }
    } else if e.sessao.ferramenta() == Ferramenta::FitaMetrica {
        if eh(&["\u{8}", "\u{7f}"]) {
            e.sessao.fita_apagar();
        } else if eh(&["\n", "\r"]) {
            let _ = e.sessao.fita_enter();
        } else {
            for c in texto.chars().filter(|c| !ctrl && !c.is_control()) {
                e.sessao.fita_digitar(c);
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
async fn escolher_modelo() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Importar decoração")
        .add_filter("Modelos 3D", &["glb", "gltf", "obj", "dae", "3ds"])
        .pick_file()
        .await
        .map(|arquivo| arquivo.path().to_path_buf())
}

/// Importa o modelo do arquivo `caminho` como decoração.
fn importar_decoracao(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    let nome = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match std::fs::read(&caminho) {
        Err(erro) => e
            .sessao
            .definir_mensagem(format!("Não foi possível ler {nome}: {erro}")),
        Ok(bytes) => {
            let pasta = caminho
                .parent()
                .map_or_else(|| PathBuf::from("."), PathBuf::from);
            let recursos = importador::recursos::RecursosDaPasta::nova(pasta);
            if e.sessao
                .importar_decoracao(&bytes, &nome, &recursos)
                .is_ok()
            {
                e.sessao.enquadrar_tudo();
            }
        }
    }
    redesenhar(app, e);
}

fn main() {
    let configuracao_arquivo = configuracao_disco::caminho_do_arquivo();
    let configuracao = configuracao_disco::carregar(configuracao_arquivo.as_deref());
    let primeira_abertura = configuracao.e_primeira_abertura();
    let sessao = Sessao::com_projeto(projeto_de_exemplo()).com_configuracao(configuracao);

    slint::BackendSelector::new()
        .require_wgpu_30(WGPUConfiguration::Automatic(WGPUSettings::default()))
        .select()
        .unwrap_or_else(|erro| {
            eprintln!("Não foi possível iniciar a vista 3D (wgpu): {erro}");
            std::process::exit(1);
        });

    let app = Janela::new().expect("Não foi possível criar a janela");
    let estado: Compartilhado = Rc::new(RefCell::new(Estado {
        sessao,
        render: None,
        versao_da_cena: 0,
        sujo: true,
        botoes: Botoes::NENHUM,
        cursor: (0.0, 0.0),
        pressionado_em: (0.0, 0.0),
        camera_arrastada: false,
        caixa_inicio: None,
        ultimo_clique: None,
        ultimo_meio: None,
        arquivo_de_configuracao: configuracao_arquivo,
        chave_das_bandejas: None,
        realista: OpcoesRealista::default(),
    }));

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
                        e.versao_da_cena = 0;
                        e.sujo = true;
                    }
                }
                slint::RenderingState::BeforeRendering => {
                    let Some(app) = fraco.upgrade() else { return };
                    desenhar_quadro(&app, &mut estado.borrow_mut());
                }
                slint::RenderingState::RenderingTeardown => {
                    estado.borrow_mut().render = None;
                }
                _ => {}
            })
            .expect("Não foi possível registrar o desenho da vista 3D");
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

    ligar!(on_ponteiro, |app,
                         e,
                         botao,
                         tipo,
                         x,
                         y,
                         shift,
                         ctrl,
                         alt| {
        let pos = (f64::from(x), f64::from(y));
        let mods = Modificadores { shift, ctrl, alt };
        match tipo {
            0 => ao_apertar(&app, e, botao, pos),
            1 => ao_soltar(&app, e, botao, pos, mods),
            2 => ao_mover_o_ponteiro(&app, e, pos, mods),
            _ => {
                e.botoes = Botoes::NENHUM;
                e.camera_arrastada = false;
                e.caixa_inicio = None;
                definir_caixa(&app, None, pos);
            }
        }
    });
    ligar!(on_roda, |app, e, delta, x, y| {
        let passos = (f64::from(delta) / PIXELS_POR_PASSO).clamp(-5.0, 5.0);
        e.sessao.roda(passos, (f64::from(x), f64::from(y)));
        redesenhar(&app, e);
    });
    ligar!(on_tecla, |app, e, texto, ctrl, shift| {
        ao_digitar(&app, e, texto.as_str(), ctrl, shift);
    });
    ligar!(on_escolher_ferramenta, |app, e, id| {
        // As ferramentas que ainda não existem aparecem desabilitadas e não chegam aqui.
        if let Some(f) = formato::ferramenta_do_id(id.as_str()) {
            e.sessao.definir_ferramenta(f);
            redesenhar(&app, e);
        }
    });
    ligar!(on_escolher_vista, |app, e, i| {
        e.sessao.definir_vista(vista_da_tela(i));
        redesenhar(&app, e);
    });
    ligar!(on_alternar_projecao, |app, e| {
        e.sessao.alternar_projecao();
        redesenhar(&app, e);
    });
    ligar!(on_enquadrar_tudo, |app, e| {
        e.sessao.enquadrar_tudo();
        redesenhar(&app, e);
    });
    ligar!(on_enquadrar_selecao, |app, e| {
        e.sessao.enquadrar_selecao();
        redesenhar(&app, e);
    });
    ligar!(on_escolher_modo, |app, e, i| {
        e.sessao.definir_modo_vista(modo_da_tela(i));
        redesenhar(&app, e);
    });
    ligar!(on_ajustar_hora, |app, e, delta| {
        if let OrigemDoSol::Geografica(l) = &mut e.realista.sol.origem {
            l.hora_local = (l.hora_local + f64::from(delta)).rem_euclid(24.0);
        }
        redesenhar(&app, e);
    });
    ligar!(on_ajustar_norte, |app, e, delta| {
        e.realista.sol.norte_graus =
            (e.realista.sol.norte_graus + f64::from(delta)).rem_euclid(360.0);
        redesenhar(&app, e);
    });
    ligar!(on_escolher_aba, |app, e, i| {
        e.sessao.abas_mut().selecionar(if i == 0 {
            editor::Aba::Planta
        } else {
            editor::Aba::Vista3d
        });
        redesenhar(&app, e);
    });
    ligar!(on_alternar_divisao, |app, e| {
        e.sessao.abas_mut().alternar_divisao();
        redesenhar(&app, e);
    });
    // O diálogo de arquivo roda no executor do Slint, fora de qualquer empréstimo do estado
    // (ver `escolher_modelo`). Enquanto ele está aberto, um segundo pedido é ignorado.
    {
        let estado = Rc::clone(&estado);
        let fraco = app.as_weak();
        let dialogo_aberto = Rc::new(Cell::new(false));
        app.on_importar(move || {
            if dialogo_aberto.replace(true) {
                return;
            }
            let estado = Rc::clone(&estado);
            let fraco = fraco.clone();
            let aberto_no_futuro = Rc::clone(&dialogo_aberto);
            let lancado = slint::spawn_local(async move {
                let escolhido = escolher_modelo().await;
                aberto_no_futuro.set(false);
                if let (Some(caminho), Some(app)) = (escolhido, fraco.upgrade()) {
                    importar_decoracao(&app, &mut estado.borrow_mut(), caminho);
                }
            });
            if lancado.is_err() {
                // Sem laço de eventos não há diálogo: nada a fazer, e o botão volta a valer.
                dialogo_aberto.set(false);
            }
        });
    }
    ligar!(on_desfazer, |app, e| {
        e.sessao.desfazer();
        redesenhar(&app, e);
    });
    ligar!(on_refazer, |app, e| {
        e.sessao.refazer();
        redesenhar(&app, e);
    });
    ligar!(on_medida_editada, |app, e, texto| {
        e.sessao.fita_definir_texto(texto.as_str());
        redesenhar(&app, e);
    });
    ligar!(on_medida_aceita, |app, e, texto| {
        e.sessao.fita_definir_texto(texto.as_str());
        let _ = e.sessao.fita_enter();
        redesenhar(&app, e);
    });
    ligar!(on_escolher_esquema, |app, e, i| {
        let configuracao = e.sessao.escolher_esquema(esquema_da_tela(i)).clone();
        if let Some(caminho) = &e.arquivo_de_configuracao
            && let Err(erro) = configuracao_disco::gravar(caminho, &configuracao)
        {
            e.sessao
                .definir_mensagem(format!("Não foi possível gravar a configuração: {erro}"));
        }
        app.set_mostrar_escolha(false);
        sincronizar(&app, e);
    });
    ligar!(on_sair, |app, e| {
        let _ = (&app, &e);
        let _ = slint::quit_event_loop();
    });

    app.run().expect("Falha ao executar a janela");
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
        sessao,
        render,
        versao_da_cena,
        sujo,
        realista,
        ..
    } = e;
    let Some(render) = render.as_mut() else {
        return;
    };
    if !*sujo && render.tamanho() == Some((largura, altura)) {
        return;
    }
    sessao.definir_escala(f64::from(app.window().scale_factor()));
    sessao.definir_viewport(f64::from(largura), f64::from(altura));
    let camera = sessao.camera_vista();
    let versao = sessao.versao_da_cena();
    if versao != *versao_da_cena {
        render.definir_cena(sessao.cena(), camera.alvo);
        *versao_da_cena = versao;
    }
    let selecionados = sessao.ids_destacados();
    let anotacoes = sessao.anotacoes();
    let textura = render.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: sessao.modo_vista(),
            selecionados: &selecionados,
            anotacoes: &anotacoes,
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
}

#[cfg(test)]
mod testes {
    use super::*;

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
}
