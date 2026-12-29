//! Testes da tela "Virar chapa" (V3a): cliques de verdade na janela, no molde de `caixa_de_opcoes_teste.rs`.
//! A janela é montada só com as linhas; as chamadas que a tela faz (marcar, selecionar) são gravadas, e nada
//! converte. Não abre janela de verdade: usa a plataforma de teste do Slint.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use editor::Sessao;
use modelo::{
    Ambiente, Id, Material, Medida, Movel, Nivel, ObjetoLivre, Projeto, TipoMaterial, Transformacao,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{DVec3, ModeloLivre, desenho, para_geometria, puxar};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{Janela, LinhaVirarUi, VirarChapaUi};

struct Plataforma(std::time::Instant);

impl slint::platform::Platform for Plataforma {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> std::time::Duration {
        self.0.elapsed()
    }
}

/// Cria o que os `if` da tela pedem e roda os `changed` e os `init`.
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

fn clique(app: &Janela, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assentar(app);
}

type Chamadas = Rc<RefCell<Vec<(&'static str, i32)>>>;

/// A tela "Virar chapa" aberta, com uma linha marcada, em 1366 × 768.
fn tela_com_uma_linha() -> (Janela, Chamadas) {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(1366.0, 768.0));
    app.show().expect("mostra");
    let g = app.global::<VirarChapaUi>();
    g.set_nome("Lateral".into());
    let linha = LinhaVirarUi {
        nome: "Lateral".into(),
        medida: "600 × 400 × 18 mm".into(),
        detalhe: "Sugestão".into(),
        marcada: true,
        travada: false,
        alerta: false,
        selecionada: false,
    };
    g.set_linhas(ModelRc::new(VecModel::from(vec![linha])));
    g.set_aberta(true);
    let chamadas: Chamadas = Rc::new(RefCell::new(Vec::new()));
    {
        let chamadas = chamadas.clone();
        g.on_marcar(move |i| chamadas.borrow_mut().push(("marcar", i)));
    }
    {
        let chamadas = chamadas.clone();
        g.on_selecionar(move |i| chamadas.borrow_mut().push(("selecionar", i)));
    }
    assentar(&app);
    (app, chamadas)
}

/// B1: a caixa da linha marca e o resto da linha seleciona. A caixa fica a 15 px da borda esquerda da linha
/// (margem de 6 px e meia caixa) e no meio da altura; o resto é o nome, no meio da linha. Na janela de 1366 × 768.
#[test]
fn clique_na_caixa_marca_e_no_resto_da_linha_seleciona() {
    let (app, chamadas) = tela_com_uma_linha();
    clique(&app, 907.0, 174.0);
    assert_eq!(
        *chamadas.borrow(),
        vec![("marcar", 0)],
        "a caixa da linha tem de marcar, não selecionar"
    );
    chamadas.borrow_mut().clear();
    // A área que marca é a coluna de 32 px à esquerda, na altura toda da linha: 12 px acima do centro também marca.
    clique(&app, 907.0, 162.0);
    assert_eq!(
        *chamadas.borrow(),
        vec![("marcar", 0)],
        "12 px acima do centro da caixa também marca"
    );
    chamadas.borrow_mut().clear();
    clique(&app, 1000.0, 160.0);
    assert_eq!(
        *chamadas.borrow(),
        vec![("selecionar", 0)],
        "o resto da linha tem de selecionar"
    );
}

/// D1 e S3: os caminhos de fechar (Cancelar e Esc por `mudar`, Virar chapa por `mudar` e o fechamento de
/// `sincronizar`) devolvem o foco por `fechar_e_focar`. Lê o código porque `fechar_e_focar` recebe o `Estado` inteiro
/// (projeto, renderizador, a tela toda), que este teste não monta; por isso não mede o foco como o de `caminho_ui.rs`.
/// O comando abrir com a 3D à mostra está em `vista_3d_a_mostra`, testado em `virar_chapa_ui.rs`.
#[test]
fn os_caminhos_de_fechar_devolvem_o_foco_por_fechar_e_focar() {
    let codigo = include_str!("virar_chapa_ui.rs");
    assert_eq!(
        codigo
            .matches("fechar_e_focar(app, e, estava_aberta);")
            .count(),
        2,
        "mudar e sincronizar devem chamar fechar_e_focar"
    );
    assert_eq!(
        codigo.matches("app.invoke_focar_vista();").count(),
        1,
        "só fechar_e_focar devolve o foco à vista"
    );
}

// Projeto de captura (V3b, item 3): só age com `AXIORDOS_CAPTURAS_VIRAR=<pasta>`, como `capturas_canto_teste.rs`.
// Medidas inventadas, em milímetros; o núcleo trabalha em metros.

/// Ponto em milímetros, convertido para metros.
fn pm(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z) / 1000.0
}

/// Uma chapa do projeto de captura: 2750 × 1850 mm (inventadas), a espessura dada e o veio como pedido.
fn chapa_de_captura(nome: &str, espessura_mm: f64, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_mm(espessura_mm).expect("medida"),
            comprimento: Medida::de_mm(2750.0).expect("medida"),
            largura: Medida::de_mm(1850.0).expect("medida"),
            tem_veio,
            refilo: Medida::ZERO,
        },
        cor: Some(cor_de_captura(nome)),
        textura: None,
        aparencia: None,
    }
}

/// A cor do material no projeto de captura, para as capturas ficarem legíveis: as três do exemplo, e um cinza neutro
/// para qualquer outro nome.
fn cor_de_captura(nome: &str) -> [u8; 3] {
    if nome.starts_with("Branco") {
        [0xF2, 0xF0, 0xEA]
    } else if nome.starts_with("Carvalho") {
        [0xB9, 0x8D, 0x5E]
    } else if nome.starts_with("Acrílico") {
        [0x7F, 0xA7, 0xC9]
    } else {
        [0x9A, 0x9A, 0x9A]
    }
}

/// Um projeto com as chapas dadas, e os ids delas na mesma ordem.
fn projeto_de_captura(materiais: Vec<Material>) -> (Projeto, Vec<Id<Material>>) {
    let mut p = Projeto::novo("Captura");
    let (ids, _) = p
        .transacao("materiais", |tx| {
            Ok(materiais
                .into_iter()
                .map(|mat| tx.inserir(mat))
                .collect::<Vec<_>>())
        })
        .expect("materiais");
    (p, ids)
}

/// Puxa a face `f` por `esp_mm` no sentido da normal (para cima, se ela aponta para cima).
fn puxa_para_cima(m: &mut ModeloLivre, f: u32, esp_mm: f64) {
    let s = if m.modelo().normal(f).z > 0.0 {
        esp_mm / 1000.0
    } else {
        -esp_mm / 1000.0
    };
    puxar::puxar(m, f, s, None).expect("puxa");
}

/// As faces que o modelo tem agora e não tinha em `antes`.
fn faces_novas(m: &ModeloLivre, antes: &BTreeSet<u32>) -> Vec<u32> {
    m.modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect()
}

/// Uma caixa de `comp` × `larg` × `esp` mm com o canto em (`x`, `y`, 0). Devolve as faces dela.
fn caixa_de_captura(
    m: &mut ModeloLivre,
    x: f64,
    y: f64,
    comp: f64,
    larg: f64,
    esp: f64,
) -> Vec<u32> {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    let cantos = [
        pm(x, y, 0.0),
        pm(x + comp, y, 0.0),
        pm(x + comp, y + larg, 0.0),
        pm(x, y + larg, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo")
        .faces[0];
    puxa_para_cima(m, f, esp);
    faces_novas(m, &antes)
}

/// Pinta as `faces` com o material `mat` do projeto.
fn pintar_faces(m: &mut ModeloLivre, faces: &[u32], mat: Id<Material>) {
    pintar(
        m,
        faces,
        Some(&Tinta::do_projeto(mat, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
}

/// As faces de uma caixa separadas em topo (normal para cima), base (para baixo) e borda (de lado).
fn lados(m: &ModeloLivre, faces: &[u32]) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let (mut topo, mut base, mut borda) = (Vec::new(), Vec::new(), Vec::new());
    for &f in faces {
        let z = m.modelo().normal(f).z;
        if z > 0.5 {
            topo.push(f);
        } else if z < -0.5 {
            base.push(f);
        } else {
            borda.push(f);
        }
    }
    (topo, base, borda)
}

/// Uma peça em L de 18 mm: dois retângulos na mesma base, puxados juntos. O contorno não é um retângulo.
fn peca_em_l(m: &mut ModeloLivre, x: f64, y: f64) {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    let perna = [
        pm(x, y, 0.0),
        pm(x + 600.0, y, 0.0),
        pm(x + 600.0, y + 200.0, 0.0),
        pm(x, y + 200.0, 0.0),
    ];
    let pe = [
        pm(x, y + 200.0, 0.0),
        pm(x + 200.0, y + 200.0, 0.0),
        pm(x + 200.0, y + 600.0, 0.0),
        pm(x, y + 600.0, 0.0),
    ];
    desenho::desenhar_retangulo(m, None, perna, None).expect("retângulo");
    desenho::desenhar_retangulo(m, None, pe, None).expect("retângulo");
    let base: Vec<u32> = faces_novas(m, &antes)
        .into_iter()
        .filter(|f| m.modelo().normal(*f).z.abs() > 0.5)
        .collect();
    for f in base {
        puxa_para_cima(m, f, 18.0);
    }
}

/// O modelo "Bancada de estudo": sete peças que não se tocam, com as cores e os tamanhos da captura.
fn bancada_de_estudo(
    branco: Id<Material>,
    carvalho: Id<Material>,
    acrilico: Id<Material>,
) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    // 600 × 400 × 18, Branco 18 em todas as faces.
    let f = caixa_de_captura(&mut m, 0.0, 0.0, 600.0, 400.0, 18.0);
    pintar_faces(&mut m, &f, branco);
    // 900 × 300 × 18, Carvalho 18 (com veio).
    let f = caixa_de_captura(&mut m, 1000.0, 0.0, 900.0, 300.0, 18.0);
    pintar_faces(&mut m, &f, carvalho);
    // 500 × 500 × 25, sem pintura: o material fica a definir.
    caixa_de_captura(&mut m, 2500.0, 0.0, 500.0, 500.0, 25.0);
    // 300 × 200 × 18 com três avisos: topo e base de cores diferentes, borda de outra. O topo leva o
    // Acrílico 6, de espessura que não bate com 18 mm, para o material ficar a definir.
    let f = caixa_de_captura(&mut m, 3500.0, 0.0, 300.0, 200.0, 18.0);
    let (topo, base, borda) = lados(&m, &f);
    pintar_faces(&mut m, &topo, acrilico);
    pintar_faces(&mut m, &base, branco);
    pintar_faces(&mut m, &borda, carvalho);
    // Cubo de 300 mm: espessura fora da faixa da empresa (3 a 40 mm), trava.
    caixa_de_captura(&mut m, 4500.0, 0.0, 300.0, 300.0, 300.0);
    // Peça em L: contorno que não é retângulo, trava.
    peca_em_l(&mut m, 5500.0, 0.0);
    // Uma linha solta, sem face: não vira peça da janela.
    desenho::desenhar_linha(
        &mut m,
        None,
        pm(0.0, -1000.0, 0.0),
        pm(1000.0, -1000.0, 0.0),
        None,
    )
    .expect("linha");
    m
}

/// A sessão do projeto `p` com o modelo `m` numa sala com piso no nível de 0 mm. Com `movel`, também o móvel livre
/// vazio "Prateleiras" no mesmo ambiente. Devolve a sessão e o objeto.
fn sessao_de_captura(
    mut p: Projeto,
    m: &ModeloLivre,
    nome: &str,
    movel: bool,
) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let (objeto, _) = p
        .transacao("captura", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let sala = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            let objeto = tx.inserir(ObjetoLivre {
                ambiente: sala,
                nome: nome.into(),
                posicao: Transformacao::identidade(),
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            });
            if movel {
                tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente: sala,
                    nome: "Prateleiras".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
            }
            Ok(objeto)
        })
        .expect("projeto de captura");
    (Sessao::com_projeto(p), objeto)
}

/// Grava o projeto da sessão em `caminho` com o contêiner ZIP de verdade, como `modelos_em_l_teste.rs`.
fn gravar_captura(s: &Sessao, caminho: &Path, pasta: &Path) {
    let mut cfg = arquivo::Configuracao::nova(Arc::new(arquivo::ConteinerZip));
    cfg.pasta_recuperacao = Some(pasta.join("recuperacao"));
    let mut documento = arquivo::Documento::novo(s.projeto(), cfg).expect("documento");
    documento
        .salvar_como(caminho, s.projeto())
        .expect("grava a captura");
    drop(documento);
    assert!(caminho.exists(), "{} não foi gravado", caminho.display());
}

/// Captura: com `AXIORDOS_CAPTURAS_VIRAR=<pasta>`, grava `virar.axarq` (a bancada) e `virar-muitas.axarq` (40 caixas) e
/// confere as linhas da janela por `preparar_virar_chapa`. Sem a variável, não faz nada.
#[test]
fn com_captura_grava_os_projetos_de_virar_chapa() {
    let Ok(pasta) = std::env::var("AXIORDOS_CAPTURAS_VIRAR") else {
        return;
    };
    let pasta = PathBuf::from(pasta);
    std::fs::create_dir_all(&pasta).expect("criar a pasta das capturas");

    // Bancada: sete peças no desenho; seis linhas (quatro marcadas, duas travadas). A linha solta não é linha.
    let (p, ids) = projeto_de_captura(vec![
        chapa_de_captura("Branco 18", 18.0, false),
        chapa_de_captura("Carvalho 18", 18.0, true),
        chapa_de_captura("Acrílico 6", 6.0, false),
    ]);
    let m = bancada_de_estudo(ids[0], ids[1], ids[2]);
    let (s, objeto) = sessao_de_captura(p, &m, "Bancada de estudo", true);
    let conversao = s
        .preparar_virar_chapa(objeto, None)
        .expect("conversão da bancada");
    let linhas = conversao.linhas();
    assert_eq!(linhas.len(), 6, "linhas da bancada");
    assert_eq!(conversao.marcadas(), 4, "marcadas da bancada");
    assert_eq!(
        linhas.iter().filter(|l| l.chapa.is_none()).count(),
        2,
        "travadas da bancada"
    );
    let com_tres_avisos = linhas
        .iter()
        .filter_map(|l| l.chapa.as_ref())
        .filter(|c| c.pinturas_diferentes && c.perde_pintura && c.a_definir)
        .count();
    assert_eq!(com_tres_avisos, 1, "a caixa de três avisos");
    gravar_captura(&s, &pasta.join("virar.axarq"), &pasta);

    // Muitas: 40 caixas de 600 × 400 × 18 mm, Branco 18, em grade de 8 por 5 com 1000 mm de passo.
    let (p, ids) = projeto_de_captura(vec![chapa_de_captura("Branco 18", 18.0, false)]);
    let mut m = ModeloLivre::novo();
    for i in 0..40u32 {
        let x = f64::from(i % 8) * 1000.0;
        let y = f64::from(i / 8) * 1000.0;
        let f = caixa_de_captura(&mut m, x, y, 600.0, 400.0, 18.0);
        pintar_faces(&mut m, &f, ids[0]);
    }
    let (s, objeto) = sessao_de_captura(p, &m, "Caixas em série", false);
    let conversao = s
        .preparar_virar_chapa(objeto, None)
        .expect("conversão das caixas");
    assert_eq!(conversao.linhas().len(), 40, "linhas das caixas");
    assert_eq!(conversao.marcadas(), 40, "marcadas das caixas");
    gravar_captura(&s, &pasta.join("virar-muitas.axarq"), &pasta);
}
