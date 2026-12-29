//! O que a planta empresta da sessão para agir: o projeto e o histórico (por referência
//! mutável), o aviso de somente leitura e a fila dos registros aplicados.
//!
//! A [`Planta`](super::Planta) **não guarda** o projeto: cada chamada que pode mudá-lo recebe um
//! [`Mundo`]. [`Sessao::planta_com`](crate::Sessao::planta_com) monta um `Mundo` sobre a própria
//! sessão e, ao voltar, entrega os registros aplicados à fila do arquivo (a mesma de
//! [`Sessao::tomar_registros`](crate::Sessao::tomar_registros)). Os testes montam um `Mundo` com
//! um `Projeto` e um `Historico` soltos.
//!
//! # Uma operação, um passo de desfazer
//!
//! [`executar_lote`] roda os comandos do `cad2d` numa **transação só** do projeto (um registro no
//! histórico). Um lote de vários comandos (as linhas de um `LINE` com vários segmentos) é atômico:
//! roda sobre uma cópia do documento e só a troca pelo original se todos funcionaram.

use std::collections::BTreeMap;

use cad2d::GanchosCotas;
use cad2d::comandos::{Comando, Contexto, MemoriaDosComandos, aplicar};
use cad2d::edicao::ResultadoEdicao;
use cad2d::prancha::{EstadoDaVista, estado_e_documentos_da_vista};
use modelo::{
    DefinicaoDeVista, Desenho2D, Documento2D, DonoDesenho, Entidade2D, Historico, Id, ObjetoMalha,
    Prancha, Projeto, Registro,
};

/// A recusa de desenhar numa vista indisponível: a mesma mensagem no comando e na alça.
pub(super) fn recusa_vista_indisponivel(nome: &str, motivo: &str) -> String {
    format!("A vista «{nome}» está indisponível ({motivo}): não dá para desenhar nela.")
}

/// Como um registro chegou ao projeto numa chamada da planta ou da prancha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sentido {
    /// Um passo novo (transação).
    Novo,
    /// Um desfazer do histórico do projeto.
    Desfeito,
    /// Um refazer do histórico do projeto.
    Refeito,
}

/// Um registro que a chamada aplicou ao projeto, e como.
#[derive(Clone, Debug)]
pub struct Aplicado {
    pub registro: Registro,
    pub sentido: Sentido,
}

/// O topo das pilhas de passo da sessão que o histórico do projeto não tem: hoje, uma luminária
/// criada no 3D. Quando ela é o passo mais recente, o Desfazer e o Refazer da planta e da prancha
/// **pedem à sessão** ([`Mundo::pedido_da_sessao`]) em vez de desfazer o histórico por cima dela
/// (o que tiraria a parede, que é mais antiga). Ver [`Sessao::planta_com`](crate::Sessao::planta_com).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TopoDaSessao {
    /// O nome do passo que o Desfazer desfaz, se ele não é do histórico.
    pub desfazer: Option<String>,
    /// O nome do passo que o Refazer refaz, se ele não é do histórico.
    pub refazer: Option<String>,
}

/// O projeto e o histórico emprestados à planta durante uma chamada.
pub struct Mundo<'a> {
    pub projeto: &'a mut Projeto,
    pub historico: &'a mut Historico,
    /// O projeto está aberto só para leitura: nada que o modifique funciona.
    pub somente_leitura: bool,
    /// Sobe a cada mudança do projeto (a da sessão: `versao_do_projeto`). A planta compara com a
    /// que viu para refazer os caches. Quem monta o `Mundo` por fora da sessão mantém o número.
    pub versao: u64,
    /// Os registros que esta chamada aplicou, na ordem (transações, desfazer, refazer).
    pub aplicados: Vec<Aplicado>,
    /// O topo das pilhas da sessão que o histórico não tem (ver [`TopoDaSessao`]).
    pub topo_da_sessao: TopoDaSessao,
    /// Um desfazer (`false`) ou refazer (`true`) que a chamada pediu para a sessão fazer, porque o
    /// passo é o da pilha da sessão (a luminária). A sessão o cumpre ao fim da chamada.
    pub pedido_da_sessao: Option<bool>,
    /// Caixa P99 (mm, no espaço da vista) dos blocos em quarentena: a planta desenha o contorno
    /// com a mesma caixa da vista 3D. Vazio quando a planta é montada fora da sessão.
    pub caixas_p99: BTreeMap<Id<ObjetoMalha>, [f64; 6]>,
    /// Geração das caixas P99 (sobe quando mudam as cenas importadas ou os laudos): a planta a põe na
    /// chave do cache da vista gerada, porque as caixas chegam sem subir `versao`.
    pub geracao_caixas: u64,
    /// A seleção de objetos do modelo da sessão (a mesma da vista 3D). A planta grava nela o que
    /// se clica ou se arrasta na vista gerada, e lê dela o que destacar. `None` quando a planta é
    /// montada fora da sessão (os testes de planta): aí a seleção do modelo não se guarda.
    pub selecao_do_modelo: Option<&'a mut crate::selecao::Selecao>,
}

impl<'a> Mundo<'a> {
    pub fn novo(projeto: &'a mut Projeto, historico: &'a mut Historico) -> Self {
        Mundo {
            projeto,
            historico,
            somente_leitura: false,
            versao: 0,
            aplicados: Vec::new(),
            caixas_p99: BTreeMap::new(),
            geracao_caixas: 0,
            selecao_do_modelo: None,
            topo_da_sessao: TopoDaSessao::default(),
            pedido_da_sessao: None,
        }
    }

    /// O mesmo, com o topo das pilhas da sessão (ver [`TopoDaSessao`]).
    #[must_use]
    pub fn com_topo_da_sessao(mut self, topo: TopoDaSessao) -> Self {
        self.topo_da_sessao = topo;
        self
    }

    /// O mesmo, com a seleção de objetos do modelo da sessão (ver [`Mundo::selecao_do_modelo`]).
    #[must_use]
    pub fn com_selecao_do_modelo(mut self, selecao: &'a mut crate::selecao::Selecao) -> Self {
        self.selecao_do_modelo = Some(selecao);
        self
    }

    /// O mesmo, com as caixas P99 dos blocos em quarentena (ver [`Mundo::caixas_p99`]).
    #[must_use]
    pub fn com_caixas_p99(mut self, caixas: BTreeMap<Id<ObjetoMalha>, [f64; 6]>) -> Self {
        self.caixas_p99 = caixas;
        self
    }

    /// A geração das caixas P99 com que elas foram calculadas.
    #[must_use]
    pub fn com_geracao_das_caixas(mut self, geracao: u64) -> Self {
        self.geracao_caixas = geracao;
        self
    }

    /// O mesmo, com a versão do projeto que a sessão tem.
    #[must_use]
    pub fn com_versao(mut self, versao: u64) -> Self {
        self.versao = versao;
        self
    }

    /// O mesmo, só para leitura.
    #[must_use]
    pub fn somente_leitura(mut self, so_leitura: bool) -> Self {
        self.somente_leitura = so_leitura;
        self
    }

    fn registrar(&mut self, registro: Registro) {
        if registro.e_vazio() {
            return;
        }
        self.historico.registrar(registro.clone());
        self.aplicados.push(Aplicado {
            registro,
            sentido: Sentido::Novo,
        });
    }

    /// Desfaz o último passo. Devolve o nome do passo, se havia.
    pub fn desfazer(&mut self) -> Result<Option<String>, String> {
        self.passo_do_historico(false)
    }

    /// Refaz o último passo desfeito.
    pub fn refazer(&mut self) -> Result<Option<String>, String> {
        self.passo_do_historico(true)
    }

    fn passo_do_historico(&mut self, refazer: bool) -> Result<Option<String>, String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        // O passo mais recente é o da sessão (uma luminária): a sessão o desfaz ou refaz.
        let do_topo = if refazer {
            self.topo_da_sessao.refazer.take()
        } else {
            self.topo_da_sessao.desfazer.take()
        };
        if let Some(nome) = do_topo {
            self.pedido_da_sessao = Some(refazer);
            return Ok(Some(nome));
        }
        let r = if refazer {
            self.historico.refazer(self.projeto)
        } else {
            self.historico.desfazer(self.projeto)
        };
        match r {
            Ok(Some(registro)) => {
                let nome = registro.nome.clone();
                self.aplicados.push(Aplicado {
                    registro,
                    sentido: if refazer {
                        Sentido::Refeito
                    } else {
                        Sentido::Desfeito
                    },
                });
                Ok(Some(nome))
            }
            Ok(None) => Ok(None),
            Err(e) => Err(format!(
                "Não foi possível {}: {e}",
                if refazer { "refazer" } else { "desfazer" }
            )),
        }
    }

    /// Roda `f` numa transação do projeto e registra o passo no histórico. Devolve o que `f`
    /// devolveu. `f` que falha desfaz tudo (nada entra no histórico).
    pub fn transacao<R>(
        &mut self,
        nome: &str,
        f: impl FnOnce(&mut modelo::Tx<'_>) -> Result<R, modelo::Erro>,
    ) -> Result<R, String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        match self.projeto.transacao(nome, f) {
            Ok((r, registro)) => {
                self.registrar(registro);
                Ok(r)
            }
            Err(e) => Err(e.to_string()),
        }
    }
}

/// O que um lote de comandos fez.
#[derive(Clone, Debug)]
pub struct Executado {
    /// O desenho onde caiu (o livre, criado agora se não havia).
    pub desenho: Id<Desenho2D>,
    pub ids_afetados: Vec<Id<Entidade2D>>,
    pub avisos: Vec<String>,
}

/// Roda os comandos sobre o documento. Um comando só vai direto (uma recusa deixa o documento como
/// estava, regra do `cad2d`); vários rodam sobre uma cópia e só valem se todos funcionaram.
fn aplicar_lote(
    documento: &mut Documento2D,
    comandos: &[Comando],
    ctx: &Contexto<'_>,
    memoria: &mut MemoriaDosComandos,
) -> ResultadoEdicao {
    if let [unico] = comandos {
        return aplicar(unico, documento, ctx, memoria);
    }
    let mut copia = documento.clone();
    let mut mem = memoria.clone();
    let mut total = ResultadoEdicao::default();
    for c in comandos {
        let r = aplicar(c, &mut copia, ctx, &mut mem);
        if !r.mudou {
            return r;
        }
        total.mudou = true;
        total.ids_afetados.extend(r.ids_afetados);
        total.avisos.extend(r.avisos);
        total.cotas_refeitas += r.cotas_refeitas;
    }
    *documento = copia;
    *memoria = mem;
    total
}

/// O nome do desenho livre que a planta cria quando o projeto ainda não tem um.
pub const NOME_DO_DESENHO_LIVRE: &str = "Desenho livre";

/// Onde um lote de comandos cai. Ver [`AlvoDaEdicao`](super::AlvoDaEdicao).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinoDoLote {
    /// O desenho livre do projeto: o dado, ou um novo se `None`.
    Livre(Option<Id<Desenho2D>>),
    /// A folha `folha` do desenho de uma prancha (mm de papel).
    Papel {
        desenho: Id<Desenho2D>,
        folha: usize,
    },
    /// O desenho livre da vista (criado agora se a vista ainda não tem), na escala dela.
    Vista {
        vista: Id<DefinicaoDeVista>,
        denominador: u32,
    },
}

/// Roda os comandos no desenho `desenho` (ou num desenho livre novo, se `None`) numa transação só:
/// um passo de desfazer, com o nome `nome`. `Err` traz o motivo da recusa, já em português.
pub fn executar_lote(
    mundo: &mut Mundo<'_>,
    desenho: Option<Id<Desenho2D>>,
    nome: &str,
    comandos: &[Comando],
    memoria: &mut MemoriaDosComandos,
) -> Result<Executado, String> {
    executar_lote_em(
        mundo,
        DestinoDoLote::Livre(desenho),
        nome,
        comandos,
        memoria,
    )
}

/// [`executar_lote`] para qualquer [`DestinoDoLote`]. Nas vistas, antes dos comandos o desenho
/// livre da vista é **posto na convenção da escala dela e religado ao modelo atual** (as cotas
/// ligadas vão para onde os objetos estão agora): a religação é gravada no mesmo passo de
/// desfazer do comando (pendência do 6A). Vista que não existe ou que não pode ser gerada (o alvo
/// sumiu) recusa: sem a vista, o que se desenha ficaria solto no ar.
pub fn executar_lote_em(
    mundo: &mut Mundo<'_>,
    destino: DestinoDoLote,
    nome: &str,
    comandos: &[Comando],
    memoria: &mut MemoriaDosComandos,
) -> Result<Executado, String> {
    if mundo.somente_leitura {
        return Err("O projeto está aberto somente para leitura.".to_owned());
    }
    if comandos.is_empty() {
        return Err("Não há nada a fazer.".to_owned());
    }
    let ganchos = GanchosCotas::novo();
    let mut ctx = Contexto::novo(&ganchos);
    // Para `Vista`: o desenho livre religado (se já existe) e o dono do desenho novo.
    let mut religado: Option<Documento2D> = None;
    let mut dono_novo = DonoDesenho::Projeto;
    let mut nome_novo = NOME_DO_DESENHO_LIVRE.to_owned();
    // Para `Papel`: a prancha dona do desenho, se for ela (o caderno gerado é marcado ao editar).
    let prancha_do_papel: Option<Id<Prancha>> = match &destino {
        DestinoDoLote::Papel { desenho, .. } => {
            match mundo.projeto.obter(*desenho).map(|d| &d.dono) {
                Some(DonoDesenho::Prancha { prancha }) => Some(*prancha),
                _ => None,
            }
        }
        _ => None,
    };
    let desenho: Option<Id<Desenho2D>> = match destino {
        DestinoDoLote::Livre(d) => {
            let desenho = d.and_then(|id| mundo.projeto.desenhos().obter(id));
            ctx = match desenho {
                // Sem desenho ainda, ou o desenho livre do projeto: a cota à mão sai em `AX-COTA-LIVRE`.
                None => ctx.no_desenho_livre(),
                Some(dd) if desenho_livre_do_projeto(dd) => ctx.no_desenho_livre(),
                // Vista de corte escolhida no seletor: o `AX-COTA` da escala dela, como a vista mostra.
                Some(dd) if dd.origem == modelo::OrigemDesenho::VistaDeCorte => {
                    match escala_da_vista_de_corte(&dd.documento) {
                        Some(escala) => ctx.na_escala_da_vista(escala),
                        None => ctx,
                    }
                }
                Some(_) => ctx,
            };
            d
        }
        DestinoDoLote::Papel { desenho, folha } => {
            ctx = ctx.na_folha(folha);
            Some(desenho)
        }
        DestinoDoLote::Vista { vista, denominador } => {
            ctx = ctx.na_escala_da_vista(denominador);
            let definicao = mundo
                .projeto
                .obter(vista)
                .ok_or_else(|| "A vista não existe mais.".to_owned())?;
            nome_novo = definicao.nome.clone();
            dono_novo = DonoDesenho::Vista { vista };
            let (estado, docs) = estado_e_documentos_da_vista(
                mundo.projeto,
                vista,
                cad2d::vistas::LimitesDaVista::default(),
            );
            if let EstadoDaVista::Indisponivel(motivo) = estado {
                return Err(recusa_vista_indisponivel(&nome_novo, &motivo));
            }
            let existente = mundo
                .projeto
                .vista()
                .desenho_da_vista(vista)
                .map(|(id, _)| id);
            religado = docs.livre;
            existente
        }
    };
    match desenho {
        Some(id) => {
            // A partida é o desenho religado às posições atuais do projeto (o religado da vista, ou o do
            // desenho livre do projeto), ou o gravado. Os comandos rodam nela ANTES da transação: se nada
            // muda, nada é gravado (nem a religação).
            let (partida, de_planta) = partida_da_edicao(mundo.projeto, id, &destino, religado)?;
            let mut copia = partida;
            let mut mem = memoria.clone();
            let resultado = aplicar_lote(&mut copia, comandos, &ctx, &mut mem);
            if !resultado.mudou {
                return Err(texto_da_recusa(&resultado));
            }
            if de_planta {
                // A cota ligada que a pessoa moveu fica solta (ver `soltar_cotas_arrastadas`).
                cad2d::vistas::soltar_cotas_arrastadas(mundo.projeto, &mut copia);
            }
            let prancha = prancha_do_papel;
            mundo.transacao(nome, |tx| {
                tx.alterar(id, |d: &mut Desenho2D| {
                    d.documento = copia;
                })?;
                // Desenho feito direto na folha de uma prancha do caderno gerado: a prancha
                // passa a editada na mesma transação, para a próxima geração não a substituir.
                if let Some(prancha) = prancha {
                    cad2d::caderno::marcar_editada_na_transacao(tx, prancha)?;
                }
                Ok(())
            })?;
            *memoria = mem;
            Ok(Executado {
                desenho: id,
                ids_afetados: resultado.ids_afetados,
                avisos: resultado.avisos,
            })
        }
        None => {
            // Não há desenho: roda sobre um documento vazio e, só se funcionou, o insere no
            // projeto na mesma transação (um passo de desfazer que também desfaz a criação).
            let mut documento = Documento2D::novo();
            if let DestinoDoLote::Vista { denominador, .. } = destino {
                cad2d::vistas::preparar_desenho_da_vista(&mut documento, denominador);
            }
            let mut mem = memoria.clone();
            let resultado = aplicar_lote(&mut documento, comandos, &ctx, &mut mem);
            if !resultado.mudou {
                return Err(texto_da_recusa(&resultado));
            }
            let id = mundo.transacao(nome, |tx| {
                Ok(tx.inserir(Desenho2D {
                    dono: dono_novo,
                    nome: nome_novo,
                    documento,
                    origem: modelo::OrigemDesenho::Livre,
                }))
            })?;
            *memoria = mem;
            Ok(Executado {
                desenho: id,
                ids_afetados: resultado.ids_afetados,
                avisos: resultado.avisos,
            })
        }
    }
}

/// O documento de partida de uma edição de desenho gravado, e se é desenho de planta (onde a cota
/// ligada a objeto se solta quando a pessoa a move). No destino vista, o `religado` da vista; no
/// livre do projeto, o religado às posições atuais; senão, o gravado.
fn partida_da_edicao(
    projeto: &Projeto,
    id: Id<Desenho2D>,
    destino: &DestinoDoLote,
    religado_da_vista: Option<Documento2D>,
) -> Result<(Documento2D, bool), String> {
    let d = projeto
        .desenhos()
        .obter(id)
        .ok_or_else(|| "O desenho não existe mais.".to_owned())?;
    let partida = match destino {
        DestinoDoLote::Vista { .. } => religado_da_vista.unwrap_or_else(|| d.documento.clone()),
        DestinoDoLote::Livre(_) if desenho_livre_do_projeto(d) => {
            cad2d::vistas::desenho_livre_religado(projeto, &d.documento)
                .unwrap_or_else(|| d.documento.clone())
        }
        _ => d.documento.clone(),
    };
    Ok((partida, e_desenho_de_planta(projeto, d)))
}

/// A escala de uma vista de corte: o DIMSCALE do `AX-COTA` do documento, arredondado. `None` se não há o
/// estilo ou o número não serve (não finito, ou menor que 1): a cota sai no `Standard`, como antes.
fn escala_da_vista_de_corte(doc: &Documento2D) -> Option<u32> {
    let dimscale = doc
        .estilo_cota(cad2d::vistas::ESTILO_DE_COTA)?
        .numero(40, f64::NAN);
    (dimscale.is_finite() && dimscale >= 1.0).then(|| dimscale.round() as u32)
}

/// O desenho livre do projeto (dono projeto e origem livre), o que a planta edita.
fn desenho_livre_do_projeto(d: &Desenho2D) -> bool {
    matches!(d.dono, DonoDesenho::Projeto) && d.origem == modelo::OrigemDesenho::Livre
}

/// O desenho é de planta: o livre do projeto, ou o de uma vista de planta (não o de corte, o de
/// elevação nem o de papel).
pub(super) fn e_desenho_de_planta(projeto: &Projeto, d: &Desenho2D) -> bool {
    match &d.dono {
        DonoDesenho::Projeto => d.origem == modelo::OrigemDesenho::Livre,
        DonoDesenho::Vista { vista } => projeto.obter(*vista).is_some_and(|v| {
            matches!(
                v.tipo,
                modelo::TipoDaVista::Planta { .. } | modelo::TipoDaVista::PlantaDoCaderno { .. }
            )
        }),
        _ => false,
    }
}

fn texto_da_recusa(r: &ResultadoEdicao) -> String {
    let m = r.mensagem();
    if m.is_empty() {
        "Não foi possível fazer isso.".to_owned()
    } else {
        m
    }
}
