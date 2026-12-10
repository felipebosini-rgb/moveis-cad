//! A importação de IFC pela janela: o arquivo é lido numa thread de trabalho (a janela segue
//! respondendo); a tela mostra o que entra e o que muda no projeto (comparação por GlobalId), os
//! avisos e os níveis a trazer; ao confirmar, a conversão entra no projeto numa transação só (um
//! desfazer). A conta dos textos é pura e testada aqui; a conversão e a aplicação são do `editor`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use editor::{Comparacao, Conversao, TipoObjeto};
use modelo::{Id, Nivel};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{Estado, IfcUi, Janela, NivelIfcUi, redesenhar};

/// De quanto em quanto tempo a janela pergunta à thread de leitura (dez vezes por segundo).
pub const TIQUE: Duration = Duration::from_millis(100);

/// Quantos avisos a tela lista; o resto vira uma linha com a contagem.
const AVISOS_NA_TELA: usize = 6;

/// A importação de IFC em curso: a leitura (uma thread), e a tela quando a leitura termina.
#[derive(Default)]
pub struct EstadoIfc {
    leitura: Option<(String, Receiver<Result<Conversao, String>>)>,
    tela: Option<TelaIfc>,
}

impl EstadoIfc {
    /// Há uma leitura ou uma tela aberta: outra importação (de IFC ou de modelo) espera.
    pub fn ocupado(&self) -> bool {
        self.leitura.is_some() || self.tela.is_some()
    }
}

/// A tela aberta: a conversão inteira do arquivo e, por nível, se ele entra.
pub struct TelaIfc {
    nome: String,
    conversao: Conversao,
    niveis: Vec<(Id<Nivel>, String, bool)>,
    mensagem: String,
}

/// Os textos da tela e se o botão Importar vale, calculados da conversão já filtrada pelos níveis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Textos {
    pub titulo: String,
    pub resumo: String,
    pub diferencas: String,
    pub avisos: String,
    pub pode_importar: bool,
    pub mensagem: String,
}

/// É um arquivo que a importação de IFC lê (pela extensão, sem diferenciar maiúsculas)?
pub fn e_ifc(caminho: &Path) -> bool {
    caminho
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ifc") || e.eq_ignore_ascii_case("ifczip"))
}

/// Os textos da tela para `conversao` (já filtrada pelos níveis escolhidos) e a comparação com o
/// projeto. Sem nada a aplicar, o botão Importar fica desligado e a mensagem diz por quê.
pub fn textos(nome: &str, conversao: &Conversao, comparacao: &Comparacao) -> Textos {
    let reimportacao = comparacao.mantidos > 0 || comparacao.total_mudam() > 0;
    let titulo = if reimportacao {
        format!("Reimportar IFC: {nome}")
    } else {
        format!("Importar IFC: {nome}")
    };
    let resumo = format!(
        "Níveis: {} · Ambientes: {} · Cômodos: {} · Paredes: {} · Portas, janelas e vãos: {} · \
         Pisos: {} · Forros: {} · Malhas de referência: {}",
        conversao.niveis.len(),
        conversao.ambientes.len(),
        conversao.comodos.len(),
        conversao.paredes.len(),
        conversao.aberturas.len(),
        conversao.pisos.len(),
        conversao.forros.len(),
        conversao.referencias.len(),
    );
    let diferencas = if reimportacao {
        format!(
            "Entram: {}\nMudam: {}\nIguais: {}\nO que está no projeto e não está no arquivo fica como está.",
            lista_por_tipo(&comparacao.entram),
            lista_por_tipo(&comparacao.mudam),
            comparacao.mantidos,
        )
    } else {
        format!("Entram: {}", lista_por_tipo(&comparacao.entram))
    };
    let avisos = lista_de_avisos(conversao);
    let pode_importar = !comparacao.nada_a_aplicar() && !conversao.niveis.is_empty();
    let mensagem = if conversao.niveis.is_empty() {
        "Escolha pelo menos um nível.".to_string()
    } else if comparacao.nada_a_aplicar() {
        "Nada a importar: o projeto já tem o que o arquivo traz.".to_string()
    } else {
        String::new()
    };
    Textos {
        titulo,
        resumo,
        diferencas,
        avisos,
        pode_importar,
        mensagem,
    }
}

/// "3 paredes, 1 cômodo" a partir da contagem por tipo; "nenhum" quando não há nada.
fn lista_por_tipo(contagem: &std::collections::BTreeMap<TipoObjeto, usize>) -> String {
    let partes: Vec<String> = contagem
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(tipo, n)| format!("{n} {}", tipo.nome_plural()))
        .collect();
    if partes.is_empty() {
        "nenhum".to_string()
    } else {
        partes.join(", ")
    }
}

/// Os avisos da conversão, um por linha (até [`AVISOS_NA_TELA`]), e a contagem do resto.
fn lista_de_avisos(conversao: &Conversao) -> String {
    let avisos = &conversao.avisos;
    if avisos.is_empty() {
        return String::new();
    }
    let mut texto = format!("Avisos ({}):", avisos.len());
    for aviso in avisos.iter().take(AVISOS_NA_TELA) {
        match &aviso.nome {
            Some(nome) => {
                let _ = write!(texto, "\n{} {}: {}", aviso.codigo, nome, aviso.texto);
            }
            None => {
                let _ = write!(texto, "\n{}: {}", aviso.codigo, aviso.texto);
            }
        }
    }
    if avisos.len() > AVISOS_NA_TELA {
        let _ = write!(texto, "\n… e mais {}", avisos.len() - AVISOS_NA_TELA);
    }
    texto
}

/// Começa a ler o IFC `caminho` numa thread de trabalho. A tela aparece (com o nome) enquanto lê.
pub fn comecar(app: &Janela, e: &mut Estado, caminho: PathBuf) {
    let nome = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (envio, recebimento) = mpsc::channel();
    let nome_da_thread = nome.clone();
    let lancado = std::thread::Builder::new()
        .name("importacao-ifc".into())
        .spawn(move || {
            let resultado = std::fs::read(&caminho)
                .map_err(|erro| format!("Não consegui ler {nome_da_thread}: {erro}"))
                .and_then(|bytes| {
                    editor::ler_ifc(bytes).map_err(|erro| format!("{nome_da_thread}: {erro}"))
                });
            let _ = envio.send(resultado);
        });
    match lancado {
        Ok(_) => {
            e.ifc.leitura = Some((nome, recebimento));
            e.ifc.tela = None;
        }
        Err(erro) => e.faixa = format!("Não foi possível ler {nome}: {erro}"),
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Recebe o resultado da leitura, quando ele chega, e abre a tela. Chamado pelo tique da janela.
pub fn tique(app: &Janela, e: &mut Estado) {
    let Some((nome, recebimento)) = e.ifc.leitura.as_ref() else {
        return;
    };
    let resultado = match recebimento.try_recv() {
        Ok(resultado) => resultado,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err(format!("A leitura de {nome} foi interrompida.")),
    };
    let nome = nome.clone();
    e.ifc.leitura = None;
    match resultado {
        Ok(conversao) => {
            let niveis = conversao
                .niveis
                .iter()
                .map(|(id, n)| (*id, n.nome.clone(), true))
                .collect();
            e.ifc.tela = Some(TelaIfc {
                nome,
                conversao,
                niveis,
                mensagem: String::new(),
            });
        }
        Err(mensagem) => e.faixa = mensagem,
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Liga ou desliga um nível da tela (o índice é o da lista de níveis do arquivo).
pub fn alternar_nivel(app: &Janela, e: &mut Estado, indice: usize) {
    if let Some(tela) = e.ifc.tela.as_mut()
        && let Some(nivel) = tela.niveis.get_mut(indice)
    {
        nivel.2 = !nivel.2;
    }
    espelhar(app, e);
}

/// Aplica a conversão, só com os níveis marcados, ao projeto (numa transação). Se o projeto
/// recusa, a tela continua aberta com a mensagem.
pub fn confirmar(app: &Janela, e: &mut Estado) {
    let Some(tela) = e.ifc.tela.as_ref() else {
        return;
    };
    let escolhidos: Vec<Id<Nivel>> = tela
        .niveis
        .iter()
        .filter(|(_, _, marcado)| *marcado)
        .map(|(id, _, _)| *id)
        .collect();
    let nome = tela.nome.clone();
    let filtrada = tela.conversao.so_niveis(&escolhidos);
    match e.projeto.sessao.aplicar_ifc(&filtrada, true, &nome) {
        Ok(_) => {
            e.ifc.tela = None;
            e.faixa = format!("Importado: {nome}");
        }
        Err(erro) => {
            if let Some(tela) = e.ifc.tela.as_mut() {
                tela.mensagem = format!("Não foi possível importar {nome}: {erro}");
            }
        }
    }
    espelhar(app, e);
    redesenhar(app, e);
}

/// Fecha a tela (ou cancela a leitura) sem pôr nada no projeto.
pub fn cancelar(app: &Janela, e: &mut Estado) {
    e.ifc.leitura = None;
    e.ifc.tela = None;
    espelhar(app, e);
    redesenhar(app, e);
}

/// Manda o estado da importação de IFC para a tela.
fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<IfcUi>();
    if let Some((nome, _)) = e.ifc.leitura.as_ref() {
        ui.set_aberta(true);
        ui.set_lendo(true);
        ui.set_titulo(SharedString::from(format!("Lendo {nome}…")));
        ui.set_resumo(SharedString::default());
        ui.set_diferencas(SharedString::default());
        ui.set_avisos(SharedString::default());
        ui.set_niveis(ModelRc::new(VecModel::from(Vec::<NivelIfcUi>::new())));
        ui.set_pode_importar(false);
        ui.set_mensagem(SharedString::default());
        return;
    }
    let Some(tela) = e.ifc.tela.as_ref() else {
        ui.set_aberta(false);
        ui.set_lendo(false);
        return;
    };
    let escolhidos: Vec<Id<Nivel>> = tela
        .niveis
        .iter()
        .filter(|(_, _, marcado)| *marcado)
        .map(|(id, _, _)| *id)
        .collect();
    let filtrada = tela.conversao.so_niveis(&escolhidos);
    let comparacao = filtrada.comparar(e.projeto.sessao.projeto());
    let t = textos(&tela.nome, &filtrada, &comparacao);
    let linhas: Vec<NivelIfcUi> = tela
        .niveis
        .iter()
        .map(|(_, nome, marcado)| NivelIfcUi {
            nome: SharedString::from(nome.as_str()),
            marcado: *marcado,
        })
        .collect();
    ui.set_aberta(true);
    ui.set_lendo(false);
    ui.set_titulo(SharedString::from(t.titulo));
    ui.set_resumo(SharedString::from(t.resumo));
    ui.set_diferencas(SharedString::from(t.diferencas));
    ui.set_avisos(SharedString::from(t.avisos));
    ui.set_niveis(ModelRc::new(VecModel::from(linhas)));
    ui.set_pode_importar(t.pode_importar);
    let mensagem = if tela.mensagem.is_empty() {
        t.mensagem
    } else {
        tela.mensagem.clone()
    };
    ui.set_mensagem(SharedString::from(mensagem));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconhece_ifc_e_ifczip_sem_diferenciar_maiusculas() {
        assert!(e_ifc(Path::new("casa.ifc")));
        assert!(e_ifc(Path::new("CASA.IFCZIP")));
        assert!(!e_ifc(Path::new("projeto.axarq")));
        assert!(!e_ifc(Path::new("sem_extensao")));
    }

    #[test]
    fn lista_por_tipo_diz_nenhum_quando_vazia() {
        let mut vazia = std::collections::BTreeMap::new();
        assert_eq!(lista_por_tipo(&vazia), "nenhum");
        vazia.insert(TipoObjeto::Parede, 3);
        vazia.insert(TipoObjeto::Comodo, 0);
        assert_eq!(lista_por_tipo(&vazia), "3 paredes");
    }
}
