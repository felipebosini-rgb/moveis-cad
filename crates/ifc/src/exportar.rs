//! A exportação: [`exportar`] monta o arquivo IFC e o resumo em memória; [`gravar_pasta`] grava
//! sem sobrescrever.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use modelo::Projeto;
use quantitativos::{sanear_nome, sha256_hex};

use crate::construtor::{AvisoIfc, ChaveNivel, Construtor, Contagens};
use crate::perfil::{ErroPerfil, PerfilIfc};
use crate::step::{data_hora_iso, guid_derivado};

/// Nome do arquivo IFC dentro da pasta de exportação.
pub const NOME_DO_IFC: &str = "modelo.ifc";

/// Nome do resumo dentro da pasta de exportação.
pub const NOME_DO_RESUMO: &str = "resumo.txt";

/// O resultado da exportação, ainda em memória.
#[derive(Clone, Debug)]
pub struct ExportacaoIfc {
    /// Arquivos por nome: `modelo.ifc` e `resumo.txt`.
    pub arquivos: BTreeMap<String, Vec<u8>>,
    pub avisos: Vec<AvisoIfc>,
    pub contagens: Contagens,
    /// Dia da exportação (`ano-mês-dia`, UTC), o mesmo do cabeçalho do arquivo.
    pub data: String,
}

/// Por que a exportação não saiu.
#[derive(Debug, PartialEq)]
pub enum ErroIfc {
    /// O perfil tem problemas (nunca sai arquivo parcial).
    PerfilInvalido(Vec<ErroPerfil>),
    /// Um número do projeto não é finito ou passa de 10¹⁵ (o projeto validado nunca tem).
    NumeroInvalido(f64),
}

impl fmt::Display for ErroIfc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroIfc::PerfilInvalido(erros) => {
                write!(f, "perfil de exportação IFC inválido")?;
                for e in erros {
                    write!(f, "; {e}")?;
                }
                Ok(())
            }
            ErroIfc::NumeroInvalido(v) => {
                write!(f, "o projeto tem um número que o IFC não aceita: {v}")
            }
        }
    }
}

impl std::error::Error for ErroIfc {}

/// Exporta o projeto para IFC4 conforme o perfil. `instante_unix` (segundos, UTC) vai no
/// cabeçalho e no histórico de propriedade do arquivo: é a única fonte de data, então o mesmo
/// projeto, o mesmo perfil e o mesmo instante dão sempre os mesmos bytes.
///
/// Só lê o projeto. Os GlobalId vêm dos identificadores dos objetos: o mesmo objeto tem o
/// mesmo GlobalId em toda exportação.
pub fn exportar(
    projeto: &Projeto,
    perfil: &PerfilIfc,
    instante_unix: i64,
) -> Result<ExportacaoIfc, ErroIfc> {
    let erros = perfil.validar();
    if !erros.is_empty() {
        return Err(ErroIfc::PerfilInvalido(erros));
    }
    let mut c = Construtor::novo(projeto, perfil, instante_unix);
    let paredes = c.paredes();
    c.aberturas(&paredes);
    let mut espacos = c.comodos();
    c.pisos(&mut espacos);
    c.forros(&mut espacos);
    c.moveis();
    c.malhas_omitidas();
    c.finalizar(&espacos.objetos, &espacos.coberturas);

    if let Some(v) = c.e.numero_recusado() {
        return Err(ErroIfc::NumeroInvalido(v));
    }
    c.contagens.entidades = c.e.quantidade();
    let ifc = c.e.arquivo(&c.cabecalho).into_bytes();
    let (data, _) = data_hora_iso(instante_unix);
    let resumo = escrever_resumo(projeto, perfil, &c.avisos, &c.contagens, &data, &ifc);
    let mut arquivos = BTreeMap::new();
    arquivos.insert(NOME_DO_IFC.to_owned(), ifc);
    arquivos.insert(NOME_DO_RESUMO.to_owned(), resumo);
    Ok(ExportacaoIfc {
        arquivos,
        avisos: c.avisos,
        contagens: c.contagens,
        data,
    })
}

impl Construtor<'_> {
    pub fn malhas_omitidas(&mut self) {
        let n = self.projeto.malhas().len();
        self.contagens.malhas_omitidas = n;
        if n > 0 {
            self.aviso(
                "IF005",
                format!("{n} objeto(s) de malha (decoração importada) não vão para o IFC"),
            );
        }
    }

    /// As relações que fecham o arquivo: estrutura espacial, contenção, cômodos e coberturas,
    /// materiais.
    pub fn finalizar(
        &mut self,
        espacos: &BTreeMap<modelo::Id<modelo::Comodo>, crate::step::Ref>,
        coberturas: &BTreeMap<modelo::Id<modelo::Comodo>, Vec<crate::step::Ref>>,
    ) {
        use crate::construtor::lista;
        let dono = self.dono;
        let base = self.base_projeto;
        self.e.nova(format!(
            "IFCRELAGGREGATES('{}',{dono},$,$,{},({}))",
            guid_derivado(base, "projeto-terreno"),
            self.projeto_ifc,
            self.terreno
        ));
        self.e.nova(format!(
            "IFCRELAGGREGATES('{}',{dono},$,$,{},({}))",
            guid_derivado(base, "terreno-edificio"),
            self.terreno,
            self.edificio
        ));
        let objetos_dos_niveis: Vec<_> = self.niveis.values().map(|n| n.objeto).collect();
        if !objetos_dos_niveis.is_empty() {
            self.e.nova(format!(
                "IFCRELAGGREGATES('{}',{dono},$,$,{},({}))",
                guid_derivado(base, "edificio-niveis"),
                self.edificio,
                lista(&objetos_dos_niveis)
            ));
        }
        let chaves: Vec<ChaveNivel> = self.niveis.keys().copied().collect();
        for chave in chaves {
            let (nbase, objeto, contidos, comodos) = {
                let n = &self.niveis[&chave];
                (n.base, n.objeto, n.contidos.clone(), n.espacos.clone())
            };
            if !contidos.is_empty() {
                self.e.nova(format!(
                    "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',{dono},$,$,({}),{objeto})",
                    guid_derivado(nbase, "contem"),
                    lista(&contidos)
                ));
            }
            if !comodos.is_empty() {
                self.e.nova(format!(
                    "IFCRELAGGREGATES('{}',{dono},$,$,{objeto},({}))",
                    guid_derivado(nbase, "comodos"),
                    lista(&comodos)
                ));
            }
        }
        for (comodo, cobertas) in coberturas {
            if let Some(espaco) = espacos.get(comodo) {
                let cbase = *comodo.uuid().as_bytes();
                self.e.nova(format!(
                    "IFCRELCOVERSSPACES('{}',{dono},$,$,{espaco},({}))",
                    guid_derivado(cbase, "coberturas"),
                    lista(cobertas)
                ));
            }
        }
        let usos: Vec<_> = self
            .usos_de_material
            .iter()
            .map(|(m, objs)| (*m, objs.clone()))
            .collect();
        for (material, objetos) in usos {
            if let Some(m) = self.materiais.get(&material) {
                let mbase = *material.uuid().as_bytes();
                let alvo = m.objeto;
                self.e.nova(format!(
                    "IFCRELASSOCIATESMATERIAL('{}',{dono},$,$,({}),{alvo})",
                    guid_derivado(mbase, "usos"),
                    lista(&objetos)
                ));
            }
        }
    }
}

fn escrever_resumo(
    projeto: &Projeto,
    perfil: &PerfilIfc,
    avisos: &[AvisoIfc],
    contagens: &Contagens,
    data: &str,
    ifc: &[u8],
) -> Vec<u8> {
    let mut t = String::new();
    let _ = writeln!(t, "Resumo da exportação IFC");
    let _ = writeln!(t, "Obra: {}", projeto.meta().nome);
    let _ = writeln!(
        t,
        "Perfil: {} (formato versão {})",
        perfil.identificacao.nome, perfil.versao_formato
    );
    let _ = writeln!(
        t,
        "SHA-256 do perfil: {}",
        sha256_hex(perfil.para_json().as_bytes())
    );
    let _ = writeln!(t, "Esquema: IFC4");
    let _ = writeln!(t, "Data (UTC): {data}");
    let _ = writeln!(
        t,
        "Formato do projeto: versão {}",
        projeto.meta().versao_formato
    );
    let _ = writeln!(t);
    let _ = writeln!(t, "Contagens");
    for (nome, n) in [
        ("Níveis", contagens.niveis),
        ("Paredes", contagens.paredes),
        ("Portas", contagens.portas),
        ("Janelas", contagens.janelas),
        ("Vãos", contagens.vaos),
        ("Cômodos", contagens.comodos),
        ("Pisos", contagens.pisos),
        ("Forros", contagens.forros),
        ("Móveis", contagens.moveis),
        ("Chapas", contagens.chapas),
        ("Ferragens omitidas", contagens.ferragens_omitidas),
        ("Objetos de malha omitidos", contagens.malhas_omitidas),
        ("Entidades IFC", contagens.entidades),
    ] {
        let _ = writeln!(t, "{nome}: {n}");
    }
    let _ = writeln!(t);
    let _ = writeln!(t, "Avisos: {}", avisos.len());
    for a in avisos {
        let _ = writeln!(t, "{a}");
    }
    let _ = writeln!(t);
    let _ = writeln!(t, "SHA-256 de {NOME_DO_IFC}: {}", sha256_hex(ifc));
    t.into_bytes()
}

fn nome_da_pasta(obra: &str, perfil: &str, data: &str) -> String {
    format!(
        "{}-ifc-{}-{}",
        sanear_nome(obra),
        sanear_nome(perfil),
        sanear_nome(data)
    )
}

/// Grava a exportação em `<destino_pai>/<obra>-ifc-<perfil>-<data>` (cada parte passa por
/// [`sanear_nome`]). Nunca sobrescreve: se a pasta existe, tenta `-2`, `-3`... A pasta nova é
/// criada de forma exclusiva; se a gravação falhar no meio, a pasta criada é removida. Devolve o
/// caminho da pasta.
pub fn gravar_pasta(
    destino_pai: &Path,
    nome_obra: &str,
    perfil: &PerfilIfc,
    exportacao: &ExportacaoIfc,
) -> io::Result<PathBuf> {
    fs::create_dir_all(destino_pai)?;
    let base = nome_da_pasta(nome_obra, &perfil.identificacao.nome, &exportacao.data);
    let mut tentativa = 1u32;
    let pasta = loop {
        let nome = if tentativa == 1 {
            base.clone()
        } else {
            format!("{base}-{tentativa}")
        };
        let candidata = destino_pai.join(nome);
        match fs::create_dir(&candidata) {
            Ok(()) => break candidata,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => tentativa += 1,
            Err(e) => return Err(e),
        }
    };
    let gravar = || -> io::Result<()> {
        for (nome, bytes) in &exportacao.arquivos {
            fs::write(pasta.join(nome), bytes)?;
        }
        Ok(())
    };
    match gravar() {
        Ok(()) => Ok(pasta),
        Err(e) => {
            // A pasta é nossa: acabou de ser criada por esta chamada.
            let _ = fs::remove_dir_all(&pasta);
            Err(e)
        }
    }
}
