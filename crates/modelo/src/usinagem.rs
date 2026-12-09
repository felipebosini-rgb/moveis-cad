//! Faces e bordas da chapa, convenção de coordenadas locais e usinagens.
//!
//! # Convenção local da chapa
//!
//! A chapa é a caixa `[0, comprimento] × [0, largura] × [0, espessura]` no seu sistema local
//! (medidas inteiras, [`Medida`]). O pacote `chapas` e a fabricação dependem desta convenção.
//!
//! - **X** ao longo do comprimento, **Y** ao longo da largura, **Z** na espessura.
//! - A **face principal** fica em `z = espessura`; o **verso** em `z = 0`. Olhando a face
//!   principal de frente (de `+Z` para baixo), a origem é o canto inferior esquerdo, X para a
//!   direita e Y para cima.
//! - **Bordas** (como no OpenCutList, C ao longo do comprimento e L ao longo da largura):
//!   - `C1` em `y = 0` e `C2` em `y = largura` (correm ao longo do comprimento);
//!   - `L1` em `x = 0` e `L2` em `x = comprimento` (correm ao longo da largura).
//!
//! # Coordenadas (x, y) de uma usinagem em cada face
//!
//! A profundidade é sempre medida a partir da face, para dentro da peça.
//!
//! | Face | x da face | y da face | Ponto local (x, y, z) para profundidade `p` | Tamanho da face |
//! | --- | --- | --- | --- | --- |
//! | Principal | x local | y local | (x, y, espessura − p) | comprimento × largura |
//! | Verso | x local | y local | (x, y, p) | comprimento × largura |
//! | C1 | x local | z local | (x, p, y) | comprimento × espessura |
//! | C2 | x local | z local | (x, largura − p, y) | comprimento × espessura |
//! | L1 | y local | z local | (p, x, y) | largura × espessura |
//! | L2 | y local | z local | (comprimento − p, x, y) | largura × espessura |
//!
//! Ou seja: no verso as coordenadas são as mesmas da face principal (vista "através" da peça,
//! sem espelhar; a saída para a máquina espelha se precisar). Nas bordas, o x da face corre
//! ao longo da borda (no mesmo sentido do eixo local) e o y da face é a altura na espessura,
//! contada a partir do verso.

use serde::{Deserialize, Serialize};

use crate::catalogo::Material;
use crate::id::Id;
use crate::medida::{Medida, Ponto2, Ponto3};
use crate::movel::FerragemAplicada;

/// Uma das quatro bordas da chapa. Ver a [convenção do módulo](self).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Borda {
    /// Borda em `y = 0`, ao longo do comprimento.
    C1,
    /// Borda em `y = largura`, ao longo do comprimento.
    C2,
    /// Borda em `x = 0`, ao longo da largura.
    L1,
    /// Borda em `x = comprimento`, ao longo da largura.
    L2,
}

impl Borda {
    /// As quatro bordas na ordem C1, C2, L1, L2.
    pub const TODAS: [Borda; 4] = [Borda::C1, Borda::C2, Borda::L1, Borda::L2];

    /// A face correspondente à borda.
    pub const fn face(self) -> Face {
        match self {
            Borda::C1 => Face::C1,
            Borda::C2 => Face::C2,
            Borda::L1 => Face::L1,
            Borda::L2 => Face::L2,
        }
    }
}

/// Face da chapa onde fica uma usinagem: as duas faces largas e as quatro bordas. Ver a
/// [convenção do módulo](self).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    /// Face em `z = espessura`.
    Principal,
    /// Face em `z = 0`.
    Verso,
    C1,
    C2,
    L1,
    L2,
}

/// Comprimento, largura e espessura de uma chapa (medida final, com fita).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dimensoes {
    pub comprimento: Medida,
    pub largura: Medida,
    pub espessura: Medida,
}

impl Face {
    /// As seis faces.
    pub const TODAS: [Face; 6] = [
        Face::Principal,
        Face::Verso,
        Face::C1,
        Face::C2,
        Face::L1,
        Face::L2,
    ];

    /// A borda, se a face for uma das quatro bordas.
    pub const fn borda(self) -> Option<Borda> {
        match self {
            Face::Principal | Face::Verso => None,
            Face::C1 => Some(Borda::C1),
            Face::C2 => Some(Borda::C2),
            Face::L1 => Some(Borda::L1),
            Face::L2 => Some(Borda::L2),
        }
    }

    /// Tamanho da face: (extensão em x da face, extensão em y da face).
    pub const fn tamanho(self, d: Dimensoes) -> (Medida, Medida) {
        match self {
            Face::Principal | Face::Verso => (d.comprimento, d.largura),
            Face::C1 | Face::C2 => (d.comprimento, d.espessura),
            Face::L1 | Face::L2 => (d.largura, d.espessura),
        }
    }

    /// Ponto local da chapa para o ponto `(x, y)` da face, `profundidade` para dentro dela.
    /// Com profundidade zero o ponto fica na própria face.
    pub fn ponto_local(self, d: Dimensoes, x: Medida, y: Medida, profundidade: Medida) -> Ponto3 {
        match self {
            Face::Principal => Ponto3::novo(x, y, d.espessura - profundidade),
            Face::Verso => Ponto3::novo(x, y, profundidade),
            Face::C1 => Ponto3::novo(x, profundidade, y),
            Face::C2 => Ponto3::novo(x, d.largura - profundidade, y),
            Face::L1 => Ponto3::novo(profundidade, x, y),
            Face::L2 => Ponto3::novo(d.comprimento - profundidade, x, y),
        }
    }

    /// Direção, no sistema local, que entra na peça a partir desta face (vetor unitário
    /// em eixos: `[dx, dy, dz]`).
    pub const fn direcao_para_dentro(self) -> [i8; 3] {
        match self {
            Face::Principal => [0, 0, -1],
            Face::Verso => [0, 0, 1],
            Face::C1 => [0, 1, 0],
            Face::C2 => [0, -1, 0],
            Face::L1 => [1, 0, 0],
            Face::L2 => [-1, 0, 0],
        }
    }

    /// Medida da peça na direção da profundidade (o quanto um furo pode entrar até sair do
    /// outro lado).
    pub const fn espessura_atravessada(self, d: Dimensoes) -> Medida {
        match self {
            Face::Principal | Face::Verso => d.espessura,
            Face::C1 | Face::C2 => d.largura,
            Face::L1 | Face::L2 => d.comprimento,
        }
    }
}

/// Quem criou uma usinagem.
///
/// No JSON: `{"tipo": "ferragem", "valor": "<uuid>"}`, `{"tipo": "receita"}`,
/// `{"tipo": "manual"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum OrigemUsinagem {
    /// Exigida por uma ferragem aplicada, pela regra de furação do catálogo. O usuário não
    /// edita este furo solto: move ou troca a ferragem.
    Ferragem(Id<FerragemAplicada>),
    /// Gerada pela receita (por exemplo, o rasgo do fundo).
    Receita,
    /// Acrescentada à mão pelo usuário.
    Manual,
}

/// Usinagem numa chapa. Coordenadas e medidas em [`Medida`]; o sistema `(x, y)` de cada face
/// está na [convenção do módulo](self).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Usinagem {
    /// Furo com centro em `(x, y)` da face.
    Furo {
        face: Face,
        x: Medida,
        y: Medida,
        diametro: Medida,
        profundidade: Medida,
        /// Furo que atravessa a peça de propósito. Um furo não passante que atravessa a
        /// espessura é erro de verificação.
        passante: bool,
        /// Furo escareado na entrada (para a cabeça do parafuso ficar rente à face). Vem da
        /// regra de furação (por exemplo, do parafuso de montagem) e vai para a máquina.
        /// Ausente no JSON vale `false`.
        #[serde(default)]
        escareado: bool,
        origem: OrigemUsinagem,
    },
    /// Rasgo reto de `de` até `ate` (pontos do eixo do rasgo, na face), com a largura
    /// centrada no eixo.
    Rasgo {
        face: Face,
        de: Ponto2,
        ate: Ponto2,
        largura: Medida,
        profundidade: Medida,
        origem: OrigemUsinagem,
    },
    /// Rebaixo: área fechada pelo contorno (polígono na face), escavada até a profundidade.
    Rebaixo {
        face: Face,
        contorno: Vec<Ponto2>,
        profundidade: Medida,
        origem: OrigemUsinagem,
    },
    /// Recorte que atravessa a peça inteira; contorno nas coordenadas da face principal.
    Recorte {
        contorno: Vec<Ponto2>,
        origem: OrigemUsinagem,
        /// Fita das arestas que o recorte cria na borda da peça (as arestas do contorno que não
        /// ficam sobre o retângulo da chapa); `None` sem fita.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fita: Option<Id<Material>>,
    },
}

impl Usinagem {
    /// Quem criou a usinagem.
    pub const fn origem(&self) -> OrigemUsinagem {
        match self {
            Usinagem::Furo { origem, .. }
            | Usinagem::Rasgo { origem, .. }
            | Usinagem::Rebaixo { origem, .. }
            | Usinagem::Recorte { origem, .. } => *origem,
        }
    }

    /// A face, se a usinagem fica numa face só (o recorte atravessa a peça e devolve `None`).
    pub const fn face(&self) -> Option<Face> {
        match self {
            Usinagem::Furo { face, .. }
            | Usinagem::Rasgo { face, .. }
            | Usinagem::Rebaixo { face, .. } => Some(*face),
            Usinagem::Recorte { .. } => None,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    fn dim() -> Dimensoes {
        Dimensoes {
            comprimento: mm(700),
            largura: mm(500),
            espessura: mm(18),
        }
    }

    #[test]
    fn tamanho_das_faces() {
        let d = dim();
        assert_eq!(Face::Principal.tamanho(d), (mm(700), mm(500)));
        assert_eq!(Face::Verso.tamanho(d), (mm(700), mm(500)));
        assert_eq!(Face::C1.tamanho(d), (mm(700), mm(18)));
        assert_eq!(Face::C2.tamanho(d), (mm(700), mm(18)));
        assert_eq!(Face::L1.tamanho(d), (mm(500), mm(18)));
        assert_eq!(Face::L2.tamanho(d), (mm(500), mm(18)));
    }

    #[test]
    fn pontos_locais() {
        let d = dim();
        let (x, y, p) = (mm(100), mm(9), mm(20));
        assert_eq!(
            Face::Principal.ponto_local(d, x, mm(50), mm(12)),
            Ponto3::novo(x, mm(50), mm(6))
        );
        assert_eq!(
            Face::Verso.ponto_local(d, x, mm(50), mm(12)),
            Ponto3::novo(x, mm(50), mm(12))
        );
        assert_eq!(Face::C1.ponto_local(d, x, y, p), Ponto3::novo(x, p, y));
        assert_eq!(
            Face::C2.ponto_local(d, x, y, p),
            Ponto3::novo(x, mm(480), y)
        );
        assert_eq!(Face::L1.ponto_local(d, x, y, p), Ponto3::novo(p, x, y));
        assert_eq!(
            Face::L2.ponto_local(d, x, y, p),
            Ponto3::novo(mm(680), x, y)
        );
    }

    #[test]
    fn profundidade_zero_fica_na_face_e_direcao_entra_na_peca() {
        let d = dim();
        for face in Face::TODAS {
            let (tx, ty) = face.tamanho(d);
            let meio = face.ponto_local(
                d,
                Medida::de_um(tx.um() / 2),
                Medida::de_um(ty.um() / 2),
                Medida::ZERO,
            );
            let dentro = face.ponto_local(
                d,
                Medida::de_um(tx.um() / 2),
                Medida::de_um(ty.um() / 2),
                mm(1),
            );
            let dir = face.direcao_para_dentro();
            let delta = [
                (dentro.x - meio.x).um(),
                (dentro.y - meio.y).um(),
                (dentro.z - meio.z).um(),
            ];
            assert_eq!(delta, dir.map(|v| i32::from(v) * 1000), "{face:?}");
            // O ponto da face está na superfície da caixa.
            let fora = [meio.x, meio.y, meio.z]
                .iter()
                .zip([d.comprimento, d.largura, d.espessura])
                .any(|(v, max)| *v == Medida::ZERO || *v == max);
            assert!(fora, "{face:?}");
            // Atravessar a espessura leva à face oposta.
            let outro_lado =
                face.ponto_local(d, Medida::ZERO, Medida::ZERO, face.espessura_atravessada(d));
            let aqui = face.ponto_local(d, Medida::ZERO, Medida::ZERO, Medida::ZERO);
            assert_ne!(outro_lado, aqui);
        }
        for borda in Borda::TODAS {
            assert_eq!(borda.face().borda(), Some(borda));
        }
    }
}
