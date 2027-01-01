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
use inspecao::{Achado, Codigo, Correcao, Gravidade, Laudo, RegrasDeInspecao, ResumoDoLaudo};
use modelo::{
    ChaveDoLaudo, Id, ImpressaoDaParte, ObjetoMalha, ParteDaMalha, Quarentena, Recurso,
    Transformacao, Uuid,
};
use vista3d::{
    CaixaDeQuarentena, ChaveCena, ReferenciaObjeto, caixa_da_decoracao, impressao_confere,
    impressao_da_parte, realista::Luz,
};

use crate::recurso_arquivo::hash_sha256;
use crate::selecao::Item;

use super::{ArquivosDoRecurso, Sessao};

/// Texto obrigatório da confirmação ao clicar em "Liberar mesmo assim" no painel de quarentena.
pub const TEXTO_CONFIRMACAO_LIBERAR: &str =
    "O bloco vai aparecer e entrar no render. Se der problema, ele volta para cá.";

/// Potência luminosa padrão (em lúmens) usada em "Pôr luminária aqui" (B14) quando o arquivo não
/// informou intensidade.
pub const POTENCIA_LUMINARIA_PADRAO_LM: f64 = 800.0;

/// Temperatura de cor padrão (em Kelvin) usada em "Pôr luminária aqui" (B14).
pub const TEMPERATURA_LUMINARIA_PADRAO_K: f64 = 3000.0;

/// Um achado formatado para exibição no painel "Blocos com problema" (com os 3 textos em português).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AchadoDoPainel {
    pub codigo: String,
    pub gravidade: Gravidade,
    pub o_que_e: String,
    pub o_que_acontece: String,
    pub o_que_fazer: String,
    pub automatica: bool,
}

/// Linha do painel "Blocos com problema" (blocos em quarentena, partes em quarentena ou laudos
/// pendentes do exame em segundo plano).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemBlocoComProblema {
    pub objeto: Id<ObjetoMalha>,
    pub nome: String,
    pub bloco_inteiro_isolado: bool,
    pub partes_isoladas: usize,
    pub tem_laudo_pendente: bool,
    pub achados: Vec<AchadoDoPainel>,
    pub pode_corrigir: bool,
    pub tem_luminaria_b14: bool,
}

/// Resultado da ação "Corrigir" no painel "Blocos com problema".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultadoCorrecaoBloco {
    /// As correções automáticas foram aplicadas numa transação de desfazer/refazer.
    Corrigido {
        correcoes: usize,
        saiu_da_quarentena: bool,
    },
    /// Ainda restaram achados Bloqueantes após tentar corrigir; o projeto não foi alterado.
    SobrouBloqueante {
        codigos: Vec<String>,
        mensagem: String,
    },
    /// Não havia correção automática nem pendência aplicável.
    NadaParaCorrigir,
}

/// O que o cálculo do Corrigir precisa do bloco, copiado da sessão (ver
/// [`Sessao::preparar_correcao_bloco`]). Não guarda referência à sessão: pode ir para uma thread de
/// trabalho.
#[derive(Debug)]
pub struct EntradaCorrecaoBloco {
    objeto: Id<ObjetoMalha>,
    /// O bloco como estava ao começar. A aplicação só grava se ele ainda for este.
    esperado: ObjetoMalha,
    cena: importador::Cena,
    laudo: Option<Laudo>,
    tem_quarentena_ou_pendente: bool,
}

/// O resultado do cálculo do Corrigir: ou o desfecho que não muda o projeto, ou a correção pronta
/// para [`Sessao::aplicar_correcao_bloco`].
#[derive(Debug)]
pub enum CalculoCorrecaoBloco {
    Resultado(ResultadoCorrecaoBloco),
    Pronto(Box<SaidaCorrecaoBloco>),
}

/// A correção já calculada: a versão limpa, o laudo e as partes recalculadas, prontos para gravar.
#[derive(Debug)]
pub struct SaidaCorrecaoBloco {
    objeto: Id<ObjetoMalha>,
    esperado: ObjetoMalha,
    correcoes: usize,
    nova_posicao: Option<Transformacao>,
    novas_ocultas: Vec<ParteDaMalha>,
    novas_impressoes: Vec<ImpressaoDaParte>,
    nova_chave: ChaveDoLaudo,
    novo_hash: String,
    bytes_glb: Vec<u8>,
    cena_limpa: importador::Cena,
    laudo_limpo: Laudo,
}

impl EntradaCorrecaoBloco {
    /// O cálculo da correção: inspeciona e corrige a cena; se sobrar bloqueante, devolve o aviso;
    /// senão grava a versão limpa (GLB em metros), relê e reexamina. Não toca na sessão.
    pub fn calcular(self) -> Result<CalculoCorrecaoBloco, ErroQuarentena> {
        let EntradaCorrecaoBloco {
            objeto,
            esperado,
            cena,
            laudo,
            tem_quarentena_ou_pendente,
        } = self;
        let regras = RegrasDeInspecao::padrao();
        let laudo_atual = laudo.unwrap_or_else(|| {
            inspecao::inspecionar_com_ocorrencias(&cena, &cena.ocorrencias, &regras)
        });
        let (cena_corrigida, feitas) = inspecao::corrigir(&cena, &laudo_atual, &regras);
        let novo_laudo = inspecao::inspecionar_com_ocorrencias(
            &cena_corrigida,
            &cena_corrigida.ocorrencias,
            &regras,
        );
        let bloqueantes: Vec<String> = novo_laudo
            .achados
            .iter()
            .filter(|a| a.gravidade == Gravidade::Bloqueante)
            .map(|a| a.codigo.rotulo().to_owned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !bloqueantes.is_empty() {
            return Ok(CalculoCorrecaoBloco::Resultado(
                ResultadoCorrecaoBloco::SobrouBloqueante {
                    mensagem: format!(
                        "Não foi possível corrigir {} automaticamente: ainda restam problemas bloqueantes ({}).",
                        esperado.nome,
                        bloqueantes.join(", ")
                    ),
                    codigos: bloqueantes,
                },
            ));
        }
        if feitas.is_empty() && !tem_quarentena_ou_pendente {
            return Ok(CalculoCorrecaoBloco::Resultado(
                ResultadoCorrecaoBloco::NadaParaCorrigir,
            ));
        }

        let deslocamento_b07_mm = crate::faxina::extrair_deslocamento_b07(&feitas);
        // Mesmo caminho da Faxina (Q8b): normaliza o eixo, grava a versão limpa GLB (em metros) e
        // relê. A unidade e a cena guardadas são as do GLB, não as do OBJ.
        let glb_pronto = crate::faxina::normalizar_eixo_para_glb(&cena_corrigida);
        let bytes_glb = importador::escrita_glb::escrever_glb(&glb_pronto)
            .map_err(|e| ErroQuarentena::Invalido(format!("falha ao gravar versão limpa: {e}")))?;
        let cena_limpa =
            crate::importacao::reler_versao_limpa(&bytes_glb, &Acompanhamento::default()).map_err(
                |e| ErroQuarentena::Invalido(format!("falha ao reler versão limpa: {e}")),
            )?;
        let novo_hash = hash_sha256(&bytes_glb);
        // B07 recentrou a malha: a posição do objeto compensa, para o bloco não sair do lugar.
        let nova_posicao = deslocamento_b07_mm.map(|centro_mm| {
            crate::faxina::compensar_deslocamento_b07(&esperado.posicao, &cena, centro_mm)
        });
        // Partes ocultas são recalculadas contra a versão limpa (o B13/B15 pode compactar os nós).
        let (novas_ocultas, novas_impressoes, _nao_conferiram) =
            crate::faxina::recalcular_partes_ocultas(
                objeto,
                &esperado.nome,
                &cena,
                &cena_limpa,
                &esperado.partes_ocultas,
                &esperado.impressoes_das_partes,
            );
        let nova_chave = ChaveDoLaudo {
            hash_recurso: novo_hash.clone(),
            mm_por_unidade: cena_limpa.mm_por_unidade,
            versao_regras: regras.versao,
        };
        let laudo_limpo =
            inspecao::inspecionar_com_ocorrencias(&cena_limpa, &cena_limpa.ocorrencias, &regras);
        Ok(CalculoCorrecaoBloco::Pronto(Box::new(SaidaCorrecaoBloco {
            objeto,
            esperado,
            correcoes: feitas.len(),
            nova_posicao,
            novas_ocultas,
            novas_impressoes,
            nova_chave,
            novo_hash,
            bytes_glb,
            cena_limpa,
            laudo_limpo,
        })))
    }
}

/// Luminária criada pelo programa (por exemplo via "Pôr luminária aqui" de um bloco com B14).
/// Nunca usa a luz do arquivo importado diretamente: instancia uma [`Luz`] do Realista.
#[derive(Clone, Debug, PartialEq)]
pub struct LuminariaDaCena {
    pub id: Uuid,
    pub nome: String,
    pub luz: Luz,
    pub bloco_origem: Option<Id<ObjetoMalha>>,
}

/// Passo de histórico gerenciado na sessão (sincronizado com `modelo::Historico`).
#[derive(Clone, Debug)]
pub(super) enum PassoSessao {
    Projeto,
    CriarLuminaria(LuminariaDaCena),
}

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
    /// Compartilhada com a sessão (`Arc`): montar os itens não copia a cena.
    cena: Arc<Cena>,
    laudo_anterior: Option<Laudo>,
}

/// Mescla o laudo anterior com o resultado do reexame com regras mais novas: preserva todos os
/// achados anteriores e só acrescenta os que não existiam ainda, recomputando o resumo.
pub(crate) fn mesclar_laudo_aditivo(anterior: &Laudo, novo: Laudo) -> (Laudo, Vec<String>) {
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
        self.mudou_o_que_a_planta_le();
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
        self.geracao_peso_aux = self.geracao_peso_aux.wrapping_add(1);
        self.mudou_o_que_a_planta_le();
        Ok(())
    }

    /// Guarda os bytes JSON já serializados de um laudo na sessão.
    pub fn registrar_laudo_bytes(&mut self, chave: &ChaveDoLaudo, bytes: Vec<u8>) {
        self.laudos.insert(chave.nome_arquivo(), bytes);
        self.geracao_peso_aux = self.geracao_peso_aux.wrapping_add(1);
        self.mudou_o_que_a_planta_le();
    }

    /// Registra uma cena importada na sessão para a chave dada (por exemplo, antes de chamar
    /// [`Sessao::trocar_recurso`] com um recurso limpo novo).
    pub fn registrar_cena_importada(&mut self, chave: ChaveCena, cena: Cena) {
        self.importadas.insert(chave, Arc::new(cena));
        self.mudou_o_que_a_planta_le();
        self.invalidar_cena();
    }

    /// Quais objetos de malha do projeto precisam de exame para `versao_regras_atual`: os que não
    /// têm `laudo`, os que citam um laudo ausente/ilegível no pacote, ou os que têm `versao_regras`
    /// menor que `versao_regras_atual` (e têm cena carregada na sessão).
    pub fn objetos_para_reexaminar(&self, versao_regras_atual: u32) -> Vec<Id<ObjetoMalha>> {
        self.elegiveis_para_reexame(versao_regras_atual)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    /// Os objetos de [`Sessao::objetos_para_reexaminar`], cada um com o laudo anterior já lido. O
    /// JSON do laudo é lido uma vez aqui, e não de novo ao montar os itens do exame.
    fn elegiveis_para_reexame(
        &self,
        versao_regras_atual: u32,
    ) -> Vec<(Id<ObjetoMalha>, Option<Laudo>)> {
        let mut elegiveis = Vec::new();
        for (id, objeto) in self.projeto.malhas().iter() {
            if !self.importadas.contains_key(&ChaveCena::do_objeto(objeto)) {
                continue;
            }
            let laudo_anterior = objeto
                .laudo
                .as_ref()
                .and_then(|c| self.laudos.get(&c.nome_arquivo()))
                .and_then(|b| serde_json::from_slice::<Laudo>(b).ok());
            let precisa = match &objeto.laudo {
                None => true,
                Some(chave) => {
                    laudo_anterior.is_none() || chave.versao_regras < versao_regras_atual
                }
            };
            if precisa {
                elegiveis.push((id, laudo_anterior));
            }
        }
        elegiveis
    }

    /// Monta os itens imutáveis de exame para os objetos elegíveis.
    fn montar_itens_de_exame(&self, versao_regras_atual: u32) -> Vec<ItemDeExame> {
        let mut itens = Vec::new();
        for (id, laudo_anterior) in self.elegiveis_para_reexame(versao_regras_atual) {
            let Some(objeto) = self.projeto.obter(id) else {
                continue;
            };
            let Some(recurso) = self.projeto.obter(objeto.recurso) else {
                continue;
            };
            let Some(cena) = self.importadas.get(&ChaveCena::do_objeto(objeto)) else {
                continue;
            };
            let mm_por_unidade = objeto.mm_por_unidade.unwrap_or(cena.mm_por_unidade);
            itens.push(ItemDeExame {
                objeto: id,
                nome: objeto.nome.clone(),
                hash_recurso: recurso.hash.clone(),
                mm_por_unidade,
                cena: Arc::clone(cena),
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
        self.mudou_o_que_a_planta_le();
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
        self.recusar_se_do_arquiteto(&[objeto])?;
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
        self.recusar_se_do_arquiteto(&[objeto])?;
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
        self.laudos_pendentes.remove(&objeto);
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
        self.trocar_recurso_interno(
            objeto,
            novo_recurso,
            nova_chave_de_laudo,
            false,
            false,
            modelo::TRECHO_PARTES_REMOVIDAS,
        )
    }

    /// Troca o recurso registrando o arquivo recebido em `arquivo_original` (o projeto guarda só a
    /// impressão digital dele). `trecho` é o que o crédito do acervo passa a dizer da
    /// malha (ver [`ObjetoMalha::registrar_mudanca_de_malha`]): a malha simplificada, as texturas reduzidas.
    pub(crate) fn trocar_recurso_registrando_arquivo(
        &mut self,
        objeto: Id<ObjetoMalha>,
        novo_recurso: Id<Recurso>,
        nova_chave_de_laudo: Option<ChaveDoLaudo>,
        trecho: &str,
    ) -> Result<(), ErroQuarentena> {
        self.trocar_recurso_interno(
            objeto,
            novo_recurso,
            nova_chave_de_laudo,
            true,
            true,
            trecho,
        )
    }

    fn trocar_recurso_interno(
        &mut self,
        objeto: Id<ObjetoMalha>,
        novo_recurso: Id<Recurso>,
        nova_chave_de_laudo: Option<ChaveDoLaudo>,
        registrar_arquivo: bool,
        limpar_mm_por_unidade: bool,
        trecho: &str,
    ) -> Result<(), ErroQuarentena> {
        self.recusar_se_do_arquiteto(&[objeto])?;
        self.sair_do_modo_antes_de_agir();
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
        let registro_arquivo = if registrar_arquivo {
            self.registro_ao_trocar_recurso(&atual)
        } else {
            None
        };
        let unidade_nova = if limpar_mm_por_unidade {
            None
        } else {
            atual.mm_por_unidade
        };
        let nova_cena = self
            .importadas
            .get(&ChaveCena::nova(novo_recurso, unidade_nova))
            .map(Arc::as_ref);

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
                    if recurso_anterior != novo_recurso
                        && let Some(registro) = &registro_arquivo
                    {
                        m.arquivo_original = Some(registro.clone());
                    }
                    if recurso_anterior != novo_recurso {
                        // A malha deixou de ser a gerada: a receita sai.
                        m.parametrico = None;
                    }
                    m.recurso = novo_recurso;
                    if limpar_mm_por_unidade {
                        m.mm_por_unidade = None;
                    }
                    if m.recurso_original == Some(novo_recurso) {
                        m.recurso_original = None;
                    }
                    m.laudo = nova_chave_de_laudo.clone();
                    m.partes_ocultas = novas_ocultas.clone();
                    m.impressoes_das_partes = novas_imp_ocultas.clone();
                    m.partes_em_quarentena = novas_quar.clone();
                    m.impressoes_das_partes_em_quarentena = novas_imp_quar.clone();
                    if recurso_anterior != novo_recurso {
                        m.registrar_mudanca_de_malha(trecho);
                    }
                })?;
                if recurso_anterior != novo_recurso {
                    super::eletro::remover_recurso_sem_uso(tx, recurso_anterior)?;
                }
                Ok(())
            })
            .map_err(ErroQuarentena::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }

    /// Laudo mais atualizado do bloco: prefere o laudo pendente (que já mescla regras novas) e
    /// cai para o laudo gravado no pacote.
    pub fn laudo_efetivo(&self, objeto: Id<ObjetoMalha>) -> Option<Laudo> {
        if let Some(p) = self.laudos_pendentes.get(&objeto) {
            return Some(p.laudo.clone());
        }
        self.laudo_do_objeto(objeto)
    }

    /// Caixa P99 (em mm, espaço local do bloco) vinda do laudo efetivo do objeto, se existir.
    pub fn caixa_p99_do_objeto(&self, objeto: Id<ObjetoMalha>) -> Option<[f64; 6]> {
        self.laudo_efetivo(objeto)?.resumo.caixa_p99_mm
    }

    /// Caixa P99 do bloco no espaço da vista (mm, Z para cima). O laudo guarda a caixa no espaço do
    /// arquivo, em que o eixo "para cima" pode ser Y (glTF): ela gira pelo mesmo eixo que a malha
    /// desenhada. Sem a cena importada do bloco não há como girar, então não vale (a caixa cai para
    /// as impressões ou para o cubo padrão).
    pub fn caixa_p99_do_objeto_na_vista(&self, objeto: Id<ObjetoMalha>) -> Option<[f64; 6]> {
        let caixa = self.caixa_p99_do_objeto(objeto)?;
        let malha = self.projeto.malhas().obter(objeto)?;
        let importada = self.importadas.get(&ChaveCena::do_objeto(malha))?;
        Some(vista3d::caixa_p99_no_espaco_da_vista(importada, caixa))
    }

    /// Caixa P99 de cada bloco em quarentena que tem uma, no espaço da vista: a planta desenha o
    /// contorno com a mesma caixa que a vista 3D (ver `Mundo::caixas_p99`).
    pub fn caixas_p99_da_planta(&self) -> BTreeMap<Id<ObjetoMalha>, [f64; 6]> {
        self.projeto
            .malhas()
            .iter()
            .filter(|(_, m)| m.tem_quarentena())
            .filter_map(|(id, _)| Some((id, self.caixa_p99_do_objeto_na_vista(id)?)))
            .collect()
    }

    /// Caixas laranja tracejadas de todos os blocos e partes em quarentena no projeto atual.
    pub fn caixas_de_quarentena(&self) -> Vec<CaixaDeQuarentena> {
        vista3d::caixas_de_quarentena(&self.projeto, |id| self.caixa_p99_do_objeto_na_vista(id))
    }

    /// Quantidade de blocos com quarentena (bloco inteiro ou partes isoladas), para a barra de
    /// status ("N blocos isolados").
    pub fn contagem_blocos_isolados(&self) -> usize {
        self.projeto
            .malhas()
            .iter()
            .filter(|(_, m)| m.tem_quarentena())
            .count()
    }

    /// Texto de tooltip/rodapé quando um bloco isolado em quarentena está selecionado:
    /// `"Bloco isolado: <frase o_que_e do achado mais grave>"`.
    pub fn texto_bloco_isolado(&self, objeto: Id<ObjetoMalha>) -> Option<String> {
        let m = self.projeto.obter(objeto)?;
        if !m.tem_quarentena() {
            return None;
        }
        let frase = self
            .laudo_efetivo(objeto)
            .and_then(|laudo| achado_mais_grave(&laudo.achados).cloned())
            .map(|achado| inspecao::textos(&achado).o_que_e.to_owned())
            .or_else(|| {
                m.quarentena
                    .as_ref()
                    .and_then(|q| texto_por_codigos_quarentena(&q.codigos))
            })
            .unwrap_or_else(|| "Este bloco foi isolado por problemas na geometria.".to_owned());
        Some(format!("Bloco isolado: {frase}"))
    }

    /// Texto de rodapé/tooltip para a seleção atual, se houver um único bloco isolado selecionado.
    pub fn texto_rodape_selecao_isolada(&self) -> Option<String> {
        if self.selecao.len() != 1 {
            return None;
        }
        match self.selecao.itens().next() {
            Some(Item::Decoracao(id)) => self.texto_bloco_isolado(id),
            _ => None,
        }
    }

    /// Verdadeiro quando o bloco tem achado B14 (luz ou emissão embutida) no laudo efetivo.
    pub fn bloco_tem_luminaria_b14(&self, objeto: Id<ObjetoMalha>) -> bool {
        self.laudo_efetivo(objeto)
            .is_some_and(|l| l.achados.iter().any(|a| a.codigo == Codigo::B14))
    }

    /// Lista todos os itens do painel "Blocos com problema": blocos em quarentena inteira,
    /// blocos com partes em quarentena e blocos presentes em [`Sessao::laudos_pendentes`].
    pub fn blocos_com_problema(&self) -> Vec<ItemBlocoComProblema> {
        let mut ids: BTreeSet<Id<ObjetoMalha>> = BTreeSet::new();
        for (id, m) in self.projeto.malhas().iter() {
            if m.tem_quarentena() {
                ids.insert(id);
            }
        }
        for &id in self.laudos_pendentes.keys() {
            if self.projeto.malhas().contem(id) {
                ids.insert(id);
            }
        }
        let mut itens = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(m) = self.projeto.obter(id) else {
                continue;
            };
            let laudo = self.laudo_efetivo(id);
            let mut achados = Vec::new();
            let mut pode_corrigir = false;
            let mut tem_luminaria_b14 = false;
            if let Some(l) = &laudo {
                for a in &l.achados {
                    let t = inspecao::textos(a);
                    let automatica = a.correcao == Correcao::Automatica;
                    if automatica {
                        pode_corrigir = true;
                    }
                    if a.codigo == Codigo::B14 {
                        tem_luminaria_b14 = true;
                    }
                    achados.push(AchadoDoPainel {
                        codigo: a.codigo.rotulo().to_owned(),
                        gravidade: a.gravidade,
                        o_que_e: t.o_que_e.to_owned(),
                        o_que_acontece: t.o_que_acontece.to_owned(),
                        o_que_fazer: t.o_que_fazer.to_owned(),
                        automatica,
                    });
                }
            } else if let Some(q) = &m.quarentena {
                for cod in &q.codigos {
                    if let Some(c) = codigo_de_rotulo(cod) {
                        let sint = achado_sintetico_para_texto(c);
                        let t = inspecao::textos(&sint);
                        achados.push(AchadoDoPainel {
                            codigo: cod.clone(),
                            gravidade: sint.gravidade,
                            o_que_e: t.o_que_e.to_owned(),
                            o_que_acontece: t.o_que_acontece.to_owned(),
                            o_que_fazer: t.o_que_fazer.to_owned(),
                            automatica: false,
                        });
                    }
                }
            }
            itens.push(ItemBlocoComProblema {
                objeto: id,
                nome: m.nome.clone(),
                bloco_inteiro_isolado: m.em_quarentena(),
                partes_isoladas: m.partes_em_quarentena.len(),
                tem_laudo_pendente: self.laudos_pendentes.contains_key(&id),
                achados,
                pode_corrigir,
                tem_luminaria_b14,
            });
        }
        itens.sort_by(|a, b| a.nome.cmp(&b.nome).then_with(|| a.objeto.cmp(&b.objeto)));
        itens
    }

    /// Aplica as correções automáticas do laudo ao bloco (botão **Corrigir** do painel). É a
    /// sequência de [`Sessao::preparar_correcao_bloco`], [`EntradaCorrecaoBloco::calcular`] (que
    /// não toca na sessão e pode rodar em segundo plano) e [`Sessao::aplicar_correcao_bloco`].
    ///
    /// - Se sobrar algum achado `Bloqueante` depois da correção, devolve
    ///   [`ResultadoCorrecaoBloco::SobrouBloqueante`] avisando que não deu, sem mudar o projeto.
    /// - Caso contrário, gera a versão limpa (`.glb`), registra o arquivo recebido em
    ///   `arquivo_original` (se o bloco ainda não tem registro), atualiza o laudo e tira o bloco da
    ///   quarentena numa única transação de desfazer/refazer.
    pub fn corrigir_bloco(
        &mut self,
        objeto: Id<ObjetoMalha>,
    ) -> Result<ResultadoCorrecaoBloco, ErroQuarentena> {
        let entrada = self.preparar_correcao_bloco(objeto)?;
        match entrada.calcular()? {
            CalculoCorrecaoBloco::Resultado(resultado) => Ok(resultado),
            CalculoCorrecaoBloco::Pronto(saida) => self.aplicar_correcao_bloco(*saida),
        }
    }

    /// Copia do bloco o que o cálculo da correção precisa. Não calcula nada, para a sessão ficar
    /// livre enquanto [`EntradaCorrecaoBloco::calcular`] roda em segundo plano.
    pub fn preparar_correcao_bloco(
        &self,
        objeto: Id<ObjetoMalha>,
    ) -> Result<EntradaCorrecaoBloco, ErroQuarentena> {
        self.recusar_se_do_arquiteto(&[objeto])?;
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?
            .clone();
        let cena = self
            .importadas
            .get(&ChaveCena::do_objeto(&atual))
            .map(|c| c.as_ref().clone())
            .ok_or_else(|| {
                ErroQuarentena::Invalido(
                    "a geometria deste bloco não está carregada na sessão".into(),
                )
            })?;
        Ok(EntradaCorrecaoBloco {
            objeto,
            tem_quarentena_ou_pendente: atual.tem_quarentena()
                || self.laudos_pendentes.contains_key(&objeto),
            laudo: self.laudo_efetivo(objeto),
            cena,
            esperado: atual,
        })
    }

    /// Grava no projeto uma correção já calculada. Recusa, sem gravar nada, se o bloco não é mais o
    /// que era quando a correção começou: a pessoa mexeu nele enquanto o cálculo rodava.
    pub fn aplicar_correcao_bloco(
        &mut self,
        saida: SaidaCorrecaoBloco,
    ) -> Result<ResultadoCorrecaoBloco, ErroQuarentena> {
        self.recusar_se_do_arquiteto(&[saida.objeto])?;
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        if self.projeto.obter(saida.objeto) != Some(&saida.esperado) {
            return Err(ErroQuarentena::Invalido(format!(
                "o bloco {} mudou enquanto a correção era calculada; nada foi alterado. Tente de novo.",
                saida.esperado.nome
            )));
        }
        let SaidaCorrecaoBloco {
            objeto,
            esperado,
            correcoes,
            nova_posicao,
            novas_ocultas,
            novas_impressoes,
            nova_chave,
            novo_hash,
            bytes_glb,
            cena_limpa,
            laudo_limpo,
        } = saida;
        let nome = esperado.nome.clone();
        let nome_glb = format!("{nome}.glb");
        let nome_glb_tx = nome_glb.clone();
        let recurso_anterior = esperado.recurso;
        let recurso_existente = self
            .projeto
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == novo_hash)
            .map(|(id, _)| id);

        let registro_arquivo = self.registro_ao_trocar_recurso(&esperado);
        let chave_laudo = nova_chave.clone();
        let (novo_recurso_id, registro) = self
            .projeto
            .transacao(&format!("Corrigir {nome}"), move |tx| {
                let novo_recurso = match recurso_existente {
                    Some(id) => id,
                    None => tx.inserir(Recurso {
                        hash: novo_hash.clone(),
                        extensao: "glb".into(),
                        nome_original: nome_glb_tx.clone(),
                    }),
                };
                tx.alterar(objeto, |m| {
                    if recurso_anterior != novo_recurso {
                        // A malha mudou: a receita de eletrodoméstico gerado não vale mais.
                        m.parametrico = None;
                        m.registrar_mudanca_de_malha(modelo::TRECHO_MALHA_CORRIGIDA);
                        if let Some(registro) = &registro_arquivo {
                            m.arquivo_original = Some(registro.clone());
                        }
                    }
                    m.recurso = novo_recurso;
                    // GLB está em metros: a unidade do OBJ/DXF original não vale mais no bloco.
                    m.mm_por_unidade = None;
                    if let Some(pos) = nova_posicao {
                        m.posicao = pos;
                    }
                    m.partes_ocultas = novas_ocultas.clone();
                    m.impressoes_das_partes = novas_impressoes.clone();
                    m.laudo = Some(nova_chave.clone());
                    m.quarentena = None;
                    m.partes_em_quarentena.clear();
                    m.impressoes_das_partes_em_quarentena.clear();
                })?;
                if recurso_anterior != novo_recurso {
                    super::eletro::remover_recurso_sem_uso(tx, recurso_anterior)?;
                }
                Ok(novo_recurso)
            })
            .map_err(ErroQuarentena::Projeto)?;

        self.importadas
            .insert(ChaveCena::nova(novo_recurso_id, None), Arc::new(cena_limpa));
        let hash_rec = self
            .projeto
            .obter(novo_recurso_id)
            .map(|r| r.hash.clone())
            .unwrap_or_default();
        self.arquivos.entry(hash_rec).or_insert(ArquivosDoRecurso {
            nome_arquivo: nome_glb,
            extensao_do_formato: "glb".into(),
            principal: bytes_glb.into(),
            externos: BTreeMap::new(),
        });
        let _ = self.registrar_laudo(&chave_laudo, &laudo_limpo);
        self.laudos_pendentes.remove(&objeto);
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(ResultadoCorrecaoBloco::Corrigido {
            correcoes,
            saiu_da_quarentena: true,
        })
    }

    /// Luminárias criadas na sessão (por exemplo via "Pôr luminária aqui" de blocos com B14).
    pub fn luminarias(&self) -> &[LuminariaDaCena] {
        &self.luminarias
    }

    /// Lista de [`Luz`] pronta para entrar em `OpcoesRealista::luzes`.
    pub fn luzes_realista(&self) -> Vec<Luz> {
        self.luminarias.iter().map(|l| l.luz.clone()).collect()
    }

    /// Os blocos de origem das luminárias que ainda existem no projeto, sem repetir. Cada um vira um
    /// objeto que não faz sombra no render: a lâmpada dentro do bloco não bloqueia a luz.
    pub fn blocos_que_nao_fazem_sombra(&self) -> Vec<ReferenciaObjeto> {
        let mut blocos: Vec<ReferenciaObjeto> = Vec::new();
        for origem in self.luminarias.iter().filter_map(|l| l.bloco_origem) {
            if !self.projeto.malhas().contem(origem) {
                continue;
            }
            let referencia = ReferenciaObjeto::Decoracao { malha: origem };
            if !blocos.contains(&referencia) {
                blocos.push(referencia);
            }
        }
        blocos
    }

    /// Cria uma luminária nossa ([`vista3d::realista::Luz`]) na posição em mm gravada em
    /// `dados_extras` do achado B14 do bloco (transformada pela posição do objeto no mundo), com
    /// potência padrão de [`POTENCIA_LUMINARIA_PADRAO_LM`] (800 lm) se o arquivo não informou,
    /// seleciona a luminária nova e registra no histórico de desfazer/refazer.
    pub fn por_luminaria_do_bloco(
        &mut self,
        objeto: Id<ObjetoMalha>,
    ) -> Result<LuminariaDaCena, ErroQuarentena> {
        if self.somente_leitura {
            return Err(ErroQuarentena::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(objeto)
            .ok_or(ErroQuarentena::Inexistente)?
            .clone();
        let laudo = self.laudo_efetivo(objeto).ok_or_else(|| {
            ErroQuarentena::Invalido("este bloco não possui laudo de inspeção".into())
        })?;
        // Prefere o achado B14 que contém `posicao_mm`; se não houver, aceita qualquer B14.
        let achado_b14 = laudo
            .achados
            .iter()
            .find(|a| {
                a.codigo == Codigo::B14
                    && a.dados_extras
                        .as_ref()
                        .and_then(extrair_posicao_mm)
                        .is_some()
            })
            .or_else(|| laudo.achados.iter().find(|a| a.codigo == Codigo::B14))
            .ok_or_else(|| {
                ErroQuarentena::Invalido("este bloco não possui luz embutida (B14) no laudo".into())
            })?;

        // B14 da cena importada carregada (importador novo) ou do laudo; ver `fonte_do_b14`.
        let (dados, antigo) = fonte_do_b14(
            self.importadas
                .get(&ChaveCena::do_objeto(&atual))
                .map(Arc::as_ref),
            achado_b14.dados_extras.as_ref(),
        );
        let posicao_local = dados
            .as_ref()
            .and_then(extrair_posicao_mm)
            .map(|p| if antigo { de_y_para_cima(p) } else { p })
            .or_else(|| {
                // Fallback para emissão no material (sem ponto de luz explícito): centro da caixa.
                self.importadas
                    .get(&ChaveCena::do_objeto(&atual))
                    .map(|c| caixa_da_decoracao(c))
                    .filter(|c| !c.e_vazia())
                    .map(|c| {
                        [
                            0.5 * (c.min[0] + c.max[0]),
                            0.5 * (c.min[1] + c.max[1]),
                            0.5 * (c.min[2] + c.max[2]),
                        ]
                    })
            })
            .unwrap_or([0.0, 0.0, 0.0]);
        let posicao_mundo = self
            .projeto
            .posicao_da_malha_na_obra(&atual)
            .aplicar(posicao_local);

        let potencia_lm = dados
            .as_ref()
            .map(|d| {
                if antigo {
                    sem_intensidade_inventada(d)
                } else {
                    d.clone()
                }
            })
            .as_ref()
            .and_then(extrair_potencia_lm)
            .unwrap_or(POTENCIA_LUMINARIA_PADRAO_LM);

        let eh_spot = dados
            .as_ref()
            .and_then(|d| d.get("tipo"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|t| t.eq_ignore_ascii_case("spot"));

        let luz = if eh_spot {
            Luz::spot(
                posicao_mundo,
                [0.0, 0.0, -1.0],
                60.0,
                0.25,
                potencia_lm,
                TEMPERATURA_LUMINARIA_PADRAO_K,
            )
        } else {
            Luz::pontual(posicao_mundo, potencia_lm, TEMPERATURA_LUMINARIA_PADRAO_K)
        };

        let luminaria = LuminariaDaCena {
            id: Uuid::new_v4(),
            nome: format!("Luminária ({})", atual.nome),
            luz,
            bloco_origem: Some(objeto),
        };
        self.luminarias.push(luminaria.clone());
        self.passos_desfazer
            .push(PassoSessao::CriarLuminaria(luminaria.clone()));
        self.passos_refazer.clear();
        self.selecao.selecionar_so(Item::Luminaria(luminaria.id));
        self.mensagem = format!("Luminária criada em {}.", atual.nome);
        Ok(luminaria)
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

fn codigo_de_rotulo(rotulo: &str) -> Option<Codigo> {
    Codigo::TODOS.iter().copied().find(|c| c.rotulo() == rotulo)
}

fn peso_gravidade(g: Gravidade) -> u8 {
    match g {
        Gravidade::Informacao => 0,
        Gravidade::Atencao => 1,
        Gravidade::Grave => 2,
        Gravidade::Bloqueante => 3,
    }
}

fn achado_mais_grave(achados: &[Achado]) -> Option<&Achado> {
    achados.iter().max_by(|a, b| {
        peso_gravidade(a.gravidade)
            .cmp(&peso_gravidade(b.gravidade))
            .then_with(|| b.codigo.cmp(&a.codigo))
    })
}

fn achado_sintetico_para_texto(codigo: Codigo) -> Achado {
    let gravidade = match codigo {
        Codigo::B01 | Codigo::B16 | Codigo::B18 => Gravidade::Bloqueante,
        Codigo::B05a | Codigo::B09 | Codigo::B19 => Gravidade::Grave,
        Codigo::B02i | Codigo::B04i | Codigo::B13 | Codigo::B15 => Gravidade::Informacao,
        _ => Gravidade::Atencao,
    };
    Achado {
        codigo,
        gravidade,
        parte: None,
        quantidade: 1,
        medida: None,
        correcao: Correcao::Nenhuma,
        dados_extras: None,
    }
}

fn texto_por_codigos_quarentena(codigos: &[String]) -> Option<String> {
    let sinteticos: Vec<Achado> = codigos
        .iter()
        .filter_map(|c| codigo_de_rotulo(c))
        .map(achado_sintetico_para_texto)
        .collect();
    let pior = achado_mais_grave(&sinteticos)?;
    Some(inspecao::textos(pior).o_que_e.to_owned())
}

/// De onde vem o B14 da luminária. A cena importada carregada (o importador novo, que já grava em Z
/// para cima) vence; sem ela, vale o achado do laudo. Devolve `(dados, antigo)`: `antigo` é o laudo
/// gravado antes da marca `"eixos": "z_para_cima"`, com a posição nos eixos do glTF (Y para cima).
fn fonte_do_b14(
    cena: Option<&Cena>,
    achado: Option<&serde_json::Value>,
) -> (Option<serde_json::Value>, bool) {
    let da_cena = cena
        .and_then(|c| {
            c.ocorrencias.iter().find(|o| {
                o.codigo == importador::CodigoDeOcorrencia::LuzEmbutida
                    && o.dados.as_ref().and_then(extrair_posicao_mm).is_some()
            })
        })
        .and_then(|o| o.dados.clone());
    if da_cena.is_some() {
        return (da_cena, false);
    }
    let novo = achado
        .and_then(|d| d.get("eixos"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|e| e == importador::gltf::EIXOS_Z_PARA_CIMA);
    (achado.cloned(), !novo)
}

/// Posição de um laudo antigo, nos eixos do glTF (Y para cima), em Z para cima.
fn de_y_para_cima(p: [f64; 3]) -> [f64; 3] {
    [p[0], -p[2], p[1]]
}

/// Dados de um laudo antigo sem a `intensidade` que o importador antigo inventava (1.0 quando o
/// arquivo não dava valor): o 1.0 não se distingue de um 1 cd verdadeiro, então não vale. Cai no
/// padrão de luminária.
fn sem_intensidade_inventada(dados: &serde_json::Value) -> serde_json::Value {
    let mut d = dados.clone();
    let inventada = d
        .get("intensidade")
        .and_then(serde_json::Value::as_f64)
        .is_some_and(|i| i == 1.0);
    if inventada && let Some(mapa) = d.as_object_mut() {
        mapa.remove("intensidade");
    }
    d
}

fn extrair_posicao_mm(dados: &serde_json::Value) -> Option<[f64; 3]> {
    let arr = dados.get("posicao_mm")?.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    let p = [arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?];
    p.iter().all(|v| v.is_finite()).then_some(p)
}

/// Potência da luminária em lúmens, a partir do dado B14 do arquivo. `potencia_lm` já vem em lúmens.
/// `intensidade` é a do arquivo, em candela na luz pontual e no spot (glTF): a pontual emite I × 4π
/// lm; o spot, I × 2π(1 − cos θ) lm, com θ o ângulo externo do cone (`angulo_externo_rad`, padrão
/// do glTF π/4). Luz direcional (lux) e dado sem valor utilizável dão `None`: a luminária leva o
/// padrão. Nunca se usa o número cru como lúmen.
fn extrair_potencia_lm(dados: &serde_json::Value) -> Option<f64> {
    if let Some(lm) = dados.get("potencia_lm").and_then(serde_json::Value::as_f64)
        && lm.is_finite()
        && lm > 0.0
    {
        return Some(lm);
    }
    let i = dados
        .get("intensidade")
        .and_then(serde_json::Value::as_f64)
        .filter(|i| i.is_finite() && *i > 0.0)?;
    let tipo = dados
        .get("tipo")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("point");
    let lm = match tipo {
        "point" => 4.0 * std::f64::consts::PI * i,
        "spot" => {
            let theta = dados
                .get("angulo_externo_rad")
                .and_then(serde_json::Value::as_f64)
                .filter(|t| t.is_finite() && *t > 0.0 && *t <= std::f64::consts::PI)
                .unwrap_or(std::f64::consts::FRAC_PI_4);
            2.0 * std::f64::consts::PI * (1.0 - theta.cos()) * i
        }
        _ => return None,
    };
    (lm.is_finite() && lm > 0.0).then_some(lm)
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;

    use importador::recursos::SemRecursos;

    use super::*;

    const CUBO_OBJ: &str = "o cubo\n\
v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\nv 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\n\
f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\nf 4 7 3\nf 4 8 7\nf 1 5 8\nf 1 8 4\nf 2 3 7\nf 2 7 6\n";

    /// O bloco de origem de cada luminária: só os que ainda existem, sem repetir.
    #[test]
    fn blocos_que_nao_fazem_sombra_sao_os_de_origem_existentes_sem_repetir() {
        let mut s = Sessao::nova();
        s.importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
            .expect("importar");
        let bloco = s
            .projeto
            .malhas()
            .iter()
            .next()
            .expect("o bloco importado")
            .0;
        let inexistente: Id<ObjetoMalha> = Id::novo();
        let luz = Luz::pontual([0.0, 0.0, 0.0], 100.0, 3000.0);
        let com_origem = |origem: Option<Id<ObjetoMalha>>| LuminariaDaCena {
            id: Uuid::new_v4(),
            nome: "Luminária de teste".to_owned(),
            luz: luz.clone(),
            bloco_origem: origem,
        };
        s.luminarias = vec![
            com_origem(Some(bloco)),
            com_origem(Some(bloco)),
            com_origem(None),
            com_origem(Some(inexistente)),
        ];
        assert_eq!(
            s.blocos_que_nao_fazem_sombra(),
            vec![ReferenciaObjeto::Decoracao { malha: bloco }]
        );
        s.luminarias.clear();
        assert!(s.blocos_que_nao_fazem_sombra().is_empty());
    }

    /// O exame recebe a cena que a sessão já guarda (um `Arc` compartilhado), e não uma cópia
    /// dela: montar os itens na thread da tela não custa a memória da cena.
    #[test]
    fn o_exame_compartilha_a_cena_da_sessao_e_nao_a_copia() {
        let mut s = Sessao::nova();
        s.importar_decoracao(CUBO_OBJ.as_bytes(), "cubo.obj", &SemRecursos)
            .expect("importar");
        // A sessão pode compartilhar a cena com outros guardados dela (a memória de reimportação):
        // o que conta é quantas referências o exame acrescenta.
        let antes = s
            .cenas_importadas()
            .values()
            .next()
            .map(Arc::strong_count)
            .expect("a cena está na sessão");
        // Uma versão de regras acima da do laudo: o objeto entra no exame.
        let itens = s.montar_itens_de_exame(inspecao::VERSAO_REGRAS_PADRAO + 1);
        assert_eq!(itens.len(), 1);
        let guardada = s
            .cenas_importadas()
            .values()
            .next()
            .expect("a cena está na sessão");
        assert!(Arc::ptr_eq(&itens[0].cena, guardada));
        // Uma referência a mais, a do item: nenhuma cópia.
        assert_eq!(Arc::strong_count(guardada), antes + 1);
    }
}
