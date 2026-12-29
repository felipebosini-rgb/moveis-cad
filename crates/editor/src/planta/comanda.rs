//! Comanda (E5b): ligar as luzes às teclas de um interruptor. Este arquivo tem duas partes: a conta
//! pura (`comandar`, `letra_livre`, `tecla_do_texto`, sem tela) e o comando (`ComandaEmCurso` e os
//! métodos de `Planta`, que aplicam o [`EfeitoDaComanda`], cuidam da linha de comando e dos passos de desfazer).
//!
//! As letras valem por nível. O interruptor guarda uma letra por tecla no fim de `comandos`; a luz
//! guarda a letra da tecla que a acende (a primeira de `comandos`). Uma letra nova é a primeira que
//! nenhum ponto do nível usa, interruptor, luz ou a demolir.

use std::collections::{BTreeMap, BTreeSet};

use cad2d::exibicao::FormaPrimitiva;
use modelo::{Entidade2D, Fase, Id, Nivel, Ponto, Ponto2D, Projeto, TipoDePonto, nivel_do_ponto};

use super::mundo::Mundo;
use super::vista::{VistaGeradaPronta, item_do_modelo};
use super::{InstalacoesNaPlanta, Planta, Verbo};
use crate::selecao::Item;
use cad2d::selecao::Cenario;

/// O que a regra decide. Cada campo de letras é `None` quando o ponto não muda; senão, a lista
/// nova inteira (`comandos`). `tecla` é a que fica valendo depois (`None`: nenhuma).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EfeitoDaComanda {
    pub interruptor: Option<Vec<String>>,
    pub luz: Option<Vec<String>>,
    pub tecla: Option<String>,
    pub mensagem: String,
}

/// A primeira letra livre: `a`..`z`, depois `aa`..`az`, `ba`..`zz`. Livre é a que `usadas` não tem.
/// Quem chama junta as letras de todo o nível (interruptor, luz e a demolir).
pub fn letra_livre(usadas: &BTreeSet<String>) -> Result<String, String> {
    let letras: Vec<char> = ('a'..='z').collect();
    let curtas = letras.iter().map(|c| c.to_string());
    let longas = letras
        .iter()
        .flat_map(|p| letras.iter().map(move |s| format!("{p}{s}")));
    curtas
        .chain(longas)
        .find(|c| !usadas.contains(c))
        .ok_or_else(|| "Acabaram as letras deste nível.".to_owned())
}

/// Luz de teto, de parede ou arandela: as que as teclas acendem (LT, LP e AR).
fn e_luz(tipo: TipoDePonto) -> bool {
    matches!(
        tipo,
        TipoDePonto::LuzDeTeto | TipoDePonto::LuzDeParede | TipoDePonto::Arandela
    )
}

/// As letras de todos os pontos do nível, a demolir inclusive.
fn letras_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> BTreeSet<String> {
    let mut usadas = BTreeSet::new();
    for (_, p) in projeto.pontos().iter() {
        if nivel_do_ponto(projeto, p) == nivel {
            usadas.extend(p.comandos.iter().cloned());
        }
    }
    usadas
}

/// Quantas luzes do nível acendem com a tecla `t` (a primeira letra), sem a luz `exceto`. A luz a
/// demolir não conta.
fn outras_luzes_da_tecla(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    t: &str,
    exceto: Id<Ponto>,
) -> usize {
    projeto
        .pontos()
        .iter()
        .filter(|(id, p)| {
            *id != exceto
                && e_luz(p.tipo)
                && p.fase != Fase::Demolir
                && p.comandos.first().map(String::as_str) == Some(t)
                && nivel_do_ponto(projeto, p) == nivel
        })
        .count()
}

fn mensagem_de_luzes(t: &str, n: usize) -> String {
    if n == 1 {
        format!("Tecla {t}: 1 luz.")
    } else {
        format!("Tecla {t}: {n} luzes.")
    }
}

/// Um clique numa luz, com o interruptor selecionado. `tecla` é a escolhida (`None`: tecla nova).
/// Recusa com a mensagem da linha de comando; a ordem das recusas é a do contrato.
pub fn comandar(
    projeto: &Projeto,
    interruptor: Id<Ponto>,
    tecla: Option<&str>,
    luz: Id<Ponto>,
) -> Result<EfeitoDaComanda, String> {
    let Some(inter) = projeto.pontos().obter(interruptor) else {
        return Err("Esse interruptor não existe mais.".to_owned());
    };
    if !matches!(
        inter.tipo,
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
    ) {
        return Err("Selecione um interruptor e chame Comanda de novo.".to_owned());
    }
    let Some(lp) = projeto.pontos().obter(luz) else {
        return Err("Clique numa luz.".to_owned());
    };
    if !e_luz(lp.tipo) {
        return Err("Clique numa luz.".to_owned());
    }
    if lp.fase == Fase::Demolir {
        return Err("Esta luz é a demolir.".to_owned());
    }
    let nivel = nivel_do_ponto(projeto, lp);
    if nivel_do_ponto(projeto, inter) != nivel {
        return Err("A luz está em outro nível.".to_owned());
    }
    // Uma tecla que o interruptor não tem mais (um desfazer a tirou) vale como tecla nova.
    let tecla = tecla.filter(|t| inter.comandos.iter().any(|c| c.as_str() == *t));
    match tecla {
        None => tecla_nova(projeto, nivel, inter, lp),
        Some(t) => tecla_existente(projeto, nivel, inter, lp, luz, t),
    }
}

fn tecla_nova(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    inter: &Ponto,
    lp: &Ponto,
) -> Result<EfeitoDaComanda, String> {
    if inter.comandos.len() >= 3 {
        return Err("Este interruptor já tem 3 teclas.".to_owned());
    }
    let mut novo = inter.comandos.clone();
    match lp.comandos.first() {
        // A luz já tem letra: o interruptor ganha a mesma letra (paralelo); a luz não muda.
        Some(x) => {
            if inter.comandos.contains(x) {
                return Err(format!("Esta luz já é da tecla {x} deste interruptor."));
            }
            novo.push(x.clone());
            Ok(EfeitoDaComanda {
                interruptor: Some(novo),
                luz: None,
                tecla: Some(x.clone()),
                mensagem: format!("Tecla {x}: acende esta luz (paralelo)."),
            })
        }
        // A luz não tem letra: a primeira livre do nível vai para os dois.
        None => {
            let x = letra_livre(&letras_do_nivel(projeto, nivel))?;
            novo.push(x.clone());
            Ok(EfeitoDaComanda {
                interruptor: Some(novo),
                luz: Some(vec![x.clone()]),
                tecla: Some(x.clone()),
                mensagem: mensagem_de_luzes(&x, 1),
            })
        }
    }
}

fn tecla_existente(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    inter: &Ponto,
    lp: &Ponto,
    luz: Id<Ponto>,
    t: &str,
) -> Result<EfeitoDaComanda, String> {
    match lp.comandos.first() {
        // A luz não tem letra: recebe a tecla.
        None => {
            let n = outras_luzes_da_tecla(projeto, nivel, t, luz) + 1;
            Ok(EfeitoDaComanda {
                interruptor: None,
                luz: Some(vec![t.to_owned()]),
                tecla: Some(t.to_owned()),
                mensagem: mensagem_de_luzes(t, n),
            })
        }
        // A luz já é da tecla: perde a letra.
        Some(x) if x.as_str() == t => {
            let sobram = outras_luzes_da_tecla(projeto, nivel, t, luz);
            if sobram > 0 {
                Ok(EfeitoDaComanda {
                    interruptor: None,
                    luz: Some(Vec::new()),
                    tecla: Some(t.to_owned()),
                    mensagem: mensagem_de_luzes(t, sobram),
                })
            } else {
                // Era a última luz da tecla: este interruptor também perde a letra.
                let sem_t: Vec<String> = inter
                    .comandos
                    .iter()
                    .filter(|c| c.as_str() != t)
                    .cloned()
                    .collect();
                Ok(EfeitoDaComanda {
                    interruptor: Some(sem_t),
                    luz: Some(Vec::new()),
                    tecla: None,
                    mensagem: format!("Tecla {t} apagada: não acende mais luz nenhuma."),
                })
            }
        }
        // A luz é de outra tecla: nada muda.
        Some(x) => Err(format!("Esta luz já é da tecla {x}.")),
    }
}

/// Qual tecla o texto da opção `Tecla` pede: a letra, ou `N`/`NOVA` (tecla nova, `None`). Com a tecla
/// `n` no interruptor, `N` é ela e `NOVA` é a nova. Interruptor com 3 teclas não ganha outra.
pub fn tecla_do_texto(
    projeto: &Projeto,
    interruptor: Id<Ponto>,
    texto: &str,
) -> Result<Option<String>, String> {
    let Some(inter) = projeto.pontos().obter(interruptor) else {
        return Err("Esse interruptor não existe mais.".to_owned());
    };
    let t = texto.trim().to_lowercase();
    let tem = |x: &str| inter.comandos.iter().any(|c| c.as_str() == x);
    let nova = t == "nova" || (t == "n" && !tem("n"));
    if nova {
        if inter.comandos.len() >= 3 {
            return Err("Este interruptor já tem 3 teclas.".to_owned());
        }
        return Ok(None);
    }
    if tem(t.as_str()) {
        Ok(Some(t))
    } else {
        Err(format!("Este interruptor não tem a tecla {t}."))
    }
}

/// A comanda em curso: o interruptor do começo e a tecla que vale agora (`None`: tecla nova).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComandaEmCurso {
    pub interruptor: Id<Ponto>,
    pub tecla: Option<String>,
}

/// A tecla que vale no começo: nenhuma com menos de 3 teclas; com 3, a primeira.
fn tecla_inicial(inter: &Ponto) -> Option<String> {
    if inter.comandos.len() < 3 {
        None
    } else {
        inter.comandos.first().cloned()
    }
}

/// O interruptor que a Comanda aceita: Interruptor ou InterruptorParalelo, e não a demolir.
fn interruptor_valido(p: &Ponto) -> bool {
    matches!(
        p.tipo,
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
    ) && p.fase != Fase::Demolir
}

impl Planta {
    /// A comanda em curso, se o comando Comanda está ativo. Some no Enter, no Esc e com outro comando.
    pub fn comanda_em_curso(&self) -> Option<&ComandaEmCurso> {
        if self.comando_ativo() != Some(Verbo::Comanda) {
            return None;
        }
        self.comanda.as_ref()
    }

    /// As teclas do seletor: `None` (tecla nova) se o interruptor tem menos de 3, e depois as letras dele,
    /// na ordem. Vazio sem comando.
    pub fn teclas_da_comanda(&self, projeto: &Projeto) -> Vec<Option<String>> {
        let Some(c) = self.comanda_em_curso() else {
            return Vec::new();
        };
        let Some(inter) = projeto.pontos().obter(c.interruptor) else {
            return Vec::new();
        };
        let mut teclas = Vec::new();
        if inter.comandos.len() < 3 {
            teclas.push(None);
        }
        teclas.extend(inter.comandos.iter().map(|l| Some(l.clone())));
        teclas
    }

    /// A tela escolheu a tecla (`None`: a nova). Tecla que o interruptor não tem, ou nova com 3 teclas, não
    /// muda nada. Refaz o pedido, como `definir_ponto_novo`.
    pub fn escolher_tecla_da_comanda(&mut self, projeto: &Projeto, tecla: Option<String>) {
        let Some(c) = self.comanda_em_curso() else {
            return;
        };
        let Some(inter) = projeto.pontos().obter(c.interruptor) else {
            return;
        };
        let valida = match &tecla {
            Some(t) => inter.comandos.contains(t),
            None => inter.comandos.len() < 3,
        };
        if !valida {
            return;
        }
        self.gravar_tecla(tecla);
        self.pedir_de_novo();
    }

    /// As recusas do começo da Comanda. Passa com a comanda pronta: planta gerada, instalações em Luz e uma
    /// seleção só de um interruptor (não a demolir).
    pub(super) fn comecar_comanda(&self, mundo: &Mundo<'_>) -> Result<ComandaEmCurso, String> {
        self.conferir_planta_e_luz(mundo.projeto)?;
        let pedido = "Selecione um interruptor e chame Comanda de novo.";
        let itens: Vec<Item> = mundo
            .selecao_do_modelo
            .as_deref()
            .map(|s| s.itens().collect())
            .unwrap_or_default();
        let [Item::Ponto(id)] = itens.as_slice() else {
            return Err(pedido.to_owned());
        };
        let Some(p) = mundo.projeto.pontos().obter(*id) else {
            return Err(pedido.to_owned());
        };
        let interruptor = matches!(
            p.tipo,
            TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
        );
        if !interruptor || p.fase == Fase::Demolir {
            return Err(pedido.to_owned());
        }
        Ok(ComandaEmCurso {
            interruptor: *id,
            tecla: tecla_inicial(p),
        })
    }

    /// A luz sob a mira em `p`: o primeiro ponto LT, LP ou AR entre as entidades da vista gerada. Imita
    /// `objeto_do_modelo_em` (selecionar.rs), mas acha só luzes.
    pub(super) fn luz_em(&mut self, mundo: &Mundo<'_>, p: Ponto2D) -> Option<Id<Ponto>> {
        self.ponto_em(mundo, p, e_luz)
    }

    /// O ponto sob a mira em `p` que passa em `aceita` (E6b: o Ligar aceita outros tipos). Mesma busca
    /// da luz: a linha do desenho vale primeiro; sem ela, o meio do símbolo circular.
    pub(super) fn ponto_em(
        &mut self,
        mundo: &Mundo<'_>,
        p: Ponto2D,
        aceita: fn(TipoDePonto) -> bool,
    ) -> Option<Id<Ponto>> {
        self.garantir_caches(mundo);
        let (_, v) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())?;
        // A mira (a linha do desenho) vale primeiro; sem luz nela, o meio do símbolo circular.
        let cenario = Cenario::sem_camadas(&v.exibicao);
        cenario
            .candidatas_na_mira(p, self.meio_lado())
            .into_iter()
            .filter_map(|id| v.objetos.por_entidade.get(&id).copied())
            .filter_map(|uuid| item_do_modelo(mundo.projeto, uuid))
            .find_map(|item| match item {
                Item::Ponto(id) => mundo
                    .projeto
                    .pontos()
                    .obter(id)
                    .filter(|q| aceita(q.tipo))
                    .map(|_| id),
                _ => None,
            })
            .or_else(|| luz_pelo_meio_do_simbolo(v, mundo.projeto, p, aceita))
    }

    /// As conferências do seletor (planta na tela e instalação Luz). O começo e o clique usam as mesmas
    /// mensagens.
    pub(super) fn conferir_planta_e_luz(&self, projeto: &Projeto) -> Result<(), String> {
        if self.escopo_da_tela().is_none() {
            return Err("Escolha a Planta no seletor para ligar as luzes às teclas.".to_owned());
        }
        if self.instalacoes(projeto) != InstalacoesNaPlanta::Luz {
            return Err("Escolha Luz em Instalações para ligar luzes às teclas.".to_owned());
        }
        Ok(())
    }

    /// Grava a tecla que vale agora (sem pedir: quem chama decide se refaz o pedido).
    fn gravar_tecla(&mut self, tecla: Option<String>) {
        if let Some(c) = self.comanda.as_mut() {
            c.tecla = tecla;
        }
    }

    /// Põe a tecla em vigor em dia com o interruptor: tecla cuja letra ele não tem vira `None`; `None` com 3
    /// teclas vira a primeira. Devolve se a tecla mudou; quem chama refaz o pedido (E5b, rodada 3).
    pub(super) fn ajustar_tecla_da_comanda(&mut self, projeto: &Projeto) -> bool {
        if self.comando_ativo() != Some(Verbo::Comanda) {
            return false;
        }
        let Some(c) = self.comanda.clone() else {
            return false;
        };
        let Some(inter) = projeto.pontos().obter(c.interruptor) else {
            return false;
        };
        let nova = match c.tecla.clone() {
            Some(t) if !inter.comandos.contains(&t) => None,
            None if inter.comandos.len() >= 3 => inter.comandos.first().cloned(),
            outra => outra,
        };
        if nova == c.tecla {
            return false;
        }
        self.gravar_tecla(nova);
        true
    }

    /// Um clique com a Comanda: a luz sob a mira liga à tecla que vale. Um passo por clique que muda algo.
    /// Se o seletor mudou ou o interruptor sumiu (ou deixou de ser interruptor, ou está a demolir), nada grava:
    /// o comando segue no seletor trocado e termina no interruptor sumido.
    pub(super) fn clicar_na_comanda(&mut self, mundo: &mut Mundo<'_>, clique: Ponto2D) {
        let Some(estado) = self.comanda.clone() else {
            self.linha.erro("Clique numa luz.");
            return;
        };
        if let Err(msg) = self.conferir_planta_e_luz(mundo.projeto) {
            self.linha.erro(msg);
            return;
        }
        match mundo.projeto.pontos().obter(estado.interruptor) {
            None => {
                self.linha.erro("Esse interruptor não existe mais.");
                self.terminar(false);
                return;
            }
            Some(p) if !interruptor_valido(p) => {
                self.linha
                    .erro("Selecione um interruptor e chame Comanda de novo.");
                self.terminar(false);
                return;
            }
            Some(_) => {}
        }
        self.ajustar_tecla_da_comanda(mundo.projeto);
        let Some(luz) = self.luz_em(mundo, clique) else {
            self.linha.erro("Clique numa luz.");
            return;
        };
        let tecla_atual = self.comanda.as_ref().and_then(|c| c.tecla.clone());
        let efeito = match comandar(
            mundo.projeto,
            estado.interruptor,
            tecla_atual.as_deref(),
            luz,
        ) {
            Ok(efeito) => efeito,
            Err(msg) => {
                self.linha.erro(msg);
                return;
            }
        };
        let gravou = mundo.transacao(
            "Comanda",
            |tx: &mut modelo::Tx<'_>| -> Result<(), modelo::Erro> {
                if let Some(letras) = &efeito.interruptor {
                    tx.alterar(estado.interruptor, |p| p.comandos = letras.clone())?;
                }
                if let Some(letras) = &efeito.luz {
                    tx.alterar(luz, |p| p.comandos = letras.clone())?;
                }
                Ok(())
            },
        );
        if let Err(erro) = gravou {
            self.linha.erro(erro);
            return;
        }
        self.mudancas += 1;
        let topo = mundo.historico.id_do_topo();
        if let Some(maq) = self.maquina.as_mut() {
            maq.contar_gravada(topo);
        }
        if let Some(c) = self.comanda.as_mut() {
            c.tecla = efeito.tecla.clone();
        }
        self.linha.info(efeito.mensagem);
        self.ajustar_tecla_da_comanda(mundo.projeto);
    }

    /// A opção `Tecla` da Comanda: a letra, `N` ou `NOVA`. Texto que o interruptor não aceita é recusado e o
    /// pedido volta.
    pub(super) fn escolher_tecla_texto(&mut self, mundo: &Mundo<'_>, texto: &str) {
        // Texto vazio mantém a tecla atual, sem erro. O pedido sai uma vez, pelo `processar_saida`.
        if texto.trim().is_empty() {
            return;
        }
        let Some(estado) = self.comanda.clone() else {
            return;
        };
        match tecla_do_texto(mundo.projeto, estado.interruptor, texto) {
            Ok(tecla) => self.gravar_tecla(tecla),
            Err(msg) => self.linha.erro(msg),
        }
    }
}

/// O meio do símbolo de luz: o anel circular de 16 segmentos de uma luz visível na vista (LT, LP
/// ou AR) que contém o clique. Com mais de um, vale o de centro mais perto; no empate, o de menor
/// id. Só lê a vista gerada: a seleção e o desenho não mudam.
fn luz_pelo_meio_do_simbolo(
    v: &VistaGeradaPronta,
    projeto: &Projeto,
    p: Ponto2D,
    aceita: fn(TipoDePonto) -> bool,
) -> Option<Id<Ponto>> {
    let mut segmentos: BTreeMap<Id<Entidade2D>, Vec<Ponto2D>> = BTreeMap::new();
    for pr in &v.exibicao.primitivas {
        if let (Some(origem), FormaPrimitiva::Segmento { a, b }) = (pr.origem, &pr.forma) {
            let pontos = segmentos.entry(origem).or_default();
            pontos.push(*a);
            pontos.push(*b);
        }
    }
    let mut melhor: Option<(f64, Id<Ponto>)> = None;
    for (origem, pontos) in &segmentos {
        let Some(&uuid) = v.objetos.por_entidade.get(origem) else {
            continue;
        };
        let Some(Item::Ponto(id)) = item_do_modelo(projeto, uuid) else {
            continue;
        };
        if !projeto.pontos().obter(id).is_some_and(|q| aceita(q.tipo)) {
            continue;
        }
        let Some((centro, raio)) = anel_circular(pontos) else {
            continue;
        };
        let d = distancia(centro, p);
        if d > raio {
            continue;
        }
        if melhor.is_none_or(|(md, mid)| d < md || (d == md && id < mid)) {
            melhor = Some((d, id));
        }
    }
    melhor.map(|(_, id)| id)
}

/// Centro e raio de um símbolo circular: 16 segmentos (32 extremidades) com todas as extremidades à
/// mesma distância do centro. Outra forma não é símbolo de luz.
fn anel_circular(extremidades: &[Ponto2D]) -> Option<(Ponto2D, f64)> {
    if extremidades.len() != 32 {
        return None;
    }
    let n = extremidades.len() as f64;
    let cx = extremidades.iter().map(|q| q.x).sum::<f64>() / n;
    let cy = extremidades.iter().map(|q| q.y).sum::<f64>() / n;
    let centro = Ponto2D::novo(cx, cy);
    let raio = extremidades
        .iter()
        .map(|q| distancia(centro, *q))
        .sum::<f64>()
        / n;
    let tolerancia = 1e-6 * raio.max(1.0);
    if raio <= 0.0
        || extremidades
            .iter()
            .any(|q| (distancia(centro, *q) - raio).abs() > tolerancia)
    {
        return None;
    }
    Some((centro, raio))
}

fn distancia(a: Ponto2D, b: Ponto2D) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}
