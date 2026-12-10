//! Forma e furos hostis (JSON editado à mão): nada pode dar pânico. O que a carga não recusa
//! tem de desenhar, ou virar caixa de reserva com aviso, com coordenadas finitas e dentro do
//! teto de triângulos. Cada caso diz o que se espera: recusado na carga, aberto com aviso, ou
//! qualquer desfecho sem pânico (nesse caso só valem as invariantes).

mod comum;

use chapas::forma3d::{Detalhe, TRIANGULOS_MAXIMOS, desenhar_ferragens};
use chapas::pontos_de_partida::{aereo_basculante, balcao, gaveteiro, roupeiro_de_correr};
use chapas::{IdsSequenciais, recalcular_movel};
use comum::*;
use modelo::*;
use serde_json::{Value, json};

/// Marca de uma linha de falha (o teste junta todas e falha no fim).
const FALHA: &str = "FALHA";

fn balcao_p() -> Projeto {
    let mut p = projeto_com(Some(balcao(&materiais_partida(), &ferragens_partida())));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    p
}

fn gaveteiro_p() -> Projeto {
    let r = gaveteiro(&materiais_partida(), &ferragens_partida(), id(CORREDICA));
    let mut p = projeto_com(Some(r));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    p
}

fn item_por_regra(p: &Projeto, f: impl Fn(&RegraFuracao) -> bool) -> String {
    p.itens_ferragem()
        .iter()
        .find(|(_, i)| f(&i.regra))
        .map(|(i, _)| i.to_string())
        .expect("item")
}

/// Primeira ferragem com a regra, e as chapas dela (em texto, como no JSON).
fn ferragem_por_regra(p: &Projeto, f: impl Fn(&RegraFuracao) -> bool) -> (String, Vec<String>) {
    p.ferragens()
        .iter()
        .find(|(_, g)| p.obter(g.item).is_some_and(|i| f(&i.regra)))
        .map(|(i, g)| {
            (
                i.to_string(),
                g.chapas.iter().map(|c| c.to_string()).collect(),
            )
        })
        .expect("ferragem")
}

fn eh_pux(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Puxador(_))
}

fn eh_dob(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::DobradicaCaneco(_))
}

fn eh_cor(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::CorredicaTelescopica(_))
}

/// As usinagens (JSON) da chapa `c`.
fn usinagens_da<'a>(v: &'a mut Value, c: &str) -> &'a mut Vec<Value> {
    v["chapas"][c]["usinagens"]
        .as_array_mut()
        .expect("usinagens")
}

/// O que aconteceu com um caso hostil.
#[derive(Debug)]
enum Desfecho {
    /// A carga recusou o projeto, com a mensagem do erro.
    Recusado(String),
    /// Abriu: o desenho de cada ferragem (ou a reserva) e os avisos.
    Abre(Resumo),
    /// Deu pânico (sempre falha).
    Panico,
}

#[derive(Debug)]
struct Resumo {
    reservas: usize,
    vazios: usize,
    finitos: bool,
    max_triangulos: usize,
    avisos: usize,
}

/// O que se espera do caso.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Esperado {
    /// A carga recusa.
    Recusa,
    /// Abre, e com aviso (desenho que não cabe, ou medida fora do que o desenho aceita).
    AbreComAviso,
    /// Qualquer desfecho sem pânico: recusa ou abre; quando abre, valem as invariantes.
    Qualquer,
}

fn resumir(q: &Projeto) -> Resumo {
    let d = desenhar_ferragens(q, Detalhe::Completo);
    Resumo {
        reservas: d.desenhos.iter().filter(|x| !x.desenhado).count(),
        vazios: d
            .desenhos
            .iter()
            .filter(|x| x.triangulos.is_empty())
            .count(),
        finitos: d.desenhos.iter().all(|x| {
            x.triangulos
                .iter()
                .flatten()
                .flatten()
                .all(|c| c.is_finite())
        }),
        // Por ferragem (`individuais`): o objeto "Ferragens internas" junta várias.
        max_triangulos: d
            .individuais
            .iter()
            .map(|x| x.triangulos.len())
            .max()
            .unwrap_or(0),
        avisos: d.avisos.len(),
    }
}

/// O problema de um desfecho diante do esperado, se houver.
fn problema(desfecho: &Desfecho, esperado: Esperado) -> Option<String> {
    match (desfecho, esperado) {
        (Desfecho::Panico, _) => Some("deu pânico".to_owned()),
        (Desfecho::Recusado(msg), Esperado::Recusa | Esperado::Qualquer) => {
            (msg.is_empty()).then(|| "recusa sem mensagem".to_owned())
        }
        (Desfecho::Recusado(_), Esperado::AbreComAviso) => {
            Some("a carga recusou, e o esperado era abrir com aviso".to_owned())
        }
        (Desfecho::Abre(_), Esperado::Recusa) => {
            Some("abriu, e o esperado era recusa na carga".to_owned())
        }
        (Desfecho::Abre(r), e) => {
            if !r.finitos {
                Some("coordenada que não é número".to_owned())
            } else if r.vazios > 0 {
                Some("desenho sem triângulo".to_owned())
            } else if r.max_triangulos > TRIANGULOS_MAXIMOS {
                Some(format!(
                    "desenho com {} triângulos (o teto é {TRIANGULOS_MAXIMOS})",
                    r.max_triangulos
                ))
            } else if r.avisos < r.reservas {
                Some("caixa de reserva sem aviso".to_owned())
            } else if e == Esperado::AbreComAviso && r.avisos == 0 {
                Some("abriu sem aviso, e o esperado era aviso".to_owned())
            } else {
                None
            }
        }
    }
}

/// Roda um caso: edita o JSON do projeto com `mudar`, carrega de novo e desenha. Devolve uma
/// linha: `ok: ...` ou `FALHA: ...` quando o desfecho não é o esperado. Um pânico vira
/// `Desfecho::Panico` em vez de derrubar o teste sem nome.
fn caso(nome: &str, p: &Projeto, esperado: Esperado, mudar: impl FnOnce(&mut Value)) -> String {
    let mut v = serde_json::to_value(p).expect("o projeto vira JSON");
    mudar(&mut v);
    let desfecho =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || match serde_json::from_value::<Projeto>(v) {
                Err(e) => Desfecho::Recusado(e.to_string()),
                Ok(q) => Desfecho::Abre(resumir(&q)),
            },
        ))
        .unwrap_or(Desfecho::Panico);
    match problema(&desfecho, esperado) {
        None => format!("ok: {nome}: {desfecho:?}"),
        Some(motivo) => format!("{FALHA}: {nome}: {motivo} ({desfecho:?})"),
    }
}

#[test]
fn forma_e_furos_hostis_nao_dao_panico_e_o_que_abre_fica_dentro_do_limite() {
    let b = balcao_p();
    let g = gaveteiro_p();
    let pux = item_por_regra(&b, eh_pux);
    let dob = item_por_regra(&b, eh_dob);
    let cor = item_por_regra(&g, eh_cor);
    let mut linhas = Vec::new();

    // Forma do item (só o desenho usa; a carga valida o que é medida).
    linhas.push(caso("forma perfil inválido", &b, Esperado::Recusa, |v| {
        v["itens_ferragem"][&pux]["forma"] = json!({"perfil": "triangulo"});
    }));
    linhas.push(caso(
        "forma comprimento negativo",
        &b,
        Esperado::Recusa,
        |v| {
            v["itens_ferragem"][&pux]["forma"] = json!({"comprimento": -5});
        },
    ));
    linhas.push(caso("forma afastamento zero", &b, Esperado::Recusa, |v| {
        v["itens_ferragem"][&pux]["forma"] = json!({"afastamento": 0});
    }));
    linhas.push(caso("forma secao 1e12", &b, Esperado::Recusa, |v| {
        v["itens_ferragem"][&pux]["forma"] = json!({"secao": 1e12});
    }));
    linhas.push(caso("forma secao 2999", &b, Esperado::AbreComAviso, |v| {
        v["itens_ferragem"][&pux]["forma"] = json!({"secao": 2999});
    }));
    linhas.push(caso(
        "forma tudo minúsculo 0.0001",
        &b,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&pux]["forma"] =
                json!({"perfil":"alca","comprimento":0.0001,"secao":0.0001,"afastamento":0.0001});
            v["itens_ferragem"][&dob]["forma"] = json!({"comprimento_braco": 0.0001});
        },
    ));
    linhas.push(caso(
        "forma perfil concha com 1 furo (botão)",
        &b,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&pux]["forma"] = json!({"perfil":"concha"});
            v["itens_ferragem"][&pux]["regra"]["puxador"]["entre_furos"] = json!(0);
        },
    ));
    linhas.push(caso(
        "forma campo desconhecido",
        &b,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&pux]["forma"] = json!({"cor": "azul"});
        },
    ));
    linhas.push(caso("forma não é objeto", &b, Esperado::Recusa, |v| {
        v["itens_ferragem"][&pux]["forma"] = json!("barra");
    }));
    linhas.push(caso("forma null", &b, Esperado::Recusa, |v| {
        v["itens_ferragem"][&pux]["forma"] = Value::Null;
    }));
    linhas.push(caso(
        "dobradiça braço 2999",
        &b,
        Esperado::AbreComAviso,
        |v| {
            v["itens_ferragem"][&dob]["forma"] = json!({"comprimento_braco": 2999});
        },
    ));
    linhas.push(caso(
        "corrediça altura 1e6 espessura 1e6",
        &g,
        Esperado::AbreComAviso,
        |v| {
            v["itens_ferragem"][&cor]["forma"] = json!({"altura": 1e6, "espessura": 1e6});
        },
    ));

    // Medidas da ferragem (no móvel).
    linhas.push(caso(
        "corrediça comprimento_nominal -10",
        &g,
        Esperado::Recusa,
        |v| {
            for (_, f) in v["ferragens"]
                .as_object_mut()
                .expect("ferragens")
                .iter_mut()
            {
                f["comprimento_nominal"] = json!(-10);
            }
        },
    ));
    linhas.push(caso(
        "corrediça comprimento_nominal 1e9",
        &g,
        Esperado::Qualquer,
        |v| {
            for (_, f) in v["ferragens"]
                .as_object_mut()
                .expect("ferragens")
                .iter_mut()
            {
                f["comprimento_nominal"] = json!(1e9);
            }
        },
    ));
    linhas.push(caso(
        "posição da ferragem absurda",
        &g,
        Esperado::AbreComAviso,
        |v| {
            for (_, f) in v["ferragens"]
                .as_object_mut()
                .expect("ferragens")
                .iter_mut()
            {
                f["posicao"] = json!(123456);
            }
        },
    ));

    // Furos.
    let (fp, cp) = ferragem_por_regra(&b, eh_pux);
    linhas.push(caso(
        "puxador com 3 furos",
        &b,
        Esperado::AbreComAviso,
        |v| {
            let us = usinagens_da(v, &cp[0]);
            let extra = us
                .iter()
                .find(|u| u.to_string().contains(&fp))
                .cloned()
                .expect("furo do puxador");
            let mut e2 = extra.clone();
            if let Some(o) = e2.as_object_mut() {
                for (_, x) in o.iter_mut() {
                    if let Some(y) = x.get_mut("y") {
                        *y = json!(10.0);
                    }
                }
            }
            us.push(e2);
        },
    ));
    let (fd, cd) = ferragem_por_regra(&b, eh_dob);
    linhas.push(caso(
        "dobradiça sem o caneco",
        &b,
        Esperado::AbreComAviso,
        |v| {
            usinagens_da(v, &cd[1]).retain(|u| !u.to_string().contains(&fd));
        },
    ));
    linhas.push(caso(
        "dobradiça com 1 furo de calço",
        &b,
        Esperado::AbreComAviso,
        |v| {
            let us = usinagens_da(v, &cd[0]);
            let mut visto = false;
            us.retain(|u| {
                if u.to_string().contains(&fd) && !visto {
                    visto = true;
                    false
                } else {
                    true
                }
            });
        },
    ));
    linhas.push(caso(
        "dobradiça com chapas invertidas",
        &b,
        Esperado::AbreComAviso,
        |v| {
            let c = v["ferragens"][&fd]["chapas"]
                .as_array_mut()
                .expect("chapas");
            c.reverse();
        },
    ));
    linhas.push(caso(
        "dobradiça com chapa inexistente",
        &b,
        Esperado::Recusa,
        |v| {
            v["ferragens"][&fd]["chapas"][0] = json!("00000000-0000-0000-0000-00000000dead");
        },
    ));
    linhas.push(caso(
        "dobradiça com chapas vazias",
        &b,
        Esperado::Qualquer,
        |v| {
            v["ferragens"][&fd]["chapas"] = json!([]);
        },
    ));
    let (fc, cc) = ferragem_por_regra(&g, eh_cor);
    linhas.push(caso(
        "corrediça com furos em duas linhas",
        &g,
        Esperado::AbreComAviso,
        |v| {
            let us = usinagens_da(v, &cc[1]);
            let mut n = 0;
            for u in us.iter_mut() {
                if u.to_string().contains(&fc) {
                    n += 1;
                    if n == 2 {
                        if let Some(y) = u.get_mut("y") {
                            *y = json!(60.0);
                        } else if let Some(o) = u.as_object_mut() {
                            for (_, x) in o.iter_mut() {
                                if let Some(y) = x.get_mut("y") {
                                    *y = json!(60.0);
                                }
                            }
                        }
                    }
                }
            }
        },
    ));
    linhas.push(caso(
        "corrediça só a lateral da caixa",
        &g,
        Esperado::Qualquer,
        |v| {
            let c = v["ferragens"][&fc]["chapas"]
                .as_array_mut()
                .expect("chapas");
            c.truncate(1);
        },
    ));

    // 23 casos: os 23 da sonda do revisor (`sonda_pr7_json.rs`).
    assert_eq!(linhas.len(), 23, "os casos foram todos rodados");
    let falhas: Vec<&String> = linhas.iter().filter(|l| l.starts_with(FALHA)).collect();
    assert!(
        falhas.is_empty(),
        "{} caso(s) fora do esperado:\n{}",
        falhas.len(),
        falhas
            .iter()
            .map(|l| l.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Projeto com a receita dada (um móvel do `chapas`) já gerado.
fn com_receita(r: Receita) -> Projeto {
    let mut p = projeto_com(Some(r));
    let mut ids = IdsSequenciais::novo(INICIO_IDS);
    recalcular_movel(&mut p, id(MOVEL), &mut ids).expect("recalcular");
    p
}

#[test]
fn largura_diametro_e_os_modelos_novos_com_forma_hostil_nao_dao_panico() {
    let m = materiais_partida();
    let f = ferragens_partida();
    let aereo = com_receita(aereo_basculante(&m, &f));
    let correr = com_receita(roupeiro_de_correr(&m, &f));
    let mut de_parafuso = balcao(&m, &f);
    de_parafuso.padrao.juncao = JuncaoCaixa::Parafuso;
    let parafuso = com_receita(de_parafuso);

    let trilho = item_por_regra(&correr, |r| matches!(r, RegraFuracao::Trilho(_)));
    let pistao = item_por_regra(&aereo, |r| matches!(r, RegraFuracao::Pistao(_)));
    let (fp, _) = ferragem_por_regra(&parafuso, |r| {
        matches!(r, RegraFuracao::ParafusoMontagem(_))
    });
    let (ft, _) = ferragem_por_regra(&correr, |r| matches!(r, RegraFuracao::Trilho(_)));
    let mut linhas = Vec::new();

    // Largura do trilho (o perfil no sentido da profundidade do vão).
    linhas.push(caso(
        "trilho largura negativa",
        &correr,
        Esperado::Recusa,
        |v| {
            v["itens_ferragem"][&trilho]["forma"] = json!({"largura": -5});
        },
    ));
    linhas.push(caso(
        "trilho largura 1e12",
        &correr,
        Esperado::Recusa,
        |v| {
            v["itens_ferragem"][&trilho]["forma"] = json!({"largura": 1e12});
        },
    ));
    linhas.push(caso(
        "trilho largura texto",
        &correr,
        Esperado::Recusa,
        |v| {
            v["itens_ferragem"][&trilho]["forma"] = json!({"largura": "muito"});
        },
    ));
    linhas.push(caso(
        "trilho largura 2999",
        &correr,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&trilho]["forma"] = json!({"largura": 2999});
        },
    ));
    linhas.push(caso(
        "trilho largura 0.0001",
        &correr,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&trilho]["forma"] = json!({"largura": 0.0001, "altura": 0.0001});
        },
    ));
    linhas.push(caso(
        "trilho sem chapas",
        &correr,
        Esperado::Qualquer,
        |v| {
            v["ferragens"][&ft]["chapas"] = json!([]);
        },
    ));

    // Diâmetro do pistão (o pino de articulação).
    linhas.push(caso(
        "pistão diâmetro negativo",
        &aereo,
        Esperado::Recusa,
        |v| {
            v["itens_ferragem"][&pistao]["forma"] = json!({"diametro": -3});
        },
    ));
    linhas.push(caso(
        "pistão diâmetro 1e12",
        &aereo,
        Esperado::Recusa,
        |v| {
            v["itens_ferragem"][&pistao]["forma"] = json!({"diametro": 1e12});
        },
    ));
    linhas.push(caso(
        "pistão diâmetro 2999",
        &aereo,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&pistao]["forma"] = json!({"diametro": 2999});
        },
    ));
    linhas.push(caso(
        "pistão diâmetro 0.0001",
        &aereo,
        Esperado::Qualquer,
        |v| {
            v["itens_ferragem"][&pistao]["forma"] = json!({"diametro": 0.0001});
        },
    ));

    // Parafuso de montagem (junção por parafuso).
    linhas.push(caso(
        "parafuso com chapa inexistente",
        &parafuso,
        Esperado::Recusa,
        |v| {
            v["ferragens"][&fp]["chapas"][0] = json!("00000000-0000-0000-0000-00000000dead");
        },
    ));
    linhas.push(caso(
        "parafuso com chapas invertidas",
        &parafuso,
        Esperado::Qualquer,
        |v| {
            v["ferragens"][&fp]["chapas"]
                .as_array_mut()
                .expect("chapas")
                .reverse();
        },
    ));
    linhas.push(caso(
        "parafuso com chapas vazias",
        &parafuso,
        Esperado::Qualquer,
        |v| {
            v["ferragens"][&fp]["chapas"] = json!([]);
        },
    ));

    assert_eq!(linhas.len(), 13, "os casos foram todos rodados");
    let falhas: Vec<&String> = linhas.iter().filter(|l| l.starts_with(FALHA)).collect();
    assert!(
        falhas.is_empty(),
        "{} caso(s) fora do esperado:\n{}",
        falhas.len(),
        falhas
            .iter()
            .map(|l| l.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}
