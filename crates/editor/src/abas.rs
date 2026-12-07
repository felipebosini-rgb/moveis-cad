//! Abas da área de vistas: Planta, 3D e Prancha. Uma é grande por vez; também há o estado
//! "dividido lado a lado", com a Planta e o 3D visíveis (a Prancha é sempre uma aba grande só).

/// Uma aba da área de vistas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aba {
    Planta,
    Vista3d,
    /// As pranchas do CAD 2D (etapa 6C): a folha, as janelas de vista e o carimbo.
    Prancha,
}

impl Aba {
    pub fn titulo(self) -> &'static str {
        match self {
            Aba::Planta => "Planta",
            Aba::Vista3d => "3D",
            Aba::Prancha => "Prancha",
        }
    }

    /// Texto da aba que ainda não tem conteúdo. Desde a etapa 5D-1 nenhuma aba está vazia: a Planta
    /// mostra a vista gerada e o desenho livre.
    pub fn texto_vazio(self) -> Option<&'static str> {
        None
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

    /// Escolhe a aba ativa. Com a área dividida, a Planta e o 3D continuam visíveis; a Prancha é
    /// uma aba grande só e desfaz a divisão.
    pub fn selecionar(&mut self, aba: Aba) {
        self.ativa = aba;
        if aba == Aba::Prancha {
            self.dividida = false;
        }
    }

    /// Divide a área (Planta e 3D lado a lado). Com a Prancha ativa, a Planta passa a ser a ativa.
    pub fn dividir(&mut self) {
        self.dividida = true;
        if self.ativa == Aba::Prancha {
            self.ativa = Aba::Planta;
        }
    }

    /// Volta a uma aba grande só (a ativa).
    pub fn unir(&mut self) {
        self.dividida = false;
    }

    pub fn alternar_divisao(&mut self) {
        if self.dividida {
            self.unir();
        } else {
            self.dividir();
        }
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
        if self.dividida {
            aba != Aba::Prancha
        } else {
            self.ativa == aba
        }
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
    fn nenhuma_aba_esta_vazia_e_os_titulos_batem() {
        assert_eq!(Aba::Planta.texto_vazio(), None);
        assert_eq!(Aba::Vista3d.texto_vazio(), None);
        assert_eq!(Aba::Planta.titulo(), "Planta");
        assert_eq!(Aba::Vista3d.titulo(), "3D");
        assert_eq!(Aba::Prancha.texto_vazio(), None);
        assert_eq!(Aba::Prancha.titulo(), "Prancha");
    }

    #[test]
    fn a_prancha_e_sempre_uma_aba_grande_so() {
        let mut a = AreaDeVistas::default();
        a.dividir();
        a.selecionar(Aba::Prancha);
        assert!(!a.dividida(), "escolher a Prancha desfaz a divisão");
        assert_eq!(a.visiveis(), vec![Aba::Prancha]);
        assert!(a.esta_visivel(Aba::Prancha));
        assert!(!a.esta_visivel(Aba::Planta) && !a.esta_visivel(Aba::Vista3d));
        // Dividir com a Prancha ativa leva a Planta para a frente.
        a.dividir();
        assert_eq!(a.ativa(), Aba::Planta);
        assert_eq!(a.visiveis(), vec![Aba::Planta, Aba::Vista3d]);
        assert!(!a.esta_visivel(Aba::Prancha));
        a.alternar_divisao();
        assert!(!a.dividida());
        a.selecionar(Aba::Prancha);
        a.alternar_divisao();
        assert!(a.dividida() && a.ativa() == Aba::Planta);
    }
}
