//! Unir (`J`, `JOIN`): junta linhas, arcos e polilinhas abertas (E4 a E8).
//!
//! # Regras
//!
//! 1. **Linhas colineares** (na mesma reta, com folga ou não) viram **uma linha** que vai do
//!    extremo mais distante de um lado ao do outro (E4, E5).
//! 2. O que resta (linhas, arcos, polilinhas abertas, e as linhas já fundidas) encadeia-se pelos
//!    **extremos que se tocam** (tolerância `1e-9` relativa, no mínimo `1e-9` mm). Num ponto só se
//!    junta quando **exatamente dois** extremos se encontram; num ponto onde três ou mais
//!    chegam (ramificação) nada se junta ali.
//! 3. A cadeia vira, no tipo mais simples: uma **linha**; um **arco** (arcos seguidos do mesmo
//!    círculo) ou um **círculo** (se fecham 360°, E7); senão uma **polilinha** (E6), fechada se
//!    o fim volta ao começo. Larguras de vértices se perdem (a polilinha-modelo é a primeira).
//! 4. O objeto **mais antigo na seleção** guarda o `Id`, a camada e as propriedades; os outros
//!    saem. Camada travada, desligada ou congelada: não entra (aviso).
//! 5. Se nada se junta, recusa com o motivo (`NadaSeUne`): "não se tocam e não são colineares"
//!    (E8), "ramificam", "só um objeto" ou "tipo não suportado".
//!
//! **Não portado**: unir arcos do mesmo círculo **com folga** (o AutoCAD fecha a folga), unir
//! círculos, elipses e splines, e a conversão em polilinha de um objeto só (decisão 11).
//! O custo é `O(n)` com uma tabela por posição (sem comparar todos os pares).

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Polilinha};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::{IndiceEntidades, ListaRef};

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::geo::{Caminho, Elevacao, Origem, Trecho, dist, finito, mesmo_ponto, p, tolerancia};

/// As duas elevações são o mesmo Z único?
fn mesma_elevacao(a: &Elevacao, b: &Elevacao) -> bool {
    match (a.z_unico(), b.z_unico()) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.0),
        _ => a == b,
    }
}

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// Uma peça a unir: um caminho aberto e os `Id` que ele já representa (em ordem de seleção).
struct Peca {
    membros: Vec<Id<Entidade2D>>,
    caminho: Caminho,
}

/// Une os `ids` (ver o módulo).
pub fn unir(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if ids.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, ids, true);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let lista: ListaRef = alvos.ids[0].1;
    let mut avisos: Vec<String> = Vec::new();
    let mut pecas: Vec<Peca> = Vec::new();
    let mut linhas: Vec<(Id<Entidade2D>, Caminho)> = Vec::new();
    let mut modelo_poli: Option<Polilinha> = None;
    let mut ignorados_tipo: Vec<String> = Vec::new();
    let mut outra_lista = 0usize;
    for (id, l) in &alvos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        if *l != lista {
            outra_lista += 1;
            continue;
        }
        if !no_plano(e) {
            ignorados_tipo.push(format!("{} (fora do plano)", e.nome_dxf()));
            continue;
        }
        let ok = matches!(
            e.forma,
            Forma2D::Linha(_) | Forma2D::Arco(_) | Forma2D::Polilinha(_)
        );
        let Some((c, _)) = ok.then(|| Caminho::de_forma(&e.forma)).flatten() else {
            ignorados_tipo.push(e.nome_dxf().to_owned());
            continue;
        };
        if c.fechado {
            ignorados_tipo.push(format!("{} fechado", e.nome_dxf()));
            continue;
        }
        if let Forma2D::Polilinha(pl) = &e.forma
            && modelo_poli.is_none()
        {
            modelo_poli = Some(pl.clone());
        }
        match &e.forma {
            Forma2D::Linha(_) => linhas.push((*id, c)),
            _ => pecas.push(Peca {
                membros: vec![*id],
                caminho: c,
            }),
        }
    }
    if outra_lista > 0 {
        avisos.push(format!(
            "{outra_lista} objeto(s) de outro espaço (modelo ou folha) foram ignorados."
        ));
    }
    ignorados_tipo.sort();
    ignorados_tipo.dedup();
    if !ignorados_tipo.is_empty() {
        avisos.push(format!("Não se unem: {}.", ignorados_tipo.join(", ")));
    }

    // 1. Linhas colineares.
    for g in agrupar_colineares(&linhas) {
        let membros: Vec<Id<Entidade2D>> = g.iter().map(|k| linhas[*k].0).collect();
        let caminho = fundir_linhas(&g.iter().map(|k| &linhas[*k].1).collect::<Vec<_>>());
        pecas.push(Peca { membros, caminho });
    }
    // A ordem das peças é a da seleção (pelo primeiro membro).
    let ordem: HashMap<Id<Entidade2D>, usize> =
        ids.iter().enumerate().map(|(k, id)| (*id, k)).collect();
    let pos = |pc: &Peca| {
        pc.membros
            .iter()
            .filter_map(|m| ordem.get(m))
            .copied()
            .min()
    };
    pecas.sort_by_key(|pc| pos(pc).unwrap_or(usize::MAX));

    // 2. Encadear pelos extremos.
    let (cadeias, ramificadas) = encadear(&pecas);
    let uniu = cadeias.iter().any(|c| c.len() > 1) || pecas.iter().any(|pc| pc.membros.len() > 1);
    if !uniu {
        let motivo = if pecas.len() + linhas.len() < 2 {
            "é preciso selecionar pelo menos dois objetos que se unam".to_owned()
        } else if ramificadas {
            "os objetos se ramificam num ponto (três ou mais extremos no mesmo lugar)".to_owned()
        } else if pecas.is_empty() {
            "nenhum dos objetos selecionados pode ser unido".to_owned()
        } else {
            "os objetos não se tocam e não são colineares".to_owned()
        };
        let mut r = recusa(MotivoDeComando::NadaSeUne { motivo });
        for a in avisos {
            r.avisar(a);
        }
        return r;
    }

    let mut plano = Plano::default();
    let mut unidos = 0usize;
    let mut elevacoes_diferentes = false;
    for cadeia in &cadeias {
        let membros: Vec<Id<Entidade2D>> = cadeia
            .iter()
            .flat_map(|(k, _)| pecas[*k].membros.iter().copied())
            .collect();
        if membros.len() < 2 {
            continue;
        }
        let Some(resultado) = montar(&pecas, cadeia) else {
            avisos.push("Uma cadeia de objetos ficou inválida e não foi unida.".to_owned());
            continue;
        };
        // O mais antigo na seleção guarda o `Id`.
        let guardiao = *membros
            .iter()
            .min_by_key(|m| ordem.get(m).copied().unwrap_or(usize::MAX))
            .expect("há membros");
        let Some(antes) = indice.entidade(documento, guardiao) else {
            continue;
        };
        // A elevação é a do guardião (o primeiro da seleção); membros em outra elevação não a
        // mudam, mas o comando avisa.
        let z = Elevacao::da_forma(&antes.forma);
        if membros.iter().any(|m| {
            indice
                .entidade(documento, *m)
                .is_some_and(|e| !mesma_elevacao(&z, &Elevacao::da_forma(&e.forma)))
        }) {
            elevacoes_diferentes = true;
        }
        let Some(forma) = resultado.para_forma(Origem::Arco, modelo_poli.as_ref(), &z) else {
            continue;
        };
        let mut depois = antes.clone();
        depois.forma = forma;
        plano.trocar(antes, depois);
        for m in membros.iter().filter(|m| **m != guardiao) {
            plano.expandir(*m, Vec::new());
        }
        unidos += membros.len();
    }
    drop(indice);
    if plano.vazio() {
        let mut r = recusa(MotivoDeComando::NadaSeUne {
            motivo: "as cadeias não puderam ser montadas".into(),
        });
        for a in avisos {
            r.avisar(a);
        }
        return r;
    }
    plano.avisar(format!("{unidos} objeto(s) unidos."));
    if elevacoes_diferentes {
        plano.avisar(
            "Os objetos estavam em elevações (Z) diferentes: o resultado ficou na do primeiro."
                .to_owned(),
        );
    }
    for a in avisos {
        plano.avisar(a);
    }
    let mut r = efetivar(documento, plano, ctx, true);
    if r.mudou {
        alvos.avisar(&mut r);
    }
    r
}

// ---------------------------------------------------------------------------------------
// Linhas colineares
// ---------------------------------------------------------------------------------------

struct ChaveDeReta {
    /// Ângulo da direção em `[0, π)` (a reta não tem sentido).
    angulo: f64,
    /// Distância com sinal da reta à origem, em unidades do desenho (mm).
    deslocamento: f64,
}

fn chave_da_reta(c: &Caminho) -> Option<ChaveDeReta> {
    let t = c.trechos.first()?;
    let (dx, dy) = (t.b.x - t.a.x, t.b.y - t.a.y);
    let l = dx.hypot(dy);
    if !(l > 0.0 && l.is_finite()) {
        return None;
    }
    let (mut ux, mut uy) = (dx / l, dy / l);
    // O semiplano de cima (a reta não tem sentido): ângulo em `[0, π)`.
    if uy < 0.0 || (uy == 0.0 && ux < 0.0) {
        ux = -ux;
        uy = -uy;
    }
    let mut angulo = uy.atan2(ux);
    if !(0.0..PI).contains(&angulo) {
        angulo = 0.0;
    }
    Some(ChaveDeReta {
        angulo,
        deslocamento: t.a.y * ux - t.a.x * uy,
    })
}

/// A tolerância de colinearidade do lote, em mm: **uma só** para todas as linhas (a mesma de
/// [`tolerancia`] no ponto de maior magnitude do lote, no mínimo `1e-9`). Ela não pode variar de
/// linha para linha: a reta é a mesma, esteja onde estiver.
fn tolerancia_do_lote(linhas: &[(Id<Entidade2D>, Caminho)]) -> f64 {
    let maior = linhas
        .iter()
        .flat_map(|(_, c)| c.trechos.first())
        .flat_map(|t| [t.a, t.b])
        .filter(|q| finito(*q))
        .map(|q| q.x.abs().max(q.y.abs()))
        .fold(1.0_f64, f64::max);
    (1e-9 * maior).max(1e-9)
}

/// Os grupos (índices em `linhas`) de linhas na mesma reta; a linha sozinha forma um grupo.
///
/// Uma grade de dois eixos (ângulo em `[0, π)` e distância à origem, as duas em células
/// **iguais para o lote todo**); a busca olha as células vizinhas, e a do ângulo dá a volta em
/// `π` (uma vertical com ruído de um lado ou de outro do corte é a mesma reta). A grade só
/// sugere candidatas: a confirmação é [`colinear`], com a tolerância real do lote em mm.
fn agrupar_colineares(linhas: &[(Id<Entidade2D>, Caminho)]) -> Vec<Vec<usize>> {
    /// Largura da célula do ângulo (rad); a grade dá a volta em `π`.
    const CELULA_ANGULO: f64 = 1e-7;
    let tol = tolerancia_do_lote(linhas);
    // A reta pode estar deslocada até `tol` no ponto de referência e ainda mais, pelo ângulo,
    // longe dele: as células de distância têm 4 tolerâncias e a busca olha uma vizinha de cada
    // lado.
    let celula_d = tol * 4.0;
    let voltas = (PI / CELULA_ANGULO).ceil() as i64;
    let mut cabecas: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut grupo_de: Vec<usize> = Vec::with_capacity(linhas.len());
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    let chaves: Vec<Option<ChaveDeReta>> = linhas.iter().map(|(_, c)| chave_da_reta(c)).collect();
    for (k, ch) in chaves.iter().enumerate() {
        let Some(ch) = ch else {
            grupo_de.push(usize::MAX);
            continue;
        };
        let t = linhas[k].1.trechos[0];
        let qa = ((ch.angulo / CELULA_ANGULO).floor() as i64).rem_euclid(voltas);
        let qd = (ch.deslocamento / celula_d).floor() as i64;
        let mut achou: Option<usize> = None;
        'busca: for da in -1..=1 {
            // Do outro lado do corte em `π` a direção da reta se inverte e a distância com sinal
            // à origem troca de sinal: a vizinha é a espelhada.
            let (ini, fim) = if (0..voltas).contains(&(qa + da)) {
                (qd.saturating_sub(1), qd.saturating_add(1))
            } else {
                (
                    qd.saturating_neg().saturating_sub(2),
                    qd.saturating_neg().saturating_add(1),
                )
            };
            for dd in ini..=fim {
                let celula = ((qa + da).rem_euclid(voltas), dd);
                let Some(v) = cabecas.get(&celula) else {
                    continue;
                };
                for &h in v {
                    // Mesma reta: os dois extremos ficam a menos de `tol` da reta da cabeça.
                    if colinear(&linhas[h].1.trechos[0], &t, tol) {
                        achou = Some(grupo_de[h]);
                        break 'busca;
                    }
                }
            }
        }
        match achou {
            Some(g) => {
                grupos[g].push(k);
                grupo_de.push(g);
            }
            None => {
                grupos.push(vec![k]);
                grupo_de.push(grupos.len() - 1);
                cabecas.entry((qa, qd)).or_default().push(k);
            }
        }
    }
    grupos
}

fn colinear(r: &Trecho, t: &Trecho, tol: f64) -> bool {
    let (dx, dy) = (r.b.x - r.a.x, r.b.y - r.a.y);
    let l = dx.hypot(dy);
    if l <= 0.0 {
        return false;
    }
    let dist_da_reta = |q: modelo::Ponto2D| ((q.x - r.a.x) * dy - (q.y - r.a.y) * dx).abs() / l;
    dist_da_reta(t.a) <= tol && dist_da_reta(t.b) <= tol
}

/// Uma linha do menor ao maior extremo, na direção da primeira.
fn fundir_linhas(cs: &[&Caminho]) -> Caminho {
    let ref_t = cs[0].trechos[0];
    let (dx, dy) = (ref_t.b.x - ref_t.a.x, ref_t.b.y - ref_t.a.y);
    let proj = |q: modelo::Ponto2D| q.x * dx + q.y * dy;
    let mut menor = ref_t.a;
    let mut maior = ref_t.a;
    for c in cs {
        for q in [c.trechos[0].a, c.trechos[0].b] {
            if proj(q) < proj(menor) {
                menor = q;
            }
            if proj(q) > proj(maior) {
                maior = q;
            }
        }
    }
    Caminho {
        trechos: vec![Trecho::reto(menor, maior)],
        fechado: false,
    }
}

// ---------------------------------------------------------------------------------------
// Encadeamento
// ---------------------------------------------------------------------------------------

type Extremo = (usize, u8);

/// As cadeias: listas de `(peça, invertida)`. E se algum ponto tem ramificação.
fn encadear(pecas: &[Peca]) -> (Vec<Vec<(usize, bool)>>, bool) {
    const CELULA: f64 = 1e-6;
    let ponto = |(k, e): Extremo| {
        let c = &pecas[k].caminho;
        if e == 0 {
            c.inicio().unwrap_or(p(0.0, 0.0))
        } else {
            c.fim().unwrap_or(p(0.0, 0.0))
        }
    };
    let chave = |q: modelo::Ponto2D| ((q.x / CELULA).floor() as i64, (q.y / CELULA).floor() as i64);
    let mut tabela: HashMap<(i64, i64), Vec<Extremo>> = HashMap::new();
    for k in 0..pecas.len() {
        for e in 0..2u8 {
            tabela.entry(chave(ponto((k, e)))).or_default().push((k, e));
        }
    }
    let mut ramificou = false;
    let mut parceiro: HashMap<Extremo, Extremo> = HashMap::new();
    for k in 0..pecas.len() {
        for e in 0..2u8 {
            let q = ponto((k, e));
            let (ci, cj) = chave(q);
            let mut perto: Vec<Extremo> = Vec::new();
            for di in -1..=1 {
                for dj in -1..=1 {
                    if let Some(v) = tabela.get(&(ci.saturating_add(di), cj.saturating_add(dj))) {
                        for &o in v {
                            if o != (k, e) && mesmo_ponto(q, ponto(o)) {
                                perto.push(o);
                            }
                        }
                    }
                }
            }
            match perto.as_slice() {
                [] => {}
                [o] if o.0 != k => {
                    parceiro.insert((k, e), *o);
                }
                [_] => {} // o objeto fecha em si mesmo: não é junção
                _ => ramificou = true,
            }
        }
    }
    // Só vale se o parceiro também aponta de volta (simetria).
    let parceiro = {
        let copia = parceiro.clone();
        let mut m = parceiro;
        m.retain(|a, b| copia.get(b) == Some(a));
        m
    };
    let mut visitada: HashSet<usize> = HashSet::new();
    let mut cadeias: Vec<Vec<(usize, bool)>> = Vec::new();
    let andar = |inicio: usize, invertida: bool, visitada: &mut HashSet<usize>| {
        let mut cadeia = vec![(inicio, invertida)];
        visitada.insert(inicio);
        let (mut k, mut inv) = (inicio, invertida);
        loop {
            // O extremo de saída da peça atual.
            let saida: Extremo = (k, if inv { 0 } else { 1 });
            let Some(&(prox, e)) = parceiro.get(&saida) else {
                break;
            };
            if visitada.contains(&prox) {
                break;
            }
            visitada.insert(prox);
            inv = e == 1;
            k = prox;
            cadeia.push((k, inv));
        }
        cadeia
    };
    // Começa pelas pontas livres; o que sobrar são ciclos.
    for k in 0..pecas.len() {
        if visitada.contains(&k) {
            continue;
        }
        let livre0 = !parceiro.contains_key(&(k, 0));
        let livre1 = !parceiro.contains_key(&(k, 1));
        if livre0 || livre1 {
            // Se só o começo é livre, anda para frente; senão (fim livre) anda invertido.
            let inv = !livre0;
            cadeias.push(andar(k, inv, &mut visitada));
        }
    }
    for k in 0..pecas.len() {
        if !visitada.contains(&k) {
            cadeias.push(andar(k, false, &mut visitada));
        }
    }
    (cadeias, ramificou)
}

/// O caminho da cadeia (fechado se o fim volta ao começo).
fn montar(pecas: &[Peca], cadeia: &[(usize, bool)]) -> Option<Caminho> {
    let mut trechos: Vec<Trecho> = Vec::new();
    for &(k, inv) in cadeia {
        let c = if inv {
            pecas[k].caminho.inverso()
        } else {
            pecas[k].caminho.clone()
        };
        for mut t in c.trechos {
            if let Some(u) = trechos.last() {
                t.a = u.b;
            }
            trechos.push(t);
        }
    }
    let (ini, fim) = (trechos.first()?.a, trechos.last()?.b);
    let fechado = trechos.len() >= 2 && dist(ini, fim) <= tolerancia(ini) * 10.0;
    if fechado && let Some(u) = trechos.last_mut() {
        u.b = ini;
    }
    trechos
        .iter()
        .all(Trecho::valido)
        .then_some(Caminho { trechos, fechado })
}
