//! Corrige o móvel pela cota: a pessoa toca numa cota do móvel na parede e digita o número certo
//! (distância do canto, largura, altura, altura da base ao piso ou profundidade). Sem tela.
//!
//! Ordem das conferências: o que foi digitado (número, sinal, limite); a face refeita e o móvel
//! nela; o que o Windows deixa mudar aqui; os limites da caixa; se algo muda de fato; e o canto
//! (o móvel não pode passar mais do que já passava). Cada recusa deixa o projeto como estava.

use chapas::limites::LimitesDaCaixa;
use chapas::{FonteIds, Pendencia};
use croqui::elevacao::{Canto, Face};
use modelo::{Fundo, Id, Movel, Parede, Projeto, Registro};

use crate::avisos::mm;
use crate::na_face::{quadro, refazer, vistos};
use crate::{LIMITE_MODULO_MM, MSG_MUDOU, escolher_parede, medida_de_mm, recalcular_no_registro};

/// Mensagem quando algum número digitado não serve (vazio, infinito, NaN ou grande demais).
const MSG_DIGITE: &str = "Digite uma medida.";
/// Mensagem para a cota que o Windows é que muda (e para móvel sem receita de um trecho).
const MSG_WINDOWS: &str = "Mude as medidas deste móvel no Axiordos do Windows.";
/// Abaixo disso, a diferença entre o digitado e o atual não é mudança.
const TOLERANCIA_MUDANCA: f64 = 0.05;
/// O móvel pode passar do canto até 0,05 mm a mais que antes, sem recusa.
const FOLGA_CANTO: f64 = 0.05;

/// O que a pessoa digitou, em mm. `None`: esse campo não foi tocado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MudancaDoMovel {
    /// Do canto `canto` da face à borda do móvel desse lado.
    pub distancia: Option<f64>,
    pub largura: Option<f64>,
    /// Do pé ao topo.
    pub altura: Option<f64>,
    /// Do piso à base; só móvel suspenso.
    pub base: Option<f64>,
    pub profundidade: Option<f64>,
}

/// Corrige o móvel `movel` da `face` com o que foi digitado. `canto` diz de onde a distância é
/// medida e qual borda fica parada quando só a largura muda. Uma transação `Corrigir {nome}`; se a
/// receita mudou, as chapas são recalculadas no mesmo registro. Devolve as pendências do motor
/// (não recusam) e o registro para desfazer. Em `Err` o projeto fica como estava.
pub fn corrigir_movel(
    projeto: &mut Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
    ids: &mut dyn FonteIds,
) -> Result<(Vec<Pendencia>, Registro), String> {
    let campos = [
        mudanca.distancia,
        mudanca.largura,
        mudanca.altura,
        mudanca.base,
        mudanca.profundidade,
    ];
    // 1. Nada digitado.
    if campos.iter().all(Option::is_none) {
        return Err(MSG_DIGITE.into());
    }
    // 2. Número finito, sem passar do limite; distância e altura até o piso não negativas.
    if !campos
        .iter()
        .flatten()
        .all(|v| v.is_finite() && v.abs() <= LIMITE_MODULO_MM)
    {
        return Err(MSG_DIGITE.into());
    }
    if mudanca.distancia.is_some_and(|v| v < 0.0) {
        return Err("A distância não pode ser negativa.".into());
    }
    if mudanca.base.is_some_and(|v| v < 0.0) {
        return Err("A altura até o piso não pode ser negativa.".into());
    }
    let distancia = mudanca.distancia.map(decimo);
    let largura = mudanca.largura.map(decimo);
    let altura = mudanca.altura.map(decimo);
    let base = mudanca.base.map(decimo);
    let profundidade = mudanca.profundidade.map(decimo);

    // 3. A face refeita do projeto, e o móvel tem de estar nela.
    let face = refazer(projeto, face)?;
    let m = vistos(projeto, &face)?
        .into_iter()
        .map(|v| v.m)
        .find(|m| m.movel == movel)
        .ok_or_else(|| "Esse móvel não está nesta parede.".to_string())?;

    // 4. O que o Windows é que muda: distância e base pedem móvel de um trecho; medidas, também.
    let pede_lugar = distancia.is_some() || base.is_some();
    let pede_medida = largura.is_some() || altura.is_some() || profundidade.is_some();
    if (pede_lugar && !m.muda_de_lugar) || (pede_medida && !m.muda_de_medida) {
        return Err(MSG_WINDOWS.into());
    }
    // 5. Móvel no piso não tem altura da base para mudar.
    if base.is_some() && m.no_piso {
        return Err("Esse móvel fica no piso.".into());
    }

    // O trecho único da receita: é dele que vêm os pés e os materiais da caixa.
    let Some((receita, trecho)) = projeto
        .obter(movel)
        .and_then(|mv| mv.receita.as_ref())
        .and_then(|r| r.trechos.first().map(|t| (r, t)))
    else {
        return Err(MSG_WINDOWS.into());
    };
    let pes = trecho.caixa.base.altura_da_base();

    // 6. Limites da caixa, só dos campos digitados. Sem chapa (material que não é chapa), não confere.
    let fundo = if receita.padrao.fundo != Fundo::SemFundo {
        projeto.obter(trecho.caixa.material_fundo)
    } else {
        None
    };
    let limites = projeto
        .obter(trecho.caixa.material_caixa)
        .and_then(|caixa| LimitesDaCaixa::novo(caixa, fundo));
    if let Some(limites) = limites {
        limites.conferir_medidas(
            largura.map(medida_de_mm),
            altura.map(medida_de_mm),
            profundidade.map(medida_de_mm),
            pes,
        )?;
    }

    // 7. Só conta o que é diferente do atual (menos de 0,05 mm é igual). Para a distância do canto
    // direito, o atual é medido desse canto.
    let w = face.largura;
    let (x0, l) = (m.distancia, m.largura);
    let dist_atual = if matches!(canto, Canto::Direito) {
        w - x0 - l
    } else {
        x0
    };
    let muda = |novo: Option<f64>, atual: f64| {
        novo.is_some_and(|v| (v - atual).abs() >= TOLERANCIA_MUDANCA)
    };
    let mud_dist = muda(distancia, dist_atual);
    let mud_larg = muda(largura, l);
    let mud_alt = muda(altura, m.altura);
    let mud_base = muda(base, m.base);
    let mud_prof = muda(profundidade, m.profundidade);
    if !(mud_dist || mud_larg || mud_alt || mud_base || mud_prof) {
        return Err("Essa medida já é essa.".into());
    }

    // 8. Canto: só quando a distância ou a largura muda. Os valores novos, sem os que não mudam.
    let l_nova = if mud_larg { largura.unwrap_or(l) } else { l };
    let d_nova = if mud_dist {
        distancia.unwrap_or(dist_atual)
    } else {
        dist_atual
    };
    let direito = matches!(canto, Canto::Direito);
    let x0_nova = if direito { w - d_nova - l_nova } else { d_nova };
    if mud_dist || mud_larg {
        let antes = |x: f64, larg: f64| ((-x).max(0.0), (x + larg - w).max(0.0));
        let (pe_antes, pd_antes) = antes(x0, l);
        let (pe_novo, pd_novo) = antes(x0_nova, l_nova);
        let lados = [
            (Canto::Esquerdo, pe_antes, pe_novo),
            (Canto::Direito, pd_antes, pd_novo),
        ];
        let pior = lados
            .into_iter()
            .filter(|(_, antes, novo)| novo - antes > FOLGA_CANTO)
            .max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((lado, _, quanto)) = pior {
            let lado = match lado {
                Canto::Esquerdo => "esquerdo",
                Canto::Direito => "direito",
            };
            return Err(if mud_larg {
                let mut frase = format!(
                    "Com {} mm o móvel passa {} mm do canto {lado}.",
                    mm(l_nova),
                    mm(quanto)
                );
                let cabe = if direito { w - d_nova } else { w - x0_nova };
                if cabe > 0.0 {
                    frase.push_str(&format!(" Cabem até {} mm.", mm(cabe)));
                }
                frase
            } else {
                let mut frase = format!(
                    "A {} mm do canto o móvel passa {} mm do canto {lado}.",
                    mm(d_nova),
                    mm(quanto)
                );
                let maximo = w - l_nova;
                if maximo >= 0.0 {
                    frase.push_str(&format!(" A distância vai até {} mm.", mm(maximo)));
                }
                frase
            });
        }
    }

    // Posição, a partir da origem (canto da frente esquerdo) e dos eixos da face.
    let q = quadro(projeto, &face).ok_or_else(|| MSG_MUDOU.to_string())?;
    let dx = if mud_dist || mud_larg {
        x0_nova - x0
    } else {
        0.0
    };
    let dp = if mud_prof {
        profundidade.unwrap_or(m.profundidade) - m.profundidade
    } else {
        0.0
    };
    let dz = if mud_base {
        base.unwrap_or(m.base) - m.base
    } else {
        0.0
    };
    // A traseira fica parada quando a profundidade muda; a distância só mexe a origem ao longo da
    // parede; a altura da base sobe ou desce o móvel inteiro. Parcela zero não mexe.
    let deslocar = |t: [f64; 3]| -> [f64; 3] {
        let mut t = t;
        if dx != 0.0 {
            t[0] += q.r[0] * dx;
            t[1] += q.r[1] * dx;
        }
        if dp != 0.0 {
            t[0] += q.n[0] * dp;
            t[1] += q.n[1] * dp;
        }
        if dz != 0.0 {
            t[2] += dz;
        }
        t
    };

    // A parede: se o lugar ou a largura mudou, a de maior sobreposição, se for do ambiente do
    // móvel; senão fica a que era. A face de hoje só junta paredes do mesmo ambiente; a guarda
    // evita uma transação inválida se isso mudar.
    let ambiente_do_movel = projeto.obter(movel).map(|mv| mv.ambiente);
    let parede_nova: Option<Id<Parede>> = if mud_dist || mud_larg {
        escolher_parede(&face, x0_nova, x0_nova + l_nova)
            .map(|p| p.parede)
            .filter(|p| {
                projeto.obter(*p).map(|parede: &Parede| parede.ambiente) == ambiente_do_movel
            })
    } else {
        None
    };

    // As medidas da caixa, em `Medida`, só as que mudaram.
    let nova_largura = largura.filter(|_| mud_larg).map(medida_de_mm);
    let nova_altura = altura.filter(|_| mud_alt).map(|a| medida_de_mm(a) - pes);
    let nova_profundidade = profundidade.filter(|_| mud_prof).map(medida_de_mm);
    let mudou_receita = mud_larg || mud_alt || mud_prof;
    let nome = projeto
        .obter(movel)
        .map(|mv| mv.nome.clone())
        .unwrap_or_default();

    // 9. Uma transação; depois as chapas, no mesmo registro, se a receita mudou.
    let ((), mut registro) = projeto
        .transacao(&format!("Corrigir {nome}"), |tx| {
            tx.alterar(movel, |mv: &mut Movel| {
                mv.posicao.translacao = deslocar(mv.posicao.translacao);
                if let Some(p) = parede_nova {
                    mv.encostado_em = Some(p);
                }
                if let Some(r) = mv.receita.as_mut()
                    && let Some(t) = r.trechos.first_mut()
                {
                    if let Some(v) = nova_largura {
                        t.caixa.largura = v;
                    }
                    if let Some(v) = nova_altura {
                        t.caixa.altura = v;
                    }
                    if let Some(v) = nova_profundidade {
                        t.caixa.profundidade = v;
                    }
                }
            })?;
            Ok(())
        })
        .map_err(|e| format!("Não foi possível mudar o móvel: {e}"))?;

    let pendencias = if mudou_receita {
        recalcular_no_registro(
            projeto,
            movel,
            &mut registro,
            ids,
            "Não foi possível mudar o móvel",
        )?
    } else {
        Vec::new()
    };
    Ok((pendencias, registro))
}

/// Arredonda a 0,1 mm, como todo número digitado antes de qualquer conta.
fn decimo(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
