//! Escrita do formato STEP (ISO 10303-21) que o IFC usa: texto, números, identificadores globais
//! (GUID do IFC) e a lista de entidades numeradas.
//!
//! Tudo aqui é determinístico: nada vem do relógio nem do ambiente.

use std::cell::Cell;
use std::fmt;

use sha2::{Digest, Sha256};

/// Maior tamanho (em caracteres) de um `IfcLabel`.
pub const TAMANHO_MAXIMO_DO_ROTULO: usize = 255;

/// Maior valor absoluto de um número escrito. Acima disso o número é recusado e a exportação
/// falha (`ErroIfc::NumeroInvalido`): é a última defesa. Antes dela, cada objeto confere as medidas
/// dele contra `LIMITE_DE_MEDIDA_MM` e sai de fora com um aviso (`IF011`), então com os limites do
/// modelo e deste pacote nenhuma conta passa de 10¹⁸.
pub const NUMERO_MAXIMO: f64 = 1e30;

/// Referência a uma entidade já escrita (`#12`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ref(u32);

impl Ref {
    /// O número da entidade.
    pub const fn numero(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Lista de entidades da seção `DATA`, numeradas na ordem em que são criadas.
#[derive(Default)]
pub struct Escritor {
    linhas: Vec<String>,
    /// Primeiro número recusado (não finito ou fora de [`NUMERO_MAXIMO`]), se algum.
    numero_recusado: Cell<Option<f64>>,
}

impl Escritor {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Acrescenta uma entidade (`IFCWALL(...)`, sem o `#n=` nem o `;`) e devolve a referência.
    pub fn nova(&mut self, corpo: impl AsRef<str>) -> Ref {
        self.linhas.push(corpo.as_ref().to_owned());
        Ref(u32::try_from(self.linhas.len()).expect("menos de 4 bilhões de entidades"))
    }

    /// Quantas entidades já foram escritas.
    pub fn quantidade(&self) -> usize {
        self.linhas.len()
    }

    /// O primeiro número recusado ao escrever, se algum. A exportação inteira falha com ele.
    pub fn numero_recusado(&self) -> Option<f64> {
        self.numero_recusado.get()
    }

    /// Um número real em milímetros (ou m², m³): 4 casas decimais, sem expoente, sempre com o
    /// ponto (`1500.`, `12.5`). Não finito ou grande demais é registrado e sai `0.`.
    pub fn real(&self, v: f64) -> String {
        self.real_com(v, 4)
    }

    /// Um componente de direção (vetor unitário) ou uma quantidade em m² e m³: 9 casas
    /// decimais.
    pub fn direcao(&self, v: f64) -> String {
        self.real_com(v, 9)
    }

    fn real_com(&self, v: f64, casas: usize) -> String {
        if !v.is_finite() || v.abs() > NUMERO_MAXIMO {
            if self.numero_recusado.get().is_none() {
                self.numero_recusado.set(Some(v));
            }
            return "0.".to_owned();
        }
        formatar_real(v, casas)
    }

    /// O arquivo completo: cabeçalho, as entidades e o fim. ASCII puro, fim de linha LF.
    pub fn arquivo(&self, cabecalho: &Cabecalho) -> String {
        let mut s =
            String::with_capacity(self.linhas.iter().map(|l| l.len() + 8).sum::<usize>() + 512);
        s.push_str("ISO-10303-21;\nHEADER;\n");
        s.push_str(&format!(
            "FILE_DESCRIPTION(({}),'2;1');\n",
            texto(&cabecalho.descricao)
        ));
        s.push_str(&format!(
            "FILE_NAME({},{},({}),({}),{},{},'');\n",
            texto(&cabecalho.nome_do_arquivo),
            texto(&cabecalho.data_iso),
            texto(&cabecalho.autor),
            texto(&cabecalho.organizacao),
            texto(&cabecalho.preprocessador),
            texto(&cabecalho.sistema),
        ));
        s.push_str("FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n");
        for (i, linha) in self.linhas.iter().enumerate() {
            s.push('#');
            s.push_str(&(i + 1).to_string());
            s.push('=');
            s.push_str(linha);
            s.push_str(";\n");
        }
        s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        s
    }
}

/// Os textos do cabeçalho do arquivo.
pub struct Cabecalho {
    pub descricao: String,
    pub nome_do_arquivo: String,
    pub data_iso: String,
    pub autor: String,
    pub organizacao: String,
    pub preprocessador: String,
    pub sistema: String,
}

/// Real do STEP com `casas` casas decimais: tira os zeros do fim e deixa o ponto (`2.`),
/// nunca `-0.`.
pub fn formatar_real(v: f64, casas: usize) -> String {
    let mut s = format!("{v:.casas$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
    } else {
        s.push('.');
    }
    if s == "-0." {
        s = "0.".to_owned();
    }
    s
}

/// Texto do STEP entre apóstrofos. Apóstrofo e contra-barra são dobrados; o que não é ASCII
/// imprimível vira escape para o arquivo ser ASCII puro: `\X2\` + UTF-16 em hexadecimal + `\X0\`
/// para o plano básico (acentos), e `\X4\` + 8 dígitos + `\X0\` acima de U+FFFF (emoji).
/// Caractere de controle (inclusive NUL, que cortaria o texto no leitor) vira espaço.
pub fn texto(s: &str) -> String {
    let mut saida = String::with_capacity(s.len() + 2);
    saida.push('\'');
    let mut pendente: Vec<u16> = Vec::new();
    let descarregar = |saida: &mut String, pendente: &mut Vec<u16>| {
        if pendente.is_empty() {
            return;
        }
        saida.push_str("\\X2\\");
        for unidade in pendente.drain(..) {
            saida.push_str(&format!("{unidade:04X}"));
        }
        saida.push_str("\\X0\\");
    };
    for c in s.chars() {
        match c {
            '\'' => {
                descarregar(&mut saida, &mut pendente);
                saida.push_str("''");
            }
            '\\' => {
                descarregar(&mut saida, &mut pendente);
                saida.push_str("\\\\");
            }
            ' '..='~' => {
                descarregar(&mut saida, &mut pendente);
                saida.push(c);
            }
            c if c.is_control() => {
                descarregar(&mut saida, &mut pendente);
                saida.push(' ');
            }
            c if u32::from(c) > 0xFFFF => {
                descarregar(&mut saida, &mut pendente);
                saida.push_str(&format!("\\X4\\{:08X}\\X0\\", u32::from(c)));
            }
            c => {
                let mut buf = [0u16; 2];
                pendente.extend_from_slice(c.encode_utf16(&mut buf));
            }
        }
    }
    descarregar(&mut saida, &mut pendente);
    saida.push('\'');
    saida
}

/// Texto de um `IfcLabel`: o mesmo que [`texto`], cortado em [`TAMANHO_MAXIMO_DO_ROTULO`]
/// caracteres.
pub fn rotulo(s: &str) -> String {
    let cortado: String = s.chars().take(TAMANHO_MAXIMO_DO_ROTULO).collect();
    texto(&cortado)
}

const ALFABETO_GUID: &[u8; 64] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// O GUID do IFC (22 caracteres) de 128 bits: o número, com dois zeros na frente, em grupos de
/// 6 bits. O UUID de um objeto do projeto vira o GlobalId dele sem perda ([`bytes_do_guid`]
/// desfaz).
pub fn guid_ifc(bytes: [u8; 16]) -> String {
    let n = u128::from_be_bytes(bytes);
    let mut s = String::with_capacity(22);
    s.push(ALFABETO_GUID[(n >> 126) as usize] as char);
    for i in 0..21 {
        let deslocamento = 120 - 6 * i;
        s.push(ALFABETO_GUID[((n >> deslocamento) & 63) as usize] as char);
    }
    s
}

/// Desfaz [`guid_ifc`]. `None` se o texto não tem 22 caracteres do alfabeto ou se o primeiro
/// passa de `3`.
pub fn bytes_do_guid(guid: &str) -> Option<[u8; 16]> {
    if guid.len() != 22 {
        return None;
    }
    let mut n: u128 = 0;
    for (i, c) in guid.bytes().enumerate() {
        let v = ALFABETO_GUID.iter().position(|&a| a == c)? as u128;
        if i == 0 && v > 3 {
            return None;
        }
        n = (n << 6) | v;
    }
    Some(n.to_be_bytes())
}

/// Um GUID derivado: os 128 bits iniciais do SHA-256 de `base` e `sufixo`. Dá o GlobalId dos
/// objetos que não são um objeto do projeto (aberturas, relações, conjuntos de propriedades),
/// sempre o mesmo para a mesma base.
pub fn guid_derivado(base: [u8; 16], sufixo: &str) -> String {
    guid_ifc(guid_derivado_bytes(base, sufixo))
}

/// Os 128 bits de [`guid_derivado`].
pub fn guid_derivado_bytes(base: [u8; 16], sufixo: &str) -> [u8; 16] {
    let mut h = Sha256::new();
    h.update(base);
    h.update(b"/");
    h.update(sufixo.as_bytes());
    let resumo = h.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&resumo[..16]);
    bytes
}

/// Os 128 bits que servem de base aos GUIDs derivados de algo que não é objeto do projeto
/// (o próprio projeto, o terreno, o edifício, o nível implícito).
pub fn base_de_texto(texto: &str) -> [u8; 16] {
    let resumo = Sha256::digest(texto.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&resumo[..16]);
    bytes
}

/// Dia civil (`ano-mês-dia`) de um instante Unix em UTC, e a hora (`hh:mm:ss`).
pub fn data_hora_iso(instante_unix: i64) -> (String, String) {
    let dias = instante_unix.div_euclid(86_400);
    let segundos = instante_unix.rem_euclid(86_400);
    // Algoritmo de Howard Hinnant (civil_from_days).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = if m <= 2 { y + 1 } else { y };
    (
        format!("{ano:04}-{m:02}-{d:02}"),
        format!(
            "{:02}:{:02}:{:02}",
            segundos / 3600,
            (segundos % 3600) / 60,
            segundos % 60
        ),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reais_sem_expoente_e_com_ponto() {
        assert_eq!(formatar_real(1500.0, 4), "1500.");
        assert_eq!(formatar_real(12.5, 4), "12.5");
        assert_eq!(formatar_real(0.0, 4), "0.");
        assert_eq!(formatar_real(-0.0, 4), "0.");
        assert_eq!(formatar_real(-0.00001, 4), "0.");
        assert_eq!(formatar_real(-2.25, 4), "-2.25");
        assert_eq!(formatar_real(1e9, 4), "1000000000.");
        assert_eq!(
            formatar_real(std::f64::consts::FRAC_1_SQRT_2, 9),
            "0.707106781"
        );
        assert_eq!(formatar_real(2.0 / 3.0, 4), "0.6667");
    }

    #[test]
    fn real_recusa_nao_finito_e_grande_demais() {
        let e = Escritor::novo();
        assert_eq!(e.real(1.0), "1.");
        assert!(e.numero_recusado().is_none());
        assert_eq!(e.real(f64::NAN), "0.");
        assert!(e.numero_recusado().is_some_and(f64::is_nan));
        let e = Escritor::novo();
        assert_eq!(e.real(2e30), "0.");
        assert_eq!(e.numero_recusado(), Some(2e30));
        let e = Escritor::novo();
        assert_eq!(e.real(f64::INFINITY), "0.");
        assert_eq!(e.numero_recusado(), Some(f64::INFINITY));
    }

    #[test]
    fn texto_escapa_apostrofo_contrabarra_e_nao_ascii() {
        assert_eq!(texto("Sala"), "'Sala'");
        assert_eq!(texto("d'água"), "'d''\\X2\\00E1\\X0\\gua'");
        assert_eq!(texto("a\\b"), "'a\\\\b'");
        // Vários caracteres seguidos viram um só bloco.
        assert_eq!(texto("ção"), "'\\X2\\00E700E3\\X0\\o'");
        // Fora do plano básico: \X4\ com 8 dígitos (a norma; o IfcOpenShell também escreve assim).
        assert_eq!(texto("😀"), "'\\X4\\0001F600\\X0\\'");
        assert_eq!(
            texto("aç😀ç"),
            "'a\\X2\\00E7\\X0\\\\X4\\0001F600\\X0\\\\X2\\00E7\\X0\\'"
        );
        // Controles (inclusive NUL, C1 e DEL) viram espaço.
        assert_eq!(texto("a\nb\0c\u{85}d\u{7f}e"), "'a b c d e'");
        assert_eq!(texto(""), "''");
        // O resultado é ASCII puro.
        assert!(texto("Cozinha — ção \u{0}\u{7f}").is_ascii());
    }

    #[test]
    fn rotulo_corta_em_255_caracteres() {
        let longo = "é".repeat(300);
        let r = rotulo(&longo);
        // 255 letras num único bloco.
        assert_eq!(r.matches("00E9").count(), 255);
    }

    #[test]
    fn guid_dos_extremos() {
        assert_eq!(guid_ifc([0; 16]), "0000000000000000000000");
        assert_eq!(guid_ifc([0xff; 16]), "3$$$$$$$$$$$$$$$$$$$$$");
        assert_eq!(guid_ifc(1u128.to_be_bytes()), "0000000000000000000001");
    }

    #[test]
    fn guid_vai_e_volta() {
        for semente in 0u128..200 {
            let n =
                semente.wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835) ^ (semente << 77);
            let bytes = n.to_be_bytes();
            let g = guid_ifc(bytes);
            assert_eq!(g.len(), 22);
            assert_eq!(bytes_do_guid(&g), Some(bytes));
        }
        assert_eq!(bytes_do_guid("4000000000000000000000"), None);
        assert_eq!(bytes_do_guid("000000000000000000000"), None);
        assert_eq!(bytes_do_guid("0000000000000000000 00"), None);
    }

    #[test]
    fn guid_derivado_e_estavel_e_depende_do_sufixo() {
        let base = [7u8; 16];
        assert_eq!(guid_derivado(base, "a"), guid_derivado(base, "a"));
        assert_ne!(guid_derivado(base, "a"), guid_derivado(base, "b"));
        assert_ne!(guid_derivado(base, "a"), guid_derivado([8u8; 16], "a"));
        assert_eq!(guid_derivado(base, "a").len(), 22);
    }

    #[test]
    fn data_hora_de_instantes_conhecidos() {
        assert_eq!(
            data_hora_iso(0),
            ("1970-01-01".to_owned(), "00:00:00".to_owned())
        );
        // 2026-12-05 01:33:06 UTC.
        assert_eq!(
            data_hora_iso(1_796_434_386),
            ("2026-12-05".to_owned(), "01:33:06".to_owned())
        );
        // 2024-02-29 23:59:59 (ano bissexto).
        assert_eq!(
            data_hora_iso(1_709_251_199),
            ("2024-02-29".to_owned(), "23:59:59".to_owned())
        );
        assert_eq!(
            data_hora_iso(-1),
            ("1969-12-31".to_owned(), "23:59:59".to_owned())
        );
    }

    #[test]
    fn arquivo_tem_cabecalho_e_entidades_numeradas() {
        let mut e = Escritor::novo();
        let a = e.nova("IFCCARTESIANPOINT((0.,0.,0.))");
        let b = e.nova(format!("IFCAXIS2PLACEMENT3D({a},$,$)"));
        assert_eq!((a.numero(), b.numero()), (1, 2));
        let cab = Cabecalho {
            descricao: "d".into(),
            nome_do_arquivo: "a.ifc".into(),
            data_iso: "2026-12-05T01:33:06".into(),
            autor: "Autor".into(),
            organizacao: "Org".into(),
            preprocessador: "P".into(),
            sistema: "S".into(),
        };
        let t = e.arquivo(&cab);
        assert!(t.starts_with("ISO-10303-21;\nHEADER;\n"));
        assert!(t.contains("FILE_SCHEMA(('IFC4'));"));
        assert!(t.contains("#1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n"));
        assert!(t.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
        assert!(t.is_ascii());
    }
}
