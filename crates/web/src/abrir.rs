//! Abre os bytes de um `.axarq` no iPad: importa num armazenamento em memória (o `arquivo`
//! faz a leitura e a conversão de versões, como no desktop) e devolve o projeto com os avisos
//! em português. Sem web_sys.
//!
//! Nesta etapa (T0-c1) o projeto só vive na memória da aba: nada é gravado no aparelho ainda.
//! Por isso o diário de alterações começa vazio e a abertura nunca cai na recuperação.

use std::sync::Arc;

use arquivo::{AberturaLocal, ArmazenamentoMemoria, AvisoLocal, DocumentoLocal, Limites, Relogio};
use modelo::Projeto;

/// Nome-base do documento dentro do armazenamento em memória (o arquivo vira `projeto.axarq`).
pub const BASE: &str = "projeto";

/// O projeto aberto e os avisos do que o `arquivo` precisou corrigir ou deixou de fora.
#[derive(Debug)]
pub struct Aberto {
    pub projeto: Projeto,
    pub avisos: Vec<String>,
}

/// Abre o `.axarq` de `bytes`. O erro já vem como texto para a tela (o `Display` do `arquivo`).
pub fn abrir_bytes(bytes: &[u8], relogio: Arc<dyn Relogio>) -> Result<Aberto, String> {
    let documento = DocumentoLocal::importar(
        ArmazenamentoMemoria::default(),
        BASE,
        bytes,
        Arc::clone(&relogio),
        Limites::default(),
    )
    .map_err(|erro| erro.to_string())?;
    let armazenamento = documento.into_armazenamento();
    match DocumentoLocal::abrir(armazenamento, BASE, relogio, Limites::default())
        .map_err(|erro| erro.to_string())?
    {
        AberturaLocal::Pronto(pronto) => Ok(Aberto {
            projeto: pronto.projeto,
            avisos: pronto.avisos.iter().map(texto_do_aviso).collect(),
        }),
        // Diário novo, recém-criado: não há passos para recuperar. Se isto acontecer, o arquivo
        // não deve ser aberto sem conferência, então a tela mostra o motivo.
        AberturaLocal::Recuperacao(_) => Err(
            "Este arquivo tem alterações não gravadas que o iPad não consegue recuperar.".into(),
        ),
    }
}

/// O aviso do `arquivo` em português, para uma linha discreta na tela.
pub fn texto_do_aviso(aviso: &AvisoLocal) -> String {
    match aviso {
        AvisoLocal::ArquivoDeVersaoAnterior { arquivo, programa } => {
            format!("Arquivo da versão {arquivo} do formato, convertido para a versão {programa}.")
        }
        AvisoLocal::RecursosAusentes { nomes } => {
            format!("Recursos ausentes no arquivo: {}.", nomes.len())
        }
        AvisoLocal::RecursosCorrompidos { nomes } => {
            format!("Recursos corrompidos, não carregados: {}.", nomes.len())
        }
        AvisoLocal::SemProtecao { motivo } => format!("Sem proteção de alterações: {motivo}."),
        _ => "O arquivo foi aberto com um aviso.".to_owned(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::relogio::RelogioFixo;

    const EXEMPLO: &[u8] = include_bytes!("../../arquivo/tests/dados/exemplo-v22.axarq");

    fn relogio() -> Arc<dyn Relogio> {
        Arc::new(RelogioFixo { ms: 1_000.0 })
    }

    #[test]
    fn abre_o_exemplo_com_paredes_e_comodos() {
        let aberto = abrir_bytes(EXEMPLO, relogio()).expect("o exemplo abre");
        assert_eq!(aberto.projeto.paredes().len(), 3);
        assert_eq!(aberto.projeto.comodos().len(), 2);
        assert_eq!(aberto.projeto.niveis().len(), 2);
    }

    #[test]
    fn bytes_que_nao_sao_um_arquivo_viram_erro_legivel() {
        let erro = abrir_bytes(b"isto nao e um zip", relogio()).expect_err("deve recusar");
        assert!(!erro.is_empty());
    }

    #[test]
    fn arquivo_truncado_viram_erro_e_nao_panico() {
        let metade = &EXEMPLO[..EXEMPLO.len() / 2];
        assert!(abrir_bytes(metade, relogio()).is_err());
    }

    #[test]
    fn avisos_viram_frases_em_portugues() {
        let texto = texto_do_aviso(&AvisoLocal::RecursosAusentes {
            nomes: vec!["a.png".into(), "b.png".into()],
        });
        assert_eq!(texto, "Recursos ausentes no arquivo: 2.");
        let texto = texto_do_aviso(&AvisoLocal::SemProtecao {
            motivo: "disco cheio".into(),
        });
        assert_eq!(texto, "Sem proteção de alterações: disco cheio.");
    }
}
