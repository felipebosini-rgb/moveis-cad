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
use std::time::Duration;

use acervo::{Acervo, Categoria, Papel};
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

/// De quanto em quanto tempo a janela pergunta se a leitura do céu terminou (só importa com uma em curso).
pub const TIQUE: Duration = Duration::from_millis(100);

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
pub fn opcoes(acervo: Option<&Acervo>) -> Vec<Opcao> {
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
pub fn rotulo(pedido: Option<&CeuDoProjeto>, acervo: Option<&Acervo>) -> String {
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
    acervo: Option<&Acervo>,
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
pub fn ler_do_acervo(acervo: &Acervo, id: &str) -> Result<ImagemHdr, String> {
    let bytes = acervo
        .ler_arquivo(id, Papel::Ceu)
        .map_err(|erro| erro.to_string())?;
    ler_hdr(&bytes).map_err(|erro| erro.to_string())
}

/// O estado do céu do Realista: o pedido já aplicado, o HDR na memória, as falhas e a leitura em curso.
#[derive(Default)]
pub struct EstadoDoCeu {
    /// O pedido do projeto que já está aplicado ao Realista (`None`: nada aplicado ainda).
    aplicado: Option<Option<CeuDoProjeto>>,
    /// O aviso que está na barra de status (para não repetir enquanto o céu é o mesmo substituto).
    avisado: Option<String>,
    cache: CacheDoCeu,
    /// Ids cuja leitura falhou nesta sessão (não se tenta de novo), com o motivo.
    falhas: HashMap<String, String>,
    /// A leitura em curso: o id e onde chega o resultado.
    em_curso: Option<(String, Receiver<Result<ImagemHdr, String>>)>,
}

/// Leva ao Realista o céu que o projeto pede. Chamada a cada quadro de estado (no `redesenhar`), mas só
/// faz trabalho quando o pedido do projeto mudou (escolha, giro, desfazer, abrir um projeto).
pub fn sincronizar(e: &mut Estado) {
    let pedido = e.projeto.sessao.ceu_realista().cloned();
    e.realista.rotacao_ceu_graus = pedido.as_ref().map_or(0.0, |c| c.rotacao_graus);
    if e.ceu.aplicado.as_ref() == Some(&pedido) {
        return;
    }
    let acervo = acervo_app::instalado();
    match passo(
        pedido.as_ref(),
        acervo.as_deref(),
        &e.ceu.cache,
        &e.ceu.falhas,
    ) {
        Passo::Aplicar(ceu) => {
            aplicar_ao_realista(e, ceu);
            e.ceu.avisado = None;
            e.ceu.aplicado = Some(pedido);
        }
        Passo::Substituir { ceu, aviso } => {
            aplicar_ao_realista(e, ceu);
            if e.ceu.avisado.as_deref() != Some(aviso.as_str()) {
                e.projeto.sessao.definir_mensagem(aviso.as_str());
                e.ceu.avisado = Some(aviso);
            }
            e.ceu.aplicado = Some(pedido);
        }
        Passo::Ler(id) => {
            if e.ceu
                .em_curso
                .as_ref()
                .is_some_and(|(atual, _)| *atual == id)
            {
                return;
            }
            if let Some(acervo) = acervo {
                comecar_leitura(&mut e.ceu, acervo, id);
            }
        }
    }
}

fn aplicar_ao_realista(e: &mut Estado, ceu: Ceu) {
    e.realista.ceu = ceu;
    indireta_ui::marcar_movimento(e);
}

/// Começa a ler o HDR `id` numa thread com nome. O resultado chega pelo canal, e o tique o recebe.
fn comecar_leitura(estado: &mut EstadoDoCeu, acervo: Arc<Acervo>, id: String) {
    let (enviar, resposta) = mpsc::channel();
    let da_thread = id.clone();
    let criada = std::thread::Builder::new()
        .name("ceu-do-acervo".into())
        .spawn(move || {
            let _ = enviar.send(ler_do_acervo(&acervo, &da_thread));
        });
    match criada {
        Ok(_) => estado.em_curso = Some((id, resposta)),
        Err(erro) => {
            estado
                .falhas
                .insert(id, format!("a thread de leitura não abriu: {erro}"));
            estado.aplicado = None;
        }
    }
}

/// Recebe a leitura do céu quando ela termina: guarda o HDR (ou a falha) e leva o céu ao Realista.
pub fn tique(app: &Janela, e: &mut Estado) {
    let Some((id, resposta)) = e.ceu.em_curso.take() else {
        return;
    };
    let recebido = match resposta.try_recv() {
        Ok(recebido) => recebido,
        Err(TryRecvError::Empty) => {
            e.ceu.em_curso = Some((id, resposta));
            return;
        }
        Err(TryRecvError::Disconnected) => Err("a leitura parou antes do fim".to_owned()),
    };
    match recebido {
        Ok(imagem) => e.ceu.cache.guardar(id, Arc::new(imagem)),
        Err(motivo) => {
            e.ceu.falhas.insert(id, motivo);
        }
    }
    e.ceu.aplicado = None;
    redesenhar(app, e);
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

/// O seletor: passa para a próxima escolha, com o giro que já estava.
fn ciclar(app: &Janela, e: &mut Estado) {
    let acervo = acervo_app::instalado();
    let atual = e.projeto.sessao.ceu_realista().cloned();
    let id_atual = atual.as_ref().and_then(|c| c.acervo.clone());
    let proximo = proximo_id(id_atual.as_deref(), &opcoes(acervo.as_deref()));
    let rotacao = atual.map_or(0.0, |c| c.rotacao_graus);
    let _ = gravar(app, e, pedido_de(proximo, rotacao));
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
}
