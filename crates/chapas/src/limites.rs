//! Limites das medidas de um móvel paramétrico (decisão F8 do dono do produto): o mínimo e o
//! máximo que a largura, a altura e a profundidade da caixa podem ter. **Sem tela.**
//!
//! # A regra
//!
//! - **Mínimo: 50 mm** ([`MEDIDA_MINIMA`]), para qualquer das três medidas.
//! - **Máximo: o maior lado da chapa.** Cada medida da caixa vira o lado de alguma peça: a
//!   largura, a altura e a profundidade formam as laterais (altura × profundidade), a base e o
//!   tampo (largura × profundidade) e o fundo (largura × altura). Uma peça só sai se couber na
//!   chapa, então cada medida não passa do maior lado da chapa do material da caixa, e a
//!   largura e a altura também não passam do maior lado da chapa do fundo, quando há fundo.
//! - **Área útil.** O lado da chapa é o do cadastro menos o refilo de cada borda, a mesma
//!   conta do plano de corte (`FB002`); sem refilo, é o tamanho da chapa inteira.
//! - **O que a regra não faz.** Ela é uma condição necessária, não suficiente: não confere se
//!   o **par** de medidas de uma peça cabe junto (2000 × 1900 passa por esta regra e não cabe
//!   numa chapa de 2750 × 1850), nem o sentido do veio. Isso é do plano de corte e da
//!   verificação de fabricação, que apontam a peça que não cabe. Escolha deliberada: a regra
//!   simples e defensável pega o erro de digitação (3000 em vez de 300) sem recusar uma medida
//!   que o marceneiro resolve com emenda ou chapa maior.
//! - **Altura.** O limite vale para a altura da **caixa** (sem os pés); a mensagem de uma
//!   altura total (F7) diz a conta, para a pessoa saber de onde saiu o número.
//!
//! A conferência não roda sobre o que a pessoa não digitou: a medida de fábrica de um ponto de
//! partida e a medida que o móvel já tinha ficam como estão.

use modelo::{Material, Medida, TipoMaterial};

/// A menor medida que a largura, a altura ou a profundidade da caixa pode ter: 50 mm.
pub const MEDIDA_MINIMA: Medida = Medida::de_decimos(500);

/// O tamanho de uma chapa, como no cadastro, e o refilo de cada borda.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TamanhoDeChapa {
    pub comprimento: Medida,
    pub largura: Medida,
    pub refilo: Medida,
}

impl TamanhoDeChapa {
    /// O tamanho da chapa do material, ou `None` se o material não é uma chapa.
    pub fn de(material: &Material) -> Option<Self> {
        let TipoMaterial::Chapa {
            comprimento,
            largura,
            refilo,
            ..
        } = &material.tipo
        else {
            return None;
        };
        Some(TamanhoDeChapa {
            comprimento: *comprimento,
            largura: *largura,
            refilo: *refilo,
        })
    }

    /// O maior lado da área útil (a chapa menos o refilo das duas bordas): o máximo que uma
    /// medida pode ter para a peça caber.
    pub fn maior_lado_util(&self) -> Medida {
        let util = |lado: Medida| lado - self.refilo - self.refilo;
        util(self.comprimento).max(util(self.largura))
    }

    /// "2750 × 1850 mm", como no cadastro.
    fn em_texto(&self) -> String {
        let sem_unidade = |m: Medida| m.to_string().trim_end_matches(" mm").to_owned();
        format!(
            "{} × {}",
            sem_unidade(self.comprimento),
            self.largura // já com " mm"
        )
    }
}

/// Qual das três medidas da caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimensao {
    Largura,
    Altura,
    Profundidade,
}

impl Dimensao {
    fn com_artigo(self) -> &'static str {
        match self {
            Dimensao::Largura => "A largura",
            Dimensao::Altura => "A altura",
            Dimensao::Profundidade => "A profundidade",
        }
    }
}

/// Os limites das medidas da caixa de um móvel, a partir das chapas dele.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitesDaCaixa {
    pub minima: Medida,
    pub chapa_da_caixa: TamanhoDeChapa,
    /// A chapa do fundo; `None` quando o móvel é sem fundo (só a da caixa limita).
    pub chapa_do_fundo: Option<TamanhoDeChapa>,
}

impl LimitesDaCaixa {
    /// Os limites do móvel com essas chapas. `fundo` é `None` para o móvel sem fundo. `None`
    /// se o material da caixa não é uma chapa (não há tamanho para conferir).
    pub fn novo(caixa: &Material, fundo: Option<&Material>) -> Option<Self> {
        Some(LimitesDaCaixa {
            minima: MEDIDA_MINIMA,
            chapa_da_caixa: TamanhoDeChapa::de(caixa)?,
            chapa_do_fundo: fundo.and_then(TamanhoDeChapa::de),
        })
    }

    /// Confere uma medida da caixa. O `Err` é a frase para a pessoa.
    pub fn conferir(&self, dimensao: Dimensao, valor: Medida) -> Result<(), String> {
        self.conferir_com_pes(dimensao, valor, Medida::ZERO)
    }

    /// Confere as medidas que a pessoa digitou (as que vêm `None` não são conferidas). A
    /// `altura_total` é a do piso ao topo e `pes` é a altura dos pés ou do rodapé: a caixa tem
    /// a diferença, e é ela que se confere. Devolve a primeira medida que não passa.
    pub fn conferir_medidas(
        &self,
        largura: Option<Medida>,
        altura_total: Option<Medida>,
        profundidade: Option<Medida>,
        pes: Medida,
    ) -> Result<(), String> {
        if let Some(l) = largura {
            self.conferir(Dimensao::Largura, l)?;
        }
        if let Some(a) = altura_total {
            self.conferir_com_pes(Dimensao::Altura, a, pes)?;
        }
        if let Some(p) = profundidade {
            self.conferir(Dimensao::Profundidade, p)?;
        }
        Ok(())
    }

    /// `digitada` é a medida que a pessoa escreveu; para a altura, a total (`pes` > 0 a divide
    /// em pés mais caixa).
    fn conferir_com_pes(
        &self,
        dimensao: Dimensao,
        digitada: Medida,
        pes: Medida,
    ) -> Result<(), String> {
        let caixa = digitada - pes;
        let com_pes = dimensao == Dimensao::Altura && pes > Medida::ZERO;
        // Como a medida é chamada na frase: "A largura de 3000 mm" ou, com pés, "A altura total
        // de 2900 mm, que deixa a caixa com 2800 mm (fora os 100 mm dos pés),".
        let quem = if com_pes {
            format!(
                "A altura total de {digitada}, que deixa a caixa com {caixa} (fora os {pes} dos \
                 pés),"
            )
        } else {
            format!("{} de {digitada}", dimensao.com_artigo())
        };
        if caixa < self.minima {
            return Err(if com_pes {
                format!(
                    "{quem} é pequena demais: a medida mínima da caixa é {}.",
                    self.minima
                )
            } else {
                format!(
                    "{quem} é pequena demais: a medida mínima é {}.",
                    self.minima
                )
            });
        }
        if caixa > self.chapa_da_caixa.maior_lado_util() {
            return Err(format!(
                "{quem} passa do tamanho da chapa ({}).",
                self.chapa_da_caixa.em_texto()
            ));
        }
        let cabe_no_fundo = |fundo: &TamanhoDeChapa| caixa <= fundo.maior_lado_util();
        if let Some(fundo) = &self.chapa_do_fundo
            && matches!(dimensao, Dimensao::Largura | Dimensao::Altura)
            && !cabe_no_fundo(fundo)
        {
            return Err(format!(
                "{quem} passa do tamanho da chapa do fundo ({}).",
                fundo.em_texto()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn chapa(comprimento: i32, largura: i32, refilo: i32) -> Material {
        Material {
            nome: "MDF".into(),
            codigo: "MDF".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(180),
                comprimento: Medida::de_decimos(comprimento * 10),
                largura: Medida::de_decimos(largura * 10),
                tem_veio: false,
                refilo: Medida::de_decimos(refilo * 10),
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    #[test]
    fn minimo_de_50_mm_e_maximo_pelo_maior_lado_da_chapa() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        for ok in [50, 51, 720, 1850, 2750] {
            assert_eq!(l.conferir(Dimensao::Largura, mm(ok)), Ok(()), "{ok}");
        }
        assert_eq!(
            l.conferir(Dimensao::Largura, mm(3000)),
            Err("A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm).".into())
        );
        assert_eq!(
            l.conferir(Dimensao::Altura, mm(2751)),
            Err("A altura de 2751 mm passa do tamanho da chapa (2750 × 1850 mm).".into())
        );
        assert_eq!(
            l.conferir(Dimensao::Profundidade, mm(20)),
            Err("A profundidade de 20 mm é pequena demais: a medida mínima é 50 mm.".into())
        );
        // 49,9 mm não passa; 0,1 mm muito menos.
        assert!(
            l.conferir(Dimensao::Largura, Medida::de_decimos(499))
                .is_err()
        );
        assert!(
            l.conferir(Dimensao::Largura, Medida::de_decimos(1))
                .is_err()
        );
        // A chapa pode estar cadastrada com o comprimento menor que a largura: vale o maior.
        let l = LimitesDaCaixa::novo(&chapa(1850, 2750, 0), None).unwrap();
        assert_eq!(l.conferir(Dimensao::Largura, mm(2750)), Ok(()));
    }

    #[test]
    fn o_refilo_tira_da_area_util() {
        // 2750 − 2 × 10 = 2730 úteis.
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 10), None).unwrap();
        assert_eq!(l.chapa_da_caixa.maior_lado_util(), mm(2730));
        assert_eq!(l.conferir(Dimensao::Largura, mm(2730)), Ok(()));
        assert!(l.conferir(Dimensao::Largura, mm(2740)).is_err());
    }

    #[test]
    fn o_fundo_limita_a_largura_e_a_altura_e_nao_a_profundidade() {
        let caixa = chapa(2750, 1850, 0);
        let fundo = chapa(2440, 1220, 0);
        let l = LimitesDaCaixa::novo(&caixa, Some(&fundo)).unwrap();
        assert_eq!(
            l.conferir(Dimensao::Largura, mm(2500)),
            Err("A largura de 2500 mm passa do tamanho da chapa do fundo (2440 × 1220 mm).".into())
        );
        assert!(l.conferir(Dimensao::Altura, mm(2500)).is_err());
        // A profundidade não vira lado do fundo.
        assert_eq!(l.conferir(Dimensao::Profundidade, mm(2500)), Ok(()));
        // Sem fundo (balcão de pia), só a chapa da caixa limita.
        let sem = LimitesDaCaixa::novo(&caixa, None).unwrap();
        assert_eq!(sem.conferir(Dimensao::Largura, mm(2500)), Ok(()));
        // A da caixa vem primeiro quando as duas passam.
        assert!(
            l.conferir(Dimensao::Largura, mm(3000))
                .unwrap_err()
                .contains("(2750 × 1850 mm)")
        );
    }

    #[test]
    fn altura_total_confere_a_caixa_e_a_mensagem_diz_a_conta() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        let pes = mm(100);
        // 870 total com pés de 100: caixa de 770, passa.
        assert_eq!(l.conferir_medidas(None, Some(mm(870)), None, pes), Ok(()));
        assert_eq!(
            l.conferir_medidas(None, Some(mm(2850)), None, pes),
            Ok(()),
            "2850 − 100 = 2750 cabe"
        );
        assert_eq!(
            l.conferir_medidas(None, Some(mm(2900)), None, pes),
            Err(
                "A altura total de 2900 mm, que deixa a caixa com 2800 mm (fora os 100 mm dos \
                 pés), passa do tamanho da chapa (2750 × 1850 mm)."
                    .into()
            )
        );
        let e = l
            .conferir_medidas(None, Some(mm(120)), None, pes)
            .unwrap_err();
        assert!(
            e.contains("caixa com 20 mm") && e.contains("medida mínima"),
            "{e}"
        );
        // Sem pés a frase é a simples.
        assert_eq!(
            l.conferir_medidas(None, Some(mm(3000)), None, Medida::ZERO),
            Err("A altura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm).".into())
        );
    }

    #[test]
    fn so_confere_o_que_foi_digitado_e_diz_a_primeira_que_falha() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        assert_eq!(
            l.conferir_medidas(None, None, None, mm(100)),
            Ok(()),
            "nada digitado, nada a conferir"
        );
        let e = l
            .conferir_medidas(Some(mm(3000)), None, Some(mm(10)), Medida::ZERO)
            .unwrap_err();
        assert!(e.starts_with("A largura"), "{e}");
        let e = l
            .conferir_medidas(Some(mm(800)), None, Some(mm(10)), Medida::ZERO)
            .unwrap_err();
        assert!(e.starts_with("A profundidade"), "{e}");
    }

    #[test]
    fn material_que_nao_e_chapa_nao_tem_limite() {
        let mut fita = chapa(2750, 1850, 0);
        fita.tipo = TipoMaterial::Outro;
        assert_eq!(LimitesDaCaixa::novo(&fita, None), None);
    }
}
