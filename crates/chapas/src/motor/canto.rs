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

use modelo::{Canto, Chave, Lado, Medida, Papel, Passa, Receita, Transformacao};

use crate::geometria::Eixo;
use crate::medidas::arredondar;
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::orientacoes as ori;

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

/// O canto em que o trecho de posição `indice` é o que **para** (S), se há um. Em L é o único
/// canto, quando o outro trecho é o que passa. Em U, o trecho do meio passa nos dois, então o
/// trecho A para no canto 0 e o C no canto 1.
pub(crate) fn canto_que_para(receita: &Receita, indice: usize) -> Option<&Canto> {
    receita.cantos.iter().enumerate().find_map(|(i, c)| {
        let para = match c.passa {
            Passa::Primeiro => i + 1,
            Passa::Segundo => i,
        };
        (para == indice).then_some(c)
    })
}

impl Construcao<'_> {
    /// A régua de ajuste (F2b): a chapa vertical que ocupa a folga `regua` entre a frente do que
    /// passa e a ponta do trecho que para (S). Só existe se o canto que S para tem régua maior
    /// que zero; com régua zero (o canto de antes) não sai peça nenhuma.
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
        let regua = arredondar(canto.regua);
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
        self.nova_peca(
            chave,
            cx.material_frente,
            (x, (-m.efr, Medida::ZERO), (m.zb, m.zb + m.a)),
            ori::FRENTE,
            fita,
            Eixo::Z,
        );
    }
}
