//! Medida inteira em micrômetros, para chapas e usinagens.

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Micrômetros em um milímetro.
pub const UM_POR_MM: i32 = 1000;

/// Medida de chapa e de usinagem: número inteiro em micrômetros (milésimos de milímetro).
///
/// Duas peças de 716,5 mm são iguais de verdade, e a lista de corte agrupa peças iguais sem
/// tolerância. A faixa de um `i32` vai de cerca de −2147 m a +2147 m.
///
/// - **No JSON** a medida é gravada em milímetros com casas decimais (`716.5`), para
///   sistemas externos lerem sem conversão. Ao ler, o valor é arredondado para o micrômetro mais
///   próximo; número não finito ou fora da faixa é recusado.
/// - **Aritmética saturante.** `+`, `-`, `*` e a negação saturam nos limites do `i32` em vez
///   de estourar (nenhum `panic` em modo de depuração). Medidas reais ficam muito longe desses
///   limites; quem precisar detectar o estouro usa `um()` e aritmética verificada.
/// - **Exibição** (`Display` e `Debug`) em milímetros com vírgula decimal e sem zeros à
///   direita, por exemplo `716,5 mm`. Não é o formato do arquivo.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Medida(i32);

impl Medida {
    /// Medida zero.
    pub const ZERO: Medida = Medida(0);

    /// Medida a partir de micrômetros.
    pub const fn de_um(um: i32) -> Self {
        Medida(um)
    }

    /// Medida a partir de décimos de milímetro (`de_decimos(165)` = 16,5 mm). Satura nos
    /// limites do `i32`.
    pub const fn de_decimos(decimos: i32) -> Self {
        Medida(decimos.saturating_mul(UM_POR_MM / 10))
    }

    /// Medida a partir de milímetros decimais, arredondada para o micrômetro mais próximo
    /// (meio micrômetro arredonda para longe do zero). Devolve `None` para valor não finito
    /// ou fora da faixa do `i32`.
    pub fn de_mm(mm: f64) -> Option<Self> {
        if !mm.is_finite() {
            return None;
        }
        let um = (mm * f64::from(UM_POR_MM)).round();
        if um < f64::from(i32::MIN) || um > f64::from(i32::MAX) {
            return None;
        }
        // A conversão é exata: `um` é inteiro e está dentro da faixa do i32 (conferido acima).
        Some(Medida(um as i32))
    }

    /// Valor em micrômetros.
    pub const fn um(self) -> i32 {
        self.0
    }

    /// Valor em milímetros decimais (para posicionar no espaço e para gravar).
    pub fn mm(self) -> f64 {
        f64::from(self.0) / f64::from(UM_POR_MM)
    }

    /// A medida arredondada para o múltiplo de 0,1 mm mais próximo (a metade, 0,05 mm,
    /// arredonda para longe do zero). Satura nos limites do `i32`.
    pub const fn arredondar_decimo(self) -> Self {
        let passo = UM_POR_MM / 10;
        let resto = self.0 % passo;
        let base = self.0 - resto;
        if resto >= passo / 2 {
            Medida(base.saturating_add(passo))
        } else if resto <= -(passo / 2) {
            Medida(base.saturating_sub(passo))
        } else {
            Medida(base)
        }
    }

    /// Se a medida é múltiplo exato de 0,1 mm.
    pub const fn e_multiplo_de_decimo(self) -> bool {
        self.0 % (UM_POR_MM / 10) == 0
    }

    /// Se a medida é menor que zero.
    pub const fn e_negativa(self) -> bool {
        self.0 < 0
    }

    /// Valor absoluto (satura em `i32::MAX`).
    pub const fn abs(self) -> Self {
        Medida(self.0.saturating_abs())
    }
}

impl Add for Medida {
    type Output = Medida;
    fn add(self, outra: Medida) -> Medida {
        Medida(self.0.saturating_add(outra.0))
    }
}

impl Sub for Medida {
    type Output = Medida;
    fn sub(self, outra: Medida) -> Medida {
        Medida(self.0.saturating_sub(outra.0))
    }
}

impl Neg for Medida {
    type Output = Medida;
    fn neg(self) -> Medida {
        Medida(self.0.saturating_neg())
    }
}

impl Mul<i32> for Medida {
    type Output = Medida;
    fn mul(self, fator: i32) -> Medida {
        Medida(self.0.saturating_mul(fator))
    }
}

impl AddAssign for Medida {
    fn add_assign(&mut self, outra: Medida) {
        *self = *self + outra;
    }
}

impl SubAssign for Medida {
    fn sub_assign(&mut self, outra: Medida) {
        *self = *self - outra;
    }
}

impl Sum for Medida {
    fn sum<I: Iterator<Item = Medida>>(iter: I) -> Medida {
        iter.fold(Medida::ZERO, Add::add)
    }
}

impl fmt::Display for Medida {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let um = i64::from(self.0);
        let sinal = if um < 0 { "-" } else { "" };
        let absoluto = um.abs();
        let inteiro = absoluto / i64::from(UM_POR_MM);
        let fracao = absoluto % i64::from(UM_POR_MM);
        if fracao == 0 {
            write!(f, "{sinal}{inteiro} mm")
        } else {
            let casas = format!("{fracao:03}");
            write!(f, "{sinal}{inteiro},{} mm", casas.trim_end_matches('0'))
        }
    }
}

impl fmt::Debug for Medida {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Serialize for Medida {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(self.mm())
    }
}

impl<'de> Deserialize<'de> for Medida {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mm = f64::deserialize(d)?;
        Medida::de_mm(mm).ok_or_else(|| {
            D::Error::custom(format!(
                "medida inválida: {mm} mm (precisa ser um número finito dentro da faixa)"
            ))
        })
    }
}

/// Ponto numa face de chapa, em medidas inteiras. O sistema de coordenadas de cada face está
/// em [`Face`](crate::Face).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ponto2 {
    pub x: Medida,
    pub y: Medida,
}

impl Ponto2 {
    pub const fn novo(x: Medida, y: Medida) -> Self {
        Ponto2 { x, y }
    }
}

/// Ponto no sistema local de uma chapa, em medidas inteiras (ver [`Face`](crate::Face)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ponto3 {
    pub x: Medida,
    pub y: Medida,
    pub z: Medida,
}

impl Ponto3 {
    pub const fn novo(x: Medida, y: Medida, z: Medida) -> Self {
        Ponto3 { x, y, z }
    }

    /// O ponto em milímetros decimais, para posicionar no espaço.
    pub fn em_mm(self) -> [f64; 3] {
        [self.x.mm(), self.y.mm(), self.z.mm()]
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn construtores() {
        assert_eq!(Medida::de_decimos(165).um(), 16_500);
        assert_eq!(Medida::de_mm(716.5), Some(Medida::de_um(716_500)));
        assert_eq!(Medida::de_mm(0.1), Some(Medida::de_um(100)));
        assert_eq!(Medida::de_mm(0.0004), Some(Medida::ZERO));
        assert_eq!(Medida::de_mm(0.0005), Some(Medida::de_um(1)));
        assert_eq!(Medida::de_mm(-0.0005), Some(Medida::de_um(-1)));
        assert_eq!(Medida::de_mm(f64::NAN), None);
        assert_eq!(Medida::de_mm(f64::INFINITY), None);
        assert_eq!(Medida::de_mm(3_000_000.0), None);
        assert_eq!(Medida::de_decimos(i32::MAX).um(), i32::MAX);
    }

    #[test]
    fn exibicao() {
        assert_eq!(Medida::de_um(716_500).to_string(), "716,5 mm");
        assert_eq!(Medida::de_um(18_000).to_string(), "18 mm");
        assert_eq!(Medida::de_um(-12_700).to_string(), "-12,7 mm");
        assert_eq!(Medida::de_um(5).to_string(), "0,005 mm");
        assert_eq!(format!("{:?}", Medida::de_um(1_250)), "1,25 mm");
    }

    #[test]
    fn operadores() {
        let a = Medida::de_decimos(150);
        let b = Medida::de_decimos(30);
        assert_eq!(a + b, Medida::de_decimos(180));
        assert_eq!(a - b, Medida::de_decimos(120));
        assert_eq!(-a, Medida::de_decimos(-150));
        assert_eq!(b * 3, Medida::de_decimos(90));
        assert_eq!(
            [a, b, b].into_iter().sum::<Medida>(),
            Medida::de_decimos(210)
        );
        assert_eq!(
            Medida::de_um(i32::MAX) + Medida::de_um(1),
            Medida::de_um(i32::MAX)
        );
        assert_eq!(-Medida::de_um(i32::MIN), Medida::de_um(i32::MAX));
        assert!(a > b);
        assert_eq!(Medida::default(), Medida::ZERO);
    }

    #[test]
    fn arredondamento_de_decimo() {
        assert_eq!(
            Medida::de_um(266_667).arredondar_decimo(),
            Medida::de_um(266_700)
        );
        assert_eq!(
            Medida::de_um(266_649).arredondar_decimo(),
            Medida::de_um(266_600)
        );
        assert_eq!(
            Medida::de_um(266_650).arredondar_decimo(),
            Medida::de_um(266_700)
        );
        assert_eq!(
            Medida::de_um(-266_650).arredondar_decimo(),
            Medida::de_um(-266_700)
        );
        assert_eq!(
            Medida::de_um(-266_649).arredondar_decimo(),
            Medida::de_um(-266_600)
        );
    }

    #[test]
    fn json_em_milimetros() {
        let m = Medida::de_um(716_500);
        assert_eq!(serde_json::to_string(&m).unwrap(), "716.5");
        assert_eq!(serde_json::to_string(&Medida::de_um(100)).unwrap(), "0.1");
        assert_eq!(serde_json::from_str::<Medida>("716.5").unwrap(), m);
        assert_eq!(
            serde_json::from_str::<Medida>("18").unwrap(),
            Medida::de_decimos(180)
        );
        assert_eq!(
            serde_json::from_str::<Medida>("0.0004999").unwrap(),
            Medida::ZERO
        );
        assert!(serde_json::from_str::<Medida>("1e300").is_err());
        assert!(serde_json::from_str::<Medida>("null").is_err());
    }

    proptest! {
        #[test]
        fn ida_e_volta_um_mm(um in any::<i32>()) {
            let m = Medida::de_um(um);
            prop_assert_eq!(Medida::de_mm(m.mm()), Some(m));
        }

        #[test]
        fn ida_e_volta_json(um in any::<i32>()) {
            let m = Medida::de_um(um);
            let json = serde_json::to_string(&m).unwrap();
            prop_assert_eq!(serde_json::from_str::<Medida>(&json).unwrap(), m);
        }

        #[test]
        fn de_mm_arredonda_para_o_micrometro_mais_proximo(mm in -2_000_000.0f64..2_000_000.0) {
            let m = Medida::de_mm(mm).unwrap();
            prop_assert!((m.mm() - mm).abs() <= 0.0005 + 1e-9);
        }

        #[test]
        fn arredondar_decimo_e_multiplo_e_proximo(um in (i32::MIN + 100)..(i32::MAX - 100)) {
            let m = Medida::de_um(um);
            let r = m.arredondar_decimo();
            prop_assert!(r.e_multiplo_de_decimo());
            prop_assert!((i64::from(r.um()) - i64::from(um)).abs() <= 50);
            prop_assert_eq!(r.arredondar_decimo(), r);
        }

        #[test]
        fn decimos_sao_multiplos_de_decimo(d in -1_000_000i32..1_000_000) {
            let m = Medida::de_decimos(d);
            prop_assert!(m.e_multiplo_de_decimo());
            prop_assert_eq!(m.arredondar_decimo(), m);
            prop_assert_eq!(Medida::de_mm(f64::from(d) / 10.0), Some(m));
        }
    }
}
