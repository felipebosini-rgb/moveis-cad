//! Louças e metais gerados por código (PR 7): bacia, cubas de banheiro, lavatório, pia de cozinha,
//! torneira, chuveiro, box de vidro e banheira. As mesmas regras dos eletrodomésticos: a caixa é
//! exatamente a medida, as partes de tamanho fixo não esticam, cada peça encosta em outra, e as
//! cubas e a banheira são ocas de verdade (fundo, paredes e ralo). As curvas usam [`LADOS_CURVA`]
//! lados, para não parecerem facetadas a 1 m.
//!
//! Referencial: X é a largura, Y a profundidade e Z a altura; a frente fica em −Y.

use modelo::{FormaDaCuba, MontagemDaTorneira, ObjetoParametrico, TipoParametrico};

use crate::desenho::{Desenho, Faixa, Mat, P3, media};

/// Lados das curvas (bacia, cubas redondas, banheira e peças redondas). Múltiplo de 4, para haver
/// vértices nos eixos e a caixa da malha bater com a medida. 96 lados não mostram facetas a 1 m (M2).
pub(crate) const LADOS_CURVA: usize = 96;
/// Espessura da borda (o alto da cuba de embutir e da pia, que assenta no tampo) (mm).
pub(crate) const ESPESSURA_DA_BORDA_MM: f64 = 10.0;
/// Raio do canto da cuba retangular de apoio e do lavatório (mm): o canto não é vivo (M1).
const RAIO_CUBA_RETANGULAR_MM: f64 = 40.0;
const RAIO_LAVATORIO_MM: f64 = 60.0;
/// Segmentos por canto arredondado da banheira.
pub(crate) const SEG_CANTO: usize = 12;
/// Profundidade da caixa acoplada da bacia, no fundo do objeto (mm).
pub(crate) const CAIXA_ACOPLADA_MM: f64 = 180.0;
/// Largura da moldura (borda) das cubas embutidas e da pia (mm).
const BORDA_MM: f64 = 15.0;
/// Espessura da parede da bacia (mm).
const PAREDE_BACIA_MM: f64 = 40.0;
/// Quanto a frente do corpo traseiro da bacia fica dentro da parede do vaso (mm).
const RECUO_DO_CORPO_MM: f64 = 0.2;
/// Escala do pé do vaso: o pé tem 0,8 da largura e do comprimento da bacia (I2, segunda rodada).
const ESCALA_DO_PE: f64 = 0.80;
/// Alturas dos anéis da parede do vaso, de 0 (o pé, em 40 mm) a 1 (a borda), como fração da altura útil.
const FRACOES_DO_VASO: [f64; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];

/// Desenha a receita de um tipo de louça ou metal.
pub(crate) fn desenhar(d: &mut Desenho, r: &ObjetoParametrico) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    match r.tipo {
        TipoParametrico::Bacia { com_caixa } => bacia(d, (hl, hp), a, com_caixa),
        TipoParametrico::CubaDeBanheiro { forma } => cuba_de_banheiro(d, (hl, hp), a, forma),
        TipoParametrico::Lavatorio { com_coluna } => lavatorio(d, (hl, hp), a, com_coluna),
        TipoParametrico::PiaDeCozinha { duas_cubas } => pia(d, (hl, hp), a, duas_cubas),
        TipoParametrico::Torneira { montagem } => torneira(d, (hl, hp), a, montagem),
        TipoParametrico::Chuveiro { de_parede } => chuveiro(d, (hl, hp), a, de_parede),
        TipoParametrico::BoxDeVidro { de_canto } => box_de_vidro(d, (hl, hp), a, de_canto),
        TipoParametrico::Banheira { de_embutir } => banheira(d, (hl, hp), a, de_embutir),
        // Os eletrodomésticos e o tanque são desenhados em `modelos`.
        _ => {}
    }
}

/// Os pontos de uma elipse de semieixos `rx` e `ry`, centrada em `c`, com `n` vértices.
pub(crate) fn elipse(c: [f64; 2], rx: f64, ry: f64, n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [c[0] + rx * a.cos(), c[1] + ry * a.sin()]
        })
        .collect()
}

/// Os pontos de um retângulo de cantos arredondados (meias-medidas `hl` e `hp`, raio `r`), com `seg`
/// segmentos por canto. Convexo, com vértices nos eixos (a caixa dele é exatamente `2·hl` por `2·hp`).
pub(crate) fn retangulo_arredondado(hl: f64, hp: f64, r: f64, seg: usize) -> Vec<[f64; 2]> {
    let cantos = [
        (hl - r, hp - r, 0.0),
        (-hl + r, hp - r, 90.0),
        (-hl + r, -hp + r, 180.0),
        (hl - r, -hp + r, 270.0),
    ];
    let mut pontos = Vec::with_capacity(4 * (seg + 1));
    for (cx, cy, inicio) in cantos {
        for j in 0..=seg {
            let a = (inicio + 90.0 * j as f64 / seg as f64).to_radians();
            pontos.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    pontos
}

/// Uma peça de caixa (um sólido só), com o nome e o material dados.
fn caixa_peca(d: &mut Desenho, nome: &'static str, mat: Mat, x: Faixa, y: Faixa, z: Faixa) {
    let peca = d.peca(nome, mat);
    d.caixa(peca, x, y, z);
}

/// Uma peça de cilindro de eixo `eixo` (0 = X, 1 = Y, 2 = Z), com [`LADOS_CURVA`] lados.
fn cilindro_peca(
    d: &mut Desenho,
    nome: &'static str,
    mat: Mat,
    eixo: usize,
    centro: [f64; 3],
    raio: f64,
    comprimento: f64,
) {
    let peca = d.peca(nome, mat);
    d.cilindro(peca, eixo, centro, raio, comprimento, LADOS_CURVA);
}

/// Um disco de semieixos `rx` e `ry` (em XY, centrado em `c`), de `z.0` a `z.1`, feito de cunhas.
fn disco(d: &mut Desenho, nome: &'static str, mat: Mat, c: [f64; 2], rx: f64, ry: f64, z: Faixa) {
    let peca = d.peca(nome, mat);
    d.prisma(peca, &elipse(c, rx, ry, LADOS_CURVA), z);
}

/// Um anel de elipses (parede redonda), de `z.0` a `z.1`: a externa de semieixos `ext`, a interna `int`.
fn anel_de_elipse(
    d: &mut Desenho,
    nome: &'static str,
    mat: Mat,
    c: [f64; 2],
    ext: (f64, f64),
    int: (f64, f64),
    z: Faixa,
) {
    let n = LADOS_CURVA;
    let peca = d.peca(nome, mat);
    d.anel(
        peca,
        &elipse(c, ext.0, ext.1, n),
        &elipse(c, int.0, int.1, n),
        z,
    );
}

/// O ralo: um disco de 36 mm de diâmetro e 1 mm de espessura, rente ao fundo da cuba (de `z` para
/// cima). Não é um botão saliente (M3).
fn ralo(d: &mut Desenho, x: f64, y: f64, z: f64) {
    cilindro_peca(d, "Ralo", Mat::Inox, 2, [x, y, z], 18.0, 1.0);
}

/// Uma cuba de canto arredondado (raio `raio`, na parte de fora): fundo de `fundo` mm de `z0` para cima e
/// parede de `parede` de espessura até `z1`. A parede segue o canto por dentro (raio `raio − parede`).
fn cuba_redonda_de_canto(
    d: &mut Desenho,
    (hl, hp): (f64, f64),
    z0: f64,
    fundo: f64,
    z1: f64,
    raio: f64,
    parede: f64,
) {
    let externo = retangulo_arredondado(hl, hp, raio, SEG_CANTO);
    let interno = retangulo_arredondado(hl - parede, hp - parede, raio - parede, SEG_CANTO);
    let peca_fundo = d.peca("Fundo da cuba", Mat::Acabamento);
    d.prisma(peca_fundo, &externo, (z0, z0 + fundo));
    let peca_parede = d.peca("Parede da cuba", Mat::Acabamento);
    d.anel(peca_parede, &externo, &interno, (z0 + fundo, z1));
}

/// Um anel da casca: a altura, e as elipses externa e interna nela.
type Anel = (f64, Vec<[f64; 2]>, Vec<[f64; 2]>);

/// Uma casca de anéis (parede de peça redonda, I2 da segunda rodada): cada anel é um par de elipses
/// (externa e interna) numa altura. Entre dois anéis seguidos, as faces de fora e de dentro ligam os
/// vértices de mesmo índice; a parede é contínua, sem degraus, e fechada por uma face em cada ponta (a
/// de baixo e a de cima), que é um anel plano. Os anéis podem ter tamanhos diferentes.
fn casca_de_aneis(d: &mut Desenho, nome: &'static str, mat: Mat, aneis: &[Anel]) {
    let peca = d.peca(nome, mat);
    let n = LADOS_CURVA;
    let ponto = |xy: [f64; 2], z: f64| -> P3 { [xy[0], xy[1], z] };
    for k in 0..aneis.len().saturating_sub(1) {
        let (z0, ext0, int0) = (aneis[k].0, &aneis[k].1, &aneis[k].2);
        let (z1, ext1, int1) = (aneis[k + 1].0, &aneis[k + 1].1, &aneis[k + 1].2);
        for i in 0..n {
            let j = (i + 1) % n;
            let e = [
                ponto(ext0[i], z0),
                ponto(ext0[j], z0),
                ponto(ext1[j], z1),
                ponto(ext1[i], z1),
            ];
            let it = [
                ponto(int0[i], z0),
                ponto(int0[j], z0),
                ponto(int1[j], z1),
                ponto(int1[i], z1),
            ];
            // O centro de cada face é o da parede naquele trecho (dentro do material).
            let centro = media(&[e[0], e[1], e[2], e[3], it[0], it[1], it[2], it[3]]);
            d.poligono(peca, &e, centro);
            d.poligono(peca, &it, centro);
        }
    }
    // As duas pontas: o anel de baixo (o primeiro) e o de cima (o último), cada um com o centro da
    // parede naquele trecho.
    let m = aneis.len();
    if m >= 2 {
        for (plano, vizinho) in [(0, 1), (m - 1, m - 2)] {
            let (z, ext, int) = (aneis[plano].0, &aneis[plano].1, &aneis[plano].2);
            let (zv, extv, intv) = (aneis[vizinho].0, &aneis[vizinho].1, &aneis[vizinho].2);
            for i in 0..n {
                let j = (i + 1) % n;
                let face = [
                    ponto(ext[i], z),
                    ponto(ext[j], z),
                    ponto(int[j], z),
                    ponto(int[i], z),
                ];
                let centro = media(&[
                    ponto(ext[i], z),
                    ponto(ext[j], z),
                    ponto(int[i], z),
                    ponto(int[j], z),
                    ponto(extv[i], zv),
                    ponto(extv[j], zv),
                    ponto(intv[i], zv),
                    ponto(intv[j], zv),
                ]);
                d.poligono(peca, &face, centro);
            }
        }
    }
}

/// A cuba embutida (de embutir, e a da pia): a borda assenta no tampo, no alto (`a` − 10 a `a`), e a
/// cuba pende abaixo dela. A borda tem canto de raio 60 por fora e 45 por dentro; a cuba fica 5 mm
/// dentro dela, com canto de raio 55 por fora e 30 por dentro (parede de 25 mm), como a banheira (I3,
/// segunda rodada). Os cantos de dentro não são quadrados. `centros` são os X dos ralos (uma cuba cada);
/// `divisoria` põe a parede entre duas cubas.
fn embutida(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, centros: &[f64], divisoria: bool) {
    let borda_fora = retangulo_arredondado(hl, hp, 60.0, SEG_CANTO);
    let borda_dentro = retangulo_arredondado(hl - BORDA_MM, hp - BORDA_MM, 45.0, SEG_CANTO);
    let peca_borda = d.peca("Borda", Mat::Acabamento);
    d.anel(
        peca_borda,
        &borda_fora,
        &borda_dentro,
        (a - ESPESSURA_DA_BORDA_MM, a),
    );
    // As paredes sobem 2 mm para dentro da borda (ela prende o conjunto ao tampo).
    let cuba_fora = retangulo_arredondado(hl - 5.0, hp - 5.0, 55.0, SEG_CANTO);
    let cuba_dentro = retangulo_arredondado(hl - 30.0, hp - 30.0, 30.0, SEG_CANTO);
    let peca_fundo = d.peca("Fundo da cuba", Mat::Acabamento);
    d.prisma(peca_fundo, &cuba_fora, (0.0, 20.0));
    let peca_parede = d.peca("Parede da cuba", Mat::Acabamento);
    d.anel(peca_parede, &cuba_fora, &cuba_dentro, (20.0, a - 8.0));
    if divisoria {
        caixa_peca(
            d,
            "Divisória",
            Mat::Acabamento,
            (-12.5, 12.5),
            (-hp + 30.0, hp - 30.0),
            (20.0, a - 8.0),
        );
    }
    for &cx in centros {
        ralo(d, cx, 0.0, 20.0);
    }
}

/// A bacia (vaso sanitário). A planta é uma elipse de largura `L` (o contorno é a elipse dentro do
/// retângulo L × P): na frente, `−hp`; a caixa acoplada, de 180 mm, ocupa o fundo. A parede de 40 mm
/// vai até o topo do corpo (400 mm na acoplada; 370 na convencional), com assento de 20 mm e tampa
/// de 10 mm (a tampa fecha a bacia).
pub(crate) fn geometria_da_bacia(hl: f64, hp: f64, com_caixa: bool) -> (f64, f64, f64, f64) {
    let fim = if com_caixa {
        hp - CAIXA_ACOPLADA_MM
    } else {
        hp
    };
    // A elipse vai da frente (−hp) até `fim`: semieixo em Y e centro em Y.
    let ry = (fim + hp) / 2.0;
    let cy = (fim - hp) / 2.0;
    (hl, ry, cy, fim)
}

/// A escala do vaso na fração `u` da altura (0 no pé, 1 na borda): o perfil é curvo, com o pé
/// estreito e a borda larga (I2, segunda rodada).
fn escala_do_vaso(u: f64) -> f64 {
    ESCALA_DO_PE + (1.0 - ESCALA_DO_PE) * u.powf(1.5)
}

/// A planta em D do corpo traseiro, na escala do vaso nessa altura: a meia elipse da frente (de −x a +x,
/// passando por −y, com os mesmos vértices da elipse do vaso) e, atrás do centro `cy`, dois lados retos
/// até a parede `hp`. Convexa, com `LADOS_CURVA / 2 + 3` vértices.
pub(crate) fn planta_em_d(cy: f64, rx: f64, ry: f64, hp: f64) -> Vec<[f64; 2]> {
    let n = LADOS_CURVA;
    let mut pontos: Vec<[f64; 2]> = (n / 2..=n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [rx * a.cos(), cy + ry * a.sin()]
        })
        .collect();
    pontos.push([rx, hp]);
    pontos.push([-rx, hp]);
    pontos
}

/// O corpo traseiro da bacia: um sólido de planta em D (ver [`planta_em_d`]), do piso até o último
/// anel. Cada anel é `(altura, escala do vaso nela)`; entre dois anéis seguidos, cada lado da planta
/// é uma face plana, e as duas pontas são as tampas. As faces da frente são as da parede do vaso (os
/// mesmos vértices, nas mesmas alturas), então o contato é exato. O centro de cada face fica dentro do
/// corpo, para a normal sair para fora.
fn corpo_traseiro(d: &mut Desenho, cy: f64, rx: f64, ry: f64, hp: f64, alturas: &[(f64, f64)]) {
    let peca = d.peca("Corpo traseiro da bacia", Mat::Acabamento);
    // A frente fica RECUO_DO_CORPO_MM dentro da parede do vaso: as faces não são coplanares com as dela
    // (a malha não pode ter faces sobrepostas entre peças), e a distância é de 0,2 mm, invisível.
    let aneis: Vec<(f64, Vec<[f64; 2]>)> = alturas
        .iter()
        .map(|&(z, s)| {
            let (rxs, rys) = (rx * s - RECUO_DO_CORPO_MM, ry * s - RECUO_DO_CORPO_MM);
            (z, planta_em_d(cy, rxs, rys, hp))
        })
        .collect();
    let Some((z_piso, _)) = aneis.first() else {
        return;
    };
    let z_topo = aneis.last().map_or(*z_piso, |a| a.0);
    let meio = [0.0, (cy + hp) / 2.0, (z_piso + z_topo) / 2.0];
    let em_z =
        |pts: &[[f64; 2]], z: f64| -> Vec<P3> { pts.iter().map(|p| [p[0], p[1], z]).collect() };
    for par in aneis.windows(2) {
        let (z0, a) = (par[0].0, &par[0].1);
        let (z1, b) = (par[1].0, &par[1].1);
        let centro = [0.0, (cy + hp) / 2.0, (z0 + z1) / 2.0];
        let m = a.len();
        for i in 0..m {
            let j = (i + 1) % m;
            let face = [
                [a[i][0], a[i][1], z0],
                [a[j][0], a[j][1], z0],
                [b[j][0], b[j][1], z1],
                [b[i][0], b[i][1], z1],
            ];
            d.poligono(peca, &face, centro);
        }
    }
    let (piso, topo) = (&aneis[0], &aneis[aneis.len() - 1]);
    d.poligono(peca, &em_z(&piso.1, piso.0), meio);
    d.poligono(peca, &em_z(&topo.1, topo.0), meio);
}

fn bacia(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, com_caixa: bool) {
    let (rx, ry, cy, fim) = geometria_da_bacia(hl, hp, com_caixa);
    let c = [0.0, cy];
    // Acoplada: a caixa (48% da altura, 370 mm no típico) fecha o topo; convencional: a tampa fecha.
    let h = if com_caixa { a - 0.48 * a } else { a - 30.0 };
    // O pé (40 mm, na escala do pé) é o começo do corpo traseiro (abaixo): a parede começa no topo dele.
    // A parede é uma superfície contínua: seis anéis de elipse, da altura 40 mm até a borda, cada um na
    // escala da sua altura, ligados por faces inclinadas (I2). Cada anel tem [`LADOS_CURVA`] lados.
    let aneis: Vec<Anel> = FRACOES_DO_VASO
        .iter()
        .map(|&u| {
            let z = 40.0 + (h - 40.0) * u;
            let s = escala_do_vaso(u);
            (
                z,
                elipse(c, rx * s, ry * s, LADOS_CURVA),
                elipse(
                    c,
                    rx * s - PAREDE_BACIA_MM,
                    ry * s - PAREDE_BACIA_MM,
                    LADOS_CURVA,
                ),
            )
        })
        .collect();
    casca_de_aneis(d, "Parede da bacia", Mat::Acabamento, &aneis);
    anel_de_elipse(
        d,
        "Assento",
        Mat::Acabamento,
        c,
        (rx - 8.0, ry - 8.0),
        (rx - 48.0, ry - 48.0),
        (h, h + 20.0),
    );
    disco(
        d,
        "Tampa",
        Mat::Acabamento,
        c,
        rx - 8.0,
        ry - 8.0,
        (h + 20.0, h + 30.0),
    );
    // O corpo traseiro (I2, terceira rodada): planta em D, que começa no centro do oval e tem a largura
    // do vaso em cada altura (a frente é a meia elipse do vaso, sem vão; atrás, lados retos até a
    // parede). Ele sobe do piso até a caixa, que assenta no topo dele (acoplada), ou até a borda, na
    // altura dela (convencional). Na convencional, o topo fica 1 mm abaixo da borda: no mesmo plano, a
    // face de cima do corpo e a da parede se sobreporiam (z-fighting).
    let topo = if com_caixa { h - 20.0 } else { h - 1.0 };
    // O pé (de 0 a 40 mm) e as alturas da parede: a escala do vaso em cada uma delas.
    let mut alturas_do_corpo: Vec<(f64, f64)> = vec![(0.0, ESCALA_DO_PE), (40.0, ESCALA_DO_PE)];
    for &u in FRACOES_DO_VASO.iter().filter(|&&u| u > 0.0 && u < 1.0) {
        let z = 40.0 + (h - 40.0) * u;
        if z < topo {
            alturas_do_corpo.push((z, escala_do_vaso(u)));
        }
    }
    alturas_do_corpo.push((topo, escala_do_vaso((topo - 40.0) / (h - 40.0))));
    corpo_traseiro(d, cy, rx, ry, hp, &alturas_do_corpo);
    if com_caixa {
        // A caixa começa na borda de trás da tampa (sem entrar nela), desce 20 mm abaixo do topo da
        // bacia e vai até a parede: as duas se apoiam por uma face de contato.
        caixa_peca(
            d,
            "Caixa acoplada",
            Mat::Acabamento,
            (-rx, rx),
            (fim - 8.0, hp),
            (h - 20.0, a),
        );
    }
}

/// A cuba de banheiro: redonda ou retangular de apoio (sobre o tampo, fundo de 15 a 20 mm e paredes
/// de 30 a 35 mm), ou de embutir (a borda assenta no tampo, a cuba pende abaixo dele).
fn cuba_de_banheiro(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, forma: FormaDaCuba) {
    match forma {
        FormaDaCuba::ApoioRedonda => {
            disco(
                d,
                "Fundo da cuba",
                Mat::Acabamento,
                [0.0, 0.0],
                hl,
                hp,
                (0.0, 20.0),
            );
            anel_de_elipse(
                d,
                "Parede da cuba",
                Mat::Acabamento,
                [0.0, 0.0],
                (hl, hp),
                (hl - 30.0, hp - 30.0),
                (20.0, a),
            );
            ralo(d, 0.0, 0.0, 20.0);
        }
        FormaDaCuba::ApoioRetangular => {
            cuba_redonda_de_canto(d, (hl, hp), 0.0, 15.0, a, RAIO_CUBA_RETANGULAR_MM, 35.0);
            ralo(d, 0.0, 0.0, 15.0);
        }
        FormaDaCuba::Embutir => embutida(d, (hl, hp), a, &[0.0], false),
    }
}

/// O lavatório: com coluna (a bacia de 150 mm no alto, sobre uma coluna redonda de 120 mm de diâmetro
/// que assenta numa base) ou suspenso (a bacia de 150 mm, presa à parede, sem coluna).
fn lavatorio(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, com_coluna: bool) {
    if com_coluna {
        let z0 = a - 150.0;
        cuba_redonda_de_canto(d, (hl, hp), z0, 20.0, a, RAIO_LAVATORIO_MM, 40.0);
        // A coluna vai de 15 mm acima do piso até 5 mm dentro do fundo da bacia. O diâmetro dela é a
        // quarta parte da largura (proporcional à cuba), e não um tubo fino (M1).
        cilindro_peca(
            d,
            "Coluna",
            Mat::Acabamento,
            2,
            [0.0, 0.0, 15.0],
            hl / 4.0,
            z0 + 5.0 - 15.0,
        );
        caixa_peca(
            d,
            "Base da coluna",
            Mat::Acabamento,
            (-150.0, 150.0),
            (-120.0, 120.0),
            (0.0, 15.0),
        );
        ralo(d, 0.0, 0.0, z0 + 20.0);
    } else {
        cuba_redonda_de_canto(d, (hl, hp), 0.0, 20.0, a, RAIO_LAVATORIO_MM, 40.0);
        ralo(d, 0.0, 0.0, 20.0);
    }
}

/// A pia de cozinha de cuba inox: embutida, com a borda no alto. Uma cuba, ou duas, com a parede
/// divisória no meio e um ralo em cada uma.
fn pia(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, duas_cubas: bool) {
    if duas_cubas {
        embutida(d, (hl, hp), a, &[-hl / 2.0, hl / 2.0], true);
    } else {
        embutida(d, (hl, hp), a, &[0.0], false);
    }
}

/// A torneira. Na bancada (bica baixa ou alta): base redonda no fundo, coluna, bico que sai para a
/// frente (−Y) e alavanca no topo. Na parede: placa presa ao fundo e bico que sai dela para a frente.
fn torneira(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, montagem: MontagemDaTorneira) {
    match montagem {
        MontagemDaTorneira::BancadaBaixa | MontagemDaTorneira::BancadaAlta => {
            let baixa = montagem == MontagemDaTorneira::BancadaBaixa;
            // A base tem o raio de meia largura e encosta no fundo do objeto (em Y).
            let raio = hl;
            let yc = hp - raio;
            let (z_bico, z_coluna) = if baixa {
                (118.0, 130.0)
            } else {
                (280.0, 290.0)
            };
            cilindro_peca(
                d,
                "Base da torneira",
                Mat::Acabamento,
                2,
                [0.0, yc, 0.0],
                raio,
                10.0,
            );
            cilindro_peca(
                d,
                "Coluna da torneira",
                Mat::Acabamento,
                2,
                [0.0, yc, 10.0],
                0.8 * raio,
                z_coluna - 10.0,
            );
            cilindro_peca(
                d,
                "Bico",
                Mat::Acabamento,
                1,
                [0.0, -hp, z_bico],
                12.0,
                yc + hp,
            );
            cilindro_peca(
                d,
                "Alavanca",
                Mat::Acabamento,
                2,
                [0.0, yc, z_coluna],
                0.28 * raio,
                a - z_coluna,
            );
        }
        MontagemDaTorneira::Parede => {
            let placa = hp - 20.0;
            caixa_peca(
                d,
                "Placa de parede",
                Mat::Acabamento,
                (-hl, hl),
                (placa, hp),
                (0.0, a),
            );
            cilindro_peca(
                d,
                "Bico",
                Mat::Acabamento,
                1,
                [0.0, -hp, 40.0],
                14.0,
                placa + hp,
            );
        }
    }
}

/// O chuveiro. De parede: cabeça redonda na frente, braço horizontal até a placa presa na parede (no
/// fundo). De teto: cabeça redonda embaixo, haste e fixação no teto, no alto.
fn chuveiro(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, de_parede: bool) {
    if de_parede {
        // A cabeça encosta na frente do objeto (−hp) e tem o diâmetro da largura.
        let raio = hl;
        let yc = -hp + raio;
        disco(
            d,
            "Cabeça do chuveiro",
            Mat::Acabamento,
            [0.0, yc],
            raio,
            raio,
            (a - 15.0, a),
        );
        let fundo_da_cabeca = yc + raio;
        let placa = hp - 20.0;
        cilindro_peca(
            d,
            "Braço do chuveiro",
            Mat::Acabamento,
            1,
            [0.0, fundo_da_cabeca, a - 8.0],
            8.0,
            placa - fundo_da_cabeca,
        );
        caixa_peca(
            d,
            "Placa de parede",
            Mat::Acabamento,
            (-40.0, 40.0),
            (placa, hp),
            (0.0, a),
        );
    } else {
        disco(
            d,
            "Cabeça do chuveiro",
            Mat::Acabamento,
            [0.0, 0.0],
            hl,
            hp,
            (0.0, 15.0),
        );
        cilindro_peca(
            d,
            "Haste",
            Mat::Acabamento,
            2,
            [0.0, 0.0, 15.0],
            20.0,
            a - 30.0,
        );
        caixa_peca(
            d,
            "Fixação no teto",
            Mat::Acabamento,
            (-50.0, 50.0),
            (-50.0, 50.0),
            (a - 15.0, a),
        );
    }
}

/// O box de vidro. Reto de correr: dois painéis de vidro de 6 mm que correm num trilho, com dois
/// montantes nas pontas e perfis em cima e embaixo. De canto (I3, segunda rodada): um L de vidro claro,
/// na frente inteira (fixo e porta) e à esquerda, com trilhos e perfis. O fundo e a direita ficam
/// abertos: os perfis de encosto, de 8 mm, são o que chega às paredes do banheiro. Não há painel opaco.
/// O vidro é claro (B1).
fn box_de_vidro(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, de_canto: bool) {
    let vidro = (15.0, a - 20.0);
    if de_canto {
        // Vidro fixo da frente (da esquerda até o meio) e a porta (do meio até o encosto da direita).
        caixa_peca(
            d,
            "Vidro fixo da frente",
            Mat::VidroClaro,
            (-hl + 8.0, 0.0),
            (-hp, -hp + 8.0),
            vidro,
        );
        caixa_peca(
            d,
            "Vidro da porta",
            Mat::VidroClaro,
            (0.0, hl - 8.0),
            (-hp, -hp + 8.0),
            vidro,
        );
        // Vidro da lateral esquerda, de frente ao encosto do fundo.
        caixa_peca(
            d,
            "Vidro da lateral",
            Mat::VidroClaro,
            (-hl, -hl + 8.0),
            (-hp + 8.0, hp - 8.0),
            vidro,
        );
        // Montante do canto (entre o vidro da frente e o da lateral).
        caixa_peca(
            d,
            "Montante do canto",
            Mat::Acabamento,
            (-hl, -hl + 8.0),
            (-hp, -hp + 8.0),
            vidro,
        );
        // Perfis de encosto: o da direita (no fim da frente) e o do fundo (no fim da lateral). Vão de
        // piso a teto e chegam aos limites da caixa.
        caixa_peca(
            d,
            "Perfil de encosto",
            Mat::Acabamento,
            (hl - 8.0, hl),
            (-hp, -hp + 8.0),
            (0.0, a),
        );
        caixa_peca(
            d,
            "Perfil de encosto",
            Mat::Acabamento,
            (-hl, -hl + 8.0),
            (hp - 8.0, hp),
            (0.0, a),
        );
        // Trilhos em cima: o da frente (a porta corre nele) e o da lateral, que começa depois do canto.
        caixa_peca(
            d,
            "Trilho superior",
            Mat::Acabamento,
            (-hl, hl - 8.0),
            (-hp, -hp + 20.0),
            (a - 20.0, a),
        );
        caixa_peca(
            d,
            "Trilho superior",
            Mat::Acabamento,
            (-hl, -hl + 20.0),
            (-hp + 20.0, hp - 8.0),
            (a - 20.0, a),
        );
        // Perfis embaixo, com a mesma forma dos trilhos.
        caixa_peca(
            d,
            "Perfil do piso",
            Mat::Acabamento,
            (-hl, hl - 8.0),
            (-hp, -hp + 20.0),
            (0.0, 15.0),
        );
        caixa_peca(
            d,
            "Perfil do piso",
            Mat::Acabamento,
            (-hl, -hl + 20.0),
            (-hp + 20.0, hp - 8.0),
            (0.0, 15.0),
        );
    } else {
        caixa_peca(
            d,
            "Trilho superior",
            Mat::Acabamento,
            (-hl, hl),
            (-hp, hp),
            (a - 20.0, a),
        );
        caixa_peca(
            d,
            "Perfil do piso",
            Mat::Acabamento,
            (-hl, hl),
            (-hp, hp),
            (0.0, 15.0),
        );
        caixa_peca(
            d,
            "Montante",
            Mat::Acabamento,
            (-hl, -hl + 8.0),
            (-hp, hp),
            vidro,
        );
        caixa_peca(
            d,
            "Montante",
            Mat::Acabamento,
            (hl - 8.0, hl),
            (-hp, hp),
            vidro,
        );
        // Os dois painéis correm: um 3 a 9 mm atrás da frente e o outro 3 a 9 mm na frente do meio.
        caixa_peca(
            d,
            "Vidro da frente",
            Mat::VidroClaro,
            (-hl + 8.0, 8.0),
            (-9.0, -3.0),
            vidro,
        );
        caixa_peca(
            d,
            "Vidro de trás",
            Mat::VidroClaro,
            (-8.0, hl - 8.0),
            (3.0, 9.0),
            vidro,
        );
    }
}

/// A banheira. Solta: cuba inteira, de paredes de 40 mm, com fundo de 40 mm e ralo perto de uma
/// ponta. De embutir: a mesma cuba, 15 mm mais estreita, com uma borda de 10 mm no alto, que assenta
/// no tampo. Cantos arredondados (raio 150 mm) com [`SEG_CANTO`] segmentos por canto.
fn banheira(d: &mut Desenho, (hl, hp): (f64, f64), a: f64, de_embutir: bool) {
    const RAIO: f64 = 150.0;
    let (folga, topo) = if de_embutir {
        (BORDA_MM, a - 8.0)
    } else {
        (0.0, a)
    };
    let externo = retangulo_arredondado(hl - folga, hp - folga, RAIO - folga, SEG_CANTO);
    let interno = retangulo_arredondado(
        hl - folga - PAREDE_BACIA_MM,
        hp - folga - PAREDE_BACIA_MM,
        RAIO - folga - PAREDE_BACIA_MM,
        SEG_CANTO,
    );
    let fundo = d.peca("Fundo da banheira", Mat::Acabamento);
    d.prisma(fundo, &externo, (0.0, 40.0));
    let parede = d.peca("Parede da banheira", Mat::Acabamento);
    d.anel(parede, &externo, &interno, (40.0, topo));
    if de_embutir {
        let borda = d.peca("Borda da banheira", Mat::Acabamento);
        let por_fora = retangulo_arredondado(hl, hp, RAIO, SEG_CANTO);
        d.anel(borda, &por_fora, &externo, (a - 10.0, a));
    }
    ralo(d, hl - 200.0, 0.0, 40.0);
}
