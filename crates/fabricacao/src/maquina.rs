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

use crate::perfil::{Canto, ErroPerfil};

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
#[serde(deny_unknown_fields)]
pub struct ConfigMaquina {
    pub mesa: Mesa,
    /// Troca automática de ferramenta (magazine). Falso = o operador troca à mão.
    pub troca_automatica: bool,
    /// Em ordem de preferência: a primeira que serve é a usada.
    pub ferramentas: Vec<Ferramenta>,
    /// Como a fresa corta a chapa (ver [`crate::trajetoria`]). Ausente = sem trajetória: o programa
    /// não inventa valores para isso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corte: Option<ConfigCorte>,
}

/// Maior distância horizontal da rampa de entrada, em mm.
pub const COMPRIMENTO_DA_RAMPA_MAXIMO_MM: f64 = 500.0;
/// Menor passo lateral da varredura, em % do diâmetro da fresa.
pub const PASSO_LATERAL_MINIMO: u8 = 5;
/// Maior passo lateral da varredura, em % do diâmetro da fresa: acima disso sobra miolo.
pub const PASSO_LATERAL_MAXIMO: u8 = 50;
/// Maior pele, em mm.
pub const PELE_MAXIMA_MM: f64 = 5.0;
/// Menor passada por passada da ferramenta, em mm: abaixo disso a varredura faz milhões de movimentos.
pub const PROFUNDIDADE_POR_PASSADA_MINIMA_MM: f64 = 0.1;

/// Como a fresa corta: a parte do cadastro que a trajetória lê (ver [`crate::trajetoria`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigCorte {
    /// Quanto o corte passante desce além do fundo da chapa. De 0 até `mesa.entrada_maxima_na_mesa`.
    pub passar_da_chapa: Medida,
    /// Distância horizontal em que a fresa desce uma passada inteira, andando sobre o próprio
    /// caminho. Mais que zero, até 500 mm.
    pub comprimento_da_rampa: Medida,
    /// Passo entre voltas da varredura, em % do diâmetro: de 5 a 50 (acima de 50 pode sobrar
    /// miolo sem cortar).
    pub passo_lateral: u8,
    pub sentido: SentidoDoCorte,
    /// Peça (ou miolo de recorte) com área menor que esta é pequena: o vácuo segura pouco. Em
    /// cm²; zero = nenhuma peça é pequena.
    pub area_da_peca_pequena: u32,
    /// Fundo que fica na primeira passagem do contorno da peça pequena e sai numa volta final
    /// leve. Zero = sem pele; até 5 mm.
    pub pele: Medida,
}

/// Sentido de corte, visto de cima com a fresa girando no sentido horário (M3). Concordante: o
/// contorno externo anda no sentido horário e o corte interno no anti-horário; discordante, o
/// contrário.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SentidoDoCorte {
    Concordante,
    Discordante,
}

/// A mesa da máquina e onde ficam o zero e o comprimento da chapa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesa {
    /// Curso útil ao longo do X da máquina.
    pub tamanho_x: Medida,
    /// Curso útil ao longo do Y da máquina.
    pub tamanho_y: Medida,
    /// Canto da mesa onde fica o zero. A mesa é vista de cima, com o X da máquina para a direita
    /// e o Y para o fundo (para cima no desenho); isso nunca muda, então o programa nunca espelha
    /// a chapa. Com zero no canto inferior esquerdo toda coordenada é positiva; no inferior
    /// direito o X fica negativo; no superior esquerdo o Y fica negativo; no superior direito,
    /// os dois. Não é a `usinagem.origem` do DXF por peça, que mede a partir do canto da peça e
    /// pode espelhar o desenho.
    pub origem: Canto,
    /// Eixo da mesa ao longo do qual corre o comprimento da chapa. `y` gira a chapa 90 graus no
    /// sentido anti-horário sobre a mesa (vista de cima): é um giro da chapa, os eixos da máquina
    /// não trocam de lugar. Ausente no JSON vale `x`.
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
#[serde(deny_unknown_fields)]
pub struct Ferramenta {
    /// Posição no magazine (T1 = 1), ou número que o operador reconhece sem troca automática.
    pub posicao: u32,
    pub nome: String,
    pub tipo: TipoFerramenta,
    pub diametro: Medida,
    /// Comprimento que corta: a maior profundidade que a ferramenta alcança.
    pub comprimento_util: Medida,
    pub profundidade_por_passada: Medida,
    /// mm/min (inteiro). Velocidade ao entrar no material. Na broca é com este avanço que ela
    /// desce (furação).
    pub avanco_de_entrada: u32,
    /// mm/min (inteiro). Velocidade de corte. A broca não usa este campo: ela desce com
    /// `avanco_de_entrada`.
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

fn erro(campo: &str, mensagem: impl Into<String>) -> ErroPerfil {
    ErroPerfil {
        campo: campo.to_owned(),
        mensagem: mensagem.into(),
    }
}

/// Confere o cadastro da máquina e junta os problemas em `erros` (ver [`Perfil::validar`]).
/// Lista vazia = cadastro bom. Os campos vêm com o caminho completo (`maquina.mesa.tamanho_x`,
/// `maquina.ferramentas[2].diametro`).
pub(crate) fn validar(cfg: &ConfigMaquina, erros: &mut Vec<ErroPerfil>) {
    validar_mesa(&cfg.mesa, erros);
    if let Some(corte) = &cfg.corte {
        validar_corte(corte, &cfg.mesa, erros);
    }
    if cfg.ferramentas.is_empty() {
        erros.push(erro(
            "maquina.ferramentas",
            "a máquina precisa de pelo menos uma ferramenta cadastrada",
        ));
    }
    let mut posicoes: Vec<u32> = Vec::new();
    for (i, f) in cfg.ferramentas.iter().enumerate() {
        validar_ferramenta(i, f, erros);
        if f.posicao >= 1 && posicoes.contains(&f.posicao) {
            erros.push(erro(
                &format!("maquina.ferramentas[{i}].posicao"),
                format!(
                    "a posição {} já é de outra ferramenta: cada posição serve a uma só",
                    f.posicao
                ),
            ));
        }
        posicoes.push(f.posicao);
    }
}

fn validar_mesa(m: &Mesa, erros: &mut Vec<ErroPerfil>) {
    for (campo, valor) in [("tamanho_x", m.tamanho_x), ("tamanho_y", m.tamanho_y)] {
        if !(valor.mm() > 0.0 && valor.mm() <= MESA_MAXIMA_MM) {
            erros.push(erro(
                &format!("maquina.mesa.{campo}"),
                format!("use mais que 0 e até {MESA_MAXIMA_MM} mm (curso útil da mesa)"),
            ));
        }
    }
    if !(m.altura_segura.mm() > 0.0 && m.altura_segura.mm() <= ALTURA_SEGURA_MAXIMA_MM) {
        erros.push(erro(
            "maquina.mesa.altura_segura",
            format!("use mais que 0 e até {ALTURA_SEGURA_MAXIMA_MM} mm, acima do topo da chapa"),
        ));
    }
    if !(0.0..=ENTRADA_MAXIMA_NA_MESA_MM).contains(&m.entrada_maxima_na_mesa.mm()) {
        erros.push(erro(
            "maquina.mesa.entrada_maxima_na_mesa",
            format!(
                "use de 0 a {ENTRADA_MAXIMA_NA_MESA_MM} mm (zero = a ferramenta não entra na mesa; \
                 mais que isso é engano de unidade)"
            ),
        ));
    }
}

fn validar_corte(c: &ConfigCorte, mesa: &Mesa, erros: &mut Vec<ErroPerfil>) {
    if c.passar_da_chapa.e_negativa() || c.passar_da_chapa > mesa.entrada_maxima_na_mesa {
        erros.push(erro(
            "maquina.corte.passar_da_chapa",
            format!(
                "use de 0 até a entrada máxima na mesa ({} mm): passar além disso bate na mesa",
                mesa.entrada_maxima_na_mesa.mm()
            ),
        ));
    }
    if !(c.comprimento_da_rampa.mm() > 0.0
        && c.comprimento_da_rampa.mm() <= COMPRIMENTO_DA_RAMPA_MAXIMO_MM)
    {
        erros.push(erro(
            "maquina.corte.comprimento_da_rampa",
            format!("use mais que 0 e até {COMPRIMENTO_DA_RAMPA_MAXIMO_MM} mm"),
        ));
    }
    if !(PASSO_LATERAL_MINIMO..=PASSO_LATERAL_MAXIMO).contains(&c.passo_lateral) {
        erros.push(erro(
            "maquina.corte.passo_lateral",
            format!(
                "use de {PASSO_LATERAL_MINIMO} a {PASSO_LATERAL_MAXIMO} (% do diâmetro da fresa)"
            ),
        ));
    }
    if !(0.0..=PELE_MAXIMA_MM).contains(&c.pele.mm()) {
        erros.push(erro(
            "maquina.corte.pele",
            format!("use de 0 (sem pele) a {PELE_MAXIMA_MM} mm"),
        ));
    }
}

fn validar_ferramenta(i: usize, f: &Ferramenta, erros: &mut Vec<ErroPerfil>) {
    let campo = |nome: &str| format!("maquina.ferramentas[{i}].{nome}");
    if f.posicao < 1 {
        erros.push(erro(&campo("posicao"), "a posição começa em 1 (T1 = 1)"));
    }
    validar_nome(&f.nome, &campo("nome"), erros);
    let faixa_mm = |valor: Medida, maximo: f64| valor.mm() > 0.0 && valor.mm() <= maximo;
    if !faixa_mm(f.diametro, DIAMETRO_MAXIMO_MM) {
        erros.push(erro(
            &campo("diametro"),
            format!("use mais que 0 e até {DIAMETRO_MAXIMO_MM} mm"),
        ));
    }
    if !faixa_mm(f.comprimento_util, COMPRIMENTO_UTIL_MAXIMO_MM) {
        erros.push(erro(
            &campo("comprimento_util"),
            format!("use mais que 0 e até {COMPRIMENTO_UTIL_MAXIMO_MM} mm"),
        ));
    }
    // A passada só se compara com o comprimento útil quando ele mesmo está na faixa.
    let comprimento_valido = faixa_mm(f.comprimento_util, COMPRIMENTO_UTIL_MAXIMO_MM);
    let passada_valida = f.profundidade_por_passada.mm() >= PROFUNDIDADE_POR_PASSADA_MINIMA_MM
        && (!comprimento_valido || f.profundidade_por_passada <= f.comprimento_util);
    if !passada_valida {
        erros.push(erro(
            &campo("profundidade_por_passada"),
            format!(
                "use de {PROFUNDIDADE_POR_PASSADA_MINIMA_MM} mm até o comprimento útil ({} mm): passada menor que isso faz a trajetória demorar e gerar milhões de movimentos",
                f.comprimento_util.mm()
            ),
        ));
    }
    for (nome, avanco) in [
        ("avanco_de_entrada", f.avanco_de_entrada),
        ("avanco_de_corte", f.avanco_de_corte),
    ] {
        if avanco == 0 || avanco > AVANCO_MAXIMO {
            erros.push(erro(
                &campo(nome),
                format!("use de 1 a {AVANCO_MAXIMO} mm/min"),
            ));
        }
    }
    // O avanço de entrada só se compara com o de corte quando os dois estão na faixa.
    let na_faixa = |a: u32| (1..=AVANCO_MAXIMO).contains(&a);
    if f.tipo == TipoFerramenta::Fresa
        && na_faixa(f.avanco_de_entrada)
        && na_faixa(f.avanco_de_corte)
        && f.avanco_de_entrada > f.avanco_de_corte
    {
        erros.push(erro(
            &campo("avanco_de_entrada"),
            format!(
                "o avanço de entrada ({} mm/min) passa do de corte ({} mm/min): a fresa entra \
                 mais devagar do que corta",
                f.avanco_de_entrada, f.avanco_de_corte
            ),
        ));
    }
    if f.rotacao == 0 || f.rotacao > ROTACAO_MAXIMA {
        erros.push(erro(
            &campo("rotacao"),
            format!("use de 1 a {ROTACAO_MAXIMA} rotações por minuto"),
        ));
    }
    if f.tipo == TipoFerramenta::Broca && !f.usos.is_empty() {
        erros.push(erro(
            &campo("usos"),
            "broca só faz furo e não tem usos: apague o campo usos",
        ));
    }
}

fn validar_nome(nome: &str, campo: &str, erros: &mut Vec<ErroPerfil>) {
    if nome.trim().is_empty() {
        erros.push(erro(campo, "o nome da ferramenta não pode ficar vazio"));
    } else if nome
        .chars()
        .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
    {
        erros.push(erro(
            campo,
            "o nome da ferramenta não pode ter quebra de linha nem caractere de controle",
        ));
    } else if nome.chars().count() > NOME_MAXIMO_FERRAMENTA {
        erros.push(erro(
            campo,
            format!(
                "o nome tem {} caracteres: use até {NOME_MAXIMO_FERRAMENTA}",
                nome.chars().count()
            ),
        ));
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
            corte: None,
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
    fn broca_para_nunca_devolve_fresa_mesmo_com_diametro_igual_e_antes() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Fresa, 8.0, &[]),
            ferramenta(2, TipoFerramenta::Broca, 8.0, &[]),
        ]);
        assert_eq!(m.broca_para(mm(8.0)).map(|f| f.posicao), Some(2));
        let so_fresa = maquina(vec![ferramenta(1, TipoFerramenta::Fresa, 8.0, &[])]);
        assert_eq!(so_fresa.broca_para(mm(8.0)).map(|f| f.posicao), None);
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

    fn um(v: i32) -> Medida {
        Medida::de_um(v)
    }

    fn base() -> ConfigMaquina {
        maquina(vec![ferramenta(1, TipoFerramenta::Fresa, 6.0, &[])])
    }

    fn campos_de(cfg: &ConfigMaquina) -> Vec<String> {
        let mut erros = Vec::new();
        validar(cfg, &mut erros);
        erros.into_iter().map(|e| e.campo).collect()
    }

    fn aceita(cfg: &ConfigMaquina) -> bool {
        campos_de(cfg).is_empty()
    }

    fn tem_campo(cfg: &ConfigMaquina, campo: &str) -> bool {
        campos_de(cfg).iter().any(|c| c == campo)
    }

    #[test]
    fn mesa_de_mais_de_zero_ate_20_mil_mm() {
        let mut c = base();
        c.mesa.tamanho_x = um(20_000_000);
        assert!(aceita(&c), "20 000 mm é o limite");
        c.mesa.tamanho_x = um(20_000_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_x"]);
        c.mesa.tamanho_x = um(0);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_x"]);
        c.mesa.tamanho_x = um(1);
        assert!(aceita(&c), "0,001 mm ainda é mais que zero");
        c.mesa.tamanho_y = um(20_000_000);
        assert!(aceita(&c));
        c.mesa.tamanho_y = um(20_000_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_y"]);
        c.mesa.tamanho_y = um(-5);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_y"]);
    }

    #[test]
    fn altura_segura_de_mais_de_zero_ate_500_mm() {
        let mut c = base();
        c.mesa.altura_segura = um(500_000);
        assert!(aceita(&c), "500 mm é o limite");
        c.mesa.altura_segura = um(500_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.altura_segura"]);
        c.mesa.altura_segura = um(0);
        assert_eq!(campos_de(&c), ["maquina.mesa.altura_segura"]);
    }

    #[test]
    fn entrada_na_mesa_de_zero_ate_5_mm() {
        let mut c = base();
        c.mesa.entrada_maxima_na_mesa = um(0);
        assert!(aceita(&c), "zero = nada entra na mesa");
        c.mesa.entrada_maxima_na_mesa = um(5_000);
        assert!(aceita(&c), "5 mm é o limite");
        c.mesa.entrada_maxima_na_mesa = um(5_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.entrada_maxima_na_mesa"]);
        c.mesa.entrada_maxima_na_mesa = um(-1);
        assert_eq!(campos_de(&c), ["maquina.mesa.entrada_maxima_na_mesa"]);
    }

    #[test]
    fn mensagem_da_mesa_diz_a_faixa_em_mm() {
        let mut c = base();
        c.mesa.tamanho_x = um(20_000_001);
        let mut erros = Vec::new();
        validar(&c, &mut erros);
        assert_eq!(erros.len(), 1);
        assert!(
            erros[0].mensagem.contains("20000 mm"),
            "{}",
            erros[0].mensagem
        );
    }

    #[test]
    fn precisa_de_ferramenta_e_posicao_de_um_em_diante_sem_repetir() {
        let mut c = base();
        c.ferramentas.clear();
        assert_eq!(campos_de(&c), ["maquina.ferramentas"]);
        c.ferramentas = vec![ferramenta(0, TipoFerramenta::Fresa, 6.0, &[])];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].posicao"]);
        c.ferramentas = vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(1, TipoFerramenta::Broca, 8.0, &[]),
        ];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[1].posicao"]);
        c.ferramentas = vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(2, TipoFerramenta::Broca, 8.0, &[]),
        ];
        assert!(aceita(&c));
    }

    #[test]
    fn posicao_repetida_e_recusada_sem_troca_automatica() {
        // Sem magazine o número é o que o operador reconhece: repetir também confunde.
        let mut c = base();
        c.troca_automatica = false;
        c.ferramentas = vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(1, TipoFerramenta::Broca, 8.0, &[]),
        ];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[1].posicao"]);
    }

    #[test]
    fn nome_da_ferramenta_de_um_a_40_caracteres_sem_controle() {
        let mut c = base();
        c.ferramentas[0].nome = "a".repeat(40);
        assert!(aceita(&c), "40 caracteres é o limite");
        c.ferramentas[0].nome = "a".repeat(41);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].nome"]);
        for ruim in [
            "",
            "   ",
            "Fresa\n6",
            "Fresa\r6",
            "Fresa\t6",
            "Fresa\u{2028}6",
            "Fresa\u{2029}6",
        ] {
            c.ferramentas[0].nome = ruim.to_owned();
            assert_eq!(campos_de(&c), ["maquina.ferramentas[0].nome"], "{ruim:?}");
        }
        c.ferramentas[0].nome = "Fresa 6 mm (contorno)".to_owned();
        assert!(aceita(&c));
    }

    #[test]
    fn nome_conta_caracteres_e_nao_bytes() {
        // "á" tem dois bytes em UTF-8: 40 letras acentuadas são 80 bytes e cabem em 40 caracteres.
        let mut c = base();
        c.ferramentas[0].nome = "á".repeat(40);
        assert!(aceita(&c), "40 caracteres acentuados é o limite");
        c.ferramentas[0].nome = "á".repeat(41);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].nome"]);
    }

    #[test]
    fn diametro_de_mais_de_zero_ate_200_mm() {
        let mut c = maquina(vec![ferramenta(1, TipoFerramenta::Broca, 8.0, &[])]);
        c.ferramentas[0].diametro = um(200_000);
        assert!(aceita(&c), "200 mm é o limite");
        c.ferramentas[0].diametro = um(200_001);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].diametro"]);
        c.ferramentas[0].diametro = um(0);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].diametro"]);
    }

    #[test]
    fn comprimento_util_de_mais_de_zero_ate_500_mm() {
        let mut c = base();
        c.ferramentas[0].comprimento_util = um(500_000);
        c.ferramentas[0].profundidade_por_passada = um(5_000);
        assert!(aceita(&c), "500 mm é o limite");
        c.ferramentas[0].comprimento_util = um(500_001);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].comprimento_util"]);
        c.ferramentas[0].comprimento_util = um(0);
        assert!(tem_campo(&c, "maquina.ferramentas[0].comprimento_util"));
    }

    #[test]
    fn profundidade_por_passada_de_mais_de_zero_ate_o_comprimento_util() {
        let mut c = base();
        c.ferramentas[0].comprimento_util = um(30_000);
        c.ferramentas[0].profundidade_por_passada = um(30_000);
        assert!(aceita(&c), "a passada pode ser o comprimento inteiro");
        c.ferramentas[0].profundidade_por_passada = um(30_001);
        assert_eq!(
            campos_de(&c),
            ["maquina.ferramentas[0].profundidade_por_passada"]
        );
        c.ferramentas[0].profundidade_por_passada = um(0);
        assert_eq!(
            campos_de(&c),
            ["maquina.ferramentas[0].profundidade_por_passada"]
        );
    }

    #[test]
    fn avancos_de_mais_de_zero_ate_100_mil() {
        let mut c = base();
        c.ferramentas[0].avanco_de_entrada = 1;
        c.ferramentas[0].avanco_de_corte = 100_000;
        assert!(aceita(&c), "100 000 mm/min é o limite");
        c.ferramentas[0].avanco_de_corte = 100_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_corte"]);
        c.ferramentas[0].avanco_de_corte = 6_000;
        // Broca, para a regra de entrada não passar do corte valer junto com a de faixa.
        c.ferramentas[0].tipo = TipoFerramenta::Broca;
        c.ferramentas[0].avanco_de_entrada = 100_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_entrada"]);
        c.ferramentas[0].avanco_de_entrada = 0;
        assert!(tem_campo(&c, "maquina.ferramentas[0].avanco_de_entrada"));
        c.ferramentas[0].avanco_de_entrada = 3_000;
        c.ferramentas[0].avanco_de_corte = 0;
        assert!(tem_campo(&c, "maquina.ferramentas[0].avanco_de_corte"));
    }

    #[test]
    fn passada_nao_e_comparada_com_comprimento_util_invalido() {
        // Comprimento útil zero: o erro é dele, não da passada, que está certa.
        let mut c = base();
        c.ferramentas[0].comprimento_util = um(0);
        c.ferramentas[0].profundidade_por_passada = um(5_000);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].comprimento_util"]);
        // Passada zero ou negativa continua erro, com comprimento útil válido ou não.
        c.ferramentas[0].profundidade_por_passada = um(0);
        assert!(tem_campo(
            &c,
            "maquina.ferramentas[0].profundidade_por_passada"
        ));
        c.ferramentas[0].comprimento_util = um(22_000);
        c.ferramentas[0].profundidade_por_passada = um(-1);
        assert_eq!(
            campos_de(&c),
            ["maquina.ferramentas[0].profundidade_por_passada"]
        );
    }

    #[test]
    fn avanco_de_entrada_nao_e_comparado_com_corte_fora_da_faixa() {
        // Corte zero: o erro é do corte. Não se manda mexer na entrada, que está certa.
        let mut c = base();
        c.ferramentas[0].avanco_de_entrada = 3_000;
        c.ferramentas[0].avanco_de_corte = 0;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_corte"]);
        // Entrada fora da faixa já tem o próprio aviso: não ganha um segundo por comparação.
        c.ferramentas[0].avanco_de_corte = 6_000;
        c.ferramentas[0].avanco_de_entrada = 100_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_entrada"]);
    }

    #[test]
    fn avanco_de_entrada_nao_passa_do_de_corte_so_na_fresa() {
        let mut c = base();
        c.ferramentas[0].avanco_de_entrada = 6_000;
        c.ferramentas[0].avanco_de_corte = 6_000;
        assert!(aceita(&c), "igual vale");
        c.ferramentas[0].avanco_de_entrada = 6_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_entrada"]);
        // Broca tem outro ciclo de furação: a regra é só para fresa.
        c.ferramentas[0].tipo = TipoFerramenta::Broca;
        assert!(aceita(&c));
    }

    #[test]
    fn rotacao_de_mais_de_zero_ate_60_mil() {
        let mut c = base();
        c.ferramentas[0].rotacao = 60_000;
        assert!(aceita(&c), "60 000 rpm é o limite");
        c.ferramentas[0].rotacao = 60_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].rotacao"]);
        c.ferramentas[0].rotacao = 0;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].rotacao"]);
    }

    #[test]
    fn broca_nao_tem_usos() {
        let mut c = maquina(vec![ferramenta(1, TipoFerramenta::Broca, 8.0, &[])]);
        assert!(aceita(&c), "broca sem usos é o normal");
        c.ferramentas[0].usos = vec![UsoDaFresa::Furo];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].usos"]);
        // Fresa pode ter usos.
        let fresa = maquina(vec![ferramenta(
            1,
            TipoFerramenta::Fresa,
            6.0,
            &[UsoDaFresa::Rasgo],
        )]);
        assert!(aceita(&fresa));
    }

    #[test]
    fn nao_exige_fresa_de_contorno() {
        let so_brocas = maquina(vec![
            ferramenta(1, TipoFerramenta::Broca, 5.0, &[]),
            ferramenta(2, TipoFerramenta::Broca, 35.0, &[]),
        ]);
        assert!(aceita(&so_brocas), "furadeira CNC só tem brocas");
        assert!(so_brocas.fresa_de_contorno().is_none());
    }

    #[test]
    fn perfil_valida_o_cadastro_da_maquina() {
        let mut p = crate::perfil::perfis_de_fabrica().remove(2);
        p.maquina = Some(base());
        assert!(p.validar().is_empty());
        if let Some(m) = p.maquina.as_mut() {
            m.mesa.tamanho_x = um(0);
        }
        let campos: Vec<String> = p.validar().into_iter().map(|e| e.campo).collect();
        assert_eq!(campos, ["maquina.mesa.tamanho_x"]);
    }

    #[test]
    fn perfis_de_fabrica_continuam_sem_maquina() {
        let perfis = crate::perfil::perfis_de_fabrica();
        assert_eq!(perfis.len(), 3);
        for p in &perfis {
            assert!(p.maquina.is_none(), "{}", p.identificacao.nome);
            // A chave `maquina` do JSON (não confundir com `"tipo": "maquina"`).
            let json: serde_json::Value = serde_json::from_str(&p.para_json()).expect("json");
            assert!(json.get("maquina").is_none(), "{}", p.identificacao.nome);
        }
    }

    #[test]
    fn json_antigo_sem_maquina_abre_sem_cadastro_e_regrava_igual() {
        for p in crate::perfil::perfis_de_fabrica() {
            let json = p.para_json();
            let lido: crate::perfil::Perfil = serde_json::from_str(&json).expect("ler");
            assert!(lido.maquina.is_none(), "{}", p.identificacao.nome);
            assert_eq!(lido.para_json(), json, "{}", p.identificacao.nome);
        }
    }

    #[test]
    fn perfil_com_maquina_faz_ida_e_volta() {
        let mut p = crate::perfil::perfis_de_fabrica().remove(2);
        p.maquina = Some(crate::testes_comuns::cadastro_de_maquina());
        let json = p.para_json();
        let valor: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert!(valor.get("maquina").is_some(), "o cadastro vai ao JSON");
        let lido: crate::perfil::Perfil = serde_json::from_str(&json).expect("ler");
        assert_eq!(lido, p);
        assert_eq!(lido.para_json(), json);
    }

    #[test]
    fn campos_com_padrao_quando_ausentes_no_json() {
        // Sem `comprimento_da_chapa_em` a mesa usa X; sem `usos` a fresa serve a tudo.
        let json = serde_json::json!({
            "mesa": {
                "tamanho_x": 2440.0,
                "tamanho_y": 1220.0,
                "origem": "inferior_esquerdo",
                "zero_z": "topo_da_chapa",
                "altura_segura": 10.0,
                "entrada_maxima_na_mesa": 0.0
            },
            "troca_automatica": false,
            "ferramentas": [{
                "posicao": 1,
                "nome": "Fresa 6",
                "tipo": "fresa",
                "diametro": 6.0,
                "comprimento_util": 22.0,
                "profundidade_por_passada": 5.0,
                "avanco_de_entrada": 3000,
                "avanco_de_corte": 6000,
                "rotacao": 18000
            }]
        });
        let cfg: ConfigMaquina = serde_json::from_value(json).expect("ler");
        assert_eq!(cfg.mesa.comprimento_da_chapa_em, EixoDaMesa::X);
        assert!(cfg.ferramentas[0].usos.is_empty());
        assert!(aceita(&cfg));
    }

    #[test]
    fn chave_desconhecida_no_cadastro_e_recusada_com_o_nome() {
        // Letra trocada no cadastro não pode sumir em silêncio: `uso` no lugar de `usos` vira
        // a fresa que serve a tudo. O erro tem de dizer qual chave é.
        let fresa = serde_json::json!({
            "posicao": 1,
            "nome": "Fresa 12 rasgo",
            "tipo": "fresa",
            "diametro": 12.0,
            "comprimento_util": 22.0,
            "profundidade_por_passada": 5.0,
            "avanco_de_entrada": 3000,
            "avanco_de_corte": 6000,
            "rotacao": 18000,
            "uso": ["rasgo"]
        });
        let erro = serde_json::from_value::<Ferramenta>(fresa).expect_err("`uso` não existe");
        assert!(erro.to_string().contains("`uso`"), "{erro}");

        // Chave da mesa escrita pela metade (falta `_em`): também recusada.
        let mesa = serde_json::json!({
            "tamanho_x": 2440.0,
            "tamanho_y": 1220.0,
            "origem": "inferior_esquerdo",
            "comprimento_da_chapa": "y",
            "zero_z": "topo_da_chapa",
            "altura_segura": 10.0,
            "entrada_maxima_na_mesa": 0.0
        });
        let erro = serde_json::from_value::<Mesa>(mesa).expect_err("chave errada da mesa");
        assert!(
            erro.to_string().contains("`comprimento_da_chapa`"),
            "{erro}"
        );

        // E no topo do cadastro.
        let mut json = serde_json::to_value(base()).expect("serializar");
        json["troca"] = serde_json::json!(true);
        let erro = serde_json::from_value::<ConfigMaquina>(json).expect_err("chave extra");
        assert!(erro.to_string().contains("`troca`"), "{erro}");
    }

    #[test]
    fn documento_do_perfil_de_maquina_tem_exemplo_valido() {
        const DOCUMENTO: &str = include_str!("../../../docs/perfil-de-maquina.md");
        assert!(
            DOCUMENTO.contains("ILUSTRATIVO"),
            "o exemplo precisa dizer que é ilustrativo"
        );
        let partes: Vec<&str> = DOCUMENTO.split("```json").collect();
        assert_eq!(partes.len(), 2, "um bloco ```json só");
        let bloco = partes[1].split("```").next().expect("fim do bloco");
        let cfg: ConfigMaquina = serde_json::from_str(bloco).expect("o exemplo é um ConfigMaquina");
        assert!(aceita(&cfg), "{:?}", campos_de(&cfg));
        // O documento cobre cada campo do cadastro.
        for campo in [
            "tamanho_x",
            "tamanho_y",
            "origem",
            "comprimento_da_chapa_em",
            "zero_z",
            "altura_segura",
            "entrada_maxima_na_mesa",
            "troca_automatica",
            "posicao",
            "nome",
            "tipo",
            "diametro",
            "comprimento_util",
            "profundidade_por_passada",
            "avanco_de_entrada",
            "avanco_de_corte",
            "rotacao",
            "usos",
            "corte",
            "passar_da_chapa",
            "comprimento_da_rampa",
            "passo_lateral",
            "sentido",
            "area_da_peca_pequena",
            "pele",
        ] {
            assert!(DOCUMENTO.contains(campo), "falta {campo} no documento");
        }
    }

    fn corte_base() -> ConfigCorte {
        ConfigCorte {
            passar_da_chapa: um(0),
            comprimento_da_rampa: mm(20.0),
            passo_lateral: 20,
            sentido: SentidoDoCorte::Concordante,
            area_da_peca_pequena: 0,
            pele: um(0),
        }
    }

    fn com_corte(c: ConfigCorte) -> ConfigMaquina {
        let mut m = base();
        m.corte = Some(c);
        m
    }

    #[test]
    fn corte_ausente_nao_vai_ao_json_e_json_antigo_abre() {
        let json = serde_json::to_value(base()).expect("serializar");
        assert!(json.get("corte").is_none(), "{json}");
        let antigo: ConfigMaquina = serde_json::from_value(json).expect("abrir");
        assert!(antigo.corte.is_none());
    }

    #[test]
    fn corte_faz_ida_e_volta_no_json() {
        let mut c = corte_base();
        c.sentido = SentidoDoCorte::Discordante;
        c.passar_da_chapa = um(1_000);
        c.pele = mm(1.5);
        c.area_da_peca_pequena = 400;
        let cfg = com_corte(c.clone());
        let json = serde_json::to_value(&cfg).expect("serializar");
        assert_eq!(json["corte"]["sentido"], serde_json::json!("discordante"));
        assert_eq!(json["corte"]["passo_lateral"], serde_json::json!(20));
        let volta: ConfigMaquina = serde_json::from_value(json).expect("abrir");
        assert_eq!(volta.corte, Some(c));
    }

    #[test]
    fn chave_desconhecida_no_corte_e_recusada() {
        let mut json = serde_json::to_value(com_corte(corte_base())).expect("serializar");
        json["corte"]["gira"] = serde_json::json!(true);
        let erro = serde_json::from_value::<ConfigMaquina>(json).expect_err("tem de recusar");
        assert!(erro.to_string().contains("gira"), "{erro}");
    }

    #[test]
    fn passar_da_chapa_de_zero_ate_a_entrada_na_mesa() {
        let mut m = com_corte(corte_base());
        m.mesa.entrada_maxima_na_mesa = um(5_000);
        assert!(aceita(&m));
        m.corte.as_mut().unwrap().passar_da_chapa = um(5_000);
        assert!(aceita(&m), "igual à entrada na mesa é o limite");
        m.corte.as_mut().unwrap().passar_da_chapa = um(5_001);
        assert_eq!(campos_de(&m), ["maquina.corte.passar_da_chapa"]);
        m.corte.as_mut().unwrap().passar_da_chapa = um(-1);
        assert_eq!(campos_de(&m), ["maquina.corte.passar_da_chapa"]);
    }

    #[test]
    fn comprimento_da_rampa_de_mais_de_zero_ate_500_mm() {
        let mut m = com_corte(corte_base());
        m.corte.as_mut().unwrap().comprimento_da_rampa = mm(500.0);
        assert!(aceita(&m));
        m.corte.as_mut().unwrap().comprimento_da_rampa = mm(500.001);
        assert_eq!(campos_de(&m), ["maquina.corte.comprimento_da_rampa"]);
        m.corte.as_mut().unwrap().comprimento_da_rampa = um(0);
        assert_eq!(campos_de(&m), ["maquina.corte.comprimento_da_rampa"]);
    }

    #[test]
    fn passo_lateral_de_5_a_50_por_cento() {
        let mut m = com_corte(corte_base());
        for ok in [5u8, 50] {
            m.corte.as_mut().unwrap().passo_lateral = ok;
            assert!(aceita(&m), "{ok} é o limite");
        }
        for ruim in [4u8, 51, 0, 255] {
            m.corte.as_mut().unwrap().passo_lateral = ruim;
            assert_eq!(campos_de(&m), ["maquina.corte.passo_lateral"], "{ruim}");
        }
    }

    #[test]
    fn pele_de_zero_ate_5_mm() {
        let mut m = com_corte(corte_base());
        m.corte.as_mut().unwrap().pele = mm(5.0);
        assert!(aceita(&m));
        m.corte.as_mut().unwrap().pele = mm(5.1);
        assert_eq!(campos_de(&m), ["maquina.corte.pele"]);
        m.corte.as_mut().unwrap().pele = mm(-0.1);
        assert_eq!(campos_de(&m), ["maquina.corte.pele"]);
    }
}
