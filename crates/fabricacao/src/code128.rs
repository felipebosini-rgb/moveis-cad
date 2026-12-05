//! Código de barras Code 128 (ISO/IEC 15417), subconjuntos B e C.
//!
//! - Subconjunto **B**: ASCII 32..=126 (valor do símbolo = código ASCII - 32).
//! - Subconjunto **C**: pares de dígitos (valor = o par, 00..99), usado só quando o texto são
//!   apenas dígitos, em quantidade par e com pelo menos 4 (menor que isso o B não perde nada).
//! - Verificador: `(símbolo de início + Σ posição × valor) mod 103`.
//! - Zona quieta: [`ZONA_QUIETA`] módulos vazios de cada lado (a norma pede 10).
//!
//! A saída é uma sequência de módulos (`true` = barra preta), de largura 1.

/// Larguras (barra, espaço, barra, espaço, barra, espaço) de cada símbolo; o último (106) é o
/// de parada, com 7 larguras (termina em barra).
const PADROES: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

const INICIO_B: usize = 104;
const INICIO_C: usize = 105;
const PARADA: usize = 106;

/// Módulos vazios de cada lado do código.
pub const ZONA_QUIETA: usize = 10;

/// Por que um texto não vira Code 128.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErroCode128(pub char);

impl std::fmt::Display for ErroCode128 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "caractere {:?} não existe no Code 128 B", self.0)
    }
}

/// Soma de verificação: `(início + Σ i × valor_i) mod 103`, com `i` a partir de 1.
pub fn verificador(inicio: usize, valores: &[usize]) -> usize {
    let soma: usize = valores
        .iter()
        .enumerate()
        .map(|(i, v)| (i + 1) * v)
        .sum::<usize>()
        + inicio;
    soma % 103
}

/// Os valores dos símbolos de dados (sem início, verificador e parada) e o início usado.
pub fn simbolos(texto: &str) -> Result<(usize, Vec<usize>), ErroCode128> {
    let so_digitos = texto.len() >= 4
        && texto.len().is_multiple_of(2)
        && texto.bytes().all(|b| b.is_ascii_digit());
    if so_digitos {
        let b = texto.as_bytes();
        let valores = b
            .chunks(2)
            .map(|p| usize::from(p[0] - b'0') * 10 + usize::from(p[1] - b'0'))
            .collect();
        return Ok((INICIO_C, valores));
    }
    let mut valores = Vec::with_capacity(texto.len());
    for c in texto.chars() {
        if !(' '..='~').contains(&c) {
            return Err(ErroCode128(c));
        }
        valores.push(c as usize - 32);
    }
    Ok((INICIO_B, valores))
}

/// A sequência completa de símbolos: início, dados, verificador e parada.
pub fn sequencia(texto: &str) -> Result<Vec<usize>, ErroCode128> {
    let (inicio, dados) = simbolos(texto)?;
    let v = verificador(inicio, &dados);
    let mut s = vec![inicio];
    s.extend(dados);
    s.push(v);
    s.push(PARADA);
    Ok(s)
}

/// As larguras (barra, espaço, barra...) de todos os símbolos de um texto, em ordem.
pub fn larguras(texto: &str) -> Result<Vec<u8>, ErroCode128> {
    Ok(sequencia(texto)?
        .into_iter()
        .flat_map(|s| PADROES[s].bytes().map(|b| b - b'0'))
        .collect())
}

/// Os módulos do código, com a zona quieta: `true` = barra.
pub fn modulos(texto: &str) -> Result<Vec<bool>, ErroCode128> {
    let mut m = vec![false; ZONA_QUIETA];
    let mut barra = true;
    for l in larguras(texto)? {
        m.extend(std::iter::repeat_n(barra, usize::from(l)));
        barra = !barra;
    }
    m.extend(std::iter::repeat_n(false, ZONA_QUIETA));
    Ok(m)
}

/// As barras como `(módulo inicial, largura em módulos)`, juntando módulos pretos vizinhos.
pub fn barras(modulos: &[bool]) -> Vec<(usize, usize)> {
    let mut saida = Vec::new();
    let mut i = 0;
    while i < modulos.len() {
        if modulos[i] {
            let ini = i;
            while i < modulos.len() && modulos[i] {
                i += 1;
            }
            saida.push((ini, i - ini));
        } else {
            i += 1;
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todo_padrao_soma_11_modulos_e_a_parada_13() {
        for (i, p) in PADROES.iter().enumerate() {
            let soma: u32 = p.bytes().map(|b| u32::from(b - b'0')).sum();
            let esperado = if i == PARADA { 13 } else { 11 };
            assert_eq!(soma, esperado, "símbolo {i}");
            assert_eq!(p.len(), if i == PARADA { 7 } else { 6 });
        }
    }

    #[test]
    fn barras_somam_numero_par_de_modulos_e_padroes_sao_unicos() {
        // Propriedade de paridade do Code 128: a soma das barras (1ª, 3ª, 5ª) é par.
        for (i, p) in PADROES.iter().enumerate().take(PARADA) {
            let barras: u32 = p.bytes().step_by(2).map(|b| u32::from(b - b'0')).sum();
            assert_eq!(barras % 2, 0, "símbolo {i}");
        }
        let mut vistos = std::collections::BTreeSet::new();
        for p in PADROES {
            assert!(vistos.insert(p), "padrão repetido {p}");
        }
    }

    #[test]
    fn verificador_do_exemplo_conhecido_da_wikipedia() {
        // "PJJ123C" no subconjunto A: início 103, valores 48 42 42 17 18 19 35, verificador 54.
        assert_eq!(verificador(103, &[48, 42, 42, 17, 18, 19, 35]), 54);
    }

    #[test]
    fn verificador_de_a_01_04() {
        // B(104) + A(33)*1 + -(13)*2 + 0(16)*3 + 1(17)*4 + -(13)*5 + 0(16)*6 + 4(20)*7
        // = 580; 580 mod 103 = 65.
        let (inicio, dados) = simbolos("A-01-04").expect("simbolos");
        assert_eq!(inicio, 104);
        assert_eq!(dados, vec![33, 13, 16, 17, 13, 16, 20]);
        assert_eq!(verificador(inicio, &dados), 65);
    }

    #[test]
    fn padroes_de_a_01_04_conferem_com_a_tabela_oficial() {
        let s = sequencia("A-01-04").expect("sequencia");
        assert_eq!(s, vec![104, 33, 13, 16, 17, 13, 16, 20, 65, 106]);
        let esperado = [
            "211214", "111323", "122132", "123122", "123221", "122132", "123122", "221231",
            "121124", "2331112",
        ]
        .concat();
        let l: String = larguras("A-01-04")
            .expect("larguras")
            .iter()
            .map(|n| char::from(b'0' + n))
            .collect();
        assert_eq!(l, esperado);
    }

    #[test]
    fn modulos_tem_zona_quieta_e_comecam_e_terminam_em_barra() {
        let m = modulos("A-01-04").expect("modulos");
        // 11 (início) + 7*11 + 11 (verificador) + 13 (parada) = 112 módulos + 2 zonas.
        assert_eq!(m.len(), 112 + 2 * ZONA_QUIETA);
        assert!(m[..ZONA_QUIETA].iter().all(|b| !b));
        assert!(m[m.len() - ZONA_QUIETA..].iter().all(|b| !b));
        assert!(m[ZONA_QUIETA]);
        assert!(m[m.len() - ZONA_QUIETA - 1]);
        // Início B = 2 1 1 2 1 4: barra 2, espaço 1, barra 1, espaço 2, barra 1, espaço 4.
        let ini = &m[ZONA_QUIETA..ZONA_QUIETA + 11];
        assert_eq!(
            ini,
            [
                true, true, false, true, false, false, true, false, false, false, false
            ]
        );
    }

    #[test]
    fn barras_agrupam_modulos_vizinhos() {
        let m = [false, true, true, false, true, false, true, true, true];
        assert_eq!(barras(&m), vec![(1, 2), (4, 1), (6, 3)]);
    }

    #[test]
    fn digitos_pares_usam_o_subconjunto_c() {
        let (inicio, dados) = simbolos("123456").expect("c");
        assert_eq!((inicio, dados.as_slice()), (105, [12, 34, 56].as_slice()));
        // 105 + 12 + 68 + 168 = 353; 353 mod 103 = 44.
        assert_eq!(verificador(inicio, &dados), 44);
        // Curto ou ímpar fica no B.
        assert_eq!(simbolos("12").expect("b").0, 104);
        assert_eq!(simbolos("12345").expect("b").0, 104);
    }

    #[test]
    fn caractere_fora_do_subconjunto_b_e_erro() {
        assert_eq!(simbolos("Ação"), Err(ErroCode128('ç')));
        assert!(simbolos("a\nb").is_err());
        assert!(simbolos("").is_ok());
    }
}
