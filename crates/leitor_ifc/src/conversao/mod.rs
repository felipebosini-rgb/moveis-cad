//! Etapa 1 do leitor de IFC: converte o modelo lido (`Leitura`) para os objetos do programa
//! (níveis, ambientes, cômodos, paredes, aberturas, pisos e forros), e diz o que ficou de fora.
//!
//! # Regras
//!
//! - **Objeto nativo quando a geometria cabe exatamente no modelo do programa**; o que não cabe
//!   vai para `pendentes_de_referencia` (malha, no PR 3). Nunca se inventa medida: se o dado não
//!   está no arquivo, o objeto não vira nativo, ou vira com aviso.
//! - **Referência com malha**: o que não vira nativo e tem malha vira um objeto de malha
//!   (`referencias`, com o .glb da forma; ver `referencias.rs` e `glb.rs`). Sem malha, sai com aviso
//!   IR020 e conta como ignorado. A malha é gerada **só para os pendentes**.
//! - **Nada some calado**: para cada tipo lido, `lidos = nativos + para_referencia + ignorados`
//!   (`RelatorioConversao::contagens`). Ignorado sempre tem aviso.
//! - **Avisos nunca bloqueiam**; só um arquivo inválido bloqueia (`Erro`).
//! - **Os nativos usam só os números do texto**: o resultado não depende de `gerar_geometria` na
//!   leitura (teste `converter_sem_geometria_da_o_mesmo`).
//! - **Protegida**: a conversão roda na mesma máquina da leitura (thread própria, `catch_unwind`,
//!   tempo máximo, cancelamento entre elementos, mesma vaga de leitura simultânea). Panic vira
//!   `Erro::Danificado` com detalhe `panic na conversão: ...`.
//! - **Id** do objeto nativo = o GlobalId do elemento (`guid`), para um IFC do nosso exportador
//!   voltar com os mesmos Ids. Os vãos são a exceção (ver `docs/leitor-ifc-conversao.md`).
//!
//! Detalhes, tabela de avisos e de motivos: `docs/leitor-ifc-conversao.md`.

mod altura_do_comodo;
mod aplicar;
mod contexto;
mod degrau;
mod espacos;
mod estrutura;
mod forma;
mod furo;
mod geom;
mod glb;
mod guid;
mod marcas;
mod niveis;
mod parede_de_novo;
mod paredes;
mod referencias;
mod reimportacao;
mod tipos;

pub use geom::Deslocamento;
pub use reimportacao::{Comparacao, TipoObjeto};
pub use tipos::{
    ABERTURAS_MAXIMAS_POR_PAREDE, AvisoIfc, Contagem, Conversao, DEGRAU_GRANDE_MM, ErroAplicacao,
    MarcaDoGiro, MotivoReferencia, ObjetoAConferir, OpcoesConversao, OpcoesDoRevit,
    PE_DIREITO_DO_ULTIMO_NIVEL_MM, PE_DIREITO_MAXIMO_DO_REVIT_MM, PE_DIREITO_MINIMO_DO_REVIT_MM,
    PONTOS_MAXIMOS_POLILINHA, ParedeSimplificada, PeitorilSimplificado, PendenteDeReferencia,
    PontaDaParede, QUEDA_GRANDE_MM, ReferenciaLida, RelatorioConversao, ResumoAplicacao,
    SuspeitaDoRevit, TEMPO_MAXIMO_CONVERSAO,
};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forro, Id, IdQualquer, Nivel, Parede, Piso, PontoPlanta, Uuid,
};

use crate::erro::Erro;
use crate::{Controle, Leitura, Opcoes, executar_protegido, ler_arquivo, ler_bytes};
use contexto::Contexto;
use espacos::RevestimentoLido;
use tipos::AvisoIfc as Aviso;

/// Converte um modelo já lido. Roda protegida (ver a documentação do módulo).
pub fn converter(leitura: &Leitura, opcoes: &OpcoesConversao) -> Result<Conversao, Erro> {
    let texto = Arc::clone(&leitura.texto);
    let esquema = leitura.relatorio.esquema.nome_da_biblioteca();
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
            converter_no_texto(&texto, esquema, opcoes_thread, controle, inicio)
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
    esquema: Option<&'static str>,
    opcoes: OpcoesConversao,
    controle: Controle<'_>,
    inicio: Instant,
) -> Result<Conversao, Erro> {
    let Some(esquema) = esquema else {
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
    };
    let mut cx = Contexto::novo(texto, esquema, opcoes, controle)?;
    cx.ler_unidade();
    cx.ler_relacoes()?;
    // Antes de qualquer geometria: o deslocamento vale para todos os placements.
    cx.calcular_deslocamento();

    let mut niveis = cx.ler_niveis()?;
    let mut nivel_de: HashMap<u32, usize> = niveis
        .iter()
        .enumerate()
        .map(|(i, n)| (n.express, i))
        .collect();
    let mut pavimento_criado = None;
    if niveis.is_empty() && cx.opcoes.revit.criar_pavimento_que_falta {
        let (nivel, estruturas) = cx.criar_pavimento()?;
        pavimento_criado = Some(nivel.id);
        nivel_de = estruturas.into_iter().map(|e| (e, 0)).collect();
        niveis.push(nivel);
    }

    let mut paredes = cx.ler_paredes(&niveis, &nivel_de)?;
    let mut resultado_vaos = cx.ler_aberturas(&paredes)?;
    // Parede nativa com vão que não virou nativo: a parede inteira vai para referência.
    cx.rebaixar_paredes_com_vao_nao_nativo(&mut paredes, &mut resultado_vaos)?;
    // O aviso de eixo (IR005) só para as paredes que ficaram nativas.
    cx.avisar_eixos_divergentes(&paredes);
    // E o da parede cujo comprimento o arquivo não diz (IR029, só com as opções do Revit).
    cx.avisar_eixos_presumidos(&paredes);
    // E a que teve a ponta em degrau simplificada (IR030, também só com as opções do Revit).
    let paredes_simplificadas = cx.avisar_pontas_simplificadas(&paredes);
    // E o furo de fundo inclinado, que entrou com o peitoril do trecho plano (IR031, idem).
    let peitoris_simplificados = cx.avisar_peitoris_simplificados(&resultado_vaos.aberturas);
    // E a porta com a marca do giro no pé do vão, que entrou reta, sem ela (IR035, idem).
    let marcas_do_giro = cx.avisar_marcas_do_giro(&resultado_vaos.aberturas);
    // E o vão que não corta a parede (IR032, idem).
    cx.avisar_vaos_que_so_encostam(&resultado_vaos);
    cx.contar_preenchedores(&resultado_vaos)?;

    let comodos = cx.ler_comodos(&niveis, &nivel_de)?;
    let comodo_de: HashMap<u32, usize> = comodos
        .iter()
        .enumerate()
        .map(|(i, c)| (c.express, i))
        .collect();
    let (revestimentos, materiais) =
        cx.ler_revestimentos(&niveis, &nivel_de, &comodos, &comodo_de)?;
    let pilares = cx.ler_pilares(&niveis, &nivel_de)?;
    let vigas = cx.ler_vigas(&niveis, &nivel_de)?;
    let lajes = cx.ler_lajes(&niveis, &nivel_de)?;
    // Referências: as malhas dos pendentes (só eles). O que não tem malha sai daqui como ignorado,
    // e `cx.pendentes` passa a ter só os que viraram objeto de malha.
    cx.ler_outros_produtos()?;
    let prontas = cx.montar_referencias(&nivel_de, &comodos, &comodo_de)?;

    // Ambientes: um por cômodo, e para as paredes e as referências um por (pavimento, nome) pedido
    // pelo arquivo ou "Importado do IFC" (com o pavimento no nome quando há mais de um pavimento com
    // paredes ou referências).
    let mut ambientes: Vec<(Id<Ambiente>, Ambiente)> = comodos
        .iter()
        .map(|c| (c.ambiente_id, c.ambiente.clone()))
        .collect();
    let niveis_com_paredes: BTreeSet<usize> = paredes
        .iter()
        .map(|p| p.nivel)
        .chain(prontas.iter().filter_map(|r| r.nivel))
        .collect();
    let nome_do_grupo = |nivel: Option<usize>, pedido: Option<&String>| -> String {
        match (pedido, nivel) {
            (Some(nome), _) => nome.clone(),
            (None, Some(i)) if niveis_com_paredes.len() > 1 => {
                aplicar::nome_do_grupo_do_nivel(&niveis[i].nivel.nome)
            }
            (None, _) => aplicar::NOME_DO_GRUPO.to_string(),
        }
    };
    let mut grupos: HashMap<(Option<usize>, String), Id<Ambiente>> = HashMap::new();
    let mut ambiente_do_grupo = |nivel: Option<usize>, nome: String| -> Id<Ambiente> {
        *grupos.entry((nivel, nome.clone())).or_insert_with(|| {
            let (pe_direito, id_do_nivel) = match nivel {
                Some(i) => (niveis[i].pe_direito, Some(niveis[i].id)),
                None => (PE_DIREITO_DO_ULTIMO_NIVEL_MM, None),
            };
            let id = aplicar::id_do_grupo(id_do_nivel, &nome);
            ambientes.push((
                id,
                Ambiente {
                    nome,
                    pe_direito,
                    ordem: 0,
                    nivel: id_do_nivel,
                    etiquetas: Vec::new(),
                    codigo: 0,
                },
            ));
            id
        })
    };
    let mut ambiente_da_parede: Vec<Id<Ambiente>> = Vec::with_capacity(paredes.len());
    for p in &paredes {
        cx.conferir_tempo()?;
        let nome = nome_do_grupo(Some(p.nivel), p.ambiente_nome.as_ref());
        ambiente_da_parede.push(ambiente_do_grupo(Some(p.nivel), nome));
    }
    let mut referencias: Vec<ReferenciaLida> = Vec::with_capacity(prontas.len());
    for r in &prontas {
        cx.conferir_tempo()?;
        let ambiente = match r.ambiente_do_comodo {
            Some(a) => a,
            None => {
                let nome = nome_do_grupo(r.nivel, None);
                ambiente_do_grupo(r.nivel, nome)
            }
        };
        referencias.push(ReferenciaLida {
            id: r.id,
            nome: r.nome.clone(),
            tipo_ifc: r.pendente.tipo_ifc.clone(),
            global_id: r.pendente.global_id.clone(),
            ambiente,
            posicao: r.posicao,
            glb: Arc::clone(&r.glb),
            agregador_nativo: r.pendente.agregador_nativo,
        });
    }
    // A posição da referência fica na cota do mundo (a do arquivo). Quem aplica a põe relativa ao
    // piso do ambiente que a malha vai ter, com os níveis já inseridos (I-2, ver
    // `Conversao::aplicar_com`): a cota do arquivo não serve quando o projeto já tem níveis.
    for (ordem, (_, a)) in ambientes.iter_mut().enumerate() {
        a.ordem = ordem as u32;
    }

    // O pé-direito presumido: o do pavimento e o dos ambientes dele que o repetem (o do cômodo com altura no
    // arquivo tem a dele).
    let presumidos: HashMap<Id<Nivel>, Option<f64>> = niveis
        .iter()
        .filter_map(|n| Some((n.id, n.pe_presumido?)))
        .collect();
    let com_altura: HashSet<Id<Ambiente>> = comodos
        .iter()
        .filter(|c| c.altura_no_ambiente)
        .map(|c| c.ambiente_id)
        .collect();
    let mut pes_direitos_a_definir: BTreeMap<IdQualquer, Option<f64>> = presumidos
        .iter()
        .map(|(id, d)| (IdQualquer::de(*id), *d))
        .collect();
    for (id, a) in ambientes.iter().filter(|(id, _)| !com_altura.contains(id)) {
        if let Some(distancia) = a.nivel.and_then(|n| presumidos.get(&n)) {
            pes_direitos_a_definir.insert(IdQualquer::de(*id), *distancia);
        }
    }

    let mut paredes_saida: Vec<(Id<Parede>, Parede)> = Vec::with_capacity(paredes.len());
    let mut paredes_sem_fase: HashSet<Id<Parede>> = HashSet::new();
    for (p, ambiente) in paredes.iter().zip(&ambiente_da_parede) {
        cx.conferir_tempo()?;
        let g = p.geo;
        if p.fase.is_none() {
            paredes_sem_fase.insert(p.id);
        }
        paredes_saida.push((
            p.id,
            Parede {
                ambiente: *ambiente,
                nivel: Some(niveis[p.nivel].id),
                inicio: PontoPlanta::novo(g.inicio[0], g.inicio[1]),
                fim: PontoPlanta::novo(g.fim[0], g.fim[1]),
                espessura: g.espessura,
                altura: g.altura,
                lado_referencia: g.lado,
                fase: p.fase.unwrap_or(Fase::Existente),
                etiquetas: Vec::new(),
                material_face_esquerda: None,
                material_face_direita: None,
            },
        ));
    }

    let mut aberturas_sem_fase: HashSet<Id<Abertura>> = HashSet::new();
    let aberturas: Vec<(Id<Abertura>, Abertura)> = resultado_vaos
        .aberturas
        .iter()
        .map(|a| {
            if a.fase.is_none() {
                aberturas_sem_fase.insert(a.id);
            }
            (
                a.id,
                Abertura {
                    parede: a.parede,
                    tipo: a.tipo,
                    posicao: a.posicao,
                    largura: a.largura,
                    altura: a.altura,
                    peitoril: a.peitoril,
                    sentido: a.sentido,
                    fase: a.fase.unwrap_or(Fase::Existente),
                    etiquetas: Vec::new(),
                    detalhe: a.detalhe.clone(),
                },
            )
        })
        .collect();

    let mut pisos: Vec<(Id<Piso>, Piso)> = Vec::new();
    let mut forros: Vec<(Id<Forro>, Forro)> = Vec::new();
    let mut pisos_sem_fase: HashSet<Id<Piso>> = HashSet::new();
    let mut forros_sem_fase: HashSet<Id<Forro>> = HashSet::new();
    let mut acabamentos_de_reserva: HashMap<Uuid, String> = HashMap::new();
    for r in revestimentos {
        cx.conferir_tempo()?;
        match r {
            RevestimentoLido::Piso(id, p, fase_lida, reserva) => {
                if !fase_lida {
                    pisos_sem_fase.insert(id);
                }
                acabamentos_de_reserva.insert(id.uuid(), reserva);
                pisos.push((id, p));
            }
            RevestimentoLido::Forro(id, f, fase_lida, reserva) => {
                if !fase_lida {
                    forros_sem_fase.insert(id);
                }
                acabamentos_de_reserva.insert(id.uuid(), reserva);
                forros.push((id, f));
            }
        }
    }

    let mut pilares_saida = Vec::with_capacity(pilares.len());
    let mut pilares_sem_fase = HashSet::new();
    for (id, p, fase_lida) in pilares {
        if !fase_lida {
            pilares_sem_fase.insert(id);
        }
        pilares_saida.push((id, p));
    }
    let mut vigas_saida = Vec::with_capacity(vigas.len());
    let mut vigas_sem_fase = HashSet::new();
    for (id, v, fase_lida) in vigas {
        if !fase_lida {
            vigas_sem_fase.insert(id);
        }
        vigas_saida.push((id, v));
    }
    let mut lajes_saida = Vec::with_capacity(lajes.len());
    let mut lajes_sem_fase = HashSet::new();
    for (id, l, fase_lida) in lajes {
        if !fase_lida {
            lajes_sem_fase.insert(id);
        }
        lajes_saida.push((id, l));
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
    let mut conversao = Conversao {
        niveis: niveis_saida,
        ambientes,
        comodos: comodos_saida,
        paredes: paredes_saida,
        aberturas,
        materiais,
        pisos,
        forros,
        pilares: pilares_saida,
        vigas: vigas_saida,
        lajes: lajes_saida,
        pendentes_de_referencia: cx.pendentes,
        referencias,
        avisos: cx.avisos,
        relatorio,
        paredes_simplificadas,
        peitoris_simplificados,
        marcas_do_giro,
        veio_do_revit: false,
        a_conferir: Vec::new(),
        pes_direitos_a_definir,
        pavimento_criado,
        pe_direito_na_faixa: cx.opcoes.revit.pe_direito_na_faixa,
        paredes_sem_fase,
        aberturas_sem_fase,
        pisos_sem_fase,
        forros_sem_fase,
        pilares_sem_fase,
        vigas_sem_fase,
        lajes_sem_fase,
        acabamentos_de_reserva,
    };
    if cx.opcoes.revit.marcar {
        conversao.marcar_o_que_veio_do_revit(&cx.donos_do_guid, &cx.opcoes.suspeitas_do_revit);
    }
    Ok(conversao)
}

/// Conversão vazia, para o esquema que não se lê.
fn vazia(inicio: Instant, avisos: Vec<Aviso>) -> Conversao {
    Conversao {
        niveis: Vec::new(),
        ambientes: Vec::new(),
        comodos: Vec::new(),
        paredes: Vec::new(),
        aberturas: Vec::new(),
        materiais: Vec::new(),
        pisos: Vec::new(),
        forros: Vec::new(),
        pilares: Vec::new(),
        vigas: Vec::new(),
        lajes: Vec::new(),
        pendentes_de_referencia: Vec::new(),
        referencias: Vec::new(),
        avisos,
        paredes_simplificadas: Vec::new(),
        peitoris_simplificados: Vec::new(),
        marcas_do_giro: Vec::new(),
        veio_do_revit: false,
        a_conferir: Vec::new(),
        pes_direitos_a_definir: BTreeMap::new(),
        pavimento_criado: None,
        pe_direito_na_faixa: false,
        paredes_sem_fase: HashSet::new(),
        aberturas_sem_fase: HashSet::new(),
        pisos_sem_fase: HashSet::new(),
        forros_sem_fase: HashSet::new(),
        pilares_sem_fase: HashSet::new(),
        vigas_sem_fase: HashSet::new(),
        lajes_sem_fase: HashSet::new(),
        acabamentos_de_reserva: HashMap::new(),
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
