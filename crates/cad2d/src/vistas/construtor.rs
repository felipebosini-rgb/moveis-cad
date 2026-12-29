//! O construtor comum das vistas: o documento em montagem, as camadas, os avisos, os tetos e
//! as funções que acrescentam cada tipo de entidade com `Id` derivado.

use std::collections::{BTreeMap, HashMap};

use modelo::{
    Bloco, COR_POR_CAMADA, Camada, Cota, Documento2D, ESPESSURA_POR_CAMADA, Entidade2D, EstiloCota,
    Forma2D, Hachura, Id, IdQualquer, Linha, Polilinha, Propriedades, Texto, TipoLinha, Uuid,
    VerticePoli, Vetor3D,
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
    pub const QUARENTENA: &str = "AX-QUARENTENA";
    pub const COBERTURA: &str = "AX-COBERTURA";
    pub const ESCADA: &str = "AX-ESCADA";
    pub const PONTOS: &str = "AX-PONTOS";
    pub const QUADRO: &str = "AX-QUADRO";
    pub const COMODO: &str = "AX-COMODO";
    pub const FORRO: &str = "AX-FORRO";
    pub const JUNTA: &str = "AX-PISO-JUNTA";
    pub const PILAR: &str = "AX-PILAR";
    pub const VIGA: &str = "AX-VIGA";
    pub const ELETRO: &str = "AX-ELETRO";
    pub const ELETRO_DETALHE: &str = "AX-ELETRO-DETALHE";
    pub const ELETRO_ACIMA: &str = "AX-ELETRO-ACIMA";
    pub const ELETRO_DETALHE_ACIMA: &str = "AX-ELETRO-DETALHE-ACIMA";
    /// Eletroduto da planta de instalações (E2a): contínuo no teto e na parede, tracejado no piso.
    pub const ELETRODUTO: &str = "AX-ELETRODUTO";
}

/// Nome do estilo de cota das vistas.
pub const ESTILO_DE_COTA: &str = "AX-COTA";

/// O estilo das cotas à mão no desenho livre da planta (sem vista): a mesma letra e as mesmas setas
/// das cotas automáticas, na escala padrão (ver [`preparar_cota_livre`](super::preparar_cota_livre)).
pub const ESTILO_DE_COTA_LIVRE: &str = "AX-COTA-LIVRE";

/// Nome do tipo de linha tracejado das vistas.
pub const TRACEJADO: &str = "DASHED";
/// Nome do tipo de linha de eixo das vistas.
pub const EIXO_TL: &str = "CENTER";

pub(crate) struct Construtor<'a> {
    pub doc: Documento2D,
    pub avisos: Vec<AvisoDaVista>,
    pub p: &'a ParametrosVista,
    ids: Ids,
    /// De qual objeto do modelo (o `uuid` que deu o `Id`) cada entidade gerada veio. A planta usa
    /// isso para selecionar o objeto clicando na entidade gerada (ver [`Vista::origens`]).
    pub origens: BTreeMap<Id<Entidade2D>, Uuid>,
    entidades: usize,
    teto_avisado: bool,
    cotas: usize,
    cotas_avisado: bool,
}

/// Camada: nome, cor ACI, tipo de linha e espessura em centésimos de mm.
pub(crate) const CAMADAS: [(&str, i32, &str, i32); 14] = [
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

/// Camadas acrescentadas sob demanda apenas quando a vista desenha entidades nelas, preservando
/// byte a byte o DXF de projetos sem esses elementos.
const CAMADAS_OPCIONAIS: [(&str, i32, &str, i32); 14] = [
    (camadas::COBERTURA, 6, "Continuous", 35),
    (camadas::ESCADA, 7, "Continuous", 25),
    (camadas::PONTOS, 6, "Continuous", 18),
    (camadas::QUADRO, 7, "Continuous", 18),
    (camadas::COMODO, 7, "Continuous", 35),
    (camadas::FORRO, 4, TRACEJADO, 25),
    (camadas::JUNTA, 8, "Continuous", 13),
    (camadas::PILAR, 7, "Continuous", 25),
    (camadas::VIGA, 7, "Continuous", 25),
    // Eletrodomésticos gerados por código (PR 6): contorno e detalhe, e os de cima do corte, tracejados.
    (camadas::ELETRO, 8, "Continuous", 25),
    (camadas::ELETRO_DETALHE, 8, "Continuous", 13),
    (camadas::ELETRO_ACIMA, 8, TRACEJADO, 18),
    (camadas::ELETRO_DETALHE_ACIMA, 8, TRACEJADO, 13),
    // Eletroduto da planta de instalações (E2a): só sai quando a planta o desenha.
    (camadas::ELETRODUTO, 5, "Continuous", 18),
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
        doc.estilos_cota
            .push(estilo_de_cota(ESTILO_DE_COTA, p.escala_valida()));
        Construtor {
            doc,
            avisos: Vec::new(),
            p,
            ids: Ids::novo(vista),
            origens: BTreeMap::new(),
            entidades: 0,
            teto_avisado: false,
            cotas: 0,
            cotas_avisado: false,
        }
    }

    /// Registra a camada `AX-QUARENTENA` (laranja ACI 30, tracejada) sob demanda,
    /// preservando a tabela de camadas inalterada em projetos sem blocos isolados.
    pub(crate) fn garantir_camada_quarentena(&mut self) {
        if self
            .doc
            .camadas
            .iter()
            .any(|c| c.nome == camadas::QUARENTENA)
        {
            return;
        }
        let mut c = Camada::nova(camadas::QUARENTENA);
        c.cor = 30;
        c.tipo_linha = TRACEJADO.into();
        c.espessura = 25;
        self.doc.camadas.push(c);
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
        let id = self.ids.id(base, papel, indice);
        self.origens.insert(id, base);
        id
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

    fn garantir_camada_opcional(&mut self, camada: &str) {
        let Some(&(nome, cor, tipo, espessura)) =
            CAMADAS_OPCIONAIS.iter().find(|&&(n, _, _, _)| n == camada)
        else {
            return;
        };
        if self.doc.camadas.iter().any(|c| c.nome == nome) {
            return;
        }
        let mut c = Camada::nova(nome);
        c.cor = cor;
        c.tipo_linha = tipo.into();
        c.espessura = espessura;
        self.doc.camadas.push(c);
    }

    pub(crate) fn empurrar(&mut self, id: Id<Entidade2D>, camada: &str, forma: Forma2D) -> bool {
        if self.cheio() {
            return false;
        }
        self.garantir_camada_opcional(camada);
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

    /// Acrescenta uma cota (linear ou alinhada) já com as pontas, a linha e as ligações. O bloco
    /// `*D` dela é desenhado de uma vez, para todas, em [`Construtor::fechar_cotas`]. Respeita o
    /// teto de cotas.
    pub(crate) fn cota(&mut self, base: Uuid, papel: &str, indice: u32, mut cota: Cota) -> bool {
        if self.cotas >= self.p.limites.max_cotas {
            if !self.cotas_avisado {
                self.cotas_avisado = true;
                let n = self.p.limites.max_cotas;
                self.aviso(
                    CodigoDeAviso::LimiteDeObjetos,
                    None,
                    format!("A vista chegou ao teto de {n} cotas; o resto não foi cotado."),
                );
            }
            return false;
        }
        cota.estilo = ESTILO_DE_COTA.to_owned();
        cota.desatualizada = true;
        // O bloco `*Dn` já entra (vazio) com o nome combinado: o redesenho em lote acha o bloco
        // pelo nome e só troca o conteúdo; sem bloco ele refaria a tabela de blocos a cada cota
        // (custo quadrático com milhares de cotas).
        cota.nome_bloco = format!("*D{}", self.cotas + 1);
        let bloco = Bloco::novo(cota.nome_bloco.clone());
        let id = self.id(base, papel, indice);
        if self.empurrar(id, camadas::COTA, Forma2D::Cota(cota)) {
            self.doc.blocos.push(bloco);
            self.cotas += 1;
            return true;
        }
        false
    }

    /// Desenha os blocos de todas as cotas acrescentadas, dá aos desenhos dentro dos blocos `Id`
    /// derivados (o redesenho sorteia) e tira a cota que não pôde ser desenhada, com aviso.
    /// Devolve quantas cotas ficaram.
    pub(crate) fn fechar_cotas(&mut self) -> usize {
        if self.cotas == 0 {
            return 0;
        }
        let r = crate::cotas::atualizar_cotas(&mut self.doc);
        for texto in r.avisos {
            self.aviso(CodigoDeAviso::CotaNaoGerada, None, texto);
        }
        let desenhados: std::collections::HashSet<String> = self
            .doc
            .blocos
            .iter()
            .filter(|b| !b.entidades.is_empty())
            .map(|b| b.nome.to_ascii_lowercase())
            .collect();
        let sem_bloco: Vec<Id<Entidade2D>> = self
            .doc
            .modelo
            .iter()
            .filter(|e| {
                matches!(&e.forma, Forma2D::Cota(c)
                    if !desenhados.contains(&c.nome_bloco.to_ascii_lowercase()))
            })
            .map(|e| e.id)
            .collect();
        rederivar_ids_dos_blocos(&mut self.doc, &mut self.ids, None);
        if !sem_bloco.is_empty() {
            self.aviso(
                CodigoDeAviso::CotaNaoGerada,
                None,
                format!(
                    "{} cota(s) não puderam ser desenhadas (número fora do limite) e ficaram de fora.",
                    sem_bloco.len()
                ),
            );
            let fora: std::collections::HashSet<Id<Entidade2D>> =
                sem_bloco.iter().copied().collect();
            self.doc.modelo.retain(|e| !fora.contains(&e.id));
            self.doc.blocos.retain(|b| !b.entidades.is_empty());
            self.cotas -= sem_bloco.len().min(self.cotas);
        }
        self.cotas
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

    pub(crate) fn circulo(
        &mut self,
        id: Id<Entidade2D>,
        camada: &str,
        centro: (f64, f64),
        raio: f64,
    ) -> bool {
        if !(super::geo::finito(centro) && raio.is_finite() && raio > 0.0) {
            return false;
        }
        self.empurrar(
            id,
            camada,
            Forma2D::Circulo(modelo::Circulo {
                centro: Vetor3D::novo(centro.0, centro.1, 0.0),
                raio,
            }),
        )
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
            Padrao::Concreto { espacamento } => h.definir_usuario(45.0, espacamento, true),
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

    /// Troca a cor (ACI) de uma entidade já desenhada, pelo id.
    pub(crate) fn colorir(&mut self, id: Id<Entidade2D>, cor: i32) {
        if let Some(e) = self.doc.modelo.iter_mut().rev().find(|e| e.id == id) {
            e.comuns.cor = cor;
        }
    }

    /// Põe a entidade já desenhada no tipo de linha tracejado (o eletroduto do piso, E2a).
    pub(crate) fn tracejar(&mut self, id: Id<Entidade2D>) {
        if let Some(e) = self.doc.modelo.iter_mut().rev().find(|e| e.id == id) {
            e.comuns.tipo_linha = TRACEJADO.to_owned();
        }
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

    /// Texto sem giro na camada dada (o quadro da marcenaria escreve na `AX-QUADRO`). Mesmas regras de
    /// [`Construtor::texto`].
    pub(crate) fn texto_na_camada(
        &mut self,
        id: Id<Entidade2D>,
        camada: &str,
        ponto: (f64, f64),
        altura: f64,
        valor: &str,
        alinhamento: (i32, i32),
    ) -> bool {
        if !(super::geo::finito(ponto) && altura.is_finite() && altura > 0.0) {
            return false;
        }
        let p = Vetor3D::novo(ponto.0, ponto.1, 0.0);
        self.empurrar(
            id,
            camada,
            Forma2D::Texto(Texto {
                posicao: p,
                ponto_alinhamento: p,
                altura,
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
    Concreto { espacamento: f64 },
}

/// Um estilo de cota `nome` das vistas: o padrão do programa em mm de papel (setas e texto de 2,5
/// mm), `DIMSCALE` igual à escala, setas cheias (o desenho de tique, DIMTSZ, o programa ainda não
/// faz) e números inteiros em mm.
pub(crate) fn estilo_de_cota(nome: &str, escala: f64) -> EstiloCota {
    let mut e = EstiloCota::padrao(nome);
    e.definir(40, format!("{escala}")); // DIMSCALE
    e.definir(271, "0"); // DIMDEC: milímetros inteiros
    e
}

/// Dá aos desenhos dentro dos blocos `*D` das cotas `Id` derivados do `Id` da cota (o redesenho
/// das cotas sorteia). `so_estas` limita às cotas dadas; `None` vale para todas.
pub(crate) fn rederivar_ids_dos_blocos(
    doc: &mut Documento2D,
    ids: &mut Ids,
    so_estas: Option<&std::collections::HashSet<Id<Entidade2D>>>,
) {
    let por_nome: HashMap<String, usize> = doc
        .blocos
        .iter()
        .enumerate()
        .map(|(i, b)| (b.nome.to_ascii_lowercase(), i))
        .collect();
    let alvos: Vec<(Id<Entidade2D>, usize)> = doc
        .modelo
        .iter()
        .filter_map(|e| {
            let Forma2D::Cota(c) = &e.forma else {
                return None;
            };
            if so_estas.is_some_and(|s| !s.contains(&e.id)) || c.nome_bloco.is_empty() {
                return None;
            }
            por_nome
                .get(&c.nome_bloco.to_ascii_lowercase())
                .map(|&i| (e.id, i))
        })
        .collect();
    for (cota, i) in alvos {
        let n = doc.blocos[i].entidades.len();
        let novos: Vec<Id<Entidade2D>> = (0..n)
            .map(|k| ids.id(cota.uuid(), "bloco", u32::try_from(k).unwrap_or(u32::MAX)))
            .collect();
        for (e, id) in doc.blocos[i].entidades.iter_mut().zip(novos) {
            e.id = id;
        }
    }
}
