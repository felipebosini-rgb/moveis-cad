//! Avisos e metadados do FBX: animação (só avisa quando há curvas), e o gerador (a
//! aplicação que gravou o arquivo, quando o arquivo a informa).

mod fbx_comum;
use fbx_comum::*;

/// Uma caixa de 100 mm com uma pilha de animação, uma camada e (opcionalmente) uma curva.
fn caixa_com_animacao(com_curva: bool) -> Vec<u8> {
    let (v, f) = caixa(100.0, 100.0, 100.0);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "C", &v, &f, None, None));
    arquivo.objetos.push(modelo_identidade(200, "C"));
    arquivo
        .objetos
        .push("\tAnimationStack: 900, \"AnimStack::Take 001\", \"\" {\n\t}\n".to_string());
    arquivo
        .objetos
        .push("\tAnimationLayer: 901, \"AnimLayer::BaseLayer\", \"\" {\n\t}\n".to_string());
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo.conexoes.push("\tC: \"OO\",901,900".to_string());
    if com_curva {
        arquivo.objetos.push(
            "\tAnimationCurve: 903, \"AnimCurve::\", \"\" {\n\t\tDefault: 0\n\t\tKeyVer: 4008\n\
             \t\tKeyTime: *2 {\n\t\t\ta: 0,46186158000\n\t\t}\n\
             \t\tKeyValueFloat: *2 {\n\t\t\ta: 0,1\n\t\t}\n\
             \t\tKeyAttrFlags: *1 {\n\t\t\ta: 24840\n\t\t}\n\
             \t\tKeyAttrDataFloat: *4 {\n\t\t\ta: 0,0,0,0\n\t\t}\n\
             \t\tKeyAttrRefCount: *1 {\n\t\t\ta: 2\n\t\t}\n\t}\n"
                .to_string(),
        );
    }
    arquivo.bytes()
}

/// R2: uma pilha "Take 001" sem curva nenhuma (o que 3ds Max e Maya gravam em quase todo
/// arquivo) não é animação: nenhum aviso de animação.
#[test]
fn pilha_de_animacao_vazia_nao_avisa_animacao() {
    let cena = ler(&caixa_com_animacao(false)).expect("pilha vazia");
    assert!(
        !cena.avisos.iter().any(|a| a.contains("animação")),
        "avisos: {:?}",
        cena.avisos
    );
}

/// R2: com uma curva de animação, o aviso aparece (a animação não é importada).
#[test]
fn curva_de_animacao_avisa_que_nao_e_importada() {
    let cena = ler(&caixa_com_animacao(true)).expect("com curva");
    assert!(
        cena.avisos.iter().any(|a| a.contains("animação")),
        "avisos: {:?}",
        cena.avisos
    );
}

/// M5: o gerador é a aplicação que gravou o arquivo (fornecedor, nome e versão), quando o
/// arquivo a informa; senão, o campo `Creator` do cabeçalho.
#[test]
fn gerador_e_a_aplicacao_original_quando_o_arquivo_informa() {
    let mut arquivo = Arquivo::novo();
    arquivo.cabecalho_extra = "\t\tSceneInfo: \"SceneInfo::GlobalInfo\", \"UserData\" {\n\
         \t\t\tType: \"UserData\"\n\t\t\tVersion: 100\n\t\t\tProperties70:  {\n\
         \t\t\t\tP: \"Original|ApplicationVendor\", \"KString\", \"\", \"\", \"Autodesk\"\n\
         \t\t\t\tP: \"Original|ApplicationName\", \"KString\", \"\", \"\", \"3ds Max\"\n\
         \t\t\t\tP: \"Original|ApplicationVersion\", \"KString\", \"\", \"\", \"2024\"\n\
         \t\t\t}\n\t\t}\n"
        .to_string();
    let cena = ler(&arquivo.bytes()).expect("com SceneInfo");
    assert_eq!(cena.gerador.as_deref(), Some("Autodesk 3ds Max 2024"));
}
