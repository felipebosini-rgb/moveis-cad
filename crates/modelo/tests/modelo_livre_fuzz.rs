//! Fuzz da diferença do modelo livre contra o oráculo (projeto inteiro), como teste curto (etapa 1B,
//! correção M5): cada sequência de passos é aplicada, desfeita, refeita, serializada em JSON, fundida em
//! janelas e montada à mão, e comparada com o estado de cada passo. Antes das correções G1 e M4 havia
//! falhas aqui (o `null` que virava "não existe" e a composição recusada); agora todas as contagens dão zero.
//!
//! As sementes são poucas para caber em alguns segundos no modo de depuração. O fuzz completo (800
//! sementes por modo) é a sonda da revisão, em `sondas-1B/sonda_fuzz.rs`.
use modelo::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

struct R(u64);
impl R {
    fn n(&mut self, m: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % m as u64) as usize
    }
}
fn valor(r: &mut R, nulos: bool) -> Value {
    match r.n(if nulos { 7 } else { 6 }) {
        0 => json!(r.n(5)),
        1 => json!([r.n(3) as f64 * 0.1, 1e-300]),
        2 => json!({"p": [r.n(4) as f64 + 0.1], "g": null}),
        3 => json!(format!("a\"\\é\u{1F600}{}", r.n(3))),
        4 => json!(r.n(2) == 0),
        5 => json!([]),
        _ => Value::Null,
    }
}
fn secao(r: &mut R, nulos: bool) -> Secao {
    if r.n(3) == 0 {
        let mut v = valor(r, nulos);
        if v.is_object() {
            v = json!(1);
        }
        Secao::Valor(ValorLivre::novo(v))
    } else {
        let mut t = BTreeMap::new();
        for _ in 0..r.n(5) {
            t.insert(chave(r), ValorLivre::novo(valor(r, nulos)));
        }
        Secao::Tabela(Arc::new(t))
    }
}
fn chave(r: &mut R) -> String {
    ["1", "2", "10", "", "a\"b", "é/~", "formato"][r.n(7)].to_string()
}
fn nome(r: &mut R) -> String {
    ["vertices", "edges", "active_group", "x y\"", "tag"][r.n(5)].to_string()
}
fn mexer(o: &mut ObjetoLivre, r: &mut R, nulos: bool) {
    match r.n(12) {
        0 => o.nome = format!("n{}", r.n(3)),
        1 => o.posicao.translacao[0] = r.n(3) as f64,
        2 | 3 => {
            let n = nome(r);
            let s = secao(r, nulos);
            o.geometria.secoes.insert(n, s);
        }
        4 => {
            let n = nome(r);
            o.geometria.secoes.remove(&n);
        }
        _ => {
            let n = nome(r);
            let c = chave(r);
            let v = valor(r, nulos);
            let tira = r.n(3) == 0;
            if let Some(Secao::Tabela(t)) = o.geometria.secoes.get_mut(&n) {
                let t = Arc::make_mut(t);
                if tira {
                    t.remove(&c);
                } else {
                    t.insert(c, ValorLivre::novo(v));
                }
            }
        }
    }
}
fn base(r: &mut R, nulos: bool) -> (Projeto, Id<Ambiente>, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("x");
    let (a, _) = p
        .transacao("a", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "S".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let id = Id::novo();
    let mut g = GeometriaLivre::vazia();
    for _ in 0..3 {
        let n = nome(r);
        let s = secao(r, nulos);
        g.secoes.insert(n, s);
    }
    p.transacao("i", |tx| {
        tx.inserir_com_id(
            id,
            ObjetoLivre {
                ambiente: a,
                nome: "m".into(),
                posicao: Transformacao::identidade(),
                geometria: g,
                etiquetas: vec![],
            },
        )
    })
    .unwrap();
    (p, a, id)
}
fn passo(
    p: &mut Projeto,
    a: Id<Ambiente>,
    id: Id<ObjetoLivre>,
    r: &mut R,
    nulos: bool,
    viver: bool,
) -> Registro {
    let existe = p.vista().obter(id).is_some();
    let k = 1 + r.n(4);
    let modo = r.n(10);
    let (_, reg) = p
        .transacao("p", |tx| {
            if !existe {
                let mut o = ObjetoLivre {
                    ambiente: a,
                    nome: "novo".into(),
                    posicao: Transformacao::identidade(),
                    geometria: GeometriaLivre::vazia(),
                    etiquetas: vec![],
                };
                for _ in 0..3 {
                    mexer(&mut o, r, nulos);
                }
                tx.inserir_com_id(id, o)?;
            } else if modo == 0 && !viver {
                tx.remover(id)?;
                return Ok(());
            } else if modo == 1 {
                let o = tx.remover(id)?;
                tx.inserir_com_id(id, o)?;
            }
            for _ in 0..k {
                tx.alterar(id, |o| mexer(o, r, nulos))?;
            }
            Ok(())
        })
        .unwrap();
    reg
}
fn txt(p: &Projeto) -> String {
    serde_json::to_string(p).unwrap()
}

fn rodar(nulos: bool, semente: u64) -> (usize, usize, usize, usize, Vec<String>) {
    let mut r = R(semente.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let (mut p, a, id) = base(&mut r, nulos);
    let (mut fund_ok, mut fund_err, mut json_err, mut mao_err) = (0, 0, 0, 0);
    let mut exemplos = vec![];
    let mut estados = vec![p.clone()];
    let mut regs = vec![];
    for _ in 0..12 {
        let viver = r.n(4) != 0;
        let antes = p.clone();
        let reg = passo(&mut p, a, id, &mut r, nulos, viver);
        // direto e inverso
        let mut q = antes.clone();
        let ap = q.aplicar(&reg).unwrap();
        assert_eq!(txt(&q), txt(&p));
        assert_eq!(ap, reg, "o aplicado é o registro");
        q.aplicar(&reg.inverso()).unwrap();
        assert_eq!(txt(&q), txt(&antes));
        assert_eq!(reg.inverso().inverso(), reg);
        assert_eq!(reg.e_vazio(), antes == p);
        // aplicar fora de estado: recusa e não mexe
        if !reg.e_vazio() {
            let mut q = p.clone();
            if q.aplicar(&reg).is_err() {
                assert_eq!(txt(&q), txt(&p));
            }
        }
        // JSON do diário
        let lido: Registro = serde_json::from_str(&serde_json::to_string(&reg).unwrap()).unwrap();
        let mut q = antes.clone();
        if q.aplicar(&lido).is_err() || q != p {
            json_err += 1;
            if exemplos.len() < 2 {
                exemplos.push(format!("JSON: {}", serde_json::to_string(&reg).unwrap()));
            }
        }
        regs.push(reg);
        estados.push(p.clone());
    }
    // fundir em janelas (só modo "um por um", como o grupo)
    for i in 0..regs.len() {
        let mut g = Registro::vazio("g");
        for j in i..regs.len() {
            let antes_g = g.clone();
            match g.fundir(regs[j].clone()) {
                Ok(()) => {
                    fund_ok += 1;
                    let mut q = estados[i].clone();
                    q.aplicar(&g)
                        .unwrap_or_else(|e| panic!("fundido não aplica {e}"));
                    assert_eq!(txt(&q), txt(&estados[j + 1]));
                    q.aplicar(&g.inverso()).unwrap();
                    assert_eq!(txt(&q), txt(&estados[i]));
                    assert_eq!(g.e_vazio(), estados[i] == estados[j + 1], "nula");
                }
                Err(e) => {
                    fund_err += 1;
                    assert_eq!(g, antes_g);
                    if exemplos.len() < 2 {
                        exemplos.push(format!(
                            "{e}\n  A={}\n  B={}",
                            serde_json::to_string(&g).unwrap(),
                            serde_json::to_string(&regs[j]).unwrap()
                        ));
                    }
                    break;
                }
            }
        }
        // montado à mão: dois passos num registro só
        if i + 1 < regs.len() {
            let mut m = regs[i].clone();
            m.alteracoes.extend(regs[i + 1].alteracoes.clone());
            let mut q = estados[i].clone();
            match q.aplicar(&m) {
                Ok(dev) => {
                    assert_eq!(txt(&q), txt(&estados[i + 2]));
                    let mut z = q.clone();
                    z.aplicar(&dev.inverso()).unwrap();
                    assert_eq!(txt(&z), txt(&estados[i]));
                }
                Err(_) => {
                    mao_err += 1;
                    assert_eq!(txt(&q), txt(&estados[i]));
                }
            }
        }
    }
    // histórico: grupos, desfazer e refazer ao acaso
    let mut h = Historico::novo(1000);
    let (mut p, a, id) = base(&mut r, nulos);
    let mut pilha = vec![txt(&p)];
    let mut topo = 0;
    for _ in 0..25 {
        match r.n(5) {
            0 if topo > 0 => {
                h.desfazer(&mut p).unwrap().unwrap();
                topo -= 1;
                assert_eq!(txt(&p), pilha[topo]);
            }
            1 if topo + 1 < pilha.len() => {
                h.refazer(&mut p).unwrap().unwrap();
                topo += 1;
                assert_eq!(txt(&p), pilha[topo]);
            }
            2 => {
                h.iniciar_grupo("g");
                let ini = txt(&p);
                let mut falhou = false;
                for _ in 0..3 {
                    let reg = passo(&mut p, a, id, &mut r, nulos, true);
                    if !reg.e_vazio() {
                        pilha.truncate(topo + 1);
                    }
                    if h.registrar_no_grupo(reg.clone()).is_err() {
                        falhou = true;
                        h.encerrar_grupo(); /* como a sessão */
                        let mut volta = p.clone();
                        volta.aplicar(&reg.inverso()).unwrap();
                        if txt(&volta) != ini {
                            pilha.truncate(topo + 1);
                            pilha.push(txt(&volta));
                            topo += 1;
                        }
                        h.registrar(reg);
                        break;
                    }
                }
                h.encerrar_grupo();
                let fim = txt(&p);
                let ult = if falhou { pilha[topo].clone() } else { ini };
                if fim != ult {
                    pilha.truncate(topo + 1);
                    pilha.push(fim);
                    topo += 1;
                }
            }
            _ => {
                let ini = txt(&p);
                let reg = passo(&mut p, a, id, &mut r, nulos, false);
                h.registrar(reg);
                if txt(&p) != ini {
                    pilha.truncate(topo + 1);
                    pilha.push(txt(&p));
                    topo += 1;
                }
            }
        }
    }
    while topo > 0 {
        h.desfazer(&mut p).unwrap().unwrap();
        topo -= 1;
        assert_eq!(txt(&p), pilha[topo]);
    }
    (fund_ok, fund_err, json_err, mao_err, exemplos)
}
/// Sementes por modo (com e sem `null`).
const SEMENTES: u64 = 40;

#[test]
fn fuzz_contra_oraculo_sem_falhas() {
    for nulos in [false, true] {
        let (mut fund_ok, mut fund_err, mut json_err, mut mao_err) = (0, 0, 0, 0);
        for s in 1..=SEMENTES {
            let x = rodar(nulos, s);
            fund_ok += x.0;
            fund_err += x.1;
            json_err += x.2;
            mao_err += x.3;
        }
        assert!(fund_ok > 0, "o fuzz precisa fundir passos (nulos={nulos})");
        assert_eq!(
            fund_err, 0,
            "fundir recusou passos que se seguem (nulos={nulos})"
        );
        assert_eq!(
            json_err, 0,
            "passo do diário que não reaplica depois do JSON (nulos={nulos})"
        );
        assert_eq!(
            mao_err, 0,
            "registro montado à mão recusado (nulos={nulos})"
        );
    }
}

fn proj(g: Value) -> (Projeto, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("x");
    let (a, _) = p
        .transacao("a", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "S".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let (id, _) = p
        .transacao("i", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente: a,
                nome: "m".into(),
                posicao: Transformacao::identidade(),
                geometria: serde_json::from_value(g).unwrap(),
                etiquetas: vec![],
            }))
        })
        .unwrap();
    (p, id)
}
fn por(p: &mut Projeto, id: Id<ObjetoLivre>, g: Value) -> Registro {
    p.transacao("t", |tx| {
        tx.alterar(id, |o| o.geometria = serde_json::from_value(g).unwrap())
    })
    .unwrap()
    .1
}

/// Seção que nasce, é editada e some (ou volta): cada passo entra no grupo sem recusa.
#[test]
fn grupo_nasce_edita_some() {
    let vazio = json!({"formato":1});
    let um = json!({"formato":1,"classes":{"1":"a"}});
    let dois = json!({"formato":1,"classes":{"1":"a","2":"b"}});
    for seq in [
        vec![&vazio, &um, &dois],
        vec![&um, &dois, &vazio],
        vec![&um, &dois, &vazio, &um],
        vec![&vazio, &um, &dois, &vazio],
    ] {
        let (mut p, id) = proj(seq[0].clone());
        let inicial = p.clone();
        let mut h = Historico::novo(10);
        h.iniciar_grupo("arrasto");
        for g in &seq[1..] {
            let r = por(&mut p, id, (*g).clone());
            h.registrar_no_grupo(r).expect("o grupo aceita o passo");
        }
        h.encerrar_grupo();
        while h.desfazer(&mut p).unwrap().is_some() {}
        assert_eq!(p, inicial);
    }
}

/// Um `null` no JSON (o `active_group` fora de grupo) sobrevive ao diário e se reaplica.
#[test]
fn nulo_no_json() {
    let (mut p, id) = proj(json!({"formato":1,"active_group":null,"vertices":{}}));
    let antes = p.clone();
    let r = por(
        &mut p,
        id,
        json!({"formato":1,"active_group":5,"vertices":{"1":1}}),
    );
    let t = serde_json::to_string(&r).unwrap();
    let l: Registro = serde_json::from_str(&t).unwrap();
    assert_eq!(l, r);
    let mut q = antes.clone();
    q.aplicar(&l).expect("o passo se reaplica depois do JSON");
    assert_eq!(q, p);
}

/// Formas que não se gravam e relêem iguais são recusadas: seção `formato` e valor simples que é objeto.
#[test]
fn formas_montadas_sao_recusadas() {
    let (mut p, id) = proj(json!({"formato":1}));
    let r = p.transacao("t", |tx| {
        tx.alterar(id, |o| {
            o.geometria
                .secoes
                .insert("formato".into(), Secao::Valor(ValorLivre::novo(json!(7))));
        })
    });
    assert!(r.is_err(), "seção formato recusada");
    let (mut p, id) = proj(json!({"formato":1}));
    let r = p.transacao("t", |tx| {
        tx.alterar(id, |o| {
            o.geometria
                .secoes
                .insert("x".into(), Secao::Valor(ValorLivre::novo(json!({"a":1}))));
        })
    });
    assert!(r.is_err(), "valor simples que é objeto recusado");
}

/// `-0.0` e `0.0` são textos diferentes no JSON canônico (decisão do PR 1B, M2): a troca só do sinal do
/// zero gera um passo. Inofensivo na geometria, e o núcleo grava os dois de forma distinta.
#[test]
fn menos_zero_e_diferente_de_zero() {
    let (mut p, id) = proj(json!({"formato":1,"v":{"1":[0.0]}}));
    let r = por(&mut p, id, json!({"formato":1,"v":{"1":[-0.0]}}));
    assert!(!r.e_vazio());
    assert!(txt(&p).contains("-0.0"));
}
