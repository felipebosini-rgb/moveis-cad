//! O móvel criado pelo retângulo tem as mesmas chapas e ferragens que o editor insere com as mesmas
//! medidas (Balcão e Aéreo), com a frente e as prateleiras tiradas nos dois. Se diferirem, o teste
//! fica vermelho: a diferença é o que se relata, não se ajusta aqui.

mod comum;

use chapas::IdsAleatorios;
use comum::{catalogo, cena, ret};
use croqui::elevacao::{face, face_no_toque};
use croqui_movel::{TipoDeMovel, criar_movel};
use editor::{EdicaoDoMovel, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Conteudo, Id, Medida, Movel, OrigemUsinagem, PontoPlanta, Projeto, Transformacao, Usinagem, Vao,
};

/// O pedido de `crates/editor/tests/encaixe.rs`, com as larguras que o teste escolhe.
fn pedido(partida: PontoDePartida, larguras: [Option<Medida>; 3]) -> PedidoDeInsercao {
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
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras,
    }
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

/// Os nós de todos os itens (prateleiras, gavetas...) de um vão, em qualquer parte dele.
fn nos_dos_itens(v: &Vao, out: &mut Vec<u32>) {
    match &v.conteudo {
        Conteudo::Livre(itens) => out.extend(itens.iter().map(|i| i.no())),
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                nos_dos_itens(&p.vao, out);
            }
        }
    }
}

/// Tira a frente e os itens do móvel, como a pessoa faria na edição.
fn tirar_frente_e_prateleiras(s: &mut Sessao, m: Id<Movel>) {
    let receita = s
        .projeto()
        .obter(m)
        .expect("móvel")
        .receita
        .clone()
        .expect("receita");
    let mut frentes = Vec::new();
    let mut itens = Vec::new();
    for t in &receita.trechos {
        frentes.extend(t.frentes.iter().map(|f| f.no));
        nos_dos_itens(&t.interior, &mut itens);
    }
    for no in frentes {
        s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no })
            .expect("tirar a frente");
    }
    for no in itens {
        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no })
            .expect("tirar o item");
    }
}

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

/// O projeto da sala com um Balcão do editor já inserido: traz os materiais e as ferragens.
/// Devolve o projeto e a parede de baixo e o nível da sala.
fn sala_com_balcao_do_editor() -> (Projeto, Id<modelo::Parede>, Id<modelo::Nivel>) {
    let c = cena(0.0);
    let (baixo, nivel) = (c.baixo, c.nivel);
    let mut s = Sessao::com_projeto(c.projeto);
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, [None; 3]), &catalogo())
        .expect("o primeiro balcão do editor");
    (s.projeto().clone(), baixo, nivel)
}

/// Cria, pelo retângulo, o móvel do `tipo` de x 500..(500 + largura) e z do piso ao `topo`, na
/// face de dentro da parede de baixo.
fn criar_pelo_retangulo(
    p: &mut Projeto,
    parede: Id<modelo::Parede>,
    nivel: Id<modelo::Nivel>,
    tipo: TipoDeMovel,
    r: croqui_movel::Retangulo,
) -> Id<Movel> {
    let alvo = face_no_toque(p, nivel, parede, PontoPlanta::novo(2000.0, 50.0)).expect("toque");
    let f = face(p, nivel, &alvo).expect("face");
    let (criado, _) = criar_movel(p, &f, tipo, &r, &mut IdsAleatorios).expect("criar");
    criado.movel
}

#[test]
fn balcao_900_x_870_sai_igual_ao_do_editor() {
    let (base, parede, nivel) = sala_com_balcao_do_editor();

    // (a) O editor, com 900 de largura e 870 de altura total; sem frente e sem prateleiras.
    let mut s = Sessao::com_projeto(base.clone());
    let ped = pedido(PontoDePartida::Balcao, [Some(mm(900.0)), None, None]);
    let (no_editor, _) = s
        .inserir_movel_com_medidas(&ped, &catalogo(), [Some(mm(870.0)), None])
        .expect("o editor insere o balcão");
    tirar_frente_e_prateleiras(&mut s, no_editor);

    // (b) O retângulo de x 500..1400 e topo 870, na mesma sala.
    let mut p = base;
    let criado = criar_pelo_retangulo(
        &mut p,
        parede,
        nivel,
        TipoDeMovel::Base,
        ret(500.0, 1400.0, 40.0, 870.0),
    );

    assert!(
        !chapas_do(&p, criado).is_empty(),
        "a lista de chapas não pode estar vazia"
    );
    assert!(
        !ferragens_do(&p, criado).is_empty(),
        "a lista de ferragens não pode estar vazia"
    );
    assert_eq!(
        chapas_do(s.projeto(), no_editor),
        chapas_do(&p, criado),
        "chapas"
    );
    assert_eq!(
        ferragens_do(s.projeto(), no_editor),
        ferragens_do(&p, criado),
        "ferragens"
    );
}

#[test]
fn aereo_800_x_700_sai_igual_ao_do_editor() {
    let (base, parede, nivel) = sala_com_balcao_do_editor();

    let mut s = Sessao::com_projeto(base.clone());
    let ped = pedido(PontoDePartida::Aereo, [Some(mm(800.0)), None, None]);
    let (no_editor, _) = s
        .inserir_movel_com_medidas(&ped, &catalogo(), [Some(mm(700.0)), None])
        .expect("o editor insere o aéreo");
    tirar_frente_e_prateleiras(&mut s, no_editor);

    let mut p = base;
    let criado = criar_pelo_retangulo(
        &mut p,
        parede,
        nivel,
        TipoDeMovel::Aereo,
        ret(500.0, 1300.0, 1500.0, 2200.0),
    );

    assert!(
        !chapas_do(&p, criado).is_empty(),
        "a lista de chapas não pode estar vazia"
    );
    assert!(
        !ferragens_do(&p, criado).is_empty(),
        "a lista de ferragens não pode estar vazia"
    );
    assert_eq!(
        chapas_do(s.projeto(), no_editor),
        chapas_do(&p, criado),
        "chapas"
    );
    assert_eq!(
        ferragens_do(s.projeto(), no_editor),
        ferragens_do(&p, criado),
        "ferragens"
    );
}

#[test]
fn balcao_corrigido_pela_cota_sai_igual_ao_do_editor() {
    let (base, parede, nivel) = sala_com_balcao_do_editor();

    // (a) O editor, com 900 de largura, 850 de altura total e 500 de profundidade; sem frente e sem
    // prateleiras.
    let mut s = Sessao::com_projeto(base.clone());
    let ped = pedido(PontoDePartida::Balcao, [Some(mm(900.0)), None, None]);
    let (no_editor, _) = s
        .inserir_movel_com_medidas(&ped, &catalogo(), [None, None])
        .expect("o editor insere o balcão");
    s.editar_movel(
        no_editor,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: Some(mm(900.0)),
            altura: None,
            profundidade: Some(mm(500.0)),
        },
    )
    .expect("o editor muda largura e profundidade");
    s.editar_movel(
        no_editor,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: mm(850.0),
        },
    )
    .expect("o editor muda a altura total");
    tirar_frente_e_prateleiras(&mut s, no_editor);

    // (b) O retângulo de x 500..1300 e topo 870, depois corrigido pela cota para 900, 850 e 500.
    let mut p = base;
    let criado = criar_pelo_retangulo(
        &mut p,
        parede,
        nivel,
        TipoDeMovel::Base,
        ret(500.0, 1300.0, 40.0, 870.0),
    );
    assert!(
        !chapas_do(&p, criado).is_empty(),
        "a lista de chapas não pode estar vazia"
    );
    let alvo = face_no_toque(&p, nivel, parede, PontoPlanta::novo(2000.0, 50.0)).expect("toque");
    let f = face(&p, nivel, &alvo).expect("face");
    croqui_movel::corrigir_movel(
        &mut p,
        &f,
        criado,
        &croqui_movel::MudancaDoMovel {
            largura: Some(900.0),
            altura: Some(850.0),
            profundidade: Some(500.0),
            ..Default::default()
        },
        croqui::elevacao::Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("a correção pela cota");

    assert_eq!(
        chapas_do(s.projeto(), no_editor),
        chapas_do(&p, criado),
        "chapas"
    );
    assert_eq!(
        ferragens_do(s.projeto(), no_editor),
        ferragens_do(&p, criado),
        "ferragens"
    );
}
