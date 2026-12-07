//! O cache das vistas geradas, por vista e por versão do modelo.

use std::collections::HashMap;
use std::sync::Arc;

use modelo::{DefinicaoDeVista, Id, Projeto};

use super::vista::{VistaDaPrancha, gerar_vista};
use crate::exibicao::OpcoesExibicao;
use crate::vistas::LimitesDaVista;

/// Quantas vistas o cache guarda por padrão.
pub const MAX_VISTAS_NO_CACHE: usize = 16;

struct Entrada {
    versao: u64,
    definicao: Option<DefinicaoDeVista>,
    limites: LimitesDaVista,
    opcoes: OpcoesExibicao,
    vista: Arc<VistaDaPrancha>,
    uso: u64,
}

/// As vistas já geradas, por [`Id<DefinicaoDeVista>`].
///
/// # A chave
///
/// O projeto não tem contador de versão (o `Historico` só tem a identidade do passo do topo,
/// que não cobre grupo aberto nem mudança por fora dele), então a chave é a **versão do modelo
/// que quem chama informa**: um número que sobe a cada mudança do projeto (aplicar, desfazer,
/// refazer, abrir). A sessão do editor já mantém esse número (`Sessao::versao_do_projeto`) e o
/// usa nos caches da planta. A entrada vale se a versão é a mesma, **a definição da vista é a
/// mesma** e os limites da geração e as opções da exibição são os mesmos (essas conferências são
/// baratas e pegam quem esqueceu de subir a versão ao mudar a vista). Vista **e** versão iguais: o
/// documento gerado e o desenho livre religado são reaproveitados, sem tocar no projeto.
///
/// A mesma vista em várias janelas (da mesma prancha ou de outras) é gerada uma vez. O cache
/// guarda no máximo [`CacheDeVistas::max_entradas`] vistas; passando disso sai a menos usada
/// recentemente.
pub struct CacheDeVistas {
    entradas: HashMap<Id<DefinicaoDeVista>, Entrada>,
    max_entradas: usize,
    relogio: u64,
    geradas: u64,
    acertos: u64,
}

impl Default for CacheDeVistas {
    fn default() -> Self {
        Self::novo()
    }
}

impl CacheDeVistas {
    pub fn novo() -> Self {
        Self::com_capacidade(MAX_VISTAS_NO_CACHE)
    }

    /// Cache de até `max_entradas` vistas (no mínimo uma).
    pub fn com_capacidade(max_entradas: usize) -> Self {
        CacheDeVistas {
            entradas: HashMap::new(),
            max_entradas: max_entradas.max(1),
            relogio: 0,
            geradas: 0,
            acertos: 0,
        }
    }

    pub fn max_entradas(&self) -> usize {
        self.max_entradas
    }

    /// Quantas vistas estão guardadas.
    pub fn len(&self) -> usize {
        self.entradas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entradas.is_empty()
    }

    /// Quantas vezes uma vista foi gerada (cache frio ou versão nova), desde que o cache nasceu.
    pub fn geradas(&self) -> u64 {
        self.geradas
    }

    /// Quantas vezes o cache respondeu sem gerar.
    pub fn acertos(&self) -> u64 {
        self.acertos
    }

    /// A vista está guardada e vale para esta versão?
    pub fn vale(&self, projeto: &Projeto, id: Id<DefinicaoDeVista>, versao: u64) -> bool {
        self.entradas
            .get(&id)
            .is_some_and(|e| e.versao == versao && e.definicao.as_ref() == projeto.obter(id))
    }

    /// Esquece uma vista.
    pub fn esquecer(&mut self, id: Id<DefinicaoDeVista>) {
        self.entradas.remove(&id);
    }

    /// Esquece tudo.
    pub fn limpar(&mut self) {
        self.entradas.clear();
    }

    /// A vista pronta para a `versao` do projeto: do cache, ou gerada agora (e guardada).
    pub fn obter(
        &mut self,
        projeto: &Projeto,
        id: Id<DefinicaoDeVista>,
        versao: u64,
        limites: LimitesDaVista,
        opcoes: &OpcoesExibicao,
    ) -> Arc<VistaDaPrancha> {
        self.relogio += 1;
        let definicao = projeto.obter(id);
        if let Some(e) = self.entradas.get_mut(&id)
            && e.versao == versao
            && e.limites == limites
            && e.opcoes == *opcoes
            && e.definicao.as_ref() == definicao
        {
            e.uso = self.relogio;
            self.acertos += 1;
            return e.vista.clone();
        }
        self.geradas += 1;
        let vista = Arc::new(gerar_vista(projeto, id, limites, opcoes));
        self.entradas.insert(
            id,
            Entrada {
                versao,
                definicao: definicao.cloned(),
                limites,
                opcoes: opcoes.clone(),
                vista: vista.clone(),
                uso: self.relogio,
            },
        );
        while self.entradas.len() > self.max_entradas {
            let Some(antiga) = self
                .entradas
                .iter()
                .filter(|(k, _)| **k != id)
                .min_by_key(|(_, e)| e.uso)
                .map(|(k, _)| *k)
            else {
                break;
            };
            self.entradas.remove(&antiga);
        }
        vista
    }
}
