//! A página da foto 360° (`.html`) que sai junto com o JPG, com o mesmo nome. A página só é gravada depois que o
//! JPG já está no destino, e toda falha dela vira [`Pagina::Falhou`]: a foto não se perde por causa da página.
//! A gravação só mexe num `.html` que é dela: o que tem a marca `MARCA_DA_PAGINA` nos primeiros 512 bytes.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use vista3d::exportacao::panorama_html::{MARCA_DA_PAGINA, html_da_foto_360};

use editor::prancha::saida::{ComandoDeAbrir, SistemaDeAbrir, comando_de_abrir};

use crate::imagem_ui;

/// Quantos bytes do começo do `.html` se leem para ver se ele é da foto 360°.
const INICIO_LIDO: u64 = 512;

/// O que aconteceu com a página da foto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pagina {
    /// Não houve página: a foto final comum, ou a 360° pedida sem página.
    Nenhuma,
    /// O `.html` foi gravado neste caminho.
    Gravada(PathBuf),
    /// A página não pôde ser gerada ou gravada. O JPG continua no destino.
    Falhou {
        /// O `.html` que estava no lugar (com a marca) continuou: é o da foto anterior.
        antiga: bool,
    },
}

/// O caminho da página do JPG: o mesmo nome, com a extensão `.html`.
pub fn caminho_da_pagina(jpg: &Path) -> PathBuf {
    jpg.with_extension("html")
}

/// Se o `.html` é da foto 360°: tem a marca nos primeiros 512 bytes. Pasta, arquivo ilegível ou sem a marca não é.
fn e_a_pagina_da_foto(html: &Path) -> bool {
    if html.is_dir() {
        return false;
    }
    let Ok(arquivo) = File::open(html) else {
        return false;
    };
    let mut inicio = Vec::new();
    if arquivo.take(INICIO_LIDO).read_to_end(&mut inicio).is_err() {
        return false;
    }
    inicio
        .windows(MARCA_DA_PAGINA.len())
        .any(|janela| janela == MARCA_DA_PAGINA.as_bytes())
}

/// Se a foto 360° não pode sair em `jpg` por causa do `.html` que já está no lugar dele. Com o `.html` ausente, sai
/// livre. Com o `.html` que não é da foto 360° (sem a marca, ilegível ou pasta), é bloqueada. Com o `.html` da foto
/// 360°, é livre só se o `.jpg` também existe: a pessoa confirmou trocar o par. O "Salvar como" só confirmou o `.jpg`,
/// por isso o `.html` alheio não sai por cima.
pub fn pagina_bloqueada(jpg: &Path) -> bool {
    let html = caminho_da_pagina(jpg);
    if !html.exists() {
        return false;
    }
    if !e_a_pagina_da_foto(&html) {
        return true;
    }
    !jpg.exists()
}

/// Gera a página da foto 360° e grava em [`caminho_da_pagina`], com as mesmas tentativas do JPG. Não devolve erro:
/// qualquer falha é `Falhou`. Um `.html` que não é da foto 360° não é tocado (`antiga: false`). Se o que está no
/// lugar é da foto anterior, ele continua quando a página falha (`antiga: true`). A marca é conferida de novo logo
/// antes de gravar, porque o arquivo pode mudar enquanto a página é gerada. Não confere cancelamento: o JPG já está
/// gravado e a foto é dada como pronta.
pub(super) fn gravar_a_pagina(
    png: &[u8],
    titulo: &str,
    jpg: &Path,
    renomear: impl FnMut(&Path, &Path) -> io::Result<()>,
    (tentativas, espera): (u32, Duration),
) -> Pagina {
    let html = caminho_da_pagina(jpg);
    if html.exists() && !e_a_pagina_da_foto(&html) {
        return Pagina::Falhou { antiga: false };
    }
    let antiga = html.exists();
    let Ok(texto) = html_da_foto_360(png, titulo) else {
        return Pagina::Falhou { antiga };
    };
    if html.exists() && !e_a_pagina_da_foto(&html) {
        return Pagina::Falhou { antiga: false };
    }
    let arquivos = [(html.clone(), texto.into_bytes())];
    match imagem_ui::gravar_conjunto_com(&arquivos, renomear, tentativas, espera) {
        Ok(_) => Pagina::Gravada(html),
        Err(_) => Pagina::Falhou { antiga },
    }
}

/// Abre o `.html` no navegador padrão. O caminho vai absoluto, e um arquivo que não existe mais não chama `executar`.
/// Qualquer falha do comando ou do executor vira a mesma frase, com o caminho para abrir pela pasta.
pub fn abrir_no_navegador(
    html: &Path,
    sistema: SistemaDeAbrir,
    executar: &dyn Fn(&ComandoDeAbrir) -> Result<(), String>,
) -> Result<(), String> {
    let absoluto = std::path::absolute(html).unwrap_or_else(|_| html.to_path_buf());
    if !absoluto.exists() {
        return Err(format!(
            "O arquivo {} não está mais na pasta.",
            absoluto.display()
        ));
    }
    let falha = || {
        format!(
            "Não foi possível abrir o navegador. Abra o arquivo {} pela pasta.",
            absoluto.display()
        )
    };
    let comando = comando_de_abrir(sistema, &absoluto).map_err(|_| falha())?;
    executar(&comando).map_err(|_| falha())
}
