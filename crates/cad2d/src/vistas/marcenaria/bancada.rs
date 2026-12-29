//! As bancadas visuais do móvel (M1b): as placas de `Movel::bancada` em caixas no sistema do móvel.
//! A regra é a de `vista3d/src/cena/montar.rs` (procure "Bancadas visuais sobre os móveis"): uma placa por
//! trecho quando o móvel é em L ou U, a placa avança pelo lado da frente, e corta onde uma placa
//! encontra a outra. Cópia para cá; o `vista3d` não foi mexido. Se a regra mudar lá, mude aqui: o
//! teste `editor/tests/marcenaria_externa.rs` compara as duas caixas.

use modelo::{Id, Movel, Papel, Projeto};

use super::super::movel::cantos_da_chapa_na;

/// Uma caixa alinhada aos eixos, no sistema do móvel.
#[derive(Clone, Copy, Debug)]
struct Caixa {
    min: [f64; 3],
    max: [f64; 3],
}

impl Caixa {
    const VAZIA: Caixa = Caixa {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };

    fn incluir(&mut self, p: [f64; 3]) {
        for ((mn, mx), v) in self.min.iter_mut().zip(self.max.iter_mut()).zip(p) {
            *mn = mn.min(v);
            *mx = mx.max(v);
        }
    }

    fn vazia(&self) -> bool {
        self.min[0] > self.max[0]
    }
}

/// Uma placa de bancada: a caixa dela no sistema do móvel (a base em `max[2]` do trecho).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PlacaDeBancada {
    pub(super) min: [f64; 3],
    pub(super) max: [f64; 3],
}

/// Para que lado do trecho fica a frente (a bancada avança por ali). Sem frente, é `MenosY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LadoDaFrente {
    MenosX,
    MaisX,
    MenosY,
    MaisY,
}

/// O lado da frente de um trecho: a frente é a parte mais fina das frentes no plano; o lado é o do
/// centro dela em relação ao centro do trecho.
fn lado_da_frente(caixa: &Caixa, frentes: Option<&Caixa>) -> LadoDaFrente {
    let Some(f) = frentes.filter(|f| !f.vazia()) else {
        return LadoDaFrente::MenosY;
    };
    let eixo = if f.max[0] - f.min[0] <= f.max[1] - f.min[1] {
        0
    } else {
        1
    };
    let deslocamento = (f.min[eixo] + f.max[eixo]) - (caixa.min[eixo] + caixa.max[eixo]);
    match (eixo, deslocamento >= 0.0) {
        (0, false) => LadoDaFrente::MenosX,
        (0, true) => LadoDaFrente::MaisX,
        (_, false) => LadoDaFrente::MenosY,
        (_, true) => LadoDaFrente::MaisY,
    }
}

/// O retângulo `r` (`[x0, x1, y0, y1]`) menos as placas `postas`, em retângulos sem sobreposição.
fn subtrair_de_placas(r: [f64; 4], postas: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let mut restos = vec![r];
    for p in postas {
        restos = restos
            .iter()
            .flat_map(|q| subtrair_retangulo(*q, *p))
            .collect();
    }
    restos
}

/// `r` menos `p`, em até quatro retângulos disjuntos.
fn subtrair_retangulo(r: [f64; 4], p: [f64; 4]) -> Vec<[f64; 4]> {
    let (ix0, ix1) = (r[0].max(p[0]), r[1].min(p[1]));
    let (iy0, iy1) = (r[2].max(p[2]), r[3].min(p[3]));
    if ix0 >= ix1 || iy0 >= iy1 {
        return vec![r];
    }
    let mut sobra = Vec::new();
    if r[0] < ix0 {
        sobra.push([r[0], ix0, r[2], r[3]]);
    }
    if ix1 < r[1] {
        sobra.push([ix1, r[1], r[2], r[3]]);
    }
    if r[2] < iy0 {
        sobra.push([ix0, ix1, r[2], iy0]);
    }
    if iy1 < r[3] {
        sobra.push([ix0, ix1, iy1, r[3]]);
    }
    sobra
}

/// As placas da bancada do móvel, no sistema do móvel. Sem `bancada`, ou sem chapa com corpo, não
/// sai nada.
pub(super) fn placas_da_bancada(projeto: &Projeto, movel: Id<Movel>) -> Vec<PlacaDeBancada> {
    let Some(bancada) = projeto.obter(movel).and_then(|m| m.bancada.as_ref()) else {
        return Vec::new();
    };
    // A caixa geral conta todas as chapas, como na cena (a de fechamento inclusive).
    let mut geral = Caixa::VAZIA;
    // Por trecho: a caixa das chapas dele e a das frentes (portas e frentes de gaveta).
    let mut trechos: Vec<(u8, Caixa, Caixa)> = Vec::new();
    let mut chapa_sem_trecho = false;
    let mut com_chapa = false;
    for (_, chapa) in projeto.chapas_do_movel(movel) {
        let cantos = cantos_da_chapa_na(chapa, &chapa.posicao);
        if !cantos.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        com_chapa = true;
        for canto in &cantos {
            geral.incluir(*canto);
        }
        match chapa.chave().map(|k| k.trecho) {
            Some(trecho) => {
                let indice = match trechos.iter().position(|(t, _, _)| *t == trecho) {
                    Some(i) => i,
                    None => {
                        trechos.push((trecho, Caixa::VAZIA, Caixa::VAZIA));
                        trechos.len() - 1
                    }
                };
                let frente = matches!(
                    chapa.papel,
                    Papel::Porta | Papel::FrenteGaveta | Papel::FrenteFixa
                );
                for canto in &cantos {
                    trechos[indice].1.incluir(*canto);
                    if frente {
                        trechos[indice].2.incluir(*canto);
                    }
                }
            }
            None => chapa_sem_trecho = true,
        }
    }
    if !com_chapa || geral.vazia() {
        return Vec::new();
    }
    trechos.sort_by_key(|(t, _, _)| *t);
    // Móvel em L ou U (mais de um trecho, todos com chave): uma placa por trecho. Os demais, a
    // caixa envolvente.
    let locais: Vec<(Caixa, Option<Caixa>)> = if trechos.len() > 1 && !chapa_sem_trecho {
        trechos
            .into_iter()
            .map(|(_, caixa, frentes)| (caixa, (!frentes.vazia()).then_some(frentes)))
            .collect()
    } else {
        vec![(geral, None)]
    };
    let avanco = bancada.avanco_frontal_mm;
    let espessura = bancada.espessura_mm;
    let mut postas: Vec<[f64; 4]> = Vec::new();
    let mut placas = Vec::new();
    for (caixa, frentes) in &locais {
        if caixa.vazia() {
            continue;
        }
        let [x0, x1, y0, y1] = [caixa.min[0], caixa.max[0], caixa.min[1], caixa.max[1]];
        // A placa avança pelo lado da frente do trecho.
        let inteira = match lado_da_frente(caixa, frentes.as_ref()) {
            LadoDaFrente::MenosY => [x0, x1, y0 - avanco, y1],
            LadoDaFrente::MaisY => [x0, x1, y0, y1 + avanco],
            LadoDaFrente::MenosX => [x0 - avanco, x1, y0, y1],
            LadoDaFrente::MaisX => [x0, x1 + avanco, y0, y1],
        };
        for [px0, px1, py0, py1] in subtrair_de_placas(inteira, &postas) {
            let (dx, dy) = (px1 - px0, py1 - py0);
            if !(dx > 1e-6 && dy > 1e-6 && espessura > 1e-6) {
                continue;
            }
            postas.push([px0, px1, py0, py1]);
            placas.push(PlacaDeBancada {
                min: [px0, py0, caixa.max[2]],
                max: [px1, py1, caixa.max[2] + espessura],
            });
        }
    }
    placas
}
