//! O projeto do arquiteto: o arquivo 3D que ele mandou entra como remessa (malha, recurso do índice
//! de blocos e registro da remessa), num passo só de desfazer. O índice é lido de volta ao abrir o
//! projeto; o que não confere com a remessa vira aviso, e o projeto abre do mesmo jeito.

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{EXTENSAO_DO_INDICE, Id, IndiceDeBlocos, Recurso, Remessa, VistaProjeto};

use super::{ArquivosDoRecurso, AvisoAoAbrir, ErroImportar, Sessao};
use crate::importacao::{ComoEntra, Importacao, ResultadoDaImportacao};
use crate::indice_do_arquiteto::IndicePronto;

/// Nome do arquivo do índice de blocos (no pacote e no `nome_original` do recurso).
const NOME_DO_INDICE: &str = "indice-de-blocos.json";

/// O que a pessoa informa ao importar o arquivo do arquiteto. `de_quem` e `observacao` são aparados
/// (`trim`) ao gravar; `data` é gravada como veio (AAAA-MM-DD).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DadosDaRemessa {
    /// Data do recebimento, AAAA-MM-DD.
    pub data: String,
    /// Quem mandou.
    pub de_quem: String,
    /// Observação livre.
    pub observacao: String,
}

impl Sessao {
    /// "Importar projeto do arquiteto": a malha do arquivo, o índice de blocos e a remessa entram num
    /// passo só de desfazer. Se algo falhar depois da importação, nada fica no projeto nem no histórico,
    /// e a seleção volta à de antes.
    pub fn confirmar_importacao_do_arquiteto(
        &mut self,
        importacao: &Importacao,
        dados: &DadosDaRemessa,
    ) -> Result<ResultadoDaImportacao, ErroImportar> {
        self.troca_de_bloco = None;
        let nome = importacao.nome_do_arquivo().to_owned();
        match self.importar_remessa(importacao, dados) {
            Ok((resultado, blocos)) => {
                self.sair_da_edicao_do_movel();
                self.mostrar_modelo_do_arquiteto = true;
                let mut mensagem = format!(
                    "Projeto do arquiteto importado: {nome} ({blocos} {})",
                    if blocos == 1 { "bloco" } else { "blocos" }
                );
                if let Some(aviso) = self.aviso_do_realista_na_importacao() {
                    mensagem = format!("{mensagem}. {aviso}");
                }
                self.mensagem = mensagem;
                Ok(resultado)
            }
            Err(erro) => {
                self.mensagem = format!("Não foi possível importar {nome}: {erro}");
                Err(erro)
            }
        }
    }

    /// O índice da remessa, se foi lido e confere com ela.
    pub fn indice_da_remessa(&self, remessa: Id<Remessa>) -> Option<&Arc<IndiceDeBlocos>> {
        let r = self.projeto.remessas().obter(remessa)?;
        let hash = &self.projeto.recursos().obter(r.indice)?.hash;
        let indice = self.indices_de_blocos.get(hash)?;
        r.conferir_com_indice(indice).is_ok().then_some(indice)
    }

    /// O corpo de [`Sessao::confirmar_importacao_do_arquiteto`]: devolve o resultado e a quantidade de
    /// blocos. Quem junta o passo de desfazer e desfaz em caso de erro é este mesmo.
    fn importar_remessa(
        &mut self,
        importacao: &Importacao,
        dados: &DadosDaRemessa,
    ) -> Result<(ResultadoDaImportacao, usize), ErroImportar> {
        // Somente leitura e decisões pendentes dão os mesmos erros de sempre, antes do índice.
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let pendentes = importacao.decisoes_pendentes();
        if pendentes > 0 {
            return Err(ErroImportar::DecisoesPendentes(pendentes));
        }
        let pronto = importacao
            .indice_do_arquiteto()
            .map_err(ErroImportar::IndiceDeBlocos)?;
        let blocos = pronto.indice.blocos.len();
        // Sai do modo de edição antes do passo: um modelo livre vazio sai num passo próprio, e não fica
        // para trás quando a importação desfaz ou é recusada.
        self.sair_do_modo_antes_de_agir();
        let selecao_antes = self.selecao.clone();
        let abriu_passo = self.passo_em_montagem.is_none();
        let inicio = self.passo_em_montagem.get_or_insert_with(Vec::new).len();

        self.importando_do_arquiteto = true;
        let feito = self.montar_remessa(importacao, dados, &pronto);
        self.importando_do_arquiteto = false;
        match feito {
            Ok(resultado) => {
                if abriu_passo {
                    let registros = self.passo_em_montagem.take().unwrap_or_default();
                    self.fechar_passo(registros);
                }
                self.invalidar_cena();
                Ok((resultado, blocos))
            }
            Err(erro) => {
                let registros = if abriu_passo {
                    self.passo_em_montagem.take().unwrap_or_default()
                } else {
                    self.passo_em_montagem
                        .as_mut()
                        .map(|r| r.split_off(inicio))
                        .unwrap_or_default()
                };
                self.desfazer_passo_recusado(&registros);
                self.invalidar_cena();
                self.selecao = selecao_antes;
                Err(erro)
            }
        }
    }

    /// As duas transações do passo: primeiro a malha (sem reaproveitar por geometria), depois o índice
    /// e a remessa. Os registros ficam no passo em montagem; quem chama fecha ou desfaz.
    fn montar_remessa(
        &mut self,
        importacao: &Importacao,
        dados: &DadosDaRemessa,
        pronto: &IndicePronto,
    ) -> Result<ResultadoDaImportacao, ErroImportar> {
        let passo = format!(
            "Importar projeto do arquiteto {}",
            importacao.nome_do_arquivo()
        );
        let mut resultado =
            self.confirmar_sem_mensagem(importacao, ComoEntra::Decoracao, None, Some(&passo))?;
        let Some(decoracao) = resultado.decoracao else {
            // Com `ComoEntra::Decoracao` a malha sempre é criada: este caminho não deve acontecer.
            return Err(ErroImportar::IndiceDeBlocos(
                "a malha do arquivo não foi criada".into(),
            ));
        };
        let hash = pronto.hash.clone();
        let existente = self
            .projeto
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == hash && r.extensao == EXTENSAO_DO_INDICE)
            .map(|(id, _)| id);
        // O limite de tamanho só vale para o índice novo: o que já está no projeto não cresce.
        if existente.is_none() {
            self.conferir_limites_de_decoracao(
                "índice de blocos",
                &hash,
                pronto.bytes.len() as u64,
                0,
            )?;
        }
        let registro_do_arquivo = importacao.registro_do_arquivo();
        let quantidade = u32::try_from(pronto.indice.blocos.len()).unwrap_or(u32::MAX);
        let data = dados.data.clone();
        let de_quem = dados.de_quem.trim().to_owned();
        let observacao = dados.observacao.trim().to_owned();
        let deslocamento = pronto.deslocamento;
        let (id_remessa, registro) = self
            .projeto
            .transacao(&passo, |tx| {
                let indice_id = match existente {
                    Some(id) => id,
                    None => tx.inserir(Recurso {
                        hash: hash.clone(),
                        extensao: EXTENSAO_DO_INDICE.into(),
                        nome_original: NOME_DO_INDICE.into(),
                    }),
                };
                Ok(tx.inserir(Remessa {
                    arquivo: registro_do_arquivo,
                    data,
                    de_quem,
                    observacao,
                    substitui: None,
                    malha: Some(decoracao),
                    deslocamento,
                    encaixe: None,
                    travada: false,
                    indice: indice_id,
                    quantidade_de_blocos: quantidade,
                    blocos_da_marcenaria: Vec::new(),
                }))
            })
            .map_err(ErroImportar::Projeto)?;
        self.registrar_passo(registro);
        self.arquivos
            .entry(hash.clone())
            .or_insert_with(|| ArquivosDoRecurso {
                nome_arquivo: NOME_DO_INDICE.into(),
                extensao_do_formato: EXTENSAO_DO_INDICE.into(),
                principal: Arc::clone(&pronto.bytes),
                externos: BTreeMap::new(),
            });
        self.indices_de_blocos
            .insert(hash, Arc::clone(&pronto.indice));
        resultado.remessa = Some(id_remessa);
        Ok(resultado)
    }
}

/// Ao abrir o projeto, o recurso `json` nunca vai ao importador 3D. Os bytes ficam na sessão, citado
/// por remessa ou não. Se alguma remessa o cita, lê o índice e confere com todas elas; se não der,
/// vira aviso e o projeto abre do mesmo jeito.
pub(crate) fn ler_indice_ao_abrir(
    s: &mut Sessao,
    id: Id<Recurso>,
    recurso: &Recurso,
    bytes: &[u8],
    avisos: &mut Vec<AvisoAoAbrir>,
) {
    s.arquivos.insert(
        recurso.hash.clone(),
        ArquivosDoRecurso {
            nome_arquivo: NOME_DO_INDICE.into(),
            extensao_do_formato: EXTENSAO_DO_INDICE.into(),
            principal: Arc::from(bytes),
            externos: BTreeMap::new(),
        },
    );
    let citadoras: Vec<Remessa> = s
        .projeto
        .remessas()
        .iter()
        .filter(|(_, r)| r.indice == id)
        .map(|(_, r)| r.clone())
        .collect();
    let Some(primeira) = citadoras.first() else {
        return;
    };
    let nome = primeira.arquivo.nome.clone();
    let lido = IndiceDeBlocos::de_json(bytes).and_then(|indice| {
        citadoras
            .iter()
            .try_for_each(|r| r.conferir_com_indice(&indice))?;
        Ok(indice)
    });
    match lido {
        Ok(indice) => {
            s.indices_de_blocos
                .insert(recurso.hash.clone(), Arc::new(indice));
        }
        Err(erro) => avisos.push(AvisoAoAbrir::IndiceDeBlocosIlegivel {
            nome,
            motivo: erro.to_string(),
        }),
    }
}

/// Se algum projeto do arquiteto cita o recurso como o índice dele. Quem decide se um recurso está
/// sem uso (faxina, eletro, aparência e peso) soma este critério.
pub(crate) fn indice_citado(projeto: &VistaProjeto<'_>, recurso: Id<Recurso>) -> bool {
    projeto.remessas().iter().any(|(_, r)| r.indice == recurso)
}

impl DadosDaRemessa {
    /// Os textos de quem mandou e da observação como o projeto os guarda: tabulação e retorno viram um espaço,
    /// `\r\n` vira uma quebra só (a observação mantém a quebra; `de_quem` não), os outros controles somem, e o
    /// corte é por caracteres, no limite de `modelo`. O terceiro valor diz se algum texto passou do limite.
    pub fn limpar_textos(de_quem: &str, observacao: &str) -> (String, String, bool) {
        let (de_quem, cortou_de_quem) =
            texto_limpo(de_quem, modelo::MAX_CARACTERES_DA_PESSOA, false);
        let (observacao, cortou_observacao) =
            texto_limpo(observacao, modelo::MAX_CARACTERES_DO_TEXTO_DA_PONTE, true);
        (de_quem, observacao, cortou_de_quem || cortou_observacao)
    }
}

fn texto_limpo(texto: &str, limite: usize, manter_quebra: bool) -> (String, bool) {
    let limpo: String = texto
        .replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' if manter_quebra => Some('\n'),
            '\n' | '\r' | '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    let cortou = limpo.chars().count() > limite;
    (limpo.chars().take(limite).collect(), cortou)
}
