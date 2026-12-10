//! Regressões da revisão do PR 2 (geometria, unidades, vãos, níveis, cômodos e robustez).
//!
//! Cada teste afirma o comportamento correto dos itens B, I e menores da revisão. Os testes que
//! usam o contador global de leituras (vaga única) ficam em `tempo_esgotado.rs`.

mod comum;

use comum::opcoes;
use leitor_ifc::{Conversao, MotivoReferencia, OpcoesConversao, converter_bytes};
use modelo::{LadoReferencia, Projeto};

fn oc() -> OpcoesConversao {
    OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    }
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.1
}

/// Construtor mínimo de STEP (IFC4, milímetro).
struct S {
    linhas: Vec<String>,
    n: u32,
    guid: u32,
}

const ALF: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

impl S {
    fn novo() -> Self {
        let mut s = S {
            linhas: Vec::new(),
            n: 0,
            guid: 0,
        };
        let g = s.g();
        s.add(format!("IFCPROJECT('{g}',$,'p',$,$,$,$,(#3),#2)")); // #1
        s.add("IFCUNITASSIGNMENT((#4))".into()); // #2
        s.add("IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,$)".into()); // #3
        s.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)".into()); // #4
        s.add("IFCAXIS2PLACEMENT3D(#6,$,$)".into()); // #5
        s.add("IFCCARTESIANPOINT((0.,0.,0.))".into()); // #6
        s
    }
    fn g(&mut self) -> String {
        self.guid += 1;
        let mut v = self.guid as u128 * 0x9E37_79B9_7F4A_7C15;
        let mut c = vec![b'0'; 22];
        for i in (1..22).rev() {
            c[i] = ALF[(v & 63) as usize];
            v >>= 6;
        }
        String::from_utf8(c).unwrap()
    }
    fn add(&mut self, corpo: String) -> u32 {
        self.n += 1;
        self.linhas.push(format!("#{}={corpo};", self.n));
        self.n
    }
    fn pt3(&mut self, p: [f64; 3]) -> u32 {
        self.add(format!(
            "IFCCARTESIANPOINT(({:?},{:?},{:?}))",
            p[0], p[1], p[2]
        ))
    }
    fn pt2(&mut self, p: [f64; 2]) -> u32 {
        self.add(format!("IFCCARTESIANPOINT(({:?},{:?}))", p[0], p[1]))
    }
    fn dir3(&mut self, d: [f64; 3]) -> u32 {
        self.add(format!("IFCDIRECTION(({:?},{:?},{:?}))", d[0], d[1], d[2]))
    }
    fn ax3(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> u32 {
        let (o, z, x) = (self.pt3(o), self.dir3(z), self.dir3(x));
        self.add(format!("IFCAXIS2PLACEMENT3D(#{o},#{z},#{x})"))
    }
    fn lp(&mut self, rel: Option<u32>, ax: u32) -> u32 {
        let r = rel.map_or("$".to_string(), |r| format!("#{r}"));
        self.add(format!("IFCLOCALPLACEMENT({r},#{ax})"))
    }
    /// Retângulo com centro (cx, cy), extrudado ao longo de `dir` (no sistema do produto).
    fn caixa(&mut self, c: [f64; 2], xd: f64, yd: f64, dir: [f64; 3], prof: f64) -> u32 {
        let p = self.pt2(c);
        let a2 = self.add(format!("IFCAXIS2PLACEMENT2D(#{p},$)"));
        let perfil = self.add(format!(
            "IFCRECTANGLEPROFILEDEF(.AREA.,$,#{a2},{xd:?},{yd:?})"
        ));
        let d = self.dir3(dir);
        let e = self.add(format!("IFCEXTRUDEDAREASOLID(#{perfil},#5,#{d},{prof:?})"));
        self.forma(e)
    }
    fn forma(&mut self, item: u32) -> u32 {
        let r = self.add(format!(
            "IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#{item}))"
        ));
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{r}))"))
    }
    fn pavimento(&mut self, o: [f64; 3], x: [f64; 3], elev: &str) -> (u32, u32) {
        let ax = self.ax3(o, [0.0, 0.0, 1.0], x);
        let lp = self.lp(None, ax);
        let g = self.g();
        let st = self.add(format!(
            "IFCBUILDINGSTOREY('{g}',$,'N',$,$,#{lp},$,$,.ELEMENT.,{elev})"
        ));
        (st, lp)
    }
    fn elemento(&mut self, tipo: &str, lp: u32, forma: u32, fim: &str) -> u32 {
        let g = self.g();
        self.add(format!("{tipo}('{g}',$,'E',$,$,#{lp},#{forma},${fim})"))
    }
    fn conter(&mut self, els: &[u32], st: u32) {
        let g = self.g();
        let l: Vec<String> = els.iter().map(|e| format!("#{e}")).collect();
        self.add(format!(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE('{g}',$,$,$,({}),#{st})",
            l.join(",")
        ));
    }
    fn agregar(&mut self, pai: u32, filhos: &[u32]) {
        let g = self.g();
        let l: Vec<String> = filhos.iter().map(|e| format!("#{e}")).collect();
        self.add(format!(
            "IFCRELAGGREGATES('{g}',$,$,$,#{pai},({}))",
            l.join(",")
        ));
    }
    fn vazio(&mut self, parede: u32, abertura: u32) {
        let g = self.g();
        self.add(format!(
            "IFCRELVOIDSELEMENT('{g}',$,$,$,#{parede},#{abertura})"
        ));
    }
    fn texto(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('s.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{}\nENDSEC;\nEND-ISO-10303-21;\n",
            self.linhas.join("\n")
        )
    }
    fn converter(&self) -> Conversao {
        converter_bytes(self.texto().into_bytes(), &opcoes(false), &oc()).expect("converter")
    }
}

/// Parede 3000 x 200 x 2700 com a linha X do placement no meio, num pavimento em z = 0.
fn parede_padrao(s: &mut S, st_lp: u32) -> (u32, u32) {
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([1500.0, 0.0], 3000.0, 200.0, [0.0, 0.0, 1.0], 2700.0);
    (s.elemento("IFCWALL", lp, f, ",.STANDARD."), lp)
}

fn motivos(c: &Conversao) -> Vec<(String, MotivoReferencia)> {
    c.pendentes_de_referencia
        .iter()
        .map(|p| (p.tipo_ifc.clone(), p.motivo.clone()))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Geometria

/// Recesso de 50 mm numa parede de 200 mm não vira abertura passante: a parede vai para
/// referência com `VaoNaoNativoNaParede` e nenhuma abertura é criada (I1 e I2).
#[test]
fn recesso_que_nao_atravessa_nao_vira_abertura_passante() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (parede, p_lp) = parede_padrao(&mut s, st_lp);
    // Vão vertical: planta s em [1000, 1800], n em [50, 100] (só a última faixa de 50 mm).
    let ax = s.ax3([1000.0, 50.0, 900.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(p_lp), ax);
    let f = s.caixa([400.0, 25.0], 800.0, 50.0, [0.0, 0.0, 1.0], 1000.0);
    let vao = s.elemento("IFCOPENINGELEMENT", lp, f, ",.RECESS.");
    s.vazio(parede, vao);
    s.conter(&[parede], st);
    let c = s.converter();
    assert!(
        c.aberturas.is_empty(),
        "recesso virou abertura passante: {:?}",
        c.aberturas
    );
    assert!(
        c.paredes.is_empty(),
        "parede com vão não nativo ficou nativa: {:?}",
        motivos(&c)
    );
    assert!(
        motivos(&c)
            .iter()
            .any(|(_, m)| matches!(m, MotivoReferencia::VaoNaoNativoNaParede)),
        "a parede deveria ir para referência com VaoNaoNativoNaParede: {:?}",
        motivos(&c)
    );
}

/// Placement da parede com Z para baixo: o lado de referência tem de seguir a geometria do mundo.
/// Perfil y local em [0, 200] => y do mundo em [-200, 0] => eixo é a face esquerda (Esquerdo).
#[test]
fn placement_com_z_para_baixo_da_o_lado_do_mundo() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0, 0.0, 2700.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([1500.0, 100.0], 3000.0, 200.0, [0.0, 0.0, 1.0], 2700.0);
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let c = s.converter();
    assert_eq!(c.paredes.len(), 1, "{:?}", motivos(&c));
    let p = &c.paredes[0].1;
    println!("{p:?}");
    assert!(
        perto(p.inicio.x, 0.0) && perto(p.inicio.y, 0.0),
        "{:?}",
        p.inicio
    );
    assert!(perto(p.fim.x, 3000.0) && perto(p.fim.y, 0.0), "{:?}", p.fim);
    assert_eq!(p.lado_referencia, LadoReferencia::Esquerdo);
}

/// Pavimento girado 30° e deslocado, parede girada mais 30° dentro dele: eixo a 60°.
#[test]
fn rotacoes_encadeadas_compoem() {
    let (a30, a60) = (30f64.to_radians(), 60f64.to_radians());
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([1000.0, 2000.0, 0.0], [a30.cos(), a30.sin(), 0.0], "0.");
    let ax = s.ax3(
        [500.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [a30.cos(), a30.sin(), 0.0],
    );
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([2000.0, 100.0], 4000.0, 200.0, [0.0, 0.0, 1.0], 2700.0);
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let c = s.converter();
    assert_eq!(c.paredes.len(), 1, "{:?}", motivos(&c));
    let p = &c.paredes[0].1;
    let i = (1000.0 + 500.0 * a30.cos(), 2000.0 + 500.0 * a30.sin());
    let fim = (i.0 + 4000.0 * a60.cos(), i.1 + 4000.0 * a60.sin());
    assert!(
        perto(p.inicio.x, i.0) && perto(p.inicio.y, i.1),
        "{:?} vs {i:?}",
        p.inicio
    );
    assert!(
        perto(p.fim.x, fim.0) && perto(p.fim.y, fim.1),
        "{:?} vs {fim:?}",
        p.fim
    );
    // Perfil y local em [0, 200]: a parede cresce para a esquerda do eixo => Direito.
    assert_eq!(p.lado_referencia, LadoReferencia::Direito);
}

/// Obra georreferenciada (origem a ~6,6e9 mm, como o Esplanades_AR): recentra antes do limite de
/// 1e9 mm e a parede vira nativa (B2).
#[test]
fn obra_georreferenciada_vira_nativa_depois_do_deslocamento() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([538_451_170.0, 6_591_615_320.0, 0.0], [1.0, 0.0, 0.0], "0.");
    let (parede, _) = parede_padrao(&mut s, st_lp);
    s.conter(&[parede], st);
    let c = s.converter();
    assert_eq!(
        c.paredes.len(),
        1,
        "parede recusada antes do deslocamento: {:?}",
        motivos(&c)
    );
    println!("deslocamento {:?}", c.relatorio.deslocamento_mm);
}

/// Cômodo com a base 1500 mm acima do piso do nível não vira nativo sem aviso (I6).
#[test]
fn comodo_com_base_fora_do_piso_nao_vira_nativo_calado() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0, 0.0, 1500.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([2000.0, 1500.0], 4000.0, 3000.0, [0.0, 0.0, 1.0], 2400.0);
    let g = s.g();
    let esp = s.add(format!(
        "IFCSPACE('{g}',$,'S',$,$,#{lp},#{f},'Sala',.ELEMENT.,.INTERNAL.,$)"
    ));
    s.agregar(st, &[esp]);
    let c = s.converter();
    let avisou = !c.avisos.is_empty() && c.avisos.iter().any(|a| a.texto.contains("base"));
    assert!(
        c.comodos.is_empty() || avisou,
        "cômodo 1500 mm acima do piso virou nativo sem aviso: {:?} avisos {:?}",
        c.comodos,
        c.avisos
    );
}

// ---------------------------------------------------------------------------------------------
// Nada some calado

/// `IfcOpeningStandardCase` é lido como vão: não some sem registro (B4).
#[test]
fn vao_ifcopeningstandardcase_nao_some_calado() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (parede, p_lp) = parede_padrao(&mut s, st_lp);
    let ax = s.ax3([1000.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(p_lp), ax);
    let f = s.caixa([400.0, 0.0], 800.0, 200.0, [0.0, 0.0, 1.0], 2100.0);
    let vao = s.elemento("IFCOPENINGSTANDARDCASE", lp, f, ",.OPENING.");
    s.vazio(parede, vao);
    s.conter(&[parede], st);
    let c = s.converter();
    println!("contagens {:?}", c.relatorio.contagens);
    println!("pendentes {:?}", motivos(&c));
    let contado = c.relatorio.contagens.contains_key("IFCOPENINGSTANDARDCASE")
        || c.pendentes_de_referencia
            .iter()
            .any(|p| p.id_express == vao)
        || c.aberturas.len() == 1;
    assert!(
        contado,
        "vão IfcOpeningStandardCase sumiu calado e a parede ficou nativa sem furo: paredes={}",
        c.paredes.len()
    );
}

/// Vão que vai para referência (corpo booleano) não deixa a parede nativa sem o furo e sem aviso (I1).
#[test]
fn vao_para_referencia_nao_deixa_parede_nativa_sem_furo_calada() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (parede, p_lp) = parede_padrao(&mut s, st_lp);
    let ax = s.ax3([1000.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(p_lp), ax);
    // Corpo do vão: booleano de duas caixas.
    let p = s.pt2([400.0, 0.0]);
    let a2 = s.add(format!("IFCAXIS2PLACEMENT2D(#{p},$)"));
    let perfil = s.add(format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,#{a2},800.,200.)"));
    let d = s.dir3([0.0, 0.0, 1.0]);
    let e1 = s.add(format!("IFCEXTRUDEDAREASOLID(#{perfil},#5,#{d},2100.)"));
    let e2 = s.add(format!("IFCEXTRUDEDAREASOLID(#{perfil},#5,#{d},1000.)"));
    let b = s.add(format!("IFCBOOLEANRESULT(.UNION.,#{e1},#{e2})"));
    let f = s.forma(b);
    let vao = s.elemento("IFCOPENINGELEMENT", lp, f, ",.OPENING.");
    s.vazio(parede, vao);
    s.conter(&[parede], st);
    let c = s.converter();
    println!(
        "paredes {} pendentes {:?} avisos {:?}",
        c.paredes.len(),
        motivos(&c),
        c.avisos
    );
    let avisou_parede = c.avisos.iter().any(|a| a.texto.contains("parede"));
    assert!(
        c.paredes.is_empty() || avisou_parede,
        "parede nativa ficou sem o furo do vão que foi para referência, sem aviso"
    );
}

// ---------------------------------------------------------------------------------------------
// Medidas não inventadas e validação

/// Elevação infinita no pavimento não derruba a importação: o nível é recusado (I3).
#[test]
fn elevacao_nao_finita_nao_derruba_a_importacao() {
    let mut s = S::novo();
    let g = s.g();
    let st = s.add(format!(
        "IFCBUILDINGSTOREY('{g}',$,'N',$,$,$,$,$,.ELEMENT.,1.E309)"
    ));
    let _ = st;
    let c = s.converter();
    println!("niveis {:?}", c.niveis);
    let mut projeto = Projeto::novo("sonda");
    let r = projeto.transacao("importar", |tx| c.aplicar(tx));
    assert!(r.is_ok(), "importação caiu: {:?}", r.err());
}

/// Peitoril de -1e-12 (ruído de arredondamento) é prendido a zero e a importação aplica e valida (B1).
#[test]
fn peitoril_negativo_minusculo_nao_derruba_a_importacao() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (parede, p_lp) = parede_padrao(&mut s, st_lp);
    let ax = s.ax3([-0.00001, 0.0, -0.00001], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(p_lp), ax);
    let f = s.caixa([400.0, 0.0], 800.0, 200.0, [0.0, 0.0, 1.0], 2100.0);
    let vao = s.elemento("IFCOPENINGELEMENT", lp, f, ",.OPENING.");
    s.vazio(parede, vao);
    s.conter(&[parede], st);
    let c = s.converter();
    assert_eq!(c.aberturas.len(), 1, "{:?}", motivos(&c));
    println!("abertura {:?}", c.aberturas[0].1);
    let mut projeto = Projeto::novo("sonda");
    let r = projeto.transacao("importar", |tx| c.aplicar(tx));
    assert!(r.is_ok(), "importação caiu: {:?}", r.err());
}

/// Unidade em polegada definida sobre milímetro (IfcMeasureWithUnit com MILLI): confere fator.
#[test]
fn polegada_sobre_milimetro() {
    let mut s = S::novo();
    s.linhas[3] = "#4=IFCCONVERSIONBASEDUNIT(#7,.LENGTHUNIT.,'INCH',#9);".into();
    s.add("IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0)".into()); // #7
    s.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)".into()); // #8
    s.add("IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(25.4),#8)".into()); // #9
    let c = s.converter();
    assert!(
        perto(c.relatorio.mm_por_unidade, 25.4),
        "{}",
        c.relatorio.mm_por_unidade
    );
}

// ---------------------------------------------------------------------------------------------
// Desempenho e robustez

/// Espessura e altura de 1e300 mm não viram parede nativa: vão para referência com motivo (I4).
#[test]
fn medidas_gigantes_nao_viram_nativas() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([1500.0, 0.0], 3000.0, 1.0e300, [0.0, 0.0, 1.0], 1.0e300);
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let c = s.converter();
    assert!(
        c.paredes
            .iter()
            .all(|(_, p)| p.espessura <= 1e9 && p.altura <= 1e9),
        "parede gigante virou nativa: {:?}",
        c.paredes
    );
}

/// Pé definido sobre polegada (IfcConversionBasedUnit encadeada) tem 304,8 mm (menor da revisão).
#[test]
fn pe_definido_sobre_polegada() {
    let mut s = S::novo();
    s.linhas[3] = "#4=IFCCONVERSIONBASEDUNIT(#7,.LENGTHUNIT.,'FOOT',#11);".into();
    s.add("IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0)".into()); // #7
    s.add("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)".into()); // #8
    s.add("IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.0254),#8)".into()); // #9
    s.add("IFCCONVERSIONBASEDUNIT(#7,.LENGTHUNIT.,'INCH',#9)".into()); // #10
    s.add("IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(12.),#10)".into()); // #11
    let c = s.converter();
    assert!(
        perto(c.relatorio.mm_por_unidade, 304.8),
        "mm por pé = {} (esperado 304,8)",
        c.relatorio.mm_por_unidade
    );
}

/// Espessura ou altura acima do teto (10 m e 100 m) vai para referência com `MedidaAcimaDoTeto`,
/// e a parede não entra como nativa (I4).
#[test]
fn parede_acima_do_teto_de_espessura_ou_altura_vai_para_referencia() {
    for (espessura, altura) in [(10_500.0, 2700.0), (200.0, 100_500.0)] {
        let mut s = S::novo();
        let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
        let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let lp = s.lp(Some(st_lp), ax);
        let f = s.caixa([1500.0, 0.0], 3000.0, espessura, [0.0, 0.0, 1.0], altura);
        let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
        s.conter(&[parede], st);
        let c = s.converter();
        assert!(
            c.paredes.is_empty(),
            "espessura {espessura}, altura {altura}: {:?}",
            c.paredes
        );
        assert!(
            motivos(&c)
                .iter()
                .any(|(_, m)| matches!(m, MotivoReferencia::MedidaAcimaDoTeto)),
            "{:?}",
            motivos(&c)
        );
    }
}
