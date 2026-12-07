//! Gaveteiro: frentes de gaveta e caixa de cada gaveta.
//!
//! - **Frentes**: ocupam a mesma caixa que uma frente sobre o vão ocuparia (sobreposição
//!   total, ou a da frente que cobre o vão e empresta sobreposição e puxador; frente `Aberto`
//!   não empresta); de cima para baixo, com `entre_gavetas` entre elas e a sobra na última
//!   proporcional. Vão estreito ou baixo demais para as folgas da frente (largura ou altura
//!   da caixa da frente zero ou negativa): `MedidaImpossivel` na `FrenteGaveta` 0 e nada é
//!   gerado (nem frentes, nem caixas, nem puxadores, nem corrediças).
//! - **Caixa da gaveta** (propostas do programador, a conferir com a marcenaria):
//!   - largura externa = vão − 2 × folga lateral da corrediça (12,7 por lado);
//!   - comprimento = comprimento nominal da corrediça (o maior que cabe na profundidade
//!     interna menos a folga traseira), a partir da frente da caixa (ou de trás da frente
//!     embutida);
//!   - embaixo `recuo_baixo` acima da borda de baixo da frente, em cima `recuo_cima` abaixo
//!     da borda de cima, e sempre `folga_vao` dentro do vão; altura mínima `altura_minima`
//!     (todos de `padrao.gaveta`);
//!   - fundo da gaveta (material do fundo) pregado por baixo, do tamanho da caixa da gaveta;
//!     laterais (material da caixa) sobre ele, de ponta a ponta; contrafrente e traseira
//!     entre as laterais; fita da caixa nas bordas de `padrao.fita.pecas_gaveta` (de fábrica,
//!     só a de cima) das laterais, contrafrente e traseira;
//!   - a montagem da caixa da gaveta (parafuso ou cola) não gera ferragem no MVP.
//! - **Corrediças**: uma de cada lado, entre a peça do lado do vão e a lateral da gaveta.

use modelo::{Chave, Id, ItemFerragem, Medida, Papel, RegraFuracao, Sobreposicao, Tamanho};

use crate::geometria::Eixo;
use crate::medidas::{arredondar, dividir, mm};
use crate::motor::chaves::indice;
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::intencao::{AlvoPuxador, Intencao};
use crate::motor::interior::VaoGeo;
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;
use crate::regras::comprimento_nominal;

impl Construcao<'_> {
    pub(crate) fn gaveteiro(
        &mut self,
        no: u32,
        frentes: &[Tamanho],
        corredica: Id<ItemFerragem>,
        puxador: Option<Id<ItemFerragem>>,
        g: &VaoGeo,
    ) {
        let r = self.receita;
        let emprestada = self
            .emprestimos
            .get(&g.no)
            .and_then(|i| self.trecho.frentes.get(*i));
        let sob = emprestada.map_or(Sobreposicao::Total, |f| f.sobreposicao);
        // O puxador do gaveteiro; sem ele, o da frente que cobre exatamente este vão.
        let puxador = puxador.or_else(|| emprestada.and_then(|f| f.puxador));
        let chave0 = Chave::no_trecho(self.indice, no, Papel::FrenteGaveta, 0);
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
        // Como a `porta`: vão menor que as folgas (sobretudo com sobreposição embutida, que
        // recua das duas faces) dá faixa invertida; sem frentes, caixas, puxadores nem
        // corrediças, para nenhuma peça de gaveta atravessar a vizinha.
        if cf.x.1 <= cf.x.0 || cf.z.1 <= cf.z.0 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave0),
                format!(
                    "as frentes do gaveteiro sairiam com medida zero ou negativa ({} × {}): o \
                     vão é estreito ou baixo demais para as folgas; não foram geradas",
                    cf.x.1 - cf.x.0,
                    cf.z.1 - cf.z.0
                ),
            );
            return;
        }
        let folga = arredondar(r.padrao.folgas.entre_gavetas);
        let vaos = i32::try_from(n - 1).unwrap_or(i32::MAX);
        let disponivel = cf.z.1 - cf.z.0 - folga * vaos;
        let alturas = dividir(disponivel, frentes);
        self.conferir_so_fixas(no, frentes, disponivel, "o gaveteiro");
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
            let chave = Chave::no_trecho(self.indice, no, Papel::FrenteGaveta, indice(i));
            let ok = self.nova_peca(
                chave.clone(),
                self.trecho.caixa.material_frente,
                (cf.x, cf.y, fz),
                ori::FRENTE,
                Fita::Regra(
                    r.padrao.fita.frentes,
                    self.trecho.caixa.material_fita_frente,
                ),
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
                // Medidas de chapa em múltiplo de 0,1 mm: a folga lateral e o comprimento da
                // corrediça do cadastro entram arredondados.
                let folga_lateral = arredondar(rc.folga_lateral);
                let x = (g.x.0 + folga_lateral, g.x.1 - folga_lateral);
                let y = (y0, y0 + arredondar(comprimento));
                self.caixa_gaveta(no, i, fz, x, y, g, (corredica, g.y.1 - y0));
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
        (corredica, profundidade): (Id<ItemFerragem>, Medida),
    ) {
        let r = self.receita;
        let (e, ef) = (self.m.e, self.m.ef);
        let gv = &r.padrao.gaveta;
        let (recuo_baixo, recuo_cima, folga_vao, altura_minima) = (
            arredondar(gv.recuo_baixo),
            arredondar(gv.recuo_cima),
            arredondar(gv.folga_vao),
            arredondar(gv.altura_minima),
        );
        let z0 = (frente_z.0 + recuo_baixo).max(g.z.0 + folga_vao);
        let z1 = (frente_z.1 - recuo_cima).min(g.z.1 - folga_vao);
        // Antes de gerar qualquer peça: com `altura_minima` zero, ou menor que o fundo, a
        // altura que sobra podia só caber o fundo, que sairia sozinho (as laterais, a
        // contrafrente e a traseira, com altura zero ou negativa, seriam recusadas).
        if z1 - z0 < altura_minima || z1 - z0 <= ef {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::no_trecho(
                    self.indice,
                    no,
                    Papel::FrenteGaveta,
                    indice(i),
                )),
                format!(
                    "a frente é baixa demais para a caixa da gaveta (sobram {}; precisa de mais \
                     que {}, a espessura do fundo, e de no mínimo {})",
                    z1 - z0,
                    ef,
                    altura_minima
                ),
            );
            return;
        }
        if x.1 - x.0 <= e * 2 {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(Chave::no_trecho(
                    self.indice,
                    no,
                    Papel::FrenteGaveta,
                    indice(i),
                )),
                format!(
                    "o vão é estreito demais para a caixa da gaveta ({} de largura externa)",
                    x.1 - x.0
                ),
            );
            return;
        }
        let mat = self.trecho.caixa.material_caixa;
        let fita = Fita::Painel(
            r.padrao.fita.pecas_gaveta,
            self.trecho.caixa.material_fita_caixa,
        );
        self.nova_peca(
            Chave::no_trecho(self.indice, no, Papel::FundoGaveta, indice(i)),
            self.trecho.caixa.material_fundo,
            (x, y, (z0, z0 + ef)),
            ori::DEITADA,
            Fita::Nenhuma,
            Eixo::X,
        );
        let zl = (z0 + ef, z1);
        let le = Chave::no_trecho(self.indice, no, Papel::LateralGaveta, indice(2 * i));
        let ld = Chave::no_trecho(self.indice, no, Papel::LateralGaveta, indice(2 * i + 1));
        let ok_e = self.nova_peca(
            le.clone(),
            mat,
            ((x.0, x.0 + e), y, zl),
            ori::LATERAL_GAVETA_ESQUERDA,
            fita,
            Eixo::Y,
        );
        let ok_d = self.nova_peca(
            ld.clone(),
            mat,
            ((x.1 - e, x.1), y, zl),
            ori::LATERAL_GAVETA_DIREITA,
            fita,
            Eixo::Y,
        );
        let entre = (x.0 + e, x.1 - e);
        self.nova_peca(
            Chave::no_trecho(self.indice, no, Papel::ContrafrenteGaveta, indice(i)),
            mat,
            (entre, (y.0, y.0 + e), zl),
            ori::PAINEL_FRONTAL,
            fita,
            Eixo::X,
        );
        self.nova_peca(
            Chave::no_trecho(self.indice, no, Papel::TraseiraGaveta, indice(i)),
            mat,
            (entre, (y.1 - e, y.1), zl),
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
                    profundidade,
                });
            }
        }
    }
}
