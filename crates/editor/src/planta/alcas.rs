//! As alças (grips): com a seleção pronta e **nenhum comando ativo**, cada objeto selecionado mostra
//! as alças dele; arrastar uma mostra a prévia e, ao soltar, move a alça **num passo só** de
//! desfazer. Só o desenho livre tem alças (a vista gerada é de leitura).

use cad2d::GanchosCotas;
use cad2d::edicao::alcas::alcas_da_selecao_com_indice;
use cad2d::edicao::{AlcaDeEntidade, achar_alca, esboco_da_alca, mover_alca_de};
use cad2d::prancha::{EstadoDaVista, estado_e_documentos_da_vista};
use cad2d::vistas::LimitesDaVista;
use modelo::{Desenho2D, Ponto2D};

use super::alvo::AlvoDaEdicao;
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
        let Some(doc) = self.documento_livre(mundo.projeto) else {
            return Vec::new();
        };
        let Some((_, c)) = &self.cache_livre else {
            return Vec::new();
        };
        alcas_da_selecao_com_indice(doc, &c.indice, &self.selecao)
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
        let Some(doc) = self.documento_livre(mundo.projeto) else {
            return Vec::new();
        };
        let Some((_, c)) = &self.cache_livre else {
            return Vec::new();
        };
        esboco_da_alca(doc, &c.indice, alca, destino)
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
        // Nunca gravar a partir de cache velho.
        self.garantir_caches(mundo);
        // Vista que não pode ser gerada recusa, como em `executar_lote_em`.
        if let AlvoDaEdicao::Vista { vista, .. } = self.alvo {
            let (estado, _) =
                estado_e_documentos_da_vista(mundo.projeto, vista, LimitesDaVista::default());
            if let EstadoDaVista::Indisponivel(motivo) = estado {
                let nome = mundo
                    .projeto
                    .obter(vista)
                    .map(|d| d.nome.clone())
                    .unwrap_or_default();
                self.linha.erro(format!(
                    "A vista «{nome}» está indisponível ({motivo}): não dá para desenhar nela."
                ));
                return;
            }
        }
        let Some(id) = self.desenho_livre(mundo.projeto) else {
            return;
        };
        // A partida é o desenho como se vê (religado às posições atuais): a alça foi achada nele.
        let Some(partida) = self.documento_livre(mundo.projeto).cloned() else {
            return;
        };
        let ganchos = GanchosCotas::novo();
        let mut copia = partida;
        let res = mover_alca_de(&mut copia, alca, destino, &ganchos);
        if !res.mudou {
            self.linha.erro(res.mensagem());
            return;
        }
        // A cota ligada que a pessoa arrastou fica solta, como no comando (ver `soltar_cotas_arrastadas`).
        let de_planta = mundo
            .projeto
            .desenhos()
            .obter(id)
            .is_some_and(|d| super::mundo::e_desenho_de_planta(mundo.projeto, d));
        if de_planta {
            cad2d::vistas::soltar_cotas_arrastadas(mundo.projeto, &mut copia);
        }
        let r = mundo.transacao("Mover alça", |tx| {
            tx.alterar(id, |d: &mut Desenho2D| {
                d.documento = copia;
            })
        });
        match r {
            Ok(()) => {
                self.mudancas += 1;
                for a in res.avisos {
                    self.linha.aviso(a);
                }
                self.ultimo_criado = res.ids_afetados;
                self.filtrar_selecao(mundo);
            }
            Err(e) => self.linha.erro(e),
        }
    }
}
