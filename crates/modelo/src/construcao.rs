//! Objetos de construção do Modo Arquitetura: fase da obra, nível, cômodo, piso e forro.
//! Medidas em milímetros decimais (`f64`). Especificação:
//! `docs/especificacoes/2026-12-04-objetos-de-construcao.md`.
//!
//! **Área e perímetro nunca são gravados**: saem sempre do contorno ([`Comodo::area`],
//! [`Comodo::perimetro`], [`VistaProjeto::area_efetiva_piso`]...), para não existir cópia
//! que possa discordar do desenho.

use serde::{Deserialize, Serialize};

use crate::ambiente::{Ambiente, Parede};
use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::comodo_de_paredes::detectar_contornos_de_paredes;
use crate::geometria::{PontoPlanta, area_poligono, perimetro_poligono};
use crate::id::Id;
use crate::projeto::{Projeto, VistaProjeto};

/// Mil milímetros por metro, ao quadrado: mm² em um m².
const MM2_POR_M2: f64 = 1_000_000.0;

/// Fase de um elemento numa reforma: o que já existe, o que sai e o que entra. A interface
/// usa para mostrar demolir e construir em cores. No JSON: `"existente"`, `"demolir"`,
/// `"construir"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fase {
    /// Já está na obra e fica.
    #[default]
    Existente,
    /// Está na obra e será demolido.
    Demolir,
    /// Ainda não existe e será construído.
    Construir,
}

/// Pavimento da obra (futuro `IfcBuildingStorey`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nivel {
    pub nome: String,
    /// Cota do piso acabado em relação ao zero da obra, em mm. Finita; pode ser negativa
    /// (subsolo).
    pub elevacao: f64,
    /// Altura do piso acabado ao piso do nível de cima, em mm (maior que zero).
    pub pe_direito: f64,
    /// Ordem de exibição.
    pub ordem: u32,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Cômodo: o espaço delimitado por um contorno na planta (futuro `IfcSpace`). É o que
/// recebe piso e forro. Diferente do [`Ambiente`], que é o rótulo da marcenaria (rateio de
/// custo), embora um cômodo possa apontar para ele.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comodo {
    pub nome: String,
    pub nivel: Id<Nivel>,
    /// Ambiente da marcenaria a que o cômodo corresponde, se houver.
    pub ambiente: Option<Id<Ambiente>>,
    /// Contorno fechado na planta, em mm: o último ponto liga ao primeiro, sem repeti-lo no
    /// fim. Polígono simples, em qualquer sentido (ver
    /// [`poligono_simples`](crate::poligono_simples)).
    pub contorno: Vec<PontoPlanta>,
    /// `None`: vale o pé-direito do nível. Se houver, maior que zero.
    pub pe_direito: Option<f64>,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Comodo {
    /// Área do contorno em mm², calculada do contorno (nunca gravada).
    pub fn area(&self) -> f64 {
        area_poligono(&self.contorno)
    }

    /// Área do contorno em m².
    pub fn area_m2(&self) -> f64 {
        self.area() / MM2_POR_M2
    }

    /// Perímetro do contorno em mm, calculado do contorno.
    pub fn perimetro(&self) -> f64 {
        perimetro_poligono(&self.contorno)
    }
}

/// Revestimento de piso de um cômodo (futuro `IfcCovering` do tipo `FLOORING`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piso {
    pub comodo: Id<Comodo>,
    /// Descrição livre, por exemplo "Porcelanato 90x90".
    pub acabamento: String,
    pub material: Option<Id<Material>>,
    /// Espessura em mm (não negativa).
    pub espessura: f64,
    /// `None`: o piso cobre o contorno do cômodo inteiro. `Some`: uma região, com as mesmas
    /// regras de polígono do cômodo e contida nele.
    pub contorno: Option<Vec<PontoPlanta>>,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Forro de um cômodo (futuro `IfcCovering` do tipo `CEILING`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Forro {
    pub comodo: Id<Comodo>,
    /// Descrição livre, por exemplo "Gesso liso".
    pub acabamento: String,
    pub material: Option<Id<Material>>,
    /// Do piso do nível até a face de baixo do forro, em mm (maior que zero). Com a
    /// espessura, não passa do pé-direito efetivo do cômodo: `altura + espessura <=
    /// pé-direito` (o forro não atravessa a laje).
    pub altura: f64,
    /// Espessura em mm (não negativa).
    pub espessura: f64,
    /// `None`: o contorno do cômodo inteiro; `Some`: uma região (ver [`Piso::contorno`]).
    pub contorno: Option<Vec<PontoPlanta>>,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl VistaProjeto<'_> {
    /// Pé-direito efetivo do cômodo, em mm: o próprio, ou o do nível. `None` se o cômodo (ou
    /// o nível dele) não existe.
    pub fn pe_direito_efetivo(self, comodo: Id<Comodo>) -> Option<f64> {
        let c = self.obter(comodo)?;
        match c.pe_direito {
            Some(p) => Some(p),
            None => self.obter(c.nivel).map(|n| n.pe_direito),
        }
    }

    /// Área efetiva do piso em mm²: a da região própria, ou a do cômodo inteiro. `None` se o
    /// piso ou o cômodo não existe.
    pub fn area_efetiva_piso(self, piso: Id<Piso>) -> Option<f64> {
        let p = self.obter(piso)?;
        self.area_da_regiao(p.comodo, p.contorno.as_deref())
    }

    /// Área efetiva do forro em mm²: a da região própria, ou a do cômodo inteiro.
    pub fn area_efetiva_forro(self, forro: Id<Forro>) -> Option<f64> {
        let f = self.obter(forro)?;
        self.area_da_regiao(f.comodo, f.contorno.as_deref())
    }

    fn area_da_regiao(self, comodo: Id<Comodo>, regiao: Option<&[PontoPlanta]>) -> Option<f64> {
        let c = self.obter(comodo)?;
        Some(area_poligono(regiao.unwrap_or(&c.contorno)))
    }

    /// Detecta os contornos fechados de cômodos delimitados pelas paredes ativas
    /// (`fase != Fase::Demolir`) de um [`Ambiente`].
    pub fn detectar_contornos_de_ambiente(self, ambiente: Id<Ambiente>) -> Vec<Vec<PontoPlanta>> {
        let segmentos: Vec<(PontoPlanta, PontoPlanta)> = self
            .paredes()
            .iter()
            .filter(|(_, p)| p.ambiente == ambiente && p.fase != Fase::Demolir)
            .map(|(_, p)| (p.inicio, p.fim))
            .collect();
        detectar_contornos_de_paredes(&segmentos)
    }

    /// Nível efetivo da parede: o próprio [`Parede::nivel`] ou, se `None`, o do seu
    /// [`Ambiente`]. `None` se a parede (ou o ambiente) não existir ou estiver no nível
    /// implícito.
    pub fn nivel_efetivo_parede(self, parede: Id<Parede>) -> Option<Id<Nivel>> {
        let p = self.obter(parede)?;
        self.nivel_da_parede(p)
    }

    /// Nível efetivo de uma [`Parede`] (próprio ou herdado do ambiente).
    pub fn nivel_da_parede(self, parede: &Parede) -> Option<Id<Nivel>> {
        parede
            .nivel
            .or_else(|| self.obter(parede.ambiente).and_then(|a| a.nivel))
    }
}

impl Projeto {
    /// Pé-direito efetivo do cômodo, em mm (ver [`VistaProjeto::pe_direito_efetivo`]).
    pub fn pe_direito_efetivo(&self, comodo: Id<Comodo>) -> Option<f64> {
        self.vista().pe_direito_efetivo(comodo)
    }

    /// Área efetiva do piso em mm² (ver [`VistaProjeto::area_efetiva_piso`]).
    pub fn area_efetiva_piso(&self, piso: Id<Piso>) -> Option<f64> {
        self.vista().area_efetiva_piso(piso)
    }

    /// Área efetiva do forro em mm² (ver [`VistaProjeto::area_efetiva_forro`]).
    pub fn area_efetiva_forro(&self, forro: Id<Forro>) -> Option<f64> {
        self.vista().area_efetiva_forro(forro)
    }

    /// Detecta os contornos fechados de cômodos pelas paredes de um [`Ambiente`] (ver
    /// [`VistaProjeto::detectar_contornos_de_ambiente`]).
    pub fn detectar_contornos_de_ambiente(&self, ambiente: Id<Ambiente>) -> Vec<Vec<PontoPlanta>> {
        self.vista().detectar_contornos_de_ambiente(ambiente)
    }

    /// Nível efetivo da parede (ver [`VistaProjeto::nivel_efetivo_parede`]).
    pub fn nivel_efetivo_parede(&self, parede: Id<Parede>) -> Option<Id<Nivel>> {
        self.vista().nivel_efetivo_parede(parede)
    }
}

/// Seção transversal de um [`Pilar`] na planta, em milímetros.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum PerfilPilar {
    /// Pilar retangular ou quadrado centrado em `centro`, com `largura` ao longo do eixo local X
    /// (rotacionado de `angulo_graus` no sentido anti-horário) e `profundidade` ao longo do Y local.
    Retangular {
        centro: PontoPlanta,
        largura: f64,
        profundidade: f64,
        #[serde(default)]
        angulo_graus: f64,
    },
    /// Pilar circular centrado em `centro`.
    Circular { centro: PontoPlanta, raio: f64 },
}

impl PerfilPilar {
    /// Centro da seção na planta, em mm.
    pub fn centro(&self) -> PontoPlanta {
        match *self {
            Self::Retangular { centro, .. } | Self::Circular { centro, .. } => centro,
        }
    }

    /// Área da seção transversal em mm².
    pub fn area(&self) -> f64 {
        match *self {
            Self::Retangular {
                largura,
                profundidade,
                ..
            } => largura * profundidade,
            Self::Circular { raio, .. } => std::f64::consts::PI * raio * raio,
        }
    }
}

/// Pilar estrutural da obra (`IfcColumn`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pilar {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub ambiente: Option<Id<Ambiente>>,
    pub material: Option<Id<Material>>,
    pub perfil: PerfilPilar,
    /// Cota da base do pilar em relação ao piso do nível, em mm (finita; padrão 0,0).
    pub elevacao_base: f64,
    /// Altura do pilar da base ao topo, em mm (maior que zero).
    pub altura: f64,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Pilar {
    /// Área da seção transversal em mm².
    pub fn area_secao(&self) -> f64 {
        self.perfil.area()
    }

    /// Volume bruto em mm³.
    pub fn volume(&self) -> f64 {
        self.area_secao() * self.altura
    }

    /// Os quatro cantos do pilar retangular na planta, ou `None` para pilar circular.
    pub fn cantos_retangulo(&self) -> Option<[PontoPlanta; 4]> {
        let PerfilPilar::Retangular {
            centro,
            largura,
            profundidade,
            angulo_graus,
        } = self.perfil
        else {
            return None;
        };
        let rad = angulo_graus.to_radians();
        let (s, c) = rad.sin_cos();
        let ml = largura * 0.5;
        let mp = profundidade * 0.5;
        let locais = [(-ml, -mp), (ml, -mp), (ml, mp), (-ml, mp)];
        Some(locais.map(|(lx, ly)| {
            PontoPlanta::novo(centro.x + lx * c - ly * s, centro.y + lx * s + ly * c)
        }))
    }
}

/// Viga estrutural da obra (`IfcBeam`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viga {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub ambiente: Option<Id<Ambiente>>,
    pub material: Option<Id<Material>>,
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    /// Largura da seção transversal em planta, em mm (maior que zero).
    pub largura: f64,
    /// Altura da seção transversal na vertical, em mm (maior que zero).
    pub altura: f64,
    /// Cota da face inferior da viga em relação ao piso do nível, em mm (finita).
    pub elevacao_base: f64,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Viga {
    /// Comprimento do eixo da viga em planta, em mm.
    pub fn comprimento(&self) -> f64 {
        (self.fim.x - self.inicio.x).hypot(self.fim.y - self.inicio.y)
    }

    /// Volume bruto em mm³.
    pub fn volume(&self) -> f64 {
        self.comprimento() * self.largura * self.altura
    }

    /// Os quatro cantos da projeção em planta da viga.
    pub fn cantos_planta(&self) -> Option<[PontoPlanta; 4]> {
        let dx = self.fim.x - self.inicio.x;
        let dy = self.fim.y - self.inicio.y;
        let comp = dx.hypot(dy);
        if comp <= crate::geometria::TOLERANCIA_POLIGONO {
            return None;
        }
        let nx = -dy / comp * (self.largura * 0.5);
        let ny = dx / comp * (self.largura * 0.5);
        Some([
            PontoPlanta::novo(self.inicio.x - nx, self.inicio.y - ny),
            PontoPlanta::novo(self.fim.x - nx, self.fim.y - ny),
            PontoPlanta::novo(self.fim.x + nx, self.fim.y + ny),
            PontoPlanta::novo(self.inicio.x + nx, self.inicio.y + ny),
        ])
    }
}

/// Laje estrutural da obra (`IfcSlab`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laje {
    pub nome: String,
    pub nivel: Id<Nivel>,
    pub ambiente: Option<Id<Ambiente>>,
    pub material: Option<Id<Material>>,
    /// Contorno externo fechado na planta, em mm (polígono simples).
    pub contorno: Vec<PontoPlanta>,
    /// Aberturas internas (furos, caixas de escada, shafts) na planta, cada uma como polígono
    /// simples. Omitido do JSON quando vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aberturas: Vec<Vec<PontoPlanta>>,
    /// Cota da face superior da laje em relação ao piso do nível, em mm (finita; ex.: 0,0 para laje
    /// do pavimento ou `pe_direito` para laje de cobertura do nível).
    pub elevacao_topo: f64,
    /// Espessura da laje para baixo a partir de `elevacao_topo`, em mm (maior que zero).
    pub espessura: f64,
    pub fase: Fase,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl Laje {
    /// Área líquida em planta em mm² (contorno externo menos aberturas internas).
    pub fn area(&self) -> f64 {
        let bruta = area_poligono(&self.contorno);
        let furos: f64 = self.aberturas.iter().map(|a| area_poligono(a)).sum();
        (bruta - furos).max(0.0)
    }

    /// Área líquida em m².
    pub fn area_m2(&self) -> f64 {
        self.area() / MM2_POR_M2
    }

    /// Volume líquido em mm³.
    pub fn volume(&self) -> f64 {
        self.area() * self.espessura
    }
}
