//! A atualização das ferragens pelo catálogo (`Sessao::ensaiar_atualizacao_das_ferragens` e
//! `Sessao::atualizar_ferragens`): a prévia, o passo único de desfazer, as cópias que ficam de fora
//! (outro modelo, fora do catálogo, revisão mais nova no projeto, móvel livre, motor mais novo), a
//! conferência que sobrevive, a recusa quando o projeto ou o catálogo mudou desde a prévia, e a
//! conta de código em outro sistema.

use catalogo::CatalogoDaEmpresa;
use chapas::{CodigoPendencia, IdsAleatorios};
use editor::{
    AlvoDaAtualizacao, EdicaoDoMovel, EnsaioDaAtualizacao, ErroEdicao, MotivoDeFora,
    PedidoDeInsercao, PontoDePartida, ResumoDosCodigos, Sessao,
};
use modelo::{
    Ajuste, Alvo, Campo, Chapa, Conferencia, Face, FaixaQuantidade, FerragemAplicada, Id,
    ItemFerragem, Material, Medida, Movel, Mudanca, Origem, OrigemUsinagem, Papel,
    ProfundidadeTambor, Projeto, RegraCorredicaTelescopica, RegraDobradicaCaneco, RegraFuracao,
    RegraMinifix, Sentido, TabelaQuantidade, TipoMaterial, Usinagem, Valor,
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

/// A dobradiça de caneco (`DOB-35`) com o calço a `calco_mm` da borda, na revisão e com o nome dados.
fn dobradica(calco_mm: f64, revisao: u32, nome: &str, codigos: &[(&str, &str)]) -> ItemFerragem {
    ItemFerragem {
        nome: nome.into(),
        tipo: "dobradiça".into(),
        codigos_externos: codigos
            .iter()
            .map(|(s, c)| (s.to_string(), c.to_string()))
            .collect(),
        ..item("DOB-35", revisao, regra(calco_mm))
    }
}

fn regra(calco_mm: f64) -> RegraFuracao {
    RegraFuracao::DobradicaCaneco(RegraDobradicaCaneco {
        distancia_calco_borda: Medida::de_mm(calco_mm).expect("medida válida"),
        ..RegraDobradicaCaneco::default()
    })
}

/// O catálogo com o minifix e a dobradiça dada, e as chapas que o móvel usa.
fn catalogo(dob: ItemFerragem) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![item("MINIFIX", 1, RegraFuracao::minifix()), dob],
        ..CatalogoDaEmpresa::default()
    }
}

fn marca(data: &str) -> Conferencia {
    Conferencia {
        data: data.into(),
        por: "Fulano".into(),
    }
}

fn pedido() -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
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
        dobradica: Some("DOB-35".into()),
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

/// Uma sessão com um móvel de balcão com porta de caneco, trazido do catálogo `cat`.
fn sessao(cat: &CatalogoDaEmpresa) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let (m, _) = s
        .inserir_movel_com_medidas(&pedido(), cat, [None; 2])
        .expect("o móvel com porta insere");
    (s, m)
}

fn conferidos(s: &Sessao, codigo: &str) -> Vec<Option<Conferencia>> {
    s.projeto()
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| i.codigo == codigo)
        .map(|(_, i)| i.conferido_em.clone())
        .collect()
}

fn copias(s: &Sessao, codigo: &str) -> Vec<ItemFerragem> {
    s.projeto()
        .itens_ferragem()
        .iter()
        .filter(|(_, i)| i.codigo == codigo)
        .map(|(_, i)| i.clone())
        .collect()
}

fn chapas_do_projeto(s: &Sessao) -> Vec<(Id<Chapa>, Chapa)> {
    s.projeto()
        .chapas()
        .iter()
        .map(|(id, c)| (id, c.clone()))
        .collect()
}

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
fn dobradica_com_calco_de_37_para_41_atualiza_o_movel_e_um_desfazer_volta_tudo() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    let antes = s.projeto().clone();
    let medido_antes = medir_calco(s.projeto());

    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 1);
    assert!(
        ensaio.ferragens[0]
            .mudancas
            .iter()
            .any(|m| m.depois.as_deref() == Some("41 mm")),
        "a ficha mostra a medida nova: {:?}",
        ensaio.ferragens[0].mudancas
    );
    assert_eq!(ensaio.moveis.len(), 1);
    assert!(
        ensaio.moveis[0].chapas_de_outra_furacao > 0,
        "{:?}",
        ensaio.moveis[0]
    );
    assert!(ensaio.de_fora.is_empty());

    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    // O furo do calço nas laterais segue a medida nova: igual ao de um móvel inserido com 41 mm.
    let (cat41_dentro, cat41_frente, _) = {
        let (s41, _) = sessao(&cat41);
        medir_calco(s41.projeto())
    };
    let (dentro, da_frente, _) = medir_calco(s.projeto());
    assert_ne!(medido_antes.0, dentro, "o calço mudou de lugar");
    for (d, e) in dentro.iter().zip(&cat41_dentro) {
        assert!((d - e).abs() < 0.01, "calço a {d:.3} mm, esperado {e:.3}");
    }
    for (d, e) in da_frente.iter().zip(&cat41_frente) {
        assert!(
            (d - e).abs() < 0.01,
            "calço a {d:.3} mm da frente, esperado {e:.3}"
        );
    }

    let depois = s.projeto().clone();
    let nome = s.desfazer().expect("um passo de desfazer");
    assert!(nome.starts_with("Atualizar"), "{nome}");
    assert_eq!(*s.projeto(), antes, "um desfazer volta tudo");
    assert!(s.refazer().is_some());
    assert_eq!(*s.projeto(), depois, "refazer volta ao atualizado");
}

#[test]
fn a_previa_nao_muda_o_projeto_nem_o_historico_e_o_comando_faz_o_que_ela_mostra() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();

    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    let de_novo = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia de novo");
    assert_eq!(ensaio, de_novo, "a prévia é determinística");
    assert_eq!(*s.projeto(), antes);
    assert_eq!(s.historico().passos_desfazer(), passos);

    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    let depois = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia depois do comando");
    assert_eq!(depois, EnsaioDaAtualizacao::default(), "nada mais a mudar");
}

#[test]
fn mesma_pessoa_e_mesma_data_nas_duas_conferencias_a_copia_termina_conferida() {
    let com_marca = |calco: f64| {
        let mut d = dobradica(calco, 1, "Dobradiça de caneco", &[]);
        d.conferido_em = Some(marca("2026-12-24"));
        catalogo(d)
    };
    let (mut s, _) = sessao(&com_marca(37.0));
    assert_eq!(conferidos(&s, "DOB-35"), vec![Some(marca("2026-12-24"))]);

    let cat41 = com_marca(41.0);
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(ensaio.ferragens[0].conferida_antes && ensaio.ferragens[0].conferida_depois);
    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(conferidos(&s, "DOB-35"), vec![Some(marca("2026-12-24"))]);
}

#[test]
fn catalogo_sem_marca_e_regra_diferente_tira_a_marca_e_regra_igual_a_mantem() {
    let com_marca = |calco: f64, nome: &str| {
        let mut d = dobradica(calco, 1, nome, &[]);
        d.conferido_em = Some(marca("2026-12-24"));
        d
    };
    // Regra diferente e catálogo sem marca: a marca da cópia sai.
    let (mut s, _) = sessao(&catalogo(com_marca(37.0, "Dobradiça de caneco")));
    let sem_marca = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&sem_marca, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(ensaio.ferragens[0].conferida_antes);
    assert!(!ensaio.ferragens[0].conferida_depois);
    assert_eq!(
        s.atualizar_ferragens(&sem_marca, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(conferidos(&s, "DOB-35"), vec![None]);

    // Regra igual e catálogo sem marca: a cópia mantém a marca (só o nome muda).
    let (mut s2, _) = sessao(&catalogo(com_marca(37.0, "Dobradiça de caneco")));
    let so_nome = catalogo(dobradica(37.0, 1, "Dobradiça nova", &[]));
    let ensaio2 = s2
        .ensaiar_atualizacao_das_ferragens(&so_nome, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(
        s2.atualizar_ferragens(&so_nome, &AlvoDaAtualizacao::Todas, &ensaio2),
        Ok(1)
    );
    assert_eq!(copias(&s2, "DOB-35")[0].nome, "Dobradiça nova");
    assert_eq!(conferidos(&s2, "DOB-35"), vec![Some(marca("2026-12-24"))]);
}

#[test]
fn so_nome_ou_revisao_diferente_atualiza_sem_recalcular() {
    let cat = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let novo = catalogo(dobradica(37.0, 2, "Dobradiça de caneco (nova)", &[]));
    let (mut s, _) = sessao(&cat);
    let chapas_antes = chapas_do_projeto(&s);
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 1);
    assert!(ensaio.moveis.is_empty(), "sem recálculo de móvel");
    assert_eq!(
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(chapas_do_projeto(&s), chapas_antes, "as chapas não mudam");
}

#[test]
fn movel_livre_que_usa_a_ferragem_fica_de_fora_e_a_outra_ferragem_e_atualizada() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let mut s = Sessao::nova();
    let (m1, _) = s
        .inserir_movel_com_medidas(&pedido(), &cat37, [None; 2])
        .expect("o primeiro móvel");
    let (m2, _) = s
        .inserir_movel_com_medidas(&pedido(), &cat37, [None; 2])
        .expect("o segundo móvel");
    let nome_do_livre = s.projeto().obter(m2).expect("o móvel").nome.clone();
    // Como o editor torna um móvel livre: as peças e ferragens geradas viram manuais, e a receita sai.
    let mut p = s.projeto().clone();
    let chapas: Vec<_> = p.chapas_do_movel(m2).map(|(id, _)| id).collect();
    let ferragens: Vec<_> = p.ferragens_do_movel(m2).map(|(id, _)| id).collect();
    p.transacao("Tornar livre", |tx| {
        for f in &ferragens {
            tx.alterar(*f, |f: &mut FerragemAplicada| {
                f.origem = modelo::Origem::Manual
            })?;
        }
        for c in &chapas {
            tx.alterar(*c, |c: &mut Chapa| c.origem = modelo::Origem::Manual)?;
        }
        tx.alterar(m2, |mv: &mut Movel| mv.receita = None)?;
        Ok(())
    })
    .expect("tornar o móvel livre");
    let _ = m1;
    let mut s = Sessao::com_projeto(p);

    // O catálogo muda a dobradiça (41 mm) e o nome do minifix.
    let mut minifix = item("MINIFIX", 1, RegraFuracao::minifix());
    minifix.nome = "Minifix novo".into();
    let cat41 = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![minifix, dobradica(41.0, 1, "Dobradiça de caneco", &[])],
        ..CatalogoDaEmpresa::default()
    };
    let antes = s.projeto().clone();
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(
        ensaio
            .de_fora
            .iter()
            .any(|f| f.codigo == "DOB-35"
                && f.motivo == MotivoDeFora::MovelLivre(nome_do_livre.clone())),
        "{:?}",
        ensaio.de_fora
    );
    assert_eq!(ensaio.ferragens.len(), 1, "só o minifix muda");
    assert_eq!(ensaio.ferragens[0].codigo, "MINIFIX");

    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(
        copias(&s, "DOB-35")[0].regra,
        regra(37.0),
        "a dobradiça fica como está"
    );
    assert_eq!(copias(&s, "MINIFIX")[0].nome, "Minifix novo");
    assert_ne!(*s.projeto(), antes);
}

#[test]
fn motor_mais_novo_fica_de_fora_e_nada_muda() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (s0, m) = sessao(&cat37);
    let mut p = s0.projeto().clone();
    p.transacao("Motor mais novo", |tx| {
        tx.alterar(m, |mv| {
            if let Some(r) = mv.receita.as_mut() {
                r.motor = chapas::VERSAO_MOTOR + 1;
            }
        })?;
        Ok(())
    })
    .expect("o motor mais novo");
    let nome = p.obter(m).expect("o móvel").nome.clone();
    let mut s = Sessao::com_projeto(p);
    let antes = s.projeto().clone();
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(
        ensaio
            .de_fora
            .iter()
            .any(|f| f.motivo == MotivoDeFora::MotorMaisNovo(nome.clone())),
        "{:?}",
        ensaio.de_fora
    );
    assert!(ensaio.ferragens.is_empty());
    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(0)
    );
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn outro_modelo_e_fora_do_catalogo_ficam_de_fora_e_nada_muda() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    let antes = s.projeto().clone();

    // O catálogo põe o código da dobradiça num item de outro modelo (minifix).
    let outro = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, RegraFuracao::minifix()),
            item("DOB-35", 1, RegraFuracao::minifix()),
        ],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&outro, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(
        ensaio
            .de_fora
            .iter()
            .any(|f| f.codigo == "DOB-35" && f.motivo == MotivoDeFora::OutroModelo),
        "{:?}",
        ensaio.de_fora
    );
    assert_eq!(
        s.atualizar_ferragens(&outro, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(0)
    );
    assert_eq!(*s.projeto(), antes);

    // O catálogo não tem a dobradiça: fora do catálogo.
    let sem_dobradica = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![item("MINIFIX", 1, RegraFuracao::minifix())],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio2 = s
        .ensaiar_atualizacao_das_ferragens(&sem_dobradica, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(
        ensaio2
            .de_fora
            .iter()
            .any(|f| f.codigo == "DOB-35" && f.motivo == MotivoDeFora::ForaDoCatalogo),
        "{:?}",
        ensaio2.de_fora
    );
}

#[test]
fn revisao_menor_com_mudanca_fica_de_fora_com_todas_e_atualiza_com_uma() {
    let rev2 = catalogo(dobradica(37.0, 2, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&rev2);
    let rev1_41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));

    let todas = s
        .ensaiar_atualizacao_das_ferragens(&rev1_41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(todas.ferragens.is_empty());
    assert!(
        todas.de_fora.iter().any(|f| f.motivo
            == MotivoDeFora::RevisaoMaisNovaNoProjeto {
                projeto: 2,
                catalogo: 1
            }),
        "{:?}",
        todas.de_fora
    );

    let uma = AlvoDaAtualizacao::Uma("DOB-35".into());
    let escolhida = s
        .ensaiar_atualizacao_das_ferragens(&rev1_41, &uma)
        .expect("a prévia da escolhida");
    assert_eq!(escolhida.ferragens.len(), 1);
    assert!(escolhida.de_fora.is_empty());
    assert_eq!(s.atualizar_ferragens(&rev1_41, &uma, &escolhida), Ok(1));
    assert_eq!(copias(&s, "DOB-35")[0].revisao, 1);
}

#[test]
fn visto_diferente_recusa_sem_mudar_e_somente_leitura_recusa_so_quando_ha_o_que_mudar() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let cat42 = catalogo(dobradica(42.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    let antes = s.projeto().clone();
    let visto41 = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");

    // O catálogo mudou desde a prévia.
    let recusa = s.atualizar_ferragens(&cat42, &AlvoDaAtualizacao::Todas, &visto41);
    assert!(
        matches!(&recusa, Err(ErroEdicao::AtualizarFerragens(m)) if m.contains("mudou desde a prévia")),
        "{recusa:?}"
    );
    assert_eq!(*s.projeto(), antes);

    // Somente leitura: a prévia funciona, o comando recusa.
    s.definir_somente_leitura(true);
    assert!(
        s.ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
            .is_ok()
    );
    assert!(matches!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &visto41),
        Err(ErroEdicao::SomenteLeitura)
    ));
    assert_eq!(*s.projeto(), antes);

    // Tudo em dia: Ok(0), sem passo, mesmo em somente leitura.
    s.definir_somente_leitura(false);
    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &visto41),
        Ok(1)
    );
    let passos = s.historico().passos_desfazer();
    s.definir_somente_leitura(true);
    let em_dia = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia em dia");
    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &em_dia),
        Ok(0)
    );
    assert_eq!(s.historico().passos_desfazer(), passos);
}

#[test]
fn duas_copias_do_mesmo_codigo_e_dois_moveis_atualizam_num_passo_so() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let cat43 = catalogo(dobradica(43.0, 1, "Dobradiça de caneco", &[]));
    let mut s = Sessao::nova();
    s.inserir_movel_com_medidas(&pedido(), &cat37, [None; 2])
        .expect("o primeiro móvel");
    s.inserir_movel_com_medidas(&pedido(), &cat41, [None; 2])
        .expect("o segundo móvel");
    assert_eq!(
        copias(&s, "DOB-35").len(),
        2,
        "duas cópias, de regras diferentes"
    );

    let passos = s.historico().passos_desfazer();
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat43, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 2);
    assert_eq!(ensaio.moveis.len(), 2);
    assert_eq!(
        s.atualizar_ferragens(&cat43, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(2)
    );
    assert_eq!(s.historico().passos_desfazer(), passos + 1, "um passo só");
    assert!(copias(&s, "DOB-35").iter().all(|c| c.regra == regra(43.0)));
}

#[test]
fn copia_que_so_difere_nos_codigos_atualiza_sem_recalcular_e_a_conta_zera() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let com_codigo = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[("Leo", "123")]));
    let (mut s, _) = sessao(&cat37);
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&com_codigo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(ensaio.moveis.is_empty(), "sem recálculo");
    assert!(
        ensaio.ferragens[0]
            .mudancas
            .iter()
            .any(|m| m.nome == "Códigos em outros sistemas"),
        "{:?}",
        ensaio.ferragens[0].mudancas
    );
    assert_eq!(
        s.atualizar_ferragens(&com_codigo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(
        s.codigos_desatualizados(&com_codigo),
        ResumoDosCodigos::default()
    );
}

#[test]
fn ferragem_de_tabela_diferente_com_codigo_novo_zera_a_conta_depois_de_atualizar() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let novo41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[("Leo", "123")]));
    let (mut s, _) = sessao(&cat37);

    let antes = s.codigos_desatualizados(&novo41);
    assert_eq!(
        (antes.com_outra_medida, antes.ferragens_com_outra_medida),
        (1, 1)
    );

    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(
        s.atualizar_ferragens(&novo41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(
        s.codigos_desatualizados(&novo41),
        ResumoDosCodigos::default()
    );
}

#[test]
fn revisao_menor_so_na_revisao_nao_aparece_e_nao_muda_com_todas() {
    let rev3 = catalogo(dobradica(37.0, 3, "Dobradiça de caneco", &[]));
    let rev1 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&rev3);
    let antes = s.projeto().clone();

    let todas = s
        .ensaiar_atualizacao_das_ferragens(&rev1, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(todas, EnsaioDaAtualizacao::default(), "nenhuma lista");
    assert_eq!(
        s.atualizar_ferragens(&rev1, &AlvoDaAtualizacao::Todas, &todas),
        Ok(0)
    );
    assert_eq!(*s.projeto(), antes, "a revisão do projeto não desce");
    assert_eq!(copias(&s, "DOB-35")[0].revisao, 3);

    // Com `Uma` a pessoa escolheu a ferragem: a revisão menor não impede.
    let uma = AlvoDaAtualizacao::Uma("DOB-35".into());
    let escolhida = s
        .ensaiar_atualizacao_das_ferragens(&rev1, &uma)
        .expect("a prévia da escolhida");
    assert_eq!(escolhida.ferragens.len(), 1);
    assert_eq!(s.atualizar_ferragens(&rev1, &uma, &escolhida), Ok(1));
    assert_eq!(copias(&s, "DOB-35")[0].revisao, 1);
}

#[test]
fn nome_do_passo_segue_o_alvo_e_nao_a_quantidade_de_copias() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let cat43 = catalogo(dobradica(43.0, 1, "Dobradiça de caneco", &[]));
    // Duas cópias do mesmo código, de regras diferentes (uma por móvel).
    let duas = || {
        let mut s = Sessao::nova();
        s.inserir_movel_com_medidas(&pedido(), &cat37, [None; 2])
            .expect("o primeiro móvel");
        s.inserir_movel_com_medidas(&pedido(), &cat41, [None; 2])
            .expect("o segundo móvel");
        s
    };

    let mut s = duas();
    assert_eq!(copias(&s, "DOB-35").len(), 2);
    let uma = AlvoDaAtualizacao::Uma("DOB-35".into());
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat43, &uma)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 2);
    assert_eq!(s.atualizar_ferragens(&cat43, &uma, &ensaio), Ok(2));
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Atualizar Dobradiça de caneco pelo catálogo")
    );

    let mut s = duas();
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat43, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(
        s.atualizar_ferragens(&cat43, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(2)
    );
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Atualizar as ferragens pelo catálogo")
    );
}

/// A corrediça (`COR-45`) com o comprimento máximo `maximo_mm`.
fn corredica(maximo_mm: f64) -> ItemFerragem {
    let regra = RegraCorredicaTelescopica {
        comprimento_maximo: Medida::de_mm(maximo_mm).expect("medida válida"),
        ..RegraCorredicaTelescopica::default()
    };
    ItemFerragem {
        nome: "Corrediça telescópica".into(),
        tipo: "corrediça".into(),
        ..item("COR-45", 1, RegraFuracao::CorredicaTelescopica(regra))
    }
}

/// O catálogo com a corrediça de `maximo_mm`, o minifix com a regra dada e a dobradiça de 37 mm.
fn catalogo_com_gaveta(maximo_mm: f64, minifix: RegraFuracao) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, minifix),
            dobradica(37.0, 1, "Dobradiça de caneco", &[]),
            corredica(maximo_mm),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O minifix cuja tabela do tambor só serve a chapas de 25 mm para cima.
fn minifix_so_a_partir_de_25() -> RegraFuracao {
    RegraFuracao::Minifix(RegraMinifix {
        profundidade_tambor: vec![ProfundidadeTambor {
            espessura_minima: Medida::de_mm(25.0).expect("medida válida"),
            profundidade: Medida::de_mm(12.5).expect("medida válida"),
        }],
        ..RegraMinifix::default()
    })
}

/// Uma sessão com o móvel de `sessao` e um gaveteiro de 3 gavetas na segunda parte do vão (como
/// em `tests/movel.rs`, `dividir_juntar_prateleiras_gaveteiro_e_frentes`).
fn com_gaveteiro(cat: &CatalogoDaEmpresa) -> (Sessao, Id<Movel>) {
    let (mut s, m) = sessao(cat);
    let raiz = s
        .projeto()
        .obter(m)
        .expect("o móvel")
        .receita
        .as_ref()
        .expect("com receita")
        .trechos[0]
        .interior
        .no;
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: raiz,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .expect("divide o vão");
    let segunda = s.parametros_do_movel(m).expect("os parâmetros").vaos[2].no;
    let corredica = s
        .trazer_item_do_catalogo(cat, "COR-45")
        .expect("a corrediça do catálogo");
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarGaveteiro {
            no: segunda,
            gavetas: 3,
            corredica,
            puxador: None,
        },
    )
    .expect("o gaveteiro");
    (s, m)
}

/// O comprimento nominal da corrediça no móvel: L, a profundidade das peças da gaveta em Y.
fn comprimento_da_corredica(s: &Sessao, m: Id<Movel>) -> Medida {
    let p = s.projeto();
    p.ferragens_do_movel(m)
        .find(|(_, f)| p.obter(f.item).is_some_and(|i| i.codigo == "COR-45"))
        .and_then(|(_, f)| f.comprimento_nominal)
        .expect("a corrediça com comprimento nominal")
}

/// Os ajustes manuais na lateral de índice 0 da gaveta: somar -(L - 80 mm) na medida que mede L, e
/// deslocar 1 mm em Y. Recalcula o móvel com eles.
fn com_ajuste_na_lateral(s: Sessao, m: Id<Movel>) -> Sessao {
    let l = comprimento_da_corredica(&s, m);
    let mut projeto = s.projeto().clone();
    let (chave, campo) = {
        let (_, lateral) = projeto
            .chapas_do_movel(m)
            .find(|(_, c)| {
                c.chave()
                    .is_some_and(|k| k.papel == Papel::LateralGaveta && k.indice == 0)
            })
            .expect("a lateral de índice 0 da gaveta");
        let [comp, larg, _] = dims(lateral);
        let campo = if (comp - l.mm()).abs() < 0.01 {
            Campo::Comprimento
        } else if (larg - l.mm()).abs() < 0.01 {
            Campo::Largura
        } else {
            panic!(
                "nenhuma medida da lateral é L: {comp} x {larg}, L = {} mm",
                l.mm()
            );
        };
        (lateral.chave().expect("a chave da lateral").clone(), campo)
    };
    let mut movel = projeto.obter(m).expect("o móvel").clone();
    movel.ajustes.push(Ajuste {
        alvo: Alvo::Chapa(chave.clone()),
        mudanca: Mudanca::Medida {
            campo,
            valor: Valor::Somar(Medida::de_mm(80.0 - l.mm()).expect("medida válida")),
        },
    });
    movel.ajustes.push(Ajuste {
        alvo: Alvo::Chapa(chave),
        mudanca: Mudanca::Deslocar {
            dx: Medida::ZERO,
            dy: Medida::de_mm(1.0).expect("medida válida"),
            dz: Medida::ZERO,
        },
    });
    projeto
        .transacao("Ajustar a lateral da gaveta", |tx| {
            tx.substituir(m, movel)?;
            Ok(())
        })
        .expect("o ajuste");
    chapas::recalcular_movel(&mut projeto, m, &mut IdsAleatorios)
        .expect("recalcula o móvel com o ajuste");
    Sessao::com_projeto(projeto)
}

#[test]
fn ajuste_manual_que_nao_cabe_mais_recusa_com_o_nome_do_movel_e_projeto_fica_igual() {
    let base = catalogo_com_gaveta(5000.0, RegraFuracao::minifix());
    let (s0, m) = com_gaveteiro(&base);
    let mut s = com_ajuste_na_lateral(s0, m);
    let l = comprimento_da_corredica(&s, m).mm();
    assert!(l >= 400.0, "L = {l} mm: é preciso espaço para L - 150");
    let nome = s.projeto().obter(m).expect("o móvel").nome.clone();
    let antes = s.projeto().clone();

    // Corrediça com o máximo em L - 50 (a peça ficaria com 30 mm) e em L - 150 (a conta daria negativo).
    for menos in [50.0, 150.0] {
        let cat = catalogo_com_gaveta(l - menos, RegraFuracao::minifix());
        let frase = match s.ensaiar_atualizacao_das_ferragens(&cat, &AlvoDaAtualizacao::Todas) {
            Err(ErroEdicao::AtualizarFerragens(frase)) => frase,
            outro => panic!("L - {menos}: a prévia devia recusar, veio {outro:?}"),
        };
        assert!(
            frase.contains(&format!("O móvel {nome} não pôde ser recalculado")),
            "{frase}"
        );
        assert!(frase.contains("não cabe na medida nova"), "{frase}");
        assert_eq!(
            s.atualizar_ferragens(
                &cat,
                &AlvoDaAtualizacao::Todas,
                &EnsaioDaAtualizacao::default()
            ),
            Err(ErroEdicao::AtualizarFerragens(frase))
        );
        assert_eq!(
            *s.projeto(),
            antes,
            "L - {menos}: o projeto fica como estava"
        );
    }

    // Sem os ajustes, a mesma troca (L - 50) é aceita e conta as medidas que mudam.
    let (mut sem, _) = com_gaveteiro(&base);
    let cat = catalogo_com_gaveta(l - 50.0, RegraFuracao::minifix());
    let ensaio = sem
        .ensaiar_atualizacao_das_ferragens(&cat, &AlvoDaAtualizacao::Todas)
        .expect("a prévia sem ajuste");
    assert_eq!(ensaio.moveis.len(), 1, "{:?}", ensaio.moveis);
    assert!(
        ensaio.moveis[0].chapas_de_outra_medida > 0,
        "{:?}",
        ensaio.moveis[0]
    );
    assert!(
        ensaio.moveis[0].ferragens_de_outro_comprimento > 0,
        "{:?}",
        ensaio.moveis[0]
    );
    assert_eq!(
        sem.atualizar_ferragens(&cat, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
}

#[test]
fn pendencia_nova_que_nao_recusa_aparece_na_previa_e_o_comando_aplica() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    // O minifix do catálogo só serve a chapas de 25 mm para cima: o móvel tem chapa de 18 mm.
    let novo = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, minifix_so_a_partir_de_25()),
            dobradica(37.0, 1, "Dobradiça de caneco", &[]),
        ],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia é Ok: a pendência não recusa");
    assert_eq!(ensaio.moveis.len(), 1, "{:?}", ensaio.moveis);
    assert!(
        !ensaio.moveis[0].pendencias_novas.is_empty(),
        "{:?}",
        ensaio.moveis[0]
    );
    assert_eq!(
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(copias(&s, "MINIFIX")[0].regra, minifix_so_a_partir_de_25());
}

#[test]
fn ferragem_posta_a_mao_sem_furo_recusa_com_a_frase_fixa_e_projeto_fica_igual() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (s0, m) = sessao(&cat37);
    // Uma ferragem do minifix posta à mão, unindo as chapas que o motor já pôs para o minifix.
    let mut p = s0.projeto().clone();
    let minifix = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.codigo == "MINIFIX")
        .map(|(id, _)| id)
        .expect("o minifix no projeto");
    let gerada = p
        .ferragens_do_movel(m)
        .find(|(_, f)| f.item == minifix)
        .map(|(_, f)| f.clone())
        .expect("o minifix gerado");
    let manual = FerragemAplicada {
        origem: Origem::Manual,
        posicao: Medida::de_mm(300.0).expect("medida válida"),
        comprimento_nominal: None,
        etiquetas: Vec::new(),
        ..gerada
    };
    p.transacao("Ferragem posta à mão", |tx| {
        tx.inserir(manual);
        Ok(())
    })
    .expect("a ferragem à mão");
    let (resumo, _) = chapas::recalcular_movel(&mut p, m, &mut IdsAleatorios)
        .expect("recalcula com a ferragem à mão");
    assert!(
        !resumo
            .pendencias
            .iter()
            .any(|x| x.codigo == CodigoPendencia::RegraNaoServe),
        "com a regra atual, a ferragem à mão tem furo: {:?}",
        resumo.pendencias
    );

    let mut s = Sessao::com_projeto(p);
    let antes = s.projeto().clone();
    let nome = s.projeto().obter(m).expect("o móvel").nome.clone();
    let novo = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, minifix_so_a_partir_de_25()),
            dobradica(37.0, 1, "Dobradiça de caneco", &[]),
        ],
        ..CatalogoDaEmpresa::default()
    };
    let frase = match s.ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas) {
        Err(ErroEdicao::AtualizarFerragens(frase)) => frase,
        outro => panic!("a prévia devia recusar, veio {outro:?}"),
    };
    assert_eq!(
        frase,
        format!(
            "O móvel {nome} não pôde ser recalculado: uma ferragem posta à mão ficaria sem furo com a medida nova. Nada foi mudado."
        )
    );
    assert!(matches!(
        s.atualizar_ferragens(
            &novo,
            &AlvoDaAtualizacao::Todas,
            &EnsaioDaAtualizacao::default()
        ),
        Err(ErroEdicao::AtualizarFerragens(_))
    ));
    assert_eq!(*s.projeto(), antes, "o projeto fica como estava");
}

/// O catálogo com a dobradiça de `calco` e a marca `data` na ficha.
fn catalogo_com_marca(calco: f64, data: &str) -> CatalogoDaEmpresa {
    let mut d = dobradica(calco, 1, "Dobradiça de caneco", &[]);
    d.conferido_em = Some(marca(data));
    catalogo(d)
}

#[test]
fn regra_trocada_com_a_mesma_marca_desfaz_e_refaz_sem_apagar_a_conferencia() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    let _ = s.tomar_registros();
    let sem_marca = s.projeto().clone();
    assert_eq!(
        s.conferir_ferragem("DOB-35", &regra(37.0), Some(marca("2026-12-24"))),
        Ok(1)
    );
    let conferida = s.projeto().clone();
    let cat41 = catalogo_com_marca(41.0, "2026-12-24");
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    let atualizada = s.projeto().clone();
    assert_eq!(conferidos(&s, "DOB-35"), vec![Some(marca("2026-12-24"))]);
    assert_eq!(copias(&s, "DOB-35")[0].regra, regra(41.0));

    // Desfazer o passo de atualizar: a conferência fica, o projeto volta como estava antes dele.
    assert!(s.desfazer().is_some());
    assert_eq!(
        *s.projeto(),
        conferida,
        "desfazer não pode apagar a conferência"
    );
    assert!(s.refazer().is_some());
    assert_eq!(*s.projeto(), atualizada, "refazer dá o projeto de depois");

    // Desfazer os dois passos (atualizar e conferir) e refazer os dois.
    assert!(s.desfazer().is_some());
    assert!(s.desfazer().is_some());
    assert_eq!(*s.projeto(), sem_marca);
    assert!(s.refazer().is_some());
    assert!(s.refazer().is_some());
    assert_eq!(*s.projeto(), atualizada);
}

#[test]
fn visto_diferente_com_a_mesma_marca_recusa_e_o_projeto_fica_igual() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    assert_eq!(
        s.conferir_ferragem("DOB-35", &regra(37.0), Some(marca("2026-12-24"))),
        Ok(1)
    );
    let antes = s.projeto().clone();
    let cat41 = catalogo_com_marca(41.0, "2026-12-24");
    assert!(matches!(
        s.atualizar_ferragens(
            &cat41,
            &AlvoDaAtualizacao::Todas,
            &EnsaioDaAtualizacao::default()
        ),
        Err(ErroEdicao::AtualizarFerragens(_))
    ));
    assert_eq!(*s.projeto(), antes, "o projeto fica como estava");
}

#[test]
fn registros_da_fila_aplicados_na_ordem_dao_o_projeto_de_depois() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat37);
    let _ = s.tomar_registros();
    let antes = s.projeto().clone();
    assert_eq!(
        s.conferir_ferragem("DOB-35", &regra(37.0), Some(marca("2026-12-24"))),
        Ok(1)
    );
    let cat41 = catalogo_com_marca(41.0, "2026-12-24");
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(
        s.atualizar_ferragens(&cat41, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    let registros = s.tomar_registros();
    let mut copia = antes;
    for r in &registros {
        copia.aplicar(r).expect("o registro confere na ordem");
    }
    assert_eq!(copia, *s.projeto());
}

/// A dobradiça de caneco com a quantidade de furos dada em toda altura.
fn dobradica_com_quantidade(quantidade: u8) -> ItemFerragem {
    let mut d = dobradica(37.0, 1, "Dobradiça de caneco", &[]);
    if let RegraFuracao::DobradicaCaneco(r) = &mut d.regra {
        r.quantidade = TabelaQuantidade(vec![FaixaQuantidade {
            ate: None,
            quantidade,
        }]);
    }
    d
}

#[test]
fn ferragem_posta_a_mao_que_ja_estava_sem_furo_nao_trava_a_troca_da_dobradica() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (s0, m) = sessao(&cat37);
    let mut p = s0.projeto().clone();
    let minifix = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.codigo == "MINIFIX")
        .map(|(id, _)| id)
        .expect("o minifix no projeto");
    let gerada = p
        .ferragens_do_movel(m)
        .find(|(_, f)| f.item == minifix)
        .map(|(_, f)| f.clone())
        .expect("o minifix gerado");
    // Com a regra que só serve a partir de 25 mm, o minifix posto à mão já nasce sem furo.
    let so_25 = minifix_so_a_partir_de_25();
    p.transacao("Regra do minifix", |tx| {
        tx.alterar(minifix, |i| i.regra = so_25.clone())
    })
    .expect("a regra");
    let manual = FerragemAplicada {
        origem: Origem::Manual,
        posicao: Medida::de_mm(300.0).expect("medida válida"),
        comprimento_nominal: None,
        etiquetas: Vec::new(),
        ..gerada
    };
    let (id_manual, _) = p
        .transacao("Ferragem posta à mão", |tx| Ok(tx.inserir(manual)))
        .expect("a ferragem à mão");
    // Recalcular um clone mostra a pendência da ferragem à mão, que não tem furo.
    let mut recalculado = p.clone();
    let (resumo, _) =
        chapas::recalcular_movel(&mut recalculado, m, &mut IdsAleatorios).expect("recalcula");
    assert!(
        resumo
            .pendencias
            .iter()
            .any(|x| x.codigo == CodigoPendencia::RegraNaoServe
                && x.alvo.is_none()
                && x.mensagem.contains(&id_manual.to_string())),
        "a ferragem à mão sem furo: {:?}",
        resumo.pendencias
    );

    let mut s = Sessao::com_projeto(p);
    let novo = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, minifix_so_a_partir_de_25()),
            dobradica(41.0, 1, "Dobradiça de caneco", &[]),
        ],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia não recusa: a ferragem à mão já estava sem furo");
    assert_eq!(ensaio.ferragens.len(), 1, "só a dobradiça muda");
    assert_eq!(ensaio.ferragens[0].codigo, "DOB-35");
    let id_texto = id_manual.to_string();
    assert!(
        ensaio
            .moveis
            .iter()
            .flat_map(|m| &m.pendencias_novas)
            .all(|linha| !linha.contains(&id_texto)),
        "nenhuma linha traz o id da ferragem: {:?}",
        ensaio.moveis
    );
    assert_eq!(
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(copias(&s, "DOB-35")[0].regra, regra(41.0));
}

#[test]
fn ajuste_na_terceira_dobradica_deixa_de_valer_quando_a_tabela_passa_de_3_para_2() {
    let cat3 = catalogo(dobradica_com_quantidade(3));
    let (s0, m) = sessao(&cat3);
    let mut p = s0.projeto().clone();
    let terceira = p
        .ferragens_do_movel(m)
        .find(|(_, f)| {
            p.obter(f.item).is_some_and(|i| i.codigo == "DOB-35")
                && f.chave().is_some_and(|k| k.indice == 2)
        })
        .and_then(|(_, f)| f.chave().cloned())
        .expect("a terceira dobradiça");
    let mut movel = p.obter(m).expect("o móvel").clone();
    movel.ajustes.push(Ajuste {
        alvo: Alvo::Ferragem(terceira),
        mudanca: Mudanca::Deslocar {
            dx: Medida::ZERO,
            dy: Medida::de_mm(1.0).expect("medida válida"),
            dz: Medida::ZERO,
        },
    });
    p.transacao("Ajustar a terceira dobradiça", |tx| {
        tx.substituir(m, movel)
    })
    .expect("o ajuste");
    chapas::recalcular_movel(&mut p, m, &mut IdsAleatorios).expect("recalcula com o ajuste");
    let mut s = Sessao::com_projeto(p);
    let cat2 = catalogo(dobradica_com_quantidade(2));
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat2, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.moveis.len(), 1, "{:?}", ensaio.moveis);
    assert_eq!(
        ensaio.moveis[0].ajustes_sem_efeito, 1,
        "{:?}",
        ensaio.moveis
    );
    assert_eq!(
        s.atualizar_ferragens(&cat2, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
}

#[test]
fn revisao_menor_com_a_marca_do_catalogo_leva_a_marca_e_fica_na_revisao_do_projeto() {
    let rev3 = catalogo(dobradica(37.0, 3, "Dobradiça de caneco", &[]));
    let mut d1 = dobradica(37.0, 1, "Dobradiça de caneco", &[]);
    d1.conferido_em = Some(marca("2026-12-24"));
    let rev1 = catalogo(d1);
    let (mut s, _) = sessao(&rev3);
    assert_eq!(conferidos(&s, "DOB-35"), vec![None]);
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&rev1, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 1);
    assert_eq!(
        (
            ensaio.ferragens[0].revisao_antes,
            ensaio.ferragens[0].revisao_depois
        ),
        (3, 3),
        "a revisão do projeto não desce"
    );
    assert_eq!(
        s.atualizar_ferragens(&rev1, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(copias(&s, "DOB-35")[0].revisao, 3);
    assert_eq!(conferidos(&s, "DOB-35"), vec![Some(marca("2026-12-24"))]);
}

#[test]
fn ferragem_que_une_chapas_de_dois_moveis_fica_de_fora_pelo_livre() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let mut s = Sessao::nova();
    let (m1, _) = s
        .inserir_movel_com_medidas(&pedido(), &cat37, [None; 2])
        .expect("o primeiro móvel");
    let (m2, _) = s
        .inserir_movel_com_medidas(&pedido(), &cat37, [None; 2])
        .expect("o segundo móvel");
    let mut p = s.projeto().clone();
    let gerada = p
        .ferragens_do_movel(m1)
        .find(|(_, f)| p.obter(f.item).is_some_and(|i| i.codigo == "DOB-35"))
        .map(|(_, f)| f.clone())
        .expect("a dobradiça do primeiro móvel");
    let chapa_do_segundo = p
        .chapas_do_movel(m2)
        .map(|(id, _)| id)
        .next()
        .expect("uma chapa do segundo móvel");
    // Uma dobradiça posta à mão une a lateral do primeiro móvel a uma chapa do segundo.
    let manual = FerragemAplicada {
        origem: Origem::Manual,
        movel: m1,
        chapas: vec![gerada.chapas[0], chapa_do_segundo],
        ..gerada
    };
    p.transacao("Dobradiça posta à mão", |tx| {
        tx.inserir(manual);
        Ok(())
    })
    .expect("a dobradiça à mão");
    // O segundo móvel fica livre: as peças e ferragens dele viram manuais, e a receita sai.
    let chapas2: Vec<_> = p.chapas_do_movel(m2).map(|(id, _)| id).collect();
    let ferragens2: Vec<_> = p.ferragens_do_movel(m2).map(|(id, _)| id).collect();
    p.transacao("Tornar livre", |tx| {
        for f in &ferragens2 {
            tx.alterar(*f, |f: &mut FerragemAplicada| f.origem = Origem::Manual)?;
        }
        for c in &chapas2 {
            tx.alterar(*c, |c: &mut Chapa| c.origem = Origem::Manual)?;
        }
        tx.alterar(m2, |mv: &mut Movel| mv.receita = None)?;
        Ok(())
    })
    .expect("o móvel livre");
    let nome_do_livre = p.obter(m2).expect("o móvel").nome.clone();
    let s = Sessao::com_projeto(p);
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(
        ensaio
            .de_fora
            .iter()
            .any(|f| f.codigo == "DOB-35"
                && f.motivo == MotivoDeFora::MovelLivre(nome_do_livre.clone())),
        "{:?}",
        ensaio.de_fora
    );
    assert!(ensaio.ferragens.is_empty(), "a dobradiça fica de fora");
}

#[test]
fn duas_ferragens_de_codigos_diferentes_atualizam_num_passo_so() {
    let cat = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (mut s, _) = sessao(&cat);
    let antes = s.projeto().clone();
    let novo = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            ItemFerragem {
                nome: "Minifix novo".into(),
                ..item("MINIFIX", 1, RegraFuracao::minifix())
            },
            ItemFerragem {
                nome: "Dobradiça nova".into(),
                ..dobradica(37.0, 1, "Dobradiça de caneco", &[])
            },
        ],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 2);
    assert_eq!(
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(2)
    );
    assert_eq!(copias(&s, "MINIFIX")[0].nome, "Minifix novo");
    assert_eq!(copias(&s, "DOB-35")[0].nome, "Dobradiça nova");
    assert!(s.desfazer().is_some());
    assert_eq!(*s.projeto(), antes, "um desfazer volta as duas");
}

#[test]
fn ferragem_de_canto_que_troca_de_tipo_fica_de_fora_como_outro_modelo() {
    let mut p = Projeto::novo("teste");
    p.transacao("Ferragem de canto", |tx| {
        tx.inserir(item("CAR-1", 1, RegraFuracao::carrossel()));
        Ok(())
    })
    .expect("o item");
    let s = Sessao::com_projeto(p);
    let novo = CatalogoDaEmpresa {
        itens: vec![item("CAR-1", 1, RegraFuracao::meia_lua())],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert!(
        ensaio
            .de_fora
            .iter()
            .any(|f| f.codigo == "CAR-1" && f.motivo == MotivoDeFora::OutroModelo),
        "{:?}",
        ensaio.de_fora
    );
    assert!(ensaio.ferragens.is_empty());
}

#[test]
fn motor_anterior_marca_a_receita_gerada_por_um_motor_menor() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let cat41 = catalogo(dobradica(41.0, 1, "Dobradiça de caneco", &[]));
    for (motor, esperado) in [
        (chapas::VERSAO_MOTOR - 1, true),
        (chapas::VERSAO_MOTOR, false),
    ] {
        let (s0, m) = sessao(&cat37);
        let mut p = s0.projeto().clone();
        let mut movel = p.obter(m).expect("o móvel").clone();
        movel.receita.as_mut().expect("o móvel tem receita").motor = motor;
        p.transacao("Versão do motor da receita", |tx| tx.substituir(m, movel))
            .expect("a receita");
        let s = Sessao::com_projeto(p);
        let ensaio = s
            .ensaiar_atualizacao_das_ferragens(&cat41, &AlvoDaAtualizacao::Todas)
            .expect("a prévia");
        assert_eq!(ensaio.moveis.len(), 1);
        assert_eq!(ensaio.moveis[0].motor_anterior, esperado, "motor {motor}");
    }
}

/// A corrediça (`COR-45`) com a faixa de `minimo_mm` a `maximo_mm`.
fn corredica_na_faixa(minimo_mm: f64, maximo_mm: f64) -> ItemFerragem {
    let regra = RegraCorredicaTelescopica {
        comprimento_minimo: Medida::de_mm(minimo_mm).expect("medida válida"),
        comprimento_maximo: Medida::de_mm(maximo_mm).expect("medida válida"),
        ..RegraCorredicaTelescopica::default()
    };
    ItemFerragem {
        nome: "Corrediça telescópica".into(),
        tipo: "corrediça".into(),
        ..item("COR-45", 1, RegraFuracao::CorredicaTelescopica(regra))
    }
}

/// O catálogo do móvel com gaveteiro e a corrediça de `minimo_mm` a `maximo_mm`.
fn catalogo_com_corredica_na_faixa(minimo_mm: f64, maximo_mm: f64) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, RegraFuracao::minifix()),
            dobradica(37.0, 1, "Dobradiça de caneco", &[]),
            corredica_na_faixa(minimo_mm, maximo_mm),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// Quantas ferragens postas à mão o projeto tem.
fn manuais(p: &Projeto) -> usize {
    p.ferragens()
        .iter()
        .filter(|(_, f)| f.origem == Origem::Manual)
        .count()
}

#[test]
fn ferragem_posta_a_mao_numa_caixa_que_nao_cabe_mais_sai_com_a_chapa_e_o_desfazer_a_devolve() {
    let base = catalogo_com_gaveta(5000.0, RegraFuracao::minifix());
    let (s0, m) = com_gaveteiro(&base);
    // Nenhum minifix gerado une duas peças da caixa da gaveta: a ferragem à mão une a lateral e a
    // contrafrente da gaveta de índice 0.
    let mut p = s0.projeto().clone();
    let lateral = p
        .chapas_do_movel(m)
        .find(|(_, c)| {
            c.chave()
                .is_some_and(|k| k.papel == Papel::LateralGaveta && k.indice == 0)
        })
        .map(|(id, _)| id)
        .expect("a lateral 0 da gaveta");
    let contrafrente = p
        .chapas_do_movel(m)
        .find(|(_, c)| {
            c.chave()
                .is_some_and(|k| k.papel == Papel::ContrafrenteGaveta && k.indice == 0)
        })
        .map(|(id, _)| id)
        .expect("a contrafrente 0 da gaveta");
    let minifix = p
        .itens_ferragem()
        .iter()
        .find(|(_, i)| i.codigo == "MINIFIX")
        .map(|(id, _)| id)
        .expect("o minifix no projeto");
    let gerada = p
        .ferragens_do_movel(m)
        .find(|(_, f)| f.item == minifix)
        .map(|(_, f)| f.clone())
        .expect("o minifix gerado");
    let manual = FerragemAplicada {
        origem: Origem::Manual,
        chapas: vec![lateral, contrafrente],
        posicao: Medida::de_mm(300.0).expect("medida válida"),
        comprimento_nominal: None,
        etiquetas: Vec::new(),
        ..gerada
    };
    p.transacao("Ferragem posta à mão na caixa da gaveta", |tx| {
        tx.inserir(manual);
        Ok(())
    })
    .expect("a ferragem à mão");
    chapas::recalcular_movel(&mut p, m, &mut IdsAleatorios)
        .expect("recalcula com a ferragem à mão");

    let mut s = Sessao::com_projeto(p);
    assert_eq!(manuais(s.projeto()), 1, "a ferragem à mão está no projeto");
    let antes = s.projeto().clone();

    // A corrediça de 900 a 1000 mm não cabe na profundidade do vão: o motor não gera a caixa da
    // gaveta, as chapas saem e a ferragem à mão, que une duas delas, sai junto.
    let novo = catalogo_com_corredica_na_faixa(900.0, 1000.0);
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia é Ok: a pendência não recusa e a ferragem à mão sai com a chapa");
    assert_eq!(ensaio.moveis.len(), 1, "{:?}", ensaio.moveis);
    let movel = &ensaio.moveis[0];
    assert!(movel.chapas_removidas > 0, "{movel:?}");
    assert_eq!(movel.manuais_removidos, 1, "{movel:?}");
    assert!(!movel.pendencias_novas.is_empty(), "{movel:?}");

    assert_eq!(
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(1)
    );
    assert_eq!(manuais(s.projeto()), 0, "a ferragem à mão saiu com a chapa");
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Atualizar as ferragens pelo catálogo")
    );
    assert_eq!(
        *s.projeto(),
        antes,
        "o desfazer devolve o projeto igual, com a ferragem à mão de volta"
    );
    assert_eq!(manuais(s.projeto()), 1);
}

/// O catálogo com o minifix, a dobradiça de 37 mm e o `MIN-MANUAL` (um minifix que só a ferragem
/// posta à mão usa), com o diâmetro do tambor dado.
fn catalogo_com_minifix_manual(diametro_tambor_mm: f64) -> CatalogoDaEmpresa {
    let regra = RegraMinifix {
        diametro_tambor: Medida::de_mm(diametro_tambor_mm).expect("medida válida"),
        ..RegraMinifix::default()
    };
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, RegraFuracao::minifix()),
            dobradica(37.0, 1, "Dobradiça de caneco", &[]),
            item("MIN-MANUAL", 1, RegraFuracao::Minifix(regra)),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

#[test]
fn ferragem_que_so_a_uniao_entre_moveis_usa_fica_de_fora_pelo_livre() {
    let cat = catalogo_com_minifix_manual(15.0);
    let mut s = Sessao::nova();
    let (m1, _) = s
        .inserir_movel_com_medidas(&pedido(), &cat, [None; 2])
        .expect("o primeiro móvel, com receita");
    let (m2, _) = s
        .inserir_movel_com_medidas(&pedido(), &cat, [None; 2])
        .expect("o segundo móvel");
    let min_manual = s
        .trazer_item_do_catalogo(&cat, "MIN-MANUAL")
        .expect("o MIN-MANUAL no projeto");
    let mut p = s.projeto().clone();
    let gerada = p
        .ferragens_do_movel(m1)
        .find(|(_, f)| p.obter(f.item).is_some_and(|i| i.codigo == "DOB-35"))
        .map(|(_, f)| f.clone())
        .expect("a dobradiça do primeiro móvel");
    let chapa_do_primeiro = p
        .chapas_do_movel(m1)
        .map(|(id, _)| id)
        .next()
        .expect("uma chapa do primeiro móvel");
    let chapa_do_segundo = p
        .chapas_do_movel(m2)
        .map(|(id, _)| id)
        .next()
        .expect("uma chapa do segundo móvel");
    // Só a ferragem posta à mão usa o MIN-MANUAL: ela une uma chapa do móvel com receita a uma do
    // móvel que vai ficar livre.
    let manual = FerragemAplicada {
        origem: Origem::Manual,
        movel: m1,
        item: min_manual,
        chapas: vec![chapa_do_primeiro, chapa_do_segundo],
        ..gerada
    };
    p.transacao("Minifix posto à mão entre móveis", |tx| {
        tx.inserir(manual);
        Ok(())
    })
    .expect("o minifix à mão");
    // O segundo móvel fica livre: a receita sai e as peças e ferragens viram manuais.
    let chapas2: Vec<_> = p.chapas_do_movel(m2).map(|(id, _)| id).collect();
    let ferragens2: Vec<_> = p.ferragens_do_movel(m2).map(|(id, _)| id).collect();
    p.transacao("Tornar livre", |tx| {
        for f in &ferragens2 {
            tx.alterar(*f, |f: &mut FerragemAplicada| f.origem = Origem::Manual)?;
        }
        for c in &chapas2 {
            tx.alterar(*c, |c: &mut Chapa| c.origem = Origem::Manual)?;
        }
        tx.alterar(m2, |mv: &mut Movel| mv.receita = None)?;
        Ok(())
    })
    .expect("o móvel livre");
    let nome_do_livre = p.obter(m2).expect("o móvel").nome.clone();

    // O MIN-MANUAL muda de tambor. Nenhum móvel com receita o usa: só a união com o móvel livre o
    // liga a um móvel, e por isso ele fica de fora por causa do livre.
    let mut s = Sessao::com_projeto(p);
    let antes = s.projeto().clone();
    let novo = catalogo_com_minifix_manual(16.0);
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(
        ensaio.de_fora.len(),
        1,
        "só o MIN-MANUAL muda: {:?}",
        ensaio.de_fora
    );
    assert!(
        ensaio.de_fora.iter().any(|f| f.codigo == "MIN-MANUAL"
            && f.motivo == MotivoDeFora::MovelLivre(nome_do_livre.clone())),
        "{:?}",
        ensaio.de_fora
    );
    assert!(ensaio.ferragens.is_empty(), "{:?}", ensaio.ferragens);
    assert_eq!(
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio),
        Ok(0)
    );
    assert_eq!(*s.projeto(), antes, "nada muda");
}

#[test]
fn ferragem_posta_a_mao_que_ja_nao_serve_recusa_com_a_frase_de_corrigir_e_projeto_fica_igual() {
    // Gaveteiro com corrediça (COR-45). A corrediça gerada vira "posta à mão" (origem Manual): o furo
    // dela, gravado nas laterais da gaveta, fica como está. O minifix e a dobradiça não conferem a
    // posição; a corrediça confere (`SemFuros`, quando nenhum furo cabe), e nela a peça afastada se vê.
    let base = catalogo_com_gaveta(5000.0, RegraFuracao::minifix());
    let (s0, m) = com_gaveteiro(&base);
    let mut p = s0.projeto().clone();
    let id_manual = p
        .ferragens_do_movel(m)
        .find(|(_, f)| p.obter(f.item).is_some_and(|i| i.codigo == "COR-45"))
        .map(|(id, _)| id)
        .expect("a corrediça gerada");
    p.transacao("Corrediça posta à mão", |tx| {
        tx.alterar(id_manual, |f: &mut FerragemAplicada| {
            f.origem = Origem::Manual;
        })?;
        Ok(())
    })
    .expect("a corrediça posta à mão");

    // A peça dela é afastada por transação, sem recalcular: o furo continua gravado, mas a ferragem
    // já não serve no lugar em que está.
    p.transacao("Afastar a ferragem à mão", |tx| {
        tx.alterar(id_manual, |f: &mut FerragemAplicada| {
            f.posicao = Medida::de_mm(5000.0).expect("medida válida");
        })?;
        Ok(())
    })
    .expect("afasta a ferragem");
    let ferragem = p.obter(id_manual).expect("a ferragem à mão");
    assert!(
        chapas::usinagens_da_ferragem(p.vista(), id_manual, ferragem).is_err(),
        "afastada, a ferragem já não tem furo que sirva"
    );

    // Troca a dobradiça (calço de 37 para 41): a recusa diz que é preciso corrigir ou tirar a ferragem.
    let mut s = Sessao::com_projeto(p);
    let antes = s.projeto().clone();
    let nome = s.projeto().obter(m).expect("o móvel").nome.clone();
    let novo = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![
            item("MINIFIX", 1, RegraFuracao::minifix()),
            dobradica(41.0, 2, "Dobradiça de caneco", &[]),
            corredica(5000.0),
        ],
        ..CatalogoDaEmpresa::default()
    };
    let frase = match s.ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas) {
        Err(ErroEdicao::AtualizarFerragens(frase)) => frase,
        outro => panic!("a prévia devia recusar, veio {outro:?}"),
    };
    assert_eq!(
        frase,
        format!(
            "O móvel {nome} não pôde ser recalculado: uma ferragem posta à mão já não serve no lugar em que está e perderia o furo; corrija ou tire essa ferragem antes. Nada foi mudado."
        )
    );
    assert!(matches!(
        s.atualizar_ferragens(
            &novo,
            &AlvoDaAtualizacao::Todas,
            &EnsaioDaAtualizacao::default()
        ),
        Err(ErroEdicao::AtualizarFerragens(_))
    ));
    assert_eq!(*s.projeto(), antes, "o projeto fica como estava");
}

#[test]
fn fura_vem_da_regra_do_catalogo_e_da_copia_quando_o_item_sumiu() {
    let cat37 = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (s, _m) = sessao(&cat37);

    // Dobradiça com calço mudando: a cópia leva e a dobradiça fura.
    let novo = catalogo(dobradica(41.0, 2, "Dobradiça de caneco", &[]));
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.ferragens.len(), 1, "{ensaio:?}");
    assert!(ensaio.ferragens[0].fura, "{ensaio:?}");
    assert!(ensaio.de_fora.is_empty(), "{ensaio:?}");

    // O código sumiu do catálogo: a cópia fica de fora, e vale a regra dela (ela fura).
    let sem_dobradica = CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18", 18), chapa("MDF-B06", 6)],
        itens: vec![item("MINIFIX", 1, RegraFuracao::minifix())],
        ..CatalogoDaEmpresa::default()
    };
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&sem_dobradica, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.de_fora.len(), 1, "{ensaio:?}");
    assert!(ensaio.de_fora[0].fura, "{ensaio:?}");

    // O catálogo tirou a furação do código: outro modelo, e a ferragem já não fura.
    let sem_furo = catalogo(item("DOB-35", 2, RegraFuracao::SemUsinagem));
    let ensaio = s
        .ensaiar_atualizacao_das_ferragens(&sem_furo, &AlvoDaAtualizacao::Todas)
        .expect("a prévia");
    assert_eq!(ensaio.de_fora.len(), 1, "{ensaio:?}");
    assert_eq!(ensaio.de_fora[0].motivo, MotivoDeFora::OutroModelo);
    assert!(!ensaio.de_fora[0].fura, "{ensaio:?}");
}

#[test]
fn copia_diferente_do_catalogo_conta_nome_e_regra_e_ignora_revisao_conferencia_e_codigo_ausente() {
    let cat = catalogo(dobradica(37.0, 1, "Dobradiça de caneco", &[]));
    let (s, _m) = sessao(&cat);
    // Igual à cópia: nada diferente.
    assert!(!s.copia_diferente_do_catalogo(&dobradica(37.0, 1, "Dobradiça de caneco", &[])));
    // Só a revisão muda: não.
    assert!(!s.copia_diferente_do_catalogo(&dobradica(37.0, 2, "Dobradiça de caneco", &[])));
    // Só a conferência muda: não.
    let conferida = ItemFerragem {
        conferido_em: Some(marca("2026-12-24")),
        ..dobradica(37.0, 1, "Dobradiça de caneco", &[])
    };
    assert!(!s.copia_diferente_do_catalogo(&conferida));
    // O nome muda: sim.
    assert!(s.copia_diferente_do_catalogo(&dobradica(37.0, 1, "Dobradiça nova", &[])));
    // A regra de furação muda: sim.
    assert!(s.copia_diferente_do_catalogo(&dobradica(41.0, 1, "Dobradiça de caneco", &[])));
    // Um código que o projeto não tem: não.
    assert!(!s.copia_diferente_do_catalogo(&item("OUTRO", 1, RegraFuracao::minifix())));
}
