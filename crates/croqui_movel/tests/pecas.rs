//! Divisória e prateleira fixa pelo traço (`por_peca`), a lista (`pecas_do_movel`), a correção
//! (`corrigir_peca`) e a retirada (`tirar_peca`). Números escritos à mão. Nicho `ret(500, 1300,
//! 1000, 1700)` na parede de baixo de `comum::cena(0.0)`: na face, o vão vai de x 518 a 1282 e de
//! z 1018 a 1682 (chapa de 18).

mod comum;

use chapas::{IdsAleatorios, recalcular_movel};
use comum::{
    Cena, Sentido, balcao_em_l, catalogo, cena, face_de, mover_linha_y, pedido_de_partida, perto,
    pt, ret, sala_girada,
};
use croqui::elevacao::{Canto, face, face_no_toque};
use croqui_movel::{
    ContornoDeDentro, IdDaPeca, MudancaDoMovel, PecaDoMovel, PecaPosta, PecasNaFace, TipoDeMovel,
    corrigir_movel, corrigir_peca, criar_movel, moveis_da_face, pecas_da_face, pecas_do_movel,
    por_peca, tirar_peca,
};
use editor::{EdicaoDoMovel, PontoDePartida, Sessao};
use modelo::{
    Conteudo, Id, Item, LadoPorta, LadoReferencia, Medida, Movel, OrigemUsinagem, Projeto, Receita,
    Tamanho, TipoFrente, Transformacao, Usinagem, Vao,
};

const MSG_WINDOWS: &str = "Mude este móvel no Axiordos do Windows.";

fn nicho(c: &mut Cena) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Nicho,
        &ret(500.0, 1300.0, 1000.0, 1700.0),
        &mut IdsAleatorios,
    )
    .expect("o nicho é criado");
    criado.movel
}

fn pecas(c: &Cena, movel: Id<Movel>) -> Vec<PecaDoMovel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    pecas_do_movel(&c.projeto, &f, movel).expect("a lista de peças")
}

/// A recusa: a frase inteira, e o projeto igual ao que era antes.
fn recusa(c: &mut Cena, traco: &[[f64; 2]]) -> String {
    let antes = c.projeto.clone();
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let frase = match por_peca(&mut c.projeto, &f, traco, &mut IdsAleatorios) {
        Err(frase) => frase,
        Ok(_) => panic!("o traço devia ser recusado"),
    };
    assert!(c.projeto == antes, "a recusa mexeu no projeto: {frase}");
    frase
}

#[test]
fn risco_em_pe_vira_divisoria_com_a_medida_e_o_vao_certos() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (posta, _) = por_peca(
        &mut c.projeto,
        &f,
        &[[800.0, 1100.0], [805.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    assert!(matches!(posta.peca, IdDaPeca::Divisoria { .. }));
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    let d = &lista[0];
    assert!(perto(d.x0, 798.0) && perto(d.x1, 816.0));
    assert!(perto(d.z0, 1018.0) && perto(d.z1, 1682.0));
    assert!(perto(d.livre, 280.0));
    assert_eq!(d.leva.prateleiras + d.leva.divisorias, 0);
}

#[test]
fn risco_deitado_vira_prateleira_fixa_na_altura_certa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (posta, _) = por_peca(
        &mut c.projeto,
        &f,
        &[[600.0, 1300.0], [1000.0, 1310.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira é posta");
    assert!(matches!(posta.peca, IdDaPeca::Prateleira { .. }));
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    let p = &lista[0];
    assert!(perto(p.x0, 518.0) && perto(p.x1, 1282.0));
    assert!(perto(p.z0, 1298.0) && perto(p.z1, 1316.0));
    assert!(perto(p.livre, 280.0));
}

#[test]
fn recusas_do_traco_dizem_a_frase_e_nao_mexem_no_projeto() {
    let mut c = cena(0.0);
    nicho(&mut c);
    assert_eq!(
        recusa(&mut c, &[]),
        "Esse risco não é válido. Risque de novo."
    );
    assert_eq!(
        recusa(&mut c, &[[800.0, 1100.0]]),
        "Esse risco não é válido. Risque de novo."
    );
    assert_eq!(
        recusa(&mut c, &[[f64::NAN, 1100.0], [805.0, 1500.0]]),
        "Esse risco não é válido. Risque de novo."
    );
    assert_eq!(
        recusa(&mut c, &[[800.0, 1100.0], [200000.0, 1500.0]]),
        "Esse risco não é válido. Risque de novo."
    );
    assert_eq!(
        recusa(&mut c, &[[800.0, 1100.0], [800.0, 1115.0]]),
        "O risco ficou curto demais. Risque de novo."
    );
    assert_eq!(
        recusa(&mut c, &[[600.0, 1100.0], [900.0, 1400.0]]),
        "Risque mais em pé ou mais deitado."
    );
    assert_eq!(
        recusa(&mut c, &[[1400.0, 1100.0], [1400.0, 1500.0]]),
        "Contorne o lugar do móvel num traço só. Um risco reto põe divisória ou prateleira dentro de um móvel."
    );
    assert_eq!(
        recusa(&mut c, &[[505.0, 1100.0], [505.0, 1500.0]]),
        "Risque dentro de um vão livre do móvel."
    );
}

#[test]
fn corrigir_prateleira_troca_a_altura_e_mantem_o_no() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (posta, _) = por_peca(
        &mut c.projeto,
        &f,
        &[[600.0, 1300.0], [1000.0, 1310.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira é posta");
    let IdDaPeca::Prateleira { no } = posta.peca else {
        panic!("devia ser prateleira");
    };
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    corrigir_peca(
        &mut c.projeto,
        &f,
        m,
        IdDaPeca::Prateleira { no },
        300.5,
        &mut IdsAleatorios,
    )
    .expect("a prateleira é corrigida");
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].peca, IdDaPeca::Prateleira { no });
    assert!(perto(lista[0].livre, 300.5));
    assert!(perto(lista[0].z0, 1318.5));
}

#[test]
fn corrigir_divisoria_move_a_chapa_e_a_parte_da_direita() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (posta, _) = por_peca(
        &mut c.projeto,
        &f,
        &[[800.0, 1100.0], [805.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    corrigir_peca(&mut c.projeto, &f, m, posta.peca, 300.0, &mut IdsAleatorios)
        .expect("a divisória é corrigida");
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].livre, 300.0));
    assert!(perto(lista[0].x0, 818.0));
}

#[test]
fn tirar_prateleira_deixa_o_vao_livre() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (posta, _) = por_peca(
        &mut c.projeto,
        &f,
        &[[600.0, 1300.0], [1000.0, 1310.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira é posta");
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    tirar_peca(&mut c.projeto, &f, m, posta.peca, &mut IdsAleatorios)
        .expect("a prateleira é tirada");
    assert!(pecas(&c, m).is_empty());
}

#[test]
fn desfazer_a_divisoria_devolve_o_projeto_igual_ao_de_antes() {
    let mut c = cena(0.0);
    nicho(&mut c);
    let antes = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (_, registro) = por_peca(
        &mut c.projeto,
        &f,
        &[[800.0, 1100.0], [805.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    c.projeto
        .aplicar(&registro.inverso())
        .expect("o desfazer aplica");
    assert!(c.projeto == antes);
}

// ---------- auxiliares dos testes que seguem ----------

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

/// A receita do móvel.
fn receita_de(p: &Projeto, m: Id<Movel>) -> Receita {
    p.obter(m)
        .and_then(|mv| mv.receita.clone())
        .expect("o móvel tem receita")
}

/// O nó do vão raiz (o interior do trecho 0).
fn no_raiz(p: &Projeto, m: Id<Movel>) -> u32 {
    receita_de(p, m).trechos[0].interior.no
}

/// Um traço na face de frente da parede de baixo; devolve a peça posta.
fn risco(c: &mut Cena, traco: &[[f64; 2]]) -> PecaPosta {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    por_peca(&mut c.projeto, &f, traco, &mut IdsAleatorios)
        .expect("o risco põe a peça")
        .0
}

/// Corrige a peça pela medida, na face de frente.
fn corrigir(c: &mut Cena, movel: Id<Movel>, peca: IdDaPeca, livre: f64) -> Result<(), String> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    corrigir_peca(&mut c.projeto, &f, movel, peca, livre, &mut IdsAleatorios).map(|_| ())
}

/// A recusa de corrigir: a frase inteira, e o projeto igual ao que era antes.
fn recusa_corrigir(c: &mut Cena, movel: Id<Movel>, peca: IdDaPeca, livre: f64) -> String {
    let antes = c.projeto.clone();
    let frase = match corrigir(c, movel, peca, livre) {
        Err(frase) => frase,
        Ok(()) => panic!("a correção devia ser recusada"),
    };
    assert!(c.projeto == antes, "a recusa mexeu no projeto: {frase}");
    frase
}

/// Tira a peça, na face de frente.
fn tirar(c: &mut Cena, movel: Id<Movel>, peca: IdDaPeca) -> Result<(), String> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    tirar_peca(&mut c.projeto, &f, movel, peca, &mut IdsAleatorios).map(|_| ())
}

/// Uma edição do Windows no móvel, sobre o projeto da cena.
fn editar(c: &mut Cena, movel: Id<Movel>, edicao: EdicaoDoMovel) {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    s.editar_movel(movel, edicao)
        .expect("o Windows faz a edição");
    c.projeto = s.projeto().clone();
}

/// As partes do vão dividido `no` (nó e tamanho de cada uma), em qualquer profundidade.
fn partes_do_vao(r: &Receita, no: u32) -> Vec<(u32, Tamanho)> {
    fn busca(v: &Vao, no: u32) -> Option<Vec<(u32, Tamanho)>> {
        if let Conteudo::Dividido { partes, .. } = &v.conteudo {
            if v.no == no {
                return Some(partes.iter().map(|p| (p.vao.no, p.tamanho)).collect());
            }
            return partes.iter().find_map(|p| busca(&p.vao, no));
        }
        None
    }
    r.trechos
        .iter()
        .find_map(|t| busca(&t.interior, no))
        .expect("o vão está dividido")
}

/// Só os tamanhos das partes (ver `partes_do_vao`).
fn tamanhos(partes: &[(u32, Tamanho)]) -> Vec<Tamanho> {
    partes.iter().map(|(_, t)| *t).collect()
}

/// A altura gravada da prateleira fixa de nó `no`.
fn altura_da_prateleira(r: &Receita, no: u32) -> Tamanho {
    fn busca(v: &Vao, no: u32) -> Option<Tamanho> {
        match &v.conteudo {
            Conteudo::Livre(itens) => itens.iter().find_map(|i| match i {
                Item::PrateleiraFixa { no: n, altura } if *n == no => Some(*altura),
                _ => None,
            }),
            Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| busca(&p.vao, no)),
        }
    }
    r.trechos
        .iter()
        .find_map(|t| busca(&t.interior, no))
        .expect("a prateleira está na receita")
}

/// O vão raiz do móvel está livre e sem nada dentro.
fn raiz_livre_e_vazia(r: &Receita) -> bool {
    matches!(&r.trechos[0].interior.conteudo, Conteudo::Livre(v) if v.is_empty())
}

/// Um móvel de gaveteiro na face: a receita do gaveteiro do editor, com as chapas recalculadas.
fn movel_com_gavetas(c: &mut Cena) -> Id<Movel> {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    let do_editor = s
        .inserir_movel_de_partida(&pedido_de_partida(PontoDePartida::Gaveteiro), &catalogo())
        .expect("o gaveteiro do editor");
    let receita = receita_de(s.projeto(), do_editor);
    c.projeto = s.projeto().clone();
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o móvel é criado");
    let id = criado.movel;
    c.projeto
        .transacao("trocar a receita", |tx| {
            tx.alterar(id, |m: &mut Movel| m.receita = Some(receita))?;
            Ok(())
        })
        .expect("troca de receita");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
    id
}

// As funções abaixo são as de `igual_ao_windows.rs`, copiadas: as chapas e as ferragens do móvel.

/// Arredonda a 0,001 e tira o sinal de zero, para o texto das chapas ficar igual.
fn r3(v: f64) -> f64 {
    ((v * 1000.0).round() / 1000.0) + 0.0
}

fn pos(t: &Transformacao) -> String {
    let rot: Vec<f64> = t.rotacao.iter().flatten().map(|v| r3(*v)).collect();
    let tra: Vec<f64> = t.translacao.iter().map(|v| r3(*v)).collect();
    format!("t={tra:?} r={rot:?}")
}

/// A usinagem como texto, sem o id da ferragem de origem (o id muda de um móvel para outro).
fn usinagem_sem_id(u: &Usinagem) -> String {
    let s = format!("{u:?}");
    let origem = match u.origem() {
        OrigemUsinagem::Ferragem(_) => "Ferragem",
        OrigemUsinagem::Receita => "Receita",
        OrigemUsinagem::Manual => "Manual",
    };
    let Some(i) = s.find("origem: ") else {
        return s;
    };
    let depois = &s[i + "origem: ".len()..];
    let fim = if depois.starts_with("Ferragem(") {
        let mut prof = 0usize;
        let mut fim = depois.len();
        for (j, ch) in depois.char_indices() {
            match ch {
                '(' => prof += 1,
                ')' => {
                    prof -= 1;
                    if prof == 0 {
                        fim = j + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        fim
    } else {
        depois.find([',', '}']).unwrap_or(depois.len())
    };
    format!("{}origem={origem}{}", &s[..i], &depois[fim..])
}

/// As chapas do móvel, uma linha por chapa, ordenadas.
fn chapas_do(p: &Projeto, m: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = p
        .chapas_do_movel(m)
        .map(|(_, c)| {
            let usinagens: Vec<String> = c.usinagens.iter().map(usinagem_sem_id).collect();
            format!(
                "papel={:?} comp={:?} larg={:?} esp={:?} material={:?} veio={:?} fitas={:?} {} usinagens={usinagens:?}",
                c.papel,
                c.comprimento,
                c.largura,
                c.espessura,
                c.material,
                c.veio,
                c.fitas,
                pos(&c.posicao),
            )
        })
        .collect();
    v.sort();
    v
}

/// As ferragens do móvel por chave (origem), item e posição, ordenadas.
fn ferragens_do(p: &Projeto, m: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = p
        .ferragens_do_movel(m)
        .map(|(_, f)| {
            format!(
                "origem={:?} item={:?} posicao={:?} afastamento={:?} chapas={}",
                f.origem,
                f.item,
                f.posicao,
                f.afastamento,
                f.chapas.len()
            )
        })
        .collect();
    v.sort();
    v
}

// ---------- itens 3 a 6 ----------

#[test]
fn meio_do_traco_pesa_cada_segmento_pelo_comprimento() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let base = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    // 21 pontos quase parados em (600, 1300) e a outra ponta em (1000, 1400). O meio z pesado é
    // 1349,8 (livre 320); a média simples dos pontos daria 1304,5 (livre 280).
    let mut cluster = vec![[600.0, 1300.0]];
    for i in 0..20 {
        cluster.push(if i % 2 == 0 {
            [600.1, 1300.0]
        } else {
            [600.0, 1300.0]
        });
    }
    cluster.push([1000.0, 1400.0]);
    let posta = risco(&mut c, &cluster);
    assert!(matches!(posta.peca, IdDaPeca::Prateleira { .. }));
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].livre, 320.0), "livre {}", lista[0].livre);
    assert!(perto(lista[0].z0, 1338.0), "z0 {}", lista[0].z0);
    // Só as pontas: a mesma receita.
    let mut so_pontas = base.clone();
    por_peca(
        &mut so_pontas,
        &f,
        &[[600.0, 1300.0], [1000.0, 1400.0]],
        &mut IdsAleatorios,
    )
    .expect("o traço de duas pontas");
    assert!(receita_de(&c.projeto, m) == receita_de(&so_pontas, m));
}

#[test]
fn divisoria_e_prateleira_saem_iguais_as_do_windows() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let base = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let no = no_raiz(&base, m);

    // Divisória: pelo traço, e pelo Windows com parte fixa de 280.
    let mut pelo_traco = base.clone();
    por_peca(
        &mut pelo_traco,
        &f,
        &[[800.0, 1100.0], [805.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    let mut windows = Sessao::com_projeto(base.clone());
    windows
        .editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no,
                sentido: modelo::Sentido::Vertical,
                parte_fixa: mm(280.0),
            },
        )
        .expect("o Windows divide");
    assert!(receita_de(&pelo_traco, m) == receita_de(windows.projeto(), m));
    assert!(!chapas_do(&pelo_traco, m).is_empty());
    assert!(chapas_do(&pelo_traco, m) == chapas_do(windows.projeto(), m));
    assert!(ferragens_do(&pelo_traco, m) == ferragens_do(windows.projeto(), m));

    // Prateleira: pelo traço deitado, e pelo Windows com altura de 280.
    let mut pelo_traco = base.clone();
    por_peca(
        &mut pelo_traco,
        &f,
        &[[600.0, 1300.0], [1000.0, 1310.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira é posta");
    let mut windows = Sessao::com_projeto(base.clone());
    windows
        .editar_movel(
            m,
            EdicaoDoMovel::PrateleiraFixa {
                no,
                altura: mm(280.0),
            },
        )
        .expect("o Windows põe a prateleira");
    assert!(receita_de(&pelo_traco, m) == receita_de(windows.projeto(), m));
    assert!(!chapas_do(&pelo_traco, m).is_empty());
    assert!(chapas_do(&pelo_traco, m) == chapas_do(windows.projeto(), m));
    assert!(ferragens_do(&pelo_traco, m) == ferragens_do(windows.projeto(), m));
}

#[test]
fn duas_pecas_cada_uma_so_no_seu_vao() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]); // divisória em 280
    risco(&mut c, &[[550.0, 1300.0], [750.0, 1300.0]]); // prateleira na esquerda: livre 270
    risco(&mut c, &[[900.0, 1400.0], [1200.0, 1400.0]]); // prateleira na direita: livre 370
    let lista = pecas(&c, m);
    // Ordem de x0: prateleira da esquerda, divisória, prateleira da direita.
    assert_eq!(lista.len(), 3);
    assert!(perto(lista[0].x0, 518.0) && perto(lista[0].x1, 798.0));
    assert!(perto(lista[0].livre, 270.0));
    assert!(matches!(lista[0].peca, IdDaPeca::Prateleira { .. }));
    assert!(perto(lista[1].x0, 798.0) && perto(lista[1].x1, 816.0));
    assert!(matches!(lista[1].peca, IdDaPeca::Divisoria { .. }));
    assert_eq!(lista[1].leva.prateleiras + lista[1].leva.divisorias, 2);
    assert!(perto(lista[2].x0, 816.0) && perto(lista[2].x1, 1282.0));
    assert!(perto(lista[2].livre, 370.0));
    assert!(matches!(lista[2].peca, IdDaPeca::Prateleira { .. }));
}

#[test]
fn segunda_divisoria_dentro_da_parte_da_direita_funciona() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]); // divisória em 280
    // Dentro da parte da direita (x 816 a 1282): meio 1102,5, livre 277,5 → 280.
    risco(&mut c, &[[1100.0, 1100.0], [1105.0, 1500.0]]);
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 2);
    assert!(perto(lista[0].x0, 798.0) && perto(lista[0].livre, 280.0));
    assert!(perto(lista[1].x0, 1096.0) && perto(lista[1].livre, 280.0));
    // A primeira leva a divisão de dentro (partes − 1 = 1).
    assert_eq!(lista[0].leva.prateleiras + lista[0].leva.divisorias, 1);
}

#[test]
fn limites_do_vao_ficam_com_a_folga_de_10_mm() {
    // Em x 520: o vão da esquerda fica com 10 mm (o mínimo).
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    risco(&mut c, &[[520.0, 1100.0], [520.0, 1500.0]]);
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].livre, 10.0), "livre {}", lista[0].livre);

    // Em x 1281: 736 = 764 − 18 − 10 (o vão da direita fica com 10 mm).
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    risco(&mut c, &[[1281.0, 1100.0], [1281.0, 1500.0]]);
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].livre, 736.0), "livre {}", lista[0].livre);
}

// ---------- itens 7 (resto), 8, 9, 10, 11, 12 e 13 ----------

#[test]
fn movel_com_gaveteiro_recusa_as_tres_operacoes_com_a_frase_do_windows() {
    let mut c = cena(0.0);
    let m = movel_com_gavetas(&mut c);
    assert_eq!(
        recusa(&mut c, &[[800.0, 300.0], [805.0, 400.0]]),
        MSG_WINDOWS
    );
    assert!(pecas(&c, m).is_empty());
    assert_eq!(
        recusa_corrigir(&mut c, m, IdDaPeca::Prateleira { no: 1 }, 300.0),
        MSG_WINDOWS
    );
    let frase = tirar(&mut c, m, IdDaPeca::Prateleira { no: 1 })
        .expect_err("a retirada devia ser recusada");
    assert_eq!(frase, MSG_WINDOWS);
}

#[test]
fn regulaveis_recusam_a_fixa_com_a_frase_do_editor() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::Prateleiras {
            no: raiz,
            quantidade: 2,
        },
    );
    // Prateleira fixa deitada num vão livre com reguláveis: a frase é a do Windows (a do motor saiu). O projeto
    // fica igual (`recusa`).
    let frase = recusa(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]);
    assert_eq!(
        frase,
        "Este vão tem prateleiras reguláveis. Mude no Axiordos do Windows."
    );
}

#[test]
fn regulaveis_em_pe_nao_recebem_a_frase_do_windows() {
    // Divisória (risco em pé) no mesmo vão com reguláveis: ou põe a peça, ou recusa pela regra de hoje, mas nunca
    // com a frase nova (que é só da prateleira deitada).
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::Prateleiras {
            no: raiz,
            quantidade: 2,
        },
    );
    let antes = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    match por_peca(
        &mut c.projeto,
        &f,
        &[[900.0, 1200.0], [900.0, 1600.0]],
        &mut IdsAleatorios,
    ) {
        Ok(_) => {}
        Err(frase) => {
            assert_ne!(
                frase,
                "Este vão tem prateleiras reguláveis. Mude no Axiordos do Windows."
            );
            assert!(c.projeto == antes, "a recusa mexeu no projeto: {frase}");
        }
    }
}

#[test]
fn pecas_da_face_sao_as_de_cada_movel_como_pecas_do_movel() {
    // Dois nichos na mesma parede (500 a 1300 e 1500 a 2300), uma divisória em cada: `pecas_da_face` devolve os dois
    // móveis na ordem de `moveis_da_face`, cada um com a lista que `pecas_do_movel` daria.
    let mut c = cena(0.0);
    nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Nicho,
        &ret(1500.0, 2300.0, 1000.0, 1700.0),
        &mut IdsAleatorios,
    )
    .expect("o segundo nicho é criado");
    risco(&mut c, &[[900.0, 1200.0], [900.0, 1600.0]]);
    risco(&mut c, &[[2000.0, 1200.0], [2000.0, 1600.0]]);

    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let moveis = moveis_da_face(&c.projeto, &f).expect("os móveis da face");
    let da_face = pecas_da_face(&c.projeto, &f).expect("as peças da face");
    assert_eq!(moveis.len(), 2, "dois móveis: {moveis:?}");
    assert_eq!(da_face.len(), 2);
    for (par, m) in da_face.iter().zip(&moveis) {
        assert_eq!(par.movel, *m);
        assert_eq!(
            par.pecas,
            pecas_do_movel(&c.projeto, &f, m.movel).expect("a lista do móvel")
        );
        assert_eq!(par.pecas.len(), 1, "uma divisória em cada: {par:?}");
    }
}

#[test]
fn prateleira_perto_demais_de_outra_recusa_e_a_12_mm_passa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let primeira = risco(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]).peca; // livre 280: z 1298 a 1316
    let IdDaPeca::Prateleira { no } = primeira else {
        panic!("a primeira peça é prateleira")
    };
    // Meio em 1326: livre 1326 − 1018 − 9 = 299 → 300; a chapa vai de 1318 a 1336, a 2 mm da de cima.
    assert_eq!(
        recusa(&mut c, &[[600.0, 1326.0], [1000.0, 1326.0]]),
        format!(
            "A prateleira nessa posição ficaria a só 2 mm da prateleira fixa do nó {no} (vão livre de 280 mm embaixo dela): o mínimo é 10 mm; mude a posição ou a altura da prateleira."
        )
    );
    // Meio em 1336: livre 1336 − 1018 − 9 = 309 → 310; a chapa vai de 1328 a 1346, a 12 mm da de cima.
    risco(&mut c, &[[600.0, 1336.0], [1000.0, 1336.0]]);
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 2);
    assert!(perto(lista[1].livre, 310.0), "livre {}", lista[1].livre);
    assert!(perto(lista[1].z0, 1328.0), "z0 {}", lista[1].z0);
}

#[test]
fn parede_que_andou_recusa_o_traco() {
    let mut c = cena(0.0);
    nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    mover_linha_y(&mut c.projeto, -75.0, -195.0);
    let antes = c.projeto.clone();
    let frase = match por_peca(
        &mut c.projeto,
        &f,
        &[[600.0, 1300.0], [1000.0, 1310.0]],
        &mut IdsAleatorios,
    ) {
        Err(erro) => erro,
        Ok(_) => panic!("a parede mudou: o traço devia ser recusado"),
    };
    assert_eq!(frase, "Essa parede mudou. Toque nela de novo.");
    assert!(c.projeto == antes, "a recusa mexeu no projeto");
}

#[test]
fn traco_de_exatamente_dois_para_um_em_pe_e_aceito() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    // 100 de largura e 200 de altura: meio (750, 1200), livre 223 → 220.
    risco(&mut c, &[[700.0, 1100.0], [800.0, 1300.0]]);
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].livre, 220.0), "livre {}", lista[0].livre);
}

#[test]
fn com_dois_moveis_no_mesmo_lugar_a_peca_vai_para_o_da_frente() {
    for primeiro_na_frente in [true, false] {
        let mut c = cena(0.0);
        let primeiro = nicho(&mut c);
        let segundo = nicho(&mut c);
        let (frente, tras) = if primeiro_na_frente {
            (primeiro, segundo)
        } else {
            (segundo, primeiro)
        };
        // y cresce para dentro do cômodo: 200 mm a mais é o móvel da frente.
        c.projeto
            .transacao("teste", |tx| {
                tx.alterar(frente, |mv: &mut Movel| mv.posicao.translacao[1] += 200.0)?;
                Ok(())
            })
            .expect("afasta o da frente");
        let posta = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]);
        assert!(
            posta.movel == frente,
            "a peça foi para o de trás (primeiro na frente: {primeiro_na_frente})"
        );
        assert_eq!(pecas(&c, frente).len(), 1);
        assert!(pecas(&c, tras).is_empty());
    }
}

#[test]
fn corrigir_prateleira_grava_a_altura_com_a_espessura() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let p = risco(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]).peca;
    let IdDaPeca::Prateleira { no } = p else {
        panic!("devia ser prateleira");
    };
    corrigir(&mut c, m, p, 300.5).expect("a prateleira é corrigida");
    assert_eq!(
        altura_da_prateleira(&receita_de(&c.projeto, m), no),
        Tamanho::Fixo(mm(318.5))
    );
}

#[test]
fn corrigir_divisoria_grava_a_parte_fixa_e_a_direita_proporcional() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    let IdDaPeca::Divisoria { vao } = d else {
        panic!("devia ser divisória");
    };
    corrigir(&mut c, m, d, 300.0).expect("a divisória é corrigida");
    assert_eq!(
        tamanhos(&partes_do_vao(&receita_de(&c.projeto, m), vao)),
        vec![Tamanho::Fixo(mm(300.0)), Tamanho::Proporcao(1)]
    );
    let lista = pecas(&c, m);
    assert!(perto(lista[0].x0, 818.0) && perto(lista[0].livre, 300.0));
}

#[test]
fn corrigir_com_a_mesma_medida_e_recusado() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    assert_eq!(
        recusa_corrigir(&mut c, m, d, 280.0),
        "Essa medida já é essa."
    );
}

#[test]
fn corrigir_prateleira_abaixo_de_10_mm_recusa_com_a_frase_do_minimo() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let p = risco(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]).peca;
    assert_eq!(
        recusa_corrigir(&mut c, m, p, 5.0),
        "A prateleira deixaria só 5 mm em \"Abaixo\": o mínimo é 10 mm; neste vão o campo \"Abaixo\" vai de 10 mm a 636 mm."
    );
}

#[test]
fn corrigir_com_nan_e_peca_que_nao_existe_recusa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let p = risco(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]).peca;
    assert_eq!(
        recusa_corrigir(&mut c, m, p, f64::NAN),
        "Digite uma medida."
    );
    assert_eq!(
        recusa_corrigir(&mut c, m, IdDaPeca::Prateleira { no: 99_999 }, 300.0),
        "Essa peça não está mais no móvel."
    );
}

#[test]
fn corrigir_prateleira_perto_de_outra_recusa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let a = risco(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]).peca; // livre 280: z 1298 a 1316
    risco(&mut c, &[[600.0, 1625.0], [1000.0, 1625.0]]); // acima: 1625 − 1018 − 9 = 598 → 600, z 1618 a 1636
    let acima = pecas(&c, m)
        .into_iter()
        .find(|p| p.peca != a)
        .expect("a prateleira de cima");
    assert!(perto(acima.livre, 600.0), "livre {}", acima.livre);
    let IdDaPeca::Prateleira { no: no_de_cima } = acima.peca else {
        panic!("a de cima é prateleira")
    };
    // Sobe a de baixo para 575: ela fica com z 1593 a 1611, e a de cima começa em 1618. A folga é
    // 600 − (575 + 18) = 7 mm, e a frase traz o nó da de cima.
    let frase = recusa_corrigir(&mut c, m, a, 575.0);
    assert_eq!(
        frase,
        format!(
            "A prateleira nessa posição ficaria a só 7 mm da prateleira fixa do nó {no_de_cima} \
             (vão livre de 600 mm embaixo dela): o mínimo é 10 mm; mude a posição ou a altura da \
             prateleira."
        )
    );
}

#[test]
fn divisoria_que_deixa_a_direita_estreita_com_prateleira_recusa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    risco(&mut c, &[[900.0, 1400.0], [1200.0, 1400.0]]); // prateleira na direita
    assert_eq!(
        recusa_corrigir(&mut c, m, d, 700.0),
        "Com essa medida um vão ficaria com 46 mm de largura. O mínimo é 50 mm."
    );
}

#[test]
fn divisoria_que_deixa_a_direita_estreita_sem_prateleira_e_aceita() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    corrigir(&mut c, m, d, 700.0).expect("sem prateleira, 700 é aceito");
    assert!(perto(pecas(&c, m)[0].livre, 700.0));
}

#[test]
fn divisoria_externa_que_aperta_a_interna_recusa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let externa = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    // Interna na parte da direita, com 300 livres à esquerda: a direita (466) sobra 148.
    risco(&mut c, &[[1125.0, 1100.0], [1125.0, 1500.0]]);
    assert_eq!(
        recusa_corrigir(&mut c, m, externa, 500.0),
        "Com essa medida as divisões de dentro não cabem."
    );
    // Em 420 a última parte da direita fica com 8 mm.
    assert_eq!(
        recusa_corrigir(&mut c, m, externa, 420.0),
        "Com essa medida um vão ficaria com 8 mm de largura. O mínimo é 10 mm."
    );
}

// ---------- item 10, 11, 12 e 13 ----------

#[test]
fn divisoria_do_windows_em_duas_partes_corrige_e_em_tres_nao_aparece() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: modelo::Sentido::Vertical,
            partes: 2,
        },
    );
    assert_eq!(
        tamanhos(&partes_do_vao(&receita_de(&c.projeto, m), raiz)),
        vec![Tamanho::Proporcao(1), Tamanho::Proporcao(1)]
    );
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].peca, IdDaPeca::Divisoria { vao: raiz });
    corrigir(&mut c, m, IdDaPeca::Divisoria { vao: raiz }, 300.0).expect("a divisória é corrigida");
    assert_eq!(
        tamanhos(&partes_do_vao(&receita_de(&c.projeto, m), raiz)),
        vec![Tamanho::Fixo(mm(300.0)), Tamanho::Proporcao(1)]
    );

    // Em três partes não é divisória da lista: não aparece e não se corrige.
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: modelo::Sentido::Vertical,
            partes: 3,
        },
    );
    assert!(pecas(&c, m).is_empty());
    assert_eq!(
        recusa_corrigir(&mut c, m, IdDaPeca::Divisoria { vao: raiz }, 300.0),
        "Essa peça não está mais no móvel."
    );
}

#[test]
fn tirar_a_prateleira_deixa_a_divisoria_no_lugar() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    let p = risco(&mut c, &[[550.0, 1300.0], [750.0, 1300.0]]).peca;
    tirar(&mut c, m, p).expect("a prateleira é tirada");
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].peca, d);
}

#[test]
fn tirar_a_divisoria_leva_junto_as_prateleiras_como_o_windows() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let base = c.projeto.clone();
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    risco(&mut c, &[[550.0, 1300.0], [750.0, 1300.0]]);
    risco(&mut c, &[[900.0, 1400.0], [1200.0, 1400.0]]);
    let lista = pecas(&c, m);
    assert_eq!(lista[1].peca, d);
    assert_eq!(lista[1].leva.prateleiras + lista[1].leva.divisorias, 2);
    tirar(&mut c, m, d).expect("a divisória é tirada com o que há dentro");
    assert!(pecas(&c, m).is_empty());
    assert!(raiz_livre_e_vazia(&receita_de(&c.projeto, m)));

    // O Windows: divide, põe uma prateleira em cada parte e junta o vão.
    let raiz = no_raiz(&base, m);
    let mut s = Sessao::com_projeto(base.clone());
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVaoEm {
            no: raiz,
            sentido: modelo::Sentido::Vertical,
            parte_fixa: mm(280.0),
        },
    )
    .expect("o Windows divide");
    let partes = partes_do_vao(&receita_de(s.projeto(), m), raiz);
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: partes[0].0,
            altura: mm(270.0),
        },
    )
    .expect("prateleira da esquerda");
    s.editar_movel(
        m,
        EdicaoDoMovel::PrateleiraFixa {
            no: partes[1].0,
            altura: mm(370.0),
        },
    )
    .expect("prateleira da direita");
    s.editar_movel(m, EdicaoDoMovel::JuntarVao { no: raiz })
        .expect("o Windows junta o vão");
    assert!(receita_de(&c.projeto, m) == receita_de(s.projeto(), m));
}

#[test]
fn desfazer_a_correcao_e_a_retirada_devolve_o_projeto_igual() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    let p = risco(&mut c, &[[550.0, 1300.0], [750.0, 1300.0]]).peca;
    let antes = c.projeto.clone();
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (_, registro) =
        corrigir_peca(&mut c.projeto, &f, m, d, 300.0, &mut IdsAleatorios).expect("a correção");
    c.projeto
        .aplicar(&registro.inverso())
        .expect("o desfazer aplica");
    assert!(c.projeto == antes, "desfazer a correção não voltou");
    let (_, registro) =
        tirar_peca(&mut c.projeto, &f, m, p, &mut IdsAleatorios).expect("a retirada");
    c.projeto
        .aplicar(&registro.inverso())
        .expect("o desfazer aplica");
    assert!(c.projeto == antes, "desfazer a retirada não voltou");
}

#[test]
fn sala_girada_30_graus_da_as_mesmas_medidas_na_face() {
    let mut p = sala_girada(Sentido::OesteLeste, LadoReferencia::Centro, 30.0, false);
    let parede = p.paredes[3];
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, pt(2000.0, 50.0, 30.0))
        .expect("o toque acha uma face");
    let f = face(&p.projeto, p.nivel, &alvo).expect("a face existe");
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Nicho,
        &ret(500.0, 1300.0, 1000.0, 1700.0),
        &mut IdsAleatorios,
    )
    .expect("o nicho é criado");
    let m = criado.movel;
    por_peca(
        &mut p.projeto,
        &f,
        &[[800.0, 1100.0], [805.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    let lista = pecas_do_movel(&p.projeto, &f, m).expect("a lista de peças");
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].x0, 798.0) && perto(lista[0].x1, 816.0));
    assert!(perto(lista[0].z0, 1018.0) && perto(lista[0].z1, 1682.0));
    assert!(perto(lista[0].livre, 280.0), "livre {}", lista[0].livre);
}

// ---------- ajustes da revisão (contrato D) ----------

/// Divide o vão `no` no Windows, na horizontal, em duas partes.
fn dividir_na_horizontal(c: &mut Cena, movel: Id<Movel>, no: u32) {
    editar(
        c,
        movel,
        EdicaoDoMovel::DividirVao {
            no,
            sentido: modelo::Sentido::Horizontal,
            partes: 2,
        },
    );
}

/// Os nós das duas partes da divisória `d`.
fn partes_da_divisoria(c: &Cena, m: Id<Movel>, d: IdDaPeca) -> Vec<u32> {
    let IdDaPeca::Divisoria { vao } = d else {
        panic!("a peça é divisória")
    };
    partes_do_vao(&receita_de(&c.projeto, m), vao)
        .into_iter()
        .map(|(no, _)| no)
        .collect()
}

#[test]
fn divisoria_com_a_esquerda_dividida_na_horizontal_pede_50_mm() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca; // esquerda com 280
    let esquerda = partes_da_divisoria(&c, m, d)[0];
    dividir_na_horizontal(&mut c, m, esquerda);
    assert_eq!(
        recusa_corrigir(&mut c, m, d, 10.0),
        "Com essa medida um vão ficaria com 10 mm de largura. O mínimo é 50 mm."
    );
    assert_eq!(
        recusa_corrigir(&mut c, m, d, 49.0),
        "Com essa medida um vão ficaria com 49 mm de largura. O mínimo é 50 mm."
    );
    corrigir(&mut c, m, d, 50.0).expect("50 mm passa");
    assert!(perto(pecas(&c, m)[0].livre, 50.0));
}

#[test]
fn divisoria_com_a_direita_dividida_na_horizontal_pede_50_mm() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    let direita = partes_da_divisoria(&c, m, d)[1];
    dividir_na_horizontal(&mut c, m, direita);
    // 764 − 18 − 730 = 16 mm na parte da direita.
    assert_eq!(
        recusa_corrigir(&mut c, m, d, 730.0),
        "Com essa medida um vão ficaria com 16 mm de largura. O mínimo é 50 mm."
    );
    corrigir(&mut c, m, d, 680.0).expect("com 66 mm na direita, passa");
}

/// Põe uma porta que cobre o vão `cobre`, do lado `lado`, pelo Windows.
fn porta_no_vao(c: &mut Cena, movel: Id<Movel>, cobre: u32, lado: LadoPorta) {
    editar(
        c,
        movel,
        EdicaoDoMovel::AdicionarFrente {
            cobre: vec![cobre],
            tipo: TipoFrente::Porta { lado },
            dobradica: None,
            puxador: None,
        },
    );
}

#[test]
fn divisoria_com_porta_em_cada_parte_faz_sair_uma_frente() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    let IdDaPeca::Divisoria { vao: raiz } = d else {
        panic!("a peça é divisória")
    };
    let partes = partes_da_divisoria(&c, m, d);
    porta_no_vao(&mut c, m, partes[0], LadoPorta::Esquerda);
    porta_no_vao(&mut c, m, partes[1], LadoPorta::Direita);
    assert_eq!(pecas(&c, m)[0].leva.portas, 1);
    tirar(&mut c, m, d).expect("o Windows junta o vão");
    let r = receita_de(&c.projeto, m);
    assert_eq!(r.trechos[0].frentes.len(), 1);
    assert_eq!(r.trechos[0].frentes[0].cobre, vec![raiz]);
}

#[test]
fn divisoria_com_porta_so_de_um_lado_ou_sem_porta_nao_faz_sair_frente() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca;
    let IdDaPeca::Divisoria { vao: raiz } = d else {
        panic!("a peça é divisória")
    };
    assert_eq!(pecas(&c, m)[0].leva.portas, 0, "sem porta");
    let partes = partes_da_divisoria(&c, m, d);
    porta_no_vao(&mut c, m, partes[0], LadoPorta::Esquerda);
    assert_eq!(pecas(&c, m)[0].leva.portas, 0, "porta só de um lado");
    tirar(&mut c, m, d).expect("o Windows junta o vão");
    let r = receita_de(&c.projeto, m);
    assert_eq!(r.trechos[0].frentes.len(), 1);
    assert_eq!(r.trechos[0].frentes[0].cobre, vec![raiz]);
}

/// Nicho de 800 com divisória em livre 500 (x 1027), e a caixa depois encolhida para 500 de
/// largura: o vão da direita fica com 464 e a parte da esquerda não cabe mais.
fn nicho_com_divisoria_que_nao_cabe(c: &mut Cena) -> (Id<Movel>, IdDaPeca) {
    let m = nicho(c);
    let d = risco(c, &[[1027.0, 1100.0], [1027.0, 1500.0]]).peca;
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    corrigir_movel(
        &mut c.projeto,
        &f,
        m,
        &MudancaDoMovel {
            distancia: None,
            largura: Some(500.0),
            altura: None,
            base: None,
            profundidade: None,
        },
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("a caixa encolhe");
    (m, d)
}

#[test]
fn divisoria_que_nao_cabe_mais_continua_na_lista_e_se_corrige() {
    let mut c = cena(0.0);
    let (m, d) = nicho_com_divisoria_que_nao_cabe(&mut c);
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(perto(lista[0].livre, 500.0), "livre {}", lista[0].livre);
    corrigir(&mut c, m, d, 200.0).expect("200 cabe: esquerda 200, direita 464 − 18 − 200 = 246");
    let IdDaPeca::Divisoria { vao: raiz } = d else {
        panic!("a peça é divisória")
    };
    assert_eq!(
        tamanhos(&partes_do_vao(&receita_de(&c.projeto, m), raiz)),
        vec![Tamanho::Fixo(mm(200.0)), Tamanho::Proporcao(1)]
    );
}

#[test]
fn divisoria_que_nao_cabe_mais_tambem_se_tira() {
    let mut c = cena(0.0);
    let (m, d) = nicho_com_divisoria_que_nao_cabe(&mut c);
    tirar(&mut c, m, d).expect("tira a divisória");
    assert!(pecas(&c, m).is_empty());
}

#[test]
fn divisoria_que_nao_cabe_com_a_esquerda_proporcional_fica_na_lista_com_livre_zero() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[800.0, 1100.0], [805.0, 1500.0]]).peca; // livre 280
    let IdDaPeca::Divisoria { vao: raiz } = d else {
        panic!("a peça é divisória")
    };
    let partes = partes_do_vao(&receita_de(&c.projeto, m), raiz);
    let (esquerda, direita) = (partes[0].0, partes[1].0);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::TamanhoDaParte {
            no: esquerda,
            tamanho: Tamanho::Proporcao(1),
        },
    );
    editar(
        &mut c,
        m,
        EdicaoDoMovel::TamanhoDaParte {
            no: direita,
            tamanho: Tamanho::Fixo(mm(500.0)),
        },
    );
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    corrigir_movel(
        &mut c.projeto,
        &f,
        m,
        &MudancaDoMovel {
            distancia: None,
            largura: Some(500.0),
            altura: None,
            base: None,
            profundidade: None,
        },
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("a caixa encolhe");
    // Vão de 464: a direita fixa de 500 não cabe, e a esquerda proporcional não tem espaço.
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1, "a divisória continua na lista");
    assert_eq!(lista[0].peca, d);
    assert!(perto(lista[0].livre, 0.0), "livre {}", lista[0].livre);
    let antes_da_correcao = c.projeto.clone();
    corrigir(&mut c, m, d, 200.0).expect("200 cabe: esquerda 200, direita 464 − 18 − 200 = 246");
    assert_eq!(
        tamanhos(&partes_do_vao(&receita_de(&c.projeto, m), raiz)),
        vec![Tamanho::Fixo(mm(200.0)), Tamanho::Proporcao(1)]
    );
    // Noutra cópia, a mesma divisória sem medida se tira.
    c.projeto = antes_da_correcao;
    tirar(&mut c, m, d).expect("tira a divisória");
    assert!(pecas(&c, m).is_empty());
}

#[test]
fn divisoria_fixa_que_nao_cabe_com_prateleira_na_direita_recusa_o_vao_de_46_mm() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let d = risco(&mut c, &[[1027.0, 1100.0], [1027.0, 1500.0]]).peca; // livre 500
    risco(&mut c, &[[1100.0, 1400.0], [1200.0, 1410.0]]); // prateleira na direita: livre 380
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    corrigir_movel(
        &mut c.projeto,
        &f,
        m,
        &MudancaDoMovel {
            distancia: None,
            largura: Some(500.0),
            altura: None,
            base: None,
            profundidade: None,
        },
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("a caixa encolhe");
    // 464 − 18 − 400 = 46 mm no vão da direita, que tem prateleira: abaixo de 50 mm.
    assert_eq!(
        recusa_corrigir(&mut c, m, d, 400.0),
        "Com essa medida um vão ficaria com 46 mm de largura. O mínimo é 50 mm."
    );
}

#[test]
fn risco_em_pe_em_vao_com_regulaveis_e_igual_ao_windows() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::Prateleiras {
            no: raiz,
            quantidade: 2,
        },
    );
    let base = c.projeto.clone();
    // Meio em 802,5: livre 802,5 − 518 − 9 = 275,5 → 280. As reguláveis ficam na parte da esquerda.
    let peca = risco(&mut c, &[[802.5, 1100.0], [802.5, 1500.0]]).peca;
    assert_eq!(peca, IdDaPeca::Divisoria { vao: raiz });
    let mut windows = Sessao::com_projeto(base);
    windows
        .editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: raiz,
                sentido: modelo::Sentido::Vertical,
                parte_fixa: mm(280.0),
            },
        )
        .expect("o Windows divide");
    assert!(receita_de(&c.projeto, m) == receita_de(windows.projeto(), m));
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].leva.prateleiras + lista[0].leva.divisorias, 2);
}

#[test]
fn risco_dentro_do_nicho_vai_para_o_nicho_e_nao_para_o_l_que_o_envolve() {
    // O L com o trecho B de 2000 mm (caixa, sem os pés): o retângulo dele vai a cerca de 2100 de
    // altura, mas em cima do trecho A não há chapa. O nicho de 600 x 400 fica por cima de A, longe
    // de B (B está na distância 1440 a 2000).
    let mut c = cena(0.0);
    let l = balcao_em_l(&mut c);
    c.projeto
        .transacao("subir o trecho B", |tx| {
            tx.alterar(l, |m: &mut Movel| {
                let receita = m.receita.as_mut().expect("o L tem receita");
                receita.trechos[1].caixa.altura = mm(2000.0);
            })?;
            Ok(())
        })
        .expect("o trecho B sobe");
    recalcular_movel(&mut c.projeto, l, &mut IdsAleatorios).expect("recalcula o L");
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Nicho,
        &ret(500.0, 1100.0, 1300.0, 1700.0),
        &mut IdsAleatorios,
    )
    .expect("o nicho é criado");
    let nicho = criado.movel;

    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let faces = moveis_da_face(&c.projeto, &f).expect("a face");
    let do_l = faces
        .iter()
        .find(|m| m.movel == l)
        .expect("o L está na face");
    let do_nicho = faces
        .iter()
        .find(|m| m.movel == nicho)
        .expect("o nicho está na face");
    assert!(
        do_l.altura > 2000.0,
        "o L devia ficar alto: {}",
        do_l.altura
    );
    let fim_l = do_l.distancia + do_l.largura;
    let fim_nicho = do_nicho.distancia + do_nicho.largura;
    assert!(
        do_l.distancia <= do_nicho.distancia && fim_nicho <= fim_l,
        "o retângulo do L não contém o do nicho na largura"
    );
    assert!(
        do_l.base <= do_nicho.base && do_nicho.base + do_nicho.altura <= do_l.base + do_l.altura,
        "o retângulo do L não contém o do nicho na altura"
    );
    assert!(
        do_l.afastamento + do_l.profundidade > do_nicho.afastamento + do_nicho.profundidade,
        "o L não é mais fundo que o nicho: o teste não provaria nada"
    );

    // Em pé no meio do nicho (x 800, z 1500): a peça vai para o nicho, não para o L que o envolve.
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (posta, _) = por_peca(
        &mut c.projeto,
        &f,
        &[[800.0, 1350.0], [800.0, 1650.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta no nicho");
    assert_eq!(posta.movel, nicho, "a peça devia ir para o nicho");
    assert!(matches!(posta.peca, IdDaPeca::Divisoria { .. }));
    assert_eq!(pecas(&c, nicho).len(), 1);
}

/// A peça de frente: as peças e os contornos de dentro do móvel na face de frente da parede de baixo.
fn na_face_de(c: &Cena, movel: Id<Movel>) -> PecasNaFace {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    pecas_da_face(&c.projeto, &f)
        .expect("as peças da face")
        .into_iter()
        .find(|p| p.movel.movel == movel)
        .expect("o móvel está nesta face")
}

/// Se o contorno cai no retângulo do móvel (folga de 0,5 mm).
fn dentro_do_movel(p: &PecasNaFace, k: &ContornoDeDentro) -> bool {
    let m = &p.movel;
    k.x0 >= m.distancia - 0.5
        && k.x1 <= m.distancia + m.largura + 0.5
        && k.z0 >= m.base - 0.5
        && k.z1 <= m.base + m.altura + 0.5
}

/// Põe uma frente de tipo `tipo` no vão `cobre` do móvel.
fn frente(c: &mut Cena, movel: Id<Movel>, cobre: u32, tipo: TipoFrente) {
    editar(
        c,
        movel,
        EdicaoDoMovel::AdicionarFrente {
            cobre: vec![cobre],
            tipo,
            dobradica: None,
            puxador: None,
        },
    );
}

#[test]
fn nicho_com_duas_regulaveis_so_as_leva_em_outras() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::Prateleiras {
            no: raiz,
            quantidade: 2,
        },
    );
    let p = na_face_de(&c, m);
    assert!(p.pecas.is_empty());
    assert_eq!(p.outras.len(), 2, "as duas reguláveis");
    assert!(p.outras.iter().all(|k| dentro_do_movel(&p, k)));
}

/// Um balcão de fábrica: a receita do editor (`PontoDePartida::Balcao`, como em `corrigir.rs`) no móvel
/// `TipoDeMovel::Base` da medida de `na_face.rs`, na parede de baixo. Nasce com 1 regulável.
fn balcao_de_fabrica(c: &mut Cena) -> Id<Movel> {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    let do_editor = s
        .inserir_movel_de_partida(&pedido_de_partida(PontoDePartida::Balcao), &catalogo())
        .expect("o editor insere o balcão");
    let receita = s
        .projeto()
        .obter(do_editor)
        .and_then(|m| m.receita.clone())
        .expect("o balcão do editor tem receita");
    c.projeto = s.projeto().clone();
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    let id = criado.movel;
    c.projeto
        .transacao("receita do balcão de fábrica", |tx| {
            tx.alterar(id, |m: &mut Movel| m.receita = Some(receita))?;
            Ok(())
        })
        .expect("troca de receita");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
    id
}

/// O balcão de fábrica nasce com 1 regulável: sem peça listada, ela é um contorno de `outras`, mais largo que alto e
/// dentro do móvel.
#[test]
fn balcao_de_fabrica_com_uma_regulavel_so_a_leva_em_outras() {
    let mut c = cena(0.0);
    let m = balcao_de_fabrica(&mut c);
    let p = na_face_de(&c, m);
    assert!(p.pecas.is_empty());
    assert_eq!(p.outras.len(), 1, "a regulável: {:?}", p.outras);
    let k = p.outras[0];
    assert!(k.x1 - k.x0 > k.z1 - k.z0, "mais largo que alto: {k:?}");
    assert!(dentro_do_movel(&p, &k), "dentro do móvel: {k:?}");
}

/// A divisão horizontal de um nicho (no da raiz) é um só contorno de `outras`, mais largo que alto, com a espessura da
/// chapa (18 mm) e a altura no meio do vão: o vão vai de z 1018 a 1682 (ver o comentário do topo), meio em 1350.
#[test]
fn divisao_horizontal_vai_para_outras_como_um_contorno_no_meio_do_vao() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    dividir_na_horizontal(&mut c, m, raiz);
    let p = na_face_de(&c, m);
    assert!(p.pecas.is_empty());
    assert_eq!(p.outras.len(), 1, "{:?}", p.outras);
    let k = p.outras[0];
    assert!(k.x1 - k.x0 > k.z1 - k.z0, "mais largo que alto: {k:?}");
    assert!(
        (k.z1 - k.z0 - 18.0).abs() <= 0.5,
        "espessura {}",
        k.z1 - k.z0
    );
    let meio = (k.z0 + k.z1) / 2.0;
    assert!((meio - 1350.0).abs() <= 0.5, "meio do vão {meio}");
}

#[test]
fn divisoria_posta_esta_em_pecas_com_cabe_e_fora_de_outras() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    risco(&mut c, &[[900.0, 1100.0], [900.0, 1500.0]]);
    let p = na_face_de(&c, m);
    assert_eq!(p.pecas.len(), 1);
    assert!(p.pecas[0].cabe);
    assert!(p.pecas[0].leva.nada(), "divisória vazia não leva nada");
    assert!(p.outras.is_empty());
}

#[test]
fn vao_em_tres_partes_e_divisao_horizontal_vao_para_outras() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    editar(
        &mut c,
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: modelo::Sentido::Vertical,
            partes: 3,
        },
    );
    let p = na_face_de(&c, m);
    assert!(p.pecas.is_empty(), "três partes não têm divisória listada");
    assert_eq!(p.outras.len(), 2, "as duas divisórias de dentro");
    assert!(p.outras.iter().all(|k| dentro_do_movel(&p, k)));

    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let raiz = no_raiz(&c.projeto, m);
    dividir_na_horizontal(&mut c, m, raiz);
    let p = na_face_de(&c, m);
    assert!(
        !p.outras.is_empty(),
        "a divisória horizontal vai para outras"
    );
    assert!(p.outras.iter().all(|k| dentro_do_movel(&p, k)));
}

#[test]
fn balcao_em_l_sem_pecas_listadas_tem_contornos_dentro_do_retangulo() {
    let mut c = cena(0.0);
    let m = balcao_em_l(&mut c);
    let p = na_face_de(&c, m);
    assert!(p.pecas.is_empty());
    assert!(!p.outras.is_empty());
    // Hoje saem 4 contornos, e cada um é a chapa de uma divisória ou prateleira do L, conferida chapa por chapa:
    // 3 `PrateleiraRegulavel` (884, 558 e 962 mm de comprimento) e 1 `Divisoria` (684 mm, de z 118 a 802).
    assert_eq!(p.outras.len(), 4, "{:?}", p.outras);
    assert!(p.outras.iter().all(|k| dentro_do_movel(&p, k)));
    // A caixa do trecho A, o que encosta na parede. Conta à mão, em mm: o móvel vai de 500 a 2000 (distância
    // 500, do `comum`, e largura 1500), de 0 a 820, com pés de 100 e chapa de 18. Laterais: de 500 a 518 e de
    // 1982 a 2000 (2000 menos 18), de 100 a 820 (820 menos 100 de pé, o comprimento de 720). Base: de 518 a
    // 1982 (1500 menos 2 vezes 18, de 1464), de 100 a 118. Travessa: de 518 a 1982, de 802 a 820 (820 menos 18).
    assert!(
        chapa_em(&p, false, 500.0, 518.0, 100.0, 820.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 1982.0, 2000.0, 100.0, 820.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 518.0, 1982.0, 100.0, 118.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 518.0, 1982.0, 802.0, 820.0),
        "{:?}",
        p.caixa
    );
}

#[test]
fn divisoria_que_nao_cabe_fica_sem_cabe_e_fora_de_outras() {
    let mut c = cena(0.0);
    let (m, _d) = nicho_com_divisoria_que_nao_cabe(&mut c);
    let p = na_face_de(&c, m);
    assert_eq!(p.pecas.len(), 1);
    assert!(!p.pecas[0].cabe);
    assert!(p.outras.is_empty());
}

#[test]
fn prateleira_fixa_mais_alta_que_o_vao_nao_cabe() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let p_posta = risco(&mut c, &[[600.0, 1300.0], [1000.0, 1310.0]]).peca;
    assert!(matches!(p_posta, IdDaPeca::Prateleira { .. }));
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    corrigir_movel(
        &mut c.projeto,
        &f,
        m,
        &MudancaDoMovel {
            distancia: None,
            largura: None,
            altura: Some(250.0),
            base: None,
            profundidade: None,
        },
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("a caixa fica mais baixa");
    let lista = pecas(&c, m);
    assert_eq!(lista.len(), 1);
    assert!(!lista[0].cabe);
}

#[test]
fn leva_junto_soma_prateleiras_e_divisorias_de_dentro() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let IdDaPeca::Divisoria { vao: raiz } = risco(&mut c, &[[900.0, 1100.0], [900.0, 1500.0]]).peca
    else {
        panic!("a peça é divisória")
    };
    let partes = partes_do_vao(&receita_de(&c.projeto, m), raiz);
    let esq = partes[0].0;
    editar(
        &mut c,
        m,
        EdicaoDoMovel::Prateleiras {
            no: esq,
            quantidade: 3,
        },
    );
    risco(&mut c, &[[950.0, 1300.0], [1250.0, 1310.0]]);
    risco(&mut c, &[[950.0, 1500.0], [1250.0, 1510.0]]);
    risco(&mut c, &[[1100.0, 1100.0], [1100.0, 1200.0]]);
    let leva = pecas(&c, m)
        .into_iter()
        .find(|p| p.peca == IdDaPeca::Divisoria { vao: raiz })
        .expect("a divisória")
        .leva;
    assert_eq!(leva.prateleiras, 5, "3 reguláveis e 2 fixas");
    assert_eq!(leva.divisorias, 1, "a divisória de dentro da direita");
    assert!(!leva.nada());
}

#[test]
fn leva_junto_conta_pares_de_portas_e_frente_fixa_e_nao_conta_aberto() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let IdDaPeca::Divisoria { vao: raiz } = risco(&mut c, &[[900.0, 1100.0], [900.0, 1500.0]]).peca
    else {
        panic!("a peça é divisória")
    };
    let partes = partes_do_vao(&receita_de(&c.projeto, m), raiz);
    let (esq, dir) = (partes[0].0, partes[1].0);
    porta_no_vao(&mut c, m, esq, LadoPorta::Esquerda);
    frente(&mut c, m, dir, TipoFrente::ParDePortas);
    frente(&mut c, m, dir, TipoFrente::Fixa);
    frente(&mut c, m, dir, TipoFrente::Aberto);
    let leva = pecas(&c, m)
        .into_iter()
        .find(|p| p.peca == IdDaPeca::Divisoria { vao: raiz })
        .expect("a divisória")
        .leva;
    assert_eq!(leva.portas, 2, "o par que sai; a porta da esquerda fica");
    assert_eq!(leva.frentes_fixas, 1);
    assert_eq!(leva.prateleiras + leva.divisorias, 0);
}

/// Se a caixa tem uma chapa com esses quatro lados (0,001 mm) e essa marca de rodapé.
fn chapa_em(p: &PecasNaFace, de_frente: bool, x0: f64, x1: f64, z0: f64, z1: f64) -> bool {
    p.caixa.iter().any(|k| {
        let r = k.contorno;
        k.de_frente == de_frente
            && perto(r.x0, x0)
            && perto(r.x1, x1)
            && perto(r.z0, z0)
            && perto(r.z1, z1)
    })
}

/// Defeito: a divisória e a prateleira precisam encostar nas chapas da caixa (como na 3D). Com a
/// caixa vazia, as pontas da divisória (z 1018 e 1682) e da prateleira (x 518 e 888) não batem.
#[test]
fn divisoria_e_prateleira_encostam_nas_chapas_da_caixa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    por_peca(
        &mut c.projeto,
        &f,
        &[[900.0, 1100.0], [900.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    por_peca(
        &mut c.projeto,
        &f,
        &[[560.0, 1350.0], [820.0, 1350.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira é posta");
    let p = na_face_de(&c, m);
    let d = p
        .pecas
        .iter()
        .find(|q| matches!(q.peca, IdDaPeca::Divisoria { .. }))
        .expect("a divisória");
    let pr = p
        .pecas
        .iter()
        .find(|q| matches!(q.peca, IdDaPeca::Prateleira { .. }))
        .expect("a prateleira");
    let igual = |a: f64, b: f64| (a - b).abs() <= 0.01;
    let cobre_x = |k: &ContornoDeDentro, x0: f64, x1: f64| k.x0 <= x0 + 0.01 && k.x1 >= x1 - 0.01;
    let cobre_z = |k: &ContornoDeDentro, z0: f64, z1: f64| k.z0 <= z0 + 0.01 && k.z1 >= z1 - 0.01;
    let caixa: Vec<ContornoDeDentro> = p.caixa.iter().map(|k| k.contorno).collect();
    assert!(
        caixa
            .iter()
            .any(|k| igual(k.z0, d.z1) && cobre_x(k, d.x0, d.x1)),
        "a ponta de cima da divisória não encosta numa chapa da caixa: {caixa:?}"
    );
    assert!(
        caixa
            .iter()
            .any(|k| igual(k.z1, d.z0) && cobre_x(k, d.x0, d.x1)),
        "a ponta de baixo da divisória não encosta numa chapa da caixa: {caixa:?}"
    );
    assert!(
        caixa
            .iter()
            .any(|k| igual(k.x1, pr.x0) && cobre_z(k, pr.z0, pr.z1)),
        "a ponta da esquerda da prateleira não encosta numa lateral: {caixa:?}"
    );
    assert!(
        igual(d.x0, pr.x1),
        "a ponta da direita da prateleira não encosta na divisória: {caixa:?}"
    );
}

/// O nicho: duas laterais, base e tampo; nenhum rodapé.
#[test]
fn nicho_tem_laterais_base_e_tampo_na_caixa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let p = na_face_de(&c, m);
    assert_eq!(p.caixa.len(), 4, "{:?}", p.caixa);
    assert!(p.caixa.iter().all(|k| !k.de_frente));
    assert!(chapa_em(&p, false, 500.0, 518.0, 1000.0, 1700.0));
    assert!(chapa_em(&p, false, 1282.0, 1300.0, 1000.0, 1700.0));
    assert!(chapa_em(&p, false, 518.0, 1282.0, 1000.0, 1018.0));
    assert!(chapa_em(&p, false, 518.0, 1282.0, 1682.0, 1700.0));
}

/// O balcão: rodapé primeiro; duas laterais; base; e uma só travessa (as duas têm a mesma projeção).
#[test]
fn balcao_tem_rodape_laterais_base_e_uma_travessa_na_caixa() {
    let mut c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    let p = na_face_de(&c, criado.movel);
    assert_eq!(p.caixa.len(), 5, "{:?}", p.caixa);
    assert!(
        p.caixa[0].de_frente,
        "a chapa de frente vem primeiro: {:?}",
        p.caixa
    );
    assert!(chapa_em(&p, true, 500.0, 1300.0, 0.0, 100.0));
    assert!(chapa_em(&p, false, 500.0, 518.0, 100.0, 870.0));
    assert!(chapa_em(&p, false, 1282.0, 1300.0, 100.0, 870.0));
    assert!(chapa_em(&p, false, 518.0, 1282.0, 100.0, 118.0));
    assert!(chapa_em(&p, false, 518.0, 1282.0, 852.0, 870.0));
}

/// O balcão em L: toda chapa da caixa cai no retângulo do móvel e, fora o rodapé, é vista de topo
/// (o lado menor até 18,5 mm). A lateral do braço perpendicular fica de fora.
#[test]
fn balcao_em_l_so_tem_chapa_vista_de_topo_dentro_do_retangulo() {
    let mut c = cena(0.0);
    let m = balcao_em_l(&mut c);
    let p = na_face_de(&c, m);
    assert!(!p.caixa.is_empty(), "o L tem caixa");
    for k in &p.caixa {
        assert!(dentro_do_movel(&p, &k.contorno), "{k:?} sai do móvel");
        if !k.de_frente {
            let lado = (k.contorno.x1 - k.contorno.x0).min(k.contorno.z1 - k.contorno.z0);
            assert!(lado <= 18.5 + 1e-9, "{k:?} não é vista de topo");
        }
    }
}

/// Um material de chapa de `espessura` mm no projeto da cena (o ajuste do Windows troca por ele).
fn material_de(c: &mut Cena, codigo: &str, espessura: i32) -> Id<modelo::Material> {
    let (id, _) = c
        .projeto
        .transacao("material", |tx| {
            Ok(tx.inserir(comum::chapa(codigo, codigo, espessura, false)))
        })
        .expect("o material");
    id
}

/// O ajuste do Windows: as chapas do móvel com um dos `papeis` passam a ser do material `mat`, e o
/// móvel é recalculado.
fn ajustar_material(
    c: &mut Cena,
    movel: Id<Movel>,
    papeis: &[modelo::Papel],
    mat: Id<modelo::Material>,
) {
    let alvos: Vec<modelo::Chave> = c
        .projeto
        .chapas_do_movel(movel)
        .filter(|(_, ch)| papeis.contains(&ch.papel))
        .filter_map(|(_, ch)| ch.chave().cloned())
        .collect();
    c.projeto
        .transacao("ajuste do Windows", |tx| {
            tx.alterar(movel, |m: &mut Movel| {
                for chave in &alvos {
                    m.ajustes.push(modelo::Ajuste {
                        alvo: modelo::Alvo::Chapa(chave.clone()),
                        mudanca: modelo::Mudanca::Material(mat),
                    });
                }
            })?;
            Ok(())
        })
        .expect("o ajuste");
    recalcular_movel(&mut c.projeto, movel, &mut IdsAleatorios).expect("recalcula");
}

/// Defeito da revisão: com o tampo e a divisória em 25 mm (ajuste do Windows), o tampo sobe a 1707 e
/// passa do retângulo do móvel (1700). Tem de entrar na caixa inteiro, de z 1682 a 1707, e a ponta de
/// cima da divisória (z 1682) encosta nele. Conta à mão: o vão de cima acaba em 1682 (1700 menos 18
/// do tampo de 18), e o tampo de 25 mm vai de 1682 a 1707. Com ajuste o móvel não é simples, então a
/// divisória vem em `outras` (não em `pecas`), e é pelo contorno dela em `outras` que a tela a desenha.
#[test]
fn chapa_ajustada_que_passa_do_movel_entra_inteira_na_caixa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    por_peca(
        &mut c.projeto,
        &f,
        &[[900.0, 1100.0], [900.0, 1500.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    let mat = material_de(&mut c, "MDF-25", 25);
    ajustar_material(
        &mut c,
        m,
        &[modelo::Papel::Tampo, modelo::Papel::Divisoria],
        mat,
    );
    let p = na_face_de(&c, m);
    assert!(
        chapa_em(&p, false, 518.0, 1282.0, 1682.0, 1707.0),
        "o tampo de 25 mm entra inteiro: {:?}",
        p.caixa
    );
    let div = p
        .outras
        .iter()
        .find(|k| k.x0 < 900.0 && k.x1 > 900.0 && k.z0 < 1100.0 && k.z1 > 1600.0)
        .expect("a divisória, em outras");
    assert!(
        perto(div.z1, 1682.0),
        "a ponta de cima da divisória, z {}",
        div.z1
    );
    assert!(
        p.caixa
            .iter()
            .any(|k| (k.contorno.z0 - div.z1).abs() <= 0.01
                && k.contorno.x0 <= div.x0
                && k.contorno.x1 >= div.x1),
        "a ponta de cima da divisória (z {}) encosta no tampo: {:?}",
        div.z1,
        p.caixa
    );
}

/// Outro caso da revisão: a lateral direita com +20 mm no comprimento passa de z 1700 e entra na caixa
/// inteira, de z 1000 a 1720 (o comprimento cresce para cima, a partir da base em 1000).
#[test]
fn lateral_mais_comprida_que_o_movel_entra_na_caixa() {
    let mut c = cena(0.0);
    let m = nicho(&mut c);
    let chave = c
        .projeto
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == modelo::Papel::LateralDireita)
        .and_then(|(_, ch)| ch.chave().cloned())
        .expect("a lateral direita tem chave");
    c.projeto
        .transacao("lateral de 20 a mais", |tx| {
            tx.alterar(m, |mv: &mut Movel| {
                mv.ajustes.push(modelo::Ajuste {
                    alvo: modelo::Alvo::Chapa(chave.clone()),
                    mudanca: modelo::Mudanca::Medida {
                        campo: modelo::Campo::Comprimento,
                        valor: modelo::Valor::Somar(mm(20.0)),
                    },
                });
            })?;
            Ok(())
        })
        .expect("o ajuste");
    recalcular_movel(&mut c.projeto, m, &mut IdsAleatorios).expect("recalcula");
    let p = na_face_de(&c, m);
    assert!(
        chapa_em(&p, false, 1282.0, 1300.0, 1000.0, 1720.0),
        "a lateral de 20 a mais entra inteira: {:?}",
        p.caixa
    );
}

/// Balcão com tamponamento dos dois lados (como `tests/na_face.rs`): a caixa vai de 500 a 1300, e cada
/// tamponamento tem 18 mm. Conta à mão: a medida do móvel é 482 a 1318 (500 menos 18, e 1300 mais 18).
/// Cada tamponamento fica por fora da lateral, de 0 a 870 (o da lateral vai de 100, e o tamponamento
/// cobre o rodapé também): um de 482 a 500 e outro de 1300 a 1318.
#[test]
fn balcao_com_tamponamento_dos_dois_lados_tem_as_duas_chapas() {
    let mut c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    let id = criado.movel;
    let mut s = Sessao::com_projeto(c.projeto.clone());
    s.alternar_tamponamento(id, 0, modelo::LadoDoTamponamento::Esquerdo)
        .expect("tamponamento esquerdo");
    s.alternar_tamponamento(id, 0, modelo::LadoDoTamponamento::Direito)
        .expect("tamponamento direito");
    c.projeto = s.projeto().clone();
    let p = na_face_de(&c, id);
    let n = c
        .projeto
        .chapas_do_movel(id)
        .filter(|(_, ch)| ch.papel == modelo::Papel::Tamponamento)
        .count();
    assert_eq!(n, 2, "dois tamponamentos no projeto");
    assert!(
        chapa_em(&p, false, 482.0, 500.0, 0.0, 870.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 1300.0, 1318.0, 0.0, 870.0),
        "{:?}",
        p.caixa
    );
    assert_eq!(
        p.caixa.len(),
        7,
        "rodapé, duas laterais, base, travessa e os dois tamponamentos: {:?}",
        p.caixa
    );
}

/// Móvel com `Tampo::Nenhum`: o rodapé, as laterais e a base aparecem, e nenhuma chapa fica no topo.
/// Conta à mão: a caixa de 500 a 1300, de 0 a 870. Laterais de 500 a 518 e de 1282 a 1300, de 100 a 870;
/// base de 518 a 1282, de 100 a 118; rodapé de 500 a 1300, de 0 a 100. São 4 chapas.
#[test]
fn movel_sem_tampo_tem_laterais_e_base_e_nenhuma_chapa_no_topo() {
    let mut c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    let id = criado.movel;
    c.projeto
        .transacao("sem tampo", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                let r = m.receita.as_mut().expect("o móvel tem receita");
                for t in r.trechos.iter_mut() {
                    t.caixa.tampo = modelo::Tampo::Nenhum;
                }
            })?;
            Ok(())
        })
        .expect("troca de receita");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula");
    let p = na_face_de(&c, id);
    assert_eq!(p.caixa.len(), 4, "{:?}", p.caixa);
    assert!(
        chapa_em(&p, true, 500.0, 1300.0, 0.0, 100.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 500.0, 518.0, 100.0, 870.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 1282.0, 1300.0, 100.0, 870.0),
        "{:?}",
        p.caixa
    );
    assert!(
        chapa_em(&p, false, 518.0, 1282.0, 100.0, 118.0),
        "{:?}",
        p.caixa
    );
    assert!(
        p.caixa.iter().all(|k| k.contorno.z0 < 800.0),
        "nenhuma chapa no topo: {:?}",
        p.caixa
    );
}

/// O roupeiro em L (`PontoDePartida::RoupeiroEmL`) de canto aberto, de costas para a parede de baixo, como
/// `balcao_em_l`. Canto `TipoDeCanto::Aberto`. Conta à mão: distância 500 e largura 1600 (o móvel vai de 500 a
/// 2100), altura 2300.
fn roupeiro_em_l_de_costas(c: &mut Cena) -> Id<Movel> {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    let id = s
        .inserir_movel_de_partida(&pedido_de_partida(PontoDePartida::RoupeiroEmL), &catalogo())
        .expect("o editor insere o roupeiro em L");
    let cantos: Vec<modelo::Canto> = s
        .projeto()
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .expect("o roupeiro tem receita")
        .cantos
        .iter()
        .map(|k| modelo::Canto {
            tipo: modelo::TipoDeCanto::Aberto,
            ..*k
        })
        .collect();
    s.editar_movel(id, EdicaoDoMovel::Cantos(cantos))
        .expect("canto aberto");
    c.projeto = s.projeto().clone();
    let baixo = c.baixo;
    c.projeto
        .transacao("roupeiro em L de costas para a parede", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                m.posicao = Transformacao {
                    translacao: [3500.0, 560.0, 0.0],
                    rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
                };
                m.encostado_em = Some(baixo);
            })?;
            Ok(())
        })
        .expect("o roupeiro fica na parede");
    id
}

/// O reforço de canto do roupeiro em L de canto aberto aparece na caixa, de frente (`de_frente` verdadeiro),
/// com 100 mm de largura. Conta à mão, em mm: o móvel começa em 500 (distância 500) e tem 1600 de largura.
/// O reforço fica a 1000 do lado esquerdo do móvel (x local de 1000 a 1100, com 100 de largura, o de
/// fábrica), então na face vai de 500 + 1000 = 1500 a 500 + 1100 = 1600. De z 100 (o pé) a 2300 (a altura).
#[test]
fn reforco_de_canto_aberto_aparece_na_caixa_de_frente() {
    let mut c = cena(0.0);
    let m = roupeiro_em_l_de_costas(&mut c);
    let p = na_face_de(&c, m);
    assert!(
        chapa_em(&p, true, 1500.0, 1600.0, 100.0, 2300.0),
        "o reforço de canto aberto entra na caixa de frente: {:?}",
        p.caixa
    );
}
