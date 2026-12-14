//! Desenho 2D dos objetos de obra em planta (escadas e rampas) e em corte (lajes, coberturas
//! e escadas/rampas).

use modelo::{CaminhoDaEscada, Id, Nivel, PontoPlanta, Projeto, TipoDeEscada};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{P, Poligono, TOL};

/// Altura padrão do plano de corte em planta para interromper a escada (mm).
const ALTURA_CORTE_ESCADA_MM: f64 = 1500.0;
const ESPESSURA_TELHADO_MM: f64 = 120.0;

fn trechos(caminho: &CaminhoDaEscada) -> Vec<(PontoPlanta, PontoPlanta)> {
    match *caminho {
        CaminhoDaEscada::Reta { inicio, fim } => vec![(inicio, fim)],
        CaminhoDaEscada::EmL {
            inicio, canto, fim, ..
        } => vec![(inicio, canto), (canto, fim)],
        CaminhoDaEscada::EmU {
            inicio,
            canto1,
            canto2,
            fim,
            ..
        } => vec![(inicio, canto1), (canto1, canto2), (canto2, fim)],
    }
}

fn ponto_no_caminho(trechos: &[(PontoPlanta, PontoPlanta)], dist: f64) -> Option<(P, P, P)> {
    let mut restante = dist;
    for &(a, b) in trechos {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let comp = dx.hypot(dy);
        if comp <= TOL {
            continue;
        }
        let u = (dx / comp, dy / comp);
        let n = (-u.1, u.0);
        if restante <= comp + TOL {
            let t = (restante / comp).clamp(0.0, 1.0);
            return Some(((a.x + dx * t, a.y + dy * t), u, n));
        }
        restante -= comp;
    }
    None
}

/// Desenha todas as escadas e rampas que saem do `nivel` na planta: contorno, degraus,
/// linha de corte inclinada a 1500 mm e seta de subida.
pub(crate) fn desenhar_escadas_na_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
) {
    let Some(id_nivel) = nivel else {
        return;
    };
    let escala = c.p.escala_valida();
    let altura_texto = 2.5 * escala;

    for (id, esc) in projeto.escadas().iter() {
        if esc.nivel_saida != id_nivel {
            continue;
        }
        let (Some(n_saida), Some(n_chegada)) = (
            projeto.obter(esc.nivel_saida),
            projeto.obter(esc.nivel_chegada),
        ) else {
            continue;
        };
        let desnivel = n_chegada.elevacao - n_saida.elevacao;
        let lista = trechos(&esc.caminho);
        let comp_total: f64 = lista
            .iter()
            .map(|(a, b)| (b.x - a.x).hypot(b.y - a.y))
            .sum();
        if comp_total <= TOL || desnivel <= TOL {
            continue;
        }
        let meia_l = esc.largura / 2.0;
        let base = id.uuid();

        // Contornos laterais de cada trecho.
        for (ti, &(a, b)) in lista.iter().enumerate() {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let comp = dx.hypot(dy);
            if comp <= TOL {
                continue;
            }
            let nx = -dy / comp * meia_l;
            let ny = dx / comp * meia_l;
            let pts = vec![
                (a.x + nx, a.y + ny),
                (b.x + nx, b.y + ny),
                (b.x - nx, b.y - ny),
                (a.x - nx, a.y - ny),
            ];
            let ident = c.id(base, "escada.contorno", ti as u32);
            c.polilinha(ident, camadas::ESCADA, &pts, true);
        }

        // Degraus (apenas para Escada) + linha de corte a 1500 mm.
        if esc.tipo == TipoDeEscada::Escada {
            // B1: o degrau segue o piso calculado (comprimento útil / (degraus - 1)), medido só pelos
            // lances, sem o patamar. Os dois limites do patamar saem como linhas atravessando o lance.
            let degraus = esc.degraus.max(2) as usize;
            let piso = esc.caminho.comprimento_util() / ((degraus - 1) as f64);
            let uteis = esc.caminho.trechos_uteis();
            if piso > TOL {
                for k in 1..degraus {
                    let d = (k as f64) * piso;
                    if let Some((p, _u, n)) = ponto_no_caminho(&uteis, d) {
                        let p0 = (p.0 - n.0 * meia_l, p.1 - n.1 * meia_l);
                        let p1 = (p.0 + n.0 * meia_l, p.1 + n.1 * meia_l);
                        let ident = c.id(base, "escada.degrau", k as u32);
                        c.linha(ident, camadas::ESCADA, p0, p1);
                    }
                }
            }
            for (i, par) in uteis.windows(2).enumerate() {
                for (j, (ponto, lance)) in [(par[0].1, par[0]), (par[1].0, par[1])]
                    .into_iter()
                    .enumerate()
                {
                    let (dx, dy) = (lance.1.x - lance.0.x, lance.1.y - lance.0.y);
                    let comp = dx.hypot(dy);
                    if comp <= TOL {
                        continue;
                    }
                    let (nx, ny) = (-dy / comp * meia_l, dx / comp * meia_l);
                    let ident = c.id(base, "escada.patamar", (i * 2 + j) as u32);
                    c.linha(
                        ident,
                        camadas::ESCADA,
                        (ponto.x - nx, ponto.y - ny),
                        (ponto.x + nx, ponto.y + ny),
                    );
                }
            }
            if desnivel > ALTURA_CORTE_ESCADA_MM {
                let d_corte = comp_total * (ALTURA_CORTE_ESCADA_MM / desnivel);
                if let Some((p, u, n)) = ponto_no_caminho(&lista, d_corte) {
                    let inclinacao = 0.25 * meia_l;
                    let p0 = (
                        p.0 - n.0 * (meia_l + 60.0) - u.0 * inclinacao,
                        p.1 - n.1 * (meia_l + 60.0) - u.1 * inclinacao,
                    );
                    let p1 = (
                        p.0 + n.0 * (meia_l + 60.0) + u.0 * inclinacao,
                        p.1 + n.1 * (meia_l + 60.0) + u.1 * inclinacao,
                    );
                    let ident = c.id(base, "escada.corte", 0);
                    c.linha(ident, camadas::EIXO, p0, p1);
                }
            }
        }

        // Seta de subida ao longo do eixo + rótulo SOBE / RAMPA.
        let mut pts_eixo = Vec::with_capacity(lista.len() + 1);
        pts_eixo.push((lista[0].0.x, lista[0].0.y));
        for &(_, b) in &lista {
            pts_eixo.push((b.x, b.y));
        }
        let ident = c.id(base, "escada.eixo", 0);
        c.polilinha(ident, camadas::EIXO, &pts_eixo, false);

        if let Some(&(a, b)) = lista.last() {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let comp = dx.hypot(dy);
            if comp > TOL {
                let u = (dx / comp, dy / comp);
                let n = (-u.1, u.0);
                let tam = 140.0_f64.min(meia_l * 0.6);
                let ponta = (b.x, b.y);
                let e1 = (
                    ponta.0 - u.0 * tam + n.0 * (tam * 0.5),
                    ponta.1 - u.1 * tam + n.1 * (tam * 0.5),
                );
                let e2 = (
                    ponta.0 - u.0 * tam - n.0 * (tam * 0.5),
                    ponta.1 - u.1 * tam - n.1 * (tam * 0.5),
                );
                let i1 = c.id(base, "escada.seta", 0);
                c.linha(i1, camadas::ESCADA, ponta, e1);
                let i2 = c.id(base, "escada.seta", 1);
                c.linha(i2, camadas::ESCADA, ponta, e2);
            }
        }

        if let Some((meio, u, _n)) = ponto_no_caminho(&lista, comp_total * 0.35) {
            let ang = u.1.atan2(u.0).to_degrees();
            let rot = if ang > 90.0 {
                ang - 180.0
            } else if ang <= -90.0 {
                ang + 180.0
            } else {
                ang
            };
            let rotulo = match esc.tipo {
                TipoDeEscada::Escada => "SOBE",
                TipoDeEscada::Rampa => "RAMPA",
            };
            let ident = c.id(base, "escada.rotulo", 0);
            c.texto_centrado(ident, meio, altura_texto, rotulo, rot);
        }
    }
}

/// Tira de `intervalos` (parâmetros do corte) o trecho `[f0, f1]` do furo. Os pedaços que sobram
/// de cada intervalo ficam; os que ficam menores que a tolerância somem.
fn subtrair_intervalo(intervalos: &[(f64, f64)], f0: f64, f1: f64) -> Vec<(f64, f64)> {
    let mut sobra = Vec::new();
    for &(a0, a1) in intervalos {
        if f1 <= a0 || f0 >= a1 {
            sobra.push((a0, a1));
            continue;
        }
        if f0 > a0 {
            sobra.push((a0, f0));
        }
        if f1 < a1 {
            sobra.push((f1, a1));
        }
    }
    sobra.retain(|&(x0, x1)| (x1 - x0).abs() > TOL);
    sobra
}

/// Desenha lajes (com hachura de concreto), coberturas e escadas/rampas no corte vertical.
/// Retorna a maior cota `z` desenhada para ajustar o teto das cotas do corte.
///
/// A5: o corte é de um nível (`nivel`), e as cotas são relativas ao piso dele, como as paredes.
/// Só saem as lajes e as coberturas desse nível, e só as escadas que ligam ao nível.
pub(crate) fn desenhar_obra_no_corte(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    a: P,
    b: P,
    h: impl Fn(f64) -> f64,
    intervalo_no_poligono: impl Fn(P, P, &Poligono) -> Option<(f64, f64)>,
) -> f64 {
    let mut z_max = 0.0_f64;
    let escala = c.p.escala_valida();
    let dx_ab = b.0 - a.0;
    let dy_ab = b.1 - a.1;
    let comp_ab = dx_ab.hypot(dy_ab);
    if comp_ab <= TOL {
        return z_max;
    }
    let ux = dx_ab / comp_ab;
    let uy = dy_ab / comp_ab;

    // 1. Lajes cortadas pelo plano (com hachura de concreto).
    for (id, laje) in projeto.lajes().iter() {
        if nivel != Some(laje.nivel) {
            continue;
        }
        let pts: Vec<P> = laje.contorno.iter().map(|p| (p.x, p.y)).collect();
        let Some(pol) = Poligono::novo(pts) else {
            continue;
        };
        let Some((t0, t1)) = intervalo_no_poligono(a, b, &pol) else {
            continue;
        };
        // B2: os furos da laje (caixas de escada, shafts) tiram o seu trecho do corte; o que sobra
        // sai em um pedaço por lado.
        let mut pedacos = vec![(t0, t1)];
        for furo in &laje.aberturas {
            let pts: Vec<P> = furo.iter().map(|p| (p.x, p.y)).collect();
            let Some(pol_furo) = Poligono::novo(pts) else {
                continue;
            };
            if let Some((f0, f1)) = intervalo_no_poligono(a, b, &pol_furo) {
                pedacos = subtrair_intervalo(&pedacos, f0.min(f1), f0.max(f1));
            }
        }
        let z_topo = laje.elevacao_topo;
        let z_base = z_topo - laje.espessura;
        z_max = z_max.max(z_topo);

        for (k, &(p0, p1)) in pedacos.iter().enumerate() {
            let (x0, x1) = (h(p0).min(h(p1)), h(p0).max(h(p1)));
            let ret = vec![(x0, z_base), (x1, z_base), (x1, z_topo), (x0, z_topo)];
            let id_c = c.id(id.uuid(), "laje.corte", k as u32);
            c.polilinha(id_c, camadas::LAJE, &ret, true);
            let id_h = c.id(id.uuid(), "laje.hachura", k as u32);
            c.hachura(
                id_h,
                camadas::HACHURA,
                &[ret],
                Padrao::Concreto {
                    espacamento: 1.5 * escala,
                },
            );
        }
    }

    // 2. Coberturas cortadas pelo plano.
    for (id, cob) in projeto.coberturas().iter() {
        if nivel != Some(cob.nivel) {
            continue;
        }
        let Some(nivel_cob) = projeto.obter(cob.nivel) else {
            continue;
        };
        let pts: Vec<P> = cob.contorno.iter().map(|p| (p.x, p.y)).collect();
        let Some(pol) = Poligono::novo(pts) else {
            continue;
        };
        let Some((t0, t1)) = intervalo_no_poligono(a, b, &pol) else {
            continue;
        };
        let (x0, x1) = (h(t0).min(h(t1)), h(t0).max(h(t1)));
        // Relativa ao piso do nível cortado: a base da cobertura é o pé-direito dele.
        let z_base = nivel_cob.pe_direito;

        // Altura máxima do telhado segundo o maior caimento definido entre as águas.
        let caimento_max = cob
            .aguas
            .iter()
            .filter_map(|ag| ag.caimento)
            .fold(0.0_f64, f64::max);
        let tem_indefinido = cob.aguas.iter().any(|ag| ag.caimento.is_none());
        // A cumeeira é a do modelo (a mesma do 3D e da fachada), e não uma régua do corte.
        let h_cume = cob.altura_cumeeira();
        let xm = (x0 + x1) * 0.5;
        let perfil = if caimento_max > TOL && cob.aguas.len() >= 2 {
            vec![
                (x0 - cob.beiral, z_base),
                (xm, z_base + h_cume),
                (x1 + cob.beiral, z_base),
                (x1 + cob.beiral, z_base + ESPESSURA_TELHADO_MM),
                (xm, z_base + h_cume + ESPESSURA_TELHADO_MM),
                (x0 - cob.beiral, z_base + ESPESSURA_TELHADO_MM),
            ]
        } else if caimento_max > TOL {
            vec![
                (x0 - cob.beiral, z_base),
                (x1 + cob.beiral, z_base + h_cume),
                (x1 + cob.beiral, z_base + h_cume + ESPESSURA_TELHADO_MM),
                (x0 - cob.beiral, z_base + ESPESSURA_TELHADO_MM),
            ]
        } else {
            vec![
                (x0 - cob.beiral, z_base),
                (x1 + cob.beiral, z_base),
                (x1 + cob.beiral, z_base + ESPESSURA_TELHADO_MM),
                (x0 - cob.beiral, z_base + ESPESSURA_TELHADO_MM),
            ]
        };
        z_max = z_max.max(z_base + h_cume + ESPESSURA_TELHADO_MM);
        let id_cob = c.id(id.uuid(), "cobertura.corte", 0);
        c.polilinha(id_cob, camadas::COBERTURA, &perfil, true);

        if let Some(h_plat) = cob.platibanda {
            let z_plat = z_base + h_plat;
            z_max = z_max.max(z_plat);
            let p_esq = vec![
                (x0, z_base),
                (x0 + 150.0, z_base),
                (x0 + 150.0, z_plat),
                (x0, z_plat),
            ];
            let p_dir = vec![
                (x1 - 150.0, z_base),
                (x1, z_base),
                (x1, z_plat),
                (x1 - 150.0, z_plat),
            ];
            let i0 = c.id(id.uuid(), "cobertura.platibanda", 0);
            c.polilinha(i0, camadas::COBERTURA, &p_esq, true);
            let i1 = c.id(id.uuid(), "cobertura.platibanda", 1);
            c.polilinha(i1, camadas::COBERTURA, &p_dir, true);
        }

        if tem_indefinido {
            let id_t = c.id(id.uuid(), "cobertura.indefinido", 0);
            c.texto_centrado(
                id_t,
                (xm, z_base + h_cume + ESPESSURA_TELHADO_MM + 3.0 * escala),
                2.5 * escala,
                "CAIMENTO A DEFINIR",
                0.0,
            );
        }
    }

    // 3. Escadas e rampas projetadas sobre o plano de corte.
    let elevacao_do_corte = nivel
        .and_then(|n| projeto.obter(n))
        .map_or(0.0, |n| n.elevacao);
    for (id, esc) in projeto.escadas().iter() {
        if nivel.is_none() || (nivel != Some(esc.nivel_saida) && nivel != Some(esc.nivel_chegada)) {
            continue;
        }
        let (Some(n_saida), Some(n_chegada)) = (
            projeto.obter(esc.nivel_saida),
            projeto.obter(esc.nivel_chegada),
        ) else {
            continue;
        };
        let z0 = n_saida.elevacao - elevacao_do_corte;
        let z1 = n_chegada.elevacao - elevacao_do_corte;
        if z1 <= z0 + TOL {
            continue;
        }
        let lista = trechos(&esc.caminho);
        let p_ini = lista[0].0;
        let p_fim = lista[lista.len() - 1].1;
        let t_ini = ((p_ini.x - a.0) * ux + (p_ini.y - a.1) * uy) / comp_ab;
        let t_fim = ((p_fim.x - a.0) * ux + (p_fim.y - a.1) * uy) / comp_ab;
        let x_ini = h(t_ini);
        let x_fim = h(t_fim);
        if (x_fim - x_ini).abs() <= TOL {
            continue;
        }
        z_max = z_max.max(z1);

        match esc.tipo {
            TipoDeEscada::Escada => {
                let degraus = esc.degraus.max(2) as usize;
                let dx = (x_fim - x_ini) / (degraus as f64);
                let dz = (z1 - z0) / (degraus as f64);
                let mut pts = Vec::with_capacity(degraus * 2 + 2);
                pts.push((x_ini, z0));
                for k in 0..degraus {
                    let xk = x_ini + (k as f64) * dx;
                    let zk1 = z0 + ((k + 1) as f64) * dz;
                    pts.push((xk, zk1));
                    pts.push((xk + dx, zk1));
                }
                let id_e = c.id(id.uuid(), "escada.corte", 0);
                c.polilinha(id_e, camadas::ESCADA, &pts, false);
            }
            TipoDeEscada::Rampa => {
                let pts = vec![
                    (x_ini, z0),
                    (x_fim, z1),
                    (x_fim, z1 - 150.0),
                    (x_ini, z0 - 150.0),
                ];
                let id_e = c.id(id.uuid(), "escada.corte", 0);
                c.polilinha(id_e, camadas::ESCADA, &pts, true);
            }
        }
    }

    z_max
}
