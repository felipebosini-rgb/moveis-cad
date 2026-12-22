//! O céu do modo Realista escolhido do acervo (PR 4). O projeto guarda só o id do céu e o giro
//! (`Meta::ceu_realista`); aqui se decide o que o Realista usa para esse pedido, se o HDR do acervo
//! está na memória, e se ele precisa ser lido.
//!
//! A leitura do HDR (o arquivo, o sha256 e a decodificação de um 2K, centenas de milissegundos) sai
//! da thread da interface: uma thread lê, e o tique da janela recebe o resultado pelo canal. Enquanto
//! lê, o Realista segue com o céu que tinha. Falha de leitura ou de decodificação vira o céu embutido e
//! um aviso (uma vez), nunca pânico.
//!
//! A decisão ([`passo`]), a escolha das opções, o rótulo e o giro são funções puras e testadas aqui. Só
//! [`ligar`], [`tique`], [`sincronizar`], [`espelhar`] e [`gravar`] falam com a janela e com o estado.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use acervo::{Acervos, Categoria, Papel};
use modelo::CeuDoProjeto;
use vista3d::realista::Ceu;
use vista3d::realista::hdr::{ImagemHdr, ler_hdr};

use crate::acervo_app;
use crate::acervo_tela::{Aba, itens_da_aba};
use crate::arquivo_ui::Ctx;
use crate::{Estado, Janela, indireta_ui, redesenhar};

/// O id do céu que o programa embute (o Quarry 1K, `polyhaven/quarry_01`). Escolhê-lo usa o HDR embutido,
/// sem ler o acervo nem decodificar nada.
pub const ID_DO_QUARRY: &str = "polyhaven/quarry_01";

/// De quanto em quanto tempo a janela pergunta se a leitura do céu terminou (e se a próxima pode começar).
pub const TIQUE: Duration = Duration::from_millis(100);

/// Quanto tempo um pedido de leitura espera antes de começar: percorrer o seletor não lê os céus do meio.
/// Conta a partir do último pedido.
pub const ATRASO_DA_LEITURA: Duration = Duration::from_millis(300);

/// O que a leitura entrega: o HDR decodificado, ou o motivo em português.
pub type Resultado = Result<ImagemHdr, String>;

/// Como o HDR do acervo é lido em segundo plano. Em produção é [`LeitorDaThread`]; nos testes, um leitor
/// falso que conta as leituras.
pub trait Leitor {
    /// Começa a ler `id` do acervo. O resultado chega pelo canal devolvido. `Err` quando a leitura nem
    /// começou (o motivo vai para a falha do céu).
    fn iniciar(&self, acervo: &Arc<Acervos>, id: &str) -> Result<Receiver<Resultado>, String>;
}

/// A leitura numa thread com nome: o arquivo, o sha256 e a decodificação saem da thread da interface.
pub struct LeitorDaThread;

impl Leitor for LeitorDaThread {
    fn iniciar(&self, acervo: &Arc<Acervos>, id: &str) -> Result<Receiver<Resultado>, String> {
        let (enviar, resposta) = mpsc::channel();
        let acervo = Arc::clone(acervo);
        let id = id.to_owned();
        std::thread::Builder::new()
            .name("ceu-do-acervo".into())
            .spawn(move || {
                let _ = enviar.send(ler_do_acervo(&acervo, &id));
            })
            .map(|_| resposta)
            .map_err(|erro| format!("a thread de leitura não abriu: {erro}"))
    }
}

/// Uma escolha do seletor: o céu calculado (`id` `None`), o embutido ou um céu do acervo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opcao {
    pub id: Option<String>,
    pub nome: String,
}

/// O nome do céu calculado no seletor.
pub const NOME_DO_CALCULADO: &str = "Calculado (sol)";
/// O nome do céu embutido no seletor.
pub const NOME_DO_QUARRY: &str = "Padrão (Quarry)";

/// As escolhas do seletor, na ordem da tela: o calculado, o embutido, e os céus do acervo pelo nome (sem
/// repetir o Quarry, que já aparece como embutido). Sem acervo ficam só as duas primeiras.
pub fn opcoes(acervo: Option<&Acervos>) -> Vec<Opcao> {
    let mut lista = vec![
        Opcao {
            id: None,
            nome: NOME_DO_CALCULADO.to_owned(),
        },
        Opcao {
            id: Some(ID_DO_QUARRY.to_owned()),
            nome: NOME_DO_QUARRY.to_owned(),
        },
    ];
    if let Some(acervo) = acervo {
        for item in itens_da_aba(acervo, Aba::Ceus, "") {
            if item.id != ID_DO_QUARRY {
                lista.push(Opcao {
                    id: Some(item.id.clone()),
                    nome: item.nome.clone(),
                });
            }
        }
    }
    lista
}

/// O texto do botão do seletor para o pedido do projeto. Um id que o acervo não tem aparece com o id e
/// "fora do acervo".
pub fn rotulo(pedido: Option<&CeuDoProjeto>, acervo: Option<&Acervos>) -> String {
    match pedido.and_then(|c| c.acervo.as_deref()) {
        None => NOME_DO_CALCULADO.to_owned(),
        Some(id) => opcoes(acervo)
            .into_iter()
            .find(|o| o.id.as_deref() == Some(id))
            .map_or_else(|| format!("{id} (fora do acervo)"), |o| o.nome),
    }
}

/// A próxima escolha do seletor depois de `atual` (o id do pedido; `None` é o calculado). Depois da última
/// volta à primeira. Um id que não está na lista volta ao calculado.
pub fn proximo_id(atual: Option<&str>, opcoes: &[Opcao]) -> Option<String> {
    if opcoes.is_empty() {
        return None;
    }
    let proximo = match opcoes.iter().position(|o| o.id.as_deref() == atual) {
        Some(i) => (i + 1) % opcoes.len(),
        None => 0,
    };
    opcoes[proximo].id.clone()
}

/// O giro somado de `delta` graus, sempre em [0, 360).
pub fn girado(graus: f64, delta: f64) -> f64 {
    let g = (graus + delta).rem_euclid(360.0);
    if g >= 360.0 { 0.0 } else { g }
}

/// O pedido que o projeto guarda: sem id e sem giro é o padrão (`None`), para não gravar nada à toa.
pub fn pedido_de(id: Option<String>, rotacao_graus: f64) -> Option<CeuDoProjeto> {
    if id.is_none() && rotacao_graus == 0.0 {
        None
    } else {
        Some(CeuDoProjeto {
            acervo: id,
            rotacao_graus,
        })
    }
}

/// O HDR do acervo guardado na memória. Só o último: um céu 2K decodificado ocupa ≈ 24 MiB (2048×1024 RGB
/// em f32; o arquivo `.hdr` tem ≈ 6 MB).
#[derive(Default)]
pub struct CacheDoCeu {
    atual: Option<(String, Arc<ImagemHdr>)>,
}

impl CacheDoCeu {
    /// Guarda o HDR de `id`, trocando o que estava guardado.
    pub fn guardar(&mut self, id: String, imagem: Arc<ImagemHdr>) {
        self.atual = Some((id, imagem));
    }

    /// O HDR de `id`, se é o que está guardado.
    pub fn com_id(&self, id: &str) -> Option<&Arc<ImagemHdr>> {
        self.atual
            .as_ref()
            .filter(|(guardado, _)| guardado == id)
            .map(|(_, imagem)| imagem)
    }
}

/// O que o Realista faz com o pedido do projeto agora.
#[derive(Debug)]
pub enum Passo {
    /// Aplicar este céu agora.
    Aplicar(Ceu),
    /// Ler este id do acervo em segundo plano; o céu atual fica até a leitura chegar.
    Ler(String),
    /// Usar o céu embutido e mostrar o aviso (uma vez, quando o céu muda).
    Substituir { ceu: Ceu, aviso: String },
}

fn substituir(aviso: String) -> Passo {
    Passo::Substituir {
        ceu: Ceu::HdrEmbutido,
        aviso,
    }
}

/// A decisão para um pedido do projeto. Sem acervo, sem item, ou com leitura que falhou, o céu é o
/// embutido com o aviso. Com o HDR na memória, usa o HDR sem ler de novo.
pub fn passo(
    pedido: Option<&CeuDoProjeto>,
    acervo: Option<&Acervos>,
    cache: &CacheDoCeu,
    falhas: &HashMap<String, String>,
) -> Passo {
    let Some(id) = pedido.and_then(|c| c.acervo.as_deref()) else {
        return Passo::Aplicar(Ceu::default());
    };
    if id == ID_DO_QUARRY {
        return Passo::Aplicar(Ceu::HdrEmbutido);
    }
    if let Some(motivo) = falhas.get(id) {
        return substituir(format!(
            "Céu {id} não pôde ser lido do acervo ({motivo}); usando o céu padrão"
        ));
    }
    if let Some(imagem) = cache.com_id(id) {
        return Passo::Aplicar(Ceu::Hdr(Arc::clone(imagem)));
    }
    let existe = acervo
        .and_then(|a| a.item(id))
        .is_some_and(|item| item.categoria == Categoria::Ceu);
    if existe {
        Passo::Ler(id.to_owned())
    } else {
        substituir(format!(
            "Céu {id} não encontrado no acervo; usando o céu padrão"
        ))
    }
}

/// Lê e decodifica o HDR `id` do acervo (o arquivo do papel `ceu`, conferido pelo acervo, e o HDR).
/// Devolve o motivo em português quando não dá.
pub fn ler_do_acervo(acervo: &Acervos, id: &str) -> Result<ImagemHdr, String> {
    let bytes = acervo
        .ler_arquivo(id, Papel::Ceu)
        .map_err(|erro| erro.to_string())?;
    ler_hdr(&bytes).map_err(|erro| erro.to_string())
}

/// O estado do céu do Realista: o pedido já aplicado, o HDR na memória, as falhas e a leitura. A decisão
/// mora aqui, sem janela nem relógio próprio: [`EstadoDoCeu::pedir`] e [`EstadoDoCeu::tique`] recebem o
/// leitor e o instante por parâmetro, e os testes os trocam por um leitor falso.
#[derive(Default)]
pub struct EstadoDoCeu {
    /// O pedido do projeto que já está aplicado ao Realista (`None`: nada aplicado ainda).
    aplicado: Option<Option<CeuDoProjeto>>,
    /// O aviso que está na barra de status (para não repetir enquanto o céu é o mesmo substituto).
    avisado: Option<String>,
    cache: CacheDoCeu,
    /// Ids cuja leitura falhou, com o motivo. Só uma escolha explícita tenta de novo ([`Self::escolhido`]).
    falhas: HashMap<String, String>,
    /// O id do acervo que o pedido atual precisa e ainda não chegou (`None` quando o céu pedido não
    /// depende de leitura, ou já chegou).
    quero: Option<String>,
    /// A leitura em curso: o id e onde chega o resultado. Uma só por vez, mesmo quando o pedido já mudou
    /// (o resultado então é descartado ao chegar).
    em_curso: Option<(String, Receiver<Resultado>)>,
    /// O pedido de leitura que ainda não começou: o id e quando foi pedido (o atraso conta dali).
    proximo: Option<(String, Instant)>,
}

/// O que a janela faz depois de [`EstadoDoCeu::pedir`]: aplicar este céu ao Realista e, se é a primeira vez
/// que este substituto aparece, mostrar o aviso na barra de status.
#[derive(Debug)]
pub struct Mudanca {
    pub ceu: Ceu,
    pub aviso: Option<String>,
}

impl EstadoDoCeu {
    /// Leva o pedido do projeto até o Realista. Com o pedido já aplicado não faz nada. Com um céu que
    /// precisa de leitura, só o registra: a leitura começa no tique, depois do atraso, e só uma por vez.
    /// Devolve o céu a aplicar agora, quando há um.
    pub fn pedir(
        &mut self,
        pedido: Option<CeuDoProjeto>,
        acervo: Option<&Arc<Acervos>>,
        agora: Instant,
    ) -> Option<Mudanca> {
        if self.aplicado.as_ref() == Some(&pedido) {
            self.deixar_de_querer();
            return None;
        }
        match passo(
            pedido.as_ref(),
            acervo.map(Arc::as_ref),
            &self.cache,
            &self.falhas,
        ) {
            Passo::Aplicar(ceu) => {
                self.deixar_de_querer();
                self.avisado = None;
                self.aplicado = Some(pedido);
                Some(Mudanca { ceu, aviso: None })
            }
            Passo::Substituir { ceu, aviso } => {
                self.deixar_de_querer();
                let novo = self.avisado.as_deref() != Some(aviso.as_str());
                self.aplicado = Some(pedido);
                let aviso = if novo {
                    self.avisado = Some(aviso.clone());
                    Some(aviso)
                } else {
                    None
                };
                Some(Mudanca { ceu, aviso })
            }
            Passo::Ler(id) => {
                if self
                    .em_curso
                    .as_ref()
                    .is_some_and(|(atual, _)| *atual == id)
                {
                    // Já está sendo lido: não há o que agendar.
                    self.proximo = None;
                } else if self.proximo.as_ref().map(|(p, _)| p.as_str()) != Some(id.as_str()) {
                    self.proximo = Some((id.clone(), agora));
                }
                self.quero = Some(id);
                None
            }
        }
    }

    /// O pedido não quer mais leitura nenhuma. Uma leitura já em curso segue até o fim, mas o resultado é
    /// descartado ao chegar (não se aplica nem se guarda).
    fn deixar_de_querer(&mut self) {
        self.quero = None;
        self.proximo = None;
    }

    /// O tique (a cada [`TIQUE`], sem janela): recebe a leitura que terminou, se ela ainda é o pedido, e
    /// começa a próxima leitura pedida quando o atraso passou. Devolve `true` quando um céu chegou e pede
    /// redesenho.
    pub fn tique(
        &mut self,
        acervo: Option<&Arc<Acervos>>,
        leitor: &dyn Leitor,
        agora: Instant,
    ) -> bool {
        let mut redesenhar = false;
        if let Some((id, resposta)) = self.em_curso.take() {
            match resposta.try_recv() {
                Err(TryRecvError::Empty) => self.em_curso = Some((id, resposta)),
                recebido => {
                    let recebido =
                        recebido.unwrap_or_else(|_| Err("a leitura parou antes do fim".to_owned()));
                    if self.quero.as_deref() == Some(id.as_str()) {
                        self.quero = None;
                        match recebido {
                            Ok(imagem) => self.cache.guardar(id, Arc::new(imagem)),
                            Err(motivo) => {
                                self.falhas.insert(id, motivo);
                            }
                        }
                        self.aplicado = None;
                        redesenhar = true;
                    }
                    // Senão o pedido já mudou: o resultado é descartado (não se aplica nem se guarda).
                }
            }
        }
        if self.em_curso.is_none()
            && let Some((id, pedida_em)) = self.proximo.take()
        {
            if agora.saturating_duration_since(pedida_em) < ATRASO_DA_LEITURA {
                self.proximo = Some((id, pedida_em));
            } else {
                redesenhar |= self.comecar(id, acervo, leitor);
            }
        }
        redesenhar
    }

    /// Começa a leitura de `id`. Sem como começar (acervo ausente, thread que não abre), o céu cai no
    /// embutido com o motivo, como uma leitura que falhou. Devolve `true` quando o céu precisa ser
    /// reaplicado.
    fn comecar(&mut self, id: String, acervo: Option<&Arc<Acervos>>, leitor: &dyn Leitor) -> bool {
        let motivo = match acervo {
            None => "o acervo não está instalado".to_owned(),
            Some(acervo) => match leitor.iniciar(acervo, &id) {
                Ok(resposta) => {
                    self.em_curso = Some((id, resposta));
                    return false;
                }
                Err(motivo) => motivo,
            },
        };
        self.falhas.insert(id, motivo);
        self.quero = None;
        self.aplicado = None;
        true
    }

    /// Se o céu do acervo que o pedido quer ainda não chegou (lendo, ou esperando a leitura).
    pub fn carregando(&self) -> bool {
        self.quero.is_some()
    }

    /// Uma escolha explícita (o seletor ou "Usar este céu"): um céu que falhou antes é tentado de novo.
    pub fn escolhido(&mut self, id: Option<&str>) {
        if let Some(id) = id {
            self.falhas.remove(id);
        }
        self.aplicado = None;
    }
}

/// Leva ao Realista o céu que o projeto pede. Chamada a cada quadro de estado (no `redesenhar`); a decisão
/// está em [`EstadoDoCeu::pedir`], que não faz nada quando o pedido do projeto não mudou.
pub fn sincronizar(e: &mut Estado) {
    let pedido = e.projeto.sessao.ceu_realista().cloned();
    e.realista.rotacao_ceu_graus = pedido.as_ref().map_or(0.0, |c| c.rotacao_graus);
    let acervo = acervo_app::instalado();
    if let Some(mudanca) = e.ceu.pedir(pedido, acervo.as_ref(), Instant::now()) {
        aplicar_ao_realista(e, mudanca.ceu);
        if let Some(aviso) = mudanca.aviso {
            e.projeto.sessao.definir_mensagem(aviso);
        }
    }
}

fn aplicar_ao_realista(e: &mut Estado, ceu: Ceu) {
    e.realista.ceu = ceu;
    indireta_ui::marcar_movimento(e);
}

/// Se o céu do acervo que o projeto pede ainda está carregando: a imagem exportada agora usaria o céu
/// anterior (a exportação avisa nesse caso).
pub fn carregando(e: &Estado) -> bool {
    e.ceu.carregando()
}

/// O tique da janela: recebe a leitura que terminou e começa a próxima, se o atraso passou. Redesenha
/// quando um céu chegou.
pub fn tique(app: &Janela, e: &mut Estado) {
    let acervo = acervo_app::instalado();
    if e.ceu
        .tique(acervo.as_ref(), &LeitorDaThread, Instant::now())
    {
        redesenhar(app, e);
    }
}

/// O texto do seletor e do giro na barra do Realista.
pub fn espelhar(app: &Janela, e: &Estado) {
    let acervo = acervo_app::instalado();
    let pedido = e.projeto.sessao.ceu_realista();
    app.set_realista_ceu(rotulo(pedido, acervo.as_deref()).into());
    let graus = pedido.map_or(0.0, |c| c.rotacao_graus);
    app.set_realista_giro_ceu(format!("{}°", graus.round() as i32).into());
}

/// Grava o pedido do céu no projeto (um passo de desfazer) e redesenha. Devolve o motivo quando o modelo
/// recusa, e o põe na barra de status.
pub fn gravar(app: &Janela, e: &mut Estado, pedido: Option<CeuDoProjeto>) -> Result<(), String> {
    let resultado = e
        .projeto
        .sessao
        .definir_ceu_realista(pedido)
        .map_err(|erro| erro.to_string());
    if let Err(motivo) = &resultado {
        e.projeto
            .sessao
            .definir_mensagem(format!("Não foi possível trocar o céu: {motivo}"));
    }
    indireta_ui::marcar_movimento(e);
    redesenhar(app, e);
    resultado
}

/// Grava uma escolha feita pela pessoa (o seletor ou "Usar este céu"). Diferente de [`gravar`], um céu que
/// tinha falhado nesta sessão é tentado de novo.
pub fn gravar_escolha(
    app: &Janela,
    e: &mut Estado,
    pedido: Option<CeuDoProjeto>,
) -> Result<(), String> {
    e.ceu
        .escolhido(pedido.as_ref().and_then(|c| c.acervo.as_deref()));
    gravar(app, e, pedido)
}

/// O seletor: passa para a próxima escolha, com o giro que já estava.
fn ciclar(app: &Janela, e: &mut Estado) {
    let acervo = acervo_app::instalado();
    let atual = e.projeto.sessao.ceu_realista().cloned();
    let id_atual = atual.as_ref().and_then(|c| c.acervo.clone());
    let proximo = proximo_id(id_atual.as_deref(), &opcoes(acervo.as_deref()));
    let rotacao = atual.map_or(0.0, |c| c.rotacao_graus);
    let _ = gravar_escolha(app, e, pedido_de(proximo, rotacao));
}

/// Os botões de giro (−15° e +15°), como o norte.
fn ajustar_giro(app: &Janela, e: &mut Estado, delta: f64) {
    let (id, rotacao) = e
        .projeto
        .sessao
        .ceu_realista()
        .map_or((None, 0.0), |c| (c.acervo.clone(), c.rotacao_graus));
    let _ = gravar(app, e, pedido_de(id, girado(rotacao, delta)));
}

/// Liga os botões do seletor e do giro à janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    {
        let ctx = ctx.clone();
        app.on_ciclar_ceu(move || ctx.com_estado_e_janela(ciclar));
    }
    {
        let ctx = ctx.clone();
        app.on_ajustar_giro_ceu(move |delta: f32| {
            ctx.com_estado_e_janela(|app, e| ajustar_giro(app, e, f64::from(delta)));
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::acervo_teste::{PastaDeTeste, montar_acervo_com_ceus};
    use std::cell::RefCell;
    use std::sync::mpsc::Sender;

    const SKY: &str = "ambientcg/Sky01";

    /// Um HDR válido e pequeno: `largura` x `altura` pixels de cinza médio, em linhas sem compressão.
    fn hdr_de_teste(largura: usize, altura: usize) -> Vec<u8> {
        let mut bytes = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {altura} +X {largura}\n")
            .into_bytes();
        for _ in 0..largura * altura {
            bytes.extend_from_slice(&[128, 128, 128, 129]);
        }
        bytes
    }

    fn ceu(id: Option<&str>, rotacao_graus: f64) -> CeuDoProjeto {
        CeuDoProjeto {
            acervo: id.map(str::to_owned),
            rotacao_graus,
        }
    }

    #[test]
    fn sem_acervo_as_escolhas_sao_so_o_calculado_e_o_padrao() {
        let nomes: Vec<String> = opcoes(None).into_iter().map(|o| o.nome).collect();
        assert_eq!(nomes, [NOME_DO_CALCULADO, NOME_DO_QUARRY]);
    }

    #[test]
    fn com_acervo_os_ceus_vem_pelo_nome_e_o_quarry_nao_se_repete() {
        let pasta = PastaDeTeste::nova("ceu_opcoes");
        let acervo = montar_acervo_com_ceus(
            pasta.caminho(),
            &[
                (SKY, "Céu de verão", hdr_de_teste(4, 2)),
                (ID_DO_QUARRY, "Pedreira", hdr_de_teste(4, 2)),
                ("ambientcg/Sky00", "Céu de inverno", hdr_de_teste(4, 2)),
            ],
        );
        let nomes: Vec<String> = opcoes(Some(&acervo)).into_iter().map(|o| o.nome).collect();
        assert_eq!(
            nomes,
            [
                NOME_DO_CALCULADO,
                NOME_DO_QUARRY,
                "Céu de inverno",
                "Céu de verão"
            ]
        );
    }

    #[test]
    fn o_seletor_percorre_as_escolhas_e_volta_ao_calculado() {
        let lista = vec![
            Opcao {
                id: None,
                nome: "a".into(),
            },
            Opcao {
                id: Some(ID_DO_QUARRY.into()),
                nome: "b".into(),
            },
            Opcao {
                id: Some(SKY.into()),
                nome: "c".into(),
            },
        ];
        assert_eq!(proximo_id(None, &lista), Some(ID_DO_QUARRY.to_owned()));
        assert_eq!(proximo_id(Some(ID_DO_QUARRY), &lista), Some(SKY.to_owned()));
        assert_eq!(proximo_id(Some(SKY), &lista), None);
        // Um id que não está na lista volta ao início.
        assert_eq!(proximo_id(Some("nao/existe"), &lista), None);
        assert_eq!(proximo_id(None, &[]), None);
    }

    #[test]
    fn o_giro_fica_em_zero_a_360_e_da_volta() {
        assert_eq!(girado(0.0, -15.0), 345.0);
        assert_eq!(girado(345.0, 15.0), 0.0);
        assert_eq!(girado(0.0, 15.0), 15.0);
        assert_eq!(girado(350.0, 30.0), 20.0);
    }

    #[test]
    fn o_pedido_sem_id_e_sem_giro_nao_grava_nada() {
        assert_eq!(pedido_de(None, 0.0), None);
        assert_eq!(pedido_de(None, 30.0), Some(ceu(None, 30.0)));
        assert_eq!(pedido_de(Some(SKY.into()), 0.0), Some(ceu(Some(SKY), 0.0)));
    }

    #[test]
    fn o_rotulo_mostra_o_nome_ou_diz_que_o_id_esta_fora_do_acervo() {
        let pasta = PastaDeTeste::nova("ceu_rotulo");
        let acervo = montar_acervo_com_ceus(
            pasta.caminho(),
            &[(SKY, "Céu de verão", hdr_de_teste(4, 2))],
        );
        assert_eq!(rotulo(None, Some(&acervo)), NOME_DO_CALCULADO);
        assert_eq!(
            rotulo(Some(&ceu(Some(SKY), 0.0)), Some(&acervo)),
            "Céu de verão"
        );
        assert_eq!(
            rotulo(Some(&ceu(Some(ID_DO_QUARRY), 0.0)), Some(&acervo)),
            NOME_DO_QUARRY
        );
        assert_eq!(
            rotulo(Some(&ceu(Some("outro/Céu"), 0.0)), None),
            "outro/Céu (fora do acervo)"
        );
    }

    #[test]
    fn o_quarry_usa_o_embutido_sem_ler_o_acervo() {
        let cache = CacheDoCeu::default();
        let falhas = HashMap::new();
        let p = passo(Some(&ceu(Some(ID_DO_QUARRY), 0.0)), None, &cache, &falhas);
        assert!(matches!(p, Passo::Aplicar(Ceu::HdrEmbutido)));
    }

    #[test]
    fn sem_pedido_o_padrao_do_programa() {
        let p = passo(None, None, &CacheDoCeu::default(), &HashMap::new());
        assert!(matches!(p, Passo::Aplicar(Ceu::Procedural { .. })));
        let calc = passo(
            Some(&ceu(None, 90.0)),
            None,
            &CacheDoCeu::default(),
            &HashMap::new(),
        );
        assert!(matches!(calc, Passo::Aplicar(Ceu::Procedural { .. })));
    }

    #[test]
    fn ceu_que_o_acervo_nao_tem_vira_o_embutido_com_aviso() {
        let pasta = PastaDeTeste::nova("ceu_ausente");
        let acervo = montar_acervo_com_ceus(pasta.caminho(), &[(SKY, "Céu", hdr_de_teste(4, 2))]);
        let pedido = ceu(Some("ambientcg/Sumiu"), 0.0);
        let cache = CacheDoCeu::default();
        let falhas = HashMap::new();
        for sem in [Some(&acervo), None] {
            match passo(Some(&pedido), sem, &cache, &falhas) {
                Passo::Substituir { ceu, aviso } => {
                    assert!(matches!(ceu, Ceu::HdrEmbutido));
                    assert_eq!(
                        aviso,
                        "Céu ambientcg/Sumiu não encontrado no acervo; usando o céu padrão"
                    );
                }
                outro => panic!("esperava o embutido com aviso: {outro:?}"),
            }
        }
    }

    #[test]
    fn um_ceu_do_acervo_que_nao_esta_na_memoria_pede_a_leitura() {
        let pasta = PastaDeTeste::nova("ceu_ler");
        let acervo = montar_acervo_com_ceus(pasta.caminho(), &[(SKY, "Céu", hdr_de_teste(4, 2))]);
        let p = passo(
            Some(&ceu(Some(SKY), 0.0)),
            Some(&acervo),
            &CacheDoCeu::default(),
            &HashMap::new(),
        );
        assert!(matches!(p, Passo::Ler(ref id) if id == SKY), "{p:?}");
    }

    #[test]
    fn o_mesmo_ceu_depois_de_lido_nao_e_lido_de_novo() {
        // A primeira escolha pede a leitura; quando o HDR chega e fica guardado, a escolha seguinte (o
        // mesmo céu) aplica o que está na memória, sem pedir a leitura de novo.
        let pasta = PastaDeTeste::nova("ceu_cache");
        let acervo = montar_acervo_com_ceus(pasta.caminho(), &[(SKY, "Céu", hdr_de_teste(4, 2))]);
        let pedido = ceu(Some(SKY), 0.0);
        let mut cache = CacheDoCeu::default();
        let falhas = HashMap::new();
        let primeira = passo(Some(&pedido), Some(&acervo), &cache, &falhas);
        assert!(matches!(primeira, Passo::Ler(_)));
        let lido = ler_do_acervo(&acervo, SKY).expect("o HDR de teste é válido");
        cache.guardar(SKY.to_owned(), Arc::new(lido));
        let segunda = passo(Some(&pedido), Some(&acervo), &cache, &falhas);
        assert!(
            matches!(segunda, Passo::Aplicar(Ceu::Hdr(_))),
            "{segunda:?}"
        );
        // Outro céu troca o guardado: o primeiro volta a pedir a leitura.
        cache.guardar(
            "outro/Céu".into(),
            Arc::new(ler_do_acervo(&acervo, SKY).unwrap()),
        );
        assert!(matches!(
            passo(Some(&pedido), Some(&acervo), &cache, &falhas),
            Passo::Ler(_)
        ));
    }

    #[test]
    fn hdr_com_hash_certo_mas_conteudo_invalido_da_erro_e_vira_o_embutido() {
        // O sha256 confere (o acervo aceita os bytes), mas não é um HDR: a leitura recusa, e o pedido
        // vira o embutido com o motivo.
        let pasta = PastaDeTeste::nova("ceu_corrompido");
        let acervo = montar_acervo_com_ceus(
            pasta.caminho(),
            &[(SKY, "Céu quebrado", b"HDR de teste".to_vec())],
        );
        let erro = ler_do_acervo(&acervo, SKY).expect_err("não é um HDR");
        assert!(!erro.is_empty());
        let mut falhas = HashMap::new();
        falhas.insert(SKY.to_owned(), erro.clone());
        match passo(
            Some(&ceu(Some(SKY), 0.0)),
            Some(&acervo),
            &CacheDoCeu::default(),
            &falhas,
        ) {
            Passo::Substituir { ceu, aviso } => {
                assert!(matches!(ceu, Ceu::HdrEmbutido));
                assert!(aviso.contains(SKY) && aviso.contains(&erro), "{aviso}");
            }
            outro => panic!("esperava o embutido com aviso: {outro:?}"),
        }
    }

    #[test]
    fn hdr_valido_do_acervo_le_com_as_dimensoes_do_arquivo() {
        let pasta = PastaDeTeste::nova("ceu_valido");
        let acervo = montar_acervo_com_ceus(pasta.caminho(), &[(SKY, "Céu", hdr_de_teste(4, 2))]);
        let imagem = ler_do_acervo(&acervo, SKY).expect("o HDR de teste lê");
        assert_eq!((imagem.largura, imagem.altura), (4, 2));
    }

    #[test]
    fn id_que_nao_existe_no_acervo_da_erro_de_leitura() {
        let pasta = PastaDeTeste::nova("ceu_inexistente");
        let acervo = montar_acervo_com_ceus(pasta.caminho(), &[(SKY, "Céu", hdr_de_teste(4, 2))]);
        assert!(ler_do_acervo(&acervo, "nao/existe").is_err());
    }

    /// Um leitor falso: conta as leituras pedidas, e cada uma só termina quando o teste a entrega.
    #[derive(Default)]
    struct LeitorFalso {
        pedidos: RefCell<Vec<String>>,
        em_curso: RefCell<Vec<Sender<Resultado>>>,
    }

    impl LeitorFalso {
        fn lidos(&self) -> Vec<String> {
            self.pedidos.borrow().clone()
        }

        /// Entrega o resultado à leitura mais antiga que ainda está em curso.
        fn entregar(&self, resultado: Resultado) {
            let envio = self.em_curso.borrow_mut().remove(0);
            let _ = envio.send(resultado);
        }

        fn entregar_ok(&self) {
            self.entregar(Ok(imagem_de_teste()));
        }
    }

    impl Leitor for LeitorFalso {
        fn iniciar(&self, _acervo: &Arc<Acervos>, id: &str) -> Result<Receiver<Resultado>, String> {
            self.pedidos.borrow_mut().push(id.to_owned());
            let (enviar, resposta) = mpsc::channel();
            self.em_curso.borrow_mut().push(enviar);
            Ok(resposta)
        }
    }

    fn imagem_de_teste() -> ImagemHdr {
        ImagemHdr {
            largura: 4,
            altura: 2,
            pixels: vec![[0.5; 3]; 8],
        }
    }

    /// Um acervo de teste com os céus `ids` (HDR 4×2 cada), na pasta `nome`.
    fn acervo_com(nome: &str, ids: &[&str]) -> (PastaDeTeste, Arc<Acervos>) {
        let pasta = PastaDeTeste::nova(nome);
        let ceus: Vec<(&str, &str, Vec<u8>)> = ids
            .iter()
            .map(|id| (*id, "Céu", hdr_de_teste(4, 2)))
            .collect();
        let acervo = montar_acervo_com_ceus(pasta.caminho(), &ceus);
        (pasta, Arc::new(acervo))
    }

    const SKY_C: &str = "ambientcg/Sky00";
    const SKY_B: &str = "ambientcg/Sky02";

    #[test]
    fn percorrer_onze_ceus_rapido_le_so_o_ultimo() {
        let nomes: Vec<String> = (0..11).map(|i| format!("ambientcg/Sky{i:02}")).collect();
        let ids: Vec<&str> = nomes.iter().map(String::as_str).collect();
        let (_pasta, acervo) = acervo_com("ceu_onze", &ids);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        // Onze pedidos em 100 ms, como um percurso rápido pelo seletor.
        for (i, id) in ids.iter().copied().enumerate() {
            let agora = t0 + Duration::from_millis(10 * i as u64);
            assert!(
                estado
                    .pedir(Some(ceu(Some(id), 0.0)), Some(&acervo), agora)
                    .is_none()
            );
            estado.tique(Some(&acervo), &leitor, agora);
        }
        // Antes do atraso, nenhuma leitura começa.
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(200));
        assert!(leitor.lidos().is_empty());
        // Passado o atraso, só o último pedido é lido.
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        assert_eq!(leitor.lidos(), [ids[10].to_owned()]);
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(410)));
        let mudanca = estado
            .pedir(Some(ceu(Some(ids[10]), 0.0)), Some(&acervo), t0)
            .expect("o último céu chegou e aplica");
        assert!(matches!(mudanca.ceu, Ceu::Hdr(_)), "{mudanca:?}");
    }

    #[test]
    fn so_uma_leitura_por_vez_e_a_antiga_que_nao_e_o_pedido_e_descartada() {
        let (_pasta, acervo) = acervo_com("ceu_uma_vez", &[SKY, SKY_B]);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        estado.pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0);
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        assert_eq!(leitor.lidos(), [SKY]);
        // Pede B enquanto A é lida: B espera, sem abrir outra leitura.
        let t1 = t0 + Duration::from_millis(400);
        estado.pedir(Some(ceu(Some(SKY_B), 0.0)), Some(&acervo), t1);
        estado.tique(Some(&acervo), &leitor, t1 + Duration::from_millis(600));
        assert_eq!(leitor.lidos(), [SKY]);
        // A termina: como o pedido já é B, o resultado de A é descartado e a leitura de B começa.
        leitor.entregar_ok();
        assert!(!estado.tique(Some(&acervo), &leitor, t1 + Duration::from_millis(600)));
        assert_eq!(leitor.lidos(), [SKY, SKY_B]);
        assert!(estado.cache.com_id(SKY).is_none());
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t1 + Duration::from_millis(700)));
        assert!(estado.cache.com_id(SKY_B).is_some());
    }

    #[test]
    fn a_depois_calculado_descarta_o_resultado_e_o_cache_fica() {
        let (_pasta, acervo) = acervo_com("ceu_descarta", &[SKY_C, SKY]);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        // C lido e aplicado: fica no cache.
        estado.pedir(Some(ceu(Some(SKY_C), 0.0)), Some(&acervo), t0);
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400)));
        assert!(
            estado
                .pedir(Some(ceu(Some(SKY_C), 0.0)), Some(&acervo), t0)
                .is_some()
        );
        // A começa a ser lido; depois o pedido vira o calculado.
        let t1 = t0 + Duration::from_millis(500);
        estado.pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t1);
        estado.tique(Some(&acervo), &leitor, t1 + Duration::from_millis(400));
        assert_eq!(leitor.lidos(), [SKY_C, SKY]);
        let calculado = estado
            .pedir(None, Some(&acervo), t1)
            .expect("o calculado aplica na hora");
        assert!(matches!(calculado.ceu, Ceu::Procedural { .. }));
        // A chega: não se aplica (o pedido é o calculado) nem se guarda; C continua no cache.
        leitor.entregar_ok();
        assert!(!estado.tique(Some(&acervo), &leitor, t1 + Duration::from_millis(500)));
        assert!(estado.cache.com_id(SKY).is_none());
        assert!(estado.cache.com_id(SKY_C).is_some());
        assert_eq!(leitor.lidos(), [SKY_C, SKY]);
    }

    #[test]
    fn c_aplicado_escolher_a_e_desfazer_segue_com_c_sem_nova_leitura() {
        let (_pasta, acervo) = acervo_com("ceu_desfazer", &[SKY_C, SKY]);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        estado.pedir(Some(ceu(Some(SKY_C), 0.0)), Some(&acervo), t0);
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400)));
        let aplicado = estado
            .pedir(Some(ceu(Some(SKY_C), 0.0)), Some(&acervo), t0)
            .expect("C aplica do cache");
        assert!(matches!(aplicado.ceu, Ceu::Hdr(_)));
        // Escolhe A e desfaz antes do atraso: o pedido volta a C, que segue aplicado sem nada a fazer.
        let t1 = t0 + Duration::from_millis(500);
        assert!(
            estado
                .pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t1)
                .is_none()
        );
        assert!(
            estado
                .pedir(Some(ceu(Some(SKY_C), 0.0)), Some(&acervo), t1)
                .is_none()
        );
        assert!(!estado.tique(Some(&acervo), &leitor, t1 + Duration::from_millis(500)));
        assert_eq!(leitor.lidos(), [SKY_C]);
    }

    #[test]
    fn carregando_so_enquanto_o_ceu_do_acervo_nao_chegou() {
        let (_pasta, acervo) = acervo_com("ceu_carregando", &[SKY]);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        assert!(!estado.carregando());
        estado.pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0);
        assert!(estado.carregando());
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400)));
        assert!(!estado.carregando());
        // Sem céu do acervo no pedido, nada carrega.
        estado.pedir(None, Some(&acervo), t0);
        assert!(!estado.carregando());
    }

    #[test]
    fn voltar_ao_ceu_que_ja_esta_sendo_lido_nao_le_de_novo() {
        let (_pasta, acervo) = acervo_com("ceu_voltar", &[SKY, SKY_B]);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        estado.pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0);
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        // Pede B e volta a A enquanto A ainda é lida: A é a leitura em curso, e não se abre outra.
        estado.pedir(
            Some(ceu(Some(SKY_B), 0.0)),
            Some(&acervo),
            t0 + Duration::from_millis(410),
        );
        estado.pedir(
            Some(ceu(Some(SKY), 0.0)),
            Some(&acervo),
            t0 + Duration::from_millis(420),
        );
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(1000));
        assert_eq!(leitor.lidos(), [SKY]);
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(1000)));
        let mudanca = estado
            .pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0)
            .expect("A chegou e aplica");
        assert!(matches!(mudanca.ceu, Ceu::Hdr(_)));
        assert_eq!(leitor.lidos(), [SKY]);
    }

    #[test]
    fn falha_e_nova_escolha_tenta_de_novo() {
        let (_pasta, acervo) = acervo_com("ceu_falha", &[SKY]);
        let leitor = LeitorFalso::default();
        let mut estado = EstadoDoCeu::default();
        let t0 = Instant::now();
        estado.pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0);
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(400));
        leitor.entregar(Err("arquivo preso".to_owned()));
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(500)));
        let substituto = estado
            .pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0)
            .expect("o embutido aplica com aviso");
        assert!(matches!(substituto.ceu, Ceu::HdrEmbutido));
        assert!(substituto.aviso.is_some());
        // Sem nova escolha, a falha não é tentada de novo.
        assert!(
            estado
                .pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0)
                .is_none()
        );
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(900));
        assert_eq!(leitor.lidos(), [SKY]);
        // Escolher o mesmo céu de novo tenta a leitura outra vez.
        estado.escolhido(Some(SKY));
        assert!(
            estado
                .pedir(
                    Some(ceu(Some(SKY), 0.0)),
                    Some(&acervo),
                    t0 + Duration::from_millis(1000)
                )
                .is_none()
        );
        estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(1400));
        assert_eq!(leitor.lidos(), [SKY, SKY]);
        leitor.entregar_ok();
        assert!(estado.tique(Some(&acervo), &leitor, t0 + Duration::from_millis(1400)));
        let mudanca = estado
            .pedir(Some(ceu(Some(SKY), 0.0)), Some(&acervo), t0)
            .expect("a segunda leitura chegou");
        assert!(matches!(mudanca.ceu, Ceu::Hdr(_)));
    }
}
