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
    // R10: a coluna MATERIAL escreve "A DEFINIR" quando a esquadria não tem material (é o pedido).
    // Sem marca de perfil, é só isso: um "A DEFINIR" por linha de esquadria, e em mais nenhum lugar.
    let inicio = textos
        .iter()
        .position(|t| t == "MATERIAL")
        .expect("quadro de esquadrias")
        + 1;
    let fim = textos
        .iter()
        .position(|t| t == "QUADRO DE ACABAMENTOS")
        .unwrap_or(textos.len());
    let linhas = (fim - inicio) / 8;
    let a_definir = textos.iter().filter(|t| *t == "A DEFINIR").count();
    assert_eq!(
        a_definir, linhas,
        "sem marca, o único A DEFINIR é o do material de cada esquadria: {textos:?}"
    );
    assert!(
        !pendencias(&p)
            .iter()
            .any(|x| x.tipo == TipoDePendencia::ValorDoPerfil),
        "sem marca, nenhuma pendência de perfil"
    );
}

/// B8: a cota do nível marcada "A DEFINIR" entra nas pendências, e o símbolo de nível sai com
/// "A DEFINIR" em vez de um número que não veio de dado nenhum.
#[test]
fn b8_cota_do_nivel_a_definir_e_pendencia_e_sai_no_simbolo() {
    use cad2d::caderno::cotar_planta_arquitetura;
    use modelo::{Comodo, ETIQUETA_A_DEFINIR_COTA, Forma2D as F, Id, PontoPlanta as P};
    let mut p = Projeto::novo("B8 cota");
    let mut nivel_id: Option<Id<Nivel>> = None;
    p.transacao("montar", |tx| {
        let cota = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_COTA.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let nivel = tx.inserir(Nivel {
            nome: "Pavimento 2".to_owned(),
            elevacao: 2800.0,
            pe_direito: 2700.0,
            ordem: 1,
            etiquetas: vec![cota],
        });
        let ambiente = tx.inserir(Ambiente {
            nome: "Estar".to_owned(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: Vec::new(),
            codigo: 0,
        });
        tx.inserir(Comodo {
            nome: "Sala".to_owned(),
            nivel,
            ambiente: Some(ambiente),
            contorno: vec![
                P::novo(0.0, 0.0),
                P::novo(4000.0, 0.0),
                P::novo(4000.0, 3000.0),
                P::novo(0.0, 3000.0),
            ],
            pe_direito: None,
            etiquetas: Vec::new(),
        });
        nivel_id = Some(nivel);
        Ok(())
    })
    .expect("montar");
    let nivel = nivel_id.expect("nível");

    let pends = pendencias(&p);
    assert!(
        pends.iter().any(|x| x.campo == "cota"),
        "a cota marcada entra nas pendências: {pends:?}"
    );

    let doc = cotar_planta_arquitetura(&p, Some(nivel), 50.0);
    let textos: Vec<String> = doc
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            F::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|t| t.ends_with("A DEFINIR)")),
        "o símbolo de nível sai com A DEFINIR: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t.contains("+2,80")),
        "o número inventado não aparece: {textos:?}"
    );
}

/// B8: o nível de chegada e o patamar de uma escada marcados "A DEFINIR" entram nas pendências.
#[test]
fn b8_nivel_e_patamar_da_escada_a_definir_sao_pendencia() {
    use modelo::{
        CaminhoDaEscada, ETIQUETA_A_DEFINIR_NIVEL, ETIQUETA_A_DEFINIR_PATAMAR, Escada,
        PontoPlanta as P, TipoDeEscada,
    };
    let mut p = Projeto::novo("B8 escada");
    p.transacao("montar", |tx| {
        let marca_nivel = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_NIVEL.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let marca_patamar = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_PATAMAR.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let terreo = tx.inserir(Nivel {
            nome: "Térreo".to_owned(),
            elevacao: 0.0,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: Vec::new(),
        });
        let superior = tx.inserir(Nivel {
            nome: "Superior".to_owned(),
            elevacao: 2700.0,
            pe_direito: 2700.0,
            ordem: 1,
            etiquetas: Vec::new(),
        });
        tx.inserir(Escada {
            nivel_saida: terreo,
            nivel_chegada: superior,
            caminho: CaminhoDaEscada::EmL {
                inicio: P::novo(0.0, 0.0),
                canto: P::novo(2000.0, 0.0),
                fim: P::novo(2000.0, 2000.0),
                patamar: 1000.0,
            },
            largura: 1000.0,
            degraus: 12,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![marca_nivel, marca_patamar],
        });
        Ok(())
    })
    .expect("montar");
    let pends = pendencias(&p);
    assert!(pends.iter().any(|x| x.campo == "nivel"), "{pends:?}");
    assert!(pends.iter().any(|x| x.campo == "patamar"), "{pends:?}");
}

/// N3: a fachada escreve "A DEFINIR" no lugar da cota marcada, como a planta; não um número do perfil.
#[test]
fn n3_fachada_escreve_a_definir_no_nivel_de_cota_marcada() {
    use cad2d::vistas::{ParametrosVista, gerar_fachada};
    use modelo::{DirecaoCardeal, ETIQUETA_A_DEFINIR_COTA};
    let mut p = Projeto::novo("N3 fachada");
    p.transacao("montar", |tx| {
        let cota = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_COTA.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let nivel = tx.inserir(Nivel {
            nome: "Pavimento 2".to_owned(),
            elevacao: 2800.0,
            pe_direito: 2800.0,
            ordem: 1,
            etiquetas: vec![cota],
        });
        let ambiente = tx.inserir(Ambiente {
            nome: "Estar".to_owned(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: Vec::new(),
            codigo: 0,
        });
        tx.inserir(Parede {
            ambiente,
            nivel: Some(nivel),
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(4000.0, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        });
        Ok(())
    })
    .expect("montar");
    let fachada = gerar_fachada(&p, DirecaoCardeal::Norte, &ParametrosVista::default());
    let textos: Vec<String> = fachada
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|t| t == "Pavimento 2 (A DEFINIR)"),
        "a fachada escreve A DEFINIR para a cota marcada: {textos:?}"
    );
    assert!(
        !textos.iter().any(|t| t.contains("+2,80")),
        "o número do perfil não aparece na fachada: {textos:?}"
    );
}
