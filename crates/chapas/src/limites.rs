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
//!
//! # Divisão em módulos
//!
//! Quando a largura passa da chapa, a tela pode oferecer dividir o móvel em módulos lado a lado
//! ("Dividir em 2 módulos de 1500 mm?"). [`dividir_largura`] reparte a medida em milímetros
//! inteiros, com a fração no último módulo; [`LimitesDaCaixa::faixa_de_modulos`] diz de quantos
//! a quantos módulos a divisão cabe na chapa; [`FaixaDeModulos::sem_aviso`] diz quantos ficam
//! sem o aviso de porta ou de prateleira ([`largura_sem_aviso`]). São contas puras: não gravam
//! nada, e quem escolhe o número de módulos é a pessoa, na tela.

use modelo::{Material, Medida, TipoMaterial};

/// A menor medida que a largura, a altura ou a profundidade da caixa pode ter: 50 mm.
pub const MEDIDA_MINIMA: Medida = Medida::de_decimos(500);

/// Largura mínima de um módulo oferecido: 300 mm (limite da tela; o mínimo da caixa continua 50 mm).
pub const MODULO_MINIMO: Medida = Medida::de_decimos(3000);
/// Máximo de módulos que a tela oferece.
pub const MODULOS_NO_MAXIMO: u32 = 8;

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

impl LimitesDaCaixa {
    /// A maior largura de um módulo que a caixa aceita: o menor entre o maior lado útil da chapa
    /// da caixa e o da chapa do fundo (sem fundo, só o da caixa).
    pub fn largura_maxima(&self) -> Medida {
        let da_caixa = self.chapa_da_caixa.maior_lado_util();
        match &self.chapa_do_fundo {
            Some(fundo) => da_caixa.min(fundo.maior_lado_util()),
            None => da_caixa,
        }
    }

    /// Qual chapa impede a `largura`, para a frase da tela: `None` se ela cabe. A ordem é a de
    /// `conferir_com_pes`: primeiro a chapa da caixa, depois a do fundo.
    pub fn chapa_que_limita(&self, largura: Medida) -> Option<String> {
        if largura > self.chapa_da_caixa.maior_lado_util() {
            return Some(format!("da chapa ({})", self.chapa_da_caixa.em_texto()));
        }
        match &self.chapa_do_fundo {
            Some(fundo) if largura > fundo.maior_lado_util() => {
                Some(format!("da chapa do fundo ({})", fundo.em_texto()))
            }
            _ => None,
        }
    }

    /// Quantos módulos o `total` pode ter: o menor `n` (de 1 a 8) em que o maior módulo não passa
    /// de `largura_maxima`, e o maior `n` a partir dele em que o menor módulo ainda tem
    /// `MODULO_MINIMO`. `None` se nenhum `n` serve ou se o `total` não é positivo.
    pub fn faixa_de_modulos(&self, total: Medida) -> Option<FaixaDeModulos> {
        if total <= Medida::ZERO {
            return None;
        }
        let maxima = self.largura_maxima();
        let minimo = (1..=MODULOS_NO_MAXIMO).find(|&n| {
            dividir_largura(total, n)
                .iter()
                .max()
                .is_some_and(|&maior| maior <= maxima)
        })?;
        let maximo = (minimo..=MODULOS_NO_MAXIMO)
            .rev()
            .find(|&n| {
                dividir_largura(total, n)
                    .iter()
                    .min()
                    .is_some_and(|&menor| menor >= MODULO_MINIMO)
            })
            .unwrap_or(minimo);
        Some(FaixaDeModulos { minimo, maximo })
    }

    /// O maior módulo, quando a chapa citada por `chapa_que_limita` não explica o número mínimo de módulos (o refilo ou
    /// a chapa do fundo apertam mais): com um módulo a menos, o maior ainda caberia no maior lado da chapa citada.
    /// `None` se ela explica, se a largura cabe ou se não há faixa.
    pub fn limite_a_explicar(&self, total: Medida) -> Option<Medida> {
        let citada = if total > self.chapa_da_caixa.maior_lado_util() {
            self.chapa_da_caixa
        } else {
            match &self.chapa_do_fundo {
                Some(fundo) if total > fundo.maior_lado_util() => *fundo,
                _ => return None,
            }
        };
        let lado = citada.comprimento.max(citada.largura);
        let n = self.faixa_de_modulos(total)?.minimo;
        if n > 1
            && dividir_largura(total, n - 1)
                .iter()
                .max()
                .is_some_and(|&maior| maior <= lado)
        {
            Some(self.largura_maxima())
        } else {
            None
        }
    }
}

/// Quantos módulos a pessoa pode escolher, do menor ao maior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaixaDeModulos {
    pub minimo: u32,
    pub maximo: u32,
}

impl FaixaDeModulos {
    /// O menor número de módulos da faixa em que o maior módulo não passa de
    /// `largura_sem_aviso`; `None` se nenhum passa.
    pub fn sem_aviso(&self, total: Medida, largura_sem_aviso: Medida) -> Option<u32> {
        (self.minimo..=self.maximo).find(|&n| {
            dividir_largura(total, n)
                .iter()
                .max()
                .is_some_and(|&maior| maior <= largura_sem_aviso)
        })
    }
}

/// Reparte `total` em `modulos` larguras. Cada módulo recebe a parte inteira em milímetros
/// dividida igualmente; os primeiros módulos, da esquerda, ganham 1 mm quando sobra, e a fração
/// (em micrômetros) vai no último. A soma é sempre `total`. Vazio se `modulos` é 0 ou `total`
/// não é positivo.
pub fn dividir_largura(total: Medida, modulos: u32) -> Vec<Medida> {
    if modulos == 0 || total <= Medida::ZERO {
        return Vec::new();
    }
    let Ok(n) = i32::try_from(modulos) else {
        return Vec::new();
    };
    let inteiros = total.um() / 1000;
    let fracao = total.um() % 1000;
    let base = inteiros / n;
    let resto = inteiros % n;
    (0..n)
        .map(|i| {
            let mm = base + i32::from(i < resto);
            let extra = if i == n - 1 { fracao } else { 0 };
            Medida::de_um(mm * 1000 + extra)
        })
        .collect()
}

/// Até onde um módulo vai sem o aviso do motor. Com `folhas = Some(k)`, `k` portas de
/// `largura_maxima_porta` cada (`Some(0)` conta como sem porta). Com `prateleira`, o vão máximo
/// da espessura mais as duas laterais; se a espessura não tem vão listado, a prateleira não
/// limita. Com as duas, vale a menor; sem nenhuma, `None`. As folgas da porta e da prateleira
/// ficam de fora de propósito: a conta pode pedir um módulo a mais, nunca a menos.
pub fn largura_sem_aviso(
    limites: &modelo::Limites,
    espessura: Medida,
    folhas: Option<u32>,
    prateleira: bool,
) -> Option<Medida> {
    let porta = folhas
        .filter(|&k| k > 0)
        .and_then(|k| i32::try_from(k).ok())
        .map(|k| limites.largura_maxima_porta * k);
    let prateleira_sem_aviso = if prateleira {
        limites
            .vao_maximo_para(espessura)
            .map(|vao| vao + espessura * 2)
    } else {
        None
    };
    match (porta, prateleira_sem_aviso) {
        (Some(p), Some(s)) => Some(p.min(s)),
        (p, s) => p.or(s),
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

    fn faixa(l: &LimitesDaCaixa, total: Medida) -> Option<FaixaDeModulos> {
        l.faixa_de_modulos(total)
    }

    #[test]
    fn dividir_reparte_em_milimetros_com_a_fracao_no_ultimo() {
        assert_eq!(dividir_largura(mm(2751), 2), vec![mm(1376), mm(1375)]);
        assert_eq!(dividir_largura(mm(3000), 2), vec![mm(1500), mm(1500)]);
        // 3000,5 mm: os 0,5 mm vão para o último.
        assert_eq!(
            dividir_largura(Medida::de_um(3_000_500), 2),
            vec![mm(1500), Medida::de_um(1_500_500)]
        );
        // 5499,9 mm: o 1 mm que sobra vai para o primeiro.
        assert_eq!(
            dividir_largura(Medida::de_um(5_499_900), 2),
            vec![mm(2750), Medida::de_um(2_749_900)]
        );
        assert_eq!(
            dividir_largura(Medida::de_um(5_500_500), 3),
            vec![mm(1834), mm(1833), Medida::de_um(1_833_500)]
        );
        assert_eq!(
            dividir_largura(mm(5600), 3),
            vec![mm(1867), mm(1867), mm(1866)]
        );
        assert_eq!(
            dividir_largura(mm(5491), 3),
            vec![mm(1831), mm(1830), mm(1830)]
        );
        assert_eq!(dividir_largura(mm(22000), 8), vec![mm(2750); 8]);
        assert_eq!(dividir_largura(mm(500), 1), vec![mm(500)]);
        assert_eq!(dividir_largura(mm(100), 1), vec![mm(100)]);
    }

    #[test]
    fn dividir_sem_modulo_ou_sem_largura_e_vazio() {
        assert!(dividir_largura(mm(3000), 0).is_empty());
        assert!(dividir_largura(mm(0), 2).is_empty());
        assert!(dividir_largura(mm(-10), 2).is_empty());
    }

    #[test]
    fn faixa_segue_a_tabela() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        assert_eq!(
            faixa(&l, mm(2750)),
            Some(FaixaDeModulos {
                minimo: 1,
                maximo: 8
            })
        );
        assert_eq!(faixa(&l, mm(2751)).map(|f| f.minimo), Some(2));
        assert_eq!(
            faixa(&l, mm(3000)),
            Some(FaixaDeModulos {
                minimo: 2,
                maximo: 8
            })
        );
        assert_eq!(
            faixa(&l, Medida::de_um(3_000_500)).map(|f| f.minimo),
            Some(2)
        );
        assert_eq!(
            faixa(&l, Medida::de_um(5_499_900)).map(|f| f.minimo),
            Some(2)
        );
        assert_eq!(
            faixa(&l, Medida::de_um(5_500_500)).map(|f| f.minimo),
            Some(3)
        );
        assert_eq!(
            faixa(&l, mm(22000)),
            Some(FaixaDeModulos {
                minimo: 8,
                maximo: 8
            })
        );
        assert_eq!(faixa(&l, mm(25000)), None);
        assert_eq!(
            faixa(&l, mm(500)),
            Some(FaixaDeModulos {
                minimo: 1,
                maximo: 1
            })
        );
        assert_eq!(
            faixa(&l, mm(100)),
            Some(FaixaDeModulos {
                minimo: 1,
                maximo: 1
            })
        );
        assert_eq!(faixa(&l, mm(0)), None);
        assert_eq!(faixa(&l, mm(-10)), None);
    }

    #[test]
    fn faixa_com_refilo_e_com_chapa_fracionada() {
        // Refilo 10: a área útil é 2730.
        let com_refilo = LimitesDaCaixa::novo(&chapa(2750, 1850, 10), None).unwrap();
        assert_eq!(faixa(&com_refilo, mm(5600)).map(|f| f.minimo), Some(3));
        // Chapa de 2745,5 de maior lado: 5491 em dois dá 2746 e 2745, e 2746 não passa.
        let mut fracionada = chapa(2750, 1850, 0);
        if let TipoMaterial::Chapa { comprimento, .. } = &mut fracionada.tipo {
            *comprimento = Medida::de_um(2_745_500);
        }
        let l = LimitesDaCaixa::novo(&fracionada, None).unwrap();
        assert_eq!(faixa(&l, mm(5491)).map(|f| f.minimo), Some(3));
    }

    #[test]
    fn chapa_pequena_tem_faixa_so_no_minimo() {
        let l = LimitesDaCaixa::novo(&chapa(250, 250, 0), None).unwrap();
        assert_eq!(
            faixa(&l, mm(600)),
            Some(FaixaDeModulos {
                minimo: 3,
                maximo: 3
            })
        );
    }

    #[test]
    fn soma_e_limites_da_divisao_em_varredura() {
        for t in (501..=220_000).step_by(37) {
            let total = Medida::de_decimos(t);
            for n in 1..=MODULOS_NO_MAXIMO {
                let partes = dividir_largura(total, n);
                assert_eq!(partes.iter().copied().sum::<Medida>(), total, "{t} em {n}");
                assert_eq!(partes.len(), n as usize, "{t} em {n}");
                let maior = partes.iter().max().copied().unwrap();
                let menor = partes.iter().min().copied().unwrap();
                assert!(maior - menor < Medida::de_um(2000), "{t} em {n}");
            }
        }
    }

    #[test]
    fn largura_maxima_e_chapa_que_limita_com_fundo() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), Some(&chapa(2440, 1220, 0))).unwrap();
        assert_eq!(l.largura_maxima(), mm(2440));
        assert_eq!(
            l.chapa_que_limita(mm(2500)),
            Some("da chapa do fundo (2440 × 1220 mm)".into())
        );
        assert_eq!(
            l.chapa_que_limita(mm(3000)),
            Some("da chapa (2750 × 1850 mm)".into())
        );
        assert_eq!(l.chapa_que_limita(mm(2440)), None);
        let sem_fundo = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        assert_eq!(sem_fundo.largura_maxima(), mm(2750));
    }

    #[test]
    fn faixa_com_minimo_1_so_quando_a_largura_passa_na_conferencia() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), Some(&chapa(2440, 1220, 0))).unwrap();
        for t in (50..=6000).step_by(10) {
            let total = mm(t);
            let um_modulo = faixa(&l, total).is_some_and(|f| f.minimo == 1);
            assert_eq!(
                um_modulo,
                l.conferir(Dimensao::Largura, total).is_ok(),
                "{t} mm"
            );
        }
    }

    #[test]
    fn largura_sem_aviso_com_os_limites_padrao() {
        let limites = modelo::Limites::default();
        let espessura = Medida::de_decimos(180);
        assert_eq!(
            largura_sem_aviso(&limites, espessura, Some(2), true),
            Some(mm(1036))
        );
        assert_eq!(
            largura_sem_aviso(&limites, espessura, Some(2), false),
            Some(mm(1200))
        );
        assert_eq!(
            largura_sem_aviso(&limites, espessura, Some(1), true),
            Some(mm(600))
        );
        assert_eq!(largura_sem_aviso(&limites, espessura, Some(0), false), None);
        assert_eq!(largura_sem_aviso(&limites, espessura, None, false), None);
        // 12 mm não tem vão listado: a prateleira não limita.
        assert_eq!(
            largura_sem_aviso(&limites, Medida::de_decimos(120), None, true),
            None
        );
    }

    #[test]
    fn sem_aviso_pega_o_menor_numero_de_modulos() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        let faixa = faixa(&l, mm(3000)).unwrap();
        assert_eq!(faixa.sem_aviso(mm(3000), mm(1036)), Some(3));
        assert_eq!(faixa.sem_aviso(mm(3000), mm(1200)), Some(3));
        assert_eq!(faixa.sem_aviso(mm(3000), mm(600)), Some(5));
        assert_eq!(faixa.sem_aviso(mm(3000), mm(100)), None);
        // 3601 com 1200 de sem aviso: 2 e 3 módulos passam de 1200 (1801 e 1201); com 4, 901.
        let faixa_3601 = l.faixa_de_modulos(mm(3601)).unwrap();
        assert_eq!(faixa_3601.sem_aviso(mm(3601), mm(1200)), Some(4));
    }

    #[test]
    fn faixa_da_chapa_de_2750_nos_limites_do_menor_modulo() {
        let l = LimitesDaCaixa::novo(&chapa(2750, 1850, 0), None).unwrap();
        // 600 em 2 dá 300 e 300, e em 3 dá 200: o menor módulo chega a 300 só com 2.
        assert_eq!(
            faixa(&l, mm(600)),
            Some(FaixaDeModulos {
                minimo: 1,
                maximo: 2
            })
        );
        // 599 em 2 dá 300 e 299: não passa.
        assert_eq!(
            faixa(&l, mm(599)),
            Some(FaixaDeModulos {
                minimo: 1,
                maximo: 1
            })
        );
        // 1000 em 3 dá 334, 333 e 333; em 4 dá 250, abaixo de 300: o maior é 3.
        assert_eq!(
            faixa(&l, mm(1000)),
            Some(FaixaDeModulos {
                minimo: 1,
                maximo: 3
            })
        );
    }

    #[test]
    fn faixa_da_chapa_de_2100_no_sete_e_no_oito_modulos() {
        let l = LimitesDaCaixa::novo(&chapa(2100, 1850, 0), None).unwrap();
        // 2101 em 7 dá 301 e 300 (o menor ainda tem 300); em 8, 262 e 263 não chegam a 300.
        assert_eq!(
            faixa(&l, mm(2101)),
            Some(FaixaDeModulos {
                minimo: 2,
                maximo: 7
            })
        );
        assert!(
            dividir_largura(mm(2101), 8)
                .iter()
                .min()
                .is_some_and(|&menor| menor < MODULO_MINIMO)
        );
    }

    #[test]
    fn limite_a_explicar_so_quando_o_refilo_ou_o_fundo_aperta() {
        let sem_fundo = |refilo| LimitesDaCaixa::novo(&chapa(2750, 1850, refilo), None).unwrap();
        // Sem refilo, 3000 precisa de 2 módulos e o de 1500 cabe: a chapa explica, `None`.
        assert_eq!(sem_fundo(0).limite_a_explicar(mm(3000)), None);
        // Com refilo de 10 mm, a área útil é 2730: 5480 pede 3 módulos, e 2 de 2740 cabem em 2750.
        assert_eq!(sem_fundo(10).limite_a_explicar(mm(5480)), Some(mm(2730)));
        assert_eq!(sem_fundo(10).limite_a_explicar(mm(2740)), Some(mm(2730)));
        // 3000 com refilo: 2 módulos são o mínimo, e 1 de 3000 não cabe em 2750: a chapa explica.
        assert_eq!(sem_fundo(10).limite_a_explicar(mm(3000)), None);
        // O fundo de 2440 é o que limita: 5000 pede 3 módulos, e 2 de 2500 cabem em 2750.
        let com_fundo =
            LimitesDaCaixa::novo(&chapa(2750, 1850, 0), Some(&chapa(2440, 1220, 0))).unwrap();
        assert_eq!(com_fundo.limite_a_explicar(mm(5000)), Some(mm(2440)));
        // 2500 passa do fundo e pede 2 módulos; 1 de 2500 não cabe em 2440 (a citada), então `None`.
        assert_eq!(com_fundo.limite_a_explicar(mm(2500)), None);
        // 2750 cabe na chapa (nenhuma limita), e 0 não tem faixa de módulos.
        assert_eq!(sem_fundo(0).limite_a_explicar(mm(2750)), None);
        assert_eq!(sem_fundo(0).limite_a_explicar(Medida::ZERO), None);
    }
}
