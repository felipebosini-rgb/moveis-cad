//! Passo 1 do cálculo: a receita gera as chapas da caixa, do interior e das frentes, cada uma
//! com sua chave estável, e as intenções de ferragem.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{
    Base, BordasComFita, Chapa, Chave, Conteudo, Fitas, Fundo, Id, Item, Material, Medida, Movel,
    Origem, Receita, Vao, Veio,
};

use crate::catalogo::{Catalogo, dados_chapa};
use crate::geometria::{Aabb, ChapaNoEspaco, Direcao, Eixo, Orientacao};
use crate::medidas::{arredondar, metade, mm};
use crate::motor::ErroGeracao;
use crate::motor::intencao::Intencao;
use crate::motor::interior::VaoGeo;
use crate::pendencia::{CodigoPendencia, Pendencia};

/// O fundo entra no rasgo a profundidade do rasgo menos esta folga, para não bater no fundo
/// do rasgo (proposta do programador: 1 mm).
pub const FOLGA_FUNDO_NO_RASGO: Medida = mm(1);

/// Recuo do rodapé de encaixe dos pés a partir da frente da caixa (proposta do programador:
/// 50 mm). A altura do rodapé é a altura dos pés e a largura é a da caixa.
pub const RECUO_RODAPE_PES: Medida = mm(50);

/// Chapa gerada e o que o motor precisa lembrar dela.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Peca {
    pub chapa: Chapa,
    pub orientacao: Orientacao,
    /// Eixo do móvel em que corre o veio padrão.
    pub eixo_veio: Eixo,
}

/// Medidas da caixa já arredondadas a 0,1 mm.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Medidas {
    pub l: Medida,
    pub a: Medida,
    pub p: Medida,
    /// Espessuras da caixa, do fundo e das frentes.
    pub e: Medida,
    pub ef: Medida,
    pub efr: Medida,
    /// Altura da base (pés ou rodapé): `z` em que a caixa começa.
    pub zb: Medida,
    /// Profundidade das peças da caixa (sem o fundo sobreposto).
    pub pc: Medida,
    /// Face da frente do fundo: profundidade interna.
    pub yf: Medida,
}

/// Como as bordas de uma peça recebem fita.
#[derive(Clone, Copy)]
pub(crate) enum Fita {
    Regra(BordasComFita, Option<Id<Material>>),
    /// Só as bordas cujas normais apontam nestas direções do móvel.
    Em(&'static [Direcao], Option<Id<Material>>),
    Nenhuma,
}

pub(crate) struct Construcao<'a> {
    pub movel: Id<Movel>,
    pub receita: &'a Receita,
    pub catalogo: &'a dyn Catalogo,
    pub m: Medidas,
    pub pecas: BTreeMap<Chave, Peca>,
    pub vaos: BTreeMap<u32, VaoGeo>,
    pub intencoes: Vec<Intencao>,
    pub pendencias: Vec<Pendencia>,
    /// Vão com gaveteiro → índice da frente que empresta sobreposição e puxador a ele.
    pub emprestimos: BTreeMap<u32, usize>,
    pub com_gaveteiro: BTreeSet<u32>,
    /// Vãos cobertos por frente embutida: o interior deles recua a espessura da frente.
    pub embutidas: BTreeSet<u32>,
}

fn espessura(
    c: &dyn Catalogo,
    campo: &'static str,
    id: Id<Material>,
) -> Result<Medida, ErroGeracao> {
    if c.material(id).is_none() {
        return Err(ErroGeracao::MaterialAusente {
            campo,
            material: id,
        });
    }
    let (e, _) = dados_chapa(c, id).ok_or(ErroGeracao::MaterialNaoEChapa {
        campo,
        material: id,
    })?;
    if e <= Medida::ZERO || !e.e_multiplo_de_decimo() {
        return Err(ErroGeracao::EspessuraInvalida {
            campo,
            espessura: e,
        });
    }
    Ok(e)
}

impl Medidas {
    fn de(r: &Receita, c: &dyn Catalogo) -> Result<Self, ErroGeracao> {
        let cx = &r.caixa;
        let e = espessura(c, "caixa.material_caixa", cx.material_caixa)?;
        let ef = espessura(c, "caixa.material_fundo", cx.material_fundo)?;
        let efr = espessura(c, "caixa.material_frente", cx.material_frente)?;
        let p = arredondar(cx.profundidade);
        let zb = match cx.base {
            Base::Pes { altura } | Base::Rodape { altura, .. } => arredondar(altura),
            Base::Chao | Base::Suspenso => Medida::ZERO,
        };
        let (pc, yf) = match r.padrao.fundo {
            Fundo::Rasgo {
                recuo,
                folga_largura,
                ..
            } => {
                let largura_rasgo = ef + folga_largura;
                let centro = p - arredondar(recuo) - metade(largura_rasgo);
                (p, arredondar(centro - metade(ef)))
            }
            Fundo::Sobreposto => (p - ef, p - ef),
        };
        Ok(Medidas {
            l: arredondar(cx.largura),
            a: arredondar(cx.altura),
            p,
            e,
            ef,
            efr,
            zb,
            pc,
            yf,
        })
    }
}

/// Bordas que levam fita por uma regra, traduzidas pela orientação da peça: "frente" é a
/// borda com normal −Y, "traseira" a borda com normal +Y.
fn bordas_por_regra(g: &ChapaNoEspaco, regra: BordasComFita) -> Vec<modelo::Borda> {
    let borda = |d: Direcao| g.face_com_normal(d).borda();
    match regra {
        BordasComFita::Nenhuma => Vec::new(),
        BordasComFita::SoFrente => borda(Direcao::MENOS_Y).into_iter().collect(),
        BordasComFita::TodasMenosTraseira => {
            let traseira = borda(Direcao::MAIS_Y);
            modelo::Borda::TODAS
                .into_iter()
                .filter(|b| Some(*b) != traseira)
                .collect()
        }
        BordasComFita::Todas => modelo::Borda::TODAS.to_vec(),
    }
}

/// Veio padrão: ao longo do eixo `eixo_veio` do móvel, se o material tiver veio.
pub(crate) fn veio_padrao(o: &Orientacao, eixo_veio: Eixo, tem_veio: bool) -> Veio {
    if !tem_veio {
        Veio::Indiferente
    } else if o.x.eixo == eixo_veio {
        Veio::Comprimento
    } else if o.y.eixo == eixo_veio {
        Veio::Largura
    } else {
        Veio::Indiferente
    }
}

impl<'a> Construcao<'a> {
    pub(crate) fn pendencia(&mut self, codigo: CodigoPendencia, chave: Option<Chave>, msg: String) {
        let p = Pendencia::nova(codigo, chave, msg);
        if !self.pendencias.contains(&p) {
            self.pendencias.push(p);
        }
    }

    /// Cria a peça que ocupa `caixa` com a orientação dada. Medida zero ou negativa vira
    /// pendência e a peça não é gerada (devolve `false`).
    pub(crate) fn nova_peca(
        &mut self,
        chave: Chave,
        material: Id<Material>,
        caixa: Aabb,
        orientacao: Orientacao,
        fita: Fita,
        eixo_veio: Eixo,
    ) -> bool {
        if Eixo::TODOS
            .iter()
            .any(|e| caixa.extensao(*e) <= Medida::ZERO)
        {
            self.pendencia(
                CodigoPendencia::MedidaImpossivel,
                Some(chave.clone()),
                format!(
                    "a peça sairia com medida zero ou negativa ({} × {} × {}); não foi gerada",
                    caixa.extensao(Eixo::X),
                    caixa.extensao(Eixo::Y),
                    caixa.extensao(Eixo::Z)
                ),
            );
            return false;
        }
        let g = ChapaNoEspaco::em_caixa(&caixa, orientacao);
        let mut fitas = Fitas::default();
        match fita {
            Fita::Regra(regra, f) => {
                for b in bordas_por_regra(&g, regra) {
                    fitas.definir(b, f);
                }
            }
            Fita::Em(dirs, f) => {
                for d in dirs {
                    if let Some(b) = g.face_com_normal(*d).borda() {
                        fitas.definir(b, f);
                    }
                }
            }
            Fita::Nenhuma => {}
        }
        let tem_veio = dados_chapa(self.catalogo, material).is_some_and(|(_, v)| v);
        let chapa = Chapa {
            movel: self.movel,
            nome: None,
            origem: Origem::Gerada {
                chave: chave.clone(),
            },
            papel: chave.papel.clone(),
            comprimento: g.dimensoes.comprimento,
            largura: g.dimensoes.largura,
            espessura: g.dimensoes.espessura,
            material,
            veio: veio_padrao(&orientacao, eixo_veio, tem_veio),
            fitas,
            usinagens: Vec::new(),
            posicao: g.transformacao(),
            etiquetas: Vec::new(),
        };
        self.pecas.insert(
            chave,
            Peca {
                chapa,
                orientacao,
                eixo_veio,
            },
        );
        true
    }
}

fn coletar_gaveteiros(v: &Vao, saida: &mut BTreeSet<u32>) {
    match &v.conteudo {
        Conteudo::Livre(itens) => {
            if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
                saida.insert(v.no);
            }
        }
        Conteudo::Dividido { partes, .. } => {
            for (_, filho) in partes {
                coletar_gaveteiros(filho, saida);
            }
        }
    }
}

/// Passo 1: monta as peças e as intenções de ferragem a partir da receita.
pub(crate) fn construir<'a>(
    movel: Id<Movel>,
    receita: &'a Receita,
    catalogo: &'a dyn Catalogo,
) -> Result<Construcao<'a>, ErroGeracao> {
    let m = Medidas::de(receita, catalogo)?;
    let mut com_gaveteiro = BTreeSet::new();
    coletar_gaveteiros(&receita.interior, &mut com_gaveteiro);
    let mut emprestimos = BTreeMap::new();
    for (i, f) in receita.frentes.iter().enumerate() {
        if let [no] = f.cobre.as_slice()
            && com_gaveteiro.contains(no)
        {
            emprestimos.entry(*no).or_insert(i);
        }
    }
    let embutidas = receita
        .frentes
        .iter()
        .filter(|f| f.sobreposicao == modelo::Sobreposicao::Embutida)
        .flat_map(|f| f.cobre.iter().copied())
        .collect();
    let mut c = Construcao {
        movel,
        receita,
        catalogo,
        m,
        pecas: BTreeMap::new(),
        vaos: BTreeMap::new(),
        intencoes: Vec::new(),
        pendencias: Vec::new(),
        emprestimos,
        com_gaveteiro,
        embutidas,
    };
    let raiz = c.caixa();
    if let Some(g) = raiz {
        c.vao(&receita.interior, g);
    }
    c.frentes();
    Ok(c)
}
