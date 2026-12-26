//! Furo de porta ou janela que vem como malha (só com `OpcoesDoRevit::aceitar_furos_do_revit`).
//!
//! No Revit o fundo do furo da janela desce para o lado de fora, para a água escorrer, e o corpo do vão sai
//! como malha fechada, e não como bloco. A abertura do programa é um retângulo que atravessa a parede, então
//! o **peitoril vale pela altura do trecho plano** do fundo, e a queda até o ponto mais baixo vai no aviso.
//!
//! A malha é aceita quando é um **prisma ao longo do comprimento da parede**: duas laterais planas e
//! perpendiculares a ela, e todas as outras faces paralelas a ela. Com isso, o furo é o mesmo perfil em toda a
//! largura, e a leitura vira a de um polígono no plano (espessura, altura). Desse perfil só conta o pedaço
//! **entre as faces da parede**: o que passa delas não tira material nenhum, e no Revit a malha passa.

use std::collections::{HashMap, HashSet};

use modelo::{PontoPlanta, poligono_simples};

use super::geom::{TOLERANCIA_MM, cruzado, produto, proximo};
use super::tipos::MotivoReferencia;

/// Uma malha de faces planas, com os índices dos pontos a partir de zero (já conferidos por quem a leu).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Malha {
    pub pontos: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
}

/// Largura mínima, em mm, do trecho plano de um fundo inclinado. Barra a lasca de décimos de milímetro que
/// sobra na quina de um fundo todo inclinado. É fixa, e não parte da espessura, porque a rampa medida tem de 50
/// a 90 mm em qualquer parede: numa de 150 mm sobram 60, e o peitoril continua um só.
const LARGURA_MINIMA_DO_TRECHO_PLANO_MM: f64 = 20.0;

/// Quanto um ponto pode sair da reta entre os vizinhos, em mm, e ainda ser um ponto a mais nela. É o
/// arredondamento de quem escreveu o arquivo, bem menor que [`TOLERANCIA_MM`], para não engolir uma quina.
const FOLGA_DA_RETA_MM: f64 = 0.01;

/// Altura máxima, em mm, da marca do giro da folha no pé do vão da porta.
const ALTURA_DA_MARCA_DO_GIRO_MM: f64 = 1.0;

/// O furo lido, nas coordenadas da parede: `s` ao longo do comprimento, `n` na espessura e `z` a cota.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FuroLido {
    /// As duas laterais.
    pub s: [f64; 2],
    /// Até onde a malha vai de cada lado da espessura.
    pub n: [f64; 2],
    /// Cota do trecho plano do fundo.
    pub piso: f64,
    /// Cota do topo.
    pub topo: f64,
    /// Cota do ponto mais baixo do fundo entre as faces da parede. Igual ao `piso` no fundo todo plano.
    pub mais_baixo: f64,
}

/// Lê a malha (pontos em `s, n, z`) como um furo que atravessa a parede de faces em `lo` e `hi`.
pub(super) fn ler_furo(malha: &Malha, lo: f64, hi: f64) -> Result<FuroLido, MotivoReferencia> {
    let malha = soldar(malha);
    conferir_fechada(&malha)?;
    let (s, perfil) = perfil_do_prisma(&malha)?;
    let n = extremos(perfil.iter().map(|p| p[0]));
    conferir_travessia(n, [lo, hi])?;
    let (a, b) = (lo.max(n[0]), hi.min(n[1]));
    if b - a <= TOLERANCIA_MM {
        return Err(MotivoReferencia::DimensaoNula);
    }
    let (fundo, topos) = fundo_e_topo(&perfil, a, b)?;
    let topo = extremos(topos.into_iter());
    if !proximo(topo[0], topo[1]) {
        return Err(MotivoReferencia::TopoDoVaoNaoHorizontal);
    }
    let (piso, mais_baixo) = trecho_plano(&fundo)?;
    Ok(FuroLido {
        s,
        n,
        piso,
        topo: topo[1],
        mais_baixo,
    })
}

/// O furo de uma porta com a marca do giro da folha no chão, e quanto ela mede.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FuroComMarca {
    pub furo: FuroLido,
    /// Altura da marca, em mm.
    pub altura: f64,
    /// Quanto ela passa da lateral do vão, em mm (o maior dos dois lados).
    pub alem_da_lateral: f64,
}

/// Lê o furo de uma porta cujo pé tem a marca do giro da folha: uma faixa de até
/// [`ALTURA_DA_MARCA_DO_GIRO_MM`] que passa das laterais do vão. O resto da malha é o vão reto, como em
/// [`ler_furo`]. Toda recusa sem motivo dito é `LateraisDoVaoNaoRetas`.
pub(super) fn ler_furo_com_marca(
    malha: &Malha,
    lo: f64,
    hi: f64,
) -> Result<FuroComMarca, MotivoReferencia> {
    let recusa = || MotivoReferencia::LateraisDoVaoNaoRetas;
    let malha = soldar(malha);
    conferir_fechada(&malha)?;
    let usados: HashSet<usize> = malha.faces.iter().flatten().copied().collect();
    // Cotas do vão: `z[0]` é o pé (o trecho plano e a marca), `z[1]` o topo.
    let z = extremos(usados.iter().map(|&i| malha.pontos[i][2]));
    if z[1] - z[0] <= 100.0 {
        return Err(recusa());
    }
    let no_topo = |i: usize| proximo(malha.pontos[i][2], z[1]);
    let no_pe = |i: usize| malha.pontos[i][2] <= z[0] + ALTURA_DA_MARCA_DO_GIRO_MM + TOLERANCIA_MM;
    if usados.iter().any(|&i| !no_topo(i) && !no_pe(i)) {
        return Err(recusa());
    }
    // O retângulo do vão, pelos pontos do topo.
    let topo: Vec<usize> = usados.iter().copied().filter(|&i| no_topo(i)).collect();
    let s = extremos(topo.iter().map(|&i| malha.pontos[i][0]));
    let n = extremos(topo.iter().map(|&i| malha.pontos[i][1]));
    let (largura, profundidade) = (s[1] - s[0], n[1] - n[0]);
    if largura <= 2.0 * TOLERANCIA_MM || profundidade <= 2.0 * TOLERANCIA_MM {
        return Err(MotivoReferencia::DimensaoNula);
    }
    // As faces do topo somam a área do retângulo, e uma face que tem pontos no topo e no pé só fica num lado
    // do retângulo (é uma lateral ou uma face da parede, reta). A face toda no pé é a marca: não entra.
    let mut area_do_topo = 0.0;
    for face in &malha.faces {
        let no_topo_na_face = face.iter().filter(|&&i| no_topo(i)).count();
        if no_topo_na_face == 0 {
            continue;
        }
        let normal = normal_com_area(&malha, face);
        let area = produto(normal, normal).sqrt() / 2.0;
        if no_topo_na_face == face.len() {
            area_do_topo += area;
            continue;
        }
        let lados = [(0, s[0]), (0, s[1]), (1, n[0]), (1, n[1])];
        let num_lado_so = lados
            .iter()
            .any(|&(k, v)| face.iter().all(|&i| proximo(malha.pontos[i][k], v)));
        if !num_lado_so {
            return Err(recusa());
        }
    }
    let folga = 2.0 * TOLERANCIA_MM * (largura + profundidade);
    if (area_do_topo - largura * profundidade).abs() > folga {
        return Err(recusa());
    }
    conferir_travessia(n, [lo, hi])?;
    // A marca: o pé do vão, do ponto mais alto dele até a cota do pé.
    let pe: Vec<usize> = usados.iter().copied().filter(|&i| !no_topo(i)).collect();
    let altura = pe
        .iter()
        .map(|&i| malha.pontos[i][2])
        .fold(f64::NEG_INFINITY, f64::max)
        - z[0];
    if altura <= TOLERANCIA_MM {
        return Err(recusa());
    }
    let pe_s = extremos(pe.iter().map(|&i| malha.pontos[i][0]));
    let alem_da_lateral = (s[0] - pe_s[0]).max(pe_s[1] - s[1]).max(0.0);
    Ok(FuroComMarca {
        furo: FuroLido {
            s,
            n,
            piso: z[0],
            topo: z[1],
            mais_baixo: z[0],
        },
        altura,
        alem_da_lateral,
    })
}

/// Um vão que vai de `n[0]` a `n[1]` na espessura tem de estar na parede e atravessar as duas faces dela:
/// um recesso não é furo passante.
pub(super) fn conferir_travessia(n: [f64; 2], faces: [f64; 2]) -> Result<(), MotivoReferencia> {
    if n[1] < faces[0] - TOLERANCIA_MM || n[0] > faces[1] + TOLERANCIA_MM {
        return Err(MotivoReferencia::AberturaSaiDaParede);
    }
    if n[0] > faces[0] + TOLERANCIA_MM || n[1] < faces[1] - TOLERANCIA_MM {
        return Err(MotivoReferencia::VaoNaoAtravessa);
    }
    Ok(())
}

/// O menor e o maior valor.
pub(super) fn extremos(valores: impl Iterator<Item = f64>) -> [f64; 2] {
    valores.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], v| {
        [a.min(v), b.max(v)]
    })
}

/// A malha sem ponto repetido (0,1 mm), e sem a face que some com isso.
fn soldar(malha: &Malha) -> Malha {
    let mut pontos: Vec<[f64; 3]> = Vec::new();
    let novo: Vec<usize> = malha
        .pontos
        .iter()
        .map(|p| {
            let igual = |q: &[f64; 3]| (0..3).all(|k| proximo(p[k], q[k]));
            pontos.iter().position(igual).unwrap_or_else(|| {
                pontos.push(*p);
                pontos.len() - 1
            })
        })
        .collect();
    let faces = malha
        .faces
        .iter()
        .map(|f| {
            let mut f: Vec<usize> = f.iter().map(|&i| novo[i]).collect();
            f.dedup();
            while f.len() > 1 && f.first() == f.last() {
                f.pop();
            }
            f
        })
        .filter(|f| f.len() >= 3)
        .collect();
    Malha { pontos, faces }
}

/// As arestas de uma face, em volta.
fn arestas(face: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    (0..face.len()).map(|i| (face[i], face[(i + 1) % face.len()]))
}

/// A malha é a casca de um corpo só: cada aresta é de duas faces, uma em cada sentido, e dá para ir de
/// qualquer face a qualquer outra.
fn conferir_fechada(malha: &Malha) -> Result<(), MotivoReferencia> {
    let mut vistas: HashSet<(usize, usize)> = HashSet::new();
    let repetida = malha
        .faces
        .iter()
        .flat_map(|f| arestas(f))
        .any(|a| !vistas.insert(a));
    if vistas.is_empty() || repetida || vistas.iter().any(|&(a, b)| !vistas.contains(&(b, a))) {
        return Err(MotivoReferencia::MalhaDoVaoAberta);
    }
    // A raiz de cada ponto: pontos ligados por arestas acabam com a mesma.
    let mut raiz: Vec<usize> = (0..malha.pontos.len()).collect();
    fn achar(raiz: &mut [usize], mut i: usize) -> usize {
        while raiz[i] != i {
            raiz[i] = raiz[raiz[i]];
            i = raiz[i];
        }
        i
    }
    for &(a, b) in &vistas {
        let (a, b) = (achar(&mut raiz, a), achar(&mut raiz, b));
        raiz[a] = b;
    }
    let corpos: HashSet<usize> = vistas.iter().map(|&(a, _)| achar(&mut raiz, a)).collect();
    if corpos.len() > 1 {
        return Err(MotivoReferencia::MalhaDoVaoComVariosFuros);
    }
    Ok(())
}

/// As duas laterais (`s`) e o perfil `(n, z)` da malha, se ela é um prisma ao longo de `s`.
fn perfil_do_prisma(malha: &Malha) -> Result<([f64; 2], Vec<[f64; 2]>), MotivoReferencia> {
    let usados: HashSet<usize> = malha.faces.iter().flatten().copied().collect();
    let extensao = |k: usize| extremos(usados.iter().map(|&i| malha.pontos[i][k]));
    let (s, z) = (extensao(0), extensao(2));
    if s[1] - s[0] <= 2.0 * TOLERANCIA_MM {
        return Err(MotivoReferencia::DimensaoNula);
    }
    let na_lateral = |i: usize, k: usize| proximo(malha.pontos[i][0], s[k]);
    if usados
        .iter()
        .any(|&i| !na_lateral(i, 0) && !na_lateral(i, 1))
    {
        return Err(MotivoReferencia::LateraisDoVaoNaoRetas);
    }
    // Área das faces de cada lateral, área das outras e as arestas da primeira lateral.
    let mut area_da_lateral = [0.0; 2];
    let mut area_em_volta = 0.0;
    let mut da_lateral: HashSet<(usize, usize)> = HashSet::new();
    for face in &malha.faces {
        let normal = normal_com_area(malha, face);
        let area = produto(normal, normal).sqrt() / 2.0;
        if let Some(k) = (0..2).find(|&k| face.iter().all(|&i| na_lateral(i, k))) {
            area_da_lateral[k] += area;
            if k == 0 {
                da_lateral.extend(arestas(face));
            }
            continue;
        }
        if !paralela_ao_comprimento(malha, face) {
            // De frente para a espessura, a lateral é que não é reta. De frente para cima ou para baixo, é o
            // topo ou o fundo que sobe ao longo da parede.
            let meio = extremos(face.iter().map(|&i| malha.pontos[i][2]));
            return Err(if normal[1].abs() > normal[2].abs() {
                MotivoReferencia::LateraisDoVaoNaoRetas
            } else if meio[0] + meio[1] > z[0] + z[1] {
                MotivoReferencia::TopoDoVaoNaoHorizontal
            } else {
                MotivoReferencia::FundoDoVaoSemTrechoPlano
            });
        }
        area_em_volta += area;
    }
    // O contorno da lateral: as arestas que ela não divide com outra face dela.
    let contorno: Vec<(usize, usize)> = da_lateral
        .iter()
        .copied()
        .filter(|&(a, b)| !da_lateral.contains(&(b, a)))
        .collect();
    let seguinte: HashMap<usize, usize> = contorno.iter().copied().collect();
    let mut perfil = Vec::with_capacity(seguinte.len());
    if let Some(&inicio) = seguinte.keys().min() {
        let mut i = inicio;
        while let Some(&proximo) = seguinte.get(&i) {
            let p = malha.pontos[i];
            perfil.push([p[1], p[2]]);
            i = proximo;
            if i == inicio || perfil.len() > seguinte.len() {
                break;
            }
        }
    }
    let planta: Vec<PontoPlanta> = perfil
        .iter()
        .map(|p| PontoPlanta::novo(p[0], p[1]))
        .collect();
    if poligono_simples(&planta).is_err() {
        return Err(MotivoReferencia::MalhaDoVaoAberta);
    }
    // Sobrou contorno: a lateral tem um buraco (o vão é um tubo) ou são dois furos que se tocam.
    if perfil.len() != contorno.len() {
        return Err(MotivoReferencia::PerfilDoVaoComRecorte);
    }
    // As faces cobrem o prisma uma vez só. Dobra, aba ou face que atravessa o corpo aumentam a área.
    let (mut area, mut perimetro) = (0.0, 0.0);
    for i in 0..perfil.len() {
        let (a, b) = (perfil[i], perfil[(i + 1) % perfil.len()]);
        area += ((a[0] - perfil[0][0]) * (b[1] - perfil[0][1])
            - (b[0] - perfil[0][0]) * (a[1] - perfil[0][1]))
            / 2.0;
        perimetro += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    let largura = s[1] - s[0];
    let folga = 2.0 * TOLERANCIA_MM * (perimetro + largura);
    if area_da_lateral
        .iter()
        .any(|a| (a - area.abs()).abs() > folga)
        || (area_em_volta - perimetro * largura).abs() > folga
    {
        return Err(MotivoReferencia::MalhaDoVaoAberta);
    }
    Ok((s, perfil))
}

/// A normal da face, com o dobro da área como tamanho.
fn normal_com_area(malha: &Malha, face: &[usize]) -> [f64; 3] {
    let o = malha.pontos[face[0]];
    let v = |i: usize| {
        let p = malha.pontos[i];
        [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
    };
    let mut soma = [0.0; 3];
    for (a, b) in arestas(face) {
        let c = cruzado(v(a), v(b));
        soma = [soma[0] + c[0], soma[1] + c[1], soma[2] + c[2]];
    }
    soma
}

/// Se a face, vista de frente para a lateral, é uma linha (dentro de 0,1 mm).
fn paralela_ao_comprimento(malha: &Malha, face: &[usize]) -> bool {
    let p = |i: usize| [malha.pontos[i][1], malha.pontos[i][2]];
    let distancia = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let mais_longe = |de: [f64; 2]| {
        face.iter().map(|&i| p(i)).fold(de, |maior, q| {
            if distancia(de, q) > distancia(de, maior) {
                q
            } else {
                maior
            }
        })
    };
    let a = p(face[0]);
    let b = mais_longe(a);
    let a = mais_longe(b);
    let comprimento = distancia(a, b);
    comprimento <= TOLERANCIA_MM
        || face.iter().all(|&i| {
            let q = p(i);
            let fora = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
            fora.abs() / comprimento <= TOLERANCIA_MM
        })
}

/// Um trecho reto do fundo, de `n0` a `n1`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Trecho {
    n0: f64,
    z0: f64,
    n1: f64,
    z1: f64,
}

/// O fundo (em trechos, de `a` até `b`) e as cotas do topo do perfil entre as faces da parede.
fn fundo_e_topo(
    perfil: &[[f64; 2]],
    a: f64,
    b: f64,
) -> Result<(Vec<Trecho>, Vec<f64>), MotivoReferencia> {
    // Onde o perfil muda de aresta. Entre dois cortes, cada aresta passa inteira ou não passa.
    let mut cortes: Vec<f64> = perfil
        .iter()
        .map(|p| p[0])
        .filter(|n| *n > a + TOLERANCIA_MM && *n < b - TOLERANCIA_MM)
        .chain([a, b])
        .collect();
    cortes.sort_by(f64::total_cmp);
    cortes.dedup_by(|x, anterior| *x < b && *x - *anterior <= TOLERANCIA_MM);
    let mut fundo = Vec::new();
    let mut topos = Vec::new();
    for corte in cortes.windows(2) {
        let (n0, n1) = (corte[0], corte[1]);
        let meio = (n0 + n1) / 2.0;
        // As arestas que passam pelo meio do trecho, com a cota nele e nas duas pontas.
        let mut passam: Vec<(f64, f64, f64)> = Vec::new();
        for i in 0..perfil.len() {
            let (p, q) = (perfil[i], perfil[(i + 1) % perfil.len()]);
            if (p[0] < meio) == (q[0] < meio) {
                continue;
            }
            let cota = |n: f64| {
                let n = n.clamp(p[0].min(q[0]), p[0].max(q[0]));
                p[1] + (q[1] - p[1]) * (n - p[0]) / (q[0] - p[0])
            };
            passam.push((cota(meio), cota(n0), cota(n1)));
        }
        passam.sort_by(|x, y| x.0.total_cmp(&y.0));
        let [(_, z0, z1), (_, t0, t1)] = passam[..] else {
            return Err(MotivoReferencia::PerfilDoVaoComRecorte);
        };
        fundo.push(Trecho { n0, z0, n1, z1 });
        topos.extend([t0, t1]);
    }
    Ok((fundo, topos))
}

/// A cota do trecho plano do fundo e a do ponto mais baixo.
///
/// O fundo é aceito quando é todo plano, ou quando é plano a partir de uma face da parede (a de dentro) e, daí
/// até a outra face, **uma** rampa reta que desce. O trecho plano tem uma largura mínima
/// ([`LARGURA_MINIMA_DO_TRECHO_PLANO_MM`]). É a única forma em que ele não é um palpite: há um só, encosta numa face e
/// fica acima de tudo.
fn trecho_plano(fundo: &[Trecho]) -> Result<(f64, f64), MotivoReferencia> {
    let fundo = &juntar_em_linha(fundo);
    let cotas = extremos(fundo.iter().flat_map(|t| [t.z0, t.z1]));
    if proximo(cotas[0], cotas[1]) {
        return Ok((cotas[1], cotas[1]));
    }
    let ler = |fundo: &[Trecho]| {
        let piso = fundo[0].z0;
        let planos = fundo
            .iter()
            .take_while(|t| proximo(t.z0, piso) && proximo(t.z1, piso))
            .count();
        if planos == 0 {
            return None;
        }
        let rampa = &fundo[planos..];
        let (primeiro, ultimo) = (rampa.first()?, rampa.last()?);
        let desce = ultimo.z1 < piso;
        let largo = primeiro.n0 - fundo[0].n0 >= LARGURA_MINIMA_DO_TRECHO_PLANO_MM - TOLERANCIA_MM;
        let (a, b) = ([primeiro.n0, piso], [ultimo.n1, ultimo.z1]);
        (desce && largo && em_linha(rampa, a, b, TOLERANCIA_MM)).then_some((piso, ultimo.z1))
    };
    let ao_contrario: Vec<Trecho> = fundo
        .iter()
        .rev()
        .map(|t| Trecho {
            n0: -t.n1,
            z0: t.z1,
            n1: -t.n0,
            z1: t.z0,
        })
        .collect();
    if let Some(lido) = ler(fundo).or_else(|| ler(&ao_contrario)) {
        return Ok(lido);
    }
    // Numa rampa só, o trecho curto que sobra de um ponto soldado ao canto (0,1 mm) não é um trecho plano.
    let (primeiro, ultimo) = (fundo[0], fundo[fundo.len() - 1]);
    let (a, b) = ([primeiro.n0, primeiro.z0], [ultimo.n1, ultimo.z1]);
    let uma_rampa_so = em_linha(fundo, a, b, TOLERANCIA_MM);
    Err(
        if !uma_rampa_so && fundo.iter().any(|t| proximo(t.z0, t.z1)) {
            MotivoReferencia::FundoDoVaoIrregular
        } else {
            MotivoReferencia::FundoDoVaoSemTrechoPlano
        },
    )
}

/// Os trechos com os que seguem a mesma reta juntos num só. Um ponto a mais no contorno (do próprio fundo, ou de
/// um canto do topo, que também corta o fundo) não pode virar um trecho "plano" de décimos de milímetro.
fn juntar_em_linha(fundo: &[Trecho]) -> Vec<Trecho> {
    let mut juntos: Vec<Trecho> = Vec::with_capacity(fundo.len());
    // Onde começa, em `fundo`, o último trecho de `juntos`.
    let mut inicio = 0;
    for (i, t) in fundo.iter().enumerate() {
        if let Some(ultimo) = juntos.last_mut() {
            let (a, b) = ([ultimo.n0, ultimo.z0], [t.n1, t.z1]);
            if em_linha(&fundo[inicio..=i], a, b, FOLGA_DA_RETA_MM) {
                (ultimo.n1, ultimo.z1) = (t.n1, t.z1);
                continue;
            }
        }
        inicio = i;
        juntos.push(*t);
    }
    juntos
}

/// Se todos os trechos estão sobre a reta de `a` a `b`, dentro da folga na cota.
fn em_linha(trechos: &[Trecho], a: [f64; 2], b: [f64; 2], folga: f64) -> bool {
    let cota = |n: f64| a[1] + (b[1] - a[1]) * (n - a[0]) / (b[0] - a[0]);
    trechos
        .iter()
        .all(|t| (t.z0 - cota(t.n0)).abs() <= folga && (t.z1 - cota(t.n1)).abs() <= folga)
}

#[cfg(test)]
mod testes {
    use super::*;
    use MotivoReferencia::*;

    /// Faces da parede de todos os testes: 200 mm de espessura.
    const LO: f64 = 0.0;
    const HI: f64 = 200.0;

    /// O perfil `(n, z)` levado de `s0` a `s1`, em faces inteiras.
    fn prisma(perfil: &[(f64, f64)], s0: f64, s1: f64) -> Malha {
        let n = perfil.len();
        let mut faces = vec![(0..n).collect::<Vec<_>>(), (n..2 * n).rev().collect()];
        faces.extend((0..n).map(|i| vec![(i + 1) % n, i, i + n, (i + 1) % n + n]));
        Malha {
            pontos: [s0, s1]
                .iter()
                .flat_map(|s| perfil.iter().map(move |(n, z)| [*s, *n, *z]))
                .collect(),
            faces,
        }
    }

    /// Lê a malha, e confere que o resultado não depende de como o arquivo a escreve nem de que lado da
    /// parede é o de fora.
    fn ler(malha: &Malha) -> Result<FuroLido, MotivoReferencia> {
        let resultado = ler_furo(malha, LO, HI);
        let com_faces = |faces: Vec<Vec<usize>>| Malha {
            faces,
            ..malha.clone()
        };
        let mut outras = vec![
            // Todas as faces viradas para dentro, e as faces em outra ordem.
            com_faces(
                malha
                    .faces
                    .iter()
                    .map(|f| f.iter().rev().copied().collect())
                    .collect(),
            ),
            com_faces(malha.faces.iter().rev().cloned().collect()),
            com_faces(
                malha
                    .faces
                    .iter()
                    .map(|f| [&f[1..], &f[..1]].concat())
                    .collect(),
            ),
        ];
        // Cada face com os próprios pontos, sem dividir nenhum.
        let mut soltos = Malha {
            pontos: Vec::new(),
            faces: Vec::new(),
        };
        for f in &malha.faces {
            let inicio = soltos.pontos.len();
            soltos.pontos.extend(f.iter().map(|&i| malha.pontos[i]));
            soltos.faces.push((inicio..soltos.pontos.len()).collect());
        }
        outras.push(soltos);
        for (k, outra) in outras.iter().enumerate() {
            assert_eq!(ler_furo(outra, LO, HI), resultado, "variante {k}");
        }
        // O outro lado da parede: n vira -n.
        let espelho = Malha {
            pontos: malha.pontos.iter().map(|p| [p[0], -p[1], p[2]]).collect(),
            ..malha.clone()
        };
        let esperado = resultado.clone().map(|f| FuroLido {
            n: [-f.n[1], -f.n[0]],
            ..f
        });
        assert_eq!(ler_furo(&espelho, -HI, -LO), esperado, "espelhada");
        resultado
    }

    fn ler_perfil(perfil: &[(f64, f64)]) -> Result<FuroLido, MotivoReferencia> {
        ler(&prisma(perfil, 1000.0, 1800.0))
    }

    /// Plano na cota 900 da face de dentro (n = -100) até n = 120; dali desce 60 mm em 100 mm.
    const INCLINADO: [(f64, f64); 5] = [
        (-100.0, 900.0),
        (120.0, 900.0),
        (220.0, 840.0),
        (220.0, 2100.0),
        (-100.0, 2100.0),
    ];

    #[test]
    fn o_peitoril_e_o_trecho_plano_e_a_queda_vai_ate_a_face_da_parede() {
        let f = ler_perfil(&INCLINADO).expect("aceita");
        assert_eq!((f.s, f.n), ([1000.0, 1800.0], [-100.0, 220.0]));
        assert_eq!((f.piso, f.topo), (900.0, 2100.0));
        // A rampa vai até n = 220, mas a parede acaba em 200: 80 mm de rampa a 0,6 são 48 mm.
        assert!((f.mais_baixo - 852.0).abs() < 1e-9, "{f:?}");
    }

    #[test]
    fn bloco_reto_e_rampa_so_por_fora_da_parede_tem_fundo_plano() {
        let bloco = [(0.0, 900.0), (200.0, 900.0), (200.0, 2100.0), (0.0, 2100.0)];
        let f = ler_perfil(&bloco).expect("bloco");
        assert_eq!((f.piso, f.mais_baixo, f.topo), (900.0, 900.0, 2100.0));
        let por_fora = [
            (0.0, 900.0),
            (200.0, 900.0),
            (500.0, 700.0),
            (500.0, 2100.0),
            (0.0, 2100.0),
        ];
        let f = ler_perfil(&por_fora).expect("rampa por fora");
        assert_eq!((f.piso, f.mais_baixo), (900.0, 900.0));
    }

    #[test]
    fn queda_de_ate_um_decimo_e_fundo_plano() {
        let com_queda = |q: f64| {
            ler_perfil(&[
                (0.0, 900.0),
                (100.0, 900.0),
                (200.0, 900.0 - q),
                (200.0, 2100.0),
                (0.0, 2100.0),
            ])
            .expect("aceita")
        };
        assert_eq!(com_queda(0.09).mais_baixo, 900.0);
        assert!((com_queda(0.2).mais_baixo - 899.8).abs() < 1e-9);
    }

    #[test]
    fn fundo_todo_inclinado_dentro_da_parede_e_recusado() {
        let rampa = |n0: f64| {
            [
                (-300.0, 900.0),
                (n0, 900.0),
                (220.0, 700.0),
                (220.0, 2100.0),
                (-300.0, 2100.0),
            ]
        };
        // O trecho plano existe na malha, mas acaba na face da parede ou antes dela.
        for n0 in [-200.0, -50.0, 0.0] {
            assert_eq!(
                ler_perfil(&rampa(n0)),
                Err(FundoDoVaoSemTrechoPlano),
                "{n0}"
            );
        }
        // O trecho plano tem de ter 20 mm, seja qual for a espessura da parede.
        for n0 in [20.0, 70.0, 100.0] {
            assert_eq!(ler_perfil(&rampa(n0)).map(|f| f.piso), Ok(900.0), "{n0}");
        }
        for n0 in [0.5, 19.0] {
            assert_eq!(ler_perfil(&rampa(n0)), Err(FundoDoVaoIrregular), "{n0}");
        }
    }

    #[test]
    fn ponto_a_mais_na_mesma_reta_nao_muda_a_resposta() {
        // O fundo, de fora a fora, com pontos a mais em cada trecho: no meio, e bem perto de cada ponta.
        let com_pontos = |fundo: &[(f64, f64)]| {
            let mut p = Vec::new();
            for w in fundo.windows(2) {
                let ((n0, z0), (n1, z1)) = (w[0], w[1]);
                for t in [0.0, 0.0005, 0.002, 0.01, 0.1, 0.5, 0.9, 0.998, 0.9995] {
                    p.push((n0 + (n1 - n0) * t, z0 + (z1 - z0) * t));
                }
            }
            p.extend(fundo.last());
            p
        };
        let fechado = |mut fundo: Vec<(f64, f64)>| {
            fundo.extend([(200.0, 2100.0), (0.0, 2100.0)]);
            ler_perfil(&fundo)
        };
        for (caso, fundo) in [
            ("todo plano", vec![(0.0, 900.0), (200.0, 900.0)]),
            ("todo inclinado", vec![(0.0, 900.0), (200.0, 850.0)]),
            ("inclinação leve", vec![(0.0, 900.0), (200.0, 899.0)]),
            // Sem juntar os trechos, o ponto a 105,5 mm (0,08 mm abaixo) alargaria o trecho plano até a metade, e o
            // do meio da inclinação de 0,15 mm viraria um trecho plano de meia parede.
            (
                "plano estreito e rampa leve",
                vec![(0.0, 900.0), (95.0, 900.0), (200.0, 899.2)],
            ),
            ("inclinação mínima", vec![(0.0, 900.0), (200.0, 899.85)]),
            (
                "plano e rampa",
                vec![(0.0, 900.0), (120.0, 900.0), (200.0, 854.0)],
            ),
            (
                "plano estreito",
                vec![(0.0, 900.0), (60.0, 900.0), (200.0, 854.0)],
            ),
            (
                "rampa quebrada",
                vec![(0.0, 900.0), (120.0, 900.0), (160.0, 890.0), (200.0, 854.0)],
            ),
        ] {
            let (sem, com) = (fechado(fundo.clone()), fechado(com_pontos(&fundo)));
            match (&sem, &com) {
                // O ponto a 0,1 mm do canto é soldado a ele, e o canto anda até isso.
                (Ok(a), Ok(b)) => assert!(
                    a.piso == b.piso && proximo(a.mais_baixo, b.mais_baixo),
                    "{caso}: {a:?} {b:?}"
                ),
                _ => assert_eq!(sem, com, "{caso}"),
            }
        }
        // Um canto do topo também corta o fundo: o rebaixo por fora da parede não muda nada.
        let inclinado = [
            (0.0, 900.0),
            (200.0, 850.0),
            (200.0, 2100.0),
            (0.4, 2100.0),
            (0.0, 2100.0),
        ];
        assert_eq!(ler_perfil(&inclinado), Err(FundoDoVaoSemTrechoPlano));
    }

    #[test]
    fn fundo_que_nao_diz_qual_e_o_trecho_plano_e_recusado() {
        let com_fundo = |fundo: &[(f64, f64)]| {
            let mut p = fundo.to_vec();
            p.extend([(200.0, 2100.0), (0.0, 2100.0)]);
            ler_perfil(&p)
        };
        for (caso, fundo) in [
            (
                "degrau",
                vec![(0.0, 900.0), (100.0, 900.0), (100.0, 850.0), (200.0, 850.0)],
            ),
            (
                "plano, rampa, plano",
                vec![(0.0, 900.0), (80.0, 900.0), (120.0, 850.0), (200.0, 850.0)],
            ),
            (
                "rampa que sobe",
                vec![(0.0, 900.0), (100.0, 900.0), (200.0, 950.0)],
            ),
            (
                "plano no meio",
                vec![(0.0, 850.0), (50.0, 900.0), (150.0, 900.0), (200.0, 850.0)],
            ),
            (
                "rampa quebrada",
                vec![(0.0, 900.0), (100.0, 900.0), (150.0, 890.0), (200.0, 850.0)],
            ),
            (
                "calha",
                vec![
                    (0.0, 900.0),
                    (50.0, 900.0),
                    (100.0, 850.0),
                    (150.0, 900.0),
                    (200.0, 900.0),
                ],
            ),
        ] {
            assert_eq!(com_fundo(&fundo), Err(FundoDoVaoIrregular), "{caso}");
        }
    }

    #[test]
    fn topo_tem_de_ser_horizontal_dentro_da_parede() {
        let com_topo = |topo: &[(f64, f64)]| {
            let mut p = vec![(-50.0, 0.0), (250.0, 0.0)];
            p.extend(topo);
            ler_perfil(&p)
        };
        let inclinado = com_topo(&[(250.0, 2100.0), (-50.0, 2050.0)]);
        assert_eq!(inclinado, Err(TopoDoVaoNaoHorizontal));
        // Porta com um rebaixo de 15 mm no topo: dentro da parede, ou a partir da face dela.
        let rebaixo =
            |n: f64| com_topo(&[(250.0, 2100.0), (n, 2100.0), (n, 2085.0), (-50.0, 2085.0)]);
        assert_eq!(rebaixo(90.0), Err(TopoDoVaoNaoHorizontal));
        assert_eq!(rebaixo(0.0).map(|f| f.topo), Ok(2100.0));
        assert_eq!(rebaixo(-20.0).map(|f| f.topo), Ok(2100.0));
    }

    #[test]
    fn lateral_ou_topo_que_muda_ao_longo_da_parede_e_recusado() {
        let mudar = |quais: &[usize], k: usize, quanto: f64| {
            let mut m = prisma(&INCLINADO, 1000.0, 1800.0);
            for &i in quais {
                m.pontos[i][k] += quanto;
            }
            ler(&m)
        };
        // Pontos 5 a 9 são os da segunda lateral, na ordem do perfil.
        assert_eq!(
            mudar(&[8, 9], 0, 50.0),
            Err(LateraisDoVaoNaoRetas),
            "lateral inclinada"
        );
        assert_eq!(
            mudar(&[5, 9], 0, 50.0),
            Err(LateraisDoVaoNaoRetas),
            "lateral torta"
        );
        assert_eq!(
            mudar(&[8, 9], 2, 50.0),
            Err(TopoDoVaoNaoHorizontal),
            "topo que sobe"
        );
        assert_eq!(
            mudar(&[5, 6, 7], 2, 50.0),
            Err(FundoDoVaoSemTrechoPlano),
            "fundo que sobe"
        );
        assert_eq!(
            mudar(&[5, 9], 1, 50.0),
            Err(LateraisDoVaoNaoRetas),
            "frente torta"
        );
        // Dentro da tolerância, continua reta.
        assert!(mudar(&[8, 9], 0, 0.09).is_ok());
        assert_eq!(mudar(&[8, 9], 0, 0.11), Err(LateraisDoVaoNaoRetas));
        // Girado na planta em relação à parede.
        let mut m = prisma(&INCLINADO, -400.0, 400.0);
        let (s, c) = 2f64.to_radians().sin_cos();
        for p in &mut m.pontos {
            *p = [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]];
        }
        assert_eq!(ler(&m), Err(LateraisDoVaoNaoRetas), "girado");
    }

    #[test]
    fn vao_em_arco_e_recusado() {
        // O contorno está no plano (s, z), e a malha vai na espessura.
        let mut contorno = vec![(1000.0, 0.0), (1800.0, 0.0)];
        for k in 0..=8 {
            let (s, c) = (std::f64::consts::PI * f64::from(k) / 8.0).sin_cos();
            contorno.push((1400.0 + 400.0 * c, 2000.0 + 400.0 * s));
        }
        let mut m = prisma(&contorno, -50.0, 250.0);
        for p in &mut m.pontos {
            *p = [p[1], p[0], p[2]];
        }
        assert_eq!(ler(&m), Err(LateraisDoVaoNaoRetas));
    }

    #[test]
    fn tem_de_atravessar_a_parede() {
        let de_ate =
            |n0: f64, n1: f64| ler_perfil(&[(n0, 900.0), (n1, 900.0), (n1, 2100.0), (n0, 2100.0)]);
        assert!(de_ate(0.05, 199.95).is_ok());
        assert_eq!(de_ate(0.0, 150.0), Err(VaoNaoAtravessa));
        assert_eq!(de_ate(50.0, 200.0), Err(VaoNaoAtravessa));
        assert_eq!(de_ate(0.0, 199.8), Err(VaoNaoAtravessa));
        assert_eq!(de_ate(200.0, 400.0), Err(VaoNaoAtravessa));
        assert_eq!(de_ate(250.0, 400.0), Err(AberturaSaiDaParede));
    }

    #[test]
    fn malha_aberta_ou_que_se_cruza_e_recusada() {
        let boa = prisma(&INCLINADO, 1000.0, 1800.0);
        for i in 0..boa.faces.len() {
            let mut m = boa.clone();
            m.faces.remove(i);
            assert_eq!(ler(&m), Err(MalhaDoVaoAberta), "sem a face {i}");
            let mut m = boa.clone();
            m.faces.push(boa.faces[i].clone());
            assert_eq!(ler(&m), Err(MalhaDoVaoAberta), "face {i} repetida");
            let mut m = boa.clone();
            m.faces[i].reverse();
            assert_eq!(ler(&m), Err(MalhaDoVaoAberta), "face {i} virada");
        }
        // Perfil em gravata: a casca é fechada, mas atravessa a si mesma.
        let gravata = [(0.0, 900.0), (200.0, 2100.0), (200.0, 900.0), (0.0, 2100.0)];
        assert_eq!(ler_perfil(&gravata), Err(MalhaDoVaoAberta));
        // Lateral que se dobra: um ponto dela puxado para fora do contorno, no mesmo plano.
        let mut m = prisma(
            &[(0.0, 900.0), (200.0, 900.0), (200.0, 2100.0), (0.0, 2100.0)],
            0.0,
            800.0,
        );
        m.pontos.push([0.0, 400.0, 1500.0]);
        m.faces[0] = vec![0, 1, 8];
        m.faces
            .extend([vec![1, 2, 8], vec![2, 3, 8], vec![3, 0, 8]]);
        assert_eq!(ler(&m), Err(MalhaDoVaoAberta));
        let vazia = Malha {
            pontos: Vec::new(),
            faces: Vec::new(),
        };
        assert_eq!(ler(&vazia), Err(MalhaDoVaoAberta));
    }

    #[test]
    fn dois_furos_tubo_e_recorte_sao_recusados() {
        let bloco = [(0.0, 900.0), (200.0, 900.0), (200.0, 2100.0), (0.0, 2100.0)];
        let mut dois = prisma(&bloco, 0.0, 800.0);
        let outro = prisma(&bloco, 1000.0, 1800.0);
        let n = dois.pontos.len();
        dois.pontos.extend(&outro.pontos);
        dois.faces.extend(
            outro
                .faces
                .iter()
                .map(|f| f.iter().map(|i| i + n).collect()),
        );
        assert_eq!(ler(&dois), Err(MalhaDoVaoComVariosFuros));

        // Recorte que entra por uma face da parede, a meia altura.
        let recorte = [
            (0.0, 900.0),
            (200.0, 900.0),
            (200.0, 1400.0),
            (100.0, 1400.0),
            (100.0, 1600.0),
            (200.0, 1600.0),
            (200.0, 2100.0),
            (0.0, 2100.0),
        ];
        assert_eq!(ler_perfil(&recorte), Err(PerfilDoVaoComRecorte));

        // Um bloco com outro vazado no meio, de lateral a lateral.
        let de_dentro = [
            (50.0, 1200.0),
            (150.0, 1200.0),
            (150.0, 1800.0),
            (50.0, 1800.0),
        ];
        let (fora, dentro) = (prisma(&bloco, 0.0, 800.0), prisma(&de_dentro, 0.0, 800.0));
        let mut tubo = Malha {
            pontos: [fora.pontos.clone(), dentro.pontos.clone()].concat(),
            faces: fora.faces[2..].to_vec(),
        };
        tubo.faces.extend(
            dentro.faces[2..]
                .iter()
                .map(|f| f.iter().rev().map(|i| i + 8).collect()),
        );
        for i in 0..4 {
            let j = (i + 1) % 4;
            tubo.faces.push(vec![i, j, j + 8, i + 8]);
            tubo.faces.push(vec![j + 4, i + 4, i + 12, j + 12]);
        }
        assert_eq!(ler(&tubo), Err(PerfilDoVaoComRecorte));
    }

    #[test]
    fn malha_sem_volume_e_recusada() {
        let bloco = [(0.0, 900.0), (200.0, 900.0), (200.0, 2100.0), (0.0, 2100.0)];
        assert_eq!(ler(&prisma(&bloco, 1000.0, 1000.15)), Err(DimensaoNula));
        assert!(ler(&prisma(&bloco, 1000.0, 1000.05)).is_err());
    }

    /// O perfil `(s, z)` levado de `n0` a `n1`, na espessura: o vão de uma porta com a marca no pé.
    fn na_espessura(perfil: &[(f64, f64)], n0: f64, n1: f64) -> Malha {
        let n = perfil.len();
        let mut faces = vec![(0..n).collect::<Vec<_>>(), (n..2 * n).rev().collect()];
        faces.extend((0..n).map(|i| vec![(i + 1) % n, i, i + n, (i + 1) % n + n]));
        Malha {
            pontos: [n0, n1]
                .iter()
                .flat_map(|n| perfil.iter().map(move |(s, z)| [*s, *n, *z]))
                .collect(),
            faces,
        }
    }

    /// O vão de 1000 a 1800 com a marca de `altura` mm no pé, que passa `alem[0]` à esquerda e `alem[1]` à
    /// direita, e o topo em `topo`, entre as faces `n` da malha.
    fn com_marca(altura: f64, alem: [f64; 2], topo: f64, n: [f64; 2]) -> Malha {
        let [esq, dir] = alem;
        let (e, d) = (1000.0 - esq, 1800.0 + dir);
        let mut perfil = vec![(e, 0.0), (d, 0.0)];
        if dir > 0.0 {
            perfil.extend([(d, altura), (1800.0, altura)]);
        }
        perfil.extend([(1800.0, topo), (1000.0, topo)]);
        if esq > 0.0 {
            perfil.extend([(1000.0, altura), (e, altura)]);
        }
        na_espessura(&perfil, n[0], n[1])
    }

    const ENTRE_AS_FACES: [f64; 2] = [-50.0, 250.0];

    #[test]
    fn a_marca_do_giro_no_pe_do_vao_e_aceita_e_medida() {
        let m = com_marca(1.0, [20.0, 20.0], 2100.0, ENTRE_AS_FACES);
        assert_eq!(
            ler_furo_com_marca(&m, LO, HI),
            Ok(FuroComMarca {
                furo: FuroLido {
                    s: [1000.0, 1800.0],
                    n: [-50.0, 250.0],
                    piso: 0.0,
                    topo: 2100.0,
                    mais_baixo: 0.0,
                },
                altura: 1.0,
                alem_da_lateral: 20.0,
            })
        );
        // O leitor comum recusa esta mesma malha: é o caso que a marca existe para cobrir.
        assert_eq!(ler_furo(&m, LO, HI), Err(LateraisDoVaoNaoRetas));
    }

    #[test]
    fn a_marca_so_vale_ate_1_mm_de_altura() {
        let com_altura = |altura: f64| com_marca(altura, [20.0, 20.0], 2100.0, ENTRE_AS_FACES);
        assert!(ler_furo_com_marca(&com_altura(1.05), LO, HI).is_ok());
        assert_eq!(
            ler_furo_com_marca(&com_altura(1.2), LO, HI),
            Err(LateraisDoVaoNaoRetas)
        );
        // Com 0,05 mm, a marca some na soldagem dos pontos: o que importa é ser recusada.
        assert!(ler_furo_com_marca(&com_altura(0.05), LO, HI).is_err());
    }

    #[test]
    fn a_marca_de_um_lado_so_e_aceita_com_o_alem_do_lado_dela() {
        for (alem, esperado) in [([20.0, 0.0], 20.0), ([0.0, 20.0], 20.0)] {
            let m = com_marca(1.0, alem, 2100.0, ENTRE_AS_FACES);
            let f = ler_furo_com_marca(&m, LO, HI).expect("aceita");
            assert_eq!(
                (f.furo.s, f.altura, f.alem_da_lateral),
                ([1000.0, 1800.0], 1.0, esperado),
                "{alem:?}"
            );
        }
    }

    #[test]
    fn lateral_inclinada_acima_da_marca_e_recusada() {
        // O topo da lateral esquerda vai de 1000 no pé a 1700 no alto: não é uma lateral reta.
        let perfil = [
            (980.0, 0.0),
            (1820.0, 0.0),
            (1820.0, 1.0),
            (1800.0, 1.0),
            (1800.0, 2100.0),
            (1700.0, 2100.0),
            (1000.0, 1.0),
            (980.0, 1.0),
        ];
        let m = na_espessura(&perfil, ENTRE_AS_FACES[0], ENTRE_AS_FACES[1]);
        assert_eq!(ler_furo_com_marca(&m, LO, HI), Err(LateraisDoVaoNaoRetas));
    }

    #[test]
    fn nao_atravessa_a_parede_e_recusado() {
        let m = com_marca(1.0, [20.0, 20.0], 2100.0, [50.0, 250.0]);
        assert_eq!(ler_furo_com_marca(&m, LO, HI), Err(VaoNaoAtravessa));
    }

    #[test]
    fn malha_sem_uma_face_e_recusada() {
        let boa = com_marca(1.0, [20.0, 20.0], 2100.0, ENTRE_AS_FACES);
        for i in 0..boa.faces.len() {
            let mut m = boa.clone();
            m.faces.remove(i);
            assert_eq!(
                ler_furo_com_marca(&m, LO, HI),
                Err(MalhaDoVaoAberta),
                "sem a face {i}"
            );
        }
    }

    #[test]
    fn vao_de_100_mm_de_altura_ou_menos_e_recusado() {
        let com_topo = |topo: f64| com_marca(1.0, [20.0, 20.0], topo, ENTRE_AS_FACES);
        assert_eq!(
            ler_furo_com_marca(&com_topo(100.0), LO, HI),
            Err(LateraisDoVaoNaoRetas)
        );
        assert!(ler_furo_com_marca(&com_topo(101.0), LO, HI).is_ok());
    }

    /// A malha de `com_marca` com as faces trocadas por triângulos escritos à mão. Os índices são os de
    /// `com_marca`: 0 a 7 no perfil de `n0` (a face 0, na ordem do perfil) e 8 a 15 no de `n1` (a face 1, na
    /// ordem invertida). Cada lateral `[a, b, c, d]` vira `[a, b, c]` e `[a, c, d]`.
    #[test]
    fn a_marca_em_triangulos_da_o_mesmo_que_em_faces_inteiras() {
        let inteira = com_marca(1.0, [20.0, 20.0], 2100.0, ENTRE_AS_FACES);
        let ponta_de_baixo: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 3],
            [0, 3, 6],
            [0, 6, 7],
            [6, 3, 4],
            [6, 4, 5],
        ];
        let mut faces: Vec<Vec<usize>> = ponta_de_baixo
            .iter()
            .map(|t| vec![t[0], t[1], t[2]])
            .collect();
        faces.extend(
            ponta_de_baixo
                .iter()
                .map(|t| vec![t[0] + 8, t[2] + 8, t[1] + 8]),
        );
        for i in 0..8 {
            let j = (i + 1) % 8;
            faces.push(vec![j, i, i + 8]);
            faces.push(vec![j, i + 8, j + 8]);
        }
        let em_triangulos = Malha {
            faces,
            ..inteira.clone()
        };
        let esperado = ler_furo_com_marca(&inteira, LO, HI);
        assert!(esperado.is_ok(), "{esperado:?}");
        assert_eq!(ler_furo_com_marca(&em_triangulos, LO, HI), esperado);
    }
}
