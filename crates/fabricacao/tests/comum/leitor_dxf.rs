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

pub fn ler(bytes: &[u8]) -> Dxf {
    let texto = std::str::from_utf8(bytes).expect("DXF ASCII/UTF-8");
    assert!(texto.ends_with("\r\n"), "fim de linha CRLF");
    let linhas: Vec<&str> = texto.split("\r\n").collect();
    // O último elemento é vazio (depois do último CRLF).
    assert_eq!(linhas.last(), Some(&""));
    let linhas = &linhas[..linhas.len() - 1];
    assert_eq!(linhas.len() % 2, 0, "pares código/valor");
    let pares: Vec<(i32, String)> = linhas
        .chunks(2)
        .map(|c| {
            (
                c[0].trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("código {:?}", c[0])),
                c[1].to_owned(),
            )
        })
        .collect();
    assert_eq!(pares.last(), Some(&(0, "EOF".to_owned())));

    let mut d = Dxf {
        versao: String::new(),
        camadas: Vec::new(),
        entidades: Vec::new(),
        extmin: (0.0, 0.0),
        extmax: (0.0, 0.0),
    };
    let mut secao = String::new();
    let mut variavel = String::new();
    let mut ponto: Vec<(i32, f64)> = Vec::new();
    let mut espera_nome_de_camada = false;
    let mut i = 0;
    while i < pares.len() {
        let (c, v) = (&pares[i].0, &pares[i].1);
        match (secao.as_str(), *c, v.as_str()) {
            (_, 0, "SECTION") => {
                secao = pares[i + 1].1.clone();
                assert_eq!(pares[i + 1].0, 2);
                i += 1;
            }
            (_, 0, "ENDSEC") => secao.clear(),
            ("HEADER", 9, _) => {
                variavel = v.clone();
                ponto.clear();
            }
            ("HEADER", _, _) => match variavel.as_str() {
                "$ACADVER" => d.versao = v.clone(),
                "$EXTMIN" | "$EXTMAX" if matches!(*c, 10 | 20 | 30) => {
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
            },
            ("TABLES", 0, "LAYER") => espera_nome_de_camada = true,
            ("TABLES", 2, _) if espera_nome_de_camada => {
                d.camadas.push(v.clone());
                espera_nome_de_camada = false;
            }
            ("ENTITIES", 0, "POLYLINE" | "LINE" | "CIRCLE") => d.entidades.push(Entidade {
                tipo: v.clone(),
                camada: String::new(),
                pares: Vec::new(),
                vertices: Vec::new(),
                fechada: false,
            }),
            ("ENTITIES", 0, "VERTEX") => {
                // Os próximos pares (até o próximo código 0) são do vértice.
                let (mut x, mut y) = (0.0, 0.0);
                let mut j = i + 1;
                while pares[j].0 != 0 {
                    match pares[j].0 {
                        10 => x = pares[j].1.parse().expect("x"),
                        20 => y = pares[j].1.parse().expect("y"),
                        _ => {}
                    }
                    j += 1;
                }
                d.entidades
                    .last_mut()
                    .expect("polilinha")
                    .vertices
                    .push((x, y));
                i = j - 1;
            }
            ("ENTITIES", 0, "SEQEND") => {
                let mut j = i + 1;
                while pares[j].0 != 0 {
                    j += 1;
                }
                i = j - 1;
            }
            ("ENTITIES", 8, _) => d.entidades.last_mut().expect("entidade").camada = v.clone(),
            ("ENTITIES", _, _) => {
                let e = d.entidades.last_mut().expect("entidade");
                if e.tipo == "POLYLINE" && *c == 70 {
                    e.fechada = v.trim().parse::<i32>().expect("70") & 1 == 1;
                }
                e.pares.push((*c, v.clone()));
            }
            _ => {}
        }
        i += 1;
    }
    d
}
