//! DIMENSION. PENDENTE.

use acadrust::entities::Dimension;
use modelo::{Cota, Forma2D};

use super::Ctx;

impl Ctx<'_> {
    pub(super) fn cota(&mut self, _d: &Dimension) -> Forma2D {
        Forma2D::Cota(Cota::default())
    }
}
