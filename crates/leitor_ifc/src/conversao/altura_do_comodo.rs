//! O forro e o ponto de instalação têm de caber no pé-direito do cômodo: senão o modelo recusa o projeto, e com ele a
//! importação inteira. Ao trazer de novo, o pé-direito do pavimento pode ficar menor que o que coube ali: o do
//! arquivo baixou e a pessoa tem um forro no cômodo, ou a pessoa o baixou e o arquivo traz um forro mais alto. O
//! cômodo em que isso acontece ganha pé-direito próprio, o menor entre o do arquivo e o de antes que sirva.
//!
//! Ao trazer de novo, o forro que o arquivo traz e que o projeto já tem (mesmo Id) fica com a espessura que fica: a do
//! projeto, se ela cabe no pé-direito que o cômodo tem no projeto (no cômodo novo, no do arquivo); se não cabe, a do
//! arquivo (ver `espacos::prender_forro` e `reimportacao::preservar_forro`). Por isso a conta usa essa espessura: o
//! topo é a altura do arquivo mais a espessura que fica, e o cômodo ganha o menor pé-direito, do arquivo ou do projeto,
//! que cabe esse topo. Com o forro novo, ou sem reimportar, a conta é a de sempre.

use std::collections::{HashMap, HashSet};

use modelo::{ApoioDoPonto, Comodo, Forro, Id, VistaProjeto};

use super::espacos::prender_forro;
use super::tipos::Conversao;

pub(super) struct AlturasDosComodos {
    /// Por cômodo do arquivo: o pé-direito que o arquivo dá a ele e o topo dos forros que vêm junto.
    do_arquivo: HashMap<Id<Comodo>, (f64, f64)>,
    /// Por cômodo do projeto: o pé-direito de antes e o topo do que há nele e o arquivo não traz (e dos forros que
    /// vêm com o mesmo Id, com a espessura que fica).
    do_projeto: HashMap<Id<Comodo>, (f64, f64)>,
}

/// Um cômodo que ganhou pé-direito próprio, em mm.
pub(super) struct AlturaMantida {
    pub nao_serve: f64,
    pub ficou: f64,
}

impl AlturasDosComodos {
    /// Conta sobre o projeto antes da importação. Quem aplica chama antes de inserir qualquer objeto. `reimportar` é
    /// `true` só ao trazer de novo: aí o forro que o projeto já tem (mesmo Id) conta com a espessura que fica.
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
        let pe_do_arquivo: HashMap<Id<Comodo>, f64> = conversao
            .comodos
            .iter()
            .filter_map(|(id, c)| {
                let pe = c.pe_direito.or_else(|| niveis.get(&c.nivel).copied())?;
                Some((*id, pe))
            })
            .collect();

        // Topo dos forros que ficam com a espessura do projeto, por cômodo que o arquivo dá a eles (o forro pode ter
        // mudado de cômodo, então não é necessariamente o do projeto).
        let mut topo_que_fica: HashMap<Id<Comodo>, f64> = HashMap::new();
        let mut topos = HashMap::new();
        for (id, f) in &conversao.forros {
            let mut t = topo(f);
            let atual = if reimportar {
                projeto.forros().obter(*id)
            } else {
                None
            };
            if let Some(atual) = atual {
                // Com `reimportar`, o forro que o projeto já tem (mesmo Id) fica com a espessura do projeto se ela cabe no
                // pé-direito que o cômodo tem no projeto (no cômodo novo, no do arquivo); se não cabe, `prender_forro` dá
                // `None` e o topo fica com a do arquivo.
                let pe = projeto
                    .pe_direito_efetivo(f.comodo)
                    .or_else(|| pe_do_arquivo.get(&f.comodo).copied());
                if let Some((altura, espessura)) =
                    pe.and_then(|pe| prender_forro(f.altura, atual.espessura, pe))
                {
                    t = altura + espessura;
                    juntar(&mut topo_que_fica, f.comodo, t);
                }
            }
            juntar(&mut topos, f.comodo, t);
        }
        let do_arquivo = pe_do_arquivo
            .iter()
            .map(|(id, pe)| (*id, (*pe, topos.get(id).copied().unwrap_or(0.0))))
            .collect();

        let que_vem: HashSet<Id<Forro>> = conversao.forros.iter().map(|(id, _)| *id).collect();
        // Os forros que o arquivo traz já estão em `topo_que_fica`, no cômodo que o arquivo dá a eles. Aqui entram só os
        // que o arquivo não traz, no cômodo do projeto.
        let mut topos = topo_que_fica;
        for (id, f) in projeto.forros().iter() {
            if !que_vem.contains(&id) {
                juntar(&mut topos, f.comodo, topo(f));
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
        }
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

    /// Se há no cômodo do projeto algo que o arquivo não traz e que precisa caber.
    pub(super) fn tem_o_que_caber(&self, comodo: Id<Comodo>) -> bool {
        self.do_projeto.contains_key(&comodo)
    }
}
