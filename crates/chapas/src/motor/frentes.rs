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
//! sobreposição (e o puxador, se o gaveteiro não tiver um) às frentes de gaveta (decisão do
//! programador). Frente `Aberto` não empresta sobreposição nem puxador (nem gera peça): a
//! primeira frente que não seja `Aberto` sobre o vão é a que empresta. Frente em conflito
//! (sobre gaveteiro, ou sobre vão de outra frente) não é gerada: ver
//! [`conflitos`](crate::motor::conflitos).

use modelo::{Chave, Frente, LadoPorta, Medida, Papel, Sobreposicao, Tamanho, TipoFrente};

use crate::geometria::{Eixo, Faixas};
use crate::medidas::{arredondar, dividir, meio, metade, mm};
use crate::motor::canto;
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
    pub(crate) fn faixas(&self) -> Faixas {
        (self.x, self.y, self.z)
    }
}

impl Construcao<'_> {
    /// Onde a frente termina num lado. `face_vao` é a face do vão desse lado; `sinal` é −1
    /// no lado de menor coordenada (esquerda, baixo) e +1 no outro.
    ///
    /// **Arredondamento.** Toda borda sai em múltiplo de 0,1 mm, e a folga entre duas frentes
    /// vizinhas é exatamente `entre_portas` (arredondada a 0,1 mm): a borda de cima (ou da
    /// direita) de uma frente é o ponto de divisão menos meia folga, arredondado; a de baixo
    /// (ou da esquerda) da vizinha é esse mesmo valor mais a folga inteira. Com folga de
    /// 2,5 mm e divisória no meio em 407,5: 406,3 e 408,8 (a meia folga de 1,25 não entra
    /// solta em nenhuma medida).
    pub(crate) fn borda_frente(
        &self,
        face_vao: Medida,
        lim: &Limite,
        sinal: i32,
        sob: Sobreposicao,
    ) -> Medida {
        let f = self.receita.padrao.folgas;
        let folga = arredondar(f.entre_portas);
        let borda_externa = arredondar(f.borda_externa);
        // Divisão com folga no meio: `fim` da frente de baixo; a de cima começa `folga` depois.
        let dividir_em = |ponto: Medida| {
            let fim = arredondar(ponto - metade(folga));
            if sinal > 0 { fim } else { fim + folga }
        };
        match (sob, lim.externo) {
            (Sobreposicao::Embutida, _) => arredondar(face_vao) - borda_externa * sinal,
            (Sobreposicao::Total, true) => arredondar(lim.referencia) - borda_externa * sinal,
            (Sobreposicao::Meia, true) => dividir_em(meio(lim.referencia, face_vao)),
            (_, false) => dividir_em(lim.referencia),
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
        for (i, f) in self.trecho.frentes.iter().enumerate() {
            if self.emprestimos.values().any(|j| *j == i)
                || self
                    .ignorados
                    .contains(&crate::motor::conflitos::Ignorado::Frente(f.no))
            {
                continue;
            }
            // A porta de canto sai no passo do canto (`canto::portas_de_canto`), depois das
            // prateleiras de canto. Frente no canto diagonal sai no passo `portas_diagonais`.
            if f.tipo == TipoFrente::PortaDeCanto || canto::frente_no_canto_diagonal(self, f) {
                continue;
            }
            let chave_frente = Chave::no_trecho(self.indice, f.no, Papel::Porta, 0);
            if f.cobre.is_empty() {
                self.pendencia(
                    CodigoPendencia::FrenteInvalida,
                    Some(chave_frente),
                    "a frente não cobre nenhum vão".into(),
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
            if f.tipo == TipoFrente::Correr {
                self.correr(f);
                continue;
            }
            let refs: Vec<&VaoGeo> = vaos.iter().collect();
            let Some(cf) = self.caixa_da_frente(&refs, f.sobreposicao) else {
                continue;
            };
            if f.tipo != TipoFrente::Aberto && (cf.x.1 <= cf.x.0 || cf.z.1 <= cf.z.0) {
                self.pendencia(
                    CodigoPendencia::MedidaImpossivel,
                    Some(chave_frente),
                    format!(
                        "a frente sairia com medida zero ou negativa ({} × {}): o vão é estreito \
                         ou baixo demais para as folgas; não foi gerada",
                        cf.x.1 - cf.x.0,
                        cf.z.1 - cf.z.0
                    ),
                );
                continue;
            }
            let lim = LimitesFrente::de(&refs);
            match f.tipo {
                // Tratada antes (a caixa dela é a do vão das portas, não a de uma frente comum).
                TipoFrente::Aberto | TipoFrente::Correr | TipoFrente::PortaDeCanto => {}
                TipoFrente::Fixa => {
                    self.nova_peca(
                        Chave::no_trecho(self.indice, f.no, Papel::FrenteFixa, 0),
                        self.trecho.caixa.material_frente,
                        cf.faixas(),
                        ori::FRENTE,
                        Fita::Regra(
                            r.padrao.fita.frentes,
                            self.trecho.caixa.material_fita_frente,
                        ),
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
                    let gap = arredondar(r.padrao.folgas.entre_portas);
                    let larguras = dividir(
                        cf.x.1 - cf.x.0 - gap,
                        &[Tamanho::Proporcao(1), Tamanho::Proporcao(1)],
                    );
                    let w0 = larguras.first().copied().unwrap_or(mm(0));
                    if w0 <= mm(0) || cf.x.1 - (cf.x.0 + w0 + gap) <= mm(0) {
                        self.pendencia(
                            CodigoPendencia::MedidaImpossivel,
                            Some(chave_frente),
                            format!(
                                "o par de portas não cabe: {} de largura para duas portas e a \
                                 folga de {} entre elas; não foi gerado",
                                cf.x.1 - cf.x.0,
                                gap
                            ),
                        );
                        continue;
                    }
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

    pub(crate) fn porta(
        &mut self,
        f: &Frente,
        indice: u16,
        cf: CaixaFrente,
        lado: LadoDobradica,
        lim: &LimitesFrente,
    ) {
        let r = self.receita;
        let chave = Chave::no_trecho(self.indice, f.no, Papel::Porta, indice);
        let ok = self.nova_peca(
            chave.clone(),
            self.trecho.caixa.material_frente,
            cf.faixas(),
            ori::FRENTE,
            Fita::Regra(
                r.padrao.fita.frentes,
                self.trecho.caixa.material_fita_frente,
            ),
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
        if let (LadoDobradica::Cima, Some(item)) = (lado, f.pistao) {
            // Um pistão em cada lateral. Sem lateral no lado, a falta já aparece na dobradiça.
            for lateral in [lim.esq.first(), lim.dir.first()].into_iter().flatten() {
                self.intencoes.push(Intencao::Pistao {
                    lateral: lateral.clone(),
                    frente: chave.clone(),
                    item,
                });
            }
        }
        if let Some(item) = f.puxador {
            self.intencoes.push(Intencao::Puxador {
                frente: chave,
                item,
                alvo: AlvoPuxador::Porta {
                    dobradica: lado,
                    em_baixo: matches!(self.trecho.caixa.base, modelo::Base::Suspenso),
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
    pub(crate) fn de(vaos: &[&VaoGeo]) -> Self {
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
