//! O interior: a árvore de vãos, as divisórias e os itens de cada vão livre.
//!
//! - **Divisão vertical**: divisórias em pé entre as partes, da esquerda para a direita; cada
//!   divisória tem a chave `(nó da parte à esquerda, Divisória, 0)`, para que inserir uma
//!   parte nova não mude a chave das vizinhas. Ela se apoia nas peças de baixo e de cima do
//!   vão (junção da caixa com cada uma).
//! - **Divisão horizontal**: divisórias deitadas entre as partes, de cima para baixo; chave
//!   `(nó da parte de cima, Divisória, 0)`; junção com as peças da esquerda e da direita.
//! - Divisórias com a profundidade do vão (da frente até a face do fundo).
//! - Vão coberto por frente embutida: o interior dele (divisórias, prateleiras) começa atrás
//!   da frente, a espessura dela a partir da frente da caixa; a divisória entre duas partes
//!   recua se uma delas está atrás de frente embutida.
//! - **Prateleira fixa**: a face de cima na `altura` dada a partir do fundo do vão. As de
//!   `Proporcao` (proposta do programador) dividem o vão por igual entre elas, de baixo para
//!   cima, sem olhar o peso. Recuo da frente = `recuo_prateleira` do padrão. Junção da caixa
//!   com as peças dos lados.
//! - **Prateleiras reguláveis**: distribuídas por igual (vãos iguais entre elas), índice 0
//!   embaixo; recuo da receita e [`FOLGA_LATERAL_PRATELEIRA`] de cada lado; quatro suportes
//!   (duas colunas em cada lado).

use modelo::{Chave, Conteudo, Item, Medida, Papel, Sentido, Tamanho, Vao};

use crate::geometria::{Aabb, Eixo};
use crate::medidas::{arredondar, dividir, dividir_igual, metade, mm};
use crate::motor::chaves::indice;
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::intencao::Intencao;
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

/// Folga de cada lado entre a prateleira regulável e a lateral (proposta do programador:
/// 1 mm).
pub const FOLGA_LATERAL_PRATELEIRA: Medida = mm(1);

/// O que fecha um lado de um vão.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Limite {
    /// As chapas desse lado (as travessas são duas; sem tampo, nenhuma).
    pub chapas: Vec<Chave>,
    /// Peça externa da caixa (lateral, base, tampo) ou interna (divisória).
    pub externo: bool,
    /// Externa: coordenada da face de fora. Interna: coordenada do meio da divisória.
    pub referencia: Medida,
}

/// Geometria de um vão no móvel.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VaoGeo {
    pub no: u32,
    pub x: (Medida, Medida),
    pub y: (Medida, Medida),
    pub z: (Medida, Medida),
    pub esq: Limite,
    pub dir: Limite,
    pub baixo: Limite,
    pub cima: Limite,
}

fn n_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl Construcao<'_> {
    pub(crate) fn vao(&mut self, v: &Vao, mut g: VaoGeo) {
        if self.embutidas.contains(&v.no) {
            g.y.0 = g.y.0.max(self.m.efr);
        }
        self.vaos.insert(v.no, g.clone());
        if g.x.1 <= g.x.0 || g.y.1 <= g.y.0 || g.z.1 <= g.z.0 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                None,
                format!(
                    "o vão do nó {} não tem espaço; o conteúdo dele não foi gerado",
                    v.no
                ),
            );
            return;
        }
        match &v.conteudo {
            Conteudo::Livre(itens) => self.itens(itens, &g),
            Conteudo::Dividido { sentido, partes } => self.dividir_vao(v.no, *sentido, partes, &g),
        }
    }

    fn junta(&mut self, lados: &[&Limite], b: &Chave) {
        let pares: Vec<Chave> = lados.iter().flat_map(|l| l.chapas.clone()).collect();
        for a in pares {
            self.intencoes.push(Intencao::Juncao { a, b: b.clone() });
        }
    }

    fn dividir_vao(&mut self, no: u32, sentido: Sentido, partes: &[(Tamanho, Vao)], g: &VaoGeo) {
        let n = partes.len();
        if n == 0 {
            return;
        }
        let r = self.receita;
        let e = self.m.e;
        let mat = r.caixa.material_caixa;
        let fita = Fita::Regra(r.padrao.fita.caixa, r.caixa.material_fita_caixa);
        let tamanhos: Vec<Tamanho> = partes.iter().map(|(t, _)| *t).collect();
        let extensao = match sentido {
            Sentido::Vertical => g.x.1 - g.x.0,
            Sentido::Horizontal => g.z.1 - g.z.0,
        };
        let medidas = dividir(extensao - e * n_i32(n - 1), &tamanhos);
        if medidas.iter().any(|m| *m <= mm(0)) {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                None,
                format!(
                    "a divisão do vão do nó {no} não cabe ({extensao} para {n} partes e {} de divisórias); \
                     o conteúdo dele não foi gerado",
                    e * n_i32(n - 1)
                ),
            );
            return;
        }
        let mut anterior: Option<Limite> = None;
        let mut cursor = match sentido {
            Sentido::Vertical => g.x.0,
            Sentido::Horizontal => g.z.1,
        };
        for (i, ((_, filho), s)) in partes.iter().zip(medidas).enumerate() {
            // A divisória entre duas partes recua a espessura da frente se uma delas está
            // atrás de frente embutida.
            let embutida = self.embutidas.contains(&filho.no)
                || partes
                    .get(i + 1)
                    .is_some_and(|(_, v)| self.embutidas.contains(&v.no));
            let y_div = if embutida {
                (g.y.0.max(self.m.efr), g.y.1)
            } else {
                g.y
            };
            let mut gf = g.clone();
            gf.no = filho.no;
            let ultima = i + 1 == n;
            match sentido {
                Sentido::Vertical => {
                    gf.x = (cursor, cursor + s);
                    if let Some(l) = anterior.take() {
                        gf.esq = l;
                    }
                    if !ultima {
                        let xd = cursor + s;
                        let chave = Chave::nova(filho.no, Papel::Divisoria, 0);
                        let ok = self.nova_peca(
                            chave.clone(),
                            mat,
                            Aabb::de_faixas((xd, xd + e), y_div, g.z),
                            ori::DIVISORIA_VERTICAL,
                            fita,
                            Eixo::Z,
                        );
                        let lim = Limite {
                            chapas: if ok { vec![chave.clone()] } else { vec![] },
                            externo: false,
                            referencia: xd + metade(e),
                        };
                        if ok {
                            self.junta(&[&g.baixo, &g.cima], &chave);
                        }
                        gf.dir = lim.clone();
                        anterior = Some(lim);
                        cursor = xd + e;
                    }
                }
                Sentido::Horizontal => {
                    gf.z = (cursor - s, cursor);
                    if let Some(l) = anterior.take() {
                        gf.cima = l;
                    }
                    if !ultima {
                        let zd = cursor - s;
                        let chave = Chave::nova(filho.no, Papel::Divisoria, 0);
                        let ok = self.nova_peca(
                            chave.clone(),
                            mat,
                            Aabb::de_faixas(g.x, y_div, (zd - e, zd)),
                            ori::DEITADA,
                            fita,
                            Eixo::X,
                        );
                        let lim = Limite {
                            chapas: if ok { vec![chave.clone()] } else { vec![] },
                            externo: false,
                            referencia: zd - metade(e),
                        };
                        if ok {
                            self.junta(&[&g.esq, &g.dir], &chave);
                        }
                        gf.baixo = lim.clone();
                        anterior = Some(lim);
                        cursor = zd - e;
                    }
                }
            }
            self.vao(filho, gf);
        }
    }

    fn itens(&mut self, itens: &[Item], g: &VaoGeo) {
        let e = self.m.e;
        let altura = g.z.1 - g.z.0;
        // Prateleiras fixas por proporção: vãos iguais entre elas, de baixo para cima.
        let proporcionais = itens
            .iter()
            .filter(|i| {
                matches!(
                    i,
                    Item::PrateleiraFixa {
                        altura: Tamanho::Proporcao(_),
                        ..
                    }
                )
            })
            .count();
        let mut topos_prop = Vec::new();
        if proporcionais > 0 {
            let espacos = dividir_igual(altura - e * n_i32(proporcionais), proporcionais + 1);
            let mut z = g.z.0;
            for s in espacos.iter().take(proporcionais) {
                z = z + *s + e;
                topos_prop.push(z);
            }
        }
        let mut prox_prop = 0usize;
        for item in itens {
            match item {
                Item::PrateleiraFixa { no, altura } => {
                    let topo = match altura {
                        Tamanho::Fixo(h) => g.z.0 + arredondar(*h),
                        Tamanho::Proporcao(_) => {
                            let t = topos_prop.get(prox_prop).copied().unwrap_or(g.z.0);
                            prox_prop += 1;
                            t
                        }
                    };
                    self.prateleira_fixa(*no, topo, g);
                }
                Item::PrateleirasRegulaveis {
                    no,
                    quantidade,
                    recuo,
                } => self.prateleiras_regulaveis(*no, *quantidade, *recuo, g),
                Item::Gaveteiro {
                    no,
                    frentes,
                    corredica,
                } => self.gaveteiro(*no, frentes, *corredica, g),
            }
        }
    }

    fn prateleira_fixa(&mut self, no: u32, topo: Medida, g: &VaoGeo) {
        let r = self.receita;
        let e = self.m.e;
        let chave = Chave::nova(no, Papel::PrateleiraFixa, 0);
        if topo - e < g.z.0 || topo > g.z.1 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave),
                format!(
                    "a prateleira fixa a {} do fundo do vão não cabe nele",
                    topo - g.z.0
                ),
            );
            return;
        }
        let ok = self.nova_peca(
            chave.clone(),
            r.caixa.material_caixa,
            Aabb::de_faixas(
                g.x,
                (arredondar(r.padrao.recuo_prateleira).max(g.y.0), g.y.1),
                (topo - e, topo),
            ),
            ori::DEITADA,
            Fita::Regra(r.padrao.fita.caixa, r.caixa.material_fita_caixa),
            Eixo::X,
        );
        if ok {
            self.junta(&[&g.esq, &g.dir], &chave);
        }
    }

    fn prateleiras_regulaveis(&mut self, no: u32, quantidade: u8, recuo: Medida, g: &VaoGeo) {
        if quantidade == 0 {
            return;
        }
        let r = self.receita;
        let e = self.m.e;
        let n = usize::from(quantidade);
        let espacos = dividir_igual(g.z.1 - g.z.0 - e * n_i32(n), n + 1);
        if espacos.iter().any(|s| *s <= mm(0)) {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::nova(no, Papel::PrateleiraRegulavel, 0)),
                format!("{quantidade} prateleiras não cabem no vão do nó {}", g.no),
            );
            return;
        }
        let item = r.padrao.itens.suporte_prateleira;
        if item.is_none() {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                None,
                "o padrão construtivo não indica o suporte de prateleira; as prateleiras \
                 reguláveis ficam sem furação"
                    .into(),
            );
        }
        let x = (
            g.x.0 + FOLGA_LATERAL_PRATELEIRA,
            g.x.1 - FOLGA_LATERAL_PRATELEIRA,
        );
        if x.1 <= x.0 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::nova(no, Papel::PrateleiraRegulavel, 0)),
                format!(
                    "o vão do nó {} é estreito demais para prateleira regulável",
                    g.no
                ),
            );
            return;
        }
        let mut z = g.z.0;
        for (i, s) in espacos.iter().take(n).enumerate() {
            z += *s;
            let chave = Chave::nova(no, Papel::PrateleiraRegulavel, indice(i));
            let ok = self.nova_peca(
                chave.clone(),
                r.caixa.material_caixa,
                Aabb::de_faixas(x, (arredondar(recuo).max(g.y.0), g.y.1), (z, z + e)),
                ori::DEITADA,
                Fita::Regra(r.padrao.fita.caixa, r.caixa.material_fita_caixa),
                Eixo::X,
            );
            z += e;
            let (true, Some(item)) = (ok, item) else {
                continue;
            };
            for lado in [&g.esq, &g.dir] {
                if let Some(a) = lado.chapas.first() {
                    for fundo in [false, true] {
                        self.intencoes.push(Intencao::Suporte {
                            lateral: a.clone(),
                            prateleira: chave.clone(),
                            item,
                            fundo,
                            faixa: g.z,
                        });
                    }
                }
            }
        }
    }
}
