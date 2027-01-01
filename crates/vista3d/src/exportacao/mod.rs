//! **Exportação de imagem final** (PNG até 4K) e **passes para a IA**.
//!
//! # Partes
//!
//! - [`blocos`]: tamanhos, limite de 3840 no maior lado e o plano de blocos com margem (quando a
//!   imagem passa do limite de textura do dispositivo).
//! - [`png`]: PNG com `image` (8 bits sRGB, 16 bits cinza), com textos de metadados.
//! - [`passes`]: a codificação de cada passe e a regra travado/livre.
//! - [`medidas`] e [`json`]: o JSON de medidas por objeto.
//! - [`vaos`]: os vãos (folgas em mm) entre grupos vizinhos, no JSON.
//! - [`memoria`]: a conta de memória de uma exportação (GPU e processo).

pub mod blocos;
pub mod imagem;
pub mod json;
pub mod medidas;
pub mod memoria;
pub mod panorama;
pub mod panorama_html;
pub mod passes;
pub mod png;
pub mod vaos;

pub use blocos::{
    Bloco, LIMITE_MAIOR_LADO, ProporcaoDaImagem, Retangulo, TAMANHOS_PREDEFINIDOS,
    maior_altura_exportavel, margem_necessaria, planejar_blocos, tamanho_pelo_maior_lado,
    validar_tamanho,
};
pub use imagem::{
    ArquivoExportado, ImagemExportada, PassesIa, PedidoExportacao, SUFIXOS_DOS_PASSES,
};
pub use memoria::{MemoriaDaExportacao, memoria_da_exportacao};
pub use passes::{ClasseIa, RegrasDeClasse};

/// Por que uma exportação não pôde ser feita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroExportacao {
    /// Tamanho fora da faixa (o texto diz o limite).
    TamanhoInvalido(String),
    /// O limite de textura do dispositivo é pequeno demais para a margem dos efeitos de tela.
    LimiteBaixoDemais { limite: u32, margem: u32 },
    /// Falha ao montar o PNG.
    Png(String),
    /// A leitura da GPU não terminou (o dispositivo foi perdido, por exemplo).
    Gpu(String),
    /// O wgpu recusou uma operação (erro de validação, como um buffer maior que o limite do
    /// dispositivo), capturado pelo escopo de erro da exportação (o texto vem do wgpu).
    ErroDaPlaca(String),
    /// A placa de vídeo ficou sem memória ao criar os alvos da imagem (o texto vem do wgpu).
    MemoriaInsuficiente(String),
    /// O chamador mandou parar (o `progresso` devolveu `false`).
    Cancelada,
    /// A cena passa do teto total de triângulos e parte dela não é desenhada: a imagem final não seria
    /// fiel ao modelo, então não é gerada (ver [`crate::limite_de_malha`]).
    CenaAcimaDoLimite(crate::ExcessoDeMalha),
}

impl std::fmt::Display for ErroExportacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroExportacao::TamanhoInvalido(m) => write!(f, "Tamanho de imagem inválido: {m}"),
            ErroExportacao::LimiteBaixoDemais { limite, margem } => write!(
                f,
                "O limite de textura da placa ({limite} px) é pequeno demais para exportar em blocos (a margem dos efeitos pede {margem} px de cada lado)"
            ),
            ErroExportacao::Png(m) => write!(f, "Não foi possível gerar o PNG: {m}"),
            ErroExportacao::Gpu(m) => write!(f, "Falha ao ler a imagem da placa de vídeo: {m}"),
            ErroExportacao::ErroDaPlaca(m) => write!(f, "Erro da placa de vídeo: {m}"),
            ErroExportacao::MemoriaInsuficiente(m) => write!(
                f,
                "Memória da placa de vídeo insuficiente para exportar a imagem neste tamanho (tente um tamanho menor): {m}"
            ),
            ErroExportacao::Cancelada => write!(f, "Exportação cancelada."),
            ErroExportacao::CenaAcimaDoLimite(e) => write!(
                f,
                "Não é possível exportar a imagem: {e} A imagem final tem de mostrar o modelo inteiro."
            ),
        }
    }
}

impl std::error::Error for ErroExportacao {}
