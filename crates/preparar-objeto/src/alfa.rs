//! Modo de transparência de cada material, lido do JSON do glTF (`alphaMode`).
//!
//! O importador não entrega o `alphaMode` (só a opacidade do fator), então a ferramenta lê o JSON do próprio
//! arquivo. O índice de cada modo é o índice do material no glTF, que é o mesmo de `Cena::materiais`.

use serde_json::Value;

/// O `alphaMode` de um material do glTF. Ausente vale `OPAQUE`, como na especificação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoDeAlfa {
    Opaco,
    Mascara,
    Mistura,
}

impl ModoDeAlfa {
    /// O nome do modo no glTF (e no laudo).
    pub fn nome(self) -> &'static str {
        match self {
            Self::Opaco => "OPAQUE",
            Self::Mascara => "MASK",
            Self::Mistura => "BLEND",
        }
    }

    /// Lê um `alphaMode` do glTF. Valor desconhecido é erro: não se chuta o modo.
    pub fn do_texto(texto: &str) -> Result<Self, String> {
        match texto {
            "OPAQUE" => Ok(Self::Opaco),
            "MASK" => Ok(Self::Mascara),
            "BLEND" => Ok(Self::Mistura),
            outro => Err(format!("alphaMode desconhecido no glTF: \"{outro}\"")),
        }
    }
}

/// Os modos de todos os materiais do arquivo (GLB ou glTF), na ordem do arquivo.
pub fn modos_do_arquivo(bytes: &[u8]) -> Result<Vec<ModoDeAlfa>, String> {
    let json = if bytes.starts_with(b"glTF") {
        json_do_glb(bytes)?
    } else {
        bytes
    };
    let raiz: Value =
        serde_json::from_slice(json).map_err(|e| format!("JSON do glTF não lido: {e}"))?;
    let materiais = raiz
        .get("materials")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    materiais
        .iter()
        .map(|material| match material.get("alphaMode") {
            None => Ok(ModoDeAlfa::Opaco),
            Some(valor) => ModoDeAlfa::do_texto(valor.as_str().unwrap_or("")),
        })
        .collect()
}

/// O chunk JSON de um GLB: cabeçalho de 12 bytes, depois o tamanho e o tipo (`JSON`) do primeiro chunk.
fn json_do_glb(bytes: &[u8]) -> Result<&[u8], String> {
    let cabecalho = bytes
        .get(12..20)
        .ok_or_else(|| "GLB curto demais para ter o JSON".to_owned())?;
    let tamanho =
        u32::from_le_bytes([cabecalho[0], cabecalho[1], cabecalho[2], cabecalho[3]]) as usize;
    if &cabecalho[4..8] != b"JSON" {
        return Err("o primeiro chunk do GLB não é o JSON".to_owned());
    }
    bytes
        .get(20..20 + tamanho)
        .ok_or_else(|| "o chunk JSON do GLB passa do fim do arquivo".to_owned())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn material_sem_alpha_mode_e_opaco() {
        let json = br#"{"materials":[{"name":"a"},{"alphaMode":"MASK"},{"alphaMode":"BLEND"}]}"#;
        assert_eq!(
            modos_do_arquivo(json).expect("lido"),
            vec![ModoDeAlfa::Opaco, ModoDeAlfa::Mascara, ModoDeAlfa::Mistura]
        );
    }

    #[test]
    fn alpha_mode_desconhecido_recusa() {
        let json = br#"{"materials":[{"alphaMode":"TALVEZ"}]}"#;
        assert!(modos_do_arquivo(json).unwrap_err().contains("TALVEZ"));
    }

    #[test]
    fn le_o_json_de_um_glb() {
        let json = br#"{"materials":[{"alphaMode":"MASK"}]}"#;
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&((20 + json.len()) as u32).to_le_bytes());
        glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(json);
        assert_eq!(
            modos_do_arquivo(&glb).expect("lido"),
            vec![ModoDeAlfa::Mascara]
        );
    }
}
