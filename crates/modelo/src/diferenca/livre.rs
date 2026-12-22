//! A diferença de um [`ObjetoLivre`] que continua existindo: o que mudou nos campos de fora
//! (ambiente, nome, posição, etiquetas) e na geometria, seção a seção e célula a célula.
//!
//! A geometria é uma lista de células `(seção, chave, antes, depois)` para as tabelas que existem
//! dos dois lados, e uma [`SecaoInteira`] para a seção que nasce, some, ou é um valor simples que
//! muda (ou troca de tipo). Mover um elemento de 200 mil muda uma célula (ou algumas), não a
//! geometria. Mover o objeto por fora (a posição) não muda a geometria: o registro não leva nenhuma
//! célula.
//!
//! Mesmo contrato da diferença do desenho: `calcular`, `aplicar` nos dois sentidos conferindo o
//! estado "antes" (`conferir`), `inverso`, `e_nula`, `compor`, e a junção com a entrada inteira
//! (inserir e remover usam a [`Entrada`] com o objeto de um lado só). Um passo que cria ou some a
//! seção inteira e outro que muda as células dela se compõem (M4): `compor` reverte, na seção da
//! seguinte, as células que o próprio passo mexeu. Só uma sequência que não se resolve devolve
//! `None`, e aí o registro recusa a fusão em vez de inventar a conta.
//!
//! **Lacuna conhecida (M3, para o PR 4C).** Um componente é uma definição (`definitions/<id>`) com o
//! modelo dele dentro, e a diferença desce até a célula do modelo livre, mas **não** até a
//! definição do componente: editar um vértice dentro de um componente grava o componente inteiro.
//! Medida da primeira rodada do PR 1B: componente de 20 mil entidades, um vértice movido, registro
//! de 6,6 MiB estimados e linha de diário de 2,1 MiB por passo; com 60 edições, sobraram 38 passos de
//! desfazer e 22 foram descartados. Depois do texto canônico por célula (M2), o registro é de
//! 2,07 MiB e os 60 passos cabem, sem descarte. Não muda o `.axarq`: quando a tela de componentes
//! existir, o registro poderá ganhar uma variante nova (descer a diferença até
//! `definitions/<id>/model/<seção>/<chave>`) sem quebrar a antiga.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::lista::{
    Troca, aplicar_campo, campo_confere, compor_campo, inverter_campo, reverter_campo,
    troca_se_mudou,
};
use crate::ambiente::Ambiente;
use crate::apresentacao::Etiqueta;
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::livre::{GeometriaLivre, ObjetoLivre, Secao, ValorLivre};
use crate::registro::Entrada;

/// Uma seção que nasce, some, ou muda como um todo (valor simples, ou troca de tipo). `antes` e
/// `depois` são `None` quando a seção não existe daquele lado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SecaoInteira {
    pub nome: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "presente"
    )]
    pub antes: Option<Secao>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "presente"
    )]
    pub depois: Option<Secao>,
}

/// Uma célula de uma tabela da geometria: a chave dentro da seção, com o valor de antes e depois
/// (`None` quando a chave não existe daquele lado).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Celula {
    pub secao: String,
    pub chave: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "presente"
    )]
    pub antes: Option<ValorLivre>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "presente"
    )]
    pub depois: Option<ValorLivre>,
}

/// Um campo `antes`/`depois` presente no JSON é `Some`, mesmo quando o valor é `null` (o núcleo
/// grava `"active_group": null` fora de grupo, e essa é uma seção de primeiro nível). Sem isto o
/// serde relia `null` como `None` ("não existe"), e a recuperação parava no passo seguinte. Um
/// campo **ausente** continua `None` (o `default`).
fn presente<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

/// A alteração de um objeto de modelo livre que continua existindo.
///
/// No JSON: `{"tabela": "diferenca_modelo_livre", "id": "<uuid>", ...}`, só com o que mudou.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlteracaoModeloLivre {
    pub id: Id<ObjetoLivre>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambiente: Option<Troca<Id<Ambiente>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nome: Option<Troca<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posicao: Option<Troca<Transformacao>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etiquetas: Option<Troca<Vec<Id<Etiqueta>>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formato: Option<Troca<u32>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secoes: Vec<SecaoInteira>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub celulas: Vec<Celula>,
}

impl AlteracaoModeloLivre {
    /// A alteração de `antes` para `depois`.
    pub fn calcular(id: Id<ObjetoLivre>, antes: &ObjetoLivre, depois: &ObjetoLivre) -> Self {
        let ObjetoLivre {
            ambiente,
            nome,
            posicao,
            geometria,
            etiquetas,
        } = antes;
        let (formato, secoes, celulas) = diferenca_da_geometria(geometria, &depois.geometria);
        AlteracaoModeloLivre {
            id,
            ambiente: troca_se_mudou(ambiente, &depois.ambiente),
            nome: troca_se_mudou(nome, &depois.nome),
            posicao: troca_se_mudou(posicao, &depois.posicao),
            etiquetas: troca_se_mudou(etiquetas, &depois.etiquetas),
            formato,
            secoes,
            celulas,
        }
    }

    /// Muda a geometria (o formato, uma seção inteira ou uma célula)? Mover o objeto por fora não
    /// muda: a transação não valida o tamanho da geometria nesse caso.
    pub(crate) fn muda_geometria(&self) -> bool {
        self.formato.is_some() || !self.secoes.is_empty() || !self.celulas.is_empty()
    }

    /// Não muda nada.
    pub fn e_nula(&self) -> bool {
        self.ambiente.is_none()
            && self.nome.is_none()
            && self.posicao.is_none()
            && self.etiquetas.is_none()
            && self.formato.is_none()
            && self.secoes.is_empty()
            && self.celulas.is_empty()
    }

    /// A alteração ao contrário.
    pub fn inverso(&self) -> Self {
        AlteracaoModeloLivre {
            id: self.id,
            ambiente: inverter_campo(&self.ambiente),
            nome: inverter_campo(&self.nome),
            posicao: inverter_campo(&self.posicao),
            etiquetas: inverter_campo(&self.etiquetas),
            formato: inverter_campo(&self.formato),
            secoes: self
                .secoes
                .iter()
                .map(|s| SecaoInteira {
                    nome: s.nome.clone(),
                    antes: s.depois.clone(),
                    depois: s.antes.clone(),
                })
                .collect(),
            celulas: self
                .celulas
                .iter()
                .map(|c| Celula {
                    secao: c.secao.clone(),
                    chave: c.chave.clone(),
                    antes: c.depois.clone(),
                    depois: c.antes.clone(),
                })
                .collect(),
        }
    }

    /// O objeto está no estado que a alteração supõe (`direto`: o "antes"; senão o "depois")?
    /// Confere também a forma da própria alteração (nomes repetidos, seção que aparece como
    /// inteira e como célula), porque aplicar não deve depender da ordem.
    pub fn conferir(&self, objeto: &ObjetoLivre, direto: bool) -> bool {
        let g = &objeto.geometria;
        let nomes_inteiros: BTreeSet<&str> = self.secoes.iter().map(|s| s.nome.as_str()).collect();
        if nomes_inteiros.len() != self.secoes.len() {
            return false;
        }
        let celulas_unicas: BTreeSet<(&str, &str)> = self
            .celulas
            .iter()
            .map(|c| (c.secao.as_str(), c.chave.as_str()))
            .collect();
        if celulas_unicas.len() != self.celulas.len()
            || self
                .celulas
                .iter()
                .any(|c| nomes_inteiros.contains(c.secao.as_str()))
        {
            return false;
        }
        campo_confere(&objeto.ambiente, &self.ambiente, direto)
            && campo_confere(&objeto.nome, &self.nome, direto)
            && campo_confere(&objeto.posicao, &self.posicao, direto)
            && campo_confere(&objeto.etiquetas, &self.etiquetas, direto)
            && campo_confere(&g.formato, &self.formato, direto)
            && self.secoes.iter().all(|s| {
                let esperado = if direto { &s.antes } else { &s.depois };
                g.secoes.get(&s.nome) == esperado.as_ref()
            })
            && self.celulas.iter().all(|c| {
                let esperado = if direto { &c.antes } else { &c.depois };
                match g.secoes.get(&c.secao) {
                    Some(Secao::Tabela(tabela)) => tabela.get(&c.chave) == esperado.as_ref(),
                    _ => false,
                }
            })
    }

    /// Aplica (`direto`) ou desfaz. **Confira antes** com [`conferir`](Self::conferir).
    pub fn aplicar(&self, objeto: &mut ObjetoLivre, direto: bool) {
        if direto {
            aplicar_campo(&mut objeto.ambiente, &self.ambiente);
            aplicar_campo(&mut objeto.nome, &self.nome);
            aplicar_campo(&mut objeto.posicao, &self.posicao);
            aplicar_campo(&mut objeto.etiquetas, &self.etiquetas);
            aplicar_campo(&mut objeto.geometria.formato, &self.formato);
        } else {
            reverter_campo(&mut objeto.ambiente, &self.ambiente);
            reverter_campo(&mut objeto.nome, &self.nome);
            reverter_campo(&mut objeto.posicao, &self.posicao);
            reverter_campo(&mut objeto.etiquetas, &self.etiquetas);
            reverter_campo(&mut objeto.geometria.formato, &self.formato);
        }
        for s in &self.secoes {
            let alvo = if direto { &s.depois } else { &s.antes };
            objeto.geometria.definir_secao(&s.nome, alvo.clone());
        }
        for c in &self.celulas {
            let alvo = if direto { &c.depois } else { &c.antes };
            objeto
                .geometria
                .definir_celula(&c.secao, &c.chave, alvo.clone());
        }
    }

    /// Esta alteração seguida de `seguinte`. `None` se não se seguem (outro objeto, ou o "depois"
    /// desta não é o "antes" da outra, ou os dois mexem na mesma seção de jeitos que não se juntam).
    pub fn compor(&self, seguinte: &Self) -> Option<Self> {
        if self.id != seguinte.id {
            return None;
        }
        // Célula desta numa seção que a seguinte troca inteira: o "antes" da seção volta por ela
        // (a seção inteira é o estado que a célula tinha antes da primeira alteração). Assim a
        // composição não recusa a sequência "edita uma célula, depois a seção some" (ver
        // `compor_celulas`, que recusa só a que não se resolve).
        let mut da_seguinte = seguinte.secoes.clone();
        let mut minhas = Vec::new();
        for c in &self.celulas {
            let Some(s) = da_seguinte.iter_mut().find(|s| s.nome == c.secao) else {
                minhas.push(c.clone());
                continue;
            };
            let Some(Secao::Tabela(t)) = s.antes.as_mut() else {
                return None;
            };
            if t.get(&c.chave) != c.depois.as_ref() {
                return None;
            }
            let t = Arc::make_mut(t);
            match &c.antes {
                Some(v) => {
                    t.insert(c.chave.clone(), v.clone());
                }
                None => {
                    t.remove(&c.chave);
                }
            }
        }
        let mut secoes = compor_secoes(&self.secoes, &da_seguinte)?;
        let celulas = compor_celulas(&minhas, &seguinte.celulas, &da_seguinte, &mut secoes)?;
        Some(AlteracaoModeloLivre {
            id: self.id,
            ambiente: compor_campo(&self.ambiente, &seguinte.ambiente).ok()?,
            nome: compor_campo(&self.nome, &seguinte.nome).ok()?,
            posicao: compor_campo(&self.posicao, &seguinte.posicao).ok()?,
            etiquetas: compor_campo(&self.etiquetas, &seguinte.etiquetas).ok()?,
            formato: compor_campo(&self.formato, &seguinte.formato).ok()?,
            secoes,
            celulas,
        })
    }

    /// A entrada `e` (o objeto inteiro antes e depois) seguida desta alteração: a entrada com o
    /// mesmo "antes" e o "depois" já alterado. `None` se o "depois" de `e` não é o que a alteração
    /// supõe.
    pub(crate) fn depois_da_entrada(
        &self,
        e: &Entrada<ObjetoLivre>,
    ) -> Option<Entrada<ObjetoLivre>> {
        let mut depois = e.depois.clone()?;
        if e.id != self.id || !self.conferir(&depois, true) {
            return None;
        }
        self.aplicar(&mut depois, true);
        Some(Entrada {
            id: e.id,
            antes: e.antes.clone(),
            depois: Some(depois),
        })
    }

    /// Esta alteração seguida da entrada `s`: a entrada com o "antes" desfeito por esta alteração e
    /// o mesmo "depois". `None` se o "antes" de `s` não é o que esta alteração deixa.
    pub(crate) fn antes_da_entrada(
        &self,
        s: &Entrada<ObjetoLivre>,
    ) -> Option<Entrada<ObjetoLivre>> {
        let mut antes = s.antes.clone()?;
        if s.id != self.id || !self.conferir(&antes, false) {
            return None;
        }
        self.aplicar(&mut antes, false);
        Some(Entrada {
            id: s.id,
            antes: Some(antes),
            depois: s.depois.clone(),
        })
    }
}

/// A diferença da geometria: o formato, as seções inteiras e as células.
fn diferenca_da_geometria(
    antes: &GeometriaLivre,
    depois: &GeometriaLivre,
) -> (Option<Troca<u32>>, Vec<SecaoInteira>, Vec<Celula>) {
    let mut secoes = Vec::new();
    let mut celulas = Vec::new();
    let nomes: BTreeSet<&String> = antes.secoes.keys().chain(depois.secoes.keys()).collect();
    for nome in nomes {
        match (antes.secoes.get(nome), depois.secoes.get(nome)) {
            (Some(Secao::Tabela(ta)), Some(Secao::Tabela(td))) => {
                if !Arc::ptr_eq(ta, td) {
                    celulas.extend(diferenca_das_celulas(nome, ta, td));
                }
            }
            (a, d) => {
                if a != d {
                    secoes.push(SecaoInteira {
                        nome: nome.clone(),
                        antes: a.cloned(),
                        depois: d.cloned(),
                    });
                }
            }
        }
    }
    (
        troca_se_mudou(&antes.formato, &depois.formato),
        secoes,
        celulas,
    )
}

/// As células que mudam entre duas tabelas de uma mesma seção, em ordem de chave.
fn diferenca_das_celulas(
    nome: &str,
    antes: &BTreeMap<String, ValorLivre>,
    depois: &BTreeMap<String, ValorLivre>,
) -> Vec<Celula> {
    let mut celulas = Vec::new();
    let mut ia = antes.iter().peekable();
    let mut id = depois.iter().peekable();
    loop {
        let (a, d) = (ia.peek().copied(), id.peek().copied());
        let (chave, va, vd, avancar_a, avancar_d) = match (a, d) {
            (None, None) => break,
            (Some((ka, va)), None) => (ka, Some(va), None, true, false),
            (None, Some((kd, vd))) => (kd, None, Some(vd), false, true),
            (Some((ka, va)), Some((kd, vd))) => match ka.cmp(kd) {
                std::cmp::Ordering::Less => (ka, Some(va), None, true, false),
                std::cmp::Ordering::Greater => (kd, None, Some(vd), false, true),
                std::cmp::Ordering::Equal => {
                    if va == vd {
                        ia.next();
                        id.next();
                        continue;
                    }
                    (ka, Some(va), Some(vd), true, true)
                }
            },
        };
        celulas.push(Celula {
            secao: nome.to_owned(),
            chave: chave.clone(),
            antes: va.cloned(),
            depois: vd.cloned(),
        });
        if avancar_a {
            ia.next();
        }
        if avancar_d {
            id.next();
        }
    }
    celulas
}

/// Junta as seções inteiras de duas alterações em sequência. Mesma seção nas duas: o "depois" da
/// primeira tem de ser o "antes" da segunda. Sem mudança no fim, a seção sai da lista.
fn compor_secoes(a: &[SecaoInteira], b: &[SecaoInteira]) -> Option<Vec<SecaoInteira>> {
    let mut juntadas: BTreeMap<String, SecaoInteira> =
        a.iter().map(|s| (s.nome.clone(), s.clone())).collect();
    if juntadas.len() != a.len() {
        return None;
    }
    for s in b {
        match juntadas.remove(&s.nome) {
            None => {
                juntadas.insert(s.nome.clone(), s.clone());
            }
            Some(anterior) => {
                if anterior.depois != s.antes {
                    return None;
                }
                if anterior.antes != s.depois {
                    juntadas.insert(
                        s.nome.clone(),
                        SecaoInteira {
                            nome: s.nome.clone(),
                            antes: anterior.antes,
                            depois: s.depois.clone(),
                        },
                    );
                }
            }
        }
    }
    Some(juntadas.into_values().collect())
}

/// Junta as células de duas alterações em sequência. Três casos:
///
/// - célula da segunda numa seção que a juntada já tem como inteira (a primeira a criou, trocou
///   ou removeu): muda o "depois" dessa seção em `secoes`;
/// - célula da segunda com a mesma chave de uma da primeira: junta-se como as outras;
/// - célula da primeira numa seção que a segunda troca inteira: não se junta (`None`).
///
/// Ao fim, as seções inteiras que ficaram iguais ao "antes" saem da lista.
fn compor_celulas(
    a: &[Celula],
    b: &[Celula],
    secoes_b: &[SecaoInteira],
    secoes: &mut Vec<SecaoInteira>,
) -> Option<Vec<Celula>> {
    if a.iter().any(|c| secoes_b.iter().any(|s| s.nome == c.secao)) {
        return None;
    }
    let mut juntadas: BTreeMap<(String, String), Celula> = BTreeMap::new();
    for c in a {
        if juntadas
            .insert((c.secao.clone(), c.chave.clone()), c.clone())
            .is_some()
        {
            return None;
        }
    }
    for c in b {
        if let Some(inteira) = secoes.iter_mut().find(|s| s.nome == c.secao) {
            let Some(Secao::Tabela(tabela)) = inteira.depois.as_mut() else {
                return None;
            };
            if tabela.get(&c.chave) != c.antes.as_ref() {
                return None;
            }
            let tabela = Arc::make_mut(tabela);
            match &c.depois {
                Some(v) => {
                    tabela.insert(c.chave.clone(), v.clone());
                }
                None => {
                    tabela.remove(&c.chave);
                }
            }
            continue;
        }
        let chave = (c.secao.clone(), c.chave.clone());
        match juntadas.remove(&chave) {
            None => {
                juntadas.insert(chave, c.clone());
            }
            Some(anterior) => {
                if anterior.depois != c.antes {
                    return None;
                }
                if anterior.antes != c.depois {
                    juntadas.insert(
                        chave,
                        Celula {
                            secao: c.secao.clone(),
                            chave: c.chave.clone(),
                            antes: anterior.antes,
                            depois: c.depois.clone(),
                        },
                    );
                }
            }
        }
    }
    secoes.retain(|s| s.antes != s.depois);
    Some(juntadas.into_values().collect())
}
