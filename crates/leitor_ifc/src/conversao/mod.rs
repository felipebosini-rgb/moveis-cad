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

/// Limite de deslocamento: um ponto além de 1 km (1e6 mm) da origem liga o deslocamento.
const LIMITE_SEM_DESLOCAMENTO_MM: f64 = 1.0e6;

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
    cx.ler_relacoes();

    let niveis = cx.ler_niveis()?;
    let nivel_de: HashMap<u32, usize> = niveis
        .iter()
        .enumerate()
        .map(|(i, n)| (n.express, i))
        .collect();

    let paredes = cx.ler_paredes(&niveis, &nivel_de)?;
    let resultado_vaos = cx.ler_aberturas(&paredes)?;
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
        match r {
            RevestimentoLido::Piso(id, p) => pisos.push((id, p)),
            RevestimentoLido::Forro(id, f) => forros.push((id, f)),
        }
    }

    let mut comodos_saida: Vec<(Id<Comodo>, Comodo)> = Vec::with_capacity(comodos.len());
    for c in &comodos {
        comodos_saida.push((c.id, c.comodo.clone()));
    }
    let mut niveis_saida: Vec<(Id<Nivel>, Nivel)> = Vec::with_capacity(niveis.len());
    for n in &niveis {
        niveis_saida.push((n.id, n.nivel.clone()));
    }

    let deslocamento = deslocamento_do_conjunto(
        &mut paredes_saida,
        &mut comodos_saida,
        &mut pisos,
        &mut forros,
    );

    let relatorio = RelatorioConversao {
        unidade: cx.unidade.clone(),
        mm_por_unidade: cx.mm,
        deslocamento_mm: deslocamento,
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
            tempo: inicio.elapsed(),
            contagens: BTreeMap::new(),
        },
    }
}

/// O deslocamento horizontal do arquivo: zero quando a obra inteira está a menos de 1 km da
/// origem; senão o centro da caixa dos objetos nativos, arredondado ao metro, é subtraído de
/// todas as coordenadas planas (paredes, cômodos, pisos e forros). Elevações não se deslocam.
fn deslocamento_do_conjunto(
    paredes: &mut [(Id<Parede>, Parede)],
    comodos: &mut [(Id<Comodo>, Comodo)],
    pisos: &mut [(Id<Piso>, Piso)],
    forros: &mut [(Id<Forro>, Forro)],
) -> (f64, f64) {
    let mut pontos: Vec<(f64, f64)> = Vec::new();
    for (_, p) in paredes.iter() {
        pontos.push((p.inicio.x, p.inicio.y));
        pontos.push((p.fim.x, p.fim.y));
    }
    for (_, c) in comodos.iter() {
        pontos.extend(c.contorno.iter().map(|q| (q.x, q.y)));
    }
    for (_, p) in pisos.iter() {
        if let Some(c) = &p.contorno {
            pontos.extend(c.iter().map(|q| (q.x, q.y)));
        }
    }
    for (_, f) in forros.iter() {
        if let Some(c) = &f.contorno {
            pontos.extend(c.iter().map(|q| (q.x, q.y)));
        }
    }
    if pontos.is_empty()
        || pontos.iter().all(|(x, y)| {
            x.abs() <= LIMITE_SEM_DESLOCAMENTO_MM && y.abs() <= LIMITE_SEM_DESLOCAMENTO_MM
        })
    {
        return (0.0, 0.0);
    }
    let minx = pontos.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let maxx = pontos.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let miny = pontos.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let maxy = pontos.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let arredondar = |v: f64| (v / 1000.0).round() * 1000.0;
    let dx = arredondar((minx + maxx) / 2.0);
    let dy = arredondar((miny + maxy) / 2.0);
    for (_, p) in paredes.iter_mut() {
        p.inicio.x -= dx;
        p.inicio.y -= dy;
        p.fim.x -= dx;
        p.fim.y -= dy;
    }
    let deslocar = |pts: &mut Vec<modelo::PontoPlanta>| {
        for q in pts.iter_mut() {
            q.x -= dx;
            q.y -= dy;
        }
    };
    for (_, c) in comodos.iter_mut() {
        deslocar(&mut c.contorno);
    }
    for (_, p) in pisos.iter_mut() {
        if let Some(c) = &mut p.contorno {
            deslocar(c);
        }
    }
    for (_, f) in forros.iter_mut() {
        if let Some(c) = &mut f.contorno {
            deslocar(c);
        }
    }
    (dx, dy)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn deslocamento_fica_zero_perto_da_origem() {
        let mut paredes = vec![(
            Id::novo(),
            Parede {
                ambiente: Id::novo(),
                inicio: modelo::PontoPlanta::novo(0.0, 0.0),
                fim: modelo::PontoPlanta::novo(999_000.0, 0.0),
                espessura: 100.0,
                altura: 2700.0,
                lado_referencia: modelo::LadoReferencia::Centro,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
            },
        )];
        assert_eq!(
            deslocamento_do_conjunto(&mut paredes, &mut [], &mut [], &mut []),
            (0.0, 0.0)
        );
    }

    #[test]
    fn deslocamento_arredonda_ao_metro_e_desloca_tudo() {
        let p = |x: f64, y: f64| modelo::PontoPlanta::novo(x, y);
        let parede = |i: modelo::PontoPlanta, f: modelo::PontoPlanta| Parede {
            ambiente: Id::novo(),
            inicio: i,
            fim: f,
            espessura: 100.0,
            altura: 2700.0,
            lado_referencia: modelo::LadoReferencia::Centro,
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
        };
        let mut paredes = vec![(
            Id::novo(),
            parede(p(6_590_000.0, 2_000_000.0), p(6_592_600.0, 2_000_000.0)),
        )];
        let (dx, dy) = deslocamento_do_conjunto(&mut paredes, &mut [], &mut [], &mut []);
        assert_eq!((dx, dy), (6_591_000.0, 2_000_000.0));
        assert_eq!(paredes[0].1.inicio, p(-1000.0, 0.0));
        assert_eq!(paredes[0].1.fim, p(1600.0, 0.0));
    }
}
