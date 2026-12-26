//! Aplicação da conversão ao projeto: `Conversao::aplicar`, dentro de uma transação do chamador.
//!
//! Insere na ordem de dependência (níveis, ambientes, cômodos, paredes, aberturas, pisos, forros e
//! objetos de malha de referência), com `inserir_com_id`.
//!
//! Duas formas de aplicar (ver `docs/leitor-ifc-conversao.md`, "Reimportação"):
//! - [`Conversao::aplicar`]: o projeto não tem o arquivo. Se um Id já existe no projeto, esse objeto
//!   entra com `Id::novo()`, as referências a ele são remapeadas e sai o aviso IR012.
//! - [`Conversao::aplicar_reimportacao`]: o mesmo IFC de novo. O Id (GlobalId) é a chave: o objeto
//!   que já existe é atualizado no lugar (`substituir`), o igual fica como está, o que não existe
//!   entra. Os campos que são do projeto (etiquetas, código, ambiente de um objeto reagrupado pela
//!   pessoa) são preservados; ver `reimportacao::preservar_*`. A malha que agora vem nativa sai, e o
//!   nativo entra no lugar dela com o que a pessoa deu.
//!
//! `Conversao::comparar` é um ensaio desta mesma aplicação, e `ResumoAplicacao::comparacao` é a conta dela.
//!
//! Os .glb das referências passam por `registrar`, uma vez por conteúdo distinto (ver
//! `docs/leitor-ifc-conversao.md`, "Referências"); cada `ObjetoMalha` aponta para o `Recurso` do seu.

use std::collections::{HashMap, HashSet};

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, ETIQUETA_A_DEFINIR_PE_DIREITO,
    ETIQUETA_VEIO_DO_REVIT, Etiqueta, Forro, Id, IdQualquer, Laje, Material, MotivoAConferir,
    Nivel, Objeto, ObjetoMalha, Parede, Pilar, Piso, Ponto, Recurso, TipoMaterial, Tx, Uuid, Viga,
    VistaProjeto,
};

use super::altura_do_comodo::{AlturaMantida, AlturasDosComodos};
use super::geom::proximo;
use super::guid::id_deterministico;
use super::marcas::{Marcador, marcar_pe_direito, marcar_so_a_forma, tem_etiqueta, tirar_etiqueta};
use super::parede_de_novo::{
    assentar, assentar_abertura, converter_sentido, invertidas, mudou, referencia_trocou_de_face,
    virar, virar_abertura,
};
use super::reimportacao::{
    DoArquivo, NiveisDepois, PeDireito, SobreOPeDireito, TipoObjeto, agregador_no_projeto,
    nativo_no_projeto, preservar_abertura, preservar_ambiente, preservar_comodo, preservar_forro,
    preservar_laje, preservar_malha, preservar_nivel, preservar_nivel_da_parede, preservar_parede,
    preservar_pilar, preservar_piso, preservar_viga,
};
use super::tipos::{
    AvisoIfc, Conversao, ErroAplicacao, PE_DIREITO_DO_ULTIMO_NIVEL_MM, ReferenciaLida,
    ResumoAplicacao,
};

/// O registrador de .glb que `Conversao::aplicar` recebe: (bytes, nome do arquivo) -> `Recurso`.
pub type Registrador<'a, E> = dyn FnMut(&[u8], &str) -> Result<Recurso, E> + 'a;

/// Nome dos ambientes que a conversão cria para o que não está num cômodo.
pub(super) const NOME_DO_GRUPO: &str = "Importado do IFC";

/// O mesmo, com o nome do pavimento: quando há mais de um com paredes ou referências.
pub(super) fn nome_do_grupo_do_nivel(nivel: &str) -> String {
    format!("{NOME_DO_GRUPO} ({nivel})")
}

/// Id do ambiente de um grupo: sai do Id do nível e do nome, para ser o mesmo ao trazer de novo.
pub(super) fn id_do_grupo(nivel: Option<Id<Nivel>>, nome: &str) -> Id<Ambiente> {
    id_deterministico(&match nivel {
        Some(nivel) => format!("ambiente-parede#{nivel}#{nome}"),
        None => format!("ambiente-parede#sem-pavimento#{nome}"),
    })
}

/// O nome da malha é o que a conversão deu, "Nome (IfcTipo)" ou "IfcTipo sem nome" (ver `nome_do_objeto`), e não um da
/// pessoa.
fn nome_gerado(nome: &str) -> bool {
    let tipo = match nome.strip_suffix(" sem nome") {
        Some(tipo) => tipo,
        None => match nome.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) {
            Some((_, tipo)) => tipo,
            None => return false,
        },
    };
    tipo.strip_prefix("Ifc")
        .is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Os recursos que um material (cor ou mapa) ou um objeto de malha cita: como `recurso` ou `recurso_original`,
/// em malha ativa ou em quarentena. É o critério de `remover_recursos_sem_uso` do editor
/// (`sessao/aparencia.rs`). Sem ele, a troca tirava o .glb que a quarentena ou a Faxina ainda usam, e a
/// reimportação inteira era recusada.
fn recursos_em_uso(projeto: VistaProjeto<'_>) -> HashSet<Id<Recurso>> {
    let mut em_uso = HashSet::new();
    for (_, m) in projeto.materiais().iter() {
        em_uso.extend(m.textura);
        if let Some(mapas) = m.aparencia.as_ref().and_then(|a| a.mapas.as_ref()) {
            em_uso.extend(mapas.relevo);
            em_uso.extend(mapas.rugosidade);
        }
    }
    for (_, m) in projeto.malhas().iter() {
        em_uso.insert(m.recurso);
        em_uso.extend(m.recurso_original);
    }
    em_uso
}

/// Quem remapeou: o Id novo de cada objeto do arquivo, por tipo.
#[derive(Default)]
struct Mapas {
    niveis: HashMap<Id<Nivel>, Id<Nivel>>,
    ambientes: HashMap<Id<Ambiente>, Id<Ambiente>>,
    comodos: HashMap<Id<Comodo>, Id<Comodo>>,
    paredes: HashMap<Id<Parede>, Id<Parede>>,
    materiais: HashMap<Id<Material>, Id<Material>>,
}

/// Um Id escolhido para um objeto: o do arquivo, ou um novo (com aviso) se ele já existe.
fn escolher<T: Objeto>(
    tx: &Tx<'_>,
    reimportar: bool,
    id: Id<T>,
    nome: Option<&str>,
    resumo: &mut ResumoAplicacao,
) -> Id<T> {
    if reimportar || tx.obter(id).is_none() {
        return id;
    }
    resumo.reatribuidos += 1;
    resumo.avisos.push(AvisoIfc {
        codigo: "IR012",
        global_id: None,
        nome: nome.map(str::to_string),
        texto: "objeto já existe no projeto: entrou com outro identificador (para atualizar o que já existe, use a reimportação)".into(),
    });
    Id::novo()
}

/// Uma aplicação em andamento.
struct Aplicacao<'a> {
    conversao: &'a Conversao,
    marcador: Marcador,
    resumo: &'a mut ResumoAplicacao,
    /// Os ambientes que a conversão cria para o que não está num cômodo ("Importado do IFC"): estar num deles não
    /// é escolha da pessoa.
    grupos: HashSet<Id<Ambiente>>,
    /// Recursos que uma malha deixou de citar: saem no fim, se ninguém mais os cita. Senão, ficariam sem dono até a
    /// Faxina.
    soltos: Vec<Id<Recurso>>,
}

impl<'a> Aplicacao<'a> {
    fn nova(
        conversao: &'a Conversao,
        projeto: VistaProjeto<'_>,
        resumo: &'a mut ResumoAplicacao,
    ) -> Self {
        let mut grupos = HashSet::from([id_do_grupo(None, NOME_DO_GRUPO)]);
        let do_arquivo = conversao.niveis.iter().map(|(id, n)| (*id, n));
        for (id, nivel) in projeto.niveis().iter().chain(do_arquivo) {
            grupos.insert(id_do_grupo(Some(id), NOME_DO_GRUPO));
            grupos.insert(id_do_grupo(Some(id), &nome_do_grupo_do_nivel(&nivel.nome)));
        }
        Self {
            conversao,
            marcador: Marcador::novo(conversao),
            resumo,
            grupos,
            soltos: Vec::new(),
        }
    }

    /// Grava o objeto `id` da conversão no Id `destino`. `atual` é o que o projeto tem ali, e então `valor` já traz o
    /// que é dele (`preservar_*`): igual, não é tocado; diferente, é trocado no lugar. Sem `atual`, entra; e se há uma
    /// malha com esse Id, no lugar dela, com o que `herdar` tirar da malha.
    fn gravar<T: DoArquivo>(
        &mut self,
        tx: &mut Tx<'_>,
        id: Id<T>,
        destino: Id<T>,
        mut valor: T,
        atual: Option<T>,
        herdar: impl FnOnce(&mut T, &ObjetoMalha),
    ) -> Result<(), modelo::Erro> {
        if let Some(atual) = atual {
            if self.conversao.veio_do_revit {
                // O Revit voltou a trazer o objeto inteiro.
                let marca = MotivoAConferir::SoAForma.etiqueta();
                tirar_etiqueta(tx.projeto(), valor.etiquetas_mut(), marca);
            }
            if valor == atual {
                self.resumo.mantidos += 1;
                self.resumo.comparacao.mantidos += 1;
                return Ok(());
            }
            self.contar_mudanca(tx, T::TIPO, atual.etiquetas());
            if self.veio_de_ifc(tx, atual.etiquetas()) {
                // Dali em diante ele é do Revit. Só o que mudou: o igual não é tocado.
                self.marcador.passar_ao_revit(tx, id, valor.etiquetas_mut());
            }
            tx.substituir(destino, valor)?;
            self.resumo.atualizados += 1;
            return Ok(());
        }
        if let Some(malha) = self.tirar_malha(tx, destino.uuid(), T::TIPO)? {
            self.contar_mudanca(tx, T::TIPO, &malha.etiquetas);
            herdar(&mut valor, &malha);
            *valor.etiquetas_mut() = self.marcador.herdadas(tx, id, &malha.etiquetas);
        } else {
            self.resumo.comparacao.registrar_entrada(T::TIPO);
            *valor.etiquetas_mut() = self.marcador.etiquetas(tx, id);
        }
        tx.inserir_com_id(destino, valor)
    }

    /// O arquivo é do Revit, e o objeto do projeto que ele traz de novo, com estas etiquetas, não era.
    fn veio_de_ifc(&self, tx: &Tx<'_>, etiquetas: &[Id<Etiqueta>]) -> bool {
        self.conversao.veio_do_revit
            && !tem_etiqueta(tx.projeto(), etiquetas, ETIQUETA_VEIO_DO_REVIT)
    }

    /// Um objeto do projeto que o arquivo traz, com estas etiquetas, muda.
    fn contar_mudanca(&mut self, tx: &Tx<'_>, tipo: TipoObjeto, etiquetas: &[Id<Etiqueta>]) {
        self.resumo.comparacao.registrar_mudanca(tipo);
        if self.veio_de_ifc(tx, etiquetas) {
            self.resumo.comparacao.vieram_de_ifc += 1;
        }
    }

    /// Um objeto que o arquivo não traz muda, por causa do que ele traz. Não ganha a origem.
    fn mudar_o_da_pessoa<T: Objeto>(
        &mut self,
        tx: &mut Tx<'_>,
        id: Id<T>,
        tipo: TipoObjeto,
        mudar: impl FnOnce(&mut T),
    ) -> Result<(), modelo::Erro> {
        self.resumo.comparacao.registrar_mudanca(tipo);
        self.resumo.atualizados += 1;
        tx.alterar(id, mudar)
    }

    /// Diz que o cômodo ficou com pé-direito próprio.
    fn avisar_altura_mantida(&mut self, nome: &str, altura: &AlturaMantida) {
        self.resumo.avisos.push(AvisoIfc {
            codigo: "IR026",
            global_id: None,
            nome: Some(nome.to_string()),
            texto: format!(
                "o forro ou um ponto do cômodo não cabe no pé-direito de {} mm: o cômodo ficou com {} mm",
                altura.nao_serve, altura.ficou
            ),
        });
    }

    /// Os avisos `IR038` e `IR039` de um piso ou forro da reimportação (ver `preservar_piso`), cada um com o seu código,
    /// e com o nome do cômodo no projeto.
    fn avisar_revestimento(&mut self, comodo: Option<&str>, avisos: Vec<(&'static str, String)>) {
        for (codigo, texto) in avisos {
            self.resumo.avisos.push(AvisoIfc {
                codigo,
                global_id: None,
                nome: comodo.map(str::to_string),
                texto,
            });
        }
    }

    /// Um objeto de malha de referência com o mesmo Id (GlobalId) de um nativo que entra é o mesmo elemento: antes ele
    /// não cabia no modelo do programa, ou o leitor não o convertia. A malha sai, com o aviso IR025, e não sobram duas
    /// cópias no 3D nem na exportação.
    fn tirar_malha(
        &mut self,
        tx: &mut Tx<'_>,
        uuid: Uuid,
        tipo: TipoObjeto,
    ) -> Result<Option<ObjetoMalha>, modelo::Erro> {
        let id = Id::<ObjetoMalha>::de_uuid(uuid);
        if tx.obter(id).is_none() {
            return Ok(None);
        }
        let malha = tx.remover(id)?;
        self.soltos.push(malha.recurso);
        self.soltos.extend(malha.recurso_original);
        use TipoObjeto::{Abertura, Comodo, Forro, Parede, Piso};
        let nome_perdido = match tipo {
            _ if nome_gerado(&malha.nome) => "",
            Comodo => "; o nome dado a ele saiu junto, porque o nome do cômodo vem do arquivo",
            Parede | Abertura | Piso | Forro => {
                "; o nome dado a ele saiu junto, porque esse tipo de objeto não tem nome"
            }
            _ => "",
        };
        self.resumo.avisos.push(AvisoIfc {
            codigo: "IR025",
            global_id: None,
            nome: Some(malha.nome.clone()),
            texto: format!(
                "objeto de malha de referência com o mesmo GlobalId: saiu, e o objeto nativo entrou no lugar{nome_perdido}"
            ),
        });
        Ok(Some(malha))
    }

    /// O ambiente em que a pessoa pôs a malha, ou `None` se é um dos que a conversão cria.
    fn ambiente_da_pessoa(&self, malha: &ObjetoMalha) -> Option<Id<Ambiente>> {
        (!self.grupos.contains(&malha.ambiente)).then_some(malha.ambiente)
    }

    /// O pé-direito de um pavimento ou ambiente que o projeto já tem, com as marcas dele (ver [`PeDireito`]). `objeto`
    /// é o da conversão, e `valor` chega com o do arquivo e sai com o que vale.
    fn acertar_pe_direito(
        &mut self,
        tx: &mut Tx<'_>,
        objeto: IdQualquer,
        nome: &str,
        (valor, etiquetas): (&mut f64, &mut Vec<Id<Etiqueta>>),
        do_projeto: f64,
        (ninguem_corrigiu, ultimo_no_projeto): (bool, bool),
    ) {
        let do_arquivo = *valor;
        let e_nivel = objeto.tabela == Nivel::TABELA;
        let escolha = if self.conversao.pe_direito_na_faixa {
            let veio_do_revit = tem_etiqueta(tx.projeto(), etiquetas, ETIQUETA_VEIO_DO_REVIT);
            let sobre = SobreOPeDireito {
                presumido: self.conversao.pes_direitos_a_definir.get(&objeto).copied(),
                veio_do_revit,
                a_definir: tem_etiqueta(tx.projeto(), etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO),
                ultimo_no_projeto,
                segue_o_arquivo: e_nivel && ninguem_corrigiu,
            };
            PeDireito::escolher(do_arquivo, do_projeto, &sobre)
        } else if e_nivel {
            return;
        } else if do_arquivo == do_projeto {
            PeDireito::DoProjeto
        } else {
            PeDireito::DoProjetoComAviso
        };
        match escolha {
            PeDireito::DoArquivo => {
                tirar_etiqueta(tx.projeto(), etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO);
            }
            PeDireito::ADefinir => {
                *valor = PE_DIREITO_DO_ULTIMO_NIVEL_MM;
                marcar_pe_direito(tx, etiquetas);
            }
            PeDireito::DoProjeto => *valor = do_projeto,
            PeDireito::DoProjetoComAviso => {
                *valor = do_projeto;
                self.resumo.avisos.push(AvisoIfc {
                    codigo: "IR026",
                    global_id: None,
                    nome: Some(nome.to_string()),
                    texto: format!(
                        "pé-direito do arquivo ({do_arquivo} mm) difere do projeto ({do_projeto} mm): mantido o do projeto"
                    ),
                });
            }
        }
        // Só chega aqui com outro valor o pavimento do arquivo do Revit: no IFC comum ele segue o arquivo, calado.
        if e_nivel && !proximo(*valor, do_projeto) {
            let mm = |v: f64| (v * 10.0).round() / 10.0;
            let origem = match escolha {
                PeDireito::ADefinir => "a definir",
                _ => "como no arquivo",
            };
            self.resumo.avisos.push(AvisoIfc {
                codigo: "IR026",
                global_id: None,
                nome: Some(nome.to_string()),
                texto: format!(
                    "o pé-direito do pavimento era {} mm e passou a {} mm, {origem}",
                    mm(do_projeto),
                    mm(*valor)
                ),
            });
        }
    }

    /// O arquivo traz como malha de referência o que o projeto tem como nativo: fica o nativo, e a prévia conta um
    /// conflito. Se os dois vieram do Revit, ele leva a marca de que está com a forma antiga.
    fn manter_o_nativo(&mut self, tx: &mut Tx<'_>, r: &ReferenciaLida) -> Result<(), modelo::Erro> {
        let comparacao = &mut self.resumo.comparacao;
        comparacao.registrar_conflito(TipoObjeto::Referencia);
        self.resumo.avisos.push(AvisoIfc {
            codigo: "IR028",
            global_id: Some(r.global_id.clone()),
            nome: Some(r.nome.clone()),
            texto: format!(
                "o arquivo traz '{}' como malha de referência, mas o projeto o tem como nativo: a geometria do arquivo foi descartada (não aplicada). O objeto do projeto pode estar desatualizado; para trazer a versão do arquivo, apague o objeto e reimporte",
                r.nome
            ),
        });
        if !self.conversao.veio_do_revit {
            return Ok(());
        }
        let uuid = r.id.uuid();
        self.marcar_desatualizado::<Parede>(tx, uuid)?;
        self.marcar_desatualizado::<Abertura>(tx, uuid)?;
        self.marcar_desatualizado::<Comodo>(tx, uuid)?;
        self.marcar_desatualizado::<Piso>(tx, uuid)?;
        self.marcar_desatualizado::<Forro>(tx, uuid)?;
        self.marcar_desatualizado::<Pilar>(tx, uuid)?;
        self.marcar_desatualizado::<Viga>(tx, uuid)?;
        self.marcar_desatualizado::<Laje>(tx, uuid)
    }

    fn marcar_desatualizado<T: DoArquivo>(
        &mut self,
        tx: &mut Tx<'_>,
        uuid: Uuid,
    ) -> Result<(), modelo::Erro> {
        let id = Id::<T>::de_uuid(uuid);
        let Some(mut valor) = tx.obter(id).cloned() else {
            return Ok(());
        };
        let tem = |nome| tem_etiqueta(tx.projeto(), valor.etiquetas(), nome);
        if !tem(ETIQUETA_VEIO_DO_REVIT) || tem(MotivoAConferir::SoAForma.etiqueta()) {
            return Ok(());
        }
        self.contar_mudanca(tx, T::TIPO, valor.etiquetas());
        self.resumo.atualizados += 1;
        marcar_so_a_forma(tx, valor.etiquetas_mut());
        tx.substituir(id, valor)?;
        Ok(())
    }

    /// Tira os recursos que ficaram sem dono.
    fn remover_soltos(&mut self, tx: &mut Tx<'_>) -> Result<(), modelo::Erro> {
        if self.soltos.is_empty() {
            return Ok(());
        }
        let em_uso = recursos_em_uso(tx.projeto());
        for recurso in self.soltos.drain(..) {
            if !em_uso.contains(&recurso) && tx.obter(recurso).is_some() {
                tx.remover(recurso)?;
            }
        }
        Ok(())
    }
}

impl Conversao {
    /// Insere a conversão no projeto, dentro da transação `tx`. Não valida o projeto: quem
    /// fecha a transação (`Projeto::transacao`) valida, e reverte se o projeto não passar.
    ///
    /// `registrar` recebe o .glb de uma referência e o nome do arquivo, e devolve o `Recurso` que
    /// o projeto guardou (no app, `Documento::adicionar_recurso`). É chamado **uma vez por conteúdo
    /// distinto**; o `Recurso` é inserido em `tx` e cada `ObjetoMalha` aponta para o seu.
    pub fn aplicar<E>(
        &self,
        tx: &mut Tx<'_>,
        registrar: &mut Registrador<'_, E>,
    ) -> Result<ResumoAplicacao, ErroAplicacao<E>> {
        let mut resumo = ResumoAplicacao::default();
        self.aplicar_com(tx, registrar, false, &mut resumo)?;
        resumo.comparacao.avisos = resumo.avisos.clone();
        Ok(resumo)
    }

    /// Reimporta a conversão sobre um projeto que já tem o arquivo (mesmos GlobalIds, mesmos Ids).
    /// Não cria Ids novos nem emite IR012. Objetos iguais ficam como estão; os que mudaram são
    /// trocados no lugar, com os campos do projeto preservados; os novos entram. Tudo na transação
    /// `tx`, então um desfazer volta ao estado anterior. Ver [`Conversao::comparar`] para a prévia.
    pub fn aplicar_reimportacao<E>(
        &self,
        tx: &mut Tx<'_>,
        registrar: &mut Registrador<'_, E>,
    ) -> Result<ResumoAplicacao, ErroAplicacao<E>> {
        let mut resumo = ResumoAplicacao::default();
        self.aplicar_com(tx, registrar, true, &mut resumo)?;
        resumo.comparacao.avisos = resumo.avisos.clone();
        Ok(resumo)
    }

    /// As duas aplicações e a prévia (`comparar`). `resumo` vem de quem chama para sobrar a conta se a aplicação parar
    /// num erro.
    pub(super) fn aplicar_com<E>(
        &self,
        tx: &mut Tx<'_>,
        registrar: &mut Registrador<'_, E>,
        reimportar: bool,
        resumo: &mut ResumoAplicacao,
    ) -> Result<(), ErroAplicacao<E>> {
        let mut mapas = Mapas::default();
        // Antes de qualquer inserção.
        let depois = NiveisDepois::calcular(self, tx.projeto());
        let alturas = AlturasDosComodos::calcular(self, tx.projeto());
        let mut ap = Aplicacao::nova(self, tx.projeto(), resumo);

        for (id, nivel) in &self.niveis {
            let novo = escolher(tx, reimportar, *id, Some(&nivel.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut n = nivel.clone();
            if let Some(atual) = &atual {
                preservar_nivel(&mut n, atual);
                if self.pavimento_criado == Some(*id) {
                    // O nome não veio do arquivo.
                    n.nome = atual.nome.clone();
                }
                ap.acertar_pe_direito(
                    tx,
                    IdQualquer::de(*id),
                    &nivel.nome,
                    (&mut n.pe_direito, &mut n.etiquetas),
                    atual.pe_direito,
                    (
                        depois.pe_direito_do_arquivo(novo),
                        depois.ultimo_do_projeto(novo),
                    ),
                );
            }
            ap.gravar(tx, *id, novo, n, atual, |_, _| {})?;
            mapas.niveis.insert(*id, novo);
            ap.resumo.niveis += 1;
        }

        for (id, ambiente) in &self.ambientes {
            let novo = escolher(tx, reimportar, *id, Some(&ambiente.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut a = ambiente.clone();
            a.nivel = a.nivel.map(|n| mapas.niveis.get(&n).copied().unwrap_or(n));
            if let Some(atual) = &atual {
                preservar_ambiente(&mut a, atual);
                a.pe_direito = ambiente.pe_direito;
                ap.acertar_pe_direito(
                    tx,
                    IdQualquer::de(*id),
                    &ambiente.nome,
                    (&mut a.pe_direito, &mut a.etiquetas),
                    atual.pe_direito,
                    (
                        false,
                        atual.nivel.is_none_or(|n| depois.ultimo_do_projeto(n)),
                    ),
                );
            }
            ap.gravar(tx, *id, novo, a, atual, |_, _| {})?;
            mapas.ambientes.insert(*id, novo);
            ap.resumo.ambientes += 1;
        }

        for (id, comodo) in &self.comodos {
            let novo = escolher(tx, reimportar, *id, Some(&comodo.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut c = comodo.clone();
            c.nivel = mapas.niveis.get(&c.nivel).copied().unwrap_or(c.nivel);
            c.ambiente = c
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(atual) = &atual {
                preservar_comodo(&mut c, atual);
            }
            if let Some(altura) = alturas.caber(tx.projeto(), Some(*id), novo, &mut c) {
                ap.avisar_altura_mantida(&c.nome, &altura);
            }
            let malha = tx.obter(Id::<ObjetoMalha>::de_uuid(novo.uuid()));
            let sala = malha.and_then(|m| ap.ambiente_da_pessoa(m));
            ap.gravar(tx, *id, novo, c, atual, |c, _| {
                c.ambiente = sala.or(c.ambiente);
            })?;
            mapas.comodos.insert(*id, novo);
            ap.resumo.comodos += 1;
        }
        // O cômodo que o arquivo não traz também segue o pavimento, que pode ter baixado.
        let trazidos: HashSet<Id<Comodo>> = mapas.comodos.values().copied().collect();
        let so_do_projeto: Vec<(Id<Comodo>, Comodo)> = tx
            .projeto()
            .comodos()
            .iter()
            .filter(|(id, _)| alturas.tem_o_que_caber(*id) && !trazidos.contains(id))
            .map(|(id, c)| (id, c.clone()))
            .collect();
        for (id, mut c) in so_do_projeto {
            if let Some(altura) = alturas.caber(tx.projeto(), None, id, &mut c) {
                ap.avisar_altura_mantida(&c.nome, &altura);
                ap.mudar_o_da_pessoa(tx, id, TipoObjeto::Comodo, |atual: &mut Comodo| *atual = c)?;
            }
        }

        // As paredes do projeto como eram, e as que o arquivo escreveu ao contrário (a dele e a mesma virada): é
        // delas que sai o sentido das portas.
        let mut antes: HashMap<Id<Parede>, Parede> = HashMap::new();
        let mut viradas: HashMap<Id<Parede>, (Parede, Parede)> = HashMap::new();
        for (id, parede) in &self.paredes {
            let novo = escolher(tx, reimportar, *id, None, ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut p = parede.clone();
            p.ambiente = mapas
                .ambientes
                .get(&p.ambiente)
                .copied()
                .unwrap_or(p.ambiente);
            p.nivel = p.nivel.map(|n| mapas.niveis.get(&n).copied().unwrap_or(n));
            if let Some(atual) = &atual {
                if invertidas(&p, atual) {
                    let mut virada = virar(&p);
                    assentar(&mut virada, atual);
                    viradas.insert(novo, (p, virada.clone()));
                    p = virada;
                }
                preservar_parede(&mut p, atual);
                preservar_nivel_da_parede(&mut p, atual, depois.efetivo(atual.ambiente));
                if self.paredes_sem_fase.contains(id) {
                    p.fase = atual.fase;
                }
                // A medida é outra: o que a pessoa conferiu não vale mais.
                if mudou(&p, atual) {
                    ap.marcador.acrescentar_suspeitas(tx, *id, &mut p.etiquetas);
                }
                antes.insert(novo, atual.clone());
            }
            let malha = tx.obter(Id::<ObjetoMalha>::de_uuid(novo.uuid()));
            let sala = malha.and_then(|m| ap.ambiente_da_pessoa(m));
            ap.gravar(tx, *id, novo, p, atual, |p, _| {
                p.ambiente = sala.unwrap_or(p.ambiente);
            })?;
            mapas.paredes.insert(*id, novo);
            ap.resumo.paredes += 1;
        }

        let mut do_arquivo: HashSet<Id<Abertura>> = HashSet::with_capacity(self.aberturas.len());
        for (id, abertura) in &self.aberturas {
            let novo = escolher(tx, reimportar, *id, None, ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut a: Abertura = abertura.clone();
            a.parede = mapas.paredes.get(&a.parede).copied().unwrap_or(a.parede);
            if let Some((de, para)) = viradas.get(&a.parede) {
                virar_abertura(&mut a, de, para);
                if let Some(atual) = &atual {
                    assentar_abertura(&mut a, atual);
                }
            }
            if let Some(atual) = &atual {
                let mut atual = atual.clone();
                // O sentido que fica é o do projeto, dado na parede de antes.
                let de = antes.get(&atual.parede).or(tx.obter(atual.parede));
                if let (Some(de), Some(para)) = (de, tx.obter(a.parede)) {
                    atual.sentido = atual.sentido.map(|s| converter_sentido(s, de, para));
                }
                preservar_abertura(&mut a, &atual);
                if self.aberturas_sem_fase.contains(id) {
                    a.fase = atual.fase;
                }
            }
            ap.gravar(tx, *id, novo, a, atual, |_, _| {})?;
            do_arquivo.insert(novo);
            ap.resumo.aberturas += 1;
        }
        // A porta que a pessoa pôs na parede e o arquivo não traz também segue a face de referência, e a tomada (que
        // ele nunca traz) também. A posição das duas não se converte: a parede fica no sentido do projeto, e elas
        // continuam contando da mesma ponta (se ela andou, andam junto, como na parede que não inverteu).
        let trocadas: HashMap<Id<Parede>, Parede> = antes
            .into_iter()
            .filter(|(id, de)| {
                tx.obter(*id)
                    .is_some_and(|para| referencia_trocou_de_face(de, para))
            })
            .collect();
        if !trocadas.is_empty() {
            let da_pessoa: Vec<(Id<Abertura>, Abertura)> = tx
                .projeto()
                .aberturas()
                .iter()
                .filter(|(id, a)| trocadas.contains_key(&a.parede) && !do_arquivo.contains(id))
                .map(|(id, a)| (id, a.clone()))
                .collect();
            for (id, a) in da_pessoa {
                let (Some(sentido), Some(para)) = (a.sentido, tx.obter(a.parede)) else {
                    continue;
                };
                let convertido = converter_sentido(sentido, &trocadas[&a.parede], para);
                ap.mudar_o_da_pessoa(tx, id, TipoObjeto::Abertura, |a: &mut Abertura| {
                    a.sentido = Some(convertido);
                })?;
            }
            let na_parede_trocada = |p: &Ponto| matches!(p.apoio, ApoioDoPonto::Parede { parede, .. } if trocadas.contains_key(&parede));
            let pontos: Vec<Id<Ponto>> = tx
                .projeto()
                .pontos()
                .iter()
                .filter(|(_, p)| na_parede_trocada(p))
                .map(|(id, _)| id)
                .collect();
            for id in pontos {
                ap.mudar_o_da_pessoa(tx, id, TipoObjeto::Ponto, |p: &mut Ponto| {
                    if let ApoioDoPonto::Parede {
                        lado_referencia, ..
                    } = &mut p.apoio
                    {
                        *lado_referencia = !*lado_referencia;
                    }
                })?;
            }
        }

        for (id, mat) in &self.materiais {
            if tx.obter(*id).is_some() {
                mapas.materiais.insert(*id, *id);
                continue;
            }
            // Casa só com material do mesmo tipo (`Outro`, o do piso e do forro): um material de chapa ou
            // fita do projeto com o mesmo nome não é o do arquivo.
            let existente = tx
                .projeto()
                .materiais()
                .iter()
                .find(|(_, outro)| {
                    matches!(outro.tipo, TipoMaterial::Outro)
                        && outro.nome.eq_ignore_ascii_case(&mat.nome)
                })
                .map(|(m_id, _)| m_id);
            let destino = match existente {
                Some(m_id) => m_id,
                None => {
                    tx.inserir_com_id(*id, mat.clone())?;
                    ap.resumo.materiais += 1;
                    *id
                }
            };
            mapas.materiais.insert(*id, destino);
        }

        for (id, piso) in &self.pisos {
            let novo = escolher(tx, reimportar, *id, None, ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut p: Piso = piso.clone();
            p.comodo = mapas.comodos.get(&p.comodo).copied().unwrap_or(p.comodo);
            p.material = p
                .material
                .map(|m| mapas.materiais.get(&m).copied().unwrap_or(m));
            if let Some(atual) = &atual {
                let reserva = self
                    .acabamentos_de_reserva
                    .get(&id.uuid())
                    .map(String::as_str);
                let avisos = preservar_piso(&mut p, atual, reserva);
                let comodo = tx.projeto().obter(p.comodo).map(|c| c.nome.clone());
                ap.avisar_revestimento(comodo.as_deref(), avisos);
                if self.pisos_sem_fase.contains(id) {
                    p.fase = atual.fase;
                }
            }
            ap.gravar(tx, *id, novo, p, atual, |_, _| {})?;
            ap.resumo.pisos += 1;
        }

        for (id, forro) in &self.forros {
            let novo = escolher(tx, reimportar, *id, None, ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut f: Forro = forro.clone();
            f.comodo = mapas.comodos.get(&f.comodo).copied().unwrap_or(f.comodo);
            f.material = f
                .material
                .map(|m| mapas.materiais.get(&m).copied().unwrap_or(m));
            if let Some(atual) = &atual {
                let reserva = self
                    .acabamentos_de_reserva
                    .get(&id.uuid())
                    .map(String::as_str);
                let pe_direito = tx.projeto().pe_direito_efetivo(f.comodo);
                let avisos = preservar_forro(&mut f, atual, reserva, pe_direito);
                let comodo = tx.projeto().obter(f.comodo).map(|c| c.nome.clone());
                ap.avisar_revestimento(comodo.as_deref(), avisos);
                if self.forros_sem_fase.contains(id) {
                    f.fase = atual.fase;
                }
            }
            ap.gravar(tx, *id, novo, f, atual, |_, _| {})?;
            ap.resumo.forros += 1;
        }

        for (id, pilar) in &self.pilares {
            let novo = escolher(tx, reimportar, *id, Some(&pilar.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut pl: Pilar = pilar.clone();
            pl.nivel = mapas.niveis.get(&pl.nivel).copied().unwrap_or(pl.nivel);
            pl.ambiente = pl
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(atual) = &atual {
                preservar_pilar(&mut pl, atual);
                if self.pilares_sem_fase.contains(id) {
                    pl.fase = atual.fase;
                }
            }
            ap.gravar(tx, *id, novo, pl, atual, |pl, malha| {
                pl.nome = malha.nome.clone();
                pl.ambiente = Some(malha.ambiente);
            })?;
            ap.resumo.pilares += 1;
        }

        for (id, viga) in &self.vigas {
            let novo = escolher(tx, reimportar, *id, Some(&viga.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut v: Viga = viga.clone();
            v.nivel = mapas.niveis.get(&v.nivel).copied().unwrap_or(v.nivel);
            v.ambiente = v
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(atual) = &atual {
                preservar_viga(&mut v, atual);
                if self.vigas_sem_fase.contains(id) {
                    v.fase = atual.fase;
                }
            }
            ap.gravar(tx, *id, novo, v, atual, |v, malha| {
                v.nome = malha.nome.clone();
                v.ambiente = Some(malha.ambiente);
            })?;
            ap.resumo.vigas += 1;
        }

        for (id, laje) in &self.lajes {
            let novo = escolher(tx, reimportar, *id, Some(&laje.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let mut l: Laje = laje.clone();
            l.nivel = mapas.niveis.get(&l.nivel).copied().unwrap_or(l.nivel);
            l.ambiente = l
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(atual) = &atual {
                preservar_laje(&mut l, atual);
                if self.lajes_sem_fase.contains(id) {
                    l.fase = atual.fase;
                }
            }
            ap.gravar(tx, *id, novo, l, atual, |l, malha| {
                l.nome = malha.nome.clone();
                l.ambiente = Some(malha.ambiente);
            })?;
            ap.resumo.lajes += 1;
        }

        // Referências: um Recurso por conteúdo. Por .glb distinto (a chave é o endereço compartilhado
        // do `Arc`) chama-se o registrador; se o projeto já tem um Recurso com o mesmo hash (outra
        // aplicação, ou outro .glb de igual conteúdo), ele é reaproveitado e nada entra de novo. Assim
        // a segunda aplicação no mesmo projeto não repete o recurso (`RecursoRepetido`).
        let mut recursos: HashMap<*const u8, Id<Recurso>> = HashMap::new();
        let mut do_projeto: HashMap<String, Id<Recurso>> = HashMap::new();
        for (id, r) in tx.projeto().recursos().iter() {
            do_projeto.entry(r.hash.clone()).or_insert(id);
        }
        for r in &self.referencias {
            // R2: a laje de uma cobertura ou escada que o projeto já tem não entra de novo (a ida e volta
            // do Axiordos); o objeto nativo é o que vale.
            if r.agregador_nativo
                .is_some_and(|a| agregador_no_projeto(tx.projeto(), a))
            {
                ap.resumo.avisos.push(AvisoIfc {
                    codigo: "IR027",
                    global_id: Some(r.global_id.clone()),
                    nome: Some(r.nome.clone()),
                    texto: "laje de cobertura ou de patamar: a cobertura ou a escada de que ela é parte já está no projeto; a malha não entra de novo".into(),
                });
                continue;
            }
            // R5: o elemento é nativo no projeto (importação anterior). A malha com o mesmo Id seria uma
            // segunda cópia dele; fica o nativo, e a prévia conta isso como conflito.
            if reimportar && nativo_no_projeto(tx.projeto(), r.id.uuid()) {
                ap.manter_o_nativo(tx, r)?;
                continue;
            }
            let chave = r.glb.as_ptr();
            let recurso = match recursos.get(&chave) {
                Some(id) => *id,
                None => {
                    let registrado = registrar(&r.glb, &format!("{}.glb", r.nome))
                        .map_err(ErroAplicacao::Registro)?;
                    let id = match do_projeto.get(&registrado.hash) {
                        Some(id) => *id,
                        None => {
                            ap.resumo.recursos += 1;
                            let hash = registrado.hash.clone();
                            let id = tx.inserir(registrado);
                            do_projeto.insert(hash, id);
                            id
                        }
                    };
                    recursos.insert(chave, id);
                    id
                }
            };
            let novo = escolher(tx, reimportar, r.id, Some(&r.nome), ap.resumo);
            let atual = tx.obter(novo).cloned();
            let ambiente = mapas
                .ambientes
                .get(&r.ambiente)
                .copied()
                .unwrap_or(r.ambiente);
            // A posição do arquivo é a cota do mundo. Sai relativa ao piso do ambiente que a malha vai
            // ter (o do projeto, se a reimportação já tem a malha: `preservar_malha`), com os níveis já
            // inseridos no projeto. Assim, a altura na obra não depende de qual nível o projeto tem
            // (I-2).
            let ambiente_final = atual.as_ref().map_or(ambiente, |a| a.ambiente);
            let mut posicao = r.posicao;
            posicao.translacao[2] -= tx.projeto().cota_do_ambiente(ambiente_final);
            let mut malha = ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso,
                nome: r.nome.clone(),
                posicao,
                dicas: None,
                etiquetas: Vec::new(),
                partes_ocultas: Vec::new(),
                mm_por_unidade: None,
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            };
            if let Some(atual) = &atual {
                preservar_malha(&mut malha, atual);
                if atual.recurso != recurso {
                    ap.soltos.push(atual.recurso);
                }
                ap.soltos.extend(atual.recurso_original);
            }
            ap.gravar(tx, r.id, novo, malha, atual, |_, _| {})?;
            ap.resumo.referencias += 1;
        }

        ap.remover_soltos(tx)?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::nome_gerado;

    #[test]
    fn nome_gerado_e_so_o_que_a_conversao_da() {
        for nome in [
            "Sala (IfcSpace)",
            " (IfcWall)",
            "IfcSlab sem nome",
            "A (B) (IfcDoor)",
        ] {
            assert!(nome_gerado(nome), "{nome}");
        }
        for nome in [
            "",
            "Sala",
            "Sala (nova)",
            "Sala (Ifc)",
            "Quarto sem nome",
            "Sala (IfcSpace) nova",
            "(IfcSpace)",
        ] {
            assert!(!nome_gerado(nome), "{nome}");
        }
    }
}
