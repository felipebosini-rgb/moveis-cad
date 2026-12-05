//! Sondas da revisão Opus do PR 27 (número fixo da peça / código fixo do ambiente), mantidas
//! como testes: diário antigo de dois passos, desfazer com chapa trocada de móvel, sequências
//! aleatórias com desfazer/refazer, número nunca reaproveitado, migração de arquivo antigo.
//!
//! Não há teste de que a letra do ambiente antigo se preserve quando a `ordem` tem buracos: a
//! migração dá o código pela posição na `ordem`, e nenhuma versão com letras já foi impressa.

mod comum;

use std::collections::{BTreeMap, BTreeSet};

use comum::*;
use modelo::*;

// ------------------------------------------------------------------------------ apoio

fn ler(nome: &str) -> String {
    let caminho = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome);
    std::fs::read_to_string(caminho).expect("arquivo de exemplo")
}

fn movel_novo(nome: &str) -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente: id(COZINHA),
        nome: nome.into(),
        posicao: Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
    }
}

fn chapa_nova(movel: Id<Movel>, nome: &str) -> Chapa {
    Chapa {
        numero: 0,
        movel,
        nome: Some(nome.into()),
        usinagens: vec![],
        ..comum::completo::chapa_livre()
    }
}

fn ambiente_novo(nome: &str) -> Ambiente {
    Ambiente {
        codigo: 0,
        nome: nome.into(),
        ordem: 5,
        ..ambiente()
    }
}

/// Tira do JSON (projeto ou registro) os campos novos da numeração fixa: o que a versão
/// anterior do programa gravava.
fn tirar_numeracao(v: &mut serde_json::Value, tabela: Option<&str>) {
    use serde_json::Value;
    match v {
        Value::Object(o) => {
            // Registro: { "tabela": "...", "antes": {...}, "depois": {...} }
            if let Some(Value::String(t)) = o.get("tabela").cloned() {
                for lado in ["antes", "depois"] {
                    if let Some(x) = o.get_mut(lado) {
                        tirar_campos(x, &t);
                    }
                }
                return;
            }
            if tabela.is_none() {
                // Projeto inteiro.
                if let Some(meta) = o.get_mut("meta") {
                    tirar_campos(meta, "meta");
                }
                for t in ["ambientes", "moveis", "chapas"] {
                    if let Some(Value::Object(tab)) = o.get_mut(t) {
                        for (_, obj) in tab.iter_mut() {
                            tirar_campos(obj, t);
                        }
                    }
                }
                if let Some(Value::Array(alts)) = o.get_mut("alteracoes") {
                    for a in alts {
                        tirar_numeracao(a, Some("registro"));
                    }
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                tirar_numeracao(x, tabela);
            }
        }
        _ => {}
    }
}

fn tirar_campos(v: &mut serde_json::Value, tabela: &str) {
    let Some(o) = v.as_object_mut() else { return };
    match tabela {
        "meta" => {
            o.remove("proximo_codigo_ambiente");
        }
        "ambientes" => {
            o.remove("codigo");
        }
        "moveis" => {
            o.remove("proximo_numero_peca");
        }
        "chapas" => {
            o.remove("numero");
        }
        _ => {}
    }
}

fn como_antigo_projeto(p: &Projeto) -> Projeto {
    let mut v = serde_json::to_value(p).unwrap();
    tirar_numeracao(&mut v, None);
    serde_json::from_value(v).expect("projeto antigo abre")
}

fn como_antigo_registro(r: &Registro) -> Registro {
    let mut v = serde_json::to_value(r).unwrap();
    tirar_numeracao(&mut v, None);
    serde_json::from_value(v).expect("registro antigo abre")
}

/// Invariantes da numeração no projeto inteiro.
fn conferir_invariantes(p: &Projeto) -> Result<(), String> {
    p.validar().map_err(|e| format!("validação: {e}"))?;
    let mut por_movel: BTreeMap<Id<Movel>, BTreeSet<u32>> = BTreeMap::new();
    for (id, c) in p.chapas().iter() {
        if c.numero == 0 {
            return Err(format!("chapa {id} sem número"));
        }
        let m = p.obter(c.movel).unwrap();
        if c.numero >= m.proximo_numero_peca {
            return Err(format!("chapa {id}: número {} >= contador", c.numero));
        }
        if !por_movel.entry(c.movel).or_default().insert(c.numero) {
            return Err(format!("chapa {id}: número {} repetido", c.numero));
        }
    }
    let mut codigos = BTreeSet::new();
    for (id, a) in p.ambientes().iter() {
        if a.codigo == 0 || a.codigo >= p.meta().proximo_codigo_ambiente {
            return Err(format!("ambiente {id}: código {} inválido", a.codigo));
        }
        if !codigos.insert(a.codigo) {
            return Err(format!("ambiente {id}: código repetido"));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------ sondas

/// S1 (diário de recuperação gravado pela versão anterior). Arquivo antigo + dois passos
/// antigos que tocam o mesmo objeto. A recuperação (`arquivo::RecuperacaoPendente::aplicar`)
/// usa `Projeto::aplicar` passo a passo. Aqui: o registro antigo do golden e depois o
/// inverso dele (dois passos que tocam a cozinha, a chapa NICHO, a meta...).
#[test]
fn s1_diario_antigo_com_dois_passos_no_mesmo_objeto_aplica() {
    let mut p: Projeto =
        serde_json::from_str(&ler("projeto-v3-antes-da-numeracao-fixa.json")).unwrap();
    let r: Registro =
        serde_json::from_str(&ler("registro-v3-antes-da-numeracao-fixa.json")).unwrap();
    let original = p.clone();
    p.aplicar(&r).expect("passo 1 do diário antigo aplica");
    // O passo 1 deu número a quem ele tocou (fora do que o registro diz).
    let nicho = p.obter(id::<Chapa>(NICHO)).unwrap().numero;
    let cozinha = p.obter(id::<Ambiente>(COZINHA)).unwrap().codigo;
    eprintln!("depois do passo 1: NICHO numero={nicho}, COZINHA codigo={cozinha}");
    // Passo 2 (gravado pela versão antiga: o "antes" é o "depois" do passo 1, sem número).
    let r2 = r.inverso();
    p.aplicar(&r2).expect("passo 2 do diário antigo aplica");
    assert_eq!(como_antigo_projeto(&p), original);
}

/// S1b. O mesmo, com dois passos "reais" gravados pela versão anterior: renomear a mesma chapa
/// duas vezes.
#[test]
fn s1b_diario_antigo_renomear_a_mesma_chapa_duas_vezes() {
    let mut novo = comum::completo::exemplo_completo();
    let base = como_antigo_projeto(&novo);
    let ((), r1) = novo
        .transacao("nome 1", |tx| {
            tx.alterar(id::<Chapa>(NICHO), |c| c.nome = Some("um".into()))
        })
        .unwrap();
    let ((), r2) = novo
        .transacao("nome 2", |tx| {
            tx.alterar(id::<Chapa>(NICHO), |c| c.nome = Some("dois".into()))
        })
        .unwrap();
    let (r1, r2) = (como_antigo_registro(&r1), como_antigo_registro(&r2));
    let mut p = base.clone();
    p.aplicar(&r1).expect("passo 1");
    p.aplicar(&r2).expect("passo 2");
    assert_eq!(
        p.obter(id::<Chapa>(NICHO)).unwrap().nome.as_deref(),
        Some("dois")
    );
}

/// S2. Desfazer a mudança de móvel de uma chapa precisa devolver o número que ela tinha no
/// móvel de antes, sem mexer no contador; refazer precisa aplicar.
#[test]
fn s2_desfazer_chapa_que_mudou_de_movel_devolve_o_numero() {
    let mut p = exemplo();
    let ((m1, m2), _) = p
        .transacao("móveis", |tx| {
            Ok((
                tx.inserir_movel(movel_novo("M1")),
                tx.inserir_movel(movel_novo("M2")),
            ))
        })
        .unwrap();
    let ((x, _y), _) = p
        .transacao("chapas", |tx| {
            Ok((
                tx.inserir(chapa_nova(m1, "x")),
                tx.inserir(chapa_nova(m1, "y")),
            ))
        })
        .unwrap();
    let antes = p.clone();
    assert_eq!(p.obter(x).unwrap().numero, 1);
    let mut h = Historico::default();
    let ((), r) = p
        .transacao("mover", |tx| tx.alterar(x, |c| c.movel = m2))
        .unwrap();
    h.registrar(r);
    let depois = p.clone();
    assert_eq!(p.obter(x).unwrap().numero, 1, "1º do M2");
    h.desfazer(&mut p).expect("desfaz");
    eprintln!(
        "depois de desfazer: x numero={} movel M1? {}, contador M1={}",
        p.obter(x).unwrap().numero,
        p.obter(x).unwrap().movel == m1,
        p.obter(m1).unwrap().proximo_numero_peca
    );
    assert_eq!(p, antes, "desfazer devolve exatamente o estado anterior");
    h.refazer(&mut p).expect("refaz");
    assert_eq!(p, depois);
}

/// S3. Sonda aleatória: inserir/remover/substituir/mover chapa, inserir/remover ambiente,
/// remover+reinserir o mesmo id, desfazer e refazer. Confere: invariantes, número fresco para
/// o que nasce, número imutável para o que fica no mesmo móvel, e desfazer/refazer exatos.
fn sonda_aleatoria(com_mover: bool, sementes: std::ops::Range<u64>) -> Result<(), String> {
    for semente in sementes {
        let mut rng = semente
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            | 1;
        let mut prox = move |n: u64| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng % n
        };
        let mut p = exemplo();
        let (moveis, _) = p
            .transacao("móveis", |tx| {
                Ok(vec![
                    tx.inserir_movel(movel_novo("M1")),
                    tx.inserir_movel(movel_novo("M2")),
                    tx.inserir_movel(movel_novo("M3")),
                ])
            })
            .unwrap();
        let mut h = Historico::default();
        // Pilhas paralelas às do histórico: (antes, depois) de cada passo.
        let mut feitos: Vec<(Projeto, Projeto)> = Vec::new();
        let mut desfeitos: Vec<(Projeto, Projeto)> = Vec::new();
        let mut contador_ambientes = 0u32;
        for passo in 0..40 {
            let op = prox(if com_mover { 9 } else { 8 });
            let antes = p.clone();
            let chapas: Vec<Id<Chapa>> = p
                .chapas()
                .iter()
                .filter(|(_, c)| moveis.contains(&c.movel))
                .map(|(id, _)| id)
                .collect();
            let ambientes_meus: Vec<Id<Ambiente>> = p
                .ambientes()
                .iter()
                .filter(|(_, a)| a.nome.starts_with("Amb"))
                .map(|(id, _)| id)
                .collect();
            let ctx = |o: &str| format!("semente {semente}, passo {passo}, op {o}");
            let feito: Option<Result<((), Registro), Erro>> = match op {
                0 => {
                    let m = moveis[prox(3) as usize];
                    Some(p.transacao("inserir", |tx| {
                        tx.inserir(chapa_nova(m, "n"));
                        Ok(())
                    }))
                }
                1 if !chapas.is_empty() => {
                    let c = chapas[prox(chapas.len() as u64) as usize];
                    Some(p.transacao("remover", |tx| tx.remover_chapa_em_cascata(c)))
                }
                2 if !chapas.is_empty() => {
                    let c = chapas[prox(chapas.len() as u64) as usize];
                    let m = p.obter(c).unwrap().movel;
                    Some(p.transacao("substituir", |tx| {
                        tx.substituir(c, chapa_nova(m, "refeita")).map(|_| ())
                    }))
                }
                3 => {
                    contador_ambientes += 1;
                    let nome = format!("Amb{contador_ambientes}");
                    Some(p.transacao("ambiente", |tx| {
                        tx.inserir(ambiente_novo(&nome));
                        Ok(())
                    }))
                }
                4 if !ambientes_meus.is_empty() => {
                    let a = ambientes_meus[prox(ambientes_meus.len() as u64) as usize];
                    Some(p.transacao("remove ambiente", |tx| tx.remover_ambiente_em_cascata(a)))
                }
                5 => {
                    let m = moveis[prox(3) as usize];
                    Some(p.transacao("duas", |tx| {
                        tx.inserir(chapa_nova(m, "d1"));
                        tx.inserir(chapa_nova(m, "d2"));
                        Ok(())
                    }))
                }
                6 if !chapas.is_empty() => {
                    // Remover e reinserir com o mesmo id, sem número.
                    let c = chapas[prox(chapas.len() as u64) as usize];
                    let m = p.obter(c).unwrap().movel;
                    Some(p.transacao("remove e reinsere", |tx| {
                        tx.remover_chapa_em_cascata(c)?;
                        tx.inserir_com_id(c, chapa_nova(m, "reinserida"))
                    }))
                }
                7 => {
                    if prox(2) == 0 {
                        if let Some((a, d)) = feitos.pop() {
                            match h.desfazer(&mut p) {
                                Ok(Some(_)) => {}
                                outro => {
                                    return Err(format!(
                                        "{}: desfazer falhou: {outro:?}",
                                        ctx("desfazer")
                                    ));
                                }
                            }
                            if p != a {
                                return Err(format!(
                                    "{}: desfazer não devolveu o estado anterior",
                                    ctx("desfazer")
                                ));
                            }
                            desfeitos.push((a, d));
                        }
                    } else if let Some((a, d)) = desfeitos.pop() {
                        match h.refazer(&mut p) {
                            Ok(Some(_)) => {}
                            outro => {
                                return Err(format!(
                                    "{}: refazer falhou: {outro:?}",
                                    ctx("refazer")
                                ));
                            }
                        }
                        if p != d {
                            return Err(format!(
                                "{}: refazer não chegou ao estado de depois",
                                ctx("refazer")
                            ));
                        }
                        feitos.push((a, d));
                    }
                    None
                }
                8 if !chapas.is_empty() => {
                    let c = chapas[prox(chapas.len() as u64) as usize];
                    let m = moveis[prox(3) as usize];
                    Some(p.transacao("mover", |tx| tx.alterar(c, |ch| ch.movel = m)))
                }
                _ => None,
            };
            if let Some(res) = feito {
                let ((), r) =
                    res.map_err(|e| format!("{}: transação recusada: {e}", ctx(&op.to_string())))?;
                // Número fresco para quem nasceu, imutável para quem ficou no mesmo móvel.
                for (id, c) in p.chapas().iter() {
                    match antes.obter(id) {
                        Some(v) if v.movel == c.movel => {
                            if v.numero != c.numero {
                                return Err(format!(
                                    "{}: chapa {id} mudou de número {} -> {}",
                                    ctx(&op.to_string()),
                                    v.numero,
                                    c.numero
                                ));
                            }
                        }
                        _ => {
                            let contador =
                                antes.obter(c.movel).map_or(1, |m| m.proximo_numero_peca);
                            if c.numero < contador {
                                return Err(format!(
                                    "{}: chapa {id} nova/movida reaproveitou o número {} (contador era {contador})",
                                    ctx(&op.to_string()),
                                    c.numero
                                ));
                            }
                        }
                    }
                }
                for (id, a) in p.ambientes().iter() {
                    match antes.obter(id) {
                        Some(v) => {
                            if v.codigo != a.codigo {
                                return Err(format!(
                                    "{}: ambiente mudou de código",
                                    ctx(&op.to_string())
                                ));
                            }
                        }
                        None => {
                            if a.codigo < antes.meta().proximo_codigo_ambiente {
                                return Err(format!(
                                    "{}: ambiente novo reaproveitou código",
                                    ctx(&op.to_string())
                                ));
                            }
                        }
                    }
                }
                if !r.e_vazio() {
                    h.registrar(r);
                    feitos.push((antes, p.clone()));
                    desfeitos.clear();
                }
            }
            conferir_invariantes(&p).map_err(|e| format!("{}: {e}", ctx(&op.to_string())))?;
        }
        // Desfaz tudo e refaz tudo.
        while let Some((a, d)) = feitos.pop() {
            h.desfazer(&mut p)
                .map_err(|e| format!("semente {semente}: desfazer final: {e}"))?;
            if p != a {
                return Err(format!("semente {semente}: desfazer final não exato"));
            }
            desfeitos.push((a, d));
        }
        while let Some((a, d)) = desfeitos.pop() {
            h.refazer(&mut p)
                .map_err(|e| format!("semente {semente}: refazer final: {e}"))?;
            if p != d {
                return Err(format!("semente {semente}: refazer final não exato"));
            }
            feitos.push((a, d));
        }
    }
    Ok(())
}

#[test]
fn s3a_aleatoria_sem_mover_chapa_entre_moveis() {
    if let Err(e) = sonda_aleatoria(false, 0..400) {
        panic!("{e}");
    }
}

#[test]
fn s3b_aleatoria_com_mover_chapa_entre_moveis() {
    if let Err(e) = sonda_aleatoria(true, 0..400) {
        panic!("{e}");
    }
}

/// S4. A migração reproduz o número que a versão anterior imprimia por posição: geradas pela
/// chave, manuais depois, por identificador. Manuais com ids fora da ordem de inserção.
#[test]
fn s4_migracao_reproduz_a_numeracao_posicional_antiga() {
    let mut novo = comum::completo::exemplo_completo();
    let livre = id::<Movel>(comum::completo::LIVRE);
    let balcao = id::<Movel>(BALCAO);
    novo.transacao("manuais", |tx| {
        for (n, m) in [
            (9003u128, livre),
            (9001, livre),
            (9002, balcao),
            (8999, balcao),
            (9100, livre),
        ] {
            tx.inserir_com_id(id::<Chapa>(n), chapa_nova(m, &format!("m{n}")))?;
        }
        Ok(())
    })
    .unwrap();
    let mut p = como_antigo_projeto(&novo);
    // O que a versão anterior imprimia (peca.rs de origin/main): por móvel, ordenado por
    // (sem chave, chave, id), posição + 1.
    let mut antigo: BTreeMap<Id<Chapa>, u32> = BTreeMap::new();
    let mut por_movel: BTreeMap<Id<Movel>, Vec<(Id<Chapa>, &Chapa)>> = BTreeMap::new();
    for (id, c) in p.chapas().iter() {
        por_movel.entry(c.movel).or_default().push((id, c));
    }
    for (_, mut v) in por_movel {
        v.sort_by(|(ia, a), (ib, b)| {
            (a.chave().is_none(), a.chave(), *ia).cmp(&(b.chave().is_none(), b.chave(), *ib))
        });
        for (i, (id, _)) in v.into_iter().enumerate() {
            antigo.insert(id, i as u32 + 1);
        }
    }
    let mut outra = p.clone();
    p.transacao("numerar", |tx| Ok(tx.numerar_pendentes()))
        .unwrap();
    let migrado: BTreeMap<Id<Chapa>, u32> =
        p.chapas().iter().map(|(id, c)| (id, c.numero)).collect();
    assert_eq!(
        migrado, antigo,
        "a migração difere da numeração que a versão antiga imprimia"
    );
    // Determinismo: a mesma migração numa cópia (outra ordem de chegada do JSON é a mesma
    // tabela ordenada) dá o mesmo resultado.
    outra
        .transacao("numerar", |tx| Ok(tx.numerar_pendentes()))
        .unwrap();
    assert_eq!(outra, p);
    conferir_invariantes(&p).unwrap();
}

/// S5. Migração com metade das chapas já numeradas (ex.: diário antigo aplicado em parte):
/// quem tem número não muda, os novos vêm depois do contador, sem repetição.
#[test]
fn s5_migracao_com_metade_numerada() {
    let novo = comum::completo::exemplo_completo();
    let mut p = como_antigo_projeto(&novo);
    // Numera só algumas chapas tocando-as numa transação (como faria um passo do diário).
    let alguns: Vec<Id<Chapa>> = p.chapas().iter().map(|(id, _)| id).step_by(2).collect();
    p.transacao("toca", |tx| {
        for c in &alguns {
            tx.alterar(*c, |_| ())?;
        }
        Ok(())
    })
    .unwrap();
    let antes: BTreeMap<Id<Chapa>, u32> = p
        .chapas()
        .iter()
        .filter(|(_, c)| c.numero != 0)
        .map(|(id, c)| (id, c.numero))
        .collect();
    assert!(!antes.is_empty());
    p.transacao("numerar", |tx| Ok(tx.numerar_pendentes()))
        .unwrap();
    for (id, n) in &antes {
        assert_eq!(p.obter(*id).unwrap().numero, *n);
    }
    conferir_invariantes(&p).unwrap();
    // Idempotente.
    let (n, r) = p
        .transacao("de novo", |tx| Ok(tx.numerar_pendentes()))
        .unwrap();
    assert_eq!(n, 0);
    assert!(r.e_vazio());
}

/// S6. "O número nunca é reaproveitado, nem quando a chapa é removida": chapa nova que já
/// traz um número livre menor que o contador (cópia de outro móvel, colar, importação) fica
/// com ele.
#[test]
fn s6_chapa_nova_com_numero_de_chapa_removida_nao_reaproveita() {
    let mut p = exemplo();
    let ((m1, m2), _) = p
        .transacao("móveis", |tx| {
            Ok((
                tx.inserir_movel(movel_novo("M1")),
                tx.inserir_movel(movel_novo("M2")),
            ))
        })
        .unwrap();
    let ((a, _b), _) = p
        .transacao("chapas", |tx| {
            Ok((
                tx.inserir(chapa_nova(m1, "a")),
                tx.inserir(chapa_nova(m1, "b")),
            ))
        })
        .unwrap();
    let (x, _) = p
        .transacao("x", |tx| Ok(tx.inserir(chapa_nova(m2, "x"))))
        .unwrap();
    assert_eq!(p.obter(a).unwrap().numero, 1);
    p.transacao("remove a", |tx| tx.remover_chapa_em_cascata(a))
        .unwrap();
    // Cópia da chapa x (número 1 no M2) colada no M1, onde o 1 era da chapa removida.
    let (copia, _) = p
        .transacao("copia", |tx| {
            let mut c = tx.obter(x).unwrap().clone();
            c.movel = m1;
            Ok(tx.inserir(c))
        })
        .unwrap();
    assert_ne!(
        p.obter(copia).unwrap().numero,
        1,
        "a cópia ficou com o número 1 do M1, que era da chapa removida"
    );
}

/// S6b. O mesmo para o código do ambiente.
#[test]
fn s6b_ambiente_novo_com_codigo_de_ambiente_removido_nao_reaproveita() {
    let mut p = exemplo();
    let (sala, _) = p
        .transacao("sala", |tx| Ok(tx.inserir(ambiente_novo("Sala"))))
        .unwrap();
    let codigo = p.obter(sala).unwrap().codigo;
    p.transacao("varanda", |tx| Ok(tx.inserir(ambiente_novo("Varanda"))))
        .unwrap();
    p.transacao("remove sala", |tx| tx.remover_ambiente_em_cascata(sala))
        .unwrap();
    let (outro, _) = p
        .transacao("colar", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo,
                ..ambiente_novo("Sala colada")
            }))
        })
        .unwrap();
    assert_ne!(p.obter(outro).unwrap().codigo, codigo);
}

/// S7. Projeto ainda sem numeração (arquivo antigo cuja numeração na abertura falhou, ou sessão
/// criada com `Sessao::com_projeto`): tocar uma chapa numera; desfazer precisa voltar.
#[test]
fn s7_desfazer_em_projeto_sem_numeracao() {
    let mut p = como_antigo_projeto(&comum::completo::exemplo_completo());
    let antes = p.clone();
    let mut h = Historico::default();
    let ((), r) = p
        .transacao("renomear", |tx| {
            tx.alterar(id::<Chapa>(NICHO), |c| c.nome = Some("x".into()))
        })
        .unwrap();
    eprintln!(
        "NICHO depois de tocar: numero={}",
        p.obter(id::<Chapa>(NICHO)).unwrap().numero
    );
    h.registrar(r);
    h.desfazer(&mut p).expect("desfazer");
    assert_eq!(p, antes);
}

/// S8. Recuperação do passo "Numerar arquivo antigo" (gravado por esta versão) sobre o
/// arquivo antigo: aplica e chega ao mesmo projeto.
#[test]
fn s8_passo_de_numeracao_reaplica_na_recuperacao() {
    let mut p = como_antigo_projeto(&comum::completo::exemplo_completo());
    let base = p.clone();
    let (_, r) = p
        .transacao("Numerar arquivo antigo", |tx| Ok(tx.numerar_pendentes()))
        .unwrap();
    let r: Registro = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    let mut rec = base.clone();
    let aplicado = rec.aplicar(&r).unwrap();
    assert_eq!(rec, p);
    assert_eq!(aplicado, r);
}
