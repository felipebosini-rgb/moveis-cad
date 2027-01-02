//! Tela "Exportar para fabricação": a cola entre o Slint (`ui/exportacao.slint`), o disco e o
//! pacote `fabricacao`.
//!
//! A lógica de verdade (catálogo de perfis, travas, geração) mora em `fabricacao`. Aqui:
//! - a pasta dos perfis da empresa, dentro da pasta de configuração (a de `configuracao_disco`);
//! - [`TelaDeExportacao`], o estado da tela sem nada de Slint (testado);
//! - as conversões para o modelo da interface (linhas, edição do perfil, brocas, data);
//! - a máquina CNC do perfil (importar, salvar, a linha dela) fica em [`crate::maquina_ui`];
//! - [`ligar`], que liga os callbacks da global `Exportacao` à janela e ao projeto aberto.

use crate::acervo_tela;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use catalogo::CatalogoDaEmpresa;
use catalogo::empresa::{SISTEMA_MARCENARIA_APP, chave_do_sistema, e_marcenaria_app};
use editor::{ErroEdicao, ResumoDosCodigos, Sessao};
use fabricacao::perfil::{
    ArquivoPor, CampoColuna, Canto, Codificacao, Coluna, ConfigUsinagem, ErroPerfil,
    FerramentaRasgo, FitaComo, LadoDaPeca, MedidaEnviada, MomentoDaUsinagem, OrigemPeca, Perfil,
    PrimeiroLado, SeparadorColunas, SeparadorDecimal, SituacaoDoTeste, TextosDaLista, UnidadeDxf,
    VersaoDxf,
};
use fabricacao::perfis_da_empresa::{CatalogoDePerfis, ErroCatalogo};
use fabricacao::sessao_de_exportacao::{
    LinhaDaTela, Motivo, ResultadoDaExportacao, SessaoDeExportacao,
};
use fabricacao::verificacao::{Nivel, Saidas};
use fabricacao::{ArquivoDeMaquina, PerfilDoArquivo};
use fabricacao::{
    PecaFabricacao, VersaoDoMovel, ferragens_do_projeto, lista_de_versoes, pecas_do_projeto,
    primeiras_linhas,
};
use modelo::{Face, Medida, Projeto};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::catalogo_ui::data_para_tela;
use crate::perfil_dxf_ui::faz_furo_de_borda;
use crate::{
    ColunaDoPerfil, EdicaoPerfil, Estado, Exportacao, Janela, LinhaDaPrevia, LinhaDaVersao,
    LinhaExportacao, NotasDoPerfil, caminho_ui, configuracao_disco, maquina_ui,
};

/// Nome da subpasta dos perfis da empresa, dentro da pasta de configuração.
pub const SUBPASTA_DOS_PERFIS: &str = "perfis";

/// A pasta dos perfis da empresa dentro de uma pasta de configuração.
pub fn pasta_dos_perfis_em(pasta_de_configuracao: &Path) -> PathBuf {
    pasta_de_configuracao.join(SUBPASTA_DOS_PERFIS)
}

/// A pasta dos perfis da empresa deste usuário (`<configuração>/perfis`). `None` quando o sistema
/// não diz onde fica a configuração: a tela usa só os perfis de fábrica.
pub fn pasta_dos_perfis_da_empresa() -> Option<PathBuf> {
    configuracao_disco::pasta_de_configuracao().map(|p| pasta_dos_perfis_em(&p))
}

/// Carrega o catálogo (fábrica + empresa). Sem pasta de configuração, só os de fábrica.
pub fn carregar_catalogo() -> CatalogoDePerfis {
    match pasta_dos_perfis_da_empresa() {
        Some(pasta) => CatalogoDePerfis::carregar_de(&pasta),
        None => CatalogoDePerfis::novo(),
    }
}

// ------------------------------------------------------------------------------------------
// Conversões e leitura de campos (sem Slint de pé: testadas abaixo).
// ------------------------------------------------------------------------------------------

/// Data `AAAA-MM-DD` de um instante no fuso dado (o dia civil naquele fuso).
pub fn data_aaaa_mm_dd<Tz: chrono::TimeZone>(instante: SystemTime, fuso: &Tz) -> String {
    chrono::DateTime::<chrono::Utc>::from(instante)
        .with_timezone(fuso)
        .date_naive()
        .to_string()
}

/// A data de hoje no fuso do computador (com horário de verão, se houver), como `AAAA-MM-DD`.
/// É a que vai para o resumo e para o nome da pasta da exportação: no Brasil, uma exportação
/// às 22h de 4 de dezembro sai datada de 4 e não de 5.
pub fn data_da_exportacao() -> String {
    data_aaaa_mm_dd(SystemTime::now(), &chrono::Local)
}

/// 0 erro, 1 aviso, 2 informação (o que a tela espera em `nivel`).
pub fn nivel_da_tela(n: Nivel) -> i32 {
    match n {
        Nivel::Erro => 0,
        Nivel::Aviso => 1,
        Nivel::Informacao => 2,
    }
}

/// Uma linha da conferência no modelo da interface.
pub fn linha_para_ui(l: &LinhaDaTela) -> LinhaExportacao {
    LinhaExportacao {
        nivel: nivel_da_tela(l.nivel),
        codigo: l.codigo.into(),
        numero_peca: l.numero_peca.clone().unwrap_or_default().into(),
        mensagem: l.mensagem.as_str().into(),
        pede_ciencia: l.pede_ciencia,
        aceito: l.aceito,
        tem_peca: l.chapa.is_some() && l.movel.is_some(),
        tem_ferragem: l.codigo == "FB009" && l.ferragem.is_some(),
    }
}

fn versao_para_ui(versao: VersaoDoMovel) -> LinhaDaVersao {
    LinhaDaVersao {
        numero: versao.numero.into(),
        nome: versao.nome.into(),
        codigo: versao.codigo.into(),
    }
}

/// Lê um número em milímetros escrito como `5`, `5,5` ou `5.5`.
pub fn ler_mm(texto: &str, campo: &str) -> Result<Medida, String> {
    let t = texto.trim().replace(',', ".");
    let v: f64 = t
        .parse()
        .map_err(|_| format!("{campo}: \"{}\" não é um número", texto.trim()))?;
    if !v.is_finite() || v < 0.0 {
        return Err(format!("{campo}: use um número de zero para cima"));
    }
    Medida::de_mm(v).ok_or_else(|| format!("{campo}: valor grande demais"))
}

/// O número em milímetros como a tela o mostra (`5`, `5,5`).
pub fn texto_de_mm(m: Medida) -> String {
    format!("{}", m.mm()).replace('.', ",")
}

/// Lê a lista de brocas "5; 8; 15; 35". Com `;` o separador é o `;`; sem `;` é o espaço. A
/// vírgula **nunca** separa: é o decimal ("5,8" é uma broca de 5,8 mm; "5,8,15" é erro).
/// Lista vazia = qualquer diâmetro.
pub fn interpretar_brocas(texto: &str) -> Result<Vec<Medida>, String> {
    let separador = if texto.contains(';') { ';' } else { ' ' };
    let mut brocas = Vec::new();
    for parte in texto
        .split(separador)
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let m = ler_mm(parte, "brocas")?;
        if m <= Medida::ZERO {
            return Err("brocas: o diâmetro precisa ser maior que zero".to_owned());
        }
        brocas.push(m);
    }
    Ok(brocas)
}

/// Como a lista foi lida, para a tela mostrar: "2 brocas: 5 mm e 8 mm" / "qualquer diâmetro".
pub fn descricao_das_brocas(brocas: &[Medida]) -> String {
    match brocas {
        [] => "nenhuma broca na lista: vale qualquer diâmetro".to_owned(),
        [b] => format!("1 broca: {} mm", texto_de_mm(*b)),
        _ => format!(
            "{} brocas: {} mm",
            brocas.len(),
            brocas
                .iter()
                .map(|b| texto_de_mm(*b))
                .collect::<Vec<_>>()
                .join(" / ")
        ),
    }
}

/// As brocas como "5; 8; 15; 35".
pub fn texto_das_brocas(brocas: &[Medida]) -> String {
    brocas
        .iter()
        .map(|b| texto_de_mm(*b))
        .collect::<Vec<_>>()
        .join("; ")
}

fn indice_do_separador(s: SeparadorColunas) -> i32 {
    match s {
        SeparadorColunas::PontoEVirgula => 0,
        SeparadorColunas::Virgula => 1,
        SeparadorColunas::Tabulacao => 2,
    }
}

fn separador_do_indice(i: i32) -> SeparadorColunas {
    match i {
        1 => SeparadorColunas::Virgula,
        2 => SeparadorColunas::Tabulacao,
        _ => SeparadorColunas::PontoEVirgula,
    }
}

fn indice_da_fita(f: FitaComo) -> i32 {
    match f {
        FitaComo::Nome => 0,
        FitaComo::Codigo => 1,
        FitaComo::Simbolo => 2,
    }
}

fn fita_do_indice(i: i32) -> FitaComo {
    match i {
        1 => FitaComo::Codigo,
        2 => FitaComo::Simbolo,
        _ => FitaComo::Nome,
    }
}

// Índice fora da lista vale a primeira opção, como em `separador_do_indice` e `fita_do_indice`.

fn indice_do_decimal(s: SeparadorDecimal) -> i32 {
    match s {
        SeparadorDecimal::Virgula => 0,
        SeparadorDecimal::Ponto => 1,
    }
}

fn decimal_do_indice(i: i32) -> SeparadorDecimal {
    match i {
        1 => SeparadorDecimal::Ponto,
        _ => SeparadorDecimal::Virgula,
    }
}

fn indice_da_medida(m: MedidaEnviada) -> i32 {
    match m {
        MedidaEnviada::Corte => 0,
        MedidaEnviada::Final => 1,
    }
}

fn medida_do_indice(i: i32) -> MedidaEnviada {
    match i {
        1 => MedidaEnviada::Final,
        _ => MedidaEnviada::Corte,
    }
}

fn indice_do_primeiro_lado(p: PrimeiroLado) -> i32 {
    match p {
        PrimeiroLado::Comprimento => 0,
        PrimeiroLado::SentidoDoVeio => 1,
    }
}

fn primeiro_lado_do_indice(i: i32) -> PrimeiroLado {
    match i {
        1 => PrimeiroLado::SentidoDoVeio,
        _ => PrimeiroLado::Comprimento,
    }
}

/// Os sete modelos de nome de camada do DXF, com o nome que a tela mostra, na ordem da aba.
pub(crate) const CAMADAS: [(&str, &str); 7] = [
    ("furo_face", "Furo de face"),
    ("furo_escareado", "Furo escareado"),
    ("furo_borda", "Furo de borda"),
    ("rasgo", "Rasgo"),
    ("rebaixo", "Rebaixo"),
    ("recorte", "Recorte"),
    ("contorno", "Contorno"),
];

// Os pares de índice do DXF seguem o molde acima: índice fora da lista vale a primeira opção.

pub(crate) fn indice_da_versao_dxf(v: VersaoDxf) -> i32 {
    match v {
        VersaoDxf::R12 => 0,
        VersaoDxf::R2000 => 1,
    }
}

pub(crate) fn versao_dxf_do_indice(i: i32) -> VersaoDxf {
    match i {
        1 => VersaoDxf::R2000,
        _ => VersaoDxf::R12,
    }
}

pub(crate) fn indice_da_unidade(u: UnidadeDxf) -> i32 {
    match u {
        UnidadeDxf::Milimetro => 0,
        UnidadeDxf::Centimetro => 1,
        UnidadeDxf::Polegada => 2,
    }
}

pub(crate) fn unidade_do_indice(i: i32) -> UnidadeDxf {
    match i {
        1 => UnidadeDxf::Centimetro,
        2 => UnidadeDxf::Polegada,
        _ => UnidadeDxf::Milimetro,
    }
}

pub(crate) fn indice_do_canto(c: Canto) -> i32 {
    match c {
        Canto::InferiorEsquerdo => 0,
        Canto::InferiorDireito => 1,
        Canto::SuperiorEsquerdo => 2,
        Canto::SuperiorDireito => 3,
    }
}

pub(crate) fn canto_do_indice(i: i32) -> Canto {
    match i {
        1 => Canto::InferiorDireito,
        2 => Canto::SuperiorEsquerdo,
        3 => Canto::SuperiorDireito,
        _ => Canto::InferiorEsquerdo,
    }
}

pub(crate) fn indice_do_eixo(l: LadoDaPeca) -> i32 {
    match l {
        LadoDaPeca::Comprimento => 0,
        LadoDaPeca::Largura => 1,
    }
}

pub(crate) fn eixo_do_indice(i: i32) -> LadoDaPeca {
    match i {
        1 => LadoDaPeca::Largura,
        _ => LadoDaPeca::Comprimento,
    }
}

pub(crate) fn indice_do_momento(m: MomentoDaUsinagem) -> i32 {
    match m {
        MomentoDaUsinagem::AntesDaFita => 0,
        MomentoDaUsinagem::DepoisDaFita => 1,
    }
}

pub(crate) fn momento_do_indice(i: i32) -> MomentoDaUsinagem {
    match i {
        1 => MomentoDaUsinagem::DepoisDaFita,
        _ => MomentoDaUsinagem::AntesDaFita,
    }
}

pub(crate) fn indice_do_rasgo(f: FerramentaRasgo) -> i32 {
    match f {
        FerramentaRasgo::Fresa => 0,
        FerramentaRasgo::Serra => 1,
    }
}

pub(crate) fn rasgo_do_indice(i: i32) -> FerramentaRasgo {
    match i {
        1 => FerramentaRasgo::Serra,
        _ => FerramentaRasgo::Fresa,
    }
}

/// A virada segue a ordem da tela (largura, depois comprimento), que não é a da origem do DXF.
pub(crate) fn indice_da_virada(l: LadoDaPeca) -> i32 {
    match l {
        LadoDaPeca::Largura => 0,
        LadoDaPeca::Comprimento => 1,
    }
}

pub(crate) fn virada_do_indice(i: i32) -> LadoDaPeca {
    match i {
        1 => LadoDaPeca::Comprimento,
        _ => LadoDaPeca::Largura,
    }
}

/// As faces da edição, na ordem da base: as que continuam marcadas ficam onde estavam, e as novas
/// vão no fim, na ordem de `Face::TODAS`. Assim, abrir e salvar sem mexer grava a lista igual.
fn faces_da_edicao(base: &[Face], marcadas: &[Face]) -> Vec<Face> {
    let mut faces: Vec<Face> = base
        .iter()
        .copied()
        .filter(|f| marcadas.contains(f))
        .collect();
    faces.extend(
        Face::TODAS
            .into_iter()
            .filter(|f| marcadas.contains(f) && !base.contains(f)),
    );
    faces
}

/// A usinagem da edição: a da `base` com só o rasgo, as faces, o furo de borda e a virada trocados.
pub(crate) fn usinagem_da_edicao(base: &ConfigUsinagem, e: &EdicaoPerfil) -> ConfigUsinagem {
    let marcas = [
        (e.face_principal, Face::Principal),
        (e.face_verso, Face::Verso),
        (e.face_c1, Face::C1),
        (e.face_c2, Face::C2),
        (e.face_l1, Face::L1),
        (e.face_l2, Face::L2),
    ];
    let marcadas: Vec<Face> = marcas
        .into_iter()
        .filter(|(marcada, _)| *marcada)
        .map(|(_, face)| face)
        .collect();
    let mut u = base.clone();
    u.rasgo = rasgo_do_indice(e.rasgo_com);
    u.faces_usinadas = faces_da_edicao(&base.faces_usinadas, &marcadas);
    u.aceita_furo_de_borda = e.furo_de_borda;
    u.virar_em_torno_de = virada_do_indice(e.virar);
    u
}

/// A chave com que a lista de "Sistema dos códigos" compara os sistemas: a de
/// [`chave_do_sistema`], com os dois nomes do Marcenaria App reunidos no nome da constante (como a
/// planilha faz ao ler).
fn chave_da_opcao(nome: &str) -> String {
    let chave = chave_do_sistema(nome);
    if e_marcenaria_app(&chave) {
        SISTEMA_MARCENARIA_APP.to_owned()
    } else {
        chave
    }
}

/// As escolhas da lista "Sistema dos códigos": primeiro `None` (o nome do catálogo, sem código),
/// depois a união dos sistemas do catálogo com o do perfil, em ordem pela chave e sem repetir
/// chave. Quando o catálogo e o perfil têm a mesma chave com outra grafia, vale a do catálogo.
pub fn opcoes_de_sistema(do_catalogo: &[String], do_perfil: Option<&str>) -> Vec<Option<String>> {
    let mut por_chave: BTreeMap<String, String> = BTreeMap::new();
    for nome in do_catalogo.iter().map(String::as_str).chain(do_perfil) {
        let chave = chave_da_opcao(nome);
        let grafia = if chave == SISTEMA_MARCENARIA_APP {
            SISTEMA_MARCENARIA_APP.to_owned()
        } else {
            nome.to_owned()
        };
        por_chave.entry(chave).or_insert(grafia);
    }
    std::iter::once(None)
        .chain(por_chave.into_values().map(Some))
        .collect()
}

/// O texto de uma escolha da lista "Sistema dos códigos".
pub fn rotulo_do_sistema(escolha: &Option<String>) -> String {
    match escolha {
        None => "Nome do catálogo (sem código)".to_owned(),
        Some(nome) if nome == SISTEMA_MARCENARIA_APP => "Marcenaria App".to_owned(),
        Some(nome) => nome.clone(),
    }
}

/// O índice, na lista, da escolha que o perfil usa (`None` do perfil = índice 0).
fn indice_do_sistema(opcoes: &[Option<String>], do_perfil: Option<&str>) -> i32 {
    let Some(atual) = do_perfil else { return 0 };
    let chave = chave_da_opcao(atual);
    let posicao = opcoes
        .iter()
        .position(|o| o.as_deref().is_some_and(|s| chave_da_opcao(s) == chave))
        .unwrap_or(0);
    i32::try_from(posicao).unwrap_or(0)
}

/// Os campos principais de um perfil, como a tela os edita. `sistemas` são as escolhas da lista
/// "Sistema dos códigos" (ver [`opcoes_de_sistema`]).
pub fn edicao_do_perfil(p: &Perfil, sistemas: &[Option<String>]) -> EdicaoPerfil {
    let s = &p.identificacao.saidas;
    let u = &p.usinagem;
    EdicaoPerfil {
        sistema: indice_do_sistema(sistemas, p.identificacao.sistema_codigo_externo.as_deref()),
        fita_como: indice_da_fita(p.lista.fita_como),
        nome: p.identificacao.nome.as_str().into(),
        lista: s.lista,
        etiquetas: s.etiquetas,
        dxf: s.dxf,
        plano: s.plano,
        orcamento: s.orcamento,
        chapas: s.chapas,
        gcode: s.gcode,
        tem_maquina: p.maquina.is_some(),
        casas: p.medidas.casas_decimais.to_string().into(),
        separador: indice_do_separador(p.lista.separador),
        serra: texto_de_mm(p.plano.espessura_serra).into(),
        brocas: texto_das_brocas(&p.usinagem.brocas).into(),
        decimal: indice_do_decimal(p.medidas.separador_decimal),
        medida: indice_da_medida(p.medidas.medida_enviada),
        primeiro_lado: indice_do_primeiro_lado(p.lista.primeiro_lado),
        titulos: p.lista.cabecalho,
        agrupar: p.lista.agrupar_iguais,
        ferragens: p.lista.incluir_ferragens,
        txt_veio_comprimento: p.lista.textos.veio_comprimento.as_str().into(),
        txt_veio_largura: p.lista.textos.veio_largura.as_str().into(),
        txt_veio_indiferente: p.lista.textos.veio_indiferente.as_str().into(),
        txt_tipo_chapa: p.lista.textos.tipo_chapa.as_str().into(),
        txt_tipo_fita: p.lista.textos.tipo_fita.as_str().into(),
        txt_tipo_outro: p.lista.textos.tipo_outro.as_str().into(),
        txt_tipo_ferragem: p.lista.textos.tipo_ferragem.as_str().into(),
        txt_simbolo_fita: p.lista.textos.simbolo_fita.as_str().into(),
        txt_chapa_com_veio: p.lista.textos.chapa_com_veio.as_str().into(),
        txt_chapa_sem_veio: p.lista.textos.chapa_sem_veio.as_str().into(),
        txt_pode_girar: p.lista.textos.pode_girar.as_str().into(),
        txt_nao_pode_girar: p.lista.textos.nao_pode_girar.as_str().into(),
        versao_dxf: indice_da_versao_dxf(u.versao_dxf),
        unidade: indice_da_unidade(u.unidade),
        canto: indice_do_canto(u.origem.canto),
        eixo_x: indice_do_eixo(u.origem.eixo_x),
        momento: indice_do_momento(u.momento),
        profundidade: u
            .profundidade_maxima
            .map(texto_de_mm)
            .unwrap_or_default()
            .into(),
        cam_furo_face: u.camadas.furo_face.as_str().into(),
        cam_furo_escareado: u.camadas.furo_escareado.as_str().into(),
        cam_furo_borda: u.camadas.furo_borda.as_str().into(),
        cam_rasgo: u.camadas.rasgo.as_str().into(),
        cam_rebaixo: u.camadas.rebaixo.as_str().into(),
        cam_recorte: u.camadas.recorte.as_str().into(),
        cam_contorno: u.camadas.contorno.as_str().into(),
        rasgo_com: indice_do_rasgo(u.rasgo),
        face_principal: u.faces_usinadas.contains(&Face::Principal),
        face_verso: u.faces_usinadas.contains(&Face::Verso),
        face_c1: u.faces_usinadas.contains(&Face::C1),
        face_c2: u.faces_usinadas.contains(&Face::C2),
        face_l1: u.faces_usinadas.contains(&Face::L1),
        face_l2: u.faces_usinadas.contains(&Face::L2),
        furo_de_borda: u.aceita_furo_de_borda,
        virar: indice_da_virada(u.virar_em_torno_de),
    }
}

/// Aplica a edição a uma cópia de `base`, sem conferir com `Perfil::validar`. Erro = textos para
/// mostrar (campos que não são número ou escolha que não existe). A prévia das colunas (F3b) usa
/// esta, porque mostra também o que ainda não vale. `sistemas` são as escolhas da lista, como em
/// [`edicao_do_perfil`]: o índice da edição é lido nelas.
pub fn montar_perfil(
    base: &Perfil,
    e: &EdicaoPerfil,
    sistemas: &[Option<String>],
) -> Result<Perfil, Vec<String>> {
    let mut erros = Vec::new();
    let mut p = base.clone();
    p.usinagem = usinagem_da_edicao(&base.usinagem, e);
    p.identificacao.nome = e.nome.trim().to_owned();
    match usize::try_from(e.sistema)
        .ok()
        .and_then(|i| sistemas.get(i))
    {
        Some(escolha) => p.identificacao.sistema_codigo_externo = escolha.clone(),
        None => erros.push("Sistema dos códigos: escolha o sistema de novo na lista.".to_owned()),
    }
    p.lista.fita_como = fita_do_indice(e.fita_como);
    p.identificacao.saidas.lista = e.lista;
    p.identificacao.saidas.etiquetas = e.etiquetas;
    p.identificacao.saidas.dxf = e.dxf;
    p.identificacao.saidas.plano = e.plano;
    p.identificacao.saidas.orcamento = e.orcamento;
    p.identificacao.saidas.chapas = e.chapas;
    p.identificacao.saidas.gcode = e.gcode;
    match e.casas.trim().parse::<u8>() {
        Ok(c) => p.medidas.casas_decimais = c,
        Err(_) => erros.push("Casas decimais: use um número inteiro de 0 a 3".to_owned()),
    }
    p.lista.separador = separador_do_indice(e.separador);
    match ler_mm(&e.serra, "espessura da serra") {
        Ok(m) => p.plano.espessura_serra = m,
        Err(m) => erros.push(m),
    }
    match interpretar_brocas(&e.brocas) {
        Ok(b) => p.usinagem.brocas = b,
        Err(m) => erros.push(m),
    }
    p.usinagem.versao_dxf = versao_dxf_do_indice(e.versao_dxf);
    p.usinagem.unidade = unidade_do_indice(e.unidade);
    p.usinagem.origem = OrigemPeca {
        canto: canto_do_indice(e.canto),
        eixo_x: eixo_do_indice(e.eixo_x),
    };
    p.usinagem.momento = momento_do_indice(e.momento);
    // Vazio é sem limite. Zero passa aqui e `Perfil::validar` recusa; negativo e texto, `ler_mm`.
    if e.profundidade.trim().is_empty() {
        p.usinagem.profundidade_maxima = None;
    } else {
        match ler_mm(&e.profundidade, "profundidade máxima") {
            Ok(m) => p.usinagem.profundidade_maxima = Some(m),
            Err(m) => erros.push(m),
        }
    }
    // O nome da camada é o que foi digitado: sem aparar nem converter (a regra do R12 é do `validar`).
    let c = &mut p.usinagem.camadas;
    c.furo_face = e.cam_furo_face.to_string();
    c.furo_escareado = e.cam_furo_escareado.to_string();
    c.furo_borda = e.cam_furo_borda.to_string();
    c.rasgo = e.cam_rasgo.to_string();
    c.rebaixo = e.cam_rebaixo.to_string();
    c.recorte = e.cam_recorte.to_string();
    c.contorno = e.cam_contorno.to_string();
    p.medidas.separador_decimal = decimal_do_indice(e.decimal);
    p.medidas.medida_enviada = medida_do_indice(e.medida);
    p.lista.primeiro_lado = primeiro_lado_do_indice(e.primeiro_lado);
    p.lista.cabecalho = e.titulos;
    p.lista.agrupar_iguais = e.agrupar;
    p.lista.incluir_ferragens = e.ferragens;
    // Textos como vieram da tela: sem aparar, porque espaço nas pontas é do que o usuário escreveu.
    let t: &mut TextosDaLista = &mut p.lista.textos;
    t.veio_comprimento = e.txt_veio_comprimento.to_string();
    t.veio_largura = e.txt_veio_largura.to_string();
    t.veio_indiferente = e.txt_veio_indiferente.to_string();
    t.tipo_chapa = e.txt_tipo_chapa.to_string();
    t.tipo_fita = e.txt_tipo_fita.to_string();
    t.tipo_outro = e.txt_tipo_outro.to_string();
    t.tipo_ferragem = e.txt_tipo_ferragem.to_string();
    t.simbolo_fita = e.txt_simbolo_fita.to_string();
    t.chapa_com_veio = e.txt_chapa_com_veio.to_string();
    t.chapa_sem_veio = e.txt_chapa_sem_veio.to_string();
    t.pode_girar = e.txt_pode_girar.to_string();
    t.nao_pode_girar = e.txt_nao_pode_girar.to_string();
    if erros.is_empty() { Ok(p) } else { Err(erros) }
}

/// Aplica a edição e confere o resultado com `Perfil::validar`: o que a tela grava. Erro = textos
/// para mostrar ao usuário (campos que não são número e problemas de `Perfil::validar`).
pub fn perfil_da_edicao(
    base: &Perfil,
    e: &EdicaoPerfil,
    sistemas: &[Option<String>],
) -> Result<Perfil, Vec<String>> {
    let p = montar_perfil(base, e, sistemas)?;
    let problemas = p.validar();
    if !problemas.is_empty() {
        return Err(problemas.iter().map(texto_do_problema).collect());
    }
    Ok(p)
}

/// O nome, em português, do campo que um problema aponta. Campo que não está na tabela (e índice
/// que não é número) volta como veio.
pub fn rotulo_do_campo(campo: &str) -> String {
    let fixo = match campo {
        "identificacao.nome" => "Nome",
        "identificacao.sistema_codigo_externo" => "Sistema dos códigos",
        "medidas.casas_decimais" => "Casas decimais",
        "medidas.separador_decimal" => "Separador decimal",
        "plano.espessura_serra" => "Espessura da serra",
        "usinagem.brocas" => "Brocas",
        "usinagem.rasgo" => "Ferramenta do rasgo",
        "usinagem.faces_usinadas" => "Faces usinadas",
        "usinagem.versao_dxf" => "Versão do DXF",
        "usinagem.momento" => "Momento da usinagem",
        "usinagem.profundidade_maxima" => "Profundidade máxima",
        "identificacao.saidas.chapas" => "DXF por chapa",
        "identificacao.saidas.gcode" => "G-code",
        "lista.agrupar_iguais" => "Juntar peças iguais",
        "lista.colunas" => "Colunas",
        _ => "",
    };
    if !fixo.is_empty() {
        return fixo.to_owned();
    }
    // Nome que não está na tabela volta como veio (`usinagem.camadas.x`).
    if let Some((_, rotulo)) = campo
        .strip_prefix("usinagem.camadas.")
        .and_then(|nome| CAMADAS.iter().find(|(c, _)| *c == nome))
    {
        return format!("Camada \"{rotulo}\"");
    }
    if let Some((indice, parte)) = campo
        .strip_prefix("lista.colunas[")
        .and_then(|r| r.split_once("]."))
        && let Ok(i) = indice.parse::<usize>()
    {
        let numero = i.saturating_add(1);
        return match parte {
            "titulo" => format!("Coluna {numero}, título"),
            "texto" => format!("Coluna {numero}, texto"),
            _ => campo.to_owned(),
        };
    }
    if let Some(rotulo) = campo
        .strip_prefix("lista.textos.")
        .and_then(rotulo_do_texto)
    {
        return format!("Texto \"{rotulo}\"");
    }
    campo.to_owned()
}

/// O nome na tela de cada texto da lista (a tabela da parte C-2 da tela).
fn rotulo_do_texto(nome: &str) -> Option<&'static str> {
    Some(match nome {
        "veio_comprimento" => "Veio no comprimento",
        "veio_largura" => "Veio na largura",
        "veio_indiferente" => "Sem veio",
        "chapa_com_veio" => "Chapa com veio",
        "chapa_sem_veio" => "Chapa sem veio",
        "simbolo_fita" => "Símbolo da fita",
        "pode_girar" => "Pode girar",
        "nao_pode_girar" => "Não pode girar",
        "tipo_chapa" => "Tipo: chapa",
        "tipo_fita" => "Tipo: fita",
        "tipo_outro" => "Tipo: outro material",
        "tipo_ferragem" => "Tipo: ferragem",
        _ => return None,
    })
}

/// O texto de um problema para a tela: `<rótulo>: <mensagem>`.
pub fn texto_do_problema(e: &ErroPerfil) -> String {
    format!("{}: {}", rotulo_do_campo(&e.campo), e.mensagem)
}

/// O texto ao lado de cada opção da lista: o que a escolha de agora faz (ver `NotasDoPerfil`).
/// As escolhas vêm de `e`; colunas, codificação e `arquivo_por` vêm de `base`, porque a edição
/// não os altera.
pub fn notas_do_perfil(base: &Perfil, e: &EdicaoPerfil) -> NotasDoPerfil {
    let fita = match fita_do_indice(e.fita_como) {
        FitaComo::Nome => "O nome do cadastro.".to_owned(),
        FitaComo::Codigo => "O código do sistema escolhido acima. Fita sem código sai pelo nome, com aviso na conferência.".to_owned(),
        FitaComo::Simbolo => format!(
            "Sai \"{}\" onde há fita: a lista não diz qual é a fita.",
            e.txt_simbolo_fita
        ),
    };
    let mut medida = match medida_do_indice(e.medida) {
        MedidaEnviada::Corte => {
            "Colunas Comprimento e Largura já com o desconto da fita: a central corta na medida da lista."
        }
        MedidaEnviada::Final => {
            "Colunas Comprimento e Largura da peça pronta, com a fita: a central é que desconta."
        }
    }
    .to_owned();
    let tem_colunas = base
        .lista
        .colunas
        .iter()
        .any(|c| matches!(c.campo, CampoColuna::Comprimento | CampoColuna::Largura));
    if !tem_colunas {
        medida.push_str(" Este perfil não tem essas colunas: a lista não muda.");
    }
    let primeiro_lado = match primeiro_lado_do_indice(e.primeiro_lado) {
        PrimeiroLado::Comprimento => "Como no projeto, na etiqueta e no DXF.",
        PrimeiroLado::SentidoDoVeio => "A peça com veio na largura sai girada só na lista: medidas e fitas trocam de lado. No DXF e na etiqueta ela continua como no projeto.",
    }
    .to_owned();
    let titulos = if e.titulos {
        "A primeira linha traz o título de cada coluna.".to_owned()
    } else {
        let mut t = "A primeira linha já é a primeira peça.".to_owned();
        if base.lista.codificacao == Codificacao::Utf8ComBom {
            t.push_str(" O arquivo sai sem a marca de UTF-8 (BOM): se for abrir no Excel, confira os acentos.");
        }
        t
    };
    let mut agrupar = if e.agrupar {
        "Peças iguais do mesmo móvel numa linha só, com a quantidade.".to_owned()
    } else {
        "Uma linha para cada peça.".to_owned()
    };
    if base.usinagem.arquivo_por == ArquivoPor::Grupo {
        agrupar.push_str(if e.agrupar {
            " O DXF por peça também sai um por grupo, com o número da primeira. As etiquetas continuam uma por peça."
        } else {
            " O DXF por peça também sai um para cada peça."
        });
    }
    NotasDoPerfil {
        fita: fita.into(),
        medida: medida.into(),
        primeiro_lado: primeiro_lado.into(),
        titulos: titulos.into(),
        agrupar: agrupar.into(),
    }
}

/// Compara nomes como o catálogo: sem espaços nas pontas e sem diferença de maiúsculas.
fn chave_do_nome(nome: &str) -> String {
    nome.trim().to_lowercase()
}

/// O primeiro título livre entre `rotulo`, `rotulo 2`, `rotulo 3`… Título repetido é erro do
/// perfil, então a comparação é a dele (ver `validar_lista`).
fn titulo_livre(colunas: &[Coluna], rotulo: &str) -> String {
    let usado = |t: &str| {
        colunas
            .iter()
            .any(|c| chave_do_nome(&c.titulo) == chave_do_nome(t))
    };
    if !usado(rotulo) {
        return rotulo.to_owned();
    }
    (2..)
        .map(|n| format!("{rotulo} {n}"))
        .find(|t| !usado(t))
        .unwrap_or_default()
}

/// A prévia da lista (ver [`TelaDeExportacao::previa`]): os títulos, as três primeiras linhas do
/// projeto e o que dizer delas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Previa {
    pub titulos: Vec<String>,
    pub linhas: Vec<Vec<String>>,
    /// Vazia quando não há nada a dizer.
    pub nota: String,
}

/// O que a tela diz da edição em andamento, antes de salvar (ver [`TelaDeExportacao::retorno_da_edicao`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RetornoDaEdicao {
    pub mudou: bool,
    /// O primeiro problema, e quantos mais. Vazio = dá para salvar.
    pub problema: String,
    /// O que saber antes de salvar. Vazio com problema ou sem mudança.
    pub aviso: String,
}

pub(crate) fn plural(n: usize, singular: &str, plural: &str) -> String {
    format!("{n} {}", if n == 1 { singular } else { plural })
}

/// Texto de uma linha só, sem controle, com até `limite` caracteres (o mesmo limite que o `perfil` confere).
fn linha_so_ate(texto: &str, limite: usize) -> bool {
    !texto.chars().any(char::is_control) && texto.chars().count() <= limite
}

/// O que a linha dos códigos diz, junto do botão Exportar (vazio = nada a dizer).
pub fn texto_dos_codigos(r: &ResumoDosCodigos) -> String {
    let mut frases = Vec::new();
    if r.mudam > 0 {
        let mut frase = format!(
            "{} código diferente do catálogo",
            plural(r.mudam, "item do projeto tem", "itens do projeto têm")
        );
        if r.perdem_codigo > 0 {
            frase.push_str(&format!(
                " ({} sem algum código)",
                plural(r.perdem_codigo, "fica", "ficam")
            ));
        }
        frase.push('.');
        frases.push(frase);
    }
    if r.com_outra_medida > 0 {
        frases.push(format!(
            "{} outra medida no catálogo: o código {} não será trazido.",
            plural(r.com_outra_medida, "item tem", "itens têm"),
            if r.com_outra_medida == 1 {
                "dele"
            } else {
                "deles"
            }
        ));
    }
    // Ferragem com outra medida: a cópia do projeto se atualiza pela tela do catálogo (a chapa e a
    // fita não, por isso a frase só aparece quando há ferragem).
    if r.ferragens_com_outra_medida == 1 {
        frases.push(
            "Para a ferragem, atualize a cópia em Móveis > Catálogo da empresa > Atualizar ferragens do projeto."
                .to_owned(),
        );
    } else if r.ferragens_com_outra_medida > 1 {
        frases.push(
            "Para as ferragens, atualize as cópias em Móveis > Catálogo da empresa > Atualizar ferragens do projeto."
                .to_owned(),
        );
    }
    frases.join(" ")
}

/// A linha dos códigos da tela: o texto, se aparece, e se tem o botão "Trazer". Só o perfil que
/// usa um sistema de código mostra a linha; sem mudança a conta não tem botão.
pub fn painel_dos_codigos(usa_sistema: bool, r: &ResumoDosCodigos) -> (String, bool, bool) {
    let texto = if usa_sistema {
        texto_dos_codigos(r)
    } else {
        String::new()
    };
    let mostrar = !texto.is_empty();
    (texto, mostrar, usa_sistema && r.mudam > 0)
}

/// O que o botão "Trazer códigos do catálogo" diz depois de agir.
pub fn texto_da_troca_de_codigos(r: &Result<ResumoDosCodigos, ErroEdicao>) -> String {
    match r {
        Ok(r) if r.mudam == 0 => "Nenhum código a trazer.".to_owned(),
        Ok(r) => {
            let mut t = format!(
                "Códigos trazidos do catálogo: {}",
                plural(r.mudam, "item", "itens")
            );
            if r.perdem_codigo > 0 {
                t.push_str(&format!(
                    " ({} sem algum código)",
                    plural(r.perdem_codigo, "fica", "ficam")
                ));
            }
            t.push('.');
            t
        }
        Err(e) => e.to_string(),
    }
}

/// O que saiu, em palavras.
pub fn descrever_saidas(s: Saidas) -> String {
    let mut nomes = vec!["resumo"];
    for (ligada, nome) in [
        (s.lista, "lista de corte"),
        (s.orcamento, "orçamento"),
        (s.etiquetas, "etiquetas"),
        (s.dxf, "DXF"),
        (s.plano, "plano de corte"),
        (s.chapas, "DXF por chapa"),
        (s.gcode, "G-code"),
    ] {
        if ligada {
            nomes.push(nome);
        }
    }
    nomes.join(", ")
}

pub(crate) fn texto_do_erro_do_catalogo(e: &ErroCatalogo) -> String {
    match e {
        ErroCatalogo::Invalido(erros) => {
            let linhas: Vec<String> = erros.iter().map(ErroPerfil::to_string).collect();
            format!("Perfil inválido:\n{}", linhas.join("\n"))
        }
        outro => outro.to_string(),
    }
}

/// Recusa de marcar ou tirar a marca de teste de um perfil de fábrica.
const RECUSA_DE_FABRICA_NA_MARCA: &str =
    "Perfil de fábrica não pode ser marcado: duplique-o e marque a cópia.";

/// A frase do teste marcado, igual na linha e no editor.
fn texto_do_teste_marcado(t: &SituacaoDoTeste) -> String {
    format!(
        "Testado no destino em {} por {}: {}",
        data_para_tela(&t.data),
        t.quem,
        t.texto
    )
}

/// A linha do teste no destino, na lista de perfis. Vazia com a lista desligada e quando não há
/// marca nem pontos para conferir.
pub fn linha_do_teste(p: &Perfil) -> String {
    if !p.identificacao.saidas.lista {
        return String::new();
    }
    if let Some(t) = &p.situacao_do_teste {
        return texto_do_teste_marcado(t);
    }
    if p.conferir_no_destino.is_empty() {
        return String::new();
    }
    format!(
        "Não testado no destino: {} para conferir antes de mandar. Veja em \"Editar perfil\".",
        plural(p.conferir_no_destino.len(), "ponto", "pontos")
    )
}

/// O teste no destino no editor: a marca, ou os pontos para conferir em uma linha cada.
pub fn detalhe_do_teste(p: &Perfil) -> String {
    if !p.identificacao.saidas.lista {
        return String::new();
    }
    if let Some(t) = &p.situacao_do_teste {
        return texto_do_teste_marcado(t);
    }
    if p.conferir_no_destino.is_empty() {
        return "Ninguém marcou um teste no destino para este perfil.".to_owned();
    }
    let mut linhas = vec![
        "Não testado no destino. Confira no programa da central antes de mandar o pedido:"
            .to_owned(),
    ];
    linhas.extend(
        p.conferir_no_destino
            .iter()
            .map(|ponto| format!("• {ponto}")),
    );
    linhas.join("\n")
}

/// O que a tela diz depois de copiar. O aviso de "não testado" só sai quando o perfil não tem
/// marca e tem pontos para conferir.
fn texto_da_copia(linhas: usize, testado_ou_sem_pontos: bool) -> String {
    let mut t = format!(
        "{}: cole com Ctrl+V no programa da central ou numa planilha.",
        plural(linhas, "linha copiada", "linhas copiadas")
    );
    if !testado_ou_sem_pontos {
        t.push_str(
            " Este perfil ainda não foi testado no destino: veja o que conferir em \"Editar perfil\".",
        );
    }
    t
}

/// Frase do aviso quando salvar tira a marca de teste. É a mesma que `texto_do_perfil_salvo` já dava.
const AVISO_MARCA_SAIU: &str = " A marca de teste no destino saiu, porque o que a lista escreve mudou: importe de novo na central e marque outra vez.";

/// Frase que avisa, antes de salvar, que a marca de teste vai sair (com o espaço do fim, que
/// separa da frase seguinte do aviso).
const AVISO_QUEDA_DA_MARCA: &str = "Ao salvar, a marca de teste no destino sai, porque uma opção da lista muda: importe de novo na central e marque outra vez. ";

/// Frase do aviso quando salvar com o teste digitado e sem marcar.
const AVISO_TESTE_NAO_MARCADO: &str =
    " O teste que você digitou não foi marcado: use \"Marcar como testado\".";

/// Frase do aviso quando a mudança não salva altera o desenho do DXF (ver `desenho_muda`).
const AVISO_DESENHO_MUDOU: &str =
    " O DXF sai diferente: faça uma peça de teste na máquina antes de produzir.";
/// Frase do aviso depois de marcar ou tirar a marca, quando a ciência dos avisos caiu.
const AVISO_DAR_CIENCIA: &str = " Dê ciência dos avisos antes de exportar.";

/// Soma uma frase a um aviso. Se o aviso não termina em `.`, `!` ou `?`, põe o ponto antes, para
/// a frase não grudar no fim dele (ex.: `… (os error 13). A marca…`).
fn somar_frase(mensagem: String, frase: &str) -> String {
    let mut texto = mensagem;
    if !texto.is_empty() && !texto.ends_with(['.', '!', '?']) {
        texto.push('.');
    }
    texto + frase
}

/// Acrescenta o aviso da marca que saiu, se `tirou`.
fn com_aviso_da_marca(mensagem: String, tirou: bool) -> String {
    if tirou {
        somar_frase(mensagem, AVISO_MARCA_SAIU)
    } else {
        mensagem
    }
}

/// O aviso depois de salvar o perfil: as brocas lidas e, se a marca de teste saiu, o porquê.
fn texto_do_perfil_salvo(brocas: &str, tirou_a_marca: bool) -> String {
    com_aviso_da_marca(
        format!("Perfil salvo. Brocas lidas: {brocas}."),
        tirou_a_marca,
    )
}

/// Ao salvar com o teste digitado (quem ou o quê, sem contar espaços), diz que ele não foi marcado.
/// Os dois campos vazios, ou só com espaços, não acrescentam nada. `salvo` é o perfil já gravado:
/// sem seção do teste na tela (saída Lista desligada, sem `detalhe_do_teste`), o aviso não sai,
/// porque mandaria usar um botão que não está lá.
fn com_aviso_do_teste_digitado(
    mensagem: String,
    quem: &str,
    o_que: &str,
    salvo: &Perfil,
) -> String {
    let tem_teste_na_tela = !detalhe_do_teste(salvo).is_empty();
    if !tem_teste_na_tela || (quem.trim().is_empty() && o_que.trim().is_empty()) {
        mensagem
    } else {
        somar_frase(mensagem, AVISO_TESTE_NAO_MARCADO)
    }
}

/// Depois de marcar ou tirar a marca: acrescenta o pedido de dar ciência dos avisos, se `pede`.
fn com_aviso_de_ciencia(mensagem: String, pede: bool) -> String {
    if pede {
        somar_frase(mensagem, AVISO_DAR_CIENCIA)
    } else {
        mensagem
    }
}

/// O que a tela diz depois de marcar ou tirar a marca: a mensagem, se é erro e se a mudança valeu.
/// `Ok(None)`: valeu, sem aviso. `Ok(Some(aviso))`: valeu, mas o arquivo não foi gravado. `Err`: nada mudou.
fn resposta_do_teste(r: Result<Option<String>, String>, feito: &str) -> (String, bool, bool) {
    match r {
        Ok(None) => (feito.to_owned(), false, true),
        Ok(Some(aviso)) => (aviso, true, true),
        Err(m) => (m, true, false),
    }
}

// ------------------------------------------------------------------------------------------
// Estado da tela.
// ------------------------------------------------------------------------------------------

/// O estado da tela de exportação: o catálogo, a sessão de conferência e o último resultado.
pub struct TelaDeExportacao {
    pub(crate) catalogo: CatalogoDePerfis,
    pub(crate) pasta: Option<PathBuf>,
    /// O arquivo de máquina lido, à espera do "Importar" (ver [`crate::maquina_ui`]).
    pub(crate) importacao: Option<ArquivoDeMaquina>,
    /// O perfil lido de um `.axperfil`, à espera do "Importar" (ver [`crate::perfil_arquivo_ui`]).
    pub(crate) importacao_de_perfil: Option<PerfilDoArquivo>,
    sessao: SessaoDeExportacao,
    linhas: Vec<LinhaDaTela>,
    /// Texto do último resultado (exportação feita ou recusada).
    pub resultado: String,
    /// Quantas trocas de projeto o editor tinha quando esta tela olhou pela última vez
    /// (ver `Estado::trocas_de_projeto`).
    trocas_vistas: u64,
    /// Os sistemas de código que o catálogo da empresa usa, como [`CatalogoDaEmpresa::sistemas`].
    /// Lidos a cada ação da tela (`agir`), para a lista do perfil bater com o catálogo de agora.
    sistemas_do_catalogo: Vec<String>,
    /// A edição como foi posta na tela (`None` até o editor abrir). Comparada com a edição de agora
    /// para dizer se há mudança não salva (ver [`Self::retorno_da_edicao`]).
    edicao_carregada: Option<EdicaoPerfil>,
    /// O rascunho da aba Colunas (F3b). `None` = as colunas do perfil salvo. Volta a `None` em
    /// `comecar_edicao` e em `usar`, senão as colunas de um perfil iriam parar em outro.
    colunas_em_edicao: Option<Vec<Coluna>>,
    /// As peças do projeto para a prévia, já calculadas, com a versão `(trocas, versão)` do projeto
    /// de que vieram: outro projeto, ou o mesmo depois de uma mudança, não reaproveita. Só guarda
    /// `pecas_do_projeto`, que lê a sobra e o desconto da fita (campos que esta tela não edita). As
    /// ferragens não se guardam: dependem do sistema dos códigos, que a tela edita. Voltam a `None`
    /// em `comecar_edicao`, `usar`, `verificar` e `projeto_trocou`.
    pecas_da_previa: Option<((u64, u64), Vec<PecaFabricacao>)>,
}

/// Se a mudança de `antes` para `depois` muda o desenho do DXF. As saídas são as de `depois`. Conta
/// o que vai ao arquivo, não o texto da tela: as faces valem como conjunto (a ordem não muda nada),
/// e a virada só conta se o verso sai num dos dois lados. Com o DXF por chapa, só a unidade, as
/// camadas e o rasgo valem (ver `dxf_da_chapa`, em `fabricacao::dxf`).
fn desenho_muda(antes: &Perfil, depois: &Perfil) -> bool {
    let (a, d) = (&antes.usinagem, &depois.usinagem);
    let saidas = &depois.identificacao.saidas;
    // O furo de borda só entra na conta se sai num dos dois lados: sem ele, a camada não vale.
    let borda_sai = saidas.dxf && (faz_furo_de_borda(a) || faz_furo_de_borda(d));
    let mut camadas_d = d.camadas.clone();
    if !borda_sai {
        camadas_d.furo_borda = a.camadas.furo_borda.clone();
    }
    let camadas_mudaram = a.camadas != camadas_d;
    let faces_a = faces_que_valem(a);
    let faces_d = faces_que_valem(d);
    let verso_vale = faces_a.contains(&Face::Verso) || faces_d.contains(&Face::Verso);
    let dxf = saidas.dxf
        && (a.unidade != d.unidade
            || a.momento != d.momento
            || camadas_mudaram
            || a.origem != d.origem
            || a.rasgo != d.rasgo
            || faces_a != faces_d
            || (verso_vale && a.virar_em_torno_de != d.virar_em_torno_de));
    let chapas = saidas.chapas && (a.unidade != d.unidade || camadas_mudaram || a.rasgo != d.rasgo);
    dxf || chapas
}

/// As faces que valem no DXF: principal e verso, se marcadas; as bordas, só com o furo de borda.
fn faces_que_valem(u: &ConfigUsinagem) -> Vec<Face> {
    Face::TODAS
        .iter()
        .copied()
        .filter(|f| match f.borda() {
            None => u.faces_usinadas.contains(f),
            Some(_) => u.aceita_furo_de_borda && u.faces_usinadas.contains(f),
        })
        .collect()
}

impl TelaDeExportacao {
    /// Começa no primeiro perfil do catálogo. `pasta` é onde os perfis da empresa são gravados
    /// (`None` = sem pasta de configuração: mudanças só valem nesta sessão).
    pub fn nova(catalogo: CatalogoDePerfis, pasta: Option<PathBuf>) -> Self {
        let primeiro = catalogo.todos()[0].clone();
        TelaDeExportacao {
            catalogo,
            pasta,
            importacao: None,
            importacao_de_perfil: None,
            sessao: SessaoDeExportacao::nova(primeiro),
            linhas: Vec::new(),
            resultado: String::new(),
            trocas_vistas: 0,
            sistemas_do_catalogo: Vec::new(),
            edicao_carregada: None,
            colunas_em_edicao: None,
            pecas_da_previa: None,
        }
    }

    /// Guarda a edição que acabou de ser posta na tela: a partir daqui, mudar um campo é mudança
    /// não salva. Começa do perfil salvo: descarta o rascunho das colunas e a prévia guardada.
    pub fn comecar_edicao(&mut self, e: EdicaoPerfil) {
        self.edicao_carregada = Some(e);
        self.colunas_em_edicao = None;
        self.pecas_da_previa = None;
    }

    /// O que a tela diz da edição `e` antes de salvar. Perfil de fábrica nunca tem mudança (não se
    /// salva). Sem edição guardada, ou com `e` igual à guardada, não há mudança: voltar ao valor de
    /// antes não conta. Com mudança, o problema (se `perfil_da_edicao` recusa) ou o aviso do que
    /// acontece ao salvar: a queda da marca de teste vem antes.
    pub fn retorno_da_edicao(&self, e: &EdicaoPerfil) -> RetornoDaEdicao {
        if self.perfil_e_de_fabrica() {
            return RetornoDaEdicao::default();
        }
        let Some(carregada) = &self.edicao_carregada else {
            return RetornoDaEdicao::default();
        };
        // As colunas contam pelo conteúdo: rascunho igual ao salvo não é mudança.
        let colunas_mudaram = self.colunas() != self.perfil().lista.colunas.as_slice();
        if carregada == e && !colunas_mudaram {
            return RetornoDaEdicao::default();
        }
        let base = self.base_da_edicao();
        let opcoes = self.opcoes_de_sistema();
        match perfil_da_edicao(&base, e, &opcoes) {
            Err(problemas) => {
                let mut problema = problemas.first().cloned().unwrap_or_default();
                let mais = problemas.len().saturating_sub(1);
                if mais > 0 {
                    problema.push_str(&format!(" (mais {mais} a corrigir)"));
                }
                RetornoDaEdicao {
                    mudou: true,
                    problema,
                    aviso: String::new(),
                }
            }
            Ok(novo) => {
                // O mesmo nome que `substituir` recusa ao salvar (sem contar maiúsculas e espaços).
                let nome = novo.identificacao.nome.clone();
                let renomeia = chave_do_nome(&nome) != chave_do_nome(self.nome_do_perfil());
                if renomeia && self.catalogo.buscar(&nome).is_some() {
                    return RetornoDaEdicao {
                        mudou: true,
                        problema: texto_do_erro_do_catalogo(&ErroCatalogo::NomeJaExiste(nome)),
                        aviso: String::new(),
                    };
                }
                let mut aviso = String::new();
                if self.perfil().situacao_do_teste.is_some()
                    && !novo.escreve_a_mesma_lista(self.perfil())
                {
                    aviso.push_str(AVISO_QUEDA_DA_MARCA);
                }
                aviso.push_str(
                    "Mudanças não salvas: a conferência e a exportação usam o perfil salvo.",
                );
                if desenho_muda(self.perfil(), &novo) {
                    aviso.push_str(AVISO_DESENHO_MUDOU);
                }
                RetornoDaEdicao {
                    mudou: true,
                    problema: String::new(),
                    aviso,
                }
            }
        }
    }

    /// As colunas que a lista sai com: o rascunho, senão as do perfil salvo.
    pub fn colunas(&self) -> &[Coluna] {
        self.colunas_em_edicao
            .as_deref()
            .unwrap_or(self.perfil().lista.colunas.as_slice())
    }

    /// O perfil com as colunas do rascunho. A edição se monta sobre ele (`salvar_edicao`,
    /// `retorno_da_edicao`, `previa`). Sem rascunho, é o perfil salvo.
    pub fn base_da_edicao(&self) -> Perfil {
        let mut p = self.perfil().clone();
        if let Some(colunas) = &self.colunas_em_edicao {
            p.lista.colunas = colunas.clone();
        }
        p
    }

    /// O rascunho, criado com as colunas do perfil salvo na primeira mudança.
    fn rascunho(&mut self) -> &mut Vec<Coluna> {
        let salvas = &self.sessao.perfil().lista.colunas;
        self.colunas_em_edicao.get_or_insert_with(|| salvas.clone())
    }

    /// Inclui uma coluna do dado `CampoColuna::TODOS[indice_do_dado]` no fim. O título é o rótulo
    /// do dado, com ` 2`, ` 3`… se já houver um igual. Índice que não existe e perfil de fábrica
    /// não fazem nada.
    pub fn incluir_coluna(&mut self, indice_do_dado: usize) {
        let Some(campo) = CampoColuna::TODOS.get(indice_do_dado).copied() else {
            return;
        };
        if self.perfil_e_de_fabrica() {
            return;
        }
        let titulo = titulo_livre(self.colunas(), campo.rotulo());
        let texto = (campo == CampoColuna::TextoFixo).then(String::new);
        self.rascunho().push(Coluna {
            campo,
            titulo,
            texto,
        });
    }

    /// Tira a coluna `i`. Índice que não existe e perfil de fábrica não fazem nada.
    pub fn tirar_coluna(&mut self, i: usize) {
        if self.perfil_e_de_fabrica() || i >= self.colunas().len() {
            return;
        }
        self.rascunho().remove(i);
    }

    /// Sobe (`para_cima`) ou desce a coluna `i` uma posição. Subir a primeira e descer a última não
    /// fazem nada, assim como índice que não existe e perfil de fábrica.
    pub fn mover_coluna(&mut self, i: usize, para_cima: bool) {
        let n = self.colunas().len();
        if self.perfil_e_de_fabrica() || i >= n {
            return;
        }
        let vizinha = if para_cima {
            i.checked_sub(1)
        } else {
            i.checked_add(1).filter(|j| *j < n)
        };
        let Some(vizinha) = vizinha else {
            return;
        };
        self.rascunho().swap(i, vizinha);
    }

    /// Escreve o título da coluna `i`, como digitado (sem aparar). Índice que não existe e perfil
    /// de fábrica não fazem nada.
    pub fn titular_coluna(&mut self, i: usize, titulo: &str) {
        if self.perfil_e_de_fabrica() || i >= self.colunas().len() {
            return;
        }
        self.rascunho()[i].titulo = titulo.to_owned();
    }

    /// Escreve o texto fixo da coluna `i`, como digitado. Só a coluna de `TextoFixo` tem texto: nas
    /// outras, e no perfil de fábrica, não faz nada.
    pub fn escrever_na_coluna(&mut self, i: usize, texto: &str) {
        let Some(coluna) = self.colunas().get(i) else {
            return;
        };
        if self.perfil_e_de_fabrica() || coluna.campo != CampoColuna::TextoFixo {
            return;
        }
        self.rascunho()[i].texto = Some(texto.to_owned());
    }

    /// A prévia da edição `e` sobre o projeto aberto: os títulos e as três primeiras linhas, com o
    /// que está na tela, salvo ou não. As peças ficam guardadas em `pecas_da_previa`, então a cada
    /// tecla só se agrupa e se escrevem três linhas.
    pub fn previa(&mut self, projeto: ProjetoDaPrevia<'_>, e: &EdicaoPerfil) -> Previa {
        let base = self.base_da_edicao();
        let opcoes = self.opcoes_de_sistema();
        let Ok(p) = montar_perfil(&base, e, &opcoes) else {
            return Previa {
                nota: "Corrija o campo apontado abaixo para ver a prévia.".to_owned(),
                ..Previa::default()
            };
        };
        if p.lista.colunas.is_empty() {
            return Previa {
                nota: "Inclua uma coluna para ver a prévia.".to_owned(),
                ..Previa::default()
            };
        }
        let titulos: Vec<String> = p.lista.colunas.iter().map(|c| c.titulo.clone()).collect();
        // As peças guardadas valem só para a versão do projeto de que vieram: outro projeto (ou o
        // mesmo, depois de uma mudança) calcula de novo.
        let guardadas = self
            .pecas_da_previa
            .take()
            .filter(|(versao, _)| *versao == projeto.versao);
        let (_, pecas) = self.pecas_da_previa.insert(
            guardadas.unwrap_or_else(|| (projeto.versao, pecas_do_projeto(projeto.projeto, &p))),
        );
        let ferragens = ferragens_do_projeto(projeto.projeto, &p);
        let linhas = primeiras_linhas(projeto.projeto, &p, pecas, &ferragens, 3);
        let nota = if linhas.is_empty() {
            "O projeto aberto não tem peça para mostrar."
        } else if !p.identificacao.saidas.lista {
            "A saída \"Lista\" está desligada: este arquivo não sai neste perfil."
        } else if !p.lista.cabecalho {
            "Os títulos não saem no arquivo: aqui eles só ajudam a conferir."
        } else {
            ""
        };
        Previa {
            titulos,
            linhas,
            nota: nota.to_owned(),
        }
    }

    /// Guarda os sistemas de código do catálogo da empresa (a lista "Sistema dos códigos" sai deles).
    pub fn ler_sistemas_do_catalogo(&mut self, catalogo: &CatalogoDaEmpresa) {
        self.sistemas_do_catalogo = catalogo.sistemas();
    }

    /// As escolhas da lista "Sistema dos códigos" para o perfil atual (ver [`opcoes_de_sistema`]).
    pub fn opcoes_de_sistema(&self) -> Vec<Option<String>> {
        opcoes_de_sistema(
            &self.sistemas_do_catalogo,
            self.perfil()
                .identificacao
                .sistema_codigo_externo
                .as_deref(),
        )
    }

    /// O sistema com a grafia do catálogo da empresa: o código se busca por texto exato, e o arquivo traz a grafia
    /// de quem o gerou. Sem o sistema no catálogo, fica a do arquivo.
    pub(crate) fn grafia_do_sistema(&self, sistema: Option<&str>) -> Option<String> {
        let opcoes = opcoes_de_sistema(&self.sistemas_do_catalogo, sistema);
        let i = usize::try_from(indice_do_sistema(&opcoes, sistema)).unwrap_or(0);
        opcoes.get(i).cloned().flatten()
    }

    /// O projeto aberto trocou (novo, abrir, fechar): a conferência e as ciências eram do outro.
    /// Descarta a sessão (fica no mesmo perfil, sem verificação nem ciência) e a lista.
    pub fn projeto_trocou(&mut self, trocas: u64) {
        if self.trocas_vistas != trocas {
            self.trocas_vistas = trocas;
            self.sessao = SessaoDeExportacao::nova(self.sessao.perfil().clone());
            self.linhas.clear();
            self.resultado.clear();
            self.pecas_da_previa = None;
        }
    }

    pub fn do_disco() -> Self {
        Self::nova(carregar_catalogo(), pasta_dos_perfis_da_empresa())
    }

    pub fn perfil(&self) -> &Perfil {
        self.sessao.perfil()
    }

    /// O nome da máquina do perfil: o da ficha, senão o do perfil.
    pub fn nome_da_maquina(&self) -> String {
        self.perfil()
            .ficha_da_maquina
            .as_ref()
            .map_or_else(|| self.nome_do_perfil().to_owned(), |f| f.nome.clone())
    }

    pub fn nome_do_perfil(&self) -> &str {
        &self.sessao.perfil().identificacao.nome
    }

    pub fn perfil_e_de_fabrica(&self) -> bool {
        self.catalogo.e_de_fabrica(self.nome_do_perfil())
    }

    /// Os nomes para o seletor: os de fábrica levam "(de fábrica)".
    pub fn rotulos(&self) -> Vec<String> {
        self.catalogo
            .todos()
            .iter()
            .map(|p| {
                let nome = &p.identificacao.nome;
                if self.catalogo.e_de_fabrica(nome) {
                    format!("{nome} (de fábrica)")
                } else {
                    nome.clone()
                }
            })
            .collect()
    }

    pub fn indice_do_perfil(&self) -> usize {
        let atual = self.nome_do_perfil();
        self.catalogo
            .todos()
            .iter()
            .position(|p| p.identificacao.nome == atual)
            .unwrap_or(0)
    }

    /// Avisos sobre arquivos de perfil que não puderam ser lidos.
    /// Os avisos (perfil da empresa que levou outro nome) vêm primeiro, depois os arquivos ignorados.
    pub fn problemas_do_catalogo(&self) -> Option<String> {
        let mut partes: Vec<String> = self.catalogo.avisos().to_vec();
        let p = self.catalogo.problemas();
        if !p.is_empty() {
            let itens: Vec<String> = p
                .iter()
                .map(|x| format!("{}: {}", x.arquivo, x.mensagem))
                .collect();
            partes.push(format!("Perfis ignorados: {}", itens.join("; ")));
        }
        (!partes.is_empty()).then(|| partes.join(" "))
    }

    pub fn escolher(&mut self, indice: usize) -> Result<(), String> {
        let perfil = self
            .catalogo
            .todos()
            .get(indice)
            .map(|p| (*p).clone())
            .ok_or_else(|| "perfil inexistente".to_owned())?;
        self.usar(perfil)
    }

    pub(crate) fn usar(&mut self, perfil: Perfil) -> Result<(), String> {
        self.sessao.escolher_perfil(perfil).map_err(|e| {
            e.iter()
                .map(ErroPerfil::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        })?;
        self.linhas.clear();
        self.resultado.clear();
        self.colunas_em_edicao = None;
        self.pecas_da_previa = None;
        Ok(())
    }

    pub fn verificar(&mut self, projeto: &Projeto) {
        self.sessao.verificar(projeto);
        self.linhas = self.sessao.linhas_para_tela();
        self.resultado.clear();
        self.pecas_da_previa = None;
    }

    pub fn linhas(&self) -> &[LinhaDaTela] {
        &self.linhas
    }

    /// Dá (ou tira) a ciência do aviso da linha `i`.
    pub fn ciente(&mut self, i: usize, valor: bool) {
        let Some(l) = self.linhas.get(i) else { return };
        if !l.pede_ciencia {
            return;
        }
        let chave = l.chave.clone();
        if valor {
            self.sessao.aceitar_chave(&chave);
        } else {
            self.sessao.desfazer_aceite(&chave);
        }
        self.linhas = self.sessao.linhas_para_tela();
    }

    /// Dá a ciência que pode ser dada de uma vez. Os avisos do G-code não validado ficam: quantos
    /// faltam e por quê, quem diz é [`situacao`](Self::situacao).
    pub fn ciente_todos(&mut self) {
        self.sessao.aceitar_todos();
        self.linhas = self.sessao.linhas_para_tela();
    }

    /// "2 erros, 3 avisos, 1 informação. 3 avisos sem ciência."
    pub fn resumo(&self, projeto: &Projeto) -> String {
        if self.linhas.is_empty()
            && self
                .sessao
                .pode_exportar(projeto)
                .is_err_and(|m| matches!(m, Motivo::NaoVerificado))
        {
            return "Escolha o perfil e use \"Verificar\" para conferir o projeto.".to_owned();
        }
        let n = |nivel| self.sessao.contagem(nivel);
        let mut t = format!(
            "{}, {}, {}.",
            plural(n(Nivel::Erro), "erro", "erros"),
            plural(n(Nivel::Aviso), "aviso", "avisos"),
            plural(n(Nivel::Informacao), "informação", "informações"),
        );
        let pendentes = self.sessao.avisos_pendentes();
        if pendentes > 0 {
            t.push_str(&format!(
                " {} sem ciência.",
                plural(pendentes, "aviso", "avisos")
            ));
        }
        t
    }

    /// Pode exportar, e o texto da situação (parcial, ou por que não).
    pub fn situacao(&self, projeto: &Projeto) -> (bool, String) {
        match self.sessao.pode_exportar(projeto) {
            Ok(l) => (true, l.mensagem.unwrap_or_default()),
            Err(m) => {
                let mut texto = m.to_string();
                let um_a_um = self.sessao.pendentes_um_a_um();
                if matches!(m, Motivo::AvisosPendentes(_)) && um_a_um > 0 {
                    texto.push_str(&format!(
                        ". {} do G-code (GC001 e GC002) só com a ciência um a um: leia e marque na lista, porque o programa não foi validado em máquina",
                        plural(um_a_um, "aviso", "avisos")
                    ));
                }
                (false, texto)
            }
        }
    }

    /// Exporta para `<destino>/<obra>-<perfil>-<data>` e guarda o texto do resultado.
    pub fn exportar(&mut self, projeto: &Projeto, destino: &Path, data: &str) {
        self.resultado = match self.sessao.exportar(projeto, destino, data) {
            Ok(r) => acervo_tela::com_aviso_de_credito(
                texto_do_resultado(&r),
                acervo_tela::aviso_de_credito_na_exportacao(projeto),
            ),
            Err(e) => format!("Não foi exportado: {e}"),
        };
    }

    fn gravar(&mut self) -> Result<(), String> {
        let pasta = self.pasta.clone().ok_or_else(|| {
            "Não achei a pasta de configuração: a mudança vale só até fechar o programa.".to_owned()
        })?;
        self.catalogo
            .gravar_em(&pasta)
            .map_err(|e| texto_do_erro_do_catalogo(&e))
    }

    /// Duplica o perfil atual com `nome` e passa a usar a cópia. Devolve o aviso de gravação,
    /// se falhou (a cópia existe na sessão de qualquer jeito).
    pub fn duplicar(&mut self, nome: &str) -> Result<Option<String>, String> {
        let origem = self.nome_do_perfil().to_owned();
        let copia = self
            .catalogo
            .duplicar(&origem, nome)
            .map_err(|e| texto_do_erro_do_catalogo(&e))?;
        self.usar(copia)?;
        Ok(self.gravar().err())
    }

    /// Renomeia o perfil atual (só da empresa).
    pub fn renomear(&mut self, nome: &str) -> Result<Option<String>, String> {
        let antigo = self.nome_do_perfil().to_owned();
        let mut perfil = self.sessao.perfil().clone();
        perfil.identificacao.nome = nome.to_owned();
        self.trocar(&antigo, perfil)
    }

    /// Grava a edição dos campos principais no perfil atual (só da empresa).
    pub fn salvar_edicao(&mut self, e: &EdicaoPerfil) -> Result<Option<String>, Vec<String>> {
        if self.perfil_e_de_fabrica() {
            return Err(vec![
                "Perfil de fábrica não pode ser alterado: duplique-o e edite a cópia.".to_owned(),
            ]);
        }
        let opcoes = self.opcoes_de_sistema();
        let perfil = perfil_da_edicao(&self.base_da_edicao(), e, &opcoes)?;
        let antigo = self.nome_do_perfil().to_owned();
        self.trocar(&antigo, perfil).map_err(|m| vec![m])
    }

    pub(crate) fn trocar(
        &mut self,
        antigo: &str,
        perfil: Perfil,
    ) -> Result<Option<String>, String> {
        let novo = self
            .catalogo
            .substituir(antigo, perfil)
            .map_err(|e| texto_do_erro_do_catalogo(&e))?;
        self.usar(novo)?;
        Ok(self.gravar().err())
    }

    /// Remove o perfil atual (só da empresa) e volta ao primeiro do catálogo.
    pub fn remover(&mut self) -> Result<Option<String>, String> {
        let nome = self.nome_do_perfil().to_owned();
        self.catalogo
            .remover(&nome)
            .map_err(|e| texto_do_erro_do_catalogo(&e))?;
        let primeiro = self.catalogo.todos()[0].clone();
        self.usar(primeiro)?;
        Ok(self.gravar().err())
    }

    /// Copia as linhas da lista para colar no programa da central. Devolve o texto (vazio quando não
    /// copiou) e diz em `resultado` quantas linhas saíram, ou por que não saíram.
    pub fn copiar_linhas(&mut self, projeto: &Projeto) -> String {
        match self.sessao.linhas_para_colar(projeto) {
            Ok(c) => {
                let p = self.perfil();
                let testado_ou_sem_pontos =
                    p.situacao_do_teste.is_some() || p.conferir_no_destino.is_empty();
                self.resultado = texto_da_copia(c.linhas, testado_ou_sem_pontos);
                c.texto
            }
            Err(e) => {
                self.resultado = format!("As linhas não foram copiadas: {e}.");
                String::new()
            }
        }
    }

    /// (aparece, vale): o botão "Copiar linhas" aparece com a saída Lista ligada e vale quando a
    /// exportação pode sair agora (as mesmas travas de [`exportar`](Self::exportar)).
    pub fn copia(&self, projeto: &Projeto) -> (bool, bool) {
        let aparece = self.perfil().identificacao.saidas.lista;
        let vale = aparece
            && self
                .sessao
                .pode_exportar(projeto)
                .is_ok_and(|l| l.saidas.lista);
        (aparece, vale)
    }

    /// Marca no perfil atual (só da empresa) quem testou no destino, o que foi visto e a data
    /// (`AAAA-MM-DD`). O `Option` é o aviso de gravação, como nas outras ações.
    pub fn marcar_teste(
        &mut self,
        quem: &str,
        o_que: &str,
        data: &str,
    ) -> Result<Option<String>, String> {
        if self.perfil_e_de_fabrica() {
            return Err(RECUSA_DE_FABRICA_NA_MARCA.to_owned());
        }
        if quem.trim().is_empty() {
            return Err("Diga quem testou.".to_owned());
        }
        if o_que.trim().is_empty() {
            return Err("Diga o que foi testado e o que a central mostrou.".to_owned());
        }
        // Mesmos limites que o `perfil` confere (uma linha só, em caracteres), para a mensagem dizer
        // o campo em vez do erro técnico de validação.
        if !linha_so_ate(quem.trim(), 80) {
            return Err("Quem testou: use até 80 caracteres, numa linha só.".to_owned());
        }
        if !linha_so_ate(o_que.trim(), 300) {
            return Err("O que foi testado: use até 300 caracteres, numa linha só.".to_owned());
        }
        let mut perfil = self.sessao.perfil().clone();
        perfil.situacao_do_teste = Some(SituacaoDoTeste {
            texto: o_que.trim().to_owned(),
            data: data.to_owned(),
            quem: quem.trim().to_owned(),
        });
        let antigo = self.nome_do_perfil().to_owned();
        self.trocar(&antigo, perfil)
    }

    /// Tira a marca de teste do perfil atual (só da empresa). Os pontos para conferir ficam.
    pub fn tirar_teste(&mut self) -> Result<Option<String>, String> {
        if self.perfil_e_de_fabrica() {
            return Err(RECUSA_DE_FABRICA_NA_MARCA.to_owned());
        }
        let mut perfil = self.sessao.perfil().clone();
        perfil.situacao_do_teste = None;
        let antigo = self.nome_do_perfil().to_owned();
        self.trocar(&antigo, perfil)
    }

    /// A conferência está em dia com `projeto`: a última `verificar` foi dele e o perfil não mudou
    /// depois. Não vale para "nunca conferido" nem para "o projeto mudou".
    pub fn conferido_em(&self, projeto: &Projeto) -> bool {
        !matches!(
            self.sessao.pode_exportar(projeto),
            Err(Motivo::NaoVerificado | Motivo::ProjetoMudou | Motivo::PerfilInvalido(_))
        )
    }

    /// Depois de marcar ou tirar a marca. Trocar o perfil descarta a conferência e a ciência: se a
    /// mudança valeu e a conferência estava em dia, confere de novo com o mesmo projeto. Sem
    /// conferência antes, não confere: a tela continua pedindo "Verificar".
    pub fn conferir_de_novo_depois_da_marca(
        &mut self,
        projeto: &Projeto,
        estava_em_dia: bool,
        valeu: bool,
    ) {
        if valeu && estava_em_dia {
            self.verificar(projeto);
        }
    }
}

fn texto_do_resultado(r: &ResultadoDaExportacao) -> String {
    let mut t = format!(
        "Exportado em {}: {} ({}).",
        r.pasta.display(),
        plural(r.arquivos, "arquivo", "arquivos"),
        descrever_saidas(r.geradas)
    );
    if r.parcial {
        t.push_str(" Exportação parcial: nem tudo que o perfil liga saiu.");
    }
    if r.geradas.gcode {
        t.push_str(" O G-code não foi validado em máquina: siga o roteiro de teste do resumo.txt.");
    }
    for f in &r.falhas {
        t.push_str(&format!(" Não saiu: {f}"));
    }
    for informacao in &r.informacoes {
        t.push_str(&format!(" Informação: {informacao}"));
    }
    t
}

// ------------------------------------------------------------------------------------------
// Ligação com a janela.
// ------------------------------------------------------------------------------------------

pub(crate) type Compartilhada = Rc<RefCell<Option<TelaDeExportacao>>>;

/// Escreve na interface o que a conferência mostra (lista, resumo, botões, seletor).
fn espelhar(app: &Janela, t: &TelaDeExportacao, sessao: &Sessao, catalogo: &CatalogoDaEmpresa) {
    let projeto = sessao.projeto();
    let g = app.global::<Exportacao>();
    let linhas: Vec<LinhaExportacao> = t.linhas().iter().map(linha_para_ui).collect();
    g.set_linhas(ModelRc::new(VecModel::from(linhas)));
    let versoes: Vec<_> = lista_de_versoes(projeto)
        .into_iter()
        .map(versao_para_ui)
        .collect();
    g.set_versoes(ModelRc::new(VecModel::from(versoes)));
    let rotulos: Vec<SharedString> = t.rotulos().into_iter().map(Into::into).collect();
    g.set_perfis(ModelRc::new(VecModel::from(rotulos)));
    g.set_perfil_indice(i32::try_from(t.indice_do_perfil()).unwrap_or(0));
    g.set_perfil_de_fabrica(t.perfil_e_de_fabrica());
    g.set_resumo(t.resumo(projeto).into());
    // A conta só serve ao perfil que usa um sistema de código: sem ele, nem se faz.
    let usa_sistema = t.perfil().identificacao.sistema_codigo_externo.is_some();
    let contagem = if usa_sistema {
        sessao.codigos_desatualizados(catalogo)
    } else {
        ResumoDosCodigos::default()
    };
    let (codigos, mostrar, trazer) = painel_dos_codigos(usa_sistema, &contagem);
    g.set_codigos_texto(codigos.into());
    g.set_codigos_mostrar(mostrar);
    g.set_codigos_trazer(trazer);
    let (pode, situacao) = t.situacao(projeto);
    g.set_pode_exportar(pode);
    let mut situacao = situacao;
    if let Some(p) = t.problemas_do_catalogo() {
        situacao = if situacao.is_empty() {
            p
        } else {
            format!("{situacao} {p}")
        };
    }
    g.set_situacao(situacao.into());
    g.set_resultado(t.resultado.as_str().into());
    g.set_data(data_da_exportacao().into());
    // O teste no destino (linha e editor) e o copiar as linhas: o que a tela mostra junto da lista.
    let perfil = t.perfil();
    g.set_teste_linha(linha_do_teste(perfil).into());
    g.set_teste_detalhe(detalhe_do_teste(perfil).into());
    g.set_teste_feito(perfil.situacao_do_teste.is_some());
    let (copiar_mostrar, copiar_pode) = t.copia(projeto);
    g.set_copiar_mostrar(copiar_mostrar);
    g.set_copiar_pode(copiar_pode);
    maquina_ui::espelhar_maquina(app, t);
}

/// Carrega os campos do editor com o perfil atual. A lista vai antes dos campos: o seletor
/// corrige o índice quando a lista muda, e o índice tem de ser o da lista nova. Não mexe no que
/// está digitado na marca de teste: quem chama limpa com [`limpar_teste`] quando o perfil muda.
/// A edição posta aqui vira a carregada: a partir dela, mudar um campo é mudança não salva.
/// `projeto` é o aberto, para a prévia da aba Colunas (ver [`espelhar_edicao`]).
pub(crate) fn carregar_edicao(
    app: &Janela,
    t: &mut TelaDeExportacao,
    projeto: ProjetoDaPrevia<'_>,
    mensagem: Option<(String, bool)>,
) {
    carregar_campos(app, t, mensagem);
    espelhar_edicao(app, t, projeto);
}

/// Os campos do editor com o perfil salvo, sem a prévia (ver [`carregar_edicao`]). Sem o projeto, só a
/// quem não o tem, como a edição que roda com o programa ocupado (ver [`espelhar_edicao_ocupada`]).
fn carregar_campos(app: &Janela, t: &mut TelaDeExportacao, mensagem: Option<(String, bool)>) {
    let g = app.global::<Exportacao>();
    let opcoes = t.opcoes_de_sistema();
    let rotulos: Vec<SharedString> = opcoes.iter().map(|o| rotulo_do_sistema(o).into()).collect();
    g.set_sistemas_codigo(ModelRc::new(VecModel::from(rotulos)));
    let edicao = edicao_do_perfil(t.sessao.perfil(), &opcoes);
    g.set_ed(edicao.clone());
    t.comecar_edicao(edicao);
    espelhar_colunas(app, t);
    g.set_pedindo_saida(false);
    let (texto, erro) = mensagem.unwrap_or_default();
    g.set_ed_mensagem(texto.into());
    g.set_ed_erro(erro);
    g.set_modo_nome("".into());
    g.set_confirmar_remocao(false);
}

/// Limpa o que foi digitado na marca de teste ("Quem testou" e "O que foi testado"). Só se chama
/// quando o perfil em uso passa a ser outro (a tela abre, escolher, duplicar com sucesso, remover,
/// importar máquina, importar perfil) ou quando a marca valeu. Salvar, renomear, nome recusado e tirar a marca não limpam.
pub(crate) fn limpar_teste(app: &Janela) {
    let g = app.global::<Exportacao>();
    g.set_teste_quem("".into());
    g.set_teste_o_que("".into());
}

/// Escreve no editor a resposta de marcar ou tirar a marca. Se a mudança valeu, refaz a conferência,
/// se ela estava em dia (ver [`TelaDeExportacao::conferir_de_novo_depois_da_marca`]), e diz se a
/// ciência dos avisos caiu. Não limpa o digitado: quem chamou limpa só quando a marca valeu, e
/// devolve `valeu`.
fn responder_ao_teste(
    app: &Janela,
    t: &mut TelaDeExportacao,
    projeto: &Projeto,
    estava_em_dia: bool,
    r: Result<Option<String>, String>,
    feito: &str,
) -> bool {
    let (msg, erro, valeu) = resposta_do_teste(r, feito);
    t.conferir_de_novo_depois_da_marca(projeto, estava_em_dia, valeu);
    let pede_ciencia = valeu && estava_em_dia && t.sessao.avisos_pendentes() > 0;
    let g = app.global::<Exportacao>();
    g.set_ed_mensagem(com_aviso_de_ciencia(msg, pede_ciencia).into());
    g.set_ed_erro(erro);
    valeu
}

/// Roda `f` com a janela, a tela (criada na primeira vez) e o estado do editor.
pub(crate) fn agir(
    ctx: &Ctx,
    tela: &Compartilhada,
    f: impl FnOnce(&Janela, &mut TelaDeExportacao, &mut Estado),
) {
    let Some(app) = ctx.app.upgrade() else { return };
    let (Ok(mut e), Ok(mut t)) = (ctx.estado.try_borrow_mut(), tela.try_borrow_mut()) else {
        return;
    };
    let t = t.get_or_insert_with(TelaDeExportacao::do_disco);
    t.projeto_trocou(e.trocas_de_projeto);
    t.ler_sistemas_do_catalogo(e.catalogo.catalogo());
    f(&app, t, &mut e);
    // O perfil pode ter trocado: a janela "Caminho da fresa" do outro fecha.
    caminho_ui::conferir(&app, &e, Some(t.perfil()));
    espelhar(&app, t, &e.projeto.sessao, e.catalogo.catalogo());
}

/// Dá o projeto aberto a quem não tem o estado do programa, como a edição, que roda a cada tecla
/// (ver [`ligar`]). Chama `f` com o projeto e devolve `true`; com o estado ocupado, não chama e
/// devolve `false`.
pub(crate) type AcessoAoProjeto = Rc<dyn Fn(&mut dyn FnMut(ProjetoDaPrevia<'_>)) -> bool>;

/// O projeto aberto para a prévia, com a versão `(trocas, versão)` que o identifica, como em
/// `caminho_ui::conferir`. A prévia guarda as peças com essa versão (ver `pecas_da_previa`).
#[derive(Clone, Copy)]
pub(crate) struct ProjetoDaPrevia<'a> {
    pub(crate) projeto: &'a Projeto,
    pub(crate) versao: (u64, u64),
}

impl<'a> ProjetoDaPrevia<'a> {
    /// O projeto aberto do estado do programa, com a versão de agora.
    pub(crate) fn do_estado(e: &'a Estado) -> Self {
        Self {
            projeto: e.projeto.sessao.projeto(),
            versao: (e.trocas_de_projeto, e.projeto.sessao.versao_do_projeto()),
        }
    }
}

/// A nota da prévia quando o programa está ocupado e ela não foi refeita (ver
/// [`espelhar_edicao_ocupada`]): o que se vê não passa por atual.
const TEXTO_PREVIA_OCUPADA: &str = "A prévia não foi atualizada agora: o programa estava ocupado. Ela volta a atualizar com a próxima mudança.";

/// Roda `f` com a janela e a tela já criada, sem criá-la, sem ler o catálogo e sem [`espelhar`]:
/// roda a cada mudança de campo da edição, e `espelhar` compara o projeto inteiro. Sai calada se
/// a tela está ocupada (quem a ocupa, como `agir` ou `carregar_edicao`, refaz o que for preciso).
fn com_a_tela(
    janela: &slint::Weak<Janela>,
    tela: &Compartilhada,
    f: impl FnOnce(&Janela, &mut TelaDeExportacao),
) {
    let Some(app) = janela.upgrade() else { return };
    let Ok(mut t) = tela.try_borrow_mut() else {
        return;
    };
    let Some(t) = t.as_mut() else { return };
    f(&app, t);
}

/// Escreve na interface o que a edição em andamento diz (ver [`TelaDeExportacao::retorno_da_edicao`]):
/// a marca de mudança, o problema, o aviso e o texto ao lado das opções. Só com mudança apaga a
/// mensagem, que é da última ação: o "Perfil salvo" não pode sumir quando a gravação recarrega os campos.
fn espelhar_mudanca(app: &Janela, t: &TelaDeExportacao) {
    let g = app.global::<Exportacao>();
    let ed = g.get_ed();
    let r = t.retorno_da_edicao(&ed);
    g.set_ed_mudou(r.mudou);
    g.set_ed_problema(r.problema.into());
    g.set_ed_aviso(r.aviso.into());
    g.set_ed_notas(notas_do_perfil(&t.base_da_edicao(), &ed));
    g.set_ed_notas_dxf(crate::perfil_dxf_ui::notas_do_dxf(t.perfil(), &ed));
    if r.mudou {
        g.set_ed_mensagem("".into());
    } else {
        // Sem mudança, a pergunta de saída não se aplica mais (a pessoa pode ter desfeito a mudança à mão).
        g.set_pedindo_saida(false);
    }
}

/// Escreve na interface a edição em andamento, com o projeto aberto: a mudança (ver
/// [`espelhar_mudanca`]) e, na aba Colunas, a prévia (ver [`espelhar_previa`]).
fn espelhar_edicao(app: &Janela, t: &mut TelaDeExportacao, projeto: ProjetoDaPrevia<'_>) {
    espelhar_mudanca(app, t);
    espelhar_previa(app, t, projeto);
}

/// A prévia da lista na aba Colunas. Só ela a escreve: as outras abas não pagam a conta.
fn espelhar_previa(app: &Janela, t: &mut TelaDeExportacao, projeto: ProjetoDaPrevia<'_>) {
    let g = app.global::<Exportacao>();
    if g.get_aba_vista() != 2 {
        return;
    }
    let previa = t.previa(projeto, &g.get_ed());
    let titulos: Vec<SharedString> = previa.titulos.into_iter().map(Into::into).collect();
    let linhas: Vec<LinhaDaPrevia> = previa
        .linhas
        .into_iter()
        .map(|celulas| LinhaDaPrevia {
            celulas: ModelRc::new(VecModel::from(
                celulas
                    .into_iter()
                    .map(Into::into)
                    .collect::<Vec<SharedString>>(),
            )),
        })
        .collect();
    g.set_previa_titulos(ModelRc::new(VecModel::from(titulos)));
    g.set_previa_linhas(ModelRc::new(VecModel::from(linhas)));
    g.set_previa_nota(previa.nota.into());
}

/// Com o programa ocupado, a edição se espelha sem refazer a prévia: a que está na tela fica, e a
/// nota diz que ela não foi atualizada. Não falha calada.
fn espelhar_edicao_ocupada(app: &Janela, t: &TelaDeExportacao) {
    espelhar_mudanca(app, t);
    let g = app.global::<Exportacao>();
    if g.get_aba_vista() == 2 {
        g.set_previa_nota(TEXTO_PREVIA_OCUPADA.into());
    }
}

/// Termina uma mudança da edição: a prévia com o projeto aberto, ou, com o programa ocupado, a edição
/// sem refazer a prévia (ver [`espelhar_edicao_ocupada`]).
fn espelhar_com_projeto(acesso: &AcessoAoProjeto, app: &Janela, t: &mut TelaDeExportacao) {
    if !acesso(&mut |projeto: ProjetoDaPrevia<'_>| espelhar_edicao(app, t, projeto)) {
        espelhar_edicao_ocupada(app, t);
    }
}

/// A coluna como a tela a mostra: o dado pelo rótulo, o título, e o texto só na de texto fixo.
fn coluna_para_ui(c: &Coluna) -> ColunaDoPerfil {
    ColunaDoPerfil {
        dado: c.campo.rotulo().into(),
        titulo: c.titulo.as_str().into(),
        texto: c.texto.as_deref().unwrap_or_default().into(),
        tem_texto: c.campo == CampoColuna::TextoFixo,
    }
}

/// Escreve na interface as colunas do rascunho (ou do perfil salvo). É um modelo novo: é o que muda
/// quando se inclui, tira ou sobe uma coluna, e refaz as linhas com o título certo.
fn espelhar_colunas(app: &Janela, t: &TelaDeExportacao) {
    let linhas: Vec<ColunaDoPerfil> = t.colunas().iter().map(coluna_para_ui).collect();
    app.global::<Exportacao>()
        .set_colunas(ModelRc::new(VecModel::from(linhas)));
}

/// Troca só a linha `i` do modelo que a tela já tem, para o campo que se digita não perder o foco
/// (ver [`ligar_edicao`]). Sem a linha no modelo, refaz a lista inteira.
fn atualizar_linha_da_coluna(app: &Janela, t: &TelaDeExportacao, i: usize) {
    let Some(c) = t.colunas().get(i) else {
        return;
    };
    let modelo = app.global::<Exportacao>().get_colunas();
    if i < modelo.row_count() {
        modelo.set_row_data(i, coluna_para_ui(c));
    } else {
        espelhar_colunas(app, t);
    }
}

/// Abre o diálogo do sistema para escolher a pasta de destino, sem travar o laço de eventos
/// (ver `escolher_arquivo_para_trazer` em `main.rs`). Nas compilações de teste, `AXIORDOS_TESTE_PASTA`
/// responde no lugar do diálogo.
async fn escolher_destino() -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && let Some(c) = std::env::var_os("AXIORDOS_TESTE_PASTA").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(c));
    }
    rfd::AsyncFileDialog::new()
        .set_title("Pasta onde gravar a exportação")
        .pick_folder()
        .await
        .map(|p| p.path().to_path_buf())
}

/// Liga os callbacks da global `Exportacao` (a tela fica em `ui/exportacao.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let tela: Compartilhada = Rc::new(RefCell::new(None));
    let g = app.global::<Exportacao>();
    // Os dados da aba Colunas, na ordem de `CampoColuna::TODOS` (o índice que a tela devolve).
    g.set_dados_rotulos(ModelRc::new(VecModel::from(
        CampoColuna::TODOS
            .iter()
            .map(|c| SharedString::from(c.rotulo()))
            .collect::<Vec<_>>(),
    )));
    g.set_dados_explicacoes(ModelRc::new(VecModel::from(
        CampoColuna::TODOS
            .iter()
            .map(|c| SharedString::from(c.explicacao()))
            .collect::<Vec<_>>(),
    )));
    // O projeto aberto para a edição, que roda a cada tecla e não tem o estado do programa. Com o
    // estado emprestado, não roda: quem chamou espelha a edição sem a prévia (ver `espelhar_com_projeto`).
    let acesso: AcessoAoProjeto = {
        let ctx = ctx.clone();
        Rc::new(move |f: &mut dyn FnMut(ProjetoDaPrevia<'_>)| {
            ctx.com_estado(|e| f(ProjetoDaPrevia::do_estado(e)))
                .is_some()
        })
    };
    // Só nas compilações de teste: `AXIORDOS_TESTE_EXPORTACAO` abre a tela já conferida (para
    // tirar captura sob Xvfb, onde não há mouse).
    let abrir_ja = cfg!(debug_assertions)
        && std::env::var_os("AXIORDOS_TESTE_EXPORTACAO").is_some_and(|v| !v.is_empty());

    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_abrir(move || {
            // Confere de novo ao abrir: o projeto pode ter mudado desde a última vez.
            agir(&ctx, &tela, |app, t, e| {
                carregar_edicao(app, t, ProjetoDaPrevia::do_estado(e), None);
                limpar_teste(app);
                t.verificar(e.projeto.sessao.projeto());
            });
        });
    }
    if abrir_ja {
        agir(ctx, &tela, |app, t, e| {
            carregar_edicao(app, t, ProjetoDaPrevia::do_estado(e), None);
            limpar_teste(app);
            t.verificar(e.projeto.sessao.projeto());
            app.global::<Exportacao>().set_visivel(true);
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_escolher_perfil(move |i| {
            agir(&ctx, &tela, |app, t, e| {
                let r = t.escolher(usize::try_from(i).unwrap_or(0));
                let trocou = r.is_ok();
                carregar_edicao(
                    app,
                    t,
                    ProjetoDaPrevia::do_estado(e),
                    r.err().map(|m| (m, true)),
                );
                if trocou {
                    limpar_teste(app);
                }
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_verificar(move || {
            agir(&ctx, &tela, |_, t, e| {
                t.verificar(e.projeto.sessao.projeto())
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_ciente(move |i, v| {
            agir(&ctx, &tela, |_, t, _| {
                t.ciente(usize::try_from(i).unwrap_or(usize::MAX), v);
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_ciente_todos(move || agir(&ctx, &tela, |_, t, _| t.ciente_todos()));
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        // "Ver peça": seleciona a chapa no editor e fecha a tela para mostrá-la. Ao reabrir, a
        // conferência continua como estava.
        g.on_ver_peca(move |i| {
            agir(&ctx, &tela, |app, t, e| {
                let alvo = t
                    .linhas()
                    .get(usize::try_from(i).unwrap_or(usize::MAX))
                    .and_then(|l| l.movel.zip(l.chapa));
                if let Some((movel, chapa)) = alvo {
                    e.projeto.sessao.selecionar_chapa(movel, chapa);
                    app.global::<Exportacao>().set_visivel(false);
                    crate::redesenhar(app, e);
                }
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        // "Conferir esta ferragem" (linha da furação, FB009): esconde a exportação e abre o catálogo
        // na ficha da ferragem do projeto. Ao fechar o catálogo, a exportação volta e confere de novo.
        g.on_conferir_ferragem(move |i| {
            agir(&ctx, &tela, |app, t, e| {
                let id = t
                    .linhas()
                    .get(usize::try_from(i).unwrap_or(usize::MAX))
                    .and_then(|l| l.ferragem);
                let Some((codigo, nome)) = id
                    .and_then(|id| e.projeto.sessao.projeto().itens_ferragem().obter(id))
                    .map(|item| (item.codigo.clone(), item.nome.clone()))
                else {
                    return;
                };
                app.global::<Exportacao>().set_visivel(false);
                e.catalogo.abrir_pela_exportacao(&codigo, &nome);
                crate::catalogo_ui::espelhar(app, &e.catalogo, &e.projeto.sessao);
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_exportar(move || {
            if ctx.com_estado(|e| e.dialogo.is_some()).unwrap_or(true) || ctx.ocupado.replace(true)
            {
                return;
            }
            let (ctx2, tela2) = (ctx.clone(), tela.clone());
            let lancado = slint::spawn_local(async move {
                let destino = escolher_destino().await;
                ctx2.ocupado.set(false);
                if let Some(destino) = destino {
                    agir(&ctx2, &tela2, |_, t, e| {
                        t.exportar(e.projeto.sessao.projeto(), &destino, &data_da_exportacao());
                    });
                }
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_confirmar_nome(move |modo, nome| {
            agir(&ctx, &tela, |app, t, e| {
                let r = if modo == "duplicar" {
                    t.duplicar(nome.trim())
                } else {
                    t.renomear(nome.trim())
                };
                // Só a cópia troca o perfil em uso; renomear o mesmo perfil não limpa a marca digitada.
                let duplicou = modo == "duplicar" && r.is_ok();
                let msg = match r {
                    Ok(None) => (
                        if modo == "duplicar" {
                            "Cópia criada e gravada."
                        } else {
                            "Perfil renomeado."
                        }
                        .to_owned(),
                        false,
                    ),
                    Ok(Some(aviso)) => (aviso, true),
                    Err(m) => (m, true),
                };
                let falhou = msg.1;
                carregar_edicao(app, t, ProjetoDaPrevia::do_estado(e), Some(msg));
                if duplicou {
                    limpar_teste(app);
                }
                if falhou {
                    // Mantém o pedido de nome aberto para tentar outro.
                    let g = app.global::<Exportacao>();
                    g.set_modo_nome(modo);
                    g.set_novo_nome(nome);
                }
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_remover(move || {
            agir(&ctx, &tela, |app, t, e| {
                let r = t.remover();
                let removeu = r.is_ok();
                let msg = match r {
                    Ok(None) => ("Perfil removido.".to_owned(), false),
                    Ok(Some(aviso)) => (aviso, true),
                    Err(m) => (m, true),
                };
                carregar_edicao(app, t, ProjetoDaPrevia::do_estado(e), Some(msg));
                if removeu {
                    limpar_teste(app);
                }
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_salvar_perfil(move |edicao| {
            agir(&ctx, &tela, |app, t, e| {
                // Salvar pode tirar a marca (o que a lista escreve mudou): compara antes e depois.
                let tinha_marca = t.perfil().situacao_do_teste.is_some();
                match t.salvar_edicao(&edicao) {
                    Ok(gravou) => {
                        let tirou = tinha_marca && t.perfil().situacao_do_teste.is_none();
                        let (msg, erro) = match gravou {
                            None => {
                                let lidas = descricao_das_brocas(&t.perfil().usinagem.brocas);
                                (texto_do_perfil_salvo(&lidas, tirou), false)
                            }
                            Some(aviso) => (com_aviso_da_marca(aviso, tirou), true),
                        };
                        // O digitado na marca fica no editor: se a seção do teste está na tela, avisa
                        // que ele não foi marcado.
                        let g = app.global::<Exportacao>();
                        let msg = com_aviso_do_teste_digitado(
                            msg,
                            g.get_teste_quem().as_str(),
                            g.get_teste_o_que().as_str(),
                            t.perfil(),
                        );
                        carregar_edicao(app, t, ProjetoDaPrevia::do_estado(e), Some((msg, erro)));
                    }
                    Err(erros) => {
                        let g = app.global::<Exportacao>();
                        g.set_ed_mensagem(erros.join("\n").into());
                        g.set_ed_erro(true);
                    }
                }
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        // Marcar e tirar a marca usam o perfil salvo: não chamam `carregar_edicao`, para o que está
        // digitado no editor não sumir.
        g.on_marcar_teste(move |quem, o_que| {
            agir(&ctx, &tela, |app, t, e| {
                let projeto = e.projeto.sessao.projeto();
                let estava_em_dia = t.conferido_em(projeto);
                let r = t.marcar_teste(quem.as_str(), o_que.as_str(), &data_da_exportacao());
                // Só a marca que valeu limpa o digitado: a recusa deixa o texto. Erro de gravação
                // também limpa, porque a marca valeu na memória.
                if responder_ao_teste(app, t, projeto, estava_em_dia, r, "Teste marcado.") {
                    limpar_teste(app);
                }
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_tirar_teste(move || {
            agir(&ctx, &tela, |app, t, e| {
                let projeto = e.projeto.sessao.projeto();
                let estava_em_dia = t.conferido_em(projeto);
                let r = t.tirar_teste();
                // Tirar a marca não mexe no digitado.
                responder_ao_teste(app, t, projeto, estava_em_dia, r, "Marca de teste tirada.");
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        // "Copiar linhas": o texto sai devolvido para o campo da tela, que o põe na área de transferência
        // (ver `exportacao.slint`). Devolve "" quando não copiou; o motivo fica em `resultado`.
        g.on_copiar_linhas(move || {
            let mut texto = String::new();
            agir(&ctx, &tela, |_, t, e| {
                texto = t.copiar_linhas(e.projeto.sessao.projeto());
            });
            texto.into()
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        // "Trazer códigos do catálogo": leva o código novo às cópias com a mesma medida. Só o código
        // muda; a conferência é refeita e a janela principal redesenhada (desfazer e "não salvo").
        g.on_trazer_codigos(move || {
            agir(&ctx, &tela, |app, t, e| {
                let r = e
                    .projeto
                    .sessao
                    .atualizar_codigos_externos(e.catalogo.catalogo());
                t.verificar(e.projeto.sessao.projeto());
                t.resultado = texto_da_troca_de_codigos(&r);
                crate::redesenhar(app, e);
            });
        });
    }
    ligar_edicao(&app, &tela, &acesso);
    crate::perfil_arquivo_ui::ligar(ctx, &tela);
    maquina_ui::ligar(ctx, &tela);
}

/// Liga o aviso de mudança não salva da edição: a cada campo mudado, `on_edicao_mudou` (ver
/// `espelhar_edicao`), e "Descartar mudanças" e "Fechar sem salvar", que voltam ao perfil salvo.
/// Não precisa do estado do programa, só da janela e da tela, para o teste rodar a ligação de verdade.
fn ligar_edicao(app: &Janela, tela: &Compartilhada, acesso: &AcessoAoProjeto) {
    let g = app.global::<Exportacao>();
    let janela = app.as_weak();
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        // A cada mudança de campo da edição: a faixa de mudança não salva e, na aba Colunas, a prévia.
        g.on_edicao_mudou(move || {
            com_a_tela(&janela, &tela, |app, t| {
                espelhar_com_projeto(&acesso, app, t)
            });
        });
    }
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        g.on_coluna_incluir(move |i| {
            com_a_tela(&janela, &tela, |app, t| {
                t.incluir_coluna(usize::try_from(i).unwrap_or(usize::MAX));
                espelhar_colunas(app, t);
                espelhar_com_projeto(&acesso, app, t);
            });
        });
    }
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        g.on_coluna_tirar(move |i| {
            com_a_tela(&janela, &tela, |app, t| {
                t.tirar_coluna(usize::try_from(i).unwrap_or(usize::MAX));
                espelhar_colunas(app, t);
                espelhar_com_projeto(&acesso, app, t);
            });
        });
    }
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        g.on_coluna_mover(move |i, para_cima| {
            com_a_tela(&janela, &tela, |app, t| {
                t.mover_coluna(usize::try_from(i).unwrap_or(usize::MAX), para_cima);
                espelhar_colunas(app, t);
                espelhar_com_projeto(&acesso, app, t);
            });
        });
    }
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        // Título e texto a cada tecla: troca só a linha (ver `atualizar_linha_da_coluna`), para o campo
        // não perder o foco. Não refaz o modelo inteiro.
        g.on_coluna_titulo(move |i, titulo| {
            com_a_tela(&janela, &tela, |app, t| {
                let i = usize::try_from(i).unwrap_or(usize::MAX);
                t.titular_coluna(i, titulo.as_str());
                atualizar_linha_da_coluna(app, t, i);
                espelhar_com_projeto(&acesso, app, t);
            });
        });
    }
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        g.on_coluna_texto(move |i, texto| {
            com_a_tela(&janela, &tela, |app, t| {
                let i = usize::try_from(i).unwrap_or(usize::MAX);
                t.escrever_na_coluna(i, texto.as_str());
                atualizar_linha_da_coluna(app, t, i);
                espelhar_com_projeto(&acesso, app, t);
            });
        });
    }
    {
        let (janela, tela, acesso) = (janela.clone(), tela.clone(), acesso.clone());
        // O digitado na marca de teste fica como está (quem limpa é só `limpar_teste`). Com o programa
        // ocupado, o perfil salvo volta sem a prévia, que a nota diz.
        g.on_descartar_edicao(move || {
            com_a_tela(&janela, &tela, |app, t| {
                if !acesso(&mut |projeto: ProjetoDaPrevia<'_>| {
                    carregar_edicao(app, t, projeto, None)
                }) {
                    carregar_campos(app, t, None);
                    espelhar_edicao_ocupada(app, t);
                }
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use configuracao_disco::{Sistema, pasta_a_partir_do_ambiente};
    use fabricacao::perfil::Camadas;
    use modelo::{
        Ambiente, Chapa, Fitas, Material, Medida, Movel, Origem, Papel, TipoMaterial,
        Transformacao, Usinagem, Veio,
    };

    #[test]
    fn a_linha_da_versao_mostra_numero_nome_e_codigo_do_movel() {
        let linha = versao_para_ui(VersaoDoMovel {
            numero: "A-01".into(),
            nome: "Balcão".into(),
            codigo: "4XWW".into(),
        });
        assert_eq!(linha.numero.as_str(), "A-01");
        assert_eq!(linha.nome.as_str(), "Balcão");
        assert_eq!(linha.codigo.as_str(), "4XWW");
    }

    #[test]
    fn a_pasta_dos_perfis_fica_dentro_da_pasta_de_configuracao() {
        let config = pasta_a_partir_do_ambiente(Sistema::Outro, |n| {
            (n == "XDG_CONFIG_HOME").then(|| "/x".to_owned())
        })
        .expect("pasta");
        let perfis = pasta_dos_perfis_em(&config);
        assert!(perfis.starts_with(&config));
        assert_eq!(perfis.file_name().and_then(|n| n.to_str()), Some("perfis"));
    }

    #[test]
    fn catalogo_grava_e_carrega_na_pasta_dos_perfis() {
        let raiz = std::env::temp_dir().join(format!("axiordos-exp-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut c = CatalogoDePerfis::novo();
        let origem = c.fabrica()[0].identificacao.nome.clone();
        c.duplicar(&origem, "Minha serraria").expect("duplica");
        c.gravar_em(&pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa().len(), 1);
        assert!(lido.problemas().is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    fn pasta_temp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-tela-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn a_data_sai_em_aaaa_mm_dd_no_fuso_pedido() {
        use chrono::{FixedOffset, Utc};
        let em = |segundos: u64| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(segundos);
        let brasilia = FixedOffset::west_opt(3 * 3600).unwrap();
        assert_eq!(data_aaaa_mm_dd(em(0), &Utc), "1970-01-01");
        // 2000-02-29 00:00:00 UTC e o último segundo desse dia.
        assert_eq!(data_aaaa_mm_dd(em(951_782_400), &Utc), "2000-02-29");
        assert_eq!(data_aaaa_mm_dd(em(951_868_799), &Utc), "2000-02-29");
        assert_eq!(data_aaaa_mm_dd(em(951_868_800), &Utc), "2000-03-01");
        // Em Brasília (UTC-3) o dia só vira às 03h UTC: 00h30 UTC de 1º de março ainda é 29.
        assert_eq!(
            data_aaaa_mm_dd(em(951_868_800 + 1800), &brasilia),
            "2000-02-29"
        );
        assert_eq!(
            data_aaaa_mm_dd(em(951_868_800 + 3 * 3600), &brasilia),
            "2000-03-01"
        );
        // Leste de UTC: 23h UTC de 29 já é dia 1º em Tóquio (UTC+9).
        let toquio = FixedOffset::east_opt(9 * 3600).unwrap();
        assert_eq!(
            data_aaaa_mm_dd(em(951_868_800 - 3600), &toquio),
            "2000-03-01"
        );
        // Antes de 1970 não quebra.
        assert_eq!(
            data_aaaa_mm_dd(
                SystemTime::UNIX_EPOCH - std::time::Duration::from_secs(1),
                &Utc
            ),
            "1969-12-31"
        );
        let hoje = data_da_exportacao();
        assert_eq!(hoje.len(), 10);
        assert_eq!(&hoje[4..5], "-");
        assert!(!hoje.contains("UTC"));
    }

    #[test]
    fn virgula_e_decimal_e_a_tela_descreve_como_leu() {
        let b = interpretar_brocas("5,8").expect("lê");
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].mm(), 5.8);
        assert_eq!(descricao_das_brocas(&b), "1 broca: 5,8 mm");
        assert!(interpretar_brocas("5,8,15").is_err());
        let b = interpretar_brocas("5; 8").expect("lê");
        assert_eq!(descricao_das_brocas(&b), "2 brocas: 5 / 8 mm");
        assert!(descricao_das_brocas(&[]).contains("qualquer diâmetro"));
    }

    #[test]
    fn troca_de_projeto_descarta_a_conferencia_e_a_ciencia() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let p = editor::exemplo::projeto_de_exemplo();
        t.projeto_trocou(0);
        t.verificar(&p);
        t.ciente_todos();
        assert!(!t.linhas().is_empty());
        t.projeto_trocou(0);
        assert!(!t.linhas().is_empty(), "mesmo projeto: mantém");
        t.projeto_trocou(1);
        assert!(t.linhas().is_empty());
        assert!(!t.situacao(&p).0);
        assert!(t.situacao(&p).1.contains("confira"));
    }

    #[test]
    fn brocas_aceitam_lista_com_ponto_e_virgula() {
        let b = interpretar_brocas("5; 8; 15; 35").expect("lê");
        assert_eq!(b.len(), 4);
        assert_eq!(b[3].mm(), 35.0);
        assert_eq!(texto_das_brocas(&b), "5; 8; 15; 35");
        assert_eq!(interpretar_brocas("5,5; 8").expect("lê")[0].mm(), 5.5);
        assert_eq!(
            texto_das_brocas(&interpretar_brocas("5,5").expect("lê")),
            "5,5"
        );
        assert!(interpretar_brocas("  ").expect("vazio").is_empty());
        assert!(interpretar_brocas("5; abc").is_err());
        assert!(interpretar_brocas("0").is_err());
        assert!(interpretar_brocas("-3").is_err());
    }

    #[test]
    fn linha_do_fb009_com_ferragem_mostra_o_atalho_de_conferir() {
        let mut l = LinhaDaTela {
            nivel: Nivel::Erro,
            codigo: "FB009",
            mensagem: "texto".to_owned(),
            numero_peca: None,
            chapa: None,
            movel: None,
            ferragem: None,
            chave: "k".to_owned(),
            pede_ciencia: false,
            aceito: false,
            bloqueia: Saidas::default(),
        };
        assert!(!linha_para_ui(&l).tem_ferragem);
        l.ferragem = Some(modelo::Id::novo());
        assert!(linha_para_ui(&l).tem_ferragem);
        l.codigo = "FB004";
        assert!(!linha_para_ui(&l).tem_ferragem);
    }

    #[test]
    fn linha_vira_modelo_da_interface() {
        let l = LinhaDaTela {
            nivel: Nivel::Aviso,
            codigo: "FB101",
            mensagem: "texto".to_owned(),
            numero_peca: Some("A-01-02".to_owned()),
            chapa: None,
            movel: None,
            ferragem: None,
            chave: "k".to_owned(),
            pede_ciencia: true,
            aceito: false,
            bloqueia: Saidas::default(),
        };
        let u = linha_para_ui(&l);
        assert_eq!(u.nivel, 1);
        assert_eq!(u.numero_peca.as_str(), "A-01-02");
        assert!(u.pede_ciencia && !u.aceito && !u.tem_peca);
        assert_eq!(nivel_da_tela(Nivel::Erro), 0);
        assert_eq!(nivel_da_tela(Nivel::Informacao), 2);
    }

    #[test]
    fn rotulos_marcam_os_de_fabrica() {
        let mut c = CatalogoDePerfis::novo();
        let origem = c.fabrica()[0].identificacao.nome.clone();
        c.duplicar(&origem, "Minha serraria").expect("duplica");
        let t = TelaDeExportacao::nova(c, None);
        let r = t.rotulos();
        assert!(r[0].ends_with("(de fábrica)"));
        assert_eq!(r.last().map(String::as_str), Some("Minha serraria"));
        assert!(t.perfil_e_de_fabrica());
    }

    #[test]
    fn edicao_de_ida_e_volta_e_erros_de_campo() {
        let t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let p = t.sessao.perfil().clone();
        let sistemas = t.opcoes_de_sistema();
        let mut e = edicao_do_perfil(&p, &sistemas);
        let igual = perfil_da_edicao(&p, &e, &sistemas).expect("sem mudar nada vale");
        assert_eq!(igual, p);
        e.casas = "9".into();
        e.serra = "abc".into();
        e.brocas = "x".into();
        let erros = perfil_da_edicao(&p, &e, &sistemas).expect_err("campos ruins");
        assert_eq!(erros.len(), 2, "{erros:?}");
        e.serra = "3,2".into();
        e.brocas = "5; 8".into();
        e.separador = 2;
        e.casas = "1".into();
        let novo = perfil_da_edicao(&p, &e, &sistemas).expect("vale");
        assert_eq!(novo.plano.espessura_serra.mm(), 3.2);
        assert_eq!(novo.usinagem.brocas.len(), 2);
        assert_eq!(novo.lista.separador, SeparadorColunas::Tabulacao);
        // Sem máquina, a caixa do G-code não aparece; com ela, as duas caixas de CNC vão e voltam.
        assert!(!e.tem_maquina && !e.gcode);
        let cnc = fabricacao::perfis_de_fabrica().remove(3);
        let mut e = edicao_do_perfil(&cnc, &sistemas);
        assert!(e.tem_maquina && e.gcode);
        assert_eq!(
            perfil_da_edicao(&cnc, &e, &sistemas).expect("sem mudar"),
            cnc
        );
        (e.gcode, e.chapas) = (false, !e.chapas);
        let novo = perfil_da_edicao(&cnc, &e, &sistemas).expect("vale");
        assert!(!novo.identificacao.saidas.gcode);
        assert_ne!(
            novo.identificacao.saidas.chapas,
            cnc.identificacao.saidas.chapas
        );
        assert_eq!(
            novo.maquina, cnc.maquina,
            "o editor não mexe no cadastro da máquina"
        );
    }

    #[test]
    fn todo_perfil_de_fabrica_vai_e_volta_igual_pela_tela() {
        for p in fabricacao::perfis_de_fabrica() {
            let sistemas =
                opcoes_de_sistema(&[], p.identificacao.sistema_codigo_externo.as_deref());
            let e = edicao_do_perfil(&p, &sistemas);
            assert_eq!(
                perfil_da_edicao(&p, &e, &sistemas).expect("de fábrica vale"),
                p,
                "{}",
                p.identificacao.nome
            );
        }
    }

    /// O campo de marca de uma face na edição.
    fn marca_da_face(e: &mut EdicaoPerfil, face: Face) -> &mut bool {
        match face {
            Face::Principal => &mut e.face_principal,
            Face::Verso => &mut e.face_verso,
            Face::C1 => &mut e.face_c1,
            Face::C2 => &mut e.face_c2,
            Face::L1 => &mut e.face_l1,
            Face::L2 => &mut e.face_l2,
        }
    }

    #[test]
    fn cada_opcao_da_usinagem_muda_so_o_seu_campo() {
        let base = fabricacao::perfis_de_fabrica().remove(1);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        let edicao = edicao_do_perfil(&base, &sistemas);
        let montado = |e: &EdicaoPerfil| montar_perfil(&base, e, &sistemas).expect("a edição vale");

        let mut e = edicao.clone();
        e.rasgo_com = 1;
        let mut esperado = base.clone();
        esperado.usinagem.rasgo = FerramentaRasgo::Serra;
        assert_eq!(montado(&e), esperado, "rasgo_com = 1");

        let mut e = edicao.clone();
        e.virar = 1;
        let mut esperado = base.clone();
        esperado.usinagem.virar_em_torno_de = LadoDaPeca::Comprimento;
        assert_eq!(montado(&e), esperado, "virar = 1");

        let mut e = edicao.clone();
        e.furo_de_borda = true;
        let mut esperado = base.clone();
        esperado.usinagem.aceita_furo_de_borda = true;
        assert_eq!(montado(&e), esperado, "furo_de_borda ligado");

        // Cada face trocada uma de cada vez: sai da lista se estava, e entra no fim se não estava.
        for face in Face::TODAS {
            let mut e = edicao.clone();
            let estava = base.usinagem.faces_usinadas.contains(&face);
            *marca_da_face(&mut e, face) = !estava;
            let mut esperado = base.clone();
            if estava {
                esperado.usinagem.faces_usinadas.retain(|f| *f != face);
            } else {
                esperado.usinagem.faces_usinadas.push(face);
            }
            assert_eq!(montado(&e), esperado, "face {face:?} trocada");
        }

        // Fora da lista, a primeira opção: fresa e em torno da largura.
        for fora in [-1, 9] {
            let mut e = edicao.clone();
            e.rasgo_com = fora;
            e.virar = fora;
            let mut esperado = base.clone();
            esperado.usinagem.rasgo = FerramentaRasgo::Fresa;
            esperado.usinagem.virar_em_torno_de = LadoDaPeca::Largura;
            assert_eq!(montado(&e), esperado, "índice {fora} fora da lista");
        }
    }

    #[test]
    fn faces_da_edicao_guarda_a_ordem() {
        let base = [Face::Verso, Face::Principal, Face::C1];
        assert_eq!(
            faces_da_edicao(&base, &[Face::Principal, Face::C1, Face::L2]),
            [Face::Principal, Face::C1, Face::L2]
        );
        assert_eq!(
            faces_da_edicao(
                &[Face::Verso, Face::Principal],
                &[Face::Verso, Face::Principal]
            ),
            [Face::Verso, Face::Principal]
        );
        assert!(faces_da_edicao(&[Face::Verso, Face::Principal], &[]).is_empty());
        // Faces novas, sem base: na ordem de `Face::TODAS`, não na ordem em que foram marcadas.
        assert_eq!(
            faces_da_edicao(&[], &[Face::L2, Face::Principal]),
            [Face::Principal, Face::L2]
        );
    }

    #[test]
    fn serra_e_face_principal_se_explicam_na_hora() {
        // O perfil 3 ("CNC de exemplo") tem G-code: a serra no rasgo e a face principal sem marca
        // são problemas da saída de G-code.
        let mut t = tela_com_copia_de(3);
        let mut e = editar(&mut t);
        e.rasgo_com = 1;
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("Ferramenta do rasgo: o G-code faz o rasgo com fresa"),
            "{}",
            r.problema
        );

        let mut e = editar(&mut t);
        e.face_principal = false;
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("Faces usinadas: o G-code usina a face principal"),
            "{}",
            r.problema
        );
    }

    /// Uma tela com a cópia "Central" do perfil de fábrica `indice` (cópia não é de fábrica: tem
    /// mudança quando a edição muda).
    fn tela_com_copia_de(indice: usize) -> TelaDeExportacao {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(indice).expect("perfil de fábrica");
        assert!(t.duplicar("Central").is_ok());
        t
    }

    /// O problema do nome "furo" no DXF R12 (minúscula não vale, e o programa não converte).
    const PROBLEMA_FURO_MINUSCULO: &str = "Camada \"Furo de face\": caractere 'f' não vale em camada do DXF R12, que só aceita A-Z 0-9 _ - $ (o R12 só aceita maiúsculas, e o programa não converte)";

    #[test]
    fn opcoes_do_dxf_vao_e_voltam() {
        let mut p = fabricacao::perfis_de_fabrica().remove(1);
        p.identificacao.saidas.dxf = false;
        p.usinagem.versao_dxf = VersaoDxf::R2000;
        p.usinagem.unidade = UnidadeDxf::Polegada;
        p.usinagem.origem = OrigemPeca {
            canto: Canto::SuperiorDireito,
            eixo_x: LadoDaPeca::Largura,
        };
        p.usinagem.momento = MomentoDaUsinagem::DepoisDaFita;
        p.usinagem.profundidade_maxima = Medida::de_mm(12.5);
        p.usinagem.camadas = Camadas {
            furo_face: "T1".to_owned(),
            furo_escareado: "T2".to_owned(),
            furo_borda: "T3".to_owned(),
            rasgo: "T4".to_owned(),
            rebaixo: "T5".to_owned(),
            recorte: "T6".to_owned(),
            contorno: "T7".to_owned(),
        };
        let sistemas = opcoes_de_sistema(&[], p.identificacao.sistema_codigo_externo.as_deref());
        let e = edicao_do_perfil(&p, &sistemas);
        assert_eq!(e.profundidade.as_str(), "12,5");
        assert_eq!(perfil_da_edicao(&p, &e, &sistemas).expect("vai e volta"), p);
    }

    #[test]
    fn cada_opcao_do_dxf_muda_so_o_seu_campo() {
        let base = fabricacao::perfis_de_fabrica().remove(1);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        let ida = edicao_do_perfil(&base, &sistemas);

        for (valor, unidade) in [
            (0, UnidadeDxf::Milimetro),
            (1, UnidadeDxf::Centimetro),
            (2, UnidadeDxf::Polegada),
        ] {
            let mut e = ida.clone();
            e.unidade = valor;
            let mut esperado = base.clone();
            esperado.usinagem.unidade = unidade;
            assert_eq!(
                perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
                esperado,
                "unidade {valor}"
            );
            // A ida: o perfil esperado, visto pela tela, dá a mesma edição.
            assert_eq!(
                edicao_do_perfil(&esperado, &sistemas),
                e,
                "ida da unidade {valor}"
            );
        }

        for (valor, canto) in [
            (0, Canto::InferiorEsquerdo),
            (1, Canto::InferiorDireito),
            (2, Canto::SuperiorEsquerdo),
            (3, Canto::SuperiorDireito),
        ] {
            let mut e = ida.clone();
            e.canto = valor;
            let mut esperado = base.clone();
            esperado.usinagem.origem.canto = canto;
            assert_eq!(
                perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
                esperado,
                "canto {valor}"
            );
            assert_eq!(
                edicao_do_perfil(&esperado, &sistemas),
                e,
                "ida do canto {valor}"
            );
        }

        for (valor, eixo) in [(0, LadoDaPeca::Comprimento), (1, LadoDaPeca::Largura)] {
            let mut e = ida.clone();
            e.eixo_x = valor;
            let mut esperado = base.clone();
            esperado.usinagem.origem.eixo_x = eixo;
            assert_eq!(
                perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
                esperado,
                "eixo X {valor}"
            );
            assert_eq!(
                edicao_do_perfil(&esperado, &sistemas),
                e,
                "ida do eixo X {valor}"
            );
        }

        for (valor, momento) in [
            (0, MomentoDaUsinagem::AntesDaFita),
            (1, MomentoDaUsinagem::DepoisDaFita),
        ] {
            let mut e = ida.clone();
            e.momento = valor;
            let mut esperado = base.clone();
            esperado.usinagem.momento = momento;
            assert_eq!(
                perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
                esperado,
                "momento {valor}"
            );
            assert_eq!(
                edicao_do_perfil(&esperado, &sistemas),
                e,
                "ida do momento {valor}"
            );
        }
    }

    #[test]
    fn as_sete_camadas_vao_para_o_lugar_certo() {
        let base = fabricacao::perfis_de_fabrica().remove(1);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        let mut e = edicao_do_perfil(&base, &sistemas);
        e.cam_furo_face = "C1".into();
        e.cam_furo_escareado = "C2".into();
        e.cam_furo_borda = "C3".into();
        e.cam_rasgo = "C4".into();
        e.cam_rebaixo = "C5".into();
        e.cam_recorte = "C6".into();
        e.cam_contorno = "C7".into();
        let mut esperado = base.clone();
        esperado.usinagem.camadas = Camadas {
            furo_face: "C1".to_owned(),
            furo_escareado: "C2".to_owned(),
            furo_borda: "C3".to_owned(),
            rasgo: "C4".to_owned(),
            rebaixo: "C5".to_owned(),
            recorte: "C6".to_owned(),
            contorno: "C7".to_owned(),
        };
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado
        );
    }

    #[test]
    fn indice_do_dxf_fora_da_lista_vale_a_primeira_opcao() {
        for i in [-1, 9] {
            assert_eq!(versao_dxf_do_indice(i), VersaoDxf::R12, "versão {i}");
            assert_eq!(unidade_do_indice(i), UnidadeDxf::Milimetro, "unidade {i}");
            assert_eq!(canto_do_indice(i), Canto::InferiorEsquerdo, "canto {i}");
            assert_eq!(eixo_do_indice(i), LadoDaPeca::Comprimento, "eixo {i}");
            assert_eq!(
                momento_do_indice(i),
                MomentoDaUsinagem::AntesDaFita,
                "momento {i}"
            );
        }
    }

    #[test]
    fn profundidade_maxima_na_tela() {
        let base = fabricacao::perfis_de_fabrica().remove(1);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        let ida = edicao_do_perfil(&base, &sistemas);

        for vazio in ["", "  "] {
            let mut e = ida.clone();
            e.profundidade = vazio.into();
            let p = montar_perfil(&base, &e, &sistemas).expect("vazio é sem limite");
            assert_eq!(p.usinagem.profundidade_maxima, None, "{vazio:?}");
        }
        for (texto, mm) in [("15", 15.0), ("12,5", 12.5)] {
            let mut e = ida.clone();
            e.profundidade = texto.into();
            let p = montar_perfil(&base, &e, &sistemas).expect("vale");
            assert_eq!(p.usinagem.profundidade_maxima, Medida::de_mm(mm), "{texto}");
        }

        let casos = [
            (
                "0",
                "Profundidade máxima: precisa ser maior que zero (ou vazia, sem limite)",
            ),
            ("-1", "profundidade máxima: use um número de zero para cima"),
            ("x", "profundidade máxima: \"x\" não é um número"),
        ];
        for (texto, esperado) in casos {
            let mut e = ida.clone();
            e.profundidade = texto.into();
            let erros = perfil_da_edicao(&base, &e, &sistemas).expect_err(texto);
            assert_eq!(erros, vec![esperado.to_owned()], "{texto}");
        }
    }

    #[test]
    fn problema_na_camada_se_explica_na_hora() {
        let mut t = tela_com_copia_de(1);
        let mut e = editar(&mut t);
        let a31 = "A".repeat(31);
        let a32 = "A".repeat(32);
        let casos = [
            ("furo", PROBLEMA_FURO_MINUSCULO),
            ("", "Camada \"Furo de face\": modelo de camada vazio"),
            (
                "FURO_{largura}",
                "Camada \"Furo de face\": a variável {largura} não existe nessa operação (valem: diametro, profundidade, face, ferramenta, passante)",
            ),
            (
                "FURO_{diametro",
                "Camada \"Furo de face\": chave '{' sem '}' no fim",
            ),
            (
                "FURO_{diametro}_{profundidade}_{passante}_{face}",
                "Camada \"Furo de face\": no pior caso o nome tem 39 caracteres e o DXF R12 aceita no máximo 31: encurte o modelo",
            ),
            (a31.as_str(), ""),
            (
                a32.as_str(),
                "Camada \"Furo de face\": no pior caso o nome tem 32 caracteres e o DXF R12 aceita no máximo 31: encurte o modelo",
            ),
        ];
        for (modelo, esperado) in casos {
            e.cam_furo_face = modelo.into();
            assert_eq!(t.retorno_da_edicao(&e).problema, esperado, "{modelo}");
        }
    }

    #[test]
    fn r2000_so_e_problema_com_o_dxf_ligado() {
        let mut t = tela_com_copia_de(1);
        let mut p = t.perfil().clone();
        p.identificacao.saidas.dxf = false;
        p.usinagem.versao_dxf = VersaoDxf::R2000;
        assert!(t.trocar("Central", p).is_ok());
        let mut e = editar(&mut t);
        e.unidade = 1; // uma mudança, para a conferência rodar
        assert_eq!(t.retorno_da_edicao(&e).problema, "", "DXF desligado");
        e.dxf = true;
        assert!(
            t.retorno_da_edicao(&e)
                .problema
                .starts_with("Versão do DXF: R2000 ainda não suportado"),
            "DXF ligado"
        );
        e.versao_dxf = 0;
        assert_eq!(t.retorno_da_edicao(&e).problema, "", "R12 com DXF ligado");
    }

    #[test]
    fn usar_r12_passa_as_camadas_pela_regra_do_r12() {
        let mut t = tela_com_copia_de(1);
        let mut p = t.perfil().clone();
        p.identificacao.saidas.dxf = false;
        p.usinagem.versao_dxf = VersaoDxf::R2000;
        p.usinagem.camadas.furo_face = "furo".to_owned();
        assert!(t.trocar("Central", p).is_ok());
        let mut e = editar(&mut t);
        e.nome = "Outra central".into();
        assert_eq!(
            t.retorno_da_edicao(&e).problema,
            "",
            "R2000 aceita minúscula"
        );
        e.versao_dxf = 0;
        assert_eq!(t.retorno_da_edicao(&e).problema, PROBLEMA_FURO_MINUSCULO);
    }

    #[test]
    fn depois_da_fita_nao_vale_com_arranjo_livre() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(3).expect("CNC de exemplo");
        assert!(t.duplicar("Central").is_ok());
        let mut e = editar(&mut t);
        e.momento = 1;
        let problema = t.retorno_da_edicao(&e).problema;
        assert!(
            problema.starts_with("Momento da usinagem: o arranjo livre põe"),
            "{problema}"
        );
    }

    #[test]
    fn mudar_o_desenho_pede_peca_de_teste() {
        const PECA_DE_TESTE: &str =
            " O DXF sai diferente: faça uma peça de teste na máquina antes de produzir.";
        // Mudança de um campo só, sobre a cópia do perfil 1 (DXF por peça ligado).
        let aviso_com = |mudar: &dyn Fn(&mut EdicaoPerfil)| {
            let mut t = tela_com_copia_de(1);
            let mut e = editar(&mut t);
            mudar(&mut e);
            t.retorno_da_edicao(&e).aviso
        };
        type Mudanca = Box<dyn Fn(&mut EdicaoPerfil)>;
        let desenho: Vec<(&str, Mudanca)> = vec![
            ("unidade", Box::new(|e| e.unidade = 1)),
            ("canto", Box::new(|e| e.canto = 1)),
            ("momento", Box::new(|e| e.momento = 1)),
            (
                "cam_rasgo",
                Box::new(|e| e.cam_rasgo = "RASGO_P{profundidade}".into()),
            ),
            ("rasgo_com", Box::new(|e| e.rasgo_com = 1)),
            ("face_verso", Box::new(|e| e.face_verso = false)),
            ("virar", Box::new(|e| e.virar = 1)),
            (
                "furo de borda com face_c1",
                Box::new(|e| {
                    e.furo_de_borda = true;
                    e.face_c1 = true;
                }),
            ),
            (
                "furo de borda, face_c1 e cam_furo_borda",
                Box::new(|e| {
                    e.furo_de_borda = true;
                    e.face_c1 = true;
                    e.cam_furo_borda = "BORDA_D{diametro}_P{profundidade}".into();
                }),
            ),
        ];
        for (nome, mudar) in &desenho {
            let aviso = aviso_com(mudar.as_ref());
            assert!(aviso.ends_with(PECA_DE_TESTE), "{nome}: {aviso}");
        }
        // Perfil salvo com furo de borda e a face C1: a camada do furo de borda sai, e só mudar o
        // nome dela pede a peça de teste (`desenho_muda` só olha essa camada quando ela sai).
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(1).expect("perfil 1 de fábrica");
        assert!(t.duplicar("Central").is_ok());
        let mut salvo = t.perfil().clone();
        salvo.usinagem.aceita_furo_de_borda = true;
        salvo.usinagem.faces_usinadas.push(Face::C1);
        assert!(t.trocar("Central", salvo).is_ok());
        let mut e = editar(&mut t);
        e.cam_furo_borda = "BORDA_D{diametro}_P{profundidade}".into();
        let aviso = t.retorno_da_edicao(&e).aviso;
        assert!(
            aviso.ends_with(PECA_DE_TESTE),
            "furo de borda salvo, só a camada muda: {aviso}"
        );
        // Brocas, profundidade e só o nome não mudam o desenho. Nem o furo de borda sem borda
        // marcada, nem a camada do furo de borda, nem a face de borda sem o furo: nada sai.
        let sem_desenho: Vec<(&str, Mudanca)> = vec![
            ("brocas", Box::new(|e| e.brocas = "8".into())),
            ("profundidade", Box::new(|e| e.profundidade = "15".into())),
            ("nome", Box::new(|e| e.nome = "Outra".into())),
            (
                "furo_de_borda sem borda",
                Box::new(|e| e.furo_de_borda = true),
            ),
            (
                "cam_furo_borda sozinha",
                Box::new(|e| e.cam_furo_borda = "BORDA_D{diametro}_P{profundidade}".into()),
            ),
            ("face_c1 sem furo de borda", Box::new(|e| e.face_c1 = true)),
        ];
        for (nome, mudar) in &sem_desenho {
            let aviso = aviso_com(mudar.as_ref());
            assert!(!aviso.contains("peça de teste"), "{nome}: {aviso}");
        }
        // Com o DXF desligado, a unidade não pede a peça de teste.
        let desligado = aviso_com(&|e: &mut EdicaoPerfil| {
            e.dxf = false;
            e.unidade = 1;
        });
        assert!(!desligado.contains("peça de teste"), "{desligado}");

        // Só o DXF por chapa (perfil 3, com arranjo livre): a unidade e a camada pedem a peça de
        // teste; o canto não, porque a chapa não usa a origem; o furo de borda e a virada não,
        // porque a chapa não os leva.
        let so_chapa = |mudar: &dyn Fn(&mut EdicaoPerfil)| {
            let mut t = tela_com_copia_de(3);
            let mut e = editar(&mut t);
            e.dxf = false;
            e.chapas = true;
            mudar(&mut e);
            t.retorno_da_edicao(&e).aviso
        };
        let aviso_unidade = so_chapa(&|e| e.unidade = 1);
        assert!(aviso_unidade.ends_with(PECA_DE_TESTE), "{aviso_unidade}");
        let aviso_camada = so_chapa(&|e| e.cam_contorno = "CORTE_CHAPA".into());
        assert!(aviso_camada.ends_with(PECA_DE_TESTE), "{aviso_camada}");
        let aviso_canto = so_chapa(&|e| e.canto = 3);
        assert!(!aviso_canto.contains("peça de teste"), "{aviso_canto}");
        let aviso_borda =
            so_chapa(&|e| e.cam_furo_borda = "BORDA_D{diametro}_P{profundidade}".into());
        assert!(!aviso_borda.contains("peça de teste"), "{aviso_borda}");
        let aviso_virada = so_chapa(&|e| e.virar = 1);
        assert!(!aviso_virada.contains("peça de teste"), "{aviso_virada}");

        // Verso desmarcado no perfil salvo (o perfil é trocado antes, como a E-2 faz): a virada não
        // vale nem antes nem depois, então não pede a peça de teste.
        let mut t = tela_com_copia_de(1);
        let mut salvo = t.perfil().clone();
        salvo.usinagem.faces_usinadas.retain(|f| *f != Face::Verso);
        t.trocar("Central", salvo).expect("troca");
        let mut e = editar(&mut t);
        e.virar = 1;
        let aviso_virar_sem_verso = t.retorno_da_edicao(&e).aviso;
        assert!(
            !aviso_virar_sem_verso.contains("peça de teste"),
            "{aviso_virar_sem_verso}"
        );
    }

    #[test]
    fn mudar_o_dxf_nao_tira_a_marca_de_teste() {
        let raiz = pasta_temp("marca-dxf");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        t.escolher(4).expect("Cortecloud");
        assert_eq!(t.duplicar("Minha central"), Ok(None));
        assert_eq!(
            t.marcar_teste("Ana", "colei 12 peças e a central confirmou", "2026-12-24"),
            Ok(None)
        );
        let mut e = editar(&mut t);
        e.unidade = 1;
        e.cam_contorno = "CORTE".into();
        let r = t.retorno_da_edicao(&e);
        assert!(r.mudou);
        assert_eq!(r.problema, "");
        assert!(!r.aviso.contains("marca"), "{}", r.aviso);
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert!(
            t.perfil().situacao_do_teste.is_some(),
            "mudar o DXF não tira a marca"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn cada_opcao_da_lista_muda_so_o_seu_campo() {
        let base = fabricacao::perfis_de_fabrica().remove(0);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        let ida = edicao_do_perfil(&base, &sistemas);

        let mut e = ida.clone();
        e.decimal = 1 - ida.decimal;
        let mut esperado = base.clone();
        esperado.medidas.separador_decimal = SeparadorDecimal::Ponto;
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado,
            "decimal"
        );

        let mut e = ida.clone();
        e.medida = 1 - ida.medida;
        let mut esperado = base.clone();
        esperado.medidas.medida_enviada = MedidaEnviada::Final;
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado,
            "medida"
        );

        let mut e = ida.clone();
        e.primeiro_lado = 1 - ida.primeiro_lado;
        let mut esperado = base.clone();
        esperado.lista.primeiro_lado = PrimeiroLado::SentidoDoVeio;
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado,
            "primeiro lado"
        );

        let mut e = ida.clone();
        e.titulos = !ida.titulos;
        let mut esperado = base.clone();
        esperado.lista.cabecalho = !base.lista.cabecalho;
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado,
            "títulos"
        );

        let mut e = ida.clone();
        e.agrupar = !ida.agrupar;
        let mut esperado = base.clone();
        esperado.lista.agrupar_iguais = !base.lista.agrupar_iguais;
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado,
            "agrupar"
        );

        let mut e = ida.clone();
        e.ferragens = !ida.ferragens;
        let mut esperado = base.clone();
        esperado.lista.incluir_ferragens = !base.lista.incluir_ferragens;
        assert_eq!(
            perfil_da_edicao(&base, &e, &sistemas).expect("vale"),
            esperado,
            "ferragens"
        );
    }

    #[test]
    fn os_doze_textos_vao_para_o_lugar_certo() {
        let base = fabricacao::perfis_de_fabrica().remove(0);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        let mut e = edicao_do_perfil(&base, &sistemas);
        e.txt_veio_comprimento = "t1".into();
        e.txt_veio_largura = "t2".into();
        e.txt_veio_indiferente = "t3".into();
        e.txt_tipo_chapa = "t4".into();
        e.txt_tipo_fita = "t5".into();
        e.txt_tipo_outro = "t6".into();
        e.txt_tipo_ferragem = "t7".into();
        e.txt_simbolo_fita = "t8".into();
        e.txt_chapa_com_veio = "t9".into();
        e.txt_chapa_sem_veio = "t10".into();
        e.txt_pode_girar = "t11".into();
        e.txt_nao_pode_girar = "t12".into();
        let novo = perfil_da_edicao(&base, &e, &sistemas).expect("vale");
        assert_eq!(
            novo.lista.textos,
            TextosDaLista {
                veio_comprimento: "t1".to_owned(),
                veio_largura: "t2".to_owned(),
                veio_indiferente: "t3".to_owned(),
                tipo_chapa: "t4".to_owned(),
                tipo_fita: "t5".to_owned(),
                tipo_outro: "t6".to_owned(),
                tipo_ferragem: "t7".to_owned(),
                simbolo_fita: "t8".to_owned(),
                chapa_com_veio: "t9".to_owned(),
                chapa_sem_veio: "t10".to_owned(),
                pode_girar: "t11".to_owned(),
                nao_pode_girar: "t12".to_owned(),
            }
        );
        // Espaço nas pontas do que o usuário escreveu continua lá.
        e.txt_simbolo_fita = " S ".into();
        let novo = perfil_da_edicao(&base, &e, &sistemas).expect("vale");
        assert_eq!(novo.lista.textos.simbolo_fita, " S ");
    }

    /// Os campos que a tela não mostra saem do padrão, e os doze textos são diferentes entre si:
    /// trocar dois textos de lugar na ida (ex.: `chapa_com_veio` e `pode_girar`) tem de falhar aqui.
    #[test]
    fn ida_e_volta_guarda_o_que_a_tela_nao_mostra() {
        let mut p = fabricacao::perfis_de_fabrica().remove(0);
        p.lista.textos = TextosDaLista {
            veio_comprimento: "t1".to_owned(),
            veio_largura: "t2".to_owned(),
            veio_indiferente: "t3".to_owned(),
            tipo_chapa: "t4".to_owned(),
            tipo_fita: "t5".to_owned(),
            tipo_outro: "t6".to_owned(),
            tipo_ferragem: "t7".to_owned(),
            simbolo_fita: "t8".to_owned(),
            chapa_com_veio: "t9".to_owned(),
            chapa_sem_veio: "t10".to_owned(),
            pode_girar: "t11".to_owned(),
            nao_pode_girar: "t12".to_owned(),
        };
        p.lista.numero_do_grupo = fabricacao::perfil::NumeroDoGrupo::Primeiro;
        p.medidas.escrever_unidade = !p.medidas.escrever_unidade;
        p.medidas.sobra_esquadrejar = Medida::de_mm(2.0).expect("2 mm");
        p.medidas.peca_minima = Some(fabricacao::perfil::TamanhoPeca {
            comprimento: Medida::de_mm(100.0).expect("100 mm"),
            largura: Medida::de_mm(50.0).expect("50 mm"),
        });
        p.usinagem.arquivo_por = ArquivoPor::Grupo;
        p.situacao_do_teste = Some(SituacaoDoTeste {
            texto: "colei 12 peças".to_owned(),
            data: "2026-12-24".to_owned(),
            quem: "Ana".to_owned(),
        });
        let sistemas = opcoes_de_sistema(&[], p.identificacao.sistema_codigo_externo.as_deref());
        let e = edicao_do_perfil(&p, &sistemas);
        assert_eq!(
            montar_perfil(&p, &e, &sistemas).expect("vale"),
            p,
            "a ida e a volta devolvem o mesmo perfil"
        );
    }

    /// Ligar as ferragens na lista muda a lista: a marca de teste no destino avisa que sai, antes
    /// de salvar (a cópia da Cortecloud nasce sem as ferragens).
    #[test]
    fn ligar_as_ferragens_avisa_que_a_marca_sai() {
        let mut t = tela_com_central();
        t.escolher(4).expect("Cortecloud de fábrica");
        assert!(t.duplicar("Cortecloud com marca").is_ok());
        let mut com_marca = t.perfil().clone();
        com_marca.situacao_do_teste = perfil_com_teste(0, true).situacao_do_teste;
        assert!(t.trocar("Cortecloud com marca", com_marca).is_ok());
        assert!(!t.perfil().lista.incluir_ferragens);
        let mut e = editar(&mut t);
        e.ferragens = true;
        assert!(
            t.retorno_da_edicao(&e)
                .aviso
                .starts_with("Ao salvar, a marca de teste"),
            "{:?}",
            t.retorno_da_edicao(&e)
        );
    }

    #[test]
    fn indice_fora_da_lista_vale_a_primeira_opcao() {
        let base = fabricacao::perfis_de_fabrica().remove(0);
        let sistemas = opcoes_de_sistema(&[], base.identificacao.sistema_codigo_externo.as_deref());
        for fora in [-1, 9] {
            let mut e = edicao_do_perfil(&base, &sistemas);
            e.decimal = fora;
            e.medida = fora;
            e.primeiro_lado = fora;
            let novo = perfil_da_edicao(&base, &e, &sistemas).expect("vale");
            assert_eq!(
                novo.medidas.separador_decimal,
                SeparadorDecimal::Virgula,
                "{fora}"
            );
            assert_eq!(novo.medidas.medida_enviada, MedidaEnviada::Corte, "{fora}");
            assert_eq!(
                novo.lista.primeiro_lado,
                PrimeiroLado::Comprimento,
                "{fora}"
            );
        }
    }

    #[test]
    fn duplicar_salvar_renomear_e_remover_gravam_na_pasta() {
        let raiz = pasta_temp("perfis");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta.clone()));
        assert!(
            t.salvar_edicao(&edicao_do_perfil(t.sessao.perfil(), &t.opcoes_de_sistema()))
                .is_err()
        );
        assert!(t.remover().is_err(), "fábrica não sai");
        assert!(t.renomear("Outro nome").is_err(), "fábrica não é renomeada");
        assert_eq!(t.duplicar("Minha serraria"), Ok(None));
        assert_eq!(t.nome_do_perfil(), "Minha serraria");
        let mut e = edicao_do_perfil(t.sessao.perfil(), &t.opcoes_de_sistema());
        e.brocas = "5; 8".into();
        e.casas = "x".into();
        assert!(t.salvar_edicao(&e).is_err());
        e.casas = "2".into();
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert_eq!(
            CatalogoDePerfis::carregar_de(&pasta).empresa()[0]
                .usinagem
                .brocas
                .len(),
            2
        );
        assert_eq!(t.renomear("Outro nome"), Ok(None));
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa().len(), 1);
        assert_eq!(lido.empresa()[0].identificacao.nome, "Outro nome");
        assert!(t.duplicar("Outro nome").is_err(), "nome repetido");
        assert_eq!(t.remover(), Ok(None));
        assert!(CatalogoDePerfis::carregar_de(&pasta).empresa().is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn sem_verificar_nao_exporta_e_o_resumo_pede_a_conferencia() {
        let t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let p = editor::exemplo::projeto_de_exemplo();
        let (pode, texto) = t.situacao(&p);
        assert!(!pode);
        assert!(texto.contains("confira"));
        assert!(t.resumo(&p).contains("Verificar"));
    }

    #[test]
    fn verifica_o_projeto_de_exemplo_e_conta() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let p = editor::exemplo::projeto_de_exemplo();
        t.verificar(&p);
        let resumo = t.resumo(&p);
        assert!(
            resumo.contains("erro") && resumo.contains("aviso"),
            "{resumo}"
        );
        t.ciente_todos();
        assert!(!t.resumo(&p).contains("sem ciência"));
    }

    fn sistema_no_perfil(p: &mut Perfil, nome: Option<&str>) {
        p.identificacao.sistema_codigo_externo = nome.map(str::to_owned);
    }

    #[test]
    fn opcoes_do_sistema_juntam_catalogo_e_perfil_sem_repetir_a_chave() {
        let do_catalogo = vec![
            "Viva".to_owned(),
            "Leo (SP)".to_owned(),
            "leo (campinas)".to_owned(),
        ];
        // O perfil tem o Leo (SP) com outra grafia: fica a do catálogo, uma vez só.
        let opcoes = opcoes_de_sistema(&do_catalogo, Some("LEO  (sp)"));
        let rotulos: Vec<String> = opcoes.iter().map(rotulo_do_sistema).collect();
        assert_eq!(
            rotulos,
            [
                "Nome do catálogo (sem código)",
                "leo (campinas)",
                "Leo (SP)",
                "Viva",
            ]
        );
        // Sistema que só o perfil tem entra, na ordem da chave.
        let opcoes = opcoes_de_sistema(&do_catalogo, Some("Ação Móveis"));
        assert_eq!(opcoes[1].as_deref(), Some("Ação Móveis"));
        assert_eq!(opcoes.len(), 5);
        // Marcenaria App: a grafia do catálogo e a do perfil são a mesma opção, com o nome da constante.
        let opcoes =
            opcoes_de_sistema(&[SISTEMA_MARCENARIA_APP.to_owned()], Some("marcenaria app"));
        assert_eq!(opcoes.len(), 2);
        assert_eq!(opcoes[1].as_deref(), Some(SISTEMA_MARCENARIA_APP));
        assert_eq!(rotulo_do_sistema(&opcoes[1]), "Marcenaria App");
        // Sem catálogo e sem sistema no perfil, só o nenhum.
        assert_eq!(opcoes_de_sistema(&[], None), vec![None]);
    }

    #[test]
    fn edicao_leva_o_sistema_e_a_fita_e_volta_igual() {
        let mut p = fabricacao::perfis_de_fabrica().remove(0);
        p.lista.fita_como = FitaComo::Codigo;
        sistema_no_perfil(&mut p, Some("Leo (SP)"));
        let do_catalogo = vec!["Leo (SP)".to_owned(), "Viva".to_owned()];
        let opcoes = opcoes_de_sistema(
            &do_catalogo,
            p.identificacao.sistema_codigo_externo.as_deref(),
        );
        let mut e = edicao_do_perfil(&p, &opcoes);
        assert_eq!((e.sistema, e.fita_como), (1, 1));
        assert_eq!(perfil_da_edicao(&p, &e, &opcoes).expect("igual"), p);
        // Escolher "Nenhum" tira o sistema; a fita por código sem sistema é o erro da validação.
        e.sistema = 0;
        let erros = perfil_da_edicao(&p, &e, &opcoes).expect_err("código sem sistema");
        assert!(
            erros.iter().any(|m| m.contains("de qual sistema")),
            "{erros:?}"
        );
        // Escolher a fita pelo nome, sem sistema, vale.
        e.fita_como = 0;
        let novo = perfil_da_edicao(&p, &e, &opcoes).expect("vale");
        assert_eq!(novo.identificacao.sistema_codigo_externo, None);
        assert_eq!(novo.lista.fita_como, FitaComo::Nome);
        // Índice fora da lista: erro, não um sistema qualquer.
        e.sistema = 9;
        assert!(perfil_da_edicao(&p, &e, &opcoes).is_err());
    }

    #[test]
    fn texto_dos_codigos_conta_no_singular_e_no_plural() {
        let r = |mudam, perdem, medida| ResumoDosCodigos {
            mudam,
            perdem_codigo: perdem,
            com_outra_medida: medida,
            ferragens_com_outra_medida: 0,
        };
        assert_eq!(
            texto_dos_codigos(&r(1, 1, 0)),
            "1 item do projeto tem código diferente do catálogo (1 fica sem algum código)."
        );
        assert_eq!(
            texto_dos_codigos(&r(2, 0, 1)),
            "2 itens do projeto têm código diferente do catálogo. 1 item tem outra medida no catálogo: o código dele não será trazido."
        );
        assert_eq!(
            texto_dos_codigos(&r(0, 0, 2)),
            "2 itens têm outra medida no catálogo: o código deles não será trazido."
        );
        assert_eq!(
            texto_dos_codigos(&r(3, 2, 0)),
            "3 itens do projeto têm código diferente do catálogo (2 ficam sem algum código)."
        );
        assert_eq!(texto_dos_codigos(&r(0, 0, 0)), "");
    }

    #[test]
    fn texto_dos_codigos_com_uma_ferragem_aponta_a_atualizacao() {
        let r = ResumoDosCodigos {
            mudam: 0,
            perdem_codigo: 0,
            com_outra_medida: 1,
            ferragens_com_outra_medida: 1,
        };
        assert_eq!(
            texto_dos_codigos(&r),
            "1 item tem outra medida no catálogo: o código dele não será trazido. Para a ferragem, atualize a cópia em Móveis > Catálogo da empresa > Atualizar ferragens do projeto."
        );
    }

    #[test]
    fn texto_dos_codigos_com_duas_ferragens_aponta_as_copias() {
        let r = ResumoDosCodigos {
            mudam: 0,
            perdem_codigo: 0,
            com_outra_medida: 2,
            ferragens_com_outra_medida: 2,
        };
        assert_eq!(
            texto_dos_codigos(&r),
            "2 itens têm outra medida no catálogo: o código deles não será trazido. Para as ferragens, atualize as cópias em Móveis > Catálogo da empresa > Atualizar ferragens do projeto."
        );
    }

    #[test]
    fn texto_dos_codigos_so_com_chapa_ou_fita_continua_como_era() {
        let r = ResumoDosCodigos {
            mudam: 0,
            perdem_codigo: 0,
            com_outra_medida: 2,
            ferragens_com_outra_medida: 0,
        };
        assert_eq!(
            texto_dos_codigos(&r),
            "2 itens têm outra medida no catálogo: o código deles não será trazido."
        );
    }

    #[test]
    fn texto_dos_codigos_mistura_chapa_e_ferragem_aponta_so_a_ferragem() {
        let r = ResumoDosCodigos {
            mudam: 0,
            perdem_codigo: 0,
            com_outra_medida: 3,
            ferragens_com_outra_medida: 1,
        };
        assert_eq!(
            texto_dos_codigos(&r),
            "3 itens têm outra medida no catálogo: o código deles não será trazido. Para a ferragem, atualize a cópia em Móveis > Catálogo da empresa > Atualizar ferragens do projeto."
        );
    }

    #[test]
    fn botao_so_com_sistema_e_so_com_mudanca() {
        let um = ResumoDosCodigos {
            mudam: 1,
            perdem_codigo: 0,
            com_outra_medida: 0,
            ferragens_com_outra_medida: 0,
        };
        // Sem sistema no perfil, a linha e o botão não aparecem, mesmo com mudança.
        assert_eq!(
            painel_dos_codigos(false, &um),
            (String::new(), false, false)
        );
        let (texto, mostrar, trazer) = painel_dos_codigos(true, &um);
        assert!(mostrar && trazer);
        assert!(texto.starts_with("1 item do projeto tem"));
        // Com sistema, mas só medida diferente: a linha aparece e não há botão.
        let medida = ResumoDosCodigos {
            mudam: 0,
            perdem_codigo: 0,
            com_outra_medida: 1,
            ferragens_com_outra_medida: 0,
        };
        let (texto, mostrar, trazer) = painel_dos_codigos(true, &medida);
        assert!(mostrar && !trazer);
        assert!(texto.starts_with("1 item tem outra medida"));
        // Nada a dizer: nem linha nem botão.
        let nada = ResumoDosCodigos::default();
        assert_eq!(
            painel_dos_codigos(true, &nada),
            (String::new(), false, false)
        );
    }

    #[test]
    fn mensagem_do_trazer_diz_quantos_mudaram() {
        let trazidos = ResumoDosCodigos {
            mudam: 3,
            perdem_codigo: 0,
            com_outra_medida: 0,
            ferragens_com_outra_medida: 0,
        };
        assert_eq!(
            texto_da_troca_de_codigos(&Ok(trazidos)),
            "Códigos trazidos do catálogo: 3 itens."
        );
        let trazidos_com_perda = ResumoDosCodigos {
            mudam: 3,
            perdem_codigo: 1,
            com_outra_medida: 0,
            ferragens_com_outra_medida: 0,
        };
        assert_eq!(
            texto_da_troca_de_codigos(&Ok(trazidos_com_perda)),
            "Códigos trazidos do catálogo: 3 itens (1 fica sem algum código)."
        );
        assert_eq!(
            texto_da_troca_de_codigos(&Ok(ResumoDosCodigos::default())),
            "Nenhum código a trazer."
        );
        let erro = texto_da_troca_de_codigos(&Err(ErroEdicao::SomenteLeitura));
        assert!(erro.contains("só para leitura"), "{erro}");
    }

    #[test]
    fn salvar_com_o_sistema_do_perfil_grava_o_mesmo_sistema() {
        // Sem catálogo que tenha o sistema, a lista é só a do perfil: salvar mantém o nome dele.
        let raiz = pasta_temp("perfis-sistema");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        assert_eq!(t.duplicar("Com sistema"), Ok(None));
        let mut perfil = t.sessao.perfil().clone();
        sistema_no_perfil(&mut perfil, Some("leo (sp)"));
        t.trocar("Com sistema", perfil).expect("troca");
        t.ler_sistemas_do_catalogo(&CatalogoDaEmpresa::default());
        let e = edicao_do_perfil(t.sessao.perfil(), &t.opcoes_de_sistema());
        assert_eq!(e.sistema, 1);
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert_eq!(
            t.sessao
                .perfil()
                .identificacao
                .sistema_codigo_externo
                .as_deref(),
            Some("leo (sp)")
        );
    }

    /// Um catálogo com uma chapa (MDF-B18) que tem código no sistema dado.
    fn catalogo_com_sistema(sistema: &str) -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![modelo::Material {
                nome: "MDF Branco 18".into(),
                codigo: "MDF-B18".into(),
                revisao: 1,
                codigos_externos: BTreeMap::from([(sistema.to_owned(), "L-1".to_owned())]),
                tipo: modelo::TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(180),
                    comprimento: Medida::de_decimos(27500),
                    largura: Medida::de_decimos(18500),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: None,
                textura: None,
                aparencia: None,
            }],
            ..CatalogoDaEmpresa::default()
        }
    }

    #[test]
    fn salvar_com_grafia_diferente_da_do_catalogo_grava_a_do_catalogo() {
        let raiz = pasta_temp("perfis-grafia-do-catalogo");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        assert_eq!(t.duplicar("Grafia"), Ok(None));
        let mut perfil = t.sessao.perfil().clone();
        sistema_no_perfil(&mut perfil, Some("leo (sp)"));
        t.trocar("Grafia", perfil).expect("troca");
        // O catálogo usa "Leo (SP)": a lista mostra essa grafia, já escolhida, e salvar a grava.
        t.ler_sistemas_do_catalogo(&catalogo_com_sistema("Leo (SP)"));
        let e = edicao_do_perfil(t.sessao.perfil(), &t.opcoes_de_sistema());
        assert_eq!(e.sistema, 1);
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert_eq!(
            t.sessao
                .perfil()
                .identificacao
                .sistema_codigo_externo
                .as_deref(),
            Some("Leo (SP)")
        );
    }

    #[test]
    fn duplicar_o_de_fabrica_escolher_sistema_e_fita_por_codigo_e_salvar() {
        let raiz = pasta_temp("perfis-fabrica-com-codigo");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        assert!(t.perfil_e_de_fabrica(), "começa no de fábrica");
        assert_eq!(t.duplicar("Fornecedor"), Ok(None));
        t.ler_sistemas_do_catalogo(&catalogo_com_sistema("Leo (SP)"));
        let mut e = edicao_do_perfil(t.sessao.perfil(), &t.opcoes_de_sistema());
        e.sistema = 1;
        e.fita_como = indice_da_fita(FitaComo::Codigo);
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        let salvo = t.sessao.perfil();
        assert_eq!(
            salvo.identificacao.sistema_codigo_externo.as_deref(),
            Some("Leo (SP)")
        );
        assert_eq!(salvo.lista.fita_como, FitaComo::Codigo);
        // As colunas são as de fábrica (a tela não mexe nelas).
        assert_eq!(
            salvo.lista.colunas,
            fabricacao::perfil::colunas_opencutlist()
        );
    }

    /// A Cortecloud de fábrica (índice 4), com `pontos` para conferir e, se `marca`, a marca de teste.
    fn perfil_com_teste(pontos: usize, marca: bool) -> Perfil {
        let mut p = CatalogoDePerfis::novo().todos()[4].clone();
        p.conferir_no_destino = (1..=pontos).map(|i| format!("ponto {i}")).collect();
        p.situacao_do_teste = marca.then(|| SituacaoDoTeste {
            texto: "colei 12 peças e a central confirmou".to_owned(),
            data: "2026-12-24".to_owned(),
            quem: "Ana".to_owned(),
        });
        p
    }

    /// Duas peças planas numa chapa sem veio, sem furo: passa na conferência com o perfil 0 e com a
    /// Cortecloud. (O projeto de exemplo tem erros que travam o perfil 0.) Molde: `projeto_de_pecas`
    /// de `maquina_ui.rs`, que é privado daquele módulo.
    fn projeto_de_pecas_para_copia() -> Projeto {
        let mm = |v: i32| Medida::de_um(v * 1000);
        let mut p = Projeto::novo("Peças");
        p.transacao("peças", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF Branco 18".into(),
                codigo: "MDF-18".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(10),
                },
                cor: None,
                textura: None,
                aparencia: None,
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nivel: None,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Armário".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            // Medidas diferentes: as duas peças não viram uma linha com quantidade 2.
            for (nome, comprimento) in [("Base", 600), ("Tampo", 500)] {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: Some(nome.into()),
                    origem: Origem::Manual,
                    papel: Papel::Base,
                    comprimento: mm(comprimento),
                    largura: mm(400),
                    espessura: mm(18),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("projeto de teste");
        p
    }

    #[test]
    fn textos_do_teste_no_destino() {
        // Lista desligada: nada a dizer.
        let mut p = perfil_com_teste(6, false);
        p.identificacao.saidas.lista = false;
        assert_eq!(linha_do_teste(&p), "");
        assert_eq!(detalhe_do_teste(&p), "");
        // Com marca: a mesma frase na linha e no editor.
        let marcado =
            "Testado no destino em 24/12/2026 por Ana: colei 12 peças e a central confirmou";
        let p = perfil_com_teste(6, true);
        assert_eq!(linha_do_teste(&p), marcado);
        assert_eq!(detalhe_do_teste(&p), marcado);
        // Sem marca, 6 pontos.
        let p = perfil_com_teste(6, false);
        assert_eq!(
            linha_do_teste(&p),
            "Não testado no destino: 6 pontos para conferir antes de mandar. Veja em \"Editar perfil\"."
        );
        assert_eq!(
            detalhe_do_teste(&p),
            "Não testado no destino. Confira no programa da central antes de mandar o pedido:\n\
             • ponto 1\n• ponto 2\n• ponto 3\n• ponto 4\n• ponto 5\n• ponto 6"
        );
        // 1 ponto, no singular.
        let p = perfil_com_teste(1, false);
        assert_eq!(
            linha_do_teste(&p),
            "Não testado no destino: 1 ponto para conferir antes de mandar. Veja em \"Editar perfil\"."
        );
        // Sem marca e sem pontos.
        let p = perfil_com_teste(0, false);
        assert_eq!(linha_do_teste(&p), "");
        assert_eq!(
            detalhe_do_teste(&p),
            "Ninguém marcou um teste no destino para este perfil."
        );
    }

    #[test]
    fn marcar_pede_nome_e_texto_e_nao_marca_o_de_fabrica() {
        let raiz = pasta_temp("marca-pede");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        let recusa =
            Err("Perfil de fábrica não pode ser marcado: duplique-o e marque a cópia.".to_owned());
        assert_eq!(
            t.marcar_teste("Ana", "colei 12 peças", "2026-12-24"),
            recusa
        );
        assert_eq!(t.tirar_teste(), recusa);
        assert_eq!(t.duplicar("Minha central"), Ok(None));
        assert_eq!(
            t.marcar_teste("  ", "colei 12 peças", "2026-12-24"),
            Err("Diga quem testou.".to_owned())
        );
        assert_eq!(
            t.marcar_teste("Ana", " \t ", "2026-12-24"),
            Err("Diga o que foi testado e o que a central mostrou.".to_owned())
        );
        assert!(t.perfil().situacao_do_teste.is_none());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn marcar_confere_os_limites_antes_do_catalogo() {
        let raiz = pasta_temp("marca-limites");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        t.escolher(4).expect("Cortecloud");
        assert_eq!(t.duplicar("Minha central"), Ok(None));

        // Mensagem exata de cada campo, e o perfil continua sem marca.
        assert_eq!(
            t.marcar_teste(&"é".repeat(81), "colei 12 peças", "2026-12-24"),
            Err("Quem testou: use até 80 caracteres, numa linha só.".to_owned())
        );
        assert_eq!(
            t.marcar_teste("Ana", &"x".repeat(301), "2026-12-24"),
            Err("O que foi testado: use até 300 caracteres, numa linha só.".to_owned())
        );
        assert_eq!(
            t.marcar_teste("Ana", "colei\n12 peças", "2026-12-24"),
            Err("O que foi testado: use até 300 caracteres, numa linha só.".to_owned())
        );
        assert!(t.perfil().situacao_do_teste.is_none());

        // No limite, passa.
        assert_eq!(
            t.marcar_teste(&"é".repeat(80), &"é".repeat(300), "2026-12-24"),
            Ok(None)
        );
        assert!(t.perfil().situacao_do_teste.is_some());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn marcar_grava_e_tirar_apaga() {
        let raiz = pasta_temp("marca-grava");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta.clone()));
        t.escolher(4).expect("Cortecloud");
        assert_eq!(t.duplicar("Minha central"), Ok(None));
        assert_eq!(
            t.marcar_teste("Ana", "colei 12 peças e a central confirmou", "2026-12-24"),
            Ok(None)
        );
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        let salvo = &lido.empresa()[0];
        assert_eq!(
            salvo.situacao_do_teste.as_ref().map(|s| s.quem.as_str()),
            Some("Ana")
        );
        assert_eq!(salvo.conferir_no_destino.len(), 7);
        assert_eq!(t.tirar_teste(), Ok(None));
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.empresa()[0].situacao_do_teste.is_none());
        assert_eq!(lido.empresa()[0].conferir_no_destino.len(), 7);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn salvar_edicao_que_muda_as_casas_tira_a_marca_e_so_o_nome_nao() {
        let raiz = pasta_temp("marca-edicao");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        t.escolher(4).expect("Cortecloud");
        assert_eq!(t.duplicar("Minha central"), Ok(None));
        assert_eq!(
            t.marcar_teste("Ana", "colei 12 peças e a central confirmou", "2026-12-24"),
            Ok(None)
        );
        let mut e = edicao_do_perfil(t.perfil(), &t.opcoes_de_sistema());
        e.nome = "Outro nome".into();
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert!(
            t.perfil().situacao_do_teste.is_some(),
            "só o nome mudou: a marca fica"
        );
        let mut e = edicao_do_perfil(t.perfil(), &t.opcoes_de_sistema());
        e.casas = "1".into();
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert!(
            t.perfil().situacao_do_teste.is_none(),
            "casas mudaram: a marca sai"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn texto_do_perfil_salvo_avisa_quando_a_marca_sai() {
        assert_eq!(
            texto_do_perfil_salvo("5 mm e 8 mm", false),
            "Perfil salvo. Brocas lidas: 5 mm e 8 mm."
        );
        let com_aviso = texto_do_perfil_salvo("nenhuma", true);
        assert!(
            com_aviso.starts_with(
                "Perfil salvo. Brocas lidas: nenhuma. A marca de teste no destino saiu"
            ),
            "{com_aviso}"
        );
        assert!(com_aviso.ends_with("importe de novo na central e marque outra vez."));
    }

    #[test]
    fn aviso_de_gravacao_que_tira_a_marca_usa_a_mesma_frase() {
        // "Perfil salvo" e "salvou, mas não gravou" dizem a mesma coisa sobre a marca.
        assert_eq!(
            com_aviso_da_marca("Não gravou.".to_owned(), true),
            format!("Não gravou.{AVISO_MARCA_SAIU}")
        );
        assert_eq!(
            com_aviso_da_marca("Não gravou.".to_owned(), false),
            "Não gravou."
        );
        assert!(texto_do_perfil_salvo("nenhuma", true).ends_with(AVISO_MARCA_SAIU));
    }

    #[test]
    fn salvar_com_teste_digitado_avisa_que_nao_foi_marcado() {
        let base = "Perfil salvo. Brocas lidas: nenhuma.".to_owned();
        let com_lista = CatalogoDePerfis::novo().todos()[4].clone();
        let mut sem_lista = com_lista.clone();
        sem_lista.identificacao.saidas.lista = false;
        // Nenhum campo preenchido: sem aviso.
        assert_eq!(
            com_aviso_do_teste_digitado(base.clone(), "", "", &com_lista),
            base
        );
        // Só espaços: sem aviso.
        assert_eq!(
            com_aviso_do_teste_digitado(base.clone(), "   ", " \t ", &com_lista),
            base
        );
        // Só quem testou: aviso.
        assert_eq!(
            com_aviso_do_teste_digitado(base.clone(), "Ana", "", &com_lista),
            format!("{base}{AVISO_TESTE_NAO_MARCADO}")
        );
        // Só o que foi testado: aviso.
        assert_eq!(
            com_aviso_do_teste_digitado(base.clone(), "  ", "colei 12 peças", &com_lista),
            format!("{base}{AVISO_TESTE_NAO_MARCADO}")
        );
        // Saída Lista desligada (sem seção do teste na tela): nunca avisa, mesmo com texto.
        assert_eq!(
            com_aviso_do_teste_digitado(base.clone(), "Ana", "colei 12 peças", &sem_lista),
            base
        );
        assert!(
            AVISO_TESTE_NAO_MARCADO.ends_with("use \"Marcar como testado\"."),
            "{AVISO_TESTE_NAO_MARCADO}"
        );
    }

    #[test]
    fn aviso_de_ciencia_so_aparece_quando_pede() {
        assert_eq!(
            com_aviso_de_ciencia("Teste marcado.".to_owned(), false),
            "Teste marcado."
        );
        assert_eq!(
            com_aviso_de_ciencia("Teste marcado.".to_owned(), true),
            format!("Teste marcado.{AVISO_DAR_CIENCIA}")
        );
    }

    #[test]
    fn copiar_diz_quantas_linhas_e_por_que_nao_copiou() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let p = projeto_de_pecas_para_copia();
        // Sem verificar: não copia e diz por quê.
        assert_eq!(t.copiar_linhas(&p), "");
        assert!(t.resultado.contains("confira o projeto"), "{}", t.resultado);
        // Perfil 0 tem a linha de títulos: uma linha a mais que o número da mensagem.
        t.verificar(&p);
        t.ciente_todos();
        let texto = t.copiar_linhas(&p);
        let linhas = texto.lines().count();
        assert!(
            t.resultado
                .starts_with(&format!("{} linhas copiadas:", linhas - 1)),
            "{}",
            t.resultado
        );
        // Cortecloud (sem títulos): o mesmo número, e o aviso de não testado no destino.
        t.escolher(4).expect("Cortecloud");
        t.verificar(&p);
        t.ciente_todos();
        let texto = t.copiar_linhas(&p);
        assert!(!texto.contains('\u{feff}'));
        let linhas = texto.lines().count();
        assert!(
            t.resultado
                .starts_with(&format!("{linhas} linhas copiadas:")),
            "{}",
            t.resultado
        );
        assert!(
            t.resultado.ends_with(
                "Este perfil ainda não foi testado no destino: veja o que conferir em \"Editar perfil\"."
            ),
            "{}",
            t.resultado
        );
        assert_eq!(
            t.resultado,
            format!(
                "{linhas} linhas copiadas: cole com Ctrl+V no programa da central ou numa planilha. \
                 Este perfil ainda não foi testado no destino: veja o que conferir em \"Editar perfil\"."
            )
        );
    }

    #[test]
    fn copia_aparece_so_com_a_lista_ligada() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        let p = projeto_de_pecas_para_copia();
        // Com a lista ligada, aparece; só vale depois da conferência e da ciência.
        assert_eq!(t.copia(&p), (true, false));
        t.verificar(&p);
        t.ciente_todos();
        assert_eq!(t.copia(&p), (true, true));
        // Lista desligada: o botão nem aparece.
        let mut perfil = t.perfil().clone();
        perfil.identificacao.saidas.lista = false;
        t.usar(perfil).expect("perfil válido");
        assert_eq!(t.copia(&p), (false, false));
    }

    #[test]
    fn aviso_de_perfil_renomeado_vem_antes_dos_ignorados() {
        let raiz = pasta_temp("aviso-antes");
        let pasta = pasta_dos_perfis_em(&raiz);
        // Um perfil da empresa com o nome de um de fábrica: grava com outro nome e troca o nome no texto.
        let mut c = CatalogoDePerfis::novo();
        c.duplicar("Cortecloud", "Teste").expect("duplica");
        c.gravar_em(&pasta).expect("grava");
        for entrada in std::fs::read_dir(&pasta).expect("pasta") {
            let caminho = entrada.expect("entrada").path();
            let texto = std::fs::read_to_string(&caminho).expect("lê");
            std::fs::write(&caminho, texto.replace("\"Teste\"", "\"Cortecloud\"")).expect("troca");
        }
        std::fs::write(pasta.join("quebrado.json"), "{ isso não é json").expect("quebrado");
        let t = TelaDeExportacao::nova(CatalogoDePerfis::carregar_de(&pasta), Some(pasta.clone()));
        let texto = t.problemas_do_catalogo().expect("há o que dizer");
        let aviso = texto.find("passou a se chamar").expect("aviso");
        let ignorados = texto
            .find("Perfis ignorados: quebrado.json")
            .expect("ignorado");
        assert!(aviso < ignorados, "{texto}");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn resposta_do_teste_so_limpa_os_campos_quando_a_marca_valeu() {
        assert_eq!(
            resposta_do_teste(Ok(None), "Teste marcado."),
            ("Teste marcado.".to_owned(), false, true)
        );
        assert_eq!(
            resposta_do_teste(Ok(Some("não gravou".to_owned())), "Teste marcado."),
            ("não gravou".to_owned(), true, true)
        );
        assert_eq!(
            resposta_do_teste(Err("Diga quem testou.".to_owned()), "Teste marcado."),
            ("Diga quem testou.".to_owned(), true, false)
        );
    }

    #[test]
    fn marca_refaz_a_conferencia_so_quando_ela_estava_em_dia() {
        let raiz = pasta_temp("marca-conferencia");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        let p = projeto_de_pecas_para_copia();
        t.escolher(4).expect("Cortecloud");
        assert_eq!(t.duplicar("Minha central"), Ok(None));

        // Com a conferência em dia e a ciência dada, a exportação pode sair.
        t.verificar(&p);
        t.ciente_todos();
        assert!(t.conferido_em(&p));
        assert!(
            t.sessao.pode_exportar(&p).is_ok(),
            "com a ciência dada, a exportação tem de poder sair"
        );

        // Com a conferência em dia, marcar vale e a conferência é refeita com o mesmo projeto.
        let estava = t.conferido_em(&p);
        let r = t.marcar_teste("Ana", "colei 12 peças e a central confirmou", "2026-12-24");
        let valeu = resposta_do_teste(r, "Teste marcado.").2;
        assert!(valeu);
        t.conferir_de_novo_depois_da_marca(&p, estava, valeu);
        assert!(
            t.conferido_em(&p),
            "a marca não pode derrubar a conferência em dia"
        );
        assert!(t.perfil().situacao_do_teste.is_some());
        // A ciência caiu com a conferência refeita: a exportação volta a pedir ciência.
        assert!(
            matches!(t.sessao.pode_exportar(&p), Err(Motivo::AvisosPendentes(n)) if n > 0),
            "depois de marcar, a exportação volta a pedir ciência"
        );
        t.ciente_todos();

        // Tirar a marca, também com a conferência em dia: a ciência cai de novo.
        let estava = t.conferido_em(&p);
        let valeu = t.tirar_teste().is_ok();
        t.conferir_de_novo_depois_da_marca(&p, estava, valeu);
        assert!(t.conferido_em(&p));
        assert!(t.perfil().situacao_do_teste.is_none());
        assert!(
            matches!(t.sessao.pode_exportar(&p), Err(Motivo::AvisosPendentes(n)) if n > 0),
            "depois de tirar, a exportação volta a pedir ciência"
        );

        // Recusa (quem vazio): nada muda, e a conferência continua em dia.
        let estava = t.conferido_em(&p);
        let r = t.marcar_teste("  ", "colei 12 peças", "2026-12-24");
        let valeu = resposta_do_teste(r, "Teste marcado.").2;
        assert!(!valeu);
        t.conferir_de_novo_depois_da_marca(&p, estava, valeu);
        assert!(t.conferido_em(&p), "recusa não pode tirar a conferência");

        // Projeto mudou desde a conferência: a marca vale, mas não pode parecer conferida.
        let outro = Projeto::novo("Outro");
        let estava = t.conferido_em(&outro);
        assert!(!estava);
        let valeu = t
            .marcar_teste("Ana", "colei 12 peças", "2026-12-24")
            .is_ok();
        t.conferir_de_novo_depois_da_marca(&outro, estava, valeu);
        assert!(!t.conferido_em(&outro));
        assert!(
            !t.conferido_em(&p),
            "a troca de perfil descartou a conferência"
        );

        // Nunca conferido: marcar não faz a tela dizer que conferiu.
        let mut nova = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        nova.escolher(4).expect("Cortecloud");
        nova.duplicar("Outra").expect("duplica");
        let estava = nova.conferido_em(&p);
        let valeu = nova
            .marcar_teste("Ana", "colei 12 peças", "2026-12-24")
            .is_ok();
        nova.conferir_de_novo_depois_da_marca(&p, estava, valeu);
        assert!(!nova.conferido_em(&p));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    /// Tela com a Central, cópia do primeiro de fábrica. Sem pasta, gravar falha e o aviso vem em
    /// `Ok(Some)`: a cópia vale na sessão.
    fn tela_com_central() -> TelaDeExportacao {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.duplicar("Central").is_ok());
        t
    }

    /// Abre a edição como o editor faz: a edição do perfil atual, guardada como a carregada.
    fn editar(t: &mut TelaDeExportacao) -> EdicaoPerfil {
        let e = edicao_do_perfil(t.perfil(), &t.opcoes_de_sistema());
        t.comecar_edicao(e.clone());
        e
    }

    #[test]
    fn virgula_nos_dois_separadores_explica_na_hora() {
        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.separador = 1; // vírgula
        e.decimal = 0; // vírgula
        let r = t.retorno_da_edicao(&e);
        assert!(r.mudou);
        assert_eq!(
            r.problema,
            "Separador decimal: o separador decimal ',' é o mesmo separador de colunas da lista"
        );
        assert!(r.aviso.is_empty(), "{}", r.aviso);
        e.decimal = 1; // ponto
        let r = t.retorno_da_edicao(&e);
        assert!(r.problema.is_empty(), "{}", r.problema);
        assert!(r.aviso.starts_with("Mudanças não salvas"), "{}", r.aviso);
    }

    #[test]
    fn juntar_iguais_sem_quantidade_explica_na_hora() {
        let mut t = tela_com_central();
        let mut p = t.perfil().clone();
        p.lista
            .colunas
            .retain(|c| c.campo != CampoColuna::Quantidade);
        p.lista.agrupar_iguais = false;
        assert!(t.trocar("Central", p).is_ok());
        let mut e = editar(&mut t);
        e.agrupar = true;
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("Juntar peças iguais: a lista junta peças iguais"),
            "{}",
            r.problema
        );
        // Com a saída Lista desligada na edição, a conta não vale e não há problema.
        e.lista = false;
        let r = t.retorno_da_edicao(&e);
        assert!(r.problema.is_empty(), "{}", r.problema);
    }

    #[test]
    fn fita_por_codigo_sem_sistema_explica_na_hora() {
        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.fita_como = 1;
        e.sistema = 0;
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("Sistema dos códigos: a lista escreve a fita por código"),
            "{}",
            r.problema
        );
    }

    #[test]
    fn os_campos_da_aba_geral_tem_nome_na_mensagem() {
        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.serra = "25".into();
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("Espessura da serra: use de 0 a 20 mm"),
            "{}",
            r.problema
        );
        let mut e = editar(&mut t);
        e.chapas = true;
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("DXF por chapa: o DXF por chapa precisa do arranjo livre"),
            "{}",
            r.problema
        );
    }

    #[test]
    fn varios_problemas_mostram_o_primeiro_e_contam_o_resto() {
        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.casas = "abc".into();
        e.serra = "x".into();
        e.brocas = "y".into();
        let r = t.retorno_da_edicao(&e);
        assert_eq!(
            r.problema,
            "Casas decimais: use um número inteiro de 0 a 3 (mais 2 a corrigir)"
        );
        assert!(r.aviso.is_empty());
    }

    #[test]
    fn a_queda_da_marca_se_diz_antes_de_salvar() {
        let mut t = tela_com_central();
        assert!(
            t.marcar_teste("Ana", "colei 12 peças", "2026-12-24")
                .is_ok()
        );
        let mut e = editar(&mut t);
        e.nome = "Outro nome".into();
        assert!(
            !t.retorno_da_edicao(&e)
                .aviso
                .starts_with("Ao salvar, a marca de teste"),
            "mudar só o nome não tira a marca"
        );
        let mut e = editar(&mut t);
        e.casas = "2".into();
        assert!(
            t.retorno_da_edicao(&e)
                .aviso
                .starts_with("Ao salvar, a marca de teste")
        );
        let mut e = editar(&mut t);
        e.titulos = false;
        assert!(
            t.retorno_da_edicao(&e)
                .aviso
                .starts_with("Ao salvar, a marca de teste")
        );
        let mut e = editar(&mut t);
        e.txt_pode_girar = "1".into();
        assert!(
            t.retorno_da_edicao(&e)
                .aviso
                .starts_with("Ao salvar, a marca de teste")
        );
        // Sem marca no perfil, o aviso nunca fala dela.
        let mut sem_marca = tela_com_central();
        let mut e = editar(&mut sem_marca);
        e.casas = "2".into();
        assert!(
            !sem_marca
                .retorno_da_edicao(&e)
                .aviso
                .starts_with("Ao salvar, a marca de teste")
        );
    }

    #[test]
    fn voltar_ao_valor_de_antes_nao_e_mudanca() {
        let mut t = tela_com_central();
        let original = editar(&mut t);
        let mut e = original.clone();
        e.casas = "2".into();
        assert!(t.retorno_da_edicao(&e).mudou);
        e.casas = original.casas.clone();
        assert_eq!(t.retorno_da_edicao(&e), RetornoDaEdicao::default());
    }

    #[test]
    fn perfil_de_fabrica_nunca_tem_mudanca() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(0).expect("primeiro de fábrica");
        let mut e = editar(&mut t);
        e.casas = "3".into();
        assert_eq!(t.retorno_da_edicao(&e), RetornoDaEdicao::default());
    }

    /// Sem `comecar_edicao`, não há o que comparar: nenhuma mudança, mesmo com um campo diferente.
    #[test]
    fn retorno_sem_edicao_carregada_nao_tem_mudanca() {
        let t = tela_com_central();
        let mut e = edicao_do_perfil(t.perfil(), &t.opcoes_de_sistema());
        e.casas = "2".into();
        assert_eq!(t.retorno_da_edicao(&e), RetornoDaEdicao::default());
    }

    /// Nome de outro perfil: o retorno diz o mesmo que o salvar (`substituir`), sem aviso junto.
    #[test]
    fn nome_de_outro_perfil_e_problema_igual_ao_do_salvar() {
        let mut t = tela_com_central();
        assert!(t.duplicar("Outra").is_ok());
        let mut e = editar(&mut t);
        e.nome = " central ".into();
        let retorno = t.retorno_da_edicao(&e);
        let esperado = "já existe um perfil chamado \"central\"";
        assert_eq!(retorno.problema, esperado);
        assert!(retorno.mudou && retorno.aviso.is_empty(), "{retorno:?}");
        assert_eq!(t.salvar_edicao(&e), Err(vec![esperado.to_owned()]));
        // Trocar só maiúsculas do próprio nome não é conflito.
        e.nome = "OUTRA".into();
        assert_eq!(t.retorno_da_edicao(&e).problema, "");
    }

    #[test]
    fn notas_dizem_o_que_cada_escolha_faz() {
        let mut t = tela_com_central();
        let base = t.perfil().clone();
        let mut e = editar(&mut t);

        e.fita_como = 0;
        assert_eq!(notas_do_perfil(&base, &e).fita, "O nome do cadastro.");
        e.fita_como = 1;
        assert_eq!(
            notas_do_perfil(&base, &e).fita,
            "O código do sistema escolhido acima. Fita sem código sai pelo nome, com aviso na conferência."
        );
        e.fita_como = 2;
        e.txt_simbolo_fita = "X".into();
        assert_eq!(
            notas_do_perfil(&base, &e).fita,
            "Sai \"X\" onde há fita: a lista não diz qual é a fita."
        );

        e.medida = 0;
        assert_eq!(
            notas_do_perfil(&base, &e).medida,
            "Colunas Comprimento e Largura já com o desconto da fita: a central corta na medida da lista."
        );
        e.medida = 1;
        assert_eq!(
            notas_do_perfil(&base, &e).medida,
            "Colunas Comprimento e Largura da peça pronta, com a fita: a central é que desconta."
        );
        let mut sem_colunas = base.clone();
        sem_colunas
            .lista
            .colunas
            .retain(|c| !matches!(c.campo, CampoColuna::Comprimento | CampoColuna::Largura));
        e.medida = 0;
        assert_eq!(
            notas_do_perfil(&sem_colunas, &e).medida,
            "Colunas Comprimento e Largura já com o desconto da fita: a central corta na medida da lista. Este perfil não tem essas colunas: a lista não muda."
        );

        e.primeiro_lado = 0;
        assert_eq!(
            notas_do_perfil(&base, &e).primeiro_lado,
            "Como no projeto, na etiqueta e no DXF."
        );
        e.primeiro_lado = 1;
        assert_eq!(
            notas_do_perfil(&base, &e).primeiro_lado,
            "A peça com veio na largura sai girada só na lista: medidas e fitas trocam de lado. No DXF e na etiqueta ela continua como no projeto."
        );

        e.titulos = true;
        assert_eq!(
            notas_do_perfil(&base, &e).titulos,
            "A primeira linha traz o título de cada coluna."
        );
        e.titulos = false;
        let mut sem_bom = base.clone();
        sem_bom.lista.codificacao = Codificacao::Utf8;
        assert_eq!(
            notas_do_perfil(&sem_bom, &e).titulos,
            "A primeira linha já é a primeira peça."
        );
        let mut com_bom = base.clone();
        com_bom.lista.codificacao = Codificacao::Utf8ComBom;
        assert_eq!(
            notas_do_perfil(&com_bom, &e).titulos,
            "A primeira linha já é a primeira peça. O arquivo sai sem a marca de UTF-8 (BOM): se for abrir no Excel, confira os acentos."
        );

        e.agrupar = true;
        assert_eq!(
            notas_do_perfil(&base, &e).agrupar,
            "Peças iguais do mesmo móvel numa linha só, com a quantidade."
        );
        e.agrupar = false;
        assert_eq!(
            notas_do_perfil(&base, &e).agrupar,
            "Uma linha para cada peça."
        );
        // Com o DXF por grupo, a nota diz o que sai no DXF e nas etiquetas, nos dois casos.
        let mut por_grupo = base.clone();
        por_grupo.usinagem.arquivo_por = ArquivoPor::Grupo;
        assert_eq!(
            notas_do_perfil(&por_grupo, &e).agrupar,
            "Uma linha para cada peça. O DXF por peça também sai um para cada peça."
        );
        e.agrupar = true;
        assert_eq!(
            notas_do_perfil(&por_grupo, &e).agrupar,
            "Peças iguais do mesmo móvel numa linha só, com a quantidade. O DXF por peça também sai um por grupo, com o número da primeira. As etiquetas continuam uma por peça."
        );
        // Sem o DXF por grupo, a nota não fala de DXF nem de etiqueta.
        assert_eq!(
            notas_do_perfil(&base, &e).agrupar,
            "Peças iguais do mesmo móvel numa linha só, com a quantidade."
        );
    }

    #[test]
    fn rotulo_do_campo_em_portugues() {
        let casos = [
            ("identificacao.nome", "Nome"),
            (
                "identificacao.sistema_codigo_externo",
                "Sistema dos códigos",
            ),
            ("medidas.casas_decimais", "Casas decimais"),
            ("medidas.separador_decimal", "Separador decimal"),
            ("plano.espessura_serra", "Espessura da serra"),
            ("usinagem.brocas", "Brocas"),
            ("usinagem.rasgo", "Ferramenta do rasgo"),
            ("usinagem.faces_usinadas", "Faces usinadas"),
            ("usinagem.versao_dxf", "Versão do DXF"),
            ("usinagem.momento", "Momento da usinagem"),
            ("usinagem.profundidade_maxima", "Profundidade máxima"),
            ("usinagem.camadas.furo_face", "Camada \"Furo de face\""),
            (
                "usinagem.camadas.furo_escareado",
                "Camada \"Furo escareado\"",
            ),
            ("usinagem.camadas.furo_borda", "Camada \"Furo de borda\""),
            ("usinagem.camadas.rasgo", "Camada \"Rasgo\""),
            ("usinagem.camadas.rebaixo", "Camada \"Rebaixo\""),
            ("usinagem.camadas.recorte", "Camada \"Recorte\""),
            ("usinagem.camadas.contorno", "Camada \"Contorno\""),
            ("usinagem.camadas.x", "usinagem.camadas.x"),
            ("identificacao.saidas.chapas", "DXF por chapa"),
            ("identificacao.saidas.gcode", "G-code"),
            ("lista.agrupar_iguais", "Juntar peças iguais"),
            ("lista.colunas", "Colunas"),
            ("lista.colunas[3].titulo", "Coluna 4, título"),
            ("lista.colunas[3].texto", "Coluna 4, texto"),
            (
                "lista.textos.veio_comprimento",
                "Texto \"Veio no comprimento\"",
            ),
            ("lista.textos.veio_largura", "Texto \"Veio na largura\""),
            ("lista.textos.veio_indiferente", "Texto \"Sem veio\""),
            ("lista.textos.chapa_com_veio", "Texto \"Chapa com veio\""),
            ("lista.textos.chapa_sem_veio", "Texto \"Chapa sem veio\""),
            ("lista.textos.simbolo_fita", "Texto \"Símbolo da fita\""),
            ("lista.textos.pode_girar", "Texto \"Pode girar\""),
            ("lista.textos.nao_pode_girar", "Texto \"Não pode girar\""),
            ("lista.textos.tipo_chapa", "Texto \"Tipo: chapa\""),
            ("lista.textos.tipo_fita", "Texto \"Tipo: fita\""),
            ("lista.textos.tipo_outro", "Texto \"Tipo: outro material\""),
            ("lista.textos.tipo_ferragem", "Texto \"Tipo: ferragem\""),
            ("lista.colunas[x].titulo", "lista.colunas[x].titulo"),
            ("campo.que.nao.existe", "campo.que.nao.existe"),
        ];
        for (campo, esperado) in casos {
            assert_eq!(rotulo_do_campo(campo), esperado, "{campo}");
        }
        let e = ErroPerfil {
            campo: "lista.textos.pode_girar".to_owned(),
            mensagem: "x".to_owned(),
        };
        assert_eq!(texto_do_problema(&e), "Texto \"Pode girar\": x");
    }

    #[test]
    fn frase_somada_a_aviso_sem_ponto_ganha_o_ponto() {
        let erro = "não foi possível gravar os perfis: acesso negado (os error 13)".to_owned();
        let com = com_aviso_da_marca(erro, true);
        assert!(
            com.starts_with(
                "não foi possível gravar os perfis: acesso negado (os error 13). A marca"
            ),
            "{com}"
        );
        assert_eq!(
            com_aviso_da_marca("Não gravou.".to_owned(), true),
            format!("Não gravou.{AVISO_MARCA_SAIU}")
        );
    }

    /// `somar_frase` por cada função de aviso: o ponto entra só quando falta, e a frase vem depois.
    #[test]
    fn somar_frase_pelas_tres_funcoes_poe_o_ponto_so_quando_falta() {
        let com_lista = CatalogoDePerfis::novo().todos()[4].clone();
        assert_eq!(
            com_aviso_da_marca("Perfil salvo".to_owned(), true),
            format!("Perfil salvo.{AVISO_MARCA_SAIU}")
        );
        assert_eq!(
            com_aviso_do_teste_digitado("Perfil salvo".to_owned(), "Ana", "", &com_lista),
            format!("Perfil salvo.{AVISO_TESTE_NAO_MARCADO}")
        );
        assert_eq!(
            com_aviso_de_ciencia("Teste marcado".to_owned(), true),
            format!("Teste marcado.{AVISO_DAR_CIENCIA}")
        );
        assert_eq!(
            com_aviso_da_marca("Perfil salvo!".to_owned(), true),
            format!("Perfil salvo!{AVISO_MARCA_SAIU}")
        );
        assert_eq!(
            com_aviso_do_teste_digitado("Perfil salvo?".to_owned(), "Ana", "", &com_lista),
            format!("Perfil salvo?{AVISO_TESTE_NAO_MARCADO}")
        );
        assert_eq!(
            com_aviso_de_ciencia("Teste marcado!".to_owned(), true),
            format!("Teste marcado!{AVISO_DAR_CIENCIA}")
        );
    }

    #[test]
    fn textos_dos_avisos_da_tela() {
        assert_eq!(
            AVISO_TESTE_NAO_MARCADO,
            " O teste que você digitou não foi marcado: use \"Marcar como testado\"."
        );
        assert_eq!(
            AVISO_DAR_CIENCIA,
            " Dê ciência dos avisos antes de exportar."
        );
    }

    // --------------------------------------------------------------------------------------
    // A edição na janela de verdade, sem desenhar (o molde é o de `caminho_ui`).
    // --------------------------------------------------------------------------------------

    struct Plataforma(std::time::Instant);

    impl slint::platform::Platform for Plataforma {
        fn create_window_adapter(
            &self,
        ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
            use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }

        fn duration_since_start(&self) -> std::time::Duration {
            self.0.elapsed()
        }
    }

    /// Cria o que os `if` da tela pedem e roda os `changed` e os `init`.
    fn assentar(app: &Janela) {
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            // Um evento sem efeito: antes de entregá-lo o Slint monta o que falta na tela.
            app.window()
                .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                    position: slint::LogicalPosition::new(1.0, 1.0),
                });
        }
    }

    fn tecla(app: &Janela, texto: impl Into<slint::SharedString>) {
        use slint::platform::WindowEvent;
        let text = texto.into();
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
        assentar(app);
    }

    fn clique(app: &Janela, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        app.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        app.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        assentar(app);
    }

    #[test]
    fn mudar_um_campo_avisa_e_o_fechar_pergunta() {
        use slint::platform::Key;
        use std::cell::Cell;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        g.set_perfis(ModelRc::new(VecModel::from(perfis)));
        g.set_perfil_indice(4);
        g.set_perfil_de_fabrica(false);
        g.set_editando(true);
        g.set_visivel(true);
        let mudou = Rc::new(Cell::new(0));
        {
            let mudou = mudou.clone();
            g.on_edicao_mudou(move || mudou.set(mudou.get() + 1));
        }
        assentar(&app);
        mudou.set(0);

        // Um campo mudado chama o aviso uma vez.
        let mut ed = g.get_ed();
        ed.casas = "2".into();
        g.set_ed(ed);
        assentar(&app);
        assert_eq!(mudou.get(), 1);

        // O teclado chega ao seletor de perfil: o Tab e a seta o trocam.
        let perfil = || g.get_perfil_indice();
        let mut voltas = 0;
        while perfil() == 4 {
            tecla(&app, Key::Tab);
            tecla(&app, Key::DownArrow);
            voltas += 1;
            assert!(voltas < 200, "o Tab não chega ao seletor de perfil");
        }
        g.set_perfil_indice(4);
        assentar(&app);

        // Com mudança não salva, o seletor não troca o perfil, por mais teclas que passem.
        g.set_ed_mudou(true);
        assentar(&app);
        for _ in 0..80 {
            tecla(&app, Key::Tab);
            tecla(&app, Key::DownArrow);
        }
        assert_eq!(perfil(), 4);

        // "Fechar" com mudança não salva pergunta antes de sair, e tira o pedido de nome aberto.
        g.set_modo_nome("renomear".into());
        let perguntou = (1040..1140).step_by(10).any(|x| {
            clique(&app, x as f32, 62.0);
            g.get_pedindo_saida()
        });
        assert!(perguntou, "o Fechar não pergunta antes de sair");
        assert!(g.get_visivel(), "a pergunta não deve fechar a tela");
        assert!(g.get_modo_nome().is_empty());

        // Sem mudança não salva, o "Fechar" fecha sem perguntar.
        g.set_pedindo_saida(false);
        g.set_ed_mudou(false);
        assentar(&app);
        let fechou = (1040..1140).step_by(10).any(|x| {
            clique(&app, x as f32, 62.0);
            !g.get_visivel()
        });
        assert!(fechou, "o Fechar sem mudança não fecha a tela");
        assert!(!g.get_editando());
    }

    #[test]
    fn descartar_nao_apaga_o_que_se_digitou_no_teste() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        let g = app.global::<Exportacao>();
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.escolher(4).is_ok());
        assert!(t.duplicar("Central").is_ok());
        let projeto = Projeto::novo("Teste");

        carregar_edicao(&app, &mut t, previa_de(&projeto), None);
        g.set_teste_quem("Ana".into());
        g.set_teste_o_que("colei 12 peças".into());
        espelhar_edicao(&app, &mut t, previa_de(&projeto));
        assert!(!g.get_ed_mudou());

        let mut ed = g.get_ed();
        ed.casas = "2".into();
        g.set_ed(ed);
        espelhar_edicao(&app, &mut t, previa_de(&projeto));
        assert!(g.get_ed_mudou());

        // "Descartar mudanças": volta ao salvo, e o digitado no teste continua à vista.
        carregar_edicao(&app, &mut t, previa_de(&projeto), None);
        assert!(!g.get_ed_mudou());
        assert_eq!(g.get_ed().casas.as_str(), "0");
        assert_eq!(g.get_teste_quem().as_str(), "Ana");
        assert_eq!(g.get_teste_o_que().as_str(), "colei 12 peças");
    }

    #[test]
    fn pedido_de_nome_com_mudanca_so_cancela_e_nao_descarta_nem_salva() {
        use std::cell::Cell;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        g.set_perfis(ModelRc::new(VecModel::from(perfis)));
        g.set_perfil_indice(4);
        g.set_perfil_de_fabrica(false);
        g.set_editando(true);
        g.set_visivel(true);
        let descartou = Rc::new(Cell::new(0));
        let salvou = Rc::new(Cell::new(0));
        {
            let descartou = descartou.clone();
            g.on_descartar_edicao(move || descartou.set(descartou.get() + 1));
        }
        {
            let salvou = salvou.clone();
            g.on_salvar_perfil(move |_| salvou.set(salvou.get() + 1));
        }
        // Com mudança não salva e o pedido de nome aberto (a linha só diz por quê e tem o "Cancelar").
        g.set_ed_mudou(true);
        g.set_modo_nome("renomear".into());
        assentar(&app);

        // O centro do "Cancelar" a 1366 x 768 (medido: x de 624 a 708, y de 678 a 708).
        clique(&app, 666.0, 693.0);
        assert!(
            g.get_modo_nome().is_empty(),
            "o Cancelar não fechou o pedido de nome"
        );
        clique(&app, 666.0, 693.0);
        assert_eq!(
            descartou.get(),
            0,
            "um clique no Cancelar chamou Descartar mudanças"
        );
        assert_eq!(salvou.get(), 0, "um clique no Cancelar chamou Salvar");
    }

    #[test]
    fn previa_com_o_programa_ocupado_diz_que_nao_foi_refeita() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        let g = app.global::<Exportacao>();
        let projeto = Projeto::novo("Teste");
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.escolher(4).is_ok());
        assert!(t.duplicar("Central").is_ok());
        carregar_edicao(&app, &mut t, previa_de(&projeto), None);
        g.set_aba(2);

        // Com o estado do programa emprestado, a edição se espelha, e a prévia não é refeita: a nota diz isso.
        let ocupado: AcessoAoProjeto = Rc::new(|_: &mut dyn FnMut(ProjetoDaPrevia<'_>)| false);
        espelhar_com_projeto(&ocupado, &app, &mut t);
        assert_eq!(g.get_previa_nota().as_str(), TEXTO_PREVIA_OCUPADA);

        // Livre, a prévia é refeita com o projeto aberto e a nota é a dela (projeto sem peça).
        let livre: AcessoAoProjeto = Rc::new(move |f: &mut dyn FnMut(ProjetoDaPrevia<'_>)| {
            f(previa_de(&projeto));
            true
        });
        espelhar_com_projeto(&livre, &app, &mut t);
        assert_eq!(
            g.get_previa_nota().as_str(),
            "O projeto aberto não tem peça para mostrar."
        );
    }

    #[test]
    fn a_ligacao_da_edicao_avisa_a_mudanca_pelo_teclado_e_o_descarte_destrava_o_seletor() {
        use slint::platform::Key;

        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        g.set_perfis(ModelRc::new(VecModel::from(perfis)));
        g.set_perfil_indice(4);
        g.set_perfil_de_fabrica(false);
        g.set_editando(true);
        g.set_visivel(true);

        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.escolher(4).is_ok());
        assert!(t.duplicar("Central").is_ok());
        let projeto = Projeto::novo("Teste");
        carregar_edicao(&app, &mut t, previa_de(&projeto), None);
        assentar(&app);
        assert!(!g.get_ed_mudou());
        let salvo = g.get_ed().nome.to_string();

        // A ligação de verdade: a tela montada por `ligar_edicao`, sem `on_edicao_mudou` de teste. O
        // projeto de teste é o que o programa daria (o estado do programa não está ocupado).
        let tela: Compartilhada = Rc::new(RefCell::new(Some(t)));
        let acesso: AcessoAoProjeto = Rc::new(move |f: &mut dyn FnMut(ProjetoDaPrevia<'_>)| {
            f(previa_de(&projeto));
            true
        });
        ligar_edicao(&app, &tela, &acesso);

        // Digitar uma letra no "Nome" pelo teclado avisa a mudança: o Tab leva ao campo, e a
        // tecla que muda o nome é a que prova o caminho.
        let nome_antes = || g.get_ed().nome.to_string();
        let mut voltas = 0;
        loop {
            let antes = nome_antes();
            tecla(&app, Key::Tab);
            tecla(&app, "x");
            if nome_antes() != antes {
                break;
            }
            voltas += 1;
            assert!(voltas < 60, "o Tab não chega ao campo Nome");
        }
        assert!(g.get_ed_mudou(), "digitar no Nome não avisa a mudança");
        assert!(nome_antes().ends_with('x'));

        // Com mudança não salva, o seletor de perfil não troca por tecla.
        let perfil = || g.get_perfil_indice();
        for _ in 0..80 {
            tecla(&app, Key::Tab);
            tecla(&app, Key::DownArrow);
        }
        assert_eq!(perfil(), 4);

        // "Descartar mudanças" volta ao perfil salvo e zera o aviso.
        g.invoke_descartar_edicao();
        assentar(&app);
        assert_eq!(nome_antes(), salvo);
        assert!(!g.get_ed_mudou());

        // Sem mudança, o seletor volta a trocar o perfil pelo teclado.
        let mut voltas = 0;
        while perfil() == 4 {
            tecla(&app, Key::Tab);
            tecla(&app, Key::DownArrow);
            voltas += 1;
            assert!(voltas < 200, "o seletor não troca depois do descarte");
        }
    }

    #[test]
    fn a_ligacao_das_colunas_guarda_titulo_ordem_e_descarte() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        app.window()
            .set_size(slint::LogicalSize::new(1366.0, 768.0));
        app.show().expect("mostra");
        let g = app.global::<Exportacao>();
        let perfis: Vec<slint::SharedString> = (0..9).map(|i| format!("P{i}").into()).collect();
        g.set_perfis(ModelRc::new(VecModel::from(perfis)));
        g.set_perfil_indice(4);
        g.set_perfil_de_fabrica(false);
        g.set_editando(true);
        g.set_visivel(true);
        // A aba Colunas: é nela que a prévia se refaz a cada mudança.
        g.set_aba(2);

        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.escolher(4).is_ok());
        assert!(t.duplicar("Central").is_ok());
        let projeto = Projeto::novo("Teste");
        carregar_edicao(&app, &mut t, previa_de(&projeto), None);
        assentar(&app);
        let salvas = titulos_na_tela(&app);
        let n = salvas.len();

        // A ligação de verdade, como em `a_ligacao_da_edicao...`.
        let tela: Compartilhada = Rc::new(RefCell::new(Some(t)));
        let acesso: AcessoAoProjeto = Rc::new(move |f: &mut dyn FnMut(ProjetoDaPrevia<'_>)| {
            f(previa_de(&projeto));
            true
        });
        ligar_edicao(&app, &tela, &acesso);

        // Título: o mesmo modelo (a linha 0 troca no lugar), com o título novo, e a mudança liga.
        let modelo = g.get_colunas();
        g.invoke_coluna_titulo(0, "X".into());
        assert!(g.get_colunas() == modelo, "o título refez o modelo inteiro");
        assert_eq!(g.get_colunas().row_data(0).unwrap().titulo.as_str(), "X");
        assert!(g.get_ed_mudou(), "o título não avisa a mudança");

        // Subir: "X" vai para a linha 2 (índice 1).
        g.invoke_coluna_mover(0, false);
        assert_eq!(g.get_colunas().row_data(1).unwrap().titulo.as_str(), "X");

        // Incluir: uma linha a mais, no fim; tirar a incluída volta ao número de antes.
        g.invoke_coluna_incluir(0);
        assert_eq!(g.get_colunas().row_count(), n + 1);
        g.invoke_coluna_tirar(n as i32);
        assert_eq!(g.get_colunas().row_count(), n);

        // Com a aba 2, a prévia tem "X" na posição 2.
        assert_eq!(g.get_previa_titulos().row_data(1).unwrap().as_str(), "X");

        // Descartar: os títulos salvos voltam, na ordem salva, e a mudança desliga.
        g.invoke_descartar_edicao();
        assentar(&app);
        assert_eq!(titulos_na_tela(&app), salvas);
        assert!(!g.get_ed_mudou());
    }

    /// Os títulos que a tela mostra, na ordem.
    fn titulos_na_tela(app: &Janela) -> Vec<String> {
        let modelo = app.global::<Exportacao>().get_colunas();
        (0..modelo.row_count())
            .map(|i| modelo.row_data(i).unwrap().titulo.to_string())
            .collect()
    }

    #[test]
    fn a_aba_do_dxf_segue_a_edicao() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        let g = app.global::<Exportacao>();
        let projeto = Projeto::novo("Teste");
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.escolher(1).is_ok());
        assert!(t.duplicar("Central").is_ok());
        carregar_edicao(&app, &mut t, previa_de(&projeto), None);

        // A aba 5 é a do DXF, com e sem a aba do teste.
        g.set_aba(5);
        assert_eq!(g.get_aba_vista(), 5);
        g.set_teste_detalhe("Teste: colado no destino.".into());
        assert_eq!(g.get_aba_vista(), 5);

        // A unidade mudada na edição chega ao texto da aba, e a edição vira mudança não salva.
        let mut ed = g.get_ed();
        ed.unidade = 1;
        g.set_ed(ed);
        espelhar_edicao(&app, &mut t, previa_de(&projeto));
        assert!(
            g.get_ed_notas_dxf()
                .unidade
                .starts_with("Coordenadas em centímetros"),
            "{}",
            g.get_ed_notas_dxf().unidade
        );
        assert!(g.get_ed_mudou());
    }

    #[test]
    fn a_aba_do_teste_vale_a_geral_quando_nao_ha_o_que_testar() {
        slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
            .expect("plataforma de teste");
        let app = Janela::new().expect("janela de teste");
        let g = app.global::<Exportacao>();

        // Sem detalhe do teste, a aba 4 cai para a Geral.
        g.set_aba(4);
        assert_eq!(g.get_aba_vista(), 0);
        g.set_teste_detalhe("Teste: colado no destino.".into());
        assert_eq!(g.get_aba_vista(), 4);
        g.set_aba(1);
        g.set_teste_detalhe("".into());
        assert_eq!(g.get_aba_vista(), 1);
    }

    // ---- Colunas em edição e prévia (F3b, parte B) ----

    /// Um móvel com as chapas `(nome, comprimento em mm, usinagens)`, de 400 mm de largura, sem
    /// fita. Molde: `projeto_de_pecas` de `maquina_ui.rs` (privado daquele módulo).
    fn projeto_com_chapas(chapas: Vec<(String, i32, Vec<Usinagem>)>) -> Projeto {
        let mm = |v: i32| Medida::de_um(v * 1000);
        let mut p = Projeto::novo("Peças");
        p.transacao("peças", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF Branco 18".into(),
                codigo: "MDF-18".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(10),
                },
                cor: None,
                textura: None,
                aparencia: None,
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nivel: None,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Armário".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            for (nome, comprimento, usinagens) in chapas {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: Some(nome),
                    origem: Origem::Manual,
                    papel: Papel::Base,
                    comprimento: mm(comprimento),
                    largura: mm(400),
                    espessura: mm(18),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens,
                    posicao: Transformacao::identidade(),
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("projeto de teste");
        p
    }

    /// Duas peças iguais, de 600 x 400 mm, sem fita: a lista as junta numa linha com quantidade 2.
    fn projeto_de_duas_pecas_iguais() -> Projeto {
        projeto_com_chapas(vec![
            ("Base".to_owned(), 600, vec![]),
            ("Tampo".to_owned(), 600, vec![]),
        ])
    }

    /// `quantos` furos na face principal, espaçados em x.
    fn furos(quantos: usize) -> Vec<Usinagem> {
        (0..quantos)
            .map(|i| Usinagem::Furo {
                face: modelo::Face::Principal,
                x: Medida::de_um((50 + 60 * i as i32) * 1000),
                y: Medida::de_um(60_000),
                diametro: Medida::de_um(5_000),
                profundidade: Medida::de_um(10_000),
                passante: false,
                escareado: false,
                origem: modelo::OrigemUsinagem::Manual,
            })
            .collect()
    }

    fn coluna(campo: CampoColuna, titulo: &str) -> Coluna {
        Coluna {
            campo,
            titulo: titulo.to_owned(),
            texto: None,
        }
    }

    /// Perfil de teste (não é de fábrica) com as colunas dadas e sem agrupar: contas à mão.
    fn perfil_com_colunas(colunas: Vec<Coluna>) -> Perfil {
        let mut p = CatalogoDePerfis::novo().todos()[0].clone();
        p.identificacao.nome = "Três colunas".to_owned();
        p.lista.colunas = colunas;
        p.lista.agrupar_iguais = false;
        p
    }

    /// O projeto dos testes da prévia, com a versão zero: um projeto só em cada teste.
    fn previa_de(p: &Projeto) -> ProjetoDaPrevia<'_> {
        ProjetoDaPrevia {
            projeto: p,
            versao: (0, 0),
        }
    }

    fn titulos_de(t: &TelaDeExportacao) -> Vec<String> {
        t.colunas().iter().map(|c| c.titulo.clone()).collect()
    }

    #[test]
    fn incluir_poe_no_fim_e_nao_repete_o_titulo() {
        let mut t = tela_com_central();
        let e = editar(&mut t);
        let dado = |d: CampoColuna| {
            CampoColuna::TODOS
                .iter()
                .position(|c| *c == d)
                .expect("dado da tabela")
        };
        t.incluir_coluna(dado(CampoColuna::Quantidade));
        t.incluir_coluna(dado(CampoColuna::Quantidade));
        assert_eq!(t.colunas().len(), 20);
        let titulos = titulos_de(&t);
        assert_eq!(titulos[18], "Quantidade 2");
        assert_eq!(titulos[19], "Quantidade 3");

        t.incluir_coluna(dado(CampoColuna::TextoFixo));
        assert_eq!(t.colunas().len(), 21);
        let ultima = t.colunas().last().expect("coluna incluída").clone();
        assert_eq!(ultima.campo, CampoColuna::TextoFixo);
        assert_eq!(ultima.titulo, CampoColuna::TextoFixo.rotulo());
        assert_eq!(ultima.texto, Some(String::new()));
        let r = t.retorno_da_edicao(&e);
        assert!(r.mudou);
        assert_eq!(r.problema, "Coluna 21, texto: o texto fixo está vazio");
    }

    #[test]
    fn subir_descer_e_tirar_nas_pontas() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.usar(perfil_com_colunas(vec![
            coluna(CampoColuna::Nome, "A"),
            coluna(CampoColuna::Comprimento, "B"),
            coluna(CampoColuna::Largura, "C"),
        ]))
        .expect("perfil de teste");
        let e = editar(&mut t);
        t.mover_coluna(0, true);
        t.mover_coluna(2, false);
        t.tirar_coluna(99);
        t.mover_coluna(99, true);
        assert_eq!(titulos_de(&t), ["A", "B", "C"]);
        assert!(
            t.colunas_em_edicao.is_none(),
            "nada mudou: não criou rascunho"
        );
        assert!(!t.retorno_da_edicao(&e).mudou);
    }

    #[test]
    fn mover_e_voltar_nao_e_mudanca() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.usar(perfil_com_colunas(vec![
            coluna(CampoColuna::Nome, "A"),
            coluna(CampoColuna::Comprimento, "B"),
            coluna(CampoColuna::Largura, "C"),
        ]))
        .expect("perfil de teste");
        let e = editar(&mut t);
        t.mover_coluna(0, false);
        assert!(t.retorno_da_edicao(&e).mudou);
        t.mover_coluna(1, true);
        assert_eq!(t.retorno_da_edicao(&e), RetornoDaEdicao::default());
    }

    #[test]
    fn tirar_a_quantidade_com_iguais_juntas_explica_na_hora() {
        let mut t = tela_com_central();
        let e = editar(&mut t);
        assert!(
            t.perfil().lista.agrupar_iguais,
            "o perfil 0 junta peças iguais"
        );
        let quantidade = t
            .colunas()
            .iter()
            .position(|c| c.campo == CampoColuna::Quantidade)
            .expect("o perfil 0 tem a coluna Quantidade");
        t.tirar_coluna(quantidade);
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.problema
                .starts_with("Juntar peças iguais: a lista junta peças iguais"),
            "{}",
            r.problema
        );
        while !t.colunas().is_empty() {
            t.tirar_coluna(0);
        }
        assert_eq!(
            t.retorno_da_edicao(&e).problema,
            "Colunas: a lista precisa de pelo menos uma coluna (mais 1 a corrigir)"
        );
    }

    #[test]
    fn titulo_repetido_ou_vazio_explica_na_hora() {
        let mut t = tela_com_central();
        let e = editar(&mut t);
        assert_eq!(t.colunas()[1].titulo, "Nome");
        t.titular_coluna(0, "nome");
        assert_eq!(
            t.retorno_da_edicao(&e).problema,
            "Coluna 2, título: título repetido: Nome"
        );
        t.titular_coluna(0, "");
        assert_eq!(
            t.retorno_da_edicao(&e).problema,
            "Coluna 1, título: título vazio"
        );
    }

    #[test]
    fn mudar_coluna_avisa_que_a_marca_sai_e_salvar_tira() {
        let raiz = pasta_temp("marca-colunas");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta));
        assert_eq!(t.duplicar("Com marca"), Ok(None));
        assert_eq!(
            t.marcar_teste("Ana", "colei 12 peças e a central confirmou", "2026-12-24"),
            Ok(None)
        );
        let e = editar(&mut t);
        t.titular_coluna(0, "Outro título");
        let r = t.retorno_da_edicao(&e);
        assert!(
            r.aviso.contains("Ao salvar, a marca de teste"),
            "{}",
            r.aviso
        );
        assert_eq!(t.salvar_edicao(&e), Ok(None));
        assert!(t.perfil().situacao_do_teste.is_none());
        assert_eq!(t.perfil().lista.colunas[0].titulo, "Outro título");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn salvar_grava_as_colunas_e_trocar_de_perfil_as_descarta() {
        let raiz = pasta_temp("colunas-salvas");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta.clone()));
        assert_eq!(t.duplicar("Central"), Ok(None));
        let e = editar(&mut t);
        let texto_fixo = CampoColuna::TODOS
            .iter()
            .position(|c| *c == CampoColuna::TextoFixo)
            .expect("dado da tabela");
        t.incluir_coluna(texto_fixo);
        let ultima = t.colunas().len() - 1;
        t.escrever_na_coluna(ultima, "X-1");
        assert_eq!(t.salvar_edicao(&e), Ok(None));

        let lido = CatalogoDePerfis::carregar_de(&pasta);
        let salvo = lido.buscar("Central").expect("perfil salvo");
        let ultima_salva = salvo.lista.colunas.last().expect("coluna salva");
        assert_eq!(ultima_salva.campo, CampoColuna::TextoFixo);
        assert_eq!(ultima_salva.texto.as_deref(), Some("X-1"));

        // Incluir outra e trocar de perfil: o rascunho some.
        t.incluir_coluna(0);
        t.escolher(0).expect("perfil 0");
        assert_eq!(
            t.colunas(),
            CatalogoDePerfis::novo().todos()[0].lista.colunas.as_slice()
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn colunas_de_perfil_de_fabrica_nao_mudam() {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert!(t.perfil_e_de_fabrica());
        let original = t.perfil().lista.colunas.clone();
        t.incluir_coluna(0);
        t.tirar_coluna(0);
        t.mover_coluna(0, true);
        t.mover_coluna(0, false);
        t.titular_coluna(0, "X");
        t.escrever_na_coluna(0, "X");
        assert!(t.colunas_em_edicao.is_none());
        assert_eq!(t.colunas(), original.as_slice());
    }

    #[test]
    fn previa_mostra_o_que_esta_na_tela_sem_salvar() {
        let projeto = projeto_de_duas_pecas_iguais();
        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        // Só Quantidade, Comprimento e Largura, tirando da última para a primeira. Nada é salvo.
        for i in (0..t.colunas().len()).rev() {
            let manter = matches!(
                t.colunas()[i].campo,
                CampoColuna::Quantidade | CampoColuna::Comprimento | CampoColuna::Largura
            );
            if !manter {
                t.tirar_coluna(i);
            }
        }
        assert_eq!(t.colunas().len(), 3);
        assert_eq!(
            t.previa(previa_de(&projeto), &e).linhas,
            vec![vec!["2", "600,0", "400,0"]]
        );
        e.agrupar = false;
        assert_eq!(
            t.previa(previa_de(&projeto), &e).linhas,
            vec![vec!["1", "600,0", "400,0"], vec!["1", "600,0", "400,0"]]
        );
        e.agrupar = true;
        e.casas = "0".into();
        assert_eq!(
            t.previa(previa_de(&projeto), &e).linhas,
            vec![vec!["2", "600", "400"]]
        );
        assert_eq!(
            t.perfil().lista.colunas.len(),
            18,
            "o perfil salvo não mudou"
        );
    }

    #[test]
    fn previa_guardada_e_igual_a_calculada_do_zero() {
        let projeto = projeto_de_duas_pecas_iguais();
        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        let _ = t.previa(previa_de(&projeto), &e); // guarda as peças do projeto
        t.titular_coluna(0, "Peça");
        e.casas = "0".into();
        e.agrupar = false;
        let guardada = t.previa(previa_de(&projeto), &e);

        let mut outra = tela_com_central();
        let mut f = editar(&mut outra);
        outra.titular_coluna(0, "Peça");
        f.casas = "0".into();
        f.agrupar = false;
        assert_eq!(outra.previa(previa_de(&projeto), &f), guardada);

        // Outro perfil, com sobra de 10 mm: a prévia não pode usar as peças guardadas.
        let mut p = t.perfil().clone();
        p.lista.colunas.retain(|c| {
            matches!(
                c.campo,
                CampoColuna::Quantidade | CampoColuna::Comprimento | CampoColuna::Largura
            )
        });
        p.medidas.sobra_esquadrejar = Medida::de_um(10_000);
        t.usar(p).expect("perfil de teste");
        let nova = edicao_do_perfil(t.perfil(), &t.opcoes_de_sistema());
        assert_eq!(
            t.previa(previa_de(&projeto), &nova).linhas,
            vec![vec!["2", "610,0", "410,0"]]
        );
    }

    #[test]
    fn previa_de_outro_projeto_nao_usa_as_pecas_guardadas() {
        // Projeto A: duas peças de 600 x 400. B: duas de 700 x 400. C: o projeto B depois de uma
        // mudança (a versão sobe, as trocas ficam). O par `(trocas, versão)` diz de qual projeto é.
        let a = projeto_de_duas_pecas_iguais();
        let b = projeto_com_chapas(vec![
            ("Base".to_owned(), 700, vec![]),
            ("Tampo".to_owned(), 700, vec![]),
        ]);
        let c = projeto_com_chapas(vec![
            ("Base".to_owned(), 800, vec![]),
            ("Tampo".to_owned(), 800, vec![]),
        ]);
        let mut t = tela_com_central();
        let e = editar(&mut t);
        for i in (0..t.colunas().len()).rev() {
            let manter = matches!(
                t.colunas()[i].campo,
                CampoColuna::Quantidade | CampoColuna::Comprimento | CampoColuna::Largura
            );
            if !manter {
                t.tirar_coluna(i);
            }
        }
        // Sem `comecar_edicao` daqui em diante: a prévia não pode depender de a edição ter sido reposta.
        assert_eq!(
            t.previa(
                ProjetoDaPrevia {
                    projeto: &a,
                    versao: (0, 1)
                },
                &e
            )
            .linhas,
            vec![vec!["2", "600,0", "400,0"]]
        );
        assert_eq!(
            t.previa(
                ProjetoDaPrevia {
                    projeto: &b,
                    versao: (1, 1)
                },
                &e
            )
            .linhas,
            vec![vec!["2", "700,0", "400,0"]],
            "outro projeto: as peças são as de B"
        );
        assert_eq!(
            t.previa(
                ProjetoDaPrevia {
                    projeto: &c,
                    versao: (1, 2)
                },
                &e
            )
            .linhas,
            vec![vec!["2", "800,0", "400,0"]],
            "mesmas trocas, versão maior: as peças são as novas"
        );
    }

    #[test]
    fn previa_de_projeto_grande() {
        let chapas: Vec<(String, i32, Vec<Usinagem>)> = (1..=2000i32)
            .map(|i| (format!("Peça {i}"), 300 + i % 40, furos(6)))
            .collect();
        let projeto = projeto_com_chapas(chapas);
        let mut t = tela_com_central();
        let e = editar(&mut t);
        let primeira = t.previa(previa_de(&projeto), &e);
        assert_eq!(primeira.linhas.len(), 3);
        t.titular_coluna(0, "Peça nova");
        let inicio = std::time::Instant::now();
        let depois = t.previa(previa_de(&projeto), &e);
        eprintln!("prévia de 2000 peças: {} ms", inicio.elapsed().as_millis());
        assert_eq!(depois.linhas.len(), 3);
        assert_eq!(depois.titulos[0], "Peça nova");
        assert_ne!(depois.titulos, primeira.titulos);
    }

    #[test]
    fn nota_da_previa_em_cada_caso() {
        let duas = projeto_de_duas_pecas_iguais();

        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.serra = "abc".into();
        let p = t.previa(previa_de(&duas), &e);
        assert_eq!(p.nota, "Corrija o campo apontado abaixo para ver a prévia.");
        assert!(p.titulos.is_empty() && p.linhas.is_empty());

        let mut t = tela_com_central();
        let e = editar(&mut t);
        for i in (0..t.colunas().len()).rev() {
            t.tirar_coluna(i);
        }
        let p = t.previa(previa_de(&duas), &e);
        assert_eq!(p.nota, "Inclua uma coluna para ver a prévia.");
        assert!(p.titulos.is_empty() && p.linhas.is_empty());

        let mut t = tela_com_central();
        let e = editar(&mut t);
        let n_colunas = t.colunas().len();
        let p = t.previa(previa_de(&Projeto::novo("Vazio")), &e);
        assert_eq!(p.nota, "O projeto aberto não tem peça para mostrar.");
        assert_eq!(p.titulos.len(), n_colunas);
        assert!(p.linhas.is_empty());

        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.lista = false;
        let p = t.previa(previa_de(&duas), &e);
        assert_eq!(
            p.nota,
            "A saída \"Lista\" está desligada: este arquivo não sai neste perfil."
        );
        assert_eq!(p.titulos.len(), n_colunas);
        assert!(!p.linhas.is_empty());

        let mut t = tela_com_central();
        let mut e = editar(&mut t);
        e.titulos = false;
        let p = t.previa(previa_de(&duas), &e);
        assert_eq!(
            p.nota,
            "Os títulos não saem no arquivo: aqui eles só ajudam a conferir."
        );
        assert_eq!(p.titulos.len(), n_colunas);
        assert!(!p.linhas.is_empty());

        let mut t = tela_com_central();
        let e = editar(&mut t);
        let p = t.previa(previa_de(&duas), &e);
        assert_eq!(p.nota, "");
        assert_eq!(p.titulos.len(), n_colunas);
        assert!(!p.linhas.is_empty());
    }
}

#[cfg(test)]
mod texto_do_resultado_informacoes {
    use super::*;

    fn resultado(informacoes: Vec<String>) -> ResultadoDaExportacao {
        ResultadoDaExportacao {
            pasta: PathBuf::from("pasta"),
            geradas: Saidas::NENHUMA,
            parcial: false,
            arquivos: 0,
            falhas: Vec::new(),
            informacoes,
        }
    }

    #[test]
    fn texto_do_resultado_leva_cada_informacao() {
        let r = resultado(vec!["Plano A".to_owned(), "Plano B".to_owned()]);
        assert!(texto_do_resultado(&r).ends_with(" Informação: Plano A Informação: Plano B"));
    }

    #[test]
    fn texto_do_resultado_sem_informacao_nao_traz_o_aviso() {
        let r = resultado(Vec::new());
        assert!(!texto_do_resultado(&r).contains("Informação:"));
    }
}
