//! Cantos entre trechos (F2a): cada trecho sai do motor RETO, com a origem no canto
//! frontal-esquerdo do próprio trecho (X = 0, Y = 0, Z = 0; a frente em Y = 0, o corpo em
//! Y positivo, a altura em Z). Só no fim do cálculo a peça recebe a transformação do trecho,
//! que a leva ao lugar no móvel.
//!
//! **Quem é a origem.** O trecho que passa pelo canto é o "ancora": fica na origem, sem
//! transformação. Em L é o trecho que `passa` no único canto; em U é o do meio (o trecho 1),
//! que passa nos dois. Cada trecho que para é encostado na frente do ancora, com as costas na
//! parede do lado de `virada` (ver [`junta`]).
//!
//! A geometria está na especificação do F2a (`/mnt/project-files/editor-movel-f2a/`), com
//! exemplos numéricos de L e U que os testes conferem.
//!
//! **Régua de ajuste (F2b, motor 6).** Com `regua > 0` o trecho que para (S) ganha uma chapa
//! vertical, [`Papel::Regua`], na folga entre a frente do que passa e a ponta de S. Ela nasce no
//! sistema reto de S, como as outras peças, e segue a transformação de S. Ver
//! [`Construcao::regua`] e os exemplos da seção 2.1 da especificação do F2b.
//!
//! **Canto aberto (F2c, motor 7).** O trecho que para não tem lateral na ponta de canto: a
//! lateral sai e, no lugar, entra o reforço de canto ([`Construcao::reforco_de_canto`]). O vão
//! do canto de S recebe a prateleira de canto de P: [`prateleiras_de_canto`] roda depois de
//! construir todos os trechos e antes de juntar as peças, e mexe só nas prateleiras de P que
//! estão no vão do canto (no sistema de P, que é o do móvel). Só vale com P e S de mesma altura
//! de caixa e mesma altura de base ([`aberto_compativel`]); caso contrário a lateral fica e a
//! receita é adaptada (pendência). Ver a especificação do F2c-1, seções 3.1 a 3.5.
//!
//! **Coluna de canto (F2c, motor 8).** No canto aberto a régua vale como no cego: a folga
//! `regua` entre a frente de P e a ponta de S, com a mesma peça [`Papel::Regua`] (a coluna). Ela
//! ocupa a folga ao lado do reforço de canto; ver a especificação da coluna de canto,
//! seção 3.1.
//!
//! **Canto diagonal (onda 3, motor 12).** Módulo de canto com frente a 45°
//! ([`TipoDeCanto::Diagonal`](modelo::TipoDeCanto)), só em móvel em L com P e S de mesma altura
//! e base, tampo inteiro e vãos que cabem ([`diagonal_valido`]). A ponta de canto de S não tem
//! lateral nem reforço; a base e o tampo de S são trapézios (recorte do lado de fora da diagonal,
//! [`diagonal`](crate::motor::diagonal)); as prateleiras de P viram uma só, que entra no vão de S
//! e no triângulo; a porta é uma só, girada no plano da diagonal, com a montagem reta no quadro
//! da lateral das dobradiças e o giro final em [`Montagem::giros`](crate::motor::construcao).
//! O diagonal inválido não quebra: cai no aberto, com a pendência. A régua não vale nele.

use std::collections::BTreeMap;

use modelo::{
    Canto, Chave, Conteudo, FixacaoDeCanto, Frente, Id, Item, ItemFerragem, Lado, LadoPorta,
    Medida, OrigemUsinagem, Papel, Passa, Ponto2, Receita, RegraFuracao, Sentido, Sobreposicao,
    Tampo, TipoDeCanto, TipoFrente, Transformacao, Usinagem, Vao,
};

use crate::catalogo::Catalogo;
use crate::geometria::{Aabb, Direcao, Eixo, Orientacao, caixa_envolvente};
use crate::medidas::arredondar;
use crate::motor::conflitos::Ignorado;
use crate::motor::construcao::{Construcao, Fita, altura_da_base, espessura};
use crate::motor::diagonal;
use crate::motor::frentes::{CaixaFrente, LimitesFrente};
use crate::motor::intencao::{AlvoPuxador, Intencao, LadoDobradica};
use crate::motor::interior::VaoGeo;
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

/// Transformação de cada trecho da receita, na ordem dos trechos (ver
/// [`Receita::transformacao_do_trecho`]).
pub(crate) fn transformacoes(receita: &Receita) -> Vec<Transformacao> {
    (0..receita.trechos.len())
        .map(|i| receita.transformacao_do_trecho(i))
        .collect()
}

/// Aplica a transformação do trecho a uma transformação da peça (que está no sistema reto do
/// trecho). Trecho identidade não mexe na peça.
pub(crate) fn posicionar(do_trecho: &Transformacao, da_peca: &Transformacao) -> Transformacao {
    if *do_trecho == Transformacao::identidade() {
        *da_peca
    } else {
        do_trecho.compor(da_peca)
    }
}

/// Os dois trechos de um canto, `(passa, para)`: o canto `i` liga os trechos `i` e `i + 1`.
fn par_do_canto(canto: &Canto, i: usize) -> (usize, usize) {
    match canto.passa {
        Passa::Primeiro => (i, i + 1),
        Passa::Segundo => (i + 1, i),
    }
}

/// Índice do canto (em `cantos`) em que o trecho `indice` é o que **para** (S), se há um. Em L
/// é o único canto, quando o outro trecho é o que passa. Em U, o trecho do meio passa nos dois,
/// então o trecho A para no canto 0 e o C no canto 1.
pub(crate) fn indice_do_canto_que_para(receita: &Receita, indice: usize) -> Option<usize> {
    receita.cantos.iter().enumerate().find_map(|(i, c)| {
        let (_, para) = par_do_canto(c, i);
        (para == indice).then_some(i)
    })
}

/// O canto em que o trecho de posição `indice` é o que **para** (S), se há um.
pub(crate) fn canto_que_para(receita: &Receita, indice: usize) -> Option<&Canto> {
    indice_do_canto_que_para(receita, indice).and_then(|i| receita.cantos.get(i))
}

/// Se o canto aberto `indice_do_canto` vale (F2c, 3.1 e D1): os dois trechos (P e S) têm a mesma
/// altura de caixa (arredondada) e a mesma altura de base, e S não tem travessas no lugar do
/// tampo (a travessa de trás ficaria solta no canto; ver [`mesma_altura_e_base`]).
pub(crate) fn aberto_compativel(receita: &Receita, indice_do_canto: usize) -> bool {
    mesma_altura_e_base(receita, indice_do_canto) && !tem_travessas_de_s(receita, indice_do_canto)
}

/// Os dois trechos do canto aberto `indice_do_canto` têm a mesma altura de caixa e a mesma altura
/// de base (o primeiro critério de [`aberto_compativel`]).
fn mesma_altura_e_base(receita: &Receita, indice_do_canto: usize) -> bool {
    let Some(canto) = receita.cantos.get(indice_do_canto) else {
        return false;
    };
    let (passa, para) = par_do_canto(canto, indice_do_canto);
    let (Some(p), Some(s)) = (receita.trecho(passa), receita.trecho(para)) else {
        return false;
    };
    arredondar(p.caixa.altura) == arredondar(s.caixa.altura)
        && altura_da_base(&p.caixa.base) == altura_da_base(&s.caixa.base)
}

/// O trecho que para (S) do canto tem travessas no lugar do tampo. No canto aberto a travessa de
/// trás fica no canto sem apoio (a lateral saiu e o reforço não a alcança), então o canto vira
/// incompatível (F2c-1, D1).
fn tem_travessas_de_s(receita: &Receita, indice_do_canto: usize) -> bool {
    let Some(canto) = receita.cantos.get(indice_do_canto) else {
        return false;
    };
    let (_, para) = par_do_canto(canto, indice_do_canto);
    receita
        .trecho(para)
        .is_some_and(|s| matches!(s.caixa.tampo, Tampo::Travessas { .. }))
}

/// O canto aberto que o trecho `indice` para (S), se o canto é aberto: o índice do canto, a
/// `virada` e se ele vale (ver [`aberto_compativel`]). `None` no canto cego ou sem canto.
pub(crate) fn aberto_que_para(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    indice: usize,
) -> Option<(usize, Lado, bool)> {
    let i = indice_do_canto_que_para(receita, indice)?;
    let canto = receita.cantos.get(i)?;
    (tipo_efetivo(catalogo, receita, i) == TipoDeCanto::Aberto)
        .then(|| (i, canto.virada, aberto_compativel(receita, i)))
}

/// O tipo que o motor usa no canto `indice`: o diagonal só vale se [`diagonal_valido`]; senão ele
/// se comporta como aberto (com as regras e as pendências dele, e régua zero). Os outros tipos
/// valem como estão.
pub(crate) fn tipo_efetivo(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    indice: usize,
) -> TipoDeCanto {
    match receita.cantos.get(indice).map(|c| c.tipo) {
        Some(TipoDeCanto::Diagonal) if diagonal_valido(catalogo, receita, indice).is_ok() => {
            TipoDeCanto::Diagonal
        }
        Some(TipoDeCanto::Diagonal) => TipoDeCanto::Aberto,
        Some(tipo) => tipo,
        None => TipoDeCanto::Cego,
    }
}

/// Por que o canto `indice` não pode ser diagonal, ou `Ok` se pode (seção 2.1 da onda 3): móvel
/// em L, o canto aberto compatível, tampo inteiro nos dois trechos, o trecho que passa com um vão
/// só (prateleiras ou cabideiro), o que para com um vão vazio, as medidas da regra
/// (`modelo::recusa_do_diagonal`: t ≥ 150 mm e B ≥ 120 mm; o ângulo fica só na pendência) e o rodapé
/// dentro das plantas de P e de S (as pontas do rodapé, ver adiante). Fora disso o canto cai no
/// aberto com a pendência.
pub(crate) fn diagonal_valido(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    indice: usize,
) -> Result<(), String> {
    let Some(canto) = receita.cantos.get(indice) else {
        return Err("o canto não existe".into());
    };
    if receita.trechos.len() != 2 {
        return Err("o canto diagonal é só para móvel em L".into());
    }
    if !aberto_compativel(receita, indice) {
        return Err(motivo_do_aberto(receita, indice));
    }
    let (passa, para) = par_do_canto(canto, indice);
    let (Some(p), Some(s)) = (receita.trecho(passa), receita.trecho(para)) else {
        return Err("o canto não liga dois trechos do móvel".into());
    };
    if !matches!(p.caixa.tampo, Tampo::Inteiro) || !matches!(s.caixa.tampo, Tampo::Inteiro) {
        return Err("o canto diagonal pede tampo inteiro nos dois trechos".into());
    }
    let (a, b) = (modelo::nome_do_trecho(passa), modelo::nome_do_trecho(para));
    if !vao_so_com_prateleiras(&p.interior) {
        return Err(format!(
            "o canto diagonal pede o trecho {a} com um vão só, com prateleiras ou cabideiro"
        ));
    }
    if !vao_vazio(&s.interior) {
        return Err(format!(
            "o vão de {b} fica dentro do canto diagonal: deixe-o vazio, sem divisões"
        ));
    }
    // A mesma regra de medidas da inserção e da troca pelo painel (`modelo::recusa_do_diagonal`):
    // um arquivo antigo ou uma planilha não põe o canto diagonal fora dela (I2, motor defensivo).
    // O ângulo da frente (30° a 60°) é regra da inserção e do painel; o motor gera fora dele com
    // a pendência do ângulo (a porta e o rodapé seguem dentro dos planos). Só t e B pequenos
    // quebram a geometria.
    match modelo::recusa_do_diagonal(p.caixa.largura, s.caixa.profundidade, s.caixa.largura) {
        None | Some(modelo::RecusaDoDiagonal::Angulo { .. }) => {}
        Some(recusa) => return Err(motivo_da_recusa_do_diagonal(recusa, &a, &b)),
    }
    // O rodapé do trecho que passa, com a face de fora recuada `r` e a espessura da frente `efr`,
    // tem que caber nas plantas de P e de S (I2 do PR A). O rodapé é cortado em esquadro, então
    // as pontas são `r·|D|/t + efr·t/|D|` em P e `r·|D|/wS + efr·wS/|D|` em S, com
    // |D| = √(t² + wS²) (ver `rodape_do_canto_diagonal`). A diagonal da caixa (wP × wS) não é
    // esse critério: recusava diagonais que cabem. Com t e wS dentro da regra, só recusa com o
    // recuo grande.
    let recuo = match p.caixa.base {
        modelo::Base::Pes { recuo_rodape, .. } => Some(recuo_rodape),
        modelo::Base::Rodape { recuo, .. } => Some(recuo),
        modelo::Base::Chao | modelo::Base::Suspenso => None,
    };
    if let Some(recuo) = recuo {
        let efr = espessura(catalogo, "caixa.material_frente", p.caixa.material_frente)
            .map_err(|_| format!("a frente do trecho {a} não tem espessura de chapa"))?;
        let efr = arredondar(efr).mm();
        let t = (arredondar(p.caixa.largura) - arredondar(s.caixa.profundidade)).mm();
        let w_s = arredondar(s.caixa.largura).mm();
        let d_p = arredondar(p.caixa.profundidade).mm();
        let d_s = arredondar(s.caixa.profundidade).mm();
        let r = arredondar(recuo).mm();
        let comprimento_d = t.hypot(w_s);
        let ponta_em_p = r * comprimento_d / t + efr * t / comprimento_d;
        let ponta_em_s = r * comprimento_d / w_s + efr * w_s / comprimento_d;
        let cabe = t > 0.0 && w_s > 0.0 && ponta_em_p <= d_p && ponta_em_s <= d_s;
        if !cabe {
            return Err(format!(
                "o rodapé do trecho {a} no canto diagonal sairia para fora da planta de {a} ou de {b}"
            ));
        }
    }
    Ok(())
}

/// A frase da pendência do canto diagonal que não vale pela regra de medidas (ver
/// `modelo::recusa_do_diagonal`).
fn motivo_da_recusa_do_diagonal(recusa: modelo::RecusaDoDiagonal, a: &str, b: &str) -> String {
    use modelo::RecusaDoDiagonal as R;
    match recusa {
        R::NaoPassa { .. } => {
            format!("o trecho {a} precisa ser mais largo que a profundidade de {b}")
        }
        R::LarguraDeSPequena => format!(
            "o trecho {b} precisa ter pelo menos {} mm para o canto diagonal",
            modelo::LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA.mm().round() as i64
        ),
        R::TPequeno { t, .. } => format!(
            "o trecho {a} passa da profundidade de {b} em só {} mm; o canto diagonal pede pelo \
             menos {} mm",
            numero_com_virgula(t.mm()),
            numero_com_virgula(modelo::T_MINIMO_DO_DIAGONAL.mm())
        ),
        // A inserção e o `diagonal_valido` deixam o ângulo para a pendência, então este ramo só
        // sai se a regra mudar; a frase é a mesma do painel (com vírgula decimal).
        R::Angulo { graus } => format!(
            "a frente do canto diagonal ficaria a {}°; o canto diagonal pede entre {}° e {}°",
            numero_com_virgula(graus),
            modelo::ANGULO_MINIMO_DA_FRENTE_DIAGONAL.round() as i64,
            modelo::ANGULO_MAXIMO_DA_FRENTE_DIAGONAL.round() as i64
        ),
    }
}

/// Um número em milímetros ou graus, arredondado ao décimo, com vírgula decimal e sem casa zero
/// (149,9; 150), como `formatar_mm` do painel.
fn numero_com_virgula(valor: f64) -> String {
    let arredondado = (valor * 10.0).round() / 10.0;
    let texto = format!("{arredondado:.1}");
    texto.strip_suffix(".0").unwrap_or(&texto).replace('.', ",")
}

/// Um vão livre cujos itens são só prateleiras e cabideiro (o trecho que passa, no diagonal).
fn vao_so_com_prateleiras(vao: &Vao) -> bool {
    match &vao.conteudo {
        Conteudo::Livre(itens) => itens.iter().all(|it| {
            matches!(
                it,
                Item::PrateleiraFixa { .. }
                    | Item::PrateleirasRegulaveis { .. }
                    | Item::Cabideiro { .. }
            )
        }),
        Conteudo::Dividido { .. } => false,
    }
}

/// Um vão livre sem nada dentro (o trecho que para, no diagonal).
fn vao_vazio(vao: &Vao) -> bool {
    matches!(&vao.conteudo, Conteudo::Livre(itens) if itens.is_empty())
}

/// O motivo de o canto `indice` não ser aberto compatível: a altura ou a base diferentes, ou as
/// travessas do trecho que para (o mesmo texto da pendência do canto aberto fechado).
pub(crate) fn motivo_do_aberto(receita: &Receita, indice: usize) -> String {
    let para = receita
        .cantos
        .get(indice)
        .map_or(indice + 1, |c| par_do_canto(c, indice).1);
    let s = modelo::nome_do_trecho(para);
    if mesma_altura_e_base(receita, indice) {
        format!(
            "o trecho {s} tem travessas no lugar do tampo, e a travessa de trás ficaria solta no \
             canto"
        )
    } else {
        "os dois trechos precisam ter a mesma altura e a mesma base".to_string()
    }
}

/// A geometria do canto diagonal `indice` (seção 2.2), se ele vale. As pontas `pp` e `ps` estão
/// no sistema do móvel (o de P, que é o do trecho que passa); `pp_s` e `ps_s` são as mesmas
/// pontas no sistema reto de S.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Diagonal {
    pub(crate) virada: Lado,
    /// `t = wP − dS`: quanto a base e o tampo de S avançam para a frente.
    pub(crate) t: Medida,
    /// Largura de S (`wS`).
    pub(crate) w_s: Medida,
    pub(crate) pp: Ponto2,
    pub(crate) ps: Ponto2,
    pub(crate) pp_s: Ponto2,
    pub(crate) ps_s: Ponto2,
}

/// A geometria do canto diagonal `indice`, se ele vale (ver [`diagonal_valido`]).
pub(crate) fn geometria_do_diagonal(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    indice: usize,
) -> Option<Diagonal> {
    diagonal_valido(catalogo, receita, indice).ok()?;
    let canto = receita.cantos.get(indice)?;
    let (passa, para) = par_do_canto(canto, indice);
    let w_p = arredondar(receita.trecho(passa)?.caixa.largura);
    let d_s = arredondar(receita.trecho(para)?.caixa.profundidade);
    let w_s = arredondar(receita.trecho(para)?.caixa.largura);
    let t = w_p - d_s;
    let z = Medida::ZERO;
    let (pp, ps, pp_s, ps_s) = match canto.virada {
        Lado::Direita => (
            Ponto2::novo(z, z),
            Ponto2::novo(t, -w_s),
            Ponto2::novo(z, -t),
            Ponto2::novo(w_s, z),
        ),
        Lado::Esquerda => (
            Ponto2::novo(w_p, z),
            Ponto2::novo(d_s, -w_s),
            Ponto2::novo(w_s, -t),
            Ponto2::novo(z, z),
        ),
    };
    Some(Diagonal {
        virada: canto.virada,
        t,
        w_s,
        pp,
        ps,
        pp_s,
        ps_s,
    })
}

/// O canto diagonal válido em que o trecho `indice` é o que para (S), com a geometria dele.
pub(crate) fn diagonal_que_para(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    indice: usize,
) -> Option<Diagonal> {
    let i = indice_do_canto_que_para(receita, indice)?;
    (tipo_efetivo(catalogo, receita, i) == TipoDeCanto::Diagonal)
        .then(|| geometria_do_diagonal(catalogo, receita, i))
        .flatten()
}

/// O motivo por que o canto diagonal em que o trecho `indice` para saiu aberto, se saiu.
pub(crate) fn diagonal_invalido_que_para(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    indice: usize,
) -> Option<(usize, String)> {
    let i = indice_do_canto_que_para(receita, indice)?;
    let canto = receita.cantos.get(i)?;
    if canto.tipo != TipoDeCanto::Diagonal {
        return None;
    }
    diagonal_valido(catalogo, receita, i)
        .err()
        .map(|motivo| (i, motivo))
}

/// A lateral da ponta de canto do trecho que para: com `virada = Direita` é a de x = 0 (a
/// `LateralEsquerda`), com `Esquerda` a de x = largura (a `LateralDireita`).
pub(crate) fn lateral_da_ponta(virada: Lado) -> Papel {
    match virada {
        Lado::Direita => Papel::LateralEsquerda,
        Lado::Esquerda => Papel::LateralDireita,
    }
}

impl Construcao<'_> {
    /// A régua de ajuste (F2b): a chapa vertical que ocupa a folga `regua` entre a frente do que
    /// passa e a ponta do trecho que para (S). Só existe se o canto que S para tem régua maior
    /// que zero (a régua efetiva, nos dois tipos de canto: no aberto é a coluna de canto, ver
    /// [`Canto::regua_efetiva`]); com régua zero não sai peça nenhuma.
    ///
    /// No sistema reto de S (a frente em Y = 0, o corpo em Y positivo), a régua fica na ponta
    /// que encosta na folga: `x ∈ [w_S, w_S + R]` se `virada = Esquerda` (a ponta de X = w_S),
    /// `x ∈ [−R, 0]` se `virada = Direita` (a ponta de X = 0). Em profundidade ocupa a espessura
    /// do material de frente de S, `y ∈ [−e_fr, 0]`, e em altura a faixa Z da caixa de S
    /// (`zb` a `zb + a`, a mesma das laterais). A transformação de S a leva ao lugar: a
    /// verificação dos números é a da seção 2.1 da especificação do F2b.
    ///
    /// Chapa: comprimento = altura (veio na vertical, como a frente fixa), largura = `R`,
    /// espessura = `e_fr`. Material e fita são os da frente de S (regra das frentes, quatro
    /// bordas conforme a regra). Sem usinagem e sem ferragem.
    pub(crate) fn regua(&mut self) {
        let Some(canto) = canto_que_para(self.receita, usize::from(self.indice)) else {
            return;
        };
        let regua = arredondar(canto.regua_efetiva());
        if regua <= Medida::ZERO {
            return;
        }
        let m = self.m;
        let x = match canto.virada {
            Lado::Esquerda => (m.l, m.l + regua),
            Lado::Direita => (-regua, Medida::ZERO),
        };
        let cx = &self.trecho.caixa;
        let chave = Chave::no_trecho(self.indice, self.trecho.interior.no, Papel::Regua, 0);
        let fita = Fita::Regra(self.receita.padrao.fita.frentes, cx.material_fita_frente);
        let material = cx.material_frente;
        self.nova_peca(
            chave,
            material,
            (x, (-m.efr, Medida::ZERO), (m.zb, m.zb + m.a)),
            ori::FRENTE,
            fita,
            Eixo::Z,
        );
    }

    /// O reforço de canto (F2c, 3.2): a peça que entra no lugar da lateral da ponta de canto
    /// `lateral` (a faixa `x` dela), no canto aberto compatível. Sai só com
    /// `padrao.reforco_de_canto > 0`; a profundidade é a de [`Construcao::profundidade_do_reforco`].
    /// Devolve a chave se a peça saiu.
    pub(crate) fn reforco_de_canto(
        &mut self,
        lateral: Papel,
        x: (Medida, Medida),
    ) -> Option<Chave> {
        let largura = arredondar(self.receita.padrao.reforco_de_canto);
        if largura <= Medida::ZERO {
            return None;
        }
        let profundidade = self.profundidade_do_reforco();
        let chave = Chave::no_trecho(
            self.indice,
            self.trecho.interior.no,
            Papel::ReforcoDeCanto,
            0,
        );
        let orientacao = if lateral == Papel::LateralEsquerda {
            ori::LATERAL_ESQUERDA
        } else {
            ori::LATERAL_DIREITA
        };
        let material = self.trecho.caixa.material_caixa;
        let fita = Fita::Regra(
            self.receita.padrao.fita.caixa,
            self.trecho.caixa.material_fita_caixa,
        );
        let (z0, z1) = (self.m.zb, self.m.zb + self.m.a);
        let ok = self.nova_peca(
            chave.clone(),
            material,
            (x, (Medida::ZERO, profundidade), (z0, z1)),
            orientacao,
            fita,
            Eixo::Z,
        );
        ok.then_some(chave)
    }

    /// Canto aberto incompatível (F2c, 3.1 e D1): S fica com a lateral da ponta de canto e a
    /// receita é adaptada. A pendência leva a chave dessa lateral e as letras dos dois trechos do
    /// canto; o motivo é a altura ou a base diferentes, ou as travessas de S.
    pub(crate) fn canto_aberto_fechado(&mut self, canto: usize, virada: Lado) {
        let a = modelo::nome_do_trecho(canto);
        let b = modelo::nome_do_trecho(canto + 1);
        let s = modelo::nome_do_trecho(usize::from(self.indice));
        let chave = Chave::no_trecho(
            self.indice,
            self.trecho.interior.no,
            lateral_da_ponta(virada),
            0,
        );
        let motivo = motivo_do_aberto(self.receita, canto);
        self.pendencia(
            CodigoPendencia::ReceitaAdaptada,
            Some(chave),
            format!(
                "canto aberto entre {a} e {b}: {motivo}; o canto saiu fechado, com a lateral de {s}"
            ),
        );
    }

    /// A profundidade do reforço de canto (F2c-1, D3): `reforco_de_canto`, limitada à face do
    /// fundo de S (`yf`), para o reforço não atravessar o fundo.
    pub(crate) fn profundidade_do_reforco(&self) -> Medida {
        arredondar(self.receita.padrao.reforco_de_canto).min(self.m.yf)
    }
}

/// Um canto aberto compatível a ajustar: a `virada`, P (o trecho que passa) e S (o que para).
#[derive(Clone, Copy)]
struct CantoAberto {
    virada: Lado,
    passa: usize,
    para: usize,
}

/// O passo da prateleira de canto (F2c, 3.3): para cada canto aberto compatível, muda só as
/// prateleiras do trecho que passa (P) que estão no vão do canto, e o vão do canto de S (o que
/// para) tem que estar vazio. Roda depois de construir todos os trechos (`construcoes[i]` é o
/// trecho `i`) e antes de juntar as peças.
pub(crate) fn prateleiras_de_canto(
    catalogo: &dyn Catalogo,
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
) {
    // Chave de cada prateleira já transformada, com o trecho S (o que para) do canto que a
    // recebeu. Um vão de P que serve aos dois cantos (um trecho sem divisão) não é transformado
    // duas vezes: o segundo canto acusa a pendência, em vez de ignorar a prateleira em silêncio.
    let mut feitas = BTreeMap::new();
    for (i, canto) in receita.cantos.iter().enumerate() {
        let (passa, para) = par_do_canto(canto, i);
        let canto = CantoAberto {
            virada: canto.virada,
            passa,
            para,
        };
        match tipo_efetivo(catalogo, receita, i) {
            TipoDeCanto::Aberto if aberto_compativel(receita, i) => {
                prateleira_de_canto(construcoes, receita, canto, None, &mut feitas);
            }
            TipoDeCanto::Diagonal => {
                prateleiras_de_canto_diagonal(
                    catalogo,
                    construcoes,
                    receita,
                    i,
                    canto,
                    &mut feitas,
                );
            }
            _ => {}
        }
    }
}

/// A prateleira de canto no canto diagonal válido `i` (onda 3, 2.5): as prateleiras de P no vão
/// do canto viram uma só, que entra no vão de S e no triângulo (ver
/// [`prateleira_diagonal_em`]). Mesmo laço do aberto, com a montagem da diagonal.
fn prateleiras_de_canto_diagonal(
    catalogo: &dyn Catalogo,
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    i: usize,
    canto: CantoAberto,
    feitas: &mut BTreeMap<Chave, usize>,
) {
    let Some(d) = geometria_do_diagonal(catalogo, receita, i) else {
        return;
    };
    prateleira_de_canto(construcoes, receita, canto, Some(&d), feitas);
}

/// Os passos do canto (3.3, a e b) e a transformação de cada prateleira de P no vão do canto.
fn prateleira_de_canto(
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    canto: CantoAberto,
    diagonal: Option<&Diagonal>,
    feitas: &mut BTreeMap<Chave, usize>,
) {
    let nome_p = modelo::nome_do_trecho(canto.passa);
    let nome_s = modelo::nome_do_trecho(canto.para);
    // a) O vão do canto de S.
    let g_s = match vao_do_canto_de_s(&construcoes[canto.para], canto.virada, (&nome_p, &nome_s)) {
        Ok(Some(g)) => g,
        Ok(None) => return,
        Err(msg) => {
            construcoes[canto.passa].pendencia(CodigoPendencia::ReceitaAdaptada, None, msg);
            return;
        }
    };
    // b) As prateleiras de P nesse vão (as que estão na faixa Z de S).
    let mut vaos_de_p = Vec::new();
    vaos_do_canto_de_p(
        &receita.trechos[canto.passa].interior,
        canto.virada,
        &mut vaos_de_p,
    );
    let i_p = construcoes[canto.passa].indice;
    let mut chaves = Vec::new();
    for vao in vaos_de_p {
        let Conteudo::Livre(itens) = &vao.conteudo else {
            continue;
        };
        for item in itens {
            match item {
                Item::PrateleiraFixa { no, .. } => {
                    chaves.push(Chave::no_trecho(i_p, *no, Papel::PrateleiraFixa, 0));
                }
                Item::PrateleirasRegulaveis { no, quantidade, .. } => {
                    chaves.extend((0..*quantidade).map(|i| {
                        Chave::no_trecho(i_p, *no, Papel::PrateleiraRegulavel, u16::from(i))
                    }));
                }
                Item::Gaveteiro { .. } | Item::FerragemDeCanto { .. } | Item::Cabideiro { .. } => {}
            }
        }
    }
    for chave in chaves {
        let caixa = match construcoes[canto.passa]
            .pecas
            .get(&chave)
            .map(|peca| caixa_envolvente(&peca.chapa))
        {
            Some(Ok(caixa)) => caixa,
            Some(Err(erro)) => {
                construcoes[canto.passa].pendencia(
                    CodigoPendencia::RegraNaoServe,
                    Some(chave.clone()),
                    erro.to_string(),
                );
                continue;
            }
            // A prateleira não saiu (item em conflito ou não gerado): nada a fazer.
            None => continue,
        };
        let (z0, z1) = caixa.faixa(Eixo::Z);
        if z0 < g_s.z.0 || z1 > g_s.z.1 {
            continue;
        }
        // Já é a prateleira de canto de outro canto (o trecho P sem divisão serve aos dois): ela
        // não pode ficar nos dois cantos, e o aviso diz qual canto ficou com ela.
        if let Some(&ja_com) = feitas.get(&chave) {
            let (p, a) = (
                modelo::nome_do_trecho(canto.passa),
                modelo::nome_do_trecho(ja_com),
            );
            construcoes[canto.passa].pendencia(
                CodigoPendencia::ReceitaAdaptada,
                Some(chave.clone()),
                format!(
                    "a prateleira de {p} fica nos dois cantos abertos; só o canto com {a} recebeu \
                     a prateleira de canto: divida o vão de {p} para ter uma parte em cada canto"
                ),
            );
            continue;
        }
        prateleira_de_canto_em(
            construcoes,
            receita,
            canto,
            &g_s,
            (chave, caixa),
            diagonal,
            feitas,
        );
    }
}

/// Transforma uma prateleira de P (a `caixa` dela, no sistema de P) na prateleira de canto, com
/// a aba que entra no vão do canto de S (3.3, c). Sem aba que caiba, a prateleira fica como
/// está e a pendência diz que ela não cabe.
fn prateleira_de_canto_em(
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    canto: CantoAberto,
    g_s: &VaoGeo,
    alvo: (Chave, Aabb),
    diagonal: Option<&Diagonal>,
    feitas: &mut BTreeMap<Chave, usize>,
) {
    if let Some(d) = diagonal {
        prateleira_diagonal_em(construcoes, receita, canto, d, g_s, alvo, feitas);
        return;
    }
    let (chave, caixa) = alvo;
    let pd = &receita.padrao;
    let f = arredondar(pd.prateleira.lateral);
    let l_r = arredondar(pd.reforco_de_canto);
    let (x0, x1) = caixa.faixa(Eixo::X);
    let (y0, y1) = caixa.faixa(Eixo::Y);
    let (z0, z1) = caixa.faixa(Eixo::Z);
    let w_s = construcoes[canto.para].m.l;
    // A aba em S, no sistema de S: em profundidade, atrás do reforço até a face do fundo de S;
    // no comprimento, da ponta de canto até o fim do vão do canto menos a folga.
    let y_s = (g_s.y.0.max(l_r) + f, g_s.y.1);
    let x_s = match canto.virada {
        Lado::Direita => (Medida::ZERO, g_s.x.1 - f),
        Lado::Esquerda => (g_s.x.0 + f, w_s),
    };
    if x_s.1 <= x_s.0 || y_s.1 <= y_s.0 {
        nao_cabe(construcoes, canto, &chave);
        return;
    }
    // Os quatro cantos da aba, levados ao móvel pela transformação de S: a caixa alinhada dela.
    let t_s = receita.transformacao_do_trecho(canto.para);
    let cantos = [
        (x_s.0, y_s.0),
        (x_s.1, y_s.0),
        (x_s.1, y_s.1),
        (x_s.0, y_s.1),
    ];
    let Some(no_movel) = cantos
        .into_iter()
        .map(|(x, y)| ponto_no_movel(&t_s, x, y))
        .collect::<Option<Vec<_>>>()
    else {
        construcoes[canto.passa].pendencia(
            CodigoPendencia::RegraNaoServe,
            Some(chave.clone()),
            "a transformação do trecho não leva a aba ao móvel".into(),
        );
        return;
    };
    let ax0 = no_movel.iter().map(|p| p.0).min().unwrap_or(Medida::ZERO);
    let ax1 = no_movel.iter().map(|p| p.0).max().unwrap_or(Medida::ZERO);
    let ay0 = no_movel.iter().map(|p| p.1).min().unwrap_or(Medida::ZERO);
    // Aba final: X de max(ax0, x0) a min(ax1, x1) e Y de ay0 até a frente da prateleira (y0).
    let aba_x = (ax0.max(x0), ax1.min(x1));
    if aba_x.1 <= aba_x.0 || ay0 >= y0 {
        nao_cabe(construcoes, canto, &chave);
        return;
    }
    // A prateleira nova: a caixa de P com a aba (X de x0 a x1, Y de ay0 a y1). As sobras dela que
    // não são prateleira nem aba viram recorte, no sistema local da peça deitada (x = X − x0,
    // y = Y − ay0; a face principal é a de cima, com os eixos x e y do móvel).
    let frente_p = y0 - ay0;
    let mut contornos = Vec::new();
    if aba_x.0 > x0 {
        contornos.push(retangulo(Medida::ZERO, aba_x.0 - x0, frente_p));
    }
    if aba_x.1 < x1 {
        contornos.push(retangulo(aba_x.1 - x0, x1 - x0, frente_p));
    }
    let trecho_p = construcoes[canto.passa].trecho;
    let material = trecho_p.caixa.material_caixa;
    let fita = Fita::Regra(pd.fita.caixa, trecho_p.caixa.material_fita_caixa);
    let saiu = construcoes[canto.passa].nova_peca(
        chave.clone(),
        material,
        ((x0, x1), (ay0, y1), (z0, z1)),
        ori::DEITADA,
        fita,
        Eixo::X,
    );
    if saiu && let Some(peca) = construcoes[canto.passa].pecas.get_mut(&chave) {
        peca.chapa
            .usinagens
            .extend(contornos.into_iter().map(|contorno| Usinagem::Recorte {
                contorno,
                origem: OrigemUsinagem::Receita,
                fita: None,
            }));
    }
    feitas.insert(chave, canto.para);
}

/// A prateleira de P no canto diagonal (onda 3, 2.5): a caixa da prateleira de P com a aba que
/// entra no vão de S, como no aberto, mas sem o reforço (a aba começa na frente do vão de S). Os
/// recortes são o retângulo do lado de fora da aba (como no aberto) e a parte da prateleira do lado
/// de fora da diagonal D deslocada para dentro `y0` (a frente da prateleira). Não há o retângulo do
/// lado de dentro: ali é o triângulo, que agora é prateleira. Se a parte que fica não sobra, não
/// cabe.
fn prateleira_diagonal_em(
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    canto: CantoAberto,
    d: &Diagonal,
    g_s: &VaoGeo,
    alvo: (Chave, Aabb),
    feitas: &mut BTreeMap<Chave, usize>,
) {
    let (chave, caixa) = alvo;
    let pd = &receita.padrao;
    let f = arredondar(pd.prateleira.lateral);
    let (x0, x1) = caixa.faixa(Eixo::X);
    let (y0, y1) = caixa.faixa(Eixo::Y);
    let (z0, z1) = caixa.faixa(Eixo::Z);
    let w_s = construcoes[canto.para].m.l;
    // A aba em S, no sistema de S: sem reforço, da frente do vão (`g_s.y.0 + f`) ao fundo, e no
    // comprimento da ponta de canto até o fim do vão menos a folga.
    let y_s = (g_s.y.0 + f, g_s.y.1);
    let x_s = match canto.virada {
        Lado::Direita => (Medida::ZERO, g_s.x.1 - f),
        Lado::Esquerda => (g_s.x.0 + f, w_s),
    };
    if x_s.1 <= x_s.0 || y_s.1 <= y_s.0 {
        nao_cabe(construcoes, canto, &chave);
        return;
    }
    let t_s = receita.transformacao_do_trecho(canto.para);
    let cantos = [
        (x_s.0, y_s.0),
        (x_s.1, y_s.0),
        (x_s.1, y_s.1),
        (x_s.0, y_s.1),
    ];
    let Some(no_movel) = cantos
        .into_iter()
        .map(|(x, y)| ponto_no_movel(&t_s, x, y))
        .collect::<Option<Vec<_>>>()
    else {
        construcoes[canto.passa].pendencia(
            CodigoPendencia::RegraNaoServe,
            Some(chave.clone()),
            "a transformação do trecho não leva a aba ao móvel".into(),
        );
        return;
    };
    let ax0 = no_movel.iter().map(|p| p.0).min().unwrap_or(Medida::ZERO);
    let ax1 = no_movel.iter().map(|p| p.0).max().unwrap_or(Medida::ZERO);
    let ay0 = no_movel.iter().map(|p| p.1).min().unwrap_or(Medida::ZERO);
    let aba_x = (ax0.max(x0), ax1.min(x1));
    if aba_x.1 <= aba_x.0 || ay0 >= y0 {
        nao_cabe(construcoes, canto, &chave);
        return;
    }
    // D' = D deslocada para dentro `y0` (a frente da prateleira), na perpendicular: a frente fica
    // a `y0` da face de dentro da porta. A normal para dentro é `sinal·(−u_y, u_x)`, com u o
    // versor de pp para ps (`+1` em `Direita`, `−1` em `Esquerda`). O lado de dentro é o que contém
    // o fundo da prateleira (o meio da frente de trás): o de fora, do outro lado, é o triângulo
    // que sai.
    let comprimento_d = (d.ps.x.mm() - d.pp.x.mm()).hypot(d.ps.y.mm() - d.pp.y.mm());
    let (ux, uy) = (
        (d.ps.x.mm() - d.pp.x.mm()) / comprimento_d,
        (d.ps.y.mm() - d.pp.y.mm()) / comprimento_d,
    );
    let sinal = match canto.virada {
        Lado::Direita => 1.0,
        Lado::Esquerda => -1.0,
    };
    let (nx, ny) = (sinal * -uy, sinal * ux);
    let deslocada = |p: Ponto2| {
        Ponto2::novo(
            Medida::de_mm(p.x.mm() + y0.mm() * nx).unwrap_or(p.x),
            Medida::de_mm(p.y.mm() + y0.mm() * ny).unwrap_or(p.y),
        )
    };
    let dp = deslocada(d.pp);
    let ds = deslocada(d.ps);
    let fundo = (((x0.mm() + x1.mm()) / 2.0), y1.mm());
    let dentro = if diagonal::valor_da_reta(dp, ds, fundo) >= 0.0 {
        diagonal::Semiplano::Esquerdo
    } else {
        diagonal::Semiplano::Direito
    };
    let fora = match dentro {
        diagonal::Semiplano::Esquerdo => diagonal::Semiplano::Direito,
        diagonal::Semiplano::Direito => diagonal::Semiplano::Esquerdo,
    };
    let caixa_da_peca = [x0, x1, ay0, y1];
    // O que fica da prateleira: se a diagonal come a peça inteira, não cabe.
    if diagonal::recorte_alem_da_linha(caixa_da_peca, dp, ds, dentro).is_none() {
        nao_cabe(construcoes, canto, &chave);
        return;
    }
    // (a) O retângulo do lado oposto ao triângulo, fora de `aba_x`: `Direita` é o da direita
    // (`[aba_x.1, x1]`), `Esquerda` o da esquerda (`[x0, aba_x.0]`). Não recorta por D': esse
    // retângulo fica inteiro do lado de dentro. O triângulo está do lado da aba.
    let rect_a = match canto.virada {
        Lado::Direita if aba_x.1 < x1 => Some([aba_x.1, x1, ay0, y0]),
        Lado::Esquerda if aba_x.0 > x0 => Some([x0, aba_x.0, ay0, y0]),
        _ => None,
    };
    let contorno_a = rect_a.map(|[xa, xb, ya, yb]| {
        vec![
            Ponto2::novo(xa, ya),
            Ponto2::novo(xb, ya),
            Ponto2::novo(xb, yb),
            Ponto2::novo(xa, yb),
        ]
    });
    // (b) A parte da peça do lado de fora de D'.
    let contorno_b = diagonal::recorte_alem_da_linha(caixa_da_peca, dp, ds, fora);
    let trecho_p = construcoes[canto.passa].trecho;
    let material = trecho_p.caixa.material_caixa;
    let fita = Fita::Regra(pd.fita.caixa, trecho_p.caixa.material_fita_caixa);
    let saiu = construcoes[canto.passa].nova_peca(
        chave.clone(),
        material,
        ((x0, x1), (ay0, y1), (z0, z1)),
        ori::DEITADA,
        fita,
        Eixo::X,
    );
    if !saiu {
        return;
    }
    let Some(peca) = construcoes[canto.passa].pecas.get_mut(&chave) else {
        return;
    };
    let fita_c1 = peca.chapa.fitas.c1;
    // Os contornos saem em coordenadas locais da peça deitada: x = X − x0, y = Y − ay0.
    let local = |contorno: Vec<Ponto2>| -> Vec<Ponto2> {
        contorno
            .into_iter()
            .map(|q| Ponto2::novo(q.x - x0, q.y - ay0))
            .collect()
    };
    if let Some(c) = contorno_a {
        peca.chapa.usinagens.push(Usinagem::Recorte {
            contorno: local(c),
            origem: OrigemUsinagem::Receita,
            fita: None,
        });
    }
    if let Some(c) = contorno_b {
        peca.chapa.usinagens.push(Usinagem::Recorte {
            contorno: local(c),
            origem: OrigemUsinagem::Receita,
            fita: fita_c1,
        });
    }
    feitas.insert(chave, canto.para);
}

/// A pendência de prateleira de canto que não cabe no vão de S.
fn nao_cabe(construcoes: &mut [Construcao<'_>], canto: CantoAberto, chave: &Chave) {
    let s = modelo::nome_do_trecho(canto.para);
    construcoes[canto.passa].pendencia(
        CodigoPendencia::ReceitaAdaptada,
        Some(chave.clone()),
        format!("a prateleira de canto não cabe no vão de {s}"),
    );
}

/// Um retângulo `[x0, x1] × [0, y1]` do sistema local da peça, em pontos anti-horários.
fn retangulo(x0: Medida, x1: Medida, y1: Medida) -> Vec<Ponto2> {
    vec![
        Ponto2::novo(x0, Medida::ZERO),
        Ponto2::novo(x1, Medida::ZERO),
        Ponto2::novo(x1, y1),
        Ponto2::novo(x0, y1),
    ]
}

/// Leva um ponto `(x, y)` do sistema reto de S ao do móvel, pela transformação do trecho.
fn ponto_no_movel(t: &Transformacao, x: Medida, y: Medida) -> Option<(Medida, Medida)> {
    let [mx, my, _] = t.aplicar([x.mm(), y.mm(), 0.0]);
    Some((Medida::de_mm(mx)?, Medida::de_mm(my)?))
}

/// O vão do canto de S (3.3, a): desce a árvore de S pela parte da ponta de canto (`virada =
/// Direita`: a primeira; `Esquerda`: a última) até um vão livre. `Ok(None)` quando o motor não
/// posicionou esse vão (nenhuma peça muda, sem pendência); `Err` com a pendência do caso em que
/// o vão não serve (dividido na horizontal, ou com itens).
fn vao_do_canto_de_s(
    s: &Construcao<'_>,
    virada: Lado,
    (a, b): (&str, &str),
) -> Result<Option<VaoGeo>, String> {
    let mut vao: &Vao = &s.trecho.interior;
    loop {
        match &vao.conteudo {
            Conteudo::Livre(itens) => {
                if !itens.is_empty() {
                    return Err(format!(
                        "o vão de {b} junto do canto aberto tem itens; deixe-o vazio para a \
                         prateleira de canto de {a} entrar nele"
                    ));
                }
                return Ok(s.vaos.get(&vao.no).cloned());
            }
            Conteudo::Dividido {
                sentido: Sentido::Horizontal,
                ..
            } => {
                return Err(format!(
                    "o vão de {b} junto do canto aberto está dividido na horizontal; a prateleira \
                     de canto de {a} não entra nele"
                ));
            }
            Conteudo::Dividido {
                sentido: Sentido::Vertical,
                partes,
            } => {
                let parte = match virada {
                    Lado::Direita => partes.first(),
                    Lado::Esquerda => partes.last(),
                };
                match parte {
                    Some(p) => vao = &p.vao,
                    None => return Ok(None),
                }
            }
        }
    }
}

/// O vão livre que encosta na ponta de canto de S, pelo número (desce a árvore como
/// [`vao_do_canto_de_s`], sem olhar as peças): a parte de x = 0 com `virada = Direita`, a de x =
/// largura com `Esquerda`. Dividido na horizontal não tem um só vão na ponta: `None`.
fn vao_da_ponta_de_s(vao: &Vao, virada: Lado) -> Option<u32> {
    match &vao.conteudo {
        Conteudo::Livre(_) => Some(vao.no),
        Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            ..
        } => None,
        Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes,
        } => {
            let parte = match virada {
                Lado::Direita => partes.first(),
                Lado::Esquerda => partes.last(),
            };
            vao_da_ponta_de_s(&parte?.vao, virada)
        }
    }
}

/// Os vãos livres do canto de P (3.3, b): desce a árvore de P. Vertical: a parte da ponta de
/// canto (`virada = Direita`: a última; `Esquerda`: a primeira). Horizontal: todas as partes.
/// Livre: é um vão do canto.
fn vaos_do_canto_de_p<'v>(vao: &'v Vao, virada: Lado, saida: &mut Vec<&'v Vao>) {
    match &vao.conteudo {
        Conteudo::Livre(_) => saida.push(vao),
        Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes,
        } => {
            for p in partes {
                vaos_do_canto_de_p(&p.vao, virada, saida);
            }
        }
        Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes,
        } => {
            let parte = match virada {
                Lado::Direita => partes.last(),
                Lado::Esquerda => partes.first(),
            };
            if let Some(p) = parte {
                vaos_do_canto_de_p(&p.vao, virada, saida);
            }
        }
    }
}

/// A orientação de uma peça girada pela transformação `t` (no caso, a rotação em Z do trecho
/// que para): cada direção do eixo vira a direção do eixo para onde `t` a leva.
pub(crate) fn girar(o: &Orientacao, t: &Transformacao) -> Orientacao {
    let girada = |d: Direcao| -> Direcao {
        let mut v = [0.0; 3];
        v[d.eixo.indice()] = f64::from(d.sinal());
        let r = t.aplicar_vetor(v);
        let i = (0..3)
            .max_by(|a, b| r[*a].abs().total_cmp(&r[*b].abs()))
            .unwrap_or(0);
        Direcao::nova(Eixo::TODOS[i], r[i] > 0.0)
    };
    Orientacao::nova(girada(o.x), girada(o.y), girada(o.z))
}

/// Dois vãos (no mesmo sistema) que se sobrepõem por volume (encostar não conta).
fn sobrepoe(a: &VaoGeo, b: &VaoGeo) -> bool {
    a.x.0 < b.x.1
        && b.x.0 < a.x.1
        && a.y.0 < b.y.1
        && b.y.0 < a.y.1
        && a.z.0 < b.z.1
        && b.z.0 < a.z.1
}

/// As portas de canto (F-PR1, 3.1): cada frente `PortaDeCanto` de cada trecho sai aqui, depois
/// das prateleiras de canto. Roda depois de construir todos os trechos (`construcoes[i]` é o
/// trecho `i`) e antes de juntar as peças.
pub(crate) fn portas_de_canto(
    catalogo: &dyn Catalogo,
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
) {
    for t in 0..construcoes.len() {
        let frentes: Vec<Frente> = construcoes[t]
            .trecho
            .frentes
            .iter()
            .filter(|f| {
                f.tipo == TipoFrente::PortaDeCanto
                    && !construcoes[t].ignorados.contains(&Ignorado::Frente(f.no))
                    && !frente_no_canto_diagonal(&construcoes[t], f)
            })
            .cloned()
            .collect();
        for f in &frentes {
            porta_de_canto(catalogo, construcoes, receita, t, f);
        }
    }
}

/// Uma porta de canto do trecho `t` (que passa pelo canto): a folha de P sempre, e a folha de
/// S e a dobradiça de ligação no canto aberto compatível sem régua (ver a módulo).
fn porta_de_canto(
    catalogo: &dyn Catalogo,
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    t: usize,
    f: &Frente,
) {
    let i_t = construcoes[t].indice;
    let chave_frente = Chave::no_trecho(i_t, f.no, Papel::Porta, 0);
    let frente_invalida = |c: &mut Construcao<'_>, msg: &str| {
        c.pendencia(
            CodigoPendencia::FrenteInvalida,
            Some(chave_frente.clone()),
            msg.to_string(),
        );
    };
    if f.sobreposicao != Sobreposicao::Total {
        frente_invalida(
            &mut construcoes[t],
            "a porta de canto é de sobreposição total; ela não foi gerada",
        );
        return;
    }
    // Os cantos em que o trecho é o que passa (um em L, dois no meio do U). Canto cujo trecho
    // que para não existe (receita com cantos demais) não conta: sem canto, pendência.
    let cantos: Vec<usize> = (0..receita.cantos.len())
        .filter(|i| {
            let (passa, para) = par_do_canto(&receita.cantos[*i], *i);
            passa == t && para < construcoes.len()
        })
        .collect();
    if cantos.is_empty() {
        frente_invalida(
            &mut construcoes[t],
            "a porta de canto fica no trecho que passa pelo canto; ela não foi gerada",
        );
        return;
    }
    let [no] = f.cobre.as_slice() else {
        frente_invalida(
            &mut construcoes[t],
            "a porta de canto cobre um só vão; ela não foi gerada",
        );
        return;
    };
    let Some(g_p) = construcoes[t].vaos.get(no).cloned() else {
        frente_invalida(
            &mut construcoes[t],
            "a porta de canto cobre um vão que não foi gerado",
        );
        return;
    };
    // Com dois cantos (U), vale o do lado do vão: o de menor X é o de virada `Esquerda`.
    let do_lado_baixo = g_p.x.0 + g_p.x.1 < construcoes[t].m.l;
    let escolhido = match cantos.as_slice() {
        [unico] => Some(*unico),
        varios => varios
            .iter()
            .copied()
            .find(|i| matches!(receita.cantos[*i].virada, Lado::Esquerda) == do_lado_baixo),
    };
    let Some(i) = escolhido else {
        frente_invalida(
            &mut construcoes[t],
            "a porta de canto fica no trecho que passa pelo canto; ela não foi gerada",
        );
        return;
    };
    let canto = &receita.cantos[i];
    let (_, para) = par_do_canto(canto, i);
    let virada = canto.virada;
    let nome_p = modelo::nome_do_trecho(t);
    let nome_s = modelo::nome_do_trecho(para);

    // X_c: o plano da frente de S no móvel (a face de S que olha para o canto). A folha de P
    // para antes da frente de S, então a conta usa a espessura da frente de S (`efr_S`), que é a
    // que fica entre X_c e a folha de P; a de P só valeria se as duas frentes fossem iguais.
    let efr = construcoes[para].m.efr;
    let folga = arredondar(receita.padrao.folgas.entre_portas);
    let x_c = match virada {
        Lado::Direita => construcoes[t].m.l - construcoes[para].m.p,
        Lado::Esquerda => construcoes[para].m.p,
    };
    let no_canto = match virada {
        Lado::Direita => g_p.x.0 < x_c - efr && g_p.x.1 > x_c,
        Lado::Esquerda => g_p.x.0 < x_c && g_p.x.1 > x_c + efr,
    };
    if !no_canto {
        frente_invalida(
            &mut construcoes[t],
            &format!(
                "a porta de canto precisa cobrir o vão do canto (o que passa atrás do trecho que \
                 para, {nome_s}, ocupa o outro lado): o vão do nó {no} não passa de {x_c} para \
                 dentro do canto"
            ),
        );
        return;
    }

    // Folha de P: a caixa de sobreposição total do vão, com X do lado da abertura até a folga do
    // canto (no sistema do móvel, que é o de P).
    let Some(cf) = construcoes[t].caixa_da_frente(&[&g_p], Sobreposicao::Total) else {
        return;
    };
    let x_p = match virada {
        Lado::Direita => (cf.x.0, x_c - efr - folga),
        Lado::Esquerda => (x_c + efr + folga, cf.x.1),
    };
    let cf_p = CaixaFrente { x: x_p, ..cf };
    let lado_abertura = match virada {
        Lado::Direita => LadoDobradica::Esquerda,
        Lado::Esquerda => LadoDobradica::Direita,
    };
    let lim = LimitesFrente::de(&[&g_p]);
    construcoes[t].porta(f, 0, cf_p, lado_abertura, &lim);
    let chave_p = Chave::no_trecho(i_t, f.no, Papel::Porta, 0);
    if !construcoes[t].pecas.contains_key(&chave_p) {
        return;
    }

    // Folha de S: só no canto aberto compatível sem régua. No cego, sai só a folha de P.
    if tipo_efetivo(catalogo, receita, i) != TipoDeCanto::Aberto || !aberto_compativel(receita, i) {
        return;
    }
    if arredondar(canto.regua_efetiva()) > Medida::ZERO {
        construcoes[t].pendencia(
            CodigoPendencia::ReceitaAdaptada,
            Some(chave_p),
            format!(
                "a porta de canto em L pede a coluna do canto em 0; saiu só a folha de {nome_p}"
            ),
        );
        return;
    }
    let g_s = match vao_do_canto_de_s(&construcoes[para], virada, (&nome_p, &nome_s)) {
        Ok(Some(g)) => g,
        Ok(None) => {
            construcoes[t].pendencia(
                CodigoPendencia::ReceitaAdaptada,
                Some(chave_p),
                format!(
                    "o vão de {nome_s} junto do canto não foi gerado; a porta de canto saiu só \
                     com a folha de {nome_p}"
                ),
            );
            return;
        }
        Err(msg) => {
            construcoes[t].pendencia(
                CodigoPendencia::ReceitaAdaptada,
                Some(chave_p),
                format!("{msg}; a porta de canto saiu só com a folha de {nome_p}"),
            );
            return;
        }
    };
    let s = &construcoes[para];
    let frente_propria = s.trecho.frentes.iter().any(|fs| {
        fs.tipo != TipoFrente::Aberto
            && !s.ignorados.contains(&Ignorado::Frente(fs.no))
            && fs
                .cobre
                .iter()
                .any(|n| s.vaos.get(n).is_some_and(|v| sobrepoe(v, &g_s)))
    });
    if frente_propria {
        construcoes[t].pendencia(
            CodigoPendencia::ReceitaAdaptada,
            Some(chave_p),
            format!(
                "o vão de {nome_s} junto do canto tem frente própria; a porta de canto saiu só \
                 com a folha de {nome_p}"
            ),
        );
        return;
    }
    // A caixa que a frente de S teria na construção de S, levada ao móvel pela transformação de S.
    let Some(cf_s) = construcoes[para].caixa_da_frente(&[&g_s], Sobreposicao::Total) else {
        return;
    };
    let t_s = receita.transformacao_do_trecho(para);
    let cantos_s = [
        (cf_s.x.0, cf_s.y.0),
        (cf_s.x.1, cf_s.y.0),
        (cf_s.x.1, cf_s.y.1),
        (cf_s.x.0, cf_s.y.1),
    ];
    let Some(no_movel) = cantos_s
        .into_iter()
        .map(|(x, y)| ponto_no_movel(&t_s, x, y))
        .collect::<Option<Vec<_>>>()
    else {
        construcoes[t].pendencia(
            CodigoPendencia::RegraNaoServe,
            Some(chave_p),
            "a transformação do trecho não leva a folha de S ao móvel".into(),
        );
        return;
    };
    let min_max = |v: Vec<Medida>| {
        (
            v.iter().copied().min().unwrap_or(Medida::ZERO),
            v.iter().copied().max().unwrap_or(Medida::ZERO),
        )
    };
    let x_s = min_max(no_movel.iter().map(|p| p.0).collect());
    let y_s = min_max(no_movel.iter().map(|p| p.1).collect());
    let chave_s = Chave::no_trecho(i_t, f.no, Papel::Porta, 1);
    let material = construcoes[para].trecho.caixa.material_frente;
    let fita = Fita::Regra(
        receita.padrao.fita.frentes,
        construcoes[para].trecho.caixa.material_fita_frente,
    );
    let saiu = construcoes[t].nova_peca(
        chave_s.clone(),
        material,
        (x_s, y_s, cf_s.z),
        girar(&ori::FRENTE, &t_s),
        fita,
        Eixo::Z,
    );
    if !saiu {
        return;
    }
    match f.ligacao {
        Some(item) => construcoes[t].intencoes.push(Intencao::Ligacao {
            folha_p: chave_p,
            folha_s: chave_s,
            item,
        }),
        None => construcoes[t].pendencia(
            CodigoPendencia::ItemAusente,
            Some(chave_s),
            "a porta de canto em L precisa da dobradiça de ligação".into(),
        ),
    }
}

impl Construcao<'_> {
    /// O canto que o vão `g` encosta neste trecho: o índice do canto na receita e se este trecho
    /// é o que passa por ele (senão, é o que para). Trecho com um canto: esse. Trecho que passa
    /// pelos dois cantos (U): o do lado do vão (o de menor X é o de virada `Esquerda`). `None` se
    /// o trecho não tem canto.
    fn canto_do_vao(&self, g: &VaoGeo) -> Option<(usize, bool)> {
        let i_t = usize::from(self.indice);
        let cantos: Vec<(usize, bool)> = self
            .receita
            .cantos
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let (passa, para) = par_do_canto(c, i);
                if passa == i_t {
                    Some((i, true))
                } else if para == i_t {
                    Some((i, false))
                } else {
                    None
                }
            })
            .collect();
        match cantos.as_slice() {
            [] => None,
            [unico] => Some(*unico),
            varios => {
                let baixo = g.x.0 + g.x.1 < self.m.l;
                varios.iter().copied().find(|(i, _)| {
                    matches!(self.receita.cantos[*i].virada, Lado::Esquerda) == baixo
                })
            }
        }
    }

    /// Se o vão `g` encosta na ponta de canto deste trecho (F-PR1, 3.3, correção 10). Quem passa
    /// (P): o vão passa da face de S, `X_c`, para dentro do canto. Quem para (S): o vão é o da
    /// ponta de canto de S (o mesmo que a prateleira de canto e a folha de S usam).
    fn vao_encosta_no_canto(&self, g: &VaoGeo, i_canto: usize, passa: bool) -> bool {
        let canto = &self.receita.cantos[i_canto];
        if passa {
            let para = par_do_canto(canto, i_canto).1;
            let Some(s) = self.receita.trecho(para) else {
                return false;
            };
            let p_s = arredondar(s.caixa.profundidade);
            match canto.virada {
                Lado::Direita => g.x.1 > self.m.l - p_s,
                Lado::Esquerda => g.x.0 < p_s,
            }
        } else {
            vao_da_ponta_de_s(&self.trecho.interior, canto.virada) == Some(g.no)
        }
    }

    /// A ferragem de canto no vão livre `no` do item (F-PR1, 3.3): a intenção de furar as peças do
    /// lado de referência. Sem canto no trecho, vão que não encosta na ponta de canto, vão pequeno
    /// demais, ou sem a peça que recebe os furos, a ferragem não sai e a pendência diz por quê.
    /// Item ausente (pendência `ItemAusente`) ou de outra regra (`RegraErrada`): nada sai, e o
    /// planejador não vê o item.
    pub(crate) fn ferragem_de_canto(&mut self, no: u32, item: Id<ItemFerragem>, g: &VaoGeo) {
        // `no` é o nó do item; o vão é `g.no`.
        let vao = g.no;
        let cat: &dyn Catalogo = self.catalogo;
        let Some(it) = cat.item(item) else {
            self.pendencia(
                CodigoPendencia::ItemAusente,
                None,
                format!(
                    "o item da ferragem de canto do nó {no} ({item}) não está no catálogo do \
                     projeto; ela não foi colocada"
                ),
            );
            return;
        };
        let RegraFuracao::FerragemDeCanto(r) = &it.regra else {
            self.pendencia(
                CodigoPendencia::RegraErrada,
                None,
                format!(
                    "o item \"{}\" do nó {no} é uma ferragem de canto, mas tem regra de {}; ela \
                     não foi colocada",
                    it.nome,
                    crate::regras::nome_do_modelo(&it.regra)
                ),
            );
            return;
        };
        let Some((i_canto, passa)) = self.canto_do_vao(g) else {
            self.pendencia(
                CodigoPendencia::ReceitaAdaptada,
                None,
                format!(
                    "a ferragem de canto fica num vão de canto; o vão do nó {vao} não tem canto \
                     neste trecho, e ela não foi colocada"
                ),
            );
            return;
        };
        if !self.vao_encosta_no_canto(g, i_canto, passa) {
            self.pendencia(
                CodigoPendencia::ReceitaAdaptada,
                None,
                format!(
                    "a ferragem de canto fica no vão do canto; o vão do nó {} não encosta na ponta \
                     de canto deste trecho, e a ferragem não foi colocada",
                    g.no
                ),
            );
            return;
        }
        // Lado do canto em X: `true` se o canto está no de maior X.
        let canto_x1 = matches!(self.receita.cantos[i_canto].virada, Lado::Direita) == passa;
        let (lx, ly, lz) = (g.x.1 - g.x.0, g.y.1 - g.y.0, g.z.1 - g.z.0);
        if lx < r.largura_minima || ly < r.profundidade_minima || lz < r.altura_minima {
            self.pendencia(
                CodigoPendencia::ReceitaAdaptada,
                None,
                format!(
                    "a ferragem de canto pede um vão de pelo menos {} × {} × {}; o vão do nó {vao} \
                     tem {lx} × {ly} × {lz}, e ela não foi colocada",
                    r.largura_minima, r.profundidade_minima, r.altura_minima
                ),
            );
            return;
        }
        let pecas: Vec<Chave> = match r.fixacao {
            FixacaoDeCanto::BaseETampo => {
                let Some(base) = g.baixo.chapas.first().cloned() else {
                    self.pendencia(
                        CodigoPendencia::ReceitaAdaptada,
                        None,
                        format!("a ferragem de canto pede uma base embaixo do vão do nó {vao}"),
                    );
                    return;
                };
                let mut pecas = vec![base];
                match g.cima.chapas.as_slice() {
                    [tampo] => pecas.push(tampo.clone()),
                    _ => self.pendencia(
                        CodigoPendencia::ReceitaAdaptada,
                        None,
                        format!(
                            "a ferragem de canto pede tampo inteiro; no vão do nó {vao} ela furou \
                             só a base"
                        ),
                    ),
                }
                pecas
            }
            FixacaoDeCanto::LateralDaAbertura => {
                // Com o canto no lado de maior X, a abertura é a lateral de menor X (`esq`).
                let lateral = if canto_x1 { &g.esq } else { &g.dir };
                match lateral.chapas.first() {
                    Some(c) => vec![c.clone()],
                    None => {
                        self.pendencia(
                            CodigoPendencia::ReceitaAdaptada,
                            None,
                            format!(
                                "a ferragem de canto pede uma lateral do lado da abertura do \
                                 vão do nó {no}"
                            ),
                        );
                        return;
                    }
                }
            }
        };
        self.intencoes.push(Intencao::FerragemDeCanto {
            vao: no,
            item,
            pecas,
            geo: g.clone(),
            canto_x1,
        });
    }
}

/// Os vãos de P que o canto diagonal `d` encosta: os que têm a borda de X no canto de P (`pp.x`).
fn vaos_do_canto_diagonal_de_p(c: &Construcao<'_>, d: &Diagonal) -> Vec<u32> {
    // O vão começa (ou acaba) na face de dentro da lateral: a folga entre a face de fora, onde
    // está a quina de D, e o vão é a espessura da lateral (`m.e`), com 1 mm de tolerância.
    let tol = c.m.e.mm() + 1.0;
    let x_canto = d.pp.x.mm();
    c.vaos
        .iter()
        .filter(|(_, g)| {
            if x_canto < 1.0 {
                g.x.0.mm() <= tol
            } else {
                g.x.1.mm() >= x_canto - tol
            }
        })
        .map(|(no, _)| *no)
        .collect()
}

/// O canto diagonal em que o trecho `t` é o que passa (`P`) e a geometria dele, se vale.
fn diagonais_que_passam(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    t: usize,
) -> Vec<(usize, usize, Diagonal)> {
    (0..receita.cantos.len())
        .filter(|i| tipo_efetivo(catalogo, receita, *i) == TipoDeCanto::Diagonal)
        .filter_map(|i| {
            let (passa, para) = par_do_canto(&receita.cantos[i], i);
            (passa == t)
                .then(|| geometria_do_diagonal(catalogo, receita, i).map(|d| (i, para, d)))?
        })
        .collect()
}

/// A frente `f` do trecho `c` fica no canto diagonal (onda 3, 2.6): cobre um vão de P no canto
/// (que sai como porta diagonal ou vira pendência) ou o vão de S junto do canto. Essas frentes não
/// saem pelo caminho comum do trecho (`Construcao::frentes`).
pub(crate) fn frente_no_canto_diagonal(c: &Construcao<'_>, f: &Frente) -> bool {
    let t = usize::from(c.indice);
    let receita = c.receita;
    for (_, _, d) in diagonais_que_passam(c.catalogo, receita, t) {
        let de_p = vaos_do_canto_diagonal_de_p(c, &d);
        if f.cobre.iter().any(|n| de_p.contains(n)) {
            return true;
        }
    }
    for i in 0..receita.cantos.len() {
        if tipo_efetivo(c.catalogo, receita, i) != TipoDeCanto::Diagonal {
            continue;
        }
        let (passa, para) = par_do_canto(&receita.cantos[i], i);
        if para != t || passa >= receita.trechos.len() {
            continue;
        }
        let Ok(Some(g)) = vao_do_canto_de_s(c, receita.cantos[i].virada, ("", "")) else {
            continue;
        };
        if f.cobre
            .iter()
            .any(|n| c.vaos.get(n).is_some_and(|v| sobrepoe(v, &g)))
        {
            return true;
        }
    }
    false
}

/// O trecho `t` está num canto diagonal válido (ele passa ou para): o rodapé reto dele não sai, e
/// o rodapé diagonal (2.4) sai só no trecho que passa (ver [`rodape_do_canto_diagonal`]).
pub(crate) fn trecho_no_canto_diagonal(
    catalogo: &dyn Catalogo,
    receita: &Receita,
    t: usize,
) -> bool {
    (0..receita.cantos.len()).any(|i| {
        tipo_efetivo(catalogo, receita, i) == TipoDeCanto::Diagonal && {
            let (passa, para) = par_do_canto(&receita.cantos[i], i);
            (passa == t || para == t) && geometria_do_diagonal(catalogo, receita, i).is_some()
        }
    })
}

/// O rodapé diagonal do trecho que passa (onda 3, 2.4): paralelo a D, recuado `recuo` para dentro,
/// com a altura, o material, a fita e o veio do rodapé reto. Monta-se no quadro virtual de `pp`
/// (o da porta, ver [`porta_do_canto_diagonal`]): ao longo de D, de `s0 = −r·wS/t` (no plano da
/// face de fora da lateral de P) a `s1 = |D| + r·t/wS` (no plano da face de fora da lateral de S),
/// com a face de fora recuada `r` para dentro (Y de `r` a `r + efr`). Assim as pontas são retas e
/// tocam os dois planos. O sinal e o giro são os da porta: `+1` e θ em `Direita`, `−1` e θ − 180°
/// em `Esquerda`. O giro vai para `giros`.
fn rodape_do_canto_diagonal(
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    d: &Diagonal,
    passa: usize,
    giros: &mut BTreeMap<Chave, Transformacao>,
) {
    let c = &mut construcoes[passa];
    let recuo = match c.trecho.caixa.base {
        modelo::Base::Pes { recuo_rodape, .. } => arredondar(recuo_rodape),
        modelo::Base::Rodape { recuo, .. } => arredondar(recuo),
        modelo::Base::Chao | modelo::Base::Suspenso => return,
    };
    if c.m.zb <= Medida::ZERO {
        return;
    }
    let comprimento_d = (d.ps.x.mm() - d.pp.x.mm()).hypot(d.ps.y.mm() - d.pp.y.mm());
    let r = recuo.mm();
    let t = d.t.mm();
    let w_s = d.w_s.mm();
    let s0 = arredondar(Medida::de_mm(-r * w_s / t).unwrap_or(Medida::ZERO));
    let s1 = arredondar(Medida::de_mm(comprimento_d + r * t / w_s).unwrap_or(Medida::ZERO));
    let sinal = match d.virada {
        Lado::Direita => 1.0,
        Lado::Esquerda => -1.0,
    };
    let (x_a, x_b) = if sinal > 0.0 {
        (d.pp.x + s0, d.pp.x + s1)
    } else {
        (d.pp.x - s1, d.pp.x - s0)
    };
    let chave = Chave::no_trecho(c.indice, c.trecho.interior.no, Papel::Rodape, 0);
    let material = c.trecho.caixa.material_frente;
    let fita = Fita::Painel(
        receita.padrao.fita.rodape,
        c.trecho.caixa.material_fita_frente,
    );
    let zb = c.m.zb;
    let efr = c.m.efr;
    let ok = c.nova_peca(
        chave.clone(),
        material,
        ((x_a, x_b), (recuo, recuo + efr), (Medida::ZERO, zb)),
        ori::PAINEL_FRONTAL,
        fita,
        Eixo::X,
    );
    if !ok {
        return;
    }
    let (qx, qy) = (d.pp.x.mm(), d.pp.y.mm());
    let ang_v = if sinal > 0.0 { 0.0 } else { 180.0 };
    let theta = (d.ps.y.mm() - qy).atan2(d.ps.x.mm() - qx).to_degrees() - ang_v;
    let rot = Transformacao::translacao(qx, qy, 0.0)
        .compor(&Transformacao::rotacao_z(theta))
        .compor(&Transformacao::translacao(-qx, -qy, 0.0));
    giros.insert(chave, rot);
}

/// As portas do canto diagonal válido (onda 3, 2.6): a porta de P (`Porta` do lado de P ou
/// `PortaDeCanto`) sai reta no quadro F e gira para o plano de D. As demais frentes do canto
/// seguem a regra do 2.6. Roda depois de [`portas_de_canto`] e grava o giro final em `giros`.
pub(crate) fn portas_diagonais(
    catalogo: &dyn Catalogo,
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    giros: &mut BTreeMap<Chave, Transformacao>,
) {
    for (i, canto) in receita.cantos.iter().enumerate() {
        if tipo_efetivo(catalogo, receita, i) != TipoDeCanto::Diagonal {
            continue;
        }
        let Some(d) = geometria_do_diagonal(catalogo, receita, i) else {
            continue;
        };
        let (passa, para) = par_do_canto(canto, i);
        if passa >= construcoes.len() || para >= construcoes.len() {
            continue;
        }
        let nome_p = modelo::nome_do_trecho(passa);
        let nome_s = modelo::nome_do_trecho(para);
        rodape_do_canto_diagonal(construcoes, receita, &d, passa, giros);
        let de_p = vaos_do_canto_diagonal_de_p(&construcoes[passa], &d);
        let frentes_p: Vec<Frente> = construcoes[passa]
            .trecho
            .frentes
            .iter()
            .filter(|f| f.cobre.iter().any(|n| de_p.contains(n)))
            .filter(|f| {
                !construcoes[passa]
                    .ignorados
                    .contains(&Ignorado::Frente(f.no))
            })
            .cloned()
            .collect();
        for f in &frentes_p {
            match f.tipo {
                TipoFrente::Aberto => {}
                TipoFrente::Porta { .. } | TipoFrente::PortaDeCanto => {
                    porta_do_canto_diagonal(construcoes, receita, i, &d, (passa, para), f, giros);
                }
                _ => {
                    construcoes[passa].pendencia(
                        CodigoPendencia::FrenteInvalida,
                        Some(Chave::no_trecho(
                            construcoes[passa].indice,
                            f.no,
                            Papel::Porta,
                            0,
                        )),
                        "no canto diagonal a frente é uma porta de abrir; ela não foi gerada"
                            .into(),
                    );
                }
            }
        }
        // Frentes de S que cobrem o vão de S junto do canto: nada sai (a porta do canto cobre).
        let g_s = vao_do_canto_de_s(&construcoes[para], canto.virada, (&nome_p, &nome_s));
        if let Ok(Some(g)) = g_s {
            let frentes_s: Vec<Frente> = construcoes[para]
                .trecho
                .frentes
                .iter()
                .filter(|f| {
                    f.tipo != TipoFrente::Aberto
                        && !construcoes[para]
                            .ignorados
                            .contains(&Ignorado::Frente(f.no))
                        && f.cobre.iter().any(|n| {
                            construcoes[para]
                                .vaos
                                .get(n)
                                .is_some_and(|v| sobrepoe(v, &g))
                        })
                })
                .cloned()
                .collect();
            for f in &frentes_s {
                construcoes[para].pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(Chave::no_trecho(
                        construcoes[para].indice,
                        f.no,
                        Papel::Porta,
                        0,
                    )),
                    format!(
                        "o vão de {nome_s} fica atrás da porta do canto diagonal; a frente não sai"
                    ),
                );
            }
        }
    }
}

/// Uma porta do canto diagonal `i` (2.6): a folha reta no quadro F, a dobradiça, o puxador e o
/// giro final `T_F ∘ R(Q, θ)` (que vai para `giros`).
fn porta_do_canto_diagonal(
    construcoes: &mut [Construcao<'_>],
    receita: &Receita,
    i: usize,
    d: &Diagonal,
    (passa, para): (usize, usize),
    f: &Frente,
    giros: &mut BTreeMap<Chave, Transformacao>,
) {
    let i_t = construcoes[passa].indice;
    let chave = Chave::no_trecho(i_t, f.no, Papel::Porta, 0);
    let virada = receita.cantos[i].virada;
    let frente_invalida = |c: &mut Construcao<'_>, msg: &str| {
        c.pendencia(
            CodigoPendencia::FrenteInvalida,
            Some(chave.clone()),
            msg.to_string(),
        );
    };
    if f.sobreposicao != Sobreposicao::Total {
        frente_invalida(
            &mut construcoes[passa],
            "a porta do canto diagonal é de sobreposição total; ela não foi gerada",
        );
        return;
    }
    let [no] = f.cobre.as_slice() else {
        frente_invalida(
            &mut construcoes[passa],
            "a porta do canto diagonal cobre um só vão; ela não foi gerada",
        );
        return;
    };
    let Some(g_p) = construcoes[passa].vaos.get(no).cloned() else {
        frente_invalida(
            &mut construcoes[passa],
            "a porta do canto diagonal cobre um vão que não foi gerado",
        );
        return;
    };
    // Dobradiças do lado de P: a porta de `Porta { lado }` que é o lado de P (Dir: esquerdo; Esq:
    // direito), e sempre a `PortaDeCanto`. A `ligacao` da `PortaDeCanto` não existe no diagonal.
    let lado_de_p = match virada {
        Lado::Direita => LadoPorta::Esquerda,
        Lado::Esquerda => LadoPorta::Direita,
    };
    let do_lado_de_p = match f.tipo {
        TipoFrente::Porta { lado } => lado == lado_de_p,
        _ => true,
    };
    if f.tipo == TipoFrente::PortaDeCanto && f.ligacao.is_some() {
        construcoes[passa].pendencia(
            CodigoPendencia::ReceitaAdaptada,
            Some(chave.clone()),
            "a porta do canto diagonal não usa dobradiça de ligação".into(),
        );
    }
    // Quadro F: P (a folha de P no seu quadro), ou S (no quadro de S, com a ponta `ps_s`).
    let (f_idx, g_f, q, sinal, outra) = if do_lado_de_p {
        (
            passa,
            g_p,
            d.pp,
            if matches!(virada, Lado::Direita) {
                1.0
            } else {
                -1.0
            },
            d.ps,
        )
    } else {
        let (nome_p, nome_s) = (modelo::nome_do_trecho(passa), modelo::nome_do_trecho(para));
        let g_s = match vao_do_canto_de_s(&construcoes[para], virada, (&nome_p, &nome_s)) {
            Ok(Some(g)) => g,
            _ => {
                frente_invalida(
                    &mut construcoes[passa],
                    &format!(
                        "o vão de {nome_s} junto do canto não foi gerado; a porta do canto \
                         diagonal não saiu"
                    ),
                );
                return;
            }
        };
        (
            para,
            g_s,
            d.ps_s,
            if matches!(virada, Lado::Direita) {
                -1.0
            } else {
                1.0
            },
            d.pp_s,
        )
    };
    let efr = construcoes[passa].m.efr;
    let Some(cf) = construcoes[passa].caixa_da_frente(&[&g_f], Sobreposicao::Total) else {
        return;
    };
    // Intervalo de D que a porta ocupa: de `recuo_p` a partir de pp até `|D| − recuo_s` a partir de
    // ps. Cada recuo é a borda mais o que a quina de fora da porta (`Q + s·u − efr·n_dentro`) pede
    // para ficar do lado de dentro dos planos de fora das laterais (I-B): com x ≥ 0 (plano de P),
    // s ≥ efr·wS/t; com y ≥ −wS (plano de S), s ≤ |D| − efr·t/wS. A sobra do arredondamento de W
    // vai metade em cada ponta, então a porta fica centrada no intervalo; ancorada em P ou em S,
    // ela cai no mesmo lugar.
    let comprimento_d = (d.pp.x.mm() - d.ps.x.mm()).hypot(d.pp.y.mm() - d.ps.y.mm());
    let borda = arredondar(receita.padrao.folgas.borda_externa);
    let efr_mm = efr.mm();
    let recuo_p = efr_mm * d.w_s.mm() / d.t.mm() + borda.mm();
    let recuo_s = efr_mm * d.t.mm() / d.w_s.mm() + borda.mm();
    let livre = comprimento_d - recuo_p - recuo_s;
    let w = arredondar(Medida::de_mm(livre).unwrap_or(Medida::ZERO));
    if w <= Medida::ZERO {
        construcoes[passa].pendencia(
            CodigoPendencia::MedidaImpossivel,
            Some(chave.clone()),
            format!(
                "a porta do canto diagonal sairia com {} mm de comprimento; o canto é curto \
                 demais para ela",
                w.mm()
            ),
        );
        return;
    }
    let folga = Medida::de_mm((livre - w.mm()) / 2.0).unwrap_or(Medida::ZERO);
    // A distância da âncora até a ponta da porta: o recuo do lado da âncora (P ou S).
    let recuo_da_ancora = if do_lado_de_p { recuo_p } else { recuo_s };
    let inicio = Medida::de_mm(recuo_da_ancora).unwrap_or(Medida::ZERO) + folga;
    let (a, b) = if sinal > 0.0 {
        (q.x + inicio, q.x + inicio + w)
    } else {
        (q.x - inicio - w, q.x - inicio)
    };
    let x_porta = (a.min(b), a.max(b));
    let y_porta = (-efr, Medida::ZERO);
    let saiu = construcoes[passa].nova_peca(
        chave.clone(),
        construcoes[passa].trecho.caixa.material_frente,
        (x_porta, y_porta, cf.z),
        ori::FRENTE,
        Fita::Regra(
            receita.padrao.fita.frentes,
            construcoes[passa].trecho.caixa.material_fita_frente,
        ),
        Eixo::Z,
    );
    if !saiu {
        return;
    }
    // A dobradiça comum não monta numa porta a 45°: o calço sai como numa porta reta, e o braço
    // não tem essa geometria. Pede dobradiça de ângulo ou calço angular (decisão de produto).
    if f.dobradica.is_some() {
        // O ângulo real da frente (45,0 no caso padrão), com a vírgula da casa decimal.
        let graus = f64::atan2(d.w_s.mm(), d.t.mm()).to_degrees();
        construcoes[passa].pendencia(
            CodigoPendencia::ReceitaAdaptada,
            Some(chave.clone()),
            format!(
                "porta a {}°: use dobradiça de ângulo ou calço angular; confira a furação do calço",
                format!("{graus:.1}").replace('.', ",")
            ),
        );
    }
    // Dobradiça na lateral em Q: a quina da porta (Q) é a que fica do lado da dobradiça, e o
    // puxador vai no lado oposto. Q no meio-esquerdo do quadro F → lateral esquerda de F.
    let lim = LimitesFrente::de(&[&g_f]);
    let centro = (g_f.x.0.mm() + g_f.x.1.mm()) / 2.0;
    let (lado_dobradica, lateral) = if q.x.mm() <= centro {
        (LadoDobradica::Esquerda, lim.esq.first().cloned())
    } else {
        (LadoDobradica::Direita, lim.dir.first().cloned())
    };
    if let Some(item) = f.dobradica {
        match lateral {
            Some(lateral) => construcoes[passa].intencoes.push(Intencao::Dobradica {
                lateral,
                porta: chave.clone(),
                item,
                sobreposicao: f.sobreposicao,
            }),
            None => construcoes[passa].pendencia(
                CodigoPendencia::FrenteInvalida,
                Some(chave.clone()),
                "não há peça do lado das dobradiças para recebê-las".into(),
            ),
        }
    }
    if let Some(item) = f.puxador {
        let em_baixo = matches!(construcoes[passa].trecho.caixa.base, modelo::Base::Suspenso);
        construcoes[passa].intencoes.push(Intencao::Puxador {
            frente: chave.clone(),
            item,
            alvo: AlvoPuxador::Porta {
                dobradica: lado_dobradica,
                em_baixo,
            },
        });
    }
    // Giro: leva v (+X ou −X, do quadro F) para a direção de D a partir de Q. A face de dentro
    // (y = 0) cai sobre D.
    let ang_v = if sinal > 0.0 { 0.0 } else { 180.0 };
    let (ux, uy) = (outra.x.mm() - q.x.mm(), outra.y.mm() - q.y.mm());
    let theta = uy.atan2(ux).to_degrees() - ang_v;
    let (qx, qy) = (q.x.mm(), q.y.mm());
    let r = Transformacao::translacao(qx, qy, 0.0)
        .compor(&Transformacao::rotacao_z(theta))
        .compor(&Transformacao::translacao(-qx, -qy, 0.0));
    let t_f = receita.transformacao_do_trecho(f_idx);
    giros.insert(chave, t_f.compor(&r));
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um L de A (900, passa, com uma prateleira no vão) e B (340, para, vão vazio), com canto
    /// diagonal `virada`: o móvel de dois trechos que o motor usa no canto diagonal.
    fn receita_em_l_diagonal(virada: Lado) -> Receita {
        use uuid::Uuid;
        let materiais = crate::pontos_de_partida::MateriaisPartida {
            caixa: Id::de_uuid(Uuid::from_u128(1)),
            fundo: Id::de_uuid(Uuid::from_u128(2)),
            frente: Id::de_uuid(Uuid::from_u128(3)),
            fita_caixa: None,
            fita_frente: None,
        };
        let mut r = crate::pontos_de_partida::balcao(
            &materiais,
            &crate::pontos_de_partida::FerragensPartida::default(),
        );
        let mut a = r.trechos[0].clone();
        a.caixa.largura = Medida::de_mm(900.0).expect("medida");
        a.caixa.altura = Medida::de_mm(720.0).expect("medida");
        a.caixa.profundidade = Medida::de_mm(560.0).expect("medida");
        a.caixa.tampo = Tampo::Inteiro;
        a.interior = Vao {
            no: 10,
            conteudo: Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                no: 11,
                quantidade: 1,
                recuo: Medida::de_mm(20.0).expect("medida"),
            }]),
        };
        let mut b = a.clone();
        b.caixa.largura = Medida::de_mm(340.0).expect("medida");
        b.interior = Vao {
            no: 20,
            conteudo: Conteudo::Livre(vec![]),
        };
        r.trechos = vec![a, b];
        r.cantos = vec![Canto {
            virada,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Diagonal,
            regua: Medida::ZERO,
        }];
        r
    }

    /// Catálogo com a frente de 18 mm (id 3, a de `receita_em_l_diagonal`), para o rodapé.
    fn catalogo_com_frente_18() -> crate::catalogo::CatalogoMapa {
        use uuid::Uuid;
        let medida = |v: f64| Medida::de_mm(v).expect("medida");
        let frente = Id::de_uuid(Uuid::from_u128(3));
        let material = modelo::Material {
            nome: "frente".into(),
            codigo: "F18".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: modelo::TipoMaterial::Chapa {
                espessura: medida(18.0),
                comprimento: medida(2750.0),
                largura: medida(1850.0),
                tem_veio: false,
                refilo: medida(10.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        };
        crate::catalogo::CatalogoMapa {
            materiais: [(frente, material)].into_iter().collect(),
            itens: Default::default(),
        }
    }

    #[test]
    fn pp_e_ps_de_s_levados_pela_transformacao_de_s_dao_pp_e_ps() {
        // Nas duas viradas, as pontas da diagonal no sistema reto de S (pp_s, ps_s), levadas pela
        // transformação de S, são pp e ps no móvel.
        for virada in [Lado::Direita, Lado::Esquerda] {
            let r = receita_em_l_diagonal(virada);
            let d =
                geometria_do_diagonal(&catalogo_com_frente_18(), &r, 0).expect("diagonal válido");
            let t_s = r.transformacao_do_trecho(1);
            let leva = |p: Ponto2| {
                let q = t_s.aplicar([p.x.mm(), p.y.mm(), 0.0]);
                (q[0], q[1])
            };
            for (de_s, no_movel) in [(d.pp_s, d.pp), (d.ps_s, d.ps)] {
                let (x, y) = leva(de_s);
                assert!(
                    (x - no_movel.x.mm()).abs() < 1e-6 && (y - no_movel.y.mm()).abs() < 1e-6,
                    "{virada:?}: ({x}, {y}) != ({}, {})",
                    no_movel.x.mm(),
                    no_movel.y.mm()
                );
            }
        }
    }

    #[test]
    fn girar_leva_a_frente_de_s_para_fora_do_canto() {
        // Frente da folha de S (`FRENTE`) com o trecho que para virado para `Direita`: a face
        // principal (normal +Y do trecho reto) aponta para +X do móvel, para dentro do corpo de S.
        let t = Transformacao::rotacao_z(-90.0);
        let g = girar(&ori::FRENTE, &t);
        assert_eq!(g.z, Direcao::MAIS_X);
        assert_eq!(g.x, Direcao::MAIS_Z);
        assert_eq!(g.y, Direcao::MENOS_Y);
        assert!(g.e_valida());
    }

    #[test]
    fn frase_do_t_pequeno_com_decimo_usa_virgula() {
        // m1: t de 149,9 mm sai com o décimo e a vírgula, e o mínimo de 150 mm sem ",0".
        let recusa = modelo::RecusaDoDiagonal::TPequeno {
            t: Medida::de_decimos(1499),
            profundidade_s: Medida::de_mm(560.0).expect("medida"),
        };
        let frase = motivo_da_recusa_do_diagonal(recusa, "A", "B");
        assert!(frase.contains("em só 149,9 mm"), "{frase}");
        assert!(frase.contains("pelo menos 150 mm"), "{frase}");
    }
}
