//! Sugestão de eletrodutos (E4, parte 1): a conta pura que propõe os eletrodutos de Luz ou de Força
//! de um nível. Não lê disco, não muda o projeto e não tem tela: devolve só os `Sugerido` que devem
//! existir, todos `Teto`. Quem grava é a sessão.
//!
//! Os passos seguem o contrato E4: quem entra; posições (pontos a menos de 1 mm são uma só); pares
//! recusados; o que já está ligado (quadros entre si e `Manual`); os grupos (circuito ou cômodo);
//! o caminho até o quadro (à moda de Prim); os interruptores (só em Luz); e, em cada eletroduto, o
//! sentido e a flecha.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::construcao::{Comodo, FamiliaDoPonto, Fase, Nivel, Ponto, TipoDePonto};
use crate::eletroduto::{
    Eletroduto, EstadoDoEletroduto, PercursoDoEletroduto, comodo_do_ponto, nivel_do_ponto,
    posicao_do_ponto_em_planta,
};
use crate::geometria::PontoPlanta;
use crate::id::Id;
use crate::projeto::Projeto;

/// Abaixo desta distância, em mm, dois pontos são a mesma posição em planta.
const MESMA_POSICAO_MM: f64 = 1.0;

/// Flecha da curva sugerida, em mm: 15% da distância, entre 100 e 600 mm, no máximo metade da
/// distância, arredondada ao mm inteiro e nunca menor que 1 (D14).
///
/// Exemplos: 2236,07 → 335; 3000 → 450; 4000 → 600; 5000 → 600; 150 → 75.
pub fn flecha_padrao(distancia_mm: f64) -> f64 {
    (distancia_mm * 0.15)
        .clamp(100.0, 600.0)
        .min(distancia_mm / 2.0)
        .round()
        .max(1.0)
}

/// Os eletrodutos `Sugerido` que devem existir para a família (Luz ou Força) no nível, todos
/// `Teto`. Outra família, ou nível sem pontos, dá vazio. Os `Manual` e os `Recusado` não entram
/// na saída: ficam como estão no projeto.
pub fn sugerir_eletrodutos(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    familia: FamiliaDoPonto,
) -> Vec<Eletroduto> {
    if !matches!(familia, FamiliaDoPonto::Luz | FamiliaDoPonto::Forca) {
        return Vec::new();
    }
    let mut calculo = Calculo::novo(projeto, nivel);
    calculo.quem_entra(familia);
    calculo.abre_posicoes();
    calculo.proibe_e_une();
    calculo.grupos();
    calculo.ate_o_quadro();
    if familia == FamiliaDoPonto::Luz {
        calculo.interruptores();
    }
    calculo.saida
}

/// Grupo de um ponto da família: o circuito (aparado e em minúsculas), senão o cômodo, senão o
/// "sem cômodo" do nível. Cada um é um grupo próprio: um circuito com o nome de um cômodo não se
/// mistura com ele.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Grupo {
    Circuito(String),
    Comodo(Id<Comodo>),
    SemComodo,
}

/// Um ponto que entra na conta.
struct Entrada {
    local: PontoPlanta,
    quadro: bool,
    /// `None` para o quadro, que não tem grupo.
    grupo: Option<Grupo>,
    /// Primeira letra de comando (a da tecla que acende a luz).
    comando: Option<String>,
}

/// Uma ligação possível entre duas posições: a distância, o par de identificadores (menor e
/// maior) que desempata, e os pontos que representam cada posição no eletroduto.
#[derive(Clone)]
struct Liga {
    distancia: f64,
    menor: Id<Ponto>,
    maior: Id<Ponto>,
    de: usize,
    para: usize,
    r_de: Id<Ponto>,
    r_para: Id<Ponto>,
}

impl Liga {
    /// Ordem de escolha: a mais curta e, no empate, o par de identificadores (menor, maior).
    fn ordem(&self, outra: &Liga) -> Ordering {
        self.distancia
            .total_cmp(&outra.distancia)
            .then_with(|| (self.menor, self.maior).cmp(&(outra.menor, outra.maior)))
    }

    fn precede(&self, outra: &Liga) -> bool {
        self.ordem(outra) == Ordering::Less
    }
}

/// Uma posição em planta: os pontos a menos de 1 mm da âncora (o primeiro aberto).
struct Posicao {
    ancora: PontoPlanta,
    /// Pontos desta posição, por `Id`: o primeiro é o de menor identificador.
    pontos: Vec<Id<Ponto>>,
}

/// Estado da conta de um nível e uma família. Cada passo do contrato é um método.
struct Calculo<'a> {
    projeto: &'a Projeto,
    nivel: Option<Id<Nivel>>,
    entradas: BTreeMap<Id<Ponto>, Entrada>,
    /// Locais dos quadros que entram.
    quadros: Vec<PontoPlanta>,
    posicoes: Vec<Posicao>,
    pos_de: BTreeMap<Id<Ponto>, usize>,
    /// União e busca: `pai[i]` é a posição de que `i` faz parte.
    pai: Vec<usize>,
    /// Pares de posições (índices ordenados) com um eletroduto `Recusado` entre pontos deles.
    proibidos: BTreeSet<(usize, usize)>,
    recusados: Vec<(Id<Ponto>, Id<Ponto>)>,
    /// Pares `Manual` de todo o projeto, ordenados (menor, maior).
    manuais: BTreeSet<(Id<Ponto>, Id<Ponto>)>,
    saida: Vec<Eletroduto>,
    /// Passo 7: posição de cada ponto de Luz (interruptor ou não) do nível que não é a demolir.
    luz_posicao: BTreeMap<Id<Ponto>, usize>,
    /// Pares de posições de Luz com um `Recusado` entre pontos de Luz. Recusado com ponto de
    /// outra família não entra aqui.
    proibidos_luz: BTreeSet<(usize, usize)>,
    /// Pares (interruptor, luz) já ligados neste passo.
    ligados: BTreeSet<(Id<Ponto>, Id<Ponto>)>,
}

impl<'a> Calculo<'a> {
    fn novo(projeto: &'a Projeto, nivel: Option<Id<Nivel>>) -> Calculo<'a> {
        let recusados = projeto
            .eletrodutos()
            .iter()
            .filter(|(_, e)| e.estado == EstadoDoEletroduto::Recusado)
            .map(|(_, e)| (e.a, e.b))
            .collect();
        let manuais = projeto
            .eletrodutos()
            .iter()
            .filter(|(_, e)| e.estado == EstadoDoEletroduto::Manual)
            .map(|(_, e)| ordem_ids(e.a, e.b))
            .collect();
        Calculo {
            projeto,
            nivel,
            entradas: BTreeMap::new(),
            quadros: Vec::new(),
            posicoes: Vec::new(),
            pos_de: BTreeMap::new(),
            pai: Vec::new(),
            proibidos: BTreeSet::new(),
            recusados,
            manuais,
            saida: Vec::new(),
            luz_posicao: BTreeMap::new(),
            proibidos_luz: BTreeSet::new(),
            ligados: BTreeSet::new(),
        }
    }

    /// Passo 1: os pontos da família no nível, sem interruptor e sem o que é a demolir, e os
    /// quadros do nível que não são a demolir. Ponto sem posição em planta fica fora.
    fn quem_entra(&mut self, familia: FamiliaDoPonto) {
        let projeto = self.projeto;
        for (id, ponto) in projeto.pontos().iter() {
            if ponto.fase == Fase::Demolir || nivel_do_ponto(projeto, ponto) != self.nivel {
                continue;
            }
            let quadro = ponto.tipo.familia() == FamiliaDoPonto::Quadro;
            let da_familia = ponto.tipo.familia() == familia && !eh_interruptor(ponto.tipo);
            if !quadro && !da_familia {
                continue;
            }
            let Some(local) = posicao_do_ponto_em_planta(projeto, ponto) else {
                continue;
            };
            if quadro {
                self.quadros.push(local);
            }
            let grupo = if quadro {
                None
            } else {
                Some(grupo_do_ponto(projeto, ponto))
            };
            self.entradas.insert(
                id,
                Entrada {
                    local,
                    quadro,
                    grupo,
                    comando: ponto.comandos.first().cloned(),
                },
            );
        }
    }

    /// Passo 2: cada ponto, por `Id`, vai para a posição já aberta a menos de 1 mm dele, senão
    /// abre uma. Cada posição começa com a âncora do primeiro ponto que a abriu.
    fn abre_posicoes(&mut self) {
        for (id, entrada) in &self.entradas {
            let aberta = self
                .posicoes
                .iter()
                .position(|p| distancia(p.ancora, entrada.local) < MESMA_POSICAO_MM);
            let indice = match aberta {
                Some(i) => i,
                None => {
                    self.posicoes.push(Posicao {
                        ancora: entrada.local,
                        pontos: Vec::new(),
                    });
                    self.posicoes.len() - 1
                }
            };
            self.posicoes[indice].pontos.push(*id);
            self.pos_de.insert(*id, indice);
        }
        self.pai = (0..self.posicoes.len()).collect();
    }

    /// Passos 3 e 4: os pares recusados viram proibidos; quadros se unem entre si; cada `Manual`
    /// entre dois pontos que entram une as duas posições.
    fn proibe_e_une(&mut self) {
        for &(a, b) in &self.recusados {
            let posicoes = self
                .pos_de
                .get(&a)
                .copied()
                .zip(self.pos_de.get(&b).copied());
            if let Some((pa, pb)) = posicoes.filter(|(pa, pb)| pa != pb) {
                self.proibidos.insert(ordem_par(pa, pb));
            }
        }
        let quadros: Vec<usize> = self
            .entradas
            .iter()
            .filter(|(_, e)| e.quadro)
            .map(|(id, _)| self.pos_de[id])
            .collect();
        if let Some(&primeiro) = quadros.first() {
            for &q in &quadros {
                self.une(primeiro, q);
            }
        }
        let pares: Vec<(usize, usize)> = self
            .manuais
            .iter()
            .filter_map(|&(a, b)| Some((*self.pos_de.get(&a)?, *self.pos_de.get(&b)?)))
            .collect();
        for (pa, pb) in pares {
            self.une(pa, pb);
        }
    }

    /// Passo 5: pares de posições com um grupo em comum e não proibidos, todos os grupos de uma
    /// vez, do mais curto para o mais longe; cria o par se as duas estão em partes diferentes.
    fn grupos(&mut self) {
        let mut por_grupo: BTreeMap<Grupo, BTreeMap<usize, Id<Ponto>>> = BTreeMap::new();
        for (id, entrada) in &self.entradas {
            if let Some(grupo) = &entrada.grupo {
                let posicao = self.pos_de[id];
                por_grupo
                    .entry(grupo.clone())
                    .or_default()
                    .entry(posicao)
                    .or_insert(*id);
            }
        }
        let mut candidatas = Vec::new();
        for membros in por_grupo.values() {
            let lista: Vec<(usize, Id<Ponto>)> = membros.iter().map(|(p, r)| (*p, *r)).collect();
            for (i, &(pa, ra)) in lista.iter().enumerate() {
                for &(pb, rb) in &lista[i + 1..] {
                    if let Some(liga) = self.liga_com(pa, ra, pb, rb) {
                        candidatas.push(liga);
                    }
                }
            }
        }
        candidatas.sort_by(Liga::ordem);
        for liga in candidatas {
            if self.une(liga.de, liga.para) {
                let eletroduto = self.ligacao(liga.de, liga.r_de, liga.para, liga.r_para);
                self.saida.push(eletroduto);
            }
        }
    }

    /// Passo 6: a parte que contém os quadros (ou, sem quadro, a do ponto de menor identificador)
    /// cresce com o par mais curto entre uma posição ligada e outra de fora, à moda de Prim. As
    /// partes sem par permitido ficam soltas.
    fn ate_o_quadro(&mut self) {
        let n = self.posicoes.len();
        let semente = match self
            .entradas
            .iter()
            .find(|(_, e)| e.quadro)
            .or_else(|| self.entradas.iter().next())
        {
            Some((id, _)) => self.pos_de[id],
            None => return,
        };
        let raiz_semente = self.raiz(semente);
        let mut dentro: Vec<bool> = Vec::with_capacity(n);
        for i in 0..n {
            let raiz_i = self.raiz(i);
            dentro.push(raiz_i == raiz_semente);
        }
        let mut melhor: Vec<Option<Liga>> = vec![None; n];
        let ja_dentro: Vec<usize> = (0..n).filter(|&i| dentro[i]).collect();
        for x in ja_dentro {
            self.melhora(&mut melhor, &dentro, x);
        }
        loop {
            let mut escolhida: Option<Liga> = None;
            for (q, atual) in melhor.iter().enumerate() {
                if dentro[q] {
                    continue;
                }
                if let Some(liga) = atual
                    .as_ref()
                    .filter(|l| escolhida.as_ref().is_none_or(|e| l.precede(e)))
                {
                    escolhida = Some(liga.clone());
                }
            }
            let Some(liga) = escolhida else {
                break;
            };
            let eletroduto = self.ligacao(liga.de, liga.r_de, liga.para, liga.r_para);
            self.saida.push(eletroduto);
            let raiz_fora = self.raiz(liga.para);
            let mut novos = Vec::new();
            for (i, &dentro_i) in dentro.iter().enumerate() {
                if !dentro_i && self.raiz(i) == raiz_fora {
                    novos.push(i);
                }
            }
            for &i in &novos {
                dentro[i] = true;
            }
            self.une(liga.de, liga.para);
            for i in novos {
                self.melhora(&mut melhor, &dentro, i);
            }
        }
    }

    /// Passo 7: para cada grupo de interruptores do nível com a mesma posição e a mesma letra, liga
    /// o de menor Id à luz mais perto cuja primeira letra é essa. Um `Manual` com qualquer
    /// interruptor do grupo e uma dessas luzes impede a sugestão. As posições e os pares proibidos
    /// de Luz são calculados uma vez, antes do laço.
    fn interruptores(&mut self) {
        let projeto = self.projeto;
        self.calcula_posicoes_de_luz();
        let mut candidatas: BTreeMap<String, Vec<(Id<Ponto>, PontoPlanta, usize)>> =
            BTreeMap::new();
        for (id, e) in &self.entradas {
            if e.quadro {
                continue;
            }
            let (Some(letra), Some(&pos)) = (&e.comando, self.luz_posicao.get(id)) else {
                continue;
            };
            candidatas
                .entry(letra.clone())
                .or_default()
                .push((*id, e.local, pos));
        }
        // Por Id, então o primeiro de cada grupo é o de menor Id.
        type Membros = Vec<(Id<Ponto>, PontoPlanta)>;
        let mut grupos: BTreeMap<(usize, String), Membros> = BTreeMap::new();
        for (id, ponto) in projeto.pontos().iter() {
            if !eh_interruptor(ponto.tipo) {
                continue;
            }
            let (Some(&pos), Some(local)) = (
                self.luz_posicao.get(&id),
                posicao_do_ponto_em_planta(projeto, ponto),
            ) else {
                continue;
            };
            for letra in &ponto.comandos {
                grupos
                    .entry((pos, letra.clone()))
                    .or_default()
                    .push((id, local));
            }
        }
        for ((pos, letra), membros) in &grupos {
            let lista = candidatas.get(letra).map_or(&[][..], Vec::as_slice);
            self.liga_interruptor(membros, *pos, lista);
        }
    }

    /// Passo 7, primeira parte: agrupa os pontos de Luz do nível, interruptores incluídos, por
    /// posição (com a mesma regra de 1 mm do passo 2) e marca os pares de posições ligados por um
    /// `Recusado` entre pontos de Luz.
    fn calcula_posicoes_de_luz(&mut self) {
        let projeto = self.projeto;
        let mut ancoras: Vec<PontoPlanta> = Vec::new();
        for (id, ponto) in projeto.pontos().iter() {
            if ponto.fase == Fase::Demolir
                || ponto.tipo.familia() != FamiliaDoPonto::Luz
                || nivel_do_ponto(projeto, ponto) != self.nivel
            {
                continue;
            }
            let Some(local) = posicao_do_ponto_em_planta(projeto, ponto) else {
                continue;
            };
            let indice = match ancoras
                .iter()
                .position(|a| distancia(*a, local) < MESMA_POSICAO_MM)
            {
                Some(i) => i,
                None => {
                    ancoras.push(local);
                    ancoras.len() - 1
                }
            };
            self.luz_posicao.insert(id, indice);
        }
        for &(a, b) in &self.recusados {
            if let (Some(&pa), Some(&pb)) = (self.luz_posicao.get(&a), self.luz_posicao.get(&b)) {
                self.proibidos_luz.insert(ordem_par(pa, pb));
            }
        }
    }

    /// Liga o grupo de interruptores (o primeiro é o de menor Id) à luz mais perto entre as
    /// `candidatas` da letra. Não liga se algum interruptor do grupo tem `Manual` com uma delas, se a
    /// luz já tem par com o interruptor, se há `Recusado` entre as posições, ou se a mais perto está
    /// a menos de 1 mm.
    fn liga_interruptor(
        &mut self,
        membros: &[(Id<Ponto>, PontoPlanta)],
        pos: usize,
        candidatas: &[(Id<Ponto>, PontoPlanta, usize)],
    ) {
        let (interruptor, local) = membros[0];
        let manual_no_grupo = membros.iter().any(|&(s, _)| {
            candidatas
                .iter()
                .any(|&(luz, _, _)| self.manuais.contains(&ordem_ids(s, luz)))
        });
        if manual_no_grupo {
            return;
        }
        let validas: Vec<(f64, Id<Ponto>)> = candidatas
            .iter()
            .filter(|&&(luz, _, pos_luz)| {
                !self.ligados.contains(&ordem_ids(interruptor, luz))
                    && !self.proibidos_luz.contains(&ordem_par(pos, pos_luz))
            })
            .map(|&(luz, lugar, _)| (distancia(local, lugar), luz))
            .collect();
        let escolhida = validas
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((dist, luz)) = escolhida.filter(|(d, _)| *d >= MESMA_POSICAO_MM) {
            self.ligados.insert(ordem_ids(interruptor, luz));
            self.saida.push(Eletroduto {
                a: interruptor,
                b: luz,
                percurso: PercursoDoEletroduto::Teto,
                flecha: flecha_padrao(dist),
                estado: EstadoDoEletroduto::Sugerido,
            });
        }
    }

    /// A ligação entre as posições `x` e `y`, se não é proibida: a distância e os pontos que as
    /// representam.
    fn liga_com(&self, de: usize, r_de: Id<Ponto>, para: usize, r_para: Id<Ponto>) -> Option<Liga> {
        if self.proibidos.contains(&ordem_par(de, para)) {
            return None;
        }
        Some(Liga {
            distancia: distancia(self.posicoes[de].ancora, self.posicoes[para].ancora),
            menor: r_de.min(r_para),
            maior: r_de.max(r_para),
            de,
            para,
            r_de,
            r_para,
        })
    }

    /// Guarda, para cada posição de fora, a melhor ligação com as que já estão dentro, contando a
    /// partir de `x`, que acabou de entrar.
    fn melhora(&self, melhor: &mut [Option<Liga>], dentro: &[bool], x: usize) {
        let rx = self.representante(x);
        for (q, (&dentro_q, atual)) in dentro.iter().zip(melhor.iter_mut()).enumerate() {
            if dentro_q {
                continue;
            }
            let Some(nova) = self.liga_com(x, rx, q, self.representante(q)) else {
                continue;
            };
            if atual.as_ref().is_none_or(|a| nova.precede(a)) {
                *atual = Some(nova);
            }
        }
    }

    /// O ponto que representa a posição num eletroduto: o de menor identificador.
    fn representante(&self, posicao: usize) -> Id<Ponto> {
        self.posicoes[posicao].pontos[0]
    }

    /// Cria o eletroduto entre as posições `x` e `y` e escolhe o sentido (D14): a ponta mais perto
    /// do quadro mais próximo; sem quadro, a mais perto do ponto de menor identificador; empate,
    /// a de menor identificador.
    fn ligacao(&self, x: usize, rx: Id<Ponto>, y: usize, ry: Id<Ponto>) -> Eletroduto {
        let (px, py) = (self.posicoes[x].ancora, self.posicoes[y].ancora);
        let (a, b) = self.sentido(px, rx, py, ry);
        Eletroduto {
            a,
            b,
            percurso: PercursoDoEletroduto::Teto,
            flecha: flecha_padrao(distancia(px, py)),
            estado: EstadoDoEletroduto::Sugerido,
        }
    }

    fn sentido(
        &self,
        px: PontoPlanta,
        rx: Id<Ponto>,
        py: PontoPlanta,
        ry: Id<Ponto>,
    ) -> (Id<Ponto>, Id<Ponto>) {
        let (dx, dy) = if self.quadros.is_empty() {
            match self.referencia() {
                Some(r) => (distancia(px, r), distancia(py, r)),
                None => (0.0, 0.0),
            }
        } else {
            (self.mais_perto_de_quadro(px), self.mais_perto_de_quadro(py))
        };
        let x_primeiro = match dx.total_cmp(&dy) {
            Ordering::Less => true,
            Ordering::Greater => false,
            Ordering::Equal => rx < ry,
        };
        if x_primeiro { (rx, ry) } else { (ry, rx) }
    }

    fn mais_perto_de_quadro(&self, p: PontoPlanta) -> f64 {
        self.quadros
            .iter()
            .map(|q| distancia(p, *q))
            .fold(f64::INFINITY, f64::min)
    }

    /// Local do ponto de menor identificador que entra.
    fn referencia(&self) -> Option<PontoPlanta> {
        self.entradas.values().next().map(|e| e.local)
    }

    /// Raiz da posição `i` na união e busca, com compressão de caminho.
    fn raiz(&mut self, mut i: usize) -> usize {
        while self.pai[i] != i {
            self.pai[i] = self.pai[self.pai[i]];
            i = self.pai[i];
        }
        i
    }

    /// Une as partes de `a` e `b`; `true` se estavam separadas.
    fn une(&mut self, a: usize, b: usize) -> bool {
        let (ra, rb) = (self.raiz(a), self.raiz(b));
        if ra == rb {
            return false;
        }
        self.pai[ra] = rb;
        true
    }
}

fn eh_interruptor(tipo: TipoDePonto) -> bool {
    matches!(
        tipo,
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo
    )
}

fn grupo_do_ponto(projeto: &Projeto, ponto: &Ponto) -> Grupo {
    let circuito = ponto
        .circuito
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if !circuito.is_empty() {
        return Grupo::Circuito(circuito);
    }
    match comodo_do_ponto(projeto, ponto) {
        Some(comodo) => Grupo::Comodo(comodo),
        None => Grupo::SemComodo,
    }
}

fn distancia(p: PontoPlanta, q: PontoPlanta) -> f64 {
    (p.x - q.x).hypot(p.y - q.y)
}

fn ordem_par(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn ordem_ids(a: Id<Ponto>, b: Id<Ponto>) -> (Id<Ponto>, Id<Ponto>) {
    (a.min(b), a.max(b))
}
