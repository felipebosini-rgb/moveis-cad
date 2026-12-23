//! Projeto de exemplo dos testes de integração (os testes internos têm as próprias
//! construções em `src/testes_comuns.rs`, que não é visível daqui).
#![allow(dead_code)]

use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forro, Id, LadoReferencia, Nivel, Objeto, Parede, Piso,
    PontoPlanta, Projeto, TipoAbertura,
};

fn ponto(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![ponto(x0, y0), ponto(x1, y0), ponto(x1, y1), ponto(x0, y1)]
}

pub fn inserir<T: Objeto>(projeto: &mut Projeto, valor: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(valor)))
        .expect("inserir no projeto de exemplo")
        .0
}

pub fn parede(
    ambiente: Id<Ambiente>,
    de: (f64, f64),
    ate: (f64, f64),
    espessura: f64,
    altura: f64,
    fase: Fase,
) -> Parede {
    Parede {
        ambiente,
        nivel: None,
        inicio: ponto(de.0, de.1),
        fim: ponto(ate.0, ate.1),
        espessura,
        altura,
        lado_referencia: LadoReferencia::Centro,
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
    (largura, altura, peitoril): (f64, f64, f64),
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

pub fn comodo(
    nome: &str,
    nivel: Id<Nivel>,
    ambiente: Id<Ambiente>,
    contorno: Vec<PontoPlanta>,
) -> Comodo {
    Comodo {
        nome: nome.to_owned(),
        nivel,
        ambiente: Some(ambiente),
        contorno,
        pe_direito: None,
        etiquetas: vec![],
        medidas_travadas: Vec::new(),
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

fn nivel(nome: &str, ordem: u32, elevacao: f64, pe_direito: f64) -> Nivel {
    Nivel {
        nome: nome.to_owned(),
        elevacao,
        pe_direito,
        ordem,
        etiquetas: vec![],
    }
}

fn ambiente(nome: &str, ordem: u32, pe_direito: f64, nivel: Id<Nivel>) -> Ambiente {
    Ambiente {
        codigo: 0,
        nome: nome.to_owned(),
        pe_direito,
        ordem,
        nivel: Some(nivel),
        etiquetas: vec![],
    }
}

/// Reforma de uma casa de dois níveis (medidas em mm).
///
/// Térreo (ambiente "Térreo", pé-direito 2700), planta 8000 x 4000 de paredes de 150:
/// - Sala (0..5000) e Cozinha (5000..8000), separadas por uma divisória existente com uma porta
///   existente e um vão novo (abertura `construir` em parede `existente`);
/// - janela existente de 3 m² na Sala (excede os 2 m² do critério TCPO) e outra na Cozinha;
/// - janela nova na parede norte (abertura `construir` em parede `existente`);
/// - parede de 100 mm a demolir dentro da Sala, com uma porta a demolir que não encosta em
///   nenhum cômodo (QT003);
/// - parede nova dentro da Cozinha;
/// - Sala: piso de cerâmica a demolir e porcelanato novo, forro de gesso novo; Cozinha: tudo
///   existente.
///
/// Superior (ambiente "Superior", pé-direito 2600), planta 6000 x 3500, por cima do térreo
/// (os contornos se sobrepõem em planta; o nível separa as aberturas):
/// - Quarto (0..4000) e Banheiro (4000..6000), divisória com porta existente;
/// - janela do quarto e basculante do banheiro; forro novo no quarto.
///
/// Nenhum empate de ordenação depende do identificador (que é aleatório): cada cômodo tem nome
/// distinto no nível e cada parede, coordenadas distintas no ambiente.
pub fn exemplo() -> Projeto {
    let mut p = Projeto::novo("Casa Silva (reforma)");
    let terreo = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let superior = inserir(&mut p, nivel("Superior", 1, 2800.0, 2600.0));
    let amb_terreo = inserir(&mut p, ambiente("Térreo", 0, 2700.0, terreo));
    let amb_superior = inserir(&mut p, ambiente("Superior", 1, 2600.0, superior));

    // ---- Térreo ----------------------------------------------------------------------------
    let sala = inserir(
        &mut p,
        comodo(
            "Sala",
            terreo,
            amb_terreo,
            retangulo(0.0, 0.0, 5000.0, 4000.0),
        ),
    );
    let cozinha = inserir(
        &mut p,
        comodo(
            "Cozinha",
            terreo,
            amb_terreo,
            retangulo(5000.0, 0.0, 8000.0, 4000.0),
        ),
    );
    let existente = Fase::Existente;
    let sul = inserir(
        &mut p,
        parede(
            amb_terreo,
            (0.0, 0.0),
            (8000.0, 0.0),
            150.0,
            2700.0,
            existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_terreo,
            (8000.0, 0.0),
            (8000.0, 4000.0),
            150.0,
            2700.0,
            existente,
        ),
    );
    let norte = inserir(
        &mut p,
        parede(
            amb_terreo,
            (8000.0, 4000.0),
            (0.0, 4000.0),
            150.0,
            2700.0,
            existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_terreo,
            (0.0, 4000.0),
            (0.0, 0.0),
            150.0,
            2700.0,
            existente,
        ),
    );
    let divisoria = inserir(
        &mut p,
        parede(
            amb_terreo,
            (5000.0, 0.0),
            (5000.0, 4000.0),
            150.0,
            2700.0,
            existente,
        ),
    );
    let a_demolir = inserir(
        &mut p,
        parede(
            amb_terreo,
            (0.0, 2000.0),
            (2000.0, 2000.0),
            100.0,
            2700.0,
            Fase::Demolir,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_terreo,
            (6500.0, 0.0),
            (6500.0, 1500.0),
            150.0,
            2700.0,
            Fase::Construir,
        ),
    );
    // Aberturas do térreo.
    inserir(
        &mut p,
        abertura(
            sul,
            TipoAbertura::Janela,
            1500.0,
            (2000.0, 1500.0, 900.0),
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            sul,
            TipoAbertura::Janela,
            5800.0,
            (1200.0, 1200.0, 1000.0),
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            divisoria,
            TipoAbertura::Porta,
            1000.0,
            (800.0, 2100.0, 0.0),
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            divisoria,
            TipoAbertura::Vao,
            2600.0,
            (1200.0, 2100.0, 0.0),
            Fase::Construir,
        ),
    );
    inserir(
        &mut p,
        abertura(
            norte,
            TipoAbertura::Janela,
            4500.0,
            (1200.0, 1000.0, 1100.0),
            Fase::Construir,
        ),
    );
    inserir(
        &mut p,
        abertura(
            a_demolir,
            TipoAbertura::Porta,
            600.0,
            (700.0, 2100.0, 0.0),
            Fase::Demolir,
        ),
    );
    // Pisos e forros do térreo.
    inserir(&mut p, piso(sala, "Cerâmica 40x40", Fase::Demolir));
    inserir(&mut p, piso(sala, "Porcelanato 80x80", Fase::Construir));
    inserir(&mut p, forro(sala, "Gesso liso", 2500.0, Fase::Construir));
    inserir(&mut p, piso(cozinha, "Cerâmica 40x40", existente));
    inserir(&mut p, forro(cozinha, "PVC", 2450.0, existente));

    // ---- Superior --------------------------------------------------------------------------
    let quarto = inserir(
        &mut p,
        comodo(
            "Quarto",
            superior,
            amb_superior,
            retangulo(0.0, 0.0, 4000.0, 3500.0),
        ),
    );
    let banheiro = inserir(
        &mut p,
        comodo(
            "Banheiro",
            superior,
            amb_superior,
            retangulo(4000.0, 0.0, 6000.0, 3500.0),
        ),
    );
    let sul_sup = inserir(
        &mut p,
        parede(
            amb_superior,
            (0.0, 0.0),
            (6000.0, 0.0),
            150.0,
            2600.0,
            existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_superior,
            (6000.0, 0.0),
            (6000.0, 3500.0),
            150.0,
            2600.0,
            existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_superior,
            (6000.0, 3500.0),
            (0.0, 3500.0),
            150.0,
            2600.0,
            existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_superior,
            (0.0, 3500.0),
            (0.0, 0.0),
            150.0,
            2600.0,
            existente,
        ),
    );
    let divisoria_sup = inserir(
        &mut p,
        parede(
            amb_superior,
            (4000.0, 0.0),
            (4000.0, 3500.0),
            150.0,
            2600.0,
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            sul_sup,
            TipoAbertura::Janela,
            800.0,
            (1400.0, 1200.0, 900.0),
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            sul_sup,
            TipoAbertura::Janela,
            4600.0,
            (600.0, 600.0, 1500.0),
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            divisoria_sup,
            TipoAbertura::Porta,
            1200.0,
            (700.0, 2100.0, 0.0),
            existente,
        ),
    );
    inserir(&mut p, piso(quarto, "Laminado", existente));
    inserir(&mut p, forro(quarto, "Gesso liso", 2400.0, Fase::Construir));
    inserir(&mut p, piso(banheiro, "Porcelanato 60x60", existente));
    inserir(&mut p, forro(banheiro, "PVC", 2400.0, existente));
    p
}
