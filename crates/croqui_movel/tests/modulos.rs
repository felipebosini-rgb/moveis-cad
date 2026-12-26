//! Dividir o móvel vazio em módulos (`oferta_de_modulos` e `dividir_movel`): a oferta que a tela
//! faz quando a largura passa da chapa, os lugares dos módulos, o desfazer, a lateral a vista, as
//! recusas com a frase de hoje e o módulo que é um balcão comum. Números escritos à mão. Sala de
//! `comum::cena`: na parede de baixo, o canto esquerdo de quem olha é o x = 4000 do mundo e o
//! direito é o x = 0. Balcão `ret(200, 2200, 0, 870)`: distância 200, largura 2000, altura 870,
//! profundidade 560, pés de 100.

mod comum;

use chapas::{IdsAleatorios, recalcular_movel};
use comum::{
    Cena, ComodoDe, Planta, balcao_em_l, cena, face_de, item, mover_linha_x, perto, planta, ret,
    sala,
};
use croqui::elevacao::{Canto, Face, face, face_no_toque};
use croqui_movel::{
    AvisoDoMovel, ModulosCriados, MovelDaFace, MudancaDoMovel, OfertaDeModulos, Retangulo,
    TipoDeMovel, avisos, corrigir_movel, criar_movel, dividir_movel, moveis_da_face,
    oferta_de_modulos, por_peca,
};
use editor::{EdicaoDoMovel, Sessao};
use modelo::{
    BancadaVisual, Chapa, FerragemAplicada, Fitas, Fundo, Id, LadoPorta, LadoReferencia, Material,
    Medida, Movel, Origem, OrigemUsinagem, Papel, PontoPlanta, Projeto, Registro, RegraFuracao,
    TipoFrente, TipoMaterial, Transformacao, Usinagem, Veio,
};

const MSG_WINDOWS: &str = "Mude as medidas deste móvel no Axiordos do Windows.";

/// O balcão da sala de `comum::cena`, de 200 a 2200 mm do canto esquerdo.
fn balcao(c: &mut Cena) -> Id<Movel> {
    criar(c, TipoDeMovel::Base, ret(200.0, 2200.0, 0.0, 870.0))
}

/// Cria o móvel do `tipo` no retângulo, na parede de baixo (toque em x 2000, y −75).
fn criar(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Id<Movel> {
    let f = face_da_sala(c);
    let (criado, _) =
        criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios).expect("o móvel é criado");
    criado.movel
}

/// A face da parede de baixo, tocada em x 2000, y −75.
fn face_da_sala(c: &Cena) -> Face {
    face_de(c, c.baixo, 2000.0, -75.0)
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

fn oferta(
    c: &Cena,
    id: Id<Movel>,
    m: MudancaDoMovel,
    canto: Canto,
) -> Result<Option<OfertaDeModulos>, String> {
    oferta_de_modulos(&c.projeto, &face_da_sala(c), id, &m, canto)
}

fn dividir(
    c: &mut Cena,
    id: Id<Movel>,
    m: MudancaDoMovel,
    canto: Canto,
    modulos: u32,
) -> Result<(ModulosCriados, Registro), String> {
    let f = face_da_sala(c);
    dividir_movel(
        &mut c.projeto,
        &f,
        id,
        &m,
        canto,
        modulos,
        &mut IdsAleatorios,
    )
}

fn corrigir(c: &mut Cena, id: Id<Movel>, m: MudancaDoMovel, canto: Canto) -> Result<(), String> {
    let f = face_da_sala(c);
    corrigir_movel(&mut c.projeto, &f, id, &m, canto, &mut IdsAleatorios).map(|_| ())
}

/// A frase de uma recusa (`Err`); `Ok` faz o teste cair.
fn frase<T>(r: Result<T, String>) -> String {
    match r {
        Err(frase) => frase,
        Ok(_) => panic!("devia ser recusado"),
    }
}

/// A recusa da divisão: a frase, e o projeto igual ao que era antes.
fn recusa(c: &mut Cena, id: Id<Movel>, m: MudancaDoMovel, canto: Canto, modulos: u32) -> String {
    let antes = c.projeto.clone();
    let texto = frase(dividir(c, id, m, canto, modulos));
    assert!(
        c.projeto == antes,
        "a recusa deixou o projeto mexido: {texto}"
    );
    texto
}

/// A recusa vale na oferta e na divisão, com a mesma frase, e não mexe no projeto.
fn recusa_nas_duas(c: &mut Cena, id: Id<Movel>, m: MudancaDoMovel, canto: Canto) -> String {
    let da_oferta = frase(oferta(c, id, m, canto));
    let da_divisao = recusa(c, id, m, canto, 2);
    assert_eq!(
        da_oferta, da_divisao,
        "a oferta e a divisão dizem a mesma frase"
    );
    da_oferta
}

fn largura(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        largura: Some(v),
        ..Default::default()
    }
}

/// O campo de lateral a vista da caixa do módulo.
fn lateral_de(c: &Cena, id: Id<Movel>) -> [bool; 2] {
    c.projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .and_then(|r| r.trechos.first())
        .map(|t| t.caixa.lateral_a_vista)
        .expect("o módulo tem receita")
}

/// Os avisos do móvel não citam encosto nem canto: a divisão não deixa o módulo no lugar errado.
fn sem_aviso_de_encosto(c: &Cena, id: Id<Movel>) {
    let av = avisos(&c.projeto, &face_da_sala(c), id).expect("os avisos");
    assert!(
        !av.iter().any(|a| {
            matches!(
                a,
                AvisoDoMovel::NoLugarDeOutroMovel { .. } | AvisoDoMovel::PassaDoCanto { .. }
            )
        }),
        "avisos do móvel {id:?}: {av:?}"
    );
}

#[test]
fn caso_do_felipe_oferece_dois_a_oito_com_chapa_e_sem_aviso_3() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let o = oferta(&c, id, largura(3000.0), Canto::Esquerdo)
        .expect("a oferta")
        .expect("há oferta");
    assert!(perto(o.total, 3000.0), "total {}", o.total);
    assert_eq!(o.limite, "da chapa (2750 × 1850 mm)");
    assert_eq!((o.minimo, o.maximo), (2, 8));
    assert_eq!(o.sem_aviso, Some(3));
    assert_eq!(o.larguras(2), vec![1500.0, 1500.0]);
    assert_eq!(o.cada_ate, None, "a chapa de 2750 explica o caso do Felipe");
}

#[test]
fn caso_do_felipe_divide_em_dois_com_o_primeiro_de_antes_e_o_segundo_novo() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let numero = c.projeto.obter(id).expect("o balcão").numero;
    let (criados, registro) =
        dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 2).expect("divide em dois");
    assert_eq!(criados.moveis.len(), 2);
    assert_eq!(registro.nome, "Dividir Balcão em 2 módulos");
    assert_eq!(criados.moveis[0], id, "o primeiro é o móvel que já existia");
    let (a, b) = (visto(&c, criados.moveis[0]), visto(&c, criados.moveis[1]));
    assert!(
        perto(a.distancia, 200.0) && perto(a.largura, 1500.0),
        "primeiro: {a:?}"
    );
    assert!(
        perto(b.distancia, 1700.0) && perto(b.largura, 1500.0),
        "segundo: {b:?}"
    );
    assert!(
        perto(a.altura, 870.0) && perto(b.altura, 870.0),
        "altura: {a:?} {b:?}"
    );
    assert!(
        perto(a.base, 0.0) && perto(b.base, 0.0),
        "base: {a:?} {b:?}"
    );
    assert!(
        perto(a.profundidade, b.profundidade),
        "profundidade: {a:?} {b:?}"
    );
    assert!(
        perto(a.profundidade, 560.0) && perto(b.profundidade, 560.0),
        "profundidade de 560 mm: {a:?} {b:?}"
    );
    assert!(
        perto(a.afastamento, b.afastamento),
        "afastamento: {a:?} {b:?}"
    );
    assert_eq!(
        c.projeto.obter(id).expect("o primeiro").numero,
        numero,
        "o número de antes"
    );
    let novo = c.projeto.obter(criados.moveis[1]).expect("o segundo");
    assert!(
        novo.numero != 0 && novo.numero != numero,
        "número novo: {}",
        novo.numero
    );
    assert_eq!(novo.encostado_em, Some(c.baixo));
    sem_aviso_de_encosto(&c, id);
    sem_aviso_de_encosto(&c, criados.moveis[1]);
}

#[test]
fn desfazer_a_divisao_volta_o_projeto_igual_ao_de_antes() {
    // A comparação é a de `tests/corrigir.rs`: `==` no projeto inteiro, depois do desfazer.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let antes = c.projeto.clone();
    let (_, registro) =
        dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 2).expect("divide em dois");
    assert!(c.projeto != antes, "a divisão mudou o projeto");
    c.projeto.aplicar(&registro.inverso()).expect("desfazer");
    assert!(
        c.projeto == antes,
        "desfazer devolve o projeto igual ao de antes"
    );
}

/// Desloca o móvel `id` `delta` mm em X, sem mudar a receita: a posição deixa de ser um número
/// redondo (a parede de baixo corre em X).
fn desloca_em_x(c: &mut Cena, id: Id<Movel>, delta: f64) {
    c.projeto
        .transacao("deslocar", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao.translacao[0] += delta)
                .map(drop)
        })
        .expect("desloca o balcão");
}

#[test]
fn o_que_existe_fica_parado_no_lugar_exato_e_o_segundo_anda_1500_na_parede() {
    // A posição não é redonda: 0,00037 mm a mais em X, e a distância não muda. O início em
    // micrômetro tirava o móvel que existe desse lugar.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    desloca_em_x(&mut c, id, 0.00037);
    let antes = c.projeto.obter(id).expect("o balcão").posicao;
    let (criados, _) =
        dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 2).expect("divide em dois");
    let existente = c.projeto.obter(criados.moveis[0]).expect("o primeiro");
    assert_eq!(
        existente.posicao, antes,
        "o móvel que existe não sai do lugar"
    );
    let novo = c.projeto.obter(criados.moveis[1]).expect("o segundo");
    let (p1, p2) = (antes.translacao, novo.posicao.translacao);
    // O segundo é o primeiro mais 1500 na direção da parede: só X anda, 1500 mm.
    assert!(
        ((p2[0] - p1[0]).abs() - 1500.0).abs() < 1e-9,
        "{p1:?} e {p2:?}: X anda 1500"
    );
    assert!(
        (p2[1] - p1[1]).abs() < 1e-9 && (p2[2] - p1[2]).abs() < 1e-9,
        "{p1:?} e {p2:?}: só X anda"
    );
}

#[test]
fn canto_direito_com_posicao_fracionada_deixa_a_borda_direita_parada() {
    // Parede de 6000, como no caso do canto direito logo abaixo; posição com 0,00037 mm a mais.
    let mut c = sala(0.0, ComodoDe::Sala, 6075.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(2200.0, 4200.0, 0.0, 870.0));
    desloca_em_x(&mut c, id, 0.00037);
    let antes = visto(&c, id);
    let (criados, _) =
        dividir(&mut c, id, largura(3000.0), Canto::Direito, 2).expect("divide em dois");
    assert_eq!(criados.moveis[1], id, "o que existe é o último");
    let depois = visto(&c, id);
    let borda_antes = antes.distancia + antes.largura;
    let borda_depois = depois.distancia + depois.largura;
    assert!(
        (borda_depois - borda_antes).abs() < 1e-9,
        "borda direita: {borda_antes} antes, {borda_depois} depois"
    );
}

#[test]
fn canto_direito_deixa_a_borda_direita_parada_e_o_existente_e_o_ultimo() {
    // Com a parede de 4000 não cabe: a borda direita fica a 1800 do canto direito, e 3000 mm
    // para a esquerda passariam do canto. Parede de 6000 (sala de 6075) para o caso caber.
    let mut c = sala(0.0, ComodoDe::Sala, 6075.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(2200.0, 4200.0, 0.0, 870.0));
    let (criados, _) =
        dividir(&mut c, id, largura(3000.0), Canto::Direito, 2).expect("divide em dois");
    assert_eq!(criados.moveis[1], id, "o que existe é o último");
    let (a, b) = (visto(&c, criados.moveis[0]), visto(&c, id));
    assert!(
        perto(a.distancia, 1200.0) && perto(a.largura, 1500.0),
        "novo: {a:?}"
    );
    assert!(
        perto(b.distancia, 2700.0) && perto(b.largura, 1500.0),
        "existente: {b:?}"
    );
    assert!(
        perto(b.distancia + b.largura, 4200.0),
        "borda direita parada: {b:?}"
    );
}

#[test]
fn altura_e_distancia_junto_com_a_largura_valem_para_os_dois() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let m = MudancaDoMovel {
        distancia: Some(100.0),
        largura: Some(3000.0),
        altura: Some(800.0),
        ..Default::default()
    };
    let (criados, _) = dividir(&mut c, id, m, Canto::Esquerdo, 2).expect("divide em dois");
    let (a, b) = (visto(&c, id), visto(&c, criados.moveis[1]));
    assert!(
        perto(a.distancia, 100.0) && perto(a.largura, 1500.0),
        "primeiro: {a:?}"
    );
    assert!(
        perto(b.distancia, 1600.0) && perto(b.largura, 1500.0),
        "segundo: {b:?}"
    );
    assert!(
        perto(a.altura, 800.0) && perto(b.altura, 800.0),
        "altura: {a:?} {b:?}"
    );
    assert!(
        perto(a.base, 0.0) && perto(b.base, 0.0),
        "base: {a:?} {b:?}"
    );
}

#[test]
fn com_profundidade_500_as_traseiras_continuam_encostadas() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let m = MudancaDoMovel {
        distancia: Some(100.0),
        largura: Some(3000.0),
        altura: Some(800.0),
        profundidade: Some(500.0),
        ..Default::default()
    };
    let (criados, _) = dividir(&mut c, id, m, Canto::Esquerdo, 2).expect("divide em dois");
    for movel in criados.moveis.iter() {
        let v = visto(&c, *movel);
        assert!(perto(v.profundidade, 500.0), "profundidade: {v:?}");
        assert!(perto(v.afastamento, 0.0), "afastamento: {v:?}");
    }
}

#[test]
fn fracao_do_total_vai_no_ultimo_modulo() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let (criados, _) =
        dividir(&mut c, id, largura(3000.5), Canto::Esquerdo, 2).expect("divide em dois");
    let (a, b) = (visto(&c, id), visto(&c, criados.moveis[1]));
    assert!(perto(a.largura, 1500.0), "primeiro: {a:?}");
    assert!(perto(b.largura, 1500.5), "último: {b:?}");
    assert!(perto(b.distancia, 1700.0), "último: {b:?}");
    assert!(
        perto(b.distancia + b.largura, 3200.5),
        "borda final {}",
        b.distancia + b.largura
    );
}

#[test]
fn tres_modulos_de_2751_saem_de_917_cada() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let (criados, _) =
        dividir(&mut c, id, largura(2751.0), Canto::Esquerdo, 3).expect("divide em três");
    assert_eq!(criados.moveis.len(), 3);
    let vs: Vec<MovelDaFace> = criados.moveis.iter().map(|m| visto(&c, *m)).collect();
    for v in &vs {
        assert!(perto(v.largura, 917.0), "{v:?}");
    }
    assert!(
        perto(vs[0].distancia, 200.0)
            && perto(vs[1].distancia, 1117.0)
            && perto(vs[2].distancia, 2034.0),
        "lugares: {vs:?}"
    );
}

#[test]
fn a_distancia_que_passa_do_canto_direito_e_recusada_com_a_frase_de_hoje() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let m = MudancaDoMovel {
        distancia: Some(1500.0),
        largura: Some(3000.0),
        ..Default::default()
    };
    // Cabem 2500 do canto esquerdo; a frase é a da largura do canto, não a da chapa.
    assert_eq!(
        recusa_nas_duas(&mut c, id, m, Canto::Esquerdo),
        "Com 3000 mm o móvel passa 500 mm do canto direito. Cabem até 2500 mm."
    );
}

#[test]
fn altura_junto_com_a_largura_recusa_com_a_frase_da_altura() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        altura: Some(3000.0),
        ..Default::default()
    };
    assert_eq!(
        recusa_nas_duas(&mut c, id, m, Canto::Esquerdo),
        "A altura total de 3000 mm, que deixa a caixa com 2900 mm (fora os 100 mm dos pés), \
         passa do tamanho da chapa (2750 × 1850 mm)."
    );
}

#[test]
fn passar_de_oito_modulos_recusa_com_a_frase_da_chapa_e_risque() {
    // Parede de 25 m, para a largura caber no canto e passar de 8 chapas.
    let centro = LadoReferencia::Centro;
    let parede = |a: (f64, f64), b: (f64, f64)| {
        (
            PontoPlanta::novo(a.0, a.1),
            PontoPlanta::novo(b.0, b.1),
            centro,
            150.0,
        )
    };
    let mut p = planta(&[
        parede((-75.0, -75.0), (25075.0, -75.0)),
        parede((25075.0, -75.0), (25075.0, 3075.0)),
        parede((25075.0, 3075.0), (-75.0, 3075.0)),
        parede((-75.0, 3075.0), (-75.0, -75.0)),
    ]);
    let f = face_da_planta(&p, 2000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(200.0, 1000.0, 0.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão");
    let f = face_da_planta(&p, 2000.0, -75.0);
    let antes = p.projeto.clone();
    let m = largura(23000.0);
    let da_oferta = frase(oferta_de_modulos(
        &p.projeto,
        &f,
        criado.movel,
        &m,
        Canto::Esquerdo,
    ));
    assert_eq!(
        da_oferta,
        "A largura de 23000 mm passa do tamanho da chapa (2750 × 1850 mm). Risque o móvel em partes."
    );
    let da_divisao = frase(dividir_movel(
        &mut p.projeto,
        &f,
        criado.movel,
        &m,
        Canto::Esquerdo,
        8,
        &mut IdsAleatorios,
    ));
    assert_eq!(da_divisao, da_oferta);
    assert!(p.projeto == antes, "a recusa deixou o projeto mexido");
}

/// Planta com uma parede de baixo de 25 m; o balcão fica na face de `paredes[0]`.
fn face_da_planta(p: &Planta, x: f64, y: f64) -> Face {
    let alvo =
        face_no_toque(&p.projeto, p.nivel, p.paredes[0], PontoPlanta::novo(x, y)).expect("toque");
    face(&p.projeto, p.nivel, &alvo).expect("face")
}

#[test]
fn modulos_fora_da_faixa_sao_recusados_na_divisao() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    assert_eq!(
        recusa(&mut c, id, largura(3000.0), Canto::Esquerdo, 1),
        "Escolha de 2 a 8 módulos."
    );
    assert_eq!(
        recusa(&mut c, id, largura(3000.0), Canto::Esquerdo, 9),
        "Escolha de 2 a 8 módulos."
    );
}

#[test]
fn com_uma_prateleira_a_oferta_e_ao_lado_e_a_correcao_recusa_com_a_frase_de_hoje() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let f = face_da_sala(&c);
    por_peca(
        &mut c.projeto,
        &f,
        &[[500.0, 500.0], [1500.0, 505.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira é posta");
    oferta_ao_lado_sem_dividir(&c, id, "móvel com prateleira");
    assert_eq!(
        frase(corrigir(&mut c, id, largura(3000.0), Canto::Esquerdo)),
        "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
    );
}

#[test]
fn com_bancada_a_oferta_e_ao_lado() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let material = c
        .projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.trechos[0].caixa.material_caixa)
        .expect("receita");
    c.projeto
        .transacao("bancada", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                m.bancada = Some(BancadaVisual {
                    material,
                    espessura_mm: 30.0,
                    avanco_frontal_mm: 0.0,
                });
            })?;
            Ok(())
        })
        .expect("a bancada");
    oferta_ao_lado_sem_dividir(&c, id, "móvel com bancada");
    assert_eq!(
        frase(corrigir(&mut c, id, largura(3000.0), Canto::Esquerdo)),
        "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
    );
}

#[test]
fn balcao_em_l_nao_tem_oferta_e_a_correcao_recusa_com_a_frase_do_windows() {
    let mut c = cena(0.0);
    let id = balcao_em_l(&mut c);
    assert!(
        oferta(&c, id, largura(3000.0), Canto::Esquerdo)
            .expect("sem erro")
            .is_none()
    );
    assert_eq!(
        frase(corrigir(&mut c, id, largura(3000.0), Canto::Esquerdo)),
        MSG_WINDOWS
    );
}

#[test]
fn chapa_manual_no_movel_a_oferta_e_ao_lado() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let (material, numero) = {
        let mv = c.projeto.obter(id).expect("o balcão");
        let material = mv
            .receita
            .as_ref()
            .map(|r| r.trechos[0].caixa.material_caixa)
            .expect("receita");
        (material, mv.proximo_numero_peca)
    };
    let mm = |v: f64| Medida::de_mm(v).expect("mm");
    c.projeto
        .transacao("chapa manual", |tx| {
            tx.inserir(Chapa {
                numero,
                movel: id,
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
                    translacao: [0.0, 0.0, 900.0],
                    ..Transformacao::identidade()
                },
                etiquetas: vec![],
            });
            tx.alterar(id, |m: &mut Movel| m.proximo_numero_peca = numero + 1)?;
            Ok(())
        })
        .expect("a chapa manual");
    oferta_ao_lado_sem_dividir(&c, id, "móvel com chapa manual");
    assert_eq!(
        frase(corrigir(&mut c, id, largura(3000.0), Canto::Esquerdo)),
        "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
    );
}

#[test]
fn largura_que_cabe_na_chapa_nao_tem_oferta_e_a_correcao_aceita() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    assert!(
        oferta(&c, id, largura(2750.0), Canto::Esquerdo)
            .expect("sem erro")
            .is_none()
    );
    corrigir(&mut c, id, largura(2750.0), Canto::Esquerdo).expect("a correção aceita 2750");
}

#[test]
fn lateral_a_vista_fica_na_ponta_e_a_junta_nao() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    c.projeto
        .transacao("lateral", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.lateral_a_vista = [true, true];
                }
            })?;
            Ok(())
        })
        .expect("a lateral");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
    let (criados, _) =
        dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 3).expect("divide em três");
    assert_eq!(lateral_de(&c, criados.moveis[0]), [true, false]);
    assert_eq!(lateral_de(&c, criados.moveis[1]), [false, false]);
    assert_eq!(lateral_de(&c, criados.moveis[2]), [false, true]);
}

#[test]
fn cada_modulo_e_um_balcao_comum_no_mesmo_lugar() {
    // O primeiro (de 200 a 1700) e o segundo (de 1700 a 3200), com as chapas e as ferragens, são
    // iguais aos de um balcão criado sozinho no mesmo lugar e com a mesma largura.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let (criados, _) =
        dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 2).expect("divide em dois");
    // Na mesma sala: os materiais são os mesmos, então as chapas se comparam com o id à vista.
    for (movel, (x0, x1)) in criados
        .moveis
        .iter()
        .zip([(200.0, 1700.0), (1700.0, 3200.0)])
    {
        let sozinho = criar(&mut c, TipoDeMovel::Base, ret(x0, x1, 0.0, 870.0));
        assert!(
            !chapas_do(&c.projeto, *movel).is_empty(),
            "o módulo tem chapas"
        );
        assert_eq!(
            chapas_do(&c.projeto, *movel),
            chapas_do(&c.projeto, sozinho),
            "chapas de {x0} a {x1}"
        );
        assert_eq!(
            ferragens_do(&c.projeto, *movel),
            ferragens_do(&c.projeto, sozinho),
            "ferragens de {x0} a {x1}"
        );
    }
}

#[test]
fn chapa_do_fundo_menor_limita_e_a_frase_diz_qual() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let fundo = c
        .projeto
        .transacao("fundo de 2440 × 1220", |tx| {
            Ok(tx.inserir(Material {
                nome: "Fundo 2440".into(),
                codigo: "FUNDO-2440".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(60),
                    comprimento: Medida::de_decimos(24400),
                    largura: Medida::de_decimos(12200),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: None,
                textura: None,
                aparencia: None,
            }))
        })
        .expect("o fundo")
        .0;
    c.projeto
        .transacao("fundo menor", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.material_fundo = fundo;
                }
            })?;
            Ok(())
        })
        .expect("troca o fundo");
    let o = oferta(&c, id, largura(2500.0), Canto::Esquerdo)
        .expect("a oferta")
        .expect("há oferta");
    assert_eq!(o.limite, "da chapa do fundo (2440 × 1220 mm)");
    assert_eq!(o.minimo, 2);
    // Com 2500 divididos em dois, cada um de 1250, nos dois lugares.
    let (criados, _) =
        dividir(&mut c, id, largura(2500.0), Canto::Esquerdo, 2).expect("divide em dois");
    let (a, b) = (visto(&c, id), visto(&c, criados.moveis[1]));
    assert!(
        perto(a.distancia, 200.0) && perto(a.largura, 1250.0),
        "primeiro: {a:?}"
    );
    assert!(
        perto(b.distancia, 1450.0) && perto(b.largura, 1250.0),
        "segundo: {b:?}"
    );
}

#[test]
fn fundo_de_2440_com_5000_diz_que_cada_modulo_vai_ate_2440() {
    // Sala larga, balcão de 2000 de largura e fundo de 2440: 5000 pede 3 módulos, porque 2 de 2500
    // não cabem no fundo. A chapa citada é a da caixa (5000 passa de 2750), e 2 de 2500 cabem nela:
    // por isso o maior módulo que a conta explica é o que o fundo deixa, 2440.
    let mut c = sala(0.0, ComodoDe::Sala, 6075.0);
    let id = balcao(&mut c);
    let fundo = inserir_fundo_2440(&mut c);
    c.projeto
        .transacao("fundo de 2440 menor", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.material_fundo = fundo;
                }
            })?;
            Ok(())
        })
        .expect("troca o fundo");
    let o = oferta(&c, id, largura(5000.0), Canto::Esquerdo)
        .expect("a oferta")
        .expect("há oferta");
    assert_eq!(o.limite, "da chapa (2750 × 1850 mm)");
    assert_eq!(o.minimo, 3);
    assert_eq!(o.cada_ate, Some(2440.0));
}

#[test]
fn aereo_e_torre_saem_com_a_mesma_base_e_o_mesmo_nome() {
    let mut c = cena(0.0);
    let aereo = criar(
        &mut c,
        TipoDeMovel::Aereo,
        ret(200.0, 1000.0, 1400.0, 2100.0),
    );
    let (criados, _) =
        dividir(&mut c, aereo, largura(3000.0), Canto::Esquerdo, 2).expect("divide o aéreo");
    let (a, b) = (visto(&c, criados.moveis[0]), visto(&c, criados.moveis[1]));
    assert!(
        perto(a.base, 1400.0) && perto(b.base, 1400.0),
        "base: {a:?} {b:?}"
    );
    assert_eq!(a.nome, b.nome);
    assert_eq!(a.nome, "Aéreo");

    let mut t = cena(0.0);
    let torre = criar(&mut t, TipoDeMovel::Torre, ret(200.0, 1000.0, 0.0, 2100.0));
    let (criados, _) =
        dividir(&mut t, torre, largura(3000.0), Canto::Esquerdo, 2).expect("divide a torre");
    let (a, b) = (visto(&t, criados.moveis[0]), visto(&t, criados.moveis[1]));
    assert!(
        perto(a.base, 0.0) && perto(b.base, 0.0),
        "base: {a:?} {b:?}"
    );
    assert_eq!(a.nome, b.nome);
    assert_eq!(a.nome, "Torre");
}

/// As chapas do móvel, uma linha por chapa, ordenadas, sem os ids (como `tests/igual_ao_windows.rs`).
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

/// As ferragens do móvel por origem, item e posição, ordenadas.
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

/// Põe a fita `fita` na caixa do móvel `id`, com a lateral `lateral`, e recalcula as chapas, como a
/// tela faz.
fn com_fita_e_lateral(c: &mut Cena, id: Id<Movel>, fita: Id<Material>, lateral: [bool; 2]) {
    c.projeto
        .transacao("fita e lateral", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.lateral_a_vista = lateral;
                    r.trechos[0].caixa.material_fita_caixa = Some(fita);
                }
            })?;
            Ok(())
        })
        .expect("a fita e a lateral");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
}

/// Uma fita de borda de 22 mm de largura e 0,45 mm de espessura (o molde de `criar.rs`).
fn fita_de_borda() -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: "FITA-TESTE".into(),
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

/// Põe a fita de borda no projeto da `c` e devolve o id dela.
fn inserir_fita(c: &mut Cena) -> Id<Material> {
    let (fita, _) = c
        .projeto
        .transacao("fita de borda", |tx| Ok(tx.inserir(fita_de_borda())))
        .expect("a fita");
    fita
}

/// O material da caixa do móvel `id`.
fn material_da_caixa(c: &Cena, id: Id<Movel>) -> Id<Material> {
    c.projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.trechos[0].caixa.material_caixa)
        .expect("receita")
}

/// O móvel já passa `quanto` mm do canto `canto` (o aviso de hoje, antes de qualquer correção).
fn ja_passa_do_canto(c: &Cena, id: Id<Movel>, canto: Canto, quanto: f64) {
    let av = avisos(&c.projeto, &face_da_sala(c), id).expect("os avisos");
    assert!(
        av.iter().any(|a| matches!(
            a,
            AvisoDoMovel::PassaDoCanto { canto: k, quanto: q } if *k == canto && perto(*q, quanto)
        )),
        "o móvel devia passar {quanto} mm do canto {canto:?}: {av:?}"
    );
}

/// Móvel com peças: a oferta é "ao lado" (`ao_lado`, do móvel que fica), e nada foi criado.
fn oferta_ao_lado_sem_dividir(c: &Cena, id: Id<Movel>, quem: &str) {
    let o = oferta(c, id, largura(3000.0), Canto::Esquerdo)
        .expect("sem erro")
        .expect(quem);
    assert!(o.ao_lado.is_some(), "{quem}: a oferta é ao lado");
    assert!(
        perto(visto(c, id).largura, 2000.0),
        "{quem}: o móvel fica com 2000"
    );
}

/// Móvel com peças: a oferta é "ao lado", e a correção segue recusando com a frase da chapa.
fn oferta_ao_lado_e_correcao_pela_chapa(c: &mut Cena, id: Id<Movel>, quem: &str) {
    oferta_ao_lado_sem_dividir(c, id, quem);
    assert_eq!(
        frase(corrigir(c, id, largura(3000.0), Canto::Esquerdo)),
        "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm).",
        "{quem}"
    );
}

/// Móvel que já passa do canto: sem oferta, a divisão recusa e a correção diz a frase da chapa.
fn sem_oferta_e_correcao_pela_chapa(c: &mut Cena, id: Id<Movel>, canto: Canto) {
    assert!(
        oferta(c, id, largura(3000.0), canto)
            .expect("sem erro")
            .is_none(),
        "já passava do canto: sem oferta"
    );
    assert_eq!(
        recusa(c, id, largura(3000.0), canto, 2),
        "Esse móvel não se divide em módulos. Toque nele de novo."
    );
    let antes = c.projeto.clone();
    assert_eq!(
        frase(corrigir(c, id, largura(3000.0), canto)),
        "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
    );
    assert!(
        c.projeto == antes,
        "a correção recusada não mexe no projeto"
    );
}

#[test]
fn balcao_que_ja_passa_do_canto_esquerdo_nao_tem_oferta() {
    // Balcão de 200 a 2200; a parede do leste anda 1800 para dentro (4075 → 2275): a face fica com
    // 2200 e o balcão começa a −1600. Só a largura vai a 3000: o móvel já passava, não passa mais.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    mover_linha_x(&mut c.projeto, 4075.0, 2275.0);
    ja_passa_do_canto(&c, id, Canto::Esquerdo, 1600.0);
    sem_oferta_e_correcao_pela_chapa(&mut c, id, Canto::Esquerdo);
}

#[test]
fn balcao_que_ja_passa_do_canto_direito_nao_tem_oferta() {
    // Espelhado: balcão de 1800 a 3800 (200 do canto direito); a parede do oeste anda 1800 para
    // dentro (−75 → 1725). A face fica com 2200 e o balcão passa 1600 do canto direito.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(1800.0, 3800.0, 0.0, 870.0));
    mover_linha_x(&mut c.projeto, -75.0, 1725.0);
    ja_passa_do_canto(&c, id, Canto::Direito, 1600.0);
    sem_oferta_e_correcao_pela_chapa(&mut c, id, Canto::Direito);
}

#[test]
fn cada_modulo_encosta_na_parede_em_que_cai() {
    // Baixo feito de duas paredes em linha: A de (−75,−75) a (2000,−75) e B de (2000,−75) a
    // (4075,−75). Vista da sala, B cobre x 0..2000 da face e A cobre 2000..4000 (como em
    // `tests/lugar.rs`). Os módulos de 200 a 1700 e de 1700 a 3200: o primeiro cai em B, o segundo
    // em A. O móvel inteiro (200 a 3200) cairia em B: é isso que não pode valer para o segundo.
    let c = LadoReferencia::Centro;
    let parede = |a: (f64, f64), b: (f64, f64)| {
        (
            PontoPlanta::novo(a.0, a.1),
            PontoPlanta::novo(b.0, b.1),
            c,
            150.0,
        )
    };
    let mut p = planta(&[
        parede((-75.0, -75.0), (2000.0, -75.0)),
        parede((2000.0, -75.0), (4075.0, -75.0)),
        parede((4075.0, -75.0), (4075.0, 3075.0)),
        parede((4075.0, 3075.0), (-75.0, 3075.0)),
        parede((-75.0, 3075.0), (-75.0, -75.0)),
    ]);
    let f = face_da_planta(&p, 1000.0, -75.0);
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(200.0, 1200.0, 0.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão");
    let f = face_da_planta(&p, 1000.0, -75.0);
    let (criados, _) = dividir_movel(
        &mut p.projeto,
        &f,
        criado.movel,
        &largura(3000.0),
        Canto::Esquerdo,
        2,
        &mut IdsAleatorios,
    )
    .expect("divide em dois");
    let (primeiro, segundo) = (criados.moveis[0], criados.moveis[1]);
    assert_eq!(
        p.projeto.obter(primeiro).expect("o primeiro").encostado_em,
        Some(p.paredes[1]),
        "o primeiro cai na parede B"
    );
    assert_eq!(
        p.projeto.obter(segundo).expect("o segundo").encostado_em,
        Some(p.paredes[0]),
        "o segundo cai na parede A"
    );
}

#[test]
fn a_mesma_largura_com_chapa_menor_nao_tem_oferta_e_a_correcao_diz_a_chapa() {
    // Balcão de 2000 numa chapa de 1900 de comprimento: 2000 é a medida que o móvel já tem e a
    // chapa não a cabe. A resposta não é "Essa medida já é essa.": é a frase da chapa.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let material = material_da_caixa(&c, id);
    c.projeto
        .transacao("chapa de 1900", |tx| {
            tx.alterar(material, |m: &mut Material| {
                if let TipoMaterial::Chapa { comprimento, .. } = &mut m.tipo {
                    *comprimento = Medida::de_decimos(19000);
                }
            })?;
            Ok(())
        })
        .expect("a chapa de 1900");
    assert!(
        oferta(&c, id, largura(2000.0), Canto::Esquerdo)
            .expect("sem erro")
            .is_none(),
        "a largura que já é essa não tem oferta"
    );
    assert_eq!(
        frase(corrigir(&mut c, id, largura(2000.0), Canto::Esquerdo)),
        "A largura de 2000 mm passa do tamanho da chapa (1900 × 1850 mm)."
    );
}

#[test]
fn ferragem_de_outro_movel_presa_a_chapa_deste_a_oferta_e_ao_lado() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let outro = criar(&mut c, TipoDeMovel::Base, ret(2300.0, 3300.0, 0.0, 870.0));
    let chapa_deste = c
        .projeto
        .chapas_do_movel(id)
        .next()
        .expect("o balcão tem chapas")
        .0;
    c.projeto
        .transacao("ferragem à mão no outro, presa a uma chapa deste", |tx| {
            let minifix = tx.inserir(item("MINIFIX", RegraFuracao::minifix()));
            tx.inserir(FerragemAplicada {
                movel: outro,
                item: minifix,
                origem: Origem::Manual,
                chapas: vec![chapa_deste],
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("a ferragem à mão");
    oferta_ao_lado_e_correcao_pela_chapa(&mut c, id, "ferragem de outro móvel");
}

#[test]
fn com_lateral_nas_duas_pontas_cada_modulo_e_o_balcao_sozinho_com_a_sua_lateral() {
    // Com [true, true] antes, o primeiro fica [true, false] e o segundo [false, true]. As chapas
    // (fitas da ponta e da junção incluídas) são as de um balcão sozinho com cada lateral.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let fita = inserir_fita(&mut c);
    com_fita_e_lateral(&mut c, id, fita, [true, true]);
    let (criados, _) =
        dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 2).expect("divide em dois");
    let casos = [
        (id, (200.0, 1700.0), [true, false]),
        (criados.moveis[1], (1700.0, 3200.0), [false, true]),
    ];
    // Na mesma sala, como no teste de cada módulo: o balcão sozinho com a lateral do módulo.
    for (movel, (x0, x1), lateral) in casos {
        let sozinho = criar(&mut c, TipoDeMovel::Base, ret(x0, x1, 0.0, 870.0));
        com_fita_e_lateral(&mut c, sozinho, fita, lateral);
        assert_eq!(lateral_de(&c, movel), lateral, "lateral do módulo de {x0}");
        assert_eq!(
            chapas_do(&c.projeto, movel),
            chapas_do(&c.projeto, sozinho),
            "lateral {lateral:?} de {x0} a {x1}"
        );
    }
    // A fita da ponta está lá: o primeiro módulo, com a lateral da ponta, tem outras chapas que o
    // mesmo lugar com [false, false].
    let sem_ponta = criar(&mut c, TipoDeMovel::Base, ret(200.0, 1700.0, 0.0, 870.0));
    com_fita_e_lateral(&mut c, sem_ponta, fita, [false, false]);
    assert_ne!(
        chapas_do(&c.projeto, id),
        chapas_do(&c.projeto, sem_ponta),
        "a fita da ponta muda as chapas do primeiro módulo"
    );
    // A lateral muda alguma chapa: sem isso, a comparação acima não provaria nada.
    let mut s = cena(0.0);
    let fita_s = inserir_fita(&mut s);
    let x = criar(&mut s, TipoDeMovel::Base, ret(200.0, 1700.0, 0.0, 870.0));
    com_fita_e_lateral(&mut s, x, fita_s, [false, false]);
    let sem_lateral = chapas_do(&s.projeto, x);
    com_fita_e_lateral(&mut s, x, fita_s, [true, false]);
    assert_ne!(
        sem_lateral,
        chapas_do(&s.projeto, x),
        "a lateral a vista muda as chapas"
    );
}

#[test]
fn falha_do_motor_na_divisao_deixa_o_projeto_como_estava() {
    // Caixa com espessura 0: a conferência de medidas passa e o motor é que falha (como em corrigir.rs).
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let mut fino = c
        .projeto
        .obter(material_da_caixa(&c, id))
        .expect("o material da caixa")
        .clone();
    fino.nome = "MDF zero".into();
    fino.codigo = "MDF-ZERO".into();
    if let TipoMaterial::Chapa { espessura, .. } = &mut fino.tipo {
        *espessura = Medida::ZERO;
    }
    let (fina, _) = c
        .projeto
        .transacao("chapa fina", |tx| Ok(tx.inserir(fino)))
        .expect("chapa fina");
    c.projeto
        .transacao("trocar a caixa", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    for t in r.trechos.iter_mut() {
                        t.caixa.material_caixa = fina;
                    }
                }
            })?;
            Ok(())
        })
        .expect("troca a caixa");
    assert!(
        oferta(&c, id, largura(3000.0), Canto::Esquerdo)
            .expect("sem erro")
            .is_some(),
        "a oferta existe: quem falha é o motor, não a oferta"
    );
    let antes = c.projeto.clone();
    let texto = frase(dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 2));
    assert!(
        texto.starts_with("Não foi possível dividir o móvel: "),
        "{texto}"
    );
    assert!(c.projeto == antes, "a falha deixou o projeto mexido");
}

/// Põe uma porta de `lado` cobrindo o vão raiz do móvel `id`, pelo editor (como `tests/pecas.rs`),
/// e recalcula as chapas, como a tela faz.
fn porta_no_vao_raiz(c: &mut Cena, id: Id<Movel>, lado: LadoPorta) {
    let raiz = c
        .projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.trechos[0].interior.no)
        .expect("o móvel tem receita");
    let mut s = Sessao::com_projeto(c.projeto.clone());
    s.editar_movel(
        id,
        EdicaoDoMovel::AdicionarFrente {
            cobre: vec![raiz],
            tipo: TipoFrente::Porta { lado },
            dobradica: None,
            puxador: None,
        },
    )
    .expect("o editor põe a porta");
    c.projeto = s.projeto().clone();
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
}

#[test]
fn com_par_de_portas_a_oferta_e_ao_lado() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    porta_no_vao_raiz(&mut c, id, LadoPorta::Esquerda);
    porta_no_vao_raiz(&mut c, id, LadoPorta::Direita);
    let frentes = c
        .projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.trechos[0].frentes.len());
    assert_eq!(frentes, Some(2), "o par de portas está no móvel");
    oferta_ao_lado_e_correcao_pela_chapa(&mut c, id, "com par de portas");
}

#[test]
fn falha_so_no_segundo_modulo_desfaz_as_chapas_do_primeiro() {
    // Parede de 6000 livres; o balcão de 2200 a 4200 fica com a borda direita no canto direito. No
    // Canto::Direito o módulo novo é recalculado antes do que existe.
    let mut c = sala(0.0, ComodoDe::Sala, 6075.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(2200.0, 4200.0, 0.0, 870.0));
    let chapa = c
        .projeto
        .chapas_do_movel(id)
        .next()
        .expect("o balcão tem chapas")
        .0;
    c.projeto
        .transacao("uma chapa sai e a numeração acaba", |tx| {
            tx.remover_chapa_em_cascata(chapa)?;
            tx.alterar(id, |m: &mut Movel| m.proximo_numero_peca = u32::MAX)?;
            Ok(())
        })
        .expect("a transação");
    // A prova de que a falha é no segundo: numa cópia, o móvel que existe não recalcula, e a
    // oferta existe.
    let mut copia = c.projeto.clone();
    assert!(
        recalcular_movel(&mut copia, id, &mut IdsAleatorios).is_err(),
        "o móvel que existe devia falhar ao recalcular"
    );
    assert!(
        oferta(&c, id, largura(3000.0), Canto::Direito)
            .expect("sem erro")
            .is_some(),
        "há oferta de dividir"
    );
    let antes = c.projeto.clone();
    let texto = frase(dividir(&mut c, id, largura(3000.0), Canto::Direito, 2));
    assert!(
        texto.starts_with("Não foi possível dividir o móvel: "),
        "{texto}"
    );
    assert!(c.projeto == antes, "a falha deixou o projeto como estava");
}

#[test]
fn profundidade_acima_da_chapa_recusa_com_a_frase_da_profundidade() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        profundidade: Some(3000.0),
        ..Default::default()
    };
    assert_eq!(
        recusa_nas_duas(&mut c, id, m, Canto::Esquerdo),
        "A profundidade de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
    );
}

/// Põe no projeto a chapa de fundo de 2440 × 1220 mm e devolve o id dela.
fn inserir_fundo_2440(c: &mut Cena) -> Id<Material> {
    c.projeto
        .transacao("fundo de 2440 × 1220", |tx| {
            Ok(tx.inserir(Material {
                nome: "Fundo 2440".into(),
                codigo: "FUNDO-2440".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(60),
                    comprimento: Medida::de_decimos(24400),
                    largura: Medida::de_decimos(12200),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: None,
                textura: None,
                aparencia: None,
            }))
        })
        .expect("o fundo")
        .0
}

#[test]
fn sem_fundo_a_chapa_do_fundo_nao_limita() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let fundo = inserir_fundo_2440(&mut c);
    c.projeto
        .transacao("fundo de 2440 sem fundo", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.material_fundo = fundo;
                    r.padrao.fundo = Fundo::SemFundo;
                }
            })?;
            Ok(())
        })
        .expect("sem fundo");
    assert!(
        oferta(&c, id, largura(2500.0), Canto::Esquerdo)
            .expect("sem erro")
            .is_none(),
        "sem fundo, a chapa do fundo não limita: 2500 cabe na chapa da caixa"
    );
    corrigir(&mut c, id, largura(2500.0), Canto::Esquerdo).expect("a correção aceita 2500");
    let larguras = c
        .projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.trechos[0].caixa.largura.mm())
        .expect("o móvel tem receita");
    assert!(perto(larguras, 2500.0), "largura da caixa: {larguras}");
}

#[test]
fn sem_aviso_igual_ao_minimo_nao_aparece() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(200.0, 1000.0, 0.0, 870.0));
    let material = material_da_caixa(&c, id);
    c.projeto
        .transacao("chapa de 1000 × 900", |tx| {
            tx.alterar(material, |m: &mut Material| {
                if let TipoMaterial::Chapa {
                    comprimento,
                    largura,
                    ..
                } = &mut m.tipo
                {
                    *comprimento = Medida::de_decimos(10000);
                    *largura = Medida::de_decimos(9000);
                }
            })?;
            Ok(())
        })
        .expect("a chapa de 1000 × 900");
    let o = oferta(&c, id, largura(1800.0), Canto::Esquerdo)
        .expect("a oferta")
        .expect("há oferta");
    assert_eq!(o.minimo, 2);
    assert_eq!(o.sem_aviso, None, "o mínimo (2) não é aviso");
}
