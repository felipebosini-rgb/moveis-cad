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

use crate::ambiente::{Ambiente, LadoReferencia, Parede};
use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::comodo_de_paredes::detectar_contornos_de_paredes;
use crate::geometria::{
    PontoPlanta, TOLERANCIA_POLIGONO, Transformacao, area_com_sinal, area_poligono,
    perimetro_poligono, poligono_convexo, poligono_simples,
};
use crate::id::Id;
use crate::livre::ObjetoLivre;
use crate::malha::ObjetoMalha;
use crate::movel::Movel;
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

/// Uma medida interna conferida na obra: as duas pontas de uma aresta do contorno interno do
/// cômodo. O valor medido é a distância entre elas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MedidaTravada {
    pub de: PontoPlanta,
    pub ate: PontoPlanta,
}

impl MedidaTravada {
    /// Distância entre as duas pontas, em mm.
    pub fn valor(&self) -> f64 {
        (self.ate.x - self.de.x).hypot(self.ate.y - self.de.y)
    }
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
    /// Medidas internas conferidas na obra (croqui). A trava só vale enquanto o contorno
    /// detectado das paredes tiver essa aresta. Quem mudou a parede sem passar pelo croqui deixa
    /// a trava vencida: a tela mostra "conferir". Por isso ela NÃO é validada contra o contorno.
    /// Ausente no JSON vale vazio, e vazio não é gravado.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub medidas_travadas: Vec<MedidaTravada>,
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

    /// Cópia da cobertura para a geometria de desenho (3D, corte, fachada, planta de cobertura e IFC).
    /// Decisão do Felipe, em 21/12/2026: a água sem caimento ("A DEFINIR") é desenhada como o 3D já
    /// fazia, com a média dos caimentos definidos das outras águas, em todas as vistas. Cada água sem
    /// caimento recebe essa média; sem nenhum caimento definido, a cópia é igual ao modelo e as águas
    /// saem planas. O modelo não muda: a água continua `None` aqui, e os rótulos, avisos e
    /// propriedades de "A DEFINIR" olham a cobertura original, nunca esta cópia.
    pub fn para_o_desenho(&self) -> Cobertura {
        let mut desenho = self.clone();
        let definidos: Vec<f64> = self.aguas.iter().filter_map(|a| a.caimento).collect();
        if definidos.is_empty() {
            return desenho;
        }
        let media = definidos.iter().sum::<f64>() / definidos.len() as f64;
        for agua in desenho.aguas.iter_mut().filter(|a| a.caimento.is_none()) {
            agua.caimento = Some(media);
        }
        desenho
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

    /// Contorno da cobertura já com o beiral: os pontos da aresta de beiral de alguma água descem
    /// para fora (`ponto_do_beiral`), e os cantos ficam na esquadria. É o polígono onde as águas
    /// são recortadas. Como ele é do próprio beiral, a aresta de cada água começa e termina na
    /// reta de beiral, e a divisa entre duas águas (espigão, rincão) pode chegar até ela num ponto
    /// diferente do canto do contorno quando os caimentos são diferentes (R2).
    ///
    /// Canto entre duas arestas com água: a esquadria. Se o canto agudo estiver longe demais (mais
    /// de 4 x `beiral`), ou as duas arestas forem colineares, entram os pontos de cada aresta pela
    /// normal (um chanfro, ou um ponto só). Canto de empena (sem água do outro lado): a normal da
    /// aresta com água. Sem água no canto: o próprio ponto. Se o resultado não é um polígono simples
    /// (ver o fim do corpo: a beira curta entre duas empenas que convergem para fora), refaz a conta
    /// por semiplanos, se o contorno cru é convexo; se nem assim sai simples, devolve o contorno cru.
    pub fn contorno_afastado(&self) -> Vec<PontoPlanta> {
        let n = self.contorno.len();
        let com_agua = |k: usize| {
            self.aguas
                .iter()
                .any(|a| self.indice_da_aresta(a.aresta_baixa) == Some(k))
        };
        let mut saida = Vec::with_capacity(n + 2);
        for v in 0..n {
            let anterior = (v + n - 1) % n;
            let eave_antes = com_agua(anterior);
            let eave_depois = com_agua(v);
            let p = self.contorno[v];
            if !eave_antes && !eave_depois {
                saida.push(p);
                continue;
            }
            if eave_antes != eave_depois {
                // Canto de empena: a aresta com água desce, e a empena continua na sua própria reta. O
                // ponto é a interseção da reta de beiral afastada com a reta da empena (se a empena é
                // perpendicular ao beiral, é a normal; se é oblíqua, o ponto anda ao longo dela).
                let (k, g) = if eave_antes {
                    (anterior, v)
                } else {
                    (v, anterior)
                };
                let Some(lado) = self.lado_da_aresta(k) else {
                    saida.push(p);
                    continue;
                };
                let ponto = self.ponto_do_canto_de_empena(p, &lado, g);
                saida.push(ponto.unwrap_or_else(|| {
                    PontoPlanta::novo(p.x - lado.nx * self.beiral, p.y - lado.ny * self.beiral)
                }));
                continue;
            }
            // Canto entre duas arestas com água.
            let (Some(a), Some(b)) = (self.lado_da_aresta(anterior), self.lado_da_aresta(v)) else {
                saida.push(p);
                continue;
            };
            saida.extend(self.cantos_entre_arestas(p, &a, &b));
        }
        // Causa real do polígono não simples: duas empenas que convergem para fora de uma beira curta
        // (ou uma empena mais curta que o beiral). Os pontos de empena se cruzam antes da reta de
        // beiral e trocam de ordem na saída, então as arestas se cruzam. Com o contorno cru convexo, a
        // conta é refeita por semiplanos, que não depende da ordem dos pontos. Se não der um polígono
        // simples, ou o contorno cru não é convexo (aí o S1 e o S6 já cuidam do caso), volta ao
        // contorno cru: última defesa.
        if poligono_simples(&saida).is_ok() {
            return saida;
        }
        let afastado = if poligono_convexo(&self.contorno) {
            self.contorno_afastado_por_semiplanos()
        } else {
            None
        };
        match afastado {
            Some(a) if poligono_simples(&a).is_ok() => a,
            _ => self.contorno.clone(),
        }
    }

    /// Ponto do canto de empena `p` entre a aresta `lado` (com água, beira) e a aresta `g` (sem água,
    /// empena crua): a interseção da reta de beiral com a reta da empena, se fica a até 4 x beiral de
    /// `p`. `None` se as retas são paralelas ou a interseção está longe demais: o caminho normal usa
    /// então a normal da beira, e a conta por semiplanos corta o canto (ver
    /// [`Cobertura::contorno_afastado_por_semiplanos`]).
    fn ponto_do_canto_de_empena(
        &self,
        p: PontoPlanta,
        lado: &LadoDaAresta,
        g: usize,
    ) -> Option<PontoPlanta> {
        let n = self.contorno.len();
        let (ga, gb) = (self.contorno[g], self.contorno[(g + 1) % n]);
        let (gx, gy) = (gb.x - ga.x, gb.y - ga.y);
        let ng = lado.nx * gx + lado.ny * gy;
        if ng.abs() < 1e-9 {
            return None;
        }
        // A reta de beiral: `lado.distancia(q) = -beiral`. Com q = p + t g, e distância(p) = 0.
        let t = -self.beiral / ng;
        let q = PontoPlanta::novo(p.x + t * gx, p.y + t * gy);
        (distancia_planta(q, p) <= 4.0 * self.beiral).then_some(q)
    }

    /// Contorno afastado de um contorno convexo por interseção de semiplanos. Começa por um quadrado
    /// grande (a caixa do contorno mais 10 x beiral + 1000 mm) e recorta por: (a) cada aresta do
    /// contorno cru, deslocada `beiral` para fora se a aresta é beira de alguma água, senão a reta
    /// crua (a empena); (b) cada chanfro que `cantos_entre_arestas` geraria entre duas águas, a reta
    /// pelos dois pontos das normais, mantendo o lado de dentro; (c) em cada canto beira/empena que o
    /// caminho normal limitaria (ver `ponto_do_canto_de_empena`), a reta perpendicular à beira pelo
    /// ponto da normal, mantendo o lado em que o contorno cru segue. Sem (c), o canto agudo deixa um
    /// espinho até a caixa. A saída sai no sentido do contorno cru.
    ///
    /// `None` se a região sai degenerada (menos de três vértices, ou sem área), ou se algum vértice
    /// cai a menos de 1 mm da borda da caixa (a conta não fechou): quem chama volta ao contorno cru.
    fn contorno_afastado_por_semiplanos(&self) -> Option<Vec<PontoPlanta>> {
        let n = self.contorno.len();
        let com_agua = |k: usize| {
            self.aguas
                .iter()
                .any(|a| self.indice_da_aresta(a.aresta_baixa) == Some(k))
        };
        let (x0, x1, y0, y1) = self.contorno.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |(x0, x1, y0, y1), p| (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y)),
        );
        let margem = 10.0 * self.beiral + 1000.0;
        let (x0, x1, y0, y1) = (x0 - margem, x1 + margem, y0 - margem, y1 + margem);
        let mut regiao = vec![
            PontoPlanta::novo(x0, y0),
            PontoPlanta::novo(x1, y0),
            PontoPlanta::novo(x1, y1),
            PontoPlanta::novo(x0, y1),
        ];
        // (a) Arestas: a beira sai `beiral` para fora, a empena fica na sua reta.
        for k in 0..n {
            let Some(lado) = self.lado_da_aresta(k) else {
                continue;
            };
            let recuo = if com_agua(k) { self.beiral } else { 0.0 };
            regiao = recortar_semiplano(&regiao, |p| lado.distancia(p) + recuo);
        }
        // (b) Chanfros: canto entre duas águas com a esquadria longe demais.
        let centro = PontoPlanta::novo(
            self.contorno.iter().map(|p| p.x).sum::<f64>() / n as f64,
            self.contorno.iter().map(|p| p.y).sum::<f64>() / n as f64,
        );
        for v in 0..n {
            let anterior = (v + n - 1) % n;
            if !(com_agua(anterior) && com_agua(v)) {
                continue;
            }
            let (Some(a), Some(b)) = (self.lado_da_aresta(anterior), self.lado_da_aresta(v)) else {
                continue;
            };
            let pontos = self.cantos_entre_arestas(self.contorno[v], &a, &b);
            let [pa, pb] = pontos[..] else {
                continue;
            };
            let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
            let comprimento = dx.hypot(dy);
            // O lado de dentro é o do centro do contorno (convexo: o centro está dentro).
            let sinal = (dx * (centro.y - pa.y) - dy * (centro.x - pa.x)).signum();
            if comprimento <= 1e-9 || sinal == 0.0 {
                continue;
            }
            regiao = recortar_semiplano(&regiao, |q| {
                sinal * (dx * (q.y - pa.y) - dy * (q.x - pa.x)) / comprimento
            });
        }
        // (c) Cantos beira/empena que o caminho normal limita: a beira afastada termina na normal do
        // vértice `p` (o ponto `N`), e a reta de corte passa por `N` perpendicular à beira, isto é, pelo
        // próprio `p`. Fica o lado em que a beira segue (o outro ponto da aresta de beira). Se algum
        // vértice cru ficasse do outro lado, o corte tiraria contorno: nesse caso não corta (é o caso
        // de beira colinear com a empena, em que o caminho normal já está certo).
        for v in 0..n {
            let anterior = (v + n - 1) % n;
            let (eave_antes, eave_depois) = (com_agua(anterior), com_agua(v));
            if eave_antes == eave_depois {
                continue;
            }
            let p = self.contorno[v];
            let (k, g, outro) = if eave_antes {
                (anterior, v, anterior)
            } else {
                (v, anterior, (v + 1) % n)
            };
            let Some(lado) = self.lado_da_aresta(k) else {
                continue;
            };
            if self.ponto_do_canto_de_empena(p, &lado, g).is_some() {
                continue;
            }
            let normal =
                PontoPlanta::novo(p.x - lado.nx * self.beiral, p.y - lado.ny * self.beiral);
            let (ex, ey) = (self.contorno[outro].x - p.x, self.contorno[outro].y - p.y);
            let comprimento = ex.hypot(ey);
            if comprimento <= 1e-9 {
                continue;
            }
            let fora = self
                .contorno
                .iter()
                .any(|c| ex * (c.x - p.x) + ey * (c.y - p.y) < -1e-6 * comprimento);
            if fora {
                continue;
            }
            regiao = recortar_semiplano(&regiao, |q| {
                (ex * (q.x - normal.x) + ey * (q.y - normal.y)) / comprimento
            });
        }
        // Garantia: um vértice colado na caixa é espinho que escapou. A conta não fechou.
        let na_borda = regiao
            .iter()
            .any(|q| q.x - x0 < 1.0 || x1 - q.x < 1.0 || q.y - y0 < 1.0 || y1 - q.y < 1.0);
        if na_borda {
            return None;
        }
        let mut saida = sem_repetidos(regiao);
        if saida.len() < 3 || area_com_sinal(&saida).abs() < 1e-6 {
            return None;
        }
        // O recorte sai no sentido anti-horário (a caixa é anti-horária); o contorno cru pode ser horário.
        if area_com_sinal(&self.contorno) < 0.0 {
            saida.reverse();
        }
        Some(saida)
    }

    /// Contorno com o beiral numa cobertura sem águas (laje plana): cada aresta sai `beiral` mm para
    /// fora, e cada canto segue a mesma regra do canto entre duas águas (esquadria, chanfro se o canto
    /// agudo passa de 4 x beiral). Sem beiral, é o próprio contorno. Usado pelo 3D, pelo corte, pela
    /// fachada e pelo IFC, para que as quatro vistas tenham o mesmo beiral.
    pub fn contorno_sem_aguas(&self) -> Vec<PontoPlanta> {
        // Vértices repetidos (aresta de comprimento zero) saem antes: ela não tem reta para afastar.
        let mut base: Vec<PontoPlanta> = Vec::with_capacity(self.contorno.len());
        for &p in &self.contorno {
            if base.last().is_none_or(|q| distancia_planta(*q, p) > 1e-6) {
                base.push(p);
            }
        }
        while base.len() > 1 && distancia_planta(base[0], base[base.len() - 1]) <= 1e-6 {
            base.pop();
        }
        let base = Cobertura {
            contorno: base,
            ..self.clone()
        };
        let n = base.contorno.len();
        let mut saida = Vec::with_capacity(n + 2);
        for v in 0..n {
            let p = base.contorno[v];
            let anterior = (v + n - 1) % n;
            let (Some(a), Some(b)) = (base.lado_da_aresta(anterior), base.lado_da_aresta(v)) else {
                saida.push(p);
                continue;
            };
            saida.extend(base.cantos_entre_arestas(p, &a, &b));
        }
        // Uma fenda mais estreita que 2 x beiral faz as duas paredes se cruzarem depois de afastadas, e
        // o polígono sai com arestas sobrepostas. Nesse caso, a laje fica no contorno cru (como no S1).
        if poligono_simples(&saida).is_err() {
            return self.contorno.clone();
        }
        saida
    }

    /// Contorno de desenho da cobertura, a mesma linha que o corte cruza e a fachada fecha:
    /// - telhado sem esqueleto (S1 ou S6, ver [`Cobertura::telhado_sem_esqueleto`]): o contorno cru,
    ///   laje plana na base;
    /// - sem águas: [`Cobertura::contorno_sem_aguas`] (beiral em todas as arestas);
    /// - com águas: [`Cobertura::contorno_afastado`] (o beiral já está nas regiões).
    pub fn contorno_de_desenho(&self) -> Vec<PontoPlanta> {
        if self.telhado_sem_esqueleto() {
            self.contorno.clone()
        } else if self.aguas.is_empty() {
            self.contorno_sem_aguas()
        } else {
            self.contorno_afastado()
        }
    }

    /// Os pontos do canto `p` entre a aresta `a` (que chega) e a `b` (que sai), ambas com o beiral
    /// para fora. Esquadria (interseção das duas retas afastadas) se ela fica a até 4 x beiral de `p`;
    /// senão, um chanfro com os dois pontos das normais. Arestas paralelas: o ponto da normal.
    fn cantos_entre_arestas(
        &self,
        p: PontoPlanta,
        a: &LadoDaAresta,
        b: &LadoDaAresta,
    ) -> Vec<PontoPlanta> {
        let normal_a = PontoPlanta::novo(p.x - a.nx * self.beiral, p.y - a.ny * self.beiral);
        let normal_b = PontoPlanta::novo(p.x - b.nx * self.beiral, p.y - b.ny * self.beiral);
        if distancia_planta(normal_a, normal_b) < 1e-6 {
            return vec![normal_a];
        }
        let c1 = a.nx * a.origem.x + a.ny * a.origem.y - self.beiral;
        let c2 = b.nx * b.origem.x + b.ny * b.origem.y - self.beiral;
        let det = a.nx * b.ny - a.ny * b.nx;
        let esquadria = if det.abs() < 1e-9 {
            None
        } else {
            Some(PontoPlanta::novo(
                (c1 * b.ny - a.ny * c2) / det,
                (a.nx * c2 - c1 * b.nx) / det,
            ))
        };
        match esquadria {
            Some(e) if distancia_planta(e, p) <= 4.0 * self.beiral => vec![e],
            _ => vec![normal_a, normal_b],
        }
    }

    /// Região em planta de uma água pelo esqueleto reto: o polígono dos pontos em que a altura desta
    /// água (caimento x distância à sua aresta de beiral) não passa da altura de nenhuma outra. A
    /// região é recortada do contorno já com o beiral ([`Cobertura::contorno_afastado`]), e a altura
    /// de cada ponto é a da sua própria água: `altura_da_agua_em`. Assim todo ponto da região fica no
    /// plano da água e a divisa é onde as duas alturas são iguais (S5). Por isso o canto do beiral é
    /// um ponto só para as duas águas (R2): a divisa chega à reta de beiral onde as alturas batem.
    /// É a mesma região para o 3D, o corte, a fachada e o IFC. `None` se o índice não existir ou a
    /// aresta de beiral não for do contorno.
    pub fn regiao_da_agua(&self, indice: usize) -> Option<Vec<PontoPlanta>> {
        let agua = self.aguas.get(indice)?;
        let k = self.indice_da_aresta(agua.aresta_baixa)?;
        let minha = self.lado_da_aresta(k)?;
        let mut regiao = self.contorno_afastado();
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
        Some(sem_repetidos(regiao))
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

    /// Beira que corta o contorno (S6): a reta da aresta de beiral de alguma água deixa um vértice do
    /// contorno cru do lado de fora (distância com sinal menor que -`TOLERANCIA_POLIGONO`, positiva para
    /// dentro: 1 µm de folga para o arredondamento, ver `geometria`).
    /// Então a beira não é o ponto mais baixo da água, e o esqueleto reto não vale. Um contorno
    /// convexo nunca tem isso, e a transação recusa o caso como o S1. Vale para qualquer número de
    /// águas; na prática, com uma só. Uma aresta de beiral que não é do contorno não conta.
    pub fn beira_corta_o_contorno(&self) -> bool {
        self.aguas.iter().any(|agua| {
            let Some(k) = self.indice_da_aresta(agua.aresta_baixa) else {
                return false;
            };
            let Some(lado) = self.lado_da_aresta(k) else {
                return false;
            };
            self.contorno
                .iter()
                .any(|&p| lado.distancia(p) < -TOLERANCIA_POLIGONO)
        })
    }

    /// Telhado sem esqueleto reto: S1 (2 ou mais águas sobre contorno não convexo) ou S6 (beira que
    /// corta o contorno). Esse telhado sai como laje plana no contorno cru, com a espessura do telhado,
    /// sem água, e com aviso. Nenhuma inclinação é inventada. É a regra que o 3D, o corte, as vistas,
    /// o caderno e o IFC usam.
    pub fn telhado_sem_esqueleto(&self) -> bool {
        self.contorno_nao_convexo_com_varias_aguas() || self.beira_corta_o_contorno()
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

    /// Posição em planta de um ponto `p` da região da água `indice`, com o beiral (I5). Só os pontos
    /// na aresta de beiral desta água descem para fora, `beiral` mm; os outros voltam iguais. Num canto
    /// do contorno, o ponto vai para a esquadria: a interseção das duas retas de beiral deslocadas para
    /// fora (a desta água e a da aresta vizinha do contorno), para que as águas vizinhas se encontrem no
    /// mesmo ponto. Só vale se a aresta vizinha também é beira baixa de alguma água (R1): no canto de uma
    /// empena, sem água do outro lado, o ponto segue a normal, para a empena não ficar torta. Esquadria
    /// longe demais (mais de 4 x `beiral`, canto agudo) ou quase colinear cai na normal da própria água.
    /// `None` nos mesmos casos que `normal_da_agua`.
    ///
    /// Usado por [`Cobertura::contorno_afastado`] para montar o contorno com o beiral. Com caimentos
    /// diferentes, o canto tem o mesmo (x, y) nas duas águas; a região não usa a altura desse canto
    /// (R2): ver `contorno_afastado` e o teste `r2_espigao_chega_a_reta_de_beiral_onde_as_alturas_batem`.
    pub fn ponto_do_beiral(&self, indice: usize, p: PontoPlanta) -> Option<PontoPlanta> {
        let agua = self.aguas.get(indice)?;
        let k = self.indice_da_aresta(agua.aresta_baixa)?;
        let minha = self.lado_da_aresta(k)?;
        if minha.distancia(p).abs() >= 1e-6 {
            return Some(p);
        }
        let pela_normal =
            PontoPlanta::novo(p.x - minha.nx * self.beiral, p.y - minha.ny * self.beiral);
        if self.beiral <= 1e-9 {
            return Some(pela_normal);
        }
        let n = self.contorno.len();
        let vizinha = if distancia_planta(p, self.contorno[k]) < 1e-6 {
            (k + n - 1) % n
        } else if distancia_planta(p, self.contorno[(k + 1) % n]) < 1e-6 {
            (k + 1) % n
        } else {
            return Some(pela_normal);
        };
        // R1: a esquadria só vale quando a aresta vizinha também é beira baixa de alguma água. Num
        // canto de empena (a aresta vizinha não tem água), o ponto segue a normal, como antes.
        let vizinha_tem_agua = self
            .aguas
            .iter()
            .any(|a| self.indice_da_aresta(a.aresta_baixa) == Some(vizinha));
        if !vizinha_tem_agua {
            return Some(pela_normal);
        }
        let Some(outra) = self.lado_da_aresta(vizinha) else {
            return Some(pela_normal);
        };
        // Retas deslocadas para fora: n · q = n · origem - beiral, para as duas arestas.
        let c1 = minha.nx * minha.origem.x + minha.ny * minha.origem.y - self.beiral;
        let c2 = outra.nx * outra.origem.x + outra.ny * outra.origem.y - self.beiral;
        let det = minha.nx * outra.ny - minha.ny * outra.nx;
        if det.abs() < 1e-9 {
            return Some(pela_normal);
        }
        let esquadria = PontoPlanta::novo(
            (c1 * outra.ny - minha.ny * c2) / det,
            (minha.nx * c2 - c1 * outra.nx) / det,
        );
        if distancia_planta(esquadria, p) > 4.0 * self.beiral {
            return Some(pela_normal);
        }
        Some(esquadria)
    }
}

/// Tira vértices repetidos (a menos de 1e-6 mm) de um polígono recortado. Ao recortar por várias
/// divisas que se cruzam no mesmo ponto (espigão de caimentos iguais, canto de quatro águas), sai o
/// mesmo vértice mais de uma vez, com ruído de ponto flutuante. Esses quase-repetidos dão triângulos
/// de área zero, e a triangulação pode perder a água inteira.
fn sem_repetidos(poligono: Vec<PontoPlanta>) -> Vec<PontoPlanta> {
    let mut saida: Vec<PontoPlanta> = Vec::with_capacity(poligono.len());
    for p in poligono {
        if saida.last().is_none_or(|q| distancia_planta(*q, p) > 1e-6) {
            saida.push(p);
        }
    }
    while saida.len() > 1 && distancia_planta(saida[0], saida[saida.len() - 1]) <= 1e-6 {
        saida.pop();
    }
    saida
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

    /// Contorno do patamar em planta, em sentido anti-horário, para lances de `largura` mm. `None`
    /// na reta, e quando o caminho não dá um patamar válido (lance de comprimento zero, lances que
    /// voltam sobre si, ou contorno que se cruzaria).
    ///
    /// Em L, o patamar é a união das duas faixas em volta do canto. Se os cortes dos lances ficam
    /// além do canto interno (o patamar é maior que a largura), o contorno tem seis vértices: a
    /// borda de fora do corte do primeiro lance, o canto externo, a borda de fora do corte do
    /// segundo, a borda de dentro desse corte, o canto interno e a borda de dentro do primeiro.
    /// Senão, tem quatro, com o cruzamento das duas linhas de corte no lugar dos cantos internos.
    /// Em U, é o retângulo centrado na linha que liga os dois cantos, com profundidade `patamar`
    /// na direção do primeiro lance, de uma borda de fora à outra.
    pub fn contorno_do_patamar(&self, largura: f64) -> Option<Vec<PontoPlanta>> {
        let (contorno, patamar) = match *self {
            CaminhoDaEscada::Reta { .. } => return None,
            CaminhoDaEscada::EmL {
                inicio,
                canto,
                fim,
                patamar,
            } => (
                contorno_do_patamar_em_l(inicio, canto, fim, patamar, largura)?,
                patamar,
            ),
            CaminhoDaEscada::EmU {
                inicio,
                canto1,
                canto2,
                patamar,
                ..
            } => (
                contorno_do_patamar_em_u(inicio, canto1, canto2, patamar, largura)?,
                patamar,
            ),
        };
        if !(patamar.is_finite() && patamar > 0.0 && largura.is_finite() && largura > 0.0) {
            return None;
        }
        let mut contorno = contorno;
        if area_com_sinal(&contorno) < 0.0 {
            contorno.reverse();
        }
        poligono_simples(&contorno).ok()?;
        Some(contorno)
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

/// Vetor unitário de `a` para `b`, ou `None` se os pontos coincidem.
fn direcao_unitaria(a: PontoPlanta, b: PontoPlanta) -> Option<(f64, f64)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let comp = dx.hypot(dy);
    (comp > 1e-9).then(|| (dx / comp, dy / comp))
}

/// `p` levado `t` vezes ao longo de `v`.
fn deslocar(p: PontoPlanta, v: (f64, f64), t: f64) -> PontoPlanta {
    PontoPlanta::novo(p.x + v.0 * t, p.y + v.1 * t)
}

/// O vetor girado 90° para a esquerda.
fn esquerda(v: (f64, f64)) -> (f64, f64) {
    (-v.1, v.0)
}

/// Cruzamento das retas `a + s·da` e `b + t·db`, ou `None` se são paralelas.
fn cruzamento(
    a: PontoPlanta,
    da: (f64, f64),
    b: PontoPlanta,
    db: (f64, f64),
) -> Option<PontoPlanta> {
    let den = da.0 * db.1 - da.1 * db.0;
    if den.abs() < 1e-12 {
        return None;
    }
    let (ex, ey) = (b.x - a.x, b.y - a.y);
    let s = (ex * db.1 - ey * db.0) / den;
    Some(deslocar(a, da, s))
}

/// Patamar em L (ver [`CaminhoDaEscada::contorno_do_patamar`]), sem a ordem de volta.
fn contorno_do_patamar_em_l(
    inicio: PontoPlanta,
    canto: PontoPlanta,
    fim: PontoPlanta,
    patamar: f64,
    largura: f64,
) -> Option<Vec<PontoPlanta>> {
    let u1 = direcao_unitaria(inicio, canto)?;
    let u2 = direcao_unitaria(canto, fim)?;
    let (meio, meia) = (patamar / 2.0, largura / 2.0);
    // Cruzado dos dois lances: positivo na curva à esquerda, negativo na curva à direita.
    let giro = u1.0 * u2.1 - u1.1 * u2.0;
    // Mais de 150 graus de giro: os lances quase se voltam, e a ponta do patamar cresce sem limite
    // (M-1). Sem patamar, como um lance que volta sobre si mesmo.
    // R2-2: a folga de 1e-9 deixa o limite de 150 graus incluído, como diz o comentário acima.
    if u1.0 * u2.0 + u1.1 * u2.1 < 150f64.to_radians().cos() - 1e-9 {
        return None;
    }
    if giro.abs() < 1e-9 {
        // Lances em linha reta: o patamar é o quadrilátero entre os dois cortes. Um lance que
        // volta sobre o outro não tem patamar.
        if u1.0 * u2.0 + u1.1 * u2.1 < 0.0 {
            return None;
        }
        let n = esquerda(u1);
        let corte1 = deslocar(canto, u1, -meio);
        let corte2 = deslocar(canto, u2, meio);
        return Some(vec![
            deslocar(corte1, n, meia),
            deslocar(corte1, n, -meia),
            deslocar(corte2, n, -meia),
            deslocar(corte2, n, meia),
        ]);
    }
    let sigma = giro.signum();
    let (n1, n2) = (esquerda(u1), esquerda(u2));
    // Borda de fora é o lado oposto à curva; a de dentro, o lado da curva.
    let corte1 = deslocar(canto, u1, -meio);
    let corte2 = deslocar(canto, u2, meio);
    let fora1 = deslocar(corte1, n1, -sigma * meia);
    let dentro1 = deslocar(corte1, n1, sigma * meia);
    let fora2 = deslocar(corte2, n2, -sigma * meia);
    let dentro2 = deslocar(corte2, n2, sigma * meia);
    let externo = cruzamento(
        deslocar(canto, n1, -sigma * meia),
        u1,
        deslocar(canto, n2, -sigma * meia),
        u2,
    )?;
    let interno = cruzamento(
        deslocar(canto, n1, sigma * meia),
        u1,
        deslocar(canto, n2, sigma * meia),
        u2,
    )?;
    // Os cortes ficam além do canto interno (contando a partir do canto, para trás no primeiro
    // lance e para a frente no segundo)?
    // Com p = w os dois cortes caem sobre o canto interno: a folga de 0,01 mm (acima de
    // `TOLERANCIA_POLIGONO`) faz esse caso, e os de 0,001 mm a mais, irem para o ramo de 4 vértices.
    const FOLGA_DO_CORTE: f64 = 0.01;
    let (ic_x, ic_y) = (interno.x - canto.x, interno.y - canto.y);
    let alem = meio > -(ic_x * u1.0 + ic_y * u1.1) + FOLGA_DO_CORTE
        && meio > ic_x * u2.0 + ic_y * u2.1 + FOLGA_DO_CORTE;
    if alem {
        Some(vec![fora1, externo, fora2, dentro2, interno, dentro1])
    } else {
        let cruza = cruzamento(corte1, n1, corte2, n2)?;
        Some(vec![fora1, externo, fora2, cruza])
    }
}

/// Patamar em U (ver [`CaminhoDaEscada::contorno_do_patamar`]), sem a ordem de volta.
fn contorno_do_patamar_em_u(
    inicio: PontoPlanta,
    canto1: PontoPlanta,
    canto2: PontoPlanta,
    patamar: f64,
    largura: f64,
) -> Option<Vec<PontoPlanta>> {
    let d1 = direcao_unitaria(inicio, canto1)?;
    let n = esquerda(d1);
    // Quanto o segundo canto está para a esquerda do primeiro: o lado em que fica o lance de volta.
    let lado = (canto2.x - canto1.x) * n.0 + (canto2.y - canto1.y) * n.1;
    if lado.abs() < 1e-9 {
        return None;
    }
    let s = lado.signum();
    let (meio, meia) = (patamar / 2.0, largura / 2.0);
    Some(vec![
        deslocar(deslocar(canto1, d1, -meio), n, -s * meia),
        deslocar(deslocar(canto2, d1, -meio), n, s * meia),
        deslocar(deslocar(canto2, d1, meio), n, s * meia),
        deslocar(deslocar(canto1, d1, meio), n, -s * meia),
    ])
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

/// Distância do eixo da parede à face do lado do cômodo, em mm, para dentro do cômodo (R3). O eixo
/// é a face esquerda no `Esquerdo` (a parede ocupa o lado direito do eixo, como em `cad2d`) e a face
/// direita no `Direito`; no `Centro` passa no meio. `comodo_a_esquerda`: o cômodo fica à esquerda do
/// sentido da parede (de `inicio` para `fim`).
fn recuo_da_face_do_comodo(espessura: f64, lado: LadoReferencia, comodo_a_esquerda: bool) -> f64 {
    match (lado, comodo_a_esquerda) {
        (LadoReferencia::Centro, _) => espessura / 2.0,
        (LadoReferencia::Esquerdo, true) | (LadoReferencia::Direito, false) => 0.0,
        (LadoReferencia::Esquerdo, false) | (LadoReferencia::Direito, true) => espessura,
    }
}

/// Parede para o recuo: os extremos (no eixo, em mm), a espessura e o lado de referência.
type ParedeDoRecuo = (PontoPlanta, PontoPlanta, f64, LadoReferencia);

/// Trecho de uma aresta do contorno, com o recuo dele para dentro do cômodo.
struct TrechoRecuado {
    /// Índice da aresta do contorno a que o trecho pertence.
    aresta: usize,
    inicio: PontoPlanta,
    fim: PontoPlanta,
    /// Direção unitária da aresta (sentido do contorno, anti-horário).
    direcao: (f64, f64),
    /// Recuo, em mm, para dentro do cômodo (a esquerda da direção).
    recuo: f64,
}

/// Desloca `p` pelo recuo para dentro: a esquerda da direção `u`, que é o interior do contorno.
fn deslocar_para_dentro(p: PontoPlanta, u: (f64, f64), recuo: f64) -> PontoPlanta {
    PontoPlanta::novo(p.x - u.1 * recuo, p.y + u.0 * recuo)
}

/// Corta cada aresta do contorno onde muda a parede que a cobre e dá a cada trecho o recuo dela. As
/// paredes colineares de espessuras diferentes são uma aresta só no contorno (ele funde os vértices
/// colineares), então o corte é o que mantém o degrau da face. Só as paredes colineares que sobrepõem
/// a aresta contam; trecho sem parede fica no eixo.
fn trechos_recuados(contorno: &[PontoPlanta], paredes: &[ParedeDoRecuo]) -> Vec<TrechoRecuado> {
    let n = contorno.len();
    let mut trechos = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (contorno[i], contorno[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let comp = dx.hypot(dy);
        if comp <= 1e-9 {
            continue;
        }
        let u = (dx / comp, dy / comp);
        // Posição de um ponto ao longo da aresta, em mm a partir de `a`.
        let ao_longo = |p: PontoPlanta| (p.x - a.x) * u.0 + (p.y - a.y) * u.1;
        // Paredes que cobrem a aresta: o trecho sobreposto (em mm) e o recuo da parede.
        let cobre: Vec<(f64, f64, f64)> = paredes
            .iter()
            .filter_map(|&(pa, pb, e, lado)| {
                if distancia_a_reta(pa, a, b) >= 1.0 || distancia_a_reta(pb, a, b) >= 1.0 {
                    return None;
                }
                let (s1, s2) = (ao_longo(pa), ao_longo(pb));
                let (lo, hi) = (s1.min(s2).max(0.0), s1.max(s2).min(comp));
                if hi - lo <= 1e-6 {
                    return None;
                }
                // O cômodo fica à esquerda da parede quando a parede segue o sentido da aresta.
                let comodo_a_esquerda = (pb.x - pa.x) * u.0 + (pb.y - pa.y) * u.1 > 0.0;
                Some((lo, hi, recuo_da_face_do_comodo(e, lado, comodo_a_esquerda)))
            })
            .collect();
        let mut cortes: Vec<f64> = vec![0.0, comp];
        for &(lo, hi, _) in &cobre {
            cortes.push(lo);
            cortes.push(hi);
        }
        cortes.sort_by(f64::total_cmp);
        cortes.dedup_by(|x, y| (*x - *y).abs() <= 1e-6);
        for par in cortes.windows(2) {
            let (s0, s1) = (par[0], par[1]);
            let meio = (s0 + s1) / 2.0;
            // Paredes sobrepostas no mesmo trecho: vale a primeira da lista.
            let recuo = cobre
                .iter()
                .find(|&&(lo, hi, _)| lo <= meio && meio <= hi)
                .map_or(0.0, |&(_, _, r)| r);
            trechos.push(TrechoRecuado {
                aresta: i,
                inicio: PontoPlanta::novo(a.x + u.0 * s0, a.y + u.1 * s0),
                fim: PontoPlanta::novo(a.x + u.0 * s1, a.y + u.1 * s1),
                direcao: u,
                recuo,
            });
        }
    }
    trechos
}

/// Recua o contorno (anti-horário, o interior à esquerda) para as faces internas das paredes: cada
/// trecho vai para a face do lado do cômodo, conforme o `lado_referencia` e a espessura. Entre dois
/// trechos da mesma aresta (corte de parede) vira um degrau, com o fim de um e o início do outro;
/// entre arestas, o vértice é a interseção das duas retas recuadas. Se o resultado não é um
/// polígono simples (cômodo estreito demais para a espessura), volta o contorno do eixo.
fn recuar_para_as_faces(contorno: &[PontoPlanta], paredes: &[ParedeDoRecuo]) -> Vec<PontoPlanta> {
    let trechos = trechos_recuados(contorno, paredes);
    let m = trechos.len();
    let mut recuado = Vec::with_capacity(m + 2);
    for k in 0..m {
        let (t1, t2) = (&trechos[k], &trechos[(k + 1) % m]);
        if k + 1 < m && t1.aresta == t2.aresta {
            // Corte dentro da aresta: o fim do trecho e o início do seguinte, cada um com o seu recuo.
            recuado.push(deslocar_para_dentro(t1.fim, t1.direcao, t1.recuo));
            if (t1.recuo - t2.recuo).abs() > 1e-9 {
                recuado.push(deslocar_para_dentro(t2.inicio, t2.direcao, t2.recuo));
            }
            continue;
        }
        // Canto entre arestas: a interseção das duas retas recuadas.
        let q1 = deslocar_para_dentro(t1.fim, t1.direcao, t1.recuo);
        let q2 = deslocar_para_dentro(t2.inicio, t2.direcao, t2.recuo);
        let (d1, d2) = (t1.direcao, t2.direcao);
        let cruz = d1.0 * d2.1 - d1.1 * d2.0;
        if cruz.abs() <= 1e-12 {
            // Arestas paralelas (sem vértice de canto): o começo da aresta recuada seguinte.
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

/// Um lance útil da escada já resolvido (A): de onde a onde vai no eixo, as cotas de saída e de
/// chegada dele e a quantidade de pisos. Os pisos de um lance dividem o comprimento dele em partes
/// iguais.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LanceResolvido {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub z_saida: f64,
    pub z_chegada: f64,
    /// Quantidade de pisos (n_i). Zero: lance sem degrau, que sai plano.
    pub pisos: u32,
    /// Comprimento de cada piso deste lance, em mm (L_i / n_i). Zero sem pisos.
    pub piso: f64,
}

impl LanceResolvido {
    /// Comprimento do lance em planta, em mm (sem o patamar).
    pub fn comprimento(&self) -> f64 {
        distancia_planta(self.inicio, self.fim)
    }
}

/// Patamar entre os dois lances de uma escada em L ou em U: contorno em planta e cota.
#[derive(Clone, Debug, PartialEq)]
pub struct PatamarResolvido {
    pub contorno: Vec<PontoPlanta>,
    pub z: f64,
}

/// A escada resolvida: lances úteis, patamar e a conta comum (espelho e piso). Planta, corte, 3D e
/// IFC usam esta mesma conta (A).
#[derive(Clone, Debug, PartialEq)]
pub struct EscadaResolvida {
    pub lances: Vec<LanceResolvido>,
    pub patamar: Option<PatamarResolvido>,
    /// Espelho (desnível / n). Zero na rampa.
    pub espelho: f64,
    /// Piso nominal (comprimento útil / (n - 1) na reta, / (n - 2) em L e U). Zero na rampa.
    pub piso: f64,
}

/// Quantos pisos cabem em cada lance de uma escada em L ou U, com `total` pisos no todo. Divide em
/// proporção ao comprimento e arredonda. Com `total >= 2`, cada lance fica com pelo menos um piso.
/// Com um só, vai para o lance mais comprido. Devolve sempre `(n1, n2)` com `n1 + n2 == total`.
fn repartir_pisos(total: u32, c1: f64, c2: f64) -> (u32, u32) {
    match total {
        0 => (0, 0),
        1 => {
            // MEN-D: com a folga de 1e-6, lances iguais (com o ruído do giro) ficam com o piso no lance 1.
            if c2 > c1 + 1e-6 { (0, 1) } else { (1, 0) }
        }
        _ => {
            let soma = c1 + c2;
            let frac = if soma > 1e-9 { c1 / soma } else { 0.5 };
            // IMP-3: desempate fixo. Um resto de meio piso (ou um pouco menos, pelo ruído de ponto
            // flutuante do giro) cai para o lance 1, com a folga de 1e-6: o piso a mais vai para o primeiro.
            let n1 = ((f64::from(total) * frac + 0.5 + 1e-6).floor() as i64)
                .clamp(1, i64::from(total) - 1);
            let n1 = n1 as u32;
            (n1, total - n1)
        }
    }
}

/// Resolve a escada entre as cotas de saída e de chegada (em mm). É a conta única de planta,
/// corte, 3D e IFC (A). A escada não tem pânico com número de espelhos pequeno: sem piso, o lance
/// sai plano.
///
/// Reta: n - 1 pisos. Em L e U: o patamar ocupa o lugar de um piso, então são n - 2 pisos,
/// repartidos entre os dois lances (ver `repartir_pisos`). O patamar fica em
/// `cota_saida + (n_1 + 1) * espelho`, e o piso k do lance 2 tem topo em `patamar + k * espelho`.
/// Rampa: sobe só nos lances úteis, em proporção ao comprimento, com o patamar plano na cota do
/// fim do lance 1.
pub fn resolver_escada(escada: &Escada, cota_saida: f64, cota_chegada: f64) -> EscadaResolvida {
    let desnivel = (cota_chegada - cota_saida).max(0.0);
    let uteis = escada.caminho.trechos_uteis();
    let comprimentos: Vec<f64> = uteis
        .iter()
        .map(|(a, b)| distancia_planta(*a, *b))
        .collect();
    let util = escada.caminho.comprimento_util();
    let degraus = escada.degraus.max(2);
    let espelho = desnivel / f64::from(degraus);
    let patamar_contorno = escada.caminho.contorno_do_patamar(escada.largura);
    let eh_rampa = escada.tipo == TipoDeEscada::Rampa;

    let lance = |i: usize, z_saida: f64, z_chegada: f64, pisos: u32| LanceResolvido {
        inicio: uteis[i].0,
        fim: uteis[i].1,
        z_saida,
        z_chegada,
        pisos,
        piso: if pisos > 0 {
            comprimentos[i] / f64::from(pisos)
        } else {
            0.0
        },
    };

    // Reta: um lance e n - 1 pisos. A rampa reta não tem degrau.
    if let [_] = uteis.as_slice() {
        if eh_rampa {
            return EscadaResolvida {
                lances: vec![lance(0, cota_saida, cota_chegada, 0)],
                patamar: None,
                espelho: 0.0,
                piso: 0.0,
            };
        }
        let pisos = degraus - 1;
        return EscadaResolvida {
            lances: vec![lance(0, cota_saida, cota_chegada, pisos)],
            patamar: None,
            espelho,
            piso: util / f64::from(pisos),
        };
    }

    // L ou U: dois lances e o patamar entre eles.
    if eh_rampa {
        // A rampa sobe em proporção ao comprimento, e o patamar é plano na cota do fim do lance 1.
        let soma = comprimentos[0] + comprimentos[1];
        let frac = if soma > 1e-9 {
            comprimentos[0] / soma
        } else {
            0.5
        };
        let z_patamar = cota_saida + desnivel * frac;
        return EscadaResolvida {
            lances: vec![
                lance(0, cota_saida, z_patamar, 0),
                lance(1, z_patamar, cota_chegada, 0),
            ],
            patamar: patamar_contorno.map(|contorno| PatamarResolvido {
                contorno,
                z: z_patamar,
            }),
            espelho: 0.0,
            piso: 0.0,
        };
    }
    // O patamar ocupa o lugar de um piso: n - 2 pisos no todo.
    let total = degraus - 2;
    let (n1, n2) = repartir_pisos(total, comprimentos[0], comprimentos[1]);
    let z_patamar = cota_saida + f64::from(n1 + 1) * espelho;
    EscadaResolvida {
        lances: vec![
            lance(0, cota_saida, z_patamar, n1),
            lance(1, z_patamar, cota_chegada, n2),
        ],
        patamar: patamar_contorno.map(|contorno| PatamarResolvido {
            contorno,
            z: z_patamar,
        }),
        espelho,
        piso: util / f64::from(total.max(1)),
    }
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
    /// Escada em L ou U em que os pisos dos dois lances diferem em mais de 5 mm (A).
    LancesComPisosDiferentes { piso_1: f64, piso_2: f64 },
}

impl AvisoEscada {
    /// O texto do aviso, em português, com a vírgula decimal (1 casa, como no resto da interface).
    pub fn texto(&self) -> String {
        fn mm(v: f64) -> String {
            format!("{v:.1} mm").replace('.', ",")
        }
        match *self {
            AvisoEscada::BlondelForaDaFaixa { valor } => format!(
                "Fórmula de Blondel (2 espelhos + piso) de {}, fora da faixa de 630 a 650 mm.",
                mm(valor)
            ),
            AvisoEscada::EspelhoAlto { espelho } => {
                format!("Espelho de {}, acima de 180 mm.", mm(espelho))
            }
            AvisoEscada::PisoCurto { piso } => {
                format!("Piso de {}, abaixo de 280 mm.", mm(piso))
            }
            AvisoEscada::RampaIngreme {
                inclinacao_percentual,
            } => format!(
                "Inclinação da rampa de {}%, acima de 8,33%.",
                format!("{inclinacao_percentual:.2}").replace('.', ",")
            ),
            AvisoEscada::LancesComPisosDiferentes { piso_1, piso_2 } => format!(
                "Os lances têm pisos diferentes: {} e {}.",
                mm(piso_1),
                mm(piso_2)
            ),
        }
    }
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
            let resolvida = resolver_escada(escada, elevacao_saida, elevacao_chegada);
            let espelho = resolvida.espelho;
            let piso = resolvida.piso;
            if let [a, b] = resolvida.lances.as_slice()
                && a.pisos > 0
                && b.pisos > 0
                && (a.piso - b.piso).abs() > 5.0
            {
                avisos.push(AvisoEscada::LancesComPisosDiferentes {
                    piso_1: a.piso,
                    piso_2: b.piso,
                });
            }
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
    /// sai da face interna das paredes (recuado para dentro conforme o `lado_referencia` de cada uma: meia
    /// espessura no `Centro`), não do eixo.
    pub fn detectar_contornos_de_ambiente(self, ambiente: Id<Ambiente>) -> Vec<Vec<PontoPlanta>> {
        let Some(amb) = self.obter(ambiente) else {
            return Vec::new();
        };
        let mais_baixo = self.nivel_mais_baixo();
        let nivel_do_ambiente = amb.nivel.or(mais_baixo);
        let paredes: Vec<ParedeDoRecuo> = self
            .paredes()
            .iter()
            .filter(|(_, p)| {
                p.ambiente == ambiente
                    && p.fase != Fase::Demolir
                    && self.nivel_da_parede(p).or(mais_baixo) == nivel_do_ambiente
            })
            .map(|(_, p)| (p.inicio, p.fim, p.espessura, p.lado_referencia))
            .collect();
        let segmentos: Vec<(PontoPlanta, PontoPlanta)> =
            paredes.iter().map(|&(a, b, _, _)| (a, b)).collect();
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

    /// Cota, em mm, do piso da parede: o nível dela (o próprio, ou o do ambiente); sem nível, o mais
    /// baixo do projeto (T5 e S3); zero se nem isso existe. Planta, 3D e ponto técnico usam esta.
    pub fn cota_da_parede(self, parede: &Parede) -> f64 {
        self.nivel_da_parede(parede)
            .or_else(|| self.nivel_mais_baixo())
            .and_then(|nid| self.obter(nid))
            .map_or(0.0, |nv| nv.elevacao)
    }

    /// Cota do piso do nível do ambiente, em mm: o nível dele, ou o mais baixo do projeto se ele
    /// não tem nível (S3), ou zero se o ambiente ou o nível não existem.
    pub fn cota_do_ambiente(self, ambiente: Id<Ambiente>) -> f64 {
        self.obter(ambiente)
            .and_then(|a| a.nivel.or_else(|| self.nivel_mais_baixo()))
            .and_then(|n| self.obter(n))
            .map_or(0.0, |n| n.elevacao)
    }

    /// Posição na obra, em mm, de algo posicionado relativo ao piso do nível do `ambiente` (é o caso
    /// do [`Movel::posicao`] e do [`ObjetoMalha::posicao`]): a `posicao` com a cota desse piso somada
    /// em Z. A `posicao` guardada não muda.
    pub fn posicao_na_obra(self, ambiente: Id<Ambiente>, posicao: &Transformacao) -> Transformacao {
        let mut t = *posicao;
        t.translacao[2] += self.cota_do_ambiente(ambiente);
        t
    }

    /// Posição do móvel na obra, em mm (ver [`VistaProjeto::posicao_na_obra`]).
    pub fn posicao_do_movel_na_obra(self, movel: &Movel) -> Transformacao {
        self.posicao_na_obra(movel.ambiente, &movel.posicao)
    }

    /// Posição da decoração importada na obra, em mm (ver [`VistaProjeto::posicao_na_obra`]).
    pub fn posicao_da_malha_na_obra(self, malha: &ObjetoMalha) -> Transformacao {
        self.posicao_na_obra(malha.ambiente, &malha.posicao)
    }

    /// Posição do objeto de modelo livre na obra, em mm (ver [`VistaProjeto::posicao_na_obra`]).
    pub fn posicao_do_modelo_livre_na_obra(self, objeto: &ObjetoLivre) -> Transformacao {
        self.posicao_na_obra(objeto.ambiente, &objeto.posicao)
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

    /// Cota do piso do nível do ambiente, em mm (ver [`VistaProjeto::cota_do_ambiente`]).
    pub fn cota_do_ambiente(&self, ambiente: Id<Ambiente>) -> f64 {
        self.vista().cota_do_ambiente(ambiente)
    }

    /// Posição do móvel na obra, com a cota do piso do ambiente (ver
    /// [`VistaProjeto::posicao_do_movel_na_obra`]).
    pub fn posicao_do_movel_na_obra(&self, movel: &Movel) -> Transformacao {
        self.vista().posicao_do_movel_na_obra(movel)
    }

    /// Posição da decoração importada na obra, com a cota do piso do ambiente dela (ver
    /// [`VistaProjeto::posicao_da_malha_na_obra`]).
    pub fn posicao_da_malha_na_obra(&self, malha: &ObjetoMalha) -> Transformacao {
        self.vista().posicao_da_malha_na_obra(malha)
    }

    /// Posição do objeto de modelo livre na obra, com a cota do piso do ambiente dele (ver
    /// [`VistaProjeto::posicao_do_modelo_livre_na_obra`]).
    pub fn posicao_do_modelo_livre_na_obra(&self, objeto: &ObjetoLivre) -> Transformacao {
        self.vista().posicao_do_modelo_livre_na_obra(objeto)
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
    RegistroDeAgua,
    RegistroDeGas,
    /// Quadro de distribuição (QD).
    Quadro,
}

/// Família de um tipo de ponto: o que a planta mostra junto. Não é gravada; sai do [`TipoDePonto`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FamiliaDoPonto {
    Luz,
    Forca,
    Dados,
    Hidraulica,
    Quadro,
}

impl TipoDePonto {
    /// A família do tipo: luz (LT, LP, AR, S, S3), força (TB, TM, TA, TUE, AC), dados (DD, TV),
    /// hidráulica (AF, AQ, ESG, RL, GAS, RA, RG) e quadro (QD).
    pub const fn familia(self) -> FamiliaDoPonto {
        match self {
            TipoDePonto::LuzDeTeto
            | TipoDePonto::LuzDeParede
            | TipoDePonto::Arandela
            | TipoDePonto::Interruptor
            | TipoDePonto::InterruptorParalelo => FamiliaDoPonto::Luz,
            TipoDePonto::TomadaBaixa
            | TipoDePonto::TomadaMedia
            | TipoDePonto::TomadaAlta
            | TipoDePonto::TomadaDeUsoEspecifico
            | TipoDePonto::ArCondicionado => FamiliaDoPonto::Forca,
            TipoDePonto::Dados | TipoDePonto::Tv => FamiliaDoPonto::Dados,
            TipoDePonto::AguaFria
            | TipoDePonto::AguaQuente
            | TipoDePonto::Esgoto
            | TipoDePonto::Ralo
            | TipoDePonto::Gas
            | TipoDePonto::RegistroDeAgua
            | TipoDePonto::RegistroDeGas => FamiliaDoPonto::Hidraulica,
            TipoDePonto::Quadro => FamiliaDoPonto::Quadro,
        }
    }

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
            TipoDePonto::RegistroDeAgua => "RA",
            TipoDePonto::RegistroDeGas => "RG",
            TipoDePonto::Quadro => "QD",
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
            TipoDePonto::RegistroDeAgua => "Registro de água",
            TipoDePonto::RegistroDeGas => "Registro de gás",
            TipoDePonto::Quadro => "Quadro de distribuição",
        }
    }
}

/// Se dois pontos podem ser ligados por eletroduto: nunca quando um deles é hidráulico; sempre
/// quando um deles é o quadro; nos outros casos, só dentro da mesma família.
pub fn podem_ser_ligados(a: TipoDePonto, b: TipoDePonto) -> bool {
    let (fa, fb) = (a.familia(), b.familia());
    if fa == FamiliaDoPonto::Hidraulica || fb == FamiliaDoPonto::Hidraulica {
        return false;
    }
    if fa == FamiliaDoPonto::Quadro || fb == FamiliaDoPonto::Quadro {
        return true;
    }
    fa == fb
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

/// Para onde um trecho da tubulação vai, em relação à parede do ponto (não a quem olha).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SentidoDoCano {
    Cima,
    Baixo,
    Inicio,
    Fim,
}

impl SentidoDoCano {
    /// `true` para cima e baixo (trecho em pé); `false` para início e fim da parede (trecho deitado).
    pub const fn em_pe(self) -> bool {
        matches!(self, SentidoDoCano::Cima | SentidoDoCano::Baixo)
    }
}

/// Um trecho reto da tubulação, com o sentido em que ela segue a partir do ponto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrechoDoCano {
    pub sentido: SentidoDoCano,
    /// mm, de centro a centro. `None`: antes de uma curva, medida que falta; no último trecho, sempre (vai até a borda da face).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comprimento: Option<f64>,
}

/// Caminho da tubulação que sai de um ponto de parede: uma sequência de trechos separados por curvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaminhoDoCano {
    pub trechos: Vec<TrechoDoCano>,
}

/// Curvas no máximo em um caminho da tubulação (cada curva separa dois trechos).
pub const CURVAS_MAXIMAS_DO_CANO: usize = 4;
/// Menor medida de um trecho da tubulação, em mm.
pub const COMPRIMENTO_MINIMO_DO_TRECHO_MM: f64 = 1.0;
/// Maior medida de um trecho da tubulação, em mm.
pub const COMPRIMENTO_MAXIMO_DO_TRECHO_MM: f64 = 100_000.0;

/// Por que o caminho da tubulação não serve, ou `None` se serve. Confere caminho por caminho, nesta
/// ordem, e devolve o primeiro motivo: vazio; mais de [`CURVAS_MAXIMAS_DO_CANO`] curvas; dois trechos
/// seguidos ambos em pé ou ambos deitados; último trecho com medida; medida fora de
/// [`COMPRIMENTO_MINIMO_DO_TRECHO_MM`] a [`COMPRIMENTO_MAXIMO_DO_TRECHO_MM`] ou não finita; e outro
/// caminho que já sai do mesmo lado (mesmo primeiro sentido).
pub fn motivo_de_cano_invalido(cano: &[CaminhoDoCano]) -> Option<&'static str> {
    for (i, caminho) in cano.iter().enumerate() {
        let trechos = &caminho.trechos;
        if trechos.is_empty() {
            return Some("o caminho da tubulação está vazio");
        }
        if trechos.len() > CURVAS_MAXIMAS_DO_CANO + 1 {
            return Some("o caminho da tubulação aceita até 4 curvas");
        }
        if trechos
            .windows(2)
            .any(|par| par[0].sentido.em_pe() == par[1].sentido.em_pe())
        {
            return Some("a curva da tubulação só vira para o lado");
        }
        if trechos.last().is_some_and(|t| t.comprimento.is_some()) {
            return Some("o último trecho da tubulação vai até a borda e não tem medida");
        }
        let medida_invalida = trechos.iter().filter_map(|t| t.comprimento).any(|c| {
            !c.is_finite()
                || !(COMPRIMENTO_MINIMO_DO_TRECHO_MM..=COMPRIMENTO_MAXIMO_DO_TRECHO_MM).contains(&c)
        });
        if medida_invalida {
            return Some("a medida da tubulação vai de 1 a 100000 mm");
        }
        let primeiro = trechos[0].sentido;
        if cano[..i]
            .iter()
            .any(|outro| outro.trechos.first().is_some_and(|t| t.sentido == primeiro))
        {
            return Some("só um caminho da tubulação sai de cada lado");
        }
    }
    None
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
    /// Caminhos da tubulação que saem deste ponto de parede. Só ponto de parede pode ter; vazio
    /// quando não há caminho gravado.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cano: Vec<CaminhoDoCano>,
    /// Potência do ponto em watts inteiros. Ausente no JSON quando não há. Texto para a folha: o
    /// programa não soma nem confere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub potencia_w: Option<u32>,
    /// Letras de comando: no interruptor, uma por tecla; na luz, a da tecla que a acende. Vazio não é gravado.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comandos: Vec<String>,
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

#[cfg(test)]
mod testes_contorno_do_patamar {
    use super::*;
    use crate::geometria::area_poligono;

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn em_l(
        inicio: PontoPlanta,
        canto: PontoPlanta,
        fim: PontoPlanta,
        patamar: f64,
    ) -> CaminhoDaEscada {
        CaminhoDaEscada::EmL {
            inicio,
            canto,
            fim,
            patamar,
        }
    }

    /// Tem todos os vértices pedidos (com 1 µm de folga).
    fn tem_os_vertices(contorno: &[PontoPlanta], esperados: &[PontoPlanta]) {
        for q in esperados {
            assert!(
                contorno.iter().any(|w| (w.x - q.x).hypot(w.y - q.y) < 1e-6),
                "falta {q:?} em {contorno:?}"
            );
        }
    }

    /// O contorno, com a área e o sentido conferidos.
    fn contorno_valido(c: &CaminhoDaEscada, largura: f64) -> Vec<PontoPlanta> {
        let v = c.contorno_do_patamar(largura).expect("patamar");
        assert!(v.iter().all(|q| q.e_finito()));
        assert!(area_com_sinal(&v) > 0.0, "sentido horário: {v:?}");
        v
    }

    fn girado(q: PontoPlanta, graus: f64) -> PontoPlanta {
        let (s, c) = graus.to_radians().sin_cos();
        p(q.x * c - q.y * s, q.x * s + q.y * c)
    }

    #[test]
    fn reta_nao_tem_patamar() {
        let c = CaminhoDaEscada::Reta {
            inicio: p(0.0, 0.0),
            fim: p(0.0, 3000.0),
        };
        assert!(c.contorno_do_patamar(1000.0).is_none());
    }

    #[test]
    fn l_a_esquerda_com_patamar_maior_que_a_largura() {
        // Largura 1000, patamar 1500: 1000 x 1500 = 1.500.000 mm².
        let c = em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0), 1500.0);
        let v = contorno_valido(&c, 1000.0);
        assert_eq!(v.len(), 6);
        assert!((area_poligono(&v) - 1_500_000.0).abs() < 1e-3);
        tem_os_vertices(
            &v,
            &[
                p(2250.0, -500.0),
                p(3500.0, -500.0),
                p(3500.0, 750.0),
                p(2500.0, 750.0),
                p(2500.0, 500.0),
                p(2250.0, 500.0),
            ],
        );
    }

    #[test]
    fn l_a_esquerda_com_patamar_menor_que_a_largura() {
        // Largura 1000, patamar 600: ((1000 + 600) / 2)² = 640.000 mm².
        let c = em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0), 600.0);
        let v = contorno_valido(&c, 1000.0);
        assert_eq!(v.len(), 4);
        assert!((area_poligono(&v) - 640_000.0).abs() < 1e-3);
        tem_os_vertices(
            &v,
            &[
                p(2700.0, -500.0),
                p(3500.0, -500.0),
                p(3500.0, 300.0),
                p(2700.0, 300.0),
            ],
        );
    }

    #[test]
    fn l_a_esquerda_com_patamar_igual_a_largura() {
        // 1000 x 1000 = 1.000.000 mm², com o cruzamento no canto interno.
        let c = em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0), 1000.0);
        let v = contorno_valido(&c, 1000.0);
        assert_eq!(v.len(), 4);
        assert!((area_poligono(&v) - 1_000_000.0).abs() < 1e-3);
    }

    #[test]
    fn l_com_patamar_igual_a_largura_tem_patamar_em_todo_giro() {
        // B-2: com p = w o corte cai sobre o canto interno, e um resto de arredondamento decidia o
        // ramo. No de 6 vértices, três deles coincidiam e o patamar sumia (None). Testa a escada
        // girada de 0 a 359 graus, dos dois lados, com p = w e p 0,001 mm maior que w.
        for largura in [800.0f64, 900.0, 1000.0, 1200.0] {
            for patamar in [largura, largura + 0.001] {
                let esperada = if patamar <= largura {
                    ((largura + patamar) / 2.0).powi(2)
                } else {
                    largura * patamar
                };
                for graus in 0..360 {
                    let g = f64::from(graus);
                    for lado in [1.0f64, -1.0] {
                        let (a, b, c) = (p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, lado * 3000.0));
                        let caminho = em_l(girado(a, g), girado(b, g), girado(c, g), patamar);
                        let v = caminho.contorno_do_patamar(largura).unwrap_or_else(|| {
                            panic!("sem patamar: largura {largura}, p {patamar}, {g} graus, lado {lado}")
                        });
                        assert!(area_com_sinal(&v) > 0.0, "sentido: {g} graus, lado {lado}");
                        let area = area_poligono(&v);
                        assert!(
                            (area - esperada).abs() < 1e-2,
                            "área {area} contra {esperada}: largura {largura}, p {patamar}, {g} graus, lado {lado}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn l_a_direita_tem_as_mesmas_areas() {
        // Mesmo L, curva à direita (o segundo lance desce).
        let grande = em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, -3000.0), 1500.0);
        assert!((area_poligono(&contorno_valido(&grande, 1000.0)) - 1_500_000.0).abs() < 1e-3);
        let pequeno = em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, -3000.0), 600.0);
        assert!((area_poligono(&contorno_valido(&pequeno, 1000.0)) - 640_000.0).abs() < 1e-3);
    }

    #[test]
    fn l_girada_tem_a_mesma_area() {
        // A escada inteira girada 30°: mesma área, com os mesmos vértices girados.
        let (a, b, c) = (p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0));
        let girada = em_l(girado(a, 30.0), girado(b, 30.0), girado(c, 30.0), 1500.0);
        let v = contorno_valido(&girada, 1000.0);
        assert!((area_poligono(&v) - 1_500_000.0).abs() < 1e-3);
        tem_os_vertices(
            &v,
            &[
                girado(p(2250.0, -500.0), 30.0),
                girado(p(3500.0, -500.0), 30.0),
            ],
        );
    }

    #[test]
    fn l_fora_de_90_graus_nao_devolve_contorno_torto() {
        // Curvas de 45°, 60°, 120° e 135°, à esquerda e à direita: sempre um contorno simples,
        // anti-horário e sem NaN.
        for fim_angulo in [45.0f64, 60.0, 120.0, 135.0] {
            for sinal in [1.0f64, -1.0] {
                let (s, c) = (sinal * fim_angulo).to_radians().sin_cos();
                let fim = p(3000.0 + 3000.0 * c, 3000.0 * s);
                for patamar in [400.0, 1000.0, 2000.0] {
                    let caminho = em_l(p(0.0, 0.0), p(3000.0, 0.0), fim, patamar);
                    let v = contorno_valido(&caminho, 1000.0);
                    assert!(area_poligono(&v) > 0.0);
                }
            }
        }
    }

    #[test]
    fn l_com_volta_quase_completa_nao_tem_patamar() {
        // M-1: a ponta do patamar cresce sem limite quando o lance volta quase sobre si mesmo (5,7 m a
        // 170 graus, 57 m a 179). Acima de 150 graus de giro, não há patamar; a 140 graus ainda há.
        for fim_angulo in [170.0f64, 179.0] {
            for sinal in [1.0f64, -1.0] {
                let (s, c) = (sinal * fim_angulo).to_radians().sin_cos();
                let fim = p(3000.0 + 3000.0 * c, 3000.0 * s);
                for patamar in [400.0, 1000.0] {
                    let caminho = em_l(p(0.0, 0.0), p(3000.0, 0.0), fim, patamar);
                    assert!(
                        caminho.contorno_do_patamar(1000.0).is_none(),
                        "{fim_angulo} graus, lado {sinal}, patamar {patamar}: tem patamar"
                    );
                }
            }
        }
        let (s, c) = (140.0f64).to_radians().sin_cos();
        let aberta = em_l(
            p(0.0, 0.0),
            p(3000.0, 0.0),
            p(3000.0 + 3000.0 * c, 3000.0 * s),
            1000.0,
        );
        let v = contorno_valido(&aberta, 1000.0);
        assert!(
            v.iter().all(|q| q.x.hypot(q.y) < 10_000.0),
            "a ponta de 140 graus não pode passar de 10 m: {v:?}"
        );
    }

    #[test]
    fn l_sem_patamar_valido_devolve_none() {
        // Lance que volta sobre si mesmo.
        assert!(
            em_l(p(0.0, 0.0), p(3000.0, 0.0), p(0.0, 0.0), 1000.0)
                .contorno_do_patamar(1000.0)
                .is_none()
        );
        // Lance de comprimento zero.
        assert!(
            em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 0.0), 1000.0)
                .contorno_do_patamar(1000.0)
                .is_none()
        );
        // Patamar nulo.
        assert!(
            em_l(p(0.0, 0.0), p(3000.0, 0.0), p(3000.0, 3000.0), 0.0)
                .contorno_do_patamar(1000.0)
                .is_none()
        );
    }

    #[test]
    fn u_tem_o_retangulo_entre_as_bordas_de_fora() {
        // Dois canto em (0, 3000) e (2000, 3000). Patamar 1500 na direção de +Y, largura 1000:
        // de x = -500 a 2500 (3000 mm) por y = 2250 a 3750 (1500 mm): 4.500.000 mm².
        let c = CaminhoDaEscada::EmU {
            inicio: p(0.0, 0.0),
            canto1: p(0.0, 3000.0),
            canto2: p(2000.0, 3000.0),
            fim: p(2000.0, 0.0),
            patamar: 1500.0,
        };
        let v = contorno_valido(&c, 1000.0);
        assert_eq!(v.len(), 4);
        assert!((area_poligono(&v) - 4_500_000.0).abs() < 1e-3);
        tem_os_vertices(
            &v,
            &[
                p(-500.0, 2250.0),
                p(2500.0, 2250.0),
                p(2500.0, 3750.0),
                p(-500.0, 3750.0),
            ],
        );
    }

    #[test]
    fn u_com_o_segundo_canto_a_esquerda_tem_a_mesma_area() {
        let c = CaminhoDaEscada::EmU {
            inicio: p(0.0, 0.0),
            canto1: p(0.0, 3000.0),
            canto2: p(-2000.0, 3000.0),
            fim: p(-2000.0, 0.0),
            patamar: 1500.0,
        };
        assert!((area_poligono(&contorno_valido(&c, 1000.0)) - 4_500_000.0).abs() < 1e-3);
    }

    /// R2-2: um giro de exatamente 150 graus ainda tem patamar. O cosseno de 150 graus tem erro de
    /// ponto flutuante, e a folga de 1e-9 não deixa esse erro recusar o caso no limite.
    #[test]
    fn giro_de_exatamente_150_graus_ainda_tem_patamar() {
        let (s, c) = 150f64.to_radians().sin_cos();
        for graus in [0.0, 37.0, 123.0, 211.0, 300.0, 359.0] {
            let rot = |q: PontoPlanta| girado(q, graus);
            let inicio = rot(p(0.0, 0.0));
            let canto = rot(p(1000.0, 0.0));
            let fim = rot(p(1000.0 + 1000.0 * c, 1000.0 * s));
            let caminho = em_l(inicio, canto, fim, 200.0);
            assert!(
                caminho.contorno_do_patamar(300.0).is_some(),
                "giro de 150 graus sem patamar com a rotação {graus}"
            );
        }
    }
}

#[cfg(test)]
mod testes_cota_do_movel {
    use super::*;
    use crate::movel::Movel;

    fn movel_no(ambiente: Id<Ambiente>, posicao: Transformacao) -> Movel {
        Movel {
            proximo_numero_peca: 1,
            ambiente,
            nome: "Balcão".into(),
            posicao,
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        }
    }

    fn nivel(nome: &str, elevacao: f64, ordem: u32) -> Nivel {
        Nivel {
            nome: nome.into(),
            elevacao,
            pe_direito: 2800.0,
            ordem,
            etiquetas: vec![],
        }
    }

    #[test]
    fn movel_de_ambiente_com_nivel_sobe_a_cota_do_piso_e_a_posicao_guardada_nao_muda() {
        let mut projeto = Projeto::novo("Teste");
        let ((ambiente, movel), _) = projeto
            .transacao("Montar", |tx| {
                tx.inserir(nivel("Térreo", 0.0, 0));
                let piso = tx.inserir(nivel("Piso 1", 2800.0, 1));
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Quarto".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(piso),
                    etiquetas: vec![],
                });
                let movel = tx.inserir(movel_no(
                    ambiente,
                    Transformacao::translacao(10.0, 20.0, 300.0),
                ));
                Ok((ambiente, movel))
            })
            .expect("montar");
        let m = projeto.obter(movel).expect("móvel").clone();
        assert_eq!(projeto.cota_do_ambiente(ambiente), 2800.0);
        let na_obra = projeto.posicao_do_movel_na_obra(&m);
        assert_eq!(na_obra.translacao, [10.0, 20.0, 3100.0]);
        assert_eq!(m.posicao.translacao, [10.0, 20.0, 300.0]);
    }

    #[test]
    fn ambiente_sem_nivel_usa_o_nivel_mais_baixo_do_projeto() {
        let mut projeto = Projeto::novo("Teste");
        let (ambiente, _) = projeto
            .transacao("Montar", |tx| {
                tx.inserir(nivel("Subsolo", -1000.0, 0));
                tx.inserir(nivel("Térreo", 0.0, 1));
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Depósito".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                Ok(ambiente)
            })
            .expect("montar");
        assert_eq!(projeto.cota_do_ambiente(ambiente), -1000.0);
    }

    #[test]
    fn sem_ambiente_ou_sem_nivel_a_cota_e_zero() {
        let mut projeto = Projeto::novo("Teste");
        let (sem_nivel, _) = projeto
            .transacao("Montar", |tx| {
                Ok(tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                }))
            })
            .expect("montar");
        assert_eq!(projeto.cota_do_ambiente(sem_nivel), 0.0);
        assert_eq!(projeto.cota_do_ambiente(Id::novo()), 0.0);
    }
}

#[cfg(test)]
mod testes_escada_resolvida {
    use super::*;

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// L de 3000 + 3000 com patamar de 1000: cada lance útil tem 2500 mm.
    fn l_iguais() -> CaminhoDaEscada {
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        }
    }

    fn escada(caminho: CaminhoDaEscada, degraus: u32, tipo: TipoDeEscada) -> Escada {
        Escada {
            nivel_saida: Id::novo(),
            nivel_chegada: Id::novo(),
            caminho,
            largura: 1000.0,
            degraus,
            tipo,
            fase: Fase::Existente,
            etiquetas: vec![],
        }
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn reta_tem_um_lance_com_n_menos_um_pisos() {
        let e = escada(
            CaminhoDaEscada::Reta {
                inicio: p(0.0, 0.0),
                fim: p(0.0, 4200.0),
            },
            16,
            TipoDeEscada::Escada,
        );
        let r = resolver_escada(&e, 0.0, 2880.0);
        assert_eq!(r.lances.len(), 1);
        assert!(r.patamar.is_none());
        assert_eq!(r.lances[0].pisos, 15);
        assert!(perto(r.lances[0].piso, 280.0));
        assert!(perto(r.piso, 280.0));
        assert!(perto(r.espelho, 180.0));
        assert!(perto(r.lances[0].z_saida, 0.0));
        assert!(perto(r.lances[0].z_chegada, 2880.0));
    }

    #[test]
    fn l_de_18_espelhos_tem_16_pisos_em_8_e_8_e_patamar_no_nono_degrau() {
        // n = 18, e = 2880 / 18 = 160. Lance 1: 8 pisos, patamar em (8 + 1) x 160 = 1440.
        let e = escada(l_iguais(), 18, TipoDeEscada::Escada);
        let r = resolver_escada(&e, 0.0, 2880.0);
        assert_eq!(r.lances.len(), 2);
        assert_eq!(r.lances[0].pisos, 8);
        assert_eq!(r.lances[1].pisos, 8);
        assert!(perto(r.lances[0].piso, 312.5));
        assert!(perto(r.lances[1].piso, 312.5));
        assert!(perto(r.lances[0].fim.x, 2500.0) && perto(r.lances[0].fim.y, 0.0));
        assert!(perto(r.lances[1].inicio.x, 3000.0) && perto(r.lances[1].inicio.y, 500.0));
        let patamar = r.patamar.as_ref().expect("patamar");
        assert!(perto(patamar.z, 1440.0));
        assert!(patamar.contorno.len() >= 4);
        // Lance 2 chega em 1440 + 8 x 160 = 2720 (o último piso), e o desnível acaba em 2880.
        assert!(perto(r.lances[1].z_saida, 1440.0));
        assert!(perto(r.lances[1].z_chegada, 2880.0));
        assert!(perto(r.piso, 5000.0 / 16.0));
    }

    #[test]
    fn l_de_17_espelhos_com_lances_iguais_reparte_8_e_7_e_avisa_pisos_diferentes() {
        // Total de pisos 15: a metade é 7,5, arredondada para 8. Pisos de 312,5 e 357,1.
        let e = escada(l_iguais(), 17, TipoDeEscada::Escada);
        let r = resolver_escada(&e, 0.0, 2880.0);
        assert_eq!(r.lances[0].pisos, 8);
        assert_eq!(r.lances[1].pisos, 7);
        assert!(perto(r.lances[1].piso, 2500.0 / 7.0));
        let c = calcular_escada(&e, 0.0, 2880.0);
        let aviso = c.avisos.iter().find_map(|a| match a {
            AvisoEscada::LancesComPisosDiferentes { piso_1, piso_2 } => Some((*piso_1, *piso_2)),
            _ => None,
        });
        let (p1, p2) = aviso.expect("aviso de pisos diferentes");
        assert!(perto(p1, 312.5));
        assert!(perto(p2, 2500.0 / 7.0));
    }

    #[test]
    fn l_com_lances_iguais_e_pisos_iguais_nao_avisa() {
        let e = escada(l_iguais(), 18, TipoDeEscada::Escada);
        let c = calcular_escada(&e, 0.0, 2880.0);
        assert!(
            !c.avisos
                .iter()
                .any(|a| matches!(a, AvisoEscada::LancesComPisosDiferentes { .. }))
        );
    }

    #[test]
    fn piso_nominal_em_l_e_comprimento_sobre_n_menos_dois() {
        // Antes: 5000 / (18 - 1) = 294,1. Agora: 5000 / (18 - 2) = 312,5.
        let e = escada(l_iguais(), 18, TipoDeEscada::Escada);
        let c = calcular_escada(&e, 0.0, 2880.0);
        assert!(perto(c.piso.expect("piso"), 312.5));
    }

    #[test]
    fn repartir_pelo_comprimento_e_soma_n_menos_dois() {
        // Lance 1 com 5500 úteis e lance 2 com 1500. Total 10 pisos: 10 x 0,786 = 7,86, arredonda para 8.
        let e = escada(
            CaminhoDaEscada::EmL {
                inicio: p(0.0, 0.0),
                canto: p(6000.0, 0.0),
                fim: p(6000.0, 2000.0),
                patamar: 1000.0,
            },
            12,
            TipoDeEscada::Escada,
        );
        let r = resolver_escada(&e, 0.0, 2400.0);
        assert_eq!(r.lances[0].pisos, 8);
        assert_eq!(r.lances[1].pisos, 2);
        assert_eq!(r.lances[0].pisos + r.lances[1].pisos, 10);
        assert!(perto(r.lances[0].piso, 5500.0 / 8.0));
        assert!(perto(r.lances[1].piso, 750.0));
    }

    #[test]
    fn lance_curto_fica_com_pelo_menos_um_piso_quando_ha_dois_ou_mais() {
        // Lance 2 com 100 mm úteis: sem o mínimo, ficaria com zero pisos.
        let e = escada(
            CaminhoDaEscada::EmL {
                inicio: p(0.0, 0.0),
                canto: p(3000.0, 0.0),
                fim: p(3000.0, 600.0),
                patamar: 1000.0,
            },
            5,
            TipoDeEscada::Escada,
        );
        let r = resolver_escada(&e, 0.0, 800.0);
        assert_eq!(r.lances[0].pisos + r.lances[1].pisos, 3);
        assert!(r.lances[0].pisos >= 1 && r.lances[1].pisos >= 1);
    }

    #[test]
    fn n_pequeno_demais_em_l_nao_entra_em_panico() {
        for n in [2u32, 3] {
            let e = escada(l_iguais(), n, TipoDeEscada::Escada);
            let r = resolver_escada(&e, 0.0, 2880.0);
            assert_eq!(r.lances.len(), 2);
            let total: u32 = r.lances.iter().map(|l| l.pisos).sum();
            assert_eq!(total, n - 2, "n = {n}");
            assert!(r.piso.is_finite() && r.piso > 0.0);
            let c = calcular_escada(&e, 0.0, 2880.0);
            assert!(c.piso.is_some_and(f64::is_finite));
        }
    }

    #[test]
    fn u_com_inicio_e_fim_alinhados_tem_patamar_e_lances_iguais() {
        let e = escada(
            CaminhoDaEscada::EmU {
                inicio: p(0.0, 0.0),
                canto1: p(0.0, 3000.0),
                canto2: p(1000.0, 3000.0),
                fim: p(1000.0, 0.0),
                patamar: 1000.0,
            },
            18,
            TipoDeEscada::Escada,
        );
        let r = resolver_escada(&e, 0.0, 2880.0);
        assert_eq!(r.lances[0].pisos, 8);
        assert_eq!(r.lances[1].pisos, 8);
        let patamar = r.patamar.expect("patamar em U");
        assert!(perto(patamar.z, 1440.0));
        assert!(patamar.contorno.len() == 4);
    }

    #[test]
    fn rampa_em_l_sobe_nos_lances_e_patamar_fica_no_fim_do_lance_1() {
        let e = escada(l_iguais(), 18, TipoDeEscada::Rampa);
        let r = resolver_escada(&e, 0.0, 2880.0);
        assert!(perto(r.lances[0].z_chegada, 1440.0));
        assert!(perto(r.lances[1].z_saida, 1440.0));
        assert!(perto(r.lances[1].z_chegada, 2880.0));
        assert!(perto(r.patamar.expect("patamar da rampa").z, 1440.0));
        assert!(r.lances.iter().all(|l| l.pisos == 0));
        let c = calcular_escada(&e, 0.0, 2880.0);
        // Mesma inclinação de calcular_escada: 2880 / 5000.
        assert!(perto(c.inclinacao_percentual, 57.6));
    }

    #[test]
    fn reta_nao_tem_patamar_nem_aviso_novo() {
        let e = escada(
            CaminhoDaEscada::Reta {
                inicio: p(0.0, 0.0),
                fim: p(0.0, 4200.0),
            },
            16,
            TipoDeEscada::Escada,
        );
        let c = calcular_escada(&e, 0.0, 2880.0);
        assert!(
            !c.avisos
                .iter()
                .any(|a| matches!(a, AvisoEscada::LancesComPisosDiferentes { .. }))
        );
    }

    #[test]
    fn aviso_de_pisos_diferentes_tem_texto_com_os_dois_valores() {
        let a = AvisoEscada::LancesComPisosDiferentes {
            piso_1: 312.5,
            piso_2: 357.1,
        };
        let t = a.texto();
        assert!(t.contains("312,5") && t.contains("357,1"), "{t}");
    }

    /// MEN-D: com 3 espelhos (um piso só) em L ou U de lances iguais, o piso fica sempre no lance 1, em
    /// todo giro de meio em meio grau de 0 a 359,5. Antes, a comparação `c2 > c1` sem folga dava (1, 0) em
    /// uns giros e (0, 1) em outros (perto de meio a meio longe da origem), e o patamar pulava um espelho.
    #[test]
    fn repartir_um_piso_com_3_espelhos_nao_muda_com_o_giro() {
        let patamar_esperado = 2.0 * 2880.0 / 3.0;
        for meio_grau in 0..720 {
            let graus = f64::from(meio_grau) * 0.5;
            let (sen, cos) = graus.to_radians().sin_cos();
            let rot = |q: PontoPlanta| p(q.x * cos - q.y * sen, q.x * sen + q.y * cos);
            let caminhos = [
                CaminhoDaEscada::EmL {
                    inicio: rot(p(0.0, 0.0)),
                    canto: rot(p(3000.0, 0.0)),
                    fim: rot(p(3000.0, 3000.0)),
                    patamar: 1000.0,
                },
                CaminhoDaEscada::EmU {
                    inicio: rot(p(0.0, 0.0)),
                    canto1: rot(p(0.0, 3000.0)),
                    canto2: rot(p(1000.0, 3000.0)),
                    fim: rot(p(1000.0, 0.0)),
                    patamar: 1000.0,
                },
            ];
            for caminho in caminhos {
                let r = resolver_escada(&escada(caminho, 3, TipoDeEscada::Escada), 0.0, 2880.0);
                let pisos: Vec<u32> = r.lances.iter().map(|l| l.pisos).collect();
                assert_eq!(pisos, vec![1, 0], "giro de {graus} graus");
                let patamar = r.patamar.expect("patamar").z;
                assert!(
                    (patamar - patamar_esperado).abs() < 1e-6,
                    "patamar {patamar} no giro de {graus} graus"
                );
            }
        }
    }

    /// IMP-3: o desempate de `repartir_pisos` não depende do giro. L e U de 3000 + 3000 com 17
    /// espelhos (15 pisos, 7,5 em cada lance): em todo giro de 0 a 359 graus, o lance 1 tem 8 pisos
    /// e o 2 tem 7, e o patamar fica no 9.º espelho (1525,9 mm). Antes, o ruído de ponto flutuante do
    /// giro dava 8 + 7 em uns graus e 7 + 8 em outros.
    #[test]
    fn repartir_pisos_nao_muda_com_o_giro_no_empate() {
        let patamar_esperado = 9.0 * 2880.0 / 17.0;
        for graus in 0..360 {
            let (sen, cos) = f64::from(graus).to_radians().sin_cos();
            let rot = |q: PontoPlanta| p(q.x * cos - q.y * sen, q.x * sen + q.y * cos);
            let caminhos = [
                CaminhoDaEscada::EmL {
                    inicio: rot(p(0.0, 0.0)),
                    canto: rot(p(3000.0, 0.0)),
                    fim: rot(p(3000.0, 3000.0)),
                    patamar: 1000.0,
                },
                CaminhoDaEscada::EmU {
                    inicio: rot(p(0.0, 0.0)),
                    canto1: rot(p(0.0, 3000.0)),
                    canto2: rot(p(1000.0, 3000.0)),
                    fim: rot(p(1000.0, 0.0)),
                    patamar: 1000.0,
                },
            ];
            for caminho in caminhos {
                let r = resolver_escada(&escada(caminho, 17, TipoDeEscada::Escada), 0.0, 2880.0);
                let pisos: Vec<u32> = r.lances.iter().map(|l| l.pisos).collect();
                assert_eq!(pisos, vec![8, 7], "giro de {graus} graus");
                let patamar = r.patamar.expect("patamar").z;
                assert!(
                    (patamar - patamar_esperado).abs() < 1e-6,
                    "patamar {patamar} no giro de {graus} graus"
                );
            }
        }
    }
}
