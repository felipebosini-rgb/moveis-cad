//! Leitura de arquivos FBX (binário e ASCII) com a biblioteca ufbx.
//!
//! [`ler_fbx`] recebe os bytes de um arquivo `.fbx` e devolve uma [`Cena`] (o tipo comum
//! a todos os formatos, veja [`crate::cena`]): a hierarquia de nós com as matrizes
//! locais, as malhas trianguladas, os materiais com cor base, as texturas de cor base e
//! a medição de chapa de cada nó (e dos corpos soltos).
//!
//! # Decisões
//!
//! - **Eixo:** o ufbx converte a cena para Z para cima, destro. Num arquivo destro, a
//!   conversão vai para as transformações dos nós e os vértices não mudam. Num arquivo
//!   canhoto, o ufbx espelha os vértices no eixo X (`handedness_conversion_axis`): sem
//!   esse espelho, a matriz de eixos sai com escala -1 e o modelo fica de cabeça para
//!   baixo. Por isso [`Cena::eixo_para_cima`] é [`Eixo::Z`], como no 3DS, e a rotação de
//!   `rotacao_do_eixo_para_cima` é a identidade.
//! - **Unidade:** cada unidade do FBX vale `UnitScaleFactor` centímetros (o ufbx dá
//!   `unit_meters` das configurações da cena no ufbx). Quando o arquivo traz `UnitScaleFactor`,
//!   [`Cena::mm_por_unidade`] é `unit_meters × 1000` e [`Cena::unidade_informada`] é
//!   verdadeiro. Sem essa propriedade, vale [`Opcoes::mm_por_unidade_padrao`] e
//!   [`Cena::unidade_informada`] é falso (o usuário escolhe a unidade), com aviso. A
//!   unidade padrão do FBX (centímetro) não é lida como informada. **Atenção:** o padrão
//!   de [`Opcoes::mm_por_unidade_padrao`] da biblioteca é 1 mm (`Opcoes::default()`), mas o
//!   editor passa 10 mm ao FBX sem unidade, que é o centímetro do próprio FBX. Quem chama
//!   [`ler_fbx`] direto e quer a leitura do editor precisa passar 10 mm.
//! - **Geometria e herança:** as transformações de geometria do FBX são aplicadas aos
//!   vértices (`ModifyGeometry`), e os nós com herança fora do padrão ganham nós
//!   auxiliares (`HelperNodes`). Assim a matriz local de cada nó é a do próprio nó, e a
//!   matriz global é o produto das locais, sem casos especiais. Os auxiliares levam o
//!   nome do pai (a peça), e não um texto fixo; sem pai com nome, ficam sem nome, e a
//!   tela usa o da malha.
//! - **Malhas:** trianguladas pelo ufbx. Uma malha usada por vários nós é lida uma vez
//!   (um índice de malha para todos), salvo quando a instância tem materiais próprios: o
//!   material do FBX se liga ao modelo (nó), e não à geometria, então cada combinação de
//!   materiais diferente ganha uma cópia da malha. As cópias contam no limite
//!   `max_triangulos_lidos` como qualquer malha: um modelo com muitas instâncias de
//!   materiais diferentes pode passar do limite só pelas cópias, e a mensagem de
//!   `LimiteExcedido` mostra o total até o ponto da recusa, sem dizer que parte são
//!   cópias. Um modelo com mais de uma geometria ganha um nó filho, com a matriz
//!   identidade, para cada geometria a mais (e cada uma segue os materiais do modelo).
//! - **Materiais e texturas:** a cor base vem do material físico (PBR) quando ele tem
//!   valor, senão da cor difusa do Phong. A textura de cor base é o caminho relativo
//!   escrito no arquivo; textura embutida fica com `arquivo: None`. As texturas não são
//!   abertas: nenhum arquivo ao lado do modelo é lido. O alfa (opacidade) vem da
//!   propriedade `Opacity`, se existir; senão, de `1 - TransparencyFactor ×
//!   média(TransparentColor)`. Sem a cor transparente, o material é opaco (o padrão do
//!   FBX é preto).
//! - **UVs:** só nos triângulos de material com textura de cor base, e só quando a
//!   textura não muda a direção de U (rotação, escala negativa ou escala diferente entre
//!   os eixos). O conjunto de UVs é o que a textura pede (`uv_set`); sem nome, é o
//!   primeiro; com um nome que o arquivo não tem, o triângulo fica sem UV. Quando a textura
//!   gira ou escala U e V de forma diferente, os UVs são ignorados, com aviso.
//! - **Gerador:** a aplicação que gravou o arquivo (fornecedor, nome e versão), quando o
//!   arquivo informa; senão, o `Creator` do cabeçalho.
//!
//! # O que não é importado
//!
//! - **Animação:** ignorada, com aviso quando há curvas de animação. Só a pose de repouso é
//!   lida. Uma pilha "Take 001" vazia (o que os programas gravam em quase todo arquivo)
//!   não avisa.
//! - **Esqueleto (skin) e blend shapes (morph):** a malha é lida na pose de repouso
//!   (bind), com aviso.
//! - **Câmeras e luzes:** ignoradas, com aviso. Os nós delas ficam na hierarquia.
//! - **Superfícies NURBS e procedurais:** não são convertidas em malha. Se o arquivo não
//!   tem nenhuma malha de triângulos, é erro ([`ErroFbx::RecursoNaoSuportado`]); se tem,
//!   as superfícies são ignoradas, com aviso. Curvas (NURBS e de linha) também são
//!   ignoradas, com aviso.
//! - **Faces que não são polígonos** (linhas e pontos) são ignoradas, com aviso.
//! - **Valores não finitos** (NaN ou infinito) em vértices ou UVs: o triângulo é
//!   ignorado, com aviso.
//!
//! # Segurança
//!
//! - O arquivo é lido a partir dos bytes em memória. O ufbx não abre nenhum arquivo
//!   externo (`.mtl`, texturas, caches): nem o carregamento está ligado.
//! - A leitura roda numa thread com pilha folgada. Um pânico dentro da biblioteca vira
//!   [`ErroFbx::FalhaInterna`], e não derruba o programa.
//! - A memória da leitura é limitada, no ufbx, por um teto **por alocador** (o temporário
//!   e o do resultado têm cada um o seu, então o pico total pode chegar a cerca do dobro).
//!   O teto sai do tamanho real do arquivo, e não só do máximo permitido: um array comprimido
//!   em zlib pode crescer cerca de mil vezes. Fórmula em `memoria_da_leitura`:
//!   `min(tamanho_max_bytes × 8, 64 MiB + 4 × tamanho do arquivo + 256 B × max_triangulos_lidos)`.
//!   `max_nos`, `max_triangulos_lidos` e `tamanho_max_bytes` também são conferidos antes da
//!   montagem.
//! - **Com os limites padrão** (`Limites::default()`), o termo dos triângulos domina: o teto
//!   por alocador fica em cerca de 1,09 GB (64 MiB + 256 B × 4 milhões), qualquer que seja o
//!   tamanho do arquivo. Medido na leitura com os padrões: um arquivo de 3,4 MB (array de 512
//!   MiB) lê com pico do processo de 623 MB (VmHWM de 622 960 KB); um arquivo de 6,8 MB (array
//!   de 1 GiB) é recusado com pico de 1,07 GB (1 066 108 KB). O teste `fbx_bomba` usa
//!   `max_triangulos_lidos` de 100 mil e não cobre esse caso. Em tese, somando os dois
//!   alocadores, o pico pode chegar a cerca de 2,2 GB (não medido).
//! - O crate não usa `unsafe`: só a API segura do ufbx.
//! - **Limite do isolamento:** `catch_unwind` pega só pânico do Rust. Os `assert()` do
//!   código C do ufbx (que valem enquanto `NDEBUG` e `UFBX_NO_ASSERT` não estiverem
//!   definidos, como neste build) e um acesso inválido de memória no C derrubam o
//!   processo inteiro. O ufbx é bem testado, e o fuzz local não achou nenhum caso, mas
//!   isolar de fato exige um processo à parte (não feito).

#[cfg(not(target_arch = "wasm32"))]
mod conversao;
mod erro;

pub use erro::ErroFbx;

use crate::Acompanhamento;
#[cfg(not(target_arch = "wasm32"))]
use crate::cena::ErroCena;
#[cfg(not(target_arch = "wasm32"))]
use crate::cena::Limites;
use crate::cena::{Cena, Opcoes};
use crate::recursos::Recursos;
#[cfg(not(target_arch = "wasm32"))]
use std::panic::AssertUnwindSafe;

/// Pilha da thread de leitura: folga para as partes recursivas da biblioteca.
#[cfg(not(target_arch = "wasm32"))]
const PILHA_DA_LEITURA: usize = 32 * 1024 * 1024;

/// Lê um arquivo FBX (binário ou ASCII) a partir dos seus bytes.
///
/// `recursos` não é usado: o FBX não abre arquivos externos (texturas só entram por
/// nome). Para bytes corrompidos o resultado é um [`ErroFbx`], não um pânico. Veja os
/// detalhes e decisões na documentação do módulo.
#[cfg(not(target_arch = "wasm32"))]
pub fn ler_fbx(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroFbx> {
    ler_fbx_acompanhado(bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_fbx`], com cancelamento e progresso na montagem da cena (a medição das peças,
/// que é a parte lenta). Cancelado, devolve `ErroFbx::Cena(ErroCena::Cancelado)`.
#[cfg(not(target_arch = "wasm32"))]
pub fn ler_fbx_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroFbx> {
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    let limites = opcoes.limites;
    if bytes.len() > limites.tamanho_max_bytes {
        return Err(ErroFbx::LimiteExcedido {
            limite: "o tamanho do arquivo, em bytes,",
            valor: Some(bytes.len() as u64),
            maximo: limites.tamanho_max_bytes as u64,
        });
    }
    if bytes.is_empty() {
        return Err(ErroFbx::ArquivoInvalido {
            motivo: "o arquivo está vazio".to_string(),
        });
    }
    let memoria = memoria_da_leitura(&limites, bytes.len());
    let opcoes = *opcoes;
    // Os bytes são emprestados (escopo de thread), então não há cópia do arquivo.
    let mut bruta = std::thread::scope(|escopo| {
        let tarefa = std::thread::Builder::new()
            .name("leitor-fbx".to_string())
            .stack_size(PILHA_DA_LEITURA)
            .spawn_scoped(escopo, move || {
                std::panic::catch_unwind(AssertUnwindSafe(|| {
                    conversao::ler(bytes, &opcoes, memoria, acomp)
                }))
                .unwrap_or(Err(ErroFbx::FalhaInterna))
            })
            .map_err(|_| ErroFbx::FalhaInterna)?;
        tarefa.join().unwrap_or(Err(ErroFbx::FalhaInterna))
    })?;
    // Fora da thread de leitura (o `Recursos` não sai dela): as imagens externas das texturas e
    // a montagem (a medição, que é a parte lenta, com o progresso de `acomp`).
    if acomp.cancelado() {
        return Err(ErroCena::Cancelado.into());
    }
    let mut orcamento = limites.tamanho_max_bytes.saturating_sub(bytes.len());
    crate::imagens::carregar_arquivos(
        &mut bruta.texturas,
        recursos,
        &mut orcamento,
        &mut bruta.avisos,
        &mut bruta.ocorrencias,
    );
    Ok(crate::cena::montar_acompanhado(bruta, &opcoes, acomp)?)
}

/// No wasm32 não há a biblioteca do ufbx (ela é só para as plataformas nativas): a
/// detecção de formato continua funcionando, e a leitura devolve este erro claro.
#[cfg(target_arch = "wasm32")]
pub fn ler_fbx(_bytes: &[u8], _recursos: &dyn Recursos, _opcoes: &Opcoes) -> Result<Cena, ErroFbx> {
    Err(ErroFbx::RecursoNaoSuportado {
        descricao: "leitura de FBX não disponível nesta versão".to_string(),
    })
}

/// No wasm32 a leitura de FBX não existe (ver [`ler_fbx`]).
#[cfg(target_arch = "wasm32")]
pub fn ler_fbx_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    _acomp: &Acompanhamento,
) -> Result<Cena, ErroFbx> {
    ler_fbx(bytes, recursos, opcoes)
}

/// Folga fixa do teto de memória, em bytes (64 MiB).
#[cfg(not(target_arch = "wasm32"))]
const FOLGA_DA_MEMORIA: usize = 64 << 20;
/// Bytes de memória por byte do arquivo: um array comprimido em zlib pode crescer cerca de
/// 1000 vezes, então a conta usa 4 vezes o tamanho do arquivo como folga para o que a
/// biblioteca monta a partir dele (nós, nomes e arrays já lidos).
#[cfg(not(target_arch = "wasm32"))]
const MEMORIA_POR_BYTE_DO_ARQUIVO: usize = 4;
/// Bytes de memória por triângulo permitido (o ufbx gasta cerca de 50 a 80 B por triângulo
/// e a folga é larga de propósito).
#[cfg(not(target_arch = "wasm32"))]
const MEMORIA_POR_TRIANGULO: usize = 256;

/// Teto de memória de **cada alocador** do ufbx (o temporário e o do resultado têm cada um
/// o seu, então o pico total pode chegar a cerca do dobro).
///
/// Fórmula: `min(tamanho_max_bytes × 8, 64 MiB + 4 × tamanho_do_arquivo + 256 B ×
/// max_triangulos_lidos)`. O teto sai do **tamanho real do arquivo** (e não só do máximo
/// permitido): o FBX binário pode trazer arrays comprimidos em zlib, e um arquivo de
/// poucos KB pode pedir centenas de MB ou GB. Com o teto antigo (proporcional ao máximo),
/// uma bomba de 2 MB chegava a mais de 2 GB de memória antes de ser recusada.
#[cfg(not(target_arch = "wasm32"))]
fn memoria_da_leitura(limites: &Limites, tamanho_do_arquivo: usize) -> usize {
    let folga = FOLGA_DA_MEMORIA
        .saturating_add(tamanho_do_arquivo.saturating_mul(MEMORIA_POR_BYTE_DO_ARQUIVO))
        .saturating_add(
            limites
                .max_triangulos_lidos
                .saturating_mul(MEMORIA_POR_TRIANGULO),
        );
    limites.tamanho_max_bytes.saturating_mul(8).min(folga)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod testes {
    use super::*;

    const MIB: usize = 1 << 20;

    #[test]
    fn teto_segue_o_tamanho_do_arquivo_e_nao_so_o_maximo() {
        let limites = Limites {
            max_triangulos_lidos: 100_000,
            ..Limites::default()
        };
        // 2 MB de arquivo: 64 MiB de folga, 8 MB do arquivo e 25,6 MB dos triângulos.
        assert_eq!(
            memoria_da_leitura(&limites, 2_000_000),
            FOLGA_DA_MEMORIA + 8_000_000 + 25_600_000
        );
        // Um arquivo maior aumenta o teto; um menor não o reduz abaixo da folga.
        assert!(memoria_da_leitura(&limites, 10_000_000) > memoria_da_leitura(&limites, 2_000_000));
        assert_eq!(
            memoria_da_leitura(&limites, 0),
            FOLGA_DA_MEMORIA + 25_600_000
        );
    }

    #[test]
    fn teto_nunca_passa_de_oito_vezes_o_tamanho_maximo() {
        let limites = Limites {
            tamanho_max_bytes: MIB,
            max_triangulos_lidos: 100_000,
            ..Limites::default()
        };
        // A fórmula daria cerca de 98 MB; o teto do tamanho máximo (8 MiB) é menor.
        assert_eq!(memoria_da_leitura(&limites, 2_000_000), 8 * MIB);
    }

    #[test]
    fn valores_extremos_nao_estouram() {
        let limites = Limites {
            tamanho_max_bytes: usize::MAX,
            max_triangulos_lidos: usize::MAX,
            ..Limites::default()
        };
        assert_eq!(memoria_da_leitura(&limites, usize::MAX), usize::MAX);
    }
}
