//! A planta: parede cortada (contorno e hachura), aberturas (folha e arco da porta, três linhas
//! da janela), móveis em contorno com a frente marcada, e o nome do ambiente.

use std::collections::HashSet;

use modelo::{
    Abertura, Ambiente, Fase, Id, IdQualquer, LadoPorta, Movel, Nivel, Projeto, TipoAbertura,
};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{
    P, Poligono, TOL, area_com_sinal, caixa_dos_pontos, contorno_da_uniao,
    contorno_da_uniao_retangular, cruz, dist, mul, soma, sub,
};
use super::ids::TipoDeVista;
use super::movel::{
    CaixaDoMovel, caixa_das_chapas, caixa_do_movel, contorno_na_planta, faixa_z, gira_so_em_z,
};
use super::parede::{
    ParedeGeo, Vao, intervalos_dos_vaos, paredes_do_nivel, pecas_da_parede, vaos_por_parede,
};
use super::{AvisoDaVista, CodigoDeAviso, Escopo, EstiloDeHachura, ParametrosVista, Vista};

/// Espessura da folha da porta desenhada em planta, em mm.
const ESPESSURA_DA_FOLHA: f64 = 40.0;

/// O nível e os ambientes desenhados (em ordem de `Id`).
pub(crate) type EscopoResolvido = (Option<Id<Nivel>>, Vec<Id<Ambiente>>);

/// Resolve o escopo: o nível e os ambientes desenhados (em ordem de `Id`).
pub(crate) fn resolver_escopo(
    projeto: &Projeto,
    escopo: Escopo,
) -> Result<EscopoResolvido, AvisoDaVista> {
    match escopo {
        Escopo::Ambiente(id) => match projeto.obter(id) {
            Some(a) => Ok((a.nivel, vec![id])),
            None => Err(AvisoDaVista {
                codigo: CodigoDeAviso::ObjetoInexistente,
                objeto: Some(IdQualquer::de(id)),
                mensagem: "O ambiente pedido não existe no projeto.".to_owned(),
            }),
        },
        Escopo::Nivel(nivel) => {
            if let Some(n) = nivel
                && projeto.obter(n).is_none()
            {
                return Err(AvisoDaVista {
                    codigo: CodigoDeAviso::ObjetoInexistente,
                    objeto: Some(IdQualquer::de(n)),
                    mensagem: "O nível pedido não existe no projeto.".to_owned(),
                });
            }
            let ids = projeto
                .ambientes()
                .iter()
                .filter(|(_, a)| a.nivel == nivel)
                .map(|(id, _)| id)
                .collect();
            Ok((nivel, ids))
        }
    }
}

pub(crate) fn vista_vazia(c: Construtor<'_>) -> Vista {
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 0,
        cotas: 0,
    }
}

fn camada_da_parede(f: Fase) -> &'static str {
    match f {
        Fase::Existente => camadas::PAREDE,
        Fase::Demolir => camadas::PAREDE_DEMOLIR,
        Fase::Construir => camadas::PAREDE_CONSTRUIR,
    }
}

pub(crate) fn padrao_da_parede(p: &ParametrosVista, f: Fase) -> Option<Padrao> {
    let esp = 2.0 * p.escala_valida();
    match p.hachura {
        EstiloDeHachura::Nenhuma => None,
        EstiloDeHachura::Solida => Some(Padrao::Solido),
        EstiloDeHachura::Diagonal => Some(match f {
            Fase::Existente => Padrao::Diagonal {
                angulo: 45.0,
                espacamento: esp,
            },
            Fase::Demolir => Padrao::Diagonal {
                angulo: 135.0,
                espacamento: esp,
            },
            Fase::Construir => Padrao::Solido,
        }),
    }
}

/// Gera a planta do escopo.
///
/// Desenha as paredes (cortadas), as aberturas delas e os móveis dos ambientes do escopo, mais o
/// nome (e a área, quando há cômodo) de cada ambiente. Objeto com problema fica de fora com um
/// [`AvisoDaVista`]; escopo que não existe dá um documento vazio com aviso.
pub fn gerar_planta(projeto: &Projeto, escopo: Escopo, parametros: &ParametrosVista) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Planta);
    let (nivel, ambientes) = match resolver_escopo(projeto, escopo) {
        Ok(r) => r,
        Err(a) => {
            c.avisos.push(a);
            return vista_vazia(c);
        }
    };
    let todas = paredes_do_nivel(
        projeto,
        nivel,
        Some(&ambientes),
        &parametros.limites,
        &mut c.avisos,
    );
    let conjunto: HashSet<Id<Ambiente>> = ambientes.iter().copied().collect();
    let desenhadas: Vec<&ParedeGeo> = todas
        .iter()
        .filter(|g| conjunto.contains(&g.ambiente))
        .collect();
    let vaos = vaos_por_parede(projeto, &desenhadas, &mut c.avisos);
    let mut n_aberturas = 0usize;

    // As peças de cada parede e a união delas.
    let mut polis: Vec<Poligono> = Vec::new();
    let mut dono: Vec<(usize, usize)> = Vec::new(); // (parede, peça)
    for (i, g) in desenhadas.iter().enumerate() {
        let lista = vaos.get(&g.id).map(Vec::as_slice).unwrap_or(&[]);
        let intervalos = intervalos_dos_vaos(lista);
        for (k, pts) in pecas_da_parede(g, &intervalos).into_iter().enumerate() {
            if let Some(p) = Poligono::novo(pts) {
                polis.push(p);
                dono.push((i, k));
            }
        }
    }
    let mut trabalho = parametros.limites.max_trabalho;
    let (pedacos, completo) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    if !completo {
        c.aviso(
            CodigoDeAviso::LimiteDeTrabalho,
            None,
            "O contorno das paredes passou do teto de trabalho: parte dele saiu sem o corte \
             das junções.",
        );
    }
    for pd in &pedacos {
        let (i, k) = dono[pd.poligono];
        let g = desenhadas[i];
        let id = c.id(
            g.id.uuid(),
            &format!("contorno.{k}.{}", pd.aresta),
            u32::try_from(pd.parte).unwrap_or(u32::MAX),
        );
        c.linha(id, camada_da_parede(g.fase), pd.a, pd.b);
    }
    // Hachura: uma por parede, com um contorno por peça.
    for (i, g) in desenhadas.iter().enumerate() {
        let Some(padrao) = padrao_da_parede(parametros, g.fase) else {
            continue;
        };
        let contornos: Vec<Vec<P>> = polis
            .iter()
            .zip(&dono)
            .filter(|(_, d)| d.0 == i)
            .map(|(p, _)| p.pts.clone())
            .collect();
        let id = c.id(g.id.uuid(), "hachura", 0);
        c.hachura(id, camadas::HACHURA, &contornos, padrao);
    }
    if parametros.eixos {
        for g in &desenhadas {
            let id = c.id(g.id.uuid(), "eixo", 0);
            c.linha(id, camadas::EIXO, g.inicio, g.ponto(g.comprimento, 0.0));
        }
    }
    // Aberturas.
    for g in &desenhadas {
        if let Some(lista) = vaos.get(&g.id) {
            for vao in lista {
                n_aberturas += 1;
                desenhar_abertura(&mut c, g, vao);
            }
        }
    }
    // Móveis.
    let n_moveis = desenhar_moveis(&mut c, projeto, &conjunto);
    // Nomes dos ambientes.
    for &a in &ambientes {
        nome_do_ambiente(&mut c, projeto, a, &desenhadas);
    }
    let n_paredes = desenhadas.len();
    let cotas = super::cotagem::cotas_da_planta(&mut c, projeto, &desenhadas, &vaos, &conjunto);
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: n_paredes,
        aberturas: n_aberturas,
        moveis: n_moveis,
        cotas,
    }
}

/// Porta (folha aberta e arco de giro), janela (três linhas) ou vão (nada além do corte).
fn desenhar_abertura(c: &mut Construtor<'_>, g: &ParedeGeo, v: &Vao<'_>) {
    let base = v.id.uuid();
    let ab: &Abertura = v.abertura;
    match ab.tipo {
        TipoAbertura::Vao => {}
        TipoAbertura::Janela => {
            let meio = (g.f[0] + g.f[1]) / 2.0;
            for (k, f) in [g.f[0], meio, g.f[1]].into_iter().enumerate() {
                let id = c.id(base, "janela", k as u32);
                c.linha(id, camadas::ABERTURA, g.ponto(v.s0, f), g.ponto(v.s1, f));
            }
        }
        TipoAbertura::Porta => {
            // Sem sentido definido: a porta abre para o lado de referência, dobradiça à esquerda.
            let (dobradica, para_referencia) =
                ab.sentido.map_or((LadoPorta::Esquerda, true), |s| {
                    (s.dobradica, s.abre_para_referencia)
                });
            let ref_pos = g.referencia_positiva();
            // Quem olha do lado de referência vê o fim do eixo à sua esquerda quando esse lado é
            // `+n` (ver a convenção em `docs/cad2d-rastreio.md`).
            let dobradica_no_fim = (dobradica == LadoPorta::Esquerda) == ref_pos;
            let abre_para_mais_n = para_referencia == ref_pos;
            let sw = if abre_para_mais_n { 1.0 } else { -1.0 };
            let (s_h, para_livre) = if dobradica_no_fim {
                (v.s1, -1.0)
            } else {
                (v.s0, 1.0)
            };
            let largura = v.s1 - v.s0;
            // A dobradiça fica na face do lado para onde a folha gira.
            let f_h = if abre_para_mais_n { g.f[1] } else { g.f[0] };
            let h = g.ponto(s_h, f_h);
            let a = mul(g.u, para_livre); // sentido da folha fechada
            let b = mul(g.n, sw); // sentido da folha aberta
            let aberta = soma(h, mul(b, largura));
            // A folha aberta: um retângulo fino do lado do vão.
            let folha = vec![
                h,
                aberta,
                soma(aberta, mul(a, ESPESSURA_DA_FOLHA)),
                soma(h, mul(a, ESPESSURA_DA_FOLHA)),
            ];
            let id = c.id(base, "folha", 0);
            c.polilinha(id, camadas::ABERTURA, &folha, true);
            // O arco do fechado ao aberto (anti-horário).
            let ang = |d: P| d.1.atan2(d.0).to_degrees().rem_euclid(360.0);
            let (ini, fim) = if cruz(a, b) > 0.0 {
                (ang(a), ang(b))
            } else {
                (ang(b), ang(a))
            };
            let id = c.id(base, "arco", 0);
            c.arco(id, camadas::ABERTURA, h, largura, ini, fim);
        }
    }
}

/// Os móveis dos ambientes: contorno, marca da frente e nome. Devolve quantos entraram.
fn desenhar_moveis(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    ambientes: &HashSet<Id<Ambiente>>,
) -> usize {
    let p = c.p;
    let mut feitos = 0usize;
    let mut cortados = 0usize;
    for (id, m) in projeto.moveis().iter() {
        if !ambientes.contains(&m.ambiente) {
            continue;
        }
        if feitos >= p.limites.max_moveis {
            cortados += 1;
            continue;
        }
        let Some((cantos, exato, z)) = movel_na_planta(c, projeto, id, m) else {
            continue;
        };
        feitos += 1;
        let acima = z.0 >= p.altura_de_corte;
        let camada = if acima {
            camadas::MOVEL_ACIMA
        } else {
            camadas::MOVEL
        };
        let base = id.uuid();
        // Móvel de L ou U (F2b): o contorno da união das caixas dos trechos, no lugar da caixa
        // envolvente. Móvel de um trecho, sem receita ou inclinado: a caixa de sempre.
        let em_trechos = exato
            && m.receita.as_ref().is_some_and(|r| r.trechos.len() > 1)
            && desenhar_trechos(c, projeto, id, m, camada);
        if !em_trechos {
            desenhar_caixa(c, id, camada, &cantos, exato);
        }
        if p.nomes_dos_moveis && !m.nome.is_empty() {
            let centro = mul(soma(cantos[0], cantos[2]), 0.5);
            let d = sub(cantos[1], cantos[0]);
            let mut rot = d.1.atan2(d.0).to_degrees();
            if !exato {
                rot = 0.0;
            }
            // Texto de cabeça para baixo não se lê: vira meia volta.
            let rot = {
                let r = rot.rem_euclid(360.0);
                if r > 90.0 + 1e-6 && r <= 270.0 + 1e-6 {
                    r - 180.0
                } else {
                    r
                }
            };
            let ident = c.id(base, "nome", 0);
            let altura = 2.0 * p.escala_valida();
            c.texto_centrado(ident, centro, altura, &m.nome, rot);
        }
    }
    if cortados > 0 {
        c.aviso(
            CodigoDeAviso::LimiteDeObjetos,
            None,
            format!(
                "Há mais de {} móveis; {cortados} ficaram de fora da vista.",
                p.limites.max_moveis
            ),
        );
    }
    feitos
}

/// O contorno (4 cantos), se é exato e a faixa de `z` do móvel, ou `None` (com aviso).
pub(crate) fn movel_na_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Movel>,
    m: &Movel,
) -> Option<([P; 4], bool, (f64, f64))> {
    if !m.posicao.e_finita() {
        c.aviso(
            CodigoDeAviso::NumeroNaoFinito,
            Some(IdQualquer::de(id)),
            "Móvel com posição que não é finita (NaN ou infinito); ficou de fora da vista.",
        );
        return None;
    }
    let Some(caixa) = caixa_do_movel(projeto, id) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(id)),
            "Móvel sem chapas com corpo (ou com número que não é finito); ficou de fora da vista.",
        );
        return None;
    };
    let (cantos, exato) = contorno_na_planta(&m.posicao, &caixa);
    let limite = modelo::COORDENADA_MAXIMA;
    if !cantos
        .iter()
        .all(|&p| super::geo::finito(p) && p.0.abs() <= limite && p.1.abs() <= limite)
    {
        c.aviso(
            CodigoDeAviso::NumeroNaoFinito,
            Some(IdQualquer::de(id)),
            "Móvel com posição fora do limite de 1.000 km (ou que estoura os números); ficou de fora \
da vista.",
        );
        return None;
    }
    if !exato {
        c.aviso(
            CodigoDeAviso::MovelInclinado,
            Some(IdQualquer::de(id)),
            "Móvel inclinado (não gira só em torno de Z): desenhado pela caixa envolvente.",
        );
    }
    let z = faixa_z(&m.posicao, &caixa);
    debug_assert!(gira_so_em_z(&m.posicao) == exato);
    Some((cantos, exato, z))
}

/// A caixa do móvel (um trecho, sem receita ou inclinado): o contorno de quatro cantos e, se é
/// exato, a marca da frente (uma linha paralela ao lado de `y` mínimo, um pouco para dentro).
fn desenhar_caixa(
    c: &mut Construtor<'_>,
    id: Id<Movel>,
    camada: &str,
    cantos: &[P; 4],
    exato: bool,
) {
    let base = id.uuid();
    let ident = c.id(base, "contorno", 0);
    c.polilinha(ident, camada, cantos, true);
    let largura = dist(cantos[0], cantos[1]);
    let profundidade = dist(cantos[0], cantos[3]);
    if exato && profundidade > TOL && largura > TOL {
        // A frente é o lado de `y` mínimo: uma linha paralela a ele, um pouco para dentro.
        let recuo = (profundidade * 0.08)
            .clamp(10.0, 60.0)
            .min(profundidade / 2.0);
        let para_dentro = mul(sub(cantos[3], cantos[0]), recuo / profundidade);
        let ident = c.id(base, "frente", 0);
        c.linha(
            ident,
            camada,
            soma(cantos[0], para_dentro),
            soma(cantos[1], para_dentro),
        );
    }
}

/// Um móvel de L ou U (F2b): o contorno da união das caixas de cada trecho (as chapas com
/// `chave.trecho == i`, na posição final, levadas pela posição do móvel) e uma marca de frente
/// por trecho. A frente de cada trecho é a aresta da caixa do lado oposto ao fundo (o `+Y` do
/// trecho, levado pela transformação dele). `false` se algum trecho não tem caixa: o chamador
/// desenha a caixa envolvente.
fn desenhar_trechos(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Movel>,
    m: &Movel,
    camada: &str,
) -> bool {
    let Some(receita) = m.receita.as_ref() else {
        return false;
    };
    let base = id.uuid();
    let mut retangulos = Vec::new();
    let mut marcas = Vec::new();
    for i in 0..receita.trechos.len() {
        // As prateleiras não entram na caixa do trecho: a prateleira de canto é peça do trecho
        // que passa, mas fica dentro do vão do que para (F2c-1, seção 5).
        // O arremate também fica de fora: o contorno da planta é o do móvel sem a sobra.
        let Some(caixa) = caixa_das_chapas(projeto, id, |ch| {
            ch.chave().is_some_and(|k| usize::from(k.trecho) == i)
                && !ch.e_prateleira()
                && ch.conta_na_caixa_do_movel()
        }) else {
            return false;
        };
        let fundo = receita
            .transformacao_do_trecho(i)
            .aplicar_vetor([0.0, 1.0, 0.0]);
        retangulos.push([caixa.min[0], caixa.min[1], caixa.max[0], caixa.max[1]]);
        marcas.push((i, marca_da_frente(&caixa, fundo)));
    }
    let laços = contorno_da_uniao_retangular(&retangulos);
    if laços.is_empty() {
        return false;
    }
    let no_mundo = |p: P| {
        let q = m.posicao.aplicar([p.0, p.1, 0.0]);
        (q[0], q[1])
    };
    for (k, laco) in laços.iter().enumerate() {
        let pontos: Vec<P> = laco.iter().map(|&p| no_mundo(p)).collect();
        let ident = c.id(base, "contorno", u32::try_from(k).unwrap_or(u32::MAX));
        c.polilinha(ident, camada, &pontos, true);
    }
    for (i, (a, b)) in marcas {
        let ident = c.id(base, "frente", u32::try_from(i).unwrap_or(u32::MAX));
        c.linha(ident, camada, no_mundo(a), no_mundo(b));
    }
    true
}

/// A marca da frente de um trecho, no sistema do móvel: a aresta da caixa do lado da frente (o
/// oposto de `fundo`, que aponta do trecho para o fundo), deslocada para dentro da caixa com o
/// mesmo recuo da caixa de um trecho só.
fn marca_da_frente(caixa: &CaixaDoMovel, fundo: [f64; 3]) -> (P, P) {
    let (x0, y0, x1, y1) = (caixa.min[0], caixa.min[1], caixa.max[0], caixa.max[1]);
    if fundo[0].abs() > fundo[1].abs() {
        let profundidade = x1 - x0;
        let recuo = (profundidade * 0.08)
            .clamp(10.0, 60.0)
            .min(profundidade / 2.0);
        let (frente, dentro) = if fundo[0] > 0.0 {
            (x0, recuo)
        } else {
            (x1, -recuo)
        };
        ((frente + dentro, y0), (frente + dentro, y1))
    } else {
        let profundidade = y1 - y0;
        let recuo = (profundidade * 0.08)
            .clamp(10.0, 60.0)
            .min(profundidade / 2.0);
        let (frente, dentro) = if fundo[1] > 0.0 {
            (y0, recuo)
        } else {
            (y1, -recuo)
        };
        ((x0, frente + dentro), (x1, frente + dentro))
    }
}

/// O nome do ambiente (e a área do cômodo que aponta para ele), no centro do cômodo ou das
/// paredes.
fn nome_do_ambiente(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Ambiente>,
    paredes: &[&ParedeGeo],
) {
    let Some(a) = projeto.obter(id) else { return };
    let comodo = projeto
        .comodos()
        .iter()
        .find(|(_, k)| k.ambiente == Some(id) && k.contorno.iter().all(|p| p.e_finito()));
    let (centro, area) = match comodo {
        Some((_, k)) => {
            let pts: Vec<P> = k.contorno.iter().map(|p| (p.x, p.y)).collect();
            (
                centroide(&pts),
                Some(area_com_sinal(&pts).abs() / 1_000_000.0),
            )
        }
        None => {
            let pts: Vec<P> = paredes
                .iter()
                .filter(|g| g.ambiente == id)
                .flat_map(|g| [g.inicio, g.ponto(g.comprimento, 0.0)])
                .collect();
            if pts.is_empty() {
                return;
            }
            let cx = caixa_dos_pontos(&pts);
            (((cx[0] + cx[2]) / 2.0, (cx[1] + cx[3]) / 2.0), None)
        }
    };
    let altura = 3.5 * c.p.escala_valida();
    let ident = c.id(id.uuid(), "nome", 0);
    c.texto_centrado(ident, centro, altura, &a.nome, 0.0);
    if let Some(m2) = area {
        let texto = format!("{} m²", formatar_area(m2));
        let ident = c.id(id.uuid(), "area", 0);
        let abaixo = (centro.0, centro.1 - 1.8 * altura);
        c.texto_centrado(ident, abaixo, 2.5 * c.p.escala_valida(), &texto, 0.0);
    }
}

/// Duas casas, vírgula decimal.
fn formatar_area(m2: f64) -> String {
    format!("{m2:.2}").replace('.', ",")
}

/// Centroide de área do polígono (média dos vértices se a área é nula).
fn centroide(pts: &[P]) -> P {
    let a = area_com_sinal(pts);
    let n = pts.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if a.abs() <= TOL {
        let s = pts.iter().fold((0.0, 0.0), |s, &p| soma(s, p));
        return mul(s, 1.0 / n as f64);
    }
    let o = pts[0];
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..n {
        let (p, q) = (sub(pts[i], o), sub(pts[(i + 1) % n], o));
        let k = cruz(p, q);
        cx += (p.0 + q.0) * k;
        cy += (p.1 + q.1) * k;
    }
    (o.0 + cx / (6.0 * a), o.1 + cy / (6.0 * a))
}
