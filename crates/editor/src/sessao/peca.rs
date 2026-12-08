//! O painel da peça na sessão (PR C): o que ele mostra da seleção e as ações dele, cada uma
//! **um passo de desfazer** por [`Sessao::editar_movel`]. As contas estão em [`crate::peca`].
//!
//! # A seleção
//!
//! O painel vale quando a seleção está no contexto de um móvel com receita (a elevação e o 3D
//! compartilham a seleção) e tem uma ou mais chapas **geradas pela receita** dele. Com uma peça
//! só, ela é a dos campos; com várias, os campos mostram o valor comum ([`Comum`]) e ficam
//! vazios onde diverge. A seleção é um conjunto, **sem ordem de escolha**: a "principal"
//! ([`PainelDaPeca::principal`]) é a de menor id (estável, mas sem relação com a ordem em que a
//! pessoa clicou), e só o título e o aviso de espessura olham para ela.
//!
//! # Quem age em quem
//!
//! - Enter num campo ([`Sessao::aplicar_no_painel_da_peca`]), a lista de materiais
//!   ([`Sessao::trocar_material_da_peca`]), "Aplicar às selecionadas (N)"
//!   ([`Sessao::aplicar_as_selecionadas_do_painel`], que reaplica o último pedido) e "Colar
//!   material" ([`Sessao::colar_material`], colar é pôr na seleção): em **todas** as peças da
//!   receita selecionadas, **num passo só**. A peça a que o campo não se aplica (profundidade
//!   numa porta) é pulada e a frase diz quantas ([`ResultadoDaPeca::aviso`]); a que recusa por
//!   regra (a profundidade não cabe na caixa) faz o pedido todo ser recusado, sem mudar nada.
//! - "Copiar material" ([`Sessao::copiar_material_da_peca`]) só vale quando as peças têm o mesmo
//!   material; senão recusa.
//! - "Voltar ao calculado" ([`Sessao::voltar_ao_calculado`]): na peça única; com várias, o das
//!   selecionadas ([`Sessao::voltar_ao_calculado_das_selecionadas`]).
//! - "Desfazer este ajuste" ([`Sessao::desfazer_ajuste`]), um passo.
//!
//! # A marca
//!
//! [`Sessao::chapas_ajustadas`] diz quais chapas do móvel têm ajuste manual (para a marca na
//! elevação e no 3D) e [`Sessao::ajustes_orfaos_do_movel`] lista os órfãos para o painel do
//! móvel, com [`Sessao::apagar_ajustes_orfaos`].

use std::collections::BTreeSet;
use std::sync::Arc;

use modelo::{Ajuste, Alvo, Chapa, Chave, Id, Material, Medida, Movel, Mudanca, Valor};

use super::Sessao;
use crate::movel::{EdicaoDoMovel, ErroEdicao, NaturezaDeAjuste, material_do_movel};
use crate::peca::{
    AVISO_DE_ESPESSURA, AjusteNaLista, AjusteOrfao, CalculadoDoMovel, CampoDaPeca, Comum,
    PainelDaPeca, PecaDoPainel, PedidoDoPainel, ResultadoDaPeca, frase_da_mudanca, ler_campo,
    lista_de_ajustes, motivo_sem_profundidade, nome_da_peca, papel_e_da_estrutura,
};
use crate::selecao::{Contexto, Item};

/// As chapas selecionadas do móvel em contexto.
struct Selecionadas {
    movel: Id<Movel>,
    /// As geradas pela receita, em ordem de id (a seleção não guarda a ordem de escolha).
    pecas: Vec<(Id<Chapa>, Chave)>,
    /// As outras (manuais).
    fora: usize,
}

/// O pedido já lido (o texto virou medida).
enum Lido {
    Material(Id<Material>),
    Medida(CampoDaPeca, Medida),
}

/// O que um pedido faz numa peça.
enum Efeito {
    /// O campo não existe nela (porta sem profundidade).
    NaoSeAplica,
    /// Ela já está assim.
    SemMudanca,
    Edicao {
        edicao: EdicaoDoMovel,
        /// A espessura nova de uma peça da estrutura: as vizinhas não acompanham.
        aviso_de_espessura: bool,
    },
}

fn recusa(m: impl Into<String>) -> ErroEdicao {
    ErroEdicao::DaPeca(m.into())
}

impl Sessao {
    /// O móvel como a receita o gera **sem ajustes** (as peças, os planos da caixa) e as posições
    /// dos ajustes órfãos, guardado com a chave `(versão do projeto, móvel)`. `None` se o móvel
    /// não existe, é livre ou o motor não consegue gerá-lo.
    pub(crate) fn calculado_do_movel(&mut self, movel: Id<Movel>) -> Option<Arc<CalculadoDoMovel>> {
        let chave = (self.versao_do_projeto, movel);
        if let Some((c, v)) = &self.calculado_em_cache
            && *c == chave
        {
            return Some(Arc::clone(v));
        }
        let m = self.projeto.obter(movel)?.clone();
        m.receita.as_ref()?;
        let mut sem_ajustes = m.clone();
        sem_ajustes.ajustes.clear();
        let pura = self.simular(movel, &sem_ajustes)?;
        let orfaos = self.simular(movel, &m)?.ajustes_orfaos;
        let calculado = Arc::new(CalculadoDoMovel::novo(&pura, orfaos, m.receita.as_ref()?));
        self.calculado_em_cache = Some((chave, Arc::clone(&calculado)));
        Some(calculado)
    }

    fn selecionadas_do_painel(&self) -> Option<Selecionadas> {
        let Contexto::Movel(movel) = self.selecao.contexto() else {
            return None;
        };
        self.projeto.obter(movel)?.receita.as_ref()?;
        let mut pecas = Vec::new();
        let mut fora = 0;
        for item in self.selecao.itens() {
            let Item::Chapa(id) = item else {
                continue;
            };
            let Some(chapa) = self.projeto.obter(id).filter(|c| c.movel == movel) else {
                continue;
            };
            match chapa.chave() {
                Some(k) => pecas.push((id, k.clone())),
                None => fora += 1,
            }
        }
        (!pecas.is_empty()).then_some(Selecionadas { movel, pecas, fora })
    }

    fn nome_do_material(&self, id: Id<Material>) -> String {
        self.projeto
            .obter(id)
            .map_or_else(|| "material removido".to_owned(), |m| m.nome.clone())
    }

    /// O que o painel "Peça selecionada" mostra (`None` se a seleção não tem chapa gerada pela
    /// receita do móvel em contexto: o painel fica fechado). Lê o motor uma vez por mudança do
    /// projeto.
    pub fn pecas_do_painel(&mut self) -> Option<PainelDaPeca> {
        let sel = self.selecionadas_do_painel()?;
        let calc = self.calculado_do_movel(sel.movel)?;
        let movel = self.projeto.obter(sel.movel)?;
        let trechos = movel.receita.as_ref().map_or(1, |r| r.trechos.len());
        let nome_do_material = |id: Id<Material>| self.nome_do_material(id);
        let mut pecas = Vec::with_capacity(sel.pecas.len());
        for (id, chave) in &sel.pecas {
            let chapa = self.projeto.obter(*id)?;
            let em_y = calc.medidas_em_y(chave, chapa);
            let aviso_de_espessura = (papel_e_da_estrutura(&chave.papel)
                && calc
                    .pecas
                    .get(chave)
                    .is_some_and(|c| c.espessura != chapa.espessura))
            .then_some(AVISO_DE_ESPESSURA);
            pecas.push(PecaDoPainel {
                chapa: *id,
                chave: chave.clone(),
                nome: chapa
                    .nome
                    .clone()
                    .unwrap_or_else(|| nome_da_peca(chave, trechos)),
                comprimento: chapa.comprimento,
                largura: chapa.largura,
                espessura: chapa.espessura,
                material: chapa.material,
                nome_do_material: nome_do_material(chapa.material),
                material_calculado: calc.pecas.get(chave).map(|c| c.material),
                motivo_sem_profundidade: em_y
                    .is_none()
                    .then(|| motivo_sem_profundidade(&chave.papel)),
                ajustes: lista_de_ajustes(chave, &movel.ajustes, em_y.as_ref(), &nome_do_material),
                em_y,
                aviso_de_espessura,
            });
        }
        let titulo = match pecas.as_slice() {
            [so] => so.nome.clone(),
            todas => format!("{} peças", todas.len()),
        };
        let mut materiais: Vec<_> = self
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.e_chapa())
            .filter_map(|(id, _)| material_do_movel(&self.projeto, id))
            .collect();
        // Por nome (o mapa do projeto vem em ordem de id, que não diz nada à pessoa).
        materiais.sort_by_cached_key(|m| (m.nome.to_lowercase(), m.id));
        let material_copiado = self
            .material_copiado
            .and_then(|id| material_do_movel(&self.projeto, id));
        let por_campo =
            |campo: CampoDaPeca| Comum::de(pecas.iter().map(|p| p.em_y.map(|y| y.valor(campo))));
        Some(PainelDaPeca {
            movel: sel.movel,
            titulo,
            material: Comum::de(pecas.iter().map(|p| Some(p.material))),
            espessura: Comum::de(pecas.iter().map(|p| Some(p.espessura))),
            profundidade: por_campo(CampoDaPeca::Profundidade),
            recuo_frontal: por_campo(CampoDaPeca::RecuoFrontal),
            recuo_do_fundo: por_campo(CampoDaPeca::RecuoDoFundo),
            materiais,
            material_copiado,
            aviso_de_espessura: pecas[0].aviso_de_espessura,
            tem_ajuste: pecas.iter().any(|p| !p.ajustes.is_empty()),
            fora_da_receita: sel.fora,
            pecas,
        })
    }

    /// Enter num campo de medida do painel: grava em **todas** as peças da receita selecionadas o
    /// `campo` com o texto digitado ("72cm", "20"), como ajuste relativo ao calculado, num passo
    /// de desfazer. A peça já assim não gera passo ([`ResultadoDaPeca::mudou`] falso). Recusa,
    /// sem mudar nada, com a frase: texto que não é medida, profundidade zero ou abaixo de
    /// 50 mm, recuo negativo, recuos que passam a profundidade da caixa, peça sem esse campo.
    pub fn aplicar_no_painel_da_peca(
        &mut self,
        campo: CampoDaPeca,
        texto: &str,
    ) -> Result<ResultadoDaPeca, ErroEdicao> {
        self.aplicar_pedido(&PedidoDoPainel::Campo(campo, texto.to_owned()))
    }

    /// Troca o material de **todas** as peças da receita selecionadas, num passo só (um ajuste
    /// de material; o do calculado tira o ajuste). A espessura passa a ser a do material novo; o
    /// aviso de espessura (só se a nova não é a calculada) vem em [`ResultadoDaPeca::aviso`].
    pub fn trocar_material_da_peca(
        &mut self,
        material: Id<Material>,
    ) -> Result<ResultadoDaPeca, ErroEdicao> {
        self.aplicar_pedido(&PedidoDoPainel::Material(material))
    }

    /// "Aplicar às selecionadas (N)": reaplica o pedido (material ou campo com o texto) em
    /// **todas** as peças da receita selecionadas, num passo só (o mesmo que Enter e a lista de
    /// materiais fazem). Ver o módulo para as peças puladas e as recusas.
    pub fn aplicar_as_selecionadas_do_painel(
        &mut self,
        pedido: PedidoDoPainel,
    ) -> Result<ResultadoDaPeca, ErroEdicao> {
        self.aplicar_pedido(&pedido)
    }

    /// "Copiar material": guarda o material das peças selecionadas na área de transferência da
    /// sessão (não a do sistema) e o devolve. Só vale quando todas têm o **mesmo** material;
    /// senão recusa, com a frase.
    pub fn copiar_material_da_peca(&mut self) -> Result<Id<Material>, ErroEdicao> {
        let Some(sel) = self.selecionadas_do_painel() else {
            return self.recusar_peca(recusa("nenhuma peça da receita selecionada"));
        };
        let mut materiais = Vec::with_capacity(sel.pecas.len());
        for (id, _) in &sel.pecas {
            match self.projeto.obter(*id) {
                Some(c) => materiais.push(Some(c.material)),
                None => return self.recusar_peca(recusa("a peça não existe mais")),
            }
        }
        let Comum::Igual(material) = Comum::de(materiais) else {
            return self.recusar_peca(recusa(
                "as peças selecionadas têm materiais diferentes: escolha peças do mesmo \
                 material para copiar",
            ));
        };
        self.material_copiado = Some(material);
        self.mensagem = format!("Material copiado: {}", self.nome_do_material(material));
        Ok(material)
    }

    /// O material na área de transferência da sessão, se ainda está no projeto.
    pub fn material_copiado(&self) -> Option<Id<Material>> {
        self.material_copiado
            .filter(|id| self.projeto.obter(*id).is_some())
    }

    /// "Colar material": o material copiado em **todas** as peças da receita selecionadas, num
    /// passo só. Recusa, com frase, se nada foi copiado.
    pub fn colar_material(&mut self) -> Result<ResultadoDaPeca, ErroEdicao> {
        let Some(material) = self.material_copiado() else {
            return self.recusar_peca(recusa(
                "nenhum material copiado: use Copiar material numa peça antes de colar",
            ));
        };
        self.aplicar_pedido(&PedidoDoPainel::Material(material))
    }

    /// "Desfazer este ajuste": tira da peça os ajustes de uma linha da lista, num passo só. Se a
    /// lista de ajustes do móvel mudou desde que a linha foi montada, recusa sem mudar nada.
    pub fn desfazer_ajuste(
        &mut self,
        linha: &AjusteNaLista,
    ) -> Result<crate::ResultadoDaEdicao, ErroEdicao> {
        let Some(sel) = self.selecionadas_do_painel() else {
            return self.recusar_peca(recusa("nenhuma peça da receita selecionada"));
        };
        // Só tira se a lista ainda tem exatamente o que a linha mostrava.
        self.editar_movel(sel.movel, linha.edicao_de_desfazer())
    }

    fn tem_ajuste_a_voltar(&self, movel: Id<Movel>, chave: &Chave) -> bool {
        let a = Alvo::Chapa(chave.clone());
        self.projeto
            .obter(movel)
            .is_some_and(|m| m.ajustes.iter().any(|x| x.alvo == a))
    }

    /// "Voltar ao calculado": tira todos os ajustes da peça **principal**, num passo só. Recusa
    /// se ela não tem nenhum.
    pub fn voltar_ao_calculado(&mut self) -> Result<crate::ResultadoDaEdicao, ErroEdicao> {
        let Some(sel) = self.selecionadas_do_painel() else {
            return self.recusar_peca(recusa("nenhuma peça da receita selecionada"));
        };
        let chave = sel.pecas[0].1.clone();
        if !self.tem_ajuste_a_voltar(sel.movel, &chave) {
            return self.recusar_peca(recusa("a peça já está como a receita a calcula"));
        }
        self.editar_movel(
            sel.movel,
            EdicaoDoMovel::RemoverAjustesDaPeca { alvo: chave },
        )
    }

    /// "Voltar ao calculado" de **todas** as peças da receita selecionadas que têm ajuste, num
    /// passo só. Recusa se nenhuma tem.
    pub fn voltar_ao_calculado_das_selecionadas(
        &mut self,
    ) -> Result<crate::ResultadoDaEdicao, ErroEdicao> {
        let Some(sel) = self.selecionadas_do_painel() else {
            return self.recusar_peca(recusa("nenhuma peça da receita selecionada"));
        };
        let mut edicoes: Vec<EdicaoDoMovel> = sel
            .pecas
            .iter()
            .filter(|(_, k)| self.tem_ajuste_a_voltar(sel.movel, k))
            .map(|(_, k)| EdicaoDoMovel::RemoverAjustesDaPeca { alvo: k.clone() })
            .collect();
        let edicao = match edicoes.len() {
            0 => {
                return self.recusar_peca(recusa(
                    "as peças selecionadas já estão como a receita as calcula",
                ));
            }
            1 => edicoes.remove(0),
            _ => EdicaoDoMovel::LoteDeAjustes(edicoes),
        };
        self.editar_movel(sel.movel, edicao)
    }

    /// As chapas do móvel com ajuste manual (de qualquer tipo), para a marca na elevação e no
    /// 3D. A legenda é [`LEGENDA_DA_MARCA`](crate::peca::LEGENDA_DA_MARCA).
    pub fn chapas_ajustadas(&self, movel: Id<Movel>) -> Vec<Id<Chapa>> {
        let Some(m) = self.projeto.obter(movel) else {
            return Vec::new();
        };
        let chaves: BTreeSet<&Chave> = m
            .ajustes
            .iter()
            .filter_map(|a| match &a.alvo {
                Alvo::Chapa(k) => Some(k),
                Alvo::Ferragem(_) => None,
            })
            .collect();
        if chaves.is_empty() {
            return Vec::new();
        }
        self.projeto
            .chapas_do_movel(movel)
            .filter(|(_, c)| c.chave().is_some_and(|k| chaves.contains(k)))
            .map(|(id, _)| id)
            .collect()
    }

    /// Os ajustes do móvel cujo alvo o motor não gera mais (a peça sumiu: o móvel mudou de
    /// medida ou perdeu o vão). Ficam guardados e voltam a valer se a peça reaparecer; o painel
    /// do móvel os lista com o botão [`Sessao::apagar_ajustes_orfaos`].
    pub fn ajustes_orfaos_do_movel(&mut self, movel: Id<Movel>) -> Vec<AjusteOrfao> {
        let Some(calc) = self.calculado_do_movel(movel) else {
            return Vec::new();
        };
        let Some(m) = self.projeto.obter(movel) else {
            return Vec::new();
        };
        let nome = |id: Id<Material>| self.nome_do_material(id);
        calc.orfaos
            .iter()
            .filter_map(|i| m.ajustes.get(*i).map(|a| (*i, a)))
            .map(|(indice, a)| AjusteOrfao {
                indice,
                alvo: a.alvo.clone(),
                frase: format!(
                    "{} (órfão: {})",
                    frase_da_mudanca(&a.mudanca, None, &nome),
                    a.alvo
                ),
            })
            .collect()
    }

    /// Apaga os ajustes órfãos do móvel, num passo só. Recusa se não há.
    pub fn apagar_ajustes_orfaos(
        &mut self,
        movel: Id<Movel>,
    ) -> Result<crate::ResultadoDaEdicao, ErroEdicao> {
        self.editar_movel(movel, EdicaoDoMovel::RemoverAjustesOrfaos)
    }

    /// Recusa uma ação do painel: a frase vai para a mensagem e o erro volta. Nada muda.
    fn recusar_peca<T>(&mut self, erro: ErroEdicao) -> Result<T, ErroEdicao> {
        self.mensagem = format!("Não foi possível mudar a peça: {erro}");
        Err(erro)
    }

    fn aplicar_pedido(&mut self, pedido: &PedidoDoPainel) -> Result<ResultadoDaPeca, ErroEdicao> {
        match self.montar_edicoes(pedido) {
            Ok(plano) => self.executar(plano),
            Err(e) => self.recusar_peca(e),
        }
    }

    /// Confere o pedido contra todas as peças e monta as edições, sem mudar nada.
    fn montar_edicoes(&mut self, pedido: &PedidoDoPainel) -> Result<Plano, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let sel = self
            .selecionadas_do_painel()
            .ok_or_else(|| recusa("nenhuma peça da receita selecionada"))?;
        let lido = match pedido {
            PedidoDoPainel::Material(id) => Lido::Material(*id),
            PedidoDoPainel::Campo(campo, texto) => Lido::Medida(*campo, ler_campo(*campo, texto)?),
        };
        let calc = self
            .calculado_do_movel(sel.movel)
            .ok_or_else(|| recusa("o motor não consegue gerar o móvel agora"))?;
        let movel = self
            .projeto
            .obter(sel.movel)
            .ok_or(ErroEdicao::MovelInexistente)?;
        let trechos = movel.receita.as_ref().map_or(1, |r| r.trechos.len());
        let alvos = &sel.pecas[..];
        let mut plano = Plano {
            movel: sel.movel,
            total: alvos.len(),
            puladas: 0,
            aviso_de_espessura: false,
            edicoes: Vec::new(),
            campo: match &lido {
                Lido::Medida(c, _) => c.nome(),
                Lido::Material(_) => "material",
            },
        };
        for (id, chave) in alvos {
            let chapa = self
                .projeto
                .obter(*id)
                .ok_or_else(|| recusa("a peça não existe mais"))?;
            let efeito = self
                .efeito_na_peca(&movel.ajustes, &calc, chave, chapa, &lido)
                .map_err(|e| match e {
                    ErroEdicao::DaPeca(frase) if alvos.len() > 1 => recusa(format!(
                        "{}: {frase}; nada foi mudado",
                        chapa
                            .nome
                            .clone()
                            .unwrap_or_else(|| nome_da_peca(chave, trechos))
                    )),
                    outro => outro,
                })?;
            match efeito {
                Efeito::NaoSeAplica => plano.puladas += 1,
                Efeito::SemMudanca => {}
                Efeito::Edicao {
                    edicao,
                    aviso_de_espessura,
                } => {
                    plano.aviso_de_espessura |= aviso_de_espessura;
                    plano.edicoes.push(edicao);
                }
            }
        }
        if plano.puladas == plano.total {
            let motivo = match (&lido, alvos) {
                (Lido::Medida(..), [(id, chave)]) => {
                    let papel = self.projeto.obter(*id).map_or(&chave.papel, |c| &c.papel);
                    format!(
                        "esta peça não tem {}: {}",
                        plano.campo,
                        motivo_sem_profundidade(papel)
                    )
                }
                _ => format!("nenhuma das {} peças tem {}", plano.total, plano.campo),
            };
            return Err(recusa(motivo));
        }
        Ok(plano)
    }

    /// O que o pedido faz numa peça.
    fn efeito_na_peca(
        &self,
        ajustes: &[Ajuste],
        calc: &CalculadoDoMovel,
        chave: &Chave,
        chapa: &Chapa,
        lido: &Lido,
    ) -> Result<Efeito, ErroEdicao> {
        let alvo = Alvo::Chapa(chave.clone());
        let da_peca = || ajustes.iter().filter(|a| a.alvo == alvo);
        let (naturezas, novos) = match lido {
            Lido::Material(id) => {
                let material = self
                    .projeto
                    .obter(*id)
                    .ok_or_else(|| recusa("o material não está no projeto"))?;
                if !material.e_chapa() {
                    return Err(recusa(format!(
                        "o material «{}» não é uma chapa",
                        material.nome
                    )));
                }
                let do_calculado = calc.pecas.get(chave).is_some_and(|c| c.material == *id);
                let novos = if do_calculado {
                    Vec::new()
                } else {
                    vec![Mudanca::Material(*id)]
                };
                (vec![NaturezaDeAjuste::Material], novos)
            }
            Lido::Medida(campo, valor) => {
                let Some(y) = calc.medidas_em_y(chave, chapa) else {
                    return Ok(Efeito::NaoSeAplica);
                };
                let (frente, fundo) = y.nova_faixa(*campo, *valor).map_err(recusa)?;
                let (delta, dy) = y.mudancas_para(frente, fundo);
                // O deslocamento em X e em Z que a peça já tem (de um ajuste à mão) fica.
                let (mut dx, mut dz) = (Medida::ZERO, Medida::ZERO);
                for a in da_peca() {
                    if let Mudanca::Deslocar { dx: x, dz: z, .. } = &a.mudanca {
                        dx += *x;
                        dz += *z;
                    }
                }
                let mut novos = Vec::new();
                if let Some(d) = delta {
                    novos.push(Mudanca::Medida {
                        campo: y.campo,
                        valor: Valor::Somar(d),
                    });
                }
                if dy.is_some() || dx != Medida::ZERO || dz != Medida::ZERO {
                    novos.push(Mudanca::Deslocar {
                        dx,
                        dy: dy.unwrap_or(Medida::ZERO),
                        dz,
                    });
                }
                (
                    vec![
                        NaturezaDeAjuste::Medida(y.campo),
                        NaturezaDeAjuste::Deslocar,
                    ],
                    novos,
                )
            }
        };
        let existentes: Vec<&Mudanca> = da_peca()
            .map(|a| &a.mudanca)
            .filter(|m| NaturezaDeAjuste::da_mudanca(m).is_some_and(|n| naturezas.contains(&n)))
            .collect();
        if existentes.len() == novos.len() && novos.iter().all(|n| existentes.contains(&n)) {
            return Ok(Efeito::SemMudanca);
        }
        // As vizinhas seguem a espessura **calculada**: só avisa se a nova é outra (voltar ao
        // material da receita não avisa).
        let aviso_de_espessura = match lido {
            Lido::Material(id) => {
                papel_e_da_estrutura(&chave.papel)
                    && self
                        .projeto
                        .obter(*id)
                        .and_then(Material::espessura)
                        .zip(calc.pecas.get(chave).map(|c| c.espessura))
                        .is_some_and(|(nova, calculada)| nova != calculada)
            }
            Lido::Medida(..) => false,
        };
        Ok(Efeito::Edicao {
            edicao: EdicaoDoMovel::AjustesDaPeca {
                alvo: chave.clone(),
                naturezas,
                novos,
            },
            aviso_de_espessura,
        })
    }

    /// Grava o plano: uma edição, ou um lote de ajustes (um passo de desfazer).
    fn executar(&mut self, mut plano: Plano) -> Result<ResultadoDaPeca, ErroEdicao> {
        let mut frases = Vec::new();
        if plano.puladas > 0 {
            frases.push(if plano.puladas == 1 {
                format!(
                    "1 de {} peças não tem {}; ficou como estava",
                    plano.total, plano.campo
                )
            } else {
                format!(
                    "{} de {} peças não têm {}; ficaram como estavam",
                    plano.puladas, plano.total, plano.campo
                )
            });
        }
        if plano.aviso_de_espessura {
            frases.push(crate::edicao_movel::capitalizada(AVISO_DE_ESPESSURA));
        }
        let aviso = (!frases.is_empty()).then(|| frases.join(". "));
        let aplicadas = plano.total - plano.puladas;
        let edicao = match plano.edicoes.len() {
            0 => {
                // Todas já estavam assim: nenhum passo.
                self.mensagem = aviso
                    .clone()
                    .unwrap_or_else(|| "A peça já está assim; nada foi mudado".to_owned());
                return Ok(ResultadoDaPeca {
                    aplicadas,
                    puladas: plano.puladas,
                    aviso,
                    ..ResultadoDaPeca::default()
                });
            }
            1 => plano.edicoes.remove(0),
            _ => EdicaoDoMovel::LoteDeAjustes(plano.edicoes),
        };
        let resultado = self.editar_movel(plano.movel, edicao)?;
        if let Some(a) = &aviso {
            self.mensagem = format!("{}. {a}", self.mensagem);
        }
        Ok(ResultadoDaPeca {
            resultado,
            mudou: true,
            aplicadas,
            puladas: plano.puladas,
            aviso,
        })
    }
}

/// O pedido conferido contra todas as peças: as edições a gravar e o que dizer.
struct Plano {
    movel: Id<Movel>,
    total: usize,
    puladas: usize,
    aviso_de_espessura: bool,
    edicoes: Vec<EdicaoDoMovel>,
    campo: &'static str,
}
