//! Regras dos blocos do arquiteto que não dependem da tela nem do projeto: a árvore de um índice, o
//! primeiro nível a mostrar, o bloco de um nó, o nível de um bloco, as medidas de cada bloco e a lista
//! de linhas que o painel mostra. Tudo sobre um [`IndiceDeBlocos`] já conferido (o pai vem sempre antes
//! do filho).

use std::collections::BTreeSet;

use modelo::{BlocoDoArquiteto, IndiceDeBlocos};

/// A árvore de um índice, montada uma vez: as raízes e os filhos de cada bloco, na ordem do índice.
/// Assim cada consulta não percorre todos os blocos de novo.
pub struct ArvoreDeBlocos<'a> {
    indice: &'a IndiceDeBlocos,
    raizes: Vec<u32>,
    filhos: Vec<Vec<u32>>,
}

impl<'a> ArvoreDeBlocos<'a> {
    /// A árvore do índice. O índice precisa estar conferido (`IndiceDeBlocos::conferir`).
    pub fn nova(indice: &'a IndiceDeBlocos) -> Self {
        let mut raizes = Vec::new();
        let mut filhos = vec![Vec::new(); indice.blocos.len()];
        for (i, bloco) in indice.blocos.iter().enumerate() {
            let Ok(i) = u32::try_from(i) else { break };
            match bloco.pai {
                None => raizes.push(i),
                Some(pai) => {
                    if let Some(da_lista) = filhos.get_mut(pai as usize) {
                        da_lista.push(i);
                    }
                }
            }
        }
        Self {
            indice,
            raizes,
            filhos,
        }
    }

    /// Os filhos diretos do pai. `None` são as raízes do arquivo.
    fn filhos_de(&self, pai: Option<u32>) -> &[u32] {
        match pai {
            None => self.raizes.as_slice(),
            Some(pai) => match self.filhos.get(pai as usize) {
                Some(da_lista) => da_lista.as_slice(),
                None => &[],
            },
        }
    }
}

/// Os filhos diretos de `pai` (`None`: as raízes), na ordem do índice.
pub fn filhos(arvore: &ArvoreDeBlocos<'_>, pai: Option<u32>) -> Vec<u32> {
    arvore.filhos_de(pai).to_vec()
}

/// O pai cujos filhos são o primeiro nível a mostrar. Começa nas raízes do arquivo; enquanto o nível
/// tem um bloco só e esse bloco tem filhos, desce para dentro dele. `None` é o nível das raízes, e
/// também o do índice vazio. Numa cadeia que termina num bloco só, o nível é o que contém esse bloco.
pub fn nivel_inicial(arvore: &ArvoreDeBlocos<'_>) -> Option<u32> {
    let mut pai = None;
    loop {
        match arvore.filhos_de(pai) {
            [unico] if !arvore.filhos_de(Some(*unico)).is_empty() => pai = Some(*unico),
            _ => return pai,
        }
    }
}

/// A posição, em `blocos`, do bloco cujo nó é `no`. Busca binária: os nós vêm em ordem crescente no
/// índice conferido.
pub fn bloco_do_no(indice: &IndiceDeBlocos, no: u32) -> Option<u32> {
    let posicao = indice.blocos.binary_search_by_key(&no, |b| b.no).ok()?;
    u32::try_from(posicao).ok()
}

/// O ancestral de `bloco` (ou o próprio `bloco`) que é filho direto de `nivel`. `None` se `bloco` não
/// está abaixo de `nivel`, e também se é o próprio `nivel`.
pub fn no_nivel(arvore: &ArvoreDeBlocos<'_>, bloco: u32, nivel: Option<u32>) -> Option<u32> {
    let mut atual = bloco;
    for _ in 0..=arvore.indice.blocos.len() {
        let pai = arvore.indice.blocos.get(atual as usize)?.pai;
        if pai == nivel {
            return Some(atual);
        }
        atual = pai?;
    }
    None
}

/// As medidas de um bloco, em mm: `[maior, menor, altura]` do menor retângulo que envolve o contorno
/// em planta, e a altura é `z_max - z_min`. Um ponto dá `[0, 0, altura]`; dois, `[comprimento, 0, altura]`.
pub fn medidas(bloco: &BlocoDoArquiteto) -> [f64; 3] {
    medidas_do(&retangulo_minimo(&pontos_do(bloco)), bloco)
}

/// As medidas de [`medidas`] a partir do retângulo já calculado.
fn medidas_do(r: &Retangulo, bloco: &BlocoDoArquiteto) -> [f64; 3] {
    let (comprimento, largura) = (r.a.1 - r.a.0, r.b.1 - r.b.0);
    [
        comprimento.max(largura),
        comprimento.min(largura),
        bloco.z_max - bloco.z_min,
    ]
}

/// Os cantos da caixa orientada do bloco (o menor retângulo de [`medidas`], de `z_min` a `z_max`), no
/// sistema do arquivo: os quatro de baixo e os quatro de cima.
pub fn caixa_orientada(bloco: &BlocoDoArquiteto) -> [[f64; 3]; 8] {
    caixa_do(&retangulo_minimo(&pontos_do(bloco)), bloco)
}

/// A caixa de [`caixa_orientada`] a partir do retângulo já calculado.
fn caixa_do(r: &Retangulo, bloco: &BlocoDoArquiteto) -> [[f64; 3]; 8] {
    let mut cantos = [[0.0; 3]; 8];
    let mut k = 0;
    for z in [bloco.z_min, bloco.z_max] {
        for b in [r.b.0, r.b.1] {
            for a in [r.a.0, r.a.1] {
                cantos[k] = [a * r.u[0] + b * r.v[0], a * r.u[1] + b * r.v[1], z];
                k += 1;
            }
        }
    }
    cantos
}

/// A geometria dos blocos de um índice, calculada uma vez: as medidas de [`medidas`] e a caixa de
/// [`caixa_orientada`] de cada bloco, na posição dele no índice. O painel a guarda enquanto está aberto,
/// para a lista e o desenho não refazerem o retângulo mínimo a cada quadro.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeometriaDosBlocos {
    /// `[maior, menor, altura]` de cada bloco, em mm.
    pub medidas: Vec<[f64; 3]>,
    /// A caixa orientada de cada bloco, no sistema do arquivo.
    pub caixas: Vec<[[f64; 3]; 8]>,
}

impl GeometriaDosBlocos {
    /// A geometria do índice (conferido), com um retângulo mínimo por bloco.
    pub fn nova(indice: &IndiceDeBlocos) -> Self {
        let mut medidas_dos = Vec::with_capacity(indice.blocos.len());
        let mut caixas = Vec::with_capacity(indice.blocos.len());
        for bloco in &indice.blocos {
            let r = retangulo_minimo(&pontos_do(bloco));
            medidas_dos.push(medidas_do(&r, bloco));
            caixas.push(caixa_do(&r, bloco));
        }
        Self {
            medidas: medidas_dos,
            caixas,
        }
    }
}

/// O que a lista de blocos mostra: os blocos abertos, a busca e se só os marcados contam.
#[derive(Clone, Debug, PartialEq)]
pub struct FiltroDosBlocos<'a> {
    /// Os blocos (posições em `IndiceDeBlocos::blocos`) que estão abertos na árvore.
    pub abertos: &'a BTreeSet<u32>,
    /// O texto da busca. Vazio, ou só espaços, não filtra.
    pub busca: &'a str,
    /// Se a lista mostra só os blocos marcados.
    pub so_marcados: bool,
}

/// Uma linha da lista de blocos, como a tela a mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeBloco {
    /// Posição do bloco em `IndiceDeBlocos::blocos`.
    pub bloco: u32,
    /// O nome aparado; vazio vira `Sem nome`.
    pub nome: String,
    /// Quantos níveis abaixo do primeiro nível a linha está. Zero na lista plana e nos filhos do nível.
    pub recuo: u32,
    /// Se o bloco tem filho no índice.
    pub tem_filhos: bool,
    /// Se o bloco tem filho e está aberto na árvore (os filhos aparecem logo abaixo).
    pub aberto: bool,
    /// `[maior, menor, altura]` em mm, como [`medidas`].
    pub medidas: [f64; 3],
    /// Se o bloco está marcado como marcenaria.
    pub marcado: bool,
    /// Se algum descendente do bloco está marcado. O próprio bloco não conta.
    pub marcado_dentro: bool,
    /// Se algum ancestral do bloco está marcado.
    pub bloqueado: bool,
    /// Se é o bloco escolhido no painel.
    pub escolhido: bool,
}

/// As linhas da lista de blocos de um índice. Sem busca e sem `so_marcados`, é a árvore: os filhos do
/// nível inicial, e logo abaixo de cada bloco aberto os filhos dele, com recuo maior. Com busca ou com
/// `so_marcados`, é a lista plana: os blocos abaixo do nível inicial que passam, na ordem do índice,
/// sem recuo e sem nenhum aberto. Números fora do índice em `marcados`, `abertos` ou `escolhido` são
/// ignorados. Não usa recursão, para um arquivo de encaixe fundo não estourar a pilha. A `geometria` é a
/// do mesmo `indice` (`GeometriaDosBlocos::nova`): as medidas da linha vêm dela.
pub fn linhas(
    indice: &IndiceDeBlocos,
    geometria: &GeometriaDosBlocos,
    marcados: &[u32],
    escolhido: Option<u32>,
    filtro: &FiltroDosBlocos<'_>,
) -> Vec<LinhaDeBloco> {
    let arvore = ArvoreDeBlocos::nova(indice);
    let n = indice.blocos.len();
    let mut marcado = vec![false; n];
    for &m in marcados {
        if let Some(marca) = marcado.get_mut(m as usize) {
            *marca = true;
        }
    }
    let nivel = nivel_inicial(&arvore);
    let busca = normalizar_busca(filtro.busca);
    let palavras: Vec<&str> = busca.split_whitespace().collect();
    let plana = !palavras.is_empty() || filtro.so_marcados;

    // Duas passadas: o pai vem sempre antes do filho, então a ida acha `abaixo` e `bloqueado`, e a volta
    // acha `dentro` (um descendente marcado sobe até o pai).
    let mut abaixo = vec![false; n];
    let mut bloqueado = vec![false; n];
    let mut dentro = vec![false; n];
    for (i, bloco) in indice.blocos.iter().enumerate() {
        let antes = pai_antes(indice, i);
        abaixo[i] = match bloco.pai {
            None => nivel.is_none(),
            Some(p) => Some(p) == nivel || antes.is_some_and(|a| abaixo[a]),
        };
        bloqueado[i] = antes.is_some_and(|a| marcado[a] || bloqueado[a]);
    }
    for (i, marcada) in marcado.iter().enumerate().rev() {
        if (*marcada || dentro[i])
            && let Some(p) = pai_antes(indice, i)
        {
            dentro[p] = true;
        }
    }

    // (bloco, recuo, tem_filhos, aberto) de cada linha que sai.
    let mut saida: Vec<(u32, u32, bool, bool)> = Vec::new();
    if plana {
        for (i, bloco) in indice.blocos.iter().enumerate() {
            if !abaixo[i] || (filtro.so_marcados && !marcado[i]) {
                continue;
            }
            let nome = nome_exibido(&bloco.nome);
            if !palavras.is_empty() && !contem_todas(&nome, &palavras) {
                continue;
            }
            let Ok(id) = u32::try_from(i) else { break };
            saida.push((id, 0, !arvore.filhos_de(Some(id)).is_empty(), false));
        }
    } else {
        let mut pilha: Vec<(u32, u32)> = arvore
            .filhos_de(nivel)
            .iter()
            .rev()
            .map(|&f| (f, 0))
            .collect();
        while let Some((id, recuo)) = pilha.pop() {
            let filhos = arvore.filhos_de(Some(id));
            let aberto = !filhos.is_empty() && filtro.abertos.contains(&id);
            saida.push((id, recuo, !filhos.is_empty(), aberto));
            if aberto {
                pilha.extend(filhos.iter().rev().map(|&f| (f, recuo + 1)));
            }
        }
    }

    saida
        .into_iter()
        .map(|(id, recuo, tem_filhos, aberto)| {
            let i = id as usize;
            let bloco = &indice.blocos[i];
            LinhaDeBloco {
                bloco: id,
                nome: nome_exibido(&bloco.nome),
                recuo,
                tem_filhos,
                aberto,
                medidas: geometria.medidas.get(i).copied().unwrap_or([0.0; 3]),
                marcado: marcado[i],
                marcado_dentro: dentro[i],
                bloqueado: bloqueado[i],
                escolhido: escolhido == Some(id),
            }
        })
        .collect()
}

/// O pai de `i`, se ele vem antes de `i` no índice (o índice conferido sempre traz o pai antes).
fn pai_antes(indice: &IndiceDeBlocos, i: usize) -> Option<usize> {
    let p = usize::try_from(indice.blocos.get(i)?.pai?).ok()?;
    (p < i).then_some(p)
}

/// O nome do bloco para a lista: aparado, e `Sem nome` se fica vazio.
fn nome_exibido(nome: &str) -> String {
    let aparado = nome.trim();
    if aparado.is_empty() {
        "Sem nome".to_owned()
    } else {
        aparado.to_owned()
    }
}

/// Se o nome, normalizado, contém cada uma das palavras (já normalizadas).
fn contem_todas(nome: &str, palavras: &[&str]) -> bool {
    let nome = normalizar_busca(nome);
    palavras.iter().all(|p| nome.contains(*p))
}

/// A forma de comparar textos na busca: minúsculas, sem acento, com espaços simples.
fn normalizar_busca(texto: &str) -> String {
    texto
        .chars()
        .flat_map(char::to_lowercase)
        .map(sem_acento)
        // Acento decomposto (NFD: a letra seguida do acento combinante, U+0300 a U+036F) sai também.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn sem_acento(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        outro => outro,
    }
}

/// Um retângulo em planta: a direção `u` do lado, a normal `v`, e o intervalo de cada eixo.
struct Retangulo {
    u: [f64; 2],
    v: [f64; 2],
    a: (f64, f64),
    b: (f64, f64),
}

fn pontos_do(bloco: &BlocoDoArquiteto) -> Vec<(f64, f64)> {
    bloco.contorno.iter().map(|p| (p.x, p.y)).collect()
}

/// O retângulo de menor área que envolve os pontos, com um lado apoiado em cada aresta. No empate,
/// fica o primeiro. Sem aresta de comprimento (um ponto, ou pontos iguais), usa os eixos.
fn retangulo_minimo(pontos: &[(f64, f64)]) -> Retangulo {
    let n = pontos.len();
    let mut melhor: Option<(f64, Retangulo)> = None;
    for i in 0..n {
        let (x0, y0) = pontos[i];
        let (x1, y1) = pontos[(i + 1) % n];
        let (dx, dy) = (x1 - x0, y1 - y0);
        let comprimento = dx.hypot(dy);
        if comprimento <= 0.0 || !comprimento.is_finite() {
            continue;
        }
        let u = [dx / comprimento, dy / comprimento];
        let r = projetar(pontos, u, [-u[1], u[0]]);
        let area = (r.a.1 - r.a.0) * (r.b.1 - r.b.0);
        let troca = match &melhor {
            None => true,
            Some((a, _)) => area < *a,
        };
        if troca {
            melhor = Some((area, r));
        }
    }
    match melhor {
        Some((_, r)) => r,
        None => projetar(pontos, [1.0, 0.0], [0.0, 1.0]),
    }
}

/// O intervalo dos pontos nos dois eixos `u` e `v`. Sem pontos, tudo zero.
fn projetar(pontos: &[(f64, f64)], u: [f64; 2], v: [f64; 2]) -> Retangulo {
    if pontos.is_empty() {
        return Retangulo {
            u,
            v,
            a: (0.0, 0.0),
            b: (0.0, 0.0),
        };
    }
    let mut a = (f64::INFINITY, f64::NEG_INFINITY);
    let mut b = (f64::INFINITY, f64::NEG_INFINITY);
    for &(x, y) in pontos {
        let pa = x * u[0] + y * u[1];
        let pb = x * v[0] + y * v[1];
        a = (a.0.min(pa), a.1.max(pa));
        b = (b.0.min(pb), b.1.max(pb));
    }
    Retangulo { u, v, a, b }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::PontoPlanta;

    const FOLGA: f64 = 0.001;

    fn bloco(
        no: u32,
        pai: Option<u32>,
        contorno: &[(f64, f64)],
        z: (f64, f64),
    ) -> BlocoDoArquiteto {
        BlocoDoArquiteto {
            no,
            pai,
            nome: format!("Bloco {no}"),
            guid: None,
            definicao: None,
            etiqueta: None,
            material: None,
            contorno: contorno
                .iter()
                .map(|&(x, y)| PontoPlanta { x, y })
                .collect(),
            z_min: z.0,
            z_max: z.1,
            triangulos: 12,
            impressao: "caixa".into(),
        }
    }

    fn com_nome(mut b: BlocoDoArquiteto, nome: &str) -> BlocoDoArquiteto {
        b.nome = nome.to_owned();
        b
    }

    fn indice(blocos: Vec<BlocoDoArquiteto>) -> IndiceDeBlocos {
        IndiceDeBlocos { versao: 1, blocos }
    }

    fn retangulo(comprimento: f64, largura: f64, graus: f64) -> Vec<(f64, f64)> {
        let (c, s) = (graus.to_radians().cos(), graus.to_radians().sin());
        [
            (0.0, 0.0),
            (comprimento, 0.0),
            (comprimento, largura),
            (0.0, largura),
        ]
        .iter()
        .map(|&(x, y)| (x * c - y * s, x * s + y * c))
        .collect()
    }

    fn perto(a: [f64; 3], b: [f64; 3]) {
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < FOLGA, "{a:?} != {b:?}");
        }
    }

    /// Raiz 0, grupo 1 dentro dela, e dois armários 2 e 3 dentro do grupo.
    fn arvore_de_tres_niveis() -> IndiceDeBlocos {
        indice(vec![
            bloco(10, None, &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)], (0.0, 1.0)),
            bloco(
                11,
                Some(0),
                &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                (0.0, 1.0),
            ),
            bloco(
                12,
                Some(1),
                &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                (0.0, 1.0),
            ),
            bloco(
                13,
                Some(1),
                &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                (0.0, 1.0),
            ),
        ])
    }

    fn filtro<'a>(
        abertos: &'a BTreeSet<u32>,
        busca: &'a str,
        so_marcados: bool,
    ) -> FiltroDosBlocos<'a> {
        FiltroDosBlocos {
            abertos,
            busca,
            so_marcados,
        }
    }

    fn posicoes(saida: &[LinhaDeBloco]) -> Vec<(u32, u32)> {
        saida.iter().map(|l| (l.bloco, l.recuo)).collect()
    }

    #[test]
    fn medidas_do_retangulo_girado_trinta_graus() {
        let b = bloco(1, None, &retangulo(2400.0, 600.0, 30.0), (100.0, 820.0));
        perto(medidas(&b), [2400.0, 600.0, 720.0]);
    }

    #[test]
    fn um_e_dois_pontos() {
        let um = bloco(1, None, &[(5.0, 5.0)], (0.0, 300.0));
        perto(medidas(&um), [0.0, 0.0, 300.0]);
        let dois = bloco(1, None, &[(0.0, 0.0), (300.0, 400.0)], (0.0, 300.0));
        perto(medidas(&dois), [500.0, 0.0, 300.0]);
    }

    #[test]
    fn triangulo_no_empate_fica_o_primeiro_lado() {
        // Os três lados dão 120 mil mm² de área; o primeiro (de 400 por 300) vence.
        let t = bloco(
            1,
            None,
            &[(0.0, 0.0), (400.0, 0.0), (0.0, 300.0)],
            (0.0, 10.0),
        );
        perto(medidas(&t), [400.0, 300.0, 10.0]);
    }

    #[test]
    fn quadrado_tem_os_dois_lados_iguais() {
        let q = bloco(
            1,
            None,
            &[(0.0, 0.0), (500.0, 0.0), (500.0, 500.0), (0.0, 500.0)],
            (0.0, 10.0),
        );
        perto(medidas(&q), [500.0, 500.0, 10.0]);
    }

    #[test]
    fn caixa_orientada_acompanha_o_giro() {
        let b = bloco(1, None, &retangulo(2400.0, 600.0, 30.0), (100.0, 820.0));
        let cantos = caixa_orientada(&b);
        // Cada canto de baixo e de cima está a 2400 ou 600 do canto vizinho no plano.
        let d = |p: [f64; 3], q: [f64; 3]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
        assert!((d(cantos[0], cantos[1]) - 2400.0).abs() < FOLGA);
        assert!((d(cantos[0], cantos[2]) - 600.0).abs() < FOLGA);
        assert!((cantos[4][2] - 820.0).abs() < FOLGA && (cantos[0][2] - 100.0).abs() < FOLGA);
    }

    #[test]
    fn cadeia_que_termina_em_bloco_so_da_o_nivel_que_o_contem() {
        // Raiz 0 -> 1 -> 2 (folha): o nível inicial é o que contém o 2, que é o dos filhos do 1.
        let idx = indice(vec![
            bloco(1, None, &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(2, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(3, Some(1), &[(0.0, 0.0)], (0.0, 1.0)),
        ]);
        let arvore = ArvoreDeBlocos::nova(&idx);
        assert_eq!(nivel_inicial(&arvore), Some(1));
        assert_eq!(filhos(&arvore, Some(1)), vec![2]);
    }

    #[test]
    fn nivel_inicial_desce_pela_raiz_e_pelo_grupo() {
        let idx = arvore_de_tres_niveis();
        let arvore = ArvoreDeBlocos::nova(&idx);
        assert_eq!(nivel_inicial(&arvore), Some(1));
        assert_eq!(filhos(&arvore, Some(1)), vec![2, 3]);
    }

    #[test]
    fn indice_vazio_nao_tem_nivel() {
        let idx = indice(vec![]);
        let arvore = ArvoreDeBlocos::nova(&idx);
        assert_eq!(nivel_inicial(&arvore), None);
        assert!(filhos(&arvore, None).is_empty());
    }

    #[test]
    fn no_nivel_sobe_ate_o_filho_direto() {
        let idx = arvore_de_tres_niveis();
        let arvore = ArvoreDeBlocos::nova(&idx);
        assert_eq!(no_nivel(&arvore, 2, Some(1)), Some(2));
        assert_eq!(no_nivel(&arvore, 0, Some(1)), None);
        assert_eq!(no_nivel(&arvore, 1, Some(1)), None);
        assert_eq!(no_nivel(&arvore, 2, None), Some(0));
    }

    #[test]
    fn bloco_do_no_acha_a_posicao() {
        let idx = arvore_de_tres_niveis();
        assert_eq!(bloco_do_no(&idx, 12), Some(2));
        assert_eq!(bloco_do_no(&idx, 99), None);
    }

    #[test]
    fn vinte_mil_blocos_na_mesma_raiz() {
        let mut blocos = vec![bloco(0, None, &[(0.0, 0.0)], (0.0, 1.0))];
        for k in 1..20_000u32 {
            blocos.push(bloco(k, Some(0), &[(0.0, 0.0)], (0.0, 1.0)));
        }
        let idx = indice(blocos);
        let arvore = ArvoreDeBlocos::nova(&idx);
        assert_eq!(nivel_inicial(&arvore), Some(0));
        assert_eq!(filhos(&arvore, Some(0)).len(), 19_999);
        assert_eq!(no_nivel(&arvore, 19_999, Some(0)), Some(19_999));
    }

    #[test]
    fn lista_fechada_mostra_so_o_nivel_inicial() {
        let idx = arvore_de_tres_niveis();
        let vazio = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&vazio, "", false),
        );
        assert_eq!(posicoes(&saida), vec![(2, 0), (3, 0)]);
        assert!(saida.iter().all(|l| !l.tem_filhos && !l.aberto));
    }

    #[test]
    fn um_bloco_aberto_mostra_os_filhos_logo_abaixo() {
        // Raiz 0; o nível inicial é o 0, com os filhos 1 (com filhos 3 e 4) e 2.
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(12, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(13, Some(1), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(14, Some(1), &[(0.0, 0.0)], (0.0, 1.0)),
        ]);
        let fechada = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&fechada, "", false),
        );
        assert_eq!(posicoes(&saida), vec![(1, 0), (2, 0)]);
        assert!(saida[0].tem_filhos && !saida[0].aberto);

        let aberto = BTreeSet::from([1]);
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&aberto, "", false),
        );
        assert_eq!(posicoes(&saida), vec![(1, 0), (3, 1), (4, 1), (2, 0)]);
        assert!(saida[0].aberto);
    }

    #[test]
    fn dois_abertos_aninhados_dao_ordem_e_recuo() {
        // Raiz 0; o nível inicial é o 0, com 1 e 2. O 1 tem o 3, que tem 4 e 5.
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(12, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(13, Some(1), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(14, Some(3), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(15, Some(3), &[(0.0, 0.0)], (0.0, 1.0)),
        ]);
        let abertos = BTreeSet::from([1, 3]);
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&abertos, "", false),
        );
        assert_eq!(
            posicoes(&saida),
            vec![(1, 0), (3, 1), (4, 2), (5, 2), (2, 0)]
        );
    }

    #[test]
    fn aberto_que_nao_esta_a_vista_nao_aparece() {
        // O 3 está aberto, mas o 1 (seu pai) está fechado: o 3 não aparece.
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(12, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(13, Some(1), &[(0.0, 0.0)], (0.0, 1.0)),
        ]);
        let abertos = BTreeSet::from([3]);
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&abertos, "", false),
        );
        assert_eq!(posicoes(&saida), vec![(1, 0), (2, 0)]);
    }

    #[test]
    fn busca_acha_sem_acento_e_sem_caixa() {
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            com_nome(bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "Armário A"),
            com_nome(bloco(12, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "Armario B"),
            com_nome(bloco(13, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "Gaveta"),
        ]);
        let fechada = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&fechada, "ARMARIO", false),
        );
        assert_eq!(posicoes(&saida), vec![(1, 0), (2, 0)]);
        assert!(saida.iter().all(|l| l.recuo == 0 && !l.aberto));
    }

    #[test]
    fn busca_com_duas_palavras_em_outra_ordem() {
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            com_nome(
                bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
                "Armário com gaveta",
            ),
            com_nome(bloco(12, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "Armário A"),
            com_nome(bloco(13, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "Gaveta"),
        ]);
        let fechada = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&fechada, "gaveta  ARMARIO", false),
        );
        assert_eq!(posicoes(&saida), vec![(1, 0)]);
    }

    #[test]
    fn busca_sem_nome_acha_os_sem_nome() {
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            com_nome(bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "   "),
            com_nome(bloco(12, Some(0), &[(0.0, 0.0)], (0.0, 1.0)), "Gaveta"),
        ]);
        let fechada = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&fechada, "sem nome", false),
        );
        assert_eq!(posicoes(&saida), vec![(1, 0)]);
        assert_eq!(saida[0].nome, "Sem nome");
    }

    #[test]
    fn so_os_marcados_e_os_dois_juntos() {
        let idx = arvore_de_tres_niveis();
        let vazio = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[3],
            None,
            &filtro(&vazio, "", true),
        );
        assert_eq!(posicoes(&saida), vec![(3, 0)]);
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[2, 3],
            None,
            &filtro(&vazio, "13", true),
        );
        assert_eq!(posicoes(&saida), vec![(3, 0)]);
    }

    #[test]
    fn marcado_marcado_dentro_e_bloqueado_em_avo_pai_e_neto() {
        // Avô 0, pai 1 (filho do 0), neto 2 (filho do 1); 3 é outra raiz. Todos abertos.
        let idx = indice(vec![
            bloco(10, None, &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(11, Some(0), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(12, Some(1), &[(0.0, 0.0)], (0.0, 1.0)),
            bloco(13, None, &[(0.0, 0.0)], (0.0, 1.0)),
        ]);
        let abertos = BTreeSet::from([0, 1]);

        // Marcado o pai: o avô tem marcado dentro, o pai não conta ele mesmo, o neto está bloqueado.
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[1],
            None,
            &filtro(&abertos, "", false),
        );
        let (avo, pai, neto, outra) = (&saida[0], &saida[1], &saida[2], &saida[3]);
        assert!(!avo.marcado && avo.marcado_dentro && !avo.bloqueado);
        assert!(pai.marcado && !pai.marcado_dentro && !pai.bloqueado);
        assert!(!neto.marcado && !neto.marcado_dentro && neto.bloqueado);
        assert!(!outra.marcado && !outra.marcado_dentro && !outra.bloqueado);

        // Marcado o avô: o pai e o neto ficam bloqueados.
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[0],
            None,
            &filtro(&abertos, "", false),
        );
        assert!(saida[0].marcado && !saida[0].bloqueado);
        assert!(saida[1].bloqueado && !saida[1].marcado_dentro);
        assert!(saida[2].bloqueado);

        // Marcado o neto: o pai e o avô têm marcado dentro; o neto não conta ele mesmo.
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[2],
            None,
            &filtro(&abertos, "", false),
        );
        assert!(saida[0].marcado_dentro && saida[1].marcado_dentro);
        assert!(!saida[2].marcado_dentro && !saida[2].bloqueado);
    }

    #[test]
    fn raiz_e_grupo_que_embrulha_tudo_nunca_saem() {
        let idx = arvore_de_tres_niveis();
        let vazio = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&vazio, "bloco", false),
        );
        assert_eq!(posicoes(&saida), vec![(2, 0), (3, 0)]);
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[0, 1],
            None,
            &filtro(&vazio, "bloco 10", false),
        );
        assert!(saida.is_empty());
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[0, 1],
            None,
            &filtro(&vazio, "", true),
        );
        assert!(saida.is_empty());
    }

    #[test]
    fn numero_fora_do_indice_e_ignorado() {
        let idx = arvore_de_tres_niveis();
        let abertos = BTreeSet::from([99]);
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[99],
            Some(99),
            &filtro(&abertos, "", false),
        );
        assert_eq!(posicoes(&saida), vec![(2, 0), (3, 0)]);
        assert!(saida.iter().all(|l| !l.marcado && !l.escolhido));
    }

    #[test]
    fn escolhido_sai_marcado_na_linha() {
        let idx = arvore_de_tres_niveis();
        let vazio = BTreeSet::new();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            Some(3),
            &filtro(&vazio, "", false),
        );
        assert!(!saida[0].escolhido && saida[1].escolhido);
    }

    #[test]
    fn indice_vazio_da_lista_vazia() {
        let idx = indice(vec![]);
        let vazio = BTreeSet::new();
        assert!(
            linhas(
                &idx,
                &GeometriaDosBlocos::nova(&idx),
                &[0],
                Some(0),
                &filtro(&vazio, "", false)
            )
            .is_empty()
        );
        assert!(
            linhas(
                &idx,
                &GeometriaDosBlocos::nova(&idx),
                &[],
                None,
                &filtro(&vazio, "x", true)
            )
            .is_empty()
        );
    }

    #[test]
    fn cadeia_de_vinte_mil_blocos_aberta_nao_estoura_a_pilha() {
        // Blocos 0..=19998 formam uma cadeia (cada um dentro do anterior); o 19999 é outra raiz.
        // Com duas raízes, o nível inicial é o das raízes, e tudo aparece aberto.
        let mut blocos = vec![bloco(0, None, &[(0.0, 0.0)], (0.0, 1.0))];
        for k in 1..19_999u32 {
            blocos.push(bloco(k, Some(k - 1), &[(0.0, 0.0)], (0.0, 1.0)));
        }
        blocos.push(bloco(19_999, None, &[(0.0, 0.0)], (0.0, 1.0)));
        let idx = indice(blocos);
        let abertos: BTreeSet<u32> = (0..19_999).collect();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[],
            None,
            &filtro(&abertos, "", false),
        );
        assert_eq!(saida.len(), 20_000);
        assert_eq!(saida[19_998].bloco, 19_998);
        assert_eq!(saida[19_998].recuo, 19_998);
        assert_eq!(saida[19_999].bloco, 19_999);
        assert_eq!(saida[19_999].recuo, 0);
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "rodada diária: velocidade em release")]
    fn vinte_mil_blocos_a_vista_em_menos_de_50_ms() {
        let mut blocos = vec![bloco(0, None, &[(0.0, 0.0)], (0.0, 1.0))];
        for k in 1..20_000u32 {
            blocos.push(bloco(
                k,
                Some(0),
                &[(0.0, 0.0), (500.0, 0.0), (500.0, 300.0), (0.0, 300.0)],
                (0.0, 900.0),
            ));
        }
        let idx = indice(blocos);
        let vazio = BTreeSet::new();
        let inicio = std::time::Instant::now();
        let saida = linhas(
            &idx,
            &GeometriaDosBlocos::nova(&idx),
            &[5],
            Some(7),
            &filtro(&vazio, "", false),
        );
        let decorrido = inicio.elapsed();
        assert_eq!(saida.len(), 19_999);
        assert!(decorrido.as_millis() < 50, "demorou {decorrido:?}");
    }
}
