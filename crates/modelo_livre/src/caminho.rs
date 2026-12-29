//! O caminho do Juntar: qual conta une as peças, a de hoje ou a nova (`uniao_exata`). No programa vale a de hoje e, se
//! ela recusa por não conseguir unir, a nova (`CAMINHO_PADRAO`); os testes trocam pela variável
//! `AXIORDOS_JUNTAR_CAMINHO` ou por `com_caminho`. Só a escolha, sem tela. Movido de `juntar.rs` (contrato 3a2).

use crate::juntar::ErroJuntar;
use crate::seguro::ErroLivre;

/// Qual conta une as peças.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Conta {
    Hoje,
    #[cfg(not(target_arch = "wasm32"))]
    Nova,
}

/// O caminho do Juntar. No programa vale o `CAMINHO_PADRAO`; os testes trocam por `com_caminho`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Caminho {
    /// Só a conta de hoje. Só os testes a escolhem (no programa vale `HojeDepoisNova`).
    SoHoje,
    /// Só a conta nova. Só os testes a escolhem (no programa vale `HojeDepoisNova`).
    SoNova,
    HojeDepoisNova,
}

/// Caminho do programa: no programa vale a de hoje e, se ela recusa por não conseguir unir, a nova (entrega 5).
#[cfg(not(target_arch = "wasm32"))]
const CAMINHO_PADRAO: Caminho = Caminho::HojeDepoisNova;

/// O caminho que vale nesta chamada: no wasm, só o de hoje; com a feature `casos`, o posto por `com_caminho`, senão a
/// variável `AXIORDOS_JUNTAR_CAMINHO` (`hoje`, `nova`, `hoje-e-nova`), senão o padrão.
#[cfg(target_arch = "wasm32")]
pub(crate) fn caminho() -> Caminho {
    Caminho::SoHoje
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "casos")))]
pub(crate) fn caminho() -> Caminho {
    CAMINHO_PADRAO
}

#[cfg(all(not(target_arch = "wasm32"), feature = "casos"))]
pub(crate) fn caminho() -> Caminho {
    if let Some(c) = CAMINHO_DO_TESTE.with(|c| c.get()) {
        return c;
    }
    match std::env::var("AXIORDOS_JUNTAR_CAMINHO") {
        Ok(v) => match v.as_str() {
            "hoje" => Caminho::SoHoje,
            "nova" => Caminho::SoNova,
            "hoje-e-nova" => Caminho::HojeDepoisNova,
            outro => panic!("AXIORDOS_JUNTAR_CAMINHO = {outro:?}: use hoje, nova ou hoje-e-nova"),
        },
        Err(_) => CAMINHO_PADRAO,
    }
}

#[cfg(feature = "casos")]
thread_local! {
    /// O caminho posto por `com_caminho` nesta thread (só os testes).
    static CAMINHO_DO_TESTE: std::cell::Cell<Option<Caminho>> = const { std::cell::Cell::new(None) };
}

/// Põe `c` como caminho do Juntar nesta thread, roda `f` e devolve o caminho anterior, mesmo se `f` entrar em pânico.
#[cfg(feature = "casos")]
pub fn com_caminho<T>(c: Caminho, f: impl FnOnce() -> T) -> T {
    struct Restaura(Option<Caminho>);
    impl Drop for Restaura {
        fn drop(&mut self) {
            CAMINHO_DO_TESTE.with(|x| x.set(self.0));
        }
    }
    let anterior = CAMINHO_DO_TESTE.with(|x| x.replace(Some(c)));
    let _guarda = Restaura(anterior);
    f()
}

#[cfg(feature = "casos")]
thread_local! {
    /// Se a primeira tentativa com cor do Juntar deve falhar nesta thread (só os testes; ver `com_falha_na_cor`).
    static FALHA_NA_COR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Põe a primeira tentativa com cor do Juntar para dar `SemPecaFechada` nesta thread, roda `f` e devolve o que ela der,
/// mesmo se `f` entrar em pânico (só os testes). Só vale onde há uma segunda tentativa, sem a cor (ver `juntar::unir`).
#[cfg(feature = "casos")]
pub fn com_falha_na_cor<T>(f: impl FnOnce() -> T) -> T {
    struct Restaura(bool);
    impl Drop for Restaura {
        fn drop(&mut self) {
            FALHA_NA_COR.with(|x| x.set(self.0));
        }
    }
    let anterior = FALHA_NA_COR.with(|x| x.replace(true));
    let _guarda = Restaura(anterior);
    f()
}

/// Se a primeira tentativa com cor deve falhar. Só com a feature `casos`; no programa, sempre falso.
#[cfg(feature = "casos")]
pub(crate) fn falha_na_cor() -> bool {
    FALHA_NA_COR.with(|x| x.get())
}

/// No programa, a primeira tentativa com cor nunca falha por gancho.
#[cfg(not(feature = "casos"))]
pub(crate) fn falha_na_cor() -> bool {
    false
}

#[cfg(feature = "casos")]
thread_local! {
    /// Quantas vezes a conta nova foi chamada nesta thread (só os testes).
    static CHAMADAS_DA_NOVA: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Zera o contador de chamadas da conta nova desta thread (só os testes).
#[cfg(feature = "casos")]
pub fn zerar_chamadas_da_nova() {
    CHAMADAS_DA_NOVA.with(|c| c.set(0));
}

/// Quantas vezes a conta nova foi chamada nesta thread desde o último zerar (só os testes).
#[cfg(feature = "casos")]
pub fn chamadas_da_nova() -> u32 {
    CHAMADAS_DA_NOVA.with(|c| c.get())
}

/// Conta uma chamada da conta nova nesta thread (só os testes).
#[cfg(feature = "casos")]
pub(crate) fn conta_chamada_da_nova() {
    CHAMADAS_DA_NOVA.with(|c| c.set(c.get() + 1));
}

#[cfg(feature = "casos")]
thread_local! {
    /// Quantas vezes a segunda tentativa, sem a cor, rodou nesta thread (só os testes).
    static SEGUNDAS_SEM_COR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Zera o contador de segundas tentativas sem cor desta thread (só os testes).
#[cfg(feature = "casos")]
pub fn zerar_segundas_sem_cor() {
    SEGUNDAS_SEM_COR.with(|c| c.set(0));
}

/// Quantas vezes a segunda tentativa, sem a cor, rodou nesta thread desde o último zerar (só os testes).
#[cfg(feature = "casos")]
pub fn segundas_sem_cor() -> u32 {
    SEGUNDAS_SEM_COR.with(|c| c.get())
}

/// Conta uma segunda tentativa sem a cor nesta thread (só os testes).
#[cfg(feature = "casos")]
pub(crate) fn conta_segunda_sem_cor() {
    SEGUNDAS_SEM_COR.with(|c| c.set(c.get() + 1));
}

/// No programa, a segunda tentativa sem a cor não é contada.
#[cfg(not(feature = "casos"))]
pub(crate) fn conta_segunda_sem_cor() {}

#[cfg(feature = "casos")]
thread_local! {
    /// Quantas sumidas foram conferidas nesta thread: (pela conta de hoje, pela nova) (só os testes).
    static SUMIDAS_CONFERIDAS: std::cell::Cell<(u32, u32)> = const { std::cell::Cell::new((0, 0)) };
}

/// Zera o contador de sumidas conferidas desta thread (só os testes).
#[cfg(feature = "casos")]
pub fn zerar_sumidas_conferidas() {
    SUMIDAS_CONFERIDAS.with(|c| c.set((0, 0)));
}

/// Quantas sumidas foram conferidas nesta thread desde o último zerar: (pela conta de hoje, pela nova) (só os testes).
#[cfg(feature = "casos")]
pub fn sumidas_conferidas() -> (u32, u32) {
    SUMIDAS_CONFERIDAS.with(|c| c.get())
}

/// Conta uma sumida conferida pela conta `conta` nesta thread (só os testes).
#[cfg(feature = "casos")]
pub(crate) fn conta_sumida_conferida(conta: Conta) {
    SUMIDAS_CONFERIDAS.with(|c| {
        let (de_hoje, da_nova) = c.get();
        c.set(match conta {
            Conta::Hoje => (de_hoje + 1, da_nova),
            #[cfg(not(target_arch = "wasm32"))]
            Conta::Nova => (de_hoje, da_nova + 1),
        });
    });
}

/// No programa, a sumida conferida não é contada.
#[cfg(not(feature = "casos"))]
pub(crate) fn conta_sumida_conferida(_conta: Conta) {}

/// A conta nova, ou a de hoje no wasm (onde a nova não existe).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn conta_nova() -> Conta {
    Conta::Nova
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn conta_nova() -> Conta {
    Conta::Hoje
}

/// Erros da conta de hoje que mandam a tentativa para a conta nova. Sem `_`: variante nova não compila sem decisão.
pub(crate) fn chama_a_nova(erro: &ErroJuntar) -> bool {
    match erro {
        ErroJuntar::SemPecaFechada | ErroJuntar::DetalheDemais => true,
        ErroJuntar::Livre(e) => match e {
            ErroLivre::FaceEstreita { .. }
            | ErroLivre::FaceDegenerada { .. }
            | ErroLivre::Interno(_) => true,
            ErroLivre::Operacao(_)
            | ErroLivre::PrazoEstourado
            | ErroLivre::NumeroInvalido
            | ErroLivre::ForaDoLimite { .. }
            | ErroLivre::ColocacaoInvalida { .. }
            | ErroLivre::SolidoAberto { .. }
            | ErroLivre::SolidoAvesso { .. }
            | ErroLivre::PecaDentroDeSi { .. }
            | ErroLivre::AninhamentoDemais { .. }
            | ErroLivre::ExpansaoGrande { .. }
            | ErroLivre::GrandeDemais { .. }
            | ErroLivre::Inconsistente(_)
            | ErroLivre::Geometria(_) => false,
        },
        ErroJuntar::MenosDeDuas
        | ErroJuntar::PecasDemais(_)
        | ErroJuntar::Bloqueada
        | ErroJuntar::PecaAberta
        | ErroJuntar::LinhaSolta
        | ErroJuntar::NaoEncosta
        | ErroJuntar::SoAresta
        | ErroJuntar::SoCanto
        | ErroJuntar::Fresta => false,
    }
}

/// Os ganchos desta thread, levados à thread da conta nova (que não os enxerga sozinha).
#[derive(Clone, Copy)]
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Ganchos {
    // Só os testes põem ganchos; no programa o struct não tem campo.
    #[cfg(feature = "casos")]
    falha_na_cor: bool,
    #[cfg(feature = "casos")]
    panico: bool,
    #[cfg(feature = "casos")]
    demora: Option<std::time::Duration>,
}

#[cfg(feature = "casos")]
thread_local! {
    /// Se a conta nova deve entrar em pânico nesta thread (só os testes; ver `com_panico_na_nova`).
    static PANICO_NA_NOVA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Quanto a conta nova dorme no começo nesta thread (só os testes; ver `com_demora_na_nova`).
    static DEMORA_NA_NOVA: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
}

/// Põe a conta nova em pânico nesta thread, roda `f` e devolve o que ele der, mesmo se `f` entrar em pânico (só os
/// testes).
#[cfg(feature = "casos")]
pub fn com_panico_na_nova<T>(f: impl FnOnce() -> T) -> T {
    struct Restaura(bool);
    impl Drop for Restaura {
        fn drop(&mut self) {
            PANICO_NA_NOVA.with(|x| x.set(self.0));
        }
    }
    let anterior = PANICO_NA_NOVA.with(|x| x.replace(true));
    let _guarda = Restaura(anterior);
    f()
}

/// Põe uma demora de `d` no começo da conta nova desta thread, sem olhar o prazo; roda `f` e devolve o que ele der (só
/// os testes).
#[cfg(feature = "casos")]
pub fn com_demora_na_nova<T>(d: std::time::Duration, f: impl FnOnce() -> T) -> T {
    struct Restaura(Option<std::time::Duration>);
    impl Drop for Restaura {
        fn drop(&mut self) {
            DEMORA_NA_NOVA.with(|x| x.set(self.0));
        }
    }
    let anterior = DEMORA_NA_NOVA.with(|x| x.replace(Some(d)));
    let _guarda = Restaura(anterior);
    f()
}

/// Os ganchos que valem nesta thread, para levar à thread da conta nova.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(feature = "casos")]
pub(crate) fn ganchos_da_nova() -> Ganchos {
    Ganchos {
        falha_na_cor: falha_na_cor(),
        panico: PANICO_NA_NOVA.with(|x| x.get()),
        demora: DEMORA_NA_NOVA.with(|x| x.get()),
    }
}

/// No programa, não há ganchos.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(feature = "casos"))]
pub(crate) fn ganchos_da_nova() -> Ganchos {
    Ganchos {}
}

/// Põe os ganchos na thread da conta nova; antes da conta, dorme a demora e entra em pânico se for o caso (só os testes).
#[cfg(not(target_arch = "wasm32"))]
#[cfg(feature = "casos")]
pub(crate) fn aplicar_ganchos(g: Ganchos) {
    FALHA_NA_COR.with(|x| x.set(g.falha_na_cor));
    if let Some(d) = g.demora {
        std::thread::sleep(d);
    }
    if g.panico {
        panic!("pânico de teste na conta nova");
    }
}

/// No programa, nada a aplicar.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(feature = "casos"))]
pub(crate) fn aplicar_ganchos(_g: Ganchos) {}

/// O que a thread da conta nova devolve a quem pediu: as segundas tentativas sem a cor e as sumidas conferidas (pela de
/// hoje, pela nova). Só os testes contam; no programa, zeros.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type Contagem = (u32, (u32, u32));

/// Quanto a thread da conta nova contou, para somar na thread de quem pediu.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(feature = "casos")]
pub(crate) fn contagem_da_thread() -> Contagem {
    (
        SEGUNDAS_SEM_COR.with(|c| c.get()),
        SUMIDAS_CONFERIDAS.with(|c| c.get()),
    )
}

/// No programa, não há contagem.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(feature = "casos"))]
pub(crate) fn contagem_da_thread() -> Contagem {
    (0, (0, 0))
}

/// Soma a contagem da thread da conta nova à desta thread (só os testes).
#[cfg(not(target_arch = "wasm32"))]
#[cfg(feature = "casos")]
pub(crate) fn somar_contagem((segundas, (de_hoje, da_nova)): Contagem) {
    SEGUNDAS_SEM_COR.with(|c| c.set(c.get() + segundas));
    SUMIDAS_CONFERIDAS.with(|c| {
        let (h, n) = c.get();
        c.set((h + de_hoje, n + da_nova));
    });
}

/// No programa, não há contagem.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(feature = "casos"))]
pub(crate) fn somar_contagem(_contagem: Contagem) {}

#[cfg(test)]
mod testes {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    #[test]
    fn chama_a_nova_nos_cinco_erros_da_conta_de_hoje() {
        let face = 7;
        let erros = [
            ErroJuntar::SemPecaFechada,
            ErroJuntar::DetalheDemais,
            ErroJuntar::Livre(ErroLivre::FaceEstreita { face, metros: 1e-9 }),
            ErroJuntar::Livre(ErroLivre::FaceDegenerada { face }),
            ErroJuntar::Livre(ErroLivre::Interno("erro de teste".to_string())),
        ];
        for erro in &erros {
            assert!(chama_a_nova(erro), "tinha de chamar a nova: {erro:?}");
        }
    }

    #[test]
    fn chama_a_nova_fica_falsa_nos_outros_erros() {
        let erros = [
            ErroJuntar::Fresta,
            ErroJuntar::NaoEncosta,
            ErroJuntar::SoAresta,
            ErroJuntar::SoCanto,
            ErroJuntar::PecaAberta,
            ErroJuntar::Bloqueada,
            ErroJuntar::LinhaSolta,
            ErroJuntar::MenosDeDuas,
            ErroJuntar::PecasDemais(81),
            ErroJuntar::Livre(ErroLivre::PrazoEstourado),
        ];
        for erro in &erros {
            assert!(!chama_a_nova(erro), "não tinha de chamar a nova: {erro:?}");
        }
    }

    #[cfg(feature = "casos")]
    #[test]
    fn com_caminho_volta_ao_anterior_depois_de_panico() {
        com_caminho(Caminho::SoHoje, || {
            let saiu = catch_unwind(AssertUnwindSafe(|| {
                com_caminho(Caminho::SoNova, || -> u32 { panic!("pânico de teste") })
            }));
            assert!(saiu.is_err());
            assert_eq!(caminho(), Caminho::SoHoje);
        });
    }
}
