//! Tabelas de penas (etapa 6B, parte 1): como cada traço do desenho sai no papel, no estilo das
//! tabelas `.ctb` do AutoCAD (estilos de plotagem por cor).
//!
//! Uma [`TabelaDePenas`] tem **uma [`Pena`] por cor ACI de 1 a 255**. A pena diz, para os traços
//! daquela cor: a **cor de saída** ([`CorDaPena`]: a do objeto ou uma fixa, em geral preto), a
//! **espessura** em mm de papel ([`EspessuraDaPena`]: a do objeto, a do objeto arredondada para a
//! série da ABNT, ou um valor fixo) e a **intensidade** em % (a retícula do `.ctb`: 100 é a cor
//! cheia; menos que isso mistura com o branco do papel).
//!
//! # Como o PDF (e a tela) usam
//!
//! A exibição já entrega cada traço com a cor efetiva ([`CorExibicao`]: índice ACI, ou 0 e o RGB
//! quando é cor verdadeira) e a espessura efetiva em centésimos de mm. [`TabelaDePenas::aplicar`]
//! recebe esses dois e devolve um [`TracoDeSaida`]: RGB de saída, espessura em mm de papel e
//! intensidade. [`TracoDeSaida::rgb_com_intensidade`] dá o RGB já misturado com o branco, para
//! quem não tem retícula. Para achar a tabela de uma prancha, [`resolver_tabela`] lê
//! `Prancha::tabela_de_penas` (o nome) contra as tabelas prontas e as da empresa.
//!
//! ```
//! use cad2d::exibicao::CorExibicao;
//! use cad2d::penas::{resolver_tabela, NOME_ABNT};
//!
//! let resolvida = resolver_tabela(Some(NOME_ABNT), &[]);
//! // Parede (ACI 7, 0,50 mm): sai preta, na espessura da série ABNT.
//! let traco = resolvida.tabela.aplicar(CorExibicao::de_aci(7), 50);
//! assert_eq!(traco.rgb, 0x000000);
//! assert_eq!(traco.espessura_mm, 0.50);
//! ```
//!
//! # Decisões
//!
//! - **Mora no `cad2d`, não no `modelo`.** A prancha grava só o **nome** da tabela
//!   (`Prancha::tabela_de_penas`, já no `.axarq` v4); as tabelas da empresa são configuração da
//!   empresa (como os perfis de saída e os padrões das chapas, que ficam em pasta própria, fora do
//!   projeto), não dado do projeto. Assim o formato do `.axarq` não muda (a versão continua a
//!   mesma) e a tabela serve a vários projetos. A estrutura é `serde`, para a empresa gravar as
//!   suas em JSON quando a tela de configuração existir (6C).
//! - **Ponta e canto redondos**, sempre ([`PONTA_REDONDA`], [`CANTO_REDONDO`]): não são campos
//!   da pena (o `.ctb` tem `end_style` e `join_style`, que a leitura ignora e registra no
//!   relatório); quem desenha o PDF usa as constantes.
//! - **Espessura zero sai com 0,05 mm** ([`ESPESSURA_MINIMA_MM`]), a linha mais fina visível;
//!   qualquer espessura de saída fica entre 0,05 e 25 mm ([`ESPESSURA_MAXIMA_MM`]). As espessuras
//!   especiais do DXF (por camada, por bloco, padrão) **já foram resolvidas pela exibição**
//!   (`Primitiva::espessura` nunca é negativa: ver `montador::resolver`); se mesmo assim chegar
//!   uma negativa (quem montou a primitiva à mão), vale a padrão de 0,25 mm.
//! - **Cor 7 do objeto sai preta.** No AutoCAD a cor 7 é "branco ou preto, conforme o fundo" e
//!   no papel branco sai preta; a paleta da exibição a dá como branco (`0xFFFFFF`). Com a pena
//!   "cor do objeto", o traço de cor ACI 7 sai preto. Cor verdadeira branca e a ACI 255 saem
//!   como são (brancas).
//! - **Cor verdadeira usa a pena do ACI mais próximo** (distância no RGB; empate, o menor
//!   índice), como o AutoCAD faz com cor verdadeira numa tabela por cor. [CONFERIR no AutoCAD
//!   do Felipe: tabela por cor com um objeto de cor verdadeira.]
//! - **Validação** ([`TabelaDePenas::validar`]): 255 penas; nome e descrição de tamanho limitado;
//!   cor fixa com 24 bits; espessura fixa finita entre 0 e 25 mm; intensidade de 0 a 100. Uma
//!   tabela que não passa não é usada por [`resolver_tabela`].
//! - **A espessura "do objeto na série ABNT"** ([`EspessuraDaPena::DoObjetoNaSerieAbnt`]) existe
//!   por causa da tabela "Axiordos ABNT": ver [`prontas`].
//!
//! O módulo [`ctb`] lê arquivos `.ctb` do AutoCAD e os converte para estas tabelas.

pub mod ctb;
pub mod prontas;
mod resolucao;

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::exibicao::{CorExibicao, rgb_do_aci};

pub use ctb::{ErroCtb, LeituraCtb, RelatorioDaLeitura, ler_ctb};
pub use prontas::{
    NOME_ABNT, NOME_CORES_DO_DESENHO, NOME_MONOCROMATICA, SERIE_ABNT_NBR_8403_MM, e_tabela_pronta,
    tabelas_prontas,
};
pub use resolucao::{
    ErroDasTabelasDaEmpresa, MAX_TABELAS_DA_EMPRESA, OrigemDaTabela, TabelaResolvida,
    TabelasDaEmpresa, resolver_tabela, tabela_padrao,
};

/// Quantas penas tem uma tabela: uma por cor ACI de 1 a 255.
pub const NUMERO_DE_PENAS: usize = 255;

/// A espessura mínima de saída, em mm de papel: a linha mais fina visível. Espessura zero (e
/// qualquer valor menor que esse) sai com ela.
pub const ESPESSURA_MINIMA_MM: f64 = 0.05;

/// A espessura máxima aceita numa pena e a máxima de saída, em mm de papel.
pub const ESPESSURA_MAXIMA_MM: f64 = 25.0;

/// A espessura de saída quando o traço chega sem espessura utilizável (negativa): 0,25 mm, a
/// mesma padrão da exibição.
pub const ESPESSURA_PADRAO_MM: f64 = 0.25;

/// Todo traço sai com a ponta redonda (o PDF usa).
pub const PONTA_REDONDA: bool = true;

/// Todo traço sai com o canto (a junção) redondo (o PDF usa).
pub const CANTO_REDONDO: bool = true;

/// Máximo de caracteres da descrição de uma tabela.
pub const MAX_CARACTERES_DA_DESCRICAO: usize = 1_000;

/// De que cor sai o traço.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorDaPena {
    /// A cor do objeto (a da exibição); a cor ACI 7 sai preta (ver o módulo).
    DoObjeto,
    /// Uma cor fixa, `0xRRGGBB` (preto é `0x000000`, [`CorDaPena::PRETO`]).
    Fixa(u32),
}

impl CorDaPena {
    /// Preto.
    pub const PRETO: CorDaPena = CorDaPena::Fixa(0x000000);
}

/// Com que espessura sai o traço.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EspessuraDaPena {
    /// A espessura do objeto (já resolvida pela exibição).
    DoObjeto,
    /// A espessura do objeto arredondada para o valor mais próximo da série da NBR 8403
    /// ([`SERIE_ABNT_NBR_8403_MM`]); espessura zero continua a mais fina visível.
    DoObjetoNaSerieAbnt,
    /// Um valor fixo, em mm de papel (de 0 a 25).
    Mm(f64),
}

/// Uma pena: como saem os traços de uma cor ACI.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pena {
    pub cor: CorDaPena,
    pub espessura: EspessuraDaPena,
    /// Retícula, de 0 a 100 (%): 100 é a cor cheia; menos mistura com o branco do papel; 0 sai
    /// branco (invisível).
    pub intensidade: u8,
}

impl Pena {
    /// A pena que não muda nada: cor e espessura do objeto, intensidade cheia.
    pub const DO_OBJETO: Pena = Pena {
        cor: CorDaPena::DoObjeto,
        espessura: EspessuraDaPena::DoObjeto,
        intensidade: 100,
    };
}

impl Default for Pena {
    fn default() -> Self {
        Pena::DO_OBJETO
    }
}

/// Por que uma tabela não vale. A mensagem (`Display`) é em português; `aci` é a cor da pena
/// (1 a 255).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ErroDaTabela {
    NomeVazio,
    NomeLongo {
        maximo: usize,
    },
    NomeComCaractereDeControle,
    DescricaoLonga {
        maximo: usize,
    },
    /// A tabela não tem exatamente 255 penas.
    NumeroDePenas {
        achado: usize,
    },
    /// Cor fixa que não cabe em 24 bits.
    CorForaDoRgb {
        aci: usize,
        valor: u32,
    },
    /// Espessura fixa não finita, negativa ou acima de 25 mm.
    EspessuraInvalida {
        aci: usize,
        valor: f64,
    },
    /// Intensidade acima de 100.
    IntensidadeInvalida {
        aci: usize,
        valor: u8,
    },
}

impl fmt::Display for ErroDaTabela {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDaTabela::NomeVazio => write!(f, "a tabela de penas precisa de um nome"),
            ErroDaTabela::NomeLongo { maximo } => {
                write!(f, "o nome da tabela passa de {maximo} caracteres")
            }
            ErroDaTabela::NomeComCaractereDeControle => {
                write!(f, "o nome da tabela tem caractere de controle")
            }
            ErroDaTabela::DescricaoLonga { maximo } => {
                write!(f, "a descrição da tabela passa de {maximo} caracteres")
            }
            ErroDaTabela::NumeroDePenas { achado } => write!(
                f,
                "a tabela tem {achado} penas; precisa ter {NUMERO_DE_PENAS} (uma por cor de 1 a 255)"
            ),
            ErroDaTabela::CorForaDoRgb { aci, valor } => {
                write!(f, "pena {aci}: a cor {valor:#X} não cabe em 24 bits")
            }
            ErroDaTabela::EspessuraInvalida { aci, valor } => write!(
                f,
                "pena {aci}: espessura {valor} fora do permitido (de 0 a {ESPESSURA_MAXIMA_MM} mm)"
            ),
            ErroDaTabela::IntensidadeInvalida { aci, valor } => {
                write!(f, "pena {aci}: intensidade {valor} fora de 0 a 100")
            }
        }
    }
}

impl std::error::Error for ErroDaTabela {}

/// Uma tabela de penas: as 255 penas e o nome pelo qual a prancha a escolhe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabelaDePenas {
    pub nome: String,
    #[serde(default)]
    pub descricao: String,
    /// A pena de cada cor ACI: `penas[0]` é a cor 1, `penas[254]` a cor 255. Uma tabela válida
    /// tem exatamente [`NUMERO_DE_PENAS`].
    pub penas: Vec<Pena>,
}

/// O traço depois da tabela: o que o PDF (ou a tela de prévia) desenha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracoDeSaida {
    /// A cor de saída `0xRRGGBB`, **sem** a retícula (a cor cheia da pena).
    pub rgb: u32,
    /// A espessura em mm de papel, entre [`ESPESSURA_MINIMA_MM`] e [`ESPESSURA_MAXIMA_MM`].
    pub espessura_mm: f64,
    /// A intensidade (retícula) de 0 a 100.
    pub intensidade: u8,
    /// A cor ACI (1 a 255) cuja pena foi usada (a mais próxima, se o traço era de cor verdadeira).
    pub aci_da_pena: i32,
}

impl TracoDeSaida {
    /// A cor com a retícula aplicada: mistura com o branco do papel, canal a canal
    /// (`c + (255 - c) * (100 - intensidade) / 100`, arredondado para o mais próximo). Intensidade 100 devolve [`rgb`](Self::rgb).
    pub fn rgb_com_intensidade(&self) -> u32 {
        misturar_com_branco(self.rgb, self.intensidade)
    }

    /// Sai alguma tinta? (Intensidade zero sai branco: o PDF pode nem desenhar o traço.)
    pub fn visivel(&self) -> bool {
        self.intensidade > 0
    }
}

/// Mistura `rgb` com o branco: `intensidade` 100 é a cor cheia, 0 é branco. Acima de 100 vale 100.
pub fn misturar_com_branco(rgb: u32, intensidade: u8) -> u32 {
    let i = u32::from(intensidade.min(100));
    let canal = |c: u32| (c * 100 + (255 - c) * (100 - i) + 50) / 100;
    let r = canal((rgb >> 16) & 0xFF);
    let g = canal((rgb >> 8) & 0xFF);
    let b = canal(rgb & 0xFF);
    (r << 16) | (g << 8) | b
}

/// O índice ACI (1 a 255) cuja cor da paleta é a mais próxima de `rgb` (distância euclidiana no
/// RGB; empate, o menor índice).
pub fn aci_mais_proximo(rgb: u32) -> i32 {
    let (r, g, b) = (
        ((rgb >> 16) & 0xFF) as i32,
        ((rgb >> 8) & 0xFF) as i32,
        (rgb & 0xFF) as i32,
    );
    let mut melhor = 1;
    let mut menor = i32::MAX;
    for aci in 1..=255 {
        let c = rgb_do_aci(aci);
        let dr = r - ((c >> 16) & 0xFF) as i32;
        let dg = g - ((c >> 8) & 0xFF) as i32;
        let db = b - (c & 0xFF) as i32;
        let d = dr * dr + dg * dg + db * db;
        if d < menor {
            menor = d;
            melhor = aci;
            if d == 0 {
                break;
            }
        }
    }
    melhor
}

/// O valor da série da NBR 8403 mais próximo de `centesimos` (centésimos de mm; empate, o mais
/// fino). A conta é em inteiros para o empate ser exato (0,30 mm fica a 0,05 de 0,25 e de 0,35).
fn na_serie_abnt(centesimos: i32) -> f64 {
    let mut melhor = 0;
    let mut menor = i64::MAX;
    for (i, &v) in SERIE_ABNT_NBR_8403_MM.iter().enumerate() {
        let d = (i64::from(centesimos) - (v * 100.0).round() as i64).abs();
        if d < menor {
            menor = d;
            melhor = i;
        }
    }
    SERIE_ABNT_NBR_8403_MM[melhor]
}

impl TabelaDePenas {
    /// Tabela em que todas as 255 penas são `pena`.
    pub fn uniforme(nome: impl Into<String>, descricao: impl Into<String>, pena: Pena) -> Self {
        TabelaDePenas {
            nome: nome.into(),
            descricao: descricao.into(),
            penas: vec![pena; NUMERO_DE_PENAS],
        }
    }

    /// A pena da cor ACI `aci` (fora de 1 a 255 vale a mais próxima). Numa tabela com menos de
    /// 255 penas (que não passou por [`validar`](Self::validar)) falta pena: vale
    /// [`Pena::DO_OBJETO`]; nunca entra em pânico.
    pub fn pena_do_aci(&self, aci: i32) -> &Pena {
        static DO_OBJETO: Pena = Pena::DO_OBJETO;
        let i = (aci.clamp(1, 255) - 1) as usize;
        self.penas.get(i).unwrap_or(&DO_OBJETO)
    }

    /// Confere a tabela (a primeira falha). Ver "Validação" no módulo.
    pub fn validar(&self) -> Result<(), ErroDaTabela> {
        use crate::penas::ErroDaTabela as E;
        if self.nome.trim().is_empty() {
            return Err(E::NomeVazio);
        }
        let maximo = modelo::MAX_CARACTERES_DO_NOME;
        if self.nome.chars().count() > maximo {
            return Err(E::NomeLongo { maximo });
        }
        if self.nome.chars().any(char::is_control) {
            return Err(E::NomeComCaractereDeControle);
        }
        if self.descricao.chars().count() > MAX_CARACTERES_DA_DESCRICAO {
            return Err(E::DescricaoLonga {
                maximo: MAX_CARACTERES_DA_DESCRICAO,
            });
        }
        if self.penas.len() != NUMERO_DE_PENAS {
            return Err(E::NumeroDePenas {
                achado: self.penas.len(),
            });
        }
        for (i, p) in self.penas.iter().enumerate() {
            let aci = i + 1;
            if let CorDaPena::Fixa(valor) = p.cor
                && valor > 0xFF_FFFF
            {
                return Err(E::CorForaDoRgb { aci, valor });
            }
            if let EspessuraDaPena::Mm(valor) = p.espessura
                && !(valor.is_finite() && (0.0..=ESPESSURA_MAXIMA_MM).contains(&valor))
            {
                return Err(E::EspessuraInvalida { aci, valor });
            }
            if p.intensidade > 100 {
                return Err(E::IntensidadeInvalida {
                    aci,
                    valor: p.intensidade,
                });
            }
        }
        Ok(())
    }

    /// Aplica a tabela a um traço já montado pela exibição: `cor` é a cor efetiva (`aci` de 1 a
    /// 255, ou `aci` 0 e o RGB, para cor verdadeira) e `espessura` a efetiva em centésimos de mm
    /// (`Primitiva::espessura`).
    pub fn aplicar(&self, cor: CorExibicao, espessura: i32) -> TracoDeSaida {
        let aci_da_pena = if cor.aci == 0 {
            aci_mais_proximo(cor.rgb)
        } else {
            cor.aci.clamp(1, 255)
        };
        let pena = self.pena_do_aci(aci_da_pena);
        let rgb = match pena.cor {
            CorDaPena::Fixa(v) => v & 0xFF_FFFF,
            // A cor 7 do AutoCAD sai preta no papel branco.
            CorDaPena::DoObjeto if cor.aci == 7 => 0x000000,
            CorDaPena::DoObjeto => cor.rgb & 0xFF_FFFF,
        };
        let objeto = if espessura < 0 {
            (ESPESSURA_PADRAO_MM * 100.0) as i32
        } else {
            espessura
        };
        let bruta = match pena.espessura {
            EspessuraDaPena::DoObjeto => f64::from(objeto) / 100.0,
            EspessuraDaPena::DoObjetoNaSerieAbnt if objeto > 0 => na_serie_abnt(objeto),
            EspessuraDaPena::DoObjetoNaSerieAbnt => 0.0,
            EspessuraDaPena::Mm(v) => v,
        };
        let espessura_mm = if bruta.is_finite() {
            bruta.clamp(ESPESSURA_MINIMA_MM, ESPESSURA_MAXIMA_MM)
        } else {
            ESPESSURA_PADRAO_MM
        };
        TracoDeSaida {
            rgb,
            espessura_mm,
            intensidade: pena.intensidade.min(100),
            aci_da_pena,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mistura_com_branco() {
        assert_eq!(misturar_com_branco(0x000000, 100), 0x000000);
        assert_eq!(misturar_com_branco(0x000000, 0), 0xFFFFFF);
        assert_eq!(misturar_com_branco(0x000000, 50), 0x808080);
        assert_eq!(misturar_com_branco(0xFF0000, 50), 0xFF8080);
        assert_eq!(misturar_com_branco(0x123456, 200), 0x123456);
    }

    #[test]
    fn aci_mais_proximo_da_paleta_e_da_cor_verdadeira() {
        assert_eq!(aci_mais_proximo(0xFF0000), 1);
        assert_eq!(aci_mais_proximo(0xFFFF00), 2);
        assert_eq!(aci_mais_proximo(0xFE0101), 1);
        // 7 e 255 são ambos branco: vale o menor índice.
        assert_eq!(aci_mais_proximo(0xFFFFFF), 7);
        for aci in 1..=255 {
            assert_eq!(
                rgb_do_aci(aci_mais_proximo(rgb_do_aci(aci))),
                rgb_do_aci(aci)
            );
        }
    }

    #[test]
    fn serie_abnt_arredonda_para_o_mais_proximo() {
        assert_eq!(na_serie_abnt(25), 0.25);
        assert_eq!(na_serie_abnt(9), 0.13);
        assert_eq!(na_serie_abnt(30), 0.25); // 0,05 de cada lado de 0,25 e 0,35: vale o mais fino
        assert_eq!(na_serie_abnt(31), 0.35);
        assert_eq!(na_serie_abnt(211), 2.00);
        assert_eq!(na_serie_abnt(i32::MAX), 2.00);
    }

    #[test]
    fn pena_do_aci_nunca_entra_em_panico() {
        let mut t = TabelaDePenas::uniforme("x", "", Pena::DO_OBJETO);
        assert_eq!(t.pena_do_aci(-5), &Pena::DO_OBJETO);
        assert_eq!(t.pena_do_aci(9999), &Pena::DO_OBJETO);
        t.penas.clear();
        assert_eq!(t.pena_do_aci(7), &Pena::DO_OBJETO);
    }
    fn pena_fixa(rgb: u32, mm: f64, intensidade: u8) -> Pena {
        Pena {
            cor: CorDaPena::Fixa(rgb),
            espessura: EspessuraDaPena::Mm(mm),
            intensidade,
        }
    }

    #[test]
    fn aplicar_cor_espessura_e_intensidade() {
        let mut t = TabelaDePenas::uniforme("t", "", Pena::DO_OBJETO);
        t.penas[0] = pena_fixa(0x336699, 0.7, 40); // ACI 1
        let x = t.aplicar(CorExibicao::de_aci(1), 25);
        assert_eq!((x.rgb, x.espessura_mm, x.intensidade), (0x336699, 0.7, 40));
        assert_eq!(x.aci_da_pena, 1);
        assert_eq!(x.rgb_com_intensidade(), misturar_com_branco(0x336699, 40));
        assert!(x.visivel());
        // Cor do objeto, espessura do objeto: passa direto (ACI 5 azul).
        let y = t.aplicar(CorExibicao::de_aci(5), 35);
        assert_eq!(
            (y.rgb, y.espessura_mm, y.intensidade),
            (0x0000FF, 0.35, 100)
        );
        // Cor verdadeira quase vermelha usa a pena da ACI 1.
        let z = t.aplicar(CorExibicao::de_rgb(0xFE0000), 25);
        assert_eq!((z.aci_da_pena, z.rgb), (1, 0x336699));
        // Intensidade zero: sem tinta.
        t.penas[1] = pena_fixa(0, 0.25, 0);
        assert!(!t.aplicar(CorExibicao::de_aci(2), 25).visivel());
    }

    #[test]
    fn espessura_zero_e_extremos_saem_dentro_dos_limites() {
        let mut t = TabelaDePenas::uniforme("t", "", Pena::DO_OBJETO);
        let x = |t: &TabelaDePenas, e| t.aplicar(CorExibicao::de_aci(3), e).espessura_mm;
        assert_eq!(x(&t, 0), ESPESSURA_MINIMA_MM);
        assert_eq!(x(&t, 1), ESPESSURA_MINIMA_MM);
        assert_eq!(x(&t, -5), ESPESSURA_PADRAO_MM);
        assert_eq!(x(&t, i32::MAX), ESPESSURA_MAXIMA_MM);
        t.penas[2] = pena_fixa(0, 0.0, 100);
        assert_eq!(x(&t, 80), ESPESSURA_MINIMA_MM);
        // Pena com valor que não passou na validação nunca produz NaN.
        t.penas[2].espessura = EspessuraDaPena::Mm(f64::NAN);
        assert_eq!(x(&t, 80), ESPESSURA_PADRAO_MM);
        t.penas[2].espessura = EspessuraDaPena::Mm(f64::INFINITY);
        assert_eq!(x(&t, 80), ESPESSURA_PADRAO_MM);
        t.penas[2].espessura = EspessuraDaPena::Mm(1e300);
        assert_eq!(x(&t, 80), ESPESSURA_MAXIMA_MM);
        t.penas[2].espessura = EspessuraDaPena::Mm(-3.0);
        assert_eq!(x(&t, 80), ESPESSURA_MINIMA_MM);
        t.penas[2].intensidade = 250;
        assert_eq!(t.aplicar(CorExibicao::de_aci(3), 80).intensidade, 100);
        // Cor fora da faixa na exibição (0 com rgb, ou 999) não derruba.
        let _ = t.aplicar(CorExibicao { aci: 999, rgb: 0 }, 10);
        let _ = t.aplicar(CorExibicao { aci: -4, rgb: 0 }, 10);
    }

    #[test]
    fn validar_acha_cada_defeito() {
        let boa = || TabelaDePenas::uniforme("Boa", "d", Pena::DO_OBJETO);
        assert_eq!(boa().validar(), Ok(()));
        let mut t = boa();
        t.nome = "  ".into();
        assert_eq!(t.validar(), Err(ErroDaTabela::NomeVazio));
        t.nome = "a".repeat(201);
        assert!(matches!(t.validar(), Err(ErroDaTabela::NomeLongo { .. })));
        t.nome = "a\nb".into();
        assert_eq!(t.validar(), Err(ErroDaTabela::NomeComCaractereDeControle));
        t = boa();
        t.descricao = "x".repeat(MAX_CARACTERES_DA_DESCRICAO + 1);
        assert!(matches!(
            t.validar(),
            Err(ErroDaTabela::DescricaoLonga { .. })
        ));
        t = boa();
        t.penas.pop();
        assert_eq!(
            t.validar(),
            Err(ErroDaTabela::NumeroDePenas { achado: 254 })
        );
        t = boa();
        t.penas.push(Pena::DO_OBJETO);
        assert!(t.validar().is_err());
        t = boa();
        t.penas[9].cor = CorDaPena::Fixa(0x1_000000);
        assert!(matches!(
            t.validar(),
            Err(ErroDaTabela::CorForaDoRgb { aci: 10, .. })
        ));
        for ruim in [f64::NAN, f64::INFINITY, -0.1, 25.1, 1e300] {
            t = boa();
            t.penas[0].espessura = EspessuraDaPena::Mm(ruim);
            assert!(
                matches!(
                    t.validar(),
                    Err(ErroDaTabela::EspessuraInvalida { aci: 1, .. })
                ),
                "{ruim}"
            );
        }
        for bom in [0.0, 25.0, 0.13] {
            t = boa();
            t.penas[0].espessura = EspessuraDaPena::Mm(bom);
            assert_eq!(t.validar(), Ok(()), "{bom}");
        }
        t = boa();
        t.penas[254].intensidade = 101;
        assert_eq!(
            t.validar(),
            Err(ErroDaTabela::IntensidadeInvalida {
                aci: 255,
                valor: 101
            })
        );
        assert!(!t.validar().unwrap_err().to_string().is_empty());
    }

    #[test]
    fn serde_ida_e_volta() {
        let mut t = TabelaDePenas::uniforme("Json", "ok", pena_fixa(0x112233, 0.35, 70));
        t.penas[3].cor = CorDaPena::DoObjeto;
        t.penas[4].espessura = EspessuraDaPena::DoObjetoNaSerieAbnt;
        let json = serde_json::to_string(&t).unwrap();
        let volta: TabelaDePenas = serde_json::from_str(&json).unwrap();
        assert_eq!(volta, t);
        // Sem descrição no JSON vale vazia.
        let sem: TabelaDePenas = serde_json::from_str("{\"nome\":\"x\",\"penas\":[]}").unwrap();
        assert_eq!(sem.descricao, "");
        assert!(serde_json::from_str::<TabelaDePenas>("{\"nome\":1}").is_err());
    }
}
