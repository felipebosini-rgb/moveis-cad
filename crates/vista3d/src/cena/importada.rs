//! A cena importada: a matriz do arquivo, as partes ocultas e em quarentena, a malha da decoração e os
//! grupos de cópias internas.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use importador::Cena as CenaImportada;
use modelo::{
    Id, ImpressaoDaParte, ObjetoLivre, ObjetoMalha, ParteDaMalha, Projeto, Recurso, Transformacao,
};

use crate::matematica::{Caixa3, Mat4, V3, cruz, dot, transformar_ponto};
use crate::realista::texturas::{ImagemDoCatalogo, TexturaCena};

use super::malha::{MalhaMundo, MontadorDeMalha};
use super::materiais::{ChavesDasTexturas, chave_da_imagem};
use super::tipos::{
    Aparencia, GrupoInterno, IdAparencia, RUGOSIDADE_PADRAO_DECORACAO, ReferenciaObjeto,
};
use super::{CenaVista, PecaDoObjeto};

/// Matriz que leva um ponto do espaço do arquivo importado (em unidades do arquivo, com o
/// eixo "para cima" do arquivo) para milímetros com Z para cima, **sem** a posição do objeto.
fn matriz_de_unidade_e_eixo(importada: &CenaImportada) -> Mat4 {
    let s = importada.mm_por_unidade;
    use importador::cena::Eixo;
    // Colunas: imagens de X, Y, Z do arquivo.
    let (ex, ey, ez): (V3, V3, V3) = match importada.eixo_para_cima {
        Eixo::Z => ([s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]),
        // Y para cima (glTF): (x, y, z) -> (x, -z, y).
        Eixo::Y => ([s, 0.0, 0.0], [0.0, 0.0, s], [0.0, -s, 0.0]),
        // X para cima: (x, y, z) -> (y, z, x).
        Eixo::X => ([0.0, 0.0, s], [s, 0.0, 0.0], [0.0, s, 0.0]),
    };
    [
        ex[0], ex[1], ex[2], 0.0, ey[0], ey[1], ey[2], 0.0, ez[0], ez[1], ez[2], 0.0, 0.0, 0.0,
        0.0, 1.0,
    ]
}

/// A rotação (3x3, por linhas, determinante +1) que leva as direções do espaço do arquivo,
/// em que o eixo "para cima" pode ser Y ou X, às do mundo (Z para cima). As medidas das
/// candidatas a chapa do importador ficam em mm **no espaço do arquivo**, depois da matriz
/// global do nó; esta rotação as leva ao mundo.
pub fn rotacao_do_eixo_para_cima(importada: &CenaImportada) -> [[f64; 3]; 3] {
    let m = matriz_de_unidade_e_eixo(importada);
    let s = importada.mm_por_unidade;
    // `m` é coluna-maior, com a unidade embutida: divide por ela para ficar só a rotação.
    let c = |linha: usize, coluna: usize| m[coluna * 4 + linha] / s;
    [
        [c(0, 0), c(0, 1), c(0, 2)],
        [c(1, 0), c(1, 1), c(1, 2)],
        [c(2, 0), c(2, 1), c(2, 2)],
    ]
}

/// A caixa P99 do laudo (mm, no espaço **do arquivo**, com o eixo "para cima" do arquivo; num glTF,
/// Y) levada ao espaço da vista (mm, Z para cima), que é o da malha da decoração sem a posição do
/// objeto. Os oito cantos giram pela mesma rotação de [`rotacao_do_eixo_para_cima`] e a caixa é a
/// envolvente deles. Com o eixo Z, a caixa não muda.
pub fn caixa_p99_no_espaco_da_vista(importada: &CenaImportada, caixa: [f64; 6]) -> [f64; 6] {
    let r = rotacao_do_eixo_para_cima(importada);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for canto in 0..8usize {
        let p = [
            if canto & 1 == 0 { caixa[0] } else { caixa[3] },
            if canto & 2 == 0 { caixa[1] } else { caixa[4] },
            if canto & 4 == 0 { caixa[2] } else { caixa[5] },
        ];
        for (i, linha) in r.iter().enumerate() {
            let q = linha[0] * p[0] + linha[1] * p[1] + linha[2] * p[2];
            min[i] = min[i].min(q);
            max[i] = max[i].max(q);
        }
    }
    [min[0], min[1], min[2], max[0], max[1], max[2]]
}

/// A cena de **um** objeto importado, sozinho, pronta para o renderizador: a mesma montagem das decorações
/// do projeto (cor, material com vidro e textura de cor base), sem projeto. Usada pela miniatura do acervo
/// ([`crate::miniatura`]). Vazia se o modelo não tem triângulos.
pub fn cena_vista_de_importada(importada: &CenaImportada) -> CenaVista {
    // ATENÇÃO: a montagem de material abaixo é uma CÓPIA da de `montar_com_cache` (decorações do projeto).
    // As duas têm de decidir igual (cor, vidro, rugosidade, textura de cor). O teste
    // `tests/decoracao_importada_igual_ao_projeto.rs` compara as duas; mude as duas juntas.
    let mut cena = CenaVista::vazia();
    let recurso: Id<Recurso> = Id::novo();
    let mut chaves: ChavesDasTexturas = HashMap::new();
    let mut texturas_do_modelo: HashMap<usize, u32> = HashMap::new();
    let mut por_cor: HashMap<(Option<usize>, Option<usize>), IdAparencia> = HashMap::new();
    let (malha, _) = malha_da_decoracao(
        importada,
        &Transformacao::identidade(),
        &[],
        &mut |material, cor, com_uv| {
            let textura = if com_uv {
                material
                    .and_then(|i| importada.materiais.get(i))
                    .and_then(|m| m.textura_cor_base)
                    .filter(|&t| importada.texturas.get(t).is_some_and(|t| t.bytes.is_some()))
            } else {
                None
            };
            let id = *por_cor.entry((material, textura)).or_insert_with(|| {
                let mat_importado = material.and_then(|i| importada.materiais.get(i));
                let nome = mat_importado
                    .and_then(|m| m.nome.as_deref())
                    .unwrap_or("Decoração");
                let mut aparencia = if let Some(mat) = mat_importado.filter(|m| m.vidro) {
                    let transparencia = if mat.opacidade < 0.99 {
                        (1.0 - mat.opacidade.clamp(0.0, 1.0) as f32).clamp(0.15, 0.95)
                    } else {
                        0.85
                    };
                    let mut a = Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], 0.05, 0.0);
                    a.cor_base[3] = cor[3];
                    a.transparencia = transparencia;
                    a
                } else {
                    Aparencia::opaca(
                        nome,
                        [cor[0], cor[1], cor[2]],
                        RUGOSIDADE_PADRAO_DECORACAO,
                        0.0,
                    )
                };
                if let Some(t) = textura
                    && let Some(bytes) = importada.texturas.get(t).and_then(|x| x.bytes.as_ref())
                {
                    let indice = *texturas_do_modelo.entry(t).or_insert_with(|| {
                        let chave = chave_da_imagem(&mut chaves, recurso, t, bytes);
                        let imagem = ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
                        cena.adicionar_textura(TexturaCena::de_decoracao(imagem))
                    });
                    aparencia.textura_cor = Some(indice);
                }
                cena.adicionar_aparencia(aparencia)
            });
            (id, textura.is_some())
        },
    );
    if !malha.triangulos.is_empty() {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "Objeto".to_string(),
            malha,
        );
    }
    cena
}

/// Caixa do modelo importado, em mm com Z para cima, **sem** a posição do objeto (como ele
/// ficaria com a transformação identidade). Serve para assentar a decoração no piso e ao
/// lado da obra. Vazia se o modelo não tem triângulos.
pub fn caixa_da_decoracao(importada: &CenaImportada) -> Caixa3 {
    malha_da_decoracao(
        importada,
        &Transformacao::identidade(),
        &[],
        &mut |_, _, _| (0, false),
    )
    .0
    .caixa()
}

/// Uma parte de um modelo importado (um nó com malha, ou um corpo solto dele) já em
/// coordenadas do mundo, para a prévia da tela de importação.
#[derive(Clone, Debug, PartialEq)]
pub struct ParteImportada {
    pub parte: ParteDaMalha,
    pub malha: MalhaMundo,
}

/// As partes de um modelo importado, uma por nó com malha e, nos nós com dois ou mais
/// corpos soltos, uma por corpo. Em coordenadas do mundo, com a posição do objeto
/// identidade. Partes sem triângulo desenhável ficam de fora.
pub fn partes_da_importada(importada: &CenaImportada) -> Vec<ParteImportada> {
    let eixo = matriz_de_unidade_e_eixo(importada);
    let mut partes = Vec::new();
    for (i, no) in importada.nos.iter().enumerate() {
        let Some(m) = no.malha.and_then(|m| importada.malhas.get(m)) else {
            continue;
        };
        let matriz = crate::matematica::multiplicar(&eixo, &no.matriz_global);
        let identidade = Transformacao::identidade();
        if no.corpos.len() >= 2 {
            for (c, corpo) in no.corpos.iter().enumerate() {
                let sopa = corpo
                    .triangulos
                    .iter()
                    .filter_map(|&t| m.triangulos.get(t))
                    .map(|t| triangulo_em_mundo(importada, t, &matriz, &identidade));
                let malha = MalhaMundo::de_sopa(sopa);
                if !malha.triangulos.is_empty() {
                    partes.push(ParteImportada {
                        parte: ParteDaMalha {
                            no: i,
                            corpo: Some(c),
                        },
                        malha,
                    });
                }
            }
        } else {
            let sopa = m
                .triangulos
                .iter()
                .map(|t| triangulo_em_mundo(importada, t, &matriz, &identidade));
            let malha = MalhaMundo::de_sopa(sopa);
            if !malha.triangulos.is_empty() {
                partes.push(ParteImportada {
                    parte: ParteDaMalha { no: i, corpo: None },
                    malha,
                });
            }
        }
    }
    partes
}

/// Um triângulo da malha importada levado ao mundo, com a cor do material.
fn triangulo_em_mundo(
    importada: &CenaImportada,
    tri: &importador::candidatas::Triangulo,
    matriz: &Mat4,
    posicao: &Transformacao,
) -> ([V3; 3], [u8; 4]) {
    let cor = tri
        .material
        .and_then(|i| importada.materiais.get(i))
        .map(|m| {
            let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let alfa = if m.vidro {
                let opacidade = if m.opacidade < 0.99 {
                    m.opacidade.clamp(0.05, 0.95)
                } else {
                    0.15
                };
                (opacidade * 255.0).round() as u8
            } else {
                255
            };
            [c(m.cor_base[0]), c(m.cor_base[1]), c(m.cor_base[2]), alfa]
        })
        .unwrap_or(COR_PADRAO_MALHA);
    let mut v = [[0.0; 3]; 3];
    for (k, p) in tri.posicoes.iter().enumerate() {
        v[k] = posicao.aplicar(transformar_ponto(matriz, *p));
    }
    (v, cor)
}

/// As partes ocultas de uma decoração separadas pela impressão (ver [`ImpressaoDaParte`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartesOcultas {
    /// As que se escondem: sem impressão (projeto antigo) ou com a impressão igual à da
    /// leitura de hoje.
    pub validas: Vec<ParteDaMalha>,
    /// As que **não** se escondem: a impressão gravada na importação não bate com o que o
    /// importador produz hoje (o algoritmo ou os parâmetros mudaram, e o índice pode apontar
    /// para outra peça). Melhor mostrar a decoração duplicada sobre a chapa do que sumir com
    /// outra peça.
    pub que_nao_conferem: Vec<ParteDaMalha>,
}

/// Separa as `partes_ocultas` do objeto pelas impressões gravadas, contra a cena lida hoje.
///
/// Se uma parte também estiver em `partes_em_quarentena`, prevalece a quarentena e ela não entra
/// aqui.
pub fn partes_ocultas_validas(importada: &CenaImportada, objeto: &ObjetoMalha) -> PartesOcultas {
    let impressoes: HashMap<ParteDaMalha, &ImpressaoDaParte> = objeto
        .impressoes_das_partes
        .iter()
        .map(|i| (i.parte, i))
        .collect();
    let em_quarentena: HashSet<ParteDaMalha> =
        objeto.partes_em_quarentena.iter().copied().collect();
    let mut partes = PartesOcultas::default();
    for p in &objeto.partes_ocultas {
        if em_quarentena.contains(p) {
            continue;
        }
        match impressoes.get(p) {
            Some(i) if !impressao_confere(importada, i) => partes.que_nao_conferem.push(*p),
            _ => partes.validas.push(*p),
        }
    }
    partes
}

/// As partes em quarentena de uma decoração conferidas contra a cena lida hoje.
///
/// Ao contrário das partes ocultas, aqui o seguro quando a impressão não confere é **manter a
/// parte isolada** (`isoladas` inclui tanto as que conferem quanto as que não conferem) e avisar
/// a pessoa (`que_nao_conferem`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartesEmQuarentena {
    /// Todas as partes que continuam isoladas na cena.
    pub isoladas: Vec<ParteDaMalha>,
    /// As partes cuja impressão gravada não confere com a leitura de hoje (continuam em
    /// `isoladas`, mas geram aviso).
    pub que_nao_conferem: Vec<ParteDaMalha>,
}

/// Confere as `partes_em_quarentena` do objeto contra a cena lida hoje.
///
/// Partes cuja impressão não confere **continuam isoladas** e também entram em
/// `que_nao_conferem` para gerar aviso.
pub fn partes_em_quarentena_validas(
    importada: &CenaImportada,
    objeto: &ObjetoMalha,
) -> PartesEmQuarentena {
    let impressoes: HashMap<ParteDaMalha, &ImpressaoDaParte> = objeto
        .impressoes_das_partes_em_quarentena
        .iter()
        .map(|i| (i.parte, i))
        .collect();
    let mut partes = PartesEmQuarentena::default();
    for p in &objeto.partes_em_quarentena {
        partes.isoladas.push(*p);
        if let Some(i) = impressoes.get(p)
            && !impressao_confere(importada, i)
        {
            partes.que_nao_conferem.push(*p);
        }
    }
    partes
}

/// A impressão de uma parte na leitura de hoje (para gravar na importação): quantos triângulos
/// tem e a caixa dela no mundo, em décimos de milímetro. `None` se a parte não existe.
pub fn impressao_da_parte(
    importada: &CenaImportada,
    parte: ParteDaMalha,
) -> Option<ImpressaoDaParte> {
    let no = importada.nos.get(parte.no)?;
    let malha = no.malha.and_then(|m| importada.malhas.get(m))?;
    let matriz =
        crate::matematica::multiplicar(&matriz_de_unidade_e_eixo(importada), &no.matriz_global);
    let mut caixa = Caixa3::VAZIA;
    let mut incluir = |t: &importador::candidatas::Triangulo| {
        for p in t.posicoes {
            caixa.incluir(transformar_ponto(&matriz, p));
        }
    };
    let triangulos = match parte.corpo {
        Some(c) => {
            let corpo = no.corpos.get(c)?;
            corpo
                .triangulos
                .iter()
                .filter_map(|&t| malha.triangulos.get(t))
                .for_each(&mut incluir);
            corpo.triangulos.len()
        }
        None => {
            malha.triangulos.iter().for_each(&mut incluir);
            malha.triangulos.len()
        }
    };
    let decimos = |v: f64| (v * 10.0).round() as i64;
    let (min, max) = (caixa.min, caixa.max);
    let caixa = (triangulos > 0 && min.iter().chain(&max).all(|v| v.is_finite())).then(|| {
        [
            decimos(min[0]),
            decimos(min[1]),
            decimos(min[2]),
            decimos(max[0]),
            decimos(max[1]),
            decimos(max[2]),
        ]
    });
    Some(ImpressaoDaParte {
        parte,
        triangulos: u32::try_from(triangulos).unwrap_or(u32::MAX),
        caixa,
    })
}

/// A impressão gravada bate com a da leitura de hoje: o mesmo número de triângulos e a caixa
/// no mesmo lugar (com folga de um décimo de milímetro, para o arredondamento).
pub fn impressao_confere(importada: &CenaImportada, gravada: &ImpressaoDaParte) -> bool {
    let Some(atual) = impressao_da_parte(importada, gravada.parte) else {
        return false;
    };
    if atual.triangulos != gravada.triangulos {
        return false;
    }
    match (gravada.caixa, atual.caixa) {
        (Some(a), Some(b)) => a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1),
        (None, None) | (None, Some(_)) => true,
        (Some(_), None) => false,
    }
}

/// As partes ocultas indexadas: um nó oculto inteiro, e os corpos ocultos de cada nó. Montadas
/// uma vez por malha, para o custo ser nós + ocultas (e não nós × ocultas).
struct Ocultas {
    nos: HashSet<usize>,
    corpos: HashMap<usize, HashSet<usize>>,
}

impl Ocultas {
    fn de(partes: &[ParteDaMalha]) -> Self {
        let mut nos = HashSet::new();
        let mut corpos: HashMap<usize, HashSet<usize>> = HashMap::new();
        for p in partes {
            match p.corpo {
                None => {
                    nos.insert(p.no);
                }
                Some(c) => {
                    corpos.entry(p.no).or_default().insert(c);
                }
            }
        }
        Ocultas { nos, corpos }
    }
}

/// A malha da decoração em coordenadas do mundo, sem as `ocultas`: um nó oculto (`corpo:
/// None`) some inteiro; um corpo oculto tira só os triângulos dele. `aparencia_de(material, cor,
/// com_uv)` dá a [`IdAparencia`] de um triângulo e se ela é texturizada: recebe o material do arquivo
/// importado (`None` = sem material), a cor dele e se o triângulo tem coordenadas de textura. Só os
/// triângulos texturizados levam `uvs` (normalizadas: 1 = uma imagem; com a origem em cima, como a
/// cena guarda). Devolve também um [`TrechoDeNo`] por nó que gerou triângulo, para [`grupos_internos`].
pub(super) fn malha_da_decoracao(
    importada: &CenaImportada,
    posicao: &Transformacao,
    ocultas: &[ParteDaMalha],
    aparencia_de: &mut dyn FnMut(Option<usize>, [u8; 4], bool) -> (IdAparencia, bool),
) -> (MalhaMundo, Vec<TrechoDeNo>) {
    let eixo = matriz_de_unidade_e_eixo(importada);
    let ocultas = Ocultas::de(ocultas);
    // Cada triângulo vai direto ao montador, sem uma lista intermediária: a soldagem e as UV (só as
    // dos texturizados, ver `MontadorDeMalha`) saem iguais às de juntar a sopa antes.
    let mut montador = MontadorDeMalha::default();
    let mut trechos: Vec<TrechoDeNo> = Vec::new();
    for (i, no) in importada.nos.iter().enumerate() {
        let Some(indice_malha) = no.malha else {
            continue;
        };
        let Some(malha) = importada.malhas.get(indice_malha) else {
            continue;
        };
        if ocultas.nos.contains(&i) {
            continue;
        }
        let triangulos_ocultos: HashSet<usize> = ocultas
            .corpos
            .get(&i)
            .into_iter()
            .flatten()
            .filter_map(|&c| no.corpos.get(c))
            .flat_map(|c| c.triangulos.iter().copied())
            .collect();
        let mut corpos_ocultos: Vec<usize> = ocultas
            .corpos
            .get(&i)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&c| c < no.corpos.len())
            .collect();
        corpos_ocultos.sort_unstable();
        let m = crate::matematica::multiplicar(&eixo, &no.matriz_global);
        let antes = montador.triangulos();
        for (t, tri) in malha.triangulos.iter().enumerate() {
            if triangulos_ocultos.contains(&t) {
                continue;
            }
            let (v, cor) = triangulo_em_mundo(importada, tri, &m, posicao);
            let (aparencia, texturizado) = aparencia_de(tri.material, cor, tri.uvs.is_some());
            let uv = tri
                .uvs
                .filter(|_| texturizado)
                .map(|uvs| uvs.map(|[u, v]| [u as f32, v as f32]));
            montador.empurrar(v, cor, aparencia, uv);
        }
        let depois = montador.triangulos();
        if depois > antes {
            trechos.push(TrechoDeNo {
                triangulos: antes..depois,
                no: i,
                malha: indice_malha,
                corpos_ocultos,
                matriz: m,
            });
        }
    }
    (montador.terminar(), trechos)
}

/// Um nó de uma decoração importada que gerou triângulos: os triângulos dele na malha montada, a malha
/// do arquivo, os corpos ocultos (ordenados) e a matriz do nó (eixo e matriz global, em mm, coluna-maior).
#[derive(Clone, Debug)]
pub(super) struct TrechoDeNo {
    pub(super) triangulos: Range<u32>,
    /// Índice do nó em `importada.nos` (para o nome da peça, ver [`pecas_dos_trechos`]).
    pub(super) no: usize,
    pub(super) malha: usize,
    pub(super) corpos_ocultos: Vec<usize>,
    pub(super) matriz: Mat4,
}

/// Nome de um nó para a peça: o dele, sem espaços nas pontas, ou o do primeiro pai com nome (sobe
/// no máximo `nos.len()` passos, para um arquivo com ciclo de pais não travar). Vazio se nenhum tem
/// nome; índice inválido também devolve vazio.
pub(super) fn nome_da_peca(importada: &CenaImportada, no: usize) -> String {
    let mut atual = Some(no);
    for _ in 0..importada.nos.len() {
        let Some(i) = atual else { break };
        let Some(n) = importada.nos.get(i) else {
            break;
        };
        if let Some(nome) = n.nome.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return nome.to_string();
        }
        atual = n.pai;
    }
    String::new()
}

/// As peças de uma decoração: um [`PecaDoObjeto`] por trecho, na ordem dos trechos (a da malha montada).
pub(super) fn pecas_dos_trechos(
    importada: &CenaImportada,
    trechos: &[TrechoDeNo],
) -> Arc<[PecaDoObjeto]> {
    trechos
        .iter()
        .map(|t| PecaDoObjeto {
            nome: nome_da_peca(importada, t.no),
            no: t.no as u32,
            triangulos: t.triangulos.clone(),
        })
        .collect()
}

/// Bases tentadas em cada balde de [`grupos_internos`]. O que sobra no balde fica direto, sem grupo.
/// O limite só protege contra arredondamento na chave e contra matrizes estranhas que caem no mesmo
/// balde sem serem cópias; não é um limite de desempenho para cenas comuns.
const BASES_POR_BALDE: usize = 8;

/// Chave de balde de um trecho: trechos com chaves diferentes quase nunca são cópias rígidas um do outro;
/// na divisa do arredondamento só se perde economia.
/// A forma é G = MᵀM dividida pelo traço de G (M é a parte linear da matriz), arredondada em 1e-4; a
/// escala é o ln do traço, também em 1e-4. Errar no arredondamento só perde economia: a prova final
/// é [`transformacao_rigida`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ChaveDeBalde {
    malha: usize,
    corpos_ocultos: Vec<usize>,
    triangulos: usize,
    sinal_do_determinante: i8,
    escala: i64,
    forma: [i64; 6],
}

/// A chave de balde do trecho, ou `None` se ele fica fora dos baldes (número não finito, traço não
/// positivo ou determinante zero). Se uma cópia é a base girada (M2 = R·M1), então M2ᵀM2 = M1ᵀM1,
/// porque RᵀR = I: a forma não muda com a rotação.
fn chave_de_balde(trecho: &TrechoDeNo) -> Option<ChaveDeBalde> {
    let m = &trecho.matriz;
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    // Colunas da parte linear (coluna-maior: `m[coluna * 4 + linha]`).
    let colunas: [V3; 3] = [0, 1, 2].map(|c| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]]);
    let determinante = dot(colunas[0], cruz(colunas[1], colunas[2]));
    let traco: f64 = colunas.iter().map(|c| dot(*c, *c)).sum();
    if determinante == 0.0 || !traco.is_finite() || traco <= 0.0 {
        return None;
    }
    let mut forma = [0i64; 6];
    for (k, (a, b)) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]
        .into_iter()
        .enumerate()
    {
        forma[k] = (dot(colunas[a], colunas[b]) / traco * 1e4).round() as i64;
    }
    Some(ChaveDeBalde {
        malha: trecho.malha,
        corpos_ocultos: trecho.corpos_ocultos.clone(),
        triangulos: trecho.triangulos.len(),
        sinal_do_determinante: if determinante > 0.0 { 1 } else { -1 },
        escala: (traco.ln() * 1e4).round() as i64,
        forma,
    })
}

/// Junta os trechos que são cópias rígidas da base (o primeiro, com a mesma malha, os mesmos corpos
/// ocultos e o mesmo número de triângulos). Uma cópia só entra se a matriz dela, relativa à base, é
/// rígida (ver [`transformacao_rigida`]). A transformação sai no mundo: `posicao` ∘ relativa ∘ inversa
/// de `posicao`. Os trechos são separados em baldes por [`chave_de_balde`], para não comparar todos com
/// todos. Os grupos saem ordenados por `base.start`.
pub(super) fn grupos_internos(
    trechos: &[TrechoDeNo],
    posicao: &Transformacao,
) -> Vec<GrupoInterno> {
    grupos_internos_e_pares(trechos, posicao).0
}

/// O laço de [`grupos_internos`], com o número de pares comparados (o custo, para o teste). Em cada
/// balde são tentadas no máximo [`BASES_POR_BALDE`] bases.
pub(super) fn grupos_internos_e_pares(
    trechos: &[TrechoDeNo],
    posicao: &Transformacao,
) -> (Vec<GrupoInterno>, usize) {
    let inversa_posicao = posicao.inversa();
    let mut baldes: HashMap<ChaveDeBalde, Vec<usize>> = HashMap::new();
    for (i, trecho) in trechos.iter().enumerate() {
        if let Some(chave) = chave_de_balde(trecho) {
            baldes.entry(chave).or_default().push(i);
        }
    }
    let mut usados = vec![false; trechos.len()];
    let mut grupos = Vec::new();
    let mut pares = 0;
    for indices in baldes.values() {
        let mut bases_tentadas = 0;
        for (k, &i) in indices.iter().enumerate() {
            if usados[i] {
                continue;
            }
            if bases_tentadas == BASES_POR_BALDE {
                break;
            }
            let base = &trechos[i];
            let Some(inversa_base) = crate::matematica::inversa(&base.matriz) else {
                continue;
            };
            bases_tentadas += 1;
            let mut copias = Vec::new();
            for &j in &indices[k + 1..] {
                pares += 1;
                let outro = &trechos[j];
                if usados[j]
                    || outro.malha != base.malha
                    || outro.corpos_ocultos != base.corpos_ocultos
                    || outro.triangulos.len() != base.triangulos.len()
                {
                    continue;
                }
                let relativa = crate::matematica::multiplicar(&outro.matriz, &inversa_base);
                let Some(rigida) = transformacao_rigida(&relativa) else {
                    continue;
                };
                usados[j] = true;
                copias.push((
                    outro.triangulos.clone(),
                    posicao.compor(&rigida).compor(&inversa_posicao),
                ));
            }
            if !copias.is_empty() {
                usados[i] = true;
                grupos.push(GrupoInterno {
                    base: base.triangulos.clone(),
                    copias,
                });
            }
        }
    }
    grupos.sort_by_key(|g| g.base.start);
    (grupos, pares)
}

/// A transformação rígida de uma matriz afim coluna-maior (`m[coluna * 4 + linha]`): a parte linear
/// tem linhas de norma 1, ortogonais entre si (folga de 1e-6), e determinante positivo. `None` se não é
/// rígida (espelho, escala, cisalhamento) ou se algum número não é finito.
fn transformacao_rigida(m: &Mat4) -> Option<Transformacao> {
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    const FOLGA: f64 = 1e-6;
    let linhas: [V3; 3] = [0, 1, 2].map(|i| [m[i], m[4 + i], m[8 + i]]);
    for i in 0..3 {
        for j in 0..3 {
            let esperado = if i == j { 1.0 } else { 0.0 };
            if (dot(linhas[i], linhas[j]) - esperado).abs() > FOLGA {
                return None;
            }
        }
    }
    if dot(linhas[0], cruz(linhas[1], linhas[2])) <= 0.0 {
        return None;
    }
    Some(Transformacao {
        translacao: [m[12], m[13], m[14]],
        rotacao: linhas,
    })
}

/// Posição de um modelo livre na obra, em mm: a do objeto com a cota do piso do ambiente dele.
pub fn posicao_do_modelo_livre(projeto: &Projeto, objeto: &ObjetoLivre) -> Transformacao {
    projeto.posicao_do_modelo_livre_na_obra(objeto)
}

/// Copia uma malha-base aplicando a transformação rígida `t` às posições (triângulos, cores,
/// aparências, UV e arestas permanecem iguais).
pub(super) fn transformar_malha(base: &MalhaMundo, t: &Transformacao) -> MalhaMundo {
    let mut malha = base.clone();
    transformar_malha_no_lugar(&mut malha, t);
    malha
}

/// Aplica a transformação rígida `t` às posições da malha, no próprio lugar (sem copiar a malha).
/// É a conta única de [`transformar_malha`] e de [`CenaVista::adicionar_decoracao_unica`].
pub(super) fn transformar_malha_no_lugar(malha: &mut MalhaMundo, t: &Transformacao) {
    for p in &mut malha.posicoes {
        *p = t.aplicar(*p);
    }
}

const COR_PADRAO_MALHA: [u8; 4] = [190, 192, 200, 255];
