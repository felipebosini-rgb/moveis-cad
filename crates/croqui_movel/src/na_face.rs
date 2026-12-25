//! Os móveis da parede, como quem olha a vê: distância do canto, altura, afastamento da parede.
//! Só lê: a face é sempre refeita do projeto (`refazer`), então parede que andou recusa aqui.
//!
//! Também mora aqui o `Quadro` da face (o canto, a direita `r`, a normal `N`, o nível), que
//! `criar_movel` usa para pôr o móvel no lugar certo.

use chapas::geometria::caixa_envolvente;
use croqui::elevacao::{AlvoDaFace, Face};
use modelo::{
    Base, Conteudo, Id, Item, LadoReferencia, Movel, PontoPlanta, Projeto, TipoFrente, Trecho, Vao,
};

use crate::MSG_MUDOU;

/// A face no mundo: o canto esquerdo de quem olha, a direita `r` e a normal `n` para dentro do cômodo.
pub(crate) struct Quadro {
    pub e: PontoPlanta,
    pub r: [f64; 2],
    pub n: [f64; 2],
    pub elevacao: f64,
}

/// A face no mundo. `e` já com o deslocamento da parede solta (e/2 no Centro, 0 nos outros);
/// `elevacao` é a do nível da face. `None` se o alvo não tem direção ou a parede não existe.
pub(crate) fn quadro(projeto: &Projeto, face: &Face) -> Option<Quadro> {
    let (e_eixo, d_eixo) = match face.alvo {
        AlvoDaFace::Aresta {
            esquerdo, direito, ..
        }
        | AlvoDaFace::Solta {
            esquerdo, direito, ..
        } => (esquerdo, direito),
    };
    let (r, n) = eixos(e_eixo, d_eixo)?;
    let deslocamento = match face.alvo {
        AlvoDaFace::Aresta { .. } => 0.0,
        AlvoDaFace::Solta { parede, .. } => {
            let p = projeto.obter(parede)?;
            match p.lado_referencia {
                LadoReferencia::Centro => p.espessura / 2.0,
                LadoReferencia::Esquerdo | LadoReferencia::Direito => 0.0,
            }
        }
    };
    let elevacao = projeto.obter(face.nivel)?.elevacao;
    Some(Quadro {
        e: PontoPlanta::novo(
            e_eixo.x + n[0] * deslocamento,
            e_eixo.y + n[1] * deslocamento,
        ),
        r,
        n,
        elevacao,
    })
}

/// A face refeita do projeto; `Err(MSG_MUDOU)` se a parede mudou.
pub(crate) fn refazer(projeto: &Projeto, face: &Face) -> Result<Face, String> {
    croqui::elevacao::face(projeto, face.nivel, &face.alvo).map_err(|_| MSG_MUDOU.to_string())
}

/// Um móvel da parede, como quem olha o vê. Tudo em mm.
#[derive(Clone, Debug, PartialEq)]
pub struct MovelDaFace {
    pub movel: Id<Movel>,
    pub nome: String,
    /// Do canto esquerdo da face à borda esquerda do móvel. Negativa se ele passa do canto.
    pub distancia: f64,
    pub largura: f64,
    /// Do piso acabado do nível da face até a base do móvel (0 = no piso, com os pés dentro da altura).
    pub base: f64,
    /// Do pé ao topo.
    pub altura: f64,
    pub profundidade: f64,
    /// Da face da parede até a traseira do móvel: maior que 0, está afastado; menor que 0, está dentro da parede.
    pub afastamento: f64,
    /// No piso: a base está a zero do piso (com pés, rodapé ou direto no chão) e o móvel não é
    /// suspenso. Falso se é suspenso ou está pousado a outra altura (ex.: sobre uma bancada); a
    /// altura dessa base se corrige.
    pub no_piso: bool,
    /// Dá para mudar a distância e a altura da base por aqui: móvel com receita de um trecho.
    pub muda_de_lugar: bool,
    /// Dá para mudar largura, altura e profundidade por aqui: móvel simples (ver `simples`).
    pub muda_de_medida: bool,
}

/// Um volume do móvel na parede: intervalos em mm de `x` (distância), `z` (altura do piso
/// acabado do nível da face) e `d` (afastamento da parede).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Volume {
    pub x: [f64; 2],
    pub z: [f64; 2],
    pub d: [f64; 2],
}

/// Um móvel da parede e os volumes dele, para `avisos`. `ox` e `oz` são a origem do móvel na face
/// (`r` e a altura do piso do nível), para levar as chapas dele à face.
pub(crate) struct Visto {
    pub m: MovelDaFace,
    pub volumes: Vec<Volume>,
    pub ox: f64,
    pub oz: f64,
}

/// Caixa no sistema do móvel: `[xa, xb]`, `[ya, yb]`, `[za, zb]`, em mm.
pub(crate) type Local = [[f64; 2]; 3];

/// Um móvel da parede, na ordem `distancia`, `base`, `movel`. Cumpre TUDO: está encostado numa
/// parede da face; está de pé e de costas para ela; e cruza a face mais de 1 mm.
pub fn moveis_da_face(projeto: &Projeto, face: &Face) -> Result<Vec<MovelDaFace>, String> {
    let face = refazer(projeto, face)?;
    Ok(vistos(projeto, &face)?.into_iter().map(|v| v.m).collect())
}

/// Os móveis da face com os volumes deles (ver `moveis_da_face`). `face` já refeita do projeto
/// (`refazer`): quem chama a refaz uma vez, e esta função não refaz de novo.
pub(crate) fn vistos(projeto: &Projeto, face: &Face) -> Result<Vec<Visto>, String> {
    let q = quadro(projeto, face).ok_or_else(|| MSG_MUDOU.to_string())?;
    let mut lista = Vec::new();
    for (id, movel) in projeto.moveis().iter() {
        let Some(parede) = movel.encostado_em else {
            continue;
        };
        if !face.paredes.iter().any(|p| p.parede == parede) {
            continue;
        }
        if !de_pe_e_de_costas(movel, &q) {
            continue;
        }
        // As chapas do móvel são medidas uma vez só: a caixa e os volumes saem delas.
        let chapas = caixas_das_chapas(projeto, id);
        let Some(caixa) = caixa_do_movel(movel, &chapas) else {
            continue;
        };

        // Origem do móvel (canto da frente esquerdo) na face: `ox` ao longo de `r`, `od` ao
        // longo de `N`, `oz` a altura do piso do nível.
        let t = movel.posicao.translacao;
        let (dx, dy) = (t[0] - q.e.x, t[1] - q.e.y);
        let ox = dx * q.r[0] + dy * q.r[1];
        let od = dx * q.n[0] + dy * q.n[1];
        let oz = t[2] + projeto.cota_do_ambiente(movel.ambiente) - q.elevacao;

        let distancia = ox + caixa[0][0];
        let largura = caixa[0][1] - caixa[0][0];
        if (distancia + largura).min(face.largura) - distancia.max(0.0) <= 1.0 {
            continue;
        }
        let base = oz + caixa[2][0];
        let altura = caixa[2][1] - caixa[2][0];
        let profundidade = caixa[1][1] - caixa[1][0];
        let afastamento = od - caixa[1][1];
        let receita = movel.receita.as_ref();
        // No piso é a base a zero do piso e, com receita, algum trecho que não é suspenso. Um
        // móvel pousado a 900 (sobre uma bancada) não está no piso: a altura dele se corrige.
        let no_piso = base.abs() <= 1.0
            && match receita {
                Some(r) => r.trechos.iter().any(|t| t.caixa.base != Base::Suspenso),
                None => true,
            };
        let m = MovelDaFace {
            movel: id,
            nome: movel.nome.clone(),
            distancia,
            largura,
            base,
            altura,
            profundidade,
            afastamento,
            no_piso,
            muda_de_lugar: receita.is_some_and(|r| r.trechos.len() == 1),
            muda_de_medida: simples(movel),
        };
        let volumes = volumes_do_movel(movel, caixa, &chapas)
            .iter()
            .map(|v| Volume {
                x: [ox + v[0][0], ox + v[0][1]],
                z: [oz + v[2][0], oz + v[2][1]],
                d: [od - v[1][1], od - v[1][0]],
            })
            .collect();
        lista.push(Visto { m, volumes, ox, oz });
    }
    lista.sort_by(|a, b| {
        a.m.distancia
            .total_cmp(&b.m.distancia)
            .then(a.m.base.total_cmp(&b.m.base))
            .then(a.m.movel.cmp(&b.m.movel))
    });
    Ok(lista)
}

/// De pé e de costas para a parede da face: colunas X, Y e Z da rotação do móvel (no mundo)
/// contra `r` e `N`. O móvel do outro lado da mesma parede tem X ao contrário e não entra.
fn de_pe_e_de_costas(movel: &Movel, q: &Quadro) -> bool {
    let rot = &movel.posicao.rotacao;
    let x = [rot[0][0], rot[1][0]];
    let y = [rot[0][1], rot[1][1]];
    let zz = rot[2][2];
    x[0] * q.r[0] + x[1] * q.r[1] > 1.0 - 1e-6
        && y[0] * q.n[0] + y[1] * q.n[1] < -1.0 + 1e-6
        && zz > 1.0 - 1e-6
}

/// A caixa do móvel no sistema dele: a do trecho (de um trecho sem acabamento), ou a união das
/// chapas que contam (`chapas`, já medidas). `None` se não há chapa para medir.
pub(crate) fn caixa_do_movel(movel: &Movel, chapas: &[Local]) -> Option<Local> {
    if let Some(t) = trecho_unico(movel).filter(|t| t.acabamentos.e_vazio()) {
        return Some(caixa_do_trecho(t));
    }
    let mut envolvente = uniao(chapas)?;
    let com_pes = movel.receita.as_ref().is_some_and(|r| {
        r.trechos
            .iter()
            .any(|t| t.caixa.base.altura_da_base().mm() > 0.0)
    });
    if com_pes {
        // Com pés ou rodapé, a base do móvel é o piso: a caixa começa em zero.
        envolvente[2][0] = 0.0;
    }
    Some(envolvente)
}

/// Os volumes do móvel no sistema dele, na mesma conta de `caixa_do_movel`: a caixa inteira se é
/// de um trecho (com tamponamento, a união das chapas, não o trecho nu); senão uma por chapa (a L
/// não ocupa o miolo do L).
fn volumes_do_movel(movel: &Movel, caixa: Local, chapas: &[Local]) -> Vec<Local> {
    match trecho_unico(movel) {
        Some(_) => vec![caixa],
        None => chapas.to_vec(),
    }
}

/// O único trecho da receita, se o móvel tem um.
fn trecho_unico(movel: &Movel) -> Option<&Trecho> {
    match &movel.receita {
        Some(r) => match r.trechos.as_slice() {
            [t] => Some(t),
            _ => None,
        },
        None => None,
    }
}

/// A caixa de um trecho: da origem até a largura, a profundidade e o topo (com os pés).
fn caixa_do_trecho(t: &Trecho) -> Local {
    [
        [0.0, t.caixa.largura.mm()],
        [0.0, t.caixa.profundidade.mm()],
        [0.0, t.face_de_cima().mm()],
    ]
}

/// A caixa envolvente de cada chapa que conta para a medida do móvel; chapa que a geometria recusa
/// é pulada. O arremate (`Papel::Fechamento`) fica de fora: a régua não muda a medida do móvel,
/// é a regra do Windows e do `cad2d` (`Chapa::conta_na_caixa_do_movel`).
pub(crate) fn caixas_das_chapas(projeto: &Projeto, id: Id<Movel>) -> Vec<Local> {
    projeto
        .chapas_do_movel(id)
        .filter(|(_, c)| c.conta_na_caixa_do_movel())
        .filter_map(|(_, c)| {
            let b = caixa_envolvente(c).ok()?;
            Some([
                [b.min[0].mm(), b.max[0].mm()],
                [b.min[1].mm(), b.max[1].mm()],
                [b.min[2].mm(), b.max[2].mm()],
            ])
        })
        .collect()
}

/// A caixa que envolve todas (`None` sem nenhuma).
fn uniao(caixas: &[Local]) -> Option<Local> {
    let primeira = *caixas.first()?;
    Some(caixas.iter().skip(1).fold(primeira, |mut acc, c| {
        for k in 0..3 {
            acc[k][0] = acc[k][0].min(c[k][0]);
            acc[k][1] = acc[k][1].max(c[k][1]);
        }
        acc
    }))
}

/// Móvel simples: dá para mudar largura, altura e profundidade por aqui. É uma LISTA do que é
/// permitido: o que o Windows inventar depois nasce recusado. Gaveta, cabideiro, porta de correr,
/// basculante e ajuste manual têm conferências que moram no `editor` do Windows; tamponamento e
/// dois trechos também ficam de fora.
pub(crate) fn simples(movel: &Movel) -> bool {
    let Some(r) = &movel.receita else {
        return false;
    };
    let [t] = r.trechos.as_slice() else {
        return false;
    };
    if !r.cantos.is_empty() || !t.acabamentos.e_vazio() || !movel.ajustes.is_empty() {
        return false;
    }
    let frentes_permitidas = t.frentes.iter().all(|f| match f.tipo {
        TipoFrente::Porta { .. }
        | TipoFrente::ParDePortas
        | TipoFrente::Fixa
        | TipoFrente::Aberto => true,
        TipoFrente::Basculante | TipoFrente::Correr | TipoFrente::PortaDeCanto => false,
    });
    frentes_permitidas && vao_simples(&t.interior)
}

/// Todo item de todo vão, em qualquer profundidade, é prateleira (fixa ou regulável).
fn vao_simples(vao: &Vao) -> bool {
    match &vao.conteudo {
        Conteudo::Livre(itens) => itens.iter().all(|i| match i {
            Item::PrateleiraFixa { .. } | Item::PrateleirasRegulaveis { .. } => true,
            Item::Gaveteiro { .. } | Item::FerragemDeCanto { .. } | Item::Cabideiro { .. } => false,
        }),
        Conteudo::Dividido { partes, .. } => partes.iter().all(|p| vao_simples(&p.vao)),
    }
}

/// Direção `r` do canto esquerdo `e` ao direito `d`, e a normal `N = (r.y, -r.x)` (para dentro).
/// Componentes a menos de 1e-12 de 0, ±1 viram exatos.
fn eixos(e: PontoPlanta, d: PontoPlanta) -> Option<([f64; 2], [f64; 2])> {
    let (dx, dy) = (d.x - e.x, d.y - e.y);
    let c = dx.hypot(dy);
    if !c.is_finite() || c <= 0.0 {
        return None;
    }
    let r = [limpa(dx / c), limpa(dy / c)];
    Some((r, [r[1], -r[0]]))
}

fn limpa(v: f64) -> f64 {
    if v.abs() < 1e-12 {
        0.0
    } else if (v - 1.0).abs() < 1e-12 {
        1.0
    } else if (v + 1.0).abs() < 1e-12 {
        -1.0
    } else {
        v
    }
}
