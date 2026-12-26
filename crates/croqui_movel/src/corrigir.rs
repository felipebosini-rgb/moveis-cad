//! Corrige o móvel pela cota: a pessoa toca numa cota do móvel na parede e digita o número certo
//! (distância do canto, largura, altura, altura da base ao piso ou profundidade). Sem tela.
//!
//! Ordem das conferências: o que foi digitado (número, sinal, limite); a face refeita e o móvel
//! nela; o que o Windows deixa mudar aqui; os limites da caixa; se algo muda de fato; e o canto
//! (o móvel não pode passar mais do que já passava). Cada recusa deixa o projeto como estava.

use chapas::limites::{Dimensao, LimitesDaCaixa};
use chapas::{FonteIds, Pendencia};
use croqui::elevacao::{Canto, Face};
use modelo::{Ambiente, Fundo, Id, Medida, Movel, Parede, Projeto, Receita, Registro, Trecho};

use crate::avisos::mm;
use crate::na_face::{MovelDaFace, Quadro, quadro, refazer, vistos};
use crate::{LIMITE_MODULO_MM, MSG_MUDOU, escolher_parede, medida_de_mm, recalcular_no_registro};

/// Mensagem quando algum número digitado não serve (vazio, infinito, NaN ou grande demais).
const MSG_DIGITE: &str = "Digite uma medida.";
/// Mensagem para a cota que o Windows é que muda (e para móvel sem receita de um trecho).
const MSG_WINDOWS: &str = "Mude as medidas deste móvel no Axiordos do Windows.";
/// Abaixo disso, a diferença entre o digitado e o atual não é mudança. `pub(crate)` para a divisão
/// comparar a largura digitada com a do móvel com a mesma tolerância, antes de `planejar`.
pub(crate) const TOLERANCIA_MUDANCA: f64 = 0.05;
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
    let correcao = planejar(projeto, face, movel, mudanca, canto, false)?;
    let (x0, l) = (correcao.x0_nova, correcao.l_nova);
    let parede = correcao.parede_para(projeto, x0, l);
    let nome = projeto
        .obter(movel)
        .map(|mv| mv.nome.clone())
        .unwrap_or_default();

    // 9. Uma transação; depois as chapas, no mesmo registro, se a receita mudou.
    let ((), mut registro) = projeto
        .transacao(&format!("Corrigir {nome}"), |tx| {
            tx.alterar(movel, |mv: &mut Movel| {
                correcao.aplicar(mv, x0, l, parede);
            })?;
            Ok(())
        })
        .map_err(|e| format!("Não foi possível mudar o móvel: {e}"))?;

    let pendencias = if correcao.muda_receita() {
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

/// O que as conferências decidiram, pronto para gravar. Sai de [`planejar`]; [`Correcao::aplicar`]
/// põe no móvel e [`Correcao::parede_para`] acha a parede nova.
pub(crate) struct Correcao {
    /// A face refeita do projeto (para achar a parede nova).
    face: Face,
    /// O móvel como a face o vê, antes da correção.
    m: MovelDaFace,
    /// A altura dos pés ou do rodapé da caixa.
    pes: Medida,
    /// O quadro da face: a reta `r` e a normal `n`, para deslocar o móvel.
    q: Quadro,
    mud_dist: bool,
    mud_larg: bool,
    mud_alt: bool,
    mud_base: bool,
    mud_prof: bool,
    /// Os valores digitados, já a 0,1 mm (`None`: o campo não foi tocado).
    altura: Option<f64>,
    base: Option<f64>,
    profundidade: Option<f64>,
    /// O lugar e a largura novos do móvel, em mm na face: a borda esquerda e a largura.
    pub(crate) x0_nova: f64,
    pub(crate) l_nova: f64,
    /// O ambiente do móvel: a parede nova tem de ser do mesmo.
    ambiente: Option<Id<Ambiente>>,
}

impl Correcao {
    /// Se a largura muda de fato (menos de 0,05 mm é igual).
    pub(crate) fn muda_largura(&self) -> bool {
        self.mud_larg
    }

    /// A distância do canto que o móvel tem hoje, em mm, exata e sem a conta da correção. A divisão ao
    /// lado a usa quando a distância não foi digitada: o móvel que fica não sai do lugar, nem um bit.
    pub(crate) fn distancia_atual(&self) -> f64 {
        self.m.distancia
    }

    /// Se a distância do canto muda de fato (menos de 0,05 mm é igual). Quando não muda, o que fica
    /// não sai do lugar, mesmo com a distância digitada.
    pub(crate) fn muda_distancia(&self) -> bool {
        self.mud_dist
    }

    /// Se a receita das chapas muda: largura, altura ou profundidade.
    pub(crate) fn muda_receita(&self) -> bool {
        self.mud_larg || self.mud_alt || self.mud_prof
    }

    /// Se o lugar e a largura novos põem o móvel para fora da face, de algum lado, além da
    /// `FOLGA_CANTO`. Vale também para o móvel que já passava do canto antes. Quem divide usa.
    pub(crate) fn passa_da_face(&self) -> bool {
        self.x0_nova < -FOLGA_CANTO || self.x0_nova + self.l_nova > self.face.largura + FOLGA_CANTO
    }

    /// A parede nova do móvel no lugar `x0` com a largura `l`: a de maior sobreposição, se for do
    /// ambiente do móvel. `None` se nem o lugar nem a largura mudam, ou se a parede não serve.
    pub(crate) fn parede_para(&self, projeto: &Projeto, x0: f64, l: f64) -> Option<Id<Parede>> {
        if !(self.mud_dist || self.mud_larg) {
            return None;
        }
        escolher_parede(&self.face, x0, x0 + l)
            .map(|p| p.parede)
            .filter(|p| projeto.obter(*p).map(|parede: &Parede| parede.ambiente) == self.ambiente)
    }

    /// Põe a correção em `mv`, que fica com a borda esquerda em `x0` (mm da face) e a largura `l`,
    /// e com a parede `parede` (se houver). Só o campo que mudou é gravado; parcela zero não mexe
    /// na posição. A traseira fica parada quando a profundidade muda; a distância só mexe a origem
    /// ao longo da parede; a altura da base sobe ou desce o móvel inteiro.
    pub(crate) fn aplicar(&self, mv: &mut Movel, x0: f64, l: f64, parede: Option<Id<Parede>>) {
        let dx = if self.mud_dist || self.mud_larg {
            x0 - self.m.distancia
        } else {
            0.0
        };
        let dp = if self.mud_prof {
            self.profundidade.unwrap_or(self.m.profundidade) - self.m.profundidade
        } else {
            0.0
        };
        let dz = if self.mud_base {
            self.base.unwrap_or(self.m.base) - self.m.base
        } else {
            0.0
        };
        let mut tr = mv.posicao.translacao;
        if dx != 0.0 {
            tr[0] += self.q.r[0] * dx;
            tr[1] += self.q.r[1] * dx;
        }
        if dp != 0.0 {
            tr[0] += self.q.n[0] * dp;
            tr[1] += self.q.n[1] * dp;
        }
        if dz != 0.0 {
            tr[2] += dz;
        }
        mv.posicao.translacao = tr;
        if let Some(p) = parede {
            mv.encostado_em = Some(p);
        }
        if let Some(r) = mv.receita.as_mut()
            && let Some(trecho) = r.trechos.first_mut()
        {
            if self.mud_larg {
                trecho.caixa.largura = medida_de_mm(l);
            }
            if let Some(a) = self.altura.filter(|_| self.mud_alt) {
                trecho.caixa.altura = medida_de_mm(a) - self.pes;
            }
            if let Some(p) = self.profundidade.filter(|_| self.mud_prof) {
                trecho.caixa.profundidade = medida_de_mm(p);
            }
        }
    }
}

/// Os limites da caixa do móvel, como `planejar` os confere: sem o fundo quando o móvel é
/// `Fundo::SemFundo`. `None` se o material da caixa não é chapa.
pub(crate) fn limites_da_caixa(
    projeto: &Projeto,
    receita: &Receita,
    trecho: &Trecho,
) -> Option<LimitesDaCaixa> {
    let fundo = if receita.padrao.fundo != Fundo::SemFundo {
        projeto.obter(trecho.caixa.material_fundo)
    } else {
        None
    };
    projeto
        .obter(trecho.caixa.material_caixa)
        .and_then(|caixa| LimitesDaCaixa::novo(caixa, fundo))
}

/// Passos 1 a 8 de `corrigir_movel`, sem gravar. `largura_livre`: a largura não é conferida com a
/// chapa (quem chama divide o móvel em módulos); o resto vale igual, com as mesmas frases.
pub(crate) fn planejar(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
    largura_livre: bool,
) -> Result<Correcao, String> {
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
    // Com `largura_livre`, a largura só confere o mínimo: a que passa da chapa é de quem divide.
    if let Some(limites) = limites_da_caixa(projeto, receita, trecho) {
        if largura_livre {
            if let Some(l) = largura.map(medida_de_mm)
                && l < limites.minima
            {
                limites.conferir(Dimensao::Largura, l)?;
            }
            limites.conferir_medidas(
                None,
                altura.map(medida_de_mm),
                profundidade.map(medida_de_mm),
                pes,
            )?;
        } else {
            limites.conferir_medidas(
                largura.map(medida_de_mm),
                altura.map(medida_de_mm),
                profundidade.map(medida_de_mm),
                pes,
            )?;
        }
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

    // Posição, a partir da origem (canto da frente esquerdo) e dos eixos da face. O deslocamento e
    // as medidas novas vão para `Correcao::aplicar`, que `corrigir_movel` e a divisão usam.
    let q = quadro(projeto, &face).ok_or_else(|| MSG_MUDOU.to_string())?;

    Ok(Correcao {
        face,
        m,
        pes,
        q,
        mud_dist,
        mud_larg,
        mud_alt,
        mud_base,
        mud_prof,
        altura,
        base,
        profundidade,
        x0_nova,
        l_nova,
        ambiente: projeto.obter(movel).map(|mv| mv.ambiente),
    })
}

/// Arredonda a 0,1 mm, como todo número digitado antes de qualquer conta.
pub(crate) fn decimo(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
