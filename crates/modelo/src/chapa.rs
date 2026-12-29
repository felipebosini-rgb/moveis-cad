//! Chapa: a única fonte para lista de corte, DXF da peça e orçamento.

use serde::{Deserialize, Serialize};

use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::chave::{Chave, Origem, Papel};
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::medida::{Medida, Ponto2, Ponto3};
use crate::movel::{Movel, numero_zero};
use crate::regiao::{contorno_simples, partes_da_regiao};
use crate::usinagem::{Borda, Dimensoes, Face, Usinagem};

/// Sentido do veio do material na chapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Veio {
    /// Veio ao longo do comprimento (eixo X local).
    Comprimento,
    /// Veio ao longo da largura (eixo Y local).
    Largura,
    /// Material sem veio, ou a peça pode girar no plano de corte.
    Indiferente,
}

/// Fita de cada uma das quatro bordas (material do tipo fita, ou `None` sem fita).
/// A posição de cada borda está em [`Borda`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fitas {
    pub c1: Option<Id<Material>>,
    pub c2: Option<Id<Material>>,
    pub l1: Option<Id<Material>>,
    pub l2: Option<Id<Material>>,
}

impl Fitas {
    /// Todas as bordas com a mesma fita.
    pub const fn todas(fita: Option<Id<Material>>) -> Self {
        Fitas {
            c1: fita,
            c2: fita,
            l1: fita,
            l2: fita,
        }
    }

    /// A fita de uma borda.
    pub const fn obter(&self, borda: Borda) -> Option<Id<Material>> {
        match borda {
            Borda::C1 => self.c1,
            Borda::C2 => self.c2,
            Borda::L1 => self.l1,
            Borda::L2 => self.l2,
        }
    }

    /// Troca a fita de uma borda.
    pub fn definir(&mut self, borda: Borda, fita: Option<Id<Material>>) {
        match borda {
            Borda::C1 => self.c1 = fita,
            Borda::C2 => self.c2 = fita,
            Borda::L1 => self.l1 = fita,
            Borda::L2 => self.l2 = fita,
        }
    }

    /// As quatro bordas na ordem C1, C2, L1, L2.
    pub fn iter(&self) -> impl Iterator<Item = (Borda, Option<Id<Material>>)> + '_ {
        Borda::TODAS.into_iter().map(|b| (b, self.obter(b)))
    }
}

/// Uma chapa de um móvel.
///
/// As medidas são a **medida final**, com fita; a medida de corte é calculada na saída,
/// descontando a fita conforme o padrão construtivo. O sistema local da chapa e das suas
/// usinagens está descrito no módulo [`usinagem`](crate::usinagem).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chapa {
    pub movel: Id<Movel>,
    /// Nome dado pelo usuário; `None` usa o nome do papel.
    pub nome: Option<String>,
    pub origem: Origem,
    pub papel: Papel,
    pub comprimento: Medida,
    pub largura: Medida,
    pub espessura: Medida,
    /// Material do tipo chapa.
    pub material: Id<Material>,
    pub veio: Veio,
    pub fitas: Fitas,
    pub usinagens: Vec<Usinagem>,
    /// Posição da chapa dentro do móvel: leva o sistema local da chapa para o do móvel.
    pub posicao: Transformacao,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Número fixo da peça dentro do móvel (1, 2, 3...), a última parte do número da etiqueta
    /// (`C-03-12`: ambiente, móvel, peça). Vem do contador
    /// [`Movel::proximo_numero_peca`](crate::Movel::proximo_numero_peca), que só cresce: o
    /// número **nunca é reaproveitado**, nem quando a chapa é removida, e é único dentro do
    /// móvel. Acrescentar, remover ou recalcular chapas não muda o número das outras.
    ///
    /// A transação dá o número a toda chapa nova ([`Projeto::transacao`](crate::Projeto::transacao)),
    /// e uma chapa trocada por [`Tx::substituir`](crate::Tx::substituir) com `numero == 0`
    /// mantém o que tinha. `0` = ainda sem número (arquivo antigo);
    /// [`Tx::numerar_pendentes`](crate::Tx::numerar_pendentes) dá o número. Ausente no JSON vale
    /// `0`, e `0` não é gravado.
    #[serde(default, skip_serializing_if = "numero_zero")]
    pub numero: u32,
}

impl Chapa {
    /// Comprimento, largura e espessura.
    pub const fn dimensoes(&self) -> Dimensoes {
        Dimensoes {
            comprimento: self.comprimento,
            largura: self.largura,
            espessura: self.espessura,
        }
    }

    /// A chave estável, se a chapa foi gerada pela receita.
    pub fn chave(&self) -> Option<&Chave> {
        self.origem.chave()
    }

    /// Se a chapa é uma prateleira (papel `PrateleiraRegulavel` ou `PrateleiraFixa`). As
    /// contas de caixa de trecho (planta, encaixe no canto) as deixam de fora: a prateleira de
    /// canto é do trecho que passa, mas fica dentro do vão do que para.
    pub fn e_prateleira(&self) -> bool {
        matches!(
            self.papel,
            Papel::PrateleiraRegulavel | Papel::PrateleiraFixa
        )
    }

    /// Se a chapa conta na caixa do móvel (encaixe na parede, planta, vistas e cotas). A chapa de
    /// arremate (`Papel::Fechamento`) fica de fora: a sobra e a folga dela não mudam a medida do
    /// móvel, que é a da caixa e da frente.
    pub fn conta_na_caixa_do_movel(&self) -> bool {
        self.papel != Papel::Fechamento
    }

    /// Nome para a etiqueta e a lista de corte: o dado pelo usuário ou o do papel.
    pub fn nome_exibido(&self) -> &str {
        self.nome
            .as_deref()
            .unwrap_or_else(|| self.papel.descricao())
    }

    /// Tamanho de uma face desta chapa (ver [`Face::tamanho`]).
    pub const fn tamanho_face(&self, face: Face) -> (Medida, Medida) {
        face.tamanho(self.dimensoes())
    }

    /// Ponto local desta chapa para um ponto de face (ver [`Face::ponto_local`]).
    pub fn ponto_local(&self, face: Face, x: Medida, y: Medida, profundidade: Medida) -> Ponto3 {
        face.ponto_local(self.dimensoes(), x, y, profundidade)
    }

    /// As partes retangulares da chapa, no sistema local dela: cada uma é `[x0, x1, y0, y1]`
    /// (x de 0 a comprimento, y de 0 a largura), e juntas cobrem a chapa menos os recortes.
    ///
    /// Só entram os [`Usinagem::Recorte`] cujo contorno é um retângulo alinhado aos eixos (4
    /// pontos, em qualquer ordem, cada um num canto do retângulo). Recorte de outra forma é
    /// ignorado: a chapa fica inteira, como sem recorte. Recorte fora da chapa, ou que só
    /// toca a chapa, não tira nada. Sem recorte (ou com recortes ignorados), a chapa inteira é
    /// uma parte só. Chapa sem área (comprimento ou largura não positivos) não tem parte.
    ///
    /// A conta é por grade: as bordas da chapa e dos recortes cortam a face em células, e ficam
    /// as células fora de todo recorte. Células vizinhas da mesma faixa se juntam, e faixas
    /// vizinhas com o mesmo trecho se juntam também, então um recorte de canto dá duas partes.
    pub fn partes_retangulares(&self) -> Vec<[Medida; 4]> {
        let (comprimento, largura) = (self.comprimento.um(), self.largura.um());
        if comprimento <= 0 || largura <= 0 {
            return Vec::new();
        }
        let recortes: Vec<[i32; 4]> = self
            .usinagens
            .iter()
            .filter_map(|u| match u {
                Usinagem::Recorte { contorno, .. } => retangulo_alinhado(contorno),
                _ => None,
            })
            .filter_map(|r| recortado_na_chapa(r, comprimento, largura))
            .collect();

        let mut xs = vec![0, comprimento];
        let mut ys = vec![0, largura];
        for r in &recortes {
            xs.extend([r[0], r[1]]);
            ys.extend([r[2], r[3]]);
        }
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();

        // Cada faixa de y (uma linha de células) dá os trechos de x que sobram; faixa de y com
        // um trecho igual ao da faixa de baixo estende a parte de baixo em vez de abrir outra.
        let mut partes: Vec<[i32; 4]> = Vec::new();
        let mut abertas: Vec<[i32; 4]> = Vec::new();
        for faixa_y in ys.windows(2) {
            let (y0, y1) = (faixa_y[0], faixa_y[1]);
            let mut trechos: Vec<(i32, i32)> = Vec::new();
            for faixa_x in xs.windows(2) {
                let (x0, x1) = (faixa_x[0], faixa_x[1]);
                let coberta = recortes
                    .iter()
                    .any(|r| r[0] <= x0 && x1 <= r[1] && r[2] <= y0 && y1 <= r[3]);
                if coberta {
                    continue;
                }
                match trechos.last_mut() {
                    Some(ultimo) if ultimo.1 == x0 => ultimo.1 = x1,
                    _ => trechos.push((x0, x1)),
                }
            }
            let mut proximas = Vec::new();
            for (x0, x1) in trechos {
                let estendida = abertas
                    .iter()
                    .position(|r| r[0] == x0 && r[1] == x1 && r[3] == y0);
                match estendida {
                    Some(i) => {
                        let mut r = abertas.swap_remove(i);
                        r[3] = y1;
                        proximas.push(r);
                    }
                    None => proximas.push([x0, x1, y0, y1]),
                }
            }
            partes.append(&mut abertas);
            abertas = proximas;
        }
        partes.append(&mut abertas);

        partes
            .into_iter()
            .map(|parte| parte.map(Medida::de_um))
            .collect()
    }

    /// As arestas que os recortes criam na borda da peça: as arestas de cada [`Usinagem::Recorte`]
    /// que não ficam inteiras sobre uma das quatro bordas do retângulo `[0, comprimento] ×
    /// [0, largura]` (tolerância de 1 µm). Cada aresta sai com a `fita` do recorte (`None` sem
    /// fita). Vale para qualquer contorno: o retângulo de canto dá as duas arestas de dentro, e o
    /// triângulo de canto dá só a hipotenusa.
    pub fn arestas_de_recorte(&self) -> Vec<(Ponto2, Ponto2, Option<Id<Material>>)> {
        let (comprimento, largura) = (self.comprimento.um(), self.largura.um());
        let mut arestas = Vec::new();
        for usinagem in &self.usinagens {
            let Usinagem::Recorte { contorno, fita, .. } = usinagem else {
                continue;
            };
            for (a, b) in arestas_do_contorno(contorno) {
                if a != b && !sobre_borda(a, b, comprimento, largura) {
                    arestas.push((a, b, *fita));
                }
            }
        }
        arestas
    }

    /// Se a chapa só tem chanfro nos recortes: cada [`Usinagem::Recorte`] de três pontos ou mais tem
    /// exatamente uma aresta que não fica sobre uma borda da chapa (o canto diagonal). O recorte
    /// curvo e o furo que atravessa têm mais de uma, então não são chanfro. Sem recorte, vale
    /// verdadeiro. Conta na medida final da chapa: o desconto de fita e a sobra não entram.
    pub fn so_tem_chanfro(&self) -> bool {
        let (comprimento, largura) = (self.comprimento.um(), self.largura.um());
        self.contornos_de_recorte()
            .filter(|c| c.len() >= 3)
            .all(|c| {
                arestas_do_contorno(c)
                    .filter(|&(a, b)| a != b && !sobre_borda(a, b, comprimento, largura))
                    .count()
                    == 1
            })
    }

    /// As partes da chapa como polígonos convexos anti-horários: as de
    /// [`partes_retangulares`](Self::partes_retangulares), cada uma recortada pelo semiplano de
    /// dentro de cada **chanfro** (recorte convexo, não retangular, com exatamente uma aresta
    /// fora das bordas da chapa; o semiplano de dentro é o lado dessa aresta oposto ao recorte).
    /// Parte que fica sem área sai da lista. Se algum recorte é nem retângulo nem chanfro (losango,
    /// triângulo com mais de uma aresta por dentro, contorno côncavo) e é simples (ver
    /// [`contorno_simples`]), a chapa inteira é cortada por todos os recortes simples, pela região
    /// de [`partes_da_regiao`]: as partes saem convexas. Recorte que não é simples (se cruza, ou não
    /// tem área) segue ignorado, como em `partes_retangulares`: a chapa fica inteira nessa parte.
    pub fn partes_poligonais(&self) -> Vec<Vec<Ponto2>> {
        if self.tem_contorno_livre() {
            return self.partes_pela_regiao();
        }
        let (comprimento, largura) = (self.comprimento.um(), self.largura.um());
        let chanfros: Vec<Chanfro> = self
            .usinagens
            .iter()
            .filter_map(|u| match u {
                Usinagem::Recorte { contorno, .. } => chanfro_de(contorno, comprimento, largura),
                _ => None,
            })
            .collect();
        self.partes_retangulares()
            .into_iter()
            .filter_map(|[x0, x1, y0, y1]| {
                let inteiro = vec![
                    Ponto2::novo(x0, y0),
                    Ponto2::novo(x1, y0),
                    Ponto2::novo(x1, y1),
                    Ponto2::novo(x0, y1),
                ];
                let parte = chanfros
                    .iter()
                    .fold(inteiro, |parte, ch| recortar_pelo_chanfro(&parte, ch));
                (parte.len() >= 3 && area_dobrada(&parte) > 0).then_some(parte)
            })
            .collect()
    }
    /// Se algum [`Usinagem::Recorte`] não é simples (se cruza, ou não tem área), e por isso fica
    /// fora de [`partes_poligonais`](Self::partes_poligonais). Retângulo alinhado não conta, em
    /// qualquer ordem de pontos. A vista de marcenaria não tapa linha
    /// atrás de peça com recorte assim (a aresta fica visível) e avisa.
    pub fn tem_recorte_ignorado(&self) -> bool {
        self.contornos_de_recorte()
            .any(|c| retangulo_alinhado(c).is_none() && !contorno_simples(&pontos_i64(c)))
    }

    /// Os contornos de todos os recortes da chapa, na ordem.
    fn contornos_de_recorte(&self) -> impl Iterator<Item = &[Ponto2]> + '_ {
        self.usinagens.iter().filter_map(|u| match u {
            Usinagem::Recorte { contorno, .. } => Some(contorno.as_slice()),
            _ => None,
        })
    }

    /// Se a chapa tem contorno livre: algum recorte é nem retângulo nem chanfro (losango, L, furo
    /// redondo, ...) e é simples. Nesse caso a chapa vai pela região (ver
    /// [`partes_poligonais`](Self::partes_poligonais)), e as vistas de marcenaria juntam as linhas
    /// de cada peça por reta só para ela: peça de canto ou retangular segue como antes.
    pub fn tem_contorno_livre(&self) -> bool {
        let (comprimento, largura) = (self.comprimento.um(), self.largura.um());
        self.contornos_de_recorte().any(|c| {
            retangulo_alinhado(c).is_none()
                && chanfro_de(c, comprimento, largura).is_none()
                && contorno_simples(&pontos_i64(c))
        })
    }

    /// A chapa inteira cortada por todos os recortes simples: partes convexas anti-horárias.
    fn partes_pela_regiao(&self) -> Vec<Vec<Ponto2>> {
        let (c, l) = (
            i64::from(self.comprimento.um()),
            i64::from(self.largura.um()),
        );
        let mut contornos = vec![vec![[0, 0], [c, 0], [c, l], [0, l]]];
        contornos.extend(self.contornos_de_recorte().filter_map(contorno_da_regiao));
        partes_da_regiao(&contornos, |d| d[0] && !d[1..].iter().any(|&x| x))
            .into_iter()
            .filter_map(|parte| {
                parte
                    .into_iter()
                    .map(|[x, y]| Some(Ponto2::novo(medida_de_i64(x)?, medida_de_i64(y)?)))
                    .collect::<Option<Vec<Ponto2>>>()
            })
            .collect()
    }
}

/// Os pontos de um contorno em micrômetros, como `i64` (sem estourar).
fn pontos_i64(contorno: &[Ponto2]) -> Vec<[i64; 2]> {
    contorno
        .iter()
        .map(|p| [i64::from(p.x.um()), i64::from(p.y.um())])
        .collect()
}

/// A medida de um valor em micrômetros, se cabe no `i32` da medida.
fn medida_de_i64(um: i64) -> Option<Medida> {
    i32::try_from(um).ok().map(Medida::de_um)
}

/// Um chanfro da chapa: a aresta `a`-`b` que fica dentro da chapa, e o lado do semiplano que
/// sai da peça (`sinal` vezes a cruz de `b - a` com `p - a`, maior ou igual a zero, é o lado de
/// dentro). O recorte fica do outro lado.
struct Chanfro {
    a: Ponto2,
    b: Ponto2,
    sinal: i128,
}

/// As arestas de um contorno, na ordem, a última fechando no primeiro ponto.
fn arestas_do_contorno(contorno: &[Ponto2]) -> impl Iterator<Item = (Ponto2, Ponto2)> + '_ {
    (0..contorno.len()).map(move |i| (contorno[i], contorno[(i + 1) % contorno.len()]))
}

/// Se a aresta `a`-`b` fica inteira sobre uma das quatro bordas do retângulo
/// `[0, comprimento] × [0, largura]`, com tolerância de 1 µm.
fn sobre_borda(a: Ponto2, b: Ponto2, comprimento: i32, largura: i32) -> bool {
    const TOLERANCIA: i64 = 1;
    let perto = |v1: i32, v2: i32, alvo: i32| {
        (i64::from(v1) - i64::from(alvo)).abs() <= TOLERANCIA
            && (i64::from(v2) - i64::from(alvo)).abs() <= TOLERANCIA
    };
    let (ax, ay, bx, by) = (a.x.um(), a.y.um(), b.x.um(), b.y.um());
    perto(ax, bx, 0) || perto(ax, bx, comprimento) || perto(ay, by, 0) || perto(ay, by, largura)
}

/// O chanfro de um contorno, se ele é um: convexo, não retangular, com exatamente uma aresta
/// fora das bordas da chapa. `None` para qualquer outro.
fn chanfro_de(contorno: &[Ponto2], comprimento: i32, largura: i32) -> Option<Chanfro> {
    let n = contorno.len();
    if n < 3 || retangulo_alinhado(contorno).is_some() {
        return None;
    }
    let arestas: Vec<(Ponto2, Ponto2)> = arestas_do_contorno(contorno).collect();
    if arestas.iter().any(|(a, b)| a == b) {
        return None;
    }
    // Convexo: as curvas têm todas o mesmo sinal, e alguma não é zero.
    let curvas: Vec<i128> = (0..n)
        .map(|i| {
            let (p0, p1, p2) = (contorno[i], contorno[(i + 1) % n], contorno[(i + 2) % n]);
            cruz(xy(p0), xy(p1), xy(p2))
        })
        .collect();
    let todas_positivas = curvas.iter().all(|&c| c >= 0);
    let todas_negativas = curvas.iter().all(|&c| c <= 0);
    if !(todas_positivas || todas_negativas) || curvas.iter().all(|&c| c == 0) {
        return None;
    }
    let mut fora = arestas
        .iter()
        .enumerate()
        .filter(|(_, (a, b))| !sobre_borda(*a, *b, comprimento, largura))
        .map(|(i, _)| i);
    let i = fora.next()?;
    if fora.next().is_some() {
        return None;
    }
    let (a, b) = arestas[i];
    // O lado do recorte: o do primeiro vértice fora da aresta (convexo, todos do mesmo lado).
    let lado_do_recorte = contorno
        .iter()
        .map(|&c| cruz(xy(a), xy(b), xy(c)))
        .find(|&c| c != 0)?;
    Some(Chanfro {
        a,
        b,
        sinal: if lado_do_recorte > 0 { -1 } else { 1 },
    })
}

/// Corta um polígono convexo pelo semiplano de dentro do chanfro (Sutherland-Hodgman): o que
/// fica do lado de dentro, com os pontos de corte arredondados ao micrômetro.
fn recortar_pelo_chanfro(poligono: &[Ponto2], chanfro: &Chanfro) -> Vec<Ponto2> {
    let lado = |p: Ponto2| chanfro.sinal * cruz(xy(chanfro.a), xy(chanfro.b), xy(p));
    let n = poligono.len();
    let mut saida = Vec::new();
    for i in 0..n {
        let (p, q) = (poligono[i], poligono[(i + 1) % n]);
        let (sp, sq) = (lado(p), lado(q));
        if sp >= 0 {
            saida.push(p);
        }
        if (sp > 0 && sq < 0) || (sp < 0 && sq > 0) {
            let t = sp as f64 / (sp - sq) as f64;
            let x = f64::from(p.x.um()) + t * f64::from(q.x.um() - p.x.um());
            let y = f64::from(p.y.um()) + t * f64::from(q.y.um() - p.y.um());
            saida.push(Ponto2::novo(
                Medida::de_um(x.round() as i32),
                Medida::de_um(y.round() as i32),
            ));
        }
    }
    saida
}

/// Coordenadas de um ponto em micrômetros, em `i128` (a conta de cruz não estoura).
fn xy(p: Ponto2) -> (i128, i128) {
    (i128::from(p.x.um()), i128::from(p.y.um()))
}

/// Produto vetorial de `(b - a)` por `(c - a)`, em micrômetros²: positivo se `c` está à esquerda
/// da reta de `a` para `b`.
fn cruz(a: (i128, i128), b: (i128, i128), c: (i128, i128)) -> i128 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// Dobro da área de um polígono (fórmula de Gauss), positivo se anti-horário.
fn area_dobrada(poligono: &[Ponto2]) -> i128 {
    let n = poligono.len();
    (0..n)
        .map(|i| {
            let ((x0, y0), (x1, y1)) = (xy(poligono[i]), xy(poligono[(i + 1) % n]));
            x0 * y1 - x1 * y0
        })
        .sum()
}

/// `[x0, x1, y0, y1]` em micrômetros se o contorno é um retângulo alinhado aos eixos com área
/// (4 pontos, um em cada canto, em qualquer ordem); `None` para qualquer outro contorno.
fn retangulo_alinhado(contorno: &[Ponto2]) -> Option<[i32; 4]> {
    if contorno.len() != 4 {
        return None;
    }
    let x0 = contorno.iter().map(|p| p.x.um()).min()?;
    let x1 = contorno.iter().map(|p| p.x.um()).max()?;
    let y0 = contorno.iter().map(|p| p.y.um()).min()?;
    let y1 = contorno.iter().map(|p| p.y.um()).max()?;
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    // Cada ponto num canto (x mínimo ou máximo, y mínimo ou máximo), e os quatro cantos
    // diferentes: então é o retângulo inteiro.
    let mut cantos = [false; 4];
    for p in contorno {
        let (x, y) = (p.x.um(), p.y.um());
        if (x != x0 && x != x1) || (y != y0 && y != y1) {
            return None;
        }
        let i = usize::from(x == x1) * 2 + usize::from(y == y1);
        if cantos[i] {
            return None;
        }
        cantos[i] = true;
    }
    Some([x0, x1, y0, y1])
}

/// O contorno do recorte como entra na região: o retângulo alinhado (em qualquer ordem de pontos)
/// sai em volta anti-horária; o contorno simples sai como veio; o resto não entra (`None`).
fn contorno_da_regiao(contorno: &[Ponto2]) -> Option<Vec<[i64; 2]>> {
    if let Some([x0, x1, y0, y1]) = retangulo_alinhado(contorno) {
        let (x0, x1) = (i64::from(x0), i64::from(x1));
        let (y0, y1) = (i64::from(y0), i64::from(y1));
        return Some(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
    }
    let pontos = pontos_i64(contorno);
    contorno_simples(&pontos).then_some(pontos)
}

/// O retângulo recortado à chapa `[0, comprimento] × [0, largura]`; `None` se não sobra área.
fn recortado_na_chapa(r: [i32; 4], comprimento: i32, largura: i32) -> Option<[i32; 4]> {
    let x0 = r[0].max(0);
    let x1 = r[1].min(comprimento);
    let y0 = r[2].max(0);
    let y1 = r[3].min(largura);
    (x0 < x1 && y0 < y1).then_some([x0, x1, y0, y1])
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::usinagem::OrigemUsinagem;

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).expect("medida")
    }

    fn ponto(x: f64, y: f64) -> Ponto2 {
        Ponto2::novo(mm(x), mm(y))
    }

    fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
        Usinagem::Recorte {
            contorno: pontos.iter().map(|&(x, y)| ponto(x, y)).collect(),
            origem: OrigemUsinagem::Receita,
            fita: None,
        }
    }

    /// Chapa de `comprimento × largura`, sem ferragem nem fita, com as usinagens dadas.
    fn chapa(comprimento: f64, largura: f64, usinagens: Vec<Usinagem>) -> Chapa {
        Chapa {
            movel: Id::novo(),
            nome: None,
            origem: Origem::Manual,
            papel: Papel::LateralEsquerda,
            comprimento: mm(comprimento),
            largura: mm(largura),
            espessura: mm(18.0),
            material: Id::novo(),
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens,
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
            numero: 0,
        }
    }

    /// As partes em milímetros, `[x0, x1, y0, y1]`, na ordem em que saem.
    fn partes_mm(c: &Chapa) -> Vec<[f64; 4]> {
        c.partes_retangulares()
            .iter()
            .map(|p| p.map(|m| m.mm()))
            .collect()
    }

    /// Área total das partes, em mm².
    fn area(partes: &[[f64; 4]]) -> f64 {
        partes.iter().map(|p| (p[1] - p[0]) * (p[3] - p[2])).sum()
    }

    #[test]
    fn sem_recorte_e_a_chapa_inteira() {
        let c = chapa(600.0, 400.0, vec![]);
        assert_eq!(partes_mm(&c), vec![[0.0, 600.0, 0.0, 400.0]]);
    }

    #[test]
    fn recorte_de_canto_deixa_duas_partes() {
        // Canto de 100 × 150 tirado da origem: sobram a faixa de cima (x de 100 a 600, y de 0 a
        // 150) e a de baixo (toda a largura, y de 150 a 400).
        let c = chapa(
            600.0,
            400.0,
            vec![recorte(&[
                (0.0, 0.0),
                (100.0, 0.0),
                (100.0, 150.0),
                (0.0, 150.0),
            ])],
        );
        let partes = partes_mm(&c);
        assert_eq!(
            partes,
            vec![[100.0, 600.0, 0.0, 150.0], [0.0, 600.0, 150.0, 400.0]]
        );
        assert!((area(&partes) - (240_000.0 - 15_000.0)).abs() < 1e-6);
    }

    #[test]
    fn dois_recortes_nos_dois_cantos_de_baixo() {
        let c = chapa(
            600.0,
            400.0,
            vec![
                recorte(&[(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)]),
                recorte(&[(500.0, 0.0), (600.0, 0.0), (600.0, 150.0), (500.0, 150.0)]),
            ],
        );
        let partes = partes_mm(&c);
        assert_eq!(
            partes,
            vec![[100.0, 500.0, 0.0, 150.0], [0.0, 600.0, 150.0, 400.0]]
        );
        assert!((area(&partes) - (240_000.0 - 30_000.0)).abs() < 1e-6);
    }

    #[test]
    fn recorte_com_pontos_em_outra_ordem_ainda_e_retangulo() {
        let c = chapa(
            600.0,
            400.0,
            vec![recorte(&[
                (100.0, 0.0),
                (0.0, 150.0),
                (100.0, 150.0),
                (0.0, 0.0),
            ])],
        );
        assert_eq!(partes_mm(&c).len(), 2);
    }

    #[test]
    fn retangulo_com_pontos_em_ordem_cruzada_entra_na_regiao_e_nao_e_ignorado() {
        // Retângulo de 200 × 100 mm com os pontos em ordem cruzada (o contorno se cruza, mas é
        // retângulo alinhado), e um losango de 100 mm de diagonal fora dele, na mesma chapa.
        let gravata = recorte(&[
            (100.0, 100.0),
            (300.0, 200.0),
            (300.0, 100.0),
            (100.0, 200.0),
        ]);
        let losango = recorte(&[
            (500.0, 250.0),
            (550.0, 300.0),
            (500.0, 350.0),
            (450.0, 300.0),
        ]);
        let c = chapa(600.0, 400.0, vec![gravata, losango]);
        assert!(!c.tem_recorte_ignorado());
        let area_das_partes: f64 = c
            .partes_poligonais()
            .iter()
            .map(|p| {
                let n = p.len();
                let dobro: f64 = (0..n)
                    .map(|i| {
                        let (a, b) = (&p[i], &p[(i + 1) % n]);
                        a.x.mm() * b.y.mm() - b.x.mm() * a.y.mm()
                    })
                    .sum();
                dobro.abs() / 2.0
            })
            .sum();
        // 240 000 mm² da chapa, menos 20 000 do retângulo e 5 000 do losango.
        assert!((area_das_partes - 215_000.0).abs() < 1e-3);
    }

    #[test]
    fn recorte_que_nao_e_retangulo_e_ignorado() {
        // Losango (os quatro pontos no meio das arestas): não está nos cantos da caixa.
        let losango = recorte(&[(300.0, 0.0), (600.0, 200.0), (300.0, 400.0), (0.0, 200.0)]);
        // Triângulo, e um quadrilátero com dois pontos iguais (não cobre os quatro cantos).
        let triangulo = recorte(&[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
        let repetido = recorte(&[(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (100.0, 150.0)]);
        for r in [losango, triangulo, repetido] {
            let c = chapa(600.0, 400.0, vec![r]);
            assert_eq!(partes_mm(&c), vec![[0.0, 600.0, 0.0, 400.0]]);
        }
    }

    #[test]
    fn recorte_fora_da_chapa_nao_tira_nada() {
        let fora = recorte(&[(700.0, 0.0), (800.0, 0.0), (800.0, 100.0), (700.0, 100.0)]);
        // Só encosta na borda direita: não tem área dentro da chapa.
        let encostado = recorte(&[(600.0, 0.0), (700.0, 0.0), (700.0, 100.0), (600.0, 100.0)]);
        let c = chapa(600.0, 400.0, vec![fora, encostado]);
        assert_eq!(partes_mm(&c), vec![[0.0, 600.0, 0.0, 400.0]]);
    }

    #[test]
    fn recorte_que_passa_da_borda_tira_so_o_pedaco_de_dentro() {
        // Canto que sai 50 mm para fora da chapa em x: dentro sobram 50 mm de 0 a 150 em y.
        let c = chapa(
            600.0,
            400.0,
            vec![recorte(&[
                (-50.0, 0.0),
                (50.0, 0.0),
                (50.0, 150.0),
                (-50.0, 150.0),
            ])],
        );
        let partes = partes_mm(&c);
        assert_eq!(
            partes,
            vec![[50.0, 600.0, 0.0, 150.0], [0.0, 600.0, 150.0, 400.0]]
        );
    }

    #[test]
    fn chapa_sem_area_nao_tem_parte() {
        assert!(chapa(0.0, 400.0, vec![]).partes_retangulares().is_empty());
    }

    /// Recorte com fita nas arestas que ele cria.
    fn recorte_com_fita(pontos: &[(f64, f64)], fita: Option<Id<Material>>) -> Usinagem {
        Usinagem::Recorte {
            contorno: pontos.iter().map(|&(x, y)| ponto(x, y)).collect(),
            origem: OrigemUsinagem::Receita,
            fita,
        }
    }

    /// Os polígonos em milímetros, como pares `(x, y)`.
    fn poligonos_mm(c: &Chapa) -> Vec<Vec<(f64, f64)>> {
        c.partes_poligonais()
            .iter()
            .map(|p| p.iter().map(|q| (q.x.mm(), q.y.mm())).collect())
            .collect()
    }

    /// Área de um polígono em mm² (fórmula de Gauss).
    fn area_poligono(p: &[(f64, f64)]) -> f64 {
        let n = p.len();
        let dobro: f64 = (0..n)
            .map(|i| p[i].0 * p[(i + 1) % n].1 - p[(i + 1) % n].0 * p[i].1)
            .sum();
        dobro / 2.0
    }

    #[test]
    fn recorte_ignorado_so_quando_nao_e_simples() {
        // Sem recorte, e com retângulo, chanfro ou losango: nada é ignorado.
        assert!(!chapa(500.0, 400.0, vec![]).tem_recorte_ignorado());
        let retangulo = recorte(&[
            (100.0, 100.0),
            (200.0, 100.0),
            (200.0, 200.0),
            (100.0, 200.0),
        ]);
        assert!(!chapa(500.0, 400.0, vec![retangulo]).tem_recorte_ignorado());
        let chanfro = recorte(&[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
        assert!(!chapa(500.0, 400.0, vec![chanfro]).tem_recorte_ignorado());
        // Losango no meio da chapa: convexo e simples, então é tratado, não ignorado.
        let losango = recorte(&[
            (200.0, 100.0),
            (300.0, 200.0),
            (200.0, 300.0),
            (100.0, 200.0),
        ]);
        assert!(!chapa(500.0, 400.0, vec![losango]).tem_recorte_ignorado());
        // Contorno que se cruza (em 8): não é simples, então é ignorado e a chapa fica inteira.
        let oito = recorte(&[
            (100.0, 100.0),
            (300.0, 200.0),
            (100.0, 300.0),
            (300.0, 100.0),
        ]);
        let c = chapa(500.0, 400.0, vec![oito]);
        assert!(c.tem_recorte_ignorado());
        assert_eq!(
            partes_mm(&c).len(),
            1,
            "a chapa segue inteira, como sem recorte"
        );
    }

    #[test]
    fn arestas_do_triangulo_de_canto_sao_so_a_hipotenusa() {
        let fita = Some(Id::novo());
        let c = chapa(
            322.0,
            900.0,
            vec![recorte_com_fita(
                &[(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)],
                fita,
            )],
        );
        let arestas = c.arestas_de_recorte();
        assert_eq!(arestas.len(), 1);
        let (a, b, f) = arestas[0];
        assert_eq!((a, b), (ponto(322.0, 322.0), ponto(0.0, 0.0)));
        assert_eq!(f, fita);
    }

    #[test]
    fn arestas_do_retangulo_de_canto_sao_as_duas_de_dentro() {
        let c = chapa(
            600.0,
            400.0,
            vec![recorte_com_fita(
                &[(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)],
                None,
            )],
        );
        let arestas = c.arestas_de_recorte();
        assert_eq!(arestas.len(), 2);
        assert_eq!(
            (arestas[0].0, arestas[0].1),
            (ponto(100.0, 0.0), ponto(100.0, 150.0))
        );
        assert_eq!(
            (arestas[1].0, arestas[1].1),
            (ponto(100.0, 150.0), ponto(0.0, 150.0))
        );
        assert!(arestas.iter().all(|a| a.2.is_none()));
    }

    #[test]
    fn trapezio_da_base_de_b_e_uma_parte_de_quatro_pontos() {
        // Triângulo de canto (a base de B): as pernas estão nas bordas, a hipotenusa é o chanfro.
        let c = chapa(
            322.0,
            900.0,
            vec![recorte_com_fita(
                &[(0.0, 0.0), (322.0, 0.0), (322.0, 322.0)],
                Some(Id::novo()),
            )],
        );
        let partes = poligonos_mm(&c);
        assert_eq!(partes.len(), 1);
        assert_eq!(partes[0].len(), 4);
        for esperado in [(0.0, 0.0), (322.0, 322.0), (322.0, 900.0), (0.0, 900.0)] {
            assert!(partes[0].contains(&esperado), "falta {esperado:?}");
        }
        // 322 × 900 menos o triângulo de 322 × 322 / 2 = 51 842 mm².
        assert!((area_poligono(&partes[0]) - 237_958.0).abs() < 1e-3);
    }

    #[test]
    fn prateleira_de_canto_retangulo_mais_chanfro_soma_as_areas() {
        // Retângulo de fora (canto de 100 × 150, sem fita) e chanfro de 200 × 200 no canto
        // oposto: 240 000 − 15 000 − 20 000 = 205 000 mm² em duas partes.
        let c = chapa(
            600.0,
            400.0,
            vec![
                recorte_com_fita(
                    &[(0.0, 0.0), (100.0, 0.0), (100.0, 150.0), (0.0, 150.0)],
                    None,
                ),
                recorte_com_fita(
                    &[(600.0, 0.0), (600.0, 200.0), (400.0, 0.0)],
                    Some(Id::novo()),
                ),
            ],
        );
        let partes = poligonos_mm(&c);
        assert_eq!(partes.len(), 2);
        let soma: f64 = partes.iter().map(|p| area_poligono(p)).sum();
        assert!((soma - 205_000.0).abs() < 1e-3, "área {soma}");
        for p in &partes {
            assert!(area_poligono(p) > 0.0, "polígono anti-horário: {p:?}");
        }
    }

    #[test]
    fn chapa_sem_recorte_e_um_retangulo_so() {
        let c = chapa(600.0, 400.0, vec![]);
        let partes = poligonos_mm(&c);
        assert_eq!(
            partes,
            vec![vec![(0.0, 0.0), (600.0, 0.0), (600.0, 400.0), (0.0, 400.0)]]
        );
    }

    /// Pontos de um arco de círculo, em milímetros, de `ini` a `fim` graus em `passos` partes.
    fn arco_mm(cx: f64, cy: f64, r: f64, ini: f64, fim: f64, passos: usize) -> Vec<Ponto2> {
        (0..=passos)
            .map(|k| {
                let g = (ini + (fim - ini) * k as f64 / passos as f64).to_radians();
                ponto(cx + r * g.cos(), cy + r * g.sin())
            })
            .collect()
    }

    /// Se o polígono em milímetros é convexo e anti-horário (curvas só à esquerda ou retas).
    fn convexo_mm(p: &[(f64, f64)]) -> bool {
        let n = p.len();
        n >= 3
            && (0..n).all(|i| {
                let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
                (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) >= -1e-9
            })
    }

    #[test]
    fn losango_no_meio_sai_como_chapa_menos_losango() {
        // Losango de diagonais 600 e 400 num retângulo de 600 × 400: sobram 120 000 mm².
        let losango = recorte(&[(300.0, 0.0), (600.0, 200.0), (300.0, 400.0), (0.0, 200.0)]);
        let c = chapa(600.0, 400.0, vec![losango]);
        assert!(!c.tem_recorte_ignorado());
        let partes = poligonos_mm(&c);
        assert!(partes.iter().all(|p| convexo_mm(p)));
        let soma: f64 = partes.iter().map(|p| area_poligono(p)).sum();
        assert!((soma - 120_000.0).abs() < 1e-6, "área {soma}");
    }

    #[test]
    fn chanfro_e_losango_na_mesma_chapa_tiram_as_duas_areas() {
        let chanfro = recorte(&[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
        let losango = recorte(&[
            (300.0, 150.0),
            (350.0, 200.0),
            (300.0, 250.0),
            (250.0, 200.0),
        ]);
        let c = chapa(600.0, 400.0, vec![chanfro, losango]);
        assert!(!c.tem_recorte_ignorado());
        let partes = poligonos_mm(&c);
        assert!(partes.iter().all(|p| convexo_mm(p)));
        let soma: f64 = partes.iter().map(|p| area_poligono(p)).sum();
        // 240 000 − 5 000 (chanfro) − 5 000 (losango) = 230 000 mm².
        assert!((soma - 230_000.0).abs() < 1e-6, "área {soma}");
    }

    #[test]
    fn disco_de_800_pela_chapa_sai_em_uma_parte_de_216_pontos() {
        // Canto (0, 0) com o arco de 54 lados de (400, 0) a (0, 400); os outros três por espelho.
        let mut canto = vec![ponto(0.0, 0.0)];
        canto.extend(arco_mm(400.0, 400.0, 400.0, 270.0, 180.0, 54));
        let espelha = |mx: bool, my: bool| -> Vec<Ponto2> {
            canto
                .iter()
                .map(|p| {
                    let x = if mx { 800.0 - p.x.mm() } else { p.x.mm() };
                    let y = if my { 800.0 - p.y.mm() } else { p.y.mm() };
                    ponto(x, y)
                })
                .collect()
        };
        let usinagens: Vec<Usinagem> = [
            espelha(false, false),
            espelha(true, false),
            espelha(true, true),
            espelha(false, true),
        ]
        .into_iter()
        .map(|contorno| Usinagem::Recorte {
            contorno,
            origem: OrigemUsinagem::Receita,
            fita: None,
        })
        .collect();
        let pontos_do_canto: Vec<(f64, f64)> = canto.iter().map(|p| (p.x.mm(), p.y.mm())).collect();
        let area_canto = area_poligono(&pontos_do_canto).abs();
        let c = chapa(800.0, 800.0, usinagens);
        let partes = c.partes_poligonais();
        assert_eq!(partes.len(), 1, "o disco sai como uma parte só");
        assert_eq!(partes[0].len(), 216);
        let soma: f64 = poligonos_mm(&c).iter().map(|p| area_poligono(p)).sum();
        assert!(
            (soma - (640_000.0 - 4.0 * area_canto)).abs() < 1e-3,
            "área {soma}"
        );
    }

    #[test]
    fn retangulo_e_chanfro_saem_como_antes() {
        // Retângulo no meio: a faixa de baixo, os dois pedaços do meio e a faixa de cima.
        let retangulo = recorte(&[
            (100.0, 100.0),
            (200.0, 100.0),
            (200.0, 200.0),
            (100.0, 200.0),
        ]);
        let c = chapa(600.0, 400.0, vec![retangulo]);
        assert_eq!(
            poligonos_mm(&c),
            vec![
                vec![(0.0, 0.0), (600.0, 0.0), (600.0, 100.0), (0.0, 100.0)],
                vec![(0.0, 100.0), (100.0, 100.0), (100.0, 200.0), (0.0, 200.0)],
                vec![
                    (200.0, 100.0),
                    (600.0, 100.0),
                    (600.0, 200.0),
                    (200.0, 200.0)
                ],
                vec![(0.0, 200.0), (600.0, 200.0), (600.0, 400.0), (0.0, 400.0)],
            ]
        );
        // Chanfro no canto (0, 0): o triângulo de 100 mm sai do retângulo inteiro.
        let chanfro = recorte(&[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
        let c = chapa(600.0, 400.0, vec![chanfro]);
        assert_eq!(
            poligonos_mm(&c),
            vec![vec![
                (100.0, 0.0),
                (600.0, 0.0),
                (600.0, 400.0),
                (0.0, 400.0),
                (0.0, 100.0)
            ]]
        );
    }

    #[test]
    fn contorno_que_se_cruza_segue_ignorado_nas_partes_poligonais() {
        let oito = recorte(&[
            (100.0, 100.0),
            (300.0, 200.0),
            (100.0, 300.0),
            (300.0, 100.0),
        ]);
        let c = chapa(500.0, 400.0, vec![oito]);
        assert!(c.tem_recorte_ignorado());
        assert_eq!(
            poligonos_mm(&c),
            vec![vec![(0.0, 0.0), (500.0, 0.0), (500.0, 400.0), (0.0, 400.0)]]
        );
    }
}
