//! Corrigir o móvel pela cota (`corrigir_movel`): cada campo sozinho, o canto, as recusas (cada uma
//! com a frase inteira e o projeto igual ao de antes), o desfazer e as chapas que acompanham.
//! Números escritos à mão. Sala de `comum::cena`: na parede de baixo, o canto esquerdo de quem olha
//! é o x = 4000 do mundo e o direito é o x = 0. Balcão `ret(500, 1300, 40, 870)`: distância 500,
//! largura 800, altura 870, profundidade 560, do x = 2700 ao x = 3500 do mundo.

mod comum;

use chapas::{IdsAleatorios, Pendencia, recalcular_movel};
use comum::{
    Cena, Planta, Sentido, balcao_em_l, caixa_no_mundo, cantos_no_mundo, catalogo, cena, chapa,
    face_de, movel_livre, mover_linha_x, mover_linha_y, pedido_de_partida, perto, planta, pt, ret,
    sala_girada,
};
use croqui::elevacao::{Canto, Face, face, face_no_toque};
use croqui_movel::{
    MovelDaFace, MudancaDoMovel, Retangulo, TipoDeMovel, corrigir_movel, criar_movel,
    moveis_da_face,
};
use editor::{PontoDePartida, Sessao};
use modelo::Registro;
use modelo::{Base, LadoDoArremate, LadoDoTamponamento, Medida};
use modelo::{Id, LadoReferencia, Movel, Papel, Parede, PontoPlanta, Projeto, Receita};

const MSG_WINDOWS: &str = "Mude as medidas deste móvel no Axiordos do Windows.";

/// Cria o móvel do `tipo` no retângulo, na face da parede de baixo (toque em x 2000, y −75).
fn criar(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) =
        criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios).expect("o móvel é criado");
    criado.movel
}

/// O móvel `id` como a face da parede de baixo o vê, com a face tocada em `y`.
fn visto_em(c: &Cena, y: f64, id: Id<Movel>) -> MovelDaFace {
    let f = face_de(c, c.baixo, 2000.0, y);
    moveis_da_face(&c.projeto, &f)
        .expect("a face")
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face")
}

fn visto(c: &Cena, id: Id<Movel>) -> MovelDaFace {
    visto_em(c, -75.0, id)
}

/// Corrige pela face da parede de baixo tocada em `y`.
fn corrigir_em(
    c: &mut Cena,
    y: f64,
    id: Id<Movel>,
    m: MudancaDoMovel,
    canto: Canto,
) -> Result<(Vec<Pendencia>, Registro), String> {
    let f = face_de(c, c.baixo, 2000.0, y);
    corrigir_movel(&mut c.projeto, &f, id, &m, canto, &mut IdsAleatorios)
}

fn corrigir(
    c: &mut Cena,
    id: Id<Movel>,
    m: MudancaDoMovel,
    canto: Canto,
) -> Result<(Vec<Pendencia>, Registro), String> {
    corrigir_em(c, -75.0, id, m, canto)
}

/// A recusa: a frase, e o projeto igual ao que era antes.
fn recusa(c: &mut Cena, id: Id<Movel>, m: MudancaDoMovel, canto: Canto) -> String {
    let antes = c.projeto.clone();
    let frase = match corrigir(c, id, m, canto) {
        Err(frase) => frase,
        Ok(_) => panic!("a correção devia ser recusada"),
    };
    assert!(
        c.projeto == antes,
        "a recusa deixou o projeto mexido: {frase}"
    );
    frase
}

fn distancia(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        distancia: Some(v),
        ..Default::default()
    }
}

fn largura(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        largura: Some(v),
        ..Default::default()
    }
}

fn altura(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        altura: Some(v),
        ..Default::default()
    }
}

fn base(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        base: Some(v),
        ..Default::default()
    }
}

fn profundidade(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        profundidade: Some(v),
        ..Default::default()
    }
}

/// O editor insere o ponto de partida no projeto da cena (os materiais e as ferragens vêm com ele);
/// devolve a receita dele, para o móvel criado pelo retângulo receber a mesma.
fn projeto_com_editor(c: &mut Cena, partida: PontoDePartida) -> Receita {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    let id = s
        .inserir_movel_de_partida(&pedido_de_partida(partida), &catalogo())
        .expect("o editor insere o ponto de partida");
    let receita = s
        .projeto()
        .obter(id)
        .and_then(|m| m.receita.clone())
        .expect("o móvel do editor tem receita");
    c.projeto = s.projeto().clone();
    receita
}

/// Troca a receita do móvel e recalcula as chapas (a receita é de um ponto de partida do editor).
fn trocar_receita_e_recalcular(c: &mut Cena, id: Id<Movel>, receita: Receita) {
    c.projeto
        .transacao("trocar a receita", |tx| {
            tx.alterar(id, |m: &mut Movel| m.receita = Some(receita))?;
            Ok(())
        })
        .expect("troca de receita");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
}

/// Um móvel de gaveteiro na face: a receita do gaveteiro do editor, com as chapas recalculadas.
fn movel_com_gavetas(c: &mut Cena) -> Id<Movel> {
    let receita = projeto_com_editor(c, PontoDePartida::Gaveteiro);
    let id = criar(c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    trocar_receita_e_recalcular(c, id, receita);
    id
}

/// A soma das larguras das chapas de porta do móvel.
fn largura_das_portas(p: &Projeto, id: Id<Movel>) -> f64 {
    p.chapas_do_movel(id)
        .filter(|(_, ch)| ch.papel == Papel::Porta)
        .map(|(_, ch)| ch.largura.mm())
        .sum()
}

#[test]
fn distancia_sozinha_muda_so_a_distancia() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, distancia(700.0), Canto::Esquerdo).expect("a distância");
    let m = visto(&c, id);
    assert!(perto(m.distancia, 700.0), "distância {}", m.distancia);
    assert!(perto(m.largura, 800.0), "largura {}", m.largura);
}

#[test]
fn largura_do_canto_esquerdo_para_a_direita_a_borda_esquerda_fica() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, largura(1000.0), Canto::Esquerdo).expect("a largura");
    let m = visto(&c, id);
    assert!(perto(m.distancia, 500.0), "distância {}", m.distancia);
    assert!(perto(m.largura, 1000.0), "largura {}", m.largura);
}

#[test]
fn largura_do_canto_direito_fica_a_borda_direita() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, largura(1000.0), Canto::Direito).expect("a largura");
    let m = visto(&c, id);
    // Do canto direito, a borda direita fica a 700 mm (4000 − 1300 = 2700 do canto esquerdo).
    assert!(perto(m.distancia, 300.0), "distância {}", m.distancia);
    assert!(perto(m.largura, 1000.0), "largura {}", m.largura);
}

#[test]
fn altura_do_balcao_e_a_caixa_menos_os_pes() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, altura(900.0), Canto::Esquerdo).expect("a altura");
    let m = visto(&c, id);
    assert!(perto(m.altura, 900.0), "altura {}", m.altura);
    assert!(perto(m.base, 0.0), "base {}", m.base);
    // O balcão tem pés de 100 mm: a caixa fica com 800 mm.
    let caixa = c
        .projeto
        .obter(id)
        .and_then(|mv| mv.receita.as_ref())
        .expect("receita")
        .trechos[0]
        .caixa
        .altura
        .mm();
    assert!(perto(caixa, 800.0), "caixa {caixa}");
}

#[test]
fn profundidade_deixa_a_traseira_parada_e_a_frente_anda() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, profundidade(600.0), Canto::Esquerdo).expect("a profundidade");
    let m = visto(&c, id);
    assert!(perto(m.afastamento, 0.0), "afastamento {}", m.afastamento);
    assert!(
        perto(m.profundidade, 600.0),
        "profundidade {}",
        m.profundidade
    );
    let b = caixa_no_mundo(&c.projeto, id);
    // A parede de baixo é a y = 0 por dentro: a frente vai a 600 mm para dentro da sala.
    assert!(perto(b[2], 0.0), "traseira no mundo y {}", b[2]);
    assert!(perto(b[3], 600.0), "frente no mundo y {}", b[3]);
}

#[test]
fn base_do_aereo_sobe_e_a_altura_fica() {
    let mut c = cena(0.0);
    let id = criar(
        &mut c,
        TipoDeMovel::Aereo,
        ret(1500.0, 2300.0, 1400.0, 2100.0),
    );
    corrigir(&mut c, id, base(1500.0), Canto::Esquerdo).expect("a base");
    let m = visto(&c, id);
    assert!(perto(m.base, 1500.0), "base {}", m.base);
    assert!(perto(m.altura, 700.0), "altura {}", m.altura);
}

#[test]
fn distancia_do_canto_direito_mede_da_direita() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, distancia(700.0), Canto::Direito).expect("a distância");
    // Borda esquerda = 4000 − 700 − 800.
    let m = visto(&c, id);
    assert!(perto(m.distancia, 2500.0), "distância {}", m.distancia);
}

#[test]
fn varios_campos_de_uma_vez_sao_um_passo_e_desfazer_volta_igual() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let antes = c.projeto.clone();
    let (_, registro) = corrigir(
        &mut c,
        id,
        MudancaDoMovel {
            distancia: Some(100.0),
            largura: Some(900.0),
            altura: Some(900.0),
            ..Default::default()
        },
        Canto::Esquerdo,
    )
    .expect("os três campos");
    let depois = c.projeto.clone();
    assert!(depois != antes, "a correção mudou o projeto");
    c.projeto.aplicar(&registro.inverso()).expect("desfazer");
    assert!(
        c.projeto == antes,
        "desfazer devolve o projeto igual ao de antes"
    );
    c.projeto.aplicar(&registro).expect("refazer");
    assert!(
        c.projeto == depois,
        "refazer devolve o projeto igual ao de depois"
    );
}

#[test]
fn as_chapas_acompanham_a_largura_nova() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, largura(1000.0), Canto::Esquerdo).expect("a largura");
    let b = caixa_no_mundo(&c.projeto, id);
    // Distância 500 a 1500 do canto esquerdo: do x = 2500 ao x = 3500 do mundo.
    assert!(perto(b[0], 2500.0), "xmin {}", b[0]);
    assert!(perto(b[1], 3500.0), "xmax {}", b[1]);
}

#[test]
fn afastamento_de_proposito_continua_depois_de_corrigir() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    // O móvel 50 mm longe da parede: a origem anda 50 mm para dentro da sala.
    c.projeto
        .transacao("afastar o móvel", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao.translacao[1] += 50.0)?;
            Ok(())
        })
        .expect("afastar");
    assert!(perto(visto(&c, id).afastamento, 50.0));
    corrigir(
        &mut c,
        id,
        MudancaDoMovel {
            distancia: Some(700.0),
            largura: Some(1000.0),
            profundidade: Some(600.0),
            ..Default::default()
        },
        Canto::Esquerdo,
    )
    .expect("a correção");
    let m = visto(&c, id);
    assert!(perto(m.afastamento, 50.0), "afastamento {}", m.afastamento);
}

#[test]
fn parede_que_andou_120_a_distancia_nao_encosta_o_movel() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    mover_linha_y(&mut c.projeto, -75.0, -195.0);
    corrigir_em(&mut c, -195.0, id, distancia(700.0), Canto::Esquerdo).expect("a distância");
    let m = visto_em(&c, -195.0, id);
    assert!(perto(m.distancia, 700.0), "distância {}", m.distancia);
    assert!(perto(m.afastamento, 120.0), "afastamento {}", m.afastamento);
}

#[test]
fn cada_recusa_tem_a_frase_e_deixa_o_projeto_igual() {
    // 1. Nada digitado.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let frase = recusa(&mut c, id, MudancaDoMovel::default(), Canto::Esquerdo);
    assert_eq!(frase, "Digite uma medida.");

    // 2. Infinito, NaN e acima do limite do desenho (100 m).
    for m in [
        largura(f64::INFINITY),
        distancia(f64::NAN),
        largura(100001.0),
    ] {
        let frase = recusa(&mut c, id, m, Canto::Esquerdo);
        assert_eq!(frase, "Digite uma medida.");
    }

    // 2. Negativos: a distância e a altura até o piso.
    let frase = recusa(&mut c, id, distancia(-1.0), Canto::Esquerdo);
    assert_eq!(frase, "A distância não pode ser negativa.");
    let aereo = criar(
        &mut c,
        TipoDeMovel::Aereo,
        ret(1500.0, 2300.0, 1400.0, 2100.0),
    );
    let frase = recusa(&mut c, aereo, base(-1.0), Canto::Esquerdo);
    assert_eq!(frase, "A altura até o piso não pode ser negativa.");

    // 5. Balcão fica no piso: a base não se muda.
    let frase = recusa(&mut c, id, base(1000.0), Canto::Esquerdo);
    assert_eq!(frase, "Esse móvel fica no piso.");

    // 6. Limites da caixa (mínimo 50 mm e a chapa de 2750 × 1850 mm).
    let frase = recusa(&mut c, id, largura(10.0), Canto::Esquerdo);
    assert_eq!(
        frase,
        "A largura de 10 mm é pequena demais: a medida mínima é 50 mm."
    );
    let frase = recusa(&mut c, id, largura(3000.0), Canto::Esquerdo);
    assert_eq!(
        frase,
        "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
    );

    // 7. Nada muda.
    let frase = recusa(&mut c, id, altura(870.0), Canto::Esquerdo);
    assert_eq!(frase, "Essa medida já é essa.");

    // Móvel que não está nesta face: a parede de cima.
    let f = face_de(&c, c.cima, 2000.0, 3075.0);
    let antes = c.projeto.clone();
    let frase = match corrigir_movel(
        &mut c.projeto,
        &f,
        id,
        &distancia(700.0),
        Canto::Esquerdo,
        &mut IdsAleatorios,
    ) {
        Err(frase) => frase,
        Ok(_) => panic!("devia recusar"),
    };
    assert_eq!(frase, "Esse móvel não está nesta parede.");
    assert!(c.projeto == antes);
}

#[test]
fn a_ordem_manda_a_frase_do_windows_antes_do_limite() {
    // Gaveteiro não muda a largura pelo Axiordos: a frase é a do Windows, não a do limite de 50 mm.
    let mut c = cena(0.0);
    let id = movel_com_gavetas(&mut c);
    let frase = recusa(&mut c, id, largura(10.0), Canto::Esquerdo);
    assert_eq!(frase, MSG_WINDOWS);
}

#[test]
fn gaveteiro_muda_de_lugar_e_as_gavetas_continuam() {
    let mut c = cena(0.0);
    let id = movel_com_gavetas(&mut c);
    let receita_antes = c.projeto.obter(id).and_then(|m| m.receita.clone());
    corrigir(&mut c, id, distancia(600.0), Canto::Esquerdo).expect("a distância");
    assert!(perto(visto(&c, id).distancia, 600.0));
    assert!(c.projeto.obter(id).and_then(|m| m.receita.clone()) == receita_antes);
    let frase = recusa(&mut c, id, largura(700.0), Canto::Esquerdo);
    assert_eq!(frase, MSG_WINDOWS);
}

#[test]
fn canto_aceita_exatamente_no_canto_e_recusa_0_1_mm_a_mais() {
    // ret(1300, 2000): distância 1300. Largura 2700 leva a borda direita ao canto (x 4000).
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(1300.0, 2000.0, 40.0, 870.0));
    corrigir(&mut c, id, largura(2700.0), Canto::Esquerdo).expect("exatamente no canto");
    let m = visto(&c, id);
    assert!(
        perto(m.distancia + m.largura, 4000.0),
        "borda {}",
        m.distancia + m.largura
    );

    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(1300.0, 2000.0, 40.0, 870.0));
    let frase = recusa(&mut c, id, largura(2700.1), Canto::Esquerdo);
    assert_eq!(
        frase,
        "Com 2700,1 mm o móvel passa 0,1 mm do canto direito. Cabem até 2700 mm."
    );
}

#[test]
fn largura_que_passa_tem_a_frase_com_o_maximo() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(1300.0, 2000.0, 40.0, 870.0));
    let frase = recusa(&mut c, id, largura(2750.0), Canto::Esquerdo);
    assert_eq!(
        frase,
        "Com 2750 mm o móvel passa 50 mm do canto direito. Cabem até 2700 mm."
    );
}

#[test]
fn frase_da_largura_com_o_que_cabe_no_canto_esquerdo() {
    // Móvel de x 2950 a 3750: a largura 1200 passa 150 do canto direito, e cabem 1050 mm.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(2950.0, 3750.0, 40.0, 870.0));
    let frase = recusa(&mut c, id, largura(1200.0), Canto::Esquerdo);
    assert_eq!(
        frase,
        "Com 1200 mm o móvel passa 150 mm do canto direito. Cabem até 1050 mm."
    );
}

#[test]
fn frase_so_da_distancia_com_o_maximo() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let frase = recusa(&mut c, id, distancia(3400.0), Canto::Esquerdo);
    assert_eq!(
        frase,
        "A 3400 mm do canto o móvel passa 200 mm do canto direito. A distância vai até 3200 mm."
    );
}

#[test]
fn movel_que_ja_passava_porque_a_parede_encolheu() {
    // Móvel de x 2000 a 3000 com a parede de 4000. A parede do lado do canto direito anda para
    // leste 1300 mm: a face fica com 2700, e o móvel já passa 300 mm.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(2000.0, 3000.0, 40.0, 870.0));
    mover_linha_x(&mut c.projeto, -75.0, 1225.0);
    assert!(perto(visto(&c, id).largura, 1000.0));

    // Largura 900: passa 200, menos do que antes. Aceita.
    let mut ok = cena(0.0);
    let id_ok = criar(&mut ok, TipoDeMovel::Base, ret(2000.0, 3000.0, 40.0, 870.0));
    mover_linha_x(&mut ok.projeto, -75.0, 1225.0);
    corrigir(&mut ok, id_ok, largura(900.0), Canto::Esquerdo).expect("encolhe o passo");
    assert!(perto(visto(&ok, id_ok).largura, 900.0));

    // Largura 1001: passa 301, mais do que os 300 de antes. Recusa.
    let frase = recusa(&mut c, id, largura(1001.0), Canto::Esquerdo);
    assert_eq!(
        frase,
        "Com 1001 mm o móvel passa 301 mm do canto direito. Cabem até 700 mm."
    );
}

#[test]
fn encostado_em_fica_quando_o_lugar_nao_muda() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let antes = c.projeto.obter(id).and_then(|m| m.encostado_em);
    corrigir(&mut c, id, altura(900.0), Canto::Esquerdo).expect("a altura");
    assert_eq!(c.projeto.obter(id).and_then(|m| m.encostado_em), antes);
}

#[test]
fn porta_acompanha_a_largura_do_balcao() {
    let mut c = cena(0.0);
    let receita = projeto_com_editor(&mut c, PontoDePartida::Balcao);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    trocar_receita_e_recalcular(&mut c, id, receita);
    let antes = largura_das_portas(&c.projeto, id);
    assert!(antes > 0.0, "o balcão do editor tem porta");
    corrigir(&mut c, id, largura(1000.0), Canto::Esquerdo).expect("a largura");
    let depois = largura_das_portas(&c.projeto, id);
    assert!(
        perto(depois - antes, 200.0),
        "a porta cresceu {}",
        depois - antes
    );
}

/// Uma sala cuja parede de baixo são duas paredes na mesma linha: `paredes[0]` de x 0 a 3000 e
/// `paredes[1]` de x 3000 a 6000, com as outras três paredes fechando o cômodo.
fn sala_de_duas_paredes_em_linha() -> Planta {
    let c = LadoReferencia::Centro;
    planta(&[
        (
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(3000.0, 0.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(3000.0, 0.0),
            PontoPlanta::novo(6000.0, 0.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(6000.0, 0.0),
            PontoPlanta::novo(6000.0, 3000.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(6000.0, 3000.0),
            PontoPlanta::novo(0.0, 3000.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(0.0, 3000.0),
            PontoPlanta::novo(0.0, 0.0),
            c,
            150.0,
        ),
    ])
}

/// A face da parede `parede` da planta, tocada em `(x, y)`.
fn face_da_planta(p: &Planta, parede: Id<Parede>, x: f64, y: f64) -> Face {
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, PontoPlanta::novo(x, y)).expect("toque");
    face(&p.projeto, p.nivel, &alvo).expect("face")
}

#[test]
fn encostado_em_troca_para_a_outra_parede_da_mesma_linha() {
    let mut p = sala_de_duas_paredes_em_linha();
    let f = face_da_planta(&p, p.paredes[1], 4500.0, 0.0);
    // A face tem as duas paredes em linha: a de x 0 a 2925 e a de 2925 a 5850 (os 75 mm de cada
    // ponta são do miolo da parede). Em ordem de x0.
    assert_eq!(f.paredes.len(), 2, "a face tem as duas paredes em linha");
    assert!(perto(f.largura, 5850.0), "largura {}", f.largura);
    let (primeira, segunda) = (f.paredes[0].parede, f.paredes[1].parede);
    let criado = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado")
    .0
    .movel;
    assert_eq!(
        p.projeto.obter(criado).and_then(|m| m.encostado_em),
        Some(primeira),
        "o balcão nasce na parede onde ele cai"
    );
    // De 500..1300 para 3500..4300: agora cai inteiro na segunda parede.
    corrigir_movel(
        &mut p.projeto,
        &f,
        criado,
        &distancia(3500.0),
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("o móvel vai para a outra metade da linha");
    assert_eq!(
        p.projeto.obter(criado).and_then(|m| m.encostado_em),
        Some(segunda),
        "o móvel passa para a parede onde cai"
    );
}

/// Uma medida em mm, para o editor.
fn medida(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

#[test]
fn distancia_30_com_arremate_a_esquerda_ja_e_essa() {
    // Balcão de 30 a 830 com arremate à esquerda de folga 30: a distância 30 já é a do móvel.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(30.0, 830.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto.clone());
    s.alternar_arremate(id, 0, LadoDoArremate::Esquerdo, Some(medida(30.0)))
        .expect("o arremate entra");
    c.projeto = s.projeto().clone();
    assert_eq!(
        recusa(&mut c, id, distancia(30.0), Canto::Esquerdo),
        "Essa medida já é essa."
    );
}

#[test]
fn distancia_700_do_canto_esquerdo_leva_a_caixa_para_2500_a_3300() {
    // Balcão de 500 a 1300 (largura 800): a distância do canto esquerdo é a borda da esquerda de quem olha.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, distancia(700.0), Canto::Esquerdo).expect("a distância corrige");
    let b = caixa_no_mundo(&c.projeto, id);
    assert!(perto(b[0], 2500.0), "xmin {}", b[0]);
    assert!(perto(b[1], 3300.0), "xmax {}", b[1]);
}

#[test]
fn distancia_700_do_canto_direito_leva_a_caixa_para_700_a_1500() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, distancia(700.0), Canto::Direito).expect("a distância corrige");
    let b = caixa_no_mundo(&c.projeto, id);
    assert!(perto(b[0], 700.0), "xmin {}", b[0]);
    assert!(perto(b[1], 1500.0), "xmax {}", b[1]);
}

#[test]
fn largura_1000_com_o_canto_direito_parado_leva_a_caixa_para_2700_a_3700() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    corrigir(&mut c, id, largura(1000.0), Canto::Direito).expect("a largura corrige");
    let b = caixa_no_mundo(&c.projeto, id);
    assert!(perto(b[0], 2700.0), "xmin {}", b[0]);
    assert!(perto(b[1], 3700.0), "xmax {}", b[1]);
}

#[test]
fn aereo_na_cota_3000_corrigido_para_base_1500_fica_de_4500_a_5200() {
    let mut c = cena(3000.0);
    let id = criar(
        &mut c,
        TipoDeMovel::Aereo,
        ret(500.0, 1300.0, 1400.0, 2100.0),
    );
    corrigir(&mut c, id, base(1500.0), Canto::Esquerdo).expect("a base corrige");
    let b = caixa_no_mundo(&c.projeto, id);
    let m = c.projeto.obter(id).expect("móvel");
    let cota = c.projeto.posicao_do_movel_na_obra(m).translacao[2] - m.posicao.translacao[2];
    assert!(perto(b[4] + cota, 4500.0), "zmin {}", b[4] + cota);
    assert!(perto(b[5] + cota, 5200.0), "zmax {}", b[5] + cota);
}

#[test]
fn chao_a_900_do_piso_corrige_a_base_para_850() {
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    c.projeto
        .transacao("chão", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    for t in r.trechos.iter_mut() {
                        t.caixa.base = Base::Chao;
                    }
                }
            })?;
            Ok(())
        })
        .expect("chão");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula");
    c.projeto
        .transacao("pousar a 900", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao.translacao[2] = 900.0)?;
            Ok(())
        })
        .expect("pousa");
    assert!(!visto(&c, id).no_piso);
    corrigir(&mut c, id, base(850.0), Canto::Esquerdo).expect("a base corrige");
    assert!(
        perto(visto(&c, id).base, 850.0),
        "base {}",
        visto(&c, id).base
    );
}

#[test]
fn falha_do_motor_na_correcao_deixa_o_projeto_como_estava() {
    // Caixa com espessura 0: a conferência de medidas passa e o motor é que falha (como em criar.rs).
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let (fina, _) = c
        .projeto
        .transacao("chapa fina", |tx| {
            Ok(tx.inserir(chapa("MDF-ZERO", "MDF zero", 0, false)))
        })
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
    let antes = c.projeto.clone();
    let erro =
        corrigir(&mut c, id, largura(1000.0), Canto::Esquerdo).expect_err("o motor deve recusar");
    assert!(
        erro.starts_with("Não foi possível mudar o móvel: "),
        "{erro}"
    );
    assert!(c.projeto == antes);
}

#[test]
fn tamponamento_dos_dois_lados_corrigido_para_700_fica_de_2464_a_3300() {
    // Caixa de 500 a 1300 com tamponamento de 18 mm dos dois lados: distância 482, largura 836.
    let mut c = cena(0.0);
    let id = criar(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let mut s = Sessao::com_projeto(c.projeto.clone());
    s.alternar_tamponamento(id, 0, LadoDoTamponamento::Esquerdo)
        .expect("tamponamento esquerdo");
    s.alternar_tamponamento(id, 0, LadoDoTamponamento::Direito)
        .expect("tamponamento direito");
    c.projeto = s.projeto().clone();
    corrigir(&mut c, id, distancia(700.0), Canto::Esquerdo).expect("a distância corrige");
    let b = caixa_no_mundo(&c.projeto, id);
    assert!(perto(b[0], 2464.0), "xmin {}", b[0]);
    assert!(perto(b[1], 3300.0), "xmax {}", b[1]);
}

#[test]
fn sala_girada_30_graus_corrige_distancia_largura_e_profundidade() {
    // A sala de `cena` girada 30 graus em torno da origem. Balcão `ret(500, 1300, 40, 870)` na parede
    // de baixo (paredes[3], tocada em pt(2000, 50, 30)). Antes de girar, de x 2700 a 3500 e de y 0 a
    // 560: o canto da frente esquerdo é (3500, 560), que girado é pt(3500, 560, 30).
    // Corrigido: distância 700 (borda esquerda em x 3300), largura 900 (direita em x 2400),
    // profundidade 600 (frente em y 600, traseira parada em y 0). Canto da frente esquerdo: (3300, 600).
    let mut p = sala_girada(Sentido::OesteLeste, LadoReferencia::Centro, 30.0, false);
    let parede = p.paredes[3];
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, pt(2000.0, 50.0, 30.0))
        .expect("o toque acha uma face");
    let f = face(&p.projeto, p.nivel, &alvo).expect("a face existe");
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    let id = criado.movel;
    let no_mundo = |p: &Planta, w: PontoPlanta| {
        cantos_no_mundo(&p.projeto, id)
            .iter()
            .any(|c| perto(c[0], w.x) && perto(c[1], w.y))
    };
    let visto_na_face = |p: &Planta| {
        moveis_da_face(&p.projeto, &f)
            .expect("a face")
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel está na face")
    };

    let antes = visto_na_face(&p);
    assert!(
        perto(antes.distancia, 500.0),
        "distancia {}",
        antes.distancia
    );
    assert!(perto(antes.largura, 800.0), "largura {}", antes.largura);
    assert!(
        no_mundo(&p, pt(3500.0, 560.0, 30.0)),
        "canto da frente antes"
    );

    let mudanca = MudancaDoMovel {
        distancia: Some(700.0),
        largura: Some(900.0),
        profundidade: Some(600.0),
        ..Default::default()
    };
    corrigir_movel(
        &mut p.projeto,
        &f,
        id,
        &mudanca,
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("a correção entra");
    let depois = visto_na_face(&p);
    assert!(
        perto(depois.distancia, 700.0),
        "distancia {}",
        depois.distancia
    );
    assert!(perto(depois.largura, 900.0), "largura {}", depois.largura);
    assert!(
        perto(depois.profundidade, 600.0),
        "profundidade {}",
        depois.profundidade
    );
    assert!(perto(depois.altura, 870.0), "altura {}", depois.altura);
    assert!(
        perto(depois.afastamento, 0.0),
        "afastamento {}",
        depois.afastamento
    );
    assert!(
        no_mundo(&p, pt(3300.0, 600.0, 30.0)),
        "canto da frente depois"
    );
}

#[test]
fn movel_livre_recusa_distancia_e_largura_com_a_frase_do_windows() {
    // Sem receita não há o que a tela mude pela cota: a frase é a do Windows, e o projeto fica igual.
    let mut c = cena(0.0);
    let id = movel_livre(&mut c);
    assert_eq!(
        recusa(&mut c, id, distancia(700.0), Canto::Esquerdo),
        MSG_WINDOWS
    );
    assert_eq!(
        recusa(&mut c, id, largura(900.0), Canto::Esquerdo),
        MSG_WINDOWS
    );
}

#[test]
fn balcao_em_l_recusa_largura_e_distancia_com_a_frase_do_windows() {
    // Dois trechos: a largura e a distância são do Windows (não entram aqui).
    let mut c = cena(0.0);
    let id = balcao_em_l(&mut c);
    assert_eq!(
        recusa(&mut c, id, largura(1000.0), Canto::Esquerdo),
        MSG_WINDOWS
    );
    assert_eq!(
        recusa(&mut c, id, distancia(700.0), Canto::Esquerdo),
        MSG_WINDOWS
    );
}
