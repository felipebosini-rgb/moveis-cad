//! Reconhecimento de aberturas (portas de giro, portas de correr, janelas e vãos livres)
//! a partir das paredes e vãos candidatos do D1 (regras ABE-01 a ABE-09).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use modelo::{Fase, LadoPorta, PontoPlanta, SentidoAbertura, TipoAbertura};

use crate::indice::Caixa2D;
use crate::paredes::distancia_ponto_segmento;
use crate::perfil::{ClasseCamada, PerfilDeReconhecimento};
use crate::preparo::{ArcoExtraido, DesenhoPreparado, SegmentoExtraido, TextoExtraido};
use crate::tipos::{
    AberturaProposta, Aviso, Certeza, CodigoAviso, CodigoDeMotivo, Origem, OrigemValor,
    ParedeProposta, ReferenciaEntidade, VaoCandidato,
};

const RAIO_PORTA_MIN_MM: f64 = 500.0;
const RAIO_PORTA_MAX_MM: f64 = 1200.0;
const VARREDURA_PORTA_MIN_GRAUS: f64 = 80.0;
const VARREDURA_PORTA_MAX_GRAUS: f64 = 100.0;
const DIST_TEXTO_ABERTURA_MM: f64 = 1500.0;
/// ABE-02: o centro do arco fica a até `espessura + 180` mm de uma ponta do vão, medido nas faces.
/// Desvio deliberado da especificação, que pedia 30 mm: nos DWG reais a dobradiça fica recuada do
/// canto da face de 56 a 242 mm, e com 30 mm nenhuma porta era reconhecida. Decisão do dono do
/// produto (vale o que acerta nos reais). Nos 7 reais, nenhum arco de porta cai entre 242 e 400 mm,
/// então o valor exato dentro dessa faixa não muda o resultado.
const RECUO_CENTRO_ARCO_MM: f64 = 180.0;
/// ABE-02: a folha (raio, ou soma dos raios em duas folhas) difere da largura do vão em até 60 mm.
const TOL_FOLHA_VAO_MM: f64 = 60.0;
/// ABE-06: tolerância, em mm, entre a largura escrita e a medida do vão.
const TOLERANCIA_LARGURA_ESCRITA_MM: f64 = 20.0;

/// Resultado do reconhecimento de aberturas (unifica paredes separadas por vãos).
pub struct ResultadoAberturas {
    pub paredes: Vec<ParedeProposta>,
    pub aberturas: Vec<AberturaProposta>,
    pub avisos: Vec<Aviso>,
}

/// Executa ABE-01 a ABE-09: une paredes colineares separadas por vãos candidatos e classifica
/// cada vão como porta de giro, porta de correr, janela ou vão livre.
pub fn reconhecer_aberturas(
    desenho: &DesenhoPreparado,
    paredes_originais: &[ParedeProposta],
    vaos: &[VaoCandidato],
    perfil: &PerfilDeReconhecimento,
) -> ResultadoAberturas {
    if vaos.is_empty() {
        let avisos = detectar_simbolos_soltos(&desenho.arcos, &[]);
        return ResultadoAberturas {
            paredes: paredes_originais.to_vec(),
            aberturas: Vec::new(),
            avisos,
        };
    }

    // ABE-01: agrupa paredes conectadas por vãos candidatos usando Union-Find
    let n = paredes_originais.len();
    let mut pai: Vec<usize> = (0..n).collect();
    fn achar(pai: &mut [usize], mut x: usize) -> usize {
        while pai[x] != x {
            pai[x] = pai[pai[x]];
            x = pai[x];
        }
        x
    }
    for v in vaos {
        if let (Some(a), Some(b)) = (v.parede_antes, v.parede_depois)
            && a < n
            && b < n
        {
            let ra = achar(&mut pai, a);
            let rb = achar(&mut pai, b);
            if ra != rb {
                let (menor, maior) = if ra < rb { (ra, rb) } else { (rb, ra) };
                pai[maior] = menor;
            }
        }
    }

    // Agrupa índices de paredes por raiz
    let mut grupos: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        let r = achar(&mut pai, i);
        grupos.entry(r).or_default().push(i);
    }

    // Constrói paredes unificadas e mapa raiz -> índice da parede unificada
    let mut paredes_unificadas: Vec<ParedeProposta> = Vec::with_capacity(grupos.len());
    let mut raiz_para_nova: BTreeMap<usize, usize> = BTreeMap::new();

    for (raiz, membros) in &grupos {
        let nova_idx = paredes_unificadas.len();
        raiz_para_nova.insert(*raiz, nova_idx);
        if membros.len() == 1 {
            paredes_unificadas.push(paredes_originais[membros[0]].clone());
        } else {
            paredes_unificadas.push(unir_cadeia_paredes(paredes_originais, membros));
        }
    }

    let mut arcos_usados = vec![false; desenho.arcos.len()];
    let mut aberturas: Vec<AberturaProposta> = Vec::new();

    // ABE-02: cada arco fica com o vão a que está mais perto, e não com o primeiro vão da ordem do
    // desenho. Por isso os vãos com arco mais perto são classificados primeiro.
    let mut fila: Vec<(f64, usize, usize)> = Vec::new();
    for (k, vao) in vaos.iter().enumerate() {
        let Some(p_antes) = vao.parede_antes else {
            continue;
        };
        if p_antes >= n {
            continue;
        }
        let raiz = achar(&mut pai, p_antes);
        let Some(&parede_idx) = raiz_para_nova.get(&raiz) else {
            continue;
        };
        let distancia = distancia_arco_mais_perto(desenho, &paredes_unificadas[parede_idx], vao)
            .unwrap_or(f64::INFINITY);
        fila.push((distancia, k, parede_idx));
    }
    fila.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));

    // Segmentos que podem entrar em algum vão, na ordem do desenho. Feita uma vez, em vez de
    // conferir a classe e o comprimento de todos os segmentos para cada vão. A condição é a
    // negação exata do que `segmentos_paralelos_no_vao` conferia (um comprimento NaN continua
    // passando).
    let segs_candidatos: Vec<&SegmentoExtraido> = desenho
        .segmentos
        .iter()
        .filter(|s| {
            !matches!(s.classe, ClasseCamada::Parede | ClasseCamada::Ignorar)
                && !matches!(s.comprimento().partial_cmp(&100.0), Some(Ordering::Less))
        })
        .collect();

    for (_, k, parede_idx) in fila {
        let parede = &paredes_unificadas[parede_idx];
        let abertura = classificar_vao(
            desenho,
            parede_idx,
            parede,
            &vaos[k],
            perfil,
            &mut arcos_usados,
            &segs_candidatos,
        );
        aberturas.push(abertura);
    }

    // Ordenação determinística de aberturas
    aberturas.sort_by(|a, b| {
        a.parede
            .cmp(&b.parede)
            .then_with(|| a.posicao.total_cmp(&b.posicao))
            .then_with(|| a.largura.total_cmp(&b.largura))
    });

    // ABE-09: símbolos de porta soltos (não casados com nenhum vão)
    let avisos = detectar_simbolos_soltos(&desenho.arcos, &arcos_usados);

    ResultadoAberturas {
        paredes: paredes_unificadas,
        aberturas,
        avisos,
    }
}

fn unir_cadeia_paredes(paredes: &[ParedeProposta], membros: &[usize]) -> ParedeProposta {
    // Direção média ponderada pelo comprimento
    let (mut sx, mut sy) = (0.0, 0.0);
    let mut soma_peso = 0.0;
    for &idx in membros {
        let p = &paredes[idx];
        let mut dx = p.fim.x - p.inicio.x;
        let mut dy = p.fim.y - p.inicio.y;
        if dx < -1e-6 || (dx.abs() <= 1e-6 && dy < -1e-6) {
            dx = -dx;
            dy = -dy;
        }
        let l = dx.hypot(dy).max(1.0);
        sx += dx;
        sy += dy;
        soma_peso += l;
    }
    let norm = sx.hypot(sy).max(1e-9);
    let ux = sx / norm;
    let uy = sy / norm;
    let nx = -uy;
    let ny = ux;

    let mut min_t = f64::INFINITY;
    let mut max_t = f64::NEG_INFINITY;
    let mut off_soma = 0.0;
    let mut refs: Vec<ReferenciaEntidade> = Vec::new();
    let mut motivos: Vec<CodigoDeMotivo> = Vec::new();

    for &idx in membros {
        let p = &paredes[idx];
        let l = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y).max(1.0);
        let t1 = p.inicio.x * ux + p.inicio.y * uy;
        let t2 = p.fim.x * ux + p.fim.y * uy;
        min_t = min_t.min(t1).min(t2);
        max_t = max_t.max(t1).max(t2);
        let off = 0.5 * ((p.inicio.x + p.fim.x) * nx + (p.inicio.y + p.fim.y) * ny);
        off_soma += off * l;
        refs.extend(p.origem.entidades.iter().cloned());
        for &m in &p.motivos {
            if !motivos.contains(&m) {
                motivos.push(m);
            }
        }
    }
    refs.sort();
    refs.dedup();
    motivos.sort();
    motivos.dedup();

    let off_m = off_soma / soma_peso.max(1.0);
    let mut inicio = PontoPlanta::novo(ux * min_t + nx * off_m, uy * min_t + ny * off_m);
    let mut fim = PontoPlanta::novo(ux * max_t + nx * off_m, uy * max_t + ny * off_m);
    if inicio.x > fim.x + 1e-6 || ((inicio.x - fim.x).abs() <= 1e-6 && inicio.y > fim.y + 1e-6) {
        std::mem::swap(&mut inicio, &mut fim);
    }

    let base = &paredes[membros[0]];
    let certeza = if motivos.is_empty() {
        Certeza::Certo
    } else {
        Certeza::Duvida
    };

    ParedeProposta {
        inicio,
        fim,
        // Espessura da primeira parede da cadeia (medida), sem média: as paredes estão a ±2 mm.
        espessura: base.espessura,
        altura: base.altura,
        lado_referencia: base.lado_referencia,
        fase: base.fase,
        origem: Origem {
            entidades: refs,
            regra: base.origem.regra.clone(),
        },
        certeza,
        motivos,
        origem_dos_valores: base.origem_dos_valores.clone(),
    }
}

/// Tolerância entre o centro do arco e uma ponta do vão, nas faces (ver `RECUO_CENTRO_ARCO_MM`).
fn tolerancia_centro_arco(espessura_parede: f64) -> f64 {
    espessura_parede + RECUO_CENTRO_ARCO_MM
}

/// Arco com a varredura e o raio de uma folha de porta de giro (ABE-02).
fn eh_arco_de_porta(a: &ArcoExtraido) -> bool {
    (VARREDURA_PORTA_MIN_GRAUS..=VARREDURA_PORTA_MAX_GRAUS).contains(&a.varredura_graus)
        && (RAIO_PORTA_MIN_MM..=RAIO_PORTA_MAX_MM).contains(&a.raio)
}

/// N1: `true` se a dobradiça do arco (a ponta mais perto do centro) é a do fim do vão, e `false` se
/// é a do começo. Empate vai para o fim.
fn dobradica_no_fim_do_vao(
    a: &ArcoExtraido,
    ponta_esq: PontoPlanta,
    ponta_dir: PontoPlanta,
    normal: (f64, f64),
    meia: f64,
) -> bool {
    let d_esq = distancia_centro_a_ponta(a.centro, ponta_esq, normal, meia);
    let d_dir = distancia_centro_a_ponta(a.centro, ponta_dir, normal, meia);
    d_dir <= d_esq
}

/// Distância do centro do arco à ponta mais perto do vão (nas faces, ver `distancia_centro_a_ponta`).
fn distancia_arco_ao_vao(
    a: &ArcoExtraido,
    ponta_esq: PontoPlanta,
    ponta_dir: PontoPlanta,
    normal: (f64, f64),
    meia: f64,
) -> f64 {
    let d_esq = distancia_centro_a_ponta(a.centro, ponta_esq, normal, meia);
    let d_dir = distancia_centro_a_ponta(a.centro, ponta_dir, normal, meia);
    d_esq.min(d_dir)
}

/// Pontas do vão projetadas na face de referência da parede, centro do vão e normal da parede.
fn pontas_do_vao(
    parede: &ParedeProposta,
    vao: &VaoCandidato,
) -> (PontoPlanta, PontoPlanta, PontoPlanta, (f64, f64)) {
    let dx = parede.fim.x - parede.inicio.x;
    let dy = parede.fim.y - parede.inicio.y;
    let len_p = dx.hypot(dy).max(1e-9);
    let ux = dx / len_p;
    let uy = dy / len_p;
    let nx = -uy;
    let ny = ux;
    let tv1 = vao.inicio.x * ux + vao.inicio.y * uy;
    let tv2 = vao.fim.x * ux + vao.fim.y * uy;
    let (v0, v1) = if tv1 <= tv2 { (tv1, tv2) } else { (tv2, tv1) };
    let off_parede =
        0.5 * ((parede.inicio.x + parede.fim.x) * nx + (parede.inicio.y + parede.fim.y) * ny);
    let ponta_esq = PontoPlanta::novo(ux * v0 + nx * off_parede, uy * v0 + ny * off_parede);
    let ponta_dir = PontoPlanta::novo(ux * v1 + nx * off_parede, uy * v1 + ny * off_parede);
    let centro = PontoPlanta::novo(
        0.5 * (ponta_esq.x + ponta_dir.x),
        0.5 * (ponta_esq.y + ponta_dir.y),
    );
    (ponta_esq, ponta_dir, centro, (nx, ny))
}

/// Distância do arco de porta mais perto de uma ponta do vão, ou `None` se nenhum arco cabe na
/// tolerância. Usada só para ordenar os vãos (todos os arcos ainda estão livres).
fn distancia_arco_mais_perto(
    desenho: &DesenhoPreparado,
    parede: &ParedeProposta,
    vao: &VaoCandidato,
) -> Option<f64> {
    let (ponta_esq, ponta_dir, _, normal) = pontas_do_vao(parede, vao);
    let meia = 0.5 * parede.espessura;
    let tol = tolerancia_centro_arco(parede.espessura);
    desenho
        .arcos
        .iter()
        .filter(|a| a.classe != ClasseCamada::Ignorar && eh_arco_de_porta(a))
        .map(|a| distancia_arco_ao_vao(a, ponta_esq, ponta_dir, normal, meia))
        .filter(|&d| d <= tol)
        .reduce(f64::min)
}

/// Distância do centro do arco à ponta do vão, medida nas duas faces da parede (a dobradiça fica
/// na face). `ponta` está no eixo; `meia` é a meia espessura e `(nx, ny)` a normal da parede.
fn distancia_centro_a_ponta(
    centro: PontoPlanta,
    ponta: PontoPlanta,
    (nx, ny): (f64, f64),
    meia: f64,
) -> f64 {
    let d = |sinal: f64| {
        (centro.x - (ponta.x + sinal * nx * meia)).hypot(centro.y - (ponta.y + sinal * ny * meia))
    };
    d(1.0).min(d(-1.0))
}

/// Sentido de uma folha pelo seu arco: dobradiça na ponta mais perto do centro e lado para onde
/// abre. Convenção do modelo (`docs/cad2d-rastreio.md`, D7): com a referência em `+n`, `Esquerda`
/// é a dobradiça na ponta do fim do eixo (`ponta_dir`), e `Direita` a do começo (`ponta_esq`).
fn sentido_do_arco(
    a: &ArcoExtraido,
    (ponta_esq, ponta_dir, centro_vao): (PontoPlanta, PontoPlanta, PontoPlanta),
    (nx, ny, meia): (f64, f64, f64),
) -> SentidoAbertura {
    let d_esq = distancia_centro_a_ponta(a.centro, ponta_esq, (nx, ny), meia);
    let d_dir = distancia_centro_a_ponta(a.centro, ponta_dir, (nx, ny), meia);
    let dobradica = if d_dir <= d_esq {
        LadoPorta::Esquerda
    } else {
        LadoPorta::Direita
    };
    // Ponto médio do arco indica para qual lado da parede a porta abre.
    let ang_meio = (a.angulo_inicio_graus + 0.5 * a.varredura_graus).to_radians();
    let pm_x = a.centro.x + a.raio * ang_meio.cos();
    let pm_y = a.centro.y + a.raio * ang_meio.sin();
    let lado_n = (pm_x - centro_vao.x) * nx + (pm_y - centro_vao.y) * ny;
    SentidoAbertura {
        dobradica,
        abre_para_referencia: lado_n >= 0.0,
    }
}

fn classificar_vao(
    desenho: &DesenhoPreparado,
    parede_idx: usize,
    parede: &ParedeProposta,
    vao: &VaoCandidato,
    perfil: &PerfilDeReconhecimento,
    arcos_usados: &mut [bool],
    segs_candidatos: &[&SegmentoExtraido],
) -> AberturaProposta {
    let dx = parede.fim.x - parede.inicio.x;
    let dy = parede.fim.y - parede.inicio.y;
    let len_p = dx.hypot(dy).max(1e-9);
    let ux = dx / len_p;
    let uy = dy / len_p;
    let nx = -uy;
    let ny = ux;

    let t_p0 = parede.inicio.x * ux + parede.inicio.y * uy;
    let tv1 = vao.inicio.x * ux + vao.inicio.y * uy;
    let tv2 = vao.fim.x * ux + vao.fim.y * uy;
    let (v0, v1) = if tv1 <= tv2 { (tv1, tv2) } else { (tv2, tv1) };
    let posicao = (v0 - t_p0).max(0.0);
    let largura = (v1 - v0).max(1.0);
    let off_parede =
        0.5 * ((parede.inicio.x + parede.fim.x) * nx + (parede.inicio.y + parede.fim.y) * ny);

    let (ponta_esq, ponta_dir, centro_vao, _) = pontas_do_vao(parede, vao);

    let mut refs = vao.origem.entidades.clone();
    let mut motivos: Vec<CodigoDeMotivo> = Vec::new();
    let mut tipo_geom: Option<TipoAbertura> = None;
    let mut sentido: Option<SentidoAbertura> = None;
    let mut regra = "ABE-08";

    // ABE-02: procura arcos de porta de giro (80°..100°, raio 500..1200 mm)
    let mut arcos_cand: Vec<(f64, usize)> = Vec::new();
    let meia_espessura = 0.5 * parede.espessura;
    for (idx, a) in desenho.arcos.iter().enumerate() {
        if arcos_usados[idx] || a.classe == ClasseCamada::Ignorar {
            continue;
        }
        if !eh_arco_de_porta(a) {
            continue;
        }
        let d = distancia_arco_ao_vao(a, ponta_esq, ponta_dir, (nx, ny), meia_espessura);
        if d <= tolerancia_centro_arco(parede.espessura) {
            arcos_cand.push((d, idx));
        }
    }
    // Os mais perto da ponta primeiro (empate pela ordem do desenho).
    arcos_cand.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));

    if !arcos_cand.is_empty() {
        tipo_geom = Some(TipoAbertura::Porta);
        regra = "ABE-02";
        let primeiro = arcos_cand[0].1;
        arcos_usados[primeiro] = true;
        let a = &desenho.arcos[primeiro];
        refs.push(a.referencia.clone());
        let fim_a = dobradica_no_fim_do_vao(a, ponta_esq, ponta_dir, (nx, ny), meia_espessura);

        // N1: a segunda folha só conta se a dobradiça dela estiver na outra ponta do vão. Uma porta
        // vizinha também tem arco dentro da tolerância (até espessura + 180 mm), mas a dobradiça dela
        // fica na ponta do lado dela. Esse arco continua livre para o vão vizinho.
        let segundo = arcos_cand.iter().skip(1).map(|&(_, idx)| idx).find(|&idx| {
            dobradica_no_fim_do_vao(
                &desenho.arcos[idx],
                ponta_esq,
                ponta_dir,
                (nx, ny),
                meia_espessura,
            ) != fim_a
        });

        if let Some(segundo) = segundo {
            arcos_usados[segundo] = true;
            let b = &desenho.arcos[segundo];
            refs.push(b.referencia.clone());
            motivos.push(CodigoDeMotivo::DuasFolhas);
            let soma_raios = a.raio + b.raio;
            if (soma_raios - largura).abs() > TOL_FOLHA_VAO_MM {
                motivos.push(CodigoDeMotivo::FolhaDiferenteDoVao);
            }
            // O sentido vem da folha maior (a primeira, se as duas forem iguais).
            let folha = if b.raio > a.raio { b } else { a };
            sentido = Some(sentido_do_arco(
                folha,
                (ponta_esq, ponta_dir, centro_vao),
                (nx, ny, meia_espessura),
            ));
        } else {
            sentido = Some(sentido_do_arco(
                a,
                (ponta_esq, ponta_dir, centro_vao),
                (nx, ny, meia_espessura),
            ));
            if (a.raio - largura).abs() > TOL_FOLHA_VAO_MM {
                motivos.push(CodigoDeMotivo::FolhaDiferenteDoVao);
            }
        }
    }

    // Se não houve arco de porta de giro, analisa segmentos paralelos dentro do vão (ABE-03 e ABE-04)
    if tipo_geom.is_none() {
        let segs_vao = segmentos_paralelos_no_vao(
            segs_candidatos,
            ux,
            uy,
            nx,
            ny,
            v0,
            v1,
            off_parede,
            parede.espessura,
        );

        if let Some((eh_correr, tem_camada_porta, seg_refs)) =
            classificar_segmentos_vao(&segs_vao, largura)
        {
            refs.extend(seg_refs);
            if eh_correr {
                tipo_geom = Some(TipoAbertura::Porta);
                regra = "ABE-03";
                if !tem_camada_porta {
                    motivos.push(CodigoDeMotivo::PortaDeCorrer);
                }
            } else {
                tipo_geom = Some(TipoAbertura::Janela);
                regra = "ABE-04";
            }
        }
    }

    // ABE-05: verifica bloco nomeado sobre o vão (>= 60% de sobreposição na largura)
    let caixa_vao = Caixa2D::de_segmento(ponta_esq.x, ponta_esq.y, ponta_dir.x, ponta_dir.y)
        .expandir(parede.espessura * 0.5 + 80.0);
    let mut tipo_final = tipo_geom;
    for b in &desenho.blocos_inseridos {
        if !matches!(b.classe, ClasseCamada::Porta | ClasseCamada::Janela) {
            continue;
        }
        if !caixa_vao.sobrepoe(&b.caixa) {
            continue;
        }
        let cob = cobertura_bloco_no_vao(b.caixa, ux, uy, v0, v1);
        if cob >= 0.60 {
            let tipo_bloco = if b.classe == ClasseCamada::Porta {
                TipoAbertura::Porta
            } else {
                TipoAbertura::Janela
            };
            if let Some(tg) = tipo_geom
                && tg != tipo_bloco
            {
                motivos.push(CodigoDeMotivo::BlocoEDesenhoDiscordam);
            }
            tipo_final = Some(tipo_bloco);
            refs.push(b.referencia.clone());
            if regra == "ABE-08" {
                regra = "ABE-05";
            }
            break;
        }
    }

    // ABE-08: se nenhum símbolo foi encontrado, classifica como Vao livre
    let tipo = match tipo_final {
        Some(t) => t,
        None => {
            motivos.push(CodigoDeMotivo::VaoSemSimbolo);
            TipoAbertura::Vao
        }
    };

    // ABE-07: padrões do perfil
    let mut altura = match tipo {
        TipoAbertura::Porta | TipoAbertura::Vao => perfil.altura_porta_mm,
        TipoAbertura::Janela => perfil.altura_janela_mm,
    };
    let mut peitoril = match tipo {
        TipoAbertura::Porta | TipoAbertura::Vao => 0.0,
        TipoAbertura::Janela => perfil.peitoril_janela_mm,
    };

    let mut origem_dos_valores = BTreeMap::new();
    origem_dos_valores.insert("largura".to_string(), OrigemValor::Geometria);
    origem_dos_valores.insert("altura".to_string(), OrigemValor::Perfil);
    // Só janela tem peitoril do perfil. Porta e vão ficam no piso (0 fixo): não é valor a confirmar.
    let origem_peitoril = match tipo {
        TipoAbertura::Janela => OrigemValor::Perfil,
        TipoAbertura::Porta | TipoAbertura::Vao => OrigemValor::Geometria,
    };
    origem_dos_valores.insert("peitoril".to_string(), origem_peitoril);

    // ABE-06: procura texto LxA ou LxA/P dentro de 1500 mm do centro do vão
    if let Some((txt, l_txt, a_txt, p_txt)) = buscar_dimensao_texto(&desenho.textos, centro_vao) {
        let orig = if txt.de_atributo_bloco {
            OrigemValor::AtributoDeBloco
        } else {
            OrigemValor::TextoDoDwg
        };
        // Largura escrita que não bate: o texto fica como dúvida e não dá altura nem peitoril.
        if (l_txt - largura).abs() > TOLERANCIA_LARGURA_ESCRITA_MM {
            motivos.push(CodigoDeMotivo::LarguraEscritaDiferente);
        } else {
            altura = a_txt;
            origem_dos_valores.insert("altura".to_string(), orig);
            if let Some(peit) = p_txt {
                peitoril = peit;
                origem_dos_valores.insert("peitoril".to_string(), orig);
            }
        }
        refs.push(txt.referencia.clone());
    }

    if desenho.unidade_incerta {
        motivos.push(CodigoDeMotivo::UnidadeIncerta);
    }

    refs.sort();
    refs.dedup();
    motivos.sort();
    motivos.dedup();

    let certeza = if motivos.is_empty() {
        Certeza::Certo
    } else {
        Certeza::Duvida
    };

    AberturaProposta {
        parede: parede_idx,
        tipo,
        posicao,
        largura,
        altura,
        peitoril,
        sentido,
        fase: Fase::Existente,
        origem: Origem {
            entidades: refs,
            regra: regra.to_string(),
        },
        certeza,
        motivos,
        origem_dos_valores,
    }
}

struct SegNoVao {
    t0: f64,
    t1: f64,
    offset: f64,
    classe: ClasseCamada,
    refs: Vec<ReferenciaEntidade>,
}

#[allow(clippy::too_many_arguments)]
fn segmentos_paralelos_no_vao(
    segs: &[&SegmentoExtraido],
    ux: f64,
    uy: f64,
    nx: f64,
    ny: f64,
    v0: f64,
    v1: f64,
    off_parede: f64,
    espessura: f64,
) -> Vec<SegNoVao> {
    let cos_min = 5.0_f64.to_radians().cos();
    let max_off = espessura * 0.5 + 80.0;
    let mut achados = Vec::new();

    // `segs` já vem sem parede, sem camada ignorada e sem segmento curto (ver `reconhecer_aberturas`).
    for s in segs {
        let len = s.comprimento();
        let sux = (s.fim.x - s.inicio.x) / len;
        let suy = (s.fim.y - s.inicio.y) / len;
        if (sux * ux + suy * uy).abs() < cos_min {
            continue;
        }
        let off = 0.5 * ((s.inicio.x + s.fim.x) * nx + (s.inicio.y + s.fim.y) * ny);
        if (off - off_parede).abs() > max_off {
            continue;
        }
        let p1 = s.inicio.x * ux + s.inicio.y * uy;
        let p2 = s.fim.x * ux + s.fim.y * uy;
        let (t0, t1) = if p1 <= p2 { (p1, p2) } else { (p2, p1) };
        let ov = t1.min(v1) - t0.max(v0);
        if ov >= 150.0 {
            achados.push(SegNoVao {
                t0: t0.max(v0),
                t1: t1.min(v1),
                offset: off,
                classe: s.classe,
                refs: s.refs.clone(),
            });
        }
    }
    achados
}

/// Retorna `Some((eh_porta_correr, camada_porta, refs))` se os segmentos no vão formam
/// porta de correr (ABE-03) ou janela (ABE-04).
fn classificar_segmentos_vao(
    segs: &[SegNoVao],
    largura_vao: f64,
) -> Option<(bool, bool, Vec<ReferenciaEntidade>)> {
    if segs.is_empty() || segs.len() > 6 {
        return None;
    }

    let tem_camada_janela = segs.iter().any(|s| s.classe == ClasseCamada::Janela);
    let tem_camada_porta = segs.iter().any(|s| s.classe == ClasseCamada::Porta);
    let mut refs = Vec::new();
    for s in segs {
        refs.extend(s.refs.iter().cloned());
    }

    // ABE-03: 2 segmentos paralelos afastados 20..80 mm formando folhas sobrepostas de correr
    if segs.len() == 2 && !tem_camada_janela {
        let dist_off = (segs[0].offset - segs[1].offset).abs();
        let len0 = segs[0].t1 - segs[0].t0;
        let len1 = segs[1].t1 - segs[1].t0;
        let folha_parcial = len0 < 0.85 * largura_vao && len1 < 0.85 * largura_vao;
        let uniao = segs[0].t1.max(segs[1].t1) - segs[0].t0.min(segs[1].t0);
        let sobrep = segs[0].t1.min(segs[1].t1) - segs[0].t0.max(segs[1].t0);
        if (20.0..=80.0).contains(&dist_off)
            && uniao >= 0.75 * largura_vao
            && (folha_parcial || tem_camada_porta)
            && sobrep >= -20.0
        {
            return Some((true, tem_camada_porta, refs));
        }
    }

    // ABE-04: 1 a 4 segmentos paralelos ocupando >= 80% da largura do vão
    let longos = segs
        .iter()
        .filter(|s| (s.t1 - s.t0) >= 0.80 * largura_vao)
        .count();
    if (1..=4).contains(&longos) {
        return Some((false, false, refs));
    }

    None
}

fn cobertura_bloco_no_vao(caixa: Caixa2D, ux: f64, uy: f64, v0: f64, v1: f64) -> f64 {
    let cantos = [
        (caixa.min_x, caixa.min_y),
        (caixa.max_x, caixa.min_y),
        (caixa.max_x, caixa.max_y),
        (caixa.min_x, caixa.max_y),
    ];
    let mut b0 = f64::INFINITY;
    let mut b1 = f64::NEG_INFINITY;
    for (x, y) in cantos {
        let t = x * ux + y * uy;
        b0 = b0.min(t);
        b1 = b1.max(t);
    }
    let ov = (b1.min(v1) - b0.max(v0)).max(0.0);
    ov / (v1 - v0).max(1.0)
}

/// ABE-06: procura o texto `LxA` ou `LxA/P` mais próximo dentro de 1500 mm.
fn buscar_dimensao_texto(
    textos: &[TextoExtraido],
    centro: PontoPlanta,
) -> Option<(&TextoExtraido, f64, f64, Option<f64>)> {
    let mut melhor: Option<(f64, &TextoExtraido, f64, f64, Option<f64>)> = None;
    for t in textos {
        let d = (t.posicao.x - centro.x).hypot(t.posicao.y - centro.y);
        if d > DIST_TEXTO_ABERTURA_MM {
            continue;
        }
        // ABE-06: só vale o texto de esquadria (prefixo J, P, PT ou JAN seguido de número) ou o
        // atributo de um bloco. Medida de cômodo ("3,00x4,00") não é esquadria.
        if !t.de_atributo_bloco && !tem_prefixo_de_esquadria(&t.texto) {
            continue;
        }
        if let Some((l, a, p)) = parse_dimensao_abertura(&t.texto)
            && melhor.is_none_or(|(dm, _, _, _, _)| d < dm)
        {
            melhor = Some((d, t, l, a, p));
        }
    }
    melhor.map(|(_, t, l, a, p)| (t, l, a, p))
}

/// Prefixo de esquadria seguido de número: `J3 ...`, `P1 ...`, `PT2 ...`, `JAN 01 ...`.
fn tem_prefixo_de_esquadria(texto: &str) -> bool {
    let maiusculo = texto.trim_start().to_uppercase();
    ["JAN", "PT", "P", "J"].iter().any(|prefixo| {
        maiusculo
            .strip_prefix(prefixo)
            .map(|resto| resto.trim_start().starts_with(|c: char| c.is_ascii_digit()))
            == Some(true)
    })
}

/// Faz parse de padrões como `80x210`, `0,80x2,10`, `1,20 x 1,20 / 1,00`, `120x120/100`.
pub fn parse_dimensao_abertura(texto: &str) -> Option<(f64, f64, Option<f64>)> {
    let limpo = texto.replace(',', ".").replace(['×', 'X'], "x");
    let pos_x = limpo.find('x')?;
    let antes = limpo[..pos_x].trim();
    let depois = limpo[pos_x + 1..].trim();

    let n1_str = antes
        .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
        .next()?;
    let l_bruto = n1_str.parse::<f64>().ok()?;

    let (parte_a, parte_p) = match depois.split_once('/') {
        Some((a, p)) => (a.trim(), Some(p.trim())),
        None => (depois, None),
    };
    let n2_str = parte_a
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()?;
    let a_bruto = n2_str.parse::<f64>().ok()?;

    let p_bruto = if let Some(pp) = parte_p {
        let n3_str = pp.split(|c: char| !c.is_ascii_digit() && c != '.').next()?;
        n3_str.parse::<f64>().ok()
    } else {
        None
    };

    let l_mm = normalizar_medida_abertura_mm(l_bruto)?;
    let a_mm = normalizar_medida_abertura_mm(a_bruto)?;
    let p_mm = p_bruto.and_then(normalizar_medida_abertura_mm);

    if (400.0..=6000.0).contains(&l_mm) && (400.0..=4000.0).contains(&a_mm) {
        Some((l_mm, a_mm, p_mm))
    } else {
        None
    }
}

/// Regra de unidade da especificação (ABE-06): em metros se o número é menor que 10, senão em
/// centímetros.
fn normalizar_medida_abertura_mm(v: f64) -> Option<f64> {
    if !v.is_finite() || v <= 0.0 {
        return None;
    }
    if v < 10.0 {
        Some(v * 1000.0) // metros
    } else {
        Some(v * 10.0) // centímetros
    }
}

/// ABE-09: conta arcos que parecem portas de giro mas não casaram com nenhum vão.
fn detectar_simbolos_soltos(arcos: &[ArcoExtraido], usados: &[bool]) -> Vec<Aviso> {
    let mut soltos = 0usize;
    for (idx, a) in arcos.iter().enumerate() {
        if usados.get(idx).copied().unwrap_or(false) {
            continue;
        }
        if a.classe == ClasseCamada::Ignorar {
            continue;
        }
        if (VARREDURA_PORTA_MIN_GRAUS..=VARREDURA_PORTA_MAX_GRAUS).contains(&a.varredura_graus)
            && (RAIO_PORTA_MIN_MM..=RAIO_PORTA_MAX_MM).contains(&a.raio)
        {
            soltos += 1;
        }
    }
    if soltos > 0 {
        vec![Aviso {
            codigo: CodigoAviso::SimboloSolto,
            mensagem: format!("{soltos} símbolos de porta não casaram com nenhum vão de parede"),
            contagem: Some(soltos),
            comprimento_total_mm: None,
        }]
    } else {
        Vec::new()
    }
}

#[allow(dead_code)]
fn _usa_dist() {
    let _ = distancia_ponto_segmento;
}
