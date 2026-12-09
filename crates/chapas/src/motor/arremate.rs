//! Arremate contra parede e teto (motor 13): a régua de acabamento que fecha a folga entre o
//! móvel e a parede (esquerda e direita) ou o teto (superior). Vai no plano da frente, feita do
//! material da frente (ou o dado), com um **retorno** escondido que a prende no móvel e com
//! **sobra** para recorte em obra (a parede nunca é reta). Sem furo e sem ferragem. Roda depois
//! do tamponamento: precisa das faces de fora e do avanço dele (ver
//! [`Acabamentos::arremate`](modelo::Acabamentos)).
//!
//! No sistema reto do trecho (frente em Y = 0, corpo em Y positivo, X de 0 a `l`):
//!
//! - **Avanço** `A` do lado: o do tamponamento do mesmo lado, senão o padrão (`efr + 2 mm` mais o
//!   avanço do correr por fora). A frente fica entre `Y = −A` e `Y = −A + e`.
//! - **Faces de fora**: `o_esq` = `−e_tamp_esq` (ou 0), `o_dir` = `l + e_tamp_dir` (ou `l`), `topo`
//!   = `zb + a` mais `e_tamp_sup` (se há), `chao` = `−e_tamp_inf` no suspenso com inferior (senão 0).
//! - **Lateral (frente)**: `x ∈ [o_esq − w, o_esq]` (esquerda) ou `[o_dir, o_dir + w]` (direita),
//!   onde `w = folga + sobra`; `z ∈ [chao, topo]`; veio vertical. **Retorno**: `x` com a espessura
//!   `e` contra a face do móvel, `y ∈ [−A + e, −A + e + r]`, `z ∈ [chao, topo]`.
//! - **Superior (frente)**: `z ∈ [topo, topo + w_sup]`, `x` de `o_esq − w_esq` (se há arremate
//!   esquerdo, senão `o_esq`) até `o_dir + w_dir` (idem). **Retorno**: deitado, `x ∈ [o_esq, o_dir]`,
//!   `y ∈ [−A + e, −A + e + r]`, `z ∈ [topo, topo + e]`.
//! - **Retorno que não cabe**: com `folga < e` (o retorno atravessaria a parede ou o teto) ou com
//!   `r = 0`, o retorno não sai. Com `folga < e` e `r > 0`, o aviso `CH033` (ver `verificacao`).
//! - **Fita** (`caixa.material_fita_frente`): nunca na borda da sobra (a do lado da parede ou do
//!   teto) nem no retorno. Lateral: a de dentro (a que encosta no móvel), a de cima se o trecho não
//!   tem arremate superior e a de baixo no suspenso. Superior: a de baixo se não há tamponamento
//!   superior, e cada ponta (±X) do lado sem arremate lateral, salvo a ponta de canto de quem passa
//!   (encosta na parede) e a ponta emendada.
//! - **Emenda no canto (L e U)**: quando o trecho que para (S) de um canto tem arremate superior
//!   e o que passa (P) tem o alvo no superior que sai (o arremate superior dele; sem ele, o
//!   tamponamento superior), a frente e o retorno de S estendem `R − A_P` na ponta de canto (a
//!   mesma conta da emenda do tamponamento, ver [`tamponamento`](crate::motor::tamponamento)). A
//!   emenda vale quando a frente de S (em pé, de `topo` para cima) cruza a faixa Z do alvo.
//!
//! Lado que a regra do modelo recusa ([`recusa_do_arremate`]: lado de canto, superior de quem passa
//! com o que para mais alto) vem do disco sem validação e vira pendência
//! ([`CodigoPendencia::ReceitaEmConflito`]): a régua não sai. Material que não é chapa, ou que não
//! existe, vira pendência de item ausente. Os ajustes manuais (material, medida, deslocar,
//! suprimir) atuam pela chave `Papel::Fechamento` do trecho, no índice `lado * 2 + parte` (parte 0
//! é a frente, 1 o retorno).

use modelo::{
    Arremate, Base, Canto, Chave, Id, LadoDoArremate, LadoDoTamponamento, Material, Medida, Papel,
    Passa, RETORNO_PADRAO_DO_ARREMATE, Receita, SOBRA_PADRAO_DO_ARREMATE, Trecho, lados_de_canto,
    lados_de_passagem, nome_do_trecho, recusa_do_arremate, recusa_do_tamponamento,
};

use crate::catalogo::{Catalogo, dados_chapa};
use crate::geometria::{Direcao, Eixo, Orientacao};
use crate::medidas::{arredondar, mm};
use crate::motor::canto;
use crate::motor::construcao::{Construcao, Fita, Medidas, espessura};
use crate::motor::orientacoes as ori;
use crate::motor::tamponamento::{self, Vizinho};
use crate::pendencia::CodigoPendencia;

/// A frente do arremate de lateral: comprimento em Z (x local), normal para a frente (z local em
/// −Y) e largura em −X (y local, que completa a base direita: x × y = z).
const ORIENTACAO_FRENTE_LATERAL: Orientacao =
    Orientacao::nova(Direcao::MAIS_Z, Direcao::MENOS_X, Direcao::MENOS_Y);

/// Retorno do esquerdo: `z` local em −X, a mesma orientação da lateral esquerda do tamponamento.
const ORIENTACAO_RETORNO_ESQUERDO: Orientacao = ori::LATERAL_DIREITA;

/// Retorno do direito: `z` local em +X, a mesma orientação da lateral direita do tamponamento.
const ORIENTACAO_RETORNO_DIREITO: Orientacao = ori::LATERAL_ESQUERDA;

/// As faces de fora de um trecho e o avanço de cada lado do arremate. Calculadas com a mesma regra
/// para o trecho que gera e para o vizinho de canto.
#[derive(Clone, Copy)]
struct Faces {
    o_esq: Medida,
    o_dir: Medida,
    chao: Medida,
    topo: Medida,
    /// A espessura do tamponamento superior do trecho, se ele sai (senão `None`): a fita da base do
    /// arremate superior some com ele, e a faixa Z dele é `[topo − e, topo]`.
    e_sup: Option<Medida>,
    /// `A` de cada lado do arremate (esquerdo, direito, superior): o do tamponamento do lado,
    /// senão o padrão.
    a: [Medida; 3],
}

/// Gera o arremate de todos os trechos. Roda depois dos tamponamentos.
pub(crate) fn arremates(construcoes: &mut [Construcao<'_>], receita: &Receita) {
    let vizinhos: Vec<Vizinho> = construcoes
        .iter()
        .map(|c| Vizinho {
            m: c.m,
            avanco_correr: c.avanco_frontal,
        })
        .collect();
    for c in construcoes.iter_mut() {
        c.arremate(&vizinhos, receita);
    }
}

/// A espessura de um material de chapa do catálogo, para a regra de recusa do modelo (que vê só a
/// receita): `None` se o material não existe ou não é chapa.
fn espessura_de_chapa(catalogo: &dyn Catalogo) -> impl Fn(Id<Material>) -> Option<Medida> + '_ {
    move |id| dados_chapa(catalogo, id).map(|(e, _)| e)
}

/// A espessura da chapa de tamponamento do lado `lado` do trecho `i`, se ela sai (a regra do
/// modelo não recusa e o material é chapa); senão `None`.
fn espessura_do_tamponamento(
    catalogo: &dyn crate::catalogo::Catalogo,
    receita: &Receita,
    i: usize,
    lado: LadoDoTamponamento,
) -> Option<Medida> {
    let trecho = receita.trechos.get(i)?;
    let tamp = trecho.acabamentos.do_lado(lado)?;
    if recusa_do_tamponamento(receita, i, lado).is_some() {
        return None;
    }
    espessura(
        catalogo,
        "acabamentos.tamponamento.material",
        tamponamento::material_de(trecho.caixa.material_frente, &tamp),
    )
    .ok()
}

/// As faces de fora do trecho `i` e o `A` de cada lado do arremate.
fn faces(
    catalogo: &dyn crate::catalogo::Catalogo,
    receita: &Receita,
    i: usize,
    m: &Medidas,
    avanco_correr: Medida,
) -> Faces {
    let trecho = &receita.trechos[i];
    let e_esq = espessura_do_tamponamento(catalogo, receita, i, LadoDoTamponamento::Esquerdo);
    let e_dir = espessura_do_tamponamento(catalogo, receita, i, LadoDoTamponamento::Direito);
    let e_sup = espessura_do_tamponamento(catalogo, receita, i, LadoDoTamponamento::Superior);
    let e_inf = espessura_do_tamponamento(catalogo, receita, i, LadoDoTamponamento::Inferior);
    let suspenso = matches!(trecho.caixa.base, Base::Suspenso);
    // O avanço de um lado é o do tamponamento só se ele sai (a espessura existe); senão o padrão.
    let a_de =
        |lado: LadoDoTamponamento, e: Option<Medida>| match (trecho.acabamentos.do_lado(lado), e) {
            (Some(tamp), Some(_)) => tamponamento::avanco(&tamp, m, avanco_correr),
            _ => arredondar(m.efr + mm(2) + avanco_correr),
        };
    Faces {
        o_esq: Medida::ZERO - e_esq.unwrap_or(Medida::ZERO),
        o_dir: m.l + e_dir.unwrap_or(Medida::ZERO),
        chao: match (suspenso, e_inf) {
            (true, Some(e)) => Medida::ZERO - e,
            _ => Medida::ZERO,
        },
        topo: m.zb + m.a + e_sup.unwrap_or(Medida::ZERO),
        e_sup,
        a: [
            a_de(LadoDoTamponamento::Esquerdo, e_esq),
            a_de(LadoDoTamponamento::Direito, e_dir),
            a_de(LadoDoTamponamento::Superior, e_sup),
        ],
    }
}

/// A sobra e o retorno de um arremate, com o padrão quando não dados.
fn sobra_do(arremate: &Arremate) -> Medida {
    arredondar(arremate.sobra.unwrap_or(SOBRA_PADRAO_DO_ARREMATE))
}

fn retorno_do(arremate: &Arremate) -> Medida {
    arredondar(arremate.retorno.unwrap_or(RETORNO_PADRAO_DO_ARREMATE))
}

/// A largura da peça da frente de um arremate: a folga mais a sobra (que só vai nela).
fn largura_do(arremate: &Arremate) -> Medida {
    arredondar(arremate.folga) + sobra_do(arremate)
}

/// O material do arremate: o dele, ou o da frente do trecho.
fn material_do(frente: Id<Material>, arremate: &Arremate) -> Id<Material> {
    arremate.material.unwrap_or(frente)
}

/// A emenda de canto de um trecho: o lado de canto dele (0 esquerdo, 1 direito) e quanto a ponta
/// estende (`R − A_P`, negativo encurta).
type Emenda = Option<(usize, Medida)>;

impl Construcao<'_> {
    fn arremate(&mut self, vizinhos: &[Vizinho], receita: &Receita) {
        let trecho = self.trecho;
        if trecho.acabamentos.arremate.iter().all(Option::is_none) {
            return;
        }
        let i = usize::from(self.indice);
        let caixa = &trecho.caixa;
        let m = self.m;
        let suspenso = matches!(caixa.base, Base::Suspenso);
        let letra = nome_do_trecho(i);
        let fita = caixa.material_fita_frente;
        let (indice, raiz) = (self.indice, trecho.interior.no);
        let chave_de = |lado: LadoDoArremate, parte: u16| {
            Chave::no_trecho(
                indice,
                raiz,
                Papel::Fechamento,
                lado.indice() as u16 * 2 + parte,
            )
        };

        // A espessura de cada lado que sai; `None` se não há, se não sai ou se o material não serve.
        let mut e_do: [Option<Medida>; 3] = [None; 3];
        for lado in LadoDoArremate::TODOS {
            let Some(arremate) = trecho.acabamentos.arremate_do_lado(lado) else {
                continue;
            };
            if let Some(recusa) =
                recusa_do_arremate(receita, i, lado, &espessura_de_chapa(self.catalogo))
            {
                self.pendencia(
                    CodigoPendencia::ReceitaEmConflito,
                    Some(chave_de(lado, 0)),
                    format!("{recusa}; a régua não foi gerada"),
                );
                continue;
            }
            let material = material_do(caixa.material_frente, &arremate);
            match espessura(self.catalogo, "acabamentos.arremate.material", material) {
                Ok(e) => e_do[lado.indice()] = Some(e),
                Err(_) => self.pendencia(
                    CodigoPendencia::ItemAusente,
                    Some(chave_de(lado, 0)),
                    format!(
                        "o material do arremate {} do trecho {letra} não é uma chapa do projeto; não foi gerado",
                        lado.descricao()
                    ),
                ),
            }
        }

        let f = faces(self.catalogo, receita, i, &m, self.avanco_frontal);
        let com_esq = e_do[LadoDoArremate::Esquerdo.indice()].is_some();
        let com_dir = e_do[LadoDoArremate::Direito.indice()].is_some();
        let com_sup = e_do[LadoDoArremate::Superior.indice()].is_some();
        let passa = lados_de_passagem(receita, i);

        // Laterais: frente e retorno.
        for lado in [LadoDoArremate::Esquerdo, LadoDoArremate::Direito] {
            let (Some(arremate), Some(e)) = (
                trecho.acabamentos.arremate_do_lado(lado),
                e_do[lado.indice()],
            ) else {
                continue;
            };
            let esquerdo = lado == LadoDoArremate::Esquerdo;
            let folga = arredondar(arremate.folga);
            let retorno = retorno_do(&arremate);
            let w = largura_do(&arremate);
            let a = f.a[lado.indice()];
            let material = material_do(caixa.material_frente, &arremate);
            let (x_frente, x_retorno, orientacao_retorno, dentro) = if esquerdo {
                (
                    (f.o_esq - w, f.o_esq),
                    (f.o_esq - e, f.o_esq),
                    ORIENTACAO_RETORNO_ESQUERDO,
                    Direcao::MAIS_X,
                )
            } else {
                (
                    (f.o_dir, f.o_dir + w),
                    (f.o_dir, f.o_dir + e),
                    ORIENTACAO_RETORNO_DIREITO,
                    Direcao::MENOS_X,
                )
            };
            // Fita: a de dentro (a que encosta no móvel), a de cima sem superior, a de baixo no
            // suspenso.
            let mut faces_frente = vec![dentro];
            if !com_sup {
                faces_frente.push(Direcao::MAIS_Z);
            }
            if suspenso {
                faces_frente.push(Direcao::MENOS_Z);
            }
            self.nova_peca(
                chave_de(lado, 0),
                material,
                (
                    x_frente,
                    (Medida::ZERO - a, Medida::ZERO - a + e),
                    (f.chao, f.topo),
                ),
                ORIENTACAO_FRENTE_LATERAL,
                Fita::Faces(faces_frente, fita),
                Eixo::Z,
            );
            // O retorno só sai se cabe entre o móvel e a parede (folga ≥ espessura) e se é pedido.
            if retorno > Medida::ZERO && folga >= e {
                self.nova_peca(
                    chave_de(lado, 1),
                    material,
                    (
                        x_retorno,
                        (Medida::ZERO - a + e, Medida::ZERO - a + e + retorno),
                        (f.chao, f.topo),
                    ),
                    orientacao_retorno,
                    Fita::Nenhuma,
                    Eixo::Z,
                );
            }
        }

        // Superior: frente e retorno, com a emenda de canto na ponta que a tiver.
        let Some(sup) = trecho
            .acabamentos
            .arremate_do_lado(LadoDoArremate::Superior)
        else {
            return;
        };
        let Some(e) = e_do[LadoDoArremate::Superior.indice()] else {
            return;
        };
        if !com_sup {
            return;
        }
        let folga = arredondar(sup.folga);
        let retorno = retorno_do(&sup);
        let a = f.a[LadoDoArremate::Superior.indice()];
        let material = material_do(caixa.material_frente, &sup);
        let w_sup = largura_do(&sup);
        let emenda = self.emenda_do_arremate(receita, vizinhos, i, &f, w_sup);
        let ponta_emendada = |lado_x: usize| matches!(emenda, Some((l, _)) if l == lado_x);
        let estende = |lado_x: usize| match emenda {
            Some((l, d)) if l == lado_x => d,
            _ => Medida::ZERO,
        };
        // A frente: vai até o arremate lateral de cada lado (a sobra incluída), ou até o móvel; a
        // ponta de canto estendida pela emenda vai até a frente de quem passa.
        let x_esq_frente = if ponta_emendada(0) {
            f.o_esq - estende(0)
        } else {
            match trecho
                .acabamentos
                .arremate_do_lado(LadoDoArremate::Esquerdo)
            {
                Some(arr) if com_esq => f.o_esq - largura_do(&arr),
                _ => f.o_esq,
            }
        };
        let x_dir_frente = if ponta_emendada(1) {
            f.o_dir + estende(1)
        } else {
            match trecho.acabamentos.arremate_do_lado(LadoDoArremate::Direito) {
                Some(arr) if com_dir => f.o_dir + largura_do(&arr),
                _ => f.o_dir,
            }
        };
        // O retorno vai só do móvel (sem sobra), com a mesma ponta de canto da emenda.
        let x_esq_retorno = f.o_esq - estende(0);
        let x_dir_retorno = f.o_dir + estende(1);
        // Fita: a de baixo quando não há tamponamento superior; cada ponta (±X) sem arremate
        // lateral, salvo a ponta de canto de quem passa (encosta na parede) e a ponta emendada.
        let mut faces_frente = Vec::new();
        if f.e_sup.is_none() {
            faces_frente.push(Direcao::MENOS_Z);
        }
        if !com_esq && !passa[0] && !ponta_emendada(0) {
            faces_frente.push(Direcao::MENOS_X);
        }
        if !com_dir && !passa[1] && !ponta_emendada(1) {
            faces_frente.push(Direcao::MAIS_X);
        }
        self.nova_peca(
            chave_de(LadoDoArremate::Superior, 0),
            material,
            (
                (x_esq_frente, x_dir_frente),
                (Medida::ZERO - a, Medida::ZERO - a + e),
                (f.topo, f.topo + w_sup),
            ),
            ori::PAINEL_FRONTAL,
            Fita::Faces(faces_frente, fita),
            Eixo::X,
        );
        if retorno > Medida::ZERO && folga >= e {
            self.nova_peca(
                chave_de(LadoDoArremate::Superior, 1),
                material,
                (
                    (x_esq_retorno, x_dir_retorno),
                    (Medida::ZERO - a + e, Medida::ZERO - a + e + retorno),
                    (f.topo, f.topo + e),
                ),
                ori::DEITADA,
                Fita::Nenhuma,
                Eixo::X,
            );
        }
    }

    /// A emenda deste trecho (S) no superior: vale quando S para num canto e o que passa (P) tem
    /// o alvo no superior que sai, e a frente de S cruza a faixa Z do alvo. O alvo é o tamponamento
    /// superior de P (faixa `[topo_P − e, topo_P]`, deitado), se ele sai, e o arremate superior de P
    /// (faixa `[topo_P, topo_P + w_P]`, em pé), se P tem arremate. Os dois estão no mesmo plano, então
    /// a faixa do alvo é a união deles. `w_s` é a largura da frente de S. Devolve o lado de canto de S
    /// e `R − A_P`.
    fn emenda_do_arremate(
        &self,
        receita: &Receita,
        vizinhos: &[Vizinho],
        i: usize,
        f: &Faces,
        w_s: Medida,
    ) -> Emenda {
        let (k, canto): (usize, Canto) = canto::indice_do_canto_que_para(receita, i)
            .and_then(|k| receita.cantos.get(k).map(|c| (k, *c)))?;
        let p = match canto.passa {
            Passa::Primeiro => k,
            Passa::Segundo => k + 1,
        };
        let trecho_p: &Trecho = receita.trechos.get(p)?;
        let vizinho_p = vizinhos.get(p)?;
        let f_p = faces(
            self.catalogo,
            receita,
            p,
            &vizinho_p.m,
            vizinho_p.avanco_correr,
        );
        let faixa_de_p = match trecho_p
            .acabamentos
            .arremate_do_lado(LadoDoArremate::Superior)
        {
            Some(arremate_p) => {
                let recusa = recusa_do_arremate(
                    receita,
                    p,
                    LadoDoArremate::Superior,
                    &espessura_de_chapa(self.catalogo),
                );
                if recusa.is_some() {
                    return None;
                }
                // A régua de P só é alvo se sai (o material é chapa).
                espessura(
                    self.catalogo,
                    "acabamentos.arremate.material",
                    material_do(trecho_p.caixa.material_frente, &arremate_p),
                )
                .ok()?;
                // Com o tamponamento superior de P, a faixa começa nele (ele fica abaixo do topo).
                (
                    f_p.topo - f_p.e_sup.unwrap_or(Medida::ZERO),
                    f_p.topo + largura_do(&arremate_p),
                )
            }
            // Sem arremate superior, o alvo é o tamponamento superior de P, se ele sai.
            None => (f_p.topo - f_p.e_sup?, f_p.topo),
        };
        if !tamponamento::cruzam((f.topo, f.topo + w_s), faixa_de_p) {
            return None;
        }
        let lado_x = lados_de_canto(receita, i).iter().position(|&b| b)?;
        let regua = arredondar(canto.regua_efetiva());
        Some((lado_x, regua - f_p.a[LadoDoArremate::Superior.indice()]))
    }
}
