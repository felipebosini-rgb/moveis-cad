//! Vistas do Modo Arquitetura de B5: a planta de forro e a paginação de piso do escopo.
//!
//! Funções puras e determinísticas, como as da [`arquitetura`](super::arquitetura): a mesma entrada
//! dá sempre o mesmo documento, na mesma ordem. Quem fica de fora (demolir, sem piso, módulo que não
//! vale) sai com um [`AvisoDaVista`], nunca em pânico.
//!
//! A paginação alinha a grade a **uma origem comum do escopo** (o canto de baixo-esquerda de tudo
//! o que tem piso), para que a junta siga de um cômodo para o outro. Cada região de piso recebe só
//! a parte da grade que cai dentro dela, pelo contorno (regra par-ímpar com a metade aberta: a linha
//! que passa exatamente numa quina não conta duas vezes).

use modelo::{Comodo, Fase, Id, Projeto};

use super::construtor::{Construtor, camadas};
use super::ids::TipoDeVista;
use super::planta::nivel_mais_baixo;
use super::{AvisoDaVista, CodigoDeAviso, Escopo, ParametrosVista, Vista};

/// Quantas linhas de grade a vista aceita. Passando disso, a grade não sai e a vista avisa (um
/// módulo de 1 cm num escopo de dez metros não cabe no papel nem no programa).
pub const LIMITE_DE_LINHAS_DA_GRADE: f64 = 4000.0;

/// Ponto no plano, em mm: `(x, y)`.
pub type Ponto = (f64, f64);

/// O segmento de grade `[a, b]`, pontas em mm.
pub type Segmento = (Ponto, Ponto);

/// As linhas de grade de módulo `modulo` (largura, altura), com origem `origem`, que caem **dentro**
/// do polígono `contorno`. Cada linha vira um ou mais segmentos (um por trecho interno).
///
/// Vazio se o contorno tem menos de três pontos, se a origem ou o módulo não são finitos e positivos,
/// ou se nenhuma linha passa pelo polígono.
pub fn grade_no_poligono(
    contorno: &[modelo::PontoPlanta],
    origem: Ponto,
    modulo: Ponto,
) -> Vec<Segmento> {
    let (lx, ly) = modulo;
    let (ox, oy) = origem;
    if contorno.len() < 3
        || !(lx.is_finite() && lx > 0.0 && ly.is_finite() && ly > 0.0)
        || !(ox.is_finite() && oy.is_finite())
    {
        return Vec::new();
    }
    let pts: Vec<Ponto> = contorno.iter().map(|p| (p.x, p.y)).collect();
    if pts.iter().any(|&(x, y)| !(x.is_finite() && y.is_finite())) {
        return Vec::new();
    }
    let arestas: Vec<(Ponto, Ponto)> = (0..pts.len())
        .map(|i| (pts[i], pts[(i + 1) % pts.len()]))
        .collect();
    let (xmin, xmax) = bbox_eixo(&pts, |p| p.0);
    let (ymin, ymax) = bbox_eixo(&pts, |p| p.1);

    let mut saida = Vec::new();
    // Linhas verticais: x = ox + k * lx, com k inteiro dentro da caixa do polígono.
    for k in faixa_de_linhas(xmin, xmax, ox, lx) {
        let x = ox + k as f64 * lx;
        let mut ys: Vec<f64> = arestas
            .iter()
            .filter(|(a, b)| (a.0 <= x && x < b.0) || (b.0 <= x && x < a.0))
            .map(|(a, b)| a.1 + (x - a.0) * (b.1 - a.1) / (b.0 - a.0))
            .collect();
        ys.sort_by(|p, q| p.total_cmp(q));
        for par in ys.as_chunks::<2>().0 {
            if par[1] - par[0] > 1e-9 {
                saida.push(((x, par[0]), (x, par[1])));
            }
        }
    }
    // Linhas horizontais: y = oy + k * ly.
    for k in faixa_de_linhas(ymin, ymax, oy, ly) {
        let y = oy + k as f64 * ly;
        let mut xs: Vec<f64> = arestas
            .iter()
            .filter(|(a, b)| (a.1 <= y && y < b.1) || (b.1 <= y && y < a.1))
            .map(|(a, b)| a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1))
            .collect();
        xs.sort_by(|p, q| p.total_cmp(q));
        for par in xs.as_chunks::<2>().0 {
            if par[1] - par[0] > 1e-9 {
                saida.push(((par[0], y), (par[1], y)));
            }
        }
    }
    saida
}

fn bbox_eixo(pts: &[Ponto], eixo: impl Fn(&Ponto) -> f64) -> (f64, f64) {
    pts.iter()
        .map(&eixo)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        })
}

/// Os índices `k` das linhas `origem + k * passo` que caem dentro de `[min, max]`.
fn faixa_de_linhas(min: f64, max: f64, origem: f64, passo: f64) -> std::ops::RangeInclusive<i64> {
    let k0 = ((min - origem) / passo).ceil() as i64;
    let k1 = ((max - origem) / passo).floor() as i64;
    k0..=k1
}

/// Ponto do rótulo dentro do contorno (M13): o mesmo critério do rótulo das coberturas
/// (`ponto_interno`, em arquitetura.rs). A média dos vértices sai fora num L ou num U.
fn centro(pts: &[modelo::PontoPlanta], folga_minima: f64) -> Ponto {
    super::arquitetura::ponto_interno(pts, folga_minima)
}

/// Metros com vírgula e duas casas: `2600` → `"2,60"`.
fn metros(mm: f64) -> String {
    format!("{:.2}", mm / 1000.0).replace('.', ",")
}

/// Os cômodos do escopo, por ordem de `Id`. O escopo sem nível vale o nível mais baixo. Vazio com
/// aviso se o escopo não tem nenhum cômodo.
fn comodos_do_escopo(
    projeto: &Projeto,
    escopo: Escopo,
) -> Result<Vec<(Id<Comodo>, &Comodo)>, AvisoDaVista> {
    // O prédio inteiro só tem corte: forro e paginação pedem um nível ou um ambiente.
    if escopo == Escopo::Predio {
        return Err(AvisoDaVista {
            codigo: CodigoDeAviso::VistaInvalida,
            objeto: None,
            mensagem: "O prédio inteiro só tem corte; o forro e a paginação de piso pedem um nível ou um ambiente."
                .to_owned(),
        });
    }
    // Escopo sem nível (ambientes sem nível no projeto de um nível só): vale o nível mais baixo.
    let nivel = match escopo {
        Escopo::Nivel(Some(n)) => Some(n),
        Escopo::Nivel(None) => nivel_mais_baixo(projeto),
        Escopo::Ambiente(_) | Escopo::Predio => None,
    };
    let mut ids: Vec<(Id<Comodo>, &Comodo)> = projeto
        .comodos()
        .iter()
        .filter(|(_, c)| match escopo {
            Escopo::Ambiente(a) => c.ambiente == Some(a),
            Escopo::Nivel(_) => nivel == Some(c.nivel),
            Escopo::Predio => false,
        })
        .collect();
    ids.sort_by_key(|(id, _)| *id);
    if ids.is_empty() {
        return Err(AvisoDaVista {
            codigo: CodigoDeAviso::VistaInvalida,
            objeto: None,
            mensagem: "O escopo não tem cômodos: detecte os cômodos do nível antes.".to_owned(),
        });
    }
    Ok(ids)
}

fn vista_de(c: Construtor<'_>) -> Vista {
    Vista {
        origens: Default::default(),
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 0,
        cotas: 0,
    }
}

/// Gera a **planta de forro** do escopo: o contorno de cada cômodo (camada `AX-COMODO`), o forro dele
/// (camada `AX-FORRO`, tracejada, na região do forro ou no contorno do cômodo) e a altura escrita no
/// centro. Cômodo sem forro (ou com forro demolido) fica escrito "Sem forro".
pub fn gerar_planta_de_forro(
    projeto: &Projeto,
    escopo: Escopo,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::PlantaDeForro);
    let alt = 2.5 * parametros.escala_valida();
    let comodos = match comodos_do_escopo(projeto, escopo) {
        Ok(v) => v,
        Err(aviso) => {
            c.avisos.push(aviso);
            return vista_de(c);
        }
    };
    let mut seq = 0u32;
    for (id_c, comodo) in comodos {
        let pts = comodo.contorno.as_slice();
        if pts.len() < 3 {
            continue;
        }
        let contorno: Vec<_> = pts.iter().map(|p| (p.x, p.y)).collect();
        let id = c.id(id_c.uuid(), "forro.comodo", 0);
        c.polilinha(id, camadas::COMODO, &contorno, true);
        let (cx, cy) = centro(pts, alt);
        let forro = projeto
            .forros()
            .iter()
            .filter(|(_, f)| f.comodo == id_c && f.fase != Fase::Demolir)
            .map(|(_, f)| f)
            .next();
        match forro {
            Some(f) => {
                let regiao = f.contorno.as_deref().unwrap_or(pts);
                if regiao.len() >= 3 {
                    let pts_f: Vec<_> = regiao.iter().map(|p| (p.x, p.y)).collect();
                    seq += 1;
                    let id_f = c.id(id_c.uuid(), "forro.regiao", seq);
                    c.polilinha(id_f, camadas::FORRO, &pts_f, true);
                }
                let (fx, fy) = centro(regiao, alt);
                let nome_id = c.id(id_c.uuid(), "forro.nome", 0);
                c.texto_centrado(nome_id, (cx, cy + alt), alt, &comodo.nome, 0.0);
                let h_id = c.id(id_c.uuid(), "forro.altura", 0);
                c.texto_centrado(
                    h_id,
                    (fx, fy - alt),
                    alt,
                    &format!("Forro h = {} m", metros(f.altura)),
                    0.0,
                );
            }
            None => {
                let nome_id = c.id(id_c.uuid(), "forro.nome", 0);
                c.texto_centrado(nome_id, (cx, cy + alt), alt, &comodo.nome, 0.0);
                let sem_id = c.id(id_c.uuid(), "forro.sem", 0);
                c.texto_centrado(sem_id, (cx, cy - alt), alt, "Sem forro", 0.0);
            }
        }
    }
    vista_de(c)
}

/// Gera a **paginação de piso** do escopo: o contorno de cada região de piso (camada `AX-PISO`) e a
/// grade de juntas `largura_mm` x `altura_mm` dentro dela (camada `AX-PISO-JUNTA`), com a origem
/// comum do escopo. Sem piso no escopo, ou módulo que não vale, sai com aviso e sem grade.
pub fn gerar_paginacao_de_piso(
    projeto: &Projeto,
    escopo: Escopo,
    largura_mm: f64,
    altura_mm: f64,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::PaginacaoDePiso);
    let alt = 2.5 * parametros.escala_valida();
    let modulo_ok = |v: f64| {
        v.is_finite() && (modelo::MODULO_MINIMO_MM..=modelo::MODULO_MAXIMO_MM).contains(&v)
    };
    if !(modulo_ok(largura_mm) && modulo_ok(altura_mm)) {
        c.aviso(
            CodigoDeAviso::VistaInvalida,
            None,
            "O módulo de paginação precisa ter lados entre 10 mm e 10 m.",
        );
        return vista_de(c);
    }
    let comodos = match comodos_do_escopo(projeto, escopo) {
        Ok(v) => v,
        Err(aviso) => {
            c.avisos.push(aviso);
            return vista_de(c);
        }
    };
    // Regiões de piso do escopo: (id do cômodo, contorno da região).
    let mut regioes: Vec<(Id<Comodo>, Vec<modelo::PontoPlanta>, String)> = Vec::new();
    for (id_c, comodo) in &comodos {
        let pisos = projeto
            .pisos()
            .iter()
            .filter(|(_, p)| p.comodo == *id_c && p.fase != Fase::Demolir)
            .map(|(_, p)| p);
        for piso in pisos {
            let regiao = piso
                .contorno
                .clone()
                .unwrap_or_else(|| comodo.contorno.clone());
            if regiao.len() >= 3 {
                regioes.push((*id_c, regiao, comodo.nome.clone()));
            }
        }
    }
    if regioes.is_empty() {
        c.aviso(
            CodigoDeAviso::VistaInvalida,
            None,
            "Nenhum piso do escopo tem contorno para paginar: cadastre o piso dos cômodos.",
        );
        return vista_de(c);
    }
    // Origem comum: o canto de baixo-esquerda de tudo o que tem piso.
    let todos: Vec<_> = regioes.iter().flat_map(|(_, r, _)| r.iter()).collect();
    let xmin = todos.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let xmax = todos.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let ymin = todos.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let ymax = todos.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let linhas = (xmax - xmin) / largura_mm + (ymax - ymin) / altura_mm;
    if linhas > LIMITE_DE_LINHAS_DA_GRADE {
        c.aviso(
            CodigoDeAviso::LimiteDeEntidades,
            None,
            "O módulo é pequeno demais para o tamanho do escopo: a grade não foi desenhada.",
        );
        return vista_de(c);
    }
    let mut seq = 0u32;
    for (id_c, regiao, nome) in &regioes {
        let pts: Vec<_> = regiao.iter().map(|p| (p.x, p.y)).collect();
        seq += 1;
        let id_r = c.id(id_c.uuid(), "piso.regiao", seq);
        c.polilinha(id_r, camadas::PISO, &pts, true);
        for (a, b) in grade_no_poligono(regiao, (xmin, ymin), (largura_mm, altura_mm)) {
            seq += 1;
            let id_j = c.id(id_c.uuid(), "piso.junta", seq);
            c.linha(id_j, camadas::JUNTA, a, b);
        }
        let (cx, cy) = centro(regiao, alt);
        let id_n = c.id(id_c.uuid(), "piso.nome", 0);
        c.texto_centrado(id_n, (cx, cy), alt, nome, 0.0);
    }
    let id_m = c.id(modelo::Uuid::nil(), "piso.modulo", 0);
    c.texto_centrado(
        id_m,
        ((xmin + xmax) / 2.0, ymax + 3.0 * alt),
        alt,
        &format!(
            "Módulo {} x {} mm",
            largura_mm.round() as i64,
            altura_mm.round() as i64
        ),
        0.0,
    );
    vista_de(c)
}

#[cfg(test)]
mod testes_do_centro {
    use super::*;

    fn contorno(pts: &[(f64, f64)]) -> Vec<modelo::PontoPlanta> {
        pts.iter()
            .map(|&(x, y)| modelo::PontoPlanta::novo(x, y))
            .collect()
    }

    /// Dentro do contorno e a mais de 1 mm de toda aresta.
    fn dentro_com_folga(p: Ponto, pts: &[modelo::PontoPlanta]) -> bool {
        let n = pts.len();
        modelo::ponto_no_poligono(modelo::PontoPlanta::novo(p.0, p.1), pts)
            && (0..n).all(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                super::super::geo::ponto_a_segmento(p, (a.x, a.y), (b.x, b.y)).0 > 1.0
            })
    }

    /// M13: a média dos vértices de um L de 10 m por 10 m (com o braço de 2 m) cai no vazio, (4, 4) m.
    /// O rótulo tem de cair dentro do cômodo.
    #[test]
    fn rotulo_de_comodo_em_l_fica_dentro() {
        let pts = contorno(&[
            (0.0, 0.0),
            (10000.0, 0.0),
            (10000.0, 2000.0),
            (2000.0, 2000.0),
            (2000.0, 10000.0),
            (0.0, 10000.0),
        ]);
        let p = centro(&pts, 125.0);
        assert!(dentro_com_folga(p, &pts), "rótulo fora do L: {p:?}");
    }

    /// M13: em U, a média dos vértices, (5, 5,5) m, cai no vão entre as pernas.
    #[test]
    fn rotulo_de_comodo_em_u_fica_dentro() {
        let pts = contorno(&[
            (0.0, 0.0),
            (10000.0, 0.0),
            (10000.0, 10000.0),
            (8000.0, 10000.0),
            (8000.0, 2000.0),
            (2000.0, 2000.0),
            (2000.0, 10000.0),
            (0.0, 10000.0),
        ]);
        let p = centro(&pts, 125.0);
        assert!(dentro_com_folga(p, &pts), "rótulo fora do U: {p:?}");
    }

    /// M13: em T o centro já cai dentro. Continua dentro.
    #[test]
    fn rotulo_de_comodo_em_t_fica_dentro() {
        let pts = contorno(&[
            (4000.0, 0.0),
            (6000.0, 0.0),
            (6000.0, 6000.0),
            (10000.0, 6000.0),
            (10000.0, 8000.0),
            (0.0, 8000.0),
            (0.0, 6000.0),
            (4000.0, 6000.0),
        ]);
        let p = centro(&pts, 125.0);
        assert!(dentro_com_folga(p, &pts), "rótulo fora do T: {p:?}");
    }

    /// M13: no retângulo o ponto é o mesmo de antes, o centro.
    #[test]
    fn retangulo_mantem_o_centro() {
        let pts = contorno(&[(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)]);
        let (x, y) = centro(&pts, 125.0);
        assert!(
            (x - 2000.0).abs() < 1e-9 && (y - 1500.0).abs() < 1e-9,
            "({x}, {y})"
        );
    }
}
