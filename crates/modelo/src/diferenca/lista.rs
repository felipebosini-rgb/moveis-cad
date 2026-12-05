//! Diferença exata entre duas listas (`Vec`): o que foi removido, inserido e alterado, com as
//! posições, para desfazer e refazer sem guardar a lista inteira.
//!
//! # Forma
//!
//! Dadas a lista `antes` e a lista `depois`, a diferença guarda:
//!
//! - `removidos`: os elementos de `antes` que não estão em `depois`, com a posição **em
//!   `antes`** (crescente);
//! - `inseridos`: os elementos de `depois` que não estavam em `antes`, com a posição **em
//!   `depois`** (crescente);
//! - `alterados`: os elementos que ficaram (mesma [`Elemento::chave`]) mas mudaram, com a
//!   posição nas duas listas e a mudança ([`Elemento::Delta`]).
//!
//! Os elementos que ficam mantêm a ordem relativa. Um elemento que **mudou de lugar** vira um
//! removido e um inserido (com o valor inteiro dos dois lados). Aplicar é: alterar no lugar,
//! tirar os removidos e por os inseridos nas posições finais; o inverso troca os papéis.
//!
//! # Garantias
//!
//! - [`DiferencaLista::calcular`] é **total**: para quaisquer duas listas (mesmo com chaves
//!   repetidas, mesmo hostis) devolve uma diferença que, aplicada a `antes`, dá exatamente
//!   `depois` (`==`). Só o tamanho da diferença depende da escolha (listas bem-comportadas dão
//!   diferenças mínimas).
//! - [`DiferencaLista::conferir`] confere **tudo** o que a aplicação supõe (tamanhos, posições
//!   em ordem, valores nas posições, posições dos alterados); depois de conferir, aplicar não
//!   falha nem corrompe.
//! - [`DiferencaLista::compor`] junta duas diferenças em sequência (`A -> B` e `B -> C` viram
//!   `A -> C`), conferindo que a segunda continua a primeira.
//!
//! # Custo
//!
//! Calcular é uma passada pelas duas listas (comparando elemento a elemento; sem tabelas hash
//! quando as mudanças são poucas e vizinhas: uma janela de 32 posições resolve a inserção, a
//! remoção e a troca de poucos elementos). Aplicar e conferir custam o número de mudanças; só a
//! remoção e a inserção movem o resto da lista (uma vez só por chamada).

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

use serde::{Deserialize, Serialize};

/// Quantos elementos à frente se olha para decidir se um elemento foi removido ou inserido.
const JANELA: usize = 32;

/// Acima disto, aplicar refaz a lista numa passada só em vez de remover e inserir um a um.
const LIMITE_REMOCAO_ISOLADA: usize = 16;

/// Antes e depois de um valor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Troca<T> {
    pub antes: T,
    pub depois: T,
}

impl<T> Troca<T> {
    /// Antes e depois trocados.
    pub fn inverso(self) -> Troca<T> {
        Troca {
            antes: self.depois,
            depois: self.antes,
        }
    }
}

/// A troca de um campo, se ele mudou: `None` quando `antes == depois`.
pub(crate) fn troca_se_mudou<T: Clone + PartialEq>(antes: &T, depois: &T) -> Option<Troca<T>> {
    (antes != depois).then(|| Troca {
        antes: antes.clone(),
        depois: depois.clone(),
    })
}

/// Põe o campo no "depois" da troca (se houver).
pub(crate) fn aplicar_campo<T: Clone>(campo: &mut T, troca: &Option<Troca<T>>) {
    if let Some(t) = troca {
        *campo = t.depois.clone();
    }
}

/// Põe o campo no "antes" da troca (se houver).
pub(crate) fn reverter_campo<T: Clone>(campo: &mut T, troca: &Option<Troca<T>>) {
    if let Some(t) = troca {
        *campo = t.antes.clone();
    }
}

/// O campo vale o "antes" (`direto`) ou o "depois" da troca? Sem troca, vale sempre.
pub(crate) fn campo_confere<T: PartialEq>(
    campo: &T,
    troca: &Option<Troca<T>>,
    direto: bool,
) -> bool {
    match troca {
        None => true,
        Some(t) => campo == if direto { &t.antes } else { &t.depois },
    }
}

/// A troca ao contrário.
pub(crate) fn inverter_campo<T: Clone>(troca: &Option<Troca<T>>) -> Option<Troca<T>> {
    troca.as_ref().map(|t| Troca {
        antes: t.depois.clone(),
        depois: t.antes.clone(),
    })
}

/// Junta duas trocas do mesmo campo, a segunda depois da primeira. `Err(())` se não se seguem
/// (o "depois" da primeira não é o "antes" da segunda); `Ok(None)` se voltam ao valor original.
pub(crate) fn compor_campo<T: Clone + PartialEq>(
    a: &Option<Troca<T>>,
    b: &Option<Troca<T>>,
) -> Result<Option<Troca<T>>, ()> {
    match (a, b) {
        (None, outra) | (outra, None) => Ok(outra.clone()),
        (Some(a), Some(b)) => {
            if a.depois != b.antes {
                Err(())
            } else if a.antes == b.depois {
                Ok(None)
            } else {
                Ok(Some(Troca {
                    antes: a.antes.clone(),
                    depois: b.depois.clone(),
                }))
            }
        }
    }
}

/// Elemento de uma lista com diferença: sabe a sua chave de identidade e como descrever,
/// aplicar, inverter e juntar a mudança entre dois estados dele.
///
/// Implementado só pelos tipos do documento 2D (o traço é público porque aparece nos tipos
/// públicos, mas não é para implementar fora do `modelo`).
pub trait Elemento: Clone + PartialEq + Debug {
    /// O que identifica o elemento na lista (o `Id` da entidade, o nome da camada...).
    type Chave: Clone + Eq + Hash;
    /// A mudança de um estado do elemento para outro.
    type Delta: Clone + PartialEq + Debug;

    fn chave(&self) -> Self::Chave;

    /// Mesma chave? (sem clonar a chave).
    fn mesma_chave(&self, outro: &Self) -> bool;

    /// A mudança de `antes` para `depois`; só é chamada com os dois diferentes.
    fn delta(antes: &Self, depois: &Self) -> Self::Delta;

    /// O elemento está no estado "antes" (`direto`) ou "depois" da mudança?
    fn confere(&self, delta: &Self::Delta, direto: bool) -> bool;

    /// Leva o elemento do estado "antes" para o "depois".
    fn aplicar(&mut self, delta: &Self::Delta);

    /// Leva o elemento do estado "depois" para o "antes".
    fn reverter(&mut self, delta: &Self::Delta);

    /// A mudança ao contrário.
    fn inverter(delta: &Self::Delta) -> Self::Delta;

    /// A mudança `a` seguida de `b`. `None` se `b` não continua `a`; `Some(None)` se juntas
    /// não mudam nada.
    fn compor(a: &Self::Delta, b: &Self::Delta) -> Option<Option<Self::Delta>>;
}

/// Elemento tirado da lista, com a posição que tinha em `antes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Removido<T> {
    pub de: usize,
    pub valor: T,
}

/// Elemento posto na lista, com a posição que tem em `depois`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inserido<T> {
    pub em: usize,
    pub valor: T,
}

/// Elemento que ficou e mudou: posição em `antes` (`de`), posição em `depois` (`em`) e a mudança.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alterado<D> {
    pub de: usize,
    pub em: usize,
    pub delta: D,
}

/// A diferença entre duas listas. Ver o módulo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "T: Serialize, T::Delta: Serialize",
    deserialize = "T: Deserialize<'de>, T::Delta: Deserialize<'de>"
))]
pub struct DiferencaLista<T: Elemento> {
    /// Tamanho da lista antes.
    pub antes: usize,
    /// Tamanho da lista depois.
    pub depois: usize,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub removidos: Vec<Removido<T>>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub inseridos: Vec<Inserido<T>>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub alterados: Vec<Alterado<T::Delta>>,
}

impl<T: Elemento> Default for DiferencaLista<T> {
    fn default() -> Self {
        DiferencaLista {
            antes: 0,
            depois: 0,
            removidos: Vec::new(),
            inseridos: Vec::new(),
            alterados: Vec::new(),
        }
    }
}

/// Posições e valores já "orientados" para a aplicação (direta ou inversa).
struct Vistas<'a, T: Elemento> {
    /// Tamanho da lista de onde se parte.
    origem: usize,
    /// Tamanho da lista a que se chega.
    destino: usize,
    /// Elementos a tirar: posição na lista de partida, valor.
    tirar: Vec<(usize, &'a T)>,
    /// Elementos a por: posição final, valor.
    por: Vec<(usize, &'a T)>,
    /// Alterados: posição na partida, posição na chegada, mudança.
    mudar: Vec<(usize, usize, &'a T::Delta)>,
}

/// Traduz posições de uma lista para a outra, só para os elementos que ficam. As chamadas
/// têm de vir em ordem crescente.
struct Tradutor<'a> {
    tirados: Vec<usize>,
    postos: &'a [usize],
    t: usize,
    p: usize,
}

impl<'a> Tradutor<'a> {
    fn novo(tirados: Vec<usize>, postos: &'a [usize]) -> Self {
        Tradutor {
            tirados,
            postos,
            t: 0,
            p: 0,
        }
    }

    /// Posição de chegada do elemento que está em `pos` na partida (e não é tirado).
    fn para_chegada(&mut self, pos: usize) -> usize {
        while self.t < self.tirados.len() && self.tirados[self.t] < pos {
            self.t += 1;
        }
        let mut q = pos - self.t + self.p;
        while self.p < self.postos.len() && self.postos[self.p] <= q {
            q += 1;
            self.p += 1;
        }
        q
    }
}

enum Passo {
    Remover(usize),
    Inserir(usize),
    Trocar,
}

struct Mapas<K> {
    em_antes: HashMap<K, usize>,
    em_depois: HashMap<K, usize>,
}

impl<T: Elemento> DiferencaLista<T> {
    /// Nenhuma mudança.
    pub fn e_vazia(&self) -> bool {
        self.removidos.is_empty() && self.inseridos.is_empty() && self.alterados.is_empty()
    }

    /// A diferença de `antes` para `depois`. Ver o módulo.
    pub fn calcular(antes: &[T], depois: &[T]) -> Self {
        let (na, nd) = (antes.len(), depois.len());
        let mut saida = DiferencaLista {
            antes: na,
            depois: nd,
            ..DiferencaLista::default()
        };
        let (mut i, mut j) = (0, 0);
        let mut mapas: Option<Mapas<T::Chave>> = None;
        while i < na && j < nd {
            let (a, d) = (&antes[i], &depois[j]);
            if a.mesma_chave(d) {
                if a != d {
                    saida.alterados.push(Alterado {
                        de: i,
                        em: j,
                        delta: T::delta(a, d),
                    });
                }
                i += 1;
                j += 1;
                continue;
            }
            match decidir(antes, depois, i, j, &mut mapas) {
                Passo::Remover(n) => {
                    for _ in 0..n {
                        saida.removidos.push(Removido {
                            de: i,
                            valor: antes[i].clone(),
                        });
                        i += 1;
                    }
                }
                Passo::Inserir(n) => {
                    for _ in 0..n {
                        saida.inseridos.push(Inserido {
                            em: j,
                            valor: depois[j].clone(),
                        });
                        j += 1;
                    }
                }
                Passo::Trocar => {
                    saida.removidos.push(Removido {
                        de: i,
                        valor: antes[i].clone(),
                    });
                    saida.inseridos.push(Inserido {
                        em: j,
                        valor: depois[j].clone(),
                    });
                    i += 1;
                    j += 1;
                }
            }
        }
        while i < na {
            saida.removidos.push(Removido {
                de: i,
                valor: antes[i].clone(),
            });
            i += 1;
        }
        while j < nd {
            saida.inseridos.push(Inserido {
                em: j,
                valor: depois[j].clone(),
            });
            j += 1;
        }
        saida.normalizada()
    }

    /// Sem mudança nenhuma, os tamanhos não contam (e não vão para o JSON): a diferença vazia é
    /// sempre a mesma, `Default`.
    fn normalizada(self) -> Self {
        if self.e_vazia() {
            DiferencaLista::default()
        } else {
            self
        }
    }

    /// A diferença ao contrário (de `depois` para `antes`).
    pub fn inverso(&self) -> Self {
        DiferencaLista {
            antes: self.depois,
            depois: self.antes,
            removidos: self
                .inseridos
                .iter()
                .map(|i| Removido {
                    de: i.em,
                    valor: i.valor.clone(),
                })
                .collect(),
            inseridos: self
                .removidos
                .iter()
                .map(|r| Inserido {
                    em: r.de,
                    valor: r.valor.clone(),
                })
                .collect(),
            alterados: self
                .alterados
                .iter()
                .map(|a| Alterado {
                    de: a.em,
                    em: a.de,
                    delta: T::inverter(&a.delta),
                })
                .collect(),
        }
    }

    fn vistas(&self, direto: bool) -> Vistas<'_, T> {
        if direto {
            Vistas {
                origem: self.antes,
                destino: self.depois,
                tirar: self.removidos.iter().map(|r| (r.de, &r.valor)).collect(),
                por: self.inseridos.iter().map(|i| (i.em, &i.valor)).collect(),
                mudar: self
                    .alterados
                    .iter()
                    .map(|a| (a.de, a.em, &a.delta))
                    .collect(),
            }
        } else {
            Vistas {
                origem: self.depois,
                destino: self.antes,
                tirar: self.inseridos.iter().map(|i| (i.em, &i.valor)).collect(),
                por: self.removidos.iter().map(|r| (r.de, &r.valor)).collect(),
                mudar: self
                    .alterados
                    .iter()
                    .map(|a| (a.em, a.de, &a.delta))
                    .collect(),
            }
        }
    }

    /// A lista está no estado que a diferença supõe (`direto`: `antes`; senão `depois`) e a
    /// própria diferença é coerente? Confere tamanhos, posições em ordem, o valor de cada
    /// removido e o estado de cada alterado nas posições. Depois de `true`,
    /// [`aplicar`](Self::aplicar) não falha. Diferença vazia confere com qualquer lista.
    ///
    /// A conferência é **local**: ela vê as posições e os valores que a diferença toca, não a
    /// lista toda. Um passo aplicado **fora de ordem** que só insere passa se o tamanho bater
    /// (revisão do PR 36, M3). Invariante da interface: toda mudança do desenho passa pelo
    /// `Historico`, que aplica os passos na ordem; o diário só se aplica com o cabeçalho e o `seq`
    /// certos.
    pub fn conferir(&self, lista: &[T], direto: bool) -> bool {
        if self.e_vazia() {
            return true;
        }
        let v = self.vistas(direto);
        if lista.len() != v.origem
            // Aritmética verificada: tamanhos hostis (vindos de um diário) não podem estourar a
            // soma (pânico em depuração, volta ao zero em release).
            || v.origem.checked_add(v.por.len()).is_none_or(|a| {
                v.destino.checked_add(v.tirar.len()) != Some(a)
            })
            || !estritamente_crescente(v.tirar.iter().map(|x| x.0), v.origem)
            || !estritamente_crescente(v.por.iter().map(|x| x.0), v.destino)
            || !estritamente_crescente(v.mudar.iter().map(|x| x.0), v.origem)
            || !estritamente_crescente(v.mudar.iter().map(|x| x.1), v.destino)
        {
            return false;
        }
        if v.tirar.iter().any(|&(pos, valor)| lista[pos] != *valor) {
            return false;
        }
        let postos: Vec<usize> = v.por.iter().map(|x| x.0).collect();
        let mut tradutor = Tradutor::novo(v.tirar.iter().map(|x| x.0).collect(), &postos);
        let mut t = 0;
        for &(pos, chegada, delta) in &v.mudar {
            // Um alterado não pode ser um dos tirados.
            while t < v.tirar.len() && v.tirar[t].0 < pos {
                t += 1;
            }
            if t < v.tirar.len() && v.tirar[t].0 == pos {
                return false;
            }
            if !lista[pos].confere(delta, direto) || tradutor.para_chegada(pos) != chegada {
                return false;
            }
        }
        true
    }

    /// Leva a lista de `antes` para `depois` (`direto`) ou o contrário. **Confira antes**
    /// ([`conferir`](Self::conferir)): com uma diferença que não confere, o resultado é
    /// indefinido (mas sem pânico nem comportamento inseguro).
    pub fn aplicar(&self, lista: &mut Vec<T>, direto: bool) {
        if self.e_vazia() {
            return;
        }
        let v = self.vistas(direto);
        for &(pos, _, delta) in &v.mudar {
            if let Some(e) = lista.get_mut(pos) {
                if direto {
                    e.aplicar(delta);
                } else {
                    e.reverter(delta);
                }
            }
        }
        let mudancas = v.tirar.len() + v.por.len();
        if mudancas == 0 {
            return;
        }
        if mudancas <= LIMITE_REMOCAO_ISOLADA {
            for &(pos, _) in v.tirar.iter().rev() {
                if pos < lista.len() {
                    lista.remove(pos);
                }
            }
            for &(pos, valor) in &v.por {
                let pos = pos.min(lista.len());
                lista.insert(pos, valor.clone());
            }
            return;
        }
        // Muitas mudanças: refaz a lista numa passada.
        let antigos = std::mem::take(lista);
        let mut nova = Vec::with_capacity(v.destino);
        let (mut t, mut p) = (0, 0);
        for (i, x) in antigos.into_iter().enumerate() {
            if t < v.tirar.len() && v.tirar[t].0 == i {
                t += 1;
                continue;
            }
            while p < v.por.len() && v.por[p].0 == nova.len() {
                nova.push(v.por[p].1.clone());
                p += 1;
            }
            nova.push(x);
        }
        while p < v.por.len() {
            nova.push(v.por[p].1.clone());
            p += 1;
        }
        *lista = nova;
    }

    /// Junta esta diferença (`A -> B`) com a seguinte (`B -> C`) numa só (`A -> C`). `None` se
    /// a seguinte não continua esta: tamanhos que não se encaixam, valor removido que não é o
    /// que a primeira deixou, mudança que não parte do estado a que a primeira chegou.
    pub fn compor(&self, seguinte: &Self) -> Option<Self> {
        if self.e_vazia() {
            return Some(seguinte.clone());
        }
        if seguinte.e_vazia() {
            return Some(self.clone());
        }
        if self.depois != seguinte.antes {
            return None;
        }
        // Índices pelas posições em B.
        let ins1: HashMap<usize, &Inserido<T>> = self.inseridos.iter().map(|i| (i.em, i)).collect();
        let alt1: HashMap<usize, &Alterado<T::Delta>> =
            self.alterados.iter().map(|a| (a.em, a)).collect();
        let rem2: HashMap<usize, &Removido<T>> =
            seguinte.removidos.iter().map(|r| (r.de, r)).collect();
        let alt2: HashMap<usize, &Alterado<T::Delta>> =
            seguinte.alterados.iter().map(|a| (a.de, a)).collect();

        let mut removidos: Vec<Removido<T>> = self.removidos.clone();
        let mut inseridos: Vec<Inserido<T>> = Vec::new();
        let mut alterados: Vec<Alterado<T::Delta>> = Vec::new();

        // Tradutores: de B para A (inverso da primeira) e de B para C (a segunda).
        let em_b_inseridos: Vec<usize> = self.inseridos.iter().map(|i| i.em).collect();
        let rem1_a: Vec<usize> = self.removidos.iter().map(|r| r.de).collect();
        let ins2_c: Vec<usize> = seguinte.inseridos.iter().map(|i| i.em).collect();
        let rem2_b: Vec<usize> = seguinte.removidos.iter().map(|r| r.de).collect();

        // Os alterados da primeira (já têm A e B): precisam da posição em C, ou somem se a
        // segunda os remove.
        let mut b_para_c = Tradutor::novo(rem2_b.clone(), &ins2_c);
        for a1 in &self.alterados {
            if let Some(r2) = rem2.get(&a1.em) {
                // Alterado e depois removido: some do meio, fica removido de A.
                let mut valor = r2.valor.clone();
                if !valor.confere(&a1.delta, false) {
                    return None;
                }
                valor.reverter(&a1.delta);
                removidos.push(Removido { de: a1.de, valor });
            } else if let Some(a2) = alt2.get(&a1.em) {
                if let Some(delta) = T::compor(&a1.delta, &a2.delta)? {
                    alterados.push(Alterado {
                        de: a1.de,
                        em: a2.em,
                        delta,
                    });
                }
            } else {
                alterados.push(Alterado {
                    de: a1.de,
                    em: b_para_c.para_chegada(a1.em),
                    delta: a1.delta.clone(),
                });
            }
        }

        // Os removidos da segunda: elementos de B. Se nasceram na primeira, somem; se foram
        // alterados pela primeira, já tratados; senão vieram de A sem mudar.
        let mut b_para_a = TradutorInverso::novo(em_b_inseridos.clone(), &rem1_a);
        for r2 in &seguinte.removidos {
            if let Some(i1) = ins1.get(&r2.de) {
                if i1.valor != r2.valor {
                    return None;
                }
            } else if !alt1.contains_key(&r2.de) {
                removidos.push(Removido {
                    de: b_para_a.para_origem(r2.de),
                    valor: r2.valor.clone(),
                });
            }
        }

        // Os alterados da segunda: se a primeira os inseriu, entram inseridos já alterados;
        // se a primeira os alterou, já tratados; senão vieram de A sem mudar.
        let mut b_para_a = TradutorInverso::novo(em_b_inseridos.clone(), &rem1_a);
        for a2 in &seguinte.alterados {
            if let Some(i1) = ins1.get(&a2.de) {
                let mut valor = i1.valor.clone();
                if !valor.confere(&a2.delta, true) {
                    return None;
                }
                valor.aplicar(&a2.delta);
                inseridos.push(Inserido { em: a2.em, valor });
            } else if !alt1.contains_key(&a2.de) {
                alterados.push(Alterado {
                    de: b_para_a.para_origem(a2.de),
                    em: a2.em,
                    delta: a2.delta.clone(),
                });
            }
        }

        // Os inseridos da primeira que a segunda deixou como estão.
        let mut b_para_c = Tradutor::novo(rem2_b, &ins2_c);
        for i1 in &self.inseridos {
            if rem2.contains_key(&i1.em) || alt2.contains_key(&i1.em) {
                continue;
            }
            inseridos.push(Inserido {
                em: b_para_c.para_chegada(i1.em),
                valor: i1.valor.clone(),
            });
        }
        // Os inseridos da segunda.
        inseridos.extend(seguinte.inseridos.iter().cloned());

        removidos.sort_by_key(|r| r.de);
        inseridos.sort_by_key(|i| i.em);
        alterados.sort_by_key(|a| a.de);
        Some(
            DiferencaLista {
                antes: self.antes,
                depois: seguinte.depois,
                removidos,
                inseridos,
                alterados,
            }
            .normalizada(),
        )
    }
}

/// Traduz posições de B (a lista depois da primeira) para A (antes dela), só para os
/// elementos que a primeira não inseriu. Chamadas em ordem crescente.
struct TradutorInverso<'a> {
    inseridos: Vec<usize>,
    removidos: &'a [usize],
    i: usize,
    r: usize,
}

impl<'a> TradutorInverso<'a> {
    fn novo(inseridos: Vec<usize>, removidos: &'a [usize]) -> Self {
        TradutorInverso {
            inseridos,
            removidos,
            i: 0,
            r: 0,
        }
    }

    fn para_origem(&mut self, pos: usize) -> usize {
        while self.i < self.inseridos.len() && self.inseridos[self.i] < pos {
            self.i += 1;
        }
        let mut p = pos - self.i + self.r;
        while self.r < self.removidos.len() && self.removidos[self.r] <= p {
            p += 1;
            self.r += 1;
        }
        p
    }
}

/// As posições crescem estritamente e ficam abaixo do limite?
fn estritamente_crescente(posicoes: impl Iterator<Item = usize>, limite: usize) -> bool {
    let mut anterior: Option<usize> = None;
    for p in posicoes {
        if p >= limite || anterior.is_some_and(|a| a >= p) {
            return false;
        }
        anterior = Some(p);
    }
    true
}

/// Decide o que fazer quando `antes[i]` e `depois[j]` não são o mesmo elemento.
fn decidir<T: Elemento>(
    antes: &[T],
    depois: &[T],
    i: usize,
    j: usize,
    mapas: &mut Option<Mapas<T::Chave>>,
) -> Passo {
    let (na, nd) = (antes.len(), depois.len());
    let remover = (1..=JANELA)
        .take_while(|d| i + d < na)
        .find(|&d| antes[i + d].mesma_chave(&depois[j]));
    let inserir = (1..=JANELA)
        .take_while(|d| j + d < nd)
        .find(|&d| antes[i].mesma_chave(&depois[j + d]));
    match (remover, inserir) {
        (Some(r), Some(k)) => {
            return if r <= k {
                Passo::Remover(r)
            } else {
                Passo::Inserir(k)
            };
        }
        (Some(r), None) => return Passo::Remover(r),
        (None, Some(k)) => return Passo::Inserir(k),
        (None, None) => {}
    }
    // Um elemento trocado por outro (o resto continua igual).
    if i + 1 < na && j + 1 < nd && antes[i + 1].mesma_chave(&depois[j + 1]) {
        return Passo::Trocar;
    }
    // Mudança grande ou espalhada: usa as posições de cada chave nas duas listas.
    let m = mapas.get_or_insert_with(|| {
        let mut em_antes = HashMap::with_capacity(na);
        for (k, e) in antes.iter().enumerate() {
            em_antes.entry(e.chave()).or_insert(k);
        }
        let mut em_depois = HashMap::with_capacity(nd);
        for (k, e) in depois.iter().enumerate() {
            em_depois.entry(e.chave()).or_insert(k);
        }
        Mapas {
            em_antes,
            em_depois,
        }
    });
    let onde_vai = m.em_depois.get(&antes[i].chave()).copied();
    let de_onde_veio = m.em_antes.get(&depois[j].chave()).copied();
    match (onde_vai, de_onde_veio) {
        (None, _) => Passo::Remover(1),
        // `antes[i]` já foi posto mais atrás (foi movido para a frente).
        (Some(p), _) if p < j => Passo::Remover(1),
        (_, None) => Passo::Inserir(1),
        // `depois[j]` veio de um lugar de `antes` que já passou.
        (_, Some(q)) if q < i => Passo::Inserir(1),
        (Some(p), Some(q)) => {
            if p - j >= q - i {
                Passo::Remover(1)
            } else {
                Passo::Inserir(1)
            }
        }
    }
}
