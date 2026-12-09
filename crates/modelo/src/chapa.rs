//! Chapa: a única fonte para lista de corte, DXF da peça e orçamento.

use serde::{Deserialize, Serialize};

use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::chave::{Chave, Origem, Papel};
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::medida::{Medida, Ponto2, Ponto3};
use crate::movel::{Movel, numero_zero};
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
}
