//! As regras de quem entra na conta: remessa sem encaixe, sem índice, substituída, duas ativas,
//! projeto sem remessa, item sem móvel, móvel sem chapa, falta fazer e a mais. Dados inventados.

mod comum;

use comum::{Mundo, bloco_em_x, caixa, do_tipo, pose, tipos};
use modelo::{AlvoDaJustificativa, TipoDeDiferenca, Transformacao};
use ponte::{Aviso, Valores};

const COTA: f64 = 2800.0;
const ALTO: f64 = COTA + 700.0;

fn encaixe() -> Option<Transformacao> {
    Some(Transformacao::identidade())
}

#[test]
fn remessa_sem_encaixe_da_aviso_uma_vez_e_nao_mede() {
    let mut m = Mundo::novo(COTA);
    let m1 = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3560.0, 1000.0, 700.0));
    let m2 = m.movel("B", pose(0.0, 3600.0, 0.0), &caixa(3560.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco_em_x(0.0, 3600.0, COTA, ALTO),
            bloco_em_x(3600.0, 7200.0, COTA, ALTO),
        ],
        None,
        true,
        None,
    );
    m.item(&[(r, 0)], &[m1]);
    m.item(&[(r, 1)], &[m2]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.diferencas.is_empty(), "{:?}", tipos(&c));
    assert_eq!(c.avisos, vec![Aviso::SemEncaixe(r)]);
}

#[test]
fn remessa_sem_indice_da_aviso_e_nao_mede() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3560.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        false,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.diferencas.is_empty());
    assert_eq!(c.avisos, vec![Aviso::SemIndice(r)]);
}

#[test]
fn remessa_substituida_nao_conta_e_o_item_dela_vira_sem_bloco() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let velha = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    let nova = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        Some(velha),
    );
    let item = m.item(&[(velha, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    // Ordem do contrato: falta fazer antes de sem bloco.
    assert_eq!(
        tipos(&c),
        vec![TipoDeDiferenca::FaltaFazer, TipoDeDiferenca::SemBloco]
    );
    assert_eq!(c.diferencas[1].alvo, AlvoDaJustificativa::Item { item });
    assert_eq!(
        c.diferencas[0].alvo,
        AlvoDaJustificativa::Bloco {
            remessa: nova,
            bloco: 0
        }
    );
}

#[test]
fn duas_remessas_ativas_medem_cada_item_pelo_seu() {
    let mut m = Mundo::novo(COTA);
    let m1 = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let m2 = m.movel("B", pose(0.0, 5000.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let r1 = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    let r2 = m.remessa(
        &[bloco_em_x(5000.0, 8600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    m.item(&[(r1, 0)], &[m1]);
    m.item(&[(r2, 0)], &[m2]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.diferencas.is_empty(), "{:?}", tipos(&c));
    assert!(c.avisos.is_empty());
}

#[test]
fn projeto_sem_remessa_tem_lista_vazia_mesmo_com_movel() {
    let mut m = Mundo::novo(COTA);
    m.movel("Solto", pose(0.0, 0.0, 0.0), &caixa(600.0, 560.0, 700.0));
    let c = m.conferir(1.0).unwrap();
    assert!(c.diferencas.is_empty());
    assert!(c.avisos.is_empty());
}

#[test]
fn bloco_sem_movel_da_falta_fazer_no_item() {
    let mut m = Mundo::novo(COTA);
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    let item = m.item(&[(r, 0)], &[]);
    let c = m.conferir(1.0).unwrap();
    assert_eq!(tipos(&c), vec![TipoDeDiferenca::FaltaFazer]);
    assert_eq!(c.diferencas[0].alvo, AlvoDaJustificativa::Item { item });
}

#[test]
fn movel_sem_chapa_da_aviso_e_o_item_so_dele_nao_mede() {
    let mut m = Mundo::novo(COTA);
    let vazio = m.movel("Sem chapa", pose(0.0, 0.0, 0.0), &[]);
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    m.item(&[(r, 0)], &[vazio]);
    let c = m.conferir(1.0).unwrap();
    assert!(c.diferencas.is_empty(), "{:?}", tipos(&c));
    assert_eq!(c.avisos, vec![Aviso::MovelSemChapa(vazio)]);
}

#[test]
fn movel_fora_de_item_e_a_mais_quando_ha_remessa_ativa() {
    let mut m = Mundo::novo(COTA);
    let dentro = m.movel("Dentro", pose(0.0, 0.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let fora = m.movel("Fora", pose(0.0, 5000.0, 0.0), &caixa(600.0, 560.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    m.item(&[(r, 0)], &[dentro]);
    let c = m.conferir(1.0).unwrap();
    assert_eq!(tipos(&c), vec![TipoDeDiferenca::AMais]);
    assert_eq!(
        c.diferencas[0].alvo,
        AlvoDaJustificativa::Movel { movel: fora }
    );
}

#[test]
fn bloco_marcado_fora_de_item_da_falta_fazer_de_bloco() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let r = m.remessa(
        &[
            bloco_em_x(0.0, 3600.0, COTA, ALTO),
            bloco_em_x(4000.0, 5000.0, COTA, ALTO),
        ],
        encaixe(),
        true,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert_eq!(tipos(&c), vec![TipoDeDiferenca::FaltaFazer]);
    assert_eq!(
        c.diferencas[0].alvo,
        AlvoDaJustificativa::Bloco {
            remessa: r,
            bloco: 1
        }
    );
    assert_eq!(c.diferencas[0].valores, Valores::Vazio);
}

#[test]
fn item_com_bloco_e_movel_iguais_nao_da_diferenca() {
    let mut m = Mundo::novo(COTA);
    let movel = m.movel("A", pose(0.0, 0.0, 0.0), &caixa(3600.0, 1000.0, 700.0));
    let r = m.remessa(
        &[bloco_em_x(0.0, 3600.0, COTA, ALTO)],
        encaixe(),
        true,
        None,
    );
    m.item(&[(r, 0)], &[movel]);
    let c = m.conferir(1.0).unwrap();
    assert!(do_tipo(&c, TipoDeDiferenca::FaltaFazer).is_empty());
    assert!(c.diferencas.is_empty());
}
