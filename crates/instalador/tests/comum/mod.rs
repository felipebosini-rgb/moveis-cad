//! Ajudantes dos testes do instalador: um cenário com pastas temporárias (o programa, o usuário,
//! a configuração e a cópia do instalador), pacotes montados em memória e a fotografia do disco e
//! do sistema em memória, para comparar antes e depois de cada operação.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use instalador::erro::Resultado;
use instalador::local::{Ambiente, Escopo};
use instalador::pacote::{
    ArquivoDoPacote, Componente, FORMATO, Manifesto, NOME_PROGRAMA, PRODUTO, Pacote, sha256_hex,
};
use instalador::sistema::{Sistema, SistemaEmMemoria};
use instalador::transacao::{
    self, Andamento, Contexto, Injecao, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar,
    PedidoReparar, Relatorio,
};
use tempfile::TempDir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Um componente montado nos testes: id, se é obrigatório e os arquivos (caminho, texto).
pub type ComponenteDeTeste<'a> = (&'a str, bool, &'a [(&'a str, &'a str)]);

/// O conteúdo da cópia do instalador (vira `manutencao.exe` na pasta de instalação).
pub const COPIA: &str = "instalador de teste";

/// Os arquivos do usuário que o teste coloca dentro da pasta do programa (inclusive numa subpasta
/// do programa). Nenhuma operação pode mexer neles.
pub const ARQUIVOS_DO_USUARIO: &[(&str, &str)] = &[
    ("projeto.axarq", "projeto do usuario"),
    ("meu-arquivo.txt", "minhas notas"),
    (
        "dados/projeto.axarq",
        "projeto dentro de uma pasta do programa",
    ),
    (
        "dados/meu-arquivo.txt",
        "notas dentro de uma pasta do programa",
    ),
];

/// Um pacote da versão 0.1.0: programa (com uma subpasta), e o componente opcional `cycles`.
pub fn pacote_v1() -> Vec<u8> {
    pacote(
        "0.1.0",
        &[
            (
                "programa",
                true,
                &[
                    (NOME_PROGRAMA, "EXE v1"),
                    ("dados/tabela.bin", "tabela v1"),
                    ("dados/antigo.txt", "antigo"),
                    ("ajuda/leia.txt", "leia v1"),
                ],
            ),
            ("cycles", false, &[("cycles/motor.dll", "motor v1")]),
        ],
    )
}

/// Um pacote da versão 0.2.0: troca (`axiordos-arq.exe`, `dados/tabela.bin`, `cycles/motor.dll`),
/// acrescenta (`ajuda/novo.txt`, e a pasta nova `extra/`), remove (`dados/antigo.txt`) e deixa
/// igual (`ajuda/leia.txt`).
pub fn pacote_v2() -> Vec<u8> {
    pacote(
        "0.2.0",
        &[
            (
                "programa",
                true,
                &[
                    (NOME_PROGRAMA, "EXE v2"),
                    ("dados/tabela.bin", "tabela v2"),
                    ("ajuda/leia.txt", "leia v1"),
                    ("ajuda/novo.txt", "novo"),
                    ("extra/mais.txt", "mais"),
                ],
            ),
            ("cycles", false, &[("cycles/motor.dll", "motor v2")]),
        ],
    )
}

/// Um ZIP com as entradas dadas, na ordem dada e com os nomes exatamente como vieram.
pub fn zip_bruto(entradas: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (nome, bytes) in entradas {
        zip.start_file(*nome, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// O manifesto dos componentes dados (id, obrigatório, arquivos com o conteúdo em texto), com
/// tamanho e SHA-256 corretos.
pub fn manifesto(versao: &str, componentes: &[ComponenteDeTeste]) -> Manifesto {
    Manifesto {
        formato: FORMATO,
        produto: PRODUTO.to_string(),
        versao: versao.to_string(),
        componentes: componentes
            .iter()
            .map(|(id, obrigatorio, arquivos)| Componente {
                id: id.to_string(),
                obrigatorio: *obrigatorio,
                arquivos: arquivos
                    .iter()
                    .map(|(caminho, texto)| ArquivoDoPacote {
                        caminho: caminho.to_string(),
                        tamanho: texto.len() as u64,
                        sha256: sha256_hex(texto.as_bytes()),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Um pacote válido com o manifesto e os arquivos dados.
pub fn pacote(versao: &str, componentes: &[ComponenteDeTeste]) -> Vec<u8> {
    let json = serde_json::to_vec(&manifesto(versao, componentes)).unwrap();
    montar(&json, componentes)
}

/// Monta o ZIP com o manifesto dado (já em JSON) e os arquivos dos componentes.
pub fn montar(manifesto_json: &[u8], componentes: &[ComponenteDeTeste]) -> Vec<u8> {
    let mut entradas: Vec<(&str, &[u8])> = vec![("manifesto.json", manifesto_json)];
    for (_, _, arquivos) in componentes {
        for (caminho, texto) in arquivos.iter() {
            entradas.push((caminho, texto.as_bytes()));
        }
    }
    zip_bruto(&entradas)
}

/// Os arquivos de uma pasta, recursivamente: caminho relativo com `/` -> conteúdo (`None` = pasta).
pub type Arvore = BTreeMap<String, Option<Vec<u8>>>;

/// A fotografia de tudo o que o teste enxerga: a árvore de arquivos (inclusive atalhos, o diário
/// e as pastas do instalador) e o estado do registro e da associação no sistema em memória.
#[derive(Debug, PartialEq)]
pub struct Foto {
    pub arquivos: Arvore,
    pub sistema: String,
}

impl Foto {
    pub fn de(c: &Cenario) -> Foto {
        let mut arquivos = BTreeMap::new();
        recolher(c.raiz.path(), c.raiz.path(), &mut arquivos);
        Foto {
            arquivos,
            sistema: c.sistema.estado(),
        }
    }
}

fn recolher(dir: &Path, base: &Path, saida: &mut Arvore) {
    let mut caminhos: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    caminhos.sort();
    for p in caminhos {
        let rel = p
            .strip_prefix(base)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            saida.insert(rel, None);
            recolher(&p, base, saida);
        } else if p
            .file_name()
            .is_some_and(|n| n == instalador::diario::NOME_TRAVA)
        {
            // A trava é um bloqueio do sistema: o teste a segura, e no Windows ela não pode ser
            // lida enquanto isso. Conta só que existe; o conteúdo nunca é gravado.
            saida.insert(rel, Some(Vec::new()));
        } else {
            saida.insert(rel, Some(fs::read(&p).unwrap()));
        }
    }
}

/// Um caminho relativo com `/` dentro de uma pasta.
pub fn caminho_em(pasta: &Path, relativo: &str) -> PathBuf {
    relativo
        .split('/')
        .fold(pasta.to_path_buf(), |acc, s| acc.join(s))
}

/// O cenário de um teste: a pasta de instalação (`programa/Arq`), o usuário, a configuração
/// (`appdata/AxiordosArq`), a cópia do instalador e o sistema em memória. O registro de eventos
/// fica numa pasta à parte, para não entrar na fotografia.
pub struct Cenario {
    pub raiz: TempDir,
    pub log: TempDir,
    pub sistema: SistemaEmMemoria,
    pub ambiente: Ambiente,
    pub pasta: PathBuf,
    pub copia: PathBuf,
    pub usuario: PathBuf,
    pub appdata: PathBuf,
}

impl Cenario {
    pub fn novo() -> Cenario {
        let raiz = TempDir::new().unwrap();
        let base = raiz.path().to_path_buf();
        let appdata = base.join("appdata");
        let usuario = base.join("usuario");
        let copia = base.join("copia").join("manutencao.exe");
        fs::create_dir_all(copia.parent().unwrap()).unwrap();
        fs::write(&copia, COPIA).unwrap();
        let ambiente = Ambiente::de(&[
            ("APPDATA", appdata.to_str().unwrap()),
            ("USERPROFILE", usuario.to_str().unwrap()),
        ]);
        let pasta = base.join("programa").join("Arq");
        Cenario {
            raiz,
            log: TempDir::new().unwrap(),
            sistema: SistemaEmMemoria::default(),
            ambiente,
            pasta,
            copia,
            usuario,
            appdata,
        }
    }

    /// Roda uma operação com o contexto deste cenário.
    pub fn rodar<T>(
        &self,
        injecao: Injecao,
        cancelar: Option<&AtomicBool>,
        andamento: &mut dyn FnMut(Andamento),
        f: impl FnOnce(&mut Contexto) -> T,
    ) -> T {
        let mut ctx = Contexto {
            sistema: &self.sistema,
            ambiente: &self.ambiente,
            pasta_de_log: self.log.path(),
            cancelar,
            andamento,
            injecao,
        };
        f(&mut ctx)
    }

    pub fn pedido_instalar(&self, todos: bool, associar: bool) -> PedidoInstalar {
        PedidoInstalar {
            pasta: self.pasta.clone(),
            escopo: Escopo::SoParaMim,
            todos_componentes: todos,
            componentes_opcionais: Vec::new(),
            atalho_area: true,
            associar,
        }
    }

    /// Instala com todas as opções (todos os componentes, associação e atalho na área de trabalho).
    pub fn instalar(&self, pacote: &[u8], injecao: Injecao) -> Resultado<Relatorio> {
        let mut pac = Pacote::abrir(pacote.to_vec())?;
        let pedido = self.pedido_instalar(true, true);
        self.rodar(injecao, None, &mut |_: Andamento| {}, |ctx| {
            transacao::instalar(ctx, &pedido, &mut pac, &self.copia)
        })
    }

    pub fn atualizar(&self, pacote: &[u8], injecao: Injecao) -> Resultado<Relatorio> {
        let mut pac = Pacote::abrir(pacote.to_vec())?;
        let pedido = PedidoAtualizar {
            pasta: self.pasta.clone(),
            todos_componentes: false,
            adicionar_componentes: Vec::new(),
            remover_componentes: Vec::new(),
        };
        self.rodar(injecao, None, &mut |_: Andamento| {}, |ctx| {
            transacao::atualizar(ctx, &pedido, &mut pac, &self.copia)
        })
    }

    pub fn reparar(&self, pacote: &[u8], injecao: Injecao) -> Resultado<Relatorio> {
        let mut pac = Pacote::abrir(pacote.to_vec())?;
        let pedido = PedidoReparar {
            pasta: self.pasta.clone(),
        };
        self.rodar(injecao, None, &mut |_: Andamento| {}, |ctx| {
            transacao::reparar(ctx, &pedido, &mut pac, &self.copia)
        })
    }

    pub fn desinstalar(&self, apagar_config: bool, injecao: Injecao) -> Resultado<Relatorio> {
        let pedido = PedidoDesinstalar {
            pasta: self.pasta.clone(),
            apagar_config,
        };
        self.rodar(injecao, None, &mut |_: Andamento| {}, |ctx| {
            transacao::desinstalar(ctx, &pedido)
        })
    }

    pub fn caminho(&self, relativo: &str) -> PathBuf {
        caminho_em(&self.pasta, relativo)
    }

    pub fn existe(&self, relativo: &str) -> bool {
        self.caminho(relativo).exists()
    }

    pub fn texto(&self, relativo: &str) -> String {
        fs::read_to_string(self.caminho(relativo)).unwrap()
    }

    /// O atalho do Menu Iniciar (escopo só para mim).
    pub fn atalho_menu(&self) -> PathBuf {
        self.appdata
            .join("Microsoft/Windows/Start Menu/Programs")
            .join(instalador::local::NOME_ATALHO)
    }

    /// O atalho da área de trabalho (escopo só para mim).
    pub fn atalho_area(&self) -> PathBuf {
        self.usuario
            .join("Desktop")
            .join(instalador::local::NOME_ATALHO)
    }

    /// Coloca os arquivos do usuário dentro da pasta do programa.
    pub fn colocar_arquivos_do_usuario(&self) {
        for (relativo, texto) in ARQUIVOS_DO_USUARIO {
            let caminho = self.caminho(relativo);
            fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            fs::write(caminho, texto).unwrap();
        }
    }

    /// Confere que os arquivos do usuário continuam lá, com o mesmo conteúdo.
    pub fn conferir_arquivos_do_usuario(&self) {
        for (relativo, texto) in ARQUIVOS_DO_USUARIO {
            assert_eq!(
                fs::read_to_string(self.caminho(relativo)).unwrap(),
                *texto,
                "arquivo do usuário {relativo} mudou"
            );
        }
    }

    /// A pasta de configuração do usuário, com um `.axarq` e uma preferência (do programa).
    pub fn configuracao(&self) -> PathBuf {
        self.appdata.join(instalador::local::PASTA_DO_PROGRAMA)
    }

    pub fn colocar_configuracao(&self) {
        fs::create_dir_all(self.configuracao()).unwrap();
        fs::write(
            self.configuracao().join("projeto.axarq"),
            "projeto na configuracao",
        )
        .unwrap();
        fs::write(self.configuracao().join("preferencias.json"), "{}").unwrap();
    }

    /// Confere o `.axarq` da configuração; com `apagou`, a preferência já deve ter sumido.
    pub fn conferir_configuracao(&self, apagou: bool) {
        assert_eq!(
            fs::read_to_string(self.configuracao().join("projeto.axarq")).unwrap(),
            "projeto na configuracao"
        );
        assert_eq!(
            self.configuracao().join("preferencias.json").exists(),
            !apagou
        );
    }

    /// Estraga a instalação: apaga um arquivo, altera outro, apaga o registro do Windows e o
    /// atalho da área de trabalho.
    pub fn danificar(&self) {
        fs::remove_file(self.caminho("ajuda/leia.txt")).unwrap();
        fs::write(self.caminho("dados/tabela.bin"), "lixo").unwrap();
        self.sistema.registro_remover(Escopo::SoParaMim).unwrap();
        fs::remove_file(self.atalho_area()).unwrap();
    }

    /// Uma instalação pronta com a versão 0.1.0, sem arquivos do usuário.
    pub fn instalado() -> Cenario {
        let c = Cenario::novo();
        c.instalar(&pacote_v1(), Injecao::default())
            .expect("instalação de teste");
        c
    }

    /// Uma instalação pronta com os arquivos do usuário e a configuração.
    pub fn instalado_com_dados_do_usuario() -> Cenario {
        let c = Cenario::instalado();
        c.colocar_arquivos_do_usuario();
        c.colocar_configuracao();
        c
    }
}

/// O sistema em memória, lido com o trait (para os testes do registro).
pub fn registro_da_versao(c: &Cenario) -> Option<String> {
    c.sistema
        .registro_ler(Escopo::SoParaMim)
        .unwrap()
        .map(|r| r.versao)
}

/// Roda uma função com um andamento que não faz nada.
pub fn sem_andamento() -> impl FnMut(Andamento) {
    |_: Andamento| {}
}
