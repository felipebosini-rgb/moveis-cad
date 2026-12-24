//! A conferência da furação na sessão: marcar as cópias do projeto com o mesmo código e a mesma
//! regra, num passo de desfazer; a regra diferente e a revisão; somente leitura; e a busca de
//! cópia, que não faz segunda cópia quando só o catálogo ou só o projeto tem a marca.

use catalogo::CatalogoDaEmpresa;
use editor::{ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Chapa, Conferencia, Face, FerragemAplicada, Id, ItemFerragem, Material, Medida, Movel,
    OrigemUsinagem, Projeto, Receita, RegraDobradicaCaneco, RegraFuracao, TipoMaterial, Usinagem,
};

fn chapa(codigo: &str, espessura_mm: i32) -> Material {
    Material {
        nome: format!("Chapa {codigo}"),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, revisao: u32, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: format!("Ferragem {codigo}"),
        codigo: codigo.into(),
        revisao,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

/// Um catálogo de teste com o minifix na revisão dada e as chapas que o móvel usa.
fn catalogo_com(minifix: ItemFerragem) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![minifix],
        ..CatalogoDaEmpresa::default()
    }
}

fn catalogo_padrao() -> CatalogoDaEmpresa {
    catalogo_com(item("MINIFIX", 1, RegraFuracao::minifix()))
}

fn marca(data: &str) -> Conferencia {
    Conferencia {
        data: data.into(),
        por: "Fulano".into(),
    }
}

fn pedido() -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Torre,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-B18".into(),
        fita_caixa: None,
        fita_frente: None,
        minifix: Some("MINIFIX".into()),
        cavilha: None,
        parafuso: None,
        suporte_prateleira: None,
        dobradica: None,
        puxador: None,
        pistao: None,
        corredica: None,
        trilho: None,
        roldanas: None,
        ligacao: None,
        ferragem_de_canto: None,
        larguras: [None; 3],
    }
}

/// Sessão com o minifix do catálogo já trazido para o projeto.
fn sessao_com_minifix(cat: &CatalogoDaEmpresa) -> Sessao {
    let mut s = Sessao::nova();
    s.trazer_item_do_catalogo(cat, "MINIFIX").unwrap();
    s
}

fn conferido_no_projeto(s: &Sessao, codigo: &str) -> Vec<Option<Conferencia>> {
    s.projeto()
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| i.codigo == codigo)
        .map(|(_, i)| i.conferido_em.clone())
        .collect()
}

fn itens_no_projeto(s: &Sessao) -> usize {
    s.projeto().itens_ferragem().len()
}

#[test]
fn marca_a_copia_com_um_passo_e_desfaz_e_refaz() {
    let cat = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat);
    let regra = RegraFuracao::minifix();
    assert_eq!(
        s.conferir_ferragem("MINIFIX", &regra, Some(marca("2026-12-24"))),
        Ok(1)
    );
    assert_eq!(
        conferido_no_projeto(&s, "MINIFIX"),
        vec![Some(marca("2026-12-24"))]
    );
    assert!(s.pode_desfazer());
    let passos_antes = s.historico().passos_desfazer();
    assert!(s.desfazer().unwrap().starts_with("Conferir a furação de"));
    assert_eq!(conferido_no_projeto(&s, "MINIFIX"), vec![None]);
    assert!(s.refazer().is_some());
    assert_eq!(
        conferido_no_projeto(&s, "MINIFIX"),
        vec![Some(marca("2026-12-24"))]
    );
    assert_eq!(s.historico().passos_desfazer(), passos_antes);
}

#[test]
fn desmarcar_tem_seu_proprio_passo() {
    let cat = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat);
    let regra = RegraFuracao::minifix();
    s.conferir_ferragem("MINIFIX", &regra, Some(marca("2026-12-24")))
        .unwrap();
    assert_eq!(s.conferir_ferragem("MINIFIX", &regra, None), Ok(1));
    assert_eq!(conferido_no_projeto(&s, "MINIFIX"), vec![None]);
    assert!(
        s.desfazer()
            .unwrap()
            .starts_with("Desmarcar a conferência de")
    );
    assert_eq!(
        conferido_no_projeto(&s, "MINIFIX"),
        vec![Some(marca("2026-12-24"))]
    );
}

#[test]
fn mesma_regra_com_outra_revisao_recebe_a_marca() {
    // O projeto traz o minifix na revisão 1; o catálogo (outro computador) está na 2.
    let cat = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat);
    let cat_novo = catalogo_com(item("MINIFIX", 2, RegraFuracao::minifix()));
    let regra_nova = cat_novo.item("MINIFIX").unwrap().regra.clone();
    assert_eq!(
        s.conferir_ferragem("MINIFIX", &regra_nova, Some(marca("2026-12-24"))),
        Ok(1)
    );
    assert_eq!(
        conferido_no_projeto(&s, "MINIFIX"),
        vec![Some(marca("2026-12-24"))]
    );
}

#[test]
fn regra_diferente_nao_recebe_a_marca() {
    // O projeto tem o código MINIFIX com outra regra (cavilha): a ficha do minifix não vale.
    let cat_cavilha = catalogo_com(item("MINIFIX", 1, RegraFuracao::cavilha()));
    let mut s = sessao_com_minifix(&cat_cavilha);
    let regra_minifix = RegraFuracao::minifix();
    assert_eq!(
        s.conferir_ferragem("MINIFIX", &regra_minifix, Some(marca("2026-12-24"))),
        Ok(0)
    );
    assert_eq!(conferido_no_projeto(&s, "MINIFIX"), vec![None]);
    let c = s.copias_da_ferragem("MINIFIX", &regra_minifix);
    assert_eq!((c.iguais, c.diferentes), (0, 1));
}

#[test]
fn duas_copias_do_mesmo_codigo_so_a_de_regra_igual_recebe() {
    // Uma cópia de minifix e uma de cavilha com o mesmo código (duas cópias de regras
    // diferentes): a marca vai só para a de minifix.
    let cat_minifix = catalogo_padrao();
    let cat_cavilha = catalogo_com(item("MINIFIX", 1, RegraFuracao::cavilha()));
    let mut s = sessao_com_minifix(&cat_minifix);
    s.trazer_item_do_catalogo(&cat_cavilha, "MINIFIX").unwrap();
    assert_eq!(itens_no_projeto(&s), 2);
    let regra_minifix = RegraFuracao::minifix();
    assert_eq!(
        s.conferir_ferragem("MINIFIX", &regra_minifix, Some(marca("2026-12-24"))),
        Ok(1)
    );
    let marcadas = conferido_no_projeto(&s, "MINIFIX")
        .into_iter()
        .filter(Option::is_some)
        .count();
    assert_eq!(marcadas, 1);
    let c = s.copias_da_ferragem("MINIFIX", &regra_minifix);
    assert_eq!(
        (c.iguais, c.iguais_sem_conferencia, c.diferentes),
        (1, 0, 1)
    );
}

#[test]
fn copias_da_ferragem_contam_iguais_sem_conferencia() {
    let cat = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat);
    let regra = RegraFuracao::minifix();
    assert_eq!(
        s.copias_da_ferragem("MINIFIX", &regra)
            .iguais_sem_conferencia,
        1
    );
    s.conferir_ferragem("MINIFIX", &regra, Some(marca("2026-12-24")))
        .unwrap();
    let c = s.copias_da_ferragem("MINIFIX", &regra);
    assert_eq!(
        (c.iguais, c.iguais_sem_conferencia, c.diferentes),
        (1, 0, 0)
    );
    assert_eq!(s.copias_da_ferragem("OUTRO", &regra).iguais, 0);
}

#[test]
fn somente_leitura_recusa_quando_ha_o_que_marcar() {
    let cat = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat);
    s.definir_somente_leitura(true);
    let regra = RegraFuracao::minifix();
    let alterado_antes = s.alterado();
    assert_eq!(
        s.conferir_ferragem("MINIFIX", &regra, Some(marca("2026-12-24"))),
        Err(ErroEdicao::SomenteLeitura)
    );
    assert_eq!(conferido_no_projeto(&s, "MINIFIX"), vec![None]);
    assert_eq!(s.alterado(), alterado_antes);
}

#[test]
fn nada_a_mudar_devolve_zero_sem_passo_mesmo_em_somente_leitura() {
    let cat = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat);
    let regra = RegraFuracao::minifix();
    let alterado_antes = s.alterado();
    let passos_antes = s.historico().passos_desfazer();
    assert_eq!(s.conferir_ferragem("MINIFIX", &regra, None), Ok(0));
    assert_eq!(s.historico().passos_desfazer(), passos_antes);
    assert_eq!(s.alterado(), alterado_antes);
    s.definir_somente_leitura(true);
    assert_eq!(s.conferir_ferragem("MINIFIX", &regra, None), Ok(0));
    assert_eq!(s.alterado(), alterado_antes);
}

#[test]
fn marcar_so_no_catalogo_e_inserir_movel_nao_cria_segunda_copia() {
    // O projeto tem a cópia sem marca; o catálogo tem a marca. Inserir o móvel reaproveita a cópia.
    let cat_com_marca = {
        let mut i = item("MINIFIX", 1, RegraFuracao::minifix());
        i.conferido_em = Some(marca("2026-12-24"));
        catalogo_com(i)
    };
    let cat_sem_marca = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat_sem_marca);
    let antes = itens_no_projeto(&s);
    let m: Id<Movel> = s
        .inserir_movel_de_partida(&pedido(), &cat_com_marca)
        .unwrap();
    let _ = m;
    assert_eq!(itens_no_projeto(&s), antes);
    assert_eq!(conferido_no_projeto(&s, "MINIFIX"), vec![None]);
}

#[test]
fn marcar_no_projeto_e_inserir_movel_com_catalogo_sem_marca_nao_cria_segunda_copia() {
    let cat_sem_marca = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat_sem_marca);
    s.conferir_ferragem(
        "MINIFIX",
        &RegraFuracao::minifix(),
        Some(marca("2026-12-24")),
    )
    .unwrap();
    let antes = itens_no_projeto(&s);
    s.inserir_movel_de_partida(&pedido(), &cat_sem_marca)
        .unwrap();
    assert_eq!(itens_no_projeto(&s), antes);
    assert_eq!(
        conferido_no_projeto(&s, "MINIFIX"),
        vec![Some(marca("2026-12-24"))]
    );
}

#[test]
fn trazer_do_catalogo_nao_muda_a_marca_da_copia_existente() {
    let cat_com_marca = {
        let mut i = item("MINIFIX", 1, RegraFuracao::minifix());
        i.conferido_em = Some(marca("2026-12-24"));
        catalogo_com(i)
    };
    let cat_sem_marca = catalogo_padrao();
    let mut s = sessao_com_minifix(&cat_sem_marca);
    s.trazer_item_do_catalogo(&cat_com_marca, "MINIFIX")
        .unwrap();
    assert_eq!(conferido_no_projeto(&s, "MINIFIX"), vec![None]);
    assert_eq!(itens_no_projeto(&s), 1);
}

#[test]
fn ferragem_que_nao_esta_no_projeto_nao_recebe_marca() {
    let cat = catalogo_padrao();
    let mut s = Sessao::nova();
    assert_eq!(
        s.conferir_ferragem(
            "MINIFIX",
            &RegraFuracao::minifix(),
            Some(marca("2026-12-24"))
        ),
        Ok(0)
    );
    assert_eq!(
        s.copias_da_ferragem("MINIFIX", &RegraFuracao::minifix())
            .iguais,
        0
    );
    let _ = cat;
}

#[test]
fn copia_com_outra_regra_conferida_conta_em_diferentes_conferidas() {
    // O catálogo tem o código MINIFIX com outra regra (cavilha): a cópia do projeto é a cavilha.
    let cat = catalogo_com(item("MINIFIX", 1, RegraFuracao::cavilha()));
    let mut s = sessao_com_minifix(&cat);
    let c = s.copias_da_ferragem("MINIFIX", &RegraFuracao::minifix());
    assert_eq!(
        (c.iguais, c.diferentes, c.diferentes_conferidas),
        (0, 1, 0),
        "sem marca, a cópia de regra diferente não conta como conferida"
    );
    s.conferir_ferragem(
        "MINIFIX",
        &RegraFuracao::cavilha(),
        Some(marca("2026-12-24")),
    )
    .unwrap();
    let c = s.copias_da_ferragem("MINIFIX", &RegraFuracao::minifix());
    assert_eq!((c.iguais, c.diferentes, c.diferentes_conferidas), (0, 1, 1));
    let c = s.copias_da_ferragem("MINIFIX", &RegraFuracao::cavilha());
    assert_eq!(
        (c.iguais, c.iguais_sem_conferencia, c.diferentes_conferidas),
        (1, 0, 0)
    );
}

// ---- Ligação entre o nome da ficha e o motor: o calço da dobradiça ----

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Comprimento, largura e espessura da chapa, em mm.
fn dims(c: &Chapa) -> V {
    let d = c.dimensoes();
    [d.comprimento.mm(), d.largura.mm(), d.espessura.mm()]
}

/// Um ponto da chapa, no sistema do móvel (a mesma convenção da geometria 3D das ferragens).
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
    let n = c
        .posicao
        .aplicar_vetor([f64::from(d[0]), f64::from(d[1]), f64::from(d[2])]);
    [-n[0], -n[1], -n[2]]
}

/// Os oito cantos da chapa, no sistema do móvel.
fn cantos(c: &Chapa) -> Vec<V> {
    let [cc, l, e] = dims(c);
    (0..8)
        .map(|i| {
            c.posicao.aplicar([
                if i & 1 == 1 { cc } else { 0.0 },
                if i & 2 == 2 { l } else { 0.0 },
                if i & 4 == 4 { e } else { 0.0 },
            ])
        })
        .collect()
}

/// Os furos da chapa que são da ferragem `f`: (face, x, y).
fn furos_da_ferragem(c: &Chapa, f: Id<FerragemAplicada>) -> Vec<(Face, f64, f64)> {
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

/// O catálogo com a dobradiça de caneco do calço a 41 mm (a inicial é 37 mm; 41 prova que o valor
/// vem da regra), e as chapas.
fn catalogo_com_dobradica() -> CatalogoDaEmpresa {
    let regra = RegraDobradicaCaneco {
        distancia_calco_borda: Medida::de_mm(41.0).expect("medida válida"),
        ..RegraDobradicaCaneco::default()
    };
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, RegraFuracao::minifix()),
            item("DOB-35", 1, RegraFuracao::DobradicaCaneco(regra)),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O mesmo móvel com a sobreposição dada (`total`, `meia` ou `embutida`), recalculado.
fn com_sobreposicao(p: &Projeto, m: Id<Movel>, sobreposicao: &str) -> Projeto {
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
    let mut q = p.clone();
    let r = q
        .obter(m)
        .and_then(|mv| mv.receita.clone())
        .expect("o móvel tem receita");
    let mut v = serde_json::to_value(&r).expect("receita em JSON");
    trocar(&mut v, sobreposicao);
    let r2: Receita = serde_json::from_value(v).expect("receita com a sobreposição");
    q.transacao("sobreposicao", |tx| {
        tx.alterar(m, |mv| mv.receita = Some(r2.clone()))?;
        Ok(())
    })
    .expect("trocar a sobreposição");
    let mut ids = chapas::IdsSequenciais::novo(0x7000_0000);
    chapas::recalcular_movel(&mut q, m, &mut ids).expect("recalcular o móvel");
    q
}

/// Mede a dobradiça do projeto: (a distância de cada furo do calço até a face interna da porta,
/// a distância de cada um até a frente da lateral, e a espessura da porta), em mm.
fn medir_calco(p: &Projeto) -> (Vec<f64>, Vec<f64>, f64) {
    let (id, f) = p
        .ferragens()
        .iter()
        .find(|(_, f)| p.obter(f.item).is_some_and(|i| i.codigo == "DOB-35"))
        .expect("a dobradiça de caneco aplicada");
    // Pela convenção da ferragem: a lateral (com o calço) vem antes, e a porta (com o caneco) depois.
    let lat = p.obter(f.chapas[0]).expect("lateral com o calço");
    let porta = p.obter(f.chapas[1]).expect("porta com o caneco");
    let caneco = furos_da_ferragem(porta, id);
    assert_eq!(caneco.len(), 1, "o caneco é um furo na porta");
    let calcos = furos_da_ferragem(lat, id);
    assert_eq!(calcos.len(), 2, "os dois furos do calço na lateral");
    // A face interna da porta é a do caneco; a normal dela aponta para dentro da caixa.
    let (face_p, fx, fy) = caneco[0];
    let boca = porta.posicao.aplicar(local(porta, face_p, fx, fy, 0.0));
    let n = saida(porta, face_p);
    // A frente da lateral é o canto mais próximo da porta, no sentido da normal.
    let frente = cantos(lat)
        .iter()
        .map(|c| dot(*c, n))
        .fold(f64::INFINITY, f64::min);
    let mut da_face_interna = Vec::new();
    let mut da_frente = Vec::new();
    for (face, x, y) in calcos {
        let q = lat.posicao.aplicar(local(lat, face, x, y, 0.0));
        da_face_interna.push(dot(sub(q, boca), n));
        da_frente.push(dot(q, n) - frente);
    }
    (da_face_interna, da_frente, dims(porta)[2])
}

#[test]
fn calco_da_dobradica_fica_a_41_da_face_interna_da_porta_na_sobreposta_e_na_embutida() {
    let cat = catalogo_com_dobradica();
    // O nome que a ficha mostra para o calço tem de ser a medida que o motor usa: 41 mm.
    let regra = cat
        .item("DOB-35")
        .expect("a dobradiça no catálogo")
        .regra
        .clone();
    let ficha = catalogo::ficha::medidas_da_regra(&regra);
    let linha = ficha
        .iter()
        .find(|l| l.nome == "Linha dos furos do calço até a face interna da porta")
        .expect("a ficha diz a linha do calço pelo nome novo");
    assert_eq!(linha.valor, "41 mm");

    let mut s = Sessao::nova();
    let pedido_com_dobradica = PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        dobradica: Some("DOB-35".into()),
        ..pedido()
    };
    let (m, _) = s
        .inserir_movel_com_medidas(&pedido_com_dobradica, &cat, [None; 2])
        .expect("o móvel com porta insere");

    // Porta sobreposta (total): a face interna da porta coincide com a frente da lateral.
    let total = com_sobreposicao(s.projeto(), m, "total");
    let (dentro, da_frente, _) = medir_calco(&total);
    for d in &dentro {
        assert!(
            (d - 41.0).abs() < 0.01,
            "sobreposta: calço a {d:.3} mm da face interna"
        );
    }
    for d in &da_frente {
        assert!(
            (d - 41.0).abs() < 0.01,
            "sobreposta: calço a {d:.3} mm da frente da lateral"
        );
    }

    // Porta embutida: o calço recua a espessura da porta, então fica a 41 + espessura da frente.
    let embutida = com_sobreposicao(s.projeto(), m, "embutida");
    let (dentro, da_frente, espessura) = medir_calco(&embutida);
    for d in &dentro {
        assert!(
            (d - 41.0).abs() < 0.01,
            "embutida: calço a {d:.3} mm da face interna"
        );
    }
    for d in &da_frente {
        assert!(
            (d - (41.0 + espessura)).abs() < 0.01,
            "embutida: calço a {d:.3} mm da frente, esperado {:.3}",
            41.0 + espessura
        );
    }
}

/// Quantas dobradiças de caneco (código `DOB-35`) o móvel do pedido leva, com o catálogo dado.
fn dobradicas_do_movel(cat: &CatalogoDaEmpresa, pedido: &PedidoDeInsercao) -> usize {
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(pedido, cat, [None; 2])
        .expect("o móvel com porta insere");
    let p = s.projeto();
    p.ferragens()
        .iter()
        .filter(|(_, f)| p.obter(f.item).is_some_and(|i| i.codigo == "DOB-35"))
        .count()
}

#[test]
fn dobradica_com_tabela_editada_no_catalogo_gera_a_quantidade_nova() {
    let mut cat = catalogo_com_dobradica();
    let pedido_com_dobradica = PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        dobradica: Some("DOB-35".into()),
        ..pedido()
    };
    let inicial = dobradicas_do_movel(&cat, &pedido_com_dobradica);

    // A tabela de quantidade da dobradiça: até 900 mm, 2 dobradiças por porta; a edição põe 3.
    // Com o móvel do pedido, a contagem vai de 4 para 6: a mesma proporção de 2 para 3.
    let mut tabelas = catalogo::tabelas_da_regra(&cat.item("DOB-35").expect("a dobradiça").regra);
    assert_eq!(tabelas[0].linhas[0].limite, "900");
    tabelas[0].linhas[0].valor = "3".into();
    assert_eq!(cat.editar_tabelas("DOB-35", &tabelas), Ok(true));

    let editada = dobradicas_do_movel(&cat, &pedido_com_dobradica);
    assert_eq!(
        (inicial, editada),
        (4, 6),
        "a edição da tabela tem de chegar ao móvel novo (2 para 3 em cada porta)"
    );
}
