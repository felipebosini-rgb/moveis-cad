//! Os materiais do acervo CC0/Apache-2.0 dentro do projeto: a leitura conferida das imagens de um
//! item e a "materialização" da cópia, que põe as imagens no projeto como recursos.
//!
//! O módulo se chama `materiais_do_acervo` para não ser confundido com o pacote `acervo`, que ele usa.
//! Não tem tela: quem traz o material (a sessão) é que decide o que fazer com os avisos.

use std::sync::Arc;

use acervo::{Acervo, Papel, sha256_hex};
use modelo::{AparenciaMaterial, Id, MapasMaterial, Material, OrigemAcervo, Recurso, Tx};

use crate::movel::ErroEdicao;

/// Os arquivos de imagem de um item do acervo, lidos e conferidos pelo sha256 do manifesto. A cor é
/// obrigatória; relevo e rugosidade só quando o item os tem. Cada um vem com a extensão do arquivo
/// no acervo (`png`, `jpg` ou `jpeg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagensDoItem {
    pub cor: Vec<u8>,
    pub extensao_cor: String,
    pub relevo: Option<Vec<u8>>,
    pub extensao_relevo: Option<String>,
    pub rugosidade: Option<Vec<u8>>,
    pub extensao_rugosidade: Option<String>,
}

/// Os bytes de imagem que a sessão guarda depois de a transação dar certo: o hash do conteúdo (que é
/// o hash do recurso no projeto) e os bytes. A sessão acha o id do recurso pelo hash.
pub(crate) type ImagensPendentes = Vec<(String, Arc<[u8]>)>;

/// Lê as imagens de um item do acervo. Cada arquivo é conferido pelo tamanho e pelo sha256 do
/// manifesto (ver `Acervo::ler_arquivo`): um arquivo trocado ou estragado é recusado aqui.
pub fn ler_imagens(acervo: &Acervo, id: &str) -> Result<ImagensDoItem, ErroEdicao> {
    let item = acervo
        .item(id)
        .ok_or_else(|| ErroEdicao::Acervo(format!("não há o item {id:?} no acervo instalado")))?;
    let ler = |papel: Papel| -> Result<Option<(Vec<u8>, String)>, ErroEdicao> {
        let Some(arquivo) = item.arquivos.iter().find(|a| a.papel == papel) else {
            return Ok(None);
        };
        let bytes = acervo
            .ler_arquivo(id, papel)
            .map_err(|erro| ErroEdicao::Acervo(erro.to_string()))?;
        Ok(Some((bytes, extensao_de(&arquivo.caminho))))
    };
    let (cor, extensao_cor) = ler(Papel::Cor)?
        .ok_or_else(|| ErroEdicao::Acervo(format!("o item {id:?} não tem a imagem de cor")))?;
    let (relevo, extensao_relevo) = separar(ler(Papel::Relevo)?);
    let (rugosidade, extensao_rugosidade) = separar(ler(Papel::Rugosidade)?);
    Ok(ImagensDoItem {
        cor,
        extensao_cor,
        relevo,
        extensao_relevo,
        rugosidade,
        extensao_rugosidade,
    })
}

/// Extensão em minúsculas do caminho do arquivo no acervo (`materiais/Wood049_cor.jpg` -> `jpg`).
fn extensao_de(caminho: &str) -> String {
    caminho
        .rsplit_once('.')
        .map(|(_, extensao)| extensao.to_ascii_lowercase())
        .unwrap_or_default()
}

fn separar(par: Option<(Vec<u8>, String)>) -> (Option<Vec<u8>>, Option<String>) {
    match par {
        Some((bytes, extensao)) => (Some(bytes), Some(extensao)),
        None => (None, None),
    }
}

/// A origem do acervo de uma cópia de material, se ela tem uma.
pub(crate) fn origem_de(copia: &Material) -> Option<&OrigemAcervo> {
    copia.aparencia.as_ref().and_then(|a| a.acervo.as_ref())
}

/// Materializa a cópia de um material do catálogo que tem origem no acervo: se ainda não tem textura,
/// lê as imagens do item instalado e as põe no projeto (ver [`aplicar_imagens`]).
///
/// Sem acervo, ou com o item ausente ou de outra revisão, a cópia **volta sem imagens** e a função
/// devolve um aviso em `avisos`; nunca falha. Uma cópia sem origem no acervo volta como veio.
pub(crate) fn materializar(
    tx: &mut Tx<'_>,
    copia: Material,
    acervo: Option<&Acervo>,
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
    match ler_imagens(acervo, &origem.id) {
        Ok(imagens) => aplicar_imagens(tx, copia, &imagens, &origem.id, pendentes),
        Err(erro) => {
            avisos.push(format!(
                "{nome}: não foi possível ler as imagens de {}: {erro}; a cópia vai sem imagens.",
                origem.id
            ));
            copia
        }
    }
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
        "cor",
        id_do_acervo,
        pendentes,
    );
    let relevo = imagens
        .relevo
        .as_ref()
        .zip(imagens.extensao_relevo.as_ref())
        .map(|(bytes, extensao)| {
            recurso_do_conteudo(tx, bytes, extensao, "relevo", id_do_acervo, pendentes)
        });
    let rugosidade = imagens
        .rugosidade
        .as_ref()
        .zip(imagens.extensao_rugosidade.as_ref())
        .map(|(bytes, extensao)| {
            recurso_do_conteudo(tx, bytes, extensao, "rugosidade", id_do_acervo, pendentes)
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

/// O recurso do projeto com este conteúdo: reaproveita o que tem o mesmo hash, ou insere a linha.
fn recurso_do_conteudo(
    tx: &mut Tx<'_>,
    bytes: &[u8],
    extensao: &str,
    papel: &str,
    id_do_acervo: &str,
    pendentes: &mut ImagensPendentes,
) -> Id<Recurso> {
    let hash = sha256_hex(bytes);
    let existente = tx
        .projeto()
        .recursos()
        .iter()
        .find(|(_, r)| r.hash == hash)
        .map(|(id, _)| id);
    let id = existente.unwrap_or_else(|| {
        tx.inserir(Recurso {
            hash: hash.clone(),
            extensao: extensao.to_owned(),
            nome_original: format!("{id_do_acervo}/{papel}.{extensao}"),
        })
    });
    pendentes.push((hash, Arc::from(bytes)));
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
    fn separar_mantem_bytes_e_extensao_juntos() {
        assert_eq!(separar(None), (None, None));
        assert_eq!(
            separar(Some((vec![1, 2], "png".into()))),
            (Some(vec![1, 2]), Some("png".to_owned()))
        );
    }
}
