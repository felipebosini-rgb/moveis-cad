//! Reconhecimento determinístico de plantas arquitetônicas 2D (`Documento2D` vindo de DWG ou DXF)
//! em proposta de objetos de construção (`Parede`, `Abertura`, `Comodo`, `Nivel`).
//!
//! Este pacote não lê disco, não abre tela, não usa threads nem relógio e não faz chamadas de rede:
//! [`reconhecer`] é uma função pura e determinística.

pub mod aberturas;
pub mod aplicacao;
pub mod comodos;
pub mod comparador;
pub mod cotas;
pub mod escadas;
pub mod gabarito;
pub mod indice;
pub mod normalizacao;
pub mod paredes;
pub mod pavimentos_terreno;
pub mod perfil;
pub mod pontos;
pub mod preparo;
pub mod tipos;

use std::sync::atomic::{AtomicBool, Ordering};

use modelo::Documento2D;

pub use aplicacao::{
    CAMADA_REFERENCIA_DWG, CAMADA_REFERENCIA_TERRENO, CamadaDoDesenho, CampoADefinir,
    CategoriaItem, EstadoConferenciaPlanta, EstadoItem, ResumoAplicacao, elevacoes_dos_pavimentos,
};
pub use comparador::{
    MetricaTipo, ResultadoComparacao, area_poligono, comparar_proposta, formatar_tabela_agregada,
    iou_poligonos,
};
pub use gabarito::{AberturaGabarito, ComodoGabarito, Gabarito, ParedeGabarito, PavimentoGabarito};
pub use perfil::{ClasseCamada, PerfilDeReconhecimento, ToleranciasParede};
pub use tipos::{
    AberturaProposta, Aviso, Certeza, CodigoAviso, CodigoDeMotivo, ComodoProposto, EscadaProposta,
    NivelProposto, Origem, OrigemValor, ParedeProposta, PavimentoProposto, PontoProposto, Proposta,
    ReferenciaEntidade, ResumoDeCotas, TerrenoProposto, TipoApoioProposto, VaoCandidato,
};

/// Limite máximo de entidades após explodir blocos.
pub const MAX_ENTIDADES_EXPLODIDAS: usize = 500_000;
/// Coordenada máxima aceita em milímetros (1e9 mm = 1000 km).
pub const MAX_COORDENADA_MM: f64 = 1e9;

/// Reconhece objetos arquitetônicos em `doc` usando `perfil`.
///
/// Pura e determinística: a mesma entrada produz sempre exatamente a mesma saída, na mesma ordem.
pub fn reconhecer(doc: &Documento2D, perfil: &PerfilDeReconhecimento) -> Proposta {
    reconhecer_cancelavel(doc, perfil, &AtomicBool::new(false))
        .expect("sem cancelamento, o reconhecimento sempre termina")
}

/// B4: como [`reconhecer`], mas confere `cancelado` entre as etapas. Quando ele está marcado, a
/// conta para e a função devolve `None`. Uma etapa que já começou termina antes de parar.
pub fn reconhecer_cancelavel(
    doc: &Documento2D,
    perfil: &PerfilDeReconhecimento,
    cancelado: &AtomicBool,
) -> Option<Proposta> {
    let parar = || cancelado.load(Ordering::Relaxed);
    let preparado = preparo::preparar_documento(doc, perfil);

    let mut proposta = Proposta {
        unidade_usada: preparado.unidade_usada,
        escala_usada: preparado.escala_usada,
        avisos: preparado.avisos.clone(),
        ..Proposta::vazia()
    };

    if preparado.abortado {
        return Some(proposta);
    }

    // D1: paredes e vãos candidatos
    if parar() {
        return None;
    }
    let res_paredes = paredes::reconhecer_paredes(&preparado, perfil);
    proposta.vaos_candidatos = res_paredes.vaos_candidatos;
    proposta.avisos.extend(res_paredes.avisos);

    // D2: aberturas (unifica paredes colineares separadas por vãos)
    if parar() {
        return None;
    }
    let res_aberturas = aberturas::reconhecer_aberturas(
        &preparado,
        &res_paredes.paredes,
        &proposta.vaos_candidatos,
        perfil,
    );
    proposta.paredes = res_aberturas.paredes;
    proposta.aberturas = res_aberturas.aberturas;
    proposta.avisos.extend(res_aberturas.avisos);

    // D2: cômodos e nível Térreo
    if parar() {
        return None;
    }
    let res_comodos = comodos::reconhecer_comodos(&preparado, &proposta.paredes, perfil);
    proposta.comodos = res_comodos.comodos;
    proposta.niveis = res_comodos.niveis;
    proposta.avisos.extend(res_comodos.avisos);
    comodos::propagar_pe_direito_paredes(&proposta.comodos, &mut proposta.paredes);

    // D2: conferência de cotas (COT-01)
    if parar() {
        return None;
    }
    let res_cotas = cotas::conferir_cotas(&preparado, &mut proposta.paredes);
    proposta.resumo_cotas = res_cotas.resumo;
    proposta.avisos.extend(res_cotas.avisos);

    // D6: pavimentos lado a lado (PAV-01), terreno (TER-01), escadas (ESC-01) e pontos (PON-01)
    if parar() {
        return None;
    }
    proposta.pavimentos = pavimentos_terreno::reconhecer_pavimentos(&preparado, &proposta.paredes);
    proposta.terreno = pavimentos_terreno::reconhecer_terreno(&preparado, &proposta.paredes);
    if parar() {
        return None;
    }
    proposta.escadas = escadas::reconhecer_escadas(&preparado, &proposta.pavimentos, perfil);
    if parar() {
        return None;
    }
    proposta.pontos = pontos::reconhecer_pontos(&preparado, &proposta.paredes, &proposta.comodos);

    Some(proposta)
}
