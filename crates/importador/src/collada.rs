//! Leitura de arquivos Collada (`.dae`).
//!
//! [`ler_collada`] recebe os bytes de um arquivo e devolve uma [`Cena`] (o tipo comum a
//! todos os formatos, veja [`crate::cena`]): a árvore de nós, as malhas de triângulos,
//! os materiais, as texturas e, para cada nó com malha, a medição de chapa (e a dos
//! corpos soltos quando a malha tem mais de um).
//!
//! # O que é lido
//!
//! - XML em UTF-8 (BOM aceito) ou em Latin-1 (a declaração `encoding` pede
//!   `ISO-8859-1`, `latin1` ou `windows-1252`, sem diferenciar maiúsculas: o texto é
//!   decodificado byte a byte, e o windows-1252 é tratado como Latin-1); qualquer outra
//!   codificação dá erro. Usa a `roxmltree`. Os elementos são casados pelo nome
//!   local: o namespace é ignorado. A raiz tem de ser `COLLADA`.
//! - `asset`: `unit@meter` (mm por unidade = metros × 1000), `up_axis` e
//!   `contributor/authoring_tool` (o gerador). Sem `unit`, vale 1 metro, como manda a
//!   especificação do Collada (1000 mm por unidade): [`Opcoes::mm_por_unidade_padrao`]
//!   não é usada, e [`Cena::unidade_informada`] fica falsa.
//! - Geometria: `library_geometries/geometry/mesh` com `triangles`, `polylist`,
//!   `polygons`, `tristrips` e `trifans` (`lines` e `linestrips` são ignoradas);
//!   polígonos de mais de três lados são triangulados. `convex_mesh`, `spline` e `brep`
//!   são ignorados com aviso. `polygons` com buracos (`ph`) dá erro.
//! - Materiais: ligados por instância (`instance_geometry/bind_material`), com a cor
//!   `diffuse` ou a textura (Collada 1.4 e 1.5). A mesma geometria com ligações
//!   diferentes vira malhas diferentes. Veja `materiais` para a cadeia lida e a regra
//!   das coordenadas de textura.
//! - A cena: `scene/instance_visual_scene` (ou, na falta, a primeira `visual_scene`),
//!   com os nós, as transformações (`matrix` em ordem de linhas, `translate`, `rotate`,
//!   `scale`, compostas na ordem em que aparecem) e as instâncias (`instance_geometry`,
//!   `instance_node`). `lookat`, `skew` e `instance_controller` (pele, morfologia) dão
//!   erro: ignorá-los faria a medição sair errada. Câmeras, luzes, animações e física
//!   são ignoradas.
//!
//! # Memória
//!
//! Cada geometria é lida uma vez e guardada para as instâncias, e cada malha criada
//! copia os triângulos. Por isso o teto de memória em triângulos é o dobro do descrito
//! em [`Limites`](crate::cena::Limites): `max_triangulos_lidos` vale separadamente para
//! as geometrias lidas e para as malhas criadas.
//!
//! # Segurança contra arquivos corrompidos ou maliciosos
//!
//! - DTD (e portanto entidades próprias, "bomba de entidades") é recusado.
//! - O analisador aceita no máximo 4 milhões de nós de XML, e os elementos podem
//!   aninhar até 256 níveis.
//! - Nenhum percurso do XML ou da cena é recursivo: a `roxmltree` guarda o documento
//!   numa lista plana e a cena é percorrida com pilha explícita (também limitada a 256
//!   níveis).
//! - Referências (`url`, `source`, `target`) só podem ser locais (`#id`); as externas
//!   dão erro claro. Nada é lido fora do arquivo.
//! - `instance_node` é expandido com detecção de ciclo e com `max_nos` contado durante
//!   a expansão (uma "bomba" de instâncias dá erro em vez de travar).
//! - Contagens, `stride`, `offset` e índices são conferidos com aritmética verificada
//!   antes de qualquer alocação; a triangulação de polígonos tem um teto de trabalho.

mod avisos;
mod cena;
mod erro;
mod geometria;
mod materiais;
mod xml;

pub use erro::ErroCollada;

use crate::Acompanhamento;
use crate::cena::{
    Cena, CenaBruta, CodigoDeOcorrencia, Eixo, ErroCena, Formato, Ocorrencia, Opcoes,
    montar_acompanhado,
};
use crate::recursos::Recursos;
use roxmltree::Node;

/// Lê um arquivo Collada (`.dae`) a partir dos seus bytes.
///
/// As texturas são registradas pelo nome ([`crate::cena::Textura::arquivo`], o `init_from`) e a
/// imagem é lida de `recursos` (veja [`crate::cena::Textura::bytes`]). Sem a imagem, o material
/// vale só a cor, com um aviso.
///
/// Para bytes corrompidos o resultado é um [`ErroCollada`], não um pânico.
pub fn ler_collada(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
) -> Result<Cena, ErroCollada> {
    ler_collada_acompanhado(bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_collada`], com cancelamento e progresso de `acomp` (veja [`crate::Acompanhamento`]).
pub fn ler_collada_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroCollada> {
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    acomp.etapa("Lendo o arquivo", 0);
    let limites = &opcoes.limites;
    if bytes.len() > limites.tamanho_max_bytes {
        return Err(ErroCollada::limite(
            "o tamanho do arquivo, em bytes,",
            bytes.len() as u64,
            limites.tamanho_max_bytes as u64,
        ));
    }
    let texto = xml::decodificar(bytes)?;
    let doc = xml::analisar(&texto)?;
    let raiz = doc.root_element();
    if xml::nome_local(raiz) != "COLLADA" {
        return Err(ErroCollada::RaizInvalida {
            encontrada: xml::nome_local(raiz).to_string(),
        });
    }

    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    let asset = Asset::ler(raiz)?;
    let indice = xml::Indice::construir(&doc);
    let visual = escolher_cena(raiz, &indice)?;
    let mut construtor = cena::Construtor::novo(&indice, opcoes, acomp);
    construtor.construir(visual)?;
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }

    let mut malhas = construtor.malhas;
    // O Collada põe a origem da textura embaixo; a cena usa a do glTF (em cima).
    crate::cena::inverter_v_dos_uvs(&mut malhas);
    let mut texturas = construtor.materiais.texturas;
    let mut avisos = construtor.avisos.finalizar();
    let mut orcamento = limites.tamanho_max_bytes.saturating_sub(bytes.len());
    let mut ocorrencias = Vec::new();
    for (i, m) in construtor.materiais.materiais.iter().enumerate() {
        if m.opacidade < 0.99 {
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::TransparenciaNoMaterial,
                no: None,
                quantidade: 1,
                dados: Some(serde_json::json!({
                    "material": i,
                    "opacidade": m.opacidade,
                })),
            });
        }
    }
    crate::imagens::carregar_arquivos(
        &mut texturas,
        recursos,
        &mut orcamento,
        &mut avisos,
        &mut ocorrencias,
    );

    let bruta = CenaBruta {
        formato: Formato::Collada,
        nos: construtor.nos,
        raizes: construtor.raizes,
        malhas,
        materiais: construtor.materiais.materiais,
        texturas,
        mm_por_unidade: asset.mm_por_unidade,
        unidade_informada: asset.unidade_informada,
        eixo_para_cima: asset.eixo_para_cima,
        avisos,
        ocorrencias,
        gerador: asset.gerador,
        extras: None,
    };
    Ok(montar_acompanhado(bruta, opcoes, acomp)?)
}

/// O que o `asset` informa.
struct Asset {
    mm_por_unidade: f64,
    unidade_informada: bool,
    eixo_para_cima: Eixo,
    gerador: Option<String>,
}

impl Asset {
    fn ler(raiz: Node<'_, '_>) -> Result<Self, ErroCollada> {
        let asset = xml::filho(raiz, "asset");
        let unidade = asset.and_then(|a| xml::filho(a, "unit"));
        let (mm_por_unidade, unidade_informada) = match unidade {
            Some(unidade) => {
                let metros = match unidade.attribute("meter") {
                    None => 1.0,
                    Some(texto) => texto.trim().parse::<f64>().map_err(|_| {
                        ErroCollada::dado(
                            "asset/unit",
                            format!("meter=\"{texto}\" não é um número"),
                        )
                    })?,
                };
                if !(metros.is_finite() && metros > 0.0) {
                    return Err(ErroCollada::dado(
                        "asset/unit",
                        "meter precisa ser um número finito maior que zero",
                    ));
                }
                (metros * 1000.0, true)
            }
            // Sem `asset/unit`, a especificação do Collada diz que vale 1 metro.
            None => (1000.0, false),
        };
        if !(mm_por_unidade.is_finite() && mm_por_unidade > 0.0) {
            return Err(ErroCollada::dado(
                "asset/unit",
                "meter é grande demais para uma unidade válida",
            ));
        }
        let eixo_para_cima = match asset.and_then(|a| xml::filho(a, "up_axis")) {
            None => Eixo::Y,
            Some(eixo) => match xml::texto(eixo).trim() {
                "X_UP" => Eixo::X,
                "Y_UP" => Eixo::Y,
                "Z_UP" => Eixo::Z,
                outro => {
                    return Err(ErroCollada::dado(
                        "asset/up_axis",
                        format!("\"{outro}\" não é X_UP, Y_UP nem Z_UP"),
                    ));
                }
            },
        };
        let gerador = asset
            .into_iter()
            .flat_map(|a| xml::filhos(a, "contributor"))
            .filter_map(|c| xml::filho(c, "authoring_tool"))
            .map(|f| xml::texto(f).trim().to_string())
            .find(|t| !t.is_empty());
        Ok(Self {
            mm_por_unidade,
            unidade_informada,
            eixo_para_cima,
            gerador,
        })
    }
}

/// A `visual_scene` da cena: a de `scene/instance_visual_scene` ou, na falta, a primeira.
fn escolher_cena<'a, 'i: 'a>(
    raiz: Node<'a, 'i>,
    indice: &xml::Indice<'a, 'i>,
) -> Result<Node<'a, 'i>, ErroCollada> {
    let instancia = xml::caminho(raiz, &["scene", "instance_visual_scene"]);
    if let Some(instancia) = instancia {
        let url = instancia.attribute("url").ok_or_else(|| {
            ErroCollada::dado("scene/instance_visual_scene", "falta o atributo url")
        })?;
        return xml::resolver(&indice.cenas, url, "scene/instance_visual_scene");
    }
    indice
        .cenas_em_ordem
        .first()
        .copied()
        .ok_or_else(|| ErroCollada::dado("o arquivo", "não há nenhuma cena visual (visual_scene)"))
}
