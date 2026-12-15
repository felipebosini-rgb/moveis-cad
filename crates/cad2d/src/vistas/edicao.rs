//! A vista frontal de **edição** do móvel: só a frontal do detalhe, com a tabela das peças que
//! ela desenha (o retângulo de cada chapa em mm, a profundidade e se é frente). É o que a tela
//! de edição do móvel usa para escolher uma chapa com o clique, sem GPU e sem janela.
//!
//! As fórmulas são as da frontal do detalhe ([`gerar_detalhe_do_movel`](super::gerar_detalhe_do_movel)):
//! `h = x - x0` e `v = z - z0`, com `(x0, z0)` o canto frontal inferior esquerdo da caixa do
//! móvel. A origem **não muda** ao ocultar as frentes (a caixa é sempre a do móvel inteiro),
//! para o desenho não pular quando se alterna a visibilidade delas.
//!
//! Vale tudo o que vale para as outras vistas: determinismo, `Id` estáveis (derivados do `Id`
//! da chapa) e nenhum pânico com número que não é finito. Esta vista **não** convive com o
//! detalhe no mesmo documento (usam o mesmo tipo de vista nos `Id`).

use modelo::{Chapa, Entidade2D, Id, IdQualquer, Movel, Projeto, Transformacao};

use super::construtor::{Construtor, camadas};
use super::ids::TipoDeVista;
use super::movel::{caixa_das_chapas_na, cantos_da_chapa_na};
use super::planta::vista_vazia;
use super::vertical::{e_frente, retangulo};
use super::{CodigoDeAviso, ParametrosVista, Vista};

/// Um tubo (o do cabideiro) como aparece na frontal: não é chapa, não se escolhe, só se desenha
/// por cima do vão. `min` e `max` estão em `(h, v)` do desenho, em mm, como os de
/// [`PecaNaFrontal`].
#[derive(Clone, Debug, PartialEq)]
pub struct TuboNaFrontal {
    pub min: (f64, f64),
    pub max: (f64, f64),
}

/// Uma chapa como aparece na frontal.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaNaFrontal {
    pub chapa: Id<Chapa>,
    /// O contorno dela no desenho.
    pub entidade: Id<Entidade2D>,
    /// Canto mínimo do retângulo em `(h, v)` do desenho, em mm.
    pub min: (f64, f64),
    /// Canto máximo do retângulo em `(h, v)` do desenho, em mm.
    pub max: (f64, f64),
    /// O `y` mínimo da chapa no sistema do móvel: **menor é mais à frente**.
    pub profundidade: f64,
    /// Porta, frente de gaveta ou frente fixa.
    pub frente: bool,
}

/// A frontal de edição: o desenho e a tabela das peças dele.
#[derive(Clone, Debug, PartialEq)]
pub struct FrontalDeEdicao {
    pub vista: Vista,
    /// Onde `(h, v) = (0, 0)` cai no sistema do móvel, em mm: `(x, z)` do canto frontal inferior
    /// esquerdo da caixa das chapas mostradas. Quem tem retângulos no sistema do móvel (os vãos
    /// do motor) os leva para o desenho com `h = x - origem.0` e `v = z - origem.1`. `(0, 0)`
    /// quando a vista é vazia.
    pub origem: (f64, f64),
    /// Da mais à frente para a de trás (por profundidade, depois por `Id`).
    pub pecas: Vec<PecaNaFrontal>,
    /// Os tubos de cabideiro dos vãos do trecho (vazio sem cabideiro); quem os monta põe aqui.
    pub tubos: Vec<TuboNaFrontal>,
}

impl FrontalDeEdicao {
    fn vazia(vista: Vista) -> Self {
        FrontalDeEdicao {
            vista,
            origem: (0.0, 0.0),
            pecas: Vec::new(),
            tubos: Vec::new(),
        }
    }
}

/// Gera a frontal de edição do móvel. Com `ocultar_frentes`, as portas, frentes de gaveta e
/// frentes fixas ficam fora do desenho **e** da tabela. Móvel que não existe ou sem chapa com
/// corpo dá a vista vazia com o aviso que o detalhe também dá.
pub fn gerar_frontal_de_edicao(
    projeto: &Projeto,
    movel: Id<Movel>,
    parametros: &ParametrosVista,
    ocultar_frentes: bool,
) -> FrontalDeEdicao {
    gerar(projeto, movel, parametros, ocultar_frentes, None)
}

/// Como [`gerar_frontal_de_edicao`], mas só com as chapas do trecho `trecho` (0 = "A"): o desenho
/// e a tabela têm só elas, e a origem `(h, v)` é o canto da caixa **do trecho**. A chapa sem
/// chave (manual) conta como do trecho A.
pub fn gerar_frontal_de_edicao_do_trecho(
    projeto: &Projeto,
    movel: Id<Movel>,
    parametros: &ParametrosVista,
    ocultar_frentes: bool,
    trecho: usize,
) -> FrontalDeEdicao {
    gerar(projeto, movel, parametros, ocultar_frentes, Some(trecho))
}

/// O trecho a que a chapa pertence (a manual é do A).
fn trecho_da_chapa(chapa: &Chapa) -> usize {
    chapa.chave().map_or(0, |k| usize::from(k.trecho))
}

fn gerar(
    projeto: &Projeto,
    movel: Id<Movel>,
    parametros: &ParametrosVista,
    ocultar_frentes: bool,
    trecho: Option<usize>,
) -> FrontalDeEdicao {
    let do_trecho = |c: &Chapa| trecho.is_none_or(|t| trecho_da_chapa(c) == t);
    // A elevação de um trecho é desenhada no sistema RETO dele (onde ficam os vãos): cada chapa
    // volta pela inversa da transformação do trecho. Sem trecho, ou trecho na identidade, a
    // posição é a da chapa.
    let transformacao = trecho.and_then(|t| {
        projeto
            .obter(movel)
            .and_then(|m| m.receita.as_ref())
            .map(|r| r.transformacao_do_trecho(t))
    });
    let posicao_de_vista = |c: &Chapa| match transformacao {
        Some(t) if t != Transformacao::identidade() => t.inversa().compor(&c.posicao),
        _ => c.posicao,
    };
    let mut c = Construtor::novo(parametros, TipoDeVista::Detalhe);
    if projeto.obter(movel).is_none() {
        c.aviso(
            CodigoDeAviso::ObjetoInexistente,
            Some(IdQualquer::de(movel)),
            "O móvel pedido não existe no projeto.",
        );
        return FrontalDeEdicao::vazia(vista_vazia(c));
    }
    let Some(caixa) = caixa_das_chapas_na(projeto, movel, do_trecho, posicao_de_vista) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(movel)),
            "Móvel sem chapas com corpo (ou com número que não é finito).",
        );
        return FrontalDeEdicao::vazia(vista_vazia(c));
    };
    let frontal = |x: f64, z: f64| (x - caixa.min[0], z - caixa.min[2]);
    let (a, b) = (
        frontal(caixa.min[0], caixa.min[2]),
        frontal(caixa.max[0], caixa.max[2]),
    );
    let id = c.id(movel.uuid(), "contorno.frontal", 0);
    c.polilinha(id, camadas::MOVEL, &retangulo(a.0, a.1, b.0, b.1), true);

    let mut pecas: Vec<PecaNaFrontal> = Vec::new();
    for (idc, ch) in projeto.chapas_do_movel(movel).filter(|(_, c)| do_trecho(c)) {
        let frente = e_frente(&ch.papel);
        if frente && ocultar_frentes {
            continue;
        }
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for q in cantos_da_chapa_na(ch, &posicao_de_vista(ch)) {
            for (i, v) in q.iter().enumerate() {
                mn[i] = mn[i].min(*v);
                mx[i] = mx[i].max(*v);
            }
        }
        if !mn.iter().chain(&mx).all(|v| v.is_finite()) {
            continue;
        }
        let (p0, p1) = (frontal(mn[0], mn[2]), frontal(mx[0], mx[2]));
        let entidade = c.id(idc.uuid(), "edicao.frontal", 0);
        c.polilinha(
            entidade,
            camadas::CHAPA,
            &retangulo(p0.0, p0.1, p1.0, p1.1),
            true,
        );
        pecas.push(PecaNaFrontal {
            chapa: idc,
            entidade,
            min: p0,
            max: p1,
            profundidade: mn[1],
            frente,
        });
    }
    pecas.sort_by(|x, y| {
        x.profundidade
            .total_cmp(&y.profundidade)
            .then_with(|| x.chapa.cmp(&y.chapa))
    });
    let vista = Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 1,
        cotas: 0,
        origens: Default::default(),
    };
    FrontalDeEdicao {
        vista,
        origem: (caixa.min[0], caixa.min[2]),
        pecas,
        tubos: Vec::new(),
    }
}
