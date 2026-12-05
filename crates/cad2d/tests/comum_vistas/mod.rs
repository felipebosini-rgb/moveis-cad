//! Projetos de exemplo para os testes das vistas (só com o pacote `modelo`).
#![allow(dead_code)]

use modelo::{
    Abertura, Ambiente, Chapa, Fase, Fitas, Id, LadoPorta, LadoReferencia, Material, Medida, Movel,
    Nivel, Objeto, Origem, Papel, Parede, PontoPlanta, Projeto, SentidoAbertura, TipoAbertura,
    TipoMaterial, Transformacao, Veio,
};

pub fn inserir<T: Objeto>(p: &mut Projeto, v: T) -> Id<T> {
    p.transacao("inserir", |tx| Ok(tx.inserir(v)))
        .expect("inserir")
        .0
}

pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

pub fn nivel(p: &mut Projeto, nome: &str, elevacao: f64) -> Id<Nivel> {
    inserir(
        p,
        Nivel {
            nome: nome.into(),
            elevacao,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: vec![],
        },
    )
}

pub fn ambiente(p: &mut Projeto, nome: &str, nivel: Option<Id<Nivel>>) -> Id<Ambiente> {
    inserir(
        p,
        Ambiente {
            nome: nome.into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel,
            etiquetas: vec![],
            codigo: 0,
        },
    )
}

pub fn parede(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    de: (f64, f64),
    ate: (f64, f64),
    espessura: f64,
    lado: LadoReferencia,
) -> Id<Parede> {
    inserir(
        p,
        Parede {
            ambiente: amb,
            inicio: PontoPlanta::novo(de.0, de.1),
            fim: PontoPlanta::novo(ate.0, ate.1),
            espessura,
            altura: 2700.0,
            lado_referencia: lado,
            fase: Fase::Existente,
            etiquetas: vec![],
        },
    )
}

pub fn abertura(
    p: &mut Projeto,
    parede: Id<Parede>,
    tipo: TipoAbertura,
    posicao: f64,
    largura: f64,
    sentido: Option<SentidoAbertura>,
) -> Id<Abertura> {
    let (altura, peitoril) = match tipo {
        TipoAbertura::Janela => (1200.0, 900.0),
        _ => (2100.0, 0.0),
    };
    inserir(
        p,
        Abertura {
            parede,
            tipo,
            posicao,
            largura,
            altura,
            peitoril,
            sentido,
            fase: Fase::Existente,
            etiquetas: vec![],
        },
    )
}

pub fn sentido(dobradica: LadoPorta, abre_para_referencia: bool) -> Option<SentidoAbertura> {
    Some(SentidoAbertura {
        dobradica,
        abre_para_referencia,
    })
}

/// Sala retangular de `largura` x `profundidade` com quatro paredes de eixo no centro (espessura
/// `e`), no sentido anti-horário a partir da origem.
pub fn sala(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    largura: f64,
    profundidade: f64,
    e: f64,
) -> [Id<Parede>; 4] {
    let c = LadoReferencia::Centro;
    [
        parede(p, amb, (0.0, 0.0), (largura, 0.0), e, c),
        parede(p, amb, (largura, 0.0), (largura, profundidade), e, c),
        parede(p, amb, (largura, profundidade), (0.0, profundidade), e, c),
        parede(p, amb, (0.0, profundidade), (0.0, 0.0), e, c),
    ]
}

pub fn material(p: &mut Projeto) -> Id<Material> {
    inserir(
        p,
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
    )
}

fn rot(r: [[f64; 3]; 3], t: [f64; 3]) -> Transformacao {
    Transformacao {
        translacao: t,
        rotacao: r,
    }
}

fn chapa(
    movel: Id<Movel>,
    mat: Id<Material>,
    papel: Papel,
    c: f64,
    l: f64,
    posicao: Transformacao,
) -> Chapa {
    Chapa {
        movel,
        nome: None,
        origem: Origem::Manual,
        papel,
        comprimento: mm(c),
        largura: mm(l),
        espessura: mm(18.0),
        material: mat,
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: vec![],
        posicao,
        etiquetas: vec![],
        numero: 0,
    }
}

/// Móvel livre (caixa) de `largura` x `profundidade` x `altura`, com base, tampo, duas laterais
/// e uma porta na frente (a frente fica em `y` mínimo, a porta em `y` de -18 a 0). Chapas de 18.
pub fn movel(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    nome: &str,
    posicao: Transformacao,
    (w, d, h): (f64, f64, f64),
) -> Id<Movel> {
    let mat = material(p);
    let id = inserir(
        p,
        Movel {
            ambiente: amb,
            nome: nome.into(),
            posicao,
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
        },
    );
    let ident = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let chapas = [
        chapa(id, mat, Papel::Base, w, d, rot(ident, [0.0, 0.0, 0.0])),
        chapa(
            id,
            mat,
            Papel::Tampo,
            w,
            d,
            rot(ident, [0.0, 0.0, h - 18.0]),
        ),
        // Laterais: o comprimento (altura) vai para Z, a espessura para X.
        chapa(
            id,
            mat,
            Papel::LateralEsquerda,
            h,
            d,
            rot(
                [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
                [18.0, 0.0, 0.0],
            ),
        ),
        chapa(
            id,
            mat,
            Papel::LateralDireita,
            h,
            d,
            rot(
                [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
                [w, 0.0, 0.0],
            ),
        ),
        // Porta: o comprimento vai para X, a largura para Z, a espessura para -Y.
        chapa(
            id,
            mat,
            Papel::Porta,
            w,
            h,
            rot(
                [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
                [0.0, 0.0, 0.0],
            ),
        ),
    ];
    for c in chapas {
        inserir(p, c);
    }
    id
}

/// Móvel na posição `(x, y)` do ambiente, sem giro.
pub fn movel_em(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    nome: &str,
    x: f64,
    y: f64,
    medidas: (f64, f64, f64),
) -> Id<Movel> {
    movel(p, amb, nome, Transformacao::translacao(x, y, 0.0), medidas)
}

/// Move o móvel por transação.
pub fn mover_movel(p: &mut Projeto, id: Id<Movel>, dx: f64, dy: f64) {
    p.transacao("mover", |tx| {
        tx.alterar(id, |m: &mut Movel| {
            m.posicao.translacao[0] += dx;
            m.posicao.translacao[1] += dy;
        })
    })
    .expect("mover");
}

pub fn alterar_parede(p: &mut Projeto, id: Id<Parede>, f: impl FnOnce(&mut Parede)) {
    p.transacao("alterar", |tx| tx.alterar(id, f))
        .expect("alterar");
}

/// Encosta o móvel na parede (`encostado_em`).
pub fn encostar(p: &mut Projeto, movel: Id<Movel>, parede: Id<Parede>) {
    p.transacao("encostar", |tx| {
        tx.alterar(movel, |m: &mut Movel| m.encostado_em = Some(parede))
    })
    .expect("encostar");
}
