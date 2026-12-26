//! O forro e o ponto de instalação têm de caber no pé-direito do cômodo: senão o modelo recusa o projeto, e com ele a
//! importação inteira. Ao trazer de novo, o pé-direito do pavimento pode ficar menor que o que coube ali: o do
//! arquivo baixou e a pessoa tem um forro no cômodo, ou a pessoa o baixou e o arquivo traz um forro mais alto. O
//! cômodo em que isso acontece ganha pé-direito próprio, o menor entre o do arquivo e o de antes que sirva.
//!
//! Na reimportação, o forro que o projeto já tem (o mesmo Id) fica com a altura e a espessura do projeto, e é esse o
//! topo que conta, no cômodo que o arquivo dá a ele. Exceção: se o arquivo o levou para um cômodo em que esse topo não
//! cabe (nem no pé-direito que o cômodo tem no projeto, nem no que tem no arquivo; o que não existir não conta), o forro
//! fica com a altura e a espessura do arquivo. Essa decisão é tomada aqui, uma vez, e guardada em `segue_o_arquivo`.

use std::collections::{HashMap, HashSet};

use modelo::{ApoioDoPonto, Comodo, Forro, Id, VistaProjeto};

use super::tipos::Conversao;

pub(super) struct AlturasDosComodos {
    /// Por cômodo do arquivo: o pé-direito que o arquivo dá a ele e o topo dos forros que vêm junto.
    do_arquivo: HashMap<Id<Comodo>, (f64, f64)>,
    /// Por cômodo do projeto: o pé-direito de antes e o topo do que há nele e o arquivo não traz, e dos forros que ficam
    /// com a altura e a espessura do projeto.
    do_projeto: HashMap<Id<Comodo>, (f64, f64)>,
    /// Os forros que a reimportação leva com a altura e a espessura do arquivo (a exceção do `//!`).
    segue_o_arquivo: HashSet<Id<Forro>>,
}

/// Um cômodo que ganhou pé-direito próprio, em mm.
pub(super) struct AlturaMantida {
    pub nao_serve: f64,
    pub ficou: f64,
}

/// O forro que o projeto já tem com o Id `id`, se a reimportação o traz de volta (`reimportar`).
fn do_projeto_que_volta(
    projeto: VistaProjeto<'_>,
    reimportar: bool,
    id: Id<Forro>,
) -> Option<&Forro> {
    if reimportar {
        projeto.forros().obter(id)
    } else {
        None
    }
}

impl AlturasDosComodos {
    /// Conta sobre o projeto antes da importação. Quem aplica chama antes de inserir qualquer objeto. Com `reimportar`,
    /// o forro que o projeto já tem fica com a altura e a espessura dele, salvo a exceção (ver o `//!`); sem ele, conta
    /// só o que o arquivo traz.
    pub(super) fn calcular(
        conversao: &Conversao,
        projeto: VistaProjeto<'_>,
        reimportar: bool,
    ) -> Self {
        fn juntar(topos: &mut HashMap<Id<Comodo>, f64>, comodo: Id<Comodo>, topo: f64) {
            let maior = topos.entry(comodo).or_insert(topo);
            *maior = maior.max(topo);
        }
        let topo = |f: &Forro| f.altura + f.espessura;

        let niveis: HashMap<_, _> = conversao
            .niveis
            .iter()
            .map(|(id, n)| (*id, n.pe_direito))
            .collect();
        let pes_do_arquivo: HashMap<Id<Comodo>, f64> = conversao
            .comodos
            .iter()
            .filter_map(|(id, c)| {
                let pe = c.pe_direito.or_else(|| niveis.get(&c.nivel).copied())?;
                Some((*id, pe))
            })
            .collect();

        // A exceção: o topo do projeto passa do pé-direito que o cômodo tem no projeto e do que tem no arquivo.
        let segue_o_arquivo: HashSet<Id<Forro>> = conversao
            .forros
            .iter()
            .filter(|(id, f)| {
                let Some(antes) = do_projeto_que_volta(projeto, reimportar, *id) else {
                    return false;
                };
                let topo_antes = topo(antes);
                projeto
                    .pe_direito_efetivo(f.comodo)
                    .is_none_or(|pe| topo_antes > pe)
                    && pes_do_arquivo
                        .get(&f.comodo)
                        .is_none_or(|pe| topo_antes > *pe)
            })
            .map(|(id, _)| *id)
            .collect();

        // O forro que fica com o do projeto (não é a exceção).
        let fica_o_do_projeto = |id: Id<Forro>| {
            do_projeto_que_volta(projeto, reimportar, id).filter(|_| !segue_o_arquivo.contains(&id))
        };

        let mut topos = HashMap::new();
        for (id, f) in &conversao.forros {
            let topo_do_forro = fica_o_do_projeto(*id).map_or_else(|| topo(f), topo);
            juntar(&mut topos, f.comodo, topo_do_forro);
        }
        let do_arquivo = pes_do_arquivo
            .iter()
            .map(|(id, pe)| (*id, (*pe, topos.get(id).copied().unwrap_or(0.0))))
            .collect();

        let que_vem: HashSet<Id<Forro>> = conversao.forros.iter().map(|(id, _)| *id).collect();
        let mut topos = HashMap::new();
        for (_, f) in projeto
            .forros()
            .iter()
            .filter(|(id, _)| !que_vem.contains(id))
        {
            juntar(&mut topos, f.comodo, topo(f));
        }
        // O forro que fica com o do projeto conta no cômodo que o arquivo lhe dá, não no do projeto.
        for (id, f) in &conversao.forros {
            if let Some(antes) = fica_o_do_projeto(*id) {
                juntar(&mut topos, f.comodo, topo(antes));
            }
        }
        for (_, p) in projeto.pontos().iter() {
            if let (
                ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. },
                Some(altura),
            ) = (&p.apoio, p.altura)
            {
                juntar(&mut topos, *comodo, altura);
            }
        }
        let do_projeto = topos
            .into_iter()
            .filter_map(|(id, topo)| Some((id, (projeto.pe_direito_efetivo(id)?, topo))))
            .collect();
        Self {
            do_arquivo,
            do_projeto,
            segue_o_arquivo,
        }
    }

    /// Se o forro que a reimportação traz fica com a altura e a espessura do arquivo (a exceção do `//!`).
    pub(super) fn forro_segue_o_arquivo(&self, forro: Id<Forro>) -> bool {
        self.segue_o_arquivo.contains(&forro)
    }

    /// Acerta o pé-direito do cômodo que vai ficar em `no_projeto`, com os pavimentos já trocados. `no_arquivo` é o Id
    /// dele na conversão, se ela o traz.
    pub(super) fn caber(
        &self,
        projeto: VistaProjeto<'_>,
        no_arquivo: Option<Id<Comodo>>,
        no_projeto: Id<Comodo>,
        comodo: &mut Comodo,
    ) -> Option<AlturaMantida> {
        let lados = [
            no_arquivo.and_then(|id| self.do_arquivo.get(&id)),
            self.do_projeto.get(&no_projeto),
        ];
        let topo = lados.iter().flatten().map(|(_, t)| *t).fold(0.0, f64::max);
        let nao_serve = comodo
            .pe_direito
            .or_else(|| projeto.obter(comodo.nivel).map(|n| n.pe_direito))
            .filter(|pe| topo > *pe)?;
        let ficou = lados
            .iter()
            .flatten()
            .map(|(pe, _)| *pe)
            .filter(|pe| topo <= *pe)
            .min_by(f64::total_cmp)?;
        comodo.pe_direito = Some(ficou);
        Some(AlturaMantida { nao_serve, ficou })
    }

    /// Se há no cômodo do projeto algo da pessoa que precisa caber (o que o arquivo não traz, ou um forro que fica).
    pub(super) fn tem_o_que_caber(&self, comodo: Id<Comodo>) -> bool {
        self.do_projeto.contains_key(&comodo)
    }
}
