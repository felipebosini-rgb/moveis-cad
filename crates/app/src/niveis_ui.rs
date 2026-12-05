//! Os níveis de detalhe das decorações pesadas na interface (PR 4).
//!
//! O que a navegação do Realista desenha em objetos de muitos triângulos (decorações importadas;
//! chapas nunca) é uma versão simplificada, escolhida pelo tamanho na tela
//! (`vista3d::simplificacao`). Gerar essas versões custa de segundos a minutos numa cena de
//! milhões de triângulos, então roda **fora da thread da interface**, em metade dos núcleos (no
//! mínimo um) e **só no Realista**, e a vista só passa a usá-las quando ficam prontas; até lá (e sempre na imagem final, na
//! exportação, na seleção e na medida) desenha a malha completa.
//!
//! - Uma só thread de geração por vez. Se a cena muda enquanto ela roda, a geração em curso é
//!   **cancelada** (uma época atômica conferida a cada fatia de trabalho) e a próxima começa com a
//!   cena mais nova (as intermediárias são puladas). Sair do Realista também cancela; um projeto
//!   novo esvazia o cache.
//! - Só cenas com 500 mil triângulos ou mais de decoração pesada geram níveis.
//! - O cache é por **conteúdo** (`CacheDeNiveis`): o mesmo recurso em vários lugares, e os objetos
//!   que a edição não tocou, não são simplificados de novo.
//! - Os níveis **não** vão para o arquivo do projeto: são recalculados a cada sessão.
//! - O resultado vale para qualquer cena que ainda tenha os mesmos objetos: o `Renderizador`
//!   confere cada objeto pela chave de conteúdo e ignora os que mudaram.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use slint::ComponentHandle as _;
use vista3d::CenaVista;
use vista3d::simplificacao::{
    CacheDeNiveis, ConfigNiveis, NiveisDaCena, cena_precisa_de_niveis, fios_padrao,
};

use crate::Janela;

#[derive(Default)]
struct Fila {
    /// A cena mais nova que pediu níveis e ainda não foi atendida.
    proxima: Option<Arc<CenaVista>>,
    /// Há uma thread de geração viva.
    rodando: bool,
    /// O último resultado, esperando a vista pegar.
    entrega: Option<Arc<NiveisDaCena>>,
}

/// O estado dos níveis de detalhe no app.
pub struct EstadoDosNiveis {
    cache: Arc<CacheDeNiveis>,
    fila: Arc<Mutex<Fila>>,
    /// Sobe a cada pedido novo, cancelamento ou troca de projeto; a geração em curso confere entre
    /// as fatias de trabalho e para quando o número mudou desde que ela começou.
    epoca: Arc<AtomicU64>,
    /// A versão da cena (da sessão) cujos níveis já foram pedidos: não se pede de novo.
    pedida: Option<u64>,
}

impl Default for EstadoDosNiveis {
    fn default() -> Self {
        EstadoDosNiveis {
            cache: CacheDeNiveis::novo(),
            fila: Arc::new(Mutex::new(Fila::default())),
            epoca: Arc::new(AtomicU64::new(0)),
            pedida: None,
        }
    }
}

fn travar(fila: &Mutex<Fila>) -> MutexGuard<'_, Fila> {
    fila.lock().unwrap_or_else(|e| e.into_inner())
}

impl EstadoDosNiveis {
    /// Os níveis só existem no modo Realista: chamado a cada quadro desenhado, pede a geração
    /// **só** quando a vista está no Realista e a cena (identificada por `versao`) ainda não foi
    /// pedida, e **cancela** a que estiver em curso quando a vista sai do Realista. Quem volta ao
    /// Realista com a cena que mudou nesse meio tempo pede na hora. Não bloqueia; uma cena sem
    /// decoração pesada o bastante (500 mil triângulos por padrão) não gera nada.
    pub fn atualizar(
        &mut self,
        app: &Janela,
        em_realista: bool,
        versao: u64,
        cena: impl FnOnce() -> Arc<CenaVista>,
    ) {
        if !em_realista {
            self.cancelar();
            return;
        }
        if self.pedida == Some(versao) {
            return;
        }
        self.pedida = Some(versao);
        self.pedir(app, cena());
    }

    /// A cena mudou (ou o projeto): a geração em curso, que é de uma cena velha, para na próxima
    /// fatia e o resultado que ainda não foi pego é descartado.
    pub fn cena_mudou(&mut self) {
        self.cancelar();
    }

    /// Outro projeto: além de cancelar, esvazia o cache (o que foi gerado para o projeto anterior
    /// não serve e ocuparia a memória).
    pub fn novo_projeto(&mut self) {
        self.cancelar();
        self.cache.limpar();
    }

    fn cancelar(&mut self) {
        self.epoca.fetch_add(1, Ordering::SeqCst);
        self.pedida = None;
        let mut f = travar(&self.fila);
        f.proxima = None;
        f.entrega = None;
    }

    fn pedir(&self, app: &Janela, cena: Arc<CenaVista>) {
        let config = ConfigNiveis::default();
        if !cena_precisa_de_niveis(&cena, &config) {
            return;
        }
        // Um pedido novo cancela a geração da cena velha (que segue até a próxima fatia).
        self.epoca.fetch_add(1, Ordering::SeqCst);
        {
            let mut f = travar(&self.fila);
            f.proxima = Some(cena);
            if f.rodando {
                return;
            }
            f.rodando = true;
        }
        let (fila, cache, epoca, janela) = (
            Arc::clone(&self.fila),
            Arc::clone(&self.cache),
            Arc::clone(&self.epoca),
            app.as_weak(),
        );
        let lancada = std::thread::Builder::new()
            .name("niveis-de-detalhe".into())
            .spawn({
                let fila = Arc::clone(&fila);
                move || {
                    loop {
                        let Some(cena) = travar(&fila).proxima.take() else {
                            travar(&fila).rodando = false;
                            break;
                        };
                        let desta = epoca.load(Ordering::SeqCst);
                        let parar = || epoca.load(Ordering::SeqCst) != desta;
                        // Uma malha que derrube a geração não derruba o programa: fica sem níveis.
                        let feito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            NiveisDaCena::gerar_em_paralelo_cancelavel(
                                &cena,
                                &cache,
                                &config,
                                fios_padrao(),
                                &parar,
                            )
                        }));
                        // Cancelada (a cena mudou, o projeto trocou, a vista saiu do Realista): nada
                        // é entregue.
                        if let Ok(Some(niveis)) = feito
                            && !parar()
                        {
                            travar(&fila).entrega = Some(Arc::new(niveis));
                            let _ =
                                janela.upgrade_in_event_loop(|app| app.window().request_redraw());
                        }
                    }
                }
            });
        if lancada.is_err() {
            travar(&self.fila).rodando = false;
        }
    }

    /// O resultado novo, se a geração terminou desde a última chamada.
    pub fn receber(&self) -> Option<Arc<NiveisDaCena>> {
        travar(&self.fila).entrega.take()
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

    #[test]
    fn cena_nova_cancela_e_projeto_novo_esvazia_o_cache() {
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
        travar(&e.fila).entrega = Some(Arc::new(NiveisDaCena::default()));
        let antes = e.epoca.load(Ordering::SeqCst);
        // A cena mudou: a geração em curso para (a época sobe), o resultado velho some e o cache
        // continua (a edição quase não muda os objetos).
        e.cena_mudou();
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
}
