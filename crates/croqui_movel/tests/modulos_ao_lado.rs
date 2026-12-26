//! Módulos ao lado de um móvel que tem peças (`oferta_de_modulos` com `ao_lado` e `dividir_movel`):
//! o móvel que fica não muda a largura nem as peças, os novos somam a diferença encostados nele, e
//! as recusas. Números escritos à mão. Sala de `comum::cena`: a parede de baixo tem 4000 mm, com o
//! canto esquerdo de quem olha no x = 4000 do mundo e o direito no x = 0 (a face vai de x 0 a 4000).

mod comum;

use chapas::{IdsAleatorios, recalcular_movel};
use comum::{
    Cena, ComodoDe, Planta, balcao_em_l, catalogo, cena, face_de, pedido_de_partida, perto, planta,
    ret, sala,
};
use croqui::elevacao::{Canto, Face, face, face_no_toque};
use croqui_movel::{
    AoLado, AvisoDoMovel, ModulosCriados, MovelDaFace, MudancaDoMovel, OfertaDeModulos, Retangulo,
    TipoDeMovel, avisos, corrigir_movel, criar_movel, dividir_movel, moveis_da_face,
    oferta_de_modulos, por_peca,
};
use editor::{EdicaoDoMovel, PontoDePartida, Sessao};
use modelo::{
    Ajuste, Alvo, BancadaVisual, Chapa, Chave, Conteudo, Fitas, Id, LadoPorta, LadoReferencia,
    Material, Medida, Movel, Mudanca, Origem, OrigemUsinagem, Papel, PontoPlanta, Projeto,
    Registro, TipoFrente, TipoMaterial, Transformacao, Usinagem, Veio,
};

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("uma medida em mm")
}

/// A face da parede de baixo, tocada em x 2000, y −75.
fn face_da_sala(c: &Cena) -> Face {
    face_de(c, c.baixo, 2000.0, -75.0)
}

/// Cria o móvel base no retângulo, na parede de baixo.
fn criar(c: &mut Cena, r: Retangulo) -> Id<Movel> {
    let f = face_da_sala(c);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &r,
        &mut IdsAleatorios,
    )
    .expect("o móvel é criado");
    criado.movel
}

/// O balcão de 2000 mm a 200 do canto esquerdo.
fn balcao(c: &mut Cena) -> Id<Movel> {
    criar(c, ret(200.0, 2200.0, 0.0, 870.0))
}

/// Uma divisória (risco em pé) posta no móvel que passa pelo x dado: o móvel passa a ter peças.
fn com_divisoria(c: &mut Cena, x: f64) {
    let f = face_da_sala(c);
    por_peca(
        &mut c.projeto,
        &f,
        &[[x, 300.0], [x + 5.0, 700.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
}

/// Corrige a largura do móvel `id` (que pode não caber no traço riscado), pelo caminho da cota.
fn corrigir(c: &mut Cena, id: Id<Movel>, largura_mm: f64) {
    let f = face_da_sala(c);
    corrigir_movel(
        &mut c.projeto,
        &f,
        id,
        &largura(largura_mm),
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("corrige a largura");
}

fn visto(c: &Cena, id: Id<Movel>) -> MovelDaFace {
    moveis_da_face(&c.projeto, &face_da_sala(c))
        .expect("a face")
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face")
}

fn largura(v: f64) -> MudancaDoMovel {
    MudancaDoMovel {
        largura: Some(v),
        ..Default::default()
    }
}

fn oferta(c: &Cena, id: Id<Movel>, m: MudancaDoMovel, canto: Canto) -> OfertaDeModulos {
    oferta_de_modulos(&c.projeto, &face_da_sala(c), id, &m, canto)
        .expect("sem erro")
        .expect("há oferta")
}

fn dividir(
    c: &mut Cena,
    id: Id<Movel>,
    m: MudancaDoMovel,
    canto: Canto,
    modulos: u32,
) -> (ModulosCriados, Registro) {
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
    .expect("divide ao lado")
}

fn posicao(c: &Cena, id: Id<Movel>) -> [f64; 3] {
    c.projeto.obter(id).expect("o móvel").posicao.translacao
}

fn caixa_de(c: &Cena, id: Id<Movel>) -> &modelo::Trecho {
    c.projeto
        .obter(id)
        .and_then(|m| m.receita.as_ref())
        .and_then(|r| r.trechos.first())
        .expect("a caixa")
}

fn largura_de(c: &Cena, id: Id<Movel>) -> Medida {
    caixa_de(c, id).caixa.largura
}

fn lateral_de(c: &Cena, id: Id<Movel>) -> [bool; 2] {
    caixa_de(c, id).caixa.lateral_a_vista
}

fn chapas_de(p: &Projeto, m: Id<Movel>) -> Vec<Id<Chapa>> {
    p.chapas_do_movel(m).map(|(c, _)| c).collect()
}

/// As chapas e as ferragens do móvel, sem os ids das peças (os materiais são os mesmos na sala).
fn pecas_de(p: &Projeto, m: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = p
        .chapas_do_movel(m)
        .map(|(_, c)| {
            format!(
                "{:?} {:?} {:?} {:?} {:?} {:?}",
                c.papel, c.comprimento, c.largura, c.espessura, c.material, c.veio
            )
        })
        .collect();
    v.extend(
        p.ferragens_do_movel(m)
            .map(|(_, f)| format!("{:?} {:?}", f.origem, f.item)),
    );
    v.sort();
    v
}

fn material_da_caixa(c: &Cena, id: Id<Movel>) -> Id<Material> {
    caixa_de(c, id).caixa.material_caixa
}

fn sem_aviso_de_encosto(c: &Cena, id: Id<Movel>) {
    let av = avisos(&c.projeto, &face_da_sala(c), id).expect("os avisos");
    assert!(
        !av.iter().any(|a| matches!(
            a,
            AvisoDoMovel::NoLugarDeOutroMovel { .. } | AvisoDoMovel::PassaDoCanto { .. }
        )),
        "avisos do móvel {id:?}: {av:?}"
    );
}

/// O módulo novo é um móvel vazio: sem frente, sem peça no interior, sem bancada, sem chapa à mão.
fn novo_sem_nada(c: &Cena, novo: Id<Movel>) {
    let m = c.projeto.obter(novo).expect("o novo");
    assert!(m.bancada.is_none(), "o novo não tem bancada");
    let caixa = caixa_de(c, novo);
    assert!(caixa.frentes.is_empty(), "o novo não tem frente");
    assert!(
        matches!(&caixa.interior.conteudo, Conteudo::Livre(v) if v.is_empty()),
        "o novo não tem peças no interior"
    );
    assert!(
        c.projeto
            .chapas_do_movel(novo)
            .all(|(_, ch)| !matches!(ch.origem, Origem::Manual)),
        "o novo não tem chapa à mão"
    );
}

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

/// Põe as duas laterais à vista e uma fita de borda na caixa do móvel, e recalcula as chapas.
fn lateral_nas_duas_pontas_com_fita(c: &mut Cena, id: Id<Movel>) {
    let (fita, _) = c
        .projeto
        .transacao("fita de borda", |tx| Ok(tx.inserir(fita_de_borda())))
        .expect("a fita");
    c.projeto
        .transacao("fita e lateral", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.lateral_a_vista = [true, true];
                    r.trechos[0].caixa.material_fita_caixa = Some(fita);
                }
            })?;
            Ok(())
        })
        .expect("a fita e a lateral");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
}

#[test]
fn oferta_com_peca_e_ao_lado_com_a_diferenca() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let antes = c.projeto.clone();
    let o = oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert_eq!(o.total, 3000.0);
    assert_eq!(
        o.ao_lado,
        Some(AoLado {
            fica: 2000.0,
            lateral_da_juncao: false
        })
    );
    assert_eq!((o.minimo, o.maximo), (1, 3));
    assert_eq!(o.larguras(1), vec![1000.0]);
    assert_eq!(o.larguras(3), vec![334.0, 333.0, 333.0]);
    assert!(c.projeto == antes, "a oferta não muda o projeto");
}

#[test]
fn criar_1_deixa_o_que_fica_e_o_novo_tem_1000_ao_lado() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let antes = c.projeto.clone();
    let chapas_antes = chapas_de(&c.projeto, id);
    let pos_antes = posicao(&c, id);
    let (criados, registro) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    assert_eq!(registro.nome, "Criar 1 módulo ao lado de Balcão");
    assert_eq!(criados.moveis.len(), 2);
    assert_eq!(criados.moveis[0], id, "o que fica é o primeiro");
    assert_eq!(largura_de(&c, id), mm(2000.0), "o que fica tem 2000");
    assert!(posicao(&c, id) == pos_antes, "a mesma translação");
    assert_eq!(
        chapas_de(&c.projeto, id),
        chapas_antes,
        "as chapas de antes"
    );
    let novo = criados.moveis[1];
    assert_eq!(largura_de(&c, novo), mm(1000.0));
    assert!(perto(visto(&c, novo).distancia, 2200.0), "o novo em 2200");
    novo_sem_nada(&c, novo);
    let numero_do_que_fica = c.projeto.obter(id).expect("o balcão").numero;
    let numero_do_novo = c.projeto.obter(novo).expect("o novo").numero;
    assert!(numero_do_novo > 0 && numero_do_novo != numero_do_que_fica);
    sem_aviso_de_encosto(&c, novo);
    c.projeto.aplicar(&registro.inverso()).expect("desfazer");
    assert!(c.projeto == antes, "desfazer devolve o projeto igual");
}

#[test]
fn o_novo_e_igual_a_um_balcao_vazio_de_1000_no_mesmo_lugar() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    let novo = criados.moveis[1];
    let sozinho = criar(&mut c, ret(2200.0, 3200.0, 0.0, 870.0));
    assert!(!pecas_de(&c.projeto, novo).is_empty(), "o novo tem chapas");
    assert_eq!(pecas_de(&c.projeto, novo), pecas_de(&c.projeto, sozinho));
    assert!(
        caixa_de(&c, novo).interior.conteudo == caixa_de(&c, sozinho).interior.conteudo,
        "o interior do novo é o de um balcão vazio, sem a divisória"
    );
    assert_eq!(
        chapas_do(&c.projeto, novo),
        chapas_do(&c.projeto, sozinho),
        "as chapas do novo (fitas, posição, usinagens) são as de um balcão vazio"
    );
    assert_eq!(
        ferragens_do(&c.projeto, novo),
        ferragens_do(&c.projeto, sozinho),
        "as ferragens do novo são as de um balcão vazio"
    );
    let mut numeros: Vec<u32> = c
        .projeto
        .chapas_do_movel(novo)
        .map(|(_, ch)| ch.numero)
        .collect();
    numeros.sort();
    let esperados: Vec<u32> = (1..=numeros.len() as u32).collect();
    assert_eq!(
        numeros, esperados,
        "a numeração das peças do novo começa em 1, sem buraco"
    );
}

#[test]
fn criar_3_em_2200_2534_e_2867() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    // Os módulos criados têm as larguras que a oferta diz (334, 333 e 333, a diferença de 1000 em 3).
    let previstas = oferta(&c, id, largura(3000.0), Canto::Esquerdo).larguras(3);
    let (criados, registro) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 3);
    assert_eq!(registro.nome, "Criar 3 módulos ao lado de Balcão");
    assert_eq!(criados.moveis.len(), 4);
    assert_eq!(criados.moveis[0], id);
    let criadas: Vec<f64> = criados.moveis[1..]
        .iter()
        .map(|m| largura_de(&c, *m).mm())
        .collect();
    assert_eq!(criadas, previstas, "as larguras criadas são as da oferta");
    for (novo, x) in criados.moveis[1..].iter().zip([2200.0, 2534.0, 2867.0]) {
        assert!(perto(visto(&c, *novo).distancia, x), "em {x}");
    }
    assert_eq!(largura_de(&c, criados.moveis[1]), mm(334.0));
    assert_eq!(largura_de(&c, criados.moveis[2]), mm(333.0));
    assert_eq!(largura_de(&c, criados.moveis[3]), mm(333.0));
}

#[test]
fn canto_direito_deixa_o_que_fica_parado_e_o_novo_ocupa_de_800_a_1800() {
    // A posição vem com 0,4 µm de fração (não é exata em binário, e a correção não pode recalcular
    // o que fica a partir da medida arredondada): o que fica tem de ficar com o mesmo bit, e o novo
    // começa 0,4 µm antes, em 800 (o mundo conta x ao contrário da face, como em `canto_direito_com_...`).
    let mut c = cena(0.0);
    let id = criar(&mut c, ret(1800.0, 3800.0, 0.0, 870.0));
    com_divisoria(&mut c, 2500.0);
    c.projeto
        .transacao("deslocar", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao.translacao[0] += 0.0004)
                .map(drop)
        })
        .expect("desloca o balcão");
    let pos = posicao(&c, id);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Direito, 1);
    assert_eq!(criados.moveis[1], id, "o que fica é o último");
    assert!(posicao(&c, id) == pos, "o que fica não sai do lugar");
    let novo = criados.moveis[0];
    assert!(
        perto(visto(&c, novo).distancia, 800.0),
        "o novo começa em 800, deu {}",
        visto(&c, novo).distancia
    );
    assert_eq!(largura_de(&c, novo), mm(1000.0));
}

#[test]
fn canto_direito_com_posicao_fracionada_nao_mexe_no_que_fica() {
    // A posição 0,1 + 0,2 não é um número exato: recalcular o x do que fica mexeria nela.
    let mut c = cena(0.0);
    let id = criar(&mut c, ret(1800.0, 3800.0, 0.0, 870.0));
    com_divisoria(&mut c, 2500.0);
    c.projeto
        .transacao("deslocar", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao.translacao[0] += 0.1 + 0.2)
                .map(drop)
        })
        .expect("desloca o balcão");
    let pos = posicao(&c, id);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Direito, 1);
    assert!(posicao(&c, id) == pos, "a posição fracionada fica igual");
    let esq = visto(&c, criados.moveis[0]).distancia;
    // A face de baixo conta x ao contrário do mundo: +0,3 no mundo é −0,3 na face (799,7).
    assert!(perto(esq, 799.7), "o novo começa em 799,7, deu {esq}");
}

#[test]
fn com_lateral_a_vista_nas_duas_pontas_o_que_fica_e_o_novo_mudam_so_na_junta() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    lateral_nas_duas_pontas_com_fita(&mut c, id);
    let o = oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert_eq!(
        o.ao_lado,
        Some(AoLado {
            fica: 2000.0,
            lateral_da_juncao: true
        })
    );
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    assert_eq!(lateral_de(&c, id), [true, false]);
    assert_eq!(lateral_de(&c, criados.moveis[1]), [false, true]);
}

#[test]
fn com_lateral_a_vista_no_direito_e_o_espelho() {
    let mut c = cena(0.0);
    let id = criar(&mut c, ret(1800.0, 3800.0, 0.0, 870.0));
    com_divisoria(&mut c, 2500.0);
    lateral_nas_duas_pontas_com_fita(&mut c, id);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Direito, 1);
    assert_eq!(lateral_de(&c, criados.moveis[0]), [true, false]);
    assert_eq!(lateral_de(&c, id), [false, true]);
}

#[test]
fn com_altura_e_distancia_junto_com_a_largura_todos_ficam_com_a_altura_e_o_conjunto_vai_de_100_a_3100()
 {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        altura: Some(800.0),
        distancia: Some(100.0),
        ..Default::default()
    };
    let (criados, _) = dividir(&mut c, id, m, Canto::Esquerdo, 1);
    let novo = criados.moveis[1];
    assert!(perto(visto(&c, id).altura, 800.0), "o que fica com 800");
    assert!(perto(visto(&c, novo).altura, 800.0), "o novo com 800");
    assert!(
        perto(visto(&c, id).distancia, 100.0),
        "o conjunto começa em 100"
    );
    let fim = visto(&c, novo).distancia + visto(&c, novo).largura;
    assert!(perto(fim, 3100.0), "o conjunto termina em 3100, deu {fim}");
}

#[test]
fn com_prateleira_bancada_ou_chapa_a_mao_o_novo_nasce_sem_nada_disso() {
    // Prateleira.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let f = face_da_sala(&c);
    por_peca(
        &mut c.projeto,
        &f,
        &[[500.0, 500.0], [1500.0, 505.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira");
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    novo_sem_nada(&c, criados.moveis[1]);

    // Só bancada, sem divisória: a bancada sozinha faz o móvel ter peças.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let material = material_da_caixa(&c, id);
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
    assert!(
        oferta(&c, id, largura(3000.0), Canto::Esquerdo)
            .ao_lado
            .is_some()
    );
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    novo_sem_nada(&c, criados.moveis[1]);

    // Chapa à mão, sem divisória: a chapa manual sozinha faz o móvel ter peças.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let (material, numero) = {
        let mv = c.projeto.obter(id).expect("o balcão");
        (material_da_caixa(&c, id), mv.proximo_numero_peca)
    };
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
    assert!(
        oferta(&c, id, largura(3000.0), Canto::Esquerdo)
            .ao_lado
            .is_some()
    );
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    novo_sem_nada(&c, criados.moveis[1]);
}

#[test]
fn diferenca_de_299_9_recusa_e_de_300_oferece_um() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    corrigir(&mut c, id, 2451.0);
    com_divisoria(&mut c, 1200.0);
    let f = face_da_sala(&c);
    let msg = oferta_de_modulos(&c.projeto, &f, id, &largura(2750.9), Canto::Esquerdo)
        .expect_err("diferença de 299,9 mm");
    assert_eq!(
        msg,
        "Este móvel já tem peças por dentro e não é dividido. A diferença de 299,9 mm é menor que um módulo (mínimo 300 mm)."
    );
    let o = oferta(&c, id, largura(2751.0), Canto::Esquerdo);
    assert_eq!(o.minimo, 1);
    assert_eq!(o.ao_lado.map(|a| a.fica), Some(2451.0));
}

#[test]
fn passar_do_canto_e_altura_recusam_com_a_frase_de_hoje() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let f = face_da_sala(&c);
    let msg = oferta_de_modulos(&c.projeto, &f, id, &largura(3900.0), Canto::Esquerdo)
        .expect_err("passa do canto");
    assert!(
        msg.starts_with("Com 3900 mm o móvel passa 100 mm do canto direito."),
        "{msg}"
    );
    let altura = MudancaDoMovel {
        largura: Some(3000.0),
        altura: Some(3000.0),
        ..Default::default()
    };
    let msg = oferta_de_modulos(&c.projeto, &f, id, &altura, Canto::Esquerdo)
        .expect_err("altura acima da chapa");
    assert!(
        msg.starts_with(
            "A altura total de 3000 mm, que deixa a caixa com 2900 mm (fora os 100 mm dos pés), \
             passa do tamanho da chapa (2750 × 1850 mm)."
        ),
        "{msg}"
    );
}

#[test]
fn mais_de_oito_modulos_novos_recusa_com_risque() {
    let mut c = sala(0.0, ComodoDe::Sala, 25000.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let f = face_da_sala(&c);
    let msg = oferta_de_modulos(&c.projeto, &f, id, &largura(24500.0), Canto::Esquerdo)
        .expect_err("passa de oito chapas");
    assert_eq!(
        msg,
        "A largura de 24500 mm passa do tamanho da chapa (2750 × 1850 mm). Risque o móvel em partes."
    );
}

#[test]
fn falha_do_motor_no_modulo_novo_deixa_o_projeto_como_estava() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    // Caixa com espessura 0: a conferência de medidas passa e o motor falha no módulo novo, que é
    // cópia da caixa; o que fica não recalcula (sua receita não muda).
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
    let antes = c.projeto.clone();
    let f = face_da_sala(&c);
    let r = dividir_movel(
        &mut c.projeto,
        &f,
        id,
        &largura(3000.0),
        Canto::Esquerdo,
        1,
        &mut IdsAleatorios,
    );
    let Err(msg) = r else {
        panic!("o motor devia falhar no módulo novo")
    };
    assert!(
        msg.starts_with("Não foi possível criar os módulos: "),
        "{msg}"
    );
    assert!(c.projeto == antes, "a falha deixou o projeto mexido");
}

/// Sem oferta: a largura digitada não gera `OfertaDeModulos`, e o projeto fica como estava.
fn sem_oferta(c: &Cena, id: Id<Movel>, m: MudancaDoMovel, canto: Canto) {
    let r = oferta_de_modulos(&c.projeto, &face_da_sala(c), id, &m, canto).expect("sem erro");
    assert!(r.is_none(), "não há oferta: {r:?}");
}

#[test]
fn com_gaveta_canto_em_l_ou_ajuste_manual_nao_ha_oferta_e_o_projeto_fica_igual() {
    // Gaveta: a receita do gaveteiro do editor, posta no balcão.
    let mut c = cena(0.0);
    let id = criar(&mut c, ret(200.0, 2200.0, 40.0, 870.0));
    let receita = {
        let mut s = Sessao::com_projeto(c.projeto.clone());
        let outro = s
            .inserir_movel_de_partida(&pedido_de_partida(PontoDePartida::Gaveteiro), &catalogo())
            .expect("o editor insere o gaveteiro");
        let r = s
            .projeto()
            .obter(outro)
            .and_then(|m| m.receita.clone())
            .expect("o gaveteiro tem receita");
        c.projeto = s.projeto().clone();
        r
    };
    c.projeto
        .transacao("trocar a receita", |tx| {
            tx.alterar(id, |m: &mut Movel| m.receita = Some(receita))?;
            Ok(())
        })
        .expect("troca de receita");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
    let antes = c.projeto.clone();
    sem_oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert!(c.projeto == antes, "gaveta: o projeto igual");

    // Canto em L.
    let mut c = cena(0.0);
    let id = balcao_em_l(&mut c);
    let antes = c.projeto.clone();
    sem_oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert!(c.projeto == antes, "canto em L: o projeto igual");

    // Ajuste manual numa peça do móvel.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    let f = face_da_sala(&c);
    por_peca(
        &mut c.projeto,
        &f,
        &[[500.0, 500.0], [1500.0, 505.0]],
        &mut IdsAleatorios,
    )
    .expect("a prateleira");
    let (material, no) = {
        let r = c
            .projeto
            .obter(id)
            .and_then(|m| m.receita.as_ref())
            .expect("a receita");
        (material_da_caixa(&c, id), r.trechos[0].interior.no)
    };
    c.projeto
        .transacao("ajuste manual", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                m.ajustes = vec![Ajuste {
                    alvo: Alvo::Chapa(Chave::no_trecho(0, no, Papel::PrateleiraFixa, 0)),
                    mudanca: Mudanca::Material(material),
                }];
            })?;
            Ok(())
        })
        .expect("o ajuste");
    let antes = c.projeto.clone();
    sem_oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert!(c.projeto == antes, "ajuste: o projeto igual");
}

/// Põe uma porta de `lado` cobrindo o vão raiz do móvel `id`, pelo editor, e recalcula as chapas.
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
fn com_par_de_portas_o_que_fica_tem_as_portas_e_o_novo_nasce_sem_frente() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    porta_no_vao_raiz(&mut c, id, LadoPorta::Esquerda);
    porta_no_vao_raiz(&mut c, id, LadoPorta::Direita);
    assert_eq!(caixa_de(&c, id).frentes.len(), 2, "o par está no móvel");
    let o = oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert!(o.ao_lado.is_some(), "a oferta é ao lado");
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    assert_eq!(
        caixa_de(&c, id).frentes.len(),
        2,
        "o que fica segue com o par"
    );
    novo_sem_nada(&c, criados.moveis[1]);
}

#[test]
fn largura_pedida_menor_que_a_atual_e_maior_que_a_chapa_nao_tem_oferta() {
    // Não existe móvel de 3000 criado pela chapa: a caixa é posta à mão na receita (2000 -> 3000).
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    c.projeto
        .transacao("caixa de 3000 à mão", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(t) = m.receita.as_mut().and_then(|r| r.trechos.first_mut()) {
                    t.caixa.largura = mm(3000.0);
                }
            })?;
            Ok(())
        })
        .expect("a caixa");
    let antes = c.projeto.clone();
    sem_oferta(&c, id, largura(2900.0), Canto::Esquerdo);
    assert!(c.projeto == antes, "o projeto igual");
}

#[test]
fn distancia_do_canto_direito_digitada_leva_o_conjunto_ao_lugar_da_conta() {
    // Balcão de 1800 a 3800 com divisória; largura 3000 e 100 do canto direito: o conjunto vai de
    // 900 a 3900. O novo (1000) fica de 900 a 1900, e o que fica (2000) de 1900 a 3900.
    let mut c = cena(0.0);
    let id = criar(&mut c, ret(1800.0, 3800.0, 0.0, 870.0));
    com_divisoria(&mut c, 2500.0);
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        distancia: Some(100.0),
        ..Default::default()
    };
    let (criados, _) = dividir(&mut c, id, m, Canto::Direito, 1);
    assert_eq!(criados.moveis[1], id, "o que fica é o último");
    let novo = criados.moveis[0];
    assert_eq!(largura_de(&c, novo), mm(1000.0));
    assert_eq!(largura_de(&c, id), mm(2000.0));
    assert!(
        perto(visto(&c, novo).distancia, 900.0),
        "o novo começa em 900"
    );
    assert!(
        perto(visto(&c, id).distancia, 1900.0),
        "o que fica começa em 1900"
    );
    let fim = visto(&c, id).distancia + visto(&c, id).largura;
    assert!(perto(fim, 3900.0), "o que fica termina em 3900, deu {fim}");
}

/// A face da planta, tocada no ponto (x, y) da parede `p.paredes[0]`.
fn face_da_planta(p: &Planta, x: f64, y: f64) -> Face {
    let alvo =
        face_no_toque(&p.projeto, p.nivel, p.paredes[0], PontoPlanta::novo(x, y)).expect("toque");
    face(&p.projeto, p.nivel, &alvo).expect("face")
}

#[test]
fn duas_paredes_em_linha_cada_novo_encosta_na_parede_em_que_cai_e_o_que_fica_na_sua() {
    // Como em `tests/modulos.rs`: a parede B (de (2000,−75) a (4075,−75)) cobre x 0..2000 da face e
    // a A cobre 2000..4000. O balcão de 200 a 1200 (com divisória) fica em B. Com 2 módulos de 1000,
    // o primeiro (1200 a 2200, centro 1700) cai em B e o segundo (2200 a 3200, centro 2700) em A.
    let (mut p, movel) = balcao_em_duas_paredes();
    let antes = p.projeto.obter(movel).expect("o balcão").encostado_em;
    assert_eq!(antes, Some(p.paredes[1]), "o balcão começa na parede B");

    let f = face_da_planta(&p, 1000.0, -75.0);
    let (criados, _) = dividir_movel(
        &mut p.projeto,
        &f,
        movel,
        &largura(3000.0),
        Canto::Esquerdo,
        2,
        &mut IdsAleatorios,
    )
    .expect("cria 2 módulos ao lado");
    assert_eq!(criados.moveis[0], movel, "o que fica é o primeiro");
    let (novo1, novo2) = (criados.moveis[1], criados.moveis[2]);
    assert_eq!(
        p.projeto.obter(movel).expect("o que fica").encostado_em,
        antes,
        "o que fica segue com a parede que tinha"
    );
    assert_eq!(
        p.projeto
            .obter(novo1)
            .expect("o primeiro novo")
            .encostado_em,
        Some(p.paredes[1]),
        "o primeiro novo cai na parede B"
    );
    assert_eq!(
        p.projeto.obter(novo2).expect("o segundo novo").encostado_em,
        Some(p.paredes[0]),
        "o segundo novo cai na parede A"
    );
}

/// As laterais da caixa do móvel, com o comprimento, a largura e as fitas de cada uma, ordenadas. No mesmo projeto, as fitas têm os mesmos ids.
fn laterais_do(p: &Projeto, m: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = p
        .chapas_do_movel(m)
        .filter(|(_, c)| matches!(c.papel, Papel::LateralEsquerda | Papel::LateralDireita))
        .map(|(_, c)| format!("{:?} {:?} {:?}", c.comprimento, c.largura, c.fitas))
        .collect();
    v.sort();
    v
}

/// Põe a fita `fita` e a lateral `lateral` na caixa do móvel `id` de `p`, e recalcula as chapas.
fn aplicar_fita_e_lateral(p: &mut Projeto, id: Id<Movel>, fita: Id<Material>, lateral: [bool; 2]) {
    p.transacao("fita e lateral", |tx| {
        tx.alterar(id, |m: &mut Movel| {
            if let Some(r) = m.receita.as_mut() {
                r.trechos[0].caixa.lateral_a_vista = lateral;
                r.trechos[0].caixa.material_fita_caixa = Some(fita);
            }
        })?;
        Ok(())
    })
    .expect("a fita e a lateral");
    recalcular_movel(p, id, &mut IdsAleatorios).expect("recalcula as chapas");
}

/// Põe a fita `fita` e a lateral `lateral` no móvel `id` da cena, e recalcula as chapas.
fn com_fita_e_lateral(c: &mut Cena, id: Id<Movel>, fita: Id<Material>, lateral: [bool; 2]) {
    aplicar_fita_e_lateral(&mut c.projeto, id, fita, lateral);
}

/// Põe só a lateral `lateral` na caixa do móvel `id`, sem fita, e recalcula as chapas.
fn com_laterais(c: &mut Cena, id: Id<Movel>, lateral: [bool; 2]) {
    c.projeto
        .transacao("lateral à vista", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    r.trechos[0].caixa.lateral_a_vista = lateral;
                }
            })?;
            Ok(())
        })
        .expect("a lateral");
    recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula as chapas");
}

/// Põe a fita de borda no projeto da cena e devolve o id dela.
fn inserir_fita(c: &mut Cena) -> Id<Material> {
    let (fita, _) = c
        .projeto
        .transacao("fita de borda", |tx| Ok(tx.inserir(fita_de_borda())))
        .expect("a fita");
    fita
}

/// Põe a chapa com refilo `refilo_mm` como material da caixa do móvel `id`: um material novo, com o
/// refilo do cadastro trocado (o resto é o da caixa atual).
fn com_refilo(c: &mut Cena, id: Id<Movel>, refilo_mm: f64) {
    let mut chapa = c
        .projeto
        .obter(material_da_caixa(c, id))
        .expect("o material da caixa")
        .clone();
    chapa.nome = "Chapa com refilo".into();
    chapa.codigo = "CHAPA-REFILO".into();
    if let TipoMaterial::Chapa { refilo, .. } = &mut chapa.tipo {
        *refilo = mm(refilo_mm);
    }
    let (nova, _) = c
        .projeto
        .transacao("chapa com refilo", |tx| Ok(tx.inserir(chapa)))
        .expect("a chapa com refilo");
    c.projeto
        .transacao("troca a caixa", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(r) = m.receita.as_mut() {
                    for t in r.trechos.iter_mut() {
                        t.caixa.material_caixa = nova;
                    }
                }
            })?;
            Ok(())
        })
        .expect("troca a caixa");
}

/// O `comprimento` das chapas de lateral do móvel, ordenado.
fn comprimentos_das_laterais(p: &Projeto, m: Id<Movel>) -> Vec<Medida> {
    let mut v: Vec<Medida> = p
        .chapas_do_movel(m)
        .filter(|(_, c)| matches!(c.papel, Papel::LateralEsquerda | Papel::LateralDireita))
        .map(|(_, c)| c.comprimento)
        .collect();
    v.sort();
    v
}

#[test]
fn com_lateral_nas_duas_pontas_o_que_fica_tem_as_chapas_da_lateral_nova_e_o_novo_as_de_um_balcao() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let fita = inserir_fita(&mut c);
    com_fita_e_lateral(&mut c, id, fita, [true, true]);
    let antes = c.projeto.clone();
    // Referência: o mesmo projeto de antes, com a lateral [true, false] e a receita refeita do zero.
    let mut referencia = antes.clone();
    aplicar_fita_e_lateral(&mut referencia, id, fita, [true, false]);
    assert_ne!(
        chapas_do(&antes, id),
        chapas_do(&referencia, id),
        "a fita da ponta muda as chapas: sem isso, a comparação não prova nada"
    );
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    assert_eq!(lateral_de(&c, id), [true, false]);
    assert_eq!(
        chapas_do(&c.projeto, id),
        chapas_do(&referencia, id),
        "as chapas do que fica são as de [true, false]"
    );
    // O novo é um balcão vazio com a lateral [false, true], no lugar dele.
    let novo = criados.moveis[1];
    let sozinho = criar(&mut c, ret(2200.0, 3200.0, 0.0, 870.0));
    com_fita_e_lateral(&mut c, sozinho, fita, [false, true]);
    assert_eq!(
        laterais_do(&c.projeto, novo),
        laterais_do(&c.projeto, sozinho),
        "as laterais do novo são as de um balcão vazio com [false, true]"
    );
    assert_eq!(
        chapas_do(&c.projeto, novo),
        chapas_do(&c.projeto, sozinho),
        "as chapas do novo são as de um balcão vazio com [false, true]"
    );
}

#[test]
fn com_altura_800_as_laterais_do_que_fica_tem_o_comprimento_de_um_movel_de_800() {
    // Sem lateral à vista e sem fita: o recálculo da altura é o que faz as laterais terem 800.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        altura: Some(800.0),
        ..Default::default()
    };
    let (criados, _) = dividir(&mut c, id, m, Canto::Esquerdo, 1);
    assert!(perto(visto(&c, id).altura, 800.0), "o que fica com 800");
    // Referência: um balcão de 800 de altura, à parte, sem lateral à vista.
    let referencia = criar(&mut c, ret(2200.0, 3200.0, 0.0, 800.0));
    assert!(
        perto(visto(&c, referencia).altura, 800.0),
        "a referência com 800"
    );
    assert_eq!(
        comprimentos_das_laterais(&c.projeto, id),
        comprimentos_das_laterais(&c.projeto, referencia),
        "o comprimento das laterais do que fica é o de um móvel de 800"
    );
    assert_eq!(criados.moveis.len(), 2);
}

#[test]
fn sem_lateral_a_vista_o_que_fica_nao_refaz_as_chapas_mesmo_com_numeracao_no_limite() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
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
    let chapas_antes = chapas_de(&c.projeto, id);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    assert_eq!(criados.moveis.len(), 2, "a criação dá certo");
    assert_eq!(
        chapas_de(&c.projeto, id),
        chapas_antes,
        "as chapas do que fica são as mesmas, ids inclusive"
    );
}

#[test]
fn sem_aviso_e_cada_ate_contam_a_diferenca_e_nao_o_total() {
    // Balcão de 2000 com divisória, largura 3000: a diferença é 1000, um módulo, e nada pede aviso.
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let o = oferta(&c, id, largura(3000.0), Canto::Esquerdo);
    assert_eq!((o.sem_aviso, o.cada_ate), (None, None));

    // Sala de 6075, balcão de 2000, largura 4000: a diferença é 2000, mínimo 1. Sem aviso: a porta de
    // 2 folhas aceita 2 × 600 = 1200 mm; a prateleira de MDF 18 mm aceita 1000 + 2 × 18 = 1036 mm; vale
    // o menor, 1036. Um módulo de 2000 não cabe; 2 de 1000 cabem: `Some(2)`.
    let mut c = sala(0.0, ComodoDe::Sala, 6075.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let o = oferta(&c, id, largura(4000.0), Canto::Esquerdo);
    assert_eq!(o.minimo, 1);
    assert_eq!(o.sem_aviso, Some(2));

    // Mesma sala, com refilo de 10 mm no material (área útil 2730 mm) e largura 4740: a diferença é
    // 2740. Um módulo só não cabe (2740 > 2730), e a chapa explica: cada módulo pode ter até 2730.
    let mut c = sala(0.0, ComodoDe::Sala, 6075.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    com_refilo(&mut c, id, 10.0);
    let o = oferta(&c, id, largura(4740.0), Canto::Esquerdo);
    assert_eq!(o.cada_ate, Some(2730.0));
}

#[test]
fn lateral_da_juncao_e_a_do_lado_certo_em_cada_canto() {
    // Esquerdo: a junção é a direita do móvel (lateral[1]). Direito: a esquerda (lateral[0]).
    for direito in [false, true] {
        for lateral in [[true, false], [false, true]] {
            let mut c = cena(0.0);
            let (id, canto) = if direito {
                let id = criar(&mut c, ret(1800.0, 3800.0, 0.0, 870.0));
                com_divisoria(&mut c, 2500.0);
                (id, Canto::Direito)
            } else {
                let id = balcao(&mut c);
                com_divisoria(&mut c, 1200.0);
                (id, Canto::Esquerdo)
            };
            com_laterais(&mut c, id, lateral);
            let o = oferta(&c, id, largura(3000.0), canto);
            let esperado = if direito { lateral[0] } else { lateral[1] };
            assert_eq!(
                o.ao_lado.map(|a| a.lateral_da_juncao),
                Some(esperado),
                "direito {direito} com a lateral {lateral:?}"
            );
        }
    }
}

#[test]
fn canto_direito_com_3_modulos_fica_em_800_1134_e_1467_com_as_laterais_certas() {
    let mut c = cena(0.0);
    let id = criar(&mut c, ret(1800.0, 3800.0, 0.0, 870.0));
    com_divisoria(&mut c, 2500.0);
    let fita = inserir_fita(&mut c);
    com_fita_e_lateral(&mut c, id, fita, [true, true]);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Direito, 3);
    assert_eq!(criados.moveis.len(), 4);
    assert_eq!(criados.moveis[3], id, "o que fica é o último");
    assert!(
        perto(visto(&c, id).distancia, 1800.0),
        "o que fica não sai do lugar"
    );
    let xs: Vec<f64> = criados.moveis[..3]
        .iter()
        .map(|m| visto(&c, *m).distancia)
        .collect();
    for (x, esperado) in xs.iter().zip([800.0, 1134.0, 1467.0]) {
        assert!(perto(*x, esperado), "um módulo em {esperado}, deu {x}");
    }
    let larguras: Vec<Medida> = criados.moveis[..3]
        .iter()
        .map(|m| largura_de(&c, *m))
        .collect();
    assert_eq!(larguras, [mm(334.0), mm(333.0), mm(333.0)]);
    let laterais: Vec<[bool; 2]> = criados.moveis.iter().map(|m| lateral_de(&c, *m)).collect();
    assert_eq!(
        laterais,
        [[true, false], [false, false], [false, false], [false, true]]
    );
}

#[test]
fn largura_com_centesimo_de_milimetro_o_que_fica_e_o_novo_somam_a_diferenca_sem_arredondar() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    c.projeto
        .transacao("caixa de 2000,04", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                if let Some(t) = m.receita.as_mut().and_then(|r| r.trechos.first_mut()) {
                    t.caixa.largura = mm(2000.04);
                }
            })?;
            Ok(())
        })
        .expect("a caixa");
    let previstas = oferta(&c, id, largura(3000.0), Canto::Esquerdo).larguras(1);
    let (criados, _) = dividir(&mut c, id, largura(3000.0), Canto::Esquerdo, 1);
    assert_eq!(
        largura_de(&c, id),
        mm(2000.04),
        "o que fica tem 2000,04 exatos"
    );
    assert_eq!(
        largura_de(&c, criados.moveis[1]),
        mm(999.96),
        "o novo tem 999,96"
    );
    assert_eq!(
        previstas,
        vec![999.96],
        "a oferta diz o mesmo que a criação"
    );
}

#[test]
fn desfazer_com_altura_800_e_lateral_recalculada_devolve_o_projeto_igual() {
    let mut c = cena(0.0);
    let id = balcao(&mut c);
    com_divisoria(&mut c, 1200.0);
    let fita = inserir_fita(&mut c);
    com_fita_e_lateral(&mut c, id, fita, [true, true]);
    let antes = c.projeto.clone();
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        altura: Some(800.0),
        ..Default::default()
    };
    let (criados, registro) = dividir(&mut c, id, m, Canto::Esquerdo, 1);
    assert!(perto(visto(&c, id).altura, 800.0), "o que fica com 800");
    assert_eq!(criados.moveis.len(), 2);
    c.projeto.aplicar(&registro.inverso()).expect("desfazer");
    assert!(c.projeto == antes, "desfazer devolve o projeto igual");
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

/// A planta de duas paredes em linha, como em `duas_paredes_em_linha...`, com o balcão de 200 a 1200
/// (com divisória), posto na parede `paredes[1]`. Devolve a planta e o balcão.
fn balcao_em_duas_paredes() -> (Planta, Id<Movel>) {
    let lado = LadoReferencia::Centro;
    let parede = |a: (f64, f64), b: (f64, f64)| {
        (
            PontoPlanta::novo(a.0, a.1),
            PontoPlanta::novo(b.0, b.1),
            lado,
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
    let movel = criado.movel;
    let f = face_da_planta(&p, 1000.0, -75.0);
    por_peca(
        &mut p.projeto,
        &f,
        &[[500.0, 300.0], [505.0, 700.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória");
    (p, movel)
}

/// A posição e a largura da caixa do móvel `id` no projeto `p`.
fn posicao_e_largura(p: &Projeto, id: Id<Movel>) -> ([f64; 3], Medida) {
    let m = p.obter(id).expect("o móvel");
    let largura = m
        .receita
        .as_ref()
        .and_then(|r| r.trechos.first())
        .map(|t| t.caixa.largura)
        .expect("a caixa");
    (m.posicao.translacao, largura)
}

#[test]
fn sem_distancia_digitada_o_que_fica_segue_com_a_parede_que_tinha() {
    let (mut p, movel) = balcao_em_duas_paredes();
    // O balcão está inteiro em `paredes[1]`: recalcular a parede daria a mesma. Por isso grava-se
    // a outra parede da mesma face (`paredes[0]`); se a parede for recalculada, o teste cai.
    let outra = p.paredes[0];
    p.projeto
        .transacao("outra parede", |tx| {
            tx.alterar(movel, |m: &mut Movel| m.encostado_em = Some(outra))?;
            Ok(())
        })
        .expect("a outra parede da mesma face");
    assert_eq!(
        p.projeto.obter(movel).expect("o balcão").encostado_em,
        Some(outra),
        "o balcão começa na parede de encosto"
    );
    let (pos_antes, _) = posicao_e_largura(&p.projeto, movel);
    let f = face_da_planta(&p, 1000.0, -75.0);
    dividir_movel(
        &mut p.projeto,
        &f,
        movel,
        &largura(3000.0),
        Canto::Esquerdo,
        2,
        &mut IdsAleatorios,
    )
    .expect("cria 2 módulos ao lado");
    let (pos, _) = posicao_e_largura(&p.projeto, movel);
    assert!(pos == pos_antes, "a posição do que fica não muda");
    assert_eq!(
        p.projeto.obter(movel).expect("o que fica").encostado_em,
        Some(outra),
        "sem distância digitada, o que fica segue com a parede que tinha"
    );
}

#[test]
fn distancia_digitada_igual_a_atual_com_fracao_nao_mexe_no_que_fica_nem_na_parede() {
    // A posição tem 0,0004 mm de fração; a distância digitada, 200, é igual à atual dentro da
    // tolerância: o que fica não muda nem um bit, nem a parede.
    let (mut p, movel) = balcao_em_duas_paredes();
    // Como no teste anterior, o balcão passa a estar em `paredes[0]`, a outra parede da mesma face.
    let outra = p.paredes[0];
    p.projeto
        .transacao("outra parede", |tx| {
            tx.alterar(movel, |m: &mut Movel| m.encostado_em = Some(outra))?;
            Ok(())
        })
        .expect("a outra parede da mesma face");
    p.projeto
        .transacao("deslocar", |tx| {
            tx.alterar(movel, |m: &mut Movel| m.posicao.translacao[0] += 0.0004)?;
            Ok(())
        })
        .expect("desloca o balcão");
    let (pos, _) = posicao_e_largura(&p.projeto, movel);
    let f = face_da_planta(&p, 1000.0, -75.0);
    let m = MudancaDoMovel {
        largura: Some(3000.0),
        distancia: Some(200.0),
        ..Default::default()
    };
    dividir_movel(
        &mut p.projeto,
        &f,
        movel,
        &m,
        Canto::Esquerdo,
        2,
        &mut IdsAleatorios,
    )
    .expect("cria 2 módulos ao lado");
    let (pos_depois, largura) = posicao_e_largura(&p.projeto, movel);
    assert!(
        pos_depois == pos,
        "a posição igual à digitada não muda um bit"
    );
    assert_eq!(largura, mm(1000.0), "o que fica tem 1000, como antes");
    assert_eq!(
        p.projeto.obter(movel).expect("o que fica").encostado_em,
        Some(outra),
        "a parede não muda"
    );
}
