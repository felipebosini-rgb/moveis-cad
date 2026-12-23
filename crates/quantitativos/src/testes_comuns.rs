//! Projetos de teste pequenos, com construtores simples, compartilhados pelos testes.
#![allow(dead_code)]

use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forro, Id, LadoReferencia, Nivel, Objeto, Parede, Piso,
    PontoPlanta, Projeto, TipoAbertura,
};

use crate::perfil::{PerfilQuantitativos, perfis_de_fabrica};

/// Perfil "Medição exata" de fábrica.
pub fn perfil_exato() -> PerfilQuantitativos {
    perfis_de_fabrica().remove(0)
}

pub fn aprox(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[track_caller]
pub fn assert_aprox(a: f64, b: f64) {
    assert!(aprox(a, b), "esperava {b}, veio {a}");
}

pub fn ponto(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

/// Retângulo anti-horário de `(x0, y0)` a `(x1, y1)`.
pub fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![ponto(x0, y0), ponto(x1, y0), ponto(x1, y1), ponto(x0, y1)]
}

/// Insere um objeto numa transação própria (o projeto é validado).
pub fn inserir<T: Objeto>(projeto: &mut Projeto, valor: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(valor)))
        .expect("inserir no projeto de teste")
        .0
}

pub fn nivel(nome: &str, ordem: u32, pe_direito: f64) -> Nivel {
    Nivel {
        nome: nome.to_owned(),
        elevacao: 0.0,
        pe_direito,
        ordem,
        etiquetas: vec![],
    }
}

pub fn ambiente(nome: &str, ordem: u32) -> Ambiente {
    Ambiente {
        codigo: 0,
        nome: nome.to_owned(),
        pe_direito: 2700.0,
        ordem,
        nivel: None,
        etiquetas: vec![],
    }
}

pub fn comodo(
    nome: &str,
    nivel: Id<Nivel>,
    ambiente: Option<Id<Ambiente>>,
    contorno: Vec<PontoPlanta>,
) -> Comodo {
    Comodo {
        nome: nome.to_owned(),
        nivel,
        ambiente,
        contorno,
        pe_direito: None,
        etiquetas: vec![],
        medidas_travadas: Vec::new(),
    }
}

pub fn parede(
    ambiente: Id<Ambiente>,
    de: (f64, f64),
    ate: (f64, f64),
    espessura: f64,
    altura: f64,
    lado: LadoReferencia,
    fase: Fase,
) -> Parede {
    Parede {
        ambiente,
        nivel: None,
        inicio: ponto(de.0, de.1),
        fim: ponto(ate.0, ate.1),
        espessura,
        altura,
        lado_referencia: lado,
        fase,
        etiquetas: vec![],
        material_face_esquerda: None,
        material_face_direita: None,
    }
}

pub fn abertura(
    parede: Id<Parede>,
    tipo: TipoAbertura,
    posicao: f64,
    largura: f64,
    altura: f64,
    peitoril: f64,
    fase: Fase,
) -> Abertura {
    Abertura {
        parede,
        tipo,
        posicao,
        largura,
        altura,
        peitoril,
        sentido: None,
        fase,
        etiquetas: vec![],
        detalhe: None,
    }
}

pub fn piso(comodo: Id<Comodo>, acabamento: &str, fase: Fase) -> Piso {
    Piso {
        comodo,
        acabamento: acabamento.to_owned(),
        material: None,
        espessura: 10.0,
        contorno: None,
        fase,
        etiquetas: vec![],
    }
}

pub fn forro(comodo: Id<Comodo>, acabamento: &str, altura: f64, fase: Fase) -> Forro {
    Forro {
        comodo,
        acabamento: acabamento.to_owned(),
        material: None,
        altura,
        espessura: 12.5,
        contorno: None,
        fase,
        etiquetas: vec![],
    }
}

/// Onde o contorno do cômodo está em relação às paredes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contorno {
    /// As paredes (lado `centro`) têm o eixo no contorno: o contorno corre no meio da espessura.
    NoEixo,
    /// As paredes (lado `esquerdo`, desenhadas no sentido anti-horário) crescem para fora: o
    /// contorno corre na face interna.
    NaFaceInterna,
}

/// Obra de teste: nível "Térreo" (pé-direito 2700), ambiente "Estar" e uma sala de 4 m x 3 m.
pub struct Sala {
    pub projeto: Projeto,
    pub nivel: Id<Nivel>,
    pub ambiente: Id<Ambiente>,
    pub comodo: Id<Comodo>,
    /// Paredes `[sul, leste, norte, oeste]`, todas de 150 mm x 2700 mm, no sentido
    /// anti-horário a partir de `(0, 0)`.
    pub paredes: [Id<Parede>; 4],
    /// Porta 0,80 x 2,10, peitoril 0, na parede sul a 1,00 m do início.
    pub porta: Id<Abertura>,
    /// Janela 1,20 x 1,00, peitoril 1,10, na parede leste a 0,90 m do início.
    pub janela: Id<Abertura>,
    pub piso: Id<Piso>,
    pub forro: Id<Forro>,
}

/// Sala de 4 m x 3 m, com `mapa` aplicado a todos os pontos de paredes e contorno (para
/// transladar e girar o projeto inteiro). Piso "Porcelanato" e forro "Gesso" a 2500 mm,
/// ambos na fase `existente`.
pub fn sala(contorno: Contorno, mapa: &dyn Fn(f64, f64) -> (f64, f64)) -> Sala {
    let mut p = Projeto::novo("Obra de teste");
    let nivel_id = inserir(&mut p, nivel("Térreo", 0, 2700.0));
    let ambiente_id = inserir(&mut p, ambiente("Estar", 0));
    let pontos: Vec<PontoPlanta> = retangulo(0.0, 0.0, 4000.0, 3000.0)
        .into_iter()
        .map(|q| {
            let (x, y) = mapa(q.x, q.y);
            ponto(x, y)
        })
        .collect();
    let comodo_id = inserir(&mut p, comodo("Sala", nivel_id, Some(ambiente_id), pontos));

    let lado = match contorno {
        Contorno::NoEixo => LadoReferencia::Centro,
        Contorno::NaFaceInterna => LadoReferencia::Esquerdo,
    };
    let cantos = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)];
    let mut paredes = Vec::new();
    for i in 0..4 {
        let (x0, y0) = mapa(cantos[i].0, cantos[i].1);
        let (x1, y1) = mapa(cantos[(i + 1) % 4].0, cantos[(i + 1) % 4].1);
        paredes.push(inserir(
            &mut p,
            parede(
                ambiente_id,
                (x0, y0),
                (x1, y1),
                150.0,
                2700.0,
                lado,
                Fase::Existente,
            ),
        ));
    }
    let porta = inserir(
        &mut p,
        abertura(
            paredes[0],
            TipoAbertura::Porta,
            1000.0,
            800.0,
            2100.0,
            0.0,
            Fase::Existente,
        ),
    );
    let janela = inserir(
        &mut p,
        abertura(
            paredes[1],
            TipoAbertura::Janela,
            900.0,
            1200.0,
            1000.0,
            1100.0,
            Fase::Existente,
        ),
    );
    let piso_id = inserir(&mut p, piso(comodo_id, "Porcelanato", Fase::Existente));
    let forro_id = inserir(&mut p, forro(comodo_id, "Gesso", 2500.0, Fase::Existente));
    Sala {
        projeto: p,
        nivel: nivel_id,
        ambiente: ambiente_id,
        comodo: comodo_id,
        paredes: [paredes[0], paredes[1], paredes[2], paredes[3]],
        porta,
        janela,
        piso: piso_id,
        forro: forro_id,
    }
}

/// A sala no lugar (sem transformação).
pub fn sala_simples(contorno: Contorno) -> Sala {
    sala(contorno, &|x, y| (x, y))
}

impl Sala {
    pub fn inserir<T: Objeto>(&mut self, valor: T) -> Id<T> {
        inserir(&mut self.projeto, valor)
    }
}

/// Um projeto como um arquivo antigo o guardou: a parede que começa em `inicio` tem a ponta final no
/// mesmo ponto (comprimento zero). A edição do usuário não deixa isso (R2 do PR 139); um arquivo
/// com a parede assim abre, e o cálculo avisa (QT006).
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
