//! Vistas arquitetônicas adicionais (D7): Fachada, Planta de Cobertura e Planta de Situação.
//!
//! Todas as funções são puras e determinísticas: a mesma entrada produz sempre o mesmo
//! [`Documento2D`] na mesma ordem, com `Id` derivados estáveis.

use modelo::{
    Cota, DirecaoCardeal, ETIQUETA_A_DEFINIR_COTA, Forma2D, Id, Nivel, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoCota, Uuid, Vetor3D,
};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{P, TOL, area_com_sinal, cruz, dist, mul, norma, ponto_a_segmento, soma, sub};
use super::ids::TipoDeVista;
use super::obra::ESPESSURA_TELHADO_MM;
use super::parede::{ParedeGeo, paredes_do_predio};
use super::planta::nivel_de_planta_da_parede;
use super::{CodigoDeAviso, ParametrosVista, Vista};

/// Nome da camada de referência para o terreno / lote na Planta de Situação.
pub const CAMADA_REF_TERRENO: &str = "AX-REF-TERRENO";

/// Vetor horizontal `u` (esquerda -> direita no desenho da fachada) e profundidade `d`
/// (olhando para a direção cardeal).
fn eixos_fachada(dir: DirecaoCardeal) -> (P, P) {
    match dir {
        DirecaoCardeal::Norte => ((1.0, 0.0), (0.0, 1.0)),
        DirecaoCardeal::Sul => ((-1.0, 0.0), (0.0, -1.0)),
        DirecaoCardeal::Leste => ((0.0, -1.0), (1.0, 0.0)),
        DirecaoCardeal::Oeste => ((0.0, 1.0), (-1.0, 0.0)),
    }
}

/// O nome da fachada (o lado que ela mostra): a direção OPOSTA ao olhar. Quem olha para o sul vê a
/// parede norte, então `olhando_para: Sul` é a "Fachada Norte". Só o nome escrito muda: o campo gravado
/// `TipoDaVista::Fachada { olhando_para }` segue o olhar.
pub fn nome_da_fachada(olhando_para: DirecaoCardeal) -> &'static str {
    match olhando_para {
        DirecaoCardeal::Norte => "Sul",
        DirecaoCardeal::Sul => "Norte",
        DirecaoCardeal::Leste => "Oeste",
        DirecaoCardeal::Oeste => "Leste",
    }
}

fn proj_h(p: PontoPlanta, u: P) -> f64 {
    p.x * u.0 + p.y * u.1
}

/// Um retângulo no plano da fachada: (h mínimo, z mínimo, h máximo, z máximo).
type Rect = (f64, f64, f64, f64);

/// O retângulo `r` menos `s`, em até quatro pedaços (esquerda, direita, embaixo e em cima de `s`).
fn subtrair(r: Rect, s: Rect) -> Vec<Rect> {
    let (rh0, rz0, rh1, rz1) = r;
    let (sh0, sz0, sh1, sz1) = s;
    if sh1 <= rh0 || sh0 >= rh1 || sz1 <= rz0 || sz0 >= rz1 {
        return vec![r];
    }
    let (h0, h1) = (rh0.max(sh0), rh1.min(sh1));
    let mut pedacos = Vec::new();
    if sh0 > rh0 {
        pedacos.push((rh0, rz0, sh0.min(rh1), rz1));
    }
    if sh1 < rh1 {
        pedacos.push((sh1.max(rh0), rz0, rh1, rz1));
    }
    if sz0 > rz0 {
        pedacos.push((h0, rz0, h1, sz0.min(rz1)));
    }
    if sz1 < rz1 {
        pedacos.push((h0, sz1.max(rz0), h1, rz1));
    }
    pedacos.retain(|p| p.2 - p.0 > TOL && p.3 - p.1 > TOL);
    pedacos
}

/// A parte de `r` que nenhum retângulo de `tapam` cobre.
fn visivel(r: Rect, tapam: &[Rect]) -> Vec<Rect> {
    let mut pedacos = vec![r];
    for &s in tapam {
        pedacos = pedacos.iter().flat_map(|&p| subtrair(p, s)).collect();
    }
    pedacos
}

/// O contorno de um retângulo (h, z) em quatro pontos, para a polilinha.
fn retangulo_hz(r: Rect) -> [(f64, f64); 4] {
    let (h0, z0, h1, z1) = r;
    [(h0, z0), (h1, z0), (h1, z1), (h0, z1)]
}

/// Ponto dentro do contorno (regra do cruzamento de arestas).
fn ponto_no_contorno(q: PontoPlanta, pts: &[PontoPlanta]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut dentro = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            dentro = !dentro;
        }
        j = i;
    }
    dentro
}

/// Parede externa: um dos dois lados dela cai fora dos cômodos do mesmo nível (sem cômodo nenhum no
/// nível, toda parede conta como externa). Paredes livres (sem cômodo dos dois lados) também contam.
fn parede_externa(projeto: &Projeto, p: &Parede) -> bool {
    let nivel = nivel_de_planta_da_parede(projeto, p);
    let comodos: Vec<&[PontoPlanta]> = projeto
        .comodos()
        .iter()
        .filter(|(_, c)| nivel == Some(c.nivel))
        .map(|(_, c)| c.contorno.as_slice())
        .collect();
    if comodos.is_empty() {
        return true;
    }
    let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let comp = dx.hypot(dy);
    if comp <= TOL {
        return false;
    }
    let normal = (-dy / comp, dx / comp);
    let meio = ((p.inicio.x + p.fim.x) / 2.0, (p.inicio.y + p.fim.y) / 2.0);
    let folga = p.espessura / 2.0 + 10.0;
    let dentro = |sinal: f64| {
        let q = PontoPlanta::novo(
            meio.0 + normal.0 * sinal * folga,
            meio.1 + normal.1 * sinal * folga,
        );
        comodos.iter().any(|c| ponto_no_contorno(q, c))
    };
    !(dentro(1.0) && dentro(-1.0))
}

fn elevacao_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> f64 {
    nivel
        .and_then(|id| projeto.obter(id))
        .map_or(0.0, |n| n.elevacao)
}

fn pe_direito_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> f64 {
    nivel
        .and_then(|id| projeto.obter(id))
        .map_or(2800.0, |n| n.pe_direito)
}

pub(crate) fn formatar_cota_nivel(mm: f64) -> String {
    let m = mm / 1000.0;
    if m.abs() < 0.0005 {
        "±0,00".to_owned()
    } else if m > 0.0 {
        format!("+{:.2}", m).replace('.', ",")
    } else {
        format!("{:.2}", m).replace('.', ",")
    }
}

fn cota_linear_simples(a: P, b: P, linha: P, vertical: bool) -> Cota {
    Cota {
        tipo: TipoCota::Linear,
        rotacao: if vertical { 90.0 } else { 0.0 },
        ponto13: Vetor3D::novo(a.0, a.1, 0.0),
        ponto14: Vetor3D::novo(b.0, b.1, 0.0),
        ponto_definicao: Vetor3D::novo(linha.0, linha.1, 0.0),
        ..Cota::default()
    }
}

/// Gera a **Fachada** da edificação olhando para `olhando_para`, projetando todos os pavimentos,
/// paredes, aberturas, lajes e coberturas.
pub fn gerar_fachada(
    projeto: &Projeto,
    olhando_para: DirecaoCardeal,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Fachada);
    let (u, _d) = eixos_fachada(olhando_para);
    let escala = parametros.escala_valida();

    let mut h_min = f64::INFINITY;
    let mut h_max = f64::NEG_INFINITY;
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    let mut paredes_desenhadas = 0usize;
    let mut aberturas_desenhadas = 0usize;

    let mut atualizar_limites = |h: f64, z: f64| {
        if h.is_finite() {
            h_min = h_min.min(h);
            h_max = h_max.max(h);
        }
        if z.is_finite() {
            z_min = z_min.min(z);
            z_max = z_max.max(z);
        }
    };

    // 1. Paredes externas de todos os níveis, em ordem determinística de Id, e as aberturas delas. Só
    // essas entram (as paredes internas não). O que fica atrás de uma parede mais próxima, vista desta
    // direção, não aparece: cada parede e cada abertura sai só nos pedaços que nenhuma parede externa
    // mais próxima cobre (linhas escondidas).
    let mut paredes: Vec<(Id<Parede>, &Parede)> = projeto.paredes().iter().collect();
    paredes.sort_by_key(|(id, _)| *id);
    let d = eixos_fachada(olhando_para).1;
    let profundidade = |p: PontoPlanta| -(p.x * d.0 + p.y * d.1);

    // Cada parede externa com o seu retângulo (h, z) e a profundidade do ponto médio.
    struct ParedeVisivel {
        id: Id<Parede>,
        parede: usize,
        rect: Rect,
        profundidade: f64,
    }
    let mut externas: Vec<ParedeVisivel> = Vec::new();
    for (k, (id_parede, parede)) in paredes.iter().enumerate() {
        if !parede_externa(projeto, parede) {
            continue;
        }
        // I3: o nível efetivo da parede (o próprio, ou o do ambiente; S3: sem nível, o mais baixo).
        let nivel = nivel_de_planta_da_parede(projeto, parede);
        let z0 = elevacao_do_nivel(projeto, nivel);
        let z1 = z0 + parede.altura;
        let h0 = proj_h(parede.inicio, u);
        let h1 = proj_h(parede.fim, u);
        if (h1 - h0).abs() <= TOL {
            continue;
        }
        let (ha, hb) = if h0 <= h1 { (h0, h1) } else { (h1, h0) };
        atualizar_limites(ha, z0);
        atualizar_limites(hb, z1);
        let meio = PontoPlanta::novo(
            (parede.inicio.x + parede.fim.x) / 2.0,
            (parede.inicio.y + parede.fim.y) / 2.0,
        );
        externas.push(ParedeVisivel {
            id: *id_parede,
            parede: k,
            rect: (ha, z0, hb, z1),
            profundidade: profundidade(meio),
        });
    }

    for w in externas.iter() {
        // As paredes externas mais perto do observador (profundidade estritamente maior).
        let mais_perto: Vec<Rect> = externas
            .iter()
            .filter(|v| v.profundidade > w.profundidade + TOL)
            .map(|v| v.rect)
            .collect();
        let (_, parede) = paredes[w.parede];
        let ret_parede = visivel(w.rect, &mais_perto);
        for (k, r) in ret_parede.iter().enumerate() {
            let ident = c.id(w.id.uuid(), "fachada.parede", k as u32);
            c.polilinha(ident, camadas::PAREDE, &retangulo_hz(*r), true);
        }
        if !ret_parede.is_empty() {
            paredes_desenhadas += 1;
        }

        // Aberturas dessa parede (o vão na parede, na própria face: só as mais perto a escondem).
        let dx = parede.fim.x - parede.inicio.x;
        let dy = parede.fim.y - parede.inicio.y;
        let comp = dx.hypot(dy);
        if comp <= TOL {
            continue;
        }
        let z0 = w.rect.1;
        let mut aberturas_da_parede: Vec<_> = projeto
            .aberturas()
            .iter()
            .filter(|(_, ab)| ab.parede == w.id)
            .collect();
        aberturas_da_parede.sort_by_key(|(id, _)| *id);

        for (id_ab, ab) in aberturas_da_parede {
            let t0 = (ab.posicao / comp).clamp(0.0, 1.0);
            let t1 = ((ab.posicao + ab.largura) / comp).clamp(0.0, 1.0);
            let p0 = PontoPlanta::novo(parede.inicio.x + dx * t0, parede.inicio.y + dy * t0);
            let p1 = PontoPlanta::novo(parede.inicio.x + dx * t1, parede.inicio.y + dy * t1);
            let ah0 = proj_h(p0, u);
            let ah1 = proj_h(p1, u);
            if (ah1 - ah0).abs() <= TOL {
                continue;
            }
            let (xa, xb) = if ah0 <= ah1 { (ah0, ah1) } else { (ah1, ah0) };
            let za = z0 + ab.peitoril;
            let zb = za + ab.altura;
            let rect_ab: Rect = (xa, za, xb, zb);
            let visiveis = visivel(rect_ab, &mais_perto);
            let inteira = visiveis.len() == 1 && visiveis[0] == rect_ab;
            for (k, r) in visiveis.iter().enumerate() {
                let id_ent = c.id(id_ab.uuid(), "fachada.abertura", k as u32);
                c.polilinha(id_ent, camadas::ABERTURA, &retangulo_hz(*r), true);
            }
            // O detalhe interno (folha, batente, montante) só sai quando a abertura inteira aparece.
            if inteira {
                match ab.tipo {
                    TipoAbertura::Janela => {
                        let xm = (xa + xb) * 0.5;
                        let id_m = c.id(id_ab.uuid(), "fachada.janela.montante", 0);
                        c.linha(id_m, camadas::ABERTURA, (xm, za), (xm, zb));
                    }
                    TipoAbertura::Porta => {
                        let xm = xa + (xb - xa) * 0.85;
                        let zm = za + (zb - za) * 0.48;
                        let id_m = c.id(id_ab.uuid(), "fachada.porta.macaneta", 0);
                        c.linha(id_m, camadas::ABERTURA, (xm, zm - 40.0), (xm, zm + 40.0));
                    }
                    TipoAbertura::Vao => {}
                }
            }
            if !visiveis.is_empty() {
                aberturas_desenhadas += 1;
            }
        }
    }

    // 2. Lajes.
    let mut lajes: Vec<_> = projeto.lajes().iter().collect();
    lajes.sort_by_key(|(id, _)| *id);
    for (id_laje, laje) in lajes {
        if laje.contorno.len() < 3 {
            continue;
        }
        let z_nivel = elevacao_do_nivel(projeto, Some(laje.nivel));
        let z_topo = z_nivel + laje.elevacao_topo;
        let z_base = z_topo - laje.espessura;
        let mut lmin = f64::INFINITY;
        let mut lmax = f64::NEG_INFINITY;
        for &p in &laje.contorno {
            let h = proj_h(p, u);
            lmin = lmin.min(h);
            lmax = lmax.max(h);
        }
        if lmax - lmin <= TOL {
            continue;
        }
        atualizar_limites(lmin, z_base);
        atualizar_limites(lmax, z_topo);
        let ret = [
            (lmin, z_base),
            (lmax, z_base),
            (lmax, z_topo),
            (lmin, z_topo),
        ];
        let ident = c.id(id_laje.uuid(), "fachada.laje", 0);
        c.polilinha(ident, camadas::LAJE, &ret, true);
    }

    // 3. Coberturas.
    let mut coberturas: Vec<_> = projeto.coberturas().iter().collect();
    coberturas.sort_by_key(|(id, _)| *id);
    for (id_cob, cob) in coberturas {
        if cob.contorno.len() < 3 {
            continue;
        }
        let z_base = elevacao_do_nivel(projeto, Some(cob.nivel))
            + pe_direito_do_nivel(projeto, Some(cob.nivel));
        let mut cmin = f64::INFINITY;
        let mut cmax = f64::NEG_INFINITY;
        for &p in &cob.contorno {
            let h = proj_h(p, u);
            cmin = cmin.min(h);
            cmax = cmax.max(h);
        }
        if cmax - cmin <= TOL {
            continue;
        }
        // A cumeeira é a do desenho (a mesma do 3D e do corte): a água A DEFINIR entra com a média.
        // S1 ou S6 (telhado sem esqueleto reto) sai como laje plana na base (sem cumeeira).
        let plana = cob.telhado_sem_esqueleto();
        let max_subida = if plana {
            0.0
        } else {
            cob.para_o_desenho().altura_cumeeira()
        };
        // Com águas, as bordas do desenho são as do contorno afastado (o beiral já está nas regiões, R2).
        // Sem águas, a laje sai com o beiral de todas as arestas (`contorno_sem_aguas`). Plana (S1 ou S6): ±beiral.
        let (cmin_b, cmax_b) = if max_subida > TOL || (!plana && cob.aguas.is_empty()) {
            let mut amin = f64::INFINITY;
            let mut amax = f64::NEG_INFINITY;
            for p in cob.contorno_de_desenho() {
                let h = proj_h(p, u);
                amin = amin.min(h);
                amax = amax.max(h);
            }
            (amin, amax)
        } else {
            (cmin - cob.beiral, cmax + cob.beiral)
        };
        // S6: a fachada soma a espessura do telhado, como o corte: a cumeeira sai na mesma cota nos dois.
        let z_cumeeira = z_base + max_subida + ESPESSURA_TELHADO_MM;

        atualizar_limites(cmin_b, z_base);
        atualizar_limites(cmax_b, z_cumeeira);

        // R3: a silhueta do telhado (a maior altura de cada água em cada linha da vista), não um
        // triângulo com o pico no meio.
        let pts_telhado = if max_subida > TOL {
            // T6 (R2): a silhueta já traz o beiral, porque as regiões são do contorno afastado.
            let silhueta = super::obra::silhueta_da_cobertura(cob, u);
            // O contorno da fachada vai pela silhueta por cima (com a espessura) e volta por baixo. Por
            // baixo, o telhado fica na base, e na ponta do beiral (que desce abaixo dela) fica na própria
            // face de baixo da ponta. Assim o polígono não se cruza quando o beiral desce abaixo da base.
            let mut pts: Vec<(f64, f64)> = silhueta
                .iter()
                .map(|&(h, z)| (h, z_base + z + ESPESSURA_TELHADO_MM))
                .collect();
            pts.extend(
                silhueta
                    .iter()
                    .rev()
                    .map(|&(h, z)| (h, z_base + z.min(0.0))),
            );
            pts
        } else {
            vec![
                (cmin_b, z_base),
                (cmax_b, z_base),
                (cmax_b, z_cumeeira),
                (cmin_b, z_cumeeira),
            ]
        };
        // T6: a ponta do beiral pode descer abaixo da base: entra nos limites do desenho.
        for &(h, z) in &pts_telhado {
            atualizar_limites(h, z);
        }
        let ident = c.id(id_cob.uuid(), "fachada.cobertura", 0);
        c.polilinha(ident, camadas::COBERTURA, &pts_telhado, true);

        if let Some(alt_plat) = cob.platibanda {
            let z_plat = z_base + alt_plat;
            atualizar_limites(cmin, z_plat);
            atualizar_limites(cmax, z_plat);
            let ret_plat = [
                (cmin, z_base),
                (cmax, z_base),
                (cmax, z_plat),
                (cmin, z_plat),
            ];
            let id_p = c.id(id_cob.uuid(), "fachada.platibanda", 0);
            c.polilinha(id_p, camadas::PAREDE, &ret_plat, true);
        }
    }

    // 4. Linha de terreno, níveis de referência, cotas de altura e título.
    let mut niveis_ordenados: Vec<_> = projeto.niveis().iter().collect();
    niveis_ordenados.sort_by(|(id_a, a), (id_b, b)| {
        a.elevacao
            .total_cmp(&b.elevacao)
            .then_with(|| a.ordem.cmp(&b.ordem))
            .then_with(|| id_a.cmp(id_b))
    });

    if h_min.is_finite() && h_max.is_finite() && z_min.is_finite() && z_max.is_finite() {
        let margem_terra = 15.0 * escala;
        let id_terra = c.id(Uuid::from_u128(0xFAC4_0001), "fachada.terreno", 0);
        c.linha(
            id_terra,
            camadas::PISO,
            (h_min - margem_terra, z_min),
            (h_max + margem_terra, z_min),
        );

        let alt_txt = 2.5 * escala;
        for (idx, (id_n, n)) in niveis_ordenados.iter().enumerate() {
            let x_ini = h_min - 8.0 * escala;
            let x_fim = h_max + 8.0 * escala;
            let id_l = c.id(id_n.uuid(), "fachada.nivel.linha", idx as u32);
            c.linha(
                id_l,
                camadas::EIXO,
                (x_ini, n.elevacao),
                (x_fim, n.elevacao),
            );

            // N3: cota marcada "A DEFINIR" sai como na planta, sem o número que veio do perfil.
            let cota_txt = if projeto.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA) {
                "A DEFINIR".to_owned()
            } else {
                formatar_cota_nivel(n.elevacao)
            };
            let texto = format!("{} ({cota_txt})", n.nome);
            let id_t = c.id(id_n.uuid(), "fachada.nivel.texto", idx as u32);
            c.texto(
                id_t,
                (x_ini - 2.0 * escala, n.elevacao + 1.5 * escala),
                alt_txt,
                &texto,
                0.0,
                (2, 0),
            );
        }

        if parametros.cotas {
            let x_cota = h_max + 12.0 * escala;
            // Cota total de altura.
            c.cota(
                Uuid::from_u128(0xFAC4_0002),
                "fachada.cota.total",
                0,
                cota_linear_simples(
                    (h_max, z_min),
                    (h_max, z_max),
                    (x_cota + 8.0 * escala, z_min),
                    true,
                ),
            );
            // Cotas entre níveis consecutivos.
            for par in niveis_ordenados.windows(2) {
                let (id_a, a) = par[0];
                let (_, b) = par[1];
                if (b.elevacao - a.elevacao).abs() > TOL {
                    c.cota(
                        id_a.uuid(),
                        "fachada.cota.nivel",
                        0,
                        cota_linear_simples(
                            (h_max, a.elevacao),
                            (h_max, b.elevacao),
                            (x_cota, a.elevacao),
                            true,
                        ),
                    );
                }
            }
        }

        if parametros.titulo {
            let id_tit = c.id(Uuid::from_u128(0xFAC4_0003), "fachada.titulo", 0);
            c.texto_centrado(
                id_tit,
                ((h_min + h_max) * 0.5, z_min - 10.0 * escala),
                3.5 * escala,
                &format!("FACHADA {}", nome_da_fachada(olhando_para).to_uppercase()),
                0.0,
            );
        }
    }

    let cotas = c.fechar_cotas();
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: paredes_desenhadas,
        aberturas: aberturas_desenhadas,
        moveis: 0,
        cotas,

        origens: Default::default(),
    }
}

/// Caimento para o rótulo: até 2 casas, com vírgula e sem os zeros do fim ("8,33", "30", "8,5").
/// O valor guardado não muda; só a escrita é cortada (R11).
fn caimento_como_texto(v: f64) -> String {
    let texto = format!("{v:.2}");
    let texto = texto.trim_end_matches('0').trim_end_matches('.');
    texto.replace('.', ",")
}

/// IMP-2: o maior trecho da reta `base + s * dir` que cai dentro da `regiao` (o meio do trecho tem de
/// estar dentro e a mais de 1 mm de toda aresta, para os trechos que passam por fora em L ou U e os que
/// correm sobre uma aresta). Devolve os `s` do começo e do fim.
/// `None` se a reta não passa por dentro da região.
fn maior_trecho_interno(regiao: &[PontoPlanta], base: P, dir: P) -> Option<(f64, f64)> {
    let n = regiao.len();
    let mut cortes: Vec<f64> = Vec::new();
    for i in 0..n {
        let a = (regiao[i].x, regiao[i].y);
        let b = (regiao[(i + 1) % n].x, regiao[(i + 1) % n].y);
        let e = (b.0 - a.0, b.1 - a.1);
        let den = cruz(dir, e);
        if den.abs() < 1e-12 {
            continue;
        }
        let w = (a.0 - base.0, a.1 - base.1);
        let s = cruz(w, e) / den;
        let t = cruz(w, dir) / den;
        if (-1e-9..=1.0 + 1e-9).contains(&t) {
            cortes.push(s);
        }
    }
    cortes.sort_by(f64::total_cmp);
    let mut melhor: Option<(f64, f64)> = None;
    for par in cortes.windows(2) {
        let (s0, s1) = (par[0], par[1]);
        if s1 - s0 <= TOL {
            continue;
        }
        let meio = (
            base.0 + dir.0 * (s0 + s1) / 2.0,
            base.1 + dir.1 * (s0 + s1) / 2.0,
        );
        let dentro = modelo::ponto_no_poligono(PontoPlanta::novo(meio.0, meio.1), regiao);
        // IMP-A: `ponto_no_poligono` conta a borda como dentro. Um trecho que corre sobre uma aresta
        // (a reentrante, no L) tem o meio na borda: não serve, senão a seta sai por cima do contorno.
        let longe_da_borda = (0..n).all(|j| {
            let a = (regiao[j].x, regiao[j].y);
            let b = (regiao[(j + 1) % n].x, regiao[(j + 1) % n].y);
            ponto_a_segmento(meio, a, b).0 > 1.0
        });
        if dentro && longe_da_borda && melhor.is_none_or(|(a, b)| s1 - s0 > b - a) {
            melhor = Some((s0, s1));
        }
    }
    melhor
}

/// MEN-1: a posição (centro do texto) do rótulo do caimento. `meio` é o meio da haste, `dir` a direção do
/// afastamento (a perpendicular à seta, `p`) e `afastamento` quanto a caixa do texto fica para esse lado (o do
/// item 6). Tenta o lado de hoje (`t = 1`); se a caixa não cabe na água dele, o outro (`t = -1`). Se nenhum cabe,
/// escolhe, entre os dois lados e o centro, a posição em que o centro do texto fica dentro da água, de preferência
/// sem cruzar a haste. Sem nenhuma, o centro da haste.
fn posicao_do_rotulo_do_caimento(
    meio: P,
    dir: P,
    afastamento: f64,
    rotulo: &str,
    altura: f64,
    haste: (P, P),
    regiao: &[PontoPlanta],
) -> P {
    let em = |t: f64| {
        (
            meio.0 + dir.0 * afastamento * t,
            meio.1 + dir.1 * afastamento * t,
        )
    };
    let caixa = |p: P| super::rotulos::caixa_texto(p, rotulo, altura, 0.0);
    for t in [1.0, -1.0] {
        if caixa_cabe_na_regiao(caixa(em(t)), regiao) {
            return em(t);
        }
    }
    const PASSOS: usize = 20;
    let candidatos: Vec<P> = (0..=PASSOS)
        .map(|k| em(1.0 - 2.0 * k as f64 / PASSOS as f64))
        .collect();
    let dentro = |p: P| modelo::ponto_no_poligono(PontoPlanta::novo(p.0, p.1), regiao);
    let (a, b) = haste;
    candidatos
        .iter()
        .copied()
        .find(|&p| dentro(p) && !segmento_cruza_caixa(a, b, caixa(p)))
        .or_else(|| candidatos.iter().copied().find(|&p| dentro(p)))
        .unwrap_or(meio)
}

/// MEN-1: a caixa `[xmin, ymin, xmax, ymax]` cabe inteira na `regiao`: os quatro cantos estão dentro e nenhuma
/// aresta da região corta o interior da caixa.
fn caixa_cabe_na_regiao(c: [f64; 4], regiao: &[PontoPlanta]) -> bool {
    let cantos = [(c[0], c[1]), (c[2], c[1]), (c[2], c[3]), (c[0], c[3])];
    let n = regiao.len();
    cantos
        .iter()
        .all(|&q| modelo::ponto_no_poligono(PontoPlanta::novo(q.0, q.1), regiao))
        && (0..n).all(|i| {
            let a = (regiao[i].x, regiao[i].y);
            let b = (regiao[(i + 1) % n].x, regiao[(i + 1) % n].y);
            !segmento_cruza_caixa(a, b, c)
        })
}

/// MEN-1: se o segmento `a`-`b` passa pelo interior aberto da caixa `[xmin, ymin, xmax, ymax]` (Liang-Barsky).
/// Encostar na borda não conta.
fn segmento_cruza_caixa(a: P, b: P, c: [f64; 4]) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a.0 - c[0]),
        (dx, c[2] - a.0),
        (-dy, a.1 - c[1]),
        (dy, c[3] - a.1),
    ] {
        if p.abs() < 1e-12 {
            if q <= 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return false;
                }
                t1 = t1.min(r);
            }
        }
    }
    t0 < t1
}

/// Quantas retas horizontais a varredura do `ponto_interno` percorre.
const VARREDURAS_DO_PONTO_INTERNO: usize = 64;

/// M13: um ponto que sempre cai dentro do contorno, para o rótulo de cômodo, de forro e de cobertura.
/// É o centro de área quando cai dentro com folga (a mais de 1 mm de toda aresta, a regra da seta, e
/// pelo menos `folga_minima`, a altura do texto no chamador). Senão, o ponto de maior folga entre o
/// centro (se cai dentro) e o meio do maior trecho interno de uma varredura de retas horizontais
/// (MEN-3). A varredura só troca o centro por uma folga mais de 10% maior (mais 1 mm) (IMP-A): num
/// corredor todas as retas têm a folga do centro, e o ruído escolheria uma perto da ponta. Num
/// retângulo, é o centro, como antes, até no corredor estreito.
pub(super) fn ponto_interno(regiao: &[PontoPlanta], folga_minima: f64) -> P {
    let pts: Vec<P> = regiao.iter().map(|p| (p.x, p.y)).collect();
    let n = pts.len();
    let folga = |q: P| -> f64 {
        (0..n)
            .map(|i| ponto_a_segmento(q, pts[i], pts[(i + 1) % n]).0)
            .fold(f64::INFINITY, f64::min)
    };
    let c = super::planta::centroide(&pts);
    let c_dentro = modelo::ponto_no_poligono(PontoPlanta::novo(c.0, c.1), regiao);
    let folga_c = if c_dentro { folga(c) } else { 0.0 };
    if c_dentro && folga_c > 1.0 && folga_c >= folga_minima {
        return c;
    }
    let ymin = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let ymax = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    // As retas da varredura competem entre si, com folga estritamente maior.
    let mut melhor: Option<(f64, P)> = None;
    for k in 0..VARREDURAS_DO_PONTO_INTERNO {
        let y = ymin + (ymax - ymin) * (k as f64 + 0.5) / VARREDURAS_DO_PONTO_INTERNO as f64;
        let base = (0.0, y);
        let Some((s0, s1)) = maior_trecho_interno(regiao, base, (1.0, 0.0)) else {
            continue;
        };
        let meio = (base.0 + (s0 + s1) / 2.0, y);
        let f = folga(meio);
        if melhor.is_none_or(|(g, _)| f > g) {
            melhor = Some((f, meio));
        }
    }
    // IMP-A: contra o centro (quando cai dentro), a varredura precisa de folga mais de 10% maior,
    // mais 1 mm. Num corredor, todas as retas empatam com o centro e ele fica.
    match melhor {
        Some((f, p)) if !c_dentro || f > folga_c * 1.1 + 1.0 => p,
        _ => c,
    }
}

/// Contorno afastado `d` mm para fora (beiral, B5): cada vértice sai pela bissetriz das duas
/// arestas vizinhas, na distância que mantém `d` de cada uma. Vale para qualquer polígono simples.
/// Canto agudo com a ponta a mais de 4 x `d` (R8): chanfro, dois pontos à distância `d` de cada aresta.
fn contorno_deslocado(pts: &[P], d: f64) -> Vec<P> {
    let n = pts.len();
    // Com área positiva o contorno é anti-horário: a normal que aponta para fora da aresta a→b é
    // (dy, -dx). Com área negativa, o sinal inverte.
    let area2: f64 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let sinal = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let normal = |a: P, b: P| -> P {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let comp = dx.hypot(dy).max(1e-12);
        (sinal * dy / comp, -sinal * dx / comp)
    };
    // R8: a bissetriz (esquadria) só vale até 4 x `d` do vértice, o mesmo limite de `ponto_do_beiral`
    // (modelo). Acima disso, num canto agudo, a ponta sai muito longe: corta-se com um chanfro, que
    // são os dois pontos à distância `d` de cada aresta vizinha.
    let mut saida = Vec::with_capacity(n + 2);
    for i in 0..n {
        let v = pts[i];
        let n1 = normal(pts[(i + n - 1) % n], v);
        let n2 = normal(v, pts[(i + 1) % n]);
        let denom = 1.0 + n1.0 * n2.0 + n1.1 * n2.1;
        if denom.abs() < 1e-9 {
            // Aresta que volta sobre si mesma: usa só a normal da aresta de entrada.
            saida.push((v.0 + n1.0 * d, v.1 + n1.1 * d));
            continue;
        }
        let k = d / denom;
        let deslocamento = ((n1.0 + n2.0) * k, (n1.1 + n2.1) * k);
        if deslocamento.0.hypot(deslocamento.1) > 4.0 * d {
            saida.push((v.0 + n1.0 * d, v.1 + n1.1 * d));
            saida.push((v.0 + n2.0 * d, v.1 + n2.1 * d));
        } else {
            saida.push((v.0 + deslocamento.0, v.1 + deslocamento.1));
        }
    }
    saida
}

/// Gera a **Planta de Cobertura** com contorno, beiral, platibanda, setas de caimento por água
/// (exibindo `"i = X%"` ou `"i = A DEFINIR"` quando `caimento` for `None`) e cotas externas.
pub fn gerar_cobertura(projeto: &Projeto, parametros: &ParametrosVista) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Cobertura);
    let escala = parametros.escala_valida();
    let alt_txt = 2.5 * escala;

    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;

    let mut marcar = |p: P| {
        if p.0.is_finite() && p.1.is_finite() {
            x_min = x_min.min(p.0);
            x_max = x_max.max(p.0);
            y_min = y_min.min(p.1);
            y_max = y_max.max(p.1);
        }
    };

    // Projeção tracejada das paredes da edificação por baixo da cobertura.
    let mut paredes: Vec<_> = projeto.paredes().iter().collect();
    paredes.sort_by_key(|(id, _)| *id);
    for (id_p, p) in &paredes {
        let a = (p.inicio.x, p.inicio.y);
        let b = (p.fim.x, p.fim.y);
        marcar(a);
        marcar(b);
        let ident = c.id(id_p.uuid(), "cobertura.parede_proj", 0);
        c.linha(ident, camadas::LAJE, a, b);
    }

    let mut coberturas: Vec<_> = projeto.coberturas().iter().collect();
    coberturas.sort_by_key(|(id, _)| *id);

    for (id_cob, cob) in coberturas {
        if cob.contorno.len() < 3 {
            continue;
        }
        let pts: Vec<P> = cob.contorno.iter().map(|p| (p.x, p.y)).collect();
        for &p in &pts {
            marcar(p);
        }
        // M13: o rótulo da cobertura usa o mesmo ponto interno dos cômodos (não a média dos vértices).
        let (cx, cy) = ponto_interno(&cob.contorno, alt_txt);
        // S1 ou S6: telhado sem esqueleto reto, só o contorno e o beiral, com aviso.
        let plana = cob.telhado_sem_esqueleto();

        // Contorno principal.
        let id_cont = c.id(id_cob.uuid(), "cobertura.contorno", 0);
        c.polilinha(id_cont, camadas::COBERTURA, &pts, true);

        // Beiral: o contorno afastado `beiral` para fora, aresta a aresta (B5: vale para qualquer
        // polígono, não só retângulo).
        if cob.beiral > TOL {
            let pts_beiral = contorno_deslocado(&pts, cob.beiral);
            for &pb in &pts_beiral {
                marcar(pb);
            }
            let id_b = c.id(id_cob.uuid(), "cobertura.beiral", 0);
            c.polilinha(id_b, camadas::COBERTURA, &pts_beiral, true);
        }

        // Espigões, cumeeira e rincões (telhados com 2+ águas): as arestas da região de cada água no
        // esqueleto reto do modelo (A4). Sem o X que ligava cada vértice ao centro (B5). Arestas
        // repetidas (contorno e divisas entre duas águas) saem uma vez. S1 ou S6: sem esqueleto reto,
        // sai só o contorno, com o aviso abaixo.
        if cob.aguas.len() >= 2 && !plana {
            // As regiões saem do desenho: a água A DEFINIR entra com a média (decisão de 21/12/2026).
            let desenho = cob.para_o_desenho();
            let mut vistas: Vec<(P, P)> = Vec::new();
            for ai in 0..cob.aguas.len() {
                let Some(regiao) = desenho.regiao_da_agua(ai) else {
                    continue;
                };
                // I5: os espigões e rincões saem do contorno já com o beiral (`contorno_afastado`), o mesmo
                // ponto do 3D e do IFC; não do canto cru do contorno, que fica `beiral` mm para dentro.
                let pts: Vec<P> = regiao.iter().map(|p| (p.x, p.y)).collect();
                let n = pts.len();
                for i in 0..n {
                    let (a, b) = (pts[i], pts[(i + 1) % n]);
                    let repetida = vistas.iter().any(|&(p, q)| {
                        (dist(p, a) < TOL && dist(q, b) < TOL)
                            || (dist(p, b) < TOL && dist(q, a) < TOL)
                    });
                    if repetida || dist(a, b) < TOL {
                        continue;
                    }
                    vistas.push((a, b));
                    let id_esq = c.id(id_cob.uuid(), "cobertura.esqueleto", (ai * 4096 + i) as u32);
                    c.linha(id_esq, camadas::COBERTURA, a, b);
                }
            }
        }

        // Setas de caimento e rótulos de cada água (não saem no contorno não convexo com 2+ águas).
        let aguas_na_planta = if plana {
            &cob.aguas[..0]
        } else {
            &cob.aguas[..]
        };
        for (ai, agua) in aguas_na_planta.iter().enumerate() {
            let (Some(&pa), Some(&pb)) = (
                cob.contorno.get(agua.aresta_baixa.0),
                cob.contorno.get(agua.aresta_baixa.1),
            ) else {
                continue;
            };
            let mx = (pa.x + pb.x) * 0.5;
            let my = (pa.y + pb.y) * 0.5;
            let comprimento = (pb.x - pa.x).hypot(pb.y - pa.y);
            if comprimento <= TOL {
                continue;
            }
            // IMP-2: a seta sai da perpendicular à aresta baixa pelo centro dela, na normal da água
            // (`normal_da_agua`, para dentro), e ocupa o maior trecho dessa perpendicular que está dentro
            // da região (com ou sem beiral). Entre 25% e 75% desse trecho, com a ponta do lado da aresta:
            // a seta desce sempre, e fica dentro da região. Se a região não tem trecho, não sai seta.
            let (Some((nx, ny)), Some(regiao)) = (
                cob.normal_da_agua(ai),
                cob.para_o_desenho()
                    .regiao_da_agua(ai)
                    .filter(|r| !r.is_empty()),
            ) else {
                continue;
            };
            let Some((s0, s1)) = maior_trecho_interno(&regiao, (mx, my), (nx, ny)) else {
                continue;
            };
            // A ponta fica em 25% (mais perto da aresta, onde a água é mais baixa) e a cauda em 75%.
            let ponto_em = |s: f64| (mx + nx * s, my + ny * s);
            let p_fim = ponto_em(s0 + 0.25 * (s1 - s0));
            let p_ini = ponto_em(s0 + 0.75 * (s1 - s0));
            // A seta vai de dentro da água para a aresta: sua direção é -normal.
            let ux = -nx;
            let uy = -ny;
            let px = -uy;
            let py = ux;

            let id_s = c.id(id_cob.uuid(), "cobertura.seta", ai as u32);
            c.linha(id_s, camadas::COBERTURA, p_ini, p_fim);

            // Ponta da seta.
            let tam = 2.5 * escala;
            let asa1 = (
                p_fim.0 - ux * tam + px * tam * 0.45,
                p_fim.1 - uy * tam + py * tam * 0.45,
            );
            let asa2 = (
                p_fim.0 - ux * tam - px * tam * 0.45,
                p_fim.1 - uy * tam - py * tam * 0.45,
            );
            let id_a1 = c.id(id_cob.uuid(), "cobertura.seta_a1", ai as u32);
            c.linha(id_a1, camadas::COBERTURA, p_fim, asa1);
            let id_a2 = c.id(id_cob.uuid(), "cobertura.seta_a2", ai as u32);
            c.linha(id_a2, camadas::COBERTURA, p_fim, asa2);

            // B5: o caimento sai com até 2 casas, arredondado a 2 e sem zeros do fim (8,33%); ver caimento_como_texto.
            let rotulo = match agua.caimento {
                Some(v) if v.is_finite() => format!("i = {}%", caimento_como_texto(v)),
                _ => "i = A DEFINIR".to_owned(),
            };
            // Item 6 da revisão: o rótulo fica ao lado da haste, com folga de meia altura de texto, em qualquer
            // direção da seta. A caixa do texto (a de `caixa_texto`, alinhada aos eixos) fica a `alt/2` da
            // haste: o afastamento é o que a caixa ocupa para o lado `p` mais essa folga.
            let meia_l = rotulo.chars().count().max(1) as f64 * alt_txt * 0.62 * 0.5;
            let meia_a = alt_txt * 1.25 * 0.5;
            let afastamento = meia_l * px.abs() + meia_a * py.abs() + alt_txt * 0.5;
            let meio = ((p_ini.0 + p_fim.0) * 0.5, (p_ini.1 + p_fim.1) * 0.5);
            // MEN-1: em água estreita o lado de hoje pode não caber na água; ver `posicao_do_rotulo_do_caimento`.
            let pos_txt = posicao_do_rotulo_do_caimento(
                meio,
                (px, py),
                afastamento,
                &rotulo,
                alt_txt,
                (p_ini, p_fim),
                &regiao,
            );
            let id_t = c.id(id_cob.uuid(), "cobertura.caimento", ai as u32);
            c.texto_centrado(id_t, pos_txt, alt_txt, &rotulo, 0.0);
        }
        if plana {
            // S1 mantém o texto de sempre; S6 (beira que corta o contorno) tem o seu.
            let texto = if cob.contorno_nao_convexo_com_varias_aguas() {
                "CONTORNO NÃO CONVEXO: CONFERIR"
            } else {
                "BEIRA CORTA O CONTORNO: CONFERIR"
            };
            let id_t = c.id(id_cob.uuid(), "cobertura.nao_convexa", 0);
            c.texto_centrado(id_t, (cx, cy), alt_txt, texto, 0.0);
        }
    }

    if x_min.is_finite() && x_max.is_finite() && y_min.is_finite() && y_max.is_finite() {
        if parametros.cotas {
            let recuo = 10.0 * escala;
            c.cota(
                Uuid::from_u128(0xC0B3_0001),
                "cobertura.cota.largura",
                0,
                cota_linear_simples(
                    (x_min, y_min),
                    (x_max, y_min),
                    (x_min, y_min - recuo),
                    false,
                ),
            );
            c.cota(
                Uuid::from_u128(0xC0B3_0002),
                "cobertura.cota.profundidade",
                0,
                cota_linear_simples((x_max, y_min), (x_max, y_max), (x_max + recuo, y_min), true),
            );
        }
        if parametros.titulo {
            let id_tit = c.id(Uuid::from_u128(0xC0B3_0003), "cobertura.titulo", 0);
            c.texto_centrado(
                id_tit,
                ((x_min + x_max) * 0.5, y_min - 18.0 * escala),
                3.5 * escala,
                "PLANTA DE COBERTURA",
                0.0,
            );
        }
    }

    let cotas = c.fechar_cotas();
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: paredes.len(),
        aberturas: 0,
        moveis: 0,
        cotas,

        origens: Default::default(),
    }
}

/// Quatro cantos (mm) da face externa de uma parede, a partir da geometria já com as junções: a
/// face vai de `s_ini` a `s_fim` de cada lado (`f[1]` e `f[0]`). Cada canto que a junção fecha é
/// definido pela espessura da parede vizinha, não pela meia espessura desta. Ponta solta não se
/// estica: fica no início ou no fim da própria parede.
fn face_da_parede(g: &ParedeGeo) -> [P; 4] {
    [
        g.ponto(g.s_ini[1], g.f[1]),
        g.ponto(g.s_fim[1], g.f[1]),
        g.ponto(g.s_fim[0], g.f[0]),
        g.ponto(g.s_ini[0], g.f[0]),
    ]
}

/// Par mais próximo entre um retângulo (convexo) e o trecho `a`-`b` da divisa: a distância, o
/// ponto do retângulo (canto da face externa ou ponto da aresta) e o ponto da divisa (o pé da
/// perpendicular quando cai dentro do trecho; a ponta do trecho, se não cair).
fn mais_perto(quad: &[P; 4], a: P, b: P) -> (f64, P, P) {
    let mut melhor = (f64::INFINITY, quad[0], a);
    for &c in quad {
        let (d, t) = ponto_a_segmento(c, a, b);
        if d < melhor.0 {
            melhor = (d, c, soma(a, mul(sub(b, a), t)));
        }
    }
    for e in [a, b] {
        for i in 0..4 {
            let (r0, r1) = (quad[i], quad[(i + 1) % 4]);
            let (d, t) = ponto_a_segmento(e, r0, r1);
            if d < melhor.0 {
                melhor = (d, soma(r0, mul(sub(r1, r0), t)), e);
            }
        }
    }
    melhor
}

/// Cota alinhada entre `a` e `b`, com a linha de cota passando por `linha`.
fn cota_alinhada_simples(a: P, b: P, linha: P) -> Cota {
    Cota {
        tipo: TipoCota::Alinhada,
        ponto13: Vetor3D::novo(a.0, a.1, 0.0),
        ponto14: Vetor3D::novo(b.0, b.1, 0.0),
        ponto_definicao: Vetor3D::novo(linha.0, linha.1, 0.0),
        ..Cota::default()
    }
}

/// Gera a **Planta de Situação** (locação da edificação no lote): lê o contorno do terreno na
/// camada `AX-REF-TERRENO` dos desenhos do projeto (se houver), hachura a projeção da edificação,
/// cota os lados do terreno, os recuos e as medidas do prédio, e desenha a seta de Norte.
///
/// Os recuos saem da face externa das paredes externas até cada divisa do terreno, medidos
/// perpendicularmente à divisa (também quando ela é inclinada). O terreno é o maior polígono
/// fechado da camada; sem ele não há recuos.
pub fn gerar_situacao(projeto: &Projeto, parametros: &ParametrosVista) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Situacao);
    let escala = parametros.escala_valida();

    // 1. Faces externas das paredes externas (base dos recuos e da projeção). A geometria vem de
    // `paredes_do_predio` (todos os níveis, já com as junções), em ordem de Id: o desempate dos
    // recuos depende dela. Só os avisos que mudam a medida desta folha chegam à vista: limite de
    // objetos, parede sem corpo, número que não é finito e junção aguda.
    let mut avisos_da_geometria = Vec::new();
    let mut geometria = paredes_do_predio(projeto, &parametros.limites, &mut avisos_da_geometria);
    geometria.sort_by_key(|g| g.id);
    c.avisos.extend(avisos_da_geometria.into_iter().filter(|a| {
        matches!(
            a.codigo,
            CodigoDeAviso::LimiteDeObjetos
                | CodigoDeAviso::ParedeSemCorpo
                | CodigoDeAviso::NumeroNaoFinito
                | CodigoDeAviso::JuncaoAguda
        )
    }));
    let faces: Vec<[P; 4]> = geometria
        .iter()
        .filter(|g| {
            projeto
                .paredes()
                .obter(g.id)
                .is_some_and(|p| parede_externa(projeto, p))
        })
        .map(face_da_parede)
        .collect();

    let mut ed_xmin = f64::INFINITY;
    let mut ed_xmax = f64::NEG_INFINITY;
    let mut ed_ymin = f64::INFINITY;
    let mut ed_ymax = f64::NEG_INFINITY;
    let mut marcar_ed = |p: P| {
        if p.0.is_finite() && p.1.is_finite() {
            ed_xmin = ed_xmin.min(p.0);
            ed_xmax = ed_xmax.max(p.0);
            ed_ymin = ed_ymin.min(p.1);
            ed_ymax = ed_ymax.max(p.1);
        }
    };
    for quad in &faces {
        for &p in quad {
            marcar_ed(p);
        }
    }
    for (_, cob) in projeto.coberturas().iter() {
        for &p in &cob.contorno {
            marcar_ed((p.x, p.y));
        }
    }

    // 2. Contorno do terreno na camada AX-REF-TERRENO (qualquer desenho do projeto).
    let mut ter_xmin = f64::INFINITY;
    let mut ter_xmax = f64::NEG_INFINITY;
    let mut ter_ymin = f64::INFINITY;
    let mut ter_ymax = f64::NEG_INFINITY;
    let mut tem_terreno = false;
    let mut idx_ter = 0u32;
    // O terreno para as cotas: o maior polígono fechado da camada.
    let mut terreno: Option<Vec<P>> = None;

    let mut desenhos: Vec<_> = projeto.desenhos().iter().collect();
    desenhos.sort_by_key(|(id, _)| *id);
    for (id_des, des) in desenhos {
        for ent in &des.documento.modelo {
            if !ent.comuns.camada.eq_ignore_ascii_case(CAMADA_REF_TERRENO) {
                continue;
            }
            match &ent.forma {
                Forma2D::Linha(l) => {
                    let a = (l.inicio.x, l.inicio.y);
                    let b = (l.fim.x, l.fim.y);
                    ter_xmin = ter_xmin.min(a.0).min(b.0);
                    ter_xmax = ter_xmax.max(a.0).max(b.0);
                    ter_ymin = ter_ymin.min(a.1).min(b.1);
                    ter_ymax = ter_ymax.max(a.1).max(b.1);
                    tem_terreno = true;
                    let id_e = c.id(id_des.uuid(), "situacao.terreno", idx_ter);
                    c.linha(id_e, camadas::PISO, a, b);
                    idx_ter += 1;
                }
                Forma2D::Polilinha(pl) if pl.vertices.len() >= 2 => {
                    let pts: Vec<P> = pl.vertices.iter().map(|v| (v.x, v.y)).collect();
                    for &(x, y) in &pts {
                        ter_xmin = ter_xmin.min(x);
                        ter_xmax = ter_xmax.max(x);
                        ter_ymin = ter_ymin.min(y);
                        ter_ymax = ter_ymax.max(y);
                    }
                    tem_terreno = true;
                    if pl.fechada && pts.len() >= 3 {
                        let maior = match &terreno {
                            Some(atual) => area_com_sinal(&pts).abs() > area_com_sinal(atual).abs(),
                            None => true,
                        };
                        if maior {
                            terreno = Some(pts.clone());
                        }
                    }
                    let id_e = c.id(id_des.uuid(), "situacao.terreno", idx_ter);
                    c.polilinha(id_e, camadas::PISO, &pts, pl.fechada);
                    idx_ter += 1;
                }
                _ => {}
            }
        }
    }

    // 3. Projeção da edificação (contorno + hachura diagonal), suas medidas e os recuos.
    if ed_xmin.is_finite() && ed_xmax.is_finite() && ed_ymin.is_finite() && ed_ymax.is_finite() {
        let proj = vec![
            (ed_xmin, ed_ymin),
            (ed_xmax, ed_ymin),
            (ed_xmax, ed_ymax),
            (ed_xmin, ed_ymax),
        ];
        let id_ed = c.id(Uuid::from_u128(0x5170_0001), "situacao.edificacao", 0);
        c.polilinha(id_ed, camadas::PAREDE, &proj, true);

        let id_h = c.id(Uuid::from_u128(0x5170_0002), "situacao.hachura", 0);
        c.hachura(
            id_h,
            camadas::HACHURA,
            &[proj],
            Padrao::Diagonal {
                angulo: 45.0,
                espacamento: 3.0 * escala,
            },
        );

        let id_lbl = c.id(Uuid::from_u128(0x5170_0003), "situacao.edificacao.texto", 0);
        c.texto_centrado(
            id_lbl,
            ((ed_xmin + ed_xmax) * 0.5, (ed_ymin + ed_ymax) * 0.5),
            2.5 * escala,
            "PROJEÇÃO DA EDIFICAÇÃO",
            0.0,
        );

        if parametros.cotas {
            // Medidas do prédio pelas faces externas.
            let xm = (ed_xmin + ed_xmax) * 0.5;
            let ym = (ed_ymin + ed_ymax) * 0.5;
            if ed_xmax - ed_xmin > TOL {
                c.cota(
                    Uuid::from_u128(0x5170_0014),
                    "situacao.predio.largura",
                    0,
                    cota_linear_simples(
                        (ed_xmin, ed_ymin),
                        (ed_xmax, ed_ymin),
                        (xm, ed_ymin - 4.0 * escala),
                        false,
                    ),
                );
            }
            if ed_ymax - ed_ymin > TOL {
                c.cota(
                    Uuid::from_u128(0x5170_0015),
                    "situacao.predio.profundidade",
                    0,
                    cota_linear_simples(
                        (ed_xmin, ed_ymin),
                        (ed_xmin, ed_ymax),
                        (ed_xmin - 4.0 * escala, ym),
                        true,
                    ),
                );
            }
        }
    }

    // Lados do terreno e recuos, com o terreno fechado.
    if let Some(pts) = terreno.as_ref().filter(|_| parametros.cotas) {
        let n = pts.len();
        // Lado de fora de cada divisa: a normal aponta para fora conforme o sentido do polígono.
        let sinal = if area_com_sinal(pts) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let d = sub(b, a);
            let comp = norma(d);
            if comp <= TOL {
                continue;
            }
            let meio = mul(soma(a, b), 0.5);
            let fora = (d.1 / comp * sinal, -d.0 / comp * sinal);

            // Medida do lado do terreno, cotada por fora do lote.
            let id_lado = Uuid::from_u128(0x5170_0016);
            c.cota(
                id_lado,
                "situacao.terreno.lado",
                i as u32,
                cota_alinhada_simples(a, b, soma(meio, mul(fora, 4.0 * escala))),
            );

            // Recuo: a menor distância perpendicular da face externa das paredes a esta divisa.
            let melhor = faces
                .iter()
                .map(|quad| mais_perto(quad, a, b))
                .min_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((dist_min, de, ate)) = melhor.filter(|m| m.0 > TOL) {
                let u = mul(sub(ate, de), 1.0 / dist_min);
                let perp = (-u.1, u.0);
                let meio_recuo = mul(soma(de, ate), 0.5);
                c.cota(
                    Uuid::from_u128(0x5170_0010),
                    "situacao.recuo",
                    i as u32,
                    cota_alinhada_simples(de, ate, soma(meio_recuo, mul(perp, 4.0 * escala))),
                );
            }
        }
    }

    // Seta de Norte e título.
    let (bx_min, bx_max, by_min, by_max) = if tem_terreno {
        (ter_xmin, ter_xmax, ter_ymin, ter_ymax)
    } else {
        (ed_xmin, ed_xmax, ed_ymin, ed_ymax)
    };
    if bx_min.is_finite() && bx_max.is_finite() && by_min.is_finite() && by_max.is_finite() {
        let nx = bx_max + 12.0 * escala;
        let ny = by_max - 8.0 * escala;
        let r = 4.0 * escala;
        let id_n1 = c.id(Uuid::from_u128(0x5170_0020), "situacao.norte.haste", 0);
        c.linha(id_n1, camadas::EIXO, (nx, ny - r), (nx, ny + r));
        let id_n2 = c.id(Uuid::from_u128(0x5170_0021), "situacao.norte.seta", 0);
        c.polilinha(
            id_n2,
            camadas::PAREDE,
            &[(nx, ny + r), (nx - r * 0.4, ny), (nx + r * 0.4, ny)],
            true,
        );
        let id_nt = c.id(Uuid::from_u128(0x5170_0022), "situacao.norte.texto", 0);
        c.texto_centrado(id_nt, (nx, ny + r + 3.0 * escala), 2.8 * escala, "N", 0.0);

        if parametros.titulo {
            let id_tit = c.id(Uuid::from_u128(0x5170_0023), "situacao.titulo", 0);
            c.texto_centrado(
                id_tit,
                ((bx_min + bx_max) * 0.5, by_min - 12.0 * escala),
                3.5 * escala,
                "PLANTA DE SITUAÇÃO",
                0.0,
            );
        }
    }

    let cotas = c.fechar_cotas();
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: projeto.paredes().len(),
        aberturas: 0,
        moveis: 0,
        cotas,

        origens: Default::default(),
    }
}

#[cfg(test)]
mod testes_do_beiral {
    use super::*;

    /// R8: canto agudo (triângulo de 11° no vértice (0, 0)). A bissetriz do beiral iria a dezenas de
    /// vezes o beiral do canto; o contorno afastado tem de cortar a ponta, e nenhum vértice do beiral
    /// pode ficar a mais de 4 x `d` do vértice de onde saiu.
    #[test]
    fn r8_contorno_afastado_corta_a_ponta_do_canto_agudo() {
        let contorno: [P; 3] = [(0.0, 0.0), (10_000.0, 0.0), (10_000.0, 300.0)];
        let d = 600.0;
        let beiral = contorno_deslocado(&contorno, d);
        for q in &beiral {
            let mais_perto = contorno
                .iter()
                .map(|v| dist(*v, *q))
                .fold(f64::INFINITY, f64::min);
            assert!(
                mais_perto <= 4.0 * d + 1e-6,
                "vértice do beiral {q:?} a {mais_perto} mm do canto (limite 4 x {d} = {})",
                4.0 * d
            );
        }
    }
}

#[cfg(test)]
mod testes_do_ponto_interno {
    use super::*;

    fn contorno(pts: &[(f64, f64)]) -> Vec<PontoPlanta> {
        pts.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
    }

    /// Folga do ponto: a distância à aresta mais próxima, em mm.
    fn folga(p: P, pts: &[PontoPlanta]) -> f64 {
        let n = pts.len();
        (0..n)
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                ponto_a_segmento(p, (a.x, a.y), (b.x, b.y)).0
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// MEN-3: num L, o centro de área cai dentro, mas com folga de 808 mm, menos que a altura do
    /// texto (1000 mm). Hoje o rótulo fica ali, colado na parede. Com a folga mínima, a varredura
    /// acha um ponto de folga maior (no braço de 3 m, a 1453 mm da parede).
    #[test]
    fn l_com_centro_colado_na_parede_pega_o_ponto_de_maior_folga() {
        let pts = contorno(&[
            (0.0, 0.0),
            (10000.0, 0.0),
            (10000.0, 3000.0),
            (3000.0, 3000.0),
            (3000.0, 6000.0),
            (0.0, 6000.0),
        ]);
        let c =
            super::super::planta::centroide(&pts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
        assert!(
            modelo::ponto_no_poligono(PontoPlanta::novo(c.0, c.1), &pts) && folga(c, &pts) < 1000.0,
            "pré-condição: o centro tem de cair dentro, com folga menor que o texto"
        );
        let p = ponto_interno(&pts, 1000.0);
        assert!(
            modelo::ponto_no_poligono(PontoPlanta::novo(p.0, p.1), &pts),
            "fora do L: {p:?}"
        );
        assert!(
            folga(p, &pts) >= 1000.0,
            "folga {} do rótulo em {p:?}, menor que o texto de 1000 mm",
            folga(p, &pts)
        );
    }

    /// MEN-3: corredor retangular de 100 mm. O centro tem folga de 50 mm, menor que o texto, e
    /// continua sendo o ponto (nenhuma linha da varredura tem folga maior).
    #[test]
    fn corredor_retangular_de_100_mm_fica_no_centro() {
        let pts = contorno(&[(0.0, 0.0), (10000.0, 0.0), (10000.0, 100.0), (0.0, 100.0)]);
        let p = ponto_interno(&pts, 175.0);
        assert!(
            (p.0 - 5000.0).abs() < 1e-9 && (p.1 - 50.0).abs() < 1e-9,
            "{p:?}"
        );
    }

    /// Gira um ponto `graus` em torno da origem, no sentido anti-horário.
    fn girar(p: P, graus: f64) -> P {
        let (seno, cosseno) = graus.to_radians().sin_cos();
        (p.0 * cosseno - p.1 * seno, p.0 * seno + p.1 * cosseno)
    }

    fn girado(pts: &[P], graus: f64) -> Vec<PontoPlanta> {
        pts.iter()
            .map(|&p| {
                let q = girar(p, graus);
                PontoPlanta::novo(q.0, q.1)
            })
            .collect()
    }

    /// IMP-A: corredor de 300 x 8000 girado 30°. Num corredor, todas as retas da varredura têm a
    /// mesma folga do centro (150 mm), e o ruído de arredondamento escolhia uma perto da ponta. A
    /// folga mínima (175 mm) faz a varredura correr, como no caso real.
    #[test]
    fn corredor_de_300_girado_30_graus_fica_no_centro() {
        let pts = girado(
            &[(0.0, 0.0), (8000.0, 0.0), (8000.0, 300.0), (0.0, 300.0)],
            30.0,
        );
        let p = ponto_interno(&pts, 175.0);
        let (cx, cy) = girar((4000.0, 150.0), 30.0);
        assert!(
            (p.0 - cx).hypot(p.1 - cy) < 1.0,
            "{p:?} a mais de 1 mm do centro ({cx:.3}, {cy:.3})"
        );
    }

    /// IMP-A: corredor vertical de 1200 x 9000 que afunila 5 mm de cada lado (1190 no topo). O
    /// centro de área tem folga de cerca de 597 mm. A reta da varredura perto da base tem 599,96 mm,
    /// 2,5 mm a mais, e vencia só pelo ruído. Com folga mínima de 1000 mm, a varredura corre.
    #[test]
    fn corredor_vertical_afunilado_fica_no_centro() {
        let pts = contorno(&[(0.0, 0.0), (1200.0, 0.0), (1195.0, 9000.0), (5.0, 9000.0)]);
        let p = ponto_interno(&pts, 1000.0);
        // Centro de área do trapézio: a base de 1200 e o topo de 1190, altura 9000.
        let cy = 9000.0 * (1200.0 + 2.0 * 1190.0) / (3.0 * (1200.0 + 1190.0));
        assert!(
            (p.0 - 600.0).hypot(p.1 - cy) < 1.0,
            "{p:?} a mais de 1 mm do centro (600, {cy:.3})"
        );
    }

    /// IMP-A: o L do MEN-3 girado. O rótulo continua dentro, nos ângulos testados.
    #[test]
    fn l_girado_continua_dentro() {
        let base = [
            (0.0, 0.0),
            (10000.0, 0.0),
            (10000.0, 3000.0),
            (3000.0, 3000.0),
            (3000.0, 6000.0),
            (0.0, 6000.0),
        ];
        for graus in [30.0, 75.0, 140.0] {
            let pts = girado(&base, graus);
            let p = ponto_interno(&pts, 1000.0);
            assert!(
                modelo::ponto_no_poligono(PontoPlanta::novo(p.0, p.1), &pts),
                "L girado {graus}°: ponto {p:?} fora"
            );
        }
    }
}
