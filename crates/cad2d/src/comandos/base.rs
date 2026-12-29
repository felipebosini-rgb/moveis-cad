//! A infraestrutura que todos os comandos usam: o contexto, as regras de camada, o **plano** de
//! mudanças (calculado sem tocar no documento) e o `efetivar`, que o aplica de uma vez.
//!
//! # Por que um plano
//!
//! Cada comando primeiro **calcula** o que vai mudar (entidades que trocam de valor, entidades
//! novas, entidades que saem) sem mexer no documento. Só então o plano é aplicado. Assim a recusa
//! (número que não é finito, geometria que não existe) deixa o documento **idêntico**: não há
//! o que desfazer. A exceção é o redesenho das cotas, que precisa do documento já mudado: se ele
//! falha, as listas tocadas e a [`Salvaguarda`] do redesenho voltam tudo (a mesma regra
//! "tudo ou nada" da etapa 3C).
//!
//! # Camadas
//!
//! - **Travada**: não se altera (E16). Pode ser **copiada** e servir de aresta de corte ou limite
//!   (como no AutoCAD: o aparar e o estender não mudam a aresta). Os comandos que não alteram o
//!   original (copiar, deslocar sem apagar a origem, arranjos, explodir não, igualar como origem)
//!   aceitam objeto de camada travada como origem.
//! - **Desligada ou congelada** (e entidade invisível): o objeto não se vê, então não se altera,
//!   não se copia nem serve de aresta.

use std::collections::{HashMap, HashSet};

use modelo::{Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, Ponto2D, TipoCota, Vetor3D};

use crate::documento::{CotaExt, Ganchos};
use crate::edicao::alcas::cota_com_alcas;
use crate::edicao::entidades::{PontoMovido, pontos_da_entidade};
use crate::edicao::geometria::tolerancia_de_coincidencia;
use crate::edicao::ligacao::{
    AlvoDaLigacao, alvo_da_ligacao, cotas_ligadas_a_todas, em_cima, ligacao_do_ponto,
    lista_tem_ligacao, ponto_da_ligacao,
};
use crate::edicao::redesenho::{Salvaguarda, redesenhar_cotas_marcadas};
use crate::edicao::{Recusa, ResultadoEdicao, acompanhar};
use crate::indice::{IndiceEntidades, ListaRef};

use super::MotivoDeComando;

/// O que os comandos precisam além do documento: os ganchos (redesenho das cotas) e o espaço onde
/// as entidades novas entram (o modelo, ou uma folha).
#[derive(Clone, Copy)]
pub struct Contexto<'a> {
    pub ganchos: &'a dyn Ganchos,
    pub espaco: ListaRef,
    /// O desenho é o **desenho livre de uma vista** de escala `1:n` (etapa 6A): a cota à mão sai
    /// no estilo da vista (`AX-COTA`, `DIMSCALE` = n) em vez do `Standard` de 2,5 mm do modelo.
    /// Ver [`Contexto::na_escala_da_vista`].
    pub escala_da_vista: Option<u32>,
    /// O desenho é o **desenho livre da planta** (sem vista): a cota à mão sai no estilo
    /// `AX-COTA-LIVRE`, com a letra das cotas automáticas. Ver [`Contexto::no_desenho_livre`].
    pub cota_livre: bool,
}

impl<'a> Contexto<'a> {
    /// Contexto do espaço do modelo.
    pub fn novo(ganchos: &'a dyn Ganchos) -> Self {
        Contexto {
            ganchos,
            espaco: ListaRef::Modelo,
            escala_da_vista: None,
            cota_livre: false,
        }
    }

    /// O documento é o desenho livre de uma vista de escala `1:denominador`. A **cota** nova
    /// usa o estilo da vista na escala dela (`AX-COTA`, criado ou ajustado no documento, com
    /// altura de texto, setas e afastamento em mm de papel multiplicados pelo denominador, como
    /// nas cotas automáticas da vista), quando o pedido não nomeia outro estilo que não o
    /// `Standard`; um estilo nomeado de propósito é respeitado. Fora da cota, os comandos não
    /// mudam (a altura do texto vem de quem chama: ver
    /// [`papel_para_modelo`](crate::vistas::papel_para_modelo)).
    pub fn na_escala_da_vista(mut self, denominador: u32) -> Self {
        self.escala_da_vista = Some(denominador.max(1));
        self
    }

    /// O documento é o desenho livre da planta (sem vista). Só a cota muda: no estilo
    /// `AX-COTA-LIVRE` (ver [`preparar_cota_livre`](crate::vistas::preparar_cota_livre)), quando o
    /// pedido não nomeia outro estilo que não o `Standard`, e só com a unidade em mm.
    pub fn no_desenho_livre(mut self) -> Self {
        self.cota_livre = true;
        self
    }

    /// As entidades novas entram na folha `n`.
    pub fn na_folha(mut self, n: usize) -> Self {
        self.espaco = ListaRef::Folha(n);
        self
    }
}

// ---------------------------------------------------------------------------------------
// Camadas
// ---------------------------------------------------------------------------------------

/// A situação de uma entidade quanto às camadas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Situacao {
    Livre,
    /// Camada travada (o nome).
    Travada(String),
    /// Camada desligada ou congelada, ou entidade invisível (o nome da camada).
    Oculta(String),
    /// Contorno de recorte de uma janela travada: não se altera.
    JanelaTravada,
}

/// As camadas travadas e ocultas do documento, para consulta rápida.
pub(crate) struct Regras {
    /// minúsculas -> (travada, oculta)
    mapa: HashMap<String, (bool, bool)>,
    /// Os contornos de recorte de janelas travadas.
    contornos_travados: HashSet<Id<Entidade2D>>,
}

impl Regras {
    pub(crate) fn novo(documento: &Documento2D) -> Self {
        let mapa = documento
            .camadas
            .iter()
            .filter(|c| c.travada || !c.ligada || c.congelada)
            .map(|c| (c.nome.to_lowercase(), (c.travada, !c.ligada || c.congelada)))
            .collect();
        Regras {
            mapa,
            contornos_travados: crate::exibicao::contornos_de_janelas_travadas(documento),
        }
    }

    pub(crate) fn situacao(&self, e: &Entidade2D) -> Situacao {
        if e.comuns.invisivel {
            return Situacao::Oculta(e.comuns.camada.clone());
        }
        let da_camada = self.mapa.get(&e.comuns.camada.to_lowercase());
        // Camada desligada ou congelada vem antes da janela travada: o contorno numa camada
        // desligada (prática comum) continua fora do que se seleciona, como antes da 6A.
        if let Some(&(_, true)) = da_camada {
            return Situacao::Oculta(e.comuns.camada.clone());
        }
        if self.contornos_travados.contains(&e.id) {
            return Situacao::JanelaTravada;
        }
        match da_camada {
            Some(&(true, false)) => Situacao::Travada(e.comuns.camada.clone()),
            _ => Situacao::Livre,
        }
    }
}

/// As entidades que um comando vai usar, separadas pelas regras de camada.
#[derive(Default)]
pub(crate) struct Alvos {
    pub ids: Vec<(Id<Entidade2D>, ListaRef)>,
    pub travadas: usize,
    pub ocultas: usize,
    pub ausentes: usize,
    pub primeira_travada: Option<String>,
    pub primeira_oculta: Option<String>,
    /// Contornos de janela travada que ficaram de fora.
    pub janelas_travadas: usize,
}

impl Alvos {
    pub(crate) fn esta_vazio(&self) -> bool {
        self.ids.is_empty()
    }

    /// Acrescenta os avisos do que ficou de fora.
    pub(crate) fn avisar(&self, r: &mut ResultadoEdicao) {
        if self.travadas > 0 {
            r.avisar(format!(
                "{} entidade(s) de camada travada não se alteram.",
                self.travadas
            ));
        }
        if self.janelas_travadas > 0 {
            r.avisar(format!(
                "{} contorno(s) de janela travada não se alteram.",
                self.janelas_travadas
            ));
        }
        if self.ocultas > 0 {
            r.avisar(format!(
                "{} entidade(s) de camada desligada ou congelada (ou invisíveis) foram ignoradas.",
                self.ocultas
            ));
        }
    }

    /// A recusa quando nada sobrou.
    pub(crate) fn recusa(&self) -> Recusa {
        if let Some(nome) = &self.primeira_travada {
            Recusa::CamadaTravada { nome: nome.clone() }
        } else if let Some(nome) = &self.primeira_oculta {
            Recusa::Comando(MotivoDeComando::CamadaOculta { nome: nome.clone() })
        } else if self.janelas_travadas > 0 {
            Recusa::JanelaTravada
        } else if self.ausentes > 0 {
            Recusa::EntidadeForaDoDocumento
        } else {
            Recusa::NadaSelecionado
        }
    }
}

/// Resolve os `ids` no documento (modelo e folhas; sem repetir). Com `altera`, a entidade de
/// camada travada fica de fora (com a contagem); a oculta sempre fica de fora. Janela da folha
/// nunca entra.
pub(crate) fn resolver_alvos(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    regras: &Regras,
    ids: &[Id<Entidade2D>],
    altera: bool,
) -> Alvos {
    let mut a = Alvos::default();
    let mut vistos: HashSet<Id<Entidade2D>> = HashSet::with_capacity(ids.len());
    for &id in ids {
        if !vistos.insert(id) {
            continue;
        }
        let Some(pos) = indice.posicao(id) else {
            a.ausentes += 1;
            continue;
        };
        if matches!(pos.lista, ListaRef::Bloco(_)) {
            a.ausentes += 1;
            continue;
        }
        let Some(e) = indice.entidade(documento, id) else {
            a.ausentes += 1;
            continue;
        };
        if matches!(e.forma, Forma2D::Janela(_)) {
            a.ausentes += 1;
            continue;
        }
        match regras.situacao(e) {
            Situacao::Livre => a.ids.push((id, pos.lista)),
            Situacao::Travada(nome) => {
                if altera {
                    a.travadas += 1;
                    a.primeira_travada.get_or_insert(nome);
                } else {
                    a.ids.push((id, pos.lista));
                }
            }
            Situacao::Oculta(nome) => {
                a.ocultas += 1;
                a.primeira_oculta.get_or_insert(nome);
            }
            Situacao::JanelaTravada => {
                if altera {
                    a.janelas_travadas += 1;
                } else {
                    a.ids.push((id, pos.lista));
                }
            }
        }
    }
    a
}

// ---------------------------------------------------------------------------------------
// O plano
// ---------------------------------------------------------------------------------------

/// O que um comando decidiu mudar (ver o módulo).
#[derive(Default)]
pub(crate) struct Plano {
    /// A entidade com o `Id` vira estas entidades, no mesmo lugar da lista (vazio = sai; uma só =
    /// troca; mais de uma = divide).
    pub substituir: HashMap<Id<Entidade2D>, Vec<Entidade2D>>,
    /// Entidades novas, no fim da lista.
    pub acrescentar: Vec<(ListaRef, Entidade2D)>,
    /// O "antes" das entidades que ficaram com o mesmo `Id` e outra geometria: as cotas ligadas
    /// seguem. (O "depois" é o primeiro de `substituir`.)
    pub pares: Vec<Entidade2D>,
    pub avisos: Vec<String>,
    pub ids: Vec<Id<Entidade2D>>,
}

impl Plano {
    /// A entidade `antes` passa a ser `depois` (mesmo `Id`) e as cotas ligadas a ela seguem.
    pub(crate) fn trocar(&mut self, antes: &Entidade2D, depois: Entidade2D) {
        self.ids.push(antes.id);
        self.pares.push(antes.clone());
        self.substituir.insert(antes.id, vec![depois]);
    }

    /// Como `trocar`, sem as cotas seguirem (propriedades, ordem).
    pub(crate) fn trocar_sem_seguir(&mut self, id: Id<Entidade2D>, depois: Entidade2D) {
        self.ids.push(id);
        self.substituir.insert(id, vec![depois]);
    }

    /// A entidade sai e dá lugar a `novas` (0, 1 ou mais).
    /// A entidade vira `depois` (mesmo `Id`, as cotas ligadas seguem) e `extras` entram logo
    /// depois dela.
    pub(crate) fn trocar_com_extras(
        &mut self,
        antes: &Entidade2D,
        depois: Entidade2D,
        extras: Vec<Entidade2D>,
    ) {
        self.ids.push(antes.id);
        self.ids.extend(extras.iter().map(|e| e.id));
        self.pares.push(antes.clone());
        let mut v = vec![depois];
        v.extend(extras);
        self.substituir.insert(antes.id, v);
    }

    /// A entidade sai e dá lugar a `novas` (0, 1 ou mais).
    pub(crate) fn expandir(&mut self, id: Id<Entidade2D>, novas: Vec<Entidade2D>) {
        self.ids.push(id);
        self.ids.extend(novas.iter().map(|e| e.id));
        self.substituir.insert(id, novas);
    }

    pub(crate) fn acrescentar(&mut self, lista: ListaRef, e: Entidade2D) {
        self.ids.push(e.id);
        self.acrescentar.push((lista, e));
    }

    pub(crate) fn avisar(&mut self, texto: impl Into<String>) {
        let texto = texto.into();
        if !self.avisos.contains(&texto) {
            self.avisos.push(texto);
        }
    }

    pub(crate) fn vazio(&self) -> bool {
        self.substituir.is_empty() && self.acrescentar.is_empty()
    }
}

/// O que o plano fez com as ligações das entidades que saem.
#[derive(Default)]
struct Orfas {
    /// Pontas de cota religadas a uma entidade nova que tem o ponto delas.
    religadas: usize,
    /// Pontas de cota, contornos de janela e anotações de chamada soltos.
    soltas: usize,
}

/// As entidades que o plano tira (têm o `Id` em `substituir` sem nenhuma entidade de volta com
/// ele: unir, explodir, deslocar apagando a origem...) podem estar ligadas a cotas, janelas
/// (contorno) e chamadas (anotação). A ligação não pode ficar apontando para um `Id` que não
/// existe (a auditoria a aponta, e a validação do projeto a recusa). **A regra** (revisão do PR
/// 38, I5): a ponta de cota é **religada** à entidade do plano que tem o mesmo ponto como início,
/// fim ou centro (ver [`religar`]); se nenhuma tem, ou se é contorno de janela ou anotação de
/// chamada, a ligação é **solta**, como o apagar faz. Quem chama avisa.
fn tratar_orfas(documento: &Documento2D, indice: &IndiceEntidades, plano: &mut Plano) -> Orfas {
    let mut saida = Orfas::default();
    let removidas: HashSet<Id<Entidade2D>> = plano
        .substituir
        .iter()
        .filter(|(id, v)| !v.iter().any(|e| e.id == **id))
        .map(|(id, _)| *id)
        .collect();
    if removidas.is_empty() {
        return saida;
    }
    // As entidades que o plano põe (parte do que as cotas podem passar a ligar), por lista.
    let mut candidatas: Vec<(ListaRef, Entidade2D)> = Vec::new();
    for (id, v) in &plano.substituir {
        let Some(pos) = indice.posicao(*id) else {
            continue;
        };
        candidatas.extend(v.iter().map(|e| (pos.lista, e.clone())));
    }
    candidatas.extend(plano.acrescentar.iter().cloned());

    let mut listas: Vec<(ListaRef, &[Entidade2D])> = vec![(ListaRef::Modelo, &documento.modelo)];
    for (n, f) in documento.folhas.iter().enumerate() {
        listas.push((ListaRef::Folha(n), &f.entidades));
    }
    let mut novas: Vec<Entidade2D> = Vec::new();
    for (ref_lista, lista) in listas {
        for e in lista {
            if removidas.contains(&e.id) {
                continue;
            }
            // Parte da versão que o plano já põe (cota que seguiu), senão a do documento.
            let mut versao = plano
                .substituir
                .get(&e.id)
                .and_then(|v| v.first())
                .cloned()
                .unwrap_or_else(|| e.clone());
            let mut mudou = false;
            match &mut versao.forma {
                Forma2D::Cota(c) => {
                    for ponta in 0..c.ligacoes.len() {
                        let Some(AlvoDaLigacao::Entidade(x)) = alvo_da_ligacao(&c.ligacoes[ponta])
                        else {
                            continue;
                        };
                        if !removidas.contains(&x) {
                            continue;
                        }
                        let ponto = indice
                            .entidade(documento, x)
                            .and_then(|a| ponto_da_ligacao(a, &c.ligacoes[ponta]));
                        let partes: Vec<&Entidade2D> = candidatas
                            .iter()
                            .filter(|(l, _)| *l == ref_lista)
                            .map(|(_, e)| e)
                            .collect();
                        match ponto.and_then(|q| religar(&c.ligacoes[ponta], q, &partes)) {
                            Some(nova) => {
                                c.ligacoes[ponta] = nova;
                                saida.religadas += 1;
                            }
                            None => {
                                c.ligacoes[ponta] = LigacaoCota::default();
                                saida.soltas += 1;
                            }
                        }
                        mudou = true;
                    }
                }
                Forma2D::Janela(j) if j.contorno.is_some_and(|c| removidas.contains(&c)) => {
                    j.contorno = None;
                    saida.soltas += 1;
                    mudou = true;
                }
                Forma2D::Chamada(c) if c.anotacao.is_some_and(|a| removidas.contains(&a)) => {
                    c.anotacao = None;
                    saida.soltas += 1;
                    mudou = true;
                }
                _ => {}
            }
            if mudou {
                novas.push(versao);
            }
        }
    }
    for e in novas {
        plano.ids.push(e.id);
        plano.substituir.insert(e.id, vec![e]);
    }
    saida
}

fn cota_a_redesenhar(e: &Entidade2D) -> bool {
    matches!(&e.forma, Forma2D::Cota(c) if c.desatualizada && cota_com_alcas(c.tipo))
}

/// Aplica o plano ao documento (ver o módulo). `seguir`: as cotas ligadas às entidades de `pares`
/// acompanham, no mesmo passo.
pub(crate) fn efetivar(
    documento: &mut Documento2D,
    mut plano: Plano,
    ctx: &Contexto<'_>,
    seguir: bool,
) -> ResultadoEdicao {
    if plano.vazio() {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    let todas_finitas = plano
        .substituir
        .values()
        .flatten()
        .chain(plano.acrescentar.iter().map(|(_, e)| e))
        .all(Entidade2D::numeros_finitos);
    if !todas_finitas {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let indice = IndiceEntidades::novo(documento);

    // As cotas ligadas que seguem.
    let mut seguidas_ids: Vec<Id<Entidade2D>> = Vec::new();
    let mut presas = 0usize;
    let (mut religadas, mut soltas) = (0usize, 0usize);
    if seguir && !plano.pares.is_empty() {
        match seguir_cotas(documento, &indice, &plano) {
            Ok(s) => {
                presas = s.presas;
                religadas = s.religadas;
                soltas = s.soltas;
                for (id, nova) in s.novas {
                    let Some(mut e) = indice.entidade(documento, id).cloned() else {
                        continue;
                    };
                    e.forma = Forma2D::Cota(nova);
                    seguidas_ids.push(id);
                    plano.ids.push(id);
                    plano.substituir.insert(id, vec![e]);
                }
            }
            Err(r) => return ResultadoEdicao::recusado(r),
        }
    }

    // As ligações das entidades que saem: religadas ou soltas (nunca apontando para o vazio).
    let orfas = tratar_orfas(documento, &indice, &mut plano);

    // As cotas que precisam ser redesenhadas depois da mudança.
    let redesenhar: Vec<Id<Entidade2D>> = plano
        .substituir
        .values()
        .flatten()
        .chain(plano.acrescentar.iter().map(|(_, e)| e))
        .filter(|e| cota_a_redesenhar(e))
        .map(|e| e.id)
        .collect();
    // Na ordem do plano para o resultado ser o mesmo a cada execução.
    let mut redesenhar = redesenhar;
    redesenhar.sort();

    // As listas tocadas e as janelas cujo contorno mudou, antes de mudar.
    let mut folhas_com_contorno: Vec<(ListaRef, Id<Entidade2D>)> = Vec::new();
    for antes in &plano.pares {
        let Some(pos) = indice.posicao(antes.id) else {
            continue;
        };
        if let ListaRef::Folha(n) = pos.lista
            && matches!(antes.forma, Forma2D::Polilinha(_) | Forma2D::Circulo(_))
            && documento.folhas.get(n).is_some_and(|f| {
                f.entidades
                    .iter()
                    .any(|x| matches!(&x.forma, Forma2D::Janela(j) if j.contorno == Some(antes.id)))
            })
        {
            folhas_com_contorno.push((pos.lista, antes.id));
        }
    }

    let (copias, salva) = if redesenhar.is_empty() {
        (Vec::new(), None)
    } else {
        let mut tocadas: Vec<ListaRef> = plano
            .substituir
            .keys()
            .filter_map(|id| indice.posicao(*id).map(|p| p.lista))
            .chain(plano.acrescentar.iter().map(|(l, _)| *l))
            .collect();
        tocadas.sort_by_key(|l| match l {
            ListaRef::Modelo => (0, 0),
            ListaRef::Folha(n) => (1, *n),
            ListaRef::Bloco(n) => (2, *n),
        });
        tocadas.dedup();
        let copias: Vec<(ListaRef, Vec<Entidade2D>)> = tocadas
            .into_iter()
            .filter_map(|l| l.em(documento).map(|v| (l, v.to_vec())))
            .collect();
        let existentes: Vec<Id<Entidade2D>> = redesenhar
            .iter()
            .copied()
            .filter(|id| indice.cota(documento, *id).is_some())
            .collect();
        (
            copias,
            Some(Salvaguarda::de(documento, &indice, &existentes)),
        )
    };

    aplicar_plano(documento, &indice, &mut plano);

    let mut r = ResultadoEdicao::feito();
    let mut avisos_do_desenho: Vec<String> = Vec::new();
    if !redesenhar.is_empty() {
        let desenho = redesenhar_cotas_marcadas(documento, &redesenhar, ctx.ganchos);
        if !desenho.todas_feitas() {
            for (l, v) in copias {
                if let Some(destino) = l.em_mut(documento) {
                    *destino = v;
                }
            }
            if let Some(s) = salva {
                s.restaurar(documento);
            }
            let k = desenho
                .resultados
                .iter()
                .position(|x| !x.feito)
                .unwrap_or(0);
            let mut rec = ResultadoEdicao::recusado(Recusa::CotaLigadaNaoRedesenhada {
                cota: redesenhar[k],
            });
            if !ctx.ganchos.redesenha_cotas() {
                rec.avisar("Motivo: os ganchos desta edição não redesenham cotas.");
            }
            for a in desenho.resultados.iter().flat_map(|x| x.avisos.iter()) {
                rec.avisar(a.clone());
            }
            return rec;
        }
        avisos_do_desenho = desenho.avisos();
    }

    for (lista, contorno) in folhas_com_contorno {
        let janelas = acompanhar::ajustar_janelas(documento, lista, contorno);
        plano.ids.extend(janelas);
    }

    r.ids_afetados = plano.ids;
    r.cotas_a_redesenhar = redesenhar.clone();
    r.cotas_refeitas = seguidas_ids.len();
    match seguidas_ids.len() {
        0 => {}
        1 => r.avisar("1 cota ligada foi refeita."),
        n => r.avisar(format!("{n} cotas ligadas foram refeitas.")),
    }
    let (religadas, soltas) = (religadas + orfas.religadas, soltas + orfas.soltas);
    if soltas > 0 {
        r.avisar(format!(
            "{soltas} ligação(ões) de cota, janela ou chamada perderam o objeto de origem e \
             foram soltas; o desenho fica como está."
        ));
    }
    if religadas > 0 {
        r.avisar(format!(
            "{religadas} ponta(s) de cota foram ligadas ao objeto novo que tem o mesmo ponto."
        ));
    }
    for a in plano.avisos {
        r.avisar(a);
    }
    for a in avisos_do_desenho {
        r.avisar(a);
    }
    if presas > 0 {
        r.avisar(format!(
            "Aviso: {presas} cota(s) de raio, diâmetro, angular ou ordenada presa(s) a esta \
             entidade não foi(ram) refeita(s): o programa ainda não redesenha esse tipo."
        ));
    }
    r
}

/// Uma troca de lugar fixo: o `Id`, a posição na lista e as entidades que ficam no lugar.
type Troca = (Id<Entidade2D>, usize, Vec<Entidade2D>);

/// Aplica as substituições e os acréscimos. Uma passada por lista tocada (nunca por entidade).
fn aplicar_plano(documento: &mut Documento2D, indice: &IndiceEntidades, plano: &mut Plano) {
    let mut por_lista: HashMap<ListaRef, Vec<Troca>> = HashMap::new();
    for (id, novas) in plano.substituir.drain() {
        if let Some(pos) = indice.posicao(id) {
            por_lista
                .entry(pos.lista)
                .or_default()
                .push((id, pos.indice, novas));
        }
    }
    for (lista, trocas) in por_lista {
        let Some(destino) = lista.em_mut(documento) else {
            continue;
        };
        if trocas.iter().all(|(_, _, v)| v.len() == 1) {
            for (id, pos, mut v) in trocas {
                if let Some(slot) = destino.get_mut(pos).filter(|e| e.id == id)
                    && let Some(nova) = v.pop()
                {
                    *slot = nova;
                }
            }
        } else {
            let mut mapa: HashMap<Id<Entidade2D>, Vec<Entidade2D>> =
                trocas.into_iter().map(|(id, _, v)| (id, v)).collect();
            let antigas = std::mem::take(destino);
            let mut nova_lista: Vec<Entidade2D> = Vec::with_capacity(antigas.len());
            for e in antigas {
                match mapa.remove(&e.id) {
                    Some(v) => nova_lista.extend(v),
                    None => nova_lista.push(e),
                }
            }
            *destino = nova_lista;
        }
    }
    for (lista, e) in plano.acrescentar.drain(..) {
        if let Some(destino) = lista.em_mut(documento) {
            destino.push(e);
        }
    }
}

// ---------------------------------------------------------------------------------------
// As cotas ligadas seguem várias entidades
// ---------------------------------------------------------------------------------------

pub(crate) struct Seguidas {
    pub novas: Vec<(Id<Entidade2D>, Cota)>,
    pub presas: usize,
    /// Pontas de cota que seguem uma entidade dividida e foram **religadas** à parte que ainda
    /// tem o ponto delas.
    pub religadas: usize,
    /// Pontas de cota que seguiam uma entidade dividida, cujo ponto não existe mais em nenhuma
    /// parte: **soltas**.
    pub soltas: usize,
}

/// Quando uma entidade se divide ou sai, a ponta de cota que a media (`ponto`, o lugar dela
/// **antes**) é religada à parte que ainda tem esse ponto como início, fim, centro..., do mesmo
/// tipo de ponto. `None` se nenhuma parte o tem (o ponto foi cortado fora): a ponta se solta.
///
/// **A regra** (revisão do PR 38, I4 e I5): a ligação segue a **ponta que a cota mede**, não o
/// `Id`. Dividir uma linha no meio não faz a cota que media a ponta de lá passar a medir até o
/// ponto de corte.
pub(crate) fn religar(
    original: &LigacaoCota,
    ponto: Ponto2D,
    partes: &[&Entidade2D],
) -> Option<LigacaoCota> {
    let ponta = |o: i32| o == 13 || o == 1;
    for parte in partes {
        for (i, q) in pontos_da_entidade(&parte.forma).into_iter().enumerate() {
            if !em_cima(ponto, q) {
                continue;
            }
            let Some(nova) = ligacao_do_ponto(parte, i) else {
                continue;
            };
            if nova.osnap == original.osnap || (ponta(nova.osnap) && ponta(original.osnap)) {
                return Some(nova);
            }
        }
    }
    None
}

/// Os pontos que andaram, com busca por coincidência em tempo `log n` (o "primeiro da lista" que a
/// regra por posição usa).
struct BuscaDePontos {
    pontos: Vec<PontoMovido>,
    /// (x, k) em ordem de x; `k` é a posição em `pontos`.
    por_x: Vec<(f64, usize)>,
}

impl BuscaDePontos {
    fn novo(pontos: Vec<PontoMovido>) -> Self {
        let mut por_x: Vec<(f64, usize)> = pontos
            .iter()
            .enumerate()
            .map(|(k, m)| (m.antes.x, k))
            .collect();
        por_x.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        BuscaDePontos { pontos, por_x }
    }

    /// O primeiro (na ordem em que os pontos foram dados) cujo "antes" está em cima de `q`.
    fn buscar(&self, q: Vetor3D) -> Option<usize> {
        let tol = 2.0 * tolerancia_de_coincidencia(Ponto2D::novo(q.x, q.y));
        let ini = self.por_x.partition_point(|(x, _)| *x < q.x - tol);
        let mut melhor: Option<usize> = None;
        for &(x, k) in &self.por_x[ini..] {
            if x > q.x + tol {
                break;
            }
            let m = &self.pontos[k];
            if (q.x - m.antes.x).hypot(q.y - m.antes.y) <= tolerancia_de_coincidencia(m.antes)
                && melhor.is_none_or(|j| k < j)
            {
                melhor = Some(k);
            }
        }
        melhor
    }

    fn origem_movida(&self, q: Vetor3D) -> Vetor3D {
        match self.buscar(q) {
            Some(k) => Vetor3D::novo(self.pontos[k].depois.x, self.pontos[k].depois.y, q.z),
            None => q,
        }
    }
}

/// As cotas lineares e alinhadas ligadas às entidades de `plano.pares` e os novos pontos delas, e
/// quantas cotas de outro tipo ficaram presas (ver `edicao::acompanhar`). As cotas que o próprio
/// plano já troca (as selecionadas) não entram.
fn seguir_cotas(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    plano: &Plano,
) -> Result<Seguidas, Recusa> {
    let mut por_lista: HashMap<ListaRef, Vec<&Entidade2D>> = HashMap::new();
    for antes in &plano.pares {
        if matches!(antes.forma, Forma2D::Cota(_) | Forma2D::Janela(_)) {
            continue;
        }
        let Some(pos) = indice.posicao(antes.id) else {
            continue;
        };
        if matches!(pos.lista, ListaRef::Bloco(_)) {
            continue;
        }
        por_lista.entry(pos.lista).or_default().push(antes);
    }
    let mut saida = Seguidas {
        novas: Vec::new(),
        presas: 0,
        religadas: 0,
        soltas: 0,
    };
    let mut listas: Vec<ListaRef> = por_lista.keys().copied().collect();
    listas.sort_by_key(|l| match l {
        ListaRef::Modelo => (0, 0),
        ListaRef::Folha(n) => (1, *n),
        ListaRef::Bloco(n) => (2, *n),
    });
    for ref_lista in listas {
        let antes_da_lista = &por_lista[&ref_lista];
        let Some(lista) = ref_lista.em(documento) else {
            continue;
        };
        if !lista.iter().any(|e| matches!(e.forma, Forma2D::Cota(_))) {
            continue;
        }
        let associativa = documento.tem_associacao || lista_tem_ligacao(lista);
        let alvos: HashSet<Id<Entidade2D>> = antes_da_lista.iter().map(|e| e.id).collect();
        let antes_de: HashMap<Id<Entidade2D>, &Entidade2D> =
            antes_da_lista.iter().map(|e| (e.id, *e)).collect();
        let mut depois_de: HashMap<Id<Entidade2D>, &Entidade2D> = HashMap::new();
        let mut movidos: Vec<PontoMovido> = Vec::new();
        for antes in antes_da_lista {
            let Some(depois) = plano.substituir.get(&antes.id).and_then(|v| v.first()) else {
                continue;
            };
            depois_de.insert(antes.id, depois);
            // Entidade dividida em partes: nenhum ponto "anda" (o ponto cortado fora não tem
            // para onde ir), então a regra por posição não a segue.
            if plano.substituir.get(&antes.id).is_some_and(|v| v.len() > 1) {
                continue;
            }
            let (pa, pd) = (
                pontos_da_entidade(&antes.forma),
                pontos_da_entidade(&depois.forma),
            );
            if pa.len() == pd.len() {
                for (a, d) in pa.into_iter().zip(pd) {
                    if a != d {
                        movidos.push(PontoMovido {
                            antes: a,
                            depois: d,
                        });
                    }
                }
            }
        }
        let busca = BuscaDePontos::novo(movidos);

        // As lineares e alinhadas que seguem.
        let mut vistas: HashSet<Id<Entidade2D>> = HashSet::new();
        let candidatas: Vec<Id<Entidade2D>> = cotas_ligadas_a_todas(lista, &alvos, associativa)
            .into_iter()
            .map(|(_, c)| c)
            .filter(|c| vistas.insert(*c) && !plano.substituir.contains_key(c))
            .collect();
        for id in candidatas {
            let Some(cota) = indice.cota(documento, id) else {
                continue;
            };
            if !associativa
                && busca.buscar(cota.ponto13).is_none()
                && busca.buscar(cota.ponto14).is_none()
            {
                continue;
            }
            let mut ligacoes = cota.ligacoes;
            let mut ligacoes_mudaram = false;
            let mut nova_origem = |ponta: usize, q: Vetor3D| -> Vetor3D {
                if !associativa {
                    return busca.origem_movida(q);
                }
                let Some(AlvoDaLigacao::Entidade(x)) = alvo_da_ligacao(&cota.ligacoes[ponta])
                else {
                    return q;
                };
                // A entidade se dividiu: a ponta fica onde estava e a ligação passa para a parte
                // que ainda tem o ponto; se nenhuma tem, solta (nunca pula para o ponto de corte).
                if let Some(partes) = plano.substituir.get(&x).filter(|v| v.len() > 1) {
                    let ponto = antes_de
                        .get(&x)
                        .and_then(|a| ponto_da_ligacao(a, &cota.ligacoes[ponta]));
                    let refs: Vec<&Entidade2D> = partes.iter().collect();
                    match ponto.and_then(|pt| religar(&cota.ligacoes[ponta], pt, &refs)) {
                        Some(nova) => {
                            ligacoes[ponta] = nova;
                            saida.religadas += 1;
                        }
                        None => {
                            ligacoes[ponta] = LigacaoCota::default();
                            saida.soltas += 1;
                        }
                    }
                    ligacoes_mudaram = true;
                    return q;
                }
                let Some(depois) = depois_de.get(&x) else {
                    return q;
                };
                match ponto_da_ligacao(depois, &cota.ligacoes[ponta]) {
                    Some(p) => Vetor3D::novo(p.x, p.y, q.z),
                    None => busca.origem_movida(q),
                }
            };
            let (n13, n14) = (nova_origem(0, cota.ponto13), nova_origem(1, cota.ponto14));
            let (n10, n11) = acompanhar::completar_cota_ligada(cota, n13, n14);
            let mut nova = cota.clone();
            let finito = [n13, n14, n10, n11]
                .iter()
                .all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
            if !finito {
                return Err(Recusa::NumeroNaoFinito);
            }
            nova.mudar_ponto(13, n13);
            nova.mudar_ponto(14, n14);
            nova.mudar_ponto(10, n10);
            nova.mudar_ponto(11, n11);
            nova.ligacoes = ligacoes;
            if nova.desatualizada || ligacoes_mudaram {
                saida.novas.push((id, nova));
            }
        }

        // As que o programa não refaz e que ficam para trás.
        let circulos: Vec<&Entidade2D> = antes_da_lista
            .iter()
            .copied()
            .filter(|e| matches!(e.forma, Forma2D::Circulo(_)))
            .take(64)
            .collect();
        for e in lista {
            let Forma2D::Cota(c) = &e.forma else { continue };
            if cota_com_alcas(c.tipo) || plano.substituir.contains_key(&e.id) {
                continue;
            }
            let presa = if associativa {
                c.ligacoes
                    .iter()
                    .any(|l| l.entidade.is_some_and(|x| alvos.contains(&x)))
            } else {
                [
                    c.ponto_definicao,
                    c.ponto13,
                    c.ponto14,
                    c.ponto15,
                    c.ponto16,
                ]
                .into_iter()
                .any(|q| busca.buscar(q).is_some())
                    || (matches!(c.tipo, TipoCota::Raio | TipoCota::Diametro)
                        && circulos
                            .iter()
                            .any(|ci| acompanhar::cota_presa_sem_refazer(c, ci.id, ci, &[], false)))
            };
            if presa {
                saida.presas += 1;
            }
        }
    }
    Ok(saida)
}
