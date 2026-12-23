//! Eletrodomésticos de cozinha gerados por código (PR 5 da biblioteca de objetos).
//!
//! Para a marcenaria o que importa numa geladeira é a MEDIDA: o nicho é desenhado em volta dela.
//! Este pacote recebe a receita ([`ObjetoParametrico`]: tipo, medida L × P × A do manual, folga
//! do nicho e acabamento) e gera a malha como um GLB determinístico, com a caixa **exatamente**
//! igual à medida.
//!
//! Puro: sem tela, sem GPU e sem disco (compila em wasm32). Depende só de `modelo` e `importador`.
//!
//! # Referencial
//!
//! Milímetros, Z para cima, origem no centro da planta (X e Y centrados) e base em z = 0. A
//! FRENTE do objeto fica em −Y, a mesma convenção dos móveis do projeto. A caixa da malha vai de
//! `-L/2` a `L/2` em X, de `-P/2` a `P/2` em Y e de `0` a `A` em Z.

#![forbid(unsafe_code)]

mod desenho;
pub mod esquadria;
mod loucas;
mod modelos;
mod simbolo;

use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use importador::{Formato, escrita_glb};
use modelo::{
    AberturaDaLavadora, AcabamentoDoObjeto, DefeitoParametrico, FormaDaCuba, MontagemDaTorneira,
    ObjetoParametrico, PortasDaGeladeira, TipoParametrico,
};

pub use modelo::{bocas_aceitas, folga_aplicavel, limites_do_tipo};

use desenho::{Desenho, Mat};

pub use simbolo::{ClasseDoTraco, Traco, simbolo_planta};

/// Erro ao gerar a malha de uma receita.
#[derive(Debug, Clone, PartialEq)]
pub enum Erro {
    /// A receita tem um defeito (medida fora da faixa, folga ou bocas que o tipo não aceita).
    ReceitaInvalida(DefeitoParametrico),
    /// O GLB não pôde ser escrito (arquivo grande demais para o formato).
    Glb(escrita_glb::ErroEscritaGlb),
}

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erro::ReceitaInvalida(d) => match d {
                DefeitoParametrico::NaoFinito { campo } => {
                    write!(f, "o campo {campo} tem um número que não vale")
                }
                DefeitoParametrico::ForaDaFaixa {
                    campo,
                    minimo,
                    maximo,
                } => write!(
                    f,
                    "o campo {campo} precisa estar entre {minimo} e {maximo} mm"
                ),
                DefeitoParametrico::BocasNaoAceitas { aceitas } => {
                    let lista: Vec<String> = aceitas.iter().map(u8::to_string).collect();
                    write!(f, "o número de bocas precisa ser {}", lista.join(", "))
                }
            },
            Erro::Glb(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Erro {}

/// Receita padrão do tipo: medida e folga típicas do manual (valores iniciais, sempre editáveis),
/// e o acabamento típico ([`acabamento_padrao`]). A base inicial fica em [`base_inicial_mm`].
pub fn padrao(tipo: &TipoParametrico) -> ObjetoParametrico {
    let (medida_mm, folga_mm) = match tipo {
        TipoParametrico::Geladeira { portas } => {
            let medida = match portas {
                PortasDaGeladeira::Uma => [550.0, 630.0, 1450.0],
                PortasDaGeladeira::LadoALado => [910.0, 750.0, 1790.0],
                PortasDaGeladeira::Duplex | PortasDaGeladeira::Inversa => [700.0, 700.0, 1850.0],
            };
            (medida, [100.0, 50.0, 100.0])
        }
        TipoParametrico::Fogao { bocas } => {
            let l = if *bocas == 4 { 510.0 } else { 760.0 };
            ([l, 610.0, 880.0], [20.0, 20.0, 0.0])
        }
        TipoParametrico::Cooktop { bocas, inducao } => {
            let l = match bocas {
                2 => 300.0,
                5 => 750.0,
                _ => 590.0,
            };
            // Gás: 50 mm de vidro para baixo e 45 mm de grelha acima dele, até o topo (95 mm).
            let altura = if *inducao { 100.0 } else { 95.0 };
            ([l, 510.0, altura], [-30.0, -20.0, 0.0])
        }
        TipoParametrico::Forno => ([595.0, 550.0, 595.0], [-35.0, 20.0, 5.0]),
        TipoParametrico::MicroOndas => ([500.0, 390.0, 300.0], [100.0, 50.0, 100.0]),
        TipoParametrico::Coifa { ilha } => {
            let p = if *ilha { 600.0 } else { 500.0 };
            ([900.0, p, 900.0], [0.0, 0.0, 0.0])
        }
        TipoParametrico::LavaLoucas => ([598.0, 600.0, 845.0], [7.0, 20.0, 10.0]),
        TipoParametrico::Lavadora { abertura } => match abertura {
            AberturaDaLavadora::Frontal => ([600.0, 600.0, 850.0], [50.0, 50.0, 20.0]),
            AberturaDaLavadora::Superior => ([600.0, 650.0, 1050.0], [50.0, 50.0, 0.0]),
        },
        TipoParametrico::Secadora => ([600.0, 600.0, 850.0], [50.0, 100.0, 20.0]),
        TipoParametrico::Tanque { com_coluna } => {
            let altura = if *com_coluna { 850.0 } else { 350.0 };
            ([600.0, 500.0, altura], [0.0, 0.0, 0.0])
        }
        TipoParametrico::Televisor { com_pe } => {
            if *com_pe {
                ([1230.0, 260.0, 780.0], [100.0, 50.0, 100.0])
            } else {
                ([1230.0, 60.0, 710.0], [100.0, 50.0, 100.0])
            }
        }
        TipoParametrico::ArCondicionado => ([900.0, 230.0, 300.0], [300.0, 0.0, 150.0]),
        TipoParametrico::Bacia { com_caixa } => {
            // 200 mm de cada lado (400 de folga total na largura) e 600 mm à frente; a altura não tem folga.
            let (p, a) = if *com_caixa {
                (650.0, 770.0)
            } else {
                (530.0, 400.0)
            };
            ([370.0, p, a], [400.0, 600.0, 0.0])
        }
        TipoParametrico::CubaDeBanheiro { forma } => {
            let medida = match forma {
                FormaDaCuba::ApoioRedonda => [400.0, 400.0, 140.0],
                FormaDaCuba::ApoioRetangular => [500.0, 380.0, 130.0],
                FormaDaCuba::Embutir => [490.0, 360.0, 160.0],
            };
            (medida, [0.0; 3])
        }
        TipoParametrico::Lavatorio { com_coluna } => {
            let medida = if *com_coluna {
                [550.0, 450.0, 830.0]
            } else {
                [450.0, 350.0, 150.0]
            };
            (medida, [0.0; 3])
        }
        TipoParametrico::PiaDeCozinha { duas_cubas } => {
            let l = if *duas_cubas { 860.0 } else { 560.0 };
            ([l, 430.0, 180.0], [0.0; 3])
        }
        TipoParametrico::Torneira { montagem } => {
            let medida = match montagem {
                MontagemDaTorneira::BancadaBaixa => [50.0, 150.0, 160.0],
                MontagemDaTorneira::BancadaAlta => [50.0, 220.0, 320.0],
                MontagemDaTorneira::Parede => [60.0, 220.0, 80.0],
            };
            (medida, [0.0; 3])
        }
        TipoParametrico::Chuveiro { de_parede } => {
            let p = if *de_parede { 400.0 } else { 250.0 };
            ([250.0, p, 120.0], [0.0; 3])
        }
        TipoParametrico::BoxDeVidro { de_canto } => {
            let medida = if *de_canto {
                [900.0, 900.0, 1900.0]
            } else {
                [1200.0, 40.0, 1900.0]
            };
            (medida, [0.0; 3])
        }
        TipoParametrico::Banheira { de_embutir } => {
            let medida = if *de_embutir {
                [1500.0, 700.0, 450.0]
            } else {
                [1700.0, 800.0, 580.0]
            };
            (medida, [0.0; 3])
        }
    };
    ObjetoParametrico {
        tipo: *tipo,
        medida_mm,
        folga_mm,
        acabamento: acabamento_padrao(tipo),
    }
}

/// O acabamento que o tipo traz ao ser inserido: inox nos de cozinha, branco na lavanderia e no ar,
/// preto na televisão.
pub fn acabamento_padrao(tipo: &TipoParametrico) -> AcabamentoDoObjeto {
    match tipo {
        TipoParametrico::Televisor { .. } => AcabamentoDoObjeto::Preto,
        TipoParametrico::Lavadora { .. }
        | TipoParametrico::Secadora
        | TipoParametrico::Tanque { .. }
        | TipoParametrico::ArCondicionado
        | TipoParametrico::Bacia { .. }
        | TipoParametrico::CubaDeBanheiro { .. }
        | TipoParametrico::Lavatorio { .. }
        | TipoParametrico::Banheira { .. } => AcabamentoDoObjeto::Branco,
        TipoParametrico::Torneira { .. }
        | TipoParametrico::Chuveiro { .. }
        | TipoParametrico::BoxDeVidro { .. } => AcabamentoDoObjeto::Cromado,
        _ => AcabamentoDoObjeto::Inox,
    }
}

/// Os acabamentos que a tela oferece para o tipo, na ordem da lista: eletrodomésticos e tanque (inox,
/// branco e preto); louças (branca e preta); metais (cromado e preto); a pia de cozinha é de inox.
pub fn acabamentos_do_tipo(tipo: &TipoParametrico) -> &'static [AcabamentoDoObjeto] {
    use AcabamentoDoObjeto::{Branco, Cromado, Inox, Preto};
    match tipo {
        TipoParametrico::Bacia { .. }
        | TipoParametrico::CubaDeBanheiro { .. }
        | TipoParametrico::Lavatorio { .. }
        | TipoParametrico::Banheira { .. } => &[Branco, Preto],
        TipoParametrico::Torneira { .. }
        | TipoParametrico::Chuveiro { .. }
        | TipoParametrico::BoxDeVidro { .. } => &[Cromado, Preto],
        TipoParametrico::PiaDeCozinha { .. } => &[Inox],
        _ => &[Inox, Branco, Preto],
    }
}

/// Os grupos da tela. Os três primeiros são os eletrodomésticos (diálogo "Inserir eletrodoméstico");
/// `Loucas` é o diálogo "Inserir louça ou metal", que traz também o tanque (PR 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grupo {
    Cozinha,
    Lavanderia,
    Sala,
    Loucas,
}

impl Grupo {
    /// O nome do grupo na tela.
    pub fn nome(self) -> &'static str {
        match self {
            Grupo::Cozinha => "Cozinha",
            Grupo::Lavanderia => "Lavanderia",
            Grupo::Sala => "Sala",
            Grupo::Loucas => "Louças e metais",
        }
    }
}

/// O grupo a que o tipo pertence no diálogo: a lavadora e a secadora são da lavanderia; a televisão e
/// o ar-condicionado, da sala; o tanque e as louças e metais, do grupo de louças (PR 7).
pub fn grupo(tipo: &TipoParametrico) -> Grupo {
    match tipo {
        TipoParametrico::Lavadora { .. } | TipoParametrico::Secadora => Grupo::Lavanderia,
        TipoParametrico::Televisor { .. } | TipoParametrico::ArCondicionado => Grupo::Sala,
        TipoParametrico::Tanque { .. }
        | TipoParametrico::Bacia { .. }
        | TipoParametrico::CubaDeBanheiro { .. }
        | TipoParametrico::Lavatorio { .. }
        | TipoParametrico::PiaDeCozinha { .. }
        | TipoParametrico::Torneira { .. }
        | TipoParametrico::Chuveiro { .. }
        | TipoParametrico::BoxDeVidro { .. }
        | TipoParametrico::Banheira { .. } => Grupo::Loucas,
        _ => Grupo::Cozinha,
    }
}

/// Faixas de medida (mm) de cada eixo para o tipo (X, Y, Z). Vêm de `modelo`, onde a validação as
/// usa.
pub fn limites(tipo: &TipoParametrico) -> [[f64; 2]; 3] {
    limites_do_tipo(tipo)
}

/// Os tipos de eletrodoméstico que a tela oferece (uma entrada por família, na ordem da lista): a
/// cozinha, depois a lavanderia e a sala (ver [`grupo`]). O tanque é louça (ver [`familias_de_loucas`]).
pub fn familias() -> Vec<TipoParametrico> {
    vec![
        TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Duplex,
        },
        TipoParametrico::Fogao { bocas: 4 },
        TipoParametrico::Cooktop {
            bocas: 4,
            inducao: false,
        },
        TipoParametrico::Forno,
        TipoParametrico::MicroOndas,
        TipoParametrico::Coifa { ilha: false },
        TipoParametrico::LavaLoucas,
        TipoParametrico::Lavadora {
            abertura: AberturaDaLavadora::Frontal,
        },
        TipoParametrico::Secadora,
        TipoParametrico::Televisor { com_pe: true },
        TipoParametrico::ArCondicionado,
    ]
}

/// As louças e metais que a tela oferece (diálogo "Inserir louça ou metal"), na ordem da lista: o
/// tanque, depois a bacia, as cubas, o lavatório, a pia, a torneira, o chuveiro, o box e a banheira.
pub fn familias_de_loucas() -> Vec<TipoParametrico> {
    vec![
        TipoParametrico::Tanque { com_coluna: true },
        TipoParametrico::Bacia { com_caixa: true },
        TipoParametrico::CubaDeBanheiro {
            forma: FormaDaCuba::ApoioRedonda,
        },
        TipoParametrico::Lavatorio { com_coluna: true },
        TipoParametrico::PiaDeCozinha { duas_cubas: false },
        TipoParametrico::Torneira {
            montagem: MontagemDaTorneira::BancadaBaixa,
        },
        TipoParametrico::Chuveiro { de_parede: true },
        TipoParametrico::BoxDeVidro { de_canto: false },
        TipoParametrico::Banheira { de_embutir: true },
    ]
}

/// Todas as famílias (eletrodomésticos e louças), para testes e para quem precisa de todos os tipos.
pub fn todas_as_familias() -> Vec<TipoParametrico> {
    let mut todas = familias();
    todas.extend(familias_de_loucas());
    todas
}

/// As variantes da família de `tipo`, na ordem da tela: portas da geladeira (duplex primeiro), bocas do fogão, bocas
/// a gás e zonas de indução do cooktop, parede ou ilha da coifa, frontal ou superior da lavadora, e
/// com ou sem coluna do tanque, com ou sem pé da televisão. Os outros tipos têm uma só.
pub fn variantes(tipo: &TipoParametrico) -> Vec<TipoParametrico> {
    match tipo {
        // A duplex vem primeiro: é a geladeira mais comum, e é a que o diálogo oferece.
        TipoParametrico::Geladeira { .. } => [
            PortasDaGeladeira::Duplex,
            PortasDaGeladeira::Uma,
            PortasDaGeladeira::Inversa,
            PortasDaGeladeira::LadoALado,
        ]
        .into_iter()
        .map(|portas| TipoParametrico::Geladeira { portas })
        .collect(),
        TipoParametrico::Fogao { .. } => [4, 5, 6]
            .into_iter()
            .map(|bocas| TipoParametrico::Fogao { bocas })
            .collect(),
        TipoParametrico::Cooktop { .. } => [false, true]
            .into_iter()
            .flat_map(|inducao| {
                [2, 4, 5]
                    .into_iter()
                    .map(move |bocas| TipoParametrico::Cooktop { bocas, inducao })
            })
            .collect(),
        TipoParametrico::Coifa { .. } => [false, true]
            .into_iter()
            .map(|ilha| TipoParametrico::Coifa { ilha })
            .collect(),
        TipoParametrico::Lavadora { .. } => {
            [AberturaDaLavadora::Frontal, AberturaDaLavadora::Superior]
                .into_iter()
                .map(|abertura| TipoParametrico::Lavadora { abertura })
                .collect()
        }
        TipoParametrico::Tanque { .. } => [true, false]
            .into_iter()
            .map(|com_coluna| TipoParametrico::Tanque { com_coluna })
            .collect(),
        TipoParametrico::Televisor { .. } => [true, false]
            .into_iter()
            .map(|com_pe| TipoParametrico::Televisor { com_pe })
            .collect(),
        TipoParametrico::Bacia { .. } => [true, false]
            .into_iter()
            .map(|com_caixa| TipoParametrico::Bacia { com_caixa })
            .collect(),
        TipoParametrico::CubaDeBanheiro { .. } => [
            FormaDaCuba::ApoioRedonda,
            FormaDaCuba::ApoioRetangular,
            FormaDaCuba::Embutir,
        ]
        .into_iter()
        .map(|forma| TipoParametrico::CubaDeBanheiro { forma })
        .collect(),
        TipoParametrico::Lavatorio { .. } => [true, false]
            .into_iter()
            .map(|com_coluna| TipoParametrico::Lavatorio { com_coluna })
            .collect(),
        TipoParametrico::PiaDeCozinha { .. } => [false, true]
            .into_iter()
            .map(|duas_cubas| TipoParametrico::PiaDeCozinha { duas_cubas })
            .collect(),
        TipoParametrico::Torneira { .. } => [
            MontagemDaTorneira::BancadaBaixa,
            MontagemDaTorneira::BancadaAlta,
            MontagemDaTorneira::Parede,
        ]
        .into_iter()
        .map(|montagem| TipoParametrico::Torneira { montagem })
        .collect(),
        TipoParametrico::Chuveiro { .. } => [true, false]
            .into_iter()
            .map(|de_parede| TipoParametrico::Chuveiro { de_parede })
            .collect(),
        TipoParametrico::BoxDeVidro { .. } => [false, true]
            .into_iter()
            .map(|de_canto| TipoParametrico::BoxDeVidro { de_canto })
            .collect(),
        TipoParametrico::Banheira { .. } => [true, false]
            .into_iter()
            .map(|de_embutir| TipoParametrico::Banheira { de_embutir })
            .collect(),
        outro => vec![*outro],
    }
}

/// Nome automático do objeto (em português, sem medidas e sem marca).
pub fn nome(receita: &ObjetoParametrico) -> String {
    match receita.tipo {
        TipoParametrico::Geladeira { portas } => match portas {
            PortasDaGeladeira::Uma => "Geladeira de uma porta".into(),
            PortasDaGeladeira::Duplex => "Geladeira duplex".into(),
            PortasDaGeladeira::Inversa => "Geladeira inversa".into(),
            PortasDaGeladeira::LadoALado => "Geladeira lado a lado".into(),
        },
        TipoParametrico::Fogao { bocas } => format!("Fogão de {bocas} bocas"),
        TipoParametrico::Cooktop { bocas, inducao } => {
            if inducao {
                format!("Cooktop de indução de {bocas} zonas")
            } else {
                format!("Cooktop de {bocas} bocas")
            }
        }
        TipoParametrico::Forno => "Forno de embutir".into(),
        TipoParametrico::MicroOndas => "Micro-ondas".into(),
        TipoParametrico::Coifa { ilha } => {
            if ilha {
                "Coifa de ilha".into()
            } else {
                "Coifa de parede".into()
            }
        }
        TipoParametrico::LavaLoucas => "Lava-louças".into(),
        TipoParametrico::Lavadora { abertura } => match abertura {
            AberturaDaLavadora::Frontal => "Lavadora de carga frontal".into(),
            AberturaDaLavadora::Superior => "Lavadora de carga superior".into(),
        },
        TipoParametrico::Secadora => "Secadora de roupas".into(),
        TipoParametrico::Tanque { com_coluna } => {
            if com_coluna {
                "Tanque com coluna".into()
            } else {
                "Tanque sem coluna".into()
            }
        }
        TipoParametrico::Televisor { com_pe } => {
            if com_pe {
                "Televisor com pé".into()
            } else {
                "Televisor de parede".into()
            }
        }
        TipoParametrico::ArCondicionado => "Ar-condicionado de parede".into(),
        TipoParametrico::Bacia { com_caixa } => {
            if com_caixa {
                "Bacia com caixa acoplada".into()
            } else {
                "Bacia convencional".into()
            }
        }
        TipoParametrico::CubaDeBanheiro { forma } => match forma {
            FormaDaCuba::ApoioRedonda => "Cuba de apoio redonda".into(),
            FormaDaCuba::ApoioRetangular => "Cuba de apoio retangular".into(),
            FormaDaCuba::Embutir => "Cuba de embutir".into(),
        },
        TipoParametrico::Lavatorio { com_coluna } => {
            if com_coluna {
                "Lavatório com coluna".into()
            } else {
                "Lavatório suspenso".into()
            }
        }
        TipoParametrico::PiaDeCozinha { duas_cubas } => {
            if duas_cubas {
                "Pia de duas cubas".into()
            } else {
                "Pia de uma cuba".into()
            }
        }
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa => "Torneira de bancada baixa".into(),
            MontagemDaTorneira::BancadaAlta => "Torneira de bancada alta".into(),
            MontagemDaTorneira::Parede => "Torneira de parede".into(),
        },
        TipoParametrico::Chuveiro { de_parede } => {
            if de_parede {
                "Chuveiro de parede".into()
            } else {
                "Chuveiro de teto".into()
            }
        }
        TipoParametrico::BoxDeVidro { de_canto } => {
            if de_canto {
                "Box de canto".into()
            } else {
                "Box reto de correr".into()
            }
        }
        TipoParametrico::Banheira { de_embutir } => {
            if de_embutir {
                "Banheira de embutir".into()
            } else {
                "Banheira solta".into()
            }
        }
    }
}

/// Altura inicial da base do objeto (mm do piso até a base). O cooktop assenta a parte de baixo
/// do vidro em 900 mm (tampo típico): a base é 900 menos [`recuo_do_tampo_mm`].
pub fn base_inicial_mm(receita: &ObjetoParametrico) -> f64 {
    match receita.tipo {
        TipoParametrico::Geladeira { .. } | TipoParametrico::Fogao { .. } => 0.0,
        TipoParametrico::LavaLoucas => 0.0,
        TipoParametrico::Cooktop { .. } => 900.0 - recuo_do_tampo_mm(receita),
        TipoParametrico::Forno => 800.0,
        TipoParametrico::MicroOndas => 900.0,
        TipoParametrico::Coifa { .. } => 1550.0,
        TipoParametrico::Lavadora { .. } | TipoParametrico::Secadora => 0.0,
        TipoParametrico::Tanque { com_coluna } => {
            if com_coluna {
                0.0
            } else {
                500.0
            }
        }
        TipoParametrico::Televisor { com_pe } => {
            if com_pe {
                500.0
            } else {
                1000.0
            }
        }
        TipoParametrico::ArCondicionado => 2100.0,
        // A bacia assenta no piso; a cuba de apoio, no tampo (850); a de embutir tem a borda no tampo.
        TipoParametrico::Bacia { .. } | TipoParametrico::Banheira { .. } => 0.0,
        TipoParametrico::BoxDeVidro { .. } => 0.0,
        TipoParametrico::CubaDeBanheiro { forma } => match forma {
            FormaDaCuba::Embutir => 850.0 - recuo_do_tampo_mm(receita),
            _ => 850.0,
        },
        TipoParametrico::Lavatorio { com_coluna } => {
            if com_coluna {
                0.0
            } else {
                700.0
            }
        }
        // A borda da pia assenta no tampo, a 900 mm: a pia pende abaixo dele.
        TipoParametrico::PiaDeCozinha { .. } => 900.0 - recuo_do_tampo_mm(receita),
        TipoParametrico::Torneira { montagem } => match montagem {
            MontagemDaTorneira::BancadaBaixa => 850.0,
            MontagemDaTorneira::BancadaAlta => 900.0,
            MontagemDaTorneira::Parede => 1100.0,
        },
        TipoParametrico::Chuveiro { .. } => 2100.0,
    }
}

/// Altura (mm, a partir da base do objeto) da parte que assenta no tampo: a parte de baixo do vidro do
/// cooktop, ou, na cuba de embutir e na pia, a altura menos a espessura da borda (10 mm): a borda
/// assenta no tampo e a cuba pende abaixo dele. Nos outros tipos vale 0. Ao mudar a altura de um desses,
/// a linha do tampo fica no lugar: a base muda pela diferença deste recuo entre a receita antiga e a nova.
pub fn recuo_do_tampo_mm(receita: &ObjetoParametrico) -> f64 {
    match receita.tipo {
        TipoParametrico::Cooktop { inducao, .. } => {
            modelos::vidro_do_cooktop(receita.medida_mm[2], inducao).0
        }
        TipoParametrico::CubaDeBanheiro {
            forma: FormaDaCuba::Embutir,
        }
        | TipoParametrico::PiaDeCozinha { .. } => {
            receita.medida_mm[2] - loucas::ESPESSURA_DA_BORDA_MM
        }
        _ => 0.0,
    }
}

/// O nicho mínimo em X, Y e Z (medida mais folga). `None` no eixo em que a folga não se aplica.
pub fn nicho_mm(receita: &ObjetoParametrico) -> [Option<f64>; 3] {
    let aplica = folga_aplicavel(&receita.tipo);
    std::array::from_fn(|i| aplica[i].then(|| receita.medida_mm[i] + receita.folga_mm[i]))
}

/// Como a tela chama o nicho do tipo: "Recorte no tampo" (cooktop), "Nicho de embutir" (forno),
/// "Espaço mínimo" (tanque, televisão e ar-condicionado) ou "Nicho mínimo" (os outros).
pub fn rotulo_do_nicho(tipo: &TipoParametrico) -> &'static str {
    match tipo {
        TipoParametrico::Cooktop { .. } => "Recorte no tampo",
        TipoParametrico::Forno => "Nicho de embutir",
        TipoParametrico::Tanque { .. }
        | TipoParametrico::Televisor { .. }
        | TipoParametrico::ArCondicionado
        | TipoParametrico::Bacia { .. }
        | TipoParametrico::CubaDeBanheiro { .. }
        | TipoParametrico::Lavatorio { .. }
        | TipoParametrico::PiaDeCozinha { .. }
        | TipoParametrico::Torneira { .. }
        | TipoParametrico::Chuveiro { .. }
        | TipoParametrico::BoxDeVidro { .. }
        | TipoParametrico::Banheira { .. } => "Espaço mínimo",
        _ => "Nicho mínimo",
    }
}

/// A cena (malha por peça, em mm, Z para cima) da receita. Mesma receita, mesma cena.
pub fn gerar(receita: &ObjetoParametrico) -> Result<Cena, Erro> {
    if let Some(defeito) = receita.defeito() {
        return Err(Erro::ReceitaInvalida(defeito));
    }
    let mut desenho = Desenho::default();
    modelos::desenhar(&mut desenho, receita);
    Ok(montar_cena(&desenho, receita.acabamento))
}

/// O GLB da receita (com [`importador::escrita_glb::escrever_glb`]). Mesma receita, mesmos bytes.
pub fn gerar_glb(receita: &ObjetoParametrico) -> Result<Vec<u8>, Erro> {
    let cena = gerar(receita)?;
    escritor_glb(&cena)
}

fn escritor_glb(cena: &Cena) -> Result<Vec<u8>, Erro> {
    escrita_glb::escrever_glb(cena).map_err(Erro::Glb)
}

/// Cor (sRGB, 0 a 1) e demais dados de cada material.
fn material_de(mat: Mat, acabamento: AcabamentoDoObjeto) -> Material {
    let (nome, cor, vidro) = match mat {
        Mat::Acabamento => match acabamento {
            AcabamentoDoObjeto::Inox => ("Acabamento inox", [0.72, 0.73, 0.75, 1.0], false),
            AcabamentoDoObjeto::Cromado => ("Acabamento cromado", [0.84, 0.85, 0.87, 1.0], false),
            AcabamentoDoObjeto::Branco => ("Acabamento branco", [0.95, 0.95, 0.94, 1.0], false),
            AcabamentoDoObjeto::Preto => ("Acabamento preto", [0.07, 0.07, 0.08, 1.0], false),
        },
        Mat::Inox => ("Inox", [0.75, 0.76, 0.78, 1.0], false),
        Mat::Vidro => ("Vidro escuro", [0.06, 0.08, 0.09, 1.0], true),
        // O vidro do box é claro: o escuro (do forno e do cooktop) tapava tudo atrás dele (B1).
        Mat::VidroClaro => ("Vidro claro", [0.80, 0.90, 0.90, 1.0], true),
        Mat::Ferro => ("Ferro das grelhas", [0.16, 0.16, 0.17, 1.0], false),
        Mat::Borracha => ("Borracha dos pés", [0.08, 0.08, 0.08, 1.0], false),
        Mat::Painel => ("Painel escuro", [0.10, 0.10, 0.11, 1.0], false),
    };
    Material {
        nome: Some(nome.to_owned()),
        cor_base: cor,
        textura_cor_base: None,
        opacidade: 1.0,
        vidro,
        extras: None,
    }
}

/// Monta a cena: um nó e uma malha por peça, materiais na ordem do primeiro uso.
fn montar_cena(desenho: &Desenho, acabamento: AcabamentoDoObjeto) -> Cena {
    let mut ordem_mats: Vec<Mat> = Vec::new();
    for peca in &desenho.pecas {
        if !ordem_mats.contains(&peca.mat) {
            ordem_mats.push(peca.mat);
        }
    }
    let materiais: Vec<Material> = ordem_mats
        .iter()
        .map(|m| material_de(*m, acabamento))
        .collect();
    let identidade = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let mut nos = Vec::with_capacity(desenho.pecas.len());
    let mut malhas = Vec::with_capacity(desenho.pecas.len());
    for (i, peca) in desenho.pecas.iter().enumerate() {
        let material = ordem_mats.iter().position(|m| *m == peca.mat);
        let triangulos = peca
            .tris
            .iter()
            .map(|t| Triangulo {
                posicoes: *t,
                uvs: None,
                uv_para_veio: true,
                material,
            })
            .collect();
        malhas.push(Malha {
            nome: Some(peca.nome.to_owned()),
            triangulos,
            extras: None,
        });
        nos.push(No {
            indice_origem: i,
            nome: Some(peca.nome.to_owned()),
            pai: None,
            filhos: Vec::new(),
            matriz_local: identidade,
            matriz_global: identidade,
            malha: Some(i),
            extras: None,
            candidata: None,
            corpos: Vec::new(),
        });
    }
    let raizes = (0..nos.len()).collect();
    Cena {
        formato: Formato::Glb,
        nos,
        raizes,
        malhas,
        materiais,
        texturas: Vec::new(),
        // A geometria já está em mm: a escrita do GLB converte para metros.
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: Some("Axiordos Arq".to_owned()),
        extras: None,
        medicao_incompleta: None,
    }
}
