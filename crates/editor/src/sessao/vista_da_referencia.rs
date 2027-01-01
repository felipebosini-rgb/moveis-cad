//! O modelo do arquiteto na vista (B2c2-b). Travado, ele aparece esmaecido. O menu Exibir liga e
//! desliga (`mostrar_modelo_do_arquiteto`). Ele sai da vista, sem sair do projeto, no encaixe
//! nos passos da obra (`ObraA` e `ObraB`) e no modo Realista. `malhas_fora_da_vista` decide; `cena()`
//! só refaz a cena da vista quando esse conjunto muda. A cena da obra (`cena_da_obra`) fica inteira.

use std::collections::BTreeSet;

use modelo::{Id, ObjetoMalha};
use vista3d::{CenaVista, ModoVista, ReferenciaObjeto};

use super::Sessao;
use super::encaixar::PassoDoEncaixe;
use crate::selecao::Item;

/// O aviso ao entrar no Realista (ou importar com ele) com o modelo do arquiteto à vista. Sai uma vez
/// por sessão.
pub(super) const AVISO_DO_REALISTA: &str = "No Realista o modelo do arquiteto não aparece.";

impl Sessao {
    /// Se o modelo do arquiteto aparece (menu Exibir). Padrão ligado; não é gravado nem desfeito.
    pub fn mostrar_modelo_do_arquiteto(&self) -> bool {
        self.mostrar_modelo_do_arquiteto
    }

    /// Se há alguma remessa com malha (o item do menu só fica habilitado com isso).
    pub fn tem_modelo_do_arquiteto(&self) -> bool {
        self.projeto
            .remessas()
            .iter()
            .any(|(_, r)| r.malha.is_some())
    }

    /// Se há alguma remessa, com ou sem desenho: o item "Modelo do arquiteto…" do menu Exibir fica habilitado com isso.
    pub fn tem_remessa_do_arquiteto(&self) -> bool {
        self.projeto.remessas().iter().next().is_some()
    }

    /// Liga ou desliga o modelo do arquiteto. Desligar tira da seleção só as referências do
    /// arquiteto; as outras peças ficam.
    pub fn alternar_modelo_do_arquiteto(&mut self) {
        self.mostrar_modelo_do_arquiteto = !self.mostrar_modelo_do_arquiteto;
        if !self.mostrar_modelo_do_arquiteto {
            let malhas = self.malhas_das_remessas();
            self.selecao.manter_so(|item| match item {
                Item::Decoracao(m) => !malhas.contains(&m),
                _ => true,
            });
        }
    }

    /// As malhas de todas as remessas (o modelo do arquiteto).
    fn malhas_das_remessas(&self) -> BTreeSet<Id<ObjetoMalha>> {
        self.projeto
            .remessas()
            .iter()
            .filter_map(|(_, r)| r.malha)
            .collect()
    }

    /// As malhas do modelo do arquiteto que ficam fora da vista agora. Só olha as remessas: sem
    /// remessa, é vazio sem percorrer malha nenhuma.
    pub fn malhas_fora_da_vista(&self) -> BTreeSet<Id<ObjetoMalha>> {
        self.fora_da_vista_com(self.modo_vista == ModoVista::Realista)
    }

    /// A regra de [`Sessao::malhas_fora_da_vista`], com o modo Realista dito à parte (o aviso de
    /// entrar no Realista pergunta o que aconteceria fora dele).
    fn fora_da_vista_com(&self, realista: bool) -> BTreeSet<Id<ObjetoMalha>> {
        if self.projeto.remessas().iter().next().is_none() {
            return BTreeSet::new();
        }
        let esconder_todas = realista || !self.mostrar_modelo_do_arquiteto;
        let encaixe = self.encaixando();
        self.projeto
            .remessas()
            .iter()
            .filter_map(|(id, r)| {
                let malha = r.malha?;
                let escondida = match &encaixe {
                    // A remessa do encaixe fica na vista, exceto nos passos da obra (com a
                    // ferramenta de Encaixar): ali ela sai para o clique achar o que está atrás.
                    Some(e) if e.remessa == id => {
                        !e.parado
                            && matches!(e.passo, PassoDoEncaixe::ObraA | PassoDoEncaixe::ObraB)
                    }
                    _ => esconder_todas,
                };
                escondida.then_some(malha)
            })
            .collect()
    }

    /// Marca esmaecidas, na cena da obra, as malhas de remessa travada. Decoração comum não muda.
    pub(super) fn marcar_o_arquiteto_travado(&self, cena: &mut CenaVista) {
        let travadas: BTreeSet<Id<ObjetoMalha>> = self
            .projeto
            .remessas()
            .iter()
            .filter(|(_, r)| r.travada)
            .filter_map(|(_, r)| r.malha)
            .collect();
        if travadas.is_empty() {
            return;
        }
        for o in cena.objetos.iter_mut() {
            if let ReferenciaObjeto::Decoracao { malha } = o.referencia
                && travadas.contains(&malha)
            {
                o.esmaecido = true;
            }
        }
    }

    /// Entrar no Realista com o modelo do arquiteto à vista: o aviso, uma vez por sessão. Não troca a
    /// mensagem de um encaixe em curso, nem gasta o aviso com a edição de móvel aberta.
    pub(super) fn avisar_o_realista(&mut self, modo: ModoVista) {
        if modo != ModoVista::Realista || self.modo_vista == ModoVista::Realista {
            return;
        }
        if self.cabe_o_aviso_do_realista() {
            self.aviso_do_realista_dado = true;
            self.mensagem = AVISO_DO_REALISTA.to_owned();
        }
    }

    /// Importar com o modelo à vista no Realista: a frase para juntar à mensagem da importação. Sai uma
    /// vez por sessão, como o de entrar no Realista.
    pub(super) fn aviso_do_realista_na_importacao(&mut self) -> Option<&'static str> {
        if self.modo_vista != ModoVista::Realista || !self.cabe_o_aviso_do_realista() {
            return None;
        }
        self.aviso_do_realista_dado = true;
        Some(AVISO_DO_REALISTA)
    }

    /// Se o aviso do Realista cabe agora: ainda não saiu, não há edição de móvel nem encaixe em curso, e
    /// o modelo estaria à vista fora do Realista.
    fn cabe_o_aviso_do_realista(&self) -> bool {
        if self.aviso_do_realista_dado || self.edicao_movel.is_some() || self.encaixando().is_some()
        {
            return false;
        }
        let fora = self.fora_da_vista_com(false);
        self.malhas_das_remessas().iter().any(|m| !fora.contains(m))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use importador::recursos::SemRecursos;

    const CUBO: &str = "o Cubo\n\
        v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
        v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

    /// O `ultima_leitura` da GPU volta a `None` quando o conjunto de malhas escondidas muda.
    #[test]
    fn o_fusivel_volta_a_none_quando_o_conjunto_muda() {
        let mut s = Sessao::nova();
        let dados = crate::DadosDaRemessa {
            data: "2027-01-01".into(),
            de_quem: "Escritório Exemplo".into(),
            observacao: String::new(),
        };
        let imp = s
            .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
            .expect("preparar");
        s.confirmar_importacao_do_arquiteto(&imp, &dados)
            .expect("importar");
        let _ = s.cena();
        s.fusivel_render.ultima_leitura = Some(Vec::new());
        // Mesmo conjunto: a leitura fica.
        let _ = s.cena();
        assert!(s.fusivel_render.ultima_leitura.is_some());
        s.alternar_modelo_do_arquiteto();
        let _ = s.cena();
        assert!(s.fusivel_render.ultima_leitura.is_none());
    }
}
