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
//!     embutida) mais o `recuo_frontal` do gaveteiro (zero, se não houver);
//!   - embaixo `recuo_baixo` acima da borda de baixo da frente, em cima `recuo_cima` abaixo
//!     da borda de cima, e sempre `folga_vao` dentro do vão; altura mínima `altura_minima`
//!     (todos de `padrao.gaveta`);
//!   - cada medida acima, a folga entre frentes e os materiais da caixa e do fundo da gaveta
//!     podem ser sobrescritos no gaveteiro (`Item::Gaveteiro::construcao`); sem sobrescrita
//!     valem o padrão do móvel e os materiais do trecho, e o resultado é o de sempre;
//!   - fundo da gaveta (material do fundo) pregado por baixo, do tamanho da caixa da gaveta;
//!     laterais (material da caixa) sobre ele, de ponta a ponta; contrafrente e traseira
//!     entre as laterais; fita da caixa nas bordas de `padrao.fita.pecas_gaveta` (de fábrica,
//!     só a de cima) das laterais, contrafrente e traseira;
//!   - a montagem da caixa da gaveta (parafuso ou cola) não gera ferragem no MVP.
//! - **Corrediças**: uma de cada lado, entre a peça do lado do vão e a lateral da gaveta.

use modelo::{
    Chave, ConstrucaoDoGaveteiro, ConstrucaoEfetiva, Id, ItemFerragem, Material, Medida, Papel,
    RegraFuracao, Sobreposicao, Tamanho,
};

use crate::geometria::Eixo;
use crate::medidas::{arredondar, dividir, mm};
use crate::motor::ErroGeracao;
use crate::motor::chaves::indice;
use crate::motor::construcao::{Construcao, Fita, espessura};
use crate::motor::intencao::{AlvoPuxador, Intencao};
use crate::motor::interior::VaoGeo;
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;
use crate::regras::comprimento_nominal;

/// O que a caixa de cada gaveta do gaveteiro precisa: os valores finais da construção e as
/// espessuras dos materiais efetivos da caixa (`e`) e do fundo (`ef`) da gaveta.
struct Gaveta {
    c: ConstrucaoEfetiva,
    e: Medida,
    ef: Medida,
}

impl Construcao<'_> {
    pub(crate) fn gaveteiro(
        &mut self,
        no: u32,
        frentes: &[Tamanho],
        corredica: Id<ItemFerragem>,
        puxador: Option<Id<ItemFerragem>>,
        construcao: &ConstrucaoDoGaveteiro,
        g: &VaoGeo,
    ) {
        let r = self.receita;
        let ce = construcao.efetiva(&r.padrao, &self.trecho.caixa);
        let emprestada = self
            .emprestimos
            .get(&g.no)
            .and_then(|i| self.trecho.frentes.get(*i));
        // Dentro do vão das portas de correr, as frentes de gaveta ficam atrás do trilho: como
        // uma frente embutida, a partir do começo do interior recuado.
        let sob = if g.recuado {
            Sobreposicao::Embutida
        } else {
            emprestada.map_or(Sobreposicao::Total, |f| f.sobreposicao)
        };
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
        let Some(mut cf) = self.caixa_da_frente(&[g], sob) else {
            return;
        };
        if g.recuado {
            cf.y = (g.y.0, g.y.0 + self.m.efr);
        }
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
        let folga = arredondar(ce.folga_entre_frentes);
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
        // A caixa da gaveta e a corrediça começam atrás da frente embutida (se houver) e do
        // `recuo_frontal` do gaveteiro (zero sem sobrescrita).
        let y0 = if g.recuado {
            g.y.0 + self.m.efr
        } else if sob == Sobreposicao::Embutida {
            self.m.efr
        } else {
            mm(0)
        } + arredondar(ce.recuo_frontal);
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

        // As espessuras da caixa e do fundo da gaveta vêm do material efetivo dela; sem
        // sobrescrita são as do trecho, já conferidas.
        let gaveta = if nominal.is_some() {
            self.espessuras_da_gaveta(&ce, chave0.clone())
                .map(|(e, ef)| Gaveta { c: ce, e, ef })
        } else {
            None
        };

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
            if let (Some((rc, comprimento)), Some(gaveta)) = (nominal, gaveta.as_ref()) {
                // Medidas de chapa em múltiplo de 0,1 mm: a folga lateral e o comprimento da
                // corrediça do cadastro entram arredondados.
                let folga_lateral = arredondar(rc.folga_lateral);
                let x = (g.x.0 + folga_lateral, g.x.1 - folga_lateral);
                let y = (y0, y0 + arredondar(comprimento));
                self.caixa_gaveta(no, i, fz, x, y, g, (corredica, g.y.1 - y0), gaveta);
            }
        }
    }

    /// Espessuras da caixa e do fundo da gaveta pelos materiais efetivos. Material que o catálogo
    /// não tem, que não é chapa ou de espessura que o motor não aceita vira pendência na primeira
    /// frente, e as caixas das gavetas não são geradas (as frentes, sim).
    fn espessuras_da_gaveta(
        &mut self,
        ce: &ConstrucaoEfetiva,
        chave0: Chave,
    ) -> Option<(Medida, Medida)> {
        let e = self.espessura_da_gaveta(
            "construcao.material_caixa",
            ce.material_caixa,
            (self.trecho.caixa.material_caixa, self.m.e),
            &chave0,
        );
        let ef = self.espessura_da_gaveta(
            "construcao.material_fundo",
            ce.material_fundo,
            (self.trecho.caixa.material_fundo, self.m.ef),
            &chave0,
        );
        Some((e?, ef?))
    }

    fn espessura_da_gaveta(
        &mut self,
        campo: &'static str,
        material: Id<Material>,
        (do_trecho, espessura_do_trecho): (Id<Material>, Medida),
        chave0: &Chave,
    ) -> Option<Medida> {
        if material == do_trecho {
            return Some(espessura_do_trecho);
        }
        match espessura(self.catalogo, campo, material) {
            Ok(e) => Some(e),
            Err(erro) => {
                // `espessura` não devolve `NoTrecho`; se viesse, vale o erro de dentro.
                let mut de_dentro = &erro;
                while let ErroGeracao::NoTrecho { erro: interno, .. } = de_dentro {
                    de_dentro = interno;
                }
                let codigo = match de_dentro {
                    ErroGeracao::MaterialAusente { .. } | ErroGeracao::NoTrecho { .. } => {
                        CodigoPendencia::ItemAusente
                    }
                    ErroGeracao::MaterialNaoEChapa { .. } => CodigoPendencia::RegraErrada,
                    ErroGeracao::EspessuraInvalida { .. } => CodigoPendencia::MedidaImpossivel,
                };
                self.pendencia(
                    codigo,
                    Some(chave0.clone()),
                    format!("{erro}; as caixas das gavetas não foram geradas"),
                );
                None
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
        gaveta: &Gaveta,
    ) {
        let r = self.receita;
        let (e, ef) = (gaveta.e, gaveta.ef);
        let gv = &gaveta.c;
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
        let mat = gv.material_caixa;
        let fita = Fita::Painel(
            r.padrao.fita.pecas_gaveta,
            self.trecho.caixa.material_fita_caixa,
        );
        self.nova_peca(
            Chave::no_trecho(self.indice, no, Papel::FundoGaveta, indice(i)),
            gv.material_fundo,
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
            fita.clone(),
            Eixo::Y,
        );
        let ok_d = self.nova_peca(
            ld.clone(),
            mat,
            ((x.1 - e, x.1), y, zl),
            ori::LATERAL_GAVETA_DIREITA,
            fita.clone(),
            Eixo::Y,
        );
        let entre = (x.0 + e, x.1 - e);
        self.nova_peca(
            Chave::no_trecho(self.indice, no, Papel::ContrafrenteGaveta, indice(i)),
            mat,
            (entre, (y.0, y.0 + e), zl),
            ori::PAINEL_FRONTAL,
            fita.clone(),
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
