//! Caixa de seleção com geometria real: chapa fina e girada, móvel girado e contexto de
//! móvel. A caixa envolvente do mundo projetada (o que se usava antes) erra nesses casos.

use editor::{
    Contexto, Item, Modificadores, Sessao, TipoProjecao, VistaPronta, selecao::Retangulo,
};
use modelo::{
    Ambiente, Chapa, Fitas, Id, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial,
    Transformacao, Veio,
};
use vista3d::ReferenciaObjeto;

const L: f64 = 1000.0;
const A: f64 = 700.0;

fn mm(v: i32) -> Medida {
    Medida::de_decimos(v * 10)
}

/// Rotação de 90° em torno de X: a chapa deitada (c × l × e) fica de pé, com a espessura ao
/// longo de Y.
fn de_pe() -> Transformacao {
    Transformacao {
        translacao: [0.0; 3],
        rotacao: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    }
}

fn chapa(
    movel: Id<Movel>,
    material: Id<Material>,
    c: i32,
    l: i32,
    posicao: Transformacao,
) -> Chapa {
    Chapa {
        numero: 0,
        movel,
        nome: None,
        origem: Origem::Manual,
        papel: Papel::Outro("Teste".into()),
        comprimento: mm(c),
        largura: mm(l),
        espessura: mm(18),
        material,
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: vec![],
        posicao,
        etiquetas: vec![],
    }
}

struct Cenario {
    sessao: Sessao,
    movel: Id<Movel>,
    fina: Id<Chapa>,
    pequena: Id<Chapa>,
}

/// Um móvel girado 40° em Z com duas chapas: uma parede fina de pé (1000 × 600 × 18, vista de
/// cima é uma faixa estreita na diagonal) e uma chapa pequena deitada perto da origem.
fn cenario() -> Cenario {
    let mut projeto = Projeto::novo("Teste");
    let (ids, _) = projeto
        .transacao("Montar", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF".into(),
                codigo: "MDF".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(0),
                },
                cor: Some([200, 200, 200]),
                textura: None,
                aparencia: None,
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Girado".into(),
                posicao: Transformacao::rotacao_z(40.0),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            let fina = tx.inserir(chapa(movel, material, 1000, 600, de_pe()));
            let pequena = tx.inserir(chapa(
                movel,
                material,
                200,
                200,
                Transformacao::translacao(0.0, 100.0, 0.0),
            ));
            Ok((movel, fina, pequena))
        })
        .expect("montar");
    let (movel, fina, pequena) = ids;
    let mut sessao = Sessao::com_projeto(projeto);
    sessao.definir_viewport(L, A);
    Cenario {
        sessao,
        movel,
        fina,
        pequena,
    }
}

fn caixa_do_objeto(s: &mut Sessao, chapa: Id<Chapa>) -> vista3d::matematica::Caixa3 {
    let cena = s.cena();
    cena.objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { chapa: c, .. } if c == chapa))
        .expect("chapa na cena")
        .caixa
}

fn pixel(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
    let (x, y, _) = s
        .camera_vista()
        .projetar(p, L, A)
        .expect("na frente da câmera");
    (x, y)
}

/// Retângulo dos pixels dos vértices reais (a silhueta de uma caixa convexa está dentro dele).
fn retangulo_dos_vertices_reais(s: &mut Sessao, chapa: Id<Chapa>) -> Retangulo {
    let cena = s.cena();
    let objeto = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { chapa: c, .. } if c == chapa))
        .unwrap();
    let cam = s.camera_vista();
    Retangulo::de_pontos(
        objeto
            .malha
            .posicoes
            .iter()
            .map(|p| cam.projetar(*p, L, A).map(|(x, y, _)| (x, y)).unwrap()),
    )
    .unwrap()
}

fn retangulo_da_caixa_do_mundo(s: &mut Sessao, chapa: Id<Chapa>) -> Retangulo {
    let caixa = caixa_do_objeto(s, chapa);
    let cam = s.camera_vista();
    Retangulo::de_pontos(
        caixa
            .cantos()
            .iter()
            .map(|p| cam.projetar(*p, L, A).map(|(x, y, _)| (x, y)).unwrap()),
    )
    .unwrap()
}

#[test]
fn toca_nao_pega_o_canto_vazio_da_caixa_envolvente_de_uma_chapa_fina_girada() {
    let mut c = cenario();
    let s = &mut c.sessao;
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    s.enquadrar_tudo();
    // Vista de cima: a parede fina é uma faixa estreita na diagonal; a caixa envolvente do
    // mundo é um retângulo grande, e o canto (x máximo, y mínimo) dele é vazio.
    let caixa = caixa_do_objeto(s, c.fina);
    let canto_vazio = pixel(s, [caixa.max[0], caixa.min[1], caixa.max[2]]);
    s.selecionar_caixa(
        (canto_vazio.0 + 4.0, canto_vazio.1 + 4.0),
        (canto_vazio.0 - 4.0, canto_vazio.1 - 4.0),
        Modificadores::NENHUM,
    );
    assert!(
        s.selecao().e_vazia(),
        "a caixa só encosta no canto vazio: {:?}",
        s.selecao().itens().collect::<Vec<_>>()
    );
    // Sobre a própria faixa (o centro da chapa), toca.
    let meio = pixel(s, caixa.centro());
    s.selecionar_caixa(
        (meio.0 + 3.0, meio.1 + 3.0),
        (meio.0 - 3.0, meio.1 - 3.0),
        Modificadores::NENHUM,
    );
    assert!(s.selecao().contem(Item::Movel(c.movel)));
}

#[test]
fn toca_dentro_do_contexto_do_movel_pega_a_chapa_certa() {
    let mut c = cenario();
    let s = &mut c.sessao;
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    s.enquadrar_tudo();
    // Entra no móvel pela chapa pequena.
    let id_pequena = {
        let cena = s.cena();
        cena.id_de(ReferenciaObjeto::Chapa {
            chapa: c.pequena,
            movel: c.movel,
        })
        .unwrap()
    };
    s.duplo_clique(id_pequena);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(c.movel));

    let caixa = caixa_do_objeto(s, c.fina);
    let canto_vazio = pixel(s, [caixa.max[0], caixa.min[1], caixa.max[2]]);
    s.selecionar_caixa(
        (canto_vazio.0 + 4.0, canto_vazio.1 + 4.0),
        (canto_vazio.0 - 4.0, canto_vazio.1 - 4.0),
        Modificadores::NENHUM,
    );
    assert!(
        !s.selecao().contem(Item::Chapa(c.fina)),
        "a parede fina não toca o canto vazio da caixa dela"
    );
    // Uma caixa sobre a chapa pequena pega só ela.
    let centro = caixa_do_objeto(s, c.pequena).centro();
    let p = pixel(s, centro);
    s.selecionar_caixa(
        (p.0 + 2.0, p.1 + 2.0),
        (p.0 - 2.0, p.1 - 2.0),
        Modificadores::NENHUM,
    );
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Chapa(c.pequena)]
    );
}

#[test]
fn dentro_usa_os_vertices_reais_e_nao_os_cantos_da_caixa_do_mundo() {
    let mut c = cenario();
    let s = &mut c.sessao;
    // Vista isométrica em perspectiva: a caixa do mundo projetada é maior que a silhueta de
    // uma chapa girada.
    s.definir_projecao(TipoProjecao::Perspectiva);
    s.definir_vista(VistaPronta::Isometrica);
    s.enquadrar_tudo();
    let real = retangulo_dos_vertices_reais(s, c.fina);
    let do_mundo = retangulo_da_caixa_do_mundo(s, c.fina);
    assert!(
        do_mundo.largura() * do_mundo.altura() > real.largura() * real.altura() * 1.05,
        "pré-condição: a caixa do mundo projetada é maior ({real:?} contra {do_mundo:?})"
    );
    // Uma caixa esquerda→direita um pouco maior que a silhueta real, e bem menor que a caixa
    // do mundo, tem a chapa inteira dentro.
    let folga = 2.0;
    s.selecionar_caixa(
        (real.x0 - folga, real.y0 - folga),
        (real.x1 + folga, real.y1 + folga),
        Modificadores::NENHUM,
    );
    // A chapa pequena também está dentro da silhueta: o móvel inteiro entra.
    assert!(
        s.selecao().contem(Item::Movel(c.movel)),
        "o móvel está visivelmente dentro da caixa: {:?}",
        s.selecao().itens().collect::<Vec<_>>()
    );
    // Dentro do contexto do móvel, a chapa fina também é pega.
    let id_fina = s
        .cena()
        .id_de(ReferenciaObjeto::Chapa {
            chapa: c.fina,
            movel: c.movel,
        })
        .unwrap();
    s.duplo_clique(id_fina);
    s.selecionar_caixa(
        (real.x0 - folga, real.y0 - folga),
        (real.x1 + folga, real.y1 + folga),
        Modificadores::NENHUM,
    );
    assert!(
        s.selecao().contem(Item::Chapa(c.fina)),
        "a chapa está visivelmente dentro da caixa: {:?}",
        s.selecao().itens().collect::<Vec<_>>()
    );
}

#[test]
fn cena_compoe_movel_girado_com_chapa_girada() {
    let mut c = cenario();
    let cena = c.sessao.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { chapa, .. } if chapa == c.fina))
        .unwrap();
    let proximo = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
    let (seno, cosseno) = 40f64.to_radians().sin_cos();
    // Chapa de pé: (x, y, z) local vai para (x, -z, y) no móvel; o móvel gira 40° em Z.
    // Ponta do comprimento (1000, 0, 0): (1000, 0, 0) no móvel.
    let ponta = [1000.0 * cosseno, 1000.0 * seno, 0.0];
    // Topo da largura (0, 600, 0): (0, 0, 600) no móvel (a rotação em Z não mexe em Z).
    let topo = [0.0, 0.0, 600.0];
    // Face de trás da espessura (0, 0, 18): (0, -18, 0) no móvel, depois girado.
    let tras = [18.0 * seno, -18.0 * cosseno, 0.0];
    for esperado in [ponta, topo, tras] {
        assert!(
            o.malha.posicoes.iter().any(|p| proximo(*p, esperado)),
            "falta o vértice {esperado:?} em {:?}",
            o.malha.posicoes
        );
    }
    // E bate com aplicar uma transformação depois da outra, pela ordem móvel ∘ chapa.
    let projeto = c.sessao.projeto();
    let chapa = projeto.obter(c.fina).unwrap();
    let movel = projeto.obter(c.movel).unwrap();
    let local = [1000.0, 600.0, 18.0];
    // A posição do móvel é relativa ao piso do ambiente: a da obra soma a cota (zero no térreo).
    let esperado = projeto
        .posicao_do_movel_na_obra(movel)
        .aplicar(chapa.posicao.aplicar(local));
    assert!(o.malha.posicoes.iter().any(|p| proximo(*p, esperado)));
}
