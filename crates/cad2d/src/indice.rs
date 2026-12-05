//! Índice das entidades do documento: `Id` → posição (lista e índice na lista), e a contagem de
//! quem usa cada bloco `*D`.
//!
//! Achar uma entidade pelo `Id` é uma varredura linear em todas as listas (modelo, blocos e
//! folhas). Quem faz isso muitas vezes (redesenhar milhares de cotas, a seleção da etapa 3) fica
//! quadrático. O [`IndiceEntidades`] é montado **uma vez** a partir de um `&Documento2D`, em tempo
//! linear, e responde cada busca em tempo constante.
//!
//! # O que invalida o índice
//!
//! O índice guarda posições, não referências: ele **não segura** o documento (por isso o documento
//! pode ser mudado entre as buscas). As buscas que devolvem a entidade ([`IndiceEntidades::entidade`],
//! [`IndiceEntidades::cota`] e as `_mut`) conferem que a entidade ainda está na posição guardada e
//! devolvem `None` se não está (a posição ficou velha); quem recebe `None` pode chamar
//! [`IndiceEntidades::reconstruir`] e tentar de novo. O que deixa uma posição velha:
//!
//! - tirar, inserir ou reordenar entidades de uma lista (as seguintes mudam de índice);
//! - trocar **todo** o conteúdo de um bloco (as entidades do bloco ficam com `Id` novos): só as
//!   posições daquele bloco ficam velhas, as outras listas continuam valendo;
//! - tirar ou reordenar blocos ou folhas (o `usize` de `Bloco` e `Folha` é a posição na lista).
//!
//! **Não** invalida: acrescentar blocos ou folhas no fim, mudar os campos de uma entidade (o `Id`
//! não muda) e mudar tabelas (camadas, estilos). O redesenho das cotas só troca o conteúdo de
//! blocos `*D` e acrescenta blocos no fim, então um índice montado antes dele continua valendo
//! para as cotas do modelo e das folhas.
//!
//! # `Id` repetido
//!
//! O `Id` deveria ser único, mas um arquivo ou uma edição ruim pode repeti-lo. O índice guarda a
//! **primeira** entidade na ordem de [`Documento2D::listas`] (modelo, blocos, folhas: a mesma que
//! a busca linear acharia) e expõe as outras em [`IndiceEntidades::duplicadas`]. Nunca dá pânico.

use std::collections::HashMap;

use modelo::{Documento2D, Entidade2D, Forma2D, Id};

/// Em qual lista de entidades do documento a entidade está.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListaRef {
    /// O espaço do modelo (`Documento2D::modelo`).
    Modelo,
    /// O espaço do papel da folha de posição `n` (`Documento2D::folhas[n]`).
    Folha(usize),
    /// O bloco de posição `n` (`Documento2D::blocos[n]`).
    Bloco(usize),
}

impl ListaRef {
    /// A lista no documento, ou `None` se a folha ou o bloco não existe mais.
    pub fn em(self, documento: &Documento2D) -> Option<&[Entidade2D]> {
        match self {
            ListaRef::Modelo => Some(documento.modelo.as_slice()),
            ListaRef::Folha(n) => documento.folhas.get(n).map(|f| f.entidades.as_slice()),
            ListaRef::Bloco(n) => documento.blocos.get(n).map(|b| b.entidades.as_slice()),
        }
    }

    /// A lista no documento, para mudar, ou `None` se a folha ou o bloco não existe mais.
    pub fn em_mut(self, documento: &mut Documento2D) -> Option<&mut Vec<Entidade2D>> {
        match self {
            ListaRef::Modelo => Some(&mut documento.modelo),
            ListaRef::Folha(n) => documento.folhas.get_mut(n).map(|f| &mut f.entidades),
            ListaRef::Bloco(n) => documento.blocos.get_mut(n).map(|b| &mut b.entidades),
        }
    }
}

/// Onde uma entidade está: a lista e o índice dela na lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Posicao {
    pub lista: ListaRef,
    pub indice: usize,
}

/// Um `Id` que aparece em mais de uma entidade do documento: o índice guarda a primeira e
/// devolve aqui cada uma das outras.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duplicada {
    pub id: Id<Entidade2D>,
    /// A que o índice guardou (a primeira na ordem de `Documento2D::listas`).
    pub primeira: Posicao,
    /// A repetição, que as buscas não acham.
    pub repetida: Posicao,
}

/// Índice `Id` → [`Posicao`] de todas as entidades do documento (modelo, blocos e folhas). Ver o
/// módulo para o que o invalida.
#[derive(Clone, Debug, Default)]
pub struct IndiceEntidades {
    /// Na ordem de `Documento2D::listas` (modelo, blocos, folhas), sem as repetidas.
    ordem: Vec<(Id<Entidade2D>, Posicao)>,
    /// Id → posição em `ordem`.
    mapa: HashMap<Id<Entidade2D>, usize>,
    duplicadas: Vec<Duplicada>,
    /// Quantas entidades o documento tinha quando o índice foi montado (com as repetidas).
    total: usize,
}

impl IndiceEntidades {
    /// Monta o índice do documento: uma passada por todas as listas.
    pub fn novo(documento: &Documento2D) -> Self {
        let mut indice = IndiceEntidades::default();
        indice.reconstruir(documento);
        indice
    }

    /// Refaz o índice a partir do documento (depois de mudar as listas).
    pub fn reconstruir(&mut self, documento: &Documento2D) {
        self.ordem.clear();
        self.mapa.clear();
        self.duplicadas.clear();
        self.total = 0;
        let listas = std::iter::once((ListaRef::Modelo, documento.modelo.as_slice()))
            .chain(
                documento
                    .blocos
                    .iter()
                    .enumerate()
                    .map(|(n, b)| (ListaRef::Bloco(n), b.entidades.as_slice())),
            )
            .chain(
                documento
                    .folhas
                    .iter()
                    .enumerate()
                    .map(|(n, f)| (ListaRef::Folha(n), f.entidades.as_slice())),
            );
        for (lista, entidades) in listas {
            self.total += entidades.len();
            for (indice, e) in entidades.iter().enumerate() {
                let posicao = Posicao { lista, indice };
                match self.mapa.get(&e.id) {
                    Some(&k) => self.duplicadas.push(Duplicada {
                        id: e.id,
                        primeira: self.ordem[k].1,
                        repetida: posicao,
                    }),
                    None => {
                        self.mapa.insert(e.id, self.ordem.len());
                        self.ordem.push((e.id, posicao));
                    }
                }
            }
        }
    }

    /// Quantos `Id` distintos o índice tem.
    pub fn len(&self) -> usize {
        self.ordem.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ordem.is_empty()
    }

    /// Quantas entidades o documento tinha quando o índice foi montado, contando as de `Id`
    /// repetido (é `len() + duplicadas().len()`).
    pub fn total_de_entidades(&self) -> usize {
        self.total
    }

    /// O `Id` está no índice?
    pub fn contem(&self, id: Id<Entidade2D>) -> bool {
        self.mapa.contains_key(&id)
    }

    /// Onde o índice guardou a entidade (sem conferir o documento).
    pub fn posicao(&self, id: Id<Entidade2D>) -> Option<Posicao> {
        self.mapa.get(&id).map(|&k| self.ordem[k].1)
    }

    /// Todos os `Id` e posições, na ordem de `Documento2D::listas` (modelo, blocos, folhas) e,
    /// dentro de cada lista, na ordem da lista. Sem as repetidas.
    pub fn iter(&self) -> impl Iterator<Item = (Id<Entidade2D>, Posicao)> + '_ {
        self.ordem.iter().copied()
    }

    /// Os `Id` que aparecem em mais de uma entidade (cada repetição, na ordem em que foi achada).
    pub fn duplicadas(&self) -> &[Duplicada] {
        &self.duplicadas
    }

    /// A entidade, conferindo que ela ainda está na posição guardada. `None` se o `Id` não está no
    /// índice ou se o documento mudou e a posição ficou velha (então vale reconstruir).
    pub fn entidade<'a>(
        &self,
        documento: &'a Documento2D,
        id: Id<Entidade2D>,
    ) -> Option<&'a Entidade2D> {
        let p = self.posicao(id)?;
        p.lista.em(documento)?.get(p.indice).filter(|e| e.id == id)
    }

    /// Como [`IndiceEntidades::entidade`], para mudar.
    pub fn entidade_mut<'a>(
        &self,
        documento: &'a mut Documento2D,
        id: Id<Entidade2D>,
    ) -> Option<&'a mut Entidade2D> {
        let p = self.posicao(id)?;
        p.lista
            .em_mut(documento)?
            .get_mut(p.indice)
            .filter(|e| e.id == id)
    }

    /// A cota com o `Id` (o mesmo que `documento::cota_por_id`, em tempo constante).
    pub fn cota<'a>(
        &self,
        documento: &'a Documento2D,
        id: Id<Entidade2D>,
    ) -> Option<&'a modelo::Cota> {
        match &self.entidade(documento, id)?.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        }
    }

    /// Como [`IndiceEntidades::cota`], para mudar (o mesmo que `documento::cota_por_id_mut`).
    pub fn cota_mut<'a>(
        &self,
        documento: &'a mut Documento2D,
        id: Id<Entidade2D>,
    ) -> Option<&'a mut modelo::Cota> {
        match &mut self.entidade_mut(documento, id)?.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        }
    }

    /// Todas as posições guardadas ainda têm a entidade do `Id` (o documento não mudou nas
    /// listas desde a montagem)? Custo linear; serve a testes e a quem quer decidir se
    /// reconstrói.
    pub fn confere(&self, documento: &Documento2D) -> bool {
        self.ordem
            .iter()
            .all(|(id, _)| self.entidade(documento, *id).is_some())
    }
}

// ---------------------------------------------------------------------------------------
// Uso dos blocos `*D`
// ---------------------------------------------------------------------------------------

/// O nome é de um bloco de cota (`*D...`, sem diferença de maiúsculas)?
pub(crate) fn nome_de_bloco_de_cota(nome: &str) -> bool {
    nome.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("*D"))
}

/// Quantas cotas e inserções (em qualquer lista: modelo, blocos e folhas) usam cada bloco `*D`,
/// pelo nome (sem diferença de maiúsculas ASCII, como o redesenho compara). Só os blocos `*D`
/// entram: é o que o redesenho precisa para saber se o bloco é só de uma cota.
///
/// Montado numa passada. Quem muda o documento avisa pelas funções `somar_*` e `tirar_*` (o
/// redesenho em lote de `cad2d::cotas` faz isso); sem avisar, a contagem fica velha.
#[derive(Clone, Debug, Default)]
pub struct UsoDeBlocos {
    usos: HashMap<String, usize>,
}

impl UsoDeBlocos {
    /// Conta os usos em todas as listas do documento.
    pub fn novo(documento: &Documento2D) -> Self {
        let mut uso = UsoDeBlocos::default();
        for lista in documento.listas() {
            uso.somar_entidades(lista);
        }
        uso
    }

    /// Quantas entidades usam o bloco `nome`.
    pub fn usos(&self, nome: &str) -> usize {
        self.usos
            .get(&nome.to_ascii_lowercase())
            .copied()
            .unwrap_or(0)
    }

    /// O bloco `nome` é um `*D` que no máximo uma entidade usa (a própria cota que o desenha)?
    pub fn exclusivo(&self, nome: &str) -> bool {
        nome_de_bloco_de_cota(nome) && self.usos(nome) <= 1
    }

    /// Soma um uso do bloco `nome` (sem efeito se não é `*D`).
    pub fn somar(&mut self, nome: &str) {
        if nome_de_bloco_de_cota(nome) {
            *self.usos.entry(nome.to_ascii_lowercase()).or_insert(0) += 1;
        }
    }

    /// Tira um uso do bloco `nome` (sem efeito se não é `*D`; nunca fica abaixo de zero).
    pub fn tirar(&mut self, nome: &str) {
        if nome_de_bloco_de_cota(nome) {
            let chave = nome.to_ascii_lowercase();
            if let Some(n) = self.usos.get_mut(&chave) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    self.usos.remove(&chave);
                }
            }
        }
    }

    /// Soma os usos das entidades dadas (cota e inserção).
    pub fn somar_entidades(&mut self, entidades: &[Entidade2D]) {
        for e in entidades {
            match &e.forma {
                Forma2D::Cota(c) => self.somar(&c.nome_bloco),
                Forma2D::Insercao(i) => self.somar(&i.nome_bloco),
                _ => {}
            }
        }
    }

    /// Tira os usos das entidades dadas (as que saíram do documento).
    pub fn tirar_entidades(&mut self, entidades: &[Entidade2D]) {
        for e in entidades {
            match &e.forma {
                Forma2D::Cota(c) => self.tirar(&c.nome_bloco),
                Forma2D::Insercao(i) => self.tirar(&i.nome_bloco),
                _ => {}
            }
        }
    }
}
