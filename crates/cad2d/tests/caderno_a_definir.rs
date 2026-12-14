//! Caderno e campos "A DEFINIR" do perfil: o quadro de esquadrias escreve "A DEFINIR" no valor
//! marcado, e a marca entra nas pendências que ligam o selo "CONFERIR".

use cad2d::caderno::{
    OpcoesDoCaderno, TipoDePendencia, gerar, gerar_quadros_arquitetura, pendencias,
};
use modelo::{
    Abertura, Ambiente, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PE_DIREITO, Etiqueta, Fase,
    Forma2D, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto, TipoAbertura,
};

/// Um nível, um ambiente, uma parede e uma porta. `marcar_porta` põe a marca "A DEFINIR" na
/// altura da porta; `marcar_nivel` põe a marca no pé-direito do nível.
fn projeto(marcar_porta: bool, marcar_nivel: bool) -> Projeto {
    let mut p = Projeto::novo("Obra A DEFINIR");
    p.transacao("montar", |tx| {
        let marca_altura = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_ALTURA.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let marca_pe_direito = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_PE_DIREITO.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".to_owned(),
            elevacao: 0.0,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: if marcar_nivel {
                vec![marca_pe_direito]
            } else {
                Vec::new()
            },
        });
        let ambiente = tx.inserir(Ambiente {
            nome: "Estar".to_owned(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: Vec::new(),
            codigo: 0,
        });
        let parede = tx.inserir(Parede {
            ambiente,
            nivel: Some(nivel),
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Porta,
            posicao: 1000.0,
            largura: 800.0,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: None,
            fase: Fase::Existente,
            etiquetas: if marcar_porta {
                vec![marca_altura]
            } else {
                Vec::new()
            },
            detalhe: None,
        });
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Textos do quadro de esquadrias (e dos demais quadros) gerados para o projeto.
fn textos_dos_quadros(p: &Projeto) -> Vec<String> {
    gerar_quadros_arquitetura(p, (0.0, 0.0), 1.0)
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn altura_da_porta_do_perfil_aparece_a_definir_e_pede_conferencia() {
    let p = projeto(true, false);

    let textos = textos_dos_quadros(&p);
    assert!(
        textos.iter().any(|t| t == "80x A DEFINIR"),
        "quadro de esquadrias deve escrever A DEFINIR na altura: {textos:?}"
    );

    let pends = pendencias(&p);
    assert!(
        pends
            .iter()
            .any(|x| x.tipo == TipoDePendencia::ValorDoPerfil && x.campo == "altura"),
        "a altura marcada entra nas pendências: {pends:?}"
    );

    let plano = gerar(&p, &OpcoesDoCaderno::default());
    assert!(
        plano.tem_carimbo_conferir,
        "o selo CONFERIR liga com a marca"
    );
}

#[test]
fn pe_direito_do_nivel_do_perfil_pede_conferencia() {
    let p = projeto(false, true);
    let pends = pendencias(&p);
    assert!(
        pends
            .iter()
            .any(|x| x.tipo == TipoDePendencia::ValorDoPerfil && x.campo == "pe_direito"),
        "o pé-direito marcado entra nas pendências: {pends:?}"
    );
    assert!(gerar(&p, &OpcoesDoCaderno::default()).tem_carimbo_conferir);
}

#[test]
fn sem_marca_nao_ha_a_definir_nem_pendencia_de_perfil() {
    let p = projeto(false, false);
    let textos = textos_dos_quadros(&p);
    assert!(
        !textos.iter().any(|t| t.contains("A DEFINIR")),
        "sem marca, nada de A DEFINIR: {textos:?}"
    );
    assert!(
        !pendencias(&p)
            .iter()
            .any(|x| x.tipo == TipoDePendencia::ValorDoPerfil),
        "sem marca, nenhuma pendência de perfil"
    );
}
