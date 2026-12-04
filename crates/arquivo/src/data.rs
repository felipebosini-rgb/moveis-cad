//! Data e hora em UTC, gravadas no formato ISO 8601 (`2026-12-04T13:45:10Z`).
//!
//! A conversão entre segundos desde 1970 e data do calendário é escrita à mão (algoritmo
//! `days_from_civil`/`civil_from_days` de Howard Hinnant), sem dependência.

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Instante em UTC, com precisão de segundo. No JSON é o texto ISO 8601 terminado em `Z`.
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

    /// Instante do relógio do sistema, truncado no segundo.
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
        DataHora { segundos }
    }

    /// O mesmo instante como `SystemTime`.
    pub fn para_system_time(self) -> SystemTime {
        let d = Duration::from_secs(self.segundos.unsigned_abs());
        if self.segundos >= 0 {
            UNIX_EPOCH + d
        } else {
            UNIX_EPOCH - d
        }
    }

    /// Texto ISO 8601 em UTC: `AAAA-MM-DDTHH:MM:SSZ`.
    pub fn para_iso(self) -> String {
        let dias = self.segundos.div_euclid(86_400);
        let resto = self.segundos.rem_euclid(86_400);
        let (ano, mes, dia) = civil_de_dias(dias);
        format!(
            "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
            resto / 3600,
            (resto / 60) % 60,
            resto % 60
        )
    }

    /// Lê o texto ISO 8601 em UTC (`AAAA-MM-DDTHH:MM:SSZ`, com fração de segundo opcional,
    /// que é descartada). Recusa fuso diferente de `Z` e data impossível.
    pub fn de_iso(texto: &str) -> Option<Self> {
        let b = texto.as_bytes();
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

    /// Texto compacto para nome de arquivo: `AAAAMMDDTHHMMSSZ`.
    pub(crate) fn para_nome_de_arquivo(self) -> String {
        self.para_iso().replace(['-', ':'], "")
    }
}

impl fmt::Display for DataHora {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.para_iso())
    }
}

impl Serialize for DataHora {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.para_iso())
    }
}

impl<'de> Deserialize<'de> for DataHora {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let texto = String::deserialize(d)?;
        DataHora::de_iso(&texto)
            .ok_or_else(|| D::Error::custom(format!("data e hora inválida: {texto:?}")))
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
            assert_eq!(DataHora::de_segundos(segundos).para_iso(), texto);
            assert_eq!(
                DataHora::de_iso(texto),
                Some(DataHora::de_segundos(segundos))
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
            assert_eq!(DataHora::de_iso(t), None, "{t}");
        }
        assert!(DataHora::de_iso("2024-02-29T00:00:00Z").is_some());
    }

    #[test]
    fn system_time_ida_e_volta() {
        let t = UNIX_EPOCH + Duration::from_millis(1_796_391_910_750);
        let d = DataHora::de_system_time(t);
        assert_eq!(d.segundos(), 1_796_391_910);
        assert_eq!(
            d.para_system_time(),
            UNIX_EPOCH + Duration::from_secs(1_796_391_910)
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
