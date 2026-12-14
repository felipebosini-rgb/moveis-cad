//! Índice espacial determinístico em grade regular (regra PRE-07).
//!
//! Usa células quadradas fixas (`tamanho_celula` em mm) e devolve sempre índices ordenados e sem
//! duplicatas, garantindo determinismo completo e tempo O(1) amortizado por consulta local.

use std::collections::HashMap;

/// Caixa envolvente alinhada aos eixos em milímetros.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa2D {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Caixa2D {
    pub fn de_segmento(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Caixa2D {
            min_x: x1.min(x2),
            min_y: y1.min(y2),
            max_x: x1.max(x2),
            max_y: y1.max(y2),
        }
    }

    pub fn expandir(self, margem: f64) -> Self {
        Caixa2D {
            min_x: self.min_x - margem,
            min_y: self.min_y - margem,
            max_x: self.max_x + margem,
            max_y: self.max_y + margem,
        }
    }

    pub fn sobrepoe(&self, outra: &Caixa2D) -> bool {
        self.min_x <= outra.max_x
            && self.max_x >= outra.min_x
            && self.min_y <= outra.max_y
            && self.max_y >= outra.min_y
    }
}

/// Acima deste número de células por eixo, a caixa não entra na grade: fica numa lista à parte,
/// conferida em toda consulta. Assim nenhuma caixa grande se perde (M1), e a memória não explode.
const LIMITE_CELULAS_POR_EIXO: i64 = 256;

/// Grade espacial simples para consulta rápida de candidatos próximos.
pub struct GradeEspacial {
    inv_celula: f64,
    celulas: HashMap<(i64, i64), Vec<usize>>,
    grandes: Vec<(usize, Caixa2D)>,
}

impl GradeEspacial {
    /// Cria uma grade vazia com célula quadrada de lado `tamanho_celula_mm`.
    pub fn nova(tamanho_celula_mm: f64) -> Self {
        let lado = tamanho_celula_mm.max(1.0);
        GradeEspacial {
            inv_celula: 1.0 / lado,
            celulas: HashMap::new(),
            grandes: Vec::new(),
        }
    }

    fn faixa(&self, caixa: Caixa2D) -> Option<(i64, i64, i64, i64)> {
        if !caixa.min_x.is_finite()
            || !caixa.min_y.is_finite()
            || !caixa.max_x.is_finite()
            || !caixa.max_y.is_finite()
        {
            return None;
        }
        let gx0 = (caixa.min_x * self.inv_celula).floor() as i64;
        let gy0 = (caixa.min_y * self.inv_celula).floor() as i64;
        let gx1 = (caixa.max_x * self.inv_celula).floor() as i64;
        let gy1 = (caixa.max_y * self.inv_celula).floor() as i64;
        Some((gx0, gy0, gx1, gy1))
    }

    /// Insere o índice `id` em todas as células cobertas por `caixa` (ou na lista das grandes).
    pub fn inserir(&mut self, id: usize, caixa: Caixa2D) {
        let Some((gx0, gy0, gx1, gy1)) = self.faixa(caixa) else {
            return;
        };
        if gx1.saturating_sub(gx0) > LIMITE_CELULAS_POR_EIXO
            || gy1.saturating_sub(gy0) > LIMITE_CELULAS_POR_EIXO
        {
            self.grandes.push((id, caixa));
            return;
        }
        for gx in gx0..=gx1 {
            for gy in gy0..=gy1 {
                self.celulas.entry((gx, gy)).or_default().push(id);
            }
        }
    }

    /// Coleta todos os índices que tocam `caixa`, ordenados e sem duplicatas.
    pub fn consultar(&self, caixa: Caixa2D, saida: &mut Vec<usize>) {
        saida.clear();
        let Some((gx0, gy0, gx1, gy1)) = self.faixa(caixa) else {
            return;
        };
        if gx1.saturating_sub(gx0) > LIMITE_CELULAS_POR_EIXO
            || gy1.saturating_sub(gy0) > LIMITE_CELULAS_POR_EIXO
        {
            // Consulta enorme: varre só as células ocupadas que caem na faixa.
            for (&(gx, gy), lista) in &self.celulas {
                if (gx0..=gx1).contains(&gx) && (gy0..=gy1).contains(&gy) {
                    saida.extend_from_slice(lista);
                }
            }
        } else {
            for gx in gx0..=gx1 {
                for gy in gy0..=gy1 {
                    if let Some(lista) = self.celulas.get(&(gx, gy)) {
                        saida.extend_from_slice(lista);
                    }
                }
            }
        }
        for &(id, c) in &self.grandes {
            if c.sobrepoe(&caixa) {
                saida.push(id);
            }
        }
        saida.sort_unstable();
        saida.dedup();
    }
}
