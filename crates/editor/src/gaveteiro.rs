//! O **painel do gaveteiro**: as medidas de construção das gavetas de um gaveteiro (as
//! sobrescritas do padrão do móvel que o `ConstrucaoDoGaveteiro` guarda), o que a pessoa vê
//! delas e as regras de leitura do que digita. **Sem tela.** Quem aplica no projeto e põe tudo
//! num passo só de desfazer é a [`Sessao`](crate::Sessao) (`sessao/gaveteiro.rs`); aqui estão os
//! dados e as contas, puras.
//!
//! # O que o painel mostra
//!
//! - Os campos de medida ([`CampoDoGaveteiro`]) com o valor **efetivo** (o que o motor usa), o
//!   do padrão do móvel (em cinza quando não sobrescrito) e se está sobrescrito (marca laranja,
//!   botão "padrão").
//! - Os materiais da caixa e do fundo da gaveta ([`MaterialDaGavetaNoPainel`]).
//! - As medidas de cada caixa de gaveta ([`MedidasDaGaveta`]), lidas das **peças geradas** (a
//!   lateral, o fundo...), e o comprimento da corrediça: nada recalculado à mão.
//! - Os avisos: as pendências do motor sobre este gaveteiro.
//!
//! A quantidade, as alturas das frentes, a corrediça e o puxador **só são mostrados**: quem os
//! muda são as edições que já existem para isso (`EdicaoDoMovel::AlturaFrenteGaveta` etc.).
//!
//! # Como grava
//!
//! Cada ação troca o `ConstrucaoDoGaveteiro` **inteiro** do item (`EdicaoDoMovel::
//! ConstrucaoDoGaveteiro`), num passo de desfazer, "Mudar medidas da gaveta em ...". Um valor
//! igual ao do padrão (ou ao material do trecho) não é guardado: o campo volta a seguir o padrão
//! do móvel.

use modelo::{
    ConstrucaoDoGaveteiro, ConstrucaoEfetiva, Id, ItemFerragem,
    MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO, Material, Medida, Movel, Tamanho,
};

use crate::movel::{ErroEdicao, MaterialDoMovel};

/// Uma medida de construção do gaveteiro (um campo de medida do painel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MedidaDoGaveteiro {
    /// A caixa da gaveta começa este tanto acima da borda de baixo da frente.
    RecuoBaixo,
    /// A caixa da gaveta termina este tanto abaixo da borda de cima da frente.
    RecuoCima,
    /// Distância mínima entre a caixa da gaveta e o fundo ou o topo do vão.
    FolgaDoVao,
    /// Altura mínima da caixa da gaveta.
    AlturaMinima,
    /// A folga entre as frentes de gaveta deste gaveteiro.
    FolgaEntreFrentes,
    /// A caixa e a corrediça começam este tanto atrás da posição de fábrica.
    RecuoFrontal,
}

impl MedidaDoGaveteiro {
    /// Todas, na ordem do painel.
    pub const TODAS: [MedidaDoGaveteiro; 6] = [
        MedidaDoGaveteiro::RecuoBaixo,
        MedidaDoGaveteiro::RecuoCima,
        MedidaDoGaveteiro::FolgaDoVao,
        MedidaDoGaveteiro::AlturaMinima,
        MedidaDoGaveteiro::FolgaEntreFrentes,
        MedidaDoGaveteiro::RecuoFrontal,
    ];

    /// O nome para as frases e para o rótulo do campo.
    pub const fn nome(self) -> &'static str {
        match self {
            MedidaDoGaveteiro::RecuoBaixo => "recuo de baixo",
            MedidaDoGaveteiro::RecuoCima => "recuo de cima",
            MedidaDoGaveteiro::FolgaDoVao => "folga do vão",
            MedidaDoGaveteiro::AlturaMinima => "altura mínima da caixa",
            MedidaDoGaveteiro::FolgaEntreFrentes => "folga entre as frentes",
            MedidaDoGaveteiro::RecuoFrontal => "recuo frontal",
        }
    }

    /// A dica do campo: o que a medida faz na gaveta.
    pub const fn dica(self) -> &'static str {
        match self {
            MedidaDoGaveteiro::RecuoBaixo => {
                "a caixa da gaveta começa este tanto acima da borda de baixo da frente"
            }
            MedidaDoGaveteiro::RecuoCima => {
                "a caixa da gaveta termina este tanto abaixo da borda de cima da frente"
            }
            MedidaDoGaveteiro::FolgaDoVao => {
                "distância mínima entre a caixa da gaveta e o fundo ou o topo do vão"
            }
            MedidaDoGaveteiro::AlturaMinima => {
                "a caixa da gaveta não pode ficar mais baixa que isto (a gaveta que não cabe vira \
                 aviso)"
            }
            MedidaDoGaveteiro::FolgaEntreFrentes => "folga entre as frentes de gaveta",
            MedidaDoGaveteiro::RecuoFrontal => {
                "a caixa e a corrediça começam este tanto atrás da frente; a corrediça é \
                 escolhida na profundidade que sobra"
            }
        }
    }

    /// O valor do campo numa construção efetiva.
    pub fn valor_efetivo(self, e: &ConstrucaoEfetiva) -> Medida {
        match self {
            MedidaDoGaveteiro::RecuoBaixo => e.recuo_baixo,
            MedidaDoGaveteiro::RecuoCima => e.recuo_cima,
            MedidaDoGaveteiro::FolgaDoVao => e.folga_vao,
            MedidaDoGaveteiro::AlturaMinima => e.altura_minima,
            MedidaDoGaveteiro::FolgaEntreFrentes => e.folga_entre_frentes,
            MedidaDoGaveteiro::RecuoFrontal => e.recuo_frontal,
        }
    }

    /// A sobrescrita deste campo na construção do item.
    pub fn sobrescrita(self, c: &ConstrucaoDoGaveteiro) -> Option<Medida> {
        match self {
            MedidaDoGaveteiro::RecuoBaixo => c.recuo_baixo,
            MedidaDoGaveteiro::RecuoCima => c.recuo_cima,
            MedidaDoGaveteiro::FolgaDoVao => c.folga_vao,
            MedidaDoGaveteiro::AlturaMinima => c.altura_minima,
            MedidaDoGaveteiro::FolgaEntreFrentes => c.folga_entre_frentes,
            MedidaDoGaveteiro::RecuoFrontal => c.recuo_frontal,
        }
    }

    /// Põe (ou tira, com `None`) a sobrescrita deste campo.
    pub fn definir(self, c: &mut ConstrucaoDoGaveteiro, valor: Option<Medida>) {
        match self {
            MedidaDoGaveteiro::RecuoBaixo => c.recuo_baixo = valor,
            MedidaDoGaveteiro::RecuoCima => c.recuo_cima = valor,
            MedidaDoGaveteiro::FolgaDoVao => c.folga_vao = valor,
            MedidaDoGaveteiro::AlturaMinima => c.altura_minima = valor,
            MedidaDoGaveteiro::FolgaEntreFrentes => c.folga_entre_frentes = valor,
            MedidaDoGaveteiro::RecuoFrontal => c.recuo_frontal = valor,
        }
    }
}

/// Qual material da gaveta: o da caixa (laterais, contrafrente e traseira) ou o do fundo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialDaGaveta {
    Caixa,
    Fundo,
}

impl MaterialDaGaveta {
    pub const fn nome(self) -> &'static str {
        match self {
            MaterialDaGaveta::Caixa => "material da caixa da gaveta",
            MaterialDaGaveta::Fundo => "material do fundo da gaveta",
        }
    }

    /// A sobrescrita deste material na construção do item.
    pub fn sobrescrito(self, c: &ConstrucaoDoGaveteiro) -> Option<Id<Material>> {
        match self {
            MaterialDaGaveta::Caixa => c.material_caixa,
            MaterialDaGaveta::Fundo => c.material_fundo,
        }
    }

    pub fn definir(self, c: &mut ConstrucaoDoGaveteiro, valor: Option<Id<Material>>) {
        match self {
            MaterialDaGaveta::Caixa => c.material_caixa = valor,
            MaterialDaGaveta::Fundo => c.material_fundo = valor,
        }
    }

    /// O material efetivo numa construção efetiva.
    pub fn efetivo(self, e: &ConstrucaoEfetiva) -> Id<Material> {
        match self {
            MaterialDaGaveta::Caixa => e.material_caixa,
            MaterialDaGaveta::Fundo => e.material_fundo,
        }
    }
}

/// Uma sobrescrita que o botão "padrão" pode tirar: uma medida ou um dos materiais.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QualSobrescrita {
    Medida(MedidaDoGaveteiro),
    Material(MaterialDaGaveta),
}

/// Um campo de medida do painel do gaveteiro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampoDoGaveteiro {
    pub qual: MedidaDoGaveteiro,
    /// O valor que o motor usa (a sobrescrita, ou o do padrão).
    pub valor_efetivo: Medida,
    /// O do padrão do móvel (o que o campo vale sem sobrescrita; mostrado em cinza).
    pub valor_do_padrao: Medida,
    /// Está sobrescrito neste gaveteiro (marca laranja, botão "padrão").
    pub sobrescrito: bool,
}

/// O material da caixa ou do fundo da gaveta, como o painel mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDaGavetaNoPainel {
    pub qual: MaterialDaGaveta,
    /// O material que o motor usa na gaveta.
    pub efetivo: MaterialDoMovel,
    /// O material do trecho (o que a gaveta usa sem sobrescrita).
    pub do_padrao: MaterialDoMovel,
    pub sobrescrito: bool,
}

/// As medidas de uma caixa de gaveta, lidas das peças geradas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MedidasDaGaveta {
    /// A largura de fora a fora da caixa (o fundo da gaveta, que ocupa a largura toda).
    pub largura_externa: Medida,
    /// A altura da lateral (sem o fundo, que fica embaixo dela).
    pub altura_lateral: Medida,
    /// O comprimento da caixa (o das laterais, igual ao da corrediça).
    pub comprimento: Medida,
    pub espessura_lateral: Medida,
    pub espessura_fundo: Medida,
}

/// Qual gaveteiro: o móvel e o número de nó do item dele (o mesmo que as peças de gaveta
/// guardam na chave).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GaveteiroRef {
    pub movel: Id<Movel>,
    /// O nó do item gaveteiro.
    pub item: u32,
}

/// Tudo o que o painel do gaveteiro mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoGaveteiro {
    pub movel: Id<Movel>,
    pub trecho: usize,
    pub vao: u32,
    pub item: u32,
    /// "Gaveteiro de 3 gavetas".
    pub titulo: String,
    /// Quantas gavetas (frentes) o gaveteiro tem. Só leitura aqui.
    pub quantidade: usize,
    /// A altura de cada frente, de cima para baixo (como a receita as guarda).
    pub alturas: Vec<Tamanho>,
    pub corredica: Id<ItemFerragem>,
    pub puxador: Option<Id<ItemFerragem>>,
    /// Os campos de medida, na ordem de [`MedidaDoGaveteiro::TODAS`].
    pub campos: Vec<CampoDoGaveteiro>,
    /// O material da caixa e o do fundo da gaveta, nesta ordem.
    pub materiais_da_gaveta: [MaterialDaGavetaNoPainel; 2],
    /// As chapas do projeto, em ordem de nome, para a lista de materiais.
    pub materiais: Vec<MaterialDoMovel>,
    /// As medidas da caixa de cada gaveta, na ordem das frentes (de cima para baixo); `None`
    /// na gaveta cuja caixa o motor não gerou (veja os avisos).
    pub gavetas: Vec<Option<MedidasDaGaveta>>,
    /// O comprimento da corrediça escolhida, se o motor a colocou.
    pub corredica_comprimento: Option<Medida>,
    /// As pendências do motor sobre este gaveteiro, em frases.
    pub avisos: Vec<String>,
    /// Alguma medida ou material está sobrescrito (habilita "Voltar tudo ao padrão").
    pub tem_sobrescrita: bool,
}

/// O resultado de uma ação do painel do gaveteiro.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultadoDoGaveteiro {
    /// O que o recálculo mudou (vazio se nada foi gravado).
    pub resultado: crate::ResultadoDaEdicao,
    /// Se algo foi gravado (um passo de desfazer). Falso quando já estava assim.
    pub mudou: bool,
}

// ------------------------------------------------------------------ leitura do que se digita

/// Lê o que se digitou num campo de medida do painel: aceita "72cm", "0,72m", "20" (mm),
/// arredonda a 0,1 mm (a do motor). O zero vale em todos os campos menos na altura mínima; o
/// negativo e o que passa de [`MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO`] são recusados com a
/// frase.
pub(crate) fn ler_campo(qual: MedidaDoGaveteiro, texto: &str) -> Result<Medida, ErroEdicao> {
    use crate::{ErroMedida, ler_posicao};
    let mm = ler_posicao(texto).map_err(ErroEdicao::MedidaDigitada)?;
    if mm < 0.0 {
        return Err(ErroEdicao::ConstrucaoInvalida(format!(
            "o {} não pode ser negativo",
            qual.nome()
        )));
    }
    let valor = Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or(ErroEdicao::MedidaDigitada(ErroMedida::Invalida))?;
    medida_valida(qual, valor).map_err(ErroEdicao::ConstrucaoInvalida)?;
    Ok(valor)
}

/// A medida de `qual` vale (a regra do modelo, em frase): não negativa, até o limite, e a
/// altura mínima maior que zero.
pub fn medida_valida(qual: MedidaDoGaveteiro, valor: Medida) -> Result<(), String> {
    if valor.e_negativa() {
        return Err(format!("o {} não pode ser negativo", qual.nome()));
    }
    if valor > MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO {
        return Err(format!(
            "o {} de {valor} passa do máximo de {MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO}",
            qual.nome()
        ));
    }
    if qual == MedidaDoGaveteiro::AlturaMinima && valor <= Medida::ZERO {
        return Err("a altura mínima da caixa precisa ser maior que zero".into());
    }
    Ok(())
}

/// Confere as medidas de uma construção que não dependem do projeto (as regras de
/// [`medida_valida`]); a primeira que falha dá a frase.
pub fn conferir_construcao(c: &ConstrucaoDoGaveteiro) -> Result<(), String> {
    for qual in MedidaDoGaveteiro::TODAS {
        if let Some(v) = qual.sobrescrita(c) {
            medida_valida(qual, v)?;
        }
    }
    Ok(())
}

/// Os campos do painel de uma construção, com os valores efetivos e os do padrão.
pub(crate) fn campos_do_painel(
    construcao: &ConstrucaoDoGaveteiro,
    efetiva: &ConstrucaoEfetiva,
    do_padrao: &ConstrucaoEfetiva,
) -> Vec<CampoDoGaveteiro> {
    MedidaDoGaveteiro::TODAS
        .into_iter()
        .map(|qual| CampoDoGaveteiro {
            qual,
            valor_efetivo: qual.valor_efetivo(efetiva),
            valor_do_padrao: qual.valor_efetivo(do_padrao),
            sobrescrito: qual.sobrescrita(construcao).is_some(),
        })
        .collect()
}

/// A construção `c` com o campo `qual` posto em `valor`; `valor` igual ao do padrão tira a
/// sobrescrita (o campo volta a seguir o padrão do móvel).
pub(crate) fn com_medida(
    c: &ConstrucaoDoGaveteiro,
    qual: MedidaDoGaveteiro,
    valor: Medida,
    do_padrao: &ConstrucaoEfetiva,
) -> ConstrucaoDoGaveteiro {
    let mut nova = *c;
    qual.definir(
        &mut nova,
        (valor != qual.valor_efetivo(do_padrao)).then_some(valor),
    );
    nova
}

/// A construção `c` com o material `qual` posto em `material`; o do trecho tira a sobrescrita.
pub(crate) fn com_material(
    c: &ConstrucaoDoGaveteiro,
    qual: MaterialDaGaveta,
    material: Id<Material>,
    do_padrao: &ConstrucaoEfetiva,
) -> ConstrucaoDoGaveteiro {
    let mut nova = *c;
    qual.definir(
        &mut nova,
        (material != qual.efetivo(do_padrao)).then_some(material),
    );
    nova
}

/// A construção `c` sem a sobrescrita `qual` (ou sem nenhuma, com `None`).
pub(crate) fn sem_sobrescrita(
    c: &ConstrucaoDoGaveteiro,
    qual: Option<QualSobrescrita>,
) -> ConstrucaoDoGaveteiro {
    let mut nova = *c;
    match qual {
        None => nova = ConstrucaoDoGaveteiro::default(),
        Some(QualSobrescrita::Medida(m)) => m.definir(&mut nova, None),
        Some(QualSobrescrita::Material(m)) => m.definir(&mut nova, None),
    }
    nova
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    #[test]
    fn conta_no_gaveteiro() {
        let recuo = MedidaDoGaveteiro::RecuoFrontal;
        let erro = ler_campo(recuo, "18 - 50").unwrap_err();
        assert!(erro.to_string().contains("não pode ser negativo"));
        for texto in ["18 - 18", "-18 + 18", "-0"] {
            assert_eq!(ler_campo(recuo, texto).unwrap(), Medida::ZERO);
        }
        let erro = ler_campo(MedidaDoGaveteiro::AlturaMinima, "18 - 18").unwrap_err();
        assert!(erro.to_string().contains("maior que zero"));
    }

    #[test]
    fn ler_campo_aceita_unidades_e_zero() {
        assert_eq!(
            ler_campo(MedidaDoGaveteiro::RecuoBaixo, "25").unwrap(),
            mm(25)
        );
        assert_eq!(
            ler_campo(MedidaDoGaveteiro::RecuoBaixo, "2,5cm").unwrap(),
            mm(25)
        );
        assert_eq!(
            ler_campo(MedidaDoGaveteiro::RecuoBaixo, "0,025m").unwrap(),
            mm(25)
        );
        assert_eq!(
            ler_campo(MedidaDoGaveteiro::RecuoFrontal, "0").unwrap(),
            Medida::ZERO
        );
        // Arredonda a 0,1 mm.
        assert_eq!(
            ler_campo(MedidaDoGaveteiro::FolgaDoVao, "5,04").unwrap(),
            Medida::de_decimos(50)
        );
    }

    #[test]
    fn ler_campo_recusa_com_frase() {
        let e = ler_campo(MedidaDoGaveteiro::RecuoCima, "-3").unwrap_err();
        assert!(e.to_string().contains("não pode ser negativo"), "{e}");
        let e = ler_campo(MedidaDoGaveteiro::AlturaMinima, "0").unwrap_err();
        assert!(e.to_string().contains("maior que zero"), "{e}");
        let e = ler_campo(MedidaDoGaveteiro::RecuoFrontal, "1,5m").unwrap_err();
        assert!(e.to_string().contains("passa do máximo"), "{e}");
        assert!(ler_campo(MedidaDoGaveteiro::RecuoFrontal, "abc").is_err());
        assert!(ler_campo(MedidaDoGaveteiro::RecuoFrontal, "").is_err());
    }

    #[test]
    fn conferir_construcao_olha_todos_os_campos() {
        assert!(conferir_construcao(&ConstrucaoDoGaveteiro::default()).is_ok());
        let c = ConstrucaoDoGaveteiro {
            folga_entre_frentes: Some(mm(-1)),
            ..Default::default()
        };
        assert!(
            conferir_construcao(&c)
                .unwrap_err()
                .contains("folga entre as frentes")
        );
        let c = ConstrucaoDoGaveteiro {
            altura_minima: Some(Medida::ZERO),
            ..Default::default()
        };
        assert!(conferir_construcao(&c).is_err());
    }

    #[test]
    fn valor_igual_ao_padrao_tira_a_sobrescrita() {
        let padrao = ConstrucaoEfetiva {
            material_caixa: Id::de_uuid(modelo::Uuid::from_u128(1)),
            material_fundo: Id::de_uuid(modelo::Uuid::from_u128(2)),
            recuo_baixo: mm(20),
            recuo_cima: mm(25),
            folga_vao: mm(5),
            altura_minima: mm(60),
            folga_entre_frentes: mm(3),
            recuo_frontal: Medida::ZERO,
        };
        let c = ConstrucaoDoGaveteiro::default();
        let c = com_medida(&c, MedidaDoGaveteiro::RecuoBaixo, mm(30), &padrao);
        assert_eq!(c.recuo_baixo, Some(mm(30)));
        let c = com_medida(&c, MedidaDoGaveteiro::RecuoBaixo, mm(20), &padrao);
        assert!(c.vazia());
        // Material.
        let outro = Id::de_uuid(modelo::Uuid::from_u128(9));
        let c = com_material(&c, MaterialDaGaveta::Caixa, outro, &padrao);
        assert_eq!(c.material_caixa, Some(outro));
        let c = com_material(&c, MaterialDaGaveta::Caixa, padrao.material_caixa, &padrao);
        assert!(c.vazia());
        // Voltar ao padrão: um campo ou tudo.
        let mut c = ConstrucaoDoGaveteiro {
            recuo_cima: Some(mm(30)),
            folga_vao: Some(mm(8)),
            ..Default::default()
        };
        c = sem_sobrescrita(
            &c,
            Some(QualSobrescrita::Medida(MedidaDoGaveteiro::RecuoCima)),
        );
        assert_eq!((c.recuo_cima, c.folga_vao), (None, Some(mm(8))));
        assert!(sem_sobrescrita(&c, None).vazia());
    }
}
