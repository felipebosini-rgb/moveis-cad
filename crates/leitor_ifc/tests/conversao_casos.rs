//! Casos da conversão com arquivos pequenos gerados aqui (texto STEP): unidades, placements
//! encadeados e rotacionados, recusas por motivo, aplicação no projeto, limites, coordenadas
//! fora do modelo, deslocamento e a proteção contra panic da conversão.

mod comum;

use comum::opcoes;
use leitor_ifc::interno_para_testes::converter_com_panic;
use leitor_ifc::{Conversao, Erro, MotivoReferencia, OpcoesConversao, converter_bytes};
use modelo::{Projeto, TipoAbertura};

/// Unidade de comprimento do arquivo de teste. As medidas da fixture são sempre em mm e viram a
/// unidade do arquivo na escrita.
#[derive(Clone, Copy)]
enum Unidade {
    Milimetro,
    Metro,
    Pe,
}

/// Corpo da parede: o que muda entre os casos de recusa.
#[derive(Clone, Copy)]
enum Corpo {
    /// Retângulo vertical: a parede nativa padrão.
    Retangulo,
    /// Extrusão horizontal (inclinada em relação ao piso).
    ExtrusaoHorizontal,
    /// Perfil em L (não retangular).
    PerfilL,
    /// Recorte booleano (`IfcBooleanClippingResult`).
    Recorte,
}

struct Fixture {
    unidade: Unidade,
    /// Origem do pavimento (mm) e ângulo do eixo X do pavimento (rad).
    pavimento: ([f64; 3], f64),
    /// Origem da parede no pavimento (mm), ângulo do eixo local (rad).
    origem: [f64; 3],
    angulo: f64,
    comprimento: f64,
    espessura: f64,
    altura: f64,
    corpo: Corpo,
    /// Profundidade extra de placement (cadeias mais longas), para o teste de limite.
    placement_extra: bool,
    /// Um vão extrudado ao longo da espessura da parede (800 x 1000 mm, centro em s = 1500 e
    /// z = 1200 mm), como o Revit grava as aberturas.
    vao_horizontal: bool,
}

impl Fixture {
    fn padrao(unidade: Unidade) -> Self {
        Self {
            unidade,
            pavimento: ([0.0, 0.0, 0.0], 0.0),
            origem: [0.0, 0.0, 0.0],
            angulo: 0.0,
            comprimento: 3000.0,
            espessura: 200.0,
            altura: 2700.0,
            corpo: Corpo::Retangulo,
            placement_extra: false,
            vao_horizontal: false,
        }
    }

    /// Texto STEP (IFC4) com um pavimento em nível 0 e uma parede.
    fn ifc(&self) -> String {
        let fator = match self.unidade {
            Unidade::Milimetro => 1.0,
            Unidade::Metro => 1.0 / 1000.0,
            Unidade::Pe => 1.0 / 304.8,
        };
        let m = |v: f64| format!("{:.10}", v * fator);
        let unidades = match self.unidade {
            Unidade::Milimetro => "#20=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n".to_string(),
            Unidade::Metro => "#20=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n".to_string(),
            Unidade::Pe => "#21=IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0);\n\
#22=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
#23=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.3048),#22);\n\
#20=IFCCONVERSIONBASEDUNIT(#21,.LENGTHUNIT.,'FOOT',#23);\n"
                .to_string(),
        };
        let (p, a_p) = self.pavimento;
        let (o, a) = (self.origem, self.angulo);
        let perfil_retangular = |dir: u32| {
            format!(
                "#60=IFCRECTANGLEPROFILEDEF(.AREA.,$,#61,{},{});\n\
#61=IFCAXIS2PLACEMENT2D(#62,$);\n#62=IFCCARTESIANPOINT((0.,0.));\n\
#63=IFCEXTRUDEDAREASOLID(#60,#5,#{dir},{});\n",
                m(self.comprimento),
                m(self.espessura),
                m(self.altura)
            )
        };
        let (corpo_parede, item) = match self.corpo {
            Corpo::Retangulo => (perfil_retangular(40), 63),
            Corpo::ExtrusaoHorizontal => (perfil_retangular(41), 63),
            Corpo::Recorte => (
                format!(
                    "{}#64=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#63,#63);\n",
                    perfil_retangular(40)
                ),
                64,
            ),
            Corpo::PerfilL => {
                let (c, e) = (self.comprimento, self.espessura);
                let pts = [(0.0, 0.0), (c, 0.0), (c, e), (e, e), (e, c), (0.0, c)];
                let mut texto = String::new();
                let mut ids = Vec::new();
                for (i, (x, y)) in pts.iter().enumerate() {
                    let id = 70 + i;
                    texto.push_str(&format!(
                        "#{id}=IFCCARTESIANPOINT(({},{}));\n",
                        m(*x),
                        m(*y)
                    ));
                    ids.push(format!("#{id}"));
                }
                texto.push_str(&format!(
                    "#77=IFCPOLYLINE(({}));\n#78=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#77);\n\
#63=IFCEXTRUDEDAREASOLID(#78,#5,#40,{});\n",
                    ids.join(","),
                    m(self.altura)
                ));
                (texto, 63)
            }
        };
        // Vão horizontal: o perfil fica no plano da parede e a extrusão segue a normal (eixo Z
        // local do vão = normal da parede; Y local = -Z do mundo).
        let vao = if self.vao_horizontal {
            // A origem do vão está na face de -100 mm da parede (espessura 200): a extrusão de 600 mm
            // atravessa a parede inteira. Com a origem no meio (y = 0), seria um recesso.
            "#70=IFCCARTESIANPOINT((0.,-100.,1200.));\n#71=IFCDIRECTION((0.,1.,0.));\n#72=IFCDIRECTION((1.,0.,0.));\n\
#73=IFCAXIS2PLACEMENT3D(#70,#71,#72);\n#74=IFCLOCALPLACEMENT(#38,#73);\n\
#75=IFCRECTANGLEPROFILEDEF(.AREA.,$,#61,800.,1000.);\n\
#76=IFCEXTRUDEDAREASOLID(#75,#5,#40,600.);\n\
#77=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#76));\n#78=IFCPRODUCTDEFINITIONSHAPE($,$,(#77));\n\
#79=IFCOPENINGELEMENT('2kTvXnbbzCWw8lcMd1dR4o',$,'V',$,$,#74,#78,$,.OPENING.);\n\
#80=IFCRELVOIDSELEMENT('3kTvXnbbzCWw8lcMd1dR4o',$,$,$,#90,#79);\n".to_string()
        } else {
            String::new()
        };
        // Com `placement_extra`, a parede fica um degrau abaixo na cadeia (#39 -> #38 -> #33).
        let (degrau, pl_parede) = if self.placement_extra {
            (
                "#39=IFCLOCALPLACEMENT(#38,#94);\n#94=IFCAXIS2PLACEMENT3D(#95,$,$);\n#95=IFCCARTESIANPOINT((0.,0.,0.));\n".to_string(),
                39,
            )
        } else {
            (String::new(), 38)
        };
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('teste.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'p',$,$,$,$,(#3),#2);\n\
#2=IFCUNITASSIGNMENT((#20));\n\
{unidades}\
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,$);\n\
#5=IFCAXIS2PLACEMENT3D(#6,$,$);\n#6=IFCCARTESIANPOINT((0.,0.,0.));\n\
#40=IFCDIRECTION((0.,0.,1.));\n#41=IFCDIRECTION((0.,1.,0.));\n\
#30=IFCCARTESIANPOINT(({},{},{}));\n#31=IFCDIRECTION(({},{},0.));\n\
#32=IFCAXIS2PLACEMENT3D(#30,$,#31);\n#33=IFCLOCALPLACEMENT($,#32);\n\
#34=IFCBUILDINGSTOREY('1xS3BCk291UvhgP2dvNMKI',$,'Térreo',$,$,#33,$,$,.ELEMENT.,0.);\n\
#35=IFCCARTESIANPOINT(({},{},{}));\n#36=IFCDIRECTION(({},{},0.));\n\
#37=IFCAXIS2PLACEMENT3D(#35,$,#36);\n#38=IFCLOCALPLACEMENT(#33,#37);\n\
{degrau}\
{corpo_parede}\
#50=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#{item}));\n\
#51=IFCPRODUCTDEFINITIONSHAPE($,$,(#50));\n\
#90=IFCWALLSTANDARDCASE('2O2Fr$t4X7Zf8NOew3FLTF',$,'Parede',$,$,#{pl_parede},#51,$,$);\n\
#91=IFCRELCONTAINEDINSPATIALSTRUCTURE('1OnF7j$Fj2cP4Xy3mK4kIj',$,$,$,(#90),#34);\n\
{vao}\
ENDSEC;\nEND-ISO-10303-21;\n",
            m(p[0]),
            m(p[1]),
            m(p[2]),
            a_p.cos(),
            a_p.sin(),
            m(o[0]),
            m(o[1]),
            m(o[2]),
            a.cos(),
            a.sin(),
            vao = vao,
        )
    }
}

fn converter_texto(texto: String, oc: &OpcoesConversao) -> Conversao {
    converter_bytes(texto.into_bytes(), &opcoes(false), oc).expect("converter o arquivo de teste")
}

fn opcoes_conversao() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.1
}

/// O motivo de não ser nativo: o da lista de pendentes, ou o que sai no aviso IR020 quando o
/// elemento não tem malha de referência (o aviso carrega o motivo no texto).
fn motivo_ou_aviso(c: &Conversao, motivo: &MotivoReferencia) -> bool {
    motivos(c).contains(motivo)
        || c.avisos
            .iter()
            .any(|a| a.codigo == "IR020" && a.texto.contains(&motivo.to_string()))
}

fn motivos(c: &Conversao) -> Vec<MotivoReferencia> {
    c.pendentes_de_referencia
        .iter()
        .map(|p| p.motivo.clone())
        .collect()
}

#[test]
fn unidades_metro_milimetro_e_pe_dao_as_mesmas_medidas_em_mm() {
    let mut saidas = Vec::new();
    for unidade in [Unidade::Milimetro, Unidade::Metro, Unidade::Pe] {
        let c = converter_texto(Fixture::padrao(unidade).ifc(), &opcoes_conversao());
        assert_eq!(c.paredes.len(), 1, "parede nativa");
        saidas.push(c);
    }
    let base = &saidas[0];
    for c in &saidas[1..] {
        let (a, b) = (&base.paredes[0].1, &c.paredes[0].1);
        assert!(
            perto(a.inicio.x, b.inicio.x) && perto(a.inicio.y, b.inicio.y),
            "início"
        );
        assert!(perto(a.fim.x, b.fim.x) && perto(a.fim.y, b.fim.y), "fim");
        assert!(perto(a.espessura, b.espessura), "espessura");
        assert!(perto(a.altura, b.altura), "altura");
    }
    let p = &base.paredes[0].1;
    assert!(perto(p.fim.x - p.inicio.x, 3000.0), "comprimento em mm");
    assert!(perto(p.espessura, 200.0));
    assert!(perto(p.altura, 2700.0));
    assert_eq!(saidas[1].relatorio.unidade, "METRE");
}

#[test]
fn placements_encadeados_e_rotacionados_30_graus() {
    let ang = 30f64.to_radians();
    let mut f = Fixture::padrao(Unidade::Milimetro);
    f.pavimento = ([1000.0, 2000.0, 0.0], ang);
    f.comprimento = 4000.0;
    let c = converter_texto(f.ifc(), &opcoes_conversao());
    assert_eq!(c.paredes.len(), 1);
    let p = &c.paredes[0].1;
    // Eixo da parede em pé no pavimento (origem (1000, 2000), girado 30°): de -2000 a +2000 ao
    // longo do eixo girado.
    let esperado_inicio = (1000.0 - 2000.0 * ang.cos(), 2000.0 - 2000.0 * ang.sin());
    let esperado_fim = (1000.0 + 2000.0 * ang.cos(), 2000.0 + 2000.0 * ang.sin());
    assert!(
        perto(p.inicio.x, esperado_inicio.0) && perto(p.inicio.y, esperado_inicio.1),
        "{:?}",
        p.inicio
    );
    assert!(
        perto(p.fim.x, esperado_fim.0) && perto(p.fim.y, esperado_fim.1),
        "{:?}",
        p.fim
    );
    assert!(perto(p.espessura, 200.0));
}

#[test]
fn recusas_por_motivo_sem_parede_nativa() {
    let casos: [(&str, Fixture, MotivoReferencia); 4] = [
        (
            "extrusão horizontal",
            Fixture {
                corpo: Corpo::ExtrusaoHorizontal,
                ..Fixture::padrao(Unidade::Milimetro)
            },
            MotivoReferencia::ExtrusaoInclinada,
        ),
        (
            "perfil em L",
            Fixture {
                corpo: Corpo::PerfilL,
                ..Fixture::padrao(Unidade::Milimetro)
            },
            MotivoReferencia::PerfilNaoRetangular,
        ),
        (
            "recorte booleano",
            Fixture {
                corpo: Corpo::Recorte,
                ..Fixture::padrao(Unidade::Milimetro)
            },
            MotivoReferencia::ItemBooleano,
        ),
        (
            "base fora do piso",
            Fixture {
                origem: [0.0, 0.0, 500.0],
                ..Fixture::padrao(Unidade::Milimetro)
            },
            MotivoReferencia::BaseForaDoPisoDoNivel,
        ),
    ];
    for (nome, f, esperado) in casos {
        let c = converter_texto(f.ifc(), &opcoes_conversao());
        assert!(c.paredes.is_empty(), "{nome}: não deveria virar nativa");
        assert!(
            motivo_ou_aviso(&c, &esperado),
            "{nome}: motivos {:?}",
            motivos(&c)
        );
        let n = c
            .relatorio
            .contagens
            .get("IFCWALLSTANDARDCASE")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            n.lidos,
            n.nativos + n.para_referencia + n.ignorados,
            "{nome}"
        );
        // Sem malha de referência, o elemento sai como ignorado com o motivo no aviso IR020.
        assert_eq!(n.para_referencia + n.ignorados, 1, "{nome}");
    }
}

#[test]
fn vao_com_extrusao_ao_longo_da_espessura_vira_abertura_nativa() {
    let f = Fixture {
        vao_horizontal: true,
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let c = converter_texto(f.ifc(), &opcoes_conversao());
    assert_eq!(c.paredes.len(), 1);
    assert_eq!(c.aberturas.len(), 1, "motivos {:?}", motivos(&c));
    let a = &c.aberturas[0].1;
    assert_eq!(a.tipo, TipoAbertura::Vao);
    assert!(perto(a.posicao, 1100.0), "posição {}", a.posicao);
    assert!(perto(a.largura, 800.0), "largura {}", a.largura);
    assert!(perto(a.altura, 1000.0), "altura {}", a.altura);
    assert!(perto(a.peitoril, 700.0), "peitoril {}", a.peitoril);
}

#[test]
fn coordenada_acima_do_limite_e_recusada() {
    let f = Fixture {
        origem: [2.0e9, 0.0, 0.0],
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let c = converter_texto(f.ifc(), &opcoes_conversao());
    assert!(c.paredes.is_empty());
    assert!(
        motivo_ou_aviso(&c, &MotivoReferencia::CoordenadaForaDoLimite),
        "{:?}",
        motivos(&c)
    );
}

#[test]
fn vao_que_nao_atravessa_a_parede_vai_para_referencia() {
    // A mesma fixture, com a origem do vão no meio da parede: o vão vai só até a face de fora.
    let f = Fixture {
        vao_horizontal: true,
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let meio = f.ifc().replace(
        "#70=IFCCARTESIANPOINT((0.,-100.,1200.));",
        "#70=IFCCARTESIANPOINT((0.,0.,1200.));",
    );
    let c = converter_texto(meio, &opcoes_conversao());
    assert!(c.aberturas.is_empty(), "recesso não vira abertura passante");
    assert!(
        motivo_ou_aviso(&c, &MotivoReferencia::VaoNaoAtravessa),
        "{:?}",
        motivos(&c)
    );
    // A parede ficou nativa com um vão de referência: ela vai inteira para referência (I1).
    assert!(
        c.paredes.is_empty(),
        "parede com vão não nativo sai da nativa"
    );
    assert!(motivos(&c).contains(&MotivoReferencia::VaoNaoNativoNaParede));
}

#[test]
fn deslocamento_leva_o_projeto_para_perto_da_origem() {
    // Pavimento georreferenciado (a 1,5 km e 2 km da origem, como um site); a parede é local.
    let f = Fixture {
        pavimento: ([1_500_000.0, 2_000_000.0, 0.0], 0.0),
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let c = converter_texto(f.ifc(), &opcoes_conversao());
    assert_eq!(c.paredes.len(), 1);
    assert_eq!(c.relatorio.deslocamento_mm, (1_500_000.0, 2_000_000.0));
    assert_eq!(c.relatorio.origem_do_deslocamento, "IfcBuildingStorey");
    let p = &c.paredes[0].1;
    assert!(
        perto(p.inicio.x, -1500.0) && perto(p.inicio.y, 0.0),
        "{:?}",
        p.inicio
    );
    assert!(perto(p.fim.x, 1500.0) && perto(p.fim.y, 0.0), "{:?}", p.fim);
}

#[test]
fn obra_longe_da_origem_sem_pavimento_no_zero_nao_desloca() {
    // Pavimento na origem e a parede a 1,5 km: a origem do arquivo não pede deslocamento, e a
    // coordenada (abaixo de 1e9 mm) segue como está.
    let f = Fixture {
        origem: [1_500_000.0, 2_000_000.0, 0.0],
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let c = converter_texto(f.ifc(), &opcoes_conversao());
    assert_eq!(c.paredes.len(), 1);
    assert_eq!(c.relatorio.deslocamento_mm, (0.0, 0.0));
}

#[test]
fn zero_vertical_e_o_pavimento_do_edificio() {
    // Pavimento a 3 m de altura no mundo: a cota vira zero, e a parede sai na cota 0.
    let f = Fixture {
        pavimento: ([0.0, 0.0, 3000.0], 0.0),
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let c = converter_texto(f.ifc(), &opcoes_conversao());
    assert_eq!(c.relatorio.zero_vertical_mm, 3000.0);
    assert_eq!(c.niveis.len(), 1);
    assert!(
        perto(c.niveis[0].1.elevacao, 0.0),
        "{}",
        c.niveis[0].1.elevacao
    );
    assert_eq!(c.paredes.len(), 1);
}

#[test]
fn aplicar_duas_vezes_cria_ids_novos_com_aviso_e_projeto_valido() {
    let c = converter_texto(
        Fixture::padrao(Unidade::Milimetro).ifc(),
        &opcoes_conversao(),
    );
    let mut projeto = Projeto::novo("teste");
    let primeira = projeto
        .transacao("aplicar", |tx| comum::aplicar_em_memoria(&c, tx))
        .expect("primeira aplicação")
        .0;
    assert_eq!(primeira.paredes, 1);
    assert!(primeira.avisos.iter().all(|a| a.codigo != "IR012"));
    let segunda = projeto
        .transacao("aplicar", |tx| comum::aplicar_em_memoria(&c, tx))
        .expect("segunda aplicação")
        .0;
    assert_eq!(segunda.paredes, 1);
    assert!(segunda.reatribuidos >= 1, "Ids já existentes viram novos");
    assert!(
        segunda.avisos.iter().any(|a| a.codigo == "IR012"),
        "aviso IR012"
    );
    assert_eq!(projeto.paredes().iter().count(), 2);
    projeto.validar().expect("projeto válido");
}

#[test]
fn converter_sem_geometria_da_o_mesmo_resultado() {
    let texto = Fixture::padrao(Unidade::Milimetro).ifc().into_bytes();
    let com = converter_bytes(texto.clone(), &comum::opcoes(true), &opcoes_conversao())
        .expect("com geometria");
    let sem = converter_bytes(texto, &opcoes(false), &opcoes_conversao()).expect("sem geometria");
    assert_eq!(format!("{:?}", com.paredes), format!("{:?}", sem.paredes));
    assert_eq!(
        format!("{:?}", com.pendentes_de_referencia),
        format!("{:?}", sem.pendentes_de_referencia)
    );
}

#[test]
fn limite_de_aberturas_por_parede_gera_aviso_ir014() {
    let (ifc, _, _, _) = comum::exportar_exemplo(0);
    let completo =
        converter_bytes(ifc.clone(), &opcoes(false), &opcoes_conversao()).expect("converter");
    let limitado = converter_bytes(
        ifc,
        &opcoes(false),
        &OpcoesConversao {
            aberturas_maximas_por_parede: 1,
            ..opcoes_conversao()
        },
    )
    .expect("converter com limite");
    assert!(limitado.aberturas.len() < completo.aberturas.len());
    assert!(
        limitado.avisos.iter().any(|a| a.codigo == "IR014"),
        "aviso IR014"
    );
}

#[test]
fn limite_de_profundidade_de_placement_recusa_a_cadeia() {
    let f = Fixture {
        placement_extra: true,
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let c = converter_texto(
        f.ifc(),
        &OpcoesConversao {
            profundidade_maxima_placement: 1,
            ..opcoes_conversao()
        },
    );
    assert!(c.paredes.is_empty());
    assert!(
        motivos(&c).contains(&MotivoReferencia::PlacementProfundo),
        "{:?}",
        motivos(&c)
    );
}

#[test]
fn panic_na_conversao_vira_danificado_com_o_texto_guardado() {
    let erro = converter_com_panic("falha de teste na conversão").unwrap_err();
    assert!(matches!(erro, Erro::Danificado { .. }), "{erro:?}");
    let detalhe = erro.detalhe_tecnico().expect("detalhe técnico");
    assert!(detalhe.contains("falha de teste na conversão"), "{detalhe}");
    assert!(detalhe.contains("conversão"), "{detalhe}");
    assert!(
        !erro.to_string().contains("falha de teste"),
        "a tela não recebe o texto técnico"
    );
}

#[test]
fn parede_rebaixada_leva_o_id_do_globalid_sem_ir004() {
    // A parede com vão de recesso vai para referência (IR018). O GlobalId dela volta a ficar livre,
    // então a referência ganha o Id do GlobalId, sem o IR004 de "GlobalId repetido".
    let f = Fixture {
        vao_horizontal: true,
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let meio = f.ifc().replace(
        "#70=IFCCARTESIANPOINT((0.,-100.,1200.));",
        "#70=IFCCARTESIANPOINT((0.,0.,1200.));",
    );
    let guid = "2O2Fr$t4X7Zf8NOew3FLTF";
    assert!(meio.contains(guid), "a fixture tem a parede");
    let c = converter_texto(meio, &opcoes_conversao());
    let parede = c
        .referencias
        .iter()
        .find(|r| r.global_id == guid)
        .expect("a parede rebaixada é referência");
    assert_eq!(
        *parede.id.uuid().as_bytes(),
        ifc::bytes_do_guid(guid).expect("GlobalId válido"),
        "o Id da referência é o UUID do GlobalId"
    );
    assert!(
        !c.avisos.iter().any(|a| a.codigo == "IR004"),
        "nenhum GlobalId repetido: {:?}",
        c.avisos
            .iter()
            .filter(|a| a.codigo == "IR004")
            .map(|a| a.global_id.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn parede_com_mais_de_256_aberturas_avisa_os_furos_que_faltam() {
    // 300 vãos: a malha da parede sai com o corpo cheio (sem os furos). O aviso diz isso, e nenhuma
    // abertura diz que o furo está na malha.
    let c = converter_bytes(
        comum::parede_com_aberturas(300),
        &opcoes(false),
        &opcoes_conversao(),
    )
    .expect("converter");
    let parede = "1kTvXnbbzCWw8lcMd1dR4o";
    assert!(
        c.avisos
            .iter()
            .any(|a| a.codigo == "IR022" && a.global_id.as_deref() == Some(parede)),
        "IR022 na parede"
    );
    assert!(
        c.avisos
            .iter()
            .any(|a| a.codigo == "IR022" && a.texto.contains("saíram da malha sem os vazios")),
        "o aviso da etapa 0 (malha sem os vazios) foi repassado"
    );
    assert!(
        !c.avisos
            .iter()
            .any(|a| a.codigo == "IR020" && a.texto.contains("o furo fica na malha")),
        "nenhuma abertura diz que o furo está na malha da parede"
    );
    let sem_furo = c
        .avisos
        .iter()
        .filter(|a| a.codigo == "IR020" && a.texto.contains("mais aberturas que a malha aplica"))
        .count();
    assert_eq!(sem_furo, 300, "cada abertura diz a causa certa");
}

#[test]
fn sem_aplicar_os_furos_o_vao_fica_de_fora_com_aviso_proprio() {
    // Com `aplicar_vazios = false`, a parede não tem furo, e a abertura não vira caixa sólida de
    // referência: sai ignorada, com o aviso de que os furos não foram aplicados.
    let f = Fixture {
        vao_horizontal: true,
        ..Fixture::padrao(Unidade::Milimetro)
    };
    let meio = f.ifc().replace(
        "#70=IFCCARTESIANPOINT((0.,-100.,1200.));",
        "#70=IFCCARTESIANPOINT((0.,0.,1200.));",
    );
    let mut oc = opcoes_conversao();
    oc.geometria.aplicar_vazios = false;
    let c = converter_texto(meio, &oc);
    assert!(
        c.referencias
            .iter()
            .all(|r| r.tipo_ifc != "IFCOPENINGELEMENT"),
        "nenhuma abertura vira referência"
    );
    assert!(
        c.avisos
            .iter()
            .any(|a| a.codigo == "IR020" && a.texto.contains("os furos não foram aplicados")),
        "aviso próprio: {:?}",
        c.avisos
    );
    assert!(
        !c.avisos
            .iter()
            .any(|a| a.texto.contains("o furo fica na malha")),
        "sem o texto do furo na malha"
    );
}

#[test]
fn pilar_viga_e_laje_fazem_ida_e_volta_pelo_ifc() {
    use ifc::{NOME_DO_IFC, exportar};
    use modelo::{Fase, Laje, Nivel, PerfilPilar, Pilar, PontoPlanta, Projeto, Viga};

    let mut projeto = Projeto::novo("Estruturais");
    let ((nivel_id, p1_id, p2_id, v1_id, l1_id), _) = projeto
        .transacao("estruturais", |tx| {
            let nivel_id = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let p1_id = tx.inserir(Pilar {
                nome: "P1".to_owned(),
                nivel: nivel_id,
                ambiente: None,
                material: None,
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(1000.0, 2000.0),
                    largura: 200.0,
                    profundidade: 400.0,
                    angulo_graus: 30.0,
                },
                altura: 3000.0,
                elevacao_base: 0.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let p2_id = tx.inserir(Pilar {
                nome: "P2".to_owned(),
                nivel: nivel_id,
                ambiente: None,
                material: None,
                perfil: PerfilPilar::Circular {
                    centro: PontoPlanta::novo(5000.0, 2000.0),
                    raio: 150.0,
                },
                altura: 3000.0,
                elevacao_base: 0.0,
                fase: Fase::Construir,
                etiquetas: Vec::new(),
            });
            let v1_id = tx.inserir(Viga {
                nome: "V1".to_owned(),
                nivel: nivel_id,
                ambiente: None,
                material: None,
                inicio: PontoPlanta::novo(1000.0, 2000.0),
                fim: PontoPlanta::novo(5000.0, 2000.0),
                largura: 200.0,
                altura: 500.0,
                elevacao_base: 2500.0,
                fase: Fase::Construir,
                etiquetas: Vec::new(),
            });
            let l1_id = tx.inserir(Laje {
                nome: "L1".to_owned(),
                nivel: nivel_id,
                ambiente: None,
                material: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(6000.0, 0.0),
                    PontoPlanta::novo(6000.0, 4000.0),
                    PontoPlanta::novo(0.0, 4000.0),
                ],
                aberturas: vec![vec![
                    PontoPlanta::novo(2000.0, 1000.0),
                    PontoPlanta::novo(3000.0, 1000.0),
                    PontoPlanta::novo(3000.0, 2000.0),
                    PontoPlanta::novo(2000.0, 2000.0),
                ]],
                elevacao_topo: 3000.0,
                espessura: 150.0,
                fase: Fase::Demolir,
                etiquetas: Vec::new(),
            });
            Ok((nivel_id, p1_id, p2_id, v1_id, l1_id))
        })
        .unwrap();

    let perfil = ifc::perfis_de_fabrica().into_iter().next().unwrap();
    let exp = exportar(&projeto, &perfil, 1_700_000_000).unwrap();
    let ifc_bytes = exp.arquivos.get(NOME_DO_IFC).unwrap().clone();

    let conv = leitor_ifc::converter_bytes(ifc_bytes, &opcoes(false), &opcoes_conversao()).unwrap();
    assert!(
        conv.pendentes_de_referencia.is_empty(),
        "{:?}",
        conv.pendentes_de_referencia
    );
    assert_eq!(conv.pilares.len(), 2);
    assert_eq!(conv.vigas.len(), 1);
    assert_eq!(conv.lajes.len(), 1);

    let (_, p1) = conv.pilares.iter().find(|(id, _)| *id == p1_id).unwrap();
    assert_eq!(p1.nivel, nivel_id);
    assert_eq!(p1.fase, Fase::Existente);
    assert!((p1.altura - 3000.0).abs() < 0.1);
    match p1.perfil {
        PerfilPilar::Retangular {
            centro,
            largura,
            profundidade,
            angulo_graus,
        } => {
            assert!((centro.x - 1000.0).abs() < 0.1);
            assert!((centro.y - 2000.0).abs() < 0.1);
            assert!((largura - 200.0).abs() < 0.1);
            assert!((profundidade - 400.0).abs() < 0.1);
            assert!((angulo_graus - 30.0).abs() < 0.1);
        }
        _ => panic!("esperava retangular"),
    }

    let (_, p2) = conv.pilares.iter().find(|(id, _)| *id == p2_id).unwrap();
    assert_eq!(p2.fase, Fase::Construir);
    match p2.perfil {
        PerfilPilar::Circular { centro, raio } => {
            assert!((centro.x - 5000.0).abs() < 0.1);
            assert!((centro.y - 2000.0).abs() < 0.1);
            assert!((raio - 150.0).abs() < 0.1);
        }
        _ => panic!("esperava circular"),
    }

    let (_, v1) = conv.vigas.iter().find(|(id, _)| *id == v1_id).unwrap();
    assert!((v1.inicio.x - 1000.0).abs() < 0.1);
    assert!((v1.fim.x - 5000.0).abs() < 0.1);
    assert!((v1.largura - 200.0).abs() < 0.1);
    assert!((v1.altura - 500.0).abs() < 0.1);
    assert!((v1.elevacao_base - 2500.0).abs() < 0.1);

    let (_, l1) = conv.lajes.iter().find(|(id, _)| *id == l1_id).unwrap();
    assert_eq!(l1.fase, Fase::Demolir);
    assert_eq!(l1.contorno.len(), 4);
    assert_eq!(l1.aberturas.len(), 1);
    assert!((l1.elevacao_topo - 3000.0).abs() < 0.1);
    assert!((l1.espessura - 150.0).abs() < 0.1);
    assert!((l1.area_m2() - 23.0).abs() < 1e-3);

    comum::aplicar_e_validar("estruturais-ida-e-volta", &conv).unwrap();
}

#[test]
fn revestimento_sem_relacao_associa_por_geometria_e_cria_material() {
    let ifc = [
        "ISO-10303-21;",
        "HEADER;",
        "FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');",
        "FILE_NAME('m.ifc','2026-12-10T00:00:00',('a'),('o'),'x','x','');",
        "FILE_SCHEMA(('IFC4'));",
        "ENDSEC;",
        "DATA;",
        "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#2),#3);",
        "#2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);",
        "#3=IFCUNITASSIGNMENT((#5));",
        "#4=IFCAXIS2PLACEMENT3D(#6,$,$);",
        "#5=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);",
        "#6=IFCCARTESIANPOINT((0.,0.,0.));",
        "#7=IFCAXIS2PLACEMENT3D(#6,#8,#9);",
        "#8=IFCDIRECTION((0.,0.,1.));",
        "#9=IFCDIRECTION((1.,0.,0.));",
        "#10=IFCBUILDINGSTOREY('0000000000000000000010',$,'Terreo',$,$,#11,$,$,.ELEMENT.,0.);",
        "#11=IFCLOCALPLACEMENT($,#7);",
        "#12=IFCSPACE('0000000000000000000012',$,'Sala',$,$,#13,#14,$,.ELEMENT.,.INTERNAL.,$);",
        "#13=IFCLOCALPLACEMENT(#11,#7);",
        "#14=IFCPRODUCTDEFINITIONSHAPE($,$,(#15));",
        "#15=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#16));",
        "#16=IFCEXTRUDEDAREASOLID(#17,#7,#8,3000.);",
        "#17=IFCRECTANGLEPROFILEDEF(.AREA.,$,#18,4000.,4000.);",
        "#18=IFCAXIS2PLACEMENT2D(#19,$);",
        "#19=IFCCARTESIANPOINT((2000.,2000.));",
        "#20=IFCRELAGGREGATES('0000000000000000000020',$,$,$,#10,(#12));",
        "#30=IFCCOVERING('0000000000000000000030',$,'Piso Sala',$,$,#31,#32,$,.FLOORING.);",
        "#31=IFCLOCALPLACEMENT(#11,#7);",
        "#32=IFCPRODUCTDEFINITIONSHAPE($,$,(#33));",
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34));",
        "#34=IFCEXTRUDEDAREASOLID(#35,#7,#8,20.);",
        "#35=IFCRECTANGLEPROFILEDEF(.AREA.,$,#18,4000.,4000.);",
        "#36=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000036',$,$,$,(#30),#10);",
        "#37=IFCMATERIAL('Porcelanato Cinza',$,$);",
        "#38=IFCRELASSOCIATESMATERIAL('0000000000000000000038',$,$,$,(#30),#37);",
        "ENDSEC;",
        "END-ISO-10303-21;",
    ]
    .join("\n");
    let c = converter_texto(ifc, &opcoes_conversao());
    assert_eq!(c.comodos.len(), 1);
    assert_eq!(c.pisos.len(), 1);
    assert_eq!(c.materiais.len(), 1);
    assert_eq!(c.materiais[0].1.nome, "Porcelanato Cinza");
    assert_eq!(c.pisos[0].1.material, Some(c.materiais[0].0));
    assert_eq!(c.pisos[0].1.comodo, c.comodos[0].0);
}

#[test]
fn porta_com_operation_type_le_sentido_e_vao_com_dois_itens_vira_nativo() {
    let ifc = [
        "ISO-10303-21;",
        "HEADER;",
        "FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');",
        "FILE_NAME('p.ifc','2026-12-10T00:00:00',('a'),('o'),'x','x','');",
        "FILE_SCHEMA(('IFC4'));",
        "ENDSEC;",
        "DATA;",
        "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#2),#3);",
        "#2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);",
        "#3=IFCUNITASSIGNMENT((#5));",
        "#4=IFCAXIS2PLACEMENT3D(#6,$,$);",
        "#5=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);",
        "#6=IFCCARTESIANPOINT((0.,0.,0.));",
        "#7=IFCAXIS2PLACEMENT3D(#6,#8,#9);",
        "#8=IFCDIRECTION((0.,0.,1.));",
        "#9=IFCDIRECTION((1.,0.,0.));",
        "#10=IFCBUILDINGSTOREY('0000000000000000000010',$,'Terreo',$,$,#11,$,$,.ELEMENT.,0.);",
        "#11=IFCLOCALPLACEMENT($,#7);",
        "#20=IFCWALLSTANDARDCASE('0000000000000000000020',$,'P1',$,$,#21,#22,$,.STANDARD.);",
        "#21=IFCLOCALPLACEMENT(#11,#7);",
        "#22=IFCPRODUCTDEFINITIONSHAPE($,$,(#23));",
        "#23=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#24));",
        "#24=IFCEXTRUDEDAREASOLID(#25,#7,#8,3000.);",
        "#25=IFCRECTANGLEPROFILEDEF(.AREA.,$,#26,4000.,200.);",
        "#26=IFCAXIS2PLACEMENT2D(#27,$);",
        "#27=IFCCARTESIANPOINT((2000.,0.));",
        "#28=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000028',$,$,$,(#20),#10);",
        "#30=IFCOPENINGELEMENT('0000000000000000000030',$,'V1',$,$,#31,#32,$,.OPENING.);",
        "#31=IFCLOCALPLACEMENT(#21,#7);",
        "#32=IFCPRODUCTDEFINITIONSHAPE($,$,(#33));",
        "#33=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#34,#35));",
        "#34=IFCEXTRUDEDAREASOLID(#36,#7,#8,1050.);",
        "#35=IFCEXTRUDEDAREASOLID(#37,#38,#8,1050.);",
        "#36=IFCRECTANGLEPROFILEDEF(.AREA.,$,#39,800.,220.);",
        "#37=IFCRECTANGLEPROFILEDEF(.AREA.,$,#39,800.,220.);",
        "#38=IFCAXIS2PLACEMENT3D(#40,#8,#9);",
        "#39=IFCAXIS2PLACEMENT2D(#41,$);",
        "#40=IFCCARTESIANPOINT((0.,0.,1050.));",
        "#41=IFCCARTESIANPOINT((1400.,0.));",
        "#42=IFCRELVOIDSELEMENT('0000000000000000000042',$,$,$,#20,#30);",
        "#50=IFCDOOR('0000000000000000000050',$,'Porta 1',$,$,#51,$,$,2100.,800.,.DOOR.,.SINGLE_SWING_LEFT.,$);",
        "#51=IFCLOCALPLACEMENT(#31,#7);",
        "#52=IFCRELFILLSELEMENT('0000000000000000000052',$,$,$,#30,#50);",
        "ENDSEC;",
        "END-ISO-10303-21;",
    ]
    .join("\n");
    let c = converter_texto(ifc, &opcoes_conversao());
    assert_eq!(c.paredes.len(), 1);
    assert_eq!(c.aberturas.len(), 1);
    let ab = &c.aberturas[0].1;
    assert!((ab.altura - 2100.0).abs() < 1e-6);
    assert!((ab.largura - 800.0).abs() < 1e-6);
    assert_eq!(
        ab.sentido,
        Some(modelo::SentidoAbertura {
            // A porta abre para a referência: a esquerda do IFC é a direita de quem olha de lá.
            dobradica: modelo::LadoPorta::Direita,
            abre_para_referencia: true,
        })
    );
    assert!(!c.avisos.iter().any(|a| a.codigo == "IR006"));
}
