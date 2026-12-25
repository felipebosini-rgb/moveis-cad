//! A situação do móvel (`situacao_do_movel`) e os encostados que a vista não mostra
//! (`encostados_fora`): material a definir, pendências do motor, o que não muda o projeto e os casos
//! de móvel girado, fora da largura da face e do outro lado da parede. Números escritos à mão.

mod comum;

use chapas::IdsAleatorios;
use comum::{
    Cena, ComodoDe, Planta, Sentido, caixa_no_mundo, cena, cena_com, chapa, face_de, movel_livre,
    planta, pt, ret, sala_girada,
};
use croqui::elevacao::{Face, face, face_no_toque};
use croqui_movel::{TipoDeMovel, criar_movel, encostados_fora, situacao_do_movel};
use modelo::{
    Ambiente, Comodo, Id, LadoReferencia, Material, Medida, Movel, Parede, PontoPlanta, Projeto,
    Transformacao,
};
use modelo::{Chapa, Fitas, Origem, Papel, Veio};

/// Cria um balcão de 800 x 870 a 500 do canto esquerdo da parede de baixo da `cena`.
fn balcao(c: &mut Cena) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 0.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    criado.movel
}

/// Troca os materiais "a definir" por dois de código comum (MDF branco 18 e 6), no projeto da `cena`.
fn trocar_por_materiais_comuns(c: &mut Cena) {
    let trocar: Vec<(Id<Material>, bool)> = c
        .projeto
        .materiais()
        .iter()
        .filter(|(_, m)| m.a_definir())
        .map(|(id, m)| (id, m.codigo == modelo::CODIGO_A_DEFINIR_FUNDO))
        .collect();
    c.projeto
        .transacao("trocar o material", |tx| {
            for (id, fundo) in trocar {
                tx.alterar(id, |m: &mut Material| {
                    m.codigo = if fundo { "MDF-B06" } else { "MDF-B18" }.into();
                })?;
            }
            Ok(())
        })
        .expect("troca de material");
}

/// Troca a `posicao` do móvel numa transação (translação e rotação).
fn mudar_posicao(c: &mut Cena, id: Id<Movel>, posicao: Transformacao) {
    mudar_posicao_em(&mut c.projeto, id, posicao);
}

/// Como `mudar_posicao`, para um projeto qualquer (as plantas de `comum` não têm `Cena`).
fn mudar_posicao_em(projeto: &mut Projeto, id: Id<Movel>, posicao: Transformacao) {
    projeto
        .transacao("mudar a posição", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao = posicao)?;
            Ok(())
        })
        .expect("a posição muda");
}

/// A face de frente de `parede` numa planta de `comum`, vista pelo toque em `toque`.
fn face_na_planta(p: &Planta, parede: Id<Parede>, toque: PontoPlanta) -> Face {
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, toque).expect("o toque acha a parede");
    face(&p.projeto, p.nivel, &alvo).expect("a face")
}

/// Cria um balcão na face de `parede` tocada em `toque`, a 500 do canto esquerdo (como `balcao`).
fn criar_balcao(p: &mut Planta, parede: Id<Parede>, toque: PontoPlanta) -> Id<Movel> {
    let f = face_na_planta(p, parede, toque);
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 0.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    criado.movel
}

/// Duas salas do mesmo ambiente, lado a lado: a parede de baixo é contínua, de x 0 a 8000 (eixo de −75
/// a 8075), e uma parede em x 4000 separa as salas (interior de 0 a 3925 e de 4075 a 8000). Devolve a
/// planta e a parede de baixo.
fn duas_salas() -> (Planta, Id<Parede>) {
    let c = LadoReferencia::Centro;
    let ponto = |x: f64, y: f64| PontoPlanta::novo(x, y);
    let p = planta(&[
        (ponto(-75.0, -75.0), ponto(8075.0, -75.0), c, 150.0),
        (ponto(8075.0, -75.0), ponto(8075.0, 3075.0), c, 150.0),
        (ponto(8075.0, 3075.0), ponto(-75.0, 3075.0), c, 150.0),
        (ponto(-75.0, 3075.0), ponto(-75.0, -75.0), c, 150.0),
        (ponto(4000.0, -75.0), ponto(4000.0, 3075.0), c, 150.0),
    ]);
    let baixo = p.paredes[0];
    (p, baixo)
}

/// O balcão deitado: girado 90° em torno de x (a coluna Y vai para z). Com a origem em `x − 400`, o centro
/// do balcão cai em `x` (na planta).
fn deitado(x: f64) -> Transformacao {
    Transformacao {
        translacao: [x - 400.0, 1000.0, 0.0],
        rotacao: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    }
}

/// O balcão girado 90° em torno de z, com a origem em `x` e a planta girada `graus` (como `girado_90`,
/// junto com a sala).
fn girado_na_planta(x: f64, graus: f64) -> Transformacao {
    let t = pt(x, 560.0, graus);
    let (s, c) = (graus + 90.0).to_radians().sin_cos();
    Transformacao {
        translacao: [t.x, t.y, 0.0],
        rotacao: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

/// Um móvel livre com dois tampos de 800 x 560 x 18 mm, no ambiente dado, na posição dada, encostado na
/// parede de baixo da `cena` (o motor recusa parede de outro ambiente). Como `movel_livre` de `comum`, com
/// a posição e o ambiente escolhidos.
fn movel_livre_em(c: &mut Cena, ambiente: Id<Ambiente>, posicao: Transformacao) -> Id<Movel> {
    let baixo = c.baixo;
    let mm = |v: f64| Medida::de_mm(v).expect("mm");
    let (id, _) = c
        .projeto
        .transacao("móvel livre em outro lugar", |tx| {
            let material = tx.inserir(chapa("MDF-B18", "MDF Branco 18", 18, false));
            let movel = tx.inserir_movel(Movel {
                ambiente,
                nome: "Vizinho".into(),
                posicao,
                receita: None,
                ajustes: vec![],
                encostado_em: Some(baixo),
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            for z in [0.0, 852.0] {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Tampo,
                    comprimento: mm(800.0),
                    largura: mm(560.0),
                    espessura: mm(18.0),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao {
                        translacao: [0.0, 0.0, z],
                        ..Transformacao::identidade()
                    },
                    etiquetas: vec![],
                });
            }
            Ok(movel)
        })
        .expect("o móvel livre");
    id
}

/// A rotação do balcão de costas para a parede (como `movel_livre`), girada 90° em torno de z.
fn girado_90(x: f64) -> Transformacao {
    Transformacao {
        translacao: [x, 560.0, 0.0],
        rotacao: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    }
}

#[test]
fn balcao_sem_material_fica_a_definir_e_sem_frase_de_ferragem() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let s = situacao_do_movel(&c.projeto, id);
    assert!(s.material_a_definir, "as chapas são a definir");
    assert!(
        !s.pendencias
            .iter()
            .any(|f| f.contains("padrão construtivo não indica")),
        "as ferragens vazias ficam de fora: {:?}",
        s.pendencias
    );
}

#[test]
fn com_material_comum_as_frases_de_ferragem_aparecem_uma_vez_cada() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    trocar_por_materiais_comuns(&mut c);
    let s = situacao_do_movel(&c.projeto, id);
    assert!(!s.material_a_definir, "os materiais já têm código comum");
    let ferragens: Vec<&String> = s
        .pendencias
        .iter()
        .filter(|f| f.starts_with("O padrão construtivo não indica"))
        .collect();
    assert!(
        !ferragens.is_empty(),
        "sem material a definir, a ferragem vazia aparece"
    );
    for frase in &s.pendencias {
        assert!(
            frase.chars().next().is_some_and(char::is_uppercase),
            "primeira letra maiúscula: {frase}"
        );
        assert!(frase.ends_with('.'), "ponto final: {frase}");
        assert_eq!(frase.trim(), frase, "sem espaço nas pontas: {frase}");
    }
    let mut unicas = s.pendencias.clone();
    unicas.sort();
    unicas.dedup();
    assert_eq!(unicas.len(), s.pendencias.len(), "cada frase uma vez");
}

#[test]
fn situacao_nao_muda_o_projeto() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let antes: Projeto = c.projeto.clone();
    let _ = situacao_do_movel(&c.projeto, id);
    assert!(c.projeto == antes, "ler a situação não grava nada");
    trocar_por_materiais_comuns(&mut c);
    let antes: Projeto = c.projeto.clone();
    let _ = situacao_do_movel(&c.projeto, id);
    assert!(c.projeto == antes, "nem com material comum");
}

#[test]
fn movel_sem_receita_e_id_que_nao_existe_dao_vazio() {
    let mut c = cena(0.0);
    let livre = movel_livre(&mut c);
    let s = situacao_do_movel(&c.projeto, livre);
    assert!(
        !s.material_a_definir,
        "as chapas do móvel livre têm código comum"
    );
    assert!(s.pendencias.is_empty(), "sem receita, sem pendência");

    let s = situacao_do_movel(&c.projeto, Id::novo());
    assert!(!s.material_a_definir);
    assert!(s.pendencias.is_empty());
}

#[test]
fn balcao_girado_90_graus_fica_na_lista_de_encostados_fora() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    assert_eq!(
        encostados_fora(&c.projeto, &f),
        Ok(Vec::<String>::new()),
        "o balcão normal está na vista"
    );

    mudar_posicao(&mut c, id, girado_90(3500.0));
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    assert_eq!(
        encostados_fora(&c.projeto, &f),
        Ok(vec!["Balcão".to_string()])
    );
}

#[test]
fn movel_do_outro_lado_da_parede_nao_aparece() {
    // Sem cômodo na face, a regra do ambiente não vale: o móvel do vizinho (de pé, com a coluna Y
    // para o lado de fora da sala) só sai da lista pela regra do "outro lado".
    let mut c = cena_com(0.0, ComodoDe::Nenhum);
    let amb = c.amb;
    let vizinho = movel_livre_em(
        &mut c,
        amb,
        Transformacao {
            translacao: [2700.0, -560.0, 0.0],
            rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        },
    );
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    assert_eq!(
        encostados_fora(&c.projeto, &f),
        Ok(Vec::<String>::new()),
        "o móvel do outro lado não é desta vista: {vizinho:?}"
    );
}

#[test]
fn movel_a_5_metros_do_canto_fora_da_largura_da_face_aparece() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    // Distância 5000: a origem vai para x = −1000 do mundo (a face vai de x = 0 a 4000).
    mudar_posicao(&mut c, id, girado_normal(-1000.0));
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    assert_eq!(
        encostados_fora(&c.projeto, &f),
        Ok(vec!["Balcão".to_string()])
    );
}

/// O balcão de costas para a parede (a rotação do `criar_movel`), na origem `x` do mundo.
fn girado_normal(x: f64) -> Transformacao {
    Transformacao {
        translacao: [x, 560.0, 0.0],
        rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
    }
}

#[test]
fn parede_que_andou_devolve_erro() {
    let mut c = cena(0.0);
    let _ = balcao(&mut c);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    comum::mover_linha_y(&mut c.projeto, -75.0, -200.0);
    assert!(
        encostados_fora(&c.projeto, &f).is_err(),
        "a face antiga não serve mais"
    );
}

#[test]
fn balcao_do_comodo_vizinho_nao_aparece_na_face_daqui() {
    // Dois cômodos do mesmo ambiente, na mesma parede de baixo: o balcão do vizinho, reto, girado ou
    // deitado, não é desta face (`daqui`), mesmo encostado na mesma parede.
    for (vizinho, daqui) in [(6000.0, 2000.0), (2000.0, 6000.0)] {
        let posicoes = [
            ("reto", None),
            ("girado 90 graus", Some(girado_90(vizinho + 280.0))),
            ("deitado", Some(deitado(vizinho))),
        ];
        for (caso, posicao) in posicoes {
            let (mut p, baixo) = duas_salas();
            let id = criar_balcao(&mut p, baixo, PontoPlanta::novo(vizinho, 500.0));
            if let Some(t) = posicao {
                mudar_posicao_em(&mut p.projeto, id, t);
            }
            let f = face_na_planta(&p, baixo, PontoPlanta::novo(daqui, 500.0));
            assert_eq!(
                encostados_fora(&p.projeto, &f),
                Ok(Vec::<String>::new()),
                "{caso}: o balcão do cômodo em x {vizinho} não é da face em x {daqui}"
            );
        }
    }
}

#[test]
fn balcao_girado_no_vizinho_aparece_so_na_face_dele() {
    let (mut p, baixo) = duas_salas();
    let id = criar_balcao(&mut p, baixo, PontoPlanta::novo(6000.0, 500.0));
    mudar_posicao_em(&mut p.projeto, id, girado_90(6280.0));
    let do_vizinho = face_na_planta(&p, baixo, PontoPlanta::novo(6000.0, 500.0));
    assert_eq!(
        encostados_fora(&p.projeto, &do_vizinho),
        Ok(vec!["Balcão".to_string()])
    );
    let daqui = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, 500.0));
    assert_eq!(
        encostados_fora(&p.projeto, &daqui),
        Ok(Vec::<String>::new()),
        "um móvel aparece numa face só"
    );
}

#[test]
fn balcao_girado_na_sala_nao_aparece_na_face_do_corredor() {
    // Sala com corredor embaixo: a parede entre os dois é a última da lista (`paredes[4]`). O balcão
    // girado 90 graus na sala aparece na face da sala e não na do corredor, com a planta a 0 e a 30 graus.
    for graus in [0.0, 30.0] {
        let mut p = sala_girada(Sentido::OesteLeste, LadoReferencia::Centro, graus, true);
        let parede = p.paredes[4];
        let id = criar_balcao(&mut p, parede, pt(2000.0, 50.0, graus));
        mudar_posicao_em(&mut p.projeto, id, girado_na_planta(3000.0, graus));
        let da_sala = face_na_planta(&p, parede, pt(2000.0, 50.0, graus));
        let do_corredor = face_na_planta(&p, parede, pt(2000.0, -100.0, graus));
        assert_eq!(
            encostados_fora(&p.projeto, &do_corredor),
            Ok(Vec::<String>::new()),
            "graus {graus}: o balcão da sala não é da face do corredor"
        );
        assert_eq!(
            encostados_fora(&p.projeto, &da_sala),
            Ok(vec!["Balcão".to_string()]),
            "graus {graus}: o balcão da sala aparece na face da sala"
        );
    }
}

/// O centro do móvel em planta: o meio da caixa das chapas no mundo (x e y).
fn centro_de(projeto: &Projeto, id: Id<Movel>) -> (f64, f64) {
    let b = caixa_no_mundo(projeto, id);
    ((b[0] + b[1]) / 2.0, (b[2] + b[3]) / 2.0)
}

/// Move o móvel, sem girar, até o centro dele em planta ficar em `(x, y)`.
fn centrar_em(projeto: &mut Projeto, id: Id<Movel>, x: f64, y: f64) {
    let (cx, cy) = centro_de(projeto, id);
    let mut posicao = projeto.obter(id).expect("o móvel").posicao;
    posicao.translacao[0] += x - cx;
    posicao.translacao[1] += y - cy;
    mudar_posicao_em(projeto, id, posicao);
}

/// Uma sala de x 0 a 4000 e y 0 a 3000, com um corredor embaixo (y −1350 a −150, x 0 a 8000). A parede
/// de baixo é contínua, de x 0 a 8000 (eixo de −75 a 8075), e é `paredes[0]`, a que a sala e o
/// corredor veem cada um do seu lado.
fn sala_e_corredor() -> (Planta, Id<Parede>) {
    let c = LadoReferencia::Centro;
    let ponto = |x: f64, y: f64| PontoPlanta::novo(x, y);
    let p = planta(&[
        (ponto(-75.0, -75.0), ponto(8075.0, -75.0), c, 150.0),
        (ponto(-75.0, -75.0), ponto(-75.0, 3075.0), c, 150.0),
        (ponto(-75.0, 3075.0), ponto(4075.0, 3075.0), c, 150.0),
        (ponto(4075.0, 3075.0), ponto(4075.0, -75.0), c, 150.0),
        (ponto(-75.0, -1425.0), ponto(8075.0, -1425.0), c, 150.0),
        (ponto(-75.0, -1425.0), ponto(-75.0, -75.0), c, 150.0),
        (ponto(8075.0, -1425.0), ponto(8075.0, -75.0), c, 150.0),
    ]);
    let baixo = p.paredes[0];
    (p, baixo)
}

/// Uma parede sozinha, de x 0 a 4000 (eixo em y −75), sem espaço fechado de nenhum lado: parede solta.
fn parede_solta() -> (Planta, Id<Parede>) {
    let c = LadoReferencia::Centro;
    let p = planta(&[(
        PontoPlanta::novo(-75.0, -75.0),
        PontoPlanta::novo(4075.0, -75.0),
        c,
        150.0,
    )]);
    let parede = p.paredes[0];
    (p, parede)
}

#[test]
fn balcao_girado_em_comodo_de_outro_ambiente_aparece() {
    // O cômodo da face é de outro ambiente, mas o móvel é o da parede: a posição diz de quem ele é.
    let mut c = cena_com(0.0, ComodoDe::Outro);
    let id = balcao(&mut c);
    mudar_posicao(&mut c, id, girado_90(3500.0));
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    assert_eq!(
        encostados_fora(&c.projeto, &f),
        Ok(vec!["Balcão".to_string()]),
        "o ambiente do cômodo não tira o móvel girado da lista"
    );
}

#[test]
fn balcao_reto_arrastado_para_fora_aparece_na_face_da_sala() {
    // De costas para a parede, como nasce, com o centro em (−1000, −1000): fora da casa, sem cômodo do
    // lado de fora. Fora da largura da face (x 0 a 4000), senão `vistos` o mostra na vista e a lista
    // nem o vê. A face da sala o acusa.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    centrar_em(&mut c.projeto, id, -1000.0, -1000.0);
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    assert_eq!(
        encostados_fora(&c.projeto, &f),
        Ok(vec!["Balcão".to_string()]),
        "o balcão reto fora da casa é acusado pela face da sala"
    );
}

#[test]
fn balcao_reto_fora_da_sala_aparece_so_na_face_da_sala() {
    // De costas para a parede da sala, com o centro em x 5000 (fora da sala, no trecho que o corredor
    // também cobre): a face da sala o acusa, e a do corredor não.
    let (mut p, baixo) = sala_e_corredor();
    let id = criar_balcao(&mut p, baixo, PontoPlanta::novo(2000.0, 50.0));
    centrar_em(&mut p.projeto, id, 5000.0, 280.0);
    let da_sala = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, 50.0));
    let do_corredor = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, -300.0));
    assert_eq!(
        encostados_fora(&p.projeto, &da_sala),
        Ok(vec!["Balcão".to_string()]),
        "o balcão de costas para a sala aparece na face da sala"
    );
    assert_eq!(
        encostados_fora(&p.projeto, &do_corredor),
        Ok(Vec::<String>::new()),
        "e não na face do corredor"
    );
}

#[test]
fn balcao_de_um_comodo_nao_aparece_na_face_do_outro() {
    // Cada balcão está na vista da sua face. Na face do outro cômodo, nenhum dos dois aparece.
    let (mut p, baixo) = sala_e_corredor();
    let _ = criar_balcao(&mut p, baixo, PontoPlanta::novo(2000.0, 50.0));
    let _ = criar_balcao(&mut p, baixo, PontoPlanta::novo(2000.0, -300.0));
    let da_sala = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, 50.0));
    let do_corredor = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, -300.0));
    assert_eq!(
        encostados_fora(&p.projeto, &da_sala),
        Ok(Vec::<String>::new()),
        "o balcão do corredor não é da face da sala"
    );
    assert_eq!(
        encostados_fora(&p.projeto, &do_corredor),
        Ok(Vec::<String>::new()),
        "o balcão da sala não é da face do corredor"
    );
}

#[test]
fn balcao_girado_no_corredor_aparece_so_na_face_do_corredor() {
    let (mut p, baixo) = sala_e_corredor();
    let id = criar_balcao(&mut p, baixo, PontoPlanta::novo(2000.0, -300.0));
    let (x, y) = centro_de(&p.projeto, id);
    mudar_posicao_em(&mut p.projeto, id, girado_90(0.0));
    centrar_em(&mut p.projeto, id, x, y);
    let do_corredor = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, -300.0));
    let da_sala = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, 50.0));
    assert_eq!(
        encostados_fora(&p.projeto, &do_corredor),
        Ok(vec!["Balcão".to_string()]),
        "o balcão girado no corredor aparece na face do corredor"
    );
    assert_eq!(
        encostados_fora(&p.projeto, &da_sala),
        Ok(Vec::<String>::new()),
        "e não na face da sala"
    );
}

#[test]
fn parede_solta_so_mostra_o_girado() {
    let (mut p, parede) = parede_solta();
    let id = criar_balcao(&mut p, parede, PontoPlanta::novo(2000.0, 50.0));
    let f = face_na_planta(&p, parede, PontoPlanta::novo(2000.0, 50.0));
    assert_eq!(
        encostados_fora(&p.projeto, &f),
        Ok(Vec::<String>::new()),
        "o balcão criado na parede solta está na vista"
    );
    let (x, y) = centro_de(&p.projeto, id);
    mudar_posicao_em(&mut p.projeto, id, girado_90(0.0));
    centrar_em(&mut p.projeto, id, x, y);
    let f = face_na_planta(&p, parede, PontoPlanta::novo(2000.0, 50.0));
    assert_eq!(
        encostados_fora(&p.projeto, &f),
        Ok(vec!["Balcão".to_string()]),
        "girado 90 graus, a parede solta o acusa"
    );
}

#[test]
fn o_nivel_elevado_da_o_mesmo_que_o_terreo() {
    for elevacao in [0.0, 3000.0] {
        let mut c = cena(elevacao);
        let id = balcao(&mut c);
        mudar_posicao(&mut c, id, girado_90(3500.0));
        let f = face_de(&c, c.baixo, 2000.0, -75.0);
        assert_eq!(
            encostados_fora(&c.projeto, &f),
            Ok(vec!["Balcão".to_string()]),
            "girado, no nível de elevação {elevacao}"
        );

        let mut c = cena(elevacao);
        let id = balcao(&mut c);
        centrar_em(&mut c.projeto, id, -1000.0, -1000.0);
        let f = face_de(&c, c.baixo, 2000.0, -75.0);
        assert_eq!(
            encostados_fora(&c.projeto, &f),
            Ok(vec!["Balcão".to_string()]),
            "reto, arrastado para fora, no nível de elevação {elevacao}"
        );

        let mut c = cena(elevacao);
        let _ = balcao(&mut c);
        let f = face_de(&c, c.baixo, 2000.0, -75.0);
        assert_eq!(
            encostados_fora(&c.projeto, &f),
            Ok(Vec::<String>::new()),
            "reto, na vista, no nível de elevação {elevacao}"
        );
    }
}

/// Como `sala_e_corredor`, mas o cômodo do corredor é de outro ambiente (B). A sala e a parede de baixo
/// são do ambiente A, o da parede; o móvel criado nela é do A, como o `modelo` manda.
fn sala_e_corredor_de_outro_ambiente() -> (Planta, Id<Parede>) {
    let (mut p, baixo) = sala_e_corredor();
    let nivel = p.nivel;
    let corredor = p
        .projeto
        .comodos()
        .iter()
        .find(|(_, c)| c.contorno.iter().all(|q| q.y < -75.0))
        .map(|(id, _)| id)
        .expect("o cômodo do corredor");
    p.projeto
        .transacao("corredor de outro ambiente", |tx| {
            let outro = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Corredor".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            tx.alterar(corredor, |c: &mut Comodo| c.ambiente = Some(outro))?;
            Ok(())
        })
        .expect("o corredor é de outro ambiente");
    (p, baixo)
}

#[test]
fn balcao_do_corredor_levado_sem_girar_aparece_so_na_face_do_corredor() {
    // Criado na face do corredor, de costas para a parede, com o ambiente A da parede (o cômodo do
    // corredor é de B). Levado sem girar para (−1000, −430), fora do trecho: a face do corredor o acusa,
    // mesmo com o ambiente diferente; a da sala não, porque ele está do outro lado, de costas para a sala.
    let (mut p, baixo) = sala_e_corredor_de_outro_ambiente();
    let id = criar_balcao(&mut p, baixo, PontoPlanta::novo(2000.0, -300.0));
    let ambiente_da_parede = p.projeto.obter(baixo).expect("a parede").ambiente;
    assert_eq!(
        p.projeto.obter(id).expect("o balcão").ambiente,
        ambiente_da_parede,
        "o balcão é do ambiente da parede"
    );
    centrar_em(&mut p.projeto, id, -1000.0, -430.0);
    assert!(
        face_no_toque(
            &p.projeto,
            p.nivel,
            baixo,
            PontoPlanta::novo(-1000.0, -430.0)
        )
        .is_none(),
        "fora do trecho, o toque não acha face"
    );
    let do_corredor = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, -300.0));
    let da_sala = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, 50.0));
    assert_eq!(
        encostados_fora(&p.projeto, &do_corredor),
        Ok(vec!["Balcão".to_string()]),
        "o balcão certo do corredor é acusado pela face dele"
    );
    assert_eq!(
        encostados_fora(&p.projeto, &da_sala),
        Ok(Vec::<String>::new()),
        "e não pela face da sala"
    );
}

#[test]
fn balcao_girado_na_sala_so_aparece_na_face_da_sala_com_outro_ambiente_no_corredor() {
    // Criado na sala, girado 90 graus e levado para (−1000, 500), fora do trecho. O móvel é do ambiente A
    // e o cômodo do corredor é de B: a face do corredor não o mostra; a da sala, sim.
    let (mut p, baixo) = sala_e_corredor_de_outro_ambiente();
    let id = criar_balcao(&mut p, baixo, PontoPlanta::novo(2000.0, 50.0));
    mudar_posicao_em(&mut p.projeto, id, girado_90(0.0));
    centrar_em(&mut p.projeto, id, -1000.0, 500.0);
    assert!(
        face_no_toque(
            &p.projeto,
            p.nivel,
            baixo,
            PontoPlanta::novo(-1000.0, 500.0)
        )
        .is_none(),
        "fora do trecho, o toque não acha face"
    );
    let da_sala = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, 50.0));
    let do_corredor = face_na_planta(&p, baixo, PontoPlanta::novo(2000.0, -300.0));
    assert_eq!(
        encostados_fora(&p.projeto, &do_corredor),
        Ok(Vec::<String>::new()),
        "o ambiente do cômodo do corredor (B) não é o do balcão (A)"
    );
    assert_eq!(
        encostados_fora(&p.projeto, &da_sala),
        Ok(vec!["Balcão".to_string()]),
        "na face da sala, o balcão aparece"
    );
}
