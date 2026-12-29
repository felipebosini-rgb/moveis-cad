//! A planta simples de ponta a ponta (etapa 5D-2, critério de pronto da etapa 5): a partir de um
//! projeto vazio com um ambiente, só com teclado e mouse, **conduzindo a sessão pelos eventos que a
//! janela emite**: quatro paredes com `PAR` e coordenadas digitadas, porta e janela com `ABR`, uma
//! cota, desfazer e refazer, gravar o `.axarq`, reabrir e conferir que a vista gerada mostra as
//! paredes e as aberturas. Mais o mesmo uso com os esquemas de mouse do AutoCAD e do SketchUp (a
//! roda e o botão do meio).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use arquivo::Configuracao;
use arquivo::EXTENSAO;
use editor::planta::{Ferramenta2D, QueMostrar};
use editor::{EsquemaMouse, Sessao};
use modelo::{Ambiente, Forma2D, Id, Projeto, TipoAbertura};

use crate::planta_teste::{Mesa, perto, ponto};
use crate::projeto_aberto::{Aberta, ProjetoAberto};

/// Pasta temporária própria do teste (apagada ao fim), com a recuperação dentro dela.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "axarq-planta-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }
    fn cfg(&self) -> Configuracao {
        let mut c = Configuracao::padrao();
        c.pasta_recuperacao = Some(self.0.join("recuperacao"));
        c
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Um projeto vazio com um ambiente.
fn projeto_com_ambiente() -> (Projeto, Id<Ambiente>) {
    let mut p = Projeto::novo("Casa");
    let (a, _) = p
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: Vec::new(),
                codigo: 0,
            }))
        })
        .unwrap();
    (p, a)
}

/// Quantas primitivas da vista gerada estão em cada camada.
fn camadas_do_fundo(m: &mut Mesa) -> Vec<(String, usize)> {
    let q = m.sessao.planta_com(|p, mundo| p.quadro(mundo));
    let mut v: Vec<(String, usize)> = Vec::new();
    for pr in q.fundo.map(|f| f.primitivas.clone()).unwrap_or_default() {
        match v.iter_mut().find(|(c, _)| **c == *pr.camada) {
            Some((_, n)) => *n += 1,
            None => v.push((pr.camada.to_string(), 1)),
        }
    }
    v
}

fn tem(camadas: &[(String, usize)], nome: &str) -> bool {
    camadas.iter().any(|(c, n)| c == nome && *n > 0)
}

fn contar(m: &Mesa, f: impl Fn(&Forma2D) -> bool) -> usize {
    m.entidades().iter().filter(|e| f(&e.forma)).count()
}

/// Desenha a planta simples na mesa: quatro paredes, uma porta, uma janela e uma cota.
fn desenhar_a_planta(m: &mut Mesa) {
    // Quatro paredes: o primeiro ponto absoluto, os outros relativos (@dx,dy), e C fecha.
    m.digitar_tudo(&["PAR", "0,0", "@4000,0", "@0,3000", "@-4000,0", "C"]);
    // A porta na parede de baixo (clique na parede, clique do lado em que ela abre).
    m.digitar("ABR");
    m.clicar(ponto(1500.0, 0.0));
    m.clicar(ponto(1500.0, 500.0));
    // A janela na parede da direita.
    m.digitar_tudo(&["ABR", "T", "Janela"]);
    m.clicar(ponto(4000.0, 1500.0));
    m.esc();
    // A cota linear da parede de baixo: duas origens e a posição da linha de cota.
    m.digitar_tudo(&["DLI", "0,0", "4000,0", "2000,-700"]);
}

#[test]
fn planta_simples_de_ponta_a_ponta_com_gravar_e_reabrir() {
    let pasta = Pasta::nova();
    let (projeto, _) = projeto_com_ambiente();
    // O projeto vive no `ProjetoAberto` (o fluxo de arquivo do programa); a mesa conduz a sessão
    // dele pelos eventos da janela.
    let (mut aberto, aviso) = ProjetoAberto::novo(projeto, &pasta.cfg());
    assert_eq!(aviso, None);
    let mut m = Mesa::com_sessao(Sessao::com_projeto(Projeto::novo("provisório")));
    std::mem::swap(&mut aberto.sessao, &mut m.sessao);
    m.planta.suja = true;
    m.planta.escolher_vista(&mut m.sessao, 0);
    assert!(
        camadas_do_fundo(&mut m).is_empty(),
        "projeto vazio: vista vazia"
    );

    desenhar_a_planta(&mut m);

    // --- o modelo
    let p = m.sessao.projeto();
    assert_eq!(p.paredes().len(), 4, "{}", m.mensagens());
    assert_eq!(p.aberturas().len(), 2, "{}", m.mensagens());
    let tipos: Vec<TipoAbertura> = p.aberturas().iter().map(|(_, o)| o.tipo).collect();
    assert!(tipos.contains(&TipoAbertura::Porta) && tipos.contains(&TipoAbertura::Janela));
    assert_eq!(
        contar(&m, |f| matches!(f, Forma2D::Cota(_))),
        1,
        "{}",
        m.mensagens()
    );
    // Um comando, um passo: PAR, porta, janela, cota.
    assert_eq!(m.passos_de_desfazer(), 4);

    // --- a vista gerada mostra as paredes e as aberturas
    let camadas = camadas_do_fundo(&mut m);
    assert!(tem(&camadas, "AX-PAREDE"), "{camadas:?}");
    assert!(tem(&camadas, "AX-HACHURA"), "{camadas:?}");
    assert!(tem(&camadas, "AX-ABERTURA"), "{camadas:?}");
    // A porta tem o sentido de abertura (o segundo clique); a janela, não.
    let aberturas: Vec<_> = m
        .sessao
        .projeto()
        .aberturas()
        .iter()
        .map(|(_, o)| o.clone())
        .collect();
    assert!(
        aberturas
            .iter()
            .any(|o| o.tipo == TipoAbertura::Porta && o.sentido.is_some())
    );
    assert!(
        aberturas
            .iter()
            .any(|o| o.tipo == TipoAbertura::Janela && o.sentido.is_none())
    );
    let n_final = camadas.iter().map(|(_, n)| n).sum::<usize>();

    // --- desfazer e refazer pelo teclado (Ctrl+Z, Ctrl+Y), um passo por comando
    m.ctrl("z");
    assert_eq!(
        contar(&m, |f| matches!(f, Forma2D::Cota(_))),
        0,
        "a cota saiu"
    );
    m.ctrl("z");
    assert_eq!(m.sessao.projeto().aberturas().len(), 1, "a janela saiu");
    m.ctrl("y");
    assert_eq!(m.sessao.projeto().aberturas().len(), 2);
    m.ctrl("y");
    assert_eq!(contar(&m, |f| matches!(f, Forma2D::Cota(_))), 1);
    assert_eq!(m.sessao.projeto().paredes().len(), 4);
    // E pelos botões da barra (o mesmo desfazer, pela planta).
    m.planta.desfazer(&mut m.sessao);
    assert_eq!(contar(&m, |f| matches!(f, Forma2D::Cota(_))), 0);
    m.planta.refazer(&mut m.sessao);
    assert_eq!(contar(&m, |f| matches!(f, Forma2D::Cota(_))), 1);

    // --- grava (o que a sessão aplicou vai para o arquivo) e reabre
    std::mem::swap(&mut aberto.sessao, &mut m.sessao);
    let eventos = aberto.drenar();
    assert!(
        eventos
            .iter()
            .all(|e| !matches!(e, crate::projeto_aberto::Evento::Erro(_))),
        "{eventos:?}"
    );
    let destino = pasta.0.join(format!("casa.{EXTENSAO}"));
    aberto.salvar_como(&destino).unwrap();
    assert!(!aberto.alterado(), "gravado");
    aberto.encerrar(false).unwrap();
    let Aberta::Pronta(reaberto, avisos) = ProjetoAberto::abrir(&destino, &pasta.cfg()).unwrap()
    else {
        panic!("o arquivo gravado não abriu normalmente");
    };
    let mut reaberto = *reaberto;
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(reaberto.sessao.projeto().paredes().len(), 4);
    assert_eq!(reaberto.sessao.projeto().aberturas().len(), 2);

    // O projeto reaberto, na tela: a vista gerada mostra as mesmas paredes e aberturas.
    let mut m2 = Mesa::com_sessao(Sessao::com_projeto(Projeto::novo("provisório")));
    std::mem::swap(&mut reaberto.sessao, &mut m2.sessao);
    m2.planta.escolher_vista(&mut m2.sessao, 0);
    let camadas2 = camadas_do_fundo(&mut m2);
    assert!(
        tem(&camadas2, "AX-PAREDE") && tem(&camadas2, "AX-ABERTURA"),
        "{camadas2:?}"
    );
    assert_eq!(
        camadas2.iter().map(|(_, n)| n).sum::<usize>(),
        n_final,
        "a mesma vista antes e depois de gravar"
    );
    assert_eq!(
        contar(&m2, |f| matches!(f, Forma2D::Cota(_))),
        1,
        "a cota voltou"
    );
    // E ainda se desenha em cima: uma linha por clique.
    m2.digitar("L");
    m2.clicar(ponto(-1000.0, -1000.0));
    m2.clicar(ponto(-200.0, -1000.0));
    m2.enter();
    assert_eq!(m2.linhas().len(), 1, "{}", m2.mensagens());
    std::mem::swap(&mut reaberto.sessao, &mut m2.sessao);
    reaberto.encerrar(true).unwrap();
}

#[test]
fn a_planta_simples_com_botoes_e_mouse_so() {
    // Os mesmos objetos, mas pelos botões e pelo clique: PAREDE e ABERTURA da paleta, o clique
    // marcando os pontos capturados.
    let (projeto, _) = projeto_com_ambiente();
    let mut m = Mesa::com_projeto(projeto);
    assert!(matches!(
        m.sessao.planta().que_mostrar(),
        QueMostrar::Planta(_)
    ));
    m.botao(Ferramenta2D::Parede);
    m.clicar(ponto(0.0, 0.0));
    m.clicar(ponto(3000.0, 0.0));
    m.clicar(ponto(3000.0, 2000.0));
    m.clicar_direito(ponto(3000.0, 2000.0)); // botão direito = Enter
    assert_eq!(m.sessao.projeto().paredes().len(), 2, "{}", m.mensagens());
    // A porta: o botão, o clique na parede e o clique do lado. O ponto do clique na parede vem
    // **capturado** (o meio da parede, que a vista gerada oferece).
    m.botao(Ferramenta2D::Abertura);
    m.clicar(ponto(1500.0, 10.0));
    m.clicar(ponto(1500.0, 600.0));
    assert_eq!(m.sessao.projeto().aberturas().len(), 1, "{}", m.mensagens());
    let (_, porta) = m.sessao.projeto().aberturas().iter().next().unwrap();
    assert!(
        (porta.posicao - (1500.0 - porta.largura / 2.0)).abs() < 100.0,
        "a porta ficou no meio da parede: {}",
        porta.posicao
    );
    assert_eq!(m.passos_de_desfazer(), 2);
}

/// O uso do mouse na planta, igual para qualquer esquema: a roda aproxima no cursor, o botão do
/// meio desloca, o clique esquerdo marca pontos.
fn usar_o_mouse(m: &mut Mesa) {
    // A roda para a frente aproxima, e o ponto sob o cursor fica parado.
    let alvo = (300.0, 200.0);
    let sob = m.sessao.planta().visao().para_desenho(alvo);
    let antes = m.sessao.planta().visao().escala();
    m.roda(120.0, alvo.0, alvo.1);
    let v = *m.sessao.planta().visao();
    assert!(v.escala() < antes, "aproximou");
    let depois = v.para_desenho(alvo);
    assert!(
        perto(sob, depois),
        "o ponto sob o mouse não se mexeu: {sob:?} {depois:?}"
    );
    // A roda para trás afasta.
    m.roda(-240.0, alvo.0, alvo.1);
    assert!(m.sessao.planta().visao().escala() > v.escala());
    // O botão do meio desloca: o desenho acompanha o mouse.
    let ponto_do_desenho = ponto(500.0, 500.0);
    let (x0, y0) = m.px(ponto_do_desenho);
    m.deslocar_com_o_meio((x0, y0), (x0 + 60.0, y0 - 30.0));
    let (x1, y1) = m.px(ponto_do_desenho);
    assert!(
        (x1 - (x0 + 60.0)).abs() < 1e-6 && (y1 - (y0 - 30.0)).abs() < 1e-6,
        "{x1} {y1}"
    );
    // O clique esquerdo continua marcando pontos de comando.
    m.digitar("L");
    m.clicar(ponto(0.0, 0.0));
    m.clicar(ponto(800.0, 0.0));
    m.enter();
    let ls = m.linhas();
    assert_eq!(ls.len(), 1, "{}", m.mensagens());
    assert!(perto(ls[0].0, ponto(0.0, 0.0)) && perto(ls[0].1, ponto(800.0, 0.0)));
}

#[test]
fn esquema_de_mouse_do_autocad_roda_e_botao_do_meio() {
    let mut m = Mesa::com_projeto(Projeto::novo("AutoCAD"));
    m.sessao.escolher_esquema(EsquemaMouse::AutoCad);
    usar_o_mouse(&mut m);
    // No AutoCAD, o duplo clique do botão do meio enquadra tudo.
    let antes = m.sessao.planta().visao().escala();
    let t = std::time::Instant::now();
    for _ in 0..2 {
        m.planta.ponteiro(
            &mut m.sessao,
            1,
            0,
            100.0,
            100.0,
            editor::Modificadores::NENHUM,
            t,
        );
        m.planta.ponteiro(
            &mut m.sessao,
            1,
            1,
            100.0,
            100.0,
            editor::Modificadores::NENHUM,
            t,
        );
    }
    let depois = m.sessao.planta().visao().escala();
    assert_ne!(antes, depois, "o duplo clique do meio enquadrou o desenho");
    // O botão direito sem comando não faz nada (a tela mostra o menu dela, que ainda não existe).
    let n = m.entidades().len();
    m.clicar_direito(ponto(0.0, 0.0));
    assert_eq!(m.entidades().len(), n);
}

#[test]
fn esquema_de_mouse_do_sketchup_roda_e_botao_do_meio() {
    let mut m = Mesa::com_projeto(Projeto::novo("SketchUp"));
    m.sessao.escolher_esquema(EsquemaMouse::SketchUp);
    usar_o_mouse(&mut m);
    // No SketchUp o meio orbita no 3D; na planta (2D) não há órbita: desloca, também com Shift.
    let (x0, y0) = m.px(ponto(100.0, 100.0));
    let agora = std::time::Instant::now();
    let shift = editor::Modificadores::SHIFT;
    m.planta.ponteiro(&mut m.sessao, 1, 0, x0, y0, shift, agora);
    m.planta
        .ponteiro(&mut m.sessao, 1, 2, x0 + 25.0, y0, shift, agora);
    m.planta
        .ponteiro(&mut m.sessao, 1, 1, x0 + 25.0, y0, shift, agora);
    let (x1, _) = m.px(ponto(100.0, 100.0));
    assert!((x1 - (x0 + 25.0)).abs() < 1e-6);
    // O duplo clique do meio **não** enquadra no SketchUp (é do AutoCAD).
    let escala = m.sessao.planta().visao().escala();
    let centro = m.sessao.planta().visao().centro;
    let t = std::time::Instant::now();
    for _ in 0..2 {
        m.planta.ponteiro(
            &mut m.sessao,
            1,
            0,
            100.0,
            100.0,
            editor::Modificadores::NENHUM,
            t,
        );
        m.planta.ponteiro(
            &mut m.sessao,
            1,
            1,
            100.0,
            100.0,
            editor::Modificadores::NENHUM,
            t,
        );
    }
    assert_eq!(m.sessao.planta().visao().escala(), escala);
    assert_eq!(m.sessao.planta().visao().centro, centro);
}

#[test]
fn promob_tambem_desloca_com_o_meio_e_da_zoom_na_roda() {
    let mut m = Mesa::com_projeto(Projeto::novo("Promob"));
    m.sessao.escolher_esquema(EsquemaMouse::Promob);
    usar_o_mouse(&mut m);
}

/// Grava o PNG da imagem em `AXIORDOS_CAPTURAS` (se a variável aponta uma pasta).
fn gravar_captura(img: &vista3d::ImagemCor, nome: &str) {
    use vista3d::exportacao::png::{FormatoPng, codificar_png, textos_padrao};
    let Ok(pasta) = std::env::var("AXIORDOS_CAPTURAS") else {
        return;
    };
    let pasta = PathBuf::from(pasta);
    std::fs::create_dir_all(&pasta).expect("criar a pasta das capturas");
    let rgb: Vec<u8> = img
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut textos = textos_padrao();
    textos.push(("Description".into(), format!("Etapa 5D-2: {nome}")));
    let png = codificar_png(img.largura, img.altura, &rgb, FormatoPng::Rgb8Srgb, &textos)
        .expect("codificar o PNG");
    std::fs::write(pasta.join(format!("{nome}.png")), png).expect("gravar o PNG");
}

/// Quantos pixels da imagem não são papel nem a cor do fundo da janela.
fn pixels_com_tinta(img: &vista3d::ImagemCor) -> usize {
    img.dados
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[..3] != vista3d::desenho2d::FUNDO_PAPEL[..3])
        .count()
}

#[test]
fn com_gpu_a_planta_simples_e_o_comando_em_andamento_viram_imagem() {
    use crate::planta_teste::dispositivo_ou_aviso;
    let Some((device, queue)) = dispositivo_ou_aviso() else {
        return;
    };
    let (projeto, _) = projeto_com_ambiente();
    let mut m = Mesa::com_projeto(projeto);
    m.planta.render = Some(vista3d::desenho2d::Renderizador2D::novo(&device, &queue));
    desenhar_a_planta(&mut m);
    m.planta.enquadrar_tudo(&mut m.sessao);
    let tamanho = (1100, 800);

    // A planta simples pronta.
    let (textura, rotulos) = m
        .planta
        .desenhar(&mut m.sessao, 0, tamanho, 1.0)
        .expect("textura");
    assert_eq!((textura.width(), textura.height()), tamanho);
    assert!(rotulos.escala.starts_with("Escala 1:"));
    let pronta = m
        .planta
        .render
        .as_ref()
        .unwrap()
        .ler_imagem_cor()
        .expect("imagem");
    let tinta = pixels_com_tinta(&pronta);
    assert!(
        tinta > 5000,
        "a planta tem paredes, aberturas e cota: {tinta} px"
    );
    gravar_captura(&pronta, "5d2-planta-simples");

    // Um comando em andamento: o LINE começa na quina da parede (o marcador da captura) e o
    // elástico segue o cursor. O quadro da tela traz o marcador e o elástico.
    m.digitar("L");
    m.mover(ponto(4000.0, 3000.0));
    let q = m.sessao.planta_com(|p, mundo| p.quadro(mundo));
    assert!(
        q.marcador.is_some(),
        "o cursor na quina captura a ponta da parede"
    );
    m.clicar(ponto(4000.0, 3000.0));
    m.mover(ponto(0.0, 0.0));
    let q = m.sessao.planta_com(|p, mundo| p.quadro(mundo));
    assert!(q.elastico.is_some(), "o elástico do ponto ao cursor");
    assert!(
        q.marcador.is_some(),
        "e o marcador da quina de baixo, à esquerda"
    );
    let (textura, rotulos) = m
        .planta
        .desenhar(&mut m.sessao, 0, tamanho, 1.0)
        .expect("textura");
    assert_eq!((textura.width(), textura.height()), tamanho);
    assert_eq!(rotulos.campos.len(), 2, "os campos da entrada dinâmica");
    let andamento = m
        .planta
        .render
        .as_ref()
        .unwrap()
        .ler_imagem_cor()
        .expect("imagem");
    assert!(
        pixels_com_tinta(&andamento) > tinta,
        "o elástico e o marcador somam tinta"
    );
    gravar_captura(&andamento, "5d2-comando-em-andamento");
}
