//! Cena de noite da foto final: a cozinha de teste com teto, luminárias, porta de vidro e espelho.
//!
//! Serve para provar as luzes artificiais, o vidro, o espelho e o `sem_sombra` no Cycles, todos
//! juntos. Sobre a `cozinha_de_teste`: sol a −20 graus (abaixo do horizonte), céu procedural e
//! exposição EV 8. Teto de 20 mm sobre a sala. Luzes: spot de 800 lm e 3000 K no teto sobre o
//! balcão; pontual de 800 lm e 3000 K no centro da sala, a 2,3 m, dentro de um globo opaco de
//! 160 mm (na lista `sem_sombra`, salvo no modo `globo_com_sombra`); fita de 1000 lm/m e 4000 K
//! sob o aéreo, emitindo para baixo. Caixa emissora de 3000 cd/m² colada no teto. Porta de vidro:
//! painel de 8 mm com transparência 0,9, levemente esverdeado, de pé entre a câmera e o centro da
//! sala. Espelho de 800 x 1000 mm na parede do lado esquerdo (x mínimo da sala).
//!
//! Todas as medidas da sala vêm das peças da cozinha (glTF, metros), convertidas para mm do
//! programa. Os nomes "Piso", "Balcão" e "Aéreo" são os dos móveis da cozinha de teste.

use vista3d::V3;
use vista3d::realista::Luz;
use vista3d::realista::opcoes::OpcoesRealista;

use crate::cozinha::{Cozinha, caixa_axial, cozinha_de_teste, pecas_da_malha, sol_manual_de};
use crate::glb::{MaterialRender, PecaRender};
use crate::lampadas::luzes_da_foto;
use crate::luz::luz_da_cena;

/// Exposição da cena de noite, em EV100.
pub const EV_DA_NOITE: f32 = 8.0;
/// Altura da parede (e do teto de baixo), em mm.
const ALTURA_DO_TETO_MM: f64 = 2700.0;
/// Espessura do teto (a caixa de cima do forro), em mm.
const ESPESSURA_DO_TETO_MM: f64 = 20.0;
/// Espessura da porta de vidro, em mm.
const ESPESSURA_DO_VIDRO_MM: f64 = 8.0;
/// Posição (Y do programa, mm) da porta de vidro: entre a câmera e o centro da sala.
const VIDRO_Y_MM: f64 = 2600.0;
/// Centro (Y do programa, mm) do espelho na parede do lado esquerdo: o ponto em que a reflexão
/// da câmera cai no teto emissor e no globo (a parede sem reflexo de sala sai preta).
const ESPELHO_Y_MM: f64 = 1240.0;
/// Transparência da porta de vidro (0 = opaco, 1 = transparente).
pub const TRANSPARENCIA_DO_VIDRO: f32 = 0.9;

/// A cena de noite. `com_vidro`: a porta de vidro entra (falso para a imagem de comparação sem
/// vidro). `globo_sem_sombra`: o globo fica na lista `sem_sombra` (falso para o modo com sombra).
pub fn cena_de_noite(
    largura: u32,
    altura: u32,
    amostras: u32,
    com_vidro: bool,
    globo_sem_sombra: bool,
) -> Cozinha {
    let base = cozinha_de_teste(largura, altura, amostras);
    let mut pecas = base.pecas;
    let mut cena = base.cena;

    let opcoes = noite_realista();
    let luz = luz_da_cena(&opcoes);
    cena.sol = luz.sol;
    cena.ceu = luz.ceu;
    cena.camera.exposicao_ev = EV_DA_NOITE;
    // Câmera própria da noite (metros, glTF): de frente para o centro, com o globo, o vidro, o
    // espelho do lado esquerdo e o teto emissor no quadro. Medidas da cozinha de teste.
    cena.camera.olho = [3.2, 1.3, -3.5];
    cena.camera.alvo = [0.4, 1.1, -1.4];
    cena.camera.cima = [0.0, 1.0, 0.0];
    cena.camera.campo_de_visao_graus = 60.0;

    // Piso e balcão e aéreo, em mm, a partir das peças da cozinha.
    let piso = caixa_das_pecas(&pecas, "Piso").expect("a cozinha de teste tem piso");
    // A cozinha de teste tem só os móveis de balcão ("Base" e "Tampo"): o aéreo é uma caixa nova,
    // de 350 mm de fundo e de 1800 a 2400 mm de altura, na largura do balcão.
    let balcao = caixa_das_pecas(&pecas, "Base").expect("a cozinha de teste tem balcão");
    let aereo = (
        [balcao.0[0], balcao.0[1], 1800.0],
        [balcao.1[0], balcao.0[1] + 350.0, 2400.0],
    );
    pecas.extend(caixa_com_material(
        "Aéreo",
        aereo.0,
        aereo.1,
        material("Aéreo", [226, 222, 214, 255], 0.45, 0.0),
        false,
    ));
    let (x0, y0) = (piso.0[0], piso.0[1]);
    let (x1, y1) = (piso.1[0], piso.1[1]);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);

    // Teto (forro) e caixa emissora logo abaixo dele, de 3000 cd/m².
    pecas.extend(caixa_com_material(
        "Teto",
        [x0, y0, ALTURA_DO_TETO_MM],
        [x1, y1, ALTURA_DO_TETO_MM + ESPESSURA_DO_TETO_MM],
        material("Teto", [236, 236, 236, 255], 0.8, 0.0),
        false,
    ));
    let mut emissor = material("Teto emissor", [255, 255, 255, 255], 0.8, 0.0);
    emissor.emissao = [1.0, 1.0, 1.0];
    emissor.intensidade_emissao = 3000.0;
    pecas.extend(caixa_com_material(
        "Caixa emissora",
        [cx - 300.0, cy - 300.0, ALTURA_DO_TETO_MM - 10.0],
        [cx + 300.0, cy + 300.0, ALTURA_DO_TETO_MM],
        emissor,
        false,
    ));

    // Globo opaco de 160 mm, a 2,3 m, no centro da sala.
    pecas.extend(caixa_com_material(
        "Globo",
        [cx - 80.0, cy - 80.0, 2220.0],
        [cx + 80.0, cy + 80.0, 2380.0],
        material("Globo opaco", [245, 245, 245, 255], 0.5, 0.0),
        globo_sem_sombra,
    ));

    // Porta de vidro de pé entre a câmera e o centro (8 mm, transparência 0,9, esverdeada).
    if com_vidro {
        let mut vidro = material("Porta de vidro", [190, 230, 210, 255], 0.02, 0.0);
        vidro.transmissao = TRANSPARENCIA_DO_VIDRO;
        pecas.extend(caixa_com_material(
            "Porta de vidro",
            [cx - 450.0, VIDRO_Y_MM, 0.0],
            [cx + 450.0, VIDRO_Y_MM + ESPESSURA_DO_VIDRO_MM, 2000.0],
            vidro,
            false,
        ));
    }

    // Espelho de 800 x 1000 mm na parede do lado esquerdo (x mínimo da sala), de pé.
    pecas.extend(caixa_com_material(
        "Espelho",
        [x0 + 2.0, ESPELHO_Y_MM - 400.0, 900.0],
        [x0 + 7.0, ESPELHO_Y_MM + 400.0, 1900.0],
        material("Espelho", [250, 250, 250, 255], 0.0, 1.0),
        false,
    ));

    // Luzes: spot sobre o balcão, pontual no globo e fita sob o aéreo.
    let spot = Luz::spot(
        [
            (balcao.0[0] + balcao.1[0]) / 2.0,
            (balcao.0[1] + balcao.1[1]) / 2.0,
            2650.0,
        ],
        [0.0, 0.0, -1.0],
        60.0,
        0.4,
        800.0,
        3000.0,
    );
    let pontual = Luz::pontual([cx, cy, 2300.0], 800.0, 3000.0);
    let z_fita = aereo.0[2] - 30.0;
    let y_fita = (aereo.0[1] + aereo.1[1]) / 2.0;
    let fita = Luz::fita(
        [aereo.0[0], y_fita, z_fita],
        [aereo.1[0], y_fita, z_fita],
        [0.0, 0.0, -1.0],
        1000.0,
        4000.0,
    );
    cena.luzes = luzes_da_foto(&[spot, pontual, fita], [0.0; 3]).luzes;

    Cozinha {
        cena,
        pecas,
        arquivos: luz.arquivos,
    }
}

/// O Realista da noite: sol a −20 graus de altura (abaixo do horizonte) e céu procedural.
fn noite_realista() -> OpcoesRealista {
    let mut opcoes = OpcoesRealista::default();
    // Vetor com altura −20 graus: z / |v| = sen(−20°), na direção de +X e +Y.
    opcoes.sol.origem = sol_manual_de([0.45, 0.65, -0.2878]);
    opcoes.exposicao_ev = EV_DA_NOITE;
    opcoes
}

/// Um material pelo nome e pela cor sRGB, sem textura.
fn material(nome: &str, cor: [u8; 4], rugosidade: f32, metalico: f32) -> MaterialRender {
    MaterialRender::de_srgb(nome, cor, rugosidade, metalico)
}

/// Uma caixa (em mm) com o material dado; `sem_sombra` vai para as peças.
fn caixa_com_material(
    nome: &str,
    min: V3,
    max: V3,
    material: MaterialRender,
    sem_sombra: bool,
) -> Vec<PecaRender> {
    let malha = caixa_axial(min, max, [255, 255, 255, 255]);
    let mut pecas = pecas_da_malha(nome, &malha, material.rugosidade);
    for p in &mut pecas {
        p.material = material.clone();
        p.sem_sombra = sem_sombra;
    }
    pecas
}

/// A caixa (mm, Z para cima) das peças cujo nome começa por `prefixo`; `None` se não há nenhuma.
fn caixa_das_pecas(pecas: &[PecaRender], prefixo: &str) -> Option<(V3, V3)> {
    let mut minimo = [f64::INFINITY; 3];
    let mut maximo = [f64::NEG_INFINITY; 3];
    let mut achou = false;
    for p in pecas.iter().filter(|p| p.nome.starts_with(prefixo)) {
        for triangulo in &p.triangulos {
            for v in triangulo {
                // glTF (metros, Y para cima) -> mm do programa (Z para cima): inverso de `para_gltf`.
                let mm = [
                    f64::from(v[0]) * 1000.0,
                    -f64::from(v[2]) * 1000.0,
                    f64::from(v[1]) * 1000.0,
                ];
                achou = true;
                for k in 0..3 {
                    minimo[k] = minimo[k].min(mm[k]);
                    maximo[k] = maximo[k].max(mm[k]);
                }
            }
        }
    }
    achou.then_some((minimo, maximo))
}
