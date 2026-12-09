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
            RegraFuracao::Pistao(_) => conferir_pistao(nome_caso, x, &chs, conf),
            RegraFuracao::Trilho(r) => conferir_trilho(nome_caso, x, r, &chs, conf),
            RegraFuracao::FerragemDeCanto(_) => conferir_canto(nome_caso, p, x, f, &chs, conf),
            // A ligação só tem o desenho conferido pelo teste de cima (sem reserva, sem aviso).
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
    let meio = esc(soma(fa.boca, fb.boca), 0.5);
    let comprimento = r.comprimento.mm();
    // Metade do comprimento em cada lado do plano da junção, ±1 mm: as duas bocas estão no plano.
    if dot(sub(fa.boca, fb.boca), eixo).abs() > 1.0 {
        conf.problemas.push(format!(
            "{nome_caso}: os furos da cavilha não estão na mesma junção"
        ));
    }
    let ponta_a = sub(meio, esc(eixo, comprimento / 2.0));
    let ponta_b = soma(meio, esc(eixo, comprimento / 2.0));
    if !(tem_vertice(&x.triangulos, ponta_a) && tem_vertice(&x.triangulos, ponta_b)) {
        conf.problemas.push(format!(
            "{nome_caso}: a cavilha não atravessa a junção (metade em cada peça)"
        ));
    }
    if !tem_anel(&x.triangulos, ponta_a, eixo, r.diametro.mm() / 2.0) {
        conf.problemas
            .push(format!("{nome_caso}: a cavilha tem o raio errado"));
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
}

fn conferir_pistao(nome_caso: &str, x: &DesenhoFerragem, chs: &[&Chapa], conf: &mut Conferencia) {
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
}

fn conferir_trilho(
    nome_caso: &str,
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
    // Dentro do vão: a união das chapas da ferragem, com a folga de 5 mm.
    let t = Transformacao::identidade();
    let caixas: Vec<(V, V)> = chs.iter().map(|c| caixa(c, &t)).collect();
    let (min_v, max_v) = caixas.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(lo, hi), (mn, mx)| {
            (
                [lo[0].min(mn[0]), lo[1].min(mn[1]), lo[2].min(mn[2])],
                [hi[0].max(mx[0]), hi[1].max(mx[1]), hi[2].max(mx[2])],
            )
        },
    );
    let fora = x
        .triangulos
        .iter()
        .flatten()
        .any(|v| (0..3).any(|k| v[k] < min_v[k] - 5.0 - TOL || v[k] > max_v[k] + 5.0 + TOL));
    if fora {
        conf.problemas
            .push(format!("{nome_caso}: trilho sai da caixa do vão"));
    }
}

/// O cesto fica dentro do vão: a união das duas chapas (base e tampo), ou a caixa do móvel quando
/// a ferragem tem uma chapa só (a lateral da abertura), com a folga de 5 mm.
fn conferir_canto(
    nome_caso: &str,
    p: &Projeto,
    x: &DesenhoFerragem,
    f: &FerragemAplicada,
    chs: &[&Chapa],
    conf: &mut Conferencia,
) {
    let t = Transformacao::identidade();
    let caixas: Vec<(V, V)> = if chs.len() >= 2 {
        chs.iter().map(|c| caixa(c, &t)).collect()
    } else {
        p.chapas_do_movel(f.movel)
            .map(|(_, c)| caixa(c, &t))
            .collect()
    };
    let Some((min_v, max_v)) = caixas.iter().copied().reduce(|(a, b), (c, d)| {
        (
            [a[0].min(c[0]), a[1].min(c[1]), a[2].min(c[2])],
            [b[0].max(d[0]), b[1].max(d[1]), b[2].max(d[2])],
        )
    }) else {
        conf.problemas
            .push(format!("{nome_caso}: canto sem caixa de vão"));
        return;
    };
    let fora = x
        .triangulos
        .iter()
        .flatten()
        .any(|v| (0..3).any(|k| v[k] < min_v[k] - 5.0 - TOL || v[k] > max_v[k] + 5.0 + TOL));
    if fora {
        conf.problemas
            .push(format!("{nome_caso}: cesto do canto sai do vão"));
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
