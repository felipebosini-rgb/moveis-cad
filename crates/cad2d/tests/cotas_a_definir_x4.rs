//! X4: cortes e elevações escrevem "A DEFINIR" nas cotas de altura, peitoril e pé-direito cujo valor
//! ainda veio do padrão do escritório (marca na parede, na abertura ou no ambiente).

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte, gerar_elevacao};
use modelo::{
    Abertura, Ambiente, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PE_DIREITO,
    ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede,
    PontoPlanta, Projeto, TipoAbertura,
};

/// Um nível, um ambiente, uma parede de 4000 mm e uma porta. Cada marca liga o campo a "A DEFINIR".
fn projeto(
    marca_parede: bool,
    marca_peitoril: bool,
    marca_pe_direito: bool,
) -> (Projeto, Id<Parede>, Id<Ambiente>) {
    let mut p = Projeto::novo("Cotas A DEFINIR");
    let mut parede_id = None;
    let mut ambiente_id = None;
    p.transacao("montar", |tx| {
        let altura = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_ALTURA.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let peitoril = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_PEITORIL.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let pe = tx.inserir(Etiqueta {
            nome: ETIQUETA_A_DEFINIR_PE_DIREITO.to_owned(),
            cor: [230, 126, 34],
            visivel: false,
        });
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".to_owned(),
            elevacao: 0.0,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: Vec::new(),
        });
        let ambiente = tx.inserir(Ambiente {
            nome: "Estar".to_owned(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: if marca_pe_direito {
                vec![pe]
            } else {
                Vec::new()
            },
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
            etiquetas: if marca_parede {
                vec![altura]
            } else {
                Vec::new()
            },
        });
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Janela,
            posicao: 1000.0,
            largura: 1200.0,
            altura: 1100.0,
            peitoril: 900.0,
            sentido: None,
            fase: Fase::Existente,
            etiquetas: if marca_peitoril {
                vec![peitoril]
            } else {
                Vec::new()
            },
            detalhe: None,
        });
        parede_id = Some(parede);
        ambiente_id = Some(ambiente);
        Ok(())
    })
    .expect("montar o projeto de teste");
    (
        p,
        parede_id.expect("parede"),
        ambiente_id.expect("ambiente"),
    )
}

/// Textos das cotas da vista, na ordem em que saem.
fn textos_das_cotas(doc: &modelo::Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.texto.clone()),
            _ => None,
        })
        .collect()
}

fn params() -> ParametrosVista {
    ParametrosVista {
        cotas: true,
        ..ParametrosVista::default()
    }
}

#[test]
fn elevacao_escreve_a_definir_na_altura_da_parede_e_do_peitoril() {
    let (p, parede, _) = projeto(true, true, false);
    let vista = gerar_elevacao(&p, parede, Olhar::ParaEsquerda, &params());
    let textos = textos_das_cotas(&vista.documento);
    assert!(
        textos.iter().filter(|t| t.as_str() == "A DEFINIR").count() >= 2,
        "{textos:?}"
    );
}

#[test]
fn elevacao_sem_marca_mostra_a_medida() {
    let (p, parede, _) = projeto(false, false, false);
    let vista = gerar_elevacao(&p, parede, Olhar::ParaEsquerda, &params());
    let textos = textos_das_cotas(&vista.documento);
    assert!(
        !textos.iter().any(|t| t.contains("A DEFINIR")),
        "{textos:?}"
    );
}

#[test]
fn corte_escreve_a_definir_no_pe_direito_do_ambiente_marcado() {
    let (p, _, ambiente) = projeto(false, false, true);
    let corte = gerar_corte(
        &p,
        Escopo::Ambiente(ambiente),
        PontoPlanta::novo(0.0, 500.0),
        PontoPlanta::novo(4000.0, 500.0),
        Olhar::ParaEsquerda,
        &params(),
    );
    let textos = textos_das_cotas(&corte.documento);
    assert!(
        textos.iter().any(|t| t.as_str() == "A DEFINIR"),
        "{textos:?}"
    );
}
