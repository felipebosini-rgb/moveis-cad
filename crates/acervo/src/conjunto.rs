//! Os pacotes do acervo instalados, como um conjunto só para o programa.
//!
//! O programa tem três pacotes: o principal (`acervo/`), o de objetos (`acervo-objetos/`) e o extra
//! (`acervo-extra/`, só objetos sob CC-BY-4.0, com crédito). [`Acervos`] junta os três: a lista, a busca
//! e a inserção veem os itens deles, na ordem Principal, Objetos e Extra. Um pacote ausente (não
//! instalado) ou estragado não derruba o outro: o estragado guarda o motivo, para a tela dizer por quê.
//!
//! Se um id existe em mais de um pacote, vale o primeiro na ordem (o de Objetos esconde o Extra, e o
//! Principal esconde os dois), sem aviso.

use std::fs;
use std::io;
use std::path::Path;

use crate::erro::ErroAcervo;
use crate::manifesto::{FORMATO, Item, Manifesto, Papel, TipoDePacote};
use crate::pasta::Acervo;

/// Estado de um pacote no conjunto.
#[derive(Debug, Clone, PartialEq)]
pub enum EstadoDoPacote {
    /// Não instalado: a pasta não existe ou não tem `acervo.json`. Sem aviso.
    Ausente,
    /// Lido e validado.
    Instalado(Acervo),
    /// Tem `acervo.json`, mas não passa (ou é de outro tipo). O texto é o motivo, em português.
    Estragado(String),
}

/// Os dois pacotes do acervo. Só [`Acervos::abrir`] e [`Acervos::de_pacote`] montam um, então quem tem um
/// `Acervos` tem pacotes já validados (ou o motivo de não estarem).
#[derive(Debug, Clone, PartialEq)]
pub struct Acervos {
    principal: EstadoDoPacote,
    objetos: EstadoDoPacote,
    extra: EstadoDoPacote,
}

impl Acervos {
    /// Abre os dois pacotes de sempre (sem o extra). `None` é pacote sem pasta (ausente). Nunca falha: cada
    /// pacote fica `Instalado`, `Ausente` ou `Estragado` (com o motivo).
    pub fn abrir(principal: Option<&Path>, objetos: Option<&Path>) -> Acervos {
        Acervos::abrir_com_extra(principal, objetos, None)
    }

    /// Abre os três pacotes. Mesma regra de [`Acervos::abrir`]; o extra, quando ausente, não aparece.
    pub fn abrir_com_extra(
        principal: Option<&Path>,
        objetos: Option<&Path>,
        extra: Option<&Path>,
    ) -> Acervos {
        Acervos {
            principal: abrir_pacote(principal, TipoDePacote::Principal),
            objetos: abrir_pacote(objetos, TipoDePacote::Objetos),
            extra: abrir_pacote(extra, TipoDePacote::Extra),
        }
    }

    /// Abre uma pasta de pacote (de qualquer tipo) e a põe no conjunto. Erro se a pasta não abre. Para testes
    /// e para quem tem uma pasta só; o programa usa [`Acervos::abrir`].
    pub fn abrir_um(pasta: &Path) -> Result<Acervos, ErroAcervo> {
        Ok(Acervos::de_pacote(Acervo::abrir(pasta)?))
    }

    /// Conjunto com um pacote já aberto (de qualquer tipo); o outro fica ausente. Para testes e para
    /// quem já tem um [`Acervo`] na mão.
    pub fn de_pacote(acervo: Acervo) -> Acervos {
        let mut conjunto = Acervos::vazio();
        match acervo.tipo() {
            TipoDePacote::Principal => conjunto.principal = EstadoDoPacote::Instalado(acervo),
            TipoDePacote::Objetos => conjunto.objetos = EstadoDoPacote::Instalado(acervo),
            TipoDePacote::Extra => conjunto.extra = EstadoDoPacote::Instalado(acervo),
        }
        conjunto
    }

    /// Conjunto sem nenhum pacote instalado.
    pub fn vazio() -> Acervos {
        Acervos {
            principal: EstadoDoPacote::Ausente,
            objetos: EstadoDoPacote::Ausente,
            extra: EstadoDoPacote::Ausente,
        }
    }

    /// Estado de um pacote.
    pub fn estado(&self, tipo: TipoDePacote) -> &EstadoDoPacote {
        match tipo {
            TipoDePacote::Principal => &self.principal,
            TipoDePacote::Objetos => &self.objetos,
            TipoDePacote::Extra => &self.extra,
        }
    }

    /// O pacote, se estiver instalado.
    pub fn instalado(&self, tipo: TipoDePacote) -> Option<&Acervo> {
        match self.estado(tipo) {
            EstadoDoPacote::Instalado(acervo) => Some(acervo),
            _ => None,
        }
    }

    /// Os pacotes instalados, na ordem Principal, Objetos e Extra.
    pub fn instalados(&self) -> impl Iterator<Item = (TipoDePacote, &Acervo)> {
        TipoDePacote::TODOS
            .into_iter()
            .filter_map(|tipo| self.instalado(tipo).map(|acervo| (tipo, acervo)))
    }

    /// Se algum pacote está instalado.
    pub fn ha_algum_instalado(&self) -> bool {
        self.instalados().next().is_some()
    }

    /// O item com este id (o do Principal, se os dois tiverem).
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.acervo_do_item(id).and_then(|acervo| acervo.item(id))
    }

    /// O pacote que traz o item `id` (o Principal, se os dois tiverem).
    pub fn acervo_do_item(&self, id: &str) -> Option<&Acervo> {
        self.instalados()
            .map(|(_, acervo)| acervo)
            .find(|acervo| acervo.item(id).is_some())
    }

    /// Todos os itens, sem repetição de id, na ordem Principal, Objetos e depois Extra.
    pub fn itens(&self) -> Vec<&Item> {
        let mut itens: Vec<&Item> = Vec::new();
        for (_, acervo) in self.instalados() {
            for item in &acervo.manifesto().itens {
                if !itens.iter().any(|visto| visto.id == item.id) {
                    itens.push(item);
                }
            }
        }
        itens
    }

    /// Quantos itens há no conjunto (sem repetição de id).
    pub fn total_de_itens(&self) -> usize {
        self.itens().len()
    }

    /// Cópia dos itens dos dois pacotes como um manifesto só, para quem só confere ids e categorias (a
    /// planilha do catálogo). Não serve para ler arquivos: use [`Acervos::ler_arquivo`].
    pub fn manifesto_unido(&self) -> Manifesto {
        Manifesto {
            formato: FORMATO,
            versao: "acervo-unido".into(),
            itens: self.itens().into_iter().cloned().collect(),
        }
    }

    /// Lê o primeiro arquivo do papel do item `id`, conferido contra o manifesto do pacote que o traz.
    pub fn ler_arquivo(&self, id: &str, papel: Papel) -> Result<Vec<u8>, ErroAcervo> {
        let acervo = self
            .acervo_do_item(id)
            .ok_or_else(|| ErroAcervo::Pasta(format!("não há item \"{id}\" no acervo")))?;
        acervo.ler_arquivo(id, papel)
    }
}

/// Abre um pacote de uma pasta, no tipo esperado. Pasta sem `acervo.json` é ausente; um `acervo.json` que
/// não passa, ou de outro tipo, é estragado com o motivo.
fn abrir_pacote(pasta: Option<&Path>, esperado: TipoDePacote) -> EstadoDoPacote {
    let Some(pasta) = pasta else {
        return EstadoDoPacote::Ausente;
    };
    if let Err(erro) = fs::symlink_metadata(pasta.join("acervo.json"))
        && erro.kind() == io::ErrorKind::NotFound
    {
        return EstadoDoPacote::Ausente;
    }
    match Acervo::abrir(pasta) {
        Ok(acervo) if acervo.tipo() == esperado => EstadoDoPacote::Instalado(acervo),
        Ok(acervo) => EstadoDoPacote::Estragado(format!(
            "a pasta {} traz um {} e deveria trazer {}",
            pasta.display(),
            acervo.tipo().rotulo(),
            esperado.rotulo()
        )),
        Err(erro) => EstadoDoPacote::Estragado(erro.to_string()),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tipo_pela_versao() {
        assert_eq!(
            TipoDePacote::da_versao("acervo-v1"),
            TipoDePacote::Principal
        );
        assert_eq!(
            TipoDePacote::da_versao("acervo-objetos-v1"),
            TipoDePacote::Objetos
        );
        // Só o prefixo inteiro conta: "acervo-objetos" sem o hífen final não é o pacote de objetos.
        assert_eq!(
            TipoDePacote::da_versao("acervo-objetos"),
            TipoDePacote::Principal
        );
    }

    #[test]
    fn tetos_e_pastas_por_tipo() {
        assert_eq!(TipoDePacote::Principal.teto_bytes(), 600 * 1024 * 1024);
        assert_eq!(TipoDePacote::Objetos.teto_bytes(), 400 * 1024 * 1024);
        assert_eq!(TipoDePacote::Principal.nome_da_pasta(), "acervo");
        assert_eq!(TipoDePacote::Objetos.nome_da_pasta(), "acervo-objetos");
    }

    #[test]
    fn pasta_ausente_ou_sem_manifesto_e_ausente_sem_aviso() {
        let vazia = tempfile::TempDir::new().expect("pasta temporária");
        let conjunto = Acervos::abrir(None, Some(vazia.path()));
        assert_eq!(
            conjunto.estado(TipoDePacote::Objetos),
            &EstadoDoPacote::Ausente
        );
        assert_eq!(
            conjunto.estado(TipoDePacote::Principal),
            &EstadoDoPacote::Ausente
        );
        assert!(!conjunto.ha_algum_instalado());
        assert_eq!(conjunto.total_de_itens(), 0);
    }

    #[test]
    fn manifesto_estragado_nao_derruba_o_outro_pacote() {
        let estragada = tempfile::TempDir::new().expect("pasta temporária");
        std::fs::write(estragada.path().join("acervo.json"), b"{ isto nao e json").expect("grava");
        let conjunto = Acervos::abrir(Some(estragada.path()), None);
        match conjunto.estado(TipoDePacote::Principal) {
            EstadoDoPacote::Estragado(motivo) => assert!(motivo.contains("JSON"), "{motivo}"),
            outro => panic!("esperava estragado, veio {outro:?}"),
        }
        assert_eq!(
            conjunto.estado(TipoDePacote::Objetos),
            &EstadoDoPacote::Ausente
        );
    }
}
