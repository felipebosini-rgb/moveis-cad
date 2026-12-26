//! Eletrodomésticos gerados por código na sessão (PR 5): inserir pela receita, alterar a receita
//! (o GLB é trocado e as costas do objeto ficam no lugar) e ler a receita para o painel.
//!
//! O objeto é uma decoração comum (`ObjetoMalha`) com a receita no campo `parametrico`. A inserção
//! e a troca de GLB usam o caminho de importação como decoração (recurso, cena e laudo), sem cache
//! nem formato paralelos. Cada operação é um passo de desfazer só.

use importador::recursos::SemRecursos;
use modelo::{Ambiente, Id, ObjetoMalha, ObjetoParametrico, PontoPlanta, Transformacao};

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
    /// segue a regra da importação (ao lado da obra). O ambiente é o do cômodo onde cai `posicao`; sem
    /// isso, o primeiro por ordem. Projeto só para leitura recusa.
    pub fn inserir_objeto_parametrico(
        &mut self,
        receita: ObjetoParametrico,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        self.inserir_objeto_parametrico_no_ambiente(receita, posicao, None)
    }

    /// Como [`Sessao::inserir_objeto_parametrico`], com o ambiente da planta na tela (`da_tela`, o de
    /// [`crate::planta::Planta::ambiente_da_tela`]). Ordem: o ambiente do cômodo onde cai `posicao`;
    /// senão `da_tela`; senão o primeiro por ordem (como antes do PR 6, I3).
    pub fn inserir_objeto_parametrico_no_ambiente(
        &mut self,
        receita: ObjetoParametrico,
        posicao: Option<PontoPlanta>,
        da_tela: Option<Id<Ambiente>>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        self.sair_do_modo_antes_de_agir();
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let nome = objetos::nome(&receita);
        let ambiente = self.ambiente_da_insercao(posicao, da_tela);
        let arquivo = format!("{nome}.glb");
        let resultado =
            self.inserir_parametrico_sem_mensagem(receita, posicao, ambiente, &nome, &arquivo);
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

    /// Insere um eletrodoméstico da biblioteca da empresa, pela receita guardada, com o **nome do item** (não o
    /// automático da receita), **numa transação de desfazer só** ("Inserir <nome do item>"). Como
    /// [`Sessao::inserir_objeto_parametrico`] no resto: ambiente pela posição, base no tipo, projeto só para leitura
    /// recusa.
    pub fn inserir_objeto_parametrico_com_nome(
        &mut self,
        receita: ObjetoParametrico,
        nome: &str,
        arquivo: &str,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let ambiente = self.ambiente_da_insercao(posicao, None);
        let base = objetos::base_inicial_mm(&receita);
        let resultado =
            self.inserir_parametrico_sem_mensagem(receita, posicao, ambiente, nome, arquivo);
        self.mensagem = match &resultado {
            Ok(_) if base == 0.0 => {
                format!("Inserido da biblioteca: {nome} (decoração, base no piso)")
            }
            Ok(_) => format!(
                "Inserido da biblioteca: {nome} (decoração, base a {} mm do piso)",
                crate::importacao::texto_mm(base)
            ),
            Err(e) => format!("Não foi possível inserir {nome}: {e}"),
        };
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

    /// O ambiente onde um eletrodoméstico entra: o do cômodo onde cai `posicao` (se o ponto está num
    /// cômodo com ambiente); senão `da_tela`, se existe; senão `None` (o primeiro por ordem, como antes).
    ///
    /// Entre cômodos sobrepostos sob o ponto, vale primeiro o do pavimento da tela (N4) e, dentro dele,
    /// o de menor ordem e código (escolha determinística, não a ordem dos ids). O pavimento da tela é o
    /// do ambiente `da_tela`; ambiente sem nível é do nível mais baixo, como na planta (N3).
    fn ambiente_da_insercao(
        &self,
        posicao: Option<PontoPlanta>,
        da_tela: Option<Id<Ambiente>>,
    ) -> Option<Id<Ambiente>> {
        let ambientes = self.projeto.ambientes();
        let mais_baixo = self.projeto.vista().nivel_mais_baixo();
        let pavimento_da_tela = da_tela
            .and_then(|a| ambientes.obter(a))
            .and_then(|a| a.nivel.or(mais_baixo));
        let do_ponto = posicao.and_then(|p| {
            self.projeto
                .comodos()
                .iter()
                .filter_map(|(_, c)| {
                    let a = c.ambiente?;
                    if !modelo::ponto_no_poligono(p, &c.contorno) {
                        return None;
                    }
                    let amb = ambientes.obter(a)?;
                    let fora_do_pavimento = pavimento_da_tela.is_some_and(|n| c.nivel != n);
                    Some(((fora_do_pavimento, amb.ordem, amb.codigo), a))
                })
                .min_by_key(|(chave, _)| *chave)
                .map(|(_, a)| a)
        });
        do_ponto.or(da_tela).filter(|a| ambientes.contem(*a))
    }

    /// Põe o eletrodoméstico `id` em outro ambiente, **numa transação de desfazer só** ("Mudar ambiente
    /// de <nome>"), pelo mesmo caminho do móvel. Decisão N2 do coordenador: X, Y e giro ficam como estão,
    /// mas a **altura é relativa ao piso do ambiente**, como no móvel. Por isso a translação em Z (a base)
    /// não se mantém na obra: o eletro sobe ou desce com o piso do ambiente novo (lavadora na Sala com a
    /// base a 3000 vai a 6000 na Lavanderia, com piso a 3000). Quem já corrigiu a altura à mão, na
    /// troca, precisa corrigi-la de novo. A mensagem diz a altura nova, relativa ao piso do ambiente.
    /// Recusa ambiente que não existe; se o ambiente já é o dele, não grava nada e devolve `false`.
    pub fn mudar_ambiente_do_eletro(
        &mut self,
        id: Id<ObjetoMalha>,
        ambiente: Id<Ambiente>,
    ) -> Result<bool, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let atual = self.projeto.malhas().obter(id).cloned().ok_or_else(|| {
            ErroImportar::Eletrodomestico("o objeto não existe no projeto".into())
        })?;
        if atual.parametrico.is_none() {
            return Err(ErroImportar::Eletrodomestico(format!(
                "{} não é um eletrodoméstico gerado por medida",
                atual.nome
            )));
        }
        if !self.projeto.ambientes().contem(ambiente) {
            return Err(ErroImportar::Eletrodomestico(
                "o ambiente não existe no projeto".into(),
            ));
        }
        if atual.ambiente == ambiente {
            return Ok(false);
        }
        let passo = format!("Mudar ambiente de {}", atual.nome);
        self.gravar_no_objeto(&passo, id, |m| m.ambiente = ambiente)?;
        self.invalidar_cena();
        // N2: a altura segue relativa ao piso; a mensagem mostra a que ficou.
        self.mensagem = format!(
            "{passo}: base a {} mm do piso do ambiente",
            crate::importacao::texto_mm(atual.posicao.translacao[2])
        );
        Ok(true)
    }

    /// Corpo da inserção, sem mensagem. A base vai para `base_inicial_mm`; o passo tem o nome do
    /// objeto. Dentro de [`Sessao::passo_unico`]: a importação e a receita são um passo só. `ambiente`,
    /// se dado, é o do objeto (o da importação é o primeiro por ordem, e ele é trocado aqui).
    fn inserir_parametrico_sem_mensagem(
        &mut self,
        receita: ObjetoParametrico,
        posicao: Option<PontoPlanta>,
        ambiente: Option<Id<Ambiente>>,
        nome: &str,
        arquivo: &str,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        let glb = objetos::gerar_glb(&receita)
            .map_err(|e| ErroImportar::Eletrodomestico(e.to_string()))?;
        // O nome do arquivo vai para o recurso: pela inserção da biblioteca, leva o código do item (N11), para que
        // guardado de novo o objeto ache de onde veio (crédito e apoio).
        let mut importacao = self.preparar_importacao(&glb, arquivo, &SemRecursos)?;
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
                if let Some(a) = ambiente {
                    m.ambiente = a;
                }
                m.parametrico = Some(receita);
                // A malha é a gerada pelo programa: não tem arquivo recebido.
                m.arquivo_original = None;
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
        let original_anterior = antigo.recurso_original;
        let ((), registro) = self
            .projeto
            .transacao(passo, |tx| {
                tx.alterar(antigo_id, |m| {
                    m.recurso = novo.recurso;
                    m.mm_por_unidade = novo.mm_por_unidade;
                    m.recurso_original = novo.recurso_original;
                    // A malha virou a gerada pelo programa: não tem arquivo recebido.
                    m.arquivo_original = None;
                    m.laudo = novo.laudo.clone();
                    m.partes_ocultas = novo.partes_ocultas.clone();
                    m.impressoes_das_partes = novo.impressoes_das_partes.clone();
                    m.quarentena = novo.quarentena.clone();
                    m.partes_em_quarentena = novo.partes_em_quarentena.clone();
                    m.impressoes_das_partes_em_quarentena =
                        novo.impressoes_das_partes_em_quarentena.clone();
                    m.liberado_pela_pessoa = false;
                    m.parametrico = Some(nova);
                    // A malha agora é a gerada: o crédito do acervo (se havia) não vale mais.
                    m.credito = None;
                    m.posicao = posicao;
                    m.nome = nome_objeto.to_owned();
                })?;
                tx.remover(novo_id)?;
                if recurso_anterior != novo.recurso {
                    remover_recurso_sem_uso(tx, recurso_anterior)?;
                }
                if let Some(original) = original_anterior {
                    remover_recurso_sem_uso(tx, original)?;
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

/// A base (a altura da translação, relativa ao piso) muda assim: se ainda é a base inicial do tipo
/// antigo, passa a ser a base inicial do tipo novo (o tanque sem coluna sobe a 500 mm, a TV na
/// parede desce a 1000 mm); se a pessoa a mudou, segue a mesma. No cooktop o vidro fica no lugar: a
/// base de quem não mexeu é `base_inicial_mm` (900 menos o recuo do vidro), e a de quem mexeu anda
/// pela diferença desse recuo.
fn base_depois_da_troca(base: f64, antiga: &ObjetoParametrico, nova: &ObjetoParametrico) -> f64 {
    const TOLERANCIA_MM: f64 = 0.01;
    if (base - objetos::base_inicial_mm(antiga)).abs() <= TOLERANCIA_MM {
        objetos::base_inicial_mm(nova)
    } else {
        base + objetos::recuo_do_tampo_mm(antiga) - objetos::recuo_do_tampo_mm(nova)
    }
}

/// Se alguma malha ou imagem (textura, relevo, rugosidade) ainda cita o recurso `recurso`.
pub(super) fn recurso_citado(
    projeto: &modelo::VistaProjeto<'_>,
    recurso: Id<modelo::Recurso>,
) -> bool {
    let por_malha = projeto
        .malhas()
        .iter()
        .any(|(_, m)| m.recurso == recurso || m.recurso_original == Some(recurso));
    let por_imagem = projeto.materiais().iter().any(|(_, m)| {
        m.textura == Some(recurso)
            || m.aparencia
                .as_ref()
                .and_then(|a| a.mapas.as_ref())
                .is_some_and(|mapas| {
                    mapas.relevo == Some(recurso) || mapas.rugosidade == Some(recurso)
                })
    });
    por_malha || por_imagem
}

/// Tira `recurso` da tabela se ele ainda está nela e nenhuma malha nem imagem o cita. Se ainda é
/// citado, ou se já não está na tabela, não faz nada.
pub(super) fn remover_recurso_sem_uso(
    tx: &mut modelo::Tx<'_>,
    recurso: Id<modelo::Recurso>,
) -> Result<(), modelo::Erro> {
    let livre = {
        let projeto = tx.projeto();
        !recurso_citado(&projeto, recurso) && projeto.recursos().contem(recurso)
    };
    if livre {
        tx.remover(recurso)?;
    }
    Ok(())
}

/// Apaga o eletrodoméstico `id` na transação `tx` (quem chama escolhe o passo de desfazer). O GLB
/// dele sai junto se nada mais o cita (o mesmo critério da troca de geometria).
pub(crate) fn apagar_eletro_no_tx(
    tx: &mut modelo::Tx<'_>,
    id: Id<ObjetoMalha>,
) -> Result<(), modelo::Erro> {
    let recursos: Vec<Id<modelo::Recurso>> = tx
        .projeto()
        .malhas()
        .obter(id)
        .map(|m| {
            [Some(m.recurso), m.recurso_original]
                .into_iter()
                .flatten()
                .collect()
        })
        .unwrap_or_default();
    tx.remover(id)?;
    for recurso in recursos {
        let livre = {
            let projeto = tx.projeto();
            !recurso_citado(&projeto, recurso) && projeto.recursos().contem(recurso)
        };
        if livre {
            tx.remover(recurso)?;
        }
    }
    Ok(())
}

/// A posição nova do objeto com as costas no lugar: o ponto no meio da face de trás, na base, em
/// coordenadas do mundo, é o mesmo antes e depois. A rotação não muda (o GLB novo é gerado com a
/// mesma orientação). A profundidade é a do eixo Y da receita (a frente fica em −Y).
///
/// A base segue [`base_depois_da_troca`]: a que o tipo pede, se a pessoa não a mudou.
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
    let base_atual = atual.translacao[2];
    translacao[2] += base_depois_da_troca(base_atual, antiga, nova) - base_atual;
    Transformacao {
        translacao,
        rotacao: atual.rotacao,
    }
}
