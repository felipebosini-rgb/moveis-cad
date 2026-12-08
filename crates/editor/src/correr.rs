//! O **painel das portas de correr** (PR E): o que a pessoa vê de uma frente de correr (as
//! folhas, o trilho, as roldanas, o puxador, o comprimento do trilho e o espaço que ele ocupa) e
//! a leitura do que digita. **Sem tela.** Quem aplica no projeto e põe tudo num passo só de
//! desfazer é a [`Sessao`](crate::Sessao) (`sessao/correr.rs`); aqui estão os dados e as
//! contas, puras.
//!
//! # O que o painel mostra
//!
//! - As folhas, da esquerda para a direita: o tamanho pedido (fixo ou proporcional), a largura
//!   que o motor gerou (lida da **peça**, não recalculada) e o plano em que cada uma corre (o 0 é
//!   o de trás).
//! - O trilho, as roldanas e o puxador escolhidos, e as listas do projeto de onde escolher
//!   (filtradas pela regra certa).
//! - A montagem (por dentro ou por fora da caixa; [`Sessao::trocar_montagem`](crate::Sessao)).
//! - O comprimento do trilho (lido da ferragem gerada) e o espaço que ele ocupa: por dentro, o
//!   que tira do interior (`recuo_frontal + largura + folga do interior`); por fora, o quanto o
//!   tampo e a base avançam (`recuo_frontal + largura`).
//! - Os avisos: as pendências do motor sobre esta frente.
//!
//! # Como grava
//!
//! Cada ação troca as folhas **inteiras** da frente
//! ([`EdicaoDoMovel::FolhasDeCorrer`](crate::EdicaoDoMovel::FolhasDeCorrer)), num passo de
//! desfazer, "Mudar portas de correr de ...". Fica como está, sem gravar, se o pedido é igual ao
//! que já vale. Se o pedido faria surgir uma pendência nova da frente (folha estreita demais,
//! largura fixa que não cabe...), é recusado e nada muda.
//!
//! O que a regra do trilho diz (medidas, planos, fixação) **não** se edita aqui: está no item do
//! catálogo (proposta a conferir com a ficha técnica do fabricante).

use modelo::{Id, ItemFerragem, Medida, MontagemCorrer, Movel, Tamanho};

use crate::movel::ErroEdicao;

/// Qual frente de correr: o móvel e o número de nó da frente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CorrerRef {
    pub movel: Id<Movel>,
    /// O nó da frente de correr.
    pub frente: u32,
}

/// Uma folha da porta de correr, como o painel mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolhaNoPainel {
    /// A posição da folha, de 0 (a da esquerda).
    pub indice: usize,
    /// O que a receita guarda: largura fixa ou proporção.
    pub tamanho: Tamanho,
    /// A largura que o motor gerou (`None` se a folha não foi gerada; veja os avisos).
    pub largura_efetiva: Option<Medida>,
    /// O plano de correr da folha (0 = o de trás).
    pub plano: usize,
}

impl FolhaNoPainel {
    /// A largura é fixa (marca laranja, botão para soltar).
    pub fn fixa(&self) -> bool {
        matches!(self.tamanho, Tamanho::Fixo(_))
    }
}

/// Um item de ferragem do projeto para as listas do painel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDoPainel {
    pub id: Id<ItemFerragem>,
    pub nome: String,
}

/// Tudo o que o painel das portas de correr mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDasPortasDeCorrer {
    pub movel: Id<Movel>,
    pub trecho: usize,
    pub frente: u32,
    /// "Portas de correr, 2 folhas".
    pub titulo: String,
    pub montagem: MontagemCorrer,
    pub folhas: Vec<FolhaNoPainel>,
    pub trilho: Option<Id<ItemFerragem>>,
    pub roldanas: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
    /// Os itens do projeto com regra de trilho, em ordem de nome.
    pub trilhos_do_projeto: Vec<ItemDoPainel>,
    /// Os itens do projeto sem usinagem (roldanas), em ordem de nome.
    pub roldanas_do_projeto: Vec<ItemDoPainel>,
    /// Os puxadores do projeto, em ordem de nome.
    pub puxadores_do_projeto: Vec<ItemDoPainel>,
    /// O comprimento do trilho gerado (`None` sem trilho ou se o motor não o colocou).
    pub comprimento_trilho: Option<Medida>,
    /// O espaço que o trilho ocupa na frente da caixa (`None` sem trilho): por dentro, o que
    /// ele tira do interior (`recuo_frontal + largura + folga do interior`); por fora, o que o
    /// tampo e a base avançam para a frente (`recuo_frontal + largura`; o interior não muda).
    pub espaco_do_trilho: Option<Medida>,
    /// As pendências do motor sobre esta frente, em frases.
    pub avisos: Vec<String>,
}

/// O resultado de uma ação do painel das portas de correr.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultadoDoCorrer {
    /// O que o recálculo mudou (vazio se nada foi gravado).
    pub resultado: crate::ResultadoDaEdicao,
    /// Se algo foi gravado (um passo de desfazer). Falso quando já estava assim.
    pub mudou: bool,
}

/// Lê a largura de uma folha que se digitou ("72cm", "0,72m", "720" em mm), arredondada a
/// 0,1 mm (a do motor). Texto que não é medida e medida que não é positiva são recusados com a
/// frase.
pub fn ler_largura_da_folha(texto: &str) -> Result<Medida, ErroEdicao> {
    use crate::{ErroMedida, ler_medida};
    let mm = match ler_medida(texto) {
        Ok(mm) => mm,
        Err(ErroMedida::NaoPositiva) => {
            return Err(ErroEdicao::PortasDeCorrer(
                "a largura da folha precisa ser maior que zero".into(),
            ));
        }
        Err(e) => return Err(ErroEdicao::MedidaDigitada(e)),
    };
    let valor = Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or(ErroEdicao::MedidaDigitada(ErroMedida::Invalida))?;
    if valor <= Medida::ZERO {
        return Err(ErroEdicao::PortasDeCorrer(
            "a largura da folha precisa ser maior que zero".into(),
        ));
    }
    Ok(valor)
}

/// As larguras de `n` folhas iguais (todas proporcionais).
pub(crate) fn larguras_iguais(n: usize) -> Vec<Tamanho> {
    vec![Tamanho::Proporcao(1); n]
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    #[test]
    fn ler_largura_aceita_unidades() {
        assert_eq!(ler_largura_da_folha("720").unwrap(), mm(720));
        assert_eq!(ler_largura_da_folha("72cm").unwrap(), mm(720));
        assert_eq!(ler_largura_da_folha("0,72m").unwrap(), mm(720));
        assert_eq!(
            ler_largura_da_folha("72,04cm").unwrap(),
            Medida::de_decimos(7204)
        );
        // Arredonda a 0,1 mm.
        assert_eq!(ler_largura_da_folha("720,04").unwrap(), mm(720));
    }

    #[test]
    fn ler_largura_recusa_com_frase() {
        let e = ler_largura_da_folha("0").unwrap_err();
        assert!(e.to_string().contains("maior que zero"), "{e}");
        let e = ler_largura_da_folha("-5").unwrap_err();
        assert!(e.to_string().contains("maior que zero"), "{e}");
        assert!(ler_largura_da_folha("abc").is_err());
        assert!(ler_largura_da_folha("").is_err());
    }

    #[test]
    fn folhas_iniciais_seguem_a_montagem_e_as_folhas_do_padrao() {
        let mut padrao = modelo::PadraoConstrutivo::default();
        let f = crate::movel::folhas_iniciais(&padrao);
        assert_eq!(f.montagem, MontagemCorrer::Interna);
        assert_eq!(f.larguras, larguras_iguais(2));
        padrao.correr.montagem_padrao = MontagemCorrer::Externa;
        padrao.correr.folhas_padrao = 3;
        let f = crate::movel::folhas_iniciais(&padrao);
        assert_eq!(f.montagem, MontagemCorrer::Externa);
        assert_eq!(f.larguras, larguras_iguais(3));
        assert!(f.trilho.is_none() && f.roldanas.is_none());
    }

    #[test]
    fn larguras_iguais_sao_proporcoes_de_um() {
        assert_eq!(larguras_iguais(3), vec![Tamanho::Proporcao(1); 3]);
    }
}
