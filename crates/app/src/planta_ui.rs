//! A aba **Planta** do programa (etapa 5D-1): liga a lógica do `editor::planta` ao renderizador 2D
//! do `vista3d` e ao Slint.
//!
//! O que mora aqui:
//!
//! - [`EstadoDaPlanta`]: o renderizador 2D (criado quando o Slint entrega o dispositivo wgpu), o
//!   conversor do `Quadro` em primitivas, a escolha da vista inicial por projeto e o relógio do
//!   duplo clique do botão do meio.
//! - Os **rótulos** da tela ([`Rotulos`]): a escala (`1:19`), as coordenadas do cursor, o pedido e as
//!   últimas mensagens da linha de comando, as opções do pedido, os modos, o estado dos botões e os
//!   campos da entrada dinâmica; [`espelhar`] escreve na janela só o que mudou.
//! - A **entrada**: o ponteiro e a roda chegam em pixels físicos e vão para a [`Sessao`]
//!   (`Sessao::planta_com`): botão do meio desloca, roda dá zoom no cursor, duplo clique do meio
//!   enquadra tudo (o esquema de mouse da configuração decide), o clique esquerdo marca o ponto
//!   capturado do comando ativo e o direito é Enter (5D-2). O teclado chega já roteado
//!   ([`crate::teclado`]): [`EstadoDaPlanta::destino`], [`EstadoDaPlanta::linha_enter`] e
//!   [`EstadoDaPlanta::tecla`]; os botões, por [`EstadoDaPlanta::acionar`] (o mesmo caminho da linha
//!   de comando).
//! - O **seletor** de vista (planta, elevação N/S/L/O, corte, detalhe do móvel, desenho livre).
//!
//! Tudo o que decide (sem janela e sem GPU) é função das estruturas daqui e do `editor`, e tem
//! teste; o que toca a GPU é uma chamada só ([`EstadoDaPlanta::desenhar`]).

use std::time::{Duration, Instant};

use editor::planta::TeclaDeComando;
use editor::planta::desenho2d::{ConversorDeQuadro, OpcoesDoDesenho, PIXELS_POR_MM};
use editor::planta::ponto_tecnico::TIPOS_DE_PONTO;
use editor::planta::{
    BotaoDoMouse, Ferramenta2D, ModoAlternavel, OpcaoDeVista, TipoDeLinha, Verbo,
};
use editor::{Contexto, Item, Modificadores, Sessao};
use modelo::{Id, Movel, Ponto2D};
use vista3d::desenho2d::{Cena2D, Janela2D, Renderizador2D};

use slint::{ModelRc, SharedString, VecModel};

use crate::formato;
use crate::planta_botoes::{self, Alvo, EstadoDoBotao};
use crate::teclado::Destino;

/// Quantas linhas de mensagem a tela recebe (a linha de comando guarda 500; a tela rola estas).
pub const LINHAS_NA_TELA: usize = 60;

/// Tempo máximo entre dois cliques do botão do meio para valer como duplo clique.
pub const DUPLO_CLIQUE: Duration = Duration::from_millis(400);
/// Pixels de rolagem do Slint por passo de roda (uma "marca" da roda vale 60 px no Slint).
pub const PIXELS_POR_PASSO: f64 = 60.0;

/// O botão do Slint (0 esquerdo, 1 meio, 2 direito) no botão do editor.
pub fn botao_do_slint(botao: i32) -> Option<BotaoDoMouse> {
    match botao {
        0 => Some(BotaoDoMouse::Esquerdo),
        1 => Some(BotaoDoMouse::Meio),
        2 => Some(BotaoDoMouse::Direito),
        _ => None,
    }
}

/// Os passos de zoom de uma rolagem do Slint (positiva aproxima), de -5 a 5.
pub fn passos_da_roda(delta: f64) -> f64 {
    if delta.is_finite() {
        (delta / PIXELS_POR_PASSO).clamp(-5.0, 5.0)
    } else {
        0.0
    }
}

/// O tamanho da área da planta em pixels físicos, como a janela informa (inteiros que podem vir
/// negativos ou zerados enquanto a aba está escondida). `None` quando não há o que desenhar.
pub fn tamanho_da_area(largura: i32, altura: i32) -> Option<(u32, u32)> {
    (largura > 0 && altura > 0).then_some((largura as u32, altura as u32))
}

/// O rótulo da escala: `1:19` (a escala de impressão que o zoom de agora daria a 96 dpi), ou
/// `5:1` quando se amplia. `unidades_por_pixel` é da vista (pixels físicos, mm do desenho);
/// `escala_da_tela`, os pixels físicos por pixel lógico.
pub fn rotulo_da_escala(unidades_por_pixel: f64, escala_da_tela: f64) -> String {
    let k = if escala_da_tela.is_finite() && escala_da_tela > 0.0 {
        escala_da_tela
    } else {
        1.0
    };
    if !(unidades_por_pixel.is_finite() && unidades_por_pixel > 0.0) {
        return "Escala –".to_owned();
    }
    // Milímetros do desenho por pixel lógico, e quantos pixels lógicos cabem num mm de papel.
    let n = unidades_por_pixel * k * PIXELS_POR_MM;
    if n >= 1.0 {
        format!("Escala 1:{}", formato::mm(n.round()))
    } else {
        format!("Escala {}:1", formato::mm(1.0 / n))
    }
}

/// As coordenadas do cursor para a barra de baixo (mm, no jeito brasileiro).
pub fn rotulo_do_cursor(cursor: Option<Ponto2D>) -> String {
    match cursor {
        Some(c) if c.x.is_finite() && c.y.is_finite() => {
            format!("X {}   Y {}  mm", formato::mm(c.x), formato::mm(c.y))
        }
        _ => String::new(),
    }
}

/// O seletor de desenho da Planta: os nomes ("Desenho livre" e as vistas de corte gravadas, na ordem de
/// `Planta::vistas_de_corte`) e a posição do escolhido. Sem vista gravada, a lista sai vazia e o seletor não aparece.
pub fn seletor_de_desenhos(sessao: &Sessao) -> (Vec<String>, i32) {
    let vistas = editor::planta::Planta::vistas_de_corte(sessao.projeto());
    if vistas.is_empty() {
        return (Vec::new(), 0);
    }
    let atual = sessao
        .planta()
        .desenho_escolhido()
        .and_then(|id| vistas.iter().position(|(v, _)| *v == id))
        .map_or(0, |i| i + 1);
    let nomes = std::iter::once("Desenho livre".to_owned())
        .chain(vistas.into_iter().map(|(_, nome)| nome))
        .collect();
    (nomes, atual as i32)
}

/// O seletor de instalações da planta: as opções de `InstalacoesNaPlanta::opcoes` e a em vigor. Só
/// aparece na vista Planta (não no corte, na elevação nem no desenho livre).
pub fn seletor_de_instalacoes(sessao: &Sessao) -> Option<(Vec<String>, i32)> {
    let planta = sessao.planta();
    if OpcaoDeVista::de(&planta.que_mostrar()) != OpcaoDeVista::Planta {
        return None;
    }
    let projeto = sessao.projeto();
    let em_vigor = planta.instalacoes(projeto);
    let opcoes = editor::InstalacoesNaPlanta::opcoes(projeto);
    let atual = opcoes.iter().position(|o| *o == em_vigor).unwrap_or(0);
    let nomes = opcoes.iter().map(|o| o.rotulo().to_owned()).collect();
    Some((nomes, atual as i32))
}

/// A faixa da Comanda: as teclas do interruptor em curso e a em vigor (a tecla que a Comanda guarda).
/// `None` sem a Comanda ativa. "Tecla nova" é a tecla que o interruptor ainda não tem.
pub fn seletor_de_teclas(sessao: &Sessao) -> Option<(Vec<String>, i32)> {
    let planta = sessao.planta();
    let em_curso = planta.comanda_em_curso()?;
    let teclas = planta.teclas_da_comanda(sessao.projeto());
    if teclas.is_empty() {
        return None;
    }
    let atual = teclas
        .iter()
        .position(|t| *t == em_curso.tecla)
        .unwrap_or(0);
    let nomes = teclas
        .iter()
        .map(|t| match t {
            None => "Tecla nova".to_owned(),
            Some(letra) => format!("Tecla {letra}"),
        })
        .collect();
    Some((nomes, atual as i32))
}

/// Grava na caixa "Tecla" o índice que vale no editor (mesmo que igual): a caixa nunca mostra opção que não vale.
pub fn regravar_tecla_da_comanda(app: &crate::Janela, sessao: &Sessao) {
    if let Some((_, atual)) = seletor_de_teclas(sessao) {
        app.set_planta_tecla_da_comanda(atual);
    }
}

/// Escreve na janela o que mudou desde `anterior`: a barra de baixo, a linha de comando, os modos,
/// os botões e os campos da entrada dinâmica. As listas só são trocadas quando mudam (trocar o
/// modelo recria os itens).
pub fn espelhar(
    app: &crate::Janela,
    r: &Rotulos,
    anterior: Option<&Rotulos>,
    versao_das_linhas: &mut i32,
) {
    use crate::{BotaoPlantaUi, CampoPlantaUi, LinhaPlantaUi, OpcaoPlantaUi};
    macro_rules! se_mudou {
        ($campo:ident, $corpo:expr) => {
            if anterior.is_none_or(|a| a.$campo != r.$campo) {
                $corpo
            }
        };
    }
    se_mudou!(opcao, app.set_planta_vista(r.opcao));
    se_mudou!(
        desenhos,
        app.set_planta_desenhos(ModelRc::new(VecModel::from(
            r.desenhos
                .iter()
                .map(|n| SharedString::from(n.as_str()))
                .collect::<Vec<_>>(),
        )))
    );
    se_mudou!(instalacoes, {
        let (nomes, atual) = r.instalacoes.clone().unwrap_or_default();
        app.set_planta_instalacoes(ModelRc::new(VecModel::from(
            nomes
                .iter()
                .map(|n| SharedString::from(n.as_str()))
                .collect::<Vec<_>>(),
        )));
        app.set_planta_instalacao(atual);
    });
    se_mudou!(comanda, {
        let (nomes, atual) = r.comanda.clone().unwrap_or_default();
        app.set_planta_comanda_ativa(r.comanda.is_some());
        app.set_planta_teclas_da_comanda(ModelRc::new(VecModel::from(
            nomes
                .iter()
                .map(|n| SharedString::from(n.as_str()))
                .collect::<Vec<_>>(),
        )));
        app.set_planta_tecla_da_comanda(atual);
    });
    se_mudou!(desenho_atual, app.set_planta_desenho_atual(r.desenho_atual));
    se_mudou!(escala, app.set_planta_escala(r.escala.as_str().into()));
    se_mudou!(cursor, app.set_planta_cursor(r.cursor.as_str().into()));
    se_mudou!(aviso, app.set_planta_aviso(r.aviso.as_str().into()));
    se_mudou!(prompt, app.set_planta_prompt(r.prompt.as_str().into()));
    se_mudou!(comando, app.set_planta_comando(r.comando.as_str().into()));
    se_mudou!(linhas, {
        *versao_das_linhas = versao_das_linhas.wrapping_add(1);
        app.set_planta_linhas(ModelRc::new(VecModel::from(
            r.linhas
                .iter()
                .map(|l| LinhaPlantaUi {
                    tipo: l.tipo,
                    texto: l.texto.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )));
        app.set_planta_linhas_versao(*versao_das_linhas);
    });
    se_mudou!(
        opcoes,
        app.set_planta_opcoes_pedido(ModelRc::new(VecModel::from(
            r.opcoes
                .iter()
                .map(|o| OpcaoPlantaUi {
                    rotulo: o.rotulo.as_str().into(),
                    letra: o.letra.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )))
    );
    se_mudou!(
        modos,
        app.set_planta_modos(ModelRc::new(VecModel::from(r.modos.to_vec())))
    );
    se_mudou!(
        desenhados,
        app.set_planta_desenhados(ModelRc::new(VecModel::from(
            r.desenhados
                .iter()
                .map(|b| BotaoPlantaUi {
                    rotulo: SharedString::default(),
                    habilitado: b.habilitado,
                    ativo: b.ativo,
                })
                .collect::<Vec<_>>(),
        )))
    );
    se_mudou!(
        extras,
        app.set_planta_extras(ModelRc::new(VecModel::from(
            r.extras
                .iter()
                .zip(planta_botoes::extras())
                .map(|(b, f)| BotaoPlantaUi {
                    rotulo: f.rotulo().into(),
                    habilitado: b.habilitado,
                    ativo: b.ativo,
                })
                .collect::<Vec<_>>(),
        )))
    );
    se_mudou!(
        campos,
        app.set_planta_campos(ModelRc::new(VecModel::from(
            r.campos
                .iter()
                .map(|c| CampoPlantaUi {
                    rotulo: c.rotulo.as_str().into(),
                    valor: c.valor.as_str().into(),
                    ativo: c.ativo,
                    travado: c.travado,
                })
                .collect::<Vec<_>>(),
        )))
    );
    se_mudou!(cursor_px, {
        app.set_planta_cursor_valido(r.cursor_px.is_some());
        let (x, y) = r.cursor_px.unwrap_or((0, 0));
        // Pixels físicos da área; a janela converte (1 phx).
        app.set_planta_cursor_x(x);
        app.set_planta_cursor_y(y);
    });
    se_mudou!(ponto_novo, {
        app.set_planta_ponto_ativo(r.ponto_novo.is_some());
        match &r.ponto_novo {
            None => app.set_planta_ponto_aviso("".into()),
            Some((tipo, altura)) => {
                app.set_planta_ponto_tipos(ModelRc::new(VecModel::from(
                    TIPOS_DE_PONTO
                        .iter()
                        .map(|t| SharedString::from(t.nome()))
                        .collect::<Vec<_>>(),
                )));
                // A faixa acabou de abrir, ou trocou de tipo em relação ao quadro anterior: a altura é a da planta.
                let anterior_ponto = anterior.and_then(|a| a.ponto_novo.as_ref());
                let abriu = anterior_ponto.is_none();
                let mudou_o_tipo = anterior_ponto.is_some_and(|(t, _)| t != tipo);
                app.set_planta_ponto_tipo(*tipo);
                // A pessoa pode estar digitando a altura: sem abrir nem trocar o tipo, o campo só recebe o
                // texto se o que ele diz é outro valor (texto inválido conta como "sem altura").
                let diz_o_mesmo = match ler_altura_do_ponto(app.get_planta_ponto_altura().as_str())
                {
                    Ok(valor) => valor.map(crate::obra_ui::mm_em_texto) == *altura,
                    Err(()) => altura.is_none(),
                };
                if abriu || mudou_o_tipo || !diz_o_mesmo {
                    app.set_planta_ponto_altura(altura.clone().unwrap_or_default().into());
                    // Escrever no campo limpa o aviso; sem escrita, o aviso fica como está.
                    app.set_planta_ponto_aviso("".into());
                }
            }
        }
    });
}

/// Uma linha da lista de mensagens da linha de comando, como a tela a mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDaTela {
    /// 0 eco do que foi digitado, 1 pedido, 2 informação, 3 aviso, 4 erro.
    pub tipo: i32,
    pub texto: String,
}

/// Uma opção do pedido de agora, para a tela mostrar como botão.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoDaTela {
    pub rotulo: String,
    /// A letra que se digita para escolher a opção.
    pub letra: String,
}

/// Um campo da entrada dinâmica (comprimento, ângulo) junto do cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampoDaTela {
    pub rotulo: String,
    pub valor: String,
    pub ativo: bool,
    pub travado: bool,
}

/// O que a janela mostra da planta além da imagem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rotulos {
    /// A posição da opção do seletor (índice de [`OpcaoDeVista::TODAS`]).
    pub opcao: i32,
    pub escala: String,
    pub cursor: String,
    pub aviso: String,
    /// O pedido da linha de comando (`Comando:`, `Próximo ponto ou [Desfazer]:`).
    pub prompt: String,
    /// As últimas mensagens da linha de comando, da mais antiga à mais nova.
    pub linhas: Vec<LinhaDaTela>,
    /// As opções do pedido, como botões.
    pub opcoes: Vec<OpcaoDaTela>,
    /// O nome do comando em andamento ("" sem comando).
    pub comando: String,
    /// ORTO, POLAR, CAPTURA, GRADE, SALTO, DIN ([`planta_botoes::MODOS`]).
    pub modos: [bool; 6],
    /// Os botões desenhados na paleta ([`planta_botoes::IDS_DESENHADOS`]).
    pub desenhados: Vec<EstadoDoBotao>,
    /// Os botões da faixa PLANTA 2D ([`planta_botoes::extras`]).
    pub extras: Vec<EstadoDoBotao>,
    /// O seletor de desenho: "Desenho livre" e as vistas de corte gravadas (vazio quando não há vista, e o
    /// seletor não aparece). `desenho_atual` é a posição na lista (0 = o desenho livre).
    pub desenhos: Vec<String>,
    pub desenho_atual: i32,
    /// A entrada dinâmica: os campos junto do cursor.
    pub campos: Vec<CampoDaTela>,
    /// Onde o cursor está, em pixels físicos da área (para posicionar os campos).
    pub cursor_px: Option<(i32, i32)>,
    /// A faixa do ponto de instalação: só com a ferramenta PTO ligada. O tipo é o índice em
    /// `TIPOS_DE_PONTO` e a altura, texto em mm (`None` é A DEFINIR).
    pub ponto_novo: Option<(i32, Option<String>)>,
    /// O seletor de instalações da planta: (opções, a em vigor). `None` esconde o seletor (fora da
    /// vista Planta, na aba Prancha).
    pub instalacoes: Option<(Vec<String>, i32)>,
    /// A faixa da Comanda: (teclas, a em vigor). `None` sem a Comanda ativa (ver [`seletor_de_teclas`]).
    pub comanda: Option<(Vec<String>, i32)>,
}

/// O que muda de aba para aba nos [`Rotulos`]: o resto sai da [`Planta`] (a da aba Planta ou a da
/// aba Prancha, que reaproveita a linha de comando).
#[derive(Clone, Debug, Default)]
pub struct DadosDosRotulos {
    pub opcao: i32,
    pub escala: String,
    pub cursor: String,
    pub aviso: String,
    /// Os campos da entrada dinâmica do quadro (só valem com ponto de partida).
    pub campos: Vec<editor::planta::modos::CampoDinamico>,
    pub cursor_px: Option<(i32, i32)>,
    /// O seletor de desenho (ver [`Rotulos::desenhos`]).
    pub desenhos: Vec<String>,
    pub desenho_atual: i32,
    /// O seletor de instalações (ver [`Rotulos::instalacoes`]).
    pub instalacoes: Option<(Vec<String>, i32)>,
    /// A faixa da Comanda (ver [`Rotulos::comanda`]).
    pub comanda: Option<(Vec<String>, i32)>,
}

/// A faixa do ponto de instalação: só com o comando PTO ativo. O tipo e a altura saem de
/// `construcao().ponto`, a mesma fonte que a linha de comando usa.
fn ponto_novo_da_planta(planta: &editor::planta::Planta) -> Option<(i32, Option<String>)> {
    if planta.comando_ativo() != Some(Verbo::PontoDeInstalacao) {
        return None;
    }
    let ponto = planta.construcao().ponto;
    let indice = TIPOS_DE_PONTO
        .iter()
        .position(|t| *t == ponto.tipo)
        .unwrap_or(0);
    Some((indice as i32, ponto.altura.map(crate::obra_ui::mm_em_texto)))
}

/// A altura digitada na faixa do ponto, em mm: vazio é `None` (A DEFINIR); um número de 0 a 20 000
/// (vírgula ou unidade, como em `ler_posicao`) é `Some`; o resto é `Err`.
pub(crate) fn ler_altura_do_ponto(texto: &str) -> Result<Option<f64>, ()> {
    let texto = texto.trim();
    if texto.is_empty() {
        return Ok(None);
    }
    let altura = editor::ler_posicao(texto).map_err(|_| ())?;
    if altura.is_finite()
        && (0.0..=editor::planta::maquina::limites::ALTURA_DO_PONTO.1).contains(&altura)
    {
        Ok(Some(altura))
    } else {
        Err(())
    }
}

/// Os rótulos que a janela mostra, de uma [`Planta`] (a linha de comando, os modos, os botões).
pub fn rotulos_da_planta(
    planta: &editor::planta::Planta,
    so_leitura: bool,
    d: DadosDosRotulos,
) -> Rotulos {
    Rotulos {
        opcao: d.opcao,
        escala: d.escala,
        cursor: d.cursor,
        aviso: d.aviso,
        prompt: planta.prompt().to_owned(),
        linhas: ultimas_linhas(planta, LINHAS_NA_TELA),
        opcoes: planta
            .opcoes_do_pedido()
            .into_iter()
            .map(|o| OpcaoDaTela {
                rotulo: o.rotulo.to_owned(),
                letra: o.atalho.to_string(),
            })
            .collect(),
        comando: planta
            .comando_ativo()
            .map(|v| v.nome().to_owned())
            .unwrap_or_default(),
        modos: planta_botoes::estado_dos_modos(planta),
        desenhados: planta_botoes::estado_dos_desenhados(planta, so_leitura),
        extras: planta_botoes::estado_dos_extras(planta, so_leitura),
        campos: if planta.tem_ponto_base() {
            d.campos.iter().map(campo_da_tela).collect()
        } else {
            Vec::new()
        },
        cursor_px: d.cursor_px,
        desenhos: d.desenhos,
        desenho_atual: d.desenho_atual,
        instalacoes: d.instalacoes,
        comanda: d.comanda,
        ponto_novo: ponto_novo_da_planta(planta),
    }
}

/// O que o teclado fez no campo de texto da linha de comando.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EfeitoNoCampo {
    /// O novo texto do campo (`None`: deixa como está).
    pub texto: Option<String>,
}

/// Um quadro pronto para o renderizador.
pub struct Preparado {
    pub cena: Cena2D,
    pub janela: Janela2D,
    pub largura: u32,
    pub altura: u32,
    pub rotulos: Rotulos,
}

/// Os itens selecionados (na ordem em que saem) e o nível da seleção: o que a planta, o painel e a
/// vista 3D mostram da seleção. Muda com a seleção, sem mudar o projeto.
pub type ChaveDaSelecao = (Vec<Item>, Contexto);

/// A seleção da sessão como a chave que se compara.
pub fn chave_da_selecao(sessao: &Sessao) -> ChaveDaSelecao {
    (
        sessao.selecao().itens().collect(),
        sessao.selecao().contexto(),
    )
}

/// A seleção mudou desde `ultima`? Sem chave anterior (`None`), sim.
pub fn selecao_mudou(ultima: Option<&ChaveDaSelecao>, sessao: &Sessao) -> bool {
    ultima.is_none_or(|u| *u != chave_da_selecao(sessao))
}

/// Depois de a planta agir, a tela (painel e vista 3D) precisa ser refeita? Sim se o projeto tem
/// registro pendente para o arquivo ou se a seleção mudou desde a última vez que a tela a mostrou
/// (`na_tela`).
pub fn precisa_refazer_a_tela(na_tela: Option<&ChaveDaSelecao>, sessao: &Sessao) -> bool {
    sessao.tem_registros_pendentes() || selecao_mudou(na_tela, sessao)
}

/// O estado da aba Planta.
#[derive(Default)]
pub struct EstadoDaPlanta {
    /// O renderizador 2D, criado quando o Slint entrega o dispositivo (e solto ao desfazer).
    pub render: Option<Renderizador2D>,
    /// A faixa dos eletrodutos como a janela a mostra (E6c); `None` até a primeira vez.
    pub faixa_dos_eletrodutos: Option<crate::eletrodutos_ui::FaixaDosEletrodutos>,
    /// Cache de "há eletroduto apagado" (ver `eletrodutos_ui::CacheDosApagados`).
    pub apagados: crate::eletrodutos_ui::CacheDosApagados,
    /// Os avisos da elétrica do nível em exibição, com cache (E6d; ver `avisos_da_eletrica_ui`).
    pub avisos: crate::avisos_da_eletrica_ui::CacheDosAvisos,
    /// A lista do diálogo "Avisos da elétrica" como foi aberta (a foto); `None` com o diálogo fechado.
    pub lista_aberta: Option<Vec<editor::AvisoDaEletrica>>,
    conversor: ConversorDeQuadro,
    /// A planta precisa de um quadro novo (mouse, roda, seletor, redimensionamento).
    pub suja: bool,
    /// O contador de trocas de projeto com que a vista inicial foi escolhida.
    vista_inicial_em: Option<u64>,
    /// A versão do projeto do último quadro (a mudança do modelo pede quadro novo).
    versao_do_ultimo: Option<u64>,
    /// A seleção do último quadro (a seleção muda o desenho sem mudar a versão do projeto).
    selecao_do_ultimo: Option<ChaveDaSelecao>,
    /// O último tamanho desenhado.
    tamanho: Option<(u32, u32)>,
    ultimo_meio: Option<Instant>,
    /// O aviso da última escolha do seletor (parede que falta, móvel que falta...).
    aviso: String,
    /// Uma vista pedida de fora para depois da vista inicial (o gancho de captura de tela).
    vista_pedida: Option<i32>,
    /// Os rótulos que a janela mostra agora (só o que mudou é reescrito).
    pub espelhados: Option<Rotulos>,
    /// Sobe a cada mudança da lista de mensagens (a janela rola até a última).
    pub versao_das_linhas: i32,
}

impl EstadoDaPlanta {
    /// Precisa desenhar um quadro agora? (`sessao`: o projeto e a seleção, que a planta mostra;
    /// `tamanho`: o da área em pixels.)
    pub fn precisa_de_quadro(&self, sessao: &Sessao, tamanho: (u32, u32)) -> bool {
        self.suja
            || self.tamanho != Some(tamanho)
            || self.versao_do_ultimo != Some(sessao.versao_do_projeto())
            || self.vista_inicial_em.is_none()
            || selecao_mudou(self.selecao_do_ultimo.as_ref(), sessao)
    }

    /// Pede uma opção do seletor para logo depois da vista inicial do projeto (a planta). Só o
    /// gancho de teste de tela (`AXIORDOS_TESTE_PLANTA_VISTA`) usa.
    pub fn pedir_vista_inicial(&mut self, indice: i32) {
        self.vista_pedida = Some(indice);
    }

    /// Escolhe um desenho no seletor da Planta: 0 é o desenho livre; de 1 em diante, a vista de corte gravada de
    /// mesma posição na lista (ver [`seletor_de_desenhos`]). A vista abre mostrada, no modo do desenho.
    pub fn escolher_desenho(&mut self, sessao: &mut Sessao, indice: i32) {
        let vistas = editor::planta::Planta::vistas_de_corte(sessao.projeto());
        let escolhido = usize::try_from(indice)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| vistas.get(i))
            .map(|(id, _)| *id);
        sessao.planta_com(|p, m| p.trocar_desenho(m, escolhido));
        self.aviso.clear();
        self.suja = true;
    }

    /// Escolhe uma opção do seletor. O erro (em português) vai para o aviso da tela.
    pub fn escolher_vista(&mut self, sessao: &mut Sessao, indice: i32) {
        let Some(opcao) = OpcaoDeVista::do_indice(indice) else {
            return;
        };
        let movel = movel_selecionado(sessao);
        let r = sessao.planta_com(|p, m| p.escolher_vista(m, opcao, movel));
        self.aviso = r.err().unwrap_or_default();
        self.suja = true;
    }

    /// Enquadra tudo (botão "Enquadrar tudo" e duplo clique do botão do meio).
    pub fn enquadrar_tudo(&mut self, sessao: &mut Sessao) {
        sessao.planta_com(|p, m| p.enquadrar_tudo(m));
        self.suja = true;
    }

    /// Um evento do ponteiro (`tipo`: 0 apertou, 1 soltou, 2 moveu; outro: cancelado), em pixels
    /// físicos. Devolve `true` se a tela precisa de um quadro novo.
    #[allow(clippy::too_many_arguments)]
    pub fn ponteiro(
        &mut self,
        sessao: &mut Sessao,
        botao: i32,
        tipo: i32,
        x: f64,
        y: f64,
        mods: Modificadores,
        agora: Instant,
    ) -> bool {
        if !(x.is_finite() && y.is_finite()) {
            return false;
        }
        let px = (x, y);
        match (tipo, botao_do_slint(botao)) {
            (0, Some(b)) => {
                if b == BotaoDoMouse::Meio {
                    let duplo = self
                        .ultimo_meio
                        .is_some_and(|t| agora.duration_since(t) < DUPLO_CLIQUE);
                    self.ultimo_meio = if duplo { None } else { Some(agora) };
                    if duplo {
                        sessao.planta_com(|p, m| p.duplo_clique_do_meio(m));
                    }
                }
                sessao.planta_com(|p, m| p.botao_baixo(m, px, b, mods));
            }
            (1, Some(b)) => sessao.planta_com(|p, m| p.botao_cima(m, px, b, mods)),
            (2, _) => sessao.planta_com(|p, m| p.mover_mouse(m, px, mods)),
            _ => return false,
        }
        self.suja = true;
        true
    }

    /// A roda do mouse (`delta`: rolagem do Slint em pixels; positiva aproxima), em `(x, y)`.
    pub fn roda(&mut self, sessao: &mut Sessao, delta: f64, x: f64, y: f64) -> bool {
        let passos = passos_da_roda(delta);
        if passos == 0.0 || !(x.is_finite() && y.is_finite()) {
            return false;
        }
        sessao.planta_com(|p, m| p.roda(m, passos, (x, y)));
        self.suja = true;
        true
    }

    // ------------------------------------------------------------------ teclado e botões

    /// O texto que a pessoa digitou na linha de comando, com Enter ou Espaço.
    pub fn linha_enter(&mut self, sessao: &mut Sessao, texto: &str) {
        sessao.planta_com(|p, m| p.linha_enter(m, texto));
        self.suja = true;
    }

    /// Uma tecla de comando (F3, Esc, Ctrl+Z...). Devolve o texto que as setas do histórico põem no
    /// campo e o que o Esc limpa.
    pub fn tecla(&mut self, sessao: &mut Sessao, tecla: TeclaDeComando) -> EfeitoNoCampo {
        let r = sessao.planta_com(|p, m| p.tecla(m, tecla));
        self.suja = true;
        let texto = match tecla {
            TeclaDeComando::Esc => Some(String::new()),
            TeclaDeComando::SetaCima => r,
            TeclaDeComando::SetaBaixo => Some(r.unwrap_or_default()),
            _ => None,
        };
        EfeitoNoCampo { texto }
    }

    /// Faz o que o roteamento do teclado decidiu para a planta. `texto` é o que está no campo.
    pub fn destino(&mut self, sessao: &mut Sessao, destino: Destino, texto: &str) -> EfeitoNoCampo {
        match destino {
            Destino::Planta(t) => self.tecla(sessao, t),
            Destino::EnviarLinha => {
                self.linha_enter(sessao, texto);
                EfeitoNoCampo {
                    texto: Some(String::new()),
                }
            }
            Destino::Arquivo(_)
            | Destino::CampoDeTexto
            | Destino::Vista3d
            | Destino::ApagarNaVista
            | Destino::Ignorada => EfeitoNoCampo::default(),
        }
    }

    /// Um botão (da paleta, da faixa ou da barra): o mesmo caminho da linha de comando.
    pub fn acionar(&mut self, sessao: &mut Sessao, f: Ferramenta2D) {
        sessao.planta_com(|p, m| p.acionar(m, f));
        self.suja = true;
    }

    /// O botão desenhado de índice `i` ([`planta_botoes::IDS_DESENHADOS`]). Devolve `true` se
    /// o botão agiu (`false`: ferramenta só do 3D ou índice fora do mapa).
    pub fn acionar_desenhado(&mut self, sessao: &mut Sessao, i: usize) -> bool {
        match planta_botoes::alvo_do_indice(i) {
            Some(Alvo::Selecionar) => {
                sessao.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
                self.suja = true;
                true
            }
            Some(Alvo::Ferramenta(f)) => {
                self.acionar(sessao, f);
                true
            }
            None => false,
        }
    }

    /// A faixa da Comanda: a tecla de índice `indice` da lista (fora da lista não faz nada). Refaz o pedido.
    pub fn escolher_tecla_da_comanda(&mut self, sessao: &mut Sessao, indice: i32) {
        let teclas = sessao.planta().teclas_da_comanda(sessao.projeto());
        let Some(tecla) = usize::try_from(indice)
            .ok()
            .and_then(|i| teclas.get(i))
            .cloned()
        else {
            return;
        };
        sessao.planta_com(|p, m| p.escolher_tecla_da_comanda(&*m.projeto, tecla));
        self.suja = true;
    }

    /// O seletor de instalações: a opção de índice `indice` (fora da lista não faz nada). Muda só o
    /// que a planta mostra; a tela segue na hora.
    pub fn escolher_instalacao(&mut self, sessao: &mut Sessao, indice: i32) {
        let opcoes = editor::InstalacoesNaPlanta::opcoes(sessao.projeto());
        let Some(opcao) = usize::try_from(indice)
            .ok()
            .and_then(|i| opcoes.get(i))
            .copied()
        else {
            return;
        };
        sessao.planta_com(|p, m| p.mostrar_instalacoes(m, opcao));
        self.suja = true;
    }

    /// O botão extra de índice `i` da faixa PLANTA 2D ([`planta_botoes::extras`]).
    pub fn acionar_extra(&mut self, sessao: &mut Sessao, i: usize) -> bool {
        match planta_botoes::extras().get(i).copied() {
            Some(f) => {
                self.acionar(sessao, f);
                true
            }
            None => false,
        }
    }

    /// A faixa do ponto: o tipo escolhido pelo índice em `TIPOS_DE_PONTO`. Trocar o tipo apaga a
    /// altura (a mesma regra da linha de comando); o mesmo tipo não muda nada.
    pub fn escolher_tipo_do_ponto(&mut self, sessao: &mut Sessao, indice: i32) {
        let Some(tipo) = usize::try_from(indice)
            .ok()
            .and_then(|i| TIPOS_DE_PONTO.get(i))
            .copied()
        else {
            return;
        };
        if tipo != sessao.planta().construcao().ponto.tipo {
            sessao.planta_com(|planta, _| planta.definir_ponto_novo(tipo, None));
        }
        self.suja = true;
    }

    /// A faixa do ponto: a altura digitada, em mm. Devolve o aviso da faixa ("" se a altura vale ou
    /// está vazia; texto inválido ou fora de 0 a 20 000 sai A DEFINIR com aviso).
    pub fn editar_altura_do_ponto(&mut self, sessao: &mut Sessao, texto: &str) -> String {
        let (altura, aviso) = match ler_altura_do_ponto(texto) {
            Ok(altura) => (altura, String::new()),
            Err(()) => (None, "Altura inválida: o ponto sai A DEFINIR.".to_owned()),
        };
        let tipo = sessao.planta().construcao().ponto.tipo;
        sessao.planta_com(|planta, _| planta.definir_ponto_novo(tipo, altura));
        self.suja = true;
        aviso
    }

    /// Uma opção do pedido (o botão no lugar da letra digitada).
    pub fn escolher_opcao(&mut self, sessao: &mut Sessao, letra: &str) {
        self.linha_enter(sessao, letra);
    }

    /// Um botão da barra de modos (ORTO, POLAR, CAPTURA, GRADE, SALTO, DIN), pelo índice de
    /// [`planta_botoes::MODOS`]: a mesma tecla de função que o alterna.
    pub fn alternar_modo(&mut self, sessao: &mut Sessao, i: usize) -> bool {
        let Some((modo, _, _)) = planta_botoes::MODOS.get(i).copied() else {
            return false;
        };
        let tecla = match modo {
            ModoAlternavel::Ortogonal => TeclaDeComando::F8,
            ModoAlternavel::Polar => TeclaDeComando::F10,
            ModoAlternavel::Captura => TeclaDeComando::F3,
            ModoAlternavel::Grade => TeclaDeComando::F7,
            ModoAlternavel::Salto => TeclaDeComando::F9,
            ModoAlternavel::Rastreamento => TeclaDeComando::F11,
            ModoAlternavel::EntradaDinamica => TeclaDeComando::F12,
        };
        self.tecla(sessao, tecla);
        true
    }

    /// Desfazer pela barra, pelo menu ou pelo botão da planta: um passo, pelo mesmo caminho do
    /// Ctrl+Z (a planta põe a seleção em dia e anota na linha de comando).
    pub fn desfazer(&mut self, sessao: &mut Sessao) {
        sessao.planta_com(|p, m| p.desfazer_do_projeto(m));
        self.suja = true;
    }

    pub fn refazer(&mut self, sessao: &mut Sessao) {
        sessao.planta_com(|p, m| p.refazer_do_projeto(m));
        self.suja = true;
    }

    /// Prepara o quadro: dá o tamanho à planta, escolhe a vista inicial se o projeto é novo (a
    /// **planta** do nível, enquadrada), monta o `Quadro` e o converte. Sem GPU.
    pub fn preparar(
        &mut self,
        sessao: &mut Sessao,
        trocas_de_projeto: u64,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Preparado {
        let (largura, altura) = (tamanho.0.max(1), tamanho.1.max(1));
        let movel = movel_selecionado(sessao);
        let inicial = self.vista_inicial_em != Some(trocas_de_projeto);
        let pedida = if inicial {
            self.vista_pedida.take().and_then(OpcaoDeVista::do_indice)
        } else {
            None
        };
        if !sessao.planta_em_dia() {
            // Desfazer pela barra ou pelo 3D: tira da seleção o que não existe mais e refaz os
            // caches. Mudança feita pela própria planta não passa por aqui (ela já os refez).
            sessao.sincronizar_planta();
        }
        let r = sessao.planta_com(|p, m| {
            p.definir_tamanho(f64::from(largura), f64::from(altura));
            let r = if inicial {
                p.escolher_vista(m, OpcaoDeVista::Planta, movel)
                    .and_then(|()| match pedida {
                        Some(o) => p.escolher_vista(m, o, movel),
                        None => Ok(()),
                    })
            } else {
                Ok(())
            };
            (r, p.quadro(m))
        });
        let (resultado, quadro) = r;
        if inicial {
            self.vista_inicial_em = Some(trocas_de_projeto);
            self.aviso = resultado.err().unwrap_or_default();
        }
        let opcoes = OpcoesDoDesenho {
            escala_da_tela,
            ..OpcoesDoDesenho::default()
        };
        let (cena, janela) = self.conversor.converter(&quadro, &opcoes);
        let aviso = if self.aviso.is_empty() {
            quadro.avisos.first().cloned().unwrap_or_default()
        } else {
            self.aviso.clone()
        };
        let planta = sessao.planta();
        let (desenhos, desenho_atual) = seletor_de_desenhos(sessao);
        let instalacoes = seletor_de_instalacoes(sessao);
        let comanda = seletor_de_teclas(sessao);
        let rotulos = rotulos_da_planta(
            planta,
            sessao.somente_leitura(),
            DadosDosRotulos {
                opcao: OpcaoDeVista::de(&planta.que_mostrar()).indice() as i32,
                escala: rotulo_da_escala(quadro.visao.escala(), escala_da_tela),
                cursor: rotulo_do_cursor(quadro.cursor),
                aviso,
                campos: quadro.campos.clone(),
                desenhos,
                desenho_atual,
                instalacoes,
                comanda,
                cursor_px: quadro
                    .cursor
                    .map(|c| quadro.visao.para_tela(c))
                    .map(|(x, y)| (x.round() as i32, y.round() as i32)),
            },
        );
        self.suja = false;
        self.tamanho = Some((largura, altura));
        self.versao_do_ultimo = Some(sessao.versao_do_projeto());
        self.selecao_do_ultimo = Some(chave_da_selecao(sessao));
        Preparado {
            cena,
            janela,
            largura,
            altura,
            rotulos,
        }
    }

    /// Prepara o quadro e o desenha na textura do renderizador (`None` se ele ainda não existe).
    pub fn desenhar(
        &mut self,
        sessao: &mut Sessao,
        trocas_de_projeto: u64,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Option<(vista3d::wgpu::Texture, Rotulos)> {
        self.render.as_ref()?;
        let p = self.preparar(sessao, trocas_de_projeto, tamanho, escala_da_tela);
        let render = self.render.as_mut()?;
        let textura = render.desenhar(&p.cena, &p.janela, p.largura, p.altura);
        Some((textura, p.rotulos))
    }
}

impl EstadoDaPlanta {
    /// A área da planta sumiu (a aba está escondida, largura ou altura zero): solta da GPU a
    /// textura 2D, a multiamostrada e as camadas estáticas ([`Renderizador2D::liberar`]) e pede um
    /// quadro novo para quando a aba voltar. Devolve se havia algo a soltar; então a tela também
    /// deve largar a imagem que mostrava (senão o Slint segue segurando a textura).
    pub fn area_escondida(&mut self) -> bool {
        let Some(render) = self.render.as_mut() else {
            return false;
        };
        if render.tamanho().is_none() {
            return false;
        }
        render.liberar();
        self.suja = true;
        true
    }
}

/// As últimas `n` linhas de mensagem, como a tela as recebe.
pub fn ultimas_linhas(planta: &editor::planta::Planta, n: usize) -> Vec<LinhaDaTela> {
    let todas = planta.linha_de_comando().linhas();
    todas
        .iter()
        .skip(todas.len().saturating_sub(n))
        .map(|l| LinhaDaTela {
            tipo: match l.tipo {
                TipoDeLinha::Eco => 0,
                TipoDeLinha::Pedido => 1,
                TipoDeLinha::Info => 2,
                TipoDeLinha::Aviso => 3,
                TipoDeLinha::Erro => 4,
            },
            texto: l.texto.clone(),
        })
        .collect()
}

/// Um campo da entrada dinâmica como a tela o mostra: o digitado (se há) ou o valor, com a unidade.
fn campo_da_tela(c: &editor::planta::modos::CampoDinamico) -> CampoDaTela {
    let valor = if !c.digitado.is_empty() {
        c.digitado.clone()
    } else if c.rotulo == "Ângulo" {
        format!("{}°", formato::mm(c.valor))
    } else {
        format!("{} mm", formato::mm(c.valor))
    };
    CampoDaTela {
        rotulo: c.rotulo.to_owned(),
        valor,
        ativo: c.ativo,
        travado: c.travado,
    }
}

/// O móvel selecionado no 3D, se há (o detalhe do móvel começa por ele).
pub fn movel_selecionado(sessao: &Sessao) -> Option<Id<Movel>> {
    sessao.selecao().itens().find_map(|i| match i {
        Item::Movel(m) => Some(m),
        _ => None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::planta_teste::dispositivo_de_teste;
    use editor::exemplo::projeto_de_exemplo_com_obra;
    use editor::planta::QueMostrar;
    use vista3d::desenho2d::Renderizador2D;

    fn sessao() -> Sessao {
        Sessao::com_projeto(projeto_de_exemplo_com_obra())
    }

    fn sem_mods() -> Modificadores {
        Modificadores::NENHUM
    }

    #[test]
    fn os_botoes_e_a_roda_do_slint() {
        assert_eq!(botao_do_slint(0), Some(BotaoDoMouse::Esquerdo));
        assert_eq!(botao_do_slint(1), Some(BotaoDoMouse::Meio));
        assert_eq!(botao_do_slint(2), Some(BotaoDoMouse::Direito));
        assert_eq!(botao_do_slint(3), None);
        assert_eq!(passos_da_roda(60.0), 1.0);
        assert_eq!(passos_da_roda(-30.0), -0.5);
        assert_eq!(passos_da_roda(1e9), 5.0);
        assert_eq!(passos_da_roda(f64::NAN), 0.0);
    }

    #[test]
    fn o_rotulo_da_escala() {
        // 5 mm por pixel lógico: 1 mm de papel são 3,78 pixels: 1:19.
        assert_eq!(rotulo_da_escala(5.0, 1.0), "Escala 1:19");
        // A 200% da tela, os mesmos 5 mm por pixel físico são 10 por lógico: 1:38.
        assert_eq!(rotulo_da_escala(5.0, 2.0), "Escala 1:38");
        assert_eq!(rotulo_da_escala(100.0, 1.0), "Escala 1:378");
        assert_eq!(rotulo_da_escala(300.0, 1.0), "Escala 1:1.134");
        // Ampliando: N:1.
        assert_eq!(rotulo_da_escala(0.05, 1.0), "Escala 5,3:1");
        assert_eq!(rotulo_da_escala(f64::NAN, 1.0), "Escala –");
        assert_eq!(rotulo_da_escala(0.0, 1.0), "Escala –");
        // Escala da tela inválida vale 1.
        assert_eq!(rotulo_da_escala(5.0, 0.0), "Escala 1:19");
    }

    #[test]
    fn o_rotulo_do_cursor_e_brasileiro() {
        assert_eq!(rotulo_do_cursor(None), "");
        assert_eq!(
            rotulo_do_cursor(Some(Ponto2D::novo(1234.56, -987.0))),
            "X 1.234,6   Y -987  mm"
        );
        assert_eq!(
            rotulo_do_cursor(Some(Ponto2D::novo(f64::NAN, 0.0))),
            "",
            "coordenada inválida não vira texto"
        );
    }

    #[test]
    fn o_primeiro_quadro_escolhe_a_planta_e_enquadra() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
        let p = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert_eq!((p.largura, p.altura), (1000, 700));
        assert!(matches!(s.planta().que_mostrar(), QueMostrar::Planta(_)));
        assert_eq!(p.rotulos.opcao, 0, "Planta é a primeira opção");
        assert!(p.rotulos.escala.starts_with("Escala 1:"), "{:?}", p.rotulos);
        assert_eq!(p.rotulos.cursor, "", "ainda sem mouse");
        // A vista gerada saiu e tem primitivas.
        assert!(p.cena.estatica.iter().any(|c| !c.segmentos.is_empty()));
        // A planta enquadrada cabe na área: a escala mudou do padrão (5 mm por pixel).
        let v = s.planta().visao();
        assert!((v.escala() - 5.0).abs() > 1e-6);
        // Pronto: sem mudança, não precisa de quadro de novo.
        assert!(!e.precisa_de_quadro(&s, (1000, 700)));
        // Outro tamanho pede quadro; o projeto novo (outra troca) escolhe a vista de novo.
        assert!(e.precisa_de_quadro(&s, (900, 700)));
    }

    #[test]
    fn mudar_o_tamanho_da_area_nao_muda_a_vista_mas_muda_o_alvo() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let a = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let escala = s.planta().visao().escala();
        let b = e.preparar(&mut s, 0, (600, 400), 1.0);
        assert_eq!((b.largura, b.altura), (600, 400));
        assert_eq!(s.planta().visao().escala(), escala, "só o tamanho muda");
        assert_eq!(s.planta().visao().tamanho(), (600.0, 400.0));
        // A cena estática é a mesma (a geração não mudou).
        assert_eq!(a.cena.geracao, b.cena.geracao);
        // Tamanho zero não quebra: vira 1 x 1.
        let c = e.preparar(&mut s, 0, (0, 0), 1.0);
        assert_eq!((c.largura, c.altura), (1, 1));
    }

    #[test]
    fn o_seletor_troca_a_vista_enquadra_e_avisa_quando_nao_da() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        for (i, o) in OpcaoDeVista::TODAS.iter().enumerate() {
            e.escolher_vista(&mut s, i as i32);
            let p = e.preparar(&mut s, 0, (1000, 700), 1.0);
            assert_eq!(OpcaoDeVista::de(&s.planta().que_mostrar()), *o);
            assert_eq!(p.rotulos.opcao, i as i32);
            // O projeto de exemplo não tem cômodo no nível implícito: forro e paginação de piso
            // ficam na tela com o aviso do motivo (B5), em vez de desenhar uma folha vazia.
            if matches!(
                o,
                OpcaoDeVista::PlantaDeForro | OpcaoDeVista::PaginacaoDePiso
            ) {
                assert!(
                    p.rotulos.aviso.contains("cômodos"),
                    "{o:?}: {:?}",
                    p.rotulos.aviso
                );
                continue;
            }
            if *o != OpcaoDeVista::DesenhoLivre {
                assert!(
                    p.cena.estatica.iter().any(|c| !c.segmentos.is_empty()),
                    "{o:?} sem conteúdo"
                );
            }
            assert_eq!(p.rotulos.aviso, "", "{o:?}: {:?}", p.rotulos.aviso);
        }
        // Índice fora da lista: ignorado.
        e.escolher_vista(&mut s, 99);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::DesenhoLivre
        );
        // Projeto sem paredes: a elevação não existe, a vista fica e o aviso diz por quê.
        let mut vazia = Sessao::com_projeto(modelo::Projeto::novo("vazio"));
        let mut e2 = EstadoDaPlanta::default();
        let _ = e2.preparar(&mut vazia, 0, (800, 600), 1.0);
        e2.escolher_vista(&mut vazia, 1);
        let p = e2.preparar(&mut vazia, 0, (800, 600), 1.0);
        assert!(
            p.rotulos.aviso.contains("elevação"),
            "{:?}",
            p.rotulos.aviso
        );
        assert_eq!(p.rotulos.opcao, 0, "continua na planta");
    }

    #[test]
    fn botao_do_meio_desloca_roda_da_zoom_no_cursor_e_duplo_clique_enquadra() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let t0 = Instant::now();
        let enquadrada = *s.planta().visao();
        // Zoom: a roda para cima aproxima, no cursor (o ponto sob o mouse fica parado).
        let cursor = (300.0, 200.0);
        let sob = s.planta().visao().para_desenho(cursor);
        assert!(e.roda(&mut s, 120.0, cursor.0, cursor.1));
        let v = *s.planta().visao();
        assert!(v.escala() < enquadrada.escala(), "aproximou");
        let depois = v.para_desenho(cursor);
        assert!((sob.x - depois.x).abs() < 1e-6 && (sob.y - depois.y).abs() < 1e-6);
        assert!(!e.roda(&mut s, f64::NAN, 1.0, 1.0));
        assert!(!e.roda(&mut s, 0.0, 1.0, 1.0));
        // Pan: botão do meio apertado, o mouse anda 40 px para a direita: o desenho vai junto.
        let antes = *s.planta().visao();
        let ponto = antes.para_desenho((500.0, 350.0));
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0));
        assert!(e.ponteiro(&mut s, 1, 2, 540.0, 350.0, sem_mods(), t0));
        assert!(e.ponteiro(&mut s, 1, 1, 540.0, 350.0, sem_mods(), t0));
        let t = s.planta().visao().para_tela(ponto);
        assert!(
            (t.0 - 540.0).abs() < 1e-6 && (t.1 - 350.0).abs() < 1e-6,
            "{t:?}"
        );
        // Duplo clique do meio (dois apertos em menos de 400 ms): enquadra tudo.
        let alvo = {
            let mut m = Sessao::com_projeto(projeto_de_exemplo_com_obra());
            let mut e2 = EstadoDaPlanta::default();
            let _ = e2.preparar(&mut m, 0, (1000, 700), 1.0);
            *m.planta().visao()
        };
        let seg = Duration::from_secs;
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0 + seg(5)));
        assert!(e.ponteiro(&mut s, 1, 1, 500.0, 350.0, sem_mods(), t0 + seg(5)));
        assert_ne!(s.planta().visao().escala(), alvo.escala());
        assert!(e.ponteiro(
            &mut s,
            1,
            0,
            500.0,
            350.0,
            sem_mods(),
            t0 + seg(5) + Duration::from_millis(150)
        ));
        let v = *s.planta().visao();
        assert!((v.escala() - alvo.escala()).abs() < 1e-9, "enquadrou");
        assert!((v.centro.x - alvo.centro.x).abs() < 1e-6);
        // Dois apertos lentos não são duplo clique.
        let _ = e.roda(&mut s, 200.0, 10.0, 10.0);
        let antes = *s.planta().visao();
        assert!(e.ponteiro(&mut s, 1, 1, 0.0, 0.0, sem_mods(), t0));
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0 + seg(20)));
        assert!(e.ponteiro(&mut s, 1, 0, 500.0, 350.0, sem_mods(), t0 + seg(30)));
        assert_eq!(s.planta().visao().escala(), antes.escala());
    }

    #[test]
    fn o_cursor_aparece_no_rotulo_depois_do_mouse_andar() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(e.ponteiro(&mut s, 3, 2, 500.0, 350.0, sem_mods(), Instant::now()));
        let p = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let c = s.planta().visao().para_desenho((500.0, 350.0));
        assert_eq!(p.rotulos.cursor, rotulo_do_cursor(Some(c)));
        assert!(p.rotulos.cursor.starts_with("X "), "{}", p.rotulos.cursor);
    }

    #[test]
    fn entradas_invalidas_sao_ignoradas() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let antes = *s.planta().visao();
        assert!(!e.ponteiro(&mut s, 0, 2, f64::NAN, 1.0, sem_mods(), Instant::now()));
        assert!(!e.ponteiro(&mut s, 0, 9, 1.0, 1.0, sem_mods(), Instant::now()));
        assert!(!e.ponteiro(&mut s, 7, 0, 1.0, 1.0, sem_mods(), Instant::now()));
        assert_eq!(*s.planta().visao(), antes);
    }

    #[test]
    fn a_vista_pedida_de_fora_vale_depois_da_inicial_uma_vez_so() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        e.pedir_vista_inicial(5);
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::Corte
        );
        // Outro projeto: volta à planta (o pedido já foi gasto).
        let _ = e.preparar(&mut s, 1, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::Planta
        );
    }

    #[test]
    fn o_tamanho_da_area_so_vale_quando_ha_o_que_desenhar() {
        assert_eq!(tamanho_da_area(1000, 700), Some((1000, 700)));
        // A aba escondida (largura 0 no Slint) e o que vem negativo no meio de uma animação.
        assert_eq!(tamanho_da_area(0, 700), None);
        assert_eq!(tamanho_da_area(1000, 0), None);
        assert_eq!(tamanho_da_area(-5, 700), None);
        assert_eq!(tamanho_da_area(i32::MIN, i32::MIN), None);
    }

    #[test]
    fn o_estado_nasce_pedindo_quadro_e_sem_renderizador() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        assert!(
            e.render.is_none(),
            "o renderizador só vem com o dispositivo do Slint"
        );
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
        // Sem renderizador não há textura, e o quadro nem é montado (nada de trabalho à toa).
        assert!(e.desenhar(&mut s, 0, (1000, 700), 1.0).is_none());
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
    }

    /// O primeiro móvel do exemplo e a primeira chapa dele.
    fn primeira_chapa(s: &Sessao) -> (Id<Movel>, Id<modelo::Chapa>) {
        let movel = s
            .projeto()
            .moveis()
            .iter()
            .map(|(id, _)| id)
            .next()
            .expect("o exemplo tem móvel");
        let chapa = s
            .projeto()
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .next()
            .expect("o móvel de exemplo tem chapa");
        (movel, chapa)
    }

    #[test]
    fn depois_de_preparar_sem_mudanca_nao_pede_quadro() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(!e.precisa_de_quadro(&s, (1000, 700)));
    }

    #[test]
    fn so_a_selecao_mudando_pede_quadro_e_o_quadro_limpa() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let versao = s.versao_do_projeto();
        let (movel, chapa) = primeira_chapa(&s);
        s.selecionar_chapa(movel, chapa);
        assert_eq!(
            s.versao_do_projeto(),
            versao,
            "selecionar não muda o projeto"
        );
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(!e.precisa_de_quadro(&s, (1000, 700)));
    }

    #[test]
    fn limpar_a_selecao_e_trocar_um_item_pedem_quadro() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let (movel, chapa) = primeira_chapa(&s);
        s.selecionar_chapa(movel, chapa);
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        // O Esc sai do móvel (fica o próprio móvel); o segundo Esc limpa.
        s.tecla_esc();
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        s.tecla_esc();
        assert!(s.selecao().e_vazia());
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        // Trocar um item por outro (outra chapa do mesmo móvel).
        let outra = s
            .projeto()
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .find(|c| *c != chapa)
            .expect("o móvel de exemplo tem mais de uma chapa");
        s.selecionar_chapa(movel, outra);
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
    }

    #[test]
    fn desfazer_com_a_planta_desenhada_pede_quadro() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        // Uma linha pela linha de comando: um passo de desfazer de verdade.
        for texto in ["L", "0,0", "1000,0", ""] {
            e.linha_enter(&mut s, texto);
        }
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(!e.precisa_de_quadro(&s, (1000, 700)));
        assert!(s.desfazer().is_some(), "há um passo para desfazer");
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
    }

    #[test]
    fn selecao_mudou_compara_com_a_ultima_chave_e_o_clique_na_parede_muda() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(
            selecao_mudou(None, &s),
            "sem chave anterior, a seleção é nova"
        );
        let agora = chave_da_selecao(&s);
        assert!(!selecao_mudou(Some(&agora), &s), "igual não muda");
        // Clicar na parede pela planta (aperta e solta): a seleção muda e o projeto não.
        // A parede de baixo do exemplo cresce para y negativo (`LadoReferencia::Esquerdo`).
        let (x, y) = s.planta().visao().para_tela(Ponto2D::novo(1000.0, -75.0));
        assert!(e.ponteiro(&mut s, 0, 0, x, y, sem_mods(), Instant::now()));
        assert!(e.ponteiro(&mut s, 0, 1, x, y, sem_mods(), Instant::now()));
        assert!(
            s.selecao().itens().any(|i| matches!(i, Item::Parede(_))),
            "a parede clicada entrou na seleção"
        );
        assert!(!s.tem_registros_pendentes());
        assert!(selecao_mudou(Some(&agora), &s));
    }

    #[test]
    fn precisa_refazer_a_tela_cobre_selecao_e_registro_pendente() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        // 1. Nada mudou desde a última vez que a tela mostrou a seleção.
        let na_tela = chave_da_selecao(&s);
        assert!(!precisa_refazer_a_tela(Some(&na_tela), &s), "nada mudou");
        // 2. Só o mouse andou pela planta: nem registro nem seleção.
        let (x, y) = s.planta().visao().para_tela(Ponto2D::novo(1000.0, -75.0));
        assert!(e.ponteiro(&mut s, 3, 2, x, y, sem_mods(), Instant::now()));
        assert!(!s.tem_registros_pendentes());
        assert!(
            !precisa_refazer_a_tela(Some(&na_tela), &s),
            "o mouse andar não refaz a tela"
        );
        // 3. Clicou numa parede: a seleção muda e nada é gravado.
        assert!(e.ponteiro(&mut s, 0, 0, x, y, sem_mods(), Instant::now()));
        assert!(e.ponteiro(&mut s, 0, 1, x, y, sem_mods(), Instant::now()));
        assert!(!s.tem_registros_pendentes());
        assert!(
            precisa_refazer_a_tela(Some(&na_tela), &s),
            "a parede clicada muda a seleção"
        );
        // 4. Criou uma linha pela linha de comando, sem mudar a seleção: há registro pendente.
        let na_tela = chave_da_selecao(&s);
        for texto in ["L", "0,0", "1000,0", ""] {
            e.linha_enter(&mut s, texto);
        }
        assert!(s.tem_registros_pendentes());
        assert!(
            !selecao_mudou(Some(&na_tela), &s),
            "a linha não mexeu na seleção"
        );
        assert!(precisa_refazer_a_tela(Some(&na_tela), &s));
    }

    #[test]
    fn mudar_o_projeto_pede_quadro_novo() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(!e.precisa_de_quadro(&s, (1000, 700)));
        // Qualquer transação do modelo sobe a versão e pede um quadro.
        s.marcar_como_alterado();
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
    }

    #[test]
    fn dividida_a_planta_ocupa_a_metade_e_o_redimensionar_mantem_a_vista() {
        let mut s = sessao();
        assert_eq!(s.abas().visiveis(), vec![editor::Aba::Vista3d]);
        s.abas_mut().selecionar(editor::Aba::Planta);
        assert_eq!(s.abas().visiveis(), vec![editor::Aba::Planta]);
        s.abas_mut().dividir();
        // Lado a lado: a planta à esquerda, o 3D à direita; as duas visíveis.
        assert_eq!(
            s.abas().visiveis(),
            vec![editor::Aba::Planta, editor::Aba::Vista3d]
        );
        assert!(s.abas().esta_visivel(editor::Aba::Planta));
        assert!(s.abas().esta_visivel(editor::Aba::Vista3d));

        let mut e = EstadoDaPlanta::default();
        let inteira = e.preparar(&mut s, 0, (1200, 700), 1.0);
        let escala = s.planta().visao().escala();
        // A janela dividiu a área: a planta passa a ter metade da largura.
        assert!(e.precisa_de_quadro(&s, (600, 700)));
        let metade = e.preparar(&mut s, 0, (600, 700), 1.0);
        assert_eq!((metade.largura, metade.altura), (600, 700));
        assert_eq!(s.planta().visao().tamanho(), (600.0, 700.0));
        assert_eq!(s.planta().visao().escala(), escala, "o zoom não muda");
        assert_eq!(
            inteira.cena.geracao, metade.cena.geracao,
            "o modelo é o mesmo"
        );
        // Unir de novo devolve o tamanho cheio; o quadro seguinte usa a área inteira.
        s.abas_mut().unir();
        assert_eq!(s.abas().visiveis(), vec![editor::Aba::Planta]);
        let volta = e.preparar(&mut s, 0, (1200, 700), 1.0);
        assert_eq!((volta.largura, volta.altura), (1200, 700));
        assert_eq!(s.planta().visao().tamanho(), (1200.0, 700.0));
    }

    #[test]
    fn redimensionar_varias_vezes_nao_perde_a_ancora_do_zoom() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        for tam in [
            (1000, 700),
            (640, 480),
            (1920, 1080),
            (300, 200),
            (1000, 700),
        ] {
            let _ = e.preparar(&mut s, 0, tam, 1.0);
            assert_eq!(
                s.planta().visao().tamanho(),
                (f64::from(tam.0), f64::from(tam.1))
            );
            // Depois de qualquer tamanho, o zoom no cursor ainda deixa o ponto sob o mouse parado.
            let cursor = (f64::from(tam.0) / 3.0, f64::from(tam.1) / 4.0);
            let sob = s.planta().visao().para_desenho(cursor);
            assert!(e.roda(&mut s, 60.0, cursor.0, cursor.1));
            let depois = s.planta().visao().para_desenho(cursor);
            assert!((sob.x - depois.x).abs() < 1e-6 && (sob.y - depois.y).abs() < 1e-6);
        }
    }

    #[test]
    fn esquerdo_apertado_movido_e_solto_chega_na_sessao_e_a_caixa_aparece_e_some() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let t = Instant::now();
        // Aperta no desenho livre... (a seleção por caixa só existe nele; a vista gerada é leitura)
        e.escolher_vista(&mut s, OpcaoDeVista::DesenhoLivre.indice() as i32);
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let antes = *s.planta().visao();
        assert!(e.ponteiro(&mut s, 0, 0, 200.0, 200.0, sem_mods(), t));
        assert!(e.suja);
        // ...anda além do limiar de arrasto: a caixa de seleção aparece no quadro.
        assert!(e.ponteiro(&mut s, 0, 2, 320.0, 300.0, sem_mods(), t));
        let q = s.planta_com(|p, m| p.quadro(m));
        assert!(q.caixa.is_some(), "arrasto com o esquerdo abre a caixa");
        // O botão esquerdo não desloca a vista.
        assert_eq!(*s.planta().visao(), antes);
        // Solta: a caixa some.
        assert!(e.ponteiro(&mut s, 0, 1, 320.0, 300.0, sem_mods(), t));
        let q = s.planta_com(|p, m| p.quadro(m));
        assert!(q.caixa.is_none(), "soltar fecha a caixa");
        // O cursor acompanhou o último ponto.
        let c = s.planta().visao().para_desenho((320.0, 300.0));
        assert_eq!(q.cursor, Some(c));
    }

    #[test]
    fn o_botao_direito_nao_desloca_e_o_cancelado_e_ignorado() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let t = Instant::now();
        let antes = *s.planta().visao();
        // Nenhum esquema de mouse desloca a planta só com o botão direito.
        assert!(e.ponteiro(&mut s, 2, 0, 500.0, 350.0, sem_mods(), t));
        assert!(e.ponteiro(&mut s, 2, 2, 470.0, 380.0, sem_mods(), t));
        assert!(e.ponteiro(&mut s, 2, 1, 470.0, 380.0, sem_mods(), t));
        assert_eq!(*s.planta().visao(), antes);
        // Tipo 3 (cancelado) não faz nada e não pede quadro.
        e.suja = false;
        assert!(!e.ponteiro(&mut s, 0, 3, 1.0, 1.0, sem_mods(), t));
        assert!(!e.suja);
    }

    #[test]
    fn a_roda_e_o_ponteiro_sujam_e_o_quadro_limpa() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(!e.suja);
        assert!(e.roda(&mut s, 60.0, 100.0, 100.0));
        assert!(e.suja);
        assert!(e.precisa_de_quadro(&s, (1000, 700)));
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert!(!e.suja);
        assert!(!e.precisa_de_quadro(&s, (1000, 700)));
        // A escala do rótulo acompanha o zoom (aproximar muda o 1:N).
        let a = e.preparar(&mut s, 0, (1000, 700), 1.0).rotulos.escala;
        assert!(e.roda(&mut s, 240.0, 500.0, 350.0));
        let b = e.preparar(&mut s, 0, (1000, 700), 1.0).rotulos.escala;
        assert_ne!(a, b);
    }

    #[test]
    fn a_escala_da_tela_muda_o_rotulo_mas_nao_o_alvo() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let a = e.preparar(&mut s, 0, (1000, 700), 1.0);
        let b = e.preparar(&mut s, 0, (1000, 700), 2.0);
        assert_ne!(a.rotulos.escala, b.rotulos.escala, "HiDPI: o 1:N muda");
        assert_eq!((a.largura, a.altura), (b.largura, b.altura));
    }

    /// O caminho inteiro com GPU: o renderizador 2D de software (lavapipe), a textura do tamanho
    /// pedido, papel no canto, tinta no meio, e o segundo quadro sem mudança sem reenviar a
    /// estática. Sem adaptador avisa e passa; `AXIORDOS_EXIGIR_GPU=1` transforma a falta em falha.
    #[test]
    fn com_gpu_o_estado_desenha_a_textura_do_tamanho_da_area() {
        let Some((device, queue)) = dispositivo_de_teste() else {
            if std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0") {
                panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
            }
            eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
            return;
        };
        let mut s = sessao();
        let mut e = EstadoDaPlanta {
            render: Some(Renderizador2D::novo(&device, &queue)),
            ..EstadoDaPlanta::default()
        };
        let (textura, rotulos) = e.desenhar(&mut s, 0, (800, 500), 1.0).expect("textura");
        assert_eq!((textura.width(), textura.height()), (800, 500));
        assert!(rotulos.escala.starts_with("Escala 1:"));
        let img = e.render.as_ref().unwrap().ler_imagem_cor().expect("imagem");
        assert_eq!((img.largura, img.altura), (800, 500));
        let papel = |x: usize, y: usize| {
            let i = (y * 800 + x) * 4;
            img.dados[i..i + 3] == vista3d::desenho2d::FUNDO_PAPEL[..3]
        };
        assert!(papel(1, 1), "o canto do quadro é papel");
        let com_tinta = (0..500)
            .flat_map(|y| (0..800).map(move |x| (x, y)))
            .filter(|&(x, y)| !papel(x, y))
            .count();
        assert!(com_tinta > 2000, "a planta tem tinta ({com_tinta} px)");
        // Sem mudança: o quadro não é refeito (a janela nem chama), e o renderizador só enviou a
        // estática uma vez mesmo depois de um pan.
        assert!(!e.precisa_de_quadro(&s, (800, 500)));
        assert!(e.ponteiro(&mut s, 1, 0, 400.0, 250.0, sem_mods(), Instant::now()));
        assert!(e.ponteiro(&mut s, 1, 2, 440.0, 250.0, sem_mods(), Instant::now()));
        let _ = e
            .desenhar(&mut s, 0, (800, 500), 1.0)
            .expect("segundo quadro");
        assert_eq!(
            e.render.as_ref().unwrap().estatisticas().envios_da_estatica,
            1
        );
        assert_eq!(e.render.as_ref().unwrap().estatisticas().quadros, 2);
    }

    /// Aba escondida: a GPU solta o alvo e a estática; ao voltar, o quadro é refeito do zero.
    #[test]
    fn com_gpu_a_aba_escondida_solta_a_memoria_e_ao_voltar_redesenha() {
        let Some((device, queue)) = dispositivo_de_teste() else {
            if std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0") {
                panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
            }
            eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
            return;
        };
        let mut s = sessao();
        let mut e = EstadoDaPlanta {
            render: Some(Renderizador2D::novo(&device, &queue)),
            ..EstadoDaPlanta::default()
        };
        assert!(
            !e.area_escondida(),
            "ainda não desenhou nada: nada a soltar"
        );
        let _ = e.desenhar(&mut s, 0, (800, 500), 1.0).expect("textura");
        assert_eq!(e.render.as_ref().unwrap().tamanho(), Some((800, 500)));
        assert!(e.area_escondida(), "havia textura para soltar");
        assert_eq!(
            e.render.as_ref().unwrap().tamanho(),
            None,
            "o alvo foi solto"
        );
        assert!(!e.area_escondida(), "escondida de novo: nada a soltar");
        // Voltou: o mesmo tamanho e a mesma versão, mas o quadro é pedido.
        assert!(e.precisa_de_quadro(&s, (800, 500)));
        let _ = e.desenhar(&mut s, 0, (800, 500), 1.0).expect("redesenho");
        assert_eq!(e.render.as_ref().unwrap().tamanho(), Some((800, 500)));
        let img = e.render.as_ref().unwrap().ler_imagem_cor().expect("imagem");
        let tinta = img
            .dados
            .chunks(4)
            .filter(|p| p[..3] != vista3d::desenho2d::FUNDO_PAPEL[..3])
            .count();
        assert!(tinta > 2000, "a planta voltou com tinta ({tinta} px)");
    }

    #[test]
    fn projeto_novo_escolhe_a_planta_de_novo() {
        let mut s = sessao();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        // A posição vem da lista (o Desenho livre foi para o fim com a planta de forro, B5).
        e.escolher_vista(&mut s, OpcaoDeVista::DesenhoLivre.indice() as i32);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::DesenhoLivre
        );
        // Mesma troca de projeto: a escolha da pessoa fica.
        let _ = e.preparar(&mut s, 0, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::DesenhoLivre
        );
        // Outro projeto (troca 1): volta à planta, enquadrada.
        let _ = e.preparar(&mut s, 1, (1000, 700), 1.0);
        assert_eq!(
            OpcaoDeVista::de(&s.planta().que_mostrar()),
            OpcaoDeVista::Planta
        );
    }

    #[test]
    fn seletor_de_desenho_lista_o_livre_e_as_vistas_e_some_sem_vista() {
        // R-seletor (O1): sem vista gravada, o seletor não aparece; com uma, a lista é "Desenho livre" e a vista.
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        assert_eq!(seletor_de_desenhos(&s), (Vec::new(), 0));
        s.alternar_corte_3d();
        let vista = s
            .preparar_vista_de_corte(50, false, "16/12/2026 10:00")
            .expect("pedido")
            .calcular()
            .expect("vista");
        let (id, _) = s.guardar_vista_de_corte(vista, 50).expect("gravação");
        let (nomes, atual) = seletor_de_desenhos(&s);
        assert_eq!(
            nomes,
            vec![
                "Desenho livre".to_owned(),
                "Corte 3D (16/12/2026 10:00)".to_owned()
            ]
        );
        assert_eq!(atual, 0, "a Planta segue no desenho livre");
        // Escolher a vista (posição 1) põe o id dela; o desenho livre (0) limpa a escolha.
        s.planta_com(|p, _| p.escolher_desenho(Some(id)));
        assert_eq!(seletor_de_desenhos(&s).1, 1);
        s.planta_com(|p, _| p.escolher_desenho(None));
        assert_eq!(seletor_de_desenhos(&s).1, 0);
    }

    #[test]
    fn escolher_o_desenho_livre_depois_de_um_comando_no_livre_nao_mexe_na_visao() {
        let mut s = sessao_com_vista_longe();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 800), 1.0);
        let livre = s
            .planta()
            .desenho_livre(s.projeto())
            .expect("o desenho livre");
        // Uma linha pelo comando no desenho livre: a escolha passa a ser o livre que se acabou de editar.
        s.planta_com(|p, m| p.linha_enter(m, "LINE"));
        s.planta_com(|p, m| {
            let ponto = p.visao().para_desenho((300.0, 300.0));
            p.clicar_em(m, ponto, sem_mods());
        });
        s.planta_com(|p, m| {
            let ponto = p.visao().para_desenho((600.0, 450.0));
            p.clicar_em(m, ponto, sem_mods());
        });
        // O LINE grava ao fechar com Enter (o clique só marca os pontos).
        s.planta_com(|p, m| p.linha_enter(m, ""));
        assert_eq!(
            s.projeto().obter(livre).map(|d| d.documento.modelo.len()),
            Some(2),
            "a linha entrou no desenho livre"
        );
        assert_eq!(s.planta().desenho_escolhido(), Some(livre));
        s.planta_com(|p, _| p.visao_mut().aproximar(2.0));
        let escala = s.planta().visao().escala();
        let canto = modelo::Ponto2D::novo(0.0, 0.0);
        let tela = s.planta().visao().para_tela(canto);
        // Escolher o desenho livre (índice 0), que já é o que se edita: a visão não muda.
        e.escolher_desenho(&mut s, 0);
        assert_eq!(s.planta().visao().escala(), escala, "o zoom fica");
        assert_eq!(s.planta().visao().para_tela(canto), tela, "a posição fica");
    }

    /// Um desenho de uma linha entre `a` e `b` (mm), dono do projeto, com a origem dada.
    fn desenho_de_uma_linha(
        nome: &str,
        origem: modelo::OrigemDesenho,
        a: (f64, f64),
        b: (f64, f64),
    ) -> modelo::Desenho2D {
        let mut doc = modelo::Documento2D::novo();
        doc.modelo
            .push(modelo::Entidade2D::nova(modelo::Forma2D::Linha(
                modelo::Linha {
                    inicio: modelo::Vetor3D::novo(a.0, a.1, 0.0),
                    fim: modelo::Vetor3D::novo(b.0, b.1, 0.0),
                },
            )));
        modelo::Desenho2D {
            dono: modelo::DonoDesenho::Projeto,
            nome: nome.into(),
            documento: doc,
            origem,
        }
    }

    /// O projeto de exemplo com um desenho livre perto da origem (de (0, 0) a (1000, 500) mm) e uma vista de corte
    /// longe dela (de (100000, 100000) a (102000, 101000) mm). A vista é a segunda opção do seletor.
    fn sessao_com_vista_longe() -> Sessao {
        let mut p = projeto_de_exemplo_com_obra();
        p.transacao("desenhos do teste", |tx| {
            tx.inserir(desenho_de_uma_linha(
                "Desenho livre",
                modelo::OrigemDesenho::Livre,
                (0.0, 0.0),
                (1000.0, 500.0),
            ));
            tx.inserir(desenho_de_uma_linha(
                "Corte longe",
                modelo::OrigemDesenho::VistaDeCorte,
                (100000.0, 100000.0),
                (102000.0, 101000.0),
            ));
            Ok(())
        })
        .expect("os desenhos entram no projeto");
        Sessao::com_projeto(p)
    }

    /// Todos os pontos (em mm) caem dentro da área de `(largura, altura)` pixels, pela visão atual da planta.
    fn cabem_na_tela(s: &Sessao, pontos: &[modelo::Ponto2D], area: (f64, f64)) -> bool {
        pontos.iter().all(|p| {
            let (x, y) = s.planta().visao().para_tela(*p);
            (0.0..=area.0).contains(&x) && (0.0..=area.1).contains(&y)
        })
    }

    #[test]
    fn escolher_a_vista_de_corte_enquadra_a_vista_inteira_na_tela() {
        // A vista mora longe da origem: sem enquadrar ao escolher, ela ficaria fora da tela com o zoom da planta.
        let mut s = sessao_com_vista_longe();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 800), 1.0);
        e.escolher_desenho(&mut s, 1);
        let cantos = [
            modelo::Ponto2D::novo(100000.0, 100000.0),
            modelo::Ponto2D::novo(102000.0, 101000.0),
        ];
        assert!(cabem_na_tela(&s, &cantos, (1000.0, 800.0)));
    }

    #[test]
    fn escolher_de_novo_a_mesma_vista_depois_de_um_zoom_nao_muda_a_visao() {
        let mut s = sessao_com_vista_longe();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 800), 1.0);
        e.escolher_desenho(&mut s, 1);
        let canto = modelo::Ponto2D::novo(100000.0, 100000.0);
        s.planta_com(|p, _| p.visao_mut().aproximar(2.0));
        let escala = s.planta().visao().escala();
        let tela = s.planta().visao().para_tela(canto);
        e.escolher_desenho(&mut s, 1);
        assert_eq!(s.planta().visao().escala(), escala, "o zoom fica");
        assert_eq!(s.planta().visao().para_tela(canto), tela, "a visão fica");
    }

    #[test]
    fn escolher_o_desenho_livre_volta_enquadrado() {
        let mut s = sessao_com_vista_longe();
        let mut e = EstadoDaPlanta::default();
        let _ = e.preparar(&mut s, 0, (1000, 800), 1.0);
        e.escolher_desenho(&mut s, 1);
        // Um zoom na vista de corte deixa o desenho livre (a 100 m dela) fora da tela: só o enquadrar o traz de volta.
        s.planta_com(|p, _| p.visao_mut().aproximar(4.0));
        e.escolher_desenho(&mut s, 0);
        assert_eq!(s.planta().desenho_escolhido(), None);
        let livre = [
            modelo::Ponto2D::novo(0.0, 0.0),
            modelo::Ponto2D::novo(1000.0, 500.0),
        ];
        assert!(cabem_na_tela(&s, &livre, (1000.0, 800.0)));
    }
}
