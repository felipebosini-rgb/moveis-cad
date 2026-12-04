//! Acesso de leitura aos materiais e itens de ferragem que o motor usa.

use std::collections::BTreeMap;

use modelo::{Id, ItemFerragem, Material, Medida, Projeto, TipoMaterial};

/// Leitura de materiais e itens de ferragem (as cópias do catálogo dentro do projeto).
pub trait Catalogo {
    fn material(&self, id: Id<Material>) -> Option<&Material>;
    fn item(&self, id: Id<ItemFerragem>) -> Option<&ItemFerragem>;
}

impl Catalogo for Projeto {
    fn material(&self, id: Id<Material>) -> Option<&Material> {
        self.obter(id)
    }
    fn item(&self, id: Id<ItemFerragem>) -> Option<&ItemFerragem> {
        self.obter(id)
    }
}

/// Catálogo em memória, para testes e para usar o motor fora de um projeto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogoMapa {
    pub materiais: BTreeMap<Id<Material>, Material>,
    pub itens: BTreeMap<Id<ItemFerragem>, ItemFerragem>,
}

impl Catalogo for CatalogoMapa {
    fn material(&self, id: Id<Material>) -> Option<&Material> {
        self.materiais.get(&id)
    }
    fn item(&self, id: Id<ItemFerragem>) -> Option<&ItemFerragem> {
        self.itens.get(&id)
    }
}

/// Espessura e "tem veio" de um material do tipo chapa.
pub(crate) fn dados_chapa(c: &dyn Catalogo, id: Id<Material>) -> Option<(Medida, bool)> {
    match c.material(id).map(|m| &m.tipo) {
        Some(TipoMaterial::Chapa {
            espessura,
            tem_veio,
            ..
        }) => Some((*espessura, *tem_veio)),
        _ => None,
    }
}
