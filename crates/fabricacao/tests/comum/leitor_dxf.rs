//! Leitor mínimo de DXF, SÓ PARA TESTES: pares código/valor, camadas da tabela e entidades.
#![allow(dead_code)]

#[derive(Debug, Clone)]
pub struct Entidade {
    pub tipo: String,
    pub camada: String,
    /// Pares código/valor da entidade (sem os vértices de uma polilinha).
    pub pares: Vec<(i32, String)>,
    /// Vértices (x, y) de uma polilinha.
    pub vertices: Vec<(f64, f64)>,
    /// Polilinha fechada (bit 1 do código 70).
    pub fechada: bool,
}

impl Entidade {
    pub fn num(&self, codigo: i32) -> f64 {
        self.pares
            .iter()
            .find(|(c, _)| *c == codigo)
            .unwrap_or_else(|| panic!("sem o código {codigo} em {self:?}"))
            .1
            .parse()
            .unwrap_or_else(|e| panic!("código {codigo}: {e}"))
    }
}

#[derive(Debug)]
pub struct Dxf {
    pub versao: String,
    pub camadas: Vec<String>,
    pub entidades: Vec<Entidade>,
    pub extmin: (f64, f64),
    pub extmax: (f64, f64),
}

impl Dxf {
    pub fn de_tipo(&self, tipo: &str) -> Vec<&Entidade> {
        self.entidades.iter().filter(|e| e.tipo == tipo).collect()
    }

    pub fn da_camada(&self, camada: &str) -> Vec<&Entidade> {
        self.entidades
            .iter()
            .filter(|e| e.camada == camada)
            .collect()
    }

    /// A polilinha do contorno: a da camada dada (a primeira do arquivo).
    pub fn contorno(&self, camada: &str) -> &Entidade {
        self.da_camada(camada)
            .into_iter()
            .find(|e| e.tipo == "POLYLINE")
            .expect("contorno")
    }

    /// (xmin, ymin, xmax, ymax) do contorno.
    pub fn caixa(&self, camada: &str) -> (f64, f64, f64, f64) {
        let v = &self.contorno(camada).vertices;
        let f = |g: fn(&(f64, f64)) -> f64, min: bool| {
            v.iter()
                .map(g)
                .fold(if min { f64::MAX } else { f64::MIN }, |a, b| {
                    if min { a.min(b) } else { a.max(b) }
                })
        };
        (
            f(|p| p.0, true),
            f(|p| p.1, true),
            f(|p| p.0, false),
            f(|p| p.1, false),
        )
    }
}

/// Número como o escritor grava: `-?d+.d+`, sem expoente nem vírgula.
fn numero_r12(texto: &str) -> bool {
    let t = texto.strip_prefix('-').unwrap_or(texto);
    match t.split_once('.') {
        Some((i, f)) => {
            !i.is_empty()
                && !f.is_empty()
                && i.bytes().all(|b| b.is_ascii_digit())
                && f.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}

/// Um registro do arquivo: o valor do código 0 e os pares até o próximo código 0.
struct Registro {
    tipo: String,
    pares: Vec<(i32, String)>,
}

impl Registro {
    fn tem(&self, codigo: i32) -> bool {
        self.pares.iter().any(|(c, _)| *c == codigo)
    }

    fn valor(&self, codigo: i32) -> Option<&str> {
        self.pares
            .iter()
            .find(|(c, _)| *c == codigo)
            .map(|(_, v)| v.as_str())
    }

    fn exige(&self, codigos: &[i32]) {
        for c in codigos {
            assert!(
                self.tem(*c),
                "{} sem o código {c}: {:?}",
                self.tipo,
                self.pares
            );
        }
        for (c, v) in &self.pares {
            if matches!(*c, 10..=39 | 40) {
                assert!(
                    numero_r12(v),
                    "{}: número fora do formato: {c} {v:?}",
                    self.tipo
                );
            }
        }
    }
}

/// Lê um DXF R12 **conferindo a estrutura** (qualquer violação é pânico):
///
/// - seções na ordem HEADER, TABLES, ENTITIES, cada uma aberta e fechada;
/// - tabela LAYER com o código 70 igual ao número de entradas, sem nome repetido;
/// - POLYLINE com `66 = 1`, VERTEX só dentro de POLYLINE e SEQEND fechando cada uma;
/// - LINE, CIRCLE e VERTEX com 10/20/30 (LINE também 11/21/31, CIRCLE também 40);
/// - toda entidade (e vértice, e SEQEND) numa camada que existe na tabela;
/// - números em `-?d+.d+`.
pub fn ler(bytes: &[u8]) -> Dxf {
    let texto = std::str::from_utf8(bytes).expect("DXF ASCII/UTF-8");
    assert!(texto.ends_with("\r\n"), "fim de linha CRLF");
    let linhas: Vec<&str> = texto.split("\r\n").collect();
    // O último elemento é vazio (depois do último CRLF).
    assert_eq!(linhas.last(), Some(&""));
    let linhas = &linhas[..linhas.len() - 1];
    assert_eq!(linhas.len() % 2, 0, "pares código/valor");
    let mut registros: Vec<Registro> = Vec::new();
    for c in linhas.chunks(2) {
        let codigo: i32 = c[0]
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("código {:?}", c[0]));
        assert_eq!(c[0], format!("{codigo:>3}"), "código alinhado em 3 colunas");
        if codigo == 0 {
            registros.push(Registro {
                tipo: c[1].to_owned(),
                pares: Vec::new(),
            });
        } else {
            registros
                .last_mut()
                .expect("o arquivo começa com o código 0")
                .pares
                .push((codigo, c[1].to_owned()));
        }
    }
    let ultimo = registros.last().expect("registros");
    assert!(
        ultimo.tipo == "EOF" && ultimo.pares.is_empty(),
        "termina em EOF"
    );

    let mut d = Dxf {
        versao: String::new(),
        camadas: Vec::new(),
        entidades: Vec::new(),
        extmin: (0.0, 0.0),
        extmax: (0.0, 0.0),
    };
    let mut secoes: Vec<String> = Vec::new();
    let mut secao: Option<String> = None;
    let mut tabela: Option<String> = None;
    let mut contagem_da_tabela_layer: Option<usize> = None;
    let mut polilinha_aberta: Option<String> = None;
    let mut camadas_usadas: Vec<String> = Vec::new();
    for r in &registros[..registros.len() - 1] {
        match r.tipo.as_str() {
            "SECTION" => {
                assert!(secao.is_none(), "SECTION dentro de outra seção");
                let nome = r.valor(2).expect("nome da seção").to_owned();
                if nome == "HEADER" {
                    ler_header(r, &mut d);
                }
                secoes.push(nome.clone());
                secao = Some(nome);
            }
            "ENDSEC" => {
                assert!(secao.take().is_some(), "ENDSEC sem SECTION");
                assert!(polilinha_aberta.is_none(), "POLYLINE sem SEQEND");
                assert!(tabela.is_none(), "TABLE sem ENDTAB");
            }
            "TABLE" => {
                assert_eq!(secao.as_deref(), Some("TABLES"), "TABLE fora de TABLES");
                assert!(tabela.is_none(), "TABLE dentro de TABLE");
                let nome = r.valor(2).expect("nome da tabela").to_owned();
                if nome == "LAYER" {
                    let n: usize = r
                        .valor(70)
                        .expect("70 da tabela LAYER")
                        .parse()
                        .expect("70");
                    contagem_da_tabela_layer = Some(n);
                }
                tabela = Some(nome);
            }
            "ENDTAB" => {
                let nome = tabela.take().expect("ENDTAB sem TABLE");
                if nome == "LAYER" {
                    assert_eq!(
                        contagem_da_tabela_layer,
                        Some(d.camadas.len()),
                        "o 70 da tabela LAYER difere do número de entradas"
                    );
                }
            }
            "LTYPE" => assert_eq!(tabela.as_deref(), Some("LTYPE")),
            "LAYER" => {
                assert_eq!(
                    tabela.as_deref(),
                    Some("LAYER"),
                    "LAYER fora da tabela LAYER"
                );
                let nome = r.valor(2).expect("nome da camada").to_owned();
                assert!(!d.camadas.contains(&nome), "camada repetida: {nome}");
                assert!(r.tem(62) && r.tem(6), "camada sem cor ou tipo de linha");
                d.camadas.push(nome);
            }
            tipo @ ("POLYLINE" | "LINE" | "CIRCLE") => {
                assert_eq!(
                    secao.as_deref(),
                    Some("ENTITIES"),
                    "{tipo} fora de ENTITIES"
                );
                assert!(
                    polilinha_aberta.is_none(),
                    "{tipo} dentro de POLYLINE sem SEQEND"
                );
                let camada = r
                    .valor(8)
                    .unwrap_or_else(|| panic!("{tipo} sem camada"))
                    .to_owned();
                match tipo {
                    "POLYLINE" => {
                        assert_eq!(r.valor(66), Some("1"), "POLYLINE sem 66 = 1");
                        r.exige(&[10, 20, 30, 70]);
                        polilinha_aberta = Some(camada.clone());
                    }
                    "LINE" => r.exige(&[10, 20, 30, 11, 21, 31]),
                    _ => r.exige(&[10, 20, 30, 40]),
                }
                camadas_usadas.push(camada.clone());
                d.entidades.push(Entidade {
                    tipo: tipo.to_owned(),
                    camada,
                    pares: r.pares.iter().filter(|(c, _)| *c != 8).cloned().collect(),
                    vertices: Vec::new(),
                    fechada: tipo == "POLYLINE"
                        && r.valor(70).expect("70").trim().parse::<i32>().expect("70") & 1 == 1,
                });
            }
            "VERTEX" => {
                let camada = polilinha_aberta
                    .as_deref()
                    .expect("VERTEX fora de POLYLINE");
                assert_eq!(
                    r.valor(8),
                    Some(camada),
                    "VERTEX em outra camada que a POLYLINE"
                );
                r.exige(&[10, 20, 30]);
                let x = r.valor(10).expect("x").parse().expect("x");
                let y = r.valor(20).expect("y").parse().expect("y");
                d.entidades
                    .last_mut()
                    .expect("polilinha")
                    .vertices
                    .push((x, y));
            }
            "SEQEND" => {
                let camada = polilinha_aberta.take().expect("SEQEND sem POLYLINE");
                assert_eq!(r.valor(8), Some(camada.as_str()), "SEQEND em outra camada");
            }
            outro => panic!("registro desconhecido: {outro}"),
        }
    }
    assert!(secao.is_none(), "seção sem ENDSEC");
    assert_eq!(secoes, ["HEADER", "TABLES", "ENTITIES"], "ordem das seções");
    for c in camadas_usadas {
        assert!(d.camadas.contains(&c), "camada {c} fora da tabela LAYER");
    }
    d
}

/// Variáveis do HEADER: `$ACADVER`, `$INSUNITS`, `$EXTMIN`, `$EXTMAX` (esta com 10/20/30).
fn ler_header(r: &Registro, d: &mut Dxf) {
    let mut variavel = String::new();
    let mut ponto: Vec<(i32, f64)> = Vec::new();
    for (c, v) in &r.pares {
        match (*c, variavel.as_str()) {
            (2, _) => {}
            (9, _) => {
                variavel = v.clone();
                ponto.clear();
            }
            (_, "$ACADVER") => d.versao = v.clone(),
            (10 | 20 | 30, "$EXTMIN" | "$EXTMAX") => {
                assert!(numero_r12(v), "{variavel}: {v:?}");
                ponto.push((*c, v.parse().expect("número")));
                if ponto.len() == 3 {
                    let p = (ponto[0].1, ponto[1].1);
                    if variavel == "$EXTMIN" {
                        d.extmin = p;
                    } else {
                        d.extmax = p;
                    }
                }
            }
            _ => {}
        }
    }
}
