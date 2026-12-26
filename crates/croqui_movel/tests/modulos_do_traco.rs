//! Dividir o traço riscado em módulos (`oferta_no_traco` e `criar_modulos`): a oferta sem gravar, os
//! módulos criados com um passo de desfazer, a igualdade com `criar_movel` nos mesmos lugares, a
//! parede maior que a face, o aéreo, as recusas e a falha do motor. Números escritos à mão. Sala de
//! `comum::cena`: a face da parede de baixo tem 4000 mm, de x 0 a 4000, com o canto esquerdo de quem
//! olha no x = 0.

mod comum;

use chapas::IdsAleatorios;
use comum::{Cena, ComodoDe, cena, cena_com, chapa, face_de, parede, perto, ret, sala};
use croqui::elevacao::Face;
use croqui_movel::{
    AvisoDoMovel, ModulosDoTraco, MovelDaFace, OfertaDeModulos, Retangulo, TipoDeMovel, avisos,
    criar_modulos, criar_movel, moveis_da_face, oferta_no_traco,
};
use modelo::{Ambiente, Historico, Id, Material, Movel, Parede, Projeto, Registro, Transformacao};

/// A face da parede de baixo, tocada em x 2000, y −75.
fn face_da_sala(c: &Cena) -> Face {
    face_de(c, c.baixo, 2000.0, -75.0)
}

/// A oferta do traço na parede de baixo, sem gravar.
fn oferta(c: &Cena, tipo: TipoDeMovel, r: &Retangulo) -> Result<Option<OfertaDeModulos>, String> {
    oferta_no_traco(&c.projeto, &face_da_sala(c), tipo, r)
}

/// Cria os módulos do traço na parede de baixo.
fn dividir_traco(
    c: &mut Cena,
    tipo: TipoDeMovel,
    r: &Retangulo,
    modulos: u32,
) -> Result<(ModulosDoTraco, Registro), String> {
    let f = face_da_sala(c);
    criar_modulos(&mut c.projeto, &f, tipo, r, modulos, &mut IdsAleatorios)
}

/// Cria um móvel com `criar_movel` no retângulo, na parede de baixo.
fn criar_na_sala(c: &mut Cena, tipo: TipoDeMovel, r: &Retangulo) -> Id<Movel> {
    let f = face_da_sala(c);
    criar_movel(&mut c.projeto, &f, tipo, r, &mut IdsAleatorios)
        .expect("o móvel é criado")
        .0
        .movel
}

/// Os móveis da parede de baixo, como a face os vê.
fn vistos(c: &Cena) -> Vec<MovelDaFace> {
    moveis_da_face(&c.projeto, &face_da_sala(c)).expect("a face")
}

fn visto(c: &Cena, id: Id<Movel>) -> MovelDaFace {
    vistos(c)
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face")
}

/// A frase de uma recusa (`Err`); `Ok` faz o teste cair.
fn frase<T>(r: Result<T, String>) -> String {
    match r {
        Err(frase) => frase,
        Ok(_) => panic!("devia ser recusado"),
    }
}

/// A recusa de `criar_modulos`: a frase, e o projeto igual ao que era antes.
fn recusa_traco(c: &mut Cena, tipo: TipoDeMovel, r: &Retangulo, modulos: u32) -> String {
    let antes = c.projeto.clone();
    let texto = frase(dividir_traco(c, tipo, r, modulos));
    assert!(
        c.projeto == antes,
        "a recusa deixou o projeto mexido: {texto}"
    );
    texto
}

fn n_materiais(p: &Projeto) -> usize {
    p.materiais().iter().count()
}

/// O código do material `id` no projeto, ou "?" se não há.
fn codigo(p: &Projeto, id: Option<Id<Material>>) -> String {
    id.and_then(|i| p.obter(i))
        .map_or_else(|| "?".to_string(), |m| m.codigo.clone())
}

/// Tira os ids de um texto de `Debug` (`Id(uuid)` vira `Id`): os ids são sorteados.
fn sem_ids(s: &str) -> String {
    let mut out = String::new();
    let mut resto = s;
    while let Some(i) = resto.find("Id(") {
        out.push_str(&resto[..i]);
        out.push_str("Id");
        let depois = &resto[i + 3..];
        resto = depois.find(')').map_or("", |j| &depois[j + 1..]);
    }
    out.push_str(resto);
    out
}

/// A transformação com três casas, como texto.
fn pos(t: &Transformacao) -> String {
    let r = |v: f64| ((v * 1000.0).round() / 1000.0) + 0.0;
    let rot: Vec<f64> = t.rotacao.iter().flatten().map(|v| r(*v)).collect();
    let tra: Vec<f64> = t.translacao.iter().map(|v| r(*v)).collect();
    format!("t={tra:?} r={rot:?}")
}

/// As chapas do móvel como texto, sem ids (o código do material vale no lugar do id): número,
/// nome, papel, medidas, veio, fitas, posição e usinagens. A ordem da lista não conta.
fn chapas_sem_ids(p: &Projeto, movel: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = p
        .chapas_do_movel(movel)
        .map(|(_, c)| {
            let f = &c.fitas;
            let usinagens: Vec<String> = c
                .usinagens
                .iter()
                .map(|u| sem_ids(&format!("{u:?}")))
                .collect();
            format!(
                "{} {:?} {:?} {:?} {:?} {:?} {} {:?} fitas=[{} {} {} {}] {} usinagens={usinagens:?}",
                c.numero,
                c.nome,
                c.papel,
                c.comprimento,
                c.largura,
                c.espessura,
                codigo(p, Some(c.material)),
                c.veio,
                codigo(p, f.c1),
                codigo(p, f.c2),
                codigo(p, f.l1),
                codigo(p, f.l2),
                pos(&c.posicao),
            )
        })
        .collect();
    v.sort();
    v
}

/// As ferragens do móvel como texto, sem ids, ordenadas.
fn ferragens_sem_ids(p: &Projeto, movel: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = p
        .ferragens_do_movel(movel)
        .map(|(_, f)| {
            sem_ids(&format!(
                "origem={:?} item={:?} posicao={:?} afastamento={:?} chapas={}",
                f.origem,
                f.item,
                f.posicao,
                f.afastamento,
                f.chapas.len()
            ))
        })
        .collect();
    v.sort();
    v
}

/// Os códigos dos materiais da receita do móvel (caixa, fundo, frente e fitas da caixa e da frente).
fn materiais_do(p: &Projeto, movel: Id<Movel>) -> Vec<String> {
    let t = &p
        .obter(movel)
        .expect("móvel")
        .receita
        .as_ref()
        .expect("receita")
        .trechos[0]
        .caixa;
    [
        Some(t.material_caixa),
        Some(t.material_fundo),
        Some(t.material_frente),
        t.material_fita_caixa,
        t.material_fita_frente,
    ]
    .into_iter()
    .map(|id| codigo(p, id))
    .collect()
}

/// Troca os materiais da caixa (caixa e frente) e do fundo de um móvel.
fn trocar_caixa(c: &mut Cena, movel: Id<Movel>, caixa: Id<Material>, fundo: Id<Material>) {
    c.projeto
        .transacao("materiais da referência", |tx| {
            tx.alterar(movel, |mv: &mut Movel| {
                let t = &mut mv.receita.as_mut().expect("receita").trechos[0];
                t.caixa.material_caixa = caixa;
                t.caixa.material_frente = caixa;
                t.caixa.material_fundo = fundo;
            })
        })
        .expect("trocar materiais");
}

/// A sala de `cena(0.0)`, com a parede de baixo A (`c.baixo`, da sala, de (−75, −75) a (4075, −75))
/// e, depois do cômodo, a parede B do ambiente "Outro", na mesma linha e com a mesma espessura, de
/// (3500, −75) a (4075, −75). Na face da sala (`face_de` no x 2000), A cobre 0 a 4000 e B cobre 0 a
/// 500. Devolve a cena, a parede da sala (A) e o ambiente "Outro".
///
/// B tem de ter id menor que A: no traço de 0 a 300 as duas cobrem o mesmo tanto, com o mesmo `x0`,
/// e `escolher_parede` fica com a primeira da lista, que está em ordem de id. Os ids são sorteados,
/// então a cena se monta de novo (até 64 vezes) até sair com `b < a`, e a cena fica sempre a mesma.
fn duas_paredes() -> (Cena, Id<Parede>, Id<Ambiente>) {
    let (c, outro) = (0..64)
        .find_map(|_| {
            let mut c = cena(0.0);
            let nivel = c.nivel;
            let ((outro, b), _) = c
                .projeto
                .transacao("a parede B vai ao outro ambiente", |tx| {
                    let outro = tx.inserir(Ambiente {
                        codigo: 1,
                        nome: "Outro".into(),
                        pe_direito: 2700.0,
                        ordem: 1,
                        nivel: Some(nivel),
                        etiquetas: vec![],
                    });
                    let b = tx.inserir(parede(outro, (3500.0, -75.0), (4075.0, -75.0)));
                    Ok((outro, b))
                })
                .expect("a parede B");
            (b < c.baixo).then_some((c, outro))
        })
        .expect("a parede B com id menor que a da sala, em 64 sorteios");
    let baixo = c.baixo;
    (c, baixo, outro)
}

/// Nenhum aviso de "no lugar de outro móvel" no móvel.
fn sem_mesmo_lugar(c: &Cena, id: Id<Movel>) {
    let av = avisos(&c.projeto, &face_da_sala(c), id).expect("os avisos");
    assert!(
        !av.iter()
            .any(|a| matches!(a, AvisoDoMovel::NoLugarDeOutroMovel { .. })),
        "avisos do móvel {id:?}: {av:?}"
    );
}

#[test]
fn oferta_do_traco_de_3000_vai_de_2_a_8_e_nao_grava() {
    let c = cena(0.0);
    let antes = c.projeto.clone();
    let o = oferta(&c, TipoDeMovel::Base, &ret(200.0, 3200.0, 0.0, 870.0))
        .expect("a oferta")
        .expect("há oferta");
    assert!(perto(o.total, 3000.0), "total {}", o.total);
    assert_eq!((o.minimo, o.maximo), (2, 8));
    assert_eq!(o.sem_aviso, Some(3));
    assert!(c.projeto == antes, "a oferta gravou no projeto");
}

#[test]
fn criar_modulos_com_dois_cria_dois_balcoes_e_um_desfazer_volta_tudo() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    let (criados, registro) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(200.0, 3200.0, 0.0, 870.0),
        2,
    )
    .expect("cria em dois");
    assert_eq!(registro.nome, "Criar Balcão em 2 módulos");
    assert!(!criados.ambiente_da_parede);
    let ids = &criados.criados.moveis;
    assert_eq!(ids.len(), 2, "módulos: {ids:?}");
    let (a_id, b_id) = (ids[0], ids[1]);
    let (a, b) = (visto(&c, a_id), visto(&c, b_id));
    assert!(
        perto(a.distancia, 200.0) && perto(a.largura, 1500.0),
        "primeiro: {a:?}"
    );
    assert!(
        perto(b.distancia, 1700.0) && perto(b.largura, 1500.0),
        "segundo: {b:?}"
    );
    assert!(
        perto(a.base, 0.0) && perto(b.base, 0.0),
        "base: {a:?} {b:?}"
    );
    assert!(
        perto(a.altura, 870.0) && perto(b.altura, 870.0),
        "altura: {a:?} {b:?}"
    );
    for id in [a_id, b_id] {
        assert_eq!(c.projeto.obter(id).expect("módulo").nome, "Balcão");
        sem_mesmo_lugar(&c, id);
    }
    let numeros: Vec<_> = [a_id, b_id]
        .iter()
        .map(|id| c.projeto.obter(*id).expect("módulo").numero)
        .collect();
    assert_eq!(numeros, vec![1, 2]);

    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(&mut c.projeto).expect("desfazer");
    assert!(
        c.projeto == antes,
        "o desfazer não voltou ao projeto de antes"
    );
    assert_eq!(n_materiais(&c.projeto), 0, "sobrou material a definir");
}

#[test]
fn criar_modulos_numera_depois_do_maior_que_ja_existe() {
    let mut c = cena(0.0);
    let existente = criar_na_sala(&mut c, TipoDeMovel::Base, &ret(3300.0, 3900.0, 0.0, 870.0));
    assert_eq!(c.projeto.obter(existente).expect("móvel").numero, 1);
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(200.0, 3200.0, 0.0, 870.0),
        2,
    )
    .expect("cria em dois");
    let mut numeros: Vec<_> = criados
        .criados
        .moveis
        .iter()
        .map(|id| c.projeto.obter(*id).expect("módulo").numero)
        .collect();
    numeros.sort();
    assert_eq!(numeros, vec![2, 3]);
}

#[test]
fn criar_modulos_sai_igual_a_criar_os_moveis_nos_mesmos_lugares() {
    let mut c = cena(0.0);
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(200.0, 3200.0, 0.0, 870.0),
        2,
    )
    .expect("cria em dois");
    let mut outro = cena(0.0);
    let primeiro = criar_na_sala(
        &mut outro,
        TipoDeMovel::Base,
        &ret(200.0, 1700.0, 0.0, 870.0),
    );
    let segundo = criar_na_sala(
        &mut outro,
        TipoDeMovel::Base,
        &ret(1700.0, 3200.0, 0.0, 870.0),
    );
    let ids = &criados.criados.moveis;
    for (do_traco, de_la) in [(ids[0], primeiro), (ids[1], segundo)] {
        assert!(
            !chapas_sem_ids(&c.projeto, do_traco).is_empty(),
            "o módulo não tem chapas"
        );
        assert_eq!(
            chapas_sem_ids(&c.projeto, do_traco),
            chapas_sem_ids(&outro.projeto, de_la),
            "chapas"
        );
        assert_eq!(
            ferragens_sem_ids(&c.projeto, do_traco),
            ferragens_sem_ids(&outro.projeto, de_la),
            "ferragens"
        );
        let (a, b) = (
            c.projeto.obter(do_traco).expect("módulo"),
            outro.projeto.obter(de_la).expect("móvel"),
        );
        assert_eq!(pos(&a.posicao), pos(&b.posicao), "posição");
        assert_eq!(a.ambiente, c.amb, "ambiente do módulo");
        assert_eq!(b.ambiente, outro.amb, "ambiente do móvel de comparação");
        assert_eq!(a.encostado_em, Some(c.baixo), "parede do módulo");
        assert_eq!(b.encostado_em, Some(outro.baixo), "parede do móvel");
    }
}

#[test]
fn traco_que_passa_da_parede_fica_na_face() {
    let mut c = cena(0.0);
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(-20.0, 4020.0, 0.0, 870.0),
        2,
    )
    .expect("divide");
    let ids = &criados.criados.moveis;
    let (a, b) = (visto(&c, ids[0]), visto(&c, ids[1]));
    assert!(perto(a.distancia, 0.0) && perto(a.largura, 2000.0), "{a:?}");
    assert!(
        perto(b.distancia, 2000.0) && perto(b.largura, 2000.0),
        "{b:?}"
    );
}

#[test]
fn parede_com_largura_quebrada_soma_a_largura_que_criar_da() {
    // Face de 3775,33 mm: `criar_movel` tira a largura com uma casa (0,1 mm), como em criar.rs.
    let mut c = sala(0.0, ComodoDe::Sala, 3850.33);
    assert!(perto(face_da_sala(&c).largura, 3775.33));
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(-20.0, 3800.0, 0.0, 870.0),
        2,
    )
    .expect("divide");
    let ids = &criados.criados.moveis;
    let (a, b) = (visto(&c, ids[0]), visto(&c, ids[1]));
    assert!(perto(a.distancia, 0.0), "{a:?}");
    assert!(perto(b.distancia, a.largura), "{b:?}");
    assert!(
        perto(a.largura + b.largura, 3775.3),
        "soma {}",
        a.largura + b.largura
    );
}

#[test]
fn aereo_dividido_fica_com_a_base_e_a_altura_do_traco() {
    let mut c = cena(0.0);
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Aereo,
        &ret(200.0, 3200.0, 1500.0, 2200.0),
        2,
    )
    .expect("divide");
    for id in criados.criados.moveis.iter().copied() {
        let m = visto(&c, id);
        assert!(perto(m.base, 1500.0) && perto(m.altura, 700.0), "{m:?}");
    }
}

#[test]
fn traco_que_cabe_na_chapa_nao_tem_oferta_e_nao_cria() {
    let mut c = cena(0.0);
    let r = ret(200.0, 1500.0, 0.0, 870.0);
    assert!(
        oferta(&c, TipoDeMovel::Base, &r)
            .expect("a oferta")
            .is_none()
    );
    let antes = c.projeto.clone();
    let texto = frase(dividir_traco(&mut c, TipoDeMovel::Base, &r, 2));
    assert_eq!(
        texto,
        "Esse móvel não se divide em módulos. Desenhe de novo."
    );
    assert!(c.projeto == antes);
}

#[test]
fn altura_acima_da_chapa_com_largura_acima_recusa_com_a_frase_do_pequeno() {
    let mut c = cena(0.0);
    // Altura total de 3000: a caixa passa dos 2750 mm da chapa. A largura (3000) se resolve com
    // módulos; quem impede é a altura, e a frase é a do móvel de 300 mm no mesmo traço.
    let r = ret(200.0, 3200.0, 0.0, 3000.0);
    let f = face_da_sala(&c);
    let do_pequeno = frase(criar_movel(
        &mut c.projeto.clone(),
        &f,
        TipoDeMovel::Base,
        &ret(200.0, 500.0, 0.0, 3000.0),
        &mut IdsAleatorios,
    ));
    assert!(do_pequeno.contains("altura"), "{do_pequeno}");
    assert_eq!(frase(oferta(&c, TipoDeMovel::Base, &r)), do_pequeno);
    assert_eq!(recusa_traco(&mut c, TipoDeMovel::Base, &r, 2), do_pequeno);
}

#[test]
fn mais_de_oito_modulos_recusa_com_risque_em_partes() {
    let mut c = sala(0.0, ComodoDe::Sala, 25075.0);
    let r = ret(200.0, 23000.0, 0.0, 870.0);
    let da_oferta = frase(oferta(&c, TipoDeMovel::Base, &r));
    assert!(
        da_oferta.ends_with("Risque o móvel em partes."),
        "{da_oferta}"
    );
    let da_criacao = recusa_traco(&mut c, TipoDeMovel::Base, &r, 2);
    assert_eq!(da_oferta, da_criacao);
}

#[test]
fn modulos_fora_da_faixa_recusam_com_a_faixa_e_nao_mexem() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    let r = ret(200.0, 3200.0, 0.0, 870.0);
    assert_eq!(
        recusa_traco(&mut c, TipoDeMovel::Base, &r, 1),
        "Escolha de 2 a 8 módulos."
    );
    assert_eq!(
        recusa_traco(&mut c, TipoDeMovel::Base, &r, 9),
        "Escolha de 2 a 8 módulos."
    );
    assert!(c.projeto == antes);
}

#[test]
fn material_de_referencia_com_espessura_zero_nao_deixa_criar_modulos() {
    let mut c = cena(0.0);
    let fonte = criar_na_sala(&mut c, TipoDeMovel::Base, &ret(500.0, 1300.0, 40.0, 870.0));
    let ((fina, b06), _) = c
        .projeto
        .transacao("chapas", |tx| {
            Ok((
                tx.inserir(chapa("MDF-ZERO", "MDF zero", 0, false)),
                tx.inserir(chapa("MDF-B06", "MDF Branco 6", 6, false)),
            ))
        })
        .expect("chapas");
    c.projeto
        .transacao("materiais da referência", |tx| {
            tx.alterar(fonte, |mv: &mut Movel| {
                let r = mv.receita.as_mut().expect("receita");
                let t = &mut r.trechos[0];
                t.caixa.material_caixa = fina;
                t.caixa.material_frente = fina;
                t.caixa.material_fundo = b06;
            })
        })
        .expect("trocar materiais");
    // O motor recusa o móvel pequeno da cópia (300 mm com a chapa de espessura 0): a oferta é Err.
    let motor = criar_movel(
        &mut c.projeto.clone(),
        &face_da_sala(&c),
        TipoDeMovel::Base,
        &ret(200.0, 500.0, 0.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect_err("o motor recusa");
    assert!(
        motor.starts_with("Não foi possível criar o móvel: "),
        "{motor}"
    );
    // A prévia recusa a largura de 3000 (o traço inteiro), e a oferta é `Err` com a frase do móvel
    // pequeno que o motor recusou: a criação diz a mesma coisa. Projeto igual.
    let r = ret(200.0, 3200.0, 0.0, 870.0);
    let da_oferta = frase(oferta(&c, TipoDeMovel::Base, &r));
    assert!(
        da_oferta.starts_with("Não foi possível criar o móvel: "),
        "{da_oferta}"
    );
    assert!(!da_oferta.contains("dividir"), "{da_oferta}");
    let antes = c.projeto.clone();
    assert_eq!(
        frase(dividir_traco(&mut c, TipoDeMovel::Base, &r, 2)),
        da_oferta
    );
    assert!(c.projeto == antes, "a falha deixou o projeto mexido");
}

#[test]
fn duas_paredes_de_ambientes_diferentes_seguem_a_parede_dominante() {
    let (mut c, da_sala, outro) = duas_paredes();
    // A cena, antes de tudo: as duas paredes na face, com as faixas e o ambiente de cada uma.
    let f0 = face_de(&c, da_sala, 2000.0, -75.0);
    assert_eq!(f0.paredes.len(), 2, "paredes da face: {:?}", f0.paredes);
    let (b_face, a_face) = (f0.paredes[0], f0.paredes[1]);
    assert!(
        perto(b_face.x0, 0.0) && perto(b_face.x1, 500.0),
        "B na face: {b_face:?}"
    );
    assert!(
        perto(a_face.x0, 0.0) && perto(a_face.x1, 4000.0),
        "A na face: {a_face:?}"
    );
    assert_eq!(a_face.parede, da_sala, "a de 0 a 4000 é a da sala");
    assert_eq!(
        c.projeto.obter(b_face.parede).expect("B").ambiente,
        outro,
        "ambiente de B"
    );
    assert_eq!(
        c.projeto.obter(a_face.parede).expect("A").ambiente,
        c.amb,
        "ambiente de A"
    );
    let ((b18, m18, b06), _) = c
        .projeto
        .transacao("materiais", |tx| {
            Ok((
                tx.inserir(chapa("MDF-B18", "MDF Branco 18", 18, false)),
                tx.inserir(chapa("MDF-M18", "MDF Madeira 18", 18, false)),
                tx.inserir(chapa("MDF-B06", "MDF Branco 6", 6, false)),
            ))
        })
        .expect("materiais");
    let f = face_de(&c, da_sala, 2000.0, -75.0);
    let sala_mov = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("referência da sala")
    .0
    .movel;
    // Criado depois, com número maior: a sala tem de ganhar pela parede, não pelo número.
    let outro_mov = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(0.0, 400.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("referência do outro")
    .0
    .movel;
    assert_eq!(c.projeto.obter(outro_mov).expect("móvel").ambiente, outro);
    trocar_caixa(&mut c, sala_mov, b18, b06);
    trocar_caixa(&mut c, outro_mov, m18, b06);

    // Um móvel de 2000 que cabe na chapa e tem a mesma parede dominante: o que `criar_movel` dá.
    let mut esperado = c.projeto.clone();
    let (ref_criado, _) = criar_movel(
        &mut esperado,
        &f,
        TipoDeMovel::Base,
        &ret(0.0, 2000.0, 0.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("criar de referência");
    let ref_mov = ref_criado.movel;
    assert_eq!(ref_criado.ambiente, c.amb);
    assert!(!ref_criado.ambiente_da_parede);

    let (modulos, _) = criar_modulos(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(0.0, 3000.0, 0.0, 870.0),
        2,
        &mut IdsAleatorios,
    )
    .expect("cria em dois");
    assert_eq!(modulos.ambiente_da_parede, ref_criado.ambiente_da_parede);
    let esperados = materiais_do(&esperado, ref_mov);
    assert_eq!(
        esperados[0], "MDF-B18",
        "a referência da sala: {esperados:?}"
    );
    for id in modulos.criados.moveis.iter().copied() {
        let m = c.projeto.obter(id).expect("módulo");
        assert_eq!(m.ambiente, c.amb, "ambiente");
        assert_eq!(m.encostado_em, Some(da_sala), "parede");
        assert_eq!(materiais_do(&c.projeto, id), esperados, "materiais");
    }
}

#[test]
fn parede_de_3775_37_soma_3775_3_sem_arredondar_para_cima() {
    let mut c = sala(0.0, ComodoDe::Sala, 3850.37);
    assert!(perto(face_da_sala(&c).largura, 3775.37));
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(-20.0, 3800.0, 0.0, 870.0),
        2,
    )
    .expect("divide");
    let ids = &criados.criados.moveis;
    let (a, b) = (visto(&c, ids[0]), visto(&c, ids[1]));
    assert!(perto(a.distancia, 0.0), "{a:?}");
    assert!(perto(b.distancia, a.largura), "{b:?}");
    assert!(
        perto(a.largura + b.largura, 3775.3),
        "soma {}",
        a.largura + b.largura
    );
}

#[test]
fn parede_de_5500_07_da_5500_e_dois_de_2750() {
    let mut c = sala(0.0, ComodoDe::Sala, 5575.07);
    assert!(perto(face_da_sala(&c).largura, 5500.07));
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(-20.0, 5600.0, 0.0, 870.0),
        2,
    )
    .expect("divide");
    let ids = &criados.criados.moveis;
    let (a, b) = (visto(&c, ids[0]), visto(&c, ids[1]));
    // A face mede 5500,07 mm; a largura total é 5500,0, e cada módulo tem 2750.
    assert!(perto(a.distancia, 0.0) && perto(a.largura, 2750.0), "{a:?}");
    assert!(
        perto(b.distancia, 2750.0) && perto(b.largura, 2750.0),
        "{b:?}"
    );
}

#[test]
fn falha_depois_do_pequeno_gravado_recusa_uma_vez_e_deixa_o_projeto() {
    let mut c = cena(0.0);
    // O próximo número de móvel no fim da faixa: o móvel pequeno leva o último, e o módulo de
    // `dividir_movel` não cabe no contador.
    c.projeto
        .transacao("numeração no fim", |tx| {
            tx.alterar_meta(|m| m.proximo_numero_movel = u32::MAX - 1);
            Ok(())
        })
        .expect("numeração");
    let r = ret(200.0, 3200.0, 0.0, 870.0);
    assert!(
        oferta(&c, TipoDeMovel::Base, &r)
            .expect("a oferta")
            .is_some()
    );
    let antes = c.projeto.clone();
    let erro = frase(dividir_traco(&mut c, TipoDeMovel::Base, &r, 2));
    assert!(
        erro.starts_with("Não foi possível criar o móvel: "),
        "{erro}"
    );
    assert_eq!(
        erro.matches("Não foi possível criar o móvel: ").count(),
        1,
        "{erro}"
    );
    assert!(!erro.contains("dividir o móvel"), "{erro}");
    assert!(c.projeto == antes, "a falha deixou o projeto mexido");
}

#[test]
fn modulos_de_comodo_de_outro_ambiente_nascem_no_da_parede() {
    let mut c = cena_com(0.0, ComodoDe::Outro);
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(200.0, 3200.0, 0.0, 870.0),
        2,
    )
    .expect("divide");
    assert!(criados.ambiente_da_parede);
    for id in criados.criados.moveis.iter().copied() {
        let m = c.projeto.obter(id).expect("módulo");
        assert_eq!(m.ambiente, c.amb);
        assert_eq!(m.encostado_em, Some(c.baixo));
    }
    assert!(c.projeto.validar().is_ok());
}

#[test]
fn torre_e_nicho_divididos_ficam_com_a_base_e_a_altura_do_traco() {
    let mut torre = cena(0.0);
    let (criados, _) = dividir_traco(
        &mut torre,
        TipoDeMovel::Torre,
        &ret(200.0, 3200.0, 0.0, 2000.0),
        2,
    )
    .expect("torre");
    for id in criados.criados.moveis.iter().copied() {
        let m = visto(&torre, id);
        assert!(perto(m.base, 0.0) && perto(m.altura, 2000.0), "torre {m:?}");
    }
    let mut nicho = cena(0.0);
    let (criados, _) = dividir_traco(
        &mut nicho,
        TipoDeMovel::Nicho,
        &ret(200.0, 3200.0, 1500.0, 2200.0),
        2,
    )
    .expect("nicho");
    for id in criados.criados.moveis.iter().copied() {
        let m = visto(&nicho, id);
        assert!(
            perto(m.base, 1500.0) && perto(m.altura, 700.0),
            "nicho {m:?}"
        );
    }
}

#[test]
fn nivel_elevado_sobe_os_modulos_na_obra() {
    let mut c = cena(2800.0);
    let (criados, _) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(200.0, 3200.0, 0.0, 870.0),
        2,
    )
    .expect("divide");
    for id in criados.criados.moveis.iter().copied() {
        let m = c.projeto.obter(id).expect("módulo");
        assert_eq!(m.posicao.translacao[2], 0.0);
        assert!(perto(
            c.projeto.posicao_do_movel_na_obra(m).translacao[2],
            2800.0
        ));
    }
}

#[test]
fn refazer_depois_do_desfazer_devolve_os_modulos() {
    let mut c = cena(0.0);
    let antes = c.projeto.clone();
    let (criados, registro) = dividir_traco(
        &mut c,
        TipoDeMovel::Base,
        &ret(200.0, 3200.0, 0.0, 870.0),
        2,
    )
    .expect("cria em dois");
    let ids = criados.criados.moveis.clone();
    let chapas_antes: Vec<_> = ids
        .iter()
        .map(|id| chapas_sem_ids(&c.projeto, *id))
        .collect();
    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(&mut c.projeto).expect("desfazer");
    assert!(
        c.projeto == antes,
        "o desfazer não voltou ao projeto de antes"
    );
    historico.refazer(&mut c.projeto).expect("refazer");
    for (id, chapas) in ids.iter().zip(&chapas_antes) {
        assert_eq!(chapas_sem_ids(&c.projeto, *id), *chapas);
    }
    let balcoes = c
        .projeto
        .moveis()
        .iter()
        .filter(|(_, m)| m.nome == "Balcão")
        .count();
    assert_eq!(balcoes, 2);
}
