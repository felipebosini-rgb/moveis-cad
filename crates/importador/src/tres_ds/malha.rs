//! Objetos do 3DS (`0x4000`): leitura das malhas (`0x4100`) e conversão em triângulos.

use super::blocos::{Bloco, FACES, MALHA, MATERIAL_DAS_FACES, MATRIZ, UVS, VERTICES};
use super::erro::Erro3ds;
use super::material::MaterialLido;
use crate::candidatas::Triangulo;
use crate::cena::ErroCena;
use std::collections::HashMap;

/// Um objeto com pelo menos uma malha.
pub(super) struct ObjetoLido {
    pub nome: String,
    pub malhas: Vec<MalhaLida>,
}

/// Uma malha (`0x4100`) como está no arquivo, ainda sem os materiais resolvidos.
#[derive(Default)]
pub(super) struct MalhaLida {
    /// Vértices já em coordenadas do mundo.
    vertices: Vec<[f64; 3]>,
    faces: Vec<[u16; 3]>,
    /// Material (pelo nome) e as faces que o usam.
    grupos: Vec<(String, Vec<u16>)>,
    uvs: Option<Vec<[f64; 2]>>,
    /// Matriz local 4x3, só guardada (não é aplicada).
    pub matriz: Option<[f64; 12]>,
}

/// Quanto o leitor já gastou do limite de triângulos lidos.
pub(super) struct Orcamento {
    pub lidos: usize,
    pub maximo: usize,
}

impl Orcamento {
    fn gastar(&mut self, faces: usize) -> Result<(), Erro3ds> {
        self.lidos = self.lidos.saturating_add(faces);
        if self.lidos > self.maximo {
            return Err(ErroCena::LimiteExcedido {
                limite: "o número de triângulos lidos",
                valor: self.lidos as u64,
                maximo: self.maximo as u64,
            }
            .into());
        }
        Ok(())
    }
}

/// Lê um bloco `0x4000`. O resultado tem `malhas` vazio se o objeto é luz, câmera ou
/// outra coisa que não é malha.
pub(super) fn ler_objeto(
    bloco: &Bloco<'_>,
    orcamento: &mut Orcamento,
) -> Result<ObjetoLido, Erro3ds> {
    let mut leitor = bloco.leitor();
    let nome = leitor.nome()?;
    let (resto, base) = leitor.resto();
    let mut malhas = Vec::new();
    for filho in bloco.filhos_em(resto, base) {
        let filho = filho?;
        if filho.id == MALHA {
            let malha = ler_malha(&filho, &nome, orcamento)?;
            // Malha sem faces não tem o que medir: não é guardada.
            if !malha.faces.is_empty() {
                malhas.push(malha);
            }
        }
    }
    Ok(ObjetoLido { nome, malhas })
}

fn repetido(bloco: &Bloco<'_>) -> Erro3ds {
    bloco.invalido("aparece mais de uma vez na mesma malha")
}

fn ler_malha(
    bloco: &Bloco<'_>,
    nome_do_objeto: &str,
    orcamento: &mut Orcamento,
) -> Result<MalhaLida, Erro3ds> {
    let mut malha = MalhaLida::default();
    let (mut tem_vertices, mut tem_faces) = (false, false);
    for filho in bloco.filhos() {
        let filho = filho?;
        match filho.id {
            VERTICES => {
                if std::mem::replace(&mut tem_vertices, true) {
                    return Err(repetido(&filho));
                }
                malha.vertices = ler_vertices(&filho, nome_do_objeto)?;
            }
            FACES => {
                if std::mem::replace(&mut tem_faces, true) {
                    return Err(repetido(&filho));
                }
                ler_faces(&filho, &mut malha, orcamento)?;
            }
            UVS => {
                if malha.uvs.is_some() {
                    return Err(repetido(&filho));
                }
                malha.uvs = Some(ler_uvs(&filho)?);
            }
            MATRIZ => {
                let mut l = filho.leitor();
                let mut m = [0.0; 12];
                for v in &mut m {
                    *v = f64::from(l.f32()?);
                }
                if malha.matriz.is_none() && m.iter().all(|v| v.is_finite()) {
                    malha.matriz = Some(m);
                }
            }
            _ => {}
        }
    }
    Ok(malha)
}

/// Lê a contagem (u16) e confere que `n × tamanho_do_item` bytes cabem no bloco.
fn contagem(
    leitor: &mut super::blocos::Leitor<'_>,
    tamanho_do_item: usize,
    motivo: &'static str,
) -> Result<usize, Erro3ds> {
    let n = usize::from(leitor.u16()?);
    let (resto, _) = leitor.resto();
    if resto.len() < n * tamanho_do_item {
        return Err(leitor.invalido(motivo));
    }
    Ok(n)
}

fn ler_vertices(bloco: &Bloco<'_>, nome_do_objeto: &str) -> Result<Vec<[f64; 3]>, Erro3ds> {
    let mut l = bloco.leitor();
    let n = contagem(&mut l, 12, "declara mais vértices do que cabem no bloco")?;
    let mut vertices = Vec::with_capacity(n);
    for i in 0..n {
        let p = [l.f32()?, l.f32()?, l.f32()?].map(f64::from);
        if !p.iter().all(|c| c.is_finite()) {
            return Err(ErroCena::ValorNaoFinito {
                onde: format!("o vértice {i} do objeto \"{nome_do_objeto}\""),
            }
            .into());
        }
        vertices.push(p);
    }
    Ok(vertices)
}

fn ler_faces(
    bloco: &Bloco<'_>,
    malha: &mut MalhaLida,
    orcamento: &mut Orcamento,
) -> Result<(), Erro3ds> {
    let mut l = bloco.leitor();
    let n = contagem(&mut l, 8, "declara mais faces do que cabem no bloco")?;
    orcamento.gastar(n)?;
    let mut faces = Vec::with_capacity(n);
    for _ in 0..n {
        let f = [l.u16()?, l.u16()?, l.u16()?];
        l.u16()?; // marcas da face (arestas visíveis): sem uso
        faces.push(f);
    }
    malha.faces = faces;
    let (resto, base) = l.resto();
    for sub in bloco.filhos_em(resto, base) {
        let sub = sub?;
        if sub.id == MATERIAL_DAS_FACES {
            let mut s = sub.leitor();
            let nome = s.nome()?;
            let m = contagem(&mut s, 2, "declara mais faces do que cabem no bloco")?;
            let indices = (0..m).map(|_| s.u16()).collect::<Result<Vec<_>, _>>()?;
            malha.grupos.push((nome, indices));
        }
        // 0x4150 (grupos de suavização) e outros: sem uso.
    }
    Ok(())
}

fn ler_uvs(bloco: &Bloco<'_>) -> Result<Vec<[f64; 2]>, Erro3ds> {
    let mut l = bloco.leitor();
    let n = contagem(
        &mut l,
        8,
        "declara mais pares de coordenadas do que cabem no bloco",
    )?;
    let mut uvs = Vec::with_capacity(n);
    for _ in 0..n {
        uvs.push([l.f32()?, l.f32()?].map(f64::from));
    }
    Ok(uvs)
}

/// O que a conversão de uma malha encontrou de estranho (para os avisos).
#[derive(Default)]
pub(super) struct Observacoes {
    /// Malhas cujo bloco de UVs tem número de pares diferente do de vértices.
    pub uvs_incompativeis: usize,
    /// Grupos de faces (`0x4130`) cujo material não existe no arquivo.
    pub materiais_inexistentes: usize,
    /// Entradas de grupos de faces que apontam para uma face que não existe.
    pub faces_inexistentes: usize,
}

/// Converte a malha em triângulos, resolvendo o material por face. Um triângulo só leva
/// `uvs` quando o material tem textura de cor com U confiável, o bloco de UVs combina com
/// os vértices e as três coordenadas são finitas.
pub(super) fn para_triangulos(
    nome_do_objeto: &str,
    malha: &MalhaLida,
    materiais: &[MaterialLido],
    por_nome: &HashMap<&str, usize>,
    observacoes: &mut Observacoes,
) -> Result<Vec<Triangulo>, Erro3ds> {
    let mut material_da_face: Vec<Option<usize>> = vec![None; malha.faces.len()];
    for (nome, indices) in &malha.grupos {
        let Some(&material) = por_nome.get(nome.as_str()) else {
            // Material que o arquivo não define: as faces ficam sem material.
            observacoes.materiais_inexistentes += 1;
            continue;
        };
        for &face in indices {
            match material_da_face.get_mut(usize::from(face)) {
                Some(destino) => *destino = Some(material),
                None => observacoes.faces_inexistentes += 1,
            }
        }
    }

    let uvs = match &malha.uvs {
        Some(u) if u.len() == malha.vertices.len() => Some(u.as_slice()),
        Some(_) => {
            observacoes.uvs_incompativeis += 1;
            None
        }
        None => None,
    };

    let vertice = |i: u16| {
        malha
            .vertices
            .get(usize::from(i))
            .ok_or_else(|| Erro3ds::IndiceInvalido {
                objeto: nome_do_objeto.to_string(),
                o_que: "vértice",
                indice: usize::from(i),
                total: malha.vertices.len(),
            })
    };

    let mut triangulos = Vec::with_capacity(malha.faces.len());
    for (face, material) in malha.faces.iter().zip(material_da_face) {
        let posicoes = [*vertice(face[0])?, *vertice(face[1])?, *vertice(face[2])?];
        let usa_textura = material
            .and_then(|m| materiais.get(m))
            .is_some_and(|m| m.textura.is_some() && m.u_confiavel);
        let uvs_do_triangulo = match uvs {
            Some(uvs) if usa_textura => {
                let u = [
                    uvs.get(usize::from(face[0])).copied(),
                    uvs.get(usize::from(face[1])).copied(),
                    uvs.get(usize::from(face[2])).copied(),
                ];
                match u {
                    [Some(a), Some(b), Some(c)]
                        if [a, b, c].iter().flatten().all(|x| x.is_finite()) =>
                    {
                        Some([a, b, c])
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        triangulos.push(Triangulo {
            posicoes,
            uvs: uvs_do_triangulo,
            uv_para_veio: true,
            material,
        });
    }
    Ok(triangulos)
}
