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

/// Cômodo com a base 1500 mm acima do piso do nível vai para referência com o motivo (I6). O
/// limite do cômodo é 300 mm: os dois casos de borda estão em `comodo_com_base_em_299_e_nativo_e_301_nao`.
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
    invariante(&c);
    assert!(
        c.comodos.is_empty(),
        "cômodo 1500 mm acima do piso virou nativo: {:?}",
        c.comodos
    );
    assert!(
        motivos(&c)
            .iter()
            .any(|(t, m)| t == "IFCSPACE" && *m == MotivoReferencia::BaseForaDoPisoDoNivel),
        "{:?}",
        motivos(&c)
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
    let r = projeto.transacao("importar", |tx| comum::aplicar_em_memoria(&c, tx));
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
    let r = projeto.transacao("importar", |tx| comum::aplicar_em_memoria(&c, tx));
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

// =============================================================================================
// Segunda revisão do PR 2: trapézio no eixo do meio, IR005, vãos, zero vertical, forro e cômodo

impl S {
    /// Perfil de polilinha fechada (pontos 2D no sistema do produto), extrudado em Z.
    fn poligono(&mut self, pts: &[[f64; 2]], prof: f64) -> u32 {
        self.poligono_com_eixo(pts, prof, None)
    }

    /// Como `poligono`, com a representação `Axis` (uma polilinha de dois pontos) junto, como o
    /// ArchiCAD grava a parede em meia-esquadria.
    fn poligono_com_eixo(
        &mut self,
        pts: &[[f64; 2]],
        prof: f64,
        eixo: Option<([f64; 2], [f64; 2])>,
    ) -> u32 {
        let mut ids = Vec::new();
        for p in pts {
            ids.push(self.pt2(*p));
        }
        ids.push(ids[0]);
        let l: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
        let poly = self.add(format!("IFCPOLYLINE(({}))", l.join(",")));
        let perfil = self.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{poly})"));
        let d = self.dir3([0.0, 0.0, 1.0]);
        let e = self.add(format!("IFCEXTRUDEDAREASOLID(#{perfil},#5,#{d},{prof:?})"));
        let Some((a, b)) = eixo else {
            return self.forma(e);
        };
        let r = self.add(format!(
            "IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#{e}))"
        ));
        let (pa, pb) = (self.pt2(a), self.pt2(b));
        let ax = self.add(format!("IFCPOLYLINE((#{pa},#{pb}))"));
        let ra = self.add(format!(
            "IFCSHAPEREPRESENTATION(#3,'Axis','Curve2D',(#{ax}))"
        ));
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{ra},#{r}))"))
    }

    fn preencher(&mut self, abertura: u32, folha: u32) {
        let g = self.g();
        self.add(format!(
            "IFCRELFILLSELEMENT('{g}',$,$,$,#{abertura},#{folha})"
        ));
    }

    fn cobre(&mut self, espaco: u32, cobertura: u32) {
        let g = self.g();
        self.add(format!(
            "IFCRELCOVERSSPACES('{g}',$,$,$,#{espaco},(#{cobertura}))"
        ));
    }

    fn converter_com(&self, oc: &OpcoesConversao) -> Conversao {
        converter_bytes(self.texto().into_bytes(), &opcoes(false), oc).expect("converter")
    }
}

/// Invariante do relatório: `lidos = nativos + referência + ignorados` por tipo, e a referência
/// bate com as pendências.
fn invariante(c: &Conversao) {
    for (tipo, n) in &c.relatorio.contagens {
        assert_eq!(
            n.lidos,
            n.nativos + n.para_referencia + n.ignorados,
            "{tipo}: {n:?}"
        );
    }
    let r: usize = c
        .relatorio
        .contagens
        .values()
        .map(|n| n.para_referencia)
        .sum();
    assert_eq!(
        r,
        c.pendentes_de_referencia.len(),
        "pendentes != referência"
    );
}

/// Aplica a conversão num projeto e valida (o que o modelo aceita).
fn validar(c: &Conversao) -> Result<(), String> {
    let mut projeto = Projeto::novo("teste");
    match projeto.transacao("importar", |tx| comum::aplicar_em_memoria(c, tx)) {
        Ok(_) => projeto.validar().map_err(|e| format!("{e:?}")),
        Err(e) => Err(format!("{e:?}")),
    }
}

/// Ponto `p` (no plano local) levado ao mundo por um placement de origem `o` girado `ang` graus.
fn girar(o: [f64; 3], ang: f64, p: [f64; 2]) -> [f64; 2] {
    let a = ang.to_radians();
    [
        o[0] + p[0] * a.cos() - p[1] * a.sin(),
        o[1] + p[0] * a.sin() + p[1] * a.cos(),
    ]
}

/// Uma parede de perfil poligonal no pavimento de z = 0, com o placement da parede na origem `o`
/// e o eixo X girado `ang` graus.
fn parede_poligonal(pts: &[[f64; 2]], o: [f64; 3], ang: f64) -> Conversao {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let a = ang.to_radians();
    let ax = s.ax3(o, [0.0, 0.0, 1.0], [a.cos(), a.sin(), 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.poligono(pts, 2700.0);
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let c = s.converter();
    invariante(&c);
    c
}

// ---------------------------------------------------------------------------------------------
// D1: trapézio e paralelogramo pelo eixo do meio

/// Trapézio com a linha de referência numa face e o placement girado 30°: o eixo é o do meio
/// (y = 100), com lado Centro, e as pontas nos pontos médios das pontas.
#[test]
fn trapezio_com_linha_de_referencia_na_face_usa_o_eixo_do_meio() {
    let o = [1000.0, 2000.0, 0.0];
    let c = parede_poligonal(
        &[[0.0, 0.0], [4000.0, 0.0], [3800.0, 200.0], [200.0, 200.0]],
        o,
        30.0,
    );
    assert_eq!(c.paredes.len(), 1, "{:?}", motivos(&c));
    let p = &c.paredes[0].1;
    let i = girar(o, 30.0, [100.0, 100.0]);
    let f = girar(o, 30.0, [3900.0, 100.0]);
    assert!(perto(p.espessura, 200.0));
    assert!(
        perto(p.inicio.x, i[0]) && perto(p.inicio.y, i[1]),
        "{:?} vs {i:?}",
        p.inicio
    );
    assert!(
        perto(p.fim.x, f[0]) && perto(p.fim.y, f[1]),
        "{:?} vs {f:?}",
        p.fim
    );
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
    validar(&c).unwrap();
}

#[test]
fn trapezio_com_linha_de_referencia_no_meio_fica_centro() {
    let c = parede_poligonal(
        &[
            [0.0, -100.0],
            [4000.0, -100.0],
            [3800.0, 100.0],
            [200.0, 100.0],
        ],
        [0.0; 3],
        0.0,
    );
    let p = &c.paredes[0].1;
    assert!(
        perto(p.inicio.x, 100.0) && perto(p.inicio.y, 0.0),
        "{:?}",
        p.inicio
    );
    assert!(perto(p.fim.x, 3900.0) && perto(p.fim.y, 0.0), "{:?}", p.fim);
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
}

/// Linha de referência fora das faces e do meio: o eixo continua no meio, com lado Centro.
#[test]
fn trapezio_com_linha_de_referencia_fora_da_faixa_usa_o_meio() {
    let c = parede_poligonal(
        &[[0.0, 50.0], [4000.0, 50.0], [3800.0, 250.0], [200.0, 250.0]],
        [0.0; 3],
        0.0,
    );
    let p = &c.paredes[0].1;
    assert!(
        perto(p.inicio.x, 100.0) && perto(p.inicio.y, 150.0),
        "{:?}",
        p.inicio
    );
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
}

#[test]
fn paralelogramo_usa_o_eixo_do_meio() {
    let c = parede_poligonal(
        &[[0.0, 0.0], [4000.0, 0.0], [4200.0, 200.0], [200.0, 200.0]],
        [0.0; 3],
        0.0,
    );
    let p = &c.paredes[0].1;
    assert!(
        perto(p.inicio.x, 100.0) && perto(p.inicio.y, 100.0),
        "{:?}",
        p.inicio
    );
    assert!(
        perto(p.fim.x, 4100.0) && perto(p.fim.y, 100.0),
        "{:?}",
        p.fim
    );
    assert!(perto(p.espessura, 200.0));
}

/// Canto em L de duas paredes de 200 mm em meia-esquadria, com a linha de referência na face
/// externa (como o ArchiCAD grava). Com o eixo pelo meio, as duas pontas caem no mesmo ponto
/// (100, 100) e o cad2d junta o canto (tolerância de 1 mm).
#[test]
fn canto_em_l_de_trapezios_junta_as_pontas() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    // Parede A ao longo de +X, face externa em y = 0, interna em y = 200.
    let ax_a = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp_a = s.lp(Some(st_lp), ax_a);
    let fa = s.poligono(
        &[[0.0, 0.0], [4000.0, 0.0], [4000.0, 200.0], [200.0, 200.0]],
        2700.0,
    );
    let a = s.elemento("IFCWALL", lp_a, fa, ",.STANDARD.");
    // Parede B ao longo de +Y, face externa em x = 0 (local y = 0), corpo em local y negativo.
    let ax_b = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let lp_b = s.lp(Some(st_lp), ax_b);
    let fb = s.poligono(
        &[[0.0, 0.0], [4000.0, 0.0], [4000.0, -200.0], [200.0, -200.0]],
        2700.0,
    );
    let b = s.elemento("IFCWALL", lp_b, fb, ",.STANDARD.");
    s.conter(&[a, b], st);
    let c = s.converter();
    invariante(&c);
    assert_eq!(c.paredes.len(), 2, "{:?}", motivos(&c));
    let (pa, pb) = (&c.paredes[0].1, &c.paredes[1].1);
    let d = ((pa.inicio.x - pb.inicio.x).powi(2) + (pa.inicio.y - pb.inicio.y).powi(2)).sqrt();
    assert!(
        d <= 1.0,
        "as pontas do canto ficaram a {d:.1} mm (o cad2d só junta até 1 mm)"
    );
    assert_eq!(pa.lado_referencia, LadoReferencia::Centro);
    assert_eq!(pb.lado_referencia, LadoReferencia::Centro);
    validar(&c).unwrap();
}

/// Com a opção de trapézio desligada, o mesmo perfil vai para referência (perfil não retangular).
#[test]
fn trapezio_com_a_opcao_desligada_vai_para_referencia() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.poligono(
        &[[0.0, 0.0], [4000.0, 0.0], [3800.0, 200.0], [200.0, 200.0]],
        2700.0,
    );
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let desligada = OpcoesConversao {
        aceitar_pontas_em_angulo: false,
        ..oc()
    };
    let c = s.converter_com(&desligada);
    invariante(&c);
    assert!(c.paredes.is_empty());
    assert!(
        motivos(&c)
            .iter()
            .any(|(t, m)| t == "IFCWALL" && *m == MotivoReferencia::PerfilNaoRetangular),
        "{:?}",
        motivos(&c)
    );
}

/// Faces quase paralelas (inclinação de 1e-4 numa delas) são aceitas, com a espessura média de
/// 199,8 mm. Com o dobro da inclinação, o perfil não é parede.
#[test]
fn quadrilatero_quase_paralelo_e_aceito_com_espessura_media() {
    let c = parede_poligonal(
        &[[0.0, 0.0], [4000.0, 0.39], [3800.0, 200.0], [200.0, 200.0]],
        [0.0; 3],
        0.0,
    );
    assert_eq!(c.paredes.len(), 1, "{:?}", motivos(&c));
    assert!(
        perto(c.paredes[0].1.espessura, 199.8),
        "{}",
        c.paredes[0].1.espessura
    );
    let c = parede_poligonal(
        &[[0.0, 0.0], [4000.0, 0.81], [3800.0, 200.0], [200.0, 200.0]],
        [0.0; 3],
        0.0,
    );
    assert!(c.paredes.is_empty(), "inclinação de 2e-4 não devia passar");
}

// ---------------------------------------------------------------------------------------------
// D5: forma do trapézio (faces longas, sobreposição em X, pontas até 60°)

/// Faixa diagonal: as faces (1000 mm) não se sobrepõem em X e as pontas são de ~4 m. Não vira
/// parede horizontal.
#[test]
fn paralelogramo_com_pontas_longas_nao_vira_parede_horizontal() {
    let c = parede_poligonal(
        &[[0.0, 0.0], [1000.0, 0.0], [5000.0, 200.0], [4000.0, 200.0]],
        [0.0; 3],
        0.0,
    );
    assert!(
        c.paredes.is_empty(),
        "faixa diagonal virou parede horizontal"
    );
    assert!(motivos(&c).iter().any(|(t, _)| t == "IFCWALL"));
}

/// Triângulo com a "face" curta de 2 mm: o perfil é praticamente um triângulo de 4 m de base, e
/// não pode virar um retângulo de 2 m.
#[test]
fn triangulo_com_face_curta_nao_vira_retangulo() {
    let c = parede_poligonal(
        &[[0.0, 0.0], [4000.0, 0.0], [2001.0, 200.0], [1999.0, 200.0]],
        [0.0; 3],
        0.0,
    );
    assert!(c.paredes.is_empty(), "triângulo de 4000 mm virou retângulo");
}

/// Face curta de 0,05 mm (triângulo de verdade): recusado.
#[test]
fn triangulo_com_face_quase_nula_e_recusado() {
    let c = parede_poligonal(
        &[[0.0, 0.0], [4000.0, 0.0], [2000.05, 200.0], [2000.0, 200.0]],
        [0.0; 3],
        0.0,
    );
    assert!(c.paredes.is_empty());
}

// ---------------------------------------------------------------------------------------------
// D2: IR005 do trapézio pela reta, e só para as paredes que ficam nativas

fn avisos_ir005(c: &Conversao) -> usize {
    c.avisos.iter().filter(|a| a.codigo == "IR005").count()
}

/// Trapézio com o `Axis` ao longo da face de referência (como o ArchiCAD grava): a parede é nativa
/// e não sai IR005, porque o `Axis` está sobre uma face e tem a direção da parede.
#[test]
fn trapezio_com_axis_na_face_nao_gera_ir005() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.poligono_com_eixo(
        &[[0.0, 0.0], [4000.0, 0.0], [3800.0, 200.0], [200.0, 200.0]],
        2700.0,
        Some(([0.0, 0.0], [4000.0, 0.0])),
    );
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let c = s.converter();
    invariante(&c);
    assert_eq!(c.paredes.len(), 1, "{:?}", motivos(&c));
    assert_eq!(avisos_ir005(&c), 0, "{:?}", c.avisos);
    validar(&c).unwrap();
}

/// Trapézio com o `Axis` fora das faces e do meio (y = 50): desalinhamento de verdade, IR005.
#[test]
fn trapezio_com_axis_fora_da_reta_gera_ir005() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.poligono_com_eixo(
        &[[0.0, 0.0], [4000.0, 0.0], [3800.0, 200.0], [200.0, 200.0]],
        2700.0,
        Some(([0.0, 50.0], [4000.0, 50.0])),
    );
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    s.conter(&[parede], st);
    let c = s.converter();
    assert_eq!(c.paredes.len(), 1);
    assert_eq!(avisos_ir005(&c), 1, "{:?}", c.avisos);
}

/// Parede retangular com o `Axis` divergente (500 mm fora), mas que vai para referência por causa de
/// um vão booleano: sem IR005, porque o aviso é só para as paredes que ficam nativas.
#[test]
fn ir005_so_sai_para_parede_que_fica_nativa() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.poligono_com_eixo(
        &[
            [0.0, -100.0],
            [3000.0, -100.0],
            [3000.0, 100.0],
            [0.0, 100.0],
        ],
        2700.0,
        Some(([0.0, 500.0], [3000.0, 500.0])),
    );
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    // Vão booleano: a parede vai para referência.
    let axv = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpv = s.lp(Some(lp), axv);
    let item = item_extrusao(&s);
    let boole = s.add(format!("IFCBOOLEANRESULT(.DIFFERENCE.,#{item},#{item})"));
    let rb = s.add(format!(
        "IFCSHAPEREPRESENTATION(#3,'Body','CSG',(#{boole}))"
    ));
    let fv = s.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rb}))"));
    let vao = s.elemento("IFCOPENINGELEMENT", lpv, fv, ",.OPENING.");
    s.vazio(parede, vao);
    s.conter(&[parede], st);
    let c = s.converter();
    invariante(&c);
    assert!(c.paredes.is_empty(), "{:?}", motivos(&c));
    assert_eq!(avisos_ir005(&c), 0, "{:?}", c.avisos);
}

/// Número do último item de extrusão escrito pelo builder.
fn item_extrusao(s: &S) -> u32 {
    let linha = s
        .linhas
        .iter()
        .rposition(|l| l.contains("IFCEXTRUDEDAREASOLID"))
        .unwrap();
    s.linhas[linha][1..s.linhas[linha].find('=').unwrap()]
        .parse()
        .unwrap()
}

// ---------------------------------------------------------------------------------------------
// D7: vão citado por duas paredes

/// Um vão citado por duas paredes (IfcRelVoidsElement 1:1 violado): não é de nenhuma só. Vai para
/// referência com as duas paredes, e a contagem fecha.
#[test]
fn vao_citado_por_duas_paredes_leva_as_duas_para_referencia() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (a, lp_a) = parede_padrao(&mut s, st_lp);
    let (b, _) = parede_padrao(&mut s, st_lp);
    let axv = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpv = s.lp(Some(lp_a), axv);
    let fv = s.caixa([1400.0, 0.0], 800.0, 400.0, [0.0, 0.0, 1.0], 2100.0);
    let comum = s.elemento("IFCOPENINGELEMENT", lpv, fv, ",.OPENING.");
    s.vazio(a, comum);
    s.vazio(b, comum);
    s.conter(&[a, b], st);
    let c = s.converter();
    invariante(&c);
    assert!(
        c.paredes.is_empty(),
        "as duas paredes deviam ir para referência: {:?}",
        motivos(&c)
    );
    assert!(c.aberturas.is_empty());
    // O vão (um IfcOpeningElement) não tem malha própria: o motivo sai no aviso IR020.
    assert!(
        motivos(&c)
            .iter()
            .any(|(_, m)| *m == MotivoReferencia::VaoCitadoPorMaisDeUmaParede)
            || c.avisos.iter().any(|a| {
                a.codigo == "IR020"
                    && a.texto
                        .contains(&MotivoReferencia::VaoCitadoPorMaisDeUmaParede.to_string())
            }),
        "{:?}",
        motivos(&c)
    );
    assert_eq!(c.relatorio.contagens["IFCWALL"].nativos, 0);
}

// ---------------------------------------------------------------------------------------------
// D6: zero vertical sem IfcBuilding nem IfcSite

/// Sem edifício nem site, o zero é o do pavimento declarado (cota − Elevation): o subsolo, que é o
/// primeiro do arquivo, sai com elevação −3000 e o térreo com 0, sem IR002.
#[test]
fn sem_edificio_subsolo_primeiro_nao_desloca_as_elevacoes() {
    let mut s = S::novo();
    let _ = s.pavimento([0.0, 0.0, -3000.0], [1.0, 0.0, 0.0], "-3000.");
    let _ = s.pavimento([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], "0.");
    let c = s.converter();
    invariante(&c);
    let elev: Vec<f64> = c.niveis.iter().map(|n| n.1.elevacao).collect();
    assert_eq!(elev, vec![-3000.0, 0.0]);
    assert_eq!(c.relatorio.zero_vertical_mm, 0.0);
    assert!(
        !c.avisos.iter().any(|a| a.codigo == "IR002"),
        "{:?}",
        c.avisos
    );
}

// ---------------------------------------------------------------------------------------------
// D10: pavimento sem placement avisa

#[test]
fn pavimento_sem_placement_usa_o_atributo_com_aviso() {
    let mut s = S::novo();
    let g = s.g();
    s.add(format!(
        "IFCBUILDINGSTOREY('{g}',$,'N',$,$,$,$,$,.ELEMENT.,2500.)"
    ));
    let c = s.converter();
    assert_eq!(c.niveis.len(), 1);
    assert!(perto(c.niveis[0].1.elevacao, 2500.0));
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR016"),
        "{:?}",
        c.avisos
    );
}

// ---------------------------------------------------------------------------------------------
// D12 e D11: cômodo com desnível (IR019, limite de 300 mm) e forro com tolerância

/// Cômodo de 3000 x 2000 com a base em `base` (do piso do nível 0), altura `altura`, e um forro
/// de face de baixo em `base_forro` e espessura `esp_forro`. Há um pavimento de 3000 em cima, então
/// o pé-direito do nível é 3000.
fn comodo_com_forro(base: f64, altura: f64, base_forro: f64, esp_forro: f64) -> Conversao {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (_st1, _) = s.pavimento([0.0, 0.0, 3000.0], [1.0, 0.0, 0.0], "3000.");
    let axc = s.ax3([0.0, 0.0, base], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpc = s.lp(Some(st_lp), axc);
    let fc = s.caixa([1500.0, 1000.0], 3000.0, 2000.0, [0.0, 0.0, 1.0], altura);
    let g = s.g();
    let esp = s.add(format!(
        "IFCSPACE('{g}',$,'Sala',$,$,#{lpc},#{fc},'Sala',.ELEMENT.,.INTERNAL.,$)"
    ));
    s.agregar(st, &[esp]);
    let axf = s.ax3([0.0, 0.0, base_forro], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpf = s.lp(Some(st_lp), axf);
    let ff = s.caixa([1500.0, 1000.0], 3000.0, 2000.0, [0.0, 0.0, 1.0], esp_forro);
    let g = s.g();
    let forro = s.add(format!(
        "IFCCOVERING('{g}',$,'F',$,$,#{lpf},#{ff},$,.CEILING.)"
    ));
    s.cobre(esp, forro);
    let c = s.converter();
    invariante(&c);
    c
}

/// Base +19 mm (Revit), altura 2600: pé-direito 2619 contado do piso, com IR019. Forro com a face
/// de baixo em 2600 e 19 mm cabe e é nativo; em 2610 não cabe e vai para referência. Espaço
/// rebaixado (−150) com altura 2800: pé-direito 2650, forro em 2400 cabe.
#[test]
fn comodo_com_desnivel_conta_pe_direito_do_piso_e_forro_confere() {
    for (base, altura, base_forro, esp_forro, forro_ok) in [
        (19.0, 2600.0, 2600.0, 19.0, true),
        (19.0, 2600.0, 2610.0, 19.0, false),
        (-150.0, 2800.0, 2400.0, 20.0, true),
    ] {
        let c = comodo_com_forro(base, altura, base_forro, esp_forro);
        assert_eq!(c.comodos.len(), 1, "base {base}: {:?}", motivos(&c));
        assert!(
            c.avisos.iter().any(|a| a.codigo == "IR019"),
            "base {base}: sem IR019"
        );
        assert!(perto(
            c.comodos[0].1.pe_direito.unwrap_or(3000.0),
            base + altura
        ));
        assert_eq!(
            c.forros.len() == 1,
            forro_ok,
            "base {base} forro {base_forro}+{esp_forro}"
        );
        validar(&c).unwrap();
    }
}

/// O limite do cômodo é 300 mm: base em 299 é nativa (com IR019), e em 301 vai para referência com
/// `BaseForaDoPisoDoNivel`. Se o limite mudar, um dos dois casos falha.
#[test]
fn comodo_com_base_em_299_e_nativo_e_301_nao() {
    let perto_do_limite = comodo_com_forro(299.0, 2600.0, 2600.0, 20.0);
    assert_eq!(
        perto_do_limite.comodos.len(),
        1,
        "{:?}",
        motivos(&perto_do_limite)
    );
    assert!(perto_do_limite.avisos.iter().any(|a| a.codigo == "IR019"));
    validar(&perto_do_limite).unwrap();

    let alem = comodo_com_forro(301.0, 2600.0, 2600.0, 20.0);
    assert!(
        alem.comodos.is_empty(),
        "base de 301 mm virou cômodo nativo"
    );
    assert!(
        motivos(&alem)
            .iter()
            .any(|(t, m)| t == "IFCSPACE" && *m == MotivoReferencia::BaseForaDoPisoDoNivel),
        "{:?}",
        motivos(&alem)
    );
}

/// Forro com 1e-7 mm de excesso no topo (ruído do arquivo): é nativo, com a espessura presa ao
/// pé-direito, e passa na validação. Excesso de 0,5 mm: não cabe.
#[test]
fn forro_com_ruido_no_topo_e_nativo_e_passa_na_validacao() {
    let ruido = comodo_com_forro(0.0, 2600.0, 2400.0, 200.0000001);
    assert_eq!(ruido.forros.len(), 1, "{:?}", motivos(&ruido));
    assert!(
        perto(ruido.forros[0].1.espessura, 200.0),
        "{}",
        ruido.forros[0].1.espessura
    );
    validar(&ruido).unwrap();

    let grande = comodo_com_forro(0.0, 2600.0, 2400.0, 200.5);
    assert!(grande.forros.is_empty());
    assert!(
        motivos(&grande)
            .iter()
            .any(|(_, m)| *m == MotivoReferencia::AlturaDoForroNaoCabe),
        "{:?}",
        motivos(&grande)
    );
}

// ---------------------------------------------------------------------------------------------
// Conversão de porta com StandardCase (B4) e obra georreferenciada (B2, I7)

/// `IfcOpeningStandardCase` com `IfcDoorStandardCase` preenchendo: vira Porta nativa, e as contagens
/// de `IfcWindowStandardCase` (sem vão) fecham como ignorada.
#[test]
fn porta_standard_case_vira_porta_nativa() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([1500.0, 0.0], 3000.0, 200.0, [0.0, 0.0, 1.0], 2700.0);
    let parede = s.elemento("IFCWALLSTANDARDCASE", lp, f, ",.STANDARD.");
    let axv = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpv = s.lp(Some(lp), axv);
    let fv = s.caixa([1400.0, 0.0], 800.0, 400.0, [0.0, 0.0, 1.0], 2100.0);
    let vao = s.elemento("IFCOPENINGSTANDARDCASE", lpv, fv, ",.OPENING.");
    s.vazio(parede, vao);
    let g = s.g();
    let porta = s.add(format!(
        "IFCDOORSTANDARDCASE('{g}',$,'P',$,$,$,$,$,2100.,800.,.DOOR.,.SINGLE_SWING_LEFT.,$)"
    ));
    s.preencher(vao, porta);
    let g = s.g();
    s.add(format!(
        "IFCWINDOWSTANDARDCASE('{g}',$,'J',$,$,$,$,$,1000.,800.,.WINDOW.,.SINGLE_PANEL.,$)"
    ));
    s.conter(&[parede], st);
    let c = s.converter();
    invariante(&c);
    assert_eq!(c.aberturas.len(), 1, "{:?}", motivos(&c));
    assert_eq!(c.aberturas[0].1.tipo, modelo::TipoAbertura::Porta);
    assert_eq!(c.relatorio.contagens["IFCDOORSTANDARDCASE"].nativos, 1);
    assert_eq!(c.relatorio.contagens["IFCWINDOWSTANDARDCASE"].ignorados, 1);
    validar(&c).unwrap();
}

/// Obra georreferenciada: site longe e alto, edifício no site, dois pavimentos, parede, vão, cômodo
/// e forro. Tudo no mesmo referencial deslocado; a malha da etapa 0, menos o deslocamento, cai em
/// cima da parede nativa (o que o PR 3 precisa).
#[test]
fn obra_georreferenciada_fica_coerente_no_deslocamento() {
    let mut s = S::novo();
    let ax_site = s.ax3(
        [538_451_170.0, 6_591_615_320.0, 14_300.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    );
    let lp_site = s.lp(None, ax_site);
    let g = s.g();
    let site = s.add(format!(
        "IFCSITE('{g}',$,'S',$,$,#{lp_site},$,$,.ELEMENT.,$,$,$,$,$)"
    ));
    let ax_ed = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp_ed = s.lp(Some(lp_site), ax_ed);
    let g = s.g();
    let ed = s.add(format!(
        "IFCBUILDING('{g}',$,'B',$,$,#{lp_ed},$,$,.ELEMENT.,$,$,$)"
    ));
    let ax0 = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp0 = s.lp(Some(lp_ed), ax0);
    let g = s.g();
    let st0 = s.add(format!(
        "IFCBUILDINGSTOREY('{g}',$,'T',$,$,#{lp0},$,$,.ELEMENT.,0.)"
    ));
    let ax1 = s.ax3([0.0, 0.0, 3000.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp1 = s.lp(Some(lp_ed), ax1);
    let g = s.g();
    let st1 = s.add(format!(
        "IFCBUILDINGSTOREY('{g}',$,'1',$,$,#{lp1},$,$,.ELEMENT.,3000.)"
    ));
    s.agregar(site, &[ed]);
    s.agregar(ed, &[st0, st1]);
    let (parede, lp_p) = parede_padrao(&mut s, lp0);
    // Vão com peitoril 900: placement do vão a 900 acima da base da parede.
    let axv = s.ax3([0.0, 0.0, 900.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpv = s.lp(Some(lp_p), axv);
    let fv = s.caixa([1400.0, 0.0], 800.0, 400.0, [0.0, 0.0, 1.0], 1200.0);
    let vao = s.elemento("IFCOPENINGELEMENT", lpv, fv, ",.OPENING.");
    s.vazio(parede, vao);
    // Cômodo: retângulo 3000 x 2000 ao lado da parede, base 0.
    let axc = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpc = s.lp(Some(lp0), axc);
    let fc = s.caixa([1500.0, 1100.0], 3000.0, 2000.0, [0.0, 0.0, 1.0], 2600.0);
    let g = s.g();
    let esp = s.add(format!(
        "IFCSPACE('{g}',$,'Sala',$,$,#{lpc},#{fc},'Sala',.ELEMENT.,.INTERNAL.,$)"
    ));
    s.agregar(st0, &[esp]);
    // Forro: placa de 20 mm com a face de baixo em 2400.
    let axf = s.ax3([0.0, 0.0, 2400.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpf = s.lp(Some(lp0), axf);
    let ff = s.caixa([1500.0, 1100.0], 3000.0, 2000.0, [0.0, 0.0, 1.0], 20.0);
    let g = s.g();
    let forro = s.add(format!(
        "IFCCOVERING('{g}',$,'F',$,$,#{lpf},#{ff},$,.CEILING.)"
    ));
    s.cobre(esp, forro);
    s.conter(&[parede], st0);
    let texto = s.texto().into_bytes();
    let leitura = leitor_ifc::ler_bytes(texto, &opcoes(true)).expect("ler");
    let c = leitor_ifc::converter(&leitura, &oc()).expect("converter");
    invariante(&c);
    let r = &c.relatorio;
    assert_eq!(r.deslocamento_mm, (538_451_000.0, 6_591_615_000.0));
    assert_eq!(r.zero_vertical_mm, 14_300.0);
    let elev: Vec<f64> = c.niveis.iter().map(|n| n.1.elevacao).collect();
    assert_eq!(elev, vec![0.0, 3000.0]);
    assert_eq!(c.paredes.len(), 1, "{:?}", motivos(&c));
    let p = &c.paredes[0].1;
    assert!(
        perto(p.inicio.x, 170.0) && perto(p.inicio.y, 320.0),
        "{:?}",
        p.inicio
    );
    assert_eq!(c.aberturas.len(), 1);
    assert!(perto(c.aberturas[0].1.peitoril, 900.0) && perto(c.aberturas[0].1.posicao, 1000.0));
    let xs: Vec<f64> = c.comodos[0].1.contorno.iter().map(|q| q.x).collect();
    assert!(
        xs.iter().any(|x| perto(*x, 170.0)),
        "{:?}",
        c.comodos[0].1.contorno
    );
    assert_eq!(c.forros.len(), 1);
    assert!(perto(c.forros[0].1.altura, 2400.0));
    validar(&c).unwrap();
    // PR 3: a malha da parede menos o deslocamento cai em cima da parede nativa.
    let malha = leitura
        .malhas
        .iter()
        .find(|m| m.id_express == parede)
        .expect("malha da parede");
    let (mut xmin, mut ymin, mut zmin) = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
    for i in 0..malha.posicoes.len() / 3 {
        let q = malha.ponto_mm(i);
        xmin = xmin.min(q[0] - r.deslocamento_mm.0);
        ymin = ymin.min(q[1] - r.deslocamento_mm.1);
        zmin = zmin.min(q[2] - r.zero_vertical_mm);
    }
    assert!(
        perto(xmin, 170.0) && perto(ymin, 220.0) && perto(zmin, 0.0),
        "{xmin} {ymin} {zmin}"
    );
}

/// Abertura numa parede em trapézio: a posição é medida do início do eixo do meio (900 = 1000 − 100),
/// e a abertura atravessa a espessura inteira.
#[test]
fn abertura_em_trapezio_usa_o_eixo_do_meio() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.poligono(
        &[[0.0, 0.0], [4000.0, 0.0], [3800.0, 200.0], [200.0, 200.0]],
        2700.0,
    );
    let parede = s.elemento("IFCWALL", lp, f, ",.STANDARD.");
    // Vão de 800 x 300 (planta) de x = 1000 a 1800, de y = -50 a 250, de z = 0 a 2100.
    let axv = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpv = s.lp(Some(lp), axv);
    let fv = s.caixa([1400.0, 100.0], 800.0, 300.0, [0.0, 0.0, 1.0], 2100.0);
    let vao = s.elemento("IFCOPENINGELEMENT", lpv, fv, ",.OPENING.");
    s.vazio(parede, vao);
    s.conter(&[parede], st);
    let c = s.converter();
    invariante(&c);
    assert_eq!(c.aberturas.len(), 1, "{:?}", motivos(&c));
    assert!(
        perto(c.aberturas[0].1.posicao, 900.0),
        "{}",
        c.aberturas[0].1.posicao
    );
    validar(&c).unwrap();
}

#[test]
fn revestimento_fora_do_comodo_fica_nativo_com_aviso() {
    let mut s = S::novo();
    let (st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let (_st1, _) = s.pavimento([0.0, 0.0, 3000.0], [1.0, 0.0, 0.0], "3000.");
    let axc = s.ax3([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpc = s.lp(Some(st_lp), axc);
    let fc = s.caixa([1500.0, 1000.0], 3000.0, 2000.0, [0.0, 0.0, 1.0], 2800.0);
    let g = s.g();
    let esp = s.add(format!(
        "IFCSPACE('{g}',$,'Sala',$,$,#{lpc},#{fc},'Sala',.ELEMENT.,.INTERNAL.,$)"
    ));
    s.agregar(st, &[esp]);

    let axp = s.ax3([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lpp = s.lp(Some(st_lp), axp);
    // Piso maior que o cômodo (3500 > 3000): sai fora do contorno do cômodo.
    let fp = s.caixa([1750.0, 1000.0], 3500.0, 2000.0, [0.0, 0.0, 1.0], 15.0);
    let g = s.g();
    let piso = s.add(format!(
        "IFCCOVERING('{g}',$,'P',$,$,#{lpp},#{fp},$,.FLOORING.)"
    ));
    s.cobre(esp, piso);

    let c = s.converter();
    invariante(&c);
    // A região é lida como veio (o modelo aceita), com aviso para conferir; não vira referência.
    assert_eq!(c.pisos.len(), 1, "{:?}", motivos(&c));
    assert!(
        c.avisos.iter().any(|a| a.codigo == "IR023"),
        "{:?}",
        c.avisos
    );
    assert!(
        !motivos(&c).iter().any(|(t, _)| t == "IFCCOVERING"),
        "{:?}",
        motivos(&c)
    );
    validar(&c).unwrap();
}

#[test]
fn parede_importada_do_ifc_leva_nivel_direto() {
    let mut s = S::novo();
    let (_st, st_lp) = s.pavimento([0.0; 3], [1.0, 0.0, 0.0], "0.");
    let ax = s.ax3([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let lp = s.lp(Some(st_lp), ax);
    let f = s.caixa([1500.0, 0.0], 3000.0, 200.0, [0.0, 0.0, 1.0], 2700.0);
    let parede = s.elemento("IFCWALL", lp, f, "");
    s.conter(&[parede], _st);
    let c = s.converter();
    assert_eq!(c.paredes.len(), 1);
    assert_eq!(c.paredes[0].1.nivel, Some(c.niveis[0].0));
    validar(&c).unwrap();
}
