//! Geometria 3D das ferragens desenhadas (dobradiça de caneco, corrediça telescópica e puxador)
//! em todos os pontos de partida da biblioteca, nas três sobreposições (total, meia e embutida).
//!
//! Não basta o desenho existir: cada peça tem de estar no lugar certo.
//! - Dobradiça: o centro do caneco fica na linha do furo (±0,01 mm), e o braço vai para o lado
//!   da lateral, para dentro da caixa.
//! - Corrediça: o perfil começa na frente da lateral da gaveta (±0,5 mm, no sistema do trecho,
//!   em que a frente é a de menor Y).
//! - Puxador: a peça fica do lado de fora da frente. A verdade é a lateral da dobradiça da mesma
//!   porta (fica para dentro); sem dobradiça, a frente do próprio trecho.
//!
//! Todo desenho tem de sair (`desenhado`) e sem aviso. Os pontos de canto usam a dobradiça de
//! ligação e a ferragem de canto do catálogo de `modelos_de_canto.rs`.

use catalogo::CatalogoDaEmpresa;
use chapas::forma3d::{DesenhoFerragem, desenhar_ferragens};
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::*;

/// Quantas linhas de problema a mensagem de falha mostra (todas são contadas).
const LINHAS_NA_FALHA: usize = 200;

/// Sobreposições (meia e embutida) conferidas além da total: 21 pontos de partida têm porta, e
/// cada um tem as duas. Se a conta mudar, o teste avisa, para não perder cobertura em silêncio.
const SOBREPOSICOES_TESTADAS: usize = 42;

/// O caneco é o primeiro cilindro do desenho da dobradiça: 12 lados, com as duas tampas, são 48
/// triângulos (`dobradica.rs`, o cilindro do caneco vem antes da caixa e das barras).
const TRIANGULOS_DO_CANECO: usize = 48;

fn chapa_m(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa_m("MDF-B18", "MDF Branco 18", 18, false),
            chapa_m("MDF-B06", "MDF Branco 6", 6, false),
            chapa_m("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIG-45", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O código da ferragem de canto que o ponto pede no catálogo de teste.
fn codigo_da_ferragem_de_canto(partida: PontoDePartida) -> Option<String> {
    use modelo::TipoFerragemDeCanto::*;
    match partida.ferragem_de_canto()? {
        Carrossel => Some("CARROSSEL".into()),
        CantoMagico => Some("CANTO-MAGICO".into()),
        MeiaLua => None,
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIG-45".into()),
        ferragem_de_canto: codigo_da_ferragem_de_canto(partida),
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn soma(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norma(a: V) -> f64 {
    dot(a, a).sqrt()
}

fn esc(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dims(c: &Chapa) -> V {
    let d = c.dimensoes();
    [d.comprimento.mm(), d.largura.mm(), d.espessura.mm()]
}

fn local(c: &Chapa, face: Face, x: f64, y: f64, p: f64) -> V {
    let [cc, l, e] = dims(c);
    match face {
        Face::Principal => [x, y, e - p],
        Face::Verso => [x, y, p],
        Face::C1 => [x, p, y],
        Face::C2 => [x, l - p, y],
        Face::L1 => [p, x, y],
        Face::L2 => [cc - p, x, y],
    }
}

/// A normal da face apontando para fora da chapa, no sistema do móvel.
fn saida(c: &Chapa, face: Face) -> V {
    let d = face.direcao_para_dentro();
    esc(
        c.posicao
            .aplicar_vetor([f64::from(d[0]), f64::from(d[1]), f64::from(d[2])]),
        -1.0,
    )
}

fn centro(c: &Chapa) -> V {
    c.posicao.aplicar(esc(dims(c), 0.5))
}

/// A caixa (no sistema `t`) da chapa: (mínimo, máximo).
fn caixa(c: &Chapa, t: &Transformacao) -> (V, V) {
    let [cc, l, e] = dims(c);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for i in 0..8 {
        let p = [
            if i & 1 == 1 { cc } else { 0.0 },
            if i & 2 == 2 { l } else { 0.0 },
            if i & 4 == 4 { e } else { 0.0 },
        ];
        let q = t.aplicar(c.posicao.aplicar(p));
        for (k, valor) in q.iter().enumerate() {
            min[k] = min[k].min(*valor);
            max[k] = max[k].max(*valor);
        }
    }
    (min, max)
}

/// Os furos da chapa que são da ferragem `f`: (face, x, y).
fn furos(c: &Chapa, f: Id<FerragemAplicada>) -> Vec<(Face, f64, f64)> {
    c.usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                face,
                x,
                y,
                origem: OrigemUsinagem::Ferragem(o),
                ..
            } if *o == f => Some((*face, x.mm(), y.mm())),
            _ => None,
        })
        .collect()
}

/// O centro médio dos vértices de um desenho.
fn centro_dos_vertices(triangulos: &[[V; 3]]) -> V {
    let pontos: Vec<V> = triangulos.iter().flatten().copied().collect();
    esc(
        pontos.iter().fold([0.0; 3], |a, b| soma(a, *b)),
        1.0 / pontos.len() as f64,
    )
}

/// Transformação do trecho da chapa (móvel <- trecho); a identidade sem receita ou sem chave.
fn trecho_de(p: &Projeto, c: &Chapa) -> Transformacao {
    let k = c.chave().map(|k| k.trecho).unwrap_or(0);
    p.obter(c.movel)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.transformacao_do_trecho(usize::from(k)))
        .unwrap_or_else(Transformacao::identidade)
}

/// Conta e lista o que a conferência acha. `problemas` tem uma linha por achado.
#[derive(Default)]
struct Conferencia {
    desenhos: usize,
    problemas: Vec<String>,
}

fn conferir(nome_caso: &str, p: &Projeto, conf: &mut Conferencia) {
    let d = desenhar_ferragens(p);
    for a in &d.avisos {
        conf.problemas.push(format!("{nome_caso}: AVISO {a}"));
    }
    for x in &d.desenhos {
        conf.desenhos += 1;
        if !x.desenhado {
            conf.problemas
                .push(format!("{nome_caso}: {} ficou como reserva", x.nome));
            continue;
        }
        let Some(f) = p.obter(x.ferragem) else {
            continue;
        };
        let Some(it) = p.obter(f.item) else {
            continue;
        };
        let chs: Vec<&Chapa> = f.chapas.iter().filter_map(|c| p.obter(*c)).collect();
        match &it.regra {
            RegraFuracao::DobradicaCaneco(_) => conferir_dobradica(nome_caso, x, &chs, conf),
            RegraFuracao::CorredicaTelescopica(_) => {
                conferir_corredica(nome_caso, p, x, f.posicao, &chs, conf)
            }
            RegraFuracao::Puxador(_) => conferir_puxador(nome_caso, p, x, f, &chs, conf),
            _ => {}
        }
    }
}

fn conferir_dobradica(
    nome_caso: &str,
    x: &DesenhoFerragem,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let (Some(lat), Some(porta)) = (chs.first(), chs.get(1)) else {
        conf.problemas
            .push(format!("{nome_caso}: dobradiça sem as duas chapas"));
        return;
    };
    let Some(&(face, fx, fy)) = furos(porta, x.ferragem).first() else {
        conf.problemas
            .push(format!("{nome_caso}: dobradiça sem furo na porta"));
        return;
    };
    let boca = porta.posicao.aplicar(local(porta, face, fx, fy, 0.0));
    let n = saida(porta, face);
    let Some(caneco) = x.triangulos.get(..TRIANGULOS_DO_CANECO) else {
        conf.problemas
            .push(format!("{nome_caso}: desenho da dobradiça sem o caneco"));
        return;
    };
    let r = sub(centro_dos_vertices(caneco), boca);
    let perp = norma(sub(r, esc(n, dot(r, n))));
    if perp > 0.01 {
        conf.problemas.push(format!(
            "{nome_caso}: caneco {:?} fora do furo por {perp:.3} mm",
            porta.papel
        ));
    }
    // O braço vai para o lado da lateral: a lateral fica do lado de dentro da porta, e a ponta
    // mais longe do caneco também.
    let sinal_lateral = dot(sub(centro(lat), centro(porta)), n);
    let mais_longe = x
        .triangulos
        .iter()
        .flatten()
        .map(|v| dot(sub(*v, boca), n))
        .fold(f64::NEG_INFINITY, f64::max);
    if sinal_lateral <= 0.0 || mais_longe <= 0.0 {
        conf.problemas.push(format!(
            "{nome_caso}: braço da dobradiça do lado errado (lateral {sinal_lateral:.1}, braço {mais_longe:.1})"
        ));
    }
}

fn conferir_corredica(
    nome_caso: &str,
    p: &Projeto,
    x: &DesenhoFerragem,
    posicao: Medida,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let Some(gaveta) = chs.get(1) else {
        conf.problemas
            .push(format!("{nome_caso}: corrediça sem a lateral da gaveta"));
        return;
    };
    let t = trecho_de(p, gaveta).inversa();
    let (gmin, gmax) = caixa(gaveta, &t);
    let mut pmin = f64::INFINITY;
    let mut pmax = f64::NEG_INFINITY;
    for v in x.triangulos.iter().flatten() {
        let q = t.aplicar(*v);
        pmin = pmin.min(q[1]);
        pmax = pmax.max(q[1]);
    }
    if (pmin - gmin[1]).abs() > 0.5 {
        conf.problemas.push(format!(
            "{nome_caso}: corrediça não começa na frente (perfil y {pmin:.1}..{pmax:.1}, lateral da gaveta y {:.1}..{:.1}, posição {} mm)",
            gmin[1],
            gmax[1],
            posicao.mm()
        ));
    }
}

fn conferir_puxador(
    nome_caso: &str,
    p: &Projeto,
    x: &DesenhoFerragem,
    f: &FerragemAplicada,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let Some(frente) = chs.first() else {
        conf.problemas
            .push(format!("{nome_caso}: puxador sem a frente"));
        return;
    };
    let n = saida(frente, Face::Principal);
    let lado_do_puxador = dot(sub(centro_dos_vertices(&x.triangulos), centro(frente)), n);
    // Verdade: a lateral da dobradiça da mesma porta fica do lado de dentro.
    let dobradica = p.ferragens().iter().find_map(|(_, g)| {
        let i = p.obter(g.item)?;
        (matches!(i.regra, RegraFuracao::DobradicaCaneco(_)) && g.chapas.get(1) == f.chapas.first())
            .then(|| g.chapas[0])
    });
    let (lado_de_dentro, fonte) = match dobradica.and_then(|l| p.obter(l)) {
        Some(lateral) => (dot(sub(centro(lateral), centro(frente)), n), "dobradiça"),
        None => {
            let frente_do_trecho = trecho_de(p, frente).aplicar_vetor([0.0, -1.0, 0.0]);
            (-dot(frente_do_trecho, n), "frente do trecho")
        }
    };
    if lado_do_puxador * lado_de_dentro >= 0.0 {
        conf.problemas.push(format!(
            "{nome_caso}: puxador do lado de DENTRO de {:?} (verdade por {fonte}; lado do puxador {lado_do_puxador:.1}, lado de dentro {lado_de_dentro:.1})",
            frente.papel
        ));
    }
}

/// O mesmo móvel com a sobreposição `sobreposicao` ("meia" ou "embutida") em todos os trechos.
/// `None` se o móvel não tem porta (a sobreposição é da porta; gaveteiro e aéreo sem porta
/// ficam de fora).
fn com_sobreposicao(p: &Projeto, m: Id<Movel>, sobreposicao: &str) -> Option<Projeto> {
    let mut q = p.clone();
    let r = q.obter(m).and_then(|mv| mv.receita.clone())?;
    let mut v = serde_json::to_value(&r).expect("receita em JSON");
    fn trocar(v: &mut serde_json::Value, s: &str) {
        match v {
            serde_json::Value::Object(o) => {
                for (k, x) in o.iter_mut() {
                    if k == "sobreposicao" {
                        *x = serde_json::json!(s);
                    } else {
                        trocar(x, s);
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| trocar(x, s)),
            _ => {}
        }
    }
    trocar(&mut v, sobreposicao);
    let r2: Receita = serde_json::from_value(v).expect("receita com a sobreposição");
    if r2 == r {
        return None;
    }
    q.transacao("sobreposicao", |tx| {
        tx.alterar(m, |mv| mv.receita = Some(r2.clone()))?;
        Ok(())
    })
    .expect("trocar a sobreposição");
    let mut ids = chapas::IdsSequenciais::novo(0x7000_0000);
    chapas::recalcular_movel(&mut q, m, &mut ids).expect("recalcular o móvel");
    Some(q)
}

#[test]
fn geometria_das_ferragens_em_todos_os_pontos_de_partida() {
    let mut conf = Conferencia::default();
    let mut inseridos = 0;
    let mut sobreposicoes = 0;
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = match s.inserir_movel_com_medidas(&pedido(partida), &catalogo(), [None; 2]) {
            Ok((m, _)) => m,
            Err(e) => panic!("{}: não insere: {e:?}", partida.nome()),
        };
        inseridos += 1;
        let p = s.projeto().clone();
        conferir(partida.nome(), &p, &mut conf);
        for sobreposicao in ["meia", "embutida"] {
            if let Some(q) = com_sobreposicao(&p, m, sobreposicao) {
                sobreposicoes += 1;
                conferir(
                    &format!("{} [{sobreposicao}]", partida.nome()),
                    &q,
                    &mut conf,
                );
            }
        }
        // A cena da obra também monta sem pânico.
        let _ = s.cena_da_obra();
    }
    assert_eq!(inseridos, PontoDePartida::TODOS.len());
    // 21 pontos têm porta (meia e embutida cada um); os outros 4 não têm sobreposição a trocar.
    assert_eq!(
        sobreposicoes, SOBREPOSICOES_TESTADAS,
        "a cobertura das sobreposições mudou"
    );
    assert!(conf.desenhos > 0, "nenhuma ferragem foi desenhada");
    assert!(
        conf.problemas.is_empty(),
        "{} problema(s) de geometria em {} desenhos:\n{}",
        conf.problemas.len(),
        conf.desenhos,
        conf.problemas
            .iter()
            .take(LINHAS_NA_FALHA)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Puxador numa frente cuja face principal aponta para dentro: gira a frente 180° no eixo X
/// local (mesmo lugar no espaço, furo passante espelhado em y) e confere que o puxador continua
/// do lado de fora.
#[test]
fn puxador_numa_frente_com_a_face_principal_para_dentro_sai_do_lado_de_fora() {
    let mut conf = Conferencia::default();
    for partida in [
        PontoDePartida::Balcao,
        PontoDePartida::Gaveteiro,
        PontoDePartida::RoupeiroDeCorrer,
    ] {
        let mut s = Sessao::nova();
        s.inserir_movel_com_medidas(&pedido(partida), &catalogo(), [None; 2])
            .expect("inserir o móvel");
        let mut p = s.projeto().clone();
        let frentes: Vec<Id<Chapa>> = p
            .ferragens()
            .iter()
            .filter(|(_, f)| {
                p.obter(f.item)
                    .is_some_and(|i| matches!(i.regra, RegraFuracao::Puxador(_)))
            })
            .filter_map(|(_, f)| f.chapas.first().copied())
            .collect();
        assert!(!frentes.is_empty(), "{}: sem puxador", partida.nome());
        p.transacao("virar", |tx| {
            for c in &frentes {
                tx.alterar(*c, |ch| {
                    let [_, l, e] = dims(ch);
                    let r = ch.posicao.rotacao;
                    let mut nova = ch.posicao;
                    for (linha, linha_antiga) in nova.rotacao.iter_mut().zip(r.iter()) {
                        linha[1] = -linha_antiga[1];
                        linha[2] = -linha_antiga[2];
                    }
                    let desloc = ch.posicao.aplicar_vetor([0.0, l, e]);
                    for (t, d) in nova.translacao.iter_mut().zip(desloc.iter()) {
                        *t += d;
                    }
                    ch.posicao = nova;
                    // Girar a peça 180° em X troca a face de cada furo (a principal vira a de
                    // dentro) e espelha Y; a profundidade e X ficam como estão.
                    for u in &mut ch.usinagens {
                        if let Usinagem::Furo { face, y, .. } = u {
                            let nova_face = match *face {
                                Face::Principal => Face::Verso,
                                Face::Verso => Face::Principal,
                                outra => outra,
                            };
                            if nova_face != *face {
                                *face = nova_face;
                                *y = Medida::de_mm(l - y.mm()).expect("medida do furo espelhado");
                            }
                        }
                    }
                })?;
            }
            Ok(())
        })
        .expect("virar as frentes");
        conferir(
            &format!("{} [principal para dentro]", partida.nome()),
            &p,
            &mut conf,
        );
    }
    assert!(conf.problemas.is_empty(), "{}", conf.problemas.join("\n"));
}
