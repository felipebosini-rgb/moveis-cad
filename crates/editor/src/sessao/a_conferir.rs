//! A lista "A conferir": o que entrou do Revit com alguma dúvida, uma linha por objeto e por motivo, com o
//! nível. A marca é a etiqueta "A CONFERIR: <motivo>" (`modelo::MotivoAConferir`), que a leitura põe e só a
//! pessoa tira: "Conferido" tira a daquele motivo, num passo que se desfaz. A marca de origem ("Veio do
//! Revit") e as etiquetas dos outros motivos ficam.
//!
//! As linhas saem agrupadas por motivo e tipo de objeto. O grupo inteiro se confere de uma vez, num passo só,
//! menos o de parede e o de abertura: ali a marca segura o PDF final, e a conferência é uma a uma.

use modelo::{
    Alteracao, ApoioDoPonto, Etiqueta, Forro, Id, IdQualquer, MotivoAConferir, Nivel, NomeTabela,
    Objeto, ObjetoMalha, PREFIXO_A_CONFERIR, Piso, Ponto, PontoPlanta, Projeto, Registro,
};
use vista3d::matematica::Caixa3;

use super::Sessao;
use super::a_definir::{etiquetas_do_objeto, item_do_objeto, nivel_do_objeto, qual_e_a_abertura};
use crate::abas::Aba;
use crate::medida::formatar_mm;

/// O nome do passo de desfazer do "Conferido", de uma linha ou de um grupo.
const NOME_DO_PASSO: &str = "Conferido";

/// O tipo de objeto de um grupo da lista. A ordem é a dos grupos: primeiro o que se confere um a um.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoAConferir {
    Parede,
    ParedeEmReferencia,
    Abertura,
    PortaOuJanelaEmReferencia,
    Comodo,
    Piso,
    Forro,
    Laje,
    Pilar,
    Viga,
    Cobertura,
    Escada,
    Ponto,
    Movel,
    Nivel,
    Ambiente,
    Objeto,
}

impl TipoAConferir {
    fn do_objeto(projeto: &Projeto, objeto: IdQualquer, marca: &str) -> Self {
        match objeto.tabela {
            NomeTabela::Paredes => Self::Parede,
            NomeTabela::Aberturas => Self::Abertura,
            NomeTabela::Comodos => Self::Comodo,
            NomeTabela::Pisos => Self::Piso,
            NomeTabela::Forros => Self::Forro,
            NomeTabela::Lajes => Self::Laje,
            NomeTabela::Pilares => Self::Pilar,
            NomeTabela::Vigas => Self::Viga,
            NomeTabela::Coberturas => Self::Cobertura,
            NomeTabela::Escadas => Self::Escada,
            NomeTabela::Pontos => Self::Ponto,
            NomeTabela::Moveis => Self::Movel,
            NomeTabela::Niveis => Self::Nivel,
            NomeTabela::Ambientes => Self::Ambiente,
            NomeTabela::Malhas => Self::da_referencia(projeto, objeto, marca),
            _ => Self::Objeto,
        }
    }

    /// O tipo do objeto trazido que não virou nativo: pelo tipo do IFC que a conversão escreve no nome ou, sem
    /// ele, pelo motivo, que só parede tem. Renomear a malha apaga esse tipo: se o motivo não é só de parede,
    /// ela passa para o grupo "objetos", que se confere de uma vez.
    fn da_referencia(projeto: &Projeto, objeto: IdQualquer, marca: &str) -> Self {
        let tipo = projeto
            .obter(Id::<ObjetoMalha>::de_uuid(objeto.id))
            .and_then(|m| tipo_ifc_do_nome(&m.nome));
        match tipo {
            Some("IfcWall" | "IfcWallStandardCase" | "IfcWallElementedCase") => {
                return Self::ParedeEmReferencia;
            }
            Some("IfcDoor" | "IfcDoorStandardCase" | "IfcWindow" | "IfcWindowStandardCase") => {
                return Self::PortaOuJanelaEmReferencia;
            }
            _ => {}
        }
        match MotivoAConferir::da_etiqueta(marca) {
            Some(
                MotivoAConferir::AlturaOuEspessura
                | MotivoAConferir::Comprimento
                | MotivoAConferir::SemDesenhoSalvo
                | MotivoAConferir::PontaSimplificada,
            ) => Self::ParedeEmReferencia,
            _ => Self::Objeto,
        }
    }

    /// O nome do tipo no plural, para o título do grupo.
    pub const fn plural(self) -> &'static str {
        match self {
            Self::Parede => "paredes",
            Self::ParedeEmReferencia => "paredes em referência",
            Self::Abertura => "aberturas",
            Self::PortaOuJanelaEmReferencia => "portas e janelas em referência",
            Self::Comodo => "cômodos",
            Self::Piso => "pisos",
            Self::Forro => "forros",
            Self::Laje => "lajes",
            Self::Pilar => "pilares",
            Self::Viga => "vigas",
            Self::Cobertura => "coberturas",
            Self::Escada => "escadas",
            Self::Ponto => "pontos",
            Self::Movel => "móveis",
            Self::Nivel => "níveis",
            Self::Ambiente => "ambientes",
            Self::Objeto => "objetos",
        }
    }

    /// "os" ou "as": "Conferir os 162", "Conferir as 25".
    pub const fn artigo(self) -> &'static str {
        match self {
            Self::Parede
            | Self::ParedeEmReferencia
            | Self::Abertura
            | Self::PortaOuJanelaEmReferencia
            | Self::Laje
            | Self::Viga
            | Self::Cobertura
            | Self::Escada => "as",
            _ => "os",
        }
    }

    /// Só se confere linha a linha. Parede, abertura, cobertura e ponto marcados seguram o PDF final
    /// (`cad2d::caderno::pendencias`). A parede, a porta e a janela em referência não seguram, mas têm medida a
    /// conferir.
    pub const fn so_um_a_um(self) -> bool {
        matches!(
            self,
            Self::Parede
                | Self::ParedeEmReferencia
                | Self::Abertura
                | Self::PortaOuJanelaEmReferencia
                | Self::Cobertura
                | Self::Ponto
        )
    }
}

/// O tipo do IFC que a conversão escreve no nome da malha (`nome_do_objeto`, no `leitor_ifc`): "Alvenaria
/// (IfcWall)" ou, sem `Name` no arquivo, "IfcWall sem nome".
fn tipo_ifc_do_nome(nome: &str) -> Option<&str> {
    match nome.strip_suffix(')') {
        Some(resto) => resto.rsplit_once('(').map(|(_, tipo)| tipo),
        None => nome.strip_suffix(" sem nome"),
    }
}

/// Uma linha da lista: um objeto e um motivo. O objeto com dois motivos tem duas.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaAConferir {
    pub objeto: IdQualquer,
    /// O nome da etiqueta que o "Conferido" tira.
    pub marca: String,
    /// O motivo curto, como está na etiqueta depois do prefixo: "sem desenho salvo".
    pub motivo: String,
    /// O motivo por extenso. Vazio para um motivo que esta versão não conhece.
    pub explicacao: String,
    /// Qual é o objeto: "Parede de 4000 mm, espessura 150 mm, altura 2700 mm".
    pub descricao: String,
    /// O nome do nível do objeto. Vazio se ele não tem nível.
    pub nivel: String,
    /// O tipo do objeto: com o motivo, é o grupo da linha.
    pub tipo: TipoAConferir,
    /// "Ver" acha o objeto. O cômodo, o piso e o forro não se selecionam, mas se enquadram pelo contorno.
    pub pode_ver: bool,
}

/// O passo de um "Conferido", para o desfazer da lista só desfazer esse passo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassoConferido {
    /// A versão do projeto logo depois do passo: qualquer outra alteração a muda.
    versao: u64,
}

/// O contorno em planta e a caixa 3D (na cota da obra) do que não se seleciona no desenho: cômodo, piso e
/// forro. `None` para os outros, e para o que não existe mais.
struct AreaDoObjeto {
    nivel: Id<Nivel>,
    caixa: Caixa3,
}

fn area_do_objeto(projeto: &Projeto, objeto: IdQualquer) -> Option<AreaDoObjeto> {
    let (comodo_id, regiao, altura) = match objeto.tabela {
        NomeTabela::Comodos => (Id::de_uuid(objeto.id), None, None),
        NomeTabela::Pisos => {
            let p = projeto.obter(Id::<Piso>::de_uuid(objeto.id))?;
            (p.comodo, p.contorno.as_deref(), Some(0.0))
        }
        NomeTabela::Forros => {
            let f = projeto.obter(Id::<Forro>::de_uuid(objeto.id))?;
            (f.comodo, f.contorno.as_deref(), Some(f.altura))
        }
        _ => return None,
    };
    let comodo = projeto.comodos().obter(comodo_id)?;
    let cota = projeto.niveis().obter(comodo.nivel)?.elevacao;
    let (base, topo) = match altura {
        Some(altura) => (altura, altura),
        None => (0.0, projeto.pe_direito_efetivo(comodo_id)?),
    };
    let contorno: &[PontoPlanta] = regiao.unwrap_or(&comodo.contorno);
    let caixa = Caixa3::de_pontos(
        contorno
            .iter()
            .flat_map(|p| [base, topo].map(|z| [p.x, p.y, cota + z])),
    );
    (!caixa.e_vazia()).then_some(AreaDoObjeto {
        nivel: comodo.nivel,
        caixa,
    })
}

/// Todos os objetos de um projeto que levam alguma etiqueta, com as etiquetas deles.
fn objetos_com_etiquetas(projeto: &Projeto) -> impl Iterator<Item = (IdQualquer, &[Id<Etiqueta>])> {
    macro_rules! tabelas {
        ($primeira:ident $(, $outra:ident)*) => {
            projeto.$primeira().iter().map(|(id, o)| (IdQualquer::de(id), o.etiquetas.as_slice()))
            $(.chain(
                projeto.$outra().iter().map(|(id, o)| (IdQualquer::de(id), o.etiquetas.as_slice())),
            ))*
        };
    }
    tabelas!(
        niveis, ambientes, paredes, aberturas, comodos, pisos, forros, pilares, vigas, lajes,
        coberturas, escadas, pontos, moveis, malhas
    )
    .filter(|(_, etiquetas)| !etiquetas.is_empty())
}

/// As etiquetas "A CONFERIR: <motivo>" do projeto. A que esta versão não conhece também entra: a marca de um
/// programa mais novo não pode ficar presa no objeto sem a pessoa ver.
fn marcas_a_conferir(projeto: &Projeto) -> Vec<(Id<Etiqueta>, &str)> {
    projeto
        .etiquetas()
        .iter()
        .filter(|(_, e)| e.nome.starts_with(PREFIXO_A_CONFERIR))
        .map(|(id, e)| (id, e.nome.as_str()))
        .collect()
}

/// Alguma das `etiquetas` é "A CONFERIR: <motivo>": o objeto está na lista.
pub(super) fn tem_marca_a_conferir(projeto: &Projeto, etiquetas: &[Id<Etiqueta>]) -> bool {
    etiquetas.iter().any(|id| {
        projeto
            .etiquetas()
            .obter(*id)
            .is_some_and(|e| e.nome.starts_with(PREFIXO_A_CONFERIR))
    })
}

/// As marcas a conferir de um objeto, sem repetir nome (duas etiquetas de mesmo nome são uma linha só).
fn marcas_do_objeto<'a>(
    marcas: &[(Id<Etiqueta>, &'a str)],
    etiquetas: &[Id<Etiqueta>],
) -> Vec<&'a str> {
    let mut nomes: Vec<&str> = marcas
        .iter()
        .filter(|(id, _)| etiquetas.contains(id))
        .map(|(_, nome)| *nome)
        .collect();
    nomes.sort_unstable();
    nomes.dedup();
    nomes
}

/// Qual é o objeto, em texto. O nome que ele tem ou, sem nome, o tipo e as medidas.
fn descricao_do_objeto(projeto: &Projeto, objeto: IdQualquer) -> String {
    let u = objeto.id;
    let com_nome = |nome: Option<&str>| {
        let tipo = maiuscula(objeto.tabela.singular());
        match nome.map(str::trim).filter(|n| !n.is_empty()) {
            // "Cômodo 12" já diz o tipo.
            Some(nome) if nome.to_lowercase().starts_with(objeto.tabela.singular()) => {
                nome.to_owned()
            }
            Some(nome) => format!("{tipo} {nome}"),
            None => tipo,
        }
    };
    let do_comodo = |comodo| projeto.comodos().obter(comodo).map(|c| c.nome.as_str());
    let nome = match objeto.tabela {
        NomeTabela::Paredes => {
            if let Some(p) = projeto.paredes().obter(Id::de_uuid(u)) {
                let comprimento = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
                return format!(
                    "Parede de {}, espessura {}, altura {}",
                    formatar_mm(comprimento),
                    formatar_mm(p.espessura),
                    formatar_mm(p.altura)
                );
            }
            None
        }
        NomeTabela::Aberturas => {
            if let Some(texto) = qual_e_a_abertura(projeto, objeto, None) {
                return texto;
            }
            None
        }
        // O objeto trazido de fora já tem nome próprio, e "Objeto de malha" não diz nada para a pessoa.
        NomeTabela::Malhas => {
            let nome = projeto
                .malhas()
                .obter(Id::de_uuid(u))
                .map(|o| o.nome.trim());
            return match nome.filter(|n| !n.is_empty()) {
                Some(nome) => format!("Objeto {nome}"),
                None => "Objeto sem nome".to_owned(),
            };
        }
        NomeTabela::Pisos => projeto
            .pisos()
            .obter(Id::de_uuid(u))
            .and_then(|p| do_comodo(p.comodo)),
        NomeTabela::Forros => projeto
            .forros()
            .obter(Id::de_uuid(u))
            .and_then(|f| do_comodo(f.comodo)),
        NomeTabela::Niveis => projeto
            .niveis()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Ambientes => projeto
            .ambientes()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Comodos => do_comodo(Id::de_uuid(u)),
        NomeTabela::Pilares => projeto
            .pilares()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Vigas => projeto
            .vigas()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Lajes => projeto
            .lajes()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Moveis => projeto
            .moveis()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        _ => None,
    };
    com_nome(nome)
}

/// As marcas a conferir que o projeto `depois` tem e o `antes` não tinha: uma por objeto e motivo, como as linhas da
/// lista. O objeto que mudou de tabela com o mesmo id (a malha que virou parede) não é novo.
#[cfg(feature = "ifc_leitura")]
pub(super) fn marcas_novas(
    antes: &Projeto,
    depois: &Projeto,
) -> Vec<(IdQualquer, MotivoAConferir)> {
    let marcas = marcas_a_conferir(antes);
    let ja_havia: std::collections::HashSet<(modelo::Uuid, &str)> = objetos_com_etiquetas(antes)
        .flat_map(|(objeto, etiquetas)| {
            marcas_do_objeto(&marcas, etiquetas)
                .into_iter()
                .map(move |nome| (objeto.id, nome))
        })
        .collect();
    let marcas = marcas_a_conferir(depois);
    objetos_com_etiquetas(depois)
        .flat_map(|(objeto, etiquetas)| {
            marcas_do_objeto(&marcas, etiquetas)
                .into_iter()
                .map(move |nome| (objeto, nome))
        })
        .filter(|(objeto, nome)| !ja_havia.contains(&(objeto.id, *nome)))
        .filter_map(|(objeto, nome)| Some((objeto, MotivoAConferir::da_etiqueta(nome)?)))
        .collect()
}

/// Onde o objeto está, para a pessoa o achar: "ambiente Cozinha, pavimento Térreo". Vazio se não dá para saber.
fn lugar_do_objeto(projeto: &Projeto, objeto: IdQualquer) -> String {
    let u = objeto.id;
    let da_parede = |parede| projeto.paredes().obter(parede).map(|p| p.ambiente);
    let do_comodo = |comodo| projeto.comodos().obter(comodo).and_then(|c| c.ambiente);
    let ambiente = match objeto.tabela {
        NomeTabela::Paredes => da_parede(Id::de_uuid(u)),
        NomeTabela::Aberturas => projeto
            .aberturas()
            .obter(Id::de_uuid(u))
            .and_then(|a| da_parede(a.parede)),
        NomeTabela::Pontos => projeto
            .obter(Id::<Ponto>::de_uuid(u))
            .and_then(|p| match p.apoio {
                ApoioDoPonto::Parede { parede, .. } => da_parede(parede),
                ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. } => {
                    do_comodo(comodo)
                }
            }),
        NomeTabela::Comodos => do_comodo(Id::de_uuid(u)),
        NomeTabela::Moveis => projeto.moveis().obter(Id::de_uuid(u)).map(|m| m.ambiente),
        NomeTabela::Malhas => projeto.malhas().obter(Id::de_uuid(u)).map(|m| m.ambiente),
        _ => None,
    };
    let ambiente = ambiente.and_then(|id| projeto.ambientes().obter(id));
    let nivel = (objeto.tabela != NomeTabela::Niveis)
        .then(|| nivel_do_objeto(projeto, objeto))
        .flatten()
        .and_then(|id| projeto.niveis().obter(id));
    [
        ambiente.map(|a| format!("ambiente {}", a.nome)),
        nivel.map(|n| format!("pavimento {}", n.nome)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

/// Qual é o objeto citado na mensagem de um `modelo::Erro` ("parede <id>: o campo..."), como a pessoa o conhece: o
/// primeiro que está no projeto, com o lugar dele, ou, se nenhum está, o tipo do primeiro, que vem no arquivo. `None`
/// se a mensagem não cita objeto da obra.
pub fn objeto_citado(projeto: &Projeto, mensagem: &str) -> Option<String> {
    const DA_OBRA: [NomeTabela; 15] = [
        NomeTabela::Niveis,
        NomeTabela::Ambientes,
        NomeTabela::Paredes,
        NomeTabela::Aberturas,
        NomeTabela::Comodos,
        NomeTabela::Pisos,
        NomeTabela::Forros,
        NomeTabela::Pilares,
        NomeTabela::Vigas,
        NomeTabela::Lajes,
        NomeTabela::Coberturas,
        NomeTabela::Escadas,
        NomeTabela::Pontos,
        NomeTabela::Moveis,
        NomeTabela::Malhas,
    ];
    let mut citados = Vec::new();
    let mut fim_do_anterior = 0;
    for palavra in mensagem.split([' ', ':', ',', '(', ')']) {
        let inicio = palavra.as_ptr() as usize - mensagem.as_ptr() as usize;
        let Ok(id) = modelo::Uuid::parse_str(palavra) else {
            continue;
        };
        let antes = mensagem[fim_do_anterior..inicio].trim_end();
        fim_do_anterior = inicio + palavra.len();
        // "objeto de malha" acaba como outro nome poderia acabar: vale o mais comprido.
        let tabela = DA_OBRA
            .into_iter()
            .filter(|t| antes.ends_with(t.singular()))
            .max_by_key(|t| t.singular().len());
        if let Some(tabela) = tabela {
            citados.push(IdQualquer { tabela, id });
        }
    }
    let Some(escolhido) = citados
        .iter()
        .find(|c| etiquetas_do_objeto(projeto, **c).is_some())
    else {
        let tipo = maiuscula(citados.first()?.tabela.singular());
        return Some(format!("{tipo} que vem no arquivo"));
    };
    // A lista "A conferir" não tem pontos; aqui o que interessa é saber que é a tomada.
    let ponto = (escolhido.tabela == NomeTabela::Pontos)
        .then(|| projeto.obter(Id::<Ponto>::de_uuid(escolhido.id)))
        .flatten();
    let qual = match ponto {
        Some(ponto) => ponto.tipo.nome().to_owned(),
        None => descricao_do_objeto(projeto, *escolhido),
    };
    let lugar = lugar_do_objeto(projeto, *escolhido);
    Some(if lugar.is_empty() {
        qual
    } else {
        format!("{qual} ({lugar})")
    })
}

fn maiuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    letras
        .next()
        .map(|c| c.to_uppercase().chain(letras).collect())
        .unwrap_or_default()
}

impl Sessao {
    /// Quantas linhas a lista "A conferir" tem agora. É barata: a barra de status pergunta a cada mudança.
    pub fn total_a_conferir(&self) -> usize {
        let marcas = marcas_a_conferir(&self.projeto);
        if marcas.is_empty() {
            return 0;
        }
        objetos_com_etiquetas(&self.projeto)
            .map(|(_, etiquetas)| marcas_do_objeto(&marcas, etiquetas).len())
            .sum()
    }

    /// A lista "A conferir", agrupada por tipo e motivo (primeiro o que se confere um a um) e, dentro do grupo,
    /// por nível (de baixo para cima; sem nível no fim) e objeto. Só lê o projeto.
    pub fn linhas_a_conferir(&self) -> Vec<LinhaAConferir> {
        let projeto = &self.projeto;
        let marcas = marcas_a_conferir(projeto);
        if marcas.is_empty() {
            return Vec::new();
        }
        let mut niveis: Vec<(Id<Nivel>, &Nivel)> = projeto.niveis().iter().collect();
        niveis.sort_by(|(_, a), (_, b)| {
            a.elevacao
                .total_cmp(&b.elevacao)
                .then(a.ordem.cmp(&b.ordem))
        });
        let mut linhas: Vec<(usize, LinhaAConferir)> = Vec::new();
        for (objeto, etiquetas) in objetos_com_etiquetas(projeto) {
            let nomes = marcas_do_objeto(&marcas, etiquetas);
            if nomes.is_empty() {
                continue;
            }
            let nivel = nivel_do_objeto(projeto, objeto);
            let lugar = niveis
                .iter()
                .position(|(id, _)| Some(*id) == nivel)
                .unwrap_or(niveis.len());
            let nome_do_nivel = niveis.get(lugar).map(|(_, n)| n.nome.clone());
            let descricao = descricao_do_objeto(projeto, objeto);
            for marca in nomes {
                linhas.push((
                    lugar,
                    LinhaAConferir {
                        objeto,
                        marca: marca.to_owned(),
                        motivo: marca[PREFIXO_A_CONFERIR.len()..].trim().to_owned(),
                        explicacao: MotivoAConferir::da_etiqueta(marca)
                            .map(|m| m.explicacao().to_owned())
                            .unwrap_or_default(),
                        descricao: descricao.clone(),
                        nivel: nome_do_nivel.clone().unwrap_or_default(),
                        tipo: TipoAConferir::do_objeto(projeto, objeto, marca),
                        pode_ver: item_do_objeto(objeto).is_some()
                            || area_do_objeto(projeto, objeto).is_some(),
                    },
                ));
            }
        }
        linhas.sort_by(|(la, a), (lb, b)| {
            (a.tipo, &a.marca, la, &a.descricao, a.objeto).cmp(&(
                b.tipo,
                &b.marca,
                lb,
                &b.descricao,
                b.objeto,
            ))
        });
        linhas.into_iter().map(|(_, linha)| linha).collect()
    }

    /// "Conferido": tira de `objeto` só a etiqueta de nome `marca`, num passo de desfazer. Nenhuma medida
    /// muda, e as outras etiquetas ficam. Recusa marca que não é "A CONFERIR", a que já saiu, o objeto que
    /// não existe mais e o projeto somente leitura.
    pub fn conferir(&mut self, objeto: IdQualquer, marca: &str) -> Result<PassoConferido, String> {
        let passo = self.tirar_marcas_a_conferir(&[(objeto, marca)])?;
        let descricao = descricao_do_objeto(&self.projeto, objeto);
        let motivo = marca[PREFIXO_A_CONFERIR.len()..].trim();
        self.mensagem = format!("Conferido: {descricao} ({motivo}).");
        Ok(passo)
    }

    /// "Conferir os N": o [`Sessao::conferir`] das linhas de um grupo, num passo só. Ou todas saem, ou nenhuma:
    /// uma linha recusada recusa o grupo. Recusa também linha de tipo que só se confere uma a uma.
    pub fn conferir_grupo(&mut self, linhas: &[&LinhaAConferir]) -> Result<PassoConferido, String> {
        if linhas.iter().any(|l| l.tipo.so_um_a_um()) {
            return Err("Parede e abertura se conferem uma a uma.".to_owned());
        }
        let pares: Vec<(IdQualquer, &str)> = linhas
            .iter()
            .map(|l| (l.objeto, l.marca.as_str()))
            .collect();
        let passo = self.tirar_marcas_a_conferir(&pares)?;
        if let Some(l) = linhas.first() {
            self.mensagem = format!(
                "Conferido: {} {} ({}).",
                linhas.len(),
                l.tipo.plural(),
                l.motivo
            );
        }
        Ok(passo)
    }

    fn tirar_marcas_a_conferir(
        &mut self,
        pares: &[(IdQualquer, &str)],
    ) -> Result<PassoConferido, String> {
        let mut saem: Vec<(IdQualquer, Vec<Id<Etiqueta>>)> = Vec::with_capacity(pares.len());
        for (objeto, marca) in pares {
            if !marca.starts_with(PREFIXO_A_CONFERIR) {
                return Err("Essa etiqueta não é de conferência.".to_owned());
            }
            let etiquetas = etiquetas_do_objeto(&self.projeto, *objeto)
                .ok_or_else(|| "Esse objeto não existe mais no projeto.".to_owned())?;
            let marcas = self.projeto.marcas_a_definir(etiquetas, &[*marca]);
            if marcas.is_empty() {
                return Err("Esse motivo já foi conferido.".to_owned());
            }
            saem.push((*objeto, marcas));
        }
        if saem.is_empty() {
            return Err("Nada a conferir.".to_owned());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao(NOME_DO_PASSO, |tx| {
                saem.iter()
                    .try_for_each(|(objeto, marcas)| tirar_etiquetas(tx, *objeto, marcas))
            })
        })?;
        Ok(PassoConferido {
            versao: self.versao_do_projeto,
        })
    }

    /// O próximo desfazer é este "Conferido": nada mudou no projeto depois dele.
    pub fn pode_desfazer_conferido(&self, passo: PassoConferido) -> bool {
        !self.somente_leitura
            && self.versao_do_projeto == passo.versao
            && self.topo_da_sessao().desfazer.is_none()
            && self.historico.proximo_desfazer() == Some(NOME_DO_PASSO)
    }

    /// Desfaz este "Conferido", se ele ainda é o último passo: as marcas voltam. Senão, recusa sem mudar nada.
    pub fn desfazer_conferido(&mut self, passo: PassoConferido) -> Result<(), String> {
        if !self.pode_desfazer_conferido(passo) {
            return Err("O projeto mudou depois: feche a lista e use Ctrl+Z.".to_owned());
        }
        match self.desfazer() {
            Some(_) => Ok(()),
            None => Err(self.mensagem.clone()),
        }
    }

    /// Mostra o objeto na vista que está na tela (nas duas, com a tela dividida): seleciona e enquadra. O
    /// cômodo, o piso e o forro não se selecionam: a seleção fica vazia e o contorno deles é enquadrado. O erro
    /// diz por que o objeto não aparece e o que fazer; aí a seleção já mudou.
    pub fn ver_objeto_a_conferir(&mut self, objeto: IdQualquer) -> Result<(), String> {
        let area = area_do_objeto(&self.projeto, objeto);
        let mut apareceu = false;
        if let Some(area) = &area {
            self.substituir_selecao_por_itens(Vec::new());
            let (min, max) = (area.caixa.min, area.caixa.max);
            if self.abas().esta_visivel(Aba::Planta) {
                let contorno = [min, max].map(|p| PontoPlanta::novo(p[0], p[1]));
                let nivel = area.nivel;
                apareceu |= self.planta_com(|p, m| p.enquadrar_no_nivel(m, nivel, contorno));
            }
            if self.abas().esta_visivel(Aba::Vista3d) {
                let aspecto = self.aspecto();
                self.camera.enquadrar(&area.caixa, aspecto);
                apareceu = true;
            }
        } else {
            self.selecionar_objeto_a_definir(objeto)?;
            if self.abas().esta_visivel(Aba::Planta) {
                apareceu |= self.enquadrar_selecao_na_planta();
            }
            if self.abas().esta_visivel(Aba::Vista3d) && !self.ids_destacados().is_empty() {
                self.enquadrar_selecao();
                apareceu = true;
            }
        }
        if apareceu {
            if area.is_some() {
                // Sem seleção, só a mensagem diz o que a vista mostra.
                let descricao = descricao_do_objeto(&self.projeto, objeto);
                self.mensagem = match nivel_do_objeto(&self.projeto, objeto)
                    .and_then(|n| self.projeto.niveis().obter(n))
                {
                    Some(nivel) => format!("Enquadrado: {}, {descricao}", nivel.nome),
                    None => format!("Enquadrado: {descricao}"),
                };
            }
            return Ok(());
        }
        let onde = nivel_do_objeto(&self.projeto, objeto)
            .and_then(|n| self.projeto.niveis().obter(n))
            .map(|n| format!(" Ele está no nível {}.", n.nome))
            .unwrap_or_default();
        let comeco = if area.is_some() {
            "O objeto"
        } else {
            "O objeto está selecionado, mas"
        };
        Err(format!(
            "{comeco} não aparece na vista atual.{onde} Escolha a planta do nível dele ou abra a vista 3D e clique de novo."
        ))
    }
}

/// O passo só troca etiquetas de objetos que já existiam e continuam: nada do que a cena 3D lê mudou. Se
/// um dia a cena desenhar por etiqueta (cor, visibilidade), esta função tem de mudar junto; senão, a tela fica
/// velha.
pub(super) fn so_muda_etiquetas(registro: &Registro) -> bool {
    macro_rules! so_etiquetas {
        ($alteracao:expr, $($tabela:ident),*) => {
            match $alteracao {
                $(Alteracao::$tabela(e) => match (&e.antes, &e.depois) {
                    (Some(antes), Some(depois)) => {
                        let mut antes = antes.clone();
                        antes.etiquetas.clone_from(&depois.etiquetas);
                        antes == *depois
                    }
                    _ => false,
                },)*
                _ => false,
            }
        };
    }
    !registro.e_vazio()
        && registro.alteracoes.iter().all(|a| {
            so_etiquetas!(
                a, Niveis, Ambientes, Paredes, Aberturas, Comodos, Pisos, Forros, Pilares, Vigas,
                Lajes, Coberturas, Escadas, Pontos, Moveis, Malhas
            )
        })
}

/// O passo só muda a ponte do arquiteto de um jeito que a cena não lê: a marca de uma remessa (só
/// `blocos_da_marcenaria` muda) ou qualquer troca nos itens e nas justificativas da conferência. A caixa
/// verde sai de `linhas_dos_blocos_no_desenho`, que lê o projeto a cada quadro; se a cena passar a ler
/// marcas, esta função muda junto.
pub(super) fn so_muda_a_ponte(registro: &Registro) -> bool {
    !registro.e_vazio()
        && registro.alteracoes.iter().all(|a| match a {
            Alteracao::Remessas(e) => match (&e.antes, &e.depois) {
                (Some(antes), Some(depois)) => {
                    let mut antes = antes.clone();
                    antes
                        .blocos_da_marcenaria
                        .clone_from(&depois.blocos_da_marcenaria);
                    antes == *depois
                }
                _ => false,
            },
            Alteracao::ItensDaPonte(_) | Alteracao::JustificativasDaPonte(_) => true,
            _ => false,
        })
}

/// Tira as etiquetas `saem` de `objeto`, na tabela dele.
fn tirar_etiquetas(
    tx: &mut modelo::Tx<'_>,
    objeto: IdQualquer,
    saem: &[Id<Etiqueta>],
) -> Result<(), modelo::Erro> {
    fn de<T: Objeto>(
        tx: &mut modelo::Tx<'_>,
        id: Id<T>,
        lista: impl FnOnce(&mut T) -> &mut Vec<Id<Etiqueta>>,
        saem: &[Id<Etiqueta>],
    ) -> Result<(), modelo::Erro> {
        tx.alterar(id, |o| lista(o).retain(|e| !saem.contains(e)))
    }
    macro_rules! por_tabela {
        ($($tabela:ident => $tipo:ident),* $(,)?) => {
            match objeto.tabela {
                $(NomeTabela::$tabela => {
                    de(tx, Id::<modelo::$tipo>::de_uuid(objeto.id), |o| &mut o.etiquetas, saem)
                })*
                // `etiquetas_do_objeto` já recusou as outras tabelas.
                _ => Ok(()),
            }
        };
    }
    por_tabela!(
        Niveis => Nivel, Ambientes => Ambiente, Paredes => Parede, Aberturas => Abertura,
        Comodos => Comodo, Pisos => Piso, Forros => Forro, Pilares => Pilar, Vigas => Viga,
        Lajes => Laje, Coberturas => Cobertura, Escadas => Escada, Pontos => Ponto,
        Moveis => Movel, Malhas => ObjetoMalha,
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Abertura, Ambiente, Comodo, ETIQUETA_VEIO_DO_REVIT, Fase, LadoReferencia,
        MotivoAConferir::*, ObjetoMalha, Parede, PontoPlanta, Recurso, TipoAbertura, Transformacao,
        Uuid,
    };

    use crate::selecao::Item;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn parede(ambiente: Id<Ambiente>, y: f64, etiquetas: Vec<Id<Etiqueta>>) -> Parede {
        Parede {
            ambiente,
            nivel: None,
            inicio: pt(0.0, y),
            fim: pt(4000.0, y),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas,
        }
    }

    /// Um pavimento em cima de um térreo. No térreo, uma parede com dois motivos, uma janela, um cômodo e um
    /// objeto trazido, com um motivo cada; em cima, uma parede só com a marca de origem.
    struct Cena {
        sessao: Sessao,
        parede: IdQualquer,
        janela: IdQualquer,
        comodo: IdQualquer,
        malha: IdQualquer,
        sem_duvida: IdQualquer,
    }

    /// Com `marcas` desligado, o mesmo projeto (com os mesmos Ids) sem etiqueta nenhuma nos objetos.
    fn cena_com(marcas: bool) -> Cena {
        let mut projeto = Projeto::novo("Teste A CONFERIR");
        let ids: [Uuid; 9] = std::array::from_fn(|i| Uuid::from_u128(0x5000 + i as u128));
        let (terreo, pavimento) = (Id::de_uuid(ids[0]), Id::de_uuid(ids[1]));
        let (sala, em_cima) = (Id::de_uuid(ids[2]), Id::de_uuid(ids[3]));
        let (da_parede, da_janela) = (
            Id::<Parede>::de_uuid(ids[4]),
            Id::<Abertura>::de_uuid(ids[5]),
        );
        let (do_comodo, da_malha) = (
            Id::<Comodo>::de_uuid(ids[6]),
            Id::<ObjetoMalha>::de_uuid(ids[7]),
        );
        let da_limpa = Id::<Parede>::de_uuid(ids[8]);
        projeto
            .transacao("montar", |tx| {
                let origem = tx.etiqueta_de_nome(ETIQUETA_VEIO_DO_REVIT, [120; 3]);
                let mut com = |motivos: &[MotivoAConferir]| {
                    let mut lista = vec![origem];
                    lista.extend(
                        motivos
                            .iter()
                            .map(|m| tx.etiqueta_de_nome(m.etiqueta(), [230, 126, 34])),
                    );
                    if marcas { lista } else { Vec::new() }
                };
                let etiquetas_da_parede = com(&[PontaSimplificada, AlturaOuEspessura]);
                let etiquetas_da_janela = com(&[PeitorilSimplificado]);
                let etiquetas_em_caixa = com(&[FormaEmCaixa]);
                let so_origem = com(&[]);
                for (id, nome, elevacao, ordem) in [
                    (pavimento, "Pavimento 1", 2700.0, 1),
                    (terreo, "Térreo", 0.0, 0),
                ] {
                    tx.inserir_com_id(
                        id,
                        Nivel {
                            nome: nome.into(),
                            elevacao,
                            pe_direito: 2700.0,
                            ordem,
                            etiquetas: so_origem.clone(),
                        },
                    )?;
                }
                for (id, nome, nivel, codigo) in [
                    (sala, "Sala", terreo, 1),
                    (em_cima, "Em cima", pavimento, 2),
                ] {
                    tx.inserir_com_id(
                        id,
                        Ambiente {
                            nome: nome.into(),
                            pe_direito: 2700.0,
                            ordem: 0,
                            nivel: Some(nivel),
                            etiquetas: so_origem.clone(),
                            codigo,
                        },
                    )?;
                }
                tx.inserir_com_id(da_parede, parede(sala, 0.0, etiquetas_da_parede))?;
                tx.inserir_com_id(da_limpa, parede(em_cima, 0.0, so_origem.clone()))?;
                tx.inserir_com_id(
                    da_janela,
                    Abertura {
                        parede: da_parede,
                        tipo: TipoAbertura::Janela,
                        posicao: 500.0,
                        largura: 1000.0,
                        altura: 1100.0,
                        peitoril: 900.0,
                        sentido: None,
                        detalhe: None,
                        fase: Fase::Existente,
                        etiquetas: etiquetas_da_janela,
                    },
                )?;
                tx.inserir_com_id(
                    do_comodo,
                    Comodo {
                        nome: "Estar".into(),
                        nivel: terreo,
                        ambiente: Some(sala),
                        contorno: vec![pt(0.0, 0.0), pt(3000.0, 0.0), pt(3000.0, 3000.0)],
                        pe_direito: None,
                        etiquetas: etiquetas_em_caixa.clone(),
                        medidas_travadas: Vec::new(),
                    },
                )?;
                let recurso = tx.inserir_com_id(
                    Id::de_uuid(Uuid::from_u128(0x6000)),
                    Recurso {
                        hash: "a".repeat(64),
                        extensao: "glb".into(),
                        nome_original: "cadeira.glb".into(),
                    },
                );
                recurso?;
                tx.inserir_com_id(
                    da_malha,
                    ObjetoMalha {
                        credito: None,
                        parametrico: None,
                        ambiente: sala,
                        recurso: Id::de_uuid(Uuid::from_u128(0x6000)),
                        nome: "Cadeira".into(),
                        posicao: Transformacao::identidade(),
                        dicas: None,
                        etiquetas: etiquetas_em_caixa,
                        partes_ocultas: vec![],
                        mm_por_unidade: None,
                        impressoes_das_partes: vec![],
                        quarentena: None,
                        partes_em_quarentena: vec![],
                        impressoes_das_partes_em_quarentena: vec![],
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        arquivo_original: None,
                        laudo: None,
                    },
                )?;
                Ok(())
            })
            .unwrap();
        Cena {
            sessao: Sessao::com_projeto(projeto),
            parede: IdQualquer::de(da_parede),
            janela: IdQualquer::de(da_janela),
            comodo: IdQualquer::de(do_comodo),
            malha: IdQualquer::de(da_malha),
            sem_duvida: IdQualquer::de(da_limpa),
        }
    }

    fn cena() -> Cena {
        cena_com(true)
    }

    fn nomes(s: &Sessao, objeto: IdQualquer) -> Vec<String> {
        etiquetas_do_objeto(s.projeto(), objeto)
            .expect("o objeto existe")
            .iter()
            .map(|e| s.projeto().etiquetas().obter(*e).unwrap().nome.clone())
            .collect()
    }

    fn passos(s: &Sessao) -> usize {
        s.passos_desfazer.len()
    }

    #[test]
    fn a_lista_diz_o_nivel_o_objeto_e_o_motivo_e_so_tem_o_que_ha_a_conferir() {
        let c = cena();
        let linhas = c.sessao.linhas_a_conferir();
        let vistas: Vec<(&str, &str, &str, bool)> = linhas
            .iter()
            .map(|l| {
                (
                    l.nivel.as_str(),
                    l.motivo.as_str(),
                    l.descricao.as_str(),
                    l.pode_ver,
                )
            })
            .collect();
        let da_parede = "Parede de 4000 mm, espessura 150 mm, altura 2700 mm";
        assert_eq!(
            vistas,
            [
                ("Térreo", "altura ou espessura", da_parede, true),
                ("Térreo", "ponta simplificada", da_parede, true),
                (
                    "Térreo",
                    "peitoril simplificado",
                    "Janela de 1000 x 1100 mm, peitoril 900 mm, a 500 mm do início da parede",
                    true
                ),
                ("Térreo", "forma em caixa", "Cômodo Estar", true),
                ("Térreo", "forma em caixa", "Objeto Cadeira", true),
            ]
        );
        assert_eq!(c.sessao.total_a_conferir(), linhas.len());
        assert!(linhas.iter().all(|l| l.objeto != c.sem_duvida));
        assert_eq!(linhas[0].explicacao, AlturaOuEspessura.explicacao());
        assert_eq!(linhas[0].marca, AlturaOuEspessura.etiqueta());
        let tipos: Vec<_> = linhas.iter().map(|l| l.tipo).collect();
        use TipoAConferir as T;
        assert_eq!(
            tipos,
            [T::Parede, T::Parede, T::Abertura, T::Comodo, T::Objeto]
        );
    }

    /// Motivos só de parede, ou o tipo do IFC no fim do nome: a malha é uma parede em referência.
    #[test]
    fn a_parede_em_referencia_tem_grupo_proprio_e_se_confere_uma_a_uma() {
        let mut c = cena();
        let malha = Id::<ObjetoMalha>::de_uuid(c.malha.id);
        for (nome, motivo, tipo) in [
            ("Alvenaria", Comprimento, TipoAConferir::ParedeEmReferencia),
            (
                "Alvenaria (IfcWall)",
                FormaEmCaixa,
                TipoAConferir::ParedeEmReferencia,
            ),
            (
                "Parede (nova) (IfcWallStandardCase)",
                FormaEmCaixa,
                TipoAConferir::ParedeEmReferencia,
            ),
            (
                "Painel (IfcCurtainWall)",
                FormaEmCaixa,
                TipoAConferir::Objeto,
            ),
            ("Cadeira", FormaEmCaixa, TipoAConferir::Objeto),
            (
                "IfcWall sem nome",
                FormaEmCaixa,
                TipoAConferir::ParedeEmReferencia,
            ),
            (
                "Entrada (IfcDoor)",
                FormaEmCaixa,
                TipoAConferir::PortaOuJanelaEmReferencia,
            ),
            (
                "IfcWindowStandardCase sem nome",
                FormaEmCaixa,
                TipoAConferir::PortaOuJanelaEmReferencia,
            ),
            // O tipo é o do fim do nome, e não o que a pessoa escreveu no `Name`.
            (
                "IfcWall sem nome (IfcSlab)",
                FormaEmCaixa,
                TipoAConferir::Objeto,
            ),
            // Renomeada, a malha perde o tipo: só o motivo que é só de parede ainda a segura.
            ("Muro do fundo", FormaEmCaixa, TipoAConferir::Objeto),
            (
                "Muro do fundo",
                SemDesenhoSalvo,
                TipoAConferir::ParedeEmReferencia,
            ),
        ] {
            c.sessao
                .projeto
                .transacao("trocar", |tx| {
                    let marca = tx.etiqueta_de_nome(motivo.etiqueta(), [0; 3]);
                    tx.alterar(malha, |m| {
                        m.nome = nome.into();
                        m.etiquetas = vec![marca];
                    })
                })
                .unwrap();
            let linhas = c.sessao.linhas_a_conferir();
            let linha = linhas.iter().find(|l| l.objeto == c.malha).unwrap();
            assert_eq!(linha.tipo, tipo, "{nome}");
            assert_eq!(
                linha.tipo.so_um_a_um(),
                tipo != TipoAConferir::Objeto,
                "{nome}"
            );
        }
    }

    #[test]
    fn conferir_o_grupo_e_um_passo_so_e_nao_vale_para_parede_nem_abertura() {
        let mut c = cena();
        let passos_antes = passos(&c.sessao);
        let linhas = c.sessao.linhas_a_conferir();
        let (um_a_um, em_grupo): (Vec<_>, Vec<_>) =
            linhas.iter().partition(|l| l.tipo.so_um_a_um());
        assert_eq!((um_a_um.len(), em_grupo.len()), (3, 2));
        for l in &um_a_um {
            // Nem sozinha, nem escondida no meio de um grupo que se confere.
            for lista in [vec![*l], [em_grupo.clone(), vec![*l]].concat()] {
                let erro = c.sessao.conferir_grupo(&lista).unwrap_err();
                assert!(erro.contains("uma a uma"), "{erro}");
            }
        }
        assert!(c.sessao.conferir_grupo(&[]).is_err());
        assert_eq!(passos(&c.sessao), passos_antes);

        let passo = c.sessao.conferir_grupo(&em_grupo).unwrap();
        assert_eq!(passos(&c.sessao), passos_antes + 1, "um passo só");
        assert_eq!(c.sessao.total_a_conferir(), 3);
        for o in [c.comodo, c.malha] {
            assert_eq!(nomes(&c.sessao, o), [ETIQUETA_VEIO_DO_REVIT]);
        }
        assert!(c.sessao.pode_desfazer_conferido(passo));
        c.sessao.desfazer_conferido(passo).unwrap();
        assert_eq!(
            c.sessao.linhas_a_conferir(),
            linhas,
            "volta tudo de uma vez"
        );

        // Uma linha que já saiu recusa o grupo inteiro.
        c.sessao
            .conferir(em_grupo[0].objeto, &em_grupo[0].marca)
            .unwrap();
        assert!(c.sessao.conferir_grupo(&em_grupo).is_err());
        assert_eq!(c.sessao.total_a_conferir(), 4);
    }

    #[test]
    fn o_desfazer_da_lista_so_vale_para_o_ultimo_passo() {
        let mut c = cena();
        let marca = |m: MotivoAConferir| m.etiqueta();
        let primeiro = c
            .sessao
            .conferir(c.parede, marca(AlturaOuEspessura))
            .unwrap();
        let segundo = c
            .sessao
            .conferir(c.parede, marca(PontaSimplificada))
            .unwrap();
        assert!(!c.sessao.pode_desfazer_conferido(primeiro));
        assert!(c.sessao.desfazer_conferido(primeiro).is_err());
        assert_eq!(c.sessao.total_a_conferir(), 3, "nada foi desfeito");

        // Outra alteração qualquer depois: o Ctrl+Z desfaria ela, não o conferido.
        let parede = Id::<Parede>::de_uuid(c.parede.id);
        c.sessao
            .aplicar_no_projeto(|p| {
                p.transacao("altura", |tx| tx.alterar(parede, |w| w.altura = 2600.0))
            })
            .unwrap();
        assert!(!c.sessao.pode_desfazer_conferido(segundo));
        assert!(c.sessao.desfazer_conferido(segundo).is_err());
        assert_eq!(c.sessao.projeto().obter(parede).unwrap().altura, 2600.0);

        let terceiro = c
            .sessao
            .conferir(c.janela, marca(PeitorilSimplificado))
            .unwrap();
        c.sessao.definir_somente_leitura(true);
        assert!(!c.sessao.pode_desfazer_conferido(terceiro));
        c.sessao.definir_somente_leitura(false);
        assert!(c.sessao.pode_desfazer_conferido(terceiro));
        c.sessao.desfazer_conferido(terceiro).unwrap();
        assert_eq!(c.sessao.total_a_conferir(), 3);
        assert!(!c.sessao.pode_desfazer_conferido(terceiro), "já foi");
    }

    /// "Conferido" e o desfazer dele não remontam a cena 3D, e a que fica na tela é igual à que seria montada
    /// de novo. Qualquer outra mudança, junto ou não com a etiqueta, remonta.
    #[test]
    fn conferir_nao_remonta_a_cena_e_ela_nao_fica_velha() {
        let mut c = cena();
        c.sessao.abas_mut().selecionar(Aba::Vista3d);
        let versao = c.sessao.versao_da_cena();
        let antes = format!("{:?}", c.sessao.cena());
        c.sessao
            .conferir(c.parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        assert_eq!(c.sessao.versao_da_cena(), versao);
        c.sessao.desfazer();
        assert_eq!(c.sessao.versao_da_cena(), versao);
        c.sessao.refazer();
        assert_eq!(c.sessao.versao_da_cena(), versao);
        c.sessao.invalidar_cena();
        assert_eq!(format!("{:?}", c.sessao.cena()), antes, "a mesma cena");

        let versao = c.sessao.versao_da_cena();
        let parede = Id::<Parede>::de_uuid(c.parede.id);
        c.sessao
            .aplicar_no_projeto(|p| {
                p.transacao("etiqueta e medida", |tx| {
                    tx.alterar(parede, |w| {
                        w.etiquetas.clear();
                        w.altura = 2500.0;
                    })
                })
            })
            .unwrap();
        let alterada = c.sessao.versao_da_cena();
        assert_ne!(alterada, versao);
        c.sessao.desfazer();
        assert_ne!(c.sessao.versao_da_cena(), alterada);
    }

    #[test]
    fn o_tipo_nao_se_repete_no_nome_que_ja_o_traz() {
        let mut c = cena();
        let comodo = Id::<Comodo>::de_uuid(c.comodo.id);
        for (nome, esperado) in [
            ("Cômodo 12", "Cômodo 12"),
            ("CÔMODO 12", "CÔMODO 12"),
            ("Quarto", "Cômodo Quarto"),
            ("  ", "Cômodo"),
        ] {
            c.sessao
                .projeto
                .transacao("nome", |tx| tx.alterar(comodo, |c| c.nome = nome.into()))
                .unwrap();
            assert_eq!(descricao_do_objeto(c.sessao.projeto(), c.comodo), esperado);
        }
    }

    #[test]
    fn projeto_sem_marca_tem_a_lista_vazia() {
        for s in [
            Sessao::com_projeto(Projeto::novo("Vazio")),
            cena_com(false).sessao,
        ] {
            assert!(s.linhas_a_conferir().is_empty());
            assert_eq!(s.total_a_conferir(), 0);
        }
    }

    #[test]
    fn conferido_tira_so_aquele_motivo_e_desfazer_e_refazer_acompanham() {
        let mut c = cena();
        let (parede, passos_antes) = (c.parede, passos(&c.sessao));
        let medidas = |s: &Sessao| {
            let mut p = s
                .projeto()
                .obter(Id::<Parede>::de_uuid(parede.id))
                .unwrap()
                .clone();
            p.etiquetas.clear();
            p
        };
        let antes = medidas(&c.sessao);
        let todas = nomes(&c.sessao, parede);
        c.sessao
            .conferir(parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        let sobraram = [ETIQUETA_VEIO_DO_REVIT, PontaSimplificada.etiqueta()];
        assert_eq!(nomes(&c.sessao, parede), sobraram);
        assert_eq!(medidas(&c.sessao), antes, "nenhuma medida muda");
        assert_eq!(passos(&c.sessao), passos_antes + 1, "um passo só");
        assert_eq!(c.sessao.total_a_conferir(), 4);
        assert!(
            c.sessao
                .mensagem()
                .starts_with("Conferido: Parede de 4000 mm")
        );

        c.sessao.desfazer();
        assert_eq!(nomes(&c.sessao, parede), todas);
        assert_eq!(c.sessao.total_a_conferir(), 5);
        c.sessao.refazer();
        assert_eq!(nomes(&c.sessao, parede), sobraram);

        c.sessao
            .conferir(parede, PontaSimplificada.etiqueta())
            .unwrap();
        assert_eq!(nomes(&c.sessao, parede), [ETIQUETA_VEIO_DO_REVIT]);
        assert!(
            c.sessao
                .linhas_a_conferir()
                .iter()
                .all(|l| l.objeto != parede)
        );
    }

    #[test]
    fn cada_tipo_marcado_se_confere() {
        let mut c = cena();
        for l in c.sessao.linhas_a_conferir() {
            c.sessao.conferir(l.objeto, &l.marca).unwrap();
        }
        assert_eq!(c.sessao.total_a_conferir(), 0);
        for o in [c.parede, c.janela, c.comodo, c.malha, c.sem_duvida] {
            assert_eq!(nomes(&c.sessao, o), [ETIQUETA_VEIO_DO_REVIT]);
        }
    }

    /// A marca que esta versão não conhece não pode ficar presa no objeto.
    #[test]
    fn a_marca_de_um_programa_mais_novo_aparece_e_tambem_sai() {
        let mut c = cena();
        let parede = Id::<Parede>::de_uuid(c.sem_duvida.id);
        c.sessao
            .projeto
            .transacao("marca nova", |tx| {
                let nova = tx.etiqueta_de_nome("A CONFERIR: motivo novo", [0; 3]);
                tx.alterar(parede, |p| p.etiquetas.push(nova))
            })
            .unwrap();
        let mut linhas = c.sessao.linhas_a_conferir();
        linhas.retain(|l| l.objeto == c.sem_duvida);
        let linha = linhas.pop().unwrap();
        assert!(linhas.is_empty());
        assert_eq!(
            (linha.nivel.as_str(), linha.motivo.as_str()),
            ("Pavimento 1", "motivo novo")
        );
        assert_eq!(linha.explicacao, "");
        c.sessao.conferir(linha.objeto, &linha.marca).unwrap();
        assert_eq!(nomes(&c.sessao, linha.objeto), [ETIQUETA_VEIO_DO_REVIT]);
    }

    #[test]
    fn conferir_recusa_o_que_nao_e_dele_sem_mudar_nada() {
        let mut c = cena();
        let (parede, passos_antes) = (c.parede, passos(&c.sessao));
        let marca = AlturaOuEspessura.etiqueta();
        let fantasma = IdQualquer::de(Id::<Parede>::novo());
        for (objeto, nome, trecho) in [
            (parede, ETIQUETA_VEIO_DO_REVIT, "não é de conferência"),
            (parede, FormaEmCaixa.etiqueta(), "já foi conferido"),
            (fantasma, marca, "não existe mais"),
        ] {
            let erro = c.sessao.conferir(objeto, nome).unwrap_err();
            assert!(erro.contains(trecho), "{erro}");
        }
        c.sessao.definir_somente_leitura(true);
        let erro = c.sessao.conferir(parede, marca).unwrap_err();
        assert!(erro.contains("somente leitura"), "{erro}");
        assert_eq!(passos(&c.sessao), passos_antes);
        assert_eq!(c.sessao.total_a_conferir(), 5);
    }

    #[test]
    fn ver_seleciona_e_enquadra_na_vista_da_tela() {
        let mut c = cena();
        c.sessao.abas_mut().selecionar(Aba::Vista3d);
        let camera = *c.sessao.camera();
        c.sessao.ver_objeto_a_conferir(c.parede).unwrap();
        let da_parede = Item::Parede(Id::de_uuid(c.parede.id));
        assert_eq!(c.sessao.selecao().itens().collect::<Vec<_>>(), [da_parede]);
        assert_ne!(*c.sessao.camera(), camera, "a câmera enquadrou a parede");

        // A planta gerada mostra o térreo: a parede dele aparece, e a de cima diz em que nível está.
        c.sessao.abas_mut().selecionar(Aba::Planta);
        c.sessao
            .planta_com(|p, m| p.escolher_vista(m, crate::planta::OpcaoDeVista::Planta, None))
            .expect("a planta do nível escolhe");
        c.sessao.ver_objeto_a_conferir(c.parede).unwrap();
        let erro = c.sessao.ver_objeto_a_conferir(c.sem_duvida).unwrap_err();
        assert!(erro.contains("no nível Pavimento 1"), "{erro}");
        let fantasma = IdQualquer::de(Id::<Parede>::novo());
        let erro = c.sessao.ver_objeto_a_conferir(fantasma).unwrap_err();
        assert!(erro.contains("não existe mais"), "{erro}");
    }

    /// O cômodo, o piso e o forro não se selecionam: a vista enquadra o contorno deles, e nada fica selecionado.
    #[test]
    fn ver_o_comodo_enquadra_o_contorno_sem_selecionar() {
        let mut c = cena();
        let comodo = Id::<Comodo>::de_uuid(c.comodo.id);
        let forro = c
            .sessao
            .projeto
            .transacao("forro", |tx| {
                Ok(tx.inserir(Forro {
                    comodo,
                    acabamento: String::new(),
                    material: None,
                    altura: 2500.0,
                    espessura: 10.0,
                    contorno: Some(vec![pt(0.0, 0.0), pt(1000.0, 0.0), pt(1000.0, 500.0)]),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                }))
            })
            .unwrap()
            .0;
        c.sessao.abas_mut().selecionar(Aba::Vista3d);
        c.sessao.ver_objeto_a_conferir(c.parede).unwrap();
        let camera = *c.sessao.camera();
        c.sessao.ver_objeto_a_conferir(c.comodo).unwrap();
        assert_ne!(*c.sessao.camera(), camera, "a câmera foi ao cômodo");
        assert_eq!(c.sessao.mensagem(), "Enquadrado: Térreo, Cômodo Estar");
        assert_eq!(c.sessao.selecao().itens().count(), 0);

        c.sessao.abas_mut().selecionar(Aba::Planta);
        let erro = c.sessao.ver_objeto_a_conferir(c.comodo).unwrap_err();
        assert!(
            erro.contains("não aparece na vista atual") && erro.contains("no nível Térreo"),
            "o desenho livre não mostra o cômodo: {erro}"
        );
        assert!(
            !c.sessao.mensagem().contains("Forro"),
            "nada foi enquadrado"
        );
        c.sessao
            .planta_com(|p, m| p.escolher_vista(m, crate::planta::OpcaoDeVista::Planta, None))
            .expect("a planta do nível escolhe");
        for (objeto, centro) in [
            (c.comodo, (1500.0, 1500.0)),
            (IdQualquer::de(forro), (500.0, 250.0)),
        ] {
            c.sessao.ver_objeto_a_conferir(objeto).unwrap();
            assert!(c.sessao.mensagem().starts_with("Enquadrado: Térreo, "));
            let (a, b) = c.sessao.planta().visao().caixa_visivel();
            let meio = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            assert!(
                (meio.0 - centro.0).abs() < 1e-6 && (meio.1 - centro.1).abs() < 1e-6,
                "{meio:?}"
            );
        }

        // Com a planta de outro nível na tela, diz em que nível o cômodo está e não mexe na vista.
        let de_cima = nivel_do_objeto(c.sessao.projeto(), c.sem_duvida).unwrap();
        c.sessao.planta_com(|p, _| {
            p.mostrar(crate::planta::QueMostrar::Planta(
                cad2d::vistas::Escopo::Nivel(Some(de_cima)),
            ));
        });
        let visao = *c.sessao.planta().visao();
        let erro = c.sessao.ver_objeto_a_conferir(c.comodo).unwrap_err();
        assert!(erro.contains("no nível Térreo"), "{erro}");
        assert_eq!(*c.sessao.planta().visao(), visao);
    }

    /// A pendência da marca do Revit diz que sai pela lista "A conferir"; a de outra etiqueta "conferir", não.
    #[test]
    fn a_linha_a_definir_da_parede_do_revit_aponta_para_a_lista() {
        use cad2d::caderno::TipoDePendencia::ItemNaoConferido;
        let mut c = cena();
        let outra = Id::<Parede>::de_uuid(c.sem_duvida.id);
        c.sessao
            .projeto
            .transacao("à mão", |tx| {
                let marca = tx.etiqueta_de_nome("Conferir na obra", [0; 3]);
                tx.alterar(outra, |p| p.etiquetas.push(marca))
            })
            .unwrap();
        let linhas = c.sessao.linhas_a_definir();
        let da_lista = |o: IdQualquer| -> Vec<bool> {
            linhas
                .iter()
                .filter(|l| l.pendencia.tipo == ItemNaoConferido && l.pendencia.objeto == Some(o))
                .map(|l| l.a_conferir)
                .collect()
        };
        assert_eq!(da_lista(c.parede), [true]);
        assert_eq!(da_lista(c.janela), [true]);
        assert_eq!(da_lista(c.sem_duvida), [false]);
        assert!(
            linhas
                .iter()
                .all(|l| l.pendencia.tipo == ItemNaoConferido || !l.a_conferir)
        );
    }

    /// O caderno olha a marca só em parede, abertura, cobertura e ponto (`cad2d::caderno::pendencias`). Um
    /// objeto com dois motivos é uma pendência só, que só sai quando os dois saem.
    #[test]
    fn a_marca_segura_o_pdf_final_so_na_parede_e_na_abertura_e_conferir_libera() {
        use cad2d::caderno::{TipoDePendencia, pendencias};
        let mut c = cena();
        let marcados = |s: &Sessao| -> Vec<IdQualquer> {
            pendencias(s.projeto())
                .into_iter()
                .filter(|p| p.tipo == TipoDePendencia::ItemNaoConferido)
                .filter_map(|p| p.objeto)
                .collect()
        };
        let mut antes = marcados(&c.sessao);
        antes.sort_unstable();
        let mut esperados = vec![c.parede, c.janela];
        esperados.sort_unstable();
        assert_eq!(
            antes, esperados,
            "cômodo e objeto trazido não são pendência"
        );

        c.sessao
            .conferir(c.janela, PeitorilSimplificado.etiqueta())
            .unwrap();
        assert_eq!(marcados(&c.sessao), [c.parede]);
        c.sessao
            .conferir(c.parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        assert_eq!(marcados(&c.sessao), [c.parede], "falta um motivo");
        c.sessao
            .conferir(c.parede, PontaSimplificada.etiqueta())
            .unwrap();
        assert!(marcados(&c.sessao).is_empty());
        // Sem marca, sobram as mesmas pendências do projeto que nunca foi marcado.
        assert_eq!(
            pendencias(c.sessao.projeto()),
            pendencias(cena_com(false).sessao.projeto())
        );
    }

    #[test]
    fn as_marcas_nao_mudam_os_quantitativos_nem_o_ifc() {
        let (com, sem) = (cena_com(true).sessao, cena_com(false).sessao);
        assert_ne!(com.projeto().paredes(), sem.projeto().paredes());
        for perfil in super::super::perfis_de_quantitativos() {
            let sai = |s: &Sessao| quantitativos::exportar::exportar(s.projeto(), &perfil).unwrap();
            assert_eq!(format!("{:?}", sai(&com)), format!("{:?}", sai(&sem)));
        }
        for perfil in super::super::perfis_de_ifc() {
            let sai = |s: &Sessao| ifc::exportar(s.projeto(), &perfil, 1_800_000_000).unwrap();
            assert_eq!(format!("{:?}", sai(&com)), format!("{:?}", sai(&sem)));
        }
    }

    /// Salvar e reabrir o `.axarq` guarda as marcas e o que já foi conferido.
    #[test]
    fn salvar_e_reabrir_guarda_as_marcas_e_o_que_ja_foi_conferido() {
        use arquivo::{Configuracao, Documento};
        let mut c = cena();
        c.sessao
            .conferir(c.parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        let mut projeto = c.sessao.projeto().clone();
        // O conteúdo da cadeira é inventado: sem ele, o arquivo não grava o objeto.
        projeto
            .transacao("tirar a cadeira", |tx| {
                tx.remover(Id::<ObjetoMalha>::de_uuid(c.malha.id))?;
                tx.remover(Id::<Recurso>::de_uuid(Uuid::from_u128(0x6000)))
            })
            .unwrap();
        let esperadas = Sessao::com_projeto(projeto.clone()).linhas_a_conferir();
        assert_eq!(esperadas.len(), 3);

        let pasta = std::env::temp_dir().join(format!("axiordos-a-conferir-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&pasta).unwrap();
        let cfg = || Configuracao {
            pasta_recuperacao: Some(pasta.join("recuperacao")),
            ..Configuracao::padrao()
        };
        let caminho = pasta.join("obra.axarq");
        let mut documento = Documento::novo(&projeto, cfg()).unwrap();
        documento.salvar_como(&caminho, &projeto).unwrap();
        documento.fechar().unwrap();
        let aberto = Documento::abrir_somente_leitura(&caminho, cfg()).unwrap();
        let s = Sessao::com_projeto(aberto.projeto);
        assert_eq!(s.linhas_a_conferir(), esperadas);
        assert_eq!(
            nomes(&s, c.parede),
            [ETIQUETA_VEIO_DO_REVIT, PontaSimplificada.etiqueta()]
        );
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    /// Milhares de marcas: a conta e a lista andam pelo projeto uma vez só.
    #[test]
    fn lista_grande_conta_certo_e_uma_por_uma_sai() {
        const PAREDES: usize = 5_000;
        let mut projeto = Projeto::novo("Grande");
        projeto
            .transacao("montar", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                    codigo: 0,
                });
                let marcas = [Comprimento, SemDesenhoSalvo]
                    .map(|m| tx.etiqueta_de_nome(m.etiqueta(), [0; 3]))
                    .to_vec();
                for i in 0..PAREDES {
                    tx.inserir(parede(ambiente, 500.0 * i as f64, marcas.clone()));
                }
                Ok(())
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        let linhas = s.linhas_a_conferir();
        assert_eq!(linhas.len(), 2 * PAREDES);
        assert_eq!(s.total_a_conferir(), 2 * PAREDES);
        assert_eq!(linhas[0].nivel, "", "sem nível no projeto");
        s.conferir(linhas[0].objeto, &linhas[0].marca).unwrap();
        assert_eq!(s.total_a_conferir(), 2 * PAREDES - 1);
    }

    /// O que a recusa cita sai como a pessoa conhece, sem id: o que está no projeto antes do que vinha no arquivo.
    #[test]
    fn objeto_citado_na_recusa_sai_sem_o_id() {
        let c = cena_com(false);
        let p = c.sessao.projeto();
        let (parede, _) = p.paredes().iter().next().unwrap();
        let (nova, ponto) = (Id::<Parede>::novo(), Id::<Ponto>::novo());
        let citado = |texto: String| objeto_citado(p, &texto);
        let da_parede = citado(format!(
            "parede {parede}: o campo fim não é um número válido"
        ));
        let da_parede_texto = da_parede.as_deref().unwrap();
        assert!(da_parede_texto.starts_with("Parede de "));
        let (_, dela) = p.paredes().iter().next().unwrap();
        let ambiente = &p.ambientes().obter(dela.ambiente).unwrap().nome;
        assert!(
            da_parede_texto.contains(&format!("(ambiente {ambiente}, pavimento ")),
            "{da_parede_texto}"
        );
        assert_eq!(
            citado(format!(
                "não é possível remover parede {nova}: ainda é usado por parede {parede} (campo x)"
            )),
            da_parede
        );
        assert_eq!(
            citado(format!("já existe parede {nova}")).as_deref(),
            Some("Parede que vem no arquivo")
        );
        assert_eq!(
            citado(format!("ponto {ponto} não existe")).as_deref(),
            Some("Ponto que vem no arquivo")
        );
        assert_eq!(citado(format!("material {nova} não existe")), None);
        assert_eq!(citado("dados do projeto: nada".into()), None);
        assert_eq!(citado(String::new()), None);
    }

    /// A parede e a janela sem `Name` no arquivo entram com o nome que a conversão inventa, e continuam no
    /// grupo delas: não se conferem de uma vez.
    #[cfg(feature = "ifc_leitura")]
    #[test]
    fn a_referencia_sem_nome_no_arquivo_continua_uma_a_uma() {
        use leitor_ifc::{
            Opcoes, OpcoesConversao, OpcoesDoRevit, SuspeitaDoRevit, converter_bytes,
        };
        let perfil = super::super::perfis_de_ifc().remove(0);
        let ifc = ifc::exportar(cena_com(false).sessao.projeto(), &perfil, 1_800_000_000)
            .unwrap()
            .arquivos
            .remove(ifc::NOME_DO_IFC)
            .unwrap();
        // '<GlobalId>',#dono,'<nome>',...: tira o nome da parede e o da janela.
        let (mut texto, mut suspeitas) = (String::new(), Vec::new());
        for linha in String::from_utf8(ifc).unwrap().lines() {
            let mut partes: Vec<&str> = linha.splitn(5, '\'').collect();
            let entidade = partes[0].rsplit('=').next().unwrap_or_default().trim();
            if matches!(entidade, "IFCWALL(" | "IFCWINDOW(") {
                suspeitas.push(SuspeitaDoRevit {
                    global_id: partes[1].to_owned(),
                    motivo: FormaEmCaixa,
                    diferenca_mm: None,
                });
                let fim = partes.pop().unwrap();
                texto += &format!("{}'{}'{}${fim}\n", partes[0], partes[1], partes[2]);
            } else {
                texto += linha;
                texto.push('\n');
            }
        }
        assert_eq!(suspeitas.len(), 3, "duas paredes e uma janela");
        let opcoes = OpcoesConversao {
            // A parede com janela passa do limite e vai para referência, e a janela vai junto.
            aberturas_maximas_por_parede: 0,
            revit: OpcoesDoRevit::ligadas(),
            suspeitas_do_revit: suspeitas,
            ..OpcoesConversao::default()
        };
        let conversao = converter_bytes(texto.into_bytes(), &Opcoes::default(), &opcoes).unwrap();
        let mut s = Sessao::com_projeto(Projeto::novo("Obra"));
        s.aplicar_ifc(&conversao, true, "casa.rvt").unwrap();
        let linhas = s.linhas_a_conferir();
        let tipos: Vec<_> = linhas
            .iter()
            .map(|l| (l.tipo, l.descricao.as_str()))
            .filter(|(tipo, _)| *tipo != TipoAConferir::Parede)
            .collect();
        assert_eq!(
            tipos,
            [
                (TipoAConferir::ParedeEmReferencia, "Objeto IfcWall sem nome"),
                (
                    TipoAConferir::PortaOuJanelaEmReferencia,
                    "Objeto IfcWindow sem nome"
                ),
            ]
        );
        for l in &linhas {
            assert!(s.conferir_grupo(&[l]).is_err(), "{}", l.descricao);
        }
    }

    /// O caminho inteiro: a leitura marca, a pessoa confere, e trazer o arquivo de novo não devolve a marca.
    #[cfg(feature = "ifc_leitura")]
    #[test]
    fn trazer_o_arquivo_de_novo_nao_devolve_a_marca_conferida() {
        use leitor_ifc::{
            Opcoes, OpcoesConversao, OpcoesDoRevit, SuspeitaDoRevit, converter_bytes,
        };
        let perfil = super::super::perfis_de_ifc().remove(0);
        let ifc = ifc::exportar(cena_com(false).sessao.projeto(), &perfil, 1_800_000_000)
            .unwrap()
            .arquivos
            .remove(ifc::NOME_DO_IFC)
            .unwrap();
        let texto = String::from_utf8(ifc.clone()).unwrap();
        let guid = texto
            .lines()
            .find(|l| l.contains("=IFCWALL") || l.contains("= IFCWALL"))
            .and_then(|l| l.split('\'').nth(1))
            .expect("a parede no arquivo")
            .to_owned();
        let opcoes = OpcoesConversao {
            revit: OpcoesDoRevit::ligadas(),
            suspeitas_do_revit: [Comprimento, FormaEmCaixa]
                .map(|motivo| SuspeitaDoRevit {
                    global_id: guid.clone(),
                    motivo,
                    diferenca_mm: None,
                })
                .to_vec(),
            ..OpcoesConversao::default()
        };
        let conversao = converter_bytes(ifc, &Opcoes::default(), &opcoes).unwrap();
        let mut s = Sessao::com_projeto(Projeto::novo("Obra"));
        s.aplicar_ifc(&conversao, true, "casa.rvt").unwrap();
        let linhas = s.linhas_a_conferir();
        assert_eq!(linhas.len(), 2);
        let parede = linhas[0].objeto;
        assert_eq!(linhas[0].marca, Comprimento.etiqueta());

        s.conferir(parede, Comprimento.etiqueta()).unwrap();
        let depois = nomes(&s, parede);
        assert_eq!(depois, [ETIQUETA_VEIO_DO_REVIT, FormaEmCaixa.etiqueta()]);
        s.aplicar_ifc(&conversao, true, "casa.rvt").unwrap();
        assert_eq!(nomes(&s, parede), depois, "a marca tirada não volta");
        assert_eq!(s.total_a_conferir(), 1);
    }
}
