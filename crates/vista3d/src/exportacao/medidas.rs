//! Os **metadados em JSON** que acompanham os passes: a câmera, e para cada objeto visível o id, o
//! nome, o tipo, travado ou livre, as medidas reais em mm, o retângulo na imagem e a fração visível.
//! Para móveis as chapas são **agrupadas por móvel**, com as medidas do móvel inteiro. É o que a IA
//! recebe para não errar medida.
//!
//! [`gerar_medidas`] só devolve o texto (e os índices dos grupos); gravar o arquivo é de quem chama
//! (o `vista3d` não grava arquivos). O formato é o contrato com o serviço de IA e está na
//! especificação (seção "PR 3"); o campo `versao` muda se ele mudar.
//!
//! # Conferência com o desenho
//!
//! - `pixels_visiveis` e `retangulo` vêm **da imagem de ids** (o que a GPU de fato desenhou).
//! - `pixels_sem_oclusao` vem de uma rasterização na CPU, sem teste de profundidade, dos triângulos
//!   do objeto **dentro do quadro** (amostra no centro do pixel, como a GPU). `fracao_visivel` =
//!   `pixels_visiveis / pixels_sem_oclusao` (no máximo 1: a CPU e a GPU podem discordar em um ou
//!   dois pixels de borda). `parcialmente_fora_do_quadro` diz se o objeto passa da imagem ou do
//!   plano próximo da câmera.

use std::collections::{BTreeMap, HashMap, HashSet};

use modelo::Projecao;

use super::json::Valor;
use super::passes::{
    CINZA_MAXIMO_DOS_GRUPOS_16_BITS, ChaveDoGrupo, ClasseIa, RegrasDeClasse, chave_do_grupo,
    grupos_em_16_bits, passo_dos_grupos, rotulo_base, texto_do_tipo, tipo_do_objeto,
};
use super::vaos::{CaixaDoGrupo, VAO_MAXIMO_MM, calcular_vaos};
use crate::camera::CameraVista;
use crate::cena::{CenaVista, MalhaMundo, ObjetoVista, ReferenciaObjeto, TipoIa};
use crate::matematica::{Caixa3, Mat4, recortar};

/// Versão do formato do JSON.
pub const VERSAO_DO_FORMATO: u32 = 1;

/// Um grupo da cena, com o índice estável (o mesmo em todo quadro da mesma cena).
#[derive(Clone, Debug, PartialEq)]
pub struct GrupoDaCena {
    /// A partir de 1 (0 é o vazio).
    pub indice: u32,
    /// O rótulo de exibição, **único na cena**. Nunca serve de chave: quem agrupa é
    /// [`ChaveDoGrupo`].
    pub nome: String,
    /// O rótulo veio de um [`PapelIa`](crate::cena::PapelIa) (só então vale
    /// `CenaVista::dimensoes_dos_grupos`); um grupo implícito (decoração ou chapa sem papel) usa a
    /// caixa do mundo.
    pub com_papel: bool,
}

/// O tipo de um objeto como a IA lê no JSON. O modelo livre tem a papel de trava (`TipoIa::Chapa`,
/// classe `travado`), mas é modelagem do usuário e não peça fabricada por nós: sai como `decoracao`.
fn tipo_de_objeto_na_ia(objeto: &ObjetoVista) -> &'static str {
    match objeto.referencia {
        ReferenciaObjeto::ModeloLivre { .. } => texto_do_tipo(TipoIa::Decoracao),
        _ => texto_do_tipo(tipo_do_objeto(objeto)),
    }
}

/// O que [`gerar_medidas`] devolve.
#[derive(Clone, Debug, PartialEq)]
pub struct Medidas {
    /// O JSON.
    pub texto: String,
    /// Todos os grupos da cena (não só os visíveis), na ordem dos índices.
    pub grupos: Vec<GrupoDaCena>,
    /// O índice do grupo de cada objeto: `grupo_do_id[id]` (0 no vazio e nos ids que não existem).
    pub grupo_do_id: Vec<u32>,
    /// O passo do cinza de `-grupos.png`.
    pub passo_dos_grupos: u32,
    /// `-grupos.png` é de 16 bits (mais de 255 grupos).
    pub grupos_em_16_bits: bool,
}

/// Os grupos da cena e o índice de cada objeto. Os grupos de `ordem` (por rótulo) vêm primeiro, nessa
/// ordem (os que a cena não tem são ignorados); os demais, na ordem em que aparecem na cena.
///
/// Quem decide o grupo é a [`ChaveDoGrupo`], **nunca o nome**: duas decorações "Cadeira" são dois
/// grupos ("Cadeira" e "Cadeira (2)") e uma decoração chamada como um móvel não entra no grupo
/// dele (ganha "Nome (2)"). Os rótulos explícitos dos papéis têm preferência sobre os implícitos.
pub fn agrupar(cena: &CenaVista, ordem: &[String]) -> (Vec<GrupoDaCena>, Vec<u32>) {
    // Chaves distintas, na ordem em que aparecem, e a chave de cada objeto.
    let mut chaves: Vec<(ChaveDoGrupo, usize)> = Vec::new(); // (chave, primeiro objeto)
    let mut posicao: HashMap<ChaveDoGrupo, usize> = HashMap::new();
    let por_objeto: Vec<usize> = cena
        .objetos
        .iter()
        .enumerate()
        .map(|(i, o)| {
            *posicao.entry(chave_do_grupo(o)).or_insert_with_key(|k| {
                chaves.push((k.clone(), i));
                chaves.len() - 1
            })
        })
        .collect();
    // Rótulos: os explícitos como estão; os implícitos recebem " (n)" se o rótulo já existe.
    let mut usados: HashSet<String> = chaves
        .iter()
        .filter_map(|(k, _)| match k {
            ChaveDoGrupo::Rotulo(r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    let rotulos: Vec<(String, bool)> = chaves
        .iter()
        .map(|(k, primeiro)| match k {
            ChaveDoGrupo::Rotulo(r) => (r.clone(), true),
            _ => {
                let base = rotulo_base(&cena.objetos[*primeiro]);
                let mut r = base.clone();
                let mut n = 1;
                while usados.contains(&r) {
                    n += 1;
                    r = format!("{base} ({n})");
                }
                usados.insert(r.clone());
                (r, false)
            }
        })
        .collect();
    // Ordem final das chaves: a pedida, depois as outras na ordem da cena.
    let mut ordenadas: Vec<usize> = Vec::new();
    for nome in ordem {
        if let Some(i) = rotulos.iter().position(|(r, _)| r == nome)
            && !ordenadas.contains(&i)
        {
            ordenadas.push(i);
        }
    }
    for i in 0..chaves.len() {
        if !ordenadas.contains(&i) {
            ordenadas.push(i);
        }
    }
    let mut indice_da_chave = vec![0u32; chaves.len()];
    let grupos: Vec<GrupoDaCena> = ordenadas
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            indice_da_chave[i] = n as u32 + 1;
            GrupoDaCena {
                indice: n as u32 + 1,
                nome: rotulos[i].0.clone(),
                com_papel: rotulos[i].1,
            }
        })
        .collect();
    let mut grupo_do_id = vec![0u32; cena.objetos.len() + 1];
    for (o, &k) in cena.objetos.iter().zip(&por_objeto) {
        if let Some(v) = grupo_do_id.get_mut(o.id as usize) {
            *v = indice_da_chave[k];
        }
    }
    (grupos, grupo_do_id)
}

/// Estatística de um objeto na imagem de ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Presenca {
    pixels: u64,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

fn presencas(ids: &[u32], largura: u32, altura: u32, n_objetos: usize) -> Vec<Presenca> {
    let mut v = vec![Presenca::default(); n_objetos + 1];
    for y in 0..altura {
        for x in 0..largura {
            let id = ids[(y * largura + x) as usize] as usize;
            if id == 0 || id >= v.len() {
                continue;
            }
            let p = &mut v[id];
            if p.pixels == 0 {
                *p = Presenca {
                    pixels: 1,
                    x0: x,
                    y0: y,
                    x1: x,
                    y1: y,
                };
            } else {
                p.pixels += 1;
                p.x0 = p.x0.min(x);
                p.y0 = p.y0.min(y);
                p.x1 = p.x1.max(x);
                p.y1 = p.y1.max(y);
            }
        }
    }
    v
}

fn retangulo(x0: u32, y0: u32, x1: u32, y1: u32) -> Valor {
    Valor::objeto([
        ("x", Valor::inteiro(x0)),
        ("y", Valor::inteiro(y0)),
        ("largura", Valor::inteiro(x1 - x0 + 1)),
        ("altura", Valor::inteiro(y1 - y0 + 1)),
    ])
}

fn vetor(v: [f64; 3]) -> Valor {
    Valor::lista_de_numeros(&v)
}

fn caixa_em_json(c: &Caixa3) -> Valor {
    Valor::objeto([
        ("minimo", vetor(c.min)),
        ("maximo", vetor(c.max)),
        ("largura", Valor::Numero(c.max[0] - c.min[0])),
        ("profundidade", Valor::Numero(c.max[1] - c.min[1])),
        ("altura", Valor::Numero(c.max[2] - c.min[2])),
    ])
}

fn camera_em_json(c: &CameraVista, largura: u32, altura: u32) -> Valor {
    let mut campos = vec![
        (
            "projecao".to_string(),
            Valor::texto(match c.projecao {
                Projecao::Perspectiva { .. } => "perspectiva",
                Projecao::Ortogonal { .. } => "ortogonal",
            }),
        ),
        ("posicao_mm".to_string(), vetor(c.olho)),
        ("alvo_mm".to_string(), vetor(c.alvo)),
        ("cima".to_string(), vetor(c.cima)),
    ];
    match c.projecao {
        Projecao::Perspectiva { campo_de_visao } => {
            let aspecto = f64::from(largura) / f64::from(altura);
            let vertical = campo_de_visao.to_radians();
            let horizontal = 2.0 * ((vertical / 2.0).tan() * aspecto).atan();
            campos.push((
                "campo_de_visao_vertical_graus".to_string(),
                Valor::Numero(campo_de_visao),
            ));
            campos.push((
                "campo_de_visao_horizontal_graus".to_string(),
                Valor::Numero(horizontal.to_degrees()),
            ));
        }
        Projecao::Ortogonal { altura: h } => {
            campos.push(("altura_ortogonal_mm".to_string(), Valor::Numero(h)));
        }
    }
    campos.push(("plano_proximo_mm".to_string(), Valor::Numero(c.perto)));
    campos.push(("plano_distante_mm".to_string(), Valor::Numero(c.longe)));
    Valor::Objeto(campos)
}

/// O que os passes dizem de si mesmos (o contrato de cada arquivo, em JSON).
fn passes_em_json(passo: u32, em_16_bits: bool) -> Valor {
    use super::passes::*;
    Valor::objeto([
        (
            "albedo",
            Valor::objeto([
                ("formato", Valor::texto("PNG RGB 8 bits sRGB")),
                ("vazio", Valor::lista_de_numeros(&[255.0, 255.0, 255.0])),
            ]),
        ),
        (
            "profundidade",
            Valor::objeto([
                ("formato", Valor::texto("PNG cinza 16 bits")),
                (
                    "significado",
                    Valor::texto("distância ao plano da câmera, ao longo da direção de visão"),
                ),
                (
                    "mm_por_degrau",
                    Valor::Numero(MM_POR_DEGRAU_DE_PROFUNDIDADE),
                ),
                ("vazio", Valor::inteiro(PROFUNDIDADE_VAZIA)),
                ("maximo", Valor::inteiro(PROFUNDIDADE_MAXIMA)),
            ]),
        ),
        (
            "normais",
            Valor::objeto([
                ("formato", Valor::texto("PNG RGB 8 bits")),
                (
                    "significado",
                    Valor::texto(
                        "normal geométrica no espaço da câmera: x para a direita da imagem, y para cima, z para a câmera; cor = (n + 1) / 2 * 255",
                    ),
                ),
                (
                    "vazio",
                    Valor::lista_de_numeros(&NORMAL_VAZIA.map(f64::from)),
                ),
            ]),
        ),
        (
            "ids",
            Valor::objeto([
                ("formato", Valor::texto("PNG RGB 8 bits")),
                (
                    "significado",
                    Valor::texto("id = R + 256 G + 65536 B; 0 = vazio"),
                ),
            ]),
        ),
        (
            "grupos",
            Valor::objeto([
                (
                    "formato",
                    Valor::texto(if em_16_bits {
                        "PNG cinza 16 bits"
                    } else {
                        "PNG cinza 8 bits"
                    }),
                ),
                (
                    "significado",
                    Valor::texto("cinza = indice do grupo * passo; 0 = vazio"),
                ),
                ("passo", Valor::inteiro(passo)),
            ]),
        ),
        (
            "mascara",
            Valor::objeto([
                ("formato", Valor::texto("PNG cinza 8 bits")),
                ("travado", Valor::inteiro(MASCARA_TRAVADO)),
                ("livre", Valor::inteiro(MASCARA_LIVRE)),
                ("vazio", Valor::inteiro(MASCARA_VAZIO)),
            ]),
        ),
        (
            "contornos",
            Valor::objeto([
                ("formato", Valor::texto("PNG cinza 8 bits")),
                (
                    "significado",
                    Valor::texto(
                        "255 onde o objeto ou o material muda para um vizinho (linha de 2 pixels)",
                    ),
                ),
            ]),
        ),
    ])
}

/// Pedido de [`gerar_medidas`].
pub struct EntradaMedidas<'a> {
    pub cena: &'a CenaVista,
    pub camera: &'a CameraVista,
    pub largura: u32,
    pub altura: u32,
    /// A imagem de ids (`largura × altura`).
    pub ids: &'a [u32],
    pub regras: &'a RegrasDeClasse,
    /// Grupos que vêm primeiro e nesta ordem (por exemplo, a do protótipo).
    pub ordem_dos_grupos: &'a [String],
}

/// Gera o JSON de medidas. Ver o [módulo](self).
pub fn gerar_medidas(e: &EntradaMedidas<'_>) -> Medidas {
    let (grupos, grupo_do_id) = agrupar(e.cena, e.ordem_dos_grupos);
    let passo = passo_dos_grupos(grupos.len());
    let em_16_bits = grupos_em_16_bits(grupos.len());
    let cinza_maximo = if em_16_bits {
        CINZA_MAXIMO_DOS_GRUPOS_16_BITS
    } else {
        255
    };
    let pres = presencas(e.ids, e.largura, e.altura, e.cena.objetos.len());
    let aspecto = f64::from(e.largura) / f64::from(e.altura);
    let vp = e.camera.matriz_visao_projecao(aspecto);
    let mut rasterizador = Rasterizador::novo(e.largura, e.altura);

    let mut objetos = Vec::new();
    // Por grupo: (pixels, retângulo, ids visíveis).
    let mut por_grupo: BTreeMap<u32, (u64, [u32; 4], Vec<u32>)> = BTreeMap::new();
    for o in &e.cena.objetos {
        let Some(p) = pres.get(o.id as usize).filter(|p| p.pixels > 0) else {
            continue;
        };
        let (sem_oclusao, fora) = rasterizador.cobertura(&o.malha, &vp);
        let sem_oclusao = sem_oclusao.max(p.pixels);
        let classe = e.regras.classificar(o);
        let indice = grupo_do_id.get(o.id as usize).copied().unwrap_or(0);
        let nome_grupo = indice
            .checked_sub(1)
            .and_then(|i| grupos.get(i as usize))
            .map_or_else(String::new, |g| g.nome.clone());
        let mut campos = vec![
            ("id".to_string(), Valor::inteiro(o.id)),
            ("nome".to_string(), Valor::texto(o.nome.clone())),
            ("tipo".to_string(), Valor::texto(tipo_de_objeto_na_ia(o))),
            ("classe".to_string(), Valor::texto(classe.texto())),
            ("grupo".to_string(), Valor::texto(nome_grupo)),
            ("grupo_indice".to_string(), Valor::inteiro(indice)),
            ("caixa_mm".to_string(), caixa_em_json(&o.caixa)),
        ];
        if let Some([c, l, esp]) = o.dimensoes_mm {
            campos.push((
                "peca_mm".to_string(),
                Valor::objeto([
                    ("comprimento", Valor::Numero(c)),
                    ("largura", Valor::Numero(l)),
                    ("espessura", Valor::Numero(esp)),
                ]),
            ));
        }
        campos.push(("retangulo".to_string(), retangulo(p.x0, p.y0, p.x1, p.y1)));
        campos.push((
            "pixels_visiveis".to_string(),
            Valor::inteiro(p.pixels as i64),
        ));
        campos.push((
            "pixels_sem_oclusao".to_string(),
            Valor::inteiro(sem_oclusao as i64),
        ));
        campos.push((
            "fracao_visivel".to_string(),
            Valor::Numero((p.pixels as f64 / sem_oclusao as f64).min(1.0)),
        ));
        campos.push((
            "parcialmente_fora_do_quadro".to_string(),
            Valor::Booleano(fora),
        ));
        objetos.push(Valor::Objeto(campos));

        let g = por_grupo
            .entry(indice)
            .or_insert((0, [u32::MAX, u32::MAX, 0, 0], Vec::new()));
        g.0 += p.pixels;
        g.1 = [
            g.1[0].min(p.x0),
            g.1[1].min(p.y0),
            g.1[2].max(p.x1),
            g.1[3].max(p.y1),
        ];
        g.2.push(o.id);
    }

    let mut grupos_json = Vec::new();
    for g in &grupos {
        let Some((pixels, r, ids)) = por_grupo.get(&g.indice) else {
            continue;
        };
        // Tipo e classe do grupo: o do primeiro objeto dele; medidas: as do móvel (sistema do
        // próprio móvel) ou, sem elas, a caixa do mundo de todas as peças do grupo.
        let membros: Vec<_> = e
            .cena
            .objetos
            .iter()
            .filter(|o| grupo_do_id.get(o.id as usize) == Some(&g.indice))
            .collect();
        let primeiro = membros[0];
        let tipo = tipo_do_objeto(primeiro);
        let classe: ClasseIa = e.regras.classificar(primeiro);
        let do_movel = g
            .com_papel
            .then(|| e.cena.dimensoes_dos_grupos.get(&g.nome))
            .flatten();
        let dimensoes = match do_movel {
            Some([l, p, a]) => Valor::objeto([
                ("largura", Valor::Numero(*l)),
                ("profundidade", Valor::Numero(*p)),
                ("altura", Valor::Numero(*a)),
                ("origem", Valor::texto("movel")),
            ]),
            None => {
                let c = membros
                    .iter()
                    .fold(Caixa3::VAZIA, |acc, o| acc.uniao(o.caixa));
                Valor::objeto([
                    ("largura", Valor::Numero(c.max[0] - c.min[0])),
                    ("profundidade", Valor::Numero(c.max[1] - c.min[1])),
                    ("altura", Valor::Numero(c.max[2] - c.min[2])),
                    ("origem", Valor::texto("caixa_do_mundo")),
                ])
            }
        };
        let tipo_do_grupo = match (tipo, primeiro.referencia) {
            // O modelo livre é travado (forma e material são nossos), mas não é móvel fabricado: a IA
            // não acha chapas nem medidas de móvel nele. Sai como o que não é fabricado por nós.
            (_, ReferenciaObjeto::ModeloLivre { .. }) => texto_do_tipo(TipoIa::Decoracao),
            (TipoIa::Chapa, _) => "movel",
            (t, _) => texto_do_tipo(t),
        };
        grupos_json.push(Valor::objeto([
            ("indice", Valor::inteiro(g.indice)),
            ("nome", Valor::texto(g.nome.clone())),
            ("tipo", Valor::texto(tipo_do_grupo)),
            ("classe", Valor::texto(classe.texto())),
            (
                "cinza",
                Valor::inteiro((g.indice.saturating_mul(passo)).min(cinza_maximo)),
            ),
            ("dimensoes_mm", dimensoes),
            ("retangulo", retangulo(r[0], r[1], r[2], r[3])),
            ("pixels_visiveis", Valor::inteiro(*pixels as i64)),
            (
                "objetos",
                Valor::Lista(ids.iter().map(|&i| Valor::inteiro(i)).collect()),
            ),
        ]));
    }

    // Vãos entre grupos vizinhos: calculados sobre TODOS os grupos da cena (um móvel escondido
    // atrás de outro ainda está no meio) e publicados só se os dois estão no JSON.
    let vaos_json = vaos_em_json(e.cena, &grupos, &grupo_do_id, &por_grupo);

    let raiz = Valor::objeto([
        ("formato", Valor::texto("axiordos-medidas")),
        ("versao", Valor::inteiro(VERSAO_DO_FORMATO)),
        ("unidade", Valor::texto("mm")),
        (
            "eixos_do_mundo",
            Valor::texto("X, Y no plano do piso; Z para cima"),
        ),
        (
            "imagem",
            Valor::objeto([
                ("largura", Valor::inteiro(e.largura)),
                ("altura", Valor::inteiro(e.altura)),
            ]),
        ),
        ("camera", camera_em_json(e.camera, e.largura, e.altura)),
        ("passes", passes_em_json(passo, em_16_bits)),
        ("grupos", Valor::Lista(grupos_json)),
        ("vao_maximo_mm", Valor::Numero(VAO_MAXIMO_MM)),
        ("vaos", Valor::Lista(vaos_json)),
        ("objetos", Valor::Lista(objetos)),
    ]);
    Medidas {
        texto: raiz.escrever(),
        grupos,
        grupo_do_id,
        passo_dos_grupos: passo,
        grupos_em_16_bits: em_16_bits,
    }
}

/// A lista `"vaos"` do JSON (ver [`super::vaos`] para a regra).
fn vaos_em_json(
    cena: &CenaVista,
    grupos: &[GrupoDaCena],
    grupo_do_id: &[u32],
    visiveis: &BTreeMap<u32, (u64, [u32; 4], Vec<u32>)>,
) -> Vec<Valor> {
    let mut caixas: Vec<CaixaDoGrupo> = Vec::new();
    for g in grupos {
        let membros: Vec<_> = cena
            .objetos
            .iter()
            .filter(|o| grupo_do_id.get(o.id as usize) == Some(&g.indice))
            .collect();
        let Some(primeiro) = membros.first() else {
            continue;
        };
        if tipo_do_objeto(primeiro) == crate::cena::TipoIa::Ambiente {
            continue;
        }
        let caixa = membros
            .iter()
            .fold(Caixa3::VAZIA, |acc, o| acc.uniao(o.caixa));
        // Um móvel com medidas próprias cuja caixa do mundo tem outras medidas (girado fora dos
        // múltiplos de 90 graus) só tem uma envolvente.
        let exata = match g
            .com_papel
            .then(|| cena.dimensoes_dos_grupos.get(&g.nome))
            .flatten()
        {
            Some(proprias) => {
                let mut mundo = [
                    caixa.max[0] - caixa.min[0],
                    caixa.max[1] - caixa.min[1],
                    caixa.max[2] - caixa.min[2],
                ];
                let mut proprias = *proprias;
                mundo.sort_by(f64::total_cmp);
                proprias.sort_by(f64::total_cmp);
                mundo
                    .iter()
                    .zip(&proprias)
                    .all(|(a, b)| (a - b).abs() <= 1.0)
            }
            None => true,
        };
        caixas.push(CaixaDoGrupo {
            indice: g.indice,
            caixa,
            exata,
        });
    }
    let nome = |indice: u32| {
        grupos
            .get(indice as usize - 1)
            .map_or_else(String::new, |g| g.nome.clone())
    };
    calcular_vaos(&caixas)
        .into_iter()
        .filter(|v| visiveis.contains_key(&v.grupo_a) && visiveis.contains_key(&v.grupo_b))
        .map(|v| {
            Valor::objeto([
                ("tipo", Valor::texto(v.tipo.texto())),
                ("eixo", Valor::texto(v.nome_do_eixo())),
                ("grupo_a", Valor::inteiro(v.grupo_a)),
                ("grupo_b", Valor::inteiro(v.grupo_b)),
                ("nome_a", Valor::texto(nome(v.grupo_a))),
                ("nome_b", Valor::texto(nome(v.grupo_b))),
                ("vao_mm", Valor::Numero(v.vao_mm)),
                ("inicio_mm", Valor::Numero(v.inicio_mm)),
                ("fim_mm", Valor::Numero(v.fim_mm)),
                ("aproximado", Valor::Booleano(v.aproximado)),
            ])
        })
        .collect()
}

/// Rasteriza na CPU, sem teste de profundidade, para contar os pixels que um objeto cobriria se
/// nada o escondesse. Reaproveita o conjunto de bits entre objetos.
struct Rasterizador {
    largura: u32,
    altura: u32,
    bits: Vec<u64>,
}

impl Rasterizador {
    fn novo(largura: u32, altura: u32) -> Self {
        let n = (largura as usize * altura as usize).div_ceil(64);
        Rasterizador {
            largura,
            altura,
            bits: vec![0; n],
        }
    }

    /// (pixels cobertos dentro do quadro, o objeto passa do quadro ou do plano próximo).
    fn cobertura(&mut self, malha: &MalhaMundo, vp: &Mat4) -> (u64, bool) {
        let (l, a) = (f64::from(self.largura), f64::from(self.altura));
        let mut fora = false;
        let (mut min_y, mut max_y) = (u32::MAX, 0u32);
        for t in &malha.triangulos {
            let clip = t.map(|i| {
                malha
                    .posicoes
                    .get(i as usize)
                    .map_or([0.0; 4], |&p| recortar(vp, p))
            });
            let poligono = recortar_poligono(&clip);
            if poligono.len() < 3 {
                // Atrás da câmera ou além do plano distante.
                fora = true;
                continue;
            }
            if poligono.len() != 3 || clip.iter().any(|c| c[2] < 0.0 || c[2] > c[3]) {
                fora = true;
            }
            let px: Vec<[f64; 2]> = poligono
                .iter()
                .map(|c| [(c[0] / c[3] * 0.5 + 0.5) * l, (0.5 - c[1] / c[3] * 0.5) * a])
                .collect();
            if px
                .iter()
                .any(|p| p[0] < 0.0 || p[0] > l || p[1] < 0.0 || p[1] > a)
            {
                fora = true;
            }
            for k in 1..px.len() - 1 {
                let (y0, y1) = self.preencher(px[0], px[k], px[k + 1]);
                if y0 <= y1 {
                    min_y = min_y.min(y0);
                    max_y = max_y.max(y1);
                }
            }
        }
        if min_y > max_y {
            return (0, fora);
        }
        // Conta e limpa só as linhas tocadas.
        let (i0, i1) = (
            (min_y as usize * self.largura as usize) / 64,
            (((max_y as usize + 1) * self.largura as usize).div_ceil(64)).min(self.bits.len()),
        );
        let n = self.bits[i0..i1]
            .iter()
            .map(|w| u64::from(w.count_ones()))
            .sum();
        self.bits[i0..i1].fill(0);
        (n, fora)
    }

    /// Marca os pixels cujo centro cai no triângulo; devolve as linhas (y mínimo, y máximo)
    /// tocadas (`min > max` se nenhuma).
    fn preencher(&mut self, a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> (u32, u32) {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 || !area.is_finite() {
            return (1, 0);
        }
        let x_min = a[0].min(b[0]).min(c[0]).floor().max(0.0);
        let x_max = a[0].max(b[0]).max(c[0]).ceil().min(f64::from(self.largura));
        let y_min = a[1].min(b[1]).min(c[1]).floor().max(0.0);
        let y_max = a[1].max(b[1]).max(c[1]).ceil().min(f64::from(self.altura));
        if x_min >= x_max || y_min >= y_max {
            return (1, 0);
        }
        let borda = |p: [f64; 2], q: [f64; 2], x: f64, y: f64| {
            (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
        };
        let (mut menor, mut maior) = (u32::MAX, 0u32);
        for y in y_min as u32..y_max as u32 {
            let cy = f64::from(y) + 0.5;
            for x in x_min as u32..x_max as u32 {
                let cx = f64::from(x) + 0.5;
                let w0 = borda(b, c, cx, cy) / area;
                let w1 = borda(c, a, cx, cy) / area;
                let w2 = borda(a, b, cx, cy) / area;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let i = y as usize * self.largura as usize + x as usize;
                    self.bits[i / 64] |= 1 << (i % 64);
                    menor = menor.min(y);
                    maior = maior.max(y);
                }
            }
        }
        (menor, maior)
    }
}

/// Recorta um triângulo em coordenadas de recorte pelos planos próximo (`z >= 0`) e distante
/// (`z <= w`), Sutherland-Hodgman. Devolve de 0 a 5 vértices.
fn recortar_poligono(t: &[[f64; 4]; 3]) -> Vec<[f64; 4]> {
    let mut p: Vec<[f64; 4]> = t.to_vec();
    for plano in 0..2 {
        let dist = |v: &[f64; 4]| if plano == 0 { v[2] } else { v[3] - v[2] };
        let mut saida = Vec::with_capacity(p.len() + 1);
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let (da, db) = (dist(&a), dist(&b));
            if da >= 0.0 {
                saida.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let k = da / (da - db);
                saida.push([
                    a[0] + (b[0] - a[0]) * k,
                    a[1] + (b[1] - a[1]) * k,
                    a[2] + (b[2] - a[2]) * k,
                    a[3] + (b[3] - a[3]) * k,
                ]);
            }
        }
        p = saida;
        if p.is_empty() {
            break;
        }
    }
    // Sem w positivo não há projeção.
    if p.iter().any(|v| v[3] <= 1e-9) {
        return Vec::new();
    }
    p
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{PapelIa, ReferenciaObjeto, TipoIa};
    use modelo::{Id, Transformacao};

    fn camera() -> CameraVista {
        CameraVista {
            olho: [0.0, -3000.0, 500.0],
            alvo: [0.0, 0.0, 500.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 50.0,
            },
            perto: 100.0,
            longe: 20_000.0,
        }
    }

    fn cena_de_duas_caixas() -> CenaVista {
        let mut c = CenaVista::vazia();
        let a = c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "Caixa A".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-600.0, -300.0, 0.0),
                600.0,
                600.0,
                800.0,
                [200, 0, 0, 255],
            ),
        );
        let b = c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "Caixa B".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(100.0, 200.0, 0.0),
                500.0,
                500.0,
                500.0,
                [0, 200, 0, 255],
            ),
        );
        c.definir_papel(
            a,
            PapelIa {
                grupo: "Móvel X".into(),
                tipo: TipoIa::Chapa,
            },
        );
        c.definir_dimensoes(a, [600.0, 600.0, 800.0]);
        c.dimensoes_dos_grupos
            .insert("Móvel X".into(), [600.0, 600.0, 800.0]);
        let _ = b;
        c
    }

    /// Uma imagem de ids "desenhada" na CPU com o mesmo rasterizador.
    fn ids_de_teste(c: &CenaVista, cam: &CameraVista, l: u32, a: u32) -> Vec<u32> {
        let vp = cam.matriz_visao_projecao(f64::from(l) / f64::from(a));
        let mut r = Rasterizador::novo(l, a);
        // Mapa pixel -> id mais perto: força bruta por objeto na ordem (o B está atrás do A só
        // se for pintado antes; aqui os dois não se tapam).
        let mut ids = vec![0u32; (l * a) as usize];
        for o in &c.objetos {
            let (n, _) = r.cobertura(&o.malha, &vp);
            assert!(n > 0);
            // Reconstrói por centro de pixel (mesmo teste do rasterizador).
            for y in 0..a {
                for x in 0..l {
                    let dentro = o.malha.triangulos.iter().any(|t| {
                        let cl = t.map(|i| recortar(&vp, o.malha.posicoes[i as usize]));
                        let poly = recortar_poligono(&cl);
                        if poly.len() < 3 {
                            return false;
                        }
                        let px: Vec<[f64; 2]> = poly
                            .iter()
                            .map(|c| {
                                [
                                    (c[0] / c[3] * 0.5 + 0.5) * f64::from(l),
                                    (0.5 - c[1] / c[3] * 0.5) * f64::from(a),
                                ]
                            })
                            .collect();
                        (1..px.len() - 1).any(|k| {
                            ponto_no_triangulo(
                                px[0],
                                px[k],
                                px[k + 1],
                                f64::from(x) + 0.5,
                                f64::from(y) + 0.5,
                            )
                        })
                    });
                    if dentro {
                        ids[(y * l + x) as usize] = o.id;
                    }
                }
            }
        }
        ids
    }

    fn ponto_no_triangulo(a: [f64; 2], b: [f64; 2], c: [f64; 2], x: f64, y: f64) -> bool {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let e = |p: [f64; 2], q: [f64; 2]| {
            ((q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])) / area
        };
        e(b, c) >= 0.0 && e(c, a) >= 0.0 && e(a, b) >= 0.0
    }

    #[test]
    fn json_traz_camera_objetos_grupos_e_medidas() {
        let cena = cena_de_duas_caixas();
        let cam = camera();
        let (l, a) = (160, 90);
        let ids = ids_de_teste(&cena, &cam, l, a);
        let m = gerar_medidas(&EntradaMedidas {
            cena: &cena,
            camera: &cam,
            largura: l,
            altura: a,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).expect("JSON válido");
        assert_eq!(
            j.chave("formato").unwrap().como_texto(),
            Some("axiordos-medidas")
        );
        assert_eq!(j.chave("versao").unwrap().como_numero(), Some(1.0));
        let cam_j = j.chave("camera").unwrap();
        assert_eq!(
            cam_j.chave("projecao").unwrap().como_texto(),
            Some("perspectiva")
        );
        assert_eq!(
            cam_j
                .chave("campo_de_visao_vertical_graus")
                .unwrap()
                .como_numero(),
            Some(50.0)
        );
        let objetos = j.chave("objetos").unwrap().como_lista().unwrap();
        assert_eq!(objetos.len(), 2);
        let o = &objetos[0];
        assert_eq!(o.chave("id").unwrap().como_numero(), Some(1.0));
        // A caixa A é "Chapa" de grupo "Móvel X": travada, com as medidas reais.
        assert_eq!(o.chave("tipo").unwrap().como_texto(), Some("chapa"));
        assert_eq!(o.chave("classe").unwrap().como_texto(), Some("travado"));
        let caixa = o.chave("caixa_mm").unwrap();
        assert_eq!(caixa.chave("largura").unwrap().como_numero(), Some(600.0));
        assert_eq!(caixa.chave("altura").unwrap().como_numero(), Some(800.0));
        assert_eq!(
            o.chave("peca_mm")
                .unwrap()
                .chave("espessura")
                .unwrap()
                .como_numero(),
            Some(800.0)
        );
        // A caixa B é decoração, livre, sem medidas de peça.
        let b = &objetos[1];
        assert_eq!(b.chave("tipo").unwrap().como_texto(), Some("decoracao"));
        assert_eq!(b.chave("classe").unwrap().como_texto(), Some("livre"));
        assert!(b.chave("peca_mm").is_none());
        // Os dois estão inteiros à vista, sem se tapar.
        for o in objetos {
            let f = o.chave("fracao_visivel").unwrap().como_numero().unwrap();
            assert!(f > 0.99, "{f}");
            assert_eq!(
                o.chave("parcialmente_fora_do_quadro").unwrap(),
                &Valor::Booleano(false)
            );
        }
        // Grupos: o móvel X (com medidas do móvel) e a decoração (caixa do mundo).
        let grupos = j.chave("grupos").unwrap().como_lista().unwrap();
        assert_eq!(grupos.len(), 2);
        assert_eq!(
            grupos[0].chave("nome").unwrap().como_texto(),
            Some("Móvel X")
        );
        assert_eq!(grupos[0].chave("tipo").unwrap().como_texto(), Some("movel"));
        assert_eq!(
            grupos[0]
                .chave("dimensoes_mm")
                .unwrap()
                .chave("origem")
                .unwrap()
                .como_texto(),
            Some("movel")
        );
        assert_eq!(
            grupos[1]
                .chave("dimensoes_mm")
                .unwrap()
                .chave("origem")
                .unwrap()
                .como_texto(),
            Some("caixa_do_mundo")
        );
        assert_eq!(m.grupo_do_id, [0, 1, 2]);
        assert_eq!(m.passo_dos_grupos, 20);
        // Determinismo: o mesmo texto de novo.
        let de_novo = gerar_medidas(&EntradaMedidas {
            cena: &cena,
            camera: &cam,
            largura: l,
            altura: a,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        assert_eq!(de_novo.texto, m.texto);
    }

    /// Os vãos só saem entre grupos VISÍVEIS (que estão no JSON), mas um grupo escondido ainda
    /// ocupa o lugar dele: o grupo B, que nenhum pixel mostra, não dá vão com A nem com C, e
    /// também impede o vão A-C (há um móvel entre eles). Só o vão C-D, os dois visíveis, sai.
    #[test]
    fn grupo_escondido_nao_sai_nos_vaos_mas_ainda_bloqueia() {
        let mut cena = CenaVista::vazia();
        for (nome, x) in [("A", 0.0), ("B", 800.0), ("C", 1400.0), ("D", 2100.0)] {
            cena.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                nome.into(),
                MalhaMundo::caixa_orientada(
                    &Transformacao::translacao(x, 0.0, 0.0),
                    600.0,
                    500.0,
                    800.0,
                    [200, 0, 0, 255],
                ),
            );
        }
        // Só A, C e D aparecem na imagem de ids; o B (id 2) está escondido.
        let (l, a) = (160u32, 90u32);
        let mut ids = vec![0u32; (l * a) as usize];
        for (id, x0) in [(1u32, 10u32), (3, 40), (4, 70)] {
            for y in 30..50 {
                for x in x0..x0 + 20 {
                    ids[(y * l + x) as usize] = id;
                }
            }
        }
        let m = gerar_medidas(&EntradaMedidas {
            cena: &cena,
            camera: &camera(),
            largura: l,
            altura: a,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let nomes: Vec<&str> = j
            .chave("grupos")
            .unwrap()
            .como_lista()
            .unwrap()
            .iter()
            .map(|g| g.chave("nome").unwrap().como_texto().unwrap())
            .collect();
        assert_eq!(nomes, ["A", "C", "D"], "o escondido não está no JSON");
        let vaos: Vec<(String, String, f64)> = j
            .chave("vaos")
            .unwrap()
            .como_lista()
            .unwrap()
            .iter()
            .map(|v| {
                (
                    v.chave("nome_a").unwrap().como_texto().unwrap().to_string(),
                    v.chave("nome_b").unwrap().como_texto().unwrap().to_string(),
                    v.chave("vao_mm").unwrap().como_numero().unwrap(),
                )
            })
            .collect();
        assert_eq!(vaos, [("C".to_string(), "D".to_string(), 100.0)]);
    }

    /// O retângulo de cada objeto e de cada grupo é, valor por valor, a caixa dos pixels dele na
    /// imagem de ids (inclusiva: largura = x1 - x0 + 1).
    #[test]
    fn o_retangulo_e_a_caixa_exata_dos_pixels_do_id() {
        let cena = cena_de_duas_caixas();
        let cam = camera();
        let (l, a) = (160u32, 90u32);
        let ids = ids_de_teste(&cena, &cam, l, a);
        let m = gerar_medidas(&EntradaMedidas {
            cena: &cena,
            camera: &cam,
            largura: l,
            altura: a,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let esperado = |id: u32| {
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
            for (i, &v) in ids.iter().enumerate() {
                if v == id {
                    let (x, y) = (i as u32 % l, i as u32 / l);
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
            }
            [
                f64::from(x0),
                f64::from(y0),
                f64::from(x1 - x0 + 1),
                f64::from(y1 - y0 + 1),
            ]
        };
        let lido = |r: &Valor| {
            ["x", "y", "largura", "altura"].map(|k| r.chave(k).unwrap().como_numero().unwrap())
        };
        let objetos = j.chave("objetos").unwrap().como_lista().unwrap();
        for (o, id) in objetos.iter().zip([1u32, 2]) {
            assert_eq!(
                lido(o.chave("retangulo").unwrap()),
                esperado(id),
                "objeto {id}"
            );
        }
        // Cada grupo tem um objeto só: o retângulo do grupo é o do objeto.
        let grupos = j.chave("grupos").unwrap().como_lista().unwrap();
        for (g, id) in grupos.iter().zip([1u32, 2]) {
            assert_eq!(
                lido(g.chave("retangulo").unwrap()),
                esperado(id),
                "grupo {id}"
            );
        }
    }

    /// A câmera ortogonal: `"projecao": "ortogonal"` (a palavra do `Projecao::Ortogonal`),
    /// `altura_ortogonal_mm` no lugar dos campos de visão, e os planos.
    #[test]
    fn camera_ortogonal_diz_ortogonal_e_a_altura_em_mm() {
        let cam = CameraVista {
            projecao: Projecao::Ortogonal { altura: 3200.0 },
            ..camera()
        };
        let j = super::super::json::analisar(&camera_em_json(&cam, 1920, 1080).escrever()).unwrap();
        assert_eq!(j.chave("projecao").unwrap().como_texto(), Some("ortogonal"));
        assert_eq!(
            j.chave("altura_ortogonal_mm").unwrap().como_numero(),
            Some(3200.0)
        );
        assert!(j.chave("campo_de_visao_vertical_graus").is_none());
        assert!(j.chave("campo_de_visao_horizontal_graus").is_none());
        assert_eq!(
            j.chave("plano_proximo_mm").unwrap().como_numero(),
            Some(100.0)
        );
        // A perspectiva é o oposto.
        let p = super::super::json::analisar(&camera_em_json(&camera(), 1920, 1080).escrever())
            .unwrap();
        assert_eq!(
            p.chave("projecao").unwrap().como_texto(),
            Some("perspectiva")
        );
        assert!(p.chave("altura_ortogonal_mm").is_none());
        let h = p
            .chave("campo_de_visao_horizontal_graus")
            .unwrap()
            .como_numero()
            .unwrap();
        assert!((h - 79.317).abs() < 0.01, "{h}"); // 2 atan(tan(25 graus) 16/9)
    }

    #[test]
    fn objeto_escondido_ou_fora_do_quadro_tem_fracao_menor() {
        let cena = cena_de_duas_caixas();
        let cam = camera();
        let (l, a) = (160, 90);
        let mut ids = ids_de_teste(&cena, &cam, l, a);
        // Esconde a metade esquerda da caixa A: troca os pixels dela da primeira metade por 0.
        let centro = ids
            .iter()
            .enumerate()
            .filter(|(_, v)| **v == 1)
            .map(|(i, _)| i as u32 % l)
            .fold((u32::MAX, 0), |(a, b), x| (a.min(x), b.max(x)));
        let meio = (centro.0 + centro.1) / 2;
        for (i, v) in ids.iter_mut().enumerate() {
            if *v == 1 && (i as u32 % l) < meio {
                *v = 0;
            }
        }
        let m = gerar_medidas(&EntradaMedidas {
            cena: &cena,
            camera: &cam,
            largura: l,
            altura: a,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let o = &j.chave("objetos").unwrap().como_lista().unwrap()[0];
        let f = o.chave("fracao_visivel").unwrap().como_numero().unwrap();
        assert!((0.3..0.7).contains(&f), "{f}");
        // Câmera tão perto que a caixa A passa do quadro.
        let perto = CameraVista {
            olho: [0.0, -900.0, 400.0],
            alvo: [0.0, 0.0, 400.0],
            ..cam
        };
        let ids_perto = vec![1u32; (l * a) as usize];
        let m = gerar_medidas(&EntradaMedidas {
            cena: &cena,
            camera: &perto,
            largura: l,
            altura: a,
            ids: &ids_perto,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let o = &j.chave("objetos").unwrap().como_lista().unwrap()[0];
        assert_eq!(
            o.chave("parcialmente_fora_do_quadro").unwrap(),
            &Valor::Booleano(true)
        );
    }

    #[test]
    fn a_ordem_dos_grupos_vale_e_os_indices_sao_estaveis() {
        let cena = cena_de_duas_caixas();
        let ordem = vec!["Caixa B".to_string(), "Inexistente".to_string()];
        let (grupos, grupo_do_id) = agrupar(&cena, &ordem);
        assert_eq!(grupos[0].nome, "Caixa B");
        assert_eq!(grupos[0].indice, 1);
        assert_eq!(grupos[1].nome, "Móvel X");
        assert_eq!(grupo_do_id, [0, 2, 1]);
    }

    fn caixa_em(x: f64, l: f64, p: f64, a: f64) -> MalhaMundo {
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(x, 0.0, 0.0),
            l,
            p,
            a,
            [90, 90, 200, 255],
        )
    }

    fn decoracao(c: &mut CenaVista, nome: &str, malha: MalhaMundo) -> u32 {
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            malha,
        )
    }

    /// Duas decorações com o mesmo nome (duas cadeiras) são dois grupos, cada um com a medida da
    /// sua caixa, e não um grupo de largura 4050.
    #[test]
    fn duas_decoracoes_homonimas_sao_dois_grupos_com_a_medida_de_cada_uma() {
        let mut c = CenaVista::vazia();
        let a = decoracao(&mut c, "Cadeira", caixa_em(-700.0, 450.0, 450.0, 900.0));
        let b = decoracao(&mut c, "Cadeira", caixa_em(2900.0, 450.0, 450.0, 900.0));
        let (grupos, grupo_do_id) = agrupar(&c, &[]);
        let nomes: Vec<_> = grupos.iter().map(|g| g.nome.as_str()).collect();
        assert_eq!(nomes, ["Cadeira", "Cadeira (2)"]);
        assert_eq!(grupo_do_id, [0, 1, 2]);
        assert_ne!(grupo_do_id[a as usize], grupo_do_id[b as usize]);

        let cam = CameraVista {
            olho: [1100.0, -6000.0, 800.0],
            alvo: [1100.0, 0.0, 450.0],
            ..camera()
        };
        let ids = ids_de_teste(&c, &cam, 160, 90);
        let m = gerar_medidas(&EntradaMedidas {
            cena: &c,
            camera: &cam,
            largura: 160,
            altura: 90,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let gs = j.chave("grupos").unwrap().como_lista().unwrap();
        assert_eq!(gs.len(), 2);
        for g in gs {
            let d = g.chave("dimensoes_mm").unwrap();
            let n = |k| d.chave(k).unwrap().como_numero().unwrap();
            assert_eq!(
                (n("largura"), n("profundidade"), n("altura")),
                (450.0, 450.0, 900.0)
            );
            assert_eq!(g.chave("objetos").unwrap().como_lista().unwrap().len(), 1);
        }
    }

    /// Uma decoração com o nome de um móvel não entra no grupo do móvel: não herda o tipo, a
    /// classe nem as medidas dele, e fica de fora do retângulo dele.
    #[test]
    fn decoracao_com_nome_de_movel_nao_entra_no_grupo_dele() {
        let mut c = CenaVista::vazia();
        let peca = decoracao(&mut c, "Lateral", caixa_em(0.0, 600.0, 500.0, 800.0));
        c.definir_papel(
            peca,
            PapelIa {
                grupo: "Balcão".into(),
                tipo: TipoIa::Chapa,
            },
        );
        c.definir_dimensoes(peca, [800.0, 500.0, 600.0]);
        c.dimensoes_dos_grupos
            .insert("Balcão".into(), [600.0, 500.0, 800.0]);
        // A decoração (sem papel) chamada "Balcão", e uma com papel de decoração de mesmo rótulo
        // que o móvel.
        let sem_papel = decoracao(&mut c, "Balcão", caixa_em(1500.0, 300.0, 300.0, 300.0));
        let (grupos, grupo_do_id) = agrupar(&c, &[]);
        let nomes: Vec<_> = grupos.iter().map(|g| g.nome.as_str()).collect();
        assert_eq!(nomes, ["Balcão", "Balcão (2)"]);
        assert!(grupos[0].com_papel && !grupos[1].com_papel);
        assert_ne!(grupo_do_id[peca as usize], grupo_do_id[sem_papel as usize]);

        let cam = CameraVista {
            olho: [800.0, -5000.0, 600.0],
            alvo: [800.0, 0.0, 300.0],
            ..camera()
        };
        let ids = ids_de_teste(&c, &cam, 160, 90);
        let m = gerar_medidas(&EntradaMedidas {
            cena: &c,
            camera: &cam,
            largura: 160,
            altura: 90,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let gs = j.chave("grupos").unwrap().como_lista().unwrap();
        let (movel, deco) = (&gs[0], &gs[1]);
        assert_eq!(movel.chave("tipo").unwrap().como_texto(), Some("movel"));
        assert_eq!(movel.chave("classe").unwrap().como_texto(), Some("travado"));
        assert_eq!(
            movel.chave("objetos").unwrap().como_lista().unwrap().len(),
            1
        );
        let d = movel.chave("dimensoes_mm").unwrap();
        assert_eq!(d.chave("origem").unwrap().como_texto(), Some("movel"));
        // Medidas diferentes nos três eixos: pega a troca de largura, profundidade e altura.
        assert_eq!(d.chave("largura").unwrap().como_numero(), Some(600.0));
        assert_eq!(d.chave("profundidade").unwrap().como_numero(), Some(500.0));
        assert_eq!(d.chave("altura").unwrap().como_numero(), Some(800.0));
        assert_eq!(deco.chave("nome").unwrap().como_texto(), Some("Balcão (2)"));
        assert_eq!(deco.chave("tipo").unwrap().como_texto(), Some("decoracao"));
        assert_eq!(deco.chave("classe").unwrap().como_texto(), Some("livre"));
        let d = deco.chave("dimensoes_mm").unwrap();
        assert_eq!(
            d.chave("origem").unwrap().como_texto(),
            Some("caixa_do_mundo")
        );
        assert_eq!(d.chave("largura").unwrap().como_numero(), Some(300.0));
        // O retângulo do móvel não inclui o da decoração.
        let rm = movel.chave("retangulo").unwrap();
        let rd = deco.chave("retangulo").unwrap();
        let x = |r: &Valor, k| r.chave(k).unwrap().como_numero().unwrap();
        assert!(x(rm, "x") + x(rm, "largura") <= x(rd, "x"));
    }

    /// Chapas sem papel: um grupo por móvel (nunca um grupo "Móvel" único para móveis diferentes).
    #[test]
    fn chapas_sem_papel_agrupam_por_movel() {
        let mut c = CenaVista::vazia();
        let (m1, m2) = (Id::novo(), Id::novo());
        for (i, movel) in [m1, m1, m2].into_iter().enumerate() {
            c.adicionar(
                ReferenciaObjeto::Chapa {
                    chapa: Id::novo(),
                    movel,
                },
                format!("Peça {i}"),
                caixa_em(i as f64 * 700.0, 600.0, 500.0, 800.0),
            );
        }
        let (grupos, grupo_do_id) = agrupar(&c, &[]);
        let nomes: Vec<_> = grupos.iter().map(|g| g.nome.as_str()).collect();
        assert_eq!(nomes, ["Móvel", "Móvel (2)"]);
        assert_eq!(grupo_do_id, [0, 1, 1, 2]);
    }

    #[test]
    fn cobertura_recorta_pelo_plano_proximo_sem_panico() {
        // Uma parede enorme que passa por trás da câmera.
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "Piso".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-10_000.0, -10_000.0, -50.0),
                20_000.0,
                20_000.0,
                50.0,
                [100, 100, 100, 255],
            ),
        );
        let cam = camera();
        let vp = cam.matriz_visao_projecao(16.0 / 9.0);
        let mut r = Rasterizador::novo(160, 90);
        let (n, fora) = r.cobertura(&c.objetos[0].malha, &vp);
        assert!(fora);
        // O piso cobre a metade de baixo do quadro, no mínimo.
        assert!(n > 160 * 30, "{n}");
        // O conjunto de bits é limpo: a segunda contagem dá o mesmo.
        assert_eq!(r.cobertura(&c.objetos[0].malha, &vp).0, n);
    }

    /// O modelo livre tem papel de trava (classe `travado`), mas não é móvel fabricado: no JSON o grupo e
    /// o objeto saem como `decoracao`, sem as medidas de móvel (a origem é a caixa do mundo) e sem `movel`
    /// nem `chapa`, que fariam a IA procurar chapas e ferragens que ele não tem.
    #[test]
    fn modelo_livre_nao_sai_como_movel_nem_chapa_no_json() {
        let mut c = CenaVista::vazia();
        let caixa = c.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            "Modelo livre".into(),
            caixa_em(0.0, 600.0, 600.0, 600.0),
        );
        c.definir_papel(
            caixa,
            PapelIa {
                grupo: "Modelo livre".into(),
                tipo: TipoIa::Chapa,
            },
        );
        let cam = CameraVista {
            olho: [300.0, -5000.0, 300.0],
            alvo: [300.0, 0.0, 300.0],
            ..camera()
        };
        let ids = ids_de_teste(&c, &cam, 160, 90);
        let m = gerar_medidas(&EntradaMedidas {
            cena: &c,
            camera: &cam,
            largura: 160,
            altura: 90,
            ids: &ids,
            regras: &RegrasDeClasse::default(),
            ordem_dos_grupos: &[],
        });
        let j = super::super::json::analisar(&m.texto).unwrap();
        let grupo = &j.chave("grupos").unwrap().como_lista().unwrap()[0];
        assert_eq!(grupo.chave("tipo").unwrap().como_texto(), Some("decoracao"));
        assert_eq!(grupo.chave("classe").unwrap().como_texto(), Some("travado"));
        let d = grupo.chave("dimensoes_mm").unwrap();
        assert_eq!(
            d.chave("origem").unwrap().como_texto(),
            Some("caixa_do_mundo")
        );
        assert_eq!(d.chave("largura").unwrap().como_numero(), Some(600.0));
        let objeto = &j.chave("objetos").unwrap().como_lista().unwrap()[0];
        assert_eq!(
            objeto.chave("tipo").unwrap().como_texto(),
            Some("decoracao")
        );
        assert_eq!(
            objeto.chave("classe").unwrap().como_texto(),
            Some("travado")
        );
        assert!(!m.texto.contains("\"chapa\"") && !m.texto.contains("\"movel\""));
    }
}
