//! Malhas por elemento, pela `ifc-lite-geometry`. Todo uso dos tipos da biblioteca fica aqui:
//! a API pública entrega [`MalhaLida`], com posições em milímetros (f32, já somadas a origem em
//! f64) e a caixa em f64.
//!
//! Os elementos são processados um a um, **sequencialmente, na thread de leitura**. A biblioteca
//! usa o pool do rayon só para as faces de `IfcFacetedBrep` (um `par_iter`); esse pool propaga
//! o panic para quem chamou, e a proteção da leitura (`catch_unwind` na thread) o pega. Ver
//! `docs/leitor-ifc-etapa0.md`.

use ifc_lite_core::EntityDecoder;
use ifc_lite_geometry::{GeometryRouter, Mesh};

use crate::Controle;
use crate::erro::{Erro, Limite};
use crate::escaneio::Escaneio;
use crate::formato::{conteudo_entre_parenteses, dividir_argumentos};
use crate::opcoes::Opcoes;
use crate::relatorio::{Caixa, Relatorio};

/// Malha de um elemento de construção, pronta para o programa.
#[derive(Debug, Clone, PartialEq)]
pub struct MalhaLida {
    /// Número do registro no arquivo (`#n`).
    pub id_express: u32,
    /// GlobalId do elemento (22 caracteres).
    pub global_id: String,
    /// Tipo IFC do elemento (ex.: `IFCWALL`).
    pub tipo_ifc: String,
    /// Posições dos vértices, em mm, no sistema do projeto (x, y, z em sequência).
    pub posicoes: Vec<f32>,
    /// Normais dos vértices (mesmo tamanho de `posicoes`).
    pub normais: Vec<f32>,
    /// Triângulos (três índices por triângulo) sobre os vértices.
    pub indices: Vec<u32>,
    /// Caixa alinhada aos eixos do elemento, em mm (calculada em f64, antes de estreitar).
    pub caixa_mm: Caixa,
}

impl MalhaLida {
    /// Triângulos da malha.
    pub fn triangulos(&self) -> usize {
        self.indices.len() / 3
    }
}

/// Fator de metros para milímetros (a biblioteca entrega em metros).
const MM_POR_METRO: f64 = 1000.0;

/// Nome e escala da unidade de comprimento do projeto (`IFCSIUNITT` com `.LENGTHUNIT.`).
/// Sem a unidade declarada, vale o metro (padrão do STEP/IFC).
pub(crate) fn unidade_de_comprimento(texto: &[u8], escaneio: &Escaneio) -> String {
    for registro in escaneio.registros.iter().filter(|r| r.tipo == "IFCSIUNITT") {
        let trecho = &texto[registro.inicio..registro.fim];
        let Ok(s) = std::str::from_utf8(trecho) else {
            continue;
        };
        if !s.contains(".LENGTHUNIT.") {
            continue;
        }
        if let Some(args) = conteudo_entre_parenteses(trecho) {
            let partes = dividir_argumentos(args);
            if partes.len() >= 4 {
                let prefixo = partes[2].trim_matches('.');
                let prefixo = if partes[2] == "$" { "" } else { prefixo };
                let nome = partes[3].trim_matches('.');
                return format!("{prefixo}{nome}");
            }
        }
    }
    "METRE".to_string()
}

/// Nome da aplicação (`ApplicationFullName`) do primeiro `IFCAPPLICATION`, se houver.
pub(crate) fn aplicativo(texto: &[u8], escaneio: &Escaneio) -> Option<String> {
    let registro = escaneio
        .registros
        .iter()
        .find(|r| r.tipo == "IFCAPPLICATION")?;
    let args = conteudo_entre_parenteses(&texto[registro.inicio..registro.fim])?;
    let partes = dividir_argumentos(args);
    crate::formato::texto_de_argumento(partes.get(2)?)
}

fn registrar_falha(relatorio: &mut Relatorio, tipo: &str, motivo: &str) {
    relatorio.elementos_com_falha += 1;
    let resumo: String = motivo.chars().take(100).collect();
    *relatorio
        .falhas
        .entry(format!("{tipo}: {resumo}"))
        .or_default() += 1;
}

/// Gera as malhas de todos os elementos de construção. Confere os limites de triângulos a cada
/// elemento e o controle (tempo e cancelamento) antes de cada um.
pub(crate) fn gerar(
    texto: &[u8],
    escaneio: &Escaneio,
    opcoes: &Opcoes,
    controle: &Controle<'_>,
    relatorio: &mut Relatorio,
) -> Result<Vec<MalhaLida>, Erro> {
    let mut decodificador = EntityDecoder::new(texto);
    let roteador = GeometryRouter::with_units(&texto, &mut decodificador);
    let mut malhas = Vec::new();
    let mut triangulos_total: u64 = 0;
    let mut caixa_total: Option<Caixa> = None;

    for (feitos, &indice) in escaneio.produtos_com_representacao.iter().enumerate() {
        if feitos % 16 == 0 {
            controle.conferir()?;
        }
        let registro = &escaneio.registros[indice];
        let entidade = match decodificador.decode_by_id(registro.id) {
            Ok(e) => e,
            Err(e) => {
                registrar_falha(relatorio, &registro.tipo, &e.to_string());
                continue;
            }
        };
        let partes = match roteador.process_element_parts(&entidade, &mut decodificador) {
            Ok(partes) => partes,
            Err(e) => {
                registrar_falha(relatorio, &registro.tipo, &e.to_string());
                continue;
            }
        };
        let malha = juntar(&partes, registro.id, &entidade, &registro.tipo);
        let Some((malha, caixa)) = malha else {
            relatorio.elementos_sem_malha += 1;
            continue;
        };
        let triangulos = malha.triangulos() as u64;
        if triangulos > opcoes.triangulos_maximos_por_objeto {
            return Err(Erro::LimiteExcedido {
                qual: Limite::TriangulosPorObjeto,
                valor: triangulos,
                limite: opcoes.triangulos_maximos_por_objeto,
            });
        }
        triangulos_total += triangulos;
        if triangulos_total > opcoes.triangulos_maximos_total {
            return Err(Erro::LimiteExcedido {
                qual: Limite::TriangulosTotal,
                valor: triangulos_total,
                limite: opcoes.triangulos_maximos_total,
            });
        }
        caixa_total = Some(Caixa::uniao(caixa_total, caixa));
        relatorio.elementos_com_malha += 1;
        malhas.push(malha);
    }
    relatorio.triangulos_total = triangulos_total;
    relatorio.caixa_modelo_mm = caixa_total;
    relatorio.escala_metros = decodificador.length_unit_scale();
    Ok(malhas)
}

/// Junta as partes de um elemento numa malha em mm. `None` se não sobrou triângulo.
fn juntar(
    partes: &[Mesh],
    id: u32,
    entidade: &ifc_lite_core::DecodedEntity,
    tipo: &str,
) -> Option<(MalhaLida, Caixa)> {
    let mut posicoes: Vec<f32> = Vec::new();
    let mut normais: Vec<f32> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut caixa: Option<Caixa> = None;
    for parte in partes {
        let base = (posicoes.len() / 3) as u32;
        let vertices = parte.positions.len() / 3;
        for v in parte.positions.chunks_exact(3) {
            let p = [
                (parte.origin[0] + f64::from(v[0])) * MM_POR_METRO,
                (parte.origin[1] + f64::from(v[1])) * MM_POR_METRO,
                (parte.origin[2] + f64::from(v[2])) * MM_POR_METRO,
            ];
            if !p.iter().all(|c| c.is_finite()) {
                continue;
            }
            let c = Caixa {
                minimo: p,
                maximo: p,
            };
            caixa = Some(Caixa::uniao(caixa, c));
            posicoes.extend(p.iter().map(|&c| c as f32));
        }
        // Normais: mesmo número de vértices (se a biblioteca não der, vão zeros).
        for i in 0..vertices {
            match parte.normals.get(3 * i..3 * i + 3) {
                Some(n) => normais.extend_from_slice(n),
                None => normais.extend_from_slice(&[0.0, 0.0, 0.0]),
            }
        }
        indices.extend(parte.indices.iter().map(|&i| base + i));
    }
    // Triângulos com índice fora dos vértices são descartados (não entram na malha).
    let total_vertices = (posicoes.len() / 3) as u32;
    let mut validos = Vec::with_capacity(indices.len());
    for triangulo in indices.chunks_exact(3) {
        if triangulo.iter().all(|&i| i < total_vertices) {
            validos.extend_from_slice(triangulo);
        }
    }
    let indices = validos;
    if indices.is_empty() {
        return None;
    }
    let caixa = caixa?;
    let global_id = entidade
        .attributes
        .first()
        .and_then(|a| a.as_string())
        .unwrap_or_default()
        .to_string();
    Some((
        MalhaLida {
            id_express: id,
            global_id,
            tipo_ifc: tipo.to_string(),
            posicoes,
            normais,
            indices,
            caixa_mm: caixa,
        },
        caixa,
    ))
}
