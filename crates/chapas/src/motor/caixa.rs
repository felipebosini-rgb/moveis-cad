//! A caixa: laterais inteiras, base e tampo (ou travessas) entre elas, fundo e rodapé.
//!
//! - Laterais: altura da caixa × profundidade das peças da caixa, do chão da caixa (`zb`) ao
//!   topo.
//! - Base: entre as laterais, embaixo. Tampo inteiro ou travessas (frontal e traseira, com a
//!   largura da receita) entre as laterais, em cima; sem tampo, nada.
//! - Fundo em rasgo: centrado no rasgo (largura = espessura do fundo + folga, a `recuo` da
//!   traseira), cresce para entrar no rasgo das laterais, da base e do tampo (ou da travessa
//!   traseira) a profundidade do rasgo menos a `folga_profundidade` do rasgo (padrão). Sem tampo, o fundo vai
//!   até o topo das laterais. Fundo sobreposto: atrás de tudo, do tamanho da caixa, e as peças
//!   da caixa ficam mais rasas na espessura do fundo.
//! - Rodapé: com pés, rodapé de encaixe a `recuo_rodape` (dos pés) da frente; com rodapé
//!   recuado, no recuo da receita. Largura da caixa, altura da base, material das frentes,
//!   fita das frentes nas bordas de `padrao.fita.rodape`.
//! - Com porta de correr por fora ([`correr`](crate::motor::correr)), a base e o tampo inteiro
//!   avançam para a frente (Y negativo) o que o trilho pede; as travessas não avançam.
//! - Lateral à vista muda só a fita (regra `lateral_a_vista`). O tamponamento (chapa de
//!   acabamento por fora da caixa) não é gerado aqui: vem depois, em
//!   [`tamponamento`](crate::motor::tamponamento), e não muda estas peças.
//! - Canto aberto compatível (F2c): a lateral da ponta de canto do trecho que para não sai; no
//!   lugar entra o reforço de canto ([`canto`](crate::motor::canto)), que fecha o lado do vão
//!   da raiz e recebe as junções com a base e o tampo como a lateral faria.

use modelo::{Base, Chave, Fundo, Lado, Medida, Papel, Tampo};

use crate::geometria::Eixo;
use crate::medidas::{arredondar, mm};
use crate::motor::canto;
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::intencao::Intencao;
use crate::motor::interior::{Limite, VaoGeo};
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

impl Construcao<'_> {
    /// Gera as peças da caixa e devolve o vão interno da raiz (ou `None` se a caixa não tiver
    /// vão interno).
    pub(crate) fn caixa(&mut self) -> Option<VaoGeo> {
        let r = self.receita;
        let cx = &self.trecho.caixa;
        let pd = &r.padrao;
        let m = self.m;
        let raiz = self.trecho.interior.no;
        let ti = self.indice;
        let k = |papel: Papel| Chave::no_trecho(ti, raiz, papel, 0);
        let fita = cx.material_fita_caixa;
        let (z0, z1) = (m.zb, m.zb + m.a);
        let (l, e, pc) = (m.l, m.e, m.pc);
        let mat = cx.material_caixa;
        let fita_lateral = |vista: bool| {
            Fita::Regra(
                if vista {
                    pd.fita.lateral_a_vista
                } else {
                    pd.fita.caixa
                },
                fita,
            )
        };
        let y_caixa = (mm(0), pc);

        // Canto aberto compatível (F2c): a lateral da ponta de canto deste trecho sai e, no lugar,
        // entra o reforço de canto. Canto aberto incompatível: a lateral fica e a receita é
        // adaptada (pendência). Cego e sem canto: as laterais de sempre.
        let sem_lateral = match canto::aberto_que_para(r, usize::from(self.indice)) {
            Some((_, virada, true)) => Some(virada),
            Some((i, virada, false)) => {
                self.canto_aberto_fechado(i, virada);
                None
            }
            None => None,
        };
        let esq = if sem_lateral == Some(Lado::Direita) {
            self.reforco_de_canto(Papel::LateralEsquerda, (mm(0), e))
        } else {
            let c = k(Papel::LateralEsquerda);
            let ok = self.nova_peca(
                c.clone(),
                mat,
                ((mm(0), e), y_caixa, (z0, z1)),
                ori::LATERAL_ESQUERDA,
                fita_lateral(cx.lateral_a_vista[0]),
                Eixo::Z,
            );
            ok.then_some(c)
        };
        let dir = if sem_lateral == Some(Lado::Esquerda) {
            self.reforco_de_canto(Papel::LateralDireita, (l - e, l))
        } else {
            let c = k(Papel::LateralDireita);
            let ok = self.nova_peca(
                c.clone(),
                mat,
                ((l - e, l), y_caixa, (z0, z1)),
                ori::LATERAL_DIREITA,
                fita_lateral(cx.lateral_a_vista[1]),
                Eixo::Z,
            );
            ok.then_some(c)
        };
        let laterais: Vec<Chave> = esq.iter().chain(dir.iter()).cloned().collect();

        let entre = (e, l - e);
        let deitada = |s: &mut Self, papel: Papel, y: (_, _), z: (_, _)| {
            let chave = k(papel);
            let ok = s.nova_peca(
                chave.clone(),
                mat,
                (entre, y, z),
                ori::DEITADA,
                Fita::Regra(pd.fita.caixa, fita),
                Eixo::X,
            );
            if ok {
                // O reforço de canto (faixa Y de 0 à profundidade dele) só recebe a junção com a
                // peça que cruza essa faixa (F2c-1, D1): a travessa de trás do tampo não chega a
                // ele, e uma junção sem contato dá CH020.
                let faixa_reforco = (mm(0), s.profundidade_do_reforco());
                for a in &laterais {
                    if a.papel == Papel::ReforcoDeCanto
                        && !(y.0 < faixa_reforco.1 && faixa_reforco.0 < y.1)
                    {
                        continue;
                    }
                    s.intencoes.push(Intencao::Juncao {
                        a: a.clone(),
                        b: chave.clone(),
                    });
                }
            }
            ok.then_some(chave)
        };
        // Portas de correr por fora: o tampo (inteiro) e a base avançam para a frente (Y
        // negativo) para receber o trilho; o fundo e as laterais ficam onde estão, e as junções
        // são medidas pelo contato com as laterais (de 0 a `pc`), que não muda.
        let y_avanco = (-self.avanco_frontal, pc);
        let base = deitada(self, Papel::Base, y_avanco, (z0, z0 + e));
        let mut cima = Vec::new();
        let topo_interno = match cx.tampo {
            Tampo::Inteiro => {
                cima.extend(deitada(self, Papel::Tampo, y_avanco, (z1 - e, z1)));
                z1 - e
            }
            Tampo::Travessas { largura } => {
                let lt = crate::medidas::arredondar(largura);
                cima.extend(deitada(
                    self,
                    Papel::TravessaFrontal,
                    (mm(0), lt),
                    (z1 - e, z1),
                ));
                cima.extend(deitada(
                    self,
                    Papel::TravessaTraseira,
                    (pc - lt, pc),
                    (z1 - e, z1),
                ));
                z1 - e
            }
            Tampo::Nenhum => z1,
        };

        self.fundo(z0, z1);
        self.rodape();

        let externo = |chapas: Vec<Chave>, referencia| Limite {
            chapas,
            externo: true,
            referencia,
        };
        Some(VaoGeo {
            no: raiz,
            x: (e, l - e),
            y: (mm(0), m.yf),
            z: (z0 + e, topo_interno),
            esq: externo(esq.into_iter().collect(), mm(0)),
            dir: externo(dir.into_iter().collect(), l),
            baixo: externo(base.into_iter().collect(), z0),
            cima: externo(cima, z1),
            recuado: false,
        })
    }

    fn fundo(&mut self, z0: Medida, z1: Medida) {
        let r = self.receita;
        if matches!(r.padrao.fundo, Fundo::SemFundo) {
            return;
        }
        let m = self.m;
        let chave = Chave::no_trecho(self.indice, self.trecho.interior.no, Papel::Fundo, 0);
        let mat = self.trecho.caixa.material_fundo;
        let (l, e) = (m.l, m.e);
        let caixa = match r.padrao.fundo {
            Fundo::Rasgo {
                profundidade,
                folga_profundidade,
                ..
            } => {
                let entra = (arredondar(profundidade) - arredondar(folga_profundidade)).max(mm(0));
                let y = (m.yf, m.yf + m.ef);
                let topo = match self.trecho.caixa.tampo {
                    Tampo::Inteiro => z1 - e + entra,
                    Tampo::Travessas { largura } => {
                        let lt = crate::medidas::arredondar(largura);
                        if m.pc - lt <= y.0 && y.1 <= m.pc {
                            z1 - e + entra
                        } else {
                            self.pendencia(
                                CodigoPendencia::ReceitaAdaptada,
                                Some(chave.clone()),
                                "a travessa traseira é estreita demais para receber o rasgo do \
                                 fundo; o fundo para embaixo dela"
                                    .into(),
                            );
                            z1 - e
                        }
                    }
                    Tampo::Nenhum => z1,
                };
                ((e - entra, l - e + entra), y, (z0 + e - entra, topo))
            }
            Fundo::Sobreposto => ((mm(0), l), (m.p - m.ef, m.p), (z0, z1)),
            Fundo::SemFundo => return,
        };
        if m.yf <= mm(0) {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave),
                "a caixa é rasa demais para o fundo".into(),
            );
            return;
        }
        self.nova_peca(
            chave,
            mat,
            caixa,
            ori::PAINEL_FRONTAL,
            Fita::Nenhuma,
            Eixo::Z,
        );
    }

    fn rodape(&mut self) {
        let r = self.receita;
        let m = self.m;
        let recuo = match self.trecho.caixa.base {
            Base::Pes { recuo_rodape, .. } => arredondar(recuo_rodape),
            Base::Rodape { recuo, .. } => arredondar(recuo),
            Base::Chao | Base::Suspenso => return,
        };
        if m.zb <= mm(0) {
            return;
        }
        let chave = Chave::no_trecho(self.indice, self.trecho.interior.no, Papel::Rodape, 0);
        self.nova_peca(
            chave,
            self.trecho.caixa.material_frente,
            ((mm(0), m.l), (recuo, recuo + m.efr), (mm(0), m.zb)),
            ori::PAINEL_FRONTAL,
            Fita::Painel(r.padrao.fita.rodape, self.trecho.caixa.material_fita_frente),
            Eixo::X,
        );
    }
}
