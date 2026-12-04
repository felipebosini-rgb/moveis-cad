//! Regras de validação que toda transação e toda leitura de arquivo conferem.
//!
//! O que é validado aqui é a **integridade do modelo**: referências que existem, tipos de
//! material certos, medidas não negativas, números finitos, nós da receita, chaves geradas
//! únicas. O que é **assunto de fabricação** (peça com medida zero ou menor que o mínimo,
//! furo que sai da peça, ferragem sem as duas chapas, ajuste órfão...) fica para as
//! verificações do pacote `chapas`, que avisam sem impedir a edição.
//!
//! A validação percorre o projeto inteiro a cada transação, em ordem determinística, e
//! devolve o primeiro problema encontrado.

use std::collections::{BTreeSet, HashSet};

use crate::ajuste::{Alvo, Mudanca, Valor};
use crate::catalogo::{Material, TipoMaterial};
use crate::chave::{Chave, ChaveFerragem};
use crate::erro::{Erro, TipoEsperado};
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::medida::Medida;
use crate::movel::Movel;
use crate::objeto::{IdQualquer, Objeto};
use crate::projeto::{Dados, VERSAO_FORMATO};
use crate::receita::{Base, Conteudo, Item, Receita, Tamanho, Tampo, Vao};
use crate::usinagem::{OrigemUsinagem, Usinagem};

type R = Result<(), Erro>;

pub(crate) fn validar(d: &Dados) -> R {
    if d.meta.versao_formato != VERSAO_FORMATO {
        return Err(Erro::VersaoDeFormato {
            encontrada: d.meta.versao_formato,
            esperada: VERSAO_FORMATO,
        });
    }
    let v = Validador { d };
    v.ambientes()?;
    v.paredes()?;
    v.aberturas()?;
    v.moveis()?;
    v.chapas()?;
    v.ferragens()?;
    v.malhas()?;
    v.materiais()?;
    v.desenhos()?;
    v.cenas()?;
    v.avisos()?;
    Ok(())
}

struct Validador<'a> {
    d: &'a Dados,
}

fn referencia<T: Objeto>(d: &Dados, objeto: IdQualquer, campo: &str, alvo: Id<T>) -> R {
    if T::tabela(d).contem(alvo) {
        Ok(())
    } else {
        Err(Erro::ReferenciaInexistente {
            objeto,
            campo: campo.to_owned(),
            alvo: IdQualquer::de(alvo),
        })
    }
}

fn referencias<T>(d: &Dados, objeto: IdQualquer, campo: &str, ids: &[Id<T>]) -> R
where
    T: Objeto,
{
    for (i, id) in ids.iter().enumerate() {
        referencia(d, objeto, "", *id).map_err(|e| e.prefixar_campo(&format!("{campo}[{i}]")))?;
    }
    Ok(())
}

fn material(
    d: &Dados,
    objeto: IdQualquer,
    campo: &str,
    id: Id<Material>,
    esperado: TipoEsperado,
) -> R {
    let Some(m) = d.materiais.obter(id) else {
        return referencia(d, objeto, campo, id);
    };
    let certo = match esperado {
        TipoEsperado::Chapa => m.e_chapa(),
        TipoEsperado::Fita => m.e_fita(),
    };
    if certo {
        Ok(())
    } else {
        Err(Erro::TipoDeMaterialErrado {
            objeto,
            campo: campo.to_owned(),
            material: id,
            esperado,
        })
    }
}

fn fita_opcional(d: &Dados, objeto: IdQualquer, campo: &str, id: Option<Id<Material>>) -> R {
    id.map_or(Ok(()), |id| {
        material(d, objeto, campo, id, TipoEsperado::Fita)
    })
}

fn nao_negativa(objeto: IdQualquer, campo: &str, valor: Medida) -> R {
    if valor.e_negativa() {
        Err(Erro::MedidaNegativa {
            objeto,
            campo: campo.to_owned(),
            valor,
        })
    } else {
        Ok(())
    }
}

fn finito(objeto: IdQualquer, campo: &str, valor: f64) -> R {
    if valor.is_finite() {
        Ok(())
    } else {
        Err(Erro::NumeroInvalido {
            objeto,
            campo: campo.to_owned(),
        })
    }
}

fn finitos(objeto: IdQualquer, campo: &str, valores: &[f64]) -> R {
    if valores.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(Erro::NumeroInvalido {
            objeto,
            campo: campo.to_owned(),
        })
    }
}

fn transformacao(objeto: IdQualquer, campo: &str, t: &Transformacao) -> R {
    if t.e_finita() {
        Ok(())
    } else {
        Err(Erro::NumeroInvalido {
            objeto,
            campo: campo.to_owned(),
        })
    }
}

fn usinagem(d: &Dados, objeto: IdQualquer, u: &Usinagem) -> R {
    let origem = match u {
        Usinagem::Furo {
            diametro,
            profundidade,
            origem,
            ..
        } => {
            nao_negativa(objeto, "diametro", *diametro)?;
            nao_negativa(objeto, "profundidade", *profundidade)?;
            origem
        }
        Usinagem::Rasgo {
            largura,
            profundidade,
            origem,
            ..
        } => {
            nao_negativa(objeto, "largura", *largura)?;
            nao_negativa(objeto, "profundidade", *profundidade)?;
            origem
        }
        Usinagem::Rebaixo {
            profundidade,
            origem,
            ..
        } => {
            nao_negativa(objeto, "profundidade", *profundidade)?;
            origem
        }
        Usinagem::Recorte { origem, .. } => origem,
    };
    match origem {
        OrigemUsinagem::Ferragem(f) => referencia(d, objeto, "origem", *f),
        OrigemUsinagem::Receita | OrigemUsinagem::Manual => Ok(()),
    }
}

fn tamanho(objeto: IdQualquer, campo: &str, t: &Tamanho) -> R {
    match t {
        Tamanho::Fixo(m) => nao_negativa(objeto, campo, *m),
        Tamanho::Proporcao(_) => Ok(()),
    }
}

impl Validador<'_> {
    fn ambientes(&self) -> R {
        for (id, a) in self.d.ambientes.iter() {
            finito(IdQualquer::de(id), "pe_direito", a.pe_direito)?;
        }
        Ok(())
    }

    fn paredes(&self) -> R {
        let d = self.d;
        for (id, p) in d.paredes.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "ambiente", p.ambiente)?;
            finitos(o, "inicio", &[p.inicio.x, p.inicio.y])?;
            finitos(o, "fim", &[p.fim.x, p.fim.y])?;
            finito(o, "espessura", p.espessura)?;
            finito(o, "altura", p.altura)?;
            referencias(d, o, "etiquetas", &p.etiquetas)?;
        }
        Ok(())
    }

    fn aberturas(&self) -> R {
        let d = self.d;
        for (id, a) in d.aberturas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "parede", a.parede)?;
            finito(o, "posicao", a.posicao)?;
            finito(o, "largura", a.largura)?;
            finito(o, "altura", a.altura)?;
            finito(o, "peitoril", a.peitoril)?;
            referencias(d, o, "etiquetas", &a.etiquetas)?;
        }
        Ok(())
    }

    fn moveis(&self) -> R {
        let d = self.d;
        for (id, m) in d.moveis.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "ambiente", m.ambiente)?;
            transformacao(o, "posicao", &m.posicao)?;
            if let Some(parede) = m.encostado_em {
                referencia(d, o, "encostado_em", parede)?;
                if d.paredes
                    .obter(parede)
                    .is_some_and(|p| p.ambiente != m.ambiente)
                {
                    return Err(Erro::ParedeDeOutroAmbiente { movel: id, parede });
                }
            }
            referencias(d, o, "etiquetas", &m.etiquetas)?;
            if let Some(receita) = &m.receita {
                self.receita(id, receita)
                    .map_err(|e| e.prefixar_campo("receita"))?;
            }
            for (i, ajuste) in m.ajustes.iter().enumerate() {
                self.ajuste(id, i, &ajuste.alvo, &ajuste.mudanca)
                    .map_err(|e| e.prefixar_campo(&format!("ajustes[{i}]")))?;
            }
        }
        Ok(())
    }

    fn receita(&self, movel: Id<Movel>, r: &Receita) -> R {
        let d = self.d;
        let o = IdQualquer::de(movel);
        let c = &r.caixa;
        nao_negativa(o, "caixa.largura", c.largura)?;
        nao_negativa(o, "caixa.altura", c.altura)?;
        nao_negativa(o, "caixa.profundidade", c.profundidade)?;
        material(
            d,
            o,
            "caixa.material_caixa",
            c.material_caixa,
            TipoEsperado::Chapa,
        )?;
        material(
            d,
            o,
            "caixa.material_fundo",
            c.material_fundo,
            TipoEsperado::Chapa,
        )?;
        material(
            d,
            o,
            "caixa.material_frente",
            c.material_frente,
            TipoEsperado::Chapa,
        )?;
        fita_opcional(d, o, "caixa.material_fita_caixa", c.material_fita_caixa)?;
        fita_opcional(d, o, "caixa.material_fita_frente", c.material_fita_frente)?;
        if let Tampo::Travessas { largura } = c.tampo {
            nao_negativa(o, "caixa.tampo.largura", largura)?;
        }
        base(o, "caixa.base", &c.base)?;

        // Nós: únicos e menores que o contador.
        let mut vistos = HashSet::new();
        for no in r.nos() {
            if !vistos.insert(no) {
                return Err(Erro::NoRepetido { movel, no });
            }
            if no >= r.proximo_no {
                return Err(Erro::NoForaDoContador {
                    movel,
                    no,
                    proximo_no: r.proximo_no,
                });
            }
        }
        self.vao(o, &r.interior)
            .map_err(|e| e.prefixar_campo("interior"))?;

        let vaos: BTreeSet<u32> = r.nos_de_vao().into_iter().collect();
        for (i, f) in r.frentes.iter().enumerate() {
            if let Some(no) = f.cobre.iter().find(|n| !vaos.contains(n)) {
                return Err(Erro::NoDeVaoInexistente {
                    movel,
                    frente: f.no,
                    no: *no,
                });
            }
            let campo = |nome: &str| format!("frentes[{i}].{nome}");
            if let Some(item) = f.dobradica {
                referencia(d, o, &campo("dobradica"), item)?;
            }
            if let Some(item) = f.puxador {
                referencia(d, o, &campo("puxador"), item)?;
            }
        }

        let p = &r.padrao;
        for (nome, item) in [
            ("padrao.itens.minifix", p.itens.minifix),
            ("padrao.itens.cavilha", p.itens.cavilha),
            ("padrao.itens.parafuso", p.itens.parafuso),
            (
                "padrao.itens.suporte_prateleira",
                p.itens.suporte_prateleira,
            ),
        ] {
            if let Some(item) = item {
                referencia(d, o, nome, item)?;
            }
        }
        base(o, "padrao.base", &p.base)?;
        Ok(())
    }

    fn vao(&self, o: IdQualquer, v: &Vao) -> R {
        match &v.conteudo {
            Conteudo::Livre(itens) => {
                for (i, item) in itens.iter().enumerate() {
                    self.item(o, item)
                        .map_err(|e| e.prefixar_campo(&format!("itens[{i}]")))?;
                }
            }
            Conteudo::Dividido { partes, .. } => {
                for (i, (t, filho)) in partes.iter().enumerate() {
                    let prefixo = format!("partes[{i}]");
                    tamanho(o, "tamanho", t).map_err(|e| e.prefixar_campo(&prefixo))?;
                    self.vao(o, filho).map_err(|e| e.prefixar_campo(&prefixo))?;
                }
            }
        }
        Ok(())
    }

    fn item(&self, o: IdQualquer, item: &Item) -> R {
        match item {
            Item::PrateleiraFixa { altura, .. } => tamanho(o, "altura", altura),
            Item::PrateleirasRegulaveis { recuo, .. } => nao_negativa(o, "recuo", *recuo),
            Item::Gaveteiro {
                frentes, corredica, ..
            } => {
                for (i, t) in frentes.iter().enumerate() {
                    tamanho(o, &format!("frentes[{i}]"), t)?;
                }
                referencia(self.d, o, "corredica", *corredica)
            }
        }
    }

    fn ajuste(&self, movel: Id<Movel>, indice: usize, alvo: &Alvo, mudanca: &Mudanca) -> R {
        let d = self.d;
        let o = IdQualquer::de(movel);
        let incompativel = |nome: &'static str, alvo: &'static str| {
            Err(Erro::AjusteIncompativel {
                movel,
                indice,
                mudanca: nome,
                alvo,
            })
        };
        match (alvo, mudanca) {
            (_, Mudanca::Deslocar { .. } | Mudanca::Suprimir | Mudanca::Nota(_)) => Ok(()),
            (Alvo::Chapa(_), Mudanca::Material(m)) => {
                material(d, o, "mudanca", *m, TipoEsperado::Chapa)
            }
            (Alvo::Chapa(_), Mudanca::Veio(_)) => Ok(()),
            (Alvo::Chapa(_), Mudanca::Fita { fita, .. }) => {
                fita_opcional(d, o, "mudanca.fita", *fita)
            }
            (Alvo::Chapa(_), Mudanca::Medida { valor, .. }) => match valor {
                Valor::Fixar(m) => nao_negativa(o, "mudanca.valor", *m),
                Valor::Somar(_) => Ok(()),
            },
            (Alvo::Chapa(_), Mudanca::UsinagemExtra(u)) => {
                usinagem(d, o, u).map_err(|e| e.prefixar_campo("mudanca"))
            }
            (Alvo::Ferragem(_), Mudanca::TrocarItem(item)) => referencia(d, o, "mudanca", *item),
            (Alvo::Ferragem(_), Mudanca::Reposicionar(_)) => Ok(()),
            (Alvo::Ferragem(_), Mudanca::Material(_)) => incompativel("material", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::Veio(_)) => incompativel("veio", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::Fita { .. }) => incompativel("fita", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::Medida { .. }) => incompativel("medida", "ferragem"),
            (Alvo::Ferragem(_), Mudanca::UsinagemExtra(_)) => {
                incompativel("usinagem extra", "ferragem")
            }
            (Alvo::Chapa(_), Mudanca::TrocarItem(_)) => incompativel("trocar item", "chapa"),
            (Alvo::Chapa(_), Mudanca::Reposicionar(_)) => incompativel("reposicionar", "chapa"),
        }
    }

    fn chapas(&self) -> R {
        let d = self.d;
        let mut chaves: HashSet<(Id<Movel>, &Chave)> = HashSet::new();
        for (id, c) in d.chapas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "movel", c.movel)?;
            if let Some(chave) = c.chave()
                && !chaves.insert((c.movel, chave))
            {
                return Err(Erro::ChaveRepetida {
                    movel: c.movel,
                    objeto: o,
                    chave: Alvo::Chapa(chave.clone()),
                });
            }
            nao_negativa(o, "comprimento", c.comprimento)?;
            nao_negativa(o, "largura", c.largura)?;
            nao_negativa(o, "espessura", c.espessura)?;
            material(d, o, "material", c.material, TipoEsperado::Chapa)?;
            for (borda, fita) in c.fitas.iter() {
                let campo = match borda {
                    crate::usinagem::Borda::C1 => "fitas.c1",
                    crate::usinagem::Borda::C2 => "fitas.c2",
                    crate::usinagem::Borda::L1 => "fitas.l1",
                    crate::usinagem::Borda::L2 => "fitas.l2",
                };
                fita_opcional(d, o, campo, fita)?;
            }
            for (i, u) in c.usinagens.iter().enumerate() {
                usinagem(d, o, u).map_err(|e| e.prefixar_campo(&format!("usinagens[{i}]")))?;
            }
            transformacao(o, "posicao", &c.posicao)?;
            referencias(d, o, "etiquetas", &c.etiquetas)?;
        }
        Ok(())
    }

    fn ferragens(&self) -> R {
        let d = self.d;
        let mut chaves: HashSet<(Id<Movel>, &ChaveFerragem)> = HashSet::new();
        for (id, f) in d.ferragens.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "movel", f.movel)?;
            referencia(d, o, "item", f.item)?;
            if let Some(chave) = f.chave()
                && !chaves.insert((f.movel, chave))
            {
                return Err(Erro::ChaveRepetida {
                    movel: f.movel,
                    objeto: o,
                    chave: Alvo::Ferragem(chave.clone()),
                });
            }
            referencias(d, o, "chapas", &f.chapas)?;
            if let Some(a) = f.afastamento {
                nao_negativa(o, "afastamento", a)?;
            }
            if let Some(c) = f.comprimento_nominal {
                nao_negativa(o, "comprimento_nominal", c)?;
            }
            referencias(d, o, "etiquetas", &f.etiquetas)?;
        }
        Ok(())
    }

    fn malhas(&self) -> R {
        let d = self.d;
        for (id, m) in d.malhas.iter() {
            let o = IdQualquer::de(id);
            referencia(d, o, "ambiente", m.ambiente)?;
            referencia(d, o, "recurso", m.recurso)?;
            transformacao(o, "posicao", &m.posicao)?;
            if let Some(dicas) = &m.dicas {
                finitos(
                    o,
                    "dicas",
                    &[dicas.comprimento, dicas.largura, dicas.espessura],
                )?;
            }
            referencias(d, o, "etiquetas", &m.etiquetas)?;
        }
        Ok(())
    }

    fn materiais(&self) -> R {
        let d = self.d;
        for (id, m) in d.materiais.iter() {
            let o = IdQualquer::de(id);
            match &m.tipo {
                TipoMaterial::Chapa {
                    espessura,
                    comprimento,
                    largura,
                    refilo,
                    ..
                } => {
                    nao_negativa(o, "tipo.espessura", *espessura)?;
                    nao_negativa(o, "tipo.comprimento", *comprimento)?;
                    nao_negativa(o, "tipo.largura", *largura)?;
                    nao_negativa(o, "tipo.refilo", *refilo)?;
                }
                TipoMaterial::Fita {
                    largura, espessura, ..
                } => {
                    nao_negativa(o, "tipo.largura", *largura)?;
                    nao_negativa(o, "tipo.espessura", *espessura)?;
                }
                TipoMaterial::Outro => {}
            }
            if let Some(textura) = m.textura {
                referencia(d, o, "textura", textura)?;
            }
        }
        Ok(())
    }

    fn desenhos(&self) -> R {
        let d = self.d;
        for (id, desenho) in d.desenhos.iter() {
            if let crate::apresentacao::DonoDesenho::Ambiente { ambiente } = desenho.dono {
                referencia(d, IdQualquer::de(id), "dono.ambiente", ambiente)?;
            }
        }
        Ok(())
    }

    fn cenas(&self) -> R {
        let d = self.d;
        for (id, c) in d.cenas.iter() {
            let o = IdQualquer::de(id);
            if let Some(ambiente) = c.ambiente {
                referencia(d, o, "ambiente", ambiente)?;
            }
            referencias(d, o, "etiquetas_visiveis", &c.etiquetas_visiveis)?;
            let cam = &c.camera;
            finitos(o, "camera.posicao", &cam.posicao)?;
            finitos(o, "camera.alvo", &cam.alvo)?;
            finitos(o, "camera.cima", &cam.cima)?;
            let projecao = match cam.projecao {
                crate::apresentacao::Projecao::Perspectiva { campo_de_visao } => campo_de_visao,
                crate::apresentacao::Projecao::Ortogonal { altura } => altura,
            };
            finito(o, "camera.projecao", projecao)?;
        }
        Ok(())
    }

    fn avisos(&self) -> R {
        let d = self.d;
        for (id, a) in d.avisos_aceitos.iter() {
            let o = IdQualquer::de(id);
            for (i, r) in a.objetos.iter().enumerate() {
                let campo = format!("objetos[{i}]");
                match *r {
                    crate::aviso::RefObjeto::Chapa(c) => referencia(d, o, &campo, c)?,
                    crate::aviso::RefObjeto::Ferragem(f) => referencia(d, o, &campo, f)?,
                    crate::aviso::RefObjeto::Movel(m) => referencia(d, o, &campo, m)?,
                }
            }
        }
        Ok(())
    }
}

fn base(o: IdQualquer, campo: &str, b: &Base) -> R {
    match *b {
        Base::Pes { altura } => nao_negativa(o, &format!("{campo}.altura"), altura),
        Base::Rodape { altura, recuo } => {
            nao_negativa(o, &format!("{campo}.altura"), altura)?;
            nao_negativa(o, &format!("{campo}.recuo"), recuo)
        }
        Base::Chao | Base::Suspenso => Ok(()),
    }
}
