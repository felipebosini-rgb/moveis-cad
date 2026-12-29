//! União exata do Juntar, pela biblioteca manifold-rust (contrato 3a da entrega 3). Une as peças por contato de plano,
//! confere cada passo com as travas 1 a 6 e devolve o grupo com o que é preciso para conferir a solda depois da limpeza.
//!
//! Metros, m² e m³. Cada trava recusa com um erro que diz o número da trava e os valores. A conta é a do caminho
//! novo: o programa ainda não a usa (ver `juntar::Caminho`).
//!
//! Contato de plano: primeiro se procura o contato de normais opostas (uma peça encosta na outra). Se não há, procura o de
//! planos do mesmo lado (as duas peças têm a mesma face no mesmo plano, como um pé que atravessa um tampo rente). Nos dois
//! casos o plano comum vai para z = 0 do referencial novo: todo ponto dele fica com z exatamente 0, e os dois topos voltam a
//! ser o mesmo plano, em vez de ficarem a 1e-17 m um do outro por arredondamento (o que criava lascas e faces estreitas).
//! `has_self_intersections` não recebe o sinal de cancelamento: a thread abandonada só para depois dessa etapa.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::conta_separada::token_atual;
use crate::cor_da_uniao::cores_das_pecas;
use anyhow::{anyhow, bail};
use glam::{DMat3, DQuat, DVec3};
use manifold_rust::cancel::CancelToken;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{BooleanEngine, Error, MeshGL64, OpType};
use sketchcraft::csg::{self, Poly};
use sketchcraft::model::{Face, Id, Model};

/// Grade da malha: 2^33 passos por metro, ou seja, 2^-33 m por passo.
const GRADE_POR_METRO: f64 = 8_589_934_592.0;
/// Passo (m) com que a normal e a distância de um plano viram chave (1e-5 m).
pub(crate) const PASSO_PLANO_M: f64 = 1e-5;
/// Folga (m) de cada eixo para as caixas de dois planos se cruzarem.
const FOLGA_CAIXA_PLANO_M: f64 = 1e-6;
/// Folga do cosseno para dois triângulos serem de planos opostos (normais quase contrárias): 1e-9.
const FOLGA_COSSENO: f64 = 1e-9;
/// Folga (m) da distância entre os planos de contato.
const FOLGA_DISTANCIA_PLANO_M: f64 = 1e-7;
/// Folga (m) da trava 6: um ponto de entrada precisa estar a este tanto de algum triângulo do resultado.
const FOLGA_PONTO_M: f64 = 5e-5;
/// Folga absoluta (m³) da trava 3, e a relativa (sobre a soma dos volumes das peças).
const FOLGA_VOLUME_M3: f64 = 1e-9;
const FOLGA_VOLUME_REL: f64 = 1e-9;
/// Tolerância (m) por face da conferência de volume (25 µm), como em `juntar.rs`.
const TOLERANCIA_FACE_M: f64 = 25e-6;
/// Fração dessa tolerância que a trava 5 usa.
const FRACAO_TOLERANCIA_TRAVA_5: f64 = 0.05;

/// O mesmo texto de `Model::check_deadline`: a conta parada pelo prazo, ou pelo cancelamento, diz isso.
const MSG_PRAZO: &str =
    "that took too long, so it was stopped (use fewer or simpler outlines, or a smaller model)";

/// Erro do prazo se o sinal de cancelamento da conta nova foi dado. Sem sinal (fora da thread da conta nova), não faz nada.
fn conferir_cancelado(token: Option<&CancelToken>) -> anyhow::Result<()> {
    if token.is_some_and(|t| t.is_cancelled()) {
        bail!(MSG_PRAZO);
    }
    Ok(())
}

/// Volta: do ponto arredondado na grade da malha ao ponto de entrada (em metros, no mundo).
type Volta = HashMap<[u64; 3], DVec3>;

/// O que a união sabe antes da solda, para conferir o que sobrou depois dela.
pub(crate) struct Prova {
    volume_m3: f64,
    euler: i64,
    pontos: Vec<DVec3>,
}

/// Une os grupos `ids` de `m` num grupo novo (nome e pai do primeiro). Uma tentativa só, na ordem dada. Com `com_cor`
/// falso, pula a etapa da cor (`cores_das_pecas`).
pub(crate) fn unir(m: &mut Model, ids: &[Id], com_cor: bool) -> anyhow::Result<(Id, Prova)> {
    if ids.len() < 2 {
        bail!("a união precisa de pelo menos duas peças");
    }
    let mut pecas: Vec<Vec<Poly>> = Vec::with_capacity(ids.len());
    for id in ids {
        m.check_deadline()?;
        pecas.push(csg::solid_polys(m, *id)?);
    }
    let token = token_atual();
    let relogio = || {
        m.check_deadline()?;
        conferir_cancelado(token.as_ref())
    };
    let (acumulado, prova) = unir_pecas(&pecas, com_cor, &relogio)?;
    relogio()?;
    trocar_pelo_grupo(m, ids, &acumulado).map(|grupo| (grupo, prova))
}

/// A conta da união, sem o modelo: as travas 1 a 3. Devolve os polígonos do resultado e a `Prova`. Com `com_cor` falso, a
/// cor não entra (`cores_das_pecas`). `relogio` confere o prazo (em `unir`, o do modelo); cada passo chama `relogio()?`.
fn unir_pecas(
    pecas: &[Vec<Poly>],
    com_cor: bool,
    relogio: &dyn Fn() -> anyhow::Result<()>,
) -> anyhow::Result<(Vec<Poly>, Prova)> {
    let referencia = pecas
        .first()
        .and_then(|p| p.first())
        .and_then(|p| p.pts.first())
        .copied()
        .ok_or_else(|| anyhow!("peça sem polígono"))?;

    // O sinal de cancelamento da conta nova (só na thread dela); as duas chamadas da biblioteca o recebem.
    let token = token_atual();
    // Travas 1 e 2 nas peças de entrada: cada uma na própria malha, sem giro.
    for peca in pecas {
        relogio()?;
        let propria = malha(
            peca,
            &mut HashMap::new(),
            DQuat::IDENTITY,
            DVec3::ZERO,
            &mut Volta::new(),
        );
        conferir_status(&propria, "peça de entrada")?;
        relogio()?;
        if propria.has_self_intersections() {
            bail!("trava 1: uma peça de entrada tem autointerseção");
        }
    }

    let mut acumulado: Vec<Poly> = pecas.first().cloned().unwrap_or_default();
    let mut q = DQuat::IDENTITY;
    let mut o = DVec3::ZERO;
    let mut origem: HashMap<u32, Option<String>> = HashMap::new();
    let mut volta = Volta::new();
    let mut acumulado_malha: Option<Manifold> = None;
    // Trecho comum de cada par (trava 3, parte A): o volume da interseção antes de cada união.
    let mut trechos = 0.0_f64;

    for peca in pecas.iter().skip(1) {
        relogio()?;
        // Primeiro o contato de normais opostas; só se não há, o de planos do mesmo lado (ver o `//!`).
        let contato = contato_por_plano(&acumulado, peca, Lado::Oposto)
            .or_else(|| contato_por_plano(&acumulado, peca, Lado::Mesmo));
        let mut refazer = acumulado_malha.is_none();
        if let Some((_, nova_q, nova_o)) = contato {
            q = nova_q;
            o = nova_o;
            refazer = true;
        } else if acumulado_malha.is_none() {
            // primeira peça sem contato: referencial identidade, origem no primeiro ponto da segunda peça
            q = DQuat::IDENTITY;
            o = primeiro_ponto(peca)?;
        }
        if refazer {
            origem = HashMap::new();
            volta = Volta::new();
            acumulado_malha = Some(malha(&acumulado, &mut origem, q, o, &mut volta));
        }
        let a = acumulado_malha
            .take()
            .ok_or_else(|| anyhow!("acumulado sem malha"))?;
        relogio()?;
        let b = malha(peca, &mut origem, q, o, &mut volta);
        conferir_status(&a, "montagem do acumulado")?;
        conferir_status(&b, "montagem da peça")?;

        relogio()?;
        let comum = a.boolean_with_engine_and_token(
            &b,
            OpType::Intersect,
            BooleanEngine::Exact,
            token.as_ref(),
        );
        conferir_status(&comum, "interseção")?;
        trechos += comum.volume();

        relogio()?;
        let u =
            a.boolean_with_engine_and_token(&b, OpType::Add, BooleanEngine::Exact, token.as_ref());
        conferir_status(&u, "união")?;
        relogio()?;
        acumulado = polys(&u, &origem, q, o, &volta)?;
        acumulado_malha = Some(u);
    }

    let final_malha = acumulado_malha.ok_or_else(|| anyhow!("união sem malha final"))?;
    relogio()?;
    // A trava 1 não roda no resultado. As travas 3 a 6 não veem erro causado por autointerseção; por isso toda peça de
    // ENTRADA é conferida pela trava 1, acima. O que sobra no acumulado é cruzamento de arredondamento: o ponto novo,
    // arredondado para f64, deixa dois triângulos vizinhos se cruzarem em 1e-16 m (medido no sorteio s4, par 6146, em
    // união boa), com o volume conferido por fora nos testes de três ou mais peças.

    // Trava 3 (parte A): o volume do resultado é a soma das peças menos os trechos comuns.
    let soma_entrada: f64 = pecas.iter().map(|p| volume_deslocado(p, referencia)).sum();
    let volume_final = volume_deslocado(&acumulado, referencia);
    let esperado = soma_entrada - trechos;
    if (volume_final - esperado).abs() > FOLGA_VOLUME_M3 + FOLGA_VOLUME_REL * soma_entrada {
        bail!(
            "trava 3: o volume do resultado é {volume_final:.12} m³, e o esperado (soma das peças {soma_entrada:.12} m³ menos os trechos {trechos:.12} m³) é {esperado:.12} m³"
        );
    }

    let prova = Prova {
        volume_m3: volume_final,
        euler: 2 - 2 * i64::from(final_malha.genus()),
        pontos: pontos_distintos(&acumulado),
    };
    // A cor entra depois da prova, que vem do acumulado sem cor: as travas 4 a 6 conferem o resultado colorido.
    let acumulado = if com_cor {
        cores_das_pecas(acumulado, pecas, relogio)?
    } else {
        acumulado
    };
    Ok((acumulado, prova))
}

/// Travas 4, 5 e 6: o grupo depois da solda e da limpeza continua sendo a mesma peça. A trava 5 compara o volume da
/// união, antes da solda (`prova.volume_m3`), com o da peça que o Juntar devolve (`volume_m3`, `peca_fechada::conferir`).
pub(crate) fn conferir_solda(
    m: &mut Model,
    grupo: Id,
    volume_m3: f64,
    prova: &Prova,
) -> anyhow::Result<()> {
    let euler = euler_do_grupo(m, grupo);
    if euler != prova.euler {
        bail!(
            "trava 4: a característica de Euler do grupo é {euler}, e a da união era {}",
            prova.euler
        );
    }

    m.check_deadline()?;
    let finais = csg::solid_polys(m, grupo)?;
    let area: f64 = finais.iter().map(|p| 0.5 * normal(p).length()).sum();
    let tolerancia =
        (FRACAO_TOLERANCIA_TRAVA_5 * TOLERANCIA_FACE_M * area / 3.0).max(FOLGA_VOLUME_M3);
    if (volume_m3 - prova.volume_m3).abs() > tolerancia {
        bail!(
            "trava 5: o volume da união antes da solda era {:.12} m³, e o da peça depois dela é {volume_m3:.12} m³ (tolerância {tolerancia:.3e} m³)",
            prova.volume_m3
        );
    }

    let vertices: HashSet<[u64; 3]> = finais
        .iter()
        .flat_map(|p| p.pts.iter().map(|v| ch(*v)))
        .collect();
    let mut triangulos = triangulos_de(&finais);
    triangulos.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    for (i, ponto) in prova.pontos.iter().enumerate() {
        if i % 256 == 0 {
            m.check_deadline()?;
        }
        if vertices.contains(&ch(*ponto)) {
            continue;
        }
        if !esta_na_peca(&triangulos, *ponto) {
            bail!(
                "trava 6: o ponto de entrada {} não está no grupo (nenhum triângulo a menos de {FOLGA_PONTO_M:e} m)",
                texto(*ponto)
            );
        }
    }
    Ok(())
}

/// Recusa a malha se a biblioteca tiver recusado a operação (trava 2).
fn conferir_status(mesh: &Manifold, quem: &str) -> anyhow::Result<()> {
    if mesh.status() == Error::Cancelled {
        bail!(MSG_PRAZO);
    }
    if mesh.status() != Error::NoError {
        bail!(
            "trava 2: a biblioteca recusou a {quem} ({:?})",
            mesh.status()
        );
    }
    Ok(())
}

/// Chave de um ponto bit a bit, com −0 igual a 0.
pub(crate) fn ch(v: DVec3) -> [u64; 3] {
    [
        (v.x + 0.0).to_bits(),
        (v.y + 0.0).to_bits(),
        (v.z + 0.0).to_bits(),
    ]
}

/// Normal (não unitária, comprimento = dobro da área) do triângulo formado pelos três primeiros pontos.
pub(crate) fn normal(p: &Poly) -> DVec3 {
    match (p.pts.first(), p.pts.get(1), p.pts.get(2)) {
        (Some(a), Some(b), Some(c)) => (*b - *a).cross(*c - *a),
        _ => DVec3::ZERO,
    }
}

/// Primeiro ponto de um polígono, ou zero se ele não tem nenhum (não acontece com polígono válido).
pub(crate) fn ponto0(p: &Poly) -> DVec3 {
    p.pts.first().copied().unwrap_or(DVec3::ZERO)
}

fn primeiro_ponto(ps: &[Poly]) -> anyhow::Result<DVec3> {
    ps.first()
        .and_then(|p| p.pts.first())
        .copied()
        .ok_or_else(|| anyhow!("peça sem polígono"))
}

/// Volume (m³) de `ps` com o referencial deslocado para `referencia`.
fn volume_deslocado(ps: &[Poly], referencia: DVec3) -> f64 {
    let mut copia = ps.to_vec();
    for poligono in &mut copia {
        poligono.shift(-referencia);
    }
    csg::volume(&copia)
}

/// Pontos distintos (bit a bit) dos polígonos, na ordem em que aparecem.
fn pontos_distintos(ps: &[Poly]) -> Vec<DVec3> {
    let mut vistos: HashSet<[u64; 3]> = HashSet::new();
    let mut saida = Vec::new();
    for poligono in ps {
        for v in &poligono.pts {
            if vistos.insert(ch(*v)) {
                saida.push(*v);
            }
        }
    }
    saida
}

/// Troca as peças pelo grupo do resultado, com o nome e o pai da primeira.
fn trocar_pelo_grupo(m: &mut Model, ids: &[Id], ps: &[Poly]) -> anyhow::Result<Id> {
    let primeiro = ids
        .first()
        .copied()
        .ok_or_else(|| anyhow!("sem peças para trocar"))?;
    let nome = csg::name_of(m, primeiro);
    let pai = m.groups.get(&primeiro).and_then(|g| g.parent);
    m.delete(ids)?;
    let grupo = csg::to_group(m, ps, &nome)?;
    if let Some(x) = m.groups.get_mut(&grupo) {
        x.parent = pai;
    }
    Ok(grupo)
}

/// Giro e origem do contato entre dois triângulos. Devolve (tamanho, giro, origem); None se o eixo x não se normaliza.
fn contato_de(pa: &Poly, pb: &Poly) -> Option<(f64, DQuat, DVec3)> {
    let na = normal(pa);
    let nb = normal(pb);
    let la = na.length();
    let lb = nb.length();
    let ar = la.min(lb);
    let z = na.try_normalize()?;
    // a aresta mais curta do triângulo de maior área é o eixo x
    let l = if la > lb { pa } else { pb };
    let arestas: Vec<DVec3> = (0..3)
        .filter_map(|k| Some(*l.pts.get((k + 1) % 3)? - *l.pts.get(k)?))
        .collect();
    let curta = arestas
        .iter()
        .copied()
        .min_by(|u, v| u.length().total_cmp(&v.length()))?;
    let x = (curta - z * curta.dot(z)).try_normalize()?;
    let q = DQuat::from_mat3(&DMat3::from_cols(x, z.cross(x), z)).normalize();
    Some((ar, q, ponto0(pa)))
}

/// Um plano de uma peça: o maior triângulo dele e a caixa de todos os seus pontos.
struct Plano {
    maior: Poly,
    tamanho: f64,
    min: DVec3,
    max: DVec3,
}

/// Junta os triângulos de `ps` por plano. Chave: normal e distância `d = n·(p0 − c)` arredondadas em `PASSO_PLANO_M`.
/// Com `inverter` (a peça `b`), a chave usa −n e −d; a caixa e o maior triângulo são os da peça de verdade.
/// Triângulo de área zero não entra.
fn planos(ps: &[Poly], c: DVec3, inverter: bool) -> HashMap<[i64; 4], Plano> {
    let mut mapa: HashMap<[i64; 4], Plano> = HashMap::new();
    for p in ps {
        let nv = normal(p);
        let area = nv.length();
        if area == 0.0 {
            continue;
        }
        let n = nv / area;
        let d = n.dot(ponto0(p) - c);
        let (n_chave, d_chave) = if inverter { (-n, -d) } else { (n, d) };
        let chave = [
            (n_chave.x / PASSO_PLANO_M).round() as i64,
            (n_chave.y / PASSO_PLANO_M).round() as i64,
            (n_chave.z / PASSO_PLANO_M).round() as i64,
            (d_chave / PASSO_PLANO_M).round() as i64,
        ];
        let plano = mapa.entry(chave).or_insert_with(|| Plano {
            maior: p.clone(),
            tamanho: area,
            min: DVec3::splat(f64::INFINITY),
            max: DVec3::splat(f64::NEG_INFINITY),
        });
        if area > plano.tamanho {
            plano.tamanho = area;
            plano.maior = p.clone();
        }
        for v in &p.pts {
            plano.min = plano.min.min(*v);
            plano.max = plano.max.max(*v);
        }
    }
    mapa
}

/// Lado das normais no contato por plano: `Oposto` (uma peça encosta na outra) ou `Mesmo` (as duas têm a mesma face no
/// mesmo plano).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lado {
    Oposto,
    Mesmo,
}

/// Dois planos (um de cada peça) são contato quando o maior triângulo de cada um está à mesma distância, as duas caixas se
/// cruzam com a folga de `FOLGA_CAIXA_PLANO_M`, e as normais são opostas (`Lado::Oposto`) ou iguais (`Lado::Mesmo`).
fn contato_entre_planos(pa: &Plano, pb: &Plano, lado: Lado) -> bool {
    let na = normal(&pa.maior).normalize();
    let nb = normal(&pb.maior).normalize();
    let alinhado = match lado {
        Lado::Oposto => na.dot(nb) < -1.0 + FOLGA_COSSENO,
        Lado::Mesmo => na.dot(nb) > 1.0 - FOLGA_COSSENO,
    };
    let mesma_distancia =
        na.dot(ponto0(&pb.maior) - ponto0(&pa.maior)).abs() < FOLGA_DISTANCIA_PLANO_M;
    let folga = DVec3::splat(FOLGA_CAIXA_PLANO_M);
    let caixas_cruzam = pa.min.cmple(pb.max + folga).all() && pb.min.cmple(pa.max + folga).all();
    alinhado && mesma_distancia && caixas_cruzam
}

/// Busca do contato por plano. Para cada plano de `a`, olha em `b` a própria chave e as 80 vizinhas. Fica o contato de
/// maior tamanho; empate, o de chave menor. Devolve (tamanho, giro, origem).
fn contato_por_plano(a: &[Poly], b: &[Poly], lado: Lado) -> Option<(f64, DQuat, DVec3)> {
    let c = a.first().and_then(|p| p.pts.first()).copied()?;
    let planos_a = planos(a, c, false);
    let planos_b = planos(b, c, lado == Lado::Oposto);
    let mut chaves: Vec<[i64; 4]> = planos_a.keys().copied().collect();
    chaves.sort();
    let mut melhor: Option<(f64, DQuat, DVec3)> = None;
    for chave_a in chaves {
        let Some(plano_a) = planos_a.get(&chave_a) else {
            continue;
        };
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for dd in -1..=1 {
                        let chave_b = [
                            chave_a[0] + dx,
                            chave_a[1] + dy,
                            chave_a[2] + dz,
                            chave_a[3] + dd,
                        ];
                        let Some(plano_b) = planos_b.get(&chave_b) else {
                            continue;
                        };
                        if !contato_entre_planos(plano_a, plano_b, lado) {
                            continue;
                        }
                        let Some((tamanho, q, o)) = contato_de(&plano_a.maior, &plano_b.maior)
                        else {
                            continue;
                        };
                        if melhor.is_none_or(|(maior, _, _)| tamanho > maior) {
                            melhor = Some((tamanho, q, o));
                        }
                    }
                }
            }
        }
    }
    melhor
}

/// Malha de `ps` no referencial (`q`, `o`), com a grade de 2^-33 m. Guarda em `volta` o ponto de entrada de cada
/// vértice arredondado, e em `origem` o material de cada corrida.
fn malha(
    ps: &[Poly],
    origem: &mut HashMap<u32, Option<String>>,
    q: DQuat,
    o: DVec3,
    volta: &mut Volta,
) -> Manifold {
    let mut por_material: BTreeMap<Option<String>, Vec<&Poly>> = BTreeMap::new();
    for p in ps {
        por_material.entry(p.material.clone()).or_default().push(p);
    }
    let mut g = MeshGL64 {
        num_prop: 3,
        ..Default::default()
    };
    let mut indices: HashMap<[u64; 3], u64> = HashMap::new();
    let primeiro_id = Manifold::reserve_ids(por_material.len() as u32);
    for (k, (material, grupo)) in por_material.into_iter().enumerate() {
        let id = primeiro_id + k as u32;
        g.run_index.push(g.tri_verts.len() as u64);
        g.run_original_id.push(id);
        origem.insert(id, material);
        for p in grupo {
            let ix: Vec<u64> = p
                .pts
                .iter()
                .map(|v| {
                    let original = *v;
                    let local = q.inverse() * (*v - o);
                    let arredondado = (local * GRADE_POR_METRO).round() / GRADE_POR_METRO;
                    volta.entry(ch(arredondado)).or_insert(original);
                    *indices.entry(ch(arredondado)).or_insert_with(|| {
                        g.vert_properties
                            .extend([arredondado.x, arredondado.y, arredondado.z]);
                        g.vert_properties.len() as u64 / 3 - 1
                    })
                })
                .collect();
            // leque a partir do primeiro vértice: um triângulo por par dos demais
            if let Some((primeiro, resto)) = ix.split_first() {
                for par in resto.windows(2) {
                    if let [b, c] = par {
                        g.tri_verts.extend([*primeiro, *b, *c]);
                    }
                }
            }
        }
    }
    g.run_index.push(g.tri_verts.len() as u64);
    Manifold::from_mesh_gl64(&g)
}

/// Polígonos do resultado `u`. Cada vértice volta ao ponto de entrada pela `volta` (guardada na montagem das malhas); um
/// vértice que não está lá fica em `o + q·p`.
fn polys(
    u: &Manifold,
    origem: &HashMap<u32, Option<String>>,
    q: DQuat,
    o: DVec3,
    volta: &Volta,
) -> anyhow::Result<Vec<Poly>> {
    let g = u.get_mesh_gl64(-1);
    let vertice = |i: u64| -> anyhow::Result<DVec3> {
        let k = i as usize * 3;
        let (Some(x), Some(y), Some(z)) = (
            g.vert_properties.get(k),
            g.vert_properties.get(k + 1),
            g.vert_properties.get(k + 2),
        ) else {
            bail!("vértice fora da malha");
        };
        let p = DVec3::new(*x, *y, *z);
        Ok(volta.get(&ch(p)).copied().unwrap_or(o + q * p))
    };
    let mut saida = Vec::new();
    for (r, original) in g.run_original_id.iter().enumerate() {
        let mat = origem
            .get(original)
            .ok_or_else(|| anyhow!("origem perdida"))?;
        let (Some(&ini), Some(&fim)) = (g.run_index.get(r), g.run_index.get(r + 1)) else {
            bail!("corrida fora da malha");
        };
        let tris = g
            .tri_verts
            .get(ini as usize..fim as usize)
            .ok_or_else(|| anyhow!("triângulos fora da malha"))?;
        for t in tris.chunks(3) {
            if let [a, b, c] = t {
                let pontos = vec![vertice(*a)?, vertice(*b)?, vertice(*c)?];
                if let Some(poligono) = Poly::new(pontos, mat.clone()) {
                    saida.push(poligono);
                }
            }
        }
    }
    Ok(saida)
}

/// Característica de Euler do grupo (V − E + F − H): V, os vértices dos laços; E, as arestas distintas; F, as faces;
/// H, os furos (laços além do externo).
fn euler_do_grupo(m: &Model, grupo: Id) -> i64 {
    let faces: Vec<&Face> = m
        .faces
        .values()
        .filter(|f| f.group == Some(grupo))
        .collect();
    let mut vertices: BTreeSet<Id> = BTreeSet::new();
    let mut arestas: BTreeSet<(Id, Id)> = BTreeSet::new();
    let mut furos = 0i64;
    for face in &faces {
        furos += face.loops().skip(1).count() as i64;
        for laco in face.loops() {
            vertices.extend(laco.iter().copied());
            for (a, b) in laco.iter().zip(laco.iter().cycle().skip(1)) {
                let (a, b) = (*a, *b);
                arestas.insert((a.min(b), a.max(b)));
            }
        }
    }
    vertices.len() as i64 - arestas.len() as i64 + faces.len() as i64 - furos
}

/// Um triângulo do resultado: a caixa dele e os três pontos.
struct Triangulo {
    min: DVec3,
    max: DVec3,
    pontos: [DVec3; 3],
}

/// Triângulos dos polígonos (leque, se um polígono tiver mais de três pontos).
fn triangulos_de(ps: &[Poly]) -> Vec<Triangulo> {
    let mut saida = Vec::new();
    for p in ps {
        if let Some((primeiro, resto)) = p.pts.split_first() {
            for par in resto.windows(2) {
                if let [b, c] = par {
                    let pontos = [*primeiro, *b, *c];
                    saida.push(Triangulo {
                        min: primeiro.min(*b).min(*c),
                        max: primeiro.max(*b).max(*c),
                        pontos,
                    });
                }
            }
        }
    }
    saida
}

/// Algum triângulo (com a caixa crescida de `FOLGA_PONTO_M`) está a até `FOLGA_PONTO_M` do ponto. `triangulos` vem
/// ordenado por `min.x`: quando a folga já não alcança o ponto pelo x, para.
fn esta_na_peca(triangulos: &[Triangulo], p: DVec3) -> bool {
    let folga = DVec3::splat(FOLGA_PONTO_M);
    for t in triangulos {
        if t.min.x - FOLGA_PONTO_M > p.x {
            break;
        }
        let dentro_da_caixa = p.cmpge(t.min - folga).all() && p.cmple(t.max + folga).all();
        if dentro_da_caixa && distancia_ponto_triangulo(p, t.pontos) <= FOLGA_PONTO_M {
            return true;
        }
    }
    false
}

/// Distância (m) do ponto ao triângulo: a projeção no plano, se cai dentro; senão, a menor distância às três arestas.
fn distancia_ponto_triangulo(p: DVec3, t: [DVec3; 3]) -> f64 {
    let [a, b, c] = t;
    let n = (b - a).cross(c - a);
    let tamanho = n.length();
    if tamanho > 0.0 {
        let n_unit = n / tamanho;
        let altura = (p - a).dot(n_unit);
        let projecao = p - n_unit * altura;
        let dentro = (b - a).cross(projecao - a).dot(n_unit) >= 0.0
            && (c - b).cross(projecao - b).dot(n_unit) >= 0.0
            && (a - c).cross(projecao - c).dot(n_unit) >= 0.0;
        if dentro {
            return altura.abs();
        }
    }
    distancia_ao_segmento(p, a, b)
        .min(distancia_ao_segmento(p, b, c))
        .min(distancia_ao_segmento(p, c, a))
}

/// Distância (m) do ponto ao segmento de `a` a `b`.
fn distancia_ao_segmento(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let comprimento2 = ab.length_squared();
    let t = if comprimento2 > 0.0 {
        ((p - a).dot(ab) / comprimento2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + ab * t)
}

/// Ponto em texto, em metros, para a mensagem de erro.
fn texto(p: DVec3) -> String {
    format!("({:.6}, {:.6}, {:.6}) m", p.x, p.y, p.z)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::ModeloLivre;
    use crate::desenho;
    use crate::puxar::puxar;

    fn perto(obtido: f64, esperado: f64, tol: f64) -> bool {
        (obtido - esperado).abs() <= tol
    }

    fn faces_do(m: &ModeloLivre) -> BTreeSet<Id> {
        m.modelo().faces.keys().copied().collect()
    }

    /// Desenha a caixa de `l` (m) com canto mínimo em `o`, sem grupo: a base sobe por `l[2]`.
    fn desenha_caixa(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) {
        let cantos = [
            o,
            o + DVec3::new(l[0], 0.0, 0.0),
            o + DVec3::new(l[0], l[1], 0.0),
            o + DVec3::new(0.0, l[1], 0.0),
        ];
        let d = desenho::desenhar_retangulo(m, None, cantos, None).expect("retângulo da caixa");
        let base = d.faces[0];
        let s = if m.modelo().normal(base).z > 0.0 {
            l[2]
        } else {
            -l[2]
        };
        puxar(m, base, s, None).expect("puxar da caixa");
    }

    /// Põe as faces criadas depois de `antes` num grupo só e devolve o grupo.
    fn agrupa_novas(m: &mut ModeloLivre, antes: &BTreeSet<Id>) -> Id {
        let novas: Vec<Id> = faces_do(m)
            .into_iter()
            .filter(|f| !antes.contains(f))
            .collect();
        let mut gid = 0;
        m.operar(None, |x| {
            gid = x.group(&novas, "Peca".into())?;
            Ok(())
        })
        .expect("agrupar");
        gid
    }

    fn caixa(m: &mut ModeloLivre, o: DVec3, l: [f64; 3]) -> Id {
        let antes = faces_do(m);
        desenha_caixa(m, o, l);
        agrupa_novas(m, &antes)
    }

    /// Caixa de 0,2 × 0,2 × 0,02 m com um furo cego quadrado de 0,005 m no topo, fundo a 0,012 m (o furo sobe 0,008 m).
    fn caixa_com_furo(m: &mut ModeloLivre, o: DVec3) -> Id {
        let antes = faces_do(m);
        desenha_caixa(m, o, [0.2, 0.2, 0.02]);
        let topo = o.z + 0.02;
        let cantos = [
            o + DVec3::new(0.0975, 0.0975, 0.02),
            o + DVec3::new(0.1025, 0.0975, 0.02),
            o + DVec3::new(0.1025, 0.1025, 0.02),
            o + DVec3::new(0.0975, 0.1025, 0.02),
        ];
        desenho::desenhar_retangulo(m, None, cantos, None).expect("quadrado do furo");
        let dentro = |p: DVec3| {
            (p.z - topo).abs() < 1e-9
                && p.x > o.x + 0.0975 - 1e-9
                && p.x < o.x + 0.1025 + 1e-9
                && p.y > o.y + 0.0975 - 1e-9
                && p.y < o.y + 0.1025 + 1e-9
        };
        let alvo: Vec<Id> = m
            .modelo()
            .faces
            .iter()
            .filter(|(_, f)| {
                let pts = m.modelo().pts(&f.outer);
                !pts.is_empty() && pts.iter().all(|p| dentro(*p))
            })
            .map(|(id, _)| *id)
            .collect();
        let face = *alvo.first().expect("face do quadrado do furo");
        let s = if m.modelo().normal(face).z > 0.0 {
            -0.008
        } else {
            0.008
        };
        puxar(m, face, s, None).expect("furo cego");
        agrupa_novas(m, &antes)
    }

    #[test]
    fn distancia_dentro_do_triangulo_e_a_altura() {
        let t = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let d = distancia_ponto_triangulo(DVec3::new(0.25, 0.25, 0.5), t);
        assert!(perto(d, 0.5, 1e-12), "dentro: {d}");
    }

    #[test]
    fn distancia_fora_perto_da_aresta() {
        let t = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        // projeção cai abaixo da aresta ab (y < 0): a distância é a até a aresta, 0,1 m
        let d = distancia_ponto_triangulo(DVec3::new(0.5, -0.1, 0.0), t);
        assert!(perto(d, 0.1, 1e-12), "aresta: {d}");
    }

    #[test]
    fn distancia_no_canto() {
        let t = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        // canto a = (0, 0, 0): a distância é a até ele, 0,5 m
        let d = distancia_ponto_triangulo(DVec3::new(-0.3, -0.4, 0.0), t);
        assert!(perto(d, 0.5, 1e-12), "canto: {d}");
    }

    /// Volume (m³) da peça fechada do `grupo`, pelo `peca_fechada::conferir`: o que o Juntar devolve.
    fn volume_da_peca(m: &Model, grupo: Id) -> anyhow::Result<f64> {
        let faces: BTreeSet<Id> = m
            .faces
            .iter()
            .filter(|(_, f)| f.group == Some(grupo))
            .map(|(i, _)| *i)
            .collect();
        crate::peca_fechada::conferir(m, &faces)
            .map(|p| p.volume_m3)
            .map_err(|e| anyhow!("{e:?}"))
    }

    #[test]
    fn duas_caixas_empilhadas_dao_volume_e_euler_certos() {
        let mut m = ModeloLivre::novo();
        let a = caixa(&mut m, DVec3::ZERO, [0.1, 0.1, 0.1]);
        let b = caixa(&mut m, DVec3::new(0.0, 0.0, 0.1), [0.1, 0.1, 0.1]);
        let (grupo, prova) = m
            .operar(None, |r| unir(r, &[a, b], true))
            .expect("união de duas caixas");
        let volume = volume_da_peca(m.modelo(), grupo).expect("peça fechada da união");
        assert!(perto(volume, 0.002, 1e-12), "volume: {volume}");
        assert_eq!(prova.euler, 2);
        m.operar(None, |r| {
            let volume = volume_da_peca(r, grupo)?;
            conferir_solda(r, grupo, volume, &prova)
        })
        .expect("a solda das caixas tem de conferir");
    }

    #[test]
    fn trava_5_acusa_volume_que_mudou_na_solda() {
        let mut m = ModeloLivre::novo();
        let a = caixa(&mut m, DVec3::ZERO, [0.1, 0.1, 0.1]);
        let b = caixa(&mut m, DVec3::new(0.0, 0.0, 0.1), [0.1, 0.1, 0.1]);
        let (grupo, prova) = m
            .operar(None, |r| unir(r, &[a, b], true))
            .expect("união de duas caixas");
        let volume = volume_da_peca(m.modelo(), grupo).expect("peça fechada da união");
        // Depois da solda, o volume 1e-4 m³ maior que o de antes tem de ser recusado pela trava 5.
        let mut msg = String::new();
        m.operar(None, |r| {
            if let Err(e) = conferir_solda(r, grupo, volume + 1e-4, &prova) {
                msg = e.to_string();
            }
            Ok(())
        })
        .expect("operação de leitura");
        assert!(
            msg.contains("trava 5"),
            "tinha de recusar pela trava 5: {msg:?}"
        );
        m.operar(None, |r| conferir_solda(r, grupo, volume, &prova))
            .expect("com o volume certo, a solda tem de conferir");
        // Antes da solda, a prova com 1e-4 m³ a mais: a trava 5 também tem de acusar.
        let prova_errada = Prova {
            volume_m3: prova.volume_m3 + 1e-4,
            euler: prova.euler,
            pontos: prova.pontos.clone(),
        };
        let mut msg_antes = String::new();
        m.operar(None, |r| {
            if let Err(e) = conferir_solda(r, grupo, volume, &prova_errada) {
                msg_antes = e.to_string();
            }
            Ok(())
        })
        .expect("operação de leitura");
        assert!(
            msg_antes.contains("trava 5"),
            "tinha de recusar pela trava 5 com a prova errada: {msg_antes:?}"
        );
    }

    #[test]
    fn trava_4_acusa_euler_que_mudou() {
        let mut m = ModeloLivre::novo();
        let a = caixa(&mut m, DVec3::ZERO, [0.1, 0.1, 0.1]);
        let b = caixa(&mut m, DVec3::new(0.0, 0.0, 0.1), [0.1, 0.1, 0.1]);
        let (grupo, prova) = m
            .operar(None, |r| unir(r, &[a, b], true))
            .expect("união de duas caixas");
        let volume = volume_da_peca(m.modelo(), grupo).expect("peça fechada da união");
        // Com a característica de Euler da prova 2 unidades a menos, a trava 4 tem de acusar.
        let prova_errada = Prova {
            volume_m3: prova.volume_m3,
            euler: prova.euler - 2,
            pontos: prova.pontos.clone(),
        };
        let mut msg = String::new();
        m.operar(None, |r| {
            if let Err(e) = conferir_solda(r, grupo, volume, &prova_errada) {
                msg = e.to_string();
            }
            Ok(())
        })
        .expect("operação de leitura");
        assert!(
            msg.contains("trava 4"),
            "tinha de recusar pela trava 4: {msg:?}"
        );
        m.operar(None, |r| conferir_solda(r, grupo, volume, &prova))
            .expect("com a prova certa, a solda tem de conferir");
    }

    #[test]
    fn trava_2_recusa_peca_com_face_faltando() {
        // Uma caixa sem uma das faces não é malha fechada: a biblioteca recusa a peça, e a trava 2 tem de dizer isso.
        let base = vec![
            DVec3::ZERO,
            DVec3::new(0.1, 0.0, 0.0),
            DVec3::new(0.1, 0.1, 0.0),
            DVec3::new(0.0, 0.1, 0.0),
        ];
        let inteira = csg::prism(&base, DVec3::new(0.0, 0.0, 0.1), None);
        let mut aberta = csg::prism(&base, DVec3::new(0.0, 0.0, 0.1), None);
        aberta.remove(0);
        let erro = match unir_pecas(&[aberta, inteira], true, &|| Ok(())) {
            Ok(_) => panic!("a peça com face faltando tinha de ser recusada"),
            Err(e) => e.to_string(),
        };
        assert!(
            erro.contains("trava 2"),
            "tinha de recusar pela trava 2: {erro:?}"
        );
    }

    #[test]
    fn trava_6_recusa_furo_cego() {
        // A Prova vem da peça COM furo; o grupo é a peça SEM furo, no mesmo lugar, com o mesmo volume e o mesmo Euler.
        let mut com = ModeloLivre::novo();
        let furo = caixa_com_furo(&mut com, DVec3::ZERO);
        let pecas_com = com
            .operar(None, |r| csg::solid_polys(r, furo))
            .expect("peça com furo");
        let mut sem = ModeloLivre::novo();
        let liso = caixa(&mut sem, DVec3::ZERO, [0.2, 0.2, 0.02]);
        let volume_liso = sem
            .operar(None, |r| Ok(csg::volume(&csg::solid_polys(r, liso)?)))
            .expect("volume da peça sem furo");
        let prova = Prova {
            volume_m3: volume_liso,
            euler: 2,
            pontos: pontos_distintos(&pecas_com),
        };
        let mut msg = String::new();
        sem.operar(None, |r| {
            if let Err(e) = conferir_solda(r, liso, volume_liso, &prova) {
                msg = e.to_string();
            }
            Ok(())
        })
        .expect("operação de leitura");
        assert!(
            msg.contains("trava 6"),
            "tinha de recusar pela trava 6: {msg:?}"
        );
    }

    #[test]
    fn o_cancelamento_para_as_duas_contas_da_biblioteca() {
        use crate::conta_separada::em_separado;
        // Duas caixas de 0,2 m encostadas por uma face. O relógio conta as chamadas da união; na chamada `k` ele dá o
        // sinal de cancelamento da thread da conta nova. Devolve o erro em texto e quantas chamadas houve.
        let mut m = ModeloLivre::novo();
        let a = caixa(&mut m, DVec3::ZERO, [0.2, 0.2, 0.2]);
        let b = caixa(&mut m, DVec3::new(0.2, 0.0, 0.0), [0.2, 0.2, 0.2]);
        let pecas = m
            .operar(None, |r| {
                Ok(vec![csg::solid_polys(r, a)?, csg::solid_polys(r, b)?])
            })
            .expect("polígonos das duas caixas");
        let cancela_na = |k: usize| -> (Result<(), String>, usize) {
            let pecas = pecas.clone();
            em_separado(None, move || {
                let chamadas = std::cell::Cell::new(0usize);
                let relogio = || -> anyhow::Result<()> {
                    let n = chamadas.get() + 1;
                    chamadas.set(n);
                    if n == k {
                        token_atual().expect("token").cancel();
                    }
                    Ok(())
                };
                let r = unir_pecas(&pecas, false, &relogio);
                (r.map(|_| ()).map_err(|e| e.to_string()), chamadas.get())
            })
            .expect("a conta nova tem de dar resposta")
        };
        assert_eq!(
            cancela_na(7),
            (Err(MSG_PRAZO.to_string()), 7),
            "cancelado na interseção: tem de parar nela"
        );
        assert_eq!(
            cancela_na(8),
            (Err(MSG_PRAZO.to_string()), 8),
            "cancelado antes da união: tem de parar nela"
        );
        assert!(
            cancela_na(9).0.is_ok(),
            "cancelado depois da união: as contas já tinham acabado"
        );
    }
}

#[cfg(test)]
#[path = "uniao_exata_defeitos.rs"]
mod defeitos;
