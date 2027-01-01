//! A foto 360° na tela da foto final: o tipo (Foto ou Foto 360°), o plano que a tela mostra (os cômodos, o
//! ponto de vista e o motivo de não haver um), o destino do JPG e a checagem do nome trocado. Funções puras,
//! com teste. A ligação com a sessão e com o global `FotoFinal` fica em `foto_final_ui.rs`.

use std::path::{Path, PathBuf};

use editor::foto_360::{PlanoDaFoto360, SemPonto, frase_do_ponto};
use modelo::{Comodo, Id};

/// A largura da foto 360°, em px (equirretangular: o dobro da altura).
pub const LARGURA_360: u32 = 4096;
/// A altura da foto 360°, em px.
pub const ALTURA_360: u32 = 2048;
/// O nome sugerido no "Salvar como" da foto 360°.
pub const NOME_SUGERIDO_360: &str = "foto-360.jpg";

/// O que a foto é: a final (PNG) ou a 360° (JPG). A Foto vem marcada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tipo {
    #[default]
    Foto,
    Foto360,
}

impl Tipo {
    /// Pela posição do botão (0 Foto, 1 Foto 360°). Qualquer outro número dá a Foto.
    pub fn do_indice(indice: i32) -> Self {
        match indice {
            1 => Self::Foto360,
            _ => Self::Foto,
        }
    }

    /// A posição do botão, o inverso de [`Tipo::do_indice`].
    pub fn indice(self) -> i32 {
        match self {
            Self::Foto => 0,
            Self::Foto360 => 1,
        }
    }

    /// O nome do tipo na tela.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Foto => "Foto final",
            Self::Foto360 => "Foto 360°",
        }
    }
}

/// O que a tela da foto 360° mostra: os cômodos (rótulo e id, na mesma ordem), a posição do cômodo do ponto,
/// e a frase do ponto ou o motivo de não haver um.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plano360 {
    pub rotulos: Vec<String>,
    pub ids: Vec<Id<Comodo>>,
    pub indice: i32,
    pub ponto: String,
    pub impedimento: String,
}

/// O plano da sessão como a tela mostra. `indice` é o do cômodo do ponto (ou o do cômodo lotado); sem cômodo,
/// 0. Com ponto, `ponto` é a frase e `impedimento` fica vazio; sem ponto, é o inverso.
pub fn plano_para_a_tela(plano: &PlanoDaFoto360) -> Plano360 {
    let ids: Vec<Id<Comodo>> = plano.comodos.iter().map(|c| c.id).collect();
    let rotulos: Vec<String> = plano.comodos.iter().map(|c| c.rotulo.clone()).collect();
    let (comodo, ponto, impedimento) = match &plano.ponto {
        Ok(ponto) => (ponto.comodo, frase_do_ponto(ponto), String::new()),
        Err(motivo) => (comodo_do_motivo(motivo), String::new(), motivo.to_string()),
    };
    let indice = comodo
        .and_then(|c| ids.iter().position(|id| *id == c))
        .and_then(|i| i32::try_from(i).ok())
        .unwrap_or(0);
    Plano360 {
        rotulos,
        ids,
        indice,
        ponto,
        impedimento,
    }
}

/// O cômodo que o motivo aponta: o lotado. Sem cômodo (a câmera dentro de um móvel), nenhum.
fn comodo_do_motivo(motivo: &SemPonto) -> Option<Id<Comodo>> {
    match motivo {
        SemPonto::SemEspaco { comodo } => Some(*comodo),
        SemPonto::CameraNoMovel => None,
    }
}

/// O destino da foto 360°. `jpg` e `jpeg` (em qualquer caixa) ficam como foram digitados; `png` (em qualquer
/// caixa) sai e entra `.jpg`; qualquer outro nome ganha `.jpg` no fim ("Casa 2.5" vira "Casa 2.5.jpg").
pub fn destino_360(escolhido: &Path) -> PathBuf {
    let extensao = escolhido
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match extensao.as_deref() {
        Some("jpg" | "jpeg") => escolhido.to_path_buf(),
        Some("png") => escolhido.with_extension("jpg"),
        _ => {
            let mut caminho = escolhido.as_os_str().to_os_string();
            caminho.push(".jpg");
            PathBuf::from(caminho)
        }
    }
}

/// Se o destino é outro arquivo que já existe. O diálogo do sistema só confirmou o nome digitado: se o programa
/// trocou a extensão, o nome novo não foi confirmado por ninguém, e um arquivo que já está lá não pode ser
/// sobrescrito sem pergunta. Com o mesmo caminho, não é troca.
pub fn nome_trocado_que_existe(escolhido: &Path, destino: &Path) -> bool {
    destino != escolhido && destino.exists()
}
