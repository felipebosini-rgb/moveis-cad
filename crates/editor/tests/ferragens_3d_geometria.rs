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
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use chapas::forma3d::{
    DesenhoFerragem, DesenhosDasFerragens, Detalhe, NOME_DAS_FERRAGENS_INTERNAS, desenhar_ferragens,
};
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::*;
use vista3d::{CenaVista, ModoVista, VarianteMaquete};

/// Quantas linhas de problema a mensagem de falha mostra (todas são contadas).
const LINHAS_NA_FALHA: usize = 200;

/// Sobreposições (meia e embutida) conferidas além da total: 21 pontos de partida têm porta, e
/// cada um tem as duas. Se a conta mudar, o teste avisa, para não perder cobertura em silêncio.
const SOBREPOSICOES_TESTADAS: usize = 42;

/// O caneco é o primeiro cilindro do desenho da dobradiça: 12 lados, com as duas tampas, são 48
/// triângulos (`dobradica.rs`, o cilindro do caneco vem antes da caixa e das barras).
const TRIANGULOS_DO_CANECO: usize = 48;

/// A coluna do cesto de canto é o primeiro cilindro do desenho, com 12 lados no completo: 4
/// triângulos por lado.
const TRIANGULOS_DA_COLUNA: usize = 4 * 12;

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
    item_com_forma(codigo, regra, FormaFerragem::default())
}

fn item_com_forma(codigo: &str, regra: RegraFuracao, forma: FormaFerragem) -> ItemFerragem {
    ItemFerragem {
        forma,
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
            item_com_forma(
                "PIS-80",
                RegraFuracao::pistao(),
                FormaFerragem {
                    diametro: Some(Medida::de_decimos(160)),
                    ..FormaFerragem::default()
                },
            ),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("LIG-45", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
            item("MEIA-LUA", RegraFuracao::meia_lua()),
            item("PARAFUSO", RegraFuracao::parafuso_montagem()),
            item_com_forma(
                "TRILHO-CANAL",
                RegraFuracao::Trilho(RegraTrilho {
                    fixacao: FixacaoTrilho::Canal {
                        largura: Medida::de_decimos(30),
                        profundidade: Medida::de_decimos(100),
                    },
                    ..RegraTrilho::default()
                }),
                FormaFerragem {
                    largura: Some(Medida::de_decimos(400)),
                    altura: Some(Medida::de_decimos(100)),
                    ..FormaFerragem::default()
                },
            ),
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
        MeiaLua => Some("MEIA-LUA".into()),
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    pedido_com(partida, "TRILHO-2")
}

/// O pedido com o trilho dado (o nome do item no catálogo).
fn pedido_com(partida: PontoDePartida, trilho: &str) -> PedidoDeInsercao {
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
        trilho: Some(trilho.into()),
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
    /// Os modelos (nome da regra) que tiveram ao menos uma ferragem conferida.
    modelos_conferidos: BTreeSet<&'static str>,
}

/// Os modelos de ferragem que têm desenho 3D (o nome da regra, como em `chapas::regras`), menos o
/// parafuso de montagem, que o pedido de inserção não escolhe (ver `TRILHOS`).
const MODELOS_COM_DESENHO: [&str; 10] = [
    "dobradica_caneco",
    "corredica_telescopica",
    "puxador",
    "minifix",
    "cavilha",
    "suporte_prateleira",
    "pistao",
    "trilho",
    "dobradica_de_ligacao",
    "ferragem_de_canto",
];

/// O nome do modelo de uma regra com desenho 3D (`None` para as que não têm).
fn modelo_com_desenho(regra: &RegraFuracao) -> Option<&'static str> {
    MODELOS_COM_DESENHO
        .iter()
        .find(|m| **m == chapas::regras::nome_do_modelo(regra))
        .copied()
}

fn conferir(nome_caso: &str, p: &Projeto, conf: &mut Conferencia) {
    let d = desenhar_ferragens(p, Detalhe::Completo);
    for a in &d.avisos {
        conf.problemas.push(format!("{nome_caso}: AVISO {a}"));
    }
    // Uma conferência por ferragem (`individuais`): o objeto agrupado só junta as internas.
    for x in &d.individuais {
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
        if let Some(modelo) = modelo_com_desenho(&it.regra) {
            conf.modelos_conferidos.insert(modelo);
        }
        match &it.regra {
            RegraFuracao::DobradicaCaneco(_) => conferir_dobradica(nome_caso, x, &chs, conf),
            RegraFuracao::CorredicaTelescopica(_) => {
                conferir_corredica(nome_caso, p, x, f.posicao, &chs, conf)
            }
            RegraFuracao::Puxador(_) => conferir_puxador(nome_caso, p, x, f, &chs, conf),
            RegraFuracao::Minifix(r) => conferir_minifix(nome_caso, x, r, &chs, conf),
            RegraFuracao::Cavilha(r) => conferir_cavilha(nome_caso, x, r, &chs, conf),
            RegraFuracao::ParafusoMontagem(r) => conferir_parafuso(nome_caso, x, r, &chs, conf),
            RegraFuracao::SuportePrateleira(_) => conferir_suporte(nome_caso, x, &chs, conf),
            RegraFuracao::Pistao(_) => conferir_pistao(nome_caso, p, x, &chs, conf),
            RegraFuracao::Trilho(r) => conferir_trilho(nome_caso, p, x, r, &chs, conf),
            RegraFuracao::FerragemDeCanto(r) => conferir_canto(nome_caso, p, x, r, &chs, conf),
            RegraFuracao::DobradicaDeLigacao(_) => conferir_ligacao(nome_caso, x, &chs, conf),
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

/// As variantes de trilho: por parafusos e por canal. A junção é a do molde (minifix); o parafuso
/// de montagem é conferido em `chapas/tests/forma3d.rs`, porque o pedido não escolhe a junção.
const TRILHOS: [&str; 2] = ["TRILHO-2", "TRILHO-CANAL"];

#[test]
fn geometria_das_ferragens_em_todos_os_pontos_de_partida() {
    let mut conf = Conferencia::default();
    let mut inseridos = 0;
    let mut sobreposicoes = 0;
    for trilho in TRILHOS {
        for partida in PontoDePartida::TODOS {
            let nome = format!("{} [{trilho}]", partida.nome());
            let mut s = Sessao::nova();
            let m = match s.inserir_movel_com_medidas(
                &pedido_com(partida, trilho),
                &catalogo(),
                [None; 2],
            ) {
                Ok((m, _)) => m,
                Err(e) => panic!("{nome}: não insere: {e:?}"),
            };
            inseridos += 1;
            let p = s.projeto().clone();
            conferir(&nome, &p, &mut conf);
            for sobreposicao in ["meia", "embutida"] {
                if let Some(q) = com_sobreposicao(&p, m, sobreposicao) {
                    sobreposicoes += 1;
                    conferir(&format!("{nome} [{sobreposicao}]"), &q, &mut conf);
                }
            }
            // A cena da obra também monta sem pânico.
            let _ = s.cena_da_obra();
        }
    }
    assert_eq!(inseridos, PontoDePartida::TODOS.len() * TRILHOS.len());
    // 21 pontos têm porta (meia e embutida cada um); os outros 4 não têm sobreposição a trocar.
    assert_eq!(
        sobreposicoes,
        SOBREPOSICOES_TESTADAS * TRILHOS.len(),
        "a cobertura das sobreposições mudou"
    );
    assert!(conf.desenhos > 0, "nenhuma ferragem foi desenhada");
    // Cada ferragem com desenho na regra tem o seu desenho (o agrupamento não perde nenhuma).
    assert_eq!(
        conf.modelos_conferidos.len(),
        MODELOS_COM_DESENHO.len(),
        "modelos sem conferência: {:?}",
        MODELOS_COM_DESENHO
            .iter()
            .filter(|m| !conf.modelos_conferidos.contains(*m))
            .collect::<Vec<_>>()
    );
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

/// Os desenhos (um por ferragem) de canto de um projeto, no detalhe dado.
fn desenhos_de_canto(p: &Projeto, detalhe: Detalhe) -> Vec<DesenhoFerragem> {
    desenhar_ferragens(p, detalhe)
        .individuais
        .into_iter()
        .filter(|x| {
            p.obter(x.ferragem)
                .and_then(|f| p.obter(f.item))
                .is_some_and(|i| matches!(i.regra, RegraFuracao::FerragemDeCanto(_)))
        })
        .collect()
}

/// O canto mágico do balcão cego (o caso do B1 da revisão): as bandejas ficam no vão do trecho,
/// encostadas na lateral furada, sem sair pela frente nem atravessar a lateral do outro trecho.
#[test]
fn canto_magico_do_balcao_cego_fica_no_vao_do_trecho() {
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(
        &pedido_com(PontoDePartida::BalcaoCegoComCantoMagico, "TRILHO-2"),
        &catalogo(),
        [None; 2],
    )
    .expect("inserir o balcão cego");
    let p = s.projeto().clone();
    let mut conf = Conferencia::default();
    conferir("balcão cego com canto mágico", &p, &mut conf);
    assert!(conf.problemas.is_empty(), "{}", conf.problemas.join("\n"));
    assert_eq!(
        desenhos_de_canto(&p, Detalhe::Completo).len(),
        1,
        "o balcão cego tem um canto mágico desenhado"
    );
}

/// O mesmo projeto com a ferragem de canto trocada pelo item `codigo` (a furação é a do carrossel,
/// que é a da meia-lua: base e tampo com os furos na mesma posição). A inserção não aceita um item
/// de outro tipo no ponto de partida, por isso a troca é feita depois.
fn com_item_de_canto(s: &mut Sessao, codigo: &str) -> Projeto {
    let item = s
        .trazer_item_do_catalogo(&catalogo(), codigo)
        .expect("trazer o item de canto do catálogo");
    let mut q = s.projeto().clone();
    let canto = q
        .ferragens()
        .iter()
        .find(|(_, f)| {
            q.obter(f.item)
                .is_some_and(|i| matches!(i.regra, RegraFuracao::FerragemDeCanto(_)))
        })
        .map(|(i, _)| i)
        .expect("a ferragem de canto");
    q.transacao("trocar o item do canto", |tx| {
        tx.alterar(canto, |f| f.item = item)?;
        Ok(())
    })
    .expect("trocar o item da ferragem de canto");
    q
}

/// O carrossel e a meia-lua (fixação na base e no tampo): o cesto é um disco no vão, centrado na
/// coluna, que passa pelos furos da base e do tampo. A meia-lua não tem ponto de partida próprio:
/// entra no balcão de canto com carrossel, com o item da meia-lua.
#[test]
fn carrossel_e_meia_lua_ficam_no_vao_com_a_coluna_nos_furos() {
    let mut conf = Conferencia::default();
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(
        &pedido_com(PontoDePartida::BalcaoDeCantoComCarrossel, "TRILHO-2"),
        &catalogo(),
        [None; 2],
    )
    .expect("inserir o balcão de canto");
    for (rotulo, codigo) in [("carrossel", "CARROSSEL"), ("meia-lua", "MEIA-LUA")] {
        let p = if codigo == "CARROSSEL" {
            s.projeto().clone()
        } else {
            com_item_de_canto(&mut s, codigo)
        };
        conferir(rotulo, &p, &mut conf);
        let cestos = desenhos_de_canto(&p, Detalhe::Completo);
        assert_eq!(cestos.len(), 1, "{rotulo}: um cesto de canto desenhado");
        let codigo_do_cesto = cestos
            .first()
            .and_then(|x| p.obter(x.ferragem))
            .and_then(|f| p.obter(f.item))
            .map(|i| i.codigo.clone());
        assert_eq!(
            codigo_do_cesto.as_deref(),
            Some(codigo),
            "{rotulo}: o cesto veio do item errado"
        );
    }
    assert!(conf.problemas.is_empty(), "{}", conf.problemas.join("\n"));
}

/// O disco e a coluna do canto seguem os lados do detalhe: 6 na maquete e 12 (coluna) e 16 (discos)
/// no completo. Cada cilindro tem 4 triângulos por lado.
#[test]
fn disco_do_canto_segue_os_lados_do_detalhe() {
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(
        &pedido_com(PontoDePartida::BalcaoDeCantoComCarrossel, "TRILHO-2"),
        &catalogo(),
        [None; 2],
    )
    .expect("inserir o balcão de canto");
    let p = s.projeto().clone();
    // A coluna e os dois discos: três cilindros.
    assert_eq!(
        desenhos_de_canto(&p, Detalhe::Simplificado)
            .first()
            .map(|x| x.triangulos.len()),
        Some(3 * 4 * 6),
        "maquete: coluna e discos de 6 lados"
    );
    assert_eq!(
        desenhos_de_canto(&p, Detalhe::Completo)
            .first()
            .map(|x| x.triangulos.len()),
        Some(4 * 12 + 2 * 4 * 16),
        "completo: coluna de 12 lados e discos de 16"
    );
}

/// Copia o projeto com a forma do item de código `codigo` mudada por `mudar`.
fn com_forma_do_item(p: &Projeto, codigo: &str, mudar: impl FnOnce(&mut FormaFerragem)) -> Projeto {
    let mut q = p.clone();
    let item = q
        .itens_ferragem()
        .iter()
        .find(|(_, it)| it.codigo == codigo)
        .map(|(i, _)| i)
        .expect("o item no projeto");
    q.transacao("forma", |tx| {
        tx.alterar(item, |it| mudar(&mut it.forma))?;
        Ok(())
    })
    .expect("trocar a forma do item");
    q
}

/// A soma das três medidas (mm) da caixa do primeiro desenho cuja regra satisfaz `regra`. No
/// detalhe simplificado, sem as bases do pistão (30 mm), que fixariam a medida em Z.
fn tamanho_do(p: &Projeto, regra: impl Fn(&RegraFuracao) -> bool) -> f64 {
    let d = desenhar_ferragens(p, Detalhe::Simplificado);
    let x = d
        .individuais
        .iter()
        .find(|x| {
            p.obter(x.ferragem)
                .and_then(|f| p.obter(f.item))
                .is_some_and(|i| regra(&i.regra))
        })
        .expect("a ferragem desenhada");
    assert!(
        x.desenhado,
        "{}: saiu como reserva, não como desenho",
        x.nome
    );
    let vs: Vec<V> = x.triangulos.iter().flatten().copied().collect();
    let (lo, hi) = caixa_de_vertices(&vs);
    (0..3).map(|k| hi[k] - lo[k]).sum()
}

/// A forma do item muda o tamanho do desenho (a pendência 3 da revisão): o diâmetro do pistão e a
/// largura do trilho de canal entram na medida do desenho, para mais e para menos.
#[test]
fn forma_do_item_muda_o_tamanho_do_desenho() {
    // Pistão: o diâmetro da forma (16 mm no catálogo de teste, 30 mm depois).
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(
        &pedido(PontoDePartida::AereoBasculante),
        &catalogo(),
        [None; 2],
    )
    .expect("inserir o aéreo basculante");
    let p = s.projeto().clone();
    let pistao = |r: &RegraFuracao| matches!(r, RegraFuracao::Pistao(_));
    let antes = tamanho_do(&p, pistao);
    let grosso = com_forma_do_item(&p, "PIS-80", |f| {
        f.diametro = Some(Medida::de_mm(30.0).expect("medida"));
    });
    let depois = tamanho_do(&grosso, pistao);
    assert!(
        depois > antes + 5.0,
        "o pistão de 30 mm não cresce em relação ao de 16 mm ({antes:.1} -> {depois:.1})"
    );

    // Trilho de canal: a largura da forma (40 mm no catálogo de teste, 30 mm depois).
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(
        &pedido_com(PontoDePartida::RoupeiroDeCorrer, "TRILHO-CANAL"),
        &catalogo(),
        [None; 2],
    )
    .expect("inserir o roupeiro de correr");
    let p = s.projeto().clone();
    let trilho = |r: &RegraFuracao| matches!(r, RegraFuracao::Trilho(_));
    let largo = tamanho_do(&p, trilho);
    let estreito = com_forma_do_item(&p, "TRILHO-CANAL", |f| {
        f.largura = Some(Medida::de_mm(30.0).expect("medida"));
    });
    let menor = tamanho_do(&estreito, trilho);
    assert!(
        largo > menor + 5.0,
        "o trilho de 40 mm não é maior que o de 30 mm ({largo:.1} e {menor:.1})"
    );
}

// ---------------------------------------------------------------- conferências por modelo

/// A tolerância (mm) das conferências de posição.
const TOL: f64 = 0.01;

/// Um furo da chapa de uma ferragem, no sistema do móvel: a boca (na face), o sentido para dentro
/// da peça e as medidas do furo.
#[derive(Clone, Copy, Debug)]
struct Medido {
    face: Face,
    boca: V,
    para_dentro: V,
    diametro: f64,
    profundidade: f64,
}

fn medidos(c: &Chapa, f: Id<FerragemAplicada>) -> Vec<Medido> {
    c.usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                profundidade,
                origem: OrigemUsinagem::Ferragem(o),
                ..
            } if *o == f => Some(Medido {
                face: *face,
                boca: c.posicao.aplicar(local(c, *face, x.mm(), y.mm(), 0.0)),
                para_dentro: esc(saida(c, *face), -1.0),
                diametro: diametro.mm(),
                profundidade: profundidade.mm(),
            }),
            _ => None,
        })
        .collect()
}

/// As pontas dos rasgos da ferragem na chapa, no sistema do móvel.
fn pontas_dos_rasgos(c: &Chapa, f: Id<FerragemAplicada>) -> Vec<V> {
    let mut pontos = Vec::new();
    for u in &c.usinagens {
        let Usinagem::Rasgo {
            face,
            de,
            ate,
            origem: OrigemUsinagem::Ferragem(o),
            ..
        } = u
        else {
            continue;
        };
        if *o != f {
            continue;
        }
        for ponto in [de, ate] {
            pontos.push(
                c.posicao
                    .aplicar(local(c, *face, ponto.x.mm(), ponto.y.mm(), 0.0)),
            );
        }
    }
    pontos
}

/// A face larga (principal ou verso), e não uma borda.
fn larga(face: Face) -> bool {
    matches!(face, Face::Principal | Face::Verso)
}

/// Tem um vértice do desenho em `p` (±0,01 mm)? Os centros das bases dos cilindros são vértices.
fn tem_vertice(tris: &[[V; 3]], p: V) -> bool {
    tris.iter().flatten().any(|v| norma(sub(*v, p)) < TOL)
}

/// Tem um vértice do desenho num anel de raio `raio` em torno de `centro`, no plano perpendicular
/// a `eixo`? (É a borda de um cilindro com base em `centro` e eixo `eixo`.)
fn tem_anel(tris: &[[V; 3]], centro: V, eixo: V, raio: f64) -> bool {
    tris.iter().flatten().any(|v| {
        let d = sub(*v, centro);
        (norma(d) - raio).abs() < TOL && dot(d, eixo).abs() < TOL
    })
}

/// O produto vetorial.
fn cruz(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// O vetor de mesma direção, de tamanho 1.
fn unit(a: V) -> V {
    esc(a, 1.0 / norma(a))
}

/// O eixo Z local da chapa, no sistema do móvel (a normal dela).
fn normal_z(c: &Chapa) -> V {
    unit(c.posicao.aplicar_vetor([0.0, 0.0, 1.0]))
}

/// O eixo X local da chapa, no sistema do móvel.
fn eixo_x(c: &Chapa) -> V {
    unit(c.posicao.aplicar_vetor([1.0, 0.0, 0.0]))
}

/// A média de uma lista de pontos.
fn media(vs: &[V]) -> V {
    esc(
        vs.iter().fold([0.0; 3], |a, b| soma(a, *b)),
        1.0 / vs.len() as f64,
    )
}

/// Pontos ao longo de cada aresta dos triângulos (com as pontas). Uma aresta pode atravessar uma
/// chapa sem que nenhum vértice entre nela: por isso a penetração olha as arestas.
fn pontos_das_arestas(tris: &[[V; 3]]) -> Vec<V> {
    let mut pontos = Vec::with_capacity(tris.len() * 15);
    for t in tris {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            for k in 0..=4u8 {
                let f = f64::from(k) / 4.0;
                pontos.push(soma(esc(a, 1.0 - f), esc(b, f)));
            }
        }
    }
    pontos
}

/// A caixa (mínimo, máximo) de uma lista de pontos.
fn caixa_de_vertices(pontos: &[V]) -> (V, V) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in pontos {
        for e in 0..3 {
            lo[e] = lo[e].min(v[e]);
            hi[e] = hi[e].max(v[e]);
        }
    }
    (lo, hi)
}

/// Quanto o ponto `v` entra na chapa `c` (mm): a menor distância às faces, para dentro. Positivo
/// quer dizer que está dentro.
fn entra_em(c: &Chapa, v: V) -> f64 {
    let l = c.posicao.inversa().aplicar(v);
    let d = dims(c);
    (0..3)
        .map(|k| l[k].min(d[k] - l[k]))
        .fold(f64::INFINITY, f64::min)
}

/// Pior penetração (mm) dos pontos nas chapas do móvel que não são as da ferragem (`chs`), e o
/// papel da chapa que a sofre. Só entram as chapas cuja caixa encosta nos pontos (1 mm).
fn pior_penetracao(p: &Projeto, chs: &[&Chapa], pontos: &[V]) -> (f64, String) {
    let Some(primeira) = chs.first() else {
        return (0.0, String::new());
    };
    let (lo, hi) = caixa_de_vertices(pontos);
    let mut pior = (0.0_f64, String::new());
    for (_, c) in p.chapas_do_movel(primeira.movel) {
        if chs.iter().any(|x| std::ptr::eq(*x, c)) {
            continue;
        }
        let (cmin, cmax) = caixa(c, &Transformacao::identidade());
        if (0..3).any(|k| cmax[k] < lo[k] - 1.0 || cmin[k] > hi[k] + 1.0) {
            continue;
        }
        for v in pontos {
            let e = entra_em(c, *v);
            if e > pior.0 {
                pior = (e, format!("{:?}", c.papel));
            }
        }
    }
    pior
}

/// Quanto (mm) os pontos saem da caixa das chapas do mesmo trecho da chapa `c0`, no sistema do
/// trecho (0 quer dizer que cabem). A caixa é a do trecho, e não a do móvel inteiro.
fn saida_do_trecho(p: &Projeto, c0: &Chapa, pontos: &[V]) -> f64 {
    let k = c0.chave().map(|ch| ch.trecho).unwrap_or(0);
    let inv = trecho_de(p, c0).inversa();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (_, c) in p.chapas_do_movel(c0.movel) {
        if c.chave().map(|ch| ch.trecho).unwrap_or(0) != k {
            continue;
        }
        let (mn, mx) = caixa(c, &inv);
        for e in 0..3 {
            lo[e] = lo[e].min(mn[e]);
            hi[e] = hi[e].max(mx[e]);
        }
    }
    let mut pior = 0.0_f64;
    for v in pontos {
        let q = inv.aplicar(*v);
        for e in 0..3 {
            pior = pior.max(lo[e] - q[e]).max(q[e] - hi[e]);
        }
    }
    pior
}

fn conferir_minifix(
    nome_caso: &str,
    x: &DesenhoFerragem,
    r: &RegraMinifix,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let (Some(lateral), Some(chega)) = (chs.first(), chs.get(1)) else {
        conf.problemas
            .push(format!("{nome_caso}: minifix sem as duas chapas"));
        return;
    };
    let da_lateral = medidos(lateral, x.ferragem);
    let da_chega = medidos(chega, x.ferragem);
    let pino = da_lateral
        .iter()
        .find(|m| larga(m.face) && (m.diametro - r.diametro_pino.mm()).abs() < TOL);
    let tambor = da_chega
        .iter()
        .find(|m| larga(m.face) && (m.diametro - r.diametro_tambor.mm()).abs() < TOL);
    let haste = da_chega
        .iter()
        .find(|m| !larga(m.face) && (m.diametro - r.diametro_haste.mm()).abs() < TOL);
    for (nome, achado) in [("pino", pino), ("tambor", tambor), ("haste", haste)] {
        let Some(m) = achado else {
            conf.problemas
                .push(format!("{nome_caso}: minifix sem o furo do {nome}"));
            continue;
        };
        // O cilindro sai da boca do furo, no sentido para dentro da peça.
        if !(tem_vertice(&x.triangulos, m.boca)
            && tem_anel(&x.triangulos, m.boca, m.para_dentro, m.diametro / 2.0))
        {
            conf.problemas.push(format!(
                "{nome_caso}: o {nome} do minifix não está no seu furo"
            ));
        }
    }
}

fn conferir_cavilha(
    nome_caso: &str,
    x: &DesenhoFerragem,
    r: &RegraCavilha,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let (Some(a), Some(b)) = (chs.first(), chs.get(1)) else {
        conf.problemas
            .push(format!("{nome_caso}: cavilha sem as duas chapas"));
        return;
    };
    let (Some(fa), Some(fb)) = (
        medidos(a, x.ferragem).first().copied(),
        medidos(b, x.ferragem).first().copied(),
    ) else {
        conf.problemas
            .push(format!("{nome_caso}: cavilha sem os dois furos"));
        return;
    };
    let eixo = fb.para_dentro;
    // Os furos estão na mesma junção (as bocas a ±1 mm do mesmo plano).
    if dot(sub(fa.boca, fb.boca), eixo).abs() > 1.0 {
        conf.problemas.push(format!(
            "{nome_caso}: os furos da cavilha não estão na mesma junção"
        ));
    }
    // O fundo de cada furo, cada um dentro da sua peça: a cavilha vai de um ao outro, com 0,5 mm
    // de folga em cada ponta, e no máximo o comprimento da regra.
    let fundo_a = soma(fa.boca, esc(fa.para_dentro, fa.profundidade));
    let fundo_b = soma(fb.boca, esc(fb.para_dentro, fb.profundidade));
    let entre = dot(sub(fundo_b, fundo_a), eixo);
    let esperado = r.comprimento.mm().min(entre - 1.0);
    let centro = esc(soma(fundo_a, fundo_b), 0.5);
    let ao_longo: Vec<f64> = x
        .triangulos
        .iter()
        .flatten()
        .map(|v| dot(sub(*v, centro), eixo))
        .collect();
    let (lo, hi) = ao_longo
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a0, a1), s| {
            (a0.min(*s), a1.max(*s))
        });
    if ((hi - lo) - esperado).abs() > TOL || ((hi + lo) / 2.0).abs() > TOL {
        conf.problemas.push(format!(
            "{nome_caso}: a cavilha não vai de fundo a fundo (ocupa {:.2} mm, centro a {:.2} do meio; esperado {esperado:.2} mm)",
            hi - lo,
            (hi + lo) / 2.0
        ));
    }
    // O raio é o do furo da borda.
    let raio = r.diametro.mm() / 2.0;
    if !tem_anel(
        &x.triangulos,
        esc(soma(centro, esc(eixo, lo)), 1.0),
        eixo,
        raio,
    ) {
        conf.problemas
            .push(format!("{nome_caso}: a cavilha tem o raio errado"));
    }
    // Nenhuma ponta passa do fundo do próprio furo (0,01 mm), e a cavilha não chega à face externa
    // da peça da face (a sobra é a espessura menos a entrada).
    let pontos: Vec<V> = x.triangulos.iter().flatten().copied().collect();
    let entra = |m: &Medido| {
        pontos
            .iter()
            .map(|v| dot(sub(*v, m.boca), m.para_dentro))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (dentro_a, dentro_b) = (entra(&fa), entra(&fb));
    if dentro_a > fa.profundidade + TOL || dentro_b > fb.profundidade + TOL {
        conf.problemas.push(format!(
            "{nome_caso}: a cavilha passa do fundo do furo ({dentro_a:.2} de {} na face; {dentro_b:.2} de {} na borda)",
            fa.profundidade, fb.profundidade
        ));
    }
    let sobra = dims(a)[2] - dentro_a;
    if sobra < 0.5 {
        conf.problemas.push(format!(
            "{nome_caso}: a cavilha chega à face externa de {:?} (sobra {sobra:.2} mm)",
            a.papel
        ));
    }
}

fn conferir_parafuso(
    nome_caso: &str,
    x: &DesenhoFerragem,
    r: &RegraParafusoMontagem,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let (Some(a), Some(b)) = (chs.first(), chs.get(1)) else {
        conf.problemas
            .push(format!("{nome_caso}: parafuso sem as duas chapas"));
        return;
    };
    let (Some(passante), Some(guia)) = (
        medidos(a, x.ferragem).first().copied(),
        medidos(b, x.ferragem).first().copied(),
    ) else {
        conf.problemas
            .push(format!("{nome_caso}: parafuso sem os dois furos"));
        return;
    };
    if (passante.diametro - r.diametro_passante.mm()).abs() > TOL
        || (guia.diametro - r.diametro_guia.mm()).abs() > TOL
    {
        conf.problemas.push(format!(
            "{nome_caso}: diâmetros do parafuso não batem com a regra"
        ));
    }
    // A boca de fora da lateral é o fundo do passante (ele atravessa a espessura); a cabeça sai
    // dali, no sentido de fora da lateral.
    let fora = passante.para_dentro;
    let boca_de_fora = soma(
        passante.boca,
        esc(passante.para_dentro, passante.profundidade),
    );
    if !(tem_vertice(&x.triangulos, boca_de_fora)
        && tem_anel(&x.triangulos, boca_de_fora, fora, 4.0))
    {
        conf.problemas.push(format!(
            "{nome_caso}: a cabeça do parafuso não está na boca de fora"
        ));
    }
    let fundo_do_guia = soma(guia.boca, esc(guia.para_dentro, guia.profundidade));
    if !tem_vertice(&x.triangulos, fundo_do_guia) {
        conf.problemas.push(format!(
            "{nome_caso}: a haste não chega ao fundo do furo guia"
        ));
    }
}

fn conferir_suporte(nome_caso: &str, x: &DesenhoFerragem, chs: &[&Chapa], conf: &mut Conferencia) {
    let Some(lateral) = chs.first() else {
        conf.problemas
            .push(format!("{nome_caso}: suporte sem a lateral"));
        return;
    };
    let furos = medidos(lateral, x.ferragem);
    if furos.is_empty() {
        conf.problemas
            .push(format!("{nome_caso}: suporte sem furos"));
    }
    for m in furos {
        // O pino: do fundo do furo para dentro da lateral, saindo 6 mm para fora da face.
        let fora = esc(m.para_dentro, -1.0);
        let fundo = soma(m.boca, esc(m.para_dentro, m.profundidade));
        if !tem_anel(&x.triangulos, fundo, fora, m.diametro / 2.0) {
            conf.problemas
                .push(format!("{nome_caso}: pino do suporte fora do furo"));
        }
        if !tem_vertice(&x.triangulos, soma(fundo, esc(fora, m.profundidade + 6.0))) {
            conf.problemas.push(format!(
                "{nome_caso}: pino do suporte não sai 6 mm da lateral"
            ));
        }
    }
    // O calço: a caixa de 10 × 8 × 2 mm, que são os últimos 12 triângulos do desenho.
    let Some(prateleira) = chs.get(1) else {
        conf.problemas
            .push(format!("{nome_caso}: suporte sem a prateleira"));
        return;
    };
    if x.triangulos.len() < 12 {
        conf.problemas
            .push(format!("{nome_caso}: suporte sem o calço"));
        return;
    }
    let calco: Vec<[V; 3]> = x.triangulos[x.triangulos.len() - 12..].to_vec();
    let vertices: Vec<V> = calco.iter().flatten().copied().collect();
    let pontos = pontos_das_arestas(&calco);
    // O topo do calço encosta na face de baixo da prateleira.
    let (pmin, _) = caixa(prateleira, &Transformacao::identidade());
    let topo = vertices
        .iter()
        .map(|v| v[2])
        .fold(f64::NEG_INFINITY, f64::max);
    if (topo - pmin[2]).abs() > 0.01 {
        conf.problemas.push(format!(
            "{nome_caso}: o calço não encosta sob a prateleira (topo {topo:.2}, prateleira {:.2})",
            pmin[2]
        ));
    }
    // Ele sai da lateral para o vão: do mesmo lado da lateral em que está a prateleira.
    let n = normal_z(lateral);
    let lado = dot(sub(centro(prateleira), centro(lateral)), n).signum();
    if dot(sub(media(&vertices), centro(lateral)), n).signum() != lado {
        conf.problemas.push(format!(
            "{nome_caso}: o calço está do lado de fora da lateral"
        ));
    }
    // E não entra na lateral nem na prateleira.
    let entra = pontos
        .iter()
        .map(|v| entra_em(lateral, *v).max(entra_em(prateleira, *v)))
        .fold(f64::NEG_INFINITY, f64::max);
    if entra > 0.5 {
        conf.problemas.push(format!(
            "{nome_caso}: o calço entra {entra:.1} mm na lateral ou na prateleira"
        ));
    }
}

fn conferir_pistao(
    nome_caso: &str,
    p: &Projeto,
    x: &DesenhoFerragem,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let (Some(lateral), Some(frente)) = (chs.first(), chs.get(1)) else {
        conf.problemas
            .push(format!("{nome_caso}: pistão sem as duas chapas"));
        return;
    };
    let (ml, mf) = (medidos(lateral, x.ferragem), medidos(frente, x.ferragem));
    let ([l1, l2], [f1, f2]) = (ml.as_slice(), mf.as_slice()) else {
        conf.problemas
            .push(format!("{nome_caso}: pistão sem os dois pares de furos"));
        return;
    };
    // As pontas do pistão ficam 8 mm para dentro de cada peça, a partir do centro do par de furos.
    let ponta_lateral = soma(esc(soma(l1.boca, l2.boca), 0.5), esc(l1.para_dentro, -8.0));
    let ponta_frente = soma(esc(soma(f1.boca, f2.boca), 0.5), esc(f1.para_dentro, -8.0));
    if !(tem_vertice(&x.triangulos, ponta_lateral) && tem_vertice(&x.triangulos, ponta_frente)) {
        conf.problemas
            .push(format!("{nome_caso}: o pistão não liga a lateral à frente"));
    }
    // Do lado certo, pela outra peça: o corpo fica do lado da lateral em relação à frente, e do
    // lado da frente em relação à lateral.
    let vs: Vec<V> = x.triangulos.iter().flatten().copied().collect();
    let m = media(&vs);
    let (nl, nf) = (normal_z(lateral), normal_z(frente));
    let ok_l = dot(sub(m, centro(lateral)), nl).signum()
        == dot(sub(centro(frente), centro(lateral)), nl).signum();
    let ok_f = dot(sub(m, centro(frente)), nf).signum()
        == dot(sub(centro(lateral), centro(frente)), nf).signum();
    if !(ok_l && ok_f) {
        conf.problemas.push(format!(
            "{nome_caso}: pistão do lado errado (lateral ok={ok_l}, frente ok={ok_f})"
        ));
    }
    let pontos = pontos_das_arestas(&x.triangulos);
    let (pior, qual) = pior_penetracao(p, chs, &pontos);
    if pior > 1.0 {
        conf.problemas.push(format!(
            "{nome_caso}: o pistão entra {pior:.1} mm em {qual}"
        ));
    }
}

fn conferir_trilho(
    nome_caso: &str,
    p: &Projeto,
    x: &DesenhoFerragem,
    r: &RegraTrilho,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let Some(a) = chs.first() else {
        conf.problemas
            .push(format!("{nome_caso}: trilho sem a peça que recebe"));
        return;
    };
    // O comprimento do perfil corre no X local da peça, a direção em que a regra põe os furos.
    let eixo = unitario_v(a.posicao.aplicar_vetor([1.0, 0.0, 0.0]));
    let (pontos, folga) = match r.fixacao {
        FixacaoTrilho::Parafusos {
            distancia_pontas, ..
        } => (
            medidos(a, x.ferragem)
                .iter()
                .map(|m| m.boca)
                .collect::<Vec<V>>(),
            distancia_pontas.mm(),
        ),
        FixacaoTrilho::Canal { .. } => (pontas_dos_rasgos(a, x.ferragem), 0.0),
    };
    if pontos.is_empty() {
        conf.problemas
            .push(format!("{nome_caso}: trilho sem furos nem rasgos"));
        return;
    }
    let proj = |q: V| dot(q, eixo);
    let lo = pontos
        .iter()
        .map(|q| proj(*q))
        .fold(f64::INFINITY, f64::min)
        - folga;
    let hi = pontos
        .iter()
        .map(|q| proj(*q))
        .fold(f64::NEG_INFINITY, f64::max)
        + folga;
    let (tmin, tmax) = x
        .triangulos
        .iter()
        .flatten()
        .map(|v| proj(*v))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a0, a1), s| {
            (a0.min(s), a1.max(s))
        });
    if (tmin - lo).abs() > 1.0 || (tmax - hi).abs() > 1.0 {
        conf.problemas.push(format!(
            "{nome_caso}: trilho fora do comprimento dos furos/rasgos ({tmin:.1}..{tmax:.1} contra {lo:.1}..{hi:.1})"
        ));
    }
    // Do lado da folha em relação ao tampo/base, pelo centro da outra peça. O perfil corre na
    // direção dos furos e dos rasgos, e a folha 0 cai dentro da largura do perfil.
    let verts: Vec<V> = x.triangulos.iter().flatten().copied().collect();
    let n = normal_z(a);
    let ex = eixo_x(a);
    if let Some(fo) = chs.get(1) {
        let m = media(&verts);
        if dot(sub(m, centro(a)), n).signum() != dot(sub(centro(fo), centro(a)), n).signum() {
            conf.problemas
                .push(format!("{nome_caso}: trilho do lado de fora do tampo/base"));
        }
        let mut direcoes: Vec<V> = pontas_dos_rasgos(a, x.ferragem)
            .chunks(2)
            .filter(|par| par.len() == 2)
            .map(|par| sub(par[1], par[0]))
            .collect();
        let bocas: Vec<V> = medidos(a, x.ferragem).iter().map(|m| m.boca).collect();
        if bocas.len() >= 2 {
            direcoes.push(sub(bocas[bocas.len() - 1], bocas[0]));
        }
        if let Some(sen) = direcoes
            .iter()
            .map(|d| norma(cruz(unit(*d), ex)))
            .find(|sen| *sen > 1e-6)
        {
            conf.problemas.push(format!(
                "{nome_caso}: o eixo do trilho não é o dos furos e dos rasgos (seno {sen:.3})"
            ));
        }
        let ey = unit(cruz(n, ex));
        let (lo_y, hi_y) = verts
            .iter()
            .map(|v| dot(*v, ey))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a0, a1), s| {
                (a0.min(s), a1.max(s))
            });
        let folha0 = dot(centro(fo), ey);
        if folha0 < lo_y - 0.5 || folha0 > hi_y + 0.5 {
            conf.problemas.push(format!(
                "{nome_caso}: a folha 0 ({folha0:.1}) fica fora da largura do perfil ({lo_y:.1}..{hi_y:.1})"
            ));
        }
    }
    // E o perfil não atravessa chapa do móvel que não é da ferragem (pelas arestas).
    let pontos_das_bordas = pontos_das_arestas(&x.triangulos);
    let (pior, qual) = pior_penetracao(p, chs, &pontos_das_bordas);
    if pior > 1.0 {
        conf.problemas.push(format!(
            "{nome_caso}: o trilho entra {pior:.1} mm em {qual}"
        ));
    }
}

/// O cesto de canto, conferido pela verdade das chapas: (1) cabe na caixa do **trecho** (não na do
/// móvel inteiro, que foi o B1 da revisão); (2) não atravessa chapa do móvel que não é da ferragem,
/// pelas arestas; (3) a coluna cai sobre os furos: no centro (X, Y) dos furos da base e do tampo,
/// ou 12 mm para dentro do vão, na linha dos furos da lateral da abertura (o I2 da revisão).
fn conferir_canto(
    nome_caso: &str,
    p: &Projeto,
    x: &DesenhoFerragem,
    r: &RegraFerragemDeCanto,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let Some(primeira) = chs.first() else {
        conf.problemas.push(format!("{nome_caso}: canto sem chapa"));
        return;
    };
    let pontos = pontos_das_arestas(&x.triangulos);
    let sai = saida_do_trecho(p, primeira, &pontos);
    if sai > 0.5 {
        conf.problemas.push(format!(
            "{nome_caso}: o cesto do canto sai {sai:.1} mm da caixa do trecho"
        ));
    }
    let (pior, qual) = pior_penetracao(p, chs, &pontos);
    if pior > 1.0 {
        conf.problemas.push(format!(
            "{nome_caso}: o cesto do canto entra {pior:.1} mm em {qual}"
        ));
    }
    let Some(coluna) = x.triangulos.get(..TRIANGULOS_DA_COLUNA) else {
        conf.problemas
            .push(format!("{nome_caso}: o cesto do canto não tem a coluna"));
        return;
    };
    let eixo = media(&coluna.iter().flatten().copied().collect::<Vec<V>>());
    let bocas: Vec<V> = chs
        .iter()
        .flat_map(|c| medidos(c, x.ferragem))
        .map(|m| m.boca)
        .collect();
    if !bocas.is_empty() {
        let cf = media(&bocas);
        let dxy = ((eixo[0] - cf[0]).powi(2) + (eixo[1] - cf[1]).powi(2)).sqrt();
        let esperado = if matches!(r.fixacao, FixacaoDeCanto::LateralDaAbertura) {
            12.0
        } else {
            0.0
        };
        if (dxy - esperado).abs() > 1.0 {
            conf.problemas.push(format!(
                "{nome_caso}: a coluna do cesto fica a {dxy:.1} mm (em planta) dos furos, e o esperado é {esperado:.0} mm"
            ));
        }
    }
}

/// A dobradiça de ligação da porta de canto: o braço não sai pela frente das duas folhas (0,05 mm
/// de tolerância). O braço atravessar a madeira das folhas não é conferido aqui: é a limitação M1
/// da revisão, registrada em `chapas::forma3d::ligacao`.
fn conferir_ligacao(nome_caso: &str, x: &DesenhoFerragem, chs: &[&Chapa], conf: &mut Conferencia) {
    let (Some(folha_p), Some(folha_s)) = (chs.first(), chs.get(1)) else {
        conf.problemas
            .push(format!("{nome_caso}: ligação sem as duas folhas"));
        return;
    };
    let (Some(calco), Some(caneco)) = (
        medidos(folha_p, x.ferragem).first().copied(),
        medidos(folha_s, x.ferragem).first().copied(),
    ) else {
        conf.problemas.push(format!(
            "{nome_caso}: ligação sem os furos do calço e do caneco"
        ));
        return;
    };
    let (ep, es) = (dims(folha_p)[2], dims(folha_s)[2]);
    let pior = x
        .triangulos
        .iter()
        .flatten()
        .map(|v| {
            let dp = dot(sub(*v, calco.boca), esc(calco.para_dentro, -1.0));
            let ds = dot(sub(*v, caneco.boca), esc(caneco.para_dentro, -1.0));
            (-ep - dp).min(-es - ds)
        })
        .fold(f64::NEG_INFINITY, f64::max);
    if pior > 0.05 {
        conf.problemas.push(format!(
            "{nome_caso}: o braço da ligação sai {pior:.2} mm pelo lado de fora da porta de canto"
        ));
    }
}

fn unitario_v(a: V) -> V {
    esc(a, 1.0 / norma(a))
}

// ---------------------------------------------------------------- detalhe, cena e tempo

/// Quantas ferragens a cozinha de teste tem, no mínimo (todos os pontos de partida juntos).
const FERRAGENS_NA_COZINHA_MINIMO: usize = 100;

/// Tempo máximo de `desenhar_ferragens` na cozinha maior, em milissegundos: release e debug.
const LIMITE_MS_RELEASE: u128 = 50;
const LIMITE_MS_DEBUG: u128 = 500;

#[test]
fn desenho_da_cozinha_maior_cabe_no_tempo_e_o_numero_sai() {
    // Todos os pontos de partida num projeto só: a cozinha maior dos testes.
    let mut s = Sessao::nova();
    for partida in PontoDePartida::TODOS {
        let _ = s.inserir_movel_com_medidas(&pedido(partida), &catalogo(), [None; 2]);
    }
    let p = s.projeto().clone();
    let inicio = Instant::now();
    let d = desenhar_ferragens(&p, Detalhe::Completo);
    let tempo_ms = inicio.elapsed().as_millis();
    let release = !cfg!(debug_assertions);
    let limite = if release {
        LIMITE_MS_RELEASE
    } else {
        LIMITE_MS_DEBUG
    };
    println!(
        "desenhar_ferragens na cozinha de teste: {} ferragens, {} objetos, {} ms ({}, limite {limite} ms)",
        d.individuais.len(),
        d.desenhos.len(),
        tempo_ms,
        if release { "release" } else { "debug" },
    );
    assert!(
        d.individuais.len() >= FERRAGENS_NA_COZINHA_MINIMO,
        "a cozinha tem {} ferragens",
        d.individuais.len()
    );
    assert!(
        tempo_ms < limite,
        "desenhar_ferragens levou {tempo_ms} ms (limite {limite} ms)"
    );
}

#[test]
fn maquete_tira_as_internas_e_a_troca_de_modo_so_refaz_a_cena_no_detalhe() {
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao), &catalogo(), [None; 2])
        .expect("o balcão insere");
    let p = s.projeto().clone();
    let completo = desenhar_ferragens(&p, Detalhe::Completo);
    let simples = desenhar_ferragens(&p, Detalhe::Simplificado);
    let triangulos =
        |d: &DesenhosDasFerragens| -> usize { d.desenhos.iter().map(|x| x.triangulos.len()).sum() };
    assert!(
        completo
            .desenhos
            .iter()
            .any(|x| x.nome == NOME_DAS_FERRAGENS_INTERNAS),
        "o detalhe completo tem as ferragens internas"
    );
    assert!(
        !simples
            .desenhos
            .iter()
            .any(|x| x.nome == NOME_DAS_FERRAGENS_INTERNAS),
        "a maquete não tem as ferragens internas"
    );
    assert!(
        triangulos(&simples) < triangulos(&completo),
        "a maquete tem {} triângulos, o completo {}",
        triangulos(&simples),
        triangulos(&completo)
    );

    // A cena: sombreado e raio X usam a mesma cena; entrar e sair da maquete refaz a cena.
    let tem_internas = |c: &CenaVista| {
        c.objetos
            .iter()
            .any(|o| o.nome.contains(NOME_DAS_FERRAGENS_INTERNAS))
    };
    let sombreado = s.cena_da_obra();
    assert!(tem_internas(&sombreado));
    s.definir_modo_vista(ModoVista::Sombreado);
    assert!(
        Arc::ptr_eq(&sombreado, &s.cena_da_obra()),
        "sombreado: a cena não se refaz"
    );
    s.definir_modo_vista(ModoVista::RaioX);
    assert!(
        Arc::ptr_eq(&sombreado, &s.cena_da_obra()),
        "raio X: a cena não se refaz"
    );
    s.definir_modo_vista(ModoVista::Maquete {
        variante: VarianteMaquete::default(),
    });
    let maquete = s.cena_da_obra();
    assert!(!Arc::ptr_eq(&sombreado, &maquete), "a maquete refaz a cena");
    assert!(
        !tem_internas(&maquete),
        "na maquete não há ferragens internas"
    );
    s.definir_modo_vista(ModoVista::RaioX);
    assert!(
        tem_internas(&s.cena_da_obra()),
        "sair da maquete devolve as internas"
    );
}
