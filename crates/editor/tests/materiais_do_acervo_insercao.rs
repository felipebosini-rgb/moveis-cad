//! Inserir um móvel cujo material (chapa) vem do acervo: a cópia que entra no projeto leva as imagens
//! (cor, relevo e rugosidade) como recursos, e o aviso aparece quando o acervo não está instalado.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use acervo::Acervos;
use catalogo::CatalogoDaEmpresa;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{AparenciaMaterial, Material, Medida, OrigemAcervo, RegraFuracao, TipoMaterial};

/// Pasta temporária apagada ao sair do teste.
struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Acervo mínimo: um material com cor, relevo e rugosidade (PNG de bytes quaisquer, que o pacote
/// confere pelo tamanho e pelo sha256, sem decodificar).
fn acervo_de_teste(nome: &str) -> (Pasta, Acervos) {
    let raiz =
        std::env::temp_dir().join(format!("axiordos-insercao-{}-{nome}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(raiz.join("materiais")).unwrap();
    fs::create_dir_all(raiz.join("LICENCAS")).unwrap();
    fs::write(
        raiz.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        raiz.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let arquivos = [
        ("materiais/Carv_cor.png", "cor", b"cor-carvalho".as_slice()),
        ("materiais/Carv_relevo.png", "relevo", b"relevo-carvalho"),
        (
            "materiais/Carv_rugosidade.png",
            "rugosidade",
            b"rugosidade-carvalho",
        ),
    ];
    let mut registros = Vec::new();
    for (caminho, papel, bytes) in arquivos {
        fs::write(raiz.join(caminho), bytes).unwrap();
        registros.push(serde_json::json!({
            "caminho": caminho,
            "papel": papel,
            "sha256": acervo::sha256_hex(bytes),
            "bytes": bytes.len(),
        }));
    }
    let manifesto = serde_json::json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [{
            "id": "ambientcg/Carv",
            "revisao": 1,
            "nome": "Carvalho de teste",
            "categoria": "madeira",
            "fonte": "ambientCG",
            "url": "https://ambientcg.com/view?id=Carv",
            "autor": "ambientCG",
            "licenca": "CC0-1.0",
            "obtido_em": "2026-12-05",
            "arquivos": registros,
            "tamanho_mm": [2750.0, 1850.0],
            "alterado": "sem alteração"
        }]
    });
    fs::write(
        raiz.join("acervo.json"),
        serde_json::to_vec(&manifesto).unwrap(),
    )
    .unwrap();
    let acervo = Acervos::abrir_um(&raiz).expect("abre o acervo de teste");
    (Pasta(raiz), acervo)
}

/// Chapa do catálogo com origem no acervo (18 mm, sem veio, como o resto do teste).
fn chapa_do_acervo(codigo: &str) -> Material {
    Material {
        nome: "Carvalho de teste".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: None,
        textura: None,
        aparencia: Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: "ambientcg/Carv".into(),
                revisao: 1,
                licenca: "CC0-1.0".into(),
            }),
            tamanho_mm: Some([2750.0, 1850.0]),
            ..AparenciaMaterial::default()
        }),
    }
}

fn chapa_simples(codigo: &str) -> Material {
    Material {
        aparencia: None,
        cor: Some([200, 200, 200]),
        ..chapa_do_acervo(codigo)
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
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

fn item(codigo: &str, regra: RegraFuracao) -> modelo::ItemFerragem {
    modelo::ItemFerragem {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
        forma: Default::default(),
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa_do_acervo("CARV"),
            chapa_simples("MDF-B06"),
            chapa_simples("MDF-B18"),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido() -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Balcao,
        nome: None,
        ambiente: None,
        material_caixa: "CARV".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-B18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

#[test]
fn inserir_movel_com_material_do_acervo_copia_as_imagens_para_o_projeto() {
    let (_pasta, acervo) = acervo_de_teste("com-acervo");
    let c = catalogo();
    let mut s = Sessao::nova();
    s.definir_acervo(Some(Arc::new(acervo)));

    let (_movel, resultado) = s
        .inserir_movel_com_medidas(&pedido(), &c, [None; 2])
        .expect("insere o móvel");
    assert!(
        resultado.avisos_do_acervo.is_empty(),
        "{:?}",
        resultado.avisos_do_acervo
    );
    // A caixa usa a chapa do acervo: a cópia tem textura e mapas, e as três imagens estão no projeto.
    let com_textura = s
        .projeto()
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == "CARV")
        .map(|(_, m)| m.clone())
        .expect("a cópia da chapa do acervo");
    assert!(com_textura.textura.is_some());
    let mapas = com_textura
        .aparencia
        .as_ref()
        .and_then(|a| a.mapas.clone())
        .expect("mapas");
    assert!(mapas.relevo.is_some() && mapas.rugosidade.is_some());
    assert_eq!(s.projeto().recursos().len(), 3);
    assert_eq!(s.imagens_dos_materiais().len(), 3);
    s.projeto().validar().expect("o projeto confere");
}

#[test]
fn inserir_movel_sem_acervo_instalado_avisa_e_nao_falha() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let (_movel, resultado) = s
        .inserir_movel_com_medidas(&pedido(), &c, [None; 2])
        .expect("o móvel entra mesmo sem o acervo");
    assert_eq!(
        resultado.avisos_do_acervo.len(),
        1,
        "{:?}",
        resultado.avisos_do_acervo
    );
    assert!(resultado.avisos_do_acervo[0].contains("acervo não está instalado"));
    assert_eq!(s.projeto().recursos().len(), 0);
    assert!(s.imagens_dos_materiais().is_empty());
    s.projeto().validar().expect("o projeto confere");
}
