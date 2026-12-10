//! Leitura de arquivos OBJ (Wavefront).
//!
//! [`ler_obj`] recebe os bytes do arquivo (e um [`Recursos`] para o `.mtl`) e devolve a
//! mesma [`Cena`] dos outros formatos, com a medição de chapa por nó e, quando um objeto
//! traz vários painéis, por corpo solto.
//!
//! # O que é lido
//!
//! - Linhas terminadas em LF, CRLF ou CR; `\` no fim da linha continua na seguinte;
//!   comentários `#`; BOM UTF-8. Nomes são lidos como UTF-8 (bytes inválidos viram
//!   `U+FFFD`).
//! - `v x y z [w] [r g b]` (só a posição é usada), `vt u [v [w]]` e `vn` (só contado,
//!   para conferir os índices).
//! - `f` com `v`, `v/vt`, `v//vn` e `v/vt/vn`; índices negativos são relativos ao que
//!   já foi lido. Faces com mais de três lados são trianguladas
//!   (inclusive as côncavas); face com contorno degenerado ou que se cruza, ou com
//!   menos de três vértices, é **pulada** e contada num aviso.
//! - `o` e `g` começam um nó novo. O nome do nó é o do objeto, o do grupo (se só há
//!   grupo) ou `"objeto/grupo"`; `g` com vários nomes usa o texto inteiro. Faces antes
//!   do primeiro `o`/`g` vão para um nó sem nome. Nó sem faces não é criado. Todos os
//!   nós são raízes, com matriz identidade e uma malha cada.
//! - `usemtl` dá o material de cada triângulo; `mtllib` carrega o `.mtl` por
//!   [`Recursos`] (se não achar, tenta só o nome do arquivo sem as pastas; se ainda
//!   não achar, um aviso e os materiais ficam só com o nome).
//! - No MTL: `newmtl`, `Kd` (cor), `d` e `Tr` (opacidade) e `map_Kd` (textura, com as
//!   opções puladas). A textura só entra como arquivo (`Textura::arquivo`): o
//!   importador não a abre.
//!
//! # O que é recusado
//!
//! Curvas e superfícies livres (`curv`, `surf`, `cstype`...) dão
//! [`ErroObj::RecursoNaoSuportado`]: ignorá-las daria uma peça diferente da do arquivo.
//! Número inválido ou não finito, índice zero, fora do intervalo ou que aponta para
//! algo ainda não lido dão erro com o número da linha. `l`, `p`, `s` e diretivas desconhecidas são ignoradas.
//!
//! # Unidades e convenções
//!
//! O OBJ não diz a unidade: vale [`Opcoes::mm_por_unidade_padrao`] (e
//! [`Cena::unidade_informada`] fica falso). O eixo para cima é Y por convenção. O
//! primeiro comentário do arquivo vira [`Cena::gerador`] (muitos exportadores se
//! identificam nele).
//!
//! # Coordenadas de textura (`uvs`)
//!
//! Um triângulo só leva `uvs` quando o material dele tem textura de cor base, a
//! textura não tem escala (`-s`) que mude a direção de U (U diferente de V, ou não
//! positivo) e os três vértices da face têm `vt`. Sem isso, `uvs` é `None`: o veio
//! fica ausente em vez de errado.
//!
//! # Segurança contra arquivos corrompidos
//!
//! A leitura não entra em pânico, recursão ou laço infinito por causa dos bytes
//! recebidos: índices e contagens são conferidos antes de qualquer uso, uma face tem
//! um máximo de vértices, o trabalho total de triangulação tem teto (soma dos quadrados
//! dos lados das faces: 200 milhões), e os [`Limites`](crate::cena::Limites)
//! (`tamanho_max_bytes`, `max_nos`, `max_triangulos_lidos`) cortam arquivos grandes
//! demais. `max_nos` também limita o número de materiais (nomes distintos de `usemtl`,
//! conferido durante a leitura); as texturas nunca passam do número de materiais. O `.mtl` (e o que mais vier
//! de [`Recursos`]) é cobrado do mesmo orçamento de `tamanho_max_bytes`, e cada nome
//! de `mtllib` é lido uma vez só.
//!
//! # Decisões
//!
//! - `o` zera o grupo; `g` sem nome também (o nó fica com o nome do objeto).
//! - O `.mtl` é tolerante: linha mal formada é pulada e contada num aviso (já o OBJ
//!   dá erro). Estourar o orçamento de bytes de um `.mtl` dá erro, em vez de aviso.
//! - Se o mesmo material é definido duas vezes, vale a primeira definição.
//! - A cor e a textura dos materiais só são resolvidas no fim, então `mtllib` pode
//!   vir depois de `usemtl`.
//! - Só os materiais citados por `usemtl` entram em [`Cena::materiais`].

mod erro;
mod leitor;
mod linhas;
mod mtl;

pub use erro::ErroObj;

use crate::Acompanhamento;
use crate::cena::{Cena, Opcoes};
use crate::recursos::Recursos;

/// Lê um arquivo OBJ (Wavefront) a partir dos seus bytes, pedindo os arquivos externos a
/// `recursos`.
///
/// Devolve a cena com um nó por `o`/`g` com faces e a medição de chapa de cada um (ver
/// [`crate::cena::No::candidata`] e [`crate::cena::No::corpos`]). Para bytes corrompidos o
/// resultado é um [`ErroObj`], não um pânico. A memória usada fica limitada pelos
/// [`Limites`](crate::cena::Limites) e pelo tamanho do arquivo; quem lê arquivo não
/// confiável deve apertar os limites.
pub fn ler_obj(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroObj> {
    leitor::ler(bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_obj`], com cancelamento e progresso de `acomp` (veja [`crate::Acompanhamento`]).
pub fn ler_obj_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroObj> {
    leitor::ler(bytes, recursos, opcoes, acomp)
}
