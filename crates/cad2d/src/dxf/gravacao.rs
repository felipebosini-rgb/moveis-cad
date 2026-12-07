//! Gravador de DXF R2000 (AC1015) em ANSI_1252.
//!
//! O documento dado não muda: o gravador trabalha numa cópia, que a conferência ajusta (ver
//! `conferencia`). Os handles são hexadecimais crescentes, na mesma ordem do original: tabelas,
//! espaços e dicionários primeiro; depois blocos, folhas, cotas associativas e as entidades.
//! O `$HANDSEED` só é conhecido no fim, por isso o cabeçalho é escrito por último e posto na
//! frente.

use std::collections::HashMap;

use modelo::Id;

use super::conferencia::conferir;
use super::texto::{numero_dxf, utf8_para_dxf_ansi};
use super::{Avisos, ErroDxf, Gravacao, Leitura};
use crate::documento::{
    Atributo, BordaHachura, Chamada, Cota, DefinicaoAtributo, Documento2D, Entidade2D, Forma2D,
    Ganchos, GanchosPadrao, GrupoDxf, Hachura, Insercao, Janela, LigacaoCota, Propriedades, Texto,
    TextoMultilinha, TipoCota, Vetor3D, codigo_de_seta, contorno_valido, limites,
    medida_no_arquivo, tipo_xdata_de_cota,
};
use crate::documento::{Camada, ESPESSURA_POR_CAMADA};

/// Grava o documento em DXF R2000 (com os ganchos da etapa 1: sem redesenho de cota nem criação
/// de bloco de seta).
pub fn gravar_dxf(documento: &Documento2D) -> Result<Gravacao, ErroDxf> {
    gravar_dxf_com(documento, &GanchosPadrao)
}

/// Grava o documento em DXF R2000 com os ganchos dados (ver [`Ganchos`]).
fn gravar_uma_vez(documento: &Documento2D, ganchos: &dyn Ganchos) -> Result<Gravacao, ErroDxf> {
    if documento.primeiro_numero_invalido().is_some() {
        return Err(ErroDxf::NumeroNaoFinito);
    }
    let mut d = documento.clone();
    let mut avisos = Avisos::default();
    let i_ativa = conferir(&mut d, ganchos, &mut avisos);
    let mut g = Gravador::novo(&d, ganchos, avisos, i_ativa);
    let bytes = g.gravar();
    if let Some(e) = g.erro {
        return Err(e);
    }
    Ok(Gravacao {
        bytes,
        avisos: g.avisos.para_lista(),
    })
}

/// Texto do XRECORD que marca o documento associativo gravado sem nenhum `DIMASSOC` (revisão do
/// PR 34, I4): sem a marca, a releitura o veria como "sem associação", e a regra por posição ligaria
/// as cotas soltas. O programa a escreve e a lê; para o AutoCAD é um XRECORD qualquer da
/// aplicação, que pertence ao dicionário raiz (o dicionário é o dono dele).
pub(super) const MARCA_ASSOCIATIVA: &str = "AXIORDOS_DIMASSOC";

/// Quantas gravações no máximo para chegar ao ponto fixo.
const PASSADAS_MAXIMAS: usize = 6;

/// Grava o documento em DXF R2000 com os ganchos dados.
///
/// A gravação é um ponto fixo: gravar, ler e gravar de novo dá os mesmos bytes. Valores
/// derivados (limites do desenho, vetor de direção do texto, ...) são contas sobre as
/// coordenadas; com 15 algarismos no arquivo, a conta sobre o que foi lido pode mudar no último
/// algarismo. Por isso a gravação repete (grava, relê, grava) até os bytes pararem de mudar, o
/// que em geral leva uma ou duas passadas a mais.
///
/// Nenhuma perda é calada: os avisos são os da primeira passada (que olha o documento dado, e
/// onde a conferência já renomeia ou tira com aviso o que a leitura descartaria) mais os de
/// todas as passadas seguintes (a releitura e a regravação). Se a releitura ou a regravação
/// falham, o arquivo é o da última passada boa e um aviso diz isso.
pub fn gravar_dxf_com(documento: &Documento2D, ganchos: &dyn Ganchos) -> Result<Gravacao, ErroDxf> {
    ponto_fixo(documento, ganchos, crate::dxf::ler_dxf)
}

/// O laço do ponto fixo de [`gravar_dxf_com`], com a função de releitura de fora (para o teste
/// poder simular uma releitura que perde algo).
fn ponto_fixo(
    documento: &Documento2D,
    ganchos: &dyn Ganchos,
    reler: impl Fn(&[u8]) -> Result<Leitura, ErroDxf>,
) -> Result<Gravacao, ErroDxf> {
    let mut atual = gravar_uma_vez(documento, ganchos)?;
    let mut avisos = Avisos::default();
    for a in std::mem::take(&mut atual.avisos) {
        avisos.avisar(a);
    }
    for _ in 1..PASSADAS_MAXIMAS {
        let relido = match reler(&atual.bytes) {
            Ok(r) => r,
            Err(e) => {
                avisos.avisar(format!(
                    "A releitura do arquivo gravado falhou ({e}); o arquivo é o da última \
                     passada boa, sem a conferência de ponto fixo."
                ));
                break;
            }
        };
        for a in relido.avisos {
            avisos.avisar(a);
        }
        let proxima = match gravar_uma_vez(&relido.documento, ganchos) {
            Ok(p) => p,
            Err(e) => {
                avisos.avisar(format!(
                    "A regravação do arquivo relido falhou ({e}); o arquivo é o da gravação anterior."
                ));
                break;
            }
        };
        for a in proxima.avisos {
            avisos.avisar(a);
        }
        if proxima.bytes == atual.bytes {
            break;
        }
        atual.bytes = proxima.bytes;
    }
    atual.avisos = avisos.para_lista();
    Ok(atual)
}

/// Cota associativa a gravar: pontas pelos bits, como em `Cota::ligacoes`.
struct AssocGravar {
    cota: Id<Entidade2D>,
    h_dic: String,
    h_assoc: String,
    bits: i32,
    espaco: i32,
    rotacao: i32,
    pontas: [LigacaoCota; 4],
}

struct Gravador<'a> {
    d: &'a Documento2D,
    ganchos: &'a dyn Ganchos,
    avisos: Avisos,
    /// Primeiro erro de número (`NaN` ou infinito): a gravação segue, mas dá erro no fim.
    erro: Option<ErroDxf>,
    s: Vec<u8>,
    proximo: u64,
    h_tab_vport: String,
    h_tab_ltype: String,
    h_tab_layer: String,
    h_tab_style: String,
    h_tab_view: String,
    h_tab_ucs: String,
    h_tab_appid: String,
    h_tab_dimstyle: String,
    h_tab_block_record: String,
    h_modelo: String,
    h_papel: String,
    h_layout_modelo: String,
    h_layout_papel: String,
    h_vport_ativo: String,
    h_estilo_padrao: String,
    /// Handle de cada estilo de texto, pelo nome em minúsculas.
    h_estilo_texto: HashMap<String, String>,
    h_dic_raiz: String,
    h_dic_grupos: String,
    h_dic_layouts: String,
    h_dic_estilos_impressao: String,
    h_marcador: String,
    h_dic_variaveis: String,
    h_var_dimassoc: String,
    /// Handle do XRECORD da marca de documento associativo ([`MARCA_ASSOCIATIVA`]); vazio quando
    /// não há marca (o comum).
    h_marca_associativa: String,
    h_blocos: Vec<String>,
    /// Posição de cada bloco pelo nome em minúsculas.
    indice_blocos: HashMap<String, usize>,
    avisou_padrao: bool,
    /// A folha ativa vira o `*Paper_Space` (entidades no ENTITIES); as outras, `*Paper_Space0`...
    i_ativa: usize,
    h_bloco_folha: Vec<String>,
    h_layout_folha: Vec<String>,
    nome_bloco_folha: Vec<String>,
    h_janela_folha: Vec<String>,
    /// Gravando as entidades desta folha (`None`: fora do papel).
    folha_atual: Option<usize>,
    /// Grava 67=1 nas entidades.
    no_papel: bool,
    /// Handle de cada camada (maiúsculas), para o 341 das janelas.
    h_camada: HashMap<String, String>,
    /// Handles já reservados para entidades (o contorno de uma janela pode vir depois dela).
    reservado: HashMap<Id<Entidade2D>, String>,
    assocs: Vec<AssocGravar>,
    assoc_da_cota: HashMap<Id<Entidade2D>, usize>,
    /// Handles dos DIMASSOC que cada entidade ligada leva no ACAD_REACTORS (separados por `|`).
    reatores_de: HashMap<Id<Entidade2D>, String>,
}

/// Bit do grupo 90 da VIEWPORT que o AutoCAD usa para "janela travada" (display locked).
pub(super) const BIT_JANELA_TRAVADA: i32 = 16384;

/// Grupos da janela que o R2000 tem (os outros, de versões novas, ficam de fora).
fn grupo_da_janela_r2000(c: i32) -> bool {
    matches!(
        c,
        1 | 10
            | 20
            | 30
            | 40
            | 41
            | 68
            | 69
            | 12
            | 22
            | 13
            | 23
            | 14
            | 24
            | 15
            | 25
            | 16
            | 26
            | 36
            | 17
            | 27
            | 37
            | 42
            | 43
            | 44
            | 45
            | 50
            | 51
            | 72
            | 90
            | 281
            | 71
            | 74
            | 110
            | 120
            | 130
            | 111
            | 121
            | 131
            | 112
            | 122
            | 132
            | 79
            | 146
    )
}

fn grupo_da_impressao_r2000(c: i32) -> bool {
    matches!(c, 1 | 2 | 4 | 6 | 7 | 40..=49 | 140..=143 | 70 | 72..=75 | 147..=149)
}

fn grupo_do_layout_r2000(c: i32) -> bool {
    matches!(
        c,
        1 | 70
            | 71
            | 10
            | 20
            | 11
            | 21
            | 12
            | 22
            | 32
            | 13
            | 23
            | 33
            | 14
            | 24
            | 34
            | 15
            | 25
            | 35
            | 16
            | 26
            | 36
            | 17
            | 27
            | 37
            | 76
            | 146
    )
}

/// Subclasse que o R2000 pede para cada tipo de entidade guardada.
fn marcador_guardada(tipo: &str) -> Option<&'static str> {
    Some(match tipo {
        "ELLIPSE" => "AcDbEllipse",
        "SPLINE" => "AcDbSpline",
        "3DFACE" => "AcDbFace",
        "RAY" => "AcDbRay",
        "XLINE" => "AcDbXline",
        "TRACE" => "AcDbTrace",
        _ => return None,
    })
}

/// O número do ponto das pontas da cota associativa: o AutoCAD grava 2E+50 em notação
/// científica, e o programa também.
fn numero_cientifico(v: f64) -> String {
    let m = format!("{v:.15e}");
    let (mantissa, expoente) = m.split_once('e').unwrap_or((&m, "0"));
    let e: i32 = expoente.parse().unwrap_or(0);
    format!("{mantissa}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
}

impl<'a> Gravador<'a> {
    fn novo(d: &'a Documento2D, ganchos: &'a dyn Ganchos, avisos: Avisos, i_ativa: usize) -> Self {
        let mut indice_blocos = HashMap::new();
        for (k, b) in d.blocos.iter().enumerate() {
            indice_blocos.entry(b.nome.to_lowercase()).or_insert(k);
        }
        let vazio = String::new;
        Gravador {
            d,
            ganchos,
            avisos,
            erro: None,
            s: Vec::new(),
            proximo: 1,
            h_tab_vport: vazio(),
            h_tab_ltype: vazio(),
            h_tab_layer: vazio(),
            h_tab_style: vazio(),
            h_tab_view: vazio(),
            h_tab_ucs: vazio(),
            h_tab_appid: vazio(),
            h_tab_dimstyle: vazio(),
            h_tab_block_record: vazio(),
            h_modelo: vazio(),
            h_papel: vazio(),
            h_layout_modelo: vazio(),
            h_layout_papel: vazio(),
            h_vport_ativo: vazio(),
            h_estilo_padrao: vazio(),
            h_estilo_texto: HashMap::new(),
            h_dic_raiz: vazio(),
            h_dic_grupos: vazio(),
            h_dic_layouts: vazio(),
            h_dic_estilos_impressao: vazio(),
            h_marcador: vazio(),
            h_dic_variaveis: vazio(),
            h_var_dimassoc: vazio(),
            h_marca_associativa: vazio(),
            h_blocos: Vec::new(),
            indice_blocos,
            avisou_padrao: false,
            i_ativa,
            h_bloco_folha: Vec::new(),
            h_layout_folha: Vec::new(),
            nome_bloco_folha: Vec::new(),
            h_janela_folha: Vec::new(),
            folha_atual: None,
            no_papel: false,
            h_camada: HashMap::new(),
            reservado: HashMap::new(),
            assocs: Vec::new(),
            assoc_da_cota: HashMap::new(),
            reatores_de: HashMap::new(),
        }
    }

    // -----------------------------------------------------------------------------------
    // Saída
    // -----------------------------------------------------------------------------------

    fn novo_handle(&mut self) -> String {
        let h = format!("{:X}", self.proximo);
        self.proximo += 1;
        h
    }

    /// Grupo com o valor em bytes (já no 1252).
    fn gb(&mut self, codigo: i32, valor: &[u8]) {
        self.s.extend_from_slice(format!("{codigo:>3}").as_bytes());
        self.s.extend_from_slice(b"\r\n");
        self.s.extend_from_slice(valor);
        self.s.extend_from_slice(b"\r\n");
    }

    /// Grupo com valor ASCII (nome fixo, handle, número).
    fn g(&mut self, codigo: i32, valor: &str) {
        self.gb(codigo, valor.as_bytes());
    }

    /// Grupo de texto: UTF-8 para o 1252 (`\U+XXXX` para o que não cabe).
    fn gt(&mut self, codigo: i32, valor: &str) {
        let bytes = utf8_para_dxf_ansi(valor);
        self.gb(codigo, &bytes);
    }

    fn gi(&mut self, codigo: i32, valor: i32) {
        self.g(codigo, &valor.to_string());
    }

    fn gr(&mut self, codigo: i32, valor: f64) {
        match numero_dxf(valor) {
            Ok(t) => self.g(codigo, &t),
            Err(e) => {
                self.erro.get_or_insert(e);
                self.g(codigo, "0.0");
            }
        }
    }

    fn gp(&mut self, codigo: i32, p: Vetor3D) {
        self.gr(codigo, p.x);
        self.gr(codigo + 10, p.y);
        self.gr(codigo + 20, p.z);
    }

    fn gp2(&mut self, codigo: i32, p: Vetor3D) {
        self.gr(codigo, p.x);
        self.gr(codigo + 10, p.y);
    }

    fn bloco_por_nome(&self, nome: &str) -> Option<usize> {
        self.indice_blocos.get(&nome.to_lowercase()).copied()
    }

    /// Handle do estilo de texto pelo nome (vazio ou inexistente: o `Standard`; a conferência
    /// já trocou o que não existe, e avisou).
    fn handle_do_estilo_texto(&self, nome: &str) -> String {
        let nome = if nome.is_empty() { "standard" } else { nome };
        self.h_estilo_texto
            .get(&nome.to_lowercase())
            .unwrap_or(&self.h_estilo_padrao)
            .clone()
    }

    /// Handle do BLOCK_RECORD pelo nome do bloco; "0" se for a seta cheia (nome vazio).
    fn handle_do_bloco(&self, nome: &str) -> String {
        let n = self.ganchos.nome_da_seta(nome);
        if n.is_empty() {
            return "0".to_owned();
        }
        match self.bloco_por_nome(&n) {
            Some(k) => self.h_blocos[k].clone(),
            None => "0".to_owned(),
        }
    }

    // -----------------------------------------------------------------------------------
    // Estrutura do arquivo
    // -----------------------------------------------------------------------------------

    fn gravar(&mut self) -> Vec<u8> {
        let d = self.d;
        // Handles fixos primeiro: tabelas, espaços, dicionários.
        self.h_tab_vport = self.novo_handle();
        self.h_tab_ltype = self.novo_handle();
        self.h_tab_layer = self.novo_handle();
        self.h_tab_style = self.novo_handle();
        self.h_tab_view = self.novo_handle();
        self.h_tab_ucs = self.novo_handle();
        self.h_tab_appid = self.novo_handle();
        self.h_tab_dimstyle = self.novo_handle();
        self.h_tab_block_record = self.novo_handle();
        self.h_modelo = self.novo_handle();
        self.h_papel = self.novo_handle();
        self.h_layout_modelo = self.novo_handle();
        self.h_layout_papel = self.novo_handle();
        self.h_vport_ativo = self.novo_handle();
        self.h_dic_raiz = self.novo_handle();
        self.h_dic_grupos = self.novo_handle();
        self.h_dic_layouts = self.novo_handle();
        self.h_dic_estilos_impressao = self.novo_handle();
        self.h_marcador = self.novo_handle();
        for _ in 0..d.blocos.len() {
            let h = self.novo_handle();
            self.h_blocos.push(h);
        }
        let qtd_folhas = d.folhas.len();
        let mut q = 0;
        for k in 0..qtd_folhas {
            if k == self.i_ativa {
                self.nome_bloco_folha.push("*Paper_Space".to_owned());
                self.h_bloco_folha.push(self.h_papel.clone());
                self.h_layout_folha.push(self.h_layout_papel.clone());
            } else {
                self.nome_bloco_folha.push(format!("*Paper_Space{q}"));
                q += 1;
                let hb = self.novo_handle();
                let hl = self.novo_handle();
                self.h_bloco_folha.push(hb);
                self.h_layout_folha.push(hl);
            }
            self.h_janela_folha.push(String::new());
        }

        self.preparar_associacoes();
        self.preparar_chamadas();

        // Classes dos objetos da cota associativa (variável DIMASSOC e o objeto), como o AutoCAD
        // 2020 grava.
        self.g(0, "SECTION");
        self.g(2, "CLASSES");
        self.g(0, "CLASS");
        self.g(1, "DICTIONARYVAR");
        self.g(2, "AcDbDictionaryVar");
        self.g(3, "ObjectDBX Classes");
        self.gi(90, 0);
        self.gi(280, 0);
        self.gi(281, 0);
        self.g(0, "CLASS");
        self.g(1, "DIMASSOC");
        self.g(2, "AcDbDimAssoc");
        self.g(
            3,
            "AcDbDimAssoc|Product Desc:     AcDim ARX App For Dimension|Company:          Autodesk, Inc.|WEB Address:      www.autodesk.com",
        );
        self.gi(90, 0);
        self.gi(280, 0);
        self.gi(281, 0);
        self.g(0, "ENDSEC");
        self.tabelas();
        self.blocos();
        self.g(0, "SECTION");
        self.g(2, "ENTITIES");
        let h_modelo = self.h_modelo.clone();
        self.entidades(&d.modelo, &h_modelo);
        // Folha ativa: as entidades dela ficam no ENTITIES, marcadas com 67=1.
        self.folha_atual = Some(self.i_ativa);
        self.no_papel = true;
        let h_papel = self.h_papel.clone();
        self.entidades(&d.folhas[self.i_ativa].entidades, &h_papel);
        self.no_papel = false;
        self.folha_atual = None;
        self.g(0, "ENDSEC");
        self.objetos();
        self.g(0, "EOF");

        let corpo = std::mem::take(&mut self.s);
        self.cabecalho();
        let mut tudo = std::mem::take(&mut self.s);
        tudo.extend_from_slice(&corpo);
        tudo
    }

    fn cabecalho(&mut self) {
        let d = self.d;
        let (min, max) = match limites(self.d) {
            Some(c) => (c.min, c.max),
            None => (Vetor3D::default(), Vetor3D::default()),
        };
        self.g(0, "SECTION");
        self.g(2, "HEADER");
        self.g(9, "$ACADVER");
        self.g(1, "AC1015");
        self.g(9, "$ACADMAINTVER");
        self.gi(70, 6);
        self.g(9, "$DWGCODEPAGE");
        self.g(3, "ANSI_1252");
        self.g(9, "$INSBASE");
        self.gp(10, Vetor3D::default());
        self.g(9, "$EXTMIN");
        self.gp(10, min);
        self.g(9, "$EXTMAX");
        self.gp(10, max);
        self.g(9, "$LIMMIN");
        self.gp2(10, Vetor3D::default());
        self.g(9, "$LIMMAX");
        self.gp2(10, Vetor3D::novo(420.0, 297.0, 0.0));
        self.g(9, "$LTSCALE");
        self.gr(40, d.escala_tipos_linha);
        // O tracejado dos objetos do modelo vistos por uma janela vale em mm de papel (o padrão do
        // AutoCAD): o DXF da prancha (6D) depende disso.
        self.g(9, "$PSLTSCALE");
        self.gi(70, 1);
        self.g(9, "$CLAYER");
        let atual = nome_da_camada_atual_gravada(d).to_owned();
        self.gt(8, &atual);
        self.g(9, "$INSUNITS");
        self.gi(70, d.unidade);
        self.g(9, "$MEASUREMENT");
        self.gi(70, 1);
        self.g(9, "$HANDSEED");
        let semente = format!("{:X}", self.proximo);
        self.g(5, &semente);
        self.g(0, "ENDSEC");
    }

    fn inicio_tabela(&mut self, nome: &str, handle: &str, qtd: usize) {
        self.g(0, "TABLE");
        self.g(2, nome);
        self.g(5, handle);
        self.g(330, "0");
        self.g(100, "AcDbSymbolTable");
        self.gi(70, qtd as i32);
    }

    fn inicio_registro(&mut self, tipo: &str, handle: &str, dono: &str, subclasse: &str) {
        self.g(0, tipo);
        if tipo == "DIMSTYLE" {
            self.g(105, handle);
        } else {
            self.g(5, handle);
        }
        self.g(330, dono);
        self.g(100, "AcDbSymbolTableRecord");
        self.g(100, subclasse);
    }

    fn tabelas(&mut self) {
        let d = self.d;
        self.g(0, "SECTION");
        self.g(2, "TABLES");

        // VPORT: vista inicial enquadrando o desenho.
        let padrao = (Vetor3D::default(), Vetor3D::novo(100.0, 100.0, 0.0));
        let (min, max) = match limites(self.d) {
            // Coordenadas perto do limite do f64: a largura ou o centro estouram.
            Some(c)
                if [
                    c.max.x - c.min.x,
                    c.max.y - c.min.y,
                    c.max.x + c.min.x,
                    c.max.y + c.min.y,
                ]
                .iter()
                .all(|v| v.is_finite()) =>
            {
                (c.min, c.max)
            }
            Some(_) => {
                self.avisos.avisar(
                    "Limites do desenho grandes demais para calcular a vista inicial; usada a \
                     vista padrão.",
                );
                padrao
            }
            None => padrao,
        };
        let largura = (max.x - min.x).max(1e-6);
        let altura = (max.y - min.y).max(1e-6);
        let altura = altura.max(largura / 1.6) * 1.1;
        let h_tab_vport = self.h_tab_vport.clone();
        let h_vport_ativo = self.h_vport_ativo.clone();
        self.inicio_tabela("VPORT", &h_tab_vport, 1);
        self.inicio_registro(
            "VPORT",
            &h_vport_ativo,
            &h_tab_vport,
            "AcDbViewportTableRecord",
        );
        self.g(2, "*Active");
        self.gi(70, 0);
        for (c, v) in [(10, 0.0), (20, 0.0), (11, 1.0), (21, 1.0)] {
            self.gr(c, v);
        }
        self.gr(12, ao_nanometro((min.x + max.x) / 2.0));
        self.gr(22, ao_nanometro((min.y + max.y) / 2.0));
        for (c, v) in [
            (13, 0.0),
            (23, 0.0),
            (14, 10.0),
            (24, 10.0),
            (15, 10.0),
            (25, 10.0),
            (16, 0.0),
            (26, 0.0),
            (36, 1.0),
            (17, 0.0),
            (27, 0.0),
            (37, 0.0),
        ] {
            self.gr(c, v);
        }
        self.gr(40, ao_nanometro(altura));
        for (c, v) in [
            (41, 1.6),
            (42, 50.0),
            (43, 0.0),
            (44, 0.0),
            (50, 0.0),
            (51, 0.0),
        ] {
            self.gr(c, v);
        }
        for (c, v) in [
            (71, 0),
            (72, 1000),
            (73, 1),
            (74, 3),
            (75, 0),
            (76, 0),
            (77, 0),
            (78, 0),
            (281, 0),
            (65, 1),
        ] {
            self.gi(c, v);
        }
        for (c, v) in [
            (110, 0.0),
            (120, 0.0),
            (130, 0.0),
            (111, 1.0),
            (121, 0.0),
            (131, 0.0),
            (112, 0.0),
            (122, 1.0),
            (132, 0.0),
        ] {
            self.gr(c, v);
        }
        self.gi(79, 0);
        self.gr(146, 0.0);
        self.g(0, "ENDTAB");

        // LTYPE: ByBlock, ByLayer e os do documento (Continuous incluído).
        let h_tab_ltype = self.h_tab_ltype.clone();
        self.inicio_tabela("LTYPE", &h_tab_ltype, d.tipos_linha.len() + 2);
        for k in 0..2 {
            let h = self.novo_handle();
            self.inicio_registro("LTYPE", &h, &h_tab_ltype, "AcDbLinetypeTableRecord");
            self.g(2, if k == 0 { "ByBlock" } else { "ByLayer" });
            self.gi(70, 0);
            self.g(3, "");
            self.gi(72, 65);
            self.gi(73, 0);
            self.gr(40, 0.0);
        }
        for t in &d.tipos_linha {
            let h = self.novo_handle();
            self.inicio_registro("LTYPE", &h, &h_tab_ltype, "AcDbLinetypeTableRecord");
            self.gt(2, &t.nome);
            self.gi(70, 0);
            self.gt(3, &t.descricao);
            self.gi(72, 65);
            self.gi(73, t.elementos.len() as i32);
            self.gr(40, t.comprimento_padrao());
            for &elem in &t.elementos {
                self.gr(49, elem);
                self.gi(74, 0);
            }
        }
        self.g(0, "ENDTAB");

        let h_tab_layer = self.h_tab_layer.clone();
        self.inicio_tabela("LAYER", &h_tab_layer, d.camadas.len());
        let h_marcador = self.h_marcador.clone();
        let atual_gravada = nome_da_camada_atual_gravada(d).to_owned();
        for c in &d.camadas {
            let h = self.novo_handle();
            self.h_camada.insert(c.nome.to_uppercase(), h.clone());
            self.inicio_registro("LAYER", &h, &h_tab_layer, "AcDbLayerTableRecord");
            self.gt(2, &c.nome);
            self.gi(70, flags_da_camada(c, &atual_gravada));
            self.gi(62, if c.ligada { c.cor } else { -c.cor });
            self.gt(6, &c.tipo_linha);
            if !c.imprime {
                self.gi(290, 0);
            }
            self.gi(370, c.espessura);
            self.g(390, &h_marcador);
        }
        self.g(0, "ENDTAB");

        let h_tab_style = self.h_tab_style.clone();
        self.inicio_tabela("STYLE", &h_tab_style, d.estilos_texto.len());
        for e in &d.estilos_texto {
            let padrao = e.nome.eq_ignore_ascii_case("Standard");
            if padrao {
                self.h_estilo_padrao = self.novo_handle();
            }
            let h = if padrao {
                self.h_estilo_padrao.clone()
            } else {
                self.novo_handle()
            };
            self.h_estilo_texto
                .entry(e.nome.to_lowercase())
                .or_insert_with(|| h.clone());
            self.inicio_registro("STYLE", &h, &h_tab_style, "AcDbTextStyleTableRecord");
            self.gt(2, &e.nome);
            self.gi(70, 0);
            self.gr(40, e.altura);
            self.gr(41, e.fator_largura);
            self.gr(50, e.inclinacao);
            self.gi(71, e.geracao);
            self.gr(42, e.ultima_altura);
            if e.fonte.is_empty() {
                self.g(3, "txt");
            } else {
                self.gt(3, &e.fonte);
            }
            self.gt(4, &e.fonte_grande);
        }
        self.g(0, "ENDTAB");

        let (h_view, h_ucs, h_appid) = (
            self.h_tab_view.clone(),
            self.h_tab_ucs.clone(),
            self.h_tab_appid.clone(),
        );
        self.inicio_tabela("VIEW", &h_view, 0);
        self.g(0, "ENDTAB");
        self.inicio_tabela("UCS", &h_ucs, 0);
        self.g(0, "ENDTAB");

        self.inicio_tabela("APPID", &h_appid, 1);
        let h = self.novo_handle();
        self.inicio_registro("APPID", &h, &h_appid, "AcDbRegAppTableRecord");
        self.g(2, "ACAD");
        self.gi(70, 0);
        self.g(0, "ENDTAB");

        let h_tab_dimstyle = self.h_tab_dimstyle.clone();
        self.inicio_tabela("DIMSTYLE", &h_tab_dimstyle, d.estilos_cota.len());
        self.g(100, "AcDbDimStyleTable");
        self.gi(71, 0);
        for ec in &d.estilos_cota {
            let h = self.novo_handle();
            self.inicio_registro("DIMSTYLE", &h, &h_tab_dimstyle, "AcDbDimStyleTableRecord");
            self.gt(2, &ec.nome);
            self.gi(70, 0);
            for v in &ec.variaveis {
                if codigo_de_seta(v.codigo) {
                    continue;
                }
                self.gt(v.codigo, &v.valor);
            }
            let h_texto = self.handle_do_estilo_texto(&ec.estilo_texto);
            self.g(340, &h_texto);
            // Setas pelo handle do bloco; a seta cheia ("") não é gravada, como no AutoCAD.
            for v in &ec.variaveis {
                if codigo_de_seta(v.codigo) {
                    let hb = self.handle_do_bloco(&v.valor);
                    if hb != "0" {
                        self.g(v.codigo, &hb);
                    }
                }
            }
        }
        self.g(0, "ENDTAB");

        let h_tab_br = self.h_tab_block_record.clone();
        self.inicio_tabela(
            "BLOCK_RECORD",
            &h_tab_br,
            d.blocos.len() + 1 + d.folhas.len(),
        );
        let (h_modelo, h_papel) = (self.h_modelo.clone(), self.h_papel.clone());
        let (h_lm, h_lp) = (self.h_layout_modelo.clone(), self.h_layout_papel.clone());
        self.inicio_registro("BLOCK_RECORD", &h_modelo, &h_tab_br, "AcDbBlockTableRecord");
        self.g(2, "*Model_Space");
        self.g(340, &h_lm);
        self.inicio_registro("BLOCK_RECORD", &h_papel, &h_tab_br, "AcDbBlockTableRecord");
        self.g(2, "*Paper_Space");
        self.g(340, &h_lp);
        for k in 0..d.folhas.len() {
            if k != self.i_ativa {
                let (hb, hl, nome) = (
                    self.h_bloco_folha[k].clone(),
                    self.h_layout_folha[k].clone(),
                    self.nome_bloco_folha[k].clone(),
                );
                self.inicio_registro("BLOCK_RECORD", &hb, &h_tab_br, "AcDbBlockTableRecord");
                self.gt(2, &nome);
                self.g(340, &hl);
            }
        }
        for (k, b) in d.blocos.iter().enumerate() {
            let hb = self.h_blocos[k].clone();
            self.inicio_registro("BLOCK_RECORD", &hb, &h_tab_br, "AcDbBlockTableRecord");
            self.gt(2, &b.nome);
            self.g(340, "0");
        }
        self.g(0, "ENDTAB");

        self.g(0, "ENDSEC");
    }

    #[allow(clippy::too_many_arguments)]
    fn um_bloco(
        &mut self,
        nome: &str,
        h_dono: &str,
        flags: i32,
        base: Vetor3D,
        descricao: &str,
        lista: Option<&[Entidade2D]>,
        papel: bool,
    ) {
        let h = self.novo_handle();
        self.g(0, "BLOCK");
        self.g(5, &h);
        self.g(330, h_dono);
        self.g(100, "AcDbEntity");
        if papel {
            self.gi(67, 1);
        }
        self.g(8, "0");
        self.g(100, "AcDbBlockBegin");
        self.gt(2, nome);
        self.gi(70, flags);
        self.gp(10, base);
        self.gt(3, nome);
        self.g(1, "");
        if !descricao.is_empty() {
            self.gt(4, descricao);
        }
        if let Some(lista) = lista {
            self.no_papel = papel;
            self.entidades(lista, h_dono);
            self.no_papel = false;
        }
        let h = self.novo_handle();
        self.g(0, "ENDBLK");
        self.g(5, &h);
        self.g(330, h_dono);
        self.g(100, "AcDbEntity");
        if papel {
            self.gi(67, 1);
        }
        self.g(8, "0");
        self.g(100, "AcDbBlockEnd");
    }

    fn blocos(&mut self) {
        let d = self.d;
        self.g(0, "SECTION");
        self.g(2, "BLOCKS");
        let (h_modelo, h_papel) = (self.h_modelo.clone(), self.h_papel.clone());
        self.um_bloco(
            "*Model_Space",
            &h_modelo,
            0,
            Vetor3D::default(),
            "",
            None,
            false,
        );
        self.um_bloco(
            "*Paper_Space",
            &h_papel,
            0,
            Vetor3D::default(),
            "",
            None,
            true,
        );
        for k in 0..d.folhas.len() {
            if k != self.i_ativa {
                self.folha_atual = Some(k);
                let (nome, hb) = (
                    self.nome_bloco_folha[k].clone(),
                    self.h_bloco_folha[k].clone(),
                );
                self.um_bloco(
                    &nome,
                    &hb,
                    0,
                    Vetor3D::default(),
                    "",
                    Some(&d.folhas[k].entidades),
                    true,
                );
                self.folha_atual = None;
            }
        }
        for (k, b) in d.blocos.iter().enumerate() {
            let mut flags = 0;
            if b.anonimo {
                flags |= 1;
            }
            if b.tem_atributos() {
                flags |= 2;
            }
            let hb = self.h_blocos[k].clone();
            self.um_bloco(
                &b.nome,
                &hb,
                flags,
                b.ponto_base,
                &b.descricao,
                Some(&b.entidades),
                false,
            );
        }
        self.g(0, "ENDSEC");
    }

    // -----------------------------------------------------------------------------------
    // Handles e cotas associativas
    // -----------------------------------------------------------------------------------

    /// Handle reservado antes (contorno apontado por uma janela) ou um novo.
    fn handle_da_entidade(&mut self, id: Id<Entidade2D>) -> String {
        if let Some(h) = self.reservado.get(&id) {
            return h.clone();
        }
        let h = self.novo_handle();
        if self.folha_atual.is_some() {
            self.reservado.insert(id, h.clone()); // entidade da folha: uma janela depois dela pode apontá-la
        }
        h
    }

    fn reservar(&mut self, id: Id<Entidade2D>) -> String {
        if let Some(h) = self.reservado.get(&id) {
            return h.clone();
        }
        let h = self.novo_handle();
        self.reservado.insert(id, h.clone());
        h
    }

    /// As cotas do modelo e das folhas que vão associativas. Documento com associação (lido de
    /// DXF com DIMASSOC, ou com alguma cota ligada): as ligações da cota. Sem associação: a regra
    /// por posição da edição (gancho `ligacao_por_posicao`), sem mudar o documento. Só entra a
    /// ponta cuja entidade está na mesma lista da cota (e não é cota). Reserva os handles da
    /// cota, das entidades, do dicionário de extensão e do DIMASSOC antes de escrever.
    fn preparar_associacoes(&mut self) {
        let d = self.d;
        self.h_dic_variaveis = self.novo_handle();
        self.h_var_dimassoc = self.novo_handle();
        let mut com_ligacao = d.tem_associacao;
        let listas: Vec<&[Entidade2D]> = std::iter::once(d.modelo.as_slice())
            .chain(d.folhas.iter().map(|f| f.entidades.as_slice()))
            .collect();
        if !com_ligacao {
            com_ligacao = listas.iter().any(|l| {
                l.iter()
                    .any(|e| matches!(&e.forma, Forma2D::Cota(c) if c.ligada()))
            });
        }
        for lista in listas {
            // Para cada `Id` da lista: é cota? (A ligação a uma cota não vale; o `Id` fora da lista
            // também não.) Um mapa por lista: procurar o alvo na lista a cada ponta é quadrático.
            let mut eh_cota_o_id: HashMap<Id<Entidade2D>, bool> =
                HashMap::with_capacity(lista.len());
            for x in lista {
                *eh_cota_o_id.entry(x.id).or_insert(false) |= matches!(x.forma, Forma2D::Cota(_));
            }
            // A regra por posição das cotas da lista, de uma vez (gancho em lote).
            let por_posicao = if com_ligacao {
                Vec::new()
            } else {
                self.ganchos.ligacoes_por_posicao(lista)
            };
            for (n, e) in lista.iter().enumerate() {
                let Forma2D::Cota(c) = &e.forma else { continue };
                let mut a = AssocGravar {
                    cota: e.id,
                    h_dic: String::new(),
                    h_assoc: String::new(),
                    bits: 0,
                    espaco: 0,
                    rotacao: 0,
                    pontas: [LigacaoCota::default(); 4],
                };
                for k in 0..4 {
                    let l = if com_ligacao {
                        c.ligacoes[k]
                    } else if k <= 1
                        && matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada)
                        && let Some(l) = por_posicao.get(n).and_then(|p| p[k])
                    {
                        l
                    } else {
                        LigacaoCota::default()
                    };
                    let Some(alvo) = l.entidade else { continue };
                    // Só vale o alvo que está na lista e não é cota.
                    if eh_cota_o_id.get(&alvo).is_none_or(|&cota| cota) {
                        continue;
                    }
                    a.pontas[k] = l;
                    a.bits |= 1 << k;
                }
                if a.bits == 0 {
                    continue;
                }
                if com_ligacao {
                    a.espaco = c.ligacao_espaco;
                    a.rotacao = c.ligacao_rotacao;
                }
                self.reservar(e.id);
                a.h_dic = self.novo_handle();
                a.h_assoc = self.novo_handle();
                for k in 0..4 {
                    let Some(alvo) = a.pontas[k].entidade else {
                        continue;
                    };
                    // A mesma entidade em duas pontas leva o reator uma vez só.
                    if (0..k).any(|j| a.pontas[j].entidade == Some(alvo)) {
                        continue;
                    }
                    self.reservar(alvo);
                    match self.reatores_de.get_mut(&alvo) {
                        Some(atual) => {
                            atual.push('|');
                            atual.push_str(&a.h_assoc);
                        }
                        None => {
                            self.reatores_de.insert(alvo, a.h_assoc.clone());
                        }
                    }
                }
                self.assoc_da_cota.insert(e.id, self.assocs.len());
                self.assocs.push(a);
            }
        }
        // Documento associativo (as ligações valem) que não tem nenhuma cota associativa a
        // gravar: sem `DIMASSOC` no arquivo a releitura o veria sem associação. Uma marca (um
        // XRECORD) o conserva associativo ao abrir (I4 da revisão do PR 34).
        if com_ligacao && self.assocs.is_empty() {
            self.h_marca_associativa = self.novo_handle();
        }
    }

    /// As chamadas (LEADER) com anotação ligada: reserva o handle da anotação (para o 340) e
    /// faz a anotação listar a chamada entre os reatores, como o AutoCAD grava. Só vale a
    /// anotação que está na mesma lista (a conferência já soltou as outras).
    fn preparar_chamadas(&mut self) {
        let d = self.d;
        let listas: Vec<&[Entidade2D]> = std::iter::once(d.modelo.as_slice())
            .chain(d.blocos.iter().map(|b| b.entidades.as_slice()))
            .chain(d.folhas.iter().map(|f| f.entidades.as_slice()))
            .collect();
        for lista in listas {
            for e in lista {
                let Forma2D::Chamada(c) = &e.forma else {
                    continue;
                };
                let Some(alvo) = c.anotacao else { continue };
                if alvo == e.id || !lista.iter().any(|x| x.id == alvo) {
                    continue;
                }
                let h_chamada = self.reservar(e.id);
                self.reservar(alvo);
                match self.reatores_de.get_mut(&alvo) {
                    Some(atual) => {
                        atual.push('|');
                        atual.push_str(&h_chamada);
                    }
                    None => {
                        self.reatores_de.insert(alvo, h_chamada);
                    }
                }
            }
        }
    }

    /// Dicionário de extensão da cota e o objeto DIMASSOC, como o AutoCAD 2020 grava.
    fn associacao(&mut self, indice: usize) {
        let a = &self.assocs[indice];
        let h_cota = self.reservado[&a.cota].clone();
        let (h_dic, h_assoc, bits, espaco, rotacao) = (
            a.h_dic.clone(),
            a.h_assoc.clone(),
            a.bits,
            a.espaco,
            a.rotacao,
        );
        let pontas = a.pontas;
        self.g(0, "DICTIONARY");
        self.g(5, &h_dic);
        self.g(330, &h_cota);
        self.g(100, "AcDbDictionary");
        self.gi(280, 1);
        self.gi(281, 1);
        self.g(3, "ACAD_DIMASSOC");
        self.g(360, &h_assoc);

        self.g(0, "DIMASSOC");
        self.g(5, &h_assoc);
        self.g(102, "{ACAD_REACTORS");
        self.g(330, &h_dic);
        self.g(102, "}");
        self.g(330, &h_dic);
        self.g(100, "AcDbDimAssoc");
        self.g(330, &h_cota);
        self.gi(90, bits);
        self.gi(70, espaco);
        self.gi(71, rotacao);
        for (k, p) in pontas.iter().enumerate() {
            if bits & (1 << k) == 0 {
                continue;
            }
            self.g(1, "AcDbOsnapPointRef");
            self.gi(72, p.osnap);
            let h_alvo = p
                .entidade
                .and_then(|id| self.reservado.get(&id).cloned())
                .unwrap_or_else(|| "0".to_owned());
            self.g(331, &h_alvo);
            self.gi(73, p.subentidade);
            self.gi(91, p.marcador);
            self.gr(40, p.parametro);
            self.coordenada(10, p.ponto.x);
            self.coordenada(20, p.ponto.y);
            self.coordenada(30, p.ponto.z);
            self.gi(75, p.ultimo);
        }
    }

    /// O AutoCAD grava 2E+50 no ponto das pontas início e fim: em notação científica, como ele.
    fn coordenada(&mut self, codigo: i32, v: f64) {
        if v.abs() < 1e15 {
            self.gr(codigo, v);
        } else if v.is_finite() {
            self.g(codigo, &numero_cientifico(v));
        } else {
            self.gr(codigo, v);
        }
    }

    // -----------------------------------------------------------------------------------
    // Entidades
    // -----------------------------------------------------------------------------------

    fn entidades(&mut self, lista: &[Entidade2D], dono: &str) {
        for e in lista {
            self.entidade(e, dono);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn comuns(
        &mut self,
        nome: &str,
        id: Option<Id<Entidade2D>>,
        handle: &str,
        dono: &str,
        p: &Propriedades,
        eh_cota: bool,
    ) {
        self.g(0, nome);
        self.g(5, handle);
        // A cota associativa leva o dicionário de extensão (ACAD_DIMASSOC) e o reator do
        // DIMASSOC; a entidade ligada leva o reator de cada DIMASSOC que a usa (sem ele o
        // AutoCAD não leva a cota quando a entidade muda).
        let assoc = id
            .filter(|_| eh_cota)
            .and_then(|i| self.assoc_da_cota.get(&i).copied());
        if let Some(q) = assoc {
            let (h_dic, h_assoc) = (self.assocs[q].h_dic.clone(), self.assocs[q].h_assoc.clone());
            self.g(102, "{ACAD_XDICTIONARY");
            self.g(360, &h_dic);
            self.g(102, "}");
            self.g(102, "{ACAD_REACTORS");
            self.g(330, &h_assoc);
            self.g(102, "}");
        } else if let Some(r) = id.and_then(|i| self.reatores_de.get(&i).cloned()) {
            self.g(102, "{ACAD_REACTORS");
            for h in r.split('|') {
                self.g(330, h);
            }
            self.g(102, "}");
        }
        self.g(330, dono);
        self.g(100, "AcDbEntity");
        if self.no_papel {
            self.gi(67, 1);
        }
        self.gt(8, &p.camada);
        if !p.tipo_linha.is_empty() {
            self.gt(6, &p.tipo_linha);
        }
        if (0..=255).contains(&p.cor) {
            self.gi(62, p.cor);
        }
        if p.espessura != ESPESSURA_POR_CAMADA {
            self.gi(370, p.espessura);
        }
        if p.escala_tipo != 1.0 {
            self.gr(48, p.escala_tipo);
        }
        if p.invisivel {
            self.gi(60, 1);
        }
    }

    fn extrusao(&mut self, p: &Propriedades) {
        let e = p.extrusao;
        if e.x != 0.0 || e.y != 0.0 || e.z != 1.0 {
            self.gr(210, e.x);
            self.gr(220, e.y);
            self.gr(230, e.z);
        }
    }

    fn texto(&mut self, t: &Texto, p: &Propriedades) {
        self.g(100, "AcDbText");
        self.gp(10, t.posicao);
        self.gr(40, t.altura);
        self.gt(1, &t.valor);
        if t.rotacao != 0.0 {
            self.gr(50, t.rotacao);
        }
        if t.fator_largura != 1.0 {
            self.gr(41, t.fator_largura);
        }
        if t.inclinacao != 0.0 {
            self.gr(51, t.inclinacao);
        }
        if !t.estilo.eq_ignore_ascii_case("Standard") {
            self.gt(7, &t.estilo);
        }
        if t.espelho != 0 {
            self.gi(71, t.espelho);
        }
        if t.alinhamento_h != 0 {
            self.gi(72, t.alinhamento_h);
        }
        if t.usa_ponto_alinhamento() {
            self.gp(11, t.ponto_alinhamento);
        }
        self.extrusao(p);
    }

    fn texto_multilinha(&mut self, t: &TextoMultilinha, p: &Propriedades) {
        self.g(100, "AcDbMText");
        self.gp(10, t.posicao);
        self.gr(40, t.altura);
        self.gr(41, t.largura_caixa);
        self.gi(71, t.anexo.clamp(1, 9));
        self.gi(72, t.direcao);
        // Quebra de linha do texto vira \P (o código de parágrafo do MTEXT).
        let v = t.valor.replace("\r\n", "\\P").replace(['\n', '\r'], "\\P");
        let r = utf8_para_dxf_ansi(&v);
        // Pedaços de até 250 bytes em grupos 3 e o resto no grupo 1, sem partir um código de
        // controle (\X ou \U+XXXX).
        let mut pedaco: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < r.len() {
            let mut tam = 1;
            if r[i] == b'\\' && i + 1 < r.len() {
                tam = if r[i + 1].eq_ignore_ascii_case(&b'U') && i + 6 < r.len() && r[i + 2] == b'+'
                {
                    7
                } else {
                    2
                };
            }
            let fim = (i + tam).min(r.len());
            if pedaco.len() + (fim - i) > 250 {
                self.gb(3, &pedaco);
                pedaco.clear();
            }
            pedaco.extend_from_slice(&r[i..fim]);
            i = fim;
        }
        self.gb(1, &pedaco);
        if !t.estilo.eq_ignore_ascii_case("Standard") {
            self.gt(7, &t.estilo);
        }
        self.extrusao(p);
        if t.rotacao != 0.0 {
            let (s, c) = t.rotacao.to_radians().sin_cos();
            self.gr(11, c);
            self.gr(21, s);
            self.gr(31, 0.0);
        }
        self.gi(73, t.estilo_espacamento);
        self.gr(44, t.fator_espacamento);
    }

    fn hachura(&mut self, h: &Hachura, p: &Propriedades) {
        self.g(100, "AcDbHatch");
        self.gr(10, 0.0);
        self.gr(20, 0.0);
        self.gr(30, h.elevacao);
        self.gr(210, p.extrusao.x);
        self.gr(220, p.extrusao.y);
        self.gr(230, p.extrusao.z);
        self.gt(2, &h.nome_padrao);
        self.gi(70, i32::from(h.solida));
        self.gi(71, 0);
        self.gi(91, h.contornos.len() as i32);
        for c in &h.contornos {
            self.gi(92, c.flags & !(4 | 8 | 32 | 64 | 128 | 256 | 512));
            if c.e_polilinha() {
                let com_bojo = c.vertices.iter().any(|v| v.bojo != 0.0);
                self.gi(72, i32::from(com_bojo));
                self.gi(73, i32::from(c.fechado));
                self.gi(93, c.vertices.len() as i32);
                for v in &c.vertices {
                    self.gr(10, v.x);
                    self.gr(20, v.y);
                    if com_bojo {
                        self.gr(42, v.bojo);
                    }
                }
            } else {
                self.gi(93, c.bordas.len() as i32);
                for b in &c.bordas {
                    self.borda(b);
                }
            }
            self.gi(97, 0);
        }
        self.gi(75, h.estilo);
        self.gi(76, h.tipo_padrao);
        if !h.solida {
            if h.linhas.is_empty() && !self.avisou_padrao {
                self.avisos.avisar(format!(
                    "Hachura com padrão {} sem as linhas do padrão: o AutoCAD mostra só o contorno.",
                    h.nome_padrao
                ));
                self.avisou_padrao = true;
            }
            self.gr(52, h.angulo);
            self.gr(41, h.escala);
            self.gi(77, i32::from(h.dupla));
            self.gi(78, h.linhas.len() as i32);
            for l in &h.linhas {
                self.gr(53, l.angulo);
                self.gr(43, l.base.x);
                self.gr(44, l.base.y);
                self.gr(45, l.deslocamento.x);
                self.gr(46, l.deslocamento.y);
                self.gi(79, l.tracos.len() as i32);
                for &t in &l.tracos {
                    self.gr(49, t);
                }
            }
        }
        self.gi(98, h.sementes.len() as i32);
        for q in &h.sementes {
            self.gr(10, q.x);
            self.gr(20, q.y);
        }
    }

    fn borda(&mut self, b: &BordaHachura) {
        match b {
            BordaHachura::Linha { inicio, fim } => {
                self.gi(72, 1);
                self.gr(10, inicio.x);
                self.gr(20, inicio.y);
                self.gr(11, fim.x);
                self.gr(21, fim.y);
            }
            BordaHachura::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                anti_horario,
            } => {
                self.gi(72, 2);
                self.gr(10, centro.x);
                self.gr(20, centro.y);
                self.gr(40, *raio);
                self.gr(50, *angulo_inicio);
                self.gr(51, *angulo_fim);
                self.gi(73, i32::from(*anti_horario));
            }
            BordaHachura::Elipse {
                centro,
                eixo_maior,
                razao,
                angulo_inicio,
                angulo_fim,
                anti_horario,
            } => {
                self.gi(72, 3);
                self.gr(10, centro.x);
                self.gr(20, centro.y);
                self.gr(11, eixo_maior.x);
                self.gr(21, eixo_maior.y);
                self.gr(40, *razao);
                self.gr(50, *angulo_inicio);
                self.gr(51, *angulo_fim);
                self.gi(73, i32::from(*anti_horario));
            }
            BordaHachura::Spline {
                grau,
                racional,
                periodica,
                nos,
                controle,
                pesos,
            } => {
                self.gi(72, 4);
                self.gi(94, *grau);
                let com_pesos = *racional && pesos.len() == controle.len();
                self.gi(73, i32::from(com_pesos));
                self.gi(74, i32::from(*periodica));
                self.gi(95, nos.len() as i32);
                self.gi(96, controle.len() as i32);
                for &n in nos {
                    self.gr(40, n);
                }
                for (k, q) in controle.iter().enumerate() {
                    self.gr(10, q.x);
                    self.gr(20, q.y);
                    if com_pesos {
                        self.gr(42, pesos[k]);
                    }
                }
            }
        }
    }

    fn cota(&mut self, c: &Cota) {
        self.g(100, "AcDbDimension");
        self.gt(2, &c.nome_bloco);
        self.gp(10, c.ponto_definicao);
        self.gp(11, c.ponto_texto);
        let mut flags = c.tipo.bits() | 32;
        if c.ordenada_em_x {
            flags |= 64;
        }
        if c.texto_movido {
            flags |= 128;
        }
        self.gi(70, flags);
        if !c.texto.is_empty() {
            self.gt(1, &c.texto);
        }
        self.gi(71, c.anexo.clamp(1, 9));
        if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) {
            // Como o AutoCAD: já multiplicado pelo DIMLFAC.
            let (medida, sem_fator) = medida_no_arquivo(self.d, c);
            if sem_fator {
                self.avisos.avisar(
                    "Fator de escala linear (DIMLFAC) minúsculo demais: a medida da cota foi \
                     gravada sem a multiplicação pelo fator.",
                );
            }
            self.gr(42, medida);
        } else {
            self.gr(42, c.medida);
        }
        if c.rotacao_texto != 0.0 {
            self.gr(53, c.rotacao_texto);
        }
        self.gt(3, &c.estilo);
        match c.tipo {
            TipoCota::Linear | TipoCota::Alinhada => {
                self.g(100, "AcDbAlignedDimension");
                self.gp(13, c.ponto13);
                self.gp(14, c.ponto14);
                if c.tipo == TipoCota::Linear {
                    if c.rotacao != 0.0 {
                        self.gr(50, c.rotacao);
                    }
                    self.g(100, "AcDbRotatedDimension");
                }
            }
            TipoCota::Angular2Linhas => {
                self.g(100, "AcDb2LineAngularDimension");
                self.gp(13, c.ponto13);
                self.gp(14, c.ponto14);
                self.gp(15, c.ponto15);
                self.gp(16, c.ponto16);
            }
            TipoCota::Diametro | TipoCota::Raio => {
                self.g(
                    100,
                    if c.tipo == TipoCota::Diametro {
                        "AcDbDiametricDimension"
                    } else {
                        "AcDbRadialDimension"
                    },
                );
                self.gp(15, c.ponto15);
                self.gr(40, c.comprimento_guia);
            }
            TipoCota::Angular3Pontos => {
                self.g(100, "AcDb3PointAngularDimension");
                self.gp(13, c.ponto13);
                self.gp(14, c.ponto14);
                self.gp(15, c.ponto15);
            }
            TipoCota::Ordenada => {
                self.g(100, "AcDbOrdinateDimension");
                self.gp(13, c.ponto13);
                self.gp(14, c.ponto14);
            }
        }
        // Ajustes da cota, como o AutoCAD grava (XDATA no fim da entidade).
        if !c.ajustes.is_empty() {
            self.g(1001, "ACAD");
            self.g(1000, "DSTYLE");
            self.g(1002, "{");
            for v in &c.ajustes {
                let tipo = tipo_xdata_de_cota(v.codigo);
                if codigo_de_seta(v.codigo) {
                    self.gi(1070, v.codigo);
                    let h = self.handle_do_bloco(&v.valor);
                    self.g(1005, &h);
                } else if v.codigo == 340 {
                    self.gi(1070, v.codigo);
                    let h = self.handle_do_estilo_texto(&v.valor);
                    self.g(1005, &h);
                } else if tipo == 1000 {
                    self.gi(1070, v.codigo);
                    self.gt(1000, &v.valor);
                } else if let Some(num) = valor_numerico(&v.valor) {
                    self.gi(1070, v.codigo);
                    if tipo == 1040 {
                        self.gr(1040, num);
                    } else {
                        self.gi(1070, num.round_ties_even() as i32);
                    }
                }
            }
            self.g(1002, "}");
        }
    }

    fn janela(&mut self, j: &Janela) {
        const COD_PADRAO: [i32; 44] = [
            10, 20, 30, 40, 41, 68, 69, 12, 22, 13, 23, 14, 24, 15, 25, 16, 26, 36, 17, 27, 37, 42,
            43, 44, 45, 50, 51, 72, 90, 1, 281, 71, 74, 110, 120, 130, 111, 121, 131, 112, 122,
            132, 79, 146,
        ];
        const VAL_PADRAO: [&str; 44] = [
            "", "", "", "", "", "", "", "", "", "0.0", "0.0", "10.0", "10.0", "10.0", "10.0", "",
            "", "", "", "", "", "50.0", "0.0", "0.0", "", "0.0", "", "1000", "819808", "", "0",
            "1", "0", "0.0", "0.0", "0.0", "1.0", "0.0", "0.0", "0.0", "1.0", "0.0", "0", "0.0",
        ];
        let d = self.d;
        // Recorte por contorno só se ele ainda está na folha que está sendo gravada.
        let com_contorno = match (self.folha_atual, j.contorno) {
            (Some(f), Some(id)) => contorno_valido(&d.folhas[f].entidades, id),
            _ => false,
        };
        let mut grupos: Vec<GrupoDxf> = if j.grupos.is_empty() {
            COD_PADRAO
                .iter()
                .zip(VAL_PADRAO)
                .map(|(&c, v)| GrupoDxf::novo(c, v))
                .collect()
        } else {
            j.grupos.clone()
        };
        // Janela travada sem o grupo 90 guardado: ele entra (com os bits do padrão) para levar a
        // trava; sem a trava, a falta do 90 continua como estava.
        if j.travada && !grupos.iter().any(|g| g.codigo == 90) {
            let onde = grupos
                .iter()
                .position(|g| g.codigo == 72)
                .map_or(grupos.len(), |k| k + 1);
            grupos.insert(onde, GrupoDxf::novo(90, "819808"));
        }
        self.g(100, "AcDbViewport");
        for gr in &grupos {
            if !grupo_da_janela_r2000(gr.codigo) {
                continue;
            }
            match gr.codigo {
                10 => self.gr(10, j.centro.x),
                20 => self.gr(20, j.centro.y),
                30 => self.gr(30, j.centro.z),
                40 => self.gr(40, j.largura),
                41 => self.gr(41, j.altura),
                68 => self.gi(68, j.estado),
                69 => self.gi(69, j.numero),
                12 => self.gr(12, j.centro_vista.x),
                22 => self.gr(22, j.centro_vista.y),
                16 => self.gr(16, j.direcao.x),
                26 => self.gr(26, j.direcao.y),
                36 => self.gr(36, j.direcao.z),
                17 => self.gr(17, j.alvo.x),
                27 => self.gr(27, j.alvo.y),
                37 => self.gr(37, j.alvo.z),
                45 => self.gr(45, j.altura_vista),
                51 => self.gr(51, j.giro),
                90 => {
                    // Camadas congeladas só nesta janela (341 no R2000), logo antes do 90.
                    for nome in &j.camadas_congeladas {
                        if let Some(h) = self.h_camada.get(&nome.to_uppercase()).cloned() {
                            self.g(341, &h);
                        }
                    }
                    let lido = gr.valor.trim().parse::<i32>().unwrap_or(0);
                    let flags = if com_contorno {
                        lido | 65536
                    } else {
                        lido & !65536
                    };
                    // Bit 16384: janela travada (display locked), a trava do AutoCAD (6D).
                    let flags = if j.travada {
                        flags | BIT_JANELA_TRAVADA
                    } else {
                        flags & !BIT_JANELA_TRAVADA
                    };
                    // Valor igual ao lido: grava o texto original (mantém o alinhamento do AutoCAD).
                    if flags == lido {
                        self.gt(90, &gr.valor);
                    } else {
                        self.gi(90, flags);
                    }
                    if com_contorno && let Some(id) = j.contorno {
                        let h = match self.reservado.get(&id) {
                            Some(h) => h.clone(),
                            None => {
                                let h = self.novo_handle();
                                self.reservado.insert(id, h.clone());
                                h
                            }
                        };
                        self.g(340, &h);
                    }
                }
                1 => self.gt(1, &gr.valor),
                c => self.gt(c, &gr.valor),
            }
        }
    }

    fn entidade(&mut self, e: &Entidade2D, dono: &str) {
        let h = self.handle_da_entidade(e.id);
        let p = &e.comuns;
        self.comuns(
            e.nome_dxf(),
            Some(e.id),
            &h,
            dono,
            p,
            matches!(e.forma, Forma2D::Cota(_)),
        );
        match &e.forma {
            Forma2D::Linha(l) => {
                self.g(100, "AcDbLine");
                self.gp(10, l.inicio);
                self.gp(11, l.fim);
                self.extrusao(p);
            }
            Forma2D::Polilinha(pl) => {
                let com_larguras = pl
                    .vertices
                    .iter()
                    .any(|v| v.largura_inicio != 0.0 || v.largura_fim != 0.0);
                self.g(100, "AcDbPolyline");
                self.gi(90, pl.vertices.len() as i32);
                self.gi(70, i32::from(pl.fechada));
                if !com_larguras {
                    self.gr(43, pl.largura_constante);
                }
                if pl.elevacao != 0.0 {
                    self.gr(38, pl.elevacao);
                }
                for v in &pl.vertices {
                    self.gr(10, v.x);
                    self.gr(20, v.y);
                    if com_larguras {
                        self.gr(40, v.largura_inicio);
                        self.gr(41, v.largura_fim);
                    }
                    if v.bojo != 0.0 {
                        self.gr(42, v.bojo);
                    }
                }
                self.extrusao(p);
            }
            Forma2D::Circulo(c) => {
                self.g(100, "AcDbCircle");
                self.gp(10, c.centro);
                self.gr(40, c.raio);
                self.extrusao(p);
            }
            Forma2D::Arco(a) => {
                self.g(100, "AcDbCircle");
                self.gp(10, a.centro);
                self.gr(40, a.raio);
                self.extrusao(p);
                self.g(100, "AcDbArc");
                self.gr(50, a.angulo_inicio);
                self.gr(51, a.angulo_fim);
            }
            Forma2D::DefinicaoAtributo(a) => self.definicao_atributo(a, p),
            Forma2D::Texto(t) => {
                self.texto(t, p);
                self.g(100, "AcDbText");
                if t.alinhamento_v != 0 {
                    self.gi(73, t.alinhamento_v);
                }
            }
            Forma2D::Insercao(i) => self.insercao(i, &h, p),
            Forma2D::TextoMultilinha(t) => self.texto_multilinha(t, p),
            Forma2D::Hachura(hc) => self.hachura(hc, p),
            Forma2D::Cota(c) => self.cota(c),
            Forma2D::Ponto(pt) => {
                self.g(100, "AcDbPoint");
                self.gp(10, pt.posicao);
                self.extrusao(p);
            }
            Forma2D::Solido(s) => {
                self.g(100, "AcDbTrace");
                for (k, c) in s.cantos.iter().enumerate() {
                    self.gp(10 + k as i32, *c);
                }
                self.extrusao(p);
            }
            Forma2D::Janela(j) => {
                // A janela 1 da folha é a que o LAYOUT aponta (331).
                if let Some(f) = self.folha_atual
                    && j.numero == 1
                    && self.h_janela_folha[f].is_empty()
                {
                    self.h_janela_folha[f] = h.clone();
                }
                self.janela(j);
            }
            Forma2D::Chamada(c) => self.chamada(c, p),
            Forma2D::Guardada { tipo, grupos } => {
                let marcador = marcador_guardada(tipo);
                if grupos.first().is_none_or(|g| g.codigo != 100)
                    && let Some(m) = marcador
                {
                    self.g(100, m);
                }
                for gr in grupos {
                    self.gt(gr.codigo, &gr.valor);
                }
            }
        }
    }

    /// LEADER: a subclasse `AcDbLeader` na ordem do DXF R2000. A normal é a extrusão comum.
    fn chamada(&mut self, c: &Chamada, p: &Propriedades) {
        self.g(100, "AcDbLeader");
        self.gt(3, &c.estilo);
        self.gi(71, i32::from(c.seta));
        self.gi(72, c.caminho);
        self.gi(73, c.tipo_anotacao);
        self.gi(74, c.direcao_gancho);
        self.gi(75, i32::from(c.com_gancho));
        self.gr(40, c.altura_anotacao);
        self.gr(41, c.largura_anotacao);
        self.gi(76, c.vertices.len() as i32);
        for v in &c.vertices {
            self.gp(10, *v);
        }
        self.gi(77, c.cor_da_chamada);
        if let Some(a) = c.anotacao
            && let Some(h) = self.reservado.get(&a).cloned()
        {
            self.g(340, &h);
        }
        self.extrusao(p);
        self.gp(211, c.direcao_horizontal);
        self.gp(212, c.deslocamento_do_bloco);
        self.gp(213, c.deslocamento_da_anotacao);
    }

    fn definicao_atributo(&mut self, a: &DefinicaoAtributo, p: &Propriedades) {
        self.texto(&a.texto, p);
        self.g(100, "AcDbAttributeDefinition");
        self.gt(3, &a.pergunta);
        self.gt(2, &a.etiqueta);
        self.gi(70, a.opcoes);
        if a.texto.alinhamento_v != 0 {
            self.gi(74, a.texto.alinhamento_v);
        }
    }

    fn atributo(&mut self, a: &Atributo, dono: &str) {
        let h = self.novo_handle();
        self.comuns("ATTRIB", None, &h, dono, &a.comuns, false);
        self.texto(&a.texto, &a.comuns);
        self.g(100, "AcDbAttribute");
        self.gt(2, &a.etiqueta);
        self.gi(70, a.opcoes);
        if a.texto.alinhamento_v != 0 {
            self.gi(74, a.texto.alinhamento_v);
        }
    }

    fn insercao(&mut self, i: &Insercao, h: &str, p: &Propriedades) {
        self.g(100, "AcDbBlockReference");
        if !i.atributos.is_empty() {
            self.gi(66, 1);
        }
        self.gt(2, &i.nome_bloco);
        self.gp(10, i.posicao);
        if i.escala.x != 1.0 {
            self.gr(41, i.escala.x);
        }
        if i.escala.y != 1.0 {
            self.gr(42, i.escala.y);
        }
        if i.escala.z != 1.0 {
            self.gr(43, i.escala.z);
        }
        if i.rotacao != 0.0 {
            self.gr(50, i.rotacao);
        }
        self.extrusao(p);
        if !i.atributos.is_empty() {
            for a in &i.atributos {
                self.atributo(a, h);
            }
            let hs = self.novo_handle();
            self.g(0, "SEQEND");
            self.g(5, &hs);
            self.g(330, h);
            self.g(100, "AcDbEntity");
            if self.no_papel {
                self.gi(67, 1);
            }
            self.gt(8, &p.camada);
        }
    }

    // -----------------------------------------------------------------------------------
    // OBJECTS
    // -----------------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn layout(
        &mut self,
        handle: &str,
        nome: &str,
        bloco_dono: &str,
        ordem: i32,
        modelo: bool,
        grupos: &[GrupoDxf],
        h_janela: &str,
    ) {
        let h_dic_layouts = self.h_dic_layouts.clone();
        self.g(0, "LAYOUT");
        self.g(5, handle);
        self.g(102, "{ACAD_REACTORS");
        self.g(330, &h_dic_layouts);
        self.g(102, "}");
        self.g(330, &h_dic_layouts);
        if !grupos.is_empty() {
            // Folha lida: impressão e limites como vieram (só os grupos do R2000); nome e ordem
            // atuais.
            let mut sub = 0; // 0 nenhuma, 1 AcDbPlotSettings, 2 AcDbLayout
            for gr in grupos {
                let c = gr.codigo;
                if c == 100 {
                    sub = match gr.valor.as_str() {
                        "AcDbPlotSettings" => 1,
                        "AcDbLayout" => 2,
                        _ => 0,
                    };
                    if sub != 0 {
                        self.gt(100, &gr.valor);
                    }
                } else if sub == 1 && grupo_da_impressao_r2000(c) {
                    self.gt(c, &gr.valor);
                } else if sub == 2 && grupo_do_layout_r2000(c) {
                    match c {
                        1 => self.gt(1, nome),
                        71 => self.gi(71, ordem),
                        _ => self.gt(c, &gr.valor),
                    }
                }
            }
            self.g(330, bloco_dono);
            if !h_janela.is_empty() {
                self.g(331, h_janela);
            }
            return;
        }
        self.g(100, "AcDbPlotSettings");
        self.g(1, "");
        self.g(2, "none_device");
        self.g(4, "");
        self.g(6, "");
        for c in [40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 140, 141] {
            self.gr(c, 0.0);
        }
        self.gr(142, 1.0);
        self.gr(143, 1.0);
        self.gi(70, if modelo { 1712 } else { 688 });
        self.gi(72, 1);
        self.gi(73, 0);
        self.gi(74, 5);
        self.g(7, "");
        self.gi(75, 16);
        self.gr(147, 1.0);
        self.gr(148, 0.0);
        self.gr(149, 0.0);
        self.g(100, "AcDbLayout");
        self.gt(1, nome);
        self.gi(70, 1);
        self.gi(71, ordem);
        self.gr(10, 0.0);
        self.gr(20, 0.0);
        self.gr(11, 420.0);
        self.gr(21, 297.0);
        self.gp(12, Vetor3D::default());
        self.gp(14, Vetor3D::default());
        self.gp(15, Vetor3D::default());
        self.gr(146, 0.0);
        self.gp(13, Vetor3D::default());
        self.gp(16, Vetor3D::novo(1.0, 0.0, 0.0));
        self.gp(17, Vetor3D::novo(0.0, 1.0, 0.0));
        self.gi(76, 0);
        self.g(330, bloco_dono);
        if modelo {
            let h = self.h_vport_ativo.clone();
            self.g(331, &h);
        } else if !h_janela.is_empty() {
            self.g(331, h_janela);
        }
    }

    fn objetos(&mut self) {
        let d = self.d;
        let (raiz, grupos, layouts, estilos, marcador) = (
            self.h_dic_raiz.clone(),
            self.h_dic_grupos.clone(),
            self.h_dic_layouts.clone(),
            self.h_dic_estilos_impressao.clone(),
            self.h_marcador.clone(),
        );
        let (variaveis, var_dimassoc) = (self.h_dic_variaveis.clone(), self.h_var_dimassoc.clone());
        self.g(0, "SECTION");
        self.g(2, "OBJECTS");
        self.g(0, "DICTIONARY");
        self.g(5, &raiz);
        self.g(330, "0");
        self.g(100, "AcDbDictionary");
        self.gi(281, 1);
        self.g(3, "ACAD_GROUP");
        self.g(350, &grupos);
        self.g(3, "ACAD_LAYOUT");
        self.g(350, &layouts);
        self.g(3, "ACAD_PLOTSTYLENAME");
        self.g(350, &estilos);
        self.g(3, "AcDbVariableDictionary");
        self.g(350, &variaveis);
        let marca = self.h_marca_associativa.clone();
        if !marca.is_empty() {
            self.g(3, MARCA_ASSOCIATIVA);
            self.g(350, &marca);
        }

        for h in [&grupos, &layouts] {
            self.g(0, "DICTIONARY");
            self.g(5, h);
            self.g(102, "{ACAD_REACTORS");
            self.g(330, &raiz);
            self.g(102, "}");
            self.g(330, &raiz);
            self.g(100, "AcDbDictionary");
            self.gi(281, 1);
            if *h == layouts {
                // Entradas em ordem de nome, como o AutoCAD grava.
                let mut nomes: Vec<(String, Option<usize>)> = d
                    .folhas
                    .iter()
                    .enumerate()
                    .map(|(k, f)| (f.nome.clone(), Some(k)))
                    .collect();
                nomes.push(("Model".to_owned(), None));
                nomes.sort_by_cached_key(|(n, _)| n.to_lowercase());
                for (nome, k) in nomes {
                    self.gt(3, &nome);
                    match k {
                        None => {
                            let h = self.h_layout_modelo.clone();
                            self.g(350, &h);
                        }
                        Some(k) => {
                            let h = self.h_layout_folha[k].clone();
                            self.g(350, &h);
                        }
                    }
                }
            }
        }

        self.g(0, "ACDBDICTIONARYWDFLT");
        self.g(5, &estilos);
        self.g(102, "{ACAD_REACTORS");
        self.g(330, &raiz);
        self.g(102, "}");
        self.g(330, &raiz);
        self.g(100, "AcDbDictionary");
        self.gi(281, 1);
        self.g(3, "Normal");
        self.g(350, &marcador);
        self.g(100, "AcDbDictionaryWithDefault");
        self.g(340, &marcador);

        self.g(0, "ACDBPLACEHOLDER");
        self.g(5, &marcador);
        self.g(102, "{ACAD_REACTORS");
        self.g(330, &estilos);
        self.g(102, "}");
        self.g(330, &estilos);

        // Variáveis do desenho: DIMASSOC = 2 (cotas novas no AutoCAD nascem associativas; sem ela
        // o AutoCAD abre com DIMASSOC = 1).
        self.g(0, "DICTIONARY");
        self.g(5, &variaveis);
        self.g(102, "{ACAD_REACTORS");
        self.g(330, &raiz);
        self.g(102, "}");
        self.g(330, &raiz);
        self.g(100, "AcDbDictionary");
        self.gi(281, 1);
        self.g(3, "DIMASSOC");
        self.g(350, &var_dimassoc);
        self.g(0, "DICTIONARYVAR");
        self.g(5, &var_dimassoc);
        self.g(102, "{ACAD_REACTORS");
        self.g(330, &variaveis);
        self.g(102, "}");
        self.g(330, &variaveis);
        self.g(100, "DictionaryVariables");
        self.gi(280, 0);
        self.g(1, "2");

        if !marca.is_empty() {
            self.g(0, "XRECORD");
            self.g(5, &marca);
            self.g(102, "{ACAD_REACTORS");
            self.g(330, &raiz);
            self.g(102, "}");
            self.g(330, &raiz);
            self.g(100, "AcDbXrecord");
            self.gi(280, 1);
            self.g(1, MARCA_ASSOCIATIVA);
        }

        for k in 0..self.assocs.len() {
            self.associacao(k);
        }

        let (h_lm, h_modelo) = (self.h_layout_modelo.clone(), self.h_modelo.clone());
        self.layout(&h_lm, "Model", &h_modelo, 0, true, &[], "");
        for (k, f) in d.folhas.iter().enumerate() {
            let (hl, hb, hj) = (
                self.h_layout_folha[k].clone(),
                self.h_bloco_folha[k].clone(),
                self.h_janela_folha[k].clone(),
            );
            let ordem = (k + 1) as i32;
            self.layout(&hl, &f.nome, &hb, ordem, false, &f.grupos, &hj);
        }
        self.g(0, "ENDSEC");
    }
}

/// A camada que o `$CLAYER` grava: a atual do documento, se ela está na tabela e não está
/// congelada (a camada atual não se congela, C5); senão a `0`.
fn nome_da_camada_atual_gravada(d: &Documento2D) -> &str {
    let atual = d.nome_da_camada_atual();
    d.camadas
        .iter()
        .find(|c| c.nome.eq_ignore_ascii_case(atual) && !c.congelada)
        .map_or("0", |c| c.nome.as_str())
}

/// As bandeiras da camada: congelada (1) e travada (4). A camada **atual** nunca sai congelada (o
/// AutoCAD não abre assim): é a `0` quando o documento não tem outra camada atual, e então a `0`
/// só sai congelada se a atual é outra (M2 da revisão do PR 34).
fn flags_da_camada(c: &Camada, atual: &str) -> i32 {
    let mut flags = 0;
    if c.congelada && !c.nome.eq_ignore_ascii_case(atual) {
        flags |= 1;
    }
    if c.travada {
        flags |= 4;
    }
    flags
}

/// O valor arredondado a 1e-6 (um nanômetro, se a unidade é o mm): a vista inicial (VPORT `*Active`) vem de uma
/// conta sobre os limites do desenho, e a mesma conta sobre o que foi **relido** (15 algarismos)
/// muda o último algarismo. Arredondado, os dois dão o mesmo texto e o ponto fixo fecha em uma
/// releitura. Fora do que cabe na conta (valor enorme), fica como veio.
fn ao_nanometro(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r.is_finite() { r } else { v }
}

/// O texto como número real (valor de ajuste de cota); `None` se não é número.
fn valor_numerico(texto: &str) -> Option<f64> {
    let t = texto.trim();
    if t.is_empty()
        || !t
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::documento::GanchosPadrao;

    /// Revisão do PR 6D (O1): a vista inicial (VPORT `*Active`) vem dos limites do desenho, e a conta
    /// sobre o que foi relido mudava o último algarismo do centro e da altura: o ponto fixo levava
    /// uma releitura e uma regravação a mais em todo DXF. Com o arredondamento a 1e-6 mm, uma
    /// releitura basta (a regravação dá os mesmos bytes), em desenhos de coordenadas "quebradas".
    #[test]
    fn o_ponto_fixo_fecha_numa_releitura_em_desenho_de_coordenadas_quebradas() {
        use modelo::{Entidade2D, Forma2D, Linha};
        let mut semente = 0x9E37_79B9_7F4A_7C15_u64;
        let mut proximo = || {
            semente = semente
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((semente >> 11) as f64 / (1_u64 << 53) as f64) * 60_000.0 - 20_000.0
        };
        let mut mais_de_uma = 0;
        for _ in 0..200 {
            let mut d = Documento2D::novo();
            for _ in 0..6 {
                d.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
                    inicio: Vetor3D::novo(proximo(), proximo(), 0.0),
                    fim: Vetor3D::novo(proximo(), proximo(), 0.0),
                })));
            }
            let releituras = std::cell::Cell::new(0);
            ponto_fixo(&d, &GanchosPadrao, |b| {
                releituras.set(releituras.get() + 1);
                crate::dxf::ler_dxf(b)
            })
            .unwrap();
            if releituras.get() > 1 {
                mais_de_uma += 1;
            }
        }
        assert_eq!(mais_de_uma, 0, "desenhos que pediram mais de uma releitura");
    }

    #[test]
    fn avisos_da_releitura_sao_propagados_e_a_falha_vira_aviso() {
        let d = Documento2D::novo();
        // Releitura que acusa uma perda: o aviso chega ao resultado.
        let g = ponto_fixo(&d, &GanchosPadrao, |b| {
            let mut l = crate::dxf::ler_dxf(b)?;
            l.avisos.push("perdeu algo".to_owned());
            Ok(l)
        })
        .unwrap();
        assert!(
            g.avisos.contains(&"perdeu algo".to_owned()),
            "{:?}",
            g.avisos
        );
        // Releitura que falha: aviso, e o arquivo é o da última passada boa.
        let primeira = gravar_uma_vez(&d, &GanchosPadrao).unwrap();
        let g = ponto_fixo(&d, &GanchosPadrao, |_| Err(ErroDxf::Vazio)).unwrap();
        assert_eq!(g.bytes, primeira.bytes);
        assert!(
            g.avisos
                .iter()
                .any(|a| a.contains("A releitura do arquivo gravado falhou")
                    && a.contains("o arquivo é o da última passada boa")),
            "{:?}",
            g.avisos
        );
    }
}
