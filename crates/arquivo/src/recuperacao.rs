//! Arquivo de recuperação (salvamento automático): `<projeto>.recuperacao`, em JSON Lines.
//!
//! A primeira linha é o cabeçalho: identificador do projeto e da gravação que serve de base
//! (o `id_gravacao` do manifesto). Depois vem uma linha por [`Registro`] aplicado ao projeto
//! desde aquela gravação, com número de sequência (1, 2, 3...). Cada linha termina com a
//! soma de verificação CRC-32 do resto da linha:
//!
//! ```text
//! {"formato":"axiordos-arq-recuperacao","versao":1,...,"crc":"1a2b3c4d"}
//! {"seq":1,"registro":{...},"crc":"89abcdef"}
//! ```
//!
//! A soma cobre o JSON da linha sem o campo `crc` (o texto até antes de `,"crc":`, mais o
//! `}` final), e a linha inteira continua sendo JSON válido.
//!
//! Cada transação é escrita na hora (sem buffer); a sincronização com o disco (`fsync`)
//! acontece no máximo uma vez por intervalo (padrão 2 s), na escrita seguinte ou quando o
//! programa chama [`Documento::sincronizar_se_vencido`](crate::Documento::sincronizar_se_vencido).
//!
//! Ao ler: cabeçalho que não bate com o arquivo aberto nunca é aplicado; a última linha sem
//! fim de linha (gravação cortada) é ignorada; linha estragada no meio (soma errada, JSON
//! inválido, sequência fora de ordem) para a leitura ali, e valem os passos anteriores.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use modelo::{Projeto, Registro, Uuid};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ambiente::Relogio;
use crate::crc32::crc32;
use crate::data::DataHora;
use crate::disco;
use crate::erro::{Erro, Operacao};
use crate::trava::com_sufixo;

/// Nome do formato do arquivo de recuperação, no cabeçalho.
pub const FORMATO_RECUPERACAO: &str = "axiordos-arq-recuperacao";
/// Versão do formato do arquivo de recuperação.
pub const VERSAO_RECUPERACAO: u32 = 1;
/// Extensão do arquivo de recuperação (acrescentada ao nome do projeto).
pub const SUFIXO_RECUPERACAO: &str = ".recuperacao";

/// Cabeçalho do arquivo de recuperação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cabecalho {
    pub formato: String,
    pub versao: u32,
    pub id_projeto: Uuid,
    /// A gravação que serve de base; `None` para projeto ainda sem arquivo.
    pub id_gravacao: Option<Uuid>,
    pub criado_em: DataHora,
    /// O projeto de partida, só para projeto ainda sem arquivo (não há outro lugar de onde
    /// tirar a base).
    pub projeto_base: Option<Projeto>,
}

impl Cabecalho {
    pub(crate) fn novo(
        id_projeto: Uuid,
        id_gravacao: Option<Uuid>,
        criado_em: DataHora,
        projeto_base: Option<Projeto>,
    ) -> Self {
        Cabecalho {
            formato: FORMATO_RECUPERACAO.into(),
            versao: VERSAO_RECUPERACAO,
            id_projeto,
            id_gravacao,
            criado_em,
            projeto_base,
        }
    }

    fn valido(&self) -> bool {
        self.formato == FORMATO_RECUPERACAO && self.versao == VERSAO_RECUPERACAO
    }
}

#[derive(Serialize, Deserialize)]
struct LinhaPasso {
    seq: u64,
    registro: Registro,
}

/// Situação da recuperação encontrada ao abrir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SituacaoRecuperacao {
    /// Nada a recuperar.
    Nenhuma,
    /// Há `passos` alterações não gravadas que podem ser aplicadas
    /// ([`Documento::aplicar_recuperacao`](crate::Documento::aplicar_recuperacao)) ou
    /// descartadas.
    Disponivel {
        passos: usize,
        problema: Option<ProblemaRecuperacao>,
    },
    /// O arquivo de recuperação é de outra gravação ou de outro projeto (ou o cabeçalho está
    /// ilegível): nunca é aplicado. Foi renomeado para `movido_para`.
    DeOutraGravacao {
        id_projeto: Option<Uuid>,
        id_gravacao: Option<Uuid>,
        movido_para: PathBuf,
    },
}

/// Defeito encontrado na leitura dos passos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemaRecuperacao {
    /// A última linha estava cortada (sem fim de linha) e foi ignorada.
    UltimaLinhaCortada,
    /// A linha `linha` (contando o cabeçalho como 1) está estragada; a leitura parou ali.
    LinhaEstragada { linha: usize },
}

/// O que se leu de um arquivo de recuperação.
#[derive(Debug)]
pub(crate) struct Lida {
    pub cabecalho: Option<Cabecalho>,
    pub registros: Vec<Registro>,
    pub problema: Option<ProblemaRecuperacao>,
}

/// Fim fixo de toda linha: `,"crc":"xxxxxxxx"}`.
const TAMANHO_FIM: usize = 18;

/// Codifica uma linha (com o `\n`).
fn codificar<T: Serialize>(valor: &T) -> io::Result<Vec<u8>> {
    let json = serde_json::to_vec(valor).map_err(io::Error::other)?;
    if json.len() < 2 || json.last() != Some(&b'}') {
        return Err(io::Error::other("linha de recuperação precisa ser objeto"));
    }
    let soma = crc32(&json);
    let mut linha = json;
    linha.pop();
    linha.extend_from_slice(format!(",\"crc\":\"{soma:08x}\"}}\n").as_bytes());
    Ok(linha)
}

/// Decodifica uma linha (sem o `\n`), conferindo a soma.
fn decodificar<T: DeserializeOwned>(linha: &[u8]) -> Option<T> {
    if linha.len() < TAMANHO_FIM + 2 {
        return None;
    }
    let (corpo, fim) = linha.split_at(linha.len() - TAMANHO_FIM);
    let fim = std::str::from_utf8(fim).ok()?;
    let hex = fim.strip_prefix(",\"crc\":\"")?.strip_suffix("\"}")?;
    if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let soma = u32::from_str_radix(hex, 16).ok()?;
    let mut json = corpo.to_vec();
    json.push(b'}');
    if crc32(&json) != soma {
        return None;
    }
    serde_json::from_slice(&json).ok()
}

/// Lê o conteúdo de um arquivo de recuperação.
pub(crate) fn ler(bytes: &[u8]) -> Lida {
    let mut pedacos: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    // Depois do último `\n` vem o pedaço cortado (vazio se o arquivo termina certo).
    let cortado = pedacos.pop().filter(|p| !p.is_empty());
    let mut linhas = pedacos.into_iter();
    let Some(primeira) = linhas.next() else {
        return Lida {
            cabecalho: None,
            registros: Vec::new(),
            problema: cortado.map(|_| ProblemaRecuperacao::UltimaLinhaCortada),
        };
    };
    let cabecalho = decodificar::<Cabecalho>(primeira).filter(Cabecalho::valido);
    let mut registros = Vec::new();
    let mut problema = None;
    for (i, linha) in linhas.enumerate() {
        match decodificar::<LinhaPasso>(linha) {
            Some(p) if p.seq == registros.len() as u64 + 1 => registros.push(p.registro),
            _ => {
                problema = Some(ProblemaRecuperacao::LinhaEstragada { linha: i + 2 });
                break;
            }
        }
    }
    if problema.is_none() && cortado.is_some() {
        problema = Some(ProblemaRecuperacao::UltimaLinhaCortada);
    }
    Lida {
        cabecalho,
        registros,
        problema,
    }
}

/// Caminho do arquivo de recuperação: na pasta dada (ou ao lado do projeto), com o nome do
/// projeto mais `.recuperacao`.
pub fn caminho_da_recuperacao(projeto: &Path, pasta: Option<&Path>) -> PathBuf {
    let ao_lado = com_sufixo(projeto, SUFIXO_RECUPERACAO);
    match (pasta, ao_lado.file_name()) {
        (Some(p), Some(nome)) => p.join(nome),
        _ => ao_lado,
    }
}

/// Caminho do arquivo de recuperação de um projeto ainda sem arquivo:
/// `<pasta>/<id do projeto>.recuperacao`.
pub fn caminho_da_recuperacao_sem_arquivo(pasta: &Path, id_projeto: Uuid) -> PathBuf {
    pasta.join(format!("{}{SUFIXO_RECUPERACAO}", id_projeto.hyphenated()))
}

/// Arquivos de recuperação de projetos sem arquivo numa pasta (nome `<uuid>.recuperacao`),
/// em ordem de nome. Pasta inexistente dá lista vazia.
pub fn listar_recuperacoes_sem_arquivo(pasta: &Path) -> Result<Vec<PathBuf>, Erro> {
    let entradas = match fs::read_dir(pasta) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Erro::io(Operacao::Ler, pasta, e)),
    };
    let mut achados = Vec::new();
    for entrada in entradas {
        let entrada = entrada.map_err(|e| Erro::io(Operacao::Ler, pasta, e))?;
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        if let Some(id) = nome.strip_suffix(SUFIXO_RECUPERACAO)
            && Uuid::parse_str(id).is_ok()
        {
            achados.push(entrada.path());
        }
    }
    achados.sort();
    Ok(achados)
}

/// Renomeia o arquivo para um nome livre `<arquivo>.<rotulo>-<data>` (com `-2`, `-3`... se
/// já existir). Devolve o caminho novo.
pub(crate) fn mover_de_lado(
    relogio: &dyn Relogio,
    caminho: &Path,
    rotulo: &str,
    agora: DataHora,
) -> Result<PathBuf, Erro> {
    let base = format!(".{rotulo}-{}", agora.para_nome_de_arquivo());
    for n in 1..1000 {
        let sufixo = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let destino = com_sufixo(caminho, &sufixo);
        if destino.exists() {
            continue;
        }
        return disco::renomear(relogio, caminho, &destino)
            .map(|()| destino)
            .map_err(|e| Erro::io(Operacao::Renomear, caminho, e));
    }
    Err(Erro::io(
        Operacao::Renomear,
        caminho,
        io::Error::from(io::ErrorKind::AlreadyExists),
    ))
}

/// O arquivo de recuperação aberto para escrita.
#[derive(Debug)]
pub(crate) struct Diario {
    caminho: PathBuf,
    arquivo: File,
    /// Passos já escritos.
    seq: u64,
    relogio: Arc<dyn Relogio>,
    intervalo: Duration,
    /// Instante monotônico ([`Relogio::instante`]) da última sincronização.
    ultima_sincronizacao: Duration,
    pendente: bool,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) sincronizacoes: u64,
}

impl Diario {
    /// Cria (ou substitui) o arquivo com o cabeçalho e os passos dados, de forma atômica
    /// (temporário sincronizado + `rename`), e o deixa aberto para acrescentar.
    pub(crate) fn criar(
        caminho: &Path,
        cabecalho: &Cabecalho,
        passos: &[Registro],
        relogio: Arc<dyn Relogio>,
        intervalo: Duration,
    ) -> Result<Diario, Erro> {
        let temporario = com_sufixo(caminho, &format!(".{}.tmp", Uuid::new_v4().simple()));
        let resultado = (|| {
            let mut conteudo = codificar(cabecalho)?;
            for (i, registro) in passos.iter().enumerate() {
                conteudo.extend(codificar(&LinhaPasso {
                    seq: i as u64 + 1,
                    registro: registro.clone(),
                })?);
            }
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporario)?;
            f.write_all(&conteudo)?;
            f.sync_all()?;
            drop(f);
            disco::renomear(relogio.as_ref(), &temporario, caminho)
        })();
        if let Err(e) = resultado {
            disco::remover_sem_erro(relogio.as_ref(), &temporario);
            return Err(Erro::io(Operacao::Criar, caminho, e));
        }
        disco::sincronizar_pasta(caminho);
        // Aberto com acesso de escrita (e a posição levada ao fim), não só com `append`:
        // no Windows `FlushFileBuffers` (o `sync_data`) exige o direito de escrita no
        // handle. Só esta sessão escreve neste arquivo.
        let abrir = || -> io::Result<File> {
            let mut f = OpenOptions::new().write(true).open(caminho)?;
            f.seek(SeekFrom::End(0))?;
            Ok(f)
        };
        let arquivo = abrir().map_err(|e| Erro::io(Operacao::Criar, caminho, e))?;
        let agora = relogio.instante();
        Ok(Diario {
            caminho: caminho.to_owned(),
            arquivo,
            seq: passos.len() as u64,
            relogio,
            intervalo,
            ultima_sincronizacao: agora,
            pendente: false,
            sincronizacoes: 0,
        })
    }

    pub(crate) fn caminho(&self) -> &Path {
        &self.caminho
    }

    /// Passos escritos desde o cabeçalho.
    pub(crate) fn passos(&self) -> u64 {
        self.seq
    }

    /// Acrescenta um passo e sincroniza se o intervalo venceu.
    pub(crate) fn registrar(&mut self, registro: &Registro) -> Result<(), Erro> {
        let linha = codificar(&LinhaPasso {
            seq: self.seq + 1,
            registro: registro.clone(),
        })
        .map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, e))?;
        self.arquivo
            .write_all(&linha)
            .map_err(|e| Erro::io(Operacao::Gravar, &self.caminho, e))?;
        self.seq += 1;
        self.pendente = true;
        self.sincronizar_se_vencido()
    }

    /// Sincroniza se há escrita pendente e o intervalo já passou desde a última vez.
    pub(crate) fn sincronizar_se_vencido(&mut self) -> Result<(), Erro> {
        let agora = self.relogio.instante();
        // Instante que andou para trás (só relógio falso) conta como vencido.
        let passou = agora
            .checked_sub(self.ultima_sincronizacao)
            .is_none_or(|d| d >= self.intervalo);
        if self.pendente && passou {
            self.sincronizar()?;
        }
        Ok(())
    }

    /// Sincroniza agora, se há escrita pendente.
    pub(crate) fn sincronizar(&mut self) -> Result<(), Erro> {
        if !self.pendente {
            return Ok(());
        }
        self.arquivo
            .sync_data()
            .map_err(|e| Erro::io(Operacao::Sincronizar, &self.caminho, e))?;
        self.pendente = false;
        self.ultima_sincronizacao = self.relogio.instante();
        self.sincronizacoes += 1;
        Ok(())
    }
}

impl Drop for Diario {
    fn drop(&mut self) {
        let _ = self.sincronizar();
    }
}

#[cfg(test)]
mod testes {
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[derive(Debug)]
    struct Falso(Mutex<SystemTime>);

    impl Relogio for Falso {
        fn agora(&self) -> SystemTime {
            *self.0.lock().unwrap()
        }
    }

    fn registro(n: usize) -> Registro {
        Registro::vazio(format!("passo {n}"))
    }

    fn cabecalho() -> Cabecalho {
        Cabecalho::novo(
            Uuid::from_u128(1),
            Some(Uuid::from_u128(2)),
            DataHora::de_segundos(0),
            None,
        )
    }

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!("arquivo-diario-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn linha_codificada_e_json_e_volta() {
        let linha = codificar(&LinhaPasso {
            seq: 3,
            registro: registro(3),
        })
        .unwrap();
        assert_eq!(linha.last(), Some(&b'\n'));
        let sem_fim = &linha[..linha.len() - 1];
        let v: serde_json::Value = serde_json::from_slice(sem_fim).unwrap();
        assert_eq!(v["seq"], 3);
        assert_eq!(v["crc"].as_str().unwrap().len(), 8);
        let p: LinhaPasso = decodificar(sem_fim).unwrap();
        assert_eq!(p.seq, 3);
        assert_eq!(p.registro, registro(3));
        // Qualquer byte trocado é percebido.
        for i in 0..sem_fim.len() {
            let mut v = sem_fim.to_vec();
            v[i] ^= 0x01;
            assert!(decodificar::<LinhaPasso>(&v).is_none(), "byte {i}");
        }
    }

    #[test]
    fn leitura_para_na_linha_estragada_e_ignora_a_cortada() {
        let mut bytes = codificar(&cabecalho()).unwrap();
        for i in 1..=3 {
            bytes.extend(
                codificar(&LinhaPasso {
                    seq: i,
                    registro: registro(i as usize),
                })
                .unwrap(),
            );
        }
        let lida = ler(&bytes);
        assert_eq!(lida.cabecalho, Some(cabecalho()));
        assert_eq!(lida.registros.len(), 3);
        assert_eq!(lida.problema, None);

        let lida = ler(&bytes[..bytes.len() - 5]);
        assert_eq!(lida.registros.len(), 2);
        assert_eq!(lida.problema, Some(ProblemaRecuperacao::UltimaLinhaCortada));

        // Sequência fora de ordem conta como estragada.
        let mut fora = codificar(&cabecalho()).unwrap();
        fora.extend(
            codificar(&LinhaPasso {
                seq: 2,
                registro: registro(2),
            })
            .unwrap(),
        );
        let lida = ler(&fora);
        assert_eq!(lida.registros.len(), 0);
        assert_eq!(
            lida.problema,
            Some(ProblemaRecuperacao::LinhaEstragada { linha: 2 })
        );

        // Vazio e cabeçalho cortado.
        assert!(ler(b"").cabecalho.is_none());
        let cab = codificar(&cabecalho()).unwrap();
        let lida = ler(&cab[..10]);
        assert!(lida.cabecalho.is_none());
        assert_eq!(lida.problema, Some(ProblemaRecuperacao::UltimaLinhaCortada));
    }

    #[test]
    fn sincroniza_no_maximo_uma_vez_por_intervalo() {
        let relogio = Arc::new(Falso(Mutex::new(UNIX_EPOCH + Duration::from_secs(1000))));
        let dir = pasta();
        let caminho = dir.join("x.recuperacao");
        let mut d = Diario::criar(
            &caminho,
            &cabecalho(),
            &[],
            relogio.clone(),
            Duration::from_secs(2),
        )
        .unwrap();
        let avancar = |ms| *relogio.0.lock().unwrap() += Duration::from_millis(ms);

        d.registrar(&registro(1)).unwrap();
        assert_eq!(
            d.sincronizacoes, 0,
            "acabou de criar (o criar já sincronizou)"
        );
        avancar(1000);
        d.registrar(&registro(2)).unwrap();
        assert_eq!(d.sincronizacoes, 0);
        avancar(1000);
        d.registrar(&registro(3)).unwrap();
        assert_eq!(d.sincronizacoes, 1, "2 s depois");
        avancar(500);
        d.registrar(&registro(4)).unwrap();
        d.sincronizar_se_vencido().unwrap();
        assert_eq!(d.sincronizacoes, 1);
        avancar(1500);
        d.sincronizar_se_vencido().unwrap();
        assert_eq!(
            d.sincronizacoes, 2,
            "o chamador sincroniza o que ficou pendente"
        );
        d.sincronizar_se_vencido().unwrap();
        assert_eq!(d.sincronizacoes, 2, "nada pendente");
        // Relógio para trás: sincroniza (não fica preso esperando).
        *relogio.0.lock().unwrap() = UNIX_EPOCH;
        d.registrar(&registro(5)).unwrap();
        assert_eq!(d.sincronizacoes, 3);
        drop(d);

        let lida = ler(&fs::read(&caminho).unwrap());
        assert_eq!(lida.registros.len(), 5);
        let _ = fs::remove_dir_all(dir);
    }

    /// Relógio cuja hora de parede e cujo instante monotônico andam separados.
    #[derive(Debug)]
    struct Separado {
        parede: Mutex<SystemTime>,
        monotonico: Mutex<Duration>,
    }

    impl Relogio for Separado {
        fn agora(&self) -> SystemTime {
            *self.parede.lock().unwrap()
        }
        fn instante(&self) -> Duration {
            *self.monotonico.lock().unwrap()
        }
    }

    #[test]
    fn intervalo_de_sincronizacao_segue_o_relogio_monotonico_e_nao_o_de_parede() {
        let relogio = Arc::new(Separado {
            parede: Mutex::new(UNIX_EPOCH + Duration::from_secs(1000)),
            monotonico: Mutex::new(Duration::from_secs(50)),
        });
        let dir = pasta();
        let caminho = dir.join("x.recuperacao");
        let mut d = Diario::criar(
            &caminho,
            &cabecalho(),
            &[],
            relogio.clone(),
            Duration::from_secs(2),
        )
        .unwrap();
        // A hora de parede salta uma hora (alguém acertou o relógio): nada a sincronizar
        // ainda, porque o tempo real não passou.
        *relogio.parede.lock().unwrap() += Duration::from_secs(3600);
        d.registrar(&registro(1)).unwrap();
        assert_eq!(d.sincronizacoes, 0);
        // A hora de parede volta uma hora, mas o tempo real passou: sincroniza.
        *relogio.parede.lock().unwrap() -= Duration::from_secs(7200);
        *relogio.monotonico.lock().unwrap() += Duration::from_secs(3);
        d.registrar(&registro(2)).unwrap();
        assert_eq!(d.sincronizacoes, 1);
        drop(d);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn instante_do_sistema_nunca_anda_para_tras() {
        let r = crate::RelogioSistema;
        let a = r.instante();
        let b = r.instante();
        assert!(b >= a);
    }

    #[test]
    fn mover_de_lado_nao_sobrescreve() {
        let dir = pasta();
        let c = dir.join("a.recuperacao");
        let agora = DataHora::de_segundos(1_796_391_910);
        fs::write(&c, "1").unwrap();
        let relogio = Falso(Mutex::new(UNIX_EPOCH));
        let d1 = mover_de_lado(&relogio, &c, "antiga", agora).unwrap();
        fs::write(&c, "2").unwrap();
        let d2 = mover_de_lado(&relogio, &c, "antiga", agora).unwrap();
        assert_ne!(d1, d2);
        assert_eq!(fs::read_to_string(&d1).unwrap(), "1");
        assert_eq!(fs::read_to_string(&d2).unwrap(), "2");
        assert!(
            d1.to_string_lossy()
                .ends_with("a.recuperacao.antiga-20261204T134510Z")
        );
        let _ = fs::remove_dir_all(dir);
    }
}
