//! O índice `Id` -> posição (`cad2d::indice`) e o redesenho em lote das cotas que o usa
//! (pendência M5 da revisão do PR 32).

mod comum;

use std::collections::HashSet;

use cad2d::cotas::{GanchosCotas, atualizar_cotas, nova_cota_linear};
use cad2d::documento::{
    Bloco, CotaExt, Documento2D, Entidade2D, Folha, Forma2D, Ganchos, Id, Insercao, Linha, Vetor3D,
    cota_por_id, cota_por_id_mut,
};
use cad2d::indice::{IndiceEntidades, ListaRef, Posicao, UsoDeBlocos};

use comum::{doc, gravar};

fn linha_em(x: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x, 0.0, 0.0),
        fim: Vetor3D::novo(x, 5.0, 0.0),
    }))
}

/// Modelo com 3 linhas, um bloco com 2 e uma folha com 2.
fn documento_pequeno() -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo = vec![linha_em(0.0), linha_em(1.0), linha_em(2.0)];
    let mut b = Bloco::novo("B");
    b.entidades = vec![linha_em(10.0), linha_em(11.0)];
    d.blocos.push(b);
    let mut f = Folha::nova("Layout1");
    f.entidades = vec![linha_em(20.0), linha_em(21.0)];
    d.folhas.push(f);
    d
}

#[test]
fn acha_cada_entidade_na_lista_e_no_indice_dela() {
    let d = documento_pequeno();
    let indice = IndiceEntidades::novo(&d);
    assert_eq!(indice.len(), 7);
    assert_eq!(indice.total_de_entidades(), 7);
    assert!(!indice.is_empty());
    assert!(indice.duplicadas().is_empty());
    for (k, e) in d.modelo.iter().enumerate() {
        assert_eq!(
            indice.posicao(e.id),
            Some(Posicao {
                lista: ListaRef::Modelo,
                indice: k
            })
        );
        assert_eq!(indice.entidade(&d, e.id), Some(e));
    }
    for (k, e) in d.blocos[0].entidades.iter().enumerate() {
        assert_eq!(
            indice.posicao(e.id),
            Some(Posicao {
                lista: ListaRef::Bloco(0),
                indice: k
            })
        );
    }
    for (k, e) in d.folhas[0].entidades.iter().enumerate() {
        assert_eq!(
            indice.posicao(e.id),
            Some(Posicao {
                lista: ListaRef::Folha(0),
                indice: k
            })
        );
    }
    assert!(indice.contem(d.modelo[0].id));
    assert!(!indice.contem(Id::novo()));
    assert_eq!(indice.posicao(Id::novo()), None);
    assert!(indice.confere(&d));
}

#[test]
fn a_iteracao_segue_a_ordem_de_listas_do_documento() {
    let d = documento_pequeno();
    let indice = IndiceEntidades::novo(&d);
    let esperado: Vec<Id<Entidade2D>> = d.listas().flatten().map(|e| e.id).collect();
    let veio: Vec<Id<Entidade2D>> = indice.iter().map(|(id, _)| id).collect();
    assert_eq!(veio, esperado);
    // Modelo, depois blocos, depois folhas (a mesma ordem de `Documento2D::listas`).
    let listas: Vec<ListaRef> = indice.iter().map(|(_, p)| p.lista).collect();
    assert_eq!(listas[0], ListaRef::Modelo);
    assert_eq!(listas[3], ListaRef::Bloco(0));
    assert_eq!(listas[5], ListaRef::Folha(0));
}

#[test]
fn documento_vazio_tem_indice_vazio() {
    let d = Documento2D::novo();
    let indice = IndiceEntidades::novo(&d);
    assert!(indice.is_empty());
    assert_eq!(indice.len(), 0);
    assert_eq!(indice.iter().count(), 0);
    assert!(indice.confere(&d));
}

#[test]
fn id_repetido_guarda_o_primeiro_e_expoe_a_repeticao_sem_panico() {
    let mut d = documento_pequeno();
    let id_do_modelo = d.modelo[1].id;
    // Repetições: uma no mesmo modelo, uma no bloco, uma na folha, e uma terceira do mesmo Id.
    d.modelo[2].id = id_do_modelo;
    d.blocos[0].entidades[0].id = id_do_modelo;
    d.folhas[0].entidades[1].id = id_do_modelo;
    let indice = IndiceEntidades::novo(&d);
    assert_eq!(indice.len(), 7 - 3);
    assert_eq!(indice.total_de_entidades(), 7);
    // A primeira na ordem de `listas()` é a do modelo, posição 1.
    let primeira = Posicao {
        lista: ListaRef::Modelo,
        indice: 1,
    };
    assert_eq!(indice.posicao(id_do_modelo), Some(primeira));
    assert_eq!(indice.entidade(&d, id_do_modelo), Some(&d.modelo[1]));
    let dup = indice.duplicadas();
    assert_eq!(dup.len(), 3);
    assert!(
        dup.iter()
            .all(|x| x.id == id_do_modelo && x.primeira == primeira)
    );
    let onde: HashSet<ListaRef> = dup.iter().map(|x| x.repetida.lista).collect();
    assert_eq!(
        onde,
        HashSet::from([ListaRef::Modelo, ListaRef::Bloco(0), ListaRef::Folha(0)])
    );
    // A busca linear acharia a mesma (a primeira).
    let achada = d
        .listas()
        .flatten()
        .find(|e| e.id == id_do_modelo)
        .map(|e| e as *const Entidade2D);
    assert_eq!(
        indice
            .entidade(&d, id_do_modelo)
            .map(|e| e as *const Entidade2D),
        achada
    );
}

#[test]
fn indice_velho_devolve_none_e_reconstruir_conserta() {
    let mut d = documento_pequeno();
    let segunda = d.modelo[1].id;
    let terceira = d.modelo[2].id;
    let mut indice = IndiceEntidades::novo(&d);
    // Tira a primeira linha do modelo: as outras mudam de índice.
    d.modelo.remove(0);
    assert!(!indice.confere(&d));
    assert!(indice.entidade(&d, segunda).is_none());
    assert!(indice.entidade(&d, terceira).is_none());
    // As outras listas continuam valendo.
    let da_folha = d.folhas[0].entidades[0].id;
    assert!(indice.entidade(&d, da_folha).is_some());
    indice.reconstruir(&d);
    assert!(indice.confere(&d));
    assert_eq!(indice.len(), 6);
    assert_eq!(indice.entidade(&d, segunda), Some(&d.modelo[0]));
    // Folha ou bloco que sumiu: a posição não existe mais e a busca não dá pânico.
    d.blocos.clear();
    let do_bloco_inexistente = IndiceEntidades::novo(&documento_pequeno());
    assert!(
        do_bloco_inexistente
            .iter()
            .filter(|(_, p)| matches!(p.lista, ListaRef::Bloco(_)))
            .all(|(id, _)| do_bloco_inexistente.entidade(&d, id).is_none())
    );
}

#[test]
fn entidade_mut_e_cota_mut_mudam_a_entidade_certa() {
    let mut d = Documento2D::novo();
    let a = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 10.0),
        0.0,
        "Standard",
    )
    .unwrap()
    .id;
    let b = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (200.0, 0.0),
        (50.0, 10.0),
        0.0,
        "Standard",
    )
    .unwrap()
    .id;
    let indice = IndiceEntidades::novo(&d);
    assert!(indice.cota(&d, a).is_some());
    assert_eq!(
        indice.cota(&d, b).map(|c| c.ponto14.x),
        Some(200.0),
        "a cota b"
    );
    indice.cota_mut(&mut d, b).unwrap().mudar_texto("XX");
    assert_eq!(cota_por_id(&d, b).unwrap().texto, "XX");
    assert_eq!(cota_por_id(&d, a).unwrap().texto, "");
    // Uma linha não é cota.
    d.modelo.push(linha_em(0.0));
    let id_da_linha = d.modelo.last().unwrap().id;
    let indice = IndiceEntidades::novo(&d);
    assert!(indice.cota(&d, id_da_linha).is_none());
    assert!(indice.entidade(&d, id_da_linha).is_some());
    assert!(indice.entidade_mut(&mut d, id_da_linha).is_some());
}

#[test]
fn indice_de_um_dxf_real_acha_todas_as_entidades() {
    for nome in [
        "autocad-2020-cad16-antes-r2018.dxf",
        "autocad-2020-cad17-r2018.dxf",
        "autocad-2020-cad20-r2018.dxf",
    ] {
        let d = doc(nome);
        let indice = IndiceEntidades::novo(&d);
        let total: usize = d.listas().map(<[Entidade2D]>::len).sum();
        assert_eq!(indice.total_de_entidades(), total, "{nome}");
        assert_eq!(indice.len() + indice.duplicadas().len(), total, "{nome}");
        assert!(indice.confere(&d), "{nome}");
        for lista in d.listas() {
            for e in lista {
                assert!(indice.contem(e.id), "{nome}");
            }
        }
    }
}

#[test]
fn uso_de_blocos_conta_cotas_e_insercoes_pelo_nome_sem_maiusculas() {
    let mut d = Documento2D::novo();
    let a = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 10.0),
        0.0,
        "Standard",
    )
    .unwrap()
    .id;
    let nome = cota_por_id(&d, a).unwrap().nome_bloco.clone();
    let mut uso = UsoDeBlocos::novo(&d);
    assert_eq!(uso.usos(&nome), 1);
    assert!(uso.exclusivo(&nome));
    assert!(!uso.exclusivo("PORTA"), "só os blocos *D contam");
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: nome.to_lowercase(),
        ..Insercao::default()
    })));
    let uso2 = UsoDeBlocos::novo(&d);
    assert_eq!(uso2.usos(&nome), 2);
    assert!(!uso2.exclusivo(&nome));
    // Somar e tirar na mão, sem passar de zero.
    uso.somar(&nome);
    assert_eq!(uso.usos(&nome), 2);
    uso.tirar(&nome);
    uso.tirar(&nome);
    uso.tirar(&nome);
    assert_eq!(uso.usos(&nome), 0);
}

// ---------------------------------------------------------------------------------------
// O redesenho em lote dá o que o redesenho de uma cota de cada vez dá
// ---------------------------------------------------------------------------------------

/// O que `atualizar_cotas` fazia antes do índice: tira a marca e redesenha uma cota de cada vez
/// pelos ganchos (busca linear).
fn referencia_uma_de_cada_vez(d: &mut Documento2D) -> (usize, Vec<String>) {
    let ganchos = GanchosCotas::novo();
    let fila: Vec<Id<Entidade2D>> = d
        .listas()
        .flatten()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.desatualizada => Some(e.id),
            _ => None,
        })
        .collect();
    let mut refeitas = 0;
    let mut avisos: Vec<String> = Vec::new();
    for id in fila {
        cota_por_id_mut(d, id).unwrap().desatualizada = false;
        let r = ganchos.redesenhar_cota_avisando(d, id);
        for a in r.avisos {
            if !avisos.contains(&a) {
                avisos.push(a);
            }
        }
        if r.feito {
            refeitas += 1;
        }
    }
    (refeitas, avisos)
}

fn cota_nova(d: &mut Documento2D, x2: f64) -> Id<Entidade2D> {
    nova_cota_linear(d, (0.0, 0.0), (x2, 0.0), (50.0, 10.0), 0.0, "Standard")
        .unwrap()
        .id
}

fn marcar(d: &mut Documento2D, id: Id<Entidade2D>, x2: f64) {
    assert!(
        cota_por_id_mut(d, id)
            .unwrap()
            .mudar_ponto(14, Vetor3D::novo(x2, 0.0, 0.0))
    );
}

/// Faz o mesmo nos dois e confere que o documento gravado, as cotas refeitas e os avisos são
/// iguais (os `Id` das entidades novas dos blocos são sorteados, por isso a comparação é pelo
/// DXF gravado).
fn conferir_igual(d: &Documento2D) -> cad2d::documento::AtualizacaoDeCotas {
    let mut lote = d.clone();
    let mut um_a_um = d.clone();
    let r = atualizar_cotas(&mut lote);
    let (refeitas, avisos) = referencia_uma_de_cada_vez(&mut um_a_um);
    assert_eq!(r.refeitas, refeitas, "cotas refeitas");
    assert_eq!(r.avisos, avisos, "avisos");
    assert_eq!(gravar(&lote), gravar(&um_a_um), "DXF gravado");
    assert_eq!(lote.blocos.len(), um_a_um.blocos.len());
    let nomes =
        |d: &Documento2D| -> Vec<String> { d.blocos.iter().map(|b| b.nome.clone()).collect() };
    assert_eq!(nomes(&lote), nomes(&um_a_um));
    // Nenhuma ficou marcada.
    for e in lote.listas().flatten() {
        if let Forma2D::Cota(c) = &e.forma {
            assert!(!c.desatualizada);
        }
    }
    r
}

#[test]
fn lote_igual_ao_uma_a_uma_cotas_independentes() {
    let mut d = Documento2D::novo();
    let ids: Vec<_> = (1..=12)
        .map(|k| cota_nova(&mut d, 100.0 * f64::from(k)))
        .collect();
    for (k, id) in ids.iter().enumerate() {
        marcar(&mut d, *id, 37.0 + 11.0 * k as f64);
    }
    conferir_igual(&d);
}

#[test]
fn lote_igual_ao_uma_a_uma_com_bloco_dividido() {
    let mut d = Documento2D::novo();
    let a = cota_nova(&mut d, 100.0);
    let b = cota_nova(&mut d, 100.0);
    let c = cota_nova(&mut d, 100.0);
    // As três apontam o `*D` da primeira (os blocos das outras duas ficam órfãos).
    let compartilhado = cota_por_id(&d, a).unwrap().nome_bloco.clone();
    for id in [b, c] {
        cota_por_id_mut(&mut d, id).unwrap().nome_bloco = compartilhado.clone();
    }
    for (k, id) in [a, b, c].iter().enumerate() {
        marcar(&mut d, *id, 300.0 + 10.0 * k as f64);
    }
    let r = conferir_igual(&d);
    assert_eq!(r.refeitas, 3);
    assert!(
        r.avisos
            .iter()
            .any(|a| a.contains("ganhou o bloco próprio")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn lote_igual_ao_uma_a_uma_com_insercao_e_bloco_de_usuario() {
    let mut d = Documento2D::novo();
    let a = cota_nova(&mut d, 100.0);
    let b = cota_nova(&mut d, 150.0);
    let c = cota_nova(&mut d, 180.0);
    // `a`: o `*D` dela também é inserido por um bloco de usuário. `b`: aponta um bloco de
    // usuário. `c`: sem bloco nenhum.
    let nome_a = cota_por_id(&d, a).unwrap().nome_bloco.clone();
    let mut quadro = Bloco::novo("QUADRO");
    quadro
        .entidades
        .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: nome_a,
            ..Insercao::default()
        })));
    d.blocos.push(quadro);
    d.blocos.push(Bloco::novo("PORTA"));
    cota_por_id_mut(&mut d, b).unwrap().nome_bloco = "porta".into();
    cota_por_id_mut(&mut d, c).unwrap().nome_bloco = String::new();
    for (k, id) in [a, b, c].iter().enumerate() {
        marcar(&mut d, *id, 400.0 + 10.0 * k as f64);
    }
    let r = conferir_igual(&d);
    assert_eq!(r.refeitas, 3);
    assert!(
        r.avisos
            .iter()
            .any(|a| a.contains("ganhou o bloco próprio")),
        "{:?}",
        r.avisos
    );
}

#[test]
fn lote_igual_ao_uma_a_uma_com_cotas_em_folha_e_em_bloco() {
    let mut d = Documento2D::novo();
    let a = cota_nova(&mut d, 100.0);
    let b = cota_nova(&mut d, 120.0);
    let c = cota_nova(&mut d, 140.0);
    // `b` vai para uma folha e `c` para um bloco de usuário.
    let pos = d.modelo.iter().position(|e| e.id == b).unwrap();
    let eb = d.modelo.remove(pos);
    let mut f = Folha::nova("Layout1");
    f.entidades.push(eb);
    d.folhas.push(f);
    let pos = d.modelo.iter().position(|e| e.id == c).unwrap();
    let ec = d.modelo.remove(pos);
    let mut b_usuario = Bloco::novo("COTAS");
    b_usuario.entidades.push(ec);
    d.blocos.push(b_usuario);
    for (k, id) in [a, b, c].iter().enumerate() {
        marcar(&mut d, *id, 500.0 + 10.0 * k as f64);
    }
    conferir_igual(&d);
}

#[test]
fn lote_de_uma_cota_e_sem_cotas_desatualizadas_nao_muda_nada() {
    let mut d = Documento2D::novo();
    let a = cota_nova(&mut d, 100.0);
    let antes = gravar(&d);
    let r = atualizar_cotas(&mut d);
    assert_eq!((r.refeitas, r.avisos.len()), (0, 0));
    assert_eq!(gravar(&d), antes);
    marcar(&mut d, a, 250.0);
    assert_eq!(conferir_igual(&d).refeitas, 1);
}

#[test]
fn lote_com_id_de_cota_repetido_nao_da_panico() {
    let mut d = Documento2D::novo();
    let a = cota_nova(&mut d, 100.0);
    let b = cota_nova(&mut d, 120.0);
    // A segunda cota ganha o `Id` da primeira.
    let pos_b = d.modelo.iter().position(|e| e.id == b).unwrap();
    d.modelo[pos_b].id = a;
    for e in &mut d.modelo {
        if let Forma2D::Cota(c) = &mut e.forma {
            c.mudar_texto("R");
        }
    }
    let r = atualizar_cotas(&mut d);
    assert!(r.refeitas >= 1);
}
