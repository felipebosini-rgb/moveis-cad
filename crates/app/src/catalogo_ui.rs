//! A tela do catálogo da empresa: o estado dela e a gravação do catálogo no disco.
//!
//! Toda a decisão (ler a planilha, conferir, calcular o que entra, muda e some) mora no pacote
//! `catalogo`; aqui só se guarda o que é da **tela** e do **disco**: o catálogo em uso, a
//! prévia pendente, os erros de uma planilha recusada. Nada disto toca no Slint, para dar para
//! testar sem janela; o espelho na interface fica em `main.rs`.
//!
//! O catálogo fica num arquivo `catalogo.json` ao lado da configuração do usuário (a mesma
//! pasta do programa), gravado por inteiro e trocado de uma vez (arquivo temporário e
//! renomear): uma queda no meio da gravação nunca deixa o catálogo pela metade.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use catalogo::empresa::{chave_do_sistema, e_marcenaria_app};
use catalogo::{
    CatalogoDaEmpresa, ErroPlanilha, PlanilhaLida, Previa, TipoDeItem, exportar, modelo_em_branco,
    planilha,
};
use modelo::{Material, RegraFuracao, TipoMaterial};

use crate::formato;

/// Nome do arquivo do catálogo na pasta do programa.
pub const ARQUIVO: &str = "catalogo.json";

/// Em que situação o item de uma linha está.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacao {
    /// Está no catálogo em uso (sem prévia aberta).
    NoCatalogo,
    Novo,
    Alterado,
    Removido,
}

/// Uma linha da lista da tela, já em texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaTela {
    pub tipo: &'static str,
    pub codigo: String,
    pub nome: String,
    pub detalhe: String,
    pub situacao: Situacao,
}

/// Uma planilha lida que espera a confirmação.
struct PreviaPendente {
    arquivo: String,
    lida: PlanilhaLida,
    previa: Previa,
}

/// O catálogo em uso e a tela dele.
pub struct EstadoDoCatalogo {
    /// O catálogo em uso (o que a biblioteca oferece).
    atual: CatalogoDaEmpresa,
    caminho: Option<PathBuf>,
    pub aberta: bool,
    pendente: Option<PreviaPendente>,
    erros: Vec<String>,
    /// O que aconteceu por último (lido, gravado, recusado), para a faixa da tela.
    mensagem: String,
    /// O arquivo do disco existe mas não pôde ser lido (estragado ou de versão mais nova):
    /// antes de gravar por cima, ele é guardado ao lado.
    arquivo_ilegivel: bool,
}

impl EstadoDoCatalogo {
    /// Lê o catálogo de `<pasta>/catalogo.json`. Sem pasta, sem arquivo ou com arquivo
    /// quebrado, o catálogo começa vazio; o arquivo quebrado **não é apagado** (só será
    /// trocado quando a pessoa aplicar uma planilha) e a tela explica.
    pub fn carregar(pasta: Option<&Path>) -> Self {
        let caminho = pasta.map(|p| p.join(ARQUIVO));
        let mut estado = EstadoDoCatalogo {
            atual: CatalogoDaEmpresa::default(),
            caminho,
            aberta: false,
            pendente: None,
            erros: Vec::new(),
            mensagem: String::new(),
            arquivo_ilegivel: false,
        };
        if let Some(c) = &estado.caminho {
            match std::fs::read_to_string(c) {
                Ok(texto) => match CatalogoDaEmpresa::de_json(&texto) {
                    Ok(catalogo) => estado.atual = catalogo,
                    Err(e) => {
                        estado.arquivo_ilegivel = true;
                        estado.mensagem = format!(
                            "Não foi possível ler o catálogo salvo ({e}). O arquivo foi mantido; \
                             importar uma planilha cria um catálogo novo e guarda o arquivo \
                             antigo ao lado (catalogo.json.anterior)."
                        );
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    estado.arquivo_ilegivel = true;
                    estado.mensagem = format!("Não foi possível ler o catálogo salvo: {e}");
                }
            }
        }
        estado
    }

    /// Um catálogo só na memória (testes e sessão sem pasta de configuração).
    #[cfg(test)]
    pub fn em_memoria(atual: CatalogoDaEmpresa) -> Self {
        EstadoDoCatalogo {
            atual,
            caminho: None,
            aberta: false,
            pendente: None,
            erros: Vec::new(),
            mensagem: String::new(),
            arquivo_ilegivel: false,
        }
    }

    pub fn catalogo(&self) -> &CatalogoDaEmpresa {
        &self.atual
    }

    pub fn mensagem(&self) -> &str {
        &self.mensagem
    }

    pub fn erros(&self) -> &[String] {
        &self.erros
    }

    /// Se há uma planilha lida esperando confirmação.
    pub fn tem_previa(&self) -> bool {
        self.pendente.is_some()
    }

    /// Se a prévia pendente muda alguma coisa.
    pub fn previa_muda_algo(&self) -> bool {
        self.pendente.as_ref().is_some_and(|p| !p.previa.e_vazia())
    }

    pub fn avisos(&self) -> Vec<String> {
        self.pendente
            .as_ref()
            .map(|p| p.lida.avisos.clone())
            .unwrap_or_default()
    }

    /// O nome do arquivo da planilha da prévia pendente.
    pub fn arquivo_da_previa(&self) -> &str {
        self.pendente.as_ref().map_or("", |p| p.arquivo.as_str())
    }

    pub fn abrir(&mut self) {
        self.aberta = true;
    }

    /// Fecha a tela e descarta uma prévia que ficou sem confirmar.
    pub fn fechar(&mut self) {
        self.aberta = false;
        self.pendente = None;
        self.erros.clear();
    }

    /// Descarta a prévia e os erros (a pessoa desistiu da planilha).
    pub fn descartar_previa(&mut self) {
        self.pendente = None;
        self.erros.clear();
        self.mensagem = "Planilha descartada. O catálogo não mudou.".into();
    }

    /// Lê os bytes de uma planilha. Tudo ou nada: ou vira a prévia, ou os erros (e o catálogo
    /// em uso não muda).
    pub fn ler_planilha(&mut self, nome_do_arquivo: &str, bytes: &[u8]) {
        self.pendente = None;
        self.erros.clear();
        // O acervo instalado (lido uma vez por processo): a coluna "Aparência" confere os ids nele.
        let acervo = crate::acervo_app::instalado().map(|a| a.manifesto_unido());
        match planilha::ler(bytes, &self.atual, acervo.as_ref()) {
            Ok(lida) => {
                let previa = Previa::entre(&self.atual, &lida.catalogo);
                self.mensagem = if previa.e_vazia() {
                    format!("{nome_do_arquivo}: nada mudou em relação ao catálogo em uso.")
                } else {
                    format!("{nome_do_arquivo}: confira o que muda e confirme para aplicar.")
                };
                self.pendente = Some(PreviaPendente {
                    arquivo: nome_do_arquivo.to_owned(),
                    lida,
                    previa,
                });
            }
            Err(erro) => {
                self.erros = erros_em_texto(&erro);
                self.mensagem = format!(
                    "{nome_do_arquivo}: a planilha foi recusada inteira; nada mudou no catálogo."
                );
            }
        }
    }

    /// Aplica a prévia pendente: grava o catálogo novo no disco e só então passa a usá-lo. Se
    /// a gravação falha, o catálogo em uso **não muda** e a prévia continua pendente.
    pub fn aplicar(&mut self) -> Result<(), String> {
        let Some(pendente) = self.pendente.as_ref() else {
            return Err("Não há planilha esperando confirmação.".into());
        };
        let novo = pendente.lida.catalogo.clone();
        if let Some(c) = &self.caminho {
            gravar(c, &novo, self.arquivo_ilegivel).map_err(|e| {
                let m = format!("Não foi possível gravar o catálogo: {e}");
                self.mensagem = m.clone();
                m
            })?;
            self.arquivo_ilegivel = false;
        }
        let previa = self.pendente.take().map(|p| p.previa).unwrap_or_default();
        self.atual = novo;
        self.mensagem = format!(
            "Catálogo atualizado: {} novos, {} alterados, {} removidos.{}",
            previa.novos.len(),
            previa.alterados.len(),
            previa.removidos.len(),
            if self.caminho.is_none() {
                " Atenção: não há pasta de configuração, então o catálogo vale só nesta sessão."
            } else {
                ""
            }
        );
        Ok(())
    }

    /// "12 chapas · 3 fitas · 9 ferragens".
    pub fn resumo(&self) -> String {
        resumo_do_catalogo(&self.atual)
    }

    /// O resumo da prévia: "3 novos · 1 alterado · 0 removidos · 12 iguais".
    pub fn resumo_da_previa(&self) -> String {
        let Some(p) = &self.pendente else {
            return String::new();
        };
        let (n, a, r) = (
            p.previa.novos.len(),
            p.previa.alterados.len(),
            p.previa.removidos.len(),
        );
        format!(
            "{n} {} · {a} {} · {r} {} · {} {}",
            if n == 1 { "novo" } else { "novos" },
            if a == 1 { "alterado" } else { "alterados" },
            if r == 1 { "removido" } else { "removidos" },
            p.previa.iguais,
            if p.previa.iguais == 1 {
                "igual"
            } else {
                "iguais"
            },
        )
    }

    /// As linhas da lista: a prévia (novos, alterados, removidos) se há uma; senão o catálogo
    /// em uso.
    pub fn linhas(&self) -> Vec<LinhaTela> {
        if let Some(p) = &self.pendente {
            let mut linhas = Vec::new();
            for (lista, situacao) in [
                (&p.previa.novos, Situacao::Novo),
                (&p.previa.alterados, Situacao::Alterado),
                (&p.previa.removidos, Situacao::Removido),
            ] {
                for l in lista {
                    let detalhe = if situacao == Situacao::Alterado && !l.mudancas.is_empty() {
                        l.mudancas
                            .iter()
                            .map(String::as_str)
                            .map(texto_da_mudanca)
                            .collect::<Vec<_>>()
                            .join("; ")
                    } else {
                        // Novo entra pelo catálogo da planilha; removido sai do em uso.
                        let de_onde = if situacao == Situacao::Removido {
                            &self.atual
                        } else {
                            &p.lida.catalogo
                        };
                        detalhe_do_codigo(de_onde, &l.codigo)
                            .unwrap_or_else(|| format!("revisão {}", l.revisao))
                    };
                    linhas.push(LinhaTela {
                        tipo: l.tipo.nome(),
                        codigo: l.codigo.clone(),
                        nome: l.nome.clone(),
                        detalhe,
                        situacao,
                    });
                }
            }
            return linhas;
        }
        let mut linhas = Vec::new();
        for m in &self.atual.materiais {
            linhas.push(LinhaTela {
                tipo: if m.e_fita() {
                    TipoDeItem::Fita.nome()
                } else {
                    TipoDeItem::Chapa.nome()
                },
                codigo: m.codigo.clone(),
                nome: m.nome.clone(),
                detalhe: detalhe_do_material(m),
                situacao: Situacao::NoCatalogo,
            });
        }
        for i in &self.atual.itens {
            linhas.push(LinhaTela {
                tipo: TipoDeItem::Ferragem.nome(),
                codigo: i.codigo.clone(),
                nome: i.nome.clone(),
                detalhe: detalhe_da_ferragem(i),
                situacao: Situacao::NoCatalogo,
            });
        }
        linhas
    }

    /// Os bytes do modelo de planilha em branco.
    pub fn modelo_em_branco() -> Vec<u8> {
        modelo_em_branco()
    }

    /// Os bytes do catálogo em uso como planilha, e os avisos do que ela não carrega. Os avisos dos
    /// ajustes de aparência conferem o acervo instalado (o mesmo que a leitura usa).
    pub fn exportar(&self) -> (Vec<u8>, Vec<String>) {
        let acervo = crate::acervo_app::instalado().map(|a| a.manifesto_unido());
        exportar(&self.atual, acervo.as_ref())
    }

    pub fn definir_mensagem(&mut self, texto: impl Into<String>) {
        self.mensagem = texto.into();
    }
}

/// Os erros da planilha, uma frase cada.
fn erros_em_texto(erro: &ErroPlanilha) -> Vec<String> {
    match erro {
        ErroPlanilha::Linhas { erros, omitidos } => {
            let mut v: Vec<String> = erros.iter().map(ToString::to_string).collect();
            if *omitidos > 0 {
                v.push(format!("… e mais {omitidos} erros."));
            }
            v
        }
        outro => vec![outro.to_string()],
    }
}

fn nome_do_modelo(regra: &RegraFuracao) -> &'static str {
    match regra {
        RegraFuracao::Minifix(_) => "minifix",
        RegraFuracao::Cavilha(_) => "cavilha",
        RegraFuracao::ParafusoMontagem(_) => "parafuso de montagem",
        RegraFuracao::DobradicaCaneco(_) => "dobradiça de caneco",
        RegraFuracao::CorredicaTelescopica(_) => "corrediça telescópica",
        RegraFuracao::SuportePrateleira(_) => "suporte de prateleira",
        RegraFuracao::Puxador(_) => "puxador",
        RegraFuracao::Pistao(_) => "pistão",
        RegraFuracao::Trilho(_) => "trilho de porta de correr",
        RegraFuracao::TuboCabideiro(_) => "tubo de cabideiro",
        RegraFuracao::SuporteCabideiro(_) => "suporte de cabideiro",
        RegraFuracao::SemUsinagem => "sem usinagem (roldanas)",
        RegraFuracao::DobradicaDeLigacao(_) => "dobradiça de ligação",
        RegraFuracao::FerragemDeCanto(_) => "ferragem de canto",
    }
}

/// A descrição de um item do catálogo (material ou ferragem) pelo código, com os códigos dele em
/// outros sistemas.
fn detalhe_do_codigo(c: &CatalogoDaEmpresa, codigo: &str) -> Option<String> {
    let (base, codigos) = if let Some(m) = c.material(codigo) {
        (detalhe_do_material(m), &m.codigos_externos)
    } else {
        let i = c.item(codigo)?;
        (detalhe_da_ferragem(i), &i.codigos_externos)
    };
    Some(match codigos_do_item_texto(codigos) {
        Some(texto) => format!("{base} · códigos: {texto}"),
        None => base,
    })
}

/// Os códigos de um item em outros sistemas, em ordem de sistema (pela chave), como "Leo (SP) L-1".
/// O Marcenaria App aparece com o nome dele. `None` se o item não tem nenhum.
fn codigos_do_item_texto(codigos: &BTreeMap<String, String>) -> Option<String> {
    let mut pares: Vec<(&String, &String)> = codigos
        .iter()
        .filter(|(_, codigo)| !codigo.trim().is_empty())
        .collect();
    if pares.is_empty() {
        return None;
    }
    pares.sort_by(|(a, _), (b, _)| {
        chave_do_sistema(a)
            .cmp(&chave_do_sistema(b))
            .then_with(|| a.cmp(b))
    });
    Some(
        pares
            .iter()
            .map(|(sistema, codigo)| format!("{} {codigo}", nome_do_sistema(sistema)))
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// O nome de um sistema como a pessoa o lê (o Marcenaria App tem o nome dele).
fn nome_do_sistema(sistema: &str) -> &str {
    if e_marcenaria_app(&chave_do_sistema(sistema)) {
        "Marcenaria App"
    } else {
        sistema
    }
}

/// Uma mudança da prévia como a pessoa a lê: o código de um sistema sai como "código em Leo (SP)",
/// e não como o nome técnico do campo (`codigos_externos.Leo (SP)`).
fn texto_da_mudanca(mudanca: &str) -> String {
    match mudanca
        .strip_prefix("codigos_externos.")
        .and_then(|resto| resto.split_once(": "))
    {
        Some((sistema, troca)) => format!("código em {}: {troca}", nome_do_sistema(sistema)),
        None => mudanca.to_owned(),
    }
}

fn detalhe_da_ferragem(i: &modelo::ItemFerragem) -> String {
    format!(
        "{} · {} · revisão {}{}",
        nome_do_modelo(&i.regra),
        i.unidade,
        i.revisao,
        if i.conferido_em.is_some() {
            " · furação conferida"
        } else {
            " · furação NÃO conferida"
        }
    )
}

fn detalhe_do_material(m: &Material) -> String {
    match &m.tipo {
        TipoMaterial::Chapa {
            espessura,
            comprimento,
            largura,
            tem_veio,
            ..
        } => format!(
            "{} mm · {} × {} mm · {} · revisão {}",
            formato::mm(espessura.mm()),
            formato::mm(comprimento.mm()),
            formato::mm(largura.mm()),
            if *tem_veio { "com veio" } else { "sem veio" },
            m.revisao
        ),
        TipoMaterial::Fita {
            largura, espessura, ..
        } => format!(
            "{} × {} mm · revisão {}",
            formato::mm(largura.mm()),
            espessura.mm().to_string().replace('.', ","),
            m.revisao
        ),
        TipoMaterial::Outro => format!("revisão {}", m.revisao),
    }
}

/// "12 chapas · 3 fitas · 9 ferragens".
pub fn resumo_do_catalogo(c: &CatalogoDaEmpresa) -> String {
    let (chapas, fitas) = (c.chapas().count(), c.fitas().count());
    let ferragens = c.itens.len();
    let plural =
        |n: usize, um: &str, varios: &str| format!("{n} {}", if n == 1 { um } else { varios });
    format!(
        "{} · {} · {}",
        plural(chapas, "chapa", "chapas"),
        plural(fitas, "fita", "fitas"),
        plural(ferragens, "ferragem", "ferragens")
    )
}

/// Grava um arquivo por inteiro e de uma vez: escreve num temporário ao lado, força para o disco
/// e troca o nome. Falhando, o temporário é apagado e o arquivo anterior fica como estava.
fn gravar_de_uma_vez(caminho: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta)?;
    }
    let mut nome = caminho.as_os_str().to_owned();
    nome.push(".tmp");
    let temporario = PathBuf::from(nome);
    let resultado = (|| {
        let mut f = std::fs::File::create(&temporario)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temporario, caminho)
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&temporario);
    }
    resultado
}

/// Grava o catálogo. Se o arquivo que está lá não pôde ser lido, guarda uma cópia dele em
/// `catalogo.json.anterior` antes de trocar (nada se perde por engano).
fn gravar(
    caminho: &Path,
    catalogo: &CatalogoDaEmpresa,
    guardar_o_anterior: bool,
) -> std::io::Result<()> {
    if guardar_o_anterior && caminho.is_file() {
        let mut nome = caminho.as_os_str().to_owned();
        nome.push(".anterior");
        std::fs::copy(caminho, PathBuf::from(nome))?;
    }
    gravar_de_uma_vez(caminho, catalogo.para_json().as_bytes())
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint) e com os diálogos de arquivo do sistema.
// ------------------------------------------------------------------------------------------

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{CatalogoUi, Janela, LinhaCatUi};

/// Só nas compilações de teste (`debug_assertions`): faz o diálogo de arquivo usar o caminho da
/// variável de ambiente (sob Xvfb não há diálogo do sistema).
fn caminho_de_teste(variavel: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os(variavel)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    } else {
        None
    }
}

async fn escolher_planilha() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_PLANILHA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Abrir planilha do catálogo")
        .add_filter("Planilha Excel", &["xlsx"])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

async fn escolher_destino_da_planilha(nome: &str) -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_PLANILHA_SAIDA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Salvar planilha")
        .add_filter("Planilha Excel", &["xlsx"])
        .set_file_name(nome)
        .save_file()
        .await
        .map(|a| {
            let c = a.path().to_path_buf();
            if c.extension().is_some() {
                c
            } else {
                c.with_extension("xlsx")
            }
        })
}

/// Copia o estado da tela do catálogo para a janela.
pub fn espelhar(app: &Janela, c: &EstadoDoCatalogo) {
    let ui = app.global::<CatalogoUi>();
    ui.set_aberta(c.aberta);
    if !c.aberta {
        return;
    }
    ui.set_resumo(c.resumo().into());
    ui.set_mensagem(c.mensagem().into());
    ui.set_tem_previa(c.tem_previa());
    ui.set_previa_muda(c.previa_muda_algo());
    ui.set_arquivo_da_previa(c.arquivo_da_previa().into());
    ui.set_resumo_da_previa(c.resumo_da_previa().into());
    let texto = |v: &[String]| -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(
            v.iter().map(SharedString::from).collect::<Vec<_>>(),
        ))
    };
    ui.set_erros(texto(c.erros()));
    ui.set_avisos(texto(&c.avisos()));
    let linhas: Vec<LinhaCatUi> = c
        .linhas()
        .into_iter()
        .map(|l| LinhaCatUi {
            tipo: l.tipo.into(),
            codigo: l.codigo.into(),
            nome: l.nome.into(),
            detalhe: l.detalhe.into(),
            situacao: match l.situacao {
                Situacao::NoCatalogo => 0,
                Situacao::Novo => 1,
                Situacao::Alterado => 2,
                Situacao::Removido => 3,
            },
        })
        .collect();
    ui.set_linhas(ModelRc::from(Rc::new(VecModel::from(linhas))));
}

/// Liga os callbacks da tela do catálogo.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<CatalogoUi>();

    // Só em compilações de teste: abre a tela já com a planilha de `AXIORDOS_TESTE_PLANILHA`
    // lida (para as capturas de tela sob Xvfb, onde ninguém clica).
    if let Some(caminho) = caminho_de_teste("AXIORDOS_TESTE_ABRIR_CATALOGO")
        && let Ok(mut e) = ctx.estado.try_borrow_mut()
    {
        e.catalogo.abrir();
        if let Ok(bytes) = std::fs::read(&caminho) {
            let nome = caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            e.catalogo.ler_planilha(&nome, &bytes);
            // `AXIORDOS_TESTE_APLICAR=1` aplica a planilha (grava o catálogo da pasta de teste).
            if std::env::var_os("AXIORDOS_TESTE_APLICAR").is_some() {
                let _ = e.catalogo.aplicar();
            }
        }
        espelhar(&app, &e.catalogo);
    }

    // Muda o estado do catálogo e atualiza a tela.
    fn mudar(ctx: &Ctx, f: impl FnOnce(&mut EstadoDoCatalogo)) {
        ctx.com_estado_e_janela(|app, e| {
            f(&mut e.catalogo);
            // O painel do móvel oferece os materiais do catálogo: monta de novo.
            e.painel_movel.refazer();
            espelhar(app, &e.catalogo);
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || mudar(&ctx, EstadoDoCatalogo::abrir));
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || mudar(&ctx, EstadoDoCatalogo::fechar));
    }
    {
        let ctx = ctx.clone();
        ui.on_descartar(move || mudar(&ctx, EstadoDoCatalogo::descartar_previa));
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar(move || {
            mudar(&ctx, |c| {
                // A falha de gravação já deixou a mensagem na tela.
                let _ = c.aplicar();
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_planilha(move || {
            if ctx.ocupado.replace(true) {
                return;
            }
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let escolhido = escolher_planilha().await;
                ctx2.ocupado.set(false);
                let Some(caminho) = escolhido else { return };
                let nome = caminho
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let limite = catalogo::xlsx::Limites::default().arquivo;
                let lido = match std::fs::metadata(&caminho).map(|m| m.len()) {
                    Ok(t) if t > limite => Err(std::io::Error::other(format!(
                        "o arquivo tem mais de {} MB, que é o máximo de uma planilha de catálogo",
                        limite / (1024 * 1024)
                    ))),
                    _ => std::fs::read(&caminho),
                };
                mudar(&ctx2, |c| match lido {
                    Ok(bytes) => c.ler_planilha(&nome, &bytes),
                    Err(e) => c.definir_mensagem(format!("Não foi possível ler {nome}: {e}")),
                });
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_baixar_modelo(move || {
            salvar_planilha(&ctx, "modelo-de-catalogo.xlsx", |_| {
                (EstadoDoCatalogo::modelo_em_branco(), Vec::new())
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_exportar(move || {
            salvar_planilha(&ctx, "catalogo.xlsx", EstadoDoCatalogo::exportar);
        });
    }
}

/// Gera uma planilha e a grava onde a pessoa escolher, sem bloquear a janela.
fn salvar_planilha(
    ctx: &Ctx,
    nome_sugerido: &'static str,
    gerar: impl FnOnce(&EstadoDoCatalogo) -> (Vec<u8>, Vec<String>) + 'static,
) {
    if ctx.ocupado.replace(true) {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let escolhido = escolher_destino_da_planilha(nome_sugerido).await;
        ctx2.ocupado.set(false);
        let Some(destino) = escolhido else { return };
        ctx2.com_estado_e_janela(|app, e| {
            let (bytes, avisos) = gerar(&e.catalogo);
            let mensagem = match gravar_de_uma_vez(&destino, &bytes) {
                Ok(()) => {
                    let mut m = format!(
                        "Planilha salva em {}. Ela só tem as colunas do programa; não use para \
                         substituir uma planilha-mestra com anotações ou outras abas.",
                        destino.display()
                    );
                    if !avisos.is_empty() {
                        m.push_str(" Atenção: ");
                        m.push_str(&avisos.join(" "));
                    }
                    m
                }
                Err(erro) => format!("Não foi possível salvar a planilha: {erro}"),
            };
            e.catalogo.definir_mensagem(mensagem);
            espelhar(app, &e.catalogo);
        });
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-cat-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn t(s: &str) -> Celula {
        Celula::texto(s)
    }
    fn n(s: &str) -> Celula {
        Celula::numero(s)
    }

    /// Uma planilha com uma chapa; `largura` deixa fazer uma versão com erro.
    fn planilha_com_uma_chapa(codigo: &str, largura: Celula) -> Vec<u8> {
        let chapas = vec![
            [
                "código",
                "nome",
                "espessura",
                "comprimento",
                "largura",
                "tem veio",
            ]
            .iter()
            .map(|s| t(s))
            .collect::<Vec<_>>(),
            vec![t(codigo), t("MDF"), n("18"), n("2750"), largura, t("não")],
        ];
        let fitas = vec![
            ["código", "nome", "largura", "espessura"]
                .iter()
                .map(|s| t(s))
                .collect::<Vec<_>>(),
        ];
        let ferragens = vec![
            ["código", "nome", "tipo", "unidade", "modelo"]
                .iter()
                .map(|s| t(s))
                .collect::<Vec<_>>(),
        ];
        escrever(&[
            AbaParaEscrever {
                nome: "Chapas",
                linhas: &chapas,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: "Fitas",
                linhas: &fitas,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: "Ferragens",
                linhas: &ferragens,
                larguras: &[],
            },
        ])
    }

    #[test]
    fn sem_pasta_ou_sem_arquivo_o_catalogo_comeca_vazio() {
        assert!(
            EstadoDoCatalogo::carregar(None)
                .catalogo()
                .materiais
                .is_empty()
        );
        let pasta = pasta_temporaria("vazio");
        let e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(e.catalogo().materiais.is_empty());
        assert_eq!(e.mensagem(), "");
        assert_eq!(e.resumo(), "0 chapas · 0 fitas · 0 ferragens");
    }

    #[test]
    fn ler_confirmar_gravar_e_reabrir() {
        let pasta = pasta_temporaria("gravar");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        e.ler_planilha(
            "catalogo.xlsx",
            &planilha_com_uma_chapa("MDF-18", n("1850")),
        );
        assert!(e.tem_previa() && e.erros().is_empty());
        assert_eq!(
            e.resumo_da_previa(),
            "1 novo · 0 alterados · 0 removidos · 0 iguais"
        );
        let linhas = e.linhas();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].situacao, Situacao::Novo);
        // Ainda não aplicou: o catálogo em uso e o disco não mudaram.
        assert!(e.catalogo().materiais.is_empty());
        assert!(!pasta.join(ARQUIVO).exists());

        e.aplicar().unwrap();
        assert!(!e.tem_previa());
        assert_eq!(e.catalogo().materiais.len(), 1);
        assert!(pasta.join(ARQUIVO).exists());
        assert!(!pasta.join("catalogo.json.tmp").exists());
        assert_eq!(e.resumo(), "1 chapa · 0 fitas · 0 ferragens");
        assert!(e.mensagem().contains("1 novos"), "{}", e.mensagem());

        // Reabrindo o programa, o catálogo volta.
        let de_novo = EstadoDoCatalogo::carregar(Some(&pasta));
        assert_eq!(de_novo.catalogo(), e.catalogo());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn planilha_com_erro_nao_muda_nada_e_lista_os_erros() {
        let pasta = pasta_temporaria("erro");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        e.ler_planilha("boa.xlsx", &planilha_com_uma_chapa("MDF-18", n("1850")));
        e.aplicar().unwrap();
        let antes = e.catalogo().clone();

        e.ler_planilha("ruim.xlsx", &planilha_com_uma_chapa("MDF-20", t("larga")));
        assert!(!e.tem_previa());
        assert_eq!(e.erros().len(), 1, "{:?}", e.erros());
        assert!(e.erros()[0].contains("linha 2"), "{:?}", e.erros());
        assert_eq!(e.catalogo(), &antes);
        assert!(e.mensagem().contains("recusada inteira"));
        // O arquivo do disco continua o bom.
        assert_eq!(EstadoDoCatalogo::carregar(Some(&pasta)).catalogo(), &antes);

        // Lixo que nem é planilha.
        e.ler_planilha("texto.csv", b"a;b");
        assert!(e.erros()[0].contains(".xlsx"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn prévia_mostra_alterados_e_removidos_e_descartar_nao_muda_nada() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        // Mesma chapa com outra largura e um código novo no lugar do antigo.
        e.ler_planilha("b.xlsx", &planilha_com_uma_chapa("A", n("1830")));
        let l = e.linhas();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].situacao, Situacao::Alterado);
        assert!(l[0].detalhe.contains("largura"), "{}", l[0].detalhe);
        e.descartar_previa();
        assert!(!e.tem_previa());
        assert_eq!(e.catalogo().materiais[0].revisao, 1);

        e.ler_planilha("c.xlsx", &planilha_com_uma_chapa("B", n("1850")));
        let situacoes: Vec<Situacao> = e.linhas().iter().map(|l| l.situacao).collect();
        assert_eq!(situacoes, vec![Situacao::Novo, Situacao::Removido]);
        e.fechar();
        assert!(!e.tem_previa(), "fechar a tela descarta a prévia");
        assert_eq!(e.catalogo().materiais[0].codigo, "A");
    }

    #[test]
    fn mesma_planilha_nao_muda_nada() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        assert!(e.tem_previa() && !e.previa_muda_algo());
        assert!(e.mensagem().contains("nada mudou"));
    }

    #[test]
    fn falha_ao_gravar_deixa_o_catalogo_e_a_previa_como_estavam() {
        // O "arquivo do catálogo" é uma pasta: gravar falha.
        let pasta = pasta_temporaria("falha");
        std::fs::create_dir_all(pasta.join(ARQUIVO)).unwrap();
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(
            e.mensagem().contains("Não foi possível ler"),
            "{}",
            e.mensagem()
        );
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        assert!(e.aplicar().is_err());
        assert!(e.catalogo().materiais.is_empty());
        assert!(e.tem_previa());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn aplicar_sobre_arquivo_quebrado_guarda_o_anterior_ao_lado() {
        let pasta = pasta_temporaria("anterior");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(ARQUIVO), "{ não é json").unwrap();
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        assert_eq!(
            std::fs::read_to_string(pasta.join("catalogo.json.anterior")).unwrap(),
            "{ não é json"
        );
        assert!(
            EstadoDoCatalogo::carregar(Some(&pasta))
                .catalogo()
                .material("A")
                .is_some()
        );
        // Depois de gravar, o arquivo é bom: gravar de novo não cria outra cópia por cima.
        std::fs::write(pasta.join("catalogo.json.anterior"), "marca").unwrap();
        e.ler_planilha("b.xlsx", &planilha_com_uma_chapa("B", n("1850")));
        e.aplicar().unwrap();
        assert_eq!(
            std::fs::read_to_string(pasta.join("catalogo.json.anterior")).unwrap(),
            "marca"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn sem_pasta_a_mensagem_avisa_que_vale_so_nesta_sessao() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        assert!(e.mensagem().contains("só nesta sessão"), "{}", e.mensagem());
    }

    #[test]
    fn gravar_de_uma_vez_nao_deixa_temporario_nem_mexe_no_anterior_se_falha() {
        let pasta = pasta_temporaria("atomico");
        std::fs::create_dir_all(&pasta).unwrap();
        let destino = pasta.join("x.bin");
        gravar_de_uma_vez(&destino, b"um").unwrap();
        gravar_de_uma_vez(&destino, b"dois").unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), b"dois");
        assert!(!pasta.join("x.bin.tmp").exists());
        // O destino é uma pasta: o renomear falha, o temporário some.
        let ocupado = pasta.join("pasta");
        std::fs::create_dir_all(ocupado.join("dentro")).unwrap();
        assert!(gravar_de_uma_vez(&ocupado, b"x").is_err());
        assert!(!pasta.join("pasta.tmp").exists());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_quebrado_e_mantido_e_a_tela_explica() {
        let pasta = pasta_temporaria("quebrado");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(ARQUIVO), "{ não é json").unwrap();
        let e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(e.catalogo().materiais.is_empty());
        assert!(e.mensagem().contains("mantido"), "{}", e.mensagem());
        assert_eq!(
            std::fs::read_to_string(pasta.join(ARQUIVO)).unwrap(),
            "{ não é json"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn modelo_em_branco_e_exportacao_abrem_de_volta() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("modelo.xlsx", &EstadoDoCatalogo::modelo_em_branco());
        // As 7 genéricas entram no catálogo vazio (a prévia muda); a linha de exemplo não.
        assert!(e.tem_previa() && e.previa_muda_algo());
        assert_eq!(e.avisos().len(), 4, "as quatro linhas de exemplo");
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        let (bytes, avisos) = e.exportar();
        assert!(avisos.is_empty());
        e.ler_planilha("volta.xlsx", &bytes);
        assert!(e.tem_previa() && !e.previa_muda_algo());
    }

    #[test]
    fn a_mudanca_de_codigo_sai_como_codigo_em_o_sistema() {
        assert_eq!(
            texto_da_mudanca("codigos_externos.Leo (SP): (vazio) → L-1"),
            "código em Leo (SP): (vazio) → L-1"
        );
        assert_eq!(
            texto_da_mudanca("codigos_externos.marcenaria_app: MA-1 → MA-2"),
            "código em Marcenaria App: MA-1 → MA-2"
        );
        // Outro campo sai como veio.
        assert_eq!(texto_da_mudanca("nome: A → B"), "nome: A → B");
    }

    #[test]
    fn o_item_novo_mostra_os_codigos_em_ordem_de_sistema() {
        let mut c = CatalogoDaEmpresa::default();
        c.materiais.push(Material {
            nome: "MDF Branco 18".into(),
            codigo: "MDF-B18".into(),
            revisao: 1,
            codigos_externos: BTreeMap::from([
                ("Zeta".to_owned(), "Z-1".to_owned()),
                ("acme".to_owned(), "A-1".to_owned()),
                ("marcenaria_app".to_owned(), "MA-1".to_owned()),
            ]),
            tipo: TipoMaterial::Chapa {
                espessura: modelo::Medida::de_decimos(180),
                comprimento: modelo::Medida::de_decimos(27500),
                largura: modelo::Medida::de_decimos(18500),
                tem_veio: false,
                refilo: modelo::Medida::ZERO,
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        let detalhe = detalhe_do_codigo(&c, "MDF-B18").expect("o item existe");
        assert!(
            detalhe.ends_with("· códigos: acme A-1, Marcenaria App MA-1, Zeta Z-1"),
            "{detalhe}"
        );
        // Sem código, a descrição fica como era.
        c.materiais[0].codigos_externos.clear();
        assert!(
            !detalhe_do_codigo(&c, "MDF-B18")
                .unwrap()
                .contains("códigos:")
        );
    }
}
