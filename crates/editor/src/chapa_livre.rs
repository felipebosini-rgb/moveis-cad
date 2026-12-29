//! A chapa livre (E1): o painel de uma chapa de móvel **sem receita**, como a que nasce ao virar
//! chapa o desenho livre. Aqui ficam os dados do painel e as contas que não mexem no projeto; o
//! que grava (material, veio, faxina) está em [`crate::sessao::chapa_livre`].

use modelo::{Chapa, Id, Material, Medida, Movel, TipoMaterial, Veio};

use crate::peca::Comum;
use crate::virar_chapa::{FOLGA_DA_ESPESSURA_MM, texto_da_medida};

/// O que o painel "Chapa livre" mostra para a seleção de chapas de um móvel sem receita.
pub struct PainelDaChapaLivre {
    pub movel: Id<Movel>,
    /// O nome da chapa (ou o texto do papel) quando é uma; "N chapas" quando são várias.
    pub titulo: String,
    /// "600 × 400 × 18 mm", ou vazio quando as chapas têm medidas diferentes.
    pub medidas: String,
    pub material: Comum<Id<Material>>,
    pub espessura: Comum<Medida>,
    /// Quantas das chapas selecionadas estão com material a definir.
    pub a_definir: usize,
    /// Os materiais de chapa que podem entrar: primeiro os da mesma espessura de todas as chapas.
    pub materiais: Vec<MaterialDaChapaLivre>,
    pub veio: Comum<Veio>,
    /// Alguma chapa tem material com veio: "Girar veio" faz sentido.
    pub pode_girar: bool,
    /// A fita de cada borda, na ordem C1, C2, L1, L2. `Diverge` quando as chapas têm fitas diferentes.
    pub fitas: [Comum<Option<Id<Material>>>; 4],
    /// Os materiais de fita: primeiro os que combinam com as chapas, depois os outros, por nome.
    pub opcoes_de_fita: Vec<(OrigemDaOpcao, String)>,
    pub chapas: Vec<Id<Chapa>>,
}

/// De onde vem uma opção da lista: um material que o projeto já tem, ou uma cópia do catálogo (que
/// só entra no projeto quando a opção é escolhida). A ordem é a de desempate: o projeto antes do
/// catálogo, depois o id ou o código.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum OrigemDaOpcao {
    Projeto(Id<Material>),
    Catalogo(String),
}

/// Um material da lista de troca.
pub struct MaterialDaChapaLivre {
    pub origem: OrigemDaOpcao,
    pub nome: String,
    pub espessura: Medida,
    /// A troca muda a espessura das chapas (o material não é da mesma espessura de todas).
    pub muda_espessura: bool,
}

/// O que uma ação da chapa livre fez: se mudou algo, e as frases de aviso para a tela.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ResultadoDaChapaLivre {
    pub mudou: bool,
    pub avisos: Vec<String>,
}

/// As espessuras são a mesma, dentro da folga do virar chapa.
pub fn mesma_espessura(a: Medida, b: Medida) -> bool {
    (a.mm() - b.mm()).abs() <= FOLGA_DA_ESPESSURA_MM + 1e-9
}

/// O material de chapa tem veio.
pub fn material_tem_veio(material: &Material) -> bool {
    matches!(material.tipo, TipoMaterial::Chapa { tem_veio: true, .. })
}

/// A fita combina com as chapas quando o `combina_com` dela é o código de cada uma. Sem chapa, não combina.
pub fn fita_combina(fita: &Material, codigos_das_chapas: &[&str]) -> bool {
    let TipoMaterial::Fita {
        combina_com: Some(codigo),
        ..
    } = &fita.tipo
    else {
        return false;
    };
    !codigos_das_chapas.is_empty() && codigos_das_chapas.iter().all(|c| *c == codigo.as_str())
}

/// O veio da chapa quando troca de material: sem veio no material, `Indiferente`; com veio,
/// `Indiferente` vira `Comprimento` e o resto fica como estava.
pub fn veio_ao_trocar(atual: Veio, material_tem_veio: bool) -> Veio {
    match (material_tem_veio, atual) {
        (false, _) => Veio::Indiferente,
        (true, Veio::Indiferente) => Veio::Comprimento,
        (true, veio) => veio,
    }
}

/// O veio girado: Comprimento e Largura trocam; `Indiferente` vira `Comprimento`.
pub fn veio_girado(veio: Veio) -> Veio {
    match veio {
        Veio::Comprimento => Veio::Largura,
        Veio::Largura | Veio::Indiferente => Veio::Comprimento,
    }
}

/// O título do painel: o nome da chapa, ou "N chapas".
pub fn titulo(chapas: &[&Chapa]) -> String {
    match chapas {
        [unica] => unica.nome_exibido().to_owned(),
        _ => format!("{} chapas", chapas.len()),
    }
}

/// "600 × 400 × 18 mm" quando todas têm as mesmas medidas; vazio quando divergem.
pub fn medidas(chapas: &[&Chapa]) -> String {
    let Some(primeira) = chapas.first() else {
        return String::new();
    };
    let iguais = chapas.iter().all(|c| {
        c.comprimento == primeira.comprimento
            && c.largura == primeira.largura
            && c.espessura == primeira.espessura
    });
    if !iguais {
        return String::new();
    }
    format!(
        "{} × {} × {} mm",
        texto_da_medida(primeira.comprimento),
        texto_da_medida(primeira.largura),
        texto_da_medida(primeira.espessura)
    )
}
