//! Leitura de `geometry/mesh`: fontes (`float_array` + `accessor`), `vertices` e
//! primitivas (`triangles`, `polylist`, `polygons`, `tristrips`, `trifans`).
//!
//! Todas as primitivas viram triângulos. Polígonos de mais de três lados passam por
//! [`crate::triangular::triangular`]; os que não podem ser triangulados são pulados e
//! contados num aviso, assim como os polígonos (e tiras e leques) com menos de três
//! vértices, que são pulados. `lines` e `linestrips` são ignoradas. Índice de vértice
//! fora do intervalo continua sendo erro.
//!
//! # Decisões
//!
//! - O `count` das primitivas não é conferido: valem os dados do `p` (e do `vcount`).
//! - O `count` do `float_array` tem de bater com a quantidade de números.
//! - Só as fontes realmente usadas (posições e coordenadas de textura) são lidas, e cada
//!   `float_array` é convertido uma vez só (com o `count` conferido nessa vez), por mais
//!   fontes que o usem.
//! - Os números de um elemento do `accessor` vêm da posição dos `param` com nome (`X`,
//!   `Y`, `Z` e `S`, `T` ou `U`, `V`) dentro do `stride`; um `param` sem nome é um valor
//!   a pular. Sem `param` com esses nomes, valem os primeiros números do elemento.
//! - Todos os `TEXCOORD` (de menor `set` para o maior, no `input` da primitiva ou no
//!   `vertices`) são lidos e guardados no triângulo: qual vale é decidido na instância
//!   (`bind_vertex_input`), em `cena`. Os símbolos de material são indexados por
//!   `HashMap` (muitos símbolos não custam tempo quadrático).
//! - Sem recursão: tudo é laço sobre os dados; a memória é proporcional ao texto.

use super::avisos::{Avisos, plural};
use super::erro::ErroCollada;
use super::xml::{self, atributo_usize, filho, filhos, id_local, indices, nome_local, numeros};
use crate::Acompanhamento;
use crate::cena::ErroCena;
use crate::triangular::triangular;
use roxmltree::Node;
use std::collections::HashMap;

/// Maior `offset` aceito em um `input` (o passo do `p` é o maior offset mais um).
const OFFSET_MAX: usize = 1024;

/// Teto do trabalho de triangulação de polígonos (soma dos quadrados do número de
/// lados), para que um arquivo malicioso não gaste tempo demais.
const TRABALHO_POLIGONOS_MAX: u64 = 200_000_000;

/// Os tipos de geometria que não são malhas de triângulos.
const GEOMETRIAS_NAO_LIDAS: [&str; 3] = ["convex_mesh", "spline", "brep"];

/// Coordenadas de textura dos três vértices de um triângulo.
pub(super) type UvsDoTriangulo = [[f64; 2]; 3];

/// Um triângulo lido, ainda com o material como índice do símbolo da geometria.
pub(super) struct TrianguloLido {
    pub posicoes: [[f64; 3]; 3],
    /// Coordenadas de textura do `TEXCOORD` de menor `set` (o `conjunto`).
    pub uvs: Option<[[f64; 2]; 3]>,
    pub conjunto: u32,
    /// As dos demais `TEXCOORD` da primitiva, com o `set` de cada um (quase sempre
    /// ausente: só há mais de um conjunto em arquivos com várias texturas por vértice).
    pub outros_uvs: Option<Box<[(u32, UvsDoTriangulo)]>>,
    pub simbolo: Option<usize>,
}

impl TrianguloLido {
    /// As coordenadas de textura do `TEXCOORD` de `set` dado, se o triângulo as tem.
    pub(super) fn uvs_do_conjunto(&self, conjunto: u32) -> Option<[[f64; 2]; 3]> {
        if self.uvs.is_some() && self.conjunto == conjunto {
            return self.uvs;
        }
        self.outros_uvs
            .iter()
            .flat_map(|o| o.iter())
            .find(|(c, _)| *c == conjunto)
            .map(|(_, uv)| *uv)
    }

    /// Tem mais de um `TEXCOORD`.
    pub(super) fn tem_varios_conjuntos(&self) -> bool {
        self.outros_uvs.is_some()
    }
}

/// O resultado da leitura de uma `geometry`.
pub(super) struct GeometriaLida {
    pub nome: Option<String>,
    /// Símbolos de material das primitivas, na ordem da primeira aparição.
    pub simbolos: Vec<String>,
    pub triangulos: Vec<TrianguloLido>,
}

/// O que foi pulado na leitura de uma geometria (para os avisos).
#[derive(Default)]
struct Pulados {
    /// Polígonos degenerados ou que se cruzam.
    invalidas: usize,
    /// Polígonos, tiras e leques com menos de três vértices.
    curtas: usize,
}

/// Contadores dos limites que valem para todas as geometrias do arquivo.
pub(super) struct Orcamento<'a> {
    max_triangulos: usize,
    /// Triângulos lidos de geometrias.
    pub lidos_geometrias: usize,
    /// Triângulos já copiados para malhas.
    pub lidos_malhas: usize,
    trabalho_poligonos: u64,
    acomp: &'a Acompanhamento,
}

impl<'a> Orcamento<'a> {
    pub(super) fn novo(max_triangulos: usize, acomp: &'a Acompanhamento) -> Self {
        Self {
            max_triangulos,
            lidos_geometrias: 0,
            lidos_malhas: 0,
            trabalho_poligonos: 0,
            acomp,
        }
    }

    fn triangulo(&mut self) -> Result<(), ErroCollada> {
        if self.lidos_geometrias & 4095 == 0 && self.acomp.cancelado() {
            return Err(ErroCollada::Cena(ErroCena::Cancelado));
        }
        self.lidos_geometrias += 1;
        if self.lidos_geometrias > self.max_triangulos {
            return Err(ErroCollada::limite(
                "o número de triângulos lidos",
                self.lidos_geometrias as u64,
                self.max_triangulos as u64,
            ));
        }
        Ok(())
    }

    /// Cobra `quantos` triângulos de uma nova malha.
    pub(super) fn malha(&mut self, quantos: usize) -> Result<(), ErroCollada> {
        self.lidos_malhas = self.lidos_malhas.saturating_add(quantos);
        if self.lidos_malhas > self.max_triangulos {
            return Err(ErroCollada::limite(
                "o número de triângulos lidos",
                self.lidos_malhas as u64,
                self.max_triangulos as u64,
            ));
        }
        Ok(())
    }

    fn poligono(&mut self, lados: usize) -> Result<(), ErroCollada> {
        let lados = lados as u64;
        self.trabalho_poligonos = self.trabalho_poligonos.saturating_add(lados * lados);
        if self.trabalho_poligonos > TRABALHO_POLIGONOS_MAX {
            return Err(ErroCollada::limite(
                "o trabalho de triangulação dos polígonos",
                self.trabalho_poligonos,
                TRABALHO_POLIGONOS_MAX,
            ));
        }
        Ok(())
    }
}

/// Lê a geometria. `None` se ela é de um tipo que não é lido (com aviso).
pub(super) fn ler_geometria(
    geometria: Node<'_, '_>,
    orcamento: &mut Orcamento<'_>,
    avisos: &mut Avisos,
) -> Result<Option<GeometriaLida>, ErroCollada> {
    if orcamento.acomp.cancelado() {
        return Err(ErroCollada::Cena(ErroCena::Cancelado));
    }
    let onde = xml::descrever(geometria);
    if let Some(malha) = filho(geometria, "mesh") {
        return ler_mesh(geometria, malha, orcamento, avisos).map(Some);
    }
    for tipo in GEOMETRIAS_NAO_LIDAS {
        if filho(geometria, tipo).is_some() {
            avisos.geometria_ignorada(tipo);
            return Ok(None);
        }
    }
    Err(ErroCollada::dado(onde, "a geometria não tem malha (mesh)"))
}

/// Uma fonte de dados já extraída: `dados` tem `componentes` números por elemento.
struct Fonte {
    componentes: usize,
    dados: Vec<f64>,
}

impl Fonte {
    fn elemento(&self, indice: usize) -> Option<&[f64]> {
        let inicio = indice.checked_mul(self.componentes)?;
        self.dados
            .get(inicio..inicio.checked_add(self.componentes)?)
    }

    fn quantos(&self) -> usize {
        self.dados.len() / self.componentes
    }
}

/// De onde vem o índice da coordenada de textura de um vértice.
#[derive(Clone, Copy)]
enum OrigemUv {
    /// Do `p`, na posição do offset dado.
    Offset(usize),
    /// É o mesmo índice do vértice (o `TEXCOORD` está dentro de `vertices`).
    Vertice,
}

/// Um `input` lido.
struct Entrada<'a> {
    semantica: &'a str,
    fonte: &'a str,
    offset: usize,
    conjunto: u32,
}

/// O que se sabe do `mesh` enquanto as primitivas são lidas.
struct Malha<'a, 'i> {
    onde: String,
    fontes_xml: HashMap<&'a str, Node<'a, 'i>>,
    arranjos: HashMap<&'a str, Node<'a, 'i>>,
    vertices: HashMap<&'a str, Node<'a, 'i>>,
    fontes: Vec<Fonte>,
    cache: HashMap<(&'a str, usize), usize>,
    /// `float_array` já convertidos, por id (o `count` já foi conferido).
    valores: HashMap<&'a str, Vec<f64>>,
    /// Índice dos símbolos de material de `GeometriaLida::simbolos`.
    indice_simbolos: HashMap<String, usize>,
}

fn ler_mesh<'a, 'i: 'a>(
    geometria: Node<'a, 'i>,
    mesh: Node<'a, 'i>,
    orcamento: &mut Orcamento<'_>,
    avisos: &mut Avisos,
) -> Result<GeometriaLida, ErroCollada> {
    let mut malha = Malha {
        onde: xml::descrever(geometria),
        fontes_xml: HashMap::new(),
        arranjos: HashMap::new(),
        vertices: HashMap::new(),
        fontes: Vec::new(),
        cache: HashMap::new(),
        valores: HashMap::new(),
        indice_simbolos: HashMap::new(),
    };
    for fonte in filhos(mesh, "source") {
        if let Some(id) = fonte.attribute("id") {
            malha.fontes_xml.entry(id).or_insert(fonte);
        }
        for arranjo in filhos(fonte, "float_array") {
            if let Some(id) = arranjo.attribute("id") {
                malha.arranjos.entry(id).or_insert(arranjo);
            }
        }
    }
    for v in filhos(mesh, "vertices") {
        if let Some(id) = v.attribute("id") {
            malha.vertices.entry(id).or_insert(v);
        }
    }

    let mut lida = GeometriaLida {
        nome: geometria
            .attribute("name")
            .or_else(|| geometria.attribute("id"))
            .map(str::to_string),
        simbolos: Vec::new(),
        triangulos: Vec::new(),
    };
    let mut pulados = Pulados::default();
    for primitiva in mesh.children().filter(|n| n.is_element()) {
        let tipo = nome_local(primitiva);
        if !matches!(
            tipo,
            "triangles" | "polylist" | "polygons" | "tristrips" | "trifans"
        ) {
            continue;
        }
        ler_primitiva(
            &mut malha,
            primitiva,
            tipo,
            &mut lida,
            orcamento,
            &mut pulados,
        )?;
    }
    let Pulados { invalidas, curtas } = pulados;
    if curtas > 0 {
        avisos.adicionar(format!(
            "{curtas} {} com menos de 3 vértices {} ignorado{} na geometria \"{}\".",
            plural(curtas, "polígono", "polígonos"),
            plural(curtas, "foi", "foram"),
            if curtas == 1 { "" } else { "s" },
            lida.nome.as_deref().unwrap_or("sem nome"),
        ));
    }
    if invalidas > 0 {
        avisos.adicionar(format!(
            "{invalidas} {} {} ignorada{} na geometria \"{}\" (polígonos degenerados ou que \
             se cruzam).",
            plural(invalidas, "face inválida", "faces inválidas"),
            plural(invalidas, "foi", "foram"),
            if invalidas == 1 { "" } else { "s" },
            lida.nome.as_deref().unwrap_or("sem nome"),
        ));
    }
    Ok(lida)
}

impl<'a, 'i: 'a> Malha<'a, 'i> {
    /// Extrai (com cache) `componentes` números por elemento da fonte `id`.
    fn fonte(&mut self, id: &'a str, componentes: usize) -> Result<usize, ErroCollada> {
        if let Some(&i) = self.cache.get(&(id, componentes)) {
            return Ok(i);
        }
        let onde = format!("{}, fonte \"{id}\"", self.onde);
        let no = self.fontes_xml.get(id).copied().ok_or_else(|| {
            ErroCollada::ReferenciaNaoEncontrada {
                onde: self.onde.clone(),
                referencia: format!("#{id}"),
            }
        })?;
        let acessor = xml::caminho(no, &["technique_common", "accessor"])
            .ok_or_else(|| ErroCollada::dado(&onde, "falta technique_common/accessor"))?;
        let referencia = acessor
            .attribute("source")
            .ok_or_else(|| ErroCollada::dado(&onde, "o acessor não tem source"))?;
        let id_arranjo = id_local(referencia, &onde)?;
        let arranjo = self.arranjos.get(id_arranjo).copied().ok_or_else(|| {
            ErroCollada::ReferenciaNaoEncontrada {
                onde: onde.clone(),
                referencia: referencia.to_string(),
            }
        })?;
        if acessor.attribute("count").is_none() {
            return Err(ErroCollada::dado(&onde, "o acessor não tem count"));
        }
        let quantos = atributo_usize(acessor, "count", 0, &onde)?;
        let passo = atributo_usize(acessor, "stride", 1, &onde)?;
        let deslocamento = atributo_usize(acessor, "offset", 0, &onde)?;
        if passo < componentes {
            return Err(ErroCollada::dado(
                &onde,
                format!("o stride {passo} é menor que os {componentes} números necessários"),
            ));
        }
        let declarado = arranjo
            .attribute("count")
            .ok_or_else(|| ErroCollada::dado(&onde, "o float_array não tem count"))?;
        let declarado = declarado.trim().parse::<usize>().map_err(|_| {
            ErroCollada::dado(&onde, "o count do float_array não é um inteiro sem sinal")
        })?;
        if !self.valores.contains_key(id_arranjo) {
            let lidos = numeros(&xml::texto(arranjo), &onde)?;
            if lidos.len() != declarado {
                return Err(ErroCollada::dado(
                    &onde,
                    format!(
                        "o float_array declara {declarado} números, mas tem {}",
                        lidos.len()
                    ),
                ));
            }
            self.valores.insert(id_arranjo, lidos);
        }
        let valores = &self.valores[id_arranjo];
        let posicoes_param = posicoes_dos_param(acessor, componentes, passo);
        let maior_posicao = posicoes_param.iter().copied().max().unwrap_or(0);
        let mut dados = Vec::new();
        if quantos > 0 {
            (quantos - 1)
                .checked_mul(passo)
                .and_then(|v| v.checked_add(deslocamento))
                .and_then(|v| v.checked_add(maior_posicao))
                .and_then(|v| v.checked_add(1))
                .filter(|&fim| fim <= valores.len())
                .ok_or_else(|| ErroCollada::dado(&onde, "o acessor passa do fim do float_array"))?;
            dados.reserve(quantos * componentes);
            for k in 0..quantos {
                let inicio = deslocamento + k * passo;
                dados.extend(posicoes_param.iter().map(|&o| valores[inicio + o]));
            }
        }
        self.fontes.push(Fonte { componentes, dados });
        let indice = self.fontes.len() - 1;
        self.cache.insert((id, componentes), indice);
        Ok(indice)
    }
}

/// Em que posição do elemento (dentro do `stride`) está cada um dos `componentes`
/// números: pela posição dos `param` com nome (`X Y Z`; `S T` ou `U V`). Um `param` sem
/// nome ocupa uma posição e não é lido. Se os `param` não têm esses nomes (ou passam do
/// `stride`), valem as primeiras posições.
fn posicoes_dos_param(acessor: Node<'_, '_>, componentes: usize, passo: usize) -> Vec<usize> {
    let nomes: Vec<Option<&str>> = filhos(acessor, "param")
        .map(|p| p.attribute("name"))
        .collect();
    let alternativas: &[&[&str]] = match componentes {
        3 => &[&["X", "Y", "Z"]],
        2 => &[&["S", "T"], &["U", "V"]],
        _ => &[],
    };
    for alternativa in alternativas {
        let posicoes: Option<Vec<usize>> = alternativa
            .iter()
            .map(|n| nomes.iter().position(|x| *x == Some(*n)))
            .collect();
        if let Some(posicoes) = posicoes.filter(|p| p.iter().all(|&o| o < passo)) {
            return posicoes;
        }
    }
    (0..componentes).collect()
}

/// Lê os `input` de uma primitiva.
fn ler_entradas<'a>(primitiva: Node<'a, '_>, onde: &str) -> Result<Vec<Entrada<'a>>, ErroCollada> {
    let mut entradas = Vec::new();
    for no in filhos(primitiva, "input") {
        let semantica = no
            .attribute("semantic")
            .ok_or_else(|| ErroCollada::dado(onde, "um input não tem semantic"))?;
        let fonte = no
            .attribute("source")
            .ok_or_else(|| ErroCollada::dado(onde, "um input não tem source"))?;
        let offset = atributo_usize(no, "offset", 0, onde)?;
        let conjunto = atributo_usize(no, "set", 0, onde)?;
        entradas.push(Entrada {
            semantica,
            fonte,
            offset,
            conjunto: u32::try_from(conjunto).unwrap_or(u32::MAX),
        });
    }
    Ok(entradas)
}

/// Um vértice de um triângulo.
struct Vertice {
    posicao: [f64; 3],
    /// Coordenada de textura do conjunto principal (o de menor `set`).
    uv: Option<[f64; 2]>,
    /// As dos demais conjuntos, com o `set` (vazio na maioria dos casos).
    outros: Vec<(u32, [f64; 2])>,
}

/// Tudo de que uma primitiva precisa para transformar índices em vértices.
struct Leitor<'f> {
    onde: String,
    posicoes: &'f Fonte,
    /// Os `TEXCOORD` da primitiva, do menor `set` para o maior.
    uvs: Vec<(u32, &'f Fonte, OrigemUv)>,
    /// O `set` do primeiro dos `uvs`.
    conjunto_principal: u32,
    passo: usize,
    deslocamento_vertice: usize,
    simbolo: Option<usize>,
}

impl Leitor<'_> {
    fn fora(&self, indice: u64, total: usize) -> ErroCollada {
        ErroCollada::IndiceForaDoIntervalo {
            onde: self.onde.clone(),
            indice,
            total,
        }
    }

    fn indice_do_p(&self, p: &[u32], k: usize, deslocamento: usize) -> Result<usize, ErroCollada> {
        k.checked_mul(self.passo)
            .and_then(|b| b.checked_add(deslocamento))
            .and_then(|i| p.get(i))
            .map(|&v| v as usize)
            .ok_or_else(|| ErroCollada::dado(&self.onde, "o p termina no meio de um vértice"))
    }

    /// O vértice de número `k` do `p`.
    fn vertice(&self, p: &[u32], k: usize) -> Result<Vertice, ErroCollada> {
        let iv = self.indice_do_p(p, k, self.deslocamento_vertice)?;
        let pos = self
            .posicoes
            .elemento(iv)
            .ok_or_else(|| self.fora(iv as u64, self.posicoes.quantos()))?;
        let mut uv = None;
        let mut outros = Vec::new();
        for (i, (conjunto, fonte, origem)) in self.uvs.iter().enumerate() {
            let iu = match origem {
                OrigemUv::Offset(o) => self.indice_do_p(p, k, *o)?,
                OrigemUv::Vertice => iv,
            };
            let valor = fonte
                .elemento(iu)
                .ok_or_else(|| self.fora(iu as u64, fonte.quantos()))?;
            let valor = [valor[0], valor[1]];
            if i == 0 {
                uv = Some(valor);
            } else {
                outros.push((*conjunto, valor));
            }
        }
        Ok(Vertice {
            posicao: [pos[0], pos[1], pos[2]],
            uv,
            outros,
        })
    }

    fn empurrar(
        &self,
        a: &Vertice,
        b: &Vertice,
        c: &Vertice,
        saida: &mut Vec<TrianguloLido>,
        orcamento: &mut Orcamento<'_>,
    ) -> Result<(), ErroCollada> {
        orcamento.triangulo()?;
        let uvs = match (a.uv, b.uv, c.uv) {
            (Some(a), Some(b), Some(c)) => Some([a, b, c]),
            _ => None,
        };
        let outros_uvs = if a.outros.is_empty() {
            None
        } else {
            let conjuntos = a.outros.iter().zip(&b.outros).zip(&c.outros);
            Some(
                conjuntos
                    .map(|((a, b), c)| (a.0, [a.1, b.1, c.1]))
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            )
        };
        saida.push(TrianguloLido {
            posicoes: [a.posicao, b.posicao, c.posicao],
            uvs,
            conjunto: self.conjunto_principal,
            outros_uvs,
            simbolo: self.simbolo,
        });
        Ok(())
    }

    fn triangulo(
        &self,
        p: &[u32],
        k: [usize; 3],
        saida: &mut Vec<TrianguloLido>,
        orcamento: &mut Orcamento<'_>,
    ) -> Result<(), ErroCollada> {
        let a = self.vertice(p, k[0])?;
        let b = self.vertice(p, k[1])?;
        let c = self.vertice(p, k[2])?;
        self.empurrar(&a, &b, &c, saida, orcamento)
    }

    /// Um polígono com os vértices `inicio .. inicio + lados` do `p`.
    fn poligono(
        &self,
        p: &[u32],
        inicio: usize,
        lados: usize,
        saida: &mut Vec<TrianguloLido>,
        orcamento: &mut Orcamento<'_>,
        pulados: &mut Pulados,
    ) -> Result<(), ErroCollada> {
        if lados < 3 {
            pulados.curtas += 1;
            return Ok(());
        }
        if lados == 3 {
            return self.triangulo(p, [inicio, inicio + 1, inicio + 2], saida, orcamento);
        }
        orcamento.poligono(lados)?;
        let vertices: Vec<Vertice> = (inicio..inicio + lados)
            .map(|k| self.vertice(p, k))
            .collect::<Result<_, _>>()?;
        let pontos: Vec<[f64; 3]> = vertices.iter().map(|v| v.posicao).collect();
        match triangular(&pontos) {
            Ok(triangulos) => {
                for [a, b, c] in triangulos {
                    self.empurrar(&vertices[a], &vertices[b], &vertices[c], saida, orcamento)?;
                }
            }
            Err(_) => pulados.invalidas += 1,
        }
        Ok(())
    }
}

/// Lê um `p` como lista de índices e confere que é feito de vértices inteiros.
fn ler_p(p: Node<'_, '_>, passo: usize, onde: &str) -> Result<Vec<u32>, ErroCollada> {
    let valores = indices(&xml::texto(p), onde)?;
    if valores.len() % passo != 0 {
        return Err(ErroCollada::dado(
            onde,
            format!(
                "o p tem {} índices, que não é múltiplo do passo {passo} (maior offset + 1)",
                valores.len()
            ),
        ));
    }
    Ok(valores)
}

fn ler_primitiva<'a, 'i: 'a>(
    malha: &mut Malha<'a, 'i>,
    primitiva: Node<'a, 'i>,
    tipo: &str,
    lida: &mut GeometriaLida,
    orcamento: &mut Orcamento<'_>,
    pulados: &mut Pulados,
) -> Result<(), ErroCollada> {
    let onde = format!("{} ({tipo})", malha.onde);
    let entradas = ler_entradas(primitiva, &onde)?;
    if entradas.is_empty() {
        return Err(ErroCollada::dado(&onde, "a primitiva não tem inputs"));
    }
    let maior_offset = entradas.iter().map(|e| e.offset).max().unwrap_or(0);
    if maior_offset > OFFSET_MAX {
        return Err(ErroCollada::dado(
            &onde,
            format!("offset {maior_offset} absurdo (o máximo aceito é {OFFSET_MAX})"),
        ));
    }
    let passo = maior_offset + 1;
    let vertex = entradas
        .iter()
        .find(|e| e.semantica == "VERTEX")
        .ok_or_else(|| ErroCollada::dado(&onde, "a primitiva não tem input VERTEX"))?;

    // `vertices`: a fonte de posições e, talvez, de coordenadas de textura.
    let id_vertices = id_local(vertex.fonte, &onde)?;
    let vertices = malha.vertices.get(id_vertices).copied().ok_or_else(|| {
        ErroCollada::ReferenciaNaoEncontrada {
            onde: onde.clone(),
            referencia: vertex.fonte.to_string(),
        }
    })?;
    let entradas_vertices = ler_entradas(vertices, &onde)?;
    let posicao = entradas_vertices
        .iter()
        .find(|e| e.semantica == "POSITION")
        .ok_or_else(|| ErroCollada::dado(&onde, "o vertices não tem input POSITION"))?;
    let fonte_posicoes = malha.fonte(id_local(posicao.fonte, &onde)?, 3)?;

    // Coordenadas de textura: todos os `TEXCOORD`, do menor `set` para o maior (empate:
    // a ordem do arquivo). Qual deles vale é decidido na instância.
    let mut candidatos: Vec<(&Entrada, OrigemUv)> = entradas
        .iter()
        .filter(|e| e.semantica == "TEXCOORD")
        .map(|e| (e, OrigemUv::Offset(e.offset)))
        .chain(
            entradas_vertices
                .iter()
                .filter(|e| e.semantica == "TEXCOORD")
                .map(|e| (e, OrigemUv::Vertice)),
        )
        .collect();
    candidatos.sort_by_key(|(e, _)| e.conjunto);
    let mut fontes_uv: Vec<(u32, usize, OrigemUv)> = Vec::with_capacity(candidatos.len());
    for (entrada, origem) in candidatos {
        let indice = malha.fonte(id_local(entrada.fonte, &onde)?, 2)?;
        fontes_uv.push((entrada.conjunto, indice, origem));
    }

    let simbolo = match primitiva.attribute("material") {
        None => None,
        Some(s) => Some(match malha.indice_simbolos.get(s) {
            Some(&i) => i,
            None => {
                lida.simbolos.push(s.to_string());
                let i = lida.simbolos.len() - 1;
                malha.indice_simbolos.insert(s.to_string(), i);
                i
            }
        }),
    };
    let leitor = Leitor {
        onde: onde.clone(),
        posicoes: &malha.fontes[fonte_posicoes],
        uvs: fontes_uv
            .iter()
            .map(|&(c, i, o)| (c, &malha.fontes[i], o))
            .collect(),
        conjunto_principal: fontes_uv.first().map_or(0, |u| u.0),
        passo,
        deslocamento_vertice: vertex.offset,
        simbolo,
    };
    let saida = &mut lida.triangulos;

    match tipo {
        "triangles" => {
            for p in filhos(primitiva, "p") {
                let p = ler_p(p, passo, &onde)?;
                let vertices = p.len() / passo;
                if vertices % 3 != 0 {
                    return Err(ErroCollada::dado(
                        &onde,
                        format!("o p tem {vertices} vértices, que não é múltiplo de 3"),
                    ));
                }
                for t in 0..vertices / 3 {
                    leitor.triangulo(&p, [3 * t, 3 * t + 1, 3 * t + 2], saida, orcamento)?;
                }
            }
        }
        "polylist" => {
            let vcount = filho(primitiva, "vcount")
                .ok_or_else(|| ErroCollada::dado(&onde, "a polylist não tem vcount"))?;
            let lados = indices(&xml::texto(vcount), &onde)?;
            let p = match filho(primitiva, "p") {
                Some(p) => ler_p(p, passo, &onde)?,
                None => Vec::new(),
            };
            let soma: u64 = lados.iter().map(|&n| u64::from(n)).sum();
            if soma != (p.len() / passo) as u64 {
                return Err(ErroCollada::dado(
                    &onde,
                    format!(
                        "o vcount soma {soma} vértices, mas o p tem {}",
                        p.len() / passo
                    ),
                ));
            }
            let mut inicio = 0usize;
            for n in lados {
                let n = n as usize;
                leitor.poligono(&p, inicio, n, saida, orcamento, pulados)?;
                inicio += n;
            }
        }
        "polygons" => {
            if filho(primitiva, "ph").is_some() {
                return Err(ErroCollada::RecursoNaoSuportado {
                    onde,
                    o_que: "polígonos com buracos (ph)".to_string(),
                });
            }
            for p in filhos(primitiva, "p") {
                let p = ler_p(p, passo, &onde)?;
                leitor.poligono(&p, 0, p.len() / passo, saida, orcamento, pulados)?;
            }
        }
        _ => {
            // tristrips e trifans
            let leque = tipo == "trifans";
            for p in filhos(primitiva, "p") {
                let p = ler_p(p, passo, &onde)?;
                let n = p.len() / passo;
                if n < 3 {
                    pulados.curtas += 1;
                    continue;
                }
                for i in 0..n - 2 {
                    let k = if leque {
                        [0, i + 1, i + 2]
                    } else if i % 2 == 0 {
                        [i, i + 1, i + 2]
                    } else {
                        [i + 1, i, i + 2]
                    };
                    // Triângulos repetidos de ligação entre tiras não contam.
                    let ia = leitor.indice_do_p(&p, k[0], leitor.deslocamento_vertice)?;
                    let ib = leitor.indice_do_p(&p, k[1], leitor.deslocamento_vertice)?;
                    let ic = leitor.indice_do_p(&p, k[2], leitor.deslocamento_vertice)?;
                    if ia == ib || ib == ic || ia == ic {
                        continue;
                    }
                    leitor.triangulo(&p, k, saida, orcamento)?;
                }
            }
        }
    }
    Ok(())
}
