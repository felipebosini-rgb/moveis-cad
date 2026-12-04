//! Abas da área de vistas: Planta e 3D. Uma é grande por vez; também há o estado "dividido
//! lado a lado", com as duas visíveis.

/// Uma aba da área de vistas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aba {
    Planta,
    Vista3d,
}

impl Aba {
    pub fn titulo(self) -> &'static str {
        match self {
            Aba::Planta => "Planta",
            Aba::Vista3d => "3D",
        }
    }

    /// Texto da aba que ainda não tem conteúdo.
    pub fn texto_vazio(self) -> Option<&'static str> {
        match self {
            Aba::Planta => Some("Planta 2D em breve"),
            Aba::Vista3d => None,
        }
    }
}

/// Estado da área de vistas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AreaDeVistas {
    ativa: Aba,
    dividida: bool,
}

impl Default for AreaDeVistas {
    fn default() -> Self {
        AreaDeVistas {
            ativa: Aba::Vista3d,
            dividida: false,
        }
    }
}

impl AreaDeVistas {
    /// A aba que recebe o teclado e o mouse (a grande, ou a do lado ativo se dividida).
    pub fn ativa(&self) -> Aba {
        self.ativa
    }

    pub fn dividida(&self) -> bool {
        self.dividida
    }

    /// Escolhe a aba ativa. Com a área dividida, as duas continuam visíveis.
    pub fn selecionar(&mut self, aba: Aba) {
        self.ativa = aba;
    }

    pub fn dividir(&mut self) {
        self.dividida = true;
    }

    /// Volta a uma aba grande só (a ativa).
    pub fn unir(&mut self) {
        self.dividida = false;
    }

    pub fn alternar_divisao(&mut self) {
        self.dividida = !self.dividida;
    }

    /// As abas visíveis, da esquerda para a direita: Planta e 3D se dividida, senão só a
    /// ativa.
    pub fn visiveis(&self) -> Vec<Aba> {
        if self.dividida {
            vec![Aba::Planta, Aba::Vista3d]
        } else {
            vec![self.ativa]
        }
    }

    pub fn esta_visivel(&self, aba: Aba) -> bool {
        self.dividida || self.ativa == aba
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeca_na_vista_3d_sozinha() {
        let a = AreaDeVistas::default();
        assert_eq!(a.ativa(), Aba::Vista3d);
        assert!(!a.dividida());
        assert_eq!(a.visiveis(), vec![Aba::Vista3d]);
    }

    #[test]
    fn so_uma_aba_grande_por_vez() {
        let mut a = AreaDeVistas::default();
        a.selecionar(Aba::Planta);
        assert_eq!(a.visiveis(), vec![Aba::Planta]);
        assert!(a.esta_visivel(Aba::Planta));
        assert!(!a.esta_visivel(Aba::Vista3d));
    }

    #[test]
    fn dividida_mostra_as_duas_lado_a_lado() {
        let mut a = AreaDeVistas::default();
        a.dividir();
        assert_eq!(a.visiveis(), vec![Aba::Planta, Aba::Vista3d]);
        assert!(a.esta_visivel(Aba::Planta) && a.esta_visivel(Aba::Vista3d));
        a.selecionar(Aba::Planta);
        assert_eq!(a.ativa(), Aba::Planta);
        assert_eq!(a.visiveis().len(), 2);
    }

    #[test]
    fn unir_volta_para_a_ativa() {
        let mut a = AreaDeVistas::default();
        a.dividir();
        a.selecionar(Aba::Planta);
        a.unir();
        assert_eq!(a.visiveis(), vec![Aba::Planta]);
    }

    #[test]
    fn alternar_divisao_vai_e_volta() {
        let mut a = AreaDeVistas::default();
        a.alternar_divisao();
        assert!(a.dividida());
        a.alternar_divisao();
        assert!(!a.dividida());
    }

    #[test]
    fn planta_esta_vazia_com_texto() {
        assert_eq!(Aba::Planta.texto_vazio(), Some("Planta 2D em breve"));
        assert_eq!(Aba::Vista3d.texto_vazio(), None);
        assert_eq!(Aba::Planta.titulo(), "Planta");
        assert_eq!(Aba::Vista3d.titulo(), "3D");
    }
}
