//! Mover, copiar, girar, escalar, espelhar e os arranjos retangular e polar.
//!
//! Todos passam pela mesma máquina: a [`Similaridade`] aplicada às entidades dadas. **Mudar no
//! lugar** (mover, girar, escalar, espelhar apagando a origem) mantém o `Id`; **copiar** cria
//! entidades novas no fim da lista da original (as cotas copiadas ganham desenho próprio e perdem
//! a ligação, como no AutoCAD). As cotas ligadas às entidades que andam acompanham no mesmo passo
//! (`base::efetivar` com `seguir`), pela regra da etapa 3C.
//!
//! - Camada travada, desligada e congelada: a entidade não se altera (E16); a travada pode ser
//!   **copiada** (não muda a original); a desligada e a congelada não.
//! - Escala diferente de zero e positiva; o espelho exige dois pontos diferentes.
//! - O arranjo é feito de **cópias comuns**, não associativas (decisão 9 do rastreio).
//! - Limite de [`LIMITE_DE_COPIAS`] entidades criadas por comando.

use std::collections::{HashMap, HashSet};

use modelo::{Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, Ponto2D};

use crate::coordenadas::LIMITE_DE_VALOR_MM;
use crate::edicao::alcas::cota_com_alcas;
use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::geo::{finito, p};
use super::motivo::invalido;
use super::transformacao::{Similaridade, transformar_entidade};

/// O máximo de entidades que um comando de cópia ou arranjo cria.
pub const LIMITE_DE_COPIAS: u64 = 1_000_000;

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// Move as entidades de `de` até `para`.
pub fn mover(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    de: Ponto2D,
    para: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(finito(de) && finito(para)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let s = Similaridade::translacao(para.x - de.x, para.y - de.y);
    no_lugar(documento, ids, &s, ctx)
}

/// Copia as entidades: uma cópia para cada destino (copiar múltiplo), cada uma deslocada de `base`
/// até o destino. As originais ficam.
pub fn copiar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    base: Ponto2D,
    destinos: &[Ponto2D],
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !finito(base) || destinos.iter().any(|d| !finito(*d)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let ss: Vec<Similaridade> = destinos
        .iter()
        .map(|d| Similaridade::translacao(d.x - base.x, d.y - base.y))
        .collect();
    copiar_com(documento, ids, &ss, ctx)
}

/// Gira as entidades `graus` (anti-horário) em torno de `centro`; `com_copia` deixa as originais.
pub fn girar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    centro: Ponto2D,
    graus: f64,
    com_copia: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !finito(centro) || !graus.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let graus = graus.rem_euclid(360.0);
    let s = if graus == 0.0 {
        Similaridade::IDENTIDADE
    } else {
        Similaridade::rotacao(centro, graus)
    };
    aplicar(documento, ids, &[s], com_copia, ctx)
}

/// Gira pela **referência**: o ângulo de referência atual e o novo (graus); gira a diferença.
pub fn girar_por_referencia(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    centro: Ponto2D,
    angulo_referencia: f64,
    novo_angulo: f64,
    com_copia: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    girar(
        documento,
        ids,
        centro,
        novo_angulo - angulo_referencia,
        com_copia,
        ctx,
    )
}

/// Escala as entidades por `fator` (maior que zero) a partir de `base`.
pub fn escalar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    base: Ponto2D,
    fator: f64,
    com_copia: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !finito(base) || !fator.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if fator <= 0.0 {
        return recusa(invalido("O fator de escala tem de ser maior que zero."));
    }
    if let Some(m) = escala_passa_do_limite(documento, ids, base, fator) {
        return recusa(invalido(m));
    }
    let s = Similaridade::escalar(base, fator);
    aplicar(documento, ids, &[s], com_copia, ctx)
}

/// Escalas repetidas levavam as coordenadas a 1e300. Recusa a escala que levaria a caixa de
/// alguma das entidades além de [`LIMITE_DE_VALOR_MM`] (o mesmo teto dos números digitados).
/// Encolher nunca é recusado; o que estoura o `f64` segue recusado pelo caminho de sempre (número
/// não finito). `Some` é a mensagem da recusa.
fn escala_passa_do_limite(
    documento: &Documento2D,
    ids: &[Id<Entidade2D>],
    base: Ponto2D,
    fator: f64,
) -> Option<String> {
    let alvos: HashSet<Id<Entidade2D>> = ids.iter().copied().collect();
    let maior = documento
        .modelo
        .iter()
        .filter(|e| alvos.contains(&e.id))
        .filter_map(|e| super::geo::caixa_da_forma(&e.forma))
        .flat_map(|(a, b)| [a, b])
        .map(|q| {
            let (x, y) = (
                base.x + fator * (q.x - base.x),
                base.y + fator * (q.y - base.y),
            );
            x.abs().max(y.abs())
        })
        .fold(
            0.0_f64,
            |m, v| if v.is_nan() { f64::INFINITY } else { m.max(v) },
        );
    (maior.is_finite() && maior > LIMITE_DE_VALOR_MM).then(|| {
        format!(
            "A escala levaria objetos além do limite do desenho ({} mm): use um fator menor.",
            crate::comandos::numero_em_texto(LIMITE_DE_VALOR_MM)
        )
    })
}

/// Escala pela **referência**: o comprimento atual e o novo; o fator é `novo / referência`.
pub fn escalar_por_referencia(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    base: Ponto2D,
    comprimento_referencia: f64,
    novo_comprimento: f64,
    com_copia: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(comprimento_referencia.is_finite() && novo_comprimento.is_finite())
        || comprimento_referencia <= 0.0
        || novo_comprimento <= 0.0
    {
        return recusa(invalido(
            "A referência e o novo comprimento têm de ser números maiores que zero.",
        ));
    }
    escalar(
        documento,
        ids,
        base,
        novo_comprimento / comprimento_referencia,
        com_copia,
        ctx,
    )
}

/// Espelha pela reta de `p1` a `p2` (E14). `apagar_origem`: as originais viram as espelhadas (no
/// lugar, com o mesmo `Id`); senão as espelhadas são cópias. `texto_legivel` (o padrão, MIRRTEXT 0):
/// o texto não é refletido.
pub fn espelhar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    p1: Ponto2D,
    p2: Ponto2D,
    apagar_origem: bool,
    texto_legivel: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(finito(p1) && finito(p2)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if super::geo::mesmo_ponto(p1, p2) {
        return recusa(invalido(
            "Os dois pontos da linha de espelho são o mesmo: não há eixo.",
        ));
    }
    let s = Similaridade::espelho(p1, p2, texto_legivel);
    aplicar(documento, ids, &[s], !apagar_origem, ctx)
}

/// Arranjo **retangular**: `linhas` x `colunas` (a original conta), com os espaçamentos (com
/// sinal: positivo vai para cima e para a direita). Cópias comuns, não associativas.
pub fn arranjo_retangular(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    linhas: u32,
    colunas: u32,
    espacamento_linhas: f64,
    espacamento_colunas: f64,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if linhas == 0 || colunas == 0 {
        return recusa(invalido(
            "O arranjo precisa de pelo menos 1 linha e 1 coluna.",
        ));
    }
    if !(espacamento_linhas.is_finite() && espacamento_colunas.is_finite()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let total = u64::from(linhas) * u64::from(colunas) - 1;
    if total == 0 {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    if total.saturating_mul(ids.len() as u64) > LIMITE_DE_COPIAS {
        return recusa(MotivoDeComando::MuitasCopias {
            quantidade: total.saturating_mul(ids.len() as u64),
            limite: LIMITE_DE_COPIAS,
        });
    }
    let mut ss = Vec::with_capacity(total as usize);
    for i in 0..linhas {
        for j in 0..colunas {
            if i == 0 && j == 0 {
                continue;
            }
            ss.push(Similaridade::translacao(
                f64::from(j) * espacamento_colunas,
                f64::from(i) * espacamento_linhas,
            ));
        }
    }
    copiar_com(documento, ids, &ss, ctx)
}

/// Arranjo **polar**: `itens` (a original conta) em torno de `centro`, cobrindo `angulo_total`
/// graus (360 espalha igualmente e fecha o círculo; outro valor põe o último item no ângulo
/// total). `girar_itens` gira cada cópia junto; senão só o ponto de referência (o centro da caixa
/// da seleção) acompanha o círculo. Cópias comuns, não associativas.
pub fn arranjo_polar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    centro: Ponto2D,
    itens: u32,
    angulo_total: f64,
    girar_itens: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if itens == 0 {
        return recusa(invalido("O arranjo precisa de pelo menos 1 item."));
    }
    if !finito(centro) || !angulo_total.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if itens == 1 {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    let copias = u64::from(itens) - 1;
    if copias.saturating_mul(ids.len() as u64) > LIMITE_DE_COPIAS {
        return recusa(MotivoDeComando::MuitasCopias {
            quantidade: copias.saturating_mul(ids.len() as u64),
            limite: LIMITE_DE_COPIAS,
        });
    }
    let passo = if (angulo_total.abs() - 360.0).abs() < 1e-9 {
        angulo_total / f64::from(itens)
    } else {
        angulo_total / f64::from(itens - 1)
    };
    // O ponto de referência: o centro da caixa da seleção.
    let referencia = centro_da_selecao(documento, ids).unwrap_or(centro);
    let mut ss = Vec::with_capacity(copias as usize);
    for k in 1..itens {
        let g = passo * f64::from(k);
        if girar_itens {
            ss.push(Similaridade::rotacao(centro, g));
        } else {
            let r = Similaridade::rotacao(centro, g).ponto(referencia);
            ss.push(Similaridade::translacao(
                r.x - referencia.x,
                r.y - referencia.y,
            ));
        }
    }
    copiar_com(documento, ids, &ss, ctx)
}

fn centro_da_selecao(documento: &Documento2D, ids: &[Id<Entidade2D>]) -> Option<Ponto2D> {
    let indice = IndiceEntidades::novo(documento);
    let mut min = p(f64::INFINITY, f64::INFINITY);
    let mut max = p(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut algum = false;
    for &id in ids {
        let Some(e) = indice.entidade(documento, id) else {
            continue;
        };
        if let Some((a, b)) = super::geo::caixa_da_forma(&e.forma) {
            min = p(min.x.min(a.x), min.y.min(a.y));
            max = p(max.x.max(b.x), max.y.max(b.y));
            algum = true;
        }
    }
    algum.then(|| p((min.x + max.x) / 2.0, (min.y + max.y) / 2.0))
}

fn aplicar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ss: &[Similaridade],
    com_copia: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if ss.iter().any(|s| !s.valida()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if com_copia {
        copiar_com(documento, ids, ss, ctx)
    } else {
        no_lugar(documento, ids, &ss[0], ctx)
    }
}

/// Quantas entidades o comando deixou de fora, e por quê.
#[derive(Default)]
struct Ignoradas {
    fora_do_plano: usize,
    sem_transformacao: usize,
    cotas_de_outro_tipo: usize,
}

impl Ignoradas {
    fn avisar(&self, r: &mut ResultadoEdicao) {
        if self.fora_do_plano > 0 {
            r.avisar(format!(
                "{} entidade(s) fora do plano XY ficaram como estavam.",
                self.fora_do_plano
            ));
        }
        if self.sem_transformacao > 0 {
            r.avisar(format!(
                "{} entidade(s) que o comando não trata (janela, definição de atributo, entidade \
                 guardada) ficaram como estavam.",
                self.sem_transformacao
            ));
        }
        if self.cotas_de_outro_tipo > 0 {
            r.avisar(format!(
                "{} cota(s) de raio, diâmetro, angular ou ordenada não se transformam \
                 diretamente (o programa não as redesenha): ficaram como estavam.",
                self.cotas_de_outro_tipo
            ));
        }
    }
}

/// A cota transformada diretamente: as ligações a entidades que não vão junto (ou que um giro,
/// escala ou espelho deixaria com o ponto de osnap trocado: arco e círculo) são soltas.
fn ajustar_ligacoes(
    c: &mut Cota,
    junto: &HashSet<Id<Entidade2D>>,
    translacao: bool,
    arco_ou_circulo: &HashSet<Id<Entidade2D>>,
) {
    for l in &mut c.ligacoes {
        let Some(x) = l.entidade else { continue };
        if !junto.contains(&x) || (!translacao && arco_ou_circulo.contains(&x)) {
            *l = LigacaoCota::default();
        }
    }
}

fn no_lugar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    s: &Similaridade,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !s.valida() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if s.e_identidade() {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    if ids.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, ids, true);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let junto: HashSet<Id<Entidade2D>> = alvos.ids.iter().map(|(id, _)| *id).collect();
    let translacao = !s.reflete && s.escala == 1.0 && s.angulo == 0.0;
    let arcos: HashSet<Id<Entidade2D>> = alvos
        .ids
        .iter()
        .filter_map(|(id, _)| indice.entidade(documento, *id))
        .filter(|e| matches!(e.forma, Forma2D::Arco(_) | Forma2D::Circulo(_)))
        .map(|e| e.id)
        .collect();
    let mut plano = Plano::default();
    let mut ign = Ignoradas::default();
    for (id, _) in &alvos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        if !no_plano(e) {
            ign.fora_do_plano += 1;
            continue;
        }
        if matches!(&e.forma, Forma2D::Cota(c) if !cota_com_alcas(c.tipo)) {
            ign.cotas_de_outro_tipo += 1;
            continue;
        }
        let Some(mut novo) = transformar_entidade(e, s) else {
            ign.sem_transformacao += 1;
            continue;
        };
        if let Forma2D::Cota(c) = &mut novo.forma {
            ajustar_ligacoes(c, &junto, translacao, &arcos);
        }
        plano.trocar(e, novo);
    }
    drop(indice);
    if plano.vazio() {
        let mut r = recusa(MotivoDeComando::NadaTransformavel);
        ign.avisar(&mut r);
        return r;
    }
    let mut r = efetivar(documento, plano, ctx, true);
    if r.mudou {
        ign.avisar(&mut r);
        alvos.avisar(&mut r);
    }
    r
}

fn copiar_com(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ss: &[Similaridade],
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if ss.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    if ss.iter().any(|s| !s.valida()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if ids.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let total = (ids.len() as u64).saturating_mul(ss.len() as u64);
    if total > LIMITE_DE_COPIAS {
        return recusa(MotivoDeComando::MuitasCopias {
            quantidade: total,
            limite: LIMITE_DE_COPIAS,
        });
    }
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    // Copiar não muda a original: a camada travada serve.
    let alvos = resolver_alvos(documento, &indice, &regras, ids, false);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let junto: HashSet<Id<Entidade2D>> = alvos.ids.iter().map(|(id, _)| *id).collect();
    let mut plano = Plano::default();
    let mut ign = Ignoradas::default();
    for s in ss {
        let translacao = !s.reflete && s.escala == 1.0 && s.angulo == 0.0;
        // Os `Id` novos do conjunto, para a chamada que aponta para um texto copiado junto.
        let novos: HashMap<Id<Entidade2D>, Id<Entidade2D>> =
            junto.iter().map(|&id| (id, Id::novo())).collect();
        let _ = translacao;
        for (id, lista) in &alvos.ids {
            let Some(e) = indice.entidade(documento, *id) else {
                continue;
            };
            if !no_plano(e) {
                ign.fora_do_plano += 1;
                continue;
            }
            if matches!(&e.forma, Forma2D::Cota(c) if !cota_com_alcas(c.tipo)) {
                ign.cotas_de_outro_tipo += 1;
                continue;
            }
            let Some(mut copia) = transformar_entidade(e, s) else {
                ign.sem_transformacao += 1;
                continue;
            };
            copia.id = novos[id];
            match &mut copia.forma {
                Forma2D::Cota(c) => {
                    // A cópia de uma cota é uma cota nova: sem ligação, com desenho próprio.
                    c.ligacoes = [LigacaoCota::default(); 4];
                    c.nome_bloco.clear();
                    c.desatualizada = true;
                }
                Forma2D::Chamada(c) => {
                    c.anotacao = c.anotacao.and_then(|a| novos.get(&a).copied());
                }
                _ => {}
            }
            plano.acrescentar(*lista, copia);
        }
    }
    drop(indice);
    if plano.vazio() {
        let mut r = recusa(MotivoDeComando::NadaTransformavel);
        ign.avisar(&mut r);
        return r;
    }
    let mut r = efetivar(documento, plano, ctx, false);
    if r.mudou {
        ign.avisar(&mut r);
        alvos.avisar(&mut r);
    }
    r
}
