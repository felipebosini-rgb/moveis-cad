//! Frentes: portas, par de portas, basculante e frente fixa; e a caixa que uma frente ocupa.
//!
//! **Onde a frente termina em cada lado** (folgas do padrão construtivo):
//!
//! | Lado fechado por | Sobreposição total | Meia | Embutida |
//! | --- | --- | --- | --- |
//! | Peça externa (lateral, base, tampo, travessa) | face de fora − `borda_externa` | meio da peça − metade de `entre_portas` | face do vão − `borda_externa` |
//! | Divisória | meio da divisória − metade de `entre_portas` | idem | face do vão − `borda_externa` |
//!
//! Sem tampo, o lado de cima é o topo das laterais. Frente sobreposta fica em `y` de
//! −espessura a 0; embutida, de 0 a +espessura (rente à frente da caixa). O par de portas
//! divide a largura em duas com `entre_portas` no meio (sobra do arredondamento na da
//! direita). A frente que cobre exatamente um vão com gaveteiro não vira porta: empresta a
//! sobreposição e o puxador às frentes de gaveta (decisão do programador).

use modelo::{Chave, Frente, LadoPorta, Medida, Papel, Sobreposicao, Tamanho, TipoFrente};

use crate::geometria::{Aabb, Eixo};
use crate::medidas::{dividir, meio, metade, mm};
use crate::motor::construcao::{Construcao, Fita};
use crate::motor::intencao::{AlvoPuxador, Intencao, LadoDobradica};
use crate::motor::interior::{Limite, VaoGeo};
use crate::motor::orientacoes as ori;
use crate::pendencia::CodigoPendencia;

/// Caixa ocupada por uma frente (x, y, z).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CaixaFrente {
    pub x: (Medida, Medida),
    pub y: (Medida, Medida),
    pub z: (Medida, Medida),
}

impl CaixaFrente {
    pub(crate) fn aabb(&self) -> Aabb {
        Aabb::de_faixas(self.x, self.y, self.z)
    }
}

impl Construcao<'_> {
    /// Onde a frente termina num lado. `face_vao` é a face do vão desse lado; `sinal` é −1
    /// no lado de menor coordenada (esquerda, baixo) e +1 no outro.
    fn borda_frente(
        &self,
        face_vao: Medida,
        lim: &Limite,
        sinal: i32,
        sob: Sobreposicao,
    ) -> Medida {
        let f = self.receita.padrao.folgas;
        let meia_folga = metade(f.entre_portas);
        match (sob, lim.externo) {
            (Sobreposicao::Embutida, _) => face_vao - f.borda_externa * sinal,
            (Sobreposicao::Total, true) => lim.referencia - f.borda_externa * sinal,
            (Sobreposicao::Meia, true) => meio(lim.referencia, face_vao) - meia_folga * sinal,
            (_, false) => lim.referencia - meia_folga * sinal,
        }
    }

    /// A caixa da frente que cobre os vãos dados.
    pub(crate) fn caixa_da_frente(
        &self,
        vaos: &[&VaoGeo],
        sob: Sobreposicao,
    ) -> Option<CaixaFrente> {
        let esq = vaos.iter().min_by_key(|v| v.x.0)?;
        let dir = vaos.iter().max_by_key(|v| v.x.1)?;
        let baixo = vaos.iter().min_by_key(|v| v.z.0)?;
        let cima = vaos.iter().max_by_key(|v| v.z.1)?;
        let efr = self.m.efr;
        Some(CaixaFrente {
            x: (
                self.borda_frente(esq.x.0, &esq.esq, -1, sob),
                self.borda_frente(dir.x.1, &dir.dir, 1, sob),
            ),
            y: if sob == Sobreposicao::Embutida {
                (mm(0), efr)
            } else {
                (-efr, mm(0))
            },
            z: (
                self.borda_frente(baixo.z.0, &baixo.baixo, -1, sob),
                self.borda_frente(cima.z.1, &cima.cima, 1, sob),
            ),
        })
    }

    pub(crate) fn frentes(&mut self) {
        let r = self.receita;
        for (i, f) in r.frentes.iter().enumerate() {
            if self.emprestimos.values().any(|j| *j == i) {
                continue;
            }
            let chave_frente = Chave::nova(f.no, Papel::Porta, 0);
            if f.cobre.is_empty() {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave_frente),
                    "a frente não cobre nenhum vão".into(),
                );
                continue;
            }
            if f.cobre.iter().any(|n| self.com_gaveteiro.contains(n)) {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave_frente),
                    "a frente cobre um vão com gaveteiro junto com outros vãos; não foi gerada"
                        .into(),
                );
                continue;
            }
            let vaos: Option<Vec<VaoGeo>> =
                f.cobre.iter().map(|n| self.vaos.get(n).cloned()).collect();
            let Some(vaos) = vaos else {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave_frente),
                    "a frente cobre um vão que não foi gerado".into(),
                );
                continue;
            };
            let refs: Vec<&VaoGeo> = vaos.iter().collect();
            let Some(cf) = self.caixa_da_frente(&refs, f.sobreposicao) else {
                continue;
            };
            let lim = LimitesFrente::de(&refs);
            match f.tipo {
                TipoFrente::Aberto => {}
                TipoFrente::Fixa => {
                    self.nova_peca(
                        Chave::nova(f.no, Papel::FrenteFixa, 0),
                        r.caixa.material_frente,
                        cf.aabb(),
                        ori::FRENTE,
                        Fita::Regra(r.padrao.fita.frentes, r.caixa.material_fita_frente),
                        Eixo::Z,
                    );
                }
                TipoFrente::Porta { lado } => {
                    let l = match lado {
                        LadoPorta::Esquerda => LadoDobradica::Esquerda,
                        LadoPorta::Direita => LadoDobradica::Direita,
                    };
                    self.porta(f, 0, cf, l, &lim);
                }
                TipoFrente::Basculante => self.porta(f, 0, cf, LadoDobradica::Cima, &lim),
                TipoFrente::ParDePortas => {
                    let gap = r.padrao.folgas.entre_portas;
                    let larguras = dividir(
                        cf.x.1 - cf.x.0 - gap,
                        &[Tamanho::Proporcao(1), Tamanho::Proporcao(1)],
                    );
                    let w0 = larguras.first().copied().unwrap_or(mm(0));
                    let esq = CaixaFrente {
                        x: (cf.x.0, cf.x.0 + w0),
                        ..cf
                    };
                    let dir = CaixaFrente {
                        x: (cf.x.0 + w0 + gap, cf.x.1),
                        ..cf
                    };
                    self.porta(f, 0, esq, LadoDobradica::Esquerda, &lim);
                    self.porta(f, 1, dir, LadoDobradica::Direita, &lim);
                }
            }
        }
    }

    fn porta(
        &mut self,
        f: &Frente,
        indice: u16,
        cf: CaixaFrente,
        lado: LadoDobradica,
        lim: &LimitesFrente,
    ) {
        let r = self.receita;
        let chave = Chave::nova(f.no, Papel::Porta, indice);
        let ok = self.nova_peca(
            chave.clone(),
            r.caixa.material_frente,
            cf.aabb(),
            ori::FRENTE,
            Fita::Regra(r.padrao.fita.frentes, r.caixa.material_fita_frente),
            Eixo::Z,
        );
        if !ok {
            return;
        }
        if let Some(item) = f.dobradica {
            let lado_lim = match lado {
                LadoDobradica::Esquerda => &lim.esq,
                LadoDobradica::Direita => &lim.dir,
                LadoDobradica::Cima => &lim.cima,
            };
            match lado_lim.first() {
                Some(a) => self.intencoes.push(Intencao::Dobradica {
                    lateral: a.clone(),
                    porta: chave.clone(),
                    item,
                    sobreposicao: f.sobreposicao,
                }),
                None => self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave.clone()),
                    "não há peça do lado das dobradiças para recebê-las".into(),
                ),
            }
        }
        if let Some(item) = f.puxador {
            self.intencoes.push(Intencao::Puxador {
                frente: chave,
                item,
                alvo: AlvoPuxador::Porta {
                    dobradica: lado,
                    em_baixo: matches!(r.caixa.base, modelo::Base::Suspenso),
                },
            });
        }
    }
}

/// As chapas que fecham os lados do conjunto de vãos de uma frente.
pub(crate) struct LimitesFrente {
    pub esq: Vec<Chave>,
    pub dir: Vec<Chave>,
    pub cima: Vec<Chave>,
}

impl LimitesFrente {
    fn de(vaos: &[&VaoGeo]) -> Self {
        let esq = vaos.iter().min_by_key(|v| v.x.0);
        let dir = vaos.iter().max_by_key(|v| v.x.1);
        let cima = vaos.iter().max_by_key(|v| v.z.1);
        LimitesFrente {
            esq: esq.map(|v| v.esq.chapas.clone()).unwrap_or_default(),
            dir: dir.map(|v| v.dir.chapas.clone()).unwrap_or_default(),
            cima: cima.map(|v| v.cima.chapas.clone()).unwrap_or_default(),
        }
    }
}
