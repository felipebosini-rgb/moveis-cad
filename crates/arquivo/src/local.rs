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
//!   falha (ou a linha não se monta), o passo fica na memória, `protegido` vira falso e a
//!   chamada devolve erro; a próxima chamada recria o diário inteiro a partir dos passos da
//!   base, então nenhum passo se perde enquanto o programa vive. `Err` **não desfaz** o passo:
//!   quer dizer "aplicado, mas ainda não protegido". Quem chama não deve desfazer a transação.
//! - [`salvar`](DocumentoLocal::salvar): monta o `.axarq` com um `id_gravacao` novo, relê e
//!   confere em memória, e troca o `.axarq` pelo armazenamento. Depois do `gravar`, com
//!   sucesso ou erro, lê o que ficou guardado: se é a gravação nova, a troca valeu (mesmo que a
//!   resposta do `gravar` tenha se perdido); se é a antiga, devolve erro e nada muda; se não dá
//!   para saber, `protegido` vira falso, a troca fica **pendente** e devolve erro. A pendência
//!   se resolve no próximo `registrar` ou `salvar`, relendo só o manifesto do `.axarq`: se é a
//!   gravação nova, ela vira a base (com os passos feitos depois, no diário recriado); se é a
//!   antiga, segue com ela; se continua sem resposta, o erro se repete. Com a troca feita, o
//!   diário é recriado com a gravação nova como base; se isso falha, o `salvar` ainda é `Ok`,
//!   com um [`AvisoLocal::SemProtecao`] (o arquivo novo já vale). Um diário alheio que a
//!   abertura não pôde guardar é copiado antes de ser recriado; se a cópia falha, ele fica como
//!   está e o `salvar` devolve esse mesmo aviso.
//! - [`DocumentoLocal::abrir`]: se o diário é desta gravação e tem passos, a recuperação é oferecida
//!   ([`AberturaLocal::Recuperacao`]); só [`RecuperacaoLocal::aplicar`] ou
//!   [`RecuperacaoLocal::descartar`] devolvem o projeto. Diário de outra gravação, de outro
//!   projeto ou de outra versão nunca é aplicado: vai para um arquivo ao lado
//!   (`<base>.recuperacao.<rotulo>.<data>`) e vem um [`AvisoLocal`]. Se essa cópia não pode
//!   ser feita (sem espaço, por exemplo), a abertura **não falha**: o projeto abre sem
//!   proteção, com [`AvisoLocal::SemProtecao`], e o diário alheio não é sobrescrito até ser
//!   copiado (o próximo `registrar` ou `salvar` tenta a cópia de novo antes de recriar o
//!   diário). Arquivo ausente ou estragado segue a regra do desktop: aviso, não erro, salvo o
//!   próprio `.axarq` e o JSON dele, que continuam sendo erro.
//! - [`RecuperacaoLocal::aplicar`]: aplica os passos até o primeiro que não aplica. O diário
//!   original é guardado de lado **antes** de ser regravado com os passos aplicados, e o
//!   [`AvisoLocal::RecuperacaoParcial`] diz qual passo falhou e por quê. Assim o prefixo
//!   válido não se perde.
//! - [`exportar`](DocumentoLocal::exportar) e [`importar`](DocumentoLocal::importar): bytes de
//!   um `.axarq` para o app Arquivos e de volta. Os bytes exportados abrem também no
//!   `Documento` do desktop.
//!
//! # Sem trava
//!
//! Um editor por vez no próprio aparelho: o armazenamento tem de garantir posse exclusiva do
//! documento (ver [`Armazenamento`](crate::Armazenamento)). A trava entre aparelhos é da T3.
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

/// A chave do manifesto com a gravação (`id_gravacao`), lida crua. Igual à de
/// `Documento::id_do_definitivo` no desktop, que tem o próprio teste de conferência.
const CHAVE_ID_GRAVACAO: &str = "id_gravacao";

/// Rótulo do diário que sobrou sem o `.axarq` e foi guardado de lado ao criar um novo.
const ROTULO_DIARIO_ORFAO: &str = "orfao";

/// Um aviso da abertura ou da recuperação do documento local. Texto fica com quem mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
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
    /// Um passo da recuperação não aplicou (`passo` contado de 1, com o `motivo`). Os
    /// `aplicados` anteriores ficaram no projeto; o diário original está em `guardado` (o
    /// diário recriado só tem os aplicados, para continuar protegido).
    RecuperacaoParcial {
        passo: usize,
        motivo: String,
        aplicados: usize,
        guardado: String,
    },
    /// O documento abriu ou gravou, mas sem a proteção do diário: ele não pôde ser recriado ou
    /// guardado (`motivo`). O próximo `registrar` ou `salvar` tenta de novo. Não é erro: o que
    /// foi gravado no `.axarq` vale.
    SemProtecao { motivo: String },
}

/// Uma troca do `.axarq` que não pôde ser confirmada (ver `trocar_axarq`). `id_novo` é a
/// gravação que o `salvar` tentou; `passos_incluidos` são os passos da base antiga que o projeto
/// do `salvar` já continha. Os passos depois deles são feitos depois do `salvar`.
#[derive(Clone, Copy, Debug)]
struct TrocaIncerta {
    id_novo: Uuid,
    passos_incluidos: usize,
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
    /// Rótulo do diário alheio que não pôde ser guardado de lado na abertura. Enquanto ele
    /// estiver ali, o diário não é sobrescrito: o `registrar` e o `salvar` tentam a cópia de
    /// novo antes de recriar o diário, e só o recriam depois de copiado.
    diario_alheio_sem_copia: Option<String>,
    /// A última troca do `.axarq` que não pôde ser confirmada. Enquanto ela existe, o `registrar`
    /// e o `salvar` resolvem a troca antes de qualquer coisa.
    troca_incerta: Option<TrocaIncerta>,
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
            diario_alheio_sem_copia: None,
            troca_incerta: None,
        };
        let bytes = doc.montar(projeto, doc.id_gravacao)?;
        doc.trocar_axarq(&bytes, doc.id_gravacao)?;
        // O arquivo já vale; sem diário, `protegido` fica falso e o próximo registro tenta.
        doc.recriar_diario_sobre_orfao();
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
            diario_alheio_sem_copia: None,
            troca_incerta: None,
        };

        let nome_diario = doc.nome_diario();
        let diario = doc
            .armazenamento
            .ler(&nome_diario)
            .map_err(|e| io_erro(OperacaoArmazenamento::Ler, &nome_diario, e))?;
        let (lida, de) = match diario.as_deref().map(recuperacao::ler_com_conversao) {
            // Sem diário: começa um novo para esta gravação.
            None => {
                doc.recriar_diario_ou_avisar(&mut avisos);
                return Ok(pronto(doc, projeto, avisos));
            }
            Some(Leitura::Atual(lida)) => (lida, None),
            Some(Leitura::Convertida { lida, de }) => (lida, Some(de)),
            Some(Leitura::SemConversao { versao_formato }) => {
                doc.tratar_diario_alheio(
                    &format!("versao-{versao_formato}"),
                    &mut avisos,
                    |guardado| AvisoLocal::DiarioDeOutraVersao {
                        versao: versao_formato,
                        guardado,
                    },
                );
                return Ok(pronto(doc, projeto, avisos));
            }
            Some(Leitura::ConversaoFalhou { de, .. }) => {
                doc.tratar_diario_alheio(&format!("versao-{de}"), &mut avisos, |guardado| {
                    AvisoLocal::DiarioDeOutraVersao {
                        versao: de,
                        guardado,
                    }
                });
                return Ok(pronto(doc, projeto, avisos));
            }
        };

        let do_arquivo = lida.cabecalho.as_ref().is_some_and(|c| {
            c.id_projeto == doc.id_projeto && c.id_gravacao == Some(doc.id_gravacao)
        });
        if !do_arquivo {
            doc.tratar_diario_alheio("outra-gravacao", &mut avisos, |guardado| {
                AvisoLocal::DiarioDeOutraGravacao { guardado }
            });
            return Ok(pronto(doc, projeto, avisos));
        }
        if lida.registros.is_empty() {
            // Nada a recuperar. Com linha estragada, o diário original fica guardado.
            if matches!(
                lida.problema,
                Some(ProblemaRecuperacao::LinhaEstragada { .. })
            ) {
                doc.tratar_diario_alheio("com-defeito", &mut avisos, |guardado| {
                    AvisoLocal::DiarioComDefeito { guardado }
                });
            } else {
                doc.recriar_diario_ou_avisar(&mut avisos);
            }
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
            diario_alheio_sem_copia: None,
            troca_incerta: None,
        };
        doc.recriar_diario_sobre_orfao();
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
    /// diário. Registro vazio não faz nada.
    ///
    /// `Err` **não desfaz o passo**: ele continua aplicado ao projeto em memória, e a chamada
    /// quer dizer "aplicado, mas não protegido" (`protegido` fica falso). Quem chama não deve
    /// desfazer a transação; a próxima chamada recria o diário com todos os passos. Qualquer
    /// falha (escrita, ou a linha que não se monta) entra nesse caso.
    ///
    /// Com uma troca do `.axarq` pendente (ver [`salvar`](Self::salvar)), a chamada relê o
    /// manifesto antes de tudo. Enquanto não der para saber qual gravação ficou, devolve `Err`
    /// (erro de [`Erro::Armazenamento`] com `operacao` `Ler` e mensagem "troca incerta"), e
    /// quem chama deve pedir um `salvar`.
    pub fn registrar(&mut self, registro: &Registro) -> Result<(), Erro> {
        if registro.e_vazio() {
            return Ok(());
        }
        self.passos.push(registro.clone());
        self.resolver_troca_incerta()?;
        if !self.protegido {
            if let Some(rotulo) = self.diario_alheio_sem_copia.take() {
                // O diário alheio ainda está no lugar: guarda a cópia antes de recriar. Se
                // não der, o passo fica na memória e o diário alheio não é tocado. Sem diário
                // no lugar não há o que copiar: a pendência sai e o diário é recriado.
                if let Err(erro) = self.guardar_diario_se_houver(&rotulo) {
                    self.diario_alheio_sem_copia = Some(rotulo);
                    return Err(erro);
                }
            }
            return self.recriar_diario();
        }
        let nome = self.nome_diario();
        let linha = match codificar(&LinhaPasso {
            seq: self.passos.len() as u64,
            registro: registro.clone(),
        }) {
            Ok(linha) => linha,
            Err(e) => {
                // A linha não entrou no diário: sem isto o próximo `seq` sairia com um buraco
                // e a leitura pararia ali.
                self.protegido = false;
                return Err(io_erro(OperacaoArmazenamento::Acrescentar, &nome, e));
            }
        };
        match self.armazenamento.acrescentar(&nome, &linha) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.protegido = false;
                Err(io_erro(OperacaoArmazenamento::Acrescentar, &nome, e))
            }
        }
    }

    /// Grava o projeto como a nova gravação e recria o diário com ela como base. Ver a
    /// documentação do módulo.
    ///
    /// Falha antes da troca (ou uma troca que não aconteceu) é erro e deixa o `.axarq` e o
    /// diário como estavam. Se o `.axarq` novo ficou no armazenamento, o `salvar` é `Ok`,
    /// mesmo com erro na resposta do `gravar`. Se não dá para saber qual ficou (a releitura
    /// falha), a troca fica pendente e o `salvar` é erro; o próximo `registrar` ou `salvar` a
    /// resolve. Se o diário não pôde ser recriado depois da troca, ou o diário alheio não pôde
    /// ser copiado antes de ser recriado, o `salvar` também é `Ok`, com um
    /// [`AvisoLocal::SemProtecao`] (e o diário alheio fica como está).
    pub fn salvar(&mut self, projeto: &Projeto) -> Result<Vec<AvisoLocal>, Erro> {
        // Uma troca pendente se resolve antes. Se ainda não dá para saber, o salvar segue e
        // grava de novo: a troca nova, conferida, é que define a base.
        let _ = self.resolver_troca_incerta();
        let nova = Uuid::new_v4();
        let bytes = self.montar(projeto, nova)?;
        self.trocar_axarq(&bytes, nova)?;
        self.id_gravacao = nova;
        self.passos.clear();
        // Como o desktop: os recursos que a tabela já não cita saem da memória.
        let citados: HashSet<String> = projeto
            .recursos()
            .iter()
            .map(|(_, r)| nome_do_recurso(r))
            .collect();
        self.recursos.retain(|nome, _| citados.contains(nome));
        // O arquivo novo já vale. Um diário alheio que a abertura não pôde guardar só é
        // recriado depois de copiado: se a cópia falha, ele fica como está.
        let mut avisos = Vec::new();
        let copia = self
            .diario_alheio_sem_copia
            .clone()
            .map(|rotulo| self.guardar_diario_se_houver(&rotulo));
        if let Some(Err(erro)) = copia {
            self.protegido = false;
            avisos.push(AvisoLocal::SemProtecao {
                motivo: format!(
                    "o diário de recuperação de outra gravação não pôde ser guardado de \
                     lado ({erro}); ele não será sobrescrito até ser copiado"
                ),
            });
            return Ok(avisos);
        }
        // Sem diário, `protegido` fica falso e o próximo registro tenta.
        self.recriar_diario_ou_avisar(&mut avisos);
        Ok(avisos)
    }

    /// Os bytes de um `.axarq` com este projeto, para o app Arquivos. Não muda o documento nem
    /// o armazenamento.
    pub fn exportar(&self, projeto: &Projeto) -> Result<Vec<u8>, Erro> {
        self.montar(projeto, Uuid::new_v4())
    }

    /// Monta o `.axarq` com `id_gravacao` e confere relendo em memória: a leitura é estrita
    /// (um recurso que não lê até o fim é erro, não aviso) e todas as entradas lidas têm de ser
    /// as montadas, como no desktop.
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

        let lidas = ConteinerZip.ler(&mut Cursor::new(bytes.as_slice()), &self.limites)?;
        if lidas != entradas {
            return Err(Erro::ReleituraDiferente { nome });
        }
        let relido = Pacote::de_entradas(lidas, &self.limites)?;
        if relido.projeto != *projeto || relido.manifesto != manifesto {
            return Err(Erro::ReleituraDiferente { nome });
        }
        Ok(bytes)
    }

    /// Troca o `.axarq` pelo `bytes` (a gravação `nova`) e confere o que ficou no armazenamento.
    /// Vale com `gravar` Ok ou Err, porque uma resposta perdida pode ter deixado a troca feita:
    ///
    /// - o armazenamento tem os `bytes` novos: a troca valeu, `Ok`;
    /// - tem a gravação antiga (a deste documento): erro, e nada muda (diário e `protegido`);
    /// - não dá para saber (a releitura falha, ou o conteúdo é outro): `protegido` vira falso,
    ///   a troca fica **pendente** (`troca_incerta`) e o erro é "troca incerta". A pendência se
    ///   resolve no próximo `registrar` ou `salvar`, em [`resolver_troca_incerta`].
    fn trocar_axarq(&mut self, bytes: &[u8], nova: Uuid) -> Result<(), Erro> {
        let nome = self.nome_axarq();
        let escrita = self
            .armazenamento
            .gravar(&nome, bytes)
            .map_err(|e| io_erro(OperacaoArmazenamento::Gravar, &nome, e));
        let guardado = self.armazenamento.ler(&nome);
        match guardado {
            Ok(Some(lido)) if lido == bytes => {
                self.troca_incerta = None;
                Ok(())
            }
            Ok(Some(lido)) if self.e_a_gravacao_base(&lido) => {
                self.troca_incerta = None;
                escrita.and(Err(Erro::ReleituraDiferente { nome }))
            }
            outro => {
                self.protegido = false;
                self.troca_incerta = Some(TrocaIncerta {
                    id_novo: nova,
                    passos_incluidos: self.passos.len(),
                });
                Err(match outro {
                    Err(e) => incerta(&nome, format!("o arquivo não pôde ser relido ({e})")),
                    Ok(None) => incerta(&nome, "o arquivo não está mais no armazenamento"),
                    Ok(Some(_)) => incerta(&nome, "o arquivo guardado não é este projeto"),
                })
            }
        }
    }

    /// Confere, relendo só o manifesto do `.axarq`, a troca que ficou pendente (ver
    /// [`trocar_axarq`](Self::trocar_axarq)). Se o arquivo é a gravação nova, ela vira a base:
    /// os passos feitos depois do `salvar` ficam, e o diário é recriado pelo chamador (que
    /// copia antes um diário alheio). Se é a antiga, a pendência sai e segue com a base antiga.
    /// Se ainda não dá para saber, o diário é recriado com a base antiga (melhor esforço, sem
    /// proteção) e o resultado é o erro "troca incerta".
    ///
    /// Os recursos que a tabela já não cita só saem no próximo `salvar`, que tem o projeto.
    fn resolver_troca_incerta(&mut self) -> Result<(), Erro> {
        let Some(troca) = self.troca_incerta else {
            return Ok(());
        };
        let nome = self.nome_axarq();
        let guardado = self.armazenamento.ler(&nome);
        match guardado {
            Ok(Some(bytes)) if self.id_gravacao_guardada(&bytes) == Some(troca.id_novo) => {
                self.id_gravacao = troca.id_novo;
                let ja_na_base = troca.passos_incluidos.min(self.passos.len());
                self.passos.drain(..ja_na_base);
                self.troca_incerta = None;
                // O diário em disco ainda é o da base antiga: quem chama o recria.
                self.protegido = false;
                Ok(())
            }
            Ok(Some(bytes)) if self.e_a_gravacao_base(&bytes) => {
                self.troca_incerta = None;
                self.protegido = false;
                Ok(())
            }
            outro => {
                self.protegido = false;
                // Com diário alheio ainda no lugar, ele não é recriado (seria sobrescrito).
                if self.diario_alheio_sem_copia.is_none() {
                    // Melhor esforço: a base antiga com todos os passos. Sem proteção de
                    // verdade (o `protegido` segue falso), mas o passo não fica só na memória.
                    let _ = self.recriar_diario();
                    self.protegido = false;
                }
                Err(match outro {
                    Err(e) => incerta(&nome, format!("o arquivo não pôde ser relido ({e})")),
                    Ok(None) => incerta(&nome, "o arquivo não está mais no armazenamento"),
                    Ok(Some(_)) => incerta(&nome, "o arquivo guardado não é este projeto"),
                })
            }
        }
    }

    /// `true` se estes bytes de `.axarq` são a gravação base deste documento. Lê só o manifesto.
    fn e_a_gravacao_base(&self, bytes: &[u8]) -> bool {
        self.id_gravacao_guardada(bytes) == Some(self.id_gravacao)
    }

    /// O `id_gravacao` de um `.axarq` guardado, lido só do manifesto e pela chave crua (como o
    /// `id_do_definitivo` do desktop, sem a cadeia de conversão de versões). `None` se não é um
    /// projeto legível.
    fn id_gravacao_guardada(&self, bytes: &[u8]) -> Option<Uuid> {
        let manifesto = ConteinerZip
            .ler_manifesto(&mut Cursor::new(bytes), &self.limites)
            .ok()?;
        serde_json::from_slice::<serde_json::Value>(&manifesto)
            .ok()?
            .get(CHAVE_ID_GRAVACAO)?
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
    }

    /// Escreve o diário inteiro: cabeçalho e os `passos` da base. Só volta `protegido` se der
    /// certo. Depois de recriado, o diário em disco é o desta sessão e nada alheio resta.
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
        self.diario_alheio_sem_copia = None;
        Ok(())
    }

    /// Cria o diário de um `.axarq` que acabou de ser criado (`novo` e `importar`). Um diário
    /// que já está ali sem o `.axarq` é de um trabalho que a queda deixou para trás: se tem
    /// passos (ou linha estragada), é guardado de lado com o rótulo `orfao` antes de ser
    /// substituído. Se a cópia falha, o diário fica como está e não é sobrescrito: o `registrar`
    /// e o `salvar` tentam a cópia de novo, como na abertura com diário alheio. Diário só com
    /// cabeçalho não tem o que recuperar e é substituído direto.
    fn recriar_diario_sobre_orfao(&mut self) {
        let nome = self.nome_diario();
        let tem_trabalho = match self.armazenamento.ler(&nome) {
            Ok(Some(bytes)) => !diario_so_com_cabecalho(&bytes),
            Ok(None) => false,
            // Sem poder ler, não se sabe se há trabalho: trata como se houvesse.
            Err(_) => true,
        };
        if !tem_trabalho {
            let _ = self.recriar_diario();
            return;
        }
        match self.guardar_diario_se_houver(ROTULO_DIARIO_ORFAO) {
            Ok(_) => {
                let _ = self.recriar_diario();
            }
            Err(_) => {
                self.protegido = false;
                self.diario_alheio_sem_copia = Some(ROTULO_DIARIO_ORFAO.to_owned());
            }
        }
    }

    /// Como [`recriar_diario`](Self::recriar_diario), mas a falha vira um
    /// [`AvisoLocal::SemProtecao`] em vez de erro (a abertura e o `salvar` não dependem disso).
    fn recriar_diario_ou_avisar(&mut self, avisos: &mut Vec<AvisoLocal>) {
        if let Err(erro) = self.recriar_diario() {
            avisos.push(AvisoLocal::SemProtecao {
                motivo: format!("o diário de recuperação não pôde ser recriado: {erro}"),
            });
        }
    }

    /// Um diário que não é o desta gravação (ou de outra versão, ou com defeito) é guardado de
    /// lado e o diário é recriado, com `aviso` sobre o nome guardado. Se a cópia falha (sem
    /// espaço), o projeto abre sem proteção: o diário original fica como está, sem ser
    /// sobrescrito até ser copiado. O `registrar` e o `salvar` tentam a cópia de novo.
    fn tratar_diario_alheio(
        &mut self,
        rotulo: &str,
        avisos: &mut Vec<AvisoLocal>,
        aviso: impl FnOnce(String) -> AvisoLocal,
    ) {
        match self.guardar_diario(rotulo) {
            Ok(guardado) => {
                avisos.push(aviso(guardado));
                self.recriar_diario_ou_avisar(avisos);
            }
            Err(erro) => {
                self.protegido = false;
                self.diario_alheio_sem_copia = Some(rotulo.to_owned());
                avisos.push(AvisoLocal::SemProtecao {
                    motivo: format!(
                        "o diário de recuperação não pôde ser guardado de lado ({erro}); \
                         ele não será sobrescrito até ser copiado"
                    ),
                });
            }
        }
    }

    /// Copia o diário atual para um nome livre `<base>.recuperacao.<rotulo>.<data>` (com `-2`,
    /// `-3`... se já existe) e devolve esse nome. O diário original não é tocado aqui.
    fn guardar_diario(&mut self, rotulo: &str) -> Result<String, Erro> {
        let nome = self.nome_diario();
        self.guardar_diario_se_houver(rotulo)?
            .ok_or_else(|| Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Ler,
                nome,
                mensagem: "o diário não existe".into(),
            })
    }

    /// Como [`guardar_diario`](Self::guardar_diario), mas sem diário no lugar não é erro: devolve
    /// `None`, porque não há o que copiar.
    fn guardar_diario_se_houver(&mut self, rotulo: &str) -> Result<Option<String>, Erro> {
        let nome = self.nome_diario();
        let Some(bytes) = self
            .armazenamento
            .ler(&nome)
            .map_err(|e| io_erro(OperacaoArmazenamento::Ler, &nome, e))?
        else {
            return Ok(None);
        };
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
        Ok(Some(destino))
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

    /// Aplica os passos ao projeto (com a validação do modelo), passo a passo, e regrava o diário
    /// só com os que aplicaram. Se um passo não aplica, para ali: o prefixo válido fica no
    /// projeto, o diário original é guardado de lado (`nao-aplicada`) **antes** da regravação,
    /// e o resultado é `Ok` com um [`AvisoLocal::RecuperacaoParcial`] (passo e motivo). Só um
    /// erro de armazenamento devolve a recuperação, sem mudança no projeto.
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
        let mut aplicados = 0;
        let mut falha = None;
        for (i, r) in registros.iter().enumerate() {
            match copia.aplicar(r) {
                Ok(_) => aplicados += 1,
                Err(e) => {
                    falha = Some((i + 1, e.to_string()));
                    break;
                }
            }
        }
        let feito = match falha {
            Some((passo, motivo)) => regravar_parcial(
                &mut documento,
                &registros[..aplicados],
                Parcial {
                    passo,
                    motivo,
                    aplicados,
                },
                &mut avisos,
            ),
            None => regravar_diario_aplicado(&mut documento, de, problema, &registros, &mut avisos),
        };
        if let Err(erro) = feito {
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

/// O passo `passo` da recuperação não aplicou (ver [`AvisoLocal::RecuperacaoParcial`]).
struct Parcial {
    passo: usize,
    motivo: String,
    aplicados: usize,
}

/// Guarda o diário original antes de tudo (`nao-aplicada`), regrava o diário só com os
/// `aplicados` anteriores e põe o aviso. O aviso só entra se a regravação deu certo.
fn regravar_parcial<A: Armazenamento>(
    documento: &mut DocumentoLocal<A>,
    aplicados: &[Registro],
    parcial: Parcial,
    avisos: &mut Vec<AvisoLocal>,
) -> Result<(), Erro> {
    let guardado = documento.guardar_diario("nao-aplicada")?;
    documento.passos = aplicados.to_vec();
    documento.recriar_diario()?;
    avisos.push(AvisoLocal::RecuperacaoParcial {
        passo: parcial.passo,
        motivo: parcial.motivo,
        aplicados: parcial.aplicados,
        guardado,
    });
    Ok(())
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

/// `true` se o diário só tem o cabeçalho: nenhum passo e nenhuma linha estragada.
fn diario_so_com_cabecalho(bytes: &[u8]) -> bool {
    matches!(
        recuperacao::ler_com_conversao(bytes),
        Leitura::Atual(lida) if lida.registros.is_empty() && lida.problema.is_none()
    )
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

/// Se o arquivo existe. Pergunta ao armazenamento com `ler` (que passa pela busca do próprio
/// sistema de arquivos), e não por comparação com a lista de `listar`: num sistema que ignora
/// maiúsculas, "Cozinha" e "cozinha.axarq" são o mesmo arquivo.
fn existe<A: Armazenamento>(armazenamento: &A, nome: &str) -> Result<bool, Erro> {
    armazenamento
        .ler(nome)
        .map(|bytes| bytes.is_some())
        .map_err(|e| io_erro(OperacaoArmazenamento::Ler, nome, e))
}

fn io_erro(operacao: OperacaoArmazenamento, nome: &str, erro: io::Error) -> Erro {
    Erro::Armazenamento {
        operacao,
        nome: nome.to_owned(),
        mensagem: erro.to_string(),
    }
}

/// O erro de uma troca que não pôde ser confirmada: `Armazenamento` com `Ler` e a mensagem
/// "troca incerta". A interface reconhece pela mensagem e pede um novo `salvar`.
fn incerta(nome: &str, motivo: impl std::fmt::Display) -> Erro {
    Erro::Armazenamento {
        operacao: OperacaoArmazenamento::Ler,
        nome: nome.to_owned(),
        mensagem: format!("troca incerta: {motivo}"),
    }
}
