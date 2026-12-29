//! A importação em duas etapas: preparar (sugerir, sem tocar no projeto) e confirmar (uma
//! transação desfazível). Os modelos são montados aqui (OBJ e glTF), como nos outros testes.

use std::collections::BTreeMap;

use editor::importacao::Escopo;
use editor::{ComoEntra, ErroImportar, Importacao, Sessao};
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use modelo::{Id, Material, Medida, Origem, Papel, ParteDaMalha, TipoMaterial, Veio};
use serde_json::{Value, json};
use vista3d::ReferenciaObjeto;

#[path = "../../importador/tests/collada_comum/mod.rs"]
#[allow(unused_imports)]
mod collada_comum;
#[path = "../../importador/tests/tres_ds_comum/mod.rs"]
#[allow(unused_imports)]
mod tres_ds_comum;

// ---------------------------------------------------------------- modelos de teste

const MTL: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd madeira.jpg\n";
/// O mesmo material sem textura: não há veio a deduzir.
const MTL_LISO: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\n";

fn fonte() -> RecursosEmMemoria {
    RecursosEmMemoria::novo().com("m.mtl", MTL)
}

/// Monta um OBJ com várias caixas (cada uma com o seu `o`, ou todas no mesmo objeto), todas
/// com o material `Madeira` e `vt` tais que U cresce ao longo de X nas faces grandes.
struct Obj {
    texto: String,
    vertices: usize,
    uvs: usize,
}

impl Obj {
    fn novo() -> Self {
        Obj {
            texto: "mtllib m.mtl\n".to_owned(),
            vertices: 0,
            uvs: 0,
        }
    }

    fn objeto(mut self, nome: &str) -> Self {
        self.texto += &format!("o {nome}\nusemtl Madeira\n");
        self
    }

    /// Uma caixa `c` × `l` × `e` com o canto em `origem`.
    fn caixa(mut self, origem: [f64; 3], c: f64, l: f64, e: f64) -> Self {
        let v = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        for p in v {
            self.texto += &format!(
                "v {} {} {}\n",
                origem[0] + p[0],
                origem[1] + p[1],
                origem[2] + p[2]
            );
        }
        self.texto += "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n";
        for f in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [3, 7, 6, 2],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ] {
            let vs: Vec<String> = f
                .iter()
                .map(|&i| format!("{}/{}", self.vertices + i + 1, self.uvs + i % 4 + 1))
                .collect();
            self.texto += &format!("f {}\n", vs.join(" "));
        }
        self.vertices += 8;
        self.uvs += 4;
        self
    }

    /// Um prisma de contorno qualquer (convexo) no plano XY, de altura `e`, sem textura.
    fn prisma(mut self, contorno: &[[f64; 2]], e: f64) -> Self {
        let n = contorno.len();
        for z in [0.0, e] {
            for p in contorno {
                self.texto += &format!("v {} {} {z}\n", p[0], p[1]);
            }
        }
        let i = |k: usize| self.vertices + k + 1;
        let baixo: Vec<String> = (0..n).rev().map(|k| i(k).to_string()).collect();
        let cima: Vec<String> = (0..n).map(|k| i(n + k).to_string()).collect();
        self.texto += &format!("f {}\nf {}\n", baixo.join(" "), cima.join(" "));
        for k in 0..n {
            let k2 = (k + 1) % n;
            self.texto += &format!("f {} {} {} {}\n", i(k), i(k2), i(n + k2), i(n + k));
        }
        self.vertices += 2 * n;
        self
    }

    fn bytes(&self) -> &[u8] {
        self.texto.as_bytes()
    }
}

/// Um painel de 600 × 400 × 18 mm (OBJ em mm), com veio ao longo do comprimento.
fn painel_obj() -> Obj {
    Obj::novo()
        .objeto("Lateral")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
}

/// Monta um `.glb` com uma malha de caixa 600 × 400 × 18 mm (em metros, com o canto na
/// origem) e os `nos` dados (JSON de cada nó; os que usam a malha põem `"mesh": 0`).
fn glb(nos: &[Value], raizes: &[usize]) -> Vec<u8> {
    glb_com_materiais(
        nos,
        raizes,
        &json!([{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}]),
        &json!([]),
    )
}

/// Como [`glb`], com as malhas (JSON de `meshes`, que podem citar `material`) e os materiais
/// dados.
fn glb_com_materiais(
    nos: &[Value],
    raizes: &[usize],
    malhas: &Value,
    materiais: &Value,
) -> Vec<u8> {
    let (c, l, e) = (0.6f32, 0.4f32, 0.018f32);
    let posicoes: [[f32; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend(v.to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": raizes}],
        "nodes": nos,
        "meshes": malhas,
        "materials": materiais,
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [c, l, e]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72}
        ],
        "buffers": [{"byteLength": 168}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

/// Quaternion (x, y, z, w) de uma rotação de `graus` em torno do eixo `eixo`.
fn quaternion(eixo: [f64; 3], graus: f64) -> [f64; 4] {
    let n = (eixo[0] * eixo[0] + eixo[1] * eixo[1] + eixo[2] * eixo[2]).sqrt();
    let (s, c) = (graus.to_radians() / 2.0).sin_cos();
    [eixo[0] / n * s, eixo[1] / n * s, eixo[2] / n * s, c]
}

/// Um glb com um nó girado e deslocado (rotação oblíqua, em glTF com Y para cima).
fn glb_girado() -> Vec<u8> {
    glb(
        &[json!({
            "name": "Prateleira",
            "mesh": 0,
            "translation": [1.2, 0.5, -0.7],
            "rotation": quaternion([1.0, 2.0, 3.0], 37.0),
        })],
        &[0],
    )
}

// ---------------------------------------------------------------- ajudantes

fn preparar(s: &mut Sessao, obj: &Obj) -> Importacao {
    s.preparar_importacao(obj.bytes(), "modelo.obj", &fonte())
        .expect("prepara")
}

/// Como [`preparar`], com o conteúdo do `.mtl` dado.
fn preparar_com_mtl(s: &mut Sessao, obj: &Obj, mtl: &str) -> Importacao {
    s.preparar_importacao(
        obj.bytes(),
        "modelo.obj",
        &RecursosEmMemoria::novo().com("m.mtl", mtl),
    )
    .expect("prepara")
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn medidas(i: &Importacao) -> Vec<[f64; 3]> {
    i.sugestoes()
        .iter()
        .map(|s| [s.comprimento_mm, s.largura_mm, s.espessura_mm])
        .collect()
}

fn parte(no: usize) -> ParteDaMalha {
    ParteDaMalha { no, corpo: None }
}

fn corpo(no: usize, c: usize) -> ParteDaMalha {
    ParteDaMalha { no, corpo: Some(c) }
}

/// Os vértices do mundo de cada objeto da cena de uma sessão, por tipo.
fn vertices_de_chapas(s: &mut Sessao) -> Vec<[f64; 3]> {
    let cena = s.cena();
    cena.objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { .. }))
        .flat_map(|o| o.malha.posicoes.iter().copied())
        .collect()
}

fn vertices_de_decoracoes(s: &mut Sessao) -> Vec<[f64; 3]> {
    let cena = s.cena();
    cena.objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }))
        .flat_map(|o| o.malha.posicoes.iter().copied())
        .collect()
}

/// Todo ponto de `a` tem um de `b` a menos de `tolerancia` mm (e vice-versa).
fn mesmos_pontos(a: &[[f64; 3]], b: &[[f64; 3]], tolerancia: f64) {
    let perto = |p: &[f64; 3], q: &[f64; 3]| (0..3).all(|k| (p[k] - q[k]).abs() <= tolerancia);
    for p in a {
        assert!(b.iter().any(|q| perto(p, q)), "sem par para {p:?} em {b:?}");
    }
    for q in b {
        assert!(a.iter().any(|p| perto(p, q)), "sem par para {q:?} em {a:?}");
    }
}

fn materiais(s: &Sessao) -> Vec<(String, String, Medida, bool)> {
    s.projeto()
        .materiais()
        .iter()
        .map(|(_, m)| match &m.tipo {
            TipoMaterial::Chapa {
                espessura,
                tem_veio,
                ..
            } => (m.nome.clone(), m.codigo.clone(), *espessura, *tem_veio),
            _ => panic!("material que não é chapa"),
        })
        .collect()
}

// ---------------------------------------------------------------- preparar

#[test]
fn preparar_nao_muda_o_projeto_nem_a_fila_nem_guarda_nada() {
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let i = preparar(&mut s, &painel_obj());
    assert_eq!(s.projeto(), &antes);
    assert!(!s.tem_registros_pendentes());
    assert!(!s.alterado());
    assert!(s.cenas_importadas().is_empty());
    assert!(s.arquivos_dos_recursos().is_empty());
    assert!(!s.pode_desfazer());
    // A importação já sabe o nome, o formato e o arquivo.
    assert_eq!(i.nome_do_arquivo(), "modelo.obj");
    assert_eq!(i.nome(), "modelo");
    assert_eq!(i.nome_do_formato(), "Wavefront OBJ (.obj)");
}

#[test]
fn preparar_recusa_arquivo_ilegivel_e_projeto_so_para_leitura() {
    let mut s = Sessao::nova();
    assert!(matches!(
        s.preparar_importacao(b"nada", "x.xyz", &SemRecursos),
        Err(ErroImportar::Arquivo(_))
    ));
    assert!(s.mensagem().contains("x.xyz"));
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.preparar_importacao(painel_obj().bytes(), "a.obj", &fonte()),
        Err(ErroImportar::SomenteLeitura)
    ));
}

#[test]
fn painel_de_18_mm_vem_marcado_com_material_e_veio() {
    let mut s = Sessao::nova();
    let i = preparar(&mut s, &painel_obj());
    assert_eq!(i.sugestoes().len(), 1);
    let sug = &i.sugestoes()[0];
    assert_eq!(sug.alvo, parte(0));
    assert_eq!(sug.nome, "Lateral");
    assert_eq!(
        [sug.comprimento_mm, sug.largura_mm, sug.espessura_mm],
        [600.0, 400.0, 18.0]
    );
    assert_eq!(sug.material.as_deref(), Some("Madeira"));
    assert_eq!(sug.cor, Some([128, 64, 32]));
    assert_eq!(sug.veio, Veio::Comprimento);
    assert!(!sug.veio_girado);
    assert!(sug.marcada && !sug.travada);
    assert_eq!(sug.motivo, None);
    assert_eq!(i.marcadas(), 1);
}

#[test]
fn medidas_sao_arredondadas_a_um_decimo_de_milimetro() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("P")
        .caixa([0.0; 3], 600.04, 400.06, 18.0);
    let i = preparar(&mut s, &obj);
    assert_eq!(medidas(&i), vec![[600.0, 400.1, 18.0]]);
}

#[test]
fn cubo_de_180_mm_vem_desmarcado_e_travado_com_o_motivo() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Cubo")
        .caixa([0.0; 3], 180.0, 180.0, 180.0);
    let mut i = preparar(&mut s, &obj);
    let sug = &i.sugestoes()[0];
    assert!(!sug.marcada && sug.travada);
    assert_eq!(
        sug.motivo.as_deref(),
        Some("Espessura de 180 mm fora do limite da empresa (3 a 40 mm): entra como decoração.")
    );
    assert_eq!(i.marcadas(), 0);
    // Travada: não dá para marcar.
    assert!(!i.marcar(parte(0), true));
    assert!(!i.sugestoes()[0].marcada);
}

#[test]
fn painel_fino_demais_tambem_e_recusado_pelo_limite_minimo() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Fino")
        .caixa([0.0; 3], 600.0, 400.0, 2.0);
    let i = preparar(&mut s, &obj);
    assert!(i.sugestoes()[0].travada);
    assert!(
        i.sugestoes()[0]
            .motivo
            .as_deref()
            .unwrap()
            .starts_with("Espessura de 2 mm fora do limite da empresa (3 a 40 mm)")
    );
}

#[test]
fn os_limites_vem_do_padrao_da_empresa() {
    let mut s = Sessao::nova();
    let mut padrao = modelo::PadraoConstrutivo::default();
    padrao.limites.espessura_minima_chapa = mm(20.0);
    padrao.limites.espessura_maxima_chapa = mm(25.5);
    s.definir_padrao_da_empresa(padrao);
    let i = preparar(&mut s, &painel_obj());
    assert!(i.sugestoes()[0].travada);
    assert_eq!(
        i.sugestoes()[0].motivo.as_deref(),
        Some("Espessura de 18 mm fora do limite da empresa (20 a 25,5 mm): entra como decoração.")
    );
}

#[test]
fn contorno_nao_retangular_vem_desmarcado_e_travado() {
    let mut s = Sessao::nova();
    // Retângulo com um canto cortado (chanfro).
    let obj = Obj::novo().prisma(
        &[
            [0.0, 0.0],
            [600.0, 0.0],
            [600.0, 300.0],
            [500.0, 400.0],
            [0.0, 400.0],
        ],
        18.0,
    );
    let i = preparar(&mut s, &obj);
    assert_eq!(i.sugestoes().len(), 1);
    let sug = &i.sugestoes()[0];
    assert!(!sug.marcada && sug.travada);
    assert_eq!(
        sug.motivo.as_deref(),
        Some(
            "Contorno não retangular: o núcleo de chapas ainda não recorta formas; entra como decoração."
        )
    );
    // Sem nome no nó: "Peça N".
    assert_eq!(sug.nome, "Peça 1");
}

#[test]
fn varios_corpos_soltos_dao_uma_sugestao_por_corpo() {
    let mut s = Sessao::nova();
    // Um objeto só com dois painéis separados.
    let obj = Obj::novo()
        .objeto("Armario")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .caixa([1000.0, 0.0, 0.0], 500.0, 300.0, 15.0);
    let i = preparar(&mut s, &obj);
    assert_eq!(i.cena().nos.len(), 1);
    assert!(i.cena().nos[0].candidata.is_none());
    assert_eq!(i.sugestoes().len(), 2);
    assert_eq!(i.sugestoes()[0].alvo, corpo(0, 0));
    assert_eq!(i.sugestoes()[1].alvo, corpo(0, 1));
    assert_eq!(i.sugestoes()[0].nome, "Armario · corpo 1");
    assert_eq!(
        medidas(&i),
        vec![[600.0, 400.0, 18.0], [500.0, 300.0, 15.0]]
    );
    assert_eq!(i.marcadas(), 2);

    // A árvore mostra o nó e uma linha por corpo.
    let linhas = i.linhas();
    assert_eq!(linhas.len(), 3);
    assert_eq!(linhas[0].parte, parte(0));
    assert_eq!(linhas[0].sugestao, None);
    assert_eq!(linhas[0].triangulos, 24);
    assert_eq!(linhas[1].parte, corpo(0, 0));
    assert_eq!(linhas[1].profundidade, 1);
    assert_eq!(linhas[1].triangulos, 12);
    assert_eq!(linhas[2].sugestao, Some(1));
}

#[test]
fn a_arvore_do_gltf_traz_nomes_filhos_malhas_e_triangulos() {
    let mut s = Sessao::nova();
    let bytes = glb(
        &[
            json!({"name": "Armario", "children": [1, 2], "translation": [0.0, 0.0, 0.0]}),
            json!({"name": "Lateral", "mesh": 0}),
            json!({"name": "Grupo", "children": [3]}),
            json!({"mesh": 0, "translation": [1.0, 0.0, 0.0]}),
        ],
        &[0],
    );
    let i = s
        .preparar_importacao(&bytes, "arm.glb", &SemRecursos)
        .unwrap();
    let linhas = i.linhas();
    assert_eq!(linhas.len(), 4);
    assert_eq!(linhas[0].nome, "Armario");
    assert_eq!(linhas[0].filhos, vec![1, 2]);
    assert!(!linhas[0].tem_malha);
    assert_eq!(linhas[0].triangulos, 0);
    assert_eq!(linhas[1].nome, "Lateral");
    assert_eq!(linhas[1].profundidade, 1);
    assert!(linhas[1].tem_malha);
    assert_eq!(linhas[1].triangulos, 12);
    assert_eq!(linhas[2].profundidade, 1);
    assert_eq!(linhas[3].profundidade, 2);
    // Nó sem nome e com malha: "Peça N" na sugestão.
    assert_eq!(i.sugestoes()[1].nome, "Peça 2");
    assert_eq!(linhas[1].sugestao, Some(0));
    assert_eq!(linhas[3].sugestao, Some(1));
}

// ---------------------------------------------------------------- unidade

#[test]
fn unidade_do_obj_em_cm_e_m_muda_as_medidas_e_o_tamanho_total() {
    let mut s = Sessao::nova();
    // O arquivo tem 60 × 40 × 1,8 (em cm seria o painel de 600 × 400 × 18 mm).
    let obj = Obj::novo().objeto("P").caixa([0.0; 3], 60.0, 40.0, 1.8);
    let mut i = preparar(&mut s, &obj);
    assert!(!i.unidade_informada() && i.pode_trocar_unidade());
    assert_eq!(i.mm_por_unidade(), 1.0);
    assert_eq!(i.nome_da_unidade(), Some("mm"));
    assert_eq!(i.tamanho_total_texto(), "0,06 m × 0,00 m × 0,04 m");
    // Em mm, 1,8 mm de espessura está fora do limite.
    assert!(i.sugestoes()[0].travada);

    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.nome_da_unidade(), Some("cm"));
    assert_eq!(medidas(&i), vec![[600.0, 400.0, 18.0]]);
    // O OBJ é Y para cima: largura (x) × profundidade (y do mundo = -z do arquivo) × altura.
    assert_eq!(i.tamanho_total_texto(), "0,60 m × 0,02 m × 0,40 m");
    assert!(i.sugestoes()[0].marcada);

    i.definir_unidade(1000.0).unwrap();
    assert_eq!(i.nome_da_unidade(), Some("m"));
    assert_eq!(medidas(&i), vec![[60000.0, 40000.0, 1800.0]]);
    assert_eq!(i.tamanho_total_texto(), "60,00 m × 1,80 m × 40,00 m");
    assert!(i.sugestoes()[0].travada, "1800 mm de espessura");

    i.definir_unidade(25.4).unwrap();
    assert_eq!(i.nome_da_unidade(), Some("pol"));
    assert_eq!(medidas(&i), vec![[1524.0, 1016.0, 45.7]]);
    assert!(i.sugestoes()[0].travada, "45,7 mm passa dos 40 mm");

    // A leitura é de verdade (não só uma conta): valores inválidos são recusados.
    assert!(matches!(
        i.definir_unidade(0.0),
        Err(ErroImportar::UnidadeInvalida)
    ));
    assert!(matches!(
        i.definir_unidade(f64::NAN),
        Err(ErroImportar::UnidadeInvalida)
    ));
}

#[test]
fn trocar_a_unidade_mantem_as_escolhas_por_parte() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("A")
        .caixa([0.0; 3], 60.0, 40.0, 1.8)
        .objeto("B")
        .caixa([100.0, 0.0, 0.0], 60.0, 40.0, 1.5);
    let mut i = preparar(&mut s, &obj);
    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.marcadas(), 2);
    assert!(i.marcar(parte(0), false));
    assert!(i.girar_veio(parte(1)));
    assert_eq!(i.sugestoes()[1].veio, Veio::Largura);

    i.definir_unidade(25.4).unwrap();
    // Em polegadas A passa dos 40 mm (travada, mesmo com a escolha); B também.
    i.definir_unidade(10.0).unwrap();
    assert!(!i.sugestoes()[0].marcada, "A continua desmarcada");
    assert!(!i.sugestoes()[0].travada);
    assert!(i.sugestoes()[1].marcada);
    assert!(i.sugestoes()[1].veio_girado);
    assert_eq!(i.sugestoes()[1].veio, Veio::Largura);
}

/// D2: os corpos soltos dependem da unidade (a solda de 0,03 mm vem depois da escala). Trocar
/// a unidade muda os índices dos corpos, mas as escolhas da pessoa acompanham o corpo.
/// Um objeto só com A, um "cisco" de 0,02 unidade (some na solda quando a unidade é mm, e é um
/// corpo em cm), B e C (a de 60 de largura, para ser reconhecida).
fn armario_com_cisco() -> Obj {
    Obj::novo()
        .objeto("Armario")
        .caixa([0.0, 0.0, 0.0], 100.0, 50.0, 3.5)
        .caixa([150.0, 0.0, 0.0], 0.02, 0.02, 0.02)
        .caixa([200.0, 0.0, 0.0], 100.0, 50.0, 3.5)
        .caixa([400.0, 0.0, 0.0], 100.0, 60.0, 3.5)
}

/// A sugestão cuja largura (em mm) é `largura`.
fn sugestao_de_largura(i: &Importacao, largura: f64) -> &editor::Sugestao {
    i.sugestoes()
        .iter()
        .find(|s| (s.largura_mm - largura).abs() < 1e-9)
        .unwrap_or_else(|| panic!("sem sugestão de largura {largura}"))
}

#[test]
fn trocar_a_unidade_mantem_as_escolhas_no_corpo_certo_mesmo_com_indices_deslocados() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &armario_com_cisco());
    assert_eq!(
        i.cena().nos[0].corpos.len(),
        3,
        "em mm o cisco some na solda"
    );
    let c_em_mm = sugestao_de_largura(&i, 60.0).alvo;
    assert!(i.marcar(c_em_mm, false));
    assert!(i.girar_veio(c_em_mm));

    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.cena().nos[0].corpos.len(), 4, "em cm o cisco é um corpo");
    let c = sugestao_de_largura(&i, 600.0);
    assert!(
        !c.marcada && c.veio_girado,
        "C continua desmarcada e girada: {c:?}"
    );
    let outras: Vec<_> = i
        .sugestoes()
        .iter()
        .filter(|g| g.alvo != c.alvo && !g.travada && (!g.marcada || g.veio_girado))
        .map(|g| g.alvo)
        .collect();
    assert!(outras.is_empty(), "as escolhas foram parar em {outras:?}");
    assert!(i.avisos_das_escolhas().is_empty());

    // E de volta a mm: o cisco some de novo, e C continua sendo C.
    i.definir_unidade(1.0).unwrap();
    let c = sugestao_de_largura(&i, 60.0);
    assert!(!c.marcada && c.veio_girado);
    assert_eq!(i.marcadas(), 2);
}

#[test]
fn a_identidade_da_parte_acha_o_corpo_depois_de_trocar_a_unidade() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &armario_com_cisco());
    let c = sugestao_de_largura(&i, 60.0).alvo;
    let id = i.identidade_da_parte(c).unwrap();
    assert_eq!(c, corpo(0, 2));
    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.parte_da_identidade(id), Some(corpo(0, 3)));
}

#[test]
fn gltf_diz_a_unidade_e_nao_se_troca() {
    let mut s = Sessao::nova();
    let bytes = glb_girado();
    let mut i = s
        .preparar_importacao(&bytes, "p.glb", &SemRecursos)
        .unwrap();
    assert!(i.unidade_informada() && !i.pode_trocar_unidade());
    assert_eq!(i.mm_por_unidade(), 1000.0);
    assert_eq!(i.nome_da_unidade(), Some("m"));
    assert_eq!(i.unidade_escolhida(), None);
    assert!(matches!(
        i.definir_unidade(10.0),
        Err(ErroImportar::UnidadeInformadaNoArquivo)
    ));
    assert_eq!(medidas(&i), vec![[600.0, 400.0, 18.0]]);
    assert_eq!(i.sugestoes()[0].nome, "Prateleira");
    // Sem textura, sem veio.
    assert_eq!(i.sugestoes()[0].veio, Veio::Indiferente);
}

/// R1: o tamanho total (que a tela pede a cada evento) é calculado uma vez por leitura, e não
/// refaz a malha do modelo a cada chamada.
#[test]
fn o_tamanho_total_e_calculado_uma_vez_por_leitura() {
    let mut obj = Obj::novo();
    for k in 0..300 {
        obj = obj.objeto(&format!("P{k}")).caixa(
            [f64::from(k) * 700.0, 0.0, 0.0],
            600.0,
            400.0,
            18.0,
        );
    }
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &obj);
    let t0 = std::time::Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(i.tamanho_total_texto());
    }
    let mil_chamadas = t0.elapsed();
    println!("R1 (debug): 300 nós, 1000 chamadas de tamanho_total_texto: {mil_chamadas:?}");
    assert!(
        mil_chamadas.as_millis() < 100,
        "1000 chamadas levaram {mil_chamadas:?}: o tamanho está sendo refeito a cada chamada"
    );
    assert_eq!(i.tamanho_total_texto(), "209,90 m × 0,02 m × 0,40 m");
    // Trocar a unidade refaz o cálculo (uma vez).
    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.tamanho_total_texto(), "2099,00 m × 0,18 m × 4,00 m");
}

// ---------------------------------------------------------------- unidade: quem pode trocar

/// Um Collada com um painel de 0,6 × 0,4 × 0,018 (metros), com o `asset` dado.
fn collada_com_asset(asset: &str) -> String {
    use collada_comum::{Primitiva, cena_com, documento, geometria};
    documento(
        asset,
        &format!(
            "<library_geometries>{}</library_geometries>{}",
            geometria(
                "p",
                &[([0.0; 3], [0.6, 0.4, 0.018])],
                Primitiva::Triangulos,
                None
            ),
            cena_com("<node id=\"n\" name=\"Painel\"><instance_geometry url=\"#p\"/></node>")
        ),
    )
}

/// D3: o Collada sem `<unit>` vale 1 metro pela especificação. A tela só mostra a unidade:
/// o seletor só existe onde trocar tem efeito (OBJ e 3DS).
#[test]
fn collada_sem_unit_vale_1_m_e_nao_oferece_trocar_a_unidade() {
    let mut s = Sessao::nova();
    let xml = collada_com_asset("<up_axis>Z_UP</up_axis>");
    let mut i = s
        .preparar_importacao(xml.as_bytes(), "painel.dae", &SemRecursos)
        .unwrap();
    assert!(!i.pode_trocar_unidade(), "trocar não teria efeito nenhum");
    assert!(i.unidade_e_padrao_do_formato());
    assert_eq!(i.mm_por_unidade(), 1000.0);
    assert_eq!(i.nome_da_unidade(), Some("m"));
    assert!(matches!(
        i.definir_unidade(1.0),
        Err(ErroImportar::UnidadeInformadaNoArquivo)
    ));
    assert_eq!(i.mm_por_unidade(), 1000.0, "continua em 1 m");
    // As medidas são as de 0,6 m × 0,4 m × 18 mm; grava como hoje.
    assert_eq!(medidas(&i), vec![[600.0, 400.0, 18.0]]);
    assert_eq!(i.unidade_escolhida(), Some(1000.0));
}

#[test]
fn collada_com_unit_diz_a_unidade_e_nao_se_troca() {
    let mut s = Sessao::nova();
    let xml = collada_com_asset(collada_comum::ASSET_MM);
    let mut i = s
        .preparar_importacao(xml.as_bytes(), "painel.dae", &SemRecursos)
        .unwrap();
    assert!(i.unidade_informada() && !i.pode_trocar_unidade());
    assert!(!i.unidade_e_padrao_do_formato());
    assert!(i.definir_unidade(10.0).is_err());
}

#[test]
fn so_obj_e_3ds_oferecem_trocar_a_unidade() {
    let mut s = Sessao::nova();
    let obj = preparar(&mut s, &painel_obj());
    assert!(obj.pode_trocar_unidade());
    let bytes = tres_ds_comum::arquivo(
        &[tres_ds_comum::painel("P", [0.0; 3], 600.0, 400.0, 18.0)],
        &[],
    );
    let mut i3 = s
        .preparar_importacao(&bytes, "p.3ds", &SemRecursos)
        .unwrap();
    assert!(i3.pode_trocar_unidade() && !i3.unidade_e_padrao_do_formato());
    i3.definir_unidade(10.0).unwrap();
    assert_eq!(i3.mm_por_unidade(), 10.0);
    let gltf = s
        .preparar_importacao(&glb_girado(), "p.glb", &SemRecursos)
        .unwrap();
    assert!(!gltf.pode_trocar_unidade() && !gltf.unidade_e_padrao_do_formato());
}

// ---------------------------------------------------------------- veio

#[test]
fn girar_o_veio_troca_comprimento_e_largura_e_nao_mexe_no_indiferente() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &painel_obj());
    assert_eq!(i.sugestoes()[0].veio, Veio::Comprimento);
    assert!(i.girar_veio(parte(0)));
    assert_eq!(i.sugestoes()[0].veio, Veio::Largura);
    assert!(i.sugestoes()[0].veio_girado);
    assert!(i.girar_veio(parte(0)));
    assert_eq!(i.sugestoes()[0].veio, Veio::Comprimento);
    assert!(!i.sugestoes()[0].veio_girado);
    // Parte inexistente.
    assert!(!i.girar_veio(parte(7)));

    // Sem textura (o prisma não tem material): Indiferente não gira.
    let sem = Obj::novo().prisma(
        &[[0.0, 0.0], [600.0, 0.0], [600.0, 400.0], [0.0, 400.0]],
        18.0,
    );
    let mut i2 = preparar(&mut s, &sem);
    assert_eq!(i2.sugestoes()[0].veio, Veio::Indiferente);
    assert!(!i2.girar_veio(parte(0)));
    assert!(!i2.sugestoes()[0].veio_girado);
}

#[test]
fn girar_o_veio_do_material_gira_so_as_marcadas_daquele_material() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("A")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .objeto("B")
        .caixa([1000.0, 0.0, 0.0], 600.0, 400.0, 18.0)
        .objeto("C")
        .caixa([2000.0, 0.0, 0.0], 180.0, 180.0, 180.0);
    let mut i = preparar(&mut s, &obj);
    assert!(i.marcar(parte(1), false));
    // Só A está marcada e tem veio; C está travada.
    assert_eq!(i.girar_veio_do_material(Some(0)), 1);
    assert!(i.sugestoes()[0].veio_girado);
    assert!(!i.sugestoes()[1].veio_girado, "B está desmarcada");
    assert!(!i.sugestoes()[2].veio_girado, "C está travada");
    // Outro material: ninguém.
    assert_eq!(i.girar_veio_do_material(Some(7)), 0);
    assert_eq!(i.girar_veio_do_material(None), 0);
}

#[test]
fn veio_ao_longo_da_largura_quando_a_textura_corre_no_lado_curto() {
    let mut s = Sessao::nova();
    // O lado maior (comprimento) é o Y; a textura corre em X: veio na largura.
    let obj = Obj::novo().objeto("P").caixa([0.0; 3], 400.0, 600.0, 18.0);
    let i = preparar(&mut s, &obj);
    assert_eq!(
        medidas(&i),
        vec![[600.0, 400.0, 18.0]],
        "o comprimento é o lado maior"
    );
    assert_eq!(i.sugestoes()[0].veio, Veio::Largura);
}

// ---------------------------------------------------------- trocar por outro arquivo

#[test]
fn troca_com_chapas_livres_e_recusada_e_nao_deixa_nada_solto() {
    // O "como entra" da tela vale para a troca: a troca só entra como bloco (decoração). Com chapas
    // livres escolhidas, nada é importado (não sobra chapa solta no projeto).
    let mut s = Sessao::nova();
    let i1 = preparar(&mut s, &painel_obj());
    let r1 = s.confirmar_importacao(&i1, ComoEntra::Decoracao).unwrap();
    let antigo = r1.decoracao.unwrap();
    let outro = Obj::novo()
        .objeto("Cubo")
        .caixa([0.0; 3], 300.0, 300.0, 300.0);
    let i2 = preparar(&mut s, &outro);
    let malhas_antes = s.projeto().malhas().len();
    let recursos_antes = s.projeto().recursos().len();
    let passos_antes = s.historico().passos_desfazer();
    let erro = s
        .trocar_por_arquivo_importado(antigo, &i2, ComoEntra::ChapasLivres)
        .unwrap_err();
    assert!(matches!(erro, ErroImportar::TrocaSoDeBloco), "{erro:?}");
    assert_eq!(s.projeto().malhas().len(), malhas_antes);
    assert_eq!(s.projeto().recursos().len(), recursos_antes);
    assert_eq!(s.historico().passos_desfazer(), passos_antes);
}

#[test]
fn a_marca_de_troca_nao_sobrevive_a_importacao_comum() {
    // "Trocar por outro arquivo" deixa o bloco à espera; uma importação comum que chega antes da
    // troca entra como bloco novo, não troca o bloco em quarentena, e tira a marca.
    let mut s = Sessao::nova();
    let i1 = preparar(&mut s, &painel_obj());
    let antigo = s
        .confirmar_importacao(&i1, ComoEntra::Decoracao)
        .unwrap()
        .decoracao
        .unwrap();
    assert_eq!(s.troca_pendente(), None);
    s.pedir_troca(antigo);
    assert_eq!(s.troca_pendente(), Some(antigo));
    let outro = Obj::novo()
        .objeto("Cubo")
        .caixa([0.0; 3], 300.0, 300.0, 300.0);
    let i2 = preparar(&mut s, &outro);
    let recurso_antes = s.projeto().malhas().obter(antigo).unwrap().recurso;
    s.confirmar_importacao(&i2, ComoEntra::Decoracao).unwrap();
    assert_eq!(s.troca_pendente(), None);
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(
        s.projeto().malhas().obter(antigo).unwrap().recurso,
        recurso_antes
    );
}

#[test]
fn a_marca_de_troca_sai_quando_a_troca_da_certo_e_fica_quando_falha() {
    let mut s = Sessao::nova();
    let i1 = preparar(&mut s, &painel_obj());
    let antigo = s
        .confirmar_importacao(&i1, ComoEntra::Decoracao)
        .unwrap()
        .decoracao
        .unwrap();
    let outro = Obj::novo()
        .objeto("Cubo")
        .caixa([0.0; 3], 300.0, 300.0, 300.0);
    let i2 = preparar(&mut s, &outro);
    s.pedir_troca(antigo);
    // Recusada (chapas livres): a tela continua aberta com o erro, então a marca fica.
    assert!(
        s.trocar_por_arquivo_importado(antigo, &i2, ComoEntra::ChapasLivres)
            .is_err()
    );
    assert_eq!(s.troca_pendente(), Some(antigo));
    s.trocar_por_arquivo_importado(antigo, &i2, ComoEntra::Decoracao)
        .unwrap();
    assert_eq!(s.troca_pendente(), None);
}

#[test]
fn a_troca_levada_pela_leitura_nao_se_perde_com_um_clique_recusado() {
    // S4: o alvo da troca vai junto da leitura do arquivo, não fica numa marca global da sessão. Depois
    // que a leitura o leva, um cancelamento vindo de um clique recusado em "Trazer arquivo" não tem o
    // que tirar, e a tela troca o bloco (não entra como bloco novo).
    let mut s = Sessao::nova();
    let i1 = preparar(&mut s, &painel_obj());
    let antigo = s
        .confirmar_importacao(&i1, ComoEntra::Decoracao)
        .unwrap()
        .decoracao
        .unwrap();
    let outro = Obj::novo()
        .objeto("Cubo")
        .caixa([0.0; 3], 300.0, 300.0, 300.0);
    let i2 = preparar(&mut s, &outro);
    s.pedir_troca(antigo);
    let levada = s.tomar_troca_pendente();
    assert_eq!(levada, Some(antigo));
    assert_eq!(s.troca_pendente(), None, "a marca saiu da sessão");
    assert_eq!(
        s.tomar_troca_pendente(),
        None,
        "não há o que levar duas vezes"
    );
    // O clique recusado: não encontra marca nenhuma para apagar.
    s.cancelar_troca();
    let alvo = levada.expect("a leitura levou o alvo");
    s.trocar_por_arquivo_importado(alvo, &i2, ComoEntra::Decoracao)
        .unwrap();
    assert_eq!(s.projeto().malhas().len(), 1, "troca, e não bloco novo");
    assert!(s.projeto().malhas().obter(antigo).is_some());
}

#[test]
fn cancelar_a_troca_tira_a_marca() {
    let mut s = Sessao::nova();
    let i1 = preparar(&mut s, &painel_obj());
    let antigo = s
        .confirmar_importacao(&i1, ComoEntra::Decoracao)
        .unwrap()
        .decoracao
        .unwrap();
    s.pedir_troca(antigo);
    s.cancelar_troca();
    assert_eq!(s.troca_pendente(), None);
}

#[test]
fn trocar_por_arquivo_mantem_o_bloco_e_troca_o_recurso_em_dois_passos_de_desfazer() {
    let mut s = Sessao::nova();
    let i1 = preparar(&mut s, &painel_obj());
    let r1 = s.confirmar_importacao(&i1, ComoEntra::Decoracao).unwrap();
    let antigo = r1.decoracao.unwrap();
    let (recurso_antes, posicao_antes, nome_antes) = {
        let m = s.projeto().malhas().obter(antigo).unwrap();
        (m.recurso, m.posicao, m.nome.clone())
    };

    // Outro arquivo (um cubo de 300 mm) vai para o lugar do bloco.
    let outro = Obj::novo()
        .objeto("Cubo")
        .caixa([0.0; 3], 300.0, 300.0, 300.0);
    let i2 = preparar(&mut s, &outro);
    s.trocar_por_arquivo_importado(antigo, &i2, ComoEntra::Decoracao)
        .unwrap();

    // O bloco é o mesmo (id, nome, posição); o recurso é o do cubo; e o bloco novo saiu.
    assert_eq!(s.projeto().malhas().len(), 1);
    let m = s.projeto().malhas().obter(antigo).unwrap();
    assert_eq!(m.nome, nome_antes);
    assert_eq!(m.posicao, posicao_antes);
    assert_ne!(m.recurso, recurso_antes, "o recurso mudou");
    assert!(s.projeto().recursos().contem(m.recurso));
    // O recurso da caixa antiga, sem uso, saiu do projeto.
    assert!(!s.projeto().recursos().contem(recurso_antes));
    // A malha da decoração agora é a do cubo (300 mm de cada lado, não os 600 x 400 x 18 de antes).
    let pontos = vertices_de_decoracoes(&mut s);
    let faixa = |k: usize| {
        let (lo, hi) = pontos
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                (a.min(p[k]), b.max(p[k]))
            });
        hi - lo
    };
    for k in 0..3 {
        assert!((faixa(k) - 300.0).abs() < 1e-3, "eixo {k}: {}", faixa(k));
    }

    // Dois passos de desfazer voltam ao bloco original, com a caixa antiga.
    s.desfazer().unwrap();
    assert_eq!(
        s.projeto().malhas().len(),
        2,
        "o desfazer da troca devolve o bloco novo"
    );
    s.desfazer().unwrap();
    assert_eq!(s.projeto().malhas().len(), 1);
    let m = s.projeto().malhas().obter(antigo).unwrap();
    assert_eq!(m.recurso, recurso_antes);
    assert!(s.projeto().recursos().contem(recurso_antes));
}

// ---------------------------------------------------------------- confirmar

#[test]
fn confirmar_como_decoracao_poe_a_decoracao_e_nao_cria_chapas() {
    let mut s = Sessao::nova();
    let i = preparar(&mut s, &painel_obj());
    let r = s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    assert!(r.decoracao.is_some() && r.movel.is_none() && r.chapas.is_empty());
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().moveis().len(), 0);
    assert_eq!(s.projeto().chapas().len(), 0);
    assert_eq!(s.projeto().materiais().len(), 0);
    assert_eq!(s.projeto().recursos().len(), 1);
    let (_, m) = s.projeto().malhas().iter().next().unwrap();
    assert!(m.partes_ocultas.is_empty());
    assert_eq!(m.mm_por_unidade, None);
    assert_eq!(m.nome, "modelo");
    assert!(s.mensagem().contains("modelo.obj"));
    s.projeto().validar().unwrap();
    // A transação tem o nome da importação.
    let registro = s.tomar_registros().pop().unwrap();
    assert_eq!(registro.nome, "Importar modelo");
}

#[test]
fn importar_decoracao_continua_sendo_o_atalho_de_preparar_e_confirmar() {
    let mut s = Sessao::nova();
    let id = s
        .importar_decoracao(painel_obj().bytes(), "a/painel.obj", &fonte())
        .unwrap();
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().obter(id).unwrap().nome, "painel");
    assert!(s.desfazer().is_some());
    assert_eq!(s.projeto().malhas().len(), 0);
}

#[test]
fn chapas_livres_criam_um_movel_livre_com_as_chapas_marcadas() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Lateral")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .objeto("Prateleira")
        .caixa([1000.0, 0.0, 0.0], 500.0, 300.0, 15.0);
    let i = preparar(&mut s, &obj);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(r.chapas.len(), 2);
    assert!(r.decoracao.is_none(), "tudo virou chapa: sem decoração");
    assert_eq!(s.projeto().malhas().len(), 0);
    assert_eq!(s.projeto().recursos().len(), 0, "nem recurso");
    assert!(s.arquivos_dos_recursos().is_empty());
    assert!(s.cenas_importadas().is_empty());

    let movel_id = r.movel.unwrap();
    let movel = s.projeto().obter(movel_id).unwrap();
    assert!(movel.receita.is_none(), "móvel livre");
    assert_eq!(movel.nome, "modelo");
    let ambiente = s.projeto().ambientes().iter().next().unwrap().0;
    assert_eq!(movel.ambiente, ambiente);

    let lateral = s.projeto().obter(r.chapas[0]).unwrap();
    assert_eq!(lateral.movel, movel_id);
    assert_eq!(lateral.origem, Origem::Manual);
    assert_eq!(lateral.papel, Papel::Outro("Lateral".into()));
    assert_eq!(lateral.nome_exibido(), "Lateral");
    assert_eq!(lateral.comprimento, mm(600.0));
    assert_eq!(lateral.largura, mm(400.0));
    assert_eq!(lateral.espessura, mm(18.0));
    assert_eq!(lateral.veio, Veio::Comprimento);
    assert!(lateral.usinagens.is_empty());
    let prateleira = s.projeto().obter(r.chapas[1]).unwrap();
    assert_eq!(prateleira.espessura, mm(15.0));
    assert!(lateral.posicao.e_rotacao());

    // O móvel foi posto onde a decoração ficaria (assentado no piso, sem obra antes).
    assert_eq!(s.selecao().len(), 1);
    assert!(s.mensagem().contains("2 chapas livres"), "{}", s.mensagem());
    s.projeto().validar().unwrap();
}

#[test]
fn a_chapa_cai_exatamente_onde_estava_a_geometria_importada_no_obj() {
    // Duas sessões vazias com o mesmo arquivo: a decoração e as chapas ficam no mesmo lugar.
    let obj = Obj::novo()
        .objeto("A")
        .caixa([10.0, 20.0, 30.0], 600.0, 400.0, 18.0)
        .objeto("B")
        .caixa([1000.0, 0.0, 0.0], 18.0, 700.0, 450.0);
    let mut a = Sessao::nova();
    let i = preparar(&mut a, &obj);
    a.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let esperado = vertices_de_decoracoes(&mut a);
    assert_eq!(esperado.len(), 16);

    let mut b = Sessao::nova();
    let i = preparar(&mut b, &obj);
    b.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let chapas = vertices_de_chapas(&mut b);
    assert_eq!(chapas.len(), 16);
    mesmos_pontos(&chapas, &esperado, 0.1);
}

#[test]
fn a_chapa_cai_onde_estava_a_geometria_em_gltf_y_para_cima_com_no_girado() {
    let bytes = glb_girado();
    let mut a = Sessao::nova();
    let i = a
        .preparar_importacao(&bytes, "p.glb", &SemRecursos)
        .unwrap();
    a.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let esperado = vertices_de_decoracoes(&mut a);
    assert_eq!(esperado.len(), 8);

    let mut b = Sessao::nova();
    let i = b
        .preparar_importacao(&bytes, "p.glb", &SemRecursos)
        .unwrap();
    let r = b.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    // A rotação da chapa é rotação de verdade (ortonormal, determinante +1).
    let chapa = b.projeto().obter(r.chapas[0]).unwrap();
    assert!(chapa.posicao.e_rotacao(), "{:?}", chapa.posicao);
    b.projeto().validar().unwrap();
    let chapas = vertices_de_chapas(&mut b);
    mesmos_pontos(&chapas, &esperado, 0.1);
}

#[test]
fn a_chapa_acompanha_a_transformacao_acumulada_de_pai_e_filho() {
    let bytes = glb(
        &[
            json!({
                "name": "Pai", "children": [1],
                "translation": [2.0, 1.0, 0.5],
                "rotation": quaternion([0.0, 1.0, 0.0], 25.0),
            }),
            json!({
                "name": "Filho", "mesh": 0,
                "translation": [0.3, 0.2, 0.1],
                "rotation": quaternion([1.0, 0.0, 1.0], 62.0),
            }),
        ],
        &[0],
    );
    let mut a = Sessao::nova();
    let i = a
        .preparar_importacao(&bytes, "p.glb", &SemRecursos)
        .unwrap();
    a.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let esperado = vertices_de_decoracoes(&mut a);
    let mut b = Sessao::nova();
    let i = b
        .preparar_importacao(&bytes, "p.glb", &SemRecursos)
        .unwrap();
    b.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    mesmos_pontos(&vertices_de_chapas(&mut b), &esperado, 0.1);
}

#[test]
fn a_chapa_cai_no_lugar_com_a_unidade_trocada_e_com_obra_existente() {
    // Já há obra no projeto: a decoração vai para o lado dela; a chapa vai junto.
    let obj = Obj::novo()
        .objeto("P")
        .caixa([1.0, 2.0, 3.0], 60.0, 40.0, 1.8);
    let mut a = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let mut i = preparar(&mut a, &obj);
    i.definir_unidade(10.0).unwrap();
    a.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let esperado = vertices_de_decoracoes(&mut a);

    let mut b = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let mut i = preparar(&mut b, &obj);
    i.definir_unidade(10.0).unwrap();
    b.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let ids_novos: Vec<_> = b
        .cena()
        .objetos
        .iter()
        .filter(|o| o.nome == "P")
        .map(|o| o.malha.posicoes.clone())
        .collect();
    assert_eq!(ids_novos.len(), 1);
    mesmos_pontos(&ids_novos[0], &esperado, 0.1);
    b.projeto().validar().unwrap();
}

#[test]
fn materiais_provisorios_um_por_material_e_espessura_sem_duplicar() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("A")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .objeto("B")
        .caixa([1000.0, 0.0, 0.0], 500.0, 300.0, 18.0)
        .objeto("C")
        .caixa([2000.0, 0.0, 0.0], 500.0, 300.0, 15.0);
    let i = preparar(&mut s, &obj);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let m = materiais(&s);
    assert_eq!(m.len(), 2, "{m:?}");
    assert!(m.contains(&(
        "Importado · Madeira · 18 mm".into(),
        "IMPORTADO-1".into(),
        mm(18.0),
        true
    )));
    assert!(m.contains(&(
        "Importado · Madeira · 15 mm".into(),
        "IMPORTADO-2".into(),
        mm(15.0),
        true
    )));
    let a = s.projeto().obter(r.chapas[0]).unwrap().material;
    let b = s.projeto().obter(r.chapas[1]).unwrap().material;
    let c = s.projeto().obter(r.chapas[2]).unwrap().material;
    assert_eq!(a, b, "mesmo material e espessura: um só");
    assert_ne!(a, c);
    let material = s.projeto().obter(a).unwrap();
    assert_eq!(material.cor, Some([128, 64, 32]));
    match &material.tipo {
        TipoMaterial::Chapa {
            comprimento,
            largura,
            refilo,
            ..
        } => {
            assert_eq!(*comprimento, mm(2750.0));
            assert_eq!(*largura, mm(1850.0));
            assert_eq!(*refilo, Medida::ZERO);
        }
        outro => panic!("{outro:?}"),
    }

    // Importar de novo reaproveita os provisórios (e cria outro móvel).
    let i = preparar(&mut s, &obj);
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(materiais(&s).len(), 2);
    assert_eq!(s.projeto().moveis().len(), 2);
    assert_eq!(s.projeto().chapas().len(), 6);
    s.projeto().validar().unwrap();
}

#[test]
fn material_sem_nome_no_modelo_e_sem_veio_vira_provisorio_sem_veio() {
    let mut s = Sessao::nova();
    let obj = Obj::novo().prisma(
        &[[0.0, 0.0], [600.0, 0.0], [600.0, 400.0], [0.0, 400.0]],
        18.0,
    );
    let i = preparar(&mut s, &obj);
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(
        materiais(&s),
        vec![(
            "Importado · Sem material · 18 mm".into(),
            "IMPORTADO-1".into(),
            mm(18.0),
            false
        )]
    );
    let (_, m): (Id<Material>, &Material) = s.projeto().materiais().iter().next().unwrap();
    assert_eq!(m.cor, None);
}

// ---------------------------------------------------------------- materiais provisórios: veio e identidade

/// D1: um provisório já existente, sem veio, não serve a uma chapa com veio (o plano de corte
/// giraria a peça): cria-se outro, com o nome distinguível, e o terceiro import o reaproveita.
#[test]
fn provisorio_sem_veio_nao_e_reaproveitado_para_chapa_com_veio() {
    let mut s = Sessao::nova();
    let a = Obj::novo()
        .objeto("Tampo")
        .caixa([0.0; 3], 600.0, 400.0, 18.0);
    let i = preparar_com_mtl(&mut s, &a, MTL_LISO);
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let b = Obj::novo()
        .objeto("Porta")
        .caixa([0.0; 3], 700.0, 450.0, 18.0);
    let i = preparar_com_mtl(&mut s, &b, MTL);
    assert_eq!(i.sugestoes()[0].veio, Veio::Comprimento);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let chapa = s.projeto().obter(r.chapas[0]).unwrap();
    let material = s.projeto().obter(chapa.material).unwrap();
    assert!(
        matches!(material.tipo, TipoMaterial::Chapa { tem_veio: true, .. }),
        "a chapa com veio {:?} ficou no material '{}' sem veio",
        chapa.veio,
        material.nome
    );
    assert_eq!(material.nome, "Importado · Madeira · 18 mm · com veio");
    let m = materiais(&s);
    assert_eq!(m.len(), 2, "{m:?}");
    assert!(m.contains(&(
        "Importado · Madeira · 18 mm".into(),
        "IMPORTADO-1".into(),
        mm(18.0),
        false
    )));
    // Uma terceira importação com veio reaproveita o "com veio"; uma sem veio, o primeiro.
    let i = preparar_com_mtl(&mut s, &b, MTL);
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let i = preparar_com_mtl(&mut s, &a, MTL_LISO);
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(materiais(&s).len(), 2);
    s.projeto().validar().unwrap();
}

/// D1 no sentido contrário: o provisório com veio vem primeiro; a chapa sem veio ganha o
/// "sem veio" (um material com veio não é o que ela pede).
#[test]
fn provisorio_com_veio_nao_e_reaproveitado_para_chapa_sem_veio() {
    let mut s = Sessao::nova();
    let b = Obj::novo()
        .objeto("Porta")
        .caixa([0.0; 3], 700.0, 450.0, 18.0);
    let i = preparar_com_mtl(&mut s, &b, MTL);
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let a = Obj::novo()
        .objeto("Tampo")
        .caixa([0.0; 3], 600.0, 400.0, 18.0);
    let i = preparar_com_mtl(&mut s, &a, MTL_LISO);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let chapa = s.projeto().obter(r.chapas[0]).unwrap();
    let material = s.projeto().obter(chapa.material).unwrap();
    assert!(matches!(
        material.tipo,
        TipoMaterial::Chapa {
            tem_veio: false,
            ..
        }
    ));
    assert_eq!(material.nome, "Importado · Madeira · 18 mm · sem veio");
    assert_eq!(materiais(&s).len(), 2);
}

/// M4: dois materiais diferentes do modelo com o mesmo nome (cores diferentes) não se fundem.
#[test]
fn materiais_de_mesmo_nome_no_modelo_nao_se_fundem() {
    let mut s = Sessao::nova();
    let malha = |material: usize| json!({"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": material}]});
    let bytes = glb_com_materiais(
        &[
            json!({"name": "A", "mesh": 0}),
            json!({"name": "B", "mesh": 1, "translation": [1.0, 0.0, 0.0]}),
            json!({"name": "C", "mesh": 0, "translation": [2.0, 0.0, 0.0]}),
        ],
        &[0, 1, 2],
        &json!([malha(0), malha(1)]),
        &json!([
            {"name": "Wood", "pbrMetallicRoughness": {"baseColorFactor": [1.0, 0.0, 0.0, 1.0]}},
            {"name": "Wood", "pbrMetallicRoughness": {"baseColorFactor": [0.0, 0.0, 1.0, 1.0]}}
        ]),
    );
    let i = s
        .preparar_importacao(&bytes, "w.glb", &SemRecursos)
        .unwrap();
    assert_eq!(i.sugestoes().len(), 3);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let material = |k: usize| {
        let id = s.projeto().obter(r.chapas[k]).unwrap().material;
        s.projeto().obter(id).unwrap()
    };
    assert_eq!(material(0).nome, "Importado · Wood · 18 mm");
    assert_eq!(material(1).nome, "Importado · Wood (2) · 18 mm");
    assert_eq!(material(0).cor, Some([255, 0, 0]));
    assert_eq!(material(1).cor, Some([0, 0, 255]));
    assert_eq!(
        s.projeto().obter(r.chapas[0]).unwrap().material,
        s.projeto().obter(r.chapas[2]).unwrap().material,
        "A e C são do mesmo material do modelo: um só provisório"
    );
    assert_eq!(materiais(&s).len(), 2);
    s.projeto().validar().unwrap();
}

#[test]
fn o_veio_girado_vai_para_a_chapa_e_para_o_material() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &painel_obj());
    assert!(i.girar_veio(parte(0)));
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(s.projeto().obter(r.chapas[0]).unwrap().veio, Veio::Largura);
    assert!(materiais(&s)[0].3, "o material provisório tem veio");
}

#[test]
fn o_que_nao_virou_chapa_continua_decoracao_com_as_partes_ocultas() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Painel")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .objeto("Cubo")
        .caixa([1000.0, 0.0, 0.0], 180.0, 180.0, 180.0);
    let i = preparar(&mut s, &obj);
    assert_eq!(i.marcadas(), 1);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(r.chapas.len(), 1);
    let malha_id = r.decoracao.expect("o cubo continua como decoração");
    let malha = s.projeto().obter(malha_id).unwrap();
    assert_eq!(malha.partes_ocultas, vec![parte(0)]);
    assert_eq!(s.projeto().recursos().len(), 1);
    // A cena só desenha o cubo na decoração (8 vértices) e a chapa à parte.
    assert_eq!(vertices_de_decoracoes(&mut s).len(), 8);
    assert_eq!(vertices_de_chapas(&mut s).len(), 8);
    let cena = s.cena();
    let deco = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }))
        .unwrap();
    // A caixa (seleção, fita) é só a do cubo: 180 mm de lado.
    assert!((deco.caixa.max[0] - deco.caixa.min[0] - 180.0).abs() < 1e-2);
    s.projeto().validar().unwrap();
}

#[test]
fn corpos_soltos_viram_chapas_e_o_resto_do_no_fica_como_decoracao() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Armario")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .caixa([1000.0, 0.0, 0.0], 180.0, 180.0, 180.0)
        .caixa([2000.0, 0.0, 0.0], 500.0, 300.0, 15.0);
    let mut i = preparar(&mut s, &obj);
    assert_eq!(i.sugestoes().len(), 3);
    assert!(i.sugestoes()[1].travada);
    assert!(i.marcar(corpo(0, 2), false));
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert_eq!(r.chapas.len(), 1);
    let malha = s.projeto().obter(r.decoracao.unwrap()).unwrap();
    assert_eq!(malha.partes_ocultas, vec![corpo(0, 0)]);
    // Sobram o cubo e o painel de 15 mm como decoração: 16 vértices.
    assert_eq!(vertices_de_decoracoes(&mut s).len(), 16);
}

#[test]
fn sem_nenhuma_marcada_chapas_livres_equivale_a_decoracao() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &painel_obj());
    i.marcar(parte(0), false);
    let r = s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    assert!(r.movel.is_none() && r.chapas.is_empty());
    assert!(r.decoracao.is_some());
    assert_eq!(s.projeto().moveis().len(), 0);
    assert!(
        s.projeto()
            .malhas()
            .iter()
            .next()
            .unwrap()
            .1
            .partes_ocultas
            .is_empty()
    );
}

#[test]
fn desfazer_e_refazer_levam_e_trazem_tudo_de_uma_vez() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Painel")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .objeto("Cubo")
        .caixa([1000.0, 0.0, 0.0], 180.0, 180.0, 180.0);
    let i = preparar(&mut s, &obj);
    let vazio = s.projeto().clone();
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let cheio = s.projeto().clone();
    assert_eq!(cheio.moveis().len(), 1);
    assert_eq!(cheio.chapas().len(), 1);
    assert_eq!(cheio.malhas().len(), 1);
    assert_eq!(cheio.materiais().len(), 1);
    assert_eq!(cheio.recursos().len(), 1);
    assert_eq!(cheio.ambientes().len(), 1);

    assert_eq!(s.desfazer().as_deref(), Some("Importar modelo"));
    assert_eq!(s.projeto(), &vazio);
    assert!(!s.pode_desfazer());
    assert_eq!(s.refazer().as_deref(), Some("Importar modelo"));
    assert_eq!(s.projeto(), &cheio);
    cheio.validar().unwrap();
    // A cena volta a ser desenhada depois do refazer (a sessão guardou a cena lida).
    assert_eq!(vertices_de_decoracoes(&mut s).len(), 8);
    assert_eq!(vertices_de_chapas(&mut s).len(), 8);
}

#[test]
fn confirmar_so_para_leitura_e_recusado() {
    let mut s = Sessao::nova();
    let i = preparar(&mut s, &painel_obj());
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.confirmar_importacao(&i, ComoEntra::Decoracao),
        Err(ErroImportar::SomenteLeitura)
    ));
    assert_eq!(s.projeto().malhas().len(), 0);
}

// ---------------------------------------------------------------- unidade no arquivo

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

#[test]
fn a_unidade_escolhida_e_as_partes_ocultas_sobrevivem_a_salvar_e_reabrir() {
    let mut s = Sessao::nova();
    // Em cm: painel de 600 × 400 × 18 mm e um cubo de 180 mm.
    let obj = Obj::novo()
        .objeto("Painel")
        .caixa([0.0; 3], 60.0, 40.0, 1.8)
        .objeto("Cubo")
        .caixa([100.0, 0.0, 0.0], 18.0, 18.0, 18.0);
    let mut i = preparar(&mut s, &obj);
    i.definir_unidade(10.0).unwrap();
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let (_, m) = s.projeto().malhas().iter().next().unwrap();
    // Versão limpa .glb já carrega a escala aplicada em metros.
    assert_eq!(m.mm_por_unidade, None);
    assert_eq!(m.partes_ocultas, vec![parte(0)]);
    // A impressão da parte oculta vai junto (12 triângulos de uma caixa).
    assert_eq!(m.impressoes_das_partes.len(), 1);
    assert_eq!(m.impressoes_das_partes[0].parte, parte(0));
    assert_eq!(m.impressoes_das_partes[0].triangulos, 12);
    assert!(m.impressoes_das_partes[0].caixa.is_some());
    let esperado = vertices_de_decoracoes(&mut s);
    assert_eq!(esperado.len(), 8);

    // Salvar: o projeto vai a JSON e volta (o arquivo real); os recursos vão como estão.
    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let recursos = recursos_do_arquivo(&s);
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(s2.cenas_importadas().len(), 1);
    let (_, m2) = s2.projeto().malhas().iter().next().unwrap();
    assert_eq!(m2.mm_por_unidade, None);
    assert_eq!(m2.partes_ocultas, vec![parte(0)]);
    // O cubo de 18 cm = 180 mm aparece do mesmo tamanho e no mesmo lugar.
    let depois = vertices_de_decoracoes(&mut s2);
    mesmos_pontos(&depois, &esperado, 1e-9);
    // E a chapa e o móvel livre vieram junto.
    assert_eq!(s2.projeto().chapas().len(), 1);
    assert_eq!(s2.projeto().moveis().len(), 1);
}

/// Importa um painel e um cubo (em cm) como chapa + decoração, e devolve o JSON do projeto e os
/// recursos do arquivo, para os testes de reabertura mexerem no JSON.
fn projeto_com_parte_oculta() -> (Sessao, serde_json::Value, BTreeMap<String, Vec<u8>>) {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Painel")
        .caixa([0.0; 3], 60.0, 40.0, 1.8)
        .objeto("Cubo")
        .caixa([100.0, 0.0, 0.0], 18.0, 18.0, 18.0);
    let mut i = preparar(&mut s, &obj);
    i.definir_unidade(10.0).unwrap();
    s.confirmar_importacao(&i, ComoEntra::ChapasLivres).unwrap();
    let json = serde_json::to_value(s.projeto()).unwrap();
    let recursos = recursos_do_arquivo(&s);
    (s, json, recursos)
}

/// Os JSON de `malhas` do projeto: o do primeiro (e único) objeto de malha.
fn primeira_malha(json: &mut serde_json::Value) -> &mut serde_json::Value {
    json["malhas"]
        .as_object_mut()
        .unwrap()
        .iter_mut()
        .next()
        .unwrap()
        .1
}

/// R3: se a impressão gravada não bate com o que o importador produz hoje, a parte NÃO se
/// esconde (a decoração fica inteira, duplicada sobre a chapa) e a abertura avisa qual
/// decoração pode estar duplicando uma chapa.
#[test]
fn impressao_adulterada_nao_esconde_a_parte_e_a_abertura_avisa() {
    let (_, mut json, recursos) = projeto_com_parte_oculta();
    primeira_malha(&mut json)["impressoes_das_partes"][0]["triangulos"] = json!(13);
    let projeto: modelo::Projeto = serde_json::from_value(json).unwrap();
    projeto.validar().unwrap();
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(
        avisos,
        vec![editor::AvisoAoAbrir::PartesOcultasNaoConferem {
            nome: "modelo".into(),
            quantidade: 1
        }]
    );
    let texto = avisos[0].to_string();
    assert!(
        texto.contains("modelo") && texto.contains("duplicada"),
        "{texto}"
    );
    // O painel (que seria escondido) aparece junto com o cubo: 16 vértices, e não 8.
    assert_eq!(vertices_de_decoracoes(&mut s2).len(), 16);
    // O projeto continua como estava (a parte continua listada como oculta no arquivo).
    let (_, m) = s2.projeto().malhas().iter().next().unwrap();
    assert_eq!(m.partes_ocultas, vec![parte(0)]);
}

/// R3: caixa deslocada com a mesma contagem de triângulos também não confere.
#[test]
fn impressao_com_a_caixa_em_outro_lugar_nao_confere() {
    let (_, mut json, recursos) = projeto_com_parte_oculta();
    let caixa = &mut primeira_malha(&mut json)["impressoes_das_partes"][0]["caixa"];
    let x = caixa[0].as_i64().unwrap();
    caixa[0] = json!(x + 500);
    let projeto: modelo::Projeto = serde_json::from_value(json).unwrap();
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(vertices_de_decoracoes(&mut s2).len(), 16);
}

/// R3: projeto de antes das impressões (sem o campo) esconde como sempre e não avisa.
#[test]
fn projeto_sem_impressoes_esconde_as_partes_como_antes() {
    let (_, mut json, recursos) = projeto_com_parte_oculta();
    primeira_malha(&mut json)
        .as_object_mut()
        .unwrap()
        .remove("impressoes_das_partes");
    let projeto: modelo::Projeto = serde_json::from_value(json).unwrap();
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(vertices_de_decoracoes(&mut s2).len(), 8);
}

/// R3: a impressão certa, recém-importada, esconde e não avisa (o caminho normal).
#[test]
fn impressao_gravada_pelo_proprio_importador_confere_ao_reabrir() {
    let (_, json, recursos) = projeto_com_parte_oculta();
    let projeto: modelo::Projeto = serde_json::from_value(json).unwrap();
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(vertices_de_decoracoes(&mut s2).len(), 8);
}

/// R4: `partes_ocultas` com muitas entradas não pode tornar cada montagem da cena lenta (o custo
/// era nós × ocultas): agora é nós + ocultas.
#[test]
fn muitas_partes_ocultas_nao_tornam_a_montagem_da_cena_quadratica() {
    use std::time::Instant;
    let mut obj = Obj::novo();
    for k in 0..2000 {
        obj = obj.objeto(&format!("P{k}")).caixa(
            [f64::from(k) * 700.0, 0.0, 0.0],
            600.0,
            400.0,
            18.0,
        );
    }
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &obj);
    for idx in 0..i.decisoes().len() {
        i.responder_decisao(idx, false).unwrap();
    }
    s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let recursos = recursos_do_arquivo(&s);
    let abrir = |ocultas: usize| {
        let mut json = serde_json::to_value(s.projeto()).unwrap();
        // Partes que não existem (nós muito além dos 2000 do modelo), todas diferentes.
        let lista: Vec<Value> = (0..ocultas)
            .map(|k| json!({"no": 1_000_000 + k, "corpo": null}))
            .collect();
        primeira_malha(&mut json)["partes_ocultas"] = Value::Array(lista);
        let projeto: modelo::Projeto = serde_json::from_value(json).unwrap();
        projeto.validar().unwrap();
        let t = Instant::now();
        let (mut aberta, avisos) = Sessao::de_arquivo(projeto, &recursos);
        assert!(avisos.is_empty(), "{avisos:?}");
        // A parte oculta que não existe não esconde nada: as 2000 caixas aparecem.
        assert_eq!(aberta.cena().objetos.len(), 1);
        t.elapsed()
    };
    let sem = abrir(0);
    let com = abrir(200_000);
    println!("R4 (debug): 2000 nós: abrir sem ocultas {sem:?}; com 200000 ocultas {com:?}");
    assert!(
        com < sem * 2 + std::time::Duration::from_millis(500),
        "abrir com 200 mil ocultas levou {com:?} (sem: {sem:?}): o custo voltou a ser nós × ocultas"
    );
}

#[test]
fn o_mesmo_arquivo_importado_em_duas_unidades_tem_duas_cenas() {
    let mut s = Sessao::nova();
    let obj = Obj::novo().objeto("P").caixa([0.0; 3], 60.0, 40.0, 1.8);
    let mut cm = preparar(&mut s, &obj);
    cm.definir_unidade(10.0).unwrap();
    let mm_ = preparar(&mut s, &obj);
    s.confirmar_importacao(&cm, ComoEntra::Decoracao).unwrap();
    s.confirmar_importacao(&mm_, ComoEntra::Decoracao).unwrap();
    // Um recurso só (mesmo conteúdo), duas cenas (uma por unidade).
    // Versões limpas em unidades diferentes geram GLBs distintos (cada um em metros).
    assert_eq!(s.projeto().recursos().len(), 2);
    assert_eq!(s.cenas_importadas().len(), 2);
    let cena = s.cena();
    let alturas: Vec<f64> = cena
        .objetos
        .iter()
        .map(|o| o.caixa.max[0] - o.caixa.min[0])
        .collect();
    assert_eq!(alturas.len(), 2);
    assert!(
        alturas.iter().any(|a| (a - 600.0).abs() < 1e-2),
        "{alturas:?}"
    );
    assert!(
        alturas.iter().any(|a| (a - 60.0).abs() < 1e-2),
        "{alturas:?}"
    );

    // Reabrir mantém as duas.
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(s.projeto().clone(), &recursos);
    assert!(avisos.is_empty());
    assert_eq!(s2.cenas_importadas().len(), 2);
}

#[test]
fn unidade_em_milimetro_nao_grava_unidade_no_objeto() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &painel_obj());
    i.definir_unidade(10.0).unwrap();
    i.definir_unidade(1.0).unwrap();
    assert_eq!(i.unidade_escolhida(), None);
    s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    assert_eq!(
        s.projeto().malhas().iter().next().unwrap().1.mm_por_unidade,
        None
    );
}

// ---------------------------------------------------------------- limites do arquivo

#[test]
fn reimportar_o_mesmo_modelo_depois_de_desfazer_nao_conta_os_bytes_duas_vezes() {
    use editor::LimitesDeDecoracao;
    let mut s = Sessao::nova();
    let i = preparar(&mut s, &painel_obj());
    s.confirmar_importacao(&i, ComoEntra::Decoracao).unwrap();
    let (hash, tamanho) = {
        let (h, a) = s.arquivos_dos_recursos().iter().next().unwrap();
        (h.clone(), a.tamanho_no_arquivo())
    };
    s.desfazer();
    // O teto cabe um modelo só, e o arquivo ainda retém o desfeito (como o `Documento`).
    s.definir_limites_de_decoracao(Some(LimitesDeDecoracao {
        por_decoracao: tamanho + 10,
        total: tamanho + 10,
    }));
    s.definir_retidos_no_arquivo(BTreeMap::from([(hash, tamanho)]));
    let i = preparar(&mut s, &painel_obj());
    s.confirmar_importacao(&i, ComoEntra::Decoracao)
        .expect("o arquivo já retém estes bytes: não soma de novo");
    assert_eq!(s.projeto().malhas().len(), 1);

    // Outro modelo, que somado ao retido passa do teto, continua recusado.
    let outro = Obj::novo()
        .objeto("Outro")
        .caixa([0.0; 3], 100.0, 100.0, 18.0);
    let i = preparar(&mut s, &outro);
    let erro = s
        .confirmar_importacao(&i, ComoEntra::Decoracao)
        .unwrap_err();
    assert!(
        matches!(erro, ErroImportar::DecoracoesPassamDoTotal { .. }),
        "{erro}"
    );
}

#[test]
fn a_mensagem_do_total_manda_salvar_para_liberar() {
    let erro = ErroImportar::DecoracoesPassamDoTotal {
        nome: "m.obj".into(),
        tamanho: 3 << 20,
        presente: 10 << 20,
        limite: 11 << 20,
        retidas_sem_uso: 4 << 20,
    };
    let texto = erro.to_string();
    assert!(texto.contains("salve o projeto para liberar"), "{texto}");
    assert!(!texto.contains("fecha"), "{texto}");
}

#[test]
fn chapas_livres_tudo_convertido_nao_precisa_caber_no_teto_de_decoracao() {
    use editor::LimitesDeDecoracao;
    let mut s = Sessao::nova();
    s.definir_limites_de_decoracao(Some(LimitesDeDecoracao {
        por_decoracao: 10,
        total: 10,
    }));
    let i = preparar(&mut s, &painel_obj());
    // Como decoração não cabe; como chapa (sem recurso) cabe.
    assert!(matches!(
        s.confirmar_importacao(&i, ComoEntra::Decoracao),
        Err(ErroImportar::DecoracaoGrande { .. })
    ));
    assert!(s.confirmar_importacao(&i, ComoEntra::ChapasLivres).is_ok());
}

// ---------------------------------------------------------------- prévia

#[test]
fn a_previa_tem_um_objeto_por_parte_e_os_ids_levam_as_partes() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Armario")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .caixa([1000.0, 0.0, 0.0], 500.0, 300.0, 15.0)
        .objeto("Outro")
        .caixa([0.0, 2000.0, 0.0], 500.0, 300.0, 15.0);
    let i = preparar(&mut s, &obj);
    let previa = i.previa();
    assert_eq!(previa.cena.objetos.len(), 3);
    assert_eq!(previa.parte_do_id(1), Some(corpo(0, 0)));
    assert_eq!(previa.parte_do_id(2), Some(corpo(0, 1)));
    assert_eq!(previa.parte_do_id(3), Some(parte(1)));
    assert_eq!(previa.parte_do_id(0), None);
    assert_eq!(previa.parte_do_id(9), None);
    // A linha do nó pega todos os corpos; a de corpo só o dele.
    assert_eq!(previa.ids_da_parte(parte(0)), vec![1, 2]);
    assert_eq!(previa.ids_da_parte(corpo(0, 1)), vec![2]);
    assert_eq!(previa.ids_da_parte(parte(1)), vec![3]);
}

#[test]
fn as_linhas_de_veio_aparecem_so_nas_sugestoes_marcadas_com_veio() {
    let mut s = Sessao::nova();
    let mut i = preparar(&mut s, &painel_obj());
    // 5 linhas em cada uma das duas faces grandes.
    let linhas = i.linhas_de_veio();
    assert_eq!(linhas.len(), 10);
    // O veio no comprimento: as linhas correm ao longo do lado maior (600 mm).
    let l = &linhas[0];
    let dx = (l.b[0] - l.a[0]).abs();
    let dy = (l.b[1] - l.a[1]).abs();
    let dz = (l.b[2] - l.a[2]).abs();
    assert!(dx > 500.0 && dy < 1e-6 && dz < 1e-6, "{l:?}");
    // Girado: correm ao longo da largura (o eixo Y do arquivo vira -z no mundo: vertical).
    i.girar_veio(parte(0));
    let linhas = i.linhas_de_veio();
    let l = &linhas[0];
    let comprimento =
        ((l.b[0] - l.a[0]).powi(2) + (l.b[1] - l.a[1]).powi(2) + (l.b[2] - l.a[2]).powi(2)).sqrt();
    assert!((comprimento - 0.96 * 400.0).abs() < 1e-6, "{comprimento}");
    // Desmarcada: sem linhas.
    i.marcar(parte(0), false);
    assert!(i.linhas_de_veio().is_empty());
}

// ---------------------------------------------------------------- marcar em lote

/// Dois materiais: Madeira e Metal (sem textura, para não haver veio a deduzir).
const MTL_DOIS: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nnewmtl Metal\nKd 0.5 0.5 0.5\n";

#[test]
fn marcar_todas_conta_as_mudancas_e_as_travadas_ficam_fora() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("A")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .objeto("B")
        .caixa([1000.0, 0.0, 0.0], 600.0, 400.0, 18.0)
        .objeto("C")
        .caixa([2000.0, 0.0, 0.0], 180.0, 180.0, 180.0);
    let mut i = preparar(&mut s, &obj);
    assert_eq!(i.sugestoes().len(), 3);
    assert_eq!(i.marcadas(), 2);
    assert_eq!(i.mudariam_ao_marcar(Escopo::Todas, true), 0);
    assert_eq!(
        i.marcar_todas(true),
        0,
        "A e B já estão marcadas; C é travada"
    );
    assert_eq!(i.mudariam_ao_marcar(Escopo::Todas, false), 2);
    assert_eq!(i.marcar_todas(false), 2);
    assert_eq!(i.marcadas(), 0);
    assert_eq!(i.marcar_todas(false), 0, "nada mais a desmarcar");
    assert_eq!(i.marcar_todas(true), 2);
    assert_eq!(i.marcadas(), 2);
    assert!(!i.sugestoes()[2].marcada, "a travada não entra");
    assert!(i.sugestoes()[2].travada);
}

#[test]
fn marcar_do_material_so_mexe_nas_pecas_daquele_material() {
    let mut s = Sessao::nova();
    let mut obj = Obj::novo().objeto("A").caixa([0.0; 3], 600.0, 400.0, 18.0);
    obj = obj.objeto("B");
    obj.texto += "usemtl Metal\n";
    obj = obj.caixa([1000.0, 0.0, 0.0], 600.0, 400.0, 18.0);
    obj = obj
        .objeto("C")
        .caixa([2000.0, 0.0, 0.0], 600.0, 400.0, 18.0);
    let mut i = preparar_com_mtl(&mut s, &obj, MTL_DOIS);
    assert_eq!(i.marcadas(), 3);
    let madeira = i.sugestoes()[0].indice_do_material;
    let metal = i.sugestoes()[1].indice_do_material;
    assert_ne!(madeira, metal, "dois materiais");

    assert_eq!(
        i.marcar_do_material(madeira, false),
        2,
        "A e C são de madeira"
    );
    assert_eq!(i.marcadas(), 1);
    assert!(i.sugestoes()[1].marcada, "B, de metal, continua marcada");
    assert_eq!(i.marcar_do_material(madeira, false), 0);
    assert_eq!(i.marcar_do_material(madeira, true), 2);
    assert_eq!(i.marcadas(), 3);
    assert_eq!(i.marcar_do_material(metal, false), 1);
    // Material que não existe no modelo: ninguém.
    assert_eq!(i.marcar_do_material(Some(99), false), 0);
    assert_eq!(i.marcadas(), 2);
}

#[test]
fn marcar_do_ramo_pega_o_no_e_os_nos_de_baixo_e_nao_os_de_cima() {
    let mut s = Sessao::nova();
    // Armário (sem malha) → Lateral (malha) e Grupo → caixa (malha, com outro desenho).
    let bytes = glb(
        &[
            json!({"name": "Armario", "children": [1, 2]}),
            json!({"name": "Lateral", "mesh": 0}),
            json!({"name": "Grupo", "children": [3]}),
            json!({"mesh": 0, "translation": [1.0, 0.0, 0.0]}),
        ],
        &[0],
    );
    let mut i = s
        .preparar_importacao(&bytes, "arm.glb", &SemRecursos)
        .unwrap();
    assert_eq!(i.sugestoes().len(), 2);
    assert_eq!(i.marcadas(), 2);

    // O Grupo leva o filho dele (nó 3), não a Lateral.
    assert_eq!(i.marcar_do_ramo(parte(2), false), 1);
    assert!(i.sugestoes()[0].marcada, "Lateral fica de fora do Grupo");
    assert!(!i.sugestoes()[1].marcada);
    // O Armário (raiz) pega tudo que está embaixo dele.
    assert_eq!(
        i.marcar_do_ramo(parte(0), true),
        1,
        "a Lateral já estava marcada"
    );
    assert_eq!(i.marcadas(), 2);
    assert_eq!(i.marcar_do_ramo(parte(0), false), 2);
    assert_eq!(i.marcadas(), 0);
    // Nó que não existe: nada.
    assert_eq!(i.marcar_do_ramo(parte(42), true), 0);
    assert_eq!(i.marcadas(), 0);
}

#[test]
fn marcar_do_ramo_de_um_corpo_solto_so_mexe_nele() {
    let mut s = Sessao::nova();
    // Três caixas num objeto só: três corpos soltos no nó 0.
    let obj = Obj::novo()
        .objeto("Armario")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .caixa([1000.0, 0.0, 0.0], 600.0, 400.0, 18.0)
        .caixa([2000.0, 0.0, 0.0], 600.0, 400.0, 18.0);
    let mut i = preparar(&mut s, &obj);
    assert_eq!(i.cena().nos[0].corpos.len(), 3);
    assert_eq!(i.marcar_do_ramo(corpo(0, 1), false), 1);
    assert_eq!(i.marcadas(), 2);
    assert!(i.sugestao_de(corpo(0, 0)).unwrap().marcada);
    assert!(!i.sugestao_de(corpo(0, 1)).unwrap().marcada);
    assert!(i.sugestao_de(corpo(0, 2)).unwrap().marcada);
}

#[test]
fn escolhas_em_lote_sobrevivem_a_troca_de_unidade() {
    let mut s = Sessao::nova();
    // Arquivo em cm: 60 × 40 × 1,8 vira 600 × 400 × 18 mm. Em mm as três peças são travadas.
    let mut obj = Obj::novo().objeto("A").caixa([0.0; 3], 60.0, 40.0, 1.8);
    obj = obj.objeto("B");
    obj.texto += "usemtl Metal\n";
    obj = obj.caixa([100.0, 0.0, 0.0], 60.0, 40.0, 1.8);
    obj = obj.objeto("C").caixa([200.0, 0.0, 0.0], 60.0, 40.0, 1.8);
    let mut i = preparar_com_mtl(&mut s, &obj, MTL_DOIS);
    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.marcadas(), 3);
    let madeira = i.sugestoes()[0].indice_do_material;
    assert_eq!(i.marcar_do_material(madeira, false), 2);

    i.definir_unidade(1.0).unwrap();
    assert_eq!(i.marcadas(), 0, "em mm todas são travadas");
    i.definir_unidade(10.0).unwrap();
    assert!(!i.sugestoes()[0].marcada, "A continua desmarcada");
    assert!(i.sugestoes()[1].marcada, "B, de metal, não foi tocada");
    assert!(!i.sugestoes()[2].marcada, "C continua desmarcada");
    assert_eq!(i.marcadas(), 1);

    // Desmarcar tudo em lote e voltar: continua tudo desmarcado.
    assert_eq!(i.marcar_todas(false), 1);
    i.definir_unidade(1.0).unwrap();
    i.definir_unidade(10.0).unwrap();
    assert_eq!(i.marcadas(), 0);
}

#[test]
fn marcar_em_lote_com_corpos_do_mesmo_no_grava_cada_escolha() {
    let mut s = Sessao::nova();
    let obj = Obj::novo()
        .objeto("Armario")
        .caixa([0.0; 3], 600.0, 400.0, 18.0)
        .caixa([1000.0, 0.0, 0.0], 600.0, 400.0, 18.0)
        .caixa([2000.0, 0.0, 0.0], 600.0, 400.0, 18.0);
    let mut i = preparar(&mut s, &obj);
    assert_eq!(i.marcar_todas(false), 3);
    assert_eq!(i.marcar_do_ramo(corpo(0, 0), true), 1);
    assert_eq!(i.marcadas(), 1);
    assert!(i.sugestao_de(corpo(0, 0)).unwrap().marcada);
    assert!(!i.sugestao_de(corpo(0, 1)).unwrap().marcada);
    assert!(!i.sugestao_de(corpo(0, 2)).unwrap().marcada);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: mede a velocidade")]
fn marcar_em_lote_em_vinte_mil_sugestoes_e_rapido_em_release() {
    use std::time::Instant;
    let mut obj = Obj::novo();
    for k in 0..20_000 {
        obj = obj.objeto(&format!("P{k}")).caixa(
            [f64::from(k) * 700.0, 0.0, 0.0],
            600.0,
            400.0,
            18.0,
        );
    }
    let mut s = Sessao::nova();
    let mut i = preparar_com_mtl(&mut s, &obj, MTL_LISO);
    assert_eq!(i.sugestoes().len(), 20_000);
    assert_eq!(i.marcadas(), 20_000);

    let t = Instant::now();
    assert_eq!(i.marcar_todas(false), 20_000);
    let desmarcar = t.elapsed();
    let t = Instant::now();
    assert_eq!(i.marcar_todas(true), 20_000);
    let marcar = t.elapsed();
    let t = Instant::now();
    let linhas = i.linhas();
    let arvore = t.elapsed();
    let t = Instant::now();
    assert_eq!(i.marcar_do_ramo(parte(0), false), 1);
    let ramo = t.elapsed();
    println!(
        "lote 20 mil: desmarcar todas {desmarcar:?}; marcar todas {marcar:?}; \
         árvore ({} linhas) {arvore:?}; ramo de um nó {ramo:?}",
        linhas.len()
    );
    if !cfg!(debug_assertions) {
        assert!(marcar < std::time::Duration::from_millis(100), "{marcar:?}");
        assert!(
            desmarcar < std::time::Duration::from_millis(100),
            "{desmarcar:?}"
        );
    }
}
