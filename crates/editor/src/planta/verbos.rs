//! Os verbos da linha de comando: o que se pode digitar, com os apelidos do AutoCAD e os nomes em
//! português.
//!
//! Um [`Verbo`] é um comando do `cad2d` ([`NomeDoComando`]) ou uma coisa que só a tela faz (zoom,
//! deslocar a vista, desfazer, ligar um modo, as ferramentas de parede e abertura). A tabela
//! [`APELIDOS`] liga cada texto (sem diferença de maiúsculas, de acentos nem de `_` na frente) ao
//! verbo; [`analisar`] separa a linha em verbo e o resto (que vira a primeira resposta do comando).
//!
//! # Escolhas onde o AutoCAD tem outra letra
//!
//! - `D` abre o gerenciador de estilos de cota no AutoCAD; aqui **`D` é `DIM`** (cota linear), e
//!   `DLI`/`DAL` são a linear e a alinhada. `CONFERIR` com o Felipe.
//! - `LA` e `CAMADA` mudam a camada dos objetos escolhidos (não há gerenciador de camadas aqui);
//!   `COL`/`COR` mudam a cor; `LT`/`TIPOLINHA` o tipo de linha.
//! - `P` é `PAN` (como no AutoCAD); dentro de "Selecione objetos", `P` é a seleção anterior.
//! - `PE` (PEDIT) **não existe ainda**: o verbo é reconhecido e a linha de comando explica o
//!   caminho (`JOIN`, `EXPLODE`).

use cad2d::comandos::NomeDoComando;

/// Os modos que a linha de comando liga e desliga (`ORTHO`, `POLAR`...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModoAlternavel {
    /// F8.
    Ortogonal,
    /// F10.
    Polar,
    /// F3.
    Captura,
    /// F7.
    Grade,
    /// F9.
    Salto,
    /// F11.
    Rastreamento,
    /// F12.
    EntradaDinamica,
}

impl ModoAlternavel {
    pub fn nome(self) -> &'static str {
        match self {
            ModoAlternavel::Ortogonal => "Ortogonal",
            ModoAlternavel::Polar => "Rastreamento polar",
            ModoAlternavel::Captura => "Captura de pontos",
            ModoAlternavel::Grade => "Grade",
            ModoAlternavel::Salto => "Salto em passos",
            ModoAlternavel::Rastreamento => "Rastreamento de captura",
            ModoAlternavel::EntradaDinamica => "Entrada dinâmica",
        }
    }
}

/// Um verbo da linha de comando.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verbo {
    /// Um comando de desenho ou edição do `cad2d`.
    Cad(NomeDoComando),
    /// `ARRAY`: pergunta se é retangular ou polar.
    Array,
    /// Selecionados vão para a frente (`TOFRONT`).
    ParaFrente,
    /// Selecionados vão para trás (`TOBACK`).
    ParaTras,
    Zoom,
    Pan,
    Desfazer,
    Refazer,
    /// `SELECT`: escolhe objetos e deixa a seleção pronta (seleção prévia).
    Selecionar,
    /// `SELECT ALL` / `Ctrl+A`.
    SelecionarTudo,
    /// Desenhar parede (cria objetos do modelo).
    Parede,
    /// Inserir porta, janela ou vão numa parede (cria objetos do modelo).
    Abertura,
    /// Põe um ponto de instalação (tomada, interruptor, luz...) na parede, no piso ou no forro.
    PontoDeInstalacao,
    /// `COMANDA`: com um interruptor selecionado, liga as luzes às teclas dele (E5b).
    Comanda,
    Ligar,
    /// `REF`: liga ou desliga o desenho de referência (DWG importado) por trás da vista gerada.
    Referencia,
    Alternar(ModoAlternavel),
    /// Reconhecido, mas ainda não feito (o texto é o nome do comando).
    NaoFeito(&'static str),
}

impl Verbo {
    /// O nome em português (o que o histórico mostra).
    pub fn nome(self) -> &'static str {
        match self {
            Verbo::Cad(n) => n.nome(),
            Verbo::Array => "Arranjo",
            Verbo::ParaFrente => "Trazer para a frente",
            Verbo::ParaTras => "Enviar para trás",
            Verbo::Zoom => "Zoom",
            Verbo::Pan => "Deslocar vista",
            Verbo::Desfazer => "Desfazer",
            Verbo::Refazer => "Refazer",
            Verbo::Selecionar => "Selecionar",
            Verbo::SelecionarTudo => "Selecionar tudo",
            Verbo::Parede => "Parede",
            Verbo::Abertura => "Abertura",
            Verbo::PontoDeInstalacao => "Ponto de instalação",
            Verbo::Comanda => "Comanda",
            Verbo::Ligar => "Ligar",
            Verbo::Referencia => "Desenho de referência",
            Verbo::Alternar(m) => m.nome(),
            Verbo::NaoFeito(n) => n,
        }
    }

    /// O apelido curto do AutoCAD (ou o nome, se não há curto).
    pub fn apelido(self) -> &'static str {
        match self {
            Verbo::Cad(NomeDoComando::CotaLinear) => "DLI",
            Verbo::Cad(n) => n.apelido(),
            Verbo::Array => "AR",
            Verbo::ParaFrente => "TOFRONT",
            Verbo::ParaTras => "TOBACK",
            Verbo::Zoom => "Z",
            Verbo::Pan => "P",
            Verbo::Desfazer => "U",
            Verbo::Refazer => "REDO",
            Verbo::Selecionar => "SELECT",
            Verbo::SelecionarTudo => "SELECT ALL",
            Verbo::Parede => "PAR",
            Verbo::Abertura => "ABR",
            Verbo::PontoDeInstalacao => "PTO",
            Verbo::Comanda => "COMANDA",
            Verbo::Ligar => "LIGAR",
            Verbo::Referencia => "REF",
            Verbo::Alternar(ModoAlternavel::Ortogonal) => "ORTHO",
            Verbo::Alternar(ModoAlternavel::Polar) => "POLAR",
            Verbo::Alternar(ModoAlternavel::Captura) => "OSNAP",
            Verbo::Alternar(ModoAlternavel::Grade) => "GRID",
            Verbo::Alternar(ModoAlternavel::Salto) => "SNAP",
            Verbo::Alternar(ModoAlternavel::Rastreamento) => "OTRACK",
            Verbo::Alternar(ModoAlternavel::EntradaDinamica) => "DYN",
            Verbo::NaoFeito(n) => n,
        }
    }

    /// O verbo modifica o desenho (e, portanto, não vale com o projeto somente leitura).
    pub fn modifica(self) -> bool {
        matches!(
            self,
            Verbo::Cad(_)
                | Verbo::Array
                | Verbo::ParaFrente
                | Verbo::ParaTras
                | Verbo::Parede
                | Verbo::Abertura
                | Verbo::PontoDeInstalacao
                | Verbo::Comanda
                | Verbo::Ligar
        )
    }
}

use Verbo::{Alternar, Cad};
use cad2d::comandos::NomeDoComando as N;

/// Todos os textos que a linha de comando entende, já normalizados (maiúsculas, sem acento).
/// Apelidos do AutoCAD, nomes em inglês e nomes em português.
pub const APELIDOS: &[(&str, Verbo)] = &[
    ("L", Cad(N::Linha)),
    ("LINE", Cad(N::Linha)),
    ("LINHA", Cad(N::Linha)),
    ("PL", Cad(N::Polilinha)),
    ("PLINE", Cad(N::Polilinha)),
    ("POLILINHA", Cad(N::Polilinha)),
    ("C", Cad(N::Circulo)),
    ("CIRCLE", Cad(N::Circulo)),
    ("CIRCULO", Cad(N::Circulo)),
    ("A", Cad(N::Arco)),
    ("ARC", Cad(N::Arco)),
    ("ARCO", Cad(N::Arco)),
    ("REC", Cad(N::Retangulo)),
    ("RECTANG", Cad(N::Retangulo)),
    ("RECTANGLE", Cad(N::Retangulo)),
    ("RETANGULO", Cad(N::Retangulo)),
    ("T", Cad(N::Texto)),
    ("DT", Cad(N::Texto)),
    ("TEXT", Cad(N::Texto)),
    ("DTEXT", Cad(N::Texto)),
    ("TEXTO", Cad(N::Texto)),
    ("MT", Cad(N::TextoMultilinha)),
    ("MTEXT", Cad(N::TextoMultilinha)),
    ("TEXTOMULTILINHA", Cad(N::TextoMultilinha)),
    ("PO", Cad(N::Ponto)),
    ("POINT", Cad(N::Ponto)),
    ("PONTO", Cad(N::Ponto)),
    ("D", Cad(N::CotaLinear)),
    ("DIM", Cad(N::CotaLinear)),
    ("COTA", Cad(N::CotaLinear)),
    ("DLI", Cad(N::CotaLinear)),
    ("DIMLINEAR", Cad(N::CotaLinear)),
    ("DAL", Cad(N::CotaAlinhada)),
    ("DIMALIGNED", Cad(N::CotaAlinhada)),
    ("COTAALINHADA", Cad(N::CotaAlinhada)),
    ("H", Cad(N::Hachura)),
    ("HATCH", Cad(N::Hachura)),
    ("HACHURA", Cad(N::Hachura)),
    ("M", Cad(N::Mover)),
    ("MOVE", Cad(N::Mover)),
    ("MOVER", Cad(N::Mover)),
    ("CO", Cad(N::Copiar)),
    ("CP", Cad(N::Copiar)),
    ("COPY", Cad(N::Copiar)),
    ("COPIAR", Cad(N::Copiar)),
    ("RO", Cad(N::Girar)),
    ("ROTATE", Cad(N::Girar)),
    ("GIRAR", Cad(N::Girar)),
    ("SC", Cad(N::Escalar)),
    ("SCALE", Cad(N::Escalar)),
    ("ESCALAR", Cad(N::Escalar)),
    ("MI", Cad(N::Espelhar)),
    ("MIRROR", Cad(N::Espelhar)),
    ("ESPELHAR", Cad(N::Espelhar)),
    ("AR", Verbo::Array),
    ("ARRAY", Verbo::Array),
    ("ARRANJO", Verbo::Array),
    ("ARRAYRECT", Cad(N::ArranjoRetangular)),
    ("ARRANJORETANGULAR", Cad(N::ArranjoRetangular)),
    ("ARRAYPOLAR", Cad(N::ArranjoPolar)),
    ("ARRANJOPOLAR", Cad(N::ArranjoPolar)),
    ("E", Cad(N::Apagar)),
    ("ERASE", Cad(N::Apagar)),
    ("DELETE", Cad(N::Apagar)),
    ("APAGAR", Cad(N::Apagar)),
    ("TR", Cad(N::Aparar)),
    ("TRIM", Cad(N::Aparar)),
    ("APARAR", Cad(N::Aparar)),
    ("EX", Cad(N::Estender)),
    ("EXTEND", Cad(N::Estender)),
    ("ESTENDER", Cad(N::Estender)),
    ("O", Cad(N::Deslocar)),
    ("OFFSET", Cad(N::Deslocar)),
    ("DESLOCAR", Cad(N::Deslocar)),
    ("F", Cad(N::Concordar)),
    ("FILLET", Cad(N::Concordar)),
    ("CONCORDAR", Cad(N::Concordar)),
    ("CHA", Cad(N::Chanfrar)),
    ("CHAMFER", Cad(N::Chanfrar)),
    ("CHANFRAR", Cad(N::Chanfrar)),
    ("S", Cad(N::Esticar)),
    ("STRETCH", Cad(N::Esticar)),
    ("ESTICAR", Cad(N::Esticar)),
    ("BR", Cad(N::Quebrar)),
    ("BREAK", Cad(N::Quebrar)),
    ("QUEBRAR", Cad(N::Quebrar)),
    ("LEN", Cad(N::Alongar)),
    ("LENGTHEN", Cad(N::Alongar)),
    ("ALONGAR", Cad(N::Alongar)),
    ("J", Cad(N::Unir)),
    ("JOIN", Cad(N::Unir)),
    ("UNIR", Cad(N::Unir)),
    ("X", Cad(N::Explodir)),
    ("EXPLODE", Cad(N::Explodir)),
    ("EXPLODIR", Cad(N::Explodir)),
    ("DR", Cad(N::OrdemDeDesenho)),
    ("DRAWORDER", Cad(N::OrdemDeDesenho)),
    ("ORDEM", Cad(N::OrdemDeDesenho)),
    ("TOFRONT", Verbo::ParaFrente),
    ("FRENTE", Verbo::ParaFrente),
    ("TOBACK", Verbo::ParaTras),
    ("TRAS", Verbo::ParaTras),
    ("MA", Cad(N::IgualarPropriedades)),
    ("MATCHPROP", Cad(N::IgualarPropriedades)),
    ("IGUALAR", Cad(N::IgualarPropriedades)),
    ("LA", Cad(N::MudarCamada)),
    ("LAYER", Cad(N::MudarCamada)),
    ("CAMADA", Cad(N::MudarCamada)),
    ("COL", Cad(N::MudarCor)),
    ("COLOR", Cad(N::MudarCor)),
    ("COR", Cad(N::MudarCor)),
    ("LT", Cad(N::MudarTipoDeLinha)),
    ("LINETYPE", Cad(N::MudarTipoDeLinha)),
    ("TIPOLINHA", Cad(N::MudarTipoDeLinha)),
    ("Z", Verbo::Zoom),
    ("ZOOM", Verbo::Zoom),
    ("P", Verbo::Pan),
    ("PAN", Verbo::Pan),
    ("DESLOCARVISTA", Verbo::Pan),
    ("U", Verbo::Desfazer),
    ("UNDO", Verbo::Desfazer),
    ("DESFAZER", Verbo::Desfazer),
    ("REDO", Verbo::Refazer),
    ("REFAZER", Verbo::Refazer),
    ("SELECT", Verbo::Selecionar),
    ("SELECIONAR", Verbo::Selecionar),
    ("SELECTALL", Verbo::SelecionarTudo),
    ("SELECIONARTUDO", Verbo::SelecionarTudo),
    ("PAR", Verbo::Parede),
    ("PAREDE", Verbo::Parede),
    ("WALL", Verbo::Parede),
    ("ABR", Verbo::Abertura),
    ("ABERTURA", Verbo::Abertura),
    ("OPENING", Verbo::Abertura),
    ("PTO", Verbo::PontoDeInstalacao),
    ("PONTODEINSTALACAO", Verbo::PontoDeInstalacao),
    ("INSTALACAO", Verbo::PontoDeInstalacao),
    ("COMANDA", Verbo::Comanda),
    ("CMD", Verbo::Comanda),
    ("LIGAR", Verbo::Ligar),
    ("LIG", Verbo::Ligar),
    ("REFERENCIA", Verbo::Referencia),
    ("REF", Verbo::Referencia),
    ("ORTHO", Alternar(ModoAlternavel::Ortogonal)),
    ("ORTOGONAL", Alternar(ModoAlternavel::Ortogonal)),
    ("POLAR", Alternar(ModoAlternavel::Polar)),
    ("OSNAP", Alternar(ModoAlternavel::Captura)),
    ("CAPTURA", Alternar(ModoAlternavel::Captura)),
    ("GRID", Alternar(ModoAlternavel::Grade)),
    ("GRADE", Alternar(ModoAlternavel::Grade)),
    ("SNAP", Alternar(ModoAlternavel::Salto)),
    ("SALTO", Alternar(ModoAlternavel::Salto)),
    ("OTRACK", Alternar(ModoAlternavel::Rastreamento)),
    ("RASTREAMENTO", Alternar(ModoAlternavel::Rastreamento)),
    ("DYN", Alternar(ModoAlternavel::EntradaDinamica)),
    ("DYNMODE", Alternar(ModoAlternavel::EntradaDinamica)),
    ("PE", Verbo::NaoFeito("PEDIT")),
    ("PEDIT", Verbo::NaoFeito("PEDIT")),
];

/// O texto sem acento, em maiúsculas e sem os marcadores `_`, `.` e `'` da frente.
pub fn normalizar(texto: &str) -> String {
    texto
        .trim()
        .trim_start_matches(['_', '.', '\''])
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ç' | 'Ç' => 'C',
            c => c.to_uppercase().next().unwrap_or(c),
        })
        .collect()
}

/// O verbo de um texto (só o nome, sem argumentos).
pub fn verbo_de(texto: &str) -> Option<Verbo> {
    let n = normalizar(texto);
    APELIDOS.iter().find(|(a, _)| *a == n).map(|(_, v)| *v)
}

/// O que a linha digitada diz.
#[derive(Clone, Debug, PartialEq)]
pub enum Analise {
    /// Linha vazia (Enter).
    Vazia,
    /// Um verbo, e o resto da linha (a primeira resposta do comando), se houver.
    Comando { verbo: Verbo, resto: Option<String> },
    /// Não é nenhum comando (o texto como veio, cortado em 40 caracteres).
    Desconhecido(String),
}

/// Maior tamanho de linha que se analisa (o resto é ignorado).
pub const MAXIMO_DA_LINHA: usize = 512;

/// Separa a linha digitada em verbo e resto. `SELECT ALL` vira o verbo `SelecionarTudo`; o resto é
/// entregue ao comando como a primeira resposta (por exemplo `ZOOM E`, `O 18`, `L 0,0`).
pub fn analisar(linha: &str) -> Analise {
    let linha: String = linha.chars().take(MAXIMO_DA_LINHA).collect();
    let t = linha.trim();
    if t.is_empty() {
        return Analise::Vazia;
    }
    let (primeiro, resto) = match t.find(char::is_whitespace) {
        Some(i) => (&t[..i], Some(t[i..].trim()).filter(|r| !r.is_empty())),
        None => (t, None),
    };
    match verbo_de(primeiro) {
        Some(Verbo::Selecionar)
            if resto.is_some_and(|r| normalizar(r) == "ALL" || normalizar(r) == "TUDO") =>
        {
            Analise::Comando {
                verbo: Verbo::SelecionarTudo,
                resto: None,
            }
        }
        Some(verbo) => Analise::Comando {
            verbo,
            resto: resto.map(str::to_owned),
        },
        None => Analise::Desconhecido(t.chars().take(40).collect()),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn apelidos_do_autocad_da_decisao_do_felipe() {
        let casos: &[(&str, Verbo)] = &[
            ("L", Cad(N::Linha)),
            ("C", Cad(N::Circulo)),
            ("TR", Cad(N::Aparar)),
            ("O", Cad(N::Deslocar)),
            ("F", Cad(N::Concordar)),
            ("J", Cad(N::Unir)),
            ("BR", Cad(N::Quebrar)),
            ("M", Cad(N::Mover)),
            ("CO", Cad(N::Copiar)),
            ("RO", Cad(N::Girar)),
            ("SC", Cad(N::Escalar)),
            ("MI", Cad(N::Espelhar)),
            ("S", Cad(N::Esticar)),
            ("E", Cad(N::Apagar)),
            ("X", Cad(N::Explodir)),
            ("LA", Cad(N::MudarCamada)),
            ("D", Cad(N::CotaLinear)),
            ("PE", Verbo::NaoFeito("PEDIT")),
            ("PL", Cad(N::Polilinha)),
            ("REC", Cad(N::Retangulo)),
            ("A", Cad(N::Arco)),
            ("T", Cad(N::Texto)),
            ("H", Cad(N::Hachura)),
            ("Z", Verbo::Zoom),
            ("EX", Cad(N::Estender)),
            ("CHA", Cad(N::Chanfrar)),
            ("LEN", Cad(N::Alongar)),
            ("MA", Cad(N::IgualarPropriedades)),
            ("PAR", Verbo::Parede),
            ("ABR", Verbo::Abertura),
            ("U", Verbo::Desfazer),
            ("P", Verbo::Pan),
        ];
        for (texto, esperado) in casos {
            assert_eq!(verbo_de(texto), Some(*esperado), "{texto}");
            assert_eq!(
                verbo_de(&texto.to_lowercase()),
                Some(*esperado),
                "{texto} minúsculo"
            );
        }
    }

    #[test]
    fn nomes_em_portugues_e_ingles_com_acento_e_caixa() {
        assert_eq!(verbo_de("círculo"), Some(Cad(N::Circulo)));
        assert_eq!(verbo_de("Retângulo"), Some(Cad(N::Retangulo)));
        assert_eq!(verbo_de("RETANGULO"), Some(Cad(N::Retangulo)));
        assert_eq!(verbo_de("_line"), Some(Cad(N::Linha)));
        assert_eq!(verbo_de("TRIM"), Some(Cad(N::Aparar)));
        assert_eq!(verbo_de("aparar"), Some(Cad(N::Aparar)));
        assert_eq!(verbo_de("PAREDE"), Some(Verbo::Parede));
        assert_eq!(verbo_de("abertura"), Some(Verbo::Abertura));
        assert_eq!(verbo_de("ZOOM"), Some(Verbo::Zoom));
    }

    #[test]
    fn todo_comando_do_cad2d_tem_um_texto_na_tabela() {
        for n in NomeDoComando::TODOS {
            let tem_nome = APELIDOS.iter().any(|(_, v)| *v == Cad(*n));
            assert!(tem_nome, "{n:?} sem texto na tabela de apelidos");
        }
    }

    #[test]
    fn a_tabela_nao_repete_texto() {
        let mut vistos = std::collections::HashSet::new();
        for (a, _) in APELIDOS {
            assert!(vistos.insert(*a), "texto repetido: {a}");
            assert_eq!(&normalizar(a), a, "{a} não está normalizado");
        }
    }

    #[test]
    fn analisar_separa_o_verbo_do_resto() {
        assert_eq!(analisar(""), Analise::Vazia);
        assert_eq!(analisar("   \t "), Analise::Vazia);
        assert_eq!(
            analisar("l"),
            Analise::Comando {
                verbo: Cad(N::Linha),
                resto: None
            }
        );
        assert_eq!(
            analisar("  ZOOM   E "),
            Analise::Comando {
                verbo: Verbo::Zoom,
                resto: Some("E".into())
            }
        );
        assert_eq!(
            analisar("O 18"),
            Analise::Comando {
                verbo: Cad(N::Deslocar),
                resto: Some("18".into())
            }
        );
        assert_eq!(
            analisar("select all"),
            Analise::Comando {
                verbo: Verbo::SelecionarTudo,
                resto: None
            }
        );
        assert_eq!(analisar("XYZZY"), Analise::Desconhecido("XYZZY".into()));
    }

    #[test]
    fn linha_hostil_nao_da_panico() {
        for t in [
            "\u{0}",
            "💥💥💥",
            "ÇÇÇ",
            &"L".repeat(100_000),
            "\n\n",
            "L\u{200b}",
            "٣٤٥",
            "ǅ",
        ] {
            let _ = analisar(t);
        }
        match analisar(&"é".repeat(2000)) {
            Analise::Desconhecido(t) => assert!(t.chars().count() <= 40),
            outro => panic!("{outro:?}"),
        }
    }
}
