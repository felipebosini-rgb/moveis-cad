//! Conteúdo do pacote em memória: a lista ordenada de entradas (nome → bytes) e as funções
//! puras projeto → entradas e entradas → projeto.
//!
//! O contêiner que junta as entradas num arquivo só (o ZIP) fica atrás do trait
//! [`Conteiner`]: este módulo não sabe nada dele.
//!
//! # Entradas, nesta ordem
//!
//! | Entrada | Conteúdo |
//! | --- | --- |
//! | `manifesto.json` | [`Manifesto`] |
//! | `projeto.json` | O [`Projeto`] sem a tabela `desenhos` |
//! | `desenhos/<id>.json` | Um por desenho 2D, em ordem de identificador |
//! | `modelos_livres/<id>.json` | A geometria de cada modelo livre (a tabela dele fica no `projeto.json`, sem ela) |
//! | `miniatura.png` | Opcional |
//! | `recursos/<hash>.<ext>` | Texturas e malhas que a tabela `recursos` cita, em ordem de nome |
//!
//! O JSON é indentado (legível) e a saída é determinística: o mesmo pacote dá sempre os
//! mesmos bytes. Ao abrir, a ordem das entradas não importa e entradas desconhecidas são
//! ignoradas (como os campos desconhecidos do JSON).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Read, Seek, Write};

use modelo::{Projeto, Uuid};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::conversao::{self, CONVERSOES, Conversao, DadosJson};
use crate::data::DataHora;
use crate::erro::{ErroPacote, MotivoNaoProjeto};
use crate::recursos::{conferir_linha, hash_sha256, nome_do_recurso};

/// Nome do formato, gravado no manifesto.
pub const NOME_FORMATO: &str = "axiordos-arq-projeto";
pub const NOME_MANIFESTO: &str = "manifesto.json";
pub const NOME_PROJETO: &str = "projeto.json";
/// Prefixo das entradas de desenho (`desenhos/<id>.json`).
pub const PASTA_DESENHOS: &str = "desenhos/";
/// Prefixo das entradas de geometria de modelo livre (`modelos_livres/<id>.json`): a geometria
/// sai do `projeto.json` para a entrada própria, que cabe no limite de JSON por entrada.
pub const PASTA_MODELOS_LIVRES: &str = "modelos_livres/";
pub const NOME_MINIATURA: &str = "miniatura.png";
/// Prefixo das entradas de recurso (`recursos/<hash>.<ext>`).
pub const PASTA_RECURSOS: &str = "recursos/";
/// Prefixo das entradas de laudo (`laudos/<hash>-<mm_por_unidade>-v<versao>.json`).
pub const PASTA_LAUDOS: &str = "laudos/";

/// Uma entrada do pacote: nome (com `/` como separador) e conteúdo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub nome: String,
    pub bytes: Vec<u8>,
}

/// Limites ao abrir, contra arquivo estragado ou malicioso (por exemplo um ZIP que
/// descompacta para gigabytes). Nada é extraído para o disco: tudo fica em memória.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limites {
    /// Tamanho máximo de uma entrada, em bytes (descompactada).
    pub max_entrada: u64,
    /// Tamanho máximo de uma entrada JSON (`manifesto.json`, `projeto.json`,
    /// `desenhos/*.json`), em bytes, descompactada. Menor que `max_entrada`: o JSON vira
    /// uma árvore `serde_json::Value` que ocupa várias vezes o tamanho do texto, enquanto
    /// um recurso (textura, malha) fica como bytes. Vale o menor dos dois.
    pub max_entrada_json: u64,
    /// Soma máxima de todas as entradas JSON (`manifesto.json`, `projeto.json`,
    /// `desenhos/*.json`), em bytes, descompactadas. Cada uma vira uma árvore
    /// `serde_json::Value` na memória, e muitas entradas JSON no limite individual somariam
    /// mais que a memória de uma máquina: este é o teto da soma, conferido antes de interpretar
    /// qualquer JSON.
    pub max_total_json: u64,
    /// Soma máxima de todas as entradas, em bytes.
    pub max_total: u64,
    /// Quantidade máxima de entradas.
    pub max_entradas: usize,
}

impl Default for Limites {
    /// 256 MiB por entrada, 64 MiB por entrada JSON e 256 MiB no total de JSON, 1 GiB no
    /// total, 10 000 entradas.
    fn default() -> Self {
        Limites {
            max_entrada: 256 << 20,
            max_entrada_json: 64 << 20,
            max_total_json: 256 << 20,
            max_total: 1 << 30,
            max_entradas: 10_000,
        }
    }
}

impl Limites {
    /// O maior tamanho que o **arquivo** do pacote pode ter para valer a pena abri-lo: o total
    /// de entradas, mais a folga da compressão que não comprime (1/16), mais 4 MiB e 1 KiB por
    /// entrada permitida (cabeçalhos e diretório central do ZIP). Um arquivo maior que isto
    /// nem tem o diretório central carregado ([`ErroPacote::ArquivoGrande`]).
    pub fn max_arquivo(&self) -> u64 {
        self.max_total
            .saturating_add(self.max_total / 16)
            .saturating_add(4 << 20)
            .saturating_add((self.max_entradas as u64).saturating_mul(1024))
    }

    /// Se a entrada de nome `nome` é JSON do pacote (conta para [`max_total_json`](Self::max_total_json)).
    pub fn e_json(nome: &str) -> bool {
        !nome.starts_with(PASTA_RECURSOS) && nome.ends_with(".json")
    }

    /// O limite de tamanho da entrada de nome `nome`: o das entradas JSON para o que não é
    /// recurso e termina em `.json`, o geral para o resto.
    pub fn limite_da_entrada(&self, nome: &str) -> u64 {
        if Self::e_json(nome) {
            self.max_entrada_json.min(self.max_entrada)
        } else {
            self.max_entrada
        }
    }

    /// Lê uma entrada do contêiner respeitando os limites: confere o nome, nunca lê mais
    /// que o limite por entrada nem que o que resta do total (mesmo que o contêiner declare
    /// um tamanho menor, ou minta), e soma o lido em `total`.
    ///
    /// É o caminho que todo [`Conteiner::ler`] deve usar para cada entrada.
    pub fn ler_entrada(
        &self,
        nome: &str,
        leitor: &mut dyn Read,
        total: &mut u64,
    ) -> Result<Vec<u8>, ErroPacote> {
        validar_nome(nome)?;
        let resta = self.max_total.saturating_sub(*total);
        let limite = self.limite_da_entrada(nome);
        let teto = limite.min(resta);
        let mut bytes = Vec::new();
        leitor
            .take(teto.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(ErroPacote::Leitura)?;
        let lido = bytes.len() as u64;
        if lido > limite {
            return Err(ErroPacote::EntradaGrande {
                nome: nome.to_owned(),
                limite,
            });
        }
        if lido > resta {
            return Err(ErroPacote::PacoteGrande {
                limite: self.max_total,
            });
        }
        *total += lido;
        Ok(bytes)
    }
}

/// Confere um nome de entrada: não vazio, relativo, sem componente `.`, `..` ou vazio (nem
/// barra no fim), sem barra invertida, `:` ou caractere nulo. Os nomes deste formato usam
/// só `/`; os outros caracteres são recusados porque viram caminho perigoso no Windows.
pub fn validar_nome(nome: &str) -> Result<(), ErroPacote> {
    let invalido = || ErroPacote::NomeInvalido {
        nome: nome.to_owned(),
    };
    if nome.is_empty() || nome.starts_with('/') || nome.contains(['\\', ':', '\0']) {
        return Err(invalido());
    }
    if nome
        .split('/')
        .any(|parte| parte.is_empty() || parte == "." || parte == "..")
    {
        return Err(invalido());
    }
    Ok(())
}

/// Onde o contêiner lê: tudo que lê e busca (um arquivo, uma memória). O ZIP precisa de
/// busca porque o diretório central fica no fim do arquivo.
pub trait Origem: Read + Seek {}
impl<T: Read + Seek + ?Sized> Origem for T {}

/// Onde o contêiner escreve: tudo que escreve e busca (o ZIP volta ao cabeçalho de cada
/// entrada para gravar tamanho e CRC).
pub trait Destino: Write + Seek {}
impl<T: Write + Seek + ?Sized> Destino for T {}

/// O contêiner que junta as entradas num arquivo só. [`ConteinerZip`](crate::ConteinerZip)
/// é o do produto; os testes usam também contêineres triviais ou defeituosos.
///
/// `escrever` grava as entradas na ordem dada. `ler` devolve as entradas na ordem do
/// arquivo e **deve ler cada uma por [`Limites::ler_entrada`]** (o que confere nome e
/// tamanhos sem carregar mais que o limite) e respeitar [`Limites::max_entradas`]. Erros do
/// formato do contêiner viram [`ErroPacote::ConteinerInvalido`]. Nada é extraído para o
/// disco.
///
/// Os dois métodos com implementação padrão têm uso próprio:
/// [`ler_tolerante`](Self::ler_tolerante) para abrir um projeto de que só um recurso está
/// estragado, e [`ler_manifesto`](Self::ler_manifesto) para saber qual gravação está num
/// arquivo sem ler o resto.
pub trait Conteiner: Send + Sync + std::fmt::Debug {
    fn escrever(&self, entradas: &[Entrada], destino: &mut dyn Destino) -> io::Result<()>;
    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote>;

    /// Como [`ler`](Self::ler), mas uma entrada `recursos/*` que não se lê até o fim (CRC que
    /// não bate, deflate estragado) não impede a leitura: o contêiner segue para a próxima e
    /// anota o nome em [`EntradasLidas::recursos_corrompidos`]. Qualquer outro erro continua
    /// fatal. O padrão chama `ler` (um contêiner que não sabe seguir adiante não anota nada e
    /// falha inteiro).
    fn ler_tolerante(
        &self,
        origem: &mut dyn Origem,
        limites: &Limites,
    ) -> Result<EntradasLidas, ErroPacote> {
        Ok(EntradasLidas {
            entradas: self.ler(origem, limites)?,
            recursos_corrompidos: Vec::new(),
        })
    }

    /// Lê só os bytes de `manifesto.json`. O padrão lê tudo e escolhe a entrada; o ZIP lê só
    /// ela.
    fn ler_manifesto(
        &self,
        origem: &mut dyn Origem,
        limites: &Limites,
    ) -> Result<Vec<u8>, ErroPacote> {
        self.ler(origem, limites)?
            .into_iter()
            .find(|e| e.nome == NOME_MANIFESTO)
            .map(|e| e.bytes)
            .ok_or(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))
    }
}

/// O que [`Conteiner::ler_tolerante`] leu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntradasLidas {
    pub entradas: Vec<Entrada>,
    /// Nomes (`recursos/<hash>.<ext>`) das entradas de recurso que não puderam ser lidas até o
    /// fim; não estão em `entradas`.
    pub recursos_corrompidos: Vec<String>,
}

/// O `manifesto.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifesto {
    /// Sempre [`NOME_FORMATO`].
    pub formato: String,
    /// Versão do formato ([`modelo::VERSAO_FORMATO`] ao gravar).
    pub versao_formato: u32,
    /// Versão do programa que gravou.
    pub versao_programa: String,
    /// Quando o projeto foi criado (não muda nas gravações).
    pub criado_em: DataHora,
    /// Quando esta gravação foi feita.
    pub gravado_em: DataHora,
    /// Identificador do projeto: não muda nas gravações nem em "salvar como".
    pub id_projeto: Uuid,
    /// Identificador desta gravação: novo a cada gravação. O arquivo de recuperação aponta
    /// para ele.
    pub id_gravacao: Uuid,
}

/// O conteúdo de um arquivo de projeto, já lido.
#[derive(Clone, Debug, PartialEq)]
pub struct Pacote {
    pub manifesto: Manifesto,
    pub projeto: Projeto,
    /// Bytes de `miniatura.png`.
    pub miniatura: Option<Vec<u8>>,
    /// Conteúdo dos recursos, pelo nome dentro de `recursos/` (`<hash>.<ext>`). Ao abrir, só
    /// entram os que a tabela `recursos` do projeto cita, com o hash (SHA-256) conferido; ao
    /// gravar, só são gravados os que a tabela cita (ver "Recursos" na documentação do pacote).
    ///
    /// Limitação conhecida: ficam todos em memória (limitados por [`Limites::max_total`]).
    pub recursos: BTreeMap<String, Vec<u8>>,
    /// Recursos que a tabela cita e cujo conteúdo está **corrompido** no arquivo (o hash não
    /// bate com o nome, ou a leitura da entrada falhou: CRC, deflate). `<hash>.<ext>`, na ordem
    /// da tabela. Não estão em `recursos` (não são carregados nem regravados) e não contam como
    /// ausentes ([`recursos_ausentes`](Self::recursos_ausentes)).
    pub recursos_corrompidos: Vec<String>,
    /// Laudos de inspeção guardados em `laudos/<hash>-<mm_por_unidade>-v<versao>.json`, como bytes
    /// JSON opacos (este pacote não depende de `inspecao`). Ao abrir, só entram os citados por
    /// algum `ObjetoMalha::laudo` — laudo citado ausente no pacote não é erro; ao gravar, só são
    /// gravados os citados.
    pub laudos: BTreeMap<String, Vec<u8>>,
}

impl Pacote {
    /// As entradas do pacote, na ordem fixa do formato.
    pub fn para_entradas(&self) -> Result<Vec<Entrada>, ErroPacote> {
        montar_entradas(
            &self.manifesto,
            &self.projeto,
            self.miniatura.as_deref(),
            &self.recursos,
            &self.laudos,
        )
    }

    /// Lê o pacote das entradas, convertendo versões antigas pela lista real
    /// ([`CONVERSOES`]) até [`modelo::VERSAO_FORMATO`].
    pub fn de_entradas(entradas: Vec<Entrada>, limites: &Limites) -> Result<Self, ErroPacote> {
        Self::de_entradas_com_conversoes(entradas, limites, modelo::VERSAO_FORMATO, CONVERSOES)
    }

    /// Como [`de_entradas`](Self::de_entradas), com o que [`Conteiner::ler_tolerante`] leu: os
    /// recursos que o contêiner não conseguiu ler entram em
    /// [`recursos_corrompidos`](Self::recursos_corrompidos).
    pub fn de_entradas_lidas(lidas: EntradasLidas, limites: &Limites) -> Result<Self, ErroPacote> {
        let EntradasLidas {
            entradas,
            recursos_corrompidos,
        } = lidas;
        let mut pacote = Self::de_entradas(entradas, limites)?;
        for nome in recursos_corrompidos {
            let curto = nome.strip_prefix(PASTA_RECURSOS).unwrap_or(&nome);
            let citado = pacote
                .projeto
                .recursos()
                .iter()
                .any(|(_, r)| nome_do_recurso(r) == curto);
            if citado && !pacote.recursos_corrompidos.iter().any(|n| n == curto) {
                pacote.recursos_corrompidos.push(curto.to_owned());
            }
        }
        Ok(pacote)
    }

    /// Como [`de_entradas`](Self::de_entradas), com a versão de destino e a lista de
    /// conversões dadas (para testar a cadeia com versões de mentira).
    ///
    /// Ordem: limites e nomes; manifesto (só formato e versão); versão mais nova é recusada
    /// antes de olhar o resto; conversões sobre o JSON; desenhos devolvidos ao projeto;
    /// manifesto completo; projeto pelo modelo (com a validação dele).
    pub fn de_entradas_com_conversoes(
        entradas: Vec<Entrada>,
        limites: &Limites,
        versao_programa: u32,
        conversoes: &[Conversao],
    ) -> Result<Self, ErroPacote> {
        conferir_limites(&entradas, limites)?;

        let mut por_nome: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for e in entradas {
            por_nome.insert(e.nome, e.bytes);
        }

        let manifesto_bytes = por_nome
            .remove(NOME_MANIFESTO)
            .ok_or(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))?;
        let (manifesto, versao) = ler_cabeca_do_manifesto(&manifesto_bytes)?;
        if versao > versao_programa {
            return Err(ErroPacote::VersaoMaisNova {
                arquivo: versao,
                programa: versao_programa,
            });
        }

        let projeto_bytes =
            por_nome
                .remove(NOME_PROJETO)
                .ok_or_else(|| ErroPacote::EntradaAusente {
                    nome: NOME_PROJETO.into(),
                })?;
        let projeto = ler_json(NOME_PROJETO, &projeto_bytes)?;

        let mut desenhos = Map::new();
        let mut geometrias = Map::new();
        let mut miniatura = None;
        let mut recursos_brutos = Vec::new();
        let mut laudos_brutos = Vec::new();
        for (nome, bytes) in por_nome {
            if let Some(resto) = nome.strip_prefix(PASTA_DESENHOS) {
                let id =
                    resto
                        .strip_suffix(".json")
                        .ok_or_else(|| ErroPacote::DesenhoInvalido {
                            entrada: nome.clone(),
                            motivo: "o nome precisa terminar em .json".into(),
                        })?;
                let valor = ler_json(&nome, &bytes)?;
                desenhos.insert(id.to_owned(), valor);
            } else if let Some(resto) = nome.strip_prefix(PASTA_MODELOS_LIVRES) {
                let id =
                    resto
                        .strip_suffix(".json")
                        .ok_or_else(|| ErroPacote::ModeloLivreInvalido {
                            entrada: nome.clone(),
                            motivo: "o nome precisa terminar em .json".into(),
                        })?;
                let valor = ler_json(&nome, &bytes)?;
                geometrias.insert(id.to_owned(), valor);
            } else if let Some(resto) = nome.strip_prefix(PASTA_RECURSOS) {
                recursos_brutos.push((resto.to_owned(), bytes));
            } else if let Some(resto) = nome.strip_prefix(PASTA_LAUDOS) {
                laudos_brutos.push((resto.to_owned(), bytes));
            } else if nome == NOME_MINIATURA {
                miniatura = Some(bytes);
            }
            // Outras entradas: ignoradas.
        }

        let mut dados = DadosJson {
            manifesto,
            projeto,
            desenhos,
        };
        conversao::converter_em_cadeia(&mut dados, versao, versao_programa, conversoes)?;
        let DadosJson {
            manifesto,
            mut projeto,
            desenhos,
        } = dados;

        let tabela = recompor_desenhos(desenhos)?;
        let objeto = projeto
            .as_object_mut()
            .ok_or_else(|| ErroPacote::JsonInvalido {
                entrada: NOME_PROJETO.into(),
                detalhe: "o projeto não é um objeto JSON".into(),
            })?;
        if objeto.contains_key("desenhos") {
            return Err(ErroPacote::DesenhoInvalido {
                entrada: NOME_PROJETO.into(),
                motivo: "os desenhos ficam em entradas próprias, não no projeto".into(),
            });
        }
        objeto.insert("desenhos".into(), Value::Object(tabela));
        juntar_geometrias(objeto, geometrias)?;

        let manifesto: Manifesto = serde_json::from_value(manifesto).map_err(|e| {
            ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoInvalido {
                detalhe: e.to_string(),
            })
        })?;
        let projeto: Projeto =
            serde_json::from_value(projeto).map_err(|e| ErroPacote::ProjetoInvalido {
                detalhe: e.to_string(),
            })?;
        let (recursos, recursos_corrompidos) = conferir_recursos(&projeto, recursos_brutos)?;
        let laudos = filtrar_laudos(&projeto, laudos_brutos);
        Ok(Pacote {
            manifesto,
            projeto,
            miniatura,
            recursos,
            recursos_corrompidos,
            laudos,
        })
    }

    /// Os recursos que a tabela `recursos` cita e que não estão no pacote (`<hash>.<ext>`,
    /// na ordem da tabela), fora os corrompidos ([`recursos_corrompidos`](Self::recursos_corrompidos)).
    /// O projeto abre assim mesmo; a interface mostra o aviso.
    pub fn recursos_ausentes(&self) -> Vec<String> {
        self.projeto
            .recursos()
            .iter()
            .map(|(_, r)| nome_do_recurso(r))
            .filter(|nome| {
                !self.recursos.contains_key(nome) && !self.recursos_corrompidos.contains(nome)
            })
            .collect()
    }

    /// Nomes dos laudos citados por algum `ObjetoMalha::laudo` que não vieram no pacote. Não é
    /// erro ao abrir: a sessão reexamina esses objetos em segundo plano.
    pub fn laudos_ausentes(&self) -> Vec<String> {
        let mut ausentes = Vec::new();
        for (_, m) in self.projeto.malhas().iter() {
            if let Some(chave) = &m.laudo {
                let nome = chave.nome_arquivo();
                if !self.laudos.contains_key(&nome) && !ausentes.contains(&nome) {
                    ausentes.push(nome);
                }
            }
        }
        ausentes
    }
}

/// Fica só com os laudos citados por algum `ObjetoMalha::laudo`. Laudo citado que falta no pacote
/// não é erro (o objeto abre sem laudo para ser reexaminado); laudo não citado é ignorado.
fn filtrar_laudos(projeto: &Projeto, brutos: Vec<(String, Vec<u8>)>) -> BTreeMap<String, Vec<u8>> {
    let citados: HashSet<String> = projeto
        .malhas()
        .iter()
        .filter_map(|(_, m)| m.laudo.as_ref().map(|c| c.nome_arquivo()))
        .collect();
    let mut laudos = BTreeMap::new();
    for (nome, bytes) in brutos {
        if citados.contains(&nome) {
            laudos.insert(nome, bytes);
        }
    }
    laudos
}

/// Os recursos que conferem (por nome) e os nomes dos corrompidos.
type RecursosConferidos = (BTreeMap<String, Vec<u8>>, Vec<String>);

/// Fica só com os recursos que a tabela cita e confere o hash do conteúdo contra o nome.
/// Recurso que nenhuma linha cita é ignorado. Linha mal formada é erro; conteúdo com hash
/// errado não é carregado e vai para a lista de corrompidos (na ordem da tabela).
fn conferir_recursos(
    projeto: &Projeto,
    mut brutos: Vec<(String, Vec<u8>)>,
) -> Result<RecursosConferidos, ErroPacote> {
    let mut citados = HashMap::new();
    let mut ordem = Vec::new();
    for (_, linha) in projeto.recursos().iter() {
        conferir_linha(linha)?;
        let nome = nome_do_recurso(linha);
        ordem.push(nome.clone());
        citados.insert(nome, linha.hash.as_str());
    }
    let mut recursos = BTreeMap::new();
    let mut corrompidos = HashSet::new();
    for (nome, bytes) in brutos.drain(..) {
        let Some(hash) = citados.get(&nome) else {
            continue;
        };
        if hash_sha256(&bytes) == **hash {
            recursos.insert(nome, bytes);
        } else {
            corrompidos.insert(nome);
        }
    }
    let corrompidos = ordem
        .into_iter()
        .filter(|n| corrompidos.contains(n))
        .collect();
    Ok((recursos, corrompidos))
}

/// As entradas do pacote, na ordem fixa do formato, sem precisar de um [`Pacote`] (que é
/// dono do projeto).
pub fn montar_entradas(
    manifesto: &Manifesto,
    projeto: &Projeto,
    miniatura: Option<&[u8]>,
    recursos: &BTreeMap<String, Vec<u8>>,
    laudos: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<Entrada>, ErroPacote> {
    let laudos_citados: HashSet<String> = projeto
        .malhas()
        .iter()
        .filter_map(|(_, m)| m.laudo.as_ref().map(|c| c.nome_arquivo()))
        .collect();
    let citados: HashSet<String> = projeto
        .recursos()
        .iter()
        .map(|(_, r)| nome_do_recurso(r))
        .collect();
    let mut entradas = vec![Entrada {
        nome: NOME_MANIFESTO.into(),
        bytes: para_json(NOME_MANIFESTO, manifesto)?,
    }];

    let mut projeto = serde_json::to_value(projeto).map_err(|e| ErroPacote::ProjetoInvalido {
        detalhe: e.to_string(),
    })?;
    let desenhos = projeto
        .as_object_mut()
        .and_then(|p| p.remove("desenhos"))
        .ok_or_else(|| ErroPacote::ProjetoInvalido {
            detalhe: "projeto sem tabela de desenhos".into(),
        })?;
    let geometrias = separar_geometrias(&mut projeto)?;
    entradas.push(Entrada {
        nome: NOME_PROJETO.into(),
        bytes: para_json(NOME_PROJETO, &projeto)?,
    });
    // A tabela já vem em ordem de UUID (o `Map` do serde_json, sem `preserve_order`, é
    // ordenado; a tabela do modelo também).
    if let Value::Object(desenhos) = desenhos {
        for (id, desenho) in &desenhos {
            let nome = format!("{PASTA_DESENHOS}{id}.json");
            entradas.push(Entrada {
                bytes: para_json(&nome, desenho)?,
                nome,
            });
        }
    }
    for (id, geometria) in &geometrias {
        let nome = format!("{PASTA_MODELOS_LIVRES}{id}.json");
        entradas.push(Entrada {
            bytes: para_json(&nome, geometria)?,
            nome,
        });
    }
    if let Some(m) = miniatura {
        entradas.push(Entrada {
            nome: NOME_MINIATURA.into(),
            bytes: m.to_vec(),
        });
    }
    // Só os recursos que a tabela cita: o que nenhuma linha cita não é regravado.
    for (nome, bytes) in recursos.iter().filter(|(nome, _)| citados.contains(*nome)) {
        let nome = format!("{PASTA_RECURSOS}{nome}");
        validar_nome(&nome)?;
        entradas.push(Entrada {
            nome,
            bytes: bytes.clone(),
        });
    }
    // Só os laudos citados por algum ObjetoMalha::laudo: órfãos não são gravados.
    for (nome, bytes) in laudos
        .iter()
        .filter(|(nome, _)| laudos_citados.contains(*nome))
    {
        let nome = format!("{PASTA_LAUDOS}{nome}");
        validar_nome(&nome)?;
        entradas.push(Entrada {
            nome,
            bytes: bytes.clone(),
        });
    }
    Ok(entradas)
}

/// Quanto de JSON um desenho novo ocupa no arquivo, e quanto o projeto passa a ocupar com ele (o JSON que
/// [`montar_entradas`] grava, por entrada e no total). Não mexe no projeto: serve para conferir **antes** de o
/// desenho entrar, contra [`Limites::max_entrada_json`] (o desenho) e [`Limites::max_total_json`] (o total).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OcupacaoJson {
    /// O JSON da entrada nova, em bytes: o desenho (`desenhos/<id>.json`) ou a geometria de um modelo
    /// livre (`modelos_livres/<id>.json`).
    pub desenho: u64,
    /// O JSON de todas as entradas JSON do projeto com o desenho novo, em bytes. O manifesto não entra como
    /// foi montado aqui: conta-se [`RESERVA_DO_MANIFESTO`] no lugar dele.
    pub total: u64,
}

/// Bytes reservados para o `manifesto.json` (o real tem umas poucas centenas de bytes).
pub const RESERVA_DO_MANIFESTO: u64 = 4096;

/// Mede [`OcupacaoJson`] de `desenho` como um desenho a mais do `projeto`.
pub fn ocupacao_json_com_desenho(
    projeto: &Projeto,
    desenho: &modelo::Desenho2D,
) -> Result<OcupacaoJson, ErroPacote> {
    let nome = format!("{PASTA_DESENHOS}novo.json");
    let do_desenho = para_json(&nome, desenho)?.len() as u64;
    // Um manifesto qualquer só para montar as entradas do projeto (o tamanho dele não entra).
    let manifesto = Manifesto {
        formato: NOME_FORMATO.into(),
        versao_formato: modelo::VERSAO_FORMATO,
        versao_programa: String::new(),
        criado_em: DataHora::de_segundos(0),
        gravado_em: DataHora::de_segundos(0),
        id_projeto: Uuid::nil(),
        id_gravacao: Uuid::nil(),
    };
    let entradas = montar_entradas(
        &manifesto,
        projeto,
        None,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    let do_projeto: u64 = entradas
        .iter()
        .filter(|e| e.nome != NOME_MANIFESTO && Limites::e_json(&e.nome))
        .map(|e| e.bytes.len() as u64)
        .sum();
    Ok(OcupacaoJson {
        desenho: do_desenho,
        total: do_projeto
            .saturating_add(do_desenho)
            .saturating_add(RESERVA_DO_MANIFESTO),
    })
}

/// Confere quantidade, nomes, repetição e tamanhos (de novo, mesmo que o contêiner já tenha
/// conferido: as entradas podem vir de qualquer lugar).
fn conferir_limites(entradas: &[Entrada], limites: &Limites) -> Result<(), ErroPacote> {
    if entradas.len() > limites.max_entradas {
        return Err(ErroPacote::EntradasDemais {
            limite: limites.max_entradas,
        });
    }
    let mut vistos = HashSet::new();
    let mut total = 0u64;
    let mut total_json = 0u64;
    for e in entradas {
        validar_nome(&e.nome)?;
        if !vistos.insert(e.nome.as_str()) {
            return Err(ErroPacote::EntradaRepetida {
                nome: e.nome.clone(),
            });
        }
        let tamanho = e.bytes.len() as u64;
        let limite = limites.limite_da_entrada(&e.nome);
        if tamanho > limite {
            return Err(ErroPacote::EntradaGrande {
                nome: e.nome.clone(),
                limite,
            });
        }
        total = total.saturating_add(tamanho);
        if total > limites.max_total {
            return Err(ErroPacote::PacoteGrande {
                limite: limites.max_total,
            });
        }
        if Limites::e_json(&e.nome) {
            total_json = total_json.saturating_add(tamanho);
            if total_json > limites.max_total_json {
                return Err(ErroPacote::JsonGrande {
                    limite: limites.max_total_json,
                });
            }
        }
    }
    Ok(())
}

/// A versão do formato que o `manifesto.json` das entradas diz (antes de qualquer conversão), se
/// o manifesto existe e tem versão. Não valida mais nada: quem lê o pacote de verdade é
/// [`Pacote::de_entradas_lidas`].
pub(crate) fn versao_do_manifesto(entradas: &[Entrada]) -> Option<u32> {
    let m = entradas.iter().find(|e| e.nome == NOME_MANIFESTO)?;
    ler_cabeca_do_manifesto(&m.bytes).ok().map(|(_, v)| v)
}

/// Lê do manifesto só o necessário para decidir se abre: o nome do formato e a versão. O
/// resto pode ser de uma versão futura e só é lido depois das conversões.
fn ler_cabeca_do_manifesto(bytes: &[u8]) -> Result<(Value, u32), ErroPacote> {
    let invalido =
        |detalhe: String| ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoInvalido { detalhe });
    let valor: Value = serde_json::from_slice(bytes).map_err(|e| invalido(e.to_string()))?;
    let objeto = valor
        .as_object()
        .ok_or_else(|| invalido("o manifesto não é um objeto JSON".into()))?;
    let formato = objeto
        .get("formato")
        .and_then(Value::as_str)
        .ok_or_else(|| invalido("sem nome do formato".into()))?;
    if formato != NOME_FORMATO {
        return Err(ErroPacote::NaoEProjeto(
            MotivoNaoProjeto::FormatoDiferente {
                formato: formato.to_owned(),
            },
        ));
    }
    let versao = objeto
        .get("versao_formato")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| invalido("sem versão do formato".into()))?;
    Ok((valor, versao))
}

fn ler_json(entrada: &str, bytes: &[u8]) -> Result<Value, ErroPacote> {
    serde_json::from_slice(bytes).map_err(|e| ErroPacote::JsonInvalido {
        entrada: entrada.to_owned(),
        detalhe: e.to_string(),
    })
}

/// Confere os nomes dos desenhos (UUID na forma canônica, para regravar igual) e devolve a
/// tabela.
fn recompor_desenhos(desenhos: Map<String, Value>) -> Result<Map<String, Value>, ErroPacote> {
    for id in desenhos.keys() {
        let canonico = Uuid::parse_str(id)
            .ok()
            .is_some_and(|u| u.hyphenated().to_string() == *id);
        if !canonico {
            return Err(ErroPacote::DesenhoInvalido {
                entrada: format!("{PASTA_DESENHOS}{id}.json"),
                motivo: "o nome precisa ser o identificador do desenho (UUID em minúsculas)".into(),
            });
        }
    }
    Ok(desenhos)
}

/// Tira a geometria de cada modelo livre do `projeto.json` (a chave `geometria` do objeto) e devolve
/// as geometrias pelo identificador, para a entrada própria `modelos_livres/<id>.json`.
fn separar_geometrias(projeto: &mut Value) -> Result<Map<String, Value>, ErroPacote> {
    let mut geometrias = Map::new();
    let Some(objeto) = projeto.as_object_mut() else {
        return Ok(geometrias);
    };
    if let Some(Value::Object(tabela)) = objeto.get_mut("modelos_livres") {
        for (id, modelo) in tabela.iter_mut() {
            let geometria = modelo
                .as_object_mut()
                .and_then(|m| m.remove("geometria"))
                .ok_or_else(|| ErroPacote::ProjetoInvalido {
                    detalhe: format!("o modelo livre {id} não tem geometria"),
                })?;
            geometrias.insert(id.clone(), geometria);
        }
    }
    Ok(geometrias)
}

/// Põe de volta, em cada objeto da tabela `modelos_livres` do projeto, a geometria da entrada
/// própria. Confere: o identificador é canônico (o do objeto), cada objeto tem a sua entrada, e
/// nenhuma entrada sobra (órfã). Geometria que veio dentro do `projeto.json` é recusada: ela fica
/// nas entradas próprias.
fn juntar_geometrias(
    projeto: &mut Map<String, Value>,
    mut geometrias: Map<String, Value>,
) -> Result<(), ErroPacote> {
    if let Some(tabela) = projeto.get_mut("modelos_livres") {
        let Value::Object(tabela) = tabela else {
            return Err(ErroPacote::ModeloLivreInvalido {
                entrada: NOME_PROJETO.into(),
                motivo: "a tabela de modelos livres não é um objeto JSON".into(),
            });
        };
        for (id, modelo) in tabela.iter_mut() {
            conferir_id_canonico(id, &format!("{PASTA_MODELOS_LIVRES}{id}.json"))?;
            let entrada = format!("{PASTA_MODELOS_LIVRES}{id}.json");
            let objeto = modelo
                .as_object_mut()
                .ok_or_else(|| ErroPacote::ModeloLivreInvalido {
                    entrada: NOME_PROJETO.into(),
                    motivo: format!("o modelo livre {id} não é um objeto JSON"),
                })?;
            if objeto.contains_key("geometria") {
                return Err(ErroPacote::ModeloLivreInvalido {
                    entrada: NOME_PROJETO.into(),
                    motivo: "a geometria fica em entrada própria, não no projeto".into(),
                });
            }
            let geometria = geometrias
                .remove(id)
                .ok_or(ErroPacote::EntradaAusente { nome: entrada })?;
            objeto.insert("geometria".into(), geometria);
        }
    }
    if let Some((id, _)) = geometrias.into_iter().next() {
        return Err(ErroPacote::ModeloLivreInvalido {
            entrada: format!("{PASTA_MODELOS_LIVRES}{id}.json"),
            motivo: "a entrada não tem modelo livre no projeto (órfã)".into(),
        });
    }
    Ok(())
}

/// Confere que o identificador da entrada é um UUID na forma canônica (para regravar igual).
fn conferir_id_canonico(id: &str, entrada: &str) -> Result<(), ErroPacote> {
    let canonico = Uuid::parse_str(id)
        .ok()
        .is_some_and(|u| u.hyphenated().to_string() == id);
    if canonico {
        Ok(())
    } else {
        Err(ErroPacote::ModeloLivreInvalido {
            entrada: entrada.to_owned(),
            motivo: "o nome precisa ser o identificador do modelo livre (UUID em minúsculas)"
                .into(),
        })
    }
}

/// Mede [`OcupacaoJson`] de um modelo livre novo: a entrada `modelos_livres/<id>.json` (a geometria)
/// e o `projeto.json` com o objeto a mais (sem a geometria). Como [`ocupacao_json_com_desenho`]: não
/// mexe no projeto, e serve para conferir antes de o objeto entrar.
pub fn ocupacao_json_com_modelo_livre(
    projeto: &Projeto,
    objeto: &modelo::ObjetoLivre,
) -> Result<OcupacaoJson, ErroPacote> {
    let nome = format!("{PASTA_MODELOS_LIVRES}novo.json");
    let da_geometria = para_json(&nome, &objeto.geometria)?.len() as u64;
    let mut sem_geometria =
        serde_json::to_value(objeto).map_err(|e| ErroPacote::ProjetoInvalido {
            detalhe: e.to_string(),
        })?;
    if let Some(o) = sem_geometria.as_object_mut() {
        o.remove("geometria");
    }
    let do_objeto = para_json(NOME_PROJETO, &sem_geometria)?.len() as u64;
    let manifesto = Manifesto {
        formato: NOME_FORMATO.into(),
        versao_formato: modelo::VERSAO_FORMATO,
        versao_programa: String::new(),
        criado_em: DataHora::de_segundos(0),
        gravado_em: DataHora::de_segundos(0),
        id_projeto: Uuid::nil(),
        id_gravacao: Uuid::nil(),
    };
    let entradas = montar_entradas(
        &manifesto,
        projeto,
        None,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    let do_projeto: u64 = entradas
        .iter()
        .filter(|e| e.nome != NOME_MANIFESTO && Limites::e_json(&e.nome))
        .map(|e| e.bytes.len() as u64)
        .sum();
    Ok(OcupacaoJson {
        desenho: da_geometria,
        total: do_projeto
            .saturating_add(do_objeto)
            .saturating_add(da_geometria)
            .saturating_add(RESERVA_DO_MANIFESTO),
    })
}

/// JSON indentado com quebra de linha no fim.
fn para_json<T: Serialize + ?Sized>(entrada: &str, valor: &T) -> Result<Vec<u8>, ErroPacote> {
    let mut v = serde_json::to_vec_pretty(valor).map_err(|e| ErroPacote::JsonInvalido {
        entrada: entrada.to_owned(),
        detalhe: e.to_string(),
    })?;
    v.push(b'\n');
    Ok(v)
}
