//! `chapas::itens_usados` enxerga os itens de ferragem que a receita usa mesmo sem ferragem aplicada:
//! a dobradiça de ligação da porta de canto (`Frente::ligacao`) e a ferragem de canto do vão
//! (`Item::FerragemDeCanto`).

mod comum;

use comum::*;
use modelo::*;

/// A lista de itens do primeiro vão livre (sem divisão) da árvore do vão.
fn primeiro_vao_livre(vao: &mut Vao) -> Option<&mut Vec<Item>> {
    match &mut vao.conteudo {
        Conteudo::Livre(itens) => Some(itens),
        Conteudo::Dividido { partes, .. } => partes
            .iter_mut()
            .find_map(|parte| primeiro_vao_livre(&mut parte.vao)),
    }
}

#[test]
fn dobradica_de_ligacao_da_porta_de_canto_conta_como_item_usado() {
    let ligacao = id::<ItemFerragem>(0xF001);
    let mut r = exemplo_especificacao();
    r.trechos[0].frentes[0].tipo = TipoFrente::PortaDeCanto;
    r.trechos[0].frentes[0].ligacao = Some(ligacao);
    let p = projeto_com_itens(
        Some(r),
        vec![(
            ligacao,
            item("Dobradiça de ligação", RegraFuracao::dobradica_de_ligacao()),
        )],
    );
    let m = id::<Movel>(MOVEL);
    let movel = p.obter(m).expect("o móvel");
    assert!(
        p.ferragens_do_movel(m).next().is_none(),
        "sem ferragem aplicada"
    );
    let usados = chapas::itens_usados(&p, m, movel);
    assert!(usados.contains(&ligacao), "{usados:?}");
}

#[test]
fn ferragem_de_canto_do_vao_conta_como_item_usado() {
    let canto = id::<ItemFerragem>(0xF002);
    let mut r = exemplo_especificacao();
    // Um vão livre do exemplo (o das prateleiras) recebe a ferragem de canto, com o próximo nó.
    let no = r.proximo_no;
    r.proximo_no += 1;
    primeiro_vao_livre(&mut r.trechos[0].interior)
        .expect("um vão livre no exemplo")
        .push(Item::FerragemDeCanto { no, item: canto });
    let p = projeto_com_itens(
        Some(r),
        vec![(canto, item("Carrossel", RegraFuracao::carrossel()))],
    );
    let m = id::<Movel>(MOVEL);
    let movel = p.obter(m).expect("o móvel");
    assert!(
        p.ferragens_do_movel(m).next().is_none(),
        "sem ferragem aplicada"
    );
    let usados = chapas::itens_usados(&p, m, movel);
    assert!(usados.contains(&canto), "{usados:?}");
}
