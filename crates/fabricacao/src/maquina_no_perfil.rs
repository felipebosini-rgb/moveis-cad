//! A máquina que entra no perfil e sai dele: importar um arquivo `.axmaq` e salvar de volta.
//!
//! Só contas: nada aqui lê ou grava disco, nem muda o catálogo. Quem importa recebe o perfil pronto e
//! validado e o entrega ao catálogo ([`CatalogoDePerfis::incluir_e_gravar`]).
//!
//! # Que perfil sai da importação
//!
//! O nome pedido decide ([`destino_da_importacao`]):
//!
//! - nome livre: um perfil **novo**, a partir do "Fornecedor padrão" de fábrica, com a máquina e a ficha do
//!   arquivo e o que a CNC precisa ligado (arranjo livre, usinagem antes da fita, rasgo com fresa,
//!   face principal e G-code);
//! - nome de um perfil da empresa: **troca só a máquina** dele, se a pessoa aceitar. Os mesmos ajustes são
//!   ligados e a ficha é trocada; o resto do perfil fica como estava. Como esses ajustes mudam o que sai do
//!   perfil, a tela mostra antes a lista de [`mudancas_da_troca`];
//! - nome de um perfil de fábrica: recusado, a pessoa escolhe outro.
//!
//! A marca de exemplo ([`ConfigMaquina::de_exemplo`](crate::maquina::ConfigMaquina)) está dentro do cadastro:
//! vem do arquivo e volta para ele sem que nada aqui a toque.

use std::fmt;

use crate::arquivo_de_maquina::{ArquivoDeMaquina, ErroDoArquivo, ler_arquivo_de_maquina};
use modelo::{Face, Medida};

use crate::perfil::{
    ErroPerfil, FerramentaRasgo, FichaDaMaquina, MomentoDaUsinagem, NOME_DO_FORNECEDOR_PADRAO,
    Perfil,
};
use crate::perfis_da_empresa::CatalogoDePerfis;

/// O que acontece ao importar com um nome de perfil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinoDaImportacao {
    /// O nome está livre: cria um perfil da empresa.
    PerfilNovo,
    /// Já é de um perfil da empresa: troca só a máquina dele. Precisa da confirmação da pessoa.
    TrocaDeMaquina,
}

/// Por que a máquina não entra no catálogo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDaImportacao {
    /// O perfil precisa de um nome.
    NomeVazio,
    /// O nome é de um perfil de fábrica, que não muda.
    NomeDeFabrica(String),
    /// O nome já é de um perfil da empresa, e a troca da máquina dele não foi confirmada.
    NomeDaEmpresa(String),
    /// Pediu para trocar a máquina de um perfil da empresa que não existe.
    SemPerfil(String),
    /// A máquina não tem fresa que faça o contorno (uma furadeira): não há arranjo livre sem ela.
    SemFresaDeContorno,
    /// O perfil de fábrica de onde se parte não está no catálogo (defeito do programa).
    SemBase,
    /// O perfil que sairia não passa em [`Perfil::validar`].
    Invalido(Vec<ErroPerfil>),
}

impl fmt::Display for ErroDaImportacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDaImportacao::NomeVazio => write!(f, "o perfil precisa de um nome"),
            ErroDaImportacao::NomeDeFabrica(n) => write!(
                f,
                "\"{n}\" é o nome de um perfil de fábrica, que não muda: escolha outro nome"
            ),
            ErroDaImportacao::NomeDaEmpresa(n) => write!(
                f,
                "já existe um perfil da empresa chamado \"{n}\": troque a máquina dele ou escolha outro nome"
            ),
            ErroDaImportacao::SemPerfil(n) => {
                write!(f, "não existe um perfil da empresa chamado \"{n}\"")
            }
            ErroDaImportacao::SemFresaDeContorno => write!(
                f,
                "a máquina não tem fresa de contorno: sem ela as peças não são separadas na chapa, e não há arranjo livre nem G-code (uma furadeira não serve aqui)"
            ),
            ErroDaImportacao::SemBase => write!(
                f,
                "o perfil de fábrica \"{NOME_DO_FORNECEDOR_PADRAO}\" não está no catálogo: é defeito do programa"
            ),
            ErroDaImportacao::Invalido(erros) => {
                let textos: Vec<String> = erros.iter().map(ErroPerfil::to_string).collect();
                write!(f, "o perfil não fica válido: {}", textos.join("; "))
            }
        }
    }
}

impl std::error::Error for ErroDaImportacao {}

/// A máquina serve para um perfil de CNC? Não depende do nome: a tela pergunta antes de mostrar o resumo.
pub fn conferir_maquina(arquivo: &ArquivoDeMaquina) -> Result<(), ErroDaImportacao> {
    match arquivo.maquina.fresa_de_contorno() {
        Some(_) => Ok(()),
        None => Err(ErroDaImportacao::SemFresaDeContorno),
    }
}

/// O que acontece ao importar com este nome (ver o módulo). O nome é comparado como no catálogo, sem
/// distinguir maiúsculas nem espaços nas pontas.
pub fn destino_da_importacao(
    catalogo: &CatalogoDePerfis,
    nome: &str,
) -> Result<DestinoDaImportacao, ErroDaImportacao> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Err(ErroDaImportacao::NomeVazio);
    }
    match catalogo.buscar(nome) {
        None => Ok(DestinoDaImportacao::PerfilNovo),
        Some(p) if catalogo.e_de_fabrica(nome) => Err(ErroDaImportacao::NomeDeFabrica(
            p.identificacao.nome.clone(),
        )),
        Some(_) => Ok(DestinoDaImportacao::TrocaDeMaquina),
    }
}

/// O perfil novo da máquina importada, chamado `nome`. O nome tem de estar livre.
pub fn perfil_da_maquina(
    arquivo: &ArquivoDeMaquina,
    catalogo: &CatalogoDePerfis,
    nome: &str,
) -> Result<Perfil, ErroDaImportacao> {
    conferir_maquina(arquivo)?;
    if destino_da_importacao(catalogo, nome)? == DestinoDaImportacao::TrocaDeMaquina {
        return Err(ErroDaImportacao::NomeDaEmpresa(nome.trim().to_owned()));
    }
    let mut perfil = catalogo
        .fabrica()
        .iter()
        .find(|p| p.identificacao.nome == NOME_DO_FORNECEDOR_PADRAO)
        .cloned()
        .ok_or(ErroDaImportacao::SemBase)?;
    perfil.identificacao.nome = nome.trim().to_owned();
    com_a_maquina(perfil, arquivo)
}

/// O perfil da empresa `nome` com a máquina do arquivo no lugar da que tinha (ou não tinha).
pub fn trocar_a_maquina(
    arquivo: &ArquivoDeMaquina,
    catalogo: &CatalogoDePerfis,
    nome: &str,
) -> Result<Perfil, ErroDaImportacao> {
    conferir_maquina(arquivo)?;
    if destino_da_importacao(catalogo, nome)? == DestinoDaImportacao::PerfilNovo {
        return Err(ErroDaImportacao::SemPerfil(nome.trim().to_owned()));
    }
    let perfil = catalogo
        .buscar(nome)
        .cloned()
        .ok_or_else(|| ErroDaImportacao::SemPerfil(nome.trim().to_owned()))?;
    com_a_maquina(perfil, arquivo)
}

/// O que muda no que sai do perfil, além da máquina, entre `antes` e `depois` da troca: uma frase por
/// mudança, sem ponto final. Vazia = só a máquina e a ficha mudam. É calculada dos dois perfis: o que já
/// estava como a CNC precisa não aparece.
///
/// Ficam de fora o tipo do perfil, que não muda nenhuma saída, e o diâmetro fixo da fresa que era igual ao
/// da fresa nova.
pub fn mudancas_da_troca(antes: &Perfil, depois: &Perfil) -> Vec<String> {
    let mm = |m: Medida| format!("{} mm", m.mm()).replace('.', ",");
    let mut mudancas = Vec::new();
    let fresa = depois.fresa_do_nesting();
    match (antes.plano.nesting, depois.plano.nesting, fresa) {
        (None, Some(_), Some(d)) => mudancas.push(format!(
            "O plano de corte passa de serra para arranjo com fresa de {}",
            mm(d)
        )),
        (Some(_), Some(_), Some(d)) => {
            if let Some(era) = antes.fresa_do_nesting()
                && era != d
            {
                mudancas.push(format!(
                    "A fresa do plano de corte passa de {} para {}",
                    mm(era),
                    mm(d)
                ));
            }
        }
        _ => {}
    }
    let dxf = depois.identificacao.saidas.dxf;
    if antes.usinagem.momento == MomentoDaUsinagem::DepoisDaFita
        && depois.usinagem.momento == MomentoDaUsinagem::AntesDaFita
    {
        mudancas.push(format!(
            "A furação passa a ser antes da fita{}",
            if dxf { ": os DXF por peça mudam" } else { "" }
        ));
    }
    if antes.usinagem.rasgo == FerramentaRasgo::Serra
        && depois.usinagem.rasgo == FerramentaRasgo::Fresa
    {
        mudancas.push(format!(
            "O rasgo passa de serra para fresa{}",
            if dxf {
                ", também nos DXF por peça"
            } else {
                ""
            }
        ));
    }
    let principal = |p: &Perfil| p.usinagem.faces_usinadas.contains(&Face::Principal);
    if !principal(antes) && principal(depois) {
        mudancas.push("A face principal das peças passa a ser usinada".to_owned());
    }
    if !antes.identificacao.saidas.gcode && depois.identificacao.saidas.gcode {
        mudancas.push("A saída de G-code passa a ficar ligada".to_owned());
    }
    mudancas
}

fn com_a_maquina(
    mut perfil: Perfil,
    arquivo: &ArquivoDeMaquina,
) -> Result<Perfil, ErroDaImportacao> {
    perfil.maquina = Some(arquivo.maquina.clone());
    perfil.ficha_da_maquina = Some(FichaDaMaquina {
        nome: arquivo.nome.clone(),
        fabricante: arquivo.fabricante.clone(),
        modelo: arquivo.modelo.clone(),
        comando: arquivo.comando.clone(),
        observacoes: arquivo.observacoes.clone(),
        exemplo_de_saida: arquivo.exemplo_de_saida.clone(),
    });
    perfil.ajustar_para_cnc();
    let erros = perfil.validar();
    if erros.is_empty() {
        Ok(perfil)
    } else {
        Err(ErroDaImportacao::Invalido(erros))
    }
}

/// Por que a máquina do perfil não vai para um arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroAoSalvar {
    /// O perfil não tem cadastro de máquina.
    SemMaquina,
    /// O arquivo que sairia não seria aceito de volta: falta uma parte do cadastro, ou ele mudou e o
    /// exemplo de saída guardado não vale mais.
    NaoSeriaAceito(ErroDoArquivo),
}

impl fmt::Display for ErroAoSalvar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroAoSalvar::SemMaquina => write!(f, "este perfil não tem máquina CNC"),
            ErroAoSalvar::NaoSeriaAceito(erro) => {
                write!(f, "o arquivo não seria aceito de volta: {erro}")
            }
        }
    }
}

impl std::error::Error for ErroAoSalvar {}

/// O conteúdo do `.axmaq` da máquina do perfil, com a ficha guardada (sem ficha, o nome é o do
/// perfil). O texto é lido de volta antes de sair, com o autoteste: um arquivo que o programa
/// recusaria não chega a ser gravado. Nunca cria `exemplo_de_saida`: só devolve o que veio.
pub fn arquivo_da_maquina(perfil: &Perfil) -> Result<String, ErroAoSalvar> {
    let maquina = perfil.maquina.clone().ok_or(ErroAoSalvar::SemMaquina)?;
    let ficha = perfil
        .ficha_da_maquina
        .clone()
        .unwrap_or_else(|| FichaDaMaquina {
            nome: perfil.identificacao.nome.clone(),
            fabricante: None,
            modelo: None,
            comando: None,
            observacoes: None,
            exemplo_de_saida: None,
        });
    let texto = ArquivoDeMaquina {
        nome: ficha.nome,
        fabricante: ficha.fabricante,
        modelo: ficha.modelo,
        comando: ficha.comando,
        observacoes: ficha.observacoes,
        maquina,
        exemplo_de_saida: ficha.exemplo_de_saida,
        avisos: Vec::new(),
    }
    .para_json();
    ler_arquivo_de_maquina(texto.as_bytes()).map_err(ErroAoSalvar::NaoSeriaAceito)?;
    Ok(texto)
}
