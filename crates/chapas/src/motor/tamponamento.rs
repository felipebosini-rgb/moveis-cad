//! Tamponamento por trecho (motor 11): a chapa de acabamento que veste por fora um lado da caixa
//! (esquerdo, direito, superior ou inferior). Não muda a caixa: a chapa entra do lado de fora,
//! e as medidas externas da caixa são somadas (ver [`Trecho::acabamentos`](modelo::Trecho)).
//!
//! No sistema reto do trecho (frente em Y = 0, corpo em Y positivo, X de 0 a `l`):
//!
//! - **Avanço** `A` (para a frente da caixa): o do tamponamento, ou `efr + 2 mm` mais o avanço
//!   das portas de correr por fora do trecho (zero sem elas). A chapa vai de `Y = −A` até a
//!   traseira da caixa (`Y = p`).
//! - **Laterais**: `x ∈ [−e, 0]` (esquerda) e `x ∈ [l, l + e]` (direita); em Z, do chão do trecho
//!   (`−e_inf` se há inferior, senão 0: cobre pés e rodapé) até o topo (`zb + a`, mais `e_sup` se
//!   há superior).
//! - **Superior**: `x ∈ [0, l]`, em cima da caixa; **inferior**: `x ∈ [0, l]`, `z ∈ [−e_inf, 0]`
//!   (só em móvel suspenso, a validação garante).
//!
//! **Fita** (`caixa.material_fita_frente`, nas bordas que aparecem): nas laterais, a frente
//! (−Y) e a cima (+Z), e a baixo (−Z) no suspenso; no superior e no inferior, a frente (−Y) e
//! cada ponta que não encosta numa lateral tamponada. A traseira nunca leva fita.
//!
//! **Emenda no canto (L e U).** Quando o trecho que para (S) e o que passa (P) de um canto têm
//! o mesmo lado de cima ou de baixo marcado, e as faixas Z dos dois se cruzam, a ponta de canto
//! do tamponamento de S vai até a frente do de P: estende `R − A_P` além da ponta da caixa de S
//! (`R` é a régua do canto; se `R − A_P` é negativo, encurta). Essa ponta não leva fita.
//!
//! Lado de canto marcado, ou inferior fora de móvel suspenso, viram pendência
//! ([`CodigoPendencia::ReceitaEmConflito`]) e a chapa não sai; material que não é chapa, ou que
//! não existe, vira pendência de item ausente. Os ajustes manuais (material, medida, deslocar,
//! suprimir) atuam pela chave `Papel::Tamponamento` no trecho, como as outras peças.

use modelo::{
    Base, Canto, Chave, Id, LadoDoTamponamento, Material, Medida, Papel, Passa, Receita,
    Tamponamento, lados_de_canto, nome_do_trecho,
};

use crate::geometria::{Direcao, Eixo, Orientacao};
use crate::medidas::{arredondar, mm};
use crate::motor::canto;
use crate::motor::construcao::{Construcao, Fita, Medidas, espessura};
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

// As orientações das chapas de tamponamento. A origem local fica na face que encosta na caixa e
// a espessura (`z` local) cresce para fora dela: um ajuste de material, que muda a espessura a
// partir da origem, deixa a chapa do lado de fora, como a medida de fábrica. A frente fica na
// borda C1 (`y` local em +Y), como nas outras peças da caixa.
/// Esquerdo: `z` local em −X (a origem em X = 0).
const ORIENTACAO_ESQUERDO: Orientacao = ori::LATERAL_DIREITA;
/// Direito: `z` local em +X (a origem em X = l).
const ORIENTACAO_DIREITO: Orientacao = ori::LATERAL_ESQUERDA;
/// Superior: `z` local em +Z (a origem na face de cima da caixa).
const ORIENTACAO_SUPERIOR: Orientacao = ori::DEITADA;
/// Inferior: `z` local em −Z (a origem em Z = 0, a face de baixo da caixa).
const ORIENTACAO_INFERIOR: Orientacao =
    Orientacao::nova(Direcao::MENOS_X, Direcao::MAIS_Y, Direcao::MENOS_Z);

/// O que um trecho empresta aos vizinhos de canto: as medidas da caixa e o avanço das portas de
/// correr por fora. Cópia, para a emenda não prender a construção do vizinho.
#[derive(Clone, Copy)]
pub(crate) struct Vizinho {
    m: Medidas,
    avanco_correr: Medida,
}

/// Gera o tamponamento de todos os trechos. Roda depois de construir todos (a emenda de canto
/// precisa das medidas do trecho que passa).
pub(crate) fn tamponamentos(construcoes: &mut [Construcao<'_>], receita: &Receita) {
    let vizinhos: Vec<Vizinho> = construcoes
        .iter()
        .map(|c| Vizinho {
            m: c.m,
            avanco_correr: c.avanco_frontal,
        })
        .collect();
    for c in construcoes.iter_mut() {
        c.tamponamento(&vizinhos, receita);
    }
}

/// O avanço de um tamponamento, arredondado: o dele, ou o padrão (`efr + 2 mm` mais o correr).
fn avanco(tamp: &Tamponamento, m: &Medidas, avanco_correr: Medida) -> Medida {
    match tamp.avanco_frontal {
        Some(a) => arredondar(a),
        None => arredondar(m.efr + mm(2) + avanco_correr),
    }
}

/// Se as faixas `a` e `b` se cruzam (com comprimento em comum).
fn cruzam(a: (Medida, Medida), b: (Medida, Medida)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// O material da chapa do tamponamento: o dele, ou o da frente do trecho.
fn material_de(frente: Id<Material>, tamp: &Tamponamento) -> Id<Material> {
    tamp.material.unwrap_or(frente)
}

impl Construcao<'_> {
    fn tamponamento(&mut self, vizinhos: &[Vizinho], receita: &Receita) {
        let trecho = self.trecho;
        if trecho.acabamentos.e_vazio() {
            return;
        }
        let i = usize::from(self.indice);
        let caixa = &trecho.caixa;
        let m = self.m;
        let suspenso = matches!(caixa.base, Base::Suspenso);
        let letra = nome_do_trecho(i);
        let lados_canto = lados_de_canto(receita, i);
        let fita = caixa.material_fita_frente;
        let (indice, raiz) = (self.indice, trecho.interior.no);
        let chave_de = |lado: LadoDoTamponamento| {
            Chave::no_trecho(indice, raiz, Papel::Tamponamento, lado.indice() as u16)
        };

        // Espessura de cada lado que sai; `None` se não há, se não sai ou se o material não serve.
        let mut e_do: [Option<Medida>; 4] = [None; 4];
        for lado in LadoDoTamponamento::TODOS {
            let Some(tamp) = trecho.acabamentos.do_lado(lado) else {
                continue;
            };
            let no_canto = match lado {
                LadoDoTamponamento::Esquerdo => lados_canto[0],
                LadoDoTamponamento::Direito => lados_canto[1],
                LadoDoTamponamento::Superior | LadoDoTamponamento::Inferior => false,
            };
            if no_canto {
                self.pendencia(
                    CodigoPendencia::ReceitaEmConflito,
                    Some(chave_de(lado)),
                    format!(
                        "o lado {} do trecho {letra} encosta no canto; o tamponamento não foi gerado",
                        lado.descricao()
                    ),
                );
                continue;
            }
            if lado == LadoDoTamponamento::Inferior && !suspenso {
                self.pendencia(
                    CodigoPendencia::ReceitaEmConflito,
                    Some(chave_de(lado)),
                    "tamponamento inferior só em móvel suspenso; não foi gerado".into(),
                );
                continue;
            }
            let material = material_de(caixa.material_frente, &tamp);
            match espessura(self.catalogo, "acabamentos.tamponamento.material", material) {
                Ok(e) => e_do[lado.indice()] = Some(e),
                Err(_) => self.pendencia(
                    CodigoPendencia::ItemAusente,
                    Some(chave_de(lado)),
                    format!(
                        "o material do tamponamento {} do trecho {letra} não é uma chapa do projeto; não foi gerado",
                        lado.descricao()
                    ),
                ),
            }
        }

        // Z das laterais: do chão (−e_inf com inferior, senão 0) até o topo (com superior, mais
        // e_sup). O chão cobre pés e rodapé.
        let e_inf = e_do[LadoDoTamponamento::Inferior.indice()];
        let e_sup = e_do[LadoDoTamponamento::Superior.indice()];
        let z_chao = e_inf.map_or(Medida::ZERO, |e| Medida::ZERO - e);
        let z_topo = m.zb + m.a + e_sup.unwrap_or(Medida::ZERO);

        // Laterais: fita na frente e em cima, e embaixo no suspenso.
        for lado in [LadoDoTamponamento::Esquerdo, LadoDoTamponamento::Direito] {
            let (Some(tamp), Some(e)) = (trecho.acabamentos.do_lado(lado), e_do[lado.indice()])
            else {
                continue;
            };
            let (x, orientacao) = if lado == LadoDoTamponamento::Esquerdo {
                ((Medida::ZERO - e, Medida::ZERO), ORIENTACAO_ESQUERDO)
            } else {
                ((m.l, m.l + e), ORIENTACAO_DIREITO)
            };
            let mut faces = vec![Direcao::MENOS_Y, Direcao::MAIS_Z];
            if suspenso {
                faces.push(Direcao::MENOS_Z);
            }
            let y = (Medida::ZERO - avanco(&tamp, &m, self.avanco_frontal), m.p);
            self.nova_peca(
                chave_de(lado),
                material_de(caixa.material_frente, &tamp),
                (x, y, (z_chao, z_topo)),
                orientacao,
                Fita::Faces(faces, fita),
                Eixo::Z,
            );
        }

        // Superior e inferior, com a emenda de canto (quando o trecho para num canto).
        let canto_que_para = canto::indice_do_canto_que_para(receita, i)
            .and_then(|k| receita.cantos.get(k).map(|c| (k, *c)));
        let tem_esquerdo = e_do[LadoDoTamponamento::Esquerdo.indice()].is_some();
        let tem_direito = e_do[LadoDoTamponamento::Direito.indice()].is_some();
        for lado in [LadoDoTamponamento::Superior, LadoDoTamponamento::Inferior] {
            let (Some(tamp), Some(e)) = (trecho.acabamentos.do_lado(lado), e_do[lado.indice()])
            else {
                continue;
            };
            let (z0, z1) = if lado == LadoDoTamponamento::Superior {
                (m.zb + m.a, m.zb + m.a + e)
            } else {
                (Medida::ZERO - e, Medida::ZERO)
            };
            let emenda = self.emenda_de_canto(lado, (z0, z1), canto_que_para, vizinhos, receita);
            // Ponta de canto estendida: `lado_x` 0 é a ponta de X = 0; 1 a de X = l.
            let (x, ponta_emendada) = match emenda {
                Some((0, d)) => ((Medida::ZERO - d, m.l), Some(Direcao::MENOS_X)),
                Some((_, d)) => ((Medida::ZERO, m.l + d), Some(Direcao::MAIS_X)),
                None => ((Medida::ZERO, m.l), None),
            };
            let mut faces = vec![Direcao::MENOS_Y];
            if !tem_esquerdo && ponta_emendada != Some(Direcao::MENOS_X) {
                faces.push(Direcao::MENOS_X);
            }
            if !tem_direito && ponta_emendada != Some(Direcao::MAIS_X) {
                faces.push(Direcao::MAIS_X);
            }
            let y = (Medida::ZERO - avanco(&tamp, &m, self.avanco_frontal), m.p);
            let orientacao = if lado == LadoDoTamponamento::Superior {
                ORIENTACAO_SUPERIOR
            } else {
                ORIENTACAO_INFERIOR
            };
            self.nova_peca(
                chave_de(lado),
                material_de(caixa.material_frente, &tamp),
                (x, y, (z0, z1)),
                orientacao,
                Fita::Faces(faces, fita),
                Eixo::X,
            );
        }
    }

    /// A emenda de canto deste trecho (S) no lado `lado`: o lado de canto de S (0 esquerdo, 1
    /// direito) e quanto a ponta estende (`R − A_P`). Vale quando S para num canto, o que passa
    /// (P) tem o mesmo lado marcado e as faixas Z dos dois se cruzam.
    fn emenda_de_canto(
        &self,
        lado: LadoDoTamponamento,
        faixa_z: (Medida, Medida),
        canto_que_para: Option<(usize, Canto)>,
        vizinhos: &[Vizinho],
        receita: &Receita,
    ) -> Option<(usize, Medida)> {
        let (k, canto) = canto_que_para?;
        let p = match canto.passa {
            Passa::Primeiro => k,
            Passa::Segundo => k + 1,
        };
        let trecho_p = receita.trechos.get(p)?;
        let tamp_p = trecho_p.acabamentos.do_lado(lado)?;
        let e_p = espessura(
            self.catalogo,
            "acabamentos.tamponamento.material",
            material_de(trecho_p.caixa.material_frente, &tamp_p),
        )
        .ok()?;
        let vizinho_p = vizinhos.get(p)?;
        let base_p = vizinho_p.m.zb + vizinho_p.m.a;
        let faixa_p = if lado == LadoDoTamponamento::Superior {
            (base_p, base_p + e_p)
        } else {
            (Medida::ZERO - e_p, Medida::ZERO)
        };
        if !cruzam(faixa_z, faixa_p) {
            return None;
        }
        let lado_x = lados_de_canto(receita, usize::from(self.indice))
            .iter()
            .position(|&b| b)?;
        let regua = arredondar(canto.regua_efetiva());
        let a_p = avanco(&tamp_p, &vizinho_p.m, vizinho_p.avanco_correr);
        Some((lado_x, regua - a_p))
    }
}
