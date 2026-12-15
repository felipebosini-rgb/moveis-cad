//! O que desenhar em cada passe: recorte pela pirâmide de visão (a caixa de cada objeto) e
//! escolha do nível de detalhe, sem tocar na GPU (por isso é testável sempre).
//!
//! # Layout
//!
//! A malha do [`Renderizador`](crate::Renderizador) vai em **blocos** de GPU ([`crate::blocos`]),
//! cada um com o seu buffer de vértices (3 vértices por triângulo, na ordem de
//! [`crate::montagem::montar_vertices`]). Um objeto é um **intervalo** de triângulos da sequência
//! inteira, que pode cair em mais de um bloco (um objeto maior que o bloco é partido em
//! fronteiras de triângulo). [`LayoutDeMalhas`] guarda esses intervalos, a caixa de cada objeto e
//! (para os objetos pesados) os intervalos dos níveis simplificados, que ficam nos blocos de níveis
//! (um conjunto à parte). Cada intervalo do plano carrega o índice do bloco e o intervalo local
//! dentro dele. Cenas com vidro desenham os triângulos opacos e os de vidro por listas de índices
//! (ver [`crate::realista::materiais::indices_opacos_e_vidro`]), uma lista por bloco; o layout guarda
//! também os intervalos de cada objeto nessas listas.
//!
//! # Recorte
//!
//! [`Volume`] testa uma caixa contra os planos de um volume de recorte (a matriz
//! projeção · visão, relativa à origem dos vértices): a caixa só fica de fora se os **oito cantos**
//! estão fora do **mesmo** plano (o teste é linear no espaço de recorte e vale com `w` negativo).
//! É conservador (uma caixa que o volume só roça fica dentro) e leva uma margem de alguns pixels
//! para o deslocamento subpixel do acúmulo, de modo que **recortar não muda um único byte da
//! imagem**: o que sai da lista não teria nenhum fragmento. Os passes de sombra testam só os
//! planos laterais (um objeto fora deles não escreve em nenhum texel do mapa, qualquer que seja a
//! profundidade).
//!
//! Os intervalos vizinhos do **mesmo bloco** são **fundidos** num `draw` só: sem recorte, sem níveis
//! e com a cena num bloco só, a lista de um quadro é exatamente `0..n`, a chamada de antes.
//!
//! # Blocos
//!
//! A malha não cabe, em cenas grandes, num buffer só (ver [`crate::blocos`]). Os triângulos são
//! repartidos em **blocos** contíguos, cada um com o seu buffer: um objeto que cabe num bloco fica
//! inteiro nele, um maior é partido em fronteira de triângulo e vira um [`Pedaco`] por bloco que ocupa.
//! Cada intervalo que o plano devolve ([`Faixa`]) diz em **qual bloco** ele está e o intervalo
//! **local** do bloco, então um passe desenha com o buffer certo.

use std::collections::BTreeMap;
use std::ops::Range;

use modelo::Transformacao;

use crate::blocos::{bloco_de, planejar};
use crate::cena::{CenaVista, IdMalhaBase, ReferenciaObjeto};
use crate::matematica::{Caixa3, Mat4, V3, recortar};
use crate::realista::materiais::{CAPACIDADE, LIMIAR_VIDRO};
use crate::simplificacao::NiveisDaCena;

/// Um pedaço de um objeto (ou de um nível) dentro de um bloco. Os intervalos são **locais** ao
/// bloco (no buffer dele).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pedaco {
    /// O bloco (índice em [`LayoutDeMalhas::blocos`], ou em [`LayoutDeMalhas::blocos_niveis`] para
    /// os níveis).
    pub bloco: u32,
    /// Vértices (3 por triângulo) no buffer do bloco.
    pub vertices: Range<u32>,
    /// Posições na lista de índices opacos do bloco (só a malha completa; vazio nos níveis).
    pub opacos: Range<u32>,
    /// Posições na lista de índices de vidro do bloco (só a malha completa; vazio nos níveis).
    pub vidro: Range<u32>,
}

/// Um intervalo de um bloco, o que um passe desenha numa chamada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faixa {
    /// O bloco em que o intervalo está.
    pub bloco: u32,
    /// O intervalo, local ao bloco.
    pub intervalo: Range<u32>,
}

/// Uma cópia dentro de um [`GrupoInstanciadoNoLayout`].
#[derive(Clone, Debug, PartialEq)]
pub struct InstanciaNoLayout {
    /// Índice do objeto em [`CenaVista::objetos`].
    pub indice_objeto: usize,
    /// Id numérico do objeto (imagem de id / passes da IA).
    pub id: u32,
    /// Caixa no mundo (usada pelo recorte pela visão).
    pub caixa: Caixa3,
    /// Transformação local da malha-base → mundo (mm).
    pub transformacao: Transformacao,
}

/// Um grupo de decorações que compartilham a mesma malha-base em [`CenaVista::malhas_base`] e
/// sobem uma única vez para a GPU com instanciamento.
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoInstanciadoNoLayout {
    /// Índice em [`CenaVista::malhas_base`].
    pub base: IdMalhaBase,
    /// Origem local subtraída dos vértices da malha-base para preservar precisão `f32`.
    pub ponto_base: V3,
    /// Blocos de triângulos da malha-base (intervalos locais à malha-base, respeitando o teto do
    /// buffer da GPU).
    pub blocos: Vec<Range<u32>>,
    /// Total de triângulos da malha-base (uma única cópia).
    pub triangulos_da_base: u32,
    /// Se a malha-base tem algum triângulo com aparência de vidro.
    pub com_vidro: bool,
    /// Todas as cópias ativas deste grupo, na ordem em que aparecem em [`CenaVista::objetos`].
    pub instancias: Vec<InstanciaNoLayout>,
}

/// Uma faixa contígua de instâncias de um grupo a desenhar num passe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaixaInstanciada {
    /// Índice em [`LayoutDeMalhas::instanciados`].
    pub grupo: u32,
    /// Intervalo contíguo de instâncias dentro do buffer de instâncias do grupo.
    pub instancias: Range<u32>,
    /// Quantos blocos de vértices a malha-base deste grupo ocupa (para contagem de chamadas).
    pub blocos: u32,
}

/// Onde um objeto está nos blocos.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetoNoLayout {
    /// Caixa no mundo.
    pub caixa: Caixa3,
    /// Os pedaços da malha completa direta, na ordem dos triângulos (um por bloco que o objeto
    /// ocupa). Vazio quando o objeto pertence a um grupo instanciado.
    pub pedacos: Vec<Pedaco>,
    /// Se o objeto é desenhado via instanciamento GPU: `(indice_do_grupo, indice_da_instancia)`.
    pub instancia: Option<(u32, u32)>,
    /// Os pedaços de cada nível (`[0]` = o nível 1, o mais fino) no buffer de níveis.
    pub niveis: Vec<Vec<Pedaco>>,
    /// Erro (mm) de cada nível, na mesma ordem.
    pub erros_mm: Vec<f64>,
}

/// Os intervalos de todos os objetos de uma cena, repartidos em blocos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutDeMalhas {
    pub objetos: Vec<ObjetoNoLayout>,
    /// Índices em [`CenaVista::objetos`] que vão nos blocos diretos (chapas, ferragens, decorações
    /// sem malha-base ou com apenas 1 cópia ativa).
    pub diretos: Vec<usize>,
    /// Grupos de decorações repetidas (2 ou mais cópias ativas da mesma malha-base) desenhados por
    /// instanciamento GPU.
    pub instanciados: Vec<GrupoInstanciadoNoLayout>,
    /// Os triângulos de cada bloco da malha completa direta (intervalos **globais**, contíguos,
    /// cobrindo [`diretos`](Self::diretos)). Bloco `k` = os vértices `3·início..3·fim`.
    pub blocos: Vec<Range<u32>>,
    /// Os triângulos de cada bloco dos níveis (intervalos globais na ordem dos níveis).
    pub blocos_niveis: Vec<Range<u32>>,
    /// Vértices do buffer principal direto (todos os blocos diretos).
    pub total_vertices: u32,
    /// Vértices do buffer de níveis (todos os blocos).
    pub total_vertices_niveis: u32,
    /// Alguma aparência da cena é de vidro (os passes usam listas de índices).
    pub com_vidro: bool,
}

/// Quantos índices opacos e de vidro (em triângulos) já foram postos em cada bloco.
type Contadores = Vec<(u32, u32)>;

impl LayoutDeMalhas {
    /// Monta o layout da cena e dos níveis (se há), com no máximo `triangulos_por_bloco` triângulos
    /// por bloco (ver [`crate::blocos::triangulos_por_bloco`]; `u32::MAX` = um bloco só). Os níveis
    /// já devem ter passado por [`NiveisDaCena::validar`] (aqui valem como estão).
    pub fn novo(
        cena: &CenaVista,
        niveis: Option<&NiveisDaCena>,
        triangulos_por_bloco: u32,
    ) -> Self {
        let vidro_de = |id: u32| {
            let id = id as usize;
            id > 0
                && id <= cena.aparencias.len().min(CAPACIDADE)
                && cena.aparencias[id - 1].transparencia > LIMIAR_VIDRO
        };
        let niveis_do = |i: usize| {
            niveis
                .and_then(|v| v.por_objeto.get(i))
                .and_then(|n| n.as_ref())
        };
        // Agrupa decorações ativas que compartilham a mesma malha-base (>= 2 cópias) para
        // instanciamento GPU. Chapas, ferragens e decorações únicas ficam nos blocos diretos.
        let mut copias_por_base: BTreeMap<IdMalhaBase, Vec<usize>> = BTreeMap::new();
        for (i, o) in cena.objetos.iter().enumerate() {
            if !matches!(o.referencia, ReferenciaObjeto::Decoracao { .. })
                || o.malha.triangulos.is_empty()
            {
                continue;
            }
            if let Some(inst) = o.instancia
                && cena
                    .malhas_base
                    .get(inst.base as usize)
                    .is_some_and(|m| !m.triangulos.is_empty())
            {
                copias_por_base.entry(inst.base).or_default().push(i);
            }
        }
        let mut grupo_do_objeto: Vec<Option<(u32, u32)>> = vec![None; cena.objetos.len()];
        let mut instanciados = Vec::new();
        let mut com_vidro_instanciado = false;
        for (base, indices) in copias_por_base {
            if indices.len() < 2 {
                continue;
            }
            let malha_base = &cena.malhas_base[base as usize];
            let n_base = malha_base.triangulos.len() as u32;
            let blocos_base = planejar([n_base], triangulos_por_bloco);
            let caixa_base = malha_base.caixa();
            let ponto_base = if caixa_base.e_vazia() {
                [0.0; 3]
            } else {
                caixa_base.min
            };
            let grupo_vidro = (0..malha_base.triangulos.len())
                .any(|t| vidro_de(malha_base.aparencia_do_triangulo(t)));
            com_vidro_instanciado |= grupo_vidro;
            let idx_grupo = instanciados.len() as u32;
            let mut instancias = Vec::with_capacity(indices.len());
            for (k, &indice_objeto) in indices.iter().enumerate() {
                let o = &cena.objetos[indice_objeto];
                let transformacao = o
                    .instancia
                    .expect("objeto no grupo tem instancia")
                    .transformacao;
                grupo_do_objeto[indice_objeto] = Some((idx_grupo, k as u32));
                instancias.push(InstanciaNoLayout {
                    indice_objeto,
                    id: o.id,
                    caixa: o.caixa,
                    transformacao,
                });
            }
            instanciados.push(GrupoInstanciadoNoLayout {
                base,
                ponto_base,
                blocos: blocos_base,
                triangulos_da_base: n_base,
                com_vidro: grupo_vidro,
                instancias,
            });
        }

        let diretos: Vec<usize> = (0..cena.objetos.len())
            .filter(|&i| grupo_do_objeto[i].is_none())
            .collect();

        // Os blocos da malha completa direta e dos níveis, cada um na sua sequência.
        let blocos = planejar(
            diretos
                .iter()
                .map(|&i| cena.objetos[i].malha.triangulos.len() as u32),
            triangulos_por_bloco,
        );
        let blocos_niveis = planejar(
            (0..cena.objetos.len()).flat_map(|i| {
                niveis_do(i)
                    .into_iter()
                    .flat_map(|n| n.niveis.iter().map(|k| k.malha.triangulos.len() as u32))
            }),
            triangulos_por_bloco,
        );
        let mut l = LayoutDeMalhas {
            diretos,
            instanciados,
            total_vertices: 3 * blocos.last().map_or(0, |r| r.end),
            total_vertices_niveis: 3 * blocos_niveis.last().map_or(0, |r| r.end),
            blocos,
            blocos_niveis,
            com_vidro: com_vidro_instanciado,
            ..LayoutDeMalhas::default()
        };
        let mut cont = vec![(0, 0); l.blocos.len()];
        let mut cont_niveis = vec![(0, 0); l.blocos_niveis.len()];
        let (mut t_global, mut t_nivel) = (0u32, 0u32);
        for (i, o) in cena.objetos.iter().enumerate() {
            let instancia = grupo_do_objeto[i];
            let mut pedacos = Vec::new();
            if instancia.is_none() {
                let n = o.malha.triangulos.len() as u32;
                for t in 0..n {
                    let vidro = vidro_de(o.malha.aparencia_do_triangulo(t as usize));
                    l.com_vidro |= vidro;
                    acrescentar(
                        &mut pedacos,
                        &l.blocos,
                        &mut cont,
                        t_global + t,
                        Some(vidro),
                    );
                }
                t_global += n;
            }
            let mut niveis_do_objeto = Vec::new();
            let mut erros_mm = Vec::new();
            if let Some(nv) = niveis_do(i) {
                for nivel in &nv.niveis {
                    let mut pedacos_do_nivel = Vec::new();
                    for t in 0..nivel.malha.triangulos.len() as u32 {
                        acrescentar(
                            &mut pedacos_do_nivel,
                            &l.blocos_niveis,
                            &mut cont_niveis,
                            t_nivel + t,
                            None,
                        );
                    }
                    t_nivel += nivel.malha.triangulos.len() as u32;
                    niveis_do_objeto.push(pedacos_do_nivel);
                    erros_mm.push(nivel.erro_mm);
                }
            }
            l.objetos.push(ObjetoNoLayout {
                caixa: o.caixa,
                pedacos,
                instancia,
                niveis: niveis_do_objeto,
                erros_mm,
            });
        }
        l
    }

    /// Algum objeto tem níveis.
    pub fn tem_niveis(&self) -> bool {
        self.total_vertices_niveis > 0
    }

    /// Monta a lista de desenho de um passe: os objetos que `visivel` aceita, cada um no nível de
    /// `escolhas` (`0` = completo; `k` = nível `k`; faltando ou fora da faixa = completo).
    pub fn listar(&self, escolhas: &[u8], visivel: &dyn Fn(&Caixa3) -> bool) -> PlanoDeDesenho {
        let mut p = PlanoDeDesenho::default();
        // Faixas de instâncias com a posição (ordem do objeto) da primeira cópia, para manter a
        // ordem de desenho dos vidros. As cópias opacas de um mesmo grupo se juntam mesmo com
        // outros grupos no meio (M10): a ordem entre opacos não muda a imagem.
        let mut faixas_inst: Vec<(usize, FaixaInstanciada)> = Vec::new();
        let mut opacas: BTreeMap<u32, (usize, Vec<u32>)> = BTreeMap::new();
        for (i, o) in self.objetos.iter().enumerate() {
            if o.pedacos.is_empty() && o.instancia.is_none() && o.niveis.is_empty() {
                continue;
            }
            if !visivel(&o.caixa) {
                p.recortados += 1;
                continue;
            }
            let nivel = escolhas.get(i).copied().unwrap_or(0) as usize;
            p.objetos += 1;
            if nivel > 0
                && let Some(pedacos) = o.niveis.get(nivel - 1)
            {
                for q in pedacos {
                    juntar(&mut p.niveis, q.bloco, q.vertices.clone());
                    p.vertices += q.vertices.end - q.vertices.start;
                }
                p.com_nivel += 1;
                continue;
            }
            if let Some((grupo, idx_inst)) = o.instancia {
                let g = &self.instanciados[grupo as usize];
                if g.com_vidro {
                    let blocos = g.blocos.len() as u32;
                    match faixas_inst.last_mut() {
                        Some((_, f)) if f.grupo == grupo && f.instancias.end == idx_inst => {
                            f.instancias.end = idx_inst + 1;
                        }
                        _ => faixas_inst.push((
                            i,
                            FaixaInstanciada {
                                grupo,
                                instancias: idx_inst..idx_inst + 1,
                                blocos,
                            },
                        )),
                    }
                } else {
                    opacas
                        .entry(grupo)
                        .or_insert_with(|| (i, Vec::new()))
                        .1
                        .push(idx_inst);
                }
                p.vertices += 3 * g.triangulos_da_base;
                continue;
            }
            for q in &o.pedacos {
                juntar(&mut p.completo, q.bloco, q.vertices.clone());
                juntar(&mut p.opacos, q.bloco, q.opacos.clone());
                juntar(&mut p.vidro, q.bloco, q.vidro.clone());
                p.vertices += q.vertices.end - q.vertices.start;
            }
        }
        for (grupo, (primeira, idxs)) in opacas {
            let blocos = self.instanciados[grupo as usize].blocos.len() as u32;
            for r in intervalos_contiguos(idxs) {
                faixas_inst.push((
                    primeira,
                    FaixaInstanciada {
                        grupo,
                        instancias: r,
                        blocos,
                    },
                ));
            }
        }
        faixas_inst.sort_by_key(|(ordem, _)| *ordem);
        p.instancias = faixas_inst.into_iter().map(|(_, f)| f).collect();
        p
    }

    /// A lista de tudo, no nível completo, sem recorte.
    pub fn tudo(&self) -> PlanoDeDesenho {
        self.listar(&[], &|_| true)
    }
}

/// Põe o triângulo `g` (global na sequência do seu conjunto de blocos) no pedaço certo: no último
/// pedaço, se for do mesmo bloco e vier logo depois; senão num pedaço novo. `vidro` é `None` para
/// os níveis (que não têm listas de índices).
fn acrescentar(
    pedacos: &mut Vec<Pedaco>,
    blocos: &[Range<u32>],
    cont: &mut Contadores,
    g: u32,
    vidro: Option<bool>,
) {
    let k = bloco_de(blocos, g);
    // Posição do triângulo no bloco (em triângulos) e no bloco de índices (opacos ou de vidro).
    let local = g - blocos[k].start;
    let (opacos, vidros) = &mut cont[k];
    let vai_para_vidro = vidro == Some(true);
    let posicao = if vai_para_vidro { *vidros } else { *opacos };
    let k = k as u32;
    let continua = pedacos
        .last()
        .is_some_and(|p| p.bloco == k && p.vertices.end == 3 * local);
    if continua {
        let p = pedacos.last_mut().expect("há um pedaço");
        p.vertices.end += 3;
        if vidro.is_some() {
            let lista = if vai_para_vidro {
                &mut p.vidro
            } else {
                &mut p.opacos
            };
            if lista.start == lista.end {
                *lista = 3 * posicao..3 * posicao + 3;
            } else {
                lista.end = 3 * posicao + 3;
            }
        }
    } else {
        let mut p = Pedaco {
            bloco: k,
            vertices: 3 * local..3 * local + 3,
            opacos: 0..0,
            vidro: 0..0,
        };
        if vidro.is_some() {
            let lista = if vai_para_vidro {
                &mut p.vidro
            } else {
                &mut p.opacos
            };
            *lista = 3 * posicao..3 * posicao + 3;
        }
        pedacos.push(p);
    }
    if vidro.is_some() {
        if vai_para_vidro {
            *vidros += 1;
        } else {
            *opacos += 1;
        }
    }
}

/// Põe um intervalo de um bloco na lista, fundido com o último se for do mesmo bloco e vier logo
/// depois.
fn juntar(lista: &mut Vec<Faixa>, bloco: u32, r: Range<u32>) {
    if r.is_empty() {
        return;
    }
    if let Some(ultimo) = lista.last_mut()
        && ultimo.bloco == bloco
        && ultimo.intervalo.end == r.start
    {
        ultimo.intervalo.end = r.end;
        return;
    }
    lista.push(Faixa {
        bloco,
        intervalo: r,
    });
}

/// Os intervalos de índices seguidos de uma lista crescente (`[0, 1, 2, 5]` dá `0..3` e `5..6`).
fn intervalos_contiguos(mut idxs: Vec<u32>) -> Vec<Range<u32>> {
    idxs.sort_unstable();
    let mut saida: Vec<Range<u32>> = Vec::new();
    for i in idxs {
        match saida.last_mut() {
            Some(r) if r.end == i => r.end = i + 1,
            _ => saida.push(i..i + 1),
        }
    }
    saida
}

/// O que um passe desenha, em intervalos fundidos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanoDeDesenho {
    /// Intervalos de vértices da malha completa (cenas sem vidro; desenho sem índices).
    pub completo: Vec<Faixa>,
    /// Intervalos da lista de índices opacos (cenas com vidro).
    pub opacos: Vec<Faixa>,
    /// Intervalos da lista de índices de vidro.
    pub vidro: Vec<Faixa>,
    /// Intervalos de vértices dos níveis.
    pub niveis: Vec<Faixa>,
    /// Faixas de instâncias dos grupos instanciados visíveis neste passe.
    pub instancias: Vec<FaixaInstanciada>,
    /// Objetos desenhados.
    pub objetos: u32,
    /// Objetos que o recorte tirou.
    pub recortados: u32,
    /// Objetos desenhados em nível simplificado.
    pub com_nivel: u32,
    /// Vértices (3 por triângulo) desenhados na malha completa e nos níveis (os de vidro e os
    /// índices opacos entram pela contagem de `completo`; em cenas com vidro use
    /// [`triangulos`](Self::triangulos)).
    pub vertices: u32,
}

impl PlanoDeDesenho {
    /// Triângulos desenhados.
    pub fn triangulos(&self) -> u32 {
        self.vertices / 3
    }

    /// Quantas chamadas de desenho (`draw` / `draw_indexed`) o plano faz, no buffer principal.
    pub fn chamadas(&self, com_vidro_na_cena: bool, so_vidro: bool) -> usize {
        let principal = if so_vidro {
            self.vidro.len()
        } else if com_vidro_na_cena {
            self.opacos.len()
        } else {
            self.completo.len()
        };
        let instanciadas: usize = self.instancias.iter().map(|f| f.blocos as usize).sum();
        principal + instanciadas + if so_vidro { 0 } else { self.niveis.len() }
    }
}

/// O que o último quadro desenhou na passada da câmera (para os testes e a bancada).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EstatisticasDeDesenho {
    /// Objetos desenhados.
    pub objetos: u32,
    /// Objetos que o recorte pela visão tirou.
    pub recortados: u32,
    /// Objetos desenhados em nível simplificado.
    pub com_nivel: u32,
    /// Triângulos desenhados (malha completa e níveis).
    pub triangulos: u32,
    /// Chamadas de desenho do passe principal da câmera.
    pub chamadas: u32,
}

impl PlanoDeDesenho {
    /// Resume o plano.
    pub fn estatisticas(&self, com_vidro_na_cena: bool) -> EstatisticasDeDesenho {
        EstatisticasDeDesenho {
            objetos: self.objetos,
            recortados: self.recortados,
            com_nivel: self.com_nivel,
            triangulos: self.triangulos(),
            chamadas: self.chamadas(com_vidro_na_cena, false) as u32,
        }
    }
}

/// Quais planos do volume de recorte testar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planos(u8);

impl Planos {
    pub const ESQUERDA: Planos = Planos(1);
    pub const DIREITA: Planos = Planos(2);
    pub const BAIXO: Planos = Planos(4);
    pub const CIMA: Planos = Planos(8);
    pub const PERTO: Planos = Planos(16);
    pub const LONGE: Planos = Planos(32);
    /// Os quatro laterais.
    pub const LATERAIS: Planos = Planos(15);
    /// Os seis.
    pub const TODOS: Planos = Planos(63);
    /// Laterais e o distante (o espelho tem plano próximo oblíquo, que não se testa aqui).
    pub const SEM_PERTO: Planos = Planos(47);

    fn tem(self, outro: Planos) -> bool {
        self.0 & outro.0 != 0
    }
}

/// Um volume de recorte: a matriz projeção · visão (relativa a `origem`) e os planos testados.
#[derive(Clone, Copy, Debug)]
pub struct Volume {
    matriz: Mat4,
    origem: V3,
    planos: Planos,
    /// Folga em coordenadas normalizadas (2 = a largura da imagem).
    margem: f64,
}

impl Volume {
    /// `margem_px`: folga, em pixels de uma imagem com o menor lado `lado_px`. O deslocamento
    /// subpixel do acúmulo move o volume até meio pixel; 2 pixels de margem cobrem com sobra.
    pub fn novo(matriz: &Mat4, origem: V3, planos: Planos, margem_px: f64, lado_px: u32) -> Self {
        Volume {
            matriz: *matriz,
            origem,
            planos,
            margem: 2.0 * margem_px / f64::from(lado_px.max(1)) + 1e-4,
        }
    }

    /// A caixa (do mundo) pode aparecer neste volume? `false` só quando certamente não.
    pub fn pode_ver(&self, caixa: &Caixa3) -> bool {
        if caixa.e_vazia() || caixa.min.iter().chain(&caixa.max).any(|c| !c.is_finite()) {
            return true;
        }
        let m = 1.0 + self.margem;
        let mut cantos = [[0.0; 4]; 8];
        for (k, c) in caixa.cantos().iter().enumerate() {
            let rel = [
                c[0] - self.origem[0],
                c[1] - self.origem[1],
                c[2] - self.origem[2],
            ];
            cantos[k] = recortar(&self.matriz, rel);
        }
        // Cada plano é `f(c) >= 0` dentro; fora = os oito com `f < 0`.
        let fora = |f: &dyn Fn(&[f64; 4]) -> f64| cantos.iter().all(|c| f(c) < 0.0);
        if self.planos.tem(Planos::ESQUERDA) && fora(&|c| c[0] + m * c[3]) {
            return false;
        }
        if self.planos.tem(Planos::DIREITA) && fora(&|c| -c[0] + m * c[3]) {
            return false;
        }
        if self.planos.tem(Planos::BAIXO) && fora(&|c| c[1] + m * c[3]) {
            return false;
        }
        if self.planos.tem(Planos::CIMA) && fora(&|c| -c[1] + m * c[3]) {
            return false;
        }
        // A profundidade não tem deslocamento subpixel: só uma folga mínima contra o arredondamento.
        if self.planos.tem(Planos::PERTO) && fora(&|c| c[2] + 1e-6 * c[3].abs()) {
            return false;
        }
        if self.planos.tem(Planos::LONGE) && fora(&|c| c[3] - c[2] + 1e-6 * c[3].abs()) {
            return false;
        }
        true
    }
}

/// O nível de cada objeto para a câmera, pelo erro projetado em pixels (ver
/// [`crate::simplificacao::escolher_nivel`]). `altura_px` é a altura da imagem inteira.
pub fn escolher_niveis(
    layout: &LayoutDeMalhas,
    camera: &crate::CameraVista,
    altura_px: u32,
    tolerancia_px: f64,
) -> Vec<u8> {
    layout
        .objetos
        .iter()
        .map(|o| {
            if o.niveis.is_empty() {
                return 0;
            }
            crate::simplificacao::escolher_nivel_por_erros(
                &o.erros_mm,
                &o.caixa,
                camera,
                altura_px,
                tolerancia_px,
            ) as u8
        })
        .collect()
}

#[cfg(test)]
mod testes;
