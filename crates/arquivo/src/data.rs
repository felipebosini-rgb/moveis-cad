//! Data e hora em UTC, gravadas no formato ISO 8601 (`2026-12-04T13:45:10Z`).
//!
//! A conversão entre segundos desde 1970 e data do calendário é escrita à mão (algoritmo
//! `days_from_civil`/`civil_from_days` de Howard Hinnant), sem dependência.

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Menor instante que o formato escreve: `0000-01-01T00:00:00Z`.
const MINIMO: i64 = -62_167_219_200;
/// Maior instante que o formato escreve: `9999-12-31T23:59:59Z`.
const MAXIMO: i64 = 253_402_300_799;

/// Por que um texto ou instante de data e hora não vale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroData {
    /// O instante está fora de `0000-01-01T00:00:00Z` a `9999-12-31T23:59:59Z`, o que cabe
    /// nos quatro dígitos do ano do formato (um relógio errado pode dar isso).
    ForaDoIntervalo { segundos: i64 },
    /// O texto não é `AAAA-MM-DDTHH:MM:SSZ` (data impossível, fuso diferente de `Z`...).
    Formato,
}

impl fmt::Display for ErroData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroData::ForaDoIntervalo { segundos } => write!(
                f,
                "data fora do intervalo 0000 a 9999 ({segundos} s desde 1970)"
            ),
            ErroData::Formato => f.write_str("data e hora em formato inválido"),
        }
    }
}

impl std::error::Error for ErroData {}

/// Instante em UTC, com precisão de segundo. No JSON é o texto ISO 8601 terminado em `Z`,
/// com o ano de quatro dígitos: só valem instantes de 0000 a 9999.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DataHora {
    /// Segundos desde 1970-01-01T00:00:00Z (negativo antes disso).
    segundos: i64,
}

impl DataHora {
    /// Instante a partir dos segundos desde 1970-01-01T00:00:00Z.
    pub const fn de_segundos(segundos: i64) -> Self {
        DataHora { segundos }
    }

    /// Segundos desde 1970-01-01T00:00:00Z.
    pub const fn segundos(self) -> i64 {
        self.segundos
    }

    /// Instante do relógio do sistema, truncado no segundo e **limitado** ao intervalo
    /// 0000 a 9999 que o formato escreve (um relógio errado não pode impedir de gravar).
    pub fn de_system_time(t: SystemTime) -> Self {
        let segundos = match t.duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
            Err(e) => {
                // Antes de 1970: arredonda para baixo (−0,5 s vira −1 s).
                let d = e.duration();
                let s = i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
                if d.subsec_nanos() > 0 { -s - 1 } else { -s }
            }
        };
        DataHora {
            segundos: segundos.clamp(MINIMO, MAXIMO),
        }
    }

    /// O mesmo instante como `SystemTime`; `None` se o sistema não representar (o relógio do
    /// Windows começa em 1601, por exemplo). Nunca entra em pânico.
    pub fn para_system_time(self) -> Option<SystemTime> {
        let d = Duration::from_secs(self.segundos.unsigned_abs());
        if self.segundos >= 0 {
            UNIX_EPOCH.checked_add(d)
        } else {
            UNIX_EPOCH.checked_sub(d)
        }
    }

    /// Texto ISO 8601 em UTC: `AAAA-MM-DDTHH:MM:SSZ`. Erro tipado fora de 0000 a 9999, para
    /// nunca gravar uma data que [`de_iso`](Self::de_iso) recusa.
    pub fn para_iso(self) -> Result<String, ErroData> {
        if !(MINIMO..=MAXIMO).contains(&self.segundos) {
            return Err(ErroData::ForaDoIntervalo {
                segundos: self.segundos,
            });
        }
        let dias = self.segundos.div_euclid(86_400);
        let resto = self.segundos.rem_euclid(86_400);
        let (ano, mes, dia) = civil_de_dias(dias);
        Ok(format!(
            "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
            resto / 3600,
            (resto / 60) % 60,
            resto % 60
        ))
    }

    /// Lê o texto ISO 8601 em UTC (`AAAA-MM-DDTHH:MM:SSZ`, com fração de segundo opcional,
    /// que é descartada). Recusa fuso diferente de `Z` e data impossível
    /// ([`ErroData::Formato`]) e ano fora de 0000 a 9999, com sinal ou com mais de quatro
    /// dígitos ([`ErroData::ForaDoIntervalo`]).
    pub fn de_iso(texto: &str) -> Result<Self, ErroData> {
        let b = texto.as_bytes();
        if let Some(segundos) = ano_fora_do_intervalo(b) {
            return Err(ErroData::ForaDoIntervalo { segundos });
        }
        Self::de_iso_dentro_do_intervalo(b).ok_or(ErroData::Formato)
    }

    fn de_iso_dentro_do_intervalo(b: &[u8]) -> Option<Self> {
        if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
            return None;
        }
        if b[13] != b':' || b[16] != b':' || *b.last()? != b'Z' {
            return None;
        }
        let ano = numero(&b[0..4])?;
        let mes = numero(&b[5..7])?;
        let dia = numero(&b[8..10])?;
        let hora = numero(&b[11..13])?;
        let minuto = numero(&b[14..16])?;
        let segundo = numero(&b[17..19])?;
        let fracao = &b[19..b.len() - 1];
        if !fracao.is_empty()
            && (fracao[0] != b'.' || fracao.len() < 2 || numero(&fracao[1..]).is_none())
        {
            return None;
        }
        if !(1..=12).contains(&mes) || dia < 1 || dia > dias_no_mes(ano, mes) {
            return None;
        }
        if hora > 23 || minuto > 59 || segundo > 59 {
            return None;
        }
        let dias = dias_de_civil(ano, mes, dia);
        Some(DataHora {
            segundos: dias * 86_400 + hora * 3600 + minuto * 60 + segundo,
        })
    }

    /// Tempo passado desde `anterior` (zero se `anterior` for depois).
    pub fn desde(self, anterior: DataHora) -> Duration {
        Duration::from_secs(
            u64::try_from(self.segundos.saturating_sub(anterior.segundos)).unwrap_or(0),
        )
    }

    /// Texto compacto para nome de arquivo: `AAAAMMDDTHHMMSSZ` (ou `s<segundos>` para um
    /// instante fora de 0000 a 9999, que não tem ano de quatro dígitos).
    pub(crate) fn para_nome_de_arquivo(self) -> String {
        match self.para_iso() {
            Ok(t) => t.replace(['-', ':'], ""),
            Err(_) => format!("s{}", self.segundos),
        }
    }
}

impl fmt::Display for DataHora {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.para_iso() {
            Ok(t) => f.write_str(&t),
            Err(e) => e.fmt(f),
        }
    }
}

impl Serialize for DataHora {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        s.serialize_str(&self.para_iso().map_err(S::Error::custom)?)
    }
}

impl<'de> Deserialize<'de> for DataHora {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let texto = String::deserialize(d)?;
        DataHora::de_iso(&texto)
            .map_err(|e| D::Error::custom(format!("data e hora inválida ({texto:?}): {e}")))
    }
}

/// Se o texto começa por um ano fora de 0000 a 9999 (negativo, ou com mais de quatro
/// dígitos, como `10000-01-01...`), um instante fora do intervalo que o represente; `None`
/// se o ano tem a forma normal (ou o texto é outra coisa).
fn ano_fora_do_intervalo(b: &[u8]) -> Option<i64> {
    let (negativo, resto) = match b.first()? {
        b'-' => (true, &b[1..]),
        _ => (false, b),
    };
    let digitos = resto.iter().take_while(|c| c.is_ascii_digit()).count();
    if resto.get(digitos) != Some(&b'-') || digitos == 0 {
        return None;
    }
    if negativo {
        Some(MINIMO - 1)
    } else if digitos > 4 {
        Some(MAXIMO + 1)
    } else {
        None
    }
}

/// Número decimal só de dígitos ASCII.
fn numero(b: &[u8]) -> Option<i64> {
    if b.is_empty() || b.len() > 18 || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(b.iter().fold(0, |n, d| n * 10 + i64::from(d - b'0')))
}

fn bissexto(ano: i64) -> bool {
    (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0
}

fn dias_no_mes(ano: i64, mes: i64) -> i64 {
    match mes {
        2 if bissexto(ano) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Dias desde 1970-01-01 da data do calendário gregoriano (proléptico).
fn dias_de_civil(ano: i64, mes: i64, dia: i64) -> i64 {
    let a = if mes <= 2 { ano - 1 } else { ano };
    let era = a.div_euclid(400);
    let ano_da_era = a - era * 400;
    let m = if mes > 2 { mes - 3 } else { mes + 9 };
    let dia_do_ano = (153 * m + 2) / 5 + dia - 1;
    let dia_da_era = ano_da_era * 365 + ano_da_era / 4 - ano_da_era / 100 + dia_do_ano;
    era * 146_097 + dia_da_era - 719_468
}

/// Data do calendário (ano, mês, dia) de dias desde 1970-01-01.
fn civil_de_dias(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let dia_da_era = z - era * 146_097;
    let ano_da_era =
        (dia_da_era - dia_da_era / 1460 + dia_da_era / 36_524 - dia_da_era / 146_096) / 365;
    let dia_do_ano = dia_da_era - (365 * ano_da_era + ano_da_era / 4 - ano_da_era / 100);
    let m = (5 * dia_do_ano + 2) / 153;
    let dia = dia_do_ano - (153 * m + 2) / 5 + 1;
    let mes = if m < 10 { m + 3 } else { m - 9 };
    let ano = ano_da_era + era * 400 + i64::from(mes <= 2);
    (ano, mes, dia)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Valores conferidos com `calendar.timegm` do Python.
    const CASOS: &[(&str, i64)] = &[
        ("1970-01-01T00:00:00Z", 0),
        ("2000-02-29T23:59:59Z", 951_868_799),
        ("2026-12-04T13:45:10Z", 1_796_391_910),
        ("1999-12-31T23:59:59Z", 946_684_799),
        ("2100-03-01T00:00:00Z", 4_107_542_400),
        ("1969-12-31T23:59:59Z", -1),
    ];

    #[test]
    fn converte_nos_dois_sentidos() {
        for &(texto, segundos) in CASOS {
            assert_eq!(DataHora::de_iso(texto), Ok(DataHora::de_segundos(segundos)));
            assert_eq!(
                DataHora::de_segundos(segundos).para_iso().as_deref(),
                Ok(texto)
            );
        }
    }

    #[test]
    fn todo_dia_de_quatro_seculos_volta_igual() {
        // 1900 a 2300: cobre anos bissextos, 1900 e 2100 (não bissextos) e 2000 (bissexto).
        let inicio = dias_de_civil(1900, 1, 1);
        let fim = dias_de_civil(2300, 1, 1);
        let mut anterior = civil_de_dias(inicio - 1);
        for dias in inicio..fim {
            let (a, m, d) = civil_de_dias(dias);
            assert_eq!(dias_de_civil(a, m, d), dias);
            assert!(d >= 1 && d <= dias_no_mes(a, m));
            // Dia seguinte ao anterior.
            let esperado = if anterior.2 < dias_no_mes(anterior.0, anterior.1) {
                (anterior.0, anterior.1, anterior.2 + 1)
            } else if anterior.1 < 12 {
                (anterior.0, anterior.1 + 1, 1)
            } else {
                (anterior.0 + 1, 1, 1)
            };
            assert_eq!((a, m, d), esperado);
            anterior = (a, m, d);
        }
    }

    #[test]
    fn fracao_de_segundo_e_descartada() {
        assert_eq!(
            DataHora::de_iso("2026-12-04T13:45:10.987Z"),
            DataHora::de_iso("2026-12-04T13:45:10Z")
        );
    }

    #[test]
    fn texto_invalido_e_recusado() {
        for t in [
            "",
            "2026-12-04",
            "2026-12-04T13:45:10",
            "2026-12-04T13:45:10+00:00",
            "2026-13-04T13:45:10Z",
            "2026-02-29T13:45:10Z",
            "2026-12-04T24:00:00Z",
            "2026-12-04T13:60:00Z",
            "2026-12-04 13:45:10Z",
            "2026-12-04T13:45:10.Z",
            "2026-12-04T13:45:1xZ",
            "+026-12-04T13:45:10Z",
        ] {
            assert_eq!(DataHora::de_iso(t), Err(ErroData::Formato), "{t}");
        }
        assert!(DataHora::de_iso("2024-02-29T00:00:00Z").is_ok());
    }

    #[test]
    fn fora_de_0000_a_9999_e_erro_tipado() {
        // O limite do formato, nos dois lados.
        assert_eq!(
            DataHora::de_segundos(MAXIMO).para_iso().as_deref(),
            Ok("9999-12-31T23:59:59Z")
        );
        assert_eq!(
            DataHora::de_segundos(MINIMO).para_iso().as_deref(),
            Ok("0000-01-01T00:00:00Z")
        );
        assert_eq!(
            DataHora::de_iso("9999-12-31T23:59:59Z"),
            Ok(DataHora::de_segundos(MAXIMO))
        );
        for fora in [MAXIMO + 1, MINIMO - 1, i64::MAX, i64::MIN] {
            let d = DataHora::de_segundos(fora);
            assert_eq!(
                d.para_iso(),
                Err(ErroData::ForaDoIntervalo { segundos: fora })
            );
            assert!(serde_json::to_string(&d).is_err(), "{fora}");
            assert!(!d.to_string().is_empty());
            assert!(!d.para_nome_de_arquivo().is_empty());
            // Nunca entra em pânico, em nenhuma plataforma.
            let _ = d.para_system_time();
        }
        for texto in [
            "10000-01-01T00:00:00Z",
            "123456-01-01T00:00:00Z",
            "-0001-12-31T23:59:59Z",
        ] {
            assert!(
                matches!(
                    DataHora::de_iso(texto),
                    Err(ErroData::ForaDoIntervalo { .. })
                ),
                "{texto}"
            );
        }
        // O relógio errado é limitado, não vira data ilegível.
        let futuro = UNIX_EPOCH + Duration::from_secs(300_000_000_000);
        let d = DataHora::de_system_time(futuro);
        assert_eq!(d.segundos(), MAXIMO);
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<DataHora>(&json).unwrap(), d);
    }

    #[test]
    fn system_time_ida_e_volta() {
        let t = UNIX_EPOCH + Duration::from_millis(1_796_391_910_750);
        let d = DataHora::de_system_time(t);
        assert_eq!(d.segundos(), 1_796_391_910);
        assert_eq!(
            d.para_system_time(),
            Some(UNIX_EPOCH + Duration::from_secs(1_796_391_910))
        );
        let antes = UNIX_EPOCH - Duration::from_millis(500);
        assert_eq!(DataHora::de_system_time(antes).segundos(), -1);
    }

    #[test]
    fn json_e_texto_iso() {
        let d = DataHora::de_segundos(1_796_391_910);
        assert_eq!(
            serde_json::to_string(&d).unwrap(),
            "\"2026-12-04T13:45:10Z\""
        );
        let lido: DataHora = serde_json::from_str("\"2026-12-04T13:45:10Z\"").unwrap();
        assert_eq!(lido, d);
        assert!(serde_json::from_str::<DataHora>("\"ontem\"").is_err());
        assert_eq!(d.para_nome_de_arquivo(), "20261204T134510Z");
    }
}
