//! A vista em DXF: as camadas nomeadas (`AX-PAREDE`, `AX-COTA`...) com cor e tipo de linha por
//! camada, em milímetros (`$INSUNITS` 4), no mesmo gravador R2000 do resto do programa.
//!
//! As cotas saem como `DIMENSION` com o bloco `*D` desenhado. A ligação a um objeto do projeto
//! (`modelo::LigacaoObjeto`) **não existe no DXF**: o `DIMASSOC` só liga a entidades, então o
//! gravador escreve a ligação pela posição, como faz com qualquer documento sem associação (as
//! pontas em cima de pontos de entidades do desenho). Ler o DXF de volta nunca devolve ligação a
//! objeto.

use crate::cotas::gravar_dxf_com_cotas;
use crate::dxf::{ErroDxf, Gravacao};

use super::Vista;

/// Grava a vista em DXF R2000 (bytes em texto) com os avisos do gravador.
pub fn para_dxf(vista: &Vista) -> Result<Gravacao, ErroDxf> {
    gravar_dxf_com_cotas(&vista.documento)
}
