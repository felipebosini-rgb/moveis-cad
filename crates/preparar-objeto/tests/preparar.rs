//! Testes da preparação de objetos: malha, texturas, alfa, exame, tamanho do GLB, determinismo e miniatura.
//! Cenas sintéticas (sem arquivos do acervo). A miniatura pede GPU: sem adaptador, o teste avisa e passa.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage};
use importador::Cena;
use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Eixo, Malha, Material, No, Textura};
use preparar_objeto::{
    Desfecho, ModoDeAlfa, Objeto, Opcoes, Recusa, preparar_arquivo, preparar_cena, texturas,
};
use vista3d::wgpu;

/// Grade quadrada de `n` x `n` células (2 n² triângulos) com 1 m de lado, em metros (`mm_por_unidade` = 1000).
/// `amplitude_m` é a altura da ondulação; com 0.002 m a redução fica dentro de 3 mm.
fn grade(n: usize, amplitude_m: f64) -> Vec<Triangulo> {
    let ponto = |i: usize, j: usize| -> [f64; 3] {
        let x = i as f64 / n as f64;
        let y = j as f64 / n as f64;
        let z = amplitude_m
            * (x * std::f64::consts::PI * 4.0).sin()
            * (y * std::f64::consts::PI * 4.0).cos();
        [x, y, z]
    };
    let mut triangulos = Vec::with_capacity(2 * n * n);
    for i in 0..n {
        for j in 0..n {
            let a = ponto(i, j);
            let b = ponto(i + 1, j);
            let c = ponto(i + 1, j + 1);
            let d = ponto(i, j + 1);
            for posicoes in [[a, b, c], [a, c, d]] {
                triangulos.push(Triangulo {
                    posicoes,
                    uvs: None,
                    uv_para_veio: true,
                    material: Some(0),
                });
            }
        }
    }
    triangulos
}

/// Um cubo de 12 triângulos com `lado_m` de aresta: a peça pequena (um puxador, por exemplo).
fn cubo(lado_m: f64) -> Vec<Triangulo> {
    let v = |x: f64, y: f64, z: f64| [x * lado_m, y * lado_m, z * lado_m];
    let faces = [
        [v(0., 0., 0.), v(1., 0., 0.), v(1., 1., 0.), v(0., 1., 0.)],
        [v(0., 0., 1.), v(1., 0., 1.), v(1., 1., 1.), v(0., 1., 1.)],
        [v(0., 0., 0.), v(1., 0., 0.), v(1., 0., 1.), v(0., 0., 1.)],
        [v(0., 1., 0.), v(1., 1., 0.), v(1., 1., 1.), v(0., 1., 1.)],
        [v(0., 0., 0.), v(0., 1., 0.), v(0., 1., 1.), v(0., 0., 1.)],
        [v(1., 0., 0.), v(1., 1., 0.), v(1., 1., 1.), v(1., 0., 1.)],
    ];
    faces
        .iter()
        .flat_map(|[a, b, c, d]| {
            [[*a, *b, *c], [*a, *c, *d]].map(|posicoes| Triangulo {
                posicoes,
                uvs: None,
                uv_para_veio: true,
                material: Some(0),
            })
        })
        .collect()
}

/// Grade ondulada de `n` x `n` células sobre um quadrado de `lado_m`, com ondulação de `amp_m` e `ciclos`
/// ondas por metro (o `grade` é o caso `lado_m = 1`, `ciclos = 2`). Com ciclos altos, a ondulação é de
/// detalhe fino: o simplificador não reduz sem passar do desvio.
fn ondulada(n: usize, lado_m: f64, amp_m: f64, ciclos: f64) -> Vec<Triangulo> {
    let ponto = |i: usize, j: usize| -> [f64; 3] {
        let x = i as f64 / n as f64;
        let y = j as f64 / n as f64;
        let tau = std::f64::consts::TAU;
        [
            x * lado_m,
            y * lado_m,
            amp_m * (x * tau * ciclos).sin() * (y * tau * ciclos).cos(),
        ]
    };
    let mut triangulos = Vec::with_capacity(2 * n * n);
    for i in 0..n {
        for j in 0..n {
            let a = ponto(i, j);
            let b = ponto(i + 1, j);
            let c = ponto(i + 1, j + 1);
            let d = ponto(i, j + 1);
            for posicoes in [[a, b, c], [a, c, d]] {
                triangulos.push(Triangulo {
                    posicoes,
                    uvs: None,
                    uv_para_veio: true,
                    material: Some(0),
                });
            }
        }
    }
    triangulos
}

/// Um cilindro de `raio_m` e `comprimento_m` ao longo de Z, com `segmentos` lados e tampas em leque (4 * segmentos
/// triângulos, com as tampas). É o fio: um cabo ou haste fina.
fn cilindro(raio_m: f64, comprimento_m: f64, segmentos: usize) -> Vec<Triangulo> {
    let ponto = |i: usize, z: f64| -> [f64; 3] {
        let a = std::f64::consts::TAU * i as f64 / segmentos as f64;
        [raio_m * a.cos(), raio_m * a.sin(), z]
    };
    let tri = |posicoes: [[f64; 3]; 3]| Triangulo {
        posicoes,
        uvs: None,
        uv_para_veio: true,
        material: Some(0),
    };
    let mut triangulos = Vec::new();
    for i in 0..segmentos {
        let j = (i + 1) % segmentos;
        let (a0, a1) = (ponto(i, 0.0), ponto(j, 0.0));
        let (b0, b1) = (ponto(i, comprimento_m), ponto(j, comprimento_m));
        triangulos.push(tri([a0, a1, b1]));
        triangulos.push(tri([a0, b1, b0]));
    }
    let (c0, c1) = ([0.0, 0.0, 0.0], [0.0, 0.0, comprimento_m]);
    for i in 0..segmentos {
        let j = (i + 1) % segmentos;
        triangulos.push(tri([c0, ponto(j, 0.0), ponto(i, 0.0)]));
        triangulos.push(tri([c1, ponto(i, comprimento_m), ponto(j, comprimento_m)]));
    }
    triangulos
}

/// Multiplica as posições (em metros) por `k`.
fn escalar(triangulos: &[Triangulo], k: f64) -> Vec<Triangulo> {
    triangulos
        .iter()
        .map(|t| Triangulo {
            posicoes: t.posicoes.map(|p| p.map(|c| c * k)),
            uvs: t.uvs,
            uv_para_veio: t.uv_para_veio,
            material: t.material,
        })
        .collect()
}

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn no(malha: usize, matriz: [f64; 16], visivel: bool) -> No {
    No {
        indice_origem: 0,
        nome: Some(format!("nó {malha}")),
        pai: None,
        filhos: Vec::new(),
        matriz_local: matriz,
        matriz_global: matriz,
        malha: Some(malha),
        extras: (!visivel).then(|| serde_json::json!({"skp": {"visivel": false}})),
        candidata: None,
        corpos: Vec::new(),
    }
}

/// Uma malha da cena de teste: os triângulos e quantos nós (com a matriz identidade) a usam.
struct MalhaDeTeste {
    triangulos: Vec<Triangulo>,
    usos: usize,
}

/// Um material da cena de teste: o nome e, se houver, a textura de cor (PNG ou JPEG).
struct MaterialDeTeste {
    nome: &'static str,
    textura: Option<Vec<u8>>,
}

/// Cena com as malhas dadas (cada uma com `usos` nós), e os materiais dados. Os triângulos apontam para o
/// material 0 (ou para o material que já trazem).
fn cena_de(malhas: Vec<MalhaDeTeste>, materiais: Vec<MaterialDeTeste>) -> Cena {
    cena_de_com_matriz(malhas, materiais, IDENTIDADE, true)
}

fn cena_de_com_matriz(
    malhas: Vec<MalhaDeTeste>,
    materiais: Vec<MaterialDeTeste>,
    matriz: [f64; 16],
    visivel: bool,
) -> Cena {
    let mut texturas: Vec<Textura> = Vec::new();
    let mut materiais_cena = Vec::new();
    for material in &materiais {
        let textura_cor_base = material.textura.as_ref().map(|bytes| {
            texturas.push(Textura {
                nome: Some(format!("cor de {}", material.nome)),
                arquivo: None,
                bytes: Some(Arc::from(bytes.as_slice())),
            });
            texturas.len() - 1
        });
        materiais_cena.push(Material {
            nome: Some(material.nome.to_owned()),
            cor_base: [1.0, 1.0, 1.0, 1.0],
            textura_cor_base,
            opacidade: 1.0,
            vidro: false,
            extras: None,
        });
    }
    let mut nos = Vec::new();
    let mut malhas_cena = Vec::new();
    for (indice, malha) in malhas.into_iter().enumerate() {
        for _ in 0..malha.usos {
            nos.push(no(indice, matriz, visivel));
        }
        malhas_cena.push(Malha {
            nome: Some(format!("malha {indice}")),
            triangulos: malha.triangulos,
            extras: None,
        });
    }
    let raizes: Vec<usize> = (0..nos.len()).collect();
    Cena {
        formato: Formato::Glb,
        nos,
        raizes,
        malhas: malhas_cena,
        materiais: materiais_cena,
        texturas,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: Some("teste".to_owned()),
        extras: None,
        medicao_incompleta: None,
    }
}

/// Cena com uma malha (um nó) e um material, com textura de cor opcional.
fn cena_com(
    triangulos: Vec<Triangulo>,
    nome_material: &'static str,
    textura: Option<Vec<u8>>,
) -> Cena {
    cena_de(
        vec![MalhaDeTeste {
            triangulos,
            usos: 1,
        }],
        vec![MaterialDeTeste {
            nome: nome_material,
            textura,
        }],
    )
}

fn png_rgba(largura: u32, altura: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let imagem = RgbaImage::from_fn(largura, altura, |x, y| Rgba(pixel(x, y)));
    let mut saida = Vec::new();
    image::codecs::png::PngEncoder::new(&mut saida)
        .write_image(imagem.as_raw(), largura, altura, ExtendedColorType::Rgba8)
        .expect("PNG de teste");
    saida
}

fn jpeg_rgb(largura: u32, altura: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let imagem = image::RgbImage::from_fn(largura, altura, |x, y| image::Rgb(pixel(x, y)));
    let mut saida = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut saida, 90)
        .write_image(imagem.as_raw(), largura, altura, ExtendedColorType::Rgb8)
        .expect("JPEG de teste");
    saida
}

/// Ruído determinístico (para a textura não comprimir de graça).
fn ruido(x: u32, y: u32) -> u8 {
    let h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263));
    (h ^ (h >> 13)).wrapping_mul(1_274_126_177) as u8
}

fn sem_miniatura() -> Opcoes {
    Opcoes {
        miniatura: false,
        origem: Some("teste sintético".to_owned()),
        ..Opcoes::default()
    }
}

fn aprovado(desfecho: Desfecho) -> Objeto {
    match desfecho {
        Desfecho::Aprovado(objeto) => *objeto,
        Desfecho::Recusado(recusa) => panic!("esperava aprovado, veio recusa: {}", recusa.motivo),
    }
}

fn recusado(desfecho: Desfecho) -> Recusa {
    match desfecho {
        Desfecho::Recusado(recusa) => *recusa,
        Desfecho::Aprovado(_) => panic!("esperava recusa, veio aprovado"),
    }
}

/// Lê o GLB de saída e devolve a textura de cor (bytes) do primeiro material que tem uma.
fn textura_do_glb(glb: &[u8]) -> Vec<u8> {
    let cena = importador::gltf::ler_glb(glb, &importador::Opcoes::default()).expect("GLB relido");
    cena.texturas
        .iter()
        .find_map(|t| t.bytes.as_deref().map(<[u8]>::to_vec))
        .expect("o GLB de saída tem textura")
}

fn gpu() -> Option<&'static (wgpu::Device, wgpu::Queue)> {
    static GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let instancia =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adaptador =
            pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                ..Default::default()
            }))
            .ok()?;
        pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
            ..Default::default()
        }))
        .ok()
    })
    .as_ref()
}

#[test]
fn malha_dentro_do_teto_nao_muda() {
    let cena = cena_com(grade(5, 0.002), "Madeira", None);
    let objeto = aprovado(preparar_cena(
        &cena,
        "pequeno.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    assert_eq!(objeto.laudo.triangulos.antes, 50);
    assert_eq!(objeto.laudo.triangulos.depois, 50);
    assert!(objeto.laudo.desvio.is_none());
    assert_eq!(objeto.laudo.resultado, "aprovado");
    assert!(
        objeto
            .laudo
            .alterado
            .starts_with("teste sintético; malha de 50 triângulos"),
        "{}",
        objeto.laudo.alterado
    );
    assert!(
        objeto.laudo.alterado.ends_with("sem textura"),
        "{}",
        objeto.laudo.alterado
    );
}

#[test]
fn malha_acima_do_teto_e_reduzida_dentro_do_desvio() {
    let cena = cena_com(grade(40, 0.002), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 800,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "grade.glb", 0, &[], &opcoes, None));
    let laudo = &objeto.laudo;
    assert_eq!(laudo.triangulos.antes, 3200);
    assert!(
        laudo.triangulos.depois <= 800,
        "depois: {}",
        laudo.triangulos.depois
    );
    let desvio = laudo
        .desvio
        .as_ref()
        .expect("houve redução, então há desvio");
    assert!(desvio.medido_mm <= desvio.limite_mm, "{desvio:?}");
    let caixa = laudo.caixa_mm.as_ref().expect("caixa");
    for lado in 0..6 {
        assert!(
            (caixa.antes[lado] - caixa.depois[lado]).abs() <= 1.0,
            "lado {lado}: {caixa:?}"
        );
    }
    assert!(
        laudo.alterado.contains("malha reduzida de 3.200 para"),
        "{}",
        laudo.alterado
    );
}

#[test]
fn desvio_acima_do_limite_recusa() {
    let cena = cena_com(grade(40, 0.05), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 800,
        desvio_maximo_mm: 0.0,
        desvio_relativo_diagonal: 0.0,
        ..sem_miniatura()
    };
    let recusa = recusado(preparar_cena(&cena, "onda.glb", 0, &[], &opcoes, None));
    assert!(recusa.motivo.contains("desvio"), "{}", recusa.motivo);
    assert_eq!(recusa.laudo.resultado, "recusado");
    assert_eq!(recusa.laudo.motivo.as_deref(), Some(recusa.motivo.as_str()));
    // A recusa pela malha grava o total real (não zero): o laudo continua dizendo o que tinha.
    assert_eq!(recusa.laudo.triangulos.depois, 3200);
}

#[test]
fn recusa_pelo_teto_grava_o_total_alcancado_e_nao_zero() {
    // Malha ondulada que não chega ao teto dentro de 3 mm: a recusa diz quanto ficou e o laudo tem o mesmo número.
    let cena = cena_com(grade(20, 0.05), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 100,
        ..sem_miniatura()
    };
    let recusa = recusado(preparar_cena(&cena, "onda.glb", 0, &[], &opcoes, None));
    assert!(
        recusa.motivo.contains("não chega ao teto"),
        "{}",
        recusa.motivo
    );
    let depois = recusa.laudo.triangulos.depois;
    assert_ne!(depois, 0, "o laudo não pode gravar zero");
    assert!(
        recusa.motivo.contains(&format!("ficou com {depois};")),
        "laudo ({depois}) e motivo ({}) devem dizer o mesmo total",
        recusa.motivo
    );
}

#[test]
fn malha_pouco_acima_do_teto_e_reduzida_ao_teto() {
    // O caso de 40.001 a 44.400 triângulos (só 1% acima do teto). A regra antiga de 10% recusava; agora reduz.
    // Em tamanho reduzido para o teste ser rápido em build de depuração; o real está em `briefing` (T5).
    let cena = cena_com(grade(45, 0.0), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 4_000,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "grade.glb", 0, &[], &opcoes, None));
    assert_eq!(objeto.laudo.triangulos.antes, 4_050);
    assert!(
        objeto.laudo.triangulos.depois <= 4_000,
        "{:?}",
        objeto.laudo.triangulos
    );
}

#[test]
fn orcamento_repartido_entre_malhas_grade_lisa_e_irregular() {
    // Uma grade lisa de 3.200 e uma irregular de 800 que não reduz dentro de 3 mm (ondulação de 20 mm com
    // vinte e cinco ondas por metro: o desvio de um colapso passa de 9 mm). A irregular não chega ao alvo, fica como está, e a lisa recebe o orçamento que sobrou
    // numa segunda rodada. Sem a segunda rodada a lisa seria recusada: ela ficaria com o alvo da primeira.
    let cena = cena_de(
        vec![
            MalhaDeTeste {
                triangulos: grade(40, 0.0),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: ondulada(20, 1.0, 0.02, 25.0),
                usos: 1,
            },
        ],
        vec![MaterialDeTeste {
            nome: "Madeira",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: 3_000,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "duas.glb", 0, &[], &opcoes, None));
    assert_eq!(objeto.laudo.triangulos.antes, 4_000);
    assert!(
        objeto.laudo.triangulos.depois <= 3_000,
        "{:?}",
        objeto.laudo.triangulos
    );
    let relido =
        importador::gltf::ler_glb(&objeto.glb, &importador::Opcoes::default()).expect("GLB relido");
    assert!(
        relido.malhas.iter().any(|m| m.triangulos.len() == 800),
        "a irregular sai inteira, com 800 triângulos"
    );
}

#[test]
fn fio_fino_e_puxador_pequenos_saem_intactos_e_fora_do_orcamento() {
    // Um fio de 4 mm por 500 mm (64 triângulos) e um puxador de 20 mm (12 triângulos) ao lado de uma grade que
    // precisa reduzir. Antes, só a malha de até 4 triângulos ficava de fora: o fio perdia 68% do volume.
    let cena = cena_de(
        vec![
            MalhaDeTeste {
                triangulos: grade(40, 0.002),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: cilindro(0.002, 0.5, 16),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: cubo(0.02),
                usos: 1,
            },
        ],
        vec![MaterialDeTeste {
            nome: "Metal",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: 1_500,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "fio.glb", 0, &[], &opcoes, None));
    assert!(objeto.laudo.triangulos.depois <= 1_500);
    let relido =
        importador::gltf::ler_glb(&objeto.glb, &importador::Opcoes::default()).expect("GLB relido");
    let fio = relido
        .malhas
        .iter()
        .find(|m| m.triangulos.len() == 64)
        .expect("o fio de 64 triângulos sai intacto");
    // Em metros (as unidades do arquivo): o fio tem raio de 2 mm, então o maior raio tem de dar 0,002.
    let raio = fio
        .triangulos
        .iter()
        .flat_map(|t| t.posicoes)
        .map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt())
        .fold(0.0f64, f64::max);
    assert!((raio - 0.002).abs() < 1e-5, "raio do fio: {raio} m");
    assert!(
        relido.malhas.iter().any(|m| m.triangulos.len() == 12),
        "o puxador de 12 triângulos sai intacto"
    );
}

#[test]
fn malha_pequena_dentro_do_teto_nao_e_reduzida() {
    // Duas malhas pequenas (288 triângulos cada) somam 576; com teto de 1.000 e uma grade grande, elas cabem
    // inteiras e ficam como estão.
    let cena = cena_de(
        vec![
            MalhaDeTeste {
                triangulos: grade(12, 0.002),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: grade(40, 0.002),
                usos: 1,
            },
        ],
        vec![MaterialDeTeste {
            nome: "Madeira",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: 1_000,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "pequena.glb", 0, &[], &opcoes, None));
    assert!(objeto.laudo.triangulos.depois <= 1_000);
    let relido =
        importador::gltf::ler_glb(&objeto.glb, &importador::Opcoes::default()).expect("GLB relido");
    assert!(
        relido.malhas.iter().any(|m| m.triangulos.len() == 288),
        "a malha pequena fica com 288 triângulos"
    );
}

#[test]
fn malhas_pequenas_entram_no_orcamento_quando_so_elas_passam_do_teto() {
    // Duas malhas de 288 triângulos somam 576, com teto de 300: só elas já passam do teto, então as duas
    // reduzem. Sem isso, o teto seria ignorado.
    let cena = cena_de(
        vec![
            MalhaDeTeste {
                triangulos: grade(12, 0.002),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: grade(12, 0.002),
                usos: 1,
            },
        ],
        vec![MaterialDeTeste {
            nome: "Madeira",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: 300,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "duas.glb", 0, &[], &opcoes, None));
    assert_eq!(objeto.laudo.triangulos.antes, 576);
    assert!(
        objeto.laudo.triangulos.depois <= 300,
        "{:?}",
        objeto.laudo.triangulos
    );
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: 70 s em debug")]
fn desvio_de_cada_malha_nao_passa_de_2_por_cento_da_propria_diagonal() {
    confere_desvio_por_malha(30, 45, 2_500);
}

#[test]
fn desvio_de_cada_malha_em_escala_pequena() {
    let medido_mm = confere_desvio_por_malha(20, 30, 1_100);
    // Sem esta conferência, uma redução que não desvia nada também passaria.
    assert!(
        medido_mm > 1.0,
        "o desvio medido ({medido_mm} mm) tinha de passar de 1 mm"
    );
}

/// A peça de 60 mm com `lados_da_peca` células e a grade de 1 m com `lados_da_grade` células, com o teto de
/// `teto` triângulos do objeto. O desvio de cada malha não passa de 2% da própria diagonal. Devolve o desvio medido, em mm.
fn confere_desvio_por_malha(lados_da_peca: usize, lados_da_grade: usize, teto: usize) -> f64 {
    // Uma grade plana grande e uma peça de 60 mm com ondulação de 2 mm. A diagonal da peça é ~85 mm, então o
    // limite dela é 2% disso (~1,7 mm), menor que os 3 mm do objeto. O desvio medido do objeto não passa dele.
    let peca = ondulada(lados_da_peca, 0.06, 0.002, 4.0);
    let cena = cena_de(
        vec![
            MalhaDeTeste {
                triangulos: grade(lados_da_grade, 0.0),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: peca,
                usos: 1,
            },
        ],
        vec![MaterialDeTeste {
            nome: "Madeira",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: teto,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "peca.glb", 0, &[], &opcoes, None));
    let desvio = objeto.laudo.desvio.as_ref().expect("houve redução");
    let diagonal_da_peca = (2.0f64 * 60.0 * 60.0 + 2.0 * 2.0 * 2.0).sqrt();
    assert!(
        desvio.medido_mm <= 0.02 * diagonal_da_peca + 1e-6,
        "desvio {} mm, limite da peça {:.2} mm",
        desvio.medido_mm,
        0.02 * diagonal_da_peca
    );
    desvio.medido_mm
}

#[test]
fn peca_pequena_nao_derruba_o_objeto_acima_do_teto() {
    // Uma grade lisa de 4.050 mais um puxador de 12 triângulos, com teto de 4.000: o puxador não reduz e
    // fica como está; a grade desce e o objeto passa.
    let cena = cena_de(
        vec![
            MalhaDeTeste {
                triangulos: grade(45, 0.0),
                usos: 1,
            },
            MalhaDeTeste {
                triangulos: cubo(0.01),
                usos: 1,
            },
        ],
        vec![MaterialDeTeste {
            nome: "Metal",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: 4_000,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "puxador.glb", 0, &[], &opcoes, None));
    assert!(
        objeto.laudo.triangulos.depois <= 4_000,
        "{:?}",
        objeto.laudo.triangulos
    );
    let relido =
        importador::gltf::ler_glb(&objeto.glb, &importador::Opcoes::default()).expect("GLB relido");
    let pequena = relido
        .malhas
        .iter()
        .find(|m| m.triangulos.len() == 12)
        .expect("o puxador de 12 triângulos sai intacto");
    assert_eq!(pequena.triangulos.len(), 12);
}

#[test]
fn triangulos_contam_por_no_visivel() {
    // Uma malha de 3.200 usada por 10 nós: o programa desenha 32.000. Antes só contava 3.200 e não reduzia.
    let cena = cena_de(
        vec![MalhaDeTeste {
            triangulos: grade(40, 0.002),
            usos: 10,
        }],
        vec![MaterialDeTeste {
            nome: "Cadeira",
            textura: None,
        }],
    );
    let opcoes = Opcoes {
        triangulos_maximos: 4_000,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "cadeiras.glb", 0, &[], &opcoes, None));
    assert_eq!(objeto.laudo.triangulos.antes, 32_000);
    assert!(
        objeto.laudo.triangulos.depois <= 4_000,
        "{:?}",
        objeto.laudo.triangulos
    );
    assert!(
        objeto.laudo.alterado.contains("32.000"),
        "{}",
        objeto.laudo.alterado
    );
}

#[test]
fn no_oculto_nao_conta_no_teto() {
    // Um nó escondido (`skp.visivel` falso) não entra na conta: 50 + nada = 50.
    let cena = cena_de_com_matriz(
        vec![MalhaDeTeste {
            triangulos: grade(5, 0.002),
            usos: 1,
        }],
        vec![MaterialDeTeste {
            nome: "Madeira",
            textura: None,
        }],
        IDENTIDADE,
        false,
    );
    let mut cena = cena;
    cena.nos.push(no(0, IDENTIDADE, true));
    cena.raizes = vec![0, 1];
    let objeto = aprovado(preparar_cena(
        &cena,
        "oculto.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    assert_eq!(objeto.laudo.triangulos.antes, 50);
}

#[test]
fn escala_pequena_no_no_nao_recusa_malha_que_reduz() {
    // A malha de 100 m com o nó em 0,01 é a mesma de 1 m do teste de cima: o desvio tem de ser medido em mm reais.
    // Com o fator de escala 1 (o bug antigo) o desvio sairia 100 vezes maior e a malha seria recusada.
    let grade_grande = escalar(&grade(40, 0.002), 100.0);
    let escala = [
        0.01, 0.0, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let cena = cena_de_com_matriz(
        vec![MalhaDeTeste {
            triangulos: grade_grande,
            usos: 1,
        }],
        vec![MaterialDeTeste {
            nome: "Madeira",
            textura: None,
        }],
        escala,
        true,
    );
    let opcoes = Opcoes {
        triangulos_maximos: 800,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "escala.glb", 0, &[], &opcoes, None));
    assert!(
        objeto.laudo.triangulos.depois <= 800,
        "{:?}",
        objeto.laudo.triangulos
    );
}

#[test]
fn textura_grande_vai_a_1024_em_jpeg_sem_alfa() {
    let bytes = png_rgba(2048, 1024, |x, y| [ruido(x, y), ruido(y, x), 90, 255]);
    let cena = cena_com(grade(2, 0.0), "Parede", Some(bytes));
    let objeto = aprovado(preparar_cena(
        &cena,
        "parede.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    let textura = &objeto.laudo.texturas[0];
    assert_eq!((textura.depois.largura, textura.depois.altura), (1024, 512));
    assert_eq!(textura.formato_antes, "PNG");
    assert_eq!(textura.formato_depois, "JPEG");
    assert!(!textura.alfa_achatado);
    assert!(textura.antes.bytes > 0 && textura.depois.bytes > 0);
}

#[test]
fn png_opaco_dentro_do_limite_vira_jpeg_e_a_frase_diz() {
    // PNG de 1024 px opaco: o briefing pede JPEG quando não há alfa (antes ficava PNG e ia a 512 px no teto).
    let bytes = png_rgba(1024, 1024, |x, y| [ruido(x, y), ruido(y, x), 90, 255]);
    let cena = cena_com(grade(2, 0.0), "Parede", Some(bytes));
    let objeto = aprovado(preparar_cena(
        &cena,
        "parede.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    let textura = &objeto.laudo.texturas[0];
    assert_eq!(
        (textura.depois.largura, textura.depois.altura),
        (1024, 1024)
    );
    assert_eq!(textura.formato_depois, "JPEG");
    assert!(
        objeto.laudo.alterado.contains("recodificado em JPEG"),
        "{}",
        objeto.laudo.alterado
    );
}

#[test]
fn textura_com_alfa_que_recorta_e_recusada() {
    // Folha com pixels de alfa 0 em material MASK: o programa não recorta, então recusa em vez de sair retângulo.
    let recortada = png_rgba(256, 256, |x, y| {
        let alfa = if x < 128 { 255 } else { 0 };
        [40, 160, ruido(x, y), alfa]
    });
    let cena = cena_com(grade(2, 0.0), "Folha da palmeira", Some(recortada));
    let recusa = recusado(preparar_cena(
        &cena,
        "palmeira.glb",
        0,
        &[ModoDeAlfa::Mascara],
        &sem_miniatura(),
        None,
    ));
    assert!(
        recusa.motivo.contains("alfa que recorta"),
        "{}",
        recusa.motivo
    );
    assert!(
        recusa.motivo.contains("Folha da palmeira"),
        "{}",
        recusa.motivo
    );
}

#[test]
fn alfa_quase_total_achata_e_o_desenho_do_programa_le_a_textura() {
    // Um pixel com alfa 254 perdia a textura inteira no desenho (ComTransparencia). Agora achata para JPEG.
    let quase = png_rgba(256, 256, |x, y| {
        let alfa = if x == 0 && y == 0 { 254 } else { 255 };
        [ruido(x, y), 120, 80, alfa]
    });
    let cena = cena_com(grade(2, 0.0), "Parede", Some(quase));
    let objeto = aprovado(preparar_cena(
        &cena,
        "parede.glb",
        0,
        &[ModoDeAlfa::Mistura],
        &sem_miniatura(),
        None,
    ));
    let textura = &objeto.laudo.texturas[0];
    assert!(textura.alfa_achatado);
    assert_eq!(textura.formato_depois, "JPEG");
    assert!(
        objeto.laudo.alterado.contains("alfa removido"),
        "{}",
        objeto.laudo.alterado
    );
    // O que o desenho do programa lê do GLB de saída tem de passar no decodificador dele.
    let lida = textura_do_glb(&objeto.glb);
    texturas::conferir_desenho(&lida).expect("o desenho do programa lê a textura de saída");
}

#[test]
fn alfa_irrelevante_em_material_opaco_e_achatado_e_dito() {
    let com_alfa = png_rgba(256, 256, |x, y| {
        [ruido(x, y), 120, 80, if x < 64 { 30 } else { 255 }]
    });
    let cena = cena_com(grade(2, 0.0), "Vidro falso", Some(com_alfa));
    let objeto = aprovado(preparar_cena(
        &cena,
        "vidro.glb",
        0,
        &[ModoDeAlfa::Opaco],
        &sem_miniatura(),
        None,
    ));
    assert!(objeto.laudo.texturas[0].alfa_achatado);
    texturas::conferir_desenho(&textura_do_glb(&objeto.glb)).expect("desenho lê");
}

#[test]
fn material_mask_com_textura_sem_alfa_e_suspeito_e_so_passa_com_conferido() {
    // Uma folha opaca em material MASK: a folha pode sair como retângulo. Sem `--conferido`, recusa.
    let opaca = jpeg_rgb(256, 256, |x, y| [40, 160, ruido(x, y)]);
    let cena = cena_com(grade(2, 0.0), "fern_02", Some(opaca.clone()));
    let recusa = recusado(preparar_cena(
        &cena,
        "samambaia.glb",
        0,
        &[ModoDeAlfa::Mascara],
        &sem_miniatura(),
        None,
    ));
    assert!(recusa.motivo.contains("suspeito"), "{}", recusa.motivo);
    assert!(recusa.motivo.contains("fern_02"), "{}", recusa.motivo);
    assert_eq!(recusa.laudo.suspeitos.len(), 1);

    // Com o motivo, passa; o motivo fica no laudo.
    let opcoes = Opcoes {
        conferido: Some("olhei a miniatura grande; a folha está correta".to_owned()),
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(
        &cena,
        "samambaia.glb",
        0,
        &[ModoDeAlfa::Mascara],
        &opcoes,
        None,
    ));
    assert_eq!(
        objeto.laudo.conferido.as_deref(),
        Some("olhei a miniatura grande; a folha está correta")
    );
    assert_eq!(objeto.laudo.suspeitos.len(), 1);
}

#[test]
fn material_opaco_com_nome_de_folha_nao_e_suspeito() {
    // A regra é o alphaMode, não o nome: uma folha em material OPAQUE com textura opaca passa sem aviso.
    let opaca = jpeg_rgb(256, 256, |x, y| [40, 160, ruido(x, y)]);
    let cena = cena_com(grade(2, 0.0), "Folha da palmeira", Some(opaca));
    let objeto = aprovado(preparar_cena(
        &cena,
        "palmeira.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    assert!(objeto.laudo.suspeitos.is_empty());
    assert!(objeto.laudo.conferido.is_none());
}

#[test]
fn textura_menor_que_o_limite_jpeg_nao_e_recodificada() {
    let bytes = jpeg_rgb(300, 200, |x, y| [ruido(x, y), 10, 10]);
    let reduzida = texturas::reduzir_imagem(&bytes, 1024, false).expect("imagem");
    assert!(!reduzida.mudou);
    assert_eq!(reduzida.bytes, bytes);
    assert_eq!(reduzida.depois, (300, 200));
}

#[test]
fn glb_acima_do_teto_reduz_a_textura_para_512() {
    let bytes = png_rgba(2048, 2048, |x, y| {
        let alfa = if (x ^ y) & 1 == 0 { 254 } else { 255 };
        [
            ruido(x, y),
            ruido(y, x.wrapping_add(7)),
            ruido(x ^ y, 3),
            alfa,
        ]
    });
    let cena = cena_com(grade(2, 0.0), "Tecido", Some(bytes));
    let sem_teto = Opcoes {
        bytes_glb_maximos: u64::MAX,
        ..sem_miniatura()
    };
    let livre = aprovado(preparar_cena(&cena, "tecido.glb", 0, &[], &sem_teto, None));
    let tamanho_1024 = livre.glb.len() as u64;
    assert_eq!(
        livre.laudo.texturas[0]
            .depois
            .largura
            .max(livre.laudo.texturas[0].depois.altura),
        1024
    );

    let apertado = Opcoes {
        bytes_glb_maximos: tamanho_1024 - 1,
        ..sem_miniatura()
    };
    let reduzido = aprovado(preparar_cena(&cena, "tecido.glb", 0, &[], &apertado, None));
    assert_eq!(
        reduzido.laudo.texturas[0]
            .depois
            .largura
            .max(reduzido.laudo.texturas[0].depois.altura),
        512
    );
    assert!((reduzido.glb.len() as u64) < tamanho_1024);
}

#[test]
fn glb_que_nao_cabe_nem_com_512_recusa() {
    let bytes = png_rgba(600, 600, |x, y| [ruido(x, y), ruido(y, x), 7, 255]);
    let cena = cena_com(grade(2, 0.0), "Tecido", Some(bytes));
    let apertado = Opcoes {
        bytes_glb_maximos: 100,
        ..sem_miniatura()
    };
    let recusa = recusado(preparar_cena(&cena, "tecido.glb", 0, &[], &apertado, None));
    assert!(recusa.motivo.contains("acima do teto"), "{}", recusa.motivo);
}

#[test]
fn origem_e_obrigatoria_e_tem_limite() {
    let cena = cena_com(grade(5, 0.002), "Madeira", None);
    let sem_origem = Opcoes {
        miniatura: false,
        origem: None,
        ..Opcoes::default()
    };
    let recusa = recusado(preparar_cena(&cena, "x.glb", 0, &[], &sem_origem, None));
    assert!(recusa.motivo.contains("origem"), "{}", recusa.motivo);

    let longa = Opcoes {
        origem: Some("x".repeat(130)),
        ..sem_miniatura()
    };
    let recusa = recusado(preparar_cena(&cena, "x.glb", 0, &[], &longa, None));
    assert!(recusa.motivo.contains("limite"), "{}", recusa.motivo);
}

#[test]
fn objeto_com_textura_diz_no_alterado_a_redução_real() {
    let bytes = png_rgba(2048, 1024, |x, y| [ruido(x, y), ruido(y, x), 90, 255]);
    let cena = cena_com(grade(2, 0.0), "Parede", Some(bytes));
    let objeto = aprovado(preparar_cena(
        &cena,
        "parede.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    assert!(
        objeto
            .laudo
            .alterado
            .ends_with("só o mapa de cor, em 1024 px, recodificado em JPEG"),
        "{}",
        objeto.laudo.alterado
    );
}

#[test]
fn mesma_entrada_mesmo_glb_byte_a_byte() {
    let cena = cena_com(grade(40, 0.002), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 800,
        ..sem_miniatura()
    };
    let primeiro = aprovado(preparar_cena(&cena, "grade.glb", 0, &[], &opcoes, None));
    let segundo = aprovado(preparar_cena(&cena, "grade.glb", 0, &[], &opcoes, None));
    assert_eq!(primeiro.glb, segundo.glb);
    assert_eq!(primeiro.laudo, segundo.laudo);
}

#[test]
fn arquivo_glb_e_lido_pelo_importador_e_preparado() {
    let pasta = std::env::temp_dir().join(format!("preparar-objeto-teste-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho: PathBuf = pasta.join("entrada.glb");
    let cena = cena_com(grade(5, 0.002), "Madeira", None);
    let glb = importador::escrita_glb::escrever_glb(&cena).expect("GLB de teste");
    std::fs::write(&caminho, &glb).expect("gravar GLB");

    let objeto = aprovado(preparar_arquivo(&caminho, &sem_miniatura(), None));
    assert_eq!(objeto.laudo.arquivo, "entrada.glb");
    assert_eq!(objeto.laudo.bytes.entrada, glb.len() as u64);

    let ausente = recusado(preparar_arquivo(
        &pasta.join("nao_existe.glb"),
        &sem_miniatura(),
        None,
    ));
    assert!(ausente.motivo.contains("importador"), "{}", ausente.motivo);

    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn miniatura_256_jpeg_com_gpu() {
    let Some((dispositivo, fila)) = gpu() else {
        eprintln!("sem adaptador de GPU: teste da miniatura não rodou");
        return;
    };
    let cena = cena_com(grade(5, 0.002), "Madeira", None);
    let opcoes = Opcoes {
        origem: Some("teste".to_owned()),
        ..Opcoes::default()
    };
    let objeto = aprovado(preparar_cena(
        &cena,
        "pequeno.glb",
        0,
        &[],
        &opcoes,
        Some((dispositivo, fila)),
    ));
    assert_eq!(&objeto.miniatura[..2], &[0xFF, 0xD8], "JPEG");
    let imagem = image::load_from_memory(&objeto.miniatura).expect("miniatura decodifica");
    assert_eq!((imagem.width(), imagem.height()), (256, 256));
}

/// Um cubo de 1 m (12 triângulos) com um material de nome dado e sem textura.
fn cubo_em_cena(nome: &'static str) -> Cena {
    cena_com(cubo(1.0), nome, None)
}

/// Muda o material 0 da cena: o `alphaMode` (pelo modo passado a `preparar_cena`), a opacidade e a marca de vidro.
fn com_vidro(mut cena: Cena, opacidade: f64, vidro: bool) -> Cena {
    cena.materiais[0].opacidade = opacidade;
    cena.materiais[0].vidro = vidro;
    cena
}

#[test]
fn vidro_sem_textura_e_suspeito_e_so_passa_com_conferido() {
    // O vidro de BLEND com opacidade 0,3 e sem textura sairia como painel opaco: é suspeito, como a textura
    // sem alfa. Sem a marca de vidro do programa, recusa até ter `--conferido`.
    let cena = com_vidro(cubo_em_cena("Vidro da porta"), 0.3, false);
    let recusa = recusado(preparar_cena(
        &cena,
        "armario.glb",
        0,
        &[ModoDeAlfa::Mistura],
        &sem_miniatura(),
        None,
    ));
    assert!(recusa.motivo.contains("suspeito"), "{}", recusa.motivo);
    assert!(
        recusa.motivo.contains("Vidro da porta"),
        "{}",
        recusa.motivo
    );
    assert!(recusa.motivo.contains("0,30"), "{}", recusa.motivo);
    // A mensagem ensina a olhar a imagem em 1024 px e diz que placa em volta de folha ou chama é recusa.
    assert!(recusa.motivo.contains("1024 px"), "{}", recusa.motivo);
    assert!(
        recusa.motivo.contains("--so-miniatura"),
        "{}",
        recusa.motivo
    );
    assert!(recusa.motivo.contains("Placa"), "{}", recusa.motivo);
    let opcoes = Opcoes {
        conferido: Some("o vidro está certo na imagem grande".to_owned()),
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(
        &cena,
        "armario.glb",
        0,
        &[ModoDeAlfa::Mistura],
        &opcoes,
        None,
    ));
    assert_eq!(objeto.laudo.suspeitos.len(), 1);
}

#[test]
fn vidro_com_a_marca_do_programa_nao_e_suspeito() {
    let cena = com_vidro(cubo_em_cena("Vidro do Axiordos"), 0.3, true);
    let objeto = aprovado(preparar_cena(
        &cena,
        "vidro.glb",
        0,
        &[ModoDeAlfa::Mistura],
        &sem_miniatura(),
        None,
    ));
    assert!(objeto.laudo.suspeitos.is_empty());
}

#[test]
fn mistura_com_opacidade_cheia_nao_e_suspeita() {
    let cena = com_vidro(cubo_em_cena("Madeira pintada"), 1.0, false);
    let objeto = aprovado(preparar_cena(
        &cena,
        "pintado.glb",
        0,
        &[ModoDeAlfa::Mistura],
        &sem_miniatura(),
        None,
    ));
    assert!(objeto.laudo.suspeitos.is_empty());
}

#[test]
fn material_que_pede_textura_e_ela_nao_veio_recusa() {
    // O material tem textura de cor, mas o arquivo não trouxe a imagem: sem ela o objeto sairia sem o que pede.
    let mut cena = cena_com(
        cubo(0.5),
        "Tecido da poltrona",
        Some(jpeg_rgb(64, 64, |x, y| [ruido(x, y), 9, 9])),
    );
    cena.texturas[0].bytes = None;
    let recusa = recusado(preparar_cena(
        &cena,
        "poltrona.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    assert!(recusa.motivo.contains("não veio"), "{}", recusa.motivo);
    assert!(
        recusa.motivo.contains("Tecido da poltrona"),
        "{}",
        recusa.motivo
    );
}

#[test]
fn teto_trocado_fica_no_laudo() {
    // Um teto diferente do padrão do acervo não passa sem deixar rastro: o laudo diz o teto e o aviso.
    let cena = cena_com(grade(5, 0.002), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 60_000,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "pequeno.glb", 0, &[], &opcoes, None));
    assert_eq!(objeto.laudo.teto_triangulos, 60_000);
    assert!(
        objeto
            .laudo
            .avisos
            .iter()
            .any(|a| a.contains("60.000") && a.contains("40.000")),
        "{:?}",
        objeto.laudo.avisos
    );
    let padrao = aprovado(preparar_cena(
        &cena,
        "pequeno.glb",
        0,
        &[],
        &sem_miniatura(),
        None,
    ));
    assert_eq!(padrao.laudo.teto_triangulos, 40_000);
    assert!(padrao.laudo.avisos.is_empty(), "{:?}", padrao.laudo.avisos);
}

#[test]
fn laudo_de_redução_traz_desvio_medido_e_caixa() {
    // O desvio do laudo é o medido (não zero) e fica dentro do limite; a caixa é a de antes e a de depois.
    let cena = cena_com(grade(40, 0.002), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 800,
        ..sem_miniatura()
    };
    let objeto = aprovado(preparar_cena(&cena, "grade.glb", 0, &[], &opcoes, None));
    let desvio = objeto.laudo.desvio.expect("desvio");
    assert!(
        desvio.medido_mm > 0.0,
        "a redução de uma malha ondulada desvia: {desvio:?}"
    );
    assert!((desvio.limite_mm - 3.0).abs() < 1e-9, "{desvio:?}");
    assert!(objeto.laudo.caixa_mm.is_some());
}

#[test]
fn caixa_que_muda_alem_da_tolerancia_recusa() {
    // Com tolerância de caixa zero, a redução de uma malha ondulada (que tira os picos) muda a caixa e recusa.
    let cena = cena_com(grade(40, 0.002), "Madeira", None);
    let opcoes = Opcoes {
        triangulos_maximos: 800,
        tolerancia_caixa_mm: 0.0,
        ..sem_miniatura()
    };
    let recusa = recusado(preparar_cena(&cena, "grade.glb", 0, &[], &opcoes, None));
    assert!(recusa.motivo.contains("a caixa mudou"), "{}", recusa.motivo);
}

#[test]
fn fundo_da_miniatura_e_o_da_paleta() {
    let Some((dispositivo, fila)) = gpu() else {
        eprintln!("sem adaptador de GPU: teste do fundo não rodou");
        return;
    };
    let cena = cena_com(grade(5, 0.002), "Madeira", None);
    let imagem =
        vista3d::miniatura::desenhar_miniatura_em(dispositivo, fila, &cena, 64).expect("miniatura");
    // O canto de cima à esquerda é fundo (o objeto fica no meio): sai na cor da paleta, com tolerância de 2.
    let cor = [imagem.dados[0], imagem.dados[1], imagem.dados[2]];
    let alvo = [247i32, 242, 233];
    for c in 0..3 {
        assert!(
            (i32::from(cor[c]) - alvo[c]).abs() <= 2,
            "fundo {cor:?} fora da paleta {alvo:?}"
        );
    }
}

#[test]
fn cor_do_objeto_na_miniatura_e_a_do_ceu_padrao() {
    // Antes o céu da miniatura era um céu liso forte (para acertar o fundo) e o objeto saía lavado: a madeira
    // escura virava madeira média. Agora o objeto tem a cor do céu padrão do Realista, e só o fundo é trocado.
    let Some((dispositivo, fila)) = gpu() else {
        eprintln!("sem adaptador de GPU: teste da cor do objeto não rodou");
        return;
    };
    let cena = cena_com(cubo(1.0), "Armário", None);
    let lado = 96;
    let (padrao, objeto) = vista3d::miniatura::desenhar_cru(
        dispositivo,
        fila,
        &cena,
        lado,
        &vista3d::realista::OpcoesRealista::default(),
    )
    .expect("desenho cru com o céu padrão");
    let composta = vista3d::miniatura::desenhar_miniatura_em(dispositivo, fila, &cena, lado)
        .expect("miniatura");
    assert_eq!(objeto.len(), (lado * lado) as usize);
    let do_objeto = objeto.iter().filter(|&&o| o).count();
    assert!(
        do_objeto > (lado * lado / 10) as usize,
        "o cubo cobre parte do quadro"
    );
    for (i, &e_objeto) in objeto.iter().enumerate() {
        let (a, b) = (
            &composta.dados[i * 4..i * 4 + 3],
            &padrao.dados[i * 4..i * 4 + 3],
        );
        if e_objeto {
            for c in 0..3 {
                assert!(
                    (i32::from(a[c]) - i32::from(b[c])).abs() <= 2,
                    "pixel {i} do objeto: miniatura {a:?}, céu padrão {b:?}"
                );
            }
        } else {
            for (c, alvo) in [247i32, 242, 233].into_iter().enumerate() {
                assert!(
                    (i32::from(a[c]) - alvo).abs() <= 2,
                    "pixel {i} do fundo: {a:?} fora da paleta"
                );
            }
        }
    }
}

#[test]
fn erro_de_uso_e_codigo_1_antes_de_qualquer_gravacao() {
    // Origem longa e `--conferido` longo são erro de uso: a ferramenta os recusa antes de preparar (sem laudo).
    let origem_longa = Opcoes {
        origem: Some("x".repeat(130)),
        ..sem_miniatura()
    };
    assert!(preparar_objeto::validar_uso(&origem_longa).is_err());
    let conferido_longo = Opcoes {
        origem: Some("ok".to_owned()),
        conferido: Some("y".repeat(201)),
        ..sem_miniatura()
    };
    let erro = preparar_objeto::validar_uso(&conferido_longo).expect_err("conferido longo");
    assert!(erro.contains("--conferido"), "{erro}");
    let certo = Opcoes {
        origem: Some("ok".to_owned()),
        conferido: Some("z".repeat(200)),
        ..sem_miniatura()
    };
    assert!(preparar_objeto::validar_uso(&certo).is_ok());
}

#[test]
fn a_ferramenta_nao_sobrescreve_saida_existente() {
    // Sem GPU, a checagem de arquivos já existentes (que impede sobrescrever a miniatura) ainda vale.
    let pasta = std::env::temp_dir().join(format!("preparar-existente-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("pasta");
    assert_eq!(
        preparar_objeto::primeiro_existente(&pasta, &["objeto.glb", "miniatura.jpg"]),
        None
    );
    std::fs::write(pasta.join("miniatura.jpg"), b"antiga").expect("gravar");
    assert_eq!(
        preparar_objeto::primeiro_existente(&pasta, &["objeto.glb", "miniatura.jpg"]).as_deref(),
        Some("miniatura.jpg")
    );
    assert_eq!(
        std::fs::read(pasta.join("miniatura.jpg")).expect("ler"),
        b"antiga",
        "o arquivo existente fica como está"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}
