//! O interior: a árvore de vãos, as divisórias e os itens de cada vão livre.
//!
//! - **Divisão vertical**: divisórias em pé entre as partes, da esquerda para a direita; cada
//!   divisória tem a chave `(nó da parte à esquerda, Divisória, 0)`, para que inserir uma
//!   parte nova não mude a chave das vizinhas. Ela se apoia nas peças de baixo e de cima do
//!   vão (junção da caixa com cada uma).
//! - **Divisão horizontal**: divisórias deitadas entre as partes, de cima para baixo; chave
//!   `(nó da parte de cima, Divisória, 0)`; junção com as peças da esquerda e da direita.
//! - Divisórias com a profundidade do vão (da frente até a face do fundo).
//! - Vão coberto por frente embutida (que não seja `Aberto`): o interior dele (divisórias, prateleiras) começa atrás
//!   da frente, a espessura dela a partir da frente da caixa; a divisória entre duas partes
//!   recua se uma delas está atrás de frente embutida.
//! - **Prateleira fixa**: a face de cima na `altura` dada a partir do fundo do vão. As de
//!   `Proporcao` (proposta do programador) dividem o vão por igual entre elas, de baixo para
//!   cima, sem olhar o peso. Recuo da frente = `recuo_prateleira` do padrão. Junção da caixa
//!   com as peças dos lados. Uma fixa cuja espessura cruza a de outra fixa já colocada no
//!   mesmo vão não é gerada: pendência `MedidaImpossivel`.
//! - **Prateleiras reguláveis**: distribuídas por igual (vãos iguais entre elas), índice 0
//!   embaixo; recuo da receita na frente, `prateleira.fundo` do padrão atrás (até a face do
//!   fundo) e `prateleira.lateral` de cada lado; quatro suportes (duas colunas em cada lado).
//! - **Itens em conflito** (dois tipos de item no mesmo vão livre) não são gerados: ver
//!   [`conflitos`](crate::motor::conflitos).
//! - **Divisão sem partes** ou **só com partes fixas que não somam o vão**: pendência
//!   [`DivisaoInvalida`](crate::CodigoPendencia::DivisaoInvalida) (na segunda, a última parte
//!   fica com a diferença).

use modelo::{
    Chave, Conteudo, Id, Item, ItemFerragem, Medida, Papel, Parte, RegraFuracao,
    RegraTuboCabideiro, Sentido, Tamanho, Vao,
};

use crate::geometria::Eixo;
use crate::medidas::{arredondar, dividir, dividir_igual, meio, metade, mm};
use crate::motor::chaves::indice;
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::intencao::Intencao;
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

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
    /// O vão está dentro do vão das portas de uma frente de correr: o interior dele já recuou
    /// para o trilho (`y.0`) e as frentes de gaveta dele ficam atrás do trilho.
    pub recuado: bool,
}

/// O trecho de X que o tubo do cabideiro ocupa, num vão de trecho `x` (já com o deslocamento do
/// trecho): o desconto do comprimento da regra sai metade de cada lado, e o resto ímpar vai para
/// a direita. O tubo do motor e a barra da elevação usam esta mesma conta.
pub fn trecho_do_tubo(x: (Medida, Medida), regra: &RegraTuboCabideiro) -> (Medida, Medida) {
    let desconto = arredondar(regra.comprimento_desconto);
    let desconto_esq = arredondar(metade(desconto));
    (x.0 + desconto_esq, x.1 - (desconto - desconto_esq))
}

/// Onde um vão da receita fica no móvel, como o motor o calculou: a mesma conta que posiciona as
/// divisórias, as prateleiras e as frentes, para quem precisa **mostrar** o vão (a elevação da
/// edição do móvel) não a refazer. Sistema do móvel, em mm: X para a direita (com o
/// deslocamento do trecho), Y da frente para o fundo, Z para cima, a partir do piso (a face de
/// cima da base do trecho é `z.0` do vão da raiz).
#[derive(Clone, Debug, PartialEq)]
pub struct GeometriaDoVao {
    /// O número de nó do vão.
    pub no: u32,
    /// A posição do trecho a que o vão pertence (0 = "A").
    pub trecho: usize,
    /// É um vão livre (folha da árvore de vãos, com ou sem itens) e não um vão dividido?
    pub livre: bool,
    pub x: (Medida, Medida),
    pub y: (Medida, Medida),
    pub z: (Medida, Medida),
    /// A espessura da chapa da caixa do trecho: a das divisórias e das prateleiras do vão.
    pub espessura: Medida,
}

fn n_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl Construcao<'_> {
    pub(crate) fn vao(&mut self, v: &Vao, mut g: VaoGeo) {
        if self.embutidas.contains(&v.no) {
            g.y.0 = g.y.0.max(self.m.efr);
        }
        // Vão das portas de correr: o interior dele recua para o trilho (a subárvore herda).
        if let Some(recuo) = self.recuos.get(&v.no) {
            g.y.0 = g.y.0.max(*recuo);
            g.recuado = true;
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

    fn dividir_vao(&mut self, no: u32, sentido: Sentido, partes: &[Parte], g: &VaoGeo) {
        let n = partes.len();
        if n == 0 {
            self.pendencia(
                CodigoPendencia::DivisaoInvalida,
                None,
                format!(
                    "o vão do nó {no} está dividido em nenhuma parte; o conteúdo dele não foi \
                     gerado (deixe-o livre ou acrescente partes)"
                ),
            );
            return;
        }
        let r = self.receita;
        let e = self.m.e;
        let mat = self.trecho.caixa.material_caixa;
        let fita = Fita::Regra(r.padrao.fita.caixa, self.trecho.caixa.material_fita_caixa);
        let tamanhos: Vec<Tamanho> = partes.iter().map(|p| p.tamanho).collect();
        let extensao = match sentido {
            Sentido::Vertical => g.x.1 - g.x.0,
            Sentido::Horizontal => g.z.1 - g.z.0,
        };
        let disponivel = extensao - e * n_i32(n - 1);
        let medidas = dividir(disponivel, &tamanhos);
        self.conferir_so_fixas(no, &tamanhos, disponivel, "a divisão do vão");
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
        for (i, (Parte { vao: filho, .. }, s)) in partes.iter().zip(medidas).enumerate() {
            // A divisória entre duas partes recua a espessura da frente se uma delas está
            // atrás de frente embutida.
            let embutida = self.embutidas.contains(&filho.no)
                || partes
                    .get(i + 1)
                    .is_some_and(|p| self.embutidas.contains(&p.vao.no));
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
                        let chave = Chave::no_trecho(self.indice, filho.no, Papel::Divisoria, 0);
                        let ok = self.nova_peca(
                            chave.clone(),
                            mat,
                            ((xd, xd + e), y_div, g.z),
                            ori::DIVISORIA_VERTICAL,
                            fita.clone(),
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
                        let chave = Chave::no_trecho(self.indice, filho.no, Papel::Divisoria, 0);
                        let ok = self.nova_peca(
                            chave.clone(),
                            mat,
                            (g.x, y_div, (zd - e, zd)),
                            ori::DEITADA,
                            fita.clone(),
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

    /// Só partes fixas que não somam o espaço: a diferença vai para a última parte (como
    /// [`dividir`] faz), mas não em silêncio.
    pub(crate) fn conferir_so_fixas(
        &mut self,
        no: u32,
        tamanhos: &[Tamanho],
        disponivel: Medida,
        oque: &str,
    ) {
        if tamanhos.iter().any(|t| matches!(t, Tamanho::Proporcao(_))) {
            return;
        }
        let soma = tamanhos.iter().fold(mm(0), |s, t| match t {
            Tamanho::Fixo(m) => s + arredondar(*m),
            Tamanho::Proporcao(_) => s,
        });
        if soma != disponivel {
            self.pendencia(
                CodigoPendencia::DivisaoInvalida,
                None,
                format!(
                    "{oque} do nó {no} tem só partes fixas, que somam {soma}, e o espaço é \
                     {disponivel}; a última parte ficou com a diferença: deixe uma parte \
                     proporcional ou acerte as medidas"
                ),
            );
        }
    }

    fn itens(&mut self, todos: &[Item], g: &VaoGeo) {
        // Os itens em conflito (ver `conflitos`) não são gerados.
        let itens: Vec<Item> = todos
            .iter()
            .filter(|i| {
                !self
                    .ignorados
                    .contains(&crate::motor::conflitos::Ignorado::Item(i.no()))
            })
            .cloned()
            .collect();
        let itens = itens.as_slice();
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
        // Faixas de altura das prateleiras fixas já colocadas neste vão (base, topo, nó): duas
        // fixas que se cruzam (uma por medida e outra por proporção, ou duas medidas próximas)
        // não saem uma dentro da outra; a segunda vira pendência.
        let mut fixas: Vec<(Medida, Medida, u32)> = Vec::new();
        for item in itens {
            match item {
                Item::FerragemDeCanto { no, item } => self.ferragem_de_canto(*no, *item, g),
                Item::PrateleiraFixa { no, altura } => {
                    let topo = match altura {
                        Tamanho::Fixo(h) => g.z.0 + arredondar(*h),
                        Tamanho::Proporcao(_) => {
                            let t = topos_prop.get(prox_prop).copied().unwrap_or(g.z.0);
                            prox_prop += 1;
                            t
                        }
                    };
                    if let Some((_, _, outra)) =
                        fixas.iter().find(|(b, t, _)| topo - e < *t && *b < topo)
                    {
                        self.pendencia(
                            CodigoPendencia::MedidaImpossivel,
                            Some(Chave::no_trecho(self.indice, *no, Papel::PrateleiraFixa, 0)),
                            format!(
                                "a prateleira fixa com vão livre de {} embaixo cruza a prateleira \
                                 fixa do nó {outra}; mude a altura de uma delas",
                                topo - e - g.z.0
                            ),
                        );
                        continue;
                    }
                    if self.prateleira_fixa(*no, topo, g) {
                        fixas.push((topo - e, topo, *no));
                    }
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
                    puxador,
                    construcao,
                } => self.gaveteiro(*no, frentes, *corredica, *puxador, construcao, g),
                Item::Cabideiro {
                    tubo,
                    suporte,
                    distancia_topo,
                    ..
                } => self.cabideiro(*tubo, *suporte, *distancia_topo, g),
            }
        }
    }

    /// O cabideiro do vão: o tubo entre as duas peças do vão (a primeira de cada lado) e um
    /// suporte em cada uma (quando o item tem suporte). Sem peça de um dos lados, ou com o tubo
    /// (ou os furos do suporte) fora do vão, nada sai e a pendência diz por quê. Vão com outro
    /// item não chega aqui: `conflitos` tira os itens dele antes (ver `itens`).
    fn cabideiro(
        &mut self,
        tubo: Id<ItemFerragem>,
        suporte: Option<Id<ItemFerragem>>,
        distancia_topo: Option<Medida>,
        g: &VaoGeo,
    ) {
        let vao = g.no;
        let Some(esq) = g.esq.chapas.first().cloned() else {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                None,
                "não há peça esquerda do vão para prender o cabideiro; ele não foi colocado".into(),
            );
            return;
        };
        let Some(dir) = g.dir.chapas.first().cloned() else {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                None,
                "não há peça direita do vão para prender o cabideiro; ele não foi colocado".into(),
            );
            return;
        };
        // Distância do topo, altura da seção e desconto vêm da regra do tubo (a distância do
        // item, se ele diz outra). Sem regra de tubo, a pendência de `ferragens` acusa o item.
        let regra_tubo = match self.catalogo.item(tubo).map(|i| &i.regra) {
            Some(RegraFuracao::TuboCabideiro(r)) => Some(*r),
            _ => None,
        };
        let Some(regra) = regra_tubo else {
            // Sem a regra de tubo não há medida: a pendência diz o que falta no item; nada sai.
            let (codigo, motivo) = if self.catalogo.item(tubo).is_some() {
                (CodigoPendencia::RegraErrada, "não é de tubo de cabideiro")
            } else {
                (
                    CodigoPendencia::ItemAusente,
                    "não está no catálogo do projeto",
                )
            };
            self.pendencia(
                codigo,
                None,
                format!("o tubo do cabideiro do vão {vao} {motivo}; ele não foi colocado"),
            );
            return;
        };
        let (distancia_da_regra, altura_secao) = (regra.distancia_topo, regra.altura_secao);
        let distancia = distancia_topo.unwrap_or(distancia_da_regra);
        let z_eixo = g.z.1 - distancia;
        // O tubo e os furos do suporte (o mais alto e o mais baixo, pela regra do suporte) têm
        // de caber entre a face de cima da base e a de baixo da peça de cima do vão.
        let meio_furos = match suporte
            .and_then(|s| self.catalogo.item(s))
            .map(|i| &i.regra)
        {
            Some(RegraFuracao::SuporteCabideiro(r)) => {
                metade(r.distancia_entre_furos * (i32::from(r.furos.max(1)) - 1))
                    + metade(r.diametro_furo)
            }
            _ => Medida::ZERO,
        };
        let cabe = z_eixo - metade(altura_secao) > g.z.0
            && z_eixo + metade(altura_secao) <= g.z.1
            && z_eixo - meio_furos >= g.z.0
            && z_eixo + meio_furos <= g.z.1;
        if !cabe {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                None,
                format!(
                    "o cabideiro do vão {vao} fica a {distancia} do topo: o tubo ou os furos do \
                     suporte sairiam do vão; ele não foi colocado"
                ),
            );
            return;
        }
        let x = trecho_do_tubo(
            (g.x.0 + self.deslocamento_x, g.x.1 + self.deslocamento_x),
            &regra,
        );
        let y_centro = meio(g.y.0, g.y.1);
        self.intencoes.push(Intencao::Cabideiro {
            vao,
            tubo,
            suporte,
            esq,
            dir,
            x,
            y_centro,
            z_eixo,
        });
    }

    /// Gera a prateleira fixa; `true` se ela saiu.
    fn prateleira_fixa(&mut self, no: u32, topo: Medida, g: &VaoGeo) -> bool {
        let r = self.receita;
        let e = self.m.e;
        let chave = Chave::no_trecho(self.indice, no, Papel::PrateleiraFixa, 0);
        if topo - e < g.z.0 || topo > g.z.1 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave),
                format!(
                    "a prateleira fixa com vão livre de {} embaixo não cabe no vão",
                    topo - self.m.e - g.z.0
                ),
            );
            return false;
        }
        let ok = self.nova_peca(
            chave.clone(),
            self.trecho.caixa.material_caixa,
            (
                g.x,
                (arredondar(r.padrao.recuo_prateleira).max(g.y.0), g.y.1),
                (topo - e, topo),
            ),
            ori::DEITADA,
            Fita::Regra(r.padrao.fita.caixa, self.trecho.caixa.material_fita_caixa),
            Eixo::X,
        );
        if ok {
            self.junta(&[&g.esq, &g.dir], &chave);
        }
        ok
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
                Some(Chave::no_trecho(
                    self.indice,
                    no,
                    Papel::PrateleiraRegulavel,
                    0,
                )),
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
        let folga = arredondar(r.padrao.prateleira.lateral);
        let x = (g.x.0 + folga, g.x.1 - folga);
        if x.1 <= x.0 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::no_trecho(
                    self.indice,
                    no,
                    Papel::PrateleiraRegulavel,
                    0,
                )),
                format!(
                    "o vão do nó {} é estreito demais para prateleira regulável",
                    g.no
                ),
            );
            return;
        }
        // Da frente (recuo da receita) até a folga do fundo do padrão.
        let y = (
            arredondar(recuo).max(g.y.0),
            g.y.1 - arredondar(r.padrao.prateleira.fundo),
        );
        if y.1 <= y.0 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::no_trecho(
                    self.indice,
                    no,
                    Papel::PrateleiraRegulavel,
                    0,
                )),
                format!(
                    "o vão do nó {} é raso demais para a prateleira regulável com recuo de {}",
                    g.no, recuo
                ),
            );
            return;
        }
        let mut z = g.z.0;
        for (i, s) in espacos.iter().take(n).enumerate() {
            z += *s;
            let chave = Chave::no_trecho(self.indice, no, Papel::PrateleiraRegulavel, indice(i));
            let ok = self.nova_peca(
                chave.clone(),
                self.trecho.caixa.material_caixa,
                (x, y, (z, z + e)),
                ori::DEITADA,
                Fita::Regra(r.padrao.fita.caixa, self.trecho.caixa.material_fita_caixa),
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
