//! Exportação: do projeto e do perfil para os arquivos de saída, e dos arquivos para a pasta.
//!
//! # O que bloqueia
//!
//! [`exportar`] roda [`pecas_do_projeto`], [`verificar`] e [`verificar_chapas`] e recusa
//! ([`ErroExportacao::Bloqueada`]) quando:
//!
//! 1. há **erro** cujo `bloqueia` atinge alguma saída que o perfil liga **e** nenhuma saída
//!    ligada fica livre. Erro de usinagem (`FB004`, `FB005`, `FB009`) bloqueia só o DXF e a
//!    furação na etiqueta: lista e orçamento saem, e o `resumo.txt` registra os erros e as
//!    saídas bloqueadas. Erro geral (`CH`, `FB001`..`FB003`, `FB008`, `FB010`, `FB012`)
//!    bloqueia tudo. Erro que só bloqueia saídas desligadas não impede nada;
//! 2. há **aviso não aceito**. A tela dá ciência ao usuário e devolve os avisos aceitos.
//!
//! # Como um aviso é identificado para aceite
//!
//! Pela chave [`chave_do_aviso`]: `<código>|<referência>`, onde a referência é o número da
//! peça (`A-01-03`), senão o identificador da ferragem, da chapa ou do móvel (nessa ordem) e,
//! sem nenhum, a mensagem. Assim o ciente vale para "este aviso nesta peça", não para o código
//! inteiro, e sobrevive a mudar a redação da mensagem. Várias ocorrências do mesmo código na
//! mesma peça (por exemplo `FB006` com duas usinagens) são aceitas juntas. Um aviso que o
//! modelo já marca como `aceito` (os `CH` com "ciente" gravado no projeto) também vale.
//!
//! # Arquivos
//!
//! Os caminhos são relativos e usam `/`: `lista.csv` (se o perfil liga a lista),
//! `orcamento.csv` (se liga o orçamento) e `resumo.txt` (sempre). Lugar reservado para os
//! outros PRs: `dxf/<número>.dxf`, `etiquetas.pdf`, `plano.pdf`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use modelo::Projeto;

use crate::lista::{escrever_lista, escrever_orcamento, linhas_da_lista, linhas_do_orcamento};
use crate::peca::{ferragens_do_projeto, pecas_do_projeto};
use crate::perfil::{ErroPerfil, Perfil};
use crate::resumo::{DadosDoResumo, escrever_resumo};
use crate::verificacao::{
    Nivel, Saidas, Verificacao, saidas_bloqueadas, verificar, verificar_chapas,
};

/// O que foi exportado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exportacao {
    /// Caminho relativo (com `/`) e conteúdo, em ordem de caminho.
    pub arquivos: BTreeMap<String, Vec<u8>>,
    /// Todas as verificações, com `aceito` marcado nos avisos aceitos.
    pub verificacoes: Vec<Verificacao>,
}

/// Por que a exportação não saiu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroExportacao {
    /// O perfil não passa na validação.
    PerfilInvalido(Vec<ErroPerfil>),
    /// Erros que bloqueiam e/ou avisos sem ciente.
    Bloqueada {
        erros: Vec<Verificacao>,
        avisos_pendentes: Vec<Verificacao>,
    },
}

impl fmt::Display for ErroExportacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroExportacao::PerfilInvalido(erros) => {
                write!(f, "perfil inválido ({} problema(s))", erros.len())
            }
            ErroExportacao::Bloqueada {
                erros,
                avisos_pendentes,
            } => write!(
                f,
                "exportação bloqueada: {} erro(s), {} aviso(s) sem ciente",
                erros.len(),
                avisos_pendentes.len()
            ),
        }
    }
}

impl std::error::Error for ErroExportacao {}

/// Chave que identifica um aviso para o aceite (ver o módulo).
pub fn chave_do_aviso(v: &Verificacao) -> String {
    let referencia = if let Some(n) = &v.numero_peca {
        n.clone()
    } else if let Some(f) = v.ferragem {
        f.to_string()
    } else if let Some(c) = v.chapa {
        c.to_string()
    } else if let Some(m) = v.movel {
        m.to_string()
    } else {
        v.mensagem.clone()
    };
    format!("{}|{}", v.codigo, referencia)
}

fn saidas_ligadas(perfil: &Perfil) -> Saidas {
    let s = &perfil.identificacao.saidas;
    Saidas {
        lista: s.lista,
        orcamento: s.orcamento,
        etiquetas: s.etiquetas,
        furacao_na_etiqueta: s.etiquetas,
        dxf: s.dxf,
        plano: s.plano,
    }
}

/// As saídas ligadas que nenhum erro bloqueia.
fn livres(ligadas: Saidas, bloqueadas: Saidas) -> Saidas {
    Saidas {
        lista: ligadas.lista && !bloqueadas.lista,
        orcamento: ligadas.orcamento && !bloqueadas.orcamento,
        etiquetas: ligadas.etiquetas && !bloqueadas.etiquetas,
        furacao_na_etiqueta: ligadas.furacao_na_etiqueta && !bloqueadas.furacao_na_etiqueta,
        dxf: ligadas.dxf && !bloqueadas.dxf,
        plano: ligadas.plano && !bloqueadas.plano,
    }
}

fn atinge(bloqueadas: Saidas, ligadas: Saidas) -> bool {
    (bloqueadas.lista && ligadas.lista)
        || (bloqueadas.orcamento && ligadas.orcamento)
        || (bloqueadas.etiquetas && ligadas.etiquetas)
        || (bloqueadas.furacao_na_etiqueta && ligadas.furacao_na_etiqueta)
        || (bloqueadas.dxf && ligadas.dxf)
        || (bloqueadas.plano && ligadas.plano)
}

/// Gera os arquivos de saída do perfil (ver o módulo). `data` é escrita no resumo e no nome da
/// pasta como veio (nada de relógio aqui); `avisos_aceitos` são chaves de [`chave_do_aviso`].
pub fn exportar(
    projeto: &Projeto,
    perfil: &Perfil,
    data: &str,
    avisos_aceitos: &BTreeSet<String>,
) -> Result<Exportacao, ErroExportacao> {
    let erros_do_perfil = perfil.validar();
    if !erros_do_perfil.is_empty() {
        return Err(ErroExportacao::PerfilInvalido(erros_do_perfil));
    }
    let pecas = pecas_do_projeto(projeto, perfil);
    let ferragens = ferragens_do_projeto(projeto, perfil);
    let mut verificacoes = verificar(projeto, perfil, &pecas);
    verificacoes.extend(verificar_chapas(projeto));
    for v in &mut verificacoes {
        if v.nivel == Nivel::Aviso && avisos_aceitos.contains(&chave_do_aviso(v)) {
            v.aceito = true;
        }
    }
    verificacoes.sort_by(|a, b| {
        (a.nivel, a.codigo, &a.numero_peca, &a.mensagem).cmp(&(
            b.nivel,
            b.codigo,
            &b.numero_peca,
            &b.mensagem,
        ))
    });

    let ligadas = saidas_ligadas(perfil);
    let erros: Vec<Verificacao> = verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Erro && atinge(v.bloqueia, ligadas))
        .cloned()
        .collect();
    let avisos_pendentes: Vec<Verificacao> = verificacoes
        .iter()
        .filter(|v| v.nivel == Nivel::Aviso && !v.aceito)
        .cloned()
        .collect();
    // Erro de usinagem (FB004, FB005, FB009) bloqueia só as saídas de usinagem: o que sobra
    // ligado e livre ainda sai. Só recusa tudo quando nenhuma saída ligada fica livre.
    let bloqueadas = saidas_bloqueadas(&verificacoes);
    let livres = livres(ligadas, bloqueadas);
    if (!erros.is_empty() && livres.e_vazia()) || !avisos_pendentes.is_empty() {
        return Err(ErroExportacao::Bloqueada {
            erros,
            avisos_pendentes,
        });
    }

    let mut arquivos: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut linhas_lista = None;
    let mut linhas_orcamento = None;
    if livres.lista {
        arquivos.insert(
            "lista.csv".to_owned(),
            escrever_lista(projeto, perfil, &pecas, &ferragens),
        );
        linhas_lista = Some(linhas_da_lista(perfil, &pecas, &ferragens));
    }
    if livres.orcamento {
        arquivos.insert(
            "orcamento.csv".to_owned(),
            escrever_orcamento(projeto, &pecas, &ferragens),
        );
        linhas_orcamento = Some(linhas_do_orcamento(&pecas, &ferragens));
    }
    // Lugar dos outros PRs: dxf/<número>.dxf, etiquetas.pdf, plano.pdf.

    let resumo = escrever_resumo(&DadosDoResumo {
        obra: &projeto.meta().nome,
        perfil,
        data,
        pecas: pecas.len(),
        linhas_lista,
        linhas_orcamento,
        ferragens_linhas: ferragens.len(),
        ferragens_unidades: ferragens.iter().map(|f| f.quantidade).sum(),
        verificacoes: &verificacoes,
        arquivos: &arquivos,
    });
    arquivos.insert("resumo.txt".to_owned(), resumo);
    Ok(Exportacao {
        arquivos,
        verificacoes,
    })
}

const RESERVADOS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const TAMANHO_MAXIMO_DO_NOME: usize = 60;

/// Nome seguro para arquivo e pasta no Windows (e nos demais sistemas): troca por `_`
/// `\ / : * ? " < >`, `|` e caracteres de controle; tira espaços e pontos das pontas (o
/// Windows não aceita nome terminado neles); prefixa `_` nos nomes reservados (`CON`, `NUL`,
/// `COM1`...); limita a 60 caracteres; nome vazio vira `sem-nome`.
pub fn sanear_nome(nome: &str) -> String {
    let trocado: String = nome
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let limitado: String = trocado.chars().take(TAMANHO_MAXIMO_DO_NOME).collect();
    let mut nome = limitado.trim_matches([' ', '.']).to_owned();
    if nome.is_empty() {
        return "sem-nome".to_owned();
    }
    let base = nome.split('.').next().unwrap_or("").trim_end();
    if RESERVADOS.iter().any(|r| r.eq_ignore_ascii_case(base)) {
        nome.insert(0, '_');
    }
    nome
}

fn caminho_relativo_valido(relativo: &str) -> bool {
    !relativo.is_empty()
        && Path::new(relativo)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        && !relativo.contains('\\')
}

/// Grava a exportação em `<destino_pai>/<obra>-<perfil>-<data>` (cada parte passa por
/// [`sanear_nome`]). Nunca sobrescreve: se a pasta existe, tenta `-2`, `-3`... A pasta nova é
/// criada de forma exclusiva; se a gravação falhar no meio, a pasta criada é removida.
/// Devolve o caminho da pasta.
pub fn gravar_pasta(
    destino_pai: &Path,
    nome_obra: &str,
    perfil: &Perfil,
    data: &str,
    exportacao: &Exportacao,
) -> io::Result<PathBuf> {
    if let Some(ruim) = exportacao
        .arquivos
        .keys()
        .find(|c| !caminho_relativo_valido(c))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("caminho de arquivo inválido: {ruim}"),
        ));
    }
    fs::create_dir_all(destino_pai)?;
    let base = format!(
        "{}-{}-{}",
        sanear_nome(nome_obra),
        sanear_nome(&perfil.identificacao.nome),
        sanear_nome(data)
    );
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
        for (relativo, bytes) in &exportacao.arquivos {
            let destino = pasta.join(relativo);
            if let Some(dir) = destino.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(destino, bytes)?;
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

#[cfg(test)]
mod testes {
    use super::*;
    use crate::perfil::perfis_de_fabrica;
    use crate::testes_comuns::cena;

    fn perfil() -> Perfil {
        perfis_de_fabrica().remove(0)
    }

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("axiordos-fabricacao-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn sanear_nomes() {
        assert_eq!(sanear_nome("Casa: Silva/Lima?"), "Casa_ Silva_Lima_");
        assert_eq!(sanear_nome("a\\b*c\"d<e>f|g"), "a_b_c_d_e_f_g");
        assert_eq!(sanear_nome("  obra. "), "obra");
        assert_eq!(sanear_nome("..."), "sem-nome");
        assert_eq!(sanear_nome(""), "sem-nome");
        assert_eq!(sanear_nome("CON"), "_CON");
        assert_eq!(sanear_nome("nul"), "_nul");
        assert_eq!(sanear_nome("com1.txt"), "_com1.txt");
        assert_eq!(sanear_nome("Console"), "Console");
        assert_eq!(sanear_nome("Cozinha da Léa"), "Cozinha da Léa");
        assert_eq!(sanear_nome(&"x".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn grava_sem_sobrescrever() {
        let raiz = pasta_de_teste("grava");
        let mut arquivos = BTreeMap::new();
        arquivos.insert("lista.csv".to_owned(), b"a".to_vec());
        arquivos.insert("dxf/A-01-01.dxf".to_owned(), b"b".to_vec());
        let e = Exportacao {
            arquivos,
            verificacoes: vec![],
        };
        let p = perfil();
        let a = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("1");
        let b = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("2");
        let c = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("3");
        assert_eq!(
            a.file_name().and_then(|n| n.to_str()),
            Some("Obra_ X-Lista OpenCutList-2026-12-04")
        );
        assert_eq!(
            b.file_name().and_then(|n| n.to_str()),
            Some("Obra_ X-Lista OpenCutList-2026-12-04-2")
        );
        assert_eq!(
            c.file_name().and_then(|n| n.to_str()),
            Some("Obra_ X-Lista OpenCutList-2026-12-04-3")
        );
        assert_eq!(fs::read(a.join("lista.csv")).expect("lista"), b"a");
        assert_eq!(
            fs::read(c.join("dxf").join("A-01-01.dxf")).expect("dxf"),
            b"b"
        );
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn recusa_caminho_fora_da_pasta() {
        let raiz = pasta_de_teste("fora");
        for ruim in ["../fuga.txt", "/abs.txt", "a\\b.txt", ""] {
            let mut arquivos = BTreeMap::new();
            arquivos.insert(ruim.to_owned(), vec![]);
            let e = Exportacao {
                arquivos,
                verificacoes: vec![],
            };
            let r = gravar_pasta(&raiz, "o", &perfil(), "d", &e);
            assert_eq!(r.expect_err(ruim).kind(), io::ErrorKind::InvalidInput);
        }
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn projeto_com_erro_nao_exporta() {
        // Peça maior que a chapa inteira (FB002, erro): bloqueia a lista.
        let mut c = cena();
        let grande = c.chapa(1, 3000.0, 500.0, 18.0, Default::default());
        c.inserir(grande);
        let r = exportar(&c.projeto, &perfil(), "2026-12-04", &BTreeSet::new());
        let Err(ErroExportacao::Bloqueada { erros, .. }) = r else {
            panic!("devia bloquear: {r:?}");
        };
        assert!(erros.iter().any(|v| v.codigo == "FB002"), "{erros:?}");
    }

    #[test]
    fn perfil_invalido_nao_exporta() {
        let c = cena();
        let mut p = perfil();
        p.lista.colunas.clear();
        let r = exportar(&c.projeto, &p, "2026-12-04", &BTreeSet::new());
        assert!(matches!(r, Err(ErroExportacao::PerfilInvalido(_))), "{r:?}");
    }
}
