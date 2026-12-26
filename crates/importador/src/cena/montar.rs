//! Montagem da [`Cena`] a partir de uma [`CenaBruta`]: conferências, pré-ordem,
//! matrizes globais e medição.

use super::matriz::{IDENTIDADE, finita, multiplicar};
use super::medir::conferir_cancelado;
use super::{
    Cena, CenaBruta, CodigoDeOcorrencia, ErroCena, No, Ocorrencia, Opcoes, ProblemaHierarquia,
    medir_nos, ordenar_ocorrencias,
};
use crate::Acompanhamento;

/// Máximo de avisos que a cena guarda (o excedente vira uma frase só).
const MAX_AVISOS: usize = 100;

/// Estado de um nó no percurso.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visita {
    /// Ainda não visitado.
    Nova,
    /// Está no caminho da raiz até o nó atual (se for alcançado de novo, é um ciclo).
    NoCaminho,
    /// Já visitado, com toda a subárvore.
    Concluida,
}

/// Um passo do percurso iterativo: o nó (na ordem de entrada), a posição dele em
/// `nos` e o próximo filho a visitar.
struct Passo {
    bruto: usize,
    posicao: usize,
    proximo_filho: usize,
}

fn indice_fora(o_que: &'static str, indice: usize, total: usize) -> ErroCena {
    ErroCena::IndiceForaDoIntervalo {
        o_que,
        indice,
        total,
    }
}

/// Monta a cena: confere limites, índices e hierarquia (ciclo, dois pais; sem
/// recursão), põe os nós em pré-ordem, calcula as matrizes globais e mede cada nó com
/// malha (e cada corpo solto, se a malha tem mais de um).
///
/// É [`montar_acompanhado`] sem cancelamento e sem progresso.
///
/// - Só entram em [`Cena::nos`] os nós alcançáveis a partir de [`CenaBruta::raizes`]
///   (como o glTF faz com nós fora da cena); os demais são descartados, a não ser que
///   formem um ciclo, o que dá erro.
/// - [`No::indice_origem`] é a posição do nó em [`CenaBruta::nos`].
/// - Passar de `max_nos` dá [`ErroCena::LimiteExcedido`]; índice de nó, malha, material ou
///   textura fora do intervalo dá [`ErroCena::IndiceForaDoIntervalo`]; matriz ou unidade não
///   finita dá [`ErroCena::ValorNaoFinito`]; ciclo, nó com dois pais ou raiz que é filha de
///   outro nó dá [`ErroCena::HierarquiaInvalida`].
/// - Passar de `max_triangulos_medidos` **não é erro**: a medição para e a cena sai com
///   [`Cena::medicao_incompleta`].
/// - Os avisos passam de 100? Os últimos viram uma frase só ("e mais N avisos").
pub fn montar(bruta: CenaBruta, opcoes: &Opcoes) -> Result<Cena, ErroCena> {
    montar_acompanhado(bruta, opcoes, &Acompanhamento::default())
}

/// Como [`montar`], com cancelamento e progresso de `acomp`. Cancelado, devolve
/// [`ErroCena::Cancelado`]; a conferência é a cada nó no percurso e a cada nó com malha
/// medido (a parte lenta).
pub fn montar_acompanhado(
    bruta: CenaBruta,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroCena> {
    conferir_cancelado(acomp)?;
    let CenaBruta {
        formato,
        nos: mut nos_brutos,
        raizes: raizes_brutas,
        malhas,
        materiais,
        mut texturas,
        mm_por_unidade,
        unidade_informada,
        eixo_para_cima,
        mut avisos,
        mut ocorrencias,
        gerador,
        extras,
    } = bruta;
    // As imagens das texturas (de qualquer formato) passam pela mesma conferência de tamanho e
    // formato. O que não passa vira um aviso e a textura fica sem bytes.
    crate::imagens::validar(&mut texturas, &mut avisos, &mut ocorrencias);

    if nos_brutos.len() > opcoes.limites.max_nos {
        return Err(ErroCena::LimiteExcedido {
            limite: "o número de nós",
            valor: nos_brutos.len() as u64,
            maximo: opcoes.limites.max_nos as u64,
        });
    }
    if !mm_por_unidade.is_finite() {
        return Err(ErroCena::ValorNaoFinito {
            onde: "a unidade do arquivo (milímetros por unidade)".to_string(),
        });
    }

    // Índices de nós, malhas, materiais e texturas.
    let total_nos = nos_brutos.len();
    if let Some(&r) = raizes_brutas.iter().find(|&&r| r >= total_nos) {
        return Err(indice_fora("nó", r, total_nos));
    }
    for no in &nos_brutos {
        if let Some(&f) = no.filhos.iter().find(|&&f| f >= total_nos) {
            return Err(indice_fora("nó", f, total_nos));
        }
        if let Some(m) = no.malha.filter(|&m| m >= malhas.len()) {
            return Err(indice_fora("malha", m, malhas.len()));
        }
    }
    let materiais_total = materiais.len();
    let material_ruim = malhas
        .iter()
        .flat_map(|m| &m.triangulos)
        .filter_map(|t| t.material)
        .find(|&m| m >= materiais_total);
    if let Some(m) = material_ruim {
        return Err(indice_fora("material", m, materiais_total));
    }
    if let Some(t) = materiais
        .iter()
        .filter_map(|m| m.textura_cor_base)
        .find(|&t| t >= texturas.len())
    {
        return Err(indice_fora("textura", t, texturas.len()));
    }

    // Hierarquia: um nó só pode ser filho de um pai (e uma vez só).
    let mut pai_bruto: Vec<Option<usize>> = vec![None; total_nos];
    for (pai, no) in nos_brutos.iter().enumerate() {
        for &filho in &no.filhos {
            let marca = pai_bruto
                .get_mut(filho)
                .ok_or_else(|| indice_fora("nó", filho, total_nos))?;
            if marca.is_some() {
                return Err(ErroCena::HierarquiaInvalida {
                    no: filho,
                    problema: ProblemaHierarquia::DoisPais,
                });
            }
            *marca = Some(pai);
        }
    }

    // Percurso em pré-ordem, sem recursão.
    conferir_cancelado(acomp)?;
    let mut visita = vec![Visita::Nova; total_nos];
    let mut nos: Vec<No> = Vec::with_capacity(total_nos);
    let mut raizes: Vec<usize> = Vec::with_capacity(raizes_brutas.len());
    let mut mapa_no: Vec<Option<usize>> = vec![None; total_nos];
    let mut ocorrencias_montagem: Vec<Ocorrencia> = Vec::new();
    let mut pilha: Vec<Passo> = Vec::new();
    for &inicial in &raizes_brutas {
        entrar(
            &mut nos_brutos,
            inicial,
            None,
            &mut visita,
            &mut nos,
            &mut raizes,
            &mut pilha,
            &mut mapa_no,
            &mut avisos,
            &mut ocorrencias_montagem,
        )?;
        while let Some(topo) = pilha.last_mut() {
            conferir_cancelado(acomp)?;
            let filho = nos_brutos
                .get(topo.bruto)
                .and_then(|n| n.filhos.get(topo.proximo_filho))
                .copied();
            match filho {
                Some(filho) => {
                    topo.proximo_filho += 1;
                    let pai = topo.posicao;
                    entrar(
                        &mut nos_brutos,
                        filho,
                        Some(pai),
                        &mut visita,
                        &mut nos,
                        &mut raizes,
                        &mut pilha,
                        &mut mapa_no,
                        &mut avisos,
                        &mut ocorrencias_montagem,
                    )?;
                }
                None => {
                    if let Some(v) = visita.get_mut(topo.bruto) {
                        *v = Visita::Concluida;
                    }
                    pilha.pop();
                }
            }
        }
    }
    // Raiz que é filha de outro nó: o pai (e a transformação dele) seria ignorado em
    // silêncio e a medida sairia errada. (Ciclos já deram erro acima.)
    if let Some(&r) = raizes_brutas
        .iter()
        .find(|&&r| pai_bruto.get(r).copied().flatten().is_some())
    {
        return Err(ErroCena::HierarquiaInvalida {
            no: r,
            problema: ProblemaHierarquia::DoisPais,
        });
    }
    // Nós fora das raízes são descartados, mas um ciclo entre eles é um erro.
    if let Some(no) = achar_ciclo_isolado(&pai_bruto, &visita) {
        return Err(ErroCena::HierarquiaInvalida {
            no,
            problema: ProblemaHierarquia::Ciclo,
        });
    }

    for oc in &mut ocorrencias {
        if let Some(bruto) = oc.no {
            oc.no = mapa_no.get(bruto).copied().flatten();
        }
    }
    ocorrencias.extend(ocorrencias_montagem);
    ordenar_ocorrencias(&mut ocorrencias);

    // Os nós brutos já viraram `nos` (nome e extras foram movidos): sai da memória antes da medição.
    drop(nos_brutos);
    let medicao_incompleta = medir_nos(&mut nos, &malhas, mm_por_unidade, opcoes, acomp)?;

    if avisos.len() > MAX_AVISOS {
        let omitidos = avisos.len() - (MAX_AVISOS - 1);
        avisos.truncate(MAX_AVISOS - 1);
        avisos.push(format!(
            "... e mais {omitidos} avisos que não foram listados."
        ));
    }

    Ok(Cena {
        formato,
        nos,
        raizes,
        malhas,
        materiais,
        texturas,
        mm_por_unidade,
        unidade_informada,
        eixo_para_cima,
        avisos,
        ocorrencias,
        gerador,
        extras,
        medicao_incompleta,
    })
}

/// Marca `bruto` como visitado, cria o `No` e o põe no topo da pilha.
#[allow(clippy::too_many_arguments)]
fn entrar(
    brutos: &mut [super::NoBruto],
    bruto: usize,
    pai: Option<usize>,
    visita: &mut [Visita],
    nos: &mut Vec<No>,
    raizes: &mut Vec<usize>,
    pilha: &mut Vec<Passo>,
    mapa_no: &mut [Option<usize>],
    avisos: &mut Vec<String>,
    ocorrencias: &mut Vec<Ocorrencia>,
) -> Result<(), ErroCena> {
    let estado = visita
        .get_mut(bruto)
        .ok_or_else(|| indice_fora("nó", bruto, brutos.len()))?;
    match *estado {
        Visita::Nova => {}
        Visita::NoCaminho => {
            return Err(ErroCena::HierarquiaInvalida {
                no: bruto,
                problema: ProblemaHierarquia::Ciclo,
            });
        }
        Visita::Concluida => {
            return Err(ErroCena::HierarquiaInvalida {
                no: bruto,
                problema: ProblemaHierarquia::DoisPais,
            });
        }
    }
    *estado = Visita::NoCaminho;
    let total = brutos.len();
    let origem = brutos
        .get_mut(bruto)
        .ok_or_else(|| indice_fora("nó", bruto, total))?;
    let posicao = nos.len();
    let (matriz_local, global, malha) = if !finita(&origem.matriz_local) {
        avisos.push(format!(
            "A matriz local do nó {bruto} tem valor não finito; o nó entrou sem malha na origem."
        ));
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::MatrizNaoFinita,
            no: Some(posicao),
            quantidade: 1,
            dados: None,
        });
        let global_pai = pai
            .and_then(|p| nos.get(p))
            .map_or(IDENTIDADE, |p| p.matriz_global);
        (IDENTIDADE, global_pai, None)
    } else {
        let g = match pai.and_then(|p| nos.get(p)) {
            Some(pai) => multiplicar(&pai.matriz_global, &origem.matriz_local),
            None => origem.matriz_local,
        };
        if !finita(&g) {
            avisos.push(format!(
                "A matriz global do nó {bruto} estourou para valor não finito; o nó entrou sem malha na origem."
            ));
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::MatrizNaoFinita,
                no: Some(posicao),
                quantidade: 1,
                dados: None,
            });
            (IDENTIDADE, IDENTIDADE, None)
        } else {
            (origem.matriz_local, g, origem.malha)
        }
    };
    mapa_no[bruto] = Some(posicao);
    nos.push(No {
        indice_origem: bruto,
        nome: origem.nome.take(),
        pai,
        filhos: Vec::new(),
        matriz_local,
        matriz_global: global,
        malha,
        extras: origem.extras.take(),
        candidata: None,
        corpos: Vec::new(),
    });
    match pai {
        Some(p) => {
            if let Some(pai) = nos.get_mut(p) {
                pai.filhos.push(posicao);
            }
        }
        None => raizes.push(posicao),
    }
    pilha.push(Passo {
        bruto,
        posicao,
        proximo_filho: 0,
    });
    Ok(())
}

/// Procura, entre os nós que o percurso não visitou, um que esteja num ciclo (cada nó
/// tem no máximo um pai, então basta subir pelos pais). Custo linear.
fn achar_ciclo_isolado(pai: &[Option<usize>], visita: &[Visita]) -> Option<usize> {
    // 0: não visto; 1: no caminho atual; 2: já resolvido.
    let mut marca = vec![0u8; pai.len()];
    let mut caminho: Vec<usize> = Vec::new();
    for inicio in 0..pai.len() {
        if visita.get(inicio) != Some(&Visita::Nova) || marca[inicio] != 0 {
            continue;
        }
        caminho.clear();
        let mut atual = Some(inicio);
        let mut achado = None;
        while let Some(n) = atual {
            match marca[n] {
                0 => {
                    marca[n] = 1;
                    caminho.push(n);
                    atual = pai[n];
                }
                1 => {
                    achado = Some(n);
                    break;
                }
                _ => break,
            }
        }
        if achado.is_some() {
            return achado;
        }
        for &n in &caminho {
            marca[n] = 2;
        }
    }
    None
}

#[cfg(test)]
mod testes {
    use super::montar;
    use crate::Value;
    use crate::cena::matriz::IDENTIDADE;
    use crate::cena::{CenaBruta, Eixo, Formato, NoBruto, Opcoes};

    #[test]
    fn nome_e_extras_chegam_a_cena() {
        // Três nós em cadeia (raiz, filho, neto), cada um com nome e extras próprios.
        let no = |nome: &str, filhos: Vec<usize>| NoBruto {
            nome: Some(nome.to_string()),
            filhos,
            matriz_local: IDENTIDADE,
            malha: None,
            extras: Some(Value::String(format!("extras de {nome}"))),
        };
        let bruta = CenaBruta {
            formato: Formato::Skp,
            nos: vec![
                no("Raiz", vec![1]),
                no("Filho", vec![2]),
                no("Neto", vec![]),
            ],
            raizes: vec![0],
            malhas: Vec::new(),
            materiais: Vec::new(),
            texturas: Vec::new(),
            mm_por_unidade: 1000.0,
            unidade_informada: true,
            eixo_para_cima: Eixo::Y,
            avisos: Vec::new(),
            ocorrencias: Vec::new(),
            gerador: None,
            extras: None,
        };
        let cena = montar(bruta, &Opcoes::default()).expect("a cena monta");
        assert_eq!(cena.nos.len(), 3);
        for (i, nome) in ["Raiz", "Filho", "Neto"].iter().enumerate() {
            assert_eq!(cena.nos[i].nome.as_deref(), Some(*nome));
            assert_eq!(
                cena.nos[i].extras,
                Some(Value::String(format!("extras de {nome}")))
            );
        }
    }
}
