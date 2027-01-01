//! A importação de modelos 3D na sessão: preparar (ler, examinar, corrigir, gerar versão limpa e
//! sugerir, sem mudar o projeto) e confirmar (uma transação desfazível). Os tipos da tela estão
//! em [`crate::importacao`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use importador::recursos::{ErroRecurso, Recursos, SemRecursos};
use importador::{Acompanhamento, Cena, ErroImportacao, Formato};
use modelo::{
    Ambiente, Chapa, ChaveDoLaudo, Fitas, Id, Medida, Movel, ObjetoMalha, Origem,
    PadraoConstrutivo, Papel, ParteDaMalha, PontoPlanta, Projeto, Quarentena, Recurso,
    Transformacao,
};
use vista3d::{ChaveCena, VersaoDoRecurso};

use super::{ErroImportar, Sessao};
use crate::importacao::{
    ComoEntra, Importacao, LimitesDeEspessura, PedidoDeMaterial, ResultadoDaImportacao,
    SaidaDoExame, examinar_e_limpar_com, materiais_provisorios, opcoes_de_leitura,
};
use crate::leitura_de_modelo;
use crate::original_recebido::{FonteDoOriginal, OriginalRecebido, ler_do_disco};
use crate::recurso_arquivo::hash_sha256;
use crate::selecao::Item;

/// Folga entre a obra existente e uma decoração importada, em mm.
const FOLGA_DA_IMPORTACAO: f64 = 500.0;

/// Entrada de cache para reaproveitar a versão limpa e o laudo quando o mesmo arquivo
/// (mesmo SHA-256) é reimportado na sessão ou no projeto. A cena limpa e os bytes limpos são
/// compartilhados (`Arc`) com a sessão. A cena corrigida só existe quando o laudo tem B17 (só o
/// B17 a lê), e fica aqui depois que a tela fecha, para o B17 na reimportação.
#[derive(Clone, Debug)]
pub(crate) struct CacheDeReimportacao {
    pub formato: Formato,
    pub unidade_informada_original: bool,
    pub mm_por_unidade_original: f64,
    pub externos: Arc<BTreeMap<String, Vec<u8>>>,
    pub saida: SaidaDoExame,
}

/// Adaptador de [`Recursos`] que registra o nome e os bytes de cada arquivo externo que o
/// importador consegue ler.
struct Registrador<'a> {
    interno: &'a dyn Recursos,
    lidos: RefCell<BTreeMap<String, Vec<u8>>>,
}

impl Recursos for Registrador<'_> {
    fn ler(&self, nome: &str, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso> {
        let bytes = self.interno.ler(nome, max_bytes)?;
        self.lidos
            .borrow_mut()
            .insert(nome.to_string(), bytes.clone());
        Ok(bytes)
    }
}

/// O pedido de uma importação, sem a sessão: é `Send`, então a leitura, o exame, a correção e a
/// versão limpa podem rodar numa thread de trabalho. Vem de [`Sessao::pedido_de_importacao`].
pub struct PedidoDeImportacao {
    limites: LimitesDeEspessura,
    cache_reimportacao: BTreeMap<String, Arc<CacheDeReimportacao>>,
}

impl PedidoDeImportacao {
    /// Lê, examina, corrige, gera a versão limpa `.glb` e mede o modelo de `bytes`, como
    /// [`Sessao::preparar_importacao`], mas sem a sessão.
    ///
    /// Progresso na mesma barra:
    /// - leitura: 0% a 70%;
    /// - exame (`inspecao::inspecionar_acompanhado`): 70% a 85%;
    /// - correção, versão limpa e releitura: 85% a 100%.
    ///
    /// Cancelar pelo `acomp` interrompe em qualquer fase com [`ErroImportacao::Cancelado`].
    /// Se o arquivo já foi importado antes (mesmo SHA-256), reaproveita a versão limpa e o laudo.
    pub fn preparar(
        self,
        bytes: &[u8],
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
    ) -> Result<Importacao, ErroImportar> {
        self.preparar_compartilhado(Arc::from(bytes), nome_arquivo, recursos, acomp)
    }

    /// Como [`Self::preparar`], compartilhando um buffer [`Arc<[u8]>`] sem copiar um `.skp`
    /// grande na memória.
    pub fn preparar_compartilhado(
        self,
        bytes: Arc<[u8]>,
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
    ) -> Result<Importacao, ErroImportar> {
        self.preparar_com_examinador_compartilhado(
            bytes,
            nome_arquivo,
            recursos,
            acomp,
            inspecao::inspecionar_acompanhado,
        )
    }

    /// Variante de [`PedidoDeImportacao::preparar`] que recebe o examinador (usada em testes para
    /// simular pânico no exame e validar a quarentena de segurança `B00`).
    pub fn preparar_com_examinador<F>(
        self,
        bytes: &[u8],
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
        examinador: F,
    ) -> Result<Importacao, ErroImportar>
    where
        F: FnOnce(
            &Cena,
            &[importador::Ocorrencia],
            &inspecao::RegrasDeInspecao,
            &Acompanhamento,
        ) -> inspecao::Laudo,
    {
        self.preparar_com_examinador_compartilhado(
            Arc::from(bytes),
            nome_arquivo,
            recursos,
            acomp,
            examinador,
        )
    }

    /// Implementação unificada com [`Arc<[u8]>`] e examinador configurável.
    pub fn preparar_com_examinador_compartilhado<F>(
        self,
        bytes: Arc<[u8]>,
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
        examinador: F,
    ) -> Result<Importacao, ErroImportar>
    where
        F: FnOnce(
            &Cena,
            &[importador::Ocorrencia],
            &inspecao::RegrasDeInspecao,
            &Acompanhamento,
        ) -> inspecao::Laudo,
    {
        let fonte = FonteDoOriginal::Memoria(Arc::clone(&bytes));
        self.preparar_com_fonte(bytes, fonte, nome_arquivo, recursos, acomp, examinador)
    }

    /// Como [`PedidoDeImportacao::preparar`], lendo o arquivo do `caminho`: confere o tamanho antes
    /// de ler, lê uma cópia só, e os bytes saem da memória quando o modelo foi lido (as decisões
    /// que precisam do arquivo o relêem do disco). `nome_arquivo` é o nome que a pessoa vê, com a
    /// extensão.
    pub fn preparar_do_disco(
        self,
        caminho: &Path,
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
    ) -> Result<Importacao, ErroImportar> {
        self.preparar_do_disco_com_aviso(caminho, nome_arquivo, recursos, acomp, &mut |_: u64| true)
    }

    /// Como [`PedidoDeImportacao::preparar_do_disco`], mas antes de ler um .skp chama `autorizar` com a
    /// memória estimada em bytes (`leitor_skp::memoria_estimada`). `false` cancela com
    /// [`ErroImportacao::Cancelado`], sem ler o modelo. A chamada vem depois da consulta ao cache (uma
    /// reimportação reaproveitada não pergunta) e acontece uma vez; outros formatos nunca chamam.
    pub fn preparar_do_disco_com_aviso(
        self,
        caminho: &Path,
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
        autorizar: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Importacao, ErroImportar> {
        if acomp.cancelado() {
            return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
        }
        let bytes = ler_do_disco(caminho).map_err(ErroImportar::Arquivo)?;
        let fonte = FonteDoOriginal::Disco(caminho.to_path_buf());
        self.preparar_com_fonte_e_aviso(
            bytes,
            fonte,
            nome_arquivo,
            recursos,
            acomp,
            inspecao::inspecionar_acompanhado,
            autorizar,
            OrigemDaLeitura::DeFora,
        )
    }

    /// Corpo comum das importações: `fonte` diz de onde o arquivo veio. Com `Disco`, `bytes` é
    /// entregue por valor à leitura, e nada o segura depois do exame.
    fn preparar_com_fonte<F>(
        self,
        bytes: Arc<[u8]>,
        fonte: FonteDoOriginal,
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
        examinador: F,
    ) -> Result<Importacao, ErroImportar>
    where
        F: FnOnce(
            &Cena,
            &[importador::Ocorrencia],
            &inspecao::RegrasDeInspecao,
            &Acompanhamento,
        ) -> inspecao::Laudo,
    {
        self.preparar_com_fonte_e_aviso(
            bytes,
            fonte,
            nome_arquivo,
            recursos,
            acomp,
            examinador,
            &mut |_: u64| true,
            OrigemDaLeitura::DeFora,
        )
    }

    /// [`PedidoDeImportacao::preparar_com_fonte`] com `autorizar` (ver
    /// [`PedidoDeImportacao::preparar_do_disco_com_aviso`]).
    #[allow(clippy::too_many_arguments)]
    fn preparar_com_fonte_e_aviso<F>(
        self,
        bytes: Arc<[u8]>,
        fonte: FonteDoOriginal,
        nome_arquivo: &str,
        recursos: &dyn Recursos,
        acomp: &Acompanhamento,
        examinador: F,
        autorizar: &mut dyn FnMut(u64) -> bool,
        origem: OrigemDaLeitura,
    ) -> Result<Importacao, ErroImportar>
    where
        F: FnOnce(
            &Cena,
            &[importador::Ocorrencia],
            &inspecao::RegrasDeInspecao,
            &Acompanhamento,
        ) -> inspecao::Laudo,
    {
        if acomp.cancelado() {
            return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
        }

        let caminho = std::path::Path::new(nome_arquivo);
        let nome_base = caminho.file_name().map_or_else(
            || nome_arquivo.to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let nome = caminho
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("Decoração")
            .to_string();

        let hash_original = hash_sha256(&bytes);
        let tamanho = bytes.len() as u64;

        // Reimportação do mesmo arquivo (mesmo SHA-256 e mesmos externos): reaproveita a versão
        // limpa e o laudo já guardados.
        if let Some(cache) = self.cache_reimportacao.get(&hash_original) {
            let externos_iguais = cache.externos.iter().all(|(nome_ext, bytes_ext)| {
                recursos
                    .ler(nome_ext, bytes_ext.len().saturating_add(1))
                    .is_ok_and(|lidos| lidos == *bytes_ext)
            });
            if externos_iguais {
                if acomp.cancelado() {
                    return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
                }
                acomp.trecho(0.0, 1.0);
                acomp.etapa("Reaproveitando versão limpa", 1);
                acomp.avancar(1);
                let original = OriginalRecebido {
                    nome_arquivo: nome_base,
                    tamanho,
                    sha256: hash_original,
                    fonte,
                    externos: Arc::clone(&cache.externos),
                };
                return Ok(Importacao::nova_examinada(
                    original,
                    nome,
                    cache.formato,
                    cache.unidade_informada_original,
                    cache.mm_por_unidade_original,
                    cache.saida.clone(),
                    self.limites,
                    true,
                ));
            }
        }

        let extensao = caminho.extension().and_then(|e| e.to_str());
        let formato = Formato::detectar(extensao, &bytes).ok_or_else(|| {
            ErroImportar::Arquivo(ErroImportacao::FormatoDesconhecido {
                extensao: extensao.map(str::to_string),
            })
        })?;
        // Um .skp pode precisar de muita memória: quem importa confirma antes da leitura. Os outros
        // formatos não perguntam. Um .skp que a leitura recusaria antes de ler (`None`) não pergunta:
        // segue, e a leitura dá o erro de sempre.
        #[cfg(feature = "skp")]
        {
            if formato == Formato::Skp
                && let Some(memoria) =
                    leitor_skp::memoria_estimada(&bytes, &leitor_skp::Opcoes::default())
                && !autorizar(memoria)
            {
                return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
            }
        }
        #[cfg(not(feature = "skp"))]
        let _ = autorizar;

        let registrador = Registrador {
            interno: recursos,
            lidos: RefCell::new(BTreeMap::new()),
        };

        // Fase 1: leitura do arquivo original (0% a 70%).
        acomp.trecho(0.0, 0.70);
        // A importação pela tela não tem prazo para o .skp: quem a pede pode cancelar (o `acomp`),
        // e a leitura de um .skp grande é o trabalho todo.
        let cena_lida = leitura_de_modelo::ler_com_prazo_compartilhado(
            formato,
            bytes,
            &registrador,
            &opcoes_de_origem(formato, origem),
            acomp,
            std::time::Duration::MAX,
        )
        .map_err(ErroImportar::Arquivo)?;
        if acomp.cancelado() {
            return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
        }

        let unidade_informada_original = cena_lida.unidade_informada;
        let mm_por_unidade_original = cena_lida.mm_por_unidade;

        let original = OriginalRecebido {
            nome_arquivo: nome_base,
            tamanho,
            sha256: hash_original,
            fonte,
            externos: Arc::new(registrador.lidos.into_inner()),
        };

        // Fases 2 e 3: exame (70%–85%) + correção, escrita GLB e releitura (85%–100%).
        let regras = inspecao::RegrasDeInspecao::padrao();
        let saida = examinar_e_limpar_com(cena_lida, &regras, acomp, examinador)?;

        Ok(Importacao::nova_examinada(
            original,
            nome,
            formato,
            unidade_informada_original,
            mm_por_unidade_original,
            saida,
            self.limites,
            false,
        ))
    }

    /// Lê o arquivo `.glb` do item `id` no acervo (com conferência de tamanho e sha256) e
    /// interpreta a cena 3D, **sem a sessão**: pode rodar numa thread de trabalho enquanto a
    /// interface segue respondendo. `acomp` mostra o progresso e cancela a leitura (cancelada, dá
    /// [`ErroImportacao::Cancelado`]).
    ///
    /// O resultado entra no projeto em uma única transação desfazível via
    /// [`Sessao::aplicar_objeto_do_acervo_preparado`].
    pub fn preparar_objeto_do_acervo(
        self,
        acervo: &acervo::Acervos,
        id: &str,
        acomp: &Acompanhamento,
    ) -> Result<ObjetoDoAcervoPreparado, ErroImportar> {
        if acomp.cancelado() {
            return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
        }
        let item = acervo.item(id).ok_or_else(|| {
            ErroImportar::Acervo(format!("não há o item {id:?} no acervo instalado"))
        })?;
        if item.categoria != acervo::Categoria::Objeto {
            return Err(ErroImportar::Acervo(format!(
                "o item {id:?} não é um objeto (é de {})",
                item.categoria.nome()
            )));
        }
        let bytes = acervo
            .ler_arquivo(id, acervo::Papel::Objeto)
            .map_err(|e| ErroImportar::Acervo(e.to_string()))?;
        // O nome do arquivo (e do recurso guardado) traz o id do acervo, sem barras.
        let nome_arquivo = format!("{}.glb", id.replace('/', "__"));
        let mut importacao = self.preparar(&bytes, &nome_arquivo, &SemRecursos, acomp)?;
        importacao.definir_nome(item.nome.clone());
        importacao.definir_credito(credito_do_item(item));
        Ok(ObjetoDoAcervoPreparado {
            id: id.to_owned(),
            importacao,
            aviso: None,
        })
    }

    /// Lê um objeto da biblioteca da empresa (o `glb` já foi conferido pelo sha256 por quem o lê do
    /// disco) e interpreta a cena, sem a sessão, como [`PedidoDeImportacao::preparar_objeto_do_acervo`].
    /// O exame roda de novo aqui: o que sai da biblioteca passa pelo mesmo caminho de qualquer
    /// importação.
    /// `arquivo` é o nome que o GLB leva no projeto (ver [`crate::biblioteca_empresa::arquivo_do_item`]): com o código
    /// do item, guardado de novo ele ainda acha a origem.
    pub fn preparar_objeto_da_biblioteca(
        self,
        glb: &[u8],
        nome: &str,
        arquivo: &str,
        credito: Option<modelo::CreditoDoObjeto>,
        acomp: &Acompanhamento,
    ) -> Result<ObjetoDoAcervoPreparado, ErroImportar> {
        if acomp.cancelado() {
            return Err(ErroImportar::Arquivo(ErroImportacao::Cancelado));
        }
        let bytes: Arc<[u8]> = Arc::from(glb);
        let fonte = FonteDoOriginal::Memoria(Arc::clone(&bytes));
        let mut importacao = self.preparar_com_fonte_e_aviso(
            bytes,
            fonte,
            arquivo,
            &SemRecursos,
            acomp,
            inspecao::inspecionar_acompanhado,
            &mut |_: u64| true,
            OrigemDaLeitura::DoPrograma,
        )?;
        importacao.definir_nome(nome.to_owned());
        // O crédito gravado no item vale mais que o achado pelo hash no projeto (ver `confirmar_sem_mensagem`).
        importacao.definir_credito(credito);
        // B06, B12 e B17: a pessoa já decidiu ao importar (é o que deixou o objeto guardável), e o GLB guardado é a
        // versão que ela aceitou. Perguntar de novo deixaria o objeto guardado sem inserção possível (B2, e o B17
        // que sobrava). A decisão de quem importa vale aqui também.
        manter_decisoes_da_biblioteca(&mut importacao)?;
        Ok(ObjetoDoAcervoPreparado {
            id: ID_DA_BIBLIOTECA.to_owned(),
            importacao,
            aviso: None,
        })
    }
}

/// De onde vem o GLB que se lê: de fora (o limite de 4 milhões) ou gravado pelo próprio programa (a versão
/// limpa de um item da biblioteca, com o limite de 10 milhões de `da_versao_limpa`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OrigemDaLeitura {
    DeFora,
    DoPrograma,
}

/// As opções de leitura do arquivo, pela origem.
fn opcoes_de_origem(formato: Formato, origem: OrigemDaLeitura) -> importador::Opcoes {
    let mut opcoes = opcoes_de_leitura(formato, None);
    if origem == OrigemDaLeitura::DoPrograma && matches!(formato, Formato::Glb) {
        opcoes.limites = importador::cena::Limites::da_versao_limpa();
    }
    opcoes
}

/// O crédito que o objeto leva do item do acervo: só a CC-BY 4.0 exige (CC0 e Apache não gravam nada).
/// O título cai no nome do item quando o manifesto não traz `titulo_original` (a validação já recusa
/// isso em CC-BY, então é só uma proteção).
pub(crate) fn credito_do_item(item: &acervo::Item) -> Option<modelo::CreditoDoObjeto> {
    if item.licenca != acervo::LICENCA_CC_BY {
        return None;
    }
    Some(modelo::CreditoDoObjeto {
        titulo: item
            .titulo_original
            .clone()
            .unwrap_or_else(|| item.nome.clone()),
        autor: item.autor.clone(),
        url: item.url.clone(),
        licenca: item.licenca.clone(),
        alterado: item.alterado.clone(),
        fonte: item.fonte.clone(),
        aviso: item.aviso_do_licenciador.clone(),
    })
}

/// O crédito que o projeto já dá a um recurso (o mesmo arquivo, pelo hash): quem importa o mesmo GLB de
/// novo herda esse crédito. Só herda quando TODOS os objetos que usam o recurso trazem o mesmo crédito;
/// se algum não tem, ou os créditos diferem, não herda (em dúvida, não herda: um arquivo do usuário que
/// entrou antes não pode ganhar o crédito da autora).
fn credito_de_recurso_igual(
    projeto: modelo::VistaProjeto<'_>,
    recurso: modelo::Id<modelo::Recurso>,
) -> Option<modelo::CreditoDoObjeto> {
    let mut usos = projeto
        .malhas()
        .iter()
        .filter(|(_, m)| m.recurso == recurso)
        .map(|(_, m)| m.credito.as_ref());
    let primeiro = usos.next()??;
    usos.all(|credito| credito == Some(primeiro))
        .then(|| primeiro.clone())
}

/// Responde "Manter" às decisões B06, B12 e B17 ainda pendentes (ver [`PedidoDeImportacao::preparar_objeto_da_biblioteca`]).
fn manter_decisoes_da_biblioteca(importacao: &mut Importacao) -> Result<(), ErroImportar> {
    let pendentes: Vec<usize> = importacao
        .decisoes()
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            matches!(
                d.codigo,
                inspecao::Codigo::B06 | inspecao::Codigo::B12 | inspecao::Codigo::B17
            ) && d.resposta == crate::importacao::RespostaDeDecisao::Pendente
        })
        .map(|(i, _)| i)
        .collect();
    for i in pendentes {
        importacao.responder_decisao(i, false)?;
    }
    Ok(())
}

/// A mensagem da barra depois de inserir um objeto do acervo ou da biblioteca. Quando o objeto entrou isolado (quarentena),
/// a mensagem diz isso, e não só "Inserido".
pub fn mensagem_de_insercao(origem: &str, nome: &str, isolado: bool) -> String {
    if isolado {
        format!("Inserido {origem}: {nome} (decoração, em quarentena: não passou no exame)")
    } else {
        format!("Inserido {origem}: {nome} (decoração, base no piso)")
    }
}

/// O id que um objeto inserido da biblioteca da empresa leva no [`ObjetoDoAcervoPreparado`] (não é um
/// item do acervo). Serve para o passo de desfazer dizer de onde veio.
pub const ID_DA_BIBLIOTECA: &str = "biblioteca-da-empresa";

/// Um objeto do acervo (`.glb`) já lido, conferido e interpretado fora da sessão: é `Send`, então
/// [`PedidoDeImportacao::preparar_objeto_do_acervo`] pode rodar em segundo plano e o resultado
/// entra no projeto via [`Sessao::aplicar_objeto_do_acervo_preparado`].
pub struct ObjetoDoAcervoPreparado {
    id: String,
    importacao: Importacao,
    /// Aviso de quem entrou de outro jeito que o pedido (a receita que não bateu, N9); vai para a barra depois de inserir.
    aviso: Option<String>,
}

impl ObjetoDoAcervoPreparado {
    /// Identificador do item no manifesto do acervo (ex.: `"polyhaven/..."`).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Calcula já a impressão de geometria da importação (ver
    /// [`Importacao::aquecer_impressao_de_geometria`]), na thread que a prepara.
    pub fn aquecer_impressao_de_geometria(&self) {
        self.importacao.aquecer_impressao_de_geometria();
    }

    /// Se a impressão de geometria já está calculada (ver [`ObjetoDoAcervoPreparado::aquecer_impressao_de_geometria`]).
    pub fn impressao_calculada(&self) -> bool {
        self.importacao.impressao_calculada()
    }

    /// Nome em português do item no acervo (usado no objeto e no passo de desfazer).
    pub fn nome(&self) -> &str {
        self.importacao.nome()
    }

    /// A importação já interpretada do item (com o crédito do item, se for CC-BY). Serve a
    /// [`Sessao::trocar_por_arquivo_importado`], que troca um bloco por este objeto do acervo.
    pub fn importacao(&self) -> &Importacao {
        &self.importacao
    }

    /// O aviso de quem entrou de outro jeito que o pedido (ver [`crate::biblioteca_empresa::Entrada`]), se há.
    pub fn aviso(&self) -> Option<&str> {
        self.aviso.as_deref()
    }

    /// Junta o aviso que a inserção deve mostrar depois de entrar.
    pub fn com_aviso(mut self, aviso: Option<String>) -> Self {
        self.aviso = aviso;
        self
    }

    /// Se o objeto vai entrar no projeto isolado (quarentena): o exame o recusou, mas a pessoa o liberou ou ele
    /// é de um item da biblioteca que a quarentena não barra na inserção.
    pub fn entra_isolado(&self) -> bool {
        self.importacao.estado_de_saude() == crate::importacao::EstadoDeSaude::VaiEntrarIsolado
    }
}

/// Verificação de compilação (em toda build): a importação, o pedido e o objeto do acervo
/// preparado podem ir para outra thread.
const _: fn() = || {
    fn exige_send<T: Send>() {}
    exige_send::<Importacao>();
    exige_send::<PedidoDeImportacao>();
    exige_send::<ObjetoDoAcervoPreparado>();
};

/// Procura, entre os recursos ativos do projeto (versão limpa), um recurso cuja cena carregada
/// possua a mesma impressão canônica de geometria (`inspecao::impressao_de_geometria`).
///
/// Devolve `(id_recurso, mm_por_unidade)` da primeira correspondência em ordem determinística de
/// [`ChaveCena`], ignorando versões originais (`VersaoDoRecurso::Original`) e recursos que não
/// estão mais no projeto (por exemplo, após desfazer).
pub fn buscar_recurso_por_impressao_de_geometria(
    projeto: &Projeto,
    importadas: &BTreeMap<ChaveCena, Arc<importador::Cena>>,
    impressao: &str,
) -> Option<(Id<Recurso>, Option<f64>)> {
    buscar_com_cache(
        projeto,
        importadas,
        &ImpressoesDeGeometria::default(),
        impressao,
    )
}

/// As impressões canônicas de geometria já calculadas, por (hash do recurso, mm por unidade da
/// cena). Um recurso limpo tem sempre o mesmo conteúdo, e a cena dele sai dos mesmos bytes, então
/// cada malha tem a impressão calculada uma vez: a busca não refaz o SHA-256 de todas as cenas a
/// cada importação. `calculadas` conta os cálculos (para conferir que cada malha sai uma vez).
#[derive(Default)]
pub(crate) struct ImpressoesDeGeometria {
    guardadas: RefCell<BTreeMap<(String, u64), String>>,
    calculadas: Cell<usize>,
}

/// Confere a impressão da `cena` de um recurso de hash `hash` no `cache` (calcula só na primeira
/// vez) e passa o texto dela a `usar`.
fn com_impressao_guardada<R>(
    cache: &ImpressoesDeGeometria,
    hash: &str,
    cena: &importador::Cena,
    usar: impl FnOnce(&str) -> R,
) -> R {
    let mut guardadas = cache.guardadas.borrow_mut();
    let impressao = guardadas
        .entry((hash.to_owned(), cena.mm_por_unidade.to_bits()))
        .or_insert_with(|| {
            cache.calculadas.set(cache.calculadas.get() + 1);
            inspecao::impressao_de_geometria(cena)
        });
    usar(impressao)
}

/// A busca de [`buscar_recurso_por_impressao_de_geometria`] usando (e enchendo) o `cache`.
fn buscar_com_cache(
    projeto: &Projeto,
    importadas: &BTreeMap<ChaveCena, Arc<importador::Cena>>,
    cache: &ImpressoesDeGeometria,
    impressao: &str,
) -> Option<(Id<Recurso>, Option<f64>)> {
    for (chave, cena_existente) in importadas {
        if chave.versao() != VersaoDoRecurso::Limpo {
            continue;
        }
        let Some(recurso) = projeto.obter(chave.recurso) else {
            continue;
        };
        if com_impressao_guardada(cache, &recurso.hash, cena_existente, |existente| {
            existente == impressao
        }) {
            return Some((chave.recurso, chave.mm_por_unidade()));
        }
    }
    None
}

/// Calcula a impressão canônica de geometria de `cena` e verifica se já existe no projeto um
/// recurso ativo (versão limpa) com exatamente a mesma geometria.
///
/// Pronta para reutilização na importação e na Faxina do projeto (Q8b).
pub fn deduplicar_recurso_por_geometria(
    projeto: &Projeto,
    importadas: &BTreeMap<ChaveCena, Arc<importador::Cena>>,
    cena: &importador::Cena,
) -> Option<(Id<Recurso>, Option<f64>)> {
    let impressao = inspecao::impressao_de_geometria(cena);
    buscar_recurso_por_impressao_de_geometria(projeto, importadas, &impressao)
}

impl Sessao {
    /// Procura um recurso ativo no projeto (versão limpa) com a mesma impressão canônica de
    /// geometria. Devolve `(id_recurso, mm_por_unidade)`.
    pub fn buscar_recurso_por_impressao_de_geometria(
        &self,
        impressao: &str,
    ) -> Option<(Id<Recurso>, Option<f64>)> {
        buscar_com_cache(
            &self.projeto,
            &self.importadas,
            &self.impressoes_de_geometria,
            impressao,
        )
    }

    /// Calcula a impressão canônica de geometria de `cena` e devolve `(id_recurso, mm_por_unidade)`
    /// se já existir um recurso ativo no projeto com a mesma geometria.
    pub fn deduplicar_recurso_por_geometria(
        &self,
        cena: &importador::Cena,
    ) -> Option<(Id<Recurso>, Option<f64>)> {
        let impressao = inspecao::impressao_de_geometria(cena);
        buscar_com_cache(
            &self.projeto,
            &self.importadas,
            &self.impressoes_de_geometria,
            &impressao,
        )
    }

    /// Quantas impressões de geometria estão no cache (uma por malha limpa já comparada).
    pub fn impressoes_de_geometria_em_cache(&self) -> usize {
        self.impressoes_de_geometria.guardadas.borrow().len()
    }

    /// Quantas impressões de geometria esta sessão calculou (cada malha limpa, uma vez).
    pub fn impressoes_de_geometria_calculadas(&self) -> usize {
        self.impressoes_de_geometria.calculadas.get()
    }

    /// Calcula, de uma vez, a impressão de cada malha limpa que ainda não a tem. A abertura do
    /// projeto faz isso em segundo plano, para a primeira importação não pagar por todas na tela.
    pub fn aquecer_impressoes_de_geometria(&self) {
        for (chave, cena) in &self.importadas {
            if chave.versao() != VersaoDoRecurso::Limpo {
                continue;
            }
            let Some(recurso) = self.projeto.obter(chave.recurso) else {
                continue;
            };
            com_impressao_guardada(&self.impressoes_de_geometria, &recurso.hash, cena, |_| ());
        }
    }

    /// O padrão construtivo da empresa. Por enquanto vale [`PadraoConstrutivo::default`]; a
    /// tela de padrão construtivo ainda não existe. Daqui vêm os limites de espessura de
    /// chapa da importação (`limites.espessura_minima_chapa` e `espessura_maxima_chapa`).
    pub fn padrao_da_empresa(&self) -> &PadraoConstrutivo {
        &self.padrao_da_empresa
    }

    /// Troca o padrão construtivo da empresa. Vale para as próximas importações preparadas.
    pub fn definir_padrao_da_empresa(&mut self, padrao: PadraoConstrutivo) {
        self.padrao_da_empresa = padrao;
    }

    /// Texto para a barra de status (por exemplo, um erro de leitura de arquivo do programa).
    pub fn definir_mensagem(&mut self, mensagem: impl Into<String>) {
        self.mensagem = mensagem.into();
    }

    /// Lê, examina, corrige e mede um modelo 3D, **sem mudar o projeto**: devolve a [`Importacao`]
    /// para a tela mostrar e a pessoa confirmar com [`Sessao::confirmar_importacao`]. `recursos` dá
    /// os arquivos externos que o formato peça (`.bin`, `.mtl`); os lidos ficam guardados na
    /// importação.
    ///
    /// Se o arquivo não abre, devolve `Err(ErroImportar::Arquivo(_))` (nada entra no projeto;
    /// o laudo `B18` pode ser obtido via [`ErroImportar::laudo_b18`]).
    pub fn preparar_importacao(
        &mut self,
        bytes: &[u8],
        nome_arquivo: &str,
        recursos: &dyn Recursos,
    ) -> Result<Importacao, ErroImportar> {
        let resultado = self.pedido_de_importacao().and_then(|pedido| {
            pedido.preparar(bytes, nome_arquivo, recursos, &Acompanhamento::default())
        });
        if let Err(e) = &resultado {
            self.mensagem = format!("Não foi possível importar {nome_arquivo}: {e}");
        }
        resultado
    }

    /// O que a preparação de uma importação precisa da sessão, sem copiar cenas nem bytes. O
    /// [`PedidoDeImportacao`] roda fora da sessão (por exemplo, numa thread de trabalho enquanto a
    /// tela segue respondendo). Em sessão somente leitura, dá [`ErroImportar::SomenteLeitura`].
    pub fn pedido_de_importacao(&self) -> Result<PedidoDeImportacao, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let mut cache_reimportacao = self.cache_reimportacao.clone();
        // Também indexa blocos já presentes no projeto (ex.: após reabrir um .axarq) cuja versão
        // limpa e laudo estejam carregados na sessão.
        for (_, malha) in self.projeto.malhas().iter() {
            // Bloco com original guardado teve correção visual; a cena dele já pode ser a que a
            // pessoa decidiu (B17). Não entra no cache por original.
            if malha.recurso_original.is_some() {
                continue;
            }
            let Some(rec_limpo) = self.projeto.obter(malha.recurso) else {
                continue;
            };
            // Arquivo recebido diferente do limpo: o hash em uso não é o do arquivo que a pessoa trouxe, e o
            // bloco pode ter tido correção visual. Não entra na memória; no pior caso o exame é refeito.
            if malha
                .arquivo_original
                .as_ref()
                .is_some_and(|a| a.sha256 != rec_limpo.hash)
            {
                continue;
            }
            let Some(arq_limpo) = self.arquivos.get(&rec_limpo.hash) else {
                continue;
            };
            let Some(cena_limpa) = self.importadas.get(&ChaveCena::do_objeto(malha)) else {
                continue;
            };
            let laudo = malha
                .laudo
                .as_ref()
                .and_then(|c| self.laudos.get(&c.nome_arquivo()))
                .and_then(|b| serde_json::from_slice::<inspecao::Laudo>(b).ok());
            let Some(laudo) = laudo else {
                continue;
            };
            let chaves_hash: Vec<String> = vec![rec_limpo.hash.clone()];
            let formato = Formato::detectar(Some(&rec_limpo.extensao), &arq_limpo.principal)
                .unwrap_or(Formato::Glb);
            let quarentena_codigos = malha
                .quarentena
                .as_ref()
                .map_or_else(Vec::new, |q| q.codigos.clone());
            let falha_exame = quarentena_codigos.iter().any(|c| c == "B00");
            for hash in chaves_hash {
                cache_reimportacao.entry(hash).or_insert_with(|| {
                    Arc::new(CacheDeReimportacao {
                        formato,
                        unidade_informada_original: cena_limpa.unidade_informada,
                        mm_por_unidade_original: malha
                            .mm_por_unidade
                            .unwrap_or(cena_limpa.mm_por_unidade),
                        externos: Arc::new(BTreeMap::new()),
                        saida: SaidaDoExame {
                            cena_limpa: Arc::clone(cena_limpa),
                            cena_corrigida: Some(Arc::clone(cena_limpa)),
                            bytes_limpos: Arc::clone(&arq_limpo.principal),
                            laudo: Some(laudo.clone()),
                            correcoes: Vec::new(),
                            falha_exame,
                            quarentena_codigos: quarentena_codigos.clone(),
                            partes_em_quarentena: malha.partes_em_quarentena.clone(),
                            // A cena guardada já é a corrigida: os índices não mudaram.
                            mapa_nos: (0..cena_limpa.nos.len()).map(Some).collect(),
                        },
                    })
                });
            }
        }

        Ok(PedidoDeImportacao {
            limites: LimitesDeEspessura {
                minima: self.padrao_da_empresa.limites.espessura_minima_chapa,
                maxima: self.padrao_da_empresa.limites.espessura_maxima_chapa,
            },
            cache_reimportacao,
        })
    }

    /// Importa um modelo 3D como decoração: atalho de [`Sessao::preparar_importacao`] seguido
    /// de [`Sessao::confirmar_importacao`] com [`ComoEntra::Decoracao`]. A decoração fica ao
    /// lado da obra e assentada no piso, numa transação desfazível.
    pub fn importar_decoracao(
        &mut self,
        bytes: &[u8],
        nome_arquivo: &str,
        recursos: &dyn Recursos,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        self.sair_do_modo_antes_de_agir();
        let importacao = self.preparar_importacao(bytes, nome_arquivo, recursos)?;
        let resultado = self.confirmar_importacao(&importacao, ComoEntra::Decoracao)?;
        resultado.decoracao.ok_or_else(|| {
            ErroImportar::Projeto(modelo::Erro::Recusado(
                "a importação como decoração não criou a decoração".into(),
            ))
        })
    }

    /// Insere no projeto, como decoração, um objeto do acervo (o arquivo `.glb` do papel
    /// `Objeto` do item `id`), **numa transação desfazível só**. O arquivo é lido com a conferência
    /// de tamanho e sha256 do acervo: se não bate, nada muda no projeto e o erro diz por quê.
    ///
    /// O objeto leva o nome do item (em português) e fica selecionado; o passo de desfazer se chama
    /// "Inserir <nome> do acervo". `posicao`: `Some` põe o centro do modelo na planta nesse ponto;
    /// `None` segue a regra da importação (ao lado da obra).
    /// Em qualquer caso a base fica no piso. Desfazer tira o objeto; o recurso sai junto só se esta
    /// inserção o criou (se o mesmo arquivo já estava no projeto, ele fica).
    pub fn inserir_objeto_do_acervo(
        &mut self,
        acervo: &acervo::Acervos,
        id: &str,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        self.sair_do_modo_antes_de_agir();
        let resultado = self.pedido_de_importacao().and_then(|pedido| {
            let preparado =
                pedido.preparar_objeto_do_acervo(acervo, id, &Acompanhamento::default())?;
            self.aplicar_objeto_do_acervo_sem_mensagem(&preparado, posicao)
        });
        match &resultado {
            Ok(_) => {
                let nome = acervo.item(id).map_or(id, |i| i.nome.as_str());
                self.mensagem = format!("Inserido do acervo: {nome} (decoração, base no piso)");
            }
            Err(e) => {
                let nome = acervo.item(id).map_or(id, |i| i.nome.as_str());
                self.mensagem = format!("Não foi possível inserir {nome}: {e}");
            }
        }
        resultado
    }

    /// Insere no projeto, como decoração, um objeto da biblioteca da empresa (o `glb` já lido e conferido
    /// pelo sha256 por quem o tirou da pasta), **numa transação desfazível só** chamada
    /// `"Inserir <nome> da biblioteca"`. O exame roda de novo aqui, como em qualquer importação. O
    /// `glb` vai para o `.axarq` (o projeto fica autossuficiente).
    pub fn inserir_objeto_da_biblioteca(
        &mut self,
        glb: &[u8],
        nome: &str,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        self.inserir_objeto_da_biblioteca_do_arquivo(
            glb,
            nome,
            crate::biblioteca_empresa::ARQUIVO_SEM_ITEM,
            None,
            posicao,
        )
    }

    /// Como [`Sessao::inserir_objeto_da_biblioteca`], com o nome do arquivo que o GLB leva no projeto (o do item, ver
    /// [`crate::biblioteca_empresa::arquivo_do_item`]). Quem o leva guardado de novo acha a origem por ele.
    pub fn inserir_objeto_da_biblioteca_do_arquivo(
        &mut self,
        glb: &[u8],
        nome: &str,
        arquivo: &str,
        credito: Option<modelo::CreditoDoObjeto>,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        let mut isolado = false;
        let resultado = self.pedido_de_importacao().and_then(|pedido| {
            let preparado = pedido.preparar_objeto_da_biblioteca(
                glb,
                nome,
                arquivo,
                credito,
                &Acompanhamento::default(),
            )?;
            isolado = preparado.entra_isolado();
            self.aplicar_objeto_do_acervo_sem_mensagem(&preparado, posicao)
        });
        self.mensagem = match &resultado {
            Ok(_) => mensagem_de_insercao("da biblioteca", nome, isolado),
            Err(e) => format!("Não foi possível inserir {nome}: {e}"),
        };
        resultado
    }

    /// Aplica no projeto um objeto do acervo já lido e interpretado em segundo plano por
    /// [`PedidoDeImportacao::preparar_objeto_do_acervo`], **numa transação desfazível só** chamada
    /// `"Inserir <nome> do acervo"`.
    ///
    /// `posicao`: `Some` põe o centro do modelo na planta nesse ponto; `None` segue a regra da
    /// importação (ao lado da obra). Em qualquer caso a base fica no piso. Desfazer tira o objeto;
    /// o recurso sai junto só se esta inserção o criou (se o mesmo arquivo já estava no projeto,
    /// ele fica).
    pub fn aplicar_objeto_do_acervo_preparado(
        &mut self,
        preparado: &ObjetoDoAcervoPreparado,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        self.sair_do_modo_antes_de_agir();
        let nome = preparado.nome().to_owned();
        let origem = if preparado.id() == ID_DA_BIBLIOTECA {
            "da biblioteca"
        } else {
            "do acervo"
        };
        let resultado = self.aplicar_objeto_do_acervo_sem_mensagem(preparado, posicao);
        match &resultado {
            Ok(_) => {
                let mensagem = mensagem_de_insercao(origem, &nome, preparado.entra_isolado());
                self.mensagem = match preparado.aviso() {
                    Some(aviso) => format!("{mensagem}. {aviso}"),
                    None => mensagem,
                };
            }
            Err(e) => {
                self.mensagem = format!("Não foi possível inserir {nome}: {e}");
            }
        }
        resultado
    }

    fn aplicar_objeto_do_acervo_sem_mensagem(
        &mut self,
        preparado: &ObjetoDoAcervoPreparado,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        let origem = if preparado.id() == ID_DA_BIBLIOTECA {
            "da biblioteca"
        } else {
            "do acervo"
        };
        let passo = format!("Inserir {} {origem}", preparado.nome());
        let resultado = self.confirmar_sem_mensagem(
            &preparado.importacao,
            ComoEntra::Decoracao,
            posicao,
            Some(&passo),
        )?;
        self.sair_da_edicao_do_movel();
        resultado.decoracao.ok_or_else(|| {
            ErroImportar::Projeto(modelo::Erro::Recusado(
                "a inserção do acervo não criou a decoração".into(),
            ))
        })
    }

    /// Põe a importação no projeto, **numa transação desfazível só**, chamada
    /// "Importar <nome>".
    ///
    /// - Grava o recurso limpo (`.glb` do Q3);
    /// - Grava `arquivo_original` (nome, tamanho e SHA-256 do arquivo recebido) sempre;
    ///   `recurso_original` não é mais gravado;
    /// - Grava o laudo da importação;
    /// - Preenche `quarentena` (códigos Bloqueante não corrigidos ou `B00`) e
    ///   `partes_em_quarentena` (partes com achado Grave/Bloqueante sem correção).
    /// - Exige que todas as decisões obrigatórias (`B06`, `B17`, `B12`) tenham sido respondidas.
    pub fn confirmar_importacao(
        &mut self,
        importacao: &Importacao,
        como: ComoEntra,
    ) -> Result<ResultadoDaImportacao, ErroImportar> {
        // Uma importação comum nunca substitui o bloco que estava à espera de troca.
        self.troca_de_bloco = None;
        let nome_arquivo = importacao.nome_do_arquivo().to_owned();
        let resultado = self.confirmar_sem_mensagem(importacao, como, None, None);
        match &resultado {
            Ok(r) if r.chapas.is_empty() => {
                self.mensagem = format!("Importado: {nome_arquivo}");
                self.sair_da_edicao_do_movel();
            }
            Ok(r) => {
                self.sair_da_edicao_do_movel();
                self.mensagem = format!(
                    "Importado: {nome_arquivo} ({} {})",
                    r.chapas.len(),
                    if r.chapas.len() == 1 {
                        "chapa livre"
                    } else {
                        "chapas livres"
                    }
                );
            }
            Err(e) => self.mensagem = format!("Não foi possível importar {nome_arquivo}: {e}"),
        }
        resultado
    }

    /// "Trocar por outro arquivo" (painel "Blocos com problema"): marca `bloco` como à espera do próximo
    /// arquivo 3D. Só vale para essa escolha: a tela que a confirma usa [`Sessao::troca_pendente`]; um
    /// arquivo que não abre, uma leitura que falha ou é cancelada, um diálogo que não abre por outra
    /// importação em curso, e a importação comum ([`Sessao::confirmar_importacao`]) limpam a marca com
    /// [`Sessao::cancelar_troca`]. Trocar de projeto troca a sessão, e a marca vai junto.
    pub fn pedir_troca(&mut self, bloco: Id<modelo::ObjetoMalha>) {
        self.troca_de_bloco = Some(bloco);
    }

    /// O bloco à espera de troca, se há um pedido de [`Sessao::pedir_troca`] em curso.
    pub fn troca_pendente(&self) -> Option<Id<modelo::ObjetoMalha>> {
        self.troca_de_bloco
    }

    /// Tira o bloco à espera de troca **e o devolve**: é a leitura do arquivo que o leva (o alvo vai junto
    /// dela e depois com a tela de importação). Assim a marca não fica na sessão, onde um clique recusado
    /// em "Trazer arquivo" a apagaria no meio da leitura (S4).
    pub fn tomar_troca_pendente(&mut self) -> Option<Id<modelo::ObjetoMalha>> {
        self.troca_de_bloco.take()
    }

    /// Tira a marca de troca (o pedido não vai mais ter arquivo que o cumpra).
    pub fn cancelar_troca(&mut self) {
        self.troca_de_bloco = None;
    }

    /// "Trocar por outro arquivo" (painel "Blocos com problema"): o arquivo importado passa a ser o
    /// recurso do bloco `objeto`, que segue com o nome, a posição e o ambiente que tinha. A importação
    /// cria um bloco com o recurso, a cena e o laudo do arquivo; a troca passa esses dados (recurso,
    /// laudo, quarentena e partes) para o bloco antigo, tira o bloco novo e remove o recurso antigo se
    /// nada mais o usa. São dois passos de desfazer ("Importar" e "Trocar arquivo de …").
    ///
    /// `como` é o "como entra" da tela. A troca só existe para blocos (decoração): com chapas livres
    /// escolhidas, recusa antes de importar. Se a troca falhar depois da importação, a importação é
    /// desfeita, para o bloco novo não ficar solto no projeto.
    pub fn trocar_por_arquivo_importado(
        &mut self,
        objeto: Id<ObjetoMalha>,
        importacao: &Importacao,
        como: ComoEntra,
    ) -> Result<(), ErroImportar> {
        let feito = self.trocar_por_arquivo_importado_com(objeto, importacao, como, |_| Ok(()));
        if feito.is_ok() {
            self.troca_de_bloco = None;
        }
        feito
    }

    /// O núcleo de [`Sessao::trocar_por_arquivo_importado`]. `ultimo_passo` roda dentro da transação
    /// da troca, depois de tudo o mais: só os testes o usam, para fazer a troca falhar e provar que a
    /// importação é desfeita.
    fn trocar_por_arquivo_importado_com(
        &mut self,
        objeto: Id<ObjetoMalha>,
        importacao: &Importacao,
        como: ComoEntra,
        ultimo_passo: impl FnOnce(&mut modelo::Tx<'_>) -> Result<(), modelo::Erro>,
    ) -> Result<(), ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        if self.e_do_arquiteto(objeto) {
            return Err(ErroImportar::ModeloDoArquiteto);
        }
        if como == ComoEntra::ChapasLivres {
            return Err(ErroImportar::TrocaSoDeBloco);
        }
        let antigo = self
            .projeto
            .malhas()
            .obter(objeto)
            .cloned()
            .ok_or(ErroImportar::Projeto(modelo::Erro::ObjetoInexistente {
                objeto: modelo::IdQualquer::de(objeto),
            }))?;
        let nome = antigo.nome.clone();
        // A importação e a troca são dois passos de desfazer, como antes, mas só entram no histórico se a
        // troca der certo. Se ela falhar, o que a importação pôs no projeto sai pelo inverso: a pilha de
        // refazer fica como estava e o bloco novo não fica solto (S3). Dentro de um passo já aberto, a
        // troca junta-se a ele.
        if self.passo_em_montagem.is_some() {
            return self
                .trocar_em_montagem(objeto, &antigo, importacao, ultimo_passo)
                .map(|_| ());
        }
        self.passo_em_montagem = Some(Vec::new());
        let resultado = self.trocar_em_montagem(objeto, &antigo, importacao, ultimo_passo);
        let registros = self.passo_em_montagem.take().unwrap_or_default();
        self.invalidar_cena();
        match resultado {
            Ok(fim_da_importacao) => {
                let (importada, trocada) = registros.split_at(fim_da_importacao);
                self.fechar_passo(importada.to_vec());
                self.fechar_passo(trocada.to_vec());
                self.mensagem =
                    format!("Bloco {nome} trocado por {}.", importacao.nome_do_arquivo());
                Ok(())
            }
            Err(erro) => {
                self.desfazer_passo_recusado(&registros);
                self.invalidar_cena();
                self.mensagem = format!(
                    "Não foi possível trocar {nome} por {}: {erro}",
                    importacao.nome_do_arquivo()
                );
                Err(erro)
            }
        }
    }

    /// O corpo da troca, dentro de um passo em montagem (ver `trocar_por_arquivo_importado_com`). Devolve
    /// quantos registros a importação deixou na montagem: a troca vem depois deles.
    fn trocar_em_montagem(
        &mut self,
        objeto: Id<ObjetoMalha>,
        antigo: &ObjetoMalha,
        importacao: &Importacao,
        ultimo_passo: impl FnOnce(&mut modelo::Tx<'_>) -> Result<(), modelo::Erro>,
    ) -> Result<usize, ErroImportar> {
        self.sair_do_modo_antes_de_agir();
        let nome = antigo.nome.clone();
        let recurso_anterior = antigo.recurso;
        let original_anterior = antigo.recurso_original;
        let passo_importar = format!(
            "Importar {} (troca de {nome})",
            importacao.nome_do_arquivo()
        );
        // A importação seleciona o bloco novo, que a troca tira em seguida: a seleção de antes volta,
        // para o bloco trocado continuar selecionado e nada apontar para o bloco removido.
        let selecao_antes = self.selecao.clone();
        let resultado = self.confirmar_sem_mensagem(
            importacao,
            ComoEntra::Decoracao,
            None,
            Some(&passo_importar),
        )?;
        let fim_da_importacao = self.passo_em_montagem.as_ref().map_or(0, Vec::len);
        let novo_id =
            resultado
                .decoracao
                .ok_or(ErroImportar::Projeto(modelo::Erro::ObjetoInexistente {
                    objeto: modelo::IdQualquer::de(objeto),
                }))?;
        let novo = self
            .projeto
            .malhas()
            .obter(novo_id)
            .cloned()
            .ok_or(ErroImportar::Projeto(modelo::Erro::ObjetoInexistente {
                objeto: modelo::IdQualquer::de(novo_id),
            }))?;
        let troca = self
            .projeto
            .transacao(&format!("Trocar arquivo de {nome}"), |tx| {
                tx.alterar(objeto, |m| {
                    if m.recurso != novo.recurso {
                        // A malha deixou de ser a gerada: a receita sai.
                        m.parametrico = None;
                    }
                    // O crédito é o do novo: arquivo do usuário não tem (sai), objeto do acervo
                    // CC-BY traz o do item novo.
                    m.credito = novo.credito.clone();
                    m.recurso = novo.recurso;
                    m.mm_por_unidade = novo.mm_por_unidade;
                    m.recurso_original = novo.recurso_original;
                    m.arquivo_original = novo.arquivo_original.clone();
                    m.laudo = novo.laudo.clone();
                    m.partes_ocultas = novo.partes_ocultas.clone();
                    m.impressoes_das_partes = novo.impressoes_das_partes.clone();
                    m.quarentena = novo.quarentena.clone();
                    m.partes_em_quarentena = novo.partes_em_quarentena.clone();
                    m.impressoes_das_partes_em_quarentena =
                        novo.impressoes_das_partes_em_quarentena.clone();
                    m.liberado_pela_pessoa = false;
                })?;
                tx.remover(novo_id)?;
                if recurso_anterior != novo.recurso {
                    super::eletro::remover_recurso_sem_uso(tx, recurso_anterior)?;
                }
                if let Some(original) = original_anterior {
                    super::eletro::remover_recurso_sem_uso(tx, original)?;
                }
                ultimo_passo(tx)
            });
        self.selecao = selecao_antes;
        let ((), registro) = match troca {
            Ok(feito) => feito,
            Err(erro) => return Err(ErroImportar::Projeto(erro)),
        };
        self.registrar_passo(registro);
        Ok(fim_da_importacao)
    }

    /// `posicao_pedida`: se `Some`, a decoração vai com o centro da caixa do modelo na planta
    /// nesse ponto (a base no piso); se `None`, a regra da importação (ao lado da obra).
    /// `passo`: o nome do passo de desfazer; `None` = "Importar <nome>".
    pub(super) fn confirmar_sem_mensagem(
        &mut self,
        importacao: &Importacao,
        como: ComoEntra,
        posicao_pedida: Option<PontoPlanta>,
        passo: Option<&str>,
    ) -> Result<ResultadoDaImportacao, ErroImportar> {
        // Todo caminho que põe arquivo importado no projeto passa aqui (importação, decoração, acervo, eletro): sai do
        // modo antes de agir (I4).
        self.sair_do_modo_antes_de_agir();
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        let pendentes = importacao.decisoes_pendentes();
        if pendentes > 0 {
            return Err(ErroImportar::DecisoesPendentes(pendentes));
        }

        // O que vira chapa: só em `ChapasLivres`, as marcadas que têm posição calculável.
        let a_converter: Vec<(&crate::importacao::Sugestao, Transformacao)> =
            if como == ComoEntra::ChapasLivres {
                importacao
                    .sugestoes()
                    .iter()
                    .filter(|s| s.marcada)
                    .filter_map(|s| importacao.posicao_da_chapa(s).map(|p| (s, p)))
                    .collect()
            } else {
                Vec::new()
            };
        let ocultas: Vec<ParteDaMalha> = a_converter.iter().map(|(s, _)| s.alvo).collect();
        let sobra_decoracao = importacao
            .todas_as_partes()
            .iter()
            .any(|p| !ocultas.contains(p));
        let precisa_decoracao = como == ComoEntra::Decoracao || sobra_decoracao;

        let arquivos_limpos = importacao.arquivos_limpos();
        let correcao_mudou_o_visual = importacao.correcao_mudou_o_visual();
        let registro_do_arquivo = importacao.registro_do_arquivo();
        let nome = importacao.nome().to_owned();
        let cena = importacao.cena();

        // Assentada no piso (z mínimo do modelo = 0) e ao lado da obra existente, pela caixa
        // do próprio modelo (um glTF centrado na origem não invade a obra nem afunda no piso).
        // MEN-3: a obra inteira, com o que será demolido: o lugar não depende do item do menu.
        let obra = self.cena_para_posicionar().caixa();
        let modelo_caixa = importacao.caixa_do_modelo();
        let posicao = if let Some(ponto) = posicao_pedida {
            let (cx, cy, base) = if modelo_caixa.e_vazia() {
                (0.0, 0.0, 0.0)
            } else {
                (
                    (modelo_caixa.min[0] + modelo_caixa.max[0]) / 2.0,
                    (modelo_caixa.min[1] + modelo_caixa.max[1]) / 2.0,
                    modelo_caixa.min[2],
                )
            };
            Transformacao::translacao(ponto.x - cx, ponto.y - cy, -base)
        } else if modelo_caixa.e_vazia() {
            Transformacao::identidade()
        } else if obra.e_vazia() {
            Transformacao::translacao(0.0, 0.0, -modelo_caixa.min[2])
        } else {
            Transformacao::translacao(
                obra.max[0] + FOLGA_DA_IMPORTACAO - modelo_caixa.min[0],
                obra.min[1] - modelo_caixa.min[1],
                -modelo_caixa.min[2],
            )
        };

        // Recurso limpo (versão limpa `.glb`): o hash é o SHA-256 do conteúdo gravado. Primeiro
        // tenta deduplicar por hash exato; se não houver, tenta pela impressão canônica de
        // geometria (Q8d).
        let conteudo_limpo = arquivos_limpos.conteudo_no_arquivo();
        let hash_limpo = hash_sha256(&conteudo_limpo);
        let tamanho_limpo = conteudo_limpo.len() as u64;
        drop(conteudo_limpo);
        let extensao_limpa = arquivos_limpos.extensao_no_arquivo().to_string();
        // A versão limpa é sempre `.glb` (unidade em metros já declarada no arquivo),
        // portanto o recurso gravado não precisa de sobrescrita de unidade.
        let mut mm_por_unidade = if arquivos_limpos.extensao_do_formato == "glb" {
            None
        } else {
            importacao.unidade_escolhida()
        };
        let mut deduplicado_por_geometria = false;
        let mut hash_para_laudo = hash_limpo.clone();
        let mut mm_para_laudo = mm_por_unidade.unwrap_or(cena.mm_por_unidade);
        let pode_deduplicar_por_geometria = precisa_decoracao
            && ocultas.is_empty()
            && importacao.partes_em_quarentena().is_empty()
            && importacao.quarentena_codigos().is_empty()
            && !correcao_mudou_o_visual
            && !self.importando_do_arquiteto;
        let recurso_limpo_existente = self
            .projeto
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == hash_limpo)
            .map(|(id, _)| id)
            .or_else(|| {
                if !pode_deduplicar_por_geometria {
                    return None;
                }
                let (id, unidade_existente) = self.buscar_recurso_por_impressao_de_geometria(
                    importacao.impressao_de_geometria(),
                )?;
                if let Some(rec_existente) = self.projeto.obter(id) {
                    hash_para_laudo = rec_existente.hash.clone();
                }
                mm_por_unidade = unidade_existente;
                mm_para_laudo = unidade_existente
                    .or_else(|| {
                        self.importadas
                            .get(&ChaveCena::nova(id, unidade_existente))
                            .map(|c| c.mm_por_unidade)
                    })
                    .unwrap_or(cena.mm_por_unidade);
                deduplicado_por_geometria = true;
                Some(id)
            });

        if precisa_decoracao && recurso_limpo_existente.is_none() {
            self.conferir_limites_de_decoracao(
                &arquivos_limpos.nome_arquivo,
                &hash_limpo,
                tamanho_limpo,
                0,
            )?;
        }

        let ambiente_existente = self
            .projeto
            .ambientes()
            .iter()
            .min_by_key(|(_, a)| a.ordem)
            .map(|(id, _)| id);
        let nome_original = importacao.nome_do_arquivo().to_owned();
        // A impressão de cada parte que vai ficar oculta, para o arquivo reconhecer, ao reabrir,
        // se o importador ainda separa o modelo do mesmo jeito.
        let impressoes_das_partes: Vec<modelo::ImpressaoDaParte> = ocultas
            .iter()
            .filter_map(|p| vista3d::impressao_da_parte(cena, *p))
            .collect();
        let partes_ocultas = ocultas;

        let quarentena = if importacao.quarentena_codigos().is_empty() {
            None
        } else {
            Some(Quarentena {
                codigos: importacao.quarentena_codigos().to_vec(),
            })
        };
        let partes_em_quarentena = importacao.partes_em_quarentena().to_vec();
        let impressoes_das_partes_em_quarentena: Vec<modelo::ImpressaoDaParte> =
            partes_em_quarentena
                .iter()
                .filter_map(|p| vista3d::impressao_da_parte(cena, *p))
                .collect();

        let chave_laudo = importacao.laudo().map(|l| ChaveDoLaudo {
            hash_recurso: hash_para_laudo.clone(),
            mm_por_unidade: mm_para_laudo,
            versao_regras: l.versao_das_regras,
        });

        let pedidos: Vec<PedidoDeMaterial> = a_converter
            .iter()
            .map(|(s, _)| PedidoDeMaterial {
                indice_no_modelo: s.indice_do_material,
                nome_no_modelo: s.material.clone(),
                espessura: Medida::de_decimos((s.espessura_mm * 10.0).round() as i32),
                tem_veio: s.veio != modelo::Veio::Indiferente,
                cor: s.cor,
            })
            .collect();

        let nome_do_passo = passo.map_or_else(|| format!("Importar {nome}"), str::to_owned);
        let ((resultado, recurso), registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                let ambiente = match ambiente_existente {
                    Some(id) => id,
                    None => tx.inserir(Ambiente {
                        codigo: 0,
                        nome: "Ambiente 1".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: None,
                        etiquetas: vec![],
                    }),
                };
                let mut resultado = ResultadoDaImportacao::default();
                let mut recurso_da_decoracao = None;
                if precisa_decoracao {
                    let recurso = match recurso_limpo_existente {
                        Some(id) => id,
                        None => tx.inserir(Recurso {
                            hash: hash_limpo.clone(),
                            extensao: extensao_limpa.clone(),
                            nome_original: nome_original.clone(),
                        }),
                    };
                    recurso_da_decoracao = Some(recurso);
                    let mut objeto = ObjetoMalha {
                        credito: importacao
                            .credito()
                            .cloned()
                            .or_else(|| credito_de_recurso_igual(tx.projeto(), recurso)),
                        parametrico: None,
                        ambiente,
                        recurso,
                        nome: nome.clone(),
                        posicao,
                        dicas: None,
                        etiquetas: vec![],
                        partes_ocultas: partes_ocultas.clone(),
                        mm_por_unidade,
                        impressoes_das_partes: impressoes_das_partes.clone(),
                        quarentena: quarentena.clone(),
                        partes_em_quarentena: partes_em_quarentena.clone(),
                        impressoes_das_partes_em_quarentena: impressoes_das_partes_em_quarentena
                            .clone(),
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        arquivo_original: Some(registro_do_arquivo.clone()),
                        laudo: chave_laudo.clone(),
                    };
                    // Se a correção mudou a malha, o crédito diz isso.
                    if correcao_mudou_o_visual {
                        objeto.registrar_mudanca_de_malha(modelo::TRECHO_MALHA_CORRIGIDA);
                    }
                    resultado.decoracao = Some(tx.inserir(objeto));
                }
                if !a_converter.is_empty() {
                    let materiais = materiais_provisorios(tx, &pedidos);
                    let movel = tx.inserir_movel(Movel {
                        proximo_numero_peca: 1,
                        ambiente,
                        nome: nome.clone(),
                        posicao,
                        receita: None,
                        ajustes: vec![],
                        encostado_em: None,
                        etiquetas: vec![],
                        numero: 0,
                        bancada: None,
                    });
                    resultado.movel = Some(movel);
                    for ((s, pose), material) in a_converter.iter().zip(materiais) {
                        let medida = |mm: f64| Medida::de_decimos((mm * 10.0).round() as i32);
                        resultado.chapas.push(tx.inserir(Chapa {
                            numero: 0,
                            movel,
                            nome: None,
                            origem: Origem::Manual,
                            papel: Papel::Outro(s.nome.clone()),
                            comprimento: medida(s.comprimento_mm),
                            largura: medida(s.largura_mm),
                            espessura: medida(s.espessura_mm),
                            material,
                            veio: s.veio,
                            fitas: Fitas::default(),
                            usinagens: vec![],
                            posicao: *pose,
                            etiquetas: vec![],
                        }));
                    }
                }
                Ok((resultado, recurso_da_decoracao))
            })
            .map_err(ErroImportar::Projeto)?;
        self.registrar_passo(registro);
        if let Some(recurso) = recurso {
            if !deduplicado_por_geometria {
                // Mesmo hash e mesma unidade = mesmo conteúdo: a cena lida é a mesma, e a que já
                // está na sessão (talvez a que o refazer vai reinserir) fica como está.
                self.importadas
                    .entry(ChaveCena::nova(recurso, mm_por_unidade))
                    .or_insert_with(|| Arc::clone(importacao.cena_compartilhada()));
                self.arquivos
                    .entry(hash_limpo.clone())
                    .or_insert_with(|| arquivos_limpos.clone());
            }
            if let (Some(chave), Some(laudo)) = (&chave_laudo, importacao.laudo())
                && !self.laudos.contains_key(&chave.nome_arquivo())
            {
                let _ = self.registrar_laudo(chave, laudo);
            }
            // Com "Remover pontos perdidos" (B17) aplicado, a cena guardada já não tem os pontos e
            // o laudo não pede mais a decisão: "Manter" na reimportação não os devolveria. Não se
            // guarda nesse caso.
            let removeu_pontos = importacao
                .correcoes()
                .iter()
                .any(|c| c.codigo == inspecao::Codigo::B17);
            if !deduplicado_por_geometria && !removeu_pontos {
                // Registra no cache de reimportação por SHA-256 do arquivo original (mesmo para
                // blocos sadios, reaproveitando versão limpa e laudo na
                // próxima vez).
                self.cache_reimportacao
                    .entry(importacao.hash_original().to_owned())
                    .or_insert_with(|| {
                        Arc::new(CacheDeReimportacao {
                            formato: importacao.formato(),
                            unidade_informada_original: importacao.unidade_informada_original(),
                            mm_por_unidade_original: importacao.mm_por_unidade_original(),
                            externos: Arc::clone(importacao.externos_compartilhados()),
                            saida: SaidaDoExame {
                                cena_limpa: Arc::clone(importacao.cena_compartilhada()),
                                cena_corrigida: importacao.cena_corrigida_compartilhada().cloned(),
                                bytes_limpos: Arc::clone(&arquivos_limpos.principal),
                                laudo: importacao.laudo().cloned(),
                                correcoes: importacao.correcoes().to_vec(),
                                falha_exame: importacao.falha_exame(),
                                quarentena_codigos: importacao.quarentena_codigos().to_vec(),
                                partes_em_quarentena: importacao.partes_em_quarentena().to_vec(),
                                mapa_nos: importacao.mapa_nos_corrigidos().to_vec(),
                            },
                        })
                    });
            }
        }
        self.invalidar_cena();
        if let Some(movel) = resultado.movel {
            self.selecao.selecionar_so(Item::Movel(movel));
        } else if let Some(malha) = resultado.decoracao {
            self.selecao.selecionar_so(Item::Decoracao(malha));
        }
        Ok(resultado)
    }
}

#[cfg(test)]
mod testes_da_troca_por_arquivo {
    use super::*;
    use importador::recursos::RecursosEmMemoria;

    /// Um cubo de 300 mm em OBJ (quatro faces por lado, com a tampa e o fundo).
    const CUBO: &str = "o Cubo\n\
        v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
        v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

    fn preparar(s: &mut Sessao, nome: &str) -> Importacao {
        s.preparar_importacao(CUBO.as_bytes(), nome, &RecursosEmMemoria::novo())
            .expect("prepara")
    }

    #[test]
    fn a_troca_deixa_selecionado_o_bloco_trocado_e_nenhum_bloco_removido() {
        let mut s = Sessao::nova();
        let i1 = preparar(&mut s, "antigo.obj");
        let antigo = s
            .confirmar_importacao(&i1, ComoEntra::Decoracao)
            .unwrap()
            .decoracao
            .unwrap();
        s.selecao
            .selecionar_so(crate::selecao::Item::Decoracao(antigo));
        let i2 = preparar(&mut s, "novo.obj");
        s.trocar_por_arquivo_importado(antigo, &i2, ComoEntra::Decoracao)
            .unwrap();
        assert_eq!(s.projeto().malhas().len(), 1);
        assert!(s.selecao.contem(crate::selecao::Item::Decoracao(antigo)));
        for item in s.selecao.itens() {
            if let crate::selecao::Item::Decoracao(d) = item {
                assert!(
                    s.projeto().malhas().contem(d),
                    "seleção aponta para bloco removido"
                );
            }
        }
    }

    #[test]
    fn troca_que_falha_desfaz_a_importacao_e_nao_deixa_bloco_solto() {
        let mut s = Sessao::nova();
        let i1 = preparar(&mut s, "antigo.obj");
        let antigo = s
            .confirmar_importacao(&i1, ComoEntra::Decoracao)
            .unwrap()
            .decoracao
            .unwrap();
        let i2 = preparar(&mut s, "novo.obj");
        let projeto_antes = s.projeto().clone();
        let passos_antes = s.historico().passos_desfazer();
        let refazer_antes = s.historico().passos_refazer();
        // A falha vem no fim da transação da troca, depois de a importação ter entrado como passo.
        let erro = s
            .trocar_por_arquivo_importado_com(antigo, &i2, ComoEntra::Decoracao, |_| {
                Err(modelo::Erro::ObjetoInexistente {
                    objeto: modelo::IdQualquer::de(antigo),
                })
            })
            .unwrap_err();
        assert!(matches!(erro, ErroImportar::Projeto(_)), "{erro:?}");
        // Nada da troca nem da importação fica no projeto: o bloco novo não sobra solto.
        assert_eq!(s.projeto(), &projeto_antes);
        assert_eq!(s.projeto().malhas().len(), 1);
        assert_eq!(s.historico().passos_desfazer(), passos_antes);
        // Nem na pilha de refazer: Ctrl+Y não devolve o bloco solto (S3).
        assert_eq!(s.historico().passos_refazer(), refazer_antes);
        assert_eq!(s.refazer(), None);
        // A barra de status mostra o erro da troca, e não o "Desfeito" de um desfazer.
        assert!(
            s.mensagem()
                .starts_with("Não foi possível trocar antigo por novo.obj"),
            "{}",
            s.mensagem()
        );
    }
}

#[cfg(test)]
mod testes_do_compartilhamento {
    use super::*;
    use importador::recursos::RecursosEmMemoria;

    /// Um cubo de 300 mm em OBJ (o mesmo de `testes_da_troca_por_arquivo`).
    const CUBO: &str = "o Cubo\n\
        v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
        v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

    /// Um cubo de 400 mm em OBJ com as faces viradas para fora. O `CUBO` acima tem faces viradas
    /// e recebe correção visual (o original é guardado); este não recebe.
    const CUBO_SADIO: &str = "o cubo\n\
        v 0 0 0\nv 400 0 0\nv 400 400 0\nv 0 400 0\n\
        v 0 0 400\nv 400 0 400\nv 400 400 400\nv 0 400 400\n\
        f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\n\
        f 2 3 7\nf 2 7 6\nf 3 4 8\nf 3 8 7\nf 4 1 5\nf 4 5 8\n";

    fn preparar(s: &mut Sessao, nome: &str) -> Importacao {
        s.preparar_importacao(CUBO.as_bytes(), nome, &RecursosEmMemoria::novo())
            .expect("prepara")
    }

    /// O `CUBO_SADIO`, como "sadio.obj".
    fn preparar_sadio(s: &mut Sessao) -> Importacao {
        s.preparar_importacao(
            CUBO_SADIO.as_bytes(),
            "sadio.obj",
            &RecursosEmMemoria::novo(),
        )
        .expect("prepara")
    }

    /// Hash do recurso limpo do único bloco do projeto.
    fn hash_do_recurso_limpo(s: &Sessao) -> String {
        let malha = s.projeto().malhas().iter().next().expect("um bloco").1;
        s.projeto()
            .obter(malha.recurso)
            .expect("recurso")
            .hash
            .clone()
    }

    #[test]
    fn depois_de_confirmar_cena_e_bytes_sao_os_mesmos_por_ponteiro() {
        let mut s = Sessao::nova();
        let i = preparar(&mut s, "antigo.obj");
        s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
        assert_eq!(s.importadas.len(), 1);
        let na_sessao = s.importadas.values().next().unwrap();
        let cache = s.cache_reimportacao.get(i.hash_original()).expect("cache");
        assert!(Arc::ptr_eq(na_sessao, i.cena_compartilhada()));
        assert!(Arc::ptr_eq(na_sessao, &cache.saida.cena_limpa));
        assert_eq!(
            i.cena_corrigida_compartilhada().map(Arc::as_ptr),
            cache.saida.cena_corrigida.as_ref().map(Arc::as_ptr)
        );
        let hash = hash_do_recurso_limpo(&s);
        assert!(Arc::ptr_eq(
            &i.arquivos_limpos().principal,
            &s.arquivos[&hash].principal
        ));
        assert!(Arc::ptr_eq(
            &i.arquivos_limpos().principal,
            &cache.saida.bytes_limpos
        ));
    }

    #[test]
    fn o_pedido_de_importacao_compartilha_o_cache_da_sessao_sem_copiar() {
        let mut s = Sessao::nova();
        let i = preparar(&mut s, "antigo.obj");
        s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
        let pedido = s.pedido_de_importacao().unwrap();
        let do_pedido = pedido
            .cache_reimportacao
            .get(i.hash_original())
            .expect("entrada do arquivo original");
        let da_sessao = s
            .cache_reimportacao
            .get(i.hash_original())
            .expect("cache da sessão");
        assert!(Arc::ptr_eq(do_pedido, da_sessao));
    }

    /// Sem o cache da sessão (como depois de reabrir o projeto), o pedido monta a entrada do
    /// `.glb` limpo a partir da própria sessão, e ela aponta para as mesmas cenas e bytes.
    #[test]
    fn o_pedido_monta_a_entrada_do_glb_limpo_sem_copiar() {
        let mut s = Sessao::nova();
        let i = preparar_sadio(&mut s);
        let limpo: Arc<[u8]> = Arc::clone(&i.arquivos_limpos().principal);
        s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();

        let mut s2 = Sessao::nova();
        let i2 = s2
            .preparar_importacao(&limpo, "limpo.glb", &RecursosEmMemoria::novo())
            .expect("prepara o glb limpo");
        s2.confirmar_importacao(&i2, ComoEntra::Decoracao).unwrap();
        let hash_em_uso = hash_do_recurso_limpo(&s2);
        assert_eq!(i2.hash_original(), hash_em_uso.as_str());

        s2.cache_reimportacao.clear();
        let pedido = s2.pedido_de_importacao().unwrap();
        let entrada = pedido
            .cache_reimportacao
            .get(&hash_em_uso)
            .expect("entrada do glb limpo");
        let cena_na_sessao = s2.importadas.values().next().unwrap();
        assert!(Arc::ptr_eq(&entrada.saida.cena_limpa, cena_na_sessao));
        assert!(
            entrada
                .saida
                .cena_corrigida
                .as_ref()
                .is_some_and(|c| Arc::ptr_eq(c, cena_na_sessao))
        );
        assert!(Arc::ptr_eq(
            &entrada.saida.bytes_limpos,
            &s2.arquivos[&hash_em_uso].principal
        ));
    }

    #[test]
    fn preparar_de_novo_o_mesmo_arquivo_reaproveita_a_cena_sem_copiar() {
        let mut s = Sessao::nova();
        let i1 = preparar(&mut s, "antigo.obj");
        s.confirmar_importacao(&i1, ComoEntra::Decoracao).unwrap();
        let i2 = preparar(&mut s, "antigo.obj");
        assert!(i2.reaproveitado());
        assert!(Arc::ptr_eq(
            i1.cena_compartilhada(),
            i2.cena_compartilhada()
        ));
        assert_eq!(
            i1.cena_corrigida_compartilhada().map(Arc::as_ptr),
            i2.cena_corrigida_compartilhada().map(Arc::as_ptr)
        );
        assert!(Arc::ptr_eq(
            &i1.arquivos_limpos().principal,
            &i2.arquivos_limpos().principal
        ));
        assert_eq!(i2.cena(), i1.cena());
        assert_eq!(i2.laudo(), i1.laudo());
        assert_eq!(i2.sugestoes(), i1.sugestoes());
        assert_eq!(
            i2.arquivos_limpos().principal,
            i1.arquivos_limpos().principal
        );
    }

    #[test]
    fn duas_confirmacoes_do_mesmo_arquivo_nao_duplicam_recurso_nem_cena() {
        let mut s = Sessao::nova();
        let i1 = preparar_sadio(&mut s);
        s.confirmar_importacao(&i1, ComoEntra::Decoracao).unwrap();
        let i2 = preparar_sadio(&mut s);
        s.confirmar_importacao(&i2, ComoEntra::Decoracao).unwrap();
        assert_eq!(s.projeto().malhas().len(), 2);
        assert_eq!(s.projeto().recursos().len(), 1);
        assert_eq!(s.importadas.len(), 1);
    }

    #[test]
    fn clonar_a_importacao_compartilha_a_cena_e_definir_unidade_no_clone_nao_mexe_na_original() {
        let mut s = Sessao::nova();
        let i = preparar(&mut s, "antigo.obj");
        s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
        let mut copia = i.clone();
        assert!(Arc::ptr_eq(
            copia.cena_compartilhada(),
            i.cena_compartilhada()
        ));
        let mm_original = i.mm_por_unidade();
        let cena_original: Cena = i.cena().clone();
        let cena_na_sessao: Cena = s.importadas.values().next().unwrap().as_ref().clone();
        copia.definir_unidade(10.0).unwrap();
        assert_eq!(copia.mm_por_unidade(), 10.0);
        assert_eq!(i.mm_por_unidade(), mm_original);
        assert_eq!(i.cena(), &cena_original);
        // A cópia trocou a cena por uma nova (não aponta mais para a mesma), e o cache segue com a
        // cena antiga por ponteiro.
        assert!(!Arc::ptr_eq(
            copia.cena_compartilhada(),
            i.cena_compartilhada()
        ));
        let cache = s.cache_reimportacao.get(i.hash_original()).expect("cache");
        assert!(Arc::ptr_eq(&cache.saida.cena_limpa, i.cena_compartilhada()));
        assert_eq!(
            s.importadas.values().next().unwrap().as_ref(),
            &cena_na_sessao
        );
    }

    /// Triângulos que a cena mostra (todas as malhas).
    fn triangulos_da_cena(cena: &Cena) -> usize {
        cena.malhas.iter().map(|m| m.triangulos.len()).sum()
    }

    #[test]
    fn sem_b17_a_cena_corrigida_nao_fica_guardada_nem_no_cache() {
        let mut s = Sessao::nova();
        let i = preparar_sadio(&mut s);
        assert!(
            i.decisoes()
                .iter()
                .all(|d| d.codigo != inspecao::Codigo::B17)
        );
        assert!(i.cena_corrigida_compartilhada().is_none());
        s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
        let cache = s.cache_reimportacao.get(i.hash_original()).expect("cache");
        assert!(cache.saida.cena_corrigida.is_none());

        let i2 = preparar_sadio(&mut s);
        assert!(i2.reaproveitado());
        assert!(i2.cena_corrigida_compartilhada().is_none());
        assert_eq!(i2.laudo(), i.laudo());
        assert_eq!(i2.sugestoes(), i.sugestoes());
        assert_eq!(i2.cena(), i.cena());
        assert_eq!(
            i2.arquivos_limpos().principal,
            i.arquivos_limpos().principal
        );
    }

    #[test]
    fn com_b17_a_cena_corrigida_fica_guardada_mesmo_depois_de_manter() {
        let mut s = Sessao::nova();
        let mut i = preparar_longe(&mut s);
        assert!(i.cena_corrigida_compartilhada().is_some());
        let pos = posicao_da_decisao(&i, inspecao::Codigo::B17);
        i.responder_decisao(pos, false).expect("manter");
        assert!(i.cena_corrigida_compartilhada().is_some());
        s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
        let hash = i.hash_original().to_owned();
        let cache = s.cache_reimportacao.get(&hash).expect("cache");
        // A cena corrigida guardada é a mesma que a importação tem (sem cópia).
        let corrigida_da_importacao = i.cena_corrigida_compartilhada().expect("cena corrigida");
        let guardada = cache
            .saida
            .cena_corrigida
            .as_ref()
            .expect("cena corrigida no cache");
        assert!(Arc::ptr_eq(corrigida_da_importacao, guardada));

        // Depois de "Manter", "Aplicar" ainda remove os pontos perdidos.
        i.responder_decisao(pos, true).expect("aplicar");
        assert_eq!(triangulos_da_cena(i.cena()), 800);

        // Reimportação: o B17 é perguntado de novo e "Aplicar" funciona.
        let mut i2 = preparar_longe(&mut s);
        assert!(i2.reaproveitado());
        let corrigida_da_reimportacao = i2.cena_corrigida_compartilhada().expect("cena corrigida");
        let guardada = s
            .cache_reimportacao
            .get(&hash)
            .expect("cache")
            .saida
            .cena_corrigida
            .as_ref()
            .expect("cena corrigida no cache");
        assert!(Arc::ptr_eq(corrigida_da_reimportacao, guardada));
        let pos2 = posicao_da_decisao(&i2, inspecao::Codigo::B17);
        i2.responder_decisao(pos2, true)
            .expect("aplicar na reimportação");
        assert_eq!(triangulos_da_cena(i2.cena()), 800);
    }

    /// Uma malha densa de 20 × 20 mm (20 × 20 quadrados de 1 mm, 441 vértices) e um triângulo
    /// solto em x = 800. Em mm, o triângulo fica dentro da margem do B17 (pelo menos 1000 mm);
    /// lido em cm, a malha tem 200 mm de largura e o triângulo fica a 8000 mm, fora da margem.
    fn obj_malha_densa_com_triangulo_solto() -> String {
        let n = 20usize;
        let mut obj = String::from("o malha\n");
        for j in 0..=n {
            for i in 0..=n {
                obj.push_str(&format!("v {i} {j} 0\n"));
            }
        }
        let idx = |i: usize, j: usize| j * (n + 1) + i + 1;
        for j in 0..n {
            for i in 0..n {
                let (a, b, c, d) = (idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1));
                obj.push_str(&format!("f {a} {b} {c}\nf {a} {c} {d}\n"));
            }
        }
        let base = (n + 1) * (n + 1) + 1;
        obj.push_str(&format!(
            "v 800 0 0\nv 801 0 0\nv 800 1 0\nf {} {} {}\n",
            base,
            base + 1,
            base + 2
        ));
        obj
    }

    #[test]
    fn trocar_a_unidade_pode_criar_a_decisao_dos_pontos_perdidos() {
        let mut s = Sessao::nova();
        let mut i = s
            .preparar_importacao(
                obj_malha_densa_com_triangulo_solto().as_bytes(),
                "malha.obj",
                &RecursosEmMemoria::novo(),
            )
            .expect("prepara");
        // Em mm o triângulo solto cabe na margem do B17: sem decisão, sem cena corrigida.
        assert!(
            i.decisoes()
                .iter()
                .all(|d| d.codigo != inspecao::Codigo::B17)
        );
        assert!(i.cena_corrigida_compartilhada().is_none());
        assert_eq!(triangulos_da_cena(i.cena()), 801);

        // Em cm o mesmo arquivo fica longe da malha: a decisão aparece, com a cena corrigida.
        i.definir_unidade(10.0).expect("cm");
        let pos = posicao_da_decisao(&i, inspecao::Codigo::B17);
        assert!(i.cena_corrigida_compartilhada().is_some());
        i.responder_decisao(pos, true).expect("aplicar");
        assert_eq!(triangulos_da_cena(i.cena()), 800);
    }

    #[test]
    fn panico_no_exame_entra_com_b00_sem_cena_corrigida_e_com_os_mesmos_triangulos() {
        let s = Sessao::nova();
        let mut lida = 0usize;
        let pedido = s.pedido_de_importacao().unwrap();
        let imp = pedido
            .preparar_com_examinador(
                CUBO_SADIO.as_bytes(),
                "panico.obj",
                &RecursosEmMemoria::novo(),
                &importador::Acompanhamento::default(),
                |cena, _, _, _| {
                    lida = triangulos_da_cena(cena);
                    panic!("falha simulada no exame");
                },
            )
            .expect("pânico no exame não pode derrubar a importação");
        assert!(lida > 0);
        assert!(imp.falha_exame());
        assert!(imp.laudo().is_none());
        assert_eq!(imp.quarentena_codigos(), &["B00".to_string()]);
        assert!(imp.cena_corrigida_compartilhada().is_none());
        assert_eq!(triangulos_da_cena(imp.cena()), lida);
    }

    /// Um OBJ de 20 × 20 quadrados de 100 mm a 20 km da origem, com um triângulo perdido a 5 km:
    /// a decisão B17 ("Remover pontos perdidos") é pedida (o mesmo de `tests/importacao_b17.rs`).
    fn obj_malha_longe_com_ponto_perdido() -> String {
        let x0 = 20_000_000.0;
        let n = 20usize;
        let mut obj = String::from("o C\n");
        for j in 0..=n {
            for i in 0..=n {
                obj.push_str(&format!(
                    "v {} {} 0\n",
                    x0 + (i as f64) * 100.0,
                    (j as f64) * 100.0
                ));
            }
        }
        let idx = |i: usize, j: usize| j * (n + 1) + i + 1;
        for j in 0..n {
            for i in 0..n {
                let (a, b, c, d) = (idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1));
                obj.push_str(&format!("f {a} {b} {c}\nf {a} {c} {d}\n"));
            }
        }
        // Triângulo perdido a 5 km (fora do corpo principal).
        let base = (n + 1) * (n + 1) + 1;
        obj.push_str(&format!(
            "v 5000000 0 0\nv 5000100 0 0\nv 5000000 100 0\nf {} {} {}\n",
            base,
            base + 1,
            base + 2
        ));
        obj
    }

    fn preparar_longe(s: &mut Sessao) -> Importacao {
        s.preparar_importacao(
            obj_malha_longe_com_ponto_perdido().as_bytes(),
            "longe.obj",
            &RecursosEmMemoria::novo(),
        )
        .expect("prepara")
    }

    fn posicao_da_decisao(imp: &Importacao, codigo: inspecao::Codigo) -> usize {
        imp.decisoes()
            .iter()
            .position(|d| d.codigo == codigo)
            .expect("decisão pedida")
    }

    /// Responde "Manter" a todas as decisões da importação.
    fn manter_todas(imp: &mut Importacao) {
        for idx in 0..imp.decisoes().len() {
            imp.responder_decisao(idx, false).expect("manter");
        }
    }

    /// O que a sessão e o cache guardam de um arquivo, por valor (para conferir que não mudaram).
    struct Guardado {
        cena_sessao: Cena,
        cena_limpa: Cena,
        cena_corrigida: Option<Cena>,
        bytes_limpos: Vec<u8>,
    }

    fn guardar(s: &Sessao, hash: &str) -> Guardado {
        let entrada = s.cache_reimportacao.get(hash).expect("cache da sessão");
        Guardado {
            cena_sessao: s
                .importadas
                .values()
                .next()
                .expect("uma cena na sessão")
                .as_ref()
                .clone(),
            cena_limpa: entrada.saida.cena_limpa.as_ref().clone(),
            cena_corrigida: entrada.saida.cena_corrigida.as_deref().cloned(),
            bytes_limpos: entrada.saida.bytes_limpos.to_vec(),
        }
    }

    fn conferir_guardado(s: &Sessao, hash: &str, g: &Guardado) {
        let entrada = s.cache_reimportacao.get(hash).expect("cache da sessão");
        assert_eq!(
            s.importadas.values().next().unwrap().as_ref(),
            &g.cena_sessao,
            "a cena da sessão mudou"
        );
        assert_eq!(entrada.saida.cena_limpa.as_ref(), &g.cena_limpa);
        assert_eq!(
            entrada.saida.cena_corrigida.as_deref(),
            g.cena_corrigida.as_ref()
        );
        assert_eq!(entrada.saida.bytes_limpos.to_vec(), g.bytes_limpos);
    }

    #[test]
    fn b17_na_importacao_reaproveitada_muda_a_sua_cena_e_nao_mexe_na_sessao_nem_no_cache() {
        let mut s = Sessao::nova();
        let mut i1 = preparar_longe(&mut s);
        manter_todas(&mut i1);
        s.confirmar_importacao(&i1, ComoEntra::Decoracao).unwrap();
        let hash = i1.hash_original().to_owned();

        let mut i2 = preparar_longe(&mut s);
        assert!(i2.reaproveitado());
        let guardado = guardar(&s, &hash);

        let pos = posicao_da_decisao(&i2, inspecao::Codigo::B17);
        i2.responder_decisao(pos, true)
            .expect("remover os pontos perdidos na reimportação");
        assert_ne!(i2.cena(), &guardado.cena_sessao, "a cena não mudou");
        assert!(!Arc::ptr_eq(
            i2.cena_compartilhada(),
            s.importadas.values().next().unwrap()
        ));
        conferir_guardado(&s, &hash, &guardado);

        // Terceira preparação: volta a cena guardada, a de antes da remoção.
        let i3 = preparar_longe(&mut s);
        assert!(i3.reaproveitado());
        assert_eq!(i3.cena(), &guardado.cena_sessao);
        conferir_guardado(&s, &hash, &guardado);
    }

    #[test]
    fn b06_no_glb_reimportado_muda_a_sua_cena_e_nao_mexe_na_sessao_nem_no_cache() {
        let bloco = inspecao::sinteticos::gerar_colecao_padrao()
            .into_iter()
            .find(|b| {
                b.nome_arquivo.ends_with(".glb")
                    && b.esperado
                        .achados
                        .iter()
                        .any(|a| a.codigo == inspecao::Codigo::B06)
            })
            .expect("bloco .glb com B06 na coleção sintética");
        let mut s = Sessao::nova();
        let mut i1 = s
            .preparar_importacao(
                &bloco.bytes,
                &bloco.nome_arquivo,
                &RecursosEmMemoria::novo(),
            )
            .expect("prepara o bloco com B06");
        manter_todas(&mut i1);
        s.confirmar_importacao(&i1, ComoEntra::Decoracao).unwrap();
        let hash = i1.hash_original().to_owned();

        let mut i2 = s
            .preparar_importacao(
                &bloco.bytes,
                &bloco.nome_arquivo,
                &RecursosEmMemoria::novo(),
            )
            .expect("reimporta o bloco");
        assert!(i2.reaproveitado());
        let guardado = guardar(&s, &hash);

        let pos = posicao_da_decisao(&i2, inspecao::Codigo::B06);
        let mm_antes = i2.mm_por_unidade();
        let tamanho_antes = i2.tamanho_total_mm();
        i2.responder_decisao(pos, true)
            .expect("aplicar o tamanho sugerido na reimportação");
        assert!(
            i2.mm_por_unidade() != mm_antes || i2.tamanho_total_mm() != tamanho_antes,
            "o B06 não mudou a escala nem o tamanho"
        );
        assert_ne!(i2.cena(), &guardado.cena_sessao, "a cena não mudou");
        assert!(!Arc::ptr_eq(
            i2.cena_compartilhada(),
            s.importadas.values().next().unwrap()
        ));
        conferir_guardado(&s, &hash, &guardado);

        let i3 = s
            .preparar_importacao(
                &bloco.bytes,
                &bloco.nome_arquivo,
                &RecursosEmMemoria::novo(),
            )
            .expect("terceira preparação");
        assert!(i3.reaproveitado());
        assert_eq!(i3.cena(), &guardado.cena_sessao);
        conferir_guardado(&s, &hash, &guardado);
    }
}

#[cfg(test)]
mod testes_do_disco {
    use super::*;
    use importador::recursos::{RecursosDaPasta, RecursosEmMemoria};

    /// O mesmo cubo de 400 mm de `testes_do_compartilhamento`, em OBJ.
    const CUBO_SADIO: &str = "o cubo\n\
        v 0 0 0\nv 400 0 0\nv 400 400 0\nv 0 400 0\n\
        v 0 0 400\nv 400 0 400\nv 400 400 400\nv 0 400 400\n\
        f 1 3 2\nf 1 4 3\nf 5 6 7\nf 5 7 8\nf 1 2 6\nf 1 6 5\n\
        f 2 3 7\nf 2 7 6\nf 3 4 8\nf 3 8 7\nf 4 1 5\nf 4 5 8\n";

    /// Pasta temporária do teste, apagada ao sair.
    struct Pasta(std::path::PathBuf);

    impl Pasta {
        fn nova(nome: &str) -> Self {
            let caminho =
                std::env::temp_dir().join(format!("axiordos-disco-{}-{nome}", std::process::id()));
            let _ = std::fs::remove_dir_all(&caminho);
            std::fs::create_dir_all(&caminho).expect("pasta temporária");
            Self(caminho)
        }
    }

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Grava `bytes` como `nome` na pasta e devolve o caminho.
    fn gravar(pasta: &Pasta, nome: &str, bytes: &[u8]) -> std::path::PathBuf {
        let caminho = pasta.0.join(nome);
        std::fs::write(&caminho, bytes).expect("gravar o arquivo de teste");
        caminho
    }

    /// O nome do arquivo, sem a pasta, como o programa o entrega.
    fn nome_de(caminho: &Path) -> String {
        caminho
            .file_name()
            .expect("tem nome")
            .to_string_lossy()
            .into_owned()
    }

    /// Importa do disco, com os recursos vazios (o arquivo não tem externos).
    fn preparar_do_disco(s: &mut Sessao, caminho: &Path) -> Result<Importacao, ErroImportar> {
        s.pedido_de_importacao()?.preparar_do_disco(
            caminho,
            &nome_de(caminho),
            &RecursosEmMemoria::novo(),
            &Acompanhamento::default(),
        )
    }

    fn posicao_da_decisao(imp: &Importacao, codigo: inspecao::Codigo) -> usize {
        imp.decisoes()
            .iter()
            .position(|d| d.codigo == codigo)
            .expect("decisão pedida")
    }

    /// O leitor de .skp aceita uma leitura por vez no processo: os testes que leem um .skp entram um de cada
    /// vez, senão um deles pode achar o leitor ocupado.
    #[cfg(feature = "skp")]
    fn vez_do_skp() -> std::sync::MutexGuard<'static, ()> {
        static VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());
        VEZ.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Um .skp pequeno e sintético, como o de `tests/leitura_de_modelo.rs`: uma face na raiz e a
    /// definição "Caixa" colocada uma vez.
    #[cfg(feature = "skp")]
    fn skp_pequeno() -> Vec<u8> {
        use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};
        let mut b = create();
        let mut definicao = b
            .add_component_definition("Caixa", &DefinitionOptions::default())
            .expect("definição");
        definicao
            .add_face(
                &[
                    [0.0, 0.0, 0.0],
                    [50.0, 0.0, 0.0],
                    [50.0, 50.0, 0.0],
                    [0.0, 50.0, 0.0],
                ],
                &FaceOptions::default(),
            )
            .expect("face da definição");
        let handle = definicao.close().expect("fechar a definição");
        b.add_face(
            &[
                [0.0, 0.0, 0.0],
                [100.0, 0.0, 0.0],
                [100.0, 100.0, 0.0],
                [0.0, 100.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da raiz");
        b.add_instance(
            handle,
            &InstanceOptions {
                translation: [200.0, 0.0, 0.0],
                ..Default::default()
            },
        )
        .expect("instância");
        b.to_bytes().expect("bytes do .skp")
    }

    /// Importa `caminho` como `preparar_do_disco`, mas guarda um `Weak` dos bytes e confere, no
    /// exame e no fim, que eles já saíram da memória (só a leitura os teve).
    fn importar_provando_que_os_bytes_saem(s: &mut Sessao, caminho: &Path) -> Importacao {
        let bytes = ler_do_disco(caminho).expect("ler do disco");
        let fraco = Arc::downgrade(&bytes);
        let vivos_no_exame: Cell<Option<bool>> = Cell::new(None);
        let pedido = s.pedido_de_importacao().expect("pedido de importação");
        let importacao = pedido
            .preparar_com_fonte(
                bytes,
                FonteDoOriginal::Disco(caminho.to_path_buf()),
                &nome_de(caminho),
                &RecursosEmMemoria::novo(),
                &Acompanhamento::default(),
                |cena, ocorrencias, regras, acomp| {
                    // O examinador roda dentro de `catch_unwind` (um pânico vira B00), então o
                    // resultado é guardado aqui e conferido fora dele.
                    vivos_no_exame.set(Some(fraco.upgrade().is_some()));
                    inspecao::inspecionar_acompanhado(cena, ocorrencias, regras, acomp)
                },
            )
            .expect("importar do disco");
        assert_eq!(
            vivos_no_exame.get(),
            Some(false),
            "os bytes ainda estavam na memória quando o exame começou (ou o exame não rodou)"
        );
        assert!(
            fraco.upgrade().is_none(),
            "os bytes ficaram na memória depois da importação"
        );
        importacao
    }

    #[test]
    fn obj_do_disco_sai_da_memoria_antes_do_exame_e_depois_da_importacao() {
        let pasta = Pasta::nova("bytes-saem-obj");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s = Sessao::nova();
        let _importacao = importar_provando_que_os_bytes_saem(&mut s, &caminho);
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_do_disco_sai_da_memoria_antes_do_exame_e_depois_da_importacao() {
        let _vez = vez_do_skp();
        let pasta = Pasta::nova("bytes-saem-skp");
        let caminho = gravar(&pasta, "caixa.skp", &skp_pequeno());
        let mut s = Sessao::nova();
        let _importacao = importar_provando_que_os_bytes_saem(&mut s, &caminho);
    }

    /// Importa do disco com a pergunta de memória `autorizar`.
    fn importar_com_aviso(
        s: &mut Sessao,
        caminho: &Path,
        autorizar: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Importacao, ErroImportar> {
        s.pedido_de_importacao()?.preparar_do_disco_com_aviso(
            caminho,
            &nome_de(caminho),
            &RecursosEmMemoria::novo(),
            &Acompanhamento::default(),
            autorizar,
        )
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_recusado_na_pergunta_de_memoria_cancela_com_a_memoria_estimada() {
        let _vez = vez_do_skp();
        let pasta = Pasta::nova("aviso-recusado");
        let bytes = skp_pequeno();
        let caminho = gravar(&pasta, "caixa.skp", &bytes);
        let mut s = Sessao::nova();
        let mut chamadas: Vec<u64> = Vec::new();
        let resultado = importar_com_aviso(&mut s, &caminho, &mut |memoria: u64| {
            chamadas.push(memoria);
            false
        });
        assert!(matches!(
            resultado,
            Err(ErroImportar::Arquivo(ErroImportacao::Cancelado))
        ));
        assert_eq!(
            chamadas,
            vec![leitor_skp::memoria_estimada(&bytes, &leitor_skp::Opcoes::default()).unwrap()]
        );
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_que_o_leitor_recusa_nao_pergunta() {
        let _vez = vez_do_skp();
        let pasta = Pasta::nova("nao-pergunta");
        let caminho = gravar(&pasta, "caixa.skp", b"nao sou um skp");
        let mut s = Sessao::nova();
        let mut chamadas: Vec<u64> = Vec::new();
        let resultado = importar_com_aviso(&mut s, &caminho, &mut |memoria: u64| {
            chamadas.push(memoria);
            false
        });
        assert!(
            chamadas.is_empty(),
            "o leitor recusa antes de ler: não pergunta"
        );
        assert!(resultado.is_err(), "a leitura dá o erro de sempre");
        assert!(
            !matches!(
                resultado,
                Err(ErroImportar::Arquivo(ErroImportacao::Cancelado))
            ),
            "recusar sem pergunta não é cancelamento do usuário"
        );
    }

    #[cfg(feature = "skp")]
    #[test]
    fn skp_aceito_na_pergunta_importa_e_pergunta_uma_vez() {
        let _vez = vez_do_skp();
        let pasta = Pasta::nova("aviso-aceito");
        let bytes = skp_pequeno();
        let caminho = gravar(&pasta, "caixa.skp", &bytes);
        let mut s = Sessao::nova();
        let mut chamadas: Vec<u64> = Vec::new();
        let importacao = importar_com_aviso(&mut s, &caminho, &mut |memoria: u64| {
            chamadas.push(memoria);
            true
        })
        .expect("importa depois de aceitar a memória");
        assert!(!importacao.reaproveitado());
        assert_eq!(
            chamadas,
            vec![leitor_skp::memoria_estimada(&bytes, &leitor_skp::Opcoes::default()).unwrap()]
        );
    }

    #[test]
    fn obj_nao_pergunta_memoria() {
        let pasta = Pasta::nova("aviso-obj");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s = Sessao::nova();
        let mut chamadas: Vec<u64> = Vec::new();
        importar_com_aviso(&mut s, &caminho, &mut |memoria: u64| {
            chamadas.push(memoria);
            true
        })
        .expect("importa o OBJ");
        assert!(chamadas.is_empty(), "OBJ não tem medida de memória");
    }

    #[cfg(feature = "skp")]
    #[test]
    fn reimportacao_do_skp_pelo_cache_nao_pergunta() {
        let _vez = vez_do_skp();
        let pasta = Pasta::nova("aviso-cache");
        let caminho = gravar(&pasta, "caixa.skp", &skp_pequeno());
        let mut s = Sessao::nova();
        let primeira =
            importar_com_aviso(&mut s, &caminho, &mut |_: u64| true).expect("primeira importação");
        s.confirmar_importacao(&primeira, ComoEntra::Decoracao)
            .unwrap();
        let mut chamadas: Vec<u64> = Vec::new();
        let segunda = importar_com_aviso(&mut s, &caminho, &mut |memoria: u64| {
            chamadas.push(memoria);
            true
        })
        .expect("reimportação");
        assert!(segunda.reaproveitado());
        assert!(chamadas.is_empty(), "reaproveitado pelo cache não pergunta");
    }

    #[test]
    fn disco_e_memoria_dao_o_mesmo_registro_bytes_limpos_e_laudo() {
        let pasta = Pasta::nova("igual");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s_disco = Sessao::nova();
        let do_disco = preparar_do_disco(&mut s_disco, &caminho).expect("prepara do disco");
        let mut s_memoria = Sessao::nova();
        let da_memoria = s_memoria
            .preparar_importacao(
                CUBO_SADIO.as_bytes(),
                "sadio.obj",
                &RecursosEmMemoria::novo(),
            )
            .expect("prepara da memória");
        assert_eq!(
            do_disco.registro_do_arquivo(),
            da_memoria.registro_do_arquivo()
        );
        assert_eq!(
            do_disco.arquivos_limpos().principal.as_ref(),
            da_memoria.arquivos_limpos().principal.as_ref()
        );
        assert_eq!(
            format!("{:?}", do_disco.laudo()),
            format!("{:?}", da_memoria.laudo())
        );
    }

    #[test]
    fn importar_do_disco_nao_guarda_os_bytes_e_a_reimportacao_tambem_nao() {
        let pasta = Pasta::nova("sem-bytes");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s = Sessao::nova();
        let i1 = preparar_do_disco(&mut s, &caminho).expect("prepara do disco");
        assert!(matches!(i1.fonte_do_original(), FonteDoOriginal::Disco(_)));
        s.confirmar_importacao(&i1, ComoEntra::Decoracao)
            .expect("confirma");
        let i2 = preparar_do_disco(&mut s, &caminho).expect("reimporta do disco");
        assert!(i2.reaproveitado());
        assert!(matches!(i2.fonte_do_original(), FonteDoOriginal::Disco(_)));
    }

    #[test]
    fn trocar_a_unidade_do_disco_da_o_mesmo_que_a_da_memoria() {
        let pasta = Pasta::nova("unidade");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s = Sessao::nova();
        let mut do_disco = preparar_do_disco(&mut s, &caminho).expect("prepara do disco");
        let mut s_memoria = Sessao::nova();
        let mut da_memoria = s_memoria
            .preparar_importacao(
                CUBO_SADIO.as_bytes(),
                "sadio.obj",
                &RecursosEmMemoria::novo(),
            )
            .expect("prepara da memória");
        do_disco
            .definir_unidade(10.0)
            .expect("troca a unidade do disco");
        da_memoria
            .definir_unidade(10.0)
            .expect("troca a unidade da memória");
        assert_eq!(do_disco.mm_por_unidade(), 10.0);
        assert_eq!(do_disco.mm_por_unidade(), da_memoria.mm_por_unidade());
        assert_eq!(do_disco.tamanho_total_mm(), da_memoria.tamanho_total_mm());
        assert_eq!(do_disco.cena(), da_memoria.cena());
    }

    #[test]
    fn obj_do_disco_apagado_depois_de_lido_nao_troca_a_unidade_e_confirma_igual() {
        let pasta = Pasta::nova("apagado");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s = Sessao::nova();
        let mut i = preparar_do_disco(&mut s, &caminho).expect("prepara do disco");
        let mm_antes = i.mm_por_unidade();
        let caixa_antes = i.caixa_do_modelo();
        let decisoes_antes = i.decisoes().to_vec();
        let limpos_antes = i.arquivos_limpos().principal.to_vec();
        std::fs::remove_file(&caminho).expect("apagar o arquivo");
        let erro = i
            .definir_unidade(10.0)
            .expect_err("sem o arquivo não troca a unidade");
        assert!(matches!(erro, ErroImportar::OriginalNaoAchado { .. }));
        assert_eq!(i.mm_por_unidade(), mm_antes);
        assert_eq!(i.caixa_do_modelo(), caixa_antes);
        assert_eq!(i.decisoes(), decisoes_antes.as_slice());
        assert_eq!(i.arquivos_limpos().principal.to_vec(), limpos_antes);
        s.confirmar_importacao(&i, ComoEntra::Decoracao)
            .expect("confirma mesmo sem o arquivo");
        assert_eq!(s.importadas.len(), 1);
    }

    #[test]
    fn obj_do_disco_trocado_por_outro_do_mesmo_tamanho_ou_maior_nao_muda_nada() {
        let pasta = Pasta::nova("trocado");
        let caminho = gravar(&pasta, "sadio.obj", CUBO_SADIO.as_bytes());
        let mut s = Sessao::nova();
        let mut i = preparar_do_disco(&mut s, &caminho).expect("prepara do disco");
        let mm_antes = i.mm_por_unidade();
        let limpos_antes = i.arquivos_limpos().principal.to_vec();

        // Mesmo tamanho: só muda um número (400 vira 300).
        let mesmo_tamanho = CUBO_SADIO.replacen("v 400 0 0", "v 300 0 0", 1);
        assert_eq!(mesmo_tamanho.len(), CUBO_SADIO.len());
        std::fs::write(&caminho, mesmo_tamanho.as_bytes()).expect("trocar o arquivo");
        let erro = i
            .definir_unidade(10.0)
            .expect_err("arquivo trocado do mesmo tamanho não pode ser relido");
        assert!(matches!(erro, ErroImportar::OriginalMudou { .. }));
        assert_eq!(i.mm_por_unidade(), mm_antes);
        assert_eq!(i.arquivos_limpos().principal.to_vec(), limpos_antes);

        // Maior: o tamanho já não bate.
        let maior = format!("{CUBO_SADIO}# outro arquivo, com mais bytes\n");
        std::fs::write(&caminho, maior.as_bytes()).expect("trocar o arquivo");
        let erro = i
            .definir_unidade(10.0)
            .expect_err("arquivo trocado por um maior não pode ser relido");
        assert!(matches!(erro, ErroImportar::OriginalMudou { .. }));
        assert_eq!(i.mm_por_unidade(), mm_antes);
        assert_eq!(i.arquivos_limpos().principal.to_vec(), limpos_antes);
    }

    #[test]
    fn b06_do_disco_da_o_mesmo_que_o_da_memoria_e_sem_o_arquivo_fica_pendente() {
        let bloco = inspecao::sinteticos::gerar_colecao_padrao()
            .into_iter()
            .find(|b| {
                b.nome_arquivo.ends_with(".glb")
                    && b.esperado
                        .achados
                        .iter()
                        .any(|a| a.codigo == inspecao::Codigo::B06)
            })
            .expect("bloco .glb com B06 na coleção sintética");
        let pasta = Pasta::nova("b06");
        let caminho = gravar(&pasta, &bloco.nome_arquivo, &bloco.bytes);

        let mut s = Sessao::nova();
        let mut do_disco = preparar_do_disco(&mut s, &caminho).expect("prepara do disco");
        let mut s_memoria = Sessao::nova();
        let mut da_memoria = s_memoria
            .preparar_importacao(
                &bloco.bytes,
                &bloco.nome_arquivo,
                &RecursosEmMemoria::novo(),
            )
            .expect("prepara da memória");
        let pos = posicao_da_decisao(&do_disco, inspecao::Codigo::B06);
        do_disco
            .responder_decisao(pos, true)
            .expect("aplica o B06 no disco");
        da_memoria
            .responder_decisao(pos, true)
            .expect("aplica o B06 na memória");
        assert_eq!(do_disco.mm_por_unidade(), da_memoria.mm_por_unidade());
        assert_eq!(do_disco.tamanho_total_mm(), da_memoria.tamanho_total_mm());
        assert_eq!(do_disco.cena(), da_memoria.cena());

        // Sem o arquivo: a decisão segue pendente e nada muda.
        let mut s2 = Sessao::nova();
        let mut sem_arquivo = preparar_do_disco(&mut s2, &caminho).expect("prepara do disco");
        let pendentes = sem_arquivo.decisoes_pendentes();
        let mm_antes = sem_arquivo.mm_por_unidade();
        std::fs::remove_file(&caminho).expect("apagar o arquivo");
        let erro = sem_arquivo
            .responder_decisao(pos, true)
            .expect_err("sem o arquivo o B06 não é aplicado");
        assert!(matches!(erro, ErroImportar::OriginalNaoAchado { .. }));
        assert_eq!(sem_arquivo.decisoes_pendentes(), pendentes);
        assert_eq!(sem_arquivo.mm_por_unidade(), mm_antes);
    }

    #[test]
    fn externos_da_reimportacao_do_disco_sao_os_mesmos_por_ponteiro() {
        let pasta = Pasta::nova("externos");
        let caminho = gravar(
            &pasta,
            "com.obj",
            b"mtllib com.mtl\no cubo\nv 0 0 0\nv 400 0 0\nv 400 400 0\nf 1 2 3\n",
        );
        gravar(&pasta, "com.mtl", b"newmtl cor\nKd 1 0 0\n");
        let recursos = RecursosDaPasta::nova(pasta.0.clone());
        let mut s = Sessao::nova();
        let i1 = s
            .pedido_de_importacao()
            .expect("pedido")
            .preparar_do_disco(
                &caminho,
                &nome_de(&caminho),
                &recursos,
                &Acompanhamento::default(),
            )
            .expect("prepara do disco");
        s.confirmar_importacao(&i1, ComoEntra::Decoracao)
            .expect("confirma");
        let i2 = s
            .pedido_de_importacao()
            .expect("pedido")
            .preparar_do_disco(
                &caminho,
                &nome_de(&caminho),
                &recursos,
                &Acompanhamento::default(),
            )
            .expect("reimporta do disco");
        assert!(i2.reaproveitado());
        assert!(Arc::ptr_eq(
            i1.externos_compartilhados(),
            i2.externos_compartilhados()
        ));
    }
}
