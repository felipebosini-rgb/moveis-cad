//! Amostras da prova de gravação em DWG (`tests/gravacao_janelas.rs`, `tests/gravacao_ponte.rs` e
//! `examples/gerar_prova_dwg.rs`).
//!
//! Tudo aqui é sintético ou vem dos arquivos de teste do próprio `cad2d`. Nenhum arquivo de cliente.
//!
//! As peças do `cad2d` (pranchas e vistas) entram por `#[path]`: o caminho é relativo a esta pasta
//! (`tests/comum/`). Quem usa `comum_prancha` ou `comum_vistas` por `crate::` não precisa declará-los
//! de novo: estes módulos moram dentro de `amostras`.
#![allow(dead_code)]

#[path = "../../../cad2d/tests/comum_prancha/mod.rs"]
mod comum_prancha;
#[path = "../../../cad2d/tests/comum_vistas/mod.rs"]
mod comum_vistas;

use std::path::PathBuf;

use acadrust::types::DxfVersion;
use cad2d::saida::dxf::{OpcoesDoDxf, montar_documento_das_pranchas};
use modelo::{
    Arco, Atributo, Bloco, BordaHachura, Camada, Chamada, Circulo, ContornoHachura, Cota,
    DefinicaoAtributo, Desenho2D, DirecaoCardeal, Documento2D, Entidade2D, EscopoDaVista, Folha,
    Forma2D, FormatoDaPrancha, GrupoDxf, Hachura, Id, Insercao, Janela, LadoReferencia,
    LigacaoCota, Linha, LinhaPadrao, Orientacao, Polilinha, Ponto2D, PontoCad, Prancha, Projeto,
    Propriedades, SerieDePapel, Solido, Texto, TextoMultilinha, TipoCota, TipoDaVista, VerticePoli,
    Vetor3D,
};

use self::comum_prancha::{janela_de_vista, pr_na_folha, vista_nova};
use self::comum_vistas::{ambiente, parede};

/// Todas as amostras, com o nome que vai para o arquivo gerado (`a-z0-9-`).
pub fn todas() -> Vec<(&'static str, Documento2D)> {
    vec![
        ("planta-cotada", planta_cotada()),
        ("rico", rico()),
        ("prancha", prancha()),
        (
            "cotas-ligadas",
            dxf_do_cad2d("autocad-2020-cad22-r2018.dxf"),
        ),
        ("janelas", dxf_do_cad2d("autocad-2020-cad17-r2018.dxf")),
        (
            "todas-as-cotas",
            dxf_do_cad2d("autocad-2020-cad3-r2018.dxf"),
        ),
        ("curvas", dxf_do_cad2d("autocad-2020-cad12-r2018.dxf")),
        ("formas", formas()),
    ]
}

/// O desenho de teste do `acadrust` (`documento_rico`), convertido para o documento 2D. Depois da
/// conversão, o primeiro contorno de bordas da hachura vira um laço fechado conhecido: a prova
/// confere que as bordas se encadeiam (`hachura_de_bordas_fecha_o_laco`) e que o gravador as
/// escreve iguais nas quatro versões.
pub fn rico() -> Documento2D {
    let mut d = leitor_dwg::converter(&super::rico::documento_rico(DxfVersion::AC1032)).documento;
    let contorno = contorno_de_bordas_mut(&mut d).expect("a hachura de bordas do rico");
    // Flag 1: contorno externo. O laço não é polilinha (o bit 2 fica zero).
    *contorno = ContornoHachura {
        flags: 1,
        vertices: Vec::new(),
        fechado: true,
        bordas: laco_de_bordas(),
    };
    d
}

/// O primeiro contorno em bordas (não polilinha) de uma hachura do desenho.
fn contorno_de_bordas_mut(d: &mut Documento2D) -> Option<&mut ContornoHachura> {
    d.modelo.iter_mut().find_map(|e| match &mut e.forma {
        Forma2D::Hachura(h) => h.contornos.iter_mut().find(|c| !c.bordas.is_empty()),
        _ => None,
    })
}

/// Laço fechado de quatro bordas, no sentido do contorno: linha (0,0)→(20,0); arco de centro
/// (20,10), raio 10, de 270 a 90 graus no sentido anti-horário (passa por (30,10)); arco de
/// elipse de centro (10,20), eixo maior (10,0), razão 0,4, de 0 a 180 graus (passa por (10,24));
/// linha (0,20)→(0,0).
fn laco_de_bordas() -> Vec<BordaHachura> {
    vec![
        BordaHachura::Linha {
            inicio: pt(0.0, 0.0),
            fim: pt(20.0, 0.0),
        },
        BordaHachura::Arco {
            centro: pt(20.0, 10.0),
            raio: 10.0,
            angulo_inicio: 270.0,
            angulo_fim: 90.0,
            anti_horario: true,
        },
        BordaHachura::Elipse {
            centro: pt(10.0, 20.0),
            eixo_maior: pt(10.0, 0.0),
            razao: 0.4,
            angulo_inicio: 0.0,
            angulo_fim: 180.0,
            anti_horario: true,
        },
        BordaHachura::Linha {
            inicio: pt(0.0, 20.0),
            fim: pt(0.0, 0.0),
        },
    ]
}

/// Um DXF de teste do `cad2d`, lido pelo leitor do `cad2d`.
pub fn dxf_do_cad2d(nome: &str) -> Documento2D {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../cad2d/tests/dxf")
        .join(nome);
    cad2d::dxf::ler_dxf_de_arquivo(&caminho)
        .expect("ler o DXF de teste do cad2d")
        .documento
}

fn v(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

fn vertices(pontos: &[(f64, f64)]) -> Vec<VerticePoli> {
    pontos
        .iter()
        .map(|&(x, y)| VerticePoli::novo(x, y, 0.0))
        .collect()
}

fn texto(valor: &str, x: f64, y: f64, altura: f64) -> Texto {
    Texto {
        posicao: v(x, y),
        ponto_alinhamento: v(x, y),
        altura,
        valor: valor.into(),
        estilo: "Standard".into(),
        ..Texto::default()
    }
}

fn ent(camada: &str, forma: Forma2D) -> Entidade2D {
    let mut e = Entidade2D::nova(forma);
    e.comuns.camada = camada.into();
    e
}

/// A cota como o programa a grava: ganha o bloco `*Dn` (`cad2d::cotas::gerar_bloco_cota`), que
/// recalcula a medida, o ponto de definição e o do texto.
fn com_bloco(d: &mut Documento2D, mut c: Cota) -> Cota {
    cad2d::cotas::gerar_bloco_cota(d, &mut c).expect("gerar o bloco da cota");
    c
}

fn ligacao(entidade: Id<Entidade2D>, ponto: Vetor3D) -> LigacaoCota {
    LigacaoCota {
        entidade: Some(entidade),
        osnap: 1,
        subentidade: 2,
        ponto,
        ..LigacaoCota::default()
    }
}

fn cota(tipo: TipoCota, medida: f64) -> Cota {
    Cota {
        tipo,
        medida,
        estilo: "Standard".into(),
        ..Cota::default()
    }
}

/// Planta com paredes em polilinha, hachuras, textos com acento e símbolos, MTEXT, cotas lineares
/// e alinhadas, duas cotas ligadas a linhas, bloco com atributo, cor RGB e camadas desligada, congelada,
/// travada e uma camada atual que não é a `0`.
pub fn planta_cotada() -> Documento2D {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("Paredes"));
    d.camadas.push(Camada::nova("Cotas"));
    let mut desligada = Camada::nova("Desligada");
    desligada.ligada = false;
    let mut congelada = Camada::nova("Congelada");
    congelada.congelada = true;
    let mut travada = Camada::nova("Travada");
    travada.travada = true;
    d.camadas.extend([desligada, congelada, travada]);
    d.camada_atual = Some("Paredes".into());

    let mut gaveta = Bloco::novo("Gaveta");
    gaveta.entidades.push(ent(
        "0",
        Forma2D::Circulo(Circulo {
            centro: v(0.0, 0.0),
            raio: 10.0,
        }),
    ));
    gaveta.entidades.push(ent(
        "0",
        Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: texto("COD", 0.0, 0.0, 2.5),
            etiqueta: "COD".into(),
            opcoes: 0,
            pergunta: "Código?".into(),
        }),
    ));
    d.blocos.push(gaveta);

    // Paredes em polilinha fechada.
    d.modelo.push(ent(
        "Paredes",
        Forma2D::Polilinha(Polilinha {
            vertices: vertices(&[(0.0, 0.0), (5000.0, 0.0), (5000.0, 150.0), (0.0, 150.0)]),
            fechada: true,
            largura_constante: 0.0,
            elevacao: 0.0,
        }),
    ));
    d.modelo.push(ent(
        "Paredes",
        Forma2D::Polilinha(Polilinha {
            vertices: vertices(&[(1000.0, 3000.0), (4000.0, 3000.0), (4000.0, 3150.0)]),
            fechada: false,
            largura_constante: 0.0,
            elevacao: 0.0,
        }),
    ));

    // Hachura sólida e hachura de padrão.
    let contorno = vertices(&[
        (0.0, -2000.0),
        (800.0, -2000.0),
        (800.0, -1500.0),
        (0.0, -1500.0),
    ]);
    d.modelo.push(ent(
        "Paredes",
        Forma2D::Hachura(Hachura {
            nome_padrao: "SOLID".into(),
            solida: true,
            contornos: vec![ContornoHachura {
                flags: 2,
                vertices: contorno,
                fechado: true,
                bordas: Vec::new(),
            }],
            ..Hachura::default()
        }),
    ));
    d.modelo.push(ent(
        "Paredes",
        Forma2D::Hachura(Hachura {
            nome_padrao: "ANSI31".into(),
            solida: false,
            tipo_padrao: 1,
            linhas: vec![LinhaPadrao {
                angulo: 45.0,
                base: pt(0.0, 0.0),
                deslocamento: pt(0.0, 3.0),
                tracos: Vec::new(),
            }],
            contornos: vec![ContornoHachura {
                flags: 2,
                vertices: vertices(&[(1000.0, -2000.0), (1800.0, -2000.0), (1800.0, -1500.0)]),
                fechado: true,
                bordas: Vec::new(),
            }],
            ..Hachura::default()
        }),
    ));

    // Textos com acento e símbolos, e um MTEXT com acento.
    d.modelo.push(ent(
        "Cotas",
        Forma2D::Texto(texto("Ação ° Ø ± ² \\U+2220", 0.0, -3000.0, 3.5)),
    ));
    d.modelo.push(ent(
        "Cotas",
        Forma2D::TextoMultilinha(TextoMultilinha {
            posicao: v(0.0, -3500.0),
            altura: 2.5,
            largura_caixa: 400.0,
            valor: "Área útil de 2,5 m²\\PPrateleiras".into(),
            estilo: "Standard".into(),
            ..TextoMultilinha::default()
        }),
    ));

    // Linhas de referência para as cotas ligadas.
    let linha_a = ent(
        "Paredes",
        Forma2D::Linha(Linha {
            inicio: v(0.0, 1000.0),
            fim: v(5000.0, 1000.0),
        }),
    );
    let linha_b = ent(
        "Paredes",
        Forma2D::Linha(Linha {
            inicio: v(7000.0, 2000.0),
            fim: v(7000.0, 4000.0),
        }),
    );
    let (id_a, id_b) = (linha_a.id, linha_b.id);
    d.modelo.push(linha_a);
    d.modelo.push(linha_b);

    // Cotas que o gravador desenha: linear e alinhada. As duas primeiras estão ligadas às linhas de referência.
    let mut linear = cota(TipoCota::Linear, 5000.0);
    linear.ponto13 = v(0.0, 1000.0);
    linear.ponto14 = v(5000.0, 1000.0);
    linear.ponto_definicao = v(2500.0, 1300.0);
    linear.ponto_texto = v(2500.0, 1350.0);
    linear.ligacoes[0] = ligacao(id_a, v(0.0, 1000.0));
    linear.ligacoes[1] = ligacao(id_a, v(5000.0, 1000.0));
    let linear = com_bloco(&mut d, linear);
    d.modelo.push(ent("Cotas", Forma2D::Cota(linear)));

    let mut linear_vertical = cota(TipoCota::Linear, 2000.0);
    linear_vertical.ponto13 = v(7000.0, 2000.0);
    linear_vertical.ponto14 = v(7000.0, 4000.0);
    linear_vertical.ponto_definicao = v(7300.0, 3000.0);
    linear_vertical.ponto_texto = v(7350.0, 3000.0);
    linear_vertical.rotacao = 90.0; // graus (grupo 50)
    linear_vertical.ligacoes[0] = ligacao(id_b, v(7000.0, 2000.0));
    linear_vertical.ligacoes[1] = ligacao(id_b, v(7000.0, 4000.0));
    let linear_vertical = com_bloco(&mut d, linear_vertical);
    d.modelo.push(ent("Cotas", Forma2D::Cota(linear_vertical)));

    let mut alinhada = cota(TipoCota::Alinhada, 5000.0);
    alinhada.ponto13 = v(0.0, 0.0);
    alinhada.ponto14 = v(3000.0, 4000.0);
    alinhada.ponto_definicao = v(1500.0, 2500.0);
    alinhada.ponto_texto = v(1500.0, 2600.0);
    let alinhada = com_bloco(&mut d, alinhada);
    d.modelo.push(ent("Cotas", Forma2D::Cota(alinhada)));

    // Bloco com atributo: a inserção leva o valor do atributo.
    let mut insercao = Insercao {
        nome_bloco: "Gaveta".into(),
        posicao: v(500.0, 500.0),
        escala: Vetor3D::novo(2.0, 2.0, 1.0),
        rotacao: 0.5,
        ..Insercao::default()
    };
    insercao.atributos.push(Atributo {
        comuns: Propriedades::default(),
        texto: texto("G-01", 500.0, 500.0, 2.5),
        etiqueta: "COD".into(),
        opcoes: 0,
    });
    d.modelo.push(ent("Paredes", Forma2D::Insercao(insercao)));

    // Cor RGB numa entidade.
    let mut colorida = ent(
        "Paredes",
        Forma2D::Linha(Linha {
            inicio: v(0.0, 6000.0),
            fim: v(1000.0, 6000.0),
        }),
    );
    colorida.comuns.cor_rgb = Some(0x00FF_8000);
    d.modelo.push(colorida);

    // Uma entidade em cada camada especial.
    for camada in ["Desligada", "Congelada", "Travada"] {
        d.modelo.push(ent(
            camada,
            Forma2D::Linha(Linha {
                inicio: v(0.0, 7000.0),
                fim: v(1000.0, 7000.0),
            }),
        ));
    }
    // As cotas ligadas às linhas de referência: o documento tem associação (o programa liga pela ligação).
    d.tem_associacao = true;
    d
}

/// Duas pranchas (A3 e A4), cada uma com planta 1:50 e elevação 1:25, carimbo padrão e janelas:
/// uma travada, uma com camada congelada só nela, uma com giro de 30 graus e contorno circular
/// (na A4), e uma desligada (estado 0, na A4).
pub fn prancha() -> Documento2D {
    let (p, pranchas) = projeto_duas_pranchas();
    montar_documento_das_pranchas(
        &p,
        &pranchas,
        &OpcoesDoDxf {
            hoje: "2026-12-22".into(),
            ..OpcoesDoDxf::default()
        },
    )
    .expect("montar as pranchas")
    .documento
}

/// Um desenho com uma forma de cada tipo que a ponte grava: duas chamadas com anotação (MTEXT),
/// círculo, arco, ponto, sólido, entidades guardadas (RAY, XLINE, TRACE e 3DFACE), a camada
/// "Móveis" e um atributo com cor RGB, e uma folha com duas janelas recortadas por polilinhas.
pub fn formas() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut moveis = Camada::nova("Móveis");
    moveis.cor_rgb = Some(0x0030_A050);
    d.camadas.push(moveis);

    let mut balcao = Bloco::novo("Balcão");
    balcao.entidades.push(ent(
        "0",
        Forma2D::Linha(Linha {
            inicio: v(0.0, 0.0),
            fim: v(600.0, 0.0),
        }),
    ));
    balcao.entidades.push(ent(
        "0",
        Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: texto("COD", 0.0, 0.0, 2.5),
            etiqueta: "COD".into(),
            opcoes: 0,
            pergunta: "Código?".into(),
        }),
    ));
    d.blocos.push(balcao);

    // Duas chamadas, cada uma com a anotação (MTEXT) ligada por id. O último vértice da chamada
    // fica a 20 mm (ou 28 mm) do ponto de inserção do MTEXT dela.
    let anotacao1 = ent(
        "0",
        Forma2D::TextoMultilinha(TextoMultilinha {
            posicao: v(10020.0, 8500.0),
            altura: 2.5,
            largura_caixa: 300.0,
            valor: "Gaveta 1".into(),
            estilo: "Standard".into(),
            ..TextoMultilinha::default()
        }),
    );
    let anotacao2 = ent(
        "0",
        Forma2D::TextoMultilinha(TextoMultilinha {
            posicao: v(13020.0, -520.0),
            altura: 2.5,
            largura_caixa: 300.0,
            valor: "Puxador".into(),
            estilo: "Standard".into(),
            ..TextoMultilinha::default()
        }),
    );
    let (id_anotacao1, id_anotacao2) = (anotacao1.id, anotacao2.id);
    d.modelo.push(anotacao1);
    d.modelo.push(anotacao2);
    d.modelo.push(ent(
        "Móveis",
        chamada(
            // O último trecho vai a 45 graus (dy = dx), perto do MTEXT da anotação.
            &[(9000.0, 8000.0), (9500.0, 8000.0), (10000.0, 8500.0)],
            id_anotacao1,
            true,
        ),
    ));
    d.modelo.push(ent(
        "Móveis",
        chamada(
            &[(12000.0, -1000.0), (12500.0, -500.0), (13000.0, -500.0)],
            id_anotacao2,
            false,
        ),
    ));

    d.modelo.push(ent(
        "0",
        Forma2D::Circulo(Circulo {
            centro: v(15000.0, 0.0),
            raio: 500.0,
        }),
    ));
    d.modelo.push(ent(
        "0",
        Forma2D::Arco(Arco {
            centro: v(15000.0, 3000.0),
            raio: 800.0,
            angulo_inicio: 0.0,
            angulo_fim: 90.0,
        }),
    ));
    d.modelo.push(ent(
        "0",
        Forma2D::Ponto(PontoCad {
            posicao: v(16000.0, 0.0),
        }),
    ));
    d.modelo.push(ent(
        "0",
        Forma2D::Solido(Solido {
            cantos: [
                v(16500.0, 0.0),
                v(17000.0, 0.0),
                v(16500.0, 500.0),
                v(17000.0, 500.0),
            ],
        }),
    ));

    // Guardadas como o `cad2d` as lê do DXF (`casos/a10-entidades.dxf`): sem handles, sem dono e
    // sem grupo 70. RAY e XLINE com direção unitária (0.6, 0.8, 0).
    d.modelo.push(ent(
        "0",
        guardada(
            "RAY",
            &[
                (100, "AcDbRay"),
                (10, "18000"),
                (20, "0"),
                (30, "0"),
                (11, "0.6"),
                (21, "0.8"),
                (31, "0"),
            ],
        ),
    ));
    d.modelo.push(ent(
        "0",
        guardada(
            "XLINE",
            &[
                (100, "AcDbXline"),
                (10, "18000"),
                (20, "2000"),
                (30, "0"),
                (11, "0.6"),
                (21, "0.8"),
                (31, "0"),
            ],
        ),
    ));
    d.modelo.push(ent(
        "0",
        guardada(
            "TRACE",
            &[
                (100, "AcDbTrace"),
                (10, "19000"),
                (20, "0"),
                (30, "0"),
                (11, "19500"),
                (21, "0"),
                (31, "0"),
                (12, "19000"),
                (22, "500"),
                (32, "0"),
                (13, "19500"),
                (23, "500"),
                (33, "0"),
            ],
        ),
    ));
    d.modelo.push(ent(
        "0",
        guardada(
            "3DFACE",
            &[
                (100, "AcDbFace"),
                (10, "20000"),
                (20, "0"),
                (30, "0"),
                (11, "20500"),
                (21, "0"),
                (31, "0"),
                (12, "20500"),
                (22, "500"),
                (32, "0"),
                (13, "20000"),
                (23, "500"),
                (33, "0"),
            ],
        ),
    ));

    // Bloco com atributo de cor RGB: a inserção leva o valor do atributo.
    let mut insercao = Insercao {
        nome_bloco: "Balcão".into(),
        posicao: v(20000.0, 0.0),
        ..Insercao::default()
    };
    insercao.atributos.push(Atributo {
        comuns: Propriedades {
            cor_rgb: Some(0x00C0_3000),
            ..Propriedades::default()
        },
        texto: texto("B-01", 20000.0, 0.0, 2.5),
        etiqueta: "COD".into(),
        opcoes: 0,
    });
    d.modelo.push(ent("Móveis", Forma2D::Insercao(insercao)));

    // Folha A3 paisagem (420 x 297 mm), com duas janelas. Cada janela é recortada pela polilinha
    // fechada que coincide com a caixa dela: os quatro cantos saem do centro e do tamanho.
    let mut folha = Folha::nova("Folha 1");
    folha.ordem = 1;
    // A janela 1 é a da própria folha: 420 x 297 em escala 1:1, primeira entidade, como no AutoCAD.
    folha.entidades.push(com_janela(
        janela_de_vista(1, None, (210.0, 148.5), (420.0, 297.0), (210.0, 148.5)),
        |j| {
            j.altura_vista = 297.0;
            j.estado = 1;
        },
    ));
    // Número, centro e tamanho de cada janela (o número 1 é o da própria folha).
    let janelas = [
        (2, (95.0, 160.0), (130.0, 120.0)),
        (3, (290.0, 175.0), (240.0, 130.0)),
    ];
    for (numero, centro, tamanho) in janelas {
        let recorte = Entidade2D::nova(Forma2D::Polilinha(retangulo(centro, tamanho)));
        let id_recorte = recorte.id;
        folha.entidades.push(recorte);
        folha.entidades.push(com_janela(
            janela_de_vista(numero, None, centro, tamanho, (15000.0, 1500.0)),
            |j| {
                j.contorno = Some(id_recorte);
                j.altura_vista = tamanho.1 * 50.0;
            },
        ));
    }
    d.folhas.push(folha);
    d.folha_ativa = Some(0);
    d
}

/// Polilinha fechada com os quatro cantos da caixa de centro e tamanho dados.
fn retangulo(centro: (f64, f64), tamanho: (f64, f64)) -> Polilinha {
    let (x, y) = centro;
    let (meia_largura, meia_altura) = (tamanho.0 / 2.0, tamanho.1 / 2.0);
    Polilinha {
        vertices: vertices(&[
            (x - meia_largura, y - meia_altura),
            (x + meia_largura, y - meia_altura),
            (x + meia_largura, y + meia_altura),
            (x - meia_largura, y + meia_altura),
        ]),
        fechada: true,
        largura_constante: 0.0,
        elevacao: 0.0,
    }
}

/// Chamada (LEADER) com os vértices dados (da seta para a anotação) ligada à anotação `anotacao`.
fn chamada(vertices: &[(f64, f64)], anotacao: Id<Entidade2D>, com_gancho: bool) -> Forma2D {
    Forma2D::Chamada(Chamada {
        seta: true,
        com_gancho,
        direcao_gancho: 1,
        // Grupo 73: 0 texto (a anotação é um MTEXT).
        tipo_anotacao: 0,
        altura_anotacao: 3.5,
        largura_anotacao: 300.0,
        vertices: vertices.iter().map(|&(x, y)| v(x, y)).collect(),
        anotacao: Some(anotacao),
        direcao_horizontal: v(1.0, 0.0),
        ..Chamada::default()
    })
}

/// Entidade guardada (tipo e grupos do DXF, sem handles), com os pares código e valor dados.
fn guardada(tipo: &str, pares: &[(i32, &str)]) -> Forma2D {
    Forma2D::Guardada {
        tipo: tipo.into(),
        grupos: pares
            .iter()
            .map(|&(codigo, valor)| GrupoDxf::novo(codigo, valor))
            .collect(),
    }
}

fn criar_prancha_no_formato(
    p: &mut Projeto,
    nome: &str,
    numero: u32,
    formato: FormatoDaPrancha,
) -> (Id<Prancha>, Id<Desenho2D>) {
    p.transacao("prancha", |tx| {
        let id = tx.criar_prancha(Prancha::nova(nome, numero, formato))?;
        let d = tx.garantir_desenho_da_prancha(id)?;
        Ok((id, d))
    })
    .expect("criar prancha")
    .0
}

fn com_janela(mut e: Entidade2D, ajustar: impl FnOnce(&mut Janela)) -> Entidade2D {
    if let Forma2D::Janela(j) = &mut e.forma {
        ajustar(j);
    }
    e
}

fn projeto_duas_pranchas() -> (Projeto, Vec<Id<Prancha>>) {
    let mut p = Projeto::novo("Casa dos testes");
    let amb = ambiente(&mut p, "Sala", None);
    let a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    parede(
        &mut p,
        amb,
        (1000.0, 3000.0),
        (4000.0, 3000.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elevacao = vista_nova(
        &mut p,
        "Elevação parede sul",
        25,
        TipoDaVista::Elevacao {
            parede: a,
            olhando_para: DirecaoCardeal::Norte,
        },
    );

    // A3 paisagem: a planta travada e a elevação com a camada das paredes (`AX-PAREDE`) congelada
    // só nesta janela.
    let (prancha_a3, desenho_a3) = criar_prancha_no_formato(
        &mut p,
        "Planta e elevação",
        1,
        FormatoDaPrancha::A3_PAISAGEM,
    );
    pr_na_folha(
        &mut p,
        desenho_a3,
        com_janela(
            janela_de_vista(
                2,
                Some(planta),
                (95.0, 160.0),
                (130.0, 120.0),
                (2500.0, 1500.0),
            ),
            |j| j.travada = true,
        ),
    );
    pr_na_folha(
        &mut p,
        desenho_a3,
        com_janela(
            janela_de_vista(
                3,
                Some(elevacao),
                (290.0, 175.0),
                (240.0, 130.0),
                (2500.0, 1350.0),
            ),
            |j| j.camadas_congeladas = vec!["AX-PAREDE".into()],
        ),
    );

    // A4 paisagem: a planta girada em 30 graus, recortada por um círculo (contorno da janela).
    let a4 = FormatoDaPrancha::Normalizado {
        serie: SerieDePapel::A4,
        orientacao: Orientacao::Paisagem,
    };
    let (prancha_a4, desenho_a4) = criar_prancha_no_formato(&mut p, "Detalhe", 2, a4);
    let recorte = Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: v(80.0, 110.0),
        raio: 40.0,
    }));
    let id_recorte = recorte.id;
    pr_na_folha(&mut p, desenho_a4, recorte);
    pr_na_folha(
        &mut p,
        desenho_a4,
        com_janela(
            janela_de_vista(
                2,
                Some(planta),
                (80.0, 110.0),
                (120.0, 100.0),
                (2500.0, 1500.0),
            ),
            |j| {
                j.giro = 30.0;
                j.contorno = Some(id_recorte);
            },
        ),
    );
    pr_na_folha(
        &mut p,
        desenho_a4,
        janela_de_vista(
            3,
            Some(elevacao),
            (200.0, 110.0),
            (150.0, 80.0),
            (2500.0, 1350.0),
        ),
    );
    // Janela desligada (estado 0): fica na folha, mas o programa não a mostra.
    pr_na_folha(
        &mut p,
        desenho_a4,
        com_janela(
            janela_de_vista(
                4,
                Some(planta),
                (60.0, 190.0),
                (60.0, 30.0),
                (2500.0, 1500.0),
            ),
            |j| j.estado = 0,
        ),
    );
    (p, vec![prancha_a3, prancha_a4])
}

#[cfg(test)]
mod testes {
    use super::*;
    use leitor_dwg::gravacao::{VersaoDwg, montar_ponte};

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn perto_ponto(a: Ponto2D, b: Ponto2D) -> bool {
        perto(a.x, b.x) && perto(a.y, b.y)
    }

    fn distancia(a: &Vetor3D, b: &Vetor3D) -> f64 {
        (b.x - a.x).hypot(b.y - a.y)
    }

    /// Cada cota da `planta_cotada` traz em `medida` o valor que a geometria dela dá. O valor
    /// esperado está escrito literal; a geometria sai dos pontos da própria cota.
    #[test]
    fn medidas_das_cotas_batem_com_a_geometria() {
        let doc = planta_cotada();
        let cotas: Vec<&Cota> = doc
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Cota(c) => Some(c),
                _ => None,
            })
            .collect();
        assert_eq!(
            cotas.len(),
            3,
            "as três cotas da planta (linear, linear vertical e alinhada)"
        );

        // Linear horizontal: de (0, 1000) a (5000, 1000).
        let linear = cotas[0];
        assert!(
            perto(linear.medida, 5000.0),
            "linear: medida {}",
            linear.medida
        );
        assert!(perto(distancia(&linear.ponto13, &linear.ponto14), 5000.0));

        // Linear vertical: de (7000, 2000) a (7000, 4000), giro de 90 graus.
        let vertical = cotas[1];
        assert!(
            perto(vertical.rotacao, 90.0),
            "linear vertical: giro em graus"
        );
        assert!(
            perto(vertical.medida, 2000.0),
            "linear vertical: medida {}",
            vertical.medida
        );
        assert!(perto(
            distancia(&vertical.ponto13, &vertical.ponto14),
            2000.0
        ));

        // Alinhada: de (0, 0) a (3000, 4000), comprimento 5000.
        let alinhada = cotas[2];
        assert!(
            perto(alinhada.medida, 5000.0),
            "alinhada: medida {}",
            alinhada.medida
        );
        assert!(perto(
            distancia(&alinhada.ponto13, &alinhada.ponto14),
            5000.0
        ));
    }

    /// Ponto do arco no ângulo dado (graus, no sentido anti-horário).
    fn ponto_no_arco(centro: Ponto2D, raio: f64, graus: f64) -> Ponto2D {
        let a = graus.to_radians();
        Ponto2D::novo(centro.x + raio * a.cos(), centro.y + raio * a.sin())
    }

    /// Ponto da elipse no parâmetro dado (graus): centro + eixo_maior·cos + v·sin, com v o eixo
    /// menor (eixo maior girado 90 graus e vezes a razão). Os ângulos das bordas usados na prova
    /// são 0 e 180 graus, onde o parâmetro e o ângulo polar coincidem.
    fn ponto_na_elipse(centro: Ponto2D, eixo_maior: Ponto2D, razao: f64, graus: f64) -> Ponto2D {
        let a = graus.to_radians();
        let v = Ponto2D::novo(-eixo_maior.y * razao, eixo_maior.x * razao);
        Ponto2D::novo(
            centro.x + eixo_maior.x * a.cos() + v.x * a.sin(),
            centro.y + eixo_maior.y * a.cos() + v.y * a.sin(),
        )
    }

    /// Início e fim de uma borda, no sentido em que o contorno a percorre.
    fn extremos(borda: &BordaHachura) -> (Ponto2D, Ponto2D) {
        match borda {
            BordaHachura::Linha { inicio, fim } => (*inicio, *fim),
            BordaHachura::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                ..
            } => (
                ponto_no_arco(*centro, *raio, *angulo_inicio),
                ponto_no_arco(*centro, *raio, *angulo_fim),
            ),
            BordaHachura::Elipse {
                centro,
                eixo_maior,
                razao,
                angulo_inicio,
                angulo_fim,
                ..
            } => (
                ponto_na_elipse(*centro, *eixo_maior, *razao, *angulo_inicio),
                ponto_na_elipse(*centro, *eixo_maior, *razao, *angulo_fim),
            ),
            BordaHachura::Spline { .. } => panic!("o laço do rico não tem spline"),
        }
    }

    /// As bordas do laço da hachura do `rico` se encadeiam: o fim de cada uma é o início da
    /// seguinte e a última fecha na primeira (1e-9).
    #[test]
    fn hachura_de_bordas_fecha_o_laco() {
        let mut doc = rico();
        let bordas = contorno_de_bordas_mut(&mut doc)
            .expect("a hachura de bordas do rico")
            .bordas
            .clone();
        assert_eq!(bordas.len(), 4, "linha, arco, arco de elipse e linha");
        for i in 0..bordas.len() {
            let (_, fim) = extremos(&bordas[i]);
            let (inicio, _) = extremos(&bordas[(i + 1) % bordas.len()]);
            assert!(
                perto_ponto(fim, inicio),
                "borda {i} termina em ({}, {}) e a seguinte começa em ({}, {})",
                fim.x,
                fim.y,
                inicio.x,
                inicio.y
            );
        }
    }

    /// A amostra `formas` tem duas chamadas (cada uma com a anotação ligada), quatro entidades
    /// guardadas e duas janelas com contorno. O contorno de cada janela é uma polilinha fechada
    /// com os quatro cantos da caixa da janela (1e-9).
    #[test]
    fn formas_tem_chamadas_contornos_e_guardadas() {
        let d = formas();
        let chamadas = d
            .modelo
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Chamada(_)))
            .count();
        assert_eq!(chamadas, 2, "duas chamadas com anotação");
        let guardadas = d
            .modelo
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Guardada { .. }))
            .count();
        assert_eq!(guardadas, 4, "RAY, XLINE, TRACE e 3DFACE");

        let mut alvos = 0;
        for folha in &d.folhas {
            for e in &folha.entidades {
                let Forma2D::Janela(j) = &e.forma else {
                    continue;
                };
                let Some(alvo) = j.contorno else {
                    continue;
                };
                alvos += 1;
                let recorte = folha
                    .entidades
                    .iter()
                    .find(|r| r.id == alvo)
                    .expect("o contorno da janela está na folha");
                let Forma2D::Polilinha(p) = &recorte.forma else {
                    panic!("o contorno da janela é uma polilinha");
                };
                assert!(p.fechada, "o recorte é fechado");
                let (x0, x1) = (j.centro.x - j.largura / 2.0, j.centro.x + j.largura / 2.0);
                let (y0, y1) = (j.centro.y - j.altura / 2.0, j.centro.y + j.altura / 2.0);
                let cantos = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
                assert_eq!(p.vertices.len(), 4, "quatro cantos");
                for (x, y) in cantos {
                    assert!(
                        p.vertices.iter().any(|q| perto(q.x, x) && perto(q.y, y)),
                        "canto ({x}, {y}) da caixa da janela no recorte"
                    );
                }
                // O círculo (15000, 0) da amostra cai dentro da vista de cada janela: a vista tem a
                // altura `altura_vista` e a largura pela proporção da janela no papel.
                let largura_vista = j.altura_vista * j.largura / j.altura;
                let (cx, cy) = (j.centro_vista.x, j.centro_vista.y);
                assert!(
                    (15000.0 - cx).abs() <= largura_vista / 2.0
                        && (0.0 - cy).abs() <= j.altura_vista / 2.0,
                    "o círculo (15000, 0) cai dentro da vista da janela {}",
                    j.numero
                );
            }
        }
        assert_eq!(alvos, 2, "duas janelas com contorno");
    }

    /// A ponte da amostra `formas` monta nas quatro versões sem erro.
    #[test]
    fn formas_montar_ponte_nas_quatro_versoes() {
        let d = formas();
        for versao in VersaoDwg::TODAS {
            montar_ponte(&d, versao)
                .unwrap_or_else(|e| panic!("montar a ponte {}: {e:?}", versao.nome()));
        }
    }
}
