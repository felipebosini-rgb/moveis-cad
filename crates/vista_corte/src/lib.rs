//! Vista 2D do corte 3D, com linhas ocultas (SketchCraft podado em `third_party/sketchcraft-core`; ver o
//! `VENDORED.md` de lá, seção do corte 3D).
//!
//! Entra a cena em milímetros (malhas com triângulos e arestas de contorno, como a `MalhaMundo` da vista 3D) e
//! o plano de corte. Sai uma vista do `cad2d` (entidades de linha), em mm do projeto, com origem na origem do
//! modelo, o eixo horizontal e o vertical do plano de visão, em três camadas:
//! - `CORTE-VISTA`: as linhas visíveis;
//! - `CORTE-OCULTA` (tracejada): os trechos tapados, só com `beyond`;
//! - `CORTE-CORTADO` (grossa): o contorno cortado (interseção do plano com os triângulos).
//!
//! O que fica do lado retirado do plano não entra no desenho (como no corte da vista 3D). Sem GPU: este crate
//! não depende de `vista3d`. A conversão da `CenaVista` para `MalhaCorte` fica no app (PR 2).

use std::collections::BTreeMap;
use std::fmt;

use cad2d::vistas::Vista;
use modelo::{
    COR_POR_CAMADA, Camada, Documento2D, ESPESSURA_POR_CAMADA, Entidade2D, Forma2D, Linha,
    Propriedades, TipoLinha, Vetor3D,
};

pub mod contorno;
mod oculta;
mod plano;

pub use plano::{Plano, V3};

/// Camada das linhas visíveis do corte.
pub const CAMADA_VISTA: &str = "CORTE-VISTA";
/// Camada dos trechos tapados (tracejada), só quando as ocultas estão ligadas.
pub const CAMADA_OCULTA: &str = "CORTE-OCULTA";
/// Camada do contorno cortado (grosso).
pub const CAMADA_CORTADO: &str = "CORTE-CORTADO";

/// Escala padrão do desenho (1:50), usada quando o valor dado não é finito nem positivo.
pub const ESCALA_PADRAO: f64 = 50.0;

const TRACEJADO: &str = "DASHED";

/// Uma malha da cena, em milímetros (Z para cima). Triângulos e arestas indexam `posicoes`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaCorte {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    /// Arestas de contorno e de quina (o que se desenha em linha).
    pub arestas: Vec<[u32; 2]>,
}

/// Opções do desenho da vista.
#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesCorte {
    /// Denominador da escala (50 = 1:50). Valor que não é finito ou não é positivo vale 50.
    pub escala: f64,
    /// Desenha os trechos tapados, tracejados (camada `CORTE-OCULTA`).
    pub beyond: bool,
    /// Usa a cobertura do `hidden` para responder "tapado" mais depressa (o desenho é o mesmo). Para testes.
    pub cover: bool,
    /// Data e hora do desenho, para o nome da vista ("Corte 3D (data_hora)").
    pub data_hora: String,
}

impl Default for OpcoesCorte {
    fn default() -> Self {
        OpcoesCorte {
            escala: ESCALA_PADRAO,
            beyond: false,
            cover: true,
            data_hora: String::new(),
        }
    }
}

/// A vista gerada, com o nome dela ("Corte 3D (data_hora)").
#[derive(Clone, Debug, PartialEq)]
pub struct VistaDeCorte {
    pub nome: String,
    pub vista: Vista,
}

/// Por que o desenho não saiu.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroCorte {
    /// Uma posição não é finita, ou um índice aponta fora da lista de posições.
    NumeroInvalido(String),
    /// O algoritmo das linhas ocultas parou (um operário falhou ou o prazo estourou).
    Falha(String),
}

impl fmt::Display for ErroCorte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroCorte::NumeroInvalido(m) | ErroCorte::Falha(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for ErroCorte {}

/// A malha de todas as peças, numa só (os índices das outras são deslocados).
pub(crate) struct Malha {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    pub arestas: Vec<[u32; 2]>,
}

/// Gera a vista 2D do corte. Sem nada do lado que fica (cena vazia, plano sem peças), sai uma vista sem linhas.
pub fn gerar_vista_corte(
    malhas: &[MalhaCorte],
    plano: &Plano,
    opcoes: &OpcoesCorte,
) -> Result<VistaDeCorte, ErroCorte> {
    let escala = if opcoes.escala.is_finite() && opcoes.escala > 0.0 {
        opcoes.escala
    } else {
        ESCALA_PADRAO
    };
    let nome = format!("Corte 3D ({})", opcoes.data_hora);
    let malha = unir(malhas)?;
    let mut documento = documento(escala);
    let tem_do_lado_que_fica = malha.posicoes.iter().any(|p| plano.fica(*p));
    if tem_do_lado_que_fica {
        // Linhas ocultas e visíveis, pelo `hidden` do SketchCraft.
        let trechos = oculta::desenhar(&malha, plano, escala, opcoes.beyond, opcoes.cover)
            .map_err(ErroCorte::Falha)?;
        for t in &trechos {
            let camada = if t.oculta {
                CAMADA_OCULTA
            } else {
                CAMADA_VISTA
            };
            linha(&mut documento, camada, t.a, t.b);
        }
        // Contorno cortado, no mesmo quadro (mm do projeto).
        let (direita, cima) = oculta::quadro(plano);
        let triangulos: Vec<[V3; 3]> = malha
            .triangulos
            .iter()
            .map(|t| t.map(|k| malha.posicoes[k as usize]))
            .collect();
        for (a, b) in contorno::segmentos_do_corte(&triangulos, plano) {
            let quadro = |p: V3| {
                let p = glam::DVec3::from_array(p);
                [p.dot(direita), p.dot(cima)]
            };
            linha(&mut documento, CAMADA_CORTADO, quadro(a), quadro(b));
        }
    }
    Ok(VistaDeCorte {
        nome,
        vista: Vista {
            documento,
            avisos: Vec::new(),
            paredes: 0,
            aberturas: 0,
            moveis: 0,
            cotas: 0,
            origens: BTreeMap::new(),
        },
    })
}

/// Junta as malhas numa, depois de conferir os números e os índices.
fn unir(malhas: &[MalhaCorte]) -> Result<Malha, ErroCorte> {
    let mut saida = Malha {
        posicoes: Vec::new(),
        triangulos: Vec::new(),
        arestas: Vec::new(),
    };
    for (i, m) in malhas.iter().enumerate() {
        if m.posicoes.iter().any(|p| !p.iter().all(|v| v.is_finite())) {
            return Err(ErroCorte::NumeroInvalido(format!(
                "a malha {} tem uma posição com número que não é finito",
                i + 1
            )));
        }
        let n = m.posicoes.len();
        let fora = m
            .triangulos
            .iter()
            .flatten()
            .chain(m.arestas.iter().flatten())
            .any(|&k| k as usize >= n);
        if fora {
            return Err(ErroCorte::NumeroInvalido(format!(
                "a malha {} tem um índice fora da lista de posições",
                i + 1
            )));
        }
        let base = saida.posicoes.len() as u32;
        saida.posicoes.extend_from_slice(&m.posicoes);
        saida
            .triangulos
            .extend(m.triangulos.iter().map(|t| t.map(|k| k + base)));
        saida
            .arestas
            .extend(m.arestas.iter().map(|e| e.map(|k| k + base)));
    }
    Ok(saida)
}

/// O documento com as três camadas da vista (tipos de linha em mm de papel, como as outras vistas).
fn documento(escala: f64) -> Documento2D {
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    doc.escala_tipos_linha = escala;
    let mut tracejado = TipoLinha::novo(TRACEJADO);
    tracejado.descricao = "Dashed".into();
    tracejado.elementos = vec![3.0, -1.5];
    doc.tipos_linha.push(tracejado);
    // Nome, cor ACI, tipo de linha e espessura (centésimos de mm).
    const CAMADAS: [(&str, i32, &str, i32); 3] = [
        (CAMADA_VISTA, 7, "Continuous", 25),
        (CAMADA_OCULTA, 8, TRACEJADO, 13),
        (CAMADA_CORTADO, 7, "Continuous", 50),
    ];
    for (nome, cor, tipo, espessura) in CAMADAS {
        let mut c = Camada::nova(nome);
        c.cor = cor;
        c.tipo_linha = tipo.into();
        c.espessura = espessura;
        doc.camadas.push(c);
    }
    doc
}

/// Acrescenta uma linha (mm do projeto) à camada dada.
fn linha(doc: &mut Documento2D, camada: &str, a: [f64; 2], b: [f64; 2]) {
    if !a.iter().chain(b.iter()).all(|v| v.is_finite()) {
        return;
    }
    let forma = Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(a[0], a[1], 0.0),
        fim: Vetor3D::novo(b[0], b[1], 0.0),
    });
    let comuns = Propriedades {
        camada: camada.to_owned(),
        cor: COR_POR_CAMADA,
        espessura: ESPESSURA_POR_CAMADA,
        ..Propriedades::default()
    };
    doc.modelo.push(Entidade2D::com_propriedades(forma, comuns));
}
