//! O contorno do corte na vista 3D: a linha em que o plano corta cada objeto, e o retângulo do plano.
//!
//! O contorno é caro (percorre os triângulos da cena), então fica guardado: refaz-se só quando o plano, a cena ou a
//! versão da cena mudam. Girar a câmera não refaz a conta. Só desenha: a seta da alça é da `seta_do_corte`.

use std::cell::{Cell, RefCell};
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

/// Acima deste total de triângulos (somados os objetos que cruzam o plano), o arrasto desenha só o retângulo do plano
/// e a seta. Medição: 2 milhões cruzando dão 26 ms por atualização, e o limite do plano é 8 ms; 200 mil dão perto de
/// 2,6 ms (decisão do Fable, 30/12/2026).
const TRIANGULOS_DO_ARRASTO_LEVE: usize = 200_000;

/// Se o total de triângulos que cruzam o plano pede o arrasto leve: passa do limite. Função pura, para o limite exato
/// ser testado sem cena.
fn e_leve(triangulos: usize) -> bool {
    triangulos > TRIANGULOS_DO_ARRASTO_LEVE
}

/// O estado do contorno do corte: o guardado, as contas e o arrasto que deixa o contorno leve. Fica numa caixa, para a
/// sessão continuar com o tamanho de antes.
#[derive(Default)]
pub(super) struct EstadoDoContorno {
    /// O contorno completo guardado, com a chave em que foi feito.
    guardado: RefCell<Option<ContornoGuardado>>,
    /// Quantas vezes o contorno foi refeito pela conta completa.
    contas: Cell<u64>,
    /// A barra da posição está sendo arrastada (ver `mover_corte_pela_barra`).
    pela_barra: Cell<bool>,
    /// O arrasto em curso desenha só o retângulo do plano, até o fim do arrasto.
    leve: Cell<bool>,
    /// O plano em que o ponteiro parou: a próxima conta é a completa para ele.
    completo_em: Cell<Option<PlanoDeCorte>>,
    /// O último pedido do contorno devolveu só o retângulo (ver `contorno_leve`).
    ultimo_leve: Cell<bool>,
}

impl EstadoDoContorno {
    /// O fim do arrasto: o contorno leve some e o ponto parado é esquecido.
    pub(super) fn zerar_leve(&self) {
        self.leve.set(false);
        self.completo_em.set(None);
        self.ultimo_leve.set(false);
    }

    /// A barra deixa de estar apertada: o arrasto dela acabou (o corte desligou, trocou de forma ou a seta fechou o arrasto).
    pub(super) fn soltar_a_barra(&self) {
        self.pela_barra.set(false);
    }

    /// Para os campos e a barra que não são arrasto: só zera o leve quando a barra não está ligada.
    pub(super) fn zerar_leve_fora_da_barra(&self) {
        if !self.pela_barra.get() {
            self.zerar_leve();
        }
    }

    /// Tira o contorno guardado (o corte foi desligado).
    pub(super) fn esquecer_o_guardado(&self) {
        *self.guardado.borrow_mut() = None;
    }
}

/// Se a caixa do objeto cruza o plano (algum canto fica do lado que fica, algum é retirado).
fn caixa_do_objeto_cruza(caixa: &Caixa3, plano: &PlanoDeCorte) -> bool {
    let (mn, mx) = (caixa.min, caixa.max);
    let cantos = (0..8).map(|k| {
        [
            if k & 1 == 0 { mn[0] } else { mx[0] },
            if k & 2 == 0 { mn[1] } else { mx[1] },
            if k & 4 == 0 { mn[2] } else { mx[2] },
        ]
    });
    caixa_cruza_o_plano(cantos, plano)
}

/// O total de triângulos dos objetos cuja caixa cruza o plano. Não percorre triângulo: usa o tamanho de cada malha.
fn triangulos_que_cruzam(cena: &CenaVista, plano: &PlanoDeCorte) -> usize {
    cena.objetos
        .iter()
        .filter(|o| caixa_do_objeto_cruza(&o.caixa, plano))
        .map(|o| o.malha.triangulos.len())
        .sum()
}

/// As linhas do corte: a linha em que o plano corta cada objeto. Objeto que não cruza o plano (todos os cantos da
/// caixa do mesmo lado) não é medido: nenhum triângulo dele cruza o plano.
fn linhas_do_corte(cena: &CenaVista, plano: &PlanoDeCorte) -> Vec<Linha3d> {
    let mut linhas = Vec::new();
    for o in &cena.objetos {
        if !caixa_do_objeto_cruza(&o.caixa, plano) {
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
        self.contorno_do_corte.contas.get()
    }

    /// Diz se o último pedido do contorno devolveu só o retângulo (o arrasto está leve). Para o app saber quando
    /// armar a parada de 150 ms.
    pub fn contorno_leve(&self) -> bool {
        self.contorno_do_corte.ultimo_leve.get()
    }

    /// Diz se a barra da posição está sendo arrastada. Com `false`, o arrasto acaba: o contorno leve some e a próxima
    /// conta é a completa.
    pub fn mover_corte_pela_barra(&mut self, sim: bool) {
        self.contorno_do_corte.pela_barra.set(sim);
        if !sim {
            self.contorno_do_corte.zerar_leve();
        }
    }

    /// O ponteiro parou: o plano de agora passa a ter o contorno completo na próxima conta. Sem corte ligado, não faz
    /// nada.
    /// O ponteiro ou a barra parou (150 ms sem atualização). Com a seta ou a barra em curso e o corte ligado, o contorno
    /// completo passa a valer para o plano de agora, e devolve `true` (a vista deve ser redesenhada). Sem arrasto, ou com
    /// o corte desligado, não faz nada e devolve `false`.
    pub fn completar_se_parou(&mut self) -> bool {
        let movendo = self.arrastando_alca_corte() || self.contorno_do_corte.pela_barra.get();
        if !movendo || !self.corte_ajustavel().ligado() {
            return false;
        }
        self.completar_contorno_do_corte();
        true
    }

    pub fn completar_contorno_do_corte(&mut self) {
        self.contorno_do_corte.completo_em.set(self.corte_3d());
    }

    /// O contorno do corte da cena dada: as linhas do corte e o retângulo do plano. Refeito só quando o plano, a
    /// versão da cena ou a própria cena mudam; senão, devolve o guardado. Durante um arrasto em projeto pesado, devolve
    /// só o retângulo, sem guardar (ver `TRIANGULOS_DO_ARRASTO_LEVE`).
    pub(super) fn linhas_do_contorno(
        &self,
        cena: &Arc<CenaVista>,
        plano: &PlanoDeCorte,
    ) -> Vec<Linha3d> {
        let estado = &self.contorno_do_corte;
        let endereco = Arc::as_ptr(cena) as usize;
        let versao = self.versao_cena;
        // O empréstimo do cache acaba nesta linha, antes de gravar o contorno novo.
        let guardado = estado
            .guardado
            .borrow()
            .as_ref()
            .filter(|g| g.plano == *plano && g.versao_cena == versao && g.cena == endereco)
            .map(|g| g.linhas.clone());
        if let Some(linhas) = guardado {
            estado.ultimo_leve.set(false);
            return linhas;
        }
        let movendo = self.arrastando_alca_corte() || estado.pela_barra.get();
        if movendo
            && (estado.leve.get() || e_leve(triangulos_que_cruzam(cena, plano)))
            && estado.completo_em.get() != Some(*plano)
        {
            estado.leve.set(true);
            estado.ultimo_leve.set(true);
            return retangulo_do_plano(&cena.caixa(), plano);
        }
        estado.ultimo_leve.set(false);
        let mut linhas = linhas_do_corte(cena, plano);
        linhas.extend(retangulo_do_plano(&cena.caixa(), plano));
        estado.contas.set(estado.contas.get() + 1);
        *estado.guardado.borrow_mut() = Some(ContornoGuardado {
            plano: *plano,
            versao_cena: versao,
            cena: endereco,
            linhas: linhas.clone(),
        });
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
    fn e_leve_so_passa_do_limite() {
        assert!(!e_leve(0));
        assert!(
            !e_leve(TRIANGULOS_DO_ARRASTO_LEVE),
            "no limite exato não é leve"
        );
        assert!(e_leve(TRIANGULOS_DO_ARRASTO_LEVE + 1));
    }

    #[test]
    fn retangulo_de_caixa_vazia_nao_tem_linha() {
        let caixa = Caixa3::de_pontos(Vec::<V3>::new());
        assert!(retangulo_do_plano(&caixa, &plano_z0()).is_empty());
    }
}
