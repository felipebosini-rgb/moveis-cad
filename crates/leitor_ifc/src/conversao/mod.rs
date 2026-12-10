//! Etapa 1 do leitor de IFC: converte o modelo lido (`Leitura`) para os objetos do programa
//! (níveis, ambientes, cômodos, paredes, aberturas, pisos e forros), e diz o que ficou de fora.
//!
//! # Regras
//!
//! - **Objeto nativo quando a geometria cabe exatamente no modelo do programa**; o que não cabe
//!   vai para `pendentes_de_referencia` (malha, no PR 3). Nunca se inventa medida: se o dado não
//!   está no arquivo, o objeto não vira nativo, ou vira com aviso.
//! - **Nada some calado**: para cada tipo lido, `lidos = nativos + para_referencia + ignorados`
//!   (`RelatorioConversao::contagens`). Ignorado sempre tem aviso.
//! - **Avisos nunca bloqueiam**; só um arquivo inválido bloqueia (`Erro`).
//! - **Não gera malha**: a conversão usa só os números do texto. Para converter, basta ler com
//!   `Opcoes { gerar_geometria: false, .. }` (teste `converter_sem_geometria_da_o_mesmo`).
//! - **Protegida**: a conversão roda na mesma máquina da leitura (thread própria, `catch_unwind`,
//!   tempo máximo, cancelamento entre elementos, mesma vaga de leitura simultânea). Panic vira
//!   `Erro::Danificado` com detalhe `panic na conversão: ...`.
//! - **Id** do objeto nativo = o GlobalId do elemento (`guid`), para um IFC do nosso exportador
//!   voltar com os mesmos Ids. Os vãos são a exceção (ver `docs/leitor-ifc-conversao.md`).
//!
//! Detalhes, tabela de avisos e de motivos: `docs/leitor-ifc-conversao.md`.

mod aplicar;
mod contexto;
mod espacos;
mod forma;
mod geom;
mod guid;
mod niveis;
mod paredes;
mod tipos;

pub use geom::Deslocamento;
pub use tipos::{
    ABERTURAS_MAXIMAS_POR_PAREDE, AvisoIfc, Contagem, Conversao, MotivoReferencia, OpcoesConversao,
    PE_DIREITO_DO_ULTIMO_NIVEL_MM, PONTOS_MAXIMOS_POLILINHA, PendenteDeReferencia,
    RelatorioConversao, ResumoAplicacao, TEMPO_MAXIMO_CONVERSAO,
};

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Instant;

use modelo::{Abertura, Ambiente, Comodo, Forro, Id, Nivel, Parede, Piso, SentidoAbertura};

use crate::erro::Erro;
use crate::{Controle, Leitura, Opcoes, executar_protegido, ler_arquivo, ler_bytes};
use contexto::Contexto;
use espacos::RevestimentoLido;
use tipos::AvisoIfc as Aviso;

/// Converte um modelo já lido. Roda protegida (ver a documentação do módulo).
pub fn converter(leitura: &Leitura, opcoes: &OpcoesConversao) -> Result<Conversao, Erro> {
    let texto = Arc::clone(&leitura.texto);
    let esquema_convertivel = leitura.relatorio.esquema.nome_da_biblioteca().is_some();
    let opcoes_thread = opcoes.clone();
    executar_protegido(
        "conversão",
        opcoes.leituras_simultaneas_maximas,
        opcoes.tempo_maximo,
        Box::new(move |cancelamento: Arc<crate::Cancelamento>| {
            crate::instalar_destino_de_diagnosticos();
            let inicio = Instant::now();
            let controle = Controle {
                cancelamento: &cancelamento,
                prazo: inicio.checked_add(opcoes_thread.tempo_maximo),
                limite: opcoes_thread.tempo_maximo,
            };
            converter_no_texto(&texto, esquema_convertivel, opcoes_thread, controle, inicio)
        }),
    )
}

/// Lê um `.ifc` ou `.ifczip` do disco (com `opcoes_leitura`) e converte.
pub fn converter_arquivo(
    caminho: impl AsRef<std::path::Path>,
    opcoes_leitura: &Opcoes,
    opcoes: &OpcoesConversao,
) -> Result<Conversao, Erro> {
    let leitura = ler_arquivo(caminho, opcoes_leitura)?;
    converter(&leitura, opcoes)
}

/// Lê um modelo que está na memória (com `opcoes_leitura`) e converte.
pub fn converter_bytes(
    bytes: impl Into<Vec<u8>>,
    opcoes_leitura: &Opcoes,
    opcoes: &OpcoesConversao,
) -> Result<Conversao, Erro> {
    let leitura = ler_bytes(bytes, opcoes_leitura)?;
    converter(&leitura, opcoes)
}

fn converter_no_texto(
    texto: &[u8],
    esquema_convertivel: bool,
    opcoes: OpcoesConversao,
    controle: Controle<'_>,
    inicio: Instant,
) -> Result<Conversao, Erro> {
    if !esquema_convertivel {
        return Ok(vazia(
            inicio,
            vec![Aviso {
                codigo: "IR010",
                global_id: None,
                nome: None,
                texto:
                    "esquema que a conversão não lê (só IFC2X3, IFC4 e IFC4X3): nada foi convertido"
                        .into(),
            }],
        ));
    }
    let mut cx = Contexto::novo(texto, opcoes, controle)?;
    cx.ler_unidade();
    cx.ler_relacoes()?;
    // Antes de qualquer geometria: o deslocamento vale para todos os placements.
    cx.calcular_deslocamento();

    let niveis = cx.ler_niveis()?;
    let nivel_de: HashMap<u32, usize> = niveis
        .iter()
        .enumerate()
        .map(|(i, n)| (n.express, i))
        .collect();

    let mut paredes = cx.ler_paredes(&niveis, &nivel_de)?;
    let mut resultado_vaos = cx.ler_aberturas(&paredes)?;
    // Parede nativa com vão que não virou nativo: a parede inteira vai para referência.
    cx.rebaixar_paredes_com_vao_nao_nativo(&mut paredes, &mut resultado_vaos)?;
    // O aviso de eixo (IR005) só para as paredes que ficaram nativas.
    cx.avisar_eixos_divergentes(&paredes);
    cx.contar_preenchedores(&resultado_vaos)?;

    let comodos = cx.ler_comodos(&niveis, &nivel_de)?;
    let comodo_de: HashMap<u32, usize> = comodos
        .iter()
        .enumerate()
        .map(|(i, c)| (c.express, i))
        .collect();
    let revestimentos = cx.ler_revestimentos(&niveis, &comodos, &comodo_de)?;

    // Ambientes: um por cômodo, e para as paredes um por (nível, nome) pedido pelo arquivo ou
    // "Importado do IFC" (com o nível no nome quando há mais de um nível com paredes).
    let mut ambientes: Vec<(Id<Ambiente>, Ambiente)> = comodos
        .iter()
        .map(|c| (c.ambiente_id, c.ambiente.clone()))
        .collect();
    let niveis_com_paredes: BTreeSet<usize> = paredes.iter().map(|p| p.nivel).collect();
    let mut ambiente_da_parede: Vec<Id<Ambiente>> = Vec::with_capacity(paredes.len());
    let mut grupos: HashMap<(usize, String), Id<Ambiente>> = HashMap::new();
    for p in &paredes {
        cx.conferir_tempo()?;
        let nome = match &p.ambiente_nome {
            Some(n) => n.clone(),
            None if niveis_com_paredes.len() > 1 => {
                format!("Importado do IFC ({})", niveis[p.nivel].nivel.nome)
            }
            None => "Importado do IFC".to_string(),
        };
        let id = *grupos.entry((p.nivel, nome.clone())).or_insert_with(|| {
            let id = guid::id_deterministico::<Ambiente>(&format!(
                "ambiente-parede#{}#{nome}",
                niveis[p.nivel].express
            ));
            let nivel = &niveis[p.nivel];
            ambientes.push((
                id,
                Ambiente {
                    nome,
                    pe_direito: nivel.pe_direito,
                    ordem: 0,
                    nivel: Some(nivel.id),
                    etiquetas: Vec::new(),
                    codigo: 0,
                },
            ));
            id
        });
        ambiente_da_parede.push(id);
    }
    for (ordem, (_, a)) in ambientes.iter_mut().enumerate() {
        a.ordem = ordem as u32;
    }

    let mut paredes_saida: Vec<(Id<Parede>, Parede)> = Vec::with_capacity(paredes.len());
    for (p, ambiente) in paredes.iter().zip(&ambiente_da_parede) {
        cx.conferir_tempo()?;
        let g = p.geo;
        paredes_saida.push((
            p.id,
            Parede {
                ambiente: *ambiente,
                inicio: modelo::PontoPlanta::novo(g.inicio[0], g.inicio[1]),
                fim: modelo::PontoPlanta::novo(g.fim[0], g.fim[1]),
                espessura: g.espessura,
                altura: g.altura,
                lado_referencia: g.lado,
                fase: p.fase,
                etiquetas: Vec::new(),
            },
        ));
    }

    let aberturas: Vec<(Id<Abertura>, Abertura)> = resultado_vaos
        .aberturas
        .iter()
        .map(|a| {
            (
                a.id,
                Abertura {
                    parede: a.parede,
                    tipo: a.tipo,
                    posicao: a.posicao,
                    largura: a.largura,
                    altura: a.altura,
                    peitoril: a.peitoril,
                    sentido: None::<SentidoAbertura>,
                    fase: a.fase,
                    etiquetas: Vec::new(),
                },
            )
        })
        .collect();

    let mut pisos: Vec<(Id<Piso>, Piso)> = Vec::new();
    let mut forros: Vec<(Id<Forro>, Forro)> = Vec::new();
    for r in revestimentos {
        cx.conferir_tempo()?;
        match r {
            RevestimentoLido::Piso(id, p) => pisos.push((id, p)),
            RevestimentoLido::Forro(id, f) => forros.push((id, f)),
        }
    }

    let mut comodos_saida: Vec<(Id<Comodo>, Comodo)> = Vec::with_capacity(comodos.len());
    for c in &comodos {
        cx.conferir_tempo()?;
        comodos_saida.push((c.id, c.comodo.clone()));
    }
    let mut niveis_saida: Vec<(Id<Nivel>, Nivel)> = Vec::with_capacity(niveis.len());
    for n in &niveis {
        cx.conferir_tempo()?;
        niveis_saida.push((n.id, n.nivel.clone()));
    }

    let relatorio = RelatorioConversao {
        unidade: cx.unidade.clone(),
        mm_por_unidade: cx.mm,
        deslocamento_mm: (cx.deslocamento.x, cx.deslocamento.y),
        zero_vertical_mm: cx.deslocamento.z,
        altitude_do_site_mm: cx.altitude_do_site,
        origem_do_deslocamento: cx.origem_do_deslocamento,
        tempo: inicio.elapsed(),
        contagens: cx.contagens.clone(),
    };
    Ok(Conversao {
        niveis: niveis_saida,
        ambientes,
        comodos: comodos_saida,
        paredes: paredes_saida,
        aberturas,
        pisos,
        forros,
        pendentes_de_referencia: cx.pendentes,
        avisos: cx.avisos,
        relatorio,
    })
}

/// Conversão vazia, para o esquema que não se lê.
fn vazia(inicio: Instant, avisos: Vec<Aviso>) -> Conversao {
    Conversao {
        niveis: Vec::new(),
        ambientes: Vec::new(),
        comodos: Vec::new(),
        paredes: Vec::new(),
        aberturas: Vec::new(),
        pisos: Vec::new(),
        forros: Vec::new(),
        pendentes_de_referencia: Vec::new(),
        avisos,
        relatorio: RelatorioConversao {
            unidade: "METRE".to_string(),
            mm_por_unidade: 1000.0,
            deslocamento_mm: (0.0, 0.0),
            zero_vertical_mm: 0.0,
            altitude_do_site_mm: None,
            origem_do_deslocamento: "nenhuma",
            tempo: inicio.elapsed(),
            contagens: BTreeMap::new(),
        },
    }
}
