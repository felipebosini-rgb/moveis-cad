use super::*;
use modelo::{
    Ambiente, BancadaVisual, Fitas, Medida, Movel, Nivel, Origem, Papel, TipoMaterial, Veio,
};

/// Um móvel com chapa e bancada, num ambiente do nível `elevacao_da_sala` (e um térreo no zero).
fn projeto_com_movel(elevacao_da_sala: f64) -> Projeto {
    let mm = |v: i32| Medida::de_decimos(v * 10);
    let mut projeto = Projeto::novo("Teste");
    projeto
        .transacao("Montar", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF".into(),
                codigo: "MDF".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(0),
                },
                cor: Some([200, 160, 110]),
                textura: None,
                aparencia: None,
            });
            tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let nivel_da_sala = tx.inserir(Nivel {
                nome: "Piso 1".into(),
                elevacao: elevacao_da_sala,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel_da_sala),
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Balcão".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: Some(BancadaVisual {
                    material,
                    espessura_mm: 40.0,
                    avanco_frontal_mm: 0.0,
                }),
            });
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(800),
                largura: mm(500),
                espessura: mm(18),
                material,
                veio: Veio::Indiferente,
                fitas: Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("montar");
    projeto
}

/// A cena de um móvel com chapa, bancada, ferragem (caixa) e ferragem desenhada, como a
/// janela da obra monta.
fn cena_do_movel(elevacao_da_sala: f64) -> CenaVista {
    let projeto = projeto_com_movel(elevacao_da_sala);
    let movel = projeto
        .moveis()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("móvel");
    let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    cena.acrescentar_ferragens(
        &projeto,
        &[FerragemNaCena {
            movel,
            no: 1,
            local: Transformacao::translacao(100.0, 50.0, 20.0),
            tamanho: [30.0, 20.0, 40.0],
        }],
    );
    cena.acrescentar_ferragens_desenhadas(
        &projeto,
        &[FerragemDesenhadaNaCena {
            movel,
            ferragem: Id::novo(),
            portadora: None,
            nome: "Puxador".into(),
            triangulos: vec![[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]],
        }],
    );
    cena
}

fn objeto_de(cena: &CenaVista, nome: &str) -> Caixa3 {
    let achados: Vec<&ObjetoVista> = cena.objetos.iter().filter(|o| o.nome == nome).collect();
    assert_eq!(achados.len(), 1, "um objeto chamado {nome:?}");
    achados[0].caixa
}

#[test]
fn base_da_chapa_no_nivel_elevado_fica_na_cota_do_piso() {
    let cena = cena_do_movel(2800.0);
    let chapa = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
        .expect("chapa na cena");
    assert!(
        (chapa.caixa.min[2] - 2800.0).abs() < 1e-6,
        "{:?}",
        chapa.caixa
    );
}

#[test]
fn cada_peca_do_movel_sobe_a_cota_do_piso_e_nao_muda_em_planta() {
    let terreo = cena_do_movel(0.0);
    let elevado = cena_do_movel(2800.0);
    assert_eq!(terreo.objetos.len(), elevado.objetos.len());
    let nomes: Vec<&str> = terreo.objetos.iter().map(|o| o.nome.as_str()).collect();
    for nome in &nomes {
        let a = objeto_de(&terreo, nome);
        let b = objeto_de(&elevado, nome);
        for k in 0..2 {
            assert!((a.min[k] - b.min[k]).abs() < 1e-6, "{nome}: min[{k}]");
            assert!((a.max[k] - b.max[k]).abs() < 1e-6, "{nome}: max[{k}]");
        }
        assert!(
            (b.min[2] - a.min[2] - 2800.0).abs() < 1e-6,
            "{nome}: base {b:?}"
        );
        assert!(
            (b.max[2] - a.max[2] - 2800.0).abs() < 1e-6,
            "{nome}: topo {b:?}"
        );
    }
    // Chapa, bancada, ferragem e ferragem desenhada: as quatro peças estão lá.
    let refs: Vec<&ReferenciaObjeto> = terreo.objetos.iter().map(|o| &o.referencia).collect();
    assert!(
        refs.iter()
            .any(|r| matches!(r, ReferenciaObjeto::Chapa { .. }))
    );
    assert!(
        refs.iter()
            .any(|r| matches!(r, ReferenciaObjeto::Bancada { .. }))
    );
    assert!(
        refs.iter()
            .any(|r| matches!(r, ReferenciaObjeto::Ferragem { .. }))
    );
    assert!(
        refs.iter()
            .any(|r| matches!(r, ReferenciaObjeto::FerragemDesenhada { .. }))
    );
}
