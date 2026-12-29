//! Peça de fabricação: a chapa do modelo já convertida para o que sai da serra e da máquina.
//!
//! # Convenção de bordas e eixos
//!
//! Vem de `modelo::usinagem` (módulo "Faces e bordas da chapa") e do documento do núcleo de
//! chapas, e é a mesma do OpenCutList:
//!
//! - X corre ao longo do **comprimento**, Y ao longo da **largura**; origem no canto inferior
//!   esquerdo da face principal vista de frente.
//! - **C1** fica em `y = 0` e **C2** em `y = largura`: correm ao longo do comprimento, por
//!   isso a espessura da fita delas **desconta na largura** (saem como `ymin`/`ymax`).
//! - **L1** fica em `x = 0` e **L2** em `x = comprimento`: correm ao longo da largura, por
//!   isso a fita delas **desconta no comprimento** (saem como `xmin`/`xmax`).
//!
//! # Medida de corte
//!
//! `corte = final - fita descontada nas duas bordas + sobra`. A fita desconta quando a
//! espessura dela é maior ou igual ao limite ([`limite_de_desconto`]): o do padrão da
//! empresa (cópia dentro da receita do móvel; móvel sem receita usa o padrão de fábrica) ou
//! o do perfil, se o perfil trouxer um. A sobra para esquadrejar fica do lado oposto à
//! origem (L2 e C2), então não muda as coordenadas das usinagens. Quanto da sobra entra em
//! cada dimensão é do perfil ([`SobraEm`](crate::perfil::SobraEm)): `sempre` soma nas duas;
//! `so_bordas_com_fita` soma no comprimento só se L1 ou L2 tem fita, e na largura só se C1 ou
//! C2 tem fita (a sobra é por dimensão, nunca por borda).
//!
//! # Usinagens em coordenadas de corte
//!
//! A origem da peça de corte é o canto da peça já sem a fita descontada de L1 e C1. Por isso:
//! nas faces principal e verso, `x -= fita descontada de L1` e `y -= fita descontada de C1`;
//! nas faces C1 e C2 (x corre ao longo do comprimento) só o `x` muda (L1); nas faces L1 e L2
//! (x corre ao longo da largura) só o `x` muda (C1). O y das bordas é altura na espessura.
//!
//! A **profundidade** não muda aqui: continua medida da face acabada (com fita), como no
//! projeto. Quem escreve a máquina ([`crate::dxf`]) a ajusta conforme o momento da usinagem
//! do perfil (`usinagem.momento`): antes da fita, a profundidade de uma usinagem de borda
//! desconta a fita descontada daquela borda; depois da fita vale a do projeto.
//!
//! # Número da peça
//!
//! `<ambiente>-<móvel>-<peça>`, por exemplo `A-03-12`. As três partes são **fixas**: vêm do
//! projeto, não da posição nem da ordem de exibição, e nunca são reaproveitadas. Uma peça já
//! cortada e etiquetada mantém o número mesmo que depois se acrescentem chapas, se removam
//! outras, se reordenem os ambientes ou se recalcule o móvel.
//!
//! - **ambiente**: letra de `Ambiente::codigo` (1 = A, 2 = B, ... 26 = Z, 27 = AA). Mudar a
//!   `ordem` de exibição não muda a letra. Ambiente sem código sai como `?`.
//! - **móvel**: `Movel::numero` em dois dígitos. Móvel com número 0 (ainda sem número) sai como
//!   `00`.
//! - **peça**: `Chapa::numero` em dois dígitos, único dentro do móvel. Chapa com número 0 sai
//!   como `00`.
//!
//! Ambiente, móvel ou chapa sem número é o erro `FB012`: o programa numera tudo ao abrir um
//! arquivo antigo e a cada transação; o erro só aparece se o projeto vier de fora dele.

use std::collections::BTreeMap;

use modelo::{
    Ambiente, Borda, Chapa, Chave, Face, Fitas, Id, ItemFerragem, Material, Medida, Movel,
    PadraoConstrutivo, Ponto2, Projeto, TipoMaterial, Usinagem, Veio, nome_da_ferragem,
    nome_da_peca_no_movel,
};

use crate::perfil::{DescontoFita, Perfil};

/// Fita de uma borda da peça.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FitaDaBorda {
    pub material: Id<Material>,
    pub espessura: Medida,
    /// Largura da fita (a altura que ela cobre na espessura da chapa).
    pub largura: Medida,
    /// O que a fita tira da medida de corte nesta borda: a espessura, se a fita desconta,
    /// senão zero.
    pub descontada: Medida,
}

/// Fita da borda inclinada de uma peça: a soma, por material de fita, dos comprimentos das
/// arestas que um recorte (o canto diagonal) cria na borda da peça. Medida final, arredondada a
/// 0,1 mm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BordaInclinada {
    pub material: Id<Material>,
    pub comprimento: Medida,
    /// O que a fita tira da medida de corte em cada aresta dela (a espessura, se o perfil desconta
    /// a fita; senão zero). É a mesma regra das bordas retas ([`limite_de_desconto`]).
    pub descontada: Medida,
}

/// As quatro bordas da peça.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FitasDaPeca {
    pub c1: Option<FitaDaBorda>,
    pub c2: Option<FitaDaBorda>,
    pub l1: Option<FitaDaBorda>,
    pub l2: Option<FitaDaBorda>,
}

impl FitasDaPeca {
    pub const fn obter(&self, borda: Borda) -> Option<FitaDaBorda> {
        match borda {
            Borda::C1 => self.c1,
            Borda::C2 => self.c2,
            Borda::L1 => self.l1,
            Borda::L2 => self.l2,
        }
    }

    /// Fita descontada de uma borda (zero sem fita ou se a fita não desconta).
    pub fn descontada(&self, borda: Borda) -> Medida {
        self.obter(borda).map_or(Medida::ZERO, |f| f.descontada)
    }

    /// Quanto as fitas descontam do comprimento (L1 + L2).
    pub fn desconto_no_comprimento(&self) -> Medida {
        self.descontada(Borda::L1) + self.descontada(Borda::L2)
    }

    /// Quanto as fitas descontam da largura (C1 + C2).
    pub fn desconto_na_largura(&self) -> Medida {
        self.descontada(Borda::C1) + self.descontada(Borda::C2)
    }

    /// As bordas com fita, na ordem C1, C2, L1, L2.
    pub fn iter(&self) -> impl Iterator<Item = (Borda, FitaDaBorda)> + '_ {
        Borda::TODAS
            .into_iter()
            .filter_map(|b| self.obter(b).map(|f| (b, f)))
    }
}

/// Uma peça pronta para as saídas de fabricação.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaFabricacao {
    /// `<ambiente>-<móvel>-<peça>`, por exemplo `A-03-12` (ver o módulo).
    pub numero: String,
    pub chapa: Id<Chapa>,
    pub movel: Id<Movel>,
    pub ambiente: Id<Ambiente>,
    /// `Ambiente::codigo` (0 = sem código).
    pub codigo_ambiente: u32,
    /// `Movel::numero` (0 = sem número).
    pub numero_movel: u32,
    /// `Chapa::numero` (0 = sem número).
    pub numero_na_peca: u32,
    pub nome_ambiente: String,
    pub nome_movel: String,
    pub nome: String,
    /// Se o nome é o que a pessoa deu à peça (`Chapa::nome`). Quem não deu leva a letra do
    /// trecho, e a lista de corte monta o nome do grupo a partir do papel (não de `nome`).
    pub nome_do_usuario: bool,
    pub chave: Option<Chave>,
    pub material: Id<Material>,
    pub espessura: Medida,
    pub comprimento_final: Medida,
    pub largura_final: Medida,
    pub comprimento_corte: Medida,
    pub largura_corte: Medida,
    pub fitas: FitasDaPeca,
    /// Fitas das arestas que os recortes criam (a borda inclinada do canto diagonal), por
    /// material. Vazia sem recorte com fita (ver [`BordaInclinada`]).
    pub bordas_inclinadas: Vec<BordaInclinada>,
    pub veio: Veio,
    /// Usinagens já em coordenadas de corte (ver a convenção do módulo).
    pub usinagens: Vec<Usinagem>,
}

impl PecaFabricacao {
    /// A borda inclinada de maior comprimento (na ordem da peça, no empate a primeira): é a que o
    /// orçamento conta. `None` sem borda inclinada.
    pub fn borda_inclinada_principal(&self) -> Option<&BordaInclinada> {
        self.bordas_inclinadas
            .iter()
            .reduce(|a, b| if b.comprimento > a.comprimento { b } else { a })
    }

    /// Se a peça tem recorte com 3 pontos ou mais: peça que não é um retângulo (L, canto diagonal,
    /// peça redonda) e também o furo que atravessa, que é um recorte interno.
    pub fn tem_recorte(&self) -> bool {
        self.usinagens
            .iter()
            .any(|u| matches!(u, Usinagem::Recorte { contorno, .. } if contorno.len() >= 3))
    }

    /// Se todo recorte da peça é chanfro: cada um tem exatamente uma aresta que não está sobre um
    /// lado da chapa de corte (o canto diagonal). O recorte curvo e o furo que atravessa têm mais de
    /// uma, então não são chanfro. Sem recorte, vale verdadeiro (não há nada a omitir).
    pub fn so_tem_chanfro(&self) -> bool {
        let (cw, ch) = (
            i64::from(self.comprimento_corte.um()),
            i64::from(self.largura_corte.um()),
        );
        self.usinagens.iter().all(|u| match u {
            Usinagem::Recorte { contorno, .. } if contorno.len() >= 3 => {
                let fora_do_lado = (0..contorno.len())
                    .filter(|&i| {
                        let a = &contorno[i];
                        let b = &contorno[(i + 1) % contorno.len()];
                        let (ax, ay) = (i64::from(a.x.um()), i64::from(a.y.um()));
                        let (bx, by) = (i64::from(b.x.um()), i64::from(b.y.um()));
                        let no_mesmo_lado = (ax == bx && (ax == 0 || ax == cw))
                            || (ay == by && (ay == 0 || ay == ch));
                        !no_mesmo_lado
                    })
                    .count();
                fora_do_lado == 1
            }
            _ => true,
        })
    }
}

/// Limite de espessura a partir do qual a fita desconta, para um móvel. `None` = nunca desconta.
pub fn limite_de_desconto(perfil: &Perfil, padrao: Option<&PadraoConstrutivo>) -> Option<Medida> {
    match perfil.medidas.desconto_fita {
        DescontoFita::DescontaAPartirDe(limite) => Some(limite),
        DescontoFita::UsarPadraoEmpresa => padrao.map_or_else(
            || PadraoConstrutivo::default().fita.desconta_a_partir_de,
            |p| p.fita.desconta_a_partir_de,
        ),
    }
}

/// Medida de corte de um lado: final menos a fita descontada nas duas bordas, mais a sobra.
pub fn medida_de_corte(
    final_: Medida,
    desconto_a: Medida,
    desconto_b: Medida,
    sobra: Medida,
) -> Medida {
    final_ - desconto_a - desconto_b + sobra
}

/// Leva uma usinagem das coordenadas da medida final para as da peça de corte (ver a
/// convenção do módulo): `desconto_l1` e `desconto_c1` são a fita descontada nessas bordas.
pub fn usinagem_em_coordenadas_de_corte(
    usinagem: &Usinagem,
    desconto_l1: Medida,
    desconto_c1: Medida,
) -> Usinagem {
    let ponto = |face: Face, p: Ponto2| -> Ponto2 {
        match face {
            Face::Principal | Face::Verso => Ponto2::novo(p.x - desconto_l1, p.y - desconto_c1),
            Face::C1 | Face::C2 => Ponto2::novo(p.x - desconto_l1, p.y),
            Face::L1 | Face::L2 => Ponto2::novo(p.x - desconto_c1, p.y),
        }
    };
    let mut nova = usinagem.clone();
    match &mut nova {
        Usinagem::Furo { face, x, y, .. } => {
            let p = ponto(*face, Ponto2::novo(*x, *y));
            *x = p.x;
            *y = p.y;
        }
        Usinagem::Rasgo { face, de, ate, .. } => {
            *de = ponto(*face, *de);
            *ate = ponto(*face, *ate);
        }
        Usinagem::Rebaixo { face, contorno, .. } => {
            for p in contorno.iter_mut() {
                *p = ponto(*face, *p);
            }
        }
        Usinagem::Recorte { contorno, .. } => {
            for p in contorno.iter_mut() {
                *p = ponto(Face::Principal, *p);
            }
        }
    }
    nova
}

// Número da peça e letra do ambiente: moram no `modelo` (D8, M4a); reexportados aqui, no caminho de sempre.
pub use modelo::{letra_do_ambiente, numero_da_peca};

fn fita_da_borda(
    projeto: &Projeto,
    fita: Option<Id<Material>>,
    limite: Option<Medida>,
) -> Option<FitaDaBorda> {
    let id = fita?;
    let material = projeto.materiais().obter(id)?;
    let TipoMaterial::Fita {
        largura, espessura, ..
    } = material.tipo
    else {
        return None;
    };
    Some(FitaDaBorda {
        material: id,
        espessura,
        largura,
        descontada: desconto_da_fita(espessura, limite),
    })
}

/// O que uma fita de espessura `espessura` tira da medida de corte: ela mesma, se a espessura
/// alcança o limite do perfil (`None` = nunca desconta), senão zero.
fn desconto_da_fita(espessura: Medida, limite: Option<Medida>) -> Medida {
    if limite.is_some_and(|l| espessura >= l) {
        espessura
    } else {
        Medida::ZERO
    }
}

/// As bordas inclinadas da chapa: as arestas de recorte com fita, somadas por material (na ordem
/// em que cada material aparece nos recortes), em medida final e arredondadas a 0,1 mm. Cada uma
/// leva o desconto da fita pela mesma regra das bordas retas (`limite`).
fn bordas_inclinadas_da_chapa(
    projeto: &Projeto,
    chapa: &Chapa,
    limite: Option<Medida>,
) -> Vec<BordaInclinada> {
    let mut somas: Vec<(Id<Material>, f64)> = Vec::new();
    for (a, b, fita) in chapa.arestas_de_recorte() {
        let Some(material) = fita else {
            continue;
        };
        let (dx, dy) = (
            f64::from(b.x.um()) - f64::from(a.x.um()),
            f64::from(b.y.um()) - f64::from(a.y.um()),
        );
        let comprimento = dx.hypot(dy);
        match somas.iter_mut().find(|(m, _)| *m == material) {
            Some((_, soma)) => *soma += comprimento,
            None => somas.push((material, comprimento)),
        }
    }
    somas
        .into_iter()
        .map(|(material, um)| BordaInclinada {
            material,
            comprimento: Medida::de_um(um.round() as i32).arredondar_decimo(),
            descontada: projeto
                .materiais()
                .obter(material)
                .and_then(|m| match m.tipo {
                    TipoMaterial::Fita { espessura, .. } => {
                        Some(desconto_da_fita(espessura, limite))
                    }
                    _ => None,
                })
                .unwrap_or(Medida::ZERO),
        })
        .collect()
}

fn fitas_da_chapa(projeto: &Projeto, fitas: &Fitas, limite: Option<Medida>) -> FitasDaPeca {
    FitasDaPeca {
        c1: fita_da_borda(projeto, fitas.c1, limite),
        c2: fita_da_borda(projeto, fitas.c2, limite),
        l1: fita_da_borda(projeto, fitas.l1, limite),
        l2: fita_da_borda(projeto, fitas.l2, limite),
    }
}

/// Chave de ordenação das peças: ambiente (`ordem`, id), número do móvel, id do móvel, número da
/// peça no móvel e, por último, o id da chapa (desempata chapas ainda sem número).
type ChaveDeOrdem = (u32, Id<Ambiente>, u32, Id<Movel>, u32, Id<Chapa>);

/// Todas as peças do projeto, em ordem determinística: ambiente (`ordem`, identificador),
/// número do móvel (identificador) e número da peça no móvel. Chapa de móvel ou de ambiente
/// que não existe é ignorada (o modelo já recusa esse projeto).
pub fn pecas_do_projeto(projeto: &Projeto, perfil: &Perfil) -> Vec<PecaFabricacao> {
    let mut por_movel: BTreeMap<Id<Movel>, Vec<(Id<Chapa>, &Chapa)>> = BTreeMap::new();
    for (id, chapa) in projeto.chapas().iter() {
        por_movel.entry(chapa.movel).or_default().push((id, chapa));
    }
    let mut saida: Vec<(ChaveDeOrdem, PecaFabricacao)> = Vec::new();
    for (id_movel, mut chapas) in por_movel {
        let Some(movel) = projeto.moveis().obter(id_movel) else {
            continue;
        };
        let Some(ambiente) = projeto.ambientes().obter(movel.ambiente) else {
            continue;
        };
        chapas.sort_by(|(ia, a), (ib, b)| {
            (a.numero == 0, a.numero, a.chave().is_none(), a.chave(), *ia).cmp(&(
                b.numero == 0,
                b.numero,
                b.chave().is_none(),
                b.chave(),
                *ib,
            ))
        });
        let limite = limite_de_desconto(perfil, movel.receita.as_ref().map(|r| &r.padrao));
        let (sobra, modo) = (perfil.medidas.sobra_esquadrejar, perfil.medidas.sobra_em);
        // Com mais de um trecho, o nome da peça leva a letra do trecho (só as peças da receita,
        // que têm chave, e só as de nome não dado pelo usuário); com um trecho o nome fica como
        // sempre foi.
        let varios_trechos = movel.receita.as_ref().is_some_and(|r| r.trechos.len() > 1);
        for (id_chapa, chapa) in chapas {
            let fitas = fitas_da_chapa(projeto, &chapa.fitas, limite);
            let (dl1, dc1) = (fitas.descontada(Borda::L1), fitas.descontada(Borda::C1));
            // A sobra do comprimento depende das fitas em L1/L2; a da largura, das em C1/C2.
            let sobra_comprimento = modo.aplicar(sobra, fitas.l1.is_some() || fitas.l2.is_some());
            let sobra_largura = modo.aplicar(sobra, fitas.c1.is_some() || fitas.c2.is_some());
            let peca = PecaFabricacao {
                numero: numero_da_peca(ambiente.codigo, movel.numero, chapa.numero),
                chapa: id_chapa,
                movel: id_movel,
                ambiente: movel.ambiente,
                codigo_ambiente: ambiente.codigo,
                numero_movel: movel.numero,
                numero_na_peca: chapa.numero,
                nome_ambiente: ambiente.nome.clone(),
                nome_movel: movel.nome.clone(),
                nome_do_usuario: chapa.nome.is_some(),
                nome: nome_da_peca_no_movel(chapa, varios_trechos),
                chave: chapa.chave().cloned(),
                material: chapa.material,
                espessura: chapa.espessura,
                comprimento_final: chapa.comprimento,
                largura_final: chapa.largura,
                comprimento_corte: medida_de_corte(
                    chapa.comprimento,
                    dl1,
                    fitas.descontada(Borda::L2),
                    sobra_comprimento,
                ),
                largura_corte: medida_de_corte(
                    chapa.largura,
                    dc1,
                    fitas.descontada(Borda::C2),
                    sobra_largura,
                ),
                fitas,
                bordas_inclinadas: bordas_inclinadas_da_chapa(projeto, chapa, limite),
                veio: chapa.veio,
                usinagens: chapa
                    .usinagens
                    .iter()
                    .map(|u| usinagem_em_coordenadas_de_corte(u, dl1, dc1))
                    .collect(),
            };
            saida.push((
                (
                    ambiente.ordem,
                    movel.ambiente,
                    movel.numero,
                    id_movel,
                    chapa.numero,
                    id_chapa,
                ),
                peca,
            ));
        }
    }
    saida.sort_by_key(|(chave, _)| *chave);
    saida.into_iter().map(|(_, p)| p).collect()
}

/// Ferragem agregada por ambiente, item e comprimento nominal: quantas unidades de compra o
/// ambiente leva.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FerragemAgregada {
    pub ambiente: Id<Ambiente>,
    pub nome_ambiente: String,
    pub item: Id<ItemFerragem>,
    /// Nome do item; quando a ferragem tem comprimento nominal (a corrediça), ele vem no fim
    /// ("Corrediça telescópica 350"), em milímetros, sem unidade e com vírgula decimal.
    pub nome: String,
    pub codigo: String,
    /// Código do item no sistema do perfil (`sistema_codigo_externo`), se houver.
    pub codigo_externo: Option<String>,
    pub tipo: String,
    pub unidade: String,
    /// Comprimento nominal que diferencia a linha (`FerragemAplicada::comprimento_nominal`).
    pub comprimento_nominal: Option<Medida>,
    /// Quantas `FerragemAplicada` (peças físicas) a linha reúne.
    pub aplicadas: u32,
    /// Em **unidades de compra**: `ceil(aplicadas / pecas_por_unidade)` do item. Para item
    /// comprado uma a uma (`pecas_por_unidade = 1`) é igual a `aplicadas`. O arredondamento é
    /// **por ambiente**: `pecas_por_unidade` é de kit indivisível (par de corrediça) e um kit
    /// não se divide entre ambientes; pacote ou caixa de venda não é assunto deste campo.
    pub quantidade: u32,
}

/// Para cada item de ferragem do projeto, o identificador que representa o seu grupo. Cópias iguais
/// em tudo menos em `conferido_em` são um grupo só, e o representante é o menor identificador: uma
/// cópia atualizada e outra trazida depois da mesma ferragem não podem virar duas linhas de compra,
/// porque o arredondamento por kit sairia errado.
///
/// Os códigos entram na comparação, ao contrário de `mesma_ferragem` do `editor`: a linha de compra
/// leva o código, e juntar duas cópias com códigos diferentes obrigaria a escolher um dos dois no
/// palpite. "Trazer códigos do catálogo" iguala as cópias, e então elas se juntam.
fn representantes_dos_itens(projeto: &Projeto) -> BTreeMap<Id<ItemFerragem>, Id<ItemFerragem>> {
    let mut itens: Vec<(Id<ItemFerragem>, &ItemFerragem)> =
        projeto.itens_ferragem().iter().collect();
    itens.sort_by_key(|(id, _)| *id);
    let mut grupos: Vec<(Id<ItemFerragem>, ItemFerragem)> = Vec::new();
    let mut representante = BTreeMap::new();
    for (id, item) in itens {
        let sem_conferencia = ItemFerragem {
            conferido_em: None,
            ..item.clone()
        };
        let rep = match grupos.iter().find(|(_, g)| *g == sem_conferencia) {
            Some((rep, _)) => *rep,
            None => {
                grupos.push((id, sem_conferencia));
                id
            }
        };
        representante.insert(id, rep);
    }
    representante
}

/// Ferragens do projeto somadas por ambiente, item e comprimento nominal (corrediças de 350 e
/// de 500 mm são linhas diferentes), em unidades de compra do item (ver
/// [`FerragemAgregada::quantidade`]), ordenadas por ambiente (`ordem`), nome do item,
/// comprimento e identificadores. Ferragem de móvel sem ambiente ou de item que não existe é
/// ignorada. Cópias iguais de um item contam como um só (ver `representantes_dos_itens`).
pub fn ferragens_do_projeto(projeto: &Projeto, perfil: &Perfil) -> Vec<FerragemAgregada> {
    type Chave = (Id<Ambiente>, Id<ItemFerragem>, Option<Medida>);
    let representante = representantes_dos_itens(projeto);
    let mut contagem: BTreeMap<Chave, u32> = BTreeMap::new();
    for (_, ferragem) in projeto.ferragens().iter() {
        let Some(movel) = projeto.moveis().obter(ferragem.movel) else {
            continue;
        };
        let item = representante
            .get(&ferragem.item)
            .copied()
            .unwrap_or(ferragem.item);
        *contagem
            .entry((movel.ambiente, item, ferragem.comprimento_nominal))
            .or_default() += 1;
    }
    let sistema = perfil.identificacao.sistema_codigo_externo.as_deref();
    let mut saida: Vec<(u32, FerragemAgregada)> = Vec::new();
    for ((id_ambiente, id_item, comprimento), aplicadas) in contagem {
        let (Some(ambiente), Some(item)) = (
            projeto.ambientes().obter(id_ambiente),
            projeto.itens_ferragem().obter(id_item),
        ) else {
            continue;
        };
        let nome = nome_da_ferragem(item, comprimento);
        saida.push((
            ambiente.ordem,
            FerragemAgregada {
                ambiente: id_ambiente,
                nome_ambiente: ambiente.nome.clone(),
                item: id_item,
                nome,
                codigo: item.codigo.clone(),
                codigo_externo: sistema.and_then(|s| item.codigos_externos.get(s).cloned()),
                tipo: item.tipo.clone(),
                unidade: item.unidade.clone(),
                comprimento_nominal: comprimento,
                aplicadas,
                quantidade: aplicadas.div_ceil(item.pecas_por_unidade.max(1)),
            },
        ));
    }
    saida.sort_by(|(oa, a), (ob, b)| {
        (
            oa,
            &a.nome_ambiente,
            a.ambiente,
            &a.nome,
            a.comprimento_nominal,
            &a.codigo,
            a.item,
        )
            .cmp(&(
                ob,
                &b.nome_ambiente,
                b.ambiente,
                &b.nome,
                b.comprimento_nominal,
                &b.codigo,
                b.item,
            ))
    });
    saida.into_iter().map(|(_, f)| f).collect()
}

#[cfg(test)]
mod testes {
    use proptest::prelude::*;

    use modelo::{Conferencia, FerragemAplicada, Origem, OrigemUsinagem, RegraFuracao};

    use super::*;
    use crate::perfil::perfis_de_fabrica;
    use crate::testes_comuns::{Cena, cena, mm};

    fn perfil() -> Perfil {
        perfis_de_fabrica().remove(2)
    }

    #[test]
    fn letras_do_ambiente() {
        assert_eq!(letra_do_ambiente(0), "?");
        assert_eq!(letra_do_ambiente(1), "A");
        assert_eq!(letra_do_ambiente(2), "B");
        assert_eq!(letra_do_ambiente(26), "Z");
        assert_eq!(letra_do_ambiente(27), "AA");
        assert_eq!(letra_do_ambiente(28), "AB");
        assert_eq!(letra_do_ambiente(52), "AZ");
        assert_eq!(letra_do_ambiente(53), "BA");
    }

    #[test]
    fn numero_com_dois_digitos() {
        assert_eq!(numero_da_peca(3, 3, 12), "C-03-12");
        assert_eq!(numero_da_peca(1, 7, 1), "A-07-01");
        assert_eq!(numero_da_peca(1, 123, 1), "A-123-01");
        assert_eq!(numero_da_peca(0, 0, 0), "?-00-00");
    }

    #[test]
    fn corte_descontando_so_a_fita_grossa() {
        let mut c = cena();
        let fitas = Fitas {
            c1: Some(c.fita1),
            c2: Some(c.fita045),
            l1: Some(c.fita1),
            l2: Some(c.fita1),
        };
        let mut chapa = c.chapa(0, 700.0, 500.0, 18.0, fitas);
        chapa.usinagens = vec![Cena::furo(100.0, 50.0, 8.0, 12.0)];
        c.inserir(chapa);
        let pecas = pecas_do_projeto(&c.projeto, &perfil());
        assert_eq!(pecas.len(), 1);
        let p = &pecas[0];
        // Comprimento: L1 e L2 de 1 mm cada. Largura: só C1 (a de 0,45 mm não desconta).
        assert_eq!(p.comprimento_corte, mm(698.0));
        assert_eq!(p.largura_corte, mm(499.0));
        assert_eq!(p.fitas.descontada(Borda::C2), Medida::ZERO);
        assert!(p.fitas.c2.is_some());
        // Furo: x - 1 mm (L1), y - 1 mm (C1).
        assert_eq!(p.usinagens, vec![Cena::furo(99.0, 49.0, 8.0, 12.0)]);
        assert_eq!(p.comprimento_final, mm(700.0));
        assert_eq!(p.numero, "A-01-01");
    }

    #[test]
    fn perfil_substitui_o_limite_da_empresa() {
        let mut c = cena();
        let fitas = Fitas::todas(Some(c.fita045));
        let chapa = c.chapa(0, 700.0, 500.0, 18.0, fitas);
        c.inserir(chapa);
        let mut p = perfil();
        assert_eq!(
            pecas_do_projeto(&c.projeto, &p)[0].comprimento_corte,
            mm(700.0)
        );
        p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(mm(0.4));
        p.medidas.sobra_esquadrejar = mm(2.0);
        let peca = &pecas_do_projeto(&c.projeto, &p)[0];
        assert_eq!(peca.comprimento_corte, mm(700.0 - 0.9 + 2.0));
        assert_eq!(peca.largura_corte, mm(500.0 - 0.9 + 2.0));
    }

    #[test]
    fn sobra_so_nas_dimensoes_com_fita() {
        use crate::perfil::SobraEm;
        let medidas = |fitas: fn(&Cena) -> Fitas, modo: SobraEm| {
            let mut c = cena();
            let f = fitas(&c);
            let chapa = c.chapa(1, 700.0, 500.0, 18.0, f);
            c.inserir(chapa);
            let mut p = perfil();
            p.medidas.sobra_esquadrejar = mm(2.0);
            p.medidas.sobra_em = modo;
            let peca = pecas_do_projeto(&c.projeto, &p).remove(0);
            (peca.comprimento_corte, peca.largura_corte)
        };
        let (sempre, so_fita) = (SobraEm::Sempre, SobraEm::SoBordasComFita);
        // Padrão (sempre): sem fita, 700 x 500 mais 2 em cada dimensão.
        assert_eq!(perfil().medidas.sobra_em, SobraEm::Sempre);
        let sem_fita: fn(&Cena) -> Fitas = |_| Fitas::default();
        assert_eq!(medidas(sem_fita, sempre), (mm(702.0), mm(502.0)));
        assert_eq!(medidas(sem_fita, so_fita), (mm(700.0), mm(500.0)));
        // Fita de 1 mm só em C1: desconta 1 na largura e só a largura recebe a sobra.
        let so_c1: fn(&Cena) -> Fitas = |c| Fitas {
            c1: Some(c.fita1),
            ..Fitas::default()
        };
        assert_eq!(medidas(so_c1, sempre), (mm(702.0), mm(501.0)));
        assert_eq!(medidas(so_c1, so_fita), (mm(700.0), mm(501.0)));
        // Fita só em L2: só o comprimento recebe a sobra.
        let so_l2: fn(&Cena) -> Fitas = |c| Fitas {
            l2: Some(c.fita1),
            ..Fitas::default()
        };
        assert_eq!(medidas(so_l2, so_fita), (mm(701.0), mm(500.0)));
        // A sobra é por dimensão: fita nas duas bordas do lado não soma duas vezes.
        let l1_l2: fn(&Cena) -> Fitas = |c| Fitas {
            l1: Some(c.fita1),
            l2: Some(c.fita1),
            ..Fitas::default()
        };
        assert_eq!(medidas(l1_l2, so_fita), (mm(700.0 - 2.0 + 2.0), mm(500.0)));
        // Fita que não desconta (0,45 mm) ainda conta como borda com fita.
        let c2_fina: fn(&Cena) -> Fitas = |c| Fitas {
            c2: Some(c.fita045),
            ..Fitas::default()
        };
        assert_eq!(medidas(c2_fina, so_fita), (mm(700.0), mm(502.0)));
    }

    /// Com mais de um trecho o nome da peça leva a letra do trecho; com um, nada muda.
    #[test]
    fn nome_da_peca_leva_a_letra_do_trecho_so_com_varios_trechos() {
        let mut c = cena();
        let mut do_a = c.chapa(1, 300.0, 200.0, 18.0, Fitas::default());
        // Sem nome dado pelo usuário (`nome` = None): é o caso em que a letra entra.
        do_a.nome = None;
        do_a.origem = Origem::Gerada {
            chave: Chave::no_trecho(0, 1, modelo::Papel::Base, 1),
        };
        let a = c.inserir(do_a);
        let mut do_b = c.chapa(2, 300.0, 200.0, 18.0, Fitas::default());
        do_b.nome = None;
        do_b.origem = Origem::Gerada {
            chave: Chave::no_trecho(1, 1, modelo::Papel::Base, 2),
        };
        // O trecho B de um L é girado 90° no móvel (como o motor faz): a peça tem que sair da
        // própria medida, com nome e DXF iguais aos de um trecho reto.
        do_b.posicao = modelo::Transformacao {
            translacao: [800.0, -200.0, 0.0],
            rotacao: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let b = c.inserir(do_b);
        let mut manual = c.chapa(3, 300.0, 200.0, 18.0, Fitas::default());
        // Com chave, mas com o nome dado pelo usuário ("Peça 3"): o nome fica como está.
        manual.origem = Origem::Gerada {
            chave: Chave::no_trecho(0, 2, modelo::Papel::Base, 3),
        };
        let m = c.inserir(manual);
        let nome_de = |c: &Cena, id| {
            pecas_do_projeto(&c.projeto, &perfil())
                .into_iter()
                .find(|p| p.chapa == id)
                .map(|p| p.nome)
                .unwrap()
        };
        assert_eq!(nome_de(&c, a), "Base");
        assert_eq!(nome_de(&c, b), "Base");

        let movel = c.movel;
        c.projeto
            .transacao("dois trechos", |tx| {
                tx.alterar(movel, |m: &mut Movel| {
                    let r = m.receita.as_mut().unwrap();
                    let mut segundo = r.trechos[0].clone();
                    segundo.interior.no = 5;
                    r.trechos.push(segundo);
                    r.cantos.push(modelo::Canto {
                        virada: modelo::Lado::Direita,
                        passa: modelo::Passa::Primeiro,
                        tipo: modelo::TipoDeCanto::Cego,
                        regua: modelo::Medida::ZERO,
                    });
                    r.proximo_no = 6;
                })
            })
            .unwrap();
        assert_eq!(nome_de(&c, a), "Base A");
        assert_eq!(nome_de(&c, b), "Base B");
        assert_eq!(nome_de(&c, m), "Peça 3");
        for id in [a, b, m] {
            let peca = pecas_do_projeto(&c.projeto, &perfil())
                .into_iter()
                .find(|p| p.chapa == id)
                .unwrap();
            assert_eq!(
                (peca.comprimento_final, peca.largura_final),
                (mm(300.0), mm(200.0))
            );
            assert!(crate::dxf::dxf_da_peca(&perfil(), &peca).is_ok());
        }
    }

    /// O número impresso na etiqueta é fixo: acrescentar chapa (mesmo com chave que viria antes),
    /// remover outra, recalcular e reordenar ambientes não mudam o número das que já existiam.
    #[test]
    fn numero_da_peca_e_fixo_e_nao_depende_da_chave_nem_da_posicao() {
        let mut c = cena();
        let a = c.inserir(c.chapa(5, 300.0, 200.0, 18.0, Fitas::default()));
        let b = c.inserir(c.chapa(3, 400.0, 200.0, 18.0, Fitas::default()));
        let antes = pecas_do_projeto(&c.projeto, &perfil());
        let numero_de = |pecas: &[PecaFabricacao], id| {
            pecas
                .iter()
                .find(|p| p.chapa == id)
                .map(|p| p.numero.clone())
                .unwrap()
        };
        assert_eq!(numero_de(&antes, a), "A-01-01");
        assert_eq!(numero_de(&antes, b), "A-01-02");

        // Chave menor que a de todas: pela posição antiga seria a primeira e empurraria as outras.
        let menor = c.inserir(c.chapa(1, 500.0, 200.0, 18.0, Fitas::default()));
        let depois = pecas_do_projeto(&c.projeto, &perfil());
        assert_eq!(numero_de(&depois, a), "A-01-01");
        assert_eq!(numero_de(&depois, b), "A-01-02");
        assert_eq!(numero_de(&depois, menor), "A-01-03");

        // Remover a primeira não renumera as outras, e a próxima chapa não reaproveita o 01.
        c.projeto.transacao("remove", |tx| tx.remover(a)).unwrap();
        let nova = c.inserir(c.chapa(7, 600.0, 200.0, 18.0, Fitas::default()));
        let fim = pecas_do_projeto(&c.projeto, &perfil());
        assert_eq!(numero_de(&fim, b), "A-01-02");
        assert_eq!(numero_de(&fim, menor), "A-01-03");
        assert_eq!(numero_de(&fim, nova), "A-01-04");

        // Mudar a ordem de exibição do ambiente não muda a letra.
        let ambiente = c.ambiente;
        c.projeto
            .transacao("ordem", |tx| tx.alterar(ambiente, |a| a.ordem = 7))
            .unwrap();
        let reordenado = pecas_do_projeto(&c.projeto, &perfil());
        assert_eq!(numero_de(&reordenado, b), "A-01-02");

        // Chapa nova de outro móvel não muda os números deste.
        let outro = c.inserir(Movel {
            proximo_numero_peca: 1,
            ambiente: c.ambiente,
            nome: "Outro".into(),
            posicao: modelo::Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            bancada: None,
        });
        let mut chapa = c.chapa(0, 100.0, 100.0, 18.0, Fitas::default());
        chapa.movel = outro;
        chapa.origem = Origem::Manual;
        c.inserir(chapa);
        let todas = pecas_do_projeto(&c.projeto, &perfil());
        assert_eq!(todas.len(), 4);
        for p in &fim {
            assert!(
                todas
                    .iter()
                    .any(|q| q.chapa == p.chapa && q.numero == p.numero)
            );
        }
        // Os números do projeto são únicos.
        let mut numeros: Vec<_> = todas.iter().map(|p| p.numero.clone()).collect();
        numeros.sort();
        numeros.dedup();
        assert_eq!(numeros.len(), 4);
    }

    #[test]
    fn movel_sem_numero_sai_com_zero() {
        let mut c = cena();
        let movel = c.movel;
        c.projeto
            .transacao("zerar", |tx| {
                tx.alterar(movel, |m: &mut Movel| m.numero = 0)
            })
            .unwrap();
        c.inserir(c.chapa(0, 300.0, 200.0, 18.0, Fitas::default()));
        assert_eq!(pecas_do_projeto(&c.projeto, &perfil())[0].numero, "A-00-01");
    }

    #[test]
    fn ferragens_somadas_por_ambiente() {
        let mut c = cena();
        let ch1 = c.inserir(c.chapa(1, 700.0, 500.0, 18.0, Fitas::default()));
        let ch2 = c.inserir(c.chapa(2, 700.0, 500.0, 18.0, Fitas::default()));
        for _ in 0..3 {
            c.inserir(FerragemAplicada {
                movel: c.movel,
                item: c.item,
                origem: Origem::Manual,
                chapas: vec![ch1, ch2],
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: vec![],
            });
        }
        let mut p = perfil();
        p.identificacao.sistema_codigo_externo = Some("forn".into());
        let f = ferragens_do_projeto(&c.projeto, &p);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].quantidade, 3);
        assert_eq!(f[0].nome_ambiente, "Cozinha");
        assert_eq!(f[0].codigo_externo, None);
    }

    /// Um item de minifix de teste; as cópias deste teste só mudam onde cada teste diz.
    fn item_de_teste(pecas_por_unidade: u32) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: "Minifix".into(),
            codigo: "MINIFIX".into(),
            revisao: 1,
            tipo: "minifix".into(),
            unidade: "un".into(),
            pecas_por_unidade,
            codigos_externos: Default::default(),
            regra: RegraFuracao::minifix(),
            conferido_em: None,
        }
    }

    /// Três ferragens aplicadas do item dado, no móvel da cena.
    fn tres_aplicadas(c: &mut Cena, item: Id<ItemFerragem>, chapas: &[Id<Chapa>]) {
        for _ in 0..3 {
            c.inserir(FerragemAplicada {
                movel: c.movel,
                item,
                origem: Origem::Manual,
                chapas: chapas.to_vec(),
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: vec![],
            });
        }
    }

    #[test]
    fn copias_iguais_em_tudo_menos_na_conferencia_viram_uma_linha() {
        let mut c = cena();
        let ch1 = c.inserir(c.chapa(1, 700.0, 500.0, 18.0, Fitas::default()));
        let ch2 = c.inserir(c.chapa(2, 700.0, 500.0, 18.0, Fitas::default()));
        let velha = c.inserir(item_de_teste(2));
        let mut conferida = item_de_teste(2);
        conferida.conferido_em = Some(Conferencia {
            data: "2026-12-05".into(),
            por: "Ana".into(),
        });
        let nova = c.inserir(conferida);
        tres_aplicadas(&mut c, velha, &[ch1, ch2]);
        tres_aplicadas(&mut c, nova, &[ch1, ch2]);
        let f = ferragens_do_projeto(&c.projeto, &perfil());
        // Separadas dariam duas linhas de 2 unidades (2 + 2 = 4); juntas, 6 aplicadas em kits de 2.
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].aplicadas, 6);
        assert_eq!(f[0].quantidade, 3);
        assert_eq!(f[0].item, velha.min(nova));
    }

    #[test]
    fn copias_com_medida_da_regra_diferente_continuam_em_duas_linhas() {
        let mut c = cena();
        let ch1 = c.inserir(c.chapa(1, 700.0, 500.0, 18.0, Fitas::default()));
        let ch2 = c.inserir(c.chapa(2, 700.0, 500.0, 18.0, Fitas::default()));
        let velha = c.inserir(item_de_teste(2));
        let mut outra = item_de_teste(2);
        if let RegraFuracao::Minifix(m) = &mut outra.regra {
            m.diametro_tambor = mm(15.5);
        }
        let nova = c.inserir(outra);
        tres_aplicadas(&mut c, velha, &[ch1, ch2]);
        tres_aplicadas(&mut c, nova, &[ch1, ch2]);
        let f = ferragens_do_projeto(&c.projeto, &perfil());
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|l| l.aplicadas == 3 && l.quantidade == 2));
    }

    #[test]
    fn uma_copia_so_fica_como_antes() {
        let mut c = cena();
        let ch1 = c.inserir(c.chapa(1, 700.0, 500.0, 18.0, Fitas::default()));
        let ch2 = c.inserir(c.chapa(2, 700.0, 500.0, 18.0, Fitas::default()));
        let unica = c.inserir(item_de_teste(2));
        tres_aplicadas(&mut c, unica, &[ch1, ch2]);
        let f = ferragens_do_projeto(&c.projeto, &perfil());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].item, unica);
        assert_eq!(f[0].aplicadas, 3);
        assert_eq!(f[0].quantidade, 2);
    }

    #[test]
    fn copias_iguais_em_tudo_menos_nos_codigos_externos_continuam_em_duas_linhas() {
        let mut c = cena();
        let ch1 = c.inserir(c.chapa(1, 700.0, 500.0, 18.0, Fitas::default()));
        let ch2 = c.inserir(c.chapa(2, 700.0, 500.0, 18.0, Fitas::default()));
        let sem_codigo = c.inserir(item_de_teste(2));
        let mut com_codigo = item_de_teste(2);
        com_codigo
            .codigos_externos
            .insert("forn".into(), "MF-9".into());
        let com = c.inserir(com_codigo);
        tres_aplicadas(&mut c, sem_codigo, &[ch1, ch2]);
        tres_aplicadas(&mut c, com, &[ch1, ch2]);
        let f = ferragens_do_projeto(&c.projeto, &perfil());
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|l| l.aplicadas == 3 && l.quantidade == 2));
    }

    #[test]
    fn usinagem_de_borda_e_rasgo_deslocam_so_o_eixo_certo() {
        let (dl1, dc1) = (mm(1.0), mm(2.0));
        let furo = |face: Face, x: f64| Usinagem::Furo {
            face,
            x: mm(x),
            y: mm(9.0),
            diametro: mm(8.0),
            profundidade: mm(20.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        };
        // Borda C1: x corre no comprimento (desconta L1); y é altura na espessura.
        let r = usinagem_em_coordenadas_de_corte(&furo(Face::C1, 100.0), dl1, dc1);
        assert_eq!(r, furo(Face::C1, 99.0));
        // Borda L1: x corre na largura (desconta C1).
        let r = usinagem_em_coordenadas_de_corte(&furo(Face::L1, 100.0), dl1, dc1);
        assert_eq!(r, furo(Face::L1, 98.0));
        let rasgo = Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(10.0), mm(20.0)),
            ate: Ponto2::novo(mm(10.0), mm(200.0)),
            largura: mm(6.0),
            profundidade: mm(8.0),
            origem: OrigemUsinagem::Receita,
        };
        let Usinagem::Rasgo { de, ate, .. } = usinagem_em_coordenadas_de_corte(&rasgo, dl1, dc1)
        else {
            panic!("rasgo");
        };
        assert_eq!(
            (de, ate),
            (
                Ponto2::novo(mm(9.0), mm(18.0)),
                Ponto2::novo(mm(9.0), mm(198.0))
            )
        );
    }

    proptest! {
        #[test]
        fn corte_mais_fitas_descontadas_e_a_final(
            comp in 100_000i32..2_800_000,
            larg in 100_000i32..1_900_000,
            fitas in proptest::array::uniform4(prop_oneof![Just(0i32), Just(450), Just(1_000), Just(2_000)]),
            sobra in 0i32..5_000,
        ) {
            let [c1, c2, l1, l2] = fitas.map(Medida::de_um);
            let sobra = Medida::de_um(sobra);
            let corte_c = medida_de_corte(Medida::de_um(comp), l1, l2, sobra);
            let corte_l = medida_de_corte(Medida::de_um(larg), c1, c2, sobra);
            prop_assert_eq!(corte_c - sobra + l1 + l2, Medida::de_um(comp));
            prop_assert_eq!(corte_l - sobra + c1 + c2, Medida::de_um(larg));
        }

        #[test]
        fn furo_fora_da_fita_continua_dentro_da_peca_de_corte(
            comp in 200_000i32..2_800_000,
            larg in 200_000i32..1_900_000,
            fitas in proptest::array::uniform4(prop_oneof![Just(0i32), Just(450), Just(1_000), Just(2_000)]),
            raio in 1_000i32..20_000,
            fx in 0.0f64..1.0,
            fy in 0.0f64..1.0,
        ) {
            let [c1, c2, l1, l2] = fitas.map(Medida::de_um);
            // O centro cai na área útil: fora da fita e a um raio das bordas.
            let (x_min, x_max) = (l1.um() + raio, comp - l2.um() - raio);
            let (y_min, y_max) = (c1.um() + raio, larg - c2.um() - raio);
            prop_assume!(x_min <= x_max && y_min <= y_max);
            let x = x_min + (f64::from(x_max - x_min) * fx) as i32;
            let y = y_min + (f64::from(y_max - y_min) * fy) as i32;
            let furo = Usinagem::Furo {
                face: Face::Principal,
                x: Medida::de_um(x),
                y: Medida::de_um(y),
                diametro: Medida::de_um(raio * 2),
                profundidade: mm(10.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Manual,
            };
            let Usinagem::Furo { x: nx, y: ny, .. } = usinagem_em_coordenadas_de_corte(&furo, l1, c1) else {
                unreachable!()
            };
            let corte_c = medida_de_corte(Medida::de_um(comp), l1, l2, Medida::ZERO);
            let corte_l = medida_de_corte(Medida::de_um(larg), c1, c2, Medida::ZERO);
            prop_assert!(nx.um() - raio >= 0 && nx.um() + raio <= corte_c.um());
            prop_assert!(ny.um() - raio >= 0 && ny.um() + raio <= corte_l.um());
        }
    }
}
