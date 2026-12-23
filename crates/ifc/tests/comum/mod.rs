//! Projetos de exemplo e um leitor mínimo de STEP para os testes de integração.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use chapas::pontos_de_partida::{FerragensPartida, MateriaisPartida, aereo, balcao};
use chapas::{IdsAleatorios, recalcular_movel};
use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forro, Id, LadoReferencia, Material, Medida, Movel, Nivel,
    Objeto, Parede, Piso, PontoPlanta, Projeto, TipoAbertura, TipoMaterial, Transformacao,
};

pub fn ponto(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

pub fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![ponto(x0, y0), ponto(x1, y0), ponto(x1, y1), ponto(x0, y1)]
}

pub fn inserir<T: Objeto>(projeto: &mut Projeto, valor: T) -> Id<T> {
    projeto
        .transacao("inserir", |tx| Ok(tx.inserir(valor)))
        .expect("inserir no projeto de exemplo")
        .0
}

pub fn nivel(nome: &str, ordem: u32, elevacao: f64, pe_direito: f64) -> Nivel {
    Nivel {
        nome: nome.to_owned(),
        elevacao,
        pe_direito,
        ordem,
        etiquetas: vec![],
    }
}

pub fn ambiente(nome: &str, ordem: u32, nivel: Option<Id<Nivel>>) -> Ambiente {
    Ambiente {
        codigo: 0,
        nome: nome.to_owned(),
        pe_direito: 2700.0,
        ordem,
        nivel,
        etiquetas: vec![],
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

pub fn piso(comodo: Id<Comodo>, acabamento: &str, espessura: f64, fase: Fase) -> Piso {
    Piso {
        comodo,
        acabamento: acabamento.to_owned(),
        material: None,
        espessura,
        contorno: None,
        fase,
        etiquetas: vec![],
    }
}

pub fn forro(
    comodo: Id<Comodo>,
    acabamento: &str,
    altura: f64,
    espessura: f64,
    fase: Fase,
) -> Forro {
    Forro {
        comodo,
        acabamento: acabamento.to_owned(),
        material: None,
        altura,
        espessura,
        contorno: None,
        fase,
        etiquetas: vec![],
    }
}

pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

fn material_chapa(nome: &str, codigo: &str, espessura: f64, cor: Option<[u8; 3]>) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(espessura),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio: false,
            refilo: mm(0.0),
        },
        cor,
        textura: None,
        aparencia: None,
    }
}

/// Casa de dois níveis com uma cozinha de móveis e uma área de serviço sem nível.
///
/// Térreo (elevação 0, pé-direito 2700): planta 8000 x 4000; paredes de 150 com cada lado de
/// referência (centro, esquerdo, direito), uma divisória e uma parede em 45°; porta, vão e
/// janela; Sala e Cozinha com piso e forro (um piso de região própria, um forro de espessura
/// zero); um balcão e um aéreo gerados pelo motor de chapas, o aéreo girado 90°.
/// Superior (elevação 2800): Quarto com parede, janela e forro.
/// Área de serviço: ambiente sem nível, com uma parede e uma caixa livre.
pub fn projeto_completo() -> Projeto {
    let mut p = Projeto::novo("Casa Silva (reforma)");
    let terreo = inserir(&mut p, nivel("Térreo", 0, 0.0, 2700.0));
    let superior = inserir(&mut p, nivel("Superior", 1, 2800.0, 2600.0));
    let amb_terreo = inserir(&mut p, ambiente("Térreo", 0, Some(terreo)));
    let amb_superior = inserir(&mut p, ambiente("Superior", 1, Some(superior)));
    let amb_servico = inserir(&mut p, ambiente("Área de serviço", 2, None));

    let mdf = inserir(
        &mut p,
        material_chapa("MDF Branco 18", "MDF-B18", 18.0, Some([236, 232, 224])),
    );
    let fundo = inserir(&mut p, material_chapa("MDF Branco 6", "MDF-B06", 6.0, None));
    let frente = inserir(
        &mut p,
        material_chapa("MDF Madeirado 18", "MDF-M18", 18.0, Some([196, 152, 104])),
    );
    let porcelanato = inserir(
        &mut p,
        Material {
            nome: "Porcelanato cinza".into(),
            codigo: "PORC-CZ".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(10.0),
                comprimento: mm(800.0),
                largura: mm(800.0),
                tem_veio: false,
                refilo: mm(0.0),
            },
            cor: Some([120, 124, 128]),
            textura: None,
            aparencia: None,
        },
    );

    // ---- Térreo --------------------------------------------------------------------------
    let sala = inserir(
        &mut p,
        comodo(
            "Sala",
            terreo,
            Some(amb_terreo),
            retangulo(0.0, 0.0, 5000.0, 4000.0),
        ),
    );
    let cozinha = inserir(
        &mut p,
        comodo(
            "Cozinha",
            terreo,
            Some(amb_terreo),
            retangulo(5000.0, 0.0, 8000.0, 4000.0),
        ),
    );
    let c = LadoReferencia::Centro;
    let existente = Fase::Existente;
    let sul = inserir(
        &mut p,
        parede(
            amb_terreo,
            (0.0, 0.0),
            (8000.0, 0.0),
            150.0,
            2700.0,
            c,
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
            LadoReferencia::Esquerdo,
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
            LadoReferencia::Direito,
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
            c,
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
            c,
            existente,
        ),
    );
    inserir(
        &mut p,
        parede(
            amb_terreo,
            (0.0, 2000.0),
            (2000.0, 2000.0),
            100.0,
            2700.0,
            c,
            Fase::Demolir,
        ),
    );
    // Parede em 45° (nova).
    let diagonal = inserir(
        &mut p,
        parede(
            amb_terreo,
            (6000.0, 500.0),
            (7000.0, 1500.0),
            120.0,
            2700.0,
            c,
            Fase::Construir,
        ),
    );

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
            diagonal,
            TipoAbertura::Porta,
            200.0,
            (600.0, 2000.0, 0.0),
            Fase::Construir,
        ),
    );

    inserir(&mut p, piso(sala, "Cerâmica 40x40", 10.0, Fase::Demolir));
    let piso_novo = Piso {
        material: Some(porcelanato),
        // Só a metade da sala.
        contorno: Some(retangulo(0.0, 0.0, 2500.0, 4000.0)),
        ..piso(sala, "Porcelanato 80x80", 12.0, Fase::Construir)
    };
    inserir(&mut p, piso_novo);
    inserir(
        &mut p,
        forro(sala, "Gesso liso", 2500.0, 12.5, Fase::Construir),
    );
    inserir(&mut p, piso(cozinha, "Cerâmica 40x40", 10.0, existente));
    // Forro de espessura zero: sai sem corpo (IF004).
    inserir(&mut p, forro(cozinha, "PVC", 2450.0, 0.0, existente));

    // Os móveis da cozinha (motor de chapas).
    let materiais = MateriaisPartida {
        caixa: mdf,
        fundo,
        frente,
        fita_caixa: None,
        fita_frente: None,
    };
    let ferragens = FerragensPartida::default();
    let mut ids = IdsAleatorios;
    let moveis: [(&str, modelo::Receita, Transformacao); 2] = [
        (
            "Balcão",
            balcao(&materiais, &ferragens),
            Transformacao::translacao(5200.0, 100.0, 0.0),
        ),
        (
            "Aéreo",
            aereo(&materiais, &ferragens),
            Transformacao::rotacao_z(90.0).com_translacao(7900.0, 1000.0, 1500.0),
        ),
    ];
    for (nome, receita, posicao) in moveis {
        let (movel, _): (Id<Movel>, _) = p
            .transacao(&format!("Inserir {nome}"), |tx| {
                Ok(tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente: amb_terreo,
                    nome: nome.into(),
                    posicao,
                    receita: Some(receita),
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                }))
            })
            .expect("inserir móvel");
        recalcular_movel(&mut p, movel, &mut ids).expect("gerar as chapas");
    }

    // ---- Superior ------------------------------------------------------------------------
    let quarto = inserir(
        &mut p,
        comodo(
            "Quarto",
            superior,
            Some(amb_superior),
            retangulo(0.0, 0.0, 4000.0, 3500.0),
        ),
    );
    let leste = inserir(
        &mut p,
        parede(
            amb_superior,
            (4000.0, 0.0),
            (4000.0, 3500.0),
            150.0,
            2600.0,
            c,
            existente,
        ),
    );
    inserir(
        &mut p,
        abertura(
            leste,
            TipoAbertura::Janela,
            1000.0,
            (1200.0, 1200.0, 1000.0),
            existente,
        ),
    );
    inserir(
        &mut p,
        forro(quarto, "Gesso liso", 2500.0, 12.5, Fase::Construir),
    );
    inserir(&mut p, piso(quarto, "Piso vinílico", 5.0, existente));

    // ---- Área de serviço (ambiente sem nível: nível implícito) -----------------------------
    inserir(
        &mut p,
        parede(
            amb_servico,
            (9000.0, 0.0),
            (11000.0, 0.0),
            150.0,
            2700.0,
            c,
            existente,
        ),
    );
    p
}

// ---- Leitor mínimo de STEP -------------------------------------------------------------------

/// Uma entidade da seção DATA: número, tipo e o texto dos argumentos (entre os parênteses de
/// fora).
#[derive(Debug, Clone)]
pub struct Entidade {
    pub numero: u32,
    pub tipo: String,
    pub argumentos: String,
}

/// O arquivo lido: cabeçalho (texto bruto) e entidades.
pub struct Step {
    pub cabecalho: String,
    pub entidades: Vec<Entidade>,
}

impl Step {
    pub fn ler(texto: &str) -> Step {
        assert!(texto.is_ascii(), "o arquivo precisa ser ASCII");
        assert!(texto.starts_with("ISO-10303-21;\nHEADER;\n"));
        assert!(texto.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
        let (cabecalho, resto) = texto.split_once("DATA;\n").expect("seção DATA");
        let dados = resto
            .strip_suffix("ENDSEC;\nEND-ISO-10303-21;\n")
            .expect("fim");
        let mut entidades = Vec::new();
        for (i, linha) in dados.lines().enumerate() {
            let linha = linha
                .strip_suffix(';')
                .unwrap_or_else(|| panic!("sem ';': {linha}"));
            let (numero, corpo) = linha.split_once('=').expect("número=");
            let numero: u32 = numero
                .strip_prefix('#')
                .expect("#")
                .parse()
                .expect("número");
            assert_eq!(numero as usize, i + 1, "numeração sequencial");
            let abre = corpo
                .find('(')
                .unwrap_or_else(|| panic!("sem '(': {corpo}"));
            assert!(corpo.ends_with(')'), "{corpo}");
            let tipo = corpo[..abre].to_owned();
            assert!(
                tipo.chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                "tipo estranho: {tipo}"
            );
            entidades.push(Entidade {
                numero,
                tipo,
                argumentos: corpo[abre + 1..corpo.len() - 1].to_owned(),
            });
        }
        Step {
            cabecalho: cabecalho.to_owned(),
            entidades,
        }
    }

    pub fn de_tipo<'a>(&'a self, tipo: &'a str) -> impl Iterator<Item = &'a Entidade> + 'a {
        self.entidades.iter().filter(move |e| e.tipo == tipo)
    }

    pub fn contar(&self, tipo: &str) -> usize {
        self.de_tipo(tipo).count()
    }

    /// Confere o que vale para qualquer arquivo bem formado: parênteses e apóstrofos
    /// equilibrados, referências existentes, GlobalId únicos de 22 caracteres.
    pub fn conferir_estrutura(&self) {
        let total = self.entidades.len() as u32;
        let mut guids = BTreeSet::new();
        for e in &self.entidades {
            let mut fundo = 0i32;
            let mut dentro = false;
            let mut dentro_x2 = false;
            let bytes = e.argumentos.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let b = bytes[i];
                if dentro {
                    if b == b'\\' && bytes.get(i + 1) == Some(&b'\\') {
                        i += 2;
                        continue;
                    }
                    if e.argumentos[i..].starts_with("\\X2\\") {
                        dentro_x2 = true;
                        i += 4;
                        continue;
                    }
                    if e.argumentos[i..].starts_with("\\X0\\") {
                        dentro_x2 = false;
                        i += 4;
                        continue;
                    }
                    if b == b'\'' && !dentro_x2 {
                        if bytes.get(i + 1) == Some(&b'\'') {
                            i += 2;
                            continue;
                        }
                        dentro = false;
                    }
                } else {
                    match b {
                        b'\'' => dentro = true,
                        b'(' => fundo += 1,
                        b')' => {
                            fundo -= 1;
                            assert!(fundo >= -0, "parêntese a mais em #{}", e.numero);
                        }
                        b'#' => {
                            let fim = bytes[i + 1..]
                                .iter()
                                .position(|c| !c.is_ascii_digit())
                                .map_or(bytes.len(), |p| i + 1 + p);
                            let n: u32 = e.argumentos[i + 1..fim]
                                .parse()
                                .expect("número da referência");
                            assert!(
                                n >= 1 && n <= total,
                                "#{} aponta para #{n}, que não existe",
                                e.numero
                            );
                        }
                        _ => {}
                    }
                }
                i += 1;
            }
            assert!(!dentro, "apóstrofo aberto em #{}", e.numero);
            assert_eq!(fundo, 0, "parênteses desequilibrados em #{}", e.numero);
            // Raízes têm o GlobalId como primeiro argumento.
            if e.argumentos.starts_with('\'') && e.argumentos[1..].find('\'') == Some(22) {
                let guid = &e.argumentos[1..23];
                assert!(
                    guids.insert(guid.to_owned()),
                    "GlobalId repetido: {guid} (#{})",
                    e.numero
                );
            }
        }
    }

    /// Os argumentos de primeiro nível de uma entidade (separados por vírgula fora de
    /// parênteses e de texto).
    pub fn argumentos_de(&self, e: &Entidade) -> Vec<String> {
        let mut saida = Vec::new();
        let mut atual = String::new();
        let mut fundo = 0;
        let mut dentro = false;
        let mut chars = e.argumentos.chars().peekable();
        while let Some(c) = chars.next() {
            if dentro {
                atual.push(c);
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        atual.push(chars.next().unwrap());
                    } else {
                        dentro = false;
                    }
                }
                continue;
            }
            match c {
                '\'' => {
                    dentro = true;
                    atual.push(c);
                }
                '(' => {
                    fundo += 1;
                    atual.push(c);
                }
                ')' => {
                    fundo -= 1;
                    atual.push(c);
                }
                ',' if fundo == 0 => saida.push(std::mem::take(&mut atual)),
                _ => atual.push(c),
            }
        }
        saida.push(atual);
        saida
    }

    pub fn entidade(&self, referencia: &str) -> &Entidade {
        let n: usize = referencia
            .trim_start_matches('#')
            .parse()
            .expect("referência");
        &self.entidades[n - 1]
    }

    /// Número de entidades de cada tipo.
    pub fn histograma(&self) -> BTreeMap<String, usize> {
        let mut h = BTreeMap::new();
        for e in &self.entidades {
            *h.entry(e.tipo.clone()).or_insert(0) += 1;
        }
        h
    }
}

// ---- O que o arquivo deve conter, calculado direto do modelo --------------------------------

/// Volumes (m³) e caixas no mundo (m) esperados, por GlobalId, calculados do modelo **sem passar
/// pelo código do pacote**: o `validar_ifc.py` compara com o que o IfcOpenShell constrói do arquivo.
pub fn esperado(projeto: &Projeto, chapas_como_objetos: bool) -> serde_json::Value {
    use serde_json::json;
    let guid = |id_uuid: modelo::Uuid| ifc::guid_ifc(*id_uuid.as_bytes());
    let mut saida = serde_json::Map::new();
    // Paredes: volume bruto menos o que cada abertura leva (cortada na parede).
    for (id, p) in projeto.paredes().iter() {
        let comp = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
        let mut vazios = 0.0;
        for (_, a) in projeto.aberturas().iter().filter(|(_, a)| a.parede == id) {
            let largura = (a.posicao + a.largura).min(comp) - a.posicao;
            let altura = (a.peitoril + a.altura).min(p.altura) - a.peitoril;
            if largura > 0.0 && altura > 0.0 {
                vazios += largura * altura * p.espessura;
            }
        }
        let volume = (comp * p.espessura * p.altura - vazios) / 1e9;
        saida.insert(guid(id.uuid()), json!({ "volume": volume }));
    }
    for (id, c) in projeto.comodos().iter() {
        let altura = projeto.pe_direito_efetivo(id).unwrap();
        saida.insert(
            guid(id.uuid()),
            json!({ "volume": c.area() * altura / 1e9 }),
        );
    }
    for (id, p) in projeto.pisos().iter() {
        let area = projeto.area_efetiva_piso(id).unwrap();
        if p.espessura > 0.0 {
            saida.insert(
                guid(id.uuid()),
                json!({ "volume": area * p.espessura / 1e9 }),
            );
        }
    }
    for (id, f) in projeto.forros().iter() {
        let area = projeto.area_efetiva_forro(id).unwrap();
        if f.espessura > 0.0 {
            saida.insert(
                guid(id.uuid()),
                json!({ "volume": area * f.espessura / 1e9 }),
            );
        }
    }
    // Chapas e móveis: caixa no mundo (nível + posição do móvel + posição da chapa).
    for (id, m) in projeto.moveis().iter() {
        let elevacao = projeto
            .obter(m.ambiente)
            .and_then(|a| a.nivel)
            .and_then(|n| projeto.obter(n))
            .map_or(0.0, |n| n.elevacao);
        let mut minimo = [f64::INFINITY; 3];
        let mut maximo = [f64::NEG_INFINITY; 3];
        for (id_chapa, c) in projeto.chapas_do_movel(id) {
            let t = m.posicao.compor(&c.posicao);
            let (cx, cy, cz) = (c.comprimento.mm(), c.largura.mm(), c.espessura.mm());
            let mut cmin = [f64::INFINITY; 3];
            let mut cmax = [f64::NEG_INFINITY; 3];
            for k in 0..8 {
                let canto = [
                    if k & 1 == 0 { 0.0 } else { cx },
                    if k & 2 == 0 { 0.0 } else { cy },
                    if k & 4 == 0 { 0.0 } else { cz },
                ];
                let mut q = t.aplicar(canto);
                q[2] += elevacao;
                for i in 0..3 {
                    cmin[i] = cmin[i].min(q[i]);
                    cmax[i] = cmax[i].max(q[i]);
                }
            }
            for i in 0..3 {
                minimo[i] = minimo[i].min(cmin[i]);
                maximo[i] = maximo[i].max(cmax[i]);
            }
            let em_m = |v: [f64; 3]| v.map(|x| x / 1000.0);
            if chapas_como_objetos {
                saida.insert(
                    guid(id_chapa.uuid()),
                    json!({ "volume": cx * cy * cz / 1e9, "caixa": [em_m(cmin), em_m(cmax)] }),
                );
            }
        }
        // Em partes o móvel não tem corpo próprio (o corpo é o das chapas).
        if minimo[0].is_finite() && !chapas_como_objetos {
            let em_m = |v: [f64; 3]| v.map(|x| x / 1000.0);
            saida.insert(
                guid(id.uuid()),
                json!({ "caixa": [em_m(minimo), em_m(maximo)] }),
            );
        }
    }
    serde_json::Value::Object(saida)
}

/// Um projeto como um arquivo antigo o guardou: a parede que começa em `inicio` tem a ponta final no
/// mesmo ponto (comprimento zero). A edição do usuário não deixa isso (R2 do PR 139); um arquivo
/// com a parede assim abre, e a exportação avisa (IF001).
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
