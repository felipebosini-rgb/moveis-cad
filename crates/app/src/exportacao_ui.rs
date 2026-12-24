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
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use fabricacao::ArquivoDeMaquina;
use fabricacao::perfil::{ErroPerfil, Perfil, SeparadorColunas};
use fabricacao::perfis_da_empresa::{CatalogoDePerfis, ErroCatalogo};
use fabricacao::sessao_de_exportacao::{
    LinhaDaTela, Motivo, ResultadoDaExportacao, SessaoDeExportacao,
};
use fabricacao::verificacao::{Nivel, Saidas};
use modelo::{Medida, Projeto};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{
    EdicaoPerfil, Estado, Exportacao, Janela, LinhaExportacao, caminho_ui, configuracao_disco,
    maquina_ui,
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

/// Os campos principais de um perfil, como a tela os edita.
pub fn edicao_do_perfil(p: &Perfil) -> EdicaoPerfil {
    let s = &p.identificacao.saidas;
    EdicaoPerfil {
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
    }
}

/// Aplica a edição a uma cópia de `base`. Erro = textos para mostrar ao usuário (campos que não
/// são número e problemas de `Perfil::validar`).
pub fn perfil_da_edicao(base: &Perfil, e: &EdicaoPerfil) -> Result<Perfil, Vec<String>> {
    let mut erros = Vec::new();
    let mut p = base.clone();
    p.identificacao.nome = e.nome.trim().to_owned();
    p.identificacao.saidas.lista = e.lista;
    p.identificacao.saidas.etiquetas = e.etiquetas;
    p.identificacao.saidas.dxf = e.dxf;
    p.identificacao.saidas.plano = e.plano;
    p.identificacao.saidas.orcamento = e.orcamento;
    p.identificacao.saidas.chapas = e.chapas;
    p.identificacao.saidas.gcode = e.gcode;
    match e.casas.trim().parse::<u8>() {
        Ok(c) => p.medidas.casas_decimais = c,
        Err(_) => erros.push("casas decimais: use um número inteiro de 0 a 3".to_owned()),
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
    if erros.is_empty() {
        let problemas = p.validar();
        if !problemas.is_empty() {
            return Err(problemas.iter().map(ErroPerfil::to_string).collect());
        }
        Ok(p)
    } else {
        Err(erros)
    }
}

pub(crate) fn plural(n: usize, singular: &str, plural: &str) -> String {
    format!("{n} {}", if n == 1 { singular } else { plural })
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

// ------------------------------------------------------------------------------------------
// Estado da tela.
// ------------------------------------------------------------------------------------------

/// O estado da tela de exportação: o catálogo, a sessão de conferência e o último resultado.
pub struct TelaDeExportacao {
    pub(crate) catalogo: CatalogoDePerfis,
    pub(crate) pasta: Option<PathBuf>,
    /// O arquivo de máquina lido, à espera do "Importar" (ver [`crate::maquina_ui`]).
    pub(crate) importacao: Option<ArquivoDeMaquina>,
    sessao: SessaoDeExportacao,
    linhas: Vec<LinhaDaTela>,
    /// Texto do último resultado (exportação feita ou recusada).
    pub resultado: String,
    /// Quantas trocas de projeto o editor tinha quando esta tela olhou pela última vez
    /// (ver `Estado::trocas_de_projeto`).
    trocas_vistas: u64,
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
            sessao: SessaoDeExportacao::nova(primeiro),
            linhas: Vec::new(),
            resultado: String::new(),
            trocas_vistas: 0,
        }
    }

    /// O projeto aberto trocou (novo, abrir, fechar): a conferência e as ciências eram do outro.
    /// Descarta a sessão (fica no mesmo perfil, sem verificação nem ciência) e a lista.
    pub fn projeto_trocou(&mut self, trocas: u64) {
        if self.trocas_vistas != trocas {
            self.trocas_vistas = trocas;
            self.sessao = SessaoDeExportacao::nova(self.sessao.perfil().clone());
            self.linhas.clear();
            self.resultado.clear();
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
    pub fn problemas_do_catalogo(&self) -> Option<String> {
        let p = self.catalogo.problemas();
        (!p.is_empty()).then(|| {
            let itens: Vec<String> = p
                .iter()
                .map(|x| format!("{}: {}", x.arquivo, x.mensagem))
                .collect();
            format!("Perfis ignorados: {}", itens.join("; "))
        })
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
        Ok(())
    }

    pub fn verificar(&mut self, projeto: &Projeto) {
        self.sessao.verificar(projeto);
        self.linhas = self.sessao.linhas_para_tela();
        self.resultado.clear();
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
        let perfil = perfil_da_edicao(self.sessao.perfil(), e)?;
        let antigo = self.nome_do_perfil().to_owned();
        self.trocar(&antigo, perfil).map_err(|m| vec![m])
    }

    fn trocar(&mut self, antigo: &str, perfil: Perfil) -> Result<Option<String>, String> {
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
    t
}

// ------------------------------------------------------------------------------------------
// Ligação com a janela.
// ------------------------------------------------------------------------------------------

pub(crate) type Compartilhada = Rc<RefCell<Option<TelaDeExportacao>>>;

/// Escreve na interface o que a conferência mostra (lista, resumo, botões, seletor).
fn espelhar(app: &Janela, t: &TelaDeExportacao, projeto: &Projeto) {
    let g = app.global::<Exportacao>();
    let linhas: Vec<LinhaExportacao> = t.linhas().iter().map(linha_para_ui).collect();
    g.set_linhas(ModelRc::new(VecModel::from(linhas)));
    let rotulos: Vec<SharedString> = t.rotulos().into_iter().map(Into::into).collect();
    g.set_perfis(ModelRc::new(VecModel::from(rotulos)));
    g.set_perfil_indice(i32::try_from(t.indice_do_perfil()).unwrap_or(0));
    g.set_perfil_de_fabrica(t.perfil_e_de_fabrica());
    g.set_resumo(t.resumo(projeto).into());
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
    maquina_ui::espelhar_maquina(app, t);
}

/// Carrega os campos do editor com o perfil atual.
pub(crate) fn carregar_edicao(
    app: &Janela,
    t: &TelaDeExportacao,
    mensagem: Option<(String, bool)>,
) {
    let g = app.global::<Exportacao>();
    g.set_ed(edicao_do_perfil(t.sessao.perfil()));
    let (texto, erro) = mensagem.unwrap_or_default();
    g.set_ed_mensagem(texto.into());
    g.set_ed_erro(erro);
    g.set_modo_nome("".into());
    g.set_confirmar_remocao(false);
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
    f(&app, t, &mut e);
    // O perfil pode ter trocado: a janela "Caminho da fresa" do outro fecha.
    caminho_ui::conferir(&app, &e, Some(t.perfil()));
    espelhar(&app, t, e.projeto.sessao.projeto());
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
    // Só nas compilações de teste: `AXIORDOS_TESTE_EXPORTACAO` abre a tela já conferida (para
    // tirar captura sob Xvfb, onde não há mouse).
    let abrir_ja = cfg!(debug_assertions)
        && std::env::var_os("AXIORDOS_TESTE_EXPORTACAO").is_some_and(|v| !v.is_empty());

    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_abrir(move || {
            // Confere de novo ao abrir: o projeto pode ter mudado desde a última vez.
            agir(&ctx, &tela, |app, t, e| {
                carregar_edicao(app, t, None);
                t.verificar(e.projeto.sessao.projeto());
            });
        });
    }
    if abrir_ja {
        agir(ctx, &tela, |app, t, e| {
            carregar_edicao(app, t, None);
            t.verificar(e.projeto.sessao.projeto());
            app.global::<Exportacao>().set_visivel(true);
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_escolher_perfil(move |i| {
            agir(&ctx, &tela, |app, t, _| {
                let r = t.escolher(usize::try_from(i).unwrap_or(0));
                carregar_edicao(app, t, r.err().map(|m| (m, true)));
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
            agir(&ctx, &tela, |app, t, _| {
                let r = if modo == "duplicar" {
                    t.duplicar(nome.trim())
                } else {
                    t.renomear(nome.trim())
                };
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
                carregar_edicao(app, t, Some(msg));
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
            agir(&ctx, &tela, |app, t, _| {
                let msg = match t.remover() {
                    Ok(None) => ("Perfil removido.".to_owned(), false),
                    Ok(Some(aviso)) => (aviso, true),
                    Err(m) => (m, true),
                };
                carregar_edicao(app, t, Some(msg));
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_salvar_perfil(move |edicao| {
            agir(&ctx, &tela, |app, t, _| match t.salvar_edicao(&edicao) {
                Ok(None) => {
                    let lidas = descricao_das_brocas(&t.sessao.perfil().usinagem.brocas);
                    let msg = format!("Perfil salvo. Brocas lidas: {lidas}.");
                    carregar_edicao(app, t, Some((msg, false)));
                }
                Ok(Some(aviso)) => carregar_edicao(app, t, Some((aviso, true))),
                Err(erros) => {
                    let g = app.global::<Exportacao>();
                    g.set_ed_mensagem(erros.join("\n").into());
                    g.set_ed_erro(true);
                }
            });
        });
    }
    maquina_ui::ligar(ctx, &tela);
}

#[cfg(test)]
mod testes {
    use super::*;
    use configuracao_disco::{Sistema, pasta_a_partir_do_ambiente};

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
        let mut e = edicao_do_perfil(&p);
        let igual = perfil_da_edicao(&p, &e).expect("sem mudar nada vale");
        assert_eq!(igual, p);
        e.casas = "9".into();
        e.serra = "abc".into();
        e.brocas = "x".into();
        let erros = perfil_da_edicao(&p, &e).expect_err("campos ruins");
        assert_eq!(erros.len(), 2, "{erros:?}");
        e.serra = "3,2".into();
        e.brocas = "5; 8".into();
        e.separador = 2;
        e.casas = "1".into();
        let novo = perfil_da_edicao(&p, &e).expect("vale");
        assert_eq!(novo.plano.espessura_serra.mm(), 3.2);
        assert_eq!(novo.usinagem.brocas.len(), 2);
        assert_eq!(novo.lista.separador, SeparadorColunas::Tabulacao);
        // Sem máquina, a caixa do G-code não aparece; com ela, as duas caixas de CNC vão e voltam.
        assert!(!e.tem_maquina && !e.gcode);
        let cnc = fabricacao::perfis_de_fabrica().remove(3);
        let mut e = edicao_do_perfil(&cnc);
        assert!(e.tem_maquina && e.gcode);
        assert_eq!(perfil_da_edicao(&cnc, &e).expect("sem mudar"), cnc);
        (e.gcode, e.chapas) = (false, !e.chapas);
        let novo = perfil_da_edicao(&cnc, &e).expect("vale");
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
    fn duplicar_salvar_renomear_e_remover_gravam_na_pasta() {
        let raiz = pasta_temp("perfis");
        let pasta = pasta_dos_perfis_em(&raiz);
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta.clone()));
        assert!(
            t.salvar_edicao(&edicao_do_perfil(t.sessao.perfil()))
                .is_err()
        );
        assert!(t.remover().is_err(), "fábrica não sai");
        assert!(t.renomear("Outro nome").is_err(), "fábrica não é renomeada");
        assert_eq!(t.duplicar("Minha serraria"), Ok(None));
        assert_eq!(t.nome_do_perfil(), "Minha serraria");
        let mut e = edicao_do_perfil(t.sessao.perfil());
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
}
