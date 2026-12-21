//! Documento local: o projeto guardado num [`Armazenamento`] (OPFS do iPad, memória, pasta)
//! com o **mesmo formato do desktop**. São dois arquivos com um nome base (`cozinha-silva`):
//!
//! - `<base>.axarq`: o pacote (ZIP), o mesmo de [`ConteinerZip`], lido pelo mesmo caminho
//!   (`Pacote::de_entradas_lidas`), com conversão de versões antigas.
//! - `<base>.recuperacao`: o diário de alterações, o mesmo formato de [`recuperacao`]
//!   (cabeçalho com `id_projeto` e `id_gravacao` da base, e um passo por linha, com seq e CRC).
//!
//! # Garantias
//!
//! - [`novo`](DocumentoLocal::novo): grava o `.axarq` (recusa se já existe, com
//!   [`Erro::JaExiste`]) e o diário só com cabeçalho. O arquivo é montado e relido em memória
//!   antes de gravar ([`Erro::ReleituraDiferente`]).
//! - [`registrar`](DocumentoLocal::registrar): acrescenta uma linha ao diário. Se a escrita
//!   falha, o passo fica na memória e a chamada devolve erro; a próxima chamada recria o
//!   diário inteiro a partir dos passos da base, então nenhum passo se perde enquanto o
//!   programa vive.
//! - [`salvar`](DocumentoLocal::salvar): monta o `.axarq` com um `id_gravacao` novo, relê e
//!   confere em memória, troca o `.axarq` pelo armazenamento (`gravar`, atômico) e só então
//!   recria o diário com a gravação nova como base. Falha antes da troca deixa o `.axarq` e
//!   o diário como estavam. Falha ao recriar o diário depois da troca não é erro: o arquivo
//!   novo já vale; [`protegido`](DocumentoLocal::protegido) diz se o diário voltou.
//! - [`DocumentoLocal::abrir`]: se o diário é desta gravação e tem passos, a recuperação é oferecida
//!   ([`AberturaLocal::Recuperacao`]); só [`RecuperacaoLocal::aplicar`] ou
//!   [`RecuperacaoLocal::descartar`] devolvem o projeto. Diário de outra gravação, de outro
//!   projeto ou de outra versão nunca é aplicado: vai para um arquivo ao lado
//!   (`<base>.recuperacao.<rotulo>.<data>`) e vem um [`AvisoLocal`]. Arquivo ausente ou
//!   estragado segue a regra do desktop: aviso, não erro, salvo o próprio `.axarq` e o JSON
//!   dele, que continuam sendo erro.
//! - [`exportar`](DocumentoLocal::exportar) e [`importar`](DocumentoLocal::importar): bytes de
//!   um `.axarq` para o app Arquivos e de volta. Os bytes exportados abrem também no
//!   `Documento` do desktop.
//!
//! # Sem trava
//!
//! Um editor por vez no próprio aparelho. A trava entre aparelhos é da T3.
//!
//! # Limitação aceita
//!
//! Recurso adicionado com [`adicionar_recurso`](DocumentoLocal::adicionar_recurso) e ainda
//! não gravado vive só na memória: se o programa cai antes do [`salvar`](DocumentoLocal::salvar),
//! ele se perde. O diário guarda só as alterações do projeto, não os bytes dos recursos.
//!
//! # Datas e identificadores
//!
//! Datas sempre pelo [`Relogio`] injetado (no wasm `SystemTime::now()` entra em pânico).
//! Identificadores de sessão e de gravação com `Uuid::new_v4()`.

use std::collections::{BTreeMap, HashSet};
use std::io::{self, Cursor};
use std::sync::Arc;

use modelo::{Projeto, Recurso, Registro, Uuid};

use crate::ambiente::Relogio;
use crate::armazenamento::{Armazenamento, OperacaoArmazenamento, validar_nome_local};
use crate::conteiner_zip::ConteinerZip;
use crate::data::DataHora;
use crate::erro::{Erro, ErroPacote};
use crate::pacote::{
    Conteiner, Limites, Manifesto, NOME_FORMATO, Pacote, montar_entradas, versao_do_manifesto,
};
use crate::recuperacao::{
    self, Cabecalho, Leitura, LinhaPasso, ProblemaRecuperacao, SUFIXO_RECUPERACAO, codificar,
};
use crate::recursos::{nome_do_recurso, recurso_de_bytes};

/// Um aviso da abertura ou da recuperação do documento local. Texto fica com quem mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AvisoLocal {
    /// O arquivo foi gravado numa versão anterior do formato e foi convertido na memória. A
    /// primeira gravação o regrava na versão nova.
    ArquivoDeVersaoAnterior { arquivo: u32, programa: u32 },
    /// A tabela de recursos cita estes e eles não estão no arquivo.
    RecursosAusentes { nomes: Vec<String> },
    /// Estes recursos estão corrompidos no arquivo: não foram carregados e não serão regravados.
    RecursosCorrompidos { nomes: Vec<String> },
    /// O diário era de outra gravação, de outro projeto ou ilegível: nunca foi aplicado. Foi
    /// guardado em `guardado` (nome do armazenamento).
    DiarioDeOutraGravacao { guardado: String },
    /// O diário era de outra versão do formato: nunca foi aplicado. Guardado em `guardado`.
    DiarioDeOutraVersao { versao: u32, guardado: String },
    /// O diário tinha uma linha estragada no meio: os passos depois dela foram perdidos
    /// (a leitura para ali). O diário original está em `guardado`.
    DiarioComDefeito { guardado: String },
}

/// Projeto aberto, pronto para editar.
#[derive(Debug)]
pub struct Pronto<A: Armazenamento> {
    pub documento: DocumentoLocal<A>,
    pub projeto: Projeto,
    pub avisos: Vec<AvisoLocal>,
}

/// Resultado de [`DocumentoLocal::abrir`].
#[derive(Debug)]
pub enum AberturaLocal<A: Armazenamento> {
    /// Projeto pronto (sem recuperação a oferecer).
    Pronto(Box<Pronto<A>>),
    /// Há alterações não gravadas para recuperar: aplique ou descarte.
    Recuperacao(Box<RecuperacaoLocal<A>>),
}

/// Recuperação pendente de um documento local: só vira [`Pronto`] depois de
/// [`aplicar`](Self::aplicar) ou [`descartar`](Self::descartar).
#[derive(Debug)]
pub struct RecuperacaoLocal<A: Armazenamento> {
    documento: DocumentoLocal<A>,
    projeto: Projeto,
    registros: Vec<Registro>,
    problema: Option<ProblemaRecuperacao>,
    /// Versão do formato do diário, se era antiga e foi convertida na leitura.
    de: Option<u32>,
    avisos: Vec<AvisoLocal>,
}

/// Quando [`RecuperacaoLocal::aplicar`] ou [`descartar`](RecuperacaoLocal::descartar) não dão
/// certo, a recuperação volta para quem chamou, com o motivo. Nada novo foi gravado no
/// `.axarq`; o diário só muda se a falha veio depois de guardar a cópia dele.
#[derive(Debug)]
pub struct FalhaRecuperacao<A: Armazenamento> {
    pub recuperacao: RecuperacaoLocal<A>,
    pub erro: Erro,
}

/// O documento local: o projeto no armazenamento, com o diário de alterações ao lado.
#[derive(Debug)]
pub struct DocumentoLocal<A: Armazenamento> {
    armazenamento: A,
    base: String,
    relogio: Arc<dyn Relogio>,
    /// Identificador desta sessão (o `id_sessao` do cabeçalho do diário).
    id_sessao: Uuid,
    id_projeto: Uuid,
    criado_em: DataHora,
    /// A gravação de onde o projeto em memória partiu.
    id_gravacao: Uuid,
    limites: Limites,
    miniatura: Option<Vec<u8>>,
    recursos: BTreeMap<String, Vec<u8>>,
    recursos_corrompidos: Vec<String>,
    laudos: BTreeMap<String, Vec<u8>>,
    /// Os passos aplicados desde a gravação base: o diário em disco tem exatamente estes.
    passos: Vec<Registro>,
    /// `true` quando o diário em disco é o da gravação base com `passos`, e os registros novos
    /// podem ser acrescentados a ele.
    protegido: bool,
}

impl<A: Armazenamento> DocumentoLocal<A> {
    /// Cria o documento `base` com o projeto dado: grava o `.axarq` e um diário só com o
    /// cabeçalho. Recusa se `<base>.axarq` já existe.
    pub fn novo(
        armazenamento: A,
        base: &str,
        projeto: &Projeto,
        relogio: Arc<dyn Relogio>,
    ) -> Result<Self, Erro> {
        let nome = nome_do_axarq(base)?;
        if existe(&armazenamento, &nome)? {
            return Err(Erro::JaExiste { nome });
        }
        let agora = DataHora::de_system_time(relogio.agora());
        let mut doc = DocumentoLocal {
            armazenamento,
            base: base.to_owned(),
            relogio,
            id_sessao: Uuid::new_v4(),
            id_projeto: Uuid::new_v4(),
            criado_em: agora,
            id_gravacao: Uuid::new_v4(),
            limites: Limites::default(),
            miniatura: None,
            recursos: BTreeMap::new(),
            recursos_corrompidos: Vec::new(),
            laudos: BTreeMap::new(),
            passos: Vec::new(),
            protegido: false,
        };
        let bytes = doc.montar(projeto, doc.id_gravacao)?;
        doc.gravar_axarq(&bytes)?;
        // O arquivo já vale; sem diário, `protegido` fica falso e o próximo registro tenta.
        let _ = doc.recriar_diario();
        Ok(doc)
    }

    /// Abre o documento `base`. Ver a documentação do módulo sobre o que vira recuperação e o
    /// que vira aviso.
    pub fn abrir(
        armazenamento: A,
        base: &str,
        relogio: Arc<dyn Relogio>,
        limites: Limites,
    ) -> Result<AberturaLocal<A>, Erro> {
        let nome = nome_do_axarq(base)?;
        let bytes = armazenamento
            .ler(&nome)
            .map_err(|e| io_erro(OperacaoArmazenamento::Ler, &nome, e))?
            .ok_or_else(|| Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Ler,
                nome: nome.clone(),
                mensagem: "o arquivo não existe".into(),
            })?;
        let lidas = ConteinerZip.ler_tolerante(&mut Cursor::new(bytes.as_slice()), &limites)?;
        let versao_lida = versao_do_manifesto(&lidas.entradas);
        let pacote = Pacote::de_entradas_lidas(lidas, &limites)?;

        let mut avisos = Vec::new();
        if let Some(arquivo) = versao_lida.filter(|v| *v < modelo::VERSAO_FORMATO) {
            avisos.push(AvisoLocal::ArquivoDeVersaoAnterior {
                arquivo,
                programa: modelo::VERSAO_FORMATO,
            });
        }
        let ausentes = pacote.recursos_ausentes();
        if !ausentes.is_empty() {
            avisos.push(AvisoLocal::RecursosAusentes { nomes: ausentes });
        }
        if !pacote.recursos_corrompidos.is_empty() {
            avisos.push(AvisoLocal::RecursosCorrompidos {
                nomes: pacote.recursos_corrompidos.clone(),
            });
        }
        let Pacote {
            manifesto,
            projeto,
            miniatura,
            recursos,
            recursos_corrompidos,
            laudos,
        } = pacote;
        let mut doc = DocumentoLocal {
            armazenamento,
            base: base.to_owned(),
            relogio,
            id_sessao: Uuid::new_v4(),
            id_projeto: manifesto.id_projeto,
            criado_em: manifesto.criado_em,
            id_gravacao: manifesto.id_gravacao,
            limites,
            miniatura,
            recursos,
            recursos_corrompidos,
            laudos,
            passos: Vec::new(),
            protegido: false,
        };

        let nome_diario = doc.nome_diario();
        let diario = doc
            .armazenamento
            .ler(&nome_diario)
            .map_err(|e| io_erro(OperacaoArmazenamento::Ler, &nome_diario, e))?;
        let (lida, de) = match diario.as_deref().map(recuperacao::ler_com_conversao) {
            // Sem diário: começa um novo para esta gravação.
            None => {
                doc.recriar_diario()?;
                return Ok(pronto(doc, projeto, avisos));
            }
            Some(Leitura::Atual(lida)) => (lida, None),
            Some(Leitura::Convertida { lida, de }) => (lida, Some(de)),
            Some(Leitura::SemConversao { versao_formato }) => {
                let guardado = doc.guardar_diario(&format!("versao-{versao_formato}"))?;
                avisos.push(AvisoLocal::DiarioDeOutraVersao {
                    versao: versao_formato,
                    guardado,
                });
                doc.recriar_diario()?;
                return Ok(pronto(doc, projeto, avisos));
            }
            Some(Leitura::ConversaoFalhou { de, .. }) => {
                let guardado = doc.guardar_diario(&format!("versao-{de}"))?;
                avisos.push(AvisoLocal::DiarioDeOutraVersao {
                    versao: de,
                    guardado,
                });
                doc.recriar_diario()?;
                return Ok(pronto(doc, projeto, avisos));
            }
        };

        let do_arquivo = lida.cabecalho.as_ref().is_some_and(|c| {
            c.id_projeto == doc.id_projeto && c.id_gravacao == Some(doc.id_gravacao)
        });
        if !do_arquivo {
            let guardado = doc.guardar_diario("outra-gravacao")?;
            avisos.push(AvisoLocal::DiarioDeOutraGravacao { guardado });
            doc.recriar_diario()?;
            return Ok(pronto(doc, projeto, avisos));
        }
        if lida.registros.is_empty() {
            // Nada a recuperar. Com linha estragada, o diário original fica guardado.
            if matches!(
                lida.problema,
                Some(ProblemaRecuperacao::LinhaEstragada { .. })
            ) {
                let guardado = doc.guardar_diario("com-defeito")?;
                avisos.push(AvisoLocal::DiarioComDefeito { guardado });
            }
            doc.recriar_diario()?;
            return Ok(pronto(doc, projeto, avisos));
        }
        Ok(AberturaLocal::Recuperacao(Box::new(RecuperacaoLocal {
            documento: doc,
            projeto,
            registros: lida.registros,
            problema: lida.problema,
            de,
            avisos,
        })))
    }

    /// Importa bytes de um `.axarq` (de [`exportar`](Self::exportar) ou do app Arquivos) como
    /// `<base>.axarq`, com diário novo. Recusa se o nome já existe. Os bytes são gravados como
    /// vieram (uma versão antiga é convertida só na abertura).
    pub fn importar(
        mut armazenamento: A,
        base: &str,
        bytes: &[u8],
        relogio: Arc<dyn Relogio>,
        limites: Limites,
    ) -> Result<Self, Erro> {
        let nome = nome_do_axarq(base)?;
        if existe(&armazenamento, &nome)? {
            return Err(Erro::JaExiste { nome });
        }
        let lidas = ConteinerZip.ler_tolerante(&mut Cursor::new(bytes), &limites)?;
        let pacote = Pacote::de_entradas_lidas(lidas, &limites)?;
        armazenamento
            .gravar(&nome, bytes)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &nome, e))?;
        let Pacote {
            manifesto,
            miniatura,
            recursos,
            recursos_corrompidos,
            laudos,
            ..
        } = pacote;
        let mut doc = DocumentoLocal {
            armazenamento,
            base: base.to_owned(),
            relogio,
            id_sessao: Uuid::new_v4(),
            id_projeto: manifesto.id_projeto,
            criado_em: manifesto.criado_em,
            id_gravacao: manifesto.id_gravacao,
            limites,
            miniatura,
            recursos,
            recursos_corrompidos,
            laudos,
            passos: Vec::new(),
            protegido: false,
        };
        let _ = doc.recriar_diario();
        Ok(doc)
    }

    /// O nome base do documento (sem extensão).
    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn id_projeto(&self) -> Uuid {
        self.id_projeto
    }

    /// A gravação de onde o projeto em memória partiu.
    pub fn id_gravacao(&self) -> Uuid {
        self.id_gravacao
    }

    /// `true` quando o diário em disco está pronto para receber os registros. `false` depois
    /// de uma falha de escrita: a próxima chamada a [`registrar`](Self::registrar) recria o
    /// diário inteiro.
    pub fn protegido(&self) -> bool {
        self.protegido
    }

    /// Recursos que a tabela cita e estavam corrompidos no arquivo aberto: não carregados e
    /// não regravados (ver [`AvisoLocal::RecursosCorrompidos`]).
    pub fn recursos_corrompidos(&self) -> &[String] {
        &self.recursos_corrompidos
    }

    /// O armazenamento por baixo (para a interface e para os testes).
    pub fn armazenamento(&self) -> &A {
        &self.armazenamento
    }

    pub fn armazenamento_mut(&mut self) -> &mut A {
        &mut self.armazenamento
    }

    /// Devolve o armazenamento, fechando o documento sem gravar nada (uma queda simulada
    /// nos testes, ou a troca de documento).
    pub fn into_armazenamento(self) -> A {
        self.armazenamento
    }

    /// Recursos em memória, pelo nome (`<hash>.<ext>`).
    pub fn recursos(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.recursos
    }

    pub fn miniatura(&self) -> Option<&[u8]> {
        self.miniatura.as_deref()
    }

    pub fn definir_miniatura(&mut self, png: Option<Vec<u8>>) {
        self.miniatura = png;
    }

    /// Adiciona um recurso (textura, malha) em memória, com o SHA-256 do conteúdo. Como
    /// [`Documento::adicionar_recurso`](crate::Documento::adicionar_recurso): o chamador
    /// registra a transação que o cita antes de salvar, e o recurso só entra no `.axarq` se a
    /// tabela o cita.
    pub fn adicionar_recurso(&mut self, bytes: Vec<u8>, extensao: &str) -> Result<Recurso, Erro> {
        let limite = self.limites.max_entrada;
        if bytes.len() as u64 > limite {
            return Err(ErroPacote::EntradaGrande {
                nome: "recurso".into(),
                limite,
            }
            .into());
        }
        let recurso = recurso_de_bytes(&bytes, extensao, "")?;
        let nome = nome_do_recurso(&recurso);
        if !self.recursos.contains_key(&nome) {
            self.conferir_total(bytes.len() as u64)?;
            self.recursos.insert(nome, bytes);
        }
        Ok(recurso)
    }

    /// Como [`Documento`](crate::Documento): o recurso novo não pode fazer o pacote passar do
    /// limite total.
    fn conferir_total(&self, novo: u64) -> Result<(), Erro> {
        let limites = &self.limites;
        let recursos: u64 = self.recursos.values().map(|b| b.len() as u64).sum();
        let miniatura = self.miniatura.as_ref().map_or(0, |m| m.len() as u64);
        let folga_do_json = (limites.max_total / 8).min(limites.max_total_json);
        let presente = recursos
            .saturating_add(miniatura)
            .saturating_add(folga_do_json);
        if presente.saturating_add(novo) > limites.max_total {
            return Err(Erro::RecursoPassaDoTotal {
                presente,
                novo,
                limite: limites.max_total,
            });
        }
        Ok(())
    }

    /// Acrescenta um passo efetivamente aplicado ao projeto (transação, desfazer, refazer) ao
    /// diário. Registro vazio não faz nada. Ver a documentação do módulo sobre falhas.
    pub fn registrar(&mut self, registro: &Registro) -> Result<(), Erro> {
        if registro.e_vazio() {
            return Ok(());
        }
        self.passos.push(registro.clone());
        if !self.protegido {
            return self.recriar_diario();
        }
        let nome = self.nome_diario();
        let linha = codificar(&LinhaPasso {
            seq: self.passos.len() as u64,
            registro: registro.clone(),
        })
        .map_err(|e| io_erro(OperacaoArmazenamento::Acrescentar, &nome, e))?;
        match self.armazenamento.acrescentar(&nome, &linha) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.protegido = false;
                Err(io_erro(OperacaoArmazenamento::Acrescentar, &nome, e))
            }
        }
    }

    /// Grava o projeto como a nova gravação e recria o diário com ela como base. Ver a
    /// documentação do módulo: falha antes da troca não muda nada; falha depois dela não é erro.
    pub fn salvar(&mut self, projeto: &Projeto) -> Result<(), Erro> {
        let nova = Uuid::new_v4();
        let bytes = self.montar(projeto, nova)?;
        self.gravar_axarq(&bytes)?;
        self.id_gravacao = nova;
        self.passos.clear();
        // Como o desktop: os recursos que a tabela já não cita saem da memória.
        let citados: HashSet<String> = projeto
            .recursos()
            .iter()
            .map(|(_, r)| nome_do_recurso(r))
            .collect();
        self.recursos.retain(|nome, _| citados.contains(nome));
        // O arquivo novo já vale; sem diário, `protegido` fica falso e o próximo registro tenta.
        let _ = self.recriar_diario();
        Ok(())
    }

    /// Os bytes de um `.axarq` com este projeto, para o app Arquivos. Não muda o documento nem
    /// o armazenamento.
    pub fn exportar(&self, projeto: &Projeto) -> Result<Vec<u8>, Erro> {
        self.montar(projeto, Uuid::new_v4())
    }

    /// Monta o `.axarq` com `id_gravacao` e confere relendo em memória.
    fn montar(&self, projeto: &Projeto, id_gravacao: Uuid) -> Result<Vec<u8>, Erro> {
        let nome = self.nome_axarq();
        let manifesto = Manifesto {
            formato: NOME_FORMATO.into(),
            versao_formato: modelo::VERSAO_FORMATO,
            versao_programa: env!("CARGO_PKG_VERSION").into(),
            criado_em: self.criado_em,
            gravado_em: DataHora::de_system_time(self.relogio.agora()),
            id_projeto: self.id_projeto,
            id_gravacao,
        };
        let entradas = montar_entradas(
            &manifesto,
            projeto,
            self.miniatura.as_deref(),
            &self.recursos,
            &self.laudos,
        )?;
        let mut arquivo = Cursor::new(Vec::new());
        ConteinerZip
            .escrever(&entradas, &mut arquivo)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &nome, e))?;
        let bytes = arquivo.into_inner();

        let lidas =
            ConteinerZip.ler_tolerante(&mut Cursor::new(bytes.as_slice()), &self.limites)?;
        let relido = Pacote::de_entradas_lidas(lidas, &self.limites)?;
        if relido.projeto != *projeto || relido.manifesto != manifesto {
            return Err(Erro::ReleituraDiferente { nome });
        }
        Ok(bytes)
    }

    fn gravar_axarq(&mut self, bytes: &[u8]) -> Result<(), Erro> {
        let nome = self.nome_axarq();
        self.armazenamento
            .gravar(&nome, bytes)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &nome, e))
    }

    /// Escreve o diário inteiro: cabeçalho e os `passos` da base. Só volta `protegido` se der
    /// certo.
    fn recriar_diario(&mut self) -> Result<(), Erro> {
        self.protegido = false;
        let cabecalho = Cabecalho::novo(
            self.id_projeto,
            Some(self.id_gravacao),
            self.id_sessao,
            DataHora::de_system_time(self.relogio.agora()),
            None,
        );
        let nome = self.nome_diario();
        let bytes = conteudo_do_diario(&cabecalho, &self.passos)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &nome, e))?;
        self.armazenamento
            .gravar(&nome, &bytes)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &nome, e))?;
        self.protegido = true;
        Ok(())
    }

    /// Copia o diário atual para um nome livre `<base>.recuperacao.<rotulo>.<data>` (com `-2`,
    /// `-3`... se já existe) e devolve esse nome. O diário original não é tocado aqui.
    fn guardar_diario(&mut self, rotulo: &str) -> Result<String, Erro> {
        let nome = self.nome_diario();
        let bytes = self
            .armazenamento
            .ler(&nome)
            .map_err(|e| io_erro(OperacaoArmazenamento::Ler, &nome, e))?
            .ok_or_else(|| Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Ler,
                nome: nome.clone(),
                mensagem: "o diário não existe".into(),
            })?;
        let data = DataHora::de_system_time(self.relogio.agora()).para_nome_de_arquivo();
        let base = format!("{}{SUFIXO_RECUPERACAO}.{rotulo}.{data}", self.base);
        let existentes = self
            .armazenamento
            .listar()
            .map_err(|e| io_erro(OperacaoArmazenamento::Listar, &base, e))?;
        let destino = (1..1000)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|candidato| !existentes.contains(candidato))
            .ok_or_else(|| Erro::JaExiste { nome: base.clone() })?;
        self.armazenamento
            .gravar(&destino, &bytes)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &destino, e))?;
        Ok(destino)
    }

    fn nome_axarq(&self) -> String {
        format!("{}.{}", self.base, crate::EXTENSAO)
    }

    fn nome_diario(&self) -> String {
        format!("{}{SUFIXO_RECUPERACAO}", self.base)
    }
}

impl<A: Armazenamento> RecuperacaoLocal<A> {
    /// Quantos passos a recuperação tem para aplicar.
    pub fn passos(&self) -> usize {
        self.registros.len()
    }

    /// Defeito do diário: a última linha cortada, ou uma linha estragada no meio.
    pub fn problema(&self) -> Option<ProblemaRecuperacao> {
        self.problema
    }

    /// O projeto como está gravado, sem a recuperação.
    pub fn projeto(&self) -> &Projeto {
        &self.projeto
    }

    pub fn documento(&self) -> &DocumentoLocal<A> {
        &self.documento
    }

    pub fn avisos(&self) -> &[AvisoLocal] {
        &self.avisos
    }

    /// Aplica os passos ao projeto (com a validação do modelo) e regrava o diário só com eles.
    /// Se um passo não aplica, nada é trocado e a recuperação volta com o erro.
    pub fn aplicar(self) -> Result<Pronto<A>, Box<FalhaRecuperacao<A>>> {
        let RecuperacaoLocal {
            mut documento,
            projeto,
            registros,
            problema,
            de,
            mut avisos,
        } = self;
        let mut copia = projeto.clone();
        let falha = registros
            .iter()
            .enumerate()
            .find_map(|(i, r)| copia.aplicar(r).err().map(|e| (i + 1, e)));
        if let Some((passo, e)) = falha {
            let erro = Erro::RecuperacaoNaoAplicou {
                passo,
                motivo: e.to_string(),
            };
            return Err(Box::new(FalhaRecuperacao {
                recuperacao: RecuperacaoLocal {
                    documento,
                    projeto,
                    registros,
                    problema,
                    de,
                    avisos,
                },
                erro,
            }));
        }
        if let Err(erro) =
            regravar_diario_aplicado(&mut documento, de, problema, &registros, &mut avisos)
        {
            return Err(Box::new(FalhaRecuperacao {
                recuperacao: RecuperacaoLocal {
                    documento,
                    projeto,
                    registros,
                    problema,
                    de,
                    avisos,
                },
                erro,
            }));
        }
        Ok(Pronto {
            documento,
            projeto: copia,
            avisos,
        })
    }

    /// Descarta a recuperação: o diário vai para um arquivo ao lado (`descartada`) e um diário
    /// novo, só com o cabeçalho, toma o lugar. O projeto é o gravado.
    pub fn descartar(self) -> Result<Pronto<A>, Box<FalhaRecuperacao<A>>> {
        let RecuperacaoLocal {
            mut documento,
            projeto,
            registros,
            problema,
            de,
            avisos,
        } = self;
        let feito = documento.guardar_diario("descartada").and_then(|_| {
            documento.passos.clear();
            documento.recriar_diario()
        });
        match feito {
            Ok(()) => Ok(Pronto {
                documento,
                projeto,
                avisos,
            }),
            Err(erro) => Err(Box::new(FalhaRecuperacao {
                recuperacao: RecuperacaoLocal {
                    documento,
                    projeto,
                    registros,
                    problema,
                    de,
                    avisos,
                },
                erro,
            })),
        }
    }
}

/// Guarda o diário original quando há motivo (versão convertida, linha estragada), e regrava o
/// diário só com os passos aplicados.
fn regravar_diario_aplicado<A: Armazenamento>(
    documento: &mut DocumentoLocal<A>,
    de: Option<u32>,
    problema: Option<ProblemaRecuperacao>,
    registros: &[Registro],
    avisos: &mut Vec<AvisoLocal>,
) -> Result<(), Erro> {
    if let Some(versao) = de {
        let guardado = documento.guardar_diario(&format!("versao-{versao}"))?;
        avisos.push(AvisoLocal::DiarioDeOutraVersao { versao, guardado });
    } else if matches!(problema, Some(ProblemaRecuperacao::LinhaEstragada { .. })) {
        let guardado = documento.guardar_diario("com-defeito")?;
        avisos.push(AvisoLocal::DiarioComDefeito { guardado });
    }
    documento.passos = registros.to_vec();
    documento.recriar_diario()
}

fn pronto<A: Armazenamento>(
    documento: DocumentoLocal<A>,
    projeto: Projeto,
    avisos: Vec<AvisoLocal>,
) -> AberturaLocal<A> {
    AberturaLocal::Pronto(Box::new(Pronto {
        documento,
        projeto,
        avisos,
    }))
}

/// Bytes do diário: cabeçalho e um passo por linha, cada uma com seq e CRC.
fn conteudo_do_diario(cabecalho: &Cabecalho, passos: &[Registro]) -> io::Result<Vec<u8>> {
    let mut conteudo = codificar(cabecalho)?;
    for (i, registro) in passos.iter().enumerate() {
        conteudo.extend(codificar(&LinhaPasso {
            seq: i as u64 + 1,
            registro: registro.clone(),
        })?);
    }
    Ok(conteudo)
}

/// O nome `<base>.axarq`, validado (nome plano, base não vazia).
fn nome_do_axarq(base: &str) -> Result<String, Erro> {
    let nome = format!("{base}.{}", crate::EXTENSAO);
    if base.is_empty() {
        return Err(io_erro(
            OperacaoArmazenamento::Ler,
            &nome,
            io::Error::new(io::ErrorKind::InvalidInput, "nome de projeto vazio"),
        ));
    }
    validar_nome_local(&nome).map_err(|e| io_erro(OperacaoArmazenamento::Ler, &nome, e))?;
    Ok(nome)
}

fn existe<A: Armazenamento>(armazenamento: &A, nome: &str) -> Result<bool, Erro> {
    armazenamento
        .listar()
        .map(|nomes| nomes.iter().any(|n| n == nome))
        .map_err(|e| io_erro(OperacaoArmazenamento::Listar, nome, e))
}

fn io_erro(operacao: OperacaoArmazenamento, nome: &str, erro: io::Error) -> Erro {
    Erro::Armazenamento {
        operacao,
        nome: nome.to_owned(),
        mensagem: erro.to_string(),
    }
}
