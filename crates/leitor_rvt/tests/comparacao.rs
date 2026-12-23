//! Testes do comparador com IFCs pequenos escritos aqui (texto STEP): dois pavimentos, paredes,
//! laje, porta, janela e cômodo. Nenhum arquivo real entra neste teste.

use std::collections::BTreeSet;

use leitor_ifc::{Opcoes, OpcoesConversao, converter, ler_bytes};
use leitor_rvt::comparacao::{Lado, Resultado, Tolerancias, comparar};

/// Peças do IFC de teste. O padrão é o caso "igual a si mesmo".
#[derive(Clone)]
struct Cena {
    /// Ângulo do eixo X do `IfcSite` (graus) e origem (mm). `None`: identidade.
    sitio: Option<(f64, [f64; 3])>,
    /// Eixo Z do `IfcSite` inclinado (o comparador deve recusar).
    sitio_inclinado: bool,
    /// Deslocamento somado a todas as origens dos elementos (mm, x e y).
    tudo: [f64; 2],
    /// Deslocamento extra da parede W1 (mm, x e y).
    w1: [f64; 2],
    /// W1 desenhada no sentido contrário (mesma caixa, pontas trocadas).
    w1_invertida: bool,
    /// Deslocamento em X da parede W2 (mm).
    w2_dx: f64,
    /// Pavimento da W2: 0 ou 1.
    w2_pavimento: usize,
    /// W2 no mesmo lugar, mas contida no segundo pavimento.
    w2_contida_no_pavimento_2: bool,
    /// W2 fora do arquivo.
    sem_w2: bool,
    /// A janela J1 é gravada como IFCDOOR (classe trocada).
    janela_como_porta: bool,
    /// Elevação do segundo pavimento (mm).
    cota_pavimento2: f64,
    /// GlobalIds diferentes em todos os elementos.
    guids_novos: bool,
    /// Sem nenhum elemento medido.
    vazio: bool,
    /// IfcSite extras, soltos (fora da agregação do edifício e do projeto).
    sitios_extras: usize,
    /// O IfcProject agrega o IfcSite principal direto.
    sitio_do_projeto: bool,
    /// O IfcSite principal não agrega o IfcBuilding.
    sem_agregacao_do_edificio: bool,
    /// Placements intermediários (cada um sobe 1 mm em Z) entre o pavimento 0 e o edifício.
    cadeia_pavimento0: usize,
    /// `Elevation` do pavimento 2 (`None`: igual à cota).
    elevacao_pavimento2: Option<f64>,
    /// `Elevation` do pavimento 2 em branco (`$`).
    sem_elevacao_pavimento2: bool,
    /// W2 com um GlobalId que a referência não tem.
    w2_guid_novo: bool,
    /// W1 com o GlobalId que a referência dá à W2.
    w1_guid_de_w2: bool,
    /// W3 (pavimento 1) sem placement: o conversor a manda para as pendências.
    parede_sem_placement: bool,
    /// `BodySource` da W1 (`None`: sem a propriedade).
    fonte_w1: Option<&'static str>,
    /// Deslocamento em X da porta (mm).
    porta_dx: f64,
    /// Comprimento extra da parede W1 (mm).
    w1_comprimento: f64,
    /// A laje do pavimento 2 fora do arquivo.
    sem_laje1: bool,
}

impl Default for Cena {
    fn default() -> Self {
        Self {
            sitio: None,
            sitio_inclinado: false,
            tudo: [0.0, 0.0],
            w1: [0.0, 0.0],
            w1_invertida: false,
            w2_dx: 0.0,
            w2_pavimento: 0,
            w2_contida_no_pavimento_2: false,
            sem_w2: false,
            janela_como_porta: false,
            cota_pavimento2: 3000.0,
            guids_novos: false,
            vazio: false,
            sitios_extras: 0,
            sitio_do_projeto: false,
            sem_agregacao_do_edificio: false,
            cadeia_pavimento0: 0,
            elevacao_pavimento2: None,
            sem_elevacao_pavimento2: false,
            w2_guid_novo: false,
            w1_guid_de_w2: false,
            parede_sem_placement: false,
            fonte_w1: None,
            porta_dx: 0.0,
            w1_comprimento: 0.0,
            sem_laje1: false,
        }
    }
}

/// GlobalId de 22 caracteres válido (o primeiro caractere é até `3`). `novo` troca o prefixo, para o
/// casamento por posição: '1' quando novo, '0' quando não.
fn guid(n: u32, novo: bool) -> String {
    format!("{}{:021}", if novo { '1' } else { '0' }, n)
}

struct Ifc {
    linhas: Vec<String>,
}

impl Ifc {
    fn add(&mut self, corpo: String) -> u32 {
        let id = self.linhas.len() as u32 + 1;
        self.linhas.push(format!("#{id}={corpo};"));
        id
    }
}

fn ponto(f: &mut Ifc, x: f64, y: f64, z: f64) -> u32 {
    f.add(format!("IFCCARTESIANPOINT(({x:.6},{y:.6},{z:.6}))"))
}

fn direcao(f: &mut Ifc, x: f64, y: f64, z: f64) -> u32 {
    f.add(format!("IFCDIRECTION(({x:.6},{y:.6},{z:.6}))"))
}

/// Placement 3D com eixo Z vertical e eixo X girado `graus` no plano.
fn eixo_pos(f: &mut Ifc, origem: [f64; 3], graus: f64) -> u32 {
    let a = graus.to_radians();
    let p = ponto(f, origem[0], origem[1], origem[2]);
    let d = direcao(f, a.cos(), a.sin(), 0.0);
    f.add(format!("IFCAXIS2PLACEMENT3D(#{p},$,#{d})"))
}

/// Uma peça: caixa retangular extrudada, com o perfil centrado em `centro` (no sistema local).
struct Peca {
    classe: &'static str,
    guid: String,
    pavimento: u32,
    origem: [f64; 3],
    graus: f64,
    centro: [f64; 2],
    /// Comprimento, espessura e altura.
    dims: [f64; 3],
}

fn peca(f: &mut Ifc, p: &Peca, contexto: u32, eixo_zero: u32) -> u32 {
    let eixo = eixo_pos(f, p.origem, p.graus);
    let pl = f.add(format!("IFCLOCALPLACEMENT(#{},#{eixo})", p.pavimento));
    let c2 = f.add(format!(
        "IFCCARTESIANPOINT(({:.6},{:.6}))",
        p.centro[0], p.centro[1]
    ));
    let ax2 = f.add(format!("IFCAXIS2PLACEMENT2D(#{c2},$)"));
    let perfil = f.add(format!(
        "IFCRECTANGLEPROFILEDEF(.AREA.,$,#{ax2},{:.6},{:.6})",
        p.dims[0], p.dims[1]
    ));
    let dir_z = direcao(f, 0.0, 0.0, 1.0);
    let solido = f.add(format!(
        "IFCEXTRUDEDAREASOLID(#{perfil},#{eixo_zero},#{dir_z},{:.6})",
        p.dims[2]
    ));
    let forma = f.add(format!(
        "IFCSHAPEREPRESENTATION(#{contexto},'Body','SweptSolid',(#{solido}))"
    ));
    let pds = f.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{forma}))"));
    let g = &p.guid;
    let corpo = match p.classe {
        "IFCWALL" => format!("IFCWALL('{g}',$,'Parede',$,$,#{pl},#{pds},$,.STANDARD.)"),
        "IFCSLAB" => format!("IFCSLAB('{g}',$,'Laje',$,$,#{pl},#{pds},$,.FLOOR.)"),
        "IFCDOOR" => format!("IFCDOOR('{g}',$,'Porta',$,$,#{pl},#{pds},$,2100.,900.,$,$,$)"),
        "IFCWINDOW" => format!("IFCWINDOW('{g}',$,'Janela',$,$,#{pl},#{pds},$,1200.,1200.,$,$,$)"),
        "IFCSPACE" => {
            format!("IFCSPACE('{g}',$,'Comodo',$,$,#{pl},#{pds},$,.ELEMENT.,.INTERNAL.,$)")
        }
        outra => panic!("classe de teste desconhecida: {outra}"),
    };
    f.add(corpo)
}

/// Troca o ObjectPlacement de uma parede por `$`.
fn tirar_placement(f: &mut Ifc, id: u32) {
    let linha = &mut f.linhas[id as usize - 1];
    let marca = "'Parede',$,$,";
    if let Some(ini) = linha.find(marca) {
        let a = ini + marca.len();
        let b = a + linha[a..].find(',').unwrap_or(0);
        linha.replace_range(a..b, "$");
    }
}

/// O IFC de teste: dois pavimentos (0 e `cota_pavimento2`), site com placement opcional.
fn ifc(cena: &Cena) -> String {
    let mut f = Ifc { linhas: Vec::new() };
    let unidade = f.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)".to_string());
    let unidades = f.add(format!("IFCUNITASSIGNMENT((#{unidade}))"));
    let origem = ponto(&mut f, 0.0, 0.0, 0.0);
    let eixo_zero = f.add(format!("IFCAXIS2PLACEMENT3D(#{origem},$,$)"));
    let contexto = f.add(format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#{eixo_zero},$)"
    ));
    let projeto = f.add(format!(
        "IFCPROJECT('{}',$,'Projeto',$,$,$,$,(#{contexto}),#{unidades})",
        guid(0, false)
    ));
    if cena.vazio {
        return junta(&f);
    }

    // Site, edifício e pavimentos.
    let (graus, org) = cena.sitio.unwrap_or((0.0, [0.0; 3]));
    let eixo_site = if cena.sitio_inclinado {
        let p = ponto(&mut f, org[0], org[1], org[2]);
        let z = direcao(&mut f, 0.0, 0.1, 1.0);
        let x = direcao(&mut f, 1.0, 0.0, 0.0);
        f.add(format!("IFCAXIS2PLACEMENT3D(#{p},#{z},#{x})"))
    } else {
        eixo_pos(&mut f, org, graus)
    };
    let pl_site = f.add(format!("IFCLOCALPLACEMENT($,#{eixo_site})"));
    let eixo_bld = eixo_pos(&mut f, [0.0; 3], 0.0);
    let pl_bld = f.add(format!("IFCLOCALPLACEMENT(#{pl_site},#{eixo_bld})"));
    let site = f.add(format!(
        "IFCSITE('{}',$,'Terreno',$,$,#{pl_site},$,$,.ELEMENT.,$,$,$,$,$)",
        guid(901, false)
    ));
    let edificio = f.add(format!(
        "IFCBUILDING('{}',$,'Edificio',$,$,#{pl_bld},$,$,.ELEMENT.,$,$,$)",
        guid(902, false)
    ));
    // Sites extras: IfcSite soltos, com placement em outro lugar do mundo.
    for k in 0..cena.sitios_extras {
        let eixo = eixo_pos(&mut f, [900_000.0 + 10_000.0 * k as f64, 0.0, 0.0], 33.0);
        let pl = f.add(format!("IFCLOCALPLACEMENT($,#{eixo})"));
        f.add(format!(
            "IFCSITE('{}',$,'Terreno extra',$,$,#{pl},$,$,.ELEMENT.,$,$,$,$,$)",
            guid(950 + k as u32, false)
        ));
    }
    if cena.sitio_do_projeto {
        f.add(format!(
            "IFCRELAGGREGATES('{}',$,$,$,#{projeto},(#{site}))",
            guid(912, false)
        ));
    }
    if !cena.sem_agregacao_do_edificio {
        f.add(format!(
            "IFCRELAGGREGATES('{}',$,$,$,#{site},(#{edificio}))",
            guid(910, false)
        ));
    }
    // Cadeia de placements sob o pavimento 0: cada um sobe 1 mm em Z.
    let mut pai_st0 = pl_bld;
    for _ in 0..cena.cadeia_pavimento0 {
        let eixo = eixo_pos(&mut f, [0.0, 0.0, 1.0], 0.0);
        pai_st0 = f.add(format!("IFCLOCALPLACEMENT(#{pai_st0},#{eixo})"));
    }
    let eixo_st0 = eixo_pos(&mut f, [0.0; 3], 0.0);
    let pl_st0 = f.add(format!("IFCLOCALPLACEMENT(#{pai_st0},#{eixo_st0})"));
    let st0 = f.add(format!(
        "IFCBUILDINGSTOREY('{}',$,'Terreo',$,$,#{pl_st0},$,$,.ELEMENT.,0.)",
        guid(903, false)
    ));
    let eixo_st1 = eixo_pos(&mut f, [0.0, 0.0, cena.cota_pavimento2], 0.0);
    let pl_st1 = f.add(format!("IFCLOCALPLACEMENT(#{pl_bld},#{eixo_st1})"));
    let elevacao2 = if cena.sem_elevacao_pavimento2 {
        "$".to_string()
    } else {
        format!(
            "{:.6}",
            cena.elevacao_pavimento2.unwrap_or(cena.cota_pavimento2)
        )
    };
    let st1 = f.add(format!(
        "IFCBUILDINGSTOREY('{}',$,'Pavimento 2',$,$,#{pl_st1},$,$,.ELEMENT.,{elevacao2})",
        guid(904, false)
    ));
    f.add(format!(
        "IFCRELAGGREGATES('{}',$,$,$,#{edificio},(#{st0},#{st1}))",
        guid(911, false)
    ));

    // Elementos. Cada um: (peça, pavimento 0 ou 1).
    let t = cena.tudo;
    let mut no0 = Vec::new();
    let mut no1 = Vec::new();
    let mut espacos = Vec::new();

    let (w1_origem, w1_graus) = if cena.w1_invertida {
        ([4000.0, 0.0, 0.0], 180.0)
    } else {
        ([0.0, 0.0, 0.0], 0.0)
    };
    let guid_w1 = if cena.w1_guid_de_w2 {
        guid(11, false)
    } else {
        guid(10, cena.guids_novos)
    };
    let w1 = Peca {
        classe: "IFCWALL",
        guid: guid_w1,
        pavimento: pl_st0,
        origem: [
            w1_origem[0] + cena.w1[0] + t[0],
            w1_origem[1] + cena.w1[1] + t[1],
            0.0,
        ],
        graus: w1_graus,
        centro: [2000.0, 0.0],
        dims: [4000.0 + cena.w1_comprimento, 200.0, 2800.0],
    };
    let id_w1 = peca(&mut f, &w1, contexto, eixo_zero);
    no0.push(id_w1);

    if !cena.sem_w2 {
        let w2_pl = if cena.w2_pavimento == 0 {
            pl_st0
        } else {
            pl_st1
        };
        let guid_w2 = if cena.w2_guid_novo {
            guid(11, true)
        } else {
            guid(11, cena.guids_novos)
        };
        let w2 = Peca {
            classe: "IFCWALL",
            guid: guid_w2,
            pavimento: w2_pl,
            origem: [4000.0 + cena.w2_dx + t[0], t[1], 0.0],
            graus: 90.0,
            centro: [1500.0, 0.0],
            dims: [3000.0, 200.0, 2800.0],
        };
        let id = peca(&mut f, &w2, contexto, eixo_zero);
        if cena.w2_pavimento == 0 && !cena.w2_contida_no_pavimento_2 {
            no0.push(id);
        } else {
            no1.push(id);
        }
    }

    let porta = Peca {
        classe: "IFCDOOR",
        guid: guid(12, cena.guids_novos),
        pavimento: pl_st0,
        origem: [1000.0 + t[0] + cena.porta_dx, t[1], 0.0],
        graus: 0.0,
        centro: [450.0, 0.0],
        dims: [900.0, 200.0, 2100.0],
    };
    no0.push(peca(&mut f, &porta, contexto, eixo_zero));

    let janela = Peca {
        classe: if cena.janela_como_porta {
            "IFCDOOR"
        } else {
            "IFCWINDOW"
        },
        guid: guid(13, cena.guids_novos),
        pavimento: pl_st0,
        origem: [2000.0 + t[0], t[1], 900.0],
        graus: 0.0,
        centro: [600.0, 0.0],
        dims: [1200.0, 200.0, 1200.0],
    };
    no0.push(peca(&mut f, &janela, contexto, eixo_zero));

    let laje0 = Peca {
        classe: "IFCSLAB",
        guid: guid(14, cena.guids_novos),
        pavimento: pl_st0,
        origem: [t[0], t[1], 0.0],
        graus: 0.0,
        centro: [2000.0, 1500.0],
        dims: [4000.0, 3000.0, 200.0],
    };
    no0.push(peca(&mut f, &laje0, contexto, eixo_zero));

    let comodo = Peca {
        classe: "IFCSPACE",
        guid: guid(15, cena.guids_novos),
        pavimento: pl_st0,
        origem: [t[0], t[1], 0.0],
        graus: 0.0,
        centro: [2000.0, 1500.0],
        dims: [4000.0, 3000.0, 2800.0],
    };
    espacos.push(peca(&mut f, &comodo, contexto, eixo_zero));

    let w3 = Peca {
        classe: "IFCWALL",
        guid: guid(16, cena.guids_novos),
        pavimento: pl_st1,
        origem: [t[0], t[1], 0.0],
        graus: 0.0,
        centro: [2000.0, 0.0],
        dims: [4000.0, 200.0, 2800.0],
    };
    let id_w3 = peca(&mut f, &w3, contexto, eixo_zero);
    if cena.parede_sem_placement {
        tirar_placement(&mut f, id_w3);
    }
    no1.push(id_w3);

    let laje1 = Peca {
        classe: "IFCSLAB",
        guid: guid(17, cena.guids_novos),
        pavimento: pl_st1,
        origem: [t[0], t[1], 0.0],
        graus: 0.0,
        centro: [2000.0, 1500.0],
        dims: [4000.0, 3000.0, 200.0],
    };
    if !cena.sem_laje1 {
        no1.push(peca(&mut f, &laje1, contexto, eixo_zero));
    }

    let lista = |ids: &[u32]| {
        ids.iter()
            .map(|i| format!("#{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    f.add(format!(
        "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#{st0})",
        guid(920, false),
        lista(&no0)
    ));
    f.add(format!(
        "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#{st1})",
        guid(921, false),
        lista(&no1)
    ));
    // O cômodo entra pela agregação (caminho diferente da contenção).
    for esp in espacos {
        f.add(format!(
            "IFCRELAGGREGATES('{}',$,$,$,#{st0},(#{esp}))",
            guid(930 + esp, false)
        ));
    }
    // BodySource da W1: propriedade -> conjunto -> relação com o elemento.
    if let Some(fonte) = cena.fonte_w1 {
        let valor = f.add(format!(
            "IFCPROPERTYSINGLEVALUE('BodySource',$,IFCLABEL('{fonte}'),$)"
        ));
        let conjunto = f.add(format!(
            "IFCPROPERTYSET('{}',$,'Pset_Teste',$,(#{valor}))",
            guid(960, false)
        ));
        f.add(format!(
            "IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#{id_w1}),#{conjunto})",
            guid(961, false)
        ));
    }
    junta(&f)
}

fn junta(f: &Ifc) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('teste.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\n\
ENDSEC;\nDATA;\n{}\nENDSEC;\nEND-ISO-10303-21;\n",
        f.linhas.join("\n")
    )
}

/// Mesmos registros, em ordem invertida (os ids não mudam).
fn com_registros_invertidos(texto: &str) -> String {
    let mut inv: Vec<&str> = texto.lines().filter(|l| l.starts_with('#')).collect();
    inv.reverse();
    let mut it = inv.into_iter();
    let linhas: Vec<&str> = texto
        .lines()
        .map(|l| {
            if l.starts_with('#') {
                it.next().unwrap_or(l)
            } else {
                l
            }
        })
        .collect();
    linhas.join("\n") + "\n"
}

fn comparar_textos(
    teste: &str,
    referencia: &str,
    aproximados: &[String],
) -> Result<Resultado, String> {
    let opc = Opcoes {
        gerar_geometria: true,
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    };
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    };
    let lt = ler_bytes(teste.as_bytes().to_vec(), &opc).map_err(|e| e.to_string())?;
    let ct = converter(&lt, &oc).map_err(|e| e.to_string())?;
    let lr = ler_bytes(referencia.as_bytes().to_vec(), &opc).map_err(|e| e.to_string())?;
    let cr = converter(&lr, &oc).map_err(|e| e.to_string())?;
    let aprox: BTreeSet<String> = aproximados.iter().cloned().collect();
    comparar(
        Lado {
            leitura: &lt,
            conversao: &ct,
        },
        Lado {
            leitura: &lr,
            conversao: &cr,
        },
        &aprox,
        &Tolerancias::default(),
    )
}

/// Compara `teste` (com a cena dada) contra a referência padrão.
fn contra_padrao(teste: &Cena) -> Resultado {
    comparar_textos(&ifc(teste), &ifc(&Cena::default()), &[]).expect("comparar")
}

fn aprovado(r: &Resultado) -> bool {
    let m = r.reprovacoes();
    assert!(m.is_empty(), "esperado aprovado, motivos: {m:?}");
    true
}

fn reprovado_com(r: &Resultado, trecho: &str) {
    let m = r.reprovacoes();
    assert!(
        m.iter().any(|x| x.contains(trecho)),
        "esperado motivo com {trecho:?}, veio {m:?}"
    );
}

#[test]
fn igual_a_si_mesmo_aprova() {
    let r = contra_padrao(&Cena::default());
    aprovado(&r);
    assert_eq!(
        r.paredes.nas_dois, 3,
        "as três paredes são nativas nos dois lados"
    );
    assert_eq!(r.paredes.fora_de_tolerancia, 0);
}

#[test]
fn referencia_girada_por_norte_verdadeiro_aprova_com_diferenca_menor_que_0_01_mm() {
    // Direção X do site = (0.4904, -0.8715): ângulo de -60.6 graus; translação de 1,5 km e 0,8 km.
    let cena_ref = Cena {
        sitio: Some((-60.6, [1_500_000.0, -800_000.0, 12_000.0])),
        ..Cena::default()
    };
    let r = comparar_textos(&ifc(&Cena::default()), &ifc(&cena_ref), &[]).expect("comparar");
    aprovado(&r);
    assert!(
        r.distribuicao.maximo < 0.01,
        "maior diferença de envelope: {} mm",
        r.distribuicao.maximo
    );
    assert!(r.paredes.nas_dois >= 1);
    assert_eq!(r.paredes.fora_de_tolerancia, 0);
    for d in &r.paredes.diferencas {
        assert!(d.eixo < 0.01, "eixo de {}: {} mm", d.id, d.eixo);
    }
}

#[test]
fn mover_parede_6_mm_reprova() {
    let r = contra_padrao(&Cena {
        w1: [0.0, 6.0],
        ..Cena::default()
    });
    // 6 mm cabem na tolerância do mesmo espaço (10 mm): quem reprova é o eixo da parede nativa, e só ele.
    assert_eq!(
        r.reprovacoes(),
        ["1 parede(s) nativa(s) com eixo ou comprimento acima da tolerância"]
    );
    assert_eq!((r.mesmo_espaco.certas, r.mesmo_espaco.total()), (3, 3));
    assert_eq!(r.mesmo_espaco.certas_com_outra_caixa, 1);
    // A medida antiga continua mostrando o erro silencioso.
    assert_eq!(r.erros_por_classe.get("parede"), Some(&1));
    assert_eq!(r.erros_silenciosos_total, 1);
    assert!(
        r.erros_silenciosos[0]
            .motivo
            .starts_with("envelope de 6.0 mm"),
        "{:?}",
        r.erros_silenciosos
    );
}

/// Acima de 10 mm a mesma parede reprova também pelo espaço.
#[test]
fn mover_parede_12_mm_reprova_pelo_espaco() {
    let r = contra_padrao(&Cena {
        w1: [0.0, 12.0],
        ..Cena::default()
    });
    reprovado_com(&r, "parede: 2 de 3 no mesmo espaço (66.7%), abaixo de 95%");
}

/// A W2 no mesmo lugar, mas contida no pavimento de cima: avisa, e não reprova por isso.
#[test]
fn parede_que_muda_de_pavimento_avisa_sem_reprovar() {
    const AVISO: &str = "parede: 1 em pavimento diferente do da referência";
    let r = contra_padrao(&Cena {
        w2_contida_no_pavimento_2: true,
        ..Cena::default()
    });
    assert!(r.avisos.iter().any(|a| a == AVISO), "{:?}", r.avisos);
    assert_eq!(r.mesmo_espaco.certas, 3);
    aprovado(&r);
    let r = contra_padrao(&Cena::default());
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
}

#[test]
fn mover_parede_4_mm_passa() {
    let r = contra_padrao(&Cena {
        w1: [0.0, 4.0],
        ..Cena::default()
    });
    aprovado(&r);
}

#[test]
fn mover_60_mm_vira_centro_longe() {
    let r = contra_padrao(&Cena {
        w2_dx: 60.0,
        ..Cena::default()
    });
    assert!(!r.reprovacoes().is_empty());
    let parede = &r.grupos[0];
    assert_eq!(parede.nao_casados.get("CentroLonge"), Some(&1));
    assert!(
        r.erros_silenciosos
            .iter()
            .any(|e| e.motivo.starts_with("CentroLonge")),
        "{:?}",
        r.erros_silenciosos
    );
}

#[test]
fn parede_de_6_mm_em_aproximados_nao_e_erro_silencioso() {
    let teste = ifc(&Cena {
        w1: [0.0, 6.0],
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &ifc(&Cena::default()), &[guid(10, false)]).expect("comparar");
    assert_eq!(r.erros_silenciosos_total, 0, "{:?}", r.erros_silenciosos);
    assert_eq!(r.aproximados.total, 1);
}

#[test]
fn todos_os_elementos_deslocados_20_mm_reprova() {
    // Tudo se move junto no teste: o alinhamento pelo site não pode esconder o deslocamento.
    let r = contra_padrao(&Cena {
        tudo: [20.0, 0.0],
        ..Cena::default()
    });
    assert!(!r.reprovacoes().is_empty());
    assert!(r.erros_silenciosos_total > 0);
}

#[test]
fn elemento_faltando_derruba_os_95_por_cento() {
    let r = contra_padrao(&Cena {
        sem_w2: true,
        ..Cena::default()
    });
    assert_eq!(r.grupos[0].casados, 2);
    assert_eq!(r.grupos[0].referencia, 3);
    reprovado_com(&r, "parede");
}

#[test]
fn classe_trocada_reprova() {
    let r = contra_padrao(&Cena {
        janela_como_porta: true,
        ..Cena::default()
    });
    let janela = r
        .grupos
        .iter()
        .find(|g| g.nome == "janela")
        .expect("grupo janela");
    assert_eq!(janela.casados, 0);
    reprovado_com(&r, "janela");
}

#[test]
fn nivel_trocado_reprova() {
    let r = contra_padrao(&Cena {
        w2_pavimento: 1,
        ..Cena::default()
    });
    assert!(!r.reprovacoes().is_empty());
    assert!(
        r.erros_silenciosos
            .iter()
            .any(|e| e.motivo.starts_with("NivelDiferente")),
        "{:?}",
        r.erros_silenciosos
    );
}

#[test]
fn cota_de_nivel_2_mm_fora_reprova() {
    let r = contra_padrao(&Cena {
        cota_pavimento2: 3002.0,
        ..Cena::default()
    });
    assert!(!r.pavimentos_divergentes.is_empty());
    assert!(!r.reprovacoes().is_empty());
}

#[test]
fn guids_todos_diferentes_casa_por_posicao() {
    let r = contra_padrao(&Cena {
        guids_novos: true,
        ..Cena::default()
    });
    so_sem_dado_de_parede(&r);
    for g in &r.grupos {
        assert_eq!(g.casados, g.referencia, "{}", g.nome);
    }
}

#[test]
fn ordem_dos_registros_embaralhada_mesmo_resultado() {
    let referencia = ifc(&Cena::default());
    let teste = ifc(&Cena {
        w1: [0.0, 6.0],
        ..Cena::default()
    });
    let r1 = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    let r2 =
        comparar_textos(&com_registros_invertidos(&teste), &referencia, &[]).expect("comparar");
    assert_eq!(r1, r2);
}

#[test]
fn referencia_vazia_e_err() {
    let vazia = ifc(&Cena {
        vazio: true,
        ..Cena::default()
    });
    assert!(comparar_textos(&ifc(&Cena::default()), &vazia, &[]).is_err());
}

#[test]
fn eixo_invertido_e_igual() {
    let r = contra_padrao(&Cena {
        w1_invertida: true,
        ..Cena::default()
    });
    aprovado(&r);
    assert!(
        r.paredes.nas_dois >= 1,
        "a parede invertida precisa ser nativa nos dois lados"
    );
    for d in &r.paredes.diferencas {
        assert!(d.eixo < 0.01, "eixo de {}: {} mm", d.id, d.eixo);
    }
}

#[test]
fn eixo_z_do_site_inclinado_e_err() {
    let inclinado = ifc(&Cena {
        sitio_inclinado: true,
        ..Cena::default()
    });
    assert!(comparar_textos(&ifc(&Cena::default()), &inclinado, &[]).is_err());
}

/// `Elevation` lido como número próximo do esperado (o valor passa pela escala do arquivo).
fn perto(valor: Option<f64>, esperado: f64) -> bool {
    valor.is_some_and(|x| (x - esperado).abs() < 1e-6)
}

// ---- Vários IfcSite (item 1) ----

#[test]
fn varios_ifcsite_sobe_do_edificio_ate_o_sitio() {
    let sitio = Some((-60.6, [1_500_000.0, -800_000.0, 12_000.0]));
    let teste = ifc(&Cena {
        sitio,
        sitios_extras: 2,
        ..Cena::default()
    });
    let referencia = ifc(&Cena {
        sitio,
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    aprovado(&r);
    assert!(r.distribuicao.maximo < 0.01, "{}", r.distribuicao.maximo);
}

#[test]
fn varios_ifcsite_usa_o_agregado_pelo_projeto() {
    let sitio = Some((-60.6, [1_500_000.0, -800_000.0, 12_000.0]));
    let teste = ifc(&Cena {
        sitio,
        sitios_extras: 2,
        sitio_do_projeto: true,
        ..Cena::default()
    });
    let referencia = ifc(&Cena {
        sitio,
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    aprovado(&r);
}

#[test]
fn varios_ifcsite_sem_edificio_que_chegue_a_um_erra() {
    let teste = ifc(&Cena {
        sitios_extras: 1,
        sem_agregacao_do_edificio: true,
        ..Cena::default()
    });
    let erro = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect_err("erro esperado");
    assert!(erro.contains("IfcSite"), "{erro}");
}

// ---- Cadeia de placements (item 6) ----

#[test]
fn cadeia_de_60_niveis_termina_e_soma_a_cota() {
    let teste = ifc(&Cena {
        cadeia_pavimento0: 55,
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect("comparar");
    let terreo = r
        .pavimentos_tabela
        .iter()
        .find(|l| l.nome == "Terreo")
        .expect("pavimento Terreo");
    assert!(perto(terreo.cota_teste, 55.0), "{:?}", terreo.cota_teste);
    assert!(
        perto(terreo.cota_referencia, 0.0),
        "{:?}",
        terreo.cota_referencia
    );
}

#[test]
fn cadeia_de_70_niveis_da_erro() {
    let teste = ifc(&Cena {
        cadeia_pavimento0: 70,
        ..Cena::default()
    });
    let erro = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect_err("erro esperado");
    assert!(erro.contains("limite"), "{erro}");
}

// ---- Candidato por proximidade (item 2) ----

#[test]
fn elemento_sumido_nao_vira_erro_contra_o_vizinho() {
    let r = contra_padrao(&Cena {
        sem_w2: true,
        ..Cena::default()
    });
    assert_eq!(r.erros_silenciosos_total, 0, "{:?}", r.erros_silenciosos);
    assert_eq!(r.grupos[0].nao_casados.get("Ausente"), Some(&1));
}

#[test]
fn candidato_por_proximidade_a_mais_de_mil_mm_e_ausente() {
    let r = contra_padrao(&Cena {
        w2_guid_novo: true,
        w2_dx: 1500.0,
        ..Cena::default()
    });
    assert_eq!(r.erros_silenciosos_total, 0, "{:?}", r.erros_silenciosos);
    assert_eq!(r.grupos[0].nao_casados.get("Ausente"), Some(&1));
}

#[test]
fn candidato_por_proximidade_a_menos_de_mil_mm_e_centro_longe() {
    let r = contra_padrao(&Cena {
        w2_guid_novo: true,
        w2_dx: 60.0,
        ..Cena::default()
    });
    assert_eq!(r.grupos[0].nao_casados.get("CentroLonge"), Some(&1));
    let e = r
        .erros_silenciosos
        .iter()
        .find(|e| e.motivo.starts_with("CentroLonge"))
        .expect("erro de CentroLonge");
    assert!(
        e.motivo.starts_with("CentroLonge a 60.0 mm (x"),
        "{}",
        e.motivo
    );
}

#[test]
fn elemento_com_guid_de_outro_nao_casa_por_posicao() {
    let r = contra_padrao(&Cena {
        sem_w2: true,
        w1_guid_de_w2: true,
        ..Cena::default()
    });
    assert_eq!(r.grupos[0].casados, 1, "{:?}", r.grupos[0]);
}

// ---- Ausentes com lista (item 3) ----

#[test]
fn ausentes_listados_com_guid_da_referencia() {
    let r = contra_padrao(&Cena {
        sem_w2: true,
        ..Cena::default()
    });
    assert_eq!(r.ausentes_total, 1);
    assert!(
        r.ausentes
            .iter()
            .any(|(c, g, m)| *c == "parede" && *g == guid(11, false) && *m == "Ausente"),
        "{:?}",
        r.ausentes
    );
}

// ---- Lado que difere (item 4) ----

#[test]
fn envelope_diz_o_lado() {
    let r = contra_padrao(&Cena {
        w1: [6.0, 0.0],
        ..Cena::default()
    });
    let e = r
        .erros_silenciosos
        .iter()
        .find(|e| e.motivo.starts_with("envelope"))
        .expect("erro de envelope");
    assert!(
        e.motivo.starts_with("envelope de 6.0 mm (x "),
        "{}",
        e.motivo
    );
}

// ---- Cota e Elevation do pavimento (item 5) ----

#[test]
fn elevacao_divergente_nao_reprova_e_aparece_na_tabela() {
    let r = contra_padrao(&Cena {
        elevacao_pavimento2: Some(3010.0),
        ..Cena::default()
    });
    aprovado(&r);
    let p2 = r
        .pavimentos_tabela
        .iter()
        .find(|l| l.nome == "Pavimento 2")
        .expect("Pavimento 2");
    assert!(perto(p2.atributo_teste, 3010.0), "{:?}", p2.atributo_teste);
    assert!(
        perto(p2.atributo_referencia, 3000.0),
        "{:?}",
        p2.atributo_referencia
    );
    // A base é o Terreo (menor Elevation na referência), fora da conta: sobra o Pavimento 2, que diverge.
    assert_eq!(
        (r.atributos_elevacao.batem, r.atributos_elevacao.de),
        (0, 1)
    );
}

#[test]
fn atributo_igual_bate_em_todos() {
    let r = contra_padrao(&Cena::default());
    // Base: o Terreo, fora da conta. Sobra o Pavimento 2, que bate.
    assert_eq!(
        (r.atributos_elevacao.batem, r.atributos_elevacao.de),
        (1, 1)
    );
}

#[test]
fn elevacao_em_branco_fica_fora_da_conta() {
    let r = contra_padrao(&Cena {
        sem_elevacao_pavimento2: true,
        ..Cena::default()
    });
    aprovado(&r);
    // Sem `Elevation` no Pavimento 2, só a base tem os dois lados, e ela não entra na conta.
    assert_eq!(
        (r.atributos_elevacao.batem, r.atributos_elevacao.de),
        (0, 0)
    );
}

/// Placements de todos os pavimentos em 0 (sem cota para ordenar): a base não pode sair da ordem dos
/// pavimentos. Com a cota empatada, a ordem vem do nome ("Pavimento 2" antes de "Terreo"); a base
/// tem que ser o Terreo, pelo menor `Elevation` da referência.
#[test]
fn base_do_atributo_nao_depende_da_ordem_com_placement_zero() {
    let teste = Cena {
        cota_pavimento2: 0.0,
        elevacao_pavimento2: Some(3010.0),
        ..Cena::default()
    };
    let referencia = Cena {
        cota_pavimento2: 0.0,
        elevacao_pavimento2: Some(3000.0),
        ..Cena::default()
    };
    let r = comparar_textos(&ifc(&teste), &ifc(&referencia), &[]).expect("comparar");
    aprovado(&r);
    assert_eq!(
        (r.atributos_elevacao.batem, r.atributos_elevacao.de),
        (0, 1)
    );
    // Os mesmos registros em outra ordem dão o mesmo resultado.
    let invertido = comparar_textos(
        &com_registros_invertidos(&ifc(&teste)),
        &com_registros_invertidos(&ifc(&referencia)),
        &[],
    )
    .expect("comparar invertido");
    assert_eq!(
        (
            invertido.atributos_elevacao.batem,
            invertido.atributos_elevacao.de
        ),
        (0, 1)
    );
}

// ---- Paredes fora do nativo (item 7) ----

#[test]
fn parede_fora_do_nativo_aparece_por_motivo() {
    let r = contra_padrao(&Cena {
        parede_sem_placement: true,
        ..Cena::default()
    });
    assert!(
        r.paredes.pendentes_teste.values().sum::<usize>() >= 1,
        "{:?}",
        r.paredes.pendentes_teste
    );
    assert!(
        r.paredes.pendentes_referencia.is_empty(),
        "{:?}",
        r.paredes.pendentes_referencia
    );
}

// ---- Erros silenciosos por proporção e origem (item 8) ----

#[test]
fn fora_de_5_mm_separa_aproximados_dos_marcados() {
    let teste = ifc(&Cena {
        w1: [0.0, 6.0],
        ..Cena::default()
    });
    let referencia = ifc(&Cena::default());
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    let parede = &r.grupos[0];
    assert_eq!(
        (
            parede.fora_envelope,
            parede.fora_envelope_aproximados,
            parede.casados_aproximados
        ),
        (1, 0, 0)
    );
    let r = comparar_textos(&teste, &referencia, &[guid(10, false)]).expect("comparar");
    let parede = &r.grupos[0];
    assert_eq!(
        (
            parede.fora_envelope,
            parede.fora_envelope_aproximados,
            parede.casados_aproximados
        ),
        (1, 1, 1)
    );
    assert_eq!(r.erros_silenciosos_total, 0, "{:?}", r.erros_silenciosos);
}

// ---- Origem do erro silencioso pelo BodySource (item 9) ----

#[test]
fn erro_silencioso_vai_para_o_bodysource_do_teste() {
    let teste = ifc(&Cena {
        w1: [0.0, 6.0],
        fonte_w1: Some("Revit"),
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect("comparar");
    assert_eq!(r.erros_silenciosos_total, 1);
    assert_eq!(
        r.erros_silenciosos_por_fonte.get("Revit"),
        Some(&1),
        "{:?}",
        r.erros_silenciosos_por_fonte
    );
}

#[test]
fn erro_sem_bodysource_conta_como_sem_fonte() {
    let teste = ifc(&Cena {
        w1: [0.0, 6.0],
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect("comparar");
    assert_eq!(
        r.erros_silenciosos_por_fonte.get("sem fonte"),
        Some(&1),
        "{:?}",
        r.erros_silenciosos_por_fonte
    );
}

// ---- Pavimento com nome escapado ou sem nome (D1) ----

#[test]
fn terreo_com_escape_step_dos_dois_lados_aprova() {
    let escapado = "'T\\X2\\00E9\\X0\\rreo'";
    let teste = ifc(&Cena::default()).replace("'Terreo'", escapado);
    let referencia = ifc(&Cena::default()).replace("'Terreo'", escapado);
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    aprovado(&r);
}

#[test]
fn pavimento_sem_nome_aprova() {
    let teste = ifc(&Cena::default()).replace("'Terreo'", "$");
    let referencia = ifc(&Cena::default()).replace("'Terreo'", "$");
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    aprovado(&r);
}

// ---- Porta marcada fora do envelope (D2) ----

#[test]
fn porta_marcada_40_mm_fora_reprova() {
    let teste = ifc(&Cena {
        porta_dx: 40.0,
        ..Cena::default()
    });
    let referencia = ifc(&Cena::default());
    let r = comparar_textos(&teste, &referencia, &[guid(12, false)]).expect("comparar");
    let porta = r
        .grupos
        .iter()
        .find(|g| g.nome == "porta")
        .expect("grupo porta");
    assert_eq!(
        (porta.fora_envelope, porta.fora_envelope_aproximados),
        (1, 1)
    );
    reprovado_com(&r, "porta: 1 de 1 casados fora de 5 mm");
}

// ---- Paredes nativas sem par (D3) ----

#[test]
fn paredes_sem_nativa_pareada_ficam_sem_dado() {
    let r = contra_padrao(&Cena {
        guids_novos: true,
        ..Cena::default()
    });
    assert_eq!(r.paredes.nas_dois, 0);
    assert_eq!(r.paredes.so_teste, 3);
    assert_eq!(r.paredes.so_referencia, 3);
    so_sem_dado_de_parede(&r);
}

#[test]
fn guid_invalido_nao_pareia_parede_nativa() {
    // Nos dois lados, a parede W1 ganha um GlobalId inválido: começa com 'G', fora de 0 a 3. O
    // conversor dá a ela um Id pelo número do registro, igual nos dois lados, e ele não pode casar.
    let marca = format!("'{}'", guid(10, false));
    let invalido = format!("'G{:021}'", 10);
    let texto = ifc(&Cena::default());
    assert!(texto.contains(&marca), "a W1 não está no IFC de teste");
    let com_invalido = texto.replace(&marca, &invalido);
    let r = comparar_textos(&com_invalido, &com_invalido, &[]).expect("comparar");
    assert_eq!(r.paredes.nas_dois, 2);
    assert_eq!(r.paredes.so_teste, 1);
    assert_eq!(r.paredes.so_referencia, 1);
}

#[test]
fn guid_repetido_nao_pareia_parede_nativa() {
    // No teste, a W1 leva o GlobalId da W2: os dois ficam repetidos e nenhum dos dois é único. A
    // referência é o IFC padrão. O Id da W2 da referência não pode casar com a W1 do teste.
    let marca = format!("'{}'", guid(10, false));
    let texto = ifc(&Cena::default());
    assert!(texto.contains(&marca), "a W1 não está no IFC de teste");
    let repetido = texto.replace(&marca, &format!("'{}'", guid(11, false)));
    let r = comparar_textos(&repetido, &texto, &[]).expect("comparar");
    assert_eq!(r.paredes.nas_dois, 1);
    assert_eq!(r.paredes.so_teste, 2);
    assert_eq!(r.paredes.so_referencia, 2);
}

// ---- Elemento a mais no teste vira aviso (D4) ----

#[test]
fn elemento_a_mais_no_teste_vira_aviso_e_nao_reprova() {
    let teste = ifc(&Cena::default());
    let referencia = ifc(&Cena {
        sem_laje1: true,
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    assert!(r.reprovacoes().is_empty(), "{:?}", r.reprovacoes());
    assert_eq!(
        r.avisos,
        vec!["laje: 1 no teste sem par na referência".to_string()]
    );
}

/// Parede é diferente das outras classes: a mais conta como erro na medida "mesmo espaço".
#[test]
fn parede_a_mais_no_teste_vira_aviso_e_reprova() {
    let teste = ifc(&Cena::default());
    let referencia = ifc(&Cena {
        sem_w2: true,
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    assert_eq!(
        r.avisos,
        vec!["parede: 1 no teste sem par na referência".to_string()]
    );
    assert_eq!(
        r.reprovacoes(),
        vec![
            "parede: 2 de 3 no mesmo espaço (66.7%), abaixo de 95%; 1 a mais no teste".to_string()
        ]
    );
}

// ---- Medidas de parede nativa e classe sem dado (D7) ----

#[test]
fn parede_nativa_com_eixo_6_mm_fora_conta_uma() {
    let r = contra_padrao(&Cena {
        w1: [0.0, 6.0],
        ..Cena::default()
    });
    assert_eq!(r.paredes.fora_de_tolerancia, 1);
    reprovado_com(
        &r,
        "parede(s) nativa(s) com eixo ou comprimento acima da tolerância",
    );
}

#[test]
fn parede_nativa_com_comprimento_6_mm_a_mais_conta_uma() {
    let r = contra_padrao(&Cena {
        w1_comprimento: 6.0,
        ..Cena::default()
    });
    assert_eq!(r.paredes.fora_de_tolerancia, 1);
    reprovado_com(
        &r,
        "parede(s) nativa(s) com eixo ou comprimento acima da tolerância",
    );
}

#[test]
fn classe_sem_nenhum_elemento_na_referencia_da_sem_dado() {
    let teste = ifc(&Cena::default());
    let referencia = ifc(&Cena {
        janela_como_porta: true,
        ..Cena::default()
    });
    let r = comparar_textos(&teste, &referencia, &[]).expect("comparar");
    reprovado_com(
        &r,
        "janela: sem dado, a referência não tem nenhum elemento medido desta classe",
    );
}

// ---- Sem forma, dois IfcSite e paredes nativas sem dado (D3, D7) ----

/// Reprovado só porque as paredes nativas não têm dado (D3): o resto da comparação bate.
fn so_sem_dado_de_parede(r: &Resultado) {
    let m = r.reprovacoes();
    assert!(
        !m.is_empty() && m.iter().all(|x| x.contains("paredes nativas: sem dado")),
        "esperado só o motivo de paredes sem dado, veio {m:?}"
    );
}

/// O IFC com a `Representation` da parede de `guid` tirada (o campo 6 vira `$`).
fn sem_representacao(texto: &str, guid: &str) -> String {
    let marca = format!("IFCWALL('{guid}',");
    let linhas: Vec<String> = texto
        .lines()
        .map(|l| {
            if !l.contains(&marca) {
                return l.to_string();
            }
            let mut campos: Vec<&str> = l.split(',').collect();
            if let Some(campo) = campos.get_mut(6) {
                *campo = "$";
            }
            campos.join(",")
        })
        .collect();
    linhas.join("\n") + "\n"
}

#[test]
fn parede_sem_representation_vai_para_ausentes_como_sem_forma() {
    let teste = sem_representacao(&ifc(&Cena::default()), &guid(10, false));
    let r = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect("comparar");
    let parede = r
        .grupos
        .iter()
        .find(|g| g.nome == "parede")
        .expect("grupo parede");
    assert_eq!(
        parede.nao_casados.get("SemForma"),
        Some(&1),
        "{:?}",
        parede.nao_casados
    );
    assert_eq!(r.ausentes_total, 1);
    assert!(
        r.ausentes
            .iter()
            .any(|(c, g, m)| *c == "parede" && *g == guid(10, false) && *m == "SemForma"),
        "{:?}",
        r.ausentes
    );
}

/// O IFC com um segundo `IfcSite`, solto (o projeto não o agrega), e um `IfcBuilding` só dele.
fn com_segundo_sitio_com_edificio(texto: &str) -> String {
    let extra = format!(
        "#9001=IFCCARTESIANPOINT((0.,0.,0.));\n\
#9002=IFCAXIS2PLACEMENT3D(#9001,$,$);\n\
#9003=IFCLOCALPLACEMENT($,#9002);\n\
#9004=IFCSITE('{}',$,'Terreno 2',$,$,#9003,$,$,.ELEMENT.,$,$,$,$,$);\n\
#9005=IFCLOCALPLACEMENT(#9003,#9002);\n\
#9006=IFCBUILDING('{}',$,'Edificio 2',$,$,#9005,$,$,.ELEMENT.,$,$,$);\n\
#9007=IFCRELAGGREGATES('{}',$,$,$,#9004,(#9006));\n",
        guid(970, false),
        guid(971, false),
        guid(972, false)
    );
    texto.replacen("ENDSEC;\nEND-ISO", &format!("{extra}ENDSEC;\nEND-ISO"), 1)
}

#[test]
fn dois_ifcsite_sem_agregacao_do_projeto_erram() {
    let teste = com_segundo_sitio_com_edificio(&ifc(&Cena::default()));
    let erro = comparar_textos(&teste, &ifc(&Cena::default()), &[]).expect_err("erro esperado");
    assert!(erro.contains("IfcSite"), "{erro}");
}
