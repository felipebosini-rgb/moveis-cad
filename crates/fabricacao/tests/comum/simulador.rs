//! Simulador de remoção de material: a prova independente da trajetória.
//!
//! Não usa nenhuma conta de produção: só lê os [`Movimento`]s. A chapa é uma grade de alturas.
//! Cada célula guarda a menor altura (z) que a ferramenta alcançou sobre o centro dela; zero é
//! chapa intacta. Cada amostra do movimento carimba o disco da ferramenta (diâmetro dado),
//! então o que sai do material é o que a fresa realmente varre.

#![allow(dead_code)]

use fabricacao::trajetoria::Movimento;

/// Grade de alturas de uma chapa, em micrômetros. `passo` é o lado da célula.
pub struct Grade {
    passo: i64,
    /// Canto inferior esquerdo da janela, em micrômetros da chapa.
    x0: i64,
    y0: i64,
    nx: usize,
    ny: usize,
    /// Menor z que a ferramenta alcançou em cada célula (0 = intacta). Índice `j * nx + i`.
    fundo: Vec<i64>,
    /// Amostras de rápidos que entraram em material (o disco da ferramenta encontrou uma célula
    /// com o topo acima da ponta): `(x, y, z)` em micrômetros da chapa. Vazio é o certo.
    rapidos_em_material: Vec<(i64, i64, i64)>,
}

impl Grade {
    /// Grade para uma chapa de `comprimento` (X) por `largura` (Y), em micrômetros.
    pub fn nova(comprimento: i64, largura: i64, passo: i64) -> Self {
        Self::janela(0, 0, comprimento, largura, passo)
    }

    /// Grade só da janela de `comprimento` por `largura` a partir de `(x0, y0)`: para simular um
    /// trecho da chapa sem alocar a chapa inteira. Movimentos fora da janela não contam.
    pub fn janela(x0: i64, y0: i64, comprimento: i64, largura: i64, passo: i64) -> Self {
        let nx = ((comprimento + passo - 1) / passo) as usize;
        let ny = ((largura + passo - 1) / passo) as usize;
        Grade {
            passo,
            x0,
            y0,
            nx,
            ny,
            fundo: vec![0; nx * ny],
            rapidos_em_material: Vec::new(),
        }
    }

    pub fn passo(&self) -> i64 {
        self.passo
    }

    /// Centro (x, y) da célula `(i, j)`, em micrômetros.
    pub fn centro(&self, i: usize, j: usize) -> (i64, i64) {
        (
            self.x0 + i as i64 * self.passo + self.passo / 2,
            self.y0 + j as i64 * self.passo + self.passo / 2,
        )
    }

    /// Executa os movimentos em sequência. O ponto inicial é o do primeiro movimento.
    pub fn executar(&mut self, movimentos: &[Movimento], diametro: i64) {
        let (ox, oy) = (self.x0 as f64, self.y0 as f64);
        let mut atual: Option<(f64, f64, f64)> = None;
        for m in movimentos {
            match *m {
                Movimento::Rapido { x, y, z } => {
                    let fim = (x as f64 - ox, y as f64 - oy, z as f64);
                    let ini = atual.unwrap_or(fim);
                    self.conferir_rapido(ini, fim, diametro);
                    self.linha(ini, fim, diametro);
                    atual = Some(fim);
                }
                Movimento::Corte { x, y, z, .. } => {
                    let fim = (x as f64 - ox, y as f64 - oy, z as f64);
                    let ini = atual.unwrap_or(fim);
                    self.linha(ini, fim, diametro);
                    atual = Some(fim);
                }
                Movimento::Arco {
                    x,
                    y,
                    z,
                    cx,
                    cy,
                    horario,
                    ..
                } => {
                    let fim = (x as f64 - ox, y as f64 - oy, z as f64);
                    let ini = atual.unwrap_or(fim);
                    self.arco(
                        ini,
                        fim,
                        (cx as f64 - ox, cy as f64 - oy),
                        horario,
                        diametro,
                    );
                    atual = Some(fim);
                }
            }
        }
    }

    /// Os rápidos que entraram em material (ver o campo). Vazio é o certo: nenhum rápido passa
    /// dentro de material.
    pub fn rapidos_em_material(&self) -> &[(i64, i64, i64)] {
        &self.rapidos_em_material
    }

    /// Confere um rápido: se alguma amostra dele, com o disco da ferramenta, bate numa célula cujo
    /// topo (o `fundo` dela) está acima da ponta, o rápido passa dentro de material.
    fn conferir_rapido(&mut self, ini: (f64, f64, f64), fim: (f64, f64, f64), diametro: i64) {
        let (dx, dy, dz) = (fim.0 - ini.0, fim.1 - ini.1, fim.2 - ini.2);
        let comprimento = (dx * dx + dy * dy + dz * dz).sqrt();
        let n = (comprimento / self.amostra()).ceil().max(1.0) as usize;
        let raio = diametro as f64 / 2.0;
        let passo = self.passo as f64;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let (px, py, pz) = (ini.0 + dx * t, ini.1 + dy * t, ini.2 + dz * t);
            let z = pz.round() as i64;
            let i_lo = ((px - raio) / passo - 0.5).ceil().max(0.0) as usize;
            let i_hi = ((px + raio) / passo - 0.5)
                .floor()
                .min((self.nx - 1) as f64);
            let j_lo = ((py - raio) / passo - 0.5).ceil().max(0.0) as usize;
            let j_hi = ((py + raio) / passo - 0.5)
                .floor()
                .min((self.ny - 1) as f64);
            if i_hi < 0.0 || j_hi < 0.0 {
                continue;
            }
            for j in j_lo..=(j_hi as usize) {
                for i in i_lo..=(i_hi as usize) {
                    let (cx, cy) = (
                        i as f64 * passo + passo / 2.0,
                        j as f64 * passo + passo / 2.0,
                    );
                    let (ex, ey) = (cx - px, cy - py);
                    if ex * ex + ey * ey <= raio * raio && z < self.fundo[j * self.nx + i] {
                        self.rapidos_em_material
                            .push((px.round() as i64, py.round() as i64, z));
                        return;
                    }
                }
            }
        }
    }

    /// Amostras por passo: meio passo de célula, para não pular nenhuma.
    fn amostra(&self) -> f64 {
        (self.passo / 2).max(1) as f64
    }

    fn linha(&mut self, ini: (f64, f64, f64), fim: (f64, f64, f64), diametro: i64) {
        let (dx, dy, dz) = (fim.0 - ini.0, fim.1 - ini.1, fim.2 - ini.2);
        let comprimento = (dx * dx + dy * dy + dz * dz).sqrt();
        let n = (comprimento / self.amostra()).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let p = (ini.0 + dx * t, ini.1 + dy * t, ini.2 + dz * t);
            self.carimba(p, diametro);
        }
    }

    fn arco(
        &mut self,
        ini: (f64, f64, f64),
        fim: (f64, f64, f64),
        c: (f64, f64),
        horario: bool,
        diametro: i64,
    ) {
        use std::f64::consts::PI;
        let r0 = (ini.0 - c.0).hypot(ini.1 - c.1);
        let r1 = (fim.0 - c.0).hypot(fim.1 - c.1);
        let a0 = (ini.1 - c.1).atan2(ini.0 - c.0);
        let a1 = (fim.1 - c.1).atan2(fim.0 - c.0);
        // Varredura com sinal: horário (visto de cima) é negativa. Início = fim dá volta inteira.
        let mut varredura = a1 - a0;
        if horario {
            while varredura >= 0.0 {
                varredura -= 2.0 * PI;
            }
        } else {
            while varredura <= 0.0 {
                varredura += 2.0 * PI;
            }
        }
        let raio_medio = (r0 + r1) / 2.0;
        let comprimento = varredura.abs() * raio_medio.max(1.0);
        let n = (comprimento / self.amostra()).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let ang = a0 + varredura * t;
            let raio = r0 + (r1 - r0) * t;
            let p = (
                c.0 + raio * ang.cos(),
                c.1 + raio * ang.sin(),
                ini.2 + (fim.2 - ini.2) * t,
            );
            self.carimba(p, diametro);
        }
    }

    /// Carimba o disco da ferramenta com centro em `p` (z = altura da ponta).
    fn carimba(&mut self, p: (f64, f64, f64), diametro: i64) {
        let (px, py, pz) = p;
        if pz >= 0.0 {
            return;
        }
        let raio = diametro as f64 / 2.0;
        let passo = self.passo as f64;
        // Coordenadas locais: `carimba` recebe o ponto já descontado da origem da janela.
        let i_lo = ((px - raio) / passo - 0.5).ceil().max(0.0) as usize;
        let i_hi = ((px + raio) / passo - 0.5)
            .floor()
            .min((self.nx - 1) as f64);
        let j_lo = ((py - raio) / passo - 0.5).ceil().max(0.0) as usize;
        let j_hi = ((py + raio) / passo - 0.5)
            .floor()
            .min((self.ny - 1) as f64);
        if i_hi < 0.0 || j_hi < 0.0 {
            return;
        }
        let z = pz.round() as i64;
        for j in j_lo..=(j_hi as usize) {
            for i in i_lo..=(i_hi as usize) {
                let (cx, cy) = (
                    i as f64 * passo + passo / 2.0,
                    j as f64 * passo + passo / 2.0,
                );
                let (dx, dy) = (cx - px, cy - py);
                if dx * dx + dy * dy <= raio * raio {
                    let idx = j * self.nx + i;
                    if z < self.fundo[idx] {
                        self.fundo[idx] = z;
                    }
                }
            }
        }
    }

    /// Menor z alcançado no centro da célula que contém `(x, y)`.
    pub fn fundo_em(&self, x: i64, y: i64) -> i64 {
        let i = ((x - self.x0).div_euclid(self.passo)).clamp(0, self.nx as i64 - 1) as usize;
        let j = ((y - self.y0).div_euclid(self.passo)).clamp(0, self.ny as i64 - 1) as usize;
        self.fundo[j * self.nx + i]
    }

    /// Células cortadas (menor z abaixo de zero) cujo centro não passa em `permitido`:
    /// remoção onde não devia. Devolve `(x, y, z)` do centro, em ordem de varredura.
    pub fn cortes_fora_do_permitido(
        &self,
        permitido: impl Fn(i64, i64) -> bool,
    ) -> Vec<(i64, i64, i64)> {
        self.celulas()
            .filter(|&(x, y, z)| z < 0 && !permitido(x, y))
            .collect()
    }

    /// Células cujo centro está em `deve` e que não chegaram a `ate` (z negativo), com folga
    /// `tolerancia`: material que devia sair e ficou.
    pub fn faltou(
        &self,
        deve: impl Fn(i64, i64) -> bool,
        ate: i64,
        tolerancia: i64,
    ) -> Vec<(i64, i64, i64)> {
        self.celulas()
            .filter(|&(x, y, z)| deve(x, y) && z > ate + tolerancia)
            .collect()
    }

    /// Células que foram cortadas mais fundo que `limite` (um z mais baixo que ele).
    pub fn abaixo_de(&self, limite: i64) -> Vec<(i64, i64, i64)> {
        self.celulas().filter(|&(_, _, z)| z < limite).collect()
    }

    /// Todas as células como `(x, y, z)` dos centros, em ordem de varredura.
    pub fn celulas(&self) -> impl Iterator<Item = (i64, i64, i64)> + '_ {
        (0..self.ny).flat_map(move |j| {
            (0..self.nx).map(move |i| {
                let (x, y) = self.centro(i, j);
                (x, y, self.fundo[j * self.nx + i])
            })
        })
    }

    /// Área cortada (qualquer profundidade), em mm².
    pub fn area_cortada_mm2(&self) -> f64 {
        let n = self.celulas().filter(|&(_, _, z)| z < 0).count() as f64;
        let lado = self.passo as f64 / 1_000.0;
        n * lado * lado
    }
}
