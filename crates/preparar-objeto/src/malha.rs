//! Redução da malha acima do teto de triângulos, com as travas da curadoria.
//!
//! Usa o simplificador do `vista3d` (o mesmo do editor: `editor::simplificacao_bloco` faz as conversões)
//! com `medir_desvio` para conferir o desvio real. O teto é do objeto inteiro: conta-se por nó visível que
//! usa cada malha (um conjunto de 10 cadeiras com a mesma malha conta 10 vezes), e o orçamento é repartido
//! entre as malhas: cada uma desce até o alvo dela, e o que uma malha não reduz (bordas, costuras, desvio)
//! passa para as outras. Só altera a cena se todas as travas passarem: desvio medido até o limite, caixa
//! que não muda mais que a tolerância e o total no teto.

use importador::Cena;
use vista3d::cena::{MalhaMundo, caixa_da_decoracao};
use vista3d::simplificacao::{AMOSTRAS_DA_MEDIDA, Parada, Simplificador, medir_desvio};

use crate::Opcoes;

/// Malhas com até este número de triângulos ficam inteiras, fora do orçamento (um fio, um puxador). Só entram
/// no orçamento quando elas, sozinhas, já passam do teto.
const TRIANGULOS_FIXOS_ATE: usize = 500;

/// Limite de desvio de cada malha, como fração da diagonal dela (vale além do limite do objeto, o menor deles).
const FRACAO_DA_DIAGONAL_DA_MALHA: f64 = 0.02;

/// Alvo mínimo, em triângulos, de uma malha que entra na redução.
const ALVO_MINIMO: usize = 4;

/// Quanto o alvo cresce a cada recuo, quando o desvio medido passa do limite (malha menos reduzida).
const PASSO_DO_RECUO: f64 = 1.25;

/// Resultado de uma redução aceita (ou de uma malha que já estava dentro do teto).
#[derive(Debug, Clone, PartialEq)]
pub struct Reducao {
    pub antes: usize,
    pub depois: usize,
    /// Maior desvio medido entre as malhas reduzidas (mm). Zero se não houve redução.
    pub desvio_mm: f64,
    /// Limite de desvio que valeu para este objeto (mm): o menor entre o fixo e o relativo à diagonal.
    pub limite_mm: f64,
    /// Caixa em mm antes e depois: `[min_x, min_y, min_z, max_x, max_y, max_z]`.
    pub caixa_antes: [f64; 6],
    pub caixa_depois: [f64; 6],
    /// Se alguma malha foi reduzida.
    pub reduziu: bool,
}

/// Quantas vezes cada malha aparece na cena: número de nós visíveis que a usam (a mesma regra de
/// visibilidade do editor e da escrita do GLB: `extras.skp.visivel` falso esconde o nó e os filhos).
pub fn usos_por_malha(cena: &Cena) -> Vec<usize> {
    let visiveis = nos_visiveis(cena);
    let mut usos = vec![0usize; cena.malhas.len()];
    for (idx, no) in cena.nos.iter().enumerate() {
        if !visiveis[idx] {
            continue;
        }
        if let Some(m) = no.malha.filter(|m| *m < usos.len()) {
            usos[m] += 1;
        }
    }
    usos
}

/// Por nó, se ele é visível: `extras.skp.visivel` falso esconde o nó, e os filhos dele (como no editor).
fn nos_visiveis(cena: &Cena) -> Vec<bool> {
    let mut oculto = vec![false; cena.nos.len()];
    for (idx, no) in cena.nos.iter().enumerate() {
        let pai_oculto = no.pai.and_then(|p| oculto.get(p).copied()).unwrap_or(false);
        let proprio = no
            .extras
            .as_ref()
            .and_then(|e| e.get("skp"))
            .and_then(|s| s.get("visivel"))
            .and_then(serde_json::Value::as_bool)
            == Some(false);
        oculto[idx] = pai_oculto || proprio;
    }
    oculto.into_iter().map(|o| !o).collect()
}

/// Número de triângulos que o programa desenha: cada malha conta uma vez por nó visível que a usa.
pub fn triangulos(cena: &Cena) -> usize {
    triangulos_com_usos(cena, &usos_por_malha(cena))
}

fn triangulos_com_usos(cena: &Cena, usos: &[usize]) -> usize {
    cena.malhas
        .iter()
        .zip(usos)
        .map(|(m, &k)| m.triangulos.len().saturating_mul(k))
        .fold(0usize, usize::saturating_add)
}

/// Caixa da cena em mm, no formato `[min_x, min_y, min_z, max_x, max_y, max_z]`.
pub fn caixa_em_mm(cena: &Cena) -> [f64; 6] {
    let caixa = caixa_da_decoracao(cena);
    [
        caixa.min[0],
        caixa.min[1],
        caixa.min[2],
        caixa.max[0],
        caixa.max[1],
        caixa.max[2],
    ]
}

/// Diagonal da caixa (mm).
fn diagonal(caixa: &[f64; 6]) -> f64 {
    let dx = caixa[3] - caixa[0];
    let dy = caixa[4] - caixa[1];
    let dz = caixa[5] - caixa[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Limite de desvio: o menor entre o fixo (3 mm) e o relativo à diagonal (0,5%).
pub fn limite_de_desvio(caixa: &[f64; 6], opcoes: &Opcoes) -> f64 {
    opcoes
        .desvio_maximo_mm
        .min(opcoes.desvio_relativo_diagonal * diagonal(caixa))
}

/// Escala (unidade do arquivo -> mm) de uma malha, como o editor: a maior escala entre as instâncias
/// visíveis (fator da matriz do nó vezes `mm_por_unidade`). Sem instância visível, vale `mm_por_unidade`.
/// Começa do maior fator real: um nó que reduz a malha (escala 0,01) não cai para escala 1.
fn escala_da_malha(cena: &Cena, indice: usize) -> f64 {
    let visiveis = nos_visiveis(cena);
    let maior = cena
        .nos
        .iter()
        .enumerate()
        .filter(|(i, n)| visiveis[*i] && n.malha == Some(indice))
        .map(|(_, n)| {
            editor::simplificacao_bloco::fator_escala_matriz(&n.matriz_global) * cena.mm_por_unidade
        })
        .filter(|e| e.is_finite() && *e > 1e-12)
        .reduce(f64::max);
    maior.unwrap_or(cena.mm_por_unidade)
}

/// Uma malha já convertida para mm, com o que a volta ao importador precisa.
struct EmMm {
    malha: MalhaMundo,
    com_uv: Vec<bool>,
    escala: f64,
    triangulos: usize,
    /// Limite de desvio desta malha (mm): o do objeto, ou 2% da diagonal dela se for menor.
    limite_mm: f64,
}

/// Diagonal (mm) da caixa dos pontos.
fn diagonal_dos_pontos(pontos: &[[f64; 3]]) -> f64 {
    let mut minimo = [f64::MAX; 3];
    let mut maximo = [f64::MIN; 3];
    for p in pontos {
        for eixo in 0..3 {
            minimo[eixo] = minimo[eixo].min(p[eixo]);
            maximo[eixo] = maximo[eixo].max(p[eixo]);
        }
    }
    if pontos.is_empty() {
        return 0.0;
    }
    (0..3)
        .map(|eixo| (maximo[eixo] - minimo[eixo]).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Uma malha reduzida (ou que não reduziu), com o motivo de não ter chegado ao alvo quando não chegou.
struct Tentativa {
    /// `None` = a malha fica como está.
    malha: Option<MalhaMundo>,
    triangulos: usize,
    desvio_mm: f64,
    /// Se o desvio de alguma tentativa passou do limite (o primeiro valor medido que passou).
    desvio_que_recusou: Option<f64>,
    parada: Option<Parada>,
}

/// Procura a redução de uma malha até `alvo` triângulos dentro do limite de desvio da malha. Se o desvio medido
/// passa do limite, recua o alvo (uma contagem maior tira menos colapsos, logo erra menos). Nunca aceita um
/// resultado com desvio acima do limite.
fn tentar(em_mm: &EmMm, alvo: usize) -> Tentativa {
    let n = em_mm.triangulos;
    let limite_mm = em_mm.limite_mm;
    let mut alvo_da_vez = alvo.max(1);
    let mut desvio_que_recusou = None;
    loop {
        let mut simplificador = Simplificador::novo(&em_mm.malha);
        let parada = simplificador.avancar(alvo_da_vez, limite_mm, usize::MAX);
        let saida = simplificador.extrair();
        let medido = medir_desvio(&em_mm.malha, &saida, AMOSTRAS_DA_MEDIDA);
        if medido <= limite_mm {
            let triangulos = saida.triangulos.len();
            return Tentativa {
                malha: (triangulos < n).then_some(saida),
                triangulos: triangulos.min(n),
                desvio_mm: if triangulos < n { medido } else { 0.0 },
                desvio_que_recusou,
                parada: Some(parada),
            };
        }
        desvio_que_recusou.get_or_insert(medido);
        if alvo_da_vez >= n {
            // Sem colapso algum a malha não muda: não deveria desviar, mas a malha fica como está.
            return Tentativa {
                malha: None,
                triangulos: n,
                desvio_mm: 0.0,
                desvio_que_recusou,
                parada: None,
            };
        }
        alvo_da_vez = (((alvo_da_vez as f64) * PASSO_DO_RECUO).ceil() as usize).min(n);
    }
}

/// Repartição do orçamento de triângulos entre as malhas ativas, pelo número de triângulos que cada uma
/// desenha (`usos * triangulos`). Uma malha cuja parte cabe inteira fica com o total dela (sem redução).
/// Devolve, por malha, o alvo por instância, e se ela fica inteira.
fn repartir(
    ativas: &[usize],
    usos: &[usize],
    triangulos: &[usize],
    orcamento: f64,
) -> Vec<(usize, usize, bool)> {
    let mut restantes: Vec<usize> = ativas.to_vec();
    let mut sobra = orcamento.max(0.0);
    let mut inteiras: Vec<usize> = Vec::new();
    loop {
        let peso: f64 = restantes
            .iter()
            .map(|&m| (usos[m] * triangulos[m]) as f64)
            .sum();
        if peso <= 0.0 {
            break;
        }
        let cabem: Vec<usize> = restantes
            .iter()
            .copied()
            .filter(|&m| sobra * triangulos[m] as f64 / peso >= triangulos[m] as f64)
            .collect();
        if cabem.is_empty() {
            break;
        }
        for &m in &cabem {
            inteiras.push(m);
            sobra -= (usos[m] * triangulos[m]) as f64;
        }
        sobra = sobra.max(0.0);
        restantes.retain(|m| !cabem.contains(m));
    }
    let peso: f64 = restantes
        .iter()
        .map(|&m| (usos[m] * triangulos[m]) as f64)
        .sum();
    let mut saida = Vec::with_capacity(ativas.len());
    for &m in ativas {
        if inteiras.contains(&m) {
            saida.push((m, triangulos[m], true));
        } else {
            let alvo = if peso > 0.0 {
                (sobra * triangulos[m] as f64 / peso).floor() as usize
            } else {
                0
            };
            saida.push((m, alvo.max(ALVO_MINIMO), false));
        }
    }
    saida
}

/// Motivo de uma malha que não chegou ao alvo, em português.
fn motivo_de_nao_chegar(tentativa: &Tentativa, limite_mm: f64) -> String {
    if let Some(medido) = tentativa.desvio_que_recusou {
        return format!("desvio de {medido:.2} mm passa do limite de {limite_mm:.2} mm");
    }
    match tentativa.parada {
        Some(Parada::SemMaisColapsos) => {
            "sem mais colapsos válidos (bordas, costuras ou dobras)".to_owned()
        }
        Some(Parada::ErroMaximo) => {
            format!("o próximo colapso passa do limite de desvio de {limite_mm:.2} mm")
        }
        _ => "não reduz".to_owned(),
    }
}

/// Recusa da redução: o motivo, e quantos triângulos o objeto ficou (para o laudo). Sem alteração na cena.
#[derive(Debug)]
pub struct Recusa {
    pub motivo: String,
    /// Triângulos depois da tentativa: o total alcançado na recusa pelo teto; o original, se a cena não mudou.
    pub depois: usize,
}

/// Reduz a cena até o teto de triângulos. Em caso de recusa devolve o motivo e não altera a cena.
pub fn reduzir(cena: &mut Cena, opcoes: &Opcoes) -> Result<Reducao, Recusa> {
    let usos = usos_por_malha(cena);
    let antes = triangulos_com_usos(cena, &usos);
    let caixa_antes = caixa_em_mm(cena);
    let limite_mm = limite_de_desvio(&caixa_antes, opcoes);
    let sem_reducao = Reducao {
        antes,
        depois: antes,
        desvio_mm: 0.0,
        limite_mm,
        caixa_antes,
        caixa_depois: caixa_antes,
        reduziu: false,
    };
    if antes <= opcoes.triangulos_maximos {
        return Ok(sem_reducao);
    }

    let n_malhas = cena.malhas.len();
    let triangulos_de: Vec<usize> = cena.malhas.iter().map(|m| m.triangulos.len()).collect();
    // As malhas pequenas (até 500 triângulos) ficam inteiras, fora do orçamento. Só entram nele quando elas,
    // sozinhas, já passam do teto. As demais malhas usadas entram no orçamento.
    let soma_das_pequenas: usize = (0..n_malhas)
        .filter(|&m| usos[m] > 0 && triangulos_de[m] <= TRIANGULOS_FIXOS_ATE)
        .map(|m| usos[m] * triangulos_de[m])
        .sum();
    let pequenas_no_orcamento = soma_das_pequenas > opcoes.triangulos_maximos;
    let candidatas: Vec<usize> = (0..n_malhas)
        .filter(|&m| {
            usos[m] > 0
                && triangulos_de[m] > 0
                && (pequenas_no_orcamento || triangulos_de[m] > TRIANGULOS_FIXOS_ATE)
        })
        .collect();
    // O que não entra no orçamento fica como está e já conta no total.
    let fixo_inicial: usize = (0..n_malhas)
        .filter(|m| usos[*m] > 0 && !candidatas.contains(m))
        .map(|m| usos[m] * triangulos_de[m])
        .sum();

    let mut em_mm: Vec<Option<EmMm>> = (0..n_malhas).map(|_| None).collect();
    for &m in &candidatas {
        let escala = escala_da_malha(cena, m);
        let (malha, com_uv) = editor::simplificacao_bloco::importador_para_malha_mundo(
            &cena.malhas[m],
            &cena.materiais,
            escala,
        );
        let limite_mm =
            limite_mm.min(FRACAO_DA_DIAGONAL_DA_MALHA * diagonal_dos_pontos(&malha.posicoes));
        em_mm[m] = Some(EmMm {
            triangulos: triangulos_de[m],
            malha,
            com_uv,
            escala,
            limite_mm,
        });
    }

    // Rodadas: as malhas que não chegam ao alvo ficam com o que deu (fixas), e o orçamento que sobrou é
    // repartido de novo entre as outras. Termina quando todas as ativas chegam ao alvo.
    let mut fixas: Vec<Option<Tentativa>> = (0..n_malhas).map(|_| None).collect();
    let mut curtas: Vec<(usize, String)> = Vec::new();
    let mut resultado: Vec<Option<Tentativa>> = (0..n_malhas).map(|_| None).collect();
    loop {
        let fixo: usize = fixo_inicial
            + (0..n_malhas)
                .filter_map(|m| fixas[m].as_ref().map(|t| usos[m] * t.triangulos))
                .sum::<usize>();
        let ativas: Vec<usize> = candidatas
            .iter()
            .copied()
            .filter(|&m| fixas[m].is_none())
            .collect();
        if ativas.is_empty() {
            break;
        }
        let orcamento = opcoes.triangulos_maximos.saturating_sub(fixo) as f64;
        let partes = repartir(&ativas, &usos, &triangulos_de, orcamento);
        let mut rodada: Vec<(usize, Tentativa)> = Vec::new();
        let mut esta_rodada_curta: Vec<(usize, String)> = Vec::new();
        for (m, alvo, inteira) in partes {
            let Some(mm) = em_mm[m].as_ref() else {
                continue;
            };
            let tentativa = if inteira {
                Tentativa {
                    malha: None,
                    triangulos: triangulos_de[m],
                    desvio_mm: 0.0,
                    desvio_que_recusou: None,
                    parada: None,
                }
            } else {
                tentar(mm, alvo)
            };
            if !inteira && tentativa.triangulos > alvo {
                let motivo = motivo_de_nao_chegar(&tentativa, mm.limite_mm);
                esta_rodada_curta.push((m, motivo));
                fixas[m] = Some(tentativa);
            } else {
                rodada.push((m, tentativa));
            }
        }
        if esta_rodada_curta.is_empty() {
            for (m, tentativa) in rodada {
                resultado[m] = Some(tentativa);
            }
            break;
        }
        curtas.extend(esta_rodada_curta);
    }
    // As malhas fixas que não chegaram entram no resultado; as que chegaram vieram de `rodada`.
    for (m, t) in fixas.into_iter().enumerate() {
        if let Some(t) = t {
            resultado[m] = Some(t);
        }
    }

    // Monta a cena nova e confere o total, a caixa e o teto.
    let mut nova = cena.clone();
    let mut desvio_mm = 0.0_f64;
    for (m, t) in resultado.iter().enumerate() {
        let Some(t) = t else {
            continue;
        };
        let Some(malha) = t.malha.as_ref() else {
            continue;
        };
        let Some(mm) = em_mm[m].as_ref() else {
            continue;
        };
        desvio_mm = desvio_mm.max(t.desvio_mm);
        nova.malhas[m] = editor::simplificacao_bloco::malha_mundo_para_importador(
            malha,
            cena.malhas[m].nome.clone(),
            cena.malhas[m].extras.clone(),
            mm.escala,
            &mm.com_uv,
        );
    }
    let depois = triangulos_com_usos(&nova, &usos);
    if depois > opcoes.triangulos_maximos {
        let detalhes: Vec<String> = curtas
            .iter()
            .map(|(m, motivo)| {
                let nome = cena.malhas[*m]
                    .nome
                    .clone()
                    .unwrap_or_else(|| format!("malha {m}"));
                format!("\"{nome}\" ({motivo})")
            })
            .collect();
        return Err(Recusa {
            motivo: format!(
                "não chega ao teto de {} triângulos: ficou com {depois}; malhas que não reduzem mais: {}",
                opcoes.triangulos_maximos,
                if detalhes.is_empty() {
                    "nenhuma".to_owned()
                } else {
                    detalhes.join("; ")
                }
            ),
            depois,
        });
    }
    let caixa_depois = caixa_em_mm(&nova);
    let tolerancia = opcoes.tolerancia_caixa_mm;
    for (eixo, (a, b)) in caixa_antes.iter().zip(caixa_depois.iter()).enumerate() {
        if (a - b).abs() > tolerancia {
            return Err(Recusa {
                motivo: format!(
                    "a caixa mudou {:.2} mm no lado {eixo} (limite {tolerancia:.2} mm); a malha não foi reduzida",
                    (a - b).abs()
                ),
                depois: antes,
            });
        }
    }
    let reduziu = resultado.iter().flatten().any(|t| t.malha.is_some());
    *cena = nova;
    Ok(Reducao {
        antes,
        depois,
        desvio_mm,
        limite_mm,
        caixa_antes,
        caixa_depois,
        reduziu,
    })
}
