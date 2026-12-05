//! Ajudantes dos testes do cad2d: arquivos de referência, contagem e busca de entidades e
//! construtores dos documentos de exemplo.
#![allow(dead_code)]

pub mod comandos;
pub mod cotas;
pub mod edicao;
pub mod vista;

use std::path::PathBuf;

use cad2d::documento::{
    Arco, Atributo, Bloco, Circulo, Cota, DefinicaoAtributo, Documento2D, Entidade2D, Forma2D,
    Hachura, Insercao, Janela, Linha, Polilinha, PontoCad, Solido, Texto, TextoMultilinha,
    TipoLinha, Vetor3D,
};
use cad2d::{Leitura, gravar_dxf, ler_dxf};

pub const TOL: f64 = 1e-9;

/// Pasta com os DXF gravados pelo AutoCAD 2020.
pub fn pasta() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("dxf")
}

pub fn bytes_de(nome: &str) -> Vec<u8> {
    let caminho = pasta().join(nome);
    std::fs::read(&caminho).unwrap_or_else(|e| panic!("{}: {e}", caminho.display()))
}

/// Lê um arquivo de referência.
pub fn ler(nome: &str) -> Leitura {
    ler_dxf(&bytes_de(nome)).unwrap_or_else(|e| panic!("{nome}: {e}"))
}

/// Lê um arquivo de referência e devolve só o documento.
pub fn doc(nome: &str) -> Documento2D {
    ler(nome).documento
}

/// Os bytes do DXF R2000 do documento.
pub fn gravar(d: &Documento2D) -> Vec<u8> {
    gravar_dxf(d).expect("gravar").bytes
}

/// Grava e lê de novo.
pub fn volta(d: &Documento2D) -> Leitura {
    ler_dxf(&gravar(d)).expect("ler o que foi gravado")
}

pub fn perto(esperado: f64, atual: f64, tol: f64) {
    assert!(
        (esperado - atual).abs() <= tol,
        "esperado {esperado}, veio {atual} (tolerância {tol})"
    );
}

pub fn contar(lista: &[Entidade2D], tipo: &str) -> usize {
    lista.iter().filter(|e| e.nome_dxf() == tipo).count()
}

/// A `ordem`-ésima entidade do tipo (nome do DXF: `LINE`, `LWPOLYLINE`, `ATTDEF`...).
pub fn achar<'a>(lista: &'a [Entidade2D], tipo: &str, ordem: usize) -> &'a Entidade2D {
    lista
        .iter()
        .filter(|e| e.nome_dxf() == tipo)
        .nth(ordem)
        .unwrap_or_else(|| panic!("sem {tipo} de ordem {ordem}"))
}

pub fn linha(e: &Entidade2D) -> &Linha {
    match &e.forma {
        Forma2D::Linha(x) => x,
        o => panic!("não é linha: {o:?}"),
    }
}
pub fn polilinha(e: &Entidade2D) -> &Polilinha {
    match &e.forma {
        Forma2D::Polilinha(x) => x,
        o => panic!("não é polilinha: {o:?}"),
    }
}
pub fn circulo(e: &Entidade2D) -> &Circulo {
    match &e.forma {
        Forma2D::Circulo(x) => x,
        o => panic!("não é círculo: {o:?}"),
    }
}
pub fn arco(e: &Entidade2D) -> &Arco {
    match &e.forma {
        Forma2D::Arco(x) => x,
        o => panic!("não é arco: {o:?}"),
    }
}
pub fn texto(e: &Entidade2D) -> &Texto {
    match &e.forma {
        Forma2D::Texto(x) => x,
        o => panic!("não é texto: {o:?}"),
    }
}
pub fn definicao(e: &Entidade2D) -> &DefinicaoAtributo {
    match &e.forma {
        Forma2D::DefinicaoAtributo(x) => x,
        o => panic!("não é definição de atributo: {o:?}"),
    }
}
pub fn insercao(e: &Entidade2D) -> &Insercao {
    match &e.forma {
        Forma2D::Insercao(x) => x,
        o => panic!("não é inserção: {o:?}"),
    }
}
pub fn mtexto(e: &Entidade2D) -> &TextoMultilinha {
    match &e.forma {
        Forma2D::TextoMultilinha(x) => x,
        o => panic!("não é MTEXT: {o:?}"),
    }
}
pub fn hachura(e: &Entidade2D) -> &Hachura {
    match &e.forma {
        Forma2D::Hachura(x) => x,
        o => panic!("não é hachura: {o:?}"),
    }
}
pub fn cota(e: &Entidade2D) -> &Cota {
    match &e.forma {
        Forma2D::Cota(x) => x,
        o => panic!("não é cota: {o:?}"),
    }
}
pub fn janela(e: &Entidade2D) -> &Janela {
    match &e.forma {
        Forma2D::Janela(x) => x,
        o => panic!("não é janela: {o:?}"),
    }
}
pub fn solido(e: &Entidade2D) -> &Solido {
    match &e.forma {
        Forma2D::Solido(x) => x,
        o => panic!("não é sólido: {o:?}"),
    }
}
pub fn ponto(e: &Entidade2D) -> &PontoCad {
    match &e.forma {
        Forma2D::Ponto(x) => x,
        o => panic!("não é ponto: {o:?}"),
    }
}

pub fn v3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

/// Os avisos juntos num texto, como o `Avisos.Text` do original.
pub fn texto_dos_avisos(avisos: &[String]) -> String {
    avisos.join("\n")
}

/// Entidade com a forma dada, na camada dada.
pub fn em_camada(forma: Forma2D, camada: &str) -> Entidade2D {
    let mut e = Entidade2D::nova(forma);
    e.comuns.camada = camada.to_owned();
    e
}

/// Documento pequeno com todas as entidades da fase 1.
pub fn documento_exemplo() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut tl = TipoLinha::novo("TRACO");
    tl.descricao = "Traço __ __".into();
    tl.elementos = vec![12.7, -6.35];
    d.tipos_linha.push(tl);
    let c = d.garantir_camada("TUBULAÇÃO");
    c.cor = 5;
    c.tipo_linha = "TRACO".into();
    c.espessura = 50;
    let c = d.garantir_camada("OCULTA");
    c.ligada = false;
    c.travada = true;
    c.imprime = false;

    let mut l = em_camada(
        Forma2D::Linha(Linha {
            inicio: v3(0.0, 0.0),
            fim: v3(1000.5, 250.25),
        }),
        "TUBULAÇÃO",
    );
    l.comuns.cor = 1;
    d.modelo.push(l);

    let mut p = Polilinha::default();
    p.acrescentar(0.0, 0.0, 0.0);
    p.acrescentar(100.0, 0.0, 1.0);
    p.acrescentar(100.0, 100.0, 0.0);
    p.fechada = true;
    p.largura_constante = 2.0;
    d.modelo.push(Entidade2D::nova(Forma2D::Polilinha(p)));

    d.modelo.push(Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: v3(50.0, 50.0),
        raio: 25.0,
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Arco(Arco {
        centro: v3(-100.0, 0.0),
        raio: 10.0,
        angulo_inicio: 45.0,
        angulo_fim: 270.0,
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Texto(Texto {
        posicao: v3(0.0, -50.0),
        altura: 5.0,
        valor: "Válvula Ø50 — €".into(),
        rotacao: 10.0,
        ..Texto::default()
    })));
    d.modelo.push(Entidade2D::nova(Forma2D::Texto(Texto {
        posicao: v3(10.0, 10.0),
        ponto_alinhamento: v3(20.0, 20.0),
        alinhamento_h: 1,
        alinhamento_v: 2,
        altura: 3.0,
        valor: "Meio".into(),
        ..Texto::default()
    })));

    let mut b = Bloco::novo("VÁLVULA");
    b.ponto_base = v3(5.0, 5.0);
    let mut l = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(0.0, 0.0),
        fim: v3(10.0, 10.0),
    }));
    l.comuns.cor = 0;
    b.entidades.push(l);
    b.entidades
        .push(Entidade2D::nova(Forma2D::DefinicaoAtributo(
            DefinicaoAtributo {
                texto: Texto {
                    posicao: v3(0.0, 12.0),
                    altura: 2.0,
                    valor: "V-01".into(),
                    ..Texto::default()
                },
                etiqueta: "TAG".into(),
                opcoes: 0,
                pergunta: "Tag da válvula".into(),
            },
        )));
    d.blocos.push(b);

    let ins = Insercao {
        nome_bloco: "VÁLVULA".into(),
        posicao: v3(200.0, 200.0),
        escala: Vetor3D::novo(2.0, 2.0, 1.0),
        rotacao: 90.0,
        atributos: vec![Atributo {
            texto: Texto {
                posicao: v3(176.0, 190.0),
                altura: 4.0,
                rotacao: 90.0,
                valor: "V-12 ç".into(),
                ..Texto::default()
            },
            etiqueta: "TAG".into(),
            ..Atributo::default()
        }],
    };
    d.modelo
        .push(em_camada(Forma2D::Insercao(ins), "TUBULAÇÃO"));
    d
}

/// As linhas do arquivo gravado (CRLF).
pub fn linhas_de(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .split("\r\n")
        .map(str::to_owned)
        .collect()
}
