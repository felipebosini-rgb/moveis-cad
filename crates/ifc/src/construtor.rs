//! A base da exportação: o construtor do arquivo, com as entidades comuns (unidades, contexto,
//! estrutura espacial), as peças de geometria e os conjuntos de propriedades e quantidades.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use modelo::{Ambiente, Fase, Id, Material, Nivel, Projeto, Transformacao};

use crate::exportar::ErroIfc;
use crate::perfil::{MARCADORES, PerfilIfc};
use crate::step::{
    Cabecalho, Escritor, Ref, base_de_texto, data_hora_iso, guid_derivado, guid_derivado_bytes,
    guid_ifc, rotulo, texto,
};

/// Nome do programa que vai no arquivo.
pub const NOME_DO_PROGRAMA: &str = "Axiordos Arq";

/// Um aviso da exportação: não bloqueia, só avisa o que ficou de fora ou foi ajustado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvisoIfc {
    /// `IF001`..: ver a especificação.
    pub codigo: &'static str,
    pub mensagem: String,
}

impl fmt::Display for AvisoIfc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.codigo, self.mensagem)
    }
}

/// Quantos objetos de cada tipo foram escritos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contagens {
    pub niveis: usize,
    pub paredes: usize,
    pub portas: usize,
    pub janelas: usize,
    pub vaos: usize,
    pub comodos: usize,
    pub pisos: usize,
    pub forros: usize,
    pub pilares: usize,
    pub vigas: usize,
    pub lajes: usize,
    pub coberturas: usize,
    pub escadas: usize,
    pub moveis: usize,
    pub chapas: usize,
    /// Ferragens do projeto que não vão para o IFC (detalhe de fabricação).
    pub ferragens_omitidas: usize,
    /// Objetos de malha (decoração importada) que não vão para o IFC.
    pub malhas_omitidas: usize,
    /// Entidades no arquivo.
    pub entidades: usize,
}

/// Qual nível: um do projeto, ou o implícito (ambiente sem nível, elevação zero).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ChaveNivel {
    Real(Id<Nivel>),
    Implicito,
}

/// Um nível já escrito e o que ele guarda.
pub(crate) struct NivelIfc {
    /// Base dos GUIDs das relações do nível.
    pub base: [u8; 16],
    pub objeto: Ref,
    pub colocacao: Ref,
    /// Elementos contidos no nível (paredes, portas, janelas, coberturas, móveis).
    pub contidos: Vec<Ref>,
    /// Cômodos do nível.
    pub espacos: Vec<Ref>,
}

/// Um material já escrito.
pub(crate) struct MaterialIfc {
    pub objeto: Ref,
    pub estilo: Option<Ref>,
}

/// Valor de uma propriedade num conjunto de propriedades.
pub(crate) enum Valor {
    Rotulo(String),
    Inteiro(i64),
    Comprimento(f64),
    /// Valor de enumeração do IFC (`NEW`, `EXISTING`, `DEMOLISH`...).
    Estado(&'static str),
}

/// Quantidade num conjunto de quantidades. Comprimento em mm, área em m², volume em m³ (as
/// unidades do projeto IFC).
pub(crate) enum Quantidade {
    Comprimento(f64),
    Area(f64),
    Volume(f64),
}

/// O texto IFC de `Fase`: o estado do elemento (`Status` dos conjuntos `Pset_*Common`).
pub(crate) fn estado_da_fase(fase: Fase) -> &'static str {
    match fase {
        Fase::Existente => "EXISTING",
        Fase::Demolir => "DEMOLISH",
        Fase::Construir => "NEW",
    }
}

/// O nome da fase como no projeto (`existente`, `demolir`, `construir`).
pub(crate) fn nome_da_fase(fase: Fase) -> &'static str {
    match fase {
        Fase::Existente => "existente",
        Fase::Demolir => "demolir",
        Fase::Construir => "construir",
    }
}

/// `(a, b, c)` do STEP a partir de referências.
pub(crate) fn lista(refs: &[Ref]) -> String {
    refs.iter()
        .map(Ref::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Troca os marcadores de um nome (ver [`MARCADORES`]) numa só passada: o texto que entra no lugar
/// de um marcador nunca é trocado de novo. Marcador sem valor em `valores` vira vazio.
pub(crate) fn expandir(modelo: &str, valores: &[(&str, &str)]) -> String {
    let mut saida = String::with_capacity(modelo.len());
    let mut resto = modelo;
    'fora: while let Some(i) = resto.find('{') {
        saida.push_str(&resto[..i]);
        let depois = &resto[i..];
        for marcador in MARCADORES {
            if let Some(cauda) = depois.strip_prefix(marcador) {
                if let Some((_, valor)) = valores.iter().find(|(k, _)| *k == marcador) {
                    saida.push_str(valor);
                }
                resto = cauda;
                continue 'fora;
            }
        }
        saida.push('{');
        resto = &depois[1..];
    }
    saida.push_str(resto);
    saida
}

/// Maior valor absoluto, em mm, que uma medida de objeto pode ter para ir ao IFC (a mesma
/// `COORDENADA_MAXIMA` do contorno: 1.000 km). O modelo só limita a coordenada de contorno; o
/// objeto com medida maior fica de fora com o aviso `IF011`.
pub const LIMITE_DE_MEDIDA_MM: f64 = modelo::COORDENADA_MAXIMA;

/// Se todas as medidas são finitas e cabem em [`LIMITE_DE_MEDIDA_MM`].
pub(crate) fn na_faixa(valores: &[f64]) -> bool {
    valores
        .iter()
        .all(|v| v.is_finite() && v.abs() <= LIMITE_DE_MEDIDA_MM)
}

pub(crate) struct Construtor<'a> {
    pub e: Escritor,
    pub projeto: &'a Projeto,
    pub perfil: &'a PerfilIfc,
    pub avisos: Vec<AvisoIfc>,
    pub contagens: Contagens,
    pub dono: Ref,
    pub contexto: Ref,
    pub dir_z: Ref,
    pub eixo_identidade: Ref,
    pub base_projeto: [u8; 16],
    pub projeto_ifc: Ref,
    pub terreno: Ref,
    pub edificio: Ref,
    pub edificio_colocacao: Ref,
    pub niveis: BTreeMap<ChaveNivel, NivelIfc>,
    pub materiais: BTreeMap<Id<Material>, MaterialIfc>,
    /// Objetos que usam cada material (a relação é escrita no fim, uma por material).
    pub usos_de_material: BTreeMap<Id<Material>, Vec<Ref>>,
    pub cabecalho: Cabecalho,
    /// Pontos e direções 3D já escritos, por texto: o mesmo ponto não é escrito duas vezes.
    repetidos: HashMap<String, Ref>,
    /// Nomes dos ambientes que caíram no nível implícito.
    pub ambientes_sem_nivel: BTreeSet<String>,
}

impl<'a> Construtor<'a> {
    /// Escreve a base: unidades, contexto, projeto, terreno, edifício e os níveis do projeto.
    pub fn novo(
        projeto: &'a Projeto,
        perfil: &'a PerfilIfc,
        instante_unix: i64,
    ) -> Result<Self, ErroIfc> {
        let mut e = Escritor::novo();
        let meta = projeto.meta();
        let base_projeto = base_de_texto(&format!("axiordos-arq/projeto/{}", meta.nome));
        let (data, hora) = data_hora_iso(instante_unix);

        // Quem escreveu, e com quê.
        let pessoa = e.nova(format!(
            "IFCPERSON($,{},$,$,$,$,$,$)",
            rotulo(&perfil.autoria.autor)
        ));
        let organizacao = e.nova(format!(
            "IFCORGANIZATION($,{},$,$,$)",
            rotulo(&perfil.autoria.organizacao)
        ));
        let pessoa_e_organizacao = e.nova(format!(
            "IFCPERSONANDORGANIZATION({pessoa},{organizacao},$)"
        ));
        let organizacao_do_programa = e.nova(format!(
            "IFCORGANIZATION($,{},$,$,$)",
            rotulo(NOME_DO_PROGRAMA)
        ));
        let aplicacao = e.nova(format!(
            "IFCAPPLICATION({organizacao_do_programa},{},{},{})",
            rotulo(env!("CARGO_PKG_VERSION")),
            rotulo(NOME_DO_PROGRAMA),
            rotulo("axiordos-arq")
        ));
        let dono = e.nova(format!(
            "IFCOWNERHISTORY({pessoa_e_organizacao},{aplicacao},$,.NOCHANGE.,$,$,$,{})",
            instante_unix.max(0)
        ));

        // Unidades: comprimento em mm; área e volume no SI (as quantidades vão em m² e m³).
        let comprimento = e.nova("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)");
        let area = e.nova("IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)");
        let volume = e.nova("IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)");
        let angulo = e.nova("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)");
        let unidades = e.nova(format!(
            "IFCUNITASSIGNMENT(({comprimento},{area},{volume},{angulo}))"
        ));

        // Geometria comum.
        let origem = e.nova("IFCCARTESIANPOINT((0.,0.,0.))");
        let dir_z = e.nova("IFCDIRECTION((0.,0.,1.))");
        let dir_x = e.nova("IFCDIRECTION((1.,0.,0.))");
        let eixo_identidade = e.nova(format!("IFCAXIS2PLACEMENT3D({origem},{dir_z},{dir_x})"));
        let norte = e.nova("IFCDIRECTION((0.,1.))");
        let contexto_modelo = e.nova(format!(
            "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-03,{eixo_identidade},{norte})"
        ));
        let contexto = e.nova(format!(
            "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,{contexto_modelo},$,.MODEL_VIEW.,$)"
        ));

        // Estrutura espacial.
        let descricao = match (&meta.cliente, &perfil.nomes.descricao_projeto) {
            (Some(cliente), Some(modelo)) => {
                texto(&expandir(modelo, &[("{cliente}", cliente.as_str())]))
            }
            _ => "$".to_owned(),
        };
        let projeto_ifc = e.nova(format!(
            "IFCPROJECT('{}',{dono},{},{descricao},$,$,$,({contexto_modelo}),{unidades})",
            guid_derivado(base_projeto, "projeto"),
            rotulo(&meta.nome)
        ));
        let terreno_colocacao = e.nova(format!("IFCLOCALPLACEMENT($,{eixo_identidade})"));
        let terreno = e.nova(format!(
            "IFCSITE('{}',{dono},{},$,$,{terreno_colocacao},$,$,.ELEMENT.,$,$,$,$,$)",
            guid_derivado(base_projeto, "terreno"),
            rotulo(&perfil.nomes.terreno)
        ));
        let edificio_colocacao = e.nova(format!(
            "IFCLOCALPLACEMENT({terreno_colocacao},{eixo_identidade})"
        ));
        let nome_do_edificio = perfil.nomes.edificio.as_deref().unwrap_or(&meta.nome);
        let edificio = e.nova(format!(
            "IFCBUILDING('{}',{dono},{},$,$,{edificio_colocacao},$,$,.ELEMENT.,$,$,$)",
            guid_derivado(base_projeto, "edificio"),
            rotulo(nome_do_edificio)
        ));

        let cabecalho = Cabecalho {
            descricao: format!("{NOME_DO_PROGRAMA}: exportação IFC4"),
            nome_do_arquivo: "modelo.ifc".to_owned(),
            data_iso: format!("{data}T{hora}"),
            autor: perfil.autoria.autor.clone(),
            organizacao: perfil.autoria.organizacao.clone(),
            preprocessador: format!("{NOME_DO_PROGRAMA} {}", env!("CARGO_PKG_VERSION")),
            sistema: NOME_DO_PROGRAMA.to_owned(),
        };

        let mut c = Construtor {
            e,
            projeto,
            perfil,
            avisos: Vec::new(),
            contagens: Contagens::default(),
            dono,
            contexto,
            dir_z,
            eixo_identidade,
            base_projeto,
            projeto_ifc,
            terreno,
            edificio,
            edificio_colocacao,
            niveis: BTreeMap::new(),
            materiais: BTreeMap::new(),
            usos_de_material: BTreeMap::new(),
            cabecalho,
            repetidos: HashMap::new(),
            ambientes_sem_nivel: BTreeSet::new(),
        };
        c.escrever_niveis_do_projeto()?;
        Ok(c)
    }

    pub fn aviso(&mut self, codigo: &'static str, mensagem: impl Into<String>) {
        self.avisos.push(AvisoIfc {
            codigo,
            mensagem: mensagem.into(),
        });
    }

    fn escrever_niveis_do_projeto(&mut self) -> Result<(), ErroIfc> {
        let mut ordem: Vec<_> = self.projeto.niveis().iter().collect();
        ordem.sort_by(|(ia, a), (ib, b)| {
            a.ordem
                .cmp(&b.ordem)
                .then_with(|| a.nome.cmp(&b.nome))
                .then_with(|| ia.cmp(ib))
        });
        for (id, nivel) in ordem {
            // Sem o nível não há onde pôr o resto: a exportação falha, dizendo qual.
            if !na_faixa(&[nivel.elevacao, nivel.pe_direito]) {
                return Err(ErroIfc::ForaDaFaixa {
                    objeto: format!("nível \"{}\"", nivel.nome),
                    detalhe: "a elevação ou o pé-direito passa de 1.000 km".to_owned(),
                });
            }
            let base = *id.uuid().as_bytes();
            let guid = guid_ifc(base);
            let eixo = self.eixo3([0.0, 0.0, nivel.elevacao], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            let colocacao = self.e.nova(format!(
                "IFCLOCALPLACEMENT({},{eixo})",
                self.edificio_colocacao
            ));
            let objeto = self.e.nova(format!(
                "IFCBUILDINGSTOREY('{guid}',{},{},$,$,{colocacao},$,$,.ELEMENT.,{})",
                self.dono,
                rotulo(&nivel.nome),
                self.e.real(nivel.elevacao)
            ));
            self.niveis.insert(
                ChaveNivel::Real(id),
                NivelIfc {
                    base,
                    objeto,
                    colocacao,
                    contidos: Vec::new(),
                    espacos: Vec::new(),
                },
            );
            self.pset(
                base,
                objeto,
                "Axiordos",
                vec![("PeDireito", Valor::Comprimento(nivel.pe_direito))],
            );
        }
        self.contagens.niveis = self.niveis.len();
        Ok(())
    }

    /// O nível de uma parede. T5: sem nível (a parede e o ambiente), a parede é do nível mais baixo
    /// do projeto, como na fachada e no 3D (S3). Sem níveis no projeto, o nível implícito do ambiente.
    pub fn chave_do_nivel_da_parede(&mut self, parede: &modelo::Parede) -> ChaveNivel {
        let vista = self.projeto.vista();
        match vista
            .nivel_da_parede(parede)
            .or_else(|| vista.nivel_mais_baixo())
        {
            Some(id) => ChaveNivel::Real(id),
            None => self.chave_do_nivel(parede.ambiente),
        }
    }

    pub fn chave_do_nivel(&mut self, ambiente: Id<Ambiente>) -> ChaveNivel {
        let dados = self.projeto.obter(ambiente);
        match dados.and_then(|a| a.nivel) {
            Some(id) => ChaveNivel::Real(id),
            None => {
                if let Some(a) = dados {
                    self.ambientes_sem_nivel.insert(a.nome.clone());
                }
                self.garantir_nivel_implicito();
                ChaveNivel::Implicito
            }
        }
    }

    fn garantir_nivel_implicito(&mut self) {
        if self.niveis.contains_key(&ChaveNivel::Implicito) {
            return;
        }
        let eixo = self.eixo3([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let colocacao = self.e.nova(format!(
            "IFCLOCALPLACEMENT({},{eixo})",
            self.edificio_colocacao
        ));
        let objeto = self.e.nova(format!(
            "IFCBUILDINGSTOREY('{}',{},{},$,$,{colocacao},$,$,.ELEMENT.,0.)",
            guid_derivado(self.base_projeto, "nivel-implicito"),
            self.dono,
            rotulo(&self.perfil.nomes.nivel_implicito)
        ));
        self.niveis.insert(
            ChaveNivel::Implicito,
            NivelIfc {
                base: guid_derivado_bytes(self.base_projeto, "nivel-implicito"),
                objeto,
                colocacao,
                contidos: Vec::new(),
                espacos: Vec::new(),
            },
        );
        self.contagens.niveis = self.niveis.len();
    }

    pub fn nivel(&mut self, chave: ChaveNivel) -> &mut NivelIfc {
        self.niveis
            .get_mut(&chave)
            .expect("o nível foi criado por chave_do_nivel ou pelo projeto")
    }

    // ---- Geometria ----------------------------------------------------------------------

    pub fn ponto3(&mut self, p: [f64; 3]) -> Ref {
        let corpo = format!(
            "IFCCARTESIANPOINT(({},{},{}))",
            self.e.real(p[0]),
            self.e.real(p[1]),
            self.e.real(p[2])
        );
        self.unica(corpo)
    }

    pub fn direcao3(&mut self, v: [f64; 3]) -> Ref {
        let corpo = format!(
            "IFCDIRECTION(({},{},{}))",
            self.e.direcao(v[0]),
            self.e.direcao(v[1]),
            self.e.direcao(v[2])
        );
        self.unica(corpo)
    }

    /// Escreve a entidade, ou devolve a já escrita com o mesmo texto.
    fn unica(&mut self, corpo: String) -> Ref {
        if let Some(r) = self.repetidos.get(&corpo) {
            return *r;
        }
        let r = self.e.nova(&corpo);
        self.repetidos.insert(corpo, r);
        r
    }

    /// Sistema de eixos 3D: origem, direção de Z e direção de X.
    pub fn eixo3(&mut self, origem: [f64; 3], z: [f64; 3], x: [f64; 3]) -> Ref {
        let o = self.ponto3(origem);
        let z = self.direcao3(z);
        let x = self.direcao3(x);
        self.e.nova(format!("IFCAXIS2PLACEMENT3D({o},{z},{x})"))
    }

    /// Os eixos de uma transformação do modelo (colunas da rotação: X na 1ª, Z na 3ª).
    pub fn eixo_de(&mut self, t: &Transformacao) -> Ref {
        let coluna = |j: usize| [t.rotacao[0][j], t.rotacao[1][j], t.rotacao[2][j]];
        self.eixo3(t.translacao, coluna(2), coluna(0))
    }

    pub fn colocacao(&mut self, relativa_a: Option<Ref>, eixo: Ref) -> Ref {
        let rel = relativa_a.map_or_else(|| "$".to_owned(), |r| r.to_string());
        self.e.nova(format!("IFCLOCALPLACEMENT({rel},{eixo})"))
    }

    fn eixo2(&mut self, cx: f64, cy: f64) -> Ref {
        let p = format!(
            "IFCCARTESIANPOINT(({},{}))",
            self.e.real(cx),
            self.e.real(cy)
        );
        let p = self.e.nova(p);
        self.e.nova(format!("IFCAXIS2PLACEMENT2D({p},$)"))
    }

    /// Perfil retangular `dx` x `dy` com o centro em `(cx, cy)`.
    pub fn perfil_retangulo(&mut self, cx: f64, cy: f64, dx: f64, dy: f64) -> Ref {
        let eixo = self.eixo2(cx, cy);
        let corpo = format!(
            "IFCRECTANGLEPROFILEDEF(.AREA.,$,{eixo},{},{})",
            self.e.real(dx),
            self.e.real(dy)
        );
        self.e.nova(corpo)
    }

    /// Perfil de um polígono fechado (sem repetir o primeiro ponto no fim; o IFC o repete).
    /// Sai sempre em sentido anti-horário.
    pub fn perfil_poligono(&mut self, pontos: &[(f64, f64)]) -> Ref {
        let mut pontos: Vec<(f64, f64)> = pontos.to_vec();
        if area_com_sinal(&pontos) < 0.0 {
            pontos.reverse();
        }
        let mut refs = Vec::with_capacity(pontos.len() + 1);
        for &(x, y) in &pontos {
            let corpo = format!("IFCCARTESIANPOINT(({},{}))", self.e.real(x), self.e.real(y));
            refs.push(self.e.nova(corpo));
        }
        refs.push(refs[0]);
        let linha = self.e.nova(format!("IFCPOLYLINE(({}))", lista(&refs)));
        self.e
            .nova(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{linha})"))
    }

    /// Perfil circular de raio `raio` com o centro em `(cx, cy)`.
    pub fn perfil_circulo(&mut self, cx: f64, cy: f64, raio: f64) -> Ref {
        let eixo = self.eixo2(cx, cy);
        let corpo = format!("IFCCIRCLEPROFILEDEF(.AREA.,$,{eixo},{})", self.e.real(raio));
        self.e.nova(corpo)
    }

    /// Perfil de polígono fechado com aberturas internas.
    pub fn perfil_poligono_com_vazios(
        &mut self,
        externo: &[(f64, f64)],
        furos: &[Vec<(f64, f64)>],
    ) -> Ref {
        let polilinha = |c: &mut Self, pts: &[(f64, f64)], anti_horario: bool| -> Ref {
            let mut p: Vec<(f64, f64)> = pts.to_vec();
            let area = area_com_sinal(&p);
            if (anti_horario && area < 0.0) || (!anti_horario && area > 0.0) {
                p.reverse();
            }
            let mut refs = Vec::with_capacity(p.len() + 1);
            for &(x, y) in &p {
                let corpo = format!("IFCCARTESIANPOINT(({},{}))", c.e.real(x), c.e.real(y));
                refs.push(c.e.nova(corpo));
            }
            refs.push(refs[0]);
            c.e.nova(format!("IFCPOLYLINE(({}))", lista(&refs)))
        };
        let ext_ref = polilinha(self, externo, true);
        let furos_refs: Vec<Ref> = furos
            .iter()
            .filter(|f| f.len() >= 3)
            .map(|f| polilinha(self, f, false))
            .collect();
        if furos_refs.is_empty() {
            return self
                .e
                .nova(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{ext_ref})"));
        }
        self.e.nova(format!(
            "IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,{ext_ref},({}))",
            lista(&furos_refs)
        ))
    }

    /// Extrusão de um perfil ao longo de +Z do sistema `posicao`.
    pub fn extrusao(&mut self, perfil: Ref, posicao: Ref, profundidade: f64) -> Ref {
        let corpo = format!(
            "IFCEXTRUDEDAREASOLID({perfil},{posicao},{},{})",
            self.dir_z,
            self.e.real(profundidade)
        );
        self.e.nova(corpo)
    }

    /// A representação "corpo" de um produto, com os sólidos dados.
    pub fn corpo(&mut self, solidos: &[Ref]) -> Ref {
        let representacao = self.e.nova(format!(
            "IFCSHAPEREPRESENTATION({},'Body','SweptSolid',({}))",
            self.contexto,
            lista(solidos)
        ));
        self.e
            .nova(format!("IFCPRODUCTDEFINITIONSHAPE($,$,({representacao}))"))
    }

    /// Pinta um sólido com o estilo de um material.
    pub fn pintar(&mut self, solido: Ref, estilo: Option<Ref>) {
        if let Some(estilo) = estilo {
            self.e.nova(format!("IFCSTYLEDITEM({solido},({estilo}),$)"));
        }
    }

    // ---- Materiais ----------------------------------------------------------------------

    /// O material no arquivo (escreve na primeira vez). `None` se o material não existe.
    pub fn material(&mut self, id: Id<Material>) -> Option<(Ref, Option<Ref>)> {
        if let Some(m) = self.materiais.get(&id) {
            return Some((m.objeto, m.estilo));
        }
        let material = self.projeto.obter(id)?;
        let objeto = self.e.nova(format!(
            "IFCMATERIAL({},{},$)",
            rotulo(&material.nome),
            if material.codigo.is_empty() {
                "$".to_owned()
            } else {
                rotulo(&material.codigo)
            }
        ));
        let estilo = material.cor.map(|[r, g, b]| {
            let cor = self.e.nova(format!(
                "IFCCOLOURRGB($,{},{},{})",
                self.e.direcao(f64::from(r) / 255.0),
                self.e.direcao(f64::from(g) / 255.0),
                self.e.direcao(f64::from(b) / 255.0)
            ));
            let render = self.e.nova(format!(
                "IFCSURFACESTYLERENDERING({cor},$,$,$,$,$,$,$,.NOTDEFINED.)"
            ));
            self.e.nova(format!(
                "IFCSURFACESTYLE({},.BOTH.,({render}))",
                rotulo(&material.nome)
            ))
        });
        self.materiais.insert(id, MaterialIfc { objeto, estilo });
        Some((objeto, estilo))
    }

    pub fn usar_material(&mut self, id: Id<Material>, objeto: Ref) {
        self.usos_de_material.entry(id).or_default().push(objeto);
    }

    // ---- Propriedades e quantidades -------------------------------------------------------

    /// Um conjunto de propriedades ligado a `objeto`. `base` é o GUID base do objeto: o do
    /// conjunto e o da relação saem dele, sempre iguais para o mesmo objeto.
    pub fn pset(&mut self, base: [u8; 16], objeto: Ref, nome: &str, props: Vec<(&str, Valor)>) {
        let mut refs = Vec::with_capacity(props.len());
        for (n, valor) in props {
            let n = rotulo(n);
            let corpo = match valor {
                Valor::Rotulo(s) => {
                    format!("IFCPROPERTYSINGLEVALUE({n},$,IFCLABEL({}),$)", rotulo(&s))
                }
                Valor::Inteiro(i) => format!("IFCPROPERTYSINGLEVALUE({n},$,IFCINTEGER({i}),$)"),
                Valor::Comprimento(v) => format!(
                    "IFCPROPERTYSINGLEVALUE({n},$,IFCLENGTHMEASURE({}),$)",
                    self.e.real(v)
                ),
                Valor::Estado(s) => {
                    format!("IFCPROPERTYENUMERATEDVALUE({n},$,(IFCLABEL('{s}')),$)")
                }
            };
            refs.push(self.e.nova(corpo));
        }
        let conjunto = self.e.nova(format!(
            "IFCPROPERTYSET('{}',{},{},$,({}))",
            guid_derivado(base, &format!("pset/{nome}")),
            self.dono,
            rotulo(nome),
            lista(&refs)
        ));
        self.e.nova(format!(
            "IFCRELDEFINESBYPROPERTIES('{}',{},$,$,({objeto}),{conjunto})",
            guid_derivado(base, &format!("def/{nome}")),
            self.dono
        ));
    }

    /// Um conjunto de quantidades (`Qto_*`) ligado a `objeto`.
    pub fn qto(
        &mut self,
        base: [u8; 16],
        objeto: Ref,
        nome: &str,
        quantidades: Vec<(&str, Quantidade)>,
    ) {
        let mut refs = Vec::with_capacity(quantidades.len());
        for (n, q) in quantidades {
            let n = rotulo(n);
            let corpo = match q {
                Quantidade::Comprimento(v) => {
                    format!("IFCQUANTITYLENGTH({n},$,$,{},$)", self.e.real(v))
                }
                Quantidade::Area(v) => format!("IFCQUANTITYAREA({n},$,$,{},$)", self.e.direcao(v)),
                Quantidade::Volume(v) => {
                    format!("IFCQUANTITYVOLUME({n},$,$,{},$)", self.e.direcao(v))
                }
            };
            refs.push(self.e.nova(corpo));
        }
        let conjunto = self.e.nova(format!(
            "IFCELEMENTQUANTITY('{}',{},{},$,$,({}))",
            guid_derivado(base, &format!("qto/{nome}")),
            self.dono,
            rotulo(nome),
            lista(&refs)
        ));
        self.e.nova(format!(
            "IFCRELDEFINESBYPROPERTIES('{}',{},$,$,({objeto}),{conjunto})",
            guid_derivado(base, &format!("defqto/{nome}")),
            self.dono
        ));
    }
}

/// Área com sinal (positiva no sentido anti-horário) pela fórmula do cadarço.
pub(crate) fn area_com_sinal(pontos: &[(f64, f64)]) -> f64 {
    let n = pontos.len();
    if n < 3 {
        return 0.0;
    }
    let (x0, y0) = pontos[0];
    let mut soma = 0.0;
    for i in 0..n {
        let (xa, ya) = pontos[i];
        let (xb, yb) = pontos[(i + 1) % n];
        soma += (xa - x0) * (yb - y0) - (xb - x0) * (ya - y0);
    }
    soma / 2.0
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn marcadores_sao_trocados_numa_passada_so() {
        let v = [("{n}", "3"), ("{ambiente}", "Sala")];
        assert_eq!(expandir("Parede {n} de {ambiente}", &v), "Parede 3 de Sala");
        // Sem valor, vira vazio; desconhecido e chave solta ficam como estão.
        assert_eq!(expandir("A {comodo}B {xis} {", &v), "A B {xis} {");
        // O texto que entra não é trocado de novo (o nome do ambiente tem marcadores).
        let v = [("{n}", "2"), ("{ambiente}", "Sala {n} {comodo}")];
        assert_eq!(expandir("P{n} ({ambiente})", &v), "P2 (Sala {n} {comodo})");
        assert_eq!(expandir("sem marcador", &v), "sem marcador");
    }

    #[test]
    fn medida_na_faixa() {
        assert!(na_faixa(&[0.0, -1e9, 1e9]));
        assert!(!na_faixa(&[1e9 + 1.0]));
        assert!(!na_faixa(&[1.0, f64::NAN]));
        assert!(!na_faixa(&[f64::INFINITY]));
    }

    #[test]
    fn area_com_sinal_segue_o_sentido() {
        let ccw = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];
        assert!((area_com_sinal(&ccw) - 12.0).abs() < 1e-12);
        let mut cw = ccw;
        cw.reverse();
        assert!((area_com_sinal(&cw) + 12.0).abs() < 1e-12);
        assert_eq!(area_com_sinal(&ccw[..2]), 0.0);
    }

    #[test]
    fn fase_vira_estado_do_ifc() {
        assert_eq!(estado_da_fase(Fase::Existente), "EXISTING");
        assert_eq!(estado_da_fase(Fase::Demolir), "DEMOLISH");
        assert_eq!(estado_da_fase(Fase::Construir), "NEW");
    }
}
