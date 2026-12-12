//! A cena do Collada: `visual_scene`, nós, transformações e instâncias.
//!
//! Os nós são criados em pré-ordem, por um percurso com pilha explícita (nunca por
//! recursão), com profundidade limitada. Cada `node` do XML é lido uma única vez
//! (nome, matriz, ações) e as cópias criadas por `instance_node` reaproveitam essa
//! leitura; assim o trabalho de uma cópia é proporcional aos nós que ela cria, e
//! `max_nos` limita a expansão (uma "bomba" de `instance_node` dá erro, não trava).
//!
//! # Decisões
//!
//! - Transformações: multiplicadas na ordem em que aparecem (`M = M1 · M2 · ...`, o
//!   último elemento age primeiro no ponto). `matrix` vem em ordem de linhas.
//! - `instance_node`: o nó apontado é copiado como filho do nó que o instancia, com a
//!   transformação dele. Ciclos dão `HierarquiaInvalida`.
//! - `instance_geometry`: a primeira de cada nó é a malha do nó; as demais viram nós
//!   filhos sem transformação, com o nome da geometria. Geometria sem triângulos (só
//!   linhas) ou de tipo não lido não cria malha.
//! - O mesmo par (geometria, materiais ligados) vira uma malha só.

use super::avisos::Avisos;
use super::erro::ErroCollada;
use super::geometria::{GeometriaLida, Orcamento, TrianguloLido, ler_geometria};
use super::materiais::Materiais;
use super::xml::{self, Indice, nome_local, numeros_exatos};
use crate::Acompanhamento;
use crate::cena::matriz::{IDENTIDADE, de_trs, multiplicar};
use crate::cena::{ErroCena, Malha, NoBruto, Opcoes, ProblemaHierarquia};
use roxmltree::{Node, NodeId};
use std::collections::{HashMap, HashSet};

/// Material de um símbolo e o `set` de `TEXCOORD` que a textura dele usa (se a instância diz).
type MaterialLigado = (usize, Option<u32>);

/// Profundidade máxima da hierarquia de nós da cena (raízes têm profundidade 1).
const PROFUNDIDADE_MAX_CENA: usize = 256;

/// O que um nó faz com cada filho elemento que importa, na ordem do documento.
#[derive(Clone)]
enum Acao<'a, 'i> {
    /// Um `node` aninhado.
    Filho(Node<'a, 'i>),
    /// Uma cópia do nó apontado por um `instance_node`.
    Instancia(Node<'a, 'i>),
    /// Um nó sintético para uma `instance_geometry` além da primeira.
    Geometria { nome: Option<String>, malha: usize },
}

/// Um `node` do XML já lido (nome, matriz e ações); serve a todas as cópias dele.
struct NoPreparado<'a, 'i> {
    nome: Option<String>,
    matriz: [f64; 16],
    malha: Option<usize>,
    acoes: Vec<Acao<'a, 'i>>,
}

/// Um passo do percurso: o nó criado, o nó XML preparado e a próxima ação.
struct Passo {
    no: usize,
    preparado: usize,
    proxima: usize,
    xml: NodeId,
}

/// Constrói a lista de nós brutos da cena e as malhas, materiais e texturas que ela usa.
pub(super) struct Construtor<'x, 'a, 'i> {
    indice: &'x Indice<'a, 'i>,
    max_nos: usize,
    orcamento: Orcamento<'x>,
    acomp: &'x Acompanhamento,
    preparados: Vec<NoPreparado<'a, 'i>>,
    preparado_por_xml: HashMap<NodeId, usize>,
    ativos: HashSet<NodeId>,
    geometrias: HashMap<NodeId, Option<GeometriaLida>>,
    /// Por geometria e, para cada símbolo, material e `set` do `TEXCOORD` da textura.
    malhas_por_ligacao: HashMap<(NodeId, Vec<MaterialLigado>), usize>,
    /// Os nós criados, na ordem de criação.
    pub nos: Vec<NoBruto>,
    /// Índices das raízes.
    pub raizes: Vec<usize>,
    /// As malhas criadas.
    pub malhas: Vec<Malha>,
    /// Materiais e texturas criados.
    pub materiais: Materiais,
    /// Os avisos.
    pub avisos: Avisos,
}

impl<'x, 'a, 'i: 'a> Construtor<'x, 'a, 'i> {
    pub(super) fn novo(
        indice: &'x Indice<'a, 'i>,
        opcoes: &Opcoes,
        acomp: &'x Acompanhamento,
    ) -> Self {
        Self {
            indice,
            max_nos: opcoes.limites.max_nos,
            orcamento: Orcamento::novo(opcoes.limites.max_triangulos_lidos, acomp),
            acomp,
            preparados: Vec::new(),
            preparado_por_xml: HashMap::new(),
            ativos: HashSet::new(),
            geometrias: HashMap::new(),
            malhas_por_ligacao: HashMap::new(),
            nos: Vec::new(),
            raizes: Vec::new(),
            malhas: Vec::new(),
            materiais: Materiais::novo(opcoes.limites.max_nos),
            avisos: Avisos::default(),
        }
    }

    /// Lê (uma vez só) um elemento `node`.
    fn preparar(&mut self, xml: Node<'a, 'i>) -> Result<usize, ErroCollada> {
        if let Some(&p) = self.preparado_por_xml.get(&xml.id()) {
            return Ok(p);
        }
        let descricao = xml::descrever(xml);
        let nome = xml
            .attribute("name")
            .or_else(|| xml.attribute("id"))
            .map(str::to_string);
        let mut matriz = IDENTIDADE;
        let mut malha: Option<usize> = None;
        let mut tem_geometria = false;
        let mut acoes = Vec::new();
        for filho in xml.children().filter(|f| f.is_element()) {
            let tipo = nome_local(filho);
            match tipo {
                "matrix" | "translate" | "rotate" | "scale" => {
                    let onde = format!("{descricao}, <{tipo}>");
                    let m = ler_transformacao(filho, tipo, &onde)?;
                    matriz = multiplicar(&matriz, &m);
                }
                "lookat" | "skew" => {
                    return Err(ErroCollada::RecursoNaoSuportado {
                        onde: descricao,
                        o_que: format!("a transformação <{tipo}>"),
                    });
                }
                "instance_controller" => {
                    return Err(ErroCollada::RecursoNaoSuportado {
                        onde: descricao,
                        o_que: "instance_controller (pele ou morfologia de geometria)".to_string(),
                    });
                }
                "node" => acoes.push(Acao::Filho(filho)),
                "instance_node" => {
                    let onde = format!("{descricao}, <instance_node>");
                    let url = filho
                        .attribute("url")
                        .ok_or_else(|| ErroCollada::dado(&onde, "falta o atributo url"))?;
                    let alvo = xml::resolver(&self.indice.nos, url, &onde)?;
                    acoes.push(Acao::Instancia(alvo));
                }
                "instance_geometry" => {
                    let (nome_geometria, indice_malha) = self.instanciar_geometria(filho)?;
                    if !tem_geometria {
                        tem_geometria = true;
                        malha = indice_malha;
                    } else if let Some(m) = indice_malha {
                        acoes.push(Acao::Geometria {
                            nome: nome_geometria,
                            malha: m,
                        });
                    }
                }
                _ => {}
            }
        }
        self.preparados.push(NoPreparado {
            nome,
            matriz,
            malha,
            acoes,
        });
        let indice = self.preparados.len() - 1;
        self.preparado_por_xml.insert(xml.id(), indice);
        Ok(indice)
    }

    /// Lê a geometria de uma `instance_geometry` e devolve o nome dela e a malha (já
    /// com os materiais ligados), se a geometria tem triângulos.
    fn instanciar_geometria(
        &mut self,
        instancia: Node<'a, 'i>,
    ) -> Result<(Option<String>, Option<usize>), ErroCollada> {
        let onde = "instance_geometry";
        let url = instancia
            .attribute("url")
            .ok_or_else(|| ErroCollada::dado(onde, "falta o atributo url"))?;
        let geometria = xml::resolver(&self.indice.geometrias, url, onde)?;
        let id = geometria.id();
        if !self.geometrias.contains_key(&id) {
            let lida = ler_geometria(geometria, &mut self.orcamento, &mut self.avisos)?;
            self.geometrias.insert(id, lida);
        }
        let Some(Some(lida)) = self.geometrias.get(&id) else {
            return Ok((None, None));
        };
        let nome = lida.nome.clone();
        if lida.triangulos.is_empty() {
            return Ok((nome, None));
        }
        // Material de cada símbolo da geometria, conforme a ligação desta instância (e o
        // `set` de coordenadas de textura que a ligação diz que a textura usa).
        let simbolos = lida.simbolos.clone();
        let mut ligacoes: HashMap<&str, Node<'a, 'i>> = HashMap::new();
        let tecnica = xml::caminho(instancia, &["bind_material", "technique_common"]);
        for m in tecnica
            .into_iter()
            .flat_map(|t| xml::filhos(t, "instance_material"))
        {
            if let Some(simbolo) = m.attribute("symbol") {
                ligacoes.entry(simbolo).or_insert(m);
            }
        }
        let mut materiais: Vec<MaterialLigado> = Vec::with_capacity(simbolos.len());
        for simbolo in &simbolos {
            let ligacao = ligacoes.get(simbolo.as_str()).copied();
            let material = self
                .materiais
                .ligar(simbolo, ligacao, self.indice, &mut self.avisos)?;
            let conjunto = ligacao
                .zip(self.materiais.texcoord(material))
                .and_then(|(l, texcoord)| conjunto_de_uv(l, texcoord));
            materiais.push((material, conjunto));
        }
        let chave = (id, materiais);
        if let Some(&m) = self.malhas_por_ligacao.get(&chave) {
            return Ok((nome, Some(m)));
        }
        let Some(Some(lida)) = self.geometrias.get(&id) else {
            return Ok((nome, None));
        };
        self.orcamento.malha(lida.triangulos.len())?;
        let mut triangulos = Vec::with_capacity(lida.triangulos.len());
        let mut ambigua = false;
        for (k, t) in lida.triangulos.iter().enumerate() {
            if k & 4095 == 0 && self.acomp.cancelado() {
                return Err(ErroCollada::Cena(ErroCena::Cancelado));
            }
            let ligado = t.simbolo.map(|s| chave.1[s]);
            let material = ligado.map(|(m, _)| m);
            let uvs = match ligado {
                Some((m, conjunto)) if self.materiais.usa_uv(m) => {
                    let (uvs, varios) = escolher_uvs(t, conjunto);
                    ambigua |= varios;
                    uvs
                }
                _ => None,
            };
            triangulos.push(crate::candidatas::Triangulo {
                posicoes: t.posicoes,
                uvs,
                uv_para_veio: true,
                material,
            });
        }
        if ambigua {
            self.avisos
                .uv_ambigua(nome.as_deref().unwrap_or("sem nome"));
        }
        self.malhas.push(Malha {
            nome: nome.clone(),
            triangulos,
            extras: None,
        });
        let indice = self.malhas.len() - 1;
        self.malhas_por_ligacao.insert(chave, indice);
        Ok((nome, Some(indice)))
    }

    /// Erro se não cabe mais um nó.
    fn conferir_max_nos(&self) -> Result<(), ErroCollada> {
        if self.nos.len() >= self.max_nos {
            return Err(ErroCollada::limite(
                "o número de nós",
                self.nos.len() as u64 + 1,
                self.max_nos as u64,
            ));
        }
        Ok(())
    }

    fn ligar(&mut self, indice: usize, pai: Option<usize>) {
        match pai {
            Some(p) => self.nos[p].filhos.push(indice),
            None => self.raizes.push(indice),
        }
    }

    /// Cria o nó (cópia) de `xml` como filho de `pai` (ou raiz) e o empilha.
    fn entrar(
        &mut self,
        xml: Node<'a, 'i>,
        pai: Option<usize>,
        pilha: &mut Vec<Passo>,
    ) -> Result<(), ErroCollada> {
        if self.ativos.contains(&xml.id()) {
            return Err(ErroCollada::Cena(ErroCena::HierarquiaInvalida {
                no: pai.unwrap_or(0),
                problema: ProblemaHierarquia::Ciclo,
            }));
        }
        if pilha.len() >= PROFUNDIDADE_MAX_CENA {
            return Err(ErroCollada::limite(
                "a profundidade da hierarquia de nós",
                pilha.len() as u64 + 1,
                PROFUNDIDADE_MAX_CENA as u64,
            ));
        }
        if self.acomp.cancelado() {
            return Err(ErroCollada::Cena(ErroCena::Cancelado));
        }
        self.conferir_max_nos()?;
        let preparado = self.preparar(xml)?;
        let dados = &self.preparados[preparado];
        let indice = self.nos.len();
        self.nos.push(NoBruto {
            nome: dados.nome.clone(),
            filhos: Vec::new(),
            matriz_local: dados.matriz,
            malha: dados.malha,
            extras: None,
        });
        self.ligar(indice, pai);
        self.ativos.insert(xml.id());
        pilha.push(Passo {
            no: indice,
            preparado,
            proxima: 0,
            xml: xml.id(),
        });
        Ok(())
    }

    /// Cria os nós da `visual_scene`: cada `node` filho dela é uma raiz.
    pub(super) fn construir(&mut self, cena: Node<'a, 'i>) -> Result<(), ErroCollada> {
        self.acomp.etapa("Lendo a cena", 0);
        let mut pilha: Vec<Passo> = Vec::new();
        for raiz in xml::filhos(cena, "node") {
            self.entrar(raiz, None, &mut pilha)?;
            while let Some(topo) = pilha.last_mut() {
                let acao = self.preparados[topo.preparado]
                    .acoes
                    .get(topo.proxima)
                    .cloned();
                let Some(acao) = acao else {
                    self.ativos.remove(&topo.xml);
                    pilha.pop();
                    continue;
                };
                topo.proxima += 1;
                let pai = topo.no;
                match acao {
                    Acao::Filho(no) | Acao::Instancia(no) => {
                        self.entrar(no, Some(pai), &mut pilha)?;
                    }
                    Acao::Geometria { nome, malha } => {
                        self.conferir_max_nos()?;
                        let indice = self.nos.len();
                        self.nos.push(NoBruto {
                            nome,
                            filhos: Vec::new(),
                            matriz_local: IDENTIDADE,
                            malha: Some(malha),
                            extras: None,
                        });
                        self.ligar(indice, Some(pai));
                    }
                }
            }
        }
        Ok(())
    }
}

/// O `set` que `instance_material/bind_vertex_input` liga à semântica `texcoord` da
/// textura (`input_semantic="TEXCOORD"`; `input_set` ausente vale 0).
fn conjunto_de_uv(ligacao: Node<'_, '_>, texcoord: &str) -> Option<u32> {
    xml::filhos(ligacao, "bind_vertex_input")
        .find(|b| {
            b.attribute("semantic") == Some(texcoord)
                && b.attribute("input_semantic") == Some("TEXCOORD")
        })
        .map(|b| {
            b.attribute("input_set")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(0)
        })
}

/// As coordenadas de textura que valem para o triângulo: as do `set` pedido, se ele existe;
/// senão, as do único `TEXCOORD`. Havendo vários e nenhuma forma de escolher, nenhuma (e
/// o segundo valor avisa que era ambíguo).
fn escolher_uvs(triangulo: &TrianguloLido, conjunto: Option<u32>) -> (Option<[[f64; 2]; 3]>, bool) {
    if let Some(uvs) = conjunto.and_then(|c| triangulo.uvs_do_conjunto(c)) {
        return (Some(uvs), false);
    }
    if triangulo.tem_varios_conjuntos() {
        (None, true)
    } else {
        (triangulo.uvs, false)
    }
}

/// A matriz (coluna-maior) de um elemento de transformação.
fn ler_transformacao(no: Node<'_, '_>, tipo: &str, onde: &str) -> Result<[f64; 16], ErroCollada> {
    let texto = xml::texto(no);
    let mut m = IDENTIDADE;
    match tipo {
        "matrix" => {
            let v = numeros_exatos(&texto, 16, onde)?;
            let ultima = [v[12], v[13], v[14], v[15]];
            let esperada = [0.0, 0.0, 0.0, 1.0];
            if ultima
                .iter()
                .zip(esperada)
                .any(|(a, b)| (a - b).abs() > 1e-9)
            {
                return Err(ErroCollada::dado(
                    onde,
                    "a última linha da matriz precisa ser 0 0 0 1 (só transformações afins)",
                ));
            }
            // Ordem de linhas no arquivo; coluna-maior na cena.
            for linha in 0..4 {
                for coluna in 0..4 {
                    m[coluna * 4 + linha] = v[linha * 4 + coluna];
                }
            }
        }
        "translate" => {
            let v = numeros_exatos(&texto, 3, onde)?;
            m[12] = v[0];
            m[13] = v[1];
            m[14] = v[2];
        }
        "scale" => {
            let v = numeros_exatos(&texto, 3, onde)?;
            m[0] = v[0];
            m[5] = v[1];
            m[10] = v[2];
        }
        _ => {
            // rotate: eixo (x y z) e ângulo em graus.
            let v = numeros_exatos(&texto, 4, onde)?;
            let maior = v[..3].iter().fold(0.0f64, |m, c| m.max(c.abs()));
            if maior == 0.0 {
                return Err(ErroCollada::dado(onde, "o eixo da rotação é nulo"));
            }
            let eixo = [v[0] / maior, v[1] / maior, v[2] / maior];
            let norma = eixo.iter().map(|c| c * c).sum::<f64>().sqrt();
            let meio = v[3].to_radians() / 2.0;
            let (seno, cosseno) = meio.sin_cos();
            let q = [
                eixo[0] / norma * seno,
                eixo[1] / norma * seno,
                eixo[2] / norma * seno,
                cosseno,
            ];
            m = de_trs([0.0; 3], q, [1.0; 3])
                .ok_or_else(|| ErroCollada::dado(onde, "rotação inválida"))?;
        }
    }
    if m.iter().any(|c| !c.is_finite()) {
        return Err(ErroCollada::dado(onde, "valor não finito na transformação"));
    }
    Ok(m)
}
