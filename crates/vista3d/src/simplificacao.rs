//! Simplificação de malhas pesadas (só decorações importadas; chapas nunca).
//!
//! Colapso de arestas por **erro quadrático** (Garland e Heckbert, 1997, com a ponderação por
//! área), escrito aqui, sem dependência, **determinístico** (nada de relógio, de aleatório nem de
//! iteração sobre `HashMap`: a mesma malha dá sempre a mesma saída, byte a byte) e sem pânico em
//! malha degenerada ou não manifold.
//!
//! # O que preserva
//!
//! - **Bordas abertas e costuras** (aresta de um só triângulo, aresta de três ou mais, e aresta
//!   entre triângulos de **material, cor ou UV diferentes**) são *restrições*. Um vértice com
//!   restrição **nunca se move**: ele só some se for um vértice "de corrente" (exatamente duas
//!   arestas restritas) colapsado sobre o vizinho **ao longo da própria aresta restrita**, e o
//!   custo desse colapso inclui planos de borda (perpendiculares à face, pela aresta) que medem o
//!   quanto a borda se desvia. Vértices de quina da borda e de junção de costuras ficam. Assim
//!   toda posição da borda da saída é uma posição da borda original.
//! - **Não inverte faces**: um colapso só vale se, em todo triângulo que sobra em volta, a normal
//!   nova faz com a antiga um ângulo menor que ~78 graus ([`COS_MINIMO_DA_DOBRA`]) e a área não
//!   some. Também vale a condição de elo (não cria aresta não manifold).
//! - A cor e a aparência de cada triângulo sobrevivente são as dele.
//! - **UV por canto** (malha texturizada): o colapso é de meia-aresta, com a posição de um dos dois
//!   extremos (nunca a posição ótima), e cada canto que troca de vértice recebe o UV do sobrevivente
//!   tirado de uma face da aresta. Um vértice de corrente (restrito dos dois lados) não colapsa,
//!   porque o leque dele tem costura e não há UV único para o sobrevivente. Com isso todo par
//!   (posição, UV) da saída já existe na entrada: a textura não desliza sobre a superfície (defeito
//!   B1 da revisão do PR B). O custo é menos redução que na malha só de cor.
//!
//! # O erro
//!
//! O erro **barato** de cada colapso é a raiz da média (ponderada por área) das distâncias ao
//! quadrado aos planos das faces originais em volta do vértice colapsado. Ele só vale como guia da
//! ordem dos colapsos e como teto aproximado: em malha pouco densa (poucas faces por ondulação) ele
//! **subestima** a distância real em até uma ordem de grandeza (medido: de 1,7 a 20 vezes). Por
//! isso, ao fechar cada nível, o erro **real** é medido ([`medir_desvio`]): distância (de Hausdorff
//! por amostragem, nas duas direções, até [`AMOSTRAS_DA_MEDIDA`] pontos de cada lado) entre a malha
//! original e o nível, e o `erro_mm` do nível é o maior dos dois. Um nível cujo desvio medido
//! passa do erro máximo é descartado. A amostragem não vê o pior ponto de todos (um limite
//! inferior do Hausdorff verdadeiro, em geral a menos de 10 %); o seletor de nível multiplica o
//! erro por [`FATOR_DE_SEGURANCA_DO_ERRO`] (confirmado nos testes contra uma medida densa).
//!
//! # Onde o simplificador não ajuda (limites reais)
//!
//! A preservação de bordas e costuras é uma restrição dura, e há malhas em que quase todo vértice
//! tem restrição. Medido com a configuração padrão (revisão do PR 4):
//!
//! | Malha | Níveis gerados |
//! |---|---|
//! | Esfera fechada de 89 mil triângulos | 3 (20 %, 8 %, 3 %) |
//! | **A mesma esfera com as faces de trás soldadas** (178 800 triângulos, dupla face, comum em exportações do SketchUp) | **nenhum**: cada aresta tem 4 triângulos e toda aresta de 3 ou mais é junção |
//! | **Cor variando por triângulo** (cor "assada" nos vértices) | **nenhum**: cada aresta entre cores diferentes é costura |
//! | **Folhagem** (8 000 folhas de 8 triângulos, abertas) | só 2 níveis (32 000 e 12 800 triângulos): as bordas abertas não se movem |
//!
//! Ou seja, **as plantas, que estão entre as decorações mais pesadas, ganham pouco**, e uma
//! decoração de dupla face soldada ou de cor por triângulo fica na malha completa. Isso não é
//! defeito de correção (a saída nunca fica errada), só de ganho. Melhorias possíveis, fora da fase
//! A: separar as faces de dupla face por orientação (componentes de orientação consistente) antes
//! de simplificar, e tratar cores quase iguais como iguais (tolerância). A cena que só tem
//! objetos assim não ganha nada dos níveis, e o limite de 500 mil triângulos
//! ([`TRIANGULOS_DE_DECORACAO_PARA_GERAR`]) conta os triângulos elegíveis, não os que de fato
//! reduzem.
//!
//! # Tempo
//!
//! Linear no número de colapsos vezes o grau dos vértices (heap com revalidação preguiçosa). Medido
//! em release, numa CPU de 4 núcleos (lavapipe), nas 12 decorações de ~160 mil triângulos do
//! apartamento de teste (3 níveis cada, com a medida do desvio): **~40 s por milhão de triângulos
//! em uma thread** (76 s para 1,9 milhão; 40 a 55 s por milhão de rodada para rodada) e ~21 s por
//! milhão com 2 threads ([`NiveisDaCena::gerar_em_paralelo`], metade dos núcleos). Por objeto de 160
//! mil triângulos (medido com 4 níveis, antes de descartar o de 50 %): ~0,45 s montando o
//! simplificador, 3,5 s nos colapsos e 1,7 s medindo o desvio (a medida era 14 s antes das podas
//! exatas de [`GradeDeTriangulos::distancia`]). Roda em etapas:
//! [`GeradorDeNiveis::avancar`] aceita um orçamento (colapsos; a medida do desvio, o trabalho de
//! colapsos perto de vértices de grau alto e o preparo do simplificador gastam o mesmo orçamento),
//! para o navegador (sem threads) dividir o trabalho em fatias e o app poder cancelar: no
//! apartamento, fatias de 2000 colapsos levam no máximo ~0,56 s (eram 4,2 s). O paralelismo é por
//! objeto (uma decoração única de 2 milhões de triângulos leva ~73 s em um núcleo). No desktop o
//! programa roda numa thread, fora da interface, e a
//! vista usa a malha completa até os níveis ficarem prontos.

use std::borrow::Borrow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::ops::Range;
use std::sync::{Arc, Mutex};

use crate::camera::CameraVista;
use crate::cena::{CenaVista, IdAparencia, MalhaMundo, ReferenciaObjeto};
use crate::matematica::{Caixa3, V3, cruz, distancia, dot, escalar, normalizar, somar, subtrair};

/// Cosseno mínimo entre a normal de um triângulo antes e depois do colapso (0,2 = ~78 graus).
pub const COS_MINIMO_DA_DOBRA: f64 = 0.2;
/// Peso dos planos de borda e de costura (múltiplo do comprimento da aresta ao quadrado).
const PESO_DA_BORDA: f64 = 100.0;
/// Quantas vezes o `erro_mm` (já medido por amostragem) vale como erro projetado na tela: o
/// Hausdorff denso medido nos testes fica em até 1,0 vez o `erro_mm` (a amostragem da medida é
/// mais densa que a dos testes); 1,25 dá folga.
pub const FATOR_DE_SEGURANCA_DO_ERRO: f64 = 1.25;
/// Triângulos a partir dos quais uma decoração ganha níveis (menos que isso, desenha-se inteira).
pub const TRIANGULOS_PARA_TER_NIVEIS: usize = 20_000;
/// Fração de triângulos de cada nível, do mais fino ao mais grosso. **Sem o nível de 50 %**: ele
/// custava 120 dos 195 MiB de GPU dos níveis do apartamento de teste (os níveis não têm índice) e
/// só servia a objetos médios; sem ele a navegação desenha 1,15 milhão de triângulos em vez de
/// 0,87 e poupa 120 MiB.
pub const FRACOES_PADRAO: [f64; 3] = [0.2, 0.08, 0.03];
/// A cena só ganha níveis se as decorações que podem tê-los (importadas, de
/// [`TRIANGULOS_PARA_TER_NIVEIS`] triângulos ou mais, sem vidro nem espelho) somarem pelo menos
/// isto: abaixo disso o ganho de desenho não paga a CPU da geração (minutos de uma ou mais threads)
/// nem a memória de GPU dos níveis. Configurável em [`ConfigNiveis::triangulos_de_decoracao_para_gerar`].
pub const TRIANGULOS_DE_DECORACAO_PARA_GERAR: usize = 500_000;
/// Quantas amostras da medida do desvio valem um colapso no orçamento das fatias de trabalho
/// ([`GeradorDeNiveis::avancar`]). Medido (release, lavapipe, esfera de 159 mil triângulos): um
/// colapso custa 24 us e uma consulta de distância 0,32 us, ou seja, ~75 consultas por colapso (~96
/// no apartamento de teste, de superfície ondulada); 64 cobra as consultas um pouco a mais.
pub const AMOSTRAS_POR_COLAPSO: usize = 64;
/// Quanto trabalho de avaliação (soma dos graus dos vértices avaliados) vale um colapso no
/// orçamento de [`Simplificador::avancar`]; ver `trabalho_por_colapso` nos testes para a medida.
pub const TRABALHO_POR_COLAPSO: u64 = 400;
/// Triângulos do objeto que valem um colapso no orçamento, para o preparo do simplificador
/// (quádricas e heap): 160 mil triângulos levam ~0,45 s, ~10 mil colapsos.
const TRIANGULOS_POR_COLAPSO_DO_PREPARO: usize = 16;
/// Colapsos por fatia quando o trabalho confere o cancelamento entre fatias (~0,2 s por fatia).
pub const FATIA_DE_COLAPSOS: usize = 5_000;
/// Teto de memória do cache de níveis (bytes estimados): ao passar dele, saem primeiro os níveis
/// que a cena atual não usa, do mais antigo ao mais novo ([`CacheDeNiveis::aparar`]).
pub const TETO_DO_CACHE_BYTES: usize = 128 << 20;
/// Erro máximo permitido, em fração da diagonal do objeto (2 %): se não dá para chegar ao alvo
/// dentro dele, o nível sai com mais triângulos que o pedido (ou nem sai).
pub const ERRO_MAXIMO_RELATIVO: f64 = 0.02;
/// Tolerância padrão, em pixels, do erro projetado na escolha do nível.
pub const TOLERANCIA_PADRAO_PX: f64 = 1.0;
/// Quantos pontos de cada lado a medida do desvio usa (sorteio nenhum: passo fixo).
pub const AMOSTRAS_DA_MEDIDA: usize = 150_000;
/// Menos que isto, um nível não vale o desenho a mais.
const TRIANGULOS_MINIMOS_DO_NIVEL: usize = 64;

// ---------------------------------------------------------------------------------------------
// Quadricas
// ---------------------------------------------------------------------------------------------

/// `[a2, ab, ac, ad, b2, bc, bd, c2, cd, d2]`: a forma quadrática `pᵀ·Q·p` de um plano `ax+by+cz+d`.
type Quadrica = [f64; 10];

fn quadrica_do_plano(n: V3, d: f64, peso: f64) -> Quadrica {
    let (a, b, c) = (n[0], n[1], n[2]);
    [
        peso * a * a,
        peso * a * b,
        peso * a * c,
        peso * a * d,
        peso * b * b,
        peso * b * c,
        peso * b * d,
        peso * c * c,
        peso * c * d,
        peso * d * d,
    ]
}

fn somar_q(a: &mut Quadrica, b: &Quadrica) {
    for i in 0..10 {
        a[i] += b[i];
    }
}

fn avaliar_q(q: &Quadrica, v: V3) -> f64 {
    let (x, y, z) = (v[0], v[1], v[2]);
    q[0] * x * x
        + 2.0 * q[1] * x * y
        + 2.0 * q[2] * x * z
        + 2.0 * q[3] * x
        + q[4] * y * y
        + 2.0 * q[5] * y * z
        + 2.0 * q[6] * y
        + q[7] * z * z
        + 2.0 * q[8] * z
        + q[9]
}

/// A soma dos pesos (áreas): o traço do bloco 3x3.
fn peso_q(q: &Quadrica) -> f64 {
    q[0] + q[4] + q[7]
}

/// O ponto que minimiza a quádrica, se o sistema for bem condicionado.
fn minimo_da_quadrica(q: &Quadrica) -> Option<V3> {
    let (a, b, c) = (q[0], q[1], q[2]);
    let (e, f, h) = (q[4], q[5], q[7]);
    // Matriz simétrica [[a b c] [b e f] [c f h]].
    let cof0 = e * h - f * f;
    let cof1 = c * f - b * h;
    let cof2 = b * f - c * e;
    let det = a * cof0 + b * cof1 + c * cof2;
    let escala = peso_q(q);
    if !det.is_finite() || det.abs() <= 1e-9 * escala * escala * escala {
        return None;
    }
    let r = [-q[3], -q[6], -q[8]];
    let inv = 1.0 / det;
    let x = (cof0 * r[0] + cof1 * r[1] + cof2 * r[2]) * inv;
    let y = (cof1 * r[0] + (a * h - c * c) * r[1] + (b * c - a * f) * r[2]) * inv;
    let z = (cof2 * r[0] + (b * c - a * f) * r[1] + (a * e - b * b) * r[2]) * inv;
    let p = [x, y, z];
    p.iter().all(|v| v.is_finite()).then_some(p)
}

// ---------------------------------------------------------------------------------------------
// O simplificador
// ---------------------------------------------------------------------------------------------

/// Por que [`Simplificador::avancar`] parou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parada {
    /// A contagem de triângulos chegou ao alvo.
    AlvoAtingido,
    /// O próximo colapso passaria do erro máximo.
    ErroMaximo,
    /// Não há mais colapso válido (bordas, costuras, dobras): a malha chegou ao que dá.
    SemMaisColapsos,
    /// O orçamento de colapsos desta chamada acabou: chame de novo.
    Orcamento,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Candidato {
    /// Bits do erro quadrático médio (positivo: a ordem dos bits é a ordem dos números).
    chave: u64,
    a: u32,
    b: u32,
}

struct Avaliacao {
    /// Erro quadrático médio (mm²) do colapso.
    erro2: f64,
    /// Quem sobra, quem some e onde o sobrevivente fica.
    sobrevive: u32,
    some: u32,
    posicao: V3,
}

/// O simplificador de uma malha. Ver o [módulo](self).
pub struct Simplificador {
    /// Posições relativas ao centro da malha (melhor condicionamento).
    centro: V3,
    pos: Vec<V3>,
    q: Vec<Quadrica>,
    vivo: Vec<bool>,
    estrela: Vec<Vec<u32>>,
    tri: Vec<[u32; 3]>,
    tri_vivo: Vec<bool>,
    cor: Vec<[u8; 4]>,
    aparencia: Vec<IdAparencia>,
    uvs: Option<Vec<[[f32; 2]; 3]>>,
    vivos: usize,
    originais: usize,
    heap: BinaryHeap<Reverse<Candidato>>,
    erro_maximo2: f64,
    /// Maior erro quadrático (mm²) executado até agora.
    erro_atingido2: f64,
    colapsos: usize,
    /// Trabalho gasto em avaliar colapsos (soma dos graus dos dois vértices de cada avaliação): o
    /// custo de um colapso cresce com o quadrado do grau do vértice (perto de um polo de leque,
    /// centenas de arestas), então contar só colapsos subestimava as fatias.
    trabalho: std::cell::Cell<u64>,
}

impl Simplificador {
    /// Prepara a simplificação de `malha`. Triângulos com coordenada não finita, com índice fora da
    /// lista de posições ou com vértice repetido são ignorados.
    pub fn novo(malha: &MalhaMundo) -> Self {
        let caixa = Caixa3::de_pontos(
            malha
                .posicoes
                .iter()
                .copied()
                .filter(|p| p.iter().all(|c| c.is_finite())),
        );
        let centro = if caixa.e_vazia() {
            [0.0; 3]
        } else {
            caixa.centro()
        };
        let n = malha.posicoes.len();
        let pos: Vec<V3> = malha
            .posicoes
            .iter()
            .map(|p| {
                if p.iter().all(|c| c.is_finite()) {
                    subtrair(*p, centro)
                } else {
                    [0.0; 3]
                }
            })
            .collect();
        let finito: Vec<bool> = malha
            .posicoes
            .iter()
            .map(|p| p.iter().all(|c| c.is_finite()))
            .collect();
        let tem_uv = !malha.uvs.is_empty() && malha.uvs.len() == malha.triangulos.len();
        let mut s = Simplificador {
            centro,
            pos,
            q: vec![[0.0; 10]; n],
            vivo: vec![true; n],
            estrela: vec![Vec::new(); n],
            tri: Vec::new(),
            tri_vivo: Vec::new(),
            cor: Vec::new(),
            aparencia: Vec::new(),
            uvs: tem_uv.then(Vec::new),
            vivos: 0,
            originais: 0,
            heap: BinaryHeap::new(),
            erro_maximo2: f64::INFINITY,
            erro_atingido2: 0.0,
            colapsos: 0,
            trabalho: std::cell::Cell::new(0),
        };
        for (i, t) in malha.triangulos.iter().enumerate() {
            let [a, b, c] = *t;
            let dentro = |v: u32| (v as usize) < n && finito[v as usize];
            if !(dentro(a) && dentro(b) && dentro(c)) || a == b || b == c || a == c {
                continue;
            }
            let id = s.tri.len() as u32;
            s.tri.push(*t);
            s.tri_vivo.push(true);
            s.cor.push(malha.cores.get(i).copied().unwrap_or([255; 4]));
            s.aparencia.push(malha.aparencia_do_triangulo(i));
            if let Some(uvs) = s.uvs.as_mut() {
                uvs.push(malha.uvs[i]);
            }
            for v in [a, b, c] {
                s.estrela[v as usize].push(id);
            }
        }
        s.vivos = s.tri.len();
        s.originais = s.vivos;
        s.iniciar_quadricas();
        s.iniciar_heap();
        s
    }

    /// Triângulos vivos agora.
    pub fn triangulos_vivos(&self) -> usize {
        self.vivos
    }

    /// Triângulos da malha de entrada (depois de descartar os inválidos).
    pub fn triangulos_originais(&self) -> usize {
        self.originais
    }

    /// Colapsos feitos até agora.
    pub fn colapsos(&self) -> usize {
        self.colapsos
    }

    /// O trabalho de avaliação gasto até agora (ver [`TRABALHO_POR_COLAPSO`]).
    pub fn trabalho(&self) -> u64 {
        self.trabalho.get()
    }

    /// O erro (mm) do maior colapso feito até agora (ver "O erro" no módulo).
    pub fn erro_mm(&self) -> f64 {
        self.erro_atingido2.sqrt()
    }

    fn normal_do(&self, t: usize) -> (V3, f64) {
        let [a, b, c] = self.tri[t];
        let n = cruz(
            subtrair(self.pos[b as usize], self.pos[a as usize]),
            subtrair(self.pos[c as usize], self.pos[a as usize]),
        );
        let dobro_da_area = dot(n, n).sqrt();
        (n, dobro_da_area)
    }

    fn iniciar_quadricas(&mut self) {
        for t in 0..self.tri.len() {
            let (n, dobro) = self.normal_do(t);
            if dobro <= 1e-18 {
                continue;
            }
            let u = [n[0] / dobro, n[1] / dobro, n[2] / dobro];
            let [a, _, _] = self.tri[t];
            let d = -dot(u, self.pos[a as usize]);
            let q = quadrica_do_plano(u, d, dobro * 0.5);
            for v in self.tri[t] {
                somar_q(&mut self.q[v as usize], &q);
            }
        }
        // Planos de borda e de costura: um por triângulo adjacente a uma aresta restrita.
        for t in 0..self.tri.len() {
            let (n, dobro) = self.normal_do(t);
            if dobro <= 1e-18 {
                continue;
            }
            let u = [n[0] / dobro, n[1] / dobro, n[2] / dobro];
            let tr = self.tri[t];
            for k in 0..3 {
                let (a, b) = (tr[k], tr[(k + 1) % 3]);
                if !self.aresta_restrita(a, b) {
                    continue;
                }
                let e = subtrair(self.pos[b as usize], self.pos[a as usize]);
                let comprimento2 = dot(e, e);
                let p = normalizar(cruz(e, u));
                if dot(p, p) < 0.5 {
                    continue;
                }
                let d = -dot(p, self.pos[a as usize]);
                let q = quadrica_do_plano(p, d, PESO_DA_BORDA * comprimento2);
                somar_q(&mut self.q[a as usize], &q);
                somar_q(&mut self.q[b as usize], &q);
            }
        }
    }

    fn iniciar_heap(&mut self) {
        // Arestas em ordem fixa (a < b, ordenadas): sem depender de iteração de `HashMap`.
        let mut arestas: Vec<(u32, u32)> = Vec::with_capacity(self.tri.len() * 3 / 2);
        for t in &self.tri {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                arestas.push((a.min(b), a.max(b)));
            }
        }
        arestas.sort_unstable();
        arestas.dedup();
        for (a, b) in arestas {
            self.empurrar(a, b);
        }
    }

    fn empurrar(&mut self, a: u32, b: u32) {
        if let Some(av) = self.avaliar(a, b) {
            self.heap.push(Reverse(Candidato {
                chave: av.erro2.to_bits(),
                a: a.min(b),
                b: a.max(b),
            }));
        }
    }

    /// Os vizinhos de `v` (ordenados, sem repetição).
    fn vizinhos(&self, v: u32) -> Vec<u32> {
        let mut r: Vec<u32> = Vec::with_capacity(self.estrela[v as usize].len() + 2);
        for &t in &self.estrela[v as usize] {
            for w in self.tri[t as usize] {
                if w != v {
                    r.push(w);
                }
            }
        }
        r.sort_unstable();
        r.dedup();
        r
    }

    /// Quantos triângulos vivos contêm a aresta `(a, b)`.
    fn triangulos_da_aresta(&self, a: u32, b: u32) -> Vec<u32> {
        self.estrela[a as usize]
            .iter()
            .copied()
            .filter(|&t| self.tri[t as usize].contains(&b))
            .collect()
    }

    fn atributos_iguais_na_aresta(&self, t1: u32, t2: u32, a: u32, b: u32) -> bool {
        let (i1, i2) = (t1 as usize, t2 as usize);
        if self.cor[i1] != self.cor[i2] || self.aparencia[i1] != self.aparencia[i2] {
            return false;
        }
        if let Some(uvs) = &self.uvs {
            let canto = |t: usize, v: u32| self.tri[t].iter().position(|x| *x == v);
            for v in [a, b] {
                match (canto(i1, v), canto(i2, v)) {
                    (Some(k1), Some(k2)) if uvs[i1][k1] == uvs[i2][k2] => {}
                    _ => return false,
                }
            }
        }
        true
    }

    /// A aresta `(a, b)` é borda (um triângulo), junção (três ou mais) ou costura (atributos
    /// diferentes dos dois lados)?
    fn aresta_restrita(&self, a: u32, b: u32) -> bool {
        let ts = self.triangulos_da_aresta(a, b);
        match ts.len() {
            2 => !self.atributos_iguais_na_aresta(ts[0], ts[1], a, b),
            _ => true,
        }
    }

    /// Os vizinhos de `v` ligados a ele por aresta restrita.
    fn vizinhos_restritos(&self, v: u32) -> Vec<u32> {
        self.vizinhos(v)
            .into_iter()
            .filter(|&w| self.aresta_restrita(v, w))
            .collect()
    }

    /// Avalia o colapso da aresta `(a, b)`: `None` se ele é proibido.
    fn avaliar(&self, a: u32, b: u32) -> Option<Avaliacao> {
        // Com UV (ver "O que preserva"): meia-aresta, e vértice de corrente não colapsa.
        let texturizada = self.uvs.is_some();
        if a == b || !self.vivo[a as usize] || !self.vivo[b as usize] {
            return None;
        }
        self.trabalho.set(
            self.trabalho.get()
                + (self.estrela[a as usize].len() + self.estrela[b as usize].len()) as u64
                + 1,
        );
        let compartilhados = self.triangulos_da_aresta(a, b);
        if compartilhados.is_empty() || compartilhados.len() > 2 {
            return None;
        }
        // Condição de elo: os vizinhos comuns são só os vértices opostos dos triângulos da aresta.
        let (va, vb) = (self.vizinhos(a), self.vizinhos(b));
        let comuns = va.iter().filter(|v| vb.binary_search(v).is_ok()).count();
        if comuns != compartilhados.len() {
            return None;
        }
        let ra = self.vizinhos_restritos(a);
        let rb = self.vizinhos_restritos(b);
        let (ka, kb) = (!ra.is_empty(), !rb.is_empty());
        let mut q = self.q[a as usize];
        somar_q(&mut q, &self.q[b as usize]);
        let peso = peso_q(&q).max(1e-30);
        let erro2_em = |p: V3| (avaliar_q(&q, p).max(0.0)) / peso;
        let (pa, pb) = (self.pos[a as usize], self.pos[b as usize]);

        let (sobrevive, some, posicao) = match (ka, kb) {
            (false, false) => {
                let mut melhor = (a, b, pa, erro2_em(pa));
                let e = erro2_em(pb);
                if e < melhor.3 {
                    melhor = (b, a, pb, e);
                }
                if !texturizada {
                    let meio = [
                        0.5 * (pa[0] + pb[0]),
                        0.5 * (pa[1] + pb[1]),
                        0.5 * (pa[2] + pb[2]),
                    ];
                    let e = erro2_em(meio);
                    if e < melhor.3 {
                        melhor = (a, b, meio, e);
                    }
                    if let Some(p) = minimo_da_quadrica(&q) {
                        let aresta = distancia(pa, pb);
                        // Longe demais do segmento = sistema mal condicionado; fica nos candidatos fixos.
                        if distancia(p, meio) <= 2.0 * aresta {
                            let e = erro2_em(p);
                            if e < melhor.3 {
                                melhor = (a, b, p, e);
                            }
                        }
                    }
                }
                (melhor.0, melhor.1, melhor.2)
            }
            (true, false) => (a, b, pa),
            (false, true) => (b, a, pb),
            (true, true) => {
                if texturizada || !ra.contains(&b) {
                    return None;
                }
                // Só some um vértice "de corrente" (exatamente duas arestas restritas).
                let a_some = rb.len() != 2 && ra.len() == 2;
                let b_some = ra.len() != 2 && rb.len() == 2;
                let ambos = ra.len() == 2 && rb.len() == 2;
                if !(a_some || b_some || ambos) {
                    return None;
                }
                // Quem sobra: o que fica com o menor erro entre os que podem sumir.
                let mut candidatos: Vec<(u32, u32, V3)> = Vec::with_capacity(2);
                if ra.len() == 2 {
                    candidatos.push((b, a, pb));
                }
                if rb.len() == 2 {
                    candidatos.push((a, b, pa));
                }
                let mut melhor = candidatos[0];
                for c in &candidatos[1..] {
                    if erro2_em(c.2) < erro2_em(melhor.2) {
                        melhor = *c;
                    }
                }
                melhor
            }
        };
        if !self.sem_dobra(sobrevive, some, posicao) {
            return None;
        }
        let erro2 = erro2_em(posicao);
        if !erro2.is_finite() {
            return None;
        }
        Some(Avaliacao {
            erro2,
            sobrevive,
            some,
            posicao,
        })
    }

    /// Nenhum triângulo que sobra em volta de `s` e de `r` vira do avesso (nem some) com `s` e `r`
    /// em `p`.
    fn sem_dobra(&self, s: u32, r: u32, p: V3) -> bool {
        for v in [s, r] {
            for &t in &self.estrela[v as usize] {
                let tr = self.tri[t as usize];
                if tr.contains(&s) && tr.contains(&r) {
                    continue;
                }
                let antes = self.normal_do(t as usize);
                let ponto = |w: u32| {
                    if w == s || w == r {
                        p
                    } else {
                        self.pos[w as usize]
                    }
                };
                let (pa, pb, pc) = (ponto(tr[0]), ponto(tr[1]), ponto(tr[2]));
                let n = cruz(subtrair(pb, pa), subtrair(pc, pa));
                let dobro_depois = dot(n, n).sqrt();
                if antes.1 <= 1e-18 {
                    continue;
                }
                // Um triângulo que some quase por completo é uma dobra.
                if dobro_depois <= 1e-6 * antes.1 {
                    return false;
                }
                let cos = dot(antes.0, n) / (antes.1 * dobro_depois);
                if cos < COS_MINIMO_DA_DOBRA {
                    return false;
                }
            }
        }
        true
    }

    /// Faz colapsos até a malha ter no máximo `alvo` triângulos, até o erro passar de
    /// `erro_maximo_mm` ou até gastar `orcamento` colapsos (o que vier primeiro).
    pub fn avancar(&mut self, alvo: usize, erro_maximo_mm: f64, orcamento: usize) -> Parada {
        self.erro_maximo2 = if erro_maximo_mm.is_finite() {
            erro_maximo_mm * erro_maximo_mm
        } else {
            f64::INFINITY
        };
        let mut feitos = 0usize;
        let trabalho_inicial = self.trabalho.get();
        let limite_de_trabalho = (orcamento as u64).saturating_mul(TRABALHO_POR_COLAPSO);
        while self.vivos > alvo {
            // O orçamento é de colapsos **e** de trabalho: um colapso perto de um vértice de grau
            // alto custa mais, e uma fatia do navegador não pode travar por causa dele. (A cada
            // chamada o contador recomeça, então sempre há ao menos uma tentativa de progresso.)
            if feitos >= orcamento || self.trabalho.get() - trabalho_inicial > limite_de_trabalho {
                return Parada::Orcamento;
            }
            let Some(Reverse(c)) = self.heap.pop() else {
                return Parada::SemMaisColapsos;
            };
            let Some(av) = self.avaliar(c.a, c.b) else {
                continue;
            };
            let chave_nova = av.erro2.to_bits();
            if chave_nova > c.chave {
                // O custo mudou depois de a entrada entrar no heap: volta com o valor certo.
                self.heap.push(Reverse(Candidato {
                    chave: chave_nova,
                    ..c
                }));
                continue;
            }
            if av.erro2 > self.erro_maximo2 {
                // Devolve: o próximo `avancar` pode ter outro limite.
                self.heap.push(Reverse(c));
                return Parada::ErroMaximo;
            }
            self.colapsar(&av);
            self.erro_atingido2 = self.erro_atingido2.max(av.erro2);
            feitos += 1;
            self.colapsos += 1;
        }
        Parada::AlvoAtingido
    }

    fn colapsar(&mut self, av: &Avaliacao) {
        let (s, r) = (av.sobrevive, av.some);
        // UV do sobrevivente numa face da aresta `(s, r)`: a aresta não é costura (`avaliar` só
        // colapsa `r` sem restrição), então o UV de `s` é o mesmo em todas as faces de `s` do lado de `r`.
        let uv_de_s: Option<[f32; 2]> = self.uvs.as_ref().and_then(|uvs| {
            let t = *self.triangulos_da_aresta(s, r).first()? as usize;
            let k = self.tri[t].iter().position(|x| *x == s)?;
            Some(uvs[t][k])
        });
        let triangulos_de_r = std::mem::take(&mut self.estrela[r as usize]);
        for t in triangulos_de_r {
            let ti = t as usize;
            if !self.tri_vivo[ti] {
                continue;
            }
            if self.tri[ti].contains(&s) {
                // O triângulo da aresta some; sai da lista do vértice oposto.
                self.tri_vivo[ti] = false;
                self.vivos -= 1;
                for w in self.tri[ti] {
                    if w != s && w != r {
                        self.estrela[w as usize].retain(|x| *x != t);
                    }
                }
                self.estrela[s as usize].retain(|x| *x != t);
            } else {
                for (k, v) in self.tri[ti].iter_mut().enumerate() {
                    if *v == r {
                        *v = s;
                        if let (Some(uvs), Some(uv)) = (self.uvs.as_mut(), uv_de_s) {
                            uvs[ti][k] = uv;
                        }
                    }
                }
                self.estrela[s as usize].push(t);
            }
        }
        self.vivo[r as usize] = false;
        let qr = self.q[r as usize];
        somar_q(&mut self.q[s as usize], &qr);
        self.pos[s as usize] = av.posicao;
        for v in self.vizinhos(s) {
            self.empurrar(s, v);
        }
    }

    /// A malha de agora, compacta, nas coordenadas originais. Os vértices saem na ordem do primeiro
    /// uso pelos triângulos (determinístico). Sem arestas de linha (o Realista não as usa).
    pub fn extrair(&self) -> MalhaMundo {
        let mut novo_indice: Vec<u32> = vec![u32::MAX; self.pos.len()];
        let mut m = MalhaMundo::default();
        for t in 0..self.tri.len() {
            if !self.tri_vivo[t] {
                continue;
            }
            let mut ids = [0u32; 3];
            for (k, v) in self.tri[t].iter().enumerate() {
                let slot = &mut novo_indice[*v as usize];
                if *slot == u32::MAX {
                    *slot = m.posicoes.len() as u32;
                    let p = self.pos[*v as usize];
                    m.posicoes.push([
                        p[0] + self.centro[0],
                        p[1] + self.centro[1],
                        p[2] + self.centro[2],
                    ]);
                }
                ids[k] = *slot;
            }
            m.triangulos.push(ids);
            m.cores.push(self.cor[t]);
            m.aparencias.push(self.aparencia[t]);
            if let Some(uvs) = &self.uvs {
                m.uvs.push(uvs[t]);
            }
        }
        if m.aparencias.iter().all(|a| *a == 0) {
            m.aparencias.clear();
        }
        m
    }
}

/// Resultado de [`simplificar`].
#[derive(Clone, Debug)]
pub struct Simplificada {
    pub malha: MalhaMundo,
    /// O erro (mm) do maior colapso (ver o módulo).
    pub erro_mm: f64,
    /// A contagem pedida foi atingida?
    pub atingiu_o_alvo: bool,
}

/// Simplifica `malha` até `alvo` triângulos (ou até onde as restrições e `erro_maximo_mm`
/// deixam). Determinística.
pub fn simplificar(malha: &MalhaMundo, alvo: usize, erro_maximo_mm: f64) -> Simplificada {
    let mut s = Simplificador::novo(malha);
    let parada = s.avancar(alvo, erro_maximo_mm, usize::MAX);
    let saida = s.extrair();
    let medido = medir_desvio(malha, &saida, AMOSTRAS_DA_MEDIDA);
    Simplificada {
        erro_mm: s.erro_mm().max(medido),
        malha: saida,
        atingiu_o_alvo: parada == Parada::AlvoAtingido,
    }
}

// ---------------------------------------------------------------------------------------------
// Medida do desvio real
// ---------------------------------------------------------------------------------------------

/// O ponto do triângulo `(a, b, c)` mais perto de `p` (Ericson, "Real-Time Collision Detection",
/// 5.1.5).
pub fn ponto_mais_perto_do_triangulo(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let ab = subtrair(b, a);
    let ac = subtrair(c, a);
    let ap = subtrair(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = subtrair(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return somar(a, escalar(ab, d1 / (d1 - d3)));
    }
    let cp = subtrair(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return somar(a, escalar(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return somar(b, escalar(subtrair(c, b), w));
    }
    let soma = va + vb + vc;
    if soma.abs() < 1e-300 {
        return a;
    }
    let denom = 1.0 / soma;
    somar(a, somar(escalar(ab, vb * denom), escalar(ac, vc * denom)))
}

/// Grade uniforme de triângulos para achar o mais perto de um ponto.
///
/// Dona da malha (`M` = `Arc<MalhaMundo>`) ou só emprestada (`M` = `&MalhaMundo`): a medida em lotes
/// guarda a grade da malha original entre os níveis, em vez de refazê-la a cada um.
struct GradeDeTriangulos<M: Borrow<MalhaMundo>> {
    malha: M,
    minimo: V3,
    celula: f64,
    dim: [usize; 3],
    inicio: Vec<u32>,
    lista: Vec<u32>,
}

impl<M: Borrow<MalhaMundo>> GradeDeTriangulos<M> {
    fn nova(dona: M) -> Option<Self> {
        let malha: &MalhaMundo = dona.borrow();
        let valido = |t: &[u32; 3]| {
            t.iter().all(|v| {
                malha
                    .posicoes
                    .get(*v as usize)
                    .is_some_and(|p| p.iter().all(|c| c.is_finite()))
            })
        };
        let caixa = Caixa3::de_pontos(
            malha
                .triangulos
                .iter()
                .filter(|t| valido(t))
                .flat_map(|t| t.map(|v| malha.posicoes[v as usize])),
        );
        if caixa.e_vazia() {
            return None;
        }
        let diagonal = caixa.diagonal().max(1e-9);
        let mut soma = 0.0;
        let mut n = 0usize;
        for t in malha.triangulos.iter().filter(|t| valido(t)) {
            let (a, b) = (malha.posicoes[t[0] as usize], malha.posicoes[t[1] as usize]);
            soma += distancia(a, b);
            n += 1;
        }
        let medio = if n > 0 { soma / n as f64 } else { diagonal };
        let extensao = subtrair(caixa.max, caixa.min);
        let mut celula = medio.max(diagonal / 128.0).max(1e-9);
        // No máximo ~4 milhões de células.
        loop {
            let d = [0, 1, 2].map(|k| ((extensao[k] / celula).floor() as usize + 1).max(1));
            if d[0].saturating_mul(d[1]).saturating_mul(d[2]) <= 4_000_000 {
                break;
            }
            celula *= 1.5;
        }
        let dim = [0, 1, 2].map(|k| ((extensao[k] / celula).floor() as usize + 1).max(1));
        let mut g = GradeDeTriangulos {
            malha: dona,
            minimo: caixa.min,
            celula,
            dim,
            inicio: vec![0; dim[0] * dim[1] * dim[2] + 1],
            lista: Vec::new(),
        };
        let malha: &MalhaMundo = g.malha.borrow();
        let valido = |t: &[u32; 3]| {
            t.iter().all(|v| {
                malha
                    .posicoes
                    .get(*v as usize)
                    .is_some_and(|p| p.iter().all(|c| c.is_finite()))
            })
        };
        // Duas passadas (contar e preencher): ordem fixa.
        for passada in 0..2 {
            let mut proximo = g.inicio.clone();
            for (i, t) in malha.triangulos.iter().enumerate() {
                if !valido(t) {
                    continue;
                }
                let pts = t.map(|v| malha.posicoes[v as usize]);
                let (lo, hi) = g.faixa_de_celulas(&pts);
                for z in lo[2]..=hi[2] {
                    for y in lo[1]..=hi[1] {
                        for x in lo[0]..=hi[0] {
                            let c = g.indice(x, y, z);
                            if passada == 0 {
                                g.inicio[c + 1] += 1;
                            } else {
                                g.lista[proximo[c] as usize] = i as u32;
                                proximo[c] += 1;
                            }
                        }
                    }
                }
            }
            if passada == 0 {
                for c in 0..g.inicio.len() - 1 {
                    g.inicio[c + 1] += g.inicio[c];
                }
                g.lista = vec![0; g.inicio[g.inicio.len() - 1] as usize];
            }
        }
        Some(g)
    }

    fn indice(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dim[1] + y) * self.dim[0] + x
    }

    fn celula_de(&self, p: V3) -> [usize; 3] {
        [0, 1, 2].map(|k| {
            let f = ((p[k] - self.minimo[k]) / self.celula).floor();
            if f.is_nan() {
                0
            } else {
                (f.max(0.0) as usize).min(self.dim[k] - 1)
            }
        })
    }

    fn faixa_de_celulas(&self, pts: &[V3; 3]) -> ([usize; 3], [usize; 3]) {
        let mut lo = [usize::MAX; 3];
        let mut hi = [0usize; 3];
        for p in pts {
            let c = self.celula_de(*p);
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
        (lo, hi)
    }

    /// Distância de `p` à superfície da malha.
    ///
    /// Varre as células em cascas cúbicas crescentes em torno da célula de `p`. Duas podas, as duas
    /// exatas (não mudam o resultado): uma célula da casca cuja caixa já está mais longe de `p` que
    /// o melhor achado até aqui não é aberta, e a busca para quando a distância de `p` à fronteira
    /// do cubo varrido (que só cresce) alcança o melhor achado.
    fn distancia(&self, p: V3) -> f64 {
        let c0 = self.celula_de(p);
        let mut melhor = f64::INFINITY;
        let mut melhor2 = f64::INFINITY;
        let maximo = self.dim[0].max(self.dim[1]).max(self.dim[2]);
        for r in 0..=maximo {
            let lo = [0, 1, 2].map(|k| c0[k].saturating_sub(r));
            let hi = [0, 1, 2].map(|k| (c0[k] + r).min(self.dim[k] - 1));
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    // Só a casca do cubo de raio `r`: numa linha de dentro, só as duas pontas.
                    let linha_de_borda = r == 0
                        || y == c0[1].wrapping_sub(r)
                        || y == c0[1] + r
                        || z == c0[2].wrapping_sub(r)
                        || z == c0[2] + r;
                    let passo = if linha_de_borda {
                        1
                    } else {
                        (hi[0] - lo[0]).max(1)
                    };
                    let mut x = lo[0];
                    while x <= hi[0] {
                        let na_casca =
                            linha_de_borda || x == c0[0].wrapping_sub(r) || x == c0[0] + r;
                        if na_casca && self.caixa_da_celula_a_menos_de(p, [x, y, z], melhor2) {
                            let c = self.indice(x, y, z);
                            for &t in
                                &self.lista[self.inicio[c] as usize..self.inicio[c + 1] as usize]
                            {
                                let [a, b, cc] =
                                    self.malha.borrow().vertices_do_triangulo(t as usize);
                                let q = ponto_mais_perto_do_triangulo(p, a, b, cc);
                                let d = distancia(p, q);
                                if d < melhor {
                                    melhor = d;
                                    melhor2 = d * d;
                                }
                            }
                        }
                        x += passo;
                    }
                }
            }
            if melhor <= self.margem_do_cubo(p, c0, r) {
                break;
            }
        }
        melhor
    }

    /// A caixa da célula está a menos de `raiz(limite2)` de `p`? (`limite2` infinito: sempre.)
    fn caixa_da_celula_a_menos_de(&self, p: V3, c: [usize; 3], limite2: f64) -> bool {
        if limite2.is_infinite() {
            return true;
        }
        let mut d2 = 0.0;
        for k in 0..3 {
            let lo = self.minimo[k] + c[k] as f64 * self.celula;
            let hi = lo + self.celula;
            let d = (lo - p[k]).max(p[k] - hi).max(0.0);
            d2 += d * d;
        }
        d2 < limite2
    }

    /// Distância de `p` à fronteira do cubo de células de raio `r` em torno de `c0`: nenhuma célula
    /// de fora está mais perto que isso (do lado em que o cubo bate na borda da grade não há mais
    /// células). Nunca negativa.
    fn margem_do_cubo(&self, p: V3, c0: [usize; 3], r: usize) -> f64 {
        let mut m = f64::INFINITY;
        for k in 0..3 {
            // Há células abaixo do cubo: a face de baixo está em `minimo + (c0 - r) * celula`.
            if c0[k] > r {
                let face = self.minimo[k] + (c0[k] - r) as f64 * self.celula;
                m = m.min(p[k] - face);
            }
            if c0[k] + r + 1 < self.dim[k] {
                let face = self.minimo[k] + (c0[k] + r + 1) as f64 * self.celula;
                m = m.min(face - p[k]);
            }
        }
        m.max(0.0)
    }
}

/// Pontos de `m` para medir: os vértices usados, os centros dos triângulos e, em triângulos
/// maiores que `espaco`, uma grade de pontos com esse espaçamento (até 16 por lado), num passo
/// fixo que limita a `maximo` triângulos amostrados.
fn amostras_para_medir(m: &MalhaMundo, espaco: f64, maximo: usize) -> Vec<V3> {
    let passo = m.triangulos.len().div_ceil(maximo.max(1)).max(1);
    let mut r = Vec::new();
    let mut usados = vec![false; m.posicoes.len()];
    for i in (0..m.triangulos.len()).step_by(passo) {
        let t = m.triangulos[i];
        if t.iter().any(|v| {
            m.posicoes
                .get(*v as usize)
                .is_none_or(|p| p.iter().any(|c| !c.is_finite()))
        }) {
            continue;
        }
        let [a, b, c] = m.vertices_do_triangulo(i);
        for v in t {
            if !usados[v as usize] {
                usados[v as usize] = true;
                r.push(m.posicoes[v as usize]);
            }
        }
        let maior = distancia(a, b).max(distancia(b, c)).max(distancia(c, a));
        let n = ((maior / espaco.max(1e-9)).ceil() as usize).clamp(1, 16);
        for i in 0..=n {
            for j in 0..=(n - i) {
                let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                let w = 1.0 - u - v;
                r.push([
                    a[0] * w + b[0] * u + c[0] * v,
                    a[1] * w + b[1] * u + c[1] * v,
                    a[2] * w + b[2] * u + c[2] * v,
                ]);
            }
        }
        r.push([
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ]);
    }
    r
}

/// Comprimento médio das arestas (primeira de cada triângulo válido).
fn aresta_media(m: &MalhaMundo) -> f64 {
    let (mut s, mut n) = (0.0, 0usize);
    for t in &m.triangulos {
        if let (Some(a), Some(b)) = (m.posicoes.get(t[0] as usize), m.posicoes.get(t[1] as usize)) {
            let d = distancia(*a, *b);
            if d.is_finite() {
                s += d;
                n += 1;
            }
        }
    }
    if n == 0 { 0.0 } else { s / n as f64 }
}

type GradeDaMalha = GradeDeTriangulos<Arc<MalhaMundo>>;

/// A medida do desvio em lotes (ver [`medir_desvio`]): o navegador não tem threads e o app confere
/// o cancelamento entre fatias, então a medida, que são centenas de milhares de consultas de
/// distância, não pode ser uma chamada só.
///
/// O que **não** é dividido: montar as duas grades e a lista de amostras (feito em
/// [`novo`](Self::novo), proporcional ao número de triângulos).
struct MedidorDeDesvio {
    /// Grade da malha original (compartilhada entre os níveis do mesmo objeto).
    grade_a: Option<Arc<GradeDaMalha>>,
    /// Grade do nível medido.
    grade_b: Option<GradeDaMalha>,
    amostras_a: Vec<V3>,
    amostras_b: Vec<V3>,
    feitas: usize,
    pior: f64,
}

impl MedidorDeDesvio {
    /// `grade_a` é a grade de `a` se já existe (senão é montada aqui e devolvida por
    /// [`grade_original`](Self::grade_original) para o próximo nível).
    fn novo(
        a: &Arc<MalhaMundo>,
        grade_a: Option<Arc<GradeDaMalha>>,
        b: Arc<MalhaMundo>,
        maximo_de_amostras: usize,
    ) -> Self {
        let grade_a = grade_a.or_else(|| GradeDeTriangulos::nova(Arc::clone(a)).map(Arc::new));
        let grade_b = GradeDeTriangulos::nova(Arc::clone(&b));
        if grade_a.is_none() || grade_b.is_none() {
            return MedidorDeDesvio {
                grade_a,
                grade_b,
                amostras_a: Vec::new(),
                amostras_b: Vec::new(),
                feitas: 0,
                pior: 0.0,
            };
        }
        // O espaçamento das amostras de cada lado é a aresta média do **outro** (o mais fino fixa a
        // resolução): os triângulos grandes do nível grosso levam uma grade de pontos.
        let espaco = aresta_media(a).min(aresta_media(&b)).max(1e-9);
        MedidorDeDesvio {
            amostras_a: amostras_para_medir(a, espaco, maximo_de_amostras),
            amostras_b: amostras_para_medir(&b, espaco, maximo_de_amostras),
            grade_a,
            grade_b,
            feitas: 0,
            pior: 0.0,
        }
    }

    fn grade_original(&self) -> Option<Arc<GradeDaMalha>> {
        self.grade_a.clone()
    }

    fn total(&self) -> usize {
        self.amostras_a.len() + self.amostras_b.len()
    }

    /// Quantas consultas faltam.
    fn restantes(&self) -> usize {
        self.total() - self.feitas
    }

    fn concluido(&self) -> bool {
        self.restantes() == 0
    }

    /// Faz até `lote` consultas; devolve quantas fez.
    fn avancar(&mut self, lote: usize) -> usize {
        let (Some(grade_a), Some(grade_b)) = (self.grade_a.as_ref(), self.grade_b.as_ref()) else {
            return 0;
        };
        let fim = self.feitas.saturating_add(lote).min(self.total());
        let n_a = self.amostras_a.len();
        for i in self.feitas..fim {
            let d = if i < n_a {
                grade_b.distancia(self.amostras_a[i])
            } else {
                grade_a.distancia(self.amostras_b[i - n_a])
            };
            self.pior = self.pior.max(d);
        }
        let feitas = fim - self.feitas;
        self.feitas = fim;
        feitas
    }
}

/// O desvio real entre duas malhas: o maior valor, nas duas direções, da distância de um ponto
/// amostrado (vértices e centros de triângulos, até `maximo_de_amostras` por malha) à superfície da
/// outra. É a distância de Hausdorff **por amostragem** (um limite inferior do valor exato).
/// Malha vazia dá 0.
pub fn medir_desvio(a: &MalhaMundo, b: &MalhaMundo, maximo_de_amostras: usize) -> f64 {
    let mut m = MedidorDeDesvio::novo(
        &Arc::new(a.clone()),
        None,
        Arc::new(b.clone()),
        maximo_de_amostras,
    );
    m.avancar(usize::MAX);
    m.pior
}

/// Como [`medir_desvio`], mas executa em lotes de `lote` consultas, chamando `progresso(feitas,
/// total)` após cada lote e devolvendo `None` quando `cancelar()` passar a retornar `true`.
pub fn medir_desvio_cancelavel(
    a: &MalhaMundo,
    b: &MalhaMundo,
    maximo_de_amostras: usize,
    lote: usize,
    mut cancelar: impl FnMut() -> bool,
    mut progresso: impl FnMut(usize, usize),
) -> Option<f64> {
    if cancelar() {
        return None;
    }
    let mut m = MedidorDeDesvio::novo(
        &Arc::new(a.clone()),
        None,
        Arc::new(b.clone()),
        maximo_de_amostras,
    );
    let total = m.total();
    let passo = lote.max(1);
    while !m.concluido() {
        if cancelar() {
            return None;
        }
        m.avancar(passo);
        progresso(m.feitas, total);
    }
    Some(m.pior)
}

// ---------------------------------------------------------------------------------------------
// Níveis por objeto
// ---------------------------------------------------------------------------------------------

/// Quais níveis gerar e quando.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigNiveis {
    /// Só objetos com pelo menos este número de triângulos ganham níveis.
    pub triangulos_minimos: usize,
    /// Só gera níveis se as decorações elegíveis da cena somarem pelo menos este número de
    /// triângulos (ver [`TRIANGULOS_DE_DECORACAO_PARA_GERAR`]); 0 = sempre que houver uma.
    pub triangulos_de_decoracao_para_gerar: usize,
    /// Fração de triângulos de cada nível (decrescente).
    pub fracoes: Vec<f64>,
    /// Erro máximo, em fração da diagonal da caixa do objeto.
    pub erro_maximo_relativo: f64,
}

impl Default for ConfigNiveis {
    fn default() -> Self {
        ConfigNiveis {
            triangulos_minimos: TRIANGULOS_PARA_TER_NIVEIS,
            triangulos_de_decoracao_para_gerar: TRIANGULOS_DE_DECORACAO_PARA_GERAR,
            fracoes: FRACOES_PADRAO.to_vec(),
            erro_maximo_relativo: ERRO_MAXIMO_RELATIVO,
        }
    }
}

/// Um nível: uma malha com menos triângulos e o erro dela.
#[derive(Clone, Debug)]
pub struct NivelDaMalha {
    pub malha: MalhaMundo,
    /// Erro (mm) da simplificação até aqui (ver o módulo; não é Hausdorff).
    pub erro_mm: f64,
}

/// Os níveis de um objeto, gerados uma vez e compartilhados por `Arc`.
#[derive(Clone, Debug)]
pub struct NiveisDaMalha {
    /// Do mais fino ao mais grosso. O nível 0 do desenho (a malha completa) não está aqui.
    pub niveis: Vec<NivelDaMalha>,
    pub triangulos_originais: usize,
    /// `caixa.min` do objeto de onde os níveis saíram: as posições dos níveis estão nesse mundo.
    pub referencia: V3,
    /// Colapsos feitos para gerar (a medida do trabalho).
    pub colapsos: usize,
}

impl NiveisDaMalha {
    /// A malha do nível `i` (1 = o mais fino) para um objeto cuja caixa começa em `minimo_do_objeto`
    /// (o mesmo recurso em outra posição: só a translação difere).
    pub fn malha_do_nivel(&self, i: usize, minimo_do_objeto: V3) -> Option<MalhaMundo> {
        let n = self.niveis.get(i.checked_sub(1)?)?;
        let d = subtrair(minimo_do_objeto, self.referencia);
        let mut m = n.malha.clone();
        for p in &mut m.posicoes {
            p[0] += d[0];
            p[1] += d[1];
            p[2] += d[2];
        }
        Some(m)
    }

    /// Bytes de memória de CPU que estes níveis ocupam (estimativa: os vetores das malhas).
    pub fn bytes_estimados(&self) -> usize {
        self.niveis
            .iter()
            .map(|n| {
                let m = &n.malha;
                m.posicoes.len() * size_of::<V3>()
                    + m.triangulos.len() * size_of::<[u32; 3]>()
                    + m.cores.len() * size_of::<[u8; 4]>()
                    + m.aparencias.len() * size_of::<IdAparencia>()
                    + m.uvs.len() * size_of::<[[f32; 2]; 3]>()
            })
            .sum()
    }

    /// Triângulos do nível `i` (1 = o mais fino).
    pub fn triangulos_do_nivel(&self, i: usize) -> usize {
        i.checked_sub(1)
            .and_then(|k| self.niveis.get(k))
            .map_or(0, |n| n.malha.triangulos.len())
    }
}

/// Uma medida de desvio em andamento (o nível já extraído, esperando o resultado).
struct Medicao {
    medidor: MedidorDeDesvio,
    malha: MalhaMundo,
    /// O simplificador já parou neste nível (erro máximo ou sem mais colapsos): se o nível sair,
    /// é o último.
    travou: bool,
}

/// Gera os níveis de uma malha em etapas (para o navegador, sem threads, e para o app poder
/// cancelar). O orçamento de [`avancar`](Self::avancar) conta **colapsos**, e a medida do desvio
/// gasta [`AMOSTRAS_POR_COLAPSO`] consultas por colapso do mesmo orçamento.
pub struct GeradorDeNiveis {
    config: ConfigNiveis,
    /// A malha original (para medir o desvio de cada nível); vazia se não há o que gerar.
    original: Arc<MalhaMundo>,
    /// A grade da original, montada na primeira medida e reaproveitada nos outros níveis.
    grade_original: Option<Arc<GradeDaMalha>>,
    simplificador: Simplificador,
    referencia: V3,
    erro_maximo_mm: f64,
    proximo: usize,
    niveis: Vec<NivelDaMalha>,
    medindo: Option<Medicao>,
    triangulos_originais: usize,
    concluido: bool,
}

impl GeradorDeNiveis {
    pub fn novo(malha: &MalhaMundo, config: &ConfigNiveis) -> Self {
        let caixa = malha.caixa();
        let simplificador = Simplificador::novo(malha);
        let originais = simplificador.triangulos_originais();
        let nada_a_fazer =
            originais < config.triangulos_minimos.max(1) || config.fracoes.is_empty();
        GeradorDeNiveis {
            config: config.clone(),
            original: Arc::new(if nada_a_fazer {
                MalhaMundo::default()
            } else {
                malha.clone()
            }),
            grade_original: None,
            simplificador,
            referencia: if caixa.e_vazia() { [0.0; 3] } else { caixa.min },
            erro_maximo_mm: config.erro_maximo_relativo * caixa.diagonal(),
            proximo: 0,
            niveis: Vec::new(),
            medindo: None,
            triangulos_originais: originais,
            concluido: nada_a_fazer,
        }
    }

    pub fn concluido(&self) -> bool {
        self.concluido
    }

    /// Faz até `orcamento` colapsos (a medida do desvio gasta o mesmo orçamento, à razão de
    /// [`AMOSTRAS_POR_COLAPSO`] consultas por colapso). Devolve `true` quando terminou todos os
    /// níveis.
    ///
    /// O que uma chamada **não** divide: montar o simplificador (em [`novo`](Self::novo)), montar
    /// a grade da malha original e a do nível e a lista de amostras (uma vez por nível, antes da
    /// medida) e extrair o nível. Cada um é proporcional ao número de triângulos do objeto (ver
    /// "Tempo" no módulo para os valores medidos).
    pub fn avancar(&mut self, orcamento: usize) -> bool {
        let mut restante = orcamento;
        while !self.concluido {
            if self.medindo.is_none() {
                self.simplificar_o_proximo_nivel(&mut restante);
                if self.medindo.is_none() && !self.concluido && restante == 0 {
                    return false;
                }
            }
            if let Some(m) = self.medindo.as_mut() {
                let lote = restante.saturating_mul(AMOSTRAS_POR_COLAPSO);
                let feitas = m.medidor.avancar(lote);
                restante = restante.saturating_sub(feitas.div_ceil(AMOSTRAS_POR_COLAPSO));
                if !m.medidor.concluido() {
                    return false;
                }
                let m = self.medindo.take().expect("medição em andamento");
                let medido = m.medidor.pior;
                let mut travou = m.travou;
                if medido > self.erro_maximo_mm * 1.0001 {
                    // O erro quadrático enganou: este nível (e os mais grossos) passaria do limite.
                    travou = true;
                } else {
                    self.niveis.push(NivelDaMalha {
                        malha: m.malha,
                        erro_mm: self.simplificador.erro_mm().max(medido),
                    });
                }
                self.fechar_nivel(travou);
            }
            if restante == 0 && !self.concluido {
                return false;
            }
        }
        true
    }

    /// Faz os colapsos do nível `proximo`. Se ele fechou e vale a pena medir, deixa a medição em
    /// `medindo`; se não vale, fecha o nível; se o orçamento acabou, não muda nada.
    fn simplificar_o_proximo_nivel(&mut self, restante: &mut usize) {
        let fracao = self.config.fracoes[self.proximo];
        let alvo = ((self.triangulos_originais as f64 * fracao).round() as usize)
            .max(TRIANGULOS_MINIMOS_DO_NIVEL);
        let antes = self.simplificador.colapsos();
        let trabalho_antes = self.simplificador.trabalho();
        let parada = self
            .simplificador
            .avancar(alvo, self.erro_maximo_mm, *restante);
        // O orçamento gasta o que for maior: os colapsos feitos ou o trabalho em colapsos
        // equivalentes (os primeiros colapsos, perto de vértices de grau alto, custam muito mais).
        let colapsos = self.simplificador.colapsos() - antes;
        let por_trabalho = (self.simplificador.trabalho() - trabalho_antes)
            .div_ceil(TRABALHO_POR_COLAPSO) as usize;
        *restante = restante.saturating_sub(colapsos.max(por_trabalho));
        if parada == Parada::Orcamento {
            return;
        }
        // Fechou o nível (com o alvo ou com o que deu).
        let atual = self.simplificador.triangulos_vivos();
        let anterior = self
            .niveis
            .last()
            .map_or(self.triangulos_originais, |n| n.malha.triangulos.len());
        let travou = matches!(parada, Parada::SemMaisColapsos | Parada::ErroMaximo);
        // Só vale um nível que tire pelo menos 10 % do anterior.
        if (atual as f64) <= 0.9 * anterior as f64 {
            let malha = self.simplificador.extrair();
            let medidor = MedidorDeDesvio::novo(
                &self.original,
                self.grade_original.clone(),
                Arc::new(malha.clone()),
                AMOSTRAS_DA_MEDIDA,
            );
            self.grade_original = medidor.grade_original();
            // Montar as grades e as amostras não se divide: cobra o que ele pesa no orçamento.
            *restante = restante.saturating_sub(medidor.total() / (AMOSTRAS_POR_COLAPSO * 4));
            self.medindo = Some(Medicao {
                medidor,
                malha,
                travou,
            });
        } else {
            self.fechar_nivel(travou);
        }
    }

    fn fechar_nivel(&mut self, travou: bool) {
        self.proximo += 1;
        if travou || self.proximo >= self.config.fracoes.len() {
            self.concluido = true;
        }
    }

    /// Os níveis gerados (chame depois de [`avancar`](Self::avancar) devolver `true`).
    pub fn concluir(self) -> NiveisDaMalha {
        NiveisDaMalha {
            niveis: self.niveis,
            triangulos_originais: self.triangulos_originais,
            referencia: self.referencia,
            colapsos: self.simplificador.colapsos(),
        }
    }
}

/// Quantas threads o programa usa para gerar níveis: **metade dos núcleos** (a interface, o driver
/// e o resto do sistema ficam com a outra metade; num notebook de 2 núcleos físicos e 4 lógicos, 2
/// threads), no mínimo uma. Todos os núcleos menos um brigava com a interface: na Intel a CPU e a
/// GPU dividem o mesmo limite de potência.
#[cfg(not(target_arch = "wasm32"))]
pub fn fios_padrao() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

/// Gera todos os níveis de uma malha de uma vez.
pub fn gerar_niveis(malha: &MalhaMundo, config: &ConfigNiveis) -> NiveisDaMalha {
    let mut g = GeradorDeNiveis::novo(malha, config);
    while !g.avancar(usize::MAX) {}
    g.concluir()
}

/// Como [`gerar_niveis`], em fatias de [`FATIA_DE_COLAPSOS`], conferindo `parar` entre elas: se
/// ele devolver `true` a geração é abandonada (`None`). Fora o que [`GeradorDeNiveis::avancar`]
/// não divide, a latência do cancelamento é de uma fatia (~0,2 s).
pub fn gerar_niveis_cancelavel(
    malha: &MalhaMundo,
    config: &ConfigNiveis,
    parar: &dyn Fn() -> bool,
) -> Option<NiveisDaMalha> {
    let mut g = GeradorDeNiveis::novo(malha, config);
    loop {
        if parar() {
            return None;
        }
        if g.avancar(FATIA_DE_COLAPSOS) {
            return Some(g.concluir());
        }
    }
}

/// Impressão digital (FNV-1a de 64 bits) do **conteúdo** da malha, invariante à translação (as
/// posições entram relativas à caixa e arredondadas a 1/1000 mm, a mesma tolerância da soldagem):
/// duas instâncias do mesmo recurso, só em lugares diferentes, têm a mesma chave.
pub fn chave_da_malha(malha: &MalhaMundo) -> u64 {
    let caixa = malha.caixa();
    let base = if caixa.e_vazia() { [0.0; 3] } else { caixa.min };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mistura = |x: u64| {
        for b in x.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mistura(malha.posicoes.len() as u64);
    mistura(malha.triangulos.len() as u64);
    for p in &malha.posicoes {
        for k in 0..3 {
            mistura(((p[k] - base[k]) * 1000.0).round() as i64 as u64);
        }
    }
    for t in &malha.triangulos {
        for v in t {
            mistura(u64::from(*v));
        }
    }
    for c in &malha.cores {
        mistura(u64::from(u32::from_le_bytes(*c)));
    }
    for a in &malha.aparencias {
        mistura(u64::from(*a));
    }
    for uv in &malha.uvs {
        for c in uv {
            mistura(u64::from(c[0].to_bits()));
            mistura(u64::from(c[1].to_bits()));
        }
    }
    h
}

/// Os níveis já gerados, por conteúdo da malha (não entram no arquivo do projeto). Compartilhável
/// entre threads. Não cresce sem limite: [`aparar`](Self::aparar) tira o que a cena atual não usa
/// quando passa do teto, e o app o esvazia ao trocar de projeto ([`limpar`](Self::limpar)).
#[derive(Default)]
pub struct CacheDeNiveis {
    estado: Mutex<EstadoDoCache>,
}

#[derive(Default)]
struct EstadoDoCache {
    /// chave → (último uso, níveis).
    mapa: BTreeMap<u64, (u64, Arc<NiveisDaMalha>)>,
    relogio: u64,
}

impl CacheDeNiveis {
    pub fn novo() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn travar(&self) -> std::sync::MutexGuard<'_, EstadoDoCache> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Os níveis de uma chave (e marca o uso: o mais usado por último é o último a sair).
    pub fn obter(&self, chave: u64) -> Option<Arc<NiveisDaMalha>> {
        let mut e = self.travar();
        e.relogio += 1;
        let agora = e.relogio;
        e.mapa.get_mut(&chave).map(|(uso, n)| {
            *uso = agora;
            Arc::clone(n)
        })
    }

    pub fn guardar(&self, chave: u64, niveis: Arc<NiveisDaMalha>) {
        let mut e = self.travar();
        e.relogio += 1;
        let agora = e.relogio;
        e.mapa.insert(chave, (agora, niveis));
    }

    pub fn len(&self) -> usize {
        self.travar().mapa.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Bytes estimados de tudo o que está guardado.
    pub fn bytes_estimados(&self) -> usize {
        self.travar()
            .mapa
            .values()
            .map(|(_, n)| n.bytes_estimados())
            .sum()
    }

    /// Esvazia o cache (outro projeto: o que foi gerado para o anterior não serve).
    pub fn limpar(&self) {
        self.travar().mapa.clear();
    }

    /// Mantém o cache dentro de `teto_de_bytes`: enquanto passar dele, sai a entrada **que a cena
    /// atual não usa** (`em_uso` são as chaves dela) usada há mais tempo. Nunca tira uma entrada em
    /// uso, mesmo que só elas passem do teto.
    pub fn aparar(&self, em_uso: &[u64], teto_de_bytes: usize) {
        let mut e = self.travar();
        let mut total: usize = e.mapa.values().map(|(_, n)| n.bytes_estimados()).sum();
        while total > teto_de_bytes {
            let Some(chave) = e
                .mapa
                .iter()
                .filter(|(k, _)| !em_uso.contains(k))
                .min_by_key(|(k, (uso, _))| (*uso, **k))
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((_, n)) = e.mapa.remove(&chave) {
                total -= n.bytes_estimados();
            }
        }
    }
}

/// O objeto é uma decoração pesada que pode ter níveis? (Chapas nunca; vidro e espelho nunca,
/// porque os passes deles usam listas de índices e planos achados na malha completa.)
pub fn pode_ter_niveis(cena: &CenaVista, indice: usize, config: &ConfigNiveis) -> bool {
    let Some(o) = cena.objetos.get(indice) else {
        return false;
    };
    if !matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }) {
        return false;
    }
    if o.malha.triangulos.len() < config.triangulos_minimos.max(1) {
        return false;
    }
    (0..o.malha.triangulos.len()).all(|i| {
        cena.aparencia(o.malha.aparencia_do_triangulo(i))
            .is_none_or(|a| {
                a.transparencia <= crate::realista::materiais::LIMIAR_VIDRO
                    && a.reflexo <= crate::realista::materiais::LIMIAR_ESPELHO
            })
    })
}

/// Triângulos das decorações da cena que podem ter níveis (ver [`pode_ter_niveis`]).
pub fn triangulos_de_decoracao_pesada(cena: &CenaVista, config: &ConfigNiveis) -> usize {
    (0..cena.objetos.len())
        .filter(|&i| pode_ter_niveis(cena, i, config))
        .map(|i| cena.objetos[i].malha.triangulos.len())
        .sum()
}

/// A cena vale a geração de níveis? Só se a decoração pesada dela soma pelo menos
/// [`ConfigNiveis::triangulos_de_decoracao_para_gerar`] triângulos (500 mil por padrão): uma cena
/// com um vaso de 25 mil triângulos não paga a CPU, a memória e o segundo buffer de GPU.
pub fn cena_precisa_de_niveis(cena: &CenaVista, config: &ConfigNiveis) -> bool {
    let total = triangulos_de_decoracao_pesada(cena, config);
    total > 0 && total >= config.triangulos_de_decoracao_para_gerar
}

/// Por que a geração de níveis de uma cena pode parar. Há dois tipos de motivo:
///
/// - **imediato** (outro projeto, a vista saiu do Realista): conferido a cada fatia de trabalho;
/// - **cena velha** (a cena mudou e já há uma mais nova esperando): conferido só **entre objetos**,
///   e o objeto em curso só é abandonado se `objeto_dispensado(chave)` disser que a cena nova não
///   o tem mais. Editar uma chapa não joga fora o minuto de CPU gasto numa decoração que não
///   mudou: ela termina, vai para o cache e a geração da cena nova a encontra pronta.
pub struct Cancelamento<'a> {
    pub imediato: &'a (dyn Fn() -> bool + Sync),
    pub cena_velha: &'a (dyn Fn() -> bool + Sync),
    pub objeto_dispensado: &'a (dyn Fn(u64) -> bool + Sync),
}

/// Os níveis de todos os objetos de uma cena (índice = posição em `cena.objetos`).
#[derive(Clone, Debug, Default)]
pub struct NiveisDaCena {
    pub por_objeto: Vec<Option<Arc<NiveisDaMalha>>>,
    /// Chave do conteúdo de cada objeto no momento da geração: se a cena mudar, o nível daquele
    /// objeto não vale mais (conferido em [`valido_para`](Self::valido_para)).
    pub chaves: Vec<Option<u64>>,
}

impl NiveisDaCena {
    /// Gera os níveis de uma cena inteira (bloqueante). Em etapas: [`GeradorDaCena`].
    pub fn gerar(cena: &CenaVista, cache: &CacheDeNiveis, config: &ConfigNiveis) -> Self {
        let mut g = GeradorDaCena::novo(cena, config.clone());
        while !g.avancar(cena, cache, usize::MAX) {}
        g.concluir()
    }

    /// Como [`gerar`](Self::gerar), com `fios` threads (um objeto por thread; só fora do
    /// navegador, que não tem threads). O resultado é **o mesmo** de `gerar`, byte a byte: cada
    /// malha é simplificada sozinha e a ordem em que as threads terminam não entra em nada. Objetos
    /// com a mesma chave (o mesmo recurso em vários lugares) são gerados uma vez. Os maiores vão
    /// primeiro, para as threads terminarem juntas. O programa usa `fios_padrao()` (metade dos
    /// núcleos, para a interface não engasgar). Sem [`cena_precisa_de_niveis`], devolve a cena sem
    /// nenhum nível.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn gerar_em_paralelo(
        cena: &CenaVista,
        cache: &CacheDeNiveis,
        config: &ConfigNiveis,
        fios: usize,
    ) -> Self {
        Self::gerar_em_paralelo_cancelavel(cena, cache, config, fios, &|| false).unwrap_or_default()
    }

    /// Como [`gerar_em_paralelo`](Self::gerar_em_paralelo), mas confere `parar` entre os objetos e
    /// entre as fatias de cada um ([`gerar_niveis_cancelavel`]): se ele devolver `true`, as threads
    /// param e o resultado é `None` (o que já foi feito fica no cache, para a próxima vez). Termina
    /// um objeto de uma fatia de cada vez, então a latência do cancelamento é de décimos de
    /// segundo para objetos de até ~160 mil triângulos; num de milhões, o preparo do simplificador
    /// e das grades da medida não confere `parar` e a latência chega a alguns segundos (medido: até
    /// ~4,5 s num objeto de 2 milhões; um desses leva ~60 s inteiro).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn gerar_em_paralelo_cancelavel(
        cena: &CenaVista,
        cache: &CacheDeNiveis,
        config: &ConfigNiveis,
        fios: usize,
        parar: &(dyn Fn() -> bool + Sync),
    ) -> Option<Self> {
        let cancelamento = Cancelamento {
            imediato: parar,
            cena_velha: &|| false,
            objeto_dispensado: &|_| false,
        };
        Self::gerar_em_paralelo_com(cena, cache, config, fios, &cancelamento)
    }

    /// Como [`gerar_em_paralelo_cancelavel`](Self::gerar_em_paralelo_cancelavel), com os dois
    /// motivos de parada separados ([`Cancelamento`]): uma cena nova só interrompe o objeto em
    /// curso se ele deixou de existir nela; do contrário o objeto termina (e vai para o cache) e a
    /// geração para **entre** objetos.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn gerar_em_paralelo_com(
        cena: &CenaVista,
        cache: &CacheDeNiveis,
        config: &ConfigNiveis,
        fios: usize,
        cancelamento: &Cancelamento<'_>,
    ) -> Option<Self> {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        let n = cena.objetos.len();
        let mut r = NiveisDaCena {
            por_objeto: vec![None; n],
            chaves: vec![None; n],
        };
        if !cena_precisa_de_niveis(cena, config) {
            return Some(r);
        }
        let candidatos: Vec<(usize, u64)> = (0..n)
            .filter(|&i| pode_ter_niveis(cena, i, config))
            .map(|i| (i, chave_da_malha(&cena.objetos[i].malha)))
            .collect();
        let mut unicos: Vec<(u64, usize)> = Vec::new();
        for &(i, k) in &candidatos {
            if !unicos.iter().any(|u| u.0 == k) {
                unicos.push((k, i));
            }
        }
        unicos.sort_by_key(|&(_, i)| (Reverse(cena.objetos[i].malha.triangulos.len()), i));
        let proximo = AtomicUsize::new(0);
        let abandonada = AtomicBool::new(false);
        let fios = fios.clamp(1, unicos.len().max(1));
        std::thread::scope(|escopo| {
            for _ in 0..fios {
                escopo.spawn(|| {
                    loop {
                        if abandonada.load(Ordering::Relaxed)
                            || (cancelamento.imediato)()
                            || (cancelamento.cena_velha)()
                        {
                            abandonada.store(true, Ordering::Relaxed);
                            break;
                        }
                        let j = proximo.fetch_add(1, Ordering::Relaxed);
                        let Some(&(chave, i)) = unicos.get(j) else {
                            break;
                        };
                        if cache.obter(chave).is_some() {
                            continue;
                        }
                        let parada = || {
                            abandonada.load(Ordering::Relaxed)
                                || (cancelamento.imediato)()
                                || (cancelamento.objeto_dispensado)(chave)
                        };
                        let Some(feitos) =
                            gerar_niveis_cancelavel(&cena.objetos[i].malha, config, &parada)
                        else {
                            abandonada.store(true, Ordering::Relaxed);
                            break;
                        };
                        // Objeto sem nenhum nível útil: não guarda (desenha-se a malha completa).
                        if !feitos.niveis.is_empty() {
                            cache.guardar(chave, Arc::new(feitos));
                        }
                    }
                });
            }
        });
        if abandonada.load(Ordering::Relaxed) {
            return None;
        }
        for (i, chave) in candidatos {
            if let Some(feitos) = cache.obter(chave) {
                r.por_objeto[i] = Some(feitos);
                r.chaves[i] = Some(chave);
            }
        }
        r.aparar_o_cache(cache);
        Some(r)
    }

    /// Mantém o cache dentro do teto ([`TETO_DO_CACHE_BYTES`]) tirando primeiro o que esta cena não
    /// usa.
    pub fn aparar_o_cache(&self, cache: &CacheDeNiveis) {
        let em_uso: Vec<u64> = self.chaves.iter().flatten().copied().collect();
        cache.aparar(&em_uso, TETO_DO_CACHE_BYTES);
    }

    /// A cópia só com os níveis que **ainda correspondem** à cena (a malha do objeto tem a mesma
    /// chave de quando foram gerados). Uma cena que mudou depois da geração perde só os níveis dos
    /// objetos que mudaram. Custa uma passada de hash pelos objetos que têm níveis.
    pub fn validar(&self, cena: &CenaVista) -> NiveisDaCena {
        let mut r = NiveisDaCena {
            por_objeto: vec![None; cena.objetos.len()],
            chaves: vec![None; cena.objetos.len()],
        };
        for (i, o) in cena.objetos.iter().enumerate() {
            let (Some(Some(n)), Some(Some(chave))) = (self.por_objeto.get(i), self.chaves.get(i))
            else {
                continue;
            };
            if n.triangulos_originais > 0 && chave_da_malha(&o.malha) == *chave {
                r.por_objeto[i] = Some(Arc::clone(n));
                r.chaves[i] = Some(*chave);
            }
        }
        r
    }

    /// Chama `f(objeto, nível, malha)` para cada nível de cada objeto (na ordem do
    /// [`LayoutDeMalhas`](crate::desenho::LayoutDeMalhas): objeto a objeto, do nível mais fino ao
    /// mais grosso), com a malha já levada à posição do objeto. Use depois de
    /// [`validar`](Self::validar).
    pub fn para_cada_nivel(&self, cena: &CenaVista, mut f: impl FnMut(usize, usize, &MalhaMundo)) {
        for (i, o) in cena.objetos.iter().enumerate() {
            let Some(Some(n)) = self.por_objeto.get(i) else {
                continue;
            };
            for k in 1..=n.niveis.len() {
                if let Some(m) = n.malha_do_nivel(k, o.caixa.min) {
                    f(i, k, &m);
                }
            }
        }
    }

    /// Como [`para_cada_nivel`](Self::para_cada_nivel), só para os triângulos dos níveis no intervalo
    /// `tris` da sequência dos níveis (contada em triângulos, na mesma ordem do
    /// [`LayoutDeMalhas`](crate::desenho::LayoutDeMalhas)). `f` recebe o objeto, a malha do nível e o
    /// intervalo, dentro dessa malha, dos triângulos que caem em `tris`. Um nível que não cruza o
    /// intervalo não é copiado: montar um bloco custa só os níveis que ele ocupa.
    pub fn para_cada_nivel_no_intervalo(
        &self,
        cena: &CenaVista,
        tris: Range<u32>,
        mut f: impl FnMut(usize, &MalhaMundo, Range<usize>),
    ) {
        let mut inicio = 0u32;
        for (i, o) in cena.objetos.iter().enumerate() {
            let Some(Some(n)) = self.por_objeto.get(i) else {
                continue;
            };
            for k in 1..=n.niveis.len() {
                if inicio >= tris.end {
                    return;
                }
                let fim = inicio + n.niveis[k - 1].malha.triangulos.len() as u32;
                let (de, ate) = (tris.start.max(inicio), tris.end.min(fim));
                if de < ate
                    && let Some(m) = n.malha_do_nivel(k, o.caixa.min)
                {
                    f(i, &m, (de - inicio) as usize..(ate - inicio) as usize);
                }
                inicio = fim;
            }
        }
    }

    /// Quantos objetos têm níveis.
    pub fn objetos_com_niveis(&self) -> usize {
        self.por_objeto.iter().flatten().count()
    }
}

/// Gera os níveis de uma cena em etapas.
pub struct GeradorDaCena {
    config: ConfigNiveis,
    /// A cena passou do limite de decoração pesada ([`cena_precisa_de_niveis`]); senão não há
    /// nada a gerar.
    ativo: bool,
    proximo: usize,
    total: usize,
    atual: Option<(usize, u64, GeradorDeNiveis)>,
    resultado: NiveisDaCena,
}

impl GeradorDaCena {
    pub fn novo(cena: &CenaVista, config: ConfigNiveis) -> Self {
        let n = cena.objetos.len();
        GeradorDaCena {
            ativo: cena_precisa_de_niveis(cena, &config),
            config,
            proximo: 0,
            total: n,
            atual: None,
            resultado: NiveisDaCena {
                por_objeto: vec![None; n],
                chaves: vec![None; n],
            },
        }
    }

    /// Quantos objetos já foram vistos, de quantos.
    pub fn progresso(&self) -> (usize, usize) {
        (self.proximo, self.total)
    }

    /// Faz até `orcamento` colapsos. `true` = terminou. `cena` deve ser a mesma de `novo`.
    pub fn avancar(&mut self, cena: &CenaVista, cache: &CacheDeNiveis, orcamento: usize) -> bool {
        let mut restante = orcamento;
        loop {
            if self.atual.is_none() {
                // Procura o próximo objeto que pode ter níveis.
                while self.ativo
                    && self.proximo < self.total
                    && !pode_ter_niveis(cena, self.proximo, &self.config)
                {
                    self.proximo += 1;
                }
                if !self.ativo || self.proximo >= self.total {
                    self.resultado.aparar_o_cache(cache);
                    return true;
                }
                let i = self.proximo;
                let malha = &cena.objetos[i].malha;
                let chave = chave_da_malha(malha);
                if let Some(feitos) = cache.obter(chave) {
                    self.resultado.por_objeto[i] = Some(feitos);
                    self.resultado.chaves[i] = Some(chave);
                    self.proximo += 1;
                    continue;
                }
                self.atual = Some((i, chave, GeradorDeNiveis::novo(malha, &self.config)));
                // Montar o simplificador (quádricas e heap) não se divide: cobra o que ele pesa
                // (~0,45 s para 160 mil triângulos, o mesmo que ~16 mil colapsos), e a fatia
                // termina logo depois dele em vez de somar os primeiros colapsos.
                restante = restante
                    .saturating_sub(malha.triangulos.len() / TRIANGULOS_POR_COLAPSO_DO_PREPARO);
                if restante == 0 {
                    return false;
                }
            }
            let Some((i, chave, g)) = self.atual.as_mut() else {
                continue;
            };
            let antes = g.simplificador.colapsos();
            let terminou = g.avancar(restante);
            restante = restante.saturating_sub(g.simplificador.colapsos() - antes);
            if !terminou {
                return false;
            }
            let (i, chave) = (*i, *chave);
            if let Some((_, _, g)) = self.atual.take() {
                let niveis = Arc::new(g.concluir());
                // Objeto sem nenhum nível útil: não guarda (e o desenho usa a malha completa).
                if !niveis.niveis.is_empty() {
                    cache.guardar(chave, Arc::clone(&niveis));
                    self.resultado.por_objeto[i] = Some(niveis);
                    self.resultado.chaves[i] = Some(chave);
                }
            }
            self.proximo += 1;
            if restante == 0 && self.proximo < self.total {
                return false;
            }
        }
    }

    pub fn concluir(self) -> NiveisDaCena {
        self.resultado
    }
}

// ---------------------------------------------------------------------------------------------
// Escolha do nível pelo tamanho na tela
// ---------------------------------------------------------------------------------------------

/// Distância do ponto à caixa (0 se está dentro).
pub fn distancia_a_caixa(p: V3, c: &Caixa3) -> f64 {
    let mut s = 0.0;
    for ((&x, &lo), &hi) in p.iter().zip(&c.min).zip(&c.max) {
        let d = (lo - x).max(0.0).max(x - hi);
        s += d * d;
    }
    s.sqrt()
}

/// Tamanho de um pixel, em mm, a `distancia` mm do olho (na perspectiva) ou em qualquer
/// distância (na projeção paralela). `altura_px` é a altura da **imagem inteira**.
pub fn mm_por_pixel(camera: &CameraVista, distancia: f64, altura_px: u32) -> f64 {
    let h = f64::from(altura_px.max(1));
    match camera.projecao {
        modelo::Projecao::Perspectiva { campo_de_visao } => {
            2.0 * distancia.max(camera.perto.max(1e-6)) * (campo_de_visao.to_radians() / 2.0).tan()
                / h
        }
        modelo::Projecao::Ortogonal { altura } => altura / h,
    }
}

/// O nível a desenhar de um objeto: `0` = a malha completa, `k >= 1` = `niveis[k - 1]`. Escolhe o
/// **mais grosso** cujo erro projetado (`erro_mm * FATOR_DE_SEGURANCA_DO_ERRO`, em pixels, na
/// parte da caixa mais perto do olho) não passa de `tolerancia_px`. Câmera dentro da caixa ou
/// erro desconhecido: malha completa. Sem estado: o mesmo quadro dá sempre o mesmo nível.
pub fn escolher_nivel(
    niveis: &NiveisDaMalha,
    caixa: &Caixa3,
    camera: &CameraVista,
    altura_px: u32,
    tolerancia_px: f64,
) -> usize {
    let erros: Vec<f64> = niveis.niveis.iter().map(|n| n.erro_mm).collect();
    escolher_nivel_por_erros(&erros, caixa, camera, altura_px, tolerancia_px)
}

/// Como [`escolher_nivel`], só com os erros (mm) dos níveis, do mais fino ao mais grosso.
pub fn escolher_nivel_por_erros(
    erros_mm: &[f64],
    caixa: &Caixa3,
    camera: &CameraVista,
    altura_px: u32,
    tolerancia_px: f64,
) -> usize {
    let d = distancia_a_caixa(camera.olho, caixa);
    let pixel = mm_por_pixel(camera, d, altura_px);
    if !(pixel.is_finite() && pixel > 0.0) {
        return 0;
    }
    let mut escolhido = 0;
    for (i, erro) in erros_mm.iter().enumerate() {
        let erro_px = erro * FATOR_DE_SEGURANCA_DO_ERRO / pixel;
        if erro_px <= tolerancia_px {
            escolhido = i + 1;
        } else {
            break;
        }
    }
    escolhido
}

/// Mapa de apoio usado só nos testes e na bancada: contagem de triângulos por nível.
pub fn contagens(niveis: &NiveisDaMalha) -> Vec<usize> {
    niveis
        .niveis
        .iter()
        .map(|n| n.malha.triangulos.len())
        .collect()
}

#[cfg(test)]
pub(crate) mod testes;
