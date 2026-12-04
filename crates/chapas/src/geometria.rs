//! Chapa posicionada no sistema do móvel, com rotações de 90° exatas e medidas inteiras.
//!
//! O modelo guarda a posição da chapa como [`Transformacao`] (decimal). Aqui ela vira uma
//! [`Orientacao`] (para onde vai cada eixo local da chapa: uma permutação de eixos com
//! sinal) e uma translação em [`Medida`]. Com isso a caixa envolvente, as faces e as bordas no
//! espaço e a conversão de um ponto do móvel para a face da chapa são contas inteiras, sem
//! erro de arredondamento. Chapa girada fora de múltiplos de 90° não entra nas regras.
//!
//! Estes utilitários servem ao motor, às regras de furação, ao móvel livre e às verificações.

use std::fmt;

use modelo::{Chapa, Dimensoes, Face, Medida, Transformacao};
use serde::{Deserialize, Serialize};

use crate::medidas::de_i64;

/// Eixo do móvel: X = largura (esquerda → direita), Y = profundidade (frente → fundo), Z =
/// para cima.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eixo {
    X,
    Y,
    Z,
}

impl Eixo {
    pub const TODOS: [Eixo; 3] = [Eixo::X, Eixo::Y, Eixo::Z];

    /// 0, 1 ou 2.
    pub const fn indice(self) -> usize {
        match self {
            Eixo::X => 0,
            Eixo::Y => 1,
            Eixo::Z => 2,
        }
    }

    /// O eixo que não é nem `a` nem `b` (`None` se `a == b`).
    pub fn terceiro(a: Eixo, b: Eixo) -> Option<Eixo> {
        if a == b {
            return None;
        }
        Eixo::TODOS.into_iter().find(|e| *e != a && *e != b)
    }
}

/// Direção com sentido ao longo de um eixo do móvel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Direcao {
    pub eixo: Eixo,
    pub positivo: bool,
}

impl Direcao {
    pub const MAIS_X: Direcao = Direcao::nova(Eixo::X, true);
    pub const MENOS_X: Direcao = Direcao::nova(Eixo::X, false);
    pub const MAIS_Y: Direcao = Direcao::nova(Eixo::Y, true);
    pub const MENOS_Y: Direcao = Direcao::nova(Eixo::Y, false);
    pub const MAIS_Z: Direcao = Direcao::nova(Eixo::Z, true);
    pub const MENOS_Z: Direcao = Direcao::nova(Eixo::Z, false);

    pub const fn nova(eixo: Eixo, positivo: bool) -> Self {
        Direcao { eixo, positivo }
    }

    pub const fn oposta(self) -> Self {
        Direcao::nova(self.eixo, !self.positivo)
    }

    /// +1 ou −1.
    pub const fn sinal(self) -> i32 {
        if self.positivo { 1 } else { -1 }
    }

    /// Produto vetorial (`None` se as direções forem do mesmo eixo).
    pub fn vezes(self, outra: Direcao) -> Option<Direcao> {
        let terceiro = Eixo::terceiro(self.eixo, outra.eixo)?;
        // Permutação par (X,Y), (Y,Z), (Z,X) dá +; ímpar dá −.
        let par = matches!(
            (self.eixo, outra.eixo),
            (Eixo::X, Eixo::Y) | (Eixo::Y, Eixo::Z) | (Eixo::Z, Eixo::X)
        );
        let positivo = par == (self.positivo == outra.positivo);
        Some(Direcao::nova(terceiro, positivo))
    }
}

/// Para onde vai cada eixo local da chapa (x = comprimento, y = largura, z = espessura) no
/// sistema do móvel. Válida quando `x × y = z` (rotação própria, sem espelho).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Orientacao {
    pub x: Direcao,
    pub y: Direcao,
    pub z: Direcao,
}

impl Orientacao {
    pub const fn nova(x: Direcao, y: Direcao, z: Direcao) -> Self {
        Orientacao { x, y, z }
    }

    /// O eixo local `j` (0 = x, 1 = y, outro = z).
    pub const fn local(&self, j: usize) -> Direcao {
        match j {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    /// Se é uma rotação própria (eixos distintos e `x × y = z`).
    pub fn e_valida(&self) -> bool {
        self.x.vezes(self.y) == Some(self.z)
    }

    /// O eixo local (0, 1 ou 2) que vai para o eixo `e` do móvel, e o sinal.
    pub fn local_no_eixo(&self, e: Eixo) -> (usize, bool) {
        (0..3)
            .map(|j| (j, self.local(j)))
            .find(|(_, d)| d.eixo == e)
            .map_or((2, true), |(j, d)| (j, d.positivo))
    }

    /// Matriz de rotação (colunas = imagem dos eixos locais), com zeros e uns exatos.
    pub fn rotacao(&self) -> [[f64; 3]; 3] {
        let mut r = [[0.0; 3]; 3];
        for j in 0..3 {
            let d = self.local(j);
            if let Some(linha) = r.get_mut(d.eixo.indice())
                && let Some(c) = linha.get_mut(j)
            {
                *c = f64::from(d.sinal());
            }
        }
        r
    }

    /// Lê a orientação de uma matriz de rotação. `None` se a matriz não for uma permutação de
    /// eixos com sinal (rotação fora de múltiplos de 90°) ou se espelhar.
    pub fn de_rotacao(r: &[[f64; 3]; 3]) -> Option<Self> {
        const TOL: f64 = 1e-9;
        let mut dirs = [Direcao::MAIS_X; 3];
        for (j, dir) in dirs.iter_mut().enumerate() {
            let mut achada = None;
            for (i, eixo) in Eixo::TODOS.into_iter().enumerate() {
                let v = r.get(i).and_then(|l| l.get(j)).copied().unwrap_or(f64::NAN);
                if (v - 1.0).abs() < TOL {
                    if achada.is_some() {
                        return None;
                    }
                    achada = Some(Direcao::nova(eixo, true));
                } else if (v + 1.0).abs() < TOL {
                    if achada.is_some() {
                        return None;
                    }
                    achada = Some(Direcao::nova(eixo, false));
                } else if v.abs() >= TOL {
                    return None;
                }
            }
            *dir = achada?;
        }
        let o = Orientacao::nova(dirs[0], dirs[1], dirs[2]);
        o.e_valida().then_some(o)
    }
}

/// Caixa alinhada aos eixos do móvel, em medidas inteiras.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Aabb {
    pub min: [Medida; 3],
    pub max: [Medida; 3],
}

impl Aabb {
    /// Caixa pelas faixas em X, Y e Z (cada faixa é posta em ordem).
    pub fn de_faixas(x: (Medida, Medida), y: (Medida, Medida), z: (Medida, Medida)) -> Self {
        let ord = |(a, b): (Medida, Medida)| if a <= b { (a, b) } else { (b, a) };
        let (x, y, z) = (ord(x), ord(y), ord(z));
        Aabb {
            min: [x.0, y.0, z.0],
            max: [x.1, y.1, z.1],
        }
    }

    /// Caixa pelas faixas em X, Y e Z **sem ordenar**: faixa invertida (`min > max`) fica
    /// invertida, com extensão negativa.
    ///
    /// É o construtor do motor de geração: toda peça passa por `Construcao::nova_peca`, que
    /// recusa extensão menor ou igual a zero com `MedidaImpossivel`. Com [`Aabb::de_faixas`]
    /// a faixa invertida (vão menor que as folgas, por exemplo) viraria uma peça válida
    /// em outro lugar e a trava nunca dispararia; foi assim que uma lateral de gaveta
    /// atravessou uma frente. Fora do motor (verificação, testes) use `de_faixas`.
    pub(crate) fn de_faixas_exatas(
        x: (Medida, Medida),
        y: (Medida, Medida),
        z: (Medida, Medida),
    ) -> Self {
        Aabb {
            min: [x.0, y.0, z.0],
            max: [x.1, y.1, z.1],
        }
    }

    pub fn min_em(&self, e: Eixo) -> Medida {
        self.min[e.indice()]
    }

    pub fn max_em(&self, e: Eixo) -> Medida {
        self.max[e.indice()]
    }

    /// Faixa `(min, max)` no eixo.
    pub fn faixa(&self, e: Eixo) -> (Medida, Medida) {
        (self.min_em(e), self.max_em(e))
    }

    pub fn extensao(&self, e: Eixo) -> Medida {
        self.max_em(e) - self.min_em(e)
    }

    /// O dobro do centro no eixo (inteiro exato, para comparar centros sem arredondar).
    pub fn centro_duplo(&self, e: Eixo) -> i64 {
        i64::from(self.min_em(e).um()) + i64::from(self.max_em(e).um())
    }

    /// Se `outra` está inteira dentro desta (encostar na borda vale).
    pub fn contem(&self, outra: &Aabb) -> bool {
        (0..3).all(|i| self.min[i] <= outra.min[i] && outra.max[i] <= self.max[i])
    }

    /// A interseção com volume positivo, se houver.
    pub fn intersecao(&self, outra: &Aabb) -> Option<Aabb> {
        let mut r = *self;
        for i in 0..3 {
            r.min[i] = self.min[i].max(outra.min[i]);
            r.max[i] = self.max[i].min(outra.max[i]);
            if r.min[i] >= r.max[i] {
                return None;
            }
        }
        Some(r)
    }

    /// Se as duas caixas se atravessam (interseção com volume positivo; encostar não vale).
    pub fn se_atravessam(&self, outra: &Aabb) -> bool {
        self.intersecao(outra).is_some()
    }

    /// A menor caixa que contém as duas.
    pub fn uniao(&self, outra: &Aabb) -> Aabb {
        let mut r = *self;
        for i in 0..3 {
            r.min[i] = self.min[i].min(outra.min[i]);
            r.max[i] = self.max[i].max(outra.max[i]);
        }
        r
    }
}

/// Por que uma chapa não pôde ser posta no espaço inteiro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroGeometria {
    /// A rotação da chapa não é múltiplo de 90° (ou espelha).
    RotacaoForaDe90,
    /// A translação não é um número finito dentro da faixa.
    TranslacaoInvalida,
}

impl fmt::Display for ErroGeometria {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErroGeometria::RotacaoForaDe90 => {
                "a chapa está girada fora de múltiplos de 90°; as regras de furação não a enxergam"
            }
            ErroGeometria::TranslacaoInvalida => "a posição da chapa não é um número válido",
        })
    }
}

impl std::error::Error for ErroGeometria {}

/// Chapa posicionada no sistema do móvel: medidas, orientação e translação (posição da
/// origem local da chapa no móvel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChapaNoEspaco {
    pub dimensoes: Dimensoes,
    pub orientacao: Orientacao,
    pub translacao: [Medida; 3],
}

impl ChapaNoEspaco {
    /// A chapa do modelo no espaço do seu móvel.
    pub fn de_chapa(c: &Chapa) -> Result<Self, ErroGeometria> {
        Self::de_partes(c.dimensoes(), &c.posicao)
    }

    /// Medidas e transformação (por exemplo, uma posição já composta para outro móvel).
    pub fn de_partes(dimensoes: Dimensoes, t: &Transformacao) -> Result<Self, ErroGeometria> {
        let orientacao =
            Orientacao::de_rotacao(&t.rotacao).ok_or(ErroGeometria::RotacaoForaDe90)?;
        let mut translacao = [Medida::ZERO; 3];
        for (dest, v) in translacao.iter_mut().zip(t.translacao) {
            *dest = Medida::de_mm(v).ok_or(ErroGeometria::TranslacaoInvalida)?;
        }
        Ok(ChapaNoEspaco {
            dimensoes,
            orientacao,
            translacao,
        })
    }

    /// A chapa que ocupa exatamente a caixa `caixa` com a orientação dada: as medidas saem
    /// das extensões da caixa e a origem local vai para o canto certo.
    pub fn em_caixa(caixa: &Aabb, orientacao: Orientacao) -> Self {
        let ext = |j: usize| caixa.extensao(orientacao.local(j).eixo);
        let mut translacao = [Medida::ZERO; 3];
        for e in Eixo::TODOS {
            let (_, positivo) = orientacao.local_no_eixo(e);
            translacao[e.indice()] = if positivo {
                caixa.min_em(e)
            } else {
                caixa.max_em(e)
            };
        }
        ChapaNoEspaco {
            dimensoes: Dimensoes {
                comprimento: ext(0),
                largura: ext(1),
                espessura: ext(2),
            },
            orientacao,
            translacao,
        }
    }

    /// A transformação do modelo (rotação exata, translação em mm).
    pub fn transformacao(&self) -> Transformacao {
        Transformacao {
            translacao: self.translacao.map(Medida::mm),
            rotacao: self.orientacao.rotacao(),
        }
    }

    fn dimensao_local(&self, j: usize) -> Medida {
        match j {
            0 => self.dimensoes.comprimento,
            1 => self.dimensoes.largura,
            _ => self.dimensoes.espessura,
        }
    }

    /// Caixa envolvente no sistema do móvel.
    pub fn caixa(&self) -> Aabb {
        let mut min = [Medida::ZERO; 3];
        let mut max = [Medida::ZERO; 3];
        for e in Eixo::TODOS {
            let (j, positivo) = self.orientacao.local_no_eixo(e);
            let t = self.translacao[e.indice()];
            let d = self.dimensao_local(j);
            let (a, b) = if positivo { (t, t + d) } else { (t - d, t) };
            min[e.indice()] = a.min(b);
            max[e.indice()] = a.max(b);
        }
        Aabb { min, max }
    }

    /// Ponto local da chapa → ponto do móvel.
    pub fn local_para_movel(&self, p: [Medida; 3]) -> [Medida; 3] {
        let mut m = self.translacao;
        for (j, v) in p.into_iter().enumerate() {
            let d = self.orientacao.local(j);
            let i = d.eixo.indice();
            m[i] = if d.positivo { m[i] + v } else { m[i] - v };
        }
        m
    }

    /// Ponto do móvel → ponto local da chapa.
    pub fn movel_para_local(&self, p: [Medida; 3]) -> [Medida; 3] {
        let mut l = [Medida::ZERO; 3];
        for (j, dest) in l.iter_mut().enumerate() {
            let d = self.orientacao.local(j);
            let i = d.eixo.indice();
            let rel = p[i] - self.translacao[i];
            *dest = if d.positivo { rel } else { -rel };
        }
        l
    }

    /// A face (ou borda) cuja normal para fora aponta na direção `d` do móvel.
    pub fn face_com_normal(&self, d: Direcao) -> Face {
        let (j, positivo) = self.orientacao.local_no_eixo(d.eixo);
        let mesmo = positivo == d.positivo;
        match (j, mesmo) {
            (0, true) => Face::L2,
            (0, false) => Face::L1,
            (1, true) => Face::C2,
            (1, false) => Face::C1,
            (_, true) => Face::Principal,
            (_, false) => Face::Verso,
        }
    }

    /// A normal para fora de uma face (ou borda), no móvel.
    pub fn normal_da_face(&self, f: Face) -> Direcao {
        let o = &self.orientacao;
        match f {
            Face::Principal => o.z,
            Face::Verso => o.z.oposta(),
            Face::C2 => o.y,
            Face::C1 => o.y.oposta(),
            Face::L2 => o.x,
            Face::L1 => o.x.oposta(),
        }
    }

    /// Coordenadas `(x, y)` na face (convenção de [`modelo::usinagem`]) de um ponto do móvel.
    /// A coordenada na direção da normal é ignorada: o ponto é projetado na face.
    pub fn coordenadas_na_face(&self, f: Face, p: [Medida; 3]) -> (Medida, Medida) {
        let [x, y, z] = self.movel_para_local(p);
        match f {
            Face::Principal | Face::Verso => (x, y),
            Face::C1 | Face::C2 => (x, z),
            Face::L1 | Face::L2 => (y, z),
        }
    }

    /// Ponto do móvel para as coordenadas `(x, y)` de uma face, na própria face.
    pub fn ponto_da_face(&self, f: Face, x: Medida, y: Medida) -> [Medida; 3] {
        let local = f.ponto_local(self.dimensoes, x, y, Medida::ZERO);
        self.local_para_movel([local.x, local.y, local.z])
    }

    /// A direção do eixo da espessura que sai pela face principal.
    pub fn normal_principal(&self) -> Direcao {
        self.orientacao.z
    }

    /// Coordenada do plano de uma face no eixo da sua normal.
    pub fn plano_da_face(&self, f: Face) -> Medida {
        let n = self.normal_da_face(f);
        let c = self.caixa();
        if n.positivo {
            c.max_em(n.eixo)
        } else {
            c.min_em(n.eixo)
        }
    }
}

/// Caixa envolvente de uma chapa no sistema do seu móvel.
pub fn caixa_envolvente(c: &Chapa) -> Result<Aabb, ErroGeometria> {
    ChapaNoEspaco::de_chapa(c).map(|g| g.caixa())
}

/// Sinal de `a − b` comparando centros (−1, 0, +1).
pub(crate) fn sinal_centros(a: &Aabb, b: &Aabb, e: Eixo) -> i32 {
    match a.centro_duplo(e).cmp(&b.centro_duplo(e)) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

/// Centro (metade do dobro) de uma caixa num eixo.
pub(crate) fn centro(a: &Aabb, e: Eixo) -> Medida {
    de_i64(a.centro_duplo(e).div_euclid(2))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::medidas::mm;

    #[test]
    fn produto_vetorial() {
        assert_eq!(
            Direcao::MAIS_X.vezes(Direcao::MAIS_Y),
            Some(Direcao::MAIS_Z)
        );
        assert_eq!(
            Direcao::MAIS_Y.vezes(Direcao::MAIS_X),
            Some(Direcao::MENOS_Z)
        );
        assert_eq!(
            Direcao::MENOS_Z.vezes(Direcao::MAIS_Y),
            Some(Direcao::MAIS_X)
        );
        assert_eq!(Direcao::MAIS_X.vezes(Direcao::MENOS_X), None);
    }

    #[test]
    fn ida_e_volta_da_rotacao_e_da_caixa() {
        let o = Orientacao::nova(Direcao::MENOS_Z, Direcao::MAIS_Y, Direcao::MAIS_X);
        assert!(o.e_valida());
        assert_eq!(Orientacao::de_rotacao(&o.rotacao()), Some(o));
        let caixa = Aabb::de_faixas((mm(0), mm(15)), (mm(0), mm(560)), (mm(100), mm(820)));
        let g = ChapaNoEspaco::em_caixa(&caixa, o);
        assert_eq!(g.dimensoes.comprimento, mm(720));
        assert_eq!(g.dimensoes.largura, mm(560));
        assert_eq!(g.dimensoes.espessura, mm(15));
        assert_eq!(g.caixa(), caixa);
        let t = g.transformacao();
        // O canto local (0,0,0) fica em cima, na frente, do lado de fora.
        assert_eq!(t.aplicar([0.0; 3]), [0.0, 0.0, 820.0]);
        let g2 = ChapaNoEspaco::de_partes(g.dimensoes, &t).unwrap();
        assert_eq!(g2, g);
        let p = [mm(15), mm(37), mm(500)];
        assert_eq!(g.local_para_movel(g.movel_para_local(p)), p);
        // Face principal virada para +X (para dentro do móvel).
        assert_eq!(g.face_com_normal(Direcao::MAIS_X), Face::Principal);
        assert_eq!(g.face_com_normal(Direcao::MENOS_Y), Face::C1);
        assert_eq!(g.face_com_normal(Direcao::MAIS_Z), Face::L1);
        assert_eq!(g.coordenadas_na_face(Face::Principal, p), (mm(320), mm(37)));
        assert_eq!(g.ponto_da_face(Face::Principal, mm(320), mm(37)), p);
    }

    #[test]
    fn rotacao_qualquer_e_recusada() {
        let t = Transformacao::rotacao_z(30.0);
        assert_eq!(Orientacao::de_rotacao(&t.rotacao), None);
        let espelho = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(Orientacao::de_rotacao(&espelho), None);
    }
}
