//! O painel da chapa livre na sessão (E1): material e veio. Cada ação é **um passo de desfazer**.
//! Os dados e as contas puras estão em [`crate::chapa_livre`].
//!
//! Chapa livre é a de um móvel **sem receita**. O painel da peça (com receita) não passa por aqui.

use modelo::{Borda, CODIGO_A_DEFINIR_DESENHO, Chapa, Id, Material, Movel, Transformacao, Veio};

use super::Sessao;
use crate::chapa_livre::{
    MaterialDaChapaLivre, PainelDaChapaLivre, ResultadoDaChapaLivre, fita_combina,
    material_tem_veio, medidas, mesma_espessura, nome_da_chapa, titulo, veio_ao_trocar,
    veio_girado,
};
use crate::movel::ErroEdicao;
use crate::peca::Comum;
use crate::selecao::{Contexto, Item};
use crate::virar_chapa::texto_da_medida;

const NOME_DO_PASSO_TROCAR: &str = "Trocar material da chapa";
const NOME_DO_PASSO_GIRAR: &str = "Girar o veio";
const NOME_DO_PASSO_FITA: &str = "Fita na borda";

fn recusa(m: impl Into<String>) -> ErroEdicao {
    ErroEdicao::DaPeca(m.into())
}

/// O que uma troca grava: as chapas com o valor novo e os provisórios do desenho que podem sair.
struct PlanoDaChapa {
    novas: Vec<(Id<Chapa>, Chapa)>,
    candidatos: Vec<Id<Material>>,
    avisos: Vec<String>,
}

impl Sessao {
    /// As chapas selecionadas de um móvel **sem receita**, em ordem de id. `None` se a seleção não
    /// é de chapas de um móvel livre.
    pub(super) fn chapas_livres_selecionadas(&self) -> Option<(Id<Movel>, Vec<Id<Chapa>>)> {
        let Contexto::Movel(movel) = self.selecao.contexto() else {
            return None;
        };
        if self.projeto.obter(movel)?.receita.is_some() {
            return None;
        }
        let mut ids: Vec<Id<Chapa>> = self
            .selecao
            .itens()
            .filter_map(|item| match item {
                Item::Chapa(id) => self
                    .projeto
                    .obter(id)
                    .filter(|c| c.movel == movel)
                    .map(|_| id),
                _ => None,
            })
            .collect();
        ids.sort();
        (!ids.is_empty()).then_some((movel, ids))
    }

    /// O que o painel "Chapa livre" mostra (`None` se a seleção não é de chapa de móvel sem receita).
    pub fn chapa_livre_do_painel(&self) -> Option<PainelDaChapaLivre> {
        let (movel, ids) = self.chapas_livres_selecionadas()?;
        let chapas: Vec<&Chapa> = ids
            .iter()
            .filter_map(|id| self.projeto.obter(*id))
            .collect();
        // Os da mesma espessura de todas as chapas vêm antes; dentro de cada grupo, por nome.
        let mut materiais: Vec<(bool, MaterialDaChapaLivre)> = self
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.e_chapa() && !m.a_definir())
            .filter_map(|(id, m)| {
                let espessura = m.espessura()?;
                let mesma = chapas
                    .iter()
                    .all(|c| mesma_espessura(espessura, c.espessura));
                let linha = MaterialDaChapaLivre {
                    id,
                    nome: m.nome.clone(),
                    espessura,
                    muda_espessura: !mesma,
                };
                Some((!mesma, linha))
            })
            .collect();
        materiais.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.nome.cmp(&b.1.nome)));
        Some(PainelDaChapaLivre {
            movel,
            titulo: titulo(&chapas),
            medidas: medidas(&chapas),
            material: Comum::de(chapas.iter().map(|c| Some(c.material))),
            espessura: Comum::de(chapas.iter().map(|c| Some(c.espessura))),
            a_definir: chapas
                .iter()
                .filter(|c| {
                    self.projeto
                        .obter(c.material)
                        .is_some_and(|m| m.a_definir())
                })
                .count(),
            materiais: materiais.into_iter().map(|(_, m)| m).collect(),
            veio: Comum::de(chapas.iter().map(|c| Some(c.veio))),
            pode_girar: chapas.iter().any(|c| {
                self.projeto
                    .obter(c.material)
                    .is_some_and(material_tem_veio)
            }),
            fitas: Borda::TODAS.map(|b| Comum::de(chapas.iter().map(|c| Some(c.fitas.obter(b))))),
            opcoes_de_fita: self.opcoes_de_fita(&chapas),
            chapas: ids,
        })
    }

    /// Troca o material de todas as chapas livres selecionadas, num passo só. A face principal fica
    /// onde estava (a espessura nova é a do material). Recusa tudo o que não vale; nesse caso nada muda.
    pub fn trocar_material_da_chapa_livre(
        &mut self,
        material: Id<Material>,
    ) -> Result<ResultadoDaChapaLivre, ErroEdicao> {
        let plano = match self.planejar_troca(material) {
            Ok(Some(plano)) => plano,
            Ok(None) => {
                self.mensagem = "As chapas já estão com esse material; nada foi mudado.".to_owned();
                return Ok(ResultadoDaChapaLivre::default());
            }
            Err(erro) => return self.recusar_chapa(erro),
        };
        let PlanoDaChapa {
            novas,
            candidatos,
            avisos,
        } = plano;
        if let Err(erro) = self.aplicar_chapas(NOME_DO_PASSO_TROCAR, novas, candidatos) {
            return self.recusar_chapa(erro);
        }
        let mut mensagem = "Material trocado.".to_owned();
        for aviso in &avisos {
            mensagem.push(' ');
            mensagem.push_str(aviso);
        }
        self.mensagem = mensagem;
        Ok(ResultadoDaChapaLivre {
            mudou: true,
            avisos,
        })
    }

    /// Gira o veio das chapas com material com veio: Comprimento e Largura trocam; veios diferentes
    /// viram Comprimento. Um passo só; nada muda se nenhuma chapa muda.
    pub fn girar_veio_da_chapa_livre(&mut self) -> Result<ResultadoDaChapaLivre, ErroEdicao> {
        let novas = match self.planejar_giro() {
            Ok(novas) => novas,
            Err(erro) => return self.recusar_chapa(erro),
        };
        if novas.is_empty() {
            self.mensagem = "O veio já está assim; nada foi mudado.".to_owned();
            return Ok(ResultadoDaChapaLivre::default());
        }
        if let Err(erro) = self.aplicar_chapas(NOME_DO_PASSO_GIRAR, novas, Vec::new()) {
            return self.recusar_chapa(erro);
        }
        self.mensagem = "Veio girado.".to_owned();
        Ok(ResultadoDaChapaLivre {
            mudou: true,
            avisos: Vec::new(),
        })
    }

    /// Põe (ou tira, com `None`) a fita nas bordas dadas, em todas as chapas livres selecionadas, num passo só.
    /// Fita que não é material de fita recusa; se nenhuma borda muda, nada é gravado.
    pub fn definir_fita_da_chapa_livre(
        &mut self,
        bordas: &[Borda],
        fita: Option<Id<Material>>,
    ) -> Result<ResultadoDaChapaLivre, ErroEdicao> {
        let novas = match self.planejar_fita(bordas, fita) {
            Ok(novas) if novas.is_empty() => {
                self.mensagem = "As bordas já estão com essa fita; nada foi mudado.".to_owned();
                return Ok(ResultadoDaChapaLivre::default());
            }
            Ok(novas) => novas,
            Err(erro) => return self.recusar_chapa(erro),
        };
        if let Err(erro) = self.aplicar_chapas(NOME_DO_PASSO_FITA, novas, Vec::new()) {
            return self.recusar_chapa(erro);
        }
        self.mensagem = "Fita trocada.".to_owned();
        Ok(ResultadoDaChapaLivre {
            mudou: true,
            avisos: Vec::new(),
        })
    }

    /// Confere a fita e monta as chapas que mudam de fita (vazio: nenhuma muda). Não muda o projeto.
    fn planejar_fita(
        &self,
        bordas: &[Borda],
        fita: Option<Id<Material>>,
    ) -> Result<Vec<(Id<Chapa>, Chapa)>, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let (_, ids) = self
            .chapas_livres_selecionadas()
            .ok_or_else(|| recusa("nenhuma chapa livre selecionada"))?;
        if let Some(id) = fita {
            let Some(mat) = self.projeto.obter(id) else {
                return Err(recusa("o material escolhido não existe mais"));
            };
            if !mat.e_fita() {
                return Err(recusa(format!("«{}» não é fita", mat.nome)));
            }
        }
        let mut novas = Vec::new();
        for id in ids {
            let Some(c) = self.projeto.obter(id) else {
                continue;
            };
            let mut nova = c.clone();
            for borda in bordas {
                nova.fitas.definir(*borda, fita);
            }
            if nova != *c {
                novas.push((id, nova));
            }
        }
        Ok(novas)
    }

    /// Os materiais de fita para as chapas: primeiro os que combinam com o material delas, por nome.
    fn opcoes_de_fita(&self, chapas: &[&Chapa]) -> Vec<(Id<Material>, String)> {
        let codigos: Vec<&str> = chapas
            .iter()
            .filter_map(|c| self.projeto.obter(c.material).map(|m| m.codigo.as_str()))
            .collect();
        let mut opcoes: Vec<(bool, Id<Material>, String)> = self
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.e_fita())
            .map(|(id, m)| (!fita_combina(m, &codigos), id, m.nome.clone()))
            .collect();
        opcoes.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        opcoes.into_iter().map(|(_, id, nome)| (id, nome)).collect()
    }

    /// Recusa uma ação do painel: a frase vai para a mensagem e o erro volta. Nada muda.
    fn recusar_chapa<T>(&mut self, erro: ErroEdicao) -> Result<T, ErroEdicao> {
        self.mensagem = format!("Não foi possível mudar a chapa: {erro}");
        Err(erro)
    }

    /// Confere a troca e monta o que ela grava (`None`: nada muda). Não muda o projeto.
    fn planejar_troca(&self, material: Id<Material>) -> Result<Option<PlanoDaChapa>, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let (_, ids) = self
            .chapas_livres_selecionadas()
            .ok_or_else(|| recusa("nenhuma chapa livre selecionada"))?;
        let Some(mat) = self.projeto.obter(material) else {
            return Err(recusa("o material escolhido não existe mais"));
        };
        if !mat.e_chapa() {
            return Err(recusa(format!("«{}» não é material de chapa", mat.nome)));
        }
        if mat.a_definir() {
            return Err(recusa(format!(
                "«{}» é um material a definir: escolha um material de verdade",
                mat.nome
            )));
        }
        let Some(espessura) = mat.espessura() else {
            return Err(recusa(format!("«{}» não tem espessura", mat.nome)));
        };
        let com_veio = material_tem_veio(mat);
        let mut novas = Vec::new();
        let mut materiais_antigos = Vec::new();
        let mut espessuras_antigas = Vec::new();
        for id in ids {
            let Some(c) = self.projeto.obter(id) else {
                continue;
            };
            let mut nova = c.clone();
            if c.espessura != espessura {
                if !c.usinagens.is_empty() {
                    return Err(recusa(format!(
                        "A peça «{}» tem usinagem: troque por um material da mesma espessura.",
                        nome_da_chapa(c)
                    )));
                }
                // A face principal fica em z = espessura: a posição leva a diferença para o eixo
                // local z, e a face de cima não sai do lugar.
                let diferenca_mm = f64::from(c.espessura.um() - espessura.um()) / 1000.0;
                nova.posicao = c
                    .posicao
                    .compor(&Transformacao::translacao(0.0, 0.0, diferenca_mm));
                nova.espessura = espessura;
                espessuras_antigas.push(c.espessura);
            }
            nova.material = material;
            nova.veio = veio_ao_trocar(c.veio, com_veio);
            if nova != *c {
                materiais_antigos.push(c.material);
                novas.push((id, nova));
            }
        }
        if novas.is_empty() {
            return Ok(None);
        }
        let mut avisos = Vec::new();
        if let Some(&primeira) = espessuras_antigas.first() {
            avisos.push(if espessuras_antigas.iter().all(|e| *e == primeira) {
                format!(
                    "A espessura passou de {} para {} mm; as peças vizinhas não acompanham.",
                    texto_da_medida(primeira),
                    texto_da_medida(espessura)
                )
            } else {
                format!(
                    "A espessura passou para {} mm nas chapas selecionadas; as peças vizinhas não acompanham.",
                    texto_da_medida(espessura)
                )
            });
        }
        // Só sai o provisório do desenho que as chapas usavam: o que ninguém mais cita é tirado na transação.
        materiais_antigos.sort();
        materiais_antigos.dedup();
        let candidatos = materiais_antigos
            .into_iter()
            .filter(|id| {
                self.projeto
                    .obter(*id)
                    .is_some_and(|m| m.codigo == CODIGO_A_DEFINIR_DESENHO)
            })
            .collect();
        Ok(Some(PlanoDaChapa {
            novas,
            candidatos,
            avisos,
        }))
    }

    /// Confere o giro e monta as chapas que mudam de veio. Não muda o projeto.
    fn planejar_giro(&self) -> Result<Vec<(Id<Chapa>, Chapa)>, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let (_, ids) = self
            .chapas_livres_selecionadas()
            .ok_or_else(|| recusa("nenhuma chapa livre selecionada"))?;
        let com_veio: Vec<(Id<Chapa>, &Chapa)> = ids
            .into_iter()
            .filter_map(|id| self.projeto.obter(id).map(|c| (id, c)))
            .filter(|(_, c)| {
                self.projeto
                    .obter(c.material)
                    .is_some_and(material_tem_veio)
            })
            .collect();
        let Some(&(_, primeira)) = com_veio.first() else {
            return Err(recusa("nenhuma chapa selecionada tem material com veio"));
        };
        let alvo = if com_veio.iter().all(|(_, c)| c.veio == primeira.veio) {
            veio_girado(primeira.veio)
        } else {
            Veio::Comprimento
        };
        Ok(com_veio
            .into_iter()
            .filter(|(_, c)| c.veio != alvo)
            .map(|(id, c)| {
                let mut nova = c.clone();
                nova.veio = alvo;
                (id, nova)
            })
            .collect())
    }

    /// Grava as chapas novas e tira os provisórios do desenho que ficaram sem uso, numa transação
    /// só: um passo de desfazer.
    fn aplicar_chapas(
        &mut self,
        nome: &str,
        novas: Vec<(Id<Chapa>, Chapa)>,
        candidatos: Vec<Id<Material>>,
    ) -> Result<(), ErroEdicao> {
        let ((), registro) = self
            .projeto
            .transacao(nome, |tx| {
                for (id, nova) in &novas {
                    tx.alterar(*id, |c: &mut Chapa| *c = nova.clone())?;
                }
                let usados = tx.projeto().materiais_referenciados();
                for id_mat in candidatos.iter().filter(|id| !usados.contains(*id)) {
                    tx.remover(*id_mat)?;
                }
                Ok(())
            })
            .map_err(|erro| recusa(erro.to_string()))?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }
}
