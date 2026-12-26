//! O que a tela de importação diz só do projeto do Revit (`.rvt`): o quanto confiar na versão, o que está a
//! conferir, o que pode faltar e o que fazer quando não dá para ler. Só existe com a chave `rvt`. O resto da
//! tela é o do IFC (`ifc_ui`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;

use editor::{Conversao, ObjetoAConferir, SuspeitaDoRevit};
use leitor_rvt::{MotivoDeConferir, Relatorio};
use modelo::{MotivoAConferir, NomeTabela, PREFIXO_A_CONFERIR};

use crate::ifc_ui::Textos;
use crate::leitura_rvt::{Falha, Versao, versao};

/// O que o título da tela diz que o arquivo é.
pub const ORIGEM: &str = "projeto do Revit";
/// O texto da tela enquanto o filho lê.
pub const ENQUANTO_LE: &str = "Um projeto grande pode levar alguns minutos. Você pode cancelar quando quiser: nada entra no projeto antes de você confirmar.";
/// Vale para toda versão que o programa lê.
const EM_TESTE: &str = "Leitura do Revit em teste: confira as medidas antes de orçar ou cortar.";
/// O caminho que sempre existe.
const PASSOS_DO_IFC: &str = "Como trazer pelo IFC:\n1. No Revit, abra o projeto e vá em Arquivo > Exportar > IFC.\n2. Escolha IFC2x3 ou IFC4 e salve o arquivo.\n3. Aqui, traga o arquivo .ifc do mesmo jeito que você trouxe este.";
/// Quantos sinais de modelo incompleto a tela lista.
const SINAIS_NA_TELA: usize = 3;
/// O tipo IFC das paredes, como a conversão o escreve.
const TIPOS_DE_PAREDE: [&str; 3] = ["IFCWALL", "IFCWALLSTANDARDCASE", "IFCWALLELEMENTEDCASE"];

/// O que a tela guarda do relatório da leitura.
pub struct DadosDoRevit {
    ano: u32,
    versao: Versao,
    /// Os sinais de que o modelo pode estar incompleto.
    incompleto: Vec<String>,
    /// GlobalId das paredes que já vieram pelo desenho salvo do Revit, que não garante o comprimento.
    ja_em_malha: HashSet<String>,
}

impl DadosDoRevit {
    /// `None` se o programa não aceita a versão do projeto.
    pub fn do_relatorio(relatorio: &Relatorio) -> Option<Self> {
        Some(Self {
            ano: relatorio.ano,
            versao: versao(relatorio.ano)?,
            incompleto: relatorio.incompleto.clone(),
            ja_em_malha: relatorio
                .paredes_a_conferir
                .iter()
                .filter(|p| p.motivo == MotivoDeConferir::JaEmMalha && !p.global_id.is_empty())
                .map(|p| p.global_id.clone())
                .collect(),
        })
    }

    /// Põe nos textos do IFC os do Revit. `conversao` é a dos níveis escolhidos, e `a_conferir`, o que ela acrescenta à
    /// lista "A conferir" do projeto (`editor::novos_a_conferir`).
    pub fn completar(
        &self,
        textos: Textos,
        conversao: &Conversao,
        a_conferir: &[ObjetoAConferir],
    ) -> Textos {
        Textos {
            confianca: texto_da_versao(self.ano, self.versao),
            confianca_baixa: self.versao == Versao::NaoConferida,
            incompleto: self.texto_do_incompleto(),
            paredes: self.texto_das_paredes(conversao, a_conferir),
            ..textos
        }
    }

    fn texto_do_incompleto(&self) -> String {
        if self.incompleto.is_empty() {
            return String::new();
        }
        let mut texto = "O modelo pode estar incompleto:".to_string();
        for sinal in self.incompleto.iter().take(SINAIS_NA_TELA) {
            let _ = write!(texto, "\n· {sinal}");
        }
        if self.incompleto.len() > SINAIS_NA_TELA {
            let _ = write!(
                texto,
                "\n… e mais {}",
                self.incompleto.len() - SINAIS_NA_TELA
            );
        }
        texto
    }

    fn texto_das_paredes(&self, conversao: &Conversao, a_conferir: &[ObjetoAConferir]) -> String {
        let em_referencia: Vec<_> = conversao
            .referencias
            .iter()
            .filter(|r| TIPOS_DE_PAREDE.contains(&r.tipo_ifc.as_str()))
            .collect();
        let mut texto = format!(
            "Paredes: {}; {} como malha de referência.",
            contar(conversao.paredes.len(), "editável", "editáveis"),
            em_referencia.len(),
        );
        let pelo_desenho = em_referencia
            .iter()
            .filter(|r| self.ja_em_malha.contains(&r.global_id))
            .count();
        if pelo_desenho > 0 {
            let _ = write!(
                texto,
                "\nDas que entram como malha, {pelo_desenho} {} do último desenho salvo pelo Revit: comprimento não garantido.",
                if pelo_desenho == 1 { "vem" } else { "vêm" },
            );
        }
        let referencias: HashSet<_> = em_referencia.iter().map(|r| r.id.uuid()).collect();
        let (paredes, outros): (Vec<&ObjetoAConferir>, Vec<_>) = a_conferir.iter().partition(|a| {
            a.objeto.tabela == NomeTabela::Paredes || referencias.contains(&a.objeto.id)
        });
        for (nome, lista) in [("Paredes", paredes), ("Outros objetos", outros)] {
            let objetos: BTreeSet<_> = lista.iter().map(|a| a.objeto).collect();
            if objetos.is_empty() {
                continue;
            }
            let mut por_motivo: BTreeMap<MotivoAConferir, usize> = BTreeMap::new();
            for a in lista {
                *por_motivo.entry(a.motivo).or_default() += 1;
            }
            let _ = write!(texto, "\n{nome} a conferir: {}", objetos.len());
            for (motivo, vezes) in por_motivo {
                let _ = write!(
                    texto,
                    "\n· {}: {vezes} ({})",
                    nome_do_motivo(motivo),
                    motivo.explicacao()
                );
            }
        }
        if !a_conferir.is_empty() {
            let _ = write!(
                texto,
                "\nNa lista \"A conferir\" {} {}, um para cada objeto e motivo.",
                if a_conferir.len() == 1 {
                    "entra"
                } else {
                    "entram"
                },
                contar(a_conferir.len(), "item", "itens"),
            );
        }
        texto
    }
}

/// O motivo como a lista "A conferir" o chama, sem o começo que se repete.
fn nome_do_motivo(motivo: MotivoAConferir) -> &'static str {
    let etiqueta = motivo.etiqueta();
    etiqueta
        .strip_prefix(PREFIXO_A_CONFERIR)
        .unwrap_or(etiqueta)
}

fn contar(quantos: usize, um: &str, varios: &str) -> String {
    format!("{quantos} {}", if quantos == 1 { um } else { varios })
}

fn texto_da_versao(ano: u32, versao: Versao) -> String {
    match versao {
        Versao::EmTeste => format!("Projeto do Revit {ano}. {EM_TESTE}"),
        Versao::NaoConferida => format!(
            "Versão não conferida: este projeto é do Revit {ano}, e só o resultado do 2024 foi comparado com o do Revit. Pode faltar objeto e pode haver medida errada. Se puder, exporte o IFC no Revit e traga o IFC. {EM_TESTE}"
        ),
    }
}

/// O que a leitura mandou conferir, como a conversão recebe (a tabela está em `SuspeitaDoRevit`).
pub fn suspeitas(relatorio: &Relatorio) -> Vec<SuspeitaDoRevit> {
    let suspeita = |global_id: &str, motivo, diferenca_mm| SuspeitaDoRevit {
        global_id: global_id.to_owned(),
        motivo,
        diferenca_mm,
    };
    let aproximados = relatorio
        .aproximados
        .iter()
        .map(|a| suspeita(&a.global_id, MotivoAConferir::FormaEmCaixa, None));
    let paredes = relatorio.paredes_a_conferir.iter().filter_map(|p| {
        let (motivo, diferenca) = match p.motivo {
            MotivoDeConferir::AlturaOuEspessura => {
                (MotivoAConferir::AlturaOuEspessura, p.diferenca_mm)
            }
            MotivoDeConferir::Comprimento => (MotivoAConferir::Comprimento, p.diferenca_mm),
            MotivoDeConferir::SemMalha => (MotivoAConferir::SemDesenhoSalvo, None),
            // Já é o desenho do Revit, em referência: a tela diz que o comprimento não é garantido.
            MotivoDeConferir::JaEmMalha => return None,
        };
        Some(suspeita(&p.global_id, motivo, diferenca))
    });
    let divergentes = relatorio
        .paredes_com_malha_divergente
        .iter()
        .map(|id| suspeita(id, MotivoAConferir::AlturaOuEspessura, None));
    aproximados.chain(paredes).chain(divergentes).collect()
}

/// A faixa depois de importar. `a_conferir` é quantos itens esta importação pôs na lista, o mesmo número da prévia.
pub fn faixa(nome: &str, a_conferir: usize) -> String {
    match a_conferir {
        0 => format!("Importado: {nome}. {EM_TESTE}"),
        n => format!(
            "Importado: {nome}. {} {} na lista do menu Projeto > A conferir.",
            if n == 1 { "Entrou" } else { "Entraram" },
            contar(n, "item", "itens")
        ),
    }
}

/// A tela quando o projeto não foi lido.
#[derive(Debug, PartialEq, Eq)]
pub struct TelaDeFalha {
    pub titulo: String,
    pub texto: String,
    /// O passo a passo do IFC, quando ele resolve.
    pub passos: String,
    /// Para o suporte. Não tem nome nem caminho de arquivo.
    pub detalhe: String,
}

impl TelaDeFalha {
    fn nova(nome: &str, texto: String, passos: bool) -> Self {
        Self {
            titulo: format!("Não foi possível ler {nome}"),
            texto: format!("{texto} O projeto aberto continua igual."),
            passos: if passos { PASSOS_DO_IFC } else { "" }.to_string(),
            detalhe: String::new(),
        }
    }

    /// A leitura não entregou o projeto.
    pub fn da_leitura(nome: &str, falha: &Falha) -> Self {
        let texto = falha.to_string();
        // Cada mensagem já diz se o caminho é exportar o IFC (o arquivo que nem é do Revit não tem esse).
        let passos = texto.contains("IFC");
        let detalhe = falha
            .detalhe_tecnico()
            .map(|d| format!("Para o suporte: {d}"))
            .unwrap_or_default();
        Self {
            detalhe,
            ..Self::nova(nome, texto, passos)
        }
    }

    /// O programa não aceita a versão do Revit.
    pub fn da_versao(nome: &str, ano: u32) -> Self {
        Self::da_leitura(
            nome,
            &Falha::Recusada(leitor_rvt::Erro::VersaoNaoLida { ano }.to_string()),
        )
    }

    /// O filho leu o projeto, mas o IFC que ele escreveu não pôde ser convertido.
    pub fn da_conversao(nome: &str, motivo: &str) -> Self {
        let texto = "O projeto foi lido, mas não deu para montar as paredes e os ambientes dele.";
        Self {
            detalhe: format!("Para o suporte: {motivo}"),
            ..Self::nova(nome, texto.to_string(), true)
        }
    }
}

#[cfg(test)]
mod testes {
    use leitor_rvt::{Aproximado, ParedeAConferir};

    use super::*;

    fn relatorio(ano: u32) -> Relatorio {
        Relatorio {
            ano,
            ..Relatorio::default()
        }
    }

    fn a_conferir(motivo: MotivoDeConferir, mm: Option<u32>) -> ParedeAConferir {
        ParedeAConferir {
            global_id: format!("{motivo:?}"),
            motivo,
            diferenca_mm: mm,
        }
    }

    #[test]
    fn cada_versao_tem_o_seu_aviso_e_as_outras_sao_recusadas() {
        for ano in 2000..2040 {
            let dados = DadosDoRevit::do_relatorio(&relatorio(ano));
            let esperado = match ano {
                2024 => Some(false),
                2015..=2027 => Some(true),
                _ => None,
            };
            assert_eq!(
                dados.map(|d| d.versao == Versao::NaoConferida),
                esperado,
                "{ano}"
            );
        }
        let em_teste = texto_da_versao(2024, Versao::EmTeste);
        let nao_conferida = texto_da_versao(2019, Versao::NaoConferida);
        assert_eq!(
            em_teste,
            "Projeto do Revit 2024. Leitura do Revit em teste: confira as medidas antes de orçar ou cortar."
        );
        assert!(
            nao_conferida.starts_with("Versão não conferida") && nao_conferida.contains("2019")
        );
        assert!(nao_conferida.ends_with(EM_TESTE));

        let recusa = TelaDeFalha::da_versao("casa.rvt", 2011);
        assert!(recusa.texto.contains("2011"));
        assert!(recusa.passos.contains("Arquivo > Exportar > IFC"));
    }

    /// A tabela de `SuspeitaDoRevit`, linha por linha.
    #[test]
    fn as_suspeitas_seguem_a_tabela() {
        let relatorio = Relatorio {
            aproximados: vec![Aproximado {
                global_id: "caixa".into(),
                tipo: "IfcSlab".into(),
                motivo: "x".into(),
            }],
            paredes_a_conferir: vec![
                a_conferir(MotivoDeConferir::AlturaOuEspessura, Some(12)),
                a_conferir(MotivoDeConferir::Comprimento, Some(30)),
                a_conferir(MotivoDeConferir::SemMalha, None),
                a_conferir(MotivoDeConferir::JaEmMalha, None),
            ],
            paredes_com_malha_divergente: vec!["divergente".into()],
            ..relatorio(2024)
        };
        let lista: Vec<_> = suspeitas(&relatorio)
            .into_iter()
            .map(|s| (s.global_id, s.motivo, s.diferenca_mm))
            .collect();
        use MotivoAConferir as M;
        assert_eq!(
            lista,
            [
                ("caixa".to_string(), M::FormaEmCaixa, None),
                ("AlturaOuEspessura".into(), M::AlturaOuEspessura, Some(12)),
                ("Comprimento".into(), M::Comprimento, Some(30)),
                ("SemMalha".into(), M::SemDesenhoSalvo, None),
                ("divergente".into(), M::AlturaOuEspessura, None),
            ]
        );
    }

    #[test]
    fn as_paredes_se_contam_por_destino_e_por_motivo() {
        use modelo::{Id, IdQualquer, Parede, Uuid};
        let _vez = crate::ifc_ui::testes::vez();
        let mut conversao = editor::ler_ifc_do_revit(IFC_MINIMO.into(), Vec::new()).unwrap();
        let ambiente = Id::novo();
        let referencia = |n: u128, tipo: &str, global_id: &str| editor::ReferenciaLida {
            id: Id::de_uuid(Uuid::from_u128(n)),
            nome: "x".into(),
            tipo_ifc: tipo.into(),
            global_id: global_id.into(),
            ambiente,
            posicao: modelo::Transformacao::identidade(),
            glb: std::sync::Arc::from(&b""[..]),
            agregador_nativo: None,
        };
        conversao.referencias = vec![
            referencia(1, "IFCWALL", "JaEmMalha"),
            referencia(2, "IFCWALLSTANDARDCASE", "outra"),
            // Uma laje com o mesmo motivo não é parede.
            referencia(3, "IFCSLAB", "JaEmMalha"),
        ];
        let marca = |tabela, n, motivo| ObjetoAConferir {
            objeto: IdQualquer {
                tabela,
                id: Uuid::from_u128(n),
            },
            motivo,
        };
        let parede = IdQualquer::de(Id::<Parede>::novo());
        conversao.a_conferir = vec![
            // Uma parede com dois motivos conta uma vez no total e uma em cada motivo.
            ObjetoAConferir {
                objeto: parede,
                motivo: MotivoAConferir::Comprimento,
            },
            ObjetoAConferir {
                objeto: parede,
                motivo: MotivoAConferir::PontaSimplificada,
            },
            marca(NomeTabela::Malhas, 2, MotivoAConferir::Comprimento),
            marca(NomeTabela::Malhas, 3, MotivoAConferir::FormaEmCaixa),
        ];
        let dados = DadosDoRevit::do_relatorio(&Relatorio {
            paredes_a_conferir: vec![a_conferir(MotivoDeConferir::JaEmMalha, None)],
            ..relatorio(2024)
        })
        .unwrap();
        assert_eq!(
            dados.texto_das_paredes(&conversao, &conversao.a_conferir),
            "Paredes: 0 editáveis; 2 como malha de referência.\n\
             Das que entram como malha, 1 vem do último desenho salvo pelo Revit: comprimento não garantido.\n\
             Paredes a conferir: 2\n\
             · comprimento: 2 (o comprimento calculado é diferente do último desenho salvo pelo Revit)\n\
             · ponta simplificada: 1 (a ponta em degrau ou inclinada entrou reta: confira o comprimento e o canto)\n\
             Outros objetos a conferir: 1\n\
             · forma em caixa: 1 (a forma não foi lida do Revit: entrou uma caixa no lugar dela)\n\
             Na lista \"A conferir\" entram 4 itens, um para cada objeto e motivo."
        );
        conversao.referencias.clear();
        conversao.a_conferir.clear();
        assert_eq!(
            dados.texto_das_paredes(&conversao, &conversao.a_conferir),
            "Paredes: 0 editáveis; 0 como malha de referência."
        );
    }

    /// Um IFC que abre e não tem nada.
    const IFC_MINIMO: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCPROJECT('0000000000000000000001',$,'x',$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn os_sinais_de_incompleto_cabem_na_tela() {
        let com = |n: usize| {
            DadosDoRevit::do_relatorio(&Relatorio {
                incompleto: (1..=n).map(|i| format!("sinal {i}")).collect(),
                ..relatorio(2024)
            })
            .unwrap()
            .texto_do_incompleto()
        };
        assert_eq!(com(0), "");
        assert_eq!(com(1), "O modelo pode estar incompleto:\n· sinal 1");
        assert!(com(3).ends_with("· sinal 3"));
        assert!(com(5).ends_with("· sinal 3\n… e mais 2"));
    }

    #[test]
    fn a_faixa_diz_quantos_e_onde() {
        assert_eq!(
            faixa("casa.rvt", 7),
            "Importado: casa.rvt. Entraram 7 itens na lista do menu Projeto > A conferir."
        );
        assert!(faixa("casa.rvt", 1).contains(" Entrou 1 item na lista"));
        assert!(faixa("casa.rvt", 0).ends_with(EM_TESTE));
    }

    /// A licença e o aviso que vão com o programa são, byte a byte, os do pacote publicado da `rvt`. A soma é a dos
    /// arquivos do pacote da versão que `crates/leitor_rvt/tests/licenca.rs` confere: subiu a versão, trocam as duas.
    #[test]
    fn a_licenca_e_o_aviso_da_rvt_sao_os_do_pacote() {
        for (arquivo, soma) in [
            (
                &include_bytes!("../../leitor_rvt/licencas/LICENSE-rvt.txt")[..],
                "695b2081d14e924747438aa1ca7afb59a0f32a5d0948aa52240e37e0fcf4baf1",
            ),
            (
                leitor_rvt::AVISO_DA_RVT.as_bytes(),
                "7c57ff2142c099c08a04cc5c45542124ade3b845e50573c3bf34c55c99c64af5",
            ),
        ] {
            assert_eq!(arquivo::hash_sha256(arquivo), soma);
        }
    }

    /// Quem não é projeto do Revit não tem o que exportar: o passo a passo só aparece quando resolve.
    #[test]
    fn o_passo_a_passo_so_aparece_quando_a_mensagem_o_pede() {
        let nao_e = Falha::Recusada(leitor_rvt::Erro::NaoERevit.to_string());
        assert_eq!(TelaDeFalha::da_leitura("x.rvt", &nao_e).passos, "");
        let parou = TelaDeFalha::da_leitura("x.rvt", &Falha::FaltouMemoria);
        assert!(parou.passos.starts_with("Como trazer pelo IFC"));
        assert_eq!(parou.detalhe, "");
    }
}
