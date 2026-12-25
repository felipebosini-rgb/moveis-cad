//! Projetos mínimos para os testes unitários da marcenaria (o `tests/comum_vistas` só é visto pelos
//! testes de integração).

use modelo::{
    Ambiente, Base, Caixa, Canto, Chapa, Chave, Conteudo, Fitas, Id, Lado, Material, Medida, Movel,
    Objeto, Origem, PadraoConstrutivo, Papel, Passa, Projeto, Receita, Tampo, TipoDeCanto,
    TipoMaterial, Transformacao, Vao, Veio,
};

/// Comprimento em X, largura em Y, espessura em Z.
pub(super) const DEITADA: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// Comprimento em Z, largura em Y, espessura em -X.
pub(super) const LATERAL: [[f64; 3]; 3] = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
/// Comprimento em X, largura em Z, espessura em -Y.
pub(super) const DE_FRENTE: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];

pub(super) fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

pub(super) fn inserir<T: Objeto>(p: &mut Projeto, v: T) -> Id<T> {
    p.transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

/// Um projeto com um móvel sem chapa e sem receita, e um material de 18 mm.
pub(super) fn movel_vazio() -> (Projeto, Id<Movel>, Id<Material>) {
    let mut p = Projeto::novo("t");
    let ambiente = inserir(
        &mut p,
        Ambiente {
            nome: "A".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        },
    );
    let material = inserir(
        &mut p,
        Material {
            nome: "MDF 18".into(),
            codigo: "MDF-18".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(18.0),
                comprimento: mm(2750.0),
                largura: mm(1850.0),
                tem_veio: false,
                refilo: mm(0.0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        },
    );
    let movel = inserir(
        &mut p,
        Movel {
            ambiente,
            nome: "Armário".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    );
    (p, movel, material)
}

/// Uma chapa manual de `medidas` (comprimento, largura, espessura), com o sistema local girado por
/// `rotacao` e a origem em `translacao`.
pub(super) fn chapa(
    movel: Id<Movel>,
    material: Id<Material>,
    papel: Papel,
    medidas: (f64, f64, f64),
    rotacao: [[f64; 3]; 3],
    translacao: [f64; 3],
) -> Chapa {
    Chapa {
        movel,
        nome: None,
        origem: Origem::Manual,
        papel,
        comprimento: mm(medidas.0),
        largura: mm(medidas.1),
        espessura: mm(medidas.2),
        material,
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: vec![],
        posicao: Transformacao {
            translacao,
            rotacao,
        },
        etiquetas: vec![],
        numero: 0,
    }
}

/// A mesma chapa, como se o motor a tivesse feito no trecho `trecho`.
pub(super) fn do_trecho(mut c: Chapa, trecho: u8, no: u32) -> Chapa {
    c.origem = Origem::Gerada {
        chave: Chave::no_trecho(trecho, no, c.papel.clone(), 0),
    };
    c
}

/// Põe no móvel uma receita em L de dois trechos de 450 x 720 x 560 (o segundo para no canto, à
/// esquerda do primeiro), a mesma de `movel_de_dois_trechos` em `tests/marcenaria_m1a.rs`.
pub(super) fn receita_em_l(p: &mut Projeto, movel: Id<Movel>, material: Id<Material>) {
    let caixa = Caixa {
        largura: mm(450.0),
        altura: mm(720.0),
        profundidade: mm(560.0),
        material_caixa: material,
        material_fundo: material,
        material_frente: material,
        material_fita_caixa: None,
        material_fita_frente: None,
        tampo: Tampo::Travessas { largura: mm(80.0) },
        base: Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
        lateral_a_vista: [false, false],
    };
    let vazio = |no| Vao {
        no,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    let padrao = PadraoConstrutivo::default();
    let mut receita = Receita::um_trecho(1, caixa, vazio(0), Vec::new(), padrao, 1);
    let mut segundo = receita.trechos[0].clone();
    segundo.interior = vazio(101);
    receita.trechos.push(segundo);
    receita.cantos = vec![Canto {
        virada: Lado::Esquerda,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }];
    receita.proximo_no = 200;
    p.transacao("receita em L", |tx| {
        tx.alterar(movel, |m: &mut Movel| m.receita = Some(receita))
    })
    .expect("receita em L");
}
