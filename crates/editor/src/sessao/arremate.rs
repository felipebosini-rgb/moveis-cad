//! O arremate contra parede e teto na sessão (motor 13): marcar e tirar um lado, mudar a folga de
//! um lado, e a sobra, o retorno e o material comuns a todos os lados marcados do trecho. Cada
//! ação é **um passo** de desfazer ([`EdicaoDoMovel::Arremate`] e [`EdicaoDoMovel::ArremateDoTrecho`]).
//! A tela pergunta antes com [`Sessao::arremates_do_trecho`], que diz o que pode ser marcado e por
//! quê; a validação do modelo recusa de novo o que sobrar (com a mesma frase).

use chapas::geometria::caixa_envolvente;
use modelo::{
    Ambiente, Arremate, Fase, Id, LadoDoArremate, Material, Medida, Movel, recusa_do_arremate,
};

use super::Sessao;
use crate::movel::{EdicaoDoMovel, ErroEdicao, ResultadoDaEdicao};

/// A folga com que um lado novo nasce, em mm (a que a tela mostra antes de a pessoa mudar).
pub const FOLGA_PADRAO_DO_ARREMATE_MM: f64 = 30.0;

/// Um lado do trecho, como a tela o mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct EstadoDoArremate {
    pub lado: LadoDoArremate,
    /// O trecho tem o arremate nesse lado.
    pub marcado: bool,
    /// A folga do lado, se ele está marcado (`None` se não está).
    pub folga: Option<Medida>,
    /// Pode ser marcado (falso no lado que encosta no canto, no superior do canto diagonal e no
    /// superior de quem passa num canto com o que para mais alto).
    pub permitido: bool,
    /// Por que não pode ser marcado (a frase do modelo); `None` se pode.
    pub motivo: Option<String>,
}

impl Sessao {
    /// Os três lados do trecho `trecho` do móvel `movel` (esquerdo, direito, superior), com o que
    /// está marcado e o que pode ser. `None` se o móvel não tem receita ou o trecho não existe.
    pub fn arremates_do_trecho(
        &self,
        movel: Id<Movel>,
        trecho: usize,
    ) -> Option<[EstadoDoArremate; 3]> {
        let r = self.projeto.obter(movel)?.receita.as_ref()?;
        let t = r.trechos.get(trecho)?;
        let espessura_de = self.espessura_de_chapa();
        Some(LadoDoArremate::TODOS.map(|lado| {
            let recusa = recusa_do_arremate(r, trecho, lado, &espessura_de);
            let arremate = t.acabamentos.arremate_do_lado(lado);
            EstadoDoArremate {
                lado,
                marcado: arremate.is_some(),
                folga: arremate.map(|a| a.folga),
                permitido: recusa.is_none(),
                motivo: recusa.map(|x| x.to_string()),
            }
        }))
    }

    /// Marca o lado (com a folga dada, ou a padrão de 30 mm se `folga` é `None`, e a sobra, o retorno
    /// e o material comuns do trecho) ou, se ele já está marcado, tira (a folga é ignorada). Um
    /// passo de desfazer. Recusa, sem mudar nada, o lado que não pode ser marcado.
    pub fn alternar_arremate(
        &mut self,
        movel: Id<Movel>,
        trecho: usize,
        lado: LadoDoArremate,
        folga: Option<Medida>,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        let estado = self
            .arremates_do_trecho(movel, trecho)
            .ok_or(ErroEdicao::TrechoInexistente(trecho))?[lado.indice()]
        .clone();
        // O lado novo leva a sobra, o retorno e o material de um lado já marcado do trecho (o que
        // a tela mostra), para não sair com outra sobra ou outra chapa que os outros.
        let comum = self
            .projeto
            .obter(movel)
            .and_then(|m| m.receita.as_ref())
            .and_then(|r| r.trechos.get(trecho))
            .and_then(|t| t.acabamentos.primeiro_arremate_marcado());
        let arremate = if estado.marcado {
            None
        } else {
            if let Some(motivo) = estado.motivo {
                return Err(ErroEdicao::Arremate(motivo));
            }
            let folga = match folga {
                Some(f) => f,
                None => Medida::de_mm(FOLGA_PADRAO_DO_ARREMATE_MM).ok_or(ErroEdicao::Arremate(
                    "a folga padrão do arremate não cabe".into(),
                ))?,
            };
            Some(Arremate {
                folga,
                sobra: comum.and_then(|a| a.sobra),
                retorno: comum.and_then(|a| a.retorno),
                material: comum.and_then(|a| a.material),
            })
        };
        self.editar_movel(
            movel,
            EdicaoDoMovel::Arremate {
                trecho,
                lado,
                arremate,
            },
        )
    }

    /// Muda a folga de um lado marcado, em mm. A faixa (0,1 a 300 mm na lateral, 600 no superior)
    /// é a do modelo: a recusa vem da validação com a frase dele. Um passo de desfazer.
    pub fn mudar_folga_do_arremate(
        &mut self,
        movel: Id<Movel>,
        trecho: usize,
        lado: LadoDoArremate,
        folga_mm: f64,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        let atual = self
            .projeto
            .obter(movel)
            .and_then(|m| m.receita.as_ref())
            .and_then(|r| r.trechos.get(trecho))
            .and_then(|t| t.acabamentos.arremate_do_lado(lado))
            .ok_or(ErroEdicao::SemAlvo("o lado não tem arremate marcado"))?;
        let folga = Medida::de_mm(folga_mm).ok_or(ErroEdicao::Arremate(
            "a folga do arremate precisa ser um número de mm".into(),
        ))?;
        self.editar_movel(
            movel,
            EdicaoDoMovel::Arremate {
                trecho,
                lado,
                arremate: Some(Arremate { folga, ..atual }),
            },
        )
    }

    /// Muda a sobra (`None` = o padrão), o retorno (`None` = o padrão; `Some(0)` = sem retorno) e
    /// o material (`None` = o da frente) de **todos** os lados marcados do trecho, num passo de
    /// desfazer. Recusa, sem mudar nada, se nenhum lado está marcado.
    pub fn aplicar_arremate_do_trecho(
        &mut self,
        movel: Id<Movel>,
        trecho: usize,
        material: Option<Id<Material>>,
        sobra: Option<Medida>,
        retorno: Option<Medida>,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        self.editar_movel(
            movel,
            EdicaoDoMovel::ArremateDoTrecho {
                trecho,
                material,
                sobra,
                retorno,
            },
        )
    }
}

impl Sessao {
    /// A espessura de um material de chapa do projeto, para a regra de recusa do modelo (que vê só
    /// a receita): `None` se o material não existe ou não é chapa.
    fn espessura_de_chapa(&self) -> impl Fn(Id<Material>) -> Option<Medida> + '_ {
        let materiais = self.projeto.materiais();
        move |id| {
            materiais
                .obter(id)
                .filter(|m| m.e_chapa())
                .and_then(|m| m.espessura())
        }
    }

    /// Se o lado do trecho gera a régua no motor: não é recusado e o material do arremate (o dele,
    /// ou o da frente do trecho) é chapa. Sem régua (material que não é chapa), o arremate não
    /// existe para o encaixe: ele não afasta o móvel da parede.
    pub(crate) fn arremate_gera_regua(
        &self,
        movel: Id<Movel>,
        trecho: usize,
        lado: LadoDoArremate,
    ) -> bool {
        let Some(r) = self.projeto.obter(movel).and_then(|m| m.receita.as_ref()) else {
            return false;
        };
        let Some(t) = r.trechos.get(trecho) else {
            return false;
        };
        let Some(arremate) = t.acabamentos.arremate_do_lado(lado) else {
            return false;
        };
        let espessura_de = self.espessura_de_chapa();
        recusa_do_arremate(r, trecho, lado, &espessura_de).is_none()
            && espessura_de(arremate.material.unwrap_or(t.caixa.material_frente)).is_some()
    }

    /// A folga superior que o ambiente do móvel dá ao trecho: o pé-direito do ambiente menos o topo
    /// do trecho no mundo (a altura da posição mais o topo das chapas que contam na caixa do
    /// trecho, já com o tamponamento superior; a chapa do arremate não entra). Só sugere: o botão
    /// "Usar a do ambiente" aplica a sugestão como edição desfazível, e nada é gravado aqui.
    /// `None` se o superior do trecho é recusado, se o pé-direito é zero ou ausente, se o móvel
    /// está fora do prumo, se o ambiente tem forro (cômodo ligado a ele com forro que não é
    /// demolido), ou se o resultado não cabe em (0, 600] mm.
    pub fn folga_superior_pelo_ambiente(&self, movel: Id<Movel>, trecho: usize) -> Option<Medida> {
        const MAXIMA_MM: f64 = 600.0;
        let m = self.projeto.obter(movel)?;
        let ambiente: &Ambiente = self.projeto.obter(m.ambiente)?;
        if ambiente.pe_direito <= 0.0 || self.ambiente_tem_forro(m.ambiente) {
            return None;
        }
        // Sem superior no trecho (recusado, por canto diagonal ou por altura no canto), não há
        // folga a sugerir: a régua do superior não sairia.
        if let Some(r) = m.receita.as_ref()
            && recusa_do_arremate(
                r,
                trecho,
                LadoDoArremate::Superior,
                &self.espessura_de_chapa(),
            )
            .is_some()
        {
            return None;
        }
        let p = &m.posicao;
        let vertical = p.aplicar_vetor([0.0, 0.0, 1.0]);
        if vertical[0].abs() > 1e-9 || vertical[1].abs() > 1e-9 || (vertical[2] - 1.0).abs() > 1e-9
        {
            return None;
        }
        let trecho_do_chapa = u8::try_from(trecho).ok()?;
        let mut topo_local: Option<f64> = None;
        for (_, chapa) in self.projeto.chapas_do_movel(movel) {
            if !chapa.conta_na_caixa_do_movel()
                || chapa.chave().map_or(0, |k| k.trecho) != trecho_do_chapa
            {
                continue;
            }
            let Ok(c) = caixa_envolvente(chapa) else {
                continue;
            };
            let topo = c.max[2].mm();
            topo_local = Some(topo_local.map_or(topo, |t| t.max(topo)));
        }
        let topo_no_mundo = p.aplicar([0.0, 0.0, topo_local?])[2];
        let folga = ambiente.pe_direito - topo_no_mundo;
        if folga <= 0.0 || folga > MAXIMA_MM {
            return None;
        }
        Medida::de_mm(folga)
    }

    /// Se algum cômodo ligado a este ambiente tem forro que não é demolido.
    fn ambiente_tem_forro(&self, ambiente: Id<Ambiente>) -> bool {
        self.projeto.forros().iter().any(|(_, f)| {
            f.fase != Fase::Demolir
                && self
                    .projeto
                    .obter(f.comodo)
                    .is_some_and(|c| c.ambiente == Some(ambiente))
        })
    }
}
