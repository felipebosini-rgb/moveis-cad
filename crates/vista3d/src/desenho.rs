//! O que desenhar em cada passe: recorte pela pirâmide de visão (a caixa de cada objeto e, nas cópias,
//! a de cada cópia; testes em `desenho/testes.rs`) e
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
//! Um objeto com 2 a [`COPIAS_TESTADAS_POR_OBJETO`] cópias passa cada cópia pela visão, pela caixa
//! dela (ver [`LayoutDeMalhas::copias_visiveis`]); com uma cópia só, ou acima do limite, vale a caixa do
//! objeto e entram todas as cópias. Os buracos pequenos entre duas cópias visíveis também são desenhados
//! (até [`BURACO_MAXIMO_TRIANGULOS`] triângulos), para poupar chamadas de desenho.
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
use crate::cena::{
    CenaVista, GrupoInterno, IdMalhaBase, MalhaMundo, ObjetoVista, ReferenciaObjeto,
};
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

/// De onde vêm os triângulos de um grupo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseDoGrupo {
    /// Malha-base inteira, em [`CenaVista::malhas_base`] (cópias iguais no projeto).
    Malha(IdMalhaBase),
    /// Trecho da malha de um objeto (peça repetida dentro de um modelo importado), já no mundo.
    ///
    /// No Raio X as faces se somam na ordem de desenho, e as cópias saem depois dos blocos diretos:
    /// a cor de faces sobrepostas pode mudar um pouco. A ordem já era arbitrária (grupos `Malha`
    /// fazem o mesmo).
    Trecho {
        objeto: usize,
        triangulos: Range<u32>,
    },
}

/// Um trecho de triângulos de um objeto que vai no buffer direto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrechoDireto {
    pub objeto: usize,
    pub triangulos: Range<u32>,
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
    /// Da base (malha-base local, ou trecho já no mundo) para o mundo (mm).
    pub transformacao: Transformacao,
}

/// Um grupo de decorações que compartilham a mesma malha-base em [`CenaVista::malhas_base`] e
/// sobem uma única vez para a GPU com instanciamento.
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoInstanciadoNoLayout {
    /// De onde vêm os triângulos da base: a malha-base (`Malha`) ou um trecho de objeto (`Trecho`).
    pub base: BaseDoGrupo,
    /// Origem local subtraída dos vértices da malha-base para preservar precisão `f32`.
    pub ponto_base: V3,
    /// Blocos de triângulos da malha-base (intervalos locais à malha-base, respeitando o teto do
    /// buffer da GPU).
    pub blocos: Vec<Range<u32>>,
    /// Total de triângulos da malha-base (uma única cópia).
    pub triangulos_da_base: u32,
    /// Se a malha-base tem algum triângulo com aparência de vidro.
    pub com_vidro: bool,
    /// Todas as cópias ativas deste grupo, na ordem em que aparecem em [`CenaVista::objetos`]. Num
    /// grupo `Trecho`, as instâncias são a base e as cópias do mesmo objeto.
    pub instancias: Vec<InstanciaNoLayout>,
}

impl GrupoInstanciadoNoLayout {
    /// A malha de onde vêm os triângulos da base: a malha-base (`Malha`) ou a malha do objeto (`Trecho`).
    pub fn malha<'a>(&self, cena: &'a CenaVista) -> &'a MalhaMundo {
        match &self.base {
            BaseDoGrupo::Malha(id) => &cena.malhas_base[*id as usize],
            BaseDoGrupo::Trecho { objeto, .. } => &cena.objetos[*objeto].malha,
        }
    }

    /// Onde a base começa na malha (0 para `Malha`; o início do trecho para `Trecho`).
    pub fn inicio(&self) -> u32 {
        match &self.base {
            BaseDoGrupo::Malha(_) => 0,
            BaseDoGrupo::Trecho { triangulos, .. } => triangulos.start,
        }
    }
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
    /// Caixa no mundo que o recorte testa: a do objeto, crescida pelo afastamento do desenho nos seis
    /// lados (ver [`caixa_do_desenho`]). Sem afastamento, é a própria caixa do objeto.
    pub caixa: Caixa3,
    /// Os pedaços da malha completa direta, na ordem dos triângulos (um por bloco que o objeto
    /// ocupa), só dos trechos diretos do objeto.
    pub pedacos: Vec<Pedaco>,
    /// As cópias do objeto desenhadas por instanciamento GPU: `(indice_do_grupo, faixa)`, uma faixa de
    /// instâncias por grupo (a faixa são os índices das cópias dele dentro de [`GrupoInstanciadoNoLayout::instancias`]).
    pub instancias: Vec<(u32, Range<u32>)>,
    /// Os pedaços de cada nível (`[0]` = o nível 1, o mais fino) no buffer de níveis.
    pub niveis: Vec<Vec<Pedaco>>,
    /// Erro (mm) de cada nível, na mesma ordem.
    pub erros_mm: Vec<f64>,
}

/// Os intervalos de todos os objetos de uma cena, repartidos em blocos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutDeMalhas {
    pub objetos: Vec<ObjetoNoLayout>,
    /// Objetos fora de grupo `Malha`; só as arestas o usam.
    pub diretos: Vec<usize>,
    /// Os trechos diretos: na ordem dos objetos, os triângulos que NÃO estão em grupo `Malha` nem em
    /// grupo `Trecho`. Blocos e pedaços seguem esta ordem; `diretos` serve só às arestas.
    pub trechos: Vec<TrechoDireto>,
    /// Grupos de decorações repetidas (2 ou mais cópias ativas da mesma malha-base) desenhados por
    /// instanciamento GPU.
    pub instanciados: Vec<GrupoInstanciadoNoLayout>,
    /// Os triângulos de cada bloco da malha completa direta (intervalos **globais**, contíguos,
    /// cobrindo os [`trechos`](Self::trechos), não os [`diretos`](Self::diretos)). Bloco `k` = os
    /// vértices `3·início..3·fim`.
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
        // Mesma guarda do id: a aparência tem textura (`textura_cor`) ou veio (`veio`).
        let texturizada_de = |id: u32| {
            let id = id as usize;
            id > 0 && id <= cena.aparencias.len().min(CAPACIDADE) && {
                let a = &cena.aparencias[id - 1];
                a.textura_cor.is_some() || a.veio.is_some()
            }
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
        // Objetos que saem dos blocos diretos por estarem num grupo `Malha`, e as instâncias de cada
        // objeto (grupo, cópia), em qualquer tipo de grupo.
        let mut grupo_do_objeto = vec![false; cena.objetos.len()];
        let mut instancias_do_objeto: Vec<Vec<(u32, Range<u32>)>> =
            vec![Vec::new(); cena.objetos.len()];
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
                grupo_do_objeto[indice_objeto] = true;
                instancias_do_objeto[indice_objeto].push((idx_grupo, (k as u32)..(k as u32) + 1));
                instancias.push(InstanciaNoLayout {
                    indice_objeto,
                    id: o.id,
                    caixa: o.caixa,
                    transformacao,
                });
            }
            instanciados.push(GrupoInstanciadoNoLayout {
                base: BaseDoGrupo::Malha(base),
                ponto_base,
                blocos: blocos_base,
                triangulos_da_base: n_base,
                com_vidro: grupo_vidro,
                instancias,
            });
        }

        // Cópias iguais de trechos dentro de um objeto direto (ver `copias_que_valem`): a base sobe
        // uma vez e cada cópia é uma instância dela. Os grupos `Trecho` vêm depois dos `Malha`.
        let mut nos_grupos: Vec<Vec<Range<u32>>> = vec![Vec::new(); cena.objetos.len()];
        for (i, o) in cena.objetos.iter().enumerate() {
            if grupo_do_objeto[i] {
                continue;
            }
            for g in copias_que_valem(o, &vidro_de, &texturizada_de) {
                let malha = &o.malha;
                let n_base = g.base.len() as u32;
                let caixa_base = Caixa3::de_pontos(
                    g.base
                        .clone()
                        .flat_map(|t| malha.vertices_do_triangulo(t as usize)),
                );
                let ponto_base = if caixa_base.e_vazia() {
                    [0.0; 3]
                } else {
                    caixa_base.min
                };
                let idx_grupo = instanciados.len() as u32;
                let base_e_copias = std::iter::once((g.base.clone(), Transformacao::default()))
                    .chain(g.copias.iter().cloned());
                let mut instancias = Vec::with_capacity(1 + g.copias.len());
                for (trecho, transformacao) in base_e_copias {
                    let caixa = Caixa3::de_pontos(
                        trecho
                            .clone()
                            .flat_map(|t| malha.vertices_do_triangulo(t as usize)),
                    );
                    instancias.push(InstanciaNoLayout {
                        indice_objeto: i,
                        id: o.id,
                        caixa,
                        transformacao,
                    });
                }
                instancias_do_objeto[i].push((idx_grupo, 0..instancias.len() as u32));
                nos_grupos[i].push(g.base.clone());
                nos_grupos[i].extend(g.copias.iter().map(|(t, _)| t.clone()));
                instanciados.push(GrupoInstanciadoNoLayout {
                    base: BaseDoGrupo::Trecho {
                        objeto: i,
                        triangulos: g.base.clone(),
                    },
                    ponto_base,
                    blocos: planejar([n_base], triangulos_por_bloco),
                    triangulos_da_base: n_base,
                    com_vidro: false,
                    instancias,
                });
            }
        }

        let diretos: Vec<usize> = (0..cena.objetos.len())
            .filter(|&i| !grupo_do_objeto[i])
            .collect();

        // Os trechos diretos: na ordem dos objetos, o que não está em grupo `Malha` nem em grupo
        // `Trecho`. Objeto sem grupo interno tem um trecho com a malha toda.
        let mut trechos = Vec::new();
        for (i, o) in cena.objetos.iter().enumerate() {
            if grupo_do_objeto[i] {
                continue;
            }
            let n = o.malha.triangulos.len() as u32;
            let mut ocupados = nos_grupos[i].clone();
            ocupados.sort_by_key(|r| r.start);
            let mut inicio = 0u32;
            for r in ocupados {
                if r.start > inicio {
                    trechos.push(TrechoDireto {
                        objeto: i,
                        triangulos: inicio..r.start,
                    });
                }
                inicio = inicio.max(r.end);
            }
            if inicio < n {
                trechos.push(TrechoDireto {
                    objeto: i,
                    triangulos: inicio..n,
                });
            }
        }

        // Os blocos da malha completa direta e dos níveis, cada um na sua sequência.
        let blocos = planejar(
            trechos.iter().map(|t| t.triangulos.len() as u32),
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
            trechos,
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
        // `kt` percorre os trechos diretos, que estão na ordem dos objetos.
        let mut kt = 0usize;
        for (i, o) in cena.objetos.iter().enumerate() {
            let mut pedacos = Vec::new();
            while kt < l.trechos.len() && l.trechos[kt].objeto == i {
                let faixa = l.trechos[kt].triangulos.clone();
                for t in faixa {
                    let vidro = vidro_de(o.malha.aparencia_do_triangulo(t as usize));
                    l.com_vidro |= vidro;
                    acrescentar(&mut pedacos, &l.blocos, &mut cont, t_global, Some(vidro));
                    t_global += 1;
                }
                kt += 1;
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
                caixa: caixa_do_desenho(o),
                pedacos,
                instancias: std::mem::take(&mut instancias_do_objeto[i]),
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
    /// `escolhas` (`0` = completo; `k` = nível `k`; faltando ou fora da faixa = completo). Um objeto
    /// desenha os seus trechos diretos e as suas cópias por instanciamento; com 2 a
    /// [`COPIAS_TESTADAS_POR_OBJETO`] cópias, `visivel` decide cada cópia (ver `copias_visiveis`).
    pub fn listar(&self, escolhas: &[u8], visivel: &dyn Fn(&Caixa3) -> bool) -> PlanoDeDesenho {
        let mut p = PlanoDeDesenho::default();
        // Faixas de instâncias com a posição (ordem do objeto) da primeira cópia, para manter a
        // ordem de desenho dos vidros. As cópias opacas de um mesmo grupo se juntam mesmo com
        // outros grupos no meio (M10): a ordem entre opacos não muda a imagem.
        let mut faixas_inst: Vec<(usize, FaixaInstanciada)> = Vec::new();
        let mut opacas: BTreeMap<u32, (usize, Vec<Range<u32>>)> = BTreeMap::new();
        for (i, o) in self.objetos.iter().enumerate() {
            if o.pedacos.is_empty() && o.instancias.is_empty() && o.niveis.is_empty() {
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
            // Com mais de uma cópia (e no máximo `COPIAS_TESTADAS_POR_OBJETO`), a visão testa cada uma;
            // com uma só, a caixa do objeto já é a dela.
            let total: usize = o.instancias.iter().map(|(_, faixa)| faixa.len()).sum();
            let testar = (2..=COPIAS_TESTADAS_POR_OBJETO).contains(&total);
            for (grupo, faixa) in &o.instancias {
                let grupo = *grupo;
                let g = &self.instanciados[grupo as usize];
                for trecho in self.copias_visiveis(grupo, faixa, testar, visivel) {
                    if g.com_vidro {
                        let blocos = g.blocos.len() as u32;
                        match faixas_inst.last_mut() {
                            Some((_, f))
                                if f.grupo == grupo && f.instancias.end == trecho.start =>
                            {
                                f.instancias.end = trecho.end;
                            }
                            _ => faixas_inst.push((
                                i,
                                FaixaInstanciada {
                                    grupo,
                                    instancias: trecho.clone(),
                                    blocos,
                                },
                            )),
                        }
                    } else {
                        opacas
                            .entry(grupo)
                            .or_insert_with(|| (i, Vec::new()))
                            .1
                            .push(trecho.clone());
                    }
                    p.vertices += 3 * g.triangulos_da_base * (trecho.end - trecho.start);
                }
            }
            for q in &o.pedacos {
                juntar(&mut p.completo, q.bloco, q.vertices.clone());
                juntar(&mut p.opacos, q.bloco, q.opacos.clone());
                juntar(&mut p.vidro, q.bloco, q.vidro.clone());
                p.vertices += q.vertices.end - q.vertices.start;
            }
        }
        for (grupo, (primeira, faixas)) in opacas {
            let blocos = self.instanciados[grupo as usize].blocos.len() as u32;
            for r in intervalos_contiguos(faixas) {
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

    /// As partes da faixa `faixa` (índices em [`GrupoInstanciadoNoLayout::instancias`] do grupo) que a
    /// visão deixa passar. Duas partes visíveis viram uma só quando as cópias invisíveis entre elas
    /// somam no máximo [`BURACO_MAXIMO_TRIANGULOS`] triângulos (desenhar esses buracos custa menos que
    /// outra chamada de desenho; a imagem é a mesma). Nas pontas da faixa não se junta nada. Com
    /// `testar` falso, a faixa inteira, sem olhar cópia.
    fn copias_visiveis(
        &self,
        grupo: u32,
        faixa: &Range<u32>,
        testar: bool,
        visivel: &dyn Fn(&Caixa3) -> bool,
    ) -> Vec<Range<u32>> {
        if !testar {
            return vec![faixa.clone()];
        }
        let g = &self.instanciados[grupo as usize];
        let triangulos_por_copia = u64::from(g.triangulos_da_base);
        let mut partes: Vec<Range<u32>> = Vec::new();
        for k in faixa.clone() {
            if !visivel(&g.instancias[k as usize].caixa) {
                continue;
            }
            match partes.last_mut() {
                // `r.end` é a última cópia visível + 1: entre ela e `k` estão as invisíveis do buraco.
                Some(r)
                    if (k - r.end) as u64 * triangulos_por_copia <= BURACO_MAXIMO_TRIANGULOS =>
                {
                    r.end = k + 1
                }
                _ => partes.push(k..k + 1),
            }
        }
        partes
    }

    /// A lista de tudo, no nível completo, sem recorte.
    pub fn tudo(&self) -> PlanoDeDesenho {
        self.listar(&[], &|_| true)
    }
}

/// Abaixo deste número de triângulos poupados, um grupo interno não vale: ele custa um buffer e uma
/// chamada de desenho a mais (ver [`copias_que_valem`]).
const POUPANCA_MINIMA_TRIANGULOS: u64 = 2000;

/// Até este número de cópias de um objeto (contando a base), a visão testa cada uma. Acima dele o
/// objeto desenha todas, para o teste não custar mais que o desenho.
const COPIAS_TESTADAS_POR_OBJETO: usize = 10_000;

/// Até este número de triângulos de cópias invisíveis entre duas partes visíveis de um grupo, as duas
/// partes viram uma faixa só (ver [`LayoutDeMalhas::copias_visiveis`]).
const BURACO_MAXIMO_TRIANGULOS: u64 = 500;

/// A caixa que o recorte testa: a do objeto, crescida `|afastamento_do_desenho_mm|` nos seis lados, porque
/// os vértices saem afastados da malha (ver [`crate::montagem::posicao_do_canto_no_desenho`]). Sem afastamento, a própria
/// caixa; caixa vazia continua vazia (os infinitos não mudam com a conta).
fn caixa_do_desenho(o: &ObjetoVista) -> Caixa3 {
    let a = o.afastamento_do_desenho_mm.abs();
    if a == 0.0 {
        return o.caixa;
    }
    Caixa3 {
        min: o.caixa.min.map(|v| v - a),
        max: o.caixa.max.map(|v| v + a),
    }
}

/// Folga, em mm, entre cada canto de uma cópia e o canto correspondente da base transformada.
const TOLERANCIA_DA_COPIA_MM: f64 = 0.01;

/// Os grupos internos de um objeto direto que valem a pena. Só entram as cópias que conferem com a
/// base (ver [`copia_confere`]) e que não sobrepõem trechos já aceitos; um grupo só vale se poupa
/// [`POUPANCA_MINIMA_TRIANGULOS`] triângulos. Objeto com afastamento do desenho não tem grupo, e grupo
/// cuja base tem triângulo de vidro fica de fora (a ordem do vidro importa). Grupo cuja base tem
/// triângulo texturizado sem UV próprio também fica de fora: sem UV, a textura sairia da posição no
/// mundo e a cópia mostraria outro trecho dela.
fn copias_que_valem(
    o: &ObjetoVista,
    vidro_de: &dyn Fn(u32) -> bool,
    texturizada_de: &dyn Fn(u32) -> bool,
) -> Vec<GrupoInterno> {
    let mut grupos = Vec::new();
    if o.afastamento_do_desenho_mm != 0.0 {
        return grupos;
    }
    let malha = &o.malha;
    let n = malha.triangulos.len() as u32;
    // Trechos já aceitos, por início (início -> fim): disjuntos e não vazios.
    let mut ocupados: BTreeMap<u32, u32> = BTreeMap::new();
    for g in &o.grupos_internos {
        if !trecho_cabe(&g.base, n) || g.base.is_empty() || sobrepoe(&ocupados, &g.base) {
            continue;
        }
        if g.base.clone().any(|t| {
            let aparencia = malha.aparencia_do_triangulo(t as usize);
            vidro_de(aparencia)
                || (malha.uvs.get(t as usize).is_none() && texturizada_de(aparencia))
        }) {
            continue;
        }
        let mut aceitos: BTreeMap<u32, u32> = BTreeMap::new();
        aceitos.insert(g.base.start, g.base.end);
        let mut copias = Vec::new();
        for (trecho, transformacao) in &g.copias {
            if !trecho_cabe(trecho, n)
                || sobrepoe(&ocupados, trecho)
                || sobrepoe(&aceitos, trecho)
                || !copia_confere(malha, &g.base, trecho, transformacao)
            {
                continue;
            }
            aceitos.insert(trecho.start, trecho.end);
            copias.push((trecho.clone(), *transformacao));
        }
        let poupanca = u64::from(g.base.len() as u32) * copias.len() as u64;
        if poupanca < POUPANCA_MINIMA_TRIANGULOS {
            continue;
        }
        // Só o que vale entra em `ocupados`: as cópias de um grupo que não vale não ficam marcadas.
        for (inicio, fim) in aceitos {
            ocupados.insert(inicio, fim);
        }
        grupos.push(GrupoInterno {
            base: g.base.clone(),
            copias,
        });
    }
    grupos
}

/// A cópia confere com a base: mesmo número de triângulos e, triângulo a triângulo, mesma cor,
/// aparência e UV (dois sem UV também conferem), e cada canto da cópia a no máximo
/// [`TOLERANCIA_DA_COPIA_MM`] do canto correspondente da base transformado por `t`, na mesma ordem.
fn copia_confere(
    malha: &MalhaMundo,
    base: &Range<u32>,
    copia: &Range<u32>,
    t: &Transformacao,
) -> bool {
    if base.len() != copia.len() {
        return false;
    }
    let limite = TOLERANCIA_DA_COPIA_MM * TOLERANCIA_DA_COPIA_MM;
    base.clone().zip(copia.clone()).all(|(a, b)| {
        let (a, b) = (a as usize, b as usize);
        if malha.cores.get(a) != malha.cores.get(b)
            || malha.aparencia_do_triangulo(a) != malha.aparencia_do_triangulo(b)
            || malha.uvs.get(a) != malha.uvs.get(b)
        {
            return false;
        }
        let va = malha.vertices_do_triangulo(a);
        let vb = malha.vertices_do_triangulo(b);
        va.iter().zip(vb.iter()).all(|(p, q)| {
            let esperado = t.aplicar(*p);
            (0..3).map(|k| (esperado[k] - q[k]).powi(2)).sum::<f64>() <= limite
        })
    })
}

/// O intervalo cabe na malha (início antes do fim e fim dentro dos `n` triângulos).
fn trecho_cabe(r: &Range<u32>, n: u32) -> bool {
    r.start <= r.end && r.end <= n
}

/// Algum trecho de `a` (início -> fim, disjuntos e não vazios) se sobrepõe a `r`. Basta olhar o
/// vizinho da esquerda, o último início antes do fim de `r`: se ele termina antes do início de `r`,
/// os trechos mais à esquerda também terminam (são disjuntos e ordenados).
fn sobrepoe(a: &BTreeMap<u32, u32>, r: &Range<u32>) -> bool {
    a.range(..r.end)
        .next_back()
        .is_some_and(|(_, &fim)| fim > r.start)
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

/// Os intervalos seguidos de uma lista de intervalos (`[0..1, 1..3, 5..6]` dá `0..3` e `5..6`).
fn intervalos_contiguos(mut faixas: Vec<Range<u32>>) -> Vec<Range<u32>> {
    faixas.sort_unstable_by_key(|r| r.start);
    let mut saida: Vec<Range<u32>> = Vec::new();
    for f in faixas {
        match saida.last_mut() {
            Some(r) if r.end == f.start => r.end = f.end,
            _ => saida.push(f),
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
        // Folga de 5e-6: as linhas são puxadas 4e-6 em profundidade no shader, então a folga de 1e-6 deixava
        // de fora uma linha que ainda aparece.
        if self.planos.tem(Planos::LONGE) && fora(&|c| c[3] - c[2] + 5e-6 * c[3].abs()) {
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
