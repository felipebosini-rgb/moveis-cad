//! Eletrodomésticos gerados por código na sessão (PR 5): inserir pela receita, alterar a receita
//! (o GLB é trocado e as costas do objeto ficam no lugar) e ler a receita para o painel.
//!
//! O objeto é uma decoração comum (`ObjetoMalha`) com a receita no campo `parametrico`. A inserção
//! e a troca de GLB usam o caminho de importação como decoração (recurso, cena e laudo), sem cache
//! nem formato paralelos. Cada operação é um passo de desfazer só.

use importador::recursos::SemRecursos;
use modelo::{Id, ObjetoMalha, ObjetoParametrico, PontoPlanta, Transformacao};

use super::{ErroImportar, Sessao};
use crate::importacao::ComoEntra;

impl Sessao {
    /// A receita do eletrodoméstico `id`, para o painel. `None` se o objeto não existe ou não é um
    /// eletrodoméstico gerado (decoração comum, ou malha que trocou de arquivo).
    pub fn objeto_parametrico(&self, id: Id<ObjetoMalha>) -> Option<ObjetoParametrico> {
        self.projeto.malhas().obter(id).and_then(|m| m.parametrico)
    }

    /// Insere um eletrodoméstico gerado pela receita, como decoração, **numa transação de desfazer
    /// só** ("Inserir <nome>"). O objeto leva o nome automático, fica selecionado e com a base no
    /// tipo (`objetos::base_inicial_mm`). `posicao`: `Some` põe o centro na planta nesse ponto; `None`
    /// segue a regra da importação (ao lado da obra). Projeto só para leitura recusa.
    pub fn inserir_objeto_parametrico(
        &mut self,
        receita: ObjetoParametrico,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let nome = objetos::nome(&receita);
        let resultado = self.inserir_parametrico_sem_mensagem(receita, posicao, &nome);
        match &resultado {
            Ok(_) => {
                let base = objetos::base_inicial_mm(&receita);
                self.mensagem = if base == 0.0 {
                    format!("Inserido: {nome} (decoração, base no piso)")
                } else {
                    format!(
                        "Inserido: {nome} (decoração, base a {} mm do piso)",
                        crate::importacao::texto_mm(base)
                    )
                };
            }
            Err(e) => self.mensagem = format!("Não foi possível inserir {nome}: {e}"),
        }
        resultado
    }

    /// Altera a receita do eletrodoméstico `id` **numa transação de desfazer só** ("Alterar <nome>").
    /// O GLB é gerado de novo e troca o recurso; o recurso antigo sai se nada mais o usa. As costas do
    /// objeto (o meio da face de trás, na base) não se movem: uma geladeira encostada na parede segue
    /// encostada quando fica mais funda, com qualquer giro. O nome só muda se ainda era o automático.
    /// Receita igual à atual não faz passo nenhum.
    pub fn alterar_objeto_parametrico(
        &mut self,
        id: Id<ObjetoMalha>,
        nova: ObjetoParametrico,
    ) -> Result<(), ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let atual = self.projeto.malhas().obter(id).cloned().ok_or_else(|| {
            ErroImportar::Eletrodomestico("o objeto não existe no projeto".into())
        })?;
        let antiga = atual.parametrico.ok_or_else(|| {
            ErroImportar::Eletrodomestico(format!(
                "{} não é um eletrodoméstico gerado por medida",
                atual.nome
            ))
        })?;
        if antiga == nova {
            return Ok(());
        }
        let nome_automatico_antigo = objetos::nome(&antiga);
        let nome_automatico = objetos::nome(&nova);
        let nome_objeto = if atual.nome == nome_automatico_antigo {
            nome_automatico.clone()
        } else {
            atual.nome.clone()
        };
        let glb =
            objetos::gerar_glb(&nova).map_err(|e| ErroImportar::Eletrodomestico(e.to_string()))?;
        let mut importacao =
            self.preparar_importacao(&glb, &format!("{nome_automatico}.glb"), &SemRecursos)?;
        importacao.definir_nome(nome_automatico.clone());
        let passo = format!("Alterar {nome_objeto}");
        let passo_importacao = format!("Importar {nome_automatico} (alteração de {nome_objeto})");

        // A importação mexe na seleção (o objeto novo fica selecionado) e a malha provisória sai ao
        // final: a seleção de antes volta, para o objeto continuar selecionado na bandeja.
        let selecao_antes = self.selecao.clone();
        let resultado = self.passo_unico(|s| {
            let feito = s.confirmar_sem_mensagem(
                &importacao,
                ComoEntra::Decoracao,
                None,
                Some(&passo_importacao),
            )?;
            let novo_id = feito.decoracao.ok_or_else(|| {
                ErroImportar::Eletrodomestico("a geração não criou a malha".into())
            })?;
            s.trocar_geometria_parametrica(id, novo_id, &antiga, nova, &nome_objeto, &passo)
        });
        self.selecao = selecao_antes;
        self.invalidar_cena();
        match &resultado {
            Ok(()) => self.mensagem = format!("Alterado: {nome_objeto}"),
            Err(e) => self.mensagem = format!("Não foi possível alterar {nome_objeto}: {e}"),
        }
        resultado
    }

    /// Corpo da inserção, sem mensagem. A base vai para `base_inicial_mm`; o passo tem o nome do
    /// objeto. Dentro de [`Sessao::passo_unico`]: a importação e a receita são um passo só.
    fn inserir_parametrico_sem_mensagem(
        &mut self,
        receita: ObjetoParametrico,
        posicao: Option<PontoPlanta>,
        nome: &str,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        let glb = objetos::gerar_glb(&receita)
            .map_err(|e| ErroImportar::Eletrodomestico(e.to_string()))?;
        let mut importacao =
            self.preparar_importacao(&glb, &format!("{nome}.glb"), &SemRecursos)?;
        importacao.definir_nome(nome.to_owned());
        let passo = format!("Inserir {nome}");
        let base = objetos::base_inicial_mm(&receita);
        let id = self.passo_unico(|s| {
            let feito =
                s.confirmar_sem_mensagem(&importacao, ComoEntra::Decoracao, posicao, Some(&passo))?;
            let id = feito.decoracao.ok_or_else(|| {
                ErroImportar::Eletrodomestico("a inserção não criou o eletrodoméstico".into())
            })?;
            s.gravar_no_objeto(&passo, id, |m| {
                m.parametrico = Some(receita);
                m.posicao.translacao[2] += base;
            })?;
            Ok(id)
        })?;
        self.sair_da_edicao_do_movel();
        Ok(id)
    }

    /// Troca a malha de `antigo_id` pela do objeto `novo_id` (recém-importado) e tira este: o recurso,
    /// o laudo e a quarentena passam para o objeto antigo; a receita é `nova`; a posição é a que
    /// mantém as costas no lugar; o recurso antigo sai se nada mais o usa.
    fn trocar_geometria_parametrica(
        &mut self,
        antigo_id: Id<ObjetoMalha>,
        novo_id: Id<ObjetoMalha>,
        antiga: &ObjetoParametrico,
        nova: ObjetoParametrico,
        nome_objeto: &str,
        passo: &str,
    ) -> Result<(), ErroImportar> {
        let antigo = self
            .projeto
            .malhas()
            .obter(antigo_id)
            .cloned()
            .ok_or_else(|| {
                ErroImportar::Eletrodomestico("o objeto não existe no projeto".into())
            })?;
        let novo = self
            .projeto
            .malhas()
            .obter(novo_id)
            .cloned()
            .ok_or_else(|| ErroImportar::Eletrodomestico("a malha nova não existe".into()))?;
        let posicao = posicao_com_costas_no_lugar(&antigo.posicao, antiga, &nova);
        let recurso_anterior = antigo.recurso;
        let ((), registro) = self
            .projeto
            .transacao(passo, |tx| {
                tx.alterar(antigo_id, |m| {
                    m.recurso = novo.recurso;
                    m.mm_por_unidade = novo.mm_por_unidade;
                    m.recurso_original = novo.recurso_original;
                    m.laudo = novo.laudo.clone();
                    m.partes_ocultas = novo.partes_ocultas.clone();
                    m.impressoes_das_partes = novo.impressoes_das_partes.clone();
                    m.quarentena = novo.quarentena.clone();
                    m.partes_em_quarentena = novo.partes_em_quarentena.clone();
                    m.impressoes_das_partes_em_quarentena =
                        novo.impressoes_das_partes_em_quarentena.clone();
                    m.liberado_pela_pessoa = false;
                    m.parametrico = Some(nova);
                    m.posicao = posicao;
                    m.nome = nome_objeto.to_owned();
                })?;
                tx.remover(novo_id)?;
                if recurso_anterior != novo.recurso {
                    let projeto = tx.projeto();
                    let citado_por_malha = projeto.malhas().iter().any(|(_, m)| {
                        m.recurso == recurso_anterior
                            || m.recurso_original == Some(recurso_anterior)
                    });
                    let citado_por_imagem = projeto.materiais().iter().any(|(_, m)| {
                        m.textura == Some(recurso_anterior)
                            || m.aparencia
                                .as_ref()
                                .and_then(|a| a.mapas.as_ref())
                                .is_some_and(|mapas| {
                                    mapas.relevo == Some(recurso_anterior)
                                        || mapas.rugosidade == Some(recurso_anterior)
                                })
                    });
                    if !citado_por_malha
                        && !citado_por_imagem
                        && projeto.recursos().contem(recurso_anterior)
                    {
                        tx.remover(recurso_anterior)?;
                    }
                }
                Ok(())
            })
            .map_err(ErroImportar::Projeto)?;
        self.registrar_passo(registro);
        Ok(())
    }

    /// Uma alteração de um objeto, numa transação com o nome `passo` (fica no histórico como passo).
    fn gravar_no_objeto(
        &mut self,
        passo: &str,
        id: Id<ObjetoMalha>,
        f: impl FnOnce(&mut ObjetoMalha),
    ) -> Result<(), ErroImportar> {
        let ((), registro) = self
            .projeto
            .transacao(passo, |tx| tx.alterar(id, f).map(|_| ()))
            .map_err(ErroImportar::Projeto)?;
        self.registrar_passo(registro);
        Ok(())
    }
}

/// A posição nova do objeto com as costas no lugar: o ponto no meio da face de trás, na base, em
/// coordenadas do mundo, é o mesmo antes e depois. A rotação não muda (o GLB novo é gerado com a
/// mesma orientação). A profundidade é a do eixo Y da receita (a frente fica em −Y).
///
/// No cooktop o vidro também fica no lugar: a base sobe ou desce pela diferença da parte de baixo
/// do vidro entre a receita antiga e a nova (o que muda é o corpo embaixo).
pub(crate) fn posicao_com_costas_no_lugar(
    atual: &Transformacao,
    antiga: &ObjetoParametrico,
    nova: &ObjetoParametrico,
) -> Transformacao {
    let costas_antigas = [0.0, antiga.medida_mm[1] / 2.0, 0.0];
    let costas_novas = [0.0, nova.medida_mm[1] / 2.0, 0.0];
    let no_mundo = atual.aplicar(costas_antigas);
    let deslocamento = atual.aplicar_vetor(costas_novas);
    let mut translacao = [
        no_mundo[0] - deslocamento[0],
        no_mundo[1] - deslocamento[1],
        no_mundo[2] - deslocamento[2],
    ];
    translacao[2] += objetos::recuo_do_vidro_mm(antiga) - objetos::recuo_do_vidro_mm(nova);
    Transformacao {
        translacao,
        rotacao: atual.rotacao,
    }
}
