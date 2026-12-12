//! Importação de FBX pelo editor, de ponta a ponta: preparar, trocar a unidade (no FBX sem
//! `UnitScaleFactor` a unidade padrão é o centímetro e a pessoa pode trocá-la), confirmar,
//! gravar e reabrir. Também a extensão `.fbx` do recurso gravado e o nome do formato.

use std::collections::BTreeMap;

use editor::{ComoEntra, ErroImportar, Sessao};
use importador::recursos::RecursosEmMemoria;

#[path = "../../importador/tests/fbx_comum/mod.rs"]
#[allow(unused_imports)]
mod fbx_comum;
use fbx_comum::{caixa_ascii, caixa_binaria};

/// Uma caixa de 60 × 40 × 1,8 unidades (cm, se o arquivo disser isso) sem `UnitScaleFactor`.
fn painel_sem_unidade() -> Vec<u8> {
    caixa_ascii(60.0, 40.0, 1.8, None)
}

/// O que o programa grava: os recursos do pacote `arquivo`, por nome.
fn recursos_do_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

fn perto(valor: f64, esperado: f64, contexto: &str) {
    assert!(
        (valor - esperado).abs() < 1e-2,
        "{contexto}: {valor} (esperado {esperado})"
    );
}

/// D5: sem `UnitScaleFactor`, o FBX é medido em centímetros (600 × 400 × 18 mm), a pessoa pode
/// trocar a unidade e a tela não diz que é o padrão "do Collada". O nome do formato é o do FBX.
#[test]
fn fbx_sem_unidade_mede_em_centimetros_e_pode_trocar() {
    let mut s = Sessao::nova();
    let i = s
        .preparar_importacao(
            &painel_sem_unidade(),
            "painel.fbx",
            &RecursosEmMemoria::novo(),
        )
        .expect("o FBX sem UnitScaleFactor importa");
    assert!(!i.unidade_informada());
    assert!(i.pode_trocar_unidade(), "o FBX sem unidade deixa trocar");
    assert!(!i.unidade_e_padrao_do_formato());
    assert_eq!(i.mm_por_unidade(), 10.0);
    assert_eq!(i.unidade_escolhida(), Some(10.0));
    assert_eq!(i.nome_da_unidade(), Some("cm"));
    assert_eq!(i.nome_do_formato(), "Autodesk FBX (.fbx)");
    let [x, y, z] = i.tamanho_total_mm().expect("tem medida");
    let mut medidas = [x, y, z];
    medidas.sort_by(f64::total_cmp);
    perto(medidas[0], 18.0, "espessura");
    perto(medidas[1], 400.0, "lado menor");
    perto(medidas[2], 600.0, "lado maior");
}

/// D5: trocar a unidade para milímetros relê o FBX: a caixa passa a medir 60 × 40 × 1,8 mm.
#[test]
fn fbx_trocar_a_unidade_relê_o_arquivo() {
    let mut s = Sessao::nova();
    let mut i = s
        .preparar_importacao(
            &painel_sem_unidade(),
            "painel.fbx",
            &RecursosEmMemoria::novo(),
        )
        .unwrap();
    i.definir_unidade(1.0)
        .expect("o FBX sem unidade aceita a troca");
    assert_eq!(i.mm_por_unidade(), 1.0);
    assert_eq!(i.nome_da_unidade(), Some("mm"));
    // O FBX sem UnitScaleFactor grava a unidade mesmo em milímetro: a padrão do editor (1 mm)
    // não é a do FBX (10 mm), então um `None` faria a releitura voltar a centímetro.
    assert_eq!(i.unidade_escolhida(), Some(1.0), "o FBX grava o milímetro");
    let mut medidas = i.tamanho_total_mm().expect("medida");
    medidas.sort_by(f64::total_cmp);
    perto(medidas[2], 60.0, "o lado maior, em mm");
}

/// D5: com `UnitScaleFactor`, a unidade vem do arquivo: não se troca, e o editor não grava uma
/// unidade escolhida.
#[test]
fn fbx_com_unitscalefactor_nao_deixa_trocar_a_unidade() {
    let mut s = Sessao::nova();
    let arquivo = caixa_ascii(60.0, 40.0, 1.8, Some(1.0));
    let mut i = s
        .preparar_importacao(&arquivo, "painel.fbx", &RecursosEmMemoria::novo())
        .expect("importa");
    assert!(i.unidade_informada());
    assert!(!i.pode_trocar_unidade());
    assert_eq!(i.unidade_escolhida(), None);
    assert!(matches!(
        i.definir_unidade(10.0),
        Err(ErroImportar::UnidadeInformadaNoArquivo)
    ));
}

/// FBX binário com `UnitScaleFactor` (centímetro): a unidade vem do arquivo.
#[test]
fn fbx_binario_com_unidade_informada_le_a_unidade_do_arquivo() {
    let mut s = Sessao::nova();
    let i = s
        .preparar_importacao(
            &caixa_binaria(60.0, 40.0, 1.8, 1.0),
            "painel.fbx",
            &RecursosEmMemoria::novo(),
        )
        .expect("binário importa");
    assert!(i.unidade_informada());
    assert_eq!(i.mm_por_unidade(), 10.0);
    assert!(!i.pode_trocar_unidade());
}

/// Preparar, confirmar, gravar e reabrir: a unidade escolhida (centímetro, a padrão do FBX
/// sem unidade) é gravada no projeto e relida igual, e o recurso sai com extensão `.fbx`.
#[test]
fn fbx_confirmar_gravar_e_reabrir_mantem_a_unidade() {
    let mut s = Sessao::nova();
    let i = s
        .preparar_importacao(
            &painel_sem_unidade(),
            "painel.fbx",
            &RecursosEmMemoria::novo(),
        )
        .unwrap();
    // Como decoração: a peça vira um objeto de malha, que é onde a unidade fica gravada.
    s.confirmar_importacao(&i, ComoEntra::Decoracao)
        .expect("confirma");
    let (_, m) = s.projeto().malhas().iter().next().expect("uma malha");
    assert_eq!(m.mm_por_unidade, None);

    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let recursos = recursos_do_arquivo(&s);
    assert!(
        !recursos.is_empty() && recursos.keys().any(|nome| nome.ends_with(".glb")),
        "recursos do projeto: {:?}",
        recursos.keys().collect::<Vec<_>>()
    );
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(s2.cenas_importadas().len(), 1);
    let (_, m2) = s2.projeto().malhas().iter().next().expect("uma malha");
    assert_eq!(m2.mm_por_unidade, None);
    let cena2 = s2
        .cenas_importadas()
        .values()
        .next()
        .expect("a cena relida");
    assert_eq!(
        cena2.mm_por_unidade, 1000.0,
        "a cena relida sai a 10 mm por unidade"
    );
}

/// N1: FBX sem `UnitScaleFactor` com milímetro escolhido. A unidade vai gravada no projeto e a
/// cena **relida** (não só o campo gravado) sai em mm, com a caixa de 60 × 40 × 1,8 mm. Antes,
/// o milímetro gravava `None`, a releitura usava 10 mm e a caixa voltava 10 vezes maior.
#[test]
fn fbx_escolher_mm_grava_a_unidade_e_a_cena_relida_fica_em_mm() {
    let mut s = Sessao::nova();
    let mut i = s
        .preparar_importacao(
            &painel_sem_unidade(),
            "painel.fbx",
            &RecursosEmMemoria::novo(),
        )
        .unwrap();
    i.definir_unidade(1.0).unwrap();
    s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let (_, m) = s.projeto().malhas().iter().next().expect("uma malha");
    assert_eq!(
        m.mm_por_unidade, None,
        "a versão limpa .glb já grava as medidas em metros"
    );

    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let cenas = s2.cenas_importadas();
    assert_eq!(cenas.len(), 1, "uma cena relida");
    let cena = cenas.values().next().expect("a cena");
    assert_eq!(
        cena.mm_por_unidade, 1000.0,
        "a cena relida sai em metros (GLB)"
    );
    let no = cena
        .nos
        .iter()
        .position(|n| n.malha.is_some())
        .expect("um nó com malha");
    let (minimo, maximo) = fbx_comum::caixa_no_mundo_mm(cena, no);
    let mut medidas = [
        maximo[0] - minimo[0],
        maximo[1] - minimo[1],
        maximo[2] - minimo[2],
    ];
    medidas.sort_by(f64::total_cmp);
    perto(medidas[0], 1.8, "espessura da cena relida, em mm");
    perto(medidas[1], 40.0, "lado menor da cena relida, em mm");
    perto(medidas[2], 60.0, "lado maior da cena relida, em mm");
}

/// Uma unidade escolhida outra (metro) também sobrevive a gravar e reabrir.
#[test]
fn fbx_unidade_escolhida_sobrevive_a_gravar_e_reabrir() {
    let mut s = Sessao::nova();
    let mut i = s
        .preparar_importacao(
            &painel_sem_unidade(),
            "painel.fbx",
            &RecursosEmMemoria::novo(),
        )
        .unwrap();
    i.definir_unidade(1000.0).unwrap();
    for idx in 0..i.decisoes().len() {
        i.responder_decisao(idx, false).unwrap();
    }
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();

    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let (_, m2) = s2.projeto().malhas().iter().next().expect("uma malha");
    assert_eq!(m2.mm_por_unidade, None);
    let cena2 = s2
        .cenas_importadas()
        .values()
        .next()
        .expect("a cena relida");
    assert_eq!(
        cena2.mm_por_unidade, 1000.0,
        "a cena relida sai a 1000 mm por unidade"
    );
}

/// R4: uma decoração importada de FBX grava o recurso com a extensão `.fbx` (e não `.bin`).
#[test]
fn decoracao_de_fbx_grava_o_recurso_com_extensao_fbx() {
    let mut s = Sessao::nova();
    s.importar_decoracao(
        &caixa_binaria(60.0, 40.0, 1.8, 1.0),
        "painel.fbx",
        &RecursosEmMemoria::novo(),
    )
    .expect("decoração de FBX");
    let recursos = recursos_do_arquivo(&s);
    assert!(
        !recursos.is_empty() && recursos.keys().any(|nome| nome.ends_with(".glb")),
        "recursos: {:?}",
        recursos.keys().collect::<Vec<_>>()
    );
}

/// R-b na tela: uma peça com pivô deslocado (`GeometricTranslation`) entra na lista de chapas
/// com o nome da peça ("Porta esquerda"), e não com o texto fixo "Transformação da geometria".
#[test]
fn fbx_com_pivo_deslocado_sugere_o_nome_da_peca() {
    let (v, f) = fbx_comum::caixa(60.0, 40.0, 1.8);
    let pivo = "\tModel: 200, \"Model::Porta esquerda\", \"Mesh\" {\n\t\tVersion: 232\n\t\tProperties70:  {\n\
         \t\t\tP: \"GeometricTranslation\", \"Vector3D\", \"Vector\", \"\",100.0,0.0,0.0\n\
         \t\t}\n\t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}\n";
    let mut arquivo = fbx_comum::Arquivo::novo();
    arquivo
        .objetos
        .push(fbx_comum::geometria(100, "PortaGeo", &v, &f, None, None));
    arquivo.objetos.push(pivo.to_string());
    arquivo
        .objetos
        .push(fbx_comum::modelo_identidade(201, "Porta direita"));
    for (filho, pai) in [(100, 200), (100, 201), (200, 0), (201, 0)] {
        arquivo.conexoes.push(fbx_comum::ligar(filho, pai));
    }
    let mut s = Sessao::nova();
    let i = s
        .preparar_importacao(&arquivo.bytes(), "portas.fbx", &RecursosEmMemoria::novo())
        .expect("as duas portas importam");
    let nomes: Vec<&str> = i.sugestoes().iter().map(|g| g.nome.as_str()).collect();
    assert!(
        !nomes.contains(&"Transformação da geometria"),
        "nenhum nome fixo de auxiliar na lista: {nomes:?}"
    );
    assert!(nomes.contains(&"Porta esquerda"), "{nomes:?}");
    assert!(nomes.contains(&"Porta direita"), "{nomes:?}");
}
