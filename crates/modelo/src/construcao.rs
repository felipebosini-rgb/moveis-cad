//! Objetos de construção do Modo Arquitetura: fase da obra, nível, cômodo, piso, forro,
//! laje, cobertura e escada/rampa.
//! Medidas em milímetros decimais (`f64`). Especificações:
//! `docs/especificacoes/2026-12-04-objetos-de-construcao.md` e
//! `docs/especificacoes/2026-12-11-objetos-de-obra.md`.
//!
//! **Área e perímetro nunca são gravados**: saem sempre do contorno ([`Comodo::area`],
//! [`Comodo::perimetro`], [`VistaProjeto::area_efetiva_piso`]...), para não existir cópia
//! que possa discordar do desenho.

use serde::{Deserialize, Serialize};

use crate::ambiente::{Ambiente, Parede};
use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::comodo_de_paredes::detectar_contornos_de_paredes;
use crate::geometria::{
    PontoPlanta, area_com_sinal, area_poligono, perimetro_poligono, poligono_convexo,
    poligono_simples,
};
use crate::id::Id;
use crate::projeto::{Projeto, VistaProjeto};

/// Mil milímetros por metro, ao quadrado: mm² em um m².
const MM2_POR_M2: f64 = 1_000_000.0;

/// Tolerância numérica para comparações de limites de escada/rampa.
const EPS_LIMITE: f64 = 1e-9;

/// Fase de um elemento numa reforma: o que já existe, o que sai e o que entra. A interface
/// usa para mostrar demolir e construir em cores. No JSON: `"existente"`, `"demolir"`,
/// `"construir"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fase {
    /// Já está na obra e fica.
    #[default]
    Existente,
    /// Está na obra e será demolido.
    Demolir,
    /// Ainda não existe e será construído.
    Construir,
}

/// Pavimento da obra (`IfcBuildingStorey`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nivel {
    pub nome: String,
    /// Cota do piso acabado em relação ao zero da obra, em mm. Finita; pode ser negativa
    /// (subsolo).
    pub elevacao: f64,
    /// Altura do piso acabado ao piso do nível de cima, em mm (maior que zero).
    pub pe_direito: f64,
    /// Ordem de exibição.
    pub ordem: u32,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Cômodo: o espaço delimitado por um contorno na planta (`IfcSpace`). É o que recebe piso
/// e forro. Diferente do [`Ambiente`], que é o rótulo da marcenaria (rateio de custo),
/// embora um cômodo possa apontar para ele.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comodo {
    pub nome: String,
    pub nivel: Id<Nivel>,
    /// Ambiente da marcenaria a que o cômodo corresponde, se houver.
    pub ambiente: Option<Id<Ambiente>>,
    /// Contorno fechado na planta, em mm: o último ponto liga ao primeiro, sem repeti-lo no
    /// fim. Polígono simples, em qualquer sentido (ver
    /// [`poligono_simples`](crate::poligono_simples)).
    pub contorno: Vec<PontoPlanta>,
    /// `None`: vale o pé-direito do nível. Se houver, maior que zero.
    pub pe_direito: Option<f64>,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Comodo {
    /// Área do contorno em mm², calculada do contorno (nunca gravada).
    pub fn area(&self) -> f64 {
        area_poligono(&self.contorno)
    }

    /// Área do contorno em m².
    pub fn area_m2(&self) -> f64 {
        self.area() / MM2_POR_M2
    }

    /// Perímetro do contorno em mm, calculado do contorno.
    pub fn perimetro(&self) -> f64 {
        perimetro_poligono(&self.contorno)
    }
}

/// Revestimento de piso de um cômodo (`IfcCovering` do tipo `FLOORING`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piso {
    pub comodo: Id<Comodo>,
    /// Descrição livre, por exemplo "Porcelanato 90x90".
    pub acabamento: String,
    pub material: Option<Id<Material>>,
    /// Espessura em mm (não negativa).
    pub espessura: f64,
    /// `None`: o piso cobre o contorno do cômodo inteiro. `Some`: uma região, com as mesmas
    /// regras de polígono do cômodo. Pode sair do cômodo: o modelo não recusa (projeto antigo
    /// abre); quem cria a região confere e avisa (o leitor IFC).
    pub contorno: Option<Vec<PontoPlanta>>,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Forro de um cômodo (`IfcCovering` do tipo `CEILING`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Forro {
    pub comodo: Id<Comodo>,
    /// Descrição livre, por exemplo "Gesso liso".
    pub acabamento: String,
    pub material: Option<Id<Material>>,
    /// Do piso do nível até a face de baixo do forro, em mm (maior que zero). Com a
    /// espessura, não passa do pé-direito efetivo do cômodo: `altura + espessura <=
    /// pé-direito` (o forro não atravessa a laje).
    pub altura: f64,
    /// Espessura em mm (não negativa).
    pub espessura: f64,
    /// `None`: o contorno do cômodo inteiro; `Some`: uma região (ver [`Piso::contorno`]).
    pub contorno: Option<Vec<PontoPlanta>>,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Uma água (plano inclinado) de uma [`Cobertura`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agua {
    /// Índices de dois pontos consecutivos do contorno da cobertura: a beira baixa de onde
    /// a água sobe.
    pub aresta_baixa: (usize, usize),
    /// Caimento em porcentagem (5 a 100%). `None` significa "A DEFINIR" (desenha plana e
    /// entra na lista de pendências do caderno).
    pub caimento: Option<f64>,
}

/// Cobertura / telhado (`IfcRoof`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cobertura {
    pub nivel: Id<Nivel>,
    /// Contorno em planta da projeção principal da cobertura, em mm.
    pub contorno: Vec<PontoPlanta>,
    /// Águas planas da cobertura.
    pub aguas: Vec<Agua>,
    /// Beiral em mm (0 a 2000 mm).
    pub beiral: f64,
    /// Altura da platibanda em mm, se houver (100 a 3000 mm).
    pub platibanda: Option<f64>,
    pub material: Option<Id<Material>>,
    pub acabamento: String,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Cobertura {
    /// Área em projeção horizontal do contorno principal, em mm².
    pub fn area(&self) -> f64 {
        area_poligono(&self.contorno)
    }

    /// Índices das águas sem caimento definido (`caimento == None`), que entram na lista
    /// "A DEFINIR".
    pub fn aguas_a_definir(&self) -> Vec<usize> {
        self.aguas
            .iter()
            .enumerate()
            .filter_map(|(i, a)| a.caimento.is_none().then_some(i))
            .collect()
    }

    /// Índice, no contorno, da aresta de beiral `(a, b)` de uma água. `None` se os vértices não
    /// formam uma aresta do contorno.
    fn indice_da_aresta(&self, (a, b): (usize, usize)) -> Option<usize> {
        let n = self.contorno.len();
        if n < 3 || a >= n || b >= n {
            return None;
        }
        if b == (a + 1) % n {
            Some(a)
        } else if a == (b + 1) % n {
            Some(b)
        } else {
            None
        }
    }

    /// Reta da aresta `k` do contorno, com a normal apontando para dentro do contorno.
    fn lado_da_aresta(&self, k: usize) -> Option<LadoDaAresta> {
        let n = self.contorno.len();
        let a = *self.contorno.get(k)?;
        let b = *self.contorno.get((k + 1) % n)?;
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let comprimento = dx.hypot(dy);
        if comprimento <= 1e-9 {
            return None;
        }
        // Área com sinal: positiva no anti-horário. (`area_poligono` é em valor absoluto e não
        // serve para saber o sentido.)
        let sentido = if area_com_sinal(&self.contorno) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        Some(LadoDaAresta {
            origem: a,
            nx: -sentido * dy / comprimento,
            ny: sentido * dx / comprimento,
        })
    }

    /// Região em planta de uma água pelo esqueleto reto: o polígono dos pontos em que a altura desta
    /// água (caimento x distância à sua aresta de beiral) não passa da altura de nenhuma outra. As
    /// divisas entre as regiões são as cumeeiras e os rincões, e nelas as duas águas têm a mesma
    /// altura (S5: com caimentos diferentes a divisa não é a das distâncias iguais). É a mesma região
    /// para o 3D, o corte, a fachada e o IFC. `None` se o índice não existir ou a aresta de beiral não
    /// for do contorno.
    pub fn regiao_da_agua(&self, indice: usize) -> Option<Vec<PontoPlanta>> {
        let agua = self.aguas.get(indice)?;
        let k = self.indice_da_aresta(agua.aresta_baixa)?;
        let minha = self.lado_da_aresta(k)?;
        let mut regiao = self.contorno.clone();
        for (j, outra) in self.aguas.iter().enumerate() {
            if j == indice {
                continue;
            }
            let Some(kj) = self.indice_da_aresta(outra.aresta_baixa) else {
                continue;
            };
            if kj == k {
                continue;
            }
            let outro = self.lado_da_aresta(kj)?;
            // Com os dois caimentos definidos, a divisa é onde as alturas são iguais. Se uma das
            // duas não tem caimento, vale a divisa pelas distâncias, como antes (ver `Agua::caimento`).
            let (fator_minha, fator_outra) = match (agua.caimento, outra.caimento) {
                (Some(cm), Some(co)) => (cm, co),
                _ => (1.0, 1.0),
            };
            // Fica onde a altura desta água não passa da altura da outra: c_j d_j - c_i d_i >= 0.
            regiao = recortar_semiplano(&regiao, |p| {
                fator_outra * outro.distancia(p) - fator_minha * minha.distancia(p)
            });
        }
        Some(regiao)
    }

    /// Distância perpendicular máxima, em mm, da aresta de beiral de uma água até o ponto mais
    /// alto da região dessa água (a cumeeira ou o rincão). Água única: o contorno inteiro.
    pub fn distancia_maxima_da_agua(&self, indice: usize) -> Option<f64> {
        let k = self.indice_da_aresta(self.aguas.get(indice)?.aresta_baixa)?;
        let minha = self.lado_da_aresta(k)?;
        let regiao = self.regiao_da_agua(indice)?;
        Some(
            regiao
                .iter()
                .map(|p| minha.distancia(*p))
                .fold(0.0_f64, f64::max),
        )
    }

    /// Altura, em mm, da superfície da água `indice` no ponto `p` do plano: `caimento` vezes a
    /// distância de `p` à aresta de beiral da água. Vale no plano todo; quem decide se `p` está na
    /// região da água é o chamador (ver [`Cobertura::regiao_da_agua`]). `None` se o índice não
    /// existir, a aresta de beiral não for do contorno ou a água não tiver caimento.
    pub fn altura_da_agua_em(&self, indice: usize, p: PontoPlanta) -> Option<f64> {
        let agua = self.aguas.get(indice)?;
        let caimento = agua.caimento?;
        let k = self.indice_da_aresta(agua.aresta_baixa)?;
        let minha = self.lado_da_aresta(k)?;
        Some(minha.distancia(p) * caimento / 100.0)
    }

    /// Altura de subida de uma água em mm (`distancia_maxima * caimento / 100.0`). Retorna
    /// `None` se o índice não existir ou se a água não tiver caimento definido.
    pub fn altura_da_agua(&self, indice: usize) -> Option<f64> {
        let caimento = self.aguas.get(indice)?.caimento?;
        let dist = self.distancia_maxima_da_agua(indice)?;
        Some(dist * caimento / 100.0)
    }

    /// Altura máxima (cumeeira) entre todas as águas com caimento definido, em mm. Retorna
    /// `0.0` se nenhuma água tiver caimento (cobertura plana).
    pub fn altura_cumeeira(&self) -> f64 {
        (0..self.aguas.len())
            .filter_map(|i| self.altura_da_agua(i))
            .fold(0.0_f64, f64::max)
    }

    /// Telhado com 2 ou mais águas sobre contorno não convexo (S1). O esqueleto reto aqui só vale
    /// em polígono convexo: esse caso é recusado na transação e, num arquivo antigo, sai como laje
    /// plana na base, com a espessura do telhado, e com aviso. Nenhuma inclinação é inventada.
    pub fn contorno_nao_convexo_com_varias_aguas(&self) -> bool {
        self.aguas.len() >= 2 && !poligono_convexo(&self.contorno)
    }

    /// Normal horizontal, para dentro do contorno, da aresta de beiral da água `indice`: a mesma reta
    /// que [`Cobertura::regiao_da_agua`] e [`Cobertura::altura_da_agua_em`] usam. `None` nos mesmos
    /// casos que `regiao_da_agua`.
    pub fn normal_da_agua(&self, indice: usize) -> Option<(f64, f64)> {
        let agua = self.aguas.get(indice)?;
        let k = self.indice_da_aresta(agua.aresta_baixa)?;
        let lado = self.lado_da_aresta(k)?;
        Some((lado.nx, lado.ny))
    }
}

/// Reta de uma aresta de beiral, com a normal para dentro do contorno.
struct LadoDaAresta {
    origem: PontoPlanta,
    nx: f64,
    ny: f64,
}

impl LadoDaAresta {
    /// Distância com sinal de `p` a esta reta, em mm: positiva para dentro do contorno.
    fn distancia(&self, p: PontoPlanta) -> f64 {
        self.nx * (p.x - self.origem.x) + self.ny * (p.y - self.origem.y)
    }
}

/// Recorta um polígono pelo semiplano `valor >= 0` (Sutherland-Hodgman, com `valor` linear).
fn recortar_semiplano(
    poligono: &[PontoPlanta],
    valor: impl Fn(PontoPlanta) -> f64,
) -> Vec<PontoPlanta> {
    let n = poligono.len();
    let mut saida = Vec::with_capacity(n + 2);
    for i in 0..n {
        let atual = poligono[i];
        let proximo = poligono[(i + 1) % n];
        let va = valor(atual);
        let vb = valor(proximo);
        if va >= 0.0 {
            saida.push(atual);
        }
        // Interseção só quando a aresta cruza a reta de verdade (sinais estritamente opostos):
        // vértice sobre a reta já entra como ele mesmo, sem duplicar.
        if (va > 0.0 && vb < 0.0) || (va < 0.0 && vb > 0.0) {
            let t = va / (va - vb);
            saida.push(PontoPlanta::novo(
                atual.x + t * (proximo.x - atual.x),
                atual.y + t * (proximo.y - atual.y),
            ));
        }
    }
    saida
}

/// Traçado em planta de uma [`Escada`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum CaminhoDaEscada {
    Reta {
        inicio: PontoPlanta,
        fim: PontoPlanta,
    },
    EmL {
        inicio: PontoPlanta,
        canto: PontoPlanta,
        fim: PontoPlanta,
        /// Comprimento do patamar de canto, em mm (600 a 5000 mm).
        patamar: f64,
    },
    EmU {
        inicio: PontoPlanta,
        canto1: PontoPlanta,
        canto2: PontoPlanta,
        fim: PontoPlanta,
        /// Profundidade do patamar intermediário, em mm (600 a 5000 mm).
        patamar: f64,
    },
}

impl CaminhoDaEscada {
    /// Comprimento útil em planta (excluindo o patamar nos trechos em L e em U), em mm.
    pub fn comprimento_util(&self) -> f64 {
        match self {
            CaminhoDaEscada::Reta { inicio, fim } => distancia_planta(*inicio, *fim),
            CaminhoDaEscada::EmL {
                inicio,
                canto,
                fim,
                patamar,
            } => (distancia_planta(*inicio, *canto) + distancia_planta(*canto, *fim) - *patamar)
                .max(0.0),
            CaminhoDaEscada::EmU {
                inicio,
                canto1,
                canto2,
                fim,
                patamar,
            } => (distancia_planta(*inicio, *canto1) + distancia_planta(*canto2, *fim) - *patamar)
                .max(0.0),
        }
    }

    /// Lances úteis do eixo, na ordem de subida, sem o patamar (B1). Em L e em U, o lance que chega
    /// ao patamar perde `patamar / 2` no fim e o que sai dele perde `patamar / 2` no começo. A soma
    /// dos comprimentos é [`comprimento_util`](Self::comprimento_util): é sobre estes lances que os
    /// degraus são distribuídos, no piso calculado.
    pub fn trechos_uteis(&self) -> Vec<(PontoPlanta, PontoPlanta)> {
        match *self {
            CaminhoDaEscada::Reta { inicio, fim } => vec![(inicio, fim)],
            CaminhoDaEscada::EmL {
                inicio,
                canto,
                fim,
                patamar,
            } => {
                let meio = patamar / 2.0;
                vec![
                    (inicio, em_direcao(canto, inicio, meio)),
                    (em_direcao(canto, fim, meio), fim),
                ]
            }
            CaminhoDaEscada::EmU {
                inicio,
                canto1,
                canto2,
                fim,
                patamar,
            } => {
                let meio = patamar / 2.0;
                vec![
                    (inicio, em_direcao(canto1, inicio, meio)),
                    (em_direcao(canto2, fim, meio), fim),
                ]
            }
        }
    }

    /// Todos os vértices do eixo em planta, na ordem de subida.
    pub fn pontos(&self) -> Vec<PontoPlanta> {
        match *self {
            CaminhoDaEscada::Reta { inicio, fim } => vec![inicio, fim],
            CaminhoDaEscada::EmL {
                inicio, canto, fim, ..
            } => vec![inicio, canto, fim],
            CaminhoDaEscada::EmU {
                inicio,
                canto1,
                canto2,
                fim,
                ..
            } => vec![inicio, canto1, canto2, fim],
        }
    }
}

fn distancia_planta(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// Distância de `p` à reta que passa por `a` e `b` (mm; `a != b`).
fn distancia_a_reta(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp = dx.hypot(dy);
    ((p.x - a.x) * dy - (p.y - a.y) * dx).abs() / comp
}

/// Recua cada aresta do contorno (anti-horário, o interior à esquerda) para a face interna da parede
/// que ela segue: `espessura / 2` para dentro, e cada vértice é a interseção das duas retas recuadas
/// vizinhas. Aresta sem parede (não deveria acontecer) fica no eixo. Se o resultado não é um polígono
/// simples (cômodo estreito demais para a espessura), volta o contorno do eixo.
fn recuar_para_as_faces(
    contorno: &[PontoPlanta],
    paredes: &[(PontoPlanta, PontoPlanta, f64)],
) -> Vec<PontoPlanta> {
    let n = contorno.len();
    // Meia espessura de cada aresta, pela parede mais próxima que tem a mesma reta.
    let meias: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = (contorno[i], contorno[(i + 1) % n]);
            let meio = PontoPlanta::novo((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
            paredes
                .iter()
                .filter(|&&(pa, pb, _)| {
                    distancia_a_reta(a, pa, pb) < 1.0 && distancia_a_reta(b, pa, pb) < 1.0
                })
                .min_by(|x, y| {
                    distancia_a_reta(meio, x.0, x.1).total_cmp(&distancia_a_reta(meio, y.0, y.1))
                })
                .map_or(0.0, |&(_, _, e)| e * 0.5)
        })
        .collect();
    // Reta recuada de cada aresta: ponto de partida e direção.
    let retas: Vec<(PontoPlanta, (f64, f64))> = (0..n)
        .map(|i| {
            let (a, b) = (contorno[i], contorno[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let comp = dx.hypot(dy).max(f64::MIN_POSITIVE);
            // Esquerda da direção (interior do contorno anti-horário).
            let (nx, ny) = (-dy / comp, dx / comp);
            let h = meias[i];
            (PontoPlanta::novo(a.x + nx * h, a.y + ny * h), (dx, dy))
        })
        .collect();
    let mut recuado = Vec::with_capacity(n);
    for i in 0..n {
        let (q1, d1) = retas[(i + n - 1) % n];
        let (q2, d2) = retas[i];
        let cruz = d1.0 * d2.1 - d1.1 * d2.0;
        if cruz.abs() <= 1e-12 * d1.0.hypot(d1.1) * d2.0.hypot(d2.1) {
            // Arestas paralelas (sem vértice de canto): o começo da aresta recuada.
            recuado.push(q2);
            continue;
        }
        let t = ((q2.x - q1.x) * d2.1 - (q2.y - q1.y) * d2.0) / cruz;
        recuado.push(PontoPlanta::novo(q1.x + d1.0 * t, q1.y + d1.1 * t));
    }
    if recuado.len() >= 3 && poligono_simples(&recuado).is_ok() && area_poligono(&recuado) > 0.0 {
        recuado
    } else {
        contorno.to_vec()
    }
}

/// Ponto a `distancia` mm de `de` na direção de `para` (o próprio `de` se os dois coincidem).
fn em_direcao(de: PontoPlanta, para: PontoPlanta, distancia: f64) -> PontoPlanta {
    let comp = distancia_planta(de, para);
    if comp <= 1e-9 {
        return de;
    }
    let t = distancia / comp;
    PontoPlanta::novo(de.x + (para.x - de.x) * t, de.y + (para.y - de.y) * t)
}

/// Se o elemento de circulação vertical é escada ou rampa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoDeEscada {
    Escada,
    /// Rampa ignora `degraus` nos cálculos e na representação.
    Rampa,
}

/// Escada ou rampa ligando dois níveis (`IfcStair` / `IfcRamp`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Escada {
    pub nivel_saida: Id<Nivel>,
    pub nivel_chegada: Id<Nivel>,
    pub caminho: CaminhoDaEscada,
    /// Largura útil em mm (600 a 5000 mm).
    pub largura: f64,
    /// Quantidade de espelhos/degraus (2 a 60). Ignorado quando `tipo == TipoDeEscada::Rampa`.
    pub degraus: u32,
    pub tipo: TipoDeEscada,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Aviso ergonômico ou normativo de uma escada/rampa (não impede salvar o modelo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AvisoEscada {
    /// Fórmula de Blondel (`2 * espelho + piso`) fora da faixa de 630 a 650 mm.
    BlondelForaDaFaixa { valor: f64 },
    /// Espelho acima de 180 mm.
    EspelhoAlto { espelho: f64 },
    /// Piso (profundidade do degrau) abaixo de 280 mm.
    PisoCurto { piso: f64 },
    /// Inclinação da rampa acima de 8,33%.
    RampaIngreme { inclinacao_percentual: f64 },
}

/// Resultado puro dos cálculos geométricos e normativos de uma escada ou rampa.
#[derive(Clone, Debug, PartialEq)]
pub struct CalculoEscada {
    pub desnivel: f64,
    pub comprimento_util: f64,
    /// `None` para rampa.
    pub espelho: Option<f64>,
    /// `None` para rampa.
    pub piso: Option<f64>,
    pub inclinacao_percentual: f64,
    pub avisos: Vec<AvisoEscada>,
}

/// Calcula espelho, piso, inclinação e avisos normativos de uma escada ou rampa a partir
/// das elevações dos níveis de saída e chegada (em mm).
pub fn calcular_escada(
    escada: &Escada,
    elevacao_saida: f64,
    elevacao_chegada: f64,
) -> CalculoEscada {
    let desnivel = (elevacao_chegada - elevacao_saida).max(0.0);
    let comprimento_util = escada.caminho.comprimento_util();
    let inclinacao_percentual = if comprimento_util > 1e-9 {
        (desnivel / comprimento_util) * 100.0
    } else {
        0.0
    };
    let mut avisos = Vec::new();

    match escada.tipo {
        TipoDeEscada::Escada => {
            let degraus = escada.degraus.max(2) as f64;
            let espelho = desnivel / degraus;
            let piso = comprimento_util / (degraus - 1.0);
            let blondel = 2.0 * espelho + piso;
            if !(630.0 - EPS_LIMITE..=650.0 + EPS_LIMITE).contains(&blondel) {
                avisos.push(AvisoEscada::BlondelForaDaFaixa { valor: blondel });
            }
            if espelho > 180.0 + EPS_LIMITE {
                avisos.push(AvisoEscada::EspelhoAlto { espelho });
            }
            if piso < 280.0 - EPS_LIMITE {
                avisos.push(AvisoEscada::PisoCurto { piso });
            }
            CalculoEscada {
                desnivel,
                comprimento_util,
                espelho: Some(espelho),
                piso: Some(piso),
                inclinacao_percentual,
                avisos,
            }
        }
        TipoDeEscada::Rampa => {
            if inclinacao_percentual > 8.33 + EPS_LIMITE {
                avisos.push(AvisoEscada::RampaIngreme {
                    inclinacao_percentual,
                });
            }
            CalculoEscada {
                desnivel,
                comprimento_util,
                espelho: None,
                piso: None,
                inclinacao_percentual,
                avisos,
            }
        }
    }
}

impl VistaProjeto<'_> {
    /// Pé-direito efetivo do cômodo, em mm: o próprio, ou o do nível. `None` se o cômodo (ou
    /// o nível dele) não existe.
    pub fn pe_direito_efetivo(self, comodo: Id<Comodo>) -> Option<f64> {
        let c = self.obter(comodo)?;
        match c.pe_direito {
            Some(p) => Some(p),
            None => self.obter(c.nivel).map(|n| n.pe_direito),
        }
    }

    /// Próximo nível imediatamente acima de `nivel` pela `elevacao`. Desempata por `ordem` e
    /// depois pelo identificador. Retorna `None` se `nivel` não existe ou já é o mais alto.
    pub fn nivel_de_cima(self, nivel: Id<Nivel>) -> Option<Id<Nivel>> {
        let atual = self.obter(nivel)?;
        self.niveis()
            .iter()
            .filter(|(id, n)| *id != nivel && n.elevacao > atual.elevacao)
            .min_by(|(id_a, a), (id_b, b)| {
                a.elevacao
                    .total_cmp(&b.elevacao)
                    .then_with(|| a.ordem.cmp(&b.ordem))
                    .then_with(|| id_a.cmp(id_b))
            })
            .map(|(id, _)| id)
    }

    /// Calcula espelho, piso, inclinação e avisos de uma escada/rampa existente no projeto.
    pub fn calcular_escada(self, escada: Id<Escada>) -> Option<CalculoEscada> {
        let e = self.obter(escada)?;
        let saida = self.obter(e.nivel_saida)?;
        let chegada = self.obter(e.nivel_chegada)?;
        Some(calcular_escada(e, saida.elevacao, chegada.elevacao))
    }

    /// Área efetiva do piso em mm²: a da região própria, ou a do cômodo inteiro. `None` se o
    /// piso ou o cômodo não existe.
    pub fn area_efetiva_piso(self, piso: Id<Piso>) -> Option<f64> {
        let p = self.obter(piso)?;
        self.area_da_regiao(p.comodo, p.contorno.as_deref())
    }

    /// Área efetiva do forro em mm²: a da região própria, ou a do cômodo inteiro.
    pub fn area_efetiva_forro(self, forro: Id<Forro>) -> Option<f64> {
        let f = self.obter(forro)?;
        self.area_da_regiao(f.comodo, f.contorno.as_deref())
    }

    fn area_da_regiao(self, comodo: Id<Comodo>, regiao: Option<&[PontoPlanta]>) -> Option<f64> {
        let c = self.obter(comodo)?;
        Some(area_poligono(regiao.unwrap_or(&c.contorno)))
    }

    /// Detecta os contornos fechados de cômodos delimitados pelas paredes ativas
    /// (`fase != Fase::Demolir`) de um [`Ambiente`].
    ///
    /// Só entram as paredes do nível do ambiente (o efetivo da parede: o próprio, ou o do ambiente, e
    /// sem nível o mais baixo do projeto): a parede de outro pavimento não divide o cômodo. O contorno
    /// sai da face interna das paredes (recuado meia espessura para dentro), não do eixo.
    pub fn detectar_contornos_de_ambiente(self, ambiente: Id<Ambiente>) -> Vec<Vec<PontoPlanta>> {
        let Some(amb) = self.obter(ambiente) else {
            return Vec::new();
        };
        let mais_baixo = self.nivel_mais_baixo();
        let nivel_do_ambiente = amb.nivel.or(mais_baixo);
        let paredes: Vec<(PontoPlanta, PontoPlanta, f64)> = self
            .paredes()
            .iter()
            .filter(|(_, p)| {
                p.ambiente == ambiente
                    && p.fase != Fase::Demolir
                    && self.nivel_da_parede(p).or(mais_baixo) == nivel_do_ambiente
            })
            .map(|(_, p)| (p.inicio, p.fim, p.espessura))
            .collect();
        let segmentos: Vec<(PontoPlanta, PontoPlanta)> =
            paredes.iter().map(|&(a, b, _)| (a, b)).collect();
        detectar_contornos_de_paredes(&segmentos)
            .into_iter()
            .map(|c| recuar_para_as_faces(&c, &paredes))
            .collect()
    }

    /// Nível efetivo da parede: o próprio [`Parede::nivel`] ou, se `None`, o do seu
    /// [`Ambiente`]. `None` se a parede (ou o ambiente) não existir ou estiver no nível
    /// implícito.
    pub fn nivel_efetivo_parede(self, parede: Id<Parede>) -> Option<Id<Nivel>> {
        let p = self.obter(parede)?;
        self.nivel_da_parede(p)
    }

    /// Nível efetivo de uma [`Parede`] (próprio ou herdado do ambiente).
    pub fn nivel_da_parede(self, parede: &Parede) -> Option<Id<Nivel>> {
        parede
            .nivel
            .or_else(|| self.obter(parede.ambiente).and_then(|a| a.nivel))
    }

    /// O nível mais baixo do projeto: a menor cota e, no empate, a menor ordem. É o nível do que não
    /// tem nível (S3 e T5): a parede sem nível cai nele na planta, no corte, no 3D e no IFC. `None`
    /// se o projeto não tem níveis.
    pub fn nivel_mais_baixo(self) -> Option<Id<Nivel>> {
        self.niveis()
            .iter()
            .min_by(|(_, a), (_, b)| {
                a.elevacao
                    .total_cmp(&b.elevacao)
                    .then(a.ordem.cmp(&b.ordem))
            })
            .map(|(id, _)| id)
    }
}

impl Projeto {
    /// Pé-direito efetivo do cômodo, em mm (ver [`VistaProjeto::pe_direito_efetivo`]).
    pub fn pe_direito_efetivo(&self, comodo: Id<Comodo>) -> Option<f64> {
        self.vista().pe_direito_efetivo(comodo)
    }

    /// Próximo nível acima de `nivel` pela elevação (ver [`VistaProjeto::nivel_de_cima`]).
    pub fn nivel_de_cima(&self, nivel: Id<Nivel>) -> Option<Id<Nivel>> {
        self.vista().nivel_de_cima(nivel)
    }

    /// Cálculos e avisos de uma escada/rampa (ver [`VistaProjeto::calcular_escada`]).
    pub fn calcular_escada(&self, escada: Id<Escada>) -> Option<CalculoEscada> {
        self.vista().calcular_escada(escada)
    }

    /// Área efetiva do piso em mm² (ver [`VistaProjeto::area_efetiva_piso`]).
    pub fn area_efetiva_piso(&self, piso: Id<Piso>) -> Option<f64> {
        self.vista().area_efetiva_piso(piso)
    }

    /// Área efetiva do forro em mm² (ver [`VistaProjeto::area_efetiva_forro`]).
    pub fn area_efetiva_forro(&self, forro: Id<Forro>) -> Option<f64> {
        self.vista().area_efetiva_forro(forro)
    }

    /// Detecta os contornos fechados de cômodos pelas paredes de um [`Ambiente`] (ver
    /// [`VistaProjeto::detectar_contornos_de_ambiente`]).
    pub fn detectar_contornos_de_ambiente(&self, ambiente: Id<Ambiente>) -> Vec<Vec<PontoPlanta>> {
        self.vista().detectar_contornos_de_ambiente(ambiente)
    }

    /// Nível efetivo da parede (ver [`VistaProjeto::nivel_efetivo_parede`]).
    pub fn nivel_efetivo_parede(&self, parede: Id<Parede>) -> Option<Id<Nivel>> {
        self.vista().nivel_efetivo_parede(parede)
    }
}

/// Seção transversal de um [`Pilar`] na planta, em milímetros.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum PerfilPilar {
    /// Pilar retangular ou quadrado centrado em `centro`, com `largura` ao longo do eixo local X
    /// (rotacionado de `angulo_graus` no sentido anti-horário) e `profundidade` ao longo do Y local.
    Retangular {
        centro: PontoPlanta,
        largura: f64,
        profundidade: f64,
        #[serde(default)]
        angulo_graus: f64,
    },
    /// Pilar circular centrado em `centro`.
    Circular { centro: PontoPlanta, raio: f64 },
}

impl PerfilPilar {
    /// Centro da seção na planta, em mm.
    pub fn centro(&self) -> PontoPlanta {
        match *self {
            Self::Retangular { centro, .. } | Self::Circular { centro, .. } => centro,
        }
    }

    /// Área da seção transversal em mm².
    pub fn area(&self) -> f64 {
        match *self {
            Self::Retangular {
                largura,
                profundidade,
                ..
            } => largura * profundidade,
            Self::Circular { raio, .. } => std::f64::consts::PI * raio * raio,
        }
    }
}

/// Pilar estrutural da obra (`IfcColumn`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pilar {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub ambiente: Option<Id<Ambiente>>,
    pub material: Option<Id<Material>>,
    pub perfil: PerfilPilar,
    /// Cota da base do pilar em relação ao piso do nível, em mm (finita; padrão 0,0).
    pub elevacao_base: f64,
    /// Altura do pilar da base ao topo, em mm (maior que zero).
    pub altura: f64,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Pilar {
    /// Área da seção transversal em mm².
    pub fn area_secao(&self) -> f64 {
        self.perfil.area()
    }

    /// Volume bruto em mm³.
    pub fn volume(&self) -> f64 {
        self.area_secao() * self.altura
    }

    /// Os quatro cantos do pilar retangular na planta, ou `None` para pilar circular.
    pub fn cantos_retangulo(&self) -> Option<[PontoPlanta; 4]> {
        let PerfilPilar::Retangular {
            centro,
            largura,
            profundidade,
            angulo_graus,
        } = self.perfil
        else {
            return None;
        };
        let rad = angulo_graus.to_radians();
        let (s, c) = rad.sin_cos();
        let ml = largura * 0.5;
        let mp = profundidade * 0.5;
        let locais = [(-ml, -mp), (ml, -mp), (ml, mp), (-ml, mp)];
        Some(locais.map(|(lx, ly)| {
            PontoPlanta::novo(centro.x + lx * c - ly * s, centro.y + lx * s + ly * c)
        }))
    }
}

/// Viga estrutural da obra (`IfcBeam`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viga {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub ambiente: Option<Id<Ambiente>>,
    pub material: Option<Id<Material>>,
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    /// Largura da seção transversal em planta, em mm (maior que zero).
    pub largura: f64,
    /// Altura da seção transversal na vertical, em mm (maior que zero).
    pub altura: f64,
    /// Cota da face inferior da viga em relação ao piso do nível, em mm (finita).
    pub elevacao_base: f64,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Viga {
    /// Comprimento do eixo da viga em planta, em mm.
    pub fn comprimento(&self) -> f64 {
        (self.fim.x - self.inicio.x).hypot(self.fim.y - self.inicio.y)
    }

    /// Volume bruto em mm³.
    pub fn volume(&self) -> f64 {
        self.comprimento() * self.largura * self.altura
    }

    /// Os quatro cantos da projeção em planta da viga.
    pub fn cantos_planta(&self) -> Option<[PontoPlanta; 4]> {
        let dx = self.fim.x - self.inicio.x;
        let dy = self.fim.y - self.inicio.y;
        let comp = dx.hypot(dy);
        if comp <= crate::geometria::TOLERANCIA_POLIGONO {
            return None;
        }
        let nx = -dy / comp * (self.largura * 0.5);
        let ny = dx / comp * (self.largura * 0.5);
        Some([
            PontoPlanta::novo(self.inicio.x - nx, self.inicio.y - ny),
            PontoPlanta::novo(self.fim.x - nx, self.fim.y - ny),
            PontoPlanta::novo(self.fim.x + nx, self.fim.y + ny),
            PontoPlanta::novo(self.inicio.x + nx, self.inicio.y + ny),
        ])
    }
}

/// Laje estrutural da obra (`IfcSlab`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laje {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub ambiente: Option<Id<Ambiente>>,
    pub material: Option<Id<Material>>,
    /// Contorno externo fechado na planta, em mm (polígono simples).
    pub contorno: Vec<PontoPlanta>,
    /// Aberturas internas (furos, caixas de escada, shafts) na planta, cada uma como polígono
    /// simples. Omitido do JSON quando vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aberturas: Vec<Vec<PontoPlanta>>,
    /// Cota da face superior da laje em relação ao piso do nível, em mm (finita; ex.: 0,0 para laje
    /// do pavimento ou `pe_direito` para laje de cobertura do nível).
    pub elevacao_topo: f64,
    /// Espessura da laje para baixo a partir de `elevacao_topo`, em mm (maior que zero).
    pub espessura: f64,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Espessura mínima de laje, em mm (briefing D4: 80 a 400 mm, limites incluídos).
pub const ESPESSURA_LAJE_MIN_MM: f64 = 80.0;
/// Espessura máxima de laje, em mm.
pub const ESPESSURA_LAJE_MAX_MM: f64 = 400.0;

/// Vãos (aberturas) de uma laje, no máximo na criação e na edição pelo usuário (`Projeto::transacao`)
/// e na conversão de IFC (laje com mais vãos vai para referência). Abrir arquivo não tem esse teto
/// (R1): um arquivo com mais vãos abre, confere e regrava; a comparação de pares de vãos é
/// pré-filtrada pela caixa envolvente.
pub const MAX_ABERTURAS_POR_LAJE: usize = 256;

impl Laje {
    /// A espessura está em 80 a 400 mm (limites incluídos). Vale na criação; a validação geral
    /// do projeto só exige espessura positiva, para não recusar um arquivo antigo.
    pub fn espessura_na_faixa(&self) -> bool {
        (ESPESSURA_LAJE_MIN_MM..=ESPESSURA_LAJE_MAX_MM).contains(&self.espessura)
    }

    /// Área líquida em planta em mm² (contorno externo menos aberturas internas).
    pub fn area(&self) -> f64 {
        let bruta = area_poligono(&self.contorno);
        let furos: f64 = self.aberturas.iter().map(|a| area_poligono(a)).sum();
        (bruta - furos).max(0.0)
    }

    /// Área líquida em m².
    pub fn area_m2(&self) -> f64 {
        self.area() / MM2_POR_M2
    }

    /// Volume líquido em mm³.
    pub fn volume(&self) -> f64 {
        self.area() * self.espessura
    }
}

/// Tipo de ponto técnico (elétrico, hidráulico, gás, ar-condicionado, dados ou TV).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoDePonto {
    TomadaBaixa,
    TomadaMedia,
    TomadaAlta,
    TomadaDeUsoEspecifico,
    Interruptor,
    InterruptorParalelo,
    LuzDeTeto,
    LuzDeParede,
    Arandela,
    AguaFria,
    AguaQuente,
    Esgoto,
    Ralo,
    Gas,
    ArCondicionado,
    Dados,
    Tv,
}

impl TipoDePonto {
    /// Sigla curta usada em símbolos 2D e quadros.
    pub const fn sigla(self) -> &'static str {
        match self {
            TipoDePonto::TomadaBaixa => "TB",
            TipoDePonto::TomadaMedia => "TM",
            TipoDePonto::TomadaAlta => "TA",
            TipoDePonto::TomadaDeUsoEspecifico => "TUE",
            TipoDePonto::Interruptor => "S",
            TipoDePonto::InterruptorParalelo => "S3",
            TipoDePonto::LuzDeTeto => "LT",
            TipoDePonto::LuzDeParede => "LP",
            TipoDePonto::Arandela => "AR",
            TipoDePonto::AguaFria => "AF",
            TipoDePonto::AguaQuente => "AQ",
            TipoDePonto::Esgoto => "ESG",
            TipoDePonto::Ralo => "RL",
            TipoDePonto::Gas => "GAS",
            TipoDePonto::ArCondicionado => "AC",
            TipoDePonto::Dados => "DD",
            TipoDePonto::Tv => "TV",
        }
    }

    /// Nome legível em português.
    pub const fn nome(self) -> &'static str {
        match self {
            TipoDePonto::TomadaBaixa => "Tomada baixa",
            TipoDePonto::TomadaMedia => "Tomada média",
            TipoDePonto::TomadaAlta => "Tomada alta",
            TipoDePonto::TomadaDeUsoEspecifico => "Tomada de uso específico",
            TipoDePonto::Interruptor => "Interruptor",
            TipoDePonto::InterruptorParalelo => "Interruptor paralelo",
            TipoDePonto::LuzDeTeto => "Ponto de luz no teto",
            TipoDePonto::LuzDeParede => "Ponto de luz na parede",
            TipoDePonto::Arandela => "Arandela",
            TipoDePonto::AguaFria => "Água fria",
            TipoDePonto::AguaQuente => "Água quente",
            TipoDePonto::Esgoto => "Esgoto",
            TipoDePonto::Ralo => "Ralo",
            TipoDePonto::Gas => "Gás",
            TipoDePonto::ArCondicionado => "Ar-condicionado",
            TipoDePonto::Dados => "Dados",
            TipoDePonto::Tv => "TV",
        }
    }
}

/// Onde um [`Ponto`] está apoiado (parede, forro ou piso de um cômodo).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ApoioDoPonto {
    /// Apoiado numa parede, a `posicao` mm do início ao longo do eixo.
    Parede {
        parede: Id<Parede>,
        posicao: f64,
        lado_referencia: bool,
    },
    /// Apoiado no forro de um cômodo, em coordenadas em planta (mm).
    Forro {
        comodo: Id<Comodo>,
        ponto: PontoPlanta,
    },
    /// Apoiado no piso de um cômodo, em coordenadas em planta (mm).
    Piso {
        comodo: Id<Comodo>,
        ponto: PontoPlanta,
    },
}

/// Ponto de instalação (elétrica, hidráulica, gás, ar-condicionado, dados ou TV).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ponto {
    pub tipo: TipoDePonto,
    pub apoio: ApoioDoPonto,
    /// Altura em mm acima do piso do nível. `None` significa "A DEFINIR" (nunca é preenchida
    /// automaticamente).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altura: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circuito: Option<String>,
    #[serde(default)]
    pub observacao: String,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Verifica se `ponto` está dentro (ou sobre a borda, com tolerância de 1e-3 mm) de `contorno`.
pub fn ponto_no_poligono(ponto: PontoPlanta, contorno: &[PontoPlanta]) -> bool {
    let n = contorno.len();
    if n < 3 {
        return false;
    }
    const TOL: f64 = 1e-3;
    // Primeiro verifica se está sobre alguma aresta.
    for i in 0..n {
        let a = contorno[i];
        let b = contorno[(i + 1) % n];
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let comp2 = dx * dx + dy * dy;
        if comp2 <= 1e-12 {
            if (ponto.x - a.x).hypot(ponto.y - a.y) <= TOL {
                return true;
            }
            continue;
        }
        let t = ((ponto.x - a.x) * dx + (ponto.y - a.y) * dy) / comp2;
        if (-1e-6..=1.0 + 1e-6).contains(&t) {
            let tc = t.clamp(0.0, 1.0);
            let px = a.x + tc * dx;
            let py = a.y + tc * dy;
            if (ponto.x - px).hypot(ponto.y - py) <= TOL {
                return true;
            }
        }
    }
    // Ray-casting horizontal para +X.
    let mut dentro = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = contorno[i];
        let b = contorno[j];
        let cruza_y = (a.y > ponto.y) != (b.y > ponto.y);
        if cruza_y {
            let x_inter = a.x + (ponto.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if ponto.x < x_inter {
                dentro = !dentro;
            }
        }
        j = i;
    }
    dentro
}
