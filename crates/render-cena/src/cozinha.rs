//! A cozinha de teste do render: o projeto de exemplo do editor (um balcão e um aéreo) mais
//! piso e duas paredes, com câmera e sol fixos. É a mesma cena em todas as provas do motor.

use std::collections::BTreeMap;

use std::sync::Arc;

use editor::Sessao;
use editor::exemplo::{projeto_de_exemplo, projeto_de_exemplo_com_obra};
use modelo::{Id, Movel, PadraoMaterial, Projeto, Transformacao};
use vista3d::realista::texturas::TexturaCena;
use vista3d::{Aparencia, CameraVista, CenaVista, MalhaMundo, Projecao, ReferenciaObjeto, V3};

use vista3d::realista::opcoes::OpcoesRealista;
use vista3d::realista::sol::OrigemDoSol;

use crate::cena::{Camera, CenaRender, ProjecaoDaCamera, Saida, VERSAO_DA_CENA, para_gltf};
use crate::glb::{MaterialRender, PecaRender};
use crate::luz::luz_da_cena;
use crate::projeto::OpcoesDaFoto;

/// O que a cozinha de teste produz: o arquivo de cena e as peças do `.glb`.
pub struct Cozinha {
    pub cena: CenaRender,
    pub pecas: Vec<PecaRender>,
    /// Arquivos de luz (o `.hdr` do céu) a gravar na pasta junto com o JSON e o `.glb`.
    pub arquivos: Vec<(String, Vec<u8>)>,
}

pub(crate) const COR_PISO: [u8; 4] = [150, 118, 86, 255];
const COR_PAREDE: [u8; 4] = [226, 222, 214, 255];

pub(crate) fn caixa_axial(min: V3, max: V3, cor: [u8; 4]) -> MalhaMundo {
    use modelo::Transformacao;
    MalhaMundo::caixa_orientada(
        &Transformacao::translacao(min[0], min[1], min[2]),
        max[0] - min[0],
        max[1] - min[1],
        max[2] - min[2],
        cor,
    )
}

/// Os triângulos de uma malha do mundo, em espaço glTF.
fn triangulos_gltf(m: &MalhaMundo, cor: [u8; 4]) -> Vec<[[f32; 3]; 3]> {
    m.triangulos
        .iter()
        .zip(&m.cores)
        .filter(|(_, c)| **c == cor)
        .map(|(t, _)| {
            [
                para_gltf(m.posicoes[t[0] as usize]),
                para_gltf(m.posicoes[t[1] as usize]),
                para_gltf(m.posicoes[t[2] as usize]),
            ]
        })
        .collect()
}

/// Peças de uma malha: uma por cor distinta (o `.glb` tem um material por peça).
pub(crate) fn pecas_da_malha(nome: &str, m: &MalhaMundo, rugosidade: f32) -> Vec<PecaRender> {
    let mut cores: Vec<[u8; 4]> = Vec::new();
    for c in &m.cores {
        if !cores.contains(c) {
            cores.push(*c);
        }
    }
    cores
        .into_iter()
        .map(|cor| PecaRender {
            sem_sombra: false,
            so_para_a_camera: false,
            nome: nome.to_string(),
            material: MaterialRender::de_srgb(
                format!("{nome} #{:02x}{:02x}{:02x}", cor[0], cor[1], cor[2]),
                cor,
                rugosidade,
                0.0,
            ),
            triangulos: triangulos_gltf(m, cor),
            uvs: Vec::new(),
        })
        .collect()
}

fn normalizar(v: V3) -> V3 {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

/// Luz da cozinha de teste e do projeto de exemplo: sol manual de fim de manhã, vindo da frente e
/// da direita (alto), entrando pelo lado aberto; céu procedural padrão; EV 13 (o padrão do Realista
/// para dia visto por janela). A direção é a de hoje, em vetor do programa (Z para cima).
pub(crate) fn realista_de_teste() -> OpcoesRealista {
    let mut opcoes = OpcoesRealista::default();
    opcoes.sol.origem = sol_manual_de(normalizar([0.45, 0.65, 0.62]));
    opcoes.exposicao_ev = 13.0;
    opcoes
}

/// O sol manual que aponta para `direcao` (vetor do programa, Z para cima): azimute a partir do
/// +Y, no sentido horário, com o norte do projeto em 0, e altura acima do horizonte. É a conta
/// inversa de `direcao_do_azimute` do Realista.
pub(crate) fn sol_manual_de(direcao: V3) -> OrigemDoSol {
    let comprimento = direcao.iter().map(|v| v * v).sum::<f64>().sqrt();
    OrigemDoSol::Manual {
        azimute_graus: direcao[0].atan2(direcao[1]).to_degrees().rem_euclid(360.0),
        altura_graus: (direcao[2] / comprimento).asin().to_degrees(),
    }
}

/// A cozinha de teste, no tamanho de imagem pedido e com `amostras` por pixel.
pub fn cozinha_de_teste(largura: u32, altura: u32, amostras: u32) -> Cozinha {
    let projeto = projeto_de_exemplo();
    let cena_mundo = CenaVista::montar(&projeto, &BTreeMap::new());
    let caixa = cena_mundo.caixa();
    let (min, max) = (caixa.min, caixa.max);

    let mut pecas: Vec<PecaRender> = Vec::new();
    for o in &cena_mundo.objetos {
        // Rugosidade de um MDF melamínico: levemente fosco.
        pecas.extend(pecas_da_malha(&o.nome, &o.malha, 0.45));
    }

    // A ordem das chapas no projeto depende de ids aleatórios; ordenar por nome e posição
    // faz a mesma cozinha dar sempre o mesmo arquivo (e a mesma imagem, com a mesma semente).
    pecas.sort_by(|a, b| {
        let chave = |p: &PecaRender| p.triangulos.first().map(|t| t[0]).unwrap_or([0.0; 3]);
        a.nome.cmp(&b.nome).then_with(|| {
            chave(a)
                .iter()
                .zip(chave(b))
                .map(|(x, y)| x.total_cmp(&y))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    // Quarto aberto: piso, parede do fundo (atrás dos armários) e parede da esquerda.
    let folga = 1800.0;
    let (x0, x1) = (min[0] - folga, max[0] + folga);
    let (y0, y1) = (min[1] - 20.0, max[1] + 3200.0);
    let altura_parede = 2700.0;
    let piso = caixa_axial([x0, y0, -30.0], [x1, y1, 0.0], COR_PISO);
    let fundo = caixa_axial([x0, y0 - 100.0, -30.0], [x1, y0, altura_parede], COR_PAREDE);
    let lateral = caixa_axial(
        [x0 - 100.0, y0 - 100.0, -30.0],
        [x0, y1, altura_parede],
        COR_PAREDE,
    );
    pecas.extend(pecas_da_malha("Piso", &piso, 0.30));
    pecas.extend(pecas_da_malha("Parede do fundo", &fundo, 0.90));
    pecas.extend(pecas_da_malha("Parede lateral", &lateral, 0.90));

    // Câmera na altura dos olhos, de frente e um pouco de lado, olhando o meio dos armários.
    let centro = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, 1000.0];
    let olho = [centro[0] + 1400.0, centro[1] + 3000.0, 1550.0];
    let opcoes = realista_de_teste();
    let camera = Camera {
        olho: para_gltf(olho),
        alvo: para_gltf(centro),
        cima: [0.0, 1.0, 0.0],
        projecao: ProjecaoDaCamera::Perspectiva {
            campo_de_visao_graus: 50.0,
        },
        exposicao_ev: opcoes.exposicao_ev,
    };
    let luz = luz_da_cena(&opcoes);
    let cena = CenaRender {
        versao: VERSAO_DA_CENA,
        modelo: "cozinha.glb".into(),
        saida: Saida {
            limpar_ruido: false,
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera,
        sol: luz.sol,
        ceu: luz.ceu,
        luzes: Vec::new(),
    };
    Cozinha {
        cena,
        pecas,
        arquivos: luz.arquivos,
    }
}

/// O projeto de exemplo do editor com obra, como a foto final o vê: os móveis viram para a sala (as
/// costas encostadas na parede do fundo, em y = 0, e as portas para +Y), com piso de cerâmica
/// (textura gerada) e câmera de 55 graus. Devolve a cena e as opções; o nome dos arquivos é `projeto`.
pub fn cena_do_projeto_de_exemplo(
    largura: u32,
    altura: u32,
    amostras: u32,
) -> (Arc<CenaVista>, OpcoesDaFoto) {
    let mut sessao = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    let antes = sessao.cena();
    let movimentos = movimentos_dos_moveis(&antes, sessao.projeto());
    sessao
        .aplicar_no_projeto(|projeto| {
            projeto.transacao("Virar os móveis do exemplo para a sala", |tx| {
                for m in &movimentos {
                    let nova = Transformacao::translacao(m.x0 + m.largura, m.profundidade, m.z)
                        .compor(&Transformacao::rotacao_z(180.0));
                    tx.alterar(m.movel, |movel| movel.posicao = nova)?;
                }
                Ok(())
            })
        })
        .expect("virar os móveis do exemplo");
    let mut cena = (*sessao.cena()).clone();
    acrescentar_piso(&mut cena);
    let opcoes = OpcoesDaFoto {
        sem_sombra: Vec::new(),
        so_para_a_camera: Vec::new(),
        panorama: false,
        nome: "projeto".into(),
        saida: Saida {
            limpar_ruido: true,
            largura,
            altura,
            amostras,
            semente: 1,
        },
        camera: CameraVista {
            olho: [1500.0, 2850.0, 1500.0],
            alvo: [900.0, 300.0, 1050.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 55.0,
            },
            // Plano próximo e distante: a exportação não os usa.
            perto: 1.0,
            longe: 100_000.0,
        },
        realista: realista_de_teste(),
    };
    (Arc::new(cena), opcoes)
}

/// Um móvel do exemplo, com a posição atual (x0, z) e a largura e a profundidade da caixa das
/// chapas dele, em mm.
struct Movimento {
    movel: Id<Movel>,
    x0: f64,
    z: f64,
    largura: f64,
    profundidade: f64,
}

/// Os móveis que têm chapa na cena, com as medidas da caixa das chapas e a posição atual.
fn movimentos_dos_moveis(cena: &CenaVista, projeto: &Projeto) -> Vec<Movimento> {
    let mut caixas: Vec<(Id<Movel>, V3, V3)> = Vec::new();
    for o in &cena.objetos {
        let ReferenciaObjeto::Chapa { movel, .. } = &o.referencia else {
            continue;
        };
        let movel = *movel;
        match caixas.iter_mut().find(|c| c.0 == movel) {
            Some(c) => {
                for k in 0..3 {
                    c.1[k] = c.1[k].min(o.caixa.min[k]);
                    c.2[k] = c.2[k].max(o.caixa.max[k]);
                }
            }
            None => caixas.push((movel, o.caixa.min, o.caixa.max)),
        }
    }
    caixas
        .into_iter()
        .filter_map(|(movel, min, max)| {
            let posicao = projeto.moveis().obter(movel)?.posicao.aplicar([0.0; 3]);
            Some(Movimento {
                movel,
                x0: posicao[0],
                z: posicao[2],
                largura: max[0] - min[0],
                profundidade: max[1] - min[1],
            })
        })
        .collect()
}

/// Acrescenta o piso (de (0, 0, −20) a (3600, 3000, 0) mm) com a cerâmica gerada, rugosidade 0,35.
fn acrescentar_piso(cena: &mut CenaVista) {
    let textura = cena.adicionar_textura(TexturaCena::gerada(PadraoMaterial::Piso {
        cor: [176, 170, 160],
        cor_junta: [110, 105, 98],
        peca_mm: [600.0, 600.0],
        junta_mm: 3.0,
        semente: 7,
    }));
    let aparencia = cena.adicionar_aparencia(Aparencia {
        textura_cor: Some(textura),
        ..Aparencia::opaca("Piso", [176, 170, 160], 0.35, 0.0)
    });
    let mut malha = caixa_axial(
        [0.0, 0.0, -20.0],
        [3600.0, 3000.0, 0.0],
        [255, 255, 255, 255],
    );
    malha.aparencias = vec![aparencia; malha.triangulos.len()];
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Piso".into(),
        malha,
    );
}

/// A cena da foto 360° com o espelho (de (1, 1200, 2250) a (7, 1800, 2650) mm, reflexo 1,0). As
/// duas fotos do `--panorama` usam esta cena, com e sem teto. A foto comum não tem espelho.
pub fn com_espelho_da_foto_360(cena: &CenaVista) -> Arc<CenaVista> {
    let mut com_espelho = cena.clone();
    acrescentar_espelho(&mut com_espelho);
    Arc::new(com_espelho)
}

/// A mesma cena de `cena_do_projeto_de_exemplo` (ou a da foto 360° com espelho), com o teto
/// acrescentado e marcado em `so_para_a_camera` nas opções. O resto das opções fica igual, para a
/// foto com e sem teto se comparar pixel a pixel.
pub fn com_teto_da_foto_360(
    cena: &CenaVista,
    opcoes: &OpcoesDaFoto,
) -> (Arc<CenaVista>, OpcoesDaFoto) {
    let mut com_teto = cena.clone();
    let teto = acrescentar_teto(&mut com_teto);
    let mut opcoes = opcoes.clone();
    opcoes.so_para_a_camera = vec![teto];
    (Arc::new(com_teto), opcoes)
}

/// Acrescenta o espelho da foto 360° (de (1, 1200, 2250) a (7, 1800, 2650) mm), metal liso com
/// reflexo 1,0, como o espelho da cena de noite.
fn acrescentar_espelho(cena: &mut CenaVista) {
    let aparencia = cena.adicionar_aparencia(Aparencia {
        reflexo: 1.0,
        ..Aparencia::opaca("Espelho", [250, 250, 250], 0.0, 1.0)
    });
    let mut malha = caixa_axial(
        [1.0, 1200.0, 2250.0],
        [7.0, 1800.0, 2650.0],
        [255, 255, 255, 255],
    );
    malha.aparencias = vec![aparencia; malha.triangulos.len()];
    cena.adicionar(
        ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
        "Espelho".into(),
        malha,
    );
}

/// Acrescenta o teto da foto 360° (de (0, 0, 2680) a (3600, 3000, 2685) mm), opaco, branco de forro
/// [246, 245, 241], rugosidade 0,90. Devolve a referência do objeto, para marcar `so_para_a_camera`.
fn acrescentar_teto(cena: &mut CenaVista) -> ReferenciaObjeto {
    let aparencia = cena.adicionar_aparencia(Aparencia::opaca("Forro", [246, 245, 241], 0.90, 0.0));
    let mut malha = caixa_axial(
        [0.0, 0.0, 2680.0],
        [3600.0, 3000.0, 2685.0],
        [255, 255, 255, 255],
    );
    malha.aparencias = vec![aparencia; malha.triangulos.len()];
    let referencia = ReferenciaObjeto::ModeloLivre { objeto: Id::novo() };
    cena.adicionar(referencia, "Forro".into(), malha);
    referencia
}
