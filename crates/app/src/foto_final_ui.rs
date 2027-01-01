//! A tela da foto final: o diálogo (tipo, qualidade, tamanho e proporção), a conta do pedido, a faixa de
//! andamento e o fim. A conta do pedido ([`montar_pedido`]), as mensagens e a regra do andamento com
//! "Cancelando…" são funções puras, com teste. [`ligar`] liga os callbacks do global `FotoFinal` (em
//! `foto_final.slint`); [`iniciar`] roda a foto numa thread própria; [`encerrar`] é chamado ao fechar
//! o programa. A foto 360° (o tipo, o plano e o destino do JPG) fica em `foto_final_ui/panorama.rs`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use editor::foto_360::SemPonto;
use editor::prancha::saida::SistemaDeAbrir;
use editor::sessao::Sessao;
use modelo::{Comodo, Id, Projecao};
use render_cena::{OpcoesDaFoto, Saida};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use vista3d::{CameraVista, CenaVista, OpcoesRealista, ReferenciaObjeto};

use crate::acervo_tela;
use crate::arquivo_ui::Ctx;
use crate::foto_final::pagina::{self, Pagina};
use crate::foto_final::processo::{self, Andamento, Falha, FotoPronta, PedidoDaFoto};
use crate::imagem_ui::{self, GuardaDeOcupada};
use crate::projeto_aberto::ProjetoAberto;
use crate::{Estado, FotoFinal, Janela};

mod panorama;

use panorama::{
    ALTURA_360, LARGURA_360, NOME_SUGERIDO_360, Plano360, Tipo, destino_360,
    nome_trocado_que_existe, plano_para_a_tela,
};

/// O aviso quando a vista não está em perspectiva: a foto só sai em perspectiva.
pub const AVISO_PARALELA: &str =
    "A foto final usa a vista em perspectiva. Troque a projeção e abra de novo.";
/// O nome do arquivo sugerido no "Salvar como" (o mesmo padrão do "imagem.png").
pub const NOME_SUGERIDO: &str = "foto-final.png";
/// O que aparece quando a thread da foto cai por um pânico.
const FALHA_DO_PROGRAMA: &str = "A foto final parou por um erro do programa. Tente de novo.";
/// Quanto o fechamento do programa espera uma foto que ainda anda.
const ESPERA_AO_FECHAR: Duration = Duration::from_secs(1);

/// O que a foto guarda enquanto existe: uma por vez, o pedido de cancelar e a thread que a roda. Guarda
/// também os cômodos da foto 360° mostrados no diálogo e o escolhido (pelo id, nunca pelo texto).
#[derive(Default)]
pub struct EstadoDaFoto {
    pub ocupada: Arc<AtomicBool>,
    pub cancelar: Arc<AtomicBool>,
    /// A thread da foto. O fechamento do programa a espera até [`ESPERA_AO_FECHAR`].
    pub thread: Option<JoinHandle<()>>,
    /// Sai (desconectado) quando a thread da foto acaba: é o que permite esperar com prazo.
    pub terminou: Option<Receiver<()>>,
    /// Os cômodos na ordem da lista da tela (a posição é o índice que a tela manda).
    pub comodos_360: Vec<Id<Comodo>>,
    /// O cômodo escolhido para a foto 360°, se houver.
    pub escolhido_360: Option<Id<Comodo>>,
    /// O `.html` da última foto 360° gravada; o botão "Abrir no navegador" abre ele.
    pub pagina: Arc<Mutex<Option<PathBuf>>>,
}

/// A qualidade da foto: quantas amostras por pixel o programa faz. A Padrão vem marcada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Qualidade {
    /// Mais rápida, para conferir.
    Rapida,
    #[default]
    Padrao,
    /// Para impressão e luz difícil.
    Alta,
}

impl Qualidade {
    pub fn amostras(self) -> u32 {
        match self {
            Self::Rapida => 32,
            Self::Padrao => 128,
            Self::Alta => 512,
        }
    }

    /// Pela posição do botão (0 Rápida, 1 Padrão, 2 Alta). Qualquer outro número dá a Padrão.
    pub fn do_indice(indice: i32) -> Self {
        match indice {
            0 => Self::Rapida,
            2 => Self::Alta,
            _ => Self::Padrao,
        }
    }

    /// A posição do botão, o inverso de [`Qualidade::do_indice`].
    pub fn indice(self) -> i32 {
        match self {
            Self::Rapida => 0,
            Self::Padrao => 1,
            Self::Alta => 2,
        }
    }
}

/// As escolhas do diálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Escolhas {
    pub qualidade: Qualidade,
    /// O índice de "Exportar imagem": 0 HD, 1 Full HD, 2 QHD, 3 4K. Na foto 360°, não vale.
    pub tamanho: i32,
    pub proporcao: bool,
    /// A foto final ou a 360°.
    pub tipo: Tipo,
    /// O cômodo da foto 360° (pelo id); `None` na foto final.
    pub comodo: Option<Id<Comodo>>,
}

/// Por que a foto não pode começar com as escolhas dadas. Cada um reabre o diálogo com a explicação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    SemPrograma,
    Paralela,
}

/// Tudo o que [`montar_pedido`] precisa, já copiado do estado.
pub struct Entrada {
    pub cena: CenaVista,
    pub camera: CameraVista,
    pub realista: OpcoesRealista,
    pub sem_sombra: Vec<ReferenciaObjeto>,
    /// O que só a câmera e os reflexos veem (o piso e o teto da foto 360°); vazio na foto final.
    pub so_para_a_camera: Vec<ReferenciaObjeto>,
    pub escolhas: Escolhas,
    /// O tamanho da vista na janela, em px (a proporção da vista depende dele).
    pub vista: (u32, u32),
    pub destino: PathBuf,
    /// O programa de render instalado; `None` se não há.
    pub programa: Option<PathBuf>,
    /// O título da página da foto 360° (o nome do projeto sem a extensão); vazio se não tem nome.
    pub titulo: String,
}

/// A porcentagem da faixa: a parte inteira, de 0 a 100. Um pouco de folga no ponto flutuante, para que
/// 0,42 dê 42 e não 41.
pub fn porcentagem(fracao: f32) -> u32 {
    if !fracao.is_finite() {
        return 0;
    }
    (fracao.clamp(0.0, 1.0) * 100.0 + 1e-3).floor() as u32
}

/// Quanto falta, pelo que já andou. `decorrido` conta desde o primeiro andamento do render e `fracao` é o
/// que já foi feito (de 0 a 1). Antes de 5% e de 10 s, não há estimativa.
pub fn texto_do_tempo(decorrido: Duration, fracao: f32) -> String {
    const MINIMO_DA_FRACAO: f32 = 0.05;
    const MINIMO_DO_TEMPO: Duration = Duration::from_secs(10);
    if !fracao.is_finite() || fracao < MINIMO_DA_FRACAO || decorrido < MINIMO_DO_TEMPO {
        return "calculando o tempo".to_owned();
    }
    let fracao = f64::from(fracao.min(1.0));
    let falta = decorrido.as_secs_f64() * (1.0 - fracao) / fracao;
    if falta <= 60.0 {
        return "falta menos de 1 min".to_owned();
    }
    let minutos = (falta / 60.0).ceil() as u64;
    if minutos < 60 {
        return format!("faltam cerca de {minutos} min");
    }
    let (horas, resto) = (minutos / 60, minutos % 60);
    if resto == 0 {
        format!("faltam cerca de {horas} h")
    } else {
        format!("faltam cerca de {horas} h {resto} min")
    }
}

/// A duração do fim: "45 s", "2 min 10 s".
pub fn texto_da_duracao(duracao: Duration) -> String {
    let segundos = duracao.as_secs();
    if segundos < 60 {
        format!("{segundos} s")
    } else {
        format!("{} min {} s", segundos / 60, segundos % 60)
    }
}

/// A faixa enquanto o render anda: "Foto final 1920 × 1080: 42%, faltam cerca de 3 min" (ou "Foto 360° 4096 × 2048: …").
pub fn texto_da_faixa(
    tipo: Tipo,
    largura: u32,
    altura: u32,
    decorrido: Duration,
    fracao: f32,
) -> String {
    format!(
        "{} {largura} × {altura}: {}%, {}",
        tipo.nome(),
        porcentagem(fracao),
        texto_do_tempo(decorrido, fracao)
    )
}

/// O texto do fim, com o caminho gravado: "Foto final gravada em …/foto.png (1920 × 1080, 2 min 10 s)".
pub fn texto_do_fim(
    tipo: Tipo,
    caminho: &Path,
    largura: u32,
    altura: u32,
    duracao: Duration,
) -> String {
    format!(
        "{} gravada em {} ({largura} × {altura}, {}).",
        tipo.nome(),
        caminho.display(),
        texto_da_duracao(duracao)
    )
}

/// O título da página da foto 360°: o nome do projeto sem a extensão (o do arquivo aberto, ou o do projeto sem
/// arquivo). "Sem título" vira vazio, e a página mostra "Foto 360°".
fn titulo_do_projeto(projeto: &ProjetoAberto) -> String {
    titulo_de(projeto.caminho(), &projeto.sessao.projeto().meta().nome)
}

/// A regra do título: o nome do arquivo sem a extensão, ou o nome dado quando não há arquivo; "Sem título" vira vazio.
fn titulo_de(caminho: Option<&Path>, nome: &str) -> String {
    let titulo = match caminho {
        Some(caminho) => crate::arquivo_ui::nome_do_projeto_novo(caminho),
        None => nome.to_owned(),
    };
    if titulo == "Sem título" {
        String::new()
    } else {
        titulo
    }
}

/// O texto do fim da foto 360° com a página gravada: os dois arquivos, cada um pelo nome real.
fn texto_da_pagina_gravada(
    caminho: &Path,
    html: &Path,
    largura: u32,
    altura: u32,
    duracao: Duration,
) -> String {
    let pasta = caminho
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    format!(
        "Foto 360° pronta em {} ({largura} × {altura}, {}). Foram gravados dois arquivos: o {}, para Google Fotos e Facebook, e o {}, para o cliente abrir no celular.",
        pasta.display(),
        texto_da_duracao(duracao),
        nome_do_arquivo(caminho),
        nome_do_arquivo(html),
    )
}

fn nome_do_arquivo(caminho: &Path) -> String {
    caminho.file_name().map_or_else(
        || caminho.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn em_perspectiva(projecao: Projecao) -> bool {
    matches!(projecao, Projecao::Perspectiva { .. })
}

fn vista_da_janela(app: &Janela) -> (u32, u32) {
    (
        app.get_vista_largura().max(0) as u32,
        app.get_vista_altura().max(0) as u32,
    )
}

/// A frase de que o tempo depende da máquina. Sai uma vez só: no resumo da foto e no da 360°.
const FRASE_DO_TEMPO: &str = "Calculada no processador. O tempo depende do computador e da cena.";

/// O resumo do diálogo: o tamanho em px e a frase de que o tempo depende da máquina.
pub fn resumo_da_foto(largura: u32, altura: u32) -> String {
    format!("{largura} × {altura} px. {FRASE_DO_TEMPO}")
}

/// Monta o pedido da foto. Na foto final: as amostras da qualidade, o tamanho de "Exportar imagem", a limpeza
/// ligada, a semente 1, a exposição do Realista como está, os objetos sem sombra, e a vista em paralela e a
/// falta do programa são recusadas, com o motivo. Na foto 360°: 4096 × 2048, `panorama`, o que só a câmera vê
/// da entrada, e a paralela é aceita (a projeção da foto 360° não conta).
pub fn montar_pedido(entrada: Entrada) -> Result<PedidoDaFoto, Motivo> {
    let em_360 = entrada.escolhas.tipo == Tipo::Foto360;
    if !em_360 && !em_perspectiva(entrada.camera.projecao) {
        return Err(Motivo::Paralela);
    }
    let programa = entrada.programa.ok_or(Motivo::SemPrograma)?;
    let (largura, altura, so_para_a_camera, panorama) = if em_360 {
        (LARGURA_360, ALTURA_360, entrada.so_para_a_camera, true)
    } else {
        let (largura, altura) = imagem_ui::tamanho_escolhido(
            entrada.escolhas.tamanho,
            entrada.escolhas.proporcao,
            entrada.vista,
        );
        (largura, altura, Vec::new(), false)
    };
    let pagina = if em_360 { Some(entrada.titulo) } else { None };
    Ok(PedidoDaFoto {
        cena: entrada.cena,
        opcoes: OpcoesDaFoto {
            nome: "foto".to_owned(),
            saida: Saida {
                largura,
                altura,
                amostras: entrada.escolhas.qualidade.amostras(),
                semente: 1,
                limpar_ruido: true,
            },
            camera: entrada.camera,
            realista: entrada.realista,
            sem_sombra: entrada.sem_sombra,
            so_para_a_camera,
            panorama,
        },
        destino: entrada.destino,
        threads: processo::threads_padrao(),
        programa,
        pagina,
    })
}

/// O texto da faixa para cada andamento. `inicio` guarda quando o primeiro `Renderizando` chegou.
pub fn texto_do_andamento(
    tipo: Tipo,
    andamento: Andamento,
    largura: u32,
    altura: u32,
    inicio: &mut Option<Instant>,
) -> (String, f32) {
    match andamento {
        Andamento::Preparando => (
            match tipo {
                Tipo::Foto => "Preparando a foto final…",
                Tipo::Foto360 => "Preparando a foto 360°…",
            }
            .to_owned(),
            0.0,
        ),
        Andamento::Renderizando(fracao) => {
            let comeco = *inicio.get_or_insert_with(Instant::now);
            (
                texto_da_faixa(tipo, largura, altura, comeco.elapsed(), fracao),
                fracao,
            )
        }
        Andamento::Limpando => ("Limpando o ruído…".to_owned(), 1.0),
        Andamento::Gravando => ("Gravando…".to_owned(), 1.0),
    }
}

/// O texto do fim: o caminho, os avisos da exportação, o aviso do céu (se ele ainda carregava), os blocos
/// suspeitos e o crédito CC BY.
pub fn texto_do_resultado(
    tipo: Tipo,
    resultado: Result<FotoPronta, Falha>,
    largura: u32,
    altura: u32,
    suspeitos: Option<&str>,
    credito: Option<&'static str>,
    aviso_do_ceu: Option<&str>,
) -> String {
    match resultado {
        Ok(foto) => {
            let mut texto = match &foto.pagina {
                Pagina::Gravada(html) => {
                    texto_da_pagina_gravada(&foto.caminho, html, largura, altura, foto.duracao)
                }
                Pagina::Falhou { antiga } => {
                    let mut frase = format!(
                        "{} A foto foi gravada, mas o arquivo .html não pôde ser criado.",
                        texto_do_fim(tipo, &foto.caminho, largura, altura, foto.duracao)
                    );
                    if *antiga {
                        frase.push_str(" O .html que está na pasta é da foto anterior.");
                    }
                    frase
                }
                Pagina::Nenhuma => texto_do_fim(tipo, &foto.caminho, largura, altura, foto.duracao),
            };
            acrescentar_avisos(&mut texto, &foto.avisos, aviso_do_ceu, suspeitos);
            acervo_tela::com_aviso_de_credito(texto, credito)
        }
        // A foto ficou guardada: a mensagem diz onde, e leva os mesmos avisos e o crédito do sucesso.
        Err(Falha::Guardada { caminho, avisos }) => {
            let mut texto = Falha::Guardada {
                caminho,
                avisos: Vec::new(),
            }
            .to_string();
            acrescentar_avisos(&mut texto, &avisos, aviso_do_ceu, suspeitos);
            acervo_tela::com_aviso_de_credito(texto, credito)
        }
        Err(Falha::Cancelada) => format!("{} cancelada.", tipo.nome()),
        Err(falha) => falha.to_string(),
    }
}

/// Acrescenta os avisos ao texto, cada um como frase: maiúscula e ponto. O do céu já vem pronto.
fn acrescentar_avisos(
    texto: &mut String,
    avisos: &[String],
    aviso_do_ceu: Option<&str>,
    suspeitos: Option<&str>,
) {
    let mut frases: Vec<String> = avisos.iter().map(|a| frase(a)).collect();
    frases.extend(aviso_do_ceu.map(str::to_owned));
    frases.extend(suspeitos.map(frase));
    for aviso in frases {
        texto.push(' ');
        texto.push_str(&aviso);
    }
}

/// Põe o andamento na faixa, a menos que o cancelamento já tenha sido pedido: aí "Cancelando…" fica
/// até o fim (um andamento atrasado não apaga o aviso).
pub fn andamento_na_faixa(app: &Janela, texto: String, fracao: f32) {
    let g = app.global::<FotoFinal>();
    if g.get_cancelando() {
        return;
    }
    g.set_faixa(texto.into());
    g.set_andamento(fracao);
}

/// Pede o cancelamento: a foto para, e a faixa diz "Cancelando…" na hora.
pub fn pedir_cancelamento(app: &Janela, foto: &EstadoDaFoto) {
    foto.cancelar.store(true, Ordering::Relaxed);
    let g = app.global::<FotoFinal>();
    g.set_cancelando(true);
    g.set_faixa("Cancelando…".into());
}

/// Ao fechar o programa: pede o cancelamento e espera a foto que ainda anda, no máximo
/// [`ESPERA_AO_FECHAR`]. O que não acaba a tempo é solto: o `--sair-com-o-pai` cuida do processo.
pub fn encerrar(foto: &mut EstadoDaFoto) {
    foto.cancelar.store(true, Ordering::Relaxed);
    if let Some(terminou) = foto.terminou.take() {
        let _ = terminou.recv_timeout(ESPERA_AO_FECHAR);
    }
    if let Some(thread) = foto.thread.take().filter(JoinHandle::is_finished) {
        let _ = thread.join();
    }
}

/// O resumo do diálogo para o tipo: a foto final com o tamanho de "Exportar imagem"; a 360° só a frase do
/// tempo, porque o tamanho 4096 × 2048 já aparece na linha "Tamanho".
fn atualizar_resumo(app: &Janela, tipo: Tipo, tamanho: i32, proporcao: bool) {
    let resumo = match tipo {
        Tipo::Foto => {
            let (largura, altura) =
                imagem_ui::tamanho_escolhido(tamanho, proporcao, vista_da_janela(app));
            resumo_da_foto(largura, altura)
        }
        Tipo::Foto360 => FRASE_DO_TEMPO.to_string(),
    };
    app.global::<FotoFinal>().set_resumo(resumo.into());
}

/// Reabre o diálogo com as escolhas de antes (o tipo inclusive) e a explicação do motivo.
fn reabrir_com(app: &Janela, motivo: Motivo, escolhas: Escolhas) {
    let g = app.global::<FotoFinal>();
    g.set_tipo(escolhas.tipo.indice());
    g.set_qualidade(escolhas.qualidade.indice());
    g.set_tamanho(escolhas.tamanho);
    g.set_proporcao_vista(escolhas.proporcao);
    atualizar_resumo(app, escolhas.tipo, escolhas.tamanho, escolhas.proporcao);
    match motivo {
        Motivo::SemPrograma => g.set_sem_programa(true),
        Motivo::Paralela => g.set_aviso_paralela(AVISO_PARALELA.into()),
    }
    g.set_dialogo(true);
}

/// Diz à tela se o programa de render (`cycles/axiordos-render.exe`) está instalado. A tela usa isso
/// para esconder o que depende dele (o diálogo e os créditos da foto final na tela Sobre).
fn atualizar_sem_programa(app: &Janela) {
    app.global::<FotoFinal>()
        .set_sem_programa(processo::localizar().is_none());
}

/// Reabre o diálogo em foto 360° quando não há ponto de vista: a frase do motivo vem do plano da sessão.
fn reabrir_360(app: &Janela, e: &mut Estado, escolhas: Escolhas) {
    let g = app.global::<FotoFinal>();
    g.set_tipo(Tipo::Foto360.indice());
    g.set_qualidade(escolhas.qualidade.indice());
    g.set_tamanho(escolhas.tamanho);
    g.set_proporcao_vista(escolhas.proporcao);
    mostrar_plano(app, e, escolhas.comodo);
    atualizar_resumo(app, Tipo::Foto360, escolhas.tamanho, escolhas.proporcao);
    g.set_dialogo(true);
}

/// Mostra o plano da foto 360° no diálogo: os cômodos (pelo rótulo, na ordem de `ids`), o cômodo do ponto e a
/// frase ou o motivo. Guarda os ids e o escolhido no estado, para a troca de cômodo. Copia a cena da obra, por isso só
/// roda ao escolher a 360° ou trocar de cômodo.
fn mostrar_plano(app: &Janela, e: &mut Estado, escolhido: Option<Id<Comodo>>) {
    let plano = e.projeto.sessao.planejar_foto_360(escolhido);
    let tela: Plano360 = plano_para_a_tela(&plano);
    let g = app.global::<FotoFinal>();
    let rotulos: Vec<SharedString> = tela
        .rotulos
        .iter()
        .map(|rotulo| SharedString::from(rotulo.as_str()))
        .collect();
    g.set_comodos(ModelRc::new(VecModel::from(rotulos)));
    g.set_comodo(tela.indice);
    g.set_ponto_360(tela.ponto.as_str().into());
    g.set_impedimento_360(tela.impedimento.as_str().into());
    e.foto.comodos_360 = tela.ids;
    e.foto.escolhido_360 = escolhido;
}

/// O id do cômodo na posição `indice` da lista da tela; fora da lista (ou negativo), nenhum.
pub fn comodo_na_posicao(ids: &[Id<Comodo>], indice: i32) -> Option<Id<Comodo>> {
    usize::try_from(indice)
        .ok()
        .and_then(|posicao| ids.get(posicao).copied())
}

/// O "tipo" escolhido no diálogo: a foto final volta ao resumo de antes; a 360° mostra o plano do cômodo
/// guardado (na primeira vez, o do ponto da câmera).
fn trocar_tipo(app: &Janela, e: &mut Estado, tipo: Tipo) {
    let g = app.global::<FotoFinal>();
    g.set_tipo(tipo.indice());
    if tipo == Tipo::Foto360 {
        let escolhido = e.foto.escolhido_360;
        mostrar_plano(app, e, escolhido);
    }
    atualizar_resumo(app, tipo, g.get_tamanho(), g.get_proporcao_vista());
}

/// A troca de cômodo da foto 360°: o id da posição `indice` (fora da lista, nada). Vai pelo plano do cômodo (o
/// olho, se ele já está nele; senão, o meio).
fn trocar_comodo(app: &Janela, e: &mut Estado, indice: i32) {
    if let Some(id) = comodo_na_posicao(&e.foto.comodos_360, indice) {
        mostrar_plano(app, e, Some(id));
    }
}

fn abrir(app: &Janela, e: &mut Estado) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    // Sem planejar a foto 360° aqui: ela copia a cena, e só se faz ao escolher o tipo.
    let camera = e.projeto.sessao.camera_vista();
    e.foto.escolhido_360 = None;
    e.foto.comodos_360.clear();
    let g = app.global::<FotoFinal>();
    g.set_tipo(Tipo::Foto.indice());
    g.set_comodos(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
    g.set_comodo(0);
    g.set_ponto_360("".into());
    g.set_impedimento_360("".into());
    g.set_qualidade(Qualidade::Padrao.indice());
    g.set_tamanho(1);
    g.set_proporcao_vista(false);
    atualizar_sem_programa(app);
    g.set_aviso_paralela(if em_perspectiva(camera.projecao) {
        "".into()
    } else {
        AVISO_PARALELA.into()
    });
    atualizar_resumo(app, Tipo::Foto, 1, false);
    g.set_dialogo(true);
}

/// O destino da foto: o que a pessoa escolheu, com `.png` (o mesmo caminho da exportação de imagem).
pub fn destino_da_foto(escolhido: &Path) -> PathBuf {
    imagem_ui::caminho_da_imagem(escolhido)
}

/// A entrada da foto a partir da sessão. Na foto final, a cena e a câmera são as da vista. Na foto 360°, são as
/// de `preparar_foto_360` (o piso e o teto automáticos, a câmera do ponto, e o que só a câmera vê). Sem ponto, o
/// motivo. Devolve também os blocos suspeitos, que o fim da foto mostra.
pub fn entrada_da_foto(
    sessao: &mut Sessao,
    realista: &OpcoesRealista,
    escolhas: Escolhas,
    vista: (u32, u32),
    destino: PathBuf,
    programa: Option<PathBuf>,
) -> Result<(Entrada, Option<String>), SemPonto> {
    let (cena, camera, so_para_a_camera, suspeitos) = match escolhas.tipo {
        Tipo::Foto => {
            let camera = sessao.camera_vista();
            let cena_base = sessao.cena();
            let (cena, suspeitos) = sessao.preparar_cena_para_exportacao(&cena_base);
            (cena, camera, Vec::new(), suspeitos)
        }
        Tipo::Foto360 => {
            let foto = sessao.preparar_foto_360(escolhas.comodo)?;
            (
                foto.cena,
                foto.camera,
                foto.so_para_a_camera,
                foto.suspeitos,
            )
        }
    };
    let entrada = Entrada {
        cena,
        camera,
        realista: realista.clone(),
        sem_sombra: sessao.blocos_que_nao_fazem_sombra(),
        so_para_a_camera,
        escolhas,
        vista,
        destino,
        programa,
        titulo: String::new(),
    };
    Ok((entrada, suspeitos))
}

/// Roda `trabalho` numa thread própria e entrega o texto final com `entregar`. `ocupada` volta a falso antes
/// da entrega, também quando o trabalho cai (pânico): a mesma guarda da exportação de imagem. Devolve a thread
/// e o canal que sai quando ela acaba (é o que deixa o fechamento esperar com prazo).
fn lancar(
    ocupada: Arc<AtomicBool>,
    trabalho: impl FnOnce() -> String + Send + 'static,
    entregar: impl FnOnce(String) + Send + 'static,
) -> std::io::Result<(JoinHandle<()>, Receiver<()>)> {
    let (terminou_tx, terminou_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("foto-final".into())
        .spawn(move || {
            // Sai por último: avisa quem espera que a thread acabou.
            let _terminou = terminou_tx;
            // Zera `ocupada` por qualquer caminho, inclusive o pânico.
            let _guarda = GuardaDeOcupada(&ocupada);
            let texto = std::panic::catch_unwind(std::panic::AssertUnwindSafe(trabalho))
                .unwrap_or_else(|_| FALHA_DO_PROGRAMA.to_owned());
            // Antes da entrega: quem clicar logo depois já pode abrir a foto de novo.
            ocupada.store(false, Ordering::Relaxed);
            entregar(texto);
        })?;
    Ok((thread, terminou_rx))
}

/// O aviso de que o céu ainda carregava: a foto usa o céu anterior, como na exportação de imagem.
pub fn aviso_para_o_ceu(carregando: bool) -> Option<&'static str> {
    carregando.then_some(imagem_ui::AVISO_DO_CEU_CARREGANDO)
}

/// Acrescenta o aviso do céu como frase separada. Vale para qualquer andamento, então o aviso não some
/// quando a faixa troca para "Preparando…" ou para o andamento do render.
pub fn com_aviso(texto: String, aviso: Option<&str>) -> String {
    match aviso {
        Some(aviso) => {
            // O texto ganha um ponto antes do aviso, se ainda não termina a frase.
            let texto = if texto.ends_with(['.', '…', '!', '?']) {
                texto
            } else {
                format!("{texto}.")
            };
            format!("{texto} {aviso}")
        }
        None => texto,
    }
}

/// Uma frase só: maiúscula no começo e ponto no fim (os avisos do programa chegam sem pontuação).
pub fn frase(texto: &str) -> String {
    let texto = texto.trim();
    let mut letras = texto.chars();
    let mut frase = match letras.next() {
        Some(primeira) => primeira.to_uppercase().chain(letras).collect::<String>(),
        None => return String::new(),
    };
    if !frase.ends_with(['.', '!', '?', '…']) {
        frase.push('.');
    }
    frase
}

/// Depois de "Limpando" o render já terminou: um andamento atrasado do render não volta para a faixa.
/// Devolve se o andamento deve ir para a tela, e marca a limpeza quando ela começa.
pub fn andamento_visivel(andamento: &Andamento, limpando: &mut bool) -> bool {
    match andamento {
        Andamento::Limpando | Andamento::Gravando => {
            *limpando = true;
            true
        }
        Andamento::Renderizando(_) => !*limpando,
        Andamento::Preparando => true,
    }
}

/// As escolhas do diálogo, com o cômodo da foto 360° já lido do estado no momento da confirmação: o "Salvar como"
/// deixa a janela principal clicável, e o cômodo não pode mudar no meio do caminho. Na foto final, não há cômodo.
pub fn escolhas_da_confirmacao(
    tipo: Tipo,
    qualidade: Qualidade,
    tamanho: i32,
    proporcao: bool,
    escolhido_360: Option<Id<Comodo>>,
) -> Escolhas {
    let comodo = match tipo {
        Tipo::Foto => None,
        Tipo::Foto360 => escolhido_360,
    };
    Escolhas {
        qualidade,
        tamanho,
        proporcao,
        tipo,
        comodo,
    }
}

/// Começa a foto: copia a cena e a câmera (ou, na 360°, prepara o ponto), monta o pedido e roda `tirar_foto`
/// numa thread. Se não pode começar (paralela, sem programa, sem ponto na 360°), reabre o diálogo com a
/// explicação. Na 360°, recusa o nome trocado que já existe em outro arquivo (com a faixa dizendo isso), antes
/// de preparar a cena.
fn iniciar(app: &Janela, e: &mut Estado, escolhido: PathBuf, escolhas: Escolhas) {
    if e.foto.ocupada.load(Ordering::Relaxed) {
        return;
    }
    // A página da foto anterior não fica ao lado da mensagem nova.
    limpar_pagina(app, &e.foto);
    let tipo = escolhas.tipo;
    let destino = match tipo {
        Tipo::Foto => destino_da_foto(&escolhido),
        Tipo::Foto360 => destino_360(&escolhido),
    };
    // Antes de preparar a cena e de ligar `ocupada`: o nome trocado que já existe não sai por cima de outro arquivo.
    if tipo == Tipo::Foto360 && nome_trocado_que_existe(&escolhido, &destino) {
        app.global::<FotoFinal>().set_faixa(
            format!(
                "Já existe um arquivo em «{}»: escolha outro nome.",
                destino.display()
            )
            .into(),
        );
        return;
    }
    // Antes de preparar a cena e de ligar `ocupada`: com o .html que não é desta foto, não sai por cima. O
    // "Salvar como" só confirmou o .jpg.
    if tipo == Tipo::Foto360 && pagina::pagina_bloqueada(&destino) {
        app.global::<FotoFinal>().set_faixa(
            format!(
                "Já existe um arquivo em «{}»: escolha outro nome.",
                pagina::caminho_da_pagina(&destino).display()
            )
            .into(),
        );
        return;
    }
    let vista = vista_da_janela(app);
    let (largura, altura) = match tipo {
        Tipo::Foto => imagem_ui::tamanho_escolhido(escolhas.tamanho, escolhas.proporcao, vista),
        Tipo::Foto360 => (LARGURA_360, ALTURA_360),
    };
    let credito = acervo_tela::aviso_de_credito_na_exportacao(e.projeto.sessao.projeto());
    let aviso_do_ceu = aviso_para_o_ceu(crate::ceu_ui::carregando(e));
    let titulo = titulo_do_projeto(&e.projeto);
    let (mut entrada, suspeitos) = match entrada_da_foto(
        &mut e.projeto.sessao,
        &e.realista,
        escolhas,
        vista,
        destino,
        processo::localizar(),
    ) {
        Ok(preparada) => preparada,
        Err(_) => {
            reabrir_360(app, e, escolhas);
            return;
        }
    };
    entrada.titulo = titulo;
    let pedido = match montar_pedido(entrada) {
        Ok(pedido) => pedido,
        Err(motivo) => {
            reabrir_com(app, motivo, escolhas);
            return;
        }
    };
    e.foto.cancelar.store(false, Ordering::Relaxed);
    e.foto.ocupada.store(true, Ordering::Relaxed);
    let g = app.global::<FotoFinal>();
    g.set_ocupada(true);
    g.set_exportando(true);
    g.set_cancelando(false);
    g.set_andamento(0.0);
    let inicio = format!("{} {largura} × {altura}: calculando o tempo", tipo.nome());
    g.set_faixa(com_aviso(inicio, aviso_do_ceu).into());
    let ocupada = Arc::clone(&e.foto.ocupada);
    let cancelar = Arc::clone(&e.foto.cancelar);
    let janela = app.as_weak();
    let janela_da_entrega = janela.clone();
    let pagina_do_trabalho = Arc::clone(&e.foto.pagina);
    let pagina_da_entrega = Arc::clone(&e.foto.pagina);
    let trabalho = move || {
        let mut inicio_do_render = None;
        let mut limpando = false;
        let mut avisar = |andamento: Andamento| {
            if !andamento_visivel(&andamento, &mut limpando) {
                return;
            }
            let (texto, fracao) =
                texto_do_andamento(tipo, andamento, largura, altura, &mut inicio_do_render);
            let texto = com_aviso(texto, aviso_do_ceu);
            let _ =
                janela.upgrade_in_event_loop(move |app| andamento_na_faixa(&app, texto, fracao));
        };
        let resultado = processo::tirar_foto(pedido, &mut avisar, &cancelar);
        // Grava sempre o que a página deu (também `None`): a página da foto anterior não sobra.
        let guardada = pagina_da_foto(&resultado);
        *pagina_do_trabalho
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = guardada;
        texto_do_resultado(
            tipo,
            resultado,
            largura,
            altura,
            suspeitos.as_deref(),
            credito,
            aviso_do_ceu,
        )
    };
    let entregar = move |texto: String| {
        let _ = janela_da_entrega.upgrade_in_event_loop(move |app| {
            let g = app.global::<FotoFinal>();
            g.set_exportando(false);
            g.set_cancelando(false);
            g.set_ocupada(false);
            let com_pagina = pagina_da_entrega
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some();
            g.set_pagina_pronta(com_pagina);
            g.set_faixa(texto.into());
        });
    };
    match lancar(ocupada, trabalho, entregar) {
        Ok((thread, terminou)) => {
            e.foto.thread = Some(thread);
            e.foto.terminou = Some(terminou);
        }
        Err(erro) => {
            e.foto.ocupada.store(false, Ordering::Relaxed);
            g.set_ocupada(false);
            g.set_exportando(false);
            let nome = match tipo {
                Tipo::Foto => "foto final",
                Tipo::Foto360 => "foto 360°",
            };
            g.set_faixa(format!("Não foi possível iniciar a {nome}: {erro}").into());
        }
    }
}

/// Esquece a página da foto anterior: o botão "Abrir no navegador" deixa de apontar para ela.
fn esquecer_pagina(foto: &EstadoDaFoto) {
    *foto.pagina.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Zera a página e a faixa: o botão "Abrir no navegador" some e a mensagem velha sai com ele.
fn limpar_pagina(app: &Janela, foto: &EstadoDaFoto) {
    esquecer_pagina(foto);
    let g = app.global::<FotoFinal>();
    g.set_pagina_pronta(false);
    g.set_faixa("".into());
}

/// O caminho do `.html` que a foto 360° gravou, se ela gravou; `None` em todos os outros casos.
fn pagina_da_foto(resultado: &Result<FotoPronta, Falha>) -> Option<PathBuf> {
    match resultado {
        Ok(FotoPronta {
            pagina: Pagina::Gravada(html),
            ..
        }) => Some(html.clone()),
        _ => None,
    }
}

/// O clique em "Abrir no navegador": abre a página da última foto. Se não der, a faixa diz por quê.
fn abrir_pagina(app: &Janela, foto: &EstadoDaFoto) {
    let caminho = foto
        .pagina
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let Some(caminho) = caminho else {
        return;
    };
    if let Err(erro) = pagina::abrir_no_navegador(
        &caminho,
        SistemaDeAbrir::atual(),
        &crate::saida_disco::executar,
    ) {
        app.global::<FotoFinal>().set_faixa(erro.into());
    }
}

/// O "Salvar como" do sistema, sem travar a janela. Em compilação de teste, `AXIORDOS_TESTE_FOTO_SAIDA`
/// dá o caminho sem abrir o diálogo. Na foto 360°, o título, o nome sugerido e o filtro são os do JPG.
async fn escolher_destino(tipo: Tipo) -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && let Some(c) = std::env::var_os("AXIORDOS_TESTE_FOTO_SAIDA").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(c));
    }
    let (titulo, nome, filtro, extensoes) = match tipo {
        Tipo::Foto => ("Foto final", NOME_SUGERIDO, "Imagem PNG", &["png"][..]),
        Tipo::Foto360 => (
            "Foto 360°",
            NOME_SUGERIDO_360,
            "Imagem JPG",
            &["jpg", "jpeg"][..],
        ),
    };
    rfd::AsyncFileDialog::new()
        .set_title(titulo)
        .set_file_name(nome)
        .add_filter(filtro, extensoes)
        .save_file()
        .await
        .map(|a| a.path().to_path_buf())
}

/// Em compilação de depuração, `AXIORDOS_TESTE_FOTO` roda a foto sozinho ao abrir o programa:
/// `abrir` abre o diálogo; `tirar` confirma com a qualidade de `AXIORDOS_TESTE_FOTO_QUALIDADE` (0 a 2,
/// padrão 1) e o tamanho de `AXIORDOS_TESTE_FOTO_TAMANHO` (0 a 3, padrão 1); `cancelar` faz o mesmo e
/// pede o cancelamento 3 s depois da confirmação. O destino vem de `AXIORDOS_TESTE_FOTO_SAIDA`.
/// `AXIORDOS_TESTE_FOTO_TIPO` (0 Foto, 1 Foto 360°, padrão 0) chama `trocar-tipo` antes de confirmar.
fn agendar_teste_de_ponta_a_ponta(app: &Janela) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Ok(acao) = std::env::var("AXIORDOS_TESTE_FOTO") else {
        return;
    };
    let numero = |nome: &str, padrao: i32| {
        std::env::var(nome)
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(padrao)
    };
    let qualidade = numero("AXIORDOS_TESTE_FOTO_QUALIDADE", 1);
    let tamanho = numero("AXIORDOS_TESTE_FOTO_TAMANHO", 1);
    let tipo = numero("AXIORDOS_TESTE_FOTO_TIPO", 0);
    let janela = app.as_weak();
    slint::Timer::single_shot(Duration::from_millis(500), move || {
        let Some(app) = janela.upgrade() else {
            return;
        };
        let g = app.global::<FotoFinal>();
        match acao.as_str() {
            "abrir" => g.invoke_abrir(),
            "tirar" | "cancelar" => {
                g.invoke_abrir();
                g.invoke_trocar_tipo(tipo);
                g.invoke_confirmar(qualidade, tamanho, false);
                if acao == "cancelar" {
                    let janela = app.as_weak();
                    slint::Timer::single_shot(Duration::from_secs(3), move || {
                        if let Some(app) = janela.upgrade() {
                            app.global::<FotoFinal>().invoke_cancelar();
                        }
                    });
                }
            }
            _ => {}
        }
    });
}

/// Liga os callbacks do global `FotoFinal` ao estado do programa.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    atualizar_sem_programa(&app);
    let g = app.global::<FotoFinal>();
    {
        let ctx = ctx.clone();
        g.on_abrir(move || ctx.com_estado_e_janela(abrir));
    }
    {
        let ctx = ctx.clone();
        g.on_trocar_tipo(move |tipo| {
            ctx.com_estado_e_janela(|app, e| trocar_tipo(app, e, Tipo::do_indice(tipo)));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_trocar_comodo(move |indice| {
            ctx.com_estado_e_janela(|app, e| trocar_comodo(app, e, indice));
        });
    }
    {
        let ctx = ctx.clone();
        g.on_escolhas(move |_qualidade, tamanho, proporcao| {
            ctx.com_estado_e_janela(|app, _| {
                let tipo = Tipo::do_indice(app.global::<FotoFinal>().get_tipo());
                atualizar_resumo(app, tipo, tamanho, proporcao);
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_confirmar(move |qualidade, tamanho, proporcao| {
            if ctx.ocupado.replace(true) {
                return;
            }
            // O tipo vem do global (a tela não o escreve). O cômodo da 360° é lido do estado agora, antes do
            // "Salvar como": depois dele, a janela principal ainda é clicável.
            let tipo = ctx.app.upgrade().map_or(Tipo::Foto, |app| {
                let g = app.global::<FotoFinal>();
                let tipo = Tipo::do_indice(g.get_tipo());
                g.set_dialogo(false);
                tipo
            });
            let mut escolhido_360 = None;
            ctx.com_estado_e_janela(|_, e| escolhido_360 = e.foto.escolhido_360);
            let escolhas = escolhas_da_confirmacao(
                tipo,
                Qualidade::do_indice(qualidade),
                tamanho,
                proporcao,
                escolhido_360,
            );
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let destino = escolher_destino(tipo).await;
                ctx2.ocupado.set(false);
                if let Some(destino) = destino {
                    ctx2.com_estado_e_janela(|app, e| iniciar(app, e, destino, escolhas));
                }
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        g.on_fechar(move || {
            if let Some(app) = ctx.app.upgrade() {
                app.global::<FotoFinal>().set_dialogo(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        g.on_cancelar(move || ctx.com_estado_e_janela(|app, e| pedir_cancelamento(app, &e.foto)));
    }
    {
        let ctx = ctx.clone();
        g.on_abrir_pagina(move || ctx.com_estado_e_janela(|app, e| abrir_pagina(app, &e.foto)));
    }
    {
        let ctx = ctx.clone();
        g.on_dispensar(move || {
            ctx.com_estado_e_janela(|app, e| limpar_pagina(app, &e.foto));
        });
    }
    agendar_teste_de_ponta_a_ponta(&app);
}

#[cfg(test)]
mod testes;
#[cfg(test)]
mod testes_360;
