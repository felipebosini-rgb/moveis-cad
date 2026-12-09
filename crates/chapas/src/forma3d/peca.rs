//! Uma chapa de uma ferragem vista pelo desenho 3D: os furos que a ferragem tem nela e as
//! conversões do sistema local da chapa para o do móvel.
//!
//! Tudo em `f64` e em mm, com `Face::direcao_para_dentro` e a `Transformacao` da chapa. Não
//! usa `ChapaNoEspaco::de_chapa`, que falha fora de 90°: o canto diagonal também desenha.

use modelo::{Chapa, Face, FerragemAplicada, Id, OrigemUsinagem, Usinagem};

use super::primitivas::{Vetor, escala, soma};

/// Um furo que a ferragem tem numa chapa, nas coordenadas locais da chapa (mm). A profundidade
/// é contada a partir da face, para dentro da peça.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Furo {
    pub face: Face,
    pub x: f64,
    pub y: f64,
    pub diametro: f64,
    pub profundidade: f64,
}

/// Um rasgo (canal) que a ferragem tem numa chapa: o eixo de `de` a `ate` na face, nas
/// coordenadas locais da chapa (mm), com a largura e a profundidade do rasgo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rasgo {
    pub face: Face,
    pub de: (f64, f64),
    pub ate: (f64, f64),
    pub largura: f64,
    pub profundidade: f64,
}

/// Uma chapa da ferragem: o id, a chapa e as suas dimensões em mm (comprimento, largura,
/// espessura).
pub(crate) struct Peca<'a> {
    pub id: Id<Chapa>,
    pub chapa: &'a Chapa,
    pub dims: [f64; 3],
}

impl<'a> Peca<'a> {
    pub fn nova(id: Id<Chapa>, chapa: &'a Chapa) -> Self {
        let d = chapa.dimensoes();
        Peca {
            id,
            chapa,
            dims: [d.comprimento.mm(), d.largura.mm(), d.espessura.mm()],
        }
    }

    /// Ponto local da chapa (mm) do ponto `(x, y)` da face, `p` para dentro dela. É o mesmo
    /// mapeamento de [`Face::ponto_local`], em `f64`.
    pub fn ponto_local(&self, face: Face, x: f64, y: f64, p: f64) -> Vetor {
        let [comprimento, largura, espessura] = self.dims;
        match face {
            Face::Principal => [x, y, espessura - p],
            Face::Verso => [x, y, p],
            Face::C1 => [x, p, y],
            Face::C2 => [x, largura - p, y],
            Face::L1 => [p, x, y],
            Face::L2 => [comprimento - p, x, y],
        }
    }

    /// Do local da chapa ao sistema do móvel.
    pub fn para_movel(&self, ponto: Vetor) -> Vetor {
        self.chapa.posicao.aplicar(ponto)
    }

    /// Um vetor (direção) do local da chapa ao sistema do móvel.
    pub fn vetor_movel(&self, vetor: Vetor) -> Vetor {
        self.chapa.posicao.aplicar_vetor(vetor)
    }

    /// Normal da face apontando **para fora** da peça, no sistema do móvel: é o sentido para
    /// onde sai o desenho que fica sobre a face (a aresta da ferragem, o aro do caneco).
    pub fn saida_movel(&self, face: Face) -> Vetor {
        let d = face.direcao_para_dentro();
        escala(
            self.vetor_movel([f64::from(d[0]), f64::from(d[1]), f64::from(d[2])]),
            -1.0,
        )
    }

    /// A boca do furo (a ponta na face, sem entrar) no sistema do móvel.
    pub fn boca_movel(&self, furo: &Furo) -> Vetor {
        self.para_movel(self.ponto_local(furo.face, furo.x, furo.y, 0.0))
    }

    /// O ponto de um furo ou rasgo (`x`, `y` na face, `p` para dentro) no sistema do móvel.
    pub fn ponto_movel(&self, face: Face, x: f64, y: f64, p: f64) -> Vetor {
        self.para_movel(self.ponto_local(face, x, y, p))
    }

    /// O fundo do furo (a profundidade dele, para dentro da peça) no sistema do móvel.
    pub fn fundo_movel(&self, furo: &Furo) -> Vetor {
        let entrada = self.saida_movel(furo.face);
        soma(self.boca_movel(furo), escala(entrada, -furo.profundidade))
    }

    /// Os furos e os rasgos desta chapa que são da ferragem `ferragem`, na ordem da chapa.
    pub fn furos_e_rasgos(&self, ferragem: Id<FerragemAplicada>) -> (Vec<Furo>, Vec<Rasgo>) {
        let mut furos = Vec::new();
        let mut rasgos = Vec::new();
        for u in &self.chapa.usinagens {
            match u {
                Usinagem::Furo {
                    face,
                    x,
                    y,
                    diametro,
                    profundidade,
                    origem: OrigemUsinagem::Ferragem(f),
                    ..
                } if *f == ferragem => furos.push(Furo {
                    face: *face,
                    x: x.mm(),
                    y: y.mm(),
                    diametro: diametro.mm(),
                    profundidade: profundidade.mm(),
                }),
                Usinagem::Rasgo {
                    face,
                    de,
                    ate,
                    largura,
                    profundidade,
                    origem: OrigemUsinagem::Ferragem(f),
                } if *f == ferragem => rasgos.push(Rasgo {
                    face: *face,
                    de: (de.x.mm(), de.y.mm()),
                    ate: (ate.x.mm(), ate.y.mm()),
                    largura: largura.mm(),
                    profundidade: profundidade.mm(),
                }),
                _ => {}
            }
        }
        (furos, rasgos)
    }

    /// Os furos desta chapa que são da ferragem `ferragem`, na ordem da chapa.
    pub fn furos(&self, ferragem: Id<FerragemAplicada>) -> Vec<Furo> {
        self.furos_e_rasgos(ferragem).0
    }

    /// Caixa envolvente da chapa no sistema do móvel, alinhada aos eixos do móvel: (mínimo,
    /// máximo).
    pub fn caixa_movel(&self) -> (Vetor, Vetor) {
        let [c, l, e] = self.dims;
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for i in 0..8 {
            let canto = [
                if i & 1 == 1 { c } else { 0.0 },
                if i & 2 == 2 { l } else { 0.0 },
                if i & 4 == 4 { e } else { 0.0 },
            ];
            let p = self.para_movel(canto);
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        (min, max)
    }
}
