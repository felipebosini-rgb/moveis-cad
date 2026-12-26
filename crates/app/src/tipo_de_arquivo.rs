//! O que é cada arquivo que o programa abre ou traz para um projeto, pela extensão. Uma regra só,
//! usada pelo Abrir (que aceita tudo), pelo Trazer arquivo (tudo menos o projeto) e pelos filtros
//! dos diálogos de arquivo. Sem diferença entre maiúsculas e minúsculas.

use std::path::Path;

use arquivo::EXTENSAO;

/// O tipo de um arquivo que o programa reconhece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeArquivo {
    /// Um projeto `.axarq`.
    Projeto,
    /// Um modelo 3D (glTF, OBJ, Collada, 3DS, FBX e, com a feature `skp`, SketchUp).
    Modelo3d,
    /// Um IFC (ou IFCZIP).
    Ifc,
    /// Um projeto do Revit, com a feature `rvt`.
    #[cfg(feature = "rvt")]
    Revit,
    /// Uma planta CAD (DWG ou DXF).
    Planta,
}

/// Modelos 3D que sempre são lidos.
const EXTENSOES_MODELO_3D: &[&str] = &["glb", "gltf", "obj", "dae", "3ds", "fbx"];
/// Modelos 3D do SketchUp: só com a feature `skp` (o leitor de .skp, ver `Cargo.toml`).
const EXTENSOES_SKP: &[&str] = &["skp"];
const EXTENSOES_IFC: &[&str] = &["ifc", "ifczip"];
/// Projetos do Revit: só com a feature `rvt`. A família (`.rfa`) e o modelo (`.rte`) não são projetos.
#[cfg(feature = "rvt")]
const EXTENSOES_RVT: &[&str] = &["rvt"];
const EXTENSOES_PLANTA: &[&str] = &["dwg", "dxf"];

/// O tipo do arquivo `caminho`, com a feature `skp` deste programa. `None`: extensão que o
/// programa não lê (ou `.skp` numa compilação sem o leitor, ver [`skp_sem_leitor`]).
pub fn tipo_do_arquivo(caminho: &Path) -> Option<TipoDeArquivo> {
    tipo_do_arquivo_com(caminho, cfg!(feature = "skp"))
}

/// Igual a [`tipo_do_arquivo`], com a feature `skp` dada (para testar as duas compilações).
pub fn tipo_do_arquivo_com(caminho: &Path, com_skp: bool) -> Option<TipoDeArquivo> {
    let extensao = caminho.extension()?.to_str()?.to_ascii_lowercase();
    let extensao = extensao.as_str();
    if extensao == EXTENSAO {
        Some(TipoDeArquivo::Projeto)
    } else if EXTENSOES_MODELO_3D.contains(&extensao)
        || (com_skp && EXTENSOES_SKP.contains(&extensao))
    {
        Some(TipoDeArquivo::Modelo3d)
    } else if EXTENSOES_IFC.contains(&extensao) {
        Some(TipoDeArquivo::Ifc)
    } else if EXTENSOES_PLANTA.contains(&extensao) {
        Some(TipoDeArquivo::Planta)
    } else {
        #[cfg(feature = "rvt")]
        if EXTENSOES_RVT.contains(&extensao) {
            return Some(TipoDeArquivo::Revit);
        }
        None
    }
}

/// Um `.skp` numa compilação sem o leitor (a feature `skp` desligada): a barra de status diz por
/// que o arquivo não entra, em vez de dizer que a extensão é desconhecida.
pub fn skp_sem_leitor(caminho: &Path, com_skp: bool) -> bool {
    !com_skp
        && caminho
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("skp"))
}

/// Extensões com a forma minúscula e a maiúscula. O filtro do GTK diferencia maiúsculas fora do
/// Windows, e arquivos vindos do Windows costumam ter a extensão em maiúsculo.
fn com_caixa(extensoes: &[&str]) -> Vec<String> {
    extensoes
        .iter()
        .flat_map(|e| [e.to_string(), e.to_uppercase()])
        .collect()
}

/// Os grupos de filtro de um diálogo de arquivo: o nome do filtro e as extensões. `com_projeto`:
/// inclui o `.axarq` (o Abrir; o Trazer arquivo não traz um projeto).
pub fn grupos_de_filtro(com_projeto: bool, com_skp: bool) -> Vec<(&'static str, Vec<String>)> {
    let mut modelos = EXTENSOES_MODELO_3D.to_vec();
    if com_skp {
        modelos.extend_from_slice(EXTENSOES_SKP);
    }
    let mut grupos = Vec::new();
    if com_projeto {
        grupos.push(("Projeto Axiordos Arq", com_caixa(&[EXTENSAO])));
    }
    grupos.push(("Modelos 3D", com_caixa(&modelos)));
    grupos.push(("IFC", com_caixa(EXTENSOES_IFC)));
    #[cfg(feature = "rvt")]
    grupos.push(("Revit", com_caixa(EXTENSOES_RVT)));
    grupos.push(("Plantas CAD (DWG, DXF)", com_caixa(EXTENSOES_PLANTA)));
    grupos
}

/// Acrescenta ao diálogo o filtro "Todos os formatos" (primeiro) e um filtro por grupo.
pub fn aplicar_filtros(dialogo: rfd::AsyncFileDialog, com_projeto: bool) -> rfd::AsyncFileDialog {
    let grupos = grupos_de_filtro(com_projeto, cfg!(feature = "skp"));
    let todas: Vec<String> = grupos.iter().flat_map(|(_, e)| e.clone()).collect();
    grupos.iter().fold(
        dialogo.add_filter("Todos os formatos", &todas),
        |d, (nome, extensoes)| d.add_filter(*nome, extensoes),
    )
}

/// Como um arquivo de modelo, IFC ou planta entra num projeto: qual tela de importação abre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rota {
    Modelo3d,
    Ifc,
    #[cfg(feature = "rvt")]
    Revit,
    Planta,
}

/// A rota de importação de um tipo de arquivo. `None` para o projeto (que não se importa).
pub fn rota_de_importacao(tipo: TipoDeArquivo) -> Option<Rota> {
    match tipo {
        TipoDeArquivo::Projeto => None,
        TipoDeArquivo::Modelo3d => Some(Rota::Modelo3d),
        TipoDeArquivo::Ifc => Some(Rota::Ifc),
        #[cfg(feature = "rvt")]
        TipoDeArquivo::Revit => Some(Rota::Revit),
        TipoDeArquivo::Planta => Some(Rota::Planta),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::PathBuf;

    fn tipo(nome: &str) -> Option<TipoDeArquivo> {
        tipo_do_arquivo_com(&PathBuf::from(nome), true)
    }

    #[test]
    fn cada_extensao_de_modelo_3d() {
        for ext in ["glb", "gltf", "obj", "dae", "3ds", "fbx"] {
            assert_eq!(
                tipo(&format!("peca.{ext}")),
                Some(TipoDeArquivo::Modelo3d),
                "{ext}"
            );
        }
    }

    #[test]
    fn skp_e_modelo_3d_com_a_feature() {
        assert_eq!(tipo("sala.skp"), Some(TipoDeArquivo::Modelo3d));
        assert_eq!(tipo_do_arquivo_com(Path::new("sala.skp"), false), None);
    }

    #[test]
    fn skp_sem_leitor_so_quando_a_feature_falta() {
        assert!(skp_sem_leitor(Path::new("sala.skp"), false));
        assert!(skp_sem_leitor(Path::new("SALA.SKP"), false));
        assert!(!skp_sem_leitor(Path::new("sala.skp"), true));
        assert!(!skp_sem_leitor(Path::new("sala.obj"), false));
    }

    #[test]
    fn ifc_e_ifczip() {
        assert_eq!(tipo("casa.ifc"), Some(TipoDeArquivo::Ifc));
        assert_eq!(tipo("casa.ifczip"), Some(TipoDeArquivo::Ifc));
    }

    /// Sem a chave, o `.rvt` é uma extensão desconhecida, como sempre foi.
    #[test]
    fn rvt_so_existe_com_a_chave() {
        let com_a_chave = cfg!(feature = "rvt");
        for nome in ["casa.rvt", "CASA.RVT"] {
            assert_eq!(tipo(nome).is_some(), com_a_chave, "{nome}");
        }
        for com_projeto in [true, false] {
            let grupos = grupos_de_filtro(com_projeto, true);
            let tem = grupos.iter().any(|(nome, extensoes)| {
                *nome == "Revit" && extensoes == &["rvt".to_string(), "RVT".to_string()]
            });
            assert_eq!(tem, com_a_chave);
            assert_eq!(grupos.iter().any(|(nome, _)| *nome == "Revit"), com_a_chave);
        }
        for outro in ["porta.rfa", "modelo.rte", "casa.rvt.bak"] {
            assert_eq!(tipo(outro), None, "{outro}");
        }
        #[cfg(feature = "rvt")]
        {
            assert_eq!(tipo("casa.rvt"), Some(TipoDeArquivo::Revit));
            assert_eq!(rota_de_importacao(TipoDeArquivo::Revit), Some(Rota::Revit));
        }
    }

    #[test]
    fn plantas_dwg_e_dxf() {
        assert_eq!(tipo("planta.dwg"), Some(TipoDeArquivo::Planta));
        assert_eq!(tipo("planta.dxf"), Some(TipoDeArquivo::Planta));
    }

    #[test]
    fn projeto_axarq() {
        assert_eq!(tipo("obra.axarq"), Some(TipoDeArquivo::Projeto));
    }

    #[test]
    fn maiusculas_contam_igual() {
        assert_eq!(tipo("OBRA.SKP"), Some(TipoDeArquivo::Modelo3d));
        assert_eq!(tipo("planta.DWG"), Some(TipoDeArquivo::Planta));
        assert_eq!(tipo("CASA.IFCZIP"), Some(TipoDeArquivo::Ifc));
        assert_eq!(tipo("OBRA.AXARQ"), Some(TipoDeArquivo::Projeto));
    }

    #[test]
    fn sem_extensao_ou_desconhecida_nao_e_nada() {
        assert_eq!(tipo("sem_extensao"), None);
        assert_eq!(tipo("texto.txt"), None);
        assert_eq!(tipo("obra.axarq.bak"), None);
        assert_eq!(tipo("/p/obra."), None);
    }

    #[test]
    fn rota_de_cada_tipo() {
        assert_eq!(rota_de_importacao(TipoDeArquivo::Projeto), None);
        assert_eq!(
            rota_de_importacao(TipoDeArquivo::Modelo3d),
            Some(Rota::Modelo3d)
        );
        assert_eq!(rota_de_importacao(TipoDeArquivo::Ifc), Some(Rota::Ifc));
        assert_eq!(
            rota_de_importacao(TipoDeArquivo::Planta),
            Some(Rota::Planta)
        );
    }

    #[test]
    fn filtros_trazem_minuscula_e_maiuscula() {
        let grupos = grupos_de_filtro(true, true);
        let (_, projeto) = &grupos[0];
        assert_eq!(projeto, &["axarq".to_string(), "AXARQ".to_string()]);
        let (_, modelos) = &grupos[1];
        assert!(modelos.contains(&"skp".to_string()) && modelos.contains(&"SKP".to_string()));
    }

    #[test]
    fn trazer_arquivo_nao_oferece_o_projeto_nem_skp_sem_a_feature() {
        let grupos = grupos_de_filtro(false, false);
        assert!(
            grupos
                .iter()
                .all(|(_, e)| !e.contains(&"axarq".to_string()))
        );
        assert!(grupos.iter().all(|(_, e)| !e.contains(&"skp".to_string())));
        assert_eq!(grupos.len(), 3 + usize::from(cfg!(feature = "rvt")));
    }
}
