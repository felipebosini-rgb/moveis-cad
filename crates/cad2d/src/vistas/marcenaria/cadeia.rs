//! Cadeias de cotas da marcenaria (M1b; o M2 e o M3 usam as duas funções de cotar). Cada cadeia
//! usa o menor número de casas decimais (0 a 3) que escreve todos os seus valores sem arredondar:
//! com chapa de 15,5 mm a cota sai com 1 casa, e a soma dos textos impressos fecha no papel.

use modelo::{Medida, Uuid, VariavelCota, Vetor3D};

use super::super::construtor::Construtor;
use super::super::cotagem::{
    Classe, Extremo, PASSO, RECUO, Referencia, Sentido, candidata, cota_da_candidata, medida,
};
use super::super::geo::{P, dot, mul, soma, sub};

/// O menor número de casas (0 a 3) que escreve todos os valores, em mm, sem arredondar. A medida é
/// micrômetro inteiro, então 3 casas sempre bastam. Lista vazia: 0.
pub(super) fn casas_da_cadeia(valores: &[Medida]) -> u8 {
    (0..=3u8)
        .find(|&casas| {
            let divisor = 10_i32.pow(u32::from(3 - casas));
            valores.iter().all(|v| v.um() % divisor == 0)
        })
        .unwrap_or(3)
}

/// Os pares vizinhos com medida diferente de zero, com a medida em micrômetro (a que sai impressa).
/// Um par de 1 µm conta: some só o que vira zero µm (NaN também some).
fn pares_vivos(pontos: &[Extremo], sentido: Sentido) -> Vec<(usize, Medida)> {
    pontos
        .windows(2)
        .enumerate()
        .filter_map(|(i, par)| {
            let mm = medida(par[0].p, par[1].p, sentido);
            if mm.is_nan() {
                return None;
            }
            Medida::de_mm(mm).filter(|m| m.um() != 0).map(|m| (i, m))
        })
        .collect()
}

/// A medida como sai impressa: as casas da cadeia, vírgula, sem zeros à direita ("18,0" vira "18",
/// "15,5" fica). É a mesma conta do texto que o desenho escreve, para medir a largura certa.
fn texto_impresso(m: Medida, casas: u8) -> String {
    let mm = f64::from(m.um()) / 1000.0;
    let texto = format!("{:.*}", usize::from(casas), mm);
    if !texto.contains('.') {
        return texto.replace('.', ",");
    }
    texto
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

/// Lugar do texto de cada par: `None` = automático; `Some((centro, lado))`, lado +1 ou -1. Lado +1
/// é acima da linha de cota (cadeia horizontal) ou à esquerda dela (vertical), sempre, qualquer que
/// seja a normal da referência. O centro está na direção da cadeia (x na horizontal, y na vertical).
/// Par com medida que cabe no texto fica automático; o que não cabe é movido, do maior para o menor
/// (empate: ordem da cadeia). Tenta o meio no lado +1, depois no lado -1, e por fim desliza no lado
/// -1 até o primeiro lugar livre. Cadeia alinhada não move texto (nenhuma cadeia linear a usa hoje).
fn lugares_dos_textos(
    pontos: &[Extremo],
    pares: &[(usize, Medida)],
    sentido: Sentido,
    casas: u8,
    esc: f64,
) -> Vec<Option<(f64, f64)>> {
    let mut lugares: Vec<Option<(f64, f64)>> = vec![None; pares.len()];
    if sentido == Sentido::Alinhada {
        return lugares;
    }
    let na_cadeia = |p: P| {
        if sentido == Sentido::Horizontal {
            p.0
        } else {
            p.1
        }
    };
    // ocupado[0] = lado +1; ocupado[1] = lado -1. Cada entrada é o trecho (início, fim) do texto.
    let mut ocupado: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
    let mut movidos: Vec<(usize, f64, f64, i32)> = Vec::new();
    for (k, (i, m)) in pares.iter().enumerate() {
        let largura =
            crate::cotas::largura_do_texto(&texto_impresso(*m, casas), 2.5 * esc) + 1.25 * esc;
        let meio = (na_cadeia(pontos[*i].p) + na_cadeia(pontos[*i + 1].p)) / 2.0;
        if f64::from(m.um()) / 1000.0 >= largura {
            ocupado[0].push((meio - largura / 2.0, meio + largura / 2.0));
        } else {
            movidos.push((k, meio, largura, m.um()));
        }
    }
    // Do maior para o menor; o sort é estável, então empate fica na ordem da cadeia.
    movidos.sort_by_key(|m| std::cmp::Reverse(m.3));
    for (k, meio, largura, _) in movidos {
        let meia = largura / 2.0;
        let livre = |v: &[(f64, f64)], c: f64| {
            v.iter()
                .all(|&(x, y)| c + meia <= x + 1e-6 || y <= c - meia + 1e-6)
        };
        let (centro, lado) = if livre(&ocupado[0], meio) {
            (meio, 0)
        } else if livre(&ocupado[1], meio) {
            (meio, 1)
        } else {
            // Desliza no lado -1: cada colisão empurra a cota para logo depois do texto que bateu.
            let mut c = meio;
            // Cada volta passa de pelo menos um texto, então `len + 1` voltas bastam. Com escala
            // absurda o `1e-3` some no arredondamento, e um `loop` não terminaria.
            for _ in 0..=ocupado[1].len() {
                let colisao = ocupado[1]
                    .iter()
                    .find(|&&(x, y)| !(c + meia <= x + 1e-6 || y <= c - meia + 1e-6))
                    .copied();
                let Some((_, fim)) = colisao else { break };
                c = fim + meia + 1e-3;
            }
            (c, 1)
        };
        ocupado[lado].push((centro - meia, centro + meia));
        lugares[k] = Some((centro, if lado == 0 { 1.0 } else { -1.0 }));
    }
    lugares
}

/// As casas da cadeia inteira: os valores dos pares vivos e o total, que é a soma deles.
fn casas_da_cadeia_inteira(pontos: &[Extremo], sentido: Sentido) -> u8 {
    let mut valores: Vec<Medida> = pares_vivos(pontos, sentido)
        .into_iter()
        .map(|(_, m)| m)
        .collect();
    let total: i64 = valores.iter().map(|m| i64::from(m.um())).sum();
    if let Ok(t) = i32::try_from(total) {
        valores.push(Medida::de_um(t));
    }
    casas_da_cadeia(&valores)
}

/// O ponto da linha de cota de um par `a`-`b`, na faixa `faixa` a partir da referência (a mesma
/// conta do empilhamento: a faixa seguinte fica um passo mais longe).
fn linha_na_faixa(r: &Referencia, a: P, b: P, faixa: usize, esc: f64) -> P {
    let meio = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let pe = soma(r.origem, mul(r.dir, dot(sub(meio, r.origem), r.dir)));
    let distancia = RECUO * esc + faixa as f64 * PASSO * esc;
    soma(pe, mul(r.normal, distancia))
}

/// Acrescenta a cadeia `pontos` numa faixa só: cada par vizinho vira uma cota, todas na mesma
/// linha, a `RECUO + faixa * PASSO` mm de papel da referência. As casas são as da cadeia inteira
/// (valores dos pares e total). Par de medida zero é pulado. Devolve quantas cotas saíram.
/// Quem chama confere `c.p.cotas` antes (o limite de cotas da vista) e chama `c.fechar_cotas()` no fim.
#[allow(clippy::too_many_arguments)] // assinatura combinada com o M2 e o M3
#[allow(dead_code)] // usada pelo M2 e pelo M3
pub(super) fn cotar_cadeia(
    c: &mut Construtor<'_>,
    referencia: &Referencia,
    pontos: &[Extremo],
    sentido: Sentido,
    papel: &str,
    base: Uuid,
    faixa: usize,
    classe: Classe,
) -> usize {
    let casas = casas_da_cadeia_inteira(pontos, sentido);
    let esc = c.p.escala_valida();
    let pares = pares_vivos(pontos, sentido);
    let lugares = lugares_dos_textos(pontos, &pares, sentido, casas, esc);
    let mut feitas = 0;
    for ((i, _), lugar) in pares.into_iter().zip(lugares) {
        let (a, b) = (pontos[i], pontos[i + 1]);
        let mut k = candidata(a, b, classe, sentido, base, format!("{papel}.{i}"));
        k.casas = Some(casas);
        let linha = linha_na_faixa(referencia, a.p, b.p, faixa, esc);
        let mut cota = cota_da_candidata(&k, linha);
        if let Some((centro, lado)) = lugar {
            // Texto movido: a 279 = "2" diz ao desenho que o texto sai fora da posição padrão.
            let afastamento = 1.875 * esc;
            let ponto = match sentido {
                Sentido::Vertical => (linha.0 - lado * afastamento, centro),
                _ => (centro, linha.1 + lado * afastamento),
            };
            cota.ponto_texto = Vetor3D::novo(ponto.0, ponto.1, 0.0);
            cota.texto_movido = true;
            cota.ajustes.push(VariavelCota {
                codigo: 279,
                valor: "2".to_owned(),
            });
        }
        if c.cota(base, &k.papel, 0, cota) {
            feitas += 1;
        }
    }
    feitas
}

/// A cota do primeiro ao último ponto da cadeia, na faixa `faixa`, com as mesmas casas da cadeia.
/// Medida zero não sai. Devolve 1 se saiu, 0 se não.
/// Quem chama confere `c.p.cotas` antes e chama `c.fechar_cotas()` no fim (como em `cotar_cadeia`).
#[allow(clippy::too_many_arguments)] // assinatura combinada com o M2 e o M3
#[allow(dead_code)] // usada pelo M2 e pelo M3
pub(super) fn cotar_total(
    c: &mut Construtor<'_>,
    referencia: &Referencia,
    pontos: &[Extremo],
    sentido: Sentido,
    papel: &str,
    base: Uuid,
    faixa: usize,
    classe: Classe,
) -> usize {
    let (Some(&primeiro), Some(&ultimo)) = (pontos.first(), pontos.last()) else {
        return 0;
    };
    let total_mm = medida(primeiro.p, ultimo.p, sentido);
    let total_zero = Medida::de_mm(total_mm).is_none_or(|m| m.um() == 0);
    if pontos.len() < 2 || total_zero {
        return 0;
    }
    let casas = casas_da_cadeia_inteira(pontos, sentido);
    let mut k = candidata(primeiro, ultimo, classe, sentido, base, papel.to_owned());
    k.casas = Some(casas);
    let esc = c.p.escala_valida();
    let linha = linha_na_faixa(referencia, primeiro.p, ultimo.p, faixa, esc);
    usize::from(c.cota(base, papel, 0, cota_da_candidata(&k, linha)))
}

#[cfg(test)]
mod testes {
    use super::super::super::ParametrosVista;
    use super::super::super::construtor::Construtor;
    use super::super::super::cotagem::{Classe, Extremo, Referencia, Sentido};
    use super::super::super::ids::TipoDeVista;
    use super::*;
    use crate::cotas::texto_da_cota;
    use modelo::Uuid;

    fn um(v: i32) -> Medida {
        Medida::de_um(v)
    }

    fn ponto(x: f64) -> Extremo {
        Extremo {
            p: (x, 0.0),
            lig: None,
        }
    }

    /// A referência horizontal da cadeia: a linha de cota fica acima dos pontos (y positivo).
    fn referencia() -> Referencia {
        Referencia {
            origem: (0.0, 0.0),
            dir: (1.0, 0.0),
            normal: (0.0, 1.0),
        }
    }

    #[test]
    fn casas_seguem_o_menor_numero_que_escreve_tudo_sem_arredondar() {
        assert_eq!(casas_da_cadeia(&[um(18_000), um(764_000)]), 0);
        assert_eq!(casas_da_cadeia(&[um(15_500), um(700_000)]), 1);
        assert_eq!(casas_da_cadeia(&[um(450)]), 2);
        assert_eq!(casas_da_cadeia(&[um(1)]), 3);
        assert_eq!(casas_da_cadeia(&[]), 0);
        // Negativo conta do mesmo jeito (só o resto importa).
        assert_eq!(casas_da_cadeia(&[um(-15_500)]), 1);
    }

    #[test]
    fn cadeia_de_155_sai_com_uma_casa_em_todas_as_cotas_e_os_textos_somam() {
        // 0 -> 15,5 -> 715,5 mm: os pares 15,5 e 700 e o total 715,5 pedem 1 casa, e a soma dos
        // textos impressos fecha com o total.
        let pontos = [ponto(0.0), ponto(15.5), ponto(715.5)];
        let parametros = ParametrosVista::default();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
        let base: Uuid = Uuid::nil();
        let feitas = cotar_cadeia(
            &mut c,
            &referencia(),
            &pontos,
            Sentido::Horizontal,
            "teste.cadeia",
            base,
            0,
            Classe::Total,
        );
        let total = cotar_total(
            &mut c,
            &referencia(),
            &pontos,
            Sentido::Horizontal,
            "teste.total",
            base,
            1,
            Classe::Total,
        );
        assert_eq!((feitas, total), (2, 1));
        c.fechar_cotas();
        let cotas = cotas_do(&c);
        assert_eq!(cotas.len(), 3);
        let casas_e_virgula = |codigo: i32, valor: &str| modelo::VariavelCota {
            codigo,
            valor: valor.into(),
        };
        // A 1:50 o "15,5" não cabe no texto: só essa cota leva também a 279.
        assert_eq!(
            cotas[0].ajustes,
            vec![
                casas_e_virgula(271, "1"),
                casas_e_virgula(278, "44"),
                casas_e_virgula(279, "2"),
            ]
        );
        for k in &cotas[1..] {
            assert_eq!(
                k.ajustes,
                vec![casas_e_virgula(271, "1"), casas_e_virgula(278, "44")]
            );
        }
        let impressos: Vec<String> = cotas.iter().map(|k| texto_da_cota(&c.doc, k)).collect();
        // A vírgula é o separador da cota: o texto sai com ",", e a leitura como número a troca.
        assert_eq!(impressos[0], "15,5");
        let textos: Vec<f64> = impressos
            .iter()
            .map(|t| t.replace(',', ".").parse::<f64>().expect("número"))
            .collect();
        assert_eq!(textos[0], 15.5);
        assert_eq!(textos[1], 700.0);
        assert!(
            (textos[0] + textos[1] - textos[2]).abs() < 1e-9,
            "{textos:?}"
        );
    }

    /// Os pontos de definição das cotas do documento, na ordem em que foram postas.
    fn definicoes(c: &Construtor<'_>) -> Vec<(f64, f64)> {
        c.doc
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                modelo::Forma2D::Cota(k) => Some((k.ponto_definicao.x, k.ponto_definicao.y)),
                _ => None,
            })
            .collect()
    }

    fn confere_pontos(achados: &[(f64, f64)], esperados: &[(f64, f64)]) {
        assert_eq!(achados.len(), esperados.len(), "{achados:?}");
        for (a, e) in achados.iter().zip(esperados) {
            assert!(
                (a.0 - e.0).abs() <= 1e-6 && (a.1 - e.1).abs() <= 1e-6,
                "{achados:?} != {esperados:?}"
            );
        }
    }

    #[test]
    fn faixas_afastam_a_cota_de_um_passo_de_papel_por_faixa() {
        // Escala 50: a faixa 0 fica a 7 mm de papel da referência, e cada faixa seguinte mais 7 mm.
        // O ponto de definição de cada cota cai na reta da cota, na ponta do par.
        let casos = [
            (
                Sentido::Horizontal,
                Referencia {
                    origem: (0.0, 0.0),
                    dir: (1.0, 0.0),
                    normal: (0.0, 1.0),
                },
                [(0.0, 300.0), (300.0, 1000.0)],
                vec![(300.0, 350.0), (1000.0, 350.0)],
                vec![(300.0, 700.0), (1000.0, 700.0)],
                (1000.0, 700.0),
            ),
            (
                Sentido::Vertical,
                Referencia {
                    origem: (0.0, 0.0),
                    dir: (0.0, 1.0),
                    normal: (-1.0, 0.0),
                },
                [(0.0, 300.0), (300.0, 1000.0)],
                vec![(-350.0, 300.0), (-350.0, 1000.0)],
                vec![(-700.0, 300.0), (-700.0, 1000.0)],
                (-700.0, 1000.0),
            ),
        ];
        for (sentido, referencia, _, faixa0, faixa1, total) in casos {
            let valores = [0.0, 300.0, 1000.0];
            let pontos: Vec<Extremo> = valores
                .iter()
                .map(|&v| Extremo {
                    p: if sentido == Sentido::Horizontal {
                        (v, 0.0)
                    } else {
                        (0.0, v)
                    },
                    lig: None,
                })
                .collect();
            let parametros = ParametrosVista::default();
            let base: Uuid = Uuid::nil();
            let mut c0 = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
            cotar_cadeia(
                &mut c0,
                &referencia,
                &pontos,
                sentido,
                "teste.faixa0",
                base,
                0,
                Classe::Total,
            );
            c0.fechar_cotas();
            confere_pontos(&definicoes(&c0), &faixa0);
            let mut c1 = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
            cotar_cadeia(
                &mut c1,
                &referencia,
                &pontos,
                sentido,
                "teste.faixa1",
                base,
                1,
                Classe::Total,
            );
            c1.fechar_cotas();
            confere_pontos(&definicoes(&c1), &faixa1);
            let mut c2 = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
            cotar_total(
                &mut c2,
                &referencia,
                &pontos,
                sentido,
                "teste.total",
                base,
                1,
                Classe::Total,
            );
            c2.fechar_cotas();
            confere_pontos(&definicoes(&c2), &[total]);
        }
    }

    #[test]
    fn par_de_medida_zero_nao_sai() {
        let pontos = [ponto(0.0), ponto(0.0), ponto(300.0)];
        let parametros = ParametrosVista::default();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
        let feitas = cotar_cadeia(
            &mut c,
            &referencia(),
            &pontos,
            Sentido::Horizontal,
            "teste.zero",
            Uuid::nil(),
            0,
            Classe::Total,
        );
        assert_eq!(feitas, 1, "só o par de 300 mm");
    }

    /// As cotas do documento, na ordem em que entraram.
    fn cotas_do(c: &Construtor<'_>) -> Vec<modelo::Cota> {
        c.doc
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                modelo::Forma2D::Cota(k) => Some(k.clone()),
                _ => None,
            })
            .collect()
    }

    /// Confere o lugar do texto de cada cota: `Some((x, y))` = movida com o texto nesse ponto (com a
    /// 279 no fim dos ajustes); `None` = automática.
    fn confere_textos(cotas: &[modelo::Cota], esperados: &[Option<(f64, f64)>], tol: f64) {
        assert_eq!(cotas.len(), esperados.len());
        for (k, esperado) in cotas.iter().zip(esperados) {
            match esperado {
                Some((x, y)) => {
                    assert!(k.texto_movido, "cota deveria ter o texto movido");
                    assert!(
                        (k.ponto_texto.x - x).abs() <= tol && (k.ponto_texto.y - y).abs() <= tol,
                        "texto em ({}, {}), esperado ({x}, {y})",
                        k.ponto_texto.x,
                        k.ponto_texto.y
                    );
                    assert_eq!(k.ajustes.last().map(|v| v.codigo), Some(279));
                }
                None => {
                    assert!(!k.texto_movido, "cota automática não move o texto");
                    assert!(k.ajustes.iter().all(|v| v.codigo != 279));
                }
            }
        }
    }

    /// A cadeia de pontos em `valores`, na horizontal (y = 0) ou na vertical (x = 0).
    fn cadeia_em(valores: &[f64], sentido: Sentido) -> Vec<Extremo> {
        valores
            .iter()
            .map(|&v| Extremo {
                p: if sentido == Sentido::Horizontal {
                    (v, 0.0)
                } else {
                    (0.0, v)
                },
                lig: None,
            })
            .collect()
    }

    /// Escala 20 (a da tabela de textos curtos): texto de 2,5 x 20 mm e afastamento de 1,875 x 20 mm.
    fn parametros_1_20() -> ParametrosVista {
        ParametrosVista {
            escala: 20.0,
            ..ParametrosVista::default()
        }
    }

    #[test]
    fn par_de_um_micrometro_sai_com_tres_casas_e_a_soma_fecha() {
        let pontos = cadeia_em(&[0.0, 0.001, 300.0], Sentido::Horizontal);
        let parametros = ParametrosVista::default();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
        let feitas = cotar_cadeia(
            &mut c,
            &referencia(),
            &pontos,
            Sentido::Horizontal,
            "teste.micro",
            Uuid::nil(),
            0,
            Classe::Total,
        );
        let total = cotar_total(
            &mut c,
            &referencia(),
            &pontos,
            Sentido::Horizontal,
            "teste.micro.total",
            Uuid::nil(),
            1,
            Classe::Total,
        );
        assert_eq!((feitas, total), (2, 1));
        c.fechar_cotas();
        let cotas = cotas_do(&c);
        let textos: Vec<String> = cotas.iter().map(|k| texto_da_cota(&c.doc, k)).collect();
        assert_eq!(textos, ["0,001", "299,999", "300"]);
    }

    #[test]
    fn textos_curtos_na_vertical_movem_para_a_esquerda_e_para_a_direita_da_linha() {
        // Os 333 cabem no texto e ficam automáticos; os demais pares são movidos (escala 20).
        let pontos = cadeia_em(
            &[0.0, 100.0, 118.0, 451.0, 469.0, 802.0, 820.0],
            Sentido::Vertical,
        );
        let referencia = Referencia {
            origem: (0.0, 0.0),
            dir: (0.0, 1.0),
            normal: (-1.0, 0.0),
        };
        let parametros = parametros_1_20();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
        cotar_cadeia(
            &mut c,
            &referencia,
            &pontos,
            Sentido::Vertical,
            "teste.vertical",
            Uuid::nil(),
            0,
            Classe::Total,
        );
        c.fechar_cotas();
        confere_textos(
            &cotas_do(&c),
            &[
                Some((-177.5, 50.0)),
                Some((-102.5, 109.0)),
                None,
                Some((-177.5, 460.0)),
                None,
                Some((-177.5, 811.0)),
            ],
            1e-6,
        );
    }

    #[test]
    fn textos_curtos_na_horizontal_deslizam_no_lado_de_baixo_ate_caber() {
        // 100 e os dois 18: o 100 vai para cima e os 18 para baixo (escala 20, linha em y = 140).
        let pontos = cadeia_em(&[0.0, 18.0, 118.0, 136.0], Sentido::Horizontal);
        let referencia = Referencia {
            origem: (0.0, 0.0),
            dir: (1.0, 0.0),
            normal: (0.0, 1.0),
        };
        let parametros = parametros_1_20();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
        cotar_cadeia(
            &mut c,
            &referencia,
            &pontos,
            Sentido::Horizontal,
            "teste.horizontal",
            Uuid::nil(),
            0,
            Classe::Total,
        );
        c.fechar_cotas();
        confere_textos(
            &cotas_do(&c),
            &[
                Some((9.0, 102.5)),
                Some((68.0, 177.5)),
                Some((127.0, 102.5)),
            ],
            1e-6,
        );
    }

    #[test]
    fn seis_milimetros_em_fila_empilham_no_lado_de_baixo() {
        // Quatro 6 mm seguidos: o primeiro sobe, os outros descem e deslizam para a direita, cada
        // um depois do texto que bateu (a largura do "6" é a de 1:20, com a folga de 1e-3).
        let pontos = cadeia_em(&[0.0, 6.0, 12.0, 18.0, 24.0], Sentido::Horizontal);
        let referencia = Referencia {
            origem: (0.0, 0.0),
            dir: (1.0, 0.0),
            normal: (0.0, 1.0),
        };
        let parametros = parametros_1_20();
        let mut c = Construtor::novo(&parametros, TipoDeVista::MarcenariaExterna);
        cotar_cadeia(
            &mut c,
            &referencia,
            &pontos,
            Sentido::Horizontal,
            "teste.fila",
            Uuid::nil(),
            0,
            Classe::Total,
        );
        c.fechar_cotas();
        confere_textos(
            &cotas_do(&c),
            &[
                Some((3.0, 177.5)),
                Some((9.0, 102.5)),
                Some((67.016, 102.5)),
                Some((125.032, 102.5)),
            ],
            0.001,
        );
    }
}
