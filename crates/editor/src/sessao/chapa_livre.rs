//! O painel da chapa livre na sessão (E1): material, veio e fita. Cada ação é **um passo de
//! desfazer**. Os dados e as contas puras estão em [`crate::chapa_livre`].
//!
//! Chapa livre é a de um móvel **sem receita**. O painel da peça (com receita) não passa por aqui.

use catalogo::CatalogoDaEmpresa;
use modelo::{
    Borda, CODIGO_A_DEFINIR_DESENHO, Chapa, Id, Material, Movel, Transformacao, Usinagem, Veio,
};

use super::Sessao;
use crate::chapa_livre::{
    MaterialDaChapaLivre, OrigemDaOpcao, PainelDaChapaLivre, ResultadoDaChapaLivre, fita_combina,
    material_tem_veio, medidas, mesma_espessura, titulo, veio_ao_trocar, veio_girado,
};
use crate::materiais_do_acervo::copia_existente;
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
    /// Se há chapa livre selecionada, ou seja, se o painel da chapa livre aparece. É a pergunta
    /// barata: não monta o painel.
    pub fn tem_chapa_livre_selecionada(&self) -> bool {
        self.chapas_livres_selecionadas().is_some()
    }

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
    /// Entram os materiais do projeto e, com `catalogo`, as chapas e fitas do catálogo que o projeto
    /// ainda não tem (a mesma regra de [`copia_existente`]).
    pub fn chapa_livre_do_painel(
        &self,
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> Option<PainelDaChapaLivre> {
        let (movel, ids) = self.chapas_livres_selecionadas()?;
        let chapas: Vec<&Chapa> = ids
            .iter()
            .filter_map(|id| self.projeto.obter(*id))
            .collect();
        let mut materiais: Vec<(String, OrigemDaOpcao, MaterialDaChapaLivre)> = Vec::new();
        let mut acolher = |origem: OrigemDaOpcao, m: &Material| {
            let Some(espessura) = m.espessura() else {
                return;
            };
            let muda = !chapas
                .iter()
                .all(|c| mesma_espessura(espessura, c.espessura));
            let linha = MaterialDaChapaLivre {
                origem: origem.clone(),
                nome: m.nome.clone(),
                espessura,
                muda_espessura: muda,
            };
            materiais.push((m.nome.to_lowercase(), origem, linha));
        };
        for (id, m) in self.projeto.materiais().iter() {
            if m.e_chapa() && !m.a_definir() {
                acolher(OrigemDaOpcao::Projeto(id), m);
            }
        }
        if let Some(catalogo) = catalogo {
            for m in catalogo.chapas() {
                if !m.a_definir() && copia_existente(self.projeto.materiais(), m).is_none() {
                    acolher(OrigemDaOpcao::Catalogo(m.codigo.clone()), m);
                }
            }
        }
        // Os da mesma espessura de todas as chapas vêm antes; dentro de cada grupo, por nome sem
        // caixa, e por último o projeto antes do catálogo (pelo id ou pelo código).
        materiais.sort_by(|a, b| {
            (a.2.muda_espessura, &a.0, &a.1).cmp(&(b.2.muda_espessura, &b.0, &b.1))
        });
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
            materiais: materiais.into_iter().map(|(_, _, m)| m).collect(),
            veio: Comum::de(chapas.iter().map(|c| Some(c.veio))),
            pode_girar: chapas.iter().any(|c| {
                self.projeto
                    .obter(c.material)
                    .is_some_and(material_tem_veio)
            }),
            fitas: Borda::TODAS.map(|b| Comum::de(chapas.iter().map(|c| Some(c.fitas.obter(b))))),
            opcoes_de_fita: self.opcoes_de_fita(&chapas, catalogo),
            chapas: ids,
        })
    }

    /// Escolhe um material da lista (do projeto ou do catálogo) para as chapas selecionadas. Do
    /// catálogo, a cópia entra no projeto no mesmo passo da troca; se a troca recusa, nada fica.
    pub fn escolher_material_da_chapa_livre(
        &mut self,
        origem: &OrigemDaOpcao,
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> Result<ResultadoDaChapaLivre, ErroEdicao> {
        match origem {
            OrigemDaOpcao::Projeto(id) => self.trocar_material_da_chapa_livre(*id),
            OrigemDaOpcao::Catalogo(codigo) => self.trazer_e_depois(codigo, catalogo, |s, id| {
                s.trocar_material_da_chapa_livre(id)
            }),
        }
    }

    /// Põe a fita escolhida nas bordas dadas (`None` tira). A fita do catálogo entra no projeto no
    /// mesmo passo; se recusa, nada fica.
    pub fn escolher_fita_da_chapa_livre(
        &mut self,
        bordas: &[Borda],
        origem: Option<&OrigemDaOpcao>,
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> Result<ResultadoDaChapaLivre, ErroEdicao> {
        match origem {
            None => self.definir_fita_da_chapa_livre(bordas, None),
            Some(OrigemDaOpcao::Projeto(id)) => self.definir_fita_da_chapa_livre(bordas, Some(*id)),
            Some(OrigemDaOpcao::Catalogo(codigo)) => {
                self.trazer_e_depois(codigo, catalogo, |s, id| {
                    s.definir_fita_da_chapa_livre(bordas, Some(id))
                })
            }
        }
    }

    /// Traz a cópia do catálogo e faz `depois` com ela, num passo só de desfazer. Se `depois` recusa,
    /// a cópia que esta ação trouxe sai também.
    fn trazer_e_depois(
        &mut self,
        codigo: &str,
        catalogo: Option<&CatalogoDaEmpresa>,
        depois: impl FnOnce(&mut Self, Id<Material>) -> Result<ResultadoDaChapaLivre, ErroEdicao>,
    ) -> Result<ResultadoDaChapaLivre, ErroEdicao> {
        let Some(catalogo) = catalogo else {
            return self.recusar_chapa(recusa(format!("o código {codigo:?} não está no catálogo")));
        };
        let acervo = self.acervo();
        self.desfazendo_copias_se_falhar(|s| {
            s.passo_unico(|s| {
                let (id, avisos) =
                    match s.trazer_material_do_catalogo(catalogo, codigo, acervo.as_deref()) {
                        Ok(trazido) => trazido,
                        Err(erro) => return s.recusar_chapa(erro),
                    };
                let mut resultado = depois(s, id)?;
                let mut todos = avisos;
                todos.append(&mut resultado.avisos);
                resultado.avisos = todos;
                Ok(resultado)
            })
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
                let uma = self
                    .chapas_livres_selecionadas()
                    .map_or(0, |(_, ids)| ids.len())
                    == 1;
                self.mensagem = if uma {
                    "A chapa já está com esse material.".to_owned()
                } else {
                    "As chapas já estão com esse material; nada foi mudado.".to_owned()
                };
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

    /// Os materiais de fita para as chapas: primeiro os que combinam com o material delas, depois os
    /// outros, por nome sem caixa; do projeto antes do catálogo (ver `chapa_livre_do_painel`).
    fn opcoes_de_fita(
        &self,
        chapas: &[&Chapa],
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> Vec<(OrigemDaOpcao, String)> {
        let codigos: Vec<&str> = chapas
            .iter()
            .filter_map(|c| self.projeto.obter(c.material).map(|m| m.codigo.as_str()))
            .collect();
        let mut opcoes: Vec<(bool, String, OrigemDaOpcao, String)> = Vec::new();
        // Fita "a definir" não é escolha: nem a do projeto nem a do catálogo entram na lista.
        for (id, m) in self
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.e_fita() && !m.a_definir())
        {
            opcoes.push((
                !fita_combina(m, &codigos),
                m.nome.to_lowercase(),
                OrigemDaOpcao::Projeto(id),
                m.nome.clone(),
            ));
        }
        if let Some(catalogo) = catalogo {
            for m in catalogo.fitas() {
                if !m.a_definir() && copia_existente(self.projeto.materiais(), m).is_none() {
                    opcoes.push((
                        !fita_combina(m, &codigos),
                        m.nome.to_lowercase(),
                        OrigemDaOpcao::Catalogo(m.codigo.clone()),
                        m.nome.clone(),
                    ));
                }
            }
        }
        opcoes.sort_by(|a, b| (a.0, &a.1, &a.2).cmp(&(b.0, &b.1, &b.2)));
        opcoes
            .into_iter()
            .map(|(_, _, origem, nome)| (origem, nome))
            .collect()
    }

    /// Recusa uma ação do painel: a frase do motivo vai para a mensagem e o erro volta. Nada muda.
    fn recusar_chapa<T>(&mut self, erro: ErroEdicao) -> Result<T, ErroEdicao> {
        self.mensagem = erro.to_string();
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
                // Dentro da folga é a mesma espessura: não avisa e não pede usinagem de outra espessura.
                let mesma = mesma_espessura(c.espessura, espessura);
                // Só o recorte atravessa a peça inteira, então ele não depende da espessura.
                let so_recortes = c
                    .usinagens
                    .iter()
                    .all(|u| matches!(u, Usinagem::Recorte { .. }));
                if !mesma && !so_recortes {
                    return Err(recusa(format!(
                        "A peça «{}» tem usinagem: troque por um material da mesma espessura.",
                        c.nome_exibido()
                    )));
                }
                // A face principal fica em z = espessura: a posição leva a diferença para o eixo
                // local z, e a face de cima não sai do lugar.
                let diferenca_mm = f64::from(c.espessura.um() - espessura.um()) / 1000.0;
                nova.posicao = c
                    .posicao
                    .compor(&Transformacao::translacao(0.0, 0.0, diferenca_mm));
                nova.espessura = espessura;
                if !mesma {
                    espessuras_antigas.push(c.espessura);
                }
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
        self.depois_de_mudar_moveis();
        Ok(())
    }
}
