//! Lista e desenho dos blocos do modelo do arquiteto com a sessão (B3a-a3): a caixa de cada bloco no
//! desenho, as cores e a quantidade de linhas, o realce dos triângulos, salvar e reabrir, e a velocidade
//! da lista. O GLB é montado aqui, com dados inventados, em milímetros: uma raiz deslocada 50 km da origem
//! (para a remessa ter deslocamento), um grupo que embrulha tudo, três armários (o A com uma porta ao
//! lado e uma gaveta dentro, o B e um sem nome), um nó sem geometria e, à parte, um bloco girado 37 graus.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use editor::blocos_do_arquiteto::FiltroDosBlocos;
use editor::{DadosDaRemessa, Sessao};
use importador::Opcoes;
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, montar};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use modelo::{BlocoDoArquiteto, Id, ObjetoMalha, Remessa, Transformacao};
use vista3d::{Destaque3d, Linha3d, ModoVista, ReferenciaObjeto};

type Mat = [f64; 16];

/// A folga (mm) das conferências de caixa.
const FOLGA: f64 = 0.01;

/// A cor da caixa de um bloco marcado (a constante `COR_DO_BLOCO_MARCADO` do programa).
const VERDE: [u8; 4] = [22, 163, 74, 255];

const IDENTIDADE: Mat = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Translação (mm), sem giro.
fn em(x: f64, y: f64, z: f64) -> Mat {
    let mut m = IDENTIDADE;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

/// Uma caixa de `dx` x `dy` x `dz` mm, com um canto na origem.
fn caixa(dx: f64, dy: f64, dz: f64) -> Vec<Triangulo> {
    let v = [
        [0.0, 0.0, 0.0],
        [dx, 0.0, 0.0],
        [dx, dy, 0.0],
        [0.0, dy, 0.0],
        [0.0, 0.0, dz],
        [dx, 0.0, dz],
        [dx, dy, dz],
        [0.0, dy, dz],
    ];
    let faces = [
        [0, 1, 2],
        [0, 2, 3],
        [4, 6, 5],
        [4, 7, 6],
        [0, 4, 5],
        [0, 5, 1],
        [1, 5, 6],
        [1, 6, 2],
        [2, 6, 7],
        [2, 7, 3],
        [3, 7, 4],
        [3, 4, 0],
    ];
    faces
        .iter()
        .map(|f| Triangulo {
            posicoes: [v[f[0]], v[f[1]], v[f[2]]],
            uvs: None,
            material: None,
            uv_para_veio: true,
        })
        .collect()
}

fn no(nome: Option<&str>, filhos: Vec<usize>, matriz: Mat, malha: Option<usize>) -> NoBruto {
    NoBruto {
        nome: nome.map(Into::into),
        filhos,
        matriz_local: matriz,
        malha,
        extras: None,
    }
}

fn cena_para_glb(nos: Vec<NoBruto>, malhas: Vec<Malha>) -> Vec<u8> {
    let bruta = CenaBruta {
        formato: Formato::Glb,
        nos,
        raizes: vec![0],
        malhas,
        materiais: vec![],
        texturas: vec![],
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: vec![],
        ocorrencias: vec![],
        gerador: Some("TesteEditor".into()),
        extras: None,
    };
    let cena = montar(bruta, &Opcoes::default()).expect("montar a cena");
    escrever_glb(&cena).expect("escrever o GLB")
}

fn malha_de(i: usize, triangulos: Vec<Triangulo>) -> Malha {
    Malha {
        nome: Some(format!("Malha {i}")),
        triangulos,
        extras: None,
    }
}

/// O modelo do arquiteto como GLB, com a raiz na matriz dada. Nós: 0 raiz, 1 grupo, 2 Armário A (com 6
/// Porta, ao lado dele, e 7 Gaveta, dentro), 3 Armário B, 4 armário sem nome, 5 Vazio (sem geometria).
fn glb_com_raiz(raiz: Mat) -> Vec<u8> {
    let nos = vec![
        no(Some("Raiz"), vec![1], raiz, None),
        no(Some("Grupo"), vec![2, 3, 4, 5], IDENTIDADE, None),
        no(Some("Armário A"), vec![6, 7], em(0.0, 0.0, 0.0), Some(0)),
        no(Some("Armário B"), vec![], em(2000.0, 0.0, 0.0), Some(1)),
        no(None, vec![], em(4000.0, 0.0, 0.0), Some(2)),
        no(Some("Vazio"), vec![], em(6000.0, 0.0, 0.0), None),
        no(Some("Porta"), vec![], em(600.0, 10.0, 0.0), Some(3)),
        no(Some("Gaveta"), vec![], em(10.0, 10.0, 10.0), Some(4)),
    ];
    let malhas = vec![
        caixa(600.0, 600.0, 720.0),
        caixa(600.0, 400.0, 720.0),
        caixa(500.0, 500.0, 500.0),
        caixa(20.0, 580.0, 700.0),
        caixa(580.0, 200.0, 150.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, t)| malha_de(i, t))
    .collect();
    cena_para_glb(nos, malhas)
}

/// O modelo do arquiteto com a raiz 50 km (50 000 000 mm) longe da origem no X: a remessa tem deslocamento.
fn glb_do_arquiteto_longe() -> Vec<u8> {
    glb_com_raiz(em(50000000.0, 0.0, 0.0))
}

/// Um grupo com um bloco girado 37 graus em Z (1200 x 300 x 500 mm) e uma caixa de 500 mm à parte.
fn glb_girado() -> Vec<u8> {
    let (c, s) = (37.0f64.to_radians().cos(), 37.0f64.to_radians().sin());
    let mut girado = IDENTIDADE;
    girado[0] = c;
    girado[1] = s;
    girado[4] = -s;
    girado[5] = c;
    girado[12] = 1000.0;
    girado[13] = 2000.0;
    let nos = vec![
        no(Some("Raiz"), vec![1], em(50000000.0, 0.0, 0.0), None),
        no(Some("Grupo"), vec![2, 3], IDENTIDADE, None),
        no(Some("Girado"), vec![], girado, Some(0)),
        no(Some("Outro"), vec![], em(5000.0, 0.0, 0.0), Some(1)),
    ];
    let malhas = vec![
        malha_de(0, caixa(1200.0, 300.0, 500.0)),
        malha_de(1, caixa(500.0, 500.0, 500.0)),
    ];
    cena_para_glb(nos, malhas)
}

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2027-01-01".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Importa um GLB como remessa do arquiteto.
fn importar(s: &mut Sessao, bytes: &[u8]) -> Id<Remessa> {
    let imp = s
        .preparar_importacao(bytes, "modelo.glb", &SemRecursos)
        .expect("preparar");
    s.confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada")
}

/// Importa e confere que a remessa ficou longe da origem (o deslocamento não é zero).
fn importar_longe(s: &mut Sessao, bytes: &[u8]) -> Id<Remessa> {
    let r = importar(s, bytes);
    let d = s
        .projeto()
        .remessas()
        .obter(r)
        .expect("remessa")
        .deslocamento;
    assert!(
        d.x.abs() > 1000.0,
        "o deslocamento tem que ser diferente de zero: x = {}",
        d.x
    );
    r
}

/// Uma sessão na vista de cima, com a tela de 1000 x 700 pixels.
fn sessao_de_topo() -> Sessao {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 700.0);
    s.definir_elevacao_da_camera(90.0);
    s
}

/// A posição, no índice da remessa, do bloco com este nome.
fn bloco_de(s: &Sessao, r: Id<Remessa>, nome: &str) -> u32 {
    let indice = s.indice_da_remessa(r).expect("índice da remessa");
    indice
        .blocos
        .iter()
        .position(|b| b.nome == nome)
        .unwrap_or_else(|| panic!("bloco {nome} no índice")) as u32
}

fn malha_da_remessa(s: &Sessao, r: Id<Remessa>) -> Id<ObjetoMalha> {
    s.projeto()
        .remessas()
        .obter(r)
        .expect("remessa")
        .malha
        .expect("malha")
}

/// O que o programa grava: os recursos do pacote, por nome (como em `tests/remessa_do_arquiteto.rs`).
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

/// O pixel do centro do topo da peça do bloco `nome`, na vista atual (como em `clique_no_topo_de_cada_armario`).
fn pixel_do_topo(s: &mut Sessao, r: Id<Remessa>, nome: &str) -> (f64, f64) {
    let bloco = bloco_de(s, r, nome);
    let no = s.indice_da_remessa(r).expect("índice").blocos[bloco as usize].no;
    let malha = malha_da_remessa(s, r);
    let cena = s.cena();
    // O objeto é o da malha desta remessa: outra remessa pode ter o mesmo número de nó.
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("a malha está na cena");
    let peca = o.pecas.iter().find(|p| p.no == no).expect("peça do bloco");
    let mut vertices = Vec::new();
    for i in peca.triangulos.clone() {
        vertices.extend(o.malha.vertices_do_triangulo(i as usize));
    }
    let z_max = vertices.iter().map(|v| v[2]).fold(f64::MIN, f64::max);
    let topo: Vec<[f64; 3]> = vertices
        .iter()
        .copied()
        .filter(|v| v[2] >= z_max - 1e-3)
        .collect();
    let n = topo.len() as f64;
    let centro = [
        topo.iter().map(|v| v[0]).sum::<f64>() / n,
        topo.iter().map(|v| v[1]).sum::<f64>() / n,
        z_max,
    ];
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(centro, w, h)
        .expect("o topo do bloco está na vista");
    (x, y)
}

/// Encaixa a remessa com uma translação (mm), sem giro. Como no teste da escolha: grava o encaixe e a
/// trava, e deixa a malha onde está.
fn encaixar_em(s: &mut Sessao, r: Id<Remessa>, x: f64, y: f64, z: f64) {
    encaixar_com_giro(s, r, 0.0, x, y, z);
}

/// Encaixa a remessa com um giro (graus, em Z) e uma translação (mm).
fn encaixar_com_giro(s: &mut Sessao, r: Id<Remessa>, graus: f64, x: f64, y: f64, z: f64) {
    let mut encaixe = Transformacao::rotacao_z(graus);
    encaixe.translacao = [x, y, z];
    s.aplicar_no_projeto(|p| {
        p.transacao("encaixe de teste", |tx| {
            tx.alterar(r, |rem| {
                rem.encaixe = Some(encaixe);
                rem.travada = true;
            })
        })
    })
    .expect("encaixar");
}

/// Move a malha da remessa para `x` (mm, no eixo X), sem giro, numa transação.
fn mover_malha(s: &mut Sessao, r: Id<Remessa>, x: f64) {
    let malha = malha_da_remessa(s, r);
    s.aplicar_no_projeto(|p| {
        p.transacao("mover a malha de teste", |tx| {
            tx.alterar(malha, |m: &mut ObjetoMalha| {
                m.posicao = Transformacao::translacao(x, 0.0, 0.0);
            })
        })
    })
    .expect("mover a malha");
}

fn cor_da_selecao() -> [u8; 4] {
    let c = vista3d::COR_DO_CONTORNO_DE_SELECAO;
    [c[0], c[1], c[2], 255]
}

/// As linhas do desenho dos blocos estão em `anotacoes()`, que lê a cena guardada: a cena se refaz antes.
fn anotacoes_com_cena(s: &mut Sessao) -> Vec<Linha3d> {
    let _ = s.cena();
    s.anotacoes()
}

fn linhas_na_cor(s: &mut Sessao, cor: [u8; 4]) -> Vec<Linha3d> {
    anotacoes_com_cena(s)
        .into_iter()
        .filter(|l| l.cor == cor)
        .collect()
}

/// Quantas linhas são do desenho dos blocos (a verde ou a da seleção).
fn desenho_de(linhas: &[Linha3d]) -> usize {
    linhas
        .iter()
        .filter(|l| l.cor == VERDE || l.cor == cor_da_selecao())
        .count()
}

/// Os triângulos (mm, na cena) das peças do bloco e dos descendentes dele.
fn triangulos_da_subarvore(s: &mut Sessao, r: Id<Remessa>, bloco: u32) -> Vec<[[f64; 3]; 3]> {
    let indice = Arc::clone(s.indice_da_remessa(r).expect("índice"));
    let malha = malha_da_remessa(s, r);
    let dentro = dentro_da_subarvore(&indice.blocos, bloco);
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("a malha está na cena");
    let mut tris = Vec::new();
    for peca in o.pecas.iter() {
        let Some(b) = indice.blocos.iter().position(|bl| bl.no == peca.no) else {
            continue;
        };
        if !dentro[b] {
            continue;
        }
        for i in peca.triangulos.clone() {
            tris.push(o.malha.vertices_do_triangulo(i as usize));
        }
    }
    tris
}

/// Quais blocos são a raiz ou estão abaixo dela (seguindo o pai de cada um).
fn dentro_da_subarvore(blocos: &[BlocoDoArquiteto], raiz: u32) -> Vec<bool> {
    (0..blocos.len())
        .map(|i| {
            let mut x = i;
            loop {
                if x == raiz as usize {
                    return true;
                }
                match blocos[x].pai {
                    Some(p) => x = p as usize,
                    None => return false,
                }
            }
        })
        .collect()
}

/// A caixa (min e max por eixo) de um conjunto de pontos.
fn caixa_de_pontos(pontos: impl Iterator<Item = [f64; 3]>) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in pontos {
        for (k, v) in p.iter().enumerate() {
            min[k] = min[k].min(*v);
            max[k] = max[k].max(*v);
        }
    }
    (min, max)
}

/// Se as duas caixas (min e max) batem com a folga.
fn perto(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> bool {
    a.0.iter()
        .zip(b.0.iter())
        .chain(a.1.iter().zip(b.1.iter()))
        .all(|(x, y)| (x - y).abs() <= FOLGA)
}

/// Uma caixa orientada tirada das linhas desenhadas: o retângulo do chão (o z mínimo), com os eixos
/// `u` e `v` de uma aresta de baixo e a perpendicular, e a faixa do z.
struct Quadro {
    u: [f64; 2],
    v: [f64; 2],
    s: (f64, f64),
    t: (f64, f64),
    z: (f64, f64),
}

impl Quadro {
    fn das_linhas(linhas: &[Linha3d]) -> Quadro {
        let zmin = linhas
            .iter()
            .flat_map(|l| [l.a[2], l.b[2]])
            .fold(f64::INFINITY, f64::min);
        let zmax = linhas
            .iter()
            .flat_map(|l| [l.a[2], l.b[2]])
            .fold(f64::NEG_INFINITY, f64::max);
        let aresta = linhas
            .iter()
            .find(|l| (l.a[2] - zmin).abs() < 1e-9 && (l.b[2] - zmin).abs() < 1e-9)
            .expect("uma aresta do chão");
        let dx = aresta.b[0] - aresta.a[0];
        let dy = aresta.b[1] - aresta.a[1];
        let comprimento = (dx * dx + dy * dy).sqrt();
        let u = [dx / comprimento, dy / comprimento];
        let v = [-u[1], u[0]];
        let chao: Vec<[f64; 3]> = linhas
            .iter()
            .flat_map(|l| [l.a, l.b])
            .filter(|p| (p[2] - zmin).abs() < 1e-9)
            .collect();
        let faixa = |e: [f64; 2]| {
            let proj: Vec<f64> = chao.iter().map(|p| p[0] * e[0] + p[1] * e[1]).collect();
            (
                proj.iter().copied().fold(f64::INFINITY, f64::min),
                proj.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        };
        Quadro {
            u,
            v,
            s: faixa(u),
            t: faixa(v),
            z: (zmin, zmax),
        }
    }

    /// Os dois lados do retângulo do chão, em mm.
    fn lados(&self) -> [f64; 2] {
        let mut lados = [self.s.1 - self.s.0, self.t.1 - self.t.0];
        lados.sort_by(f64::total_cmp);
        lados
    }

    /// Se o ponto cabe na caixa, com a folga.
    fn dentro(&self, p: [f64; 3], folga: f64) -> bool {
        let pu = p[0] * self.u[0] + p[1] * self.u[1];
        let pv = p[0] * self.v[0] + p[1] * self.v[1];
        let cabe = |x: f64, (lo, hi): (f64, f64)| x >= lo - folga && x <= hi + folga;
        cabe(pu, self.s) && cabe(pv, self.t) && cabe(p[2], self.z)
    }
}

/// Para cada bloco que a lista deixa escolher, a caixa desenhada (as 12 linhas da cor da seleção) é a
/// caixa da subárvore dele na cena, com a folga. Devolve quantos blocos conferiu.
fn conferir_caixa_de_cada_bloco(s: &mut Sessao, r: Id<Remessa>) -> usize {
    let indice = Arc::clone(s.indice_da_remessa(r).expect("índice"));
    let mut conferidos = 0;
    for (i, bloco) in indice.blocos.iter().enumerate() {
        let i = i as u32;
        if !s.escolher_bloco(i) {
            continue;
        }
        let desenho = linhas_na_cor(s, cor_da_selecao());
        assert_eq!(
            desenho.len(),
            12,
            "o bloco {:?} tem uma caixa de 12 arestas",
            bloco.nome
        );
        let pontos: Vec<[f64; 3]> = triangulos_da_subarvore(s, r, i)
            .into_iter()
            .flatten()
            .collect();
        assert!(!pontos.is_empty(), "o bloco {:?} tem peça", bloco.nome);
        let cena = caixa_de_pontos(pontos.into_iter());
        let desenhada = caixa_de_pontos(desenho.iter().flat_map(|l| [l.a, l.b]));
        assert!(
            perto(cena, desenhada),
            "bloco {:?}: cena {cena:?}, desenho {desenhada:?}",
            bloco.nome
        );
        conferidos += 1;
    }
    conferidos
}

#[test]
fn a_caixa_de_cada_bloco_envolve_a_peca_na_cena_com_encaixe_sem_giro_e_depois_de_destravar_e_mover()
{
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    encaixar_em(&mut s, r, 3000.0, 1000.0, 500.0);
    assert_eq!(
        conferir_caixa_de_cada_bloco(&mut s, r),
        5,
        "A, Porta, Gaveta, B e o sem nome: os que a lista deixa escolher"
    );
    s.destravar_do_arquiteto(r).expect("destravar");
    mover_malha(&mut s, r, 800.0);
    assert_eq!(
        conferir_caixa_de_cada_bloco(&mut s, r),
        5,
        "destravada e com a malha movida, a caixa segue a peça"
    );
}

#[test]
fn a_caixa_do_bloco_girado_envolve_a_peca_com_giro_de_37_graus_e_tem_as_medidas_do_bloco() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_girado());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    encaixar_com_giro(&mut s, r, 37.0, 3000.0, 1000.0, 500.0);
    let girado = bloco_de(&s, r, "Girado");
    assert!(s.escolher_bloco(girado), "o girado está abaixo do grupo");
    let desenho = linhas_na_cor(&mut s, cor_da_selecao());
    assert_eq!(desenho.len(), 12, "a caixa tem 12 arestas");
    let quadro = Quadro::das_linhas(&desenho);
    let mut lados = quadro.lados();
    lados.sort_by(f64::total_cmp);
    assert!(
        (lados[0] - 300.0).abs() <= FOLGA && (lados[1] - 1200.0).abs() <= FOLGA,
        "as medidas do bloco, 300 x 1200 mm no chão: {lados:?}"
    );
    let pontos: Vec<[f64; 3]> = triangulos_da_subarvore(&mut s, r, girado)
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(pontos.len(), 36, "12 triângulos, 3 vértices cada");
    for p in &pontos {
        assert!(
            quadro.dentro(*p, FOLGA),
            "o vértice {p:?} está fora da caixa girada"
        );
    }
}

#[test]
fn um_escolhido_e_dois_marcados_dao_36_linhas_em_duas_cores() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    let b = bloco_de(&s, r, "Armário B");
    let sem_nome = bloco_de(&s, r, "");
    let a = bloco_de(&s, r, "Armário A");
    s.marcar_bloco(r, b, true).expect("marcar o B");
    s.marcar_bloco(r, sem_nome, true)
        .expect("marcar o sem nome");
    assert!(s.abrir_blocos(r));
    assert!(s.escolher_bloco(a));
    let linhas_do_desenho = anotacoes_com_cena(&mut s);
    assert_eq!(
        desenho_de(&linhas_do_desenho),
        36,
        "dois marcados e um escolhido"
    );
    assert_eq!(
        linhas_do_desenho.iter().filter(|l| l.cor == VERDE).count(),
        24,
        "os dois marcados, 12 arestas cada, em verde"
    );
    assert_eq!(
        linhas_do_desenho
            .iter()
            .filter(|l| l.cor == cor_da_selecao())
            .count(),
        12,
        "o escolhido, 12 arestas, na cor da seleção"
    );
}

#[test]
fn o_escolhido_que_tambem_esta_marcado_sai_uma_vez_na_cor_da_selecao() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    let a = bloco_de(&s, r, "Armário A");
    let b = bloco_de(&s, r, "Armário B");
    s.marcar_bloco(r, a, true).expect("marcar o A");
    s.marcar_bloco(r, b, true).expect("marcar o B");
    assert!(s.abrir_blocos(r));
    assert!(s.escolher_bloco(a));
    let linhas_do_desenho = anotacoes_com_cena(&mut s);
    assert_eq!(
        desenho_de(&linhas_do_desenho),
        24,
        "o A (escolhido e marcado) sai uma vez, e o B em verde"
    );
    assert_eq!(
        linhas_do_desenho.iter().filter(|l| l.cor == VERDE).count(),
        12,
        "só o B em verde"
    );
    assert_eq!(
        linhas_do_desenho
            .iter()
            .filter(|l| l.cor == cor_da_selecao())
            .count(),
        12,
        "o A uma vez, na cor da seleção"
    );
}

#[test]
fn exibir_desligado_modo_realista_e_painel_fechado_nao_desenham_nem_realcam() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    let a = bloco_de(&s, r, "Armário A");
    let b = bloco_de(&s, r, "Armário B");
    let sem_nome = bloco_de(&s, r, "");
    s.marcar_bloco(r, b, true).expect("marcar o B");
    s.marcar_bloco(r, sem_nome, true)
        .expect("marcar o sem nome");
    assert!(s.abrir_blocos(r));
    assert!(s.escolher_bloco(a));
    let com = anotacoes_com_cena(&mut s);
    assert_eq!(desenho_de(&com), 36, "precondição: o desenho aparece");
    assert!(!s.destaques_livres().is_empty(), "precondição: há realce");

    s.alternar_modelo_do_arquiteto();
    let sem = anotacoes_com_cena(&mut s);
    assert_eq!(desenho_de(&sem), 0, "Exibir desligado: nenhuma linha");
    assert_eq!(
        com.len() - sem.len(),
        36,
        "anotacoes() ganha exatamente as linhas do desenho"
    );
    assert!(
        s.destaques_livres().is_empty(),
        "Exibir desligado: nenhum realce"
    );
    s.alternar_modelo_do_arquiteto();

    s.definir_modo_vista(ModoVista::Realista);
    assert_eq!(
        desenho_de(&anotacoes_com_cena(&mut s)),
        0,
        "Realista: nenhuma linha"
    );
    assert!(s.destaques_livres().is_empty(), "Realista: nenhum realce");
    s.definir_modo_vista(ModoVista::Sombreado);
    assert_eq!(
        desenho_de(&anotacoes_com_cena(&mut s)),
        36,
        "voltando ao sombreado, o desenho volta"
    );

    s.fechar_blocos();
    assert_eq!(
        desenho_de(&anotacoes_com_cena(&mut s)),
        0,
        "painel fechado: nenhuma linha"
    );
    assert!(
        s.destaques_livres().is_empty(),
        "painel fechado: nenhum realce"
    );
}

#[test]
fn o_realce_do_pai_soma_a_subarvore_e_so_refaz_quando_a_chave_muda() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let a = bloco_de(&s, r, "Armário A");
    let b = bloco_de(&s, r, "Armário B");

    assert!(s.escolher_bloco(a));
    let d1 = s.destaques_livres();
    assert_eq!(
        d1.len(),
        36,
        "o A, a porta e a gaveta: 3 caixas de 12 triângulos"
    );
    assert_eq!(
        d1.len(),
        triangulos_da_subarvore(&mut s, r, a).len(),
        "o pai tem a soma dos triângulos da subárvore"
    );

    s.definir_azimute_da_camera(30.0);
    let d2 = s.destaques_livres();
    assert!(Arc::ptr_eq(&d1, &d2), "a câmera não entra na chave");
    let d3 = s.destaques_livres();
    assert!(
        Arc::ptr_eq(&d1, &d3),
        "a segunda chamada devolve o mesmo Arc"
    );

    assert!(s.escolher_bloco(b));
    let db = s.destaques_livres();
    assert_eq!(db.len(), 12, "o B é folha: 12 triângulos");
    assert!(!Arc::ptr_eq(&db, &d1), "trocar de bloco refaz");

    assert!(s.escolher_bloco(a));
    let d4 = s.destaques_livres();
    assert_eq!(d4.len(), 36);
    assert!(!Arc::ptr_eq(&d4, &db), "voltar ao A refaz");

    s.alternar_corte_3d();
    assert!(s.definir_altura_corte_3d(400.0), "a cota 400 mm é aceita");
    let d5 = s.destaques_livres();
    assert!(!Arc::ptr_eq(&d5, &d4), "ligar o corte refaz");
    assert!(!d5.is_empty(), "o corte a 400 mm deixa parte do A");

    mover_malha(&mut s, r, 800.0);
    let d6 = s.destaques_livres();
    assert!(!Arc::ptr_eq(&d6, &d5), "mover a malha refaz");
    let d7 = s.destaques_livres();
    assert!(Arc::ptr_eq(&d6, &d7), "sem mudança, o mesmo Arc");
}

#[test]
fn com_o_corte_ligado_nenhum_ponto_do_realce_fica_do_lado_retirado() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    assert!(s.abrir_blocos(r));
    let a = bloco_de(&s, r, "Armário A");
    assert!(s.escolher_bloco(a));
    s.alternar_corte_3d();
    assert!(s.definir_altura_corte_3d(400.0));
    let plano = s.corte_3d().expect("o corte está ligado");
    let lista: Arc<Vec<Destaque3d>> = s.destaques_livres();
    assert!(!lista.is_empty(), "há realce com o corte");
    for d in lista.iter() {
        for p in [d.a, d.b, d.c] {
            assert!(
                plano.distancia(p) >= -0.001,
                "o ponto {p:?} está do lado retirado"
            );
            assert!(
                p[2] <= 400.0 + 0.001,
                "o ponto {p:?} está acima da cota 400 mm"
            );
        }
    }
}

#[test]
fn salvar_e_reabrir_mantem_as_marcas_a_lista_e_o_clique_no_mesmo_pixel() {
    let mut s = sessao_de_topo();
    let r = importar_longe(&mut s, &glb_do_arquiteto_longe());
    s.enquadrar_tudo();
    let b = bloco_de(&s, r, "Armário B");
    let sem_nome = bloco_de(&s, r, "");
    s.marcar_bloco(r, b, true).expect("marcar o B");
    s.marcar_bloco(r, sem_nome, true)
        .expect("marcar o sem nome");
    assert!(s.abrir_blocos(r));
    let abertos: BTreeSet<u32> = BTreeSet::new();
    let filtro = FiltroDosBlocos {
        abertos: &abertos,
        busca: "",
        so_marcados: false,
    };
    let lista1 = s.linhas_dos_blocos(&filtro);
    let marcas1 = s
        .projeto()
        .remessas()
        .obter(r)
        .expect("remessa")
        .blocos_da_marcenaria
        .clone();
    let (x, y) = pixel_do_topo(&mut s, r, "Armário A");
    let clique1 = s.bloco_sob_o_cursor(x, y);
    assert_eq!(
        clique1.map(|(rr, _)| rr),
        Some(r),
        "o clique acha a remessa"
    );

    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    s2.definir_viewport(1000.0, 700.0);
    s2.definir_elevacao_da_camera(90.0);
    s2.enquadrar_tudo();
    assert!(s2.abrir_blocos(r));

    let marcas2 = s2
        .projeto()
        .remessas()
        .obter(r)
        .expect("remessa reaberta")
        .blocos_da_marcenaria
        .clone();
    assert_eq!(marcas2, marcas1, "as marcas são as mesmas");
    assert_eq!(s2.linhas_dos_blocos(&filtro), lista1, "a lista é a mesma");
    assert_eq!(
        pixel_do_topo(&mut s2, r, "Armário A"),
        (x, y),
        "a câmera da reabertura dá o mesmo pixel"
    );
    assert_eq!(
        s2.bloco_sob_o_cursor(x, y),
        clique1,
        "o clique no mesmo pixel acha o mesmo bloco"
    );
}
