//! O registro de eventos em texto: `%TEMP%\AxiordosArq-instalador-<data-hora>.log`.
//!
//! Escrever o registro nunca bloqueia a operação: se o arquivo não puder ser criado, as linhas
//! são descartadas em silêncio (o erro verdadeiro sai pela tela).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Um registro de eventos de uma operação.
pub struct RegistroDeEventos {
    caminho: PathBuf,
    arquivo: Option<File>,
}

/// Grava avisos de uma operação à parte (`AxiordosArq-instalador-<operacao>-...log`, na pasta
/// temporária). Sem aviso, não cria arquivo nenhum.
pub fn gravar_avisos(operacao: &str, avisos: &[String]) {
    if avisos.is_empty() {
        return;
    }
    let mut registro = RegistroDeEventos::abrir(&std::env::temp_dir(), operacao);
    for aviso in avisos {
        registro.escrever(aviso);
    }
}

impl RegistroDeEventos {
    /// Abre o registro na pasta dada, com o nome da operação e a data e hora.
    pub fn abrir(pasta: &Path, operacao: &str) -> Self {
        let momento = chrono::Local::now().format("%Y-%m-%d-%H%M%S-%3f");
        let caminho = pasta.join(format!("AxiordosArq-instalador-{operacao}-{momento}.log"));
        let arquivo = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(&caminho)
            .ok();
        RegistroDeEventos { caminho, arquivo }
    }

    /// O caminho do registro (para mostrar na tela de erro).
    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    /// Anota uma linha com a hora.
    pub fn escrever(&mut self, texto: &str) {
        if let Some(arquivo) = self.arquivo.as_mut() {
            let hora = chrono::Local::now().format("%H:%M:%S%.3f");
            let _ = writeln!(arquivo, "{hora} {texto}");
            let _ = arquivo.flush();
        }
    }
}
