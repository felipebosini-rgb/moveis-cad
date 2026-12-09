//! Leitura de arquivos FBX (binário e ASCII) com a biblioteca ufbx.
//!
//! [`ler_fbx`] recebe os bytes de um arquivo `.fbx` e devolve uma [`Cena`] (o tipo comum
//! a todos os formatos, veja [`crate::cena`]): a hierarquia de nós com as matrizes
//! locais, as malhas trianguladas, os materiais com cor base, as texturas de cor base e
//! a medição de chapa de cada nó (e dos corpos soltos).
//!
//! # Decisões
//!
//! - **Eixo:** o ufbx converte a cena para Z para cima, destro (a conversão vai para as
//!   transformações dos nós, sem mexer nos vértices). Por isso [`Cena::eixo_para_cima`]
//!   é [`Eixo::Z`], como no 3DS, e a rotação de `rotacao_do_eixo_para_cima` é a
//!   identidade.
//! - **Unidade:** cada unidade do FBX vale `UnitScaleFactor` centímetros (o ufbx dá
//!   `unit_meters` das configurações da cena no ufbx). Quando o arquivo traz `UnitScaleFactor`,
//!   [`Cena::mm_por_unidade`] é `unit_meters × 1000` e [`Cena::unidade_informada`] é
//!   verdadeiro. Sem essa propriedade, vale [`Opcoes::mm_por_unidade_padrao`] e
//!   [`Cena::unidade_informada`] é falso (o usuário escolhe a unidade), com aviso. A
//!   unidade padrão do FBX, centímetro, é o que o ufbx assume, mas não é lida como
//!   informada.
//! - **Geometria e herança:** as transformações de geometria do FBX são aplicadas aos
//!   vértices (`ModifyGeometry`), e os nós com herança fora do padrão ganham nós
//!   auxiliares (`HelperNodes`). Assim a matriz local de cada nó é a do próprio nó, e a
//!   matriz global é o produto das locais, sem casos especiais.
//! - **Malhas:** trianguladas pelo ufbx. Uma malha usada por vários nós é lida uma vez
//!   (um índice de malha para todos).
//! - **Materiais e texturas:** a cor base vem do material físico (PBR) quando ele tem
//!   valor, senão da cor difusa do Phong. A textura de cor base é o caminho relativo
//!   escrito no arquivo; textura embutida fica com `arquivo: None`. As texturas não são
//!   abertas: nenhum arquivo ao lado do modelo é lido.
//! - **UVs:** só nos triângulos de material com textura de cor base, e só quando a
//!   textura não muda a direção de U (rotação, escala negativa ou escala diferente entre
//!   os eixos). O conjunto de UVs é o que a textura pede (`uv_set`); sem nome, é o
//!   primeiro; com um nome que o arquivo não tem, o triângulo fica sem UV.
//! - **Gerador:** o `creator` do arquivo (ou a aplicação que o gravou).
//!
//! # O que não é importado
//!
//! - **Animação:** ignorada, com aviso. Só a pose de repouso é lida.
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
//! - A memória da leitura é limitada, no ufbx, por um teto derivado de
//!   [`crate::cena::Limites::tamanho_max_bytes`] e de
//!   [`crate::cena::Limites::max_triangulos_lidos`]. `max_nos`, `max_triangulos_lidos` e
//!   `tamanho_max_bytes` também são conferidos antes da montagem.
//! - O crate não usa `unsafe`: só a API segura do ufbx.

mod conversao;
mod erro;

pub use erro::ErroFbx;

use crate::candidatas::Triangulo;
use crate::cena::{Cena, Limites, Opcoes};
use crate::recursos::Recursos;
use std::panic::AssertUnwindSafe;

/// Pilha da thread de leitura: folga para as partes recursivas da biblioteca.
const PILHA_DA_LEITURA: usize = 32 * 1024 * 1024;

/// Lê um arquivo FBX (binário ou ASCII) a partir dos seus bytes.
///
/// `recursos` não é usado: o FBX não abre arquivos externos (texturas só entram por
/// nome). Para bytes corrompidos o resultado é um [`ErroFbx`], não um pânico. Veja os
/// detalhes e decisões na documentação do módulo.
pub fn ler_fbx(bytes: &[u8], _recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroFbx> {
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
    let memoria = memoria_da_leitura(&limites);
    let opcoes = *opcoes;
    // Os bytes são emprestados (escopo de thread), então não há cópia do arquivo.
    std::thread::scope(|escopo| {
        let tarefa = std::thread::Builder::new()
            .name("leitor-fbx".to_string())
            .stack_size(PILHA_DA_LEITURA)
            .spawn_scoped(escopo, move || {
                std::panic::catch_unwind(AssertUnwindSafe(|| {
                    conversao::ler(bytes, &opcoes, memoria)
                }))
                .unwrap_or(Err(ErroFbx::FalhaInterna))
            })
            .map_err(|_| ErroFbx::FalhaInterna)?;
        tarefa.join().unwrap_or(Err(ErroFbx::FalhaInterna))
    })
}

/// Teto de memória para a biblioteca: `tamanho_max_bytes × 8` mais o dobro do espaço de
/// `max_triangulos_lidos` triângulos (o que a própria cena ocupa). Com os padrões, cerca
/// de 8 GiB no teto; é um limite de segurança, não uma previsão de uso.
fn memoria_da_leitura(limites: &Limites) -> usize {
    let triangulo = std::mem::size_of::<Triangulo>();
    limites.tamanho_max_bytes.saturating_mul(8).saturating_add(
        limites
            .max_triangulos_lidos
            .saturating_mul(triangulo)
            .saturating_mul(2),
    )
}
