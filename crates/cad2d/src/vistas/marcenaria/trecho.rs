//! Ferramentas do trecho para a vista interna (M2) e o corte (M3): o móvel no sistema reto de um
//! trecho (sem a caixa do móvel nem a folga), as cadeias de cotas com os limites lidos das chapas
//! gravadas, as pontas ligadas a um canto de chapa, o tubo do cabideiro e os avisos comuns.

use modelo::{
    FerragemAplicada, Id, IdQualquer, LigacaoObjeto, Medida, Movel, NomeTabela, OrigemUsinagem,
    Papel, Projeto, ReferenciaObjeto, RegraFuracao, Usinagem,
};

use super::super::CodigoDeAviso;
use super::super::avaliador::{Avaliador, Ponto3, ProjecaoDaVista, limpar};
use super::super::construtor::Construtor;
use super::super::cotagem::{Extremo, extremo};
use super::super::geo::P;
use super::pecas::{Peca, pecas_do_movel};
use super::projecao::{PlanoDeVista, Quadro};

/// Quanto um cosseno pode ficar de 0 ou de 1 e ainda contar como eixo paralelo.
const TOLERANCIA_DE_EIXO: f64 = 1e-6;

/// Vão livre que conta como coluna: mais de 50 mm (µm). Exatamente 50 mm não entra.
const VAO_MINIMO_UM: i32 = 50_000;

/// Micrômetro mais próximo.
pub(super) fn um(v: f64) -> i32 {
    (v * 1000.0).round() as i32
}

// --- B1. Classificação das peças ---

/// A peça é porta ou frente (a régua não é: ela divide o vão, mas não é frente).
pub(super) fn e_frente(papel: &Papel) -> bool {
    matches!(
        papel,
        Papel::Porta | Papel::PortaCorrer | Papel::FrenteGaveta | Papel::FrenteFixa
    )
}

/// A peça é de gaveta (lateral, contrafrente, traseira ou fundo da gaveta).
pub(super) fn e_de_gaveta(papel: &Papel) -> bool {
    matches!(
        papel,
        Papel::LateralGaveta
            | Papel::ContrafrenteGaveta
            | Papel::TraseiraGaveta
            | Papel::FundoGaveta
    )
}

/// Conta na caixa do trecho: tudo, menos frente e fechamento (que ficam fora das cotas).
pub(super) fn conta_na_caixa(p: &Peca) -> bool {
    !e_frente(&p.chapa.papel) && p.chapa.papel != Papel::Fechamento
}

/// Algum eixo local da chapa é paralelo ao eixo `eixo` da vista.
pub(super) fn paralela_a(p: &Peca, eixo: usize) -> bool {
    (0..3).any(|c| (p.posicao.rotacao[eixo][c].abs() - 1.0).abs() <= TOLERANCIA_DE_EIXO)
}

/// Divide a largura do vão: peça vertical (a espessura na horizontal, ou régua).
pub(super) fn e_vertical(p: &Peca) -> bool {
    conta_na_caixa(p)
        && !e_de_gaveta(&p.chapa.papel)
        && !matches!(p.chapa.papel, Papel::Fundo | Papel::Rodape)
        && p.alinhada()
        && (p.eixo_da_espessura() == Some(0) || p.chapa.papel == Papel::Regua)
}

/// Divide a altura do vão: peça horizontal (a espessura em Z), ou rodapé com algum eixo em Z (o
/// rodapé a 45° do canto diagonal).
pub(super) fn e_horizontal(p: &Peca) -> bool {
    conta_na_caixa(p)
        && !e_de_gaveta(&p.chapa.papel)
        && p.chapa.papel != Papel::Fundo
        && ((p.alinhada() && p.eixo_da_espessura() == Some(2))
            || (p.chapa.papel == Papel::Rodape && paralela_a(p, 2)))
}

/// Inclinada (não alinhada) e que não é horizontal: não divide vão nenhum, e fica fora das cotas.
pub(super) fn fora_das_cotas(p: &Peca) -> bool {
    conta_na_caixa(p) && !p.alinhada() && !e_horizontal(p)
}

// --- B2. Caixa e limites (tudo em µm) ---

/// A caixa do trecho em µm: o mínimo e o máximo de cada eixo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Caixa {
    pub(super) min: [i32; 3],
    pub(super) max: [i32; 3],
}

/// A união das caixas das peças dadas (em µm). Vazio: `None`.
pub(super) fn caixa_de<'p, 'c: 'p>(pecas: impl Iterator<Item = &'p Peca<'c>>) -> Option<Caixa> {
    let mut caixa: Option<Caixa> = None;
    for p in pecas {
        let (min, max) = (p.min.map(um), p.max.map(um));
        caixa = Some(match caixa {
            None => Caixa { min, max },
            Some(c) => Caixa {
                min: [0, 1, 2].map(|i| c.min[i].min(min[i])),
                max: [0, 1, 2].map(|i| c.max[i].max(max[i])),
            },
        });
    }
    caixa
}

/// A caixa do trecho: as peças que contam na caixa.
pub(super) fn caixa(pecas: &[Peca]) -> Option<Caixa> {
    caixa_de(pecas.iter().filter(|p| conta_na_caixa(p)))
}

/// As pontas da caixa em X mais as faces em X de cada peça vertical que cruza a altura. `z_dobro`
/// é o dobro da altura em µm (o dobro evita meio micrômetro). Cruzar é estrito: quem só encosta na
/// altura não entra.
pub(super) fn limites_na_altura(pecas: &[Peca], caixa: &Caixa, z_dobro: i64) -> Vec<i32> {
    let mut limites = vec![caixa.min[0], caixa.max[0]];
    for p in pecas.iter().filter(|p| e_vertical(p)) {
        let (min_z, max_z) = (i64::from(um(p.min[2])), i64::from(um(p.max[2])));
        if 2 * min_z < z_dobro && z_dobro < 2 * max_z {
            limites.push(um(p.min[0]));
            limites.push(um(p.max[0]));
        }
    }
    limites.sort_unstable();
    limites.dedup();
    limites
}

/// As pontas da caixa em Z mais as faces em Z de cada peça horizontal que cruza a coluna. `x_dobro`
/// é o dobro da posição em X, em µm. Estrito, como em `limites_na_altura`.
pub(super) fn limites_na_coluna(pecas: &[Peca], caixa: &Caixa, x_dobro: i64) -> Vec<i32> {
    let mut limites = vec![caixa.min[2], caixa.max[2]];
    for p in pecas.iter().filter(|p| e_horizontal(p)) {
        let (min_x, max_x) = (i64::from(um(p.min[0])), i64::from(um(p.max[0])));
        if 2 * min_x < x_dobro && x_dobro < 2 * max_x {
            limites.push(um(p.min[2]));
            limites.push(um(p.max[2]));
        }
    }
    limites.sort_unstable();
    limites.dedup();
    limites
}

/// Os vãos de X livres (sem peça vertical, de qualquer altura) dentro da caixa, com mais de
/// `VAO_MINIMO_UM`. As pontas da caixa também limitam o vão.
pub(super) fn colunas(pecas: &[Peca], caixa: &Caixa) -> Vec<(i32, i32)> {
    let mut ocupados: Vec<(i32, i32)> = pecas
        .iter()
        .filter(|p| e_vertical(p))
        .map(|p| (um(p.min[0]), um(p.max[0])))
        .collect();
    ocupados.sort_unstable();
    let mut vaos = Vec::new();
    let mut cursor = caixa.min[0];
    for (inicio, fim) in ocupados {
        let ate = inicio.min(caixa.max[0]);
        // Em i64: com chapas a mais de 2 147 m a subtração em i32 estoura.
        if i64::from(ate) - i64::from(cursor) > i64::from(VAO_MINIMO_UM) {
            vaos.push((cursor, ate));
        }
        cursor = cursor.max(fim);
    }
    if i64::from(caixa.max[0]) - i64::from(cursor) > i64::from(VAO_MINIMO_UM) {
        vaos.push((cursor, caixa.max[0]));
    }
    vaos
}

// --- B3. Ponta ligada ---

/// O canto `k` de uma peça no sistema do trecho: o bit 0 escolhe o comprimento, o bit 1 a largura e
/// o bit 2 a espessura (o mesmo que `ReferenciaObjeto::Chapa` usa). A ponta do canto é o ponto
/// levado pela posição da peça.
fn canto_da_peca(p: &Peca, k: u8) -> [f64; 3] {
    let chapa = p.chapa;
    let local = [
        if k & 1 != 0 {
            chapa.comprimento.mm()
        } else {
            0.0
        },
        if k & 2 != 0 { chapa.largura.mm() } else { 0.0 },
        if k & 4 != 0 {
            chapa.espessura.mm()
        } else {
            0.0
        },
    ];
    p.posicao.aplicar(local)
}

/// O eixo da vista que é horizontal no desenho: X no frontal e no superior, Y na lateral.
fn eixo_horizontal(plano: PlanoDeVista) -> usize {
    match plano {
        PlanoDeVista::Lateral => 1,
        PlanoDeVista::Frontal | PlanoDeVista::Superior => 0,
    }
}

/// O extremo de cota no valor `valor` (µm) do eixo `eixo` da vista, ligado ao canto de chapa que está
/// nesse valor e mais perto de `alvo` (a linha de cota, em mm, na outra direção do desenho).
pub(super) fn ponta(
    av: &mut Avaliador<'_>,
    proj: &ProjecaoDaVista,
    q: &Quadro,
    pecas: &[&Peca<'_>],
    eixo: usize,
    valor: i32,
    alvo: f64,
) -> Option<Extremo> {
    let na_horizontal = eixo == eixo_horizontal(q.plano);
    let alvo_um = i64::from(um(alvo));
    // Chave da escolha: (distância à linha de cota, profundidade, ordem da peça, canto).
    let mut melhor: Option<((i64, i64, usize, u8), usize)> = None;
    for (ordem, p) in pecas.iter().enumerate() {
        if !paralela_a(p, eixo) {
            continue;
        }
        for k in 0..8u8 {
            let canto = canto_da_peca(p, k);
            // Mesmo `limpar` que `Peca::min` e `Peca::max` usam, para o valor bater com a caixa.
            if um(limpar(canto[eixo])) != valor {
                continue;
            }
            let Some((h, v)) = q.ponto(canto) else {
                continue;
            };
            let medido = if na_horizontal { v } else { h };
            let distancia = (i64::from(um(medido)) - alvo_um).abs();
            let profundidade = i64::from(um(q.plano.profundidade(canto)));
            let chave = (distancia, profundidade, ordem, k);
            if melhor.is_none_or(|(atual, _)| chave < atual) {
                melhor = Some((chave, ordem));
            }
        }
    }
    let ((_, _, _, k), ordem) = melhor?;
    let p = pecas[ordem];
    extremo(
        av,
        proj,
        LigacaoObjeto {
            objeto: IdQualquer::de(p.id),
            referencia: ReferenciaObjeto::Chapa {
                x_max: k & 1 != 0,
                y_max: k & 2 != 0,
                z_max: k & 4 != 0,
            },
            vista: 0,
        },
    )
}

/// As pontas de uma cadeia: para cada valor, a primeira lista de peças que dá ponta. Se um valor não
/// tem ponta em nenhuma lista, `None`: quem chama não desenha a cadeia e marca a cota incompleta.
pub(super) fn pontas(
    av: &mut Avaliador<'_>,
    proj: &ProjecaoDaVista,
    q: &Quadro,
    listas: &[&[&Peca<'_>]],
    eixo: usize,
    valores: &[i32],
    alvo: f64,
) -> Option<Vec<Extremo>> {
    let mut saida = Vec::with_capacity(valores.len());
    for &valor in valores {
        let mut achou = None;
        for lista in listas {
            if let Some(e) = ponta(av, proj, q, lista, eixo, valor, alvo) {
                achou = Some(e);
                break;
            }
        }
        saida.push(achou?);
    }
    Some(saida)
}

// --- B4. Projeção ---

/// A posição de uma ligação de cota de chapa no quadro reto do trecho, em mm. Só chapa projeta;
/// outra tabela devolve `None` (a ligação é mantida). A coordenada do móvel passa pela
/// transformação inversa do trecho (sem receita, fica como está) e é arredondada ao µm: sem isso a
/// soma e o religar diferem por ruído de ponto flutuante.
pub(super) fn projetar_no_trecho(
    av: &Avaliador<'_>,
    movel: Id<Movel>,
    trecho: u8,
    plano: PlanoDeVista,
    l: &LigacaoObjeto,
    p: &Ponto3,
) -> Option<P> {
    if l.objeto.tabela != NomeTabela::Chapas {
        return None;
    }
    let local = match av.projeto.obter(movel).and_then(|m| m.receita.as_ref()) {
        Some(r) => r
            .transformacao_do_trecho(usize::from(trecho))
            .inversa()
            .aplicar(p.local),
        None => p.local,
    };
    let (h, v) = Quadro::no_trecho(plano).ponto(local)?;
    Some((f64::from(um(h)) / 1000.0, f64::from(um(v)) / 1000.0))
}

// --- B5. Tubo do cabideiro ---

/// Um tubo do cabideiro do trecho, no sistema do trecho (mm): a caixa da seção.
pub(super) struct Tubo {
    pub(super) id: Id<FerragemAplicada>,
    pub(super) min: [f64; 3],
    pub(super) max: [f64; 3],
}

/// Os centros dos furos que o suporte fez nesta peça, no sistema do trecho (mm).
fn centros_dos_furos(peca: &Peca, suporte: Id<FerragemAplicada>, saida: &mut Vec<[f64; 3]>) {
    for usinagem in &peca.chapa.usinagens {
        let Usinagem::Furo {
            face, x, y, origem, ..
        } = usinagem
        else {
            continue;
        };
        if *origem != OrigemUsinagem::Ferragem(suporte) {
            continue;
        }
        let ponto = peca.chapa.ponto_local(*face, *x, *y, Medida::ZERO);
        saida.push(
            peca.posicao
                .aplicar([ponto.x.mm(), ponto.y.mm(), ponto.z.mm()]),
        );
    }
}

/// Os tubos do cabideiro do trecho, com o número dos que não deu para desenhar. O tubo é a ferragem
/// cuja regra é `TuboCabideiro` e cujas duas chapas estão no trecho. Os suportes são lidos dos furos
/// que eles fizeram nas chapas (sem o motor): usa só os da chapa da direita; se ela não tem nenhum,
/// os da esquerda. A posição do eixo é a média desses furos.
pub(super) fn tubos(projeto: &Projeto, movel: Id<Movel>, trecho: u8) -> (Vec<Tubo>, usize) {
    let pecas = pecas_do_movel(projeto, movel, Some(trecho)).pecas;
    let ferragens: Vec<(Id<FerragemAplicada>, &FerragemAplicada)> =
        projeto.ferragens_do_movel(movel).collect();
    let mut saida = Vec::new();
    let mut nao_desenhados = 0;
    for (id, f) in &ferragens {
        let Some(RegraFuracao::TuboCabideiro(regra)) = projeto.obter(f.item).map(|i| &i.regra)
        else {
            continue;
        };
        let mut duas: Vec<&Peca> = pecas.iter().filter(|p| f.chapas.contains(&p.id)).collect();
        match duas.len() {
            0 => continue,
            2 => {}
            _ => {
                nao_desenhados += 1;
                continue;
            }
        }
        duas.sort_by_key(|p| um(p.min[0]));
        let (esq, dir) = (duas[0], duas[1]);
        let indice = f.chave().map(|k| k.indice);
        let mut pontos_dir = Vec::new();
        let mut pontos_esq = Vec::new();
        for (sid, s) in &ferragens {
            let Some(RegraFuracao::SuporteCabideiro(_)) = projeto.obter(s.item).map(|i| &i.regra)
            else {
                continue;
            };
            if s.chave().map(|k| k.indice) != indice {
                continue;
            }
            if !(s.chapas.contains(&esq.id) || s.chapas.contains(&dir.id)) {
                continue;
            }
            centros_dos_furos(dir, *sid, &mut pontos_dir);
            centros_dos_furos(esq, *sid, &mut pontos_esq);
        }
        let pontos = if pontos_dir.is_empty() {
            pontos_esq
        } else {
            pontos_dir
        };
        if pontos.is_empty() {
            nao_desenhados += 1;
            continue;
        }
        let n = pontos.len() as f64;
        let y = pontos.iter().map(|p| p[1]).sum::<f64>() / n;
        let z = pontos.iter().map(|p| p[2]).sum::<f64>() / n;
        let d = regra.comprimento_desconto.arredondar_decimo();
        let d_esq = Medida::de_um(d.um() / 2).arredondar_decimo();
        let x0 = esq.max[0] + d_esq.mm();
        let x1 = dir.min[0] - (d.mm() - d_esq.mm());
        if x0 >= x1 {
            nao_desenhados += 1;
            continue;
        }
        let (meia_largura, meia_altura) = (
            regra.largura_secao.mm() / 2.0,
            regra.altura_secao.mm() / 2.0,
        );
        saida.push(Tubo {
            id: *id,
            min: [x0, y - meia_largura, z - meia_altura],
            max: [x1, y + meia_largura, z + meia_altura],
        });
    }
    saida.sort_by_key(|t| (um(t.min[0]), um(t.min[2]), t.id));
    (saida, nao_desenhados)
}

// --- B6. Título e avisos comuns ---

/// O título da vista do trecho: `nome` ("INTERNA"); com mais de um trecho no móvel, com o trecho
/// ("INTERNA, TRECHO B"). Não leva o número nem o nome do móvel.
pub(super) fn titulo_do_trecho(
    projeto: &Projeto,
    movel: Id<Movel>,
    trecho: u8,
    nome: &str,
) -> String {
    let trechos = projeto
        .obter(movel)
        .and_then(|m| m.receita.as_ref())
        .map_or(1, |r| r.trechos.len());
    if trechos > 1 {
        format!(
            "{nome}, TRECHO {}",
            modelo::nome_do_trecho(usize::from(trecho))
        )
    } else {
        nome.to_owned()
    }
}

/// O que a vista deixou de fazer; cada item vira no máximo um aviso.
#[derive(Default)]
pub(super) struct Ressalvas {
    pub puladas: usize,
    pub tubos: usize,
    pub sem_tapar: usize,
    pub estourou: bool,
    pub inclinadas: usize,
    pub incompletas: bool,
    pub simplificadas: usize,
}

impl Ressalvas {
    /// Os avisos, na ordem: o que sobrou das chapas, dos tubos, da regra de tapar, do limite de
    /// cálculo, das cotas e da seção. Objeto: o móvel. `nome` é "vista interna" ou "vista do corte".
    pub(super) fn avisar(&self, c: &mut Construtor<'_>, movel: Id<Movel>, nome: &str) {
        let objeto = Some(IdQualquer::de(movel));
        if self.puladas > 0 {
            c.aviso(
                CodigoDeAviso::PecaNaoDesenhada,
                objeto,
                format!(
                    "{} chapa(s) com número inválido ou sem corpo ficaram fora da {nome}.",
                    self.puladas
                ),
            );
        }
        if self.tubos > 0 {
            c.aviso(
                CodigoDeAviso::PecaNaoDesenhada,
                objeto,
                format!(
                    "{} tubo(s) de cabideiro sem suporte ou sem furo ficaram fora da {nome}.",
                    self.tubos
                ),
            );
        }
        if self.sem_tapar > 0 {
            c.aviso(
                CodigoDeAviso::LinhaNaoOcultada,
                objeto,
                format!(
                    "{} peça(s) inclinada(s) ou com recorte especial não escondem o que está atrás: confira as linhas da {nome}.",
                    self.sem_tapar
                ),
            );
        }
        if self.estourou {
            c.aviso(
                CodigoDeAviso::LimiteDeTrabalho,
                objeto,
                format!(
                    "O desenho da {nome} passou do limite de cálculo: a partir daí as linhas saíram sem esconder o que está atrás."
                ),
            );
        }
        if self.inclinadas > 0 {
            c.aviso(
                CodigoDeAviso::CotasIncompletas,
                objeto,
                format!(
                    "{} peça(s) inclinada(s) não entraram nas medidas da {nome}: confira no quadro de peças.",
                    self.inclinadas
                ),
            );
        }
        if self.incompletas {
            c.aviso(
                CodigoDeAviso::CotasIncompletas,
                objeto,
                format!("Nem todas as medidas couberam na {nome}: confira no quadro de peças."),
            );
        }
        if self.simplificadas > 0 {
            c.aviso(
                CodigoDeAviso::SecaoSimplificada,
                objeto,
                format!(
                    "{} chapa(s) saíram na {nome} sem o rasgo ou o rebaixo.",
                    self.simplificadas
                ),
            );
        }
    }
}

#[cfg(test)]
mod testes {
    use super::super::super::ParametrosVista;
    use super::super::super::ids::TipoDeVista;
    use super::super::apoio_de_teste::*;
    use super::*;
    use modelo::{Chapa, ConteudoDaMarcenaria, Face, ItemFerragem, Origem};

    /// Uma lateral de 800 x 600 x 18 com a face de X `x0` a `x0 + 18`, de frente para `+X`.
    fn lateral_em(
        p: &mut Projeto,
        m: Id<Movel>,
        mat: Id<modelo::Material>,
        x0: f64,
        papel: Papel,
    ) -> Id<Chapa> {
        inserir(
            p,
            chapa(
                m,
                mat,
                papel,
                (800.0, 600.0, 18.0),
                LATERAL,
                [x0 + 18.0, 0.0, 0.0],
            ),
        )
    }

    /// O móvel de 900 x 600 x 800: laterais em X 0..18 e 882..900, base em Z 0..18 e tampo em Z
    /// 782..800 (o caso do exemplo de B2).
    fn caixa_900() -> (Projeto, Id<Movel>) {
        let (mut p, m, mat) = movel_vazio();
        lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        lateral_em(&mut p, m, mat, 882.0, Papel::LateralDireita);
        inserir(
            &mut p,
            chapa(m, mat, Papel::Base, (900.0, 600.0, 18.0), DEITADA, [0.0; 3]),
        );
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Tampo,
                (900.0, 600.0, 18.0),
                DEITADA,
                [0.0, 0.0, 782.0],
            ),
        );
        (p, m)
    }

    fn peca_de<'a, 'b>(pecas: &'a [Peca<'b>], papel: Papel) -> &'a Peca<'b> {
        pecas
            .iter()
            .find(|p| p.chapa.papel == papel)
            .expect("peça do papel")
    }

    fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: codigo.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        }
    }

    fn ferragem(m: Id<Movel>, item: Id<ItemFerragem>, chapas: Vec<Id<Chapa>>) -> FerragemAplicada {
        FerragemAplicada {
            movel: m,
            item,
            origem: Origem::Manual,
            chapas,
            posicao: Medida::ZERO,
            afastamento: None,
            comprimento_nominal: None,
            etiquetas: vec![],
        }
    }

    /// Põe furos da ferragem `suporte` na face `face` da chapa, em (x, y) de mm.
    fn furar(
        p: &mut Projeto,
        chapa_id: Id<Chapa>,
        face: Face,
        pontos: &[(f64, f64)],
        suporte: Id<FerragemAplicada>,
    ) {
        p.transacao("furar", |tx| {
            tx.alterar(chapa_id, |c: &mut Chapa| {
                for &(x, y) in pontos {
                    c.usinagens.push(Usinagem::Furo {
                        face,
                        x: mm(x),
                        y: mm(y),
                        diametro: mm(3.0),
                        profundidade: mm(10.0),
                        passante: false,
                        escareado: false,
                        origem: OrigemUsinagem::Ferragem(suporte),
                    });
                }
            })
        })
        .expect("furar");
    }

    /// O vão de 800 x 600 x 18 com as duas laterais (X 0..18 e 882..900), o tubo do cabideiro entre
    /// elas e um suporte em cada lateral. Com `furos`, cada suporte fura a sua lateral: a da direita
    /// em (724, 300) e (756, 300); a da esquerda em (724, 332) e (756, 332).
    fn vao_com_tubo(furos: bool) -> (Projeto, Id<Movel>) {
        let (mut p, m, mat) = movel_vazio();
        let esq = lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        let dir = lateral_em(&mut p, m, mat, 882.0, Papel::LateralDireita);
        let item_tubo = inserir(&mut p, item("TUBO", RegraFuracao::tubo_cabideiro()));
        let item_suporte = inserir(&mut p, item("SUPORTE", RegraFuracao::suporte_cabideiro()));
        inserir(&mut p, ferragem(m, item_tubo, vec![esq, dir]));
        let sup_dir = inserir(&mut p, ferragem(m, item_suporte, vec![dir]));
        let sup_esq = inserir(&mut p, ferragem(m, item_suporte, vec![esq]));
        if furos {
            furar(
                &mut p,
                dir,
                Face::Principal,
                &[(724.0, 300.0), (756.0, 300.0)],
                sup_dir,
            );
            furar(
                &mut p,
                esq,
                Face::Verso,
                &[(724.0, 332.0), (756.0, 332.0)],
                sup_esq,
            );
        }
        (p, m)
    }

    fn confere_caixa(achado: [f64; 3], esperado: [f64; 3]) {
        for i in 0..3 {
            assert!(
                (achado[i] - esperado[i]).abs() < 1e-9,
                "{achado:?} != {esperado:?}"
            );
        }
    }

    #[test]
    fn papeis_caem_nas_classes_do_trecho() {
        let (mut p, m, mat) = movel_vazio();
        let s = std::f64::consts::FRAC_1_SQRT_2;
        // Girada 45° em torno de Z: o eixo Z continua paralelo, os outros não.
        let giro_z = [[s, -s, 0.0], [s, s, 0.0], [0.0, 0.0, 1.0]];
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Regua,
                (50.0, 10.0, 18.0),
                DE_FRENTE,
                [0.0; 3],
            ),
        );
        inserir(
            &mut p,
            chapa(m, mat, Papel::Rodape, (400.0, 50.0, 18.0), giro_z, [0.0; 3]),
        );
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Divisoria,
                (400.0, 600.0, 18.0),
                giro_z,
                [0.0; 3],
            ),
        );
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Porta,
                (900.0, 800.0, 18.0),
                DE_FRENTE,
                [0.0; 3],
            ),
        );
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let regua = peca_de(&pecas, Papel::Regua);
        assert!(!e_frente(&regua.chapa.papel), "régua não é frente");
        assert!(e_vertical(regua), "régua é vertical");
        let rodape = peca_de(&pecas, Papel::Rodape);
        assert!(!rodape.alinhada());
        assert!(e_horizontal(rodape), "rodapé a 45° é horizontal");
        let divisoria = peca_de(&pecas, Papel::Divisoria);
        assert!(
            fora_das_cotas(divisoria),
            "divisória a 45° fica fora das cotas"
        );
        assert!(e_frente(&peca_de(&pecas, Papel::Porta).chapa.papel));
    }

    #[test]
    fn limites_e_colunas_do_exemplo_de_900_por_800() {
        let (p, m) = caixa_900();
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let cx = caixa(&pecas).expect("caixa");
        assert_eq!(
            cx,
            Caixa {
                min: [0, 0, 0],
                max: [900_000, 600_000, 800_000]
            }
        );
        // Altura de 400 mm: o dobro em µm.
        assert_eq!(
            limites_na_altura(&pecas, &cx, 800_000),
            vec![0, 18_000, 882_000, 900_000]
        );
        assert_eq!(colunas(&pecas, &cx), vec![(18_000, 882_000)]);
        // Coluna do meio: X de 450 mm.
        assert_eq!(
            limites_na_coluna(&pecas, &cx, 900_000),
            vec![0, 18_000, 782_000, 800_000]
        );
    }

    #[test]
    fn divisoria_divide_a_coluna_em_duas() {
        let (mut p, m, mat) = movel_vazio();
        lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        lateral_em(&mut p, m, mat, 882.0, Papel::LateralDireita);
        // Divisória de 18 mm em X 441..459, de Z 18 a 782.
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Divisoria,
                (764.0, 600.0, 18.0),
                LATERAL,
                [459.0, 0.0, 18.0],
            ),
        );
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let cx = caixa(&pecas).expect("caixa");
        assert_eq!(
            colunas(&pecas, &cx),
            vec![(18_000, 441_000), (459_000, 882_000)]
        );
    }

    #[test]
    fn vao_de_exatamente_50_mm_nao_e_coluna_e_50_001_e() {
        // Laterais em X 0..18 e 68..86: o vão livre entre elas tem 50 mm exatos.
        let (mut p, m, mat) = movel_vazio();
        lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        lateral_em(&mut p, m, mat, 68.0, Papel::LateralDireita);
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let cx = caixa(&pecas).expect("caixa");
        assert!(colunas(&pecas, &cx).is_empty(), "50 mm exatos não entram");

        // A lateral da direita 1 µm mais para fora: 50,001 mm de vão, e entra.
        let (mut p, m, mat) = movel_vazio();
        lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        lateral_em(&mut p, m, mat, 68.001, Papel::LateralDireita);
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let cx = caixa(&pecas).expect("caixa");
        assert_eq!(colunas(&pecas, &cx), vec![(18_000, 68_001)]);
    }

    #[test]
    fn peca_que_so_encosta_na_altura_nao_entra() {
        let (mut p, m, mat) = movel_vazio();
        lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        // Divisória de 18 mm em X 300..318, de Z 0 a 400 mm: encosta na altura de 400 mm por cima.
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Divisoria,
                (400.0, 600.0, 18.0),
                LATERAL,
                [318.0, 0.0, 0.0],
            ),
        );
        // Divisória de 18 mm em X 200..218, de Z 400 a 800 mm: encosta na mesma altura por baixo.
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Divisoria,
                (400.0, 600.0, 18.0),
                LATERAL,
                [218.0, 0.0, 400.0],
            ),
        );
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let cx = caixa(&pecas).expect("caixa");
        // A 400 mm nenhuma das duas cruza (o máximo da caixa em X é a de 318 mm).
        assert_eq!(
            limites_na_altura(&pecas, &cx, 800_000),
            vec![0, 18_000, 318_000]
        );
        // A 380 mm quem cruza é a de baixo (Z de 0 a 400): as faces dela entram, e a de cima não.
        assert_eq!(
            limites_na_altura(&pecas, &cx, 760_000),
            vec![0, 18_000, 300_000, 318_000]
        );
    }

    #[test]
    fn projetar_no_trecho_acerta_o_plano_e_arredonda_ao_micrometro() {
        // Trecho 1 da receita em L: o (x, y, z) do trecho cai no móvel em (560 - y, -450 + x, z).
        let (mut p, m, mat) = movel_vazio();
        receita_em_l(&mut p, m, mat);
        let id = inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::Divisoria,
                (100.0, 100.0, 18.0),
                LATERAL,
                [0.0; 3],
            ),
        );
        let parametros = ParametrosVista::default();
        let av = Avaliador::novo(&p, &parametros);
        let lig = LigacaoObjeto {
            objeto: IdQualquer::de(id),
            referencia: ReferenciaObjeto::Chapa {
                x_max: false,
                y_max: false,
                z_max: false,
            },
            vista: 0,
        };
        // O ponto (18, 100, 300) do trecho está no móvel em (460, -432, 300); aqui vai com 0,0003
        // a mais em cada coordenada: menos de meio µm, então o arredondamento tem de tirar.
        let r = 0.0003;
        let ponto = Ponto3 {
            mundo: [0.0; 3],
            local: [460.0 + r, -432.0 + r, 300.0 + r],
            piso: 0.0,
        };
        assert_eq!(
            projetar_no_trecho(&av, m, 1, PlanoDeVista::Frontal, &lig, &ponto),
            Some((18.0, 300.0))
        );
        assert_eq!(
            projetar_no_trecho(&av, m, 1, PlanoDeVista::Lateral, &lig, &ponto),
            Some((-100.0, 300.0))
        );
    }

    #[test]
    fn ponta_escolhe_o_canto_mais_perto_do_alvo_e_o_mais_a_frente() {
        let (mut p, m) = caixa_900();
        let mat = p.chapas_do_movel(m).next().expect("chapa").1.material;
        // Lateral com a largura correndo em -Y (rotação própria, determinante +1), posta em y = 600:
        // ocupa Y de 0 a 600, e o canto da frente (y mínimo) é o de `y_max = true`. Está em X de 0 a 18
        // e em Z de 100 a 700: só os cantos dela estão em Z = 100, então o alvo 100 escolhe entre eles.
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::LateralEsquerda,
                (600.0, 600.0, 18.0),
                [[0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]],
                [0.0, 600.0, 100.0],
            ),
        );
        let parametros = ParametrosVista::default();
        let mut av = Avaliador::novo(&p, &parametros);
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let refs: Vec<&Peca> = pecas.iter().collect();
        let quadro = Quadro::no_trecho(PlanoDeVista::Frontal);
        // A projeção é a da externa, como em `ponta_em_cada_valor_da_altura_400_tem_face_la`.
        let proj = ProjecaoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Externa,
        };
        // Valor 0 em X: a face da lateral esquerda, com Z de 0 a 800. Com alvo 0 a ponta fica no Z
        // mínimo; com alvo 800, no máximo.
        let baixo = ponta(&mut av, &proj, &quadro, &refs, 0, 0, 0.0).expect("ponta");
        assert_eq!(baixo.p.1, 0.0);
        let cima = ponta(&mut av, &proj, &quadro, &refs, 0, 0, 800.0).expect("ponta");
        assert_eq!(cima.p.1, 800.0);
        // Dois cantos empatam em Z: a escolha é o de menor Y, o da frente.
        for e in [&baixo, &cima] {
            let lig = e.lig.as_ref().expect("ligação à chapa");
            let ReferenciaObjeto::Chapa { y_max, .. } = lig.referencia else {
                panic!("ligação de chapa com outra referência");
            };
            assert!(!y_max, "o canto escolhido é o da frente");
        }
        // Alvo 100: só a lateral nova tem canto em Z = 100 no valor 0. Os dois cantos dela empatam em
        // distância e em ordem; a profundidade é que põe o da frente (Y = 0) na frente do de Y = 600.
        let meio = ponta(&mut av, &proj, &quadro, &refs, 0, 0, 100.0).expect("ponta");
        assert_eq!(meio.p.1, 100.0);
        let lig = meio.lig.as_ref().expect("ligação à chapa");
        let ReferenciaObjeto::Chapa { y_max, .. } = lig.referencia else {
            panic!("ligação de chapa com outra referência");
        };
        assert!(y_max, "o canto escolhido é o da frente da lateral nova");
    }

    #[test]
    fn peca_horizontal_que_so_encosta_no_x_varrido_nao_entra() {
        let (mut p, m, mat) = movel_vazio();
        lateral_em(&mut p, m, mat, 0.0, Papel::LateralEsquerda);
        // Prateleira de 18 mm em Z de 400 a 418 mm, de X 300 a 400 mm.
        inserir(
            &mut p,
            chapa(
                m,
                mat,
                Papel::PrateleiraFixa,
                (100.0, 600.0, 18.0),
                DEITADA,
                [300.0, 0.0, 400.0],
            ),
        );
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let cx = caixa(&pecas).expect("caixa");
        // A 400 mm a prateleira só encosta (acaba em 400): as faces dela em Z não entram.
        assert_eq!(limites_na_coluna(&pecas, &cx, 800_000), vec![0, 800_000]);
        // Um micrômetro para dentro (399,999 mm) ela cruza, e as faces em Z entram.
        assert_eq!(
            limites_na_coluna(&pecas, &cx, 799_998),
            vec![0, 400_000, 418_000, 800_000]
        );
        // Do lado esquerdo, em X 300 mm (o `min.x` da prateleira), ela só encosta: nada entra.
        assert_eq!(limites_na_coluna(&pecas, &cx, 600_000), vec![0, 800_000]);
        // Um micrômetro para dentro (300,001 mm) ela cruza, e as faces em Z entram.
        assert_eq!(
            limites_na_coluna(&pecas, &cx, 600_002),
            vec![0, 400_000, 418_000, 800_000]
        );
    }

    #[test]
    fn tabela_do_b1_cobre_gaveta_frente_fundo_e_fechamento() {
        let (mut p, m, mat) = movel_vazio();
        let papeis = [
            Papel::LateralGaveta,
            Papel::ContrafrenteGaveta,
            Papel::TraseiraGaveta,
            Papel::FundoGaveta,
            Papel::FrenteFixa,
            Papel::PortaCorrer,
            Papel::FrenteGaveta,
            Papel::Fundo,
            Papel::Fechamento,
        ];
        for papel in papeis {
            inserir(
                &mut p,
                chapa(m, mat, papel, (800.0, 600.0, 18.0), LATERAL, [0.0; 3]),
            );
        }
        let pecas = pecas_do_movel(&p, m, None).pecas;
        for papel in [
            Papel::LateralGaveta,
            Papel::ContrafrenteGaveta,
            Papel::TraseiraGaveta,
            Papel::FundoGaveta,
        ] {
            assert!(e_de_gaveta(&papel));
            let peca = peca_de(&pecas, papel);
            assert!(
                !e_vertical(peca) && !e_horizontal(peca),
                "peça de gaveta não é vertical nem horizontal"
            );
        }
        for papel in [Papel::FrenteFixa, Papel::PortaCorrer, Papel::FrenteGaveta] {
            assert!(e_frente(&papel), "é frente");
        }
        let fundo = peca_de(&pecas, Papel::Fundo);
        assert!(
            !e_vertical(fundo) && !e_horizontal(fundo),
            "o fundo não é vertical nem horizontal"
        );
        assert!(
            !conta_na_caixa(peca_de(&pecas, Papel::Fechamento)),
            "o fechamento não conta na caixa"
        );

        // As mesmas peças deitadas (espessura em Z) não são horizontais: quem as tira é a exclusão de
        // gaveta e a do fundo, não a orientação. Móvel à parte, para `peca_de` achar só uma de cada.
        let (mut p2, m2, mat2) = movel_vazio();
        let deitadas = [
            Papel::LateralGaveta,
            Papel::ContrafrenteGaveta,
            Papel::TraseiraGaveta,
            Papel::FundoGaveta,
            Papel::Fundo,
        ];
        for papel in deitadas.clone() {
            inserir(
                &mut p2,
                chapa(m2, mat2, papel, (800.0, 600.0, 18.0), DEITADA, [0.0; 3]),
            );
        }
        let pecas2 = pecas_do_movel(&p2, m2, None).pecas;
        for papel in deitadas {
            let peca = peca_de(&pecas2, papel);
            assert!(
                !e_horizontal(peca),
                "peça de gaveta ou fundo deitada não é horizontal"
            );
        }
    }

    #[test]
    fn ponta_em_cada_valor_da_altura_400_tem_face_la() {
        let (p, m) = caixa_900();
        let parametros = ParametrosVista::default();
        let mut av = Avaliador::novo(&p, &parametros);
        let pecas = pecas_do_movel(&p, m, None).pecas;
        let refs: Vec<&Peca> = pecas.iter().collect();
        let quadro = Quadro::no_trecho(PlanoDeVista::Frontal);
        // A projeção é a da externa: o `Detalhe` lê o móvel da ligação e não serve a uma chapa. Sem
        // receita, a frontal da externa dá o mesmo (x, z) que o trecho (a interna, que usa o trecho,
        // liga no M2).
        let proj = ProjecaoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Externa,
        };
        for valor in [0, 18_000, 882_000, 900_000] {
            let e = ponta(&mut av, &proj, &quadro, &refs, 0, valor, 400.0).expect("ponta");
            assert!(
                (e.p.0 - f64::from(valor) / 1000.0).abs() < 1e-6,
                "{valor}: {:?}",
                e.p
            );
            let lig = e.lig.expect("ligação à chapa");
            assert_eq!(lig.objeto.tabela, NomeTabela::Chapas);
            let peca = refs
                .iter()
                .find(|q| q.id.uuid() == lig.objeto.id)
                .expect("chapa da ligação");
            let ReferenciaObjeto::Chapa {
                x_max,
                y_max,
                z_max,
            } = lig.referencia
            else {
                panic!("ligação de chapa com outra referência");
            };
            let k = u8::from(x_max) | (u8::from(y_max) << 1) | (u8::from(z_max) << 2);
            assert!(
                (canto_da_peca(peca, k)[0] * 1000.0 - f64::from(valor)).abs() < 1e-3,
                "a face da chapa não está em {valor}"
            );
        }
        assert!(
            ponta(&mut av, &proj, &quadro, &refs, 0, 5_000, 400.0).is_none(),
            "valor sem face não tem ponta"
        );
        let listas: [&[&Peca]; 1] = [&refs];
        assert!(pontas(&mut av, &proj, &quadro, &listas, 0, &[0, 5_000], 400.0).is_none());
        let ok = pontas(
            &mut av,
            &proj,
            &quadro,
            &listas,
            0,
            &[0, 18_000, 882_000, 900_000],
            400.0,
        );
        assert_eq!(ok.map(|v| v.len()), Some(4));
    }

    #[test]
    fn so_chapa_projeta_no_trecho() {
        let (p, m) = caixa_900();
        let parametros = ParametrosVista::default();
        let av = Avaliador::novo(&p, &parametros);
        let ponto = Ponto3 {
            mundo: [0.0; 3],
            local: [1.0, 2.0, 3.0],
            piso: 0.0,
        };
        let lig = LigacaoObjeto {
            objeto: IdQualquer::de(m),
            referencia: ReferenciaObjeto::Chapa {
                x_max: false,
                y_max: false,
                z_max: false,
            },
            vista: 0,
        };
        assert_eq!(
            projetar_no_trecho(&av, m, 0, PlanoDeVista::Frontal, &lig, &ponto),
            None
        );
    }

    #[test]
    fn tubo_sai_entre_as_chapas_com_o_eixo_da_chapa_da_direita() {
        let (p, m) = vao_com_tubo(true);
        let (saida, nao_desenhados) = tubos(&p, m, 0);
        assert_eq!(nao_desenhados, 0);
        assert_eq!(saida.len(), 1);
        // Suporte da direita: furos em z 724 e 756 (média 740), em y 300. Desconto 4 mm, seção 30 x 15.
        confere_caixa(saida[0].min, [20.0, 285.0, 732.5]);
        confere_caixa(saida[0].max, [880.0, 315.0, 747.5]);
    }

    #[test]
    fn tubo_sem_furos_conta_como_nao_desenhado() {
        let (p, m) = vao_com_tubo(false);
        let (saida, nao_desenhados) = tubos(&p, m, 0);
        assert!(saida.is_empty());
        assert_eq!(nao_desenhados, 1);
    }

    #[test]
    fn titulo_do_trecho_so_leva_o_trecho_quando_o_movel_tem_mais_de_um() {
        let (mut p, m, mat) = movel_vazio();
        assert_eq!(titulo_do_trecho(&p, m, 0, "INTERNA"), "INTERNA");
        receita_em_l(&mut p, m, mat);
        assert_eq!(titulo_do_trecho(&p, m, 1, "INTERNA"), "INTERNA, TRECHO B");
    }

    #[test]
    fn ressalvas_zeradas_nao_avisam_e_as_ligadas_avisam_na_ordem() {
        let (_, m, _) = movel_vazio();
        let parametros = ParametrosVista::default();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaInterna);
        Ressalvas::default().avisar(&mut c, m, "vista interna");
        assert!(c.avisos.is_empty());
        let tudo = Ressalvas {
            puladas: 1,
            tubos: 1,
            sem_tapar: 1,
            estourou: true,
            inclinadas: 1,
            incompletas: true,
            simplificadas: 1,
        };
        tudo.avisar(&mut c, m, "vista interna");
        let mensagens: Vec<String> = c.avisos.iter().map(|a| a.mensagem.clone()).collect();
        assert_eq!(
            mensagens,
            vec![
                "1 chapa(s) com número inválido ou sem corpo ficaram fora da vista interna.",
                "1 tubo(s) de cabideiro sem suporte ou sem furo ficaram fora da vista interna.",
                "1 peça(s) inclinada(s) ou com recorte especial não escondem o que está atrás: confira as linhas da vista interna.",
                "O desenho da vista interna passou do limite de cálculo: a partir daí as linhas saíram sem esconder o que está atrás.",
                "1 peça(s) inclinada(s) não entraram nas medidas da vista interna: confira no quadro de peças.",
                "Nem todas as medidas couberam na vista interna: confira no quadro de peças.",
                "1 chapa(s) saíram na vista interna sem o rasgo ou o rebaixo.",
            ]
        );
        let codigos: Vec<CodigoDeAviso> = c.avisos.iter().map(|a| a.codigo).collect();
        assert_eq!(
            codigos,
            vec![
                CodigoDeAviso::PecaNaoDesenhada,
                CodigoDeAviso::PecaNaoDesenhada,
                CodigoDeAviso::LinhaNaoOcultada,
                CodigoDeAviso::LimiteDeTrabalho,
                CodigoDeAviso::CotasIncompletas,
                CodigoDeAviso::CotasIncompletas,
                CodigoDeAviso::SecaoSimplificada,
            ]
        );
    }
}
