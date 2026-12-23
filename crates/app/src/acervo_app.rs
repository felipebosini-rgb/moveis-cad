//! O acervo instalado (materiais, céus e objetos CC0-1.0 e Apache-2.0), lido uma vez por processo.
//!
//! São dois pacotes: o principal (`acervo/`) e o de objetos (`acervo-objetos/`). O programa os junta num
//! conjunto ([`acervo::Acervos`]). Um pacote ausente não diz nada; um pacote estragado diz o motivo, que a
//! tela mostra. Sem nenhum pacote instalado, o programa abre normalmente, só sem as imagens do acervo. A
//! falha de abertura vai para o terminal (log), nunca impede o programa de abrir.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use acervo::{Acervos, EstadoDoPacote, TipoDePacote};

/// O que se lê dos pacotes uma vez: o conjunto (se algum pacote está instalado) e os motivos dos pacotes
/// estragados, já em português, para a tela.
struct Carregado {
    conjunto: Option<Arc<Acervos>>,
    motivos: Option<String>,
}

static CARREGADO: OnceLock<Carregado> = OnceLock::new();

/// O acervo instalado, se algum pacote está. Na primeira chamada lê as pastas (`acervo::procurar_pasta_do`)
/// e abre os dois pacotes; as seguintes devolvem o mesmo, sem ler de novo.
pub fn instalado() -> Option<Arc<Acervos>> {
    carregado().conjunto.clone()
}

/// Por que um pacote do acervo não abriu, para a tela mostrar. `None` quando nenhum pacote está
/// estragado (inclusive quando não há pacote nenhum, o caso normal). Lê o acervo (uma vez) se ainda não foi lido.
/// O aviso no terminal continua saindo.
pub fn motivo_sem_acervo() -> Option<String> {
    carregado().motivos.clone()
}

/// A frase de um pacote estragado: o nome do pacote, a pasta (o nome dela, para achar o que quebrou) e o
/// motivo. Só o nome da pasta, não o caminho todo: a frase tem de caber na tela.
pub fn motivo_do_estragado(tipo: TipoDePacote, pasta: Option<&Path>, erro: &str) -> String {
    let nome_da_pasta = pasta
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned());
    match nome_da_pasta {
        Some(nome) => format!("O {} não abriu (pasta {nome}): {erro}.", tipo.rotulo()),
        None => format!("O {} não abriu: {erro}.", tipo.rotulo()),
    }
}

fn carregado() -> &'static Carregado {
    CARREGADO.get_or_init(carregar)
}

fn carregar() -> Carregado {
    let principal = acervo::procurar_pasta_do(TipoDePacote::Principal);
    let objetos = acervo::procurar_pasta_do(TipoDePacote::Objetos);
    let extra = acervo::procurar_pasta_do(TipoDePacote::Extra);
    let conjunto =
        Acervos::abrir_com_extra(principal.as_deref(), objetos.as_deref(), extra.as_deref());
    let mut motivos: Vec<String> = Vec::new();
    for tipo in TipoDePacote::TODOS {
        if let EstadoDoPacote::Estragado(erro) = conjunto.estado(tipo) {
            let pasta = match tipo {
                TipoDePacote::Principal => principal.as_deref(),
                TipoDePacote::Objetos => objetos.as_deref(),
                TipoDePacote::Extra => extra.as_deref(),
            };
            let motivo = motivo_do_estragado(tipo, pasta, erro);
            eprintln!("Aviso: {motivo} O programa segue sem ele");
            motivos.push(motivo);
        }
    }
    let motivos = (!motivos.is_empty()).then(|| motivos.join(" "));
    let conjunto = conjunto.ha_algum_instalado().then(|| Arc::new(conjunto));
    Carregado { conjunto, motivos }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn motivo_do_pacote_estragado_diz_o_nome_do_pacote_e_a_pasta() {
        let motivo = motivo_do_estragado(
            TipoDePacote::Objetos,
            Some(Path::new("/x/y/acervo-objetos")),
            "JSON inválido",
        );
        assert_eq!(
            motivo,
            "O acervo de objetos não abriu (pasta acervo-objetos): JSON inválido."
        );
    }

    #[test]
    fn motivo_sem_pasta_nao_inventa_nome() {
        let motivo = motivo_do_estragado(TipoDePacote::Principal, None, "sem arquivo");
        assert_eq!(motivo, "O acervo não abriu: sem arquivo.");
    }
}
