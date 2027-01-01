//! A referência do arquiteto não entra na planta: o contorno de quarentena dela (o bloco que deu erro)
//! não aparece, e o desenho sai igual ao do projeto sem ela. O bloco de decoração comum em quarentena
//! continua desenhado, como controle.
//!
//! A referência é inserida num clone do projeto, então os ids são os mesmos e a planta sai igual.

use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta};
use modelo::{
    Ambiente, ArquivoRecebido, Id, ObjetoMalha, Projeto, Quarentena, Recurso, Remessa,
    Transformacao, Vetor3D,
};

/// Um projeto com um ambiente e uma decoração comum em quarentena (o controle).
fn projeto_com_decoracao_em_quarentena() -> (Projeto, Id<Ambiente>) {
    let mut p = Projeto::novo("Planta da referência");
    let amb = p
        .transacao("ambiente e decoração em quarentena", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec = tx.inserir(Recurso {
                hash: "1111111111111111".into(),
                extensao: "glb".into(),
                nome_original: "decoracao.glb".into(),
            });
            tx.inserir(malha(
                "Decoração em quarentena",
                amb,
                rec,
                Transformacao::translacao(1000.0, 2000.0, 0.0),
                true,
            ));
            Ok(amb)
        })
        .unwrap()
        .0;
    (p, amb)
}

/// Um clone com a referência do arquiteto na mesma sala, em quarentena, e a remessa que a aponta.
fn com_referencia(base: &Projeto, amb: Id<Ambiente>) -> Projeto {
    let mut p = base.clone();
    p.transacao("referência do arquiteto", |tx| {
        let rec = tx.inserir(Recurso {
            hash: "2222222222222222".into(),
            extensao: "glb".into(),
            nome_original: "arquiteto.glb".into(),
        });
        let indice = tx.inserir(Recurso {
            hash: "3333333333333333".into(),
            extensao: "json".into(),
            nome_original: "indice-de-blocos.json".into(),
        });
        let malha_ref = tx.inserir(malha(
            "Referência do arquiteto",
            amb,
            rec,
            Transformacao::translacao(3000.0, 500.0, 0.0),
            true,
        ));
        tx.inserir(Remessa {
            arquivo: ArquivoRecebido {
                nome: "arquiteto.obj".into(),
                tamanho: 120,
                sha256: "a".repeat(64),
            },
            data: "2026-12-30".into(),
            de_quem: "Escritório Exemplo".into(),
            observacao: String::new(),
            substitui: None,
            malha: Some(malha_ref),
            deslocamento: Vetor3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            encaixe: None,
            travada: false,
            indice,
            quantidade_de_blocos: 1,
            blocos_da_marcenaria: vec![0],
        });
        Ok(())
    })
    .unwrap();
    p
}

fn malha(
    nome: &str,
    ambiente: Id<Ambiente>,
    recurso: Id<Recurso>,
    posicao: Transformacao,
    em_quarentena: bool,
) -> ObjetoMalha {
    ObjetoMalha {
        credito: None,
        parametrico: None,
        ambiente,
        recurso,
        nome: nome.into(),
        posicao,
        dicas: None,
        etiquetas: vec![],
        partes_ocultas: vec![],
        mm_por_unidade: None,
        impressoes_das_partes: vec![],
        quarentena: em_quarentena.then(|| Quarentena {
            codigos: vec!["B01".into()],
        }),
        partes_em_quarentena: vec![],
        impressoes_das_partes_em_quarentena: vec![],
        liberado_pela_pessoa: false,
        recurso_original: None,
        arquivo_original: None,
        laudo: None,
    }
}

/// Quantas entidades de quarentena a planta do ambiente tem.
fn entidades_de_quarentena(p: &Projeto, amb: Id<Ambiente>) -> usize {
    let vista = gerar_planta(p, Escopo::Ambiente(amb), &ParametrosVista::default());
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUARENTENA)
        .count()
}

#[test]
fn quarentena_da_referencia_nao_aparece_na_planta_e_o_controle_continua() {
    let (base, amb) = projeto_com_decoracao_em_quarentena();
    let com_ref = com_referencia(&base, amb);
    assert_eq!(
        entidades_de_quarentena(&base, amb),
        1,
        "controle: a decoração comum em quarentena é desenhada"
    );
    assert_eq!(
        entidades_de_quarentena(&com_ref, amb),
        1,
        "a referência do arquiteto em quarentena não é desenhada"
    );
}

#[test]
fn quarentena_planta_com_referencia_sai_igual_byte_a_byte() {
    let (base, amb) = projeto_com_decoracao_em_quarentena();
    let com_ref = com_referencia(&base, amb);
    let params = ParametrosVista::default();
    let vista_base = gerar_planta(&base, Escopo::Ambiente(amb), &params);
    let vista_ref = gerar_planta(&com_ref, Escopo::Ambiente(amb), &params);
    assert_eq!(
        format!("{:?}", vista_base.documento),
        format!("{:?}", vista_ref.documento),
        "a planta não muda por causa da referência"
    );
}
