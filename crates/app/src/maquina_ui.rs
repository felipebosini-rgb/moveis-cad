//! A máquina CNC na tela "Exportar para fabricação": a linha da máquina do perfil, a importação de um
//! arquivo `.axmaq` (com o resumo antes de aceitar) e o "Salvar máquina em arquivo…".
//!
//! As contas moram no pacote (`fabricacao::arquivo_de_maquina` lê e testa o arquivo,
//! `fabricacao::maquina_no_perfil` monta o perfil). Aqui: os textos do resumo, a leitura limitada do
//! arquivo, os diálogos do sistema e o que muda na [`TelaDeExportacao`]. Nada é gravado antes do "Importar",
//! e uma falha ao gravar deixa o catálogo e o disco como estavam (menos a mudança que já estava pendente de
//! gravação, que pode ter ido para o disco).

use std::fs::File;
use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};

use fabricacao::arquivo_de_maquina::{TAMANHO_MAXIMO, ler_arquivo_de_maquina};
use fabricacao::maquina::{ConfigMaquina, Ferramenta, TipoFerramenta, UsoDaFresa};
use fabricacao::maquina_no_perfil::{
    DestinoDaImportacao, arquivo_da_maquina, conferir_maquina, destino_da_importacao,
    mudancas_da_troca, perfil_da_maquina, trocar_a_maquina,
};
use fabricacao::{ArquivoDeMaquina, Perfil, sanear_nome};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::exportacao_ui::{
    Compartilhada, ProjetoDaPrevia, TelaDeExportacao, agir, carregar_edicao, limpar_teste, plural,
    texto_de_mm, texto_do_erro_do_catalogo,
};
use crate::{CaminhoUi, Exportacao, FerramentaDaMaquina, Janela, ResumoDaMaquina, caminho_ui};

/// Extensão do arquivo de máquina, sem ponto.
const EXTENSAO: &str = "axmaq";

// ------------------------------------------------------------------------------------------
// Textos (sem Slint de pé: testados abaixo).
// ------------------------------------------------------------------------------------------

/// "Mesa 2750 × 1850 mm · 5 ferramentas · troca automática".
fn descricao_da_maquina(m: &ConfigMaquina) -> String {
    format!(
        "Mesa {} × {} mm · {} · {}",
        texto_de_mm(m.mesa.tamanho_x),
        texto_de_mm(m.mesa.tamanho_y),
        plural(m.ferramentas.len(), "ferramenta", "ferramentas"),
        if m.troca_automatica {
            "troca automática"
        } else {
            "troca manual"
        }
    )
}

/// O aviso de que o perfil tem máquina e está com a saída G-code desligada, aqui e na janela "Caminho da
/// fresa". Vazio = não há o que avisar.
pub fn aviso_do_gcode(perfil: &Perfil) -> &'static str {
    if perfil.maquina.is_none() || perfil.identificacao.saidas.gcode {
        ""
    } else {
        "G-code desligado"
    }
}

/// O selo e o texto da linha "Máquina CNC". Vazios = o perfil não tem máquina.
pub fn linha_da_maquina(perfil: &Perfil) -> (&'static str, String) {
    let Some(m) = &perfil.maquina else {
        return ("", String::new());
    };
    let selo = if m.de_exemplo {
        "DE EXEMPLO: NÃO GRAVA G-CODE"
    } else {
        "NÃO VALIDADA"
    };
    let mut texto = descricao_da_maquina(m);
    if let Some(ficha) = &perfil.ficha_da_maquina {
        texto = format!("{} · {texto}", ficha.nome);
    }
    (selo, texto)
}

fn nome_do_uso(uso: UsoDaFresa) -> &'static str {
    match uso {
        UsoDaFresa::Contorno => "contorno",
        UsoDaFresa::Rasgo => "rasgo",
        UsoDaFresa::Rebaixo => "rebaixo",
        UsoDaFresa::Furo => "furo",
    }
}

pub(crate) fn linha_da_ferramenta(f: &Ferramenta) -> FerramentaDaMaquina {
    let (tipo, usos, avanco) = match f.tipo {
        TipoFerramenta::Broca => ("Broca", "furo".to_owned(), f.avanco_de_entrada),
        TipoFerramenta::Fresa if f.usos.is_empty() => {
            ("Fresa", "tudo".to_owned(), f.avanco_de_corte)
        }
        TipoFerramenta::Fresa => {
            let usos: Vec<&str> = f.usos.iter().map(|u| nome_do_uso(*u)).collect();
            ("Fresa", usos.join(", "), f.avanco_de_corte)
        }
    };
    FerramentaDaMaquina {
        posicao: format!("T{}", f.posicao).into(),
        nome: f.nome.as_str().into(),
        tipo: format!("{tipo} {} mm", texto_de_mm(f.diametro)).into(),
        usos: usos.into(),
        velocidade: format!("{} rpm, {avanco} mm/min", f.rotacao).into(),
    }
}

/// O resumo que a pessoa lê antes de aceitar.
fn resumo_do_arquivo(a: &ArquivoDeMaquina) -> ResumoDaMaquina {
    let mut identificacao = a.nome.clone();
    for (rotulo, valor) in [
        ("Fabricante", &a.fabricante),
        ("Modelo", &a.modelo),
        ("Comando", &a.comando),
    ] {
        let valor = valor.as_deref().unwrap_or("não informado");
        identificacao.push_str(&format!("\n{rotulo}: {valor}"));
    }
    let mut alertas: Vec<String> = Vec::new();
    if a.maquina.de_exemplo {
        alertas.push(
            "Máquina de exemplo: as velocidades e alturas são inventadas. Ela mostra como fica e não grava G-code."
                .to_owned(),
        );
    }
    if !a.maquina.troca_automatica {
        alertas.push(
            "Máquina sem troca automática: a chapa que usa mais de uma ferramenta ainda não sai em G-code (PF004)."
                .to_owned(),
        );
    }
    // Os avisos do autoteste vão no alto, com os outros: lá embaixo dá para aceitar sem ver.
    for aviso in &a.avisos {
        alertas.push(format!("Autoteste: {aviso}"));
    }
    let autoteste = "O programa escreveu uma peça de prova com este cadastro e a releu. Isso não prova que a máquina entende o G-code: só um teste nela diz.";
    ResumoDaMaquina {
        erro: "".into(),
        identificacao: identificacao.into(),
        mesa: descricao_da_maquina(&a.maquina).into(),
        observacoes: a.observacoes.clone().unwrap_or_default().into(),
        alertas: alertas.join("\n").into(),
        autoteste: autoteste.into(),
    }
}

/// O que a pessoa lê antes de trocar a máquina de um perfil que já existe.
fn texto_antes_da_troca(mudancas: &[String]) -> String {
    let mut texto = "Já existe um perfil da empresa com este nome. ".to_owned();
    if mudancas.is_empty() {
        texto.push_str("Só a máquina dele muda: o resto fica como está.");
    } else {
        texto.push_str("Trocar a máquina dele também muda:");
        for m in mudancas {
            texto.push_str(&format!("\n•  {m}"));
        }
        texto.push_str("\nO resto fica como está.");
    }
    texto.push_str(" Para manter o perfil atual intacto, escreva outro nome acima.");
    texto
}

/// A mesma lista, no resultado.
fn texto_depois_da_troca(mudancas: &[String]) -> String {
    if mudancas.is_empty() {
        "O resto do perfil ficou como estava.".to_owned()
    } else {
        format!("Além dela, isto mudou no perfil: {}.", mudancas.join(". "))
    }
}

/// Lê o arquivo até o limite do pacote e um byte a mais: o bastante para ele dizer "grande demais" sem
/// carregar um arquivo gigante escolhido por engano.
pub(crate) fn ler_limitado(caminho: &Path) -> Result<Vec<u8>, String> {
    let erro = |e: std::io::Error| format!("não deu para ler «{}»: {e}", caminho.display());
    // Só arquivo comum: abrir um dispositivo ou uma fila poderia esperar para sempre.
    if !std::fs::metadata(caminho).map_err(erro)?.is_file() {
        return Err(format!("«{}» não é um arquivo", caminho.display()));
    }
    let mut bytes = Vec::new();
    File::open(caminho)
        .map_err(erro)?
        .take(TAMANHO_MAXIMO as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(erro)?;
    Ok(bytes)
}

/// Acrescenta `.axmaq` se a pessoa não escreveu essa extensão.
fn com_extensao(caminho: PathBuf) -> PathBuf {
    com_a_extensao(caminho, EXTENSAO)
}

/// Acrescenta a `extensao` (sem ponto) se o caminho não a tem. Também usada pelo `.axperfil`.
pub(crate) fn com_a_extensao(caminho: PathBuf, extensao: &str) -> PathBuf {
    if caminho
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extensao))
    {
        return caminho;
    }
    let mut nome = caminho.file_name().unwrap_or_default().to_os_string();
    nome.push(format!(".{extensao}"));
    caminho.with_file_name(nome)
}

// ------------------------------------------------------------------------------------------
// O que muda na tela de exportação.
// ------------------------------------------------------------------------------------------

impl TelaDeExportacao {
    /// Lê o arquivo escolhido e o guarda até a pessoa aceitar ou cancelar. Recusado (ruim, ou máquina sem
    /// fresa de contorno), nada fica guardado.
    pub fn abrir_maquina(&mut self, caminho: &Path) -> Result<&ArquivoDeMaquina, String> {
        self.importacao = None;
        let bytes = ler_limitado(caminho)?;
        let arquivo = ler_arquivo_de_maquina(&bytes).map_err(|e| e.to_string())?;
        conferir_maquina(&arquivo).map_err(|e| e.to_string())?;
        Ok(self.importacao.insert(arquivo))
    }

    /// O que acontece com este nome: o destino da tela (0 cria, 1 troca, 2 não serve) e o texto.
    pub fn destino_do_nome(&self, nome: &str) -> (i32, String) {
        match destino_da_importacao(&self.catalogo, nome) {
            Ok(DestinoDaImportacao::PerfilNovo) => (
                0,
                "Cria um perfil da empresa a partir do \"Fornecedor padrão\", já ligado para CNC."
                    .to_owned(),
            ),
            Ok(DestinoDaImportacao::TrocaDeMaquina) => match self.mudancas_com_a_troca(nome) {
                Ok(mudancas) => (1, texto_antes_da_troca(&mudancas)),
                Err(e) => (
                    2,
                    format!("Não dá para trocar a máquina deste perfil: {e}. Escreva outro nome."),
                ),
            },
            Err(e) => (2, format!("Não dá para importar com este nome: {e}.")),
        }
    }

    /// O que muda no perfil da empresa `nome`, além da máquina, se ele receber a do arquivo à espera.
    fn mudancas_com_a_troca(&self, nome: &str) -> Result<Vec<String>, String> {
        let arquivo = self
            .importacao
            .as_ref()
            .ok_or_else(|| "escolha o arquivo da máquina de novo".to_owned())?;
        let depois = trocar_a_maquina(arquivo, &self.catalogo, nome).map_err(|e| e.to_string())?;
        Ok(self
            .catalogo
            .buscar(nome)
            .map(|antes| mudancas_da_troca(antes, &depois))
            .unwrap_or_default())
    }

    /// Aceita a importação: monta o perfil, grava e o escolhe. `trocar` é o que a pessoa viu no botão: um
    /// perfil que existe nunca é trocado sem isso. Com erro, nem o catálogo, nem o disco, nem o perfil
    /// escolhido mudam, e o arquivo continua à espera. Se havia mudança pendente de gravação, ela pode ter ido
    /// para o disco mesmo com o erro (ver `CatalogoDePerfis::incluir_e_gravar`).
    pub fn aceitar_maquina(&mut self, nome: &str, trocar: bool) -> Result<(), String> {
        let arquivo = self
            .importacao
            .as_ref()
            .ok_or_else(|| "escolha o arquivo da máquina de novo".to_owned())?;
        let montar = if trocar {
            trocar_a_maquina
        } else {
            perfil_da_maquina
        };
        let perfil = montar(arquivo, &self.catalogo, nome).map_err(|e| e.to_string())?;
        // Antes de gravar: depois, o perfil de antes não existe mais.
        let mudancas = if trocar {
            self.mudancas_com_a_troca(nome)?
        } else {
            Vec::new()
        };
        let (perfil, aviso) = match &self.pasta {
            Some(pasta) => (
                self.catalogo
                    .incluir_e_gravar(perfil, pasta)
                    .map_err(|e| texto_do_erro_do_catalogo(&e))?,
                "",
            ),
            None => (
                self.catalogo
                    .salvar(perfil)
                    .map_err(|e| texto_do_erro_do_catalogo(&e))?,
                " Não achei a pasta de configuração: vale só até fechar o programa.",
            ),
        };
        self.importacao = None;
        let nome = perfil.identificacao.nome.clone();
        self.usar(perfil)?;
        self.resultado = if trocar {
            format!(
                "Máquina do perfil \"{nome}\" trocada. {} Use \"Verificar\" para conferir o projeto.{aviso}",
                texto_depois_da_troca(&mudancas)
            )
        } else {
            format!(
                "Máquina importada no perfil novo \"{nome}\". Use \"Verificar\" para conferir o projeto.{aviso}"
            )
        };
        Ok(())
    }

    /// A máquina do perfil escolhido agora, pronta para gravar. O texto é conferido aqui, antes de escolher
    /// o arquivo.
    pub fn maquina_para_salvar(&self) -> Result<MaquinaParaSalvar, String> {
        Ok(MaquinaParaSalvar {
            nome: self.nome_da_maquina(),
            texto: arquivo_da_maquina(self.perfil()).map_err(|e| e.to_string())?,
        })
    }
}

/// A máquina e o nome dela, fixados juntos antes do diálogo do sistema: quem trocar de perfil com ele
/// aberto não troca o que vai para o arquivo.
pub struct MaquinaParaSalvar {
    nome: String,
    texto: String,
}

impl MaquinaParaSalvar {
    /// Grava no arquivo escolhido. Com erro, o arquivo que estava no lugar continua lá.
    pub fn gravar(&self, caminho: &Path) -> Result<PathBuf, String> {
        let caminho = com_extensao(caminho.to_path_buf());
        crate::tabelas_disco::gravar_atomico(&caminho, self.texto.as_bytes())
            .map_err(|e| format!("não deu para gravar «{}»: {e}", caminho.display()))?;
        Ok(caminho)
    }
}

// ------------------------------------------------------------------------------------------
// Ligação com a janela.
// ------------------------------------------------------------------------------------------

/// Escreve a linha "Máquina CNC" do perfil escolhido.
pub fn espelhar_maquina(app: &Janela, t: &TelaDeExportacao) {
    let g = app.global::<Exportacao>();
    let (selo, detalhe) = linha_da_maquina(t.perfil());
    g.set_maquina_selo(selo.into());
    g.set_maquina_detalhe(detalhe.into());
    g.set_maquina_gcode_desligado(aviso_do_gcode(t.perfil()).into());
}

fn mostrar_destino(app: &Janela, t: &TelaDeExportacao, nome: &str) {
    let g = app.global::<Exportacao>();
    let (destino, situacao) = t.destino_do_nome(nome);
    g.set_imp_destino(destino);
    g.set_imp_situacao(situacao.into());
}

/// Lê o arquivo e abre a janela com o resumo, ou com o motivo da recusa.
fn abrir_importacao(app: &Janela, t: &mut TelaDeExportacao, caminho: &Path) {
    let g = app.global::<Exportacao>();
    match t.abrir_maquina(caminho) {
        Ok(arquivo) => {
            let nome = arquivo.nome.trim().to_owned();
            let ferramentas: Vec<FerramentaDaMaquina> = arquivo
                .maquina
                .ferramentas
                .iter()
                .map(linha_da_ferramenta)
                .collect();
            g.set_imp(resumo_do_arquivo(arquivo));
            g.set_imp_ferramentas(ModelRc::new(VecModel::from(ferramentas)));
            g.set_imp_nome(nome.as_str().into());
            mostrar_destino(app, t, &nome);
        }
        Err(motivo) => {
            g.set_imp(ResumoDaMaquina {
                erro: motivo.into(),
                ..ResumoDaMaquina::default()
            });
            g.set_imp_ferramentas(ModelRc::default());
        }
    }
    g.set_importando_maquina(true);
}

fn aceitar_importacao(
    app: &Janela,
    t: &mut TelaDeExportacao,
    projeto: ProjetoDaPrevia<'_>,
    nome: &str,
    trocar: bool,
) {
    let g = app.global::<Exportacao>();
    match t.aceitar_maquina(nome, trocar) {
        Ok(()) => {
            g.set_importando_maquina(false);
            carregar_edicao(app, t, projeto, None);
            // A importação cria ou troca o perfil em uso: a marca digitada sai do editor.
            limpar_teste(app);
        }
        // A janela continua aberta, para tentar de novo ou desistir.
        Err(motivo) => {
            let (destino, situacao) = t.destino_do_nome(nome);
            g.set_imp_destino(destino);
            g.set_imp_situacao(format!("Não foi importada: {motivo}.\n{situacao}").into());
        }
    }
}

/// Um caminho vindo do ambiente no lugar do diálogo (só nas compilações de teste).
pub(crate) fn caminho_de_teste(variavel: &str) -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os(variavel)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

async fn escolher_maquina() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_MAQUINA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Importar máquina")
        .add_filter("Máquina Axiordos", &[EXTENSAO])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

async fn escolher_destino_da_maquina(nome: String) -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_MAQUINA_SAIDA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Salvar máquina em arquivo")
        .add_filter("Máquina Axiordos", &[EXTENSAO])
        .set_file_name(format!("{}.{EXTENSAO}", sanear_nome(&nome)))
        .save_file()
        .await
        .map(|a| a.path().to_path_buf())
}

/// Roda um diálogo do sistema sem travar o laço de eventos, com a trava `ocupado` de "Exportar…": um
/// diálogo por vez, no programa inteiro.
pub(crate) fn com_dialogo(
    ctx: &Ctx,
    escolha: impl Future<Output = Option<PathBuf>> + 'static,
    depois: impl FnOnce(&Ctx, PathBuf) + 'static,
) {
    if ctx.com_estado(|e| e.dialogo.is_some()).unwrap_or(true) || ctx.ocupado.replace(true) {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let caminho = escolha.await;
        ctx2.ocupado.set(false);
        if let Some(caminho) = caminho {
            depois(&ctx2, caminho);
        }
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

/// Liga os callbacks da máquina (a tela fica em `ui/exportacao.slint`).
pub fn ligar(ctx: &Ctx, tela: &Compartilhada) {
    let Some(app) = ctx.app.upgrade() else { return };
    let g = app.global::<Exportacao>();
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_maquina(move || {
            let tela = tela.clone();
            com_dialogo(&ctx, escolher_maquina(), move |ctx, caminho| {
                agir(ctx, &tela, |app, t, _| abrir_importacao(app, t, &caminho));
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        app.global::<CaminhoUi>().on_abrir(move || {
            // O diálogo de arquivo do sistema não bloqueia a janela em todos os sistemas: a máquina que a pessoa
            // está escolhendo abriria o resumo por baixo desta janela.
            if ctx.ocupado.get() {
                return;
            }
            agir(&ctx, &tela, |app, t, e| {
                caminho_ui::abrir(app, e, t.perfil())
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_nome_mudou(move |nome| {
            agir(&ctx, &tela, |app, t, _| mostrar_destino(app, t, &nome));
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_aceitar(move |nome, trocar| {
            agir(&ctx, &tela, |app, t, e| {
                aceitar_importacao(app, t, ProjetoDaPrevia::do_estado(e), &nome, trocar);
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_importar_cancelar(move || {
            agir(&ctx, &tela, |app, t, _| {
                t.importacao = None;
                app.global::<Exportacao>().set_importando_maquina(false);
            });
        });
    }
    {
        let (ctx, tela) = (ctx.clone(), tela.clone());
        g.on_salvar_maquina(move || {
            // O nome e o conteúdo saem do mesmo perfil, antes do diálogo.
            let mut pronta = None;
            agir(&ctx, &tela, |_, t, _| match t.maquina_para_salvar() {
                Ok(m) => pronta = Some(m),
                Err(motivo) => t.resultado = format!("A máquina não foi salva: {motivo}."),
            });
            let Some(maquina) = pronta else { return };
            let tela = tela.clone();
            let escolha = escolher_destino_da_maquina(maquina.nome.clone());
            com_dialogo(&ctx, escolha, move |ctx, c| {
                // Na linha do resultado, que está sempre à vista (a mensagem do editor fica fora da rolagem).
                agir(ctx, &tela, |_, t, _| {
                    t.resultado = match maquina.gravar(&c) {
                        Ok(onde) => format!("Máquina salva em {}.", onde.display()),
                        Err(motivo) => format!("A máquina não foi salva: {motivo}."),
                    };
                });
            });
        });
    }
    if cfg!(debug_assertions) {
        preparar_captura(ctx, tela);
    }
}

/// O índice do perfil de exemplo de CNC, pelo nome (não pela posição: os perfis novos de fábrica
/// vêm depois dele). `None` se o catálogo não o tem.
fn indice_do_exemplo(t: &TelaDeExportacao) -> Option<usize> {
    t.catalogo
        .todos()
        .iter()
        .position(|p| p.identificacao.nome == fabricacao::perfil::NOME_DO_EXEMPLO_DE_CNC)
}

/// Só nas compilações de teste, para as capturas sob Xvfb: `AXIORDOS_TESTE_EXPORTACAO=exemplo` escolhe o
/// perfil de exemplo; `=importar` abre o resumo do arquivo de `AXIORDOS_TESTE_MAQUINA`; `=importada`
/// também o aceita e confere o projeto; `=editar` faz isso e abre o editor do perfil.
/// `=perfil` escolhe o perfil de nome `AXIORDOS_TESTE_PERFIL` e confere o projeto; `=perfil-editar`
/// faz isso e abre o editor. Nome que não existe no catálogo: não faz nada. `AXIORDOS_TESTE_ABA` (número)
/// põe a aba do editor antes de tudo; ausente ou inválido, não faz nada.
fn preparar_captura(ctx: &Ctx, tela: &Compartilhada) {
    let Ok(modo) = std::env::var("AXIORDOS_TESTE_EXPORTACAO") else {
        return;
    };
    agir(ctx, tela, |app, t, e| {
        // `AXIORDOS_TESTE_ABA` (número da aba do editor) vem antes do resto; ausente ou inválido, não faz nada.
        if let Some(aba) = std::env::var("AXIORDOS_TESTE_ABA")
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
        {
            app.global::<Exportacao>().set_aba(aba);
        }
        let projeto = ProjetoDaPrevia::do_estado(e);
        let maquina = caminho_de_teste("AXIORDOS_TESTE_MAQUINA");
        match (modo.as_str(), maquina) {
            ("exemplo", _) => {
                if let Some(i) = indice_do_exemplo(t)
                    && t.escolher(i).is_ok()
                {
                    carregar_edicao(app, t, projeto, None);
                    t.verificar(projeto.projeto);
                }
            }
            ("perfil" | "perfil-editar", _) => {
                let nome = std::env::var("AXIORDOS_TESTE_PERFIL").unwrap_or_default();
                let indice = t
                    .catalogo
                    .todos()
                    .iter()
                    .position(|p| p.identificacao.nome == nome);
                if let Some(i) = indice
                    && t.escolher(i).is_ok()
                {
                    carregar_edicao(app, t, projeto, None);
                    t.verificar(projeto.projeto);
                    app.global::<Exportacao>()
                        .set_editando(modo == "perfil-editar");
                }
            }
            ("importar", Some(caminho)) => abrir_importacao(app, t, &caminho),
            ("importada" | "editar", Some(caminho)) => {
                abrir_importacao(app, t, &caminho);
                let nome = app.global::<Exportacao>().get_imp_nome();
                aceitar_importacao(app, t, projeto, &nome, t.destino_do_nome(&nome).0 == 1);
                t.verificar(projeto.projeto);
                app.global::<Exportacao>().set_editando(modo == "editar");
            }
            _ => {}
        }
        caminho_ui::preparar_captura(app, e, t.perfil());
    });
}

#[cfg(test)]
mod testes {
    use super::*;
    use fabricacao::Nivel;
    use fabricacao::perfis_da_empresa::CatalogoDePerfis;
    use modelo::{
        Ambiente, Chapa, Fitas, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial,
        Transformacao, Veio,
    };
    use serde_json::Value;

    const GENERICA: &str = include_str!("../../fabricacao/tests/dados/maquina-generica.axmaq");

    fn pasta_temp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-maq-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("pasta de teste");
        p
    }

    /// Grava o arquivo genérico com uma mudança (sem o exemplo de saída, que é da máquina original).
    fn arquivo_com(pasta: &Path, mudar: impl FnOnce(&mut Value)) -> PathBuf {
        let mut json: Value = serde_json::from_str(GENERICA).expect("json");
        json.as_object_mut()
            .expect("objeto")
            .remove("exemplo_de_saida");
        mudar(&mut json);
        let caminho = pasta.join("maquina.axmaq");
        std::fs::write(&caminho, json.to_string()).expect("grava");
        caminho
    }

    #[test]
    fn o_exemplo_de_cnc_se_acha_pelo_nome() {
        // Com os perfis de fábrica, o exemplo é o de índice 3.
        let t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        assert_eq!(indice_do_exemplo(&t), Some(3));

        // Um perfil duplicado vai para o fim da lista; o exemplo continua achado pelo nome.
        let mut c = CatalogoDePerfis::novo();
        let primeiro = fabricacao::perfis_de_fabrica()[0]
            .identificacao
            .nome
            .clone();
        c.duplicar(&primeiro, "Zeta").expect("duplicar");
        let t = TelaDeExportacao::nova(c, None);
        assert_eq!(t.rotulos().len(), 7);
        assert_eq!(indice_do_exemplo(&t), Some(3));
    }

    /// Duas peças planas, sem furo: um projeto que passa na conferência com qualquer máquina.
    fn projeto_de_pecas() -> Projeto {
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
            for nome in ["Base", "Tampo"] {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: Some(nome.into()),
                    origem: Origem::Manual,
                    papel: Papel::Base,
                    comprimento: mm(600),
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

    fn tela(pasta: &Path) -> TelaDeExportacao {
        TelaDeExportacao::nova(CatalogoDePerfis::novo(), Some(pasta.join("perfis")))
    }

    #[test]
    fn importar_cria_grava_e_escolhe_o_perfil() {
        let raiz = pasta_temp("criar");
        let caminho = arquivo_com(&raiz, |_| {});
        let mut t = tela(&raiz);
        assert_eq!(linha_da_maquina(t.perfil()), ("", String::new()));
        t.abrir_maquina(&caminho).expect("lê");
        // Nada foi gravado nem mudou antes do "Importar".
        assert!(!raiz.join("perfis").exists());
        assert_eq!(t.rotulos().len(), 6);
        assert_eq!(t.destino_do_nome("Router").0, 0);
        t.aceitar_maquina("Router", false).expect("importa");
        assert_eq!(t.nome_do_perfil(), "Router");
        assert!(t.resultado.contains("Router"));
        let lido = CatalogoDePerfis::carregar_de(&raiz.join("perfis"));
        assert_eq!(lido.empresa(), [t.perfil().clone()]);
        let (selo, texto) = linha_da_maquina(t.perfil());
        assert_eq!(selo, "NÃO VALIDADA");
        assert_eq!(
            texto,
            "Máquina genérica · Mesa 2750 × 1850 mm · 5 ferramentas · troca automática"
        );
        // Aceitar duas vezes não importa duas vezes.
        assert!(t.aceitar_maquina("Router 2", false).is_err());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn nome_que_existe_so_troca_com_a_confirmacao_e_o_de_fabrica_nunca() {
        let raiz = pasta_temp("trocar");
        let caminho = arquivo_com(&raiz, |_| {});
        let mut t = tela(&raiz);
        t.duplicar("Serraria").expect("duplica");
        t.escolher(0).expect("volta ao primeiro");
        t.abrir_maquina(&caminho).expect("lê");
        assert_eq!(t.destino_do_nome("serraria").0, 1);
        assert_eq!(t.destino_do_nome("Lista OpenCutList").0, 2);
        assert_eq!(t.destino_do_nome(" ").0, 2);
        assert!(t.aceitar_maquina("serraria", false).is_err());
        assert!(t.aceitar_maquina("Lista OpenCutList", true).is_err());
        assert!(t.perfil().maquina.is_none(), "nada mudou");
        t.aceitar_maquina("serraria", true).expect("troca");
        assert_eq!(t.nome_do_perfil(), "Serraria");
        assert!(t.perfil().maquina.is_some());
        let lido = CatalogoDePerfis::carregar_de(&raiz.join("perfis"));
        assert_eq!(lido.empresa(), [t.perfil().clone()]);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn a_troca_diz_antes_e_depois_o_que_muda_no_perfil() {
        let raiz = pasta_temp("mudancas");
        let caminho = arquivo_com(&raiz, |_| {});
        let mut t = tela(&raiz);
        t.escolher(2).expect("o Fornecedor padrão");
        t.duplicar("Serraria").expect("duplica");
        t.abrir_maquina(&caminho).expect("lê");
        let plano = "O plano de corte passa de serra para arranjo com fresa de 6 mm";
        let (destino, antes) = t.destino_do_nome("Serraria");
        assert_eq!(destino, 1);
        assert!(antes.contains(plano) && antes.contains("G-code"), "{antes}");
        assert!(!antes.contains("rasgo"), "só o que muda: {antes}");
        assert!(antes.contains("escreva outro nome"), "{antes}");
        t.aceitar_maquina("Serraria", true).expect("troca");
        assert!(t.resultado.contains(plano), "{}", t.resultado);
        assert!(t.resultado.contains("G-code"), "{}", t.resultado);
        // De novo no mesmo perfil: agora só a máquina muda, e a tela diz isso.
        t.abrir_maquina(&caminho).expect("lê");
        let (destino, antes) = t.destino_do_nome("Serraria");
        assert_eq!(destino, 1);
        assert!(antes.contains("o resto fica como está"), "{antes}");
        assert!(!antes.contains("também muda"), "{antes}");
        assert!(antes.contains("escreva outro nome"), "{antes}");
        t.aceitar_maquina("Serraria", true).expect("troca");
        assert!(t.resultado.contains("ficou como estava"), "{}", t.resultado);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn trocar_de_perfil_com_o_dialogo_aberto_nao_troca_a_maquina_salva() {
        let raiz = pasta_temp("fixa");
        let caminho = arquivo_com(&raiz, |j| j["nome"] = "Router nova".into());
        let mut t = tela(&raiz);
        t.abrir_maquina(&caminho).expect("lê");
        t.aceitar_maquina("Router", false).expect("importa");
        let maquina = t.maquina_para_salvar().expect("pronta");
        t.escolher(3).expect("o de exemplo");
        assert_eq!(maquina.nome, "Router nova");
        let salvo = maquina.gravar(&raiz.join("salva")).expect("grava");
        let lido = t.abrir_maquina(&salvo).expect("lê");
        assert_eq!(lido.nome, "Router nova");
        assert!(!lido.maquina.de_exemplo);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn falha_ao_gravar_nao_muda_perfil_catalogo_nem_disco() {
        let raiz = pasta_temp("falha");
        let caminho = arquivo_com(&raiz, |_| {});
        // Um arquivo no lugar da pasta de perfis: não há como gravar.
        std::fs::write(raiz.join("perfis"), "x").expect("arquivo");
        let mut t = tela(&raiz);
        let antes = (t.rotulos(), t.nome_do_perfil().to_owned());
        t.abrir_maquina(&caminho).expect("lê");
        let erro = t.aceitar_maquina("Router", false).expect_err("sem disco");
        assert!(erro.contains("gravar"), "{erro}");
        assert_eq!((t.rotulos(), t.nome_do_perfil().to_owned()), antes);
        assert_eq!(
            std::fs::read_to_string(raiz.join("perfis")).expect("lê"),
            "x"
        );
        // O arquivo continua à espera: resolvido o disco, dá para aceitar.
        std::fs::remove_file(raiz.join("perfis")).expect("tira");
        t.aceitar_maquina("Router", false).expect("agora grava");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn arquivo_ruim_grande_ou_de_furadeira_e_recusado_e_nada_fica_guardado() {
        let raiz = pasta_temp("ruim");
        let mut t = tela(&raiz);
        let recusa = |t: &mut TelaDeExportacao, c: &Path, trecho: &str| {
            let erro = t.abrir_maquina(c).expect_err("recusado");
            assert!(erro.contains(trecho), "{erro}");
            assert!(t.aceitar_maquina("X", false).is_err());
        };
        recusa(&mut t, &raiz.join("nao-existe.axmaq"), "não deu para ler");
        recusa(&mut t, &raiz, "não é um arquivo");
        let ruim = raiz.join("ruim.axmaq");
        std::fs::write(&ruim, "{").expect("grava");
        recusa(&mut t, &ruim, "estragado");
        // Esparso, de 8 GB: a leitura para no limite.
        let grande = raiz.join("grande.axmaq");
        let f = File::create(&grande).expect("cria");
        f.set_len(8 << 30).expect("tamanho");
        assert_eq!(ler_limitado(&grande).expect("lê").len(), TAMANHO_MAXIMO + 1);
        recusa(&mut t, &grande, "1 MB");
        let furadeira = arquivo_com(&raiz, |j| {
            let f = j["maquina"]["ferramentas"].as_array_mut().expect("lista");
            f.retain(|f| f["tipo"] == "broca");
        });
        recusa(&mut t, &furadeira, "fresa de contorno");
        let baixa = arquivo_com(&raiz, |j| {
            j["maquina"]["mesa"]["altura_segura"] = 1.5_f64.into();
        });
        recusa(&mut t, &baixa, "o mínimo é 2 mm");
        assert_eq!(t.rotulos().len(), 6);
        assert!(!raiz.join("perfis").exists());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn resumo_avisa_exemplo_troca_manual_e_o_que_o_autoteste_nao_julga() {
        let raiz = pasta_temp("resumo");
        let mut t = tela(&raiz);
        let limpo = resumo_do_arquivo(t.abrir_maquina(&arquivo_com(&raiz, |_| {})).expect("lê"));
        assert!(limpo.alertas.is_empty());
        assert!(limpo.identificacao.contains("Comando: não informado"));
        let caminho = arquivo_com(&raiz, |j| {
            j["comando"] = "Comando X".into();
            j["maquina"]["de_exemplo"] = true.into();
            j["maquina"]["troca_automatica"] = false.into();
            let inicio = j["maquina"]["gcode"]["inicio"].as_array_mut();
            inicio.expect("lista").push("M10".into());
        });
        let r = resumo_do_arquivo(t.abrir_maquina(&caminho).expect("lê"));
        assert!(r.alertas.contains("exemplo") && r.alertas.contains("PF004"));
        assert!(r.identificacao.contains("Comando: Comando X"));
        assert!(r.mesa.contains("troca manual"));
        assert!(
            r.alertas.contains("Autoteste:") && r.alertas.contains("M10"),
            "{}",
            r.alertas
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn salvar_a_maquina_do_exemplo_e_importar_de_volta_nao_grava_gcode() {
        let raiz = pasta_temp("salvar");
        let mut t = tela(&raiz);
        assert!(t.maquina_para_salvar().is_err(), "sem máquina");
        t.escolher(3).expect("o de exemplo");
        assert!(linha_da_maquina(t.perfil()).0.contains("EXEMPLO"));
        let caminho = t
            .maquina_para_salvar()
            .and_then(|m| m.gravar(&raiz.join("modelo")))
            .expect("salva");
        assert_eq!(caminho, raiz.join("modelo.axmaq"));
        let nome = t.abrir_maquina(&caminho).expect("lê").nome.clone();
        t.aceitar_maquina(&nome, false).expect("importa");
        let projeto = projeto_de_pecas();
        t.verificar(&projeto);
        t.ciente_todos();
        assert!(
            t.linhas()
                .iter()
                .any(|l| l.codigo == "PF005" && l.nivel == Nivel::Erro)
        );
        t.exportar(&projeto, &raiz.join("saida"), "2026-12-22");
        assert!(t.resultado.contains("parcial"), "{}", t.resultado);
        let pasta = std::fs::read_dir(raiz.join("saida"))
            .expect("saída")
            .next()
            .expect("uma pasta")
            .expect("pasta")
            .path();
        assert!(pasta.join("lista.csv").exists() && !pasta.join("cnc").exists());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn ciencia_a_todos_diz_quantos_avisos_do_gcode_faltaram_e_por_que() {
        let raiz = pasta_temp("ciencia");
        let mut t = tela(&raiz);
        t.abrir_maquina(&arquivo_com(&raiz, |_| {})).expect("lê");
        t.aceitar_maquina("Router", false).expect("importa");
        let projeto = projeto_de_pecas();
        t.verificar(&projeto);
        let erros: Vec<_> = t
            .linhas()
            .iter()
            .filter(|l| l.nivel == Nivel::Erro)
            .collect();
        assert!(erros.is_empty(), "{erros:?}");
        t.ciente_todos();
        let (pode, texto) = t.situacao(&projeto);
        assert!(!pode);
        assert!(
            texto.contains("1 aviso do G-code") && texto.contains("não foi validado"),
            "{texto}"
        );
        let i = t
            .linhas()
            .iter()
            .position(|l| l.codigo == "GC002")
            .expect("GC002 na lista");
        assert!(!t.linhas()[i].aceito);
        t.ciente(i, true);
        assert!(t.situacao(&projeto).0, "{:?}", t.situacao(&projeto));
        t.exportar(&projeto, &raiz.join("saida"), "2026-12-22");
        assert!(!t.resultado.contains("parcial"), "{}", t.resultado);
        assert!(t.resultado.contains("não foi validado"), "{}", t.resultado);
        let _ = std::fs::remove_dir_all(&raiz);
    }

    // --------------------------------------------------------------------------------------
    // A janela de importar máquina de verdade, sem desenhar (o molde é o de `perfil_arquivo_ui`).
    // --------------------------------------------------------------------------------------

    /// Y do meio do campo "Nome do perfil" na janela de importar máquina, em 1366x768 (o campo vai de 558 a 593).
    const CLIQUE_NOME_Y: f32 = 576.0;

    struct Plataforma(std::time::Instant);

    impl slint::platform::Platform for Plataforma {
        fn create_window_adapter(
            &self,
        ) -> Result<std::rc::Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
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
    fn teclado_na_janela_de_importar_maquina() {
        use slint::platform::Key;
        use std::cell::Cell;
        use std::rc::Rc;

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

        let escolheu = Rc::new(Cell::new(0));
        {
            let escolheu = escolheu.clone();
            g.on_escolher_perfil(move |_| escolheu.set(escolheu.get() + 1));
        }
        let cancelou = Rc::new(Cell::new(0));
        {
            let cancelou = cancelou.clone();
            g.on_importar_cancelar(move || cancelou.set(cancelou.get() + 1));
        }

        g.set_importando_maquina(true);
        g.set_imp_destino(0);
        g.set_imp_nome("Router".into());
        assentar(&app);

        // Um clique no campo do nome põe o foco nele. Y no meio do campo, em 1366x768.
        clique(&app, 600.0, CLIQUE_NOME_Y);
        tecla(&app, Key::Tab);
        tecla(&app, "z");
        assert_eq!(
            g.get_imp_nome().as_str(),
            "Routerz",
            "o Tab e a letra não chegaram ao campo do nome"
        );
        assert_eq!(
            g.get_perfil_indice(),
            4,
            "o Tab ou a letra trocaram o perfil"
        );
        assert_eq!(escolheu.get(), 0, "o seletor recebeu o teclado");

        // O Esc cancela a janela, uma vez.
        tecla(&app, Key::Escape);
        assert_eq!(cancelou.get(), 1, "o Esc não cancelou a janela");

        // Fechada a janela, a seta para baixo não troca o perfil.
        g.set_importando_maquina(false);
        assentar(&app);
        tecla(&app, Key::DownArrow);
        assert_eq!(
            g.get_perfil_indice(),
            4,
            "a seta trocou o perfil depois de fechar a janela"
        );
        // O foco voltou ao lugar certo: o Tab vai ao Perfil, e aí a seta troca o perfil.
        tecla(&app, Key::Tab);
        tecla(&app, Key::DownArrow);
        assert_eq!(
            g.get_perfil_indice(),
            5,
            "o Tab não foi ao Perfil depois de fechar a janela"
        );

        // A janela de recusa (arquivo que não serve): o teclado também não sai dela.
        g.set_perfil_indice(4);
        g.set_imp(ResumoDaMaquina {
            erro: "arquivo recusado".into(),
            ..Default::default()
        });
        g.set_importando_maquina(true);
        assentar(&app);
        tecla(&app, Key::DownArrow);
        tecla(&app, Key::Tab);
        tecla(&app, Key::DownArrow);
        assert_eq!(
            g.get_perfil_indice(),
            4,
            "a seta trocou o perfil com a janela de recusa aberta"
        );
        tecla(&app, Key::Escape);
        assert_eq!(cancelou.get(), 2, "o Esc não cancelou a janela de recusa");
    }
}
