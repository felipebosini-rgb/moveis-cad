//! As alças (grips): com a seleção pronta e **nenhum comando ativo**, cada objeto selecionado mostra
//! as alças dele; arrastar uma mostra a prévia e, ao soltar, move a alça **num passo só** de
//! desfazer. Só o desenho livre tem alças (a vista gerada é de leitura).

use cad2d::GanchosCotas;
use cad2d::edicao::alcas::alcas_da_selecao_com_indice;
use cad2d::edicao::{AlcaDeEntidade, achar_alca, esboco_da_alca, mover_alca_de};
use modelo::{Desenho2D, Ponto2D};

use super::maquina::Segmento;
use super::quadro::AlcaVisivel;
use super::{Mundo, Planta};

impl Planta {
    /// As alças da seleção de agora (vazio com comando ativo, sem seleção ou com seleção grande
    /// demais para ter alças).
    pub fn alcas_da_selecao(&mut self, mundo: &Mundo<'_>) -> Vec<AlcaDeEntidade> {
        if self.maquina.is_some() || self.selecao.esta_vazia() {
            return Vec::new();
        }
        self.garantir_caches(mundo);
        let Some(d) = self
            .desenho_livre(mundo.projeto)
            .and_then(|d| mundo.projeto.desenhos().obter(d))
        else {
            return Vec::new();
        };
        let Some((_, c)) = &self.cache_livre else {
            return Vec::new();
        };
        alcas_da_selecao_com_indice(&d.documento, &c.indice, &self.selecao)
    }

    /// A alça sob o ponto `p`, com a tolerância da mira mais alguns pixels.
    pub(super) fn alca_em(&mut self, mundo: &Mundo<'_>, p: Ponto2D) -> Option<AlcaDeEntidade> {
        let alcas = self.alcas_da_selecao(mundo);
        let tol = self.visao.em_unidades(self.modos.mira_em_pixels() + 4.0);
        achar_alca(&alcas, p, tol).map(|i| alcas[i])
    }

    pub(super) fn alcas_visiveis(&mut self, mundo: &Mundo<'_>) -> Vec<AlcaVisivel> {
        let alcas = self.alcas_da_selecao(mundo);
        let tol = self.visao.em_unidades(self.modos.mira_em_pixels() + 4.0);
        let quente = self.cursor.and_then(|c| achar_alca(&alcas, c, tol));
        alcas
            .iter()
            .enumerate()
            .map(|(i, a)| AlcaVisivel {
                ponto: a.alca.ponto,
                tipo: a.alca.tipo,
                quente: Some(i) == quente,
            })
            .collect()
    }

    /// A prévia (o esboço) da alça levada a `destino`.
    pub(super) fn previa_da_alca(
        &self,
        mundo: &Mundo<'_>,
        alca: &AlcaDeEntidade,
        destino: Ponto2D,
    ) -> Vec<Segmento> {
        let Some(d) = self
            .desenho_livre(mundo.projeto)
            .and_then(|d| mundo.projeto.desenhos().obter(d))
        else {
            return Vec::new();
        };
        let Some((_, c)) = &self.cache_livre else {
            return Vec::new();
        };
        esboco_da_alca(&d.documento, &c.indice, alca, destino)
    }

    /// Solta a alça em `destino`: um passo de desfazer, "Mover alça".
    pub(super) fn soltar_alca(
        &mut self,
        mundo: &mut Mundo<'_>,
        alca: &AlcaDeEntidade,
        destino: Ponto2D,
    ) {
        if mundo.somente_leitura {
            self.linha
                .erro("O projeto está aberto somente para leitura.");
            return;
        }
        let Some(id) = self.desenho_livre(mundo.projeto) else {
            return;
        };
        let ganchos = GanchosCotas::novo();
        let r = mundo.transacao("Mover alça", |tx| {
            tx.alterar(id, |d: &mut Desenho2D| {
                mover_alca_de(&mut d.documento, alca, destino, &ganchos)
            })
        });
        match r {
            Ok(res) if res.mudou => {
                self.mudancas += 1;
                for a in res.avisos {
                    self.linha.aviso(a);
                }
                self.ultimo_criado = res.ids_afetados;
                self.filtrar_selecao(mundo);
            }
            Ok(res) => self.linha.erro(res.mensagem()),
            Err(e) => self.linha.erro(e),
        }
    }
}
