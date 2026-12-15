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
            nivel: None,
            inicio: PontoPlanta::novo(de.0, de.1),
            fim: PontoPlanta::novo(ate.0, ate.1),
            espessura,
            altura: 2700.0,
            lado_referencia: lado,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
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
            detalhe: None,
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

pub fn rot(r: [[f64; 3]; 3], t: [f64; 3]) -> Transformacao {
    Transformacao {
        translacao: t,
        rotacao: r,
    }
}

pub fn chapa(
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
            bancada: None,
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

/// Tira o móvel (e as chapas dele) do projeto.
pub fn remover_movel(p: &mut Projeto, id: Id<Movel>) {
    p.transacao("remover móvel", |tx| tx.remover_movel_em_cascata(id))
        .expect("remover móvel");
}

/// Tira a abertura do projeto.
pub fn remover_abertura(p: &mut Projeto, id: Id<Abertura>) {
    p.transacao("remover abertura", |tx| tx.remover(id).map(|_| ()))
        .expect("remover abertura");
}

/// Projeto grande: `salas` salas de 4000 x 3000 (quatro paredes cada, em grade de 25 por fileira)
/// com `moveis_por_sala` móveis de 400 x 300 x 800 em grade dentro de cada uma, tudo num ambiente
/// só e numa transação só (para a montagem não dominar o tempo).
pub fn projeto_grande(salas: usize, moveis_por_sala: usize) -> (Projeto, Id<Ambiente>) {
    let mut p = Projeto::novo("grande");
    let amb = ambiente(&mut p, "Tudo", None);
    let mat = material(&mut p);
    let c = LadoReferencia::Centro;
    p.transacao("montar", |tx| {
        for s in 0..salas {
            let (ox, oy) = ((s % 25) as f64 * 6000.0, (s / 25) as f64 * 6000.0);
            let cantos = [
                (ox, oy),
                (ox + 4000.0, oy),
                (ox + 4000.0, oy + 3000.0),
                (ox, oy + 3000.0),
            ];
            for k in 0..4 {
                let (a, b) = (cantos[k], cantos[(k + 1) % 4]);
                tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: c,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            for m in 0..moveis_por_sala {
                let (x, y) = (
                    ox + 150.0 + (m % 8) as f64 * 450.0,
                    oy + 150.0 + (m / 8) as f64 * 400.0,
                );
                let id = tx.inserir_movel(Movel {
                    ambiente: amb,
                    nome: format!("M{s}-{m}"),
                    posicao: Transformacao::translacao(x, y, 0.0),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 1,
                    bancada: None,
                });
                let ident = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
                for (papel, w, d, z) in [
                    (Papel::Base, 400.0, 300.0, 0.0),
                    (Papel::Tampo, 400.0, 300.0, 782.0),
                ] {
                    tx.inserir(chapa(id, mat, papel, w, d, rot(ident, [0.0, 0.0, z])));
                }
            }
        }
        Ok(())
    })
    .expect("montar o projeto grande");
    (p, amb)
}

/// Um projeto como um arquivo antigo o guardou: a parede que começa em `inicio` tem a ponta final no
/// mesmo ponto (comprimento zero). A edição do usuário não deixa isso (R2 do PR 139); um arquivo
/// com a parede assim abre, e as vistas avisam.
pub fn com_parede_de_comprimento_zero(p: &Projeto, inicio: (f64, f64)) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    assert!(
        zerar_a_ponta_final_da_parede(&mut json, inicio),
        "a parede não está no JSON"
    );
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

fn zerar_a_ponta_final_da_parede(v: &mut serde_json::Value, inicio: (f64, f64)) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            let comeca_ali = m.get("inicio").is_some_and(|i| {
                i.get("x").and_then(|x| x.as_f64()) == Some(inicio.0)
                    && i.get("y").and_then(|y| y.as_f64()) == Some(inicio.1)
            });
            if m.contains_key("lado_referencia") && m.contains_key("espessura") && comeca_ali {
                let ponta = m["inicio"].clone();
                m.insert("fim".into(), ponta);
                return true;
            }
            m.values_mut()
                .any(|x| zerar_a_ponta_final_da_parede(x, inicio))
        }
        serde_json::Value::Array(a) => a
            .iter_mut()
            .any(|x| zerar_a_ponta_final_da_parede(x, inicio)),
        _ => false,
    }
}
