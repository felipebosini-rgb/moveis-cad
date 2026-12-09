//! Implementação real do [`Sistema`] no Windows: entrada em "Programas e Recursos", associação
//! de `.axarq`, atalhos `.lnk`, espaço livre, versão do Windows e detecção de programa em uso.
//!
//! Só compila no Windows (o módulo é `#[cfg(windows)]` em `lib.rs`). As chamadas `unsafe` vão
//! direto às APIs do Windows; cada uma diz, no comentário, o que garante a segurança. Nada aqui
//! apaga arquivo: remover só o que é nosso no registro e na associação.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SHARING_VIOLATION, ERROR_SUCCESS, GENERIC_READ,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, GetDiskFreeSpaceExW, OPEN_EXISTING,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW,
    RegOpenKeyExW, RegSetValueExW,
};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use crate::local::Escopo;
use crate::sistema::{
    Atalho, DESCRICAO_TIPO, EstadoAssociacao, EstadoProgid, PROGID, RegistroPrograma, Sistema,
    comando_do_programa, executavel_do_comando, icone_do_programa, mesmo_caminho,
};

/// A entrada em "Programas e Recursos" (a chave é nossa; só o instalador a escreve).
const CHAVE_DESINSTALAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\AxiordosArq";
/// Onde fica a associação de extensão e de tipo, dentro de cada escopo.
const CHAVE_CLASSES: &str = r"Software\Classes";
/// Onde fica a versão do Windows (só leitura).
const CHAVE_VERSAO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
/// A extensão do projeto.
const EXTENSAO: &str = ".axarq";

/// O sistema real do Windows. Não guarda estado: cada chamada fala direto com o Windows.
pub struct SistemaWindows;

impl Sistema for SistemaWindows {
    fn espaco_livre(&self, pasta: &Path) -> io::Result<u64> {
        // A pasta pode ainda não existir (instalação nova): consulta o volume da pasta mais
        // próxima que já exista.
        let existente = pasta
            .ancestors()
            .find(|p| p.exists())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Nenhuma pasta existente."))?;
        let caminho = wide(existente);
        let mut livre: u64 = 0;
        // SAFETY: `caminho` é UTF-16 com NUL e vive durante a chamada; `livre` é um u64 válido;
        // os outros dois ponteiros podem ser nulos (a API aceita).
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                caminho.as_ptr(),
                &mut livre,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(livre)
        }
    }

    fn windows_de_64_bits(&self) -> bool {
        // Um programa de 64 bits só roda em Windows de 64 bits.
        cfg!(target_pointer_width = "64")
    }

    fn versao_do_windows(&self) -> String {
        let texto = |nome: &str| {
            ler_texto(HKEY_LOCAL_MACHINE, CHAVE_VERSAO, nome)
                .ok()
                .flatten()
                .unwrap_or_default()
        };
        let (produto, versao, build) = (
            texto("ProductName"),
            texto("DisplayVersion"),
            texto("CurrentBuild"),
        );
        if produto.is_empty() {
            return "Windows (versão desconhecida)".to_string();
        }
        if versao.is_empty() {
            format!("{produto} (compilação {build})")
        } else {
            format!("{produto} {versao} (compilação {build})")
        }
    }

    fn programa_em_uso(&self, caminho: &Path) -> io::Result<bool> {
        if !caminho.exists() {
            return Ok(false);
        }
        let w = wide(caminho);
        // SAFETY: `w` é UTF-16 com NUL e vive durante a chamada. Abrir com compartilhamento nulo
        // falha se outro processo tem o arquivo aberto (um programa em execução, por exemplo).
        let handle = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_NONE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let e = io::Error::last_os_error();
            return if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) {
                Ok(true)
            } else {
                Err(e)
            };
        }
        // SAFETY: `handle` é válido (não é INVALID_HANDLE_VALUE) e é fechado só aqui.
        unsafe { CloseHandle(handle) };
        Ok(false)
    }

    fn registro_ler(&self, escopo: Escopo) -> io::Result<Option<RegistroPrograma>> {
        registro_ler_de(raiz(escopo), CHAVE_DESINSTALAR)
    }

    fn registro_gravar(&self, escopo: Escopo, valores: &RegistroPrograma) -> io::Result<()> {
        registro_gravar_em(raiz(escopo), CHAVE_DESINSTALAR, valores)
    }

    fn registro_remover(&self, escopo: Escopo) -> io::Result<()> {
        apagar_arvore(raiz(escopo), CHAVE_DESINSTALAR)
    }

    fn associacao_ler(&self, escopo: Escopo) -> io::Result<Option<String>> {
        ler_associacao(raiz(escopo), CHAVE_CLASSES)
    }

    fn associacao_estado(&self, escopo: Escopo) -> io::Result<EstadoAssociacao> {
        ler_estado_associacao(raiz(escopo), CHAVE_CLASSES)
    }

    fn associacao_restaurar_estado(
        &self,
        escopo: Escopo,
        estado: &EstadoAssociacao,
    ) -> io::Result<()> {
        restaurar_estado_associacao(raiz(escopo), CHAVE_CLASSES, estado)?;
        avisar_associacao();
        Ok(())
    }

    fn associacao_gravar(&self, escopo: Escopo, programa: &Path) -> io::Result<()> {
        gravar_associacao(raiz(escopo), CHAVE_CLASSES, programa)?;
        avisar_associacao();
        Ok(())
    }

    fn associacao_restaurar(
        &self,
        escopo: Escopo,
        programa: &Path,
        anterior: Option<&str>,
    ) -> io::Result<()> {
        restaurar_associacao(raiz(escopo), CHAVE_CLASSES, programa, anterior)?;
        avisar_associacao();
        Ok(())
    }

    fn atalho_criar(&self, atalho: &Atalho) -> io::Result<()> {
        // Como o Windows: não sobrescreve atalho que já existe.
        if atalho.caminho.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "O atalho já existe.",
            ));
        }
        let _com = ComApartamento::iniciar()?;
        criar_atalho(atalho).map_err(|e| io::Error::other(e.to_string()))
    }
}

/// A raiz do registro de cada escopo: HKCU para "só para mim", HKLM para "todos os usuários".
fn raiz(escopo: Escopo) -> HKEY {
    match escopo {
        Escopo::SoParaMim => HKEY_CURRENT_USER,
        Escopo::TodosUsuarios => HKEY_LOCAL_MACHINE,
    }
}

/// Texto para as APIs `W`: UTF-16 terminado em NUL. O vetor precisa viver durante a chamada.
fn wide(texto: impl AsRef<OsStr>) -> Vec<u16> {
    texto
        .as_ref()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Um código de erro do Win32 como `io::Error` (a mensagem do sistema vem junto).
fn erro_do_sistema(codigo: u32) -> io::Error {
    io::Error::from_raw_os_error(codigo as i32)
}

/// Converte o código de retorno de uma função do registro em `io::Result`.
fn verificar(codigo: u32) -> io::Result<()> {
    if codigo == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(erro_do_sistema(codigo))
    }
}

/// Uma chave do registro aberta. Fecha ao sair de escopo.
struct Chave(HKEY);

impl Drop for Chave {
    fn drop(&mut self) {
        // SAFETY: `self.0` veio de RegCreateKeyExW ou RegOpenKeyExW e só é fechado aqui, uma vez.
        unsafe { RegCloseKey(self.0) };
    }
}

/// Abre (criando as que faltam) uma subchave.
fn criar_chave(raiz: HKEY, subchave: &str) -> io::Result<Chave> {
    let sub = wide(subchave);
    let mut handle: HKEY = ptr::null_mut();
    // SAFETY: `sub` é UTF-16 com NUL e vive durante a chamada; `handle` recebe o handle em caso
    // de sucesso; os ponteiros opcionais são nulos (sem classe e sem atributos de segurança).
    let rc = unsafe {
        RegCreateKeyExW(
            raiz,
            sub.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_READ | KEY_WRITE,
            ptr::null(),
            &mut handle,
            ptr::null_mut(),
        )
    };
    verificar(rc)?;
    Ok(Chave(handle))
}

/// Abre uma subchave que já existe, se existir.
fn abrir_chave(raiz: HKEY, subchave: &str, acesso: u32) -> io::Result<Option<Chave>> {
    let sub = wide(subchave);
    let mut handle: HKEY = ptr::null_mut();
    // SAFETY: `sub` é UTF-16 com NUL e vive durante a chamada; `handle` recebe o handle em caso
    // de sucesso.
    let rc = unsafe { RegOpenKeyExW(raiz, sub.as_ptr(), 0, acesso, &mut handle) };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    verificar(rc)?;
    Ok(Some(Chave(handle)))
}

/// Grava um valor de texto (`""` é o valor padrão da chave).
fn gravar_texto(chave: &Chave, nome: &str, valor: &str) -> io::Result<()> {
    let nome = wide(nome);
    let dados = wide(valor);
    let tamanho = u32::try_from(dados.len() * 2)
        .map_err(|_| io::Error::other("Texto grande demais para o registro."))?;
    // SAFETY: `nome` e `dados` são UTF-16 com NUL e vivem durante a chamada; RegSetValueExW lê
    // exatamente `tamanho` bytes de `dados`.
    let rc = unsafe {
        RegSetValueExW(
            chave.0,
            nome.as_ptr(),
            0,
            REG_SZ,
            dados.as_ptr().cast(),
            tamanho,
        )
    };
    verificar(rc)
}

/// Grava um valor DWORD de 32 bits.
fn gravar_dword(chave: &Chave, nome: &str, valor: u32) -> io::Result<()> {
    let nome = wide(nome);
    let bytes = valor.to_ne_bytes();
    // SAFETY: `nome` é UTF-16 com NUL e vive durante a chamada; `bytes` tem exatamente 4 bytes,
    // que é o tamanho informado.
    let rc = unsafe { RegSetValueExW(chave.0, nome.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4) };
    verificar(rc)
}

/// Apaga um valor; valor que não existe já está apagado.
fn apagar_valor(chave: &Chave, nome: &str) -> io::Result<()> {
    let nome = wide(nome);
    // SAFETY: `nome` é UTF-16 com NUL e vive durante a chamada.
    let rc = unsafe { RegDeleteValueW(chave.0, nome.as_ptr()) };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    verificar(rc)
}

/// Apaga uma subchave e tudo o que está dentro dela. Só usar em chaves que são nossas.
fn apagar_arvore(raiz: HKEY, subchave: &str) -> io::Result<()> {
    let sub = wide(subchave);
    // SAFETY: `sub` é UTF-16 com NUL e vive durante a chamada.
    let rc = unsafe { RegDeleteTreeW(raiz, sub.as_ptr()) };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    verificar(rc)
}

/// Tipos de texto aceitos ao ler: `REG_SZ` e `REG_EXPAND_SZ` (outro programa pode ter gravado a
/// associação assim). Com `RRF_NOEXPAND` o caminho com `%VAR%` volta como está.
const TIPOS_DE_TEXTO: u32 = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;

/// Lê um valor de texto. `None` se a chave ou o valor não existirem.
fn ler_texto(raiz: HKEY, subchave: &str, nome: &str) -> io::Result<Option<String>> {
    let sub = wide(subchave);
    let nome = wide(nome);
    let mut tamanho: u32 = 0;
    // SAFETY: sem `pvData`, a chamada só informa em `tamanho` quantos bytes o valor ocupa.
    let rc = unsafe {
        RegGetValueW(
            raiz,
            sub.as_ptr(),
            nome.as_ptr(),
            TIPOS_DE_TEXTO,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut tamanho,
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    verificar(rc)?;
    let mut dados = vec![0u16; (tamanho as usize).div_ceil(2).max(1)];
    let mut tamanho_lido = (dados.len() * 2) as u32;
    // SAFETY: `dados` tem `tamanho_lido` bytes; RegGetValueW não escreve além disso.
    let rc = unsafe {
        RegGetValueW(
            raiz,
            sub.as_ptr(),
            nome.as_ptr(),
            TIPOS_DE_TEXTO,
            ptr::null_mut(),
            dados.as_mut_ptr().cast(),
            &mut tamanho_lido,
        )
    };
    verificar(rc)?;
    let usados = (tamanho_lido as usize / 2).min(dados.len());
    let texto = String::from_utf16_lossy(&dados[..usados]);
    Ok(Some(texto.trim_end_matches('\0').to_string()))
}

/// Lê um valor DWORD. `None` se a chave ou o valor não existirem.
fn ler_dword(raiz: HKEY, subchave: &str, nome: &str) -> io::Result<Option<u32>> {
    let sub = wide(subchave);
    let nome = wide(nome);
    let mut valor: u32 = 0;
    let mut tamanho: u32 = 4;
    // SAFETY: `valor` tem 4 bytes e `tamanho` diz isso; RegGetValueW não escreve além disso.
    let rc = unsafe {
        RegGetValueW(
            raiz,
            sub.as_ptr(),
            nome.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut valor as *mut u32).cast(),
            &mut tamanho,
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    verificar(rc)?;
    Ok(Some(valor))
}

/// Grava a entrada em "Programas e Recursos" numa subchave (a de produção é `CHAVE_DESINSTALAR`).
fn registro_gravar_em(raiz: HKEY, subchave: &str, valores: &RegistroPrograma) -> io::Result<()> {
    let chave = criar_chave(raiz, subchave)?;
    gravar_texto(&chave, "DisplayName", &valores.nome)?;
    gravar_texto(&chave, "DisplayVersion", &valores.versao)?;
    gravar_texto(&chave, "Publisher", &valores.editor)?;
    gravar_texto(&chave, "InstallLocation", &valores.pasta)?;
    gravar_texto(&chave, "DisplayIcon", &valores.icone)?;
    gravar_texto(&chave, "UninstallString", &valores.desinstalar)?;
    gravar_texto(&chave, "ModifyPath", &valores.modificar)?;
    gravar_dword(&chave, "EstimatedSize", valores.tamanho_kb)?;
    gravar_dword(&chave, "NoRepair", 0)?;
    Ok(())
}

/// Lê a entrada em "Programas e Recursos" de uma subchave. `None` se ela não existir.
fn registro_ler_de(raiz: HKEY, subchave: &str) -> io::Result<Option<RegistroPrograma>> {
    let Some(nome) = ler_texto(raiz, subchave, "DisplayName")? else {
        return Ok(None);
    };
    let texto = |valor: &str| -> io::Result<String> {
        Ok(ler_texto(raiz, subchave, valor)?.unwrap_or_default())
    };
    Ok(Some(RegistroPrograma {
        nome,
        versao: texto("DisplayVersion")?,
        editor: texto("Publisher")?,
        pasta: texto("InstallLocation")?,
        icone: texto("DisplayIcon")?,
        desinstalar: texto("UninstallString")?,
        modificar: texto("ModifyPath")?,
        tamanho_kb: ler_dword(raiz, subchave, "EstimatedSize")?.unwrap_or(0),
    }))
}

/// O valor padrão de `.axarq` na base dada (`None` se vazio ou ausente).
fn ler_associacao(raiz: HKEY, base: &str) -> io::Result<Option<String>> {
    Ok(ler_texto(raiz, &format!(r"{base}\{EXTENSAO}"), "")?.filter(|v| !v.is_empty()))
}

/// Grava a associação `.axarq` -> ProgID -> comando. O ProgID é gravado antes da extensão, para
/// que a extensão nunca aponte para um tipo que não existe.
fn gravar_associacao(raiz: HKEY, base: &str, programa: &Path) -> io::Result<()> {
    let progid = format!(r"{base}\{PROGID}");

    let tipo = criar_chave(raiz, &progid)?;
    gravar_texto(&tipo, "", DESCRICAO_TIPO)?;
    let icone = criar_chave(raiz, &format!(r"{progid}\DefaultIcon"))?;
    gravar_texto(&icone, "", &icone_do_programa(programa))?;
    let comando = criar_chave(raiz, &format!(r"{progid}\shell\open\command"))?;
    gravar_texto(&comando, "", &comando_do_programa(programa))?;

    let extensao = criar_chave(raiz, &format!(r"{base}\{EXTENSAO}"))?;
    gravar_texto(&extensao, "", PROGID)?;
    Ok(())
}

/// O estado atual da associação: o valor de `.axarq` e o ProgID (padrão, ícone e comando), com
/// `None` para o que não existe. Guardado antes de mexer, para o desfazer voltar exatamente.
fn ler_estado_associacao(raiz: HKEY, base: &str) -> io::Result<EstadoAssociacao> {
    let extensao = ler_texto(raiz, &format!(r"{base}\{EXTENSAO}"), "")?;
    let progid = format!(r"{base}\{PROGID}");
    let progid = if abrir_chave(raiz, &progid, KEY_READ)?.is_some() {
        Some(EstadoProgid {
            descricao: ler_texto(raiz, &progid, "")?,
            icone: ler_texto(raiz, &format!(r"{progid}\DefaultIcon"), "")?,
            comando: ler_texto(raiz, &format!(r"{progid}\shell\open\command"), "")?,
        })
    } else {
        None
    };
    Ok(EstadoAssociacao { extensao, progid })
}

/// Volta a associação ao `estado` guardado. A extensão volta primeiro, para que nunca aponte para
/// um ProgID que já saiu. Um valor que não existia antes é apagado (e a subchave dele também).
fn restaurar_estado_associacao(
    raiz: HKEY,
    base: &str,
    estado: &EstadoAssociacao,
) -> io::Result<()> {
    let extensao = format!(r"{base}\{EXTENSAO}");
    match &estado.extensao {
        Some(valor) => gravar_texto(&criar_chave(raiz, &extensao)?, "", valor)?,
        None => {
            if let Some(chave) = abrir_chave(raiz, &extensao, KEY_SET_VALUE)? {
                apagar_valor(&chave, "")?;
            }
        }
    }

    let progid = format!(r"{base}\{PROGID}");
    let Some(atual) = &estado.progid else {
        return apagar_arvore(raiz, &progid);
    };
    let chave = criar_chave(raiz, &progid)?;
    match &atual.descricao {
        Some(valor) => gravar_texto(&chave, "", valor)?,
        None => apagar_valor(&chave, "")?,
    }
    // As subchaves que não existiam antes saem; as que existiam recebem o valor de volta.
    match &atual.icone {
        Some(valor) => gravar_texto(
            &criar_chave(raiz, &format!(r"{progid}\DefaultIcon"))?,
            "",
            valor,
        )?,
        None => apagar_arvore(raiz, &format!(r"{progid}\DefaultIcon"))?,
    }
    match &atual.comando {
        Some(valor) => gravar_texto(
            &criar_chave(raiz, &format!(r"{progid}\shell\open\command"))?,
            "",
            valor,
        )?,
        None => apagar_arvore(raiz, &format!(r"{progid}\shell\open\command"))?,
    }
    Ok(())
}

/// Se o comando do ProgID abre `programa`. Sem ProgID, ou com comando de outro programa, vale
/// `false`.
fn progid_abre(raiz: HKEY, base: &str, programa: &Path) -> io::Result<bool> {
    let comando = ler_texto(raiz, &format!(r"{base}\{PROGID}\shell\open\command"), "")?;
    Ok(comando
        .as_deref()
        .and_then(executavel_do_comando)
        .is_some_and(|exe| mesmo_caminho(&exe, &programa.display().to_string())))
}

/// Desfaz a associação, sem mexer no que não é nosso: a extensão só volta ao `anterior` se ainda
/// apontar para o nosso ProgID; o ProgID só sai se o `anterior` não for ele e se o comando dele
/// abrir `programa`.
fn restaurar_associacao(
    raiz: HKEY,
    base: &str,
    programa: &Path,
    anterior: Option<&str>,
) -> io::Result<()> {
    if ler_associacao(raiz, base)?.as_deref() == Some(PROGID) {
        let extensao = format!(r"{base}\{EXTENSAO}");
        match anterior {
            Some(valor) => {
                let chave = criar_chave(raiz, &extensao)?;
                gravar_texto(&chave, "", valor)?;
            }
            None => {
                // Só apaga o valor padrão; a chave `.axarq` pode ter outros valores ou subchaves.
                if let Some(chave) = abrir_chave(raiz, &extensao, KEY_SET_VALUE)? {
                    apagar_valor(&chave, "")?;
                }
            }
        }
    }
    if anterior != Some(PROGID) && progid_abre(raiz, base, programa)? {
        apagar_arvore(raiz, &format!(r"{base}\{PROGID}"))?;
    }
    Ok(())
}

/// Avisa o Explorador que as associações mudaram (sem isso, o ícone só muda após reiniciar).
fn avisar_associacao() {
    // SAFETY: a chamada não recebe ponteiros úteis (itens nulos); é só uma notificação.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            ptr::null(),
            ptr::null(),
        )
    };
}

/// Inicialização do COM neste thread. Desfaz (`CoUninitialize`) só o que ela mesma iniciou.
struct ComApartamento {
    precisa_sair: bool,
}

impl ComApartamento {
    fn iniciar() -> io::Result<Self> {
        // SAFETY: sem argumento reservado; o retorno diz se o COM foi iniciado por nós.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if hr.is_ok() {
            // S_OK ou S_FALSE (já estava iniciado no mesmo modo): precisa chamar CoUninitialize.
            Ok(ComApartamento { precisa_sair: true })
        } else if hr == RPC_E_CHANGED_MODE {
            // Já iniciado em outro modo por quem chamou: pode usar, mas não desfazer.
            Ok(ComApartamento {
                precisa_sair: false,
            })
        } else {
            Err(io::Error::other(format!("Falha ao iniciar o COM: {hr:?}")))
        }
    }
}

impl Drop for ComApartamento {
    fn drop(&mut self) {
        if self.precisa_sair {
            // SAFETY: cada CoInitializeEx que pediu a saída tem um CoUninitialize, neste thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Cria o `.lnk` com `IShellLinkW` e grava com `IPersistFile`.
fn criar_atalho(atalho: &Atalho) -> windows::core::Result<()> {
    let alvo = wide(atalho.alvo.as_os_str());
    let descricao = wide(&atalho.descricao);
    let pasta = wide(atalho.pasta_de_trabalho.as_os_str());
    let icone = wide(atalho.icone.as_os_str());
    let caminho = wide(atalho.caminho.as_os_str());

    // SAFETY: `ShellLink` é a classe COM do atalho; o COM já foi iniciado neste thread pelo
    // chamador. Os textos ficam vivos até o fim da função, e o objeto é liberado ao sair.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(alvo.as_ptr()))?;
        link.SetDescription(PCWSTR(descricao.as_ptr()))?;
        link.SetWorkingDirectory(PCWSTR(pasta.as_ptr()))?;
        link.SetIconLocation(PCWSTR(icone.as_ptr()), 0)?;
        let arquivo: IPersistFile = link.cast()?;
        arquivo.Save(PCWSTR(caminho.as_ptr()), true)?;
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::sistema::comando_do_programa;
    use std::os::windows::fs::OpenOptionsExt;

    /// Uma subchave de teste própria, apagada ao sair. Nunca toca a instalação real.
    struct SubchaveDeTeste(String);

    impl SubchaveDeTeste {
        fn nova(nome: &str) -> Self {
            Self(format!(
                r"Software\AxiordosArqTeste\{nome}-{}",
                std::process::id()
            ))
        }
    }

    impl Drop for SubchaveDeTeste {
        fn drop(&mut self) {
            let _ = apagar_arvore(HKEY_CURRENT_USER, &self.0);
        }
    }

    fn registro_de_teste() -> RegistroPrograma {
        RegistroPrograma {
            nome: "Axiordos Arq (teste) — ação".to_string(),
            versao: "0.0.0-teste".to_string(),
            editor: "Axiordos".to_string(),
            pasta: r"C:\Teste\Pasta com espaço".to_string(),
            icone: r"C:\Teste\axiordos-arq.exe".to_string(),
            desinstalar: r#""C:\Teste\manutencao.exe" --acao desinstalar"#.to_string(),
            modificar: r#""C:\Teste\manutencao.exe""#.to_string(),
            tamanho_kb: 1234,
        }
    }

    #[test]
    fn registro_grava_le_e_apaga_em_hkcu() {
        let teste = SubchaveDeTeste::nova("registro");
        assert_eq!(registro_ler_de(HKEY_CURRENT_USER, &teste.0).unwrap(), None);

        let valores = registro_de_teste();
        registro_gravar_em(HKEY_CURRENT_USER, &teste.0, &valores).unwrap();
        assert_eq!(
            registro_ler_de(HKEY_CURRENT_USER, &teste.0).unwrap(),
            Some(valores)
        );

        apagar_arvore(HKEY_CURRENT_USER, &teste.0).unwrap();
        assert_eq!(registro_ler_de(HKEY_CURRENT_USER, &teste.0).unwrap(), None);
    }

    #[test]
    fn associacao_grava_restaura_e_respeita_outro_programa() {
        let teste = SubchaveDeTeste::nova("classes");
        let base = format!(r"{}\Classes", teste.0);
        let exe = Path::new(r"C:\Teste\Pasta\axiordos-arq.exe");

        assert_eq!(ler_associacao(HKEY_CURRENT_USER, &base).unwrap(), None);
        gravar_associacao(HKEY_CURRENT_USER, &base, exe).unwrap();
        assert_eq!(
            ler_associacao(HKEY_CURRENT_USER, &base).unwrap().as_deref(),
            Some(PROGID)
        );

        // Restaurar com um anterior: a extensão volta, e o ProgID nosso sai.
        restaurar_associacao(HKEY_CURRENT_USER, &base, exe, Some("Outro.Programa")).unwrap();
        assert_eq!(
            ler_associacao(HKEY_CURRENT_USER, &base).unwrap().as_deref(),
            Some("Outro.Programa")
        );
        let progid = abrir_chave(HKEY_CURRENT_USER, &format!(r"{base}\{PROGID}"), KEY_READ);
        assert!(progid.unwrap().is_none());

        // Se a extensão já aponta para outro programa, a restauração não a mexe.
        restaurar_associacao(HKEY_CURRENT_USER, &base, exe, None).unwrap();
        assert_eq!(
            ler_associacao(HKEY_CURRENT_USER, &base).unwrap().as_deref(),
            Some("Outro.Programa")
        );
    }

    #[test]
    fn associacao_volta_o_progid_anterior_inteiro() {
        let teste = SubchaveDeTeste::nova("classes-estado");
        let base = format!(r"{}\Classes", teste.0);
        let antigo = Path::new(r"C:\Antiga\axiordos-arq.exe");
        let novo = Path::new(r"C:\Nova\axiordos-arq.exe");

        gravar_associacao(HKEY_CURRENT_USER, &base, antigo).unwrap();
        let antes = ler_estado_associacao(HKEY_CURRENT_USER, &base).unwrap();
        gravar_associacao(HKEY_CURRENT_USER, &base, novo).unwrap();
        assert_ne!(
            ler_estado_associacao(HKEY_CURRENT_USER, &base).unwrap(),
            antes
        );

        restaurar_estado_associacao(HKEY_CURRENT_USER, &base, &antes).unwrap();
        assert_eq!(
            ler_estado_associacao(HKEY_CURRENT_USER, &base).unwrap(),
            antes
        );
        let comando = ler_texto(
            HKEY_CURRENT_USER,
            &format!(r"{base}\{PROGID}\shell\open\command"),
            "",
        )
        .unwrap();
        assert_eq!(
            comando.as_deref(),
            Some(comando_do_programa(antigo).as_str())
        );
    }

    #[test]
    fn restaurar_nao_apaga_progid_de_outro_programa() {
        let teste = SubchaveDeTeste::nova("classes-outro");
        let base = format!(r"{}\Classes", teste.0);
        let outro = Path::new(r"C:\Outra\axiordos-arq.exe");
        let nosso = Path::new(r"C:\Nossa\axiordos-arq.exe");

        gravar_associacao(HKEY_CURRENT_USER, &base, outro).unwrap();
        restaurar_associacao(HKEY_CURRENT_USER, &base, nosso, None).unwrap();
        let progid = abrir_chave(HKEY_CURRENT_USER, &format!(r"{base}\{PROGID}"), KEY_READ);
        assert!(progid.unwrap().is_some());
    }

    #[test]
    fn atalho_cria_lnk_e_nao_sobrescreve() {
        let pasta = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let atalho = Atalho {
            caminho: pasta.path().join("Axiordos Arq de teste.lnk"),
            alvo: exe.clone(),
            descricao: "Atalho de teste".to_string(),
            pasta_de_trabalho: pasta.path().to_path_buf(),
            icone: exe,
        };

        SistemaWindows.atalho_criar(&atalho).unwrap();
        assert!(std::fs::metadata(&atalho.caminho).unwrap().len() > 0);

        let segunda = SistemaWindows.atalho_criar(&atalho).unwrap_err();
        assert_eq!(segunda.kind(), io::ErrorKind::AlreadyExists);
    }

    #[test]
    fn espaco_livre_aceita_pasta_que_ainda_nao_existe() {
        let pasta = tempfile::tempdir().unwrap();
        let nova = pasta.path().join("ainda-nao-existe");
        assert!(SistemaWindows.espaco_livre(&nova).unwrap() > 0);
    }

    #[test]
    fn programa_em_uso_detecta_arquivo_aberto_sem_compartilhar() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = pasta.path().join("programa.exe");
        assert!(!SistemaWindows.programa_em_uso(&arquivo).unwrap());

        std::fs::write(&arquivo, b"conteudo").unwrap();
        assert!(!SistemaWindows.programa_em_uso(&arquivo).unwrap());

        let aberto = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&arquivo)
            .unwrap();
        assert!(SistemaWindows.programa_em_uso(&arquivo).unwrap());
        drop(aberto);
        assert!(!SistemaWindows.programa_em_uso(&arquivo).unwrap());
    }

    #[test]
    fn versao_e_arquitetura() {
        assert!(!SistemaWindows.versao_do_windows().is_empty());
        assert_eq!(
            SistemaWindows.windows_de_64_bits(),
            cfg!(target_pointer_width = "64")
        );
    }
}
