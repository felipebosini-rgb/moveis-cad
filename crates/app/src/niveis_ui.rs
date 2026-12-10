//! Os níveis de detalhe das decorações pesadas na interface (PR 4).
//!
//! O que a navegação do Realista desenha em objetos de muitos triângulos (decorações importadas;
//! chapas nunca) é uma versão simplificada, escolhida pelo tamanho na tela
//! (`vista3d::simplificacao`). Gerar essas versões custa de segundos a minutos numa cena de
//! milhões de triângulos, então roda **fora da thread da interface**, em metade dos núcleos (no
//! mínimo um) e **só no Realista**, e a vista só passa a usá-las quando ficam prontas; até lá (e sempre na imagem final, na
//! exportação, na seleção e na medida) desenha a malha completa.
//!
//! - Uma só thread de geração por vez, sobre a cena que o `Renderizador` **desenha** (sem as
//!   decorações que ficaram de fora pelo teto total de triângulos: simplificá-las seria CPU jogada fora).
//! - Dois motivos de parada. **Imediatos** (outro projeto, a vista saiu do Realista): uma época
//!   atômica conferida a cada fatia de trabalho. **Cena nova** (uma edição): a geração só para
//!   **entre objetos**, e o objeto em curso só é abandonado se a chave dele não está mais na cena
//!   nova; do contrário ele termina, vai para o cache e a geração da cena nova o encontra pronto
//!   (editar uma chapa não joga fora minutos de CPU de uma decoração que não mudou). Cenas
//!   intermediárias são puladas: a thread sempre começa pela mais nova.
//! - O pedido, a cena e a época dele ficam sob **um** lock (a thread não perde um pedido que
//!   chega quando ela está saindo, nem lê a época depois de soltar o lock).
//! - Só cenas com 500 mil triângulos ou mais de decoração pesada geram níveis.
//! - O cache é por **conteúdo** (`CacheDeNiveis`): o mesmo recurso em vários lugares, e os objetos
//!   que a edição não tocou, não são simplificados de novo.
//! - Quem volta ao Realista com os níveis da mesma versão da cena já aplicados na vista não pede
//!   de novo (evita soltar e remontar o buffer deles).
//! - Os níveis **não** vão para o arquivo do projeto: são recalculados a cada sessão.
//! - O resultado vale para qualquer cena que ainda tenha os mesmos objetos: o `Renderizador`
//!   confere cada objeto pela chave de conteúdo e ignora os que mudaram.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use slint::ComponentHandle as _;
use vista3d::CenaVista;
use vista3d::simplificacao::{
    CacheDeNiveis, Cancelamento, ConfigNiveis, NiveisDaCena, cena_precisa_de_niveis,
    chave_da_malha, fios_padrao, pode_ter_niveis,
};

use crate::Janela;

/// Um pedido de níveis: a cena, a época em que foi pedido e a versão (da sessão) dela.
type Pedido = (Arc<CenaVista>, u64, u64);

#[derive(Default)]
struct Fila {
    /// A cena mais nova que pediu níveis e ainda não foi atendida.
    proxima: Option<Pedido>,
    /// As chaves das decorações pesadas de `proxima` (calculadas na primeira vez que a geração em
    /// curso precisa saber se o objeto dela ainda existe).
    chaves_da_proxima: Option<Arc<HashSet<u64>>>,
    /// Há uma thread de geração viva.
    rodando: bool,
    /// O último resultado, com a versão da cena de que saiu, esperando a vista pegar.
    entrega: Option<(Arc<NiveisDaCena>, u64)>,
}

/// O que fazer a cada quadro (ver [`decidir`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Acao {
    Nada,
    /// Parar a geração (a vista saiu do Realista).
    Cancelar,
    /// Pedir os níveis da cena desta versão.
    Pedir,
}

/// A decisão por quadro, sem janela nem threads. Os níveis só existem no Realista: fora dele
/// cancela o que houver (uma vez), no Realista pede quando a versão da cena ainda não foi pedida
/// nem tem os níveis aplicados na vista.
fn decidir(em_realista: bool, pedida: Option<u64>, aplicada: Option<u64>, versao: u64) -> Acao {
    if !em_realista {
        return if pedida.is_some() {
            Acao::Cancelar
        } else {
            Acao::Nada
        };
    }
    if pedida == Some(versao) || aplicada == Some(versao) {
        return Acao::Nada;
    }
    Acao::Pedir
}

/// O estado dos níveis de detalhe no app.
pub struct EstadoDosNiveis {
    cache: Arc<CacheDeNiveis>,
    fila: Arc<Mutex<Fila>>,
    /// Sobe a cada cancelamento imediato (projeto novo, saída do Realista); a geração em curso
    /// confere entre as fatias de trabalho e para quando o número mudou desde que ela começou.
    epoca: Arc<AtomicU64>,
    /// A versão da cena (da sessão) cujos níveis já foram pedidos: não se pede de novo.
    pedida: Option<u64>,
    /// A versão da cena cujos níveis a vista já recebeu (e guarda, mesmo fora do Realista).
    aplicada: Option<u64>,
}

impl Default for EstadoDosNiveis {
    fn default() -> Self {
        EstadoDosNiveis {
            cache: CacheDeNiveis::novo(),
            fila: Arc::new(Mutex::new(Fila::default())),
            epoca: Arc::new(AtomicU64::new(0)),
            pedida: None,
            aplicada: None,
        }
    }
}

fn travar(fila: &Mutex<Fila>) -> MutexGuard<'_, Fila> {
    fila.lock().unwrap_or_else(|e| e.into_inner())
}

/// A decoração `chave` (de uma geração em curso) ainda existe na cena mais nova que espera na
/// fila? Sem cena mais nova, sim.
fn ainda_serve(fila: &Mutex<Fila>, config: &ConfigNiveis, chave: u64) -> bool {
    let nova = {
        let f = travar(fila);
        let Some((cena, ..)) = &f.proxima else {
            return true;
        };
        if let Some(chaves) = &f.chaves_da_proxima {
            return chaves.contains(&chave);
        }
        Arc::clone(cena)
    };
    // O cálculo das chaves (uma passada de hash pelas decorações) fica fora do lock.
    let chaves: HashSet<u64> = (0..nova.objetos.len())
        .filter(|&i| pode_ter_niveis(&nova, i, config))
        .map(|i| chave_da_malha(&nova.objetos[i].malha))
        .collect();
    let serve = chaves.contains(&chave);
    let mut f = travar(fila);
    if matches!(&f.proxima, Some((c, ..)) if Arc::ptr_eq(c, &nova)) {
        f.chaves_da_proxima = Some(Arc::new(chaves));
    }
    serve
}

/// O corpo da thread de geração: atende os pedidos até a fila esvaziar. `avisar` roda quando há
/// um resultado novo para a vista pegar.
fn trabalhar(
    fila: &Mutex<Fila>,
    cache: &CacheDeNiveis,
    epoca: &AtomicU64,
    config: &ConfigNiveis,
    fios: usize,
    avisar: &dyn Fn(),
) {
    loop {
        // Pegar o pedido (com a época dele) e, se não há, marcar que a thread saiu: tudo sob o
        // mesmo lock, senão um pedido que chega entre as duas coisas nunca seria atendido.
        let (cena, desta, versao) = {
            let mut f = travar(fila);
            match f.proxima.take() {
                Some(pedido) => {
                    f.chaves_da_proxima = None;
                    pedido
                }
                None => {
                    f.rodando = false;
                    return;
                }
            }
        };
        let imediato = || epoca.load(Ordering::SeqCst) != desta;
        let cena_velha = || travar(fila).proxima.is_some();
        let dispensado = |chave: u64| !ainda_serve(fila, config, chave);
        // Uma malha que derrube a geração não derruba o programa: fica sem níveis.
        let feito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            NiveisDaCena::gerar_em_paralelo_com(
                &cena,
                cache,
                config,
                fios,
                &Cancelamento {
                    imediato: &imediato,
                    cena_velha: &cena_velha,
                    objeto_dispensado: &dispensado,
                },
            )
        }));
        // Cancelada (a cena mudou, o projeto trocou, a vista saiu do Realista): nada é entregue.
        // A conferência da época é feita **dentro** do lock da entrega.
        if let Ok(Some(niveis)) = feito {
            let mut f = travar(fila);
            if !imediato() {
                f.entrega = Some((Arc::new(niveis), versao));
                drop(f);
                avisar();
            }
        }
    }
}

impl EstadoDosNiveis {
    /// Os níveis só existem no modo Realista: chamado a cada quadro desenhado, pede a geração
    /// **só** quando a vista está no Realista e a cena (identificada por `versao`) ainda não foi
    /// pedida nem aplicada, e **cancela** a que estiver em curso quando a vista sai do Realista.
    /// `cena` devolve a cena que o `Renderizador` desenha (só chamada quando vai pedir). Não
    /// bloqueia; uma cena sem decoração pesada o bastante (500 mil triângulos por padrão) não
    /// gera nada.
    pub fn atualizar(
        &mut self,
        app: &Janela,
        em_realista: bool,
        versao: u64,
        cena: impl FnOnce() -> Option<Arc<CenaVista>>,
    ) {
        match decidir(em_realista, self.pedida, self.aplicada, versao) {
            Acao::Nada => {}
            Acao::Cancelar => self.cancelar(),
            Acao::Pedir => {
                self.pedida = Some(versao);
                if let Some(cena) = cena()
                    && self.enfileirar(cena, versao, &ConfigNiveis::default())
                {
                    self.lancar(app);
                }
            }
        }
    }

    /// Outro projeto: além de cancelar, esvazia o cache (o que foi gerado para o projeto anterior
    /// não serve e ocuparia a memória).
    pub fn novo_projeto(&mut self) {
        self.cancelar();
        self.aplicada = None;
        self.cache.limpar();
    }

    /// A vista ganhou um `Renderizador` novo (sem os níveis que o anterior guardava).
    pub fn renderizador_novo(&mut self) {
        self.cancelar();
        self.aplicada = None;
    }

    /// Cancelamento imediato: a época sobe (a geração em curso para na próxima fatia) e o pedido e
    /// o resultado que ainda não foram pegos são descartados.
    fn cancelar(&mut self) {
        self.pedida = None;
        self.parar_a_geracao();
    }

    fn parar_a_geracao(&self) {
        let mut f = travar(&self.fila);
        self.epoca.fetch_add(1, Ordering::SeqCst);
        f.proxima = None;
        f.chaves_da_proxima = None;
        f.entrega = None;
    }

    /// Põe a cena na fila. `true` = não há thread viva e o chamador deve lançar uma. **Não**
    /// cancela a geração em curso: uma cena nova só a interrompe entre objetos (ver o módulo).
    /// Uma cena que não precisa de níveis cancela a geração da anterior (que seria inútil).
    fn enfileirar(&self, cena: Arc<CenaVista>, versao: u64, config: &ConfigNiveis) -> bool {
        if !cena_precisa_de_niveis(&cena, config) {
            self.parar_a_geracao();
            return false;
        }
        let mut f = travar(&self.fila);
        f.proxima = Some((cena, self.epoca.load(Ordering::SeqCst), versao));
        f.chaves_da_proxima = None;
        if f.rodando {
            return false;
        }
        f.rodando = true;
        true
    }

    fn lancar(&self, app: &Janela) {
        let (fila, cache, epoca, janela) = (
            Arc::clone(&self.fila),
            Arc::clone(&self.cache),
            Arc::clone(&self.epoca),
            app.as_weak(),
        );
        let lancada = std::thread::Builder::new()
            .name("niveis-de-detalhe".into())
            .spawn(move || {
                trabalhar(
                    &fila,
                    &cache,
                    &epoca,
                    &ConfigNiveis::default(),
                    fios_padrao(),
                    &|| {
                        let _ = janela.upgrade_in_event_loop(|app| app.window().request_redraw());
                    },
                );
            });
        if lancada.is_err() {
            travar(&self.fila).rodando = false;
        }
    }

    /// O resultado novo, se a geração terminou desde a última chamada.
    pub fn receber(&mut self) -> Option<Arc<NiveisDaCena>> {
        let (niveis, versao) = travar(&self.fila).entrega.take()?;
        self.aplicada = Some(versao);
        Some(niveis)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Id;
    use vista3d::{MalhaMundo, ReferenciaObjeto};

    /// Uma grade `n x n` quadriláteros (2 n² triângulos) como decoração.
    fn cena_com_decoracao(n: u32) -> CenaVista {
        let mut m = MalhaMundo::default();
        for i in 0..=n {
            for j in 0..=n {
                m.posicoes.push([f64::from(i), f64::from(j), 0.0]);
            }
        }
        for i in 0..n {
            for j in 0..n {
                let v = |a: u32, b: u32| a * (n + 1) + b;
                m.triangulos.push([v(i, j), v(i + 1, j), v(i + 1, j + 1)]);
                m.triangulos.push([v(i, j), v(i + 1, j + 1), v(i, j + 1)]);
            }
        }
        m.cores = vec![[200, 200, 200, 255]; m.triangulos.len()];
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "decoração".into(),
            m,
        );
        c
    }

    #[test]
    fn so_cena_com_decoracao_pesada_demais_pede_niveis() {
        let config = ConfigNiveis::default();
        assert!(!cena_precisa_de_niveis(&CenaVista::vazia(), &config));
        // 2 x 30² = 1800 triângulos: leve. 2 x 110² = 24200: pesada, mas abaixo das 500 mil.
        assert!(!cena_precisa_de_niveis(&cena_com_decoracao(30), &config));
        assert!(!cena_precisa_de_niveis(&cena_com_decoracao(110), &config));
        // 2 x 510² = 520 200 triângulos: passa do limite de decoração pesada.
        assert!(cena_precisa_de_niveis(&cena_com_decoracao(510), &config));
    }

    /// Níveis para qualquer decoração de 500 triângulos ou mais, sem o mínimo de 500 mil da cena.
    fn config_de_teste() -> ConfigNiveis {
        ConfigNiveis {
            triangulos_minimos: 500,
            triangulos_de_decoracao_para_gerar: 0,
            ..ConfigNiveis::default()
        }
    }

    fn lista(e: &EstadoDosNiveis) -> (u64, bool, bool) {
        let f = travar(&e.fila);
        (
            e.epoca.load(Ordering::SeqCst),
            f.proxima.is_some(),
            f.entrega.is_some(),
        )
    }

    // --- N6d: a decisão por quadro (o corte `em_realista`) ------------------------------------

    #[test]
    fn so_pede_no_realista_e_so_uma_vez_por_versao() {
        // Fora do Realista nunca pede; cancela uma vez, só se havia o que cancelar.
        assert_eq!(decidir(false, None, None, 5), Acao::Nada);
        assert_eq!(decidir(false, Some(5), None, 5), Acao::Cancelar);
        assert_eq!(decidir(false, Some(4), Some(4), 5), Acao::Cancelar);
        // No Realista: pede a versão nova, uma vez.
        assert_eq!(decidir(true, None, None, 5), Acao::Pedir);
        assert_eq!(decidir(true, Some(5), None, 5), Acao::Nada);
        assert_eq!(decidir(true, Some(4), None, 5), Acao::Pedir);
    }

    #[test]
    fn voltar_ao_realista_com_os_niveis_da_mesma_versao_nao_pede_de_novo() {
        // N6c: a vista já tem os níveis desta versão (mesmo fora do Realista): sem pedido.
        assert_eq!(decidir(true, None, Some(5), 5), Acao::Nada);
        // Uma cena que mudou nesse meio tempo pede.
        assert_eq!(decidir(true, None, Some(5), 6), Acao::Pedir);
    }

    #[test]
    fn receber_marca_a_versao_aplicada_e_o_projeto_novo_esquece() {
        let mut e = EstadoDosNiveis::default();
        travar(&e.fila).entrega = Some((Arc::new(NiveisDaCena::default()), 7));
        assert!(e.receber().is_some());
        assert!(e.receber().is_none());
        assert_eq!(e.aplicada, Some(7));
        // Sair do Realista e voltar com a mesma versão: nada a pedir.
        e.pedida = Some(7);
        e.cancelar();
        assert_eq!(e.aplicada, Some(7));
        assert_eq!(decidir(true, e.pedida, e.aplicada, 7), Acao::Nada);
        // Vista nova ou projeto novo: os níveis aplicados somem.
        e.renderizador_novo();
        assert_eq!(e.aplicada, None);
        e.aplicada = Some(7);
        e.novo_projeto();
        assert_eq!(e.aplicada, None);
    }

    // --- N1: cena nova não cancela; saída do Realista e projeto novo cancelam -----------------

    #[test]
    fn cena_nova_entra_na_fila_sem_cancelar_a_geracao_em_curso() {
        let e = EstadoDosNiveis::default();
        let config = config_de_teste();
        let a = Arc::new(cena_com_decoracao(30));
        // A primeira cena pede a thread; guarda a época em que foi pedida.
        assert!(e.enfileirar(Arc::clone(&a), 1, &config));
        let (epoca, ..) = lista(&e);
        assert_eq!(travar(&e.fila).proxima.as_ref().map(|p| p.1), Some(epoca));
        // Com a thread viva, a cena nova só troca o pedido: a época NÃO sobe.
        let b = Arc::new(cena_com_decoracao(31));
        assert!(!e.enfileirar(Arc::clone(&b), 2, &config));
        assert_eq!(lista(&e).0, epoca, "uma edição não pode cancelar a geração");
        let f = travar(&e.fila);
        let (cena, _, versao) = f.proxima.as_ref().expect("pedido");
        assert!(Arc::ptr_eq(cena, &b));
        assert_eq!(*versao, 2);
    }

    #[test]
    fn cena_sem_decoracao_pesada_cancela_a_geracao_da_anterior() {
        let e = EstadoDosNiveis::default();
        let config = config_de_teste();
        assert!(e.enfileirar(Arc::new(cena_com_decoracao(30)), 1, &config));
        let antes = lista(&e).0;
        // Uma cena sem nada para simplificar: a geração em curso (da cena velha) é inútil.
        assert!(!e.enfileirar(Arc::new(CenaVista::vazia()), 2, &config));
        let (epoca, tem_pedido, _) = lista(&e);
        assert!(epoca > antes);
        assert!(!tem_pedido);
    }

    #[test]
    fn sair_do_realista_cancela_e_projeto_novo_esvazia_o_cache() {
        let mut e = EstadoDosNiveis::default();
        e.cache.guardar(
            7,
            Arc::new(vista3d::simplificacao::NiveisDaMalha {
                niveis: Vec::new(),
                triangulos_originais: 0,
                referencia: [0.0; 3],
                colapsos: 0,
            }),
        );
        e.pedida = Some(3);
        travar(&e.fila).entrega = Some((Arc::new(NiveisDaCena::default()), 3));
        let antes = e.epoca.load(Ordering::SeqCst);
        // Saiu do Realista: a geração em curso para (a época sobe), o resultado que ninguém pegou
        // some e o cache continua (a edição quase não muda os objetos).
        e.cancelar();
        assert!(e.epoca.load(Ordering::SeqCst) > antes);
        assert!(e.receber().is_none());
        assert_eq!(e.pedida, None);
        assert_eq!(e.cache.len(), 1);
        // Outro projeto: o cache sai também.
        let antes = e.epoca.load(Ordering::SeqCst);
        e.novo_projeto();
        assert!(e.epoca.load(Ordering::SeqCst) > antes);
        assert!(e.cache.is_empty());
    }

    #[test]
    fn o_objeto_em_curso_so_e_dispensado_se_saiu_da_cena_nova() {
        let e = EstadoDosNiveis::default();
        let config = config_de_teste();
        let velha = cena_com_decoracao(30);
        let nova = Arc::new(cena_com_decoracao(31));
        let chave_velha = chave_da_malha(&velha.objetos[0].malha);
        let chave_nova = chave_da_malha(&nova.objetos[0].malha);
        // Sem cena mais nova na fila, o objeto serve.
        assert!(ainda_serve(&e.fila, &config, chave_velha));
        // Com ela: serve se a chave está na cena nova, não serve se saiu (e a segunda pergunta usa
        // as chaves já calculadas).
        assert!(e.enfileirar(Arc::clone(&nova), 2, &config));
        assert!(ainda_serve(&e.fila, &config, chave_nova));
        assert!(travar(&e.fila).chaves_da_proxima.is_some());
        assert!(ainda_serve(&e.fila, &config, chave_nova));
        assert!(!ainda_serve(&e.fila, &config, chave_velha));
        // Outra cena na fila: as chaves guardadas da anterior não valem.
        let _ = e.enfileirar(Arc::new(velha), 3, &config);
        assert!(travar(&e.fila).chaves_da_proxima.is_none());
        assert!(ainda_serve(&e.fila, &config, chave_velha));
        assert!(!ainda_serve(&e.fila, &config, chave_nova));
    }

    // --- N4: a thread de geração -------------------------------------------------------------

    #[test]
    fn a_thread_gera_entrega_com_a_versao_e_sai_sob_o_mesmo_lock() {
        let e = EstadoDosNiveis::default();
        let config = config_de_teste();
        let avisos = std::sync::atomic::AtomicUsize::new(0);
        assert!(e.enfileirar(Arc::new(cena_com_decoracao(30)), 4, &config));
        trabalhar(&e.fila, &e.cache, &e.epoca, &config, 1, &|| {
            avisos.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(avisos.load(Ordering::SeqCst), 1);
        let f = travar(&e.fila);
        assert!(!f.rodando, "a thread que sai marca que saiu");
        assert!(f.proxima.is_none());
        let (niveis, versao) = f.entrega.as_ref().expect("entregou");
        assert_eq!(*versao, 4);
        assert_eq!(niveis.objetos_com_niveis(), 1);
        drop(f);
        // Com a fila vazia, o próximo pedido lança outra thread.
        assert!(e.enfileirar(Arc::new(cena_com_decoracao(30)), 5, &config));
    }

    #[test]
    fn geracao_cancelada_pela_epoca_nao_entrega() {
        let e = EstadoDosNiveis::default();
        let config = config_de_teste();
        assert!(e.enfileirar(Arc::new(cena_com_decoracao(30)), 4, &config));
        // O cancelamento imediato chega antes de a thread pegar o pedido: ele some junto com a
        // época (os dois sob o mesmo lock), e a thread sai sem fazer nada.
        e.parar_a_geracao();
        trabalhar(&e.fila, &e.cache, &e.epoca, &config, 1, &|| {
            panic!("não podia avisar")
        });
        assert!(travar(&e.fila).entrega.is_none());
        assert!(e.cache.is_empty());
        assert!(!travar(&e.fila).rodando);
    }
}
