//! Modelo livre na cena: o objeto entra com a malha que o editor passou, na posição dele na obra (com a
//! cota do piso do ambiente), com o papel de chapa (trava forma e material) e as aparências dele.

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{
    Ambiente, AparenciaMaterial, Fase, GeometriaLivre, Id, Material, Medida, Nivel, ObjetoLivre,
    PerfilPilar, Pilar, PontoPlanta, Projeto, Recurso, TipoMaterial, Transformacao,
};
use vista3d::cena::{
    Aparencia, CenaVista, CenasImportadas, ChavesDasTexturas, ImagensDoCatalogo,
    MalhaDoModeloLivre, MalhaMundo, MalhasDoModeloLivre, ObjetoVista, ReferenciaObjeto, TipoIa,
};

/// Projeto com um ambiente num nível de cota `cota` mm e um objeto de modelo livre nele.
fn projeto_com_modelo(cota: f64, posicao: [f64; 3]) -> (Projeto, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("Modelo livre");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Piso".into(),
                elevacao: cota,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    let (ambiente, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            }))
        })
        .expect("ambiente");
    let (id, _) = p
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Tampo".into(),
                posicao: Transformacao {
                    translacao: posicao,
                    ..Transformacao::identidade()
                },
                geometria: GeometriaLivre::vazia(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (p, id)
}

/// Um triângulo de 600 mm no plano XY, com uma aparência de madeira (índice 1 da malha).
fn malha_de_um_triangulo() -> MalhaDoModeloLivre {
    MalhaDoModeloLivre {
        malha: MalhaMundo {
            posicoes: vec![[0.0, 0.0, 0.0], [600.0, 0.0, 0.0], [0.0, 600.0, 0.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[200, 100, 50, 255]],
            aparencias: vec![1],
            uvs: Vec::new(),
            arestas: vec![[0, 1]],
        },
        aparencias: vec![Aparencia::opaca("Madeira", [200, 100, 50], 0.5, 0.0)],
        do_projeto: Vec::new(),
        soltas: Vec::new(),
    }
}

fn mapa(id: Id<ObjetoLivre>) -> MalhasDoModeloLivre {
    BTreeMap::from([(id, Arc::new(malha_de_um_triangulo()))])
}

#[test]
fn modelo_livre_entra_na_cena_com_a_posicao_da_obra_e_papel_de_chapa() {
    // Piso a 1000 mm; o objeto está a (100, 200, 300) mm do piso.
    let (p, id) = projeto_com_modelo(1000.0, [100.0, 200.0, 300.0]);
    let cena = CenaVista::montar_com_cache(
        &p,
        &CenasImportadas::new(),
        &ImagensDoCatalogo::new(),
        &mapa(id),
        &mut ChavesDasTexturas::new(),
    );
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo livre está na cena");
    // A malha local (0,0,0) vai a (100, 200, 1300): posição + cota do piso do ambiente.
    assert_eq!(objeto.malha.posicoes[0], [100.0, 200.0, 1300.0]);
    assert_eq!(objeto.malha.posicoes[1], [700.0, 200.0, 1300.0]);
    assert_eq!(objeto.nome, "Tampo");
    let papel = objeto.papel.as_ref().expect("papel de IA");
    assert_eq!(papel.grupo, "Tampo");
    assert_eq!(papel.tipo, TipoIa::Chapa);
    // A aparência local 1 vira a da cena (a primeira, pois a cena só tem esta).
    assert_eq!(objeto.malha.aparencias, vec![1]);
    assert_eq!(cena.aparencia(1).map(|a| a.nome.as_str()), Some("Madeira"));
}

#[test]
fn rotulo_repetido_ganha_numero_para_a_ia() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let ambiente = p
        .ambientes()
        .iter()
        .next()
        .map(|(a, _)| a)
        .expect("ambiente");
    let (outro, _) = p
        .transacao("outro modelo", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Tampo".into(),
                posicao: Transformacao::identidade(),
                geometria: GeometriaLivre::vazia(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("segundo");
    let mut mapa_duplo = mapa(id);
    mapa_duplo.insert(outro, Arc::new(malha_de_um_triangulo()));
    let cena = CenaVista::montar_com_cache(
        &p,
        &CenasImportadas::new(),
        &ImagensDoCatalogo::new(),
        &mapa_duplo,
        &mut ChavesDasTexturas::new(),
    );
    let grupos: Vec<String> = cena
        .objetos
        .iter()
        .filter_map(|o| o.papel.as_ref().map(|p| p.grupo.clone()))
        .collect();
    assert!(grupos.contains(&"Tampo".to_string()));
    assert!(grupos.contains(&"Tampo (2)".to_string()));
}

#[test]
fn sem_mapa_de_malhas_o_modelo_livre_nao_entra_na_cena() {
    let (p, _id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let cena = CenaVista::montar(&p, &CenasImportadas::new());
    assert!(
        !cena
            .objetos
            .iter()
            .any(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
    );
}

/// A aparência de reserva da malha de teste (madeira, cor [200, 100, 50]).
fn reserva() -> Aparencia {
    Aparencia::opaca("Madeira", [200, 100, 50], 0.5, 0.0)
}

/// A malha de um triângulo com a aparência de reserva `reserva` e o material do projeto `do_projeto`.
fn malha_pintada(aparencia: Aparencia, do_projeto: Option<Id<Material>>) -> MalhaDoModeloLivre {
    let mut m = malha_de_um_triangulo();
    m.aparencias = vec![aparencia];
    m.do_projeto = vec![do_projeto];
    m
}

/// Material de chapa do catálogo (as medidas não entram na cena; a cor, a foto e a aparência, sim).
fn material(
    nome: &str,
    cor: Option<[u8; 3]>,
    textura: Option<Id<Recurso>>,
    aparencia: Option<AparenciaMaterial>,
) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor,
        textura,
        aparencia,
    }
}

fn inserir_material(p: &mut Projeto, m: Material) -> Id<Material> {
    p.transacao("material", |tx| Ok(tx.inserir(m)))
        .expect("material")
        .0
}

/// Um pilar retangular de 200 mm no nível do projeto, com o material `material`: a peça que a chapa do
/// mesmo material usa na cena (a referência para comparar).
fn pilar(p: &mut Projeto, material: Option<Id<Material>>) -> Id<Pilar> {
    let nivel = p.niveis().iter().next().map(|(n, _)| n).expect("nível");
    p.transacao("pilar", |tx| {
        Ok(tx.inserir(Pilar {
            nome: "Pilar".into(),
            nivel,
            ambiente: None,
            material,
            perfil: PerfilPilar::Retangular {
                centro: PontoPlanta { x: 0.0, y: 0.0 },
                largura: 200.0,
                profundidade: 200.0,
                angulo_graus: 0.0,
            },
            elevacao_base: 0.0,
            altura: 2800.0,
            fase: Fase::default(),
            etiquetas: Vec::new(),
        }))
    })
    .expect("pilar")
    .0
}

/// A cena do projeto com o modelo livre `id` com a malha `malha` e as imagens `imagens`.
fn cena_com(
    p: &Projeto,
    id: Id<ObjetoLivre>,
    malha: MalhaDoModeloLivre,
    imagens: &ImagensDoCatalogo,
) -> CenaVista {
    let mapa = BTreeMap::from([(id, Arc::new(malha))]);
    CenaVista::montar_com_cache(
        p,
        &CenasImportadas::new(),
        imagens,
        &mapa,
        &mut ChavesDasTexturas::new(),
    )
}

fn do_modelo(cena: &CenaVista, id: Id<ObjetoLivre>) -> &ObjetoVista {
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("modelo livre na cena")
}

fn do_pilar(cena: &CenaVista, id: Id<Pilar>) -> &ObjetoVista {
    cena.objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Pilar { pilar: id })
        .expect("pilar na cena")
}

#[test]
fn face_pintada_com_material_do_projeto_mostra_a_cor_e_o_nome_do_material() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let mat = inserir_material(
        &mut p,
        material("Tinta azul", Some([10, 20, 30]), None, None),
    );
    let cena = cena_com(
        &p,
        id,
        malha_pintada(reserva(), Some(mat)),
        &ImagensDoCatalogo::new(),
    );
    let objeto = do_modelo(&cena, id);
    assert_eq!(objeto.malha.cores[0], [10, 20, 30, 255]);
    let ap = cena
        .aparencia(objeto.malha.aparencias[0])
        .expect("aparência");
    assert_eq!(ap.nome, "Tinta azul");
}

#[test]
fn face_e_chapa_do_mesmo_material_usam_a_mesma_aparencia() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let mat = inserir_material(
        &mut p,
        material("Carvalho", Some([150, 110, 60]), None, None),
    );
    let pilar_id = pilar(&mut p, Some(mat));
    let cena = cena_com(
        &p,
        id,
        malha_pintada(reserva(), Some(mat)),
        &ImagensDoCatalogo::new(),
    );
    let da_face = do_modelo(&cena, id).malha.aparencias[0];
    let do_pilar_ = do_pilar(&cena, pilar_id).malha.aparencias[0];
    assert_eq!(da_face, do_pilar_);
}

#[test]
fn foto_do_material_do_projeto_tem_o_tamanho_do_catalogo() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let recurso = p
        .transacao("foto", |tx| {
            Ok(tx.inserir(Recurso {
                hash: "abc123".into(),
                extensao: "png".into(),
                nome_original: "carvalho.png".into(),
            }))
        })
        .expect("foto")
        .0;
    let aparencia = AparenciaMaterial {
        tamanho_mm: Some([600.0, 1200.0]),
        ..AparenciaMaterial::default()
    };
    let mat = inserir_material(
        &mut p,
        material(
            "Carvalho",
            Some([150, 110, 60]),
            Some(recurso),
            Some(aparencia),
        ),
    );
    let imagens: ImagensDoCatalogo = BTreeMap::from([(recurso, Arc::from(&b"png de teste"[..]))]);
    let cena = cena_com(&p, id, malha_pintada(reserva(), Some(mat)), &imagens);
    let ap = cena
        .aparencia(do_modelo(&cena, id).malha.aparencias[0])
        .expect("aparência");
    let textura = ap.textura_cor.expect("textura da foto");
    assert_eq!(cena.texturas[textura as usize].tamanho_mm, [600.0, 1200.0]);
}

#[test]
fn material_apagado_do_projeto_vale_a_cor_e_a_aparencia_de_reserva() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let mat = inserir_material(&mut p, material("Sumido", Some([10, 20, 30]), None, None));
    p.transacao("apagar", |tx| {
        tx.remover(mat)?;
        Ok(())
    })
    .expect("apagar");
    let cena = cena_com(
        &p,
        id,
        malha_pintada(reserva(), Some(mat)),
        &ImagensDoCatalogo::new(),
    );
    let objeto = do_modelo(&cena, id);
    assert_eq!(objeto.malha.cores[0], [200, 100, 50, 255]);
    let ap = cena
        .aparencia(objeto.malha.aparencias[0])
        .expect("aparência");
    assert_eq!(ap.nome, "Madeira");
}

#[test]
fn material_sem_cor_pinta_com_a_cor_que_a_chapa_teria() {
    let (mut p, id) = projeto_com_modelo(0.0, [0.0, 0.0, 0.0]);
    let mat = inserir_material(&mut p, material("Carvalho natural", None, None, None));
    let pilar_id = pilar(&mut p, Some(mat));
    let cena = cena_com(
        &p,
        id,
        malha_pintada(reserva(), Some(mat)),
        &ImagensDoCatalogo::new(),
    );
    let cor_da_face = do_modelo(&cena, id).malha.cores[0];
    assert_eq!(cor_da_face, do_pilar(&cena, pilar_id).malha.cores[0]);
    assert_ne!(cor_da_face, [200, 100, 50, 255]);
}

#[test]
fn uvs_da_malha_chegam_a_cena_com_o_objeto_movido_e_girado() {
    let (mut p, id) = projeto_com_modelo(1000.0, [100.0, 200.0, 300.0]);
    p.transacao("girar", |tx| {
        tx.alterar(id, |o: &mut ObjetoLivre| {
            o.posicao.rotacao = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        })?;
        Ok(())
    })
    .expect("girar");
    let mut malha = malha_pintada(reserva(), None);
    malha.malha.uvs = vec![[[0.0, 0.0], [600.0, 0.0], [0.0, 600.0]]];
    let esperados = malha.malha.uvs.clone();
    let cena = cena_com(&p, id, malha, &ImagensDoCatalogo::new());
    let objeto = do_modelo(&cena, id);
    assert_eq!(objeto.malha.uvs, esperados);
    // Girado: o vértice 1 não está mais em (700, 200, 1300).
    assert_ne!(objeto.malha.posicoes[1], [700.0, 200.0, 1300.0]);
}
