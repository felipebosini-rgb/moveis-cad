//! Perfil de máquina: o cadastro da mesa, das ferramentas e da troca automática de uma máquina
//! CNC (o campo [`Perfil::maquina`](crate::perfil::Perfil)).
//!
//! **Este PR só cadastra e valida.** Nenhuma saída lê estes dados ainda: o nesting vai usar o
//! diâmetro da fresa de contorno ([`ConfigMaquina::fresa_de_contorno`]) e a trajetória vai usar
//! o resto. Por isso nenhum arquivo gerado muda.
//!
//! # Relação com a usinagem do perfil
//!
//! O perfil tem dois cadastros de usinagem, e nenhum substitui o outro por enquanto:
//!
//! - `usinagem.brocas`, `usinagem.profundidade_maxima` e `usinagem.alivio_de_canto` (em
//!   [`ConfigUsinagem`](crate::perfil::ConfigUsinagem)) continuam mandando no DXF por peça e nas
//!   travas `FB004` e `FB005`. Nada deste módulo muda essas saídas;
//! - `maquina` descreve a máquina (mesa, ferramentas, magazine). O DXF e as travas ainda não o
//!   consultam.
//!
//! Por isso um perfil pode ter uma broca em `usinagem.brocas` que não está em
//! `maquina.ferramentas`, e hoje isso não gera erro. Quando o PR 3 passar a usar `maquina`, a
//! regra de coerência entre os dois será decidida ali.
//!
//! # Unidades e limites
//!
//! Medidas em [`Medida`] (micrômetros, gravadas em mm no JSON). Avanço em mm/min, rotação em rpm.
//! Os limites que a validação aceita estão nas constantes deste módulo; quem passa deles está
//! quase sempre com engano de unidade.

use modelo::Medida;
use serde::{Deserialize, Serialize};

use crate::perfil::Canto;

/// Maior curso útil da mesa, em mm (no X ou no Y).
pub const MESA_MAXIMA_MM: f64 = 20_000.0;
/// Maior altura segura acima do topo da chapa, em mm.
pub const ALTURA_SEGURA_MAXIMA_MM: f64 = 500.0;
/// Maior entrada da ferramenta na mesa de sacrifício, em mm. Acima disso é engano de unidade.
pub const ENTRADA_MAXIMA_NA_MESA_MM: f64 = 5.0;
/// Maior diâmetro de ferramenta, em mm.
pub const DIAMETRO_MAXIMO_MM: f64 = 200.0;
/// Maior comprimento útil de ferramenta, em mm.
pub const COMPRIMENTO_UTIL_MAXIMO_MM: f64 = 500.0;
/// Maior avanço, em mm/min.
pub const AVANCO_MAXIMO: u32 = 100_000;
/// Maior rotação, em rotações por minuto.
pub const ROTACAO_MAXIMA: u32 = 60_000;
/// Maior nome de ferramenta, em caracteres.
pub const NOME_MAXIMO_FERRAMENTA: usize = 40;

/// Cadastro da máquina CNC: a mesa, o magazine e as ferramentas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigMaquina {
    pub mesa: Mesa,
    /// Troca automática de ferramenta (magazine). Falso = o operador troca à mão.
    pub troca_automatica: bool,
    /// Em ordem de preferência: a primeira que serve é a usada.
    pub ferramentas: Vec<Ferramenta>,
}

/// A mesa da máquina e onde ficam o zero e o comprimento da chapa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesa {
    /// Curso útil ao longo do X da máquina.
    pub tamanho_x: Medida,
    /// Curso útil ao longo do Y da máquina.
    pub tamanho_y: Medida,
    /// Onde fica o zero da máquina na mesa.
    pub origem: Canto,
    /// Por qual eixo da mesa corre o comprimento da chapa. Ausente no JSON vale `x`.
    #[serde(default)]
    pub comprimento_da_chapa_em: EixoDaMesa,
    /// Altura do zero do Z: topo da chapa ou face da mesa de sacrifício.
    pub zero_z: ZeroZ,
    /// Altura, acima do topo da chapa, em que a ferramenta anda rápido sem tocar em nada.
    pub altura_segura: Medida,
    /// Quanto a ferramenta pode entrar na mesa de sacrifício ao cortar passante. Zero = nada.
    pub entrada_maxima_na_mesa: Medida,
}

/// Eixo da mesa: X ou Y.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EixoDaMesa {
    #[default]
    X,
    Y,
}

/// Altura do zero do Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZeroZ {
    /// Zero no topo da chapa.
    TopoDaChapa,
    /// Zero na face da mesa de sacrifício.
    MesaDeSacrificio,
}

/// Uma ferramenta cadastrada: broca ou fresa, com as velocidades que a máquina usa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ferramenta {
    /// Posição no magazine (T1 = 1), ou número que o operador reconhece sem troca automática.
    pub posicao: u32,
    pub nome: String,
    pub tipo: TipoFerramenta,
    pub diametro: Medida,
    /// Comprimento que corta: a maior profundidade que a ferramenta alcança.
    pub comprimento_util: Medida,
    pub profundidade_por_passada: Medida,
    /// mm/min (inteiro).
    pub avanco_de_entrada: u32,
    pub avanco_de_corte: u32,
    /// Rotações por minuto.
    pub rotacao: u32,
    /// Para que a fresa serve; vazio = tudo. Broca só faz furo e não usa este campo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usos: Vec<UsoDaFresa>,
}

/// Tipo de ferramenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoFerramenta {
    Broca,
    Fresa,
}

/// Para que uma fresa serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsoDaFresa {
    Contorno,
    Rasgo,
    Rebaixo,
    Furo,
}

impl ConfigMaquina {
    /// A broca de diâmetro exatamente igual, a primeira da lista. `None` se não há.
    pub fn broca_para(&self, diametro: Medida) -> Option<&Ferramenta> {
        self.ferramentas
            .iter()
            .find(|f| f.tipo == TipoFerramenta::Broca && f.diametro == diametro)
    }

    /// As fresas que servem ao `uso`, na ordem da lista. Fresa sem `usos` serve a tudo.
    /// Brocas nunca aparecem aqui.
    pub fn fresas_para(&self, uso: UsoDaFresa) -> impl Iterator<Item = &Ferramenta> {
        self.ferramentas.iter().filter(move |f| {
            f.tipo == TipoFerramenta::Fresa && (f.usos.is_empty() || f.usos.contains(&uso))
        })
    }

    /// A fresa de contorno: a primeira de [`fresas_para`](Self::fresas_para) com
    /// [`UsoDaFresa::Contorno`]. `None` se a máquina não tem nenhuma (uma furadeira só tem brocas).
    pub fn fresa_de_contorno(&self) -> Option<&Ferramenta> {
        self.fresas_para(UsoDaFresa::Contorno).next()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).expect("medida finita")
    }

    fn ferramenta(
        posicao: u32,
        tipo: TipoFerramenta,
        diametro: f64,
        usos: &[UsoDaFresa],
    ) -> Ferramenta {
        Ferramenta {
            posicao,
            nome: format!("F{posicao}"),
            tipo,
            diametro: mm(diametro),
            comprimento_util: mm(30.0),
            profundidade_por_passada: mm(5.0),
            avanco_de_entrada: 3_000,
            avanco_de_corte: 6_000,
            rotacao: 18_000,
            usos: usos.to_vec(),
        }
    }

    fn posicoes<'a>(it: impl Iterator<Item = &'a Ferramenta>) -> Vec<u32> {
        it.map(|f| f.posicao).collect()
    }

    fn maquina(ferramentas: Vec<Ferramenta>) -> ConfigMaquina {
        ConfigMaquina {
            mesa: Mesa {
                tamanho_x: mm(2_440.0),
                tamanho_y: mm(1_220.0),
                origem: Canto::InferiorEsquerdo,
                comprimento_da_chapa_em: EixoDaMesa::X,
                zero_z: ZeroZ::TopoDaChapa,
                altura_segura: mm(10.0),
                entrada_maxima_na_mesa: mm(0.0),
            },
            troca_automatica: true,
            ferramentas,
        }
    }

    #[test]
    fn broca_para_acha_o_diametro_exato_na_ordem_da_lista() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Broca, 8.0, &[]),
            ferramenta(2, TipoFerramenta::Fresa, 8.0, &[]),
            ferramenta(3, TipoFerramenta::Broca, 8.0, &[]),
            ferramenta(4, TipoFerramenta::Broca, 35.0, &[]),
        ]);
        // Diâmetro exato, a primeira da lista; a fresa de 8 mm não é broca.
        assert_eq!(m.broca_para(mm(8.0)).map(|f| f.posicao), Some(1));
        assert_eq!(m.broca_para(mm(35.0)).map(|f| f.posicao), Some(4));
        assert_eq!(m.broca_para(mm(8.5)), None);
        assert_eq!(m.broca_para(mm(7.999)), None);
    }

    #[test]
    fn fresas_para_respeita_os_usos_e_a_ordem() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[UsoDaFresa::Contorno]),
            ferramenta(2, TipoFerramenta::Fresa, 3.0, &[]),
            ferramenta(3, TipoFerramenta::Fresa, 12.0, &[UsoDaFresa::Rasgo]),
            ferramenta(4, TipoFerramenta::Broca, 8.0, &[]),
        ]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Contorno)), [1, 2]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Rasgo)), [2, 3]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Furo)), [2]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Rebaixo)), [2]);
    }

    #[test]
    fn broca_com_usos_nunca_serve_de_fresa() {
        // Broca não tem o que fazer no contorno, mesmo sem `usos` (o campo só vale para fresa).
        let m = maquina(vec![ferramenta(1, TipoFerramenta::Broca, 8.0, &[])]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Furo)), Vec::<u32>::new());
        assert!(m.fresa_de_contorno().is_none());
    }

    #[test]
    fn fresa_de_contorno_e_a_primeira_que_serve_ao_contorno() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Fresa, 12.0, &[UsoDaFresa::Rasgo]),
            ferramenta(2, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(3, TipoFerramenta::Fresa, 4.0, &[UsoDaFresa::Contorno]),
        ]);
        // A de 12 mm é só para rasgo: a de contorno é a de 6 mm, a primeira que serve.
        assert_eq!(m.fresa_de_contorno().map(|f| f.posicao), Some(2));
        let so_rasgo = maquina(vec![ferramenta(
            1,
            TipoFerramenta::Fresa,
            12.0,
            &[UsoDaFresa::Rasgo],
        )]);
        assert!(so_rasgo.fresa_de_contorno().is_none());
    }

    #[test]
    fn usos_vazio_nao_e_escrito_no_json() {
        let f = ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]);
        let json = serde_json::to_value(&f).expect("serializar");
        assert!(json.get("usos").is_none(), "{json}");
        let com_usos = ferramenta(2, TipoFerramenta::Fresa, 6.0, &[UsoDaFresa::Furo]);
        let json = serde_json::to_value(&com_usos).expect("serializar");
        assert_eq!(json["usos"], serde_json::json!(["furo"]));
    }
}
