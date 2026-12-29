//! As vistas verticais: elevação de parede, corte simples e detalhe de móvel.
//!
//! Em todas, o eixo horizontal do desenho é `h` (mm) e o vertical é a altura `z` (mm, a partir do
//! piso do nível: a elevação do nível não entra). O observador de uma vista vertical olha na
//! direção de `d` e tem à direita o sentido `+h`.
//!
//! - **Elevação de parede**: a parede de frente (contorno fino, sem hachura: não é cortada),
//!   as aberturas (porta com o triângulo de giro, janela com a moldura) e os móveis encostados
//!   nela (`Movel::encostado_em`), com as frentes (porta e frente de gaveta) quando o observador
//!   está do lado da frente. A origem de `h` fica no eixo; as bordas da parede são as da face
//!   vista (`bordas_da_elevacao`), que as junções movem (D9).
//! - **Corte simples**: o plano vertical que passa pelos dois pontos dados na planta. Só aparece
//!   o que o plano **corta**: paredes (contorno grosso e hachura, com a soleira e a verga onde
//!   o plano passa por uma abertura), móveis (contorno, sem hachura), o piso e a laje (o
//!   pé-direito). O que está além do plano não é desenhado.
//! - **Detalhe de móvel**: três vistas do móvel no 1º diedro (NBR 10067): frontal, superior (abaixo
//!   da frontal) e lateral esquerda (à direita da frontal), cada uma com o contorno de cada
//!   chapa. As vistas são no sistema do móvel (sem a posição dele no ambiente).

use std::collections::HashSet;

use modelo::{
    Ambiente, Forro, Id, IdQualquer, LadoPorta, Laje, Movel, Nivel, Papel, Parede, PontoPlanta,
    Projeto, TipoAbertura,
};

use super::avaliador::cota_do_ambiente;
use super::construtor::{Construtor, camadas};
use super::geo::{
    P, Poligono, TOL, contorno_da_uniao, dist, dot, intervalos_no_poligono, mul, sub,
};
use super::ids::TipoDeVista;
use super::movel::{caixa_do_movel, cantos_da_chapa};
use super::parede::{
    ParedeGeo, Vao, intervalos_dos_vaos, paredes_do_nivel, paredes_do_predio, pecas_da_parede,
    vaos_por_parede,
};
use super::planta::{
    movel_na_planta, nivel_de_planta_da_parede, nivel_mais_baixo, padrao_da_parede,
    resolver_escopo, vista_vazia,
};
use super::{CodigoDeAviso, Escopo, ParametrosVista, Vista};

/// Para onde o observador olha, em relação à linha que define a vista (o eixo da parede, ou o
/// segmento do corte, do primeiro ponto ao segundo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Olhar {
    /// O observador olha para a esquerda da linha (o lado `+n`): vê a linha crescer para a direita
    /// (`h` = distância ao longo da linha).
    ParaEsquerda,
    /// O observador olha para a direita da linha (o lado `-n`): a linha cresce para a esquerda no
    /// desenho (`h` = comprimento menos a distância).
    ParaDireita,
}

impl Olhar {
    /// `h` de um ponto a `s` mm do início de uma linha de comprimento `c`.
    pub(crate) fn h(self, s: f64, c: f64) -> f64 {
        match self {
            Olhar::ParaEsquerda => s,
            Olhar::ParaDireita => c - s,
        }
    }

    /// A direção em que o observador olha, dada a normal à esquerda `n` da linha.
    fn direcao(self, n: P) -> P {
        match self {
            Olhar::ParaEsquerda => n,
            Olhar::ParaDireita => mul(n, -1.0),
        }
    }
}

pub(super) fn texto_do_titulo(
    c: &mut Construtor<'_>,
    base: modelo::Uuid,
    x: f64,
    y: f64,
    titulo: &str,
) {
    if !c.p.titulo {
        return;
    }
    let altura = 3.5 * c.p.escala_valida();
    let id = c.id(base, "titulo", 0);
    c.texto(id, (x, y), altura, titulo, 0.0, (1, 0));
    let id = c.id(base, "escala", 0);
    let escala = format!("ESC. 1:{}", formatar_escala(c.p.escala_valida()));
    c.texto(
        id,
        (x, y - 1.6 * altura),
        2.5 * c.p.escala_valida(),
        &escala,
        0.0,
        (1, 0),
    );
}

fn formatar_escala(e: f64) -> String {
    if (e - e.round()).abs() < 1e-9 {
        format!("{}", e.round() as i64)
    } else {
        format!("{e:.1}")
    }
}

pub(super) fn retangulo(x0: f64, z0: f64, x1: f64, z1: f64) -> [P; 4] {
    [(x0, z0), (x1, z0), (x1, z1), (x0, z1)]
}

/// A face da parede que o observador vê: a 0 para `ParaEsquerda` (ele está do lado `-n`) e a 1 para
/// `ParaDireita` (do lado `+n`). É a face usada nas bordas e nas cotas da elevação.
pub(crate) fn face_vista(olhar: Olhar) -> u8 {
    match olhar {
        Olhar::ParaEsquerda => 0,
        Olhar::ParaDireita => 1,
    }
}

/// As bordas `(x0, x1)`, em `h`, da face vista da parede na elevação. A origem de `h` fica no eixo,
/// então só as bordas andam com as junções (D9). Se a face some (as vizinhas a engolem), volta ao
/// eixo inteiro, `0` a `comprimento`.
pub(crate) fn bordas_da_elevacao(g: &ParedeGeo, olhar: Olhar) -> (f64, f64) {
    let k = usize::from(face_vista(olhar));
    let a = olhar.h(g.s_ini[k], g.comprimento);
    let b = olhar.h(g.s_fim[k], g.comprimento);
    let (x0, x1) = (a.min(b), a.max(b));
    if x1 - x0 <= TOL {
        (0.0, g.comprimento)
    } else {
        (x0, x1)
    }
}

// ---------------------------------------------------------------------------------------
// Elevação de parede
// ---------------------------------------------------------------------------------------

/// Gera a elevação de uma parede: ela vista de frente, do lado indicado por `olhar`, com as
/// aberturas dela e os móveis encostados nela.
pub fn gerar_elevacao(
    projeto: &Projeto,
    parede: Id<Parede>,
    olhar: Olhar,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Elevacao);
    let Some(p) = projeto.obter(parede) else {
        c.aviso(
            CodigoDeAviso::ObjetoInexistente,
            Some(IdQualquer::de(parede)),
            "A parede pedida não existe no projeto.",
        );
        return vista_vazia(c);
    };
    let nivel = nivel_de_planta_da_parede(projeto, p);
    // A origem de `h` fica no eixo; as junções só movem as bordas da face vista (D9).
    let paredes = paredes_do_nivel(
        projeto,
        nivel,
        Some(&[p.ambiente]),
        &parametros.limites,
        &mut c.avisos,
    );
    let Some(g) = paredes.iter().find(|g| g.id == parede) else {
        // Parede sem corpo (o aviso já foi dado) ou cortada pelo teto.
        if !c
            .avisos
            .iter()
            .any(|a| a.objeto == Some(IdQualquer::de(parede)))
        {
            c.aviso(
                CodigoDeAviso::LimiteDeObjetos,
                Some(IdQualquer::de(parede)),
                "A parede ficou de fora pelo teto de paredes do nível.",
            );
        }
        return vista_vazia(c);
    };
    let l = g.comprimento;
    let h = |s: f64| olhar.h(s, l);
    // As bordas da face vista (com as junções); sem junção, `0` a `l`.
    let (x0, x1) = bordas_da_elevacao(g, olhar);
    let base = parede.uuid();
    let ref_ = vec![g];
    let vaos = vaos_por_parede(projeto, &ref_, &mut c.avisos);
    let lista = vaos.get(&parede).cloned().unwrap_or_default();

    // Parede: contorno fino (é a face, não o corte).
    let id = c.id(base, "face", 0);
    c.polilinha(id, camadas::PAREDE, &retangulo(x0, 0.0, x1, g.altura), true);
    // Piso e laje.
    let pe = projeto.obter(p.ambiente).map_or(g.altura, |a| a.pe_direito);
    let folga = 6.0 * parametros.escala_valida();
    let id = c.id(base, "piso", 0);
    c.linha(id, camadas::PISO, (x0 - folga, 0.0), (x1 + folga, 0.0));
    if pe.is_finite() && pe > TOL {
        let id = c.id(base, "laje", 0);
        c.linha(id, camadas::LAJE, (x0 - folga, pe), (x1 + folga, pe));
    }
    // Aberturas.
    for v in &lista {
        let (x0, x1) = {
            let (a, b) = (h(v.s0), h(v.s1));
            (a.min(b), a.max(b))
        };
        let (z0, z1) = (v.base, v.topo.max(v.base));
        let ab = v.abertura;
        if z1 - z0 <= TOL {
            continue;
        }
        let ident = c.id(v.id.uuid(), "vao", 0);
        c.polilinha(ident, camadas::ABERTURA, &retangulo(x0, z0, x1, z1), true);
        match ab.tipo {
            TipoAbertura::Janela => {
                let r = 50.0f64.min((x1 - x0) / 4.0).min((z1 - z0) / 4.0);
                let ident = c.id(v.id.uuid(), "moldura", 0);
                c.polilinha(
                    ident,
                    camadas::ABERTURA,
                    &retangulo(x0 + r, z0 + r, x1 - r, z1 - r),
                    true,
                );
            }
            TipoAbertura::Porta => {
                // Dobradiça pelo mesmo critério da planta; o triângulo de giro converge nela.
                let (dobradica, _) = ab.sentido.map_or((LadoPorta::Esquerda, true), |s| {
                    (s.dobradica, s.abre_para_referencia)
                });
                let no_fim = (dobradica == LadoPorta::Esquerda) == g.referencia_positiva();
                let s_h = if no_fim { v.s1 } else { v.s0 };
                let (xh, xl) = (h(s_h), h(if no_fim { v.s0 } else { v.s1 }));
                let zm = (z0 + z1) / 2.0;
                for (k, zc) in [z0, z1].into_iter().enumerate() {
                    let ident = c.id(v.id.uuid(), "giro", k as u32);
                    c.linha(ident, camadas::GIRO, (xl, zc), (xh, zm));
                }
            }
            TipoAbertura::Vao => {}
        }
    }
    // Móveis encostados.
    let direcao = olhar.direcao(g.n);
    let mut n_moveis = 0usize;
    let mut mostrados: Vec<Id<Movel>> = Vec::new();
    for (id, m) in projeto.moveis().iter() {
        if m.encostado_em != Some(parede) {
            continue;
        }
        if n_moveis >= parametros.limites.max_moveis {
            c.aviso(
                CodigoDeAviso::LimiteDeObjetos,
                None,
                "Móveis demais encostados na parede; o resto ficou de fora.",
            );
            break;
        }
        let Some((x0, z0, x1, z1, visivel)) =
            movel_na_elevacao(&mut c, projeto, id, m, g, olhar, direcao)
        else {
            continue;
        };
        n_moveis += 1;
        mostrados.push(id);
        let ident = c.id(id.uuid(), "contorno", 0);
        c.polilinha(ident, camadas::MOVEL, &retangulo(x0, z0, x1, z1), true);
        if visivel {
            frentes_na_elevacao(&mut c, projeto, id, m, g, olhar);
        }
        if parametros.nomes_dos_moveis && !m.nome.is_empty() {
            let ident = c.id(id.uuid(), "nome", 0);
            let alt = 2.0 * parametros.escala_valida();
            c.texto_centrado(ident, ((x0 + x1) / 2.0, z1 + alt), alt, &m.nome, 0.0);
        }
    }
    // Pontos de instalação na parede.
    // As etiquetas dos pontos saem depois das cotas, para desviar delas (D7).
    let mut etiquetas_dos_pontos = Vec::new();
    super::pontos::desenhar_pontos_na_elevacao(
        &mut c,
        projeto,
        g,
        olhar,
        &mut etiquetas_dos_pontos,
    );
    texto_do_titulo(
        &mut c,
        base,
        (x0 + x1) / 2.0,
        -24.0 * parametros.escala_valida(),
        "ELEVAÇÃO",
    );
    let cotas = super::cotagem::cotas_da_elevacao(&mut c, projeto, g, &lista, olhar, &mostrados);
    super::rotulos::escrever_etiquetas(&mut c, &etiquetas_dos_pontos);
    Vista {
        origens: Default::default(),
        documento: c.doc,
        avisos: c.avisos,
        paredes: 1,
        aberturas: lista.len(),
        moveis: n_moveis,
        cotas,
    }
}

/// `(h mínimo, z mínimo, h máximo, z máximo, frente visível)` do móvel na elevação da parede, ou
/// `None` se ele não entra (sem corpo, ou do outro lado da parede para quem olha).
fn movel_na_elevacao(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Movel>,
    m: &Movel,
    g: &ParedeGeo,
    olhar: Olhar,
    direcao: P,
) -> Option<(f64, f64, f64, f64, bool)> {
    // Reaproveita as conferências da planta (números, chapas); o contorno em si não é usado.
    movel_na_planta(c, projeto, id, m)?;
    let caixa = caixa_do_movel(projeto, id)?;
    let mut h = (f64::INFINITY, f64::NEG_INFINITY);
    let mut z = (f64::INFINITY, f64::NEG_INFINITY);
    let mut centro = (0.0, 0.0);
    for k in 0..8 {
        let q = m
            .posicao
            .aplicar(caixa.canto([k & 1 != 0, k & 2 != 0, k & 4 != 0]));
        let s = dot(sub((q[0], q[1]), g.inicio), g.u);
        let hh = olhar.h(s, g.comprimento);
        h = (h.0.min(hh), h.1.max(hh));
        z = (z.0.min(q[2]), z.1.max(q[2]));
        centro = (centro.0 + q[0] / 8.0, centro.1 + q[1] / 8.0);
    }
    // O móvel do outro lado da parede (o centro dele está além do eixo, no sentido em que o
    // observador olha) fica atrás da parede para quem olha: não se desenha.
    if dot(sub(centro, g.inicio), direcao) > TOL {
        return None;
    }
    // A frente fica do lado do observador se ela aponta contra a direção do olhar.
    let frente = super::movel::frente_na_planta(&m.posicao);
    let visivel = dot(frente, direcao) < -1e-9;
    Some((h.0, z.0, h.1, z.1, visivel))
}

pub(super) fn e_frente(p: &Papel) -> bool {
    matches!(
        p,
        Papel::Porta | Papel::PortaCorrer | Papel::FrenteGaveta | Papel::FrenteFixa | Papel::Regua
    )
}

/// As frentes (porta, folha de correr, frente de gaveta e frente fixa) do móvel na elevação, em
/// contorno fino. As folhas de correr se sobrepõem de verdade; cada uma é desenhada com a sua
/// largura (decisão: sem tratar a sobreposição à parte).
fn frentes_na_elevacao(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Movel>,
    m: &Movel,
    g: &ParedeGeo,
    olhar: Olhar,
) {
    for (idc, ch) in projeto.chapas_do_movel(id) {
        if !e_frente(&ch.papel) {
            continue;
        }
        let mut h = (f64::INFINITY, f64::NEG_INFINITY);
        let mut z = (f64::INFINITY, f64::NEG_INFINITY);
        for canto in cantos_da_chapa(ch) {
            let q = m.posicao.aplicar(canto);
            let hh = olhar.h(dot(sub((q[0], q[1]), g.inicio), g.u), g.comprimento);
            h = (h.0.min(hh), h.1.max(hh));
            z = (z.0.min(q[2]), z.1.max(q[2]));
        }
        if !(h.0.is_finite() && z.0.is_finite()) {
            continue;
        }
        let ident = c.id(idc.uuid(), "frente", 0);
        c.polilinha(ident, camadas::CHAPA, &retangulo(h.0, z.0, h.1, z.1), true);
    }
}

// ---------------------------------------------------------------------------------------
// Corte simples
// ---------------------------------------------------------------------------------------

/// O vão da abertura no plano da parede, em planta: o retângulo do trecho `[s0, s1]` ao longo da
/// parede, entre as faces. É onde o plano de corte pode cortar a abertura.
fn poligono_do_vao(g: &ParedeGeo, v: &Vao<'_>) -> Option<Poligono> {
    Poligono::novo(vec![
        g.ponto(v.s0, g.f[0]),
        g.ponto(v.s1, g.f[0]),
        g.ponto(v.s1, g.f[1]),
        g.ponto(v.s0, g.f[1]),
    ])
}

/// Gera o corte simples pelo plano vertical que passa por `de` e `ate` (na planta), no escopo
/// dado, olhando para o lado `olhar`. Plano de dois pontos iguais (ou que não são finitos) dá um
/// documento vazio com aviso.
/// O nível do corte: o nome, a cota do piso no desenho e a cota absoluta, com a marca "A DEFINIR" do
/// perfil para a cota e para o pé-direito.
fn nivel_no_corte(
    projeto: &Projeto,
    id: Id<Nivel>,
    n: &modelo::Nivel,
    piso_z: f64,
) -> super::cotagem::NivelNoCorte {
    super::cotagem::NivelNoCorte {
        id,
        nome: n.nome.clone(),
        piso_z,
        cota_absoluta: n.elevacao,
        a_definir_cota: projeto.campo_a_definir(&n.etiquetas, modelo::ETIQUETA_A_DEFINIR_COTA),
        a_definir_pe: projeto.campo_a_definir(&n.etiquetas, modelo::ETIQUETA_A_DEFINIR_PE_DIREITO),
    }
}

pub fn gerar_corte(
    projeto: &Projeto,
    escopo: Escopo,
    de: modelo::PontoPlanta,
    ate: modelo::PontoPlanta,
    olhar: Olhar,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Corte);
    let (a, b) = ((de.x, de.y), (ate.x, ate.y));
    let lim = modelo::COORDENADA_MAXIMA;
    if !(super::geo::finito(a) && super::geo::finito(b))
        || a.0.abs() > lim
        || a.1.abs() > lim
        || b.0.abs() > lim
        || b.1.abs() > lim
        || dist(a, b) <= TOL
    {
        c.aviso(
            CodigoDeAviso::NumeroNaoFinito,
            None,
            "O plano de corte precisa de dois pontos distintos, finitos e dentro de 1.000 km.",
        );
        return vista_vazia(c);
    }
    // O corte do prédio (formato 22) pega todos os níveis e todos os ambientes, cada um na sua cota.
    let predio = escopo == Escopo::Predio;
    let (nivel, ambientes): (Option<Id<Nivel>>, Vec<Id<Ambiente>>) = if predio {
        (None, projeto.ambientes().iter().map(|(id, _)| id).collect())
    } else {
        match resolver_escopo(projeto, escopo) {
            Ok(r) => r,
            Err(av) => {
                c.avisos.push(av);
                return vista_vazia(c);
            }
        }
    };
    let conjunto: HashSet<Id<Ambiente>> = ambientes.iter().copied().collect();
    let todas = if predio {
        paredes_do_predio(projeto, &parametros.limites, &mut c.avisos)
    } else {
        paredes_do_nivel(
            projeto,
            nivel,
            Some(&ambientes),
            &parametros.limites,
            &mut c.avisos,
        )
    };
    // As fatias de nó das paredes de outro ambiente vão para a desenhada de menor índice do nó.
    let desenhadas_donas =
        super::no_de_paredes::so_as_desenhadas(&todas, |g| conjunto.contains(&g.ambiente));
    let desenhadas: Vec<&ParedeGeo> = desenhadas_donas.iter().collect();
    let vaos = vaos_por_parede(projeto, &desenhadas, &mut c.avisos);
    let comp = dist(a, b);
    // Arredonda a 1e-6 mm: tira o ruído de `t * comp` sem mexer na geometria (e dá números exatos).
    let h = |t: f64| (olhar.h(t * comp, comp) * 1e6).round() / 1e6;

    // As partes cortadas das paredes: um retângulo (h, z) por peça cortada, por soleira e por
    // verga. `fonte` diz de que parede veio (para a camada e o `Id`).
    struct Corte {
        poligono: Poligono,
        parede: usize,
        papel: String,
    }
    let mut cortes: Vec<Corte> = Vec::new();
    for (i, g) in desenhadas.iter().enumerate() {
        let lista = vaos.get(&g.id).map(Vec::as_slice).unwrap_or(&[]);
        let intervalos = intervalos_dos_vaos(lista);
        for (k, pts) in pecas_da_parede(g, &intervalos).into_iter().enumerate() {
            let Some(pol) = Poligono::novo(pts) else {
                continue;
            };
            for (t0, t1) in intervalos_no_poligono(a, b, &pol) {
                let (x0, x1) = (h(t0).min(h(t1)), h(t0).max(h(t1)));
                if let Some(r) =
                    Poligono::novo(retangulo(x0, g.cota_base, x1, g.cota_base + g.altura).to_vec())
                {
                    cortes.push(Corte {
                        poligono: r,
                        parede: i,
                        papel: format!("peca{k}"),
                    });
                }
            }
        }
        for v in lista {
            // O vão atravessado pelo plano deixa a soleira (do piso à base) e a verga (do topo ao
            // alto da parede).
            let Some(slot) = poligono_do_vao(g, v) else {
                continue;
            };
            for (t0, t1) in intervalos_no_poligono(a, b, &slot) {
                let (x0, x1) = (h(t0).min(h(t1)), h(t0).max(h(t1)));
                for (nome, z0, z1) in [
                    ("soleira", g.cota_base, g.cota_base + v.base),
                    ("verga", g.cota_base + v.topo, g.cota_base + g.altura),
                ] {
                    if z1 - z0 > TOL
                        && let Some(r) = Poligono::novo(retangulo(x0, z0, x1, z1).to_vec())
                    {
                        cortes.push(Corte {
                            poligono: r,
                            parede: i,
                            papel: format!("{nome}.{}", v.id.uuid()),
                        });
                    }
                }
            }
        }
    }
    let polis: Vec<Poligono> = cortes.iter().map(|x| x.poligono.clone()).collect();
    let mut trabalho = parametros.limites.max_trabalho;
    let (pedacos, completo) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    if !completo {
        c.aviso(
            CodigoDeAviso::LimiteDeTrabalho,
            None,
            "O contorno do corte passou do teto de trabalho: parte dele saiu sem o corte das \
             junções.",
        );
    }
    for pd in &pedacos {
        let corte = &cortes[pd.poligono];
        let g = desenhadas[corte.parede];
        let camada = match g.fase {
            modelo::Fase::Existente => camadas::PAREDE,
            modelo::Fase::Demolir => camadas::PAREDE_DEMOLIR,
            modelo::Fase::Construir => camadas::PAREDE_CONSTRUIR,
        };
        let id = c.id(
            g.id.uuid(),
            &format!("corte.{}.{}", corte.papel, pd.aresta),
            u32::try_from(pd.parte).unwrap_or(u32::MAX),
        );
        c.linha(id, camada, pd.a, pd.b);
    }
    for (i, g) in desenhadas.iter().enumerate() {
        let Some(padrao) = padrao_da_parede(parametros, g.fase) else {
            continue;
        };
        let contornos: Vec<Vec<P>> = cortes
            .iter()
            .filter(|x| x.parede == i)
            .map(|x| x.poligono.pts.clone())
            .collect();
        let id = c.id(g.id.uuid(), "corte.hachura", 0);
        c.hachura(id, camadas::HACHURA, &contornos, padrao);
    }
    // Móveis cortados, em contorno.
    let mut n_moveis = 0usize;
    for (id, m) in projeto.moveis().iter() {
        if !conjunto.contains(&m.ambiente) {
            continue;
        }
        if n_moveis >= parametros.limites.max_moveis {
            c.aviso(
                CodigoDeAviso::LimiteDeObjetos,
                None,
                "Móveis demais no corte; o resto ficou de fora.",
            );
            break;
        }
        // Os avisos de móvel ruim só valem para quem o plano corta.
        let n_avisos = c.avisos.len();
        let Some((cantos, _, z)) = movel_na_planta(&mut c, projeto, id, m) else {
            continue;
        };
        // No prédio, o móvel sobe com a cota do piso do nível do ambiente dele.
        let z = if predio {
            let dz = cota_do_ambiente(projeto, m.ambiente);
            (z.0 + dz, z.1 + dz)
        } else {
            z
        };
        let Some(pol) = Poligono::novo(cantos.to_vec()) else {
            c.avisos.truncate(n_avisos);
            continue;
        };
        let intervalos = intervalos_no_poligono(a, b, &pol);
        if intervalos.is_empty() {
            c.avisos.truncate(n_avisos);
            continue;
        }
        n_moveis += 1;
        for (k, (t0, t1)) in intervalos.into_iter().enumerate() {
            let (x0, x1) = (h(t0).min(h(t1)), h(t0).max(h(t1)));
            let ident = c.id(id.uuid(), "corte", k as u32);
            c.polilinha(ident, camadas::MOVEL, &retangulo(x0, z.0, x1, z.1), true);
        }
    }
    // Piso e laje ao longo do plano.
    let base = modelo::Uuid::from_u128(u128::from(a.0.to_bits()) << 64 | u128::from(b.1.to_bits()));
    let folga = 6.0 * parametros.escala_valida();
    let pe = ambientes
        .iter()
        .filter_map(|&x| projeto.obter(x))
        .map(|x| x.pe_direito)
        .filter(|v| v.is_finite())
        .fold(0.0f64, f64::max);
    // Sem o prédio: um piso no zero e a laje no pé-direito do escopo. No prédio: um par piso e
    // laje por nível, na cota dele (formato 22).
    let pisos: Vec<(f64, f64)> = if predio && !projeto.niveis().is_empty() {
        projeto
            .niveis()
            .iter()
            .map(|(_, n)| (n.elevacao, n.pe_direito))
            .filter(|(e, p)| e.is_finite() && p.is_finite())
            .collect()
    } else {
        vec![(0.0, pe)]
    };
    for (i, (cota, altura)) in pisos.into_iter().enumerate() {
        let k = u32::try_from(i).unwrap_or(u32::MAX);
        let id = c.id(base, "piso", k);
        c.linha(id, camadas::PISO, (-folga, cota), (comp + folga, cota));
        if altura > TOL {
            let id = c.id(base, "laje", k);
            c.linha(
                id,
                camadas::LAJE,
                (-folga, cota + altura),
                (comp + folga, cota + altura),
            );
        }
    }
    texto_do_titulo(
        &mut c,
        base,
        comp / 2.0,
        -24.0 * parametros.escala_valida(),
        "CORTE A-A",
    );
    // As larguras das paredes cortadas: a parede INTEIRA (sem os vãos, `pecas_da_parede(g, &[])`)
    // cortada pelo plano, em `h`. Assim a parede cortada por uma janela, porta ou vão conta inteira;
    // os vãos ficam de fora desta conta. O desenho do corte não muda. Cada andar (`cota_base` da
    // parede) forma uma cadeia própria, da cota maior para a menor: paredes de andares diferentes
    // não formam um vão que nenhum cômodo mede.
    let mut andares: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    for g in &desenhadas {
        let mut trechos: Vec<(f64, f64)> = Vec::new();
        for pts in pecas_da_parede(g, &[]) {
            let Some(pol) = Poligono::novo(pts) else {
                continue;
            };
            for (t0, t1) in intervalos_no_poligono(a, b, &pol) {
                trechos.push((h(t0).min(h(t1)), h(t0).max(h(t1))));
            }
        }
        match andares
            .iter_mut()
            .find(|(cota, _)| (cota - g.cota_base).abs() <= TOL)
        {
            Some((_, v)) => v.extend(trechos),
            None => andares.push((g.cota_base, trechos)),
        }
    }
    andares.sort_by(|x, y| y.0.total_cmp(&x.0));
    // Cada andar, unido como antes. Uma cadeia com as mesmas pontas e a mesma quantidade de faixas
    // que uma já aceita não entra de novo (andares iguais saem uma vez); cadeia vazia não entra.
    let mut cadeias: Vec<Vec<(f64, f64)>> = Vec::new();
    for (_, mut faixas) in andares {
        faixas.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut pecas: Vec<(f64, f64)> = Vec::new();
        for f in faixas {
            match pecas.last_mut() {
                Some(u) if f.0 <= u.1 + TOL => u.1 = u.1.max(f.1),
                _ => pecas.push(f),
            }
        }
        if pecas.is_empty() {
            continue;
        }
        // Mesmas faixas: a mesma quantidade e, faixa a faixa, as duas pontas a até TOL.
        let repetida = cadeias.iter().any(|c| {
            c.len() == pecas.len()
                && c.iter()
                    .zip(&pecas)
                    .all(|(x, y)| (x.0 - y.0).abs() <= TOL && (x.1 - y.1).abs() <= TOL)
        });
        if !repetida {
            cadeias.push(pecas);
        }
    }
    // R4: sem nível (ambientes sem nível), as lajes, coberturas e escadas do corte são as do nível
    // mais baixo, como na planta de forro (PR 129). As paredes seguem o escopo.
    let nivel_da_obra = nivel.or_else(|| nivel_mais_baixo(projeto));
    let alcance = if predio {
        super::obra::AlcanceDoCorte::Predio
    } else {
        super::obra::AlcanceDoCorte::Nivel(nivel_da_obra)
    };
    let z_obra = super::obra::desenhar_obra_no_corte(
        &mut c,
        projeto,
        alcance,
        a,
        b,
        h,
        intervalos_no_poligono,
    );
    // O topo é o da parede mais alta na cota dela: a parede desenhada parte de `cota_base`, então o
    // topo é `cota_base + altura`. No prédio, conta também o topo de cada nível que entra.
    let mut topo = desenhadas
        .iter()
        .map(|g| g.cota_base + g.altura)
        .fold(pe.max(z_obra), f64::max);
    if predio {
        for (_, n) in projeto.niveis().iter() {
            if n.elevacao.is_finite() && n.pe_direito.is_finite() {
                topo = topo.max(n.elevacao + n.pe_direito);
            }
        }
    }
    // X4: o pé-direito do corte é "A DEFINIR" quando um dos ambientes cortados tem a marca do perfil.
    let pe_direito_a_definir = ambientes
        .iter()
        .filter_map(|&x| projeto.obter(x))
        .any(|x| projeto.campo_a_definir(&x.etiquetas, modelo::ETIQUETA_A_DEFINIR_PE_DIREITO));
    // Cotas de altura (item 2, formato 22): peitoril e verga das aberturas cortadas, ligadas a elas
    // pelo avaliador, e o símbolo com a cota absoluta do piso de cada nível, com o pé-direito.
    // (Feitas antes de `cotas_do_corte`, que fecha e conta todas as cotas do corte.)
    if parametros.cotas {
        let mut av = super::avaliador::Avaliador::novo(projeto, parametros);
        let projecao = super::avaliador::ProjecaoDaVista::Corte {
            de,
            ate,
            olhar,
            predio,
        };
        let mut aberturas_do_corte = Vec::new();
        for g in &desenhadas {
            for v in vaos.get(&g.id).map(Vec::as_slice).unwrap_or(&[]) {
                // R2 (revisão do PR 143): só a abertura que o plano atravessa ganha peitoril e verga.
                // O mesmo critério que deixa o vão no corte (`intervalos_no_poligono`).
                let atravessada = poligono_do_vao(g, v)
                    .is_some_and(|pol| !intervalos_no_poligono(a, b, &pol).is_empty());
                if !atravessada {
                    continue;
                }
                aberturas_do_corte.push(super::cotagem::AberturaNoCorte {
                    id: v.id,
                    piso_z: g.cota_base,
                    topo_z: g.cota_base + g.altura,
                    // S1: as mesmas marcas que a elevação usa (peitoril na soleira, altura na verga).
                    peitoril_a_definir: projeto.campo_a_definir(
                        &v.abertura.etiquetas,
                        modelo::ETIQUETA_A_DEFINIR_PEITORIL,
                    ),
                    verga_a_definir: projeto
                        .campo_a_definir(&v.abertura.etiquetas, modelo::ETIQUETA_A_DEFINIR_ALTURA),
                });
            }
        }
        // No prédio, cada nível pela sua cota absoluta; no corte de um nível, o piso dele é o zero.
        let niveis_do_corte: Vec<super::cotagem::NivelNoCorte> = if predio {
            projeto
                .niveis()
                .iter()
                .map(|(id, n)| nivel_no_corte(projeto, id, n, n.elevacao))
                .collect()
        } else {
            nivel_da_obra
                .and_then(|id| projeto.obter(id).map(|n| (id, n)))
                .map(|(id, n)| nivel_no_corte(projeto, id, n, 0.0))
                .into_iter()
                .collect()
        };
        // Forros, lajes e coberturas cortados pelo plano, do nível do corte (no prédio, de todos): as
        // cotas deles seguem o objeto. Um corte de nível não leva os de outro nível.
        let do_nivel = |n: Id<Nivel>| predio || nivel_da_obra == Some(n);
        let cortado = |contorno: &[PontoPlanta]| {
            let pts: Vec<P> = contorno.iter().map(|p| (p.x, p.y)).collect();
            Poligono::novo(pts).is_some_and(|pol| !intervalos_no_poligono(a, b, &pol).is_empty())
        };
        let forros: Vec<super::cotagem::NoNivel<Forro>> = projeto
            .forros()
            .iter()
            .filter_map(|(id, f)| {
                let comodo = projeto.obter(f.comodo)?;
                let contorno = f.contorno.as_deref().unwrap_or(&comodo.contorno);
                (do_nivel(comodo.nivel) && cortado(contorno)).then_some(super::cotagem::NoNivel {
                    id,
                    nivel: comodo.nivel,
                })
            })
            .collect();
        let lajes: Vec<super::cotagem::NoNivel<Laje>> = projeto
            .lajes()
            .iter()
            .filter_map(|(id, laje)| {
                (do_nivel(laje.nivel) && cortado(&laje.contorno)).then_some(
                    super::cotagem::NoNivel {
                        id,
                        nivel: laje.nivel,
                    },
                )
            })
            .collect();
        let coberturas: Vec<super::cotagem::CoberturaNoCorte> = projeto
            .coberturas()
            .iter()
            .filter_map(|(id, cob)| {
                (do_nivel(cob.nivel) && cortado(&cob.contorno)).then_some(
                    super::cotagem::CoberturaNoCorte {
                        id,
                        nivel: cob.nivel,
                        a_definir: !cob.aguas_a_definir().is_empty(),
                    },
                )
            })
            .collect();
        super::cotagem::cotas_de_altura_do_corte(
            &mut c,
            base,
            &mut av,
            &projecao,
            comp,
            &super::cotagem::AlturasDoCorte {
                aberturas: aberturas_do_corte,
                niveis: niveis_do_corte,
                forros,
                lajes,
                coberturas,
                pe_direito_total: (!predio).then_some((topo, pe_direito_a_definir)),
            },
        );
    }
    let cotas = super::cotagem::cotas_do_corte(&mut c, base, topo, &cadeias);
    Vista {
        origens: Default::default(),
        documento: c.doc,
        avisos: c.avisos,
        paredes: desenhadas.len(),
        aberturas: vaos.values().map(Vec::len).sum(),
        moveis: n_moveis,
        cotas,
    }
}

// ---------------------------------------------------------------------------------------
// Detalhe de móvel
// ---------------------------------------------------------------------------------------

/// Gera o detalhe do móvel: frontal, superior e lateral esquerda no 1º diedro, com o contorno de
/// cada chapa. A origem do desenho é o canto frontal inferior esquerdo da vista frontal.
pub fn gerar_detalhe_do_movel(
    projeto: &Projeto,
    movel: Id<Movel>,
    parametros: &ParametrosVista,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Detalhe);
    if projeto.obter(movel).is_none() {
        c.aviso(
            CodigoDeAviso::ObjetoInexistente,
            Some(IdQualquer::de(movel)),
            "O móvel pedido não existe no projeto.",
        );
        return vista_vazia(c);
    }
    let Some(caixa) = caixa_do_movel(projeto, movel) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(movel)),
            "Móvel sem chapas com corpo (ou com número que não é finito).",
        );
        return vista_vazia(c);
    };
    let (w, d) = (caixa.max[0] - caixa.min[0], caixa.max[1] - caixa.min[1]);
    let folga = 12.0 * parametros.escala_valida();
    // Origens das três vistas (onde cai o canto mínimo da caixa de cada uma).
    // Frontal: h = x - x0, v = z - z0. Superior: h = x - x0, v = (y - y0) - folga - d. Lateral:
    // h = w + folga + (y1 - y), v = z - z0 (a frente fica à direita).
    let frontal = |x: f64, z: f64| (x - caixa.min[0], z - caixa.min[2]);
    let superior = |x: f64, y: f64| (x - caixa.min[0], (y - caixa.min[1]) - folga - d);
    let lateral = |y: f64, z: f64| (w + folga + (caixa.max[1] - y), z - caixa.min[2]);
    let base = movel.uuid();
    // Contorno do móvel nas três vistas.
    for (ordem, (nome, rect)) in [
        (
            "frontal",
            [
                frontal(caixa.min[0], caixa.min[2]),
                frontal(caixa.max[0], caixa.max[2]),
            ],
        ),
        (
            "superior",
            [
                superior(caixa.min[0], caixa.min[1]),
                superior(caixa.max[0], caixa.max[1]),
            ],
        ),
        (
            "lateral",
            // `y` máximo fica à esquerda: os extremos saem trocados pelo espelho.
            [
                lateral(caixa.max[1], caixa.min[2]),
                lateral(caixa.min[1], caixa.max[2]),
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let ordem = u32::try_from(ordem).unwrap_or(0);
        let id = c.id(base, &format!("contorno.{nome}"), ordem);
        c.polilinha(
            id,
            camadas::MOVEL,
            &retangulo(rect[0].0, rect[0].1, rect[1].0, rect[1].1),
            true,
        );
    }
    // Cada chapa em contorno nas três vistas.
    for (idc, ch) in projeto.chapas_do_movel(movel) {
        let cantos = cantos_da_chapa(ch);
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for q in cantos {
            for (i, v) in q.iter().enumerate() {
                mn[i] = mn[i].min(*v);
                mx[i] = mx[i].max(*v);
            }
        }
        if !mn.iter().chain(&mx).all(|v| v.is_finite()) {
            continue;
        }
        let (f0, f1) = (frontal(mn[0], mn[2]), frontal(mx[0], mx[2]));
        let (s0, s1) = (superior(mn[0], mn[1]), superior(mx[0], mx[1]));
        let (l0, l1) = (lateral(mx[1], mn[2]), lateral(mn[1], mx[2]));
        for (nome, a, b) in [
            ("frontal", f0, f1),
            ("superior", s0, s1),
            ("lateral", l0, l1),
        ] {
            let id = c.id(idc.uuid(), nome, 0);
            c.polilinha(id, camadas::CHAPA, &retangulo(a.0, a.1, b.0, b.1), true);
        }
    }
    // Títulos das vistas.
    let alt = 2.5 * parametros.escala_valida();
    for (nome, x, y) in [
        ("FRONTAL", w / 2.0, -alt * 1.5),
        ("SUPERIOR", w / 2.0, -folga - d - alt * 1.5),
        ("LATERAL ESQ.", w + folga + d / 2.0, -alt * 1.5),
    ] {
        let id = c.id(base, &format!("titulo.{nome}"), 0);
        c.texto(id, (x, y), alt, nome, 0.0, (1, 0));
    }
    let cotas = super::cotagem::cotas_do_detalhe(&mut c, projeto, movel, &caixa, folga);
    Vista {
        origens: Default::default(),
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 1,
        cotas,
    }
}
