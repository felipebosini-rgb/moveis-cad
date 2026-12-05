//! Aparar (`TR`, `TRIM`) e estender (`EX`, `EXTEND`).
//!
//! O aparar corta o objeto no trecho clicado, entre as interseções com as arestas de corte; o
//! estender leva a ponta mais perto do clique até a aresta mais próxima. **Shift** troca um pelo
//! outro (E11 e E12): `aparar` com `shift` estende, `estender` com `shift` apara.
//!
//! # Regras
//!
//! - **Modo rápido** ([`Arestas::Todas`], o padrão): todo objeto visível da mesma lista (o modelo,
//!   ou a mesma folha) corta. **Modo com arestas** ([`Arestas::Lista`]): só os `Id` dados.
//! - Aparam-se **linha, arco, círculo e polilinha** (aberta ou fechada). **Hachura não** (seria
//!   aparar o preenchimento; ver o rastreio, "não portado"), nem texto, bloco ou cota. Cortam as
//!   mesmas quatro formas; **bloco não corta** (o AutoCAD deixa; aqui não, decisão 12) e a
//!   polilinha corta como o conjunto dos trechos dela.
//! - **Camada**: o objeto de camada **travada** não é aparado nem estendido (E16: recusa, o
//!   documento fica igual) mas **serve de aresta** (o AutoCAD também deixa: a aresta não muda);
//!   desligada e congelada não se alteram e **não cortam**.
//! - O objeto **não corta a si mesmo** (um círculo não é aresta de si; uma polilinha que se cruza
//!   não se apara nela mesma).
//! - **Aresta estendida** (`arestas_estendidas`): a reta vale como infinita e o arco como
//!   círculo inteiro, como a opção Aresta do AutoCAD.
//! - O círculo precisa de **duas** interseções ou mais; o resultado é um **arco** (o mesmo `Id`).
//!   Linha cortada no meio vira duas linhas (a primeira fica com o `Id`; a outra é nova e entra
//!   logo depois). Polilinha fechada cortada vira polilinha aberta. As larguras dos vértices da
//!   polilinha **não** são preservadas no aparar (viram 0).
//! - Vários objetos de uma vez (cerca, cruzamento): as arestas são as da geometria **de antes**
//!   de todos (um objeto aparado no mesmo comando não vira aresta nova dos outros).
//! - Cada comando é **um passo** de desfazer (E13); a cota ligada a uma ponta que mudou acompanha.
//!
//! # Custo
//!
//! O modo rápido faz uma passada pelas entidades da lista (caixas), constrói as curvas só das
//! que tocam a caixa dos alvos, e com mais de um alvo usa uma grade de caixas **das arestas**: o
//! custo é `O(n)` mais `O(alvos x vizinhas)`, nunca `O(n^2)` na seleção típica (medido no
//! rastreio). A caixa de busca do aparar é a do alvo; a do estender inclui o **prolongamento** da
//! ponta (a semirreta até a borda da grade, ou o círculo do arco), porque o limite fica além do
//! alvo. O resultado é o mesmo do caminho de um alvo só (teste diferencial).

use std::collections::{HashMap, HashSet};

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Ponto2D};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::{IndiceEntidades, ListaRef};

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, Situacao, efetivar, resolver_alvos};
use super::geo::{
    Caminho, Curva, Elevacao, Origem, Trecho, angulo, bojo_de, caixa_da_forma, ccw,
    cortes_do_caminho, dist, finito, interseccoes, normalizar_cortes, p,
};

/// De onde vêm as arestas de corte (ou os limites do estender).
#[derive(Clone, Copy, Debug)]
pub enum Arestas<'a> {
    /// Modo rápido: todo objeto visível corta.
    Todas,
    /// Modo padrão: só estes.
    Lista(&'a [Id<Entidade2D>]),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Acao {
    Aparar,
    Estender,
}

/// Apara os `alvos` (cada um com o ponto clicado, que escolhe o trecho a tirar). Com `shift`, em
/// vez de aparar, **estende** (E12). `arestas_estendidas`: a opção Aresta.
pub fn aparar(
    documento: &mut Documento2D,
    arestas: Arestas<'_>,
    alvos: &[(Id<Entidade2D>, Ponto2D)],
    shift: bool,
    arestas_estendidas: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let acao = if shift { Acao::Estender } else { Acao::Aparar };
    cortar_ou_estender(documento, arestas, alvos, acao, arestas_estendidas, ctx)
}

/// Estende os `alvos` (a ponta mais perto do clique) até a aresta (limite) mais próxima. Com
/// `shift`, **apara**.
pub fn estender(
    documento: &mut Documento2D,
    limites: Arestas<'_>,
    alvos: &[(Id<Entidade2D>, Ponto2D)],
    shift: bool,
    limites_estendidos: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let acao = if shift { Acao::Aparar } else { Acao::Estender };
    cortar_ou_estender(documento, limites, alvos, acao, limites_estendidos, ctx)
}

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// Uma aresta: as curvas dos trechos e a caixa.
struct Aresta {
    curvas: Vec<Curva>,
    caixa: (Ponto2D, Ponto2D),
}

fn caixas_se_tocam(a: (Ponto2D, Ponto2D), b: (Ponto2D, Ponto2D), folga: f64) -> bool {
    a.0.x <= b.1.x + folga
        && b.0.x <= a.1.x + folga
        && a.0.y <= b.1.y + folga
        && b.0.y <= a.1.y + folga
}

/// A caixa de uma entidade que pode ser aresta (linha, arco, círculo, polilinha), sem montar o
/// caminho nos casos simples.
fn caixa_de_aresta(f: &Forma2D) -> Option<(Ponto2D, Ponto2D)> {
    match f {
        Forma2D::Linha(l) => {
            let (a, b) = (p(l.inicio.x, l.inicio.y), p(l.fim.x, l.fim.y));
            (finito(a) && finito(b))
                .then(|| (p(a.x.min(b.x), a.y.min(b.y)), p(a.x.max(b.x), a.y.max(b.y))))
        }
        Forma2D::Circulo(c) => {
            let ok = c.raio.is_finite()
                && c.raio > 0.0
                && c.centro.x.is_finite()
                && c.centro.y.is_finite();
            ok.then(|| {
                (
                    p(c.centro.x - c.raio, c.centro.y - c.raio),
                    p(c.centro.x + c.raio, c.centro.y + c.raio),
                )
            })
        }
        Forma2D::Arco(a) => {
            let ok = a.raio.is_finite()
                && a.raio > 0.0
                && a.centro.x.is_finite()
                && a.centro.y.is_finite();
            ok.then(|| {
                (
                    p(a.centro.x - a.raio, a.centro.y - a.raio),
                    p(a.centro.x + a.raio, a.centro.y + a.raio),
                )
            })
        }
        Forma2D::Polilinha(_) => caixa_da_forma(f),
        _ => None,
    }
}

fn arestas_da_entidade(e: &Entidade2D) -> Option<Aresta> {
    let (cam, _) = Caminho::de_forma(&e.forma)?;
    let caixa = cam.caixa()?;
    let curvas: Vec<Curva> = cam.trechos.iter().filter_map(Curva::de_trecho).collect();
    (!curvas.is_empty()).then_some(Aresta { curvas, caixa })
}

/// Grade de caixas para achar as arestas vizinhas de um alvo sem varrer todas.
struct Grade {
    /// A caixa que contém todas as arestas indexadas.
    min: Ponto2D,
    max: Ponto2D,
    celula: f64,
    celulas: HashMap<(i64, i64), Vec<u32>>,
    grandes: Vec<u32>,
    total: usize,
}

impl Grade {
    fn nova(caixas: &[(Ponto2D, Ponto2D)]) -> Self {
        let mut min = p(f64::INFINITY, f64::INFINITY);
        let mut max = p(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for c in caixas {
            min = p(min.x.min(c.0.x), min.y.min(c.0.y));
            max = p(max.x.max(c.1.x), max.y.max(c.1.y));
        }
        let lado = (max.x - min.x).max(max.y - min.y);
        let celula = (2.0 * lado / (caixas.len() as f64).sqrt().max(1.0)).max(1e-9 * lado.max(1.0));
        let mut g = Grade {
            min,
            max,
            celula: if celula.is_finite() && celula > 0.0 {
                celula
            } else {
                1.0
            },
            celulas: HashMap::new(),
            grandes: Vec::new(),
            total: caixas.len(),
        };
        for (k, c) in caixas.iter().enumerate() {
            let ((i0, j0), (i1, j1)) = g.faixa(*c);
            if (i1 - i0 + 1).saturating_mul(j1 - j0 + 1) > 64 {
                g.grandes.push(k as u32);
                continue;
            }
            for i in i0..=i1 {
                for j in j0..=j1 {
                    g.celulas.entry((i, j)).or_default().push(k as u32);
                }
            }
        }
        g
    }

    fn faixa(&self, c: (Ponto2D, Ponto2D)) -> ((i64, i64), (i64, i64)) {
        let f = |v: f64| (v / self.celula).floor().clamp(-1e15, 1e15) as i64;
        ((f(c.0.x), f(c.0.y)), (f(c.1.x), f(c.1.y)))
    }

    /// Os índices das arestas cujas células tocam a caixa (sem repetir, em ordem).
    fn vizinhas(&self, c: (Ponto2D, Ponto2D)) -> Vec<u32> {
        let ((i0, j0), (i1, j1)) = self.faixa(c);
        let n = (i1 - i0 + 1).saturating_mul(j1 - j0 + 1);
        if n > 4096 {
            return (0..self.total as u32).collect();
        }
        let mut v: Vec<u32> = self.grandes.clone();
        for i in i0..=i1 {
            for j in j0..=j1 {
                if let Some(l) = self.celulas.get(&(i, j)) {
                    v.extend_from_slice(l);
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Onde procurar as arestas do `alvo` na grade.
enum Busca {
    /// Uma caixa só: a do alvo (aparar), ou o círculo do arco que se estende.
    Caixa((Ponto2D, Ponto2D)),
    /// Estender uma reta: a ponta e o prolongamento (a semirreta) até a borda da grade. Procura-se
    /// por trechos crescentes dela, parando assim que o limite achado cabe no trecho já visto,
    /// então o custo é o da distância até o limite, não o da grade inteira.
    Prolongamento {
        caixa: (Ponto2D, Ponto2D),
        ponta: Ponto2D,
        no_fim: bool,
        direcao: (f64, f64),
        alcance: f64,
    },
}

/// Como procurar as arestas do `alvo`:
///
/// - **Aparar** (sem arestas estendidas): só corta o que toca o alvo, então a caixa do alvo.
/// - **Estender**: o limite fica **além** da ponta, fora da caixa do alvo (antes da revisão do PR
///   38, B2, a busca usava só a caixa do alvo e deixava de achar a parede, ou parava numa aresta
///   mais longe). Reta: o prolongamento da ponta até a borda da grade; arco: o círculo inteiro.
///   Uma aresta que o prolongamento cruza tem a caixa naquele ponto, então as células dele a
///   trazem.
fn busca_do_alvo(alvo: &Alvo, acao: Acao, grade: &Grade) -> Option<Busca> {
    let caixa = alvo.caminho.caixa()?;
    if acao == Acao::Aparar {
        return Some(Busca::Caixa(caixa));
    }
    let cam = &alvo.caminho;
    let (ini, fim) = (cam.inicio()?, cam.fim()?);
    let no_fim = dist(alvo.clique, fim) < dist(alvo.clique, ini);
    let t = cam.trechos[if no_fim { cam.n() - 1 } else { 0 }];
    if let Some(a) = t.arco() {
        let c = (p(a.c.x - a.r, a.c.y - a.r), p(a.c.x + a.r, a.c.y + a.r));
        return Some(Busca::Caixa(uniao_de_caixas(caixa, c)));
    }
    let (ponta, de) = if no_fim { (t.b, t.a) } else { (t.a, t.b) };
    let (dx, dy) = (ponta.x - de.x, ponta.y - de.y);
    let l = dx.hypot(dy);
    if !(l > 0.0 && l.is_finite()) {
        return Some(Busca::Caixa(caixa));
    }
    let (ux, uy) = (dx / l, dy / l);
    let saida = |u: f64, o: f64, lo: f64, hi: f64| {
        if u > 0.0 {
            (hi - o) / u
        } else if u < 0.0 {
            (lo - o) / u
        } else {
            f64::INFINITY
        }
    };
    let alcance = saida(ux, ponta.x, grade.min.x, grade.max.x)
        .min(saida(uy, ponta.y, grade.min.y, grade.max.y))
        .max(0.0);
    if !alcance.is_finite() {
        return Some(Busca::Caixa(caixa));
    }
    let folga = 1e-9 * grade.max.x.abs().max(grade.max.y.abs()).max(1.0);
    Some(Busca::Prolongamento {
        caixa,
        ponta,
        no_fim,
        direcao: (ux, uy),
        alcance: alcance + folga,
    })
}

fn uniao_de_caixas(a: (Ponto2D, Ponto2D), b: (Ponto2D, Ponto2D)) -> (Ponto2D, Ponto2D) {
    (
        p(a.0.x.min(b.0.x), a.0.y.min(b.0.y)),
        p(a.1.x.max(b.1.x), a.1.y.max(b.1.y)),
    )
}

/// A caixa do alvo mais os primeiros `comprimento` do prolongamento da ponta.
fn caixa_do_prolongamento(
    caixa: (Ponto2D, Ponto2D),
    ponta: Ponto2D,
    direcao: (f64, f64),
    comprimento: f64,
) -> (Ponto2D, Ponto2D) {
    let longe = p(
        ponta.x + direcao.0 * comprimento,
        ponta.y + direcao.1 * comprimento,
    );
    let rastro = (
        p(ponta.x.min(longe.x), ponta.y.min(longe.y)),
        p(ponta.x.max(longe.x), ponta.y.max(longe.y)),
    );
    uniao_de_caixas(caixa, rastro)
}

/// O quanto a `ponta` (o fim, se `no_fim`) andou no caminho estendido.
fn extensao_feita(pedacos: &[Caminho], ponta: Ponto2D, no_fim: bool) -> f64 {
    pedacos
        .first()
        .and_then(|c| if no_fim { c.fim() } else { c.inicio() })
        .map_or(0.0, |q| dist(q, ponta))
}

struct Alvo {
    id: Id<Entidade2D>,
    clique: Ponto2D,
    lista: ListaRef,
    caminho: Caminho,
    origem: Origem,
}

fn cortar_ou_estender(
    documento: &mut Documento2D,
    arestas: Arestas<'_>,
    alvos: &[(Id<Entidade2D>, Ponto2D)],
    acao: Acao,
    estendidas: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if alvos.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    if alvos.iter().any(|(_, q)| !finito(*q)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let ids: Vec<Id<Entidade2D>> = alvos.iter().map(|(id, _)| *id).collect();
    let resolvidos = resolver_alvos(documento, &indice, &regras, &ids, true);
    if resolvidos.esta_vazio() {
        return ResultadoEdicao::recusado(resolvidos.recusa());
    }
    let cliques: HashMap<Id<Entidade2D>, Ponto2D> = alvos.iter().rev().copied().collect();

    // Os alvos: só os que têm caminho (linha, arco, círculo, polilinha) no plano XY.
    let mut lista_de_alvos: Vec<Alvo> = Vec::new();
    let mut motivos: Vec<String> = Vec::new();
    let mut primeiro_motivo: Option<MotivoDeComando> = None;
    let mut registrar = |m: MotivoDeComando, texto: String, motivos: &mut Vec<String>| {
        motivos.push(texto);
        primeiro_motivo.get_or_insert(m);
    };
    for (id, lista) in &resolvidos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        if !no_plano(e) {
            registrar(
                MotivoDeComando::ForaDoPlano,
                format!("{}: fora do plano XY.", e.nome_dxf()),
                &mut motivos,
            );
            continue;
        }
        let Some((caminho, origem)) = Caminho::de_forma(&e.forma) else {
            let m = if matches!(
                e.forma,
                Forma2D::Linha(_) | Forma2D::Arco(_) | Forma2D::Circulo(_) | Forma2D::Polilinha(_)
            ) {
                MotivoDeComando::GeometriaDegenerada
            } else {
                MotivoDeComando::TipoNaoSuportado {
                    tipo: e.nome_dxf().to_owned(),
                    comando: if acao == Acao::Aparar {
                        "aparar"
                    } else {
                        "estender"
                    },
                }
            };
            registrar(m.clone(), m.to_string(), &mut motivos);
            continue;
        };
        lista_de_alvos.push(Alvo {
            id: *id,
            clique: cliques[id],
            lista: *lista,
            caminho,
            origem,
        });
    }
    if lista_de_alvos.is_empty() {
        let mut r = recusa(primeiro_motivo.unwrap_or(MotivoDeComando::GeometriaDegenerada));
        for m in motivos {
            r.avisar(m);
        }
        return r;
    }

    // As arestas, por lista (os alvos de uma folha cortam com a folha).
    let mut arestas_por_lista: HashMap<ListaRef, Vec<(Id<Entidade2D>, Aresta)>> = HashMap::new();
    let mut listas: Vec<ListaRef> = lista_de_alvos.iter().map(|a| a.lista).collect();
    listas.sort_by_key(|l| match l {
        ListaRef::Modelo => (0, 0),
        ListaRef::Folha(n) => (1, *n),
        ListaRef::Bloco(n) => (2, *n),
    });
    listas.dedup();
    for lista in listas {
        let Some(entidades) = lista.em(documento) else {
            continue;
        };
        // A região onde as arestas importam: a união das caixas dos alvos (tudo, se as arestas
        // são estendidas).
        let regiao = if estendidas || acao == Acao::Estender {
            None
        } else {
            let mut u: Option<(Ponto2D, Ponto2D)> = None;
            for a in lista_de_alvos.iter().filter(|a| a.lista == lista) {
                if let Some(c) = a.caminho.caixa() {
                    u = Some(match u {
                        None => c,
                        Some(v) => (
                            p(v.0.x.min(c.0.x), v.0.y.min(c.0.y)),
                            p(v.1.x.max(c.1.x), v.1.y.max(c.1.y)),
                        ),
                    });
                }
            }
            u
        };
        let mut v: Vec<(Id<Entidade2D>, Aresta)> = Vec::new();
        let permitido: Option<HashSet<Id<Entidade2D>>> = match arestas {
            Arestas::Todas => None,
            Arestas::Lista(l) => Some(l.iter().copied().collect()),
        };
        for e in entidades {
            if let Some(ok) = &permitido
                && !ok.contains(&e.id)
            {
                continue;
            }
            if !matches!(
                e.forma,
                Forma2D::Linha(_) | Forma2D::Arco(_) | Forma2D::Circulo(_) | Forma2D::Polilinha(_)
            ) || !no_plano(e)
            {
                continue;
            }
            // Desligada e congelada não cortam; a travada corta.
            if matches!(regras.situacao(e), Situacao::Oculta(_)) {
                continue;
            }
            if let (Some(r), Some(c)) = (regiao, caixa_de_aresta(&e.forma))
                && !caixas_se_tocam(r, c, 1e-9 * r.1.x.abs().max(r.1.y.abs()).max(1.0))
            {
                continue;
            }
            if let Some(a) = arestas_da_entidade(e) {
                v.push((e.id, a));
            }
        }
        arestas_por_lista.insert(lista, v);
    }
    // Sem nenhuma aresta que não seja o próprio alvo.
    let ha_aresta = arestas_por_lista
        .values()
        .flatten()
        .any(|(id, _)| lista_de_alvos.iter().any(|a| a.id != *id));
    if !ha_aresta {
        return recusa(MotivoDeComando::SemArestas);
    }
    let grades: HashMap<ListaRef, Grade> = if lista_de_alvos.len() > 4 && !estendidas {
        arestas_por_lista
            .iter()
            .map(|(l, v)| {
                let caixas: Vec<(Ponto2D, Ponto2D)> = v.iter().map(|(_, a)| a.caixa).collect();
                (*l, Grade::nova(&caixas))
            })
            .collect()
    } else {
        HashMap::new()
    };

    let mut plano = Plano::default();
    let mut feitos = 0usize;
    for alvo in &lista_de_alvos {
        let todas = &arestas_por_lista[&alvo.lista];
        let busca = grades
            .get(&alvo.lista)
            .and_then(|g| busca_do_alvo(alvo, acao, g).map(|b| (g, b)))
            .filter(|_| !estendidas);
        let da_grade = |g: &Grade, caixa| -> Vec<&Aresta> {
            g.vizinhas(caixa)
                .into_iter()
                .filter_map(|k| todas.get(k as usize))
                .filter(|(id, _)| *id != alvo.id)
                .map(|(_, a)| a)
                .collect()
        };
        let resultado = match busca {
            Some((g, Busca::Caixa(c))) => {
                let candidatas = da_grade(g, c);
                executar(acao, alvo, &candidatas, estendidas)
            }
            Some((
                g,
                Busca::Prolongamento {
                    caixa,
                    ponta,
                    no_fim,
                    direcao,
                    alcance,
                },
            )) => {
                // Trechos do prolongamento cada vez maiores; o primeiro que traz um limite já
                // dentro do trecho visto vale (nada mais perto está fora dele).
                let mut passo = g.celula.max(1e-9);
                loop {
                    let comprimento = passo.min(alcance);
                    let c = caixa_do_prolongamento(caixa, ponta, direcao, comprimento);
                    let candidatas = da_grade(g, c);
                    let r = executar(acao, alvo, &candidatas, estendidas);
                    let dentro = r.as_ref().is_ok_and(|p| {
                        extensao_feita(p, ponta, no_fim) <= comprimento - 1e-9 * alcance.max(1.0)
                    });
                    if dentro || comprimento >= alcance {
                        break r;
                    }
                    passo *= 4.0;
                }
            }
            None => {
                let candidatas: Vec<&Aresta> = todas
                    .iter()
                    .filter(|(id, _)| *id != alvo.id)
                    .map(|(_, a)| a)
                    .collect();
                executar(acao, alvo, &candidatas, estendidas)
            }
        };
        match resultado {
            Ok(pedacos) => {
                let Some(antes) = indice.entidade(documento, alvo.id) else {
                    continue;
                };
                let modelo_poli = match &antes.forma {
                    Forma2D::Polilinha(pl) => Some(pl),
                    _ => None,
                };
                let z = Elevacao::da_forma(&antes.forma);
                let formas: Vec<Forma2D> = pedacos
                    .iter()
                    .filter_map(|c| c.para_forma(alvo.origem, modelo_poli, &z))
                    .collect();
                if formas.is_empty() {
                    // Não sobrou nada: o objeto sai.
                    plano.expandir(alvo.id, Vec::new());
                } else {
                    let mut it = formas.into_iter();
                    let primeira = it.next().expect("há uma forma");
                    let mut depois = antes.clone();
                    depois.forma = primeira;
                    let extras: Vec<Entidade2D> = it
                        .map(|f| Entidade2D::com_propriedades(f, antes.comuns.clone()))
                        .collect();
                    plano.trocar_com_extras(antes, depois, extras);
                }
                feitos += 1;
            }
            Err(m) => {
                motivos.push(format!(
                    "{}: {m}",
                    nome_do_alvo(documento, &indice, alvo.id)
                ));
                primeiro_motivo.get_or_insert(m);
            }
        }
    }
    drop(indice);
    if feitos == 0 {
        let mut r = recusa(primeiro_motivo.unwrap_or(MotivoDeComando::PontoSemTrecho));
        for m in motivos {
            r.avisar(m);
        }
        return r;
    }
    for m in motivos {
        plano.avisar(m);
    }
    let mut r = efetivar(documento, plano, ctx, true);
    if r.mudou {
        resolvidos.avisar(&mut r);
    }
    r
}

fn executar(
    acao: Acao,
    alvo: &Alvo,
    candidatas: &[&Aresta],
    estendidas: bool,
) -> Result<Vec<Caminho>, MotivoDeComando> {
    match acao {
        Acao::Aparar => aparar_alvo(alvo, candidatas, estendidas),
        Acao::Estender => estender_alvo(alvo, candidatas, estendidas),
    }
}

fn nome_do_alvo(documento: &Documento2D, indice: &IndiceEntidades, id: Id<Entidade2D>) -> String {
    indice
        .entidade(documento, id)
        .map_or_else(|| "objeto".to_owned(), |e| e.nome_dxf().to_owned())
}

// ---------------------------------------------------------------------------------------
// Aparar
// ---------------------------------------------------------------------------------------

fn cortes_com(alvo: &Caminho, arestas: &[&Aresta], estendidas: bool) -> Vec<f64> {
    let mut cortes: Vec<f64> = Vec::new();
    let caixa = alvo.caixa();
    for a in arestas {
        if !estendidas
            && let Some(c) = caixa
            && !caixas_se_tocam(c, a.caixa, 1e-9 * c.1.x.abs().max(c.1.y.abs()).max(1.0))
        {
            continue;
        }
        for curva in &a.curvas {
            cortes.extend(cortes_do_caminho(alvo, curva, estendidas));
        }
    }
    normalizar_cortes(cortes, alvo.n(), alvo.fechado)
}

fn aparar_alvo(
    alvo: &Alvo,
    arestas: &[&Aresta],
    estendidas: bool,
) -> Result<Vec<Caminho>, MotivoDeComando> {
    let cam = &alvo.caminho;
    let n = cam.n() as f64;
    let mut cortes = cortes_com(cam, arestas, estendidas);
    let (s_click, _, _) = cam
        .mais_proximo(alvo.clique)
        .ok_or(MotivoDeComando::PontoSemTrecho)?;
    if !cam.fechado {
        cortes.retain(|s| *s > 1e-9 && *s < n - 1e-9);
    }
    if cortes.is_empty() || (cam.fechado && cortes.len() < 2) {
        return Err(MotivoDeComando::SemInterseccao { aparar: true });
    }
    if cam.fechado {
        // O intervalo [c_j, c_{j+1}) que contém o clique (o último dá a volta).
        let m = cortes.len();
        let j = cortes
            .iter()
            .rposition(|c| *c <= s_click + 1e-12)
            .unwrap_or(m - 1);
        let lo = cortes[j];
        let hi = if j + 1 < m {
            cortes[j + 1]
        } else {
            cortes[0] + n
        };
        let resto = cam.extrair(hi, lo + n);
        Ok(vec![resto])
    } else {
        let mut limites = vec![0.0];
        limites.extend(cortes);
        limites.push(n);
        let k = limites
            .windows(2)
            .position(|w| s_click >= w[0] - 1e-12 && s_click <= w[1] + 1e-12)
            .ok_or(MotivoDeComando::PontoSemTrecho)?;
        let mut pedacos: Vec<Caminho> = Vec::new();
        if k > 0 {
            pedacos.push(cam.extrair(0.0, limites[k]));
        }
        if k + 2 < limites.len() {
            pedacos.push(cam.extrair(limites[k + 1], n));
        }
        pedacos.retain(|c| !c.trechos.is_empty());
        Ok(pedacos)
    }
}

// ---------------------------------------------------------------------------------------
// Estender
// ---------------------------------------------------------------------------------------

/// O que falta para alcançar `q` seguindo o trecho para além do fim (ou antes do começo): o
/// comprimento a mais (reto) ou o ângulo a mais (arco, em rad), se `q` está mesmo além.
fn alem_do_trecho(t: &Trecho, q: Ponto2D, no_fim: bool) -> Option<f64> {
    match t.arco() {
        None => {
            let f = t.fracao_de(q);
            let l = t.corda();
            if no_fim {
                (f > 1.0 + 1e-9).then_some((f - 1.0) * l)
            } else {
                (f < -1e-9).then_some(-f * l)
            }
        }
        Some(a) => {
            let aq = angulo(a.c, q);
            // O sentido da viagem do ponto de partida (o fim, ou o começo andando para trás).
            let anti = (t.bojo > 0.0) == no_fim;
            let ref_ang = if no_fim {
                angulo(a.c, t.b)
            } else {
                angulo(a.c, t.a)
            };
            let extra = if anti {
                ccw(ref_ang, aq)
            } else {
                ccw(aq, ref_ang)
            };
            let folga = std::f64::consts::TAU - a.varre;
            (extra > 1e-9 && extra < folga - 1e-9).then_some(extra)
        }
    }
}

/// A semirreta que sai de `ponta` na direção `u` toca a caixa (com a folga da tolerância)? Teste
/// das placas, exato: nunca descarta uma aresta que a semirreta cruza.
fn raio_toca_caixa(ponta: Ponto2D, u: (f64, f64), caixa: (Ponto2D, Ponto2D)) -> bool {
    if !(u.0.is_finite() && u.1.is_finite()) {
        return true;
    }
    let folga = 1e-9
        * caixa
            .1
            .x
            .abs()
            .max(caixa.1.y.abs())
            .max(ponta.x.abs())
            .max(ponta.y.abs())
            .max(1.0);
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (o, d, lo, hi) in [
        (ponta.x, u.0, caixa.0.x - folga, caixa.1.x + folga),
        (ponta.y, u.1, caixa.0.y - folga, caixa.1.y + folga),
    ] {
        if d == 0.0 {
            if o < lo || o > hi {
                return false;
            }
        } else {
            let (a, b) = ((lo - o) / d, (hi - o) / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    // Só vale a frente da ponta (com a folga: o limite pode estar a um fio dela).
    t0 <= t1 && t1 >= -folga
}

fn estender_alvo(
    alvo: &Alvo,
    arestas: &[&Aresta],
    estendidas: bool,
) -> Result<Vec<Caminho>, MotivoDeComando> {
    let cam = &alvo.caminho;
    if cam.fechado {
        return Err(MotivoDeComando::TipoNaoSuportado {
            tipo: "objeto fechado".into(),
            comando: "estender",
        });
    }
    let (Some(ini), Some(fim)) = (cam.inicio(), cam.fim()) else {
        return Err(MotivoDeComando::GeometriaDegenerada);
    };
    let no_fim = dist(alvo.clique, fim) < dist(alvo.clique, ini);
    let k = if no_fim { cam.n() - 1 } else { 0 };
    let t = cam.trechos[k];
    let Some(curva_alvo) = Curva::de_trecho(&t) else {
        return Err(MotivoDeComando::GeometriaDegenerada);
    };
    // A melhor interseção além da ponta: a de menor extensão. Numa reta com limites que não são
    // estendidos, a aresta cuja caixa o prolongamento não toca nem entra na conta.
    let raio = (t.arco().is_none() && !estendidas).then(|| {
        let (ponta, de) = if no_fim { (t.b, t.a) } else { (t.a, t.b) };
        let l = dist(ponta, de);
        (ponta, ((ponta.x - de.x) / l, (ponta.y - de.y) / l))
    });
    let mut melhor: Option<(f64, Ponto2D)> = None;
    for a in arestas {
        if let Some((ponta, u)) = raio
            && !raio_toca_caixa(ponta, u, a.caixa)
        {
            continue;
        }
        for curva in &a.curvas {
            for q in interseccoes(&curva_alvo, curva, true, estendidas) {
                // Só vale a interseção que está de fato na aresta (o alvo é o estendido).
                if let Some(extra) = alem_do_trecho(&t, q, no_fim)
                    && melhor.is_none_or(|(m, _)| extra < m)
                {
                    melhor = Some((extra, q));
                }
            }
        }
    }
    let (_, q) = melhor.ok_or(MotivoDeComando::SemInterseccao { aparar: false })?;
    let novo = match t.arco() {
        None => {
            if no_fim {
                Trecho {
                    a: t.a,
                    b: q,
                    bojo: 0.0,
                }
            } else {
                Trecho {
                    a: q,
                    b: t.b,
                    bojo: 0.0,
                }
            }
        }
        Some(a) => {
            // O ângulo varrido novo: do começo ao fim, no sentido do arco.
            let (de, ate) = if no_fim { (t.a, q) } else { (q, t.b) };
            let ang = |x: Ponto2D| angulo(a.c, x);
            let theta = if t.bojo > 0.0 {
                ccw(ang(de), ang(ate))
            } else {
                -ccw(ang(ate), ang(de))
            };
            let bojo = bojo_de(theta);
            if !bojo.is_finite() || theta.abs() >= std::f64::consts::TAU - 1e-9 {
                return Err(MotivoDeComando::GeometriaDegenerada);
            }
            Trecho {
                a: de,
                b: ate,
                bojo,
            }
        }
    };
    let mut novo_caminho = cam.clone();
    novo_caminho.trechos[k] = novo;
    // O trecho vizinho continua ligado: o ponto novo é só da ponta.
    Ok(vec![novo_caminho])
}
