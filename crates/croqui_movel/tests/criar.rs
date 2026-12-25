//! Criar o móvel a partir do retângulo na parede. Números escritos à mão.
//!
//! A cena "sala" é a de `comum`: x 0..4000 e y 0..3000, paredes de 150 mm, lado Centro, eixos em
//! x = −75 e 4075, y = −75 e 3075, altura 2700.

mod comum;

use chapas::IdsAleatorios;
use comum::{Cena, ComodoDe, caixa_no_mundo, cena, cena_com, face_de, parede, perto, ret, sala};
use croqui::elevacao::{face, face_no_toque};
use croqui_movel::{MovelCriado, Retangulo, TipoDeMovel, criar_movel};
use modelo::{
    Ambiente, CODIGO_A_DEFINIR, CODIGO_A_DEFINIR_FUNDO, Fundo, Historico, Id, ItemFerragem,
    Material, Medida, Movel, Nivel, Papel, Parede, PontoPlanta, Projeto, Receita, Registro,
    RegraFuracao, TipoMaterial, Transformacao, Usinagem,
};

type Criado = (MovelCriado, Registro);

fn criar(c: &mut Cena, p: Id<Parede>, tipo: TipoDeMovel, r: Retangulo) -> Result<Criado, String> {
    let f = face_de(c, p, 2000.0, if p == c.cima { 3075.0 } else { -75.0 });
    criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios)
}

fn criar_baixo(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Result<Criado, String> {
    let p = c.baixo;
    criar(c, p, tipo, r)
}

fn criar_cima(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Result<Criado, String> {
    let p = c.cima;
    criar(c, p, tipo, r)
}

fn movel(c: &Cena, id: Id<Movel>) -> &Movel {
    c.projeto.obter(id).expect("móvel")
}

fn receita_de(p: &Projeto, id: Id<Movel>) -> Receita {
    p.obter(id)
        .expect("móvel")
        .receita
        .clone()
        .expect("receita")
}

fn n_materiais(p: &Projeto) -> usize {
    p.materiais().iter().count()
}

fn material_chapa(codigo: &str, nome: &str, espessura_mm: i32) -> Material {
    Material {
        nome: nome.into(),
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

fn material_fita(codigo: &str) -> Material {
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

fn item_ferragem(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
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

/// Os materiais e as ferragens do "catálogo da empresa" que o teste põe no projeto.
struct Catalogo {
    b18: Id<Material>,
    b06: Id<Material>,
    m18: Id<Material>,
    fita: Id<Material>,
    minifix: Id<ItemFerragem>,
    cavilha: Id<ItemFerragem>,
}

fn inserir_catalogo(projeto: &mut Projeto) -> Catalogo {
    let ((b18, b06, m18, fita, minifix, cavilha), _) = projeto
        .transacao("catálogo", |tx| {
            Ok((
                tx.inserir(material_chapa("MDF-B18", "MDF Branco 18", 18)),
                tx.inserir(material_chapa("MDF-B06", "MDF Branco 6", 6)),
                tx.inserir(material_chapa("MDF-M18", "MDF Madeirado 18", 18)),
                tx.inserir(material_fita("FITA-B")),
                tx.inserir(item_ferragem("MINIFIX", RegraFuracao::minifix())),
                tx.inserir(item_ferragem("CAVILHA", RegraFuracao::cavilha())),
            ))
        })
        .expect("catálogo");
    Catalogo {
        b18,
        b06,
        m18,
        fita,
        minifix,
        cavilha,
    }
}

/// Põe no móvel `m` os materiais e as ferragens do catálogo (caixa e frente `caixa`, fundo
/// `fundo`), como se fosse um móvel da empresa.
fn trocar_materiais(
    projeto: &mut Projeto,
    m: Id<Movel>,
    caixa: Id<Material>,
    fundo: Id<Material>,
    cat: &Catalogo,
) {
    projeto
        .transacao("trocar materiais", |tx| {
            tx.alterar(m, |mv| {
                let r = mv.receita.as_mut().expect("receita");
                let t = &mut r.trechos[0];
                t.caixa.material_caixa = caixa;
                t.caixa.material_frente = caixa;
                t.caixa.material_fundo = fundo;
                t.caixa.material_fita_caixa = Some(cat.fita);
                t.caixa.material_fita_frente = Some(cat.fita);
                r.padrao.itens.minifix = Some(cat.minifix);
                r.padrao.itens.cavilha = Some(cat.cavilha);
            })
        })
        .expect("trocar materiais");
}

#[test]
fn balcao_na_parede_de_baixo_nasce_encostado_com_chapas_no_lugar() {
    let mut c = cena(0.0);
    let (criado, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    let m = movel(&c, criado.movel);
    assert_eq!(m.posicao.translacao, [3500.0, 560.0, 0.0]);
    assert_eq!(
        m.posicao.rotacao,
        [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]
    );
    assert_eq!(m.nome, "Balcão");
    assert_eq!(m.encostado_em, Some(c.baixo));
    assert_eq!(m.ambiente, c.amb);
    let caixa = &m.receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.largura.mm(), 800.0));
    assert!(perto(caixa.altura.mm(), 770.0));
    assert!(perto(caixa.profundidade.mm(), 560.0));
    // As chapas no mundo: x 2700..3500, y 0..560, z 0..870, e encostadas na face (y = 0).
    let [x0, x1, y0, y1, z0, z1] = caixa_no_mundo(&c.projeto, criado.movel);
    assert!(perto(x0, 2700.0) && perto(x1, 3500.0), "x {x0}..{x1}");
    assert!(perto(y0, 0.0) && perto(y1, 560.0), "y {y0}..{y1}");
    assert!(perto(z0, 0.0) && perto(z1, 870.0), "z {z0}..{z1}");
    // Sem material no projeto: as chapas a definir, uma de 18 e uma de 6 mm para o fundo.
    assert!(
        c.projeto
            .materiais()
            .iter()
            .any(|(_, x)| x.codigo == CODIGO_A_DEFINIR && x.a_definir())
    );
    assert!(
        c.projeto
            .materiais()
            .iter()
            .any(|(_, x)| x.codigo == CODIGO_A_DEFINIR_FUNDO && x.a_definir())
    );
    assert!(!criado.ambiente_da_parede);
}

#[test]
fn parede_de_cima_usa_a_face_de_dentro() {
    let mut c = cena(0.0);
    let (criado, _) =
        criar_cima(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    let m = movel(&c, criado.movel);
    assert_eq!(m.posicao.translacao, [500.0, 2440.0, 0.0]);
    assert_eq!(
        m.posicao.rotacao,
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    );
}

#[test]
fn aereo_nicho_e_torre_com_as_alturas_das_regras() {
    let mut c = cena(0.0);
    let (a, _) = criar_baixo(
        &mut c,
        TipoDeMovel::Aereo,
        ret(500.0, 1300.0, 1500.0, 2200.0),
    )
    .expect("aéreo");
    let m = movel(&c, a.movel);
    let caixa = &m.receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.largura.mm(), 800.0));
    assert!(perto(caixa.altura.mm(), 700.0));
    assert!(perto(caixa.profundidade.mm(), 350.0));
    assert_eq!(m.posicao.translacao, [3500.0, 350.0, 1500.0]);

    let (n, _) = criar_baixo(
        &mut c,
        TipoDeMovel::Nicho,
        ret(1400.0, 2000.0, 1504.0, 1846.0),
    )
    .expect("nicho");
    let m = movel(&c, n.movel);
    assert_eq!(m.posicao.translacao[2], 1500.0);
    let caixa = &m.receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.altura.mm(), 350.0));

    let (t, _) = criar_baixo(
        &mut c,
        TipoDeMovel::Torre,
        ret(2200.0, 2800.0, 40.0, 2100.0),
    )
    .expect("torre");
    let caixa = &movel(&c, t.movel).receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.altura.mm(), 2000.0));
}

#[test]
fn caixa_fica_aberta_nos_quatro_tipos() {
    for tipo in TipoDeMovel::TODOS {
        let mut c = cena(0.0);
        let (criado, _) =
            criar_baixo(&mut c, tipo, ret(500.0, 1300.0, 1500.0, 2200.0)).expect("criar");
        let m = movel(&c, criado.movel);
        let trecho = &m.receita.as_ref().unwrap().trechos[0];
        assert!(trecho.frentes.is_empty(), "{tipo:?}");
        let chapas: Vec<_> = c.projeto.chapas_do_movel(criado.movel).collect();
        assert!(chapas.len() >= 4, "{tipo:?}: {} chapas", chapas.len());
        for (_, ch) in chapas {
            assert!(
                !matches!(
                    ch.papel,
                    Papel::Porta
                        | Papel::FrenteFixa
                        | Papel::PrateleiraRegulavel
                        | Papel::PrateleiraFixa
                ),
                "{tipo:?}"
            );
        }
    }
}

#[test]
fn bordas_arredondam_a_10_mm_e_limitam_a_face() {
    let mut c = cena(0.0);
    let (a, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(-30.0, 805.0, 40.0, 870.0)).expect("bordas");
    let caixa = &movel(&c, a.movel).receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.largura.mm(), 810.0));
    assert!(perto(movel(&c, a.movel).posicao.translacao[0], 4000.0));

    let (b, _) = criar_baixo(&mut c, TipoDeMovel::Base, ret(3500.0, 4200.0, 40.0, 870.0))
        .expect("borda direita");
    let caixa = &movel(&c, b.movel).receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.largura.mm(), 500.0));
    assert!(perto(movel(&c, b.movel).posicao.translacao[0], 500.0));

    // Lados trocados dão o mesmo móvel.
    let (t, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(805.0, -30.0, 870.0, 40.0)).expect("trocado");
    assert_eq!(
        movel(&c, t.movel).posicao.translacao,
        movel(&c, a.movel).posicao.translacao
    );
}

#[test]
fn largura_quebrada_vem_de_mm_com_uma_casa() {
    // Sala de largura interna 3775,33: a parede da direita com o eixo em 3850,33.
    let mut c = sala(0.0, ComodoDe::Sala, 3850.33);
    let (criado, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(3000.0, 4200.0, 40.0, 870.0)).expect("criar");
    let caixa = &movel(&c, criado.movel).receita.as_ref().unwrap().trechos[0].caixa;
    assert!(perto(caixa.largura.mm(), 775.3), "{}", caixa.largura.mm());
    // Encostado no canto da esquerda da sala (x = 0), sem passar dele.
    let [x0, _, _, _, _, _] = caixa_no_mundo(&c.projeto, criado.movel);
    assert!(x0 >= -1e-3, "x mínimo {x0}");
}

#[test]
fn recusas_deixam_o_projeto_como_estava() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    let nan = criar_baixo(
        &mut c,
        TipoDeMovel::Base,
        ret(f64::NAN, 1300.0, 40.0, 870.0),
    );
    assert_eq!(
        nan.unwrap_err(),
        "O desenho do móvel não é válido. Desenhe de novo."
    );
    assert!(criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 530.0, 40.0, 870.0)).is_err());
    assert!(criar_baixo(&mut c, TipoDeMovel::Base, ret(4100.0, 4300.0, 40.0, 870.0)).is_err());
    let baixo = criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 120.0));
    assert!(baixo.unwrap_err().starts_with("A altura total de 120"));
    assert!(c.projeto == antes);
}

#[test]
fn recusas_com_a_frase_inteira() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    assert_eq!(
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 530.0, 40.0, 870.0)).unwrap_err(),
        "A largura de 30 mm é pequena demais: a medida mínima é 50 mm."
    );
    assert_eq!(
        criar_baixo(&mut c, TipoDeMovel::Base, ret(4100.0, 4300.0, 40.0, 870.0)).unwrap_err(),
        "A largura de 0 mm é pequena demais: a medida mínima é 50 mm."
    );
    assert_eq!(
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 120.0)).unwrap_err(),
        "A altura total de 120 mm, que deixa a caixa com 20 mm (fora os 100 mm dos pés), é pequena demais: a medida mínima da caixa é 50 mm."
    );
    assert!(c.projeto == antes);
}

#[test]
fn parede_que_sumiu_do_projeto_pede_que_toque_de_novo() {
    let mut c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let baixo = c.baixo;
    c.projeto
        .transacao("apagar parede", |tx| tx.remover_parede_em_cascata(baixo))
        .expect("apagar a parede");
    let antes = c.projeto.clone();
    let erro = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .unwrap_err();
    assert_eq!(erro, "Essa parede mudou. Toque nela de novo.");
    assert!(c.projeto == antes);
}

#[test]
fn numero_absurdo_e_recusado_sem_panico() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    for r in [
        ret(500.0, 1300.0, 40.0, 1e300),
        ret(500.0, 1300.0, -1e300, 870.0),
        ret(500.0, 1300.0, 40.0, 100_001.0),
        ret(500.0, 1300.0, 40.0, f64::INFINITY),
    ] {
        assert!(criar_baixo(&mut c, TipoDeMovel::Base, r).is_err(), "{r:?}");
        assert!(c.projeto == antes, "{r:?}");
    }
    // 100 m em z1 passa da conferência dos números e cai na conta dos limites da caixa.
    let erro = criar_baixo(
        &mut c,
        TipoDeMovel::Base,
        ret(500.0, 1300.0, 40.0, 100_000.0),
    )
    .unwrap_err();
    assert!(erro.starts_with("A altura total de 100000 mm, "), "{erro}");
    assert!(erro.contains("passa do tamanho da chapa"), "{erro}");
    assert!(c.projeto == antes);
}

#[test]
fn um_passo_de_desfazer_tira_e_devolve_o_movel() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    let (criado, registro) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    assert_eq!(registro.nome, "Criar Balcão");
    let depois = c.projeto.clone();
    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(&mut c.projeto).expect("desfazer");
    assert!(c.projeto == antes);
    assert_eq!(n_materiais(&c.projeto), 0);
    historico.refazer(&mut c.projeto).expect("refazer");
    assert!(c.projeto == depois);
    assert!(c.projeto.obter(criado.movel).is_some());
}

#[test]
fn nivel_com_elevacao_entra_na_altura_do_movel() {
    let mut c = cena(2800.0);
    let (criado, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    let m = movel(&c, criado.movel);
    assert_eq!(m.posicao.translacao[2], 0.0);
    assert_eq!(c.projeto.posicao_do_movel_na_obra(m).translacao[2], 2800.0);
}

#[test]
fn parede_em_nivel_superior_sobe_a_altura_do_movel() {
    // O ambiente está no térreo (elevação 0); as paredes são de um nível de elevação 2800.
    let mut projeto = Projeto::novo("teste");
    let ((sup, baixo), _) = projeto
        .transacao("montar", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let sup = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2800.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(terreo),
                etiquetas: vec![],
            });
            let no_superior = |p: Parede| Parede {
                nivel: Some(sup),
                ..p
            };
            let baixo = tx.inserir(no_superior(parede(amb, (-75.0, -75.0), (4075.0, -75.0))));
            tx.inserir(no_superior(parede(amb, (4075.0, -75.0), (4075.0, 3075.0))));
            tx.inserir(no_superior(parede(amb, (4075.0, 3075.0), (-75.0, 3075.0))));
            tx.inserir(no_superior(parede(amb, (-75.0, 3075.0), (-75.0, -75.0))));
            Ok((sup, baixo))
        })
        .expect("montar");
    // Sem cômodo: o detector só fecha o contorno de paredes do nível do ambiente. A face sem
    // cômodo é o espaço fechado que ainda não é um cômodo do projeto (`croqui::elevacao::Face`).
    let alvo =
        face_no_toque(&projeto, sup, baixo, PontoPlanta::novo(2000.0, -75.0)).expect("toque");
    let f = face(&projeto, sup, &alvo).expect("face");
    let (criado, _) = criar_movel(
        &mut projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("criar");
    let m = projeto.obter(criado.movel).expect("móvel");
    assert_eq!(m.posicao.translacao[2], 2800.0);
}

#[test]
fn comodo_de_outro_ambiente_nasce_no_da_parede() {
    let mut c = cena_com(0.0, ComodoDe::Outro);
    let (criado, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    assert_eq!(criado.ambiente, c.amb);
    assert_eq!(movel(&c, criado.movel).ambiente, c.amb);
    assert!(criado.ambiente_da_parede);
    assert!(c.projeto.validar().is_ok());

    let mut d = cena_com(0.0, ComodoDe::Nenhum);
    let (criado, _) =
        criar_baixo(&mut d, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    assert!(!criado.ambiente_da_parede);
    assert!(d.projeto.validar().is_ok());
}

#[test]
fn sem_material_cria_as_chapas_a_definir_so_uma_vez() {
    let mut c = cena(0.0);
    let (criado, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    let materiais: Vec<Material> = c
        .projeto
        .materiais()
        .iter()
        .map(|(_, m)| m.clone())
        .collect();
    assert_eq!(materiais.len(), 2);
    let caixa = materiais
        .iter()
        .find(|m| m.codigo == CODIGO_A_DEFINIR)
        .expect("a chapa a definir da caixa");
    let fundo = materiais
        .iter()
        .find(|m| m.codigo == CODIGO_A_DEFINIR_FUNDO)
        .expect("a chapa a definir do fundo");
    assert_eq!(caixa.nome, "A definir 18 mm");
    assert_eq!(fundo.nome, "A definir (fundo) 6 mm");
    assert_eq!(caixa.revisao, 0);
    assert_eq!(fundo.revisao, 0);
    assert!(caixa.a_definir() && fundo.a_definir());
    match (&caixa.tipo, &fundo.tipo) {
        (TipoMaterial::Chapa { espessura: e1, .. }, TipoMaterial::Chapa { espessura: e2, .. }) => {
            assert!(perto(e1.mm(), 18.0), "{}", e1.mm());
            assert!(perto(e2.mm(), 6.0), "{}", e2.mm());
        }
        _ => panic!("as duas são chapas"),
    }
    let nomes_das_chapas: Vec<(bool, String)> = c
        .projeto
        .chapas_do_movel(criado.movel)
        .map(|(_, ch)| {
            let nome = c.projeto.obter(ch.material).expect("material").nome.clone();
            (matches!(ch.papel, Papel::Fundo), nome)
        })
        .collect();
    for (e_fundo, nome) in nomes_das_chapas {
        if e_fundo {
            assert_eq!(nome, "A definir (fundo) 6 mm");
        } else {
            assert_eq!(nome, "A definir 18 mm");
        }
    }

    let antes = n_materiais(&c.projeto);
    criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("segundo");
    assert_eq!(n_materiais(&c.projeto), antes);
}

#[test]
fn movel_novo_copia_materiais_e_ferragens_do_de_referencia() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (fonte, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("fonte");
    trocar_materiais(&mut c.projeto, fonte.movel, cat.b18, cat.b06, &cat);
    let antes = n_materiais(&c.projeto);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("novo");
    let r = receita_de(&c.projeto, novo.movel);
    let t = &r.trechos[0];
    assert_eq!(t.caixa.material_caixa, cat.b18);
    assert_eq!(t.caixa.material_fundo, cat.b06);
    assert_eq!(t.caixa.material_frente, cat.b18);
    assert_eq!(t.caixa.material_fita_caixa, Some(cat.fita));
    assert_eq!(t.caixa.material_fita_frente, Some(cat.fita));
    assert_eq!(r.padrao.itens.minifix, Some(cat.minifix));
    assert_eq!(r.padrao.itens.cavilha, Some(cat.cavilha));
    assert_eq!(n_materiais(&c.projeto), antes);
}

#[test]
fn com_dois_ambientes_vence_o_da_parede_mesmo_com_numero_menor() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (fonte, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("fonte");
    trocar_materiais(&mut c.projeto, fonte.movel, cat.b18, cat.b06, &cat);

    // Um móvel de outro ambiente, com número maior e outra chapa de caixa.
    let mut receita_outra = receita_de(&c.projeto, fonte.movel);
    receita_outra.trechos[0].caixa.material_caixa = cat.m18;
    let nivel = c.nivel;
    let (outro, _) = c
        .projeto
        .transacao("outro ambiente", |tx| {
            let amb2 = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Outro".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            Ok(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente: amb2,
                nome: "Outro".into(),
                posicao: Transformacao {
                    translacao: [0.0, 0.0, 0.0],
                    rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                receita: Some(receita_outra),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }))
        })
        .expect("outro ambiente");
    assert!(
        movel(&c, fonte.movel).numero < c.projeto.obter(outro).expect("outro").numero,
        "o móvel da sala tem de ter número menor"
    );

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("novo");
    assert_eq!(
        receita_de(&c.projeto, novo.movel).trechos[0]
            .caixa
            .material_caixa,
        cat.b18
    );
}

#[test]
fn sem_movel_no_ambiente_usa_o_de_maior_numero_do_projeto() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (fonte, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("fonte");
    trocar_materiais(&mut c.projeto, fonte.movel, cat.m18, cat.b06, &cat);
    // O móvel de referência passa para outro ambiente: o da sala fica sem móvel.
    c.projeto
        .transacao("mudar de ambiente", |tx| {
            let amb2 = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Outro".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(c.nivel),
                etiquetas: vec![],
            });
            // Sai da sala: solta o encosto, que é de uma parede do outro ambiente.
            tx.alterar(fonte.movel, |m| {
                m.ambiente = amb2;
                m.encostado_em = None;
            })
        })
        .expect("mudar de ambiente");

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("novo");
    assert_eq!(
        receita_de(&c.projeto, novo.movel).trechos[0]
            .caixa
            .material_caixa,
        cat.m18
    );
}

#[test]
fn material_solto_sem_movel_nao_e_usado() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("criar");
    let receita = receita_de(&c.projeto, novo.movel);
    let caixa = receita.trechos[0].caixa.material_caixa;
    assert_ne!(caixa, cat.b18);
    assert_eq!(
        c.projeto.obter(caixa).expect("material").nome,
        "A definir 18 mm"
    );
}

/// Põe o fundo `fundo` na receita do móvel `m`.
fn definir_fundo(projeto: &mut Projeto, m: Id<Movel>, fundo: Fundo) {
    projeto
        .transacao("definir fundo", |tx| {
            tx.alterar(m, |mv| {
                mv.receita.as_mut().expect("receita").padrao.fundo = fundo;
            })
        })
        .expect("definir o fundo");
}

/// O material do projeto com esse código.
fn material_com_codigo(p: &Projeto, codigo: &str) -> Id<Material> {
    p.materiais()
        .iter()
        .find(|(_, m)| m.codigo == codigo)
        .map(|(id, _)| id)
        .expect("material com o código")
}

/// Põe na receita do móvel `m` a frente `frente` (só a frente; a caixa e o fundo ficam).
fn definir_frente(projeto: &mut Projeto, m: Id<Movel>, frente: Id<Material>) {
    projeto
        .transacao("definir frente", |tx| {
            tx.alterar(m, |mv| {
                mv.receita.as_mut().expect("receita").trechos[0]
                    .caixa
                    .material_frente = frente;
            })
        })
        .expect("definir a frente");
}

/// Quantas usinagens de rasgo (do fundo ou de outra peça) tem o móvel.
fn rasgos_do_movel(p: &Projeto, m: Id<Movel>) -> usize {
    p.chapas_do_movel(m)
        .map(|(_, ch)| {
            ch.usinagens
                .iter()
                .filter(|u| matches!(u, Usinagem::Rasgo { .. }))
                .count()
        })
        .sum()
}

/// Anda com a sala 500 mm para dentro, no eixo y: a parede de baixo e os pés das duas laterais.
fn mover_parede_de_baixo(projeto: &mut Projeto) {
    let ids: Vec<Id<Parede>> = projeto.paredes().iter().map(|(id, _)| id).collect();
    projeto
        .transacao("mover a parede", |tx| {
            for id in ids {
                tx.alterar(id, |p: &mut Parede| {
                    if p.inicio.y == -75.0 {
                        p.inicio.y = 425.0;
                    }
                    if p.fim.y == -75.0 {
                        p.fim.y = 425.0;
                    }
                })?;
            }
            Ok(())
        })
        .expect("mover a parede");
}

#[test]
fn face_guardada_de_parede_que_andou_pede_de_novo() {
    let mut c = cena(0.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    mover_parede_de_baixo(&mut c.projeto);
    let antes = c.projeto.clone();
    let erro = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .unwrap_err();
    assert_eq!(erro, "Essa parede mudou. Toque nela de novo.");
    assert!(c.projeto == antes);
}

#[test]
fn face_com_campos_trocados_a_mao_da_o_mesmo_movel_sem_panico() {
    let c = cena(0.0);
    let certa = face_de(&c, c.baixo, 2000.0, -75.0);
    let mut errada = certa.clone();
    errada.largura = -1.0;
    errada.paredes.clear();
    let r = ret(500.0, 1300.0, 40.0, 870.0);
    let mut a = c.projeto.clone();
    let mut b = c.projeto.clone();
    let (ma, _) = criar_movel(&mut a, &certa, TipoDeMovel::Base, &r, &mut IdsAleatorios)
        .expect("com a face certa");
    let (mb, _) = criar_movel(&mut b, &errada, TipoDeMovel::Base, &r, &mut IdsAleatorios)
        .expect("com a face trocada à mão");
    let pa = a.obter(ma.movel).expect("móvel").posicao;
    let pb = b.obter(mb.movel).expect("móvel").posicao;
    assert_eq!(pa.translacao, pb.translacao);
    assert_eq!(pa.rotacao, pb.rotacao);
    assert_eq!(caixa_no_mundo(&a, ma.movel), caixa_no_mundo(&b, mb.movel));
}

#[test]
fn referencia_com_fundo_sobreposto_copia_o_fundo_sem_rasgo() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (fonte, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("fonte");
    trocar_materiais(&mut c.projeto, fonte.movel, cat.b18, cat.b18, &cat);
    assert!(
        rasgos_do_movel(&c.projeto, fonte.movel) > 0,
        "a fonte tem rasgo"
    );
    definir_fundo(&mut c.projeto, fonte.movel, Fundo::Sobreposto);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("novo");
    let r = receita_de(&c.projeto, novo.movel);
    assert_eq!(r.padrao.fundo, Fundo::Sobreposto);
    assert_eq!(r.trechos[0].caixa.material_fundo, cat.b18);
    assert_eq!(rasgos_do_movel(&c.projeto, novo.movel), 0);
}

#[test]
fn ultimo_a_definir_copia_o_resolvido_mais_antigo_do_ambiente() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (antigo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("antigo");
    trocar_materiais(&mut c.projeto, antigo.movel, cat.b18, cat.b06, &cat);
    let (ultimo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("ultimo");
    let a_caixa = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    let a_fundo = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR_FUNDO);
    trocar_materiais(&mut c.projeto, ultimo.movel, a_caixa, a_fundo, &cat);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(2500.0, 3300.0, 40.0, 870.0)).expect("novo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(t.caixa.material_caixa, cat.b18);
    assert_eq!(t.caixa.material_fundo, cat.b06);
}

#[test]
fn ultimo_com_a_frente_a_definir_copia_o_de_frente_escolhida() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (antigo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("antigo");
    trocar_materiais(&mut c.projeto, antigo.movel, cat.b18, cat.b06, &cat);
    definir_frente(&mut c.projeto, antigo.movel, cat.m18);
    let (ultimo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("ultimo");
    let a_frente = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    definir_frente(&mut c.projeto, ultimo.movel, a_frente);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(2500.0, 3300.0, 40.0, 870.0)).expect("novo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(t.caixa.material_caixa, cat.b18);
    assert_eq!(t.caixa.material_fundo, cat.b06);
    assert_eq!(t.caixa.material_frente, cat.m18);
    assert!(
        !c.projeto
            .obter(t.caixa.material_frente)
            .expect("material")
            .a_definir()
    );
}

#[test]
fn so_com_a_frente_a_definir_nasce_a_definir() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (so, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("so");
    trocar_materiais(&mut c.projeto, so.movel, cat.b18, cat.b06, &cat);
    let a_frente = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    definir_frente(&mut c.projeto, so.movel, a_frente);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("novo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(
        c.projeto
            .obter(t.caixa.material_caixa)
            .expect("material")
            .nome,
        "A definir 18 mm"
    );
    assert_eq!(
        c.projeto
            .obter(t.caixa.material_frente)
            .expect("material")
            .nome,
        "A definir 18 mm"
    );
}

#[test]
fn ultimo_sem_fundo_copia_o_que_tem_fundo() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (antigo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("antigo");
    trocar_materiais(&mut c.projeto, antigo.movel, cat.b18, cat.b06, &cat);
    let (ultimo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("ultimo");
    definir_fundo(&mut c.projeto, ultimo.movel, Fundo::SemFundo);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(2500.0, 3300.0, 40.0, 870.0)).expect("novo");
    let r = receita_de(&c.projeto, novo.movel);
    assert_ne!(r.padrao.fundo, Fundo::SemFundo);
    assert_eq!(r.trechos[0].caixa.material_caixa, cat.b18);
    assert_eq!(r.trechos[0].caixa.material_fundo, cat.b06);
}

#[test]
fn so_sem_fundo_no_projeto_nasce_a_definir() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (so, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("so");
    trocar_materiais(&mut c.projeto, so.movel, cat.b18, cat.b06, &cat);
    definir_fundo(&mut c.projeto, so.movel, Fundo::SemFundo);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("novo");
    let caixa = receita_de(&c.projeto, novo.movel).trechos[0]
        .caixa
        .material_caixa;
    assert_eq!(
        c.projeto.obter(caixa).expect("material").nome,
        "A definir 18 mm"
    );
}

#[test]
fn falha_no_recalculo_deixa_o_projeto_como_estava() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (fonte, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("fonte");
    // Chapa da caixa com espessura 0: a conferência de medidas passa, o motor é que tem de falhar.
    let (fina, _) = c
        .projeto
        .transacao("chapa fina", |tx| {
            Ok(tx.inserir(material_chapa("MDF-ZERO", "MDF zero", 0)))
        })
        .expect("chapa fina");
    trocar_materiais(&mut c.projeto, fonte.movel, fina, cat.b06, &cat);
    let antes = c.projeto.clone();
    let erro = criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0))
        .expect_err("o motor deve recusar");
    assert!(
        erro.starts_with("Não foi possível criar o móvel: "),
        "{erro}"
    );
    assert!(c.projeto == antes);
}

#[test]
fn aereo_com_a_frente_a_definir_serve_a_outro_aereo() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (a, _) = criar_baixo(
        &mut c,
        TipoDeMovel::Aereo,
        ret(500.0, 1300.0, 1400.0, 2100.0),
    )
    .expect("aéreo A");
    trocar_materiais(&mut c.projeto, a.movel, cat.b18, cat.b06, &cat);
    let a_frente = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    definir_frente(&mut c.projeto, a.movel, a_frente);

    let (novo, _) = criar_baixo(
        &mut c,
        TipoDeMovel::Aereo,
        ret(1500.0, 2300.0, 1400.0, 2100.0),
    )
    .expect("novo aéreo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(t.caixa.material_caixa, cat.b18);
    assert_eq!(t.caixa.material_fundo, cat.b06);
}

#[test]
fn aereo_com_a_frente_a_definir_nao_serve_a_base() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (a, _) = criar_baixo(
        &mut c,
        TipoDeMovel::Aereo,
        ret(500.0, 1300.0, 1400.0, 2100.0),
    )
    .expect("aéreo A");
    trocar_materiais(&mut c.projeto, a.movel, cat.b18, cat.b06, &cat);
    let a_frente = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    definir_frente(&mut c.projeto, a.movel, a_frente);

    let (novo, _) = criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0))
        .expect("novo balcão");
    let caixa = receita_de(&c.projeto, novo.movel).trechos[0]
        .caixa
        .material_caixa;
    assert_eq!(
        c.projeto.obter(caixa).expect("material").nome,
        "A definir 18 mm"
    );
}

#[test]
fn ultimo_so_com_o_fundo_a_definir_nao_serve() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (antigo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("antigo");
    trocar_materiais(&mut c.projeto, antigo.movel, cat.b18, cat.b06, &cat);
    let (ultimo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("ultimo");
    let a_fundo = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR_FUNDO);
    trocar_materiais(&mut c.projeto, ultimo.movel, cat.b18, a_fundo, &cat);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(2500.0, 3300.0, 40.0, 870.0)).expect("novo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(t.caixa.material_fundo, cat.b06);
}

#[test]
fn ultimo_so_com_a_caixa_a_definir_nao_serve() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (antigo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("antigo");
    trocar_materiais(&mut c.projeto, antigo.movel, cat.b18, cat.b06, &cat);
    let (ultimo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("ultimo");
    let a_caixa = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    trocar_materiais(&mut c.projeto, ultimo.movel, a_caixa, cat.b06, &cat);
    definir_frente(&mut c.projeto, ultimo.movel, cat.b18);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(2500.0, 3300.0, 40.0, 870.0)).expect("novo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(t.caixa.material_caixa, cat.b18);
}

#[test]
fn sala_so_com_movel_a_definir_usa_o_escolhido_de_outro_ambiente() {
    let mut c = cena(0.0);
    let cat = inserir_catalogo(&mut c.projeto);
    let (fonte, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0)).expect("fonte");
    trocar_materiais(&mut c.projeto, fonte.movel, cat.m18, cat.b06, &cat);
    // A fonte nasceu com os materiais "a definir", então eles existem no projeto.
    let a_caixa = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR);
    let a_fundo = material_com_codigo(&c.projeto, CODIGO_A_DEFINIR_FUNDO);
    // O móvel de referência passa para outro ambiente: o da sala fica sem móvel.
    c.projeto
        .transacao("mudar de ambiente", |tx| {
            let amb2 = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Outro".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(c.nivel),
                etiquetas: vec![],
            });
            // Sai da sala: solta o encosto, que é de uma parede do outro ambiente.
            tx.alterar(fonte.movel, |m| {
                m.ambiente = amb2;
                m.encostado_em = None;
            })
        })
        .expect("mudar de ambiente");
    // Um móvel da sala que nasce copiando a fonte e depois fica só com "a definir".
    let (da_sala, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(1500.0, 2300.0, 40.0, 870.0)).expect("da sala");
    trocar_materiais(&mut c.projeto, da_sala.movel, a_caixa, a_fundo, &cat);

    let (novo, _) =
        criar_baixo(&mut c, TipoDeMovel::Base, ret(2500.0, 3300.0, 40.0, 870.0)).expect("novo");
    let t = &receita_de(&c.projeto, novo.movel).trechos[0];
    assert_eq!(t.caixa.material_caixa, cat.m18);
}
