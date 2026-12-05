//! O construtor comum das vistas: o documento em montagem, as camadas, os avisos, os tetos e
//! as funções que acrescentam cada tipo de entidade com `Id` derivado.

use modelo::{
    COR_POR_CAMADA, Camada, Documento2D, ESPESSURA_POR_CAMADA, Entidade2D, EstiloCota, Forma2D,
    Hachura, Id, IdQualquer, Linha, Polilinha, Propriedades, Texto, TipoLinha, Uuid, VerticePoli,
    Vetor3D,
};

use super::ids::{Ids, TipoDeVista};
use super::{AvisoDaVista, CodigoDeAviso, ParametrosVista};

/// Os nomes das camadas das vistas (convenção `AX-`, do Axiordos).
pub mod camadas {
    pub const PAREDE: &str = "AX-PAREDE";
    pub const PAREDE_DEMOLIR: &str = "AX-PAREDE-DEMOLIR";
    pub const PAREDE_CONSTRUIR: &str = "AX-PAREDE-CONSTRUIR";
    pub const HACHURA: &str = "AX-HACHURA";
    pub const ABERTURA: &str = "AX-ABERTURA";
    pub const GIRO: &str = "AX-ABERTURA-GIRO";
    pub const MOVEL: &str = "AX-MOVEL";
    pub const MOVEL_ACIMA: &str = "AX-MOVEL-ACIMA";
    pub const CHAPA: &str = "AX-CHAPA";
    pub const COTA: &str = "AX-COTA";
    pub const TEXTO: &str = "AX-TEXTO";
    pub const EIXO: &str = "AX-EIXO";
    pub const PISO: &str = "AX-PISO";
    pub const LAJE: &str = "AX-LAJE";
}

/// Nome do estilo de cota das vistas.
pub const ESTILO_DE_COTA: &str = "AX-COTA";

/// Nome do tipo de linha tracejado das vistas.
pub const TRACEJADO: &str = "DASHED";
/// Nome do tipo de linha de eixo das vistas.
pub const EIXO_TL: &str = "CENTER";

pub(crate) struct Construtor<'a> {
    pub doc: Documento2D,
    pub avisos: Vec<AvisoDaVista>,
    pub p: &'a ParametrosVista,
    ids: Ids,
    entidades: usize,
    teto_avisado: bool,
}

/// Camada: nome, cor ACI, tipo de linha e espessura em centésimos de mm.
const CAMADAS: [(&str, i32, &str, i32); 14] = [
    (camadas::PAREDE, 7, "Continuous", 50),
    (camadas::PAREDE_DEMOLIR, 2, TRACEJADO, 50),
    (camadas::PAREDE_CONSTRUIR, 1, "Continuous", 50),
    (camadas::HACHURA, 8, "Continuous", 13),
    (camadas::ABERTURA, 4, "Continuous", 25),
    (camadas::GIRO, 4, TRACEJADO, 13),
    (camadas::MOVEL, 5, "Continuous", 25),
    (camadas::MOVEL_ACIMA, 5, TRACEJADO, 18),
    (camadas::CHAPA, 8, "Continuous", 13),
    (camadas::COTA, 3, "Continuous", 18),
    (camadas::TEXTO, 7, "Continuous", 18),
    (camadas::EIXO, 1, EIXO_TL, 13),
    (camadas::PISO, 7, "Continuous", 70),
    (camadas::LAJE, 8, TRACEJADO, 25),
];

impl<'a> Construtor<'a> {
    pub(crate) fn novo(p: &'a ParametrosVista, vista: TipoDeVista) -> Self {
        let mut doc = Documento2D::novo();
        doc.unidade = 4;
        // Os tipos de linha vêm em mm de papel; `$LTSCALE` os leva para o modelo.
        doc.escala_tipos_linha = p.escala_valida();
        let mut tracejado = TipoLinha::novo(TRACEJADO);
        tracejado.descricao = "Dashed".into();
        tracejado.elementos = vec![3.0, -1.5];
        let mut eixo = TipoLinha::novo(EIXO_TL);
        eixo.descricao = "Center".into();
        eixo.elementos = vec![12.0, -2.0, 2.0, -2.0];
        doc.tipos_linha.push(tracejado);
        doc.tipos_linha.push(eixo);
        for (nome, cor, tipo, espessura) in CAMADAS {
            let mut c = Camada::nova(nome);
            c.cor = cor;
            c.tipo_linha = tipo.into();
            c.espessura = espessura;
            doc.camadas.push(c);
        }
        doc.estilos_cota.push(estilo_de_cota(p.escala_valida()));
        Construtor {
            doc,
            avisos: Vec::new(),
            p,
            ids: Ids::novo(vista),
            entidades: 0,
            teto_avisado: false,
        }
    }

    pub(crate) fn aviso(
        &mut self,
        codigo: CodigoDeAviso,
        objeto: Option<IdQualquer>,
        mensagem: impl Into<String>,
    ) {
        self.avisos.push(AvisoDaVista {
            codigo,
            objeto,
            mensagem: mensagem.into(),
        });
    }

    pub(crate) fn id(&mut self, base: Uuid, papel: &str, indice: u32) -> Id<Entidade2D> {
        self.ids.id(base, papel, indice)
    }

    /// O teto de entidades foi atingido? (avisa uma vez)
    fn cheio(&mut self) -> bool {
        if self.entidades >= self.p.limites.max_entidades {
            if !self.teto_avisado {
                self.teto_avisado = true;
                let n = self.p.limites.max_entidades;
                self.aviso(
                    CodigoDeAviso::LimiteDeEntidades,
                    None,
                    format!("A vista chegou ao teto de {n} entidades; o resto não foi desenhado."),
                );
            }
            return true;
        }
        false
    }

    pub(crate) fn empurrar(&mut self, id: Id<Entidade2D>, camada: &str, forma: Forma2D) -> bool {
        if self.cheio() {
            return false;
        }
        let comuns = Propriedades {
            camada: camada.to_owned(),
            cor: COR_POR_CAMADA,
            espessura: ESPESSURA_POR_CAMADA,
            ..Propriedades::default()
        };
        self.doc.modelo.push(Entidade2D { id, comuns, forma });
        self.entidades += 1;
        true
    }

    pub(crate) fn linha(
        &mut self,
        id: Id<Entidade2D>,
        camada: &str,
        a: (f64, f64),
        b: (f64, f64),
    ) -> bool {
        if !(super::geo::finito(a) && super::geo::finito(b)) {
            return false;
        }
        self.empurrar(
            id,
            camada,
            Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(a.0, a.1, 0.0),
                fim: Vetor3D::novo(b.0, b.1, 0.0),
            }),
        )
    }

    pub(crate) fn polilinha(
        &mut self,
        id: Id<Entidade2D>,
        camada: &str,
        pts: &[(f64, f64)],
        fechada: bool,
    ) -> bool {
        if pts.len() < 2 || !pts.iter().all(|&p| super::geo::finito(p)) {
            return false;
        }
        let mut pl = Polilinha {
            fechada,
            ..Polilinha::default()
        };
        for &(x, y) in pts {
            pl.acrescentar(x, y, 0.0);
        }
        self.empurrar(id, camada, Forma2D::Polilinha(pl))
    }

    pub(crate) fn arco(
        &mut self,
        id: Id<Entidade2D>,
        camada: &str,
        centro: (f64, f64),
        raio: f64,
        inicio: f64,
        fim: f64,
    ) -> bool {
        if !(super::geo::finito(centro) && raio.is_finite() && raio > 0.0) {
            return false;
        }
        self.empurrar(
            id,
            camada,
            Forma2D::Arco(modelo::Arco {
                centro: Vetor3D::novo(centro.0, centro.1, 0.0),
                raio,
                angulo_inicio: inicio,
                angulo_fim: fim,
            }),
        )
    }

    /// Hachura (padrão do usuário a 45 graus, ou outro ângulo, ou sólida) sobre os polígonos.
    pub(crate) fn hachura(
        &mut self,
        id: Id<Entidade2D>,
        camada: &str,
        poligonos: &[Vec<(f64, f64)>],
        padrao: Padrao,
    ) -> bool {
        if poligonos.is_empty() {
            return false;
        }
        let mut h = Hachura::default();
        match padrao {
            Padrao::Solido => h.definir_solida(),
            Padrao::Diagonal {
                angulo,
                espacamento,
            } => h.definir_usuario(angulo, espacamento, false),
        }
        for pts in poligonos {
            if pts.len() < 3 || !pts.iter().all(|&p| super::geo::finito(p)) {
                continue;
            }
            h.contornos.push(modelo::ContornoHachura {
                flags: 3,
                vertices: pts
                    .iter()
                    .map(|&(x, y)| VerticePoli::novo(x, y, 0.0))
                    .collect(),
                fechado: true,
                bordas: Vec::new(),
            });
        }
        if h.contornos.is_empty() {
            return false;
        }
        self.empurrar(id, camada, Forma2D::Hachura(h))
    }

    /// Texto centrado no ponto (alinhamento "meio centro").
    pub(crate) fn texto_centrado(
        &mut self,
        id: Id<Entidade2D>,
        centro: (f64, f64),
        altura: f64,
        valor: &str,
        rotacao: f64,
    ) -> bool {
        self.texto(id, centro, altura, valor, rotacao, (1, 2))
    }

    pub(crate) fn texto(
        &mut self,
        id: Id<Entidade2D>,
        ponto: (f64, f64),
        altura: f64,
        valor: &str,
        rotacao: f64,
        alinhamento: (i32, i32),
    ) -> bool {
        if !(super::geo::finito(ponto) && altura.is_finite() && altura > 0.0 && rotacao.is_finite())
        {
            return false;
        }
        let p = Vetor3D::novo(ponto.0, ponto.1, 0.0);
        self.empurrar(
            id,
            camadas::TEXTO,
            Forma2D::Texto(Texto {
                posicao: p,
                ponto_alinhamento: p,
                altura,
                rotacao,
                valor: valor.to_owned(),
                alinhamento_h: alinhamento.0,
                alinhamento_v: alinhamento.1,
                ..Texto::default()
            }),
        )
    }
}

/// O padrão de uma hachura gerada.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Padrao {
    Solido,
    Diagonal { angulo: f64, espacamento: f64 },
}

/// O estilo de cota das vistas: o padrão do programa em mm de papel (setas e texto de 2,5 mm),
/// `DIMSCALE` igual à escala, setas cheias (o desenho de tique, DIMTSZ, o programa ainda não faz) e
/// números inteiros em mm.
fn estilo_de_cota(escala: f64) -> EstiloCota {
    let mut e = EstiloCota::padrao(ESTILO_DE_COTA);
    e.definir(40, format!("{escala}")); // DIMSCALE
    e.definir(271, "0"); // DIMDEC: milímetros inteiros
    e
}
