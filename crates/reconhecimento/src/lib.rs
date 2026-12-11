//! Reconhecimento determinístico de plantas arquitetônicas 2D (`Documento2D` vindo de DWG ou DXF)
//! em proposta de objetos de construção (`Parede`, `Abertura`, `Comodo`, `Nivel`).
//!
//! Este pacote não lê disco, não abre tela, não usa threads nem relógio e não faz chamadas de rede:
//! [`reconhecer`] é uma função pura e determinística.

pub mod comparador;
pub mod gabarito;
pub mod normalizacao;
pub mod perfil;
pub mod tipos;

use modelo::{Documento2D, Entidade2D, Forma2D, Vetor3D};

pub use comparador::{
    MetricaTipo, ResultadoComparacao, area_poligono, comparar_proposta, formatar_tabela_agregada,
    iou_poligonos,
};
pub use gabarito::{AberturaGabarito, ComodoGabarito, Gabarito, ParedeGabarito};
pub use perfil::{ClasseCamada, PerfilDeReconhecimento, ToleranciasParede};
pub use tipos::{
    AberturaProposta, Aviso, Certeza, CodigoAviso, CodigoDeMotivo, ComodoProposto, NivelProposto,
    Origem, OrigemValor, ParedeProposta, Proposta, ReferenciaEntidade, ResumoDeCotas, VaoCandidato,
};

/// Limite máximo de entidades após explodir blocos.
pub const MAX_ENTIDADES_EXPLODIDAS: usize = 500_000;
/// Coordenada máxima aceita em milímetros (1e9 mm = 1000 km).
pub const MAX_COORDENADA_MM: f64 = 1e9;

/// Reconhece objetos arquitetônicos em `doc` usando `perfil`.
///
/// Pura e determinística: a mesma entrada produz sempre exatamente a mesma saída, na mesma ordem.
/// Na etapa D0, valida os limites de segurança (NaN/infinito, coordenadas > 1e9 mm, > 500 mil
/// entidades) e devolve uma proposta vazia pronta para as regras D1 e D2.
pub fn reconhecer(doc: &Documento2D, _perfil: &PerfilDeReconhecimento) -> Proposta {
    let mut proposta = Proposta::vazia();

    let total = doc.modelo.len() + doc.folhas.iter().map(|f| f.entidades.len()).sum::<usize>();
    if total > MAX_ENTIDADES_EXPLODIDAS {
        proposta.avisos.push(Aviso {
            codigo: CodigoAviso::LimiteExcedido,
            mensagem: format!(
                "desenho com {total} entidades excede o limite de {MAX_ENTIDADES_EXPLODIDAS}"
            ),
            contagem: Some(total),
            comprimento_total_mm: None,
        });
        return proposta;
    }

    let mut coordenada_invalida = false;
    for ent in doc
        .modelo
        .iter()
        .chain(doc.folhas.iter().flat_map(|f| f.entidades.iter()))
    {
        if !entidade_dentro_dos_limites(ent) {
            coordenada_invalida = true;
            break;
        }
    }
    if coordenada_invalida {
        proposta.avisos.push(Aviso {
            codigo: CodigoAviso::ValorInvalido,
            mensagem: "desenho contém valores NaN, infinitos ou coordenadas acima de 1e9 mm"
                .to_string(),
            contagem: None,
            comprimento_total_mm: None,
        });
        return proposta;
    }

    proposta
}

fn vetor_valido(v: Vetor3D) -> bool {
    v.x.is_finite()
        && v.y.is_finite()
        && v.z.is_finite()
        && v.x.abs() <= MAX_COORDENADA_MM
        && v.y.abs() <= MAX_COORDENADA_MM
        && v.z.abs() <= MAX_COORDENADA_MM
}

fn entidade_dentro_dos_limites(ent: &Entidade2D) -> bool {
    match &ent.forma {
        Forma2D::Linha(l) => vetor_valido(l.inicio) && vetor_valido(l.fim),
        Forma2D::Polilinha(p) => p.vertices.iter().all(|v| {
            v.x.is_finite()
                && v.y.is_finite()
                && v.bojo.is_finite()
                && v.x.abs() <= MAX_COORDENADA_MM
                && v.y.abs() <= MAX_COORDENADA_MM
        }),
        Forma2D::Circulo(c) => {
            vetor_valido(c.centro) && c.raio.is_finite() && c.raio.abs() <= MAX_COORDENADA_MM
        }
        Forma2D::Arco(a) => {
            vetor_valido(a.centro)
                && a.raio.is_finite()
                && a.raio.abs() <= MAX_COORDENADA_MM
                && a.angulo_inicio.is_finite()
                && a.angulo_fim.is_finite()
        }
        Forma2D::Texto(t) => vetor_valido(t.posicao) && t.altura.is_finite(),
        Forma2D::TextoMultilinha(t) => vetor_valido(t.posicao) && t.altura.is_finite(),
        Forma2D::Insercao(i) => {
            vetor_valido(i.posicao)
                && i.escala.x.is_finite()
                && i.escala.y.is_finite()
                && i.escala.z.is_finite()
                && i.rotacao.is_finite()
        }
        Forma2D::Ponto(p) => vetor_valido(p.posicao),
        Forma2D::Solido(s) => s.cantos.iter().copied().all(vetor_valido),
        _ => true,
    }
}
