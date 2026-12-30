//! Eletroduto: a linha que liga dois pontos de instalação na planta, dizendo quem se liga a quem.
//!
//! Não tem relação com [`Ponto::cano`](crate::Ponto::cano), que é a tubulação de água e gás do
//! ponto de parede. O eletroduto só guarda as duas pontas, por onde ele corre e a curva; quem
//! desenha e sugere o caminho é outra etapa.

use serde::{Deserialize, Serialize};

use crate::ambiente::{LadoReferencia, Parede};
use crate::construcao::{ApoioDoPonto, Comodo, Nivel, Ponto, ponto_no_poligono};
use crate::geometria::PontoPlanta;
use crate::id::Id;
use crate::projeto::Projeto;

/// Quanto o ponto de parede se afasta da face, para dentro do cômodo, ao procurar o cômodo: a
/// folga de 20 mm entre a face e o contorno, mais 1 mm.
const AFASTAMENTO_DO_COMODO_MM: f64 = 21.0;

/// Por onde o eletroduto corre. No JSON: `"teto"`, `"piso"` ou `"parede"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PercursoDoEletroduto {
    Teto,
    Piso,
    Parede,
}

/// Estado do eletroduto. No JSON: `"sugerido"`, `"manual"` ou `"recusado"`.
///
/// `Recusado` fica guardado e não é desenhado: a sugestão nunca mais propõe esse par de pontos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoDoEletroduto {
    Sugerido,
    Manual,
    Recusado,
}

/// Um eletroduto entre dois pontos de instalação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eletroduto {
    /// Um dos dois pontos ligados.
    pub a: Id<Ponto>,
    /// O outro ponto ligado.
    pub b: Id<Ponto>,
    pub percurso: PercursoDoEletroduto,
    /// Quanto o meio da curva se afasta da reta que liga `a` a `b`, em mm, com sinal: positivo
    /// quando o meio fica à esquerda de quem vai de `a` para `b`. Zero é reta.
    pub flecha: f64,
    pub estado: EstadoDoEletroduto,
}

/// Onde o ponto técnico está na planta, em mm. Piso e forro: o próprio ponto. Parede: o ponto na
/// face da parede escolhida pelo lado de referência. `None` se a parede não existe, tem
/// comprimento zero ou tem número que não é finito.
pub fn posicao_do_ponto_em_planta(projeto: &Projeto, ponto: &Ponto) -> Option<PontoPlanta> {
    match ponto.apoio {
        ApoioDoPonto::Piso { ponto: no_piso, .. } => Some(no_piso),
        ApoioDoPonto::Forro {
            ponto: no_forro, ..
        } => Some(no_forro),
        ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        } => {
            let p = projeto.paredes().obter(parede)?;
            ponto_na_parede(p, posicao, lado_referencia, 0.0)
        }
    }
}

/// Em qual cômodo o ponto técnico está, para o contorno desenhado perto dele. Piso e forro: o
/// cômodo do apoio. Parede: o cômodo do nível da parede cujo contorno contém o ponto afastado 21
/// mm da face, para fora da parede; havendo mais de um, o de menor `Id`. Parede externa, do lado
/// de fora, dá `None`.
pub fn comodo_do_ponto(projeto: &Projeto, ponto: &Ponto) -> Option<Id<Comodo>> {
    match ponto.apoio {
        ApoioDoPonto::Piso { comodo, .. } | ApoioDoPonto::Forro { comodo, .. } => Some(comodo),
        ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        } => {
            let p = projeto.paredes().obter(parede)?;
            let fora = ponto_na_parede(p, posicao, lado_referencia, AFASTAMENTO_DO_COMODO_MM)?;
            let nivel = projeto
                .vista()
                .nivel_da_parede(p)
                .or_else(|| projeto.vista().nivel_mais_baixo())?;
            projeto
                .comodos()
                .iter()
                .find(|(_, c)| c.nivel == nivel && ponto_no_poligono(fora, &c.contorno))
                .map(|(id, _)| id)
        }
    }
}

/// Em qual nível o ponto está, para a sugestão de eletrodutos: parede, o nível dela (ou o mais
/// baixo do projeto, se ela não tem nível); piso e forro, o do cômodo. `None` se a parede ou o
/// cômodo não existe, ou se o projeto não tem nível.
pub fn nivel_do_ponto(projeto: &Projeto, ponto: &Ponto) -> Option<Id<Nivel>> {
    match ponto.apoio {
        ApoioDoPonto::Parede { parede, .. } => {
            let p = projeto.paredes().obter(parede)?;
            projeto
                .vista()
                .nivel_da_parede(p)
                .or_else(|| projeto.vista().nivel_mais_baixo())
        }
        ApoioDoPonto::Piso { comodo, .. } | ApoioDoPonto::Forro { comodo, .. } => {
            projeto.comodos().obter(comodo).map(|c| c.nivel)
        }
    }
}

/// O ponto `inicio + (u * posicao + n * f)` na face que o lado de referência do ponto escolhe,
/// afastado `afastamento` mm para fora da parede. Com `afastamento` zero, é a própria face.
///
/// `u` é a direção do eixo, `n = (-u.y, u.x)`, e as faces ao longo de `n` são `f`: Centro
/// `[-e/2, e/2]`, Esquerdo `[-e, 0]`, Direito `[0, e]`. O lado de referência é `+n`, menos no
/// Direito, que é `-n`. Ponto com o lado de referência `+n` usa `f[1]`; o outro, `f[0]`. As contas
/// seguem a ordem de `cad2d` (`ParedeGeo::ponto`), para o desenho não mudar nem no último bit.
fn ponto_na_parede(
    p: &Parede,
    posicao: f64,
    lado_referencia: bool,
    afastamento: f64,
) -> Option<PontoPlanta> {
    let numeros = [
        p.inicio.x,
        p.inicio.y,
        p.fim.x,
        p.fim.y,
        p.espessura,
        posicao,
    ];
    if !numeros.iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let c = dx.hypot(dy);
    if !c.is_finite() || c <= 1e-9 {
        return None;
    }
    let u = (dx / c, dy / c);
    let n = (-u.1, u.0);
    let e = p.espessura;
    let f = match p.lado_referencia {
        LadoReferencia::Centro => [-e / 2.0, e / 2.0],
        LadoReferencia::Esquerdo => [-e, 0.0],
        LadoReferencia::Direito => [0.0, e],
    };
    let referencia_positiva = !matches!(p.lado_referencia, LadoReferencia::Direito);
    let para_mais_n = lado_referencia == referencia_positiva;
    let (f_face, sinal) = if para_mais_n {
        (f[1], 1.0)
    } else {
        (f[0], -1.0)
    };
    // Sem afastamento, usa a face tal como está (sem somar zero, que trocaria o sinal de um zero).
    let f_final = if afastamento == 0.0 {
        f_face
    } else {
        f_face + sinal * afastamento
    };
    Some(PontoPlanta {
        x: p.inicio.x + (u.0 * posicao + n.0 * f_final),
        y: p.inicio.y + (u.1 * posicao + n.1 * f_final),
    })
}
