//! Tela "Conferir planta" para importação de plantas DWG/DXF (etapa D3).
//!
//! A leitura do arquivo roda em uma thread de trabalho (a janela continua respondendo e pode
//! cancelar). Ao terminar, o reconhecimento roda com o perfil do usuário e abre o painel de
//! conferência: reclassificação de camadas (re-executando [`reconhecimento::reconhecer`]),
//! revisão item a item (verde/amarelo/vermelho), avisos, salvamento do perfil e aplicação em uma
//! única transação no projeto (desfazível com um único Ctrl+Z).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use modelo::{Documento2D, TipoAbertura};
use reconhecimento::{ClasseCamada, EstadoConferenciaPlanta, EstadoItem};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{
    CamadaPlantaUi, ConferirPlantaUi, Estado, ItemPlantaUi, Janela, PavimentoPlantaUi,
    reconhecimento_disco, redesenhar,
};

/// Intervalo de consulta à thread de leitura do DWG/DXF.
pub const TIQUE: Duration = Duration::from_millis(100);

/// Estado da importação de planta DWG/DXF em andamento.
#[derive(Default)]
pub struct EstadoPlantaDwg {
    leitura: Option<(String, Receiver<Result<Documento2D, String>>)>,
    /// Reconhecimento (ou troca de classe de camada) rodando numa thread de trabalho (I4).
    trabalho: Option<Trabalho>,
    tela: Option<TelaPlantaAberta>,
}

impl EstadoPlantaDwg {
    pub fn ocupado(&self) -> bool {
        self.leitura.is_some() || self.trabalho.is_some() || self.tela.is_some()
    }

    /// Nome do arquivo e o que está sendo feito, enquanto a tela espera uma thread de trabalho.
    fn em_andamento(&self) -> Option<(String, &'static str)> {
        if let Some((nome, _)) = self.leitura.as_ref() {
            return Some((nome.clone(), "Lendo"));
        }
        self.trabalho
            .as_ref()
            .map(|t| (t.nome.clone(), t.descricao))
    }
}

/// Resultado de uma thread de trabalho da tela: a conferência nova ou a já alterada.
type ResultadoTrabalho = Result<EstadoConferenciaPlanta, String>;

/// O que fazer com o resultado do trabalho quando ele chegar.
enum Destino {
    /// Abre a tela com a conferência recém-criada do arquivo `nome_arquivo`.
    Nova { nome_arquivo: String },
    /// Substitui a conferência da tela aberta (troca de classe de camada).
    Reclassificada,
}

/// Uma conta pesada (reconhecimento ou reprocessamento) fora da thread da interface. Cancelar
/// (ou soltar o estado, ao trocar ou fechar o projeto) marca `cancelado`: o resultado é descartado.
struct Trabalho {
    nome: String,
    descricao: &'static str,
    destino: Destino,
    rx: Receiver<ResultadoTrabalho>,
    cancelado: Arc<AtomicBool>,
}

impl Drop for Trabalho {
    fn drop(&mut self) {
        self.cancelado.store(true, Ordering::Relaxed);
    }
}

/// Roda `conta` numa thread de trabalho. Um pânico vira mensagem (o `protegido` vale na thread).
fn iniciar_trabalho(
    nome: String,
    descricao: &'static str,
    destino: Destino,
    conta: impl FnOnce() -> ResultadoTrabalho + Send + 'static,
) -> Trabalho {
    let (tx, rx) = mpsc::channel();
    let cancelado = Arc::new(AtomicBool::new(false));
    let marca = Arc::clone(&cancelado);
    std::thread::spawn(move || {
        let resultado = protegido(conta).and_then(|r| r);
        if !marca.load(Ordering::Relaxed) {
            let _ = tx.send(resultado);
        }
    });
    Trabalho {
        nome,
        descricao,
        destino,
        rx,
        cancelado,
    }
}

struct TelaPlantaAberta {
    nome_arquivo: String,
    conferencia: EstadoConferenciaPlanta,
    mensagem: String,
    aguardando_confirmacao_duvidas: bool,
}

/// Inicia a leitura em segundo plano de `caminho` (DWG ou DXF).
pub fn comecar(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    let nome = caminho
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("planta")
        .to_string();

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(ler_documento_planta(&caminho));
    });

    e.planta_dwg.leitura = Some((nome, rx));
    e.planta_dwg.tela = None;
    espelhar(app, e);
}

fn ler_documento_planta(caminho: &Path) -> Result<Documento2D, String> {
    let ext = caminho
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "dwg" => leitor_dwg::ler_desenho_arquivo(caminho, &leitor_dwg::Opcoes::default())
            .map(|d| d.documento)
            .map_err(|err| format!("não foi possível ler o DWG: {err}")),
        "dxf" => cad2d::dxf::ler_dxf_de_arquivo(caminho)
            .map(|l| l.documento)
            .map_err(|err| format!("não foi possível ler o DXF: {err}")),
        _ => Err("formato não suportado (use .dwg ou .dxf)".to_string()),
    }
}

/// Chamado periodicamente pelo timer da janela para verificar se a leitura e o reconhecimento em
/// segundo plano acabaram. A leitura do arquivo termina em `leitura`; o reconhecimento dela roda em
/// seguida numa thread de trabalho (I4), para a janela não travar.
pub fn tique(app: &Janela, e: &mut Estado) {
    let leitura_pronta = match e.planta_dwg.leitura.as_ref() {
        Some((_, rx)) => match rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err("leitura da planta interrompida".to_string()))
            }
        },
        None => None,
    };
    if let Some(res) = leitura_pronta {
        let Some((nome_arquivo, _)) = e.planta_dwg.leitura.take() else {
            return;
        };
        match res {
            Ok(doc) => {
                let perfil = reconhecimento_disco::carregar_perfil_padrao_usuario();
                let nome_amb = Path::new(&nome_arquivo)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Planta importada")
                    .to_string();
                e.planta_dwg.trabalho = Some(iniciar_trabalho(
                    nome_arquivo.clone(),
                    "Reconhecendo",
                    Destino::Nova { nome_arquivo },
                    move || Ok(EstadoConferenciaPlanta::novo(doc, perfil, nome_amb)),
                ));
            }
            Err(erro) => {
                e.faixa = erro;
            }
        }
        espelhar(app, e);
        return;
    }

    let resultado = match e.planta_dwg.trabalho.as_ref() {
        Some(t) => match t.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(
                "o reconhecimento da planta foi interrompido".to_string(),
            )),
        },
        None => None,
    };
    let Some(resultado) = resultado else {
        return;
    };
    let Some(trabalho) = e.planta_dwg.trabalho.take() else {
        return;
    };
    match (resultado, &trabalho.destino) {
        (Ok(conferencia), Destino::Nova { nome_arquivo }) => {
            e.planta_dwg.tela = Some(TelaPlantaAberta {
                nome_arquivo: nome_arquivo.clone(),
                conferencia,
                mensagem: String::new(),
                aguardando_confirmacao_duvidas: false,
            });
        }
        (Ok(conferencia), Destino::Reclassificada) => {
            if let Some(tela) = e.planta_dwg.tela.as_mut() {
                tela.conferencia = conferencia;
                tela.aguardando_confirmacao_duvidas = false;
                tela.mensagem.clear();
            }
        }
        (Err(erro), Destino::Nova { .. }) => {
            e.faixa = erro;
        }
        (Err(erro), Destino::Reclassificada) => {
            if let Some(tela) = e.planta_dwg.tela.as_mut() {
                tela.mensagem = erro;
            }
        }
    }
    espelhar(app, e);
}

/// Roda `f` isolando um pânico do reconhecimento: devolve uma mensagem de erro para a tela em
/// vez de derrubar o programa (PR 107a B1). A mensagem é a única parte que a tela mostra; o
/// detalhe do pânico segue para o erro padrão do Rust.
fn protegido<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|_| {
        "Falha interna no reconhecimento da planta; a operação foi cancelada.".to_string()
    })
}

/// Reclassifica uma camada do desenho e re-executa o reconhecimento numa thread de trabalho (I4).
/// Trabalha numa cópia: se o reconhecimento falhar, a tela segue com o estado anterior.
pub fn alterar_classe_camada(app: &Janela, e: &mut Estado, camada: &str, classe_indice: i32) {
    if let Some(tela) = e.planta_dwg.tela.as_ref() {
        let classe = indice_para_classe(classe_indice);
        let mut nova = tela.conferencia.clone();
        let camada = camada.to_string();
        let nome = tela.nome_arquivo.clone();
        e.planta_dwg.trabalho = Some(iniciar_trabalho(
            nome,
            "Reprocessando",
            Destino::Reclassificada,
            move || {
                nova.alterar_classe_camada(&camada, classe);
                Ok(nova)
            },
        ));
    }
    espelhar(app, e);
}

/// Muda o estado (0 = Aceito, 1 = Pendente, 2 = Rejeitado) de um item proposto.
pub fn alternar_item(app: &Janela, e: &mut Estado, categoria: i32, indice: i32, novo_estado: i32) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        let estado = match novo_estado {
            0 => EstadoItem::Aceito,
            2 => EstadoItem::Rejeitado,
            _ => EstadoItem::Pendente,
        };
        let idx = indice.max(0) as usize;
        match categoria {
            0 => {
                if let Some(slot) = tela.conferencia.estado_paredes.get_mut(idx) {
                    *slot = estado;
                }
            }
            1 => {
                if let Some(slot) = tela.conferencia.estado_aberturas.get_mut(idx) {
                    *slot = estado;
                }
            }
            2 => {
                if let Some(slot) = tela.conferencia.estado_comodos.get_mut(idx) {
                    *slot = estado;
                }
            }
            _ => {}
        }
        tela.aguardando_confirmacao_duvidas = false;
        tela.mensagem.clear();
    }
    espelhar(app, e);
}

/// Marca todas as dúvidas pendentes como aceitas.
pub fn aceitar_todas_duvidas(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        tela.conferencia.aceitar_todas_duvidas();
        tela.aguardando_confirmacao_duvidas = false;
        tela.mensagem.clear();
    }
    espelhar(app, e);
}

/// Alterna a opção de manter o desenho original na camada travada `AX-REF-DWG`.
pub fn alternar_referencia(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        tela.conferencia.manter_referencia_dwg = !tela.conferencia.manter_referencia_dwg;
    }
    espelhar(app, e);
}

/// Salva o perfil de reconhecimento atual em `<config>/AxiordosArq/reconhecimento/<nome>.json`.
pub fn salvar_perfil(app: &Janela, e: &mut Estado) {
    if let Some(tela) = e.planta_dwg.tela.as_mut() {
        match reconhecimento_disco::salvar_perfil_usuario(&tela.conferencia.perfil) {
            Ok(_) => {
                tela.mensagem = format!(
                    "Perfil \"{}\" salvo com sucesso.",
                    tela.conferencia.perfil.nome
                );
            }
            Err(err) => {
                tela.mensagem = format!("Não foi possível salvar o perfil: {err}");
            }
        }
    }
    espelhar(app, e);
}

/// Aplica os itens aceitos em uma única transação no projeto. Se houver dúvidas pendentes, pede
/// confirmação explícita antes de aplicar deixando-as de fora.
pub fn aplicar(app: &Janela, e: &mut Estado) {
    let Some(tela) = e.planta_dwg.tela.as_mut() else {
        return;
    };
    let duvidas = tela.conferencia.total_duvidas_pendentes();
    if duvidas > 0 && !tela.aguardando_confirmacao_duvidas {
        tela.aguardando_confirmacao_duvidas = true;
        tela.mensagem = format!(
            "Há {duvidas} item(ns) em dúvida que ficarão de fora. Clique novamente para confirmar ou aceite as dúvidas acima."
        );
        espelhar(app, e);
        return;
    }

    let conferencia = tela.conferencia.clone();
    let nome = tela.nome_arquivo.clone();
    let fator = conferencia.fator_para_mm();

    match e.projeto.sessao.aplicar_no_projeto(|proj| {
        conferencia.aplicar_no_projeto_com_referencia(proj, |original| {
            editor::referencia_planta::referencia_em_mm(original, fator)
        })
    }) {
        Ok(resumo) => {
            e.planta_dwg.tela = None;
            e.faixa = format!(
                "Planta aplicada ({nome}): {} paredes, {} aberturas, {} cômodos ({} campos A DEFINIR)",
                resumo.paredes_criadas.len(),
                resumo.aberturas_criadas.len(),
                resumo.comodos_criados.len(),
                resumo.campos_a_definir.len(),
            );
        }
        Err(erro) => {
            if let Some(tela) = e.planta_dwg.tela.as_mut() {
                tela.aguardando_confirmacao_duvidas = false;
                tela.mensagem = format!("Não foi possível aplicar a planta: {erro}");
            }
        }
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Fecha a tela ou cancela a leitura em segundo plano sem alterar o projeto.
pub fn cancelar(app: &Janela, e: &mut Estado) {
    e.planta_dwg.leitura = None;
    // Soltar o trabalho marca o cancelamento: o resultado que ainda chegar é descartado.
    e.planta_dwg.trabalho = None;
    e.planta_dwg.tela = None;
    espelhar(app, e);
    redesenhar(app, e);
}

fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<ConferirPlantaUi>();
    if let Some((nome, descricao)) = e.planta_dwg.em_andamento() {
        ui.set_aberta(true);
        ui.set_lendo(true);
        ui.set_titulo(SharedString::from(format!("{descricao} planta {nome}…")));
        ui.set_resumo(SharedString::from(
            "Trabalho em segundo plano: o desenho continua respondendo. Cancelar descarta o resultado.",
        ));
        ui.set_avisos(SharedString::default());
        ui.set_mensagem(SharedString::default());
        ui.set_pode_aplicar(false);
        ui.set_duvidas_pendentes(0);
        ui.set_aguardando_confirmacao_duvidas(false);
        ui.set_camadas(ModelRc::new(VecModel::from(Vec::<CamadaPlantaUi>::new())));
        ui.set_itens(ModelRc::new(VecModel::from(Vec::<ItemPlantaUi>::new())));
        ui.set_pavimentos(ModelRc::new(
            VecModel::from(Vec::<PavimentoPlantaUi>::new()),
        ));
        return;
    }

    let Some(tela) = e.planta_dwg.tela.as_ref() else {
        ui.set_aberta(false);
        ui.set_lendo(false);
        return;
    };

    let conf = &tela.conferencia;
    let prop = &conf.proposta;
    ui.set_aberta(true);
    ui.set_lendo(false);
    ui.set_titulo(SharedString::from(format!(
        "Conferir planta: {}",
        tela.nome_arquivo
    )));
    ui.set_resumo(SharedString::from(format!(
        "Paredes: {} · Aberturas: {} · Cômodos: {} · Unidade: ×{:.0} mm · Escala: 1:{:.0} · Cotas conferidas: {} (falsas: {})",
        prop.paredes.len(),
        prop.aberturas.len(),
        prop.comodos.len(),
        prop.unidade_usada,
        prop.escala_usada,
        prop.resumo_cotas.conferidas,
        prop.resumo_cotas.texto_falso,
    )));

    let mut texto_avisos = String::new();
    for (i, av) in prop.avisos.iter().take(6).enumerate() {
        if i > 0 {
            texto_avisos.push('\n');
        }
        let _ = write!(&mut texto_avisos, "• {}", av.mensagem);
    }
    if prop.avisos.len() > 6 {
        let _ = write!(
            &mut texto_avisos,
            "\n… e mais {} avisos.",
            prop.avisos.len() - 6
        );
    }
    ui.set_avisos(SharedString::from(texto_avisos));
    ui.set_mensagem(SharedString::from(tela.mensagem.as_str()));
    ui.set_manter_referencia(conf.manter_referencia_dwg);
    ui.set_duvidas_pendentes(conf.total_duvidas_pendentes() as i32);
    ui.set_aguardando_confirmacao_duvidas(tela.aguardando_confirmacao_duvidas);
    ui.set_pode_aplicar(conf.total_aceitos() > 0);

    let camadas_ui: Vec<CamadaPlantaUi> = conf
        .camadas_do_desenho()
        .into_iter()
        .map(|c| CamadaPlantaUi {
            nome: SharedString::from(c.nome),
            quantidade: c.quantidade_entidades as i32,
            classe_indice: classe_para_indice(c.classe),
        })
        .collect();
    ui.set_camadas(ModelRc::new(VecModel::from(camadas_ui)));

    let mut itens_ui: Vec<ItemPlantaUi> = Vec::new();
    for (idx, p) in prop.paredes.iter().enumerate() {
        let comp = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
        let est = estado_para_indice(conf.estado_paredes[idx]);
        itens_ui.push(ItemPlantaUi {
            categoria: 0,
            indice: idx as i32,
            titulo: SharedString::from(format!("Parede #{} ({:.0} mm)", idx + 1, p.espessura)),
            detalhe: SharedString::from(format!(
                "Comprimento: {:.2} m · Altura: {:.2} m ({})",
                comp / 1000.0,
                p.altura / 1000.0,
                if p.motivos.is_empty() {
                    "Certo".to_string()
                } else {
                    format!("{} motivo(s) de dúvida", p.motivos.len())
                }
            )),
            estado: est,
        });
    }
    for (idx, a) in prop.aberturas.iter().enumerate() {
        let tipo_txt = match a.tipo {
            TipoAbertura::Porta => "Porta",
            TipoAbertura::Janela => "Janela",
            TipoAbertura::Vao => "Vão livre",
        };
        let est = estado_para_indice(conf.estado_aberturas[idx]);
        itens_ui.push(ItemPlantaUi {
            categoria: 1,
            indice: idx as i32,
            titulo: SharedString::from(format!(
                "{tipo_txt} #{} ({:.0}×{:.0} mm)",
                idx + 1,
                a.largura,
                a.altura
            )),
            detalhe: SharedString::from(format!(
                "Parede #{} · Peitoril: {:.0} mm",
                a.parede + 1,
                a.peitoril
            )),
            estado: est,
        });
    }
    for (idx, c) in prop.comodos.iter().enumerate() {
        let est = estado_para_indice(conf.estado_comodos[idx]);
        itens_ui.push(ItemPlantaUi {
            categoria: 2,
            indice: idx as i32,
            titulo: SharedString::from(format!("Cômodo: {}", c.nome)),
            detalhe: SharedString::from(format!("Área: {:.2} m²", c.area_m2)),
            estado: est,
        });
    }
    ui.set_itens(ModelRc::new(VecModel::from(itens_ui)));

    let pavs_ui: Vec<PavimentoPlantaUi> = prop
        .pavimentos
        .iter()
        .map(|pv| PavimentoPlantaUi {
            nome: SharedString::from(pv.nome.as_str()),
            ordem: pv.ordem,
            detalhe: SharedString::from(format!(
                "Alinhamento: ({:.0}, {:.0}) mm · {}",
                pv.deslocamento_alinhamento.x,
                pv.deslocamento_alinhamento.y,
                match pv.elevacao {
                    Some(e) => format!("Cota {:.2} m", e / 1000.0),
                    None => "Elevação A DEFINIR".to_string(),
                }
            )),
        })
        .collect();
    ui.set_pavimentos(ModelRc::new(VecModel::from(pavs_ui)));
}

fn classe_para_indice(c: ClasseCamada) -> i32 {
    match c {
        ClasseCamada::Parede => 0,
        ClasseCamada::Porta => 1,
        ClasseCamada::Janela => 2,
        ClasseCamada::Ignorar => 3,
        ClasseCamada::Desconhecida => 4,
    }
}

fn indice_para_classe(i: i32) -> ClasseCamada {
    match i {
        0 => ClasseCamada::Parede,
        1 => ClasseCamada::Porta,
        2 => ClasseCamada::Janela,
        3 => ClasseCamada::Ignorar,
        _ => ClasseCamada::Desconhecida,
    }
}

fn estado_para_indice(e: EstadoItem) -> i32 {
    match e {
        EstadoItem::Aceito => 0,
        EstadoItem::Pendente => 1,
        EstadoItem::Rejeitado => 2,
    }
}

#[cfg(test)]
mod testes {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use super::{Destino, iniciar_trabalho, protegido};

    fn esperar(t: &super::Trabalho) -> super::ResultadoTrabalho {
        t.rx.recv_timeout(Duration::from_secs(10))
            .expect("o trabalho devolve um resultado")
    }

    /// I4: o reconhecimento roda numa thread de trabalho e o resultado volta por canal, sem travar
    /// quem chamou. Um erro da conta chega como erro.
    #[test]
    fn trabalho_entrega_o_erro_da_thread_pelo_canal() {
        let t = iniciar_trabalho(
            "planta".into(),
            "Reconhecendo",
            Destino::Reclassificada,
            || Err("sem arquivo".to_string()),
        );
        assert_eq!(esperar(&t).err().as_deref(), Some("sem arquivo"));
    }

    /// I4: um pânico na thread de trabalho vira mensagem para a tela (o `protegido` vale lá também).
    #[test]
    fn trabalho_com_panico_vira_mensagem() {
        let t = iniciar_trabalho(
            "planta".into(),
            "Reprocessando",
            Destino::Reclassificada,
            || panic!("ordem não total"),
        );
        let erro = esperar(&t).err().unwrap_or_default();
        assert!(erro.contains("Falha interna"), "{erro}");
    }

    /// I4: soltar o trabalho (Cancelar, trocar ou fechar o projeto) marca o cancelamento, e a thread
    /// não manda o resultado que ainda chegar.
    #[test]
    fn soltar_o_trabalho_marca_o_cancelamento() {
        let (portao, aberto) = std::sync::mpsc::channel::<()>();
        let t = iniciar_trabalho(
            "planta".into(),
            "Reconhecendo",
            Destino::Reclassificada,
            move || {
                let _ = aberto.recv();
                Err("tarde demais".to_string())
            },
        );
        let cancelado = std::sync::Arc::clone(&t.cancelado);
        assert!(!cancelado.load(Ordering::Relaxed));
        drop(t);
        assert!(cancelado.load(Ordering::Relaxed));
        let _ = portao.send(());
    }

    #[test]
    fn protegido_devolve_o_valor_ou_erro_no_lugar_do_panico() {
        assert_eq!(protegido(|| 7), Ok(7));
        let erro = protegido(|| -> i32 { panic!("ordem não total") });
        assert!(
            erro.is_err(),
            "um pânico do reconhecimento vira erro na tela"
        );
    }
}
