//! O que o pai e o filho trocam, em dois arquivos da pasta temporária da leitura: o **pedido** (o caminho do
//! `.rvt`) e a **resposta** (o IFC e o relatório, ou a mensagem de erro). Os dois lados são sempre o mesmo
//! executável; a versão na assinatura existe para uma troca do programa no meio não ser lida errado.
//!
//! Números em little-endian. Pedido: assinatura (8), prazo do filho em ms (8), tamanho do caminho em bytes
//! (8), caminho. Resposta: assinatura (8), tipo (1: lida; 2: recusada), tamanho do relatório (8), tamanho do
//! IFC (8), SHA-256 do relatório e do IFC em hexadecimal (64 + 64), relatório, IFC. Na recusada, o relatório é
//! a mensagem em português e o IFC é vazio. O arquivo tem que ter exatamente o tamanho que o cabeçalho diz.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use arquivo::hash_sha256;
use leitor_rvt::{
    Aproximado, Confianca, Leitura, MotivoDeConferir, ParedeAConferir, Relatorio, VinculoDeVao,
};
use serde_json::{Map, Value, json};

const ASSINATURA_DO_PEDIDO: [u8; 8] = *b"AXRVTP01";
const ASSINATURA_DA_RESPOSTA: [u8; 8] = *b"AXRVTR01";
const CABECALHO_DO_PEDIDO: usize = 8 + 8 + 8;
const TAMANHO_DO_HASH: usize = 64;
const CABECALHO_DA_RESPOSTA: usize = 8 + 1 + 8 + 8 + 2 * TAMANHO_DO_HASH;
const TIPO_LIDA: u8 = 1;
const TIPO_RECUSADA: u8 = 2;

/// O pedido é só um caminho: o maior do Windows tem 32.767 unidades de 2 bytes.
pub const PEDIDO_MAXIMO: u64 = 128 * 1024;
/// O relatório são listas de identificadores e avisos: o maior das 23 amostras medidas tem 84 KB.
pub const RELATORIO_MAXIMO: u64 = 16 * 1024 * 1024;
/// A maior resposta que o pai aceita: o maior IFC do `leitor_rvt`, mais o relatório.
pub const RESPOSTA_MAXIMA: u64 =
    leitor_rvt::opcoes::IFC_MAXIMO + RELATORIO_MAXIMO + CABECALHO_DA_RESPOSTA as u64;
/// Quanto do IFC se lê entre duas consultas ao cancelamento.
const PEDACO: u64 = 4 * 1024 * 1024;

/// O que o pai pede ao filho.
#[derive(Debug, PartialEq, Eq)]
pub struct Pedido {
    pub caminho: PathBuf,
    /// Passado este tempo, o filho se encerra sozinho, mesmo que o pai não o mate.
    pub prazo: Duration,
}

impl Pedido {
    pub fn em_bytes(&self) -> Vec<u8> {
        let caminho = caminho_em_bytes(&self.caminho);
        let prazo = u64::try_from(self.prazo.as_millis()).unwrap_or(u64::MAX);
        let mut bytes = Vec::with_capacity(CABECALHO_DO_PEDIDO + caminho.len());
        bytes.extend_from_slice(&ASSINATURA_DO_PEDIDO);
        bytes.extend_from_slice(&prazo.to_le_bytes());
        bytes.extend_from_slice(&(caminho.len() as u64).to_le_bytes());
        bytes.extend_from_slice(&caminho);
        bytes
    }

    /// `None` para qualquer coisa que não seja um pedido inteiro desta versão.
    pub fn de_bytes(bytes: &[u8]) -> Option<Self> {
        let (cabecalho, caminho) = bytes.split_at_checked(CABECALHO_DO_PEDIDO)?;
        if cabecalho[..8] != ASSINATURA_DO_PEDIDO
            || numero(&cabecalho[16..24])? != caminho.len() as u64
            || caminho.is_empty()
        {
            return None;
        }
        Some(Self {
            caminho: caminho_de_bytes(caminho)?,
            prazo: Duration::from_millis(numero(&cabecalho[8..16])?),
        })
    }
}

/// O caminho sem perda, também quando não é UTF-8 válido.
#[cfg(unix)]
fn caminho_em_bytes(caminho: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    caminho.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
fn caminho_de_bytes(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

/// O caminho sem perda, também quando não é Unicode válido: as unidades de 16 bits do Windows.
#[cfg(windows)]
fn caminho_em_bytes(caminho: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    caminho
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(windows)]
fn caminho_de_bytes(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let (pares, resto) = bytes.as_chunks::<2>();
    let unidades: Vec<u16> = pares.iter().map(|par| u16::from_le_bytes(*par)).collect();
    resto
        .is_empty()
        .then(|| PathBuf::from(std::ffi::OsString::from_wide(&unidades)))
}

fn numero(bytes: &[u8]) -> Option<u64> {
    bytes.try_into().ok().map(u64::from_le_bytes)
}

/// A resposta conferida.
#[derive(Debug)]
pub enum Resposta {
    Lida(Box<Leitura>),
    /// O `leitor_rvt` recusou o arquivo: a mensagem dele, em português.
    Recusada(String),
}

/// Por que a resposta não serviu.
#[derive(Debug, PartialEq, Eq)]
pub enum Defeito {
    /// Cortada, a mais, trocada ou de outra versão. O texto é para os testes e para quem depura.
    Ilegivel(&'static str),
    /// Não há memória para o IFC no programa.
    SemMemoria,
    /// O sistema não deixou abrir ou ler o arquivo: o código de erro dele.
    Sistema(Option<i32>),
    /// Quem lê mandou parar no meio: a pessoa cancelou, ou o prazo passou.
    Interrompida,
}

impl From<io::Error> for Defeito {
    fn from(erro: io::Error) -> Self {
        Self::Sistema(erro.raw_os_error())
    }
}

/// Por que a resposta não foi escrita.
#[derive(Debug)]
pub enum NaoEscreveu {
    /// O relatório passa de [`RELATORIO_MAXIMO`]. Nada foi escrito.
    RelatorioGrande,
    Sistema(io::Error),
}

impl From<io::Error> for NaoEscreveu {
    fn from(erro: io::Error) -> Self {
        Self::Sistema(erro)
    }
}

/// Escreve a resposta. Do erro do `leitor_rvt` só vai a mensagem para a pessoa: o detalhe técnico pode ter
/// nome de arquivo.
pub fn escrever(
    destino: &mut impl Write,
    resultado: &Result<Leitura, leitor_rvt::Erro>,
) -> Result<(), NaoEscreveu> {
    let (tipo, relatorio, ifc) = match resultado {
        Ok(leitura) => (
            TIPO_LIDA,
            relatorio_em_json(&leitura.relatorio).to_string(),
            leitura.ifc.as_slice(),
        ),
        Err(erro) => (TIPO_RECUSADA, erro.to_string(), &[][..]),
    };
    if relatorio.len() as u64 > RELATORIO_MAXIMO {
        return Err(NaoEscreveu::RelatorioGrande);
    }
    destino.write_all(&ASSINATURA_DA_RESPOSTA)?;
    destino.write_all(&[tipo])?;
    destino.write_all(&(relatorio.len() as u64).to_le_bytes())?;
    destino.write_all(&(ifc.len() as u64).to_le_bytes())?;
    destino.write_all(hash_sha256(relatorio.as_bytes()).as_bytes())?;
    destino.write_all(hash_sha256(ifc).as_bytes())?;
    destino.write_all(relatorio.as_bytes())?;
    destino.write_all(ifc)?;
    destino.flush()?;
    Ok(())
}

/// Lê e confere uma resposta de `tamanho` bytes. `parar` é consultada entre os pedaços.
pub fn ler(
    origem: &mut impl Read,
    tamanho: u64,
    parar: &mut dyn FnMut() -> bool,
) -> Result<Resposta, Defeito> {
    let mut cabecalho = [0u8; CABECALHO_DA_RESPOSTA];
    origem
        .read_exact(&mut cabecalho)
        .map_err(|erro| match erro.kind() {
            io::ErrorKind::UnexpectedEof => Defeito::Ilegivel("cabeçalho cortado"),
            _ => erro.into(),
        })?;
    if cabecalho[..8] != ASSINATURA_DA_RESPOSTA {
        return Err(Defeito::Ilegivel("assinatura"));
    }
    let tipo = cabecalho[8];
    let ilegivel = || Defeito::Ilegivel("cabeçalho");
    let tamanho_do_relatorio = numero(&cabecalho[9..17]).ok_or_else(ilegivel)?;
    let tamanho_do_ifc = numero(&cabecalho[17..25]).ok_or_else(ilegivel)?;
    let (hash_do_relatorio, hash_do_ifc) = cabecalho[25..].split_at(TAMANHO_DO_HASH);
    // Antes de reservar memória pelo que o cabeçalho diz: tudo tem que somar o tamanho do arquivo.
    let soma = (CABECALHO_DA_RESPOSTA as u64)
        .checked_add(tamanho_do_relatorio)
        .and_then(|s| s.checked_add(tamanho_do_ifc));
    if soma != Some(tamanho)
        || tamanho_do_relatorio > RELATORIO_MAXIMO
        || tamanho_do_ifc > leitor_rvt::opcoes::IFC_MAXIMO
    {
        return Err(Defeito::Ilegivel("tamanho"));
    }
    let relatorio = ler_bloco(origem, tamanho_do_relatorio, parar)?;
    let ifc = ler_bloco(origem, tamanho_do_ifc, parar)?;
    if hash_sha256(&relatorio).as_bytes() != hash_do_relatorio
        || hash_sha256(&ifc).as_bytes() != hash_do_ifc
    {
        return Err(Defeito::Ilegivel("conferência"));
    }
    match tipo {
        TIPO_LIDA => {
            let json: Value = serde_json::from_slice(&relatorio)
                .map_err(|_| Defeito::Ilegivel("relatório que não é JSON"))?;
            let relatorio =
                relatorio_de_json(json).ok_or(Defeito::Ilegivel("campo do relatório"))?;
            Ok(Resposta::Lida(Box::new(Leitura { ifc, relatorio })))
        }
        TIPO_RECUSADA if ifc.is_empty() => String::from_utf8(relatorio)
            .ok()
            .filter(|mensagem| !mensagem.trim().is_empty())
            .map(Resposta::Recusada)
            .ok_or(Defeito::Ilegivel("mensagem de erro")),
        _ => Err(Defeito::Ilegivel("tipo")),
    }
}

/// Lê exatamente `tamanho` bytes, num buffer reservado de uma vez.
fn ler_bloco(
    origem: &mut impl Read,
    tamanho: u64,
    parar: &mut dyn FnMut() -> bool,
) -> Result<Vec<u8>, Defeito> {
    let mut bytes = Vec::new();
    usize::try_from(tamanho)
        .ok()
        .and_then(|t| bytes.try_reserve_exact(t).ok())
        .ok_or(Defeito::SemMemoria)?;
    let mut falta = tamanho;
    while falta > 0 {
        if parar() {
            return Err(Defeito::Interrompida);
        }
        let pedaco = falta.min(PEDACO);
        match origem.by_ref().take(pedaco).read_to_end(&mut bytes) {
            Ok(lidos) if lidos as u64 == pedaco => falta -= pedaco,
            Ok(_) => return Err(Defeito::Ilegivel("cortada")),
            Err(erro) => return Err(erro.into()),
        }
    }
    Ok(bytes)
}

/// O relatório inteiro em JSON. Desmonta a estrutura campo a campo: um campo novo no `leitor_rvt` não
/// compila enquanto não entrar aqui e em [`relatorio_de_json`].
fn relatorio_em_json(relatorio: &Relatorio) -> Value {
    let Relatorio {
        ano,
        confianca,
        elementos_por_tipo,
        elementos,
        elementos_com_forma,
        niveis,
        aproximados,
        fontes,
        sem_desenho_proprio,
        paredes_da_malha,
        paredes_calculadas,
        paredes_a_conferir,
        paredes_com_malha_divergente,
        vinculos_de_vaos,
        avisos,
        incompleto,
        tempo_abrir,
        tempo_converter,
        tempo_malha,
        tempo_escrever,
        tempo_total,
    } = relatorio;
    let aproximados: Vec<Value> = aproximados
        .iter()
        .map(|a| json!([a.global_id, a.tipo, a.motivo]))
        .collect();
    let a_conferir: Vec<Value> = paredes_a_conferir
        .iter()
        .map(|p| json!([p.global_id, codigo_do_motivo(p.motivo), p.diferenca_mm]))
        .collect();
    let vinculos: Vec<Value> = vinculos_de_vaos
        .iter()
        .map(|v| json!([v.hospedeiro, v.vao, v.preenchimento]))
        .collect();
    json!({
        "ano": ano,
        "confianca": match confianca {
            Confianca::Parcial => "parcial",
            Confianca::Experimental => "experimental",
        },
        "elementos_por_tipo": elementos_por_tipo,
        "elementos": elementos,
        "elementos_com_forma": elementos_com_forma,
        "niveis": niveis,
        "aproximados": aproximados,
        "fontes": fontes,
        "sem_desenho_proprio": sem_desenho_proprio,
        "paredes_da_malha": paredes_da_malha,
        "paredes_calculadas": paredes_calculadas,
        "paredes_a_conferir": a_conferir,
        "paredes_com_malha_divergente": paredes_com_malha_divergente,
        "vinculos_de_vaos": vinculos,
        "avisos": avisos,
        "incompleto": incompleto,
        "tempo_abrir": nanos(*tempo_abrir),
        "tempo_converter": nanos(*tempo_converter),
        "tempo_malha": nanos(*tempo_malha),
        "tempo_escrever": nanos(*tempo_escrever),
        "tempo_total": nanos(*tempo_total),
    })
}

/// O relatório de volta. `None` se faltar ou sobrar campo, ou se algum não for do tipo certo.
fn relatorio_de_json(json: Value) -> Option<Relatorio> {
    let Value::Object(campos) = json else {
        return None;
    };
    let mut c = Campos(campos);
    let relatorio = Relatorio {
        ano: u32::try_from(c.numero("ano")?).ok()?,
        confianca: match c.tira("confianca")?.as_str()? {
            "parcial" => Confianca::Parcial,
            "experimental" => Confianca::Experimental,
            _ => return None,
        },
        elementos_por_tipo: c.contagem("elementos_por_tipo")?,
        elementos: c.quantidade("elementos")?,
        elementos_com_forma: c.quantidade("elementos_com_forma")?,
        niveis: c.quantidade("niveis")?,
        aproximados: c.lista("aproximados", |v| {
            let [global_id, tipo, motivo] = trinca(v)?;
            Some(Aproximado {
                global_id: texto(global_id)?,
                tipo: texto(tipo)?,
                motivo: texto(motivo)?,
            })
        })?,
        fontes: c.contagem("fontes")?,
        sem_desenho_proprio: c.quantidade("sem_desenho_proprio")?,
        paredes_da_malha: c.lista("paredes_da_malha", texto)?,
        paredes_calculadas: c.lista("paredes_calculadas", texto)?,
        paredes_a_conferir: c.lista("paredes_a_conferir", |v| {
            let [global_id, motivo, mm] = trinca(v)?;
            Some(ParedeAConferir {
                global_id: texto(global_id)?,
                motivo: motivo_do_codigo(motivo.as_str()?)?,
                diferenca_mm: match mm {
                    Value::Null => None,
                    mm => Some(u32::try_from(mm.as_u64()?).ok()?),
                },
            })
        })?,
        paredes_com_malha_divergente: c.lista("paredes_com_malha_divergente", texto)?,
        vinculos_de_vaos: c.lista("vinculos_de_vaos", |v| {
            let [hospedeiro, vao, preenchimento] = trinca(v)?;
            Some(VinculoDeVao {
                hospedeiro: texto(hospedeiro)?,
                vao: texto(vao)?,
                preenchimento: match preenchimento {
                    Value::Null => None,
                    outro => Some(texto(outro)?),
                },
            })
        })?,
        avisos: c.lista("avisos", texto)?,
        incompleto: c.lista("incompleto", texto)?,
        tempo_abrir: c.tempo("tempo_abrir")?,
        tempo_converter: c.tempo("tempo_converter")?,
        tempo_malha: c.tempo("tempo_malha")?,
        tempo_escrever: c.tempo("tempo_escrever")?,
        tempo_total: c.tempo("tempo_total")?,
    };
    c.0.is_empty().then_some(relatorio)
}

fn codigo_do_motivo(motivo: MotivoDeConferir) -> &'static str {
    match motivo {
        MotivoDeConferir::AlturaOuEspessura => "altura_ou_espessura",
        MotivoDeConferir::Comprimento => "comprimento",
        MotivoDeConferir::SemMalha => "sem_malha",
        MotivoDeConferir::JaEmMalha => "ja_em_malha",
    }
}

fn motivo_do_codigo(codigo: &str) -> Option<MotivoDeConferir> {
    [
        MotivoDeConferir::AlturaOuEspessura,
        MotivoDeConferir::Comprimento,
        MotivoDeConferir::SemMalha,
        MotivoDeConferir::JaEmMalha,
    ]
    .into_iter()
    .find(|motivo| codigo_do_motivo(*motivo) == codigo)
}

fn nanos(tempo: Duration) -> u64 {
    u64::try_from(tempo.as_nanos()).unwrap_or(u64::MAX)
}

fn texto(valor: Value) -> Option<String> {
    match valor {
        Value::String(texto) => Some(texto),
        _ => None,
    }
}

fn trinca(valor: Value) -> Option<[Value; 3]> {
    match valor {
        Value::Array(itens) => itens.try_into().ok(),
        _ => None,
    }
}

/// Os campos do relatório que ainda não foram lidos.
struct Campos(Map<String, Value>);

impl Campos {
    fn tira(&mut self, nome: &str) -> Option<Value> {
        self.0.remove(nome)
    }

    fn numero(&mut self, nome: &str) -> Option<u64> {
        self.tira(nome)?.as_u64()
    }

    fn quantidade(&mut self, nome: &str) -> Option<usize> {
        usize::try_from(self.numero(nome)?).ok()
    }

    fn tempo(&mut self, nome: &str) -> Option<Duration> {
        self.numero(nome).map(Duration::from_nanos)
    }

    fn lista<T>(&mut self, nome: &str, item: impl Fn(Value) -> Option<T>) -> Option<Vec<T>> {
        match self.tira(nome)? {
            Value::Array(itens) => itens.into_iter().map(item).collect(),
            _ => None,
        }
    }

    fn contagem(&mut self, nome: &str) -> Option<BTreeMap<String, usize>> {
        match self.tira(nome)? {
            Value::Object(itens) => itens
                .into_iter()
                .map(|(tipo, n)| Some((tipo, usize::try_from(n.as_u64()?).ok()?)))
                .collect(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn relatorio_cheio() -> Relatorio {
        Relatorio {
            ano: 2024,
            confianca: Confianca::Parcial,
            elementos_por_tipo: [("IfcWall".to_string(), 3), ("IfcDoor".to_string(), 1)].into(),
            elementos: 4,
            elementos_com_forma: 3,
            niveis: 2,
            aproximados: vec![Aproximado {
                global_id: "1a".into(),
                tipo: "IfcSlab".into(),
                motivo: "caixa \"girada\"\n".into(),
            }],
            fontes: [("saved_mesh".to_string(), 2)].into(),
            sem_desenho_proprio: 5,
            paredes_da_malha: vec!["2b".into()],
            paredes_calculadas: vec!["3c".into(), String::new()],
            paredes_a_conferir: vec![
                ParedeAConferir {
                    global_id: "2b".into(),
                    motivo: MotivoDeConferir::AlturaOuEspessura,
                    diferenca_mm: Some(1234),
                },
                ParedeAConferir {
                    global_id: "3c".into(),
                    motivo: MotivoDeConferir::Comprimento,
                    diferenca_mm: Some(0),
                },
                ParedeAConferir {
                    global_id: String::new(),
                    motivo: MotivoDeConferir::SemMalha,
                    diferenca_mm: None,
                },
                ParedeAConferir {
                    global_id: "4d".into(),
                    motivo: MotivoDeConferir::JaEmMalha,
                    diferenca_mm: None,
                },
            ],
            paredes_com_malha_divergente: vec!["2b".into()],
            vinculos_de_vaos: vec![
                VinculoDeVao {
                    hospedeiro: "2b".into(),
                    vao: "5e".into(),
                    preenchimento: Some("6f".into()),
                },
                VinculoDeVao {
                    hospedeiro: "2b".into(),
                    vao: "7g".into(),
                    preenchimento: None,
                },
            ],
            avisos: vec!["aviso com acentuação: ção".into()],
            incompleto: vec!["falta".into()],
            tempo_abrir: Duration::from_nanos(1),
            tempo_converter: Duration::from_millis(2),
            tempo_malha: Duration::ZERO,
            tempo_escrever: Duration::from_secs(3),
            tempo_total: Duration::new(4, 5),
        }
    }

    fn resposta(resultado: &Result<Leitura, leitor_rvt::Erro>) -> Vec<u8> {
        let mut bytes = Vec::new();
        escrever(&mut bytes, resultado).expect("escrever na memória");
        bytes
    }

    fn lida() -> Vec<u8> {
        resposta(&Ok(Leitura {
            ifc: b"ISO-10303-21; o IFC".to_vec(),
            relatorio: relatorio_cheio(),
        }))
    }

    fn ler_tudo(bytes: &[u8]) -> Result<Resposta, Defeito> {
        ler(&mut &bytes[..], bytes.len() as u64, &mut || false)
    }

    #[test]
    fn o_relatorio_inteiro_e_o_ifc_vao_e_voltam_iguais() {
        let Ok(Resposta::Lida(leitura)) = ler_tudo(&lida()) else {
            panic!("a resposta inteira se lê");
        };
        assert_eq!(leitura.ifc, b"ISO-10303-21; o IFC");
        assert_eq!(leitura.relatorio, relatorio_cheio());
    }

    #[test]
    fn a_recusa_leva_a_mensagem_e_nunca_o_detalhe_tecnico() {
        let erro = leitor_rvt::Erro::Danificado {
            detalhe: "C:\\Clientes\\fulano.rvt".into(),
        };
        let bytes = resposta(&Err(erro.clone()));
        assert!(!String::from_utf8_lossy(&bytes).contains("fulano"));
        let Ok(Resposta::Recusada(mensagem)) = ler_tudo(&bytes) else {
            panic!("a recusa se lê");
        };
        assert_eq!(mensagem, erro.to_string());
    }

    #[test]
    fn cortada_em_qualquer_ponto_ou_com_sobra_nao_se_le() {
        let bytes = lida();
        for corte in 0..bytes.len() {
            assert!(
                matches!(ler_tudo(&bytes[..corte]), Err(Defeito::Ilegivel(_))),
                "cortada em {corte}"
            );
        }
        let mut a_mais = bytes;
        a_mais.push(b' ');
        assert_eq!(ler_tudo(&a_mais).unwrap_err(), Defeito::Ilegivel("tamanho"));
    }

    #[test]
    fn qualquer_byte_trocado_nao_se_le() {
        let bytes = lida();
        for i in 0..bytes.len() {
            let mut trocada = bytes.clone();
            trocada[i] ^= 0x20;
            assert!(
                matches!(ler_tudo(&trocada), Err(Defeito::Ilegivel(_))),
                "byte {i}"
            );
        }
    }

    #[test]
    fn tamanho_mentiroso_nao_reserva_memoria() {
        let mut bytes = lida();
        bytes[17..25].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(ler_tudo(&bytes).unwrap_err(), Defeito::Ilegivel("tamanho"));
    }

    #[test]
    fn campo_a_menos_a_mais_ou_de_outro_tipo_nao_vira_relatorio() {
        let inteiro = relatorio_em_json(&relatorio_cheio());
        assert!(relatorio_de_json(inteiro.clone()).is_some());
        let nomes: Vec<String> = inteiro.as_object().unwrap().keys().cloned().collect();
        for nome in &nomes {
            let mut sem = inteiro.clone();
            sem.as_object_mut().unwrap().remove(nome);
            assert!(relatorio_de_json(sem).is_none(), "sem {nome}");
            let mut outro = inteiro.clone();
            outro[nome] = json!(true);
            assert!(relatorio_de_json(outro).is_none(), "{nome} de outro tipo");
        }
        let mut com_sobra = inteiro;
        com_sobra["novo"] = json!(1);
        assert!(relatorio_de_json(com_sobra).is_none());
    }

    #[test]
    fn mandar_parar_interrompe_a_leitura_da_resposta() {
        let bytes = lida();
        assert_eq!(
            ler(&mut &bytes[..], bytes.len() as u64, &mut || true).unwrap_err(),
            Defeito::Interrompida
        );
    }

    #[test]
    fn o_pedido_guarda_o_caminho_com_acento_espaco_e_unc() {
        for caminho in [
            "/obras/José & Cia/casa da praia.rvt",
            r"\\servidor\projetos\Ação 1\obra.rvt",
            r"\\?\C:\muito longo\obra.rvt",
            "relativo.rvt",
        ] {
            let pedido = Pedido {
                caminho: PathBuf::from(caminho),
                prazo: Duration::from_millis(190_000),
            };
            assert_eq!(Pedido::de_bytes(&pedido.em_bytes()), Some(pedido));
        }
    }

    #[test]
    fn pedido_estragado_nao_se_le() {
        let bytes = Pedido {
            caminho: PathBuf::from("a.rvt"),
            prazo: Duration::from_secs(1),
        }
        .em_bytes();
        for corte in 0..bytes.len() {
            assert_eq!(
                Pedido::de_bytes(&bytes[..corte]),
                None,
                "cortado em {corte}"
            );
        }
        let mut a_mais = bytes.clone();
        a_mais.push(0);
        assert_eq!(Pedido::de_bytes(&a_mais), None);
        let mut de_outra_versao = bytes;
        de_outra_versao[7] = b'2';
        assert_eq!(Pedido::de_bytes(&de_outra_versao), None);
    }
}
