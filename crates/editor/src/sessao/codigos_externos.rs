//! Os códigos de cada item em outros sistemas (centrais de corte, orçamento) no projeto aberto.
//!
//! O projeto guarda uma cópia de cada item do catálogo, com os códigos que o catálogo tinha quando a
//! cópia foi trazida. Quando o catálogo ganha ou troca um código, a cópia fica sem ele: estes métodos
//! levam o código novo à cópia e nada mais. Código não muda a peça: nenhuma revisão, nenhuma
//! conferência, nenhuma regra e nenhum móvel mudam. Só entra a cópia com a **mesma medida** que a do
//! catálogo (a chapa de 15 mm do projeto não recebe o código da de 18 que hoje usa o mesmo código); a
//! que tem outra medida fica como está e só é contada.
//!
//! Cada atualização é um passo de desfazer, "Atualizar códigos dos fornecedores".

use std::collections::BTreeMap;

use catalogo::CatalogoDaEmpresa;
use catalogo::empresa::chave_do_sistema;
use modelo::{Id, ItemFerragem, Material, TipoMaterial};

use super::Sessao;
use crate::movel::ErroEdicao;

/// O que a conferência dos códigos encontrou no projeto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResumoDosCodigos {
    /// Itens do projeto cujo código é outro no catálogo, com a mesma medida: recebem o do catálogo.
    pub mudam: usize,
    /// Dos que mudam, os que perdem algum código (um sistema some do catálogo ou fica em branco).
    pub perdem_codigo: usize,
    /// Itens com código diferente no catálogo, mas com outra medida ou outro tipo: não mudam.
    pub com_outra_medida: usize,
}

/// As trocas que a atualização faria: o resumo e, por cópia, o mapa de códigos novo.
#[derive(Default)]
struct Plano {
    resumo: ResumoDosCodigos,
    materiais: Vec<(Id<Material>, BTreeMap<String, String>)>,
    itens: Vec<(Id<ItemFerragem>, BTreeMap<String, String>)>,
}

/// Chapa com a mesma espessura, comprimento, largura e veio; fita com a mesma largura e espessura.
/// Outro tipo de material não tem medida que compare.
fn mesma_medida_material(projeto: &Material, catalogo: &Material) -> bool {
    match (&projeto.tipo, &catalogo.tipo) {
        (
            TipoMaterial::Chapa {
                espessura: e1,
                comprimento: c1,
                largura: l1,
                tem_veio: v1,
                ..
            },
            TipoMaterial::Chapa {
                espessura: e2,
                comprimento: c2,
                largura: l2,
                tem_veio: v2,
                ..
            },
        ) => e1 == e2 && c1 == c2 && l1 == l2 && v1 == v2,
        (
            TipoMaterial::Fita {
                largura: l1,
                espessura: e1,
                ..
            },
            TipoMaterial::Fita {
                largura: l2,
                espessura: e2,
                ..
            },
        ) => l1 == l2 && e1 == e2,
        (TipoMaterial::Outro, TipoMaterial::Outro) => true,
        _ => false,
    }
}

/// Mesma regra de furação, mesma unidade e mesmas peças por unidade (o que faz a ferragem ser a mesma).
fn mesma_medida_ferragem(projeto: &ItemFerragem, catalogo: &ItemFerragem) -> bool {
    projeto.regra == catalogo.regra
        && projeto.unidade == catalogo.unidade
        && projeto.pecas_por_unidade == catalogo.pecas_por_unidade
}

/// Algum sistema que o projeto tinha com código some do catálogo, ou fica em branco nele. A chave do
/// sistema é a que conta (`Leo` e `leo` são o mesmo sistema).
fn perde_codigo(projeto: &BTreeMap<String, String>, catalogo: &BTreeMap<String, String>) -> bool {
    projeto
        .iter()
        .filter(|(_, codigo)| !codigo.trim().is_empty())
        .any(|(sistema, _)| {
            let chave = chave_do_sistema(sistema);
            !catalogo
                .iter()
                .any(|(s, c)| chave_do_sistema(s) == chave && !c.trim().is_empty())
        })
}

impl Sessao {
    /// Quantos itens do projeto têm código em outro sistema diferente do catálogo, e de que jeito
    /// (ver [`ResumoDosCodigos`]). Não muda nada; é refeito quando a tela é espelhada.
    pub fn codigos_desatualizados(&self, catalogo: &CatalogoDaEmpresa) -> ResumoDosCodigos {
        self.planejar_codigos(catalogo).resumo
    }

    /// Leva aos itens com a mesma medida o mapa de códigos do catálogo, num passo só de desfazer.
    /// Nada mais muda (revisão, conferência, regra, móvel). Sem nada a mudar, não há passo e o resumo
    /// volta igual. Somente leitura: recusa.
    pub fn atualizar_codigos_externos(
        &mut self,
        catalogo: &CatalogoDaEmpresa,
    ) -> Result<ResumoDosCodigos, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let plano = self.planejar_codigos(catalogo);
        if plano.materiais.is_empty() && plano.itens.is_empty() {
            return Ok(plano.resumo);
        }
        let ((), registro) = self
            .projeto
            .transacao("Atualizar códigos dos fornecedores", |tx| {
                for (id, codigos) in &plano.materiais {
                    let mut novo =
                        tx.obter(*id)
                            .cloned()
                            .ok_or(modelo::Erro::ObjetoInexistente {
                                objeto: modelo::IdQualquer::de(*id),
                            })?;
                    novo.codigos_externos = codigos.clone();
                    tx.substituir(*id, novo)?;
                }
                for (id, codigos) in &plano.itens {
                    let mut novo =
                        tx.obter(*id)
                            .cloned()
                            .ok_or(modelo::Erro::ObjetoInexistente {
                                objeto: modelo::IdQualquer::de(*id),
                            })?;
                    novo.codigos_externos = codigos.clone();
                    tx.substituir(*id, novo)?;
                }
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        let n = plano.resumo.mudam;
        self.mensagem = format!(
            "Códigos dos fornecedores atualizados: {n} {}.",
            if n == 1 { "item" } else { "itens" }
        );
        Ok(plano.resumo)
    }

    /// As trocas que a atualização faria, sem mudar nada. Só entra o item do projeto que está no
    /// catálogo, com código em outro sistema diferente, e com a mesma medida.
    fn planejar_codigos(&self, catalogo: &CatalogoDaEmpresa) -> Plano {
        let mut plano = Plano::default();
        for (id, m) in self.projeto.materiais().iter() {
            let Some(do_catalogo) = catalogo.material(&m.codigo) else {
                continue;
            };
            if m.codigos_externos == do_catalogo.codigos_externos {
                continue;
            }
            if !mesma_medida_material(m, do_catalogo) {
                plano.resumo.com_outra_medida += 1;
                continue;
            }
            plano.resumo.mudam += 1;
            if perde_codigo(&m.codigos_externos, &do_catalogo.codigos_externos) {
                plano.resumo.perdem_codigo += 1;
            }
            plano
                .materiais
                .push((id, do_catalogo.codigos_externos.clone()));
        }
        for (id, i) in self.projeto.itens_ferragem().iter() {
            let Some(do_catalogo) = catalogo.item(&i.codigo) else {
                continue;
            };
            if i.codigos_externos == do_catalogo.codigos_externos {
                continue;
            }
            if !mesma_medida_ferragem(i, do_catalogo) {
                plano.resumo.com_outra_medida += 1;
                continue;
            }
            plano.resumo.mudam += 1;
            if perde_codigo(&i.codigos_externos, &do_catalogo.codigos_externos) {
                plano.resumo.perdem_codigo += 1;
            }
            plano.itens.push((id, do_catalogo.codigos_externos.clone()));
        }
        plano
    }
}
