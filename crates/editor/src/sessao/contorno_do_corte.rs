//! O contorno do corte na vista 3D: a linha em que o plano corta cada objeto, e o retângulo do plano.
//!
//! O contorno é caro (percorre os triângulos da cena), então fica guardado: refaz-se só quando o plano, a cena ou a
//! versão da cena mudam. Girar a câmera não refaz a conta. Só desenha: a seta da alça é da `seta_do_corte`.

use std::sync::Arc;

use vista3d::corte::segmentos_do_corte;
use vista3d::matematica::{Caixa3, V3, comprimento, cruz, dot, escalar, normalizar, somar};
use vista3d::{CenaVista, Linha3d, PlanoDeCorte};

use super::Sessao;

/// Cor (sRGB) da linha do corte e do retângulo do plano (laranja, como a seleção).
pub(super) const COR_DO_CORTE: [u8; 4] = [255, 138, 0, 255];

/// O contorno guardado e a chave em que foi feito: o plano, a versão da cena e o endereço da cena. Se a chave bate,
/// as linhas são as mesmas e não há conta.
pub(super) struct ContornoGuardado {
    plano: PlanoDeCorte,
    versao_cena: u64,
    /// `Arc::as_ptr` da cena, como número (a sessão continua `Send`).
    cena: usize,
    linhas: Vec<Linha3d>,
}

/// As linhas do corte: a linha em que o plano corta cada objeto. Objeto que não cruza o plano (todos os cantos da
/// caixa do mesmo lado) não é medido: nenhum triângulo dele cruza o plano.
fn linhas_do_corte(cena: &CenaVista, plano: &PlanoDeCorte) -> Vec<Linha3d> {
    let mut linhas = Vec::new();
    for o in &cena.objetos {
        let (mn, mx) = (o.caixa.min, o.caixa.max);
        let cantos = (0..8).map(|k| {
            [
                if k & 1 == 0 { mn[0] } else { mx[0] },
                if k & 2 == 0 { mn[1] } else { mx[1] },
                if k & 4 == 0 { mn[2] } else { mx[2] },
            ]
        });
        if !caixa_cruza_o_plano(cantos, plano) {
            continue;
        }
        for (a, b) in segmentos_do_corte(&o.malha, plano) {
            linhas.push(Linha3d {
                a,
                b,
                cor: COR_DO_CORTE,
            });
        }
    }
    linhas
}

/// Se os cantos da caixa têm distâncias de sinais diferentes (algum fica, algum é retirado). Se todos têm o mesmo
/// sinal, a caixa inteira está de um lado só e nenhum triângulo dentro dela cruza o plano.
fn caixa_cruza_o_plano(cantos: impl Iterator<Item = V3>, plano: &PlanoDeCorte) -> bool {
    let (mut algum_fica, mut algum_sai) = (false, false);
    for p in cantos {
        if plano.distancia(p) >= 0.0 {
            algum_fica = true;
        } else {
            algum_sai = true;
        }
    }
    algum_fica && algum_sai
}

/// Os dois eixos do plano, `u` e `v`, unitários e perpendiculares a `e`. `u = normalizar(e × Z)`, ou X quando
/// `e × Z` é quase nulo; `v = e × u`.
fn eixos_do_plano(e: V3) -> (V3, V3) {
    let cz = cruz(e, [0.0, 0.0, 1.0]);
    let u = if comprimento(cz) < 1e-6 {
        [1.0, 0.0, 0.0]
    } else {
        normalizar(cz)
    };
    (u, cruz(e, u))
}

/// O intervalo de `eixo · canto` dos oito cantos, com 2,5% do comprimento a mais de cada lado (5% no total) e lado
/// de no mínimo 100 mm (centrado quando é menor).
fn intervalo_no_eixo(cantos: &[V3; 8], eixo: V3) -> (f64, f64) {
    let (menor, maior) = cantos
        .iter()
        .map(|p| dot(eixo, *p))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    let folga = (maior - menor) * 0.025;
    let (lo, hi) = (menor - folga, maior + folga);
    if hi - lo < 100.0 {
        let meio = (lo + hi) / 2.0;
        (meio - 50.0, meio + 50.0)
    } else {
        (lo, hi)
    }
}

/// O retângulo do plano sobre a caixa da cena: quatro linhas da cor do corte, com os cantos no plano (a distância
/// ao plano é zero, a menos de arredondamento). Caixa vazia: nada.
pub(super) fn retangulo_do_plano(caixa: &Caixa3, plano: &PlanoDeCorte) -> Vec<Linha3d> {
    if caixa.e_vazia() {
        return Vec::new();
    }
    let e = plano.normal();
    let (u, v) = eixos_do_plano(e);
    let cantos = caixa.cantos();
    let (au, bu) = intervalo_no_eixo(&cantos, u);
    let (av, bv) = intervalo_no_eixo(&cantos, v);
    // Todo ponto do plano tem `e · p = e · ponto`; cada canto é `a·u + b·v` mais a parte ao longo de `e`.
    let base = escalar(e, dot(e, plano.ponto()));
    let no_plano = |a: f64, b: f64| somar(somar(escalar(u, a), escalar(v, b)), base);
    let cs = [
        no_plano(au, av),
        no_plano(bu, av),
        no_plano(bu, bv),
        no_plano(au, bv),
    ];
    (0..4)
        .map(|k| Linha3d {
            a: cs[k],
            b: cs[(k + 1) % 4],
            cor: COR_DO_CORTE,
        })
        .collect()
}

impl Sessao {
    /// Quantas vezes o contorno do corte foi refeito pela conta (não pelo cache). Para os testes e a medição.
    pub fn contas_do_contorno(&self) -> u64 {
        self.contas_do_contorno.get()
    }

    /// O contorno do corte da cena dada: as linhas do corte e o retângulo do plano. Refeito só quando o plano, a
    /// versão da cena ou a própria cena mudam; senão, devolve o guardado.
    pub(super) fn linhas_do_contorno(
        &self,
        cena: &Arc<CenaVista>,
        plano: &PlanoDeCorte,
    ) -> Vec<Linha3d> {
        let endereco = Arc::as_ptr(cena) as usize;
        let versao = self.versao_cena;
        // O empréstimo do cache acaba nesta linha, antes de gravar o contorno novo.
        let guardado = self
            .contorno_do_corte
            .borrow()
            .as_ref()
            .filter(|g| g.plano == *plano && g.versao_cena == versao && g.cena == endereco)
            .map(|g| g.linhas.clone());
        if let Some(linhas) = guardado {
            return linhas;
        }
        let mut linhas = linhas_do_corte(cena, plano);
        linhas.extend(retangulo_do_plano(&cena.caixa(), plano));
        self.contas_do_contorno
            .set(self.contas_do_contorno.get() + 1);
        *self.contorno_do_corte.borrow_mut() = Some(Box::new(ContornoGuardado {
            plano: *plano,
            versao_cena: versao,
            cena: endereco,
            linhas: linhas.clone(),
        }));
        linhas
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use vista3d::matematica::subtrair;

    /// Os oito cantos de uma caixa com `z` de `z0` a `z1` e `x`, `y` de 0 a 1000.
    fn cantos_entre(z0: f64, z1: f64) -> impl Iterator<Item = V3> {
        [0.0, 1000.0]
            .into_iter()
            .flat_map(move |x| [0.0, 1000.0].into_iter().map(move |y| (x, y)))
            .flat_map(move |(x, y)| [z0, z1].into_iter().map(move |z| [x, y, z]))
    }

    /// O plano horizontal `z = 0`: fica o que está acima (normal para cima).
    fn plano_z0() -> PlanoDeCorte {
        PlanoDeCorte::novo([0.0, 0.0, 1.0], [0.0, 0.0, 0.0]).expect("plano válido")
    }

    #[test]
    fn caixa_toda_de_um_lado_nao_cruza() {
        assert!(
            !caixa_cruza_o_plano(cantos_entre(10.0, 20.0), &plano_z0()),
            "toda do lado que fica"
        );
        assert!(
            !caixa_cruza_o_plano(cantos_entre(-20.0, -10.0), &plano_z0()),
            "toda do lado retirado"
        );
    }

    #[test]
    fn caixa_cruzando_o_plano_cruza() {
        assert!(caixa_cruza_o_plano(cantos_entre(-10.0, 10.0), &plano_z0()));
    }

    #[test]
    fn caixa_encostada_do_lado_que_fica_nao_cruza() {
        // Um canto exatamente no plano (distância 0) conta como do lado que fica: tudo do mesmo lado.
        assert!(!caixa_cruza_o_plano(cantos_entre(0.0, 10.0), &plano_z0()));
    }

    #[test]
    fn retangulo_tem_5_por_cento_a_mais_com_metade_de_cada_lado() {
        // Caixa de 1000 × 2000 mm no plano horizontal: u = X, v = Y.
        let caixa = Caixa3::de_pontos([[0.0, 0.0, 0.0], [1000.0, 2000.0, 500.0]]);
        let linhas = retangulo_do_plano(&caixa, &plano_z0());
        assert_eq!(linhas.len(), 4);
        let lado = |l: &Linha3d| comprimento(subtrair(l.b, l.a));
        let (u, v) = (lado(&linhas[0]), lado(&linhas[1]));
        assert!((u - 1050.0).abs() < 1e-6, "lado em u (X): {u}");
        assert!((v - 2100.0).abs() < 1e-6, "lado em v (Y): {v}");
    }

    #[test]
    fn retangulo_tem_no_minimo_100_mm_de_lado() {
        let caixa = Caixa3::de_pontos([[0.0, 0.0, 0.0], [10.0, 10.0, 10.0]]);
        let linhas = retangulo_do_plano(&caixa, &plano_z0());
        for l in &linhas {
            assert!((comprimento(subtrair(l.b, l.a)) - 100.0).abs() < 1e-6);
        }
    }

    #[test]
    fn retangulo_de_caixa_vazia_nao_tem_linha() {
        let caixa = Caixa3::de_pontos(Vec::<V3>::new());
        assert!(retangulo_do_plano(&caixa, &plano_z0()).is_empty());
    }
}
