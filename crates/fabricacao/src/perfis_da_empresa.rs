//! Catálogo de perfis de saída: os de fábrica (somente leitura) e os da empresa (editáveis),
//! guardados em disco um JSON por perfil. Lógica pura: o app só diz em que pasta.
//!
//! # Regras
//!
//! - O nome do perfil é único no catálogo inteiro, sem distinguir maiúsculas de minúsculas nem
//!   espaços nas pontas (o nome vira nome de arquivo, e o Windows não os distingue).
//! - Perfil de fábrica nunca é sobrescrito nem removido: para mudar um, [`CatalogoDePerfis::duplicar`].
//! - [`CatalogoDePerfis::salvar`] valida o perfil antes ([`Perfil::validar`]).
//! - Ordem determinística: fábrica (na ordem de [`perfis_de_fabrica`]), depois os da empresa por
//!   nome (sem distinguir maiúsculas), desempate pelo nome exato.
//! - [`CatalogoDePerfis::carregar_de`] nunca falha: arquivo ilegível, JSON quebrado, perfil
//!   inválido ou nome repetido (de outro perfil da empresa) é ignorado e vai para
//!   [`CatalogoDePerfis::problemas`].
//! - Perfil da empresa com nome de um perfil de fábrica entra com outro nome, `<nome> (da empresa)`,
//!   e o aviso vai para [`CatalogoDePerfis::avisos`]. Carregar não grava nada: o arquivo muda de nome
//!   na próxima gravação.
//! - [`CatalogoDePerfis::gravar_em`] escreve cada perfil num temporário (`.tmp`), força o disco (`sync_all`) e
//!   renomeia, então um corte de energia não deixa JSON pela metade. Só apaga arquivos de perfis que o próprio
//!   catálogo conhecia e que saíram dele (removidos ou renomeados); nunca arquivos com problema.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::exportar::sanear_nome;
use crate::perfil::{ErroPerfil, Perfil, perfis_de_fabrica};

/// Arquivo da pasta de perfis que o catálogo não aceitou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProblemaDePerfil {
    /// Nome do arquivo (sem a pasta).
    pub arquivo: String,
    pub mensagem: String,
}

/// Por que uma operação do catálogo não foi feita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroCatalogo {
    NomeVazio,
    /// Já existe um perfil com esse nome (de fábrica ou da empresa).
    NomeJaExiste(String),
    /// O perfil é de fábrica: não pode ser sobrescrito nem removido.
    DeFabrica(String),
    /// Não há perfil com esse nome.
    Inexistente(String),
    /// O perfil não passa em [`Perfil::validar`].
    Invalido(Vec<ErroPerfil>),
    /// Falha ao gravar em disco.
    Disco(String),
}

impl fmt::Display for ErroCatalogo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroCatalogo::NomeVazio => write!(f, "o perfil precisa de um nome"),
            ErroCatalogo::NomeJaExiste(n) => write!(f, "já existe um perfil chamado \"{n}\""),
            ErroCatalogo::DeFabrica(n) => write!(
                f,
                "\"{n}\" é um perfil de fábrica e não pode ser alterado: duplique-o e edite a cópia"
            ),
            ErroCatalogo::Inexistente(n) => write!(f, "não existe o perfil \"{n}\""),
            ErroCatalogo::Invalido(e) => write!(f, "perfil inválido ({} problema(s))", e.len()),
            ErroCatalogo::Disco(m) => write!(f, "não foi possível gravar os perfis: {m}"),
        }
    }
}

impl std::error::Error for ErroCatalogo {}

/// Perfis de fábrica (somente leitura) e perfis da empresa (editáveis).
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogoDePerfis {
    fabrica: Vec<Perfil>,
    empresa: Vec<Perfil>,
    problemas: Vec<ProblemaDePerfil>,
    /// Perfis da empresa que `carregar_de` renomeou por terem nome de fábrica. Ficam até o catálogo ser
    /// carregado de novo; gravar não os apaga.
    avisos: Vec<String>,
    /// Arquivo de cada perfil da empresa que existe (ou existiu) em disco, pela chave do nome.
    arquivos: BTreeMap<String, String>,
    /// A memória tem mudança que o disco pode não ter: algo mudou, ou a última gravação falhou.
    pendente: bool,
    /// Arquivos que uma gravação que falhou no meio chegou a escrever. A próxima que der certo apaga os
    /// que não servirem mais.
    escritos: BTreeSet<String>,
}

impl Default for CatalogoDePerfis {
    fn default() -> Self {
        Self::novo()
    }
}

/// Chave de comparação do nome: sem espaços nas pontas e sem distinguir maiúsculas.
fn chave(nome: &str) -> String {
    nome.trim().to_lowercase()
}

/// A marca de teste vale para a lista que foi testada: se o perfil que chega escreve outra lista que a
/// guardada, a marca cai, mesmo que o perfil que chegou traga uma marca sua.
fn tira_marca_se_mudou_a_lista(perfil: &mut Perfil, guardado: &Perfil) {
    if !perfil.escreve_a_mesma_lista(guardado) {
        perfil.situacao_do_teste = None;
    }
}

fn eh_json(nome: &str) -> bool {
    nome.to_lowercase().ends_with(".json")
}

impl CatalogoDePerfis {
    /// Só os perfis de fábrica.
    pub fn novo() -> Self {
        CatalogoDePerfis {
            fabrica: perfis_de_fabrica(),
            empresa: Vec::new(),
            problemas: Vec::new(),
            avisos: Vec::new(),
            arquivos: BTreeMap::new(),
            pendente: false,
            escritos: BTreeSet::new(),
        }
    }

    pub fn fabrica(&self) -> &[Perfil] {
        &self.fabrica
    }

    /// Os da empresa, em ordem de nome.
    pub fn empresa(&self) -> &[Perfil] {
        &self.empresa
    }

    /// Arquivos que `carregar_de` ignorou, em ordem de nome de arquivo.
    pub fn problemas(&self) -> &[ProblemaDePerfil] {
        &self.problemas
    }

    /// Perfis da empresa que [`carregar_de`](Self::carregar_de) entrou com outro nome, porque o nome
    /// era de um perfil de fábrica. Até o catálogo ser carregado de novo.
    pub fn avisos(&self) -> &[String] {
        &self.avisos
    }

    /// Todos, na ordem do catálogo: fábrica e depois empresa.
    pub fn todos(&self) -> Vec<&Perfil> {
        self.fabrica.iter().chain(self.empresa.iter()).collect()
    }

    pub fn nomes(&self) -> Vec<String> {
        self.todos()
            .into_iter()
            .map(|p| p.identificacao.nome.clone())
            .collect()
    }

    /// Procura pelo nome (sem distinguir maiúsculas nem espaços nas pontas).
    pub fn buscar(&self, nome: &str) -> Option<&Perfil> {
        let k = chave(nome);
        self.todos()
            .into_iter()
            .find(|p| chave(&p.identificacao.nome) == k)
    }

    pub fn e_de_fabrica(&self, nome: &str) -> bool {
        let k = chave(nome);
        self.fabrica
            .iter()
            .any(|p| chave(&p.identificacao.nome) == k)
    }

    fn ordenar(&mut self) {
        self.empresa.sort_by(|a, b| {
            (chave(&a.identificacao.nome), &a.identificacao.nome)
                .cmp(&(chave(&b.identificacao.nome), &b.identificacao.nome))
        });
    }

    fn indice_da_empresa(&self, nome: &str) -> Option<usize> {
        let k = chave(nome);
        self.empresa
            .iter()
            .position(|p| chave(&p.identificacao.nome) == k)
    }

    /// Copia o perfil `nome_origem` (de fábrica ou da empresa) com outro nome, na empresa. A cópia
    /// ainda não está em disco: chame [`gravar_em`](Self::gravar_em).
    pub fn duplicar(&mut self, nome_origem: &str, nome_novo: &str) -> Result<Perfil, ErroCatalogo> {
        let mut copia = self
            .buscar(nome_origem)
            .cloned()
            .ok_or_else(|| ErroCatalogo::Inexistente(nome_origem.to_owned()))?;
        copia.identificacao.nome = nome_novo.to_owned();
        // A cópia costuma ser para outra central: a marca de teste é da lista original, não dela.
        copia.situacao_do_teste = None;
        self.salvar_novo(copia)
    }

    fn conferir(perfil: &Perfil) -> Result<String, ErroCatalogo> {
        let nome = perfil.identificacao.nome.trim().to_owned();
        if nome.is_empty() {
            return Err(ErroCatalogo::NomeVazio);
        }
        let erros = perfil.validar();
        if !erros.is_empty() {
            return Err(ErroCatalogo::Invalido(erros));
        }
        Ok(nome)
    }

    /// Só inclui perfil novo: o nome não pode existir.
    fn salvar_novo(&mut self, mut perfil: Perfil) -> Result<Perfil, ErroCatalogo> {
        let nome = Self::conferir(&perfil)?;
        if self.buscar(&nome).is_some() {
            return Err(ErroCatalogo::NomeJaExiste(nome));
        }
        perfil.identificacao.nome = nome;
        perfil.versao_formato = perfil.versao_necessaria();
        self.empresa.push(perfil.clone());
        self.pendente = true;
        self.ordenar();
        Ok(perfil)
    }

    /// Grava o perfil na empresa: cria, ou substitui o da empresa que tem o mesmo nome. Perfil
    /// de fábrica não pode ser sobrescrito. Valida antes. Devolve o perfil como ficou (nome sem
    /// espaços nas pontas).
    pub fn salvar(&mut self, perfil: Perfil) -> Result<Perfil, ErroCatalogo> {
        let nome = Self::conferir(&perfil)?;
        if self.e_de_fabrica(&nome) {
            return Err(ErroCatalogo::DeFabrica(nome));
        }
        match self.indice_da_empresa(&nome) {
            Some(i) => {
                let mut perfil = perfil;
                perfil.identificacao.nome = nome;
                tira_marca_se_mudou_a_lista(&mut perfil, &self.empresa[i]);
                perfil.versao_formato = perfil.versao_necessaria();
                self.empresa[i] = perfil.clone();
                self.pendente = true;
                self.ordenar();
                Ok(perfil)
            }
            None => self.salvar_novo(perfil),
        }
    }

    /// Inclui o perfil na empresa (ou substitui o de mesmo nome) e grava só o arquivo dele, tudo ou
    /// nada: a única mudança no disco é a troca do arquivo pronto pelo nome definitivo, e o catálogo só
    /// muda depois dela. Uma falha em qualquer ponto deixa os dois como estavam (menos a mudança pendente,
    /// abaixo). Um arquivo da pasta que não é deste perfil nunca é sobrescrito.
    ///
    /// Se a memória tem mudança que não chegou ao disco (uma gravação anterior falhou), o arquivo deste nome
    /// pode ser a única cópia de um perfil renomeado. Por isso, o catálogo inteiro é gravado antes, com
    /// [`gravar_em`](Self::gravar_em); se isso falhar, o perfil não entra.
    /// Essa gravação não se desfaz: se o perfil falhar depois dela, a mudança que estava pendente já pode ter
    /// ido para o disco.
    pub fn incluir_e_gravar(
        &mut self,
        perfil: Perfil,
        pasta: &Path,
    ) -> Result<Perfil, ErroCatalogo> {
        let disco = |e: io::Error| ErroCatalogo::Disco(e.to_string());
        // Numa cópia: um perfil recusado não chega ao disco, e o catálogo só muda no fim.
        let perfil = self.clone().salvar(perfil)?;
        if self.pendente {
            self.gravar_em(pasta)?;
        }
        fs::create_dir_all(pasta).map_err(disco)?;
        let k = chave(&perfil.identificacao.nome);
        let arquivo = match self.arquivos.get(&k) {
            Some(ja_tem) => ja_tem.clone(),
            None => Self::arquivo_livre(pasta, &perfil.identificacao.nome).map_err(disco)?,
        };
        Self::gravar_arquivo(pasta, &arquivo, &perfil).map_err(disco)?;
        let perfil = self.salvar(perfil)?;
        self.arquivos.insert(k, arquivo);
        self.pendente = false;
        Ok(perfil)
    }

    /// Escreve o perfil num temporário, força o disco e renomeia. Com erro, o arquivo que estava no lugar
    /// continua lá.
    fn gravar_arquivo(pasta: &Path, arquivo: &str, perfil: &Perfil) -> io::Result<()> {
        let temporario = pasta.join(format!("{arquivo}.tmp"));
        let escrever = || -> io::Result<()> {
            let mut f = fs::File::create(&temporario)?;
            f.write_all(perfil.para_json().as_bytes())?;
            f.sync_all()?;
            drop(f);
            fs::rename(&temporario, pasta.join(arquivo))
        };
        escrever().inspect_err(|_| {
            let _ = fs::remove_file(&temporario);
        })
    }

    /// O primeiro `<nome saneado>.json`, `-2`, `-3`... que não existe na pasta, sem distinguir
    /// maiúsculas (no Windows `A.json` e `a.json` são o mesmo arquivo).
    fn arquivo_livre(pasta: &Path, nome: &str) -> io::Result<String> {
        let mut ocupados: BTreeSet<String> = BTreeSet::new();
        for entrada in fs::read_dir(pasta)? {
            ocupados.insert(entrada?.file_name().to_string_lossy().to_lowercase());
        }
        let base = sanear_nome(nome);
        let mut n = 1u32;
        loop {
            let candidato = if n == 1 {
                format!("{base}.json")
            } else {
                format!("{base}-{n}.json")
            };
            if !ocupados.contains(&candidato.to_lowercase()) {
                return Ok(candidato);
            }
            n += 1;
        }
    }

    /// Como [`salvar`](Self::salvar), mas para quem editou o perfil `nome_anterior` e pode ter
    /// mudado o nome: o perfil antigo sai e o novo entra. Se o nome novo já é de outro perfil,
    /// nada muda.
    pub fn substituir(
        &mut self,
        nome_anterior: &str,
        perfil: Perfil,
    ) -> Result<Perfil, ErroCatalogo> {
        if self.e_de_fabrica(nome_anterior) {
            return Err(ErroCatalogo::DeFabrica(nome_anterior.to_owned()));
        }
        let Some(antigo) = self.indice_da_empresa(nome_anterior) else {
            return Err(ErroCatalogo::Inexistente(nome_anterior.to_owned()));
        };
        let nome = Self::conferir(&perfil)?;
        if chave(&nome) != chave(nome_anterior) && self.buscar(&nome).is_some() {
            return Err(ErroCatalogo::NomeJaExiste(nome));
        }
        let mut perfil = perfil;
        perfil.identificacao.nome = nome;
        tira_marca_se_mudou_a_lista(&mut perfil, &self.empresa[antigo]);
        perfil.versao_formato = perfil.versao_necessaria();
        self.empresa[antigo] = perfil.clone();
        self.pendente = true;
        self.ordenar();
        Ok(perfil)
    }

    /// Tira um perfil da empresa (o arquivo some em [`gravar_em`](Self::gravar_em)).
    pub fn remover(&mut self, nome: &str) -> Result<(), ErroCatalogo> {
        if self.e_de_fabrica(nome) {
            return Err(ErroCatalogo::DeFabrica(nome.to_owned()));
        }
        match self.indice_da_empresa(nome) {
            Some(i) => {
                self.empresa.remove(i);
                self.pendente = true;
                Ok(())
            }
            None => Err(ErroCatalogo::Inexistente(nome.to_owned())),
        }
    }

    /// Lê os perfis da empresa da pasta (um `.json` por perfil). Pasta inexistente = catálogo só
    /// com os de fábrica. Nunca falha: o que não presta vai para [`problemas`](Self::problemas).
    pub fn carregar_de(pasta: &Path) -> Self {
        let mut c = Self::novo();
        let entradas = match fs::read_dir(pasta) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return c,
            Err(e) => {
                c.problemas.push(ProblemaDePerfil {
                    arquivo: pasta.display().to_string(),
                    mensagem: format!("não foi possível ler a pasta de perfis: {e}"),
                });
                return c;
            }
        };
        let mut nomes: Vec<String> = entradas
            .filter_map(Result::ok)
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| eh_json(n))
            .collect();
        nomes.sort();
        // Perfil com nome de fábrica: só depois do laço recebe outro nome, para não tomar o de um
        // perfil da empresa que ainda não foi lido.
        let mut de_fabrica: Vec<(String, Perfil)> = Vec::new();
        for arquivo in nomes {
            match Self::ler_perfil(&pasta.join(&arquivo)) {
                Ok(perfil) => {
                    if c.e_de_fabrica(&perfil.identificacao.nome) {
                        de_fabrica.push((arquivo, perfil));
                        continue;
                    }
                    let k = chave(&perfil.identificacao.nome);
                    if c.buscar(&perfil.identificacao.nome).is_some() {
                        c.problemas.push(ProblemaDePerfil {
                            arquivo,
                            mensagem: format!(
                                "já existe um perfil chamado \"{}\"",
                                perfil.identificacao.nome
                            ),
                        });
                    } else {
                        c.arquivos.insert(k, arquivo);
                        c.empresa.push(perfil);
                    }
                }
                Err(mensagem) => c.problemas.push(ProblemaDePerfil { arquivo, mensagem }),
            }
        }
        for (arquivo, perfil) in de_fabrica {
            c.entrar_com_outro_nome(arquivo, perfil);
        }
        c.ordenar();
        c
    }

    /// Põe na empresa um perfil lido do disco cujo nome é de fábrica: o nome vira `<nome> (da empresa)`
    /// (ou `2`, `3`... se esse também estiver tomado). O arquivo continua o mesmo até a próxima gravação.
    fn entrar_com_outro_nome(&mut self, arquivo: String, mut perfil: Perfil) {
        let original = perfil.identificacao.nome.clone();
        let mut novo = format!("{original} (da empresa)");
        let mut n = 2u32;
        while self.buscar(&novo).is_some() {
            novo = format!("{original} (da empresa {n})");
            n += 1;
        }
        self.avisos.push(format!(
            "O seu perfil \"{original}\" passou a se chamar \"{novo}\", porque o programa já traz um perfil de fábrica com esse nome. Nada mais mudou nele."
        ));
        perfil.identificacao.nome = novo.clone();
        self.arquivos.insert(chave(&novo), arquivo);
        self.empresa.push(perfil);
        self.pendente = true;
    }

    fn ler_perfil(caminho: &Path) -> Result<Perfil, String> {
        let texto =
            fs::read_to_string(caminho).map_err(|e| format!("não foi possível ler: {e}"))?;
        let mut perfil = Perfil::de_json(&texto)?;
        let nome = perfil.identificacao.nome.trim().to_owned();
        if nome.is_empty() {
            return Err("o perfil não tem nome".to_owned());
        }
        perfil.identificacao.nome = nome;
        let erros = perfil.validar();
        if let Some(primeiro) = erros.first() {
            return Err(format!(
                "perfil inválido ({} problema(s)); primeiro: {primeiro}",
                erros.len()
            ));
        }
        Ok(perfil)
    }

    /// Grava os perfis da empresa na pasta, um `<nome saneado>.json` cada, de forma atômica por
    /// arquivo (temporário + renomear). Apaga os arquivos de perfis que saíram do catálogo
    /// (removidos ou renomeados). Nome de arquivo repetido ou igual ao de um arquivo com
    /// problema ganha `-2`, `-3`...
    pub fn gravar_em(&mut self, pasta: &Path) -> Result<(), ErroCatalogo> {
        let disco = |e: io::Error| ErroCatalogo::Disco(e.to_string());
        self.pendente = true;
        fs::create_dir_all(pasta).map_err(disco)?;
        let mut usados: BTreeSet<String> = self
            .problemas
            .iter()
            .map(|p| p.arquivo.to_lowercase())
            .collect();
        let mut novos: BTreeMap<String, String> = BTreeMap::new();
        for perfil in &self.empresa {
            let base = sanear_nome(&perfil.identificacao.nome);
            let mut n = 1u32;
            let arquivo = loop {
                let candidato = if n == 1 {
                    format!("{base}.json")
                } else {
                    format!("{base}-{n}.json")
                };
                if usados.insert(candidato.to_lowercase()) {
                    break candidato;
                }
                n += 1;
            };
            // Renomeado só na caixa ("Serraria" -> "serraria"): leva o arquivo antigo para o
            // nome novo antes de gravar. Em sistema que diferencia maiúsculas o antigo seria
            // outro arquivo e a versão velha reapareceria ao reabrir; em sistema que não
            // diferencia, é o mesmo arquivo e nada pode apagá-lo depois.
            if let Some(antigo) = self.arquivos.get(&chave(&perfil.identificacao.nome))
                && *antigo != arquivo
                && antigo.to_lowercase() == arquivo.to_lowercase()
            {
                match fs::rename(pasta.join(antigo), pasta.join(&arquivo)) {
                    Ok(()) => {
                        self.escritos.insert(arquivo.clone());
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(disco(e)),
                }
            }
            Self::gravar_arquivo(pasta, &arquivo, perfil).map_err(disco)?;
            self.escritos.insert(arquivo.clone());
            novos.insert(chave(&perfil.identificacao.nome), arquivo);
        }
        // Compara sem caixa de propósito: onde o sistema não diferencia maiúsculas, `A.json` e
        // `a.json` são o mesmo arquivo, e apagar um apagaria o que acabou de ser gravado.
        let mantidos: BTreeSet<String> = novos.values().map(|a| a.to_lowercase()).collect();
        for antigo in self.arquivos.values().chain(&self.escritos) {
            if !mantidos.contains(&antigo.to_lowercase()) {
                match fs::remove_file(pasta.join(antigo)) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(disco(e)),
                }
            }
        }
        self.arquivos = novos;
        self.escritos.clear();
        self.pendente = false;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_de_teste(nome: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-perfis-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn nome_de_fabrica() -> String {
        perfis_de_fabrica()[0].identificacao.nome.clone()
    }

    #[test]
    fn comeca_so_com_os_de_fabrica() {
        let c = CatalogoDePerfis::novo();
        assert_eq!(c.fabrica().len(), 6);
        assert!(c.empresa().is_empty());
        assert_eq!(c.nomes()[0], nome_de_fabrica());
        assert!(c.e_de_fabrica(&nome_de_fabrica().to_uppercase()));
    }

    #[test]
    fn duplicar_cria_copia_na_empresa() {
        let mut c = CatalogoDePerfis::novo();
        let copia = c
            .duplicar(&nome_de_fabrica(), "  Meu fornecedor ")
            .expect("duplica");
        assert_eq!(copia.identificacao.nome, "Meu fornecedor");
        assert_eq!(c.empresa().len(), 1);
        assert!(!c.e_de_fabrica("Meu fornecedor"));
        // A cópia é igual ao original, fora o nome.
        let mut igual = c.fabrica()[0].clone();
        igual.identificacao.nome = "Meu fornecedor".into();
        assert_eq!(c.empresa()[0], igual);
        // Nome repetido (também sem distinguir maiúsculas), vazio e origem inexistente.
        assert_eq!(
            c.duplicar(&nome_de_fabrica(), "meu FORNECEDOR"),
            Err(ErroCatalogo::NomeJaExiste("meu FORNECEDOR".into()))
        );
        assert!(matches!(
            c.duplicar(&nome_de_fabrica(), &nome_de_fabrica()),
            Err(ErroCatalogo::NomeJaExiste(_))
        ));
        assert_eq!(
            c.duplicar(&nome_de_fabrica(), "   "),
            Err(ErroCatalogo::NomeVazio)
        );
        assert!(matches!(
            c.duplicar("não existe", "X"),
            Err(ErroCatalogo::Inexistente(_))
        ));
        // Dá para duplicar um da empresa.
        c.duplicar("Meu fornecedor", "Outro")
            .expect("duplica da empresa");
        assert_eq!(c.empresa().len(), 2);
    }

    #[test]
    fn salvar_valida_e_nao_sobrescreve_fabrica() {
        let mut c = CatalogoDePerfis::novo();
        let mut p = perfis_de_fabrica().remove(0);
        // De fábrica: recusa, mesmo com outra caixa.
        assert!(matches!(
            c.salvar(p.clone()),
            Err(ErroCatalogo::DeFabrica(_))
        ));
        p.identificacao.nome = nome_de_fabrica().to_uppercase();
        assert!(matches!(
            c.salvar(p.clone()),
            Err(ErroCatalogo::DeFabrica(_))
        ));
        // Inválido.
        p.identificacao.nome = "Novo".into();
        p.lista.colunas.clear();
        assert!(matches!(
            c.salvar(p.clone()),
            Err(ErroCatalogo::Invalido(_))
        ));
        assert!(c.empresa().is_empty());
        // Bom: cria, e salvar de novo substitui (não duplica).
        p = perfis_de_fabrica().remove(0);
        p.identificacao.nome = "Novo".into();
        c.salvar(p.clone()).expect("cria");
        p.plano.espessura_serra = crate::perfil::ConfigPlano::default().espessura_serra;
        p.medidas.casas_decimais = 0;
        c.salvar(p.clone()).expect("substitui");
        assert_eq!(c.empresa().len(), 1);
        assert_eq!(c.empresa()[0].medidas.casas_decimais, 0);
        p.identificacao.nome = " ".into();
        assert_eq!(c.salvar(p), Err(ErroCatalogo::NomeVazio));
    }

    #[test]
    fn substituir_renomeia_sem_colidir() {
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "A").expect("a");
        c.duplicar(&nome_de_fabrica(), "B").expect("b");
        let mut a = c.buscar("a").expect("a").clone();
        a.identificacao.nome = "B".into();
        assert!(matches!(
            c.substituir("A", a.clone()),
            Err(ErroCatalogo::NomeJaExiste(_))
        ));
        a.identificacao.nome = "C".into();
        c.substituir("A", a).expect("renomeia");
        assert_eq!(
            c.nomes()[6..],
            ["B".to_owned(), "C".to_owned()],
            "ordem por nome"
        );
        assert!(c.buscar("A").is_none());
        assert!(matches!(
            c.substituir(&nome_de_fabrica(), c.fabrica()[0].clone()),
            Err(ErroCatalogo::DeFabrica(_))
        ));
        assert!(matches!(
            c.substituir("Z", c.fabrica()[0].clone()),
            Err(ErroCatalogo::Inexistente(_))
        ));
    }

    #[test]
    fn remover_so_da_empresa() {
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "A").expect("a");
        assert!(matches!(
            c.remover(&nome_de_fabrica()),
            Err(ErroCatalogo::DeFabrica(_))
        ));
        assert!(matches!(c.remover("Z"), Err(ErroCatalogo::Inexistente(_))));
        c.remover("a").expect("remove");
        assert!(c.empresa().is_empty());
    }

    #[test]
    fn ordem_e_deterministica() {
        let mut c = CatalogoDePerfis::novo();
        for n in ["zeta", "Beta", "alfa", "Álamo"] {
            c.duplicar(&nome_de_fabrica(), n).expect("dup");
        }
        let nomes: Vec<&str> = c
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        assert_eq!(nomes, ["alfa", "Beta", "zeta", "Álamo"]);
        assert_eq!(c.nomes()[..3], CatalogoDePerfis::novo().nomes()[..3]);
    }

    #[test]
    fn cadastro_da_maquina_sobrevive_a_copia_edicao_e_disco() {
        use crate::testes_comuns::cadastro_de_maquina;
        let pasta = pasta_de_teste("maquina");
        let mut c = CatalogoDePerfis::novo();
        // Edição: o editor clona o perfil, muda o que for preciso e salva com o mesmo nome.
        let mut editado = c
            .duplicar(&nome_de_fabrica(), "Serraria CNC")
            .expect("duplica");
        assert!(editado.maquina.is_none());
        editado.maquina = Some(cadastro_de_maquina());
        editado.identificacao.saidas.dxf = true;
        c.salvar(editado).expect("salva a edição");
        let buscado = c.buscar("Serraria CNC").expect("existe");
        assert_eq!(buscado.maquina, Some(cadastro_de_maquina()));
        // Duplicar um perfil que já tem cadastro leva o cadastro junto.
        c.duplicar("Serraria CNC", "Copia CNC").expect("copia");
        assert_eq!(
            c.buscar("Copia CNC").and_then(|p| p.maquina.clone()),
            Some(cadastro_de_maquina())
        );
        // Gravar e ler de volta não perde o cadastro.
        c.gravar_em(&pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        assert_eq!(lido, c);
        assert_eq!(
            lido.buscar("Serraria CNC").and_then(|p| p.maquina.clone()),
            Some(cadastro_de_maquina())
        );
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn gravar_e_carregar_fazem_ida_e_volta() {
        let pasta = pasta_de_teste("ida-volta");
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "Serraria: Silva/Lima")
            .expect("a");
        c.duplicar(&nome_de_fabrica(), "Outra").expect("b");
        c.gravar_em(&pasta).expect("grava");
        let mut arquivos: Vec<String> = fs::read_dir(&pasta)
            .expect("lê")
            .map(|e| e.expect("e").file_name().into_string().expect("nome"))
            .collect();
        arquivos.sort();
        assert_eq!(arquivos, ["Outra.json", "Serraria_ Silva_Lima.json"]);
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        assert_eq!(lido.empresa(), c.empresa());
        assert_eq!(lido, c);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn remover_e_renomear_apagam_o_arquivo_antigo() {
        let pasta = pasta_de_teste("apaga");
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "A").expect("a");
        c.duplicar(&nome_de_fabrica(), "B").expect("b");
        c.gravar_em(&pasta).expect("grava");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        c.remover("A").expect("remove");
        let mut b = c.buscar("B").expect("b").clone();
        b.identificacao.nome = "B2".into();
        c.substituir("B", b).expect("renomeia");
        c.gravar_em(&pasta).expect("regrava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.nomes()[6..], ["B2".to_owned()]);
        assert!(!pasta.join("A.json").exists());
        assert!(!pasta.join("B.json").exists());
        assert!(pasta.join("B2.json").exists());
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn renomear_so_a_caixa_nao_perde_a_edicao() {
        let pasta = pasta_de_teste("caixa");
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "Serraria").expect("cria");
        c.gravar_em(&pasta).expect("grava");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        let mut p = c.buscar("Serraria").expect("perfil").clone();
        p.identificacao.nome = "serraria".into();
        p.lista.agrupar_iguais = !p.lista.agrupar_iguais;
        let agrupar = p.lista.agrupar_iguais;
        c.substituir("Serraria", p).expect("renomeia");
        c.gravar_em(&pasta).expect("regrava");
        let arquivos: Vec<String> = fs::read_dir(&pasta)
            .expect("pasta")
            .map(|e| {
                e.expect("entrada")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(arquivos, ["serraria.json".to_owned()], "{arquivos:?}");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        let p = lido.buscar("serraria").expect("perfil");
        assert_eq!(p.identificacao.nome, "serraria");
        assert_eq!(p.lista.agrupar_iguais, agrupar);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_invalido_e_ignorado_e_listado() {
        let pasta = pasta_de_teste("invalido");
        fs::create_dir_all(&pasta).expect("pasta");
        let mut bom = perfis_de_fabrica().remove(0);
        bom.identificacao.nome = "Bom".into();
        fs::write(pasta.join("bom.json"), bom.para_json()).expect("bom");
        fs::write(pasta.join("quebrado.json"), "{ não é json").expect("q");
        // Perfil que não passa na validação.
        let mut ruim = bom.clone();
        ruim.identificacao.nome = "Ruim".into();
        ruim.lista.colunas.clear();
        fs::write(pasta.join("ruim.json"), ruim.para_json()).expect("r");
        // Nome igual ao de fábrica (entra com outro nome, com aviso) e nome repetido (problema).
        let mut fab = bom.clone();
        fab.identificacao.nome = nome_de_fabrica();
        fs::write(pasta.join("fab.json"), fab.para_json()).expect("f");
        fs::write(pasta.join("bom2.json"), bom.para_json()).expect("b2");
        fs::write(pasta.join("leia-me.txt"), "ignorado").expect("txt");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        let nomes: Vec<&str> = c
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        assert_eq!(nomes, ["Bom", "Lista OpenCutList (da empresa)"]);
        let arquivos: Vec<&str> = c.problemas().iter().map(|p| p.arquivo.as_str()).collect();
        assert_eq!(arquivos, ["bom2.json", "quebrado.json", "ruim.json"]);
        assert!(c.problemas().iter().all(|p| !p.mensagem.is_empty()));
        // Gravar não toca nos arquivos com problema nem sobrescreve o nome deles.
        c.duplicar("Bom", "quebrado").expect("dup");
        c.gravar_em(&pasta).expect("grava");
        assert_eq!(
            fs::read_to_string(pasta.join("quebrado.json")).expect("q"),
            "{ não é json"
        );
        assert!(pasta.join("quebrado-2.json").exists());
        assert!(pasta.join("ruim.json").exists());
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn perfil_com_nome_de_fabrica_entra_com_outro_nome_e_aviso() {
        let pasta = pasta_de_teste("nome-de-fabrica");
        fs::create_dir_all(&pasta).expect("pasta");
        let texto = da_empresa(" cortecloud ", 3).para_json();
        fs::write(pasta.join("Cortecloud.json"), &texto).expect("escreve");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        assert!(c.problemas().is_empty(), "{:?}", c.problemas());
        let nomes: Vec<&str> = c
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        assert_eq!(nomes, ["cortecloud (da empresa)"]);
        assert_eq!(c.empresa()[0].medidas.casas_decimais, 3);
        assert_eq!(
            c.avisos(),
            [
                "O seu perfil \"cortecloud\" passou a se chamar \"cortecloud (da empresa)\", porque o programa já traz um perfil de fábrica com esse nome. Nada mais mudou nele."
                    .to_owned()
            ]
        );
        // Carregar não mexe no disco: o arquivo continua igual.
        assert_eq!(arquivos_da(&pasta), ["Cortecloud.json"]);
        assert_eq!(
            fs::read_to_string(pasta.join("Cortecloud.json")).expect("lê"),
            texto
        );
        // Gravar troca o arquivo pelo nome novo; recarregar não dá aviso e o conteúdo é o mesmo.
        c.gravar_em(&pasta).expect("grava");
        assert_eq!(arquivos_da(&pasta), ["cortecloud (da empresa).json"]);
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        assert!(lido.avisos().is_empty());
        assert_eq!(lido.empresa(), c.empresa());
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn renomear_nao_toma_o_nome_de_outro_perfil() {
        let pasta = pasta_de_teste("nome-tomado");
        fs::create_dir_all(&pasta).expect("pasta");
        fs::write(
            pasta.join("a.json"),
            da_empresa("Cortecloud", 1).para_json(),
        )
        .expect("a");
        fs::write(
            pasta.join("z.json"),
            da_empresa("Cortecloud (da empresa)", 2).para_json(),
        )
        .expect("z");
        let c = CatalogoDePerfis::carregar_de(&pasta);
        assert!(c.problemas().is_empty(), "{:?}", c.problemas());
        let nomes: Vec<&str> = c
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        // O espaço vem antes do parêntese, então "2)" sai antes de ")".
        assert_eq!(
            nomes,
            ["Cortecloud (da empresa 2)", "Cortecloud (da empresa)"]
        );
        assert_eq!(
            c.buscar("Cortecloud (da empresa 2)")
                .expect("a")
                .medidas
                .casas_decimais,
            1
        );
        assert_eq!(
            c.buscar("Cortecloud (da empresa)")
                .expect("z")
                .medidas
                .casas_decimais,
            2
        );
        assert_eq!(c.avisos().len(), 1);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn renomeado_sobrevive_a_incluir_e_gravar() {
        let pasta = pasta_de_teste("renomeado-incluir");
        fs::create_dir_all(&pasta).expect("pasta");
        fs::write(
            pasta.join("Cortecloud.json"),
            da_empresa("Cortecloud", 3).para_json(),
        )
        .expect("escreve");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        c.incluir_e_gravar(da_empresa("Outro", 1), &pasta)
            .expect("inclui");
        // Gravar não apaga o aviso.
        assert_eq!(c.avisos().len(), 1);
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        let nomes: Vec<&str> = lido
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        assert_eq!(nomes, ["Cortecloud (da empresa)", "Outro"]);
        assert_eq!(lido.empresa()[0].medidas.casas_decimais, 3);
        assert_eq!(lido.empresa(), c.empresa());
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn dois_arquivos_com_o_mesmo_nome_de_fabrica_entram_os_dois() {
        let pasta = pasta_de_teste("mesmo-nome-de-fabrica");
        fs::create_dir_all(&pasta).expect("pasta");
        fs::write(
            pasta.join("a.json"),
            da_empresa("Cortecloud", 1).para_json(),
        )
        .expect("a");
        fs::write(
            pasta.join("b.json"),
            da_empresa("Cortecloud", 3).para_json(),
        )
        .expect("b");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        assert!(c.problemas().is_empty(), "{:?}", c.problemas());
        let nomes: Vec<&str> = c
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        // O espaço vem antes do parêntese, então "2)" sai antes de ")".
        assert_eq!(
            nomes,
            ["Cortecloud (da empresa 2)", "Cortecloud (da empresa)"]
        );
        assert_eq!(
            c.buscar("Cortecloud (da empresa)")
                .expect("a")
                .medidas
                .casas_decimais,
            1
        );
        assert_eq!(
            c.buscar("Cortecloud (da empresa 2)")
                .expect("b")
                .medidas
                .casas_decimais,
            3
        );
        // Um aviso por arquivo, na ordem dos arquivos.
        assert_eq!(c.avisos().len(), 2);
        assert!(
            c.avisos()[0].contains("\"Cortecloud (da empresa)\""),
            "{:?}",
            c.avisos()
        );
        assert!(
            c.avisos()[1].contains("\"Cortecloud (da empresa 2)\""),
            "{:?}",
            c.avisos()
        );
        c.gravar_em(&pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        assert!(lido.avisos().is_empty());
        assert_eq!(lido.empresa(), c.empresa());
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn renomeado_que_nao_grava_continua_no_arquivo_antigo() {
        let pasta = pasta_de_teste("nome-de-fabrica-sem-disco");
        fs::create_dir_all(&pasta).expect("pasta");
        let texto = da_empresa("Cortecloud", 3).para_json();
        fs::write(pasta.join("Cortecloud.json"), &texto).expect("escreve");
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        // O temporário do nome novo não pode ser escrito: a gravação falha.
        let no_lugar = pasta.join("Cortecloud (da empresa).json.tmp");
        fs::create_dir(&no_lugar).expect("no lugar do temporário");
        assert!(c.gravar_em(&pasta).is_err());
        assert_eq!(
            fs::read_to_string(pasta.join("Cortecloud.json")).expect("lê"),
            texto
        );
        // Recarregando, o perfil volta com o nome novo e o aviso.
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.avisos().len(), 1);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        // Tirado o obstáculo, a gravação leva só o arquivo com o nome novo, com as 3 casas.
        fs::remove_dir(&no_lugar).expect("o disco volta");
        c.gravar_em(&pasta).expect("grava");
        assert_eq!(arquivos_da(&pasta), ["Cortecloud (da empresa).json"]);
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa()[0].medidas.casas_decimais, 3);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn cadastro_com_chave_errada_fica_de_fora_sem_apagar_o_arquivo() {
        use crate::testes_comuns::cadastro_de_maquina;
        let pasta = pasta_de_teste("chave-errada");
        fs::create_dir_all(&pasta).expect("pasta");
        let mut bom = perfis_de_fabrica().remove(0);
        bom.identificacao.nome = "Bom".into();
        fs::write(pasta.join("bom.json"), bom.para_json()).expect("bom");
        // `uso` no lugar de `usos`: o perfil inteiro sai, os outros não.
        let mut com_erro = bom.clone();
        com_erro.identificacao.nome = "Com erro".into();
        com_erro.maquina = Some(cadastro_de_maquina());
        let json = com_erro.para_json().replace("\"usos\"", "\"uso\"");
        assert!(json.contains("\"uso\""), "o cadastro de teste tem usos");
        fs::write(pasta.join("com-erro.json"), &json).expect("escreve");

        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        let nomes: Vec<&str> = c
            .empresa()
            .iter()
            .map(|p| p.identificacao.nome.as_str())
            .collect();
        assert_eq!(nomes, ["Bom"]);
        assert_eq!(c.problemas().len(), 1, "{:?}", c.problemas());
        assert_eq!(c.problemas()[0].arquivo, "com-erro.json");
        assert!(
            c.problemas()[0].mensagem.contains("`uso`"),
            "{:?}",
            c.problemas()
        );
        // Gravar o catálogo não toca no arquivo com problema, e ele continua lá do mesmo jeito.
        c.gravar_em(&pasta).expect("grava");
        assert_eq!(
            fs::read_to_string(pasta.join("com-erro.json")).expect("arquivo"),
            json
        );
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn pasta_inexistente_da_catalogo_de_fabrica() {
        let pasta = pasta_de_teste("nao-existe");
        let c = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(c, CatalogoDePerfis::novo());
    }

    #[test]
    fn nomes_que_saneiam_igual_nao_se_sobrescrevem() {
        let pasta = pasta_de_teste("saneia");
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "a/b").expect("1");
        c.duplicar(&nome_de_fabrica(), "a_b").expect("2");
        c.gravar_em(&pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa().len(), 2);
        assert!(lido.problemas().is_empty());
        // Regravar não deixa sobra.
        let mut lido = lido;
        lido.gravar_em(&pasta).expect("regrava");
        assert_eq!(fs::read_dir(&pasta).expect("lê").count(), 2);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn gravar_nao_deixa_temporario() {
        let pasta = pasta_de_teste("tmp");
        let mut c = CatalogoDePerfis::novo();
        c.duplicar(&nome_de_fabrica(), "A").expect("a");
        c.gravar_em(&pasta).expect("grava");
        assert!(fs::read_dir(&pasta).expect("lê").all(|e| {
            !e.expect("e")
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp")
        }));
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn incluir_e_gravar_e_tudo_ou_nada() {
        let pasta = pasta_de_teste("incluir");
        let mut c = CatalogoDePerfis::novo();
        let perfil = |nome: &str| {
            let mut p = perfis_de_fabrica().remove(0);
            p.identificacao.nome = nome.to_owned();
            p
        };
        // A pasta não pode ser criada (há um arquivo no lugar): catálogo como estava.
        fs::create_dir_all(&pasta).expect("pasta");
        let no_lugar = pasta.join("arquivo");
        fs::write(&no_lugar, "x").expect("arquivo");
        let antes = c.clone();
        assert!(matches!(
            c.incluir_e_gravar(perfil("Router"), &no_lugar),
            Err(ErroCatalogo::Disco(_))
        ));
        assert_eq!(c, antes);
        // O temporário não pode ser escrito: nem catálogo nem perfil na pasta.
        fs::create_dir(pasta.join("Router.json.tmp")).expect("no lugar do temporário");
        assert!(c.incluir_e_gravar(perfil("Router"), &pasta).is_err());
        assert_eq!(c, antes);
        assert!(!pasta.join("Router.json").exists());
        fs::remove_dir(pasta.join("Router.json.tmp")).expect("tira");
        // Um arquivo de outro perfil (ilegível) com o mesmo nome não é sobrescrito.
        fs::write(pasta.join("ROUTER.json"), "estragado").expect("arquivo");
        c.incluir_e_gravar(perfil("Router"), &pasta).expect("grava");
        assert_eq!(
            fs::read_to_string(pasta.join("ROUTER.json")).expect("lê"),
            "estragado"
        );
        assert!(pasta.join("Router-2.json").exists());
        // De novo, com o mesmo nome: troca o arquivo dele, sem criar outro.
        let mut outro = perfil("router");
        outro.medidas.casas_decimais = 2;
        c.incluir_e_gravar(outro.clone(), &pasta).expect("troca");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa(), [outro]);
        assert_eq!(lido.problemas().len(), 1);
        // Falha na troca: o arquivo e o catálogo continuam com o perfil de antes.
        let antes = c.clone();
        fs::create_dir(pasta.join("Router-2.json.tmp")).expect("no lugar do temporário");
        assert!(c.incluir_e_gravar(perfil("Router"), &pasta).is_err());
        assert_eq!(c, antes);
        assert_eq!(
            CatalogoDePerfis::carregar_de(&pasta).empresa(),
            lido.empresa()
        );
        // De fábrica e inválido: recusados antes de tocar no disco.
        assert!(matches!(
            c.incluir_e_gravar(perfis_de_fabrica().remove(3), &pasta),
            Err(ErroCatalogo::DeFabrica(_))
        ));
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn removido_que_nao_saiu_do_disco_nao_volta_depois_de_incluir() {
        let pasta = pasta_de_teste("incluir-removido");
        let mut c = CatalogoDePerfis::novo();
        let mut p = perfis_de_fabrica().remove(0);
        p.identificacao.nome = "Router".to_owned();
        c.incluir_e_gravar(p.clone(), &pasta).expect("grava");
        c.remover("Router").expect("remove só na memória");
        p.medidas.casas_decimais = 2;
        c.incluir_e_gravar(p.clone(), &pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa(), [p]);
        assert!(lido.problemas().is_empty());
        let _ = fs::remove_dir_all(&pasta);
    }

    /// Renomeia "Router" para `novo_nome` com o disco falhando: o perfil fica só na memória, e o conteúdo
    /// dele, só no arquivo do nome antigo.
    fn router_renomeado_sem_disco(pasta: &Path, novo_nome: &str) -> (CatalogoDePerfis, Perfil) {
        let mut c = CatalogoDePerfis::carregar_de(pasta);
        let mut p = perfis_de_fabrica().remove(0);
        p.identificacao.nome = "Router".to_owned();
        p.medidas.casas_decimais = 3;
        c.salvar(p.clone()).expect("cria");
        c.gravar_em(pasta).expect("grava");
        let no_lugar = pasta.join(format!("{novo_nome}.json.tmp"));
        fs::create_dir(&no_lugar).expect("no lugar do temporário");
        p.identificacao.nome = novo_nome.to_owned();
        c.substituir("Router", p.clone()).expect("renomeia");
        assert!(c.gravar_em(pasta).is_err());
        fs::remove_dir(&no_lugar).expect("o disco volta");
        (c, p)
    }

    #[test]
    fn renomeado_que_nao_chegou_ao_disco_sobrevive_a_quem_entra_com_o_nome_antigo() {
        let pasta = pasta_de_teste("incluir-renomeado");
        let (mut c, velha) = router_renomeado_sem_disco(&pasta, "Router velha");
        let mut nova = perfis_de_fabrica().remove(0);
        nova.identificacao.nome = "Router".to_owned();
        nova.medidas.casas_decimais = 0;
        c.incluir_e_gravar(nova.clone(), &pasta).expect("grava");
        let mut lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa(), [nova, velha]);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        assert_eq!(lido, c);
        // Gravar tudo depois não deixa sobra nem perde ninguém.
        c.gravar_em(&pasta).expect("regrava");
        lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido, c);
        assert_eq!(fs::read_dir(&pasta).expect("lê").count(), 2);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn se_o_renomeado_ainda_nao_pode_ser_gravado_o_arquivo_antigo_fica() {
        let pasta = pasta_de_teste("incluir-renomeado-falha");
        let (mut c, _) = router_renomeado_sem_disco(&pasta, "Router velha");
        let antes = c.clone();
        let arquivo = fs::read_to_string(pasta.join("Router.json")).expect("lê");
        fs::create_dir(pasta.join("Router velha.json.tmp")).expect("falha de novo");
        let mut nova = perfis_de_fabrica().remove(0);
        nova.identificacao.nome = "Router".to_owned();
        assert!(matches!(
            c.incluir_e_gravar(nova, &pasta),
            Err(ErroCatalogo::Disco(_))
        ));
        assert_eq!(c, antes);
        assert_eq!(
            fs::read_to_string(pasta.join("Router.json")).expect("lê"),
            arquivo
        );
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn renomeado_para_um_nome_removido_que_ficou_no_disco_tambem_sobrevive() {
        let pasta = pasta_de_teste("incluir-renomeado-removido");
        let mut c = CatalogoDePerfis::novo();
        let mut p = perfis_de_fabrica().remove(0);
        for nome in ["Router", "Serra"] {
            p.identificacao.nome = nome.to_owned();
            p.medidas.casas_decimais = if nome == "Router" { 3 } else { 1 };
            c.incluir_e_gravar(p.clone(), &pasta).expect("grava");
        }
        // "Serra" sai e "Router" passa a se chamar "Serra", mas nada disso chega ao disco.
        c.remover("Serra").expect("remove");
        let mut router = c.buscar("Router").expect("existe").clone();
        router.identificacao.nome = "Serra".to_owned();
        c.substituir("Router", router.clone()).expect("renomeia");
        p.identificacao.nome = "Router".to_owned();
        c.incluir_e_gravar(p.clone(), &pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa(), [p, router]);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn renomeado_que_ja_estava_no_disco_nao_ganha_um_segundo_arquivo() {
        let pasta = pasta_de_teste("incluir-renomeado-parcial");
        let (mut c, velha) = router_renomeado_sem_disco(&pasta, "Router velha");
        // A gravação falhou depois deste arquivo: o catálogo não sabe que ele existe.
        fs::write(pasta.join("Router velha.json"), velha.para_json()).expect("grava");
        let mut nova = perfis_de_fabrica().remove(0);
        nova.identificacao.nome = "Router".to_owned();
        c.incluir_e_gravar(nova.clone(), &pasta).expect("grava");
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa(), [nova, velha]);
        assert!(lido.problemas().is_empty(), "{:?}", lido.problemas());
        let _ = fs::remove_dir_all(&pasta);
    }

    fn da_empresa(nome: &str, casas: u8) -> Perfil {
        let mut p = perfis_de_fabrica().remove(0);
        p.identificacao.nome = nome.to_owned();
        p.medidas.casas_decimais = casas;
        p
    }

    fn arquivos_da(pasta: &Path) -> Vec<String> {
        let mut nomes: Vec<String> = fs::read_dir(pasta)
            .expect("lê")
            .map(|e| e.expect("e").file_name().into_string().expect("nome"))
            .collect();
        nomes.sort();
        nomes
    }

    /// Catálogo com "A" e "B" novos em que a gravação falhou depois de escrever "A".
    fn gravacao_que_parou_no_meio(pasta: &Path) -> CatalogoDePerfis {
        let mut c = CatalogoDePerfis::novo();
        c.salvar(da_empresa("A", 1)).expect("a");
        c.salvar(da_empresa("B", 1)).expect("b");
        let no_lugar = pasta.join("B.json.tmp");
        fs::create_dir_all(&no_lugar).expect("no lugar do temporário");
        assert!(c.gravar_em(pasta).is_err());
        fs::remove_dir(&no_lugar).expect("o disco volta");
        assert_eq!(arquivos_da(pasta), ["A.json"]);
        c
    }

    #[test]
    fn incluir_nao_escreve_por_cima_de_arquivo_com_problema() {
        let pasta = pasta_de_teste("incluir-problema");
        fs::create_dir_all(&pasta).expect("pasta");
        let repetido = da_empresa("Serra", 2).para_json();
        for (arquivo, texto) in [
            ("A.json", da_empresa("Serra", 1).para_json()),
            ("Router.json", da_empresa("Router", 3).para_json()),
            ("Z.json", repetido.clone()),
        ] {
            fs::write(pasta.join(arquivo), texto).expect("escreve");
        }
        let mut c = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(c.problemas()[0].arquivo, "Z.json");
        c.remover("Serra").expect("remove");
        c.gravar_em(&pasta).expect("grava");
        // "Router" vira "Serra" só na memória, e entra outro "Router".
        c.substituir("Router", da_empresa("Serra", 3))
            .expect("renomeia");
        c.incluir_e_gravar(da_empresa("Router", 0), &pasta)
            .expect("grava");
        assert_eq!(
            fs::read_to_string(pasta.join("Z.json")).expect("lê"),
            repetido
        );
        assert_eq!(arquivos_da(&pasta), ["Router.json", "Serra.json", "Z.json"]);
        assert_eq!(CatalogoDePerfis::carregar_de(&pasta), c);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn incluir_sem_pendencia_nao_desfaz_a_edicao_de_outra_janela() {
        let pasta = pasta_de_teste("incluir-outra-janela");
        let mut c = CatalogoDePerfis::novo();
        for nome in ["Router", "Serra"] {
            c.incluir_e_gravar(da_empresa(nome, 1), &pasta)
                .expect("grava");
        }
        let mut outra_janela = CatalogoDePerfis::carregar_de(&pasta);
        outra_janela.salvar(da_empresa("Serra", 3)).expect("edita");
        outra_janela.gravar_em(&pasta).expect("grava");
        c.incluir_e_gravar(da_empresa("Router", 0), &pasta)
            .expect("grava");
        assert_eq!(
            CatalogoDePerfis::carregar_de(&pasta).empresa(),
            [da_empresa("Router", 0), da_empresa("Serra", 3)]
        );
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn incluir_depois_de_gravacao_que_parou_no_meio_nao_cria_segundo_arquivo() {
        let pasta = pasta_de_teste("incluir-meio");
        let mut c = gravacao_que_parou_no_meio(&pasta);
        c.incluir_e_gravar(da_empresa("A", 3), &pasta)
            .expect("grava");
        assert_eq!(arquivos_da(&pasta), ["A.json", "B.json"]);
        let lido = CatalogoDePerfis::carregar_de(&pasta);
        assert_eq!(lido.empresa(), [da_empresa("A", 3), da_empresa("B", 1)]);
        assert_eq!(lido, c);
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn removido_depois_de_gravacao_que_parou_no_meio_nao_volta() {
        let pasta = pasta_de_teste("gravar-meio");
        let mut c = gravacao_que_parou_no_meio(&pasta);
        c.remover("A").expect("remove");
        c.gravar_em(&pasta).expect("grava");
        assert_eq!(arquivos_da(&pasta), ["B.json"]);
        assert_eq!(CatalogoDePerfis::carregar_de(&pasta), c);
        let _ = fs::remove_dir_all(&pasta);
    }
}
