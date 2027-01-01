//! Transação: o único caminho para alterar o projeto.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::ambiente::{Ambiente, Parede};
use crate::apresentacao::{Desenho2D, DonoDesenho, Etiqueta};
use crate::aviso::RefObjeto;
use crate::catalogo::ItemFerragem;
use crate::chapa::Chapa;
use crate::construcao::{
    ApoioDoPonto, Comodo, FamiliaDoPonto, MAX_ABERTURAS_POR_LAJE, Ponto, TipoDePonto,
    podem_ser_ligados,
};
use crate::desenho2d::Documento2D;
use crate::diferenca::{AlteracaoDesenho, AlteracaoModeloLivre};
use crate::erro::Erro;
use crate::geometria::{MAX_PONTOS_CONTORNO, PontoPlanta};
use crate::id::Id;
use crate::livre::ObjetoLivre;
use crate::movel::{FerragemAplicada, Movel};
use crate::objeto::{Alteracao, IdQualquer, NomeTabela, Objeto};
use crate::prancha::Prancha;
use crate::projeto::{Meta, Projeto, VistaProjeto};
use crate::registro::{ChaveObjeto, Entrada, Registro, chave_de};
use crate::usinagem::OrigemUsinagem;
use crate::validacao::{self, DesenhoTocado, ModeloLivreTocado};
use crate::vista::DefinicaoDeVista;

impl Projeto {
    /// Executa `f` como uma transação.
    ///
    /// Dentro do fecho, o [`Tx`] lê o estado atual e insere, altera e remove objetos de
    /// qualquer tabela. Ao final o projeto é validado. Se o fecho devolver erro ou a
    /// validação falhar, **o projeto volta exatamente ao estado anterior** e o erro é
    /// devolvido. Em caso de sucesso devolve o resultado do fecho e o [`Registro`] com uma
    /// entrada por objeto alterado (primeiro "antes", último "depois"); objeto tocado que
    /// terminou igual não entra no registro.
    ///
    /// **Desenho 2D (etapa 4A).** O registro de um desenho que continua existindo guarda só a
    /// diferença ([`AlteracaoDesenho`](crate::AlteracaoDesenho)), e a validação confere por
    /// inteiro só os desenhos **inseridos**; nos alterados confere o que mudou (as entidades
    /// inseridas e alteradas, as tabelas e os campos tocados, mais as invariantes baratas) e
    /// nos desenhos que a transação não tocou, só o dono. As demais tabelas continuam sendo
    /// validadas por inteiro. A validação completa é [`Projeto::validar`] (e a de abrir o
    /// arquivo); um teste diferencial garante que a incremental nunca aceita o que a completa
    /// recusa.
    ///
    /// **Pânico.** Se o fecho (ou um fecho passado a [`Tx::alterar`]) entrar em pânico, o
    /// projeto também volta ao estado anterior antes de o pânico seguir adiante: a reversão
    /// fica no `Drop` do [`Tx`], que desfaz tudo sempre que a transação não chega a concluir.
    pub fn transacao<R>(
        &mut self,
        nome: &str,
        f: impl FnOnce(&mut Tx<'_>) -> Result<R, Erro>,
    ) -> Result<(R, Registro), Erro> {
        self.transacao_com(nome, true, f)
    }

    /// A transação de [`Projeto::transacao`]; `numerar` liga a numeração fixa do fim. Reaplicar
    /// um registro ([`Projeto::aplicar`]: desfazer, refazer, recuperação) **não** numera: o
    /// registro já traz os números e os contadores, e o "antes" do passo seguinte precisa
    /// conferir com o que o passo anterior deixou.
    ///
    /// A regra que apaga a conferência vencida (troca de regra com a mesma marca) roda só na
    /// mudança da pessoa, junto com a numeração. Reaplicar não a roda: o registro já traz a
    /// conferência como ficou, inclusive apagada. Se a regra rodasse de novo, desfazer um passo com
    /// a mesma marca apagaria a conferência que ele tinha, e refazer falharia.
    pub(crate) fn transacao_com<R>(
        &mut self,
        nome: &str,
        numerar: bool,
        f: impl FnOnce(&mut Tx<'_>) -> Result<R, Erro>,
    ) -> Result<(R, Registro), Erro> {
        let mut tx = Tx {
            projeto: self,
            diario: Vec::new(),
            tocados: HashSet::new(),
            diferencas: HashMap::new(),
            diferencas_livres: HashMap::new(),
            concluida: false,
        };
        let r = f(&mut tx)?;
        if numerar {
            tx.acertar_ponte()?;
            tx.apagar_conferencias_vencidas();
            tx.numerar_tocados();
        }
        tx.calcular_diferencas();
        if numerar {
            // T2: a regra de criação e edição vale só para a mudança do usuário. Desfazer, refazer
            // e recuperação reaplicam um passo que já foi aceito (inclusive o "antes" de uma
            // cobertura antiga), então não passam por aqui.
            tx.validar_coberturas_do_usuario()?;
            tx.validar_vaos_da_laje_do_usuario()?;
            tx.validar_paredes_do_usuario()?;
            tx.validar_referencias_do_usuario()?;
        }
        tx.validar(numerar)?;
        Ok((r, tx.concluir(nome)))
        // Em qualquer `?` acima (e em pânico) o `Drop` do `Tx` reverte.
    }
}

mod ponte;

/// Comprimento (em mm) até o qual uma parede conta como de comprimento zero na edição do usuário:
/// só a erro de arredondamento de ponto flutuante.
const COMPRIMENTO_MINIMO_DA_PAREDE_MM: f64 = 1e-6;

/// Chapa tocada na transação e, se já existia, o móvel e o número que tinha antes.
type ChapaAntes = (Id<Chapa>, Option<(Id<Movel>, u32)>);

/// Acesso de escrita ao projeto durante uma transação. Ver [`Projeto::transacao`].
///
/// As operações são genéricas pelo tipo do objeto: `tx.inserir(chapa)`,
/// `tx.alterar(id_movel, |m| m.nome = ...)`, `tx.remover(id_parede)`. A leitura é pela
/// [`VistaProjeto`] de [`Tx::projeto`], que não vira um `Projeto` (no meio da transação o
/// projeto pode estar inválido).
///
/// Se o `Tx` for descartado sem concluir (erro, validação recusada, pânico), o `Drop` devolve
/// cada objeto tocado ao estado anterior.
pub struct Tx<'p> {
    projeto: &'p mut Projeto,
    /// Uma alteração por objeto tocado, com o "antes" da primeira vez.
    diario: Vec<Alteracao>,
    tocados: HashSet<ChaveObjeto>,
    /// Desenhos tocados por `alterar`/`substituir` (com o desenho inteiro em `diario`): a
    /// diferença para o estado atual, calculada ao fim, que vira o registro e orienta a
    /// validação.
    diferencas: HashMap<Id<Desenho2D>, AlteracaoDesenho>,
    /// Modelos livres tocados por `alterar`/`substituir` (com o objeto inteiro em `diario`): a
    /// diferença para o estado atual, calculada ao fim (ver `diferencas`).
    diferencas_livres: HashMap<Id<ObjetoLivre>, AlteracaoModeloLivre>,
    /// A transação foi validada e o registro montado: o `Drop` não reverte.
    concluida: bool,
}

impl Drop for Tx<'_> {
    fn drop(&mut self) {
        if !self.concluida {
            self.reverter();
        }
    }
}

impl Tx<'_> {
    /// Vista só de leitura do projeto no estado atual (com as mudanças já feitas nesta
    /// transação). Não se converte em [`Projeto`]: um projeto possivelmente inválido não
    /// escapa da transação.
    ///
    /// ```compile_fail,E0308
    /// let mut p = modelo::Projeto::novo("x");
    /// let _ = p.transacao("copiar", |tx| {
    ///     let copia: modelo::Projeto = tx.projeto().clone();
    ///     Ok(copia)
    /// });
    /// ```
    pub fn projeto(&self) -> VistaProjeto<'_> {
        VistaProjeto::de(&self.projeto.dados)
    }

    /// Um objeto no estado atual.
    pub fn obter<T: Objeto>(&self, id: Id<T>) -> Option<&T> {
        self.projeto.obter(id)
    }

    /// Insere com um identificador novo e devolve o identificador.
    pub fn inserir<T: Objeto>(&mut self, valor: T) -> Id<T> {
        let mut id = Id::novo();
        // Colisão de UUID v4 é praticamente impossível; ainda assim nunca sobrescreve.
        while self.projeto.obter(id).is_some() {
            id = Id::novo();
        }
        self.definir(id, Some(valor));
        id
    }

    /// O Id da etiqueta de nome `nome`: a primeira que o projeto já tem com esse nome (com a cor e a
    /// visibilidade que tiver) ou uma nova, oculta, da `cor` dada. É como as marcas do programa entram.
    pub fn etiqueta_de_nome(&mut self, nome: &str, cor: [u8; 3]) -> Id<Etiqueta> {
        let existente = self
            .projeto
            .etiquetas()
            .iter()
            .find(|(_, e)| e.nome == nome)
            .map(|(id, _)| id);
        existente.unwrap_or_else(|| {
            self.inserir(Etiqueta {
                nome: nome.to_owned(),
                cor,
                visivel: false,
            })
        })
    }

    /// Insere um móvel e dá a ele o próximo número fixo do projeto
    /// ([`Meta::proximo_numero_movel`], que só cresce): o número nunca é reaproveitado. Um
    /// móvel que já traz número (diferente de zero) é inserido como está.
    pub fn inserir_movel(&mut self, mut movel: Movel) -> Id<Movel> {
        if movel.numero == 0 {
            movel.numero = self.tirar_numero_de_movel();
        }
        self.inserir(movel)
    }

    /// Dá número fixo aos móveis que ainda não têm (`numero == 0`: arquivo antigo ou móvel
    /// inserido por [`Tx::inserir`]), na ordem do ambiente, do nome do móvel e do
    /// identificador, para o resultado ser o mesmo em qualquer máquina. Devolve quantos
    /// numerou. Quem já tem número não muda.
    pub fn numerar_moveis_sem_numero(&mut self) -> usize {
        let mut sem_numero: Vec<(u32, Id<Ambiente>, String, Id<Movel>)> = self
            .projeto
            .moveis()
            .iter()
            .filter(|(_, m)| m.numero == 0)
            .map(|(id, m)| {
                let ordem = self.projeto.obter(m.ambiente).map_or(u32::MAX, |a| a.ordem);
                (ordem, m.ambiente, m.nome.clone(), id)
            })
            .collect();
        sem_numero.sort();
        let total = sem_numero.len();
        for (_, _, _, id) in sem_numero {
            let numero = self.tirar_numero_de_movel();
            // O móvel existe (acabou de ser lido da tabela).
            let _ = self.alterar(id, |m| m.numero = numero);
        }
        total
    }

    /// Dá número fixo a tudo que ainda não tem, no projeto inteiro: móveis (ver
    /// [`Tx::numerar_moveis_sem_numero`]), ambientes (`Ambiente::codigo`) e chapas
    /// (`Chapa::numero`). Serve para o arquivo de antes da numeração fixa. A ordem é a mesma
    /// em qualquer máquina: ambientes por `ordem` e identificador; as chapas de cada móvel pela
    /// chave estável (as sem chave, manuais, depois), que é a ordem em que a fábrica já as
    /// numerava por posição. Devolve quantos objetos numerou. Quem já tem número não muda.
    pub fn numerar_pendentes(&mut self) -> usize {
        let moveis = self.numerar_moveis_sem_numero();
        let mut ambientes: Vec<(u32, Id<Ambiente>)> = self
            .projeto
            .ambientes()
            .iter()
            .filter(|(_, a)| a.codigo == 0)
            .map(|(id, a)| (a.ordem, id))
            .collect();
        ambientes.sort();
        let ambientes = ambientes.into_iter().map(|(_, id)| id).collect();
        let mut chapas: Vec<Id<Chapa>> = self
            .projeto
            .chapas()
            .iter()
            .filter(|(_, c)| c.numero == 0)
            .map(|(id, _)| id)
            .collect();
        chapas.sort();
        moveis + self.numerar_ambientes(ambientes) + self.numerar_chapas(chapas)
    }

    /// Dá código aos ambientes sem código da lista, na ordem da lista (sem repetir).
    fn numerar_ambientes(&mut self, mut ids: Vec<Id<Ambiente>>) -> usize {
        let mut vistos = HashSet::new();
        ids.retain(|id| {
            self.projeto.obter(*id).is_some_and(|a| a.codigo == 0) && vistos.insert(*id)
        });
        for id in &ids {
            let codigo = self.alterar_meta(|meta| {
                let codigo = meta.proximo_codigo_ambiente.max(1);
                meta.proximo_codigo_ambiente = codigo.saturating_add(1);
                codigo
            });
            // O ambiente existe (acabou de ser lido).
            let _ = self.alterar(*id, |a| a.codigo = codigo);
        }
        ids.len()
    }

    /// Dá número às chapas sem número da lista, móvel a móvel, com o contador
    /// `proximo_numero_peca` do móvel: primeiro as geradas, pela chave estável; depois as
    /// manuais, na ordem da lista (sem repetir).
    fn numerar_chapas(&mut self, mut ids: Vec<Id<Chapa>>) -> usize {
        let mut vistos = HashSet::new();
        ids.retain(|id| {
            self.projeto.obter(*id).is_some_and(|c| c.numero == 0) && vistos.insert(*id)
        });
        let mut por_movel: BTreeMap<Id<Movel>, Vec<Id<Chapa>>> = BTreeMap::new();
        for id in &ids {
            if let Some(c) = self.projeto.obter(*id) {
                por_movel.entry(c.movel).or_default().push(*id);
            }
        }
        for (movel, mut chapas) in por_movel {
            // Ordenação estável: as manuais (sem chave) ficam na ordem da lista.
            chapas.sort_by_key(|id| {
                let c = self.projeto.obter(*id);
                (
                    c.is_none_or(|c| c.chave().is_none()),
                    c.and_then(|c| c.chave().cloned()),
                )
            });
            for id in chapas {
                // O móvel existe: a referência é validada no fim da transação, e uma chapa
                // sem móvel fica sem número (a validação a recusa).
                let Some(numero) = self
                    .alterar(movel, |m| {
                        let numero = m.proximo_numero_peca.max(1);
                        m.proximo_numero_peca = numero.saturating_add(1);
                        numero
                    })
                    .ok()
                else {
                    continue;
                };
                let _ = self.alterar(id, |c| c.numero = numero);
            }
        }
        ids.len()
    }

    /// Fim da transação: dá número aos ambientes e às chapas que nasceram nela. Só mexe nos
    /// objetos tocados.
    ///
    /// - Objeto trocado (por [`Tx::substituir`]) que volta com número `0` mantém o que tinha.
    /// - Chapa que passou para outro móvel é renumerada no móvel novo (o número é do móvel).
    /// - Objeto **novo** que traz número (a cópia de uma chapa, por exemplo) é renumerado: o
    ///   número vem sempre do contador, nunca se copia nem se escolhe, e por isso nunca
    ///   reaproveita o de um objeto removido.
    fn numerar_tocados(&mut self) {
        let mut ambientes: Vec<Id<Ambiente>> = Vec::new();
        let mut chapas: Vec<Id<Chapa>> = Vec::new();
        let mut ambientes_antes: Vec<(Id<Ambiente>, Option<u32>)> = Vec::new();
        let mut chapas_antes: Vec<ChapaAntes> = Vec::new();
        for a in &self.diario {
            match a {
                Alteracao::Ambientes(e) => {
                    ambientes.push(e.id);
                    ambientes_antes.push((e.id, e.antes.as_ref().map(|a| a.codigo)));
                }
                Alteracao::Chapas(e) => {
                    chapas.push(e.id);
                    chapas_antes.push((e.id, e.antes.as_ref().map(|c| (c.movel, c.numero))));
                }
                _ => {}
            }
        }
        ambientes_antes.sort();
        chapas_antes.sort();
        for (id, antes) in ambientes_antes {
            let Some(atual) = self.projeto.obter(id).map(|a| a.codigo) else {
                continue;
            };
            let novo = match antes {
                Some(anterior) if atual == 0 => anterior,
                None if atual != 0 => 0,
                _ => atual,
            };
            if novo != atual {
                let _ = self.alterar(id, |a| a.codigo = novo);
            }
        }
        for (id, antes) in chapas_antes {
            let Some((movel, atual)) = self.projeto.obter(id).map(|c| (c.movel, c.numero)) else {
                continue;
            };
            let novo = match antes {
                // Passou para outro móvel: o número era do móvel de antes.
                Some((movel_antes, _)) if movel_antes != movel => 0,
                Some((_, anterior)) if atual == 0 => anterior,
                None if atual != 0 => 0,
                _ => atual,
            };
            if novo != atual {
                let _ = self.alterar(id, |c| c.numero = novo);
            }
        }
        self.numerar_ambientes(ambientes);
        self.numerar_chapas(chapas);
    }

    /// Tira o próximo número de móvel do contador do projeto.
    fn tirar_numero_de_movel(&mut self) -> u32 {
        self.alterar_meta(|meta| {
            let numero = meta.proximo_numero_movel.max(1);
            meta.proximo_numero_movel = numero.saturating_add(1);
            numero
        })
    }

    /// Cria uma laje. Recusa espessura fora de 80 a 400 mm (`Erro::ForaDaFaixa`), que é a faixa do
    /// briefing D4; a validação geral do projeto não repete essa regra.
    pub fn inserir_laje(
        &mut self,
        laje: crate::construcao::Laje,
    ) -> Result<Id<crate::construcao::Laje>, Erro> {
        let id = Id::novo();
        if !laje.espessura_na_faixa() {
            return Err(Erro::ForaDaFaixa {
                objeto: IdQualquer::de(id),
                campo: "espessura".to_owned(),
                minimo: crate::construcao::ESPESSURA_LAJE_MIN_MM,
                maximo: crate::construcao::ESPESSURA_LAJE_MAX_MM,
            });
        }
        self.inserir_com_id(id, laje)?;
        Ok(id)
    }

    /// Insere com um identificador escolhido (geração determinística, testes, colar).
    pub fn inserir_com_id<T: Objeto>(&mut self, id: Id<T>, valor: T) -> Result<(), Erro> {
        if self.projeto.obter(id).is_some() {
            return Err(Erro::IdRepetido {
                objeto: IdQualquer::de(id),
            });
        }
        self.definir(id, Some(valor));
        Ok(())
    }

    /// Troca o objeto inteiro e devolve o valor anterior.
    pub fn substituir<T: Objeto>(&mut self, id: Id<T>, valor: T) -> Result<T, Erro> {
        let anterior = self.existente(id)?.clone();
        self.definir(id, Some(valor));
        Ok(anterior)
    }

    /// Altera o objeto no lugar.
    pub fn alterar<T: Objeto, R>(
        &mut self,
        id: Id<T>,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R, Erro> {
        self.existente(id)?;
        self.tocar(id);
        match T::tabela_mut(&mut self.projeto.dados).obter_mut(id) {
            Some(valor) => Ok(f(valor)),
            // Conferido em `existente` logo acima.
            None => Err(Erro::ObjetoInexistente {
                objeto: IdQualquer::de(id),
            }),
        }
    }

    /// Remove e devolve o objeto. Se ele ainda for usado por outro ao final da transação, a
    /// transação inteira é recusada com [`Erro::ObjetoReferenciado`].
    pub fn remover<T: Objeto>(&mut self, id: Id<T>) -> Result<T, Erro> {
        let valor = self.existente(id)?.clone();
        self.definir(id, None);
        Ok(valor)
    }

    /// Altera os dados gerais do projeto.
    pub fn alterar_meta<R>(&mut self, f: impl FnOnce(&mut Meta) -> R) -> R {
        let chave = (crate::objeto::NomeTabela::Meta, uuid::Uuid::nil());
        if self.tocados.insert(chave) {
            let meta = Box::new(self.projeto.dados.meta.clone());
            self.diario.push(Alteracao::Meta {
                antes: meta.clone(),
                depois: meta,
            });
        }
        f(&mut self.projeto.dados.meta)
    }

    /// Remove o móvel com as suas chapas e ferragens, e o que depende delas (ver
    /// [`Tx::remover_chapa_em_cascata`]): as ferragens de outros móveis que unem chapas
    /// deste, as usinagens dessas ferragens nas chapas que ficam e os avisos aceitos que
    /// citam algum objeto removido.
    pub fn remover_movel_em_cascata(&mut self, movel: Id<Movel>) -> Result<(), Erro> {
        self.existente(movel)?;
        let chapas = self
            .projeto
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .collect();
        let ferragens = self
            .projeto
            .ferragens_do_movel(movel)
            .map(|(id, _)| id)
            .collect();
        self.remover_conjunto(chapas, ferragens, Some(movel))
    }

    /// Remove a chapa e o que depende dela: as ferragens que a unem (de qualquer móvel; uma
    /// ferragem que perde uma das suas chapas não serve mais e sai inteira), as usinagens
    /// dessas ferragens nas outras chapas e os avisos aceitos que citam a chapa ou uma
    /// ferragem removida.
    pub fn remover_chapa_em_cascata(&mut self, chapa: Id<Chapa>) -> Result<(), Erro> {
        self.existente(chapa)?;
        self.remover_conjunto([chapa].into(), BTreeSet::new(), None)
    }

    /// Remove a ferragem, as usinagens que ela criou em qualquer chapa e os avisos aceitos
    /// que a citam.
    pub fn remover_ferragem_em_cascata(
        &mut self,
        ferragem: Id<FerragemAplicada>,
    ) -> Result<(), Erro> {
        self.existente(ferragem)?;
        self.remover_conjunto(BTreeSet::new(), [ferragem].into(), None)
    }

    /// Núcleo das remoções em cascata: remove as `chapas`, as `ferragens` (mais as que unem
    /// alguma das chapas), o `movel`, as usinagens das ferragens removidas nas chapas que
    /// ficam e os avisos aceitos que citam algum objeto removido.
    fn remover_conjunto(
        &mut self,
        chapas: BTreeSet<Id<Chapa>>,
        mut ferragens: BTreeSet<Id<FerragemAplicada>>,
        movel: Option<Id<Movel>>,
    ) -> Result<(), Erro> {
        ferragens.extend(
            self.projeto
                .ferragens()
                .iter()
                .filter(|(_, f)| f.chapas.iter().any(|c| chapas.contains(c)))
                .map(|(id, _)| id),
        );

        // Usinagens das ferragens removidas que ficaram em chapas que continuam.
        let afetadas: Vec<Id<Chapa>> = self
            .projeto
            .chapas()
            .iter()
            .filter(|(id, c)| {
                !chapas.contains(id)
                    && c.usinagens
                        .iter()
                        .any(|u| de_ferragem_removida(u.origem(), &ferragens))
            })
            .map(|(id, _)| id)
            .collect();
        for id in afetadas {
            self.alterar(id, |c| {
                c.usinagens
                    .retain(|u| !de_ferragem_removida(u.origem(), &ferragens));
            })?;
        }

        let avisos: Vec<_> = self
            .projeto
            .avisos_aceitos()
            .iter()
            .filter(|(_, a)| {
                a.objetos.iter().any(|o| match o {
                    RefObjeto::Movel(id) => Some(*id) == movel,
                    RefObjeto::Chapa(id) => chapas.contains(id),
                    RefObjeto::Ferragem(id) => ferragens.contains(id),
                })
            })
            .map(|(id, _)| id)
            .collect();
        for id in avisos {
            self.remover(id)?;
        }
        for id in ferragens {
            self.remover(id)?;
        }
        for id in chapas {
            self.remover(id)?;
        }
        if let Some(movel) = movel {
            self.remover(movel)?;
        }
        Ok(())
    }

    /// Remove o ponto e, antes dele, os eletrodutos de todos os estados que citam o ponto.
    pub fn remover_ponto_em_cascata(&mut self, ponto: Id<Ponto>) -> Result<(), Erro> {
        self.existente(ponto)?;
        let eletrodutos = ids_onde(self.projeto.eletrodutos().iter(), |e| {
            e.a == ponto || e.b == ponto
        });
        for id in eletrodutos {
            self.remover(id)?;
        }
        self.remover(ponto)?;
        Ok(())
    }

    /// Troca o tipo do ponto num passo só. Tipo de luz (LT, LP, AR) fica com a primeira letra de
    /// comando; tipo que não é luz nem interruptor (S, S3) perde as letras; tipo hidráulico perde a
    /// potência. Saem os eletrodutos do ponto que o tipo novo não pode ligar. Mesmo tipo não mexe
    /// em nada.
    pub fn trocar_tipo_do_ponto(
        &mut self,
        ponto: Id<Ponto>,
        tipo: TipoDePonto,
    ) -> Result<(), Erro> {
        if self.existente(ponto)?.tipo == tipo {
            return Ok(());
        }
        self.alterar(ponto, |p| {
            p.tipo = tipo;
            let luz = matches!(
                tipo,
                TipoDePonto::LuzDeTeto | TipoDePonto::LuzDeParede | TipoDePonto::Arandela
            );
            let interruptor = matches!(
                tipo,
                TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
            );
            if luz {
                p.comandos.truncate(1);
            } else if !interruptor {
                p.comandos.clear();
            }
            if tipo.familia() == FamiliaDoPonto::Hidraulica {
                p.potencia_w = None;
            }
        })?;
        let sair = ids_onde(self.projeto.eletrodutos().iter(), |e| {
            let outro = if e.a == ponto { e.b } else { e.a };
            (e.a == ponto || e.b == ponto)
                && self
                    .projeto
                    .pontos()
                    .obter(outro)
                    .is_none_or(|o| !podem_ser_ligados(tipo, o.tipo))
        });
        for id in sair {
            self.remover(id)?;
        }
        Ok(())
    }

    /// Remove uma parede junto com suas aberturas e pontos apoiados nela, e solta qualquer móvel
    /// encostado nela.
    pub fn remover_parede_em_cascata(&mut self, parede: Id<Parede>) -> Result<(), Erro> {
        self.existente(parede)?;
        let aberturas = ids_onde(self.projeto.aberturas().iter(), |a| a.parede == parede);
        for id in aberturas {
            self.remover(id)?;
        }
        let pontos = ids_onde(
            self.projeto.pontos().iter(),
            |pt| matches!(pt.apoio, ApoioDoPonto::Parede { parede: p, .. } if p == parede),
        );
        for id in pontos {
            self.remover_ponto_em_cascata(id)?;
        }
        let moveis = ids_onde(self.projeto.moveis().iter(), |m| {
            m.encostado_em == Some(parede)
        });
        for id in moveis {
            self.alterar(id, |m| m.encostado_em = None)?;
        }
        self.remover(parede)?;
        Ok(())
    }

    /// Remove um cômodo junto com seus pisos, forros e pontos apoiados no forro ou piso dele.
    pub fn remover_comodo_em_cascata(&mut self, comodo: Id<Comodo>) -> Result<(), Erro> {
        self.existente(comodo)?;
        let pisos = ids_onde(self.projeto.pisos().iter(), |p| p.comodo == comodo);
        for id in pisos {
            self.remover(id)?;
        }
        let forros = ids_onde(self.projeto.forros().iter(), |f| f.comodo == comodo);
        for id in forros {
            self.remover(id)?;
        }
        let pontos = ids_onde(self.projeto.pontos().iter(), |pt| {
            matches!(
                pt.apoio,
                ApoioDoPonto::Forro { comodo: c, .. } | ApoioDoPonto::Piso { comodo: c, .. }
                if c == comodo
            )
        });
        for id in pontos {
            self.remover_ponto_em_cascata(id)?;
        }
        self.remover(comodo)?;
        Ok(())
    }

    /// Remove o ambiente com tudo o que é dele: móveis (em cascata), paredes e as aberturas
    /// delas, objetos de malha e desenhos 2D do ambiente. As cenas que mostravam o ambiente
    /// passam a mostrar o projeto inteiro (`ambiente = None`) e os cômodos que apontavam
    /// para ele ficam sem ambiente, em vez de serem apagados.
    pub fn remover_ambiente_em_cascata(&mut self, ambiente: Id<Ambiente>) -> Result<(), Erro> {
        self.existente(ambiente)?;
        let moveis: Vec<Id<Movel>> =
            ids_onde(self.projeto.moveis().iter(), |m| m.ambiente == ambiente);
        for id in moveis {
            self.remover_movel_em_cascata(id)?;
        }
        let paredes: BTreeSet<Id<Parede>> = self
            .projeto
            .paredes()
            .iter()
            .filter(|(_, p)| p.ambiente == ambiente)
            .map(|(id, _)| id)
            .collect();
        let aberturas = ids_onde(self.projeto.aberturas().iter(), |a| {
            paredes.contains(&a.parede)
        });
        for id in aberturas {
            self.remover(id)?;
        }
        let pontos_parede = ids_onde(
            self.projeto.pontos().iter(),
            |pt| matches!(pt.apoio, ApoioDoPonto::Parede { parede, .. } if paredes.contains(&parede)),
        );
        for id in pontos_parede {
            self.remover_ponto_em_cascata(id)?;
        }
        for id in paredes {
            self.remover(id)?;
        }
        let malhas = ids_onde(self.projeto.malhas().iter(), |m| m.ambiente == ambiente);
        for id in malhas {
            self.remover(id)?;
        }
        let desenhos = ids_onde(self.projeto.desenhos().iter(), |d| {
            d.dono == DonoDesenho::Ambiente { ambiente }
        });
        for id in desenhos {
            self.remover(id)?;
        }
        let modelos_livres = ids_onde(self.projeto.modelos_livres().iter(), |m| {
            m.ambiente == ambiente
        });
        for id in modelos_livres {
            self.remover(id)?;
        }
        let cenas = ids_onde(self.projeto.cenas().iter(), |c| {
            c.ambiente == Some(ambiente)
        });
        for id in cenas {
            self.alterar(id, |c| c.ambiente = None)?;
        }
        let comodos = ids_onde(self.projeto.comodos().iter(), |c| {
            c.ambiente == Some(ambiente)
        });
        for id in comodos {
            self.alterar(id, |c| c.ambiente = None)?;
        }
        // Pilar, viga e laje só citam o ambiente: a citação sai e o objeto fica sem ambiente.
        let pilares = ids_onde(self.projeto.pilares().iter(), |p| {
            p.ambiente == Some(ambiente)
        });
        for id in pilares {
            self.alterar(id, |p| p.ambiente = None)?;
        }
        let vigas = ids_onde(self.projeto.vigas().iter(), |v| {
            v.ambiente == Some(ambiente)
        });
        for id in vigas {
            self.alterar(id, |v| v.ambiente = None)?;
        }
        let lajes = ids_onde(self.projeto.lajes().iter(), |l| {
            l.ambiente == Some(ambiente)
        });
        for id in lajes {
            self.alterar(id, |l| l.ambiente = None)?;
        }
        self.remover(ambiente)?;
        Ok(())
    }

    /// O desenho livre da vista; cria um desenho vazio (documento novo) se a vista ainda não
    /// tem. Devolve o identificador. A vista precisa existir.
    pub fn garantir_desenho_da_vista(
        &mut self,
        vista: Id<DefinicaoDeVista>,
    ) -> Result<Id<Desenho2D>, Erro> {
        let nome = self.existente(vista)?.nome.clone();
        if let Some((id, _)) = self.projeto().desenho_da_vista(vista) {
            return Ok(id);
        }
        Ok(self.inserir(Desenho2D {
            dono: DonoDesenho::Vista { vista },
            nome,
            documento: Documento2D::novo(),
            origem: crate::OrigemDesenho::Livre,
        }))
    }

    /// O desenho da prancha (a folha com as janelas); cria o inicial
    /// ([`Prancha::documento_inicial`]) se a prancha ainda não tem. A prancha precisa existir.
    pub fn garantir_desenho_da_prancha(
        &mut self,
        prancha: Id<Prancha>,
    ) -> Result<Id<Desenho2D>, Erro> {
        let p = self.existente(prancha)?.clone();
        if let Some((id, _)) = self.projeto().desenho_da_prancha(prancha) {
            return Ok(id);
        }
        Ok(self.inserir(Desenho2D {
            dono: DonoDesenho::Prancha { prancha },
            nome: p.nome.clone(),
            documento: p.documento_inicial(),
            origem: crate::OrigemDesenho::Livre,
        }))
    }

    /// Insere a prancha e o desenho inicial dela (uma folha vazia), no mesmo passo.
    pub fn criar_prancha(&mut self, prancha: Prancha) -> Result<Id<Prancha>, Erro> {
        let id = self.inserir(prancha);
        self.garantir_desenho_da_prancha(id)?;
        Ok(id)
    }

    /// Remove a vista e o desenho livre dela (as anotações do usuário vão junto; desfazer traz
    /// tudo de volta). As janelas de prancha que mostravam a vista **ficam como estão**, com a
    /// referência solta: a exibição mostra a borda da janela com um aviso. Remover só a vista, com
    /// [`Tx::remover`], deixaria o desenho dela sem dono e a transação seria recusada.
    pub fn remover_vista_em_cascata(&mut self, vista: Id<DefinicaoDeVista>) -> Result<(), Erro> {
        self.existente(vista)?;
        let desenhos = ids_onde(self.projeto.desenhos().iter(), |d| {
            d.dono == DonoDesenho::Vista { vista }
        });
        for id in desenhos {
            self.remover(id)?;
        }
        self.remover(vista)?;
        Ok(())
    }

    /// Remove a prancha e o desenho dela (a folha, as janelas e o que se desenhou no papel).
    /// As vistas que as janelas mostravam não mudam.
    pub fn remover_prancha_em_cascata(&mut self, prancha: Id<Prancha>) -> Result<(), Erro> {
        self.existente(prancha)?;
        let desenhos = ids_onde(self.projeto.desenhos().iter(), |d| {
            d.dono == DonoDesenho::Prancha { prancha }
        });
        for id in desenhos {
            self.remover(id)?;
        }
        self.remover(prancha)?;
        Ok(())
    }

    /// Aplica a alteração de um desenho ([`Alteracao::DiferencaDesenho`]) ao desenho atual,
    /// conferindo que ele está no estado "antes" dela, **sem copiar o desenho**: o diário
    /// guarda a própria diferença. Se o desenho já foi tocado nesta transação por outro caminho
    /// (registro montado à mão), aplica por cima do estado atual.
    pub(crate) fn aplicar_diferenca_desenho(&mut self, a: &AlteracaoDesenho) -> Result<(), Erro> {
        let nao_confere = || Erro::RegistroNaoConfere {
            objeto: IdQualquer::de(a.id),
        };
        let atual = self.projeto.obter(a.id).ok_or_else(nao_confere)?;
        if !a.conferir(atual, true) {
            return Err(nao_confere());
        }
        let chave = (Desenho2D::TABELA, a.id.uuid());
        if self.tocados.insert(chave) {
            self.diario
                .push(Alteracao::DiferencaDesenho(Box::new(a.clone())));
        } else {
            let posicao = self.diario.iter().position(|x| chave_de(x) == chave);
            // Tocado pelo caminho do desenho inteiro: o "depois" sai da comparação ao fim.
            if let Some((i, Alteracao::DiferencaDesenho(existente))) =
                posicao.map(|i| (i, &self.diario[i]))
            {
                let junta = existente.compor(a).ok_or_else(nao_confere)?;
                self.diario[i] = Alteracao::DiferencaDesenho(Box::new(junta));
            }
        }
        if let Some(d) = Desenho2D::tabela_mut(&mut self.projeto.dados).obter_mut(a.id) {
            a.aplicar(d, true);
        }
        Ok(())
    }

    /// Aplica a alteração de um modelo livre ([`Alteracao::DiferencaModeloLivre`]) ao objeto atual,
    /// conferindo que ele está no estado "antes" dela, sem copiar o objeto (o diário guarda a
    /// própria diferença). Como [`Tx::aplicar_diferenca_desenho`].
    pub(crate) fn aplicar_diferenca_modelo_livre(
        &mut self,
        a: &AlteracaoModeloLivre,
    ) -> Result<(), Erro> {
        let nao_confere = || Erro::RegistroNaoConfere {
            objeto: IdQualquer::de(a.id),
        };
        let atual = self.projeto.obter(a.id).ok_or_else(nao_confere)?;
        if !a.conferir(atual, true) {
            return Err(nao_confere());
        }
        let chave = (NomeTabela::ModelosLivres, a.id.uuid());
        if self.tocados.insert(chave) {
            self.diario
                .push(Alteracao::DiferencaModeloLivre(Box::new(a.clone())));
        } else {
            let posicao = self.diario.iter().position(|x| chave_de(x) == chave);
            if let Some((i, Alteracao::DiferencaModeloLivre(existente))) =
                posicao.map(|i| (i, &self.diario[i]))
            {
                let junta = existente.compor(a).ok_or_else(nao_confere)?;
                self.diario[i] = Alteracao::DiferencaModeloLivre(Box::new(junta));
            }
        }
        if let Some(objeto) = ObjetoLivre::tabela_mut(&mut self.projeto.dados).obter_mut(a.id) {
            a.aplicar(objeto, true);
        }
        Ok(())
    }

    /// Põe `valor` em `id` (`Some`) ou tira (`None`), anotando no diário.
    pub(crate) fn definir<T: Objeto>(&mut self, id: Id<T>, valor: Option<T>) {
        self.tocar(id);
        T::tabela_mut(&mut self.projeto.dados).definir(id, valor);
    }

    fn existente<T: Objeto>(&self, id: Id<T>) -> Result<&T, Erro> {
        self.projeto.obter(id).ok_or(Erro::ObjetoInexistente {
            objeto: IdQualquer::de(id),
        })
    }

    /// Anota o estado "antes" do objeto na primeira vez que ele é tocado.
    fn tocar<T: Objeto>(&mut self, id: Id<T>) {
        if self.tocados.insert((T::TABELA, id.uuid())) {
            let antes = self.projeto.obter(id).cloned();
            self.diario.push(T::embrulhar(Entrada {
                id,
                antes,
                depois: None,
            }));
        } else if T::TABELA == NomeTabela::Desenhos {
            self.materializar_diferenca(Id::de_uuid(id.uuid()));
        } else if T::TABELA == NomeTabela::ModelosLivres {
            self.materializar_diferenca_livre(Id::de_uuid(id.uuid()));
        }
    }

    /// Um desenho que entrou no diário como diferença (registro aplicado) e agora é tocado pelo
    /// caminho do desenho inteiro (só com registro montado à mão): passa a valer o desenho
    /// inteiro de antes, refeito desfazendo a diferença no estado atual.
    fn materializar_diferenca(&mut self, id: Id<Desenho2D>) {
        let chave = (NomeTabela::Desenhos, id.uuid());
        let Some(i) = self.diario.iter().position(|x| chave_de(x) == chave) else {
            return;
        };
        let (Alteracao::DiferencaDesenho(a), Some(atual)) =
            (&self.diario[i], self.projeto.obter(id))
        else {
            return;
        };
        let mut antes = atual.clone();
        a.aplicar(&mut antes, false);
        self.diario[i] = Alteracao::Desenhos(Box::new(Entrada {
            id,
            antes: Some(antes),
            depois: None,
        }));
    }

    /// Um modelo livre que entrou no diário como diferença e agora é tocado pelo caminho do objeto
    /// inteiro (só com registro montado à mão): o "antes" inteiro é o estado atual desfeito pela
    /// diferença, como no desenho.
    fn materializar_diferenca_livre(&mut self, id: Id<ObjetoLivre>) {
        let chave = (NomeTabela::ModelosLivres, id.uuid());
        let Some(i) = self.diario.iter().position(|x| chave_de(x) == chave) else {
            return;
        };
        let (Alteracao::DiferencaModeloLivre(a), Some(atual)) =
            (&self.diario[i], self.projeto.obter(id))
        else {
            return;
        };
        let mut antes = atual.clone();
        a.aplicar(&mut antes, false);
        self.diario[i] = Alteracao::ModelosLivres(Box::new(Entrada {
            id,
            antes: Some(antes),
            depois: None,
        }));
    }

    /// Apaga a conferência de todo item de ferragem cuja regra de furação mudou nesta
    /// transação (ver [`ItemFerragem::sem_conferencia_se_regra_mudou`]).
    fn apagar_conferencias_vencidas(&mut self) {
        let antes: Vec<(Id<ItemFerragem>, ItemFerragem)> = self
            .diario
            .iter()
            .filter_map(|a| match a {
                Alteracao::ItensFerragem(e) => e.antes.clone().map(|antes| (e.id, antes)),
                _ => None,
            })
            .collect();
        for (id, antes) in antes {
            if let Some(item) = self.projeto.dados.itens_ferragem.obter_mut(id) {
                item.sem_conferencia_se_regra_mudou(&antes);
            }
        }
    }

    /// Para cada desenho que existia e continua existindo, tocado pelo caminho do desenho
    /// inteiro, calcula a diferença entre o "antes" do diário e o estado atual.
    fn calcular_diferencas(&mut self) {
        for a in &self.diario {
            if let Alteracao::Desenhos(e) = a
                && let (Some(antes), Some(atual)) = (&e.antes, self.projeto.obter(e.id))
            {
                self.diferencas
                    .insert(e.id, AlteracaoDesenho::calcular(e.id, antes, atual));
            }
            if let Alteracao::ModelosLivres(e) = a
                && let (Some(antes), Some(atual)) = (&e.antes, self.projeto.obter(e.id))
            {
                self.diferencas_livres
                    .insert(e.id, AlteracaoModeloLivre::calcular(e.id, antes, atual));
            }
        }
    }

    /// S1 e S6 (regra de criação e edição do usuário, T2): a cobertura sem esqueleto reto (2 ou mais
    /// águas sobre contorno não convexo, S1; ou beira de uma água cortando o contorno, S6) é recusada
    /// quando a transação a cria ou muda o contorno ou as águas. Se valem os dois, sai o erro do S1.
    /// Um arquivo antigo com ela abre (sem recusa), e as outras edições dela continuam. Só
    /// `Projeto::transacao` chama isto; `Projeto::aplicar` não.
    fn validar_coberturas_do_usuario(&self) -> Result<(), Erro> {
        for a in &self.diario {
            if let Alteracao::Coberturas(e) = a
                && let Some(atual) = self.projeto.obter(e.id)
                && atual.telhado_sem_esqueleto()
                && e.antes.as_ref().is_none_or(|antes| {
                    antes.contorno != atual.contorno || antes.aguas != atual.aguas
                })
            {
                let objeto = IdQualquer::de(e.id);
                return Err(if atual.contorno_nao_convexo_com_varias_aguas() {
                    Erro::CoberturaNaoConvexaComVariasAguas { objeto }
                } else {
                    Erro::CoberturaComBeiraCortandoOContorno { objeto }
                });
            }
        }
        Ok(())
    }

    /// R2 (PR 139): a criação e a edição do usuário não deixam parede de comprimento zero (as
    /// pontas no mesmo ponto), porque um movimento ou esticamento podia juntá-las. Só as paredes que
    /// esta transação tocou são conferidas. Abrir arquivo não passa por aqui.
    fn validar_paredes_do_usuario(&self) -> Result<(), Erro> {
        for a in &self.diario {
            if let Alteracao::Paredes(e) = a
                && let Some(atual) = self.projeto.obter(e.id)
            {
                let comprimento =
                    (atual.fim.x - atual.inicio.x).hypot(atual.fim.y - atual.inicio.y);
                if comprimento <= COMPRIMENTO_MINIMO_DA_PAREDE_MM {
                    return Err(Erro::ParedeSemComprimento {
                        objeto: IdQualquer::de(e.id),
                    });
                }
            }
        }
        Ok(())
    }

    /// R1 (M6, teto de vãos): a criação e a edição do usuário não passam de
    /// [`MAX_ABERTURAS_POR_LAJE`] vãos nem de [`MAX_PONTOS_CONTORNO`] pontos somados nos vãos. Abrir
    /// arquivo não tem esse teto: um arquivo antigo com mais vãos abre. A transação só é recusada quando
    /// AUMENTA a conta de vãos ou de pontos acima do teto: tirar um vão de uma laje antiga (300 -> 299)
    /// é permitido, e é a única saída da pessoa sem apagar a laje. Só `Projeto::transacao` chama isto;
    /// `Projeto::aplicar` (desfazer, refazer, recuperação) não.
    fn validar_vaos_da_laje_do_usuario(&self) -> Result<(), Erro> {
        for a in &self.diario {
            if let Alteracao::Lajes(e) = a
                && let Some(atual) = self.projeto.obter(e.id)
                && e.antes
                    .as_ref()
                    .is_none_or(|antes| antes.aberturas != atual.aberturas)
            {
                let objeto = IdQualquer::de(e.id);
                let (vaos_antes, pontos_antes) = e.antes.as_ref().map_or((0, 0), |antes| {
                    (antes.aberturas.len(), soma_pontos(&antes.aberturas))
                });
                let pontos = soma_pontos(&atual.aberturas);
                if atual.aberturas.len() > MAX_ABERTURAS_POR_LAJE
                    && atual.aberturas.len() > vaos_antes
                {
                    return Err(Erro::ListaGrandeDemais {
                        objeto,
                        campo: "aberturas".into(),
                        maximo: MAX_ABERTURAS_POR_LAJE,
                    });
                }
                if pontos > MAX_PONTOS_CONTORNO && pontos > pontos_antes {
                    return Err(Erro::ContornoComPontosDemais {
                        objeto,
                        campo: "aberturas".into(),
                        quantidade: pontos,
                    });
                }
            }
        }
        Ok(())
    }

    /// Valida o projeto: as tabelas por inteiro e, dos desenhos 2D, só o que esta transação
    /// tocou (ver [`Projeto::transacao`]). Uma referência para um objeto que esta transação
    /// removeu vira [`Erro::ObjetoReferenciado`]. `do_usuario` liga a soma dos modelos livres (o
    /// teto do projeto): só a mudança do usuário a confere; desfazer, refazer e recuperação
    /// reaplicam um passo que já foi aceito, e um projeto acima do teto (aberto de um arquivo
    /// antigo) precisa poder voltar a qualquer estado que já teve.
    fn validar(&self, do_usuario: bool) -> Result<(), Erro> {
        let mut desenhos: Vec<DesenhoTocado<'_>> = Vec::new();
        let mut livres: Vec<ModeloLivreTocado> = Vec::new();
        for a in &self.diario {
            match a {
                Alteracao::Desenhos(e) => match (&e.antes, self.projeto.obter(e.id)) {
                    (Some(_), Some(_)) => desenhos.push(DesenhoTocado {
                        id: e.id,
                        mudanca: self.diferencas.get(&e.id),
                    }),
                    (None, Some(_)) => desenhos.push(DesenhoTocado {
                        id: e.id,
                        mudanca: None,
                    }),
                    _ => {}
                },
                Alteracao::DiferencaDesenho(d) => desenhos.push(DesenhoTocado {
                    id: d.id,
                    mudanca: Some(d),
                }),
                // Modelo livre: só a geometria é conferida em conta (tamanho, profundidade e a soma
                // dos modelos). Mover o objeto por fora não muda a geometria, e a transação não paga
                // por ela (ver `ModeloLivreTocado`). Entrada que nasce, muda ou some entra com o
                // tamanho de antes, para a soma saber se a transação aumentou o projeto.
                Alteracao::ModelosLivres(e) => {
                    let muda = self
                        .diferencas_livres
                        .get(&e.id)
                        .is_none_or(|d| d.muda_geometria());
                    if muda && (e.antes.is_some() || self.projeto.obter(e.id).is_some()) {
                        livres.push(ModeloLivreTocado {
                            id: e.id,
                            bytes_antes: e.antes.as_ref().map_or(0, |o| o.geometria.bytes_json()),
                        });
                    }
                }
                // Aplicada no estado depois: o tamanho de antes sai de desfazer a diferença numa cópia.
                Alteracao::DiferencaModeloLivre(d) if d.muda_geometria() => {
                    let bytes_antes = self.projeto.obter(d.id).map_or(0, |o| {
                        let mut antes = o.clone();
                        d.aplicar(&mut antes, false);
                        antes.geometria.bytes_json()
                    });
                    livres.push(ModeloLivreTocado {
                        id: d.id,
                        bytes_antes,
                    });
                }
                _ => {}
            }
        }
        validacao::validar_incremental(&self.projeto.dados, &desenhos, &livres, do_usuario).map_err(
            |e| match e {
                Erro::ReferenciaInexistente {
                    objeto,
                    campo,
                    alvo,
                } if self.tocados.contains(&(alvo.tabela, alvo.id)) => Erro::ObjetoReferenciado {
                    objeto: alvo,
                    referenciado_por: objeto,
                    campo,
                },
                outro => outro,
            },
        )
    }

    /// Monta o registro e marca a transação como concluída (o `Drop` não reverte mais).
    fn concluir(mut self, nome: &str) -> Registro {
        self.concluida = true;
        let mut alteracoes = std::mem::take(&mut self.diario);
        for a in &mut alteracoes {
            // Desenho que continua existindo: a diferença no lugar do desenho inteiro (o
            // "antes" completo some aqui).
            if let Alteracao::Desenhos(e) = a
                && e.antes.is_some()
                && let Some(diferenca) = self.diferencas.remove(&e.id)
            {
                *a = Alteracao::DiferencaDesenho(Box::new(diferenca));
                continue;
            }
            // Modelo livre que continua existindo: a diferença da geometria, não o objeto inteiro.
            if let Alteracao::ModelosLivres(e) = a
                && e.antes.is_some()
                && let Some(diferenca) = self.diferencas_livres.remove(&e.id)
            {
                *a = Alteracao::DiferencaModeloLivre(Box::new(diferenca));
                continue;
            }
            a.preencher_depois(&self.projeto.dados);
        }
        alteracoes.retain(|a| !a.e_nula());
        debug_assert!({
            let mut vistos = HashSet::new();
            alteracoes.iter().all(|a| vistos.insert(chave_de(a)))
        });
        Registro {
            nome: nome.to_owned(),
            alteracoes,
        }
    }

    /// Devolve cada objeto tocado ao estado anterior (do `Drop`).
    fn reverter(&mut self) {
        for a in self.diario.iter().rev() {
            a.restaurar_antes(&mut self.projeto.dados);
        }
        self.diario.clear();
    }
}

fn de_ferragem_removida(
    origem: OrigemUsinagem,
    removidas: &BTreeSet<Id<FerragemAplicada>>,
) -> bool {
    matches!(origem, OrigemUsinagem::Ferragem(f) if removidas.contains(&f))
}

fn ids_onde<'a, T: 'a>(
    iter: impl Iterator<Item = (Id<T>, &'a T)>,
    condicao: impl Fn(&T) -> bool,
) -> Vec<Id<T>> {
    iter.filter(|(_, v)| condicao(v))
        .map(|(id, _)| id)
        .collect()
}

/// Pontos somados nos vãos de uma laje.
fn soma_pontos(vaos: &[Vec<PontoPlanta>]) -> usize {
    vaos.iter().map(Vec::len).sum()
}
