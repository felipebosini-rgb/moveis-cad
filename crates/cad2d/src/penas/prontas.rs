//! As três tabelas de penas que já vêm prontas, sem configuração da empresa.
//!
//! - **"Axiordos ABNT"** ([`NOME_ABNT`]): tudo **preto**, intensidade cheia, espessura do objeto
//!   arredondada para a série da NBR 8403 ([`SERIE_ABNT_NBR_8403_MM`]: 0,13; 0,18; 0,25; 0,35; 0,50;
//!   0,70; 1,00; 1,40; 2,00 mm). É a tabela padrão ([`super::resolver_tabela`] cai nela).
//! - **"Monocromática"** ([`NOME_MONOCROMATICA`]): tudo preto, espessura do objeto como vem da
//!   exibição (sem arredondar).
//! - **"Cores do desenho"** ([`NOME_CORES_DO_DESENHO`]): cor e espessura do objeto (a cor 7 sai
//!   preta, ver o módulo pai); para a prova colorida.
//!
//! # Como a "Axiordos ABNT" casa com as camadas `AX-*` das vistas
//!
//! As camadas geradas em [`crate::vistas`] já usam espessuras da série da ABNT, então a tabela não
//! as muda (conferido pelo teste `camadas_ax_ja_estao_na_serie_abnt`):
//!
//! | Camada | Cor ACI | Espessura (mm) |
//! |---|---|---|
//! | `AX-PAREDE`, `AX-PAREDE-DEMOLIR`, `AX-PAREDE-CONSTRUIR` | 7, 2, 1 | 0,50 |
//! | `AX-PISO` | 7 | 0,70 |
//! | `AX-ABERTURA`, `AX-MOVEL`, `AX-LAJE` | 4, 5, 8 | 0,25 |
//! | `AX-COTA`, `AX-TEXTO`, `AX-MOVEL-ACIMA` | 3, 7, 5 | 0,18 |
//! | `AX-HACHURA`, `AX-CHAPA`, `AX-ABERTURA-GIRO`, `AX-EIXO` | 8, 8, 4, 1 | 0,13 |
//! | `AX-ELETRO`, `AX-ELETRO-ACIMA` (contorno; o `-ACIMA` é tracejado) | 8 | 0,25 e 0,18 |
//! | `AX-ELETRO-DETALHE`, `AX-ELETRO-DETALHE-ACIMA` (detalhe) | 8 | 0,13 |
//! | `AX-ELETRODUTO` (teto e parede contínuo; piso tracejado) | 5 | 0,18 |
//!
//! **Por que a espessura não vem da cor.** Uma pena é por cor ACI (como no `.ctb`), e as camadas
//! repetem cor com espessuras diferentes (a cor 7 é parede 0,50, texto 0,18 e piso 0,70; a cor 8 é
//! hachura 0,13 e laje 0,25). Fixar a espessura por cor estragaria uma das camadas. Por isso a
//! pena "Axiordos ABNT" usa [`EspessuraDaPena::DoObjetoNaSerieAbnt`]: **a espessura que a camada
//! ou o objeto já tem, levada ao valor mais próximo da série** (desenho do usuário a 0,30 mm sai
//! 0,25; a 1,2 mm sai 1,00). [CONFERIR com o Felipe: o mapeamento camada para espessura acima é do
//! programador da 6A, não da norma; a NBR 8403 dá a série e a razão de 1,4 entre os valores, não a
//! espessura de cada elemento. Se ele quiser outro (parede 0,70, cota 0,13), muda-se a espessura
//! da camada em `vistas`, não esta tabela.]
//!
//! **Tudo preto, intensidade 100.** [CONFERIR: a hachura e a chapa (cor 8, 0,13 mm) saem pretas e
//! finas; se ele preferir cinza (retícula 50 %) nelas, é uma tabela da empresa, não esta.]

use super::{CorDaPena, EspessuraDaPena, Pena, TabelaDePenas};

/// Nome da tabela "Axiordos ABNT" (a padrão).
pub const NOME_ABNT: &str = "Axiordos ABNT";
/// Nome da tabela "Monocromática".
pub const NOME_MONOCROMATICA: &str = "Monocromática";
/// Nome da tabela "Cores do desenho".
pub const NOME_CORES_DO_DESENHO: &str = "Cores do desenho";

/// A série de espessuras da NBR 8403 (razão 1,4), em mm de papel.
pub const SERIE_ABNT_NBR_8403_MM: [f64; 9] = [0.13, 0.18, 0.25, 0.35, 0.50, 0.70, 1.00, 1.40, 2.00];

/// "Axiordos ABNT": tudo preto, espessura na série da NBR 8403.
pub fn tabela_abnt() -> TabelaDePenas {
    TabelaDePenas::uniforme(
        NOME_ABNT,
        "Tudo preto; espessura do objeto arredondada para a série da NBR 8403 \
         (0,13; 0,18; 0,25; 0,35; 0,50; 0,70; 1,00; 1,40; 2,00 mm).",
        Pena {
            cor: CorDaPena::PRETO,
            espessura: EspessuraDaPena::DoObjetoNaSerieAbnt,
            intensidade: 100,
        },
    )
}

/// "Monocromática": tudo preto, espessura do objeto.
pub fn tabela_monocromatica() -> TabelaDePenas {
    TabelaDePenas::uniforme(
        NOME_MONOCROMATICA,
        "Tudo preto; espessura do objeto, sem arredondar.",
        Pena {
            cor: CorDaPena::PRETO,
            espessura: EspessuraDaPena::DoObjeto,
            intensidade: 100,
        },
    )
}

/// "Cores do desenho": cor e espessura do objeto.
pub fn tabela_cores_do_desenho() -> TabelaDePenas {
    TabelaDePenas::uniforme(
        NOME_CORES_DO_DESENHO,
        "Cor e espessura do objeto (a cor 7 sai preta).",
        Pena::DO_OBJETO,
    )
}

/// As três tabelas prontas, na ordem: "Axiordos ABNT", "Monocromática", "Cores do desenho".
pub fn tabelas_prontas() -> Vec<TabelaDePenas> {
    vec![
        tabela_abnt(),
        tabela_monocromatica(),
        tabela_cores_do_desenho(),
    ]
}

/// O nome é de uma tabela pronta (sem diferenciar maiúsculas)? Esses nomes são reservados: a
/// empresa não pode ter tabela com eles.
pub fn e_tabela_pronta(nome: &str) -> bool {
    [NOME_ABNT, NOME_MONOCROMATICA, NOME_CORES_DO_DESENHO]
        .iter()
        .any(|n| modelo::mesmo_nome(n, nome.trim()))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::exibicao::CorExibicao;
    use crate::vistas::CAMADAS_DAS_VISTAS;

    #[test]
    fn as_tres_prontas_sao_validas_e_tem_nomes_diferentes() {
        let t = tabelas_prontas();
        assert_eq!(t.len(), 3);
        for x in &t {
            assert_eq!(x.validar(), Ok(()), "{}", x.nome);
            assert_eq!(x.penas.len(), 255);
        }
        assert_eq!(t[0].nome, NOME_ABNT);
        assert_eq!(t[1].nome, NOME_MONOCROMATICA);
        assert_eq!(t[2].nome, NOME_CORES_DO_DESENHO);
        assert!(e_tabela_pronta("axiordos abnt"));
        assert!(e_tabela_pronta("  MONOCROMÁTICA "));
        assert!(!e_tabela_pronta("Da empresa"));
    }

    #[test]
    fn camadas_ax_ja_estao_na_serie_abnt() {
        // A tabela ABNT não deve mudar a espessura das camadas AX-*: todas já estão na série.
        let t = tabela_abnt();
        for &(nome, aci, _tipo, espessura) in CAMADAS_DAS_VISTAS.iter() {
            let saida = t.aplicar(CorExibicao::de_aci(aci), espessura);
            assert_eq!(saida.rgb, 0, "{nome} sai preta");
            assert_eq!(
                saida.espessura_mm,
                f64::from(espessura) / 100.0,
                "{nome} na série"
            );
            assert!(SERIE_ABNT_NBR_8403_MM.contains(&saida.espessura_mm));
        }
    }

    #[test]
    fn serie_abnt_cresce_com_razao_de_cerca_de_1_4() {
        for par in SERIE_ABNT_NBR_8403_MM.windows(2) {
            let razao = par[1] / par[0];
            assert!((1.3..=1.45).contains(&razao), "{par:?}");
        }
    }

    #[test]
    fn monocromatica_mantem_a_espessura_e_cores_do_desenho_mantem_a_cor() {
        let m = tabela_monocromatica().aplicar(CorExibicao::de_aci(1), 30);
        assert_eq!((m.rgb, m.espessura_mm, m.intensidade), (0, 0.30, 100));
        let c = tabela_cores_do_desenho().aplicar(CorExibicao::de_aci(1), 30);
        assert_eq!((c.rgb, c.espessura_mm), (0xFF0000, 0.30));
        let v = tabela_cores_do_desenho().aplicar(CorExibicao::de_rgb(0x123456), 30);
        assert_eq!(v.rgb, 0x123456);
        // Cor 7 do objeto sai preta; a ACI 255 (branca) sai branca.
        let sete = tabela_cores_do_desenho().aplicar(CorExibicao::de_aci(7), 30);
        assert_eq!(sete.rgb, 0);
        let branca = tabela_cores_do_desenho().aplicar(CorExibicao::de_aci(255), 30);
        assert_eq!(branca.rgb, 0xFFFFFF);
    }

    #[test]
    fn abnt_arredonda_o_que_nao_esta_na_serie_e_zero_sai_fino() {
        let t = tabela_abnt();
        let x = |e| t.aplicar(CorExibicao::de_aci(5), e).espessura_mm;
        assert_eq!(x(30), 0.25);
        assert_eq!(x(120), 1.00);
        assert_eq!(x(0), 0.05);
        assert_eq!(x(-1), 0.25);
        assert_eq!(x(100_000), 2.00);
    }
}
