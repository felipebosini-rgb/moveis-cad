//! Fixture do navegador (`crates/web/testes/dados/parede-do-windows.axarq`): a sala de `comum::cena(0.0)`, com um
//! balcão em L na parede de baixo e, na de cima, um balcão simples de 800 com uma divisória que não cabe (o preparo
//! de `pecas.rs`: a divisória fica com a esquerda fixa em 500, e depois o balcão encolhe para 500) e, 400 mm depois
//! dele, um balcão simples de 600 com bancada. Dado inventado.
//!
//! O teste `gerar_parede_do_windows_para_o_navegador` é `#[ignore]`: rodar à mão, quando o arquivo precisar mudar
//! (`cargo test -p croqui_movel --test fixture_web -- --ignored`). O outro teste, sem `#[ignore]`, abre o arquivo que
//! está no repositório e confere o que o `parede.mjs` espera.

mod comum;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arquivo::{Configuracao, Documento};
use chapas::IdsAleatorios;
use comum::{Cena, balcao_em_l, cena, face_de, ret};
use croqui::elevacao::{Canto, face, face_no_toque};
use croqui_movel::{
    MudancaDoMovel, TipoDeMovel, corrigir_movel, criar_movel, moveis_da_face, pecas_da_face,
    por_peca,
};
use modelo::{BancadaVisual, Id, Material, Movel, PontoPlanta, Projeto, TipoMaterial};

/// Pasta temporária do teste (o `Documento::novo` quer uma pasta de recuperação), apagada no fim.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        let agora = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let caminho = std::env::temp_dir().join(format!(
            "axiordos-fixture-web-{}-{agora}",
            std::process::id()
        ));
        std::fs::create_dir_all(&caminho).expect("pasta temporária do teste");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn configuracao(pasta: &Path) -> Configuracao {
    let mut cfg = Configuracao::padrao();
    cfg.pasta_recuperacao = Some(pasta.to_path_buf());
    cfg.tempo_de_novas_tentativas = Duration::ZERO;
    cfg
}

/// O balcão simples da parede de cima (x 500 a 1300 da face, como o nicho de `pecas.rs`), com a divisória em x 1027 e
/// depois o balcão encolhido para 500: a esquerda fixa passa do vão.
fn balcao_com_divisoria_que_nao_cabe(c: &mut Cena) -> Id<Movel> {
    let f = face_de(c, c.cima, 2000.0, 3075.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão de cima é criado");
    let m = criado.movel;
    let f = face_de(c, c.cima, 2000.0, 3075.0);
    por_peca(
        &mut c.projeto,
        &f,
        &[[1027.0, 200.0], [1027.0, 600.0]],
        &mut IdsAleatorios,
    )
    .expect("a divisória é posta");
    let f = face_de(c, c.cima, 2000.0, 3075.0);
    corrigir_movel(
        &mut c.projeto,
        &f,
        m,
        &MudancaDoMovel {
            distancia: None,
            largura: Some(500.0),
            altura: None,
            base: None,
            profundidade: None,
        },
        Canto::Esquerdo,
        &mut IdsAleatorios,
    )
    .expect("o balcão encolhe");
    m
}

/// O balcão simples de 600 da parede de cima, 400 mm depois do outro (que acaba em x 1000 da face), com bancada de
/// um material visual inventado (`TipoMaterial::Outro`) no próprio projeto.
fn balcao_com_bancada(c: &mut Cena) -> Id<Movel> {
    let f = face_de(c, c.cima, 2000.0, 3075.0);
    let (criado, _) = criar_movel(
        &mut c.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(1400.0, 2000.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão com bancada é criado");
    let m = criado.movel;
    c.projeto
        .transacao("bancada no balcão de cima", |tx| {
            let material = tx.inserir(Material {
                nome: "Quartzo inventado".into(),
                codigo: "QTZ-TESTE".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: Some([240, 240, 240]),
                textura: None,
                aparencia: None,
            });
            tx.alterar(m, |mv: &mut Movel| {
                mv.bancada = Some(BancadaVisual::com_material(material));
            })?;
            Ok(())
        })
        .expect("a bancada entra no balcão");
    // Uma prateleira regulável no vão do balcão (como `editar` em `pecas.rs`, pela mesma função pública do editor).
    let raiz = c
        .projeto
        .obter(m)
        .and_then(|mv| mv.receita.clone())
        .expect("o balcão com bancada tem receita")
        .trechos[0]
        .interior
        .no;
    let mut s = editor::Sessao::com_projeto(c.projeto.clone());
    s.editar_movel(
        m,
        editor::EdicaoDoMovel::Prateleiras {
            no: raiz,
            quantidade: 1,
        },
    )
    .expect("o Windows põe a prateleira regulável");
    c.projeto = s.projeto().clone();
    m
}

#[test]
#[ignore = "gera ../web/testes/dados/parede-do-windows.axarq (rodar à mão quando o arquivo precisar mudar)"]
fn gerar_parede_do_windows_para_o_navegador() {
    let mut c = cena(0.0);
    balcao_em_l(&mut c);
    balcao_com_divisoria_que_nao_cabe(&mut c);
    balcao_com_bancada(&mut c);

    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/testes/dados/parede-do-windows.axarq");
    let pasta = Pasta::nova();
    let cfg = configuracao(&pasta.0);
    let mut documento = Documento::novo(&c.projeto, cfg).expect("documento novo");
    documento
        .salvar_como(&caminho, &c.projeto)
        .expect("gravar o arquivo da parede do Windows");
}

/// A parede (de baixo ou de cima) que fica no `y` dado, com os dois extremos nele.
fn parede_em_y(projeto: &Projeto, y: f64) -> Id<modelo::Parede> {
    projeto
        .paredes()
        .iter()
        .find(|(_, p)| {
            let PontoPlanta { y: a, .. } = p.inicio;
            let PontoPlanta { y: b, .. } = p.fim;
            (a - y).abs() < 1e-6 && (b - y).abs() < 1e-6
        })
        .map(|(id, _)| id)
        .expect("a parede do y pedido")
}

#[test]
fn arquivo_do_repositorio_abre_com_o_movel_em_l_e_a_divisoria_fora_do_balcao() {
    let caminho =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/testes/dados/parede-do-windows.axarq");
    let aberto = arquivo::Documento::abrir_somente_leitura(&caminho, Configuracao::padrao())
        .expect("o arquivo do repositório abre");
    let projeto = aberto.projeto;

    // Parede de baixo: um móvel que não é simples (o balcão em L).
    let baixo = parede_em_y(&projeto, -75.0);
    let f_baixo = face_da_parede(&projeto, baixo, 2000.0, -75.0);
    let de_baixo = moveis_da_face(&projeto, &f_baixo).expect("móveis da face de baixo");
    assert!(
        de_baixo.iter().any(|m| !m.muda_de_medida),
        "na parede de baixo há um móvel que não é simples: {de_baixo:?}"
    );

    // Parede de cima: dois móveis simples, um com a divisória cuja esquerda passa do móvel e outro com bancada.
    assert_eq!(
        projeto.moveis().iter().count(),
        3,
        "o arquivo tem três móveis: o em L e os dois de cima"
    );
    let cima = parede_em_y(&projeto, 3075.0);
    let f_cima = face_da_parede(&projeto, cima, 2000.0, 3075.0);
    let de_cima = pecas_da_face(&projeto, &f_cima).expect("peças da face de cima");
    let simples: Vec<_> = de_cima.iter().filter(|p| p.movel.muda_de_medida).collect();
    assert_eq!(
        simples.len(),
        2,
        "na parede de cima há dois móveis simples: {de_cima:?}"
    );
    let novo = simples
        .iter()
        .find(|p| {
            projeto
                .obter(p.movel.movel)
                .is_some_and(|m| m.bancada.is_some())
        })
        .expect("um móvel simples de cima tem bancada");
    assert!(
        (novo.movel.distancia - 1400.0).abs() < 1e-3,
        "o balcão com bancada está a 1400 da face: {novo:?}"
    );
    let balcao = simples
        .iter()
        .find(|p| p.movel.movel != novo.movel.movel)
        .expect("o outro balcão de cima");
    // B (o com bancada) tem 1 contorno em `outras` (a prateleira regulável), mais largo que alto, e continua simples.
    assert!(novo.movel.muda_de_medida, "B continua simples: {novo:?}");
    assert_eq!(novo.outras.len(), 1, "B tem 1 contorno em outras: {novo:?}");
    let contorno = &novo.outras[0];
    assert!(
        contorno.x1 - contorno.x0 > contorno.z1 - contorno.z0,
        "o contorno de B é mais largo que alto: {contorno:?}"
    );
    let fora = balcao.pecas.iter().any(|peca| {
        let (ini, fim) = (
            balcao.movel.distancia,
            balcao.movel.distancia + balcao.movel.largura,
        );
        peca.x0 < ini || peca.x0 > fim
    });
    assert!(fora, "a peça de x0 fora do móvel: {balcao:?}");
}

/// A face da `parede` tocada em `(x, y)`, como a tela a vê: o nível é o do ambiente da parede.
fn face_da_parede(
    projeto: &Projeto,
    parede: Id<modelo::Parede>,
    x: f64,
    y: f64,
) -> croqui::elevacao::Face {
    let amb = projeto.obter(parede).expect("parede").ambiente;
    let nivel = projeto
        .obter(amb)
        .and_then(|a| a.nivel)
        .expect("o ambiente tem nível");
    let alvo =
        face_no_toque(projeto, nivel, parede, PontoPlanta::novo(x, y)).expect("toque na parede");
    face(projeto, nivel, &alvo).expect("face da parede")
}
