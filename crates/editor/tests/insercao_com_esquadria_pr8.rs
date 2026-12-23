//! PR 8 (I1 da revisão): o móvel e o modelo livre novos não nascem fora do cômodo por causa de porta ou
//! janela. Uma porta no caminho do x da inserção dá a mesma posição que um Vão no mesmo lugar (o Vão não
//! tem esquadria, então não entra na conta da obra).

use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Abertura, Ambiente, Fase, Id, ItemFerragem, LadoReferencia, Material, Medida, Movel, Parede,
    PontoPlanta, Projeto, RegraFuracao, TipoAbertura, TipoMaterial,
};
use vista3d::ReferenciaObjeto;

/// Tolerância, em mm.
const TOL: f64 = 1e-6;

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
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
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(ambiente: Id<Ambiente>) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Aereo,
        nome: None,
        ambiente: Some(ambiente),
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: None,
        fita_frente: None,
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: None,
        dobradica: None,
        puxador: None,
        pistao: None,
        corredica: None,
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    }
}

/// Uma sala de 4000 × 3000 (paredes de 150 mm, eixo na face de dentro), com um vão de porta na parede de
/// baixo, de `tipo` (Porta ou Vão), entre x = 2800 e x = 3700.
fn sala_com(tipo: TipoAbertura) -> (Sessao, Id<Ambiente>) {
    let mut p = Projeto::novo("Sala com vão");
    let (ambiente, _) = p
        .transacao("Sala", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let cantos = [
                ((-75.0, -75.0), (4075.0, -75.0)),
                ((4075.0, -75.0), (4075.0, 3075.0)),
                ((4075.0, 3075.0), (-75.0, 3075.0)),
                ((-75.0, 3075.0), (-75.0, -75.0)),
            ];
            let mut paredes = Vec::new();
            for (a, b) in cantos {
                paredes.push(tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                }));
            }
            tx.inserir(Abertura {
                parede: paredes[0],
                tipo,
                posicao: 2800.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(ambiente)
        })
        .expect("sala");
    (Sessao::com_projeto(p), ambiente)
}

/// O x mínimo das chapas de um móvel na cena da obra.
fn x_minimo_do_movel(s: &mut Sessao, m: Id<Movel>) -> f64 {
    s.cena()
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == m))
        .map(|o| o.caixa.min[0])
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn movel_novo_nao_pula_o_comodo_por_causa_de_porta() {
    let (mut com_porta, ambiente) = sala_com(TipoAbertura::Porta);
    let movel_porta = com_porta
        .inserir_movel_de_partida(&pedido(ambiente), &catalogo())
        .expect("inserir com porta");
    let x_porta = x_minimo_do_movel(&mut com_porta, movel_porta);

    let (mut com_vao, ambiente) = sala_com(TipoAbertura::Vao);
    let movel_vao = com_vao
        .inserir_movel_de_partida(&pedido(ambiente), &catalogo())
        .expect("inserir com vão");
    let x_vao = x_minimo_do_movel(&mut com_vao, movel_vao);

    assert!(
        (x_porta - x_vao).abs() < TOL,
        "com porta o móvel vai para x={x_porta}; com vão, para x={x_vao}"
    );
    assert!(x_porta < 1000.0, "o móvel fica no cômodo (x={x_porta})");
}

#[test]
fn modelo_livre_novo_nao_pula_o_comodo_por_causa_de_porta() {
    let (mut com_porta, _) = sala_com(TipoAbertura::Porta);
    let id_porta = com_porta.inserir_modelo_livre().expect("modelo com porta");
    let x_porta = com_porta
        .projeto()
        .modelos_livres()
        .obter(id_porta)
        .expect("no projeto")
        .posicao
        .translacao[0];

    let (mut com_vao, _) = sala_com(TipoAbertura::Vao);
    let id_vao = com_vao.inserir_modelo_livre().expect("modelo com vão");
    let x_vao = com_vao
        .projeto()
        .modelos_livres()
        .obter(id_vao)
        .expect("no projeto")
        .posicao
        .translacao[0];

    assert!(
        (x_porta - x_vao).abs() < TOL,
        "com porta o modelo livre vai para x={x_porta}; com vão, para x={x_vao}"
    );
    assert!(
        x_porta < 1000.0,
        "o modelo livre fica no cômodo (x={x_porta})"
    );
}
