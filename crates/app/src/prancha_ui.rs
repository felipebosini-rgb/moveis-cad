//! A aba **Prancha** do programa (etapa 6C, parte 2): liga a lógica do `editor::prancha` ao
//! renderizador 2D do `vista3d` e ao Slint.
//!
//! O que mora aqui:
//!
//! - [`EstadoDaAbaPrancha`]: o renderizador 2D da folha, o conversor ([`ConversorDePrancha`]), o que
//!   só a tela sabe (a vista escolhida na lista, os diálogos de exportar, imprimir e penas, a
//!   última mensagem, o relógio do duplo clique) e as **ações** de cada botão, todas por
//!   [`Sessao::prancha_com`] (uma operação, um passo do desfazer único).
//! - Os **painéis** ([`Paineis`]): as listas de pranchas e de vistas, a janela selecionada, o
//!   carimbo, as tabelas e as penas. [`calcular_paineis`] os monta do projeto e [`escrever_paineis`]
//!   escreve na janela só o que mudou (trocar um modelo do Slint recria as linhas).
//! - A **entrada**: o ponteiro e a roda passam pela sessão; duplo clique do botão esquerdo entra
//!   na vista (como o MSPACE do AutoCAD) e sai dela; o do meio ajusta a folha à tela. O teclado
//!   chega roteado por [`crate::teclado`] (`Foco::Prancha`): a **mesma linha de comando** da Planta
//!   vale no papel e dentro da vista.
//! - Os **diálogos do sistema** (`rfd`): onde gravar o PDF, qual `.ctb` importar. Em compilações
//!   de teste (`debug_assertions`) variáveis de ambiente respondem no lugar do diálogo (sob Xvfb
//!   não há diálogo): `AXIORDOS_TESTE_PDF` (arquivo), `AXIORDOS_TESTE_PASTA_PDF` (pasta),
//!   `AXIORDOS_TESTE_DXF` e `AXIORDOS_TESTE_PASTA_DXF` (o mesmo para o DXF),
//!   `AXIORDOS_TESTE_CTB` (arquivo), `AXIORDOS_TESTE_CARIMBO_DXF` (o DXF do carimbo da empresa a
//!   importar) e `AXIORDOS_TESTE_SEM_LEITOR` (imprime sem abrir o leitor).
//! - **Exportar DXF** (etapa 6D): o mesmo diálogo do PDF (`como_dxf`). O DXF de uma prancha grande
//!   leva segundos, então sai de uma **thread** ([`TrabalhoDoDxf`]): a tela mostra "Gerando…" e não
//!   trava. Cada mudança no diálogo invalida o que estava sendo gerado.
//! - **Carimbo da empresa** (etapa 6D): "Importar carimbo (DXF)…" abre [`DialogoDoCarimbo`] (bloco,
//!   tabela etiqueta -> campo, onde aplicar, guardar como o da empresa); o carimbo da empresa mora
//!   em [`crate::carimbo_disco`] e é o das pranchas **novas**.
//!
//! Tudo o que decide (sem janela e sem GPU) é função das estruturas daqui e do `editor`, e tem
//! teste; o que toca a GPU é uma chamada só ([`EstadoDaAbaPrancha::desenhar`]).

use crate::acervo_tela;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use editor::planta::{BotaoDoMouse, Ferramenta2D, QueMostrar, TeclaDeComando};
use editor::prancha::carimbo_empresa::{CarimboImportado, DestinoDoCampo, importar_do_dxf};
use editor::prancha::desenho2d::{ConversorDePrancha, OpcoesDaFolha};
use editor::prancha::operacoes::{
    self, EscopoDoCarimbo, janelas_da_prancha, linhas_das_pranchas, linhas_das_vistas,
};
use editor::prancha::saida::{
    ComoSai, Impressao, LogotipoDoEscritorio, PedidoDeExportacao, Quais, SaidaDeDxfs, SaidaDePdfs,
    SistemaDeAbrir, gerar_dxfs, nome_de_arquivo_seguro,
};
use editor::prancha::tabelas::{
    MudancaDePena, TipoDeTabela, cor_de_texto, espessura_de_texto, rgb_do_aci, texto_da_cor,
    texto_da_espessura,
};
use editor::prancha::{FerramentaDaPrancha, QuadroDaPrancha};
use editor::{Aba, Modificadores, Sessao};
use modelo::{
    CAMPOS_DO_CARIMBO_PADRAO, CampoAutomatico, DefinicaoDeVista, ESCALAS_NORMALIZADAS,
    EscalaDaVista, FormatoDaPrancha, Id, ModeloDoCarimbo, Orientacao, OrigemDoCampo, Prancha,
    Projeto, SerieDePapel, valores_automaticos,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use vista3d::desenho2d::{Cena2D, Janela2D, Renderizador2D};

use crate::arquivo_ui::Ctx;
use crate::planta_ui::{
    DadosDosRotulos, Rotulos, botao_do_slint, movel_selecionado, passos_da_roda, rotulo_do_cursor,
    rotulos_da_planta,
};
use crate::teclado::Destino;
use crate::{
    CampoCarimboUi, Janela, LinhaCampoImportadoUi, LinhaMarcaUi, LinhaPenaUi, LinhaPranchaUi,
    LinhaTabelaUi, LinhaVistaUi, PranchaUi, carimbo_disco, saida_disco, tabelas_disco,
};

/// Tempo máximo entre dois cliques esquerdos para valer como duplo clique.
pub const DUPLO_CLIQUE: Duration = Duration::from_millis(400);
/// O quanto o mouse pode andar, em pixels, entre os dois cliques do duplo clique.
pub const DISTANCIA_DO_DUPLO_CLIQUE_PX: f64 = 6.0;

// ---------------------------------------------------------------------------------------
// Os formatos e as escalas que a tela oferece
// ---------------------------------------------------------------------------------------

/// Os formatos da lista: A0 a A4, paisagem e retrato.
pub fn formatos_da_tela() -> Vec<FormatoDaPrancha> {
    SerieDePapel::TODAS
        .into_iter()
        .flat_map(|serie| {
            [Orientacao::Paisagem, Orientacao::Retrato]
                .into_iter()
                .map(move |orientacao| FormatoDaPrancha::Normalizado { serie, orientacao })
        })
        .collect()
}

/// A posição do formato na lista ([`formatos_da_tela`]); o personalizado vem depois das dez.
pub fn indice_do_formato(f: &FormatoDaPrancha) -> usize {
    formatos_da_tela()
        .iter()
        .position(|g| g == f)
        .unwrap_or(formatos_da_tela().len())
}

fn indice_da_escala(e: EscalaDaVista) -> i32 {
    ESCALAS_NORMALIZADAS
        .iter()
        .position(|d| *d == e.denominador())
        .map_or(-1, |i| i as i32)
}

fn rotulos_das_escalas() -> Vec<String> {
    ESCALAS_NORMALIZADAS
        .iter()
        .map(|d| format!("1:{d}"))
        .collect()
}

/// A data de hoje, `AAAA-MM-DD` (a hora do computador).
pub fn data_de_hoje() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// As opções da lista de tabelas de uma prancha: a primeira é a padrão do programa (a prancha
/// não escolheu), depois as prontas e as da empresa; se a prancha aponta para um nome que não
/// existe, ele vem no fim, marcado. O segundo valor é o nome que a opção grava na prancha.
pub fn opcoes_de_tabelas(
    sessao: &Sessao,
    prancha: Option<Id<Prancha>>,
) -> Vec<(String, Option<String>)> {
    let mut v: Vec<(String, Option<String>)> =
        vec![("Padrão do programa (Axiordos ABNT)".to_owned(), None)];
    for l in sessao.prancha().tabelas().linhas() {
        let rotulo = match l.tipo {
            TipoDeTabela::Pronta => format!("{} (pronta)", l.nome),
            TipoDeTabela::DaEmpresa => l.nome.clone(),
        };
        v.push((rotulo, Some(l.nome)));
    }
    if let Some(p) = prancha.and_then(|p| sessao.projeto().obter(p))
        && let Some(nome) = &p.tabela_de_penas
        && !v
            .iter()
            .any(|(_, n)| n.as_deref().is_some_and(|n| modelo::mesmo_nome(n, nome)))
    {
        v.push((format!("«{nome}» (não existe)"), Some(nome.clone())));
    }
    v
}

// ---------------------------------------------------------------------------------------
// Os painéis
// ---------------------------------------------------------------------------------------

/// Tudo o que os painéis mostram (menos os diálogos), por valor: compara-se com o que a janela
/// já mostra e só o que mudou é reescrito.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paineis {
    pub tem_prancha: bool,
    pub pranchas: Vec<LinhaPranchaUi>,
    pub vistas: Vec<LinhaVistaUi>,
    pub tem_vista: bool,
    pub vista_nome: String,
    pub vista_info: String,
    pub vista_escala: i32,
    pub do_seletor: String,
    pub pode_criar_vista: bool,
    pub prancha_nome: String,
    pub prancha_numero: String,
    pub prancha_formato: i32,
    pub formatos: Vec<String>,
    pub tabelas_opcoes: Vec<String>,
    pub prancha_tabela: i32,
    pub carimbo: Vec<CampoCarimboUi>,
    /// O carimbo que a prancha usa ("Carimbo padrão Axiordos" ou o bloco importado).
    pub carimbo_modelo: String,
    /// A prancha usa um carimbo de bloco (importado): "Voltar ao padrão" faz sentido.
    pub carimbo_e_bloco: bool,
    /// O carimbo da empresa (o das pranchas novas), em texto para o painel.
    pub carimbo_empresa: String,
    pub tem_carimbo_da_empresa: bool,
    pub revisao: String,
    pub tem_janela: bool,
    pub janela_titulo: String,
    pub janela_vista: String,
    pub janela_escala: i32,
    pub janela_travada: bool,
    pub janela_medidas: String,
    pub janela_com_vista: bool,
    pub dentro_da_vista: String,
    pub colocando: String,
    pub espessuras: bool,
    pub zoom: String,
    pub pode_detalhe: bool,
}

/// O rótulo do que o seletor de vista da aba Planta mostra, para o texto sob "Criar vista".
fn texto_do_seletor(que: &QueMostrar) -> String {
    let opcao = editor::planta::OpcaoDeVista::de(que);
    format!("Seletor da Planta: {}", opcao.rotulo())
}

/// O texto de "A3 paisagem · 2 vistas" de uma vista na lista.
fn info_da_vista(l: &operacoes::LinhaDaVista) -> String {
    let janelas = match l.janelas {
        0 => "não está em prancha".to_owned(),
        1 => "1 janela".to_owned(),
        n => format!("{n} janelas"),
    };
    format!(
        "{} · {}{} · {janelas}",
        l.escala.rotulo(),
        l.tipo,
        if l.tem_anotacoes { " · anotada" } else { "" }
    )
}

/// As etiquetas dos atributos (ATTDEF) do bloco `nome` do desenho da prancha, na ordem do bloco
/// (vazio se o bloco ou o desenho não existe).
fn etiquetas_do_bloco(projeto: &Projeto, prancha: Id<Prancha>, nome: &str) -> Vec<String> {
    let Some((_, d)) = projeto.vista().desenho_da_prancha(prancha) else {
        return Vec::new();
    };
    let Some(bloco) = d.documento.bloco(nome) else {
        return Vec::new();
    };
    bloco
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::DefinicaoAtributo(a) => Some(a.etiqueta.clone()),
            _ => None,
        })
        .collect()
}

/// As etiquetas do bloco do carimbo da prancha que **não** são de um campo automático, sem repetir
/// nem vazias, na ordem do bloco: são os campos que a pessoa preenche à mão.
fn etiquetas_livres_do_bloco(
    projeto: &Projeto,
    prancha: Id<Prancha>,
    carimbo: &modelo::Carimbo,
) -> Vec<String> {
    let ModeloDoCarimbo::Bloco { nome } = &carimbo.modelo else {
        return Vec::new();
    };
    let mut livres: Vec<String> = Vec::new();
    for etiqueta in etiquetas_do_bloco(projeto, prancha, nome) {
        if CampoAutomatico::da_etiqueta(&etiqueta).is_none()
            && !cad2d::caderno::e_campo_interno_do_caderno(&etiqueta)
            && !etiqueta.trim().is_empty()
            && !livres.contains(&etiqueta)
        {
            livres.push(etiqueta);
        }
    }
    livres
}

/// Monta os painéis do projeto e do estado da prancha.
pub fn calcular_paineis(sessao: &Sessao, ui: &EstadoDaAbaPrancha) -> Paineis {
    let projeto = sessao.projeto();
    let e = sessao.prancha();
    let ativa = e.prancha_ativa();
    let formatos = formatos_da_tela();
    let mut p = Paineis {
        tem_prancha: ativa.is_some(),
        pranchas: linhas_das_pranchas(projeto)
            .into_iter()
            .map(|l| LinhaPranchaUi {
                numero: format!("{:02}", l.numero).into(),
                nome: l.nome.as_str().into(),
                info: l.info.as_str().into(),
                ativa: Some(l.id) == ativa,
            })
            .collect(),
        formatos: formatos.iter().map(FormatoDaPrancha::rotulo).collect(),
        do_seletor: texto_do_seletor(&sessao.planta().que_mostrar()),
        pode_criar_vista: operacoes::tipo_da_vista_do_seletor(&sessao.planta().que_mostrar())
            .is_some(),
        espessuras: e.espessuras_visiveis(),
        zoom: if ativa.is_some() {
            format!("Zoom {}%", e.zoom_em_porcento().round() as i64)
        } else {
            String::new()
        },
        pode_detalhe: movel_selecionado(sessao).is_some(),
        ..Paineis::default()
    };
    p.tem_carimbo_da_empresa = e.carimbo_da_empresa().is_some();
    p.carimbo_empresa = match e.carimbo_da_empresa() {
        Some(c) => format!(
            "Carimbo da empresa: bloco «{}». As pranchas novas nascem com ele.",
            c.nome()
        ),
        None => "Sem carimbo da empresa: as pranchas novas usam o padrão Axiordos.".to_owned(),
    };
    // As vistas e a escolhida.
    let vistas = linhas_das_vistas(projeto);
    p.vistas = vistas
        .iter()
        .map(|l| LinhaVistaUi {
            nome: l.nome.as_str().into(),
            info: info_da_vista(l).into(),
            selecionada: Some(l.id) == ui.vista,
        })
        .collect();
    if let Some(l) = vistas.iter().find(|l| Some(l.id) == ui.vista) {
        p.tem_vista = true;
        p.vista_nome = l.nome.clone();
        p.vista_info = info_da_vista(l);
        p.vista_escala = indice_da_escala(l.escala);
    }
    // A prancha aberta.
    if let Some(prancha) = ativa.and_then(|a| projeto.obter(a).map(|x| (a, x))) {
        let (id, x) = prancha;
        p.prancha_nome = x.nome.clone();
        p.prancha_numero = x.numero.to_string();
        p.prancha_formato = indice_do_formato(&x.formato) as i32;
        let mut formatos_rotulos = p.formatos.clone();
        if indice_do_formato(&x.formato) >= formatos_rotulos.len() {
            formatos_rotulos.push(format!("{} (personalizado)", x.formato.rotulo()));
        }
        p.formatos = formatos_rotulos;
        let opcoes = opcoes_de_tabelas(sessao, Some(id));
        p.prancha_tabela = match &x.tabela_de_penas {
            None => 0,
            Some(n) => opcoes
                .iter()
                .position(|(_, o)| o.as_deref().is_some_and(|o| modelo::mesmo_nome(o, n)))
                .unwrap_or(0) as i32,
        };
        p.tabelas_opcoes = opcoes.into_iter().map(|(r, _)| r).collect();
        p.revisao = x.carimbo.revisao.clone();
        let automaticos = valores_automaticos(projeto.vista(), id, e.hoje()).unwrap_or_default();
        let valor_automatico = |c: CampoAutomatico| {
            automaticos
                .iter()
                .find(|(a, _)| *a == c)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        match &x.carimbo.modelo {
            ModeloDoCarimbo::AxiordosPadrao => {
                for c in CAMPOS_DO_CARIMBO_PADRAO {
                    let (valor, automatico) = match c.origem {
                        OrigemDoCampo::Automatico(a) => (valor_automatico(a), true),
                        OrigemDoCampo::Livre => (
                            x.carimbo
                                .campos
                                .get(c.etiqueta)
                                .cloned()
                                .unwrap_or_default(),
                            false,
                        ),
                    };
                    p.carimbo.push(CampoCarimboUi {
                        etiqueta: c.etiqueta.into(),
                        rotulo: c.rotulo.into(),
                        valor: valor.into(),
                        automatico,
                    });
                }
            }
            ModeloDoCarimbo::Bloco { nome } => {
                // Dos campos automáticos, os que o bloco tem (um atributo com a etiqueta deles).
                let etiquetas_do_bloco = etiquetas_do_bloco(projeto, id, nome);
                for c in CampoAutomatico::TODOS
                    .into_iter()
                    .filter(|c| etiquetas_do_bloco.iter().any(|e| e == c.etiqueta()))
                {
                    p.carimbo.push(CampoCarimboUi {
                        etiqueta: c.etiqueta().into(),
                        rotulo: c.rotulo().into(),
                        valor: valor_automatico(c).into(),
                        automatico: true,
                    });
                }
                // Os campos livres do bloco (os atributos que não são automáticos) aparecem mesmo
                // vazios, para a pessoa preencher; depois, o que já estava preenchido e o bloco
                // não tem (sobra de outro carimbo).
                let mut livres: Vec<String> = etiquetas_livres_do_bloco(projeto, id, &x.carimbo);
                for etiqueta in x.carimbo.campos.keys() {
                    // R4: os campos internos do caderno não aparecem como campos livres.
                    if !livres.contains(etiqueta)
                        && !cad2d::caderno::e_campo_interno_do_caderno(etiqueta)
                    {
                        livres.push(etiqueta.clone());
                    }
                }
                for etiqueta in livres {
                    let valor = x.carimbo.campos.get(&etiqueta).cloned().unwrap_or_default();
                    p.carimbo.push(CampoCarimboUi {
                        etiqueta: etiqueta.as_str().into(),
                        rotulo: etiqueta.as_str().into(),
                        valor: valor.into(),
                        automatico: false,
                    });
                }
            }
        }
        p.carimbo_e_bloco = matches!(x.carimbo.modelo, ModeloDoCarimbo::Bloco { .. });
        p.carimbo_modelo = match &x.carimbo.modelo {
            ModeloDoCarimbo::AxiordosPadrao => {
                "Esta prancha usa o carimbo padrão Axiordos.".to_owned()
            }
            ModeloDoCarimbo::Bloco { nome } => {
                format!("Esta prancha usa o carimbo importado, bloco «{nome}».")
            }
        };
        // A janela selecionada.
        if let Some(j) = e.janela_selecionada()
            && let Some(i) = janelas_da_prancha(projeto, id)
                .into_iter()
                .find(|i| i.id == j)
        {
            p.tem_janela = true;
            p.janela_titulo = format!("Janela {}", i.numero);
            p.janela_vista = match (&i.nome_da_vista, i.vista) {
                (Some(n), _) => n.clone(),
                (None, Some(_)) => "vista apagada".to_owned(),
                (None, None) => "sem vista".to_owned(),
            };
            p.janela_com_vista = i.nome_da_vista.is_some();
            p.janela_escala = i.escala.map_or(-1, indice_da_escala);
            p.janela_travada = i.travada;
            p.janela_medidas = format!(
                "{} x {} mm",
                crate::formato::mm(i.retangulo.largura()),
                crate::formato::mm(i.retangulo.altura())
            );
        }
        if let Some(d) = e.dentro() {
            p.dentro_da_vista = projeto
                .obter(d.vista)
                .map(|v| format!("{} (1:{})", v.nome, d.denominador))
                .unwrap_or_default();
        }
        if let FerramentaDaPrancha::ColocarVista(v) = e.ferramenta() {
            p.colocando = projeto.obter(v).map(|v| v.nome.clone()).unwrap_or_default();
        }
    }
    p
}

fn texto_do_model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn strings(v: &[String]) -> ModelRc<SharedString> {
    texto_do_model(v.iter().map(SharedString::from).collect())
}

/// Escreve na janela os painéis que mudaram desde `anterior`.
pub fn escrever_paineis(app: &Janela, p: &Paineis, anterior: Option<&Paineis>) {
    let ui = app.global::<PranchaUi>();
    macro_rules! se_mudou {
        ($campo:ident, $corpo:expr) => {
            if anterior.is_none_or(|a| a.$campo != p.$campo) {
                $corpo
            }
        };
    }
    se_mudou!(tem_prancha, ui.set_tem_prancha(p.tem_prancha));
    se_mudou!(
        pranchas,
        ui.set_pranchas(texto_do_model(p.pranchas.clone()))
    );
    se_mudou!(vistas, ui.set_vistas(texto_do_model(p.vistas.clone())));
    se_mudou!(tem_vista, ui.set_tem_vista(p.tem_vista));
    se_mudou!(vista_nome, ui.set_vista_nome(p.vista_nome.as_str().into()));
    se_mudou!(vista_info, ui.set_vista_info(p.vista_info.as_str().into()));
    se_mudou!(vista_escala, ui.set_vista_escala(p.vista_escala));
    se_mudou!(do_seletor, ui.set_do_seletor(p.do_seletor.as_str().into()));
    se_mudou!(
        pode_criar_vista,
        ui.set_pode_criar_vista(p.pode_criar_vista)
    );
    se_mudou!(
        prancha_nome,
        ui.set_prancha_nome(p.prancha_nome.as_str().into())
    );
    se_mudou!(
        prancha_numero,
        ui.set_prancha_numero(p.prancha_numero.as_str().into())
    );
    se_mudou!(prancha_formato, ui.set_prancha_formato(p.prancha_formato));
    se_mudou!(formatos, ui.set_formatos(strings(&p.formatos)));
    se_mudou!(
        tabelas_opcoes,
        ui.set_tabelas_opcoes(strings(&p.tabelas_opcoes))
    );
    se_mudou!(prancha_tabela, ui.set_prancha_tabela(p.prancha_tabela));
    se_mudou!(carimbo, ui.set_carimbo(texto_do_model(p.carimbo.clone())));
    se_mudou!(
        carimbo_modelo,
        ui.set_carimbo_modelo(p.carimbo_modelo.as_str().into())
    );
    se_mudou!(carimbo_e_bloco, ui.set_carimbo_e_bloco(p.carimbo_e_bloco));
    se_mudou!(
        carimbo_empresa,
        ui.set_carimbo_empresa(p.carimbo_empresa.as_str().into())
    );
    se_mudou!(
        tem_carimbo_da_empresa,
        ui.set_tem_carimbo_da_empresa(p.tem_carimbo_da_empresa)
    );
    se_mudou!(revisao, ui.set_revisao(p.revisao.as_str().into()));
    se_mudou!(tem_janela, ui.set_tem_janela(p.tem_janela));
    se_mudou!(
        janela_titulo,
        ui.set_janela_titulo(p.janela_titulo.as_str().into())
    );
    se_mudou!(
        janela_vista,
        ui.set_janela_vista(p.janela_vista.as_str().into())
    );
    se_mudou!(janela_escala, ui.set_janela_escala(p.janela_escala));
    se_mudou!(janela_travada, ui.set_janela_travada(p.janela_travada));
    se_mudou!(
        janela_medidas,
        ui.set_janela_medidas(p.janela_medidas.as_str().into())
    );
    se_mudou!(
        janela_com_vista,
        ui.set_janela_com_vista(p.janela_com_vista)
    );
    se_mudou!(
        dentro_da_vista,
        ui.set_dentro_da_vista(p.dentro_da_vista.as_str().into())
    );
    se_mudou!(colocando, ui.set_colocando(p.colocando.as_str().into()));
    se_mudou!(espessuras, ui.set_espessuras(p.espessuras));
    se_mudou!(zoom, ui.set_zoom(p.zoom.as_str().into()));
    se_mudou!(pode_detalhe, ui.set_pode_detalhe(p.pode_detalhe));
}

// ---------------------------------------------------------------------------------------
// Os diálogos (o que mostram, por valor)
// ---------------------------------------------------------------------------------------

/// O que os diálogos mostram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dialogos {
    pub nova: bool,
    pub nova_sugestao: String,
    pub exportar: bool,
    pub exportar_pranchas: Vec<LinhaMarcaUi>,
    pub exportar_como: i32,
    pub exportar_pronto: bool,
    pub exportar_resumo: String,
    pub exportar_avisos: Vec<String>,
    pub exportar_mensagem: String,
    /// O diálogo é o do DXF (e não o do PDF).
    pub exportar_dxf: bool,
    /// O DXF está sendo gerado numa thread.
    pub exportar_gerando: bool,
    pub imprimir: bool,
    pub imprimir_titulo: String,
    pub imprimir_aviso: String,
    pub imprimir_avisos: Vec<String>,
    pub imprimir_mensagem: String,
    pub penas: bool,
    pub tabelas: Vec<LinhaTabelaUi>,
    pub tabela_editavel: bool,
    pub tabela_nome: String,
    pub tabela_descricao: String,
    pub linhas_das_penas: Vec<LinhaPenaUi>,
    pub pena_aci: i32,
    pub pena_cor: String,
    pub pena_espessura: String,
    pub pena_intensidade: String,
    pub penas_mensagem: String,
    pub penas_mensagem_e_erro: bool,
    pub penas_relatorio: Vec<String>,
    // ---- importar carimbo
    pub carimbo_importar: bool,
    pub carimbo_arquivo: String,
    pub carimbo_blocos: Vec<String>,
    pub carimbo_bloco: i32,
    pub carimbo_info: String,
    pub carimbo_avisos: Vec<String>,
    pub carimbo_campos: Vec<LinhaCampoImportadoUi>,
    pub carimbo_todas: bool,
    pub carimbo_guardar: bool,
    pub carimbo_mensagem: String,
    pub carimbo_mensagem_e_erro: bool,
}

fn escrever_dialogos(app: &Janela, d: &Dialogos, anterior: Option<&Dialogos>) {
    let ui = app.global::<PranchaUi>();
    macro_rules! se_mudou {
        ($campo:ident, $corpo:expr) => {
            if anterior.is_none_or(|a| a.$campo != d.$campo) {
                $corpo
            }
        };
    }
    se_mudou!(nova, ui.set_nova_aberta(d.nova));
    se_mudou!(
        nova_sugestao,
        ui.set_nova_sugestao(d.nova_sugestao.as_str().into())
    );
    se_mudou!(exportar, ui.set_exportar_aberta(d.exportar));
    se_mudou!(
        exportar_pranchas,
        ui.set_exportar_pranchas(texto_do_model(d.exportar_pranchas.clone()))
    );
    se_mudou!(exportar_como, ui.set_exportar_como(d.exportar_como));
    se_mudou!(exportar_pronto, ui.set_exportar_pronto(d.exportar_pronto));
    se_mudou!(
        exportar_resumo,
        ui.set_exportar_resumo(d.exportar_resumo.as_str().into())
    );
    se_mudou!(
        exportar_avisos,
        ui.set_exportar_avisos(strings(&d.exportar_avisos))
    );
    se_mudou!(
        exportar_mensagem,
        ui.set_exportar_mensagem(d.exportar_mensagem.as_str().into())
    );
    se_mudou!(exportar_dxf, ui.set_exportar_dxf(d.exportar_dxf));
    se_mudou!(
        exportar_gerando,
        ui.set_exportar_gerando(d.exportar_gerando)
    );
    se_mudou!(imprimir, ui.set_imprimir_aberta(d.imprimir));
    se_mudou!(
        imprimir_titulo,
        ui.set_imprimir_titulo(d.imprimir_titulo.as_str().into())
    );
    se_mudou!(
        imprimir_aviso,
        ui.set_imprimir_aviso(d.imprimir_aviso.as_str().into())
    );
    se_mudou!(
        imprimir_avisos,
        ui.set_imprimir_avisos(strings(&d.imprimir_avisos))
    );
    se_mudou!(
        imprimir_mensagem,
        ui.set_imprimir_mensagem(d.imprimir_mensagem.as_str().into())
    );
    se_mudou!(penas, ui.set_penas_aberta(d.penas));
    se_mudou!(tabelas, ui.set_tabelas(texto_do_model(d.tabelas.clone())));
    se_mudou!(tabela_editavel, ui.set_tabela_editavel(d.tabela_editavel));
    se_mudou!(
        tabela_nome,
        ui.set_tabela_nome(d.tabela_nome.as_str().into())
    );
    se_mudou!(
        tabela_descricao,
        ui.set_tabela_descricao(d.tabela_descricao.as_str().into())
    );
    se_mudou!(
        linhas_das_penas,
        ui.set_penas(texto_do_model(d.linhas_das_penas.clone()))
    );
    se_mudou!(pena_aci, ui.set_pena_aci(d.pena_aci));
    se_mudou!(pena_cor, ui.set_pena_cor(d.pena_cor.as_str().into()));
    se_mudou!(
        pena_espessura,
        ui.set_pena_espessura(d.pena_espessura.as_str().into())
    );
    se_mudou!(
        pena_intensidade,
        ui.set_pena_intensidade(d.pena_intensidade.as_str().into())
    );
    se_mudou!(
        penas_mensagem,
        ui.set_penas_mensagem(d.penas_mensagem.as_str().into())
    );
    se_mudou!(
        penas_mensagem_e_erro,
        ui.set_penas_mensagem_e_erro(d.penas_mensagem_e_erro)
    );
    se_mudou!(
        penas_relatorio,
        ui.set_penas_relatorio(strings(&d.penas_relatorio))
    );
    se_mudou!(
        carimbo_importar,
        ui.set_carimbo_importar_aberta(d.carimbo_importar)
    );
    se_mudou!(
        carimbo_arquivo,
        ui.set_carimbo_arquivo(d.carimbo_arquivo.as_str().into())
    );
    se_mudou!(
        carimbo_blocos,
        ui.set_carimbo_blocos(strings(&d.carimbo_blocos))
    );
    se_mudou!(carimbo_bloco, ui.set_carimbo_bloco(d.carimbo_bloco));
    se_mudou!(
        carimbo_info,
        ui.set_carimbo_info(d.carimbo_info.as_str().into())
    );
    se_mudou!(
        carimbo_avisos,
        ui.set_carimbo_avisos(strings(&d.carimbo_avisos))
    );
    se_mudou!(
        carimbo_campos,
        ui.set_carimbo_campos(texto_do_model(d.carimbo_campos.clone()))
    );
    se_mudou!(carimbo_todas, ui.set_carimbo_todas(d.carimbo_todas));
    se_mudou!(carimbo_guardar, ui.set_carimbo_guardar(d.carimbo_guardar));
    se_mudou!(
        carimbo_mensagem,
        ui.set_carimbo_mensagem(d.carimbo_mensagem.as_str().into())
    );
    se_mudou!(
        carimbo_mensagem_e_erro,
        ui.set_carimbo_mensagem_e_erro(d.carimbo_mensagem_e_erro)
    );
}

// ---------------------------------------------------------------------------------------
// O estado
// ---------------------------------------------------------------------------------------

#[derive(Default)]
struct DialogoDeExportar {
    aberto: bool,
    marcadas: Vec<(Id<Prancha>, bool)>,
    como_por_prancha: bool,
    /// O diálogo é o do DXF (o mesmo do PDF, com outro formato).
    como_dxf: bool,
    /// O DXF está sendo gerado numa thread (ver [`TrabalhoDoDxf`]).
    gerando: bool,
    /// O que foi gerado. Para o DXF é a mesma forma do PDF: arquivos (`.dxf`) e avisos.
    saida: Option<SaidaDePdfs>,
    mensagem: String,
}

/// A resposta da thread do DXF: o número do pedido a que responde e o resultado.
type RespostaDoDxf = (u64, Result<SaidaDeDxfs, String>);

/// A geração do DXF que vai para uma **thread** (uma prancha grande leva segundos; a tela mostra
/// "Gerando…" em vez de travar). Leva uma cópia do projeto: a pessoa pode seguir mexendo, e o que
/// chegar depois de o diálogo mudar é ignorado (o número do pedido não bate).
pub struct TrabalhoDoDxf {
    projeto: Projeto,
    pedido: PedidoDeExportacao,
    sequencia: u64,
    pronto: Arc<Mutex<Option<RespostaDoDxf>>>,
}

impl TrabalhoDoDxf {
    /// Gera o DXF (na thread) e guarda a resposta. Um pânico na geração vira um erro em português
    /// em vez de deixar o diálogo em "Gerando…" para sempre.
    pub fn executar(self) {
        let TrabalhoDoDxf {
            projeto,
            pedido,
            sequencia,
            pronto,
        } = self;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            gerar_dxfs(&projeto, &pedido)
        }))
        .unwrap_or_else(|_| Err("A geração do DXF falhou de forma inesperada.".to_owned()));
        if let Ok(mut g) = pronto.lock() {
            *g = Some((sequencia, r));
        }
    }
}

/// O diálogo de importar o carimbo da empresa de um DXF.
#[derive(Default)]
struct DialogoDoCarimbo {
    aberto: bool,
    /// O nome do arquivo escolhido (sem a pasta).
    arquivo: String,
    importado: Option<CarimboImportado>,
    /// O carimbo (bloco) escolhido entre os que o arquivo oferece.
    candidato: usize,
    /// O destino de cada campo do carimbo escolhido (começa no sugerido; a pessoa troca).
    destinos: Vec<DestinoDoCampo>,
    /// Aplicar em todas as pranchas (senão, só na aberta).
    todas: bool,
    /// Guardar como o carimbo da empresa (as pranchas novas nascem com ele).
    guardar: bool,
    mensagem: String,
    erro: bool,
}

/// As opções de destino de um campo, na ordem da lista: 0 = preenchido à mão, 1.. = os campos
/// automáticos ([`CampoAutomatico::TODOS`]).
pub fn opcoes_de_destino() -> Vec<String> {
    std::iter::once("Preenchido à mão".to_owned())
        .chain(
            CampoAutomatico::TODOS
                .iter()
                .map(|c| format!("{} (automático)", c.rotulo())),
        )
        .collect()
}

fn indice_do_destino(d: DestinoDoCampo) -> i32 {
    match d {
        DestinoDoCampo::AMao => 0,
        DestinoDoCampo::Automatico(c) => {
            1 + CampoAutomatico::TODOS
                .iter()
                .position(|x| *x == c)
                .unwrap_or(0) as i32
        }
    }
}

fn destino_do_indice(i: usize) -> Option<DestinoDoCampo> {
    match i {
        0 => Some(DestinoDoCampo::AMao),
        n => CampoAutomatico::TODOS
            .get(n - 1)
            .map(|c| DestinoDoCampo::Automatico(*c)),
    }
}

#[derive(Default)]
struct DialogoDeImprimir {
    aberto: bool,
    impressao: Option<Impressao>,
    titulo: String,
    mensagem: String,
}

#[derive(Default)]
struct DialogoDePenas {
    aberto: bool,
    tabela: Option<String>,
    aci: usize,
    mensagem: String,
    erro: bool,
    relatorio: Vec<String>,
}

/// Um quadro pronto para o renderizador.
pub struct PreparadoDaPrancha {
    pub cena: Cena2D,
    pub janela: Janela2D,
    pub largura: u32,
    pub altura: u32,
    pub rotulos: Rotulos,
    pub paineis: Paineis,
    pub dialogos: Dialogos,
}

/// O estado da aba Prancha.
#[derive(Default)]
pub struct EstadoDaAbaPrancha {
    /// O renderizador 2D da folha, criado quando o Slint entrega o dispositivo.
    pub render: Option<Renderizador2D>,
    conversor: ConversorDePrancha,
    /// A folha precisa de um quadro novo (mouse, roda, ação, redimensionamento).
    pub suja: bool,
    tamanho: Option<(u32, u32)>,
    versao_do_ultimo: Option<u64>,
    /// A folha toda na área, no próximo quadro (a prancha abriu, mudou de formato ou a área
    /// mudou de tamanho pela primeira vez).
    enquadrar_no_proximo: bool,
    ultimo_clique: Option<(Instant, (f64, f64))>,
    ultimo_meio: Option<Instant>,
    /// A vista escolhida na lista da esquerda.
    pub vista: Option<Id<DefinicaoDeVista>>,
    /// A última janela selecionada que a lista de vistas acompanhou (escolher uma janela na folha
    /// escolhe a vista dela na lista).
    janela_acompanhada: Option<Id<modelo::Entidade2D>>,
    exportar: DialogoDeExportar,
    imprimir: DialogoDeImprimir,
    penas: DialogoDePenas,
    carimbo: DialogoDoCarimbo,
    nova: bool,
    /// O número do último pedido de DXF para a thread (um resultado de outro número é ignorado).
    sequencia_do_dxf: u64,
    /// Onde a thread do DXF deixa a resposta.
    dxf_pronto: Arc<Mutex<Option<RespostaDoDxf>>>,
    /// A última mensagem de uma ação (recusa ou resultado), para o aviso sobre a folha.
    mensagem: String,
    /// O arquivo das tabelas de penas da empresa.
    pub caminho_das_tabelas: Option<PathBuf>,
    /// O JSON do carimbo da empresa (o DXF dele fica ao lado).
    pub caminho_do_carimbo: Option<PathBuf>,
    /// Quando se tentou gravar o carimbo da empresa pela última vez sem conseguir.
    pub(crate) ultima_falha_do_carimbo: Option<Instant>,
    /// Os rótulos e os painéis que a janela já mostra.
    pub rotulos_espelhados: Option<Rotulos>,
    pub paineis_espelhados: Option<Paineis>,
    dialogos_espelhados: Option<Dialogos>,
    pub versao_das_linhas: i32,
    sequencia_de_impressao: u32,
    /// Quando se tentou gravar as tabelas pela última vez sem conseguir (para tentar de novo no
    /// quadro ocioso, mas não a cada tique).
    pub(crate) ultima_falha_das_tabelas: Option<Instant>,
    /// O cenário de captura de tela a montar no primeiro quadro (`AXIORDOS_TESTE_PRANCHA`).
    #[cfg(debug_assertions)]
    pub cenario: Option<String>,
}

impl EstadoDaAbaPrancha {
    /// O estado de um programa que acabou de abrir, com o arquivo das tabelas de penas e o do
    /// carimbo da empresa.
    pub fn novo(caminho_das_tabelas: Option<PathBuf>, caminho_do_carimbo: Option<PathBuf>) -> Self {
        EstadoDaAbaPrancha {
            caminho_das_tabelas,
            caminho_do_carimbo,
            suja: true,
            ..Self::default()
        }
    }

    /// Trocou o projeto: a vista escolhida, os diálogos e a mensagem eram do outro.
    pub fn projeto_trocou(&mut self) {
        self.vista = None;
        self.janela_acompanhada = None;
        self.exportar = DialogoDeExportar::default();
        self.imprimir = DialogoDeImprimir::default();
        self.penas = DialogoDePenas::default();
        self.carimbo = DialogoDoCarimbo::default();
        self.nova = false;
        self.mensagem.clear();
        self.enquadrar_no_proximo = true;
        self.paineis_espelhados = None;
        self.dialogos_espelhados = None;
        self.suja = true;
    }

    /// A prancha mudou de dono ou de aba: a janela mostra rótulos de outra aba.
    pub fn esquecer_o_que_a_janela_mostra(&mut self) {
        self.rotulos_espelhados = None;
        self.paineis_espelhados = None;
        self.dialogos_espelhados = None;
        self.suja = true;
    }

    /// Algum diálogo da aba está aberto (o teclado é dele).
    pub fn tem_dialogo(&self) -> bool {
        self.nova
            || self.exportar.aberto
            || self.imprimir.aberto
            || self.penas.aberto
            || self.carimbo.aberto
    }

    /// O que a exportação gerou (para os testes).
    #[cfg(test)]
    pub fn saida_gerada_para_teste(&self) -> Option<SaidaDePdfs> {
        self.exportar.saida.clone()
    }

    /// As pranchas marcadas no diálogo de exportar (para os testes).
    #[cfg(test)]
    pub fn marcadas_para_teste(&self) -> Vec<Id<Prancha>> {
        self.exportar
            .marcadas
            .iter()
            .filter(|m| m.1)
            .map(|m| m.0)
            .collect()
    }

    /// Esc com um diálogo aberto fecha o do topo (o de cima na ordem da janela). Devolve `true` se
    /// fechou algum.
    pub fn fechar_dialogo_do_topo(&mut self) -> bool {
        self.suja = true;
        if self.carimbo.aberto {
            self.carimbo = DialogoDoCarimbo::default();
        } else if self.penas.aberto {
            self.penas.aberto = false;
        } else if self.imprimir.aberto {
            self.imprimir = DialogoDeImprimir::default();
        } else if self.exportar.aberto {
            self.exportar = DialogoDeExportar::default();
        } else if self.nova {
            self.nova = false;
        } else {
            return false;
        }
        true
    }

    /// Precisa desenhar um quadro agora? (`versao`: o contador de mudanças do projeto;
    /// `tamanho`: o da área em pixels.)
    pub fn precisa_de_quadro(&self, versao: u64, tamanho: (u32, u32)) -> bool {
        self.suja || self.tamanho != Some(tamanho) || self.versao_do_ultimo != Some(versao)
    }

    /// A aba abriu: se nenhuma prancha está aberta, abre a primeira (por número).
    pub fn ao_abrir_a_aba(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        self.enquadrar_no_proximo = true;
        if sessao.prancha().prancha_ativa().is_none()
            && let Some(l) = linhas_das_pranchas(sessao.projeto()).first()
        {
            let id = l.id;
            let _ = sessao.prancha_com(|e, m| e.ativar(m, Some(id)));
        }
    }

    // ------------------------------------------------------------------ mensagens e ações

    /// Roda uma operação e guarda a recusa (ou limpa a mensagem se deu certo).
    fn agir<R>(
        &mut self,
        sessao: &mut Sessao,
        f: impl FnOnce(
            &mut editor::prancha::EstadoDaPrancha,
            &mut editor::planta::Mundo<'_>,
        ) -> Result<R, String>,
    ) -> Option<R> {
        self.suja = true;
        match sessao.prancha_com(f) {
            Ok(r) => {
                self.mensagem.clear();
                Some(r)
            }
            Err(e) => {
                self.mensagem = e;
                None
            }
        }
    }

    fn id_da_prancha(&self, sessao: &Sessao) -> Result<Id<Prancha>, String> {
        sessao
            .prancha()
            .prancha_ativa()
            .ok_or_else(|| "Abra uma prancha primeiro.".to_owned())
    }

    /// Abre a prancha da posição `i` da lista (em ordem de número).
    pub fn abrir_prancha(&mut self, sessao: &mut Sessao, i: usize) {
        let Some(l) = linhas_das_pranchas(sessao.projeto()).into_iter().nth(i) else {
            return;
        };
        if self.agir(sessao, |e, m| e.ativar(m, Some(l.id))).is_some() {
            self.enquadrar_no_proximo = true;
        }
    }

    /// Cria uma prancha (nome em branco: "Prancha N") no formato `i` da lista e a abre.
    pub fn nova_prancha(&mut self, sessao: &mut Sessao, nome: &str, formato: usize) {
        let formato = formatos_da_tela()
            .get(formato)
            .copied()
            .unwrap_or(FormatoDaPrancha::A3_PAISAGEM);
        let nome = nome.trim().to_owned();
        let numero = sessao.projeto().vista().proximo_numero_de_prancha();
        let nome = if nome.is_empty() {
            format!("Prancha {numero}")
        } else {
            nome
        };
        if self
            .agir(sessao, |e, m| e.criar_prancha(m, &nome, formato))
            .is_some()
        {
            self.nova = false;
            self.enquadrar_no_proximo = true;
        }
    }

    pub fn apagar_prancha(&mut self, sessao: &mut Sessao) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        if self.agir(sessao, |e, m| e.apagar_prancha(m, id)).is_some() {
            self.mensagem = "Prancha apagada. Ctrl+Z desfaz.".to_owned();
            // Abre a que sobrou, se houver.
            self.ao_abrir_a_aba(sessao);
        }
    }

    pub fn renomear_prancha(&mut self, sessao: &mut Sessao, nome: &str) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        let nome = nome.trim();
        if nome.is_empty() {
            self.recusar_nome_em_branco("da prancha");
            return;
        }
        if sessao.projeto().obter(id).is_none_or(|p| p.nome == nome) {
            return;
        }
        if self
            .agir(sessao, |_, m| operacoes::renomear_prancha(m, id, nome))
            .is_none()
        {
            self.paineis_espelhados = None;
        }
    }

    /// Um nome em branco não vale: a mensagem aparece na folha e o campo volta ao nome de antes.
    fn recusar_nome_em_branco(&mut self, de_que: &str) {
        self.mensagem = format!("O nome {de_que} não pode ficar em branco.");
        self.suja = true;
        self.paineis_espelhados = None;
    }

    pub fn numerar_prancha(&mut self, sessao: &mut Sessao, numero: &str) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        let Ok(n) = numero.trim().parse::<u32>() else {
            self.mensagem = format!("«{}» não é um número de prancha.", numero.trim());
            self.suja = true;
            self.paineis_espelhados = None;
            return;
        };
        if sessao.projeto().obter(id).is_none_or(|p| p.numero == n) {
            return;
        }
        if self
            .agir(sessao, |_, m| operacoes::numerar_prancha(m, id, n))
            .is_none()
        {
            self.paineis_espelhados = None;
        }
    }

    pub fn formato_da_prancha(&mut self, sessao: &mut Sessao, i: usize) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        let Some(f) = formatos_da_tela().get(i).copied() else {
            return;
        };
        if sessao.projeto().obter(id).is_none_or(|p| p.formato == f) {
            return;
        }
        if let Some(aviso) = self.agir(sessao, |_, m| operacoes::mudar_formato(m, id, f)) {
            self.enquadrar_no_proximo = true;
            // Janelas trazidas para dentro da folha nova, ou travadas que ficaram fora.
            if let Some(aviso) = aviso {
                self.mensagem = aviso;
            }
        }
    }

    pub fn tabela_da_prancha(&mut self, sessao: &mut Sessao, i: usize) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        let opcoes = opcoes_de_tabelas(sessao, Some(id));
        let Some((_, nome)) = opcoes.get(i).cloned() else {
            return;
        };
        let atual = sessao
            .projeto()
            .obter(id)
            .and_then(|p| p.tabela_de_penas.clone());
        if atual == nome {
            return;
        }
        self.agir(sessao, |_, m| {
            operacoes::escolher_tabela_de_penas(m, id, nome.as_deref())
        });
    }

    // ------------------------------------------------------------------ vistas

    /// A vista da posição `i` da lista (por nome).
    fn vista_da_linha(&self, sessao: &Sessao, i: usize) -> Option<Id<DefinicaoDeVista>> {
        linhas_das_vistas(sessao.projeto()).get(i).map(|l| l.id)
    }

    pub fn escolher_vista(&mut self, sessao: &Sessao, i: usize) {
        self.vista = self.vista_da_linha(sessao, i);
        self.suja = true;
    }

    /// Cria uma vista nomeada do que o seletor de vista da aba Planta mostra agora.
    pub fn criar_vista_do_seletor(&mut self, sessao: &mut Sessao) {
        let que = sessao.planta().que_mostrar();
        if let Some(id) = self.agir(sessao, |_, m| {
            operacoes::criar_vista_do_seletor(m, &que, None, None)
        }) {
            self.vista = Some(id);
            let nome = sessao
                .projeto()
                .obter(id)
                .map(|v| v.nome.clone())
                .unwrap_or_default();
            self.mensagem = format!("Vista «{nome}» criada. Escolha «Pôr na folha».");
        }
    }

    pub fn renomear_vista(&mut self, sessao: &mut Sessao, nome: &str) {
        let Some(v) = self.vista else { return };
        let nome = nome.trim();
        if nome.is_empty() {
            self.recusar_nome_em_branco("da vista");
            return;
        }
        if sessao.projeto().obter(v).is_none_or(|d| d.nome == nome) {
            return;
        }
        if self
            .agir(sessao, |_, m| operacoes::renomear_vista(m, v, nome))
            .is_none()
        {
            self.paineis_espelhados = None;
        }
    }

    pub fn escala_da_vista(&mut self, sessao: &mut Sessao, i: usize) {
        let (Some(v), Some(d)) = (self.vista, ESCALAS_NORMALIZADAS.get(i).copied()) else {
            return;
        };
        if sessao
            .projeto()
            .obter(v)
            .is_none_or(|x| x.escala.denominador() == d)
        {
            return;
        }
        self.agir(sessao, |_, m| operacoes::mudar_escala_da_vista(m, v, d));
    }

    pub fn apagar_vista(&mut self, sessao: &mut Sessao) {
        let Some(v) = self.vista else { return };
        if self
            .agir(sessao, |_, m| operacoes::apagar_vista(m, v))
            .is_some()
        {
            self.vista = None;
            self.mensagem = "Vista apagada. Ctrl+Z desfaz.".to_owned();
        }
    }

    /// Escolhe a vista a pôr na folha: o próximo clique na folha a coloca.
    pub fn por_na_folha(&mut self, sessao: &mut Sessao) {
        let Some(v) = self.vista else { return };
        self.suja = true;
        if sessao.prancha().prancha_ativa().is_none() {
            self.mensagem = "Abra ou crie uma prancha antes de pôr uma vista nela.".to_owned();
            return;
        }
        self.mensagem.clear();
        sessao.prancha_com(|e, _| e.escolher_vista_para_colocar(v));
    }

    /// Escolhe a vista da posição `i` e a põe na folha (duplo clique na lista, menu da barra).
    pub fn por_vista_na_folha(&mut self, sessao: &mut Sessao, i: usize) {
        self.escolher_vista(sessao, i);
        self.por_na_folha(sessao);
    }

    pub fn detalhe_do_movel(&mut self, sessao: &mut Sessao) {
        let Some(movel) = movel_selecionado(sessao) else {
            self.mensagem = "Selecione um móvel no 3D para fazer o detalhe dele.".to_owned();
            self.suja = true;
            return;
        };
        self.agir(sessao, |e, m| e.colocar_detalhe_do_movel(m, movel, None));
    }

    // ------------------------------------------------------------------ janela e carimbo

    pub fn escala_da_janela(&mut self, sessao: &mut Sessao, i: usize) {
        let Some(d) = ESCALAS_NORMALIZADAS.get(i).copied() else {
            return;
        };
        let Some(vista) = self.vista_da_janela(sessao) else {
            return;
        };
        if sessao
            .projeto()
            .obter(vista)
            .is_none_or(|x| x.escala.denominador() == d)
        {
            return;
        }
        self.agir(sessao, |_, m| operacoes::mudar_escala_da_vista(m, vista, d));
    }

    fn vista_da_janela(&self, sessao: &Sessao) -> Option<Id<DefinicaoDeVista>> {
        let e = sessao.prancha();
        let (p, j) = e.prancha_ativa().zip(e.janela_selecionada())?;
        janelas_da_prancha(sessao.projeto(), p)
            .into_iter()
            .find(|i| i.id == j)
            .and_then(|i| i.vista)
    }

    pub fn travar_janela(&mut self, sessao: &mut Sessao, travar: bool) {
        self.agir(sessao, |e, m| e.travar_janela_selecionada(m, travar));
    }

    pub fn apagar_janela(&mut self, sessao: &mut Sessao) {
        self.agir(sessao, |e, m| e.apagar_janela_selecionada(m));
    }

    pub fn entrar_na_vista(&mut self, sessao: &mut Sessao) {
        self.agir(sessao, |e, m| {
            let j = e
                .janela_selecionada()
                .ok_or("Nenhuma janela selecionada.")?;
            e.entrar_na_vista(m, j)
        });
    }

    pub fn sair_da_vista(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        sessao.prancha_com(|e, m| e.sair_da_vista(m));
    }

    pub fn campo_do_carimbo(&mut self, sessao: &mut Sessao, etiqueta: &str, valor: &str) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        let atual = sessao
            .projeto()
            .obter(id)
            .and_then(|p| p.carimbo.campos.get(etiqueta).cloned())
            .unwrap_or_default();
        if atual == valor.trim() {
            return;
        }
        if self
            .agir(sessao, |_, m| {
                operacoes::definir_campo_do_carimbo(m, id, etiqueta, valor)
            })
            .is_none()
        {
            self.paineis_espelhados = None;
        }
    }

    pub fn revisao_editada(&mut self, sessao: &mut Sessao, revisao: &str) {
        let Ok(id) = self.id_da_prancha(sessao) else {
            return;
        };
        if sessao
            .projeto()
            .obter(id)
            .is_none_or(|p| p.carimbo.revisao == revisao.trim())
        {
            return;
        }
        if self
            .agir(sessao, |_, m| operacoes::definir_revisao(m, id, revisao))
            .is_none()
        {
            self.paineis_espelhados = None;
        }
    }

    // ------------------------------------------------------------------ barra

    pub fn zoom_100(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        sessao.prancha_com(|e, _| e.zoom_100());
    }

    pub fn ajustar_a_tela(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        sessao.prancha_com(|e, m| e.enquadrar_folha(m));
    }

    pub fn alternar_espessuras(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        sessao.prancha_com(|e, _| e.alternar_espessuras());
    }

    /// Um botão da barra (Cota, Texto): o mesmo caminho da linha de comando.
    pub fn acionar(&mut self, sessao: &mut Sessao, f: Ferramenta2D) {
        self.suja = true;
        sessao.prancha_com(|e, m| e.acionar(m, f));
    }

    // ------------------------------------------------------------------ ponteiro e teclado

    /// Um evento do ponteiro (`tipo`: 0 apertou, 1 soltou, 2 moveu), em pixels físicos. Devolve
    /// `true` se a tela precisa de um quadro novo.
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
                self.mensagem.clear();
                let mut duplo = false;
                match b {
                    BotaoDoMouse::Meio => {
                        if self
                            .ultimo_meio
                            .is_some_and(|t| agora.duration_since(t) < DUPLO_CLIQUE)
                        {
                            self.ultimo_meio = None;
                            sessao.prancha_com(|e, m| e.enquadrar_folha(m));
                        } else {
                            self.ultimo_meio = Some(agora);
                        }
                    }
                    BotaoDoMouse::Esquerdo => {
                        duplo = self.ultimo_clique.is_some_and(|(t, (ux, uy))| {
                            agora.duration_since(t) < DUPLO_CLIQUE
                                && (ux - x).hypot(uy - y) <= DISTANCIA_DO_DUPLO_CLIQUE_PX
                        });
                        self.ultimo_clique = if duplo { None } else { Some((agora, px)) };
                    }
                    BotaoDoMouse::Direito => {}
                }
                sessao.prancha_com(|e, m| {
                    e.botao_baixo(m, px, b, mods);
                    if duplo {
                        e.duplo_clique(m, px);
                    }
                });
            }
            (1, Some(b)) => sessao.prancha_com(|e, m| e.botao_cima(m, px, b, mods)),
            (2, _) => sessao.prancha_com(|e, m| e.mover_mouse(m, px, mods)),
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
        sessao.prancha_com(|e, m| e.roda(m, passos, (x, y)));
        self.suja = true;
        true
    }

    /// Uma tecla de comando. Devolve o texto que as setas do histórico põem no campo e o que o Esc
    /// limpa.
    pub fn tecla(&mut self, sessao: &mut Sessao, tecla: TeclaDeComando) -> Option<String> {
        self.suja = true;
        self.mensagem.clear();
        let r = sessao.prancha_com(|e, m| e.tecla(m, tecla));
        match tecla {
            TeclaDeComando::Esc => Some(String::new()),
            TeclaDeComando::SetaCima => r,
            TeclaDeComando::SetaBaixo => Some(r.unwrap_or_default()),
            _ => None,
        }
    }

    /// O texto da linha de comando com Enter ou Espaço.
    pub fn linha_enter(&mut self, sessao: &mut Sessao, texto: &str) {
        self.suja = true;
        self.mensagem.clear();
        sessao.prancha_com(|e, m| e.linha_enter(m, texto));
    }

    /// Faz o que o roteamento do teclado decidiu. Devolve o novo texto do campo, se mudou.
    pub fn destino(
        &mut self,
        sessao: &mut Sessao,
        destino: Destino,
        texto: &str,
    ) -> Option<String> {
        match destino {
            Destino::Planta(t) => self.tecla(sessao, t),
            Destino::EnviarLinha => {
                self.linha_enter(sessao, texto);
                Some(String::new())
            }
            Destino::Arquivo(_)
            | Destino::CampoDeTexto
            | Destino::Vista3d
            | Destino::ApagarNaVista
            | Destino::Ignorada => None,
        }
    }

    /// Um botão (da paleta, da faixa ou do menu): o mesmo caminho da linha de comando.
    pub fn acionar_desenhado(&mut self, sessao: &mut Sessao, i: usize) -> bool {
        match crate::planta_botoes::alvo_do_indice(i) {
            Some(crate::planta_botoes::Alvo::Selecionar) => {
                self.tecla(sessao, TeclaDeComando::Esc);
                true
            }
            Some(crate::planta_botoes::Alvo::Ferramenta(f)) => {
                self.acionar(sessao, f);
                true
            }
            None => false,
        }
    }

    pub fn acionar_extra(&mut self, sessao: &mut Sessao, i: usize) -> bool {
        match crate::planta_botoes::extras().get(i).copied() {
            Some(f) => {
                self.acionar(sessao, f);
                true
            }
            None => false,
        }
    }

    /// Um botão da barra de modos, pelo índice de [`crate::planta_botoes::MODOS`].
    pub fn alternar_modo(&mut self, sessao: &mut Sessao, i: usize) -> bool {
        use editor::planta::ModoAlternavel as M;
        let Some((modo, _, _)) = crate::planta_botoes::MODOS.get(i).copied() else {
            return false;
        };
        let tecla = match modo {
            M::Ortogonal => TeclaDeComando::F8,
            M::Polar => TeclaDeComando::F10,
            M::Captura => TeclaDeComando::F3,
            M::Grade => TeclaDeComando::F7,
            M::Salto => TeclaDeComando::F9,
            M::Rastreamento => TeclaDeComando::F11,
            M::EntradaDinamica => TeclaDeComando::F12,
        };
        self.tecla(sessao, tecla);
        true
    }

    pub fn desfazer(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        sessao.prancha_com(|e, m| e.planta_mut().desfazer_do_projeto(m));
    }

    pub fn refazer(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        sessao.prancha_com(|e, m| e.planta_mut().refazer_do_projeto(m));
    }

    // ------------------------------------------------------------------ exportar

    pub fn abrir_exportar(&mut self, sessao: &Sessao) {
        self.abrir_exportar_como(sessao, false);
    }

    /// Abre o mesmo diálogo para o DXF.
    pub fn abrir_exportar_dxf(&mut self, sessao: &Sessao) {
        self.abrir_exportar_como(sessao, true);
    }

    /// Abre o diálogo de exportar o PDF só com estas pranchas marcadas (o caderno dos móveis, M6b). As demais
    /// ficam desmarcadas; o diálogo é o mesmo de sempre.
    pub fn abrir_exportar_com(&mut self, sessao: &Sessao, marcadas: &[Id<Prancha>]) {
        self.abrir_exportar_como(sessao, false);
        for m in &mut self.exportar.marcadas {
            m.1 = marcadas.contains(&m.0);
        }
    }

    fn abrir_exportar_como(&mut self, sessao: &Sessao, dxf: bool) {
        self.sequencia_do_dxf += 1;
        self.exportar = DialogoDeExportar {
            aberto: true,
            como_dxf: dxf,
            marcadas: linhas_das_pranchas(sessao.projeto())
                .into_iter()
                .map(|l| (l.id, true))
                .collect(),
            ..DialogoDeExportar::default()
        };
        self.suja = true;
    }

    pub fn fechar_exportar(&mut self) {
        self.sequencia_do_dxf += 1;
        self.exportar = DialogoDeExportar::default();
        self.suja = true;
    }

    /// Algo do pedido mudou: o que estava gerado (ou sendo gerado) não vale mais.
    fn exportar_mudou(&mut self) {
        self.sequencia_do_dxf += 1;
        self.exportar.saida = None;
        self.exportar.gerando = false;
        self.exportar.mensagem.clear();
        self.suja = true;
    }

    pub fn marcar_prancha_para_exportar(&mut self, i: usize, marcada: bool) {
        if let Some(m) = self.exportar.marcadas.get_mut(i) {
            m.1 = marcada;
            self.exportar_mudou();
        }
    }

    pub fn marcar_todas_para_exportar(&mut self, marcada: bool) {
        for m in &mut self.exportar.marcadas {
            m.1 = marcada;
        }
        self.exportar_mudou();
    }

    pub fn como_sai(&mut self, por_prancha: bool) {
        self.exportar.como_por_prancha = por_prancha;
        self.exportar_mudou();
    }

    /// O diálogo é o do DXF.
    pub fn exportar_e_dxf(&self) -> bool {
        self.exportar.como_dxf
    }

    /// As pranchas marcadas e como sai; sem nenhuma marcada, a mensagem do diálogo diz e devolve
    /// `None`.
    fn pedido_marcado(&mut self) -> Option<(Quais, ComoSai)> {
        self.suja = true;
        self.exportar.mensagem.clear();
        let marcadas: Vec<Id<Prancha>> = self
            .exportar
            .marcadas
            .iter()
            .filter(|m| m.1)
            .map(|m| m.0)
            .collect();
        if marcadas.is_empty() {
            self.exportar.saida = None;
            self.exportar.mensagem = "Marque pelo menos uma prancha.".to_owned();
            return None;
        }
        let todas = marcadas.len() == self.exportar.marcadas.len();
        let quais = if todas {
            Quais::Todas
        } else {
            Quais::Marcadas(marcadas)
        };
        let como = if self.exportar.como_por_prancha {
            ComoSai::UmPorPrancha
        } else {
            ComoSai::UmPdf
        };
        Some((quais, como))
    }

    /// Gera o PDF (ou o DXF) na memória, **na hora**, e guarda os avisos para a tela mostrar
    /// **antes** de gravar. A janela usa [`iniciar_exportacao_dxf`](Self::iniciar_exportacao_dxf)
    /// para o DXF (numa thread); este caminho é o do PDF e o dos testes e das capturas.
    pub fn gerar_exportacao(&mut self, sessao: &mut Sessao) {
        let Some((quais, como)) = self.pedido_marcado() else {
            return;
        };
        let dxf = self.exportar.como_dxf;
        let hoje = data_de_hoje();
        let logotipo = logotipo_do_escritorio(sessao);
        let r = sessao.prancha_com(|e, m| {
            e.definir_hoje(&hoje);
            if dxf {
                e.exportar_dxf(m, quais, como).map(|s| SaidaDePdfs {
                    arquivos: s.arquivos,
                    avisos: s.avisos,
                })
            } else {
                e.exportar_com_logotipo(m, quais, como, com_logotipo(&logotipo))
            }
        });
        match r {
            Ok(saida) => self.exportar.saida = Some(saida),
            Err(e) => {
                self.exportar.saida = None;
                self.exportar.mensagem = e;
            }
        }
    }

    /// Começa a gerar o DXF **fora da thread da tela**: devolve o trabalho para rodar numa thread
    /// ([`TrabalhoDoDxf::executar`]) e, quando ele terminar, chamar
    /// [`concluir_exportacao_dxf`](Self::concluir_exportacao_dxf) na thread da tela. `None`: nada a
    /// fazer (nenhuma prancha marcada, ou já está gerando).
    pub fn iniciar_exportacao_dxf(&mut self, sessao: &Sessao) -> Option<TrabalhoDoDxf> {
        if self.exportar.gerando {
            return None;
        }
        let (quais, como) = self.pedido_marcado()?;
        self.sequencia_do_dxf += 1;
        self.exportar.saida = None;
        self.exportar.gerando = true;
        if let Ok(mut g) = self.dxf_pronto.lock() {
            *g = None;
        }
        Some(TrabalhoDoDxf {
            projeto: sessao.projeto().clone(),
            pedido: PedidoDeExportacao {
                quais,
                como,
                hoje: data_de_hoje(),
            },
            sequencia: self.sequencia_do_dxf,
            pronto: Arc::clone(&self.dxf_pronto),
        })
    }

    /// A thread do DXF não pôde ser iniciada.
    pub fn falha_ao_gerar_dxf(&mut self, texto: String) {
        self.exportar.gerando = false;
        self.exportar.mensagem = texto;
        self.suja = true;
    }

    /// A thread do DXF terminou: pega a resposta, se ainda vale (o diálogo continua aberto e nada
    /// mudou desde o pedido).
    pub fn concluir_exportacao_dxf(&mut self) {
        let resposta = self.dxf_pronto.lock().ok().and_then(|mut g| g.take());
        let Some((sequencia, resultado)) = resposta else {
            return;
        };
        if !self.exportar.gerando || sequencia != self.sequencia_do_dxf {
            return;
        }
        self.suja = true;
        self.exportar.gerando = false;
        match resultado {
            Ok(s) => {
                self.exportar.saida = Some(SaidaDePdfs {
                    arquivos: s.arquivos,
                    avisos: s.avisos,
                });
            }
            Err(e) => {
                self.exportar.saida = None;
                self.exportar.mensagem = e;
            }
        }
    }

    /// Grava o que foi gerado: o diálogo do sistema (arquivo ou pasta), a gravação e o resultado.
    pub fn exportacao_gravada(
        &mut self,
        resultado: Result<Vec<PathBuf>, String>,
        aviso_de_credito: Option<&str>,
    ) {
        self.suja = true;
        let formato = if self.exportar.como_dxf { "DXF" } else { "PDF" };
        let mensagem = match resultado {
            Ok(v) if v.len() == 1 => format!("{formato} gravado em {}.", v[0].display()),
            Ok(v) => format!(
                "{} {formato}s gravados em {}.",
                v.len(),
                v.first()
                    .and_then(|p| p.parent())
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ),
            Err(e) => {
                self.exportar.mensagem = e;
                return;
            }
        };
        // Só a exportação que deu certo leva o aviso dos créditos CC BY, à frente do caminho.
        self.exportar.mensagem = acervo_tela::com_aviso_de_credito(mensagem, aviso_de_credito);
    }

    // ------------------------------------------------------------------ imprimir

    pub fn abrir_imprimir(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        let Ok(id) = self.id_da_prancha(sessao) else {
            self.mensagem = "Abra uma prancha para imprimir.".to_owned();
            return;
        };
        let hoje = data_de_hoje();
        self.sequencia_de_impressao = self.sequencia_de_impressao.wrapping_add(1);
        let logotipo = logotipo_do_escritorio(sessao);
        let r = sessao.prancha_com(|e, m| {
            e.definir_hoje(&hoje);
            e.imprimir_com_logotipo(m, std::process::id(), com_logotipo(&logotipo))
        });
        match r {
            Ok(impressao) => {
                let titulo = sessao
                    .projeto()
                    .obter(id)
                    .map(|p| format!("{} · {}", p.nome, p.formato.rotulo()))
                    .unwrap_or_default();
                self.imprimir = DialogoDeImprimir {
                    aberto: true,
                    impressao: Some(impressao),
                    titulo,
                    mensagem: String::new(),
                };
            }
            Err(e) => self.mensagem = e,
        }
    }

    pub fn fechar_imprimir(&mut self) {
        self.imprimir = DialogoDeImprimir::default();
        self.suja = true;
    }

    /// Grava o PDF temporário e abre no leitor do sistema. Devolve `true` se fechou o diálogo. O aviso dos
    /// créditos CC BY (se o projeto tem obra assim) vai à frente da mensagem, como na exportação (N1, N5).
    pub fn confirmar_imprimir(&mut self, aviso_de_credito: Option<&str>) -> bool {
        self.suja = true;
        let Some(impressao) = self.imprimir.impressao.clone() else {
            return false;
        };
        let sem_leitor = cfg!(debug_assertions)
            && std::env::var_os("AXIORDOS_TESTE_SEM_LEITOR").is_some_and(|v| !v.is_empty());
        // O mesmo caminho da impressão de verdade (limpeza e nome sem colisão); no modo de teste o
        // "leitor" é um executor que não faz nada. A pasta é a temporária do sistema, que os
        // roteiros de captura mudam com `TMPDIR` para uma pasta própria.
        let pasta = saida_disco::pasta_temporaria();
        let r = if sem_leitor {
            saida_disco::imprimir_com(&impressao, &pasta, SistemaDeAbrir::atual(), &|_| Ok(()))
        } else {
            saida_disco::imprimir(&impressao, &pasta, SistemaDeAbrir::atual())
        };
        match r {
            Ok(caminho) => {
                self.imprimir = DialogoDeImprimir::default();
                self.mensagem = mensagem_da_impressao(sem_leitor, &caminho, aviso_de_credito);
                true
            }
            Err(e) => {
                self.imprimir.mensagem = e;
                false
            }
        }
    }

    // ------------------------------------------------------------------ penas

    pub fn abrir_penas(&mut self, sessao: &Sessao) {
        self.suja = true;
        self.penas.aberto = true;
        self.penas.mensagem.clear();
        self.penas.relatorio.clear();
        if self.tabela_escolhida(sessao).is_none() {
            self.penas.tabela = sessao
                .prancha()
                .tabelas()
                .linhas()
                .into_iter()
                .next()
                .map(|l| l.nome);
        }
    }

    pub fn fechar_penas(&mut self) {
        self.penas.aberto = false;
        self.suja = true;
    }

    /// O nome da tabela escolhida no diálogo de penas (o campo de nome começa por ele).
    pub fn nome_da_tabela_escolhida(&self) -> Option<String> {
        self.penas.tabela.clone()
    }

    /// A tabela escolhida no diálogo, se ainda existe.
    fn tabela_escolhida(&self, sessao: &Sessao) -> Option<String> {
        let nome = self.penas.tabela.as_ref()?;
        sessao
            .prancha()
            .tabelas()
            .existe(nome)
            .then(|| nome.clone())
    }

    pub fn escolher_tabela(&mut self, sessao: &Sessao, i: usize) {
        self.suja = true;
        self.penas.tabela = sessao
            .prancha()
            .tabelas()
            .linhas()
            .into_iter()
            .nth(i)
            .map(|l| l.nome);
        self.penas.aci = 0;
        self.penas.mensagem.clear();
        self.penas.relatorio.clear();
    }

    pub fn escolher_pena(&mut self, i: usize) {
        self.penas.aci = i + 1;
        self.suja = true;
    }

    fn resultado_das_penas(&mut self, r: Result<String, String>) {
        self.suja = true;
        match r {
            Ok(m) => {
                self.penas.mensagem = m;
                self.penas.erro = false;
            }
            Err(e) => {
                self.penas.mensagem = e;
                self.penas.erro = true;
            }
        }
    }

    /// Grava as tabelas da empresa se mudaram; a falha vira mensagem.
    fn gravar_tabelas(&mut self, sessao: &mut Sessao) -> Result<(), String> {
        let r =
            tabelas_disco::gravar_se_mudou(sessao, self.caminho_das_tabelas.as_deref()).map(|_| ());
        self.ultima_falha_das_tabelas = r.is_err().then(Instant::now);
        r
    }

    /// Tenta gravar as tabelas da empresa (e o carimbo da empresa, ver
    /// [`gravar_carimbo_pendente`](Self::gravar_carimbo_pendente)) que ficaram **por gravar** (uma gravação anterior falhou:
    /// disco cheio, arquivo aberto por outro programa). Chamado a cada tique da janela, no máximo
    /// uma vez a cada [`INTERVALO_DA_NOVA_TENTATIVA`] depois de uma falha, e ao fechar o programa
    /// (`ao_fechar`: tenta já, sem esperar). Só mostra mensagem quando consegue; a falha já foi
    /// mostrada quando aconteceu.
    pub fn gravar_tabelas_pendentes(&mut self, sessao: &mut Sessao, ao_fechar: bool) {
        self.gravar_carimbo_pendente(sessao, ao_fechar);
        if self.caminho_das_tabelas.is_none() || !sessao.prancha().tabelas().alterado() {
            return;
        }
        if !ao_fechar
            && self
                .ultima_falha_das_tabelas
                .is_some_and(|t| t.elapsed() < INTERVALO_DA_NOVA_TENTATIVA)
        {
            return;
        }
        if self.gravar_tabelas(sessao).is_ok() {
            self.mensagem = "As tabelas de penas foram gravadas.".to_owned();
            self.suja = true;
        }
    }

    /// Roda uma edição das tabelas, grava no disco e guarda o resultado na mensagem.
    fn editar_tabelas(
        &mut self,
        sessao: &mut Sessao,
        f: impl FnOnce(&mut editor::prancha::GerenciadorDeTabelas) -> Result<String, String>,
    ) -> Option<String> {
        self.penas.relatorio.clear();
        let r = sessao.prancha_com(|e, _| e.editar_tabelas(f));
        let r = match r {
            Ok(texto) => self.gravar_tabelas(sessao).map(|()| texto),
            Err(e) => Err(e),
        };
        let ok = r.as_ref().ok().cloned();
        self.resultado_das_penas(r);
        ok
    }

    pub fn tabela_nova(&mut self, sessao: &mut Sessao, nome: &str) {
        let nome = nome.trim().to_owned();
        let nome = if nome.is_empty() {
            "Nova tabela".to_owned()
        } else {
            nome
        };
        if let Some(criada) = self.editar_tabelas(sessao, |g| {
            g.criar(&nome)
                .map(|n| format!("Tabela «{n}» criada a partir da padrão."))
        }) {
            let _ = criada;
            self.escolher_pelo_nome(sessao, &nome);
        }
    }

    fn escolher_pelo_nome(&mut self, sessao: &Sessao, nome: &str) {
        // O nome pode ter ganhado " (2)": acha pela lista, a última que começa com ele.
        let linhas = sessao.prancha().tabelas().linhas();
        self.penas.tabela = linhas
            .iter()
            .rev()
            .find(|l| l.nome == nome)
            .or_else(|| linhas.iter().rev().find(|l| l.nome.starts_with(nome)))
            .map(|l| l.nome.clone());
        self.penas.aci = 0;
    }

    pub fn tabela_duplicar(&mut self, sessao: &mut Sessao, nome: &str) {
        let Some(origem) = self.tabela_escolhida(sessao) else {
            self.resultado_das_penas(Err("Escolha a tabela a duplicar.".to_owned()));
            return;
        };
        let novo = nome.trim().to_owned();
        let novo = (!novo.is_empty() && novo != origem).then_some(novo);
        let mut criado = None;
        self.editar_tabelas(sessao, |g| {
            let n = g.duplicar(&origem, novo.as_deref())?;
            criado = Some(n.clone());
            Ok(format!(
                "Tabela «{n}» criada como cópia de «{origem}»: agora dá para editar."
            ))
        });
        if let Some(n) = criado {
            self.penas.tabela = Some(n);
            self.penas.aci = 0;
        }
    }

    pub fn tabela_renomear(&mut self, sessao: &mut Sessao, nome: &str) {
        let Some(antiga) = self.tabela_escolhida(sessao) else {
            return;
        };
        let nova = nome.trim().to_owned();
        self.suja = true;
        // O nome das pranchas que usam a tabela vai junto, num passo de desfazer.
        match sessao.prancha_com(|e, m| e.renomear_tabela(m, &antiga, &nova)) {
            Ok(n) => {
                let r = self.gravar_tabelas(sessao);
                self.penas.tabela = Some(nova.clone());
                // As pranchas de outros projetos que usam o nome antigo não são alcançadas daqui.
                let aviso = format!(
                    " Pranchas de outros projetos que usam «{antiga}» vão usar a tabela padrão \
                     até escolherem «{nova}»."
                );
                let texto = if n == 0 {
                    format!("Tabela renomeada para «{nova}».{aviso}")
                } else {
                    format!(
                        "Tabela renomeada para «{nova}» (e {n} prancha(s) que a usavam).{aviso}"
                    )
                };
                self.resultado_das_penas(r.map(|()| texto));
            }
            Err(e) => self.resultado_das_penas(Err(e)),
        }
    }

    pub fn tabela_descrever(&mut self, sessao: &mut Sessao, descricao: &str) {
        let Some(nome) = self.tabela_escolhida(sessao) else {
            return;
        };
        let atual = sessao.prancha().tabelas().obter(&nome).map(|t| t.descricao);
        if atual.as_deref() == Some(descricao.trim()) || !self.tabela_e_editavel(sessao) {
            return;
        }
        self.editar_tabelas(sessao, |g| {
            g.descrever(&nome, descricao)
                .map(|()| "Descrição mudada.".to_owned())
        });
    }

    pub fn tabela_apagar(&mut self, sessao: &mut Sessao) {
        let Some(nome) = self.tabela_escolhida(sessao) else {
            return;
        };
        if self
            .editar_tabelas(sessao, |g| {
                g.apagar(&nome)
                    .map(|()| format!("Tabela «{nome}» apagada."))
            })
            .is_some()
        {
            self.penas.tabela = sessao
                .prancha()
                .tabelas()
                .linhas()
                .into_iter()
                .next()
                .map(|l| l.nome);
            self.penas.aci = 0;
        }
    }

    fn tabela_e_editavel(&self, sessao: &Sessao) -> bool {
        self.tabela_escolhida(sessao).is_some_and(|n| {
            sessao
                .prancha()
                .tabelas()
                .linhas()
                .iter()
                .any(|l| l.nome == n && l.editavel())
        })
    }

    /// Muda a pena de uma faixa de cores ACI. Campo em branco não muda.
    pub fn editar_penas(
        &mut self,
        sessao: &mut Sessao,
        de: &str,
        ate: &str,
        cor: &str,
        espessura: &str,
        intensidade: &str,
    ) {
        let Some(nome) = self.tabela_escolhida(sessao) else {
            return;
        };
        let r = (|| -> Result<(Vec<usize>, MudancaDePena), String> {
            let numero = |t: &str| {
                t.trim().parse::<usize>().map_err(|_| {
                    format!("«{}» não é uma cor ACI (um número de 1 a 255).", t.trim())
                })
            };
            let a = if de.trim().is_empty() {
                self.penas.aci.max(1)
            } else {
                numero(de)?
            };
            let b = if ate.trim().is_empty() {
                a
            } else {
                numero(ate)?
            };
            let (a, b) = (a.min(b), a.max(b));
            if a < 1 || b > 255 {
                return Err("A cor ACI vai de 1 a 255.".to_owned());
            }
            let mut m = MudancaDePena::default();
            if !cor.trim().is_empty() {
                m.cor = Some(cor_de_texto(cor)?);
            }
            if !espessura.trim().is_empty() {
                m.espessura = Some(espessura_de_texto(espessura)?);
            }
            if !intensidade.trim().is_empty() {
                let t = intensidade.trim().trim_end_matches('%').trim();
                let v: u8 = t.parse().ok().filter(|v| *v <= 100).ok_or_else(|| {
                    format!(
                        "«{}» não é uma intensidade (de 0 a 100%).",
                        intensidade.trim()
                    )
                })?;
                m.intensidade = Some(v);
            }
            if m == MudancaDePena::default() {
                return Err(
                    "Nada a mudar: preencha a cor, a espessura ou a intensidade.".to_owned(),
                );
            }
            Ok(((a..=b).collect(), m))
        })();
        let (acis, mudanca) = match r {
            Ok(x) => x,
            Err(e) => {
                self.resultado_das_penas(Err(e));
                return;
            }
        };
        let quantas = acis.len();
        self.editar_tabelas(sessao, |g| {
            g.editar_penas(&nome, &acis, mudanca).map(|()| {
                if quantas == 1 {
                    format!("Pena da cor {} mudada.", acis[0])
                } else {
                    format!(
                        "Penas das cores {} a {} mudadas.",
                        acis[0],
                        acis[quantas - 1]
                    )
                }
            })
        });
    }

    /// Importa os bytes de um `.ctb` como tabela da empresa; o relatório do leitor vira linhas na
    /// tela.
    pub fn importar_ctb(&mut self, sessao: &mut Sessao, bytes: &[u8], nome: &str) {
        let nome = nome.trim().to_owned();
        let mut relatorio = Vec::new();
        let mut criada = None;
        let ok = self.editar_tabelas(sessao, |g| {
            let r = g.importar_ctb(bytes, &nome)?;
            relatorio = r.linhas();
            criada = Some(r.nome.clone());
            Ok(format!("Tabela «{}» importada do .ctb.", r.nome))
        });
        if ok.is_some() {
            self.penas.relatorio = relatorio;
            if let Some(n) = criada {
                self.penas.tabela = Some(n);
                self.penas.aci = 0;
            }
        }
    }

    /// Falha ao ler o arquivo escolhido.
    pub fn falha_de_importacao(&mut self, texto: String) {
        self.penas.relatorio.clear();
        self.resultado_das_penas(Err(texto));
    }

    // ------------------------------------------------------------------ carimbo da empresa

    /// Lê o DXF escolhido e abre a janela de importar o carimbo. `nome_do_arquivo` (com ou sem
    /// pasta) dá o nome do bloco do arquivo de WBLOCK. Arquivo que não serve: a recusa (em
    /// português) vira a mensagem sobre a folha e a janela não abre.
    pub fn importar_carimbo(&mut self, bytes: &[u8], nome_do_arquivo: &str) {
        self.suja = true;
        let nome = std::path::Path::new(nome_do_arquivo)
            .file_name()
            .map_or_else(
                || nome_do_arquivo.to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
        match importar_do_dxf(bytes, Some(&nome)) {
            Ok(importado) => {
                let destinos = importado.candidatos[0].destinos_sugeridos();
                self.mensagem.clear();
                self.carimbo = DialogoDoCarimbo {
                    aberto: true,
                    arquivo: nome,
                    importado: Some(importado),
                    candidato: 0,
                    destinos,
                    ..DialogoDoCarimbo::default()
                };
            }
            Err(e) => {
                self.mensagem = format!("Não deu para importar o carimbo de «{nome}»: {e}");
            }
        }
    }

    /// Falha ao ler o arquivo escolhido (permissão, grande demais...).
    pub fn falha_ao_ler_o_carimbo(&mut self, texto: String) {
        self.suja = true;
        self.mensagem = texto;
    }

    pub fn fechar_importar_carimbo(&mut self) {
        self.carimbo = DialogoDoCarimbo::default();
        self.suja = true;
    }

    /// Escolhe outro bloco entre os que o arquivo oferece (os destinos voltam aos sugeridos).
    pub fn escolher_bloco_do_carimbo(&mut self, i: usize) {
        let Some(imp) = &self.carimbo.importado else {
            return;
        };
        let Some(c) = imp.candidatos.get(i) else {
            return;
        };
        self.carimbo.destinos = c.destinos_sugeridos();
        self.carimbo.candidato = i;
        self.carimbo.mensagem.clear();
        self.suja = true;
    }

    /// Troca o destino do campo `campo`: `opcao` é da lista de [`opcoes_de_destino`].
    pub fn destino_do_campo_do_carimbo(&mut self, campo: usize, opcao: usize) {
        let Some(novo) = destino_do_indice(opcao) else {
            return;
        };
        if let Some(d) = self.carimbo.destinos.get_mut(campo) {
            *d = novo;
            self.carimbo.mensagem.clear();
            self.suja = true;
        }
    }

    pub fn escopo_do_carimbo(&mut self, todas: bool) {
        self.carimbo.todas = todas;
        self.suja = true;
    }

    pub fn guardar_carimbo_da_empresa(&mut self, guardar: bool) {
        self.carimbo.guardar = guardar;
        self.suja = true;
    }

    /// Aplica o carimbo escolhido (um passo do desfazer, na prancha aberta ou em todas) e, se a
    /// caixa está marcada, o guarda como o da empresa (no disco). A recusa fica na janela.
    pub fn aplicar_carimbo_importado(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        let Some(imp) = &self.carimbo.importado else {
            return;
        };
        let Some(candidato) = imp.candidatos.get(self.carimbo.candidato) else {
            return;
        };
        let pacote = candidato.pacote.clone();
        let nome = candidato.nome.clone();
        let destinos = self.carimbo.destinos.clone();
        let (todas, guardar) = (self.carimbo.todas, self.carimbo.guardar);
        let escopo = if todas {
            EscopoDoCarimbo::Todas
        } else {
            match self.id_da_prancha(sessao) {
                Ok(id) => EscopoDoCarimbo::Prancha(id),
                Err(e) => {
                    self.carimbo.mensagem = e;
                    self.carimbo.erro = true;
                    return;
                }
            }
        };
        let r =
            sessao.prancha_com(|e, m| e.aplicar_carimbo(m, escopo, &pacote, &destinos, guardar));
        match r {
            Err(e) => {
                self.carimbo.mensagem = e;
                self.carimbo.erro = true;
            }
            Ok(feito) => {
                let mut texto = format!(
                    "Carimbo «{nome}» aplicado em {} prancha(s).",
                    feito.pranchas
                );
                if guardar {
                    match self.gravar_carimbo_da_empresa(sessao) {
                        Ok(()) => texto.push_str(" Guardado como o carimbo da empresa."),
                        Err(e) => {
                            texto.push(' ');
                            texto.push_str(&e);
                        }
                    }
                }
                if !feito.avisos.is_empty() {
                    texto.push_str(&format!(
                        " {} aviso(s): {}",
                        feito.avisos.len(),
                        feito.avisos.join(" ")
                    ));
                }
                self.carimbo = DialogoDoCarimbo::default();
                self.mensagem = texto;
                self.paineis_espelhados = None;
            }
        }
    }

    /// Volta ao carimbo padrão Axiordos na prancha aberta (ou em todas): um passo do desfazer.
    pub fn voltar_ao_carimbo_padrao(&mut self, sessao: &mut Sessao, todas: bool) {
        let escopo = if todas {
            EscopoDoCarimbo::Todas
        } else {
            match self.id_da_prancha(sessao) {
                Ok(id) => EscopoDoCarimbo::Prancha(id),
                Err(e) => {
                    self.mensagem = e;
                    self.suja = true;
                    return;
                }
            }
        };
        if let Some(n) = self.agir(sessao, |_, m| {
            operacoes::voltar_ao_carimbo_padrao(m, escopo)
        }) {
            self.mensagem = format!("Carimbo padrão Axiordos de volta em {n} prancha(s).");
            self.paineis_espelhados = None;
        }
    }

    /// Esquece o carimbo da empresa: as pranchas novas voltam ao padrão (as que existem não mudam).
    pub fn esquecer_carimbo_da_empresa(&mut self, sessao: &mut Sessao) {
        self.suja = true;
        if sessao.prancha().carimbo_da_empresa().is_none() {
            return;
        }
        sessao.prancha_com(|e, _| e.definir_carimbo_da_empresa(None));
        self.mensagem = match self.gravar_carimbo_da_empresa(sessao) {
            Ok(()) => "As pranchas novas voltam a usar o carimbo padrão Axiordos.".to_owned(),
            Err(e) => e,
        };
        self.paineis_espelhados = None;
    }

    /// Grava (ou apaga) o carimbo da empresa no disco se mudou; a falha vira mensagem.
    fn gravar_carimbo_da_empresa(&mut self, sessao: &mut Sessao) -> Result<(), String> {
        let r =
            carimbo_disco::gravar_se_mudou(sessao, self.caminho_do_carimbo.as_deref()).map(|_| ());
        self.ultima_falha_do_carimbo = r.is_err().then(Instant::now);
        r
    }

    /// Como [`gravar_tabelas_pendentes`](Self::gravar_tabelas_pendentes), para o carimbo da
    /// empresa: tenta de novo o que não gravou (a cada [`INTERVALO_DA_NOVA_TENTATIVA`] e ao fechar).
    pub fn gravar_carimbo_pendente(&mut self, sessao: &mut Sessao, ao_fechar: bool) {
        if self.caminho_do_carimbo.is_none() || !sessao.prancha().carimbo_da_empresa_alterado() {
            return;
        }
        if !ao_fechar
            && self
                .ultima_falha_do_carimbo
                .is_some_and(|t| t.elapsed() < INTERVALO_DA_NOVA_TENTATIVA)
        {
            return;
        }
        if self.gravar_carimbo_da_empresa(sessao).is_ok() {
            self.mensagem = "O carimbo da empresa foi gravado.".to_owned();
            self.suja = true;
        }
    }

    /// O que a janela de importar o carimbo mostra.
    fn dialogo_do_carimbo(&self, d: &mut Dialogos) {
        let c = &self.carimbo;
        let Some(imp) = &c.importado else {
            return;
        };
        d.carimbo_importar = true;
        d.carimbo_arquivo = c.arquivo.clone();
        d.carimbo_blocos = imp
            .candidatos
            .iter()
            .map(|k| {
                format!(
                    "{}  ·  {} x {} mm  ·  {} campo(s)",
                    k.nome,
                    crate::formato::mm(k.largura_mm),
                    crate::formato::mm(k.altura_mm),
                    k.campos.len()
                )
            })
            .collect();
        d.carimbo_bloco = c.candidato as i32;
        if let Some(k) = imp.candidatos.get(c.candidato) {
            d.carimbo_info = format!(
                "{} x {} mm, {} campo(s) para preencher.",
                crate::formato::mm(k.largura_mm),
                crate::formato::mm(k.altura_mm),
                k.campos.len()
            );
            d.carimbo_avisos = k.avisos.clone();
            for a in &imp.avisos {
                if !d.carimbo_avisos.contains(a) {
                    d.carimbo_avisos.push(a.clone());
                }
            }
            d.carimbo_campos = k
                .campos
                .iter()
                .zip(&c.destinos)
                .map(|(campo, destino)| {
                    let nota = if campo.vazia {
                        "etiqueta vazia"
                    } else if campo.repetida {
                        "etiqueta repetida"
                    } else if campo.por_apelido {
                        "casada pelo apelido"
                    } else {
                        ""
                    };
                    LinhaCampoImportadoUi {
                        etiqueta: if campo.vazia {
                            "(sem etiqueta)".into()
                        } else {
                            campo.etiqueta.as_str().into()
                        },
                        valor_padrao: campo.valor_padrao.as_str().into(),
                        destino: indice_do_destino(*destino),
                        nota: nota.into(),
                    }
                })
                .collect();
        }
        d.carimbo_todas = c.todas;
        d.carimbo_guardar = c.guardar;
        d.carimbo_mensagem = c.mensagem.clone();
        d.carimbo_mensagem_e_erro = c.erro;
    }

    // ------------------------------------------------------------------ quadro

    /// Tudo o que a janela mostra dos diálogos.
    fn calcular_dialogos(&self, sessao: &Sessao) -> Dialogos {
        let mut d = Dialogos {
            nova: self.nova,
            nova_sugestao: format!(
                "Prancha {}",
                sessao.projeto().vista().proximo_numero_de_prancha()
            ),
            ..Dialogos::default()
        };
        if self.exportar.aberto {
            let linhas = linhas_das_pranchas(sessao.projeto());
            d.exportar = true;
            d.exportar_dxf = self.exportar.como_dxf;
            d.exportar_gerando = self.exportar.gerando;
            d.exportar_como = i32::from(self.exportar.como_por_prancha);
            d.exportar_pranchas = self
                .exportar
                .marcadas
                .iter()
                .filter_map(|(id, marcada)| {
                    linhas.iter().find(|l| l.id == *id).map(|l| LinhaMarcaUi {
                        texto: format!("{:02}  {}  ·  {}", l.numero, l.nome, l.info).into(),
                        marcada: *marcada,
                    })
                })
                .collect();
            d.exportar_mensagem = self.exportar.mensagem.clone();
            if let Some(s) = &self.exportar.saida {
                d.exportar_pronto = true;
                let paginas: usize = s.arquivos.iter().map(|a| a.pranchas.len()).sum();
                d.exportar_resumo = format!(
                    "Pronto para gravar: {} arquivo(s), {} {}, {} aviso(s).",
                    s.arquivos.len(),
                    paginas,
                    if self.exportar.como_dxf {
                        "layout(s)"
                    } else {
                        "página(s)"
                    },
                    s.avisos.len()
                );
                // As mensagens já dizem de que prancha são.
                d.exportar_avisos = s.avisos.iter().map(|a| a.mensagem.clone()).collect();
                if s.avisos.is_empty() {
                    d.exportar_avisos = vec!["Nenhum aviso: tudo certo para gravar.".to_owned()];
                }
            }
        }
        if self.imprimir.aberto {
            d.imprimir = true;
            d.imprimir_titulo = self.imprimir.titulo.clone();
            d.imprimir_mensagem = self.imprimir.mensagem.clone();
            if let Some(i) = &self.imprimir.impressao {
                d.imprimir_aviso = i.aviso.clone();
                d.imprimir_avisos = i.avisos.iter().map(|a| a.mensagem.clone()).collect();
            }
        }
        self.dialogo_do_carimbo(&mut d);
        if self.penas.aberto {
            d.penas = true;
            let g = sessao.prancha().tabelas();
            let escolhida = self.tabela_escolhida(sessao);
            d.tabelas = g
                .linhas()
                .into_iter()
                .map(|l| LinhaTabelaUi {
                    selecionada: Some(&l.nome) == escolhida.as_ref(),
                    pronta: !l.editavel(),
                    nome: l.nome.as_str().into(),
                    descricao: l.descricao.as_str().into(),
                })
                .collect();
            if let Some(nome) = &escolhida {
                d.tabela_nome = nome.clone();
                d.tabela_editavel = self.tabela_e_editavel(sessao);
                if let Some(t) = g.obter(nome) {
                    d.tabela_descricao = t.descricao.clone();
                    d.linhas_das_penas = t
                        .penas
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let aci = i + 1;
                            let rgb = rgb_do_aci(aci);
                            LinhaPenaUi {
                                aci: aci.to_string().into(),
                                aci_cor: slint::Color::from_rgb_u8(
                                    (rgb >> 16) as u8,
                                    (rgb >> 8) as u8,
                                    rgb as u8,
                                ),
                                cor: texto_da_cor(p.cor).into(),
                                espessura: texto_da_espessura(p.espessura).into(),
                                intensidade: format!("{}%", p.intensidade).into(),
                                selecionada: aci == self.penas.aci,
                            }
                        })
                        .collect();
                    if (1..=t.penas.len()).contains(&self.penas.aci) {
                        let p = &t.penas[self.penas.aci - 1];
                        d.pena_aci = self.penas.aci as i32;
                        d.pena_cor = texto_da_cor(p.cor);
                        d.pena_espessura = texto_da_espessura(p.espessura);
                        d.pena_intensidade = p.intensidade.to_string();
                    }
                }
            }
            d.penas_mensagem = self.penas.mensagem.clone();
            d.penas_mensagem_e_erro = self.penas.erro;
            d.penas_relatorio = self.penas.relatorio.clone();
        }
        d
    }

    /// O texto do aviso sobre a folha: a recusa ou o resultado da última ação; senão a mensagem do
    /// estado da prancha (modo de pôr vista, dentro da vista); senão o aviso da tabela de penas ou
    /// o primeiro da montagem.
    fn aviso_sobre_a_folha(
        &self,
        quadro: &QuadroDaPrancha,
        montada: &editor::prancha::MontadaDaPrancha,
    ) -> String {
        if !self.mensagem.is_empty() {
            return self.mensagem.clone();
        }
        if !quadro.mensagem.is_empty() {
            return quadro.mensagem.clone();
        }
        if let Some(a) = &montada.tabela.aviso {
            return a.clone();
        }
        montada
            .exibicao
            .avisos
            .first()
            .map(|a| a.mensagem.clone())
            .unwrap_or_default()
    }

    /// Prepara o quadro: dá o tamanho à folha, monta a prancha, converte em cena e calcula os
    /// rótulos, os painéis e os diálogos. Sem GPU. `None` sem prancha aberta (só os painéis).
    pub fn preparar(
        &mut self,
        sessao: &mut Sessao,
        tamanho: (u32, u32),
        escala_da_tela: f64,
        hoje: &str,
    ) -> PreparadoDaPrancha {
        let (largura, altura) = (tamanho.0.max(1), tamanho.1.max(1));
        let enquadrar = std::mem::take(&mut self.enquadrar_no_proximo);
        let (montada, quadro) = sessao.prancha_com(|e, m| {
            e.definir_hoje(hoje);
            e.definir_fator_da_tela(escala_da_tela);
            e.definir_tamanho(f64::from(largura), f64::from(altura));
            if enquadrar || self.tamanho.is_none() {
                e.enquadrar_folha(m);
            }
            (e.montar(m), e.quadro(m))
        });
        // Escolher uma janela na folha escolhe a vista dela na lista da esquerda.
        let selecionada = quadro.as_ref().and_then(|q| q.janela_selecionada);
        if selecionada != self.janela_acompanhada {
            self.janela_acompanhada = selecionada;
            if let Some(j) = selecionada
                && let Some(v) = quadro
                    .as_ref()
                    .and_then(|q| q.janelas.iter().find(|i| i.id == j))
                    .and_then(|i| i.vista)
            {
                self.vista = Some(v);
            }
        }
        let mut paineis = calcular_paineis(sessao, self);
        let dialogos = self.calcular_dialogos(sessao);
        let planta = sessao.prancha().planta();
        let (cena, janela, rotulos) = match (montada, quadro) {
            (Some(montada), Some(quadro)) => {
                let (cena, janela) =
                    self.conversor
                        .converter(&montada, &quadro, &OpcoesDaFolha { escala_da_tela });
                let aviso = self.aviso_sobre_a_folha(&quadro, &montada);
                let mapa = |p: modelo::Ponto2D| match quadro.dentro {
                    Some(d) => d.transformacao.para_papel(p),
                    None => p,
                };
                let cursor = quadro.planta.cursor;
                let prefixo = if quadro.dentro.is_some() {
                    "Vista"
                } else {
                    "Papel"
                };
                let rotulos = rotulos_da_planta(
                    planta,
                    sessao.somente_leitura(),
                    DadosDosRotulos {
                        opcao: 0,
                        escala: format!(
                            "Zoom {}%",
                            sessao.prancha().zoom_em_porcento().round() as i64
                        ),
                        cursor: match rotulo_do_cursor(cursor) {
                            t if t.is_empty() => String::new(),
                            t => format!("{prefixo}: {t}"),
                        },
                        aviso,
                        campos: quadro.planta.campos.clone(),
                        cursor_px: cursor
                            .map(|c| quadro.visao.para_tela(mapa(c)))
                            .map(|(x, y)| (x.round() as i32, y.round() as i32)),
                        ..DadosDosRotulos::default()
                    },
                );
                (cena, janela, rotulos)
            }
            _ => {
                // Sem prancha: a folha vazia (só a mesa), e a mensagem da última ação.
                let rotulos = rotulos_da_planta(
                    planta,
                    sessao.somente_leitura(),
                    DadosDosRotulos {
                        aviso: if self.mensagem.is_empty() {
                            "Nenhuma prancha aberta: crie uma em «+ Nova prancha».".to_owned()
                        } else {
                            self.mensagem.clone()
                        },
                        escala: String::new(),
                        ..DadosDosRotulos::default()
                    },
                );
                (Cena2D::vazia(), Janela2D::nova([0.0, 0.0], 1.0), rotulos)
            }
        };
        paineis.zoom = if sessao.prancha().prancha_ativa().is_some() {
            format!(
                "Zoom {}%",
                sessao.prancha().zoom_em_porcento().round() as i64
            )
        } else {
            String::new()
        };
        self.suja = false;
        self.tamanho = Some((largura, altura));
        self.versao_do_ultimo = Some(sessao.versao_do_projeto());
        PreparadoDaPrancha {
            cena,
            janela,
            largura,
            altura,
            rotulos,
            paineis,
            dialogos,
        }
    }

    /// Prepara o quadro e o desenha na textura do renderizador (`None` se ele ainda não existe).
    pub fn desenhar(
        &mut self,
        sessao: &mut Sessao,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Option<(vista3d::wgpu::Texture, PreparadoDaPrancha)> {
        self.render.as_ref()?;
        let hoje = data_de_hoje();
        let p = self.preparar(sessao, tamanho, escala_da_tela, &hoje);
        let render = self.render.as_mut()?;
        let textura = render.desenhar(&p.cena, &p.janela, p.largura, p.altura);
        Some((textura, p))
    }

    /// Escreve na janela os rótulos (linha de comando, modos, botões), os painéis e os diálogos
    /// que mudaram.
    /// Devolve `true` se algo mudou na janela: o Slint só mostra o que mudou durante o desenho no
    /// quadro seguinte, então quem chama pede mais um quadro.
    pub fn espelhar(&mut self, app: &Janela, p: PreparadoDaPrancha) -> bool {
        let mudou = self.rotulos_espelhados.as_ref() != Some(&p.rotulos)
            || self.paineis_espelhados.as_ref() != Some(&p.paineis)
            || self.dialogos_espelhados.as_ref() != Some(&p.dialogos);
        crate::planta_ui::espelhar(
            app,
            &p.rotulos,
            self.rotulos_espelhados.as_ref(),
            &mut self.versao_das_linhas,
        );
        escrever_paineis(app, &p.paineis, self.paineis_espelhados.as_ref());
        escrever_dialogos(app, &p.dialogos, self.dialogos_espelhados.as_ref());
        self.rotulos_espelhados = Some(p.rotulos);
        self.paineis_espelhados = Some(p.paineis);
        self.dialogos_espelhados = Some(p.dialogos);
        mudou
    }

    /// A área da folha sumiu (a aba está escondida): solta da GPU a textura. Devolve se havia algo
    /// a soltar; então a tela também deve largar a imagem que mostrava.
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

// ---------------------------------------------------------------------------------------
// A ligação com a janela (Slint) e com os diálogos de arquivo do sistema
// ---------------------------------------------------------------------------------------

/// Só nas compilações de teste (`debug_assertions`): faz o diálogo de arquivo usar o caminho da
/// variável de ambiente (sob Xvfb não há diálogo do sistema).
fn caminho_de_teste(variavel: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os(variavel)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    } else {
        None
    }
}

async fn escolher_destino(nome: &str, extensao: &'static str) -> Option<PathBuf> {
    let (variavel, filtro) = if extensao == "dxf" {
        ("AXIORDOS_TESTE_DXF", "DXF")
    } else {
        ("AXIORDOS_TESTE_PDF", "PDF")
    };
    if let Some(c) = caminho_de_teste(variavel) {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title(format!("Gravar {filtro}"))
        .add_filter(filtro, &[extensao])
        .set_file_name(nome)
        .save_file()
        .await
        .map(|a| {
            let c = a.path().to_path_buf();
            if c.extension().is_some() {
                c
            } else {
                c.with_extension(extensao)
            }
        })
}

async fn escolher_pasta(extensao: &'static str) -> Option<PathBuf> {
    let variavel = if extensao == "dxf" {
        "AXIORDOS_TESTE_PASTA_DXF"
    } else {
        "AXIORDOS_TESTE_PASTA_PDF"
    };
    if let Some(c) = caminho_de_teste(variavel) {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title(format!("Pasta para os {}s", extensao.to_uppercase()))
        .pick_folder()
        .await
        .map(|a| a.path().to_path_buf())
}

/// O DXF do carimbo da empresa a importar.
async fn escolher_dxf_do_carimbo() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_CARIMBO_DXF") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Importar carimbo (DXF)")
        .add_filter("Desenho DXF", &["dxf"])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

async fn escolher_ctb() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_CTB") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Importar tabela de penas (.ctb)")
        .add_filter("Tabela de estilos de plotagem", &["ctb"])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

/// O tamanho máximo do DXF de carimbo que o programa lê do disco (o mesmo teto do importador).
pub const MAX_BYTES_DO_DXF_DO_CARIMBO: u64 = 32 * 1024 * 1024;

/// O tamanho máximo de um `.ctb` que o programa lê do disco (um `.ctb` do AutoCAD tem uns 5 KB;
/// o leitor já é à prova de arquivo hostil, mas não vale ler gigabytes para recusá-lo).
pub const MAX_BYTES_DO_CTB: u64 = 16 * 1024 * 1024;

/// De quanto em quanto tempo se tenta de novo gravar as tabelas que não gravaram.
pub const INTERVALO_DA_NOVA_TENTATIVA: Duration = Duration::from_secs(5);

/// Lê os bytes de um `.ctb` escolhido na tela: só **arquivo regular** (pasta, FIFO e dispositivo
/// como `/dev/zero` são recusados antes de abrir), e a leitura **para** em
/// [`MAX_BYTES_DO_CTB`] + 1 bytes (`take`), então um arquivo que cresce entre a conferência e a
/// leitura, ou um tamanho que o sistema não informa, não trava a tela nem enche a memória.
pub fn ler_arquivo_do_ctb(caminho: &std::path::Path) -> Result<Vec<u8>, String> {
    ler_arquivo_com_teto(caminho, MAX_BYTES_DO_CTB, ".ctb")
}

/// Lê o DXF do carimbo da empresa escolhido na tela, com as mesmas defesas de
/// [`ler_arquivo_do_ctb`] e o teto [`MAX_BYTES_DO_DXF_DO_CARIMBO`].
pub fn ler_arquivo_do_dxf_do_carimbo(caminho: &std::path::Path) -> Result<Vec<u8>, String> {
    ler_arquivo_com_teto(caminho, MAX_BYTES_DO_DXF_DO_CARIMBO, "DXF")
}

fn ler_arquivo_com_teto(
    caminho: &std::path::Path,
    maximo: u64,
    tipo: &str,
) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let nao_regular = || {
        format!(
            "«{}» não é um arquivo comum: um {tipo} é um arquivo, não uma pasta nem um dispositivo.",
            caminho.display()
        )
    };
    let ler = |e: std::io::Error| format!("Não deu para ler «{}»: {e}.", caminho.display());
    if !std::fs::metadata(caminho).map_err(ler)?.is_file() {
        return Err(nao_regular());
    }
    let arquivo = std::fs::File::open(caminho).map_err(ler)?;
    // De novo, já com o arquivo aberto: o que se abriu é o que se confere.
    if !arquivo.metadata().map_err(ler)?.is_file() {
        return Err(nao_regular());
    }
    let mut bytes = Vec::new();
    arquivo
        .take(maximo + 1)
        .read_to_end(&mut bytes)
        .map_err(ler)?;
    if bytes.len() as u64 > maximo {
        return Err(format!(
            "O arquivo tem mais de {} MB: um {tipo} não é tão grande, e foi recusado.",
            maximo / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

/// Muda o estado da prancha e atualiza a tela.
fn mudar(ctx: &Ctx, f: impl FnOnce(&mut crate::Estado)) {
    ctx.com_estado_e_janela(|app, e| {
        f(e);
        e.prancha.suja = true;
        crate::depois_da_planta(app, e);
    });
}

/// Liga os callbacks de [`PranchaUi`].
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<PranchaUi>();
    ui.set_escalas(strings(&rotulos_das_escalas()));
    ui.set_carimbo_destinos_opcoes(strings(&opcoes_de_destino()));
    ui.set_formato_padrao(indice_do_formato(&FormatoDaPrancha::A3_PAISAGEM) as i32);
    macro_rules! ligar {
        ($metodo:ident, |$e:ident $(, $arg:ident)*| $corpo:block) => {{
            let ctx = ctx.clone();
            ui.$metodo(move |$($arg),*| {
                mudar(&ctx, |$e| $corpo);
            });
        }};
    }
    ligar!(on_abrir_prancha, |e, i| {
        e.prancha
            .abrir_prancha(&mut e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_abrir_nova, |e| {
        e.prancha.nova = true;
    });
    ligar!(on_fechar_nova, |e| {
        e.prancha.nova = false;
    });
    {
        let ctx2 = ctx.clone();
        ui.on_nova_prancha(move |nome, formato| {
            mudar(&ctx2, |e| {
                e.prancha.nova_prancha(
                    &mut e.projeto.sessao,
                    nome.as_str(),
                    formato.max(0) as usize,
                );
            });
            ctx2.com_estado_e_janela(|app, e| crate::focar_aba(app, e));
        });
    }
    ligar!(on_apagar_prancha, |e| {
        e.prancha.apagar_prancha(&mut e.projeto.sessao);
    });
    ligar!(on_renomear_prancha, |e, nome| {
        e.prancha
            .renomear_prancha(&mut e.projeto.sessao, nome.as_str());
    });
    ligar!(on_numerar_prancha, |e, n| {
        e.prancha.numerar_prancha(&mut e.projeto.sessao, n.as_str());
    });
    ligar!(on_formato_da_prancha, |e, i| {
        e.prancha
            .formato_da_prancha(&mut e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_tabela_da_prancha, |e, i| {
        e.prancha
            .tabela_da_prancha(&mut e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_criar_vista_do_seletor, |e| {
        e.prancha.criar_vista_do_seletor(&mut e.projeto.sessao);
    });
    ligar!(on_escolher_vista, |e, i| {
        e.prancha
            .escolher_vista(&e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_renomear_vista, |e, nome| {
        e.prancha
            .renomear_vista(&mut e.projeto.sessao, nome.as_str());
    });
    ligar!(on_escala_da_vista, |e, i| {
        e.prancha
            .escala_da_vista(&mut e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_apagar_vista, |e| {
        e.prancha.apagar_vista(&mut e.projeto.sessao);
    });
    ligar!(on_por_na_folha, |e| {
        e.prancha.por_na_folha(&mut e.projeto.sessao);
    });
    ligar!(on_por_vista_na_folha, |e, i| {
        e.prancha
            .por_vista_na_folha(&mut e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_detalhe_do_movel, |e| {
        e.prancha.detalhe_do_movel(&mut e.projeto.sessao);
    });
    ligar!(on_escala_da_janela, |e, i| {
        e.prancha
            .escala_da_janela(&mut e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_travar_janela, |e, t| {
        e.prancha.travar_janela(&mut e.projeto.sessao, t);
    });
    ligar!(on_apagar_janela, |e| {
        e.prancha.apagar_janela(&mut e.projeto.sessao);
    });
    ligar!(on_entrar_na_vista, |e| {
        e.prancha.entrar_na_vista(&mut e.projeto.sessao);
    });
    ligar!(on_sair_da_vista, |e| {
        e.prancha.sair_da_vista(&mut e.projeto.sessao);
    });
    ligar!(on_campo_do_carimbo, |e, etiqueta, valor| {
        e.prancha
            .campo_do_carimbo(&mut e.projeto.sessao, etiqueta.as_str(), valor.as_str());
    });
    ligar!(on_revisao_editada, |e, r| {
        e.prancha.revisao_editada(&mut e.projeto.sessao, r.as_str());
    });
    ligar!(on_zoom_100, |e| {
        e.prancha.zoom_100(&mut e.projeto.sessao);
    });
    ligar!(on_ajustar_a_tela, |e| {
        e.prancha.ajustar_a_tela(&mut e.projeto.sessao);
    });
    ligar!(on_alternar_espessuras, |e| {
        e.prancha.alternar_espessuras(&mut e.projeto.sessao);
    });
    ligar!(on_acionar_cota, |e| {
        e.prancha
            .acionar(&mut e.projeto.sessao, Ferramenta2D::CotaLinear);
    });
    ligar!(on_acionar_texto, |e| {
        e.prancha
            .acionar(&mut e.projeto.sessao, Ferramenta2D::Texto);
    });
    {
        let ctx = ctx.clone();
        ui.on_voltar_ao_modelo(move || {
            ctx.com_estado_e_janela(|app, e| {
                crate::trocar_de_aba(app, e, Aba::Vista3d);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_focar_folha(move || {
            ctx.com_estado_e_janela(|app, e| crate::focar_aba(app, e));
        });
    }
    // ---- exportar
    ligar!(on_abrir_exportar, |e| {
        e.prancha.abrir_exportar(&e.projeto.sessao);
    });
    ligar!(on_marcar_prancha, |e, i, m| {
        e.prancha.marcar_prancha_para_exportar(i.max(0) as usize, m);
    });
    ligar!(on_marcar_todas, |e, m| {
        e.prancha.marcar_todas_para_exportar(m);
    });
    ligar!(on_como_sai, |e, c| {
        e.prancha.como_sai(c == 1);
    });
    ligar!(on_abrir_exportar_dxf, |e| {
        e.prancha.abrir_exportar_dxf(&e.projeto.sessao);
    });
    {
        let ctx = ctx.clone();
        ui.on_gerar_exportacao(move || gerar_exportacao(&ctx));
    }
    {
        // A thread do DXF terminou (a janela chama isto pelo laço de eventos).
        let ctx = ctx.clone();
        ui.on_dxf_pronto(move || mudar(&ctx, |e| e.prancha.concluir_exportacao_dxf()));
    }
    // ---- carimbo da empresa
    {
        let ctx = ctx.clone();
        ui.on_importar_carimbo(move || importar_carimbo(&ctx));
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar_importar_carimbo(move || {
            mudar(&ctx, |e| e.prancha.fechar_importar_carimbo());
            ctx.com_estado_e_janela(|app, e| crate::focar_aba(app, e));
        });
    }
    ligar!(on_carimbo_escolher_bloco, |e, i| {
        e.prancha.escolher_bloco_do_carimbo(i.max(0) as usize);
    });
    ligar!(on_carimbo_destino, |e, campo, opcao| {
        e.prancha
            .destino_do_campo_do_carimbo(campo.max(0) as usize, opcao.max(0) as usize);
    });
    ligar!(on_carimbo_escopo, |e, todas| {
        e.prancha.escopo_do_carimbo(todas);
    });
    ligar!(on_alternar_carimbo_guardar, |e, guardar| {
        e.prancha.guardar_carimbo_da_empresa(guardar);
    });
    {
        let ctx = ctx.clone();
        ui.on_aplicar_carimbo(move || {
            mudar(&ctx, |e| {
                e.prancha.aplicar_carimbo_importado(&mut e.projeto.sessao);
            });
            // A janela fechou se deu certo: o teclado volta para a folha.
            ctx.com_estado_e_janela(|app, e| {
                if !e.prancha.tem_dialogo() {
                    crate::focar_aba(app, e);
                }
            });
        });
    }
    ligar!(on_voltar_ao_carimbo_padrao, |e, todas| {
        e.prancha
            .voltar_ao_carimbo_padrao(&mut e.projeto.sessao, todas);
    });
    ligar!(on_esquecer_carimbo_da_empresa, |e| {
        e.prancha.esquecer_carimbo_da_empresa(&mut e.projeto.sessao);
    });
    {
        let ctx = ctx.clone();
        ui.on_fechar_exportar(move || {
            mudar(&ctx, |e| e.prancha.fechar_exportar());
            ctx.com_estado_e_janela(|app, e| crate::focar_aba(app, e));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_gravar_exportacao(move || gravar_exportacao(&ctx));
    }
    // ---- imprimir
    ligar!(on_abrir_imprimir, |e| {
        e.prancha.abrir_imprimir(&mut e.projeto.sessao);
    });
    ligar!(on_confirmar_imprimir, |e| {
        let aviso = acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto());
        e.prancha.confirmar_imprimir(aviso);
    });
    {
        let ctx = ctx.clone();
        ui.on_fechar_imprimir(move || {
            mudar(&ctx, |e| e.prancha.fechar_imprimir());
            ctx.com_estado_e_janela(|app, e| crate::focar_aba(app, e));
        });
    }
    // ---- penas
    ligar!(on_abrir_penas, |e| {
        e.prancha.abrir_penas(&e.projeto.sessao);
    });
    {
        let ctx = ctx.clone();
        ui.on_fechar_penas(move || {
            mudar(&ctx, |e| e.prancha.fechar_penas());
            ctx.com_estado_e_janela(|app, e| crate::focar_aba(app, e));
        });
    }
    ligar!(on_escolher_tabela, |e, i| {
        e.prancha
            .escolher_tabela(&e.projeto.sessao, i.max(0) as usize);
    });
    ligar!(on_tabela_nova, |e, n| {
        e.prancha.tabela_nova(&mut e.projeto.sessao, n.as_str());
    });
    ligar!(on_tabela_duplicar, |e, n| {
        e.prancha.tabela_duplicar(&mut e.projeto.sessao, n.as_str());
    });
    ligar!(on_tabela_renomear, |e, n| {
        e.prancha.tabela_renomear(&mut e.projeto.sessao, n.as_str());
    });
    ligar!(on_tabela_descrever, |e, d| {
        e.prancha
            .tabela_descrever(&mut e.projeto.sessao, d.as_str());
    });
    ligar!(on_tabela_apagar, |e| {
        e.prancha.tabela_apagar(&mut e.projeto.sessao);
    });
    ligar!(on_escolher_pena, |e, i| {
        e.prancha.escolher_pena(i.max(0) as usize);
    });
    ligar!(on_editar_penas, |e, de, ate, cor, esp, inte| {
        e.prancha.editar_penas(
            &mut e.projeto.sessao,
            de.as_str(),
            ate.as_str(),
            cor.as_str(),
            esp.as_str(),
            inte.as_str(),
        );
    });
    {
        let ctx = ctx.clone();
        ui.on_importar_ctb(move |nome| importar_ctb(&ctx, nome.to_string()));
    }
}

/// O botão "Conferir" do diálogo de exportar. O PDF sai na hora; o DXF vai para uma **thread** (a
/// tela mostra "Gerando…" e continua respondendo) e, ao terminar, a thread acorda a janela pelo
/// laço de eventos (`dxf-pronto`).
fn gerar_exportacao(ctx: &Ctx) {
    let mut trabalho = None;
    mudar(ctx, |e| {
        if e.prancha.exportar_e_dxf() {
            trabalho = e.prancha.iniciar_exportacao_dxf(&e.projeto.sessao);
        } else {
            e.prancha.gerar_exportacao(&mut e.projeto.sessao);
        }
    });
    let Some(trabalho) = trabalho else { return };
    let janela = ctx.app.clone();
    let lancada = std::thread::Builder::new()
        .name("exportar-dxf".into())
        .spawn(move || {
            trabalho.executar();
            let _ =
                janela.upgrade_in_event_loop(|app| app.global::<PranchaUi>().invoke_dxf_pronto());
        });
    if lancada.is_err() {
        mudar(ctx, |e| {
            e.prancha
                .falha_ao_gerar_dxf("Não deu para iniciar a geração do DXF.".to_owned());
        });
    }
}

/// Grava os PDFs (ou DXFs) gerados onde a pessoa escolher, sem bloquear a janela.
fn gravar_exportacao(ctx: &Ctx) {
    if ctx.ocupado.replace(true) {
        return;
    }
    // Pega o que gravar, o formato e o nome sugerido antes do diálogo.
    let Some((arquivos, nome, extensao)) = ctx
        .com_estado(|e| {
            let extensao = if e.prancha.exportar_e_dxf() {
                "dxf"
            } else {
                "pdf"
            };
            e.prancha.exportar.saida.as_ref().map(|s| {
                (
                    s.arquivos.clone(),
                    s.arquivos
                        .first()
                        .map(|a| a.nome_sugerido.clone())
                        .unwrap_or_else(|| format!("pranchas.{extensao}")),
                    extensao,
                )
            })
        })
        .flatten()
    else {
        ctx.ocupado.set(false);
        return;
    };
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let resultado: Option<Result<Vec<PathBuf>, String>> = if arquivos.len() == 1 {
            escolher_destino(&nome_de_arquivo_seguro(&nome), extensao)
                .await
                .map(|c| saida_disco::gravar_pdf(&c, &arquivos[0].bytes).map(|()| vec![c]))
        } else {
            escolher_pasta(extensao)
                .await
                .map(|pasta| saida_disco::gravar_pdfs_na_pasta(&pasta, &arquivos))
        };
        ctx2.ocupado.set(false);
        let Some(resultado) = resultado else { return };
        mudar(&ctx2, |e| {
            let aviso = acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto());
            e.prancha.exportacao_gravada(resultado, aviso);
        });
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

/// O que a janela mostra depois de gravar o PDF da impressão: o que diz o leitor (ou o teste sem leitor),
/// com o aviso dos créditos CC BY à frente quando há (N1: a faixa do rodapé corta o fim).
pub(crate) fn mensagem_da_impressao(
    sem_leitor: bool,
    caminho: &std::path::Path,
    aviso_de_credito: Option<&str>,
) -> String {
    let texto = if sem_leitor {
        format!(
            "PDF gravado em {} (teste: o leitor não foi aberto).",
            caminho.display()
        )
    } else {
        "PDF aberto no leitor. Imprima em tamanho real (100%).".to_owned()
    };
    acervo_tela::com_aviso_de_credito(texto, aviso_de_credito)
}

/// "Importar carimbo (DXF)…": escolhe o arquivo, lê (com limite de tamanho) e abre a janela do
/// casamento das etiquetas. O arquivo que não serve vira mensagem sobre a folha.
fn importar_carimbo(ctx: &Ctx) {
    if ctx.ocupado.replace(true) {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let escolhido = escolher_dxf_do_carimbo().await;
        ctx2.ocupado.set(false);
        let Some(caminho) = escolhido else { return };
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lido = ler_arquivo_do_dxf_do_carimbo(&caminho);
        mudar(&ctx2, |e| match lido {
            Ok(bytes) => e.prancha.importar_carimbo(&bytes, &nome),
            Err(t) => e.prancha.falha_ao_ler_o_carimbo(t),
        });
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

/// Escolhe o `.ctb`, lê (com limite de tamanho) e importa. O relatório do leitor e a recusa de um
/// arquivo hostil aparecem no diálogo de penas.
fn importar_ctb(ctx: &Ctx, nome_digitado: String) {
    if ctx.ocupado.replace(true) {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let escolhido = escolher_ctb().await;
        ctx2.ocupado.set(false);
        let Some(caminho) = escolhido else { return };
        let estem = caminho
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // O campo de nome começa com o da tabela escolhida: só vale o que a pessoa digitou de
        // diferente; senão a tabela leva o nome do arquivo.
        let da_escolhida = ctx2
            .com_estado(|e| e.prancha.nome_da_tabela_escolhida())
            .flatten();
        let nome = if nome_digitado.trim().is_empty()
            || da_escolhida.as_deref() == Some(nome_digitado.trim())
        {
            estem
        } else {
            nome_digitado
        };
        let lido = ler_arquivo_do_ctb(&caminho);
        mudar(&ctx2, |e| match lido {
            Ok(bytes) => e.prancha.importar_ctb(&mut e.projeto.sessao, &bytes, &nome),
            Err(t) => e.prancha.falha_de_importacao(t),
        });
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

/// O caminho do logotipo de Dados do escritório (PR 9b, item B) e o nome do escritório da configuração
/// (R8: o logotipo só sai nas pranchas gravadas com ele); `None` se não há caminho. O carimbo de
/// arquitetura só o desenha se o arquivo abre (ver `gerar_pdfs`).
fn logotipo_do_escritorio(sessao: &Sessao) -> Option<(std::path::PathBuf, String)> {
    let dados = sessao.configuracao().dados_do_escritorio();
    let texto = dados.logotipo.trim();
    (!texto.is_empty()).then(|| (std::path::PathBuf::from(texto), dados.nome.clone()))
}

/// O logotipo de [`logotipo_do_escritorio`] na forma que a exportação recebe.
fn com_logotipo(logo: &Option<(std::path::PathBuf, String)>) -> Option<LogotipoDoEscritorio<'_>> {
    logo.as_ref()
        .map(|(caminho, escritorio)| LogotipoDoEscritorio {
            caminho,
            escritorio,
        })
}
