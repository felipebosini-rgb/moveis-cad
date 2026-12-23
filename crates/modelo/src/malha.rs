//! Objetos de malha importados e recursos (texturas e malhas guardadas uma vez só).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
use crate::apresentacao::Etiqueta;
use crate::geometria::Transformacao;
use crate::id::Id;

/// Textura ou malha guardada uma vez só no arquivo, identificada pelo próprio conteúdo
/// (fica em `recursos/<hash>.<extensao>` dentro do pacote).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recurso {
    /// Impressão digital do conteúdo em hexadecimal (o algoritmo é do pacote `arquivo`).
    pub hash: String,
    /// Extensão sem ponto, que também diz o tipo (`png`, `jpg`, `glb`...).
    pub extensao: String,
    /// Nome do arquivo de onde veio.
    pub nome_original: String,
}

/// Eixo local de um objeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eixo {
    X,
    Y,
    Z,
}

/// Dicas de chapa vindas do plugin do SketchUp. Geram só uma sugestão: o objeto de malha nunca
/// vira chapa sozinho.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DicasChapa {
    pub comprimento: f64,
    pub largura: f64,
    pub espessura: f64,
    /// Nome do material como veio do plugin.
    pub material: Option<String>,
    /// Eixo local da malha que corresponde à espessura.
    pub eixo_espessura: Eixo,
}

/// Uma parte da cena importada: um nó com malha ou um corpo solto dele. Os índices são os da
/// cena lida do recurso (`Cena::nos` e `No::corpos` do pacote `importador`), então só valem
/// para a mesma unidade ([`ObjetoMalha::mm_por_unidade`]) com que a cena foi lida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParteDaMalha {
    /// Índice do nó em `Cena::nos`.
    pub no: usize,
    /// Índice do corpo solto em `No::corpos`; `None` = a malha inteira do nó (todos os
    /// corpos, se houver mais de um).
    pub corpo: Option<usize>,
}

/// Menor `mm_por_unidade` aceito (um micrômetro por unidade do arquivo).
pub const MM_POR_UNIDADE_MINIMO: f64 = 1e-6;
/// Maior `mm_por_unidade` aceito (um milhão de metros por unidade): além disso a cena é
/// degenerada (coordenadas que estouram a precisão).
pub const MM_POR_UNIDADE_MAXIMO: f64 = 1e9;
/// Quantas partes ocultas (e partes em quarentena / impressões) um objeto de malha pode ter:
/// acima disso o arquivo é tratado como hostil. Um modelo de 100 mil nós com 10 corpos cada cabe.
pub const MAX_PARTES_OCULTAS: usize = 1_000_000;
/// Quantos códigos de quarentena um objeto de malha pode listar no máximo.
pub const MAX_CODIGOS_QUARENTENA: usize = 1_024;

/// Quarentena de um objeto de malha inteiro: os códigos `B..` que causaram o isolamento,
/// ordenados, sem repetição e nunca vazios. Guardados em texto para `modelo` não depender de
/// `inspecao`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quarentena {
    pub codigos: Vec<String>,
}

/// Chave que identifica o laudo de inspeção guardado no pacote `.axarq`, em
/// `laudos/<hash>-<mm_por_unidade em texto canônico>-v<versao>.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChaveDoLaudo {
    /// SHA-256 em hexadecimal minúsculo (64 caracteres) do recurso examinado.
    pub hash_recurso: String,
    /// Unidade em milímetros por unidade usada no exame (finito, em
    /// [`MM_POR_UNIDADE_MINIMO`]..=[`MM_POR_UNIDADE_MAXIMO`]).
    pub mm_por_unidade: f64,
    /// Versão das regras de inspeção (`inspecao::VERSAO_REGRAS_PADRAO`) usada no exame.
    pub versao_regras: u32,
}

impl ChaveDoLaudo {
    /// Texto canônico de `mm_por_unidade` usado no nome do arquivo do laudo dentro de `laudos/`.
    pub fn mm_canonico(mm_por_unidade: f64) -> String {
        let v = if mm_por_unidade == 0.0 {
            0.0
        } else {
            mm_por_unidade
        };
        format!("{v}")
    }

    /// Nome do arquivo do laudo dentro da pasta `laudos/` do pacote `.axarq`:
    /// `<hash>-<mm_por_unidade em texto canônico>-v<versao>.json`.
    pub fn nome_arquivo(&self) -> String {
        format!(
            "{}-{}-v{}.json",
            self.hash_recurso,
            Self::mm_canonico(self.mm_por_unidade),
            self.versao_regras
        )
    }
}

/// A impressão de uma parte oculta (ou em quarentena), gravada na importação: o que a parte era
/// **naquela** leitura do modelo. Os índices de [`ParteDaMalha`] dependem do algoritmo e dos
/// parâmetros do importador; ao abrir o projeto, se a leitura de hoje não der a mesma impressão:
/// - para partes ocultas: a parte **não** é escondida (melhor mostrar a decoração duplicada sobre
///   a chapa do que sumir com outra peça) e o programa avisa;
/// - para partes em quarentena: a parte **continua isolada** (o seguro é manter em quarentena) e
///   o programa avisa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpressaoDaParte {
    /// A parte a que a impressão pertence.
    pub parte: ParteDaMalha,
    /// Quantos triângulos tem o nó (ou o corpo solto).
    pub triangulos: u32,
    /// Caixa da parte no mundo (mínimo x, y, z e máximo x, y, z), em décimos de milímetro, com
    /// o eixo para cima e a unidade já aplicados e a posição do objeto fora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caixa: Option<[i64; 6]>,
}

fn eh_falso(v: &bool) -> bool {
    !*v
}

/// Modelo importado (glTF, OBJ, Collada, 3DS ou plugin do SketchUp), guardado como recurso.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetoMalha {
    pub ambiente: Id<Ambiente>,
    /// A malha (.glb) guardada no arquivo (versão limpa quando passou pela inspeção).
    pub recurso: Id<Recurso>,
    pub nome: String,
    /// Posição e rotação do objeto, **relativa ao piso do nível do ambiente** (como a do
    /// [`Movel`]): a cota Z é a altura acima desse piso, então a decoração num pavimento elevado
    /// fica no piso dele. A cota absoluta na obra é `Projeto::posicao_da_malha_na_obra`. A
    /// importação põe a base no piso do ambiente (Z mínimo = 0) e a reimportação do IFC lê a cota
    /// do mesmo jeito.
    pub posicao: Transformacao,
    pub dicas: Option<DicasChapa>,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Partes do modelo que **não** aparecem nem entram na seleção: as que viraram chapa na
    /// importação (a decoração é só o resto). Vazio = o modelo inteiro. Ausente no JSON vale
    /// vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partes_ocultas: Vec<ParteDaMalha>,
    /// Quantos milímetros vale uma unidade do arquivo, quando a pessoa escolheu a unidade
    /// (OBJ e 3DS não dizem a unidade; glTF e Collada dizem e não entram aqui). `None` = a
    /// do arquivo (para OBJ e 3DS, milímetro). Precisa estar entre [`MM_POR_UNIDADE_MINIMO`] e
    /// [`MM_POR_UNIDADE_MAXIMO`]. Ausente
    /// no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mm_por_unidade: Option<f64>,
    /// A impressão de cada parte de [`ObjetoMalha::partes_ocultas`] no momento da importação
    /// (ver [`ImpressaoDaParte`]). Ausente no JSON vale vazio (projetos antigos): as partes sem
    /// impressão são escondidas como sempre. No máximo [`MAX_PARTES_OCULTAS`], sem partes
    /// repetidas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impressoes_das_partes: Vec<ImpressaoDaParte>,
    /// Bloco inteiro isolado em quarentena. Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarentena: Option<Quarentena>,
    /// Partes do bloco isoladas em quarentena (ordenadas, sem repetição, no máximo
    /// [`MAX_PARTES_OCULTAS`]). Ausente no JSON vale vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partes_em_quarentena: Vec<ParteDaMalha>,
    /// Impressões das partes em quarentena (ordenadas por `parte`, sem repetição, no máximo
    /// [`MAX_PARTES_OCULTAS`]). Se a impressão não conferir ao reabrir, a parte continua isolada
    /// e o programa avisa. Ausente no JSON vale vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impressoes_das_partes_em_quarentena: Vec<ImpressaoDaParte>,
    /// A pessoa apertou "Liberar mesmo assim": o bloco não volta à quarentena por laudo.
    /// Ausente no JSON vale `false`.
    #[serde(default, skip_serializing_if = "eh_falso")]
    pub liberado_pela_pessoa: bool,
    /// O arquivo original como veio, guardado apenas quando alguma correção automática mudou o
    /// visual. Precisa existir na tabela de recursos e ser diferente de `recurso`.
    /// Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurso_original: Option<Id<Recurso>>,
    /// Chave do laudo de inspeção guardado em `laudos/` no pacote `.axarq`.
    /// Ausente no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laudo: Option<ChaveDoLaudo>,
    /// Receita do eletrodoméstico gerado por código (ver [`ObjetoParametrico`]): o `recurso` é o
    /// GLB que ela gerou. `None` = decoração comum. Ausente no JSON vale `None`; receita que este
    /// programa não entende também vira `None` ao ler (o objeto segue como decoração).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "ler_parametrico"
    )]
    pub parametrico: Option<ObjetoParametrico>,
}

impl ObjetoMalha {
    /// Verdadeiro quando o bloco inteiro está isolado em quarentena.
    pub fn em_quarentena(&self) -> bool {
        self.quarentena.is_some()
    }

    /// Verdadeiro quando o bloco inteiro ou alguma de suas partes está em quarentena.
    pub fn tem_quarentena(&self) -> bool {
        self.quarentena.is_some() || !self.partes_em_quarentena.is_empty()
    }
}

/// Acabamento de um eletrodoméstico gerado por código.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcabamentoDoObjeto {
    Inox,
    Branco,
    Preto,
    /// Metal cromado (torneiras, chuveiros, perfis de box).
    Cromado,
}

/// Como são as portas de uma geladeira: uma porta, duas (freezer em cima ou embaixo) ou duas lado a lado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortasDaGeladeira {
    Uma,
    Duplex,
    Inversa,
    LadoALado,
}

/// Por onde a lavadora abre: pela frente (porta redonda) ou por cima (tampa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AberturaDaLavadora {
    Frontal,
    Superior,
}

/// Como é a cuba de banheiro: de apoio (redonda ou retangular, sobre o tampo) ou de embutir (a
/// borda assenta no tampo e a cuba pende abaixo dele).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaDaCuba {
    ApoioRedonda,
    ApoioRetangular,
    Embutir,
}

/// Como a torneira é montada: na bancada (bica baixa ou alta) ou na parede.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MontagemDaTorneira {
    BancadaBaixa,
    BancadaAlta,
    Parede,
}

/// O tipo de um eletrodoméstico gerado por código e o que o diferencia (portas, bocas, indução,
/// abertura, coluna, pé...). O JSON usa a etiqueta `tipo` (`{"tipo": "fogao", "bocas": 4}`). Os
/// tipos de louça e metal (PR 7) vêm depois dos eletrodomésticos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoParametrico {
    Geladeira { portas: PortasDaGeladeira },
    Fogao { bocas: u8 },
    Cooktop { bocas: u8, inducao: bool },
    Forno,
    MicroOndas,
    Coifa { ilha: bool },
    LavaLoucas,
    Lavadora { abertura: AberturaDaLavadora },
    Secadora,
    Tanque { com_coluna: bool },
    Televisor { com_pe: bool },
    ArCondicionado,
    Bacia { com_caixa: bool },
    CubaDeBanheiro { forma: FormaDaCuba },
    Lavatorio { com_coluna: bool },
    PiaDeCozinha { duas_cubas: bool },
    Torneira { montagem: MontagemDaTorneira },
    Chuveiro { de_parede: bool },
    BoxDeVidro { de_canto: bool },
    Banheira { de_embutir: bool },
}

/// A receita de um eletrodoméstico gerado por código: a medida do que o manual diz (largura,
/// profundidade, altura em mm, nessa ordem, eixos X, Y e Z), a folga total do nicho em cada eixo
/// e o acabamento. O `ObjetoMalha` guarda a receita junto do GLB que ela gerou. A biblioteca da empresa
/// guarda a mesma receita em JSON e a lê de volta com o mesmo formato (quem lê confere com `e_valida`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetoParametrico {
    pub tipo: TipoParametrico,
    /// Largura, profundidade e altura (X, Y, Z), em mm.
    pub medida_mm: [f64; 3],
    /// Folga total do nicho em cada eixo, em mm (pode ser negativa: embutidos).
    pub folga_mm: [f64; 3],
    pub acabamento: AcabamentoDoObjeto,
}

/// Faixas de medida (mm) aceitas por tipo, em X, Y e Z, para validar e para a tela: faixas largas
/// que cobrem os tamanhos comuns, não as medidas de um fabricante.
pub fn limites_do_tipo(tipo: &TipoParametrico) -> [[f64; 2]; 3] {
    match tipo {
        TipoParametrico::Geladeira { .. } => [[450.0, 1300.0], [450.0, 950.0], [700.0, 2300.0]],
        TipoParametrico::Fogao { .. } => [[400.0, 1200.0], [400.0, 900.0], [500.0, 1200.0]],
        TipoParametrico::Cooktop { .. } => [[200.0, 1200.0], [300.0, 700.0], [60.0, 200.0]],
        TipoParametrico::Forno => [[400.0, 900.0], [350.0, 700.0], [300.0, 900.0]],
        TipoParametrico::MicroOndas => [[300.0, 700.0], [250.0, 600.0], [150.0, 500.0]],
        TipoParametrico::Coifa { .. } => [[400.0, 1500.0], [300.0, 900.0], [300.0, 1200.0]],
        TipoParametrico::LavaLoucas => [[400.0, 900.0], [400.0, 800.0], [600.0, 1000.0]],
        TipoParametrico::Lavadora { .. } | TipoParametrico::Secadora => {
            [[400.0, 900.0], [400.0, 900.0], [600.0, 1200.0]]
        }
        TipoParametrico::Tanque { .. } => [[400.0, 1200.0], [300.0, 800.0], [200.0, 1000.0]],
        TipoParametrico::Televisor { .. } => [[400.0, 2500.0], [30.0, 400.0], [300.0, 1200.0]],
        TipoParametrico::ArCondicionado => [[500.0, 1200.0], [150.0, 400.0], [200.0, 500.0]],
        TipoParametrico::Bacia { com_caixa } => {
            if *com_caixa {
                [[300.0, 500.0], [500.0, 800.0], [600.0, 900.0]]
            } else {
                [[300.0, 500.0], [400.0, 700.0], [350.0, 500.0]]
            }
        }
        TipoParametrico::CubaDeBanheiro { forma } => match forma {
            FormaDaCuba::ApoioRedonda => [[300.0, 600.0], [300.0, 600.0], [80.0, 250.0]],
            FormaDaCuba::ApoioRetangular => [[350.0, 700.0], [250.0, 500.0], [80.0, 250.0]],
            FormaDaCuba::Embutir => [[300.0, 700.0], [250.0, 500.0], [120.0, 250.0]],
        },
        TipoParametrico::Lavatorio { com_coluna } => {
            if *com_coluna {
                [[400.0, 700.0], [300.0, 600.0], [700.0, 1000.0]]
            } else {
                [[350.0, 600.0], [250.0, 450.0], [120.0, 200.0]]
            }
        }
        TipoParametrico::PiaDeCozinha { duas_cubas } => {
            let l = if *duas_cubas {
                [700.0, 1100.0]
            } else {
                [400.0, 700.0]
            };
            [l, [350.0, 500.0], [120.0, 250.0]]
        }
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa => [[40.0, 80.0], [120.0, 200.0], [150.0, 200.0]],
            MontagemDaTorneira::BancadaAlta => [[40.0, 80.0], [180.0, 300.0], [300.0, 400.0]],
            MontagemDaTorneira::Parede => [[40.0, 120.0], [120.0, 300.0], [60.0, 120.0]],
        },
        TipoParametrico::Chuveiro { de_parede } => {
            if *de_parede {
                [[180.0, 300.0], [350.0, 450.0], [80.0, 200.0]]
            } else {
                [[180.0, 320.0], [180.0, 320.0], [80.0, 200.0]]
            }
        }
        TipoParametrico::BoxDeVidro { de_canto } => {
            if *de_canto {
                [[700.0, 1100.0], [700.0, 1100.0], [1500.0, 2300.0]]
            } else {
                [[600.0, 1500.0], [20.0, 100.0], [1500.0, 2300.0]]
            }
        }
        TipoParametrico::Banheira { de_embutir } => {
            if *de_embutir {
                [[1200.0, 1800.0], [600.0, 900.0], [380.0, 500.0]]
            } else {
                [[1400.0, 2000.0], [600.0, 900.0], [450.0, 700.0]]
            }
        }
    }
}

/// Números de bocas aceitos pelo tipo (vazio para tipos sem bocas).
pub fn bocas_aceitas(tipo: &TipoParametrico) -> &'static [u8] {
    match tipo {
        TipoParametrico::Fogao { .. } => &[4, 5, 6],
        TipoParametrico::Cooktop { .. } => &[2, 4, 5],
        _ => &[],
    }
}

/// Folga de nicho que não é aplicável ao eixo (Z do fogão e do cooktop, Z da coifa, Z da lavadora de
/// tampa e do tanque): a folga guardada ali é ignorada e a tela mostra "livre".
pub fn folga_aplicavel(tipo: &TipoParametrico) -> [bool; 3] {
    match tipo {
        TipoParametrico::Fogao { .. }
        | TipoParametrico::Cooktop { .. }
        | TipoParametrico::Coifa { .. }
        // A lavadora de tampa abre por cima: a altura não tem folga; o tanque, também.
        | TipoParametrico::Lavadora {
            abertura: AberturaDaLavadora::Superior,
        }
        | TipoParametrico::Tanque { .. }
        // A bacia tem folga de lado e à frente, e a altura não tem folga.
        | TipoParametrico::Bacia { .. } => [true, true, false],
        _ => [true, true, true],
    }
}

/// Folga aceita em cada eixo, em mm (finita e dentro desta faixa). A máxima é 600 mm porque a bacia
/// pede 600 mm à frente (PR 7); as outras folgas ficam bem abaixo disso.
pub const FOLGA_MINIMA_MM: f64 = -200.0;
pub const FOLGA_MAXIMA_MM: f64 = 600.0;

/// O que está errado numa receita (ver [`ObjetoParametrico::defeito`]).
#[derive(Clone, Debug, PartialEq)]
pub enum DefeitoParametrico {
    /// Um número que não é finito (campo: `medida_mm`, `folga_mm`).
    NaoFinito { campo: &'static str },
    /// Medida ou folga fora da faixa do tipo.
    ForaDaFaixa {
        campo: &'static str,
        minimo: f64,
        maximo: f64,
    },
    /// Número de bocas que o tipo não tem.
    BocasNaoAceitas { aceitas: &'static [u8] },
}

impl ObjetoParametrico {
    /// O primeiro defeito da receita, se houver: medidas finitas nos limites do tipo, folga finita
    /// em [`FOLGA_MINIMA_MM`]..=[`FOLGA_MAXIMA_MM`] e bocas aceitas.
    pub fn defeito(&self) -> Option<DefeitoParametrico> {
        if self.medida_mm.iter().any(|v| !v.is_finite()) {
            return Some(DefeitoParametrico::NaoFinito { campo: "medida_mm" });
        }
        if self.folga_mm.iter().any(|v| !v.is_finite()) {
            return Some(DefeitoParametrico::NaoFinito { campo: "folga_mm" });
        }
        let limites = limites_do_tipo(&self.tipo);
        for (eixo, [minimo, maximo]) in limites.iter().enumerate() {
            let v = self.medida_mm[eixo];
            if v < *minimo || v > *maximo {
                return Some(DefeitoParametrico::ForaDaFaixa {
                    campo: "medida_mm",
                    minimo: *minimo,
                    maximo: *maximo,
                });
            }
        }
        for v in &self.folga_mm {
            if *v < FOLGA_MINIMA_MM || *v > FOLGA_MAXIMA_MM {
                return Some(DefeitoParametrico::ForaDaFaixa {
                    campo: "folga_mm",
                    minimo: FOLGA_MINIMA_MM,
                    maximo: FOLGA_MAXIMA_MM,
                });
            }
        }
        let aceitas = bocas_aceitas(&self.tipo);
        let bocas = match self.tipo {
            TipoParametrico::Fogao { bocas } | TipoParametrico::Cooktop { bocas, .. } => {
                Some(bocas)
            }
            _ => None,
        };
        if let Some(bocas) = bocas
            && !aceitas.contains(&bocas)
        {
            return Some(DefeitoParametrico::BocasNaoAceitas { aceitas });
        }
        None
    }

    /// Verdadeiro quando a receita não tem defeito (ver [`ObjetoParametrico::defeito`]).
    pub fn e_valida(&self) -> bool {
        self.defeito().is_none()
    }
}

/// Captura genérica de um valor JSON, para ler a receita com tolerância: receita que não se
/// entende (tipo de uma versão futura, valor fora do formato) vira `None` e o objeto segue como
/// decoração, sem impedir o projeto de abrir. Não usa `serde_json` (o `modelo` não depende dele).
#[derive(Deserialize)]
#[serde(untagged)]
enum Bruto {
    Nulo(()),
    Logico(bool),
    Numero(f64),
    Texto(String),
    Lista(Vec<Bruto>),
    Mapa(BTreeMap<String, Bruto>),
}

impl Bruto {
    fn texto(&self) -> Option<&str> {
        match self {
            Bruto::Texto(t) => Some(t),
            _ => None,
        }
    }

    fn numero(&self) -> Option<f64> {
        match self {
            Bruto::Numero(n) => Some(*n),
            _ => None,
        }
    }

    fn trio(&self) -> Option<[f64; 3]> {
        match self {
            Bruto::Lista(v) if v.len() == 3 => {
                Some([v[0].numero()?, v[1].numero()?, v[2].numero()?])
            }
            _ => None,
        }
    }
}

/// Lê a receita de um `Bruto`; `None` se não é uma receita que este programa entende.
fn receita_de_bruto(bruto: &Bruto) -> Option<ObjetoParametrico> {
    let Bruto::Mapa(m) = bruto else {
        return None;
    };
    let Bruto::Mapa(t) = m.get("tipo")? else {
        return None;
    };
    let tipo = match t.get("tipo")?.texto()? {
        "geladeira" => TipoParametrico::Geladeira {
            portas: match t.get("portas")?.texto()? {
                "uma" => PortasDaGeladeira::Uma,
                "duplex" => PortasDaGeladeira::Duplex,
                "inversa" => PortasDaGeladeira::Inversa,
                "lado_a_lado" => PortasDaGeladeira::LadoALado,
                _ => return None,
            },
        },
        "fogao" => TipoParametrico::Fogao {
            bocas: bocas_de(t.get("bocas")?)?,
        },
        "cooktop" => TipoParametrico::Cooktop {
            bocas: bocas_de(t.get("bocas")?)?,
            inducao: match t.get("inducao")? {
                Bruto::Logico(b) => *b,
                _ => return None,
            },
        },
        "forno" => TipoParametrico::Forno,
        "micro_ondas" => TipoParametrico::MicroOndas,
        "coifa" => TipoParametrico::Coifa {
            ilha: match t.get("ilha")? {
                Bruto::Logico(b) => *b,
                _ => return None,
            },
        },
        "lava_loucas" => TipoParametrico::LavaLoucas,
        "lavadora" => TipoParametrico::Lavadora {
            abertura: match t.get("abertura")?.texto()? {
                "frontal" => AberturaDaLavadora::Frontal,
                "superior" => AberturaDaLavadora::Superior,
                _ => return None,
            },
        },
        "secadora" => TipoParametrico::Secadora,
        "tanque" => TipoParametrico::Tanque {
            com_coluna: logico(t.get("com_coluna")?)?,
        },
        "televisor" => TipoParametrico::Televisor {
            com_pe: logico(t.get("com_pe")?)?,
        },
        "ar_condicionado" => TipoParametrico::ArCondicionado,
        "bacia" => TipoParametrico::Bacia {
            com_caixa: logico(t.get("com_caixa")?)?,
        },
        "cuba_de_banheiro" => TipoParametrico::CubaDeBanheiro {
            forma: match t.get("forma")?.texto()? {
                "apoio_redonda" => FormaDaCuba::ApoioRedonda,
                "apoio_retangular" => FormaDaCuba::ApoioRetangular,
                "embutir" => FormaDaCuba::Embutir,
                _ => return None,
            },
        },
        "lavatorio" => TipoParametrico::Lavatorio {
            com_coluna: logico(t.get("com_coluna")?)?,
        },
        "pia_de_cozinha" => TipoParametrico::PiaDeCozinha {
            duas_cubas: logico(t.get("duas_cubas")?)?,
        },
        "torneira" => TipoParametrico::Torneira {
            montagem: match t.get("montagem")?.texto()? {
                "bancada_baixa" => MontagemDaTorneira::BancadaBaixa,
                "bancada_alta" => MontagemDaTorneira::BancadaAlta,
                "parede" => MontagemDaTorneira::Parede,
                _ => return None,
            },
        },
        "chuveiro" => TipoParametrico::Chuveiro {
            de_parede: logico(t.get("de_parede")?)?,
        },
        "box_de_vidro" => TipoParametrico::BoxDeVidro {
            de_canto: logico(t.get("de_canto")?)?,
        },
        "banheira" => TipoParametrico::Banheira {
            de_embutir: logico(t.get("de_embutir")?)?,
        },
        _ => return None,
    };
    let acabamento = match m.get("acabamento")?.texto()? {
        "inox" => AcabamentoDoObjeto::Inox,
        "branco" => AcabamentoDoObjeto::Branco,
        "preto" => AcabamentoDoObjeto::Preto,
        "cromado" => AcabamentoDoObjeto::Cromado,
        _ => return None,
    };
    let receita = ObjetoParametrico {
        tipo,
        medida_mm: m.get("medida_mm")?.trio()?,
        folga_mm: m.get("folga_mm")?.trio()?,
        acabamento,
    };
    receita.e_valida().then_some(receita)
}

/// Um valor lógico (`true` ou `false` no JSON); outra coisa não se entende.
fn logico(bruto: &Bruto) -> Option<bool> {
    match bruto {
        Bruto::Logico(b) => Some(*b),
        _ => None,
    }
}

/// Bocas como número inteiro de 0 a 255 (o defeito de faixa e de conjunto é pego pela validação).
fn bocas_de(bruto: &Bruto) -> Option<u8> {
    let n = bruto.numero()?;
    if n.fract() == 0.0 && (0.0..=255.0).contains(&n) {
        Some(n as u8)
    } else {
        None
    }
}

/// Leitura tolerante do campo `parametrico`: o que não se entende vira `None`, nunca erro.
fn ler_parametrico<'de, D>(d: D) -> Result<Option<ObjetoParametrico>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let bruto = Option::<Bruto>::deserialize(d)?;
    Ok(bruto.as_ref().and_then(receita_de_bruto))
}
