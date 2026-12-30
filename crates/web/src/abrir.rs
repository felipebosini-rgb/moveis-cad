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

const MIB: u64 = 1 << 20;

/// Os limites do iPad. O `arquivo` abre o que o desktop abre (1 GiB no total); a aba do Safari
/// no iPad morre bem antes disso, e o `.axarq` pode chegar por mensagem, então o teto é menor:
/// - 256 MiB no total descompactado: o `importar` descompacta tudo para validar e o `abrir`
///   descompacta de novo; com 256 MiB o pico fica na ordem de algumas centenas de MiB no wasm.
/// - 64 MiB por recurso (textura, malha): um recurso maior que isso não cabe com folga no aparelho.
/// - 32 MiB por JSON e 64 MiB de JSON no total: o JSON vira uma árvore `serde_json::Value`, que
///   ocupa várias vezes o tamanho do texto. Projeto de marcenaria, mesmo grande, fica bem abaixo.
/// - 10 000 entradas, como no desktop (o `max_arquivo` do `arquivo` soma isso ao tamanho).
///
/// Com estes valores o maior arquivo aceito (o `max_arquivo` do `arquivo`) passa de 280 MiB.
pub const LIMITES_IPAD: Limites = Limites {
    max_entrada: 64 * MIB,
    max_entrada_json: 32 * MIB,
    max_total_json: 64 * MIB,
    max_total: 256 * MIB,
    max_entradas: 10_000,
};

/// O projeto aberto e os avisos do que o `arquivo` precisou corrigir ou deixou de fora.
#[derive(Debug)]
pub struct Aberto {
    pub projeto: Projeto,
    pub avisos: Vec<String>,
}

/// Confere o tamanho do arquivo escolhido antes de ler um byte dele (`File.size()` no navegador).
/// A mensagem diz o tamanho em MiB, arredondado para cima, para a pessoa saber que é grande demais.
pub fn verificar_tamanho(tamanho: u64, limites: &Limites) -> Result<(), String> {
    if tamanho <= limites.max_arquivo() {
        Ok(())
    } else {
        Err(format!(
            "Arquivo grande demais para abrir neste aparelho ({} MB).",
            tamanho.div_ceil(MIB)
        ))
    }
}

/// Abre o `.axarq` de `bytes` com os limites do iPad. O erro já vem como texto para a tela.
pub fn abrir_bytes(bytes: &[u8], relogio: Arc<dyn Relogio>) -> Result<Aberto, String> {
    abrir_bytes_com(bytes, relogio, LIMITES_IPAD)
}

/// Abre o `.axarq` de `bytes` com os `limites` dados (o iPad usa [`LIMITES_IPAD`]).
pub fn abrir_bytes_com(
    bytes: &[u8],
    relogio: Arc<dyn Relogio>,
    limites: Limites,
) -> Result<Aberto, String> {
    let documento = DocumentoLocal::importar(
        ArmazenamentoMemoria::default(),
        BASE,
        bytes,
        Arc::clone(&relogio),
        limites,
    )
    .map_err(|erro| erro.to_string())?;
    let armazenamento = documento.into_armazenamento();
    match DocumentoLocal::abrir(armazenamento, BASE, relogio, limites)
        .map_err(|erro| erro.to_string())?
    {
        AberturaLocal::Pronto(pronto) => Ok(Aberto {
            projeto: pronto.projeto,
            avisos: pronto.avisos.iter().map(texto_do_aviso).collect(),
        }),
        // Diário novo, recém-criado: não há passos para recuperar. Se isto acontecer, o arquivo
        // não deve ser aberto sem conferência, então a tela mostra o motivo.
        AberturaLocal::Recuperacao(_) => Err(
            "Este arquivo tem alterações não gravadas que este aparelho não consegue recuperar."
                .into(),
        ),
    }
}

/// O aviso do `arquivo` quando a abertura usou a cópia de reserva (`.axarq.tmp`). Nesse caso o diário
/// de outra gravação já está nela, então o aviso não diz que as alterações ficaram "sem aplicar".
pub fn texto_do_aviso_com_reserva(aviso: &AvisoLocal) -> String {
    match aviso {
        AvisoLocal::DiarioDeOutraGravacao { guardado } => format!(
            "Alterações não salvas de outra gravação já estão na cópia de reserva usada. O diário \
             anterior ficou guardado neste aparelho como “{guardado}”."
        ),
        outro => texto_do_aviso(outro),
    }
}

/// Começo do aviso de conversão de versão (`ArquivoDeVersaoAnterior`), antes do número do arquivo.
const INICIO_DO_AVISO_DE_CONVERSAO: &str = "Arquivo da versão ";
/// O trecho do aviso de conversão que vem antes do número da versão do programa.
const TRECHO_DA_VERSAO_DO_PROGRAMA: &str = ", convertido para a versão ";

/// `true` só para o aviso de conversão de versão de arquivo (`ArquivoDeVersaoAnterior`), já em texto.
pub fn e_aviso_de_conversao(texto: &str) -> bool {
    texto.starts_with(INICIO_DO_AVISO_DE_CONVERSAO) && texto.contains(TRECHO_DA_VERSAO_DO_PROGRAMA)
}

/// `true` se todos os avisos são de conversão. Um só aviso de outro tipo (perda de dados, falha ao salvar) dá `false`.
pub fn so_avisos_de_conversao(avisos: &[String]) -> bool {
    avisos.iter().all(|aviso| e_aviso_de_conversao(aviso))
}

/// O aviso do `arquivo` em português, para uma linha discreta na tela.
pub fn texto_do_aviso(aviso: &AvisoLocal) -> String {
    match aviso {
        AvisoLocal::ArquivoDeVersaoAnterior { arquivo, programa } => format!(
            "{}{arquivo} do formato{}{programa}.",
            INICIO_DO_AVISO_DE_CONVERSAO, TRECHO_DA_VERSAO_DO_PROGRAMA
        ),
        AvisoLocal::RecursosAusentes { nomes } => {
            format!("Recursos ausentes no arquivo: {}.", nomes.len())
        }
        AvisoLocal::RecursosCorrompidos { nomes } => {
            format!("Recursos corrompidos, não carregados: {}.", nomes.len())
        }
        AvisoLocal::SemProtecao { motivo } => format!("Sem proteção de alterações: {motivo}."),
        AvisoLocal::DiarioDeOutraGravacao { guardado } => format!(
            "Alterações não salvas de outra gravação do projeto ficaram guardadas neste aparelho como \
             “{guardado}”, sem aplicar. O suporte técnico pode recuperá-las."
        ),
        AvisoLocal::DiarioDeOutraVersao { versao, guardado } => format!(
            "Alterações não salvas de uma versão antiga do formato ({versao}) ficaram guardadas \
             neste aparelho como “{guardado}”, sem aplicar. O suporte técnico pode recuperá-las."
        ),
        AvisoLocal::DiarioComDefeito { guardado } => format!(
            "Parte das alterações não salvas estava danificada. O diário original ficou guardado \
             neste aparelho como “{guardado}”; as alterações depois do dano se perderam."
        ),
        AvisoLocal::RecuperacaoParcial {
            passo,
            motivo,
            aplicados,
            guardado,
        } => format!(
            "Só {aplicados} alterações não salvas foram recuperadas: a alteração {passo} não pôde \
             ser aplicada ({motivo}). O diário original ficou guardado neste aparelho como “{guardado}”."
        ),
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
    fn recurso_acima_do_limite_do_ipad_volta_erro() {
        // O exemplo tem entradas de algumas centenas de bytes: com um teto de 10 bytes por
        // entrada, a abertura tem de recusar, e a mensagem vem do `arquivo`.
        let apertado = Limites {
            max_entrada: 10,
            ..LIMITES_IPAD
        };
        assert!(abrir_bytes_com(EXEMPLO, relogio(), apertado).is_err());
        assert!(abrir_bytes_com(EXEMPLO, relogio(), LIMITES_IPAD).is_ok());
    }

    #[test]
    fn arquivo_grande_demais_e_recusado_antes_de_ler() {
        assert!(verificar_tamanho(1_000, &LIMITES_IPAD).is_ok());
        assert!(verificar_tamanho(LIMITES_IPAD.max_arquivo(), &LIMITES_IPAD).is_ok());
        let grande = LIMITES_IPAD.max_arquivo() + 1;
        let erro = verificar_tamanho(grande, &LIMITES_IPAD).expect_err("grande demais");
        assert!(erro.starts_with("Arquivo grande demais para abrir neste aparelho ("));
        assert!(erro.ends_with(" MB)."));
        // Um arquivo de 2 GiB (o caso que trava o iPad) é recusado sem ser lido.
        assert!(verificar_tamanho(2 << 30, &LIMITES_IPAD).is_err());
    }

    #[test]
    fn limites_do_ipad_ficam_abaixo_do_desktop() {
        let desktop = Limites::default();
        assert!(LIMITES_IPAD.max_total < desktop.max_total);
        assert!(LIMITES_IPAD.max_entrada <= desktop.max_entrada);
        assert!(LIMITES_IPAD.max_entrada_json < desktop.max_entrada_json);
        assert!(LIMITES_IPAD.max_arquivo() < 300 * MIB);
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

    #[test]
    fn aviso_do_diario_com_a_reserva_nao_diz_sem_aplicar() {
        let aviso = AvisoLocal::DiarioDeOutraGravacao {
            guardado: "obra.recuperacao.outra-gravacao.2026".into(),
        };
        let texto = texto_do_aviso_com_reserva(&aviso);
        assert!(texto.contains("cópia de reserva"), "{texto}");
        assert!(!texto.contains("sem aplicar"), "{texto}");
        assert!(
            texto.contains("“obra.recuperacao.outra-gravacao.2026”"),
            "{texto}"
        );
        // Os outros avisos seguem os mesmos, com ou sem a reserva.
        let outro = AvisoLocal::SemProtecao {
            motivo: "disco cheio".into(),
        };
        assert_eq!(texto_do_aviso_com_reserva(&outro), texto_do_aviso(&outro));
    }

    #[test]
    fn so_o_aviso_de_conversao_de_versao_e_reconhecido() {
        let conversao = texto_do_aviso(&AvisoLocal::ArquivoDeVersaoAnterior {
            arquivo: 22,
            programa: 30,
        });
        assert_eq!(
            conversao,
            "Arquivo da versão 22 do formato, convertido para a versão 30."
        );
        assert!(e_aviso_de_conversao(&conversao));
        let ausentes = texto_do_aviso(&AvisoLocal::RecursosAusentes {
            nomes: vec!["a.png".into()],
        });
        assert!(!e_aviso_de_conversao(&ausentes));
        assert!(!e_aviso_de_conversao(
            "Aberto só para leitura: a gravação não foi completada."
        ));
        assert!(!e_aviso_de_conversao(""));
        // Um aviso de perda junto do de conversão continua na página.
        assert!(so_avisos_de_conversao(std::slice::from_ref(&conversao)));
        assert!(!so_avisos_de_conversao(&[conversao, ausentes]));
    }

    #[test]
    fn aviso_do_diario_guardado_diz_o_nome_e_que_nada_foi_aplicado() {
        let texto = texto_do_aviso(&AvisoLocal::DiarioDeOutraGravacao {
            guardado: "obra.recuperacao.outra-gravacao.2026".into(),
        });
        assert!(
            texto.contains("“obra.recuperacao.outra-gravacao.2026”"),
            "{texto}"
        );
        assert!(texto.contains("sem aplicar"), "{texto}");
        let texto = texto_do_aviso(&AvisoLocal::RecuperacaoParcial {
            passo: 3,
            motivo: "linha inválida".into(),
            aplicados: 2,
            guardado: "obra.recuperacao.x".into(),
        });
        assert!(texto.starts_with("Só 2 alterações"), "{texto}");
        assert!(texto.contains("alteração 3 não pôde"), "{texto}");
    }
}
