//! Os materiais do acervo CC0/Apache-2.0 dentro do projeto: a leitura conferida das imagens de um
//! item e a "materialização" da cópia, que põe as imagens no projeto como recursos.
//!
//! O módulo se chama `materiais_do_acervo` para não ser confundido com o pacote `acervo`, que ele usa.
//! Não tem tela: quem traz o material (a sessão) é que decide o que fazer com os avisos.

use std::collections::BTreeMap;
use std::sync::Arc;

use acervo::{Acervos, Papel};
use modelo::{
    AparenciaMaterial, Id, MapasMaterial, Material, OrigemAcervo, Recurso, Tabela, TipoMaterial, Tx,
};

use crate::movel::ErroEdicao;

/// Os arquivos de imagem de um item do acervo, lidos e conferidos pelo sha256 do manifesto. A cor é
/// obrigatória; relevo e rugosidade só quando o item os tem. Cada um vem com a extensão do arquivo
/// no acervo (`png`, `jpg` ou `jpeg`) e com o sha256 do manifesto: `ler_arquivo` só devolve os bytes
/// quando eles batem com esse hash, então o hash é também o hash do recurso no projeto, sem recalcular.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagensDoItem {
    pub cor: Vec<u8>,
    pub extensao_cor: String,
    pub hash_cor: String,
    pub relevo: Option<Vec<u8>>,
    pub extensao_relevo: Option<String>,
    pub hash_relevo: Option<String>,
    pub rugosidade: Option<Vec<u8>>,
    pub extensao_rugosidade: Option<String>,
    pub hash_rugosidade: Option<String>,
}

/// Os bytes de imagem que a sessão guarda depois de a transação dar certo: o hash do conteúdo (que é
/// o hash do recurso no projeto) e os bytes. A sessão acha o id do recurso pelo hash.
pub(crate) type ImagensPendentes = Vec<(String, Arc<[u8]>)>;

/// Os itens do acervo já lidos numa mesma operação, pelo id. A tentativa e a inserção de verdade de
/// um móvel leem o mesmo item: com este mapa, os arquivos são lidos uma vez só. Dura só a operação
/// que o criou, então não guarda nada de uma instalação do acervo para outra.
pub(crate) type ImagensLidas = BTreeMap<String, Arc<ImagensDoItem>>;

/// Lê as imagens de um item do acervo. Cada arquivo é conferido pelo tamanho e pelo sha256 do
/// manifesto (ver `Acervo::ler_arquivo`): um arquivo trocado ou estragado é recusado aqui.
pub fn ler_imagens(acervo: &Acervos, id: &str) -> Result<ImagensDoItem, ErroEdicao> {
    let item = acervo
        .item(id)
        .ok_or_else(|| ErroEdicao::Acervo(format!("não há o item {id:?} no acervo instalado")))?;
    let ler = |papel: Papel| -> Result<Option<Lido>, ErroEdicao> {
        let Some(arquivo) = item.arquivos.iter().find(|a| a.papel == papel) else {
            return Ok(None);
        };
        let bytes = acervo
            .ler_arquivo(id, papel)
            .map_err(|erro| ErroEdicao::Acervo(erro.to_string()))?;
        Ok(Some((
            bytes,
            extensao_de(&arquivo.caminho),
            arquivo.sha256.clone(),
        )))
    };
    let (cor, extensao_cor, hash_cor) = ler(Papel::Cor)?
        .ok_or_else(|| ErroEdicao::Acervo(format!("o item {id:?} não tem a imagem de cor")))?;
    let (relevo, extensao_relevo, hash_relevo) = separar(ler(Papel::Relevo)?);
    let (rugosidade, extensao_rugosidade, hash_rugosidade) = separar(ler(Papel::Rugosidade)?);
    Ok(ImagensDoItem {
        cor,
        extensao_cor,
        hash_cor,
        relevo,
        extensao_relevo,
        hash_relevo,
        rugosidade,
        extensao_rugosidade,
        hash_rugosidade,
    })
}

/// Extensão em minúsculas do caminho do arquivo no acervo (`materiais/Wood049_cor.jpg` -> `jpg`).
fn extensao_de(caminho: &str) -> String {
    caminho
        .rsplit_once('.')
        .map(|(_, extensao)| extensao.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Um arquivo lido do acervo: os bytes, a extensão e o sha256 do manifesto.
type Lido = (Vec<u8>, String, String);

fn separar(par: Option<Lido>) -> (Option<Vec<u8>>, Option<String>, Option<String>) {
    match par {
        Some((bytes, extensao, hash)) => (Some(bytes), Some(extensao), Some(hash)),
        None => (None, None, None),
    }
}

/// A aparência que um item do acervo dá a um material: a origem (id, revisão e licença), o tamanho
/// físico e os valores do manifesto. Sem textura nem mapas: as imagens entram com [`aplicar_imagens`].
/// É a mesma para o material novo (`Sessao::material_do_acervo`) e para a troca de aparência de um
/// material do projeto (`Sessao::aplicar_acervo_nas_selecionadas`).
pub(crate) fn aparencia_do_item(id: &str, item: &acervo::Item) -> AparenciaMaterial {
    let valores = item.valores.unwrap_or(acervo::Valores {
        rugosidade: None,
        metal: None,
        transparencia: None,
        indice_refracao: None,
    });
    AparenciaMaterial {
        acervo: Some(OrigemAcervo {
            id: id.to_owned(),
            revisao: item.revisao,
            licenca: item.licenca.clone(),
        }),
        tamanho_mm: item.tamanho_mm,
        rugosidade: valores.rugosidade,
        metalico: valores.metal,
        transparencia: valores.transparencia,
        ..AparenciaMaterial::default()
    }
}

/// A cópia de um item do acervo como material do projeto (sem imagens ainda): código `acervo:<id>`,
/// tipo `Outro`, nome e revisão do item, e a [`aparencia_do_item`].
pub(crate) fn copia_do_item(id: &str, item: &acervo::Item) -> Material {
    Material {
        nome: item.nome.clone(),
        codigo: format!("acervo:{id}"),
        revisao: item.revisao,
        codigos_externos: BTreeMap::new(),
        tipo: TipoMaterial::Outro,
        cor: None,
        textura: None,
        aparencia: Some(aparencia_do_item(id, item)),
    }
}

/// A origem do acervo de uma cópia de material, se ela tem uma.
pub(crate) fn origem_de(copia: &Material) -> Option<&OrigemAcervo> {
    copia.aparencia.as_ref().and_then(|a| a.acervo.as_ref())
}

/// Duas cópias do catálogo são **a mesma** quando diferem só na **aparência** e nos **códigos em outros
/// sistemas**: `textura` e toda a `aparencia` (origem no acervo, tamanho, valores, mapas e padrão). A
/// aparência é o que o projeto pode trocar depois de trazer a cópia (ver
/// `Sessao::aplicar_acervo_nas_selecionadas`), e o projeto guarda a sua cópia: uma cópia que já foi
/// trocada continua sendo a do catálogo, e reinserir o móvel a reaproveita em vez de criar outro
/// material. Os códigos em outros sistemas também não contam: o código não muda a peça, e a cópia
/// do projeto leva o código novo pelo `Sessao::atualizar_codigos_externos`, sem virar outro material.
/// Também não conta a origem no acervo: a mesma chapa, na mesma revisão, sai sem imagens quando o acervo
/// não está instalado (ou está com outra revisão), e nem por isso é outro material. Compara-se o código,
/// a revisão, o nome, o tipo e a cor, tudo como está no material.
pub(crate) fn mesma_copia_do_catalogo(a: &Material, b: &Material) -> bool {
    // O código é o que mais separa cópias: confere antes de clonar as duas para comparar o resto.
    a.codigo == b.codigo && sem_aparencia(a) == sem_aparencia(b)
}

/// A cópia sem a aparência (a textura e a `aparencia` inteira, que o projeto pode trocar) e sem os
/// códigos em outros sistemas (que o catálogo pode mudar sem mudar a peça).
fn sem_aparencia(copia: &Material) -> Material {
    let mut semi = copia.clone();
    semi.textura = None;
    semi.aparencia = None;
    semi.codigos_externos.clear();
    semi
}

/// O material do projeto que é a mesma cópia que `copia` (ver [`mesma_copia_do_catalogo`]). Se o
/// projeto tem mais de uma (sobras de uma versão anterior), prefere a que já tem imagens.
pub(crate) fn copia_existente(
    materiais: &Tabela<Material>,
    copia: &Material,
) -> Option<Id<Material>> {
    materiais
        .iter()
        .filter(|(_, x)| mesma_copia_do_catalogo(x, copia))
        .min_by_key(|(_, x)| x.textura.is_none())
        .map(|(id, _)| id)
}

/// Materializa a cópia de um material do catálogo que tem origem no acervo: se ainda não tem textura,
/// lê as imagens do item instalado (uma vez por operação, ver [`ImagensLidas`]) e as põe no projeto
/// (ver [`aplicar_imagens`]).
///
/// Sem acervo, ou com o item ausente ou de outra revisão, a cópia **volta sem imagens** e a função
/// devolve um aviso em `avisos`; nunca falha. Uma cópia sem origem no acervo volta como veio.
///
/// Quem chama deve procurar antes a cópia que o projeto já tem ([`copia_existente`]): só a cópia
/// nova ganha recursos, então nada fica órfão no projeto quando a cópia é reaproveitada.
pub(crate) fn materializar(
    tx: &mut Tx<'_>,
    copia: Material,
    acervo: Option<&Acervos>,
    lidas: &mut ImagensLidas,
    pendentes: &mut ImagensPendentes,
    avisos: &mut Vec<String>,
) -> Material {
    let Some(origem) = origem_de(&copia).cloned() else {
        return copia;
    };
    if copia.textura.is_some() {
        return copia;
    }
    let nome = copia.nome.clone();
    let Some(acervo) = acervo else {
        avisos.push(format!(
            "{nome}: o acervo não está instalado; a cópia vai sem imagens."
        ));
        return copia;
    };
    let Some(item) = acervo.item(&origem.id) else {
        avisos.push(format!(
            "{nome}: o item {} não está no acervo instalado; a cópia vai sem imagens.",
            origem.id
        ));
        return copia;
    };
    if item.revisao != origem.revisao {
        avisos.push(format!(
            "{nome}: o item {} é da revisão {} no acervo instalado, e a cópia pede a revisão {}; a cópia vai sem imagens.",
            origem.id, item.revisao, origem.revisao
        ));
        return copia;
    }
    let imagens = match lidas.get(&origem.id) {
        Some(imagens) => Arc::clone(imagens),
        None => match ler_imagens(acervo, &origem.id) {
            Ok(imagens) => {
                let imagens = Arc::new(imagens);
                lidas.insert(origem.id.clone(), Arc::clone(&imagens));
                imagens
            }
            Err(erro) => {
                avisos.push(format!(
                    "{nome}: não foi possível ler as imagens de {}: {erro}; a cópia vai sem imagens.",
                    origem.id
                ));
                return copia;
            }
        },
    };
    aplicar_imagens(tx, copia, &imagens, &origem.id, pendentes)
}

/// Põe as imagens de um item no projeto e devolve o material com `textura` (a cor) e `mapas`.
///
/// Cada imagem é procurada pelo hash entre os recursos do projeto: se já existe (mesmo conteúdo),
/// o recurso é reaproveitado; senão é inserido com `nome_original` `<id do acervo>/<papel>.<ext>`.
/// Dois materiais com a mesma imagem ficam com um recurso só. Os bytes vão para `pendentes`, que a
/// sessão guarda para o app entregar ao arquivo.
pub(crate) fn aplicar_imagens(
    tx: &mut Tx<'_>,
    mut copia: Material,
    imagens: &ImagensDoItem,
    id_do_acervo: &str,
    pendentes: &mut ImagensPendentes,
) -> Material {
    let textura = recurso_do_conteudo(
        tx,
        &imagens.cor,
        &imagens.extensao_cor,
        &imagens.hash_cor,
        "cor",
        id_do_acervo,
        pendentes,
    );
    let relevo = imagens
        .relevo
        .as_ref()
        .zip(imagens.extensao_relevo.as_ref())
        .zip(imagens.hash_relevo.as_ref())
        .map(|((bytes, extensao), hash)| {
            recurso_do_conteudo(tx, bytes, extensao, hash, "relevo", id_do_acervo, pendentes)
        });
    let rugosidade = imagens
        .rugosidade
        .as_ref()
        .zip(imagens.extensao_rugosidade.as_ref())
        .zip(imagens.hash_rugosidade.as_ref())
        .map(|((bytes, extensao), hash)| {
            recurso_do_conteudo(
                tx,
                bytes,
                extensao,
                hash,
                "rugosidade",
                id_do_acervo,
                pendentes,
            )
        });
    copia.textura = Some(textura);
    let aparencia = copia
        .aparencia
        .get_or_insert_with(AparenciaMaterial::default);
    aparencia.mapas = match (relevo, rugosidade) {
        (None, None) => None,
        (relevo, rugosidade) => Some(MapasMaterial { relevo, rugosidade }),
    };
    copia
}

/// O recurso do projeto com este conteúdo: reaproveita o que tem o mesmo hash, ou insere a linha. O
/// `hash` é o sha256 do manifesto, que `ler_arquivo` já conferiu com os bytes.
fn recurso_do_conteudo(
    tx: &mut Tx<'_>,
    bytes: &[u8],
    extensao: &str,
    hash: &str,
    papel: &str,
    id_do_acervo: &str,
    pendentes: &mut ImagensPendentes,
) -> Id<Recurso> {
    let existente = tx
        .projeto()
        .recursos()
        .iter()
        .find(|(_, r)| r.hash == hash)
        .map(|(id, _)| id);
    let id = existente.unwrap_or_else(|| {
        tx.inserir(Recurso {
            hash: hash.to_owned(),
            extensao: extensao.to_owned(),
            nome_original: format!("{id_do_acervo}/{papel}.{extensao}"),
        })
    });
    pendentes.push((hash.to_owned(), Arc::from(bytes)));
    id
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn extensao_sai_do_caminho_em_minusculas() {
        assert_eq!(extensao_de("materiais/Wood049_cor.JPG"), "jpg");
        assert_eq!(extensao_de("materiais/Wood049_relevo.png"), "png");
        assert_eq!(extensao_de("semponto"), "");
    }

    #[test]
    fn separar_mantem_bytes_extensao_e_hash_juntos() {
        assert_eq!(separar(None), (None, None, None));
        assert_eq!(
            separar(Some((vec![1, 2], "png".into(), "ab".into()))),
            (
                Some(vec![1, 2]),
                Some("png".to_owned()),
                Some("ab".to_owned())
            )
        );
    }

    fn carvalho_do_catalogo() -> Material {
        Material {
            nome: "Carvalho".into(),
            codigo: "CARV".into(),
            revisao: 1,
            codigos_externos: BTreeMap::new(),
            tipo: TipoMaterial::Outro,
            cor: None,
            textura: None,
            aparencia: Some(AparenciaMaterial {
                acervo: Some(OrigemAcervo {
                    id: "ambientcg/Wood049".into(),
                    revisao: 1,
                    licenca: "CC0-1.0".into(),
                }),
                ..AparenciaMaterial::default()
            }),
        }
    }

    #[test]
    fn mesma_copia_ignora_as_imagens_da_copia_do_projeto() {
        let base = carvalho_do_catalogo();
        let mut com_imagens = base.clone();
        com_imagens.textura = Some(Id::novo());
        com_imagens.aparencia.as_mut().unwrap().mapas = Some(MapasMaterial {
            relevo: Some(Id::novo()),
            rugosidade: None,
        });
        assert!(mesma_copia_do_catalogo(&base, &com_imagens));
        assert!(mesma_copia_do_catalogo(&com_imagens, &base));
    }

    /// A aparência inteira não diferencia a cópia: o projeto troca a aparência de um material (ver
    /// `Sessao::aplicar_acervo_nas_selecionadas`) e reinserir o móvel reaproveita a mesma cópia.
    #[test]
    fn mesma_copia_ignora_a_aparencia_inteira() {
        let base = carvalho_do_catalogo();
        let mut trocada = base.clone();
        trocada.aparencia = Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: "ambientcg/Stone001".into(),
                revisao: 3,
                licenca: "Apache-2.0".into(),
            }),
            tamanho_mm: Some([600.0, 600.0]),
            rugosidade: Some(0.9),
            ..AparenciaMaterial::default()
        });
        assert!(mesma_copia_do_catalogo(&base, &trocada));
        let mut sem_aparencia = base.clone();
        sem_aparencia.aparencia = None;
        assert!(mesma_copia_do_catalogo(&base, &sem_aparencia));
    }

    /// Código, revisão, cor e nome continuam diferenciando: outro material não é a mesma cópia.
    #[test]
    fn mesma_copia_continua_diferenciando_o_que_identifica_o_material() {
        let base = carvalho_do_catalogo();
        let mut outro_codigo = base.clone();
        outro_codigo.codigo = "CARV2".into();
        assert!(!mesma_copia_do_catalogo(&base, &outro_codigo));
        let mut outra_revisao = base.clone();
        outra_revisao.revisao = 2;
        assert!(!mesma_copia_do_catalogo(&base, &outra_revisao));
        let mut outra_cor = base.clone();
        outra_cor.cor = Some([1, 2, 3]);
        assert!(!mesma_copia_do_catalogo(&base, &outra_cor));
    }

    /// Código em outro sistema não diferencia a cópia: o catálogo que ganha o código não cria um
    /// segundo material igual no projeto.
    #[test]
    fn mesma_copia_ignora_os_codigos_externos() {
        let base = carvalho_do_catalogo();
        let mut com_codigo = base.clone();
        com_codigo
            .codigos_externos
            .insert("Leo (SP)".into(), "L-1".into());
        assert!(mesma_copia_do_catalogo(&base, &com_codigo));
        assert!(mesma_copia_do_catalogo(&com_codigo, &base));
    }
}
