//! A importação de modelos 3D na sessão: preparar (ler e sugerir, sem mudar o projeto) e
//! confirmar (uma transação desfazível). Os tipos da tela estão em [`crate::importacao`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use importador::recursos::{ErroRecurso, Recursos, SemRecursos};
use importador::{Acompanhamento, ErroImportacao, Formato};
use modelo::{
    Ambiente, Chapa, Fitas, Id, Medida, Movel, ObjetoMalha, Origem, PadraoConstrutivo, Papel,
    ParteDaMalha, PontoPlanta, Recurso, Transformacao,
};
use vista3d::ChaveCena;

use super::{ArquivosDoRecurso, ErroImportar, Sessao, extensao_do_formato};
use crate::importacao::{
    ComoEntra, Importacao, LimitesDeEspessura, PedidoDeMaterial, ResultadoDaImportacao,
    materiais_provisorios, opcoes_de_leitura,
};
use crate::leitura_de_modelo;
use crate::recurso_arquivo::hash_sha256;
use crate::selecao::Item;

/// Folga entre a obra existente e uma decoração importada, em mm.
const FOLGA_DA_IMPORTACAO: f64 = 500.0;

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

/// O pedido de uma importação, sem a sessão: é `Send`, então a leitura e a medição podem rodar
/// numa thread de trabalho. Vem de [`Sessao::pedido_de_importacao`].
pub struct PedidoDeImportacao {
    limites: LimitesDeEspessura,
}

impl PedidoDeImportacao {
    /// Lê e mede o modelo de `bytes`, como [`Sessao::preparar_importacao`], mas sem a sessão.
    /// `nome_arquivo` dá o formato (pela extensão, ou pelo conteúdo) e o nome da decoração;
    /// `recursos` dá os arquivos externos; `acomp` mostra o progresso e cancela a leitura
    /// (cancelada, dá [`ErroImportacao::Cancelado`]).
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
        let caminho = std::path::Path::new(nome_arquivo);
        let extensao = caminho.extension().and_then(|e| e.to_str());
        let formato = Formato::detectar(extensao, &bytes).ok_or_else(|| {
            ErroImportar::Arquivo(ErroImportacao::FormatoDesconhecido {
                extensao: extensao.map(str::to_string),
            })
        })?;
        let registrador = Registrador {
            interno: recursos,
            lidos: RefCell::new(BTreeMap::new()),
        };
        // A importação pela tela não tem prazo para o .skp: quem a pede pode cancelar (o `acomp`), e
        // a leitura de um .skp grande é o trabalho todo.
        let cena = leitura_de_modelo::ler_com_prazo_compartilhado(
            formato,
            Arc::clone(&bytes),
            &registrador,
            &opcoes_de_leitura(formato, None),
            acomp,
            std::time::Duration::MAX,
        )
        .map_err(ErroImportar::Arquivo)?;
        let arquivos = ArquivosDoRecurso {
            nome_arquivo: caminho.file_name().map_or_else(
                || nome_arquivo.to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            extensao_do_formato: extensao_do_formato(formato).to_string(),
            principal: bytes,
            externos: registrador.lidos.into_inner(),
        };
        let nome = caminho
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("Decoração")
            .to_string();
        Ok(Importacao::nova(
            arquivos,
            nome,
            formato,
            cena,
            self.limites,
        ))
    }
}

/// Verificação de compilação (em toda build): a importação e o pedido podem ir para outra thread.
const _: fn() = || {
    fn exige_send<T: Send>() {}
    exige_send::<Importacao>();
    exige_send::<PedidoDeImportacao>();
};

impl Sessao {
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

    /// Lê um modelo 3D e o mede, **sem mudar o projeto**: devolve a [`Importacao`] para a
    /// tela mostrar e a pessoa confirmar com [`Sessao::confirmar_importacao`]. `recursos` dá
    /// os arquivos externos que o formato peça (`.bin`, `.mtl`); os lidos ficam guardados na
    /// importação.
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

    /// O que a preparação de uma importação precisa da sessão, copiado: o [`PedidoDeImportacao`]
    /// roda fora da sessão (por exemplo, numa thread de trabalho enquanto a tela segue
    /// respondendo). Em sessão somente leitura, dá [`ErroImportar::SomenteLeitura`].
    pub fn pedido_de_importacao(&self) -> Result<PedidoDeImportacao, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        Ok(PedidoDeImportacao {
            limites: LimitesDeEspessura {
                minima: self.padrao_da_empresa.limites.espessura_minima_chapa,
                maxima: self.padrao_da_empresa.limites.espessura_maxima_chapa,
            },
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
        acervo: &acervo::Acervo,
        id: &str,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        let resultado = self.inserir_objeto_do_acervo_sem_mensagem(acervo, id, posicao);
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

    fn inserir_objeto_do_acervo_sem_mensagem(
        &mut self,
        acervo: &acervo::Acervo,
        id: &str,
        posicao: Option<PontoPlanta>,
    ) -> Result<Id<ObjetoMalha>, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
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
        let mut importacao = self.preparar_importacao(&bytes, &nome_arquivo, &SemRecursos)?;
        importacao.definir_nome(item.nome.clone());
        let passo = format!("Inserir {} do acervo", item.nome);
        let resultado =
            self.confirmar_sem_mensagem(&importacao, ComoEntra::Decoracao, posicao, Some(&passo))?;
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
    /// - [`ComoEntra::Decoracao`]: o modelo inteiro vira um [`ObjetoMalha`] (com o recurso),
    ///   ao lado da obra e assentado no piso.
    /// - [`ComoEntra::ChapasLivres`]: as sugestões marcadas viram chapas de um móvel livre
    ///   novo (mesmo ambiente e mesma posição que a decoração teria), cada uma na posição em
    ///   que a geometria importada estava; o resto do modelo continua como decoração, com as
    ///   partes que viraram chapa em `partes_ocultas`. Se tudo virou chapa, não cria
    ///   decoração nem recurso. Os materiais são provisórios (ver
    ///   [`materiais_provisorios`]).
    ///
    /// A unidade escolhida para OBJ e 3DS vai no `ObjetoMalha` e sobrevive a salvar e abrir.
    /// A importação não é consumida: se a confirmação falha (arquivo grande demais para o
    /// projeto, por exemplo), a tela continua aberta com ela.
    pub fn confirmar_importacao(
        &mut self,
        importacao: &Importacao,
        como: ComoEntra,
    ) -> Result<ResultadoDaImportacao, ErroImportar> {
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

    /// `posicao_pedida`: se `Some`, a decoração vai com o centro da caixa do modelo na planta
    /// nesse ponto (a base no piso); se `None`, a regra da importação (ao lado da obra).
    /// `passo`: o nome do passo de desfazer; `None` = "Importar <nome>".
    fn confirmar_sem_mensagem(
        &mut self,
        importacao: &Importacao,
        como: ComoEntra,
        posicao_pedida: Option<PontoPlanta>,
        passo: Option<&str>,
    ) -> Result<ResultadoDaImportacao, ErroImportar> {
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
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

        let arquivos = importacao.arquivos();
        let nome = importacao.nome().to_owned();
        let cena = importacao.cena();

        // Assentada no piso (z mínimo do modelo = 0) e ao lado da obra existente, pela caixa
        // do próprio modelo (um glTF centrado na origem não invade a obra nem afunda no piso).
        let obra = self.cena_da_obra().caixa();
        let modelo_caixa = importacao.caixa_do_modelo();
        let posicao = if let Some(ponto) = posicao_pedida {
            // Centro da caixa do modelo na planta no ponto pedido; base no piso.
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

        // O recurso (só se a decoração existe): o hash é o SHA-256 do conteúdo que o pacote
        // `arquivo` guarda.
        let conteudo = arquivos.conteudo_no_arquivo();
        let hash = hash_sha256(&conteudo);
        let tamanho_no_arquivo = conteudo.len() as u64;
        drop(conteudo);
        let extensao_recurso = arquivos.extensao_no_arquivo().to_string();
        let recurso_existente = self
            .projeto
            .recursos()
            .iter()
            .find(|(_, r)| r.hash == hash)
            .map(|(id, _)| id);
        if precisa_decoracao && recurso_existente.is_none() {
            self.conferir_limites_de_decoracao(
                &arquivos.nome_arquivo,
                &hash,
                tamanho_no_arquivo,
                0,
            )?;
        }
        let ambiente_existente = self
            .projeto
            .ambientes()
            .iter()
            .min_by_key(|(_, a)| a.ordem)
            .map(|(id, _)| id);
        let nome_original = arquivos.nome_arquivo.clone();
        let mm_por_unidade = importacao.unidade_escolhida();
        // A impressão de cada parte que vai ficar oculta, para o arquivo reconhecer, ao reabrir,
        // se o importador ainda separa o modelo do mesmo jeito.
        let impressoes_das_partes: Vec<modelo::ImpressaoDaParte> = ocultas
            .iter()
            .filter_map(|p| vista3d::impressao_da_parte(cena, *p))
            .collect();
        let partes_ocultas = ocultas;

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
                    let recurso = match recurso_existente {
                        Some(id) => id,
                        None => tx.inserir(Recurso {
                            hash: hash.clone(),
                            extensao: extensao_recurso.clone(),
                            nome_original: nome_original.clone(),
                        }),
                    };
                    recurso_da_decoracao = Some(recurso);
                    resultado.decoracao = Some(tx.inserir(ObjetoMalha {
                        ambiente,
                        recurso,
                        nome: nome.clone(),
                        posicao,
                        dicas: None,
                        etiquetas: vec![],
                        partes_ocultas: partes_ocultas.clone(),
                        mm_por_unidade,
                        impressoes_das_partes: impressoes_das_partes.clone(),
                    }));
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
            // Mesmo hash e mesma unidade = mesmo conteúdo: a cena lida é a mesma, e a que já
            // está na sessão (talvez a que o refazer vai reinserir) fica como está.
            self.importadas
                .entry(ChaveCena::nova(recurso, mm_por_unidade))
                .or_insert_with(|| cena.clone());
            self.arquivos
                .entry(hash)
                .or_insert_with(|| arquivos.clone());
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
