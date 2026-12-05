//! Validação dos grupos crus (`código`/`valor`) que o documento guarda sem interpretar: as
//! entidades guardadas, os grupos da janela e da folha e as variáveis de estilo de cota. Eles
//! vão para o arquivo como estão; sem esta conferência, um documento vindo do JSON ou da API
//! podia injetar estrutura (código 0, handle, dono) ou gravar um valor que o AutoCAD recusa
//! (texto num grupo numérico, quebra de linha).

/// Tipos de entidade guardada: lidos e regravados como vieram ([`Forma2D::Guardada`]).
///
/// [`Forma2D::Guardada`]: crate::documento::Forma2D::Guardada
pub(super) const TIPOS_GUARDADOS: [&str; 6] =
    ["ELLIPSE", "SPLINE", "3DFACE", "RAY", "XLINE", "TRACE"];

/// Por que um grupo cru não pode ser gravado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MotivoGrupo {
    /// Código que é estrutura do arquivo (início de entidade, handle, dono, reator, dados
    /// estendidos): o gravador é quem escreve esses.
    Estrutural,
    /// O valor tem quebra de linha.
    QuebraDeLinha,
    /// O código é de número real e o valor não é.
    NaoReal,
    /// O código é de inteiro e o valor não é.
    NaoInteiro,
}

#[derive(PartialEq)]
enum Tipo {
    Texto,
    Real,
    Inteiro,
}

/// Os booleanos (290 a 299) não são conferidos: a especificação de comportamento (caso A2) manda
/// o que não é número ficar como veio.
fn tipo_do_codigo(codigo: i32) -> Tipo {
    match codigo {
        10..=59 | 110..=149 | 210..=239 | 460..=469 => Tipo::Real,
        60..=99 | 160..=179 | 270..=289 | 370..=389 | 400..=409 | 420..=429 | 440..=459 => {
            Tipo::Inteiro
        }
        _ => Tipo::Texto,
    }
}

/// O código pede um número inteiro (a leitura aceita `8.0` e guarda `8`: ver
/// [`normalizar_valor`]).
pub(super) fn codigo_inteiro(codigo: i32) -> bool {
    tipo_do_codigo(codigo) == Tipo::Inteiro
}

fn estrutural(codigo: i32) -> bool {
    matches!(codigo, 0 | 5 | 102 | 105 | 480 | 481)
        || (330..=369).contains(&codigo)
        || (390..=399).contains(&codigo)
        || !(0..1000).contains(&codigo)
}

/// O grupo pode ser gravado como está? `Ok` se sim. Código de estrutura (0, 5, 102, 105,
/// 330 a 369, 390 a 399, 480, 481 e dados estendidos), quebra de linha no valor, e valor que
/// não bate com o tipo do código (real de 10 a 59, 110 a 149, 210 a 239 e 460 a 469; inteiro
/// de 60 a 99, 160 a 179, 270 a 289, 370 a 389, 400 a 409, 420 a 429 e 440 a 459) são recusados.
pub(super) fn grupo_valido(codigo: i32, valor: &str) -> Result<(), MotivoGrupo> {
    if estrutural(codigo) {
        return Err(MotivoGrupo::Estrutural);
    }
    texto_valido(codigo, valor)
}

/// O mesmo para variável de estilo de cota: o valor das setas (341 a 344) é o nome do bloco.
pub(super) fn variavel_de_cota_valida(codigo: i32, valor: &str) -> Result<(), MotivoGrupo> {
    if crate::documento::codigo_de_seta(codigo) {
        if valor.contains(['\r', '\n']) {
            return Err(MotivoGrupo::QuebraDeLinha);
        }
        return Ok(());
    }
    grupo_valido(codigo, valor)
}

/// O mesmo para um ajuste de cota (XDATA DSTYLE): texto (DIMPOST, DIMAPOST), nome de bloco de
/// seta e de estilo de texto só não podem ter quebra de linha; os demais são números, e o
/// gravador aceita real onde o DXF pede inteiro (arredonda).
pub(super) fn ajuste_de_cota_valido(codigo: i32, valor: &str) -> Result<(), MotivoGrupo> {
    if valor.contains(['\r', '\n']) {
        return Err(MotivoGrupo::QuebraDeLinha);
    }
    if codigo == 340
        || crate::documento::codigo_de_seta(codigo)
        || crate::documento::tipo_xdata_de_cota(codigo) == 1000
    {
        return Ok(());
    }
    let erro = if crate::documento::tipo_xdata_de_cota(codigo) == 1040 {
        MotivoGrupo::NaoReal
    } else {
        MotivoGrupo::NaoInteiro
    };
    real_valido(valor.trim()).then_some(()).ok_or(erro)
}

/// Só o valor contra o tipo do código (para a leitura, que já descarta os códigos de estrutura).
pub(super) fn valor_valido(codigo: i32, valor: &str) -> Result<(), MotivoGrupo> {
    if estrutural(codigo) {
        return Ok(());
    }
    texto_valido(codigo, valor)
}

fn texto_valido(codigo: i32, valor: &str) -> Result<(), MotivoGrupo> {
    if valor.contains(['\r', '\n']) {
        return Err(MotivoGrupo::QuebraDeLinha);
    }
    match tipo_do_codigo(codigo) {
        Tipo::Texto => Ok(()),
        Tipo::Real => real_valido(valor.trim())
            .then_some(())
            .ok_or(MotivoGrupo::NaoReal),
        Tipo::Inteiro => inteiro_valido(valor.trim())
            .then_some(())
            .ok_or(MotivoGrupo::NaoInteiro),
    }
}

/// Número decimal como o leitor aceita (algarismos, sinal, ponto e expoente), finito.
pub(super) fn real_valido(t: &str) -> bool {
    !t.is_empty()
        && t.bytes().any(|c| c.is_ascii_digit())
        && t.bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.' | b'e' | b'E'))
        && t.parse::<f64>().is_ok_and(f64::is_finite)
}

/// Inteiro decimal (com sinal opcional) que cabe em 64 bits.
pub(super) fn inteiro_valido(t: &str) -> bool {
    let digitos = t.strip_prefix(['+', '-']).unwrap_or(t);
    !digitos.is_empty() && digitos.bytes().all(|c| c.is_ascii_digit()) && t.parse::<i64>().is_ok()
}

/// Descrição para o aviso.
pub(super) fn descrever(m: MotivoGrupo) -> &'static str {
    match m {
        MotivoGrupo::Estrutural => "código reservado da estrutura do arquivo",
        MotivoGrupo::QuebraDeLinha => "valor com quebra de linha",
        MotivoGrupo::NaoReal => "valor que não é número real",
        MotivoGrupo::NaoInteiro => "valor que não é número inteiro",
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn codigos_de_estrutura_sao_recusados() {
        for c in [
            0, 5, 102, 105, 330, 350, 360, 369, 390, 480, 1000, 1001, 1071, -1,
        ] {
            assert_eq!(grupo_valido(c, "x"), Err(MotivoGrupo::Estrutural), "{c}");
        }
        for c in [1, 2, 8, 10, 40, 62, 70, 90, 100, 300, 370, 420] {
            let v = if tipo_do_codigo(c) == Tipo::Texto {
                "x"
            } else {
                "1"
            };
            assert_eq!(grupo_valido(c, v), Ok(()), "{c}");
        }
    }

    #[test]
    fn valor_precisa_bater_com_o_tipo_do_codigo() {
        assert_eq!(grupo_valido(10, "abc"), Err(MotivoGrupo::NaoReal));
        assert_eq!(grupo_valido(10, "1e999"), Err(MotivoGrupo::NaoReal));
        assert_eq!(grupo_valido(10, ""), Err(MotivoGrupo::NaoReal));
        assert_eq!(grupo_valido(40, " -1.5E-3 "), Ok(()));
        assert_eq!(grupo_valido(70, "1.5"), Err(MotivoGrupo::NaoInteiro));
        assert_eq!(grupo_valido(70, "-3"), Ok(()));
        assert_eq!(grupo_valido(90, "4294967296"), Ok(()));
        assert_eq!(grupo_valido(8, "Camada 1"), Ok(()));
        assert_eq!(grupo_valido(8, "a\nb"), Err(MotivoGrupo::QuebraDeLinha));
        assert_eq!(grupo_valido(1, "a\rb"), Err(MotivoGrupo::QuebraDeLinha));
    }

    #[test]
    fn ajuste_de_cota_aceita_real_onde_o_dxf_pede_inteiro() {
        assert_eq!(ajuste_de_cota_valido(144, "0.5"), Ok(()));
        assert_eq!(ajuste_de_cota_valido(144, "abc"), Err(MotivoGrupo::NaoReal));
        assert_eq!(ajuste_de_cota_valido(271, "2.0"), Ok(()));
        assert_eq!(
            ajuste_de_cota_valido(271, "dois"),
            Err(MotivoGrupo::NaoInteiro)
        );
        assert_eq!(ajuste_de_cota_valido(3, "mm"), Ok(()));
        assert_eq!(
            ajuste_de_cota_valido(3, "a\r\n  0\r\nLINE"),
            Err(MotivoGrupo::QuebraDeLinha)
        );
        assert_eq!(ajuste_de_cota_valido(340, "Standard"), Ok(()));
        assert_eq!(ajuste_de_cota_valido(341, "_DOT"), Ok(()));
    }

    #[test]
    fn variavel_de_seta_e_nome_de_bloco() {
        assert_eq!(variavel_de_cota_valida(341, "_DOT"), Ok(()));
        assert_eq!(variavel_de_cota_valida(341, ""), Ok(()));
        assert_eq!(variavel_de_cota_valida(40, "x"), Err(MotivoGrupo::NaoReal));
        assert_eq!(
            variavel_de_cota_valida(340, "A1"),
            Err(MotivoGrupo::Estrutural)
        );
    }
}
