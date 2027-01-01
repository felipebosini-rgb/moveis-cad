//! Os **passes para a IA**: a codificação de cada um (profundidade, normais, ids, máscara,
//! grupos, contornos) e a regra de classificação **travado/livre**. Só contas na CPU; a GPU
//! entrega os valores crus (ver `realista::render::passes`).
//!
//! Este módulo é o **contrato** com o serviço de IA; os formatos estão na especificação
//! (`docs/especificacoes/2026-12-04-render-realista.md`, seção "PR 3").
//!
//! # Formatos (todos do mesmo quadro, da mesma câmera e do mesmo tamanho da imagem final)
//!
//! | Arquivo | PNG | Conteúdo |
//! |---|---|---|
//! | `-albedo.png` | RGB 8 bits sRGB | cor do material **sem luz**, com a textura; fundo branco |
//! | `-profundidade.png` | cinza 16 bits | distância ao plano da câmera em **mm** (1 mm por degrau); 0 = sem geometria; satura em 65534 |
//! | `-normais.png` | RGB 8 bits | normal geométrica no espaço da câmera, `(n + 1) / 2 · 255`; fundo `(128, 128, 255)` |
//! | `-ids.png` | RGB 8 bits | id do objeto em 24 bits: `R + 256 G + 65536 B`; 0 = vazio |
//! | `-grupos.png` | cinza 8 bits (16 bits com mais de 255 grupos) | índice do grupo vezes o passo (20), como o `ids` do protótipo (`conferir.py`/`analisar.py`); 0 = vazio |
//! | `-mascara.png` | cinza 8 bits | 255 = travado, 128 = livre, 0 = vazio (as cores do protótipo) |
//! | `-contornos.png` | cinza 8 bits | 255 onde o objeto ou o material muda para um vizinho; 0 no resto |
//! | `-medidas.json` | JSON | câmera, objetos, grupos e medidas (ver [`super::medidas`]) |

use modelo::{Id, Movel};

use crate::cena::{CenaVista, ObjetoVista, PapelIa, ReferenciaObjeto, TipoIa};

/// Valor do `-profundidade.png` onde não há geometria.
pub const PROFUNDIDADE_VAZIA: u16 = 0;
/// Maior valor de profundidade (65,534 m); uma distância maior satura aqui.
pub const PROFUNDIDADE_MAXIMA: u16 = 65_534;
/// Milímetros por degrau da profundidade.
pub const MM_POR_DEGRAU_DE_PROFUNDIDADE: f64 = 1.0;
/// A cor da normal onde não há geometria: a que olha para a câmera.
pub const NORMAL_VAZIA: [u8; 3] = [128, 128, 255];
/// Cor do fundo do albedo (o do protótipo).
pub const ALBEDO_VAZIO: [u8; 3] = [255, 255, 255];
/// Cinza da máscara: móvel fabricado (a forma, a cor e o veio são nossos; a IA muda só a luz).
pub const MASCARA_TRAVADO: u8 = 255;
/// Cinza da máscara: item livre (a IA pode dar acabamento realista dentro do nosso contorno).
pub const MASCARA_LIVRE: u8 = 128;
/// Cinza da máscara: vazio (sem geometria).
pub const MASCARA_VAZIO: u8 = 0;
/// Cinza do contorno.
pub const CONTORNO: u8 = 255;
/// O passo, em níveis de cinza, entre um grupo e o seguinte em `-grupos.png` (o do protótipo).
pub const PASSO_DO_GRUPO: u32 = 20;

/// Quantos grupos (fora o vazio) cabem em `-grupos.png` com o passo [`PASSO_DO_GRUPO`]
/// (`255 / 20 = 12`); com mais grupos o passo diminui ([`passo_dos_grupos`]).
pub const GRUPOS_COM_PASSO_PADRAO: usize = 12;

/// O maior número de grupos que `-grupos.png` guarda em **8 bits** (cinza 1 a 255, o 0 é o vazio).
/// Com mais grupos o arquivo passa a ser **cinza de 16 bits** com o próprio índice do grupo
/// (passo 1, até 65 535 grupos; o que passar disso satura em 65 535).
pub const MAXIMO_DE_GRUPOS_EM_8_BITS: usize = 255;
/// O maior cinza de `-grupos.png` em 16 bits.
pub const CINZA_MAXIMO_DOS_GRUPOS_16_BITS: u32 = 65_535;

/// Classe de um objeto para a IA.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClasseIa {
    /// Forma, cor e veio são nossos; a IA só muda a luz.
    Travado,
    /// A IA pode dar acabamento realista dentro do nosso contorno.
    Livre,
}

impl ClasseIa {
    pub const fn texto(self) -> &'static str {
        match self {
            ClasseIa::Travado => "travado",
            ClasseIa::Livre => "livre",
        }
    }

    pub const fn cinza_da_mascara(self) -> u8 {
        match self {
            ClasseIa::Travado => MASCARA_TRAVADO,
            ClasseIa::Livre => MASCARA_LIVRE,
        }
    }
}

/// A regra de classificação travado/livre: **o único lugar** onde ela mora. Muda-se aqui (ou se
/// monta uma [`RegrasDeClasse`] diferente) e os passes e o JSON seguem.
///
/// A regra padrão:
///
/// - **Chapa de móvel** (`ReferenciaObjeto::Chapa`, ou um objeto de [`TipoIa::Chapa`]): **travada**.
///   O móvel é o que a marcenaria fabrica; a medida, a cor e o veio não podem mudar.
/// - **Decoração** (`ReferenciaObjeto::Decoracao`, [`TipoIa::Decoracao`]): **livre**. Eletrodoméstico,
///   cuba, torneira... a IA pode dar o acabamento realista dentro do contorno.
/// - **Ambiente** ([`TipoIa::Ambiente`]: parede, piso, teto, azulejo, caixilho): **livre**.
///
/// Um objeto pode ainda ter a classe **forçada** por id (`forcadas`), por exemplo uma peça de
/// decoração que o usuário marcou como travada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegrasDeClasse {
    pub chapa: ClasseIa,
    pub decoracao: ClasseIa,
    pub ambiente: ClasseIa,
    /// Exceções por id de objeto da cena.
    pub forcadas: Vec<(u32, ClasseIa)>,
}

impl Default for RegrasDeClasse {
    fn default() -> Self {
        RegrasDeClasse {
            chapa: ClasseIa::Travado,
            decoracao: ClasseIa::Livre,
            ambiente: ClasseIa::Livre,
            forcadas: Vec::new(),
        }
    }
}

impl RegrasDeClasse {
    /// A classe de um tipo.
    pub fn classe_do_tipo(&self, tipo: TipoIa) -> ClasseIa {
        match tipo {
            TipoIa::Chapa => self.chapa,
            TipoIa::Decoracao => self.decoracao,
            TipoIa::Ambiente => self.ambiente,
        }
    }

    /// A classe de um objeto da cena.
    pub fn classificar(&self, objeto: &ObjetoVista) -> ClasseIa {
        if let Some((_, c)) = self.forcadas.iter().find(|(id, _)| *id == objeto.id) {
            return *c;
        }
        self.classe_do_tipo(tipo_do_objeto(objeto))
    }
}

/// O tipo de um objeto: o do papel, ou o que a referência diz (chapa = [`TipoIa::Chapa`],
/// decoração = [`TipoIa::Decoracao`]).
pub fn tipo_do_objeto(objeto: &ObjetoVista) -> TipoIa {
    match &objeto.papel {
        Some(p) => p.tipo,
        None => match objeto.referencia {
            // A ferragem de móvel (o tubo do cabideiro) é peça do móvel, travada como a chapa.
            // O modelo livre é modelagem do usuário: trava forma e material, como o móvel.
            ReferenciaObjeto::Chapa { .. }
            | ReferenciaObjeto::Ferragem { .. }
            | ReferenciaObjeto::FerragemDesenhada { .. }
            | ReferenciaObjeto::ModeloLivre { .. }
            | ReferenciaObjeto::Bancada { .. } => TipoIa::Chapa,
            ReferenciaObjeto::Decoracao { .. } => TipoIa::Decoracao,
            ReferenciaObjeto::Parede { .. }
            | ReferenciaObjeto::Abertura { .. }
            | ReferenciaObjeto::Pilar { .. }
            | ReferenciaObjeto::Viga { .. }
            | ReferenciaObjeto::Laje { .. }
            | ReferenciaObjeto::Cobertura { .. }
            | ReferenciaObjeto::Piso { .. }
            | ReferenciaObjeto::Forro { .. }
            | ReferenciaObjeto::Ponto { .. }
            | ReferenciaObjeto::Escada { .. } => TipoIa::Ambiente,
        },
    }
}

/// A **chave** do grupo de um objeto: o que decide quais objetos formam um grupo. Nunca é o nome
/// de exibição: dois objetos de mesmo nome (duas cadeiras, uma decoração com o nome de um móvel)
/// só caem no mesmo grupo se a cena disser isso de forma explícita ([`PapelIa::grupo`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChaveDoGrupo {
    /// O rótulo do papel ([`PapelIa::grupo`]): quem define o papel responde por ele ser único por
    /// entidade (o `CenaVista::montar` dá um rótulo próprio a cada móvel e a cada decoração).
    /// Objetos com o mesmo rótulo explícito formam um grupo (por exemplo, as peças de uma geladeira).
    Rotulo(String),
    /// Chapa sem papel: um grupo por móvel.
    Movel(Id<Movel>),
    /// Decoração sem papel: um grupo por objeto.
    Objeto(u32),
}

/// A chave do grupo de um objeto (ver [`ChaveDoGrupo`]).
pub fn chave_do_grupo(objeto: &ObjetoVista) -> ChaveDoGrupo {
    match (&objeto.papel, &objeto.referencia) {
        (Some(PapelIa { grupo, .. }), _) => ChaveDoGrupo::Rotulo(grupo.clone()),
        (
            None,
            ReferenciaObjeto::Chapa { movel, .. }
            | ReferenciaObjeto::Ferragem { movel, .. }
            | ReferenciaObjeto::FerragemDesenhada { movel, .. }
            | ReferenciaObjeto::Bancada { movel },
        ) => ChaveDoGrupo::Movel(*movel),
        (
            None,
            ReferenciaObjeto::Decoracao { .. }
            | ReferenciaObjeto::ModeloLivre { .. }
            | ReferenciaObjeto::Parede { .. }
            | ReferenciaObjeto::Abertura { .. }
            | ReferenciaObjeto::Pilar { .. }
            | ReferenciaObjeto::Viga { .. }
            | ReferenciaObjeto::Laje { .. }
            | ReferenciaObjeto::Cobertura { .. }
            | ReferenciaObjeto::Piso { .. }
            | ReferenciaObjeto::Forro { .. }
            | ReferenciaObjeto::Ponto { .. }
            | ReferenciaObjeto::Escada { .. },
        ) => ChaveDoGrupo::Objeto(objeto.id),
    }
}

/// O texto base do rótulo de um grupo sem rótulo explícito: o nome do objeto (`Móvel` para uma
/// chapa solta, `Objeto` para um nome vazio). Quem monta os rótulos acrescenta " (2)", " (3)"... aos
/// repetidos.
pub fn rotulo_base(objeto: &ObjetoVista) -> String {
    let nome = objeto.nome.trim();
    match (&objeto.referencia, nome.is_empty()) {
        (ReferenciaObjeto::Chapa { .. }, _) => "Móvel".to_string(),
        (_, true) => "Objeto".to_string(),
        (_, false) => nome.to_string(),
    }
}

/// O texto do tipo no JSON: `chapa`, `decoracao` ou `ambiente`.
pub const fn texto_do_tipo(tipo: TipoIa) -> &'static str {
    match tipo {
        TipoIa::Chapa => "chapa",
        TipoIa::Decoracao => "decoracao",
        TipoIa::Ambiente => "ambiente",
    }
}

/// Codifica a distância ao plano da câmera (mm) em 16 bits: 0 = sem geometria (valor não finito
/// ou não positivo), senão `round(z)` limitado a `1..=65534`.
pub fn codificar_profundidade(z_mm: f64) -> u16 {
    if !z_mm.is_finite() || z_mm <= 0.0 {
        return PROFUNDIDADE_VAZIA;
    }
    (z_mm / MM_POR_DEGRAU_DE_PROFUNDIDADE)
        .round()
        .clamp(1.0, f64::from(PROFUNDIDADE_MAXIMA)) as u16
}

/// A distância (mm) de um valor de profundidade; `None` para o vazio.
pub fn decodificar_profundidade(v: u16) -> Option<f64> {
    (v != PROFUNDIDADE_VAZIA).then(|| f64::from(v) * MM_POR_DEGRAU_DE_PROFUNDIDADE)
}

/// Codifica uma normal no espaço da câmera (x para a direita da imagem, y para cima, z para a
/// câmera) em RGB de 8 bits: `round((n + 1) / 2 · 255)`. A entrada é normalizada; um vetor nulo ou
/// não finito dá [`NORMAL_VAZIA`].
pub fn codificar_normal(n: [f64; 3]) -> [u8; 3] {
    let c = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !c.is_finite() || c < 1e-12 {
        return NORMAL_VAZIA;
    }
    let f = |v: f64| ((v / c * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
    [f(n[0]), f(n[1]), f(n[2])]
}

/// A normal (aproximada, com o erro do 8 bits) de uma cor de [`codificar_normal`].
pub fn decodificar_normal(c: [u8; 3]) -> [f64; 3] {
    let f = |v: u8| f64::from(v) / 255.0 * 2.0 - 1.0;
    [f(c[0]), f(c[1]), f(c[2])]
}

/// O id de objeto em 3 bytes (`R` o menos significativo). Ids acima de 24 bits (mais de 16 milhões
/// de objetos) saturam.
pub fn codificar_id(id: u32) -> [u8; 3] {
    let id = id.min(0x00FF_FFFF);
    [id as u8, (id >> 8) as u8, (id >> 16) as u8]
}

pub fn decodificar_id(c: [u8; 3]) -> u32 {
    u32::from(c[0]) | u32::from(c[1]) << 8 | u32::from(c[2]) << 16
}

/// O passo do cinza dos grupos para `n_grupos` grupos (fora o vazio): 20 até 12 grupos, depois
/// `255 / n` até 255 grupos (o passo chega a 1) e, com mais de 255, o passo 1 num PNG de 16 bits
/// ([`grupos_em_16_bits`]).
pub fn passo_dos_grupos(n_grupos: usize) -> u32 {
    if n_grupos <= GRUPOS_COM_PASSO_PADRAO {
        PASSO_DO_GRUPO
    } else {
        (255 / n_grupos as u32).max(1)
    }
}

/// `-grupos.png` precisa de 16 bits (mais de [`MAXIMO_DE_GRUPOS_EM_8_BITS`] grupos): em 8 bits o
/// cinza saturaria em 255 e dois grupos ficariam com a mesma cor.
pub fn grupos_em_16_bits(n_grupos: usize) -> bool {
    n_grupos > MAXIMO_DE_GRUPOS_EM_8_BITS
}

/// As classes por id (índice = id; o 0 é o vazio) na ordem da cena.
pub fn classes_por_id(cena: &CenaVista, regras: &RegrasDeClasse) -> Vec<Option<ClasseIa>> {
    let mut v = vec![None; cena.objetos.len() + 1];
    for o in &cena.objetos {
        if let Some(c) = v.get_mut(o.id as usize) {
            *c = Some(regras.classificar(o));
        }
    }
    v
}

/// A máscara travado/livre: por pixel, 255 se o objeto é travado, 128 se livre, 0 se não há
/// objeto. `classes[id]` = a classe do id (id fora da tabela = vazio).
pub fn mascara(ids: &[u32], classes: &[Option<ClasseIa>]) -> Vec<u8> {
    ids.iter()
        .map(|&id| {
            if id == 0 {
                MASCARA_VAZIO
            } else {
                classes
                    .get(id as usize)
                    .copied()
                    .flatten()
                    .map_or(MASCARA_VAZIO, ClasseIa::cinza_da_mascara)
            }
        })
        .collect()
}

/// A imagem de grupos: o cinza `índice · passo` de cada pixel (`grupo_do_id[id]` = índice do grupo,
/// a partir de 1; 0 = vazio), em 8 bits (satura em 255) ou, com `em_16_bits`, em 16 bits (satura
/// em 65 535). Os valores cabem em `u8` quando `em_16_bits` é falso.
pub fn imagem_de_grupos(
    ids: &[u32],
    grupo_do_id: &[u32],
    passo: u32,
    em_16_bits: bool,
) -> Vec<u16> {
    let maximo = if em_16_bits {
        CINZA_MAXIMO_DOS_GRUPOS_16_BITS
    } else {
        255
    };
    ids.iter()
        .map(|&id| {
            let g = if id == 0 {
                0
            } else {
                grupo_do_id.get(id as usize).copied().unwrap_or(0)
            };
            (g.saturating_mul(passo)).min(maximo) as u16
        })
        .collect()
}

/// Os contornos: 255 no pixel cujo vizinho (de 4) tem outro objeto **ou** outro material; 0 no
/// resto. Os dois lados da fronteira são marcados (a linha tem 2 pixels de largura, como o gradiente
/// morfológico 3x3 que o protótipo usa). A borda da imagem não conta como fronteira. `materiais`
/// vazio ignora o material.
pub fn contornos(ids: &[u32], materiais: &[u16], largura: u32, altura: u32) -> Vec<u8> {
    let (l, a) = (largura as usize, altura as usize);
    let mut saida = vec![0u8; l * a];
    let com_material = materiais.len() == ids.len();
    let diferente =
        |i: usize, j: usize| ids[i] != ids[j] || (com_material && materiais[i] != materiais[j]);
    for y in 0..a {
        for x in 0..l {
            let i = y * l + x;
            if x + 1 < l && diferente(i, i + 1) {
                saida[i] = CONTORNO;
                saida[i + 1] = CONTORNO;
            }
            if y + 1 < a && diferente(i, i + l) {
                saida[i] = CONTORNO;
                saida[i + l] = CONTORNO;
            }
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::MalhaMundo;
    use modelo::Id;

    #[test]
    fn profundidade_vai_a_16_bits_com_1_mm_por_degrau() {
        assert_eq!(codificar_profundidade(0.0), PROFUNDIDADE_VAZIA);
        assert_eq!(codificar_profundidade(-5.0), PROFUNDIDADE_VAZIA);
        assert_eq!(codificar_profundidade(f64::NAN), PROFUNDIDADE_VAZIA);
        assert_eq!(codificar_profundidade(f64::INFINITY), PROFUNDIDADE_VAZIA);
        assert_eq!(
            codificar_profundidade(0.4),
            1,
            "perto demais satura em 1, não vira vazio"
        );
        assert_eq!(codificar_profundidade(1500.4), 1500);
        assert_eq!(codificar_profundidade(1500.6), 1501);
        assert_eq!(codificar_profundidade(3000.0), 3000);
        assert_eq!(codificar_profundidade(70_000.0), PROFUNDIDADE_MAXIMA);
        assert_eq!(decodificar_profundidade(0), None);
        assert_eq!(decodificar_profundidade(2345), Some(2345.0));
        // Ida e volta: o erro é no máximo meio degrau.
        for z in [1.0, 17.3, 999.5, 4321.9, 65_000.0] {
            let v = decodificar_profundidade(codificar_profundidade(z)).unwrap();
            assert!((v - z).abs() <= 0.5 + 1e-9, "{z} -> {v}");
        }
    }

    #[test]
    fn normais_codificam_por_n_mais_1_sobre_2() {
        // Para a câmera: azul puro.
        assert_eq!(codificar_normal([0.0, 0.0, 1.0]), [128, 128, 255]);
        assert_eq!(codificar_normal([0.0, 0.0, 1.0]), NORMAL_VAZIA);
        assert_eq!(codificar_normal([1.0, 0.0, 0.0]), [255, 128, 128]);
        assert_eq!(codificar_normal([-1.0, 0.0, 0.0]), [0, 128, 128]);
        assert_eq!(codificar_normal([0.0, 1.0, 0.0]), [128, 255, 128]);
        // Entrada não normalizada é normalizada; nula e NaN dão o vazio.
        assert_eq!(codificar_normal([0.0, 0.0, 7.0]), [128, 128, 255]);
        assert_eq!(codificar_normal([0.0; 3]), NORMAL_VAZIA);
        assert_eq!(codificar_normal([f64::NAN, 0.0, 1.0]), NORMAL_VAZIA);
        // Ida e volta com o erro do 8 bits.
        let n: [f64; 3] = [0.3, -0.5, 0.8124];
        let c = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let d = decodificar_normal(codificar_normal(n));
        for k in 0..3 {
            assert!(
                (d[k] - n[k] / c).abs() < 0.005,
                "{k}: {} {}",
                d[k],
                n[k] / c
            );
        }
    }

    #[test]
    fn ids_ocupam_24_bits_com_o_r_menos_significativo() {
        assert_eq!(codificar_id(0), [0, 0, 0]);
        assert_eq!(codificar_id(1), [1, 0, 0]);
        assert_eq!(codificar_id(256), [0, 1, 0]);
        assert_eq!(codificar_id(65_537), [1, 0, 1]);
        for id in [0u32, 1, 67, 255, 256, 70_000, 0x00FF_FFFF] {
            assert_eq!(decodificar_id(codificar_id(id)), id);
        }
        // Acima de 24 bits satura, sem voltar para 0.
        assert_eq!(decodificar_id(codificar_id(0x0200_0000)), 0x00FF_FFFF);
    }

    fn objeto(id: u32, referencia: ReferenciaObjeto, papel: Option<PapelIa>) -> ObjetoVista {
        ObjetoVista {
            id,
            referencia,
            nome: format!("obj{id}"),
            malha: MalhaMundo::default(),
            caixa: crate::matematica::Caixa3::VAZIA,
            papel,
            dimensoes_mm: None,
            portadora: None,
            instancia: None,
            soltas: Vec::new(),
            afastamento_do_desenho_mm: 0.0,
            esmaecido: false,
            grupos_internos: Vec::new(),
            pecas: std::sync::Arc::default(),
        }
    }

    fn chapa_ref() -> ReferenciaObjeto {
        ReferenciaObjeto::Chapa {
            chapa: Id::novo(),
            movel: Id::novo(),
        }
    }

    fn decoracao_ref() -> ReferenciaObjeto {
        ReferenciaObjeto::Decoracao { malha: Id::novo() }
    }

    #[test]
    fn a_regra_padrao_trava_a_chapa_e_libera_o_resto() {
        let r = RegrasDeClasse::default();
        assert_eq!(
            r.classificar(&objeto(1, chapa_ref(), None)),
            ClasseIa::Travado
        );
        assert_eq!(
            r.classificar(&objeto(2, decoracao_ref(), None)),
            ClasseIa::Livre
        );
        // O papel manda no tipo: uma "decoração" que é peça de móvel é travada; uma chapa que é
        // parede é livre.
        let peca = Some(PapelIa {
            grupo: "Balcão".into(),
            tipo: TipoIa::Chapa,
        });
        let amb = Some(PapelIa {
            grupo: "Parede".into(),
            tipo: TipoIa::Ambiente,
        });
        assert_eq!(
            r.classificar(&objeto(3, decoracao_ref(), peca)),
            ClasseIa::Travado
        );
        assert_eq!(r.classificar(&objeto(4, chapa_ref(), amb)), ClasseIa::Livre);
    }

    #[test]
    fn o_ponto_unico_muda_a_classificacao_inteira_e_por_id() {
        // Mudar a regra de uma categoria muda todas as dela...
        let todas_livres = RegrasDeClasse {
            chapa: ClasseIa::Livre,
            ..RegrasDeClasse::default()
        };
        assert_eq!(
            todas_livres.classificar(&objeto(1, chapa_ref(), None)),
            ClasseIa::Livre
        );
        // ...e a exceção por id vale sobre a regra.
        let forcada = RegrasDeClasse {
            forcadas: vec![(2, ClasseIa::Travado)],
            ..RegrasDeClasse::default()
        };
        assert_eq!(
            forcada.classificar(&objeto(2, decoracao_ref(), None)),
            ClasseIa::Travado
        );
        assert_eq!(
            forcada.classificar(&objeto(3, decoracao_ref(), None)),
            ClasseIa::Livre
        );
    }

    #[test]
    fn grupo_e_tipo_sem_papel_vem_da_referencia() {
        let c = objeto(1, chapa_ref(), None);
        let d = objeto(2, decoracao_ref(), None);
        assert_eq!(tipo_do_objeto(&c), TipoIa::Chapa);
        assert_eq!(tipo_do_objeto(&d), TipoIa::Decoracao);
        assert_eq!(rotulo_base(&c), "Móvel");
        assert_eq!(rotulo_base(&d), "obj2");
        // A chave de um objeto sem papel é a do móvel (chapa) ou a do próprio objeto (decoração),
        // nunca o nome.
        assert!(matches!(chave_do_grupo(&c), ChaveDoGrupo::Movel(_)));
        assert_eq!(chave_do_grupo(&d), ChaveDoGrupo::Objeto(2));
        assert_eq!(texto_do_tipo(TipoIa::Ambiente), "ambiente");
    }

    #[test]
    fn a_mascara_usa_as_cores_do_prototipo() {
        let classes = vec![None, Some(ClasseIa::Travado), Some(ClasseIa::Livre)];
        let m = mascara(&[0, 1, 2, 2, 1, 9], &classes);
        assert_eq!(m, [0, 255, 128, 128, 255, 0]);
        assert_eq!(
            (MASCARA_TRAVADO, MASCARA_LIVRE, MASCARA_VAZIO),
            (255, 128, 0)
        );
    }

    #[test]
    fn os_grupos_seguem_o_passo_de_20_do_prototipo() {
        let grupo_do_id = vec![0, 1, 1, 12];
        assert_eq!(
            imagem_de_grupos(&[0, 1, 2, 3, 9], &grupo_do_id, 20, false),
            [0, 20, 20, 240, 0]
        );
        assert_eq!(passo_dos_grupos(12), 20);
        assert_eq!(passo_dos_grupos(13), 19);
        assert_eq!(passo_dos_grupos(100), 2);
        assert_eq!(passo_dos_grupos(255), 1);
        assert_eq!(passo_dos_grupos(1000), 1);
        // Com o passo reduzido o último grupo ainda cabe em 255, até o grupo 255.
        for n in 13..=255usize {
            assert!(n as u32 * passo_dos_grupos(n) <= 255, "{n} grupos");
        }
        assert!(!grupos_em_16_bits(255));
        assert!(grupos_em_16_bits(256));
    }

    /// Mais de 255 grupos: em 8 bits o 256 e o 300 saturariam em 255 (a mesma cor); em 16 bits cada
    /// grupo tem o próprio índice.
    #[test]
    fn com_mais_de_255_grupos_o_cinza_vai_para_16_bits_sem_colidir() {
        let grupo_do_id: Vec<u32> = (0..=400).collect(); // o id n é do grupo n
        let ids = [0, 1, 255, 256, 300, 400];
        let oito = imagem_de_grupos(&ids, &grupo_do_id, 1, false);
        assert_eq!(oito, [0, 1, 255, 255, 255, 255], "satura em 8 bits");
        let dezesseis = imagem_de_grupos(&ids, &grupo_do_id, 1, true);
        assert_eq!(dezesseis, [0, 1, 255, 256, 300, 400]);
        // Ainda satura (no máximo de 16 bits) em vez de dar a volta.
        assert_eq!(imagem_de_grupos(&[1], &[0, 70_000], 1, true), [65_535]);
    }

    #[test]
    fn contornos_marcam_os_dois_lados_da_fronteira() {
        // 4 x 2: objeto 1 à esquerda, 2 à direita.
        let ids = [1, 1, 2, 2, 1, 1, 2, 2];
        let c = contornos(&ids, &[], 4, 2);
        assert_eq!(c, [0, 255, 255, 0, 0, 255, 255, 0]);
        // Mesmo objeto, outro material: também é fronteira.
        let c = contornos(&[1, 1, 1, 1], &[5, 5, 6, 6], 4, 1);
        assert_eq!(c, [0, 255, 255, 0]);
        // Sem diferença nenhuma, sem contorno, e a borda da imagem não conta.
        assert!(contornos(&[3; 6], &[7; 6], 3, 2).iter().all(|&v| v == 0));
    }
}
