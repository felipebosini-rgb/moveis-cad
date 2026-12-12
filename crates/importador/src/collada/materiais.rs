//! Materiais e texturas do Collada.
//!
//! Cada primitiva de uma geometria traz um símbolo de material; quem liga o símbolo a
//! um material de verdade é a instância da geometria (`instance_geometry/bind_material`).
//! Por isso a mesma geometria instanciada com ligações diferentes vira malhas diferentes.
//!
//! # Cadeia lida
//!
//! `instance_material@target` → `library_materials/material/instance_effect@url` →
//! `effect/profile_COMMON/technique/(phong|lambert|blinn|constant)/diffuse`:
//!
//! - `color`: RGBA (ou RGB, com alfa 1);
//! - `texture@texture`: o nome de um `newparam` `sampler2D` → (1.4) `source` → `newparam`
//!   `surface` → `init_from` → `library_images/image`; (1.5) `sampler2D/instance_image@url`.
//!   Como alguns exportadores escrevem direto o id da imagem, isso também vale quando não
//!   há `newparam` com esse nome. O arquivo da imagem é `image/init_from` (1.4, texto) ou
//!   `image/init_from/ref` (1.5), copiado como está escrito.
//!
//! `transparent` e `transparency` não são lidos (alfa 1).
//!
//! # Coordenadas de textura (UV)
//!
//! O Collada só traz transformação de textura em extras de perfil (por exemplo `MAYA`:
//! `rotateUV`, `repeatU`, `repeatV`, `mirrorU`, `mirrorV`, `rotateFrame`). Se o `texture`
//! tem rotação, espelhamento ou repetição negativa ou diferente em U e V, a textura é
//! "U não confiável": os triângulos dela ficam sem `uvs` (e há um aviso), em vez de
//! deduzir o veio errado.
//!
//! O conjunto de coordenadas que a textura usa vem da instância: `texture@texcoord` →
//! `instance_material/bind_vertex_input` (`semantic` igual, `input_semantic="TEXCOORD"`)
//! → `input_set` (veja `cena`).
//!
//! # Limites
//!
//! O número de materiais e o de texturas são limitados por `Limites::max_nos`, conferido
//! na criação de cada um. Cada efeito é lido uma vez só, por mais materiais que o usem.

use super::avisos::Avisos;
use super::erro::ErroCollada;
use super::xml::{self, Indice, nome_local, resolver, texto, texto_de_referencia};
use crate::cena::{Material, Textura};
use roxmltree::{Node, NodeId};
use std::collections::HashMap;

/// Os sombreadores do perfil COMMON que têm `diffuse`.
const SOMBREADORES: [&str; 4] = ["phong", "lambert", "blinn", "constant"];

/// Os materiais e texturas criados até agora.
pub(super) struct Materiais {
    max: usize,
    pub materiais: Vec<Material>,
    pub texturas: Vec<Textura>,
    por_simbolo: HashMap<String, usize>,
    por_material_xml: HashMap<NodeId, usize>,
    texturas_por_chave: HashMap<(NodeId, bool), usize>,
    /// Por material: tem textura de cor base cujas coordenadas servem.
    uv_confiavel: Vec<bool>,
    /// Por material: o `texcoord` da textura (a semântica que a instância liga a um `set`).
    texcoord: Vec<Option<String>>,
    por_efeito: HashMap<NodeId, Efeito>,
}

/// O que se lê de um efeito.
#[derive(Clone)]
struct Efeito {
    cor: [f64; 4],
    opacidade: f64,
    textura: Option<(usize, bool)>,
    texcoord: Option<String>,
}

impl Materiais {
    /// Materiais e texturas vazios; no máximo `max` de cada.
    pub(super) fn novo(max: usize) -> Self {
        Self {
            max,
            materiais: Vec::new(),
            texturas: Vec::new(),
            por_simbolo: HashMap::new(),
            por_material_xml: HashMap::new(),
            texturas_por_chave: HashMap::new(),
            uv_confiavel: Vec::new(),
            texcoord: Vec::new(),
            por_efeito: HashMap::new(),
        }
    }

    fn novo_material(
        &mut self,
        material: Material,
        uv_confiavel: bool,
        texcoord: Option<String>,
    ) -> Result<usize, ErroCollada> {
        if self.materiais.len() >= self.max {
            return Err(ErroCollada::limite(
                "o número de materiais",
                self.materiais.len() as u64 + 1,
                self.max as u64,
            ));
        }
        self.materiais.push(material);
        self.uv_confiavel.push(uv_confiavel);
        self.texcoord.push(texcoord);
        Ok(self.materiais.len() - 1)
    }

    /// A semântica `texcoord` da textura do material (se tem).
    pub(super) fn texcoord(&self, material: usize) -> Option<&str> {
        self.texcoord.get(material).and_then(|t| t.as_deref())
    }

    /// Material só com o nome do símbolo (não há ligação para ele).
    pub(super) fn so_simbolo(&mut self, simbolo: &str) -> Result<usize, ErroCollada> {
        if let Some(&i) = self.por_simbolo.get(simbolo) {
            return Ok(i);
        }
        let indice = self.novo_material(
            Material {
                nome: Some(simbolo.to_string()),
                cor_base: [1.0, 1.0, 1.0, 1.0],
                textura_cor_base: None,
                opacidade: 1.0,
                vidro: false,
                extras: None,
            },
            false,
            None,
        )?;
        self.por_simbolo.insert(simbolo.to_string(), indice);
        Ok(indice)
    }

    /// O material tem textura de cor base cujas coordenadas servem para deduzir o veio.
    pub(super) fn usa_uv(&self, material: usize) -> bool {
        self.uv_confiavel.get(material).copied().unwrap_or(false)
    }

    /// O material do símbolo, conforme o `instance_material` da instância (se houver).
    pub(super) fn ligar<'a, 'i: 'a>(
        &mut self,
        simbolo: &str,
        instancia: Option<Node<'a, 'i>>,
        indice: &Indice<'a, 'i>,
        avisos: &mut Avisos,
    ) -> Result<usize, ErroCollada> {
        let Some(instancia) = instancia else {
            return self.so_simbolo(simbolo);
        };
        let onde = format!("instance_material do símbolo \"{simbolo}\"");
        let alvo = instancia
            .attribute("target")
            .ok_or_else(|| ErroCollada::dado(&onde, "falta o atributo target"))?;
        let material = resolver(&indice.materiais, alvo, &onde)?;
        if let Some(&i) = self.por_material_xml.get(&material.id()) {
            return Ok(i);
        }
        let nome = material
            .attribute("name")
            .or_else(|| material.attribute("id"))
            .unwrap_or(simbolo)
            .to_string();
        let onde_material = xml::descrever(material);
        let url = xml::filho(material, "instance_effect")
            .and_then(|e| e.attribute("url"))
            .ok_or_else(|| ErroCollada::dado(&onde_material, "falta instance_effect com url"))?;
        let efeito = resolver(&indice.efeitos, url, &onde_material)?;
        let lido = match self.por_efeito.get(&efeito.id()) {
            Some(lido) => lido.clone(),
            None => {
                let lido = self.ler_efeito(efeito, &nome, indice, avisos)?;
                self.por_efeito.insert(efeito.id(), lido.clone());
                lido
            }
        };
        let (textura, uv_confiavel) = match lido.textura {
            Some((t, confiavel)) => (Some(t), confiavel),
            None => (None, false),
        };
        let i = self.novo_material(
            Material {
                nome: Some(nome),
                cor_base: lido.cor,
                textura_cor_base: textura,
                opacidade: lido.opacidade,
                vidro: false,
                extras: None,
            },
            uv_confiavel,
            lido.texcoord,
        )?;
        self.por_material_xml.insert(material.id(), i);
        Ok(i)
    }

    fn ler_efeito<'a, 'i: 'a>(
        &mut self,
        efeito: Node<'a, 'i>,
        material: &str,
        indice: &Indice<'a, 'i>,
        avisos: &mut Avisos,
    ) -> Result<Efeito, ErroCollada> {
        let mut lido = Efeito {
            cor: [1.0; 4],
            opacidade: 1.0,
            textura: None,
            texcoord: None,
        };
        let onde = xml::descrever(efeito);
        let Some(perfil) = xml::filho(efeito, "profile_COMMON") else {
            return Ok(lido);
        };
        let Some(tecnica) = xml::filho(perfil, "technique") else {
            return Ok(lido);
        };
        let sombreador = tecnica
            .children()
            .find(|n| n.is_element() && SOMBREADORES.contains(&nome_local(*n)));
        let Some(sombreador) = sombreador else {
            return Ok(lido);
        };
        if let Some(transp) = xml::filho(sombreador, "transparency")
            .and_then(|t| xml::filho(t, "float"))
            .and_then(|f| texto(f).trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
        {
            lido.opacidade = transp.clamp(0.0, 1.0);
        }
        let Some(difusa) = xml::filho(sombreador, "diffuse") else {
            return Ok(lido);
        };
        if let Some(cor) = xml::filho(difusa, "color") {
            let onde_cor = format!("{onde}, diffuse/color");
            let v = xml::numeros(&texto(cor), &onde_cor)?;
            lido.cor = match v.as_slice() {
                [r, g, b] => [*r, *g, *b, 1.0],
                [r, g, b, a] => [*r, *g, *b, *a],
                _ => {
                    return Err(ErroCollada::dado(
                        onde_cor,
                        format!("esperava 3 ou 4 números, mas há {}", v.len()),
                    ));
                }
            };
        } else if let Some(textura) = xml::filho(difusa, "texture") {
            let escopos = [tecnica, perfil, efeito];
            lido.textura = self.ler_textura(textura, &escopos, material, indice, avisos)?;
            lido.texcoord = textura.attribute("texcoord").map(|t| t.trim().to_string());
        }
        Ok(lido)
    }

    /// Resolve `texture@texture` até a imagem e cria (ou reaproveita) a [`Textura`].
    /// Devolve o índice e se as coordenadas de textura são confiáveis.
    fn ler_textura<'a, 'i: 'a>(
        &mut self,
        textura: Node<'a, 'i>,
        escopos: &[Node<'a, 'i>],
        material: &str,
        indice: &Indice<'a, 'i>,
        avisos: &mut Avisos,
    ) -> Result<Option<(usize, bool)>, ErroCollada> {
        let onde = format!("a textura do material \"{material}\"");
        let amostrador = textura
            .attribute("texture")
            .ok_or_else(|| ErroCollada::dado(&onde, "falta o atributo texture"))?
            .trim();
        let Some(imagem) = achar_imagem(amostrador, escopos, indice) else {
            avisos.adicionar(format!(
                "A imagem da textura \"{amostrador}\" do material \"{material}\" não foi \
                 encontrada na biblioteca de imagens; o material ficou sem textura."
            ));
            return Ok(None);
        };
        let confiavel = u_confiavel(textura);
        let chave = (imagem.id(), confiavel);
        let arquivo = xml::filho(imagem, "init_from")
            .map(texto_de_referencia)
            .filter(|a| !a.is_empty());
        if !confiavel {
            avisos.adicionar(format!(
                "A textura{} do material \"{material}\" tem rotação, espelhamento ou escala \
                 diferente em U e V; as coordenadas de textura dela não foram usadas e o \
                 veio não foi deduzido.",
                arquivo
                    .as_deref()
                    .map(|a| format!(" \"{a}\""))
                    .unwrap_or_default()
            ));
        }
        if let Some(&t) = self.texturas_por_chave.get(&chave) {
            return Ok(Some((t, confiavel)));
        }
        if self.texturas.len() >= self.max {
            return Err(ErroCollada::limite(
                "o número de texturas",
                self.texturas.len() as u64 + 1,
                self.max as u64,
            ));
        }
        self.texturas.push(Textura {
            nome: imagem
                .attribute("name")
                .or_else(|| imagem.attribute("id"))
                .map(str::to_string),
            arquivo,
            bytes: None,
        });
        let t = self.texturas.len() - 1;
        self.texturas_por_chave.insert(chave, t);
        Ok(Some((t, confiavel)))
    }
}

/// O `newparam` de `sid` em algum dos escopos (técnica, perfil, efeito).
fn achar_newparam<'a, 'i: 'a>(sid: &str, escopos: &[Node<'a, 'i>]) -> Option<Node<'a, 'i>> {
    escopos
        .iter()
        .flat_map(|e| xml::filhos(*e, "newparam"))
        .find(|n| n.attribute("sid") == Some(sid))
}

/// A `image` da textura chamada `amostrador`.
fn achar_imagem<'a, 'i: 'a>(
    amostrador: &str,
    escopos: &[Node<'a, 'i>],
    indice: &Indice<'a, 'i>,
) -> Option<Node<'a, 'i>> {
    let Some(parametro) = achar_newparam(amostrador, escopos) else {
        return indice.imagens.get(amostrador).copied();
    };
    let sampler = xml::filho(parametro, "sampler2D")?;
    // Collada 1.5: o amostrador aponta direto para a imagem.
    if let Some(url) = xml::filho(sampler, "instance_image").and_then(|i| i.attribute("url")) {
        return resolver(&indice.imagens, url, "instance_image").ok();
    }
    // Collada 1.4: amostrador -> superfície -> imagem.
    let origem = texto(xml::filho(sampler, "source")?).trim().to_string();
    match achar_newparam(&origem, escopos) {
        Some(superficie) => {
            let superficie = xml::filho(superficie, "surface")?;
            let id = texto_de_referencia(xml::filho(superficie, "init_from")?);
            indice.imagens.get(id.as_str()).copied()
        }
        None => indice.imagens.get(origem.as_str()).copied(),
    }
}

/// A textura não tem transformação que mude a direção de U (rotação, espelhamento,
/// repetição negativa ou diferente entre U e V) nos extras do `texture`.
fn u_confiavel(textura: Node<'_, '_>) -> bool {
    let valores = |nome: &str| -> Vec<String> {
        xml::filhos(textura, "extra")
            .flat_map(|e| xml::filhos(e, "technique"))
            .flat_map(|t| t.children().filter(|n| n.is_element()))
            .filter(|n| nome_local(*n) == nome)
            .map(|n| texto(n).trim().to_string())
            .collect()
    };
    // Número ausente vale `padrao`; ilegível vale NaN (e nunca passa nas conferências).
    let numero = |nome: &str, padrao: f64| -> f64 {
        valores(nome)
            .last()
            .map_or(padrao, |t| t.parse::<f64>().unwrap_or(f64::NAN))
    };
    let sem_rotacao = numero("rotateUV", 0.0) == 0.0 && numero("rotateFrame", 0.0) == 0.0;
    let (u, v) = (numero("repeatU", 1.0), numero("repeatV", 1.0));
    let escala_igual = u.is_finite() && v.is_finite() && u > 0.0 && v > 0.0 && u == v;
    let sem_espelho = ["mirrorU", "mirrorV"].iter().all(|n| {
        valores(n)
            .iter()
            .all(|t| matches!(t.as_str(), "false" | "0" | ""))
    });
    sem_rotacao && escala_igual && sem_espelho
}
