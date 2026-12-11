//! Quarentena, laudos e exame em segundo plano de blocos importados ([`ObjetoMalha`]).
//!
//! As cinco operações que alteram o projeto (`por_em_quarentena`, `por_partes_em_quarentena`,
//! `tirar_da_quarentena`, `liberar` e `trocar_recurso`) rodam sempre em transação e entram no
//! histórico de desfazer/refazer.
//!
//! O exame em segundo plano (ao abrir projeto com objetos sem laudo, com laudo ausente no `.axarq`
//! ou com `versao_regras` menor que a atual) usa [`importador::Acompanhamento`] e produz
//! [`LaudoPendente`] em [`Sessao::laudos_pendentes`], sem alterar o projeto nem o histórico até
//! que a pessoa decida agir.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use importador::{Acompanhamento, Cena};
use inspecao::{Achado, Gravidade, Laudo, RegrasDeInspecao, ResumoDoLaudo};
use modelo::{ChaveDoLaudo, Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Quarentena, Recurso};
use vista3d::{ChaveCena, impressao_confere, impressao_da_parte};

use super::Sessao;

/// Por que uma operação de quarentena falhou. O projeto **não** muda.
#[derive(Debug)]
pub enum ErroQuarentena {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O objeto de malha não existe no projeto.
    Inexistente,
    /// A lista de códigos de quarentena está vazia.
    CodigosVazios,
    /// O recurso informado não existe na tabela de recursos do projeto.
    RecursoInexistente,
    /// Outro parâmetro inválido.
    Invalido(String),
    /// O projeto recusou a transação.
    Projeto(modelo::Erro),
}

impl std::fmt::Display for ErroQuarentena {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroQuarentena::SomenteLeitura => f.write_str("o projeto está aberto só para leitura"),
            ErroQuarentena::Inexistente => f.write_str("o bloco importado não está no projeto"),
            ErroQuarentena::CodigosVazios => {
                f.write_str("é preciso informar ao menos um código para pôr o bloco em quarentena")
            }
            ErroQuarentena::RecursoInexistente => {
                f.write_str("o recurso informado não existe no projeto")
            }
            ErroQuarentena::Invalido(motivo) => f.write_str(motivo),
            ErroQuarentena::Projeto(e) => write!(f, "o projeto recusou a mudança: {e}"),
        }
    }
}

impl std::error::Error for ErroQuarentena {}

/// Resultado do exame em segundo plano de um [`ObjetoMalha`] que abriu sem laudo, com o laudo
/// ausente no pacote ou com regras mais antigas que a versão atual.
///
/// Fica pendente na sessão ([`Sessao::laudos_pendentes`]) sem alterar o projeto nem o histórico
/// até que a pessoa aja.
#[derive(Clone, Debug, PartialEq)]
pub struct LaudoPendente {
    /// O bloco examinado.
    pub objeto: Id<ObjetoMalha>,
    /// A chave do laudo novo (hash do recurso, `mm_por_unidade` efetivo e `versao_regras`).
    pub chave: ChaveDoLaudo,
    /// O laudo resultante. Quando já havia laudo anterior com versão de regras menor, os achados
    /// anteriores são preservados e apenas os novos são acrescentados.
    pub laudo: Laudo,
    /// Códigos (`B..`) que apareceram neste exame e não estavam no laudo anterior (ou todos os
    /// códigos quando não havia laudo anterior).
    pub codigos_novos: Vec<String>,
    /// `true` quando o objeto não tinha laudo utilizável (sem chave ou arquivo ausente/ilegível).
    pub era_sem_laudo: bool,
}

/// Alça de uma tarefa de exame de laudos rodando em segundo plano.
pub struct TarefaDeExame {
    concluida: Arc<AtomicBool>,
    alca: JoinHandle<Option<Vec<LaudoPendente>>>,
}

impl TarefaDeExame {
    /// Diz se o exame em segundo plano já terminou (sem bloquear).
    pub fn concluida(&self) -> bool {
        self.concluida.load(Ordering::Acquire)
    }

    /// Aguarda o término do exame em segundo plano. Devolve `None` se foi cancelado.
    pub fn aguardar(self) -> Option<Vec<LaudoPendente>> {
        self.alca.join().ok().flatten()
    }
}

/// Dados imutáveis necessários para examinar um bloco em segundo plano (sem segurar `Sessao`).
struct ItemDeExame {
    objeto: Id<ObjetoMalha>,
    nome: String,
    hash_recurso: String,
    mm_por_unidade: f64,
    cena: Cena,
    laudo_anterior: Option<Laudo>,
}

/// Mescla o laudo anterior com o resultado do reexame com regras mais novas: preserva todos os
/// achados anteriores e só acrescenta os que não existiam ainda, recomputando o resumo.
fn mesclar_laudo_aditivo(anterior: &Laudo, novo: Laudo) -> (Laudo, Vec<String>) {
    let codigos_anteriores: BTreeSet<String> = anterior
        .achados
        .iter()
        .map(|a| a.codigo.rotulo().to_owned())
        .collect();
    let mut achados: Vec<Achado> = anterior.achados.clone();
    let mut codigos_novos = BTreeSet::new();

    for achado in novo.achados {
        let ja_existe = achados
            .iter()
            .any(|a| a.codigo == achado.codigo && a.parte == achado.parte);
        if !ja_existe {
            let rotulo = achado.codigo.rotulo().to_owned();
            if !codigos_anteriores.contains(&rotulo) {
                codigos_novos.insert(rotulo);
            }
            achados.push(achado);
        }
    }

    achados.sort_by(|a, b| a.codigo.cmp(&b.codigo).then_with(|| a.parte.cmp(&b.parte)));

    let mut resumo = ResumoDoLaudo {
        triangulos: novo.resumo.triangulos,
        bytes_de_textura: novo.resumo.bytes_de_textura,
        caixa_p99_mm: novo.resumo.caixa_p99_mm.or(anterior.resumo.caixa_p99_mm),
        ..ResumoDoLaudo::default()
    };
    for a in &achados {
        match a.gravidade {
            Gravidade::Informacao => resumo.informacao += 1,
            Gravidade::Atencao => resumo.atencao += 1,
            Gravidade::Grave => resumo.grave += 1,
            Gravidade::Bloqueante => resumo.bloqueante += 1,
        }
    }

    let mesclado = Laudo {
        versao_das_regras: novo.versao_das_regras,
        mm_por_unidade: novo.mm_por_unidade,
        achados,
        resumo,
    };
    (mesclado, codigos_novos.into_iter().collect())
}

/// Executa a lista de exames respeitando progresso e cancelamento em `acomp`.
fn executar_itens_de_exame(
    itens: Vec<ItemDeExame>,
    regras: &RegrasDeInspecao,
    acomp: &Acompanhamento,
) -> Option<Vec<LaudoPendente>> {
    let total = itens.len();
    let mut pendentes = Vec::with_capacity(total);
    for (k, item) in itens.into_iter().enumerate() {
        if acomp.cancelado() {
            return None;
        }
        acomp.rotulo(&format!(
            "Examinando bloco {} de {}: {}",
            k + 1,
            total,
            item.nome
        ));
        if total > 0 {
            acomp.trecho(k as f64 / total as f64, (k + 1) as f64 / total as f64);
        }
        let novo_laudo =
            inspecao::inspecionar_acompanhado(&item.cena, &item.cena.ocorrencias, regras, acomp);
        if acomp.cancelado() {
            return None;
        }
        let (laudo, codigos_novos, era_sem_laudo) = match &item.laudo_anterior {
            Some(anterior) => {
                let (mesclado, novos) = mesclar_laudo_aditivo(anterior, novo_laudo);
                (mesclado, novos, false)
            }
            None => {
                let codigos: Vec<String> = novo_laudo
                    .achados
                    .iter()
                    .map(|a| a.codigo.rotulo().to_owned())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                (novo_laudo, codigos, true)
            }
        };
        let chave = ChaveDoLaudo {
            hash_recurso: item.hash_recurso,
            mm_por_unidade: item.mm_por_unidade,
            versao_regras: regras.versao,
        };
        pendentes.push(LaudoPendente {
            objeto: item.objeto,
            chave,
            laudo,
            codigos_novos,
            era_sem_laudo,
        });
    }
    acomp.rotulo("");
    acomp.trecho(0.0, 1.0);
    Some(pendentes)
}

impl Sessao {
    /// Bytes JSON dos laudos atualmente carregados na sessão (nome do arquivo → bytes).
    pub fn laudos(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.laudos
    }

    /// Laudos pendentes gerados pelo exame em segundo plano (sem alterar o projeto até ação da pessoa).
    pub fn laudos_pendentes(&self) -> &BTreeMap<Id<ObjetoMalha>, LaudoPendente> {
        &self.laudos_pendentes
    }

    /// Remove uma pendência de laudo (por exemplo, depois que a pessoa aceitou ou dispensou).
    pub fn descartar_laudo_pendente(&mut self, objeto: Id<ObjetoMalha>) -> Option<LaudoPendente> {
        self.laudos_pendentes.remove(&objeto)
    }

    /// Desserializa o laudo gravado de um objeto, se ele tiver chave e o JSON estiver presente na
    /// sessão.
    pub fn laudo_do_objeto(&self, objeto: Id<ObjetoMalha>) -> Option<Laudo> {
        let m = self.projeto.obter(objeto)?;
        let chave = m.laudo.as_ref()?;
        let bytes = self.laudos.get(&chave.nome_arquivo())?;
        serde_json::from_slice(bytes).ok()
    }

    /// Serializa e guarda os bytes de um laudo na sessão (usado pela importação e ao aceitar um
    /// laudo pendente).
    pub fn registrar_laudo(
        &mut self,
        chave: &ChaveDoLaudo,
        laudo: &Laudo,
    ) -> Result<(), serde_json::Error> {
        let bytes = serde_json::to_vec_pretty(laudo)?;
        self.laudos.insert(chave.nome_arquivo(), bytes);
        Ok(())
    }

    /// Guarda os bytes JSON já serializados de um laudo na sessão.
    pub fn registrar_laudo_bytes(&mut self, chave: &ChaveDoLaudo, bytes: Vec<u8>) {
        self.laudos.insert(chave.nome_arquivo(), bytes);
    }

    /// Registra uma cena importada na sessão para a chave dada (por exemplo, antes de chamar
    /// [`Sessao::trocar_recurso`] com um recurso limpo novo).
    pub fn registrar_cena_importada(&mut self, chave: ChaveCena, cena: Cena) {
        self.importadas.insert(chave, cena);
        self.invalidar_cena();
    }

    /// Quais objetos de malha do projeto precisam de exame para `versao_regras_atual`: os que não
    /// têm `laudo`, os que citam um laudo ausente/ilegível no pacote, ou os que têm `versao_regras`
    /// menor que `versao_regras_atual` (e têm cena carregada na sessão).
    pub fn objetos_para_reexaminar(&self, versao_regras_atual: u32) -> Vec<Id<ObjetoMalha>> {
        let mut ids = Vec::new();
        for (id, objeto) in self.projeto.malhas().iter() {
            if !self.importadas.contains_key(&ChaveCena::do_objeto(objeto)) {
                continue;
            }
            let precisa = match &objeto.laudo {
                None => true,
                Some(chave) => {
                    let presente = self
                        .laudos
                        .get(&chave.nome_arquivo())
                        .and_then(|b| serde_json::from_slice::<Laudo>(b).ok())
                        .is_some();
                    !presente || chave.versao_regras < versao_regras_atual
                }
            };
            if precisa {
                ids.push(id);
            }
        }
        ids
    }

    /// Monta os itens imutáveis de exame para os objetos elegíveis.
    fn montar_itens_de_exame(&self, versao_regras_atual: u32) -> Vec<ItemDeExame> {
        let mut itens = Vec::new();
        for id in self.objetos_para_reexaminar(versao_regras_atual) {
            let Some(objeto) = self.projeto.obter(id) else {
                continue;
            };
            let Some(recurso) = self.projeto.obter(objeto.recurso) else {
                continue;
            };
            let Some(cena) = self.importadas.get(&ChaveCena::do_objeto(objeto)) else {
                continue;
            };
            let laudo_anterior = objeto
                .laudo
                .as_ref()
                .and_then(|c| self.laudos.get(&c.nome_arquivo()))
                .and_then(|b| serde_json::from_slice::<Laudo>(b).ok());
            let mm_por_unidade = objeto.mm_por_unidade.unwrap_or(cena.mm_por_unidade);
            itens.push(ItemDeExame {
                objeto: id,
                nome: objeto.nome.clone(),
                hash_recurso: recurso.hash.clone(),
                mm_por_unidade,
                cena: cena.clone(),
                laudo_anterior,
            });
        }
        itens
    }

    /// Examina em segundo plano (numa thread própria, com [`Acompanhamento`]) todos os blocos que
    /// abriram sem laudo, com laudo ausente ou com `versao_regras` menor que `regras.versao`.
    ///
    /// Quando terminar, entregue o resultado a [`Sessao::receber_laudos_pendentes`]. Não altera o
    /// projeto nem o histórico.
    pub fn iniciar_exame_em_segundo_plano(
        &self,
        regras: RegrasDeInspecao,
        acomp: Acompanhamento,
    ) -> TarefaDeExame {
        let itens = self.montar_itens_de_exame(regras.versao);
        let concluida = Arc::new(AtomicBool::new(false));
        let concluida_thread = Arc::clone(&concluida);
        let alca = std::thread::spawn(move || {
            let resultado = executar_itens_de_exame(itens, &regras, &acomp);
            concluida_thread.store(true, Ordering::Release);
            resultado
        });
        TarefaDeExame { concluida, alca }
    }

    /// Recebe na sessão os laudos produzidos em segundo plano, registrando-os em
    /// [`Sessao::laudos_pendentes`] sem alterar o projeto nem o histórico.
    pub fn receber_laudos_pendentes(&mut self, pendentes: Vec<LaudoPendente>) {
        for p in pendentes {
            if self.projeto.malhas().contem(p.objeto) {
                self.laudos_pendentes.insert(p.objeto, p);
            }
        }
    }

    /// Examina sincronamente (com as regras padrão) todos os objetos pendentes e popula
    /// [`Sessao::laudos_pendentes`], sem alterar o projeto nem o histórico. Devolve `None` se
    /// cancelado.
    pub fn examinar_pendentes(&mut self, acomp: &Acompanhamento) -> Option<usize> {
        self.examinar_pendentes_com_regras(&RegrasDeInspecao::padrao(), acomp)
    }

    /// Como [`Sessao::examinar_pendentes`], usando a tabela de regras informada.
    pub fn examinar_pendentes_com_regras(
        &mut self,
        regras: &RegrasDeInspecao,
        acomp: &Acompanhamento,
    ) -> Option<usize> {
        let itens = self.montar_itens_de_exame(regras.versao);
        let pendentes = executar_itens_de_exame(itens, regras, acomp)?;
        let n = pendentes.len();
        self.receber_laudos_pendentes(pendentes);
        Some(n)
    }

    /// Põe o bloco inteiro em quarentena com os códigos informados (ordenados e sem repetição),
    /// numa transação que entra no desfazer/refazer.
    pub fn por_em_quarentena(
        &mut self,
        objeto: Id<ObjetoMalha>,
        mut codigos: Vec<String>,
    ) -> Result<(), ErroQuarentena> {
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        codigos.sort();
        codigos.dedup();
        if codigos.is_empty() {
            return Err(ErroQuarentena::CodigosVazios);
        }
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?;
        let nome = atual.nome.clone();
        let ((), registro) = self
            .projeto
            .transacao(&format!("Pôr {nome} em quarentena"), move |tx| {
                tx.alterar(objeto, |m| {
                    m.quarentena = Some(Quarentena {
                        codigos: codigos.clone(),
                    });
                    m.liberado_pela_pessoa = false;
                })?;
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }

    /// Põe partes específicas do bloco em quarentena, gravando as impressões sobre a cena limpa
    /// quando disponível. Partes que também estavam em `partes_ocultas` saem de `partes_ocultas`
    /// (prevalece a quarentena). Entra no desfazer/refazer.
    pub fn por_partes_em_quarentena(
        &mut self,
        objeto: Id<ObjetoMalha>,
        mut partes: Vec<ParteDaMalha>,
    ) -> Result<(), ErroQuarentena> {
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        partes.sort();
        partes.dedup();
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?;
        let nome = atual.nome.clone();
        let cena = self.importadas.get(&ChaveCena::do_objeto(atual));
        let impressoes: Vec<ImpressaoDaParte> = match cena {
            Some(c) => partes
                .iter()
                .filter_map(|&p| impressao_da_parte(c, p))
                .collect(),
            None => Vec::new(),
        };
        let conjunto: BTreeSet<ParteDaMalha> = partes.iter().copied().collect();
        let ((), registro) = self
            .projeto
            .transacao(&format!("Isolar partes de {nome}"), move |tx| {
                tx.alterar(objeto, |m| {
                    m.partes_ocultas.retain(|p| !conjunto.contains(p));
                    m.impressoes_das_partes
                        .retain(|i| !conjunto.contains(&i.parte));
                    m.partes_em_quarentena = partes.clone();
                    m.impressoes_das_partes_em_quarentena = impressoes.clone();
                })?;
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }

    /// Tira o bloco e todas as suas partes da quarentena (sem marcar `liberado_pela_pessoa`),
    /// numa transação que entra no desfazer/refazer.
    pub fn tirar_da_quarentena(&mut self, objeto: Id<ObjetoMalha>) -> Result<(), ErroQuarentena> {
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?;
        let nome = atual.nome.clone();
        let ((), registro) = self
            .projeto
            .transacao(&format!("Tirar {nome} da quarentena"), move |tx| {
                tx.alterar(objeto, |m| {
                    m.quarentena = None;
                    m.partes_em_quarentena.clear();
                    m.impressoes_das_partes_em_quarentena.clear();
                })?;
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }

    /// Libera o bloco por decisão da pessoa ("Liberar mesmo assim"): marca
    /// `liberado_pela_pessoa = true` e limpa a quarentena inteira e por partes. Entra no
    /// desfazer/refazer.
    pub fn liberar(&mut self, objeto: Id<ObjetoMalha>) -> Result<(), ErroQuarentena> {
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?;
        let nome = atual.nome.clone();
        let ((), registro) = self
            .projeto
            .transacao(&format!("Liberar {nome}"), move |tx| {
                tx.alterar(objeto, |m| {
                    m.liberado_pela_pessoa = true;
                    m.quarentena = None;
                    m.partes_em_quarentena.clear();
                    m.impressoes_das_partes_em_quarentena.clear();
                })?;
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }

    /// Troca o recurso de um bloco importado (por exemplo, para a versão limpa), mantendo posição,
    /// nome, ambiente e etiquetas.
    ///
    /// Limpa `partes_ocultas` e `partes_em_quarentena` (e suas impressões) cujas impressões não
    /// conferem com a nova cena (ou todas, se a nova cena ainda não estiver carregada na sessão).
    /// Se o recurso anterior não for mais citado por nenhum objeto ou material, remove-o da tabela
    /// de recursos na mesma transação. Entra no desfazer/refazer.
    pub fn trocar_recurso(
        &mut self,
        objeto: Id<ObjetoMalha>,
        novo_recurso: Id<Recurso>,
        nova_chave_de_laudo: Option<ChaveDoLaudo>,
    ) -> Result<(), ErroQuarentena> {
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        if !self.projeto.recursos().contem(novo_recurso) {
            return Err(ErroQuarentena::RecursoInexistente);
        }
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?
            .clone();
        let nome = atual.nome.clone();
        let recurso_anterior = atual.recurso;
        let nova_cena = self
            .importadas
            .get(&ChaveCena::nova(novo_recurso, atual.mm_por_unidade));

        let (novas_ocultas, novas_imp_ocultas) = filtrar_partes_por_cena(
            nova_cena,
            &atual.partes_ocultas,
            &atual.impressoes_das_partes,
        );
        let (novas_quar, novas_imp_quar) = filtrar_partes_por_cena(
            nova_cena,
            &atual.partes_em_quarentena,
            &atual.impressoes_das_partes_em_quarentena,
        );

        let ((), registro) = self
            .projeto
            .transacao(&format!("Trocar recurso de {nome}"), move |tx| {
                tx.alterar(objeto, |m| {
                    m.recurso = novo_recurso;
                    if m.recurso_original == Some(novo_recurso) {
                        m.recurso_original = None;
                    }
                    m.laudo = nova_chave_de_laudo.clone();
                    m.partes_ocultas = novas_ocultas.clone();
                    m.impressoes_das_partes = novas_imp_ocultas.clone();
                    m.partes_em_quarentena = novas_quar.clone();
                    m.impressoes_das_partes_em_quarentena = novas_imp_quar.clone();
                })?;
                if recurso_anterior != novo_recurso {
                    let projeto = tx.projeto();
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
                    let citado_por_malha = projeto.malhas().iter().any(|(_, m)| {
                        m.recurso == recurso_anterior
                            || m.recurso_original == Some(recurso_anterior)
                    });
                    if !citado_por_imagem
                        && !citado_por_malha
                        && projeto.recursos().contem(recurso_anterior)
                    {
                        tx.remover(recurso_anterior)?;
                    }
                }
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }
}

/// Filtra uma lista de partes e suas impressões contra `nova_cena`: mantém apenas as partes que
/// possuem impressão gravada e conferem com `nova_cena`. Sem `nova_cena`, limpa tudo.
fn filtrar_partes_por_cena(
    nova_cena: Option<&Cena>,
    partes: &[ParteDaMalha],
    impressoes: &[ImpressaoDaParte],
) -> (Vec<ParteDaMalha>, Vec<ImpressaoDaParte>) {
    let Some(cena) = nova_cena else {
        return (Vec::new(), Vec::new());
    };
    let por_parte: HashMap<ParteDaMalha, &ImpressaoDaParte> =
        impressoes.iter().map(|i| (i.parte, i)).collect();
    let mut ficam_partes = Vec::new();
    let mut ficam_imp = Vec::new();
    for p in partes {
        if let Some(imp) = por_parte.get(p)
            && impressao_confere(cena, imp)
        {
            ficam_partes.push(*p);
            ficam_imp.push((*imp).clone());
        }
    }
    (ficam_partes, ficam_imp)
}
