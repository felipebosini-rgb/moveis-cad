//! O teto de memória do filho. No Windows é um *Job Object*: um grupo de processos com limites, do próprio
//! sistema. O filho entra nele antes de começar a ler, não passa do teto, e morre junto quando o programa
//! fecha a alça do grupo, inclusive numa queda.
//!
//! **Fora do Windows não há teto**: o `Teto` existe, mas não limita nada.
//!
//! É o único módulo da leitura com `unsafe`.

#[cfg(windows)]
pub use sistema::Teto;

#[cfg(windows)]
#[allow(unsafe_code)]
mod sistema {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::Child;
    use std::ptr::null;

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        QueryInformationJobObject, SetInformationJobObject,
    };

    /// O tamanho que as chamadas pedem junto com o ponteiro da estrutura.
    const TAMANHO: u32 = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;

    /// O grupo do filho. Soltar fecha a única alça, e o sistema encerra quem estiver dentro.
    pub struct Teto {
        grupo: OwnedHandle,
        limite: usize,
    }

    impl Teto {
        /// Cria o grupo com o limite de `bytes` por processo.
        pub fn novo(bytes: u64) -> io::Result<Self> {
            let limite = usize::try_from(bytes).unwrap_or(usize::MAX);
            // SAFETY: os dois ponteiros podem ser nulos: sem nome, e com a segurança padrão, em que a alça
            // não é herdada pelo filho (herdada, o grupo continuaria aberto depois da morte do programa).
            let alca = unsafe { CreateJobObjectW(null(), null()) };
            if alca.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a alça acabou de ser criada, é válida e ninguém mais a fecha.
            let grupo = unsafe { OwnedHandle::from_raw_handle(alca) };

            let mut limites = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            // O último evita a janela "o programa parou de funcionar" quando o filho cai.
            limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
            limites.ProcessMemoryLimit = limite;
            // SAFETY: a alça é válida, e o ponteiro e o tamanho são os da estrutura que a classe pede.
            let ok = unsafe {
                SetInformationJobObject(
                    grupo.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limites).cast::<c_void>(),
                    TAMANHO,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { grupo, limite })
        }

        /// Põe o filho no grupo. O filho ainda está à espera do sinal de começar.
        pub fn aplicar(&self, filho: &Child) -> io::Result<()> {
            // SAFETY: as duas alças são válidas durante a chamada: o grupo é nosso, e o `Child` é dono da
            // alça do processo.
            let ok = unsafe {
                AssignProcessToJobObject(self.grupo.as_raw_handle(), filho.as_raw_handle())
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Se o filho chegou a menos de um décimo do teto: uma queda assim é por falta de memória, mesmo
        /// que ele não tenha conseguido dizer (a pilha que não pôde crescer, por exemplo).
        pub fn encostou(&self) -> bool {
            let mut uso = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            // SAFETY: a alça é válida, o ponteiro e o tamanho são os da estrutura que a classe preenche, e o
            // último ponteiro pode ser nulo.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.grupo.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw mut uso).cast::<c_void>(),
                    TAMANHO,
                    std::ptr::null_mut(),
                )
            };
            ok != 0 && uso.PeakProcessMemoryUsed >= self.limite - self.limite / 10
        }
    }
}

/// Fora do Windows: sem teto.
#[cfg(not(windows))]
pub struct Teto;

#[cfg(not(windows))]
impl Teto {
    pub fn novo(_bytes: u64) -> std::io::Result<Self> {
        Ok(Self)
    }

    pub fn aplicar(&self, _filho: &std::process::Child) -> std::io::Result<()> {
        Ok(())
    }

    pub fn encostou(&self) -> bool {
        false
    }
}
