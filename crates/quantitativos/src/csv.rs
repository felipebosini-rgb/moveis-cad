//! Escrita dos quadros em CSV, conforme o perfil.
//!
//! # Formato
//!
//! - **Cabeçalho**: o título de cada coluna do perfil, na ordem do perfil.
//! - **Números**: já arredondados em inteiros (unidades de 10^-casas, ver [`crate::tabela`]) e
//!   escritos a partir do inteiro, com as casas do perfil e o separador decimal do perfil.
//!   Nunca passam por `format!("{:.2}")` de `f64`.
//! - **Fim de linha**: sempre CRLF ([`FIM_DE_LINHA`]), inclusive depois da última linha, como
//!   a lista de corte da fabricação. O perfil não escolhe o fim de linha.
//! - **Escape**: campo com separador, aspas, CR ou LF vai entre aspas, com as aspas duplicadas.
//! - **Proteção de fórmula** (`proteger_formulas`): texto que começa com `=`, `+`, `-`, `@`,
//!   tabulação ou CR ganha um `'` na frente (`=SOMA(A1)` vira `'=SOMA(A1)`) antes do escape.
//!   Vale para texto (inclusive o cabeçalho), nunca para número: `-1,50` continua número.
//! - **Codificação**: UTF-8, com BOM (`EF BB BF`) ou sem, conforme o perfil.

use crate::calculo::CASAS_MAXIMAS_DE_SAIDA;
use crate::perfil::{Codificacao, ConfigArquivo, SeparadorDecimal};
use crate::tabela::{Celula, Tabela};

/// Fim de linha dos arquivos CSV.
pub const FIM_DE_LINHA: &str = "\r\n";

const BOM_UTF8: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Escreve um número guardado em unidades de 10^-`casas` com `casas` casas decimais exatas,
/// a partir do inteiro: `formatar_unidades(-1205, 3, ',')` é `"-1,205"`; com `casas = 0` não
/// há separador. Zero nunca leva sinal. `casas` acima de [`CASAS_MAXIMAS_DE_SAIDA`] (15) é
/// limitado a ele, sem pânico (o perfil validado nunca passa de 4).
pub fn formatar_unidades(unidades: i64, casas: u8, separador: char) -> String {
    let casas = casas.min(CASAS_MAXIMAS_DE_SAIDA);
    let sinal = if unidades < 0 { "-" } else { "" };
    let absoluto = unidades.unsigned_abs();
    if casas == 0 {
        return format!("{sinal}{absoluto}");
    }
    let escala = 10u64.pow(u32::from(casas));
    let inteira = absoluto / escala;
    let fracao = absoluto % escala;
    format!(
        "{sinal}{inteira}{separador}{fracao:0largura$}",
        largura = usize::from(casas)
    )
}

/// Põe um `'` na frente do texto que o Excel e similares tratariam como fórmula.
pub fn proteger_formula(texto: &str) -> String {
    if texto.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{texto}")
    } else {
        texto.to_owned()
    }
}

/// Campo CSV com o escape do separador, aspas e quebras de linha.
pub fn escapar_campo(campo: &str, separador: char) -> String {
    if campo.contains([separador, '"', '\n', '\r']) {
        format!("\"{}\"", campo.replace('"', "\"\""))
    } else {
        campo.to_owned()
    }
}

fn texto_da_celula(celula: &Celula, separador: char, decimal: char, proteger: bool) -> String {
    match celula {
        Celula::Vazia => String::new(),
        Celula::Texto(t) => {
            if proteger {
                escapar_campo(&proteger_formula(t), separador)
            } else {
                escapar_campo(t, separador)
            }
        }
        // Número: dígitos, sinal e o separador decimal; só precisa de aspas se o decimal
        // for o próprio separador de colunas (o perfil validado recusa isso).
        Celula::Numero { unidades, casas } => {
            escapar_campo(&formatar_unidades(*unidades, *casas, decimal), separador)
        }
    }
}

/// Escreve a tabela em CSV: BOM (se o perfil pede), cabeçalho e linhas, tudo com CRLF.
pub fn escrever_csv(
    tabela: &Tabela,
    arquivo: &ConfigArquivo,
    decimal: SeparadorDecimal,
) -> Vec<u8> {
    let separador = arquivo.separador.caractere();
    let decimal = decimal.caractere();
    let proteger = arquivo.proteger_formulas;
    let mut texto = String::new();
    let mut linha = |campos: Vec<String>| {
        texto.push_str(&campos.join(&separador.to_string()));
        texto.push_str(FIM_DE_LINHA);
    };
    linha(
        tabela
            .titulos
            .iter()
            .map(|t| texto_da_celula(&Celula::Texto(t.clone()), separador, decimal, proteger))
            .collect(),
    );
    for l in &tabela.linhas {
        linha(
            l.celulas
                .iter()
                .map(|c| texto_da_celula(c, separador, decimal, proteger))
                .collect(),
        );
    }
    let mut bytes = Vec::with_capacity(texto.len() + 3);
    if arquivo.codificacao == Codificacao::Utf8ComBom {
        bytes.extend_from_slice(&BOM_UTF8);
    }
    bytes.extend_from_slice(texto.as_bytes());
    bytes
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::calculo::{LinhaArea, calcular};
    use crate::perfil::{Campo, SeparadorColunas};
    use crate::tabela::tabela_do_quadro;
    use crate::testes_comuns::perfil_exato;
    use crate::{ErroExportacao, Quadro, exportar};
    use modelo::Projeto;

    fn como_texto(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).expect("utf-8")
    }

    fn area(comodo: &str, area_m2: f64) -> LinhaArea {
        LinhaArea {
            nivel_posicao: 0,
            nivel: "Térreo".to_owned(),
            comodo: comodo.to_owned(),
            ambiente: String::new(),
            area_m2,
            perimetro_m: 4.0,
            pe_direito_m: 2.7,
        }
    }

    /// Tabela de áreas com os cômodos de nome dado, escrita com o perfil dado.
    fn csv_de_areas(nomes: &[&str], perfil: &crate::PerfilQuantitativos) -> Vec<u8> {
        let mut q = calcular(&Projeto::novo("x"), perfil);
        for n in nomes {
            q.areas.push(area(n, 12.0));
        }
        let t = tabela_do_quadro(&q, perfil, Quadro::Areas);
        escrever_csv(&t, &perfil.arquivo, perfil.numeros.separador_decimal)
    }

    #[test]
    fn numeros_formatados_a_partir_do_inteiro() {
        assert_eq!(formatar_unidades(0, 2, ','), "0,00");
        assert_eq!(formatar_unidades(5, 2, ','), "0,05");
        assert_eq!(formatar_unidades(123, 2, '.'), "1.23");
        assert_eq!(formatar_unidades(100, 2, ','), "1,00");
        assert_eq!(formatar_unidades(-5, 2, ','), "-0,05");
        assert_eq!(formatar_unidades(-1205, 3, ','), "-1,205");
        assert_eq!(formatar_unidades(7, 0, ','), "7");
        assert_eq!(formatar_unidades(-7, 0, ','), "-7");
        assert_eq!(formatar_unidades(1, 4, ','), "0,0001");
        assert_eq!(formatar_unidades(123_456_789, 4, '.'), "12345.6789");
        // Extremos não entram em pânico.
        assert_eq!(formatar_unidades(i64::MIN, 0, ','), "-9223372036854775808");
        assert_eq!(formatar_unidades(i64::MAX, 4, ','), "922337203685477,5807");
    }

    #[test]
    fn escape_de_aspas_separador_e_quebra_de_linha() {
        assert_eq!(escapar_campo("simples", ';'), "simples");
        assert_eq!(escapar_campo("a;b", ';'), "\"a;b\"");
        assert_eq!(escapar_campo("a,b", ';'), "a,b");
        assert_eq!(escapar_campo("a,b", ','), "\"a,b\"");
        assert_eq!(
            escapar_campo("ele disse \"oi\"", ';'),
            "\"ele disse \"\"oi\"\"\""
        );
        assert_eq!(escapar_campo("linha1\nlinha2", ';'), "\"linha1\nlinha2\"");
        assert_eq!(escapar_campo("a\rb", ';'), "\"a\rb\"");
        assert_eq!(escapar_campo("a\tb", '\t'), "\"a\tb\"");
        assert_eq!(escapar_campo("", ';'), "");
    }

    #[test]
    fn protecao_de_formula() {
        assert_eq!(proteger_formula("=SOMA(A1:A3)"), "'=SOMA(A1:A3)");
        for inicio in ["+1", "-1", "@x", "\tx", "\rx"] {
            assert_eq!(proteger_formula(inicio), format!("'{inicio}"));
        }
        for livre in ["Sala", "1=1", "a-b", "'=x", ""] {
            assert_eq!(proteger_formula(livre), livre);
        }
    }

    #[test]
    fn celula_de_texto_com_formula_sai_protegida_e_numero_negativo_nao() {
        let perfil = perfil_exato();
        let bytes = csv_de_areas(&["=SOMA(A1:A3)", "-Sala", "Normal"], &perfil);
        let t = como_texto(&bytes);
        assert!(t.contains(";'=SOMA(A1:A3);"), "{t}");
        assert!(t.contains(";'-Sala;"), "{t}");
        assert!(t.contains(";Normal;"), "{t}");
        // Protegido e com separador: a aspa envolve o `'`.
        let bytes = csv_de_areas(&["=A;B"], &perfil);
        assert!(como_texto(&bytes).contains(";\"'=A;B\";"));
        // Sem a proteção, o texto sai como veio.
        let mut aberto = perfil_exato();
        aberto.arquivo.proteger_formulas = false;
        let t = como_texto(&csv_de_areas(&["=SOMA(A1:A3)"], &aberto));
        assert!(t.contains(";=SOMA(A1:A3);") && !t.contains('\''), "{t}");
        // Número negativo (total de área negativa) nunca ganha `'`.
        let mut q = calcular(&Projeto::novo("x"), &perfil);
        q.areas.push(area("A", -3.5));
        let t = tabela_do_quadro(&q, &perfil, Quadro::Areas);
        let texto = como_texto(&escrever_csv(
            &t,
            &perfil.arquivo,
            perfil.numeros.separador_decimal,
        ));
        assert!(
            texto.contains(";-3,50;") && !texto.contains("'-3"),
            "{texto}"
        );
    }

    #[test]
    fn titulo_com_formula_tambem_e_protegido() {
        let mut perfil = perfil_exato();
        perfil.quadros.areas.colunas[1].titulo = "=Cômodo".to_owned();
        let t = como_texto(&csv_de_areas(&[], &perfil));
        assert!(t.starts_with("\u{feff}Nível;'=Cômodo;"), "{t}");
    }

    #[test]
    fn bom_so_com_utf8_com_bom() {
        let mut perfil = perfil_exato();
        let com = csv_de_areas(&["A"], &perfil);
        assert_eq!(&com[..3], &[0xEF, 0xBB, 0xBF]);
        perfil.arquivo.codificacao = Codificacao::Utf8;
        let sem = csv_de_areas(&["A"], &perfil);
        assert!(sem.starts_with("Nív".as_bytes()));
        assert_eq!(com[3..], sem[..]);
    }

    #[test]
    fn fim_de_linha_crlf_inclusive_na_ultima_linha() {
        let perfil = perfil_exato();
        let t = como_texto(&csv_de_areas(&["A", "B"], &perfil));
        assert!(t.ends_with("\r\n"));
        // Cabeçalho, 2 linhas, subtotal e total.
        assert_eq!(t.matches("\r\n").count(), 5);
        assert_eq!(t.matches('\n').count(), 5);
        assert!(!t.contains("\n\n"));
    }

    #[test]
    fn titulos_e_ordem_das_colunas_sao_do_perfil() {
        let mut perfil = perfil_exato();
        let colunas = &mut perfil.quadros.areas.colunas;
        colunas.retain(|c| matches!(c.campo, Campo::Comodo | Campo::Area));
        colunas[0].titulo = "Ambiente da obra".to_owned();
        colunas[1].titulo = "m2".to_owned();
        perfil.arquivo.codificacao = Codificacao::Utf8;
        perfil.arquivo.linhas_de_total = false;
        let t = como_texto(&csv_de_areas(&["Sala"], &perfil));
        assert_eq!(t, "Ambiente da obra;m2\r\nSala;12,00\r\n");
    }

    #[test]
    fn separadores_de_coluna_e_decimal_do_perfil() {
        let mut perfil = perfil_exato();
        perfil.arquivo.codificacao = Codificacao::Utf8;
        perfil.arquivo.linhas_de_total = false;
        perfil.arquivo.separador = SeparadorColunas::Virgula;
        perfil.numeros.separador_decimal = SeparadorDecimal::Ponto;
        assert_eq!(perfil.validar(), vec![]);
        let t = como_texto(&csv_de_areas(&["Sala, grande"], &perfil));
        // Texto com vírgula entre aspas; número com ponto.
        assert_eq!(
            t.lines().nth(1).unwrap(),
            "Térreo,\"Sala, grande\",,12.00,4.00,2.70"
        );
        perfil.arquivo.separador = SeparadorColunas::Tabulacao;
        let t = como_texto(&csv_de_areas(&["Sala"], &perfil));
        assert_eq!(
            t.lines().nth(1).unwrap(),
            "Térreo\tSala\t\t12.00\t4.00\t2.70"
        );
    }

    #[test]
    fn ponto_decimal_com_separador_virgula_e_recusado_na_validacao() {
        let mut perfil = perfil_exato();
        perfil.arquivo.separador = SeparadorColunas::Virgula;
        perfil.numeros.separador_decimal = SeparadorDecimal::Virgula;
        let erros = perfil.validar();
        assert!(
            erros.iter().any(|e| e.campo == "numeros.separador_decimal"),
            "{erros:?}"
        );
        // E a exportação recusa, sem saída parcial.
        let r = exportar(&Projeto::novo("x"), &perfil);
        assert!(matches!(r, Err(ErroExportacao::PerfilInvalido(_))), "{r:?}");
    }

    #[test]
    fn casas_fora_do_limite_nao_entram_em_panico() {
        // Antes: `10u64.pow(20)` estourava em `formatar_unidades(1, 20, ',')`.
        for casas in [0u8, 4, 15, 16, 19, 20, 64, 255] {
            for unidades in [0i64, 1, -1, 1205, i64::MAX, i64::MIN] {
                let t = formatar_unidades(unidades, casas, ',');
                assert!(!t.is_empty());
            }
            let _ = crate::arredondar_unidades(1.5, casas);
            let _ = crate::arredondar_unidades(f64::MAX, casas);
        }
        assert_eq!(formatar_unidades(1, 20, ','), "0,000000000000001");
        assert_eq!(formatar_unidades(-1205, 3, ','), "-1,205");
        // Pelo caminho público completo, com um perfil que não foi validado.
        let mut perfil = perfil_exato();
        perfil.numeros.casas_area = 200;
        perfil.numeros.casas_comprimento = 255;
        perfil.numeros.casas_volume = 20;
        let q = calcular(&Projeto::novo("x"), &perfil);
        let tabelas = crate::tabelas(&q, &perfil);
        for t in &tabelas {
            let _ = escrever_csv(t, &perfil.arquivo, perfil.numeros.separador_decimal);
        }
    }
}
