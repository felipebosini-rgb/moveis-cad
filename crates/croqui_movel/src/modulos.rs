//! Divide o móvel vazio que passa da chapa em módulos lado a lado. Sem tela: [`oferta_de_modulos`]
//! diz se a tela pode perguntar "Dividir em módulos?" e de quantos a quantos; [`dividir_movel`] cria
//! os módulos num passo só de desfazer. A conta da largura é a de `corrigir_movel` (`planejar`),
//! menos a conferência contra a chapa, que aqui é a razão da divisão.

use chapas::limites::{Dimensao, dividir_largura, largura_sem_aviso};
use chapas::{FonteIds, Pendencia};
use croqui::elevacao::{Canto, Face};
use modelo::{
    Chapa, Conteudo, Id, Material, Medida, Movel, Origem, Parede, Projeto, Registro, TipoMaterial,
};

use crate::corrigir::{
    Correcao, MudancaDoMovel, TOLERANCIA_MUDANCA, decimo, limites_da_caixa, planejar,
};
use crate::{LIMITE_MODULO_MM, medida_de_mm, recalcular_no_registro};

/// Mensagem quando a divisão não pode ser gravada sem perder nada.
const FALHA: &str = "Não foi possível dividir o móvel";

/// O que a tela pergunta quando a largura digitada passa da chapa.
#[derive(Clone, Debug, PartialEq)]
pub struct OfertaDeModulos {
    /// Largura total pedida, em mm.
    pub total: f64,
    /// "da chapa (2750 × 1850 mm)" ou "da chapa do fundo (...)": completa "3000 mm passa ...".
    pub limite: String,
    /// O maior módulo, em mm, só quando a chapa de `limite` não explica o mínimo (refilo ou fundo menor).
    pub cada_ate: Option<f64>,
    pub minimo: u32,
    pub maximo: u32,
    /// Com quantos módulos portas e prateleiras ficam no limite do padrão. Só quando é mais que `minimo`.
    pub sem_aviso: Option<u32>,
}

impl OfertaDeModulos {
    /// As larguras, em mm, da esquerda para a direita.
    pub fn larguras(&self, modulos: u32) -> Vec<f64> {
        dividir_larguras(self.total, modulos)
            .into_iter()
            .map(Medida::mm)
            .collect()
    }
}

/// Os módulos criados, da esquerda para a direita; um deles é o móvel que já existia.
#[derive(Clone, Debug)]
pub struct ModulosCriados {
    pub moveis: Vec<Id<Movel>>,
    pub pendencias: Vec<Pendencia>,
}

/// A oferta de dividir `movel` da `face` com a largura de `mudanca`. `Ok(None)` quer dizer que não
/// há oferta e a pessoa segue por `corrigir_movel`. Não grava nada. Nesta ordem:
/// 1. `Ok(None)` se: a largura não foi digitada; ela não é finita ou passa de `LIMITE_MODULO_MM`; o
///    móvel não existe ou não é vazio; o material da caixa não é chapa; a largura cabe na chapa; ou
///    é a que o móvel já tem.
/// 2. As conferências de `corrigir_movel` (canto, altura, profundidade, base, parede), sem a da
///    largura contra a chapa; recusam com as mesmas frases.
/// 3. Se a largura não mudou de fato, ou o móvel fica para fora da face (já passava do canto):
///    `Ok(None)`.
/// 4. Sem faixa de módulos (o total passa de 8 chapas): `Err` com a frase da largura e "Risque o
///    móvel em partes.".
/// 5. Quantos módulos ficam sem aviso, se for mais que o mínimo.
pub fn oferta_de_modulos(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
) -> Result<Option<OfertaDeModulos>, String> {
    Ok(oferta_e_correcao(projeto, face, movel, mudanca, canto)?.map(|(oferta, _)| oferta))
}

/// Divide `movel` da `face` em `modulos` módulos lado a lado, com as outras mudanças de `mudanca`. Uma
/// transação `Dividir {nome} em {n} módulos`; depois as chapas de cada módulo, da esquerda para a
/// direita, no mesmo registro. O móvel que existia fica no primeiro lugar (`Canto::Esquerdo`) ou no
/// último (`Canto::Direito`). Em `Err` o projeto fica como estava.
/// Nome e etiqueta postos numa peça gerada ficam no módulo que já existia; os avisos aceitos também.
pub fn dividir_movel(
    projeto: &mut Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
    modulos: u32,
    ids: &mut dyn FonteIds,
) -> Result<(ModulosCriados, Registro), String> {
    let Some((oferta, correcao)) = oferta_e_correcao(projeto, face, movel, mudanca, canto)? else {
        return Err("Esse móvel não se divide em módulos. Toque nele de novo.".into());
    };
    if !(oferta.minimo..=oferta.maximo).contains(&modulos) {
        return Err(format!(
            "Escolha de {} a {} módulos.",
            oferta.minimo, oferta.maximo
        ));
    }

    let original = projeto
        .obter(movel)
        .cloned()
        .ok_or_else(|| FALHA.to_string())?;
    let lateral = original
        .receita
        .as_ref()
        .and_then(|r| r.trechos.first())
        .map(|t| t.caixa.lateral_a_vista)
        .ok_or_else(|| FALHA.to_string())?;
    let nome = original.nome.clone();
    let n = modulos as usize;
    let do_existente = if matches!(canto, Canto::Direito) {
        n - 1
    } else {
        0
    };

    // Os lugares, da esquerda para a direita: o primeiro começa no lugar exato da correção (sem
    // arredondar, para o móvel que existe não sair do lugar), e cada um anda a soma exata das
    // larguras anteriores, em micrômetros.
    let mut lugares: Vec<(f64, f64)> = Vec::with_capacity(n);
    let mut andado = Medida::ZERO;
    for largura in dividir_larguras(oferta.total, modulos) {
        lugares.push((correcao.x0_nova + andado.mm(), largura.mm()));
        andado += largura;
    }
    // A parede de cada módulo, achada antes da transação (a transação pede o projeto inteiro).
    let paredes: Vec<Option<Id<Parede>>> = lugares
        .iter()
        .map(|(x0, l)| correcao.parede_para(projeto, *x0, *l))
        .collect();
    let nome_da_transacao = format!("Dividir {nome} em {modulos} módulos");

    let (criados, mut registro) = projeto
        .transacao(&nome_da_transacao, |tx| {
            let mut criados = Vec::with_capacity(n);
            for (i, ((x0, l), parede)) in lugares.iter().zip(&paredes).enumerate() {
                let lateral_do_i = lateral_do_modulo(lateral, i, n);
                if i == do_existente {
                    tx.alterar(movel, |mv: &mut Movel| {
                        correcao.aplicar(mv, *x0, *l, *parede);
                        com_lateral(mv, lateral_do_i);
                    })?;
                    criados.push(movel);
                } else {
                    let mut copia = original.clone();
                    correcao.aplicar(&mut copia, *x0, *l, *parede);
                    com_lateral(&mut copia, lateral_do_i);
                    copia.numero = 0;
                    copia.proximo_numero_peca = 1;
                    criados.push(tx.inserir_movel(copia));
                }
            }
            Ok(criados)
        })
        .map_err(|e| format!("{FALHA}: {e}"))?;

    let mut pendencias = Vec::new();
    for id in &criados {
        pendencias.extend(recalcular_no_registro(
            projeto,
            *id,
            &mut registro,
            ids,
            FALHA,
        )?);
    }
    Ok((
        ModulosCriados {
            moveis: criados,
            pendencias,
        },
        registro,
    ))
}

/// A oferta e a correção que a divisão aplica: as mesmas contas de `oferta_de_modulos`.
fn oferta_e_correcao(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
) -> Result<Option<(OfertaDeModulos, Correcao)>, String> {
    // 1. Largura digitada, finita e no limite do desenho; móvel vazio, de caixa de chapa, que passa
    // da chapa.
    let Some(largura) = mudanca
        .largura
        .filter(|v| v.is_finite() && v.abs() <= LIMITE_MODULO_MM)
    else {
        return Ok(None);
    };
    let total = decimo(largura);
    let Some(mv) = projeto.obter(movel) else {
        return Ok(None);
    };
    let Some((receita, trecho)) = mv
        .receita
        .as_ref()
        .and_then(|r| r.trechos.first().map(|t| (r, t)))
    else {
        return Ok(None);
    };
    if !e_vazio(projeto, movel, mv) {
        return Ok(None);
    }
    let Some(limites) = limites_da_caixa(projeto, receita, trecho) else {
        return Ok(None);
    };
    let total_m = medida_de_mm(total);
    let Some(limite) = limites.chapa_que_limita(total_m) else {
        return Ok(None);
    };
    // A largura digitada é a que o móvel já tem (a tolerância de `planejar`): não há o que dividir.
    if (total - trecho.caixa.largura.mm()).abs() < TOLERANCIA_MUDANCA {
        return Ok(None);
    }

    // 2. As conferências de `corrigir_movel`, menos a largura contra a chapa.
    let correcao = planejar(projeto, face, movel, mudanca, canto, true)?;

    // 3. A largura tem de mudar de fato, e o móvel não pode ficar para fora da face (mesmo que já
    // passasse do canto antes): aí não há divisão, quem segue é `corrigir_movel`.
    if !correcao.muda_largura() || correcao.passa_da_face() {
        return Ok(None);
    }

    // 4. De quantos a quantos módulos a divisão cabe na chapa.
    let Some(faixa) = limites.faixa_de_modulos(total_m) else {
        return match limites.conferir(Dimensao::Largura, total_m) {
            Err(frase) => Err(format!("{frase} Risque o móvel em partes.")),
            Ok(()) => Ok(None),
        };
    };

    // 5. Quantos módulos ficam sem o aviso de porta ou de prateleira.
    let sem_aviso = espessura_da_chapa(projeto, trecho.caixa.material_caixa)
        .and_then(|espessura| largura_sem_aviso(&receita.padrao.limites, espessura, Some(2), true))
        .and_then(|sem| faixa.sem_aviso(total_m, sem))
        .filter(|&n| n > faixa.minimo);

    let oferta = OfertaDeModulos {
        total,
        limite,
        cada_ate: limites.limite_a_explicar(total_m).map(Medida::mm),
        minimo: faixa.minimo,
        maximo: faixa.maximo,
        sem_aviso,
    };
    Ok(Some((oferta, correcao)))
}

/// Móvel vazio: nada que a pessoa pôs além do ponto de partida. Só ele se divide sem perder nada.
fn e_vazio(projeto: &Projeto, id: Id<Movel>, mv: &Movel) -> bool {
    let Some(trecho) = mv.receita.as_ref().and_then(|r| r.trechos.first()) else {
        return false;
    };
    // As chapas deste móvel, para ver se alguma ferragem à mão de outro móvel as prende.
    let deste: Vec<Id<Chapa>> = projeto.chapas_do_movel(id).map(|(c, _)| c).collect();
    crate::na_face::simples(mv)
        && trecho.frentes.is_empty()
        && matches!(&trecho.interior.conteudo, Conteudo::Livre(itens) if itens.is_empty())
        && mv.bancada.is_none()
        && projeto
            .chapas_do_movel(id)
            .all(|(_, c)| !matches!(c.origem, Origem::Manual))
        && projeto
            .ferragens_do_movel(id)
            .all(|(_, f)| !matches!(f.origem, Origem::Manual))
        && !projeto.ferragens().iter().any(|(_, f)| {
            matches!(f.origem, Origem::Manual) && f.chapas.iter().any(|c| deste.contains(c))
        })
}

/// A espessura da chapa `material`, se é chapa.
fn espessura_da_chapa(projeto: &Projeto, material: Id<Material>) -> Option<Medida> {
    match &projeto.obter(material)?.tipo {
        TipoMaterial::Chapa { espessura, .. } => Some(*espessura),
        _ => None,
    }
}

/// As larguras da divisão, em `Medida`, da esquerda para a direita (a mesma conta da faixa).
fn dividir_larguras(total_mm: f64, modulos: u32) -> Vec<Medida> {
    dividir_largura(medida_de_mm(total_mm), modulos)
}

/// A lateral a vista do módulo `i` de `n`: a esquerda do primeiro e a direita do último guardam o
/// valor que o móvel tinha; as da junção ficam `false`.
fn lateral_do_modulo(lateral: [bool; 2], i: usize, n: usize) -> [bool; 2] {
    [i == 0 && lateral[0], i + 1 == n && lateral[1]]
}

/// Põe a lateral a vista na caixa do móvel.
fn com_lateral(mv: &mut Movel, lateral: [bool; 2]) {
    if let Some(trecho) = mv.receita.as_mut().and_then(|r| r.trechos.first_mut()) {
        trecho.caixa.lateral_a_vista = lateral;
    }
}
