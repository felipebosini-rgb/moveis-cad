//! Desenho 2D dos objetos de obra em planta (escadas e rampas) e em corte (lajes, coberturas
//! e escadas/rampas).

use modelo::{CaminhoDaEscada, Id, Nivel, PontoPlanta, Projeto, TipoDeEscada};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{P, Poligono, TOL};

/// Altura padrão do plano de corte em planta para interromper a escada (mm).
const ALTURA_CORTE_ESCADA_MM: f64 = 1500.0;
pub(crate) const ESPESSURA_TELHADO_MM: f64 = 120.0;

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

/// Perfil da cobertura ao longo do plano de corte `a -> b`, entre os parâmetros `t0` e `t1` (fração
/// de `a -> b`). Os pontos são os de quebra: onde o plano cruza uma aresta de região de água. Entre
/// duas quebras a altura é linear (é o plano da água), então o perfil é exato.
pub(crate) struct PerfilDoTelhado {
    /// `(t, altura)` em mm acima da base, do começo ao fim do corte. Nas quebras pode haver um
    /// degrau (duas águas de caimentos diferentes não se encontram).
    pub(crate) pontos: Vec<(f64, f64)>,
    /// Caimento (fração, por exemplo 0,3) da água do primeiro e do último trecho: o beiral de cada
    /// ponta desce com ele. Zero se a água não tem caimento definido.
    pub(crate) caimento_inicio: f64,
    pub(crate) caimento_fim: f64,
}

fn cruz(u: (f64, f64), v: (f64, f64)) -> f64 {
    u.0 * v.1 - u.1 * v.0
}

pub(crate) fn perfil_da_cobertura_no_corte(
    cob: &modelo::Cobertura,
    a: P,
    b: P,
    t0: f64,
    t1: f64,
) -> PerfilDoTelhado {
    // S1: contorno não convexo com 2 ou mais águas não tem inclinação calculada: sai plano na base.
    if cob.contorno_nao_convexo_com_varias_aguas() {
        return PerfilDoTelhado {
            pontos: vec![(t0, 0.0), (t1, 0.0)],
            caimento_inicio: 0.0,
            caimento_fim: 0.0,
        };
    }
    let d = (b.0 - a.0, b.1 - a.1);
    let regioes: Vec<(usize, Vec<PontoPlanta>)> = (0..cob.aguas.len())
        .filter_map(|i| cob.regiao_da_agua(i).map(|r| (i, r)))
        .collect();
    // Quebras: o corte cruza uma aresta de região (a + t d = p + s e, com s no segmento da aresta).
    let mut quebras = vec![t0, t1];
    for (_, reg) in &regioes {
        let n = reg.len();
        for k in 0..n {
            let (p, q) = (reg[k], reg[(k + 1) % n]);
            let e = (q.x - p.x, q.y - p.y);
            let den = cruz(d, e);
            if den.abs() < 1e-12 {
                continue;
            }
            let w = (p.x - a.0, p.y - a.1);
            let t = cruz(w, e) / den;
            let s = cruz(w, d) / den;
            if (-1e-9..=1.0 + 1e-9).contains(&s) && t > t0 && t < t1 {
                quebras.push(t);
            }
        }
    }
    quebras.sort_by(f64::total_cmp);
    quebras.dedup_by(|x, y| (*x - *y).abs() < 1e-9);

    let no_plano = |t: f64| PontoPlanta::novo(a.0 + t * d.0, a.1 + t * d.1);
    let mut pontos: Vec<(f64, f64)> = Vec::new();
    // Caimento da água de cada trecho, na ordem: o primeiro e o último dão as pontas.
    let mut caimentos: Vec<f64> = Vec::new();
    for par in quebras.windows(2) {
        let (u, v) = (par[0], par[1]);
        if v - u <= 1e-9 {
            continue;
        }
        // A água do trecho é a que contém o seu ponto médio.
        let meio = no_plano((u + v) * 0.5);
        let agua = regioes
            .iter()
            .find(|(_, reg)| modelo::ponto_no_poligono(meio, reg))
            .map(|(i, _)| *i);
        let (zu, zv) = match agua {
            Some(i) => (
                cob.altura_da_agua_em(i, no_plano(u)).unwrap_or(0.0),
                cob.altura_da_agua_em(i, no_plano(v)).unwrap_or(0.0),
            ),
            None => (0.0, 0.0),
        };
        let caimento = agua
            .and_then(|i| cob.aguas.get(i))
            .and_then(|ag| ag.caimento)
            .map_or(0.0, |c| c / 100.0);
        caimentos.push(caimento);
        pontos.push((u, zu));
        pontos.push((v, zv));
    }
    pontos.dedup_by(|x, y| (x.0 - y.0).abs() < 1e-9 && (x.1 - y.1).abs() < 1e-9);
    PerfilDoTelhado {
        pontos,
        caimento_inicio: caimentos.first().copied().unwrap_or(0.0),
        caimento_fim: caimentos.last().copied().unwrap_or(0.0),
    }
}

/// Silhueta da cobertura numa fachada: para cada abscissa `s` da vista (projeção sobre `u`), a
/// maior altura do telhado sobre a linha perpendicular a `u`, em mm acima da base. A maior altura
/// de uma região está numa aresta dela, então basta olhar onde a linha cruza as arestas das
/// regiões. Entre dois vértices de projeção a silhueta é amostrada em `SUBDIVISOES` trechos.
pub(crate) fn silhueta_da_cobertura(cob: &modelo::Cobertura, u: P) -> Vec<(f64, f64)> {
    const SUBDIVISOES: usize = 16;
    let proj = |p: PontoPlanta| p.x * u.0 + p.y * u.1;
    let regioes: Vec<(usize, Vec<PontoPlanta>)> = (0..cob.aguas.len())
        .filter_map(|i| cob.regiao_da_agua(i).map(|r| (i, r)))
        .collect();
    let mut quebras: Vec<f64> = cob.contorno.iter().map(|&p| proj(p)).collect();
    for (_, reg) in &regioes {
        quebras.extend(reg.iter().map(|&p| proj(p)));
    }
    quebras.sort_by(f64::total_cmp);
    quebras.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
    let mut amostras: Vec<f64> = Vec::new();
    for par in quebras.windows(2) {
        for k in 0..SUBDIVISOES {
            amostras.push(par[0] + (par[1] - par[0]) * k as f64 / SUBDIVISOES as f64);
        }
    }
    if let Some(&ultimo) = quebras.last() {
        amostras.push(ultimo);
    }
    amostras
        .into_iter()
        .map(|s| {
            let mut z = 0.0_f64;
            for (i, reg) in &regioes {
                let i = *i;
                let n = reg.len();
                for k in 0..n {
                    let (p, q) = (reg[k], reg[(k + 1) % n]);
                    let (f0, f1) = (proj(p) - s, proj(q) - s);
                    let mut pontos_na_linha = Vec::new();
                    if f0 == 0.0 && f1 == 0.0 {
                        pontos_na_linha.extend([p, q]);
                    } else if (f0 <= 0.0 && f1 >= 0.0) || (f0 >= 0.0 && f1 <= 0.0) {
                        let t = f0 / (f0 - f1);
                        pontos_na_linha.push(PontoPlanta::novo(
                            p.x + t * (q.x - p.x),
                            p.y + t * (q.y - p.y),
                        ));
                    }
                    for ponto in pontos_na_linha {
                        if let Some(h) = cob.altura_da_agua_em(i, ponto) {
                            z = z.max(h);
                        }
                    }
                }
            }
            (s, z)
        })
        .collect()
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

        // R3: o perfil é o do plano cortado, com a altura de cada água no ponto (não há mais
        // triângulo até a cumeeira). O beiral prolonga as pontas na altura delas.
        let plana = cob.contorno_nao_convexo_com_varias_aguas();
        let tem_indefinido = cob.aguas.iter().any(|ag| ag.caimento.is_none());
        let xm = (x0 + x1) * 0.5;
        let perfil = perfil_da_cobertura_no_corte(cob, a, b, t0, t1);
        let mut topo: Vec<(f64, f64)> = perfil.pontos.iter().map(|&(t, z)| (h(t), z)).collect();
        topo.sort_by(|p, q| p.0.total_cmp(&q.0));
        // O beiral sai da ponta e desce com o caimento da água dela (z - beiral x caimento), como no 3D.
        // A ponta de menor x é a do primeiro trecho quando `h` cresce com `t`; senão, a do último.
        let crescente = h(t0) <= h(t1);
        let (caimento_menor_x, caimento_maior_x) = if crescente {
            (perfil.caimento_inicio, perfil.caimento_fim)
        } else {
            (perfil.caimento_fim, perfil.caimento_inicio)
        };
        if let (Some(&(x_ini, z_ini)), Some(&(x_fim, z_fim))) = (topo.first(), topo.last()) {
            topo.insert(
                0,
                (x_ini - cob.beiral, z_ini - cob.beiral * caimento_menor_x),
            );
            topo.push((x_fim + cob.beiral, z_fim - cob.beiral * caimento_maior_x));
        }
        topo.dedup_by(|p, q| (p.0 - q.0).abs() < 1e-6 && (p.1 - q.1).abs() < 1e-6);
        let z_topo_max = topo.iter().map(|p| p.1).fold(0.0_f64, f64::max);
        if topo.is_empty() {
            continue;
        }
        // S4: a faixa do telhado: a linha de baixo (o plano da água, sobre a base) e, por cima, a
        // mesma linha com a espessura. O desvão embaixo fica vazio.
        let mut faixa: Vec<(f64, f64)> = topo.iter().map(|&(x, z)| (x, z_base + z)).collect();
        faixa.extend(
            topo.iter()
                .rev()
                .map(|&(x, z)| (x, z_base + z + ESPESSURA_TELHADO_MM)),
        );
        z_max = z_max.max(z_base + z_topo_max + ESPESSURA_TELHADO_MM);
        let id_cob = c.id(id.uuid(), "cobertura.corte", 0);
        c.polilinha(id_cob, camadas::COBERTURA, &faixa, true);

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

        // S1: o aviso do contorno não convexo tem prioridade sobre o do caimento a definir.
        let aviso = if plana {
            Some("CONTORNO NÃO CONVEXO: CONFERIR")
        } else if tem_indefinido {
            Some("CAIMENTO A DEFINIR")
        } else {
            None
        };
        if let Some(texto) = aviso {
            let id_t = c.id(id.uuid(), "cobertura.indefinido", 0);
            c.texto_centrado(
                id_t,
                (
                    xm,
                    z_base + z_topo_max + ESPESSURA_TELHADO_MM + 3.0 * escala,
                ),
                2.5 * escala,
                texto,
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
