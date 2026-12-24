//! A tela do catálogo da empresa: o estado dela e a gravação do catálogo no disco.
//!
//! Toda a decisão (ler a planilha, conferir, calcular o que entra, muda e some) mora no pacote
//! `catalogo`; aqui só se guarda o que é da **tela** e do **disco**: o catálogo em uso, a
//! prévia pendente, os erros de uma planilha recusada. Nada disto toca no Slint, para dar para
//! testar sem janela; o espelho na interface fica em `main.rs`.
//!
//! O catálogo fica num arquivo `catalogo.json` ao lado da configuração do usuário (a mesma
//! pasta do programa), gravado por inteiro e trocado de uma vez (arquivo temporário e
//! renomear): uma queda no meio da gravação nunca deixa o catálogo pela metade.

use std::path::{Path, PathBuf};

use catalogo::empresa::{nome_do_sistema, texto_dos_codigos_externos};
use catalogo::{
    CatalogoDaEmpresa, ErroPlanilha, LinhaDeTabela, MedidaDaFicha, PlanilhaLida, Previa,
    RascunhoDeTabela, TipoDeItem, TipoDeTabela, exportar, fura, medidas_da_regra, modelo_em_branco,
    nova_conferencia, planilha, sujeito_da_quantidade, tabelas_da_regra,
};
use editor::{
    AlvoDaAtualizacao, CopiasNoProjeto, EnsaioDaAtualizacao, ErroEdicao, MotivoDeFora,
    MovelAtualizado, Sessao,
};
use modelo::{Conferencia, ItemFerragem, Material, RegraFuracao, TipoMaterial};

use crate::exportacao_ui::data_da_exportacao;
use crate::formato;

/// Nome do arquivo do catálogo na pasta do programa.
pub const ARQUIVO: &str = "catalogo.json";

/// O aviso de quando não há pasta de configuração (o catálogo vale só nesta sessão).
const AVISO_SEM_PASTA: &str =
    "Atenção: não há pasta de configuração, então o catálogo vale só nesta sessão.";

/// A recusa de marcar ou de levar ao projeto enquanto a edição das tabelas está aberta.
const EDICAO_ABERTA: &str = "Salve ou cancele a edição das tabelas antes.";

/// A recusa de marcar, de abrir as tabelas ou de levar ao projeto com a prévia da atualização aberta.
const ATUALIZACAO_ABERTA: &str = "Confirme ou cancele a atualização do projeto antes.";

/// A recusa de abrir a atualização com uma prévia de planilha esperando confirmação.
const PLANILHA_PENDENTE: &str = "Aplique ou descarte a planilha antes de atualizar o projeto.";

/// Em que situação o item de uma linha está.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacao {
    /// Está no catálogo em uso (sem prévia aberta).
    NoCatalogo,
    Novo,
    Alterado,
    Removido,
}

/// Uma linha da lista da tela, já em texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaTela {
    pub tipo: &'static str,
    pub codigo: String,
    pub nome: String,
    pub detalhe: String,
    pub situacao: Situacao,
    /// Ferragem em uso que fura peça: tem o botão "Conferir furação" (não chapa, fita, "não fura"
    /// nem com prévia aberta).
    pub pode_conferir: bool,
    /// A furação dela já está conferida com a ficha técnica.
    pub conferida: bool,
}

/// O que a ficha de uma ferragem mostra, já em texto (ver [`EstadoDoCatalogo::ficha_tela`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FichaTela {
    pub titulo: String,
    pub detalhe: String,
    pub conferida: bool,
    pub situacao: String,
    pub copia: String,
    pub medidas: Vec<MedidaDaFicha>,
    /// Quem conferiu por último no catálogo (o nome que já vem no campo).
    pub quem: String,
    /// A data de hoje, como a tela mostra (DD/MM/AAAA).
    pub data: String,
    /// A ferragem está conferida e o projeto tem cópia que ainda não recebeu a conferência.
    pub pode_levar: bool,
    /// Há o que desmarcar: o catálogo está conferido, ou alguma cópia de mesma regra está.
    pub pode_desmarcar: bool,
    /// O projeto tem cópia diferente do catálogo: a ficha tem "Atualizar no projeto".
    pub pode_atualizar: bool,
    /// A regra tem tabela (profundidade do tambor ou de quantidade): a ficha tem "Editar tabelas".
    pub pode_editar_tabelas: bool,
    /// As tabelas em edição, em texto; `None` fora da edição.
    pub tabelas: Option<Vec<TabelaTela>>,
}

/// Uma tabela da regra em edição, pronta para a tela (ver [`EstadoDoCatalogo::ficha_tela`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabelaTela {
    pub titulo: String,
    pub cabecalho_limite: &'static str,
    pub cabecalho_valor: &'static str,
    pub tipo: TipoDeTabela,
    pub linhas: Vec<LinhaTabelaTela>,
}

/// Uma linha de uma tabela em edição.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaTabelaTela {
    pub limite: String,
    pub valor: String,
    /// Dá para tirar a linha: a tabela tem mais de uma, e a linha não é a aberta da quantidade.
    pub pode_tirar: bool,
    /// A linha aberta da quantidade ("acima disso"): não tem campo de limite.
    pub acima_disso: bool,
}

/// Uma planilha lida que espera a confirmação.
struct PreviaPendente {
    arquivo: String,
    lida: PlanilhaLida,
    previa: Previa,
}

/// A prévia da atualização do projeto que a pessoa está vendo: o alvo e o ensaio que ela viu. A
/// confirmação só age com o ensaio guardado (o motor confere que o projeto não mudou desde ele).
struct AtualizacaoAberta {
    alvo: AlvoDaAtualizacao,
    ensaio: EnsaioDaAtualizacao,
}

/// O catálogo em uso e a tela dele.
pub struct EstadoDoCatalogo {
    /// O catálogo em uso (o que a biblioteca oferece).
    atual: CatalogoDaEmpresa,
    caminho: Option<PathBuf>,
    pub aberta: bool,
    pendente: Option<PreviaPendente>,
    erros: Vec<String>,
    /// O que aconteceu por último (lido, gravado, recusado), para a faixa da tela.
    mensagem: String,
    /// O arquivo do disco existe mas não pôde ser lido (estragado ou de versão mais nova):
    /// antes de gravar por cima, ele é guardado ao lado.
    arquivo_ilegivel: bool,
    /// O aviso do arquivo ilegível (o de `carregar`). Abrir a tela de novo mostra este aviso, e
    /// não a mensagem de uso anterior; some quando o arquivo é trocado.
    aviso_do_arquivo: String,
    /// O código da ferragem cuja ficha está aberta (a tela mostra a ficha no lugar da lista).
    ficha: Option<String>,
    /// A tela foi aberta pelo atalho "Conferir esta ferragem" da exportação: ao fechar, a
    /// exportação volta (ver [`EstadoDoCatalogo::tomar_volta_a_exportacao`]).
    volta_a_exportacao: bool,
    /// As tabelas da regra da ficha em edição (texto, como a pessoa digita). `None` fora da edição.
    /// Só some pelo `salvar_tabelas` ou pelo `cancelar_tabelas`, ou quando a tela, a ficha, a
    /// planilha ou a prévia mudam (ver os métodos que o descartam).
    rascunho: Option<Vec<RascunhoDeTabela>>,
    /// A prévia da atualização das ferragens do projeto pelo catálogo. Some ao fechar a tela, ao
    /// abrir ou fechar a ficha, ao abrir pela exportação, ao ler, aplicar ou descartar a planilha.
    atualizacao: Option<AtualizacaoAberta>,
}

impl EstadoDoCatalogo {
    /// Lê o catálogo de `<pasta>/catalogo.json`. Sem pasta, sem arquivo ou com arquivo
    /// quebrado, o catálogo começa vazio; o arquivo quebrado **não é apagado** (só será
    /// trocado quando a pessoa aplicar uma planilha) e a tela explica.
    pub fn carregar(pasta: Option<&Path>) -> Self {
        let caminho = pasta.map(|p| p.join(ARQUIVO));
        let mut estado = EstadoDoCatalogo {
            atual: CatalogoDaEmpresa::default(),
            caminho,
            aberta: false,
            pendente: None,
            erros: Vec::new(),
            mensagem: String::new(),
            arquivo_ilegivel: false,
            aviso_do_arquivo: String::new(),
            ficha: None,
            volta_a_exportacao: false,
            rascunho: None,
            atualizacao: None,
        };
        if let Some(c) = &estado.caminho {
            match std::fs::read_to_string(c) {
                Ok(texto) => match CatalogoDaEmpresa::de_json(&texto) {
                    Ok(catalogo) => estado.atual = catalogo,
                    Err(e) => {
                        estado.arquivo_ilegivel = true;
                        estado.aviso_do_arquivo = format!(
                            "Não foi possível ler o catálogo salvo ({e}). O arquivo foi mantido; \
                             importar uma planilha cria um catálogo novo e guarda o arquivo \
                             antigo ao lado (catalogo.json.anterior)."
                        );
                        estado.mensagem = estado.aviso_do_arquivo.clone();
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    estado.arquivo_ilegivel = true;
                    estado.aviso_do_arquivo = format!("Não foi possível ler o catálogo salvo: {e}");
                    estado.mensagem = estado.aviso_do_arquivo.clone();
                }
            }
        }
        estado
    }

    /// Um catálogo só na memória (testes e sessão sem pasta de configuração).
    #[cfg(test)]
    pub fn em_memoria(atual: CatalogoDaEmpresa) -> Self {
        EstadoDoCatalogo {
            atual,
            caminho: None,
            aberta: false,
            pendente: None,
            erros: Vec::new(),
            mensagem: String::new(),
            arquivo_ilegivel: false,
            aviso_do_arquivo: String::new(),
            ficha: None,
            volta_a_exportacao: false,
            rascunho: None,
            atualizacao: None,
        }
    }

    pub fn catalogo(&self) -> &CatalogoDaEmpresa {
        &self.atual
    }

    pub fn mensagem(&self) -> &str {
        &self.mensagem
    }

    pub fn erros(&self) -> &[String] {
        &self.erros
    }

    /// Se há uma planilha lida esperando confirmação.
    pub fn tem_previa(&self) -> bool {
        self.pendente.is_some()
    }

    /// Se a prévia pendente muda alguma coisa.
    pub fn previa_muda_algo(&self) -> bool {
        self.pendente.as_ref().is_some_and(|p| !p.previa.e_vazia())
    }

    pub fn avisos(&self) -> Vec<String> {
        self.pendente
            .as_ref()
            .map(|p| p.lida.avisos.clone())
            .unwrap_or_default()
    }

    /// O nome do arquivo da planilha da prévia pendente.
    pub fn arquivo_da_previa(&self) -> &str {
        self.pendente.as_ref().map_or("", |p| p.arquivo.as_str())
    }

    /// Abre a tela. A mensagem de uso anterior sai; o aviso de arquivo ilegível (de `carregar`)
    /// volta, se ainda vale.
    pub fn abrir(&mut self) {
        self.aberta = true;
        self.rascunho = None;
        self.mensagem = self.aviso_do_arquivo.clone();
    }

    /// Fecha a tela e descarta uma prévia que ficou sem confirmar, e uma edição de tabelas.
    pub fn fechar(&mut self) {
        self.aberta = false;
        self.pendente = None;
        self.erros.clear();
        self.ficha = None;
        self.rascunho = None;
        self.atualizacao = None;
    }

    /// Descarta a prévia e os erros (a pessoa desistiu da planilha).
    pub fn descartar_previa(&mut self) {
        self.rascunho = None;
        self.atualizacao = None;
        self.pendente = None;
        self.erros.clear();
        self.ficha = None;
        self.mensagem = "Planilha descartada. O catálogo não mudou.".into();
    }

    /// Lê os bytes de uma planilha. Tudo ou nada: ou vira a prévia, ou os erros (e o catálogo
    /// em uso não muda).
    pub fn ler_planilha(&mut self, nome_do_arquivo: &str, bytes: &[u8]) {
        self.rascunho = None;
        self.atualizacao = None;
        self.pendente = None;
        self.erros.clear();
        self.ficha = None;
        // O acervo instalado (lido uma vez por processo): a coluna "Aparência" confere os ids nele.
        let acervo = crate::acervo_app::instalado().map(|a| a.manifesto_unido());
        match planilha::ler(bytes, &self.atual, acervo.as_ref()) {
            Ok(lida) => {
                let previa = Previa::entre(&self.atual, &lida.catalogo);
                self.mensagem = if previa.e_vazia() {
                    format!("{nome_do_arquivo}: nada mudou em relação ao catálogo em uso.")
                } else {
                    format!("{nome_do_arquivo}: confira o que muda e confirme para aplicar.")
                };
                self.pendente = Some(PreviaPendente {
                    arquivo: nome_do_arquivo.to_owned(),
                    lida,
                    previa,
                });
            }
            Err(erro) => {
                self.erros = erros_em_texto(&erro);
                self.mensagem = format!(
                    "{nome_do_arquivo}: a planilha foi recusada inteira; nada mudou no catálogo."
                );
            }
        }
    }

    /// Aplica a prévia pendente: grava o catálogo novo no disco e só então passa a usá-lo. Se
    /// a gravação falha, o catálogo em uso **não muda** e a prévia continua pendente.
    pub fn aplicar(&mut self) -> Result<(), String> {
        self.rascunho = None;
        self.atualizacao = None;
        let Some(pendente) = self.pendente.as_ref() else {
            return Err("Não há planilha esperando confirmação.".into());
        };
        let novo = pendente.lida.catalogo.clone();
        if let Some(c) = &self.caminho {
            gravar(c, &novo, self.arquivo_ilegivel).map_err(|e| {
                let m = format!("Não foi possível gravar o catálogo: {e}");
                self.mensagem = m.clone();
                m
            })?;
            self.arquivo_ilegivel = false;
            self.aviso_do_arquivo.clear();
        }
        let previa = self.pendente.take().map(|p| p.previa).unwrap_or_default();
        self.atual = novo;
        self.ficha = None;
        self.mensagem = format!(
            "Catálogo atualizado: {} novos, {} alterados, {} removidos.{}",
            previa.novos.len(),
            previa.alterados.len(),
            previa.removidos.len(),
            if self.caminho.is_none() {
                format!(" {AVISO_SEM_PASTA}")
            } else {
                String::new()
            }
        );
        Ok(())
    }

    /// "12 chapas · 3 fitas · 9 ferragens".
    pub fn resumo(&self) -> String {
        resumo_do_catalogo(&self.atual)
    }

    /// O resumo da prévia: "3 novos · 1 alterado · 0 removidos · 12 iguais".
    pub fn resumo_da_previa(&self) -> String {
        let Some(p) = &self.pendente else {
            return String::new();
        };
        let (n, a, r) = (
            p.previa.novos.len(),
            p.previa.alterados.len(),
            p.previa.removidos.len(),
        );
        format!(
            "{n} {} · {a} {} · {r} {} · {} {}",
            if n == 1 { "novo" } else { "novos" },
            if a == 1 { "alterado" } else { "alterados" },
            if r == 1 { "removido" } else { "removidos" },
            p.previa.iguais,
            if p.previa.iguais == 1 {
                "igual"
            } else {
                "iguais"
            },
        )
    }

    /// As linhas da lista: a prévia (novos, alterados, removidos) se há uma; senão o catálogo
    /// em uso.
    pub fn linhas(&self) -> Vec<LinhaTela> {
        if let Some(p) = &self.pendente {
            let mut linhas = Vec::new();
            for (lista, situacao) in [
                (&p.previa.novos, Situacao::Novo),
                (&p.previa.alterados, Situacao::Alterado),
                (&p.previa.removidos, Situacao::Removido),
            ] {
                for l in lista {
                    let detalhe = if situacao == Situacao::Alterado && !l.mudancas.is_empty() {
                        l.mudancas
                            .iter()
                            .map(String::as_str)
                            .map(texto_da_mudanca)
                            .collect::<Vec<_>>()
                            .join("; ")
                    } else {
                        // Novo entra pelo catálogo da planilha; removido sai do em uso.
                        let de_onde = if situacao == Situacao::Removido {
                            &self.atual
                        } else {
                            &p.lida.catalogo
                        };
                        detalhe_do_codigo(de_onde, &l.codigo, l.tipo)
                            .unwrap_or_else(|| format!("revisão {}", l.revisao))
                    };
                    linhas.push(LinhaTela {
                        tipo: l.tipo.nome(),
                        codigo: l.codigo.clone(),
                        nome: l.nome.clone(),
                        detalhe,
                        situacao,
                        pode_conferir: false,
                        conferida: false,
                    });
                }
            }
            return linhas;
        }
        let mut linhas = Vec::new();
        for m in &self.atual.materiais {
            linhas.push(LinhaTela {
                tipo: if m.e_fita() {
                    TipoDeItem::Fita.nome()
                } else {
                    TipoDeItem::Chapa.nome()
                },
                codigo: m.codigo.clone(),
                nome: m.nome.clone(),
                detalhe: detalhe_do_material(m),
                situacao: Situacao::NoCatalogo,
                pode_conferir: false,
                conferida: false,
            });
        }
        for i in &self.atual.itens {
            linhas.push(LinhaTela {
                tipo: TipoDeItem::Ferragem.nome(),
                codigo: i.codigo.clone(),
                nome: i.nome.clone(),
                detalhe: detalhe_da_ferragem(i),
                situacao: Situacao::NoCatalogo,
                pode_conferir: fura(&i.regra),
                conferida: i.conferido_em.is_some(),
            });
        }
        linhas
    }

    /// Abre a ficha da ferragem `codigo` (do catálogo em uso). Sem o código, ou para uma ferragem que
    /// não fura nada, a lista fica e a mensagem (e o retorno) dizem por quê.
    pub fn abrir_ficha(&mut self, codigo: &str) -> Result<(), String> {
        self.rascunho = None;
        self.atualizacao = None;
        let motivo = match self.atual.item(codigo) {
            None => format!("O código {codigo:?} não está no catálogo da empresa."),
            Some(i) if !fura(&i.regra) => format!(
                "A ferragem {} não fura nada: não há furação a conferir.",
                i.nome
            ),
            Some(_) => {
                self.ficha = Some(codigo.to_owned());
                self.mensagem.clear();
                return Ok(());
            }
        };
        self.mensagem = motivo.clone();
        Err(motivo)
    }

    /// Abre o catálogo a partir da tela de exportação, na ficha da ferragem `codigo` (a `nome`
    /// serve à mensagem). Sem o código no catálogo, a lista abre com a explicação. Ao fechar, a
    /// exportação volta.
    pub fn abrir_pela_exportacao(&mut self, codigo: &str, nome: &str) {
        self.aberta = true;
        self.volta_a_exportacao = true;
        self.rascunho = None;
        self.atualizacao = None;
        // O aviso do arquivo ilegível (se ainda vale) segue na mensagem, junto com o que a tela diz.
        let aviso = self.aviso_do_arquivo.clone();
        if self.atual.item(codigo).is_none() {
            self.ficha = None;
            let explicacao = format!(
                "A ferragem {nome} ({codigo}) está no projeto e não está no catálogo da empresa. Cadastre-a na planilha para conferir a furação."
            );
            self.mensagem = junta_aviso(explicacao, &aviso);
            return;
        }
        match self.abrir_ficha(codigo) {
            Ok(()) => self.mensagem = aviso,
            // `abrir_ficha` já pôs o motivo na mensagem (ferragem que não fura): o aviso vai junto.
            Err(motivo) => self.mensagem = junta_aviso(motivo, &aviso),
        }
    }

    /// Fecha a ficha e volta à lista (a tela do catálogo continua aberta).
    pub fn fechar_ficha(&mut self) {
        self.rascunho = None;
        self.atualizacao = None;
        self.ficha = None;
        self.mensagem.clear();
    }

    /// O código da ficha aberta, se há uma.
    pub fn ficha_codigo(&self) -> Option<&str> {
        self.ficha.as_deref()
    }

    /// O item da ficha aberta. `None` sem ficha, ou quando o código já não está no catálogo.
    pub fn ficha(&self) -> Option<&ItemFerragem> {
        self.ficha.as_deref().and_then(|c| self.atual.item(c))
    }

    /// Devolve (e zera) se a tela foi aberta pela exportação e deve voltar para ela ao fechar.
    pub fn tomar_volta_a_exportacao(&mut self) -> bool {
        std::mem::take(&mut self.volta_a_exportacao)
    }

    /// Marca (ou tira, com `None`) a conferência da ferragem da ficha, **no catálogo**. Monta o
    /// catálogo novo, grava no disco e só então passa a usá-lo: se a gravação falha, nada muda e a
    /// mensagem diz por quê. Com uma prévia pendente, a herança dela é refeita contra o catálogo
    /// novo e a prévia é recalculada (senão "aplicar" apagaria a marca). Sem pasta de configuração,
    /// a mensagem avisa que o catálogo vale só nesta sessão. Tirar a marca de quem já não a tem não
    /// grava nada de novo.
    pub fn marcar(&mut self, conferencia: Option<Conferencia>) -> Result<(), String> {
        if self.rascunho.is_some() {
            self.mensagem = EDICAO_ABERTA.to_owned();
            return Err(EDICAO_ABERTA.to_owned());
        }
        if self.atualizacao.is_some() {
            self.mensagem = ATUALIZACAO_ABERTA.to_owned();
            return Err(ATUALIZACAO_ABERTA.to_owned());
        }
        let Some(codigo) = self.ficha.clone() else {
            return Err("Nenhuma ferragem aberta na ficha.".into());
        };
        let desmarcando = conferencia.is_none();
        let nome = self
            .atual
            .item(&codigo)
            .map(|i| i.nome.clone())
            .unwrap_or_default();
        if desmarcando
            && self
                .atual
                .item(&codigo)
                .is_some_and(|i| i.conferido_em.is_none())
        {
            self.mensagem = format!(
                "{nome} já estava sem conferência no catálogo: o catálogo não foi gravado de novo."
            );
            return Ok(());
        }
        let mut novo = self.atual.clone();
        if let Err(m) = novo.definir_conferencia(&codigo, conferencia) {
            self.mensagem = m.clone();
            return Err(m);
        }
        self.trocar_catalogo(novo)?;
        let texto = if desmarcando {
            format!("A conferência de {nome} saiu do catálogo.")
        } else {
            format!("{nome} marcada como conferida no catálogo.")
        };
        self.mensagem = if self.caminho.is_none() {
            format!("{texto} {AVISO_SEM_PASTA}")
        } else {
            texto
        };
        Ok(())
    }

    /// Grava o catálogo novo e só então passa a usá-lo: a parte comum de [`EstadoDoCatalogo::marcar`]
    /// e de [`EstadoDoCatalogo::salvar_tabelas`]. Se a gravação falha, o catálogo em uso não muda e a
    /// mensagem diz por quê. Com uma prévia pendente, a herança dela é refeita contra o catálogo
    /// novo e a prévia é recalculada (senão "aplicar" apagaria a alteração).
    fn trocar_catalogo(&mut self, novo: CatalogoDaEmpresa) -> Result<(), String> {
        if let Some(c) = &self.caminho {
            if let Err(e) = gravar(c, &novo, self.arquivo_ilegivel) {
                let m = format!("Não foi possível gravar o catálogo: {e}");
                self.mensagem = m.clone();
                return Err(m);
            }
            self.arquivo_ilegivel = false;
            self.aviso_do_arquivo.clear();
        }
        self.atual = novo;
        if let Some(p) = self.pendente.as_mut() {
            p.lida.refazer_heranca(&self.atual);
            p.previa = Previa::entre(&self.atual, &p.lida.catalogo);
        }
        Ok(())
    }

    /// Abre a edição das tabelas da regra da ferragem da ficha, em texto. Sem ficha, ou para ferragem
    /// sem tabela, não faz nada. Ao abrir, limpa a mensagem.
    pub fn abrir_tabelas(&mut self) {
        if self.atualizacao.is_some() {
            self.mensagem = ATUALIZACAO_ABERTA.to_owned();
            return;
        }
        let Some(item) = self.ficha() else {
            return;
        };
        let tabelas = tabelas_da_regra(&item.regra);
        if tabelas.is_empty() {
            return;
        }
        self.rascunho = Some(tabelas);
        self.mensagem.clear();
    }

    /// Troca o texto de uma célula da edição: coluna 0 é o limite, 1 é o valor. Tabela, linha ou
    /// coluna fora não fazem nada. Não grava nada e não mexe na tela (a tela só digita).
    pub fn mudar_celula(&mut self, tabela: usize, linha: usize, coluna: usize, texto: &str) {
        let Some(celula) = self
            .rascunho
            .as_mut()
            .and_then(|r| r.get_mut(tabela))
            .and_then(|t| t.linhas.get_mut(linha))
        else {
            return;
        };
        match coluna {
            0 => celula.limite = texto.to_owned(),
            1 => celula.valor = texto.to_owned(),
            _ => {}
        }
    }

    /// Acrescenta uma linha em branco à tabela. Na de quantidade, a linha entra antes da última (a
    /// aberta, "acima disso", fica no fim); na do tambor, no fim. Tabela fora não faz nada. Limpa a mensagem.
    pub fn acrescentar_linha(&mut self, tabela: usize) {
        self.mensagem.clear();
        let Some(t) = self.rascunho.as_mut().and_then(|r| r.get_mut(tabela)) else {
            return;
        };
        let vazia = LinhaDeTabela {
            limite: String::new(),
            valor: String::new(),
        };
        match t.tipo {
            TipoDeTabela::ProfundidadeDoTambor => t.linhas.push(vazia),
            TipoDeTabela::Quantidade => {
                let antes_da_ultima = t.linhas.len().saturating_sub(1);
                t.linhas.insert(antes_da_ultima, vazia);
            }
        }
    }

    /// Tira a linha da tabela. Não tira a única linha; na de quantidade, não tira a última (a
    /// aberta). Tabela ou linha fora não fazem nada. Limpa a mensagem.
    pub fn tirar_linha(&mut self, tabela: usize, linha: usize) {
        self.mensagem.clear();
        let Some(t) = self.rascunho.as_mut().and_then(|r| r.get_mut(tabela)) else {
            return;
        };
        let n = t.linhas.len();
        if linha >= n || n <= 1 {
            return;
        }
        if t.tipo == TipoDeTabela::Quantidade && linha == n - 1 {
            return;
        }
        t.linhas.remove(linha);
    }

    /// Descarta a edição das tabelas (o catálogo não muda) e limpa a mensagem.
    pub fn cancelar_tabelas(&mut self) {
        self.rascunho = None;
        self.mensagem.clear();
    }

    /// Salva as tabelas editadas no catálogo. `Ok(false)`: nada mudou; a edição fecha sem gravar.
    /// `Ok(true)`: gravadas; a edição fecha. `Err`: nada muda e a edição continua aberta, com a
    /// mensagem dizendo o motivo (a linha, ou a falha de gravação).
    pub fn salvar_tabelas(&mut self) -> Result<bool, String> {
        let (Some(rascunho), Some(codigo)) = (self.rascunho.clone(), self.ficha.clone()) else {
            return Err("Não há edição de tabelas aberta.".to_owned());
        };
        let estava_conferida = self
            .atual
            .item(&codigo)
            .is_some_and(|i| i.conferido_em.is_some());
        let mut novo = self.atual.clone();
        let mudou = match novo.editar_tabelas(&codigo, &rascunho) {
            Ok(mudou) => mudou,
            Err(m) => {
                self.mensagem = m.clone();
                return Err(m);
            }
        };
        if !mudou {
            self.rascunho = None;
            self.mensagem = "Nenhuma medida mudou.".to_owned();
            return Ok(false);
        }
        let (nome, revisao) = novo
            .item(&codigo)
            .map(|i| (i.nome.clone(), i.revisao))
            .unwrap_or_default();
        self.trocar_catalogo(novo)?;
        self.rascunho = None;
        let mut texto = format!("Medidas de {nome} gravadas no catálogo (revisão {revisao}).");
        if estava_conferida {
            texto.push_str(" A conferência saiu: confira de novo com a ficha técnica.");
        }
        self.mensagem = if self.caminho.is_none() {
            format!("{texto} {AVISO_SEM_PASTA}")
        } else {
            texto
        };
        Ok(true)
    }

    /// Se a prévia da atualização do projeto está aberta.
    pub fn atualizacao_aberta(&self) -> bool {
        self.atualizacao.is_some()
    }

    /// As linhas da prévia da atualização do projeto. Vazio sem prévia.
    pub fn linhas_da_previa_do_projeto(&self) -> Vec<LinhaDaAtualizacao> {
        self.atualizacao
            .as_ref()
            .map(|a| linhas_da_atualizacao(&a.ensaio))
            .unwrap_or_default()
    }

    /// Se a prévia aberta tem ferragem a mudar. Sem isso, a prévia não tem o botão de confirmar.
    pub fn atualizacao_tem_o_que_mudar(&self) -> bool {
        self.atualizacao
            .as_ref()
            .is_some_and(|a| !a.ensaio.ferragens.is_empty())
    }

    /// Fecha a prévia da atualização sem mudar nada. Com alvo `Uma` a ficha segue aberta; com `Todas`,
    /// a lista (a prévia dela só se abre da lista).
    pub fn cancelar_atualizacao(&mut self) {
        self.atualizacao = None;
        self.mensagem.clear();
    }

    /// A recusa com `m` na faixa: a mensagem fica na tela e volta como erro.
    fn recusar(&mut self, m: &str) -> String {
        self.mensagem = m.to_owned();
        m.to_owned()
    }

    /// Tudo o que a ficha mostra, já em texto. `None` sem ficha aberta.
    pub fn ficha_tela(&self, s: &Sessao) -> Option<FichaTela> {
        let i = self.ficha()?;
        let copias = s.copias_da_ferragem(&i.codigo, &i.regra);
        let conferida = i.conferido_em.is_some();
        let sujeito = sujeito_da_quantidade(&i.regra).unwrap_or("quantidade");
        Some(FichaTela {
            pode_editar_tabelas: !tabelas_da_regra(&i.regra).is_empty(),
            tabelas: self
                .rascunho
                .as_ref()
                .map(|r| r.iter().map(|t| tabela_tela(t, sujeito)).collect()),
            titulo: format!("{} · {}", i.codigo, i.nome),
            detalhe: format!(
                "{} · {} · revisão {}",
                nome_do_modelo(&i.regra),
                i.unidade,
                i.revisao
            ),
            conferida,
            situacao: match &i.conferido_em {
                Some(c) => format!("Conferida em {} por {}", data_para_tela(&c.data), c.por),
                None => "NÃO conferida com a ficha técnica".to_owned(),
            },
            copia: situacao_no_projeto(copias),
            medidas: medidas_da_regra(&i.regra),
            quem: self.atual.ultimo_conferente().unwrap_or("").to_owned(),
            data: data_para_tela(&data_da_exportacao()),
            pode_levar: conferida && copias.iguais_sem_conferencia > 0,
            pode_desmarcar: conferida || copias.iguais > copias.iguais_sem_conferencia,
            pode_atualizar: s.copia_diferente_do_catalogo(i),
        })
    }

    /// Os bytes do modelo de planilha em branco.
    pub fn modelo_em_branco() -> Vec<u8> {
        modelo_em_branco()
    }

    /// Os bytes do catálogo em uso como planilha, e os avisos do que ela não carrega. Os avisos dos
    /// ajustes de aparência conferem o acervo instalado (o mesmo que a leitura usa).
    pub fn exportar(&self) -> (Vec<u8>, Vec<String>) {
        let acervo = crate::acervo_app::instalado().map(|a| a.manifesto_unido());
        exportar(&self.atual, acervo.as_ref())
    }

    pub fn definir_mensagem(&mut self, texto: impl Into<String>) {
        self.mensagem = texto.into();
    }
}

/// Uma tabela da edição, pronta para a tela. Na de quantidade, a última linha é a aberta: não sai
/// da tabela e mostra "acima disso" no lugar do limite.
fn tabela_tela(t: &RascunhoDeTabela, sujeito: &str) -> TabelaTela {
    let n = t.linhas.len();
    let quantidade = t.tipo == TipoDeTabela::Quantidade;
    let (titulo, cabecalho_limite, cabecalho_valor) = match t.tipo {
        TipoDeTabela::ProfundidadeDoTambor => (
            "Profundidade do tambor por espessura da chapa".to_owned(),
            "Chapa a partir de (mm)",
            "Profundidade (mm)",
        ),
        TipoDeTabela::Quantidade => (
            format!("Quantidade por {sujeito}"),
            "Até (mm)",
            "Quantidade",
        ),
    };
    TabelaTela {
        titulo,
        cabecalho_limite,
        cabecalho_valor,
        tipo: t.tipo,
        linhas: t
            .linhas
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let aberta = quantidade && i + 1 == n;
                LinhaTabelaTela {
                    limite: l.limite.clone(),
                    valor: l.valor.clone(),
                    pode_tirar: n > 1 && !aberta,
                    acima_disso: aberta,
                }
            })
            .collect(),
    }
}

/// Os erros da planilha, uma frase cada.
fn erros_em_texto(erro: &ErroPlanilha) -> Vec<String> {
    match erro {
        ErroPlanilha::Linhas { erros, omitidos } => {
            let mut v: Vec<String> = erros.iter().map(ToString::to_string).collect();
            if *omitidos > 0 {
                v.push(format!("… e mais {omitidos} erros."));
            }
            v
        }
        outro => vec![outro.to_string()],
    }
}

fn nome_do_modelo(regra: &RegraFuracao) -> &'static str {
    match regra {
        RegraFuracao::Minifix(_) => "minifix",
        RegraFuracao::Cavilha(_) => "cavilha",
        RegraFuracao::ParafusoMontagem(_) => "parafuso de montagem",
        RegraFuracao::DobradicaCaneco(_) => "dobradiça de caneco",
        RegraFuracao::CorredicaTelescopica(_) => "corrediça telescópica",
        RegraFuracao::SuportePrateleira(_) => "suporte de prateleira",
        RegraFuracao::Puxador(_) => "puxador",
        RegraFuracao::Pistao(_) => "pistão",
        RegraFuracao::Trilho(_) => "trilho de porta de correr",
        RegraFuracao::TuboCabideiro(_) => "tubo de cabideiro",
        RegraFuracao::SuporteCabideiro(_) => "suporte de cabideiro",
        RegraFuracao::SemUsinagem => "sem usinagem (roldanas)",
        RegraFuracao::DobradicaDeLigacao(_) => "dobradiça de ligação",
        RegraFuracao::FerragemDeCanto(_) => "ferragem de canto",
    }
}

/// A ação da ficha: marca (ou tira, com `None`) a conferência **no catálogo** e, em seguida, **no
/// projeto aberto** (as cópias com o mesmo código e a mesma regra). A mensagem diz o resultado dos
/// dois. Se o catálogo recusa ou não grava, o projeto não é tocado.
pub fn marcar_ferragem(
    c: &mut EstadoDoCatalogo,
    s: &mut Sessao,
    conferencia: Option<Conferencia>,
) -> Result<(), String> {
    let codigo = c
        .ficha_codigo()
        .map(str::to_owned)
        .ok_or_else(|| "Nenhuma ferragem aberta na ficha.".to_owned())?;
    let desmarcando = conferencia.is_none();
    c.marcar(conferencia.clone())?;
    let no_catalogo = c.mensagem().to_owned();
    let regra = c
        .catalogo()
        .item(&codigo)
        .map(|i| i.regra.clone())
        .ok_or_else(|| format!("o código {codigo:?} não está no catálogo"))?;
    let copias = s.copias_da_ferragem(&codigo, &regra);
    let no_projeto = if copias.iguais == 0 && copias.diferentes == 0 {
        "O projeto aberto não usa esta ferragem.".to_owned()
    } else if copias.iguais == 0 {
        // Só cópias de regra diferente: elas nunca recebem a marca; ao desmarcar, também não saem dela.
        if desmarcando {
            format!(
                "No projeto aberto, a cópia tem medidas diferentes e não mudou{}.",
                complemento_conferida(copias.diferentes_conferidas)
            )
        } else {
            "No projeto aberto, a cópia tem medidas diferentes e não recebeu a conferência."
                .to_owned()
        }
    } else {
        match s.conferir_ferragem(&codigo, &regra, conferencia) {
            Ok(0) => "No projeto aberto, a cópia já estava assim.".to_owned(),
            Ok(_) if desmarcando => "No projeto aberto, a conferência saiu da cópia.".to_owned(),
            Ok(_) => "No projeto aberto, a cópia foi marcada.".to_owned(),
            Err(ErroEdicao::SomenteLeitura) if desmarcando => {
                "O projeto aberto está em somente leitura: a cópia continua marcada como conferida."
                    .to_owned()
            }
            Err(ErroEdicao::SomenteLeitura) => {
                "O projeto aberto está em somente leitura e não recebeu a conferência.".to_owned()
            }
            Err(e) if desmarcando => format!("No projeto aberto, a cópia não mudou ({e})."),
            Err(e) => format!("No projeto aberto, a cópia não recebeu ({e})."),
        }
    };
    let diferente = if copias.iguais > 0 && copias.diferentes > 0 {
        if desmarcando {
            format!(
                " A cópia com medidas diferentes não mudou{}.",
                complemento_conferida(copias.diferentes_conferidas)
            )
        } else {
            " A cópia com medidas diferentes não recebeu.".to_owned()
        }
    } else {
        String::new()
    };
    c.definir_mensagem(format!("{no_catalogo} {no_projeto}{diferente}"));
    Ok(())
}

/// A ação "Salvar medidas" da ficha: grava as tabelas editadas **no catálogo** e, se mudaram, avisa
/// o que acontece com a cópia do projeto aberto. O projeto não muda aqui: a cópia com as medidas
/// antigas continua como estava, e a mensagem diz que o comando "Atualizar no projeto" (da ficha ou
/// da lista) a troca.
pub fn salvar_tabelas_da_ferragem(c: &mut EstadoDoCatalogo, s: &Sessao) -> Result<(), String> {
    let codigo = c
        .ficha_codigo()
        .map(str::to_owned)
        .ok_or_else(|| "Nenhuma ferragem aberta na ficha.".to_owned())?;
    let mudou = c.salvar_tabelas()?;
    let mut mensagem = c.mensagem().to_owned();
    if mudou {
        let regra = c
            .catalogo()
            .item(&codigo)
            .map(|i| i.regra.clone())
            .ok_or_else(|| format!("o código {codigo:?} não está no catálogo"))?;
        if s.copias_da_ferragem(&codigo, &regra).diferentes > 0 {
            mensagem.push_str(" O projeto aberto continua com as medidas antigas na cópia dele; móvel inserido daqui em diante usa as novas. Para trocar a cópia, use Atualizar no projeto.");
        }
    }
    c.definir_mensagem(mensagem);
    Ok(())
}

/// O fim da frase de uma cópia de regra diferente que segue marcada como conferida.
fn complemento_conferida(diferentes_conferidas: usize) -> &'static str {
    if diferentes_conferidas > 0 {
        " e continua marcada como conferida"
    } else {
        ""
    }
}

/// "Levar ao projeto": copia a conferência do catálogo (mesmo nome e data) para as cópias do
/// projeto aberto que ainda não têm conferência. O catálogo não é gravado de novo.
pub fn levar_ao_projeto(c: &mut EstadoDoCatalogo, s: &mut Sessao) -> Result<(), String> {
    if c.rascunho.is_some() {
        c.definir_mensagem(EDICAO_ABERTA);
        return Err(EDICAO_ABERTA.to_owned());
    }
    if c.atualizacao.is_some() {
        c.definir_mensagem(ATUALIZACAO_ABERTA);
        return Err(ATUALIZACAO_ABERTA.to_owned());
    }
    let item = c
        .ficha()
        .cloned()
        .ok_or_else(|| "Nenhuma ferragem aberta na ficha.".to_owned())?;
    let recusa = |c: &mut EstadoDoCatalogo, m: String| {
        c.definir_mensagem(m.clone());
        Err(m)
    };
    let Some(conferencia) = item.conferido_em.clone() else {
        return recusa(
            c,
            "A ferragem do catálogo ainda não está conferida: marque-a antes de levar ao projeto."
                .to_owned(),
        );
    };
    let copias = s.copias_da_ferragem(&item.codigo, &item.regra);
    if copias.iguais_sem_conferencia == 0 {
        return recusa(
            c,
            "Nenhuma cópia do projeto aberto espera a conferência.".to_owned(),
        );
    }
    match s.conferir_ferragem(&item.codigo, &item.regra, Some(conferencia)) {
        Ok(n) => {
            c.definir_mensagem(format!(
                "Conferência levada para {n} {} do projeto aberto.",
                if n == 1 { "cópia" } else { "cópias" }
            ));
            Ok(())
        }
        Err(ErroEdicao::SomenteLeitura) => recusa(
            c,
            "O projeto aberto está em somente leitura e não recebeu a conferência.".to_owned(),
        ),
        Err(e) => recusa(
            c,
            format!("O projeto aberto não recebeu a conferência ({e})."),
        ),
    }
}

/// A frase de quando não há o que atualizar, pelo alvo.
fn frase_de_iguais(alvo: &AlvoDaAtualizacao) -> &'static str {
    match alvo {
        AlvoDaAtualizacao::Todas => "As ferragens do projeto já estão iguais às do catálogo.",
        AlvoDaAtualizacao::Uma(_) => "A cópia do projeto já está igual à do catálogo.",
    }
}

/// Abre a prévia da atualização das ferragens do projeto pelo catálogo, para `alvo`. Recusa, com a
/// frase na faixa, com a edição das tabelas aberta, com uma planilha esperando confirmação, com uma
/// planilha recusada na tela, ou quando não há o que mudar nem o que dizer. Com só itens que ficam
/// de fora, abre, sem o botão de confirmar.
pub fn abrir_atualizacao(
    c: &mut EstadoDoCatalogo,
    s: &Sessao,
    alvo: AlvoDaAtualizacao,
) -> Result<(), String> {
    if c.rascunho.is_some() {
        return Err(c.recusar(EDICAO_ABERTA));
    }
    if c.pendente.is_some() {
        return Err(c.recusar(PLANILHA_PENDENTE));
    }
    if !c.erros().is_empty() {
        return Err(c.recusar("Descarte a planilha recusada antes de atualizar o projeto."));
    }
    let ensaio = match s.ensaiar_atualizacao_das_ferragens(c.catalogo(), &alvo) {
        Ok(ensaio) => ensaio,
        Err(e) => return Err(c.recusar(&e.to_string())),
    };
    if ensaio.ferragens.is_empty() && ensaio.de_fora.is_empty() {
        return Err(c.recusar(frase_de_iguais(&alvo)));
    }
    // A prévia de Todas sai da lista: a ficha, se estava aberta, fecha. A de Uma fica na ficha dela.
    if alvo == AlvoDaAtualizacao::Todas {
        c.ficha = None;
    }
    c.mensagem.clear();
    c.atualizacao = Some(AtualizacaoAberta { alvo, ensaio });
    Ok(())
}

/// Confirma a prévia aberta: atualiza as ferragens do projeto num passo só de desfazer. A prévia
/// fecha em qualquer resultado. Se o projeto ficou em dia desde a prévia, diz a frase de iguais; se
/// o projeto está em somente leitura ou o motor recusa, diz por quê e nada muda.
pub fn confirmar_atualizacao(c: &mut EstadoDoCatalogo, s: &mut Sessao) -> Result<(), String> {
    let Some(aberta) = c.atualizacao.take() else {
        return Err(c.recusar("Não há atualização do projeto aberta."));
    };
    match s.atualizar_ferragens(c.catalogo(), &aberta.alvo, &aberta.ensaio) {
        Ok(0) => {
            c.definir_mensagem(frase_de_iguais(&aberta.alvo));
            Ok(())
        }
        Ok(trocadas) => {
            let pendencias: usize = aberta
                .ensaio
                .moveis
                .iter()
                .map(|m| m.pendencias_novas.len())
                .sum();
            c.definir_mensagem(texto_do_passo(
                trocadas,
                aberta.ensaio.moveis.len(),
                pendencias,
            ));
            Ok(())
        }
        Err(ErroEdicao::SomenteLeitura) => {
            Err(c.recusar("O projeto aberto está em somente leitura: nada foi mudado."))
        }
        Err(e) => Err(c.recusar(&e.to_string())),
    }
}

/// O que o passo feito diz: quantas ferragens mudaram, quantos móveis foram recalculados e quantas
/// pendências novas do motor vieram. Desfazer volta tudo.
fn texto_do_passo(ferragens: usize, moveis: usize, pendencias: usize) -> String {
    let mut texto = format!(
        "{} do projeto {}",
        contagem(ferragens, "ferragem", "ferragens"),
        if ferragens == 1 {
            "atualizada"
        } else {
            "atualizadas"
        }
    );
    if moveis > 0 {
        texto.push_str(&format!(
            "; {} {}",
            contagem(moveis, "móvel", "móveis"),
            if moveis == 1 {
                "recalculado"
            } else {
                "recalculados"
            }
        ));
    }
    if pendencias > 0 {
        texto.push_str(&format!(
            ", com {} do motor: veja no painel do móvel",
            contagem(pendencias, "pendência nova", "pendências novas")
        ));
    }
    texto.push_str(". Desfazer volta tudo.");
    texto
}

/// "1 chapa" ou "2 chapas": o número, com o singular ou o plural.
fn contagem(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

/// O tipo de uma linha da prévia. A tela escolhe o estilo pelo tipo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeLinha {
    /// O título de uma ferragem, dos móveis que serão recalculados ou das ferragens que ficam.
    Titulo,
    /// Uma medida que muda: o nome, o de antes e o de depois.
    Medida,
    /// Uma frase normal.
    Nota,
    /// Um aviso para ler antes de confirmar.
    Aviso,
}

/// Uma linha da prévia da atualização, já em texto. Só a `Medida` usa `antes` e `depois`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDaAtualizacao {
    pub tipo: TipoDeLinha,
    pub texto: String,
    pub antes: String,
    pub depois: String,
}

fn linha_de_texto(tipo: TipoDeLinha, texto: String) -> LinhaDaAtualizacao {
    LinhaDaAtualizacao {
        tipo,
        texto,
        antes: String::new(),
        depois: String::new(),
    }
}

/// O aviso dos ajustes feitos à mão que deixam de valer num móvel: a peça ou a ferragem deles não
/// existe mais (singular e plural).
fn texto_dos_ajustes_sem_efeito(nome: &str, quantos: usize) -> String {
    if quantos == 1 {
        format!(
            "Em {nome}, 1 ajuste feito à mão deixa de valer: a peça ou a ferragem dele não existe mais."
        )
    } else {
        format!(
            "Em {nome}, {quantos} ajustes feitos à mão deixam de valer: a peça ou a ferragem deles não existe mais."
        )
    }
}

/// O texto da prévia, na ordem em que a pessoa lê: por ferragem (título, medidas e conferência);
/// depois os móveis que serão recalculados (uma nota cada, e os avisos); por fim o que fica de fora.
pub fn linhas_da_atualizacao(e: &EnsaioDaAtualizacao) -> Vec<LinhaDaAtualizacao> {
    let mut linhas = Vec::new();
    for f in &e.ferragens {
        let cabeca = if f.revisao_antes == f.revisao_depois {
            format!("{} · {}", f.codigo, f.nome)
        } else {
            format!(
                "{} · {} (revisão {} → {})",
                f.codigo, f.nome, f.revisao_antes, f.revisao_depois
            )
        };
        linhas.push(linha_de_texto(TipoDeLinha::Titulo, cabeca));
        for m in &f.mudancas {
            linhas.push(LinhaDaAtualizacao {
                tipo: TipoDeLinha::Medida,
                texto: m.nome.clone(),
                antes: m.antes.clone().unwrap_or_else(|| "(não havia)".to_owned()),
                depois: m.depois.clone().unwrap_or_else(|| "(sai)".to_owned()),
            });
        }
        if f.mudancas.is_empty() {
            linhas.push(linha_de_texto(
                TipoDeLinha::Nota,
                "Nenhuma medida muda: só a revisão ou a conferência.".to_owned(),
            ));
        }
        if f.conferida_antes && !f.conferida_depois {
            linhas.push(linha_de_texto(
                TipoDeLinha::Aviso,
                "O catálogo ainda não foi conferido com a ficha técnica: a cópia do projeto perde a conferência e a exportação da furação fica bloqueada até você conferir."
                    .to_owned(),
            ));
        } else if !f.conferida_antes && !f.conferida_depois && f.fura {
            linhas.push(linha_de_texto(
                TipoDeLinha::Nota,
                "Ainda não conferida com a ficha técnica.".to_owned(),
            ));
        }
    }
    if !e.moveis.is_empty() {
        linhas.push(linha_de_texto(
            TipoDeLinha::Titulo,
            format!("Móveis que serão recalculados: {}", e.moveis.len()),
        ));
        for m in &e.moveis {
            linhas.push(linha_de_texto(TipoDeLinha::Nota, texto_do_movel(m)));
        }
        for m in &e.moveis {
            if m.chapas_de_outra_medida > 0 {
                linhas.push(linha_de_texto(
                    TipoDeLinha::Aviso,
                    format!(
                        "Em {} mudam medidas de chapa: a lista de corte muda junto.",
                        m.nome
                    ),
                ));
            }
            if m.ajustes_sem_efeito > 0 {
                linhas.push(linha_de_texto(
                    TipoDeLinha::Aviso,
                    texto_dos_ajustes_sem_efeito(&m.nome, m.ajustes_sem_efeito),
                ));
            }
            if m.motor_anterior {
                linhas.push(linha_de_texto(
                    TipoDeLinha::Aviso,
                    format!(
                        "{} foi gerado por uma versão anterior do programa: recalcular traz também o que mudou no programa desde então.",
                        m.nome
                    ),
                ));
            }
            for pendencia in &m.pendencias_novas {
                linhas.push(linha_de_texto(
                    TipoDeLinha::Aviso,
                    format!("{}: {pendencia}", m.nome),
                ));
            }
        }
    }
    if !e.de_fora.is_empty() {
        linhas.push(linha_de_texto(
            TipoDeLinha::Titulo,
            format!("Ficam como estão: {}", e.de_fora.len()),
        ));
        for d in &e.de_fora {
            linhas.push(linha_de_texto(
                TipoDeLinha::Nota,
                format!(
                    "{} · {}: {}",
                    d.codigo,
                    d.nome,
                    texto_do_motivo(&d.motivo, d.fura)
                ),
            ));
        }
    }
    linhas
}

/// O alto da prévia: o resumo (a conta das ferragens e dos móveis, e que nada muda até confirmar) e
/// o alerta em âmbar (os avisos da lista; vazio quando não há). `somente_leitura` é o do projeto
/// aberto: a prévia então só mostra o que mudaria e não tem confirmação.
pub fn alto_da_previa(e: &EnsaioDaAtualizacao, somente_leitura: bool) -> (String, String) {
    if e.ferragens.is_empty() {
        return (
            "Nada a atualizar: as ferragens abaixo ficam como estão.".to_owned(),
            String::new(),
        );
    }
    let avisos = linhas_da_atualizacao(e)
        .iter()
        .filter(|l| l.tipo == TipoDeLinha::Aviso)
        .count();
    let alerta_dos_avisos = match avisos {
        0 => String::new(),
        1 => "1 aviso em âmbar na lista: role até o fim para ver.".to_owned(),
        n => format!("{n} avisos em âmbar na lista: role até o fim para ver todos."),
    };
    let ferragens = match (e.ferragens.len(), somente_leitura) {
        (1, false) => "1 ferragem muda".to_owned(),
        (n, false) => format!("{n} ferragens mudam"),
        (1, true) => "1 ferragem mudaria".to_owned(),
        (n, true) => format!("{n} ferragens mudariam"),
    };
    let moveis = match (e.moveis.len(), somente_leitura) {
        (0, _) => String::new(),
        (1, false) => ", 1 móvel é recalculado".to_owned(),
        (n, false) => format!(", {n} móveis são recalculados"),
        (1, true) => ", 1 móvel seria recalculado".to_owned(),
        (n, true) => format!(", {n} móveis seriam recalculados"),
    };
    if somente_leitura {
        let alerta = "O projeto aberto está em somente leitura: esta lista é só para conferir.";
        let alerta = if alerta_dos_avisos.is_empty() {
            alerta.to_owned()
        } else {
            format!("{alerta} {alerta_dos_avisos}")
        };
        return (format!("{ferragens}{moveis}."), alerta);
    }
    (
        format!("{ferragens}{moveis}. Nada muda até você confirmar, e Desfazer volta tudo."),
        alerta_dos_avisos,
    )
}

/// "NOME: 2 chapas com outra furação, 1 ferragem nova"; sem nada, "NOME: nada muda nas peças".
fn texto_do_movel(m: &MovelAtualizado) -> String {
    let partes: Vec<String> = [
        (
            m.chapas_de_outra_furacao,
            "chapa com outra furação",
            "chapas com outra furação",
        ),
        (
            m.chapas_de_outra_medida,
            "chapa com outra medida",
            "chapas com outra medida",
        ),
        (m.chapas_novas, "chapa nova", "chapas novas"),
        (m.chapas_removidas, "chapa a menos", "chapas a menos"),
        (m.ferragens_novas, "ferragem nova", "ferragens novas"),
        (
            m.ferragens_removidas,
            "ferragem a menos",
            "ferragens a menos",
        ),
        (
            m.ferragens_de_outro_comprimento,
            "ferragem de outro comprimento",
            "ferragens de outro comprimento",
        ),
        (
            m.manuais_removidos,
            "ferragem manual removida",
            "ferragens manuais removidas",
        ),
        (
            m.avisos_aceitos_removidos,
            "aviso aceito removido",
            "avisos aceitos removidos",
        ),
    ]
    .into_iter()
    .filter(|(n, _, _)| *n > 0)
    .map(|(n, um, varios)| contagem(n, um, varios))
    .collect();
    if partes.is_empty() {
        format!("{}: nada muda nas peças", m.nome)
    } else {
        format!("{}: {}", m.nome, partes.join(", "))
    }
}

/// O motivo de uma ferragem que fica de fora, em uma frase. O convite a "Atualizar no projeto" na
/// ficha só vale com `fura`: a ficha de ferragem que não fura não abre.
fn texto_do_motivo(motivo: &MotivoDeFora, fura: bool) -> String {
    match motivo {
        MotivoDeFora::ForaDoCatalogo => "não está no catálogo da empresa".to_owned(),
        MotivoDeFora::RevisaoMaisNovaNoProjeto { projeto, catalogo } => {
            let frase = format!(
                "a cópia do projeto é de uma revisão mais nova ({projeto}) que a do catálogo ({catalogo})"
            );
            if fura {
                format!("{frase}; para trocar mesmo assim, use Atualizar no projeto na ficha dela")
            } else {
                frase
            }
        }
        MotivoDeFora::OutroModelo => {
            "o catálogo trocou o modelo de regra; troque a ferragem no painel do móvel".to_owned()
        }
        MotivoDeFora::MovelLivre(nome) => format!(
            "o móvel livre {nome} usa esta ferragem, e os furos dele não se refazem sozinhos"
        ),
        MotivoDeFora::MotorMaisNovo(nome) => format!(
            "o móvel {nome} foi gerado por uma versão mais nova do programa; atualize o programa"
        ),
    }
}

/// A situação da ferragem no projeto aberto, em uma frase (ou mais).
fn situacao_no_projeto(c: CopiasNoProjeto) -> String {
    if c.iguais == 0 && c.diferentes == 0 {
        return "O projeto aberto não usa esta ferragem.".to_owned();
    }
    let mut partes = Vec::new();
    if c.iguais > 0 {
        partes.push(
            if c.iguais_sem_conferencia == 0 {
                "No projeto aberto, a cópia está conferida."
            } else {
                "No projeto aberto, a cópia NÃO está conferida."
            }
            .to_owned(),
        );
    }
    if c.diferentes_conferidas > 0 {
        partes.push(
            "No projeto aberto, a cópia tem medidas diferentes das do catálogo e está marcada como \
             conferida: a exportação usa as medidas dela."
                .to_owned(),
        );
    }
    if c.diferentes > c.diferentes_conferidas {
        partes.push(
            "No projeto aberto, a cópia tem medidas diferentes das do catálogo e não recebe a \
             conferência."
                .to_owned(),
        );
    }
    partes.join(" ")
}

/// "AAAA-MM-DD" para a tela, "DD/MM/AAAA". Outra forma volta como veio.
pub fn data_para_tela(data: &str) -> String {
    match data.split('-').collect::<Vec<_>>().as_slice() {
        [a, m, d] if a.len() == 4 && m.len() == 2 && d.len() == 2 => format!("{d}/{m}/{a}"),
        _ => data.to_owned(),
    }
}

/// A descrição de um item do catálogo pelo código, com os códigos dele em outros sistemas. O tipo
/// da linha diz onde procurar: chapa e fita são materiais, ferragem é item. Os códigos vêm antes:
/// a coluna corta o fim do texto, e é o código que a pessoa confere.
fn detalhe_do_codigo(c: &CatalogoDaEmpresa, codigo: &str, tipo: TipoDeItem) -> Option<String> {
    let (base, codigos) = match tipo {
        TipoDeItem::Ferragem => {
            let i = c.item(codigo)?;
            (detalhe_da_ferragem(i), &i.codigos_externos)
        }
        TipoDeItem::Chapa | TipoDeItem::Fita => {
            let m = c.material(codigo)?;
            (detalhe_do_material(m), &m.codigos_externos)
        }
    };
    Some(match texto_dos_codigos_externos(codigos) {
        Some(texto) => format!("códigos: {texto} · {base}"),
        None => base,
    })
}

/// Uma mudança da prévia como a pessoa a lê: o código de um sistema sai como "código em Leo (SP)",
/// e não como o nome técnico do campo (`codigos_externos.Leo (SP)`).
fn texto_da_mudanca(mudanca: &str) -> String {
    match mudanca
        .strip_prefix("codigos_externos.")
        .and_then(|resto| resto.split_once(": "))
    {
        Some((sistema, troca)) => format!("código em {}: {troca}", nome_do_sistema(sistema)),
        None => mudanca.to_owned(),
    }
}

/// O resumo da ferragem na lista. A situação da furação vem primeiro: a coluna corta o fim do texto,
/// e é justamente ele que não pode sumir.
fn detalhe_da_ferragem(i: &modelo::ItemFerragem) -> String {
    let furacao = if !fura(&i.regra) {
        "não fura"
    } else if i.conferido_em.is_some() {
        "furação conferida"
    } else {
        "furação NÃO conferida"
    };
    format!(
        "{furacao} · {} · {} · revisão {}",
        nome_do_modelo(&i.regra),
        i.unidade,
        i.revisao
    )
}

/// A mensagem com o aviso do arquivo (se há um), separados por um espaço.
fn junta_aviso(texto: String, aviso: &str) -> String {
    if aviso.is_empty() {
        texto
    } else {
        format!("{texto} {aviso}")
    }
}

fn detalhe_do_material(m: &Material) -> String {
    match &m.tipo {
        TipoMaterial::Chapa {
            espessura,
            comprimento,
            largura,
            tem_veio,
            ..
        } => format!(
            "{} mm · {} × {} mm · {} · revisão {}",
            formato::mm(espessura.mm()),
            formato::mm(comprimento.mm()),
            formato::mm(largura.mm()),
            if *tem_veio { "com veio" } else { "sem veio" },
            m.revisao
        ),
        TipoMaterial::Fita {
            largura, espessura, ..
        } => format!(
            "{} × {} mm · revisão {}",
            formato::mm(largura.mm()),
            espessura.mm().to_string().replace('.', ","),
            m.revisao
        ),
        TipoMaterial::Outro => format!("revisão {}", m.revisao),
    }
}

/// "12 chapas · 3 fitas · 9 ferragens".
pub fn resumo_do_catalogo(c: &CatalogoDaEmpresa) -> String {
    let (chapas, fitas) = (c.chapas().count(), c.fitas().count());
    let ferragens = c.itens.len();
    let plural =
        |n: usize, um: &str, varios: &str| format!("{n} {}", if n == 1 { um } else { varios });
    format!(
        "{} · {} · {}",
        plural(chapas, "chapa", "chapas"),
        plural(fitas, "fita", "fitas"),
        plural(ferragens, "ferragem", "ferragens")
    )
}

/// Grava um arquivo por inteiro e de uma vez: escreve num temporário ao lado, força para o disco
/// e troca o nome. Falhando, o temporário é apagado e o arquivo anterior fica como estava.
fn gravar_de_uma_vez(caminho: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta)?;
    }
    let mut nome = caminho.as_os_str().to_owned();
    nome.push(".tmp");
    let temporario = PathBuf::from(nome);
    let resultado = (|| {
        let mut f = std::fs::File::create(&temporario)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temporario, caminho)
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&temporario);
    }
    resultado
}

/// Grava o catálogo. Se o arquivo que está lá não pôde ser lido, guarda uma cópia dele em
/// `catalogo.json.anterior` antes de trocar (nada se perde por engano).
fn gravar(
    caminho: &Path,
    catalogo: &CatalogoDaEmpresa,
    guardar_o_anterior: bool,
) -> std::io::Result<()> {
    if guardar_o_anterior && caminho.is_file() {
        let mut nome = caminho.as_os_str().to_owned();
        nome.push(".anterior");
        std::fs::copy(caminho, PathBuf::from(nome))?;
    }
    gravar_de_uma_vez(caminho, catalogo.para_json().as_bytes())
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint) e com os diálogos de arquivo do sistema.
// ------------------------------------------------------------------------------------------

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{
    CatalogoUi, Estado, Exportacao, Janela, LinhaAtualizacaoCatUi, LinhaCatUi, LinhaTabelaCatUi,
    MedidaCatUi, TabelaCatUi,
};

/// Volta para a tela de exportação, depois de o catálogo ter sido aberto por ela. A exportação
/// abre de novo (confere o projeto outra vez) e aparece. Chamada fora de qualquer empréstimo do
/// estado.
fn voltar_a_exportacao(ctx: &Ctx) {
    if let Some(app) = ctx.app.upgrade() {
        app.global::<Exportacao>().invoke_abrir();
        app.global::<Exportacao>().set_visivel(true);
    }
}

/// Só nas compilações de teste (`debug_assertions`): faz o diálogo de arquivo usar o caminho da
/// variável de ambiente (sob Xvfb não há diálogo do sistema).
fn caminho_de_teste(variavel: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os(variavel)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    } else {
        None
    }
}

/// Um índice que a tela manda (um `int`): valor negativo não acha nada, e não dá pânico.
fn indice(v: i32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

async fn escolher_planilha() -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_PLANILHA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Abrir planilha do catálogo")
        .add_filter("Planilha Excel", &["xlsx"])
        .pick_file()
        .await
        .map(|a| a.path().to_path_buf())
}

async fn escolher_destino_da_planilha(nome: &str) -> Option<PathBuf> {
    if let Some(c) = caminho_de_teste("AXIORDOS_TESTE_PLANILHA_SAIDA") {
        return Some(c);
    }
    rfd::AsyncFileDialog::new()
        .set_title("Salvar planilha")
        .add_filter("Planilha Excel", &["xlsx"])
        .set_file_name(nome)
        .save_file()
        .await
        .map(|a| {
            let c = a.path().to_path_buf();
            if c.extension().is_some() {
                c
            } else {
                c.with_extension("xlsx")
            }
        })
}

/// Copia o estado da tela do catálogo para a janela.
pub fn espelhar(app: &Janela, c: &EstadoDoCatalogo, s: &Sessao) {
    let ui = app.global::<CatalogoUi>();
    ui.set_aberta(c.aberta);
    let ficha = c.ficha_tela(s);
    // Antes do retorno por `!c.aberta`: a tecla Esc confere estes dois, e um rascunho sem ficha
    // não pode continuar marcado como em edição.
    ui.set_ficha_aberta(ficha.is_some());
    ui.set_tabelas_em_edicao(ficha.as_ref().is_some_and(|f| f.tabelas.is_some()));
    // A prévia da atualização também: o Esc a confere antes do retorno por `!c.aberta`.
    ui.set_atualizacao_aberta(c.atualizacao_aberta());
    if !c.aberta {
        return;
    }
    if let Some(f) = ficha {
        ui.set_ficha_pode_atualizar(f.pode_atualizar);
        ui.set_ficha_titulo(f.titulo.into());
        ui.set_ficha_detalhe(f.detalhe.into());
        ui.set_ficha_conferida(f.conferida);
        ui.set_ficha_situacao(f.situacao.into());
        ui.set_ficha_copia(f.copia.into());
        ui.set_ficha_quem(f.quem.into());
        ui.set_ficha_data(f.data.into());
        ui.set_ficha_pode_levar(f.pode_levar);
        ui.set_ficha_pode_desmarcar(f.pode_desmarcar);
        ui.set_pode_editar_tabelas(f.pode_editar_tabelas);
        let tabelas: Vec<TabelaCatUi> = f
            .tabelas
            .unwrap_or_default()
            .into_iter()
            .map(|t| TabelaCatUi {
                titulo: t.titulo.into(),
                cabecalho_limite: t.cabecalho_limite.into(),
                cabecalho_valor: t.cabecalho_valor.into(),
                linhas: ModelRc::from(Rc::new(VecModel::from(
                    t.linhas
                        .into_iter()
                        .map(|l| LinhaTabelaCatUi {
                            limite: l.limite.into(),
                            valor: l.valor.into(),
                            pode_tirar: l.pode_tirar,
                            acima_disso: l.acima_disso,
                        })
                        .collect::<Vec<_>>(),
                ))),
            })
            .collect();
        ui.set_tabelas(ModelRc::from(Rc::new(VecModel::from(tabelas))));
        // Linhas 1ª, 3ª, 5ª... com fundo.
        let medidas: Vec<MedidaCatUi> = f
            .medidas
            .into_iter()
            .enumerate()
            .map(|(i, m)| MedidaCatUi {
                nome: m.nome.into(),
                valor: m.valor.into(),
                sombreada: i % 2 == 0,
            })
            .collect();
        ui.set_ficha_medidas(ModelRc::from(Rc::new(VecModel::from(medidas))));
    }
    let previa_do_projeto: Vec<LinhaAtualizacaoCatUi> = c
        .linhas_da_previa_do_projeto()
        .into_iter()
        .map(|l| LinhaAtualizacaoCatUi {
            tipo: match l.tipo {
                TipoDeLinha::Titulo => 0,
                TipoDeLinha::Medida => 1,
                TipoDeLinha::Nota => 2,
                TipoDeLinha::Aviso => 3,
            },
            texto: l.texto.into(),
            antes: l.antes.into(),
            depois: l.depois.into(),
        })
        .collect();
    ui.set_atualizacao_linhas(ModelRc::from(Rc::new(VecModel::from(previa_do_projeto))));
    let (alto_resumo, alto_alerta) = c
        .atualizacao
        .as_ref()
        .map(|a| alto_da_previa(&a.ensaio, s.somente_leitura()))
        .unwrap_or_default();
    ui.set_atualizacao_resumo(alto_resumo.into());
    ui.set_atualizacao_alerta(alto_alerta.into());
    // Sem confirmar em somente leitura: a prévia só mostra o que mudaria.
    ui.set_atualizacao_pode_confirmar(c.atualizacao_tem_o_que_mudar() && !s.somente_leitura());
    ui.set_resumo(c.resumo().into());
    ui.set_mensagem(c.mensagem().into());
    ui.set_tem_previa(c.tem_previa());
    ui.set_previa_muda(c.previa_muda_algo());
    ui.set_arquivo_da_previa(c.arquivo_da_previa().into());
    ui.set_resumo_da_previa(c.resumo_da_previa().into());
    let texto = |v: &[String]| -> ModelRc<SharedString> {
        ModelRc::new(VecModel::from(
            v.iter().map(SharedString::from).collect::<Vec<_>>(),
        ))
    };
    ui.set_erros(texto(c.erros()));
    ui.set_avisos(texto(&c.avisos()));
    let linhas: Vec<LinhaCatUi> = c
        .linhas()
        .into_iter()
        .map(|l| LinhaCatUi {
            tipo: l.tipo.into(),
            codigo: l.codigo.into(),
            nome: l.nome.into(),
            detalhe: l.detalhe.into(),
            situacao: match l.situacao {
                Situacao::NoCatalogo => 0,
                Situacao::Novo => 1,
                Situacao::Alterado => 2,
                Situacao::Removido => 3,
            },
            pode_conferir: l.pode_conferir,
            conferida: l.conferida,
        })
        .collect();
    ui.set_linhas(ModelRc::from(Rc::new(VecModel::from(linhas))));
}

/// Liga os callbacks da tela do catálogo.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<CatalogoUi>();

    // Só em compilações de teste: abre a tela já com a planilha de `AXIORDOS_TESTE_PLANILHA`
    // lida (para as capturas de tela sob Xvfb, onde ninguém clica).
    if let Some(caminho) = caminho_de_teste("AXIORDOS_TESTE_ABRIR_CATALOGO")
        && let Ok(mut e) = ctx.estado.try_borrow_mut()
    {
        e.catalogo.abrir();
        if let Ok(bytes) = std::fs::read(&caminho) {
            let nome = caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            e.catalogo.ler_planilha(&nome, &bytes);
            // `AXIORDOS_TESTE_APLICAR=1` aplica a planilha (grava o catálogo da pasta de teste).
            if std::env::var_os("AXIORDOS_TESTE_APLICAR").is_some() {
                let _ = e.catalogo.aplicar();
            }
        }
        espelhar(&app, &e.catalogo, &e.projeto.sessao);
    }

    // Só em compilações de teste: abre a ficha de uma ferragem (captura sob Xvfb).
    if cfg!(debug_assertions)
        && let Ok(codigo) = std::env::var("AXIORDOS_TESTE_FICHA")
        && let Ok(mut e) = ctx.estado.try_borrow_mut()
    {
        e.catalogo.abrir();
        let _ = e.catalogo.abrir_ficha(&codigo);
        // `AXIORDOS_TESTE_TABELAS=1` abre a ficha já em edição das tabelas (captura de tela).
        if std::env::var_os("AXIORDOS_TESTE_TABELAS").is_some() {
            e.catalogo.abrir_tabelas();
        }
        // `AXIORDOS_TESTE_ATUALIZAR=1` abre também a prévia da atualização dessa ferragem (captura).
        if std::env::var_os("AXIORDOS_TESTE_ATUALIZAR").is_some() {
            let estado = &mut *e;
            if let Some(codigo) = estado.catalogo.ficha_codigo().map(str::to_owned) {
                let _ = abrir_atualizacao(
                    &mut estado.catalogo,
                    &estado.projeto.sessao,
                    AlvoDaAtualizacao::Uma(codigo),
                );
            }
        }
        espelhar(&app, &e.catalogo, &e.projeto.sessao);
    }

    // Muda o estado do catálogo (e, se preciso, do projeto) e atualiza a tela.
    fn mudar_tudo(ctx: &Ctx, f: impl FnOnce(&mut Estado)) {
        ctx.com_estado_e_janela(|app, e| {
            f(e);
            // O painel do móvel oferece os materiais do catálogo: monta de novo.
            e.painel_movel.refazer();
            espelhar(app, &e.catalogo, &e.projeto.sessao);
            crate::redesenhar(app, e);
        });
    }
    fn mudar(ctx: &Ctx, f: impl FnOnce(&mut EstadoDoCatalogo)) {
        mudar_tudo(ctx, |e| f(&mut e.catalogo));
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || mudar(&ctx, EstadoDoCatalogo::abrir));
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            let mut volta = false;
            mudar_tudo(&ctx, |e| {
                volta = e.catalogo.tomar_volta_a_exportacao();
                e.catalogo.fechar();
            });
            if volta {
                voltar_a_exportacao(&ctx);
            }
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_ficha(move |codigo| {
            let codigo = codigo.to_string();
            mudar(&ctx, |c| {
                let _ = c.abrir_ficha(&codigo);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_voltar_lista(move || mudar(&ctx, EstadoDoCatalogo::fechar_ficha));
    }
    {
        let ctx = ctx.clone();
        ui.on_marcar(move |por| {
            let por = por.to_string();
            mudar_tudo(&ctx, |e| {
                match nova_conferencia(&por, &data_da_exportacao()) {
                    Ok(conferencia) => {
                        // A mensagem diz o resultado (também a falha de gravação).
                        let _ = marcar_ferragem(
                            &mut e.catalogo,
                            &mut e.projeto.sessao,
                            Some(conferencia),
                        );
                    }
                    Err(m) => e.catalogo.definir_mensagem(m),
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_desmarcar(move || {
            mudar_tudo(&ctx, |e| {
                let _ = marcar_ferragem(&mut e.catalogo, &mut e.projeto.sessao, None);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_levar_ao_projeto(move || {
            mudar_tudo(&ctx, |e| {
                let _ = levar_ao_projeto(&mut e.catalogo, &mut e.projeto.sessao);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_tabelas(move || mudar(&ctx, EstadoDoCatalogo::abrir_tabelas));
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar_tabelas(move || mudar(&ctx, EstadoDoCatalogo::cancelar_tabelas));
    }
    {
        let ctx = ctx.clone();
        ui.on_acrescentar_linha(move |tabela| {
            mudar(&ctx, |c| c.acrescentar_linha(indice(tabela)));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tirar_linha(move |tabela, linha| {
            mudar(&ctx, |c| c.tirar_linha(indice(tabela), indice(linha)));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_salvar_tabelas(move || {
            mudar_tudo(&ctx, |e| {
                // A mensagem diz o resultado (também a falha de gravação: a edição continua aberta).
                let _ = salvar_tabelas_da_ferragem(&mut e.catalogo, &e.projeto.sessao);
            });
        });
    }
    {
        let ctx = ctx.clone();
        // Digitar só troca o texto do rascunho: sem redesenhar a tela, o campo não perde o foco.
        ui.on_celula_mudou(move |tabela, linha, coluna, texto| {
            if let Ok(mut e) = ctx.estado.try_borrow_mut() {
                e.catalogo.mudar_celula(
                    indice(tabela),
                    indice(linha),
                    indice(coluna),
                    texto.as_str(),
                );
            }
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_descartar(move || mudar(&ctx, EstadoDoCatalogo::descartar_previa));
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar(move || {
            mudar(&ctx, |c| {
                // A falha de gravação já deixou a mensagem na tela.
                let _ = c.aplicar();
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_planilha(move || {
            if ctx.ocupado.replace(true) {
                return;
            }
            let ctx2 = ctx.clone();
            let lancado = slint::spawn_local(async move {
                let escolhido = escolher_planilha().await;
                ctx2.ocupado.set(false);
                let Some(caminho) = escolhido else { return };
                let nome = caminho
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let limite = catalogo::xlsx::Limites::default().arquivo;
                let lido = match std::fs::metadata(&caminho).map(|m| m.len()) {
                    Ok(t) if t > limite => Err(std::io::Error::other(format!(
                        "o arquivo tem mais de {} MB, que é o máximo de uma planilha de catálogo",
                        limite / (1024 * 1024)
                    ))),
                    _ => std::fs::read(&caminho),
                };
                mudar(&ctx2, |c| match lido {
                    Ok(bytes) => c.ler_planilha(&nome, &bytes),
                    Err(e) => c.definir_mensagem(format!("Não foi possível ler {nome}: {e}")),
                });
            });
            if lancado.is_err() {
                ctx.ocupado.set(false);
            }
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_baixar_modelo(move || {
            salvar_planilha(&ctx, "modelo-de-catalogo.xlsx", |_| {
                (EstadoDoCatalogo::modelo_em_branco(), Vec::new())
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_exportar(move || {
            salvar_planilha(&ctx, "catalogo.xlsx", EstadoDoCatalogo::exportar);
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_atualizacao(move || {
            mudar_tudo(&ctx, |e| {
                // A recusa já deixou a frase na faixa.
                let _ =
                    abrir_atualizacao(&mut e.catalogo, &e.projeto.sessao, AlvoDaAtualizacao::Todas);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_atualizar_uma(move || {
            mudar_tudo(&ctx, |e| {
                if let Some(codigo) = e.catalogo.ficha_codigo().map(str::to_owned) {
                    let _ = abrir_atualizacao(
                        &mut e.catalogo,
                        &e.projeto.sessao,
                        AlvoDaAtualizacao::Uma(codigo),
                    );
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar_atualizacao(move || {
            mudar_tudo(&ctx, |e| {
                // A mensagem diz o resultado (também a recusa e a falha).
                let _ = confirmar_atualizacao(&mut e.catalogo, &mut e.projeto.sessao);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar_atualizacao(move || mudar(&ctx, EstadoDoCatalogo::cancelar_atualizacao));
    }
}

/// Gera uma planilha e a grava onde a pessoa escolher, sem bloquear a janela.
fn salvar_planilha(
    ctx: &Ctx,
    nome_sugerido: &'static str,
    gerar: impl FnOnce(&EstadoDoCatalogo) -> (Vec<u8>, Vec<String>) + 'static,
) {
    if ctx.ocupado.replace(true) {
        return;
    }
    let ctx2 = ctx.clone();
    let lancado = slint::spawn_local(async move {
        let escolhido = escolher_destino_da_planilha(nome_sugerido).await;
        ctx2.ocupado.set(false);
        let Some(destino) = escolhido else { return };
        ctx2.com_estado_e_janela(|app, e| {
            let (bytes, avisos) = gerar(&e.catalogo);
            let mensagem = match gravar_de_uma_vez(&destino, &bytes) {
                Ok(()) => {
                    let mut m = format!(
                        "Planilha salva em {}. Ela só tem as colunas do programa; não use para \
                         substituir uma planilha-mestra com anotações ou outras abas.",
                        destino.display()
                    );
                    if !avisos.is_empty() {
                        m.push_str(" Atenção: ");
                        m.push_str(&avisos.join(" "));
                    }
                    m
                }
                Err(erro) => format!("Não foi possível salvar a planilha: {erro}"),
            };
            e.catalogo.definir_mensagem(mensagem);
            espelhar(app, &e.catalogo, &e.projeto.sessao);
        });
    });
    if lancado.is_err() {
        ctx.ocupado.set(false);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};
    use std::collections::BTreeMap;

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-cat-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn t(s: &str) -> Celula {
        Celula::texto(s)
    }
    fn n(s: &str) -> Celula {
        Celula::numero(s)
    }

    /// Uma planilha com uma chapa; `largura` deixa fazer uma versão com erro.
    fn planilha_com_uma_chapa(codigo: &str, largura: Celula) -> Vec<u8> {
        let chapas = vec![
            [
                "código",
                "nome",
                "espessura",
                "comprimento",
                "largura",
                "tem veio",
            ]
            .iter()
            .map(|s| t(s))
            .collect::<Vec<_>>(),
            vec![t(codigo), t("MDF"), n("18"), n("2750"), largura, t("não")],
        ];
        let fitas = vec![
            ["código", "nome", "largura", "espessura"]
                .iter()
                .map(|s| t(s))
                .collect::<Vec<_>>(),
        ];
        let ferragens = vec![
            ["código", "nome", "tipo", "unidade", "modelo"]
                .iter()
                .map(|s| t(s))
                .collect::<Vec<_>>(),
        ];
        escrever(&[
            AbaParaEscrever {
                nome: "Chapas",
                linhas: &chapas,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: "Fitas",
                linhas: &fitas,
                larguras: &[],
            },
            AbaParaEscrever {
                nome: "Ferragens",
                linhas: &ferragens,
                larguras: &[],
            },
        ])
    }

    #[test]
    fn sem_pasta_ou_sem_arquivo_o_catalogo_comeca_vazio() {
        assert!(
            EstadoDoCatalogo::carregar(None)
                .catalogo()
                .materiais
                .is_empty()
        );
        let pasta = pasta_temporaria("vazio");
        let e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(e.catalogo().materiais.is_empty());
        assert_eq!(e.mensagem(), "");
        assert_eq!(e.resumo(), "0 chapas · 0 fitas · 0 ferragens");
    }

    #[test]
    fn ler_confirmar_gravar_e_reabrir() {
        let pasta = pasta_temporaria("gravar");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        e.ler_planilha(
            "catalogo.xlsx",
            &planilha_com_uma_chapa("MDF-18", n("1850")),
        );
        assert!(e.tem_previa() && e.erros().is_empty());
        assert_eq!(
            e.resumo_da_previa(),
            "1 novo · 0 alterados · 0 removidos · 0 iguais"
        );
        let linhas = e.linhas();
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].situacao, Situacao::Novo);
        // Ainda não aplicou: o catálogo em uso e o disco não mudaram.
        assert!(e.catalogo().materiais.is_empty());
        assert!(!pasta.join(ARQUIVO).exists());

        e.aplicar().unwrap();
        assert!(!e.tem_previa());
        assert_eq!(e.catalogo().materiais.len(), 1);
        assert!(pasta.join(ARQUIVO).exists());
        assert!(!pasta.join("catalogo.json.tmp").exists());
        assert_eq!(e.resumo(), "1 chapa · 0 fitas · 0 ferragens");
        assert!(e.mensagem().contains("1 novos"), "{}", e.mensagem());

        // Reabrindo o programa, o catálogo volta.
        let de_novo = EstadoDoCatalogo::carregar(Some(&pasta));
        assert_eq!(de_novo.catalogo(), e.catalogo());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn planilha_com_erro_nao_muda_nada_e_lista_os_erros() {
        let pasta = pasta_temporaria("erro");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        e.ler_planilha("boa.xlsx", &planilha_com_uma_chapa("MDF-18", n("1850")));
        e.aplicar().unwrap();
        let antes = e.catalogo().clone();

        e.ler_planilha("ruim.xlsx", &planilha_com_uma_chapa("MDF-20", t("larga")));
        assert!(!e.tem_previa());
        assert_eq!(e.erros().len(), 1, "{:?}", e.erros());
        assert!(e.erros()[0].contains("linha 2"), "{:?}", e.erros());
        assert_eq!(e.catalogo(), &antes);
        assert!(e.mensagem().contains("recusada inteira"));
        // O arquivo do disco continua o bom.
        assert_eq!(EstadoDoCatalogo::carregar(Some(&pasta)).catalogo(), &antes);

        // Lixo que nem é planilha.
        e.ler_planilha("texto.csv", b"a;b");
        assert!(e.erros()[0].contains(".xlsx"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn prévia_mostra_alterados_e_removidos_e_descartar_nao_muda_nada() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        // Mesma chapa com outra largura e um código novo no lugar do antigo.
        e.ler_planilha("b.xlsx", &planilha_com_uma_chapa("A", n("1830")));
        let l = e.linhas();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].situacao, Situacao::Alterado);
        assert!(l[0].detalhe.contains("largura"), "{}", l[0].detalhe);
        e.descartar_previa();
        assert!(!e.tem_previa());
        assert_eq!(e.catalogo().materiais[0].revisao, 1);

        e.ler_planilha("c.xlsx", &planilha_com_uma_chapa("B", n("1850")));
        let situacoes: Vec<Situacao> = e.linhas().iter().map(|l| l.situacao).collect();
        assert_eq!(situacoes, vec![Situacao::Novo, Situacao::Removido]);
        e.fechar();
        assert!(!e.tem_previa(), "fechar a tela descarta a prévia");
        assert_eq!(e.catalogo().materiais[0].codigo, "A");
    }

    #[test]
    fn mesma_planilha_nao_muda_nada() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        assert!(e.tem_previa() && !e.previa_muda_algo());
        assert!(e.mensagem().contains("nada mudou"));
    }

    #[test]
    fn falha_ao_gravar_deixa_o_catalogo_e_a_previa_como_estavam() {
        // O "arquivo do catálogo" é uma pasta: gravar falha.
        let pasta = pasta_temporaria("falha");
        std::fs::create_dir_all(pasta.join(ARQUIVO)).unwrap();
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(
            e.mensagem().contains("Não foi possível ler"),
            "{}",
            e.mensagem()
        );
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        assert!(e.aplicar().is_err());
        assert!(e.catalogo().materiais.is_empty());
        assert!(e.tem_previa());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn aplicar_sobre_arquivo_quebrado_guarda_o_anterior_ao_lado() {
        let pasta = pasta_temporaria("anterior");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(ARQUIVO), "{ não é json").unwrap();
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        assert_eq!(
            std::fs::read_to_string(pasta.join("catalogo.json.anterior")).unwrap(),
            "{ não é json"
        );
        assert!(
            EstadoDoCatalogo::carregar(Some(&pasta))
                .catalogo()
                .material("A")
                .is_some()
        );
        // Depois de gravar, o arquivo é bom: gravar de novo não cria outra cópia por cima.
        std::fs::write(pasta.join("catalogo.json.anterior"), "marca").unwrap();
        e.ler_planilha("b.xlsx", &planilha_com_uma_chapa("B", n("1850")));
        e.aplicar().unwrap();
        assert_eq!(
            std::fs::read_to_string(pasta.join("catalogo.json.anterior")).unwrap(),
            "marca"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn sem_pasta_a_mensagem_avisa_que_vale_so_nesta_sessao() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        assert!(e.mensagem().contains("só nesta sessão"), "{}", e.mensagem());
    }

    #[test]
    fn gravar_de_uma_vez_nao_deixa_temporario_nem_mexe_no_anterior_se_falha() {
        let pasta = pasta_temporaria("atomico");
        std::fs::create_dir_all(&pasta).unwrap();
        let destino = pasta.join("x.bin");
        gravar_de_uma_vez(&destino, b"um").unwrap();
        gravar_de_uma_vez(&destino, b"dois").unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), b"dois");
        assert!(!pasta.join("x.bin.tmp").exists());
        // O destino é uma pasta: o renomear falha, o temporário some.
        let ocupado = pasta.join("pasta");
        std::fs::create_dir_all(ocupado.join("dentro")).unwrap();
        assert!(gravar_de_uma_vez(&ocupado, b"x").is_err());
        assert!(!pasta.join("pasta.tmp").exists());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_quebrado_e_mantido_e_a_tela_explica() {
        let pasta = pasta_temporaria("quebrado");
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(ARQUIVO), "{ não é json").unwrap();
        let e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(e.catalogo().materiais.is_empty());
        assert!(e.mensagem().contains("mantido"), "{}", e.mensagem());
        assert_eq!(
            std::fs::read_to_string(pasta.join(ARQUIVO)).unwrap(),
            "{ não é json"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn modelo_em_branco_e_exportacao_abrem_de_volta() {
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        e.ler_planilha("modelo.xlsx", &EstadoDoCatalogo::modelo_em_branco());
        // As 7 genéricas entram no catálogo vazio (a prévia muda); a linha de exemplo não.
        assert!(e.tem_previa() && e.previa_muda_algo());
        assert_eq!(e.avisos().len(), 4, "as quatro linhas de exemplo");
        e.ler_planilha("a.xlsx", &planilha_com_uma_chapa("A", n("1850")));
        e.aplicar().unwrap();
        let (bytes, avisos) = e.exportar();
        assert!(avisos.is_empty());
        e.ler_planilha("volta.xlsx", &bytes);
        assert!(e.tem_previa() && !e.previa_muda_algo());
    }

    #[test]
    fn a_mudanca_de_codigo_sai_como_codigo_em_o_sistema() {
        assert_eq!(
            texto_da_mudanca("codigos_externos.Leo (SP): (vazio) → L-1"),
            "código em Leo (SP): (vazio) → L-1"
        );
        assert_eq!(
            texto_da_mudanca("codigos_externos.marcenaria_app: MA-1 → MA-2"),
            "código em Marcenaria App: MA-1 → MA-2"
        );
        // Outro campo sai como veio.
        assert_eq!(texto_da_mudanca("nome: A → B"), "nome: A → B");
    }

    #[test]
    fn o_item_novo_mostra_os_codigos_em_ordem_de_sistema() {
        let mut c = CatalogoDaEmpresa::default();
        c.materiais.push(Material {
            nome: "MDF Branco 18".into(),
            codigo: "MDF-B18".into(),
            revisao: 1,
            codigos_externos: BTreeMap::from([
                ("Zeta".to_owned(), "Z-1".to_owned()),
                ("acme".to_owned(), "A-1".to_owned()),
                ("marcenaria_app".to_owned(), "MA-1".to_owned()),
            ]),
            tipo: TipoMaterial::Chapa {
                espessura: modelo::Medida::de_decimos(180),
                comprimento: modelo::Medida::de_decimos(27500),
                largura: modelo::Medida::de_decimos(18500),
                tem_veio: false,
                refilo: modelo::Medida::ZERO,
            },
            cor: None,
            textura: None,
            aparencia: None,
        });
        let detalhe = detalhe_do_codigo(&c, "MDF-B18", TipoDeItem::Chapa).expect("o item existe");
        // Os códigos vêm antes do resto, em ordem de sistema, porque a coluna corta o fim do texto.
        assert_eq!(
            detalhe,
            "códigos: acme A-1, Marcenaria App MA-1, Zeta Z-1 · 18 mm · 2.750 × 1.850 mm · sem veio · revisão 1"
        );
        // Sem código, a descrição fica como era.
        c.materiais[0].codigos_externos.clear();
        assert_eq!(
            detalhe_do_codigo(&c, "MDF-B18", TipoDeItem::Chapa).unwrap(),
            "18 mm · 2.750 × 1.850 mm · sem veio · revisão 1"
        );
    }
}

#[cfg(test)]
mod testes_da_ficha {
    use super::*;
    use std::collections::BTreeMap;

    fn pasta_temporaria(nome: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("axiordos-cat-ficha-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn chapa() -> Material {
        Material {
            nome: "MDF Branco 18".into(),
            codigo: "MDF-B18".into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: modelo::Medida::de_decimos(180),
                comprimento: modelo::Medida::de_decimos(27500),
                largura: modelo::Medida::de_decimos(18500),
                tem_veio: false,
                refilo: modelo::Medida::ZERO,
            },
            cor: Some([200, 200, 200]),
            textura: None,
            aparencia: None,
        }
    }

    fn minifix(conferido: Option<Conferencia>) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: "Minifix 15".into(),
            codigo: "MIN-15".into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra: RegraFuracao::minifix(),
            conferido_em: conferido,
        }
    }

    fn catalogo(conferido: Option<Conferencia>) -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![chapa()],
            itens: vec![minifix(conferido)],
            ..CatalogoDaEmpresa::default()
        }
    }

    fn marca() -> Conferencia {
        Conferencia {
            data: "2026-12-24".into(),
            por: "Ana".into(),
        }
    }

    fn em_memoria(cat: CatalogoDaEmpresa) -> EstadoDoCatalogo {
        EstadoDoCatalogo::em_memoria(cat)
    }

    /// Um projeto com a cópia do minifix trazida do catálogo `cat`.
    fn sessao_com_copia(cat: &CatalogoDaEmpresa) -> Sessao {
        let mut s = Sessao::nova();
        s.trazer_item_do_catalogo(cat, "MIN-15").expect("trazer");
        s
    }

    #[test]
    fn marca_fecha_recarrega_da_pasta_e_continua_marcada() {
        let pasta = pasta_temporaria("marca");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        let (bytes, _) = exportar(&catalogo(None), None);
        e.ler_planilha("catalogo.xlsx", &bytes);
        e.aplicar().expect("aplicar");
        e.abrir();
        e.abrir_ficha("MIN-15").expect("abrir a ficha");
        e.marcar(Some(marca())).expect("marcar");
        assert_eq!(
            e.catalogo().item("MIN-15").expect("item").conferido_em,
            Some(marca())
        );
        e.fechar();
        let de_novo = EstadoDoCatalogo::carregar(Some(&pasta));
        assert_eq!(
            de_novo
                .catalogo()
                .item("MIN-15")
                .expect("item")
                .conferido_em,
            Some(marca())
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn falha_de_gravacao_na_marca_nao_muda_nada() {
        let pasta = pasta_temporaria("falha");
        // O arquivo do catálogo é uma pasta: a troca do arquivo falha.
        std::fs::create_dir_all(pasta.join(ARQUIVO)).expect("pasta");
        let mut e = EstadoDoCatalogo {
            caminho: Some(pasta.join(ARQUIVO)),
            ..em_memoria(catalogo(None))
        };
        e.abrir_ficha("MIN-15").expect("abrir a ficha");
        assert!(e.marcar(Some(marca())).is_err());
        assert_eq!(
            e.catalogo().item("MIN-15").expect("item").conferido_em,
            None
        );
        assert!(
            e.mensagem().contains("Não foi possível gravar"),
            "{}",
            e.mensagem()
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn previa_aberta_nao_perde_a_marca_depois_de_aplicar() {
        let mut e = em_memoria(catalogo(None));
        let (bytes, _) = exportar(&catalogo(None), None);
        e.ler_planilha("igual.xlsx", &bytes);
        assert!(e.tem_previa());
        e.abrir_ficha("MIN-15").expect("abrir a ficha");
        e.marcar(Some(marca())).expect("marcar com a prévia aberta");
        e.aplicar().expect("aplicar");
        assert_eq!(
            e.catalogo().item("MIN-15").expect("item").conferido_em,
            Some(marca())
        );
    }

    #[test]
    fn mensagem_de_cada_caso_do_projeto() {
        let cat = catalogo(None);

        // Sem uso no projeto.
        let mut e = em_memoria(cat.clone());
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = Sessao::nova();
        marcar_ferragem(&mut e, &mut s, Some(marca())).expect("marcar");
        assert!(
            e.mensagem().contains("marcada como conferida no catálogo"),
            "{}",
            e.mensagem()
        );
        assert!(
            e.mensagem()
                .contains("O projeto aberto não usa esta ferragem."),
            "{}",
            e.mensagem()
        );

        // Cópia igual: marcada na cópia.
        let mut e = em_memoria(cat.clone());
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&cat);
        marcar_ferragem(&mut e, &mut s, Some(marca())).expect("marcar");
        assert!(
            e.mensagem().contains("a cópia foi marcada."),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            0
        );

        // Desmarcar: a conferência sai do catálogo e da cópia.
        let mut e = em_memoria(catalogo(Some(marca())));
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&catalogo(Some(marca())));
        marcar_ferragem(&mut e, &mut s, None).expect("desmarcar");
        assert!(
            e.mensagem().contains("saiu do catálogo"),
            "{}",
            e.mensagem()
        );
        assert!(
            e.mensagem().contains("a conferência saiu da cópia."),
            "{}",
            e.mensagem()
        );

        // Cópia com medidas (regra) diferentes: não recebe.
        let mut cavilha = catalogo(None);
        cavilha.itens[0].regra = RegraFuracao::cavilha();
        let mut s = sessao_com_copia(&cavilha);
        let mut e = em_memoria(cat.clone());
        e.abrir_ficha("MIN-15").expect("ficha");
        marcar_ferragem(&mut e, &mut s, Some(marca())).expect("marcar");
        assert!(
            e.mensagem()
                .contains("medidas diferentes e não recebeu a conferência"),
            "{}",
            e.mensagem()
        );

        // Projeto em somente leitura: a cópia não recebe.
        let mut s = sessao_com_copia(&cat);
        s.definir_somente_leitura(true);
        let mut e = em_memoria(cat.clone());
        e.abrir_ficha("MIN-15").expect("ficha");
        marcar_ferragem(&mut e, &mut s, Some(marca())).expect("marcar");
        assert!(
            e.mensagem().contains("somente leitura e não recebeu"),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            1
        );
    }

    #[test]
    fn levar_ao_projeto_copia_a_conferencia_sem_regravar_o_catalogo() {
        let mut s = sessao_com_copia(&catalogo(None));
        let mut e = em_memoria(catalogo(Some(marca())));
        e.abrir_ficha("MIN-15").expect("ficha");
        let antes = e.catalogo().clone();
        levar_ao_projeto(&mut e, &mut s).expect("levar");
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            0
        );
        assert!(
            e.mensagem().contains("Conferência levada para 1 cópia"),
            "{}",
            e.mensagem()
        );
        assert_eq!(e.catalogo(), &antes);
    }

    #[test]
    fn levar_recusa_ferragem_sem_conferencia_no_catalogo() {
        let cat = catalogo(None);
        let mut s = sessao_com_copia(&cat);
        let mut e = em_memoria(cat);
        e.abrir_ficha("MIN-15").expect("ficha");
        assert!(levar_ao_projeto(&mut e, &mut s).is_err());
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            1
        );
    }

    #[test]
    fn atalho_com_codigo_ausente_abre_a_lista_com_a_explicacao() {
        let mut e = em_memoria(catalogo(None));
        e.abrir_pela_exportacao("NAO-EXISTE", "Puxador X");
        assert!(e.aberta);
        assert!(e.ficha().is_none());
        assert_eq!(
            e.mensagem(),
            "A ferragem Puxador X (NAO-EXISTE) está no projeto e não está no catálogo da empresa. Cadastre-a na planilha para conferir a furação."
        );
        assert!(e.tomar_volta_a_exportacao());
        assert!(!e.tomar_volta_a_exportacao());
    }

    #[test]
    fn atalho_com_codigo_presente_abre_a_ficha() {
        let mut e = em_memoria(catalogo(None));
        e.abrir_pela_exportacao("MIN-15", "Minifix 15");
        assert_eq!(e.ficha_codigo(), Some("MIN-15"));
        assert!(e.ficha().is_some());
    }

    #[test]
    fn so_ferragem_que_fura_tem_o_botao_de_conferir() {
        let mut cat = catalogo(None);
        cat.itens.push(ItemFerragem {
            codigo: "ROL".into(),
            nome: "Roldana".into(),
            regra: RegraFuracao::SemUsinagem,
            ..minifix(None)
        });
        let e = em_memoria(cat);
        let linhas = e.linhas();
        let de = |c: &str| linhas.iter().find(|l| l.codigo == c).expect("linha");
        assert!(de("MIN-15").pode_conferir);
        assert!(!de("ROL").pode_conferir);
        assert!(!de("MDF-B18").pode_conferir);
        assert!(de("ROL").detalhe.contains("não fura"));
    }

    #[test]
    fn ficha_mostra_situacao_copia_e_medidas() {
        let cat = catalogo(Some(marca()));
        let mut e = em_memoria(cat);
        e.abrir_ficha("MIN-15").expect("ficha");
        let s = Sessao::nova();
        let f = e.ficha_tela(&s).expect("ficha aberta");
        assert!(f.conferida);
        assert_eq!(f.situacao, "Conferida em 24/12/2026 por Ana");
        assert_eq!(f.copia, "O projeto aberto não usa esta ferragem.");
        assert_eq!(f.quem, "Ana");
        assert!(!f.pode_levar);
        assert!(f.medidas.iter().any(|m| m.nome == "Diâmetro do tambor"));
    }

    #[test]
    fn ficha_de_ferragem_que_nao_fura_e_recusada() {
        let mut cat = catalogo(None);
        cat.itens.push(ItemFerragem {
            codigo: "ROL".into(),
            nome: "Roldana".into(),
            regra: RegraFuracao::SemUsinagem,
            ..minifix(None)
        });
        let mut e = em_memoria(cat);
        assert!(e.abrir_ficha("ROL").is_err());
        assert!(e.abrir_ficha("NAO-EXISTE").is_err());
        assert!(e.ficha().is_none());
    }

    #[test]
    fn data_vai_para_a_tela_como_dia_mes_ano() {
        assert_eq!(data_para_tela("2026-12-24"), "24/12/2026");
        assert_eq!(data_para_tela("sem data"), "sem data");
    }

    /// O catálogo com o minifix trocado para a cavilha (a regra que a planilha pode trazer).
    fn catalogo_com_cavilha() -> CatalogoDaEmpresa {
        let mut c = catalogo(None);
        c.itens[0].regra = RegraFuracao::cavilha();
        c
    }

    #[test]
    fn sem_pasta_marcar_e_desmarcar_avisam_que_vale_so_nesta_sessao() {
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        e.marcar(Some(marca())).expect("marcar");
        assert!(e.mensagem().contains(AVISO_SEM_PASTA), "{}", e.mensagem());
        e.marcar(None).expect("desmarcar");
        assert!(e.mensagem().contains(AVISO_SEM_PASTA), "{}", e.mensagem());
    }

    #[test]
    fn desmarcar_com_catalogo_sem_marca_nao_regrava_e_tira_a_da_copia() {
        let pasta = pasta_temporaria("desmarcar-sem-marca");
        let _ = std::fs::create_dir_all(&pasta);
        let mut e = EstadoDoCatalogo {
            caminho: Some(pasta.join(ARQUIVO)),
            ..em_memoria(catalogo(None))
        };
        e.abrir_ficha("MIN-15").expect("ficha");
        // A cópia do projeto está marcada; o catálogo, não.
        let mut s = sessao_com_copia(&catalogo(Some(marca())));
        marcar_ferragem(&mut e, &mut s, None).expect("desmarcar");
        assert!(
            !pasta.join(ARQUIVO).exists(),
            "o catálogo não deve ser gravado de novo"
        );
        assert!(
            e.mensagem()
                .contains("já estava sem conferência no catálogo"),
            "{}",
            e.mensagem()
        );
        assert!(
            e.mensagem().contains("a conferência saiu da cópia."),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            1
        );
        // Desfazer devolve a marca à cópia do projeto.
        assert!(
            s.desfazer()
                .expect("passo")
                .starts_with("Desmarcar a conferência de")
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            0
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn desmarcar_aparece_so_com_copia_marcada_e_catalogo_sem_marca() {
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        let s = sessao_com_copia(&catalogo(Some(marca())));
        let f = e.ficha_tela(&s).expect("ficha aberta");
        assert!(!f.conferida);
        assert!(f.pode_desmarcar, "a cópia marcada deixa desmarcar");
        assert_eq!(f.copia, "No projeto aberto, a cópia está conferida.");
        // Sem cópia marcada e sem marca no catálogo, não há o que desmarcar.
        let sem = Sessao::nova();
        assert!(!e.ficha_tela(&sem).expect("ficha").pode_desmarcar);
    }

    #[test]
    fn copia_de_regra_diferente_marcada_diz_que_a_exportacao_usa_a_dela() {
        let cavilha = catalogo_com_cavilha();
        let mut s = sessao_com_copia(&cavilha);
        s.conferir_ferragem("MIN-15", &RegraFuracao::cavilha(), Some(marca()))
            .expect("marcar a cópia de regra diferente");
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        let f = e.ficha_tela(&s).expect("ficha aberta");
        assert!(
            f.copia.contains(
                "tem medidas diferentes das do catálogo e está marcada como conferida: a exportação usa as medidas dela."
            ),
            "{}",
            f.copia
        );
        assert!(!f.copia.contains("não recebe"), "{}", f.copia);
        // Desmarcar vale só para a mesma regra: a cópia de regra diferente não entra nisso.
        assert!(!f.pode_desmarcar);
    }

    #[test]
    fn copia_de_regra_diferente_sem_marca_diz_que_nao_recebe() {
        let s = sessao_com_copia(&catalogo_com_cavilha());
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        let f = e.ficha_tela(&s).expect("ficha aberta");
        assert!(
            f.copia
                .contains("tem medidas diferentes das do catálogo e não recebe a conferência."),
            "{}",
            f.copia
        );
        assert!(!f.pode_desmarcar);
    }

    #[test]
    fn previa_que_muda_a_regra_marcar_e_aplicar_tira_a_marca() {
        let mut e = em_memoria(catalogo(None));
        let (bytes, _) = exportar(&catalogo_com_cavilha(), None);
        e.ler_planilha("cavilha.xlsx", &bytes);
        assert!(e.previa_muda_algo());
        e.abrir_ficha("MIN-15").expect("ficha");
        e.marcar(Some(marca())).expect("marcar com a prévia aberta");
        e.aplicar().expect("aplicar");
        let item = e.catalogo().item("MIN-15").expect("item");
        assert_eq!(item.regra, RegraFuracao::cavilha());
        assert_eq!(item.conferido_em, None, "a regra mudou: a marca sai");
    }

    #[test]
    fn falha_de_gravacao_em_marcar_ferragem_nao_toca_no_projeto() {
        let pasta = pasta_temporaria("falha-projeto");
        // O arquivo do catálogo é uma pasta: a troca do arquivo falha.
        std::fs::create_dir_all(pasta.join(ARQUIVO)).expect("pasta");
        let mut e = EstadoDoCatalogo {
            caminho: Some(pasta.join(ARQUIVO)),
            ..em_memoria(catalogo(None))
        };
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&catalogo(None));
        assert!(marcar_ferragem(&mut e, &mut s, Some(marca())).is_err());
        assert!(
            e.mensagem().contains("Não foi possível gravar"),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            1,
            "o projeto não recebe a marca quando o catálogo não grava"
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn levar_ao_projeto_em_somente_leitura_recusa_e_nao_muda_a_copia() {
        let mut s = sessao_com_copia(&catalogo(None));
        s.definir_somente_leitura(true);
        let mut e = em_memoria(catalogo(Some(marca())));
        e.abrir_ficha("MIN-15").expect("ficha");
        assert!(levar_ao_projeto(&mut e, &mut s).is_err());
        assert!(
            e.mensagem().contains("somente leitura e não recebeu"),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            1
        );
    }

    #[test]
    fn tubo_do_cabideiro_nao_tem_botao_nem_ficha() {
        let mut cat = catalogo(None);
        cat.itens.push(ItemFerragem {
            codigo: "TUBO".into(),
            nome: "Tubo do cabideiro".into(),
            regra: RegraFuracao::tubo_cabideiro(),
            ..minifix(None)
        });
        let mut e = em_memoria(cat);
        let linhas = e.linhas();
        let tubo = linhas.iter().find(|l| l.codigo == "TUBO").expect("linha");
        assert!(!tubo.pode_conferir);
        assert!(tubo.detalhe.contains("não fura"), "{}", tubo.detalhe);
        assert!(e.abrir_ficha("TUBO").is_err());
    }

    #[test]
    fn abrir_limpa_a_mensagem_de_uso_anterior() {
        let mut e = em_memoria(catalogo(None));
        e.definir_mensagem("mensagem velha");
        e.abrir();
        assert_eq!(e.mensagem(), "");
    }

    #[test]
    fn abrir_mantem_o_aviso_do_arquivo_ilegivel() {
        let pasta = pasta_temporaria("ilegivel");
        std::fs::create_dir_all(&pasta).expect("pasta");
        std::fs::write(pasta.join(ARQUIVO), "isto não é um catálogo").expect("escrever");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        assert!(
            e.mensagem()
                .contains("Não foi possível ler o catálogo salvo")
        );
        e.definir_mensagem("mensagem velha");
        e.abrir();
        assert!(
            e.mensagem()
                .contains("Não foi possível ler o catálogo salvo"),
            "{}",
            e.mensagem()
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn desmarcar_com_copia_em_somente_leitura_diz_que_ela_continua_marcada() {
        let mut e = em_memoria(catalogo(Some(marca())));
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&catalogo(Some(marca())));
        s.definir_somente_leitura(true);
        marcar_ferragem(&mut e, &mut s, None).expect("desmarcar no catálogo");
        assert!(
            e.mensagem().contains(
                "O projeto aberto está em somente leitura: a cópia continua marcada como conferida."
            ),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            0,
            "a cópia não pode ter saído da marca"
        );
    }

    #[test]
    fn desmarcar_so_com_copia_de_regra_diferente_diz_que_nao_mudou() {
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&catalogo_com_cavilha());
        marcar_ferragem(&mut e, &mut s, None).expect("desmarcar");
        assert!(
            e.mensagem()
                .contains("No projeto aberto, a cópia tem medidas diferentes e não mudou."),
            "{}",
            e.mensagem()
        );
        assert!(
            !e.mensagem().contains("continua marcada"),
            "{}",
            e.mensagem()
        );
    }

    #[test]
    fn desmarcar_so_com_copia_de_regra_diferente_marcada_diz_que_continua_marcada() {
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&catalogo_com_cavilha());
        s.conferir_ferragem("MIN-15", &RegraFuracao::cavilha(), Some(marca()))
            .expect("marcar a cópia de regra diferente");
        marcar_ferragem(&mut e, &mut s, None).expect("desmarcar");
        assert!(
            e.mensagem().contains(
                "No projeto aberto, a cópia tem medidas diferentes e não mudou e continua marcada como conferida."
            ),
            "{}",
            e.mensagem()
        );
        // Desmarcar mexe só na cópia de mesma regra: a de regra diferente segue marcada.
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::cavilha())
                .iguais_sem_conferencia,
            0
        );
    }

    #[test]
    fn desmarcar_com_copias_iguais_e_diferentes_complementa_a_frase() {
        // Uma cópia de mesma regra marcada e outra de regra diferente, também marcada.
        let mut e = em_memoria(catalogo(Some(marca())));
        e.abrir_ficha("MIN-15").expect("ficha");
        let mut s = sessao_com_copia(&catalogo(Some(marca())));
        s.trazer_item_do_catalogo(&catalogo_com_cavilha(), "MIN-15")
            .expect("trazer a cópia de regra diferente");
        s.conferir_ferragem("MIN-15", &RegraFuracao::cavilha(), Some(marca()))
            .expect("marcar a de regra diferente");
        marcar_ferragem(&mut e, &mut s, None).expect("desmarcar");
        assert!(
            e.mensagem().contains(
                "A cópia com medidas diferentes não mudou e continua marcada como conferida."
            ),
            "{}",
            e.mensagem()
        );
        assert!(
            e.mensagem().contains("a conferência saiu da cópia."),
            "{}",
            e.mensagem()
        );
    }

    #[test]
    fn atalho_com_arquivo_ilegivel_leva_o_aviso_nos_dois_caminhos() {
        let aviso = "Não foi possível ler o catálogo salvo: arquivo de teste.";
        let mut e = EstadoDoCatalogo {
            arquivo_ilegivel: true,
            aviso_do_arquivo: aviso.into(),
            ..em_memoria(catalogo(None))
        };
        // Código que não está no catálogo: a explicação e o aviso.
        e.abrir_pela_exportacao("NAO-EXISTE", "Puxador X");
        assert!(
            e.mensagem().contains("não está no catálogo da empresa"),
            "{}",
            e.mensagem()
        );
        assert!(e.mensagem().contains(aviso), "{}", e.mensagem());
        // Código que está no catálogo: a ficha abre e o aviso segue na mensagem.
        e.abrir_pela_exportacao("MIN-15", "Minifix 15");
        assert_eq!(e.ficha_codigo(), Some("MIN-15"));
        assert_eq!(e.mensagem(), aviso);
    }

    #[test]
    fn detalhe_da_ferragem_traz_a_furacao_primeiro() {
        let linha = |e: &EstadoDoCatalogo| {
            e.linhas()
                .into_iter()
                .find(|l| l.codigo == "MIN-15")
                .expect("a linha da ferragem")
                .detalhe
        };
        assert_eq!(
            linha(&em_memoria(catalogo(None))),
            "furação NÃO conferida · minifix · un · revisão 1"
        );
        assert_eq!(
            linha(&em_memoria(catalogo(Some(marca())))),
            "furação conferida · minifix · un · revisão 1"
        );
        let mut sem_furo = catalogo(None);
        sem_furo.itens[0].regra = RegraFuracao::sem_usinagem();
        assert_eq!(
            linha(&em_memoria(sem_furo)),
            "não fura · sem usinagem (roldanas) · un · revisão 1"
        );
    }

    // ---- edição das tabelas da regra ----

    /// Uma ferragem a mais, com a regra dada (para os títulos das outras regras).
    fn item_com_regra(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            codigo: codigo.into(),
            nome: codigo.into(),
            regra,
            ..minifix(None)
        }
    }

    /// O estado com a ficha do minifix aberta e a edição das tabelas aberta.
    fn editando(conferido: Option<Conferencia>) -> EstadoDoCatalogo {
        let mut e = em_memoria(catalogo(conferido));
        e.abrir_ficha("MIN-15").expect("ficha");
        e.abrir_tabelas();
        e
    }

    /// As linhas (limite, valor) de uma tabela da edição.
    fn textos(e: &EstadoDoCatalogo, tabela: usize) -> Vec<(String, String)> {
        e.rascunho.as_ref().expect("edição aberta")[tabela]
            .linhas
            .iter()
            .map(|l| (l.limite.clone(), l.valor.clone()))
            .collect()
    }

    fn par(limite: &str, valor: &str) -> (String, String) {
        (limite.to_owned(), valor.to_owned())
    }

    #[test]
    fn abrir_tabelas_traz_as_do_minifix_em_texto() {
        let e = editando(None);
        assert_eq!(textos(&e, 0), vec![par("15", "12,5"), par("18", "13,5")]);
        assert_eq!(textos(&e, 1), vec![par("400", "2"), par("", "3")]);
    }

    #[test]
    fn abrir_tabelas_nao_faz_nada_sem_ficha_ou_sem_tabela() {
        let mut sem_ficha = em_memoria(catalogo(None));
        sem_ficha.abrir_tabelas();
        assert!(sem_ficha.rascunho.is_none());

        let mut sem_tabela = em_memoria(catalogo_com_cavilha());
        sem_tabela.abrir_ficha("MIN-15").expect("ficha");
        sem_tabela.abrir_tabelas();
        assert!(sem_tabela.rascunho.is_none());
        assert!(
            sem_tabela.mensagem().is_empty(),
            "{}",
            sem_tabela.mensagem()
        );
    }

    #[test]
    fn mudar_celula_troca_o_texto_sem_mexer_no_catalogo() {
        let mut e = editando(None);
        let catalogo_antes = e.catalogo().clone();
        e.mudar_celula(0, 1, 1, "13");
        e.mudar_celula(1, 0, 0, "300");
        assert_eq!(textos(&e, 0)[1], par("18", "13"));
        assert_eq!(textos(&e, 1)[0], par("300", "2"));
        assert_eq!(e.catalogo(), &catalogo_antes);
    }

    #[test]
    fn indices_e_colunas_fora_nao_dao_panico_nem_mudam_nada() {
        let mut e = editando(None);
        let antes = e.rascunho.clone();
        e.mudar_celula(9, 0, 0, "x");
        e.mudar_celula(0, 99, 0, "x");
        e.mudar_celula(0, 0, 2, "x");
        e.mudar_celula(0, 0, 5, "x");
        e.acrescentar_linha(7);
        e.tirar_linha(7, 0);
        e.tirar_linha(0, 9);
        assert_eq!(e.rascunho, antes);

        // Sem edição aberta, nada disso faz nada.
        let mut sem = em_memoria(catalogo(None));
        sem.mudar_celula(0, 0, 0, "1");
        sem.acrescentar_linha(0);
        sem.tirar_linha(0, 0);
        assert!(sem.rascunho.is_none());
    }

    #[test]
    fn acrescentar_e_tirar_nas_posicoes_certas() {
        let mut e = editando(None);
        // Tambor: a linha nova vai no fim.
        e.acrescentar_linha(0);
        assert_eq!(
            textos(&e, 0),
            vec![par("15", "12,5"), par("18", "13,5"), par("", "")]
        );
        // Quantidade: a nova entra antes da última (a aberta segue no fim).
        e.acrescentar_linha(1);
        assert_eq!(
            textos(&e, 1),
            vec![par("400", "2"), par("", ""), par("", "3")]
        );
        // Quantidade: a linha do meio sai; a última (aberta) não sai.
        e.tirar_linha(1, 1);
        assert_eq!(textos(&e, 1), vec![par("400", "2"), par("", "3")]);
        e.tirar_linha(1, 1);
        assert_eq!(textos(&e, 1), vec![par("400", "2"), par("", "3")]);
        // Tambor: a primeira sai; a última linha que sobra, a única, não sai.
        e.tirar_linha(0, 0);
        assert_eq!(textos(&e, 0), vec![par("18", "13,5"), par("", "")]);
        e.tirar_linha(0, 1);
        assert_eq!(textos(&e, 0), vec![par("18", "13,5")]);
        e.tirar_linha(0, 0);
        assert_eq!(textos(&e, 0), vec![par("18", "13,5")]);
    }

    #[test]
    fn erro_de_valor_mantem_a_edicao_e_diz_a_linha() {
        // Tambor, linha 2: profundidade 20 não cabe na espessura 18.
        let mut e = editando(None);
        e.mudar_celula(0, 1, 1, "20");
        let antes = e.catalogo().clone();
        assert!(e.salvar_tabelas().is_err());
        assert!(e.rascunho.is_some());
        assert_eq!(e.catalogo(), &antes);
        assert!(
            e.mensagem().contains("Profundidade do tambor, linha 2"),
            "{}",
            e.mensagem()
        );
        assert!(e.mensagem().contains("vaza a chapa"), "{}", e.mensagem());

        // Quantidade, linha 1: zero não é quantidade.
        let mut e = editando(None);
        e.mudar_celula(1, 0, 1, "0");
        assert!(e.salvar_tabelas().is_err());
        assert!(e.rascunho.is_some());
        assert!(
            e.mensagem().contains("Quantidade, linha 1"),
            "{}",
            e.mensagem()
        );
    }

    #[test]
    fn salvar_tabelas_grava_e_a_tabela_continua_depois_de_recarregar() {
        let pasta = pasta_temporaria("tabelas-salvar");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        let (bytes, _) = exportar(&catalogo(None), None);
        e.ler_planilha("catalogo.xlsx", &bytes);
        e.aplicar().expect("aplicar");
        e.abrir();
        e.abrir_ficha("MIN-15").expect("ficha");
        e.abrir_tabelas();
        let (nome, revisao) = {
            let item = e.catalogo().item("MIN-15").expect("item");
            (item.nome.clone(), item.revisao)
        };
        e.mudar_celula(0, 0, 1, "11");
        assert_eq!(e.salvar_tabelas(), Ok(true));
        assert!(e.rascunho.is_none());
        assert!(
            e.mensagem().contains(&format!(
                "Medidas de {nome} gravadas no catálogo (revisão {}).",
                revisao + 1
            )),
            "{}",
            e.mensagem()
        );
        let de_novo = EstadoDoCatalogo::carregar(Some(&pasta));
        let regra = &de_novo.catalogo().item("MIN-15").expect("item").regra;
        assert_eq!(tabelas_da_regra(regra)[0].linhas[0].valor, "11");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn falha_de_gravacao_ao_salvar_mantem_rascunho_e_catalogo() {
        let pasta = pasta_temporaria("tabelas-falha");
        // O arquivo do catálogo é uma pasta: a troca do arquivo falha.
        std::fs::create_dir_all(pasta.join(ARQUIVO)).expect("pasta");
        let mut e = EstadoDoCatalogo {
            caminho: Some(pasta.join(ARQUIVO)),
            ..editando(None)
        };
        e.mudar_celula(0, 0, 1, "11");
        let antes = e.catalogo().clone();
        assert!(e.salvar_tabelas().is_err());
        assert!(e.rascunho.is_some());
        assert_eq!(e.catalogo(), &antes);
        assert!(
            e.mensagem().contains("Não foi possível gravar"),
            "{}",
            e.mensagem()
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn salvar_sem_mudar_nao_grava_e_o_arquivo_nao_muda() {
        let pasta = pasta_temporaria("tabelas-igual");
        let mut e = EstadoDoCatalogo::carregar(Some(&pasta));
        let (bytes, _) = exportar(&catalogo(None), None);
        e.ler_planilha("catalogo.xlsx", &bytes);
        e.aplicar().expect("aplicar");
        // Um arquivo com um espaço a mais: se o salvar regravasse, ele voltaria ao normal.
        let arquivo = pasta.join(ARQUIVO);
        let marcado = format!("{} ", std::fs::read_to_string(&arquivo).expect("arquivo"));
        std::fs::write(&arquivo, &marcado).expect("marcar o arquivo");
        e.abrir();
        e.abrir_ficha("MIN-15").expect("ficha");
        e.abrir_tabelas();
        assert_eq!(e.salvar_tabelas(), Ok(false));
        assert!(e.rascunho.is_none());
        assert_eq!(e.mensagem(), "Nenhuma medida mudou.");
        assert_eq!(std::fs::read_to_string(&arquivo).expect("arquivo"), marcado);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn previa_pendente_mantem_a_tabela_editada_depois_de_aplicar() {
        let mut e = em_memoria(catalogo(None));
        let (bytes, _) = exportar(&catalogo(None), None);
        e.ler_planilha("igual.xlsx", &bytes);
        assert!(e.tem_previa());
        e.abrir_ficha("MIN-15").expect("ficha");
        e.abrir_tabelas();
        e.mudar_celula(0, 0, 1, "11");
        assert_eq!(e.salvar_tabelas(), Ok(true));
        e.aplicar().expect("aplicar");
        let regra = &e.catalogo().item("MIN-15").expect("item").regra;
        assert_eq!(tabelas_da_regra(regra)[0].linhas[0].valor, "11");
    }

    #[test]
    fn marcar_e_levar_sao_recusados_com_a_edicao_aberta() {
        let mut e = editando(None);
        let antes = e.catalogo().clone();
        assert_eq!(e.marcar(Some(marca())), Err(EDICAO_ABERTA.to_owned()));
        assert_eq!(e.mensagem(), EDICAO_ABERTA);
        let mut s = sessao_com_copia(&catalogo(None));
        assert_eq!(
            levar_ao_projeto(&mut e, &mut s),
            Err(EDICAO_ABERTA.to_owned())
        );
        assert!(marcar_ferragem(&mut e, &mut s, None).is_err());
        assert!(e.rascunho.is_some());
        assert_eq!(e.catalogo(), &antes);
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais_sem_conferencia,
            1
        );
    }

    #[test]
    fn cada_caminho_que_descarta_a_edicao_a_descarta() {
        type Caminho = fn(&mut EstadoDoCatalogo);
        let caminhos: [(&str, Caminho); 8] = [
            ("cancelar", EstadoDoCatalogo::cancelar_tabelas),
            ("fechar a ficha", EstadoDoCatalogo::fechar_ficha),
            ("fechar a tela", EstadoDoCatalogo::fechar),
            ("abrir a tela", EstadoDoCatalogo::abrir),
            ("descartar a planilha", EstadoDoCatalogo::descartar_previa),
            ("aplicar", |e| {
                let _ = e.aplicar();
            }),
            ("abrir outra ficha", |e| {
                let _ = e.abrir_ficha("MIN-20");
            }),
            ("ler outra planilha", |e| {
                let (bytes, _) = exportar(&catalogo(None), None);
                e.ler_planilha("outra.xlsx", &bytes);
            }),
        ];
        for (nome, caminho) in caminhos {
            let mut cat = catalogo(None);
            cat.itens.push(ItemFerragem {
                codigo: "MIN-20".into(),
                nome: "Outra ferragem".into(),
                ..minifix(None)
            });
            let mut e = em_memoria(cat);
            e.abrir_ficha("MIN-15").expect("ficha");
            e.abrir_tabelas();
            caminho(&mut e);
            assert!(e.rascunho.is_none(), "{nome} devia descartar a edição");
        }
        // Abrir pela exportação também descarta.
        let mut e = editando(None);
        e.abrir_pela_exportacao("MIN-15", "Ferragem");
        assert!(e.rascunho.is_none());
    }

    #[test]
    fn mensagem_do_salvar_diz_se_a_conferencia_saiu() {
        // Sem conferência antes: a frase não aparece.
        let mut e = editando(None);
        e.mudar_celula(0, 0, 1, "11");
        assert_eq!(e.salvar_tabelas(), Ok(true));
        assert!(
            !e.mensagem().contains("A conferência saiu"),
            "{}",
            e.mensagem()
        );
        assert!(e.mensagem().contains(AVISO_SEM_PASTA), "{}", e.mensagem());

        // Com conferência antes: ela sai, e a frase manda conferir de novo.
        let mut e = editando(Some(marca()));
        e.mudar_celula(0, 0, 1, "11");
        assert_eq!(e.salvar_tabelas(), Ok(true));
        assert!(
            e.mensagem()
                .contains("A conferência saiu: confira de novo com a ficha técnica."),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            e.catalogo().item("MIN-15").expect("item").conferido_em,
            None
        );
    }

    #[test]
    fn salvar_nao_muda_o_projeto_e_a_frase_so_aparece_com_copia_diferente() {
        // Sem cópia no projeto: nenhuma frase sobre o projeto.
        let mut e = editando(None);
        e.mudar_celula(0, 0, 1, "11");
        salvar_tabelas_da_ferragem(&mut e, &Sessao::nova()).expect("salvar");
        assert!(
            !e.mensagem().contains("O projeto aberto"),
            "{}",
            e.mensagem()
        );

        // Com a cópia de antes: ela segue igual, e a frase diz que continua com as medidas antigas.
        let s = sessao_com_copia(&catalogo(None));
        let mut e = editando(None);
        e.mudar_celula(0, 0, 1, "11");
        salvar_tabelas_da_ferragem(&mut e, &s).expect("salvar");
        assert!(
            e.mensagem()
                .contains("O projeto aberto continua com as medidas antigas na cópia dele; móvel inserido daqui em diante usa as novas."),
            "{}",
            e.mensagem()
        );
        assert_eq!(
            s.copias_da_ferragem("MIN-15", &RegraFuracao::minifix())
                .iguais,
            1
        );
    }

    #[test]
    fn ficha_mostra_o_botao_e_os_titulos_das_tres_regras() {
        let s = Sessao::nova();
        let mut e = em_memoria(catalogo(None));
        e.abrir_ficha("MIN-15").expect("ficha");
        let f = e.ficha_tela(&s).expect("ficha aberta");
        assert!(f.pode_editar_tabelas);
        assert!(f.tabelas.is_none());
        e.abrir_tabelas();
        let tabelas = e
            .ficha_tela(&s)
            .expect("ficha aberta")
            .tabelas
            .expect("em edição");
        assert_eq!(tabelas.len(), 2);
        assert_eq!(
            tabelas[0].titulo,
            "Profundidade do tambor por espessura da chapa"
        );
        assert_eq!(tabelas[0].cabecalho_limite, "Chapa a partir de (mm)");
        assert_eq!(tabelas[0].cabecalho_valor, "Profundidade (mm)");
        assert_eq!(tabelas[1].titulo, "Quantidade por profundidade da junção");
        assert_eq!(tabelas[1].cabecalho_limite, "Até (mm)");
        assert_eq!(tabelas[1].cabecalho_valor, "Quantidade");
        assert!(tabelas[1].linhas[1].acima_disso);
        assert!(!tabelas[1].linhas[0].acima_disso);

        for (codigo, regra, titulo) in [
            (
                "CAN",
                RegraFuracao::dobradica_caneco(),
                "Quantidade por altura da porta",
            ),
            (
                "LIG",
                RegraFuracao::dobradica_de_ligacao(),
                "Quantidade por altura da folha",
            ),
        ] {
            let mut cat = catalogo(None);
            cat.itens.push(item_com_regra(codigo, regra));
            let mut e = em_memoria(cat);
            e.abrir_ficha(codigo).expect("ficha");
            assert!(e.ficha_tela(&s).expect("ficha").pode_editar_tabelas);
            e.abrir_tabelas();
            let tabelas = e.ficha_tela(&s).expect("ficha").tabelas.expect("em edição");
            assert_eq!(tabelas.len(), 1);
            assert_eq!(tabelas[0].titulo, titulo);
        }
    }

    #[test]
    fn regra_sem_tabela_nao_tem_o_botao() {
        let mut e = em_memoria(catalogo_com_cavilha());
        e.abrir_ficha("MIN-15").expect("ficha");
        assert!(
            !e.ficha_tela(&Sessao::nova())
                .expect("ficha")
                .pode_editar_tabelas
        );
        e.abrir_tabelas();
        assert!(e.rascunho.is_none());
    }

    /// Dois minifix conferidos (MIN-A e MIN-B), com a chapa do catálogo.
    fn catalogo_dois_minifix() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![chapa()],
            itens: vec![
                ItemFerragem {
                    codigo: "MIN-A".into(),
                    nome: "Minifix A".into(),
                    ..minifix(Some(marca()))
                },
                ItemFerragem {
                    codigo: "MIN-B".into(),
                    nome: "Minifix B".into(),
                    ..minifix(Some(marca()))
                },
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    #[test]
    fn editar_as_tabelas_do_segundo_minifix_na_tela_deixa_o_primeiro_intacto() {
        let antes = catalogo_dois_minifix();
        let mut e = em_memoria(antes.clone());
        e.abrir_ficha("MIN-B").expect("ficha do segundo");
        e.abrir_tabelas();

        e.acrescentar_linha(1); // quantidade: entra antes da última ("acima disso")
        e.mudar_celula(1, 1, 0, "900");
        e.mudar_celula(1, 1, 1, "4");
        e.mudar_celula(0, 0, 1, "13"); // tambor: 15 mm com 13 mm de profundidade
        e.tirar_linha(0, 1); // tambor: tira a linha de 18 mm
        assert_eq!(e.salvar_tabelas(), Ok(true));

        let mut esperada = match &antes.item("MIN-B").unwrap().regra {
            RegraFuracao::Minifix(m) => m.clone(),
            outra => panic!("devia ser minifix, veio {outra:?}"),
        };
        esperada.profundidade_tambor = vec![modelo::ProfundidadeTambor {
            espessura_minima: modelo::Medida::de_mm(15.0).unwrap(),
            profundidade: modelo::Medida::de_mm(13.0).unwrap(),
        }];
        esperada.quantidade = modelo::TabelaQuantidade(vec![
            modelo::FaixaQuantidade {
                ate: modelo::Medida::de_mm(400.0),
                quantidade: 2,
            },
            modelo::FaixaQuantidade {
                ate: modelo::Medida::de_mm(900.0),
                quantidade: 4,
            },
            modelo::FaixaQuantidade {
                ate: None,
                quantidade: 3,
            },
        ]);
        let b = e.catalogo().item("MIN-B").expect("o segundo continua");
        assert_eq!(b.regra, RegraFuracao::Minifix(esperada));
        assert_eq!(b.revisao, 2);
        assert_eq!(b.conferido_em, None);
        assert_eq!(
            e.catalogo().item("MIN-A"),
            antes.item("MIN-A"),
            "o primeiro minifix fica igual, com a conferência"
        );
    }

    #[test]
    fn acrescentar_e_tirar_linha_limpam_a_mensagem_do_erro_anterior() {
        let mut e = editando(None);
        e.mudar_celula(1, 0, 1, "0"); // quantidade zero: o salvar recusa e a mensagem cita a linha
        assert!(e.salvar_tabelas().is_err());
        assert!(
            e.mensagem().contains("Quantidade, linha 1"),
            "{}",
            e.mensagem()
        );

        e.acrescentar_linha(0);
        assert_eq!(e.mensagem(), "", "acrescentar limpa a mensagem");

        assert!(e.salvar_tabelas().is_err());
        assert!(!e.mensagem().is_empty());
        e.tirar_linha(0, 1);
        assert_eq!(e.mensagem(), "", "tirar limpa a mensagem");
    }

    #[test]
    fn o_codigo_da_chapa_e_da_ferragem_novas_vem_antes_do_resto() {
        let mut cat = catalogo(None);
        cat.materiais[0].codigos_externos =
            BTreeMap::from([("Leo (SP)".to_owned(), "L-1".to_owned())]);
        cat.itens[0].codigos_externos = BTreeMap::from([("Leo (SP)".to_owned(), "L-9".to_owned())]);
        assert_eq!(
            detalhe_do_codigo(&cat, "MDF-B18", TipoDeItem::Chapa).expect("a chapa"),
            "códigos: Leo (SP) L-1 · 18 mm · 2.750 × 1.850 mm · sem veio · revisão 1"
        );
        assert_eq!(
            detalhe_do_codigo(&cat, "MIN-15", TipoDeItem::Ferragem).expect("a ferragem"),
            "códigos: Leo (SP) L-9 · furação NÃO conferida · minifix · un · revisão 1"
        );
        // Cada tipo procura só no seu lado: a ferragem não é achada como chapa, nem o contrário.
        assert!(detalhe_do_codigo(&cat, "MIN-15", TipoDeItem::Chapa).is_none());
        assert!(detalhe_do_codigo(&cat, "MDF-B18", TipoDeItem::Ferragem).is_none());
    }

    #[test]
    fn mesmo_codigo_em_chapa_e_em_ferragem_cada_linha_mostra_o_seu() {
        let mut cat = catalogo(None);
        cat.materiais[0].codigo = "X-1".into();
        cat.materiais[0].codigos_externos =
            BTreeMap::from([("Leo (SP)".to_owned(), "L-1".to_owned())]);
        cat.itens[0].codigo = "X-1".into();
        cat.itens[0].codigos_externos = BTreeMap::from([("Leo (SP)".to_owned(), "L-9".to_owned())]);
        let da_chapa = detalhe_do_codigo(&cat, "X-1", TipoDeItem::Chapa).expect("a chapa");
        assert_eq!(
            da_chapa,
            "códigos: Leo (SP) L-1 · 18 mm · 2.750 × 1.850 mm · sem veio · revisão 1"
        );
        let da_ferragem = detalhe_do_codigo(&cat, "X-1", TipoDeItem::Ferragem).expect("a ferragem");
        assert_eq!(
            da_ferragem,
            "códigos: Leo (SP) L-9 · furação NÃO conferida · minifix · un · revisão 1"
        );
    }
}

#[cfg(test)]
mod testes_da_atualizacao {
    use super::*;
    use catalogo::MudancaDaFicha;
    use editor::{FerragemAtualizada, FerragemDeFora};

    fn item(nome: &str, regra: RegraFuracao, conferido: Option<Conferencia>) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: nome.into(),
            codigo: "MIN-15".into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: conferido,
        }
    }

    /// Um catálogo com o MIN-15 (minifix) com o nome dado.
    fn catalogo(nome: &str, conferido: Option<Conferencia>) -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            itens: vec![item(nome, RegraFuracao::minifix(), conferido)],
            ..CatalogoDaEmpresa::default()
        }
    }

    /// O catálogo com o nome novo: a cópia do projeto (com o nome antigo) muda ao atualizar.
    fn catalogo_novo() -> CatalogoDaEmpresa {
        catalogo("Minifix 16", None)
    }

    fn marca() -> Conferencia {
        Conferencia {
            data: "2026-12-24".into(),
            por: "Ana".into(),
        }
    }

    /// Um projeto com a cópia do MIN-15 trazida do catálogo `cat`.
    fn sessao(cat: &CatalogoDaEmpresa) -> Sessao {
        let mut s = Sessao::nova();
        s.trazer_item_do_catalogo(cat, "MIN-15").expect("trazer");
        s
    }

    /// O nome da única cópia do MIN-15 no projeto.
    fn nome_da_copia(s: &Sessao) -> String {
        s.projeto()
            .itens_ferragem()
            .iter()
            .next()
            .expect("cópia")
            .1
            .nome
            .clone()
    }

    fn l(tipo: TipoDeLinha, texto: &str) -> LinhaDaAtualizacao {
        LinhaDaAtualizacao {
            tipo,
            texto: texto.into(),
            antes: String::new(),
            depois: String::new(),
        }
    }

    fn medida(nome: &str, antes: &str, depois: &str) -> LinhaDaAtualizacao {
        LinhaDaAtualizacao {
            tipo: TipoDeLinha::Medida,
            texto: nome.into(),
            antes: antes.into(),
            depois: depois.into(),
        }
    }

    fn movel(nome: &str) -> MovelAtualizado {
        MovelAtualizado {
            nome: nome.into(),
            motor_anterior: false,
            chapas_de_outra_medida: 0,
            chapas_de_outra_furacao: 0,
            chapas_novas: 0,
            chapas_removidas: 0,
            ferragens_novas: 0,
            ferragens_removidas: 0,
            ferragens_de_outro_comprimento: 0,
            manuais_removidos: 0,
            avisos_aceitos_removidos: 0,
            ajustes_sem_efeito: 0,
            pendencias_novas: Vec::new(),
        }
    }

    #[test]
    fn abrir_sem_nada_a_mudar_diz_as_duas_frases() {
        let cat = catalogo("Minifix 15", None);
        let s = sessao(&cat);
        let mut e = EstadoDoCatalogo::em_memoria(cat);
        assert_eq!(
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas),
            Err("As ferragens do projeto já estão iguais às do catálogo.".to_owned())
        );
        assert_eq!(
            e.mensagem(),
            "As ferragens do projeto já estão iguais às do catálogo."
        );
        assert_eq!(
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Uma("MIN-15".to_owned())),
            Err("A cópia do projeto já está igual à do catálogo.".to_owned())
        );
        assert!(!e.atualizacao_aberta());
    }

    #[test]
    fn abrir_e_confirmar_muda_o_projeto_num_passo_so_e_a_ficha_segue() {
        let mut s = sessao(&catalogo("Minifix 15", None));
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        e.abrir_ficha("MIN-15").expect("ficha");
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Uma("MIN-15".to_owned())).expect("abrir");
        assert!(e.atualizacao_aberta());
        assert!(e.atualizacao_tem_o_que_mudar());
        confirmar_atualizacao(&mut e, &mut s).expect("confirmar");
        assert_eq!(
            e.mensagem(),
            "1 ferragem do projeto atualizada. Desfazer volta tudo."
        );
        assert!(!e.atualizacao_aberta());
        assert_eq!(e.ficha_codigo(), Some("MIN-15"));
        assert_eq!(nome_da_copia(&s), "Minifix 16");
        // Um passo só: desfazer volta a cópia inteira.
        assert!(s.desfazer().is_some());
        assert_eq!(nome_da_copia(&s), "Minifix 15");
    }

    #[test]
    fn mensagem_do_passo_diz_singular_e_plural() {
        assert_eq!(
            texto_do_passo(1, 0, 0),
            "1 ferragem do projeto atualizada. Desfazer volta tudo."
        );
        assert_eq!(
            texto_do_passo(2, 0, 0),
            "2 ferragens do projeto atualizadas. Desfazer volta tudo."
        );
        assert_eq!(
            texto_do_passo(1, 1, 0),
            "1 ferragem do projeto atualizada; 1 móvel recalculado. Desfazer volta tudo."
        );
        assert_eq!(
            texto_do_passo(2, 2, 0),
            "2 ferragens do projeto atualizadas; 2 móveis recalculados. Desfazer volta tudo."
        );
        assert_eq!(
            texto_do_passo(1, 1, 1),
            "1 ferragem do projeto atualizada; 1 móvel recalculado, com 1 pendência nova do motor: veja no painel do móvel. Desfazer volta tudo."
        );
        assert_eq!(
            texto_do_passo(1, 2, 2),
            "1 ferragem do projeto atualizada; 2 móveis recalculados, com 2 pendências novas do motor: veja no painel do móvel. Desfazer volta tudo."
        );
    }

    #[test]
    fn cancelar_volta_ao_lugar_certo_nos_dois_alvos() {
        let s = sessao(&catalogo("Minifix 15", None));
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        // Uma: a prévia tira o lugar da ficha, que segue aberta ao cancelar.
        e.abrir_ficha("MIN-15").expect("ficha");
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Uma("MIN-15".to_owned())).expect("abrir");
        e.cancelar_atualizacao();
        assert!(!e.atualizacao_aberta());
        assert_eq!(e.ficha_codigo(), Some("MIN-15"));
        // Todas: a prévia sai da lista; a ficha fecha ao abrir e cancelar volta à lista.
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas).expect("abrir");
        assert_eq!(e.ficha_codigo(), None);
        e.cancelar_atualizacao();
        assert!(!e.atualizacao_aberta());
        assert_eq!(e.ficha_codigo(), None);
        assert_eq!(nome_da_copia(&s), "Minifix 15");
    }

    #[test]
    fn cada_recusa_diz_o_motivo_e_nao_abre() {
        let s = sessao(&catalogo("Minifix 15", None));
        // Com a edição das tabelas aberta.
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        e.abrir_ficha("MIN-15").expect("ficha");
        e.abrir_tabelas();
        assert_eq!(
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Uma("MIN-15".to_owned())),
            Err(EDICAO_ABERTA.to_owned())
        );
        assert!(!e.atualizacao_aberta());
        // Com uma planilha esperando confirmação.
        let cat = catalogo_novo();
        let mut e = EstadoDoCatalogo::em_memoria(cat.clone());
        let (bytes, _) = exportar(&cat, None);
        e.ler_planilha("catalogo.xlsx", &bytes);
        assert_eq!(
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas),
            Err(PLANILHA_PENDENTE.to_owned())
        );
        assert_eq!(e.mensagem(), PLANILHA_PENDENTE);
        assert!(e.tem_previa());
    }

    #[test]
    fn com_a_previa_aberta_marcar_levar_e_tabelas_recusam() {
        let mut s = sessao(&catalogo("Minifix 15", None));
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        e.abrir_ficha("MIN-15").expect("ficha");
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Uma("MIN-15".to_owned())).expect("abrir");
        assert_eq!(e.marcar(Some(marca())), Err(ATUALIZACAO_ABERTA.to_owned()));
        assert_eq!(e.mensagem(), ATUALIZACAO_ABERTA);
        assert_eq!(
            levar_ao_projeto(&mut e, &mut s),
            Err(ATUALIZACAO_ABERTA.to_owned())
        );
        e.abrir_tabelas();
        assert_eq!(e.mensagem(), ATUALIZACAO_ABERTA);
        assert!(e.rascunho.is_none());
        assert!(e.atualizacao_aberta());
    }

    #[test]
    fn cada_caminho_que_descarta_a_previa_a_descarta() {
        let s = sessao(&catalogo("Minifix 15", None));
        type Caminho = fn(&mut EstadoDoCatalogo);
        let caminhos: [(&str, Caminho); 7] = [
            ("fechar", |e| e.fechar()),
            ("fechar_ficha", |e| e.fechar_ficha()),
            ("abrir_ficha", |e| e.abrir_ficha("MIN-15").expect("ficha")),
            ("abrir_pela_exportacao", |e| {
                e.abrir_pela_exportacao("MIN-15", "Minifix 15")
            }),
            ("ler_planilha", |e| e.ler_planilha("x.xlsx", &[])),
            ("aplicar", |e| {
                let _ = e.aplicar();
            }),
            ("descartar_previa", |e| e.descartar_previa()),
        ];
        for (nome, caminho) in caminhos {
            let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas).expect("abrir");
            caminho(&mut e);
            assert!(!e.atualizacao_aberta(), "{nome} devia descartar a prévia");
        }
    }

    #[test]
    fn somente_leitura_recusa_a_confirmacao_e_nada_muda() {
        let mut s = sessao(&catalogo("Minifix 15", None));
        s.definir_somente_leitura(true);
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas).expect("abrir em somente leitura");
        let frase = "O projeto aberto está em somente leitura: nada foi mudado.";
        assert_eq!(confirmar_atualizacao(&mut e, &mut s), Err(frase.to_owned()));
        assert_eq!(e.mensagem(), frase);
        assert!(!e.atualizacao_aberta());
        assert_eq!(nome_da_copia(&s), "Minifix 15");
    }

    #[test]
    fn projeto_mudado_entre_a_previa_e_a_confirmacao_recusa() {
        let mut s = sessao(&catalogo("Minifix 15", None));
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas).expect("abrir");
        // A conferência da cópia muda por fora da prévia: o ensaio que a pessoa viu já não vale.
        s.conferir_ferragem("MIN-15", &RegraFuracao::minifix(), Some(marca()))
            .expect("conferir a cópia");
        let recusa = confirmar_atualizacao(&mut e, &mut s).expect_err("recusa");
        assert!(recusa.contains("mudou desde a prévia"), "{recusa}");
        assert_eq!(e.mensagem(), recusa);
        assert!(!e.atualizacao_aberta());
    }

    #[test]
    fn projeto_em_dia_desde_a_previa_diz_a_frase_de_iguais() {
        let mut s = sessao(&catalogo("Minifix 15", None));
        let novo = catalogo_novo();
        let mut e = EstadoDoCatalogo::em_memoria(novo.clone());
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas).expect("abrir");
        // A mesma atualização feita por fora da prévia: o projeto já está como o catálogo.
        let ensaio = s
            .ensaiar_atualizacao_das_ferragens(&novo, &AlvoDaAtualizacao::Todas)
            .expect("ensaio");
        s.atualizar_ferragens(&novo, &AlvoDaAtualizacao::Todas, &ensaio)
            .expect("atualizar");
        confirmar_atualizacao(&mut e, &mut s).expect("confirmar");
        assert_eq!(
            e.mensagem(),
            "As ferragens do projeto já estão iguais às do catálogo."
        );
        assert!(!e.atualizacao_aberta());
    }

    #[test]
    fn so_com_itens_de_fora_abre_sem_o_botao_de_confirmar() {
        let s = sessao(&catalogo("Minifix 15", None));
        let mut e = EstadoDoCatalogo::em_memoria(CatalogoDaEmpresa::default());
        abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas).expect("abrir");
        assert!(e.atualizacao_aberta());
        assert!(!e.atualizacao_tem_o_que_mudar());
        assert_eq!(
            e.linhas_da_previa_do_projeto(),
            vec![
                l(TipoDeLinha::Titulo, "Ficam como estão: 1"),
                l(
                    TipoDeLinha::Nota,
                    "MIN-15 · Minifix 15: não está no catálogo da empresa"
                ),
            ]
        );
    }

    #[test]
    fn ajuste_que_deixa_de_valer_avisa_no_singular_e_no_plural() {
        let com = |n: usize| {
            let mut m = movel("Balcão 1");
            m.ajustes_sem_efeito = n;
            EnsaioDaAtualizacao {
                moveis: vec![m],
                ..Default::default()
            }
        };
        let avisos = |n: usize| -> Vec<String> {
            linhas_da_atualizacao(&com(n))
                .into_iter()
                .filter(|l| l.tipo == TipoDeLinha::Aviso)
                .map(|l| l.texto)
                .collect()
        };
        assert!(
            avisos(1).contains(&"Em Balcão 1, 1 ajuste feito à mão deixa de valer: a peça ou a ferragem dele não existe mais.".to_owned()),
            "{:?}",
            avisos(1)
        );
        assert!(
            avisos(2).contains(&"Em Balcão 1, 2 ajustes feitos à mão deixam de valer: a peça ou a ferragem deles não existe mais.".to_owned()),
            "{:?}",
            avisos(2)
        );
        assert!(
            avisos(0).iter().all(|t| !t.contains("feito à mão")),
            "sem ajuste que deixa de valer, sem aviso"
        );
    }

    #[test]
    fn linhas_da_atualizacao_cobrem_todas_as_frases() {
        let e = EnsaioDaAtualizacao {
            ferragens: vec![
                FerragemAtualizada {
                    codigo: "DOB-35".into(),
                    nome: "Dobradiça de caneco 35".into(),
                    revisao_antes: 1,
                    revisao_depois: 2,
                    mudancas: vec![
                        MudancaDaFicha {
                            nome: "Calço".into(),
                            antes: Some("37".into()),
                            depois: Some("41".into()),
                        },
                        MudancaDaFicha {
                            nome: "Furo novo".into(),
                            antes: None,
                            depois: Some("5".into()),
                        },
                        MudancaDaFicha {
                            nome: "Furo velho".into(),
                            antes: Some("3".into()),
                            depois: None,
                        },
                    ],
                    conferida_antes: true,
                    conferida_depois: false,
                    fura: true,
                },
                FerragemAtualizada {
                    codigo: "MIN-15".into(),
                    nome: "Minifix 15".into(),
                    revisao_antes: 3,
                    revisao_depois: 3,
                    mudancas: Vec::new(),
                    conferida_antes: false,
                    conferida_depois: false,
                    fura: true,
                },
                FerragemAtualizada {
                    codigo: "CAB-1".into(),
                    nome: "Cabideiro".into(),
                    revisao_antes: 1,
                    revisao_depois: 1,
                    mudancas: Vec::new(),
                    conferida_antes: true,
                    conferida_depois: true,
                    fura: false,
                },
            ],
            de_fora: vec![
                FerragemDeFora {
                    codigo: "MIN-99".into(),
                    nome: "Puxador antigo".into(),
                    motivo: MotivoDeFora::ForaDoCatalogo,
                    fura: true,
                },
                FerragemDeFora {
                    codigo: "CAB-2".into(),
                    nome: "Dobradiça".into(),
                    motivo: MotivoDeFora::RevisaoMaisNovaNoProjeto {
                        projeto: 3,
                        catalogo: 2,
                    },
                    fura: true,
                },
                FerragemDeFora {
                    codigo: "DOB-40".into(),
                    nome: "Corrediça".into(),
                    motivo: MotivoDeFora::OutroModelo,
                    fura: true,
                },
                FerragemDeFora {
                    codigo: "COR-1".into(),
                    nome: "Corrediça 2".into(),
                    motivo: MotivoDeFora::MovelLivre("Estante livre".into()),
                    fura: true,
                },
                FerragemDeFora {
                    codigo: "PUX-2".into(),
                    nome: "Puxador".into(),
                    motivo: MotivoDeFora::MotorMaisNovo("Armário 3".into()),
                    fura: true,
                },
            ],
            moveis: vec![
                {
                    let mut g = movel("Gaveteiro 1");
                    g.motor_anterior = true;
                    g.chapas_de_outra_furacao = 2;
                    g.chapas_de_outra_medida = 1;
                    g.ferragens_novas = 1;
                    g.pendencias_novas = vec!["Furo sem peça".into()];
                    g
                },
                movel("Armário 2"),
            ],
        };
        assert_eq!(
            linhas_da_atualizacao(&e),
            vec![
                l(
                    TipoDeLinha::Titulo,
                    "DOB-35 · Dobradiça de caneco 35 (revisão 1 → 2)"
                ),
                medida("Calço", "37", "41"),
                medida("Furo novo", "(não havia)", "5"),
                medida("Furo velho", "3", "(sai)"),
                l(
                    TipoDeLinha::Aviso,
                    "O catálogo ainda não foi conferido com a ficha técnica: a cópia do projeto perde a conferência e a exportação da furação fica bloqueada até você conferir."
                ),
                l(TipoDeLinha::Titulo, "MIN-15 · Minifix 15"),
                l(
                    TipoDeLinha::Nota,
                    "Nenhuma medida muda: só a revisão ou a conferência."
                ),
                l(
                    TipoDeLinha::Nota,
                    "Ainda não conferida com a ficha técnica."
                ),
                l(TipoDeLinha::Titulo, "CAB-1 · Cabideiro"),
                l(
                    TipoDeLinha::Nota,
                    "Nenhuma medida muda: só a revisão ou a conferência."
                ),
                l(TipoDeLinha::Titulo, "Móveis que serão recalculados: 2"),
                l(
                    TipoDeLinha::Nota,
                    "Gaveteiro 1: 2 chapas com outra furação, 1 chapa com outra medida, 1 ferragem nova"
                ),
                l(TipoDeLinha::Nota, "Armário 2: nada muda nas peças"),
                l(
                    TipoDeLinha::Aviso,
                    "Em Gaveteiro 1 mudam medidas de chapa: a lista de corte muda junto."
                ),
                l(
                    TipoDeLinha::Aviso,
                    "Gaveteiro 1 foi gerado por uma versão anterior do programa: recalcular traz também o que mudou no programa desde então."
                ),
                l(TipoDeLinha::Aviso, "Gaveteiro 1: Furo sem peça"),
                l(TipoDeLinha::Titulo, "Ficam como estão: 5"),
                l(
                    TipoDeLinha::Nota,
                    "MIN-99 · Puxador antigo: não está no catálogo da empresa"
                ),
                l(
                    TipoDeLinha::Nota,
                    "CAB-2 · Dobradiça: a cópia do projeto é de uma revisão mais nova (3) que a do catálogo (2); para trocar mesmo assim, use Atualizar no projeto na ficha dela"
                ),
                l(
                    TipoDeLinha::Nota,
                    "DOB-40 · Corrediça: o catálogo trocou o modelo de regra; troque a ferragem no painel do móvel"
                ),
                l(
                    TipoDeLinha::Nota,
                    "COR-1 · Corrediça 2: o móvel livre Estante livre usa esta ferragem, e os furos dele não se refazem sozinhos"
                ),
                l(
                    TipoDeLinha::Nota,
                    "PUX-2 · Puxador: o móvel Armário 3 foi gerado por uma versão mais nova do programa; atualize o programa"
                ),
            ]
        );
    }

    #[test]
    fn pode_atualizar_so_com_copia_com_mudanca_na_ficha() {
        let s = sessao(&catalogo("Minifix 15", None));
        let pode = |cat: CatalogoDaEmpresa| {
            let mut e = EstadoDoCatalogo::em_memoria(cat);
            e.abrir_ficha("MIN-15").expect("ficha");
            e.ficha_tela(&s).expect("ficha").pode_atualizar
        };
        // Só a revisão e a conferência mudam: a ficha não tem o botão (a lista também não tem).
        let mut so_revisao = item("Minifix 15", RegraFuracao::minifix(), Some(marca()));
        so_revisao.revisao = 2;
        assert!(!pode(CatalogoDaEmpresa {
            itens: vec![so_revisao],
            ..CatalogoDaEmpresa::default()
        }));
        // Nome diferente: a ficha tem o botão.
        assert!(pode(catalogo_novo()));
        // Regra de furação diferente no catálogo: a ficha tem o botão.
        assert!(pode(CatalogoDaEmpresa {
            itens: vec![item("Cavilha", RegraFuracao::cavilha(), None)],
            ..CatalogoDaEmpresa::default()
        }));
    }

    #[test]
    fn nota_de_conferencia_e_convite_da_ficha_so_com_fura() {
        let sem_fura = EnsaioDaAtualizacao {
            ferragens: vec![FerragemAtualizada {
                codigo: "CAB-1".into(),
                nome: "Cabideiro".into(),
                revisao_antes: 1,
                revisao_depois: 1,
                mudancas: Vec::new(),
                conferida_antes: false,
                conferida_depois: false,
                fura: false,
            }],
            de_fora: vec![FerragemDeFora {
                codigo: "CAB-2".into(),
                nome: "Tubo".into(),
                motivo: MotivoDeFora::RevisaoMaisNovaNoProjeto {
                    projeto: 3,
                    catalogo: 2,
                },
                fura: false,
            }],
            moveis: Vec::new(),
        };
        let textos: Vec<String> = linhas_da_atualizacao(&sem_fura)
            .into_iter()
            .map(|l| l.texto)
            .collect();
        assert!(
            !textos.iter().any(|t| t.contains("Ainda não conferida")),
            "{textos:?}"
        );
        assert!(
            textos.contains(
                &"CAB-2 · Tubo: a cópia do projeto é de uma revisão mais nova (3) que a do catálogo (2)"
                    .to_owned()
            ),
            "{textos:?}"
        );
    }

    /// Uma prévia com `ferragens` a mudar, `moveis` a recalcular, `avisos` avisos em âmbar (as
    /// pendências novas do primeiro móvel) e `de_fora` que ficam como estão.
    fn ensaio(
        ferragens: usize,
        moveis: usize,
        avisos: usize,
        de_fora: usize,
    ) -> EnsaioDaAtualizacao {
        let ferragem = |n: usize| FerragemAtualizada {
            codigo: format!("F-{n}"),
            nome: format!("Ferragem {n}"),
            revisao_antes: 1,
            revisao_depois: 1,
            mudancas: Vec::new(),
            conferida_antes: false,
            conferida_depois: false,
            fura: true,
        };
        let mut e = EnsaioDaAtualizacao {
            ferragens: (0..ferragens).map(ferragem).collect(),
            de_fora: (0..de_fora)
                .map(|n| FerragemDeFora {
                    codigo: format!("D-{n}"),
                    nome: "Fora".into(),
                    motivo: MotivoDeFora::ForaDoCatalogo,
                    fura: true,
                })
                .collect(),
            moveis: (0..moveis).map(|n| movel(&format!("Móvel {n}"))).collect(),
        };
        if let Some(primeiro) = e.moveis.first_mut() {
            primeiro.pendencias_novas = (0..avisos).map(|n| format!("pendência {n}")).collect();
        }
        e
    }

    #[test]
    fn alto_da_previa_cobre_todas_as_frases() {
        let nada_muda = "Nada muda até você confirmar, e Desfazer volta tudo.";
        let so = "O projeto aberto está em somente leitura: esta lista é só para conferir.";
        let par = |resumo: &str, alerta: &str| (resumo.to_owned(), alerta.to_owned());
        let de_fora = "Nada a atualizar: as ferragens abaixo ficam como estão.";
        // Com ferragem a mudar, singular e plural.
        assert_eq!(
            alto_da_previa(&ensaio(1, 0, 0, 0), false),
            par(&format!("1 ferragem muda. {nada_muda}"), "")
        );
        assert_eq!(
            alto_da_previa(&ensaio(1, 1, 0, 0), false),
            par(
                &format!("1 ferragem muda, 1 móvel é recalculado. {nada_muda}"),
                ""
            )
        );
        assert_eq!(
            alto_da_previa(&ensaio(2, 1, 0, 0), false),
            par(
                &format!("2 ferragens mudam, 1 móvel é recalculado. {nada_muda}"),
                ""
            )
        );
        assert_eq!(
            alto_da_previa(&ensaio(1, 3, 1, 0), false),
            par(
                &format!("1 ferragem muda, 3 móveis são recalculados. {nada_muda}"),
                "1 aviso em âmbar na lista: role até o fim para ver."
            )
        );
        assert_eq!(
            alto_da_previa(&ensaio(2, 1, 3, 0), false),
            par(
                &format!("2 ferragens mudam, 1 móvel é recalculado. {nada_muda}"),
                "3 avisos em âmbar na lista: role até o fim para ver todos."
            )
        );
        // Só itens que ficam de fora.
        assert_eq!(alto_da_previa(&ensaio(0, 0, 0, 2), false), par(de_fora, ""));
        // Somente leitura, com a conta no futuro.
        assert_eq!(
            alto_da_previa(&ensaio(2, 1, 0, 0), true),
            par("2 ferragens mudariam, 1 móvel seria recalculado.", so)
        );
        assert_eq!(
            alto_da_previa(&ensaio(1, 0, 0, 0), true),
            par("1 ferragem mudaria.", so)
        );
        assert_eq!(
            alto_da_previa(&ensaio(1, 2, 1, 0), true),
            par(
                "1 ferragem mudaria, 2 móveis seriam recalculados.",
                &format!("{so} 1 aviso em âmbar na lista: role até o fim para ver.")
            )
        );
        assert_eq!(alto_da_previa(&ensaio(0, 0, 0, 1), true), par(de_fora, ""));
    }

    #[test]
    fn planilha_recusada_na_tela_impede_abrir_a_atualizacao_ate_descartar() {
        let s = sessao(&catalogo("Minifix 15", None));
        let mut e = EstadoDoCatalogo::em_memoria(catalogo_novo());
        e.ler_planilha("texto.csv", b"a;b");
        assert!(!e.erros().is_empty(), "{:?}", e.erros());
        assert_eq!(
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas),
            Err("Descarte a planilha recusada antes de atualizar o projeto.".to_owned())
        );
        assert!(!e.atualizacao_aberta());
        e.descartar_previa();
        assert_eq!(
            abrir_atualizacao(&mut e, &s, AlvoDaAtualizacao::Todas),
            Ok(())
        );
        assert!(e.atualizacao_aberta());
    }
}
