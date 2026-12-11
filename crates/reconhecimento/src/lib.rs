//! Reconhecimento determinístico de plantas arquitetônicas 2D (`Documento2D` vindo de DWG ou DXF)
//! em proposta de objetos de construção (`Parede`, `Abertura`, `Comodo`, `Nivel`).
//!
//! Este pacote não lê disco, não abre tela, não usa threads nem relógio e não faz chamadas de rede:
//! [`reconhecer`] é uma função pura e determinística.

pub mod comparador;
pub mod gabarito;
pub mod indice;
pub mod normalizacao;
pub mod paredes;
pub mod perfil;
pub mod preparo;
pub mod tipos;

use modelo::Documento2D;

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
pub fn reconhecer(doc: &Documento2D, perfil: &PerfilDeReconhecimento) -> Proposta {
    let preparado = preparo::preparar_documento(doc, perfil);

    let mut proposta = Proposta {
        unidade_usada: preparado.unidade_usada,
        escala_usada: preparado.escala_usada,
        avisos: preparado.avisos.clone(),
        ..Proposta::vazia()
    };

    if preparado.abortado {
        return proposta;
    }

    let res_paredes = paredes::reconhecer_paredes(&preparado, perfil);
    proposta.paredes = res_paredes.paredes;
    proposta.vaos_candidatos = res_paredes.vaos_candidatos;
    proposta.avisos.extend(res_paredes.avisos);

    proposta
}
