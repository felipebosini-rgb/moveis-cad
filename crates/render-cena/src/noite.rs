//! Cena de noite da foto final, pelo caminho do produto: a cozinha do projeto de exemplo (a mesma
//! do `cena_do_projeto_de_exemplo`), gravada por `exportar_para_pasta`.
//!
//! Acrescenta à `CenaVista` do projeto um teto, um painel emissor, um globo opaco, uma porta de
//! vidro e um espelho (medidas em mm, nas constantes e nas funções abaixo), e põe três luzes em
//! `OpcoesRealista::luzes`: um spot sobre a bancada, uma pontual dentro do globo e uma fita sob o
//! aéreo. O sol fica a −20 graus (abaixo do horizonte), o céu é procedural e a exposição é EV 7.
//!
//! As medidas são as do contrato C3b2 (mm, Z para cima).

use modelo::Id;
use vista3d::realista::Luz;
use vista3d::{Aparencia, CameraVista, CenaVista, Projecao, ReferenciaObjeto, V3};

use crate::cozinha::{caixa_axial, cena_do_projeto_de_exemplo, sol_manual_de};
use crate::projeto::OpcoesDaFoto;

/// Exposição da cena de noite, em EV100.
pub const EV_DA_NOITE: f32 = 7.0;
/// Transparência da porta de vidro (0 = opaca, 1 = transparente).
pub const TRANSPARENCIA_DO_VIDRO: f32 = 0.9;
/// Lado da caixa do globo, em mm.
const LADO_DO_GLOBO_MM: f64 = 160.0;
/// Centro do globo (mm): a pontual fica nele.
pub const CENTRO_DO_GLOBO_MM: V3 = [1900.0, 1500.0, 2300.0];

/// A cena de noite e as opções da foto. `com_vidro`: a porta entra (falso no modo `--sem-vidro`).
/// `globo_sem_sombra`: o globo fica em `sem_sombra` (falso no modo `--globo-com-sombra`).
pub fn cena_de_noite(
    largura: u32,
    altura: u32,
    amostras: u32,
    com_vidro: bool,
    globo_sem_sombra: bool,
) -> (CenaVista, OpcoesDaFoto) {
    let (projeto, mut opcoes) = cena_do_projeto_de_exemplo(largura, altura, amostras);
    let mut cena = (*projeto).clone();

    // Teto fosco (de z 2700 a 2720) e painel emissor logo abaixo (3000 cd/m², branco).
    caixa(
        &mut cena,
        "Teto",
        [0.0, 0.0, 2700.0],
        [3600.0, 3000.0, 2720.0],
        Aparencia::opaca("Teto", [236, 236, 236], 0.8, 0.0),
        None,
    );
    let painel = Aparencia {
        emissao: [1.0, 1.0, 1.0],
        intensidade_emissao: 3000.0,
        ..Aparencia::opaca("Painel emissor", [255, 255, 255], 0.8, 0.0)
    };
    caixa(
        &mut cena,
        "Painel emissor",
        [2600.0, 600.0, 2690.0],
        [3000.0, 1000.0, 2699.0],
        painel,
        None,
    );

    // Globo opaco de 160 mm, centrado no centro do globo. Em `sem_sombra` se for o caso.
    let globo = ReferenciaObjeto::Decoracao { malha: Id::novo() };
    let meio = LADO_DO_GLOBO_MM / 2.0;
    let c = CENTRO_DO_GLOBO_MM;
    caixa(
        &mut cena,
        "Globo",
        [c[0] - meio, c[1] - meio, c[2] - meio],
        [c[0] + meio, c[1] + meio, c[2] + meio],
        Aparencia::opaca("Globo opaco", [245, 245, 245], 0.5, 0.0),
        Some(globo),
    );
    opcoes.sem_sombra = if globo_sem_sombra {
        vec![globo]
    } else {
        Vec::new()
    };

    // Porta de vidro de pé: transparência 0,9, cor [204, 226, 235] (a cor do vidro das janelas
    // do programa, `geometria_da_obra.rs`), rugosidade 0,02, 8 mm.
    if com_vidro {
        let vidro = Aparencia {
            transparencia: TRANSPARENCIA_DO_VIDRO,
            cor_base: [204, 226, 235, 255],
            ..Aparencia::opaca("Porta de vidro", [204, 226, 235], 0.02, 0.0)
        };
        caixa(
            &mut cena,
            "Porta de vidro",
            [2000.0, 1200.0, 0.0],
            [2700.0, 1208.0, 2100.0],
            vidro,
            None,
        );
    }

    // Espelho de 800 x 1000 mm na parede do lado do x = 0 (6 mm de espessura), reflexo 1.
    let espelho = Aparencia {
        reflexo: 1.0,
        ..Aparencia::opaca("Espelho", [250, 250, 250], 0.0, 1.0)
    };
    caixa(
        &mut cena,
        "Espelho",
        [0.0, 1300.0, 900.0],
        [6.0, 2100.0, 1900.0],
        espelho,
        None,
    );

    // Luzes: spot de 800 lm sobre a bancada, pontual de 800 lm no centro do globo e fita de 1000
    // lm/m sob o aéreo (x de 900 a 1700, base em z 1500), emitindo para baixo.
    opcoes.realista.luzes = vec![
        Luz::spot(
            [400.0, 750.0, 2650.0],
            [0.0, 0.0, -1.0],
            60.0,
            0.4,
            800.0,
            3000.0,
        ),
        Luz::pontual(c, 800.0, 3000.0),
        Luz::fita(
            [920.0, 200.0, 1480.0],
            [1680.0, 200.0, 1480.0],
            [0.0, 0.0, -1.0],
            1000.0,
            4000.0,
        ),
    ];
    // Sol a −20 graus (abaixo do horizonte), céu procedural, EV 7.
    opcoes.realista.sol.origem = sol_manual_de([0.45, 0.65, -0.2878]);
    opcoes.realista.exposicao_ev = EV_DA_NOITE;
    opcoes.camera = CameraVista {
        olho: [3300.0, 2700.0, 1550.0],
        alvo: [700.0, 300.0, 1150.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 1.0,
        longe: 100_000.0,
    };
    (cena, opcoes)
}

/// Uma caixa (em mm) com a aparência dada; `referencia` (o globo) é a da peça, se houver.
fn caixa(
    cena: &mut CenaVista,
    nome: &str,
    min: V3,
    max: V3,
    aparencia: Aparencia,
    referencia: Option<ReferenciaObjeto>,
) {
    let id = cena.adicionar_aparencia(aparencia);
    let mut malha = caixa_axial(min, max, [255, 255, 255, 255]);
    malha.aparencias = vec![id; malha.triangulos.len()];
    let referencia = referencia.unwrap_or(ReferenciaObjeto::ModeloLivre { objeto: Id::novo() });
    cena.adicionar(referencia, nome.into(), malha);
}
