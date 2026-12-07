//! As tabelas de penas da empresa (etapa 6C): criar, duplicar, renomear, apagar, editar a pena de
//! uma cor, importar um `.ctb`, e ler e gravar o arquivo da configuração da empresa.
//!
//! O `cad2d::penas` define a tabela e o tipo serializável [`TabelasDaEmpresa`]; este módulo é a
//! **lógica da tela** de penas, sem tela e sem disco: o texto JSON entra e sai por
//! [`GerenciadorDeTabelas::de_texto`] e [`GerenciadorDeTabelas::para_texto`], e quem conhece a
//! pasta e grava o arquivo (de forma atômica) é o pacote `app` (`tabelas_disco`).
//!
//! # Regras
//!
//! - **As prontas não se editam** ("Axiordos ABNT", "Monocromática", "Cores do desenho"): para
//!   mudar uma, [`duplicar`](GerenciadorDeTabelas::duplicar) e editar a cópia. O nome das prontas é
//!   reservado.
//! - **Todo nome é único** (sem diferenciar maiúsculas e sem contar espaços nas pontas), entre as
//!   prontas e as da empresa. Ao criar, duplicar ou importar com um nome que já existe, o nome
//!   ganha " (2)", " (3)"...; ao renomear para um nome que existe, é recusado.
//! - **No máximo [`MAX_TABELAS_DA_EMPRESA`]** tabelas da empresa.
//! - Toda edição passa por [`TabelaDePenas::validar`]: uma pena que não vale (espessura fora de 0
//!   a 25 mm, cor com mais de 24 bits, intensidade acima de 100) é recusada e a tabela não muda.
//!
//! # Arquivo estragado
//!
//! [`GerenciadorDeTabelas::de_texto`] **nunca falha**: texto que não é JSON, JSON de outra forma,
//! tabela inválida e nome repetido viram **avisos** em português e o que não se aproveita é
//! descartado (as tabelas boas do mesmo arquivo ficam). Arquivo gigante (acima de
//! [`MAX_BYTES_DO_ARQUIVO`]) é ignorado inteiro. Quem lê do disco guarda uma cópia do arquivo
//! estragado antes de regravar (ver `app::tabelas_disco`).
//!
//! # O `.ctb`
//!
//! [`GerenciadorDeTabelas::importar_ctb`] lê os bytes com `cad2d::penas::ler_ctb` (que não entra em
//! pânico e limita tamanho, texto e profundidade) e devolve um [`RelatorioDaImportacao`] com os avisos
//! do leitor em português (penas ausentes, o que o `.ctb` tem e a tabela não usa), para a tela
//! mostrar. `.ctb` hostil dá `Err` com o motivo, e nada muda.

use cad2d::penas::{
    CorDaPena, ESPESSURA_MAXIMA_MM, EspessuraDaPena, MAX_TABELAS_DA_EMPRESA, NUMERO_DE_PENAS, Pena,
    TabelaDePenas, TabelasDaEmpresa, e_tabela_pronta, ler_ctb, tabela_padrao, tabelas_prontas,
};

/// O tamanho máximo do arquivo de tabelas que se lê (16 MiB): 64 tabelas de 255 penas cabem em
/// bem menos de 2 MiB.
pub const MAX_BYTES_DO_ARQUIVO: usize = 16 * 1024 * 1024;

/// O que a importação de um `.ctb` fez, para a tela mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelatorioDaImportacao {
    /// O nome com que a tabela entrou (o pedido, ou com " (2)" se já existia).
    pub nome: String,
    pub penas_lidas: usize,
    pub penas_ausentes: usize,
    /// O que o `.ctb` tem e as tabelas do programa não usam.
    pub ignorados: Vec<String>,
    /// Coisas estranhas que não impediram a leitura.
    pub avisos: Vec<String>,
}

impl RelatorioDaImportacao {
    /// Todas as linhas para a tela: um resumo e depois os avisos e os ignorados.
    pub fn linhas(&self) -> Vec<String> {
        let mut v = vec![format!(
            "Tabela «{}» importada: {} pena(s) lida(s), {} sem valor no arquivo (ficam como «do \
             objeto»).",
            self.nome, self.penas_lidas, self.penas_ausentes
        )];
        v.extend(self.avisos.iter().map(|a| format!("Aviso: {a}")));
        v.extend(self.ignorados.iter().map(|a| format!("Não usado: {a}")));
        v
    }
}

/// O que mudar numa pena: cada campo `Some` é trocado, os `None` ficam.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MudancaDePena {
    pub cor: Option<CorDaPena>,
    pub espessura: Option<EspessuraDaPena>,
    pub intensidade: Option<u8>,
}

/// De onde vem a tabela do nome pedido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeTabela {
    Pronta,
    DaEmpresa,
}

/// Uma linha da lista de tabelas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDaTabela {
    pub nome: String,
    pub descricao: String,
    pub tipo: TipoDeTabela,
}

impl LinhaDaTabela {
    /// As prontas não se editam.
    pub fn editavel(&self) -> bool {
        self.tipo == TipoDeTabela::DaEmpresa
    }
}

/// As tabelas de penas da empresa, com o que a tela de penas faz com elas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GerenciadorDeTabelas {
    empresa: TabelasDaEmpresa,
    /// Mudou desde a última [`tomar_para_gravar`](Self::tomar_para_gravar).
    alterado: bool,
}

fn mesmo(a: &str, b: &str) -> bool {
    modelo::mesmo_nome(a.trim(), b.trim())
}

impl GerenciadorDeTabelas {
    /// Sem tabelas da empresa (só as prontas).
    pub fn novo() -> Self {
        Self::default()
    }

    /// Lê o texto JSON da configuração. **Nunca falha**: devolve o que se aproveita e os avisos (em
    /// português) do que não. Ver o módulo.
    pub fn de_texto(texto: &str) -> (Self, Vec<String>) {
        let mut avisos = Vec::new();
        if texto.len() > MAX_BYTES_DO_ARQUIVO {
            avisos.push(format!(
                "O arquivo de tabelas de penas tem {} bytes (o máximo é {MAX_BYTES_DO_ARQUIVO}): foi \
                 ignorado, só as tabelas prontas estão disponíveis.",
                texto.len()
            ));
            return (Self::novo(), avisos);
        }
        if texto.trim().is_empty() {
            return (Self::novo(), avisos);
        }
        let valor: serde_json::Value = match serde_json::from_str(texto) {
            Ok(v) => v,
            Err(e) => {
                avisos.push(format!(
                    "O arquivo de tabelas de penas está estragado ({e}): só as tabelas prontas \
                     estão disponíveis. O arquivo foi guardado ao lado, sem perda."
                ));
                return (Self::novo(), avisos);
            }
        };
        let Some(lista) = valor.get("tabelas").and_then(|t| t.as_array()) else {
            avisos.push(
                "O arquivo de tabelas de penas não tem a lista «tabelas»: só as tabelas prontas \
                 estão disponíveis. O arquivo foi guardado ao lado, sem perda."
                    .to_owned(),
            );
            return (Self::novo(), avisos);
        };
        let mut g = Self::novo();
        for (i, item) in lista.iter().enumerate() {
            if g.empresa.tabelas.len() >= MAX_TABELAS_DA_EMPRESA {
                avisos.push(format!(
                    "Passou de {MAX_TABELAS_DA_EMPRESA} tabelas: as seguintes foram ignoradas."
                ));
                break;
            }
            let tabela: TabelaDePenas = match serde_json::from_value(item.clone()) {
                Ok(t) => t,
                Err(e) => {
                    avisos.push(format!("A tabela {} do arquivo foi ignorada ({e}).", i + 1));
                    continue;
                }
            };
            if let Err(e) = tabela.validar() {
                avisos.push(format!("A tabela «{}» foi ignorada ({e}).", tabela.nome));
                continue;
            }
            if e_tabela_pronta(&tabela.nome) {
                avisos.push(format!(
                    "A tabela «{}» foi ignorada: o nome é de uma tabela pronta.",
                    tabela.nome
                ));
                continue;
            }
            if g.existe(&tabela.nome) {
                avisos.push(format!(
                    "A tabela «{}» foi ignorada: o nome está repetido.",
                    tabela.nome
                ));
                continue;
            }
            g.empresa.tabelas.push(tabela);
        }
        (g, avisos)
    }

    /// O texto JSON da configuração (as tabelas da empresa).
    pub fn para_texto(&self) -> String {
        serde_json::to_string_pretty(&self.empresa)
            .unwrap_or_else(|_| "{\"tabelas\":[]}".to_owned())
    }

    /// Se mudou desde a última chamada, o texto para gravar (e zera a marca). `None`: nada a gravar.
    pub fn tomar_para_gravar(&mut self) -> Option<String> {
        if self.alterado {
            self.alterado = false;
            Some(self.para_texto())
        } else {
            None
        }
    }

    /// Mudou desde a última [`tomar_para_gravar`](Self::tomar_para_gravar)?
    pub fn alterado(&self) -> bool {
        self.alterado
    }

    /// Só as tabelas da empresa (para [`resolver_tabela`](cad2d::penas::resolver_tabela)).
    pub fn da_empresa(&self) -> &[TabelaDePenas] {
        &self.empresa.tabelas
    }

    /// As prontas e depois as da empresa, para a lista da tela.
    pub fn linhas(&self) -> Vec<LinhaDaTabela> {
        let prontas = tabelas_prontas().into_iter().map(|t| LinhaDaTabela {
            nome: t.nome,
            descricao: t.descricao,
            tipo: TipoDeTabela::Pronta,
        });
        let empresa = self.empresa.tabelas.iter().map(|t| LinhaDaTabela {
            nome: t.nome.clone(),
            descricao: t.descricao.clone(),
            tipo: TipoDeTabela::DaEmpresa,
        });
        prontas.chain(empresa).collect()
    }

    /// Existe uma tabela (pronta ou da empresa) com este nome?
    pub fn existe(&self, nome: &str) -> bool {
        e_tabela_pronta(nome) || self.empresa.tabelas.iter().any(|t| mesmo(&t.nome, nome))
    }

    /// A tabela pelo nome (pronta ou da empresa).
    pub fn obter(&self, nome: &str) -> Option<TabelaDePenas> {
        tabelas_prontas()
            .into_iter()
            .find(|t| mesmo(&t.nome, nome))
            .or_else(|| {
                self.empresa
                    .tabelas
                    .iter()
                    .find(|t| mesmo(&t.nome, nome))
                    .cloned()
            })
    }

    fn indice(&self, nome: &str) -> Option<usize> {
        self.empresa
            .tabelas
            .iter()
            .position(|t| mesmo(&t.nome, nome))
    }

    fn nome_livre(&self, pedido: &str) -> String {
        let base = pedido.trim();
        if !self.existe(base) {
            return base.to_owned();
        }
        (2..)
            .map(|k| format!("{base} ({k})"))
            .find(|n| !self.existe(n))
            .unwrap_or_else(|| base.to_owned())
    }

    fn conferir_nome(&self, nome: &str) -> Result<(), String> {
        let t = TabelaDePenas::uniforme(nome, "", Pena::DO_OBJETO);
        t.validar().map_err(|e| format!("Nome inválido: {e}."))
    }

    fn inserir(&mut self, t: TabelaDePenas) -> Result<String, String> {
        if self.empresa.tabelas.len() >= MAX_TABELAS_DA_EMPRESA {
            return Err(format!(
                "A empresa pode ter no máximo {MAX_TABELAS_DA_EMPRESA} tabelas de penas: apague \
                 alguma antes."
            ));
        }
        t.validar().map_err(|e| e.to_string())?;
        let nome = t.nome.clone();
        self.empresa.tabelas.push(t);
        self.alterado = true;
        Ok(nome)
    }

    /// Cria uma tabela nova, cópia da padrão ("Axiordos ABNT"), com este nome. Devolve o nome que
    /// ficou (com " (2)" se já existia).
    pub fn criar(&mut self, nome: &str) -> Result<String, String> {
        self.conferir_nome(nome)?;
        let mut t = tabela_padrao();
        t.nome = self.nome_livre(nome);
        t.descricao = String::new();
        self.inserir(t)
    }

    /// Duplica a tabela `origem` (pronta ou da empresa) com o nome `novo` (ou "`origem` (2)"...).
    pub fn duplicar(&mut self, origem: &str, novo: Option<&str>) -> Result<String, String> {
        let base = self
            .obter(origem)
            .ok_or_else(|| format!("A tabela «{origem}» não existe."))?;
        let pedido = novo
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(base.nome.as_str());
        self.conferir_nome(pedido)?;
        let mut t = base.clone();
        t.nome = self.nome_livre(pedido);
        self.inserir(t)
    }

    /// Renomeia uma tabela da empresa. As prontas não se renomeiam; o nome novo não pode existir.
    pub fn renomear(&mut self, nome: &str, novo: &str) -> Result<(), String> {
        let i = self.indice_editavel(nome)?;
        self.conferir_nome(novo)?;
        if !mesmo(nome, novo) && self.existe(novo) {
            return Err(format!("Já existe uma tabela chamada «{}».", novo.trim()));
        }
        self.empresa.tabelas[i].nome = novo.trim().to_owned();
        self.alterado = true;
        Ok(())
    }

    /// Muda a descrição de uma tabela da empresa.
    pub fn descrever(&mut self, nome: &str, descricao: &str) -> Result<(), String> {
        let i = self.indice_editavel(nome)?;
        let antes = std::mem::replace(&mut self.empresa.tabelas[i].descricao, descricao.to_owned());
        if let Err(e) = self.empresa.tabelas[i].validar() {
            self.empresa.tabelas[i].descricao = antes;
            return Err(e.to_string());
        }
        self.alterado = true;
        Ok(())
    }

    /// Apaga uma tabela da empresa.
    pub fn apagar(&mut self, nome: &str) -> Result<(), String> {
        let i = self.indice_editavel(nome)?;
        self.empresa.tabelas.remove(i);
        self.alterado = true;
        Ok(())
    }

    fn indice_editavel(&self, nome: &str) -> Result<usize, String> {
        if e_tabela_pronta(nome) {
            return Err(format!(
                "«{}» é uma tabela pronta e não se edita: duplique-a e edite a cópia.",
                nome.trim()
            ));
        }
        self.indice(nome)
            .ok_or_else(|| format!("A tabela «{}» não existe.", nome.trim()))
    }

    /// Muda a pena da cor `aci` (de 1 a 255) de uma tabela da empresa. A tabela só muda se o
    /// resultado vale.
    pub fn editar_pena(
        &mut self,
        nome: &str,
        aci: usize,
        mudanca: MudancaDePena,
    ) -> Result<(), String> {
        self.editar_penas(nome, &[aci], mudanca)
    }

    /// Como [`editar_pena`](Self::editar_pena) para várias cores de uma vez (por exemplo, todas
    /// as de 1 a 7). Tudo ou nada.
    pub fn editar_penas(
        &mut self,
        nome: &str,
        acis: &[usize],
        mudanca: MudancaDePena,
    ) -> Result<(), String> {
        let i = self.indice_editavel(nome)?;
        if let Some(ruim) = acis.iter().find(|a| !(1..=NUMERO_DE_PENAS).contains(*a)) {
            return Err(format!(
                "A cor {ruim} não existe (de 1 a {NUMERO_DE_PENAS})."
            ));
        }
        if let Some(EspessuraDaPena::Mm(mm)) = mudanca.espessura
            && !(mm.is_finite() && (0.0..=ESPESSURA_MAXIMA_MM).contains(&mm))
        {
            return Err(format!(
                "Espessura fora do permitido (de 0 a {ESPESSURA_MAXIMA_MM} mm)."
            ));
        }
        let mut nova = self.empresa.tabelas[i].clone();
        for &a in acis {
            let p = &mut nova.penas[a - 1];
            if let Some(c) = mudanca.cor {
                p.cor = c;
            }
            if let Some(e) = mudanca.espessura {
                p.espessura = e;
            }
            if let Some(n) = mudanca.intensidade {
                p.intensidade = n;
            }
        }
        nova.validar().map_err(|e| e.to_string())?;
        if nova != self.empresa.tabelas[i] {
            self.empresa.tabelas[i] = nova;
            self.alterado = true;
        }
        Ok(())
    }

    /// Importa os bytes de um `.ctb` do AutoCAD como tabela da empresa de nome `nome`. Devolve o
    /// relatório (para a tela mostrar os avisos do leitor). `.ctb` ruim: `Err` com o motivo, e
    /// nada muda.
    pub fn importar_ctb(
        &mut self,
        bytes: &[u8],
        nome: &str,
    ) -> Result<RelatorioDaImportacao, String> {
        self.conferir_nome(nome)?;
        let leitura =
            ler_ctb(bytes, nome.trim()).map_err(|e| format!("Não deu para ler o .ctb: {e}."))?;
        let mut tabela = leitura.tabela;
        tabela.nome = self.nome_livre(nome);
        let nome_final = self.inserir(tabela)?;
        let r = leitura.relatorio;
        Ok(RelatorioDaImportacao {
            nome: nome_final,
            penas_lidas: r.penas_lidas,
            penas_ausentes: r.penas_ausentes,
            ignorados: r.ignorados,
            avisos: r.avisos,
        })
    }
}

// ---------------------------------------------------------------------------------------
// Texto das penas (a tela edita texto)
// ---------------------------------------------------------------------------------------

/// A cor da pena em texto: `do objeto` ou `#RRGGBB`.
pub fn texto_da_cor(c: CorDaPena) -> String {
    match c {
        CorDaPena::DoObjeto => "do objeto".to_owned(),
        CorDaPena::Fixa(v) => format!("#{:06X}", v & 0xFF_FFFF),
    }
}

/// A cor digitada: `do objeto` (ou `objeto`), `preto`, ou `#RRGGBB` / `RRGGBB`.
pub fn cor_de_texto(t: &str) -> Result<CorDaPena, String> {
    let n = t.trim().to_lowercase();
    match n.as_str() {
        "do objeto" | "objeto" => return Ok(CorDaPena::DoObjeto),
        "preto" => return Ok(CorDaPena::PRETO),
        _ => {}
    }
    let hex = n.strip_prefix('#').unwrap_or(&n);
    if hex.len() == 6
        && hex.chars().all(|c| c.is_ascii_hexdigit())
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return Ok(CorDaPena::Fixa(v));
    }
    Err(format!(
        "«{}» não é uma cor: use #RRGGBB, «preto» ou «do objeto».",
        t.trim()
    ))
}

/// A espessura da pena em texto: `do objeto`, `série ABNT` ou `0,35 mm`.
pub fn texto_da_espessura(e: EspessuraDaPena) -> String {
    match e {
        EspessuraDaPena::DoObjeto => "do objeto".to_owned(),
        EspessuraDaPena::DoObjetoNaSerieAbnt => "série ABNT".to_owned(),
        EspessuraDaPena::Mm(v) => format!("{} mm", format!("{v}").replace('.', ",")),
    }
}

/// A espessura digitada: `do objeto`, `abnt` / `série abnt`, ou um número em mm (`0,35`,
/// `0.35 mm`). De 0 a 25.
pub fn espessura_de_texto(t: &str) -> Result<EspessuraDaPena, String> {
    let n = t.trim().to_lowercase();
    match n.as_str() {
        "do objeto" | "objeto" => return Ok(EspessuraDaPena::DoObjeto),
        "abnt" | "série abnt" | "serie abnt" => return Ok(EspessuraDaPena::DoObjetoNaSerieAbnt),
        _ => {}
    }
    let numero = n.trim_end_matches("mm").trim().replace(',', ".");
    match numero.parse::<f64>() {
        Ok(v) if v.is_finite() && (0.0..=ESPESSURA_MAXIMA_MM).contains(&v) => {
            Ok(EspessuraDaPena::Mm(v))
        }
        _ => Err(format!(
            "«{}» não é uma espessura: use um número de 0 a {ESPESSURA_MAXIMA_MM} mm, «série ABNT» \
             ou «do objeto».",
            t.trim()
        )),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use cad2d::penas::{NOME_ABNT, NOME_MONOCROMATICA};

    #[test]
    fn criar_duplicar_renomear_apagar() {
        let mut g = GerenciadorDeTabelas::novo();
        assert_eq!(g.criar("Executivo").unwrap(), "Executivo");
        // Nome repetido ganha número, sem diferenciar maiúsculas.
        assert_eq!(g.criar("executivo").unwrap(), "executivo (2)");
        // O nome de uma pronta também.
        assert_eq!(g.criar(NOME_ABNT).unwrap(), format!("{NOME_ABNT} (2)"));
        assert_eq!(
            g.duplicar(NOME_MONOCROMATICA, Some("Mono 2")).unwrap(),
            "Mono 2"
        );
        assert!(g.obter("mono 2").is_some());
        g.renomear("Mono 2", "Mono").unwrap();
        assert!(g.existe("Mono") && !g.existe("Mono 2"));
        assert!(g.renomear("Mono", "Executivo").is_err());
        g.renomear("Mono", "MONO").unwrap(); // só a caixa
        g.apagar("MONO").unwrap();
        assert!(!g.existe("Mono"));
        assert!(g.apagar("Mono").is_err());
        assert!(g.alterado());
        assert_eq!(g.linhas().iter().filter(|l| !l.editavel()).count(), 3);
    }

    #[test]
    fn as_prontas_nao_se_editam() {
        let mut g = GerenciadorDeTabelas::novo();
        for r in [
            g.renomear(NOME_ABNT, "X"),
            g.apagar(NOME_ABNT),
            g.editar_pena(NOME_ABNT, 1, MudancaDePena::default()),
            g.descrever(NOME_MONOCROMATICA, "x"),
        ] {
            let e = r.unwrap_err();
            assert!(e.contains("pronta"), "{e}");
        }
        assert!(!g.alterado());
    }

    #[test]
    fn editar_pena_valida_e_e_tudo_ou_nada() {
        let mut g = GerenciadorDeTabelas::novo();
        g.criar("T").unwrap();
        let _ = g.tomar_para_gravar();
        g.editar_pena(
            "T",
            7,
            MudancaDePena {
                cor: Some(CorDaPena::Fixa(0x336699)),
                espessura: Some(EspessuraDaPena::Mm(0.35)),
                intensidade: Some(50),
            },
        )
        .unwrap();
        let p = g.obter("T").unwrap().penas[6];
        assert_eq!(
            (p.cor, p.espessura, p.intensidade),
            (CorDaPena::Fixa(0x336699), EspessuraDaPena::Mm(0.35), 50)
        );
        let antes = g.obter("T").unwrap();
        for ruim in [
            MudancaDePena {
                espessura: Some(EspessuraDaPena::Mm(-1.0)),
                ..Default::default()
            },
            MudancaDePena {
                espessura: Some(EspessuraDaPena::Mm(f64::NAN)),
                ..Default::default()
            },
            MudancaDePena {
                espessura: Some(EspessuraDaPena::Mm(26.0)),
                ..Default::default()
            },
            MudancaDePena {
                intensidade: Some(101),
                ..Default::default()
            },
            MudancaDePena {
                cor: Some(CorDaPena::Fixa(0x1000000)),
                ..Default::default()
            },
        ] {
            assert!(g.editar_penas("T", &[1, 2, 3], ruim).is_err());
        }
        assert!(
            g.editar_penas("T", &[1, 256], MudancaDePena::default())
                .is_err()
        );
        assert!(g.editar_penas("T", &[0], MudancaDePena::default()).is_err());
        assert_eq!(g.obter("T").unwrap(), antes, "recusa não muda nada");
        // Várias cores de uma vez.
        g.editar_penas(
            "T",
            &[1, 2, 3],
            MudancaDePena {
                intensidade: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(g.obter("T").unwrap().penas[2].intensidade, 0);
    }

    #[test]
    fn ida_e_volta_do_texto_e_marca_de_gravacao() {
        let mut g = GerenciadorDeTabelas::novo();
        g.criar("A").unwrap();
        g.criar("B").unwrap();
        let texto = g.tomar_para_gravar().expect("mudou");
        assert!(g.tomar_para_gravar().is_none(), "só uma vez");
        let (volta, avisos) = GerenciadorDeTabelas::de_texto(&texto);
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!(volta.da_empresa(), g.da_empresa());
        assert!(!volta.alterado());
    }

    #[test]
    fn arquivo_estragado_cai_nas_prontas_com_aviso_sem_panico() {
        for ruim in [
            "isto não é json",
            "{",
            "[]",
            "null",
            "{\"tabelas\": 5}",
            "{\"outra\": []}",
            &"x".repeat(100),
        ] {
            let (g, avisos) = GerenciadorDeTabelas::de_texto(ruim);
            assert!(g.da_empresa().is_empty(), "{ruim}");
            assert!(!avisos.is_empty(), "{ruim}");
        }
        // Vazio: sem tabelas e sem aviso (arquivo ainda não existe).
        let (g, avisos) = GerenciadorDeTabelas::de_texto("  \n");
        assert!(g.da_empresa().is_empty() && avisos.is_empty());
        // Gigante: ignorado inteiro.
        let enorme = " ".repeat(MAX_BYTES_DO_ARQUIVO + 1);
        let (g, avisos) = GerenciadorDeTabelas::de_texto(&enorme);
        assert!(g.da_empresa().is_empty());
        assert!(avisos[0].contains("ignorado"));
    }

    #[test]
    fn aproveita_as_tabelas_boas_de_um_arquivo_com_defeito() {
        let mut g = GerenciadorDeTabelas::novo();
        g.criar("Boa").unwrap();
        g.criar("Ruim").unwrap();
        g.criar("Repetida").unwrap();
        let mut valor: serde_json::Value = serde_json::from_str(&g.para_texto()).unwrap();
        let tabelas = valor["tabelas"].as_array_mut().unwrap();
        // A "Ruim" com espessura fora; uma de forma errada; a "Repetida" duas vezes; uma pronta.
        tabelas[1]["penas"][0]["espessura"] = serde_json::json!({"mm": 99.0});
        let repetida = tabelas[2].clone();
        tabelas.push(repetida);
        tabelas.push(serde_json::json!({"nome": 5}));
        let mut pronta = tabelas[0].clone();
        pronta["nome"] = serde_json::json!("monocromática");
        tabelas.push(pronta);
        let (lido, avisos) = GerenciadorDeTabelas::de_texto(&valor.to_string());
        let nomes: Vec<_> = lido.da_empresa().iter().map(|t| t.nome.as_str()).collect();
        assert_eq!(nomes, vec!["Boa", "Repetida"]);
        assert_eq!(avisos.len(), 4, "{avisos:?}");
    }

    #[test]
    fn teto_de_tabelas_da_empresa() {
        let mut g = GerenciadorDeTabelas::novo();
        for k in 0..MAX_TABELAS_DA_EMPRESA {
            g.criar(&format!("T{k}")).unwrap();
        }
        let e = g.criar("Demais").unwrap_err();
        assert!(e.contains("no máximo"), "{e}");
        assert_eq!(g.da_empresa().len(), MAX_TABELAS_DA_EMPRESA);
    }

    #[test]
    fn nome_invalido_e_recusado() {
        let mut g = GerenciadorDeTabelas::novo();
        for ruim in ["", "   ", "a\nb", &"x".repeat(500)] {
            assert!(g.criar(ruim).is_err(), "{ruim:?}");
        }
        assert!(g.da_empresa().is_empty());
    }

    #[test]
    fn texto_das_penas_ida_e_volta() {
        for c in [
            CorDaPena::DoObjeto,
            CorDaPena::PRETO,
            CorDaPena::Fixa(0xFF8000),
        ] {
            assert_eq!(cor_de_texto(&texto_da_cor(c)).unwrap(), c);
        }
        for e in [
            EspessuraDaPena::DoObjeto,
            EspessuraDaPena::DoObjetoNaSerieAbnt,
            EspessuraDaPena::Mm(0.35),
            EspessuraDaPena::Mm(2.0),
        ] {
            assert_eq!(espessura_de_texto(&texto_da_espessura(e)).unwrap(), e);
        }
        assert_eq!(espessura_de_texto("0,5").unwrap(), EspessuraDaPena::Mm(0.5));
        assert!(espessura_de_texto("26").is_err());
        assert!(espessura_de_texto("-1").is_err());
        assert!(espessura_de_texto("nan").is_err());
        assert!(cor_de_texto("vermelho").is_err());
        assert!(cor_de_texto("#12345").is_err());
        assert!(cor_de_texto("#GGGGGG").is_err());
    }
}
