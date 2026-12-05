//! Os níveis de detalhe das decorações pesadas na interface (PR 4).
//!
//! O que a navegação do Realista desenha em objetos de muitos triângulos (decorações importadas;
//! chapas nunca) é uma versão simplificada, escolhida pelo tamanho na tela
//! (`vista3d::simplificacao`). Gerar essas versões custa de segundos a minutos numa cena de
//! milhões de triângulos, então roda **fora da thread da interface**, em todos os núcleos menos um,
//! e a vista só passa a usá-las quando ficam prontas; até lá (e sempre na imagem final, na
//! exportação, na seleção e na medida) desenha a malha completa.
//!
//! - Uma só thread de geração por vez. Se a cena muda enquanto ela roda, a próxima geração começa
//!   ao fim da atual, com a cena mais nova (as intermediárias são puladas).
//! - O cache é por **conteúdo** (`CacheDeNiveis`): o mesmo recurso em vários lugares, e os objetos
//!   que a edição não tocou, não são simplificados de novo.
//! - Os níveis **não** vão para o arquivo do projeto: são recalculados a cada sessão.
//! - O resultado vale para qualquer cena que ainda tenha os mesmos objetos: o `Renderizador`
//!   confere cada objeto pela chave de conteúdo e ignora os que mudaram.

use std::sync::{Arc, Mutex, MutexGuard};

use slint::ComponentHandle as _;
use vista3d::CenaVista;
use vista3d::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena, fios_padrao};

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
}

impl Default for EstadoDosNiveis {
    fn default() -> Self {
        EstadoDosNiveis {
            cache: CacheDeNiveis::novo(),
            fila: Arc::new(Mutex::new(Fila::default())),
        }
    }
}

fn travar(fila: &Mutex<Fila>) -> MutexGuard<'_, Fila> {
    fila.lock().unwrap_or_else(|e| e.into_inner())
}

/// A cena tem algum objeto com triângulos para valer a pena simplificar?
pub fn precisa_de_niveis(cena: &CenaVista, config: &ConfigNiveis) -> bool {
    cena.objetos
        .iter()
        .any(|o| o.malha.triangulos.len() >= config.triangulos_minimos)
}

impl EstadoDosNiveis {
    /// Pede os níveis da cena (depois de `definir_cena`). Não bloqueia; sem objeto pesado, não faz
    /// nada.
    pub fn pedir(&self, app: &Janela, cena: Arc<CenaVista>) {
        let config = ConfigNiveis::default();
        if !precisa_de_niveis(&cena, &config) {
            return;
        }
        {
            let mut f = travar(&self.fila);
            f.proxima = Some(cena);
            if f.rodando {
                return;
            }
            f.rodando = true;
        }
        let (fila, cache, janela) = (
            Arc::clone(&self.fila),
            Arc::clone(&self.cache),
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
                        // Uma malha que derrube a geração não derruba o programa: fica sem níveis.
                        let feito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            NiveisDaCena::gerar_em_paralelo(&cena, &cache, &config, fios_padrao())
                        }));
                        if let Ok(niveis) = feito {
                            travar(&fila).entrega = Some(Arc::new(niveis));
                            let _ =
                                janela.upgrade_in_event_loop(|app| app.window().request_redraw());
                        }
                    }
                }
            });
        if lancada.is_err() {
            travar(&fila).rodando = false;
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
    fn so_cena_com_objeto_pesado_pede_niveis() {
        let config = ConfigNiveis::default();
        assert!(!precisa_de_niveis(&CenaVista::vazia(), &config));
        // 2 x 30² = 1800 triângulos: leve.
        assert!(!precisa_de_niveis(&cena_com_decoracao(30), &config));
        // 2 x 110² = 24200 triângulos: pesada.
        assert!(precisa_de_niveis(&cena_com_decoracao(110), &config));
    }
}
