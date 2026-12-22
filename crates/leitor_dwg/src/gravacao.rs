//! Ponte do desenho 2D para DWG: **etapa de prova**.
//!
//! O caminho é `Documento2D` -> DXF (gravador do `cad2d`) -> `CadDocument` da `acadrust` (leitura
//! do DXF) -> DWG (gravador da `acadrust`). A prova compara o que sai no fim com o que entrou, para
//! mostrar que nada se perde além do que `docs/gravar-dwg-prova.md` lista.
//!
//! O que esta etapa **não** faz: não protege a gravação com `catch_unwind`, não tem tempo máximo e
//! não grava de forma atômica (isso é a G1). Por isso o nome `gravar_dwg_sem_protecao`. Nenhuma tela
//! nem o `app` chama este módulo: ele só serve às provas e ao exemplo `gerar_prova_dwg`.
//!
//! Complemento de camada congelada: o DXF guarda a camada congelada **de cada janela** no grupo 341
//! da entidade `VIEWPORT`, mas a leitura da `acadrust` só entende o grupo 331. O complemento lê o 341
//! direto dos pares do DXF e preenche `Viewport::frozen_layers` pelo handle da janela e da camada.
//! Janela ou camada que não existe no documento lido vira aviso.
//!
//! Spline guardada com pontos de ajuste **e** de controle: a `acadrust` grava a curva pelos pontos de
//! ajuste, e quem abre o DWG recalcula a forma a partir deles. Nas versões 2000 e 2010 o recálculo
//! não tem a parametrização original, então a forma pode mudar. Por isso, quando os nós batem com o
//! grau e com os pontos de controle, a ponte esvazia os pontos de ajuste e o DWG leva a forma exata.
//! Spline só com pontos de ajuste fica como veio.
//!
//! Sobre o `^`: a leitura do DXF pela `acadrust` só troca `^J`, `^M`, `^I` e `^ ` (a convenção do
//! DXF para caracteres de controle). `x^2` chega intacto ao DWG, por isso a ponte não avisa sobre
//! ele; `x^ 2` vira `x^2`, medido no código da `acadrust`.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::io::Cursor;

use acadrust::entities::EntityType;
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgWriter, DxfReader};
use modelo::{Documento2D, Forma2D};

/// Versão do DWG gravado. Cada uma vira a versão da `acadrust` (`AC1015` etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersaoDwg {
    R2000,
    R2010,
    R2013,
    R2018,
}

impl VersaoDwg {
    /// As quatro versões que a prova exercita, na ordem.
    pub const TODAS: [VersaoDwg; 4] = [
        VersaoDwg::R2000,
        VersaoDwg::R2010,
        VersaoDwg::R2013,
        VersaoDwg::R2018,
    ];

    /// Código do cabeçalho do DWG (ex.: `AC1015`).
    pub fn codigo(self) -> &'static str {
        match self {
            VersaoDwg::R2000 => "AC1015",
            VersaoDwg::R2010 => "AC1024",
            VersaoDwg::R2013 => "AC1027",
            VersaoDwg::R2018 => "AC1032",
        }
    }

    /// Nome comercial da versão (ex.: `2000`).
    pub fn nome(self) -> &'static str {
        match self {
            VersaoDwg::R2000 => "2000",
            VersaoDwg::R2010 => "2010",
            VersaoDwg::R2013 => "2013",
            VersaoDwg::R2018 => "2018",
        }
    }

    fn versao_acadrust(self) -> DxfVersion {
        match self {
            VersaoDwg::R2000 => DxfVersion::AC1015,
            VersaoDwg::R2010 => DxfVersion::AC1024,
            VersaoDwg::R2013 => DxfVersion::AC1027,
            VersaoDwg::R2018 => DxfVersion::AC1032,
        }
    }
}

/// Por que a gravação de DWG pela ponte falhou. A mensagem (`Display`) é em português.
#[derive(Debug)]
pub enum ErroGravacao {
    /// O gravador de DXF do `cad2d` recusou o desenho.
    Dxf(cad2d::dxf::ErroDxf),
    /// O DXF gerado não pôde ser lido pela `acadrust`.
    Ponte(String),
    /// O gravador de DWG da `acadrust` devolveu erro.
    Dwg(String),
}

impl fmt::Display for ErroGravacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroGravacao::Dxf(e) => write!(f, "o desenho não pôde virar DXF: {e}"),
            ErroGravacao::Ponte(m) => write!(f, "a ponte DXF para DWG falhou: {m}"),
            ErroGravacao::Dwg(m) => write!(f, "o gravador de DWG falhou: {m}"),
        }
    }
}

impl std::error::Error for ErroGravacao {}

/// O resultado da ponte: o DXF gerado, o documento que a `acadrust` leu dele e os avisos.
pub struct Ponte {
    pub dxf: Vec<u8>,
    pub documento: CadDocument,
    pub avisos: Vec<String>,
}

/// Um DWG gravado pela ponte, com os avisos do caminho.
pub struct GravacaoDwg {
    pub bytes: Vec<u8>,
    pub avisos: Vec<String>,
}

/// Monta a ponte: grava o DXF, lê o DXF com a `acadrust`, fixa a versão, aplica o complemento da
/// camada congelada por janela e junta os avisos.
pub fn montar_ponte(documento: &Documento2D, versao: VersaoDwg) -> Result<Ponte, ErroGravacao> {
    let gravacao = cad2d::gravar_dxf_com_cotas(documento).map_err(ErroGravacao::Dxf)?;
    let mut avisos = gravacao.avisos;
    avisos.extend(avisos_do_desenho(documento));
    let dxf = gravacao.bytes;

    let leitor = DxfReader::from_reader(Cursor::new(dxf.clone()))
        .map_err(|e| ErroGravacao::Ponte(format!("o DXF gerado não abriu: {e}")))?;
    let mut lido = leitor
        .read()
        .map_err(|e| ErroGravacao::Ponte(format!("o DXF gerado não foi lido: {e}")))?;

    let notificacoes = lido.notifications.len() + lido.notifications.omitted_count();
    if notificacoes > 0 {
        let erros = lido.notifications.error_count();
        avisos.push(format!(
            "A leitura do DXF pela biblioteca acadrust trouxe {notificacoes} notificação(ões), \
             {erros} de erro."
        ));
    }

    lido.version = versao.versao_acadrust();
    complementar_camadas_congeladas(&mut lido, &dxf, &mut avisos);
    preferir_forma_exata_das_splines(&mut lido, &mut avisos);

    Ok(Ponte {
        dxf,
        documento: lido,
        avisos,
    })
}

/// Grava o DWG da versão pedida pela ponte. Sem proteção de panic, sem tempo máximo e sem gravação
/// atômica (ver a documentação do módulo).
pub fn gravar_dwg_sem_protecao(
    documento: &Documento2D,
    versao: VersaoDwg,
) -> Result<GravacaoDwg, ErroGravacao> {
    let ponte = montar_ponte(documento, versao)?;
    let bytes =
        DwgWriter::write_to_vec(&ponte.documento).map_err(|e| ErroGravacao::Dwg(format!("{e}")))?;
    Ok(GravacaoDwg {
        bytes,
        avisos: ponte.avisos,
    })
}

/// Avisos do que o `cad2d` não leva ao DXF e a ponte não consegue recuperar: cor RGB de camada e de
/// atributo (o DXF do `cad2d` só traz a cor de tabela, grupo 62) e camada congelada em janela que
/// não existe no desenho (o `cad2d` não a grava).
fn avisos_do_desenho(documento: &Documento2D) -> Vec<String> {
    let mut avisos = Vec::new();
    let camadas_rgb = documento
        .camadas
        .iter()
        .filter(|c| c.cor_rgb.is_some())
        .count();
    aviso_contado(
        &mut avisos,
        camadas_rgb,
        "camada(s) com cor RGB gravada(s) com a cor de tabela.",
    );
    aviso_contado(
        &mut avisos,
        atributos_com_cor_rgb(documento),
        "atributo(s) com cor RGB gravado(s) com a cor de tabela.",
    );
    aviso_contado(
        &mut avisos,
        camadas_congeladas_ausentes(documento),
        "camada(s) congelada(s) em janela não existe(m) no desenho e ficou(aram) de fora.",
    );
    avisos
}

/// Atributos de inserções com cor RGB, no espaço do modelo, nos blocos e nas folhas.
fn atributos_com_cor_rgb(documento: &Documento2D) -> usize {
    let entidades = documento
        .modelo
        .iter()
        .chain(documento.blocos.iter().flat_map(|b| b.entidades.iter()))
        .chain(documento.folhas.iter().flat_map(|f| f.entidades.iter()));
    entidades
        .filter_map(|e| match &e.forma {
            Forma2D::Insercao(insercao) => Some(insercao),
            _ => None,
        })
        .flat_map(|insercao| insercao.atributos.iter())
        .filter(|a| a.comuns.cor_rgb.is_some())
        .count()
}

/// Nomes de camada congelada em janelas das folhas que não existem em `documento.camadas`. A
/// comparação ignora maiúsculas (`Documento2D::camada`), como o resto do programa.
fn camadas_congeladas_ausentes(documento: &Documento2D) -> usize {
    documento
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(janela) => Some(janela),
            _ => None,
        })
        .flat_map(|janela| janela.camadas_congeladas.iter())
        .filter(|nome| documento.camada(nome).is_none())
        .count()
}

/// Acrescenta `texto` precedido da contagem, só quando a contagem é maior que zero.
fn aviso_contado(avisos: &mut Vec<String>, n: usize, texto: &str) {
    if n > 0 {
        avisos.push(format!("{n} {texto}"));
    }
}

/// Prepara cada spline com a parametrização completa (grau maior que zero, nós em número de
/// `controle + grau + 1` e pesos em número igual ao de controle, ou nenhum) para sair pela forma
/// exata: esvazia os pontos de ajuste, zera as tangentes e grava por pontos de controle. Sem isso,
/// a `acadrust` grava pelos de ajuste e a forma pode mudar ao abrir. Spline só com pontos de ajuste
/// fica como está.
///
/// Periódica com nós presos (os primeiros e os últimos `grau + 1` nós iguais): no DWG a periódica
/// usa a forma compacta, em que os nós são os pontos de controle mais um. Com nós presos, a mesma
/// curva é gravada como fechada, sem a flag de periódica.
fn preferir_forma_exata_das_splines(documento: &mut CadDocument, avisos: &mut Vec<String>) {
    let mut com_ajuste = 0;
    let mut periodicas = 0;
    for entidade in documento.entities_mut() {
        let EntityType::Spline(s) = entidade else {
            continue;
        };
        let grau = usize::try_from(s.degree).unwrap_or(0);
        let completa = grau >= 1
            && s.control_points.len() > grau
            && s.knots.len() == s.control_points.len() + grau + 1
            && (s.weights.is_empty() || s.weights.len() == s.control_points.len());
        if !completa {
            continue;
        }
        if !s.fit_points.is_empty() {
            s.fit_points.clear();
            com_ajuste += 1;
        }
        s.begin_tangent = Vector3::ZERO;
        s.end_tangent = Vector3::ZERO;
        s.dwg_flags1 = 0; // o gravador repõe o bit 2 (mostrar a moldura) por cv_frame_visible
        s.knot_parameterization = 15; // Custom: registro por pontos de controle
        let presos = s.knots[..=grau].iter().all(|k| *k == s.knots[0])
            && s.knots[s.knots.len() - grau - 1..]
                .iter()
                .all(|k| Some(k) == s.knots.last());
        if s.flags.periodic && presos {
            s.flags.closed = true;
            s.flags.periodic = false;
            periodicas += 1;
        }
    }
    aviso_contado(
        avisos,
        com_ajuste,
        "curva(s) spline gravada(s) pela forma exata (pontos de controle); os pontos de ajuste ficam de fora.",
    );
    aviso_contado(
        avisos,
        periodicas,
        "curva(s) spline periódica(s) gravada(s) como fechada(s); a forma é a mesma.",
    );
}

/// Lê os pares do DXF (código e valor, cada linha aparada de espaços e `\r`) e devolve, para cada
/// entidade `VIEWPORT`, o handle dela (grupo 5) e os handles das camadas congeladas nela (grupo 341).
/// Uma `VIEWPORT` vai até o próximo grupo 0. Um 341 fora de `VIEWPORT` é ignorado, e uma linha final
/// sem valor também.
pub(crate) fn camadas_congeladas_por_janela(dxf: &[u8]) -> Vec<(u64, Vec<u64>)> {
    let linhas: Vec<&[u8]> = dxf.split(|&b| b == b'\n').collect();
    let mut saida = Vec::new();
    let mut atual: Option<(Option<u64>, Vec<u64>)> = None;

    for par in linhas.chunks_exact(2) {
        let [linha_codigo, linha_valor] = par else {
            continue;
        };
        let Some(codigo) = codigo_de(linha_codigo) else {
            continue;
        };
        let valor = linha_valor.trim_ascii();
        if codigo == 0 {
            if let Some((Some(handle), camadas)) = atual.take() {
                saida.push((handle, camadas));
            }
            atual = (valor == b"VIEWPORT").then(|| (None, Vec::new()));
            continue;
        }
        let Some((handle, camadas)) = atual.as_mut() else {
            continue;
        };
        match codigo {
            5 if handle.is_none() => *handle = hexadecimal(valor),
            341 => {
                if let Some(camada) = hexadecimal(valor) {
                    camadas.push(camada);
                }
            }
            _ => {}
        }
    }
    if let Some((Some(handle), camadas)) = atual {
        saida.push((handle, camadas));
    }
    saida
}

fn codigo_de(linha: &[u8]) -> Option<i32> {
    std::str::from_utf8(linha.trim_ascii())
        .ok()?
        .parse::<i32>()
        .ok()
}

fn hexadecimal(valor: &[u8]) -> Option<u64> {
    u64::from_str_radix(std::str::from_utf8(valor).ok()?, 16).ok()
}

/// Preenche `frozen_layers` de cada janela pelo handle. Janela ou camada que não existe no
/// documento lido vira aviso.
fn complementar_camadas_congeladas(
    documento: &mut CadDocument,
    dxf: &[u8],
    avisos: &mut Vec<String>,
) {
    let mut pedidos: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (janela, camadas) in camadas_congeladas_por_janela(dxf) {
        if !camadas.is_empty() {
            pedidos.entry(janela).or_default().extend(camadas);
        }
    }

    let camadas_existentes: HashSet<u64> = documento
        .layers
        .iter()
        .map(|camada| camada.handle.value())
        .collect();
    let mut janelas_achadas: HashSet<u64> = HashSet::new();

    for entidade in documento.entities_mut() {
        let handle_janela = entidade.common().handle.value();
        let Some(camadas) = pedidos.get(&handle_janela) else {
            continue;
        };
        if let EntityType::Viewport(janela) = entidade {
            janelas_achadas.insert(handle_janela);
            for &camada in camadas {
                if !camadas_existentes.contains(&camada) {
                    avisos.push(format!(
                        "A camada congelada de handle {camada:X} da janela {handle_janela:X} não \
                         existe no documento lido; a janela ficou sem ela."
                    ));
                    continue;
                }
                let handle = Handle::new(camada);
                if !janela.frozen_layers.contains(&handle) {
                    janela.frozen_layers.push(handle);
                }
            }
        }
    }

    for (janela, camadas) in &pedidos {
        if !janelas_achadas.contains(janela) {
            avisos.push(format!(
                "A janela de handle {janela:X} tem {} camada(s) congelada(s) no DXF, mas não existe \
                 no documento lido; as camadas ficaram de fora.",
                camadas.len()
            ));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Entidade2D, GrupoDxf};

    #[test]
    fn codigos_e_nomes_das_versoes() {
        let codigos: Vec<&str> = VersaoDwg::TODAS.iter().map(|v| v.codigo()).collect();
        assert_eq!(codigos, ["AC1015", "AC1024", "AC1027", "AC1032"]);
        let nomes: Vec<&str> = VersaoDwg::TODAS.iter().map(|v| v.nome()).collect();
        assert_eq!(nomes, ["2000", "2010", "2013", "2018"]);
        assert_eq!(VersaoDwg::R2000.versao_acadrust(), DxfVersion::AC1015);
        assert_eq!(VersaoDwg::R2010.versao_acadrust(), DxfVersion::AC1024);
        assert_eq!(VersaoDwg::R2013.versao_acadrust(), DxfVersion::AC1027);
        assert_eq!(VersaoDwg::R2018.versao_acadrust(), DxfVersion::AC1032);
    }

    #[test]
    fn extrai_341_com_crlf() {
        let dxf = b"0\r\nSECTION\r\n2\r\nENTITIES\r\n0\r\nVIEWPORT\r\n5\r\nA1\r\n330\r\n1F\r\n\
                    341\r\nB2\r\n341\r\nC3\r\n0\r\nENDSEC\r\n0\r\nEOF\r\n";
        assert_eq!(
            camadas_congeladas_por_janela(dxf),
            vec![(0xA1, vec![0xB2, 0xC3])]
        );
    }

    #[test]
    fn extrai_341_com_lf_e_codigo_com_espacos() {
        let dxf = b"0\nVIEWPORT\n5\nA1\n  341  \n  B2 \n0\nEOF\n";
        assert_eq!(camadas_congeladas_por_janela(dxf), vec![(0xA1, vec![0xB2])]);
    }

    #[test]
    fn ignora_341_fora_de_viewport() {
        let dxf = b"0\nLAYER\n5\nB2\n341\nC3\n0\nVIEWPORT\n5\nA1\n0\nEOF\n";
        assert_eq!(camadas_congeladas_por_janela(dxf), vec![(0xA1, vec![])]);
    }

    #[test]
    fn separa_duas_janelas() {
        let dxf = b"0\nVIEWPORT\n5\nA1\n341\nB2\n0\nVIEWPORT\n5\nA2\n341\nC3\n341\nD4\n0\nEOF\n";
        assert_eq!(
            camadas_congeladas_por_janela(dxf),
            vec![(0xA1, vec![0xB2]), (0xA2, vec![0xC3, 0xD4])]
        );
    }

    #[test]
    fn linha_final_sem_valor_nao_quebra() {
        let dxf = b"0\nVIEWPORT\n5\nA1\n341\nB2\n341";
        assert_eq!(camadas_congeladas_por_janela(dxf), vec![(0xA1, vec![0xB2])]);
        assert_eq!(camadas_congeladas_por_janela(b"0\nVIEWPORT\n5"), vec![]);
        assert_eq!(camadas_congeladas_por_janela(b""), vec![]);
    }

    fn opcoes_sem_trava() -> crate::Opcoes {
        crate::Opcoes {
            leituras_simultaneas_maximas: usize::MAX,
            ..crate::Opcoes::default()
        }
    }

    fn janela(numero: i32, centro_x: f64, camadas: &[&str]) -> Forma2D {
        Forma2D::Janela(modelo::Janela {
            centro: modelo::Vetor3D::novo(centro_x, 80.0, 0.0),
            largura: 150.0,
            altura: 100.0,
            numero,
            centro_vista: modelo::Vetor3D::novo(500.0, 250.0, 0.0),
            altura_vista: 1000.0,
            camadas_congeladas: camadas.iter().map(|c| c.to_string()).collect(),
            ..modelo::Janela::default()
        })
    }

    /// Duas janelas na mesma folha: a 2 congela `Paredes` e a 3 congela `Cotas`.
    fn documento_duas_janelas() -> Documento2D {
        let mut d = Documento2D::novo();
        d.camadas.push(modelo::Camada::nova("Paredes"));
        d.camadas.push(modelo::Camada::nova("Cotas"));
        let mut folha = modelo::Folha::nova("Planta");
        folha
            .entidades
            .push(Entidade2D::nova(janela(2, 100.0, &["Paredes"])));
        folha
            .entidades
            .push(Entidade2D::nova(janela(3, 300.0, &["Cotas"])));
        d.folhas.push(folha);
        d.folha_ativa = Some(0);
        d
    }

    /// Nomes das camadas congeladas na janela de número `numero`, lidas pelo handle no documento.
    fn congeladas_na_janela(doc: &CadDocument, numero: i16) -> Option<Vec<String>> {
        let vista = doc.entities().find_map(|e| match e {
            EntityType::Viewport(v) if v.id == numero => Some(v),
            _ => None,
        })?;
        let mut nomes: Vec<String> = vista
            .frozen_layers
            .iter()
            .filter_map(|h| {
                doc.layers
                    .iter()
                    .find(|c| c.handle == *h)
                    .map(|c| c.name.clone())
            })
            .collect();
        nomes.sort();
        Some(nomes)
    }

    #[test]
    fn camada_congelada_so_na_janela_certa_ida_ate_o_dwg() {
        let d = documento_duas_janelas();
        for versao in VersaoDwg::TODAS {
            let gravado = gravar_dwg_sem_protecao(&d, versao).expect("gravação do DWG");
            let lido =
                crate::ler_bytes(gravado.bytes, &opcoes_sem_trava()).expect("leitura do DWG");
            assert_eq!(
                congeladas_na_janela(&lido.documento, 2),
                Some(vec!["Paredes".to_string()]),
                "versão {}",
                versao.nome()
            );
            assert_eq!(
                congeladas_na_janela(&lido.documento, 3),
                Some(vec!["Cotas".to_string()]),
                "versão {}",
                versao.nome()
            );
        }
    }

    #[test]
    fn sem_o_complemento_a_camada_congelada_some() {
        let d = documento_duas_janelas();
        let ponte = montar_ponte(&d, VersaoDwg::R2018).expect("ponte");
        assert_eq!(
            congeladas_na_janela(&ponte.documento, 2),
            Some(vec!["Paredes".to_string()])
        );
        let leitor =
            DxfReader::from_reader(Cursor::new(ponte.dxf.clone())).expect("DXF abre na acadrust");
        let cru = leitor.read().expect("DXF lido pela acadrust");
        assert_eq!(congeladas_na_janela(&cru, 2), Some(vec![]));
        assert_eq!(congeladas_na_janela(&cru, 3), Some(vec![]));
    }

    #[test]
    fn avisa_janela_que_nao_existe_no_documento() {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let dxf = b"0\nVIEWPORT\n5\nA1\n341\nB2\n0\nEOF\n";
        let mut avisos = Vec::new();
        complementar_camadas_congeladas(&mut doc, dxf, &mut avisos);
        assert_eq!(avisos.len(), 1, "avisos: {avisos:?}");
        assert!(
            avisos[0].contains("não existe no documento lido"),
            "{avisos:?}"
        );
    }

    #[test]
    fn avisa_camada_que_nao_existe_no_documento() {
        let mut doc = CadDocument::with_version(DxfVersion::AC1032);
        let mut vista = EntityType::Viewport(Box::default());
        vista.common_mut().handle = Handle::new(0xA1);
        doc.add_entity(vista).expect("janela de teste");
        let dxf = b"0\nVIEWPORT\n5\nA1\n341\nB2\n0\nEOF\n";
        let mut avisos = Vec::new();
        complementar_camadas_congeladas(&mut doc, dxf, &mut avisos);
        assert_eq!(avisos.len(), 1, "avisos: {avisos:?}");
        assert!(
            avisos[0].contains("não existe no documento lido"),
            "{avisos:?}"
        );
    }

    /// Comportamento medido da `acadrust`: o DXF guarda `x^ 2`, mas a leitura devolve `x^2`
    /// (o `^ ` vira `^`, a linha da tabela de diferenças aceitas). `x^2` passa igual.
    #[test]
    fn x_elevado_passa_pela_ponte() {
        let mut d = Documento2D::novo();
        for valor in ["x^2", "x^ 2"] {
            d.modelo
                .push(Entidade2D::nova(Forma2D::Texto(modelo::Texto {
                    valor: valor.to_string(),
                    ..modelo::Texto::default()
                })));
        }
        let textos_de = |doc: &CadDocument| -> Vec<String> {
            doc.entities()
                .filter_map(|e| match e {
                    EntityType::Text(t) => Some(t.value.clone()),
                    _ => None,
                })
                .collect()
        };
        let esperado = vec!["x^2".to_string(), "x^2".to_string()];
        let ponte = montar_ponte(&d, VersaoDwg::R2018).expect("ponte");
        assert!(
            ponte.dxf.windows(4).any(|w| w == b"x^ 2"),
            "o DXF gerado deve trazer `x^ 2`"
        );
        assert_eq!(textos_de(&ponte.documento), esperado);
        let gravado = gravar_dwg_sem_protecao(&d, VersaoDwg::R2018).expect("gravação do DWG");
        let lido = crate::ler_bytes(gravado.bytes, &opcoes_sem_trava()).expect("leitura do DWG");
        assert_eq!(textos_de(&lido.documento), esperado);
    }

    const AVISO_COR_CAMADA: &str = "1 camada(s) com cor RGB gravada(s) com a cor de tabela.";
    const AVISO_COR_ATRIBUTO: &str = "1 atributo(s) com cor RGB gravado(s) com a cor de tabela.";
    const AVISO_CONGELADA: &str =
        "1 camada(s) congelada(s) em janela não existe(m) no desenho e ficou(aram) de fora.";
    const AVISO_SPLINE: &str = "1 curva(s) spline gravada(s) pela forma exata (pontos de controle); os pontos de ajuste ficam de fora.";
    const AVISO_PERIODICA: &str =
        "1 curva(s) spline periódica(s) gravada(s) como fechada(s); a forma é a mesma.";

    #[test]
    fn avisa_camada_e_atributo_com_cor_rgb() {
        let mut d = Documento2D::novo();
        let mut camada = modelo::Camada::nova("Móveis");
        camada.cor_rgb = Some(0xFF8800);
        d.camadas.push(camada);
        d.blocos.push(modelo::Bloco::novo("Balcão"));
        let atributo = modelo::Atributo {
            comuns: modelo::Propriedades {
                cor_rgb: Some(0x00FF00),
                ..modelo::Propriedades::default()
            },
            etiqueta: "NOME".into(),
            ..modelo::Atributo::default()
        };
        let insercao = modelo::Insercao {
            nome_bloco: "Balcão".into(),
            atributos: vec![atributo],
            ..modelo::Insercao::default()
        };
        d.modelo.push(Entidade2D::nova(Forma2D::Insercao(insercao)));
        let ponte = montar_ponte(&d, VersaoDwg::R2018).expect("ponte");
        assert!(
            ponte.avisos.iter().any(|a| a == AVISO_COR_CAMADA),
            "{:?}",
            ponte.avisos
        );
        assert!(
            ponte.avisos.iter().any(|a| a == AVISO_COR_ATRIBUTO),
            "{:?}",
            ponte.avisos
        );
    }

    #[test]
    fn sem_cor_rgb_nao_avisa_cor() {
        let d = documento_duas_janelas();
        let ponte = montar_ponte(&d, VersaoDwg::R2018).expect("ponte");
        assert!(
            !ponte.avisos.iter().any(|a| a.contains("cor RGB")),
            "{:?}",
            ponte.avisos
        );
    }

    #[test]
    fn avisa_camada_congelada_que_nao_existe_no_desenho() {
        let mut d = documento_duas_janelas();
        // `paredes` em minúsculas existe como `Paredes`: só `Fantasma` conta.
        d.folhas[0]
            .entidades
            .push(Entidade2D::nova(janela(4, 500.0, &["Fantasma", "paredes"])));
        let ponte = montar_ponte(&d, VersaoDwg::R2018).expect("ponte");
        assert!(
            ponte.avisos.iter().any(|a| a == AVISO_CONGELADA),
            "{:?}",
            ponte.avisos
        );
    }

    #[test]
    fn sem_camada_congelada_ausente_nao_avisa() {
        let d = documento_duas_janelas();
        let ponte = montar_ponte(&d, VersaoDwg::R2018).expect("ponte");
        assert!(
            !ponte
                .avisos
                .iter()
                .any(|a| a.contains("congelada(s) em janela")),
            "{:?}",
            ponte.avisos
        );
    }

    const NOS_CUBICA: [f64; 8] = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    const CONTROLE: [[f64; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [10.0, 20.0, 0.0],
        [30.0, 20.0, 0.0],
        [40.0, 0.0, 0.0],
    ];
    const AJUSTE: [[f64; 3]; 3] = [[5.0, 10.0, 0.0], [20.0, 12.0, 0.0], [35.0, 10.0, 0.0]];

    /// Grupos de um ponto por vez: `base`, `base + 10` e `base + 20` (x, y, z).
    fn pontos_em_grupos(base: i32, pontos: &[[f64; 3]]) -> Vec<GrupoDxf> {
        pontos
            .iter()
            .flat_map(|p| {
                (0..3usize)
                    .map(move |eixo| GrupoDxf::novo(base + 10 * eixo as i32, p[eixo].to_string()))
            })
            .collect()
    }

    /// SPLINE guardada com grau, nós, pontos de controle (10) e de ajuste (11).
    fn spline_guardada(
        grau: i32,
        nos: &[f64],
        controle: &[[f64; 3]],
        ajuste: &[[f64; 3]],
    ) -> Forma2D {
        spline_com(8, &[], grau, nos, controle, ajuste)
    }

    /// SPLINE guardada com os sinalizadores (grupo 70), os pesos (grupo 41, um por ponto de
    /// controle quando não vazio) e o resto de `spline_guardada`.
    fn spline_com(
        sinalizadores: i32,
        pesos: &[f64],
        grau: i32,
        nos: &[f64],
        controle: &[[f64; 3]],
        ajuste: &[[f64; 3]],
    ) -> Forma2D {
        let mut grupos = vec![
            GrupoDxf::novo(70, sinalizadores.to_string()),
            GrupoDxf::novo(71, grau.to_string()),
            GrupoDxf::novo(72, nos.len().to_string()),
            GrupoDxf::novo(73, controle.len().to_string()),
            GrupoDxf::novo(74, ajuste.len().to_string()),
        ];
        grupos.extend(nos.iter().map(|n| GrupoDxf::novo(40, n.to_string())));
        grupos.extend(pesos.iter().map(|p| GrupoDxf::novo(41, p.to_string())));
        grupos.extend(pontos_em_grupos(10, controle));
        grupos.extend(pontos_em_grupos(11, ajuste));
        Forma2D::Guardada {
            tipo: "SPLINE".into(),
            grupos,
        }
    }

    fn documento_com_spline(forma: Forma2D) -> Documento2D {
        let mut d = Documento2D::novo();
        d.modelo.push(Entidade2D::nova(forma));
        d
    }

    /// Nós, pontos de controle e pontos de ajuste da primeira spline do documento.
    fn partes_da_spline(doc: &CadDocument) -> (Vec<f64>, Vec<[f64; 3]>, Vec<[f64; 3]>) {
        let spline = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Spline(s) => Some(s),
                _ => None,
            })
            .expect("spline no documento");
        (
            spline.knots.clone(),
            spline
                .control_points
                .iter()
                .map(|p| [p.x, p.y, p.z])
                .collect(),
            spline.fit_points.iter().map(|p| [p.x, p.y, p.z]).collect(),
        )
    }

    /// A primeira spline do documento.
    fn spline_de(doc: &CadDocument) -> &acadrust::entities::Spline {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Spline(s) => Some(s),
                _ => None,
            })
            .expect("spline no documento")
    }

    fn perto_de(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1e-9)
    }

    fn pontos_perto(a: &[[f64; 3]], b: &[[f64; 3]]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(p, q)| perto_de(p, q))
    }

    #[test]
    fn spline_com_ajuste_e_controle_sai_pela_forma_exata() {
        let d = documento_com_spline(spline_guardada(3, &NOS_CUBICA, &CONTROLE, &AJUSTE));
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&d, versao).expect("ponte");
            let (nos, controle, ajuste) = partes_da_spline(&ponte.documento);
            assert!(ajuste.is_empty(), "versão {}", versao.nome());
            assert!(perto_de(&nos, &NOS_CUBICA), "versão {}", versao.nome());
            assert!(
                pontos_perto(&controle, &CONTROLE),
                "versão {}",
                versao.nome()
            );
            assert!(
                ponte.avisos.iter().any(|a| a == AVISO_SPLINE),
                "versão {}: {:?}",
                versao.nome(),
                ponte.avisos
            );

            let gravado = gravar_dwg_sem_protecao(&d, versao).expect("gravação do DWG");
            let lido =
                crate::ler_bytes(gravado.bytes, &opcoes_sem_trava()).expect("leitura do DWG");
            let (nos, controle, _) = partes_da_spline(&lido.documento);
            assert!(perto_de(&nos, &NOS_CUBICA), "versão {}", versao.nome());
            assert!(
                pontos_perto(&controle, &CONTROLE),
                "versão {}",
                versao.nome()
            );
        }
    }

    #[test]
    fn spline_so_de_ajuste_mantem_os_pontos_de_ajuste() {
        let d = documento_com_spline(spline_guardada(3, &[], &[], &AJUSTE));
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&d, versao).expect("ponte");
            let (_, controle, ajuste) = partes_da_spline(&ponte.documento);
            assert!(controle.is_empty(), "versão {}", versao.nome());
            assert!(pontos_perto(&ajuste, &AJUSTE), "versão {}", versao.nome());
            assert!(
                !ponte.avisos.iter().any(|a| a.contains("pela forma exata")),
                "versão {}: {:?}",
                versao.nome(),
                ponte.avisos
            );

            let gravado = gravar_dwg_sem_protecao(&d, versao).expect("gravação do DWG");
            let lido =
                crate::ler_bytes(gravado.bytes, &opcoes_sem_trava()).expect("leitura do DWG");
            let (_, controle, ajuste) = partes_da_spline(&lido.documento);
            assert!(controle.is_empty(), "versão {}", versao.nome());
            assert!(pontos_perto(&ajuste, &AJUSTE), "versão {}", versao.nome());
        }
    }

    #[test]
    fn spline_periodica_de_nos_presos_volta_fechada() {
        // Bit 2 do grupo 70: periódica. Nós presos (4 iguais no início e no fim, grau 3).
        let d = documento_com_spline(spline_com(2, &[], 3, &NOS_CUBICA, &CONTROLE, &[]));
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&d, versao).expect("ponte");
            assert!(
                ponte.avisos.iter().any(|a| a == AVISO_PERIODICA),
                "versão {}: {:?}",
                versao.nome(),
                ponte.avisos
            );

            let gravado = gravar_dwg_sem_protecao(&d, versao).expect("gravação do DWG");
            let lido =
                crate::ler_bytes(gravado.bytes, &opcoes_sem_trava()).expect("leitura do DWG");
            let (nos, controle, _) = partes_da_spline(&lido.documento);
            assert!(perto_de(&nos, &NOS_CUBICA), "versão {}", versao.nome());
            assert!(
                pontos_perto(&controle, &CONTROLE),
                "versão {}",
                versao.nome()
            );
            let s = spline_de(&lido.documento);
            assert!(
                s.flags.closed && !s.flags.periodic,
                "versão {}: fechada {}, periódica {}",
                versao.nome(),
                s.flags.closed,
                s.flags.periodic
            );
            if matches!(versao, VersaoDwg::R2013 | VersaoDwg::R2018) {
                assert_eq!(s.dwg_flags1 & 13, 0, "versão {}", versao.nome());
                assert_eq!(s.knot_parameterization, 15, "versão {}", versao.nome());
            }
        }
    }

    #[test]
    fn spline_com_pesos_em_numero_errado_nao_e_tocada() {
        // Quatro pontos de controle e dois pesos: a quantidade não bate, então a spline fica como veio.
        let pesos = [1.0, 1.0];
        let d = documento_com_spline(spline_com(2, &pesos, 3, &NOS_CUBICA, &CONTROLE, &AJUSTE));
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&d, versao).expect("ponte");
            let s = spline_de(&ponte.documento);
            assert!(!s.fit_points.is_empty(), "versão {}", versao.nome());
            assert!(
                s.flags.periodic && !s.flags.closed,
                "versão {}",
                versao.nome()
            );
            assert!(
                !ponte
                    .avisos
                    .iter()
                    .any(|a| a.contains("pela forma exata") || a.contains("periódica")),
                "versão {}: {:?}",
                versao.nome(),
                ponte.avisos
            );
        }
    }

    #[test]
    fn coordenada_nan_vira_erro_de_dxf() {
        let mut d = Documento2D::novo();
        let inicio = modelo::Vetor3D::novo(f64::NAN, 0.0, 0.0);
        let linha = modelo::Linha {
            inicio,
            fim: modelo::Vetor3D::novo(1.0, 1.0, 0.0),
        };
        d.modelo.push(Entidade2D::nova(Forma2D::Linha(linha)));
        assert!(
            matches!(
                montar_ponte(&d, VersaoDwg::R2018),
                Err(ErroGravacao::Dxf(_))
            ),
            "NaN deve virar erro do gravador de DXF"
        );
    }
}
