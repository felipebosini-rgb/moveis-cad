//! Instâncias e nós do FBX: material por instância (o material se liga ao modelo, e não à
//! geometria) e nós com mais de uma geometria (nenhuma geometria pode sumir calada).

mod fbx_comum;
use fbx_comum::*;

use importador::cena::{Cena, Malha};

/// O índice do nó de nome `nome` (o primeiro com esse nome).
fn no_chamado(cena: &Cena, nome: &str) -> usize {
    cena.nos
        .iter()
        .position(|n| n.nome.as_deref() == Some(nome))
        .unwrap_or_else(|| panic!("nó {nome} não encontrado"))
}

/// Os nomes dos materiais de cada triângulo da malha do nó (`None` sem material).
fn materiais_do_no(cena: &Cena, indice: usize) -> Vec<Option<String>> {
    let malha: &Malha = &cena.malhas[cena.nos[indice].malha.expect("nó com malha")];
    malha
        .triangulos
        .iter()
        .map(|t| t.material.and_then(|m| cena.materiais[m].nome.clone()))
        .collect()
}

/// Duas instâncias da mesma geometria (caixa de 60 × 40 × 1,8 cm), uma com material
/// "Vermelho" e a outra com "Azul", ligados aos modelos (e não à geometria).
fn duas_instancias_com_materiais_diferentes() -> Vec<u8> {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "C", &v, &f, Some(&[0]), None));
    arquivo.objetos.push(modelo_identidade(200, "A"));
    arquivo
        .objetos
        .push(modelo(201, "B", [100.0, 0.0, 0.0], [0.0; 3], [1.0; 3]));
    arquivo
        .objetos
        .push(material(300, "Vermelho", [1.0, 0.0, 0.0]));
    arquivo.objetos.push(material(301, "Azul", [0.0, 0.0, 1.0]));
    for (filho, pai) in [
        (100, 200),
        (100, 201),
        (300, 200),
        (301, 201),
        (200, 0),
        (201, 0),
    ] {
        arquivo.conexoes.push(ligar(filho, pai));
    }
    arquivo.bytes()
}

/// D3: cada instância sai com o material do próprio modelo, e não com o da primeira.
#[test]
fn material_por_instancia_vale_para_cada_no() {
    let cena = ler(&duas_instancias_com_materiais_diferentes()).expect("instâncias");
    let a = materiais_do_no(&cena, no_chamado(&cena, "A"));
    let b = materiais_do_no(&cena, no_chamado(&cena, "B"));
    assert!(!a.is_empty() && !b.is_empty());
    assert!(
        a.iter().all(|m| m.as_deref() == Some("Vermelho")),
        "instância A: {a:?}"
    );
    assert!(
        b.iter().all(|m| m.as_deref() == Some("Azul")),
        "instância B: {b:?}"
    );
    assert!(cena.avisos.is_empty(), "sem avisos: {:?}", cena.avisos);
}

/// D3: a mesma geometria com os mesmos materiais continua numa malha só (não se copia à toa).
#[test]
fn instancias_com_os_mesmos_materiais_compartilham_a_malha() {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "C", &v, &f, Some(&[0]), None));
    arquivo.objetos.push(modelo_identidade(200, "A"));
    arquivo
        .objetos
        .push(modelo(201, "B", [100.0, 0.0, 0.0], [0.0; 3], [1.0; 3]));
    arquivo
        .objetos
        .push(material(300, "Vermelho", [1.0, 0.0, 0.0]));
    for (filho, pai) in [(100, 200), (100, 201), (300, 200), (200, 0), (201, 0)] {
        arquivo.conexoes.push(ligar(filho, pai));
    }
    let cena = ler(&arquivo.bytes()).expect("instâncias");
    let a = no_chamado(&cena, "A");
    let b = no_chamado(&cena, "B");
    assert_eq!(cena.nos[a].malha, cena.nos[b].malha);
    assert_eq!(cena.malhas.len(), 1);
}

/// D4: um modelo com duas geometrias: as duas viram malhas e nós (a segunda é um filho do
/// primeiro, com a matriz identidade), e nenhuma some.
#[test]
fn duas_geometrias_no_mesmo_modelo_viram_dois_nos() {
    let (v1, f1) = caixa(100.0, 100.0, 100.0);
    let (v2, f2) = caixa(200.0, 100.0, 50.0);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "A", &v1, &f1, None, None));
    arquivo
        .objetos
        .push(geometria(101, "B", &v2, &f2, None, None));
    arquivo.objetos.push(modelo_identidade(200, "M"));
    for (filho, pai) in [(100, 200), (101, 200), (200, 0)] {
        arquivo.conexoes.push(ligar(filho, pai));
    }
    let cena = ler(&arquivo.bytes()).expect("duas geometrias");
    assert_eq!(cena.malhas.len(), 2, "as duas malhas");
    assert_eq!(
        cena.nos.len(),
        2,
        "o modelo e um filho para a segunda geometria"
    );
    let mut usadas: Vec<usize> = cena.nos.iter().filter_map(|n| n.malha).collect();
    usadas.sort_unstable();
    assert_eq!(usadas, vec![0, 1], "cada malha tem um nó");
    let raiz = cena.raizes[0];
    assert_eq!(
        cena.nos[raiz].filhos.len(),
        1,
        "o filho da segunda geometria"
    );
    let do_filho = &cena.nos[cena.nos[raiz].filhos[0]];
    assert_eq!(
        do_filho.matriz_local,
        [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0
        ]
    );
    assert!(do_filho.malha.is_some());
    assert!(cena.avisos.is_empty(), "sem avisos: {:?}", cena.avisos);
}

/// As cópias de instâncias com materiais diferentes contam no limite de triângulos (a
/// pré-conta do arquivo tem 12 triângulos; a cópia leva o total a 24).
#[test]
fn copias_de_instancias_contam_no_limite_de_triangulos() {
    let mut limites = importador::cena::Limites::default();
    limites.max_triangulos_lidos = 20;
    let opcoes = Opcoes {
        limites,
        ..Opcoes::default()
    };
    let resultado = ler_com(&duas_instancias_com_materiais_diferentes(), &opcoes);
    assert!(
        matches!(resultado, Err(ErroFbx::LimiteExcedido { .. })),
        "{resultado:?}"
    );
}

/// R-a: a geometria extra de um modelo (D4) usa o material **do modelo**, como a principal
/// (D3). O modelo N (material "Azul") vem antes do M (material "Vermelho") no arquivo e
/// compartilha a geometria A com o M: os nós de M não podem sair com o material de N.
#[test]
fn geometria_extra_usa_o_material_da_instancia() {
    let (va, fa) = caixa(60.0, 40.0, 1.8);
    let (vb, fb) = caixa(10.0, 10.0, 10.0);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "A", &va, &fa, Some(&[0]), None));
    arquivo
        .objetos
        .push(geometria(101, "B", &vb, &fb, Some(&[0]), None));
    arquivo.objetos.push(modelo_identidade(201, "N"));
    arquivo.objetos.push(modelo_identidade(200, "M"));
    arquivo
        .objetos
        .push(material(300, "Vermelho", [1.0, 0.0, 0.0]));
    arquivo.objetos.push(material(301, "Azul", [0.0, 0.0, 1.0]));
    for (filho, pai) in [
        (100, 201),
        (301, 201),
        (201, 0),
        (100, 200),
        (101, 200),
        (300, 200),
        (200, 0),
    ] {
        arquivo.conexoes.push(ligar(filho, pai));
    }
    let cena = ler(&arquivo.bytes()).expect("N antes de M, com geometria compartilhada");
    let nos_de_m: Vec<usize> = cena
        .nos
        .iter()
        .enumerate()
        .filter(|(_, n)| n.nome.as_deref().is_some_and(|s| s.starts_with('M')) && n.malha.is_some())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(nos_de_m.len(), 2, "M tem a geometria principal e uma extra");
    for i in nos_de_m {
        let materiais = materiais_do_no(&cena, i);
        assert!(!materiais.is_empty());
        assert!(
            materiais.iter().all(|m| m.as_deref() == Some("Vermelho")),
            "nó {:?}: {materiais:?}",
            cena.nos[i].nome
        );
    }
    let azul = materiais_do_no(&cena, no_chamado(&cena, "N"));
    assert!(
        azul.iter().all(|m| m.as_deref() == Some("Azul")),
        "N: {azul:?}"
    );
}

/// Um `Model` com uma propriedade de vetor (pivô deslocado `GeometricTranslation`, ou o
/// `InheritType` quando é `enum`).
fn modelo_com_propriedade(id: i64, nome: &str, propriedade: &str, valor: &str) -> String {
    format!(
        "\tModel: {id}, \"Model::{nome}\", \"Mesh\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\
         \t\t\tP: \"{propriedade}\", \"Vector3D\", \"Vector\", \"\",{valor}\n\
         \t\t}}\n\t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}}\n"
    )
}

/// Um `Model` com rotação e herança (`InheritType`) de tipo `enum`, como o FBX grava.
fn modelo_herdando(id: i64, nome: &str, herdar: i64, rotacao: [f64; 3]) -> String {
    format!(
        "\tModel: {id}, \"Model::{nome}\", \"Mesh\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\
         \t\t\tP: \"Lcl Rotation\", \"Lcl Rotation\", \"\", \"A\",{},{},{}\n\
         \t\t\tP: \"InheritType\", \"enum\", \"\", \"\",{herdar}\n\
         \t\t}}\n\t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}}\n",
        rotacao[0], rotacao[1], rotacao[2]
    )
}

/// R-b: o nó auxiliar criado pelo ufbx (transformação da geometria) leva o nome do **pai** (a
/// peça), e não o texto fixo "Transformação da geometria" que ia para a lista de chapas.
#[test]
fn auxiliar_de_pivo_herda_o_nome_do_pai() {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "PortaGeo", &v, &f, None, None));
    arquivo.objetos.push(modelo_com_propriedade(
        200,
        "Porta esquerda",
        "GeometricTranslation",
        "100.0,0.0,0.0",
    ));
    arquivo
        .objetos
        .push(modelo_identidade(201, "Porta direita"));
    for (filho, pai) in [(100, 200), (100, 201), (200, 0), (201, 0)] {
        arquivo.conexoes.push(ligar(filho, pai));
    }
    let cena = ler(&arquivo.bytes()).expect("pivô deslocado");
    let nomes: Vec<Option<&str>> = cena.nos.iter().map(|n| n.nome.as_deref()).collect();
    assert!(
        !nomes.contains(&Some("Transformação da geometria")),
        "nenhum nome fixo de auxiliar: {nomes:?}"
    );
    let com_malha: Vec<&str> = cena
        .nos
        .iter()
        .filter(|n| n.malha.is_some())
        .filter_map(|n| n.nome.as_deref())
        .collect();
    assert_eq!(
        com_malha,
        vec!["Porta esquerda", "Porta direita"],
        "o auxiliar com a malha leva o nome da peça"
    );
}

/// R-b: o mesmo para a escala herdada: quando o auxiliar de escala carrega a malha, ele leva o
/// nome do pai ("Filho"), e não "Escala herdada".
#[test]
fn auxiliar_de_escala_herda_o_nome_do_pai() {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "PecaGeo", &v, &f, None, None));
    // O pai tem escala não uniforme e o filho herda a transformação do pai (InheritType 0):
    // o ufbx põe um auxiliar de escala com a malha, debaixo do filho.
    arquivo.objetos.push(modelo(
        200,
        "Pai",
        [0.0; 3],
        [0.0, 0.0, 30.0],
        [2.0, 1.0, 1.0],
    ));
    arquivo
        .objetos
        .push(modelo_herdando(201, "Filho", 0, [0.0, 0.0, 20.0]));
    arquivo.conexoes.push(ligar(201, 200));
    arquivo.conexoes.push(ligar(100, 201));
    arquivo.conexoes.push(ligar(200, 0));
    let cena = ler(&arquivo.bytes()).expect("escala herdada");
    let nomes: Vec<Option<&str>> = cena.nos.iter().map(|n| n.nome.as_deref()).collect();
    assert!(
        !nomes.contains(&Some("Escala herdada")),
        "nenhum nome fixo de auxiliar: {nomes:?}"
    );
    let com_malha: Vec<&str> = cena
        .nos
        .iter()
        .filter(|n| n.malha.is_some())
        .filter_map(|n| n.nome.as_deref())
        .collect();
    assert_eq!(com_malha, vec!["Filho"]);
}
