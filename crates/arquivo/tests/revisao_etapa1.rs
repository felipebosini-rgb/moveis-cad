//! Reproduções da revisão da etapa 1, **invertidas**: cada teste afirma o comportamento
//! correto (e falhava antes da correção). R1 a R9 são os nomes da revisão
//! (`revisao-etapa1.md`).

use arquivo::*;

/// R8: relógio errado (ano >= 10000) não pode gravar data que ninguém consegue ler.
#[test]
fn r8_data_fora_de_0000_a_9999_e_erro_tipado() {
    let d = DataHora::de_segundos(253_402_300_800); // 10000-01-01
    assert!(serde_json::to_string(&d).is_err());
    assert!(matches!(
        d.para_iso(),
        Err(ErroData::ForaDoIntervalo { .. })
    ));
}
