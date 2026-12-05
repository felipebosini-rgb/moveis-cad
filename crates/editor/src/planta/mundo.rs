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

use cad2d::GanchosCotas;
use cad2d::comandos::{Comando, Contexto, MemoriaDosComandos, aplicar};
use cad2d::edicao::ResultadoEdicao;
use modelo::{Desenho2D, Documento2D, DonoDesenho, Entidade2D, Historico, Id, Projeto, Registro};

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
    pub aplicados: Vec<Registro>,
}

impl<'a> Mundo<'a> {
    pub fn novo(projeto: &'a mut Projeto, historico: &'a mut Historico) -> Self {
        Mundo {
            projeto,
            historico,
            somente_leitura: false,
            versao: 0,
            aplicados: Vec::new(),
        }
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
        self.aplicados.push(registro);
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
        let r = if refazer {
            self.historico.refazer(self.projeto)
        } else {
            self.historico.desfazer(self.projeto)
        };
        match r {
            Ok(Some(registro)) => {
                let nome = registro.nome.clone();
                self.aplicados.push(registro);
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

/// Roda os comandos no desenho `desenho` (ou num desenho livre novo, se `None`) numa transação só:
/// um passo de desfazer, com o nome `nome`. `Err` traz o motivo da recusa, já em português.
pub fn executar_lote(
    mundo: &mut Mundo<'_>,
    desenho: Option<Id<Desenho2D>>,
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
    let ctx = Contexto::novo(&ganchos);
    match desenho {
        Some(id) => {
            let mut mem = memoria.clone();
            let resultado = mundo.transacao(nome, |tx| {
                tx.alterar(id, |d: &mut Desenho2D| {
                    aplicar_lote(&mut d.documento, comandos, &ctx, &mut mem)
                })
            })?;
            if !resultado.mudou {
                return Err(texto_da_recusa(&resultado));
            }
            *memoria = mem;
            Ok(Executado {
                desenho: id,
                ids_afetados: resultado.ids_afetados,
                avisos: resultado.avisos,
            })
        }
        None => {
            // Não há desenho livre: roda sobre um documento vazio e, só se funcionou, o insere no
            // projeto na mesma transação (um passo de desfazer que também desfaz a criação).
            let mut documento = Documento2D::novo();
            let mut mem = memoria.clone();
            let resultado = aplicar_lote(&mut documento, comandos, &ctx, &mut mem);
            if !resultado.mudou {
                return Err(texto_da_recusa(&resultado));
            }
            let id = mundo.transacao(nome, |tx| {
                Ok(tx.inserir(Desenho2D {
                    dono: DonoDesenho::Projeto,
                    nome: NOME_DO_DESENHO_LIVRE.to_owned(),
                    documento,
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

fn texto_da_recusa(r: &ResultadoEdicao) -> String {
    let m = r.mensagem();
    if m.is_empty() {
        "Não foi possível fazer isso.".to_owned()
    } else {
        m
    }
}
