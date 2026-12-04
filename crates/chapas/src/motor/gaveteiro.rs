//! Gaveteiro: frentes de gaveta e caixa de cada gaveta.
//!
//! - **Frentes**: ocupam a mesma caixa que uma frente sobre o vão ocuparia (sobreposição
//!   total, ou a da frente que cobre o vão e empresta sobreposição e puxador); de cima para
//!   baixo, com `entre_gavetas` entre elas e a sobra na última proporcional.
//! - **Caixa da gaveta** (propostas do programador, a conferir com a marcenaria):
//!   - largura externa = vão − 2 × folga lateral da corrediça (12,7 por lado);
//!   - comprimento = comprimento nominal da corrediça (o maior que cabe na profundidade
//!     interna menos a folga traseira), a partir da frente da caixa (ou de trás da frente
//!     embutida);
//!   - embaixo [`RECUO_BAIXO_GAVETA`] acima da borda de baixo da frente, em cima
//!     [`RECUO_CIMA_GAVETA`] abaixo da borda de cima, e sempre [`FOLGA_GAVETA_VAO`] dentro do
//!     vão; altura mínima [`ALTURA_MINIMA_GAVETA`];
//!   - fundo da gaveta (material do fundo) pregado por baixo, do tamanho da caixa da gaveta;
//!     laterais (material da caixa) sobre ele, de ponta a ponta; contrafrente e traseira
//!     entre as laterais; fita só na borda de cima das laterais, contrafrente e traseira;
//!   - a montagem da caixa da gaveta (parafuso ou cola) não gera ferragem no MVP.
//! - **Corrediças**: uma de cada lado, entre a peça do lado do vão e a lateral da gaveta.

use modelo::{Chave, Id, ItemFerragem, Medida, Papel, RegraFuracao, Sobreposicao, Tamanho};

use crate::geometria::{Aabb, Direcao, Eixo};
use crate::medidas::{dividir, mm};
use crate::motor::chaves::indice;
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::intencao::{AlvoPuxador, Intencao};
use crate::motor::interior::VaoGeo;
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;
use crate::regras::comprimento_nominal;

/// A caixa da gaveta começa este tanto acima da borda de baixo da frente.
pub const RECUO_BAIXO_GAVETA: Medida = mm(20);
/// A caixa da gaveta termina este tanto abaixo da borda de cima da frente.
pub const RECUO_CIMA_GAVETA: Medida = mm(25);
/// Distância mínima entre a caixa da gaveta e o fundo ou o topo do vão.
pub const FOLGA_GAVETA_VAO: Medida = mm(5);
/// Altura mínima da caixa da gaveta (cabe a corrediça de 45 mm sobre o fundo).
pub const ALTURA_MINIMA_GAVETA: Medida = mm(60);

const FITA_GAVETA: &[Direcao] = &[Direcao::MAIS_Z];

impl Construcao<'_> {
    pub(crate) fn gaveteiro(
        &mut self,
        no: u32,
        frentes: &[Tamanho],
        corredica: Id<ItemFerragem>,
        g: &VaoGeo,
    ) {
        let r = self.receita;
        let emprestada = self.emprestimos.get(&g.no).and_then(|i| r.frentes.get(*i));
        let sob = emprestada.map_or(Sobreposicao::Total, |f| f.sobreposicao);
        let puxador = emprestada.and_then(|f| f.puxador);
        let chave0 = Chave::nova(no, Papel::FrenteGaveta, 0);
        let n = frentes.len();
        if n == 0 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave0),
                "gaveteiro sem frentes".into(),
            );
            return;
        }
        let Some(cf) = self.caixa_da_frente(&[g], sob) else {
            return;
        };
        let folga = r.padrao.folgas.entre_gavetas;
        let vaos = i32::try_from(n - 1).unwrap_or(i32::MAX);
        let alturas = dividir(cf.z.1 - cf.z.0 - folga * vaos, frentes);
        if alturas.iter().any(|h| *h <= mm(0)) {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave0),
                "as frentes do gaveteiro não cabem no vão".into(),
            );
            return;
        }

        let regra = match self.catalogo.item(corredica).map(|i| &i.regra) {
            Some(RegraFuracao::CorredicaTelescopica(rc)) => Some(*rc),
            Some(_) => {
                self.pendencia(
                    CodigoPendencia::RegraErrada,
                    Some(chave0.clone()),
                    "o item de corrediça do gaveteiro não tem regra de corrediça telescópica; \
                     as caixas das gavetas não foram geradas"
                        .into(),
                );
                None
            }
            None => {
                self.pendencia(
                    CodigoPendencia::ItemAusente,
                    Some(chave0.clone()),
                    "a corrediça do gaveteiro não está no catálogo do projeto; as caixas das \
                     gavetas não foram geradas"
                        .into(),
                );
                None
            }
        };
        let y0 = if sob == Sobreposicao::Embutida {
            self.m.efr
        } else {
            mm(0)
        };
        let nominal = regra.and_then(|rc| {
            let n = comprimento_nominal(&rc, g.y.1 - y0);
            if n.is_none() {
                self.pendencia(
                    CodigoPendencia::CorredicaNaoCabe,
                    Some(chave0.clone()),
                    format!(
                        "nenhuma corrediça de {} a {} cabe na profundidade interna de {}",
                        rc.comprimento_minimo,
                        rc.comprimento_maximo,
                        g.y.1 - y0
                    ),
                );
            }
            n.map(|n| (rc, n))
        });

        let mut topo = cf.z.1;
        for (i, h) in alturas.into_iter().enumerate() {
            let fz = (topo - h, topo);
            topo = topo - h - folga;
            let chave = Chave::nova(no, Papel::FrenteGaveta, indice(i));
            let ok = self.nova_peca(
                chave.clone(),
                r.caixa.material_frente,
                Aabb::de_faixas(cf.x, cf.y, fz),
                ori::FRENTE,
                Fita::Regra(r.padrao.fita.frentes, r.caixa.material_fita_frente),
                Eixo::Z,
            );
            if ok && let Some(item) = puxador {
                self.intencoes.push(Intencao::Puxador {
                    frente: chave,
                    item,
                    alvo: AlvoPuxador::Centro,
                });
            }
            if let Some((rc, comprimento)) = nominal {
                let x = (g.x.0 + rc.folga_lateral, g.x.1 - rc.folga_lateral);
                self.caixa_gaveta(no, i, fz, x, (y0, y0 + comprimento), g, corredica);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn caixa_gaveta(
        &mut self,
        no: u32,
        i: usize,
        frente_z: (Medida, Medida),
        x: (Medida, Medida),
        y: (Medida, Medida),
        g: &VaoGeo,
        corredica: Id<ItemFerragem>,
    ) {
        let r = self.receita;
        let (e, ef) = (self.m.e, self.m.ef);
        let z0 = (frente_z.0 + RECUO_BAIXO_GAVETA).max(g.z.0 + FOLGA_GAVETA_VAO);
        let z1 = (frente_z.1 - RECUO_CIMA_GAVETA).min(g.z.1 - FOLGA_GAVETA_VAO);
        if z1 - z0 < ALTURA_MINIMA_GAVETA {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::nova(no, Papel::FrenteGaveta, indice(i))),
                format!(
                    "a frente é baixa demais para a caixa da gaveta (sobram {}; mínimo {})",
                    z1 - z0,
                    ALTURA_MINIMA_GAVETA
                ),
            );
            return;
        }
        if x.1 - x.0 <= e * 2 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::nova(no, Papel::FrenteGaveta, indice(i))),
                format!(
                    "o vão é estreito demais para a caixa da gaveta ({} de largura externa)",
                    x.1 - x.0
                ),
            );
            return;
        }
        let mat = r.caixa.material_caixa;
        let fita = Fita::Em(FITA_GAVETA, r.caixa.material_fita_caixa);
        self.nova_peca(
            Chave::nova(no, Papel::FundoGaveta, indice(i)),
            r.caixa.material_fundo,
            Aabb::de_faixas(x, y, (z0, z0 + ef)),
            ori::DEITADA,
            Fita::Nenhuma,
            Eixo::X,
        );
        let zl = (z0 + ef, z1);
        let le = Chave::nova(no, Papel::LateralGaveta, indice(2 * i));
        let ld = Chave::nova(no, Papel::LateralGaveta, indice(2 * i + 1));
        let ok_e = self.nova_peca(
            le.clone(),
            mat,
            Aabb::de_faixas((x.0, x.0 + e), y, zl),
            ori::LATERAL_GAVETA_ESQUERDA,
            fita,
            Eixo::Y,
        );
        let ok_d = self.nova_peca(
            ld.clone(),
            mat,
            Aabb::de_faixas((x.1 - e, x.1), y, zl),
            ori::LATERAL_GAVETA_DIREITA,
            fita,
            Eixo::Y,
        );
        let entre = (x.0 + e, x.1 - e);
        self.nova_peca(
            Chave::nova(no, Papel::ContrafrenteGaveta, indice(i)),
            mat,
            Aabb::de_faixas(entre, (y.0, y.0 + e), zl),
            ori::PAINEL_FRONTAL,
            fita,
            Eixo::X,
        );
        self.nova_peca(
            Chave::nova(no, Papel::TraseiraGaveta, indice(i)),
            mat,
            Aabb::de_faixas(entre, (y.1 - e, y.1), zl),
            ori::PAINEL_FRONTAL,
            fita,
            Eixo::X,
        );
        for (ok, lado, gaveta) in [(ok_e, &g.esq, le), (ok_d, &g.dir, ld)] {
            if let (true, Some(a)) = (ok, lado.chapas.first()) {
                self.intencoes.push(Intencao::Corredica {
                    lateral: a.clone(),
                    gaveta,
                    item: corredica,
                    comprimento: y.1 - y.0,
                });
            }
        }
    }
}
