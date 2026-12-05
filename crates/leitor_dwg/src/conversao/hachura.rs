//! HATCH. PENDENTE.

use acadrust::entities::Hatch;
use modelo::Forma2D;

use super::Ctx;

impl Ctx<'_> {
    pub(super) fn hachura(&mut self, _h: &Hatch) -> Option<Forma2D> {
        self.ignorar("HATCH");
        None
    }
}
