//! Reimportação de um IFC sobre um projeto que já o tem: a comparação por GlobalId (prévia) e os
//! campos que são do projeto e não voltam do arquivo (ver `docs/leitor-ifc-conversao.md`,
//! "Reimportação").
//!
//! O Id de cada objeto é o UUID do GlobalId, então a chave da comparação é o próprio Id. Para cada
//! objeto que a conversão produz: se o projeto não tem o Id, ele **entra**; se tem, os campos do
//! projeto são copiados para o objeto novo (`preservar_*`) e, se o resultado é igual ao que está no
//! projeto, ele **fica como está**; se é diferente, ele **muda** (é trocado no lugar na aplicação).
//!
//! Não há "saiu": o que estava no projeto e não está no arquivo novo continua lá. Não dá para
//! distinguir um objeto que veio do IFC de um desenhado pela pessoa sem guardar a origem no
//! arquivo, e essa mudança de formato ainda não foi aprovada.

use std::collections::{BTreeMap, HashMap, HashSet};

use modelo::{
    Abertura, Ambiente, Cobertura, Comodo, DetalheDaEsquadria, Escada, Forro, Id, Laje, Material,
    Nivel, Objeto, ObjetoMalha, Parede, Pilar, Piso, Projeto, TipoDeFolha, Uuid, Viga,
    VistaProjeto,
};
use sha2::{Digest, Sha256};

use super::tipos::{AgregadorNativo, Conversao, ReferenciaLida};

/// Os tipos de objeto que a conversão produz, na ordem de dependência.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoObjeto {
    Nivel,
    Ambiente,
    Comodo,
    Parede,
    Abertura,
    Piso,
    Forro,
    Pilar,
    Viga,
    Laje,
    /// Malha de referência (laje, pilar, móvel de outro programa...).
    Referencia,
}

impl TipoObjeto {
    /// O nome do tipo no plural, em português, para a tela.
    pub fn nome_plural(self) -> &'static str {
        match self {
            TipoObjeto::Nivel => "níveis",
            TipoObjeto::Ambiente => "ambientes",
            TipoObjeto::Comodo => "cômodos",
            TipoObjeto::Parede => "paredes",
            TipoObjeto::Abertura => "portas, janelas e vãos",
            TipoObjeto::Piso => "pisos",
            TipoObjeto::Forro => "forros",
            TipoObjeto::Pilar => "pilares",
            TipoObjeto::Viga => "vigas",
            TipoObjeto::Laje => "lajes",
            TipoObjeto::Referencia => "objetos de referência",
        }
    }
}

/// O resultado da comparação de uma conversão com um projeto: quantos objetos entram, quantos
/// mudam, por tipo, e quantos ficam iguais. Não tem nada do projeto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparacao {
    /// Objetos que não existem no projeto (Id novo no arquivo), por tipo.
    pub entram: BTreeMap<TipoObjeto, usize>,
    /// Objetos que existem no projeto e mudaram, por tipo.
    pub mudam: BTreeMap<TipoObjeto, usize>,
    /// Objetos que existem no projeto e não mudaram (de todos os tipos).
    pub mantidos: usize,
    /// Conflitos: o arquivo traz como malha de referência o que o projeto tem como nativo. O projeto
    /// fica como está (a malha não entra e a geometria do arquivo não é aplicada), então isto não conta
    /// como algo a aplicar: não entra em `nada_a_aplicar`.
    pub conflitos: BTreeMap<TipoObjeto, usize>,
}

impl Comparacao {
    /// Quantos objetos entram, somando os tipos.
    pub fn total_entram(&self) -> usize {
        self.entram.values().sum()
    }

    /// Quantos objetos mudam, somando os tipos.
    pub fn total_mudam(&self) -> usize {
        self.mudam.values().sum()
    }

    /// Quantos conflitos (malha no arquivo onde o projeto tem nativo), somando os tipos.
    pub fn total_conflitos(&self) -> usize {
        self.conflitos.values().sum()
    }

    /// Não há nada a aplicar: nenhum objeto entra nem muda.
    pub fn nada_a_aplicar(&self) -> bool {
        self.total_entram() == 0 && self.total_mudam() == 0
    }

    fn registrar_entrada(&mut self, tipo: TipoObjeto) {
        *self.entram.entry(tipo).or_default() += 1;
    }

    fn registrar_mudanca(&mut self, tipo: TipoObjeto) {
        *self.mudam.entry(tipo).or_default() += 1;
    }

    fn registrar_conflito(&mut self, tipo: TipoObjeto) {
        *self.conflitos.entry(tipo).or_default() += 1;
    }
}

/// Campos do projeto que a reimportação não troca: a etiqueta é da pessoa, e o código e a ordem
/// são numeração do projeto. Para os que o arquivo traz (nome, geometria, nível), vale o arquivo.
pub(crate) fn preservar_nivel(novo: &mut Nivel, atual: &Nivel) {
    novo.etiquetas = atual.etiquetas.clone();
    novo.ordem = atual.ordem;
}

/// O nome, o código, a ordem, as etiquetas e o pé-direito do ambiente são do projeto depois da
/// importação: a pessoa pode ter renomeado, reordenado ou editado o pé-direito. Se o arquivo traz
/// outro pé-direito, a aplicação avisa (IR026) e mantém o do projeto.
pub(crate) fn preservar_ambiente(novo: &mut Ambiente, atual: &Ambiente) {
    novo.nome = atual.nome.clone();
    novo.codigo = atual.codigo;
    novo.ordem = atual.ordem;
    novo.etiquetas = atual.etiquetas.clone();
    novo.pe_direito = atual.pe_direito;
}

/// Projeto antigo grava a parede sem nível: ela vale o nível do ambiente (ou o mais baixo, se o
/// ambiente não tem nível). Se o arquivo põe a parede justamente nesse nível, ela segue sem nível,
/// como no projeto: não é mudança. `efetivo` é o nível que a parede tem depois da reimportação (ver
/// [`NiveisDepois::efetivo`]), o mesmo na prévia e na aplicação.
pub(crate) fn preservar_nivel_da_parede(
    novo: &mut Parede,
    atual: &Parede,
    efetivo: Option<Id<Nivel>>,
) {
    if atual.nivel.is_none() && novo.nivel == efetivo {
        novo.nivel = None;
    }
}

/// Os níveis que valem depois da reimportação, contados antes dela e pelo que o arquivo traz: o nível
/// mais baixo do projeto (os níveis do arquivo, com a ordem e as etiquetas do projeto, somados aos
/// que o projeto não tem) e o nível de cada ambiente (o do arquivo, quando ele traz o ambiente; senão
/// o do projeto). A prévia (`comparar`) e a aplicação usam esta mesma conta: antes, uma usava o nível
/// mais baixo de antes da importação e a outra o de depois, e um subsolo no arquivo as separava.
pub(super) struct NiveisDepois {
    mais_baixo: Option<Id<Nivel>>,
    ambientes: HashMap<Id<Ambiente>, Option<Id<Nivel>>>,
    /// Elevação (mm) de cada nível que o projeto terá depois da importação.
    elevacoes: HashMap<Id<Nivel>, f64>,
}

impl NiveisDepois {
    /// Conta sobre o projeto antes da importação. Quem aplica chama antes de inserir qualquer objeto.
    pub(super) fn calcular(conversao: &Conversao, projeto: VistaProjeto<'_>) -> Self {
        let mut niveis: Vec<(Id<Nivel>, Nivel)> = Vec::new();
        for (id, atual) in projeto.niveis().iter() {
            match conversao.niveis.iter().find(|(f, _)| *f == id) {
                Some((_, do_arquivo)) => {
                    let mut n = do_arquivo.clone();
                    preservar_nivel(&mut n, atual);
                    niveis.push((id, n));
                }
                None => niveis.push((id, atual.clone())),
            }
        }
        for (id, do_arquivo) in &conversao.niveis {
            if projeto.obter(*id).is_none() {
                niveis.push((*id, do_arquivo.clone()));
            }
        }
        let mais_baixo = niveis
            .iter()
            .min_by(|(_, a), (_, b)| {
                a.elevacao
                    .total_cmp(&b.elevacao)
                    .then(a.ordem.cmp(&b.ordem))
            })
            .map(|(id, _)| *id);
        let mut ambientes: HashMap<Id<Ambiente>, Option<Id<Nivel>>> = projeto
            .ambientes()
            .iter()
            .map(|(id, a)| (id, a.nivel))
            .collect();
        for (id, a) in &conversao.ambientes {
            ambientes.insert(*id, a.nivel);
        }
        let elevacoes = niveis.iter().map(|(id, n)| (*id, n.elevacao)).collect();
        Self {
            mais_baixo,
            ambientes,
            elevacoes,
        }
    }

    /// O nível efetivo de uma parede do projeto que não tem nível, no ambiente dado (o ambiente que ela
    /// tem depois da reimportação, que é o do projeto).
    pub(super) fn efetivo(&self, ambiente: Id<Ambiente>) -> Option<Id<Nivel>> {
        self.ambientes
            .get(&ambiente)
            .copied()
            .flatten()
            .or(self.mais_baixo)
    }

    /// A cota do piso do ambiente depois da importação, em mm: a do nível efetivo dele, ou zero se não
    /// há nível. É a conta de `VistaProjeto::cota_do_ambiente` sobre o projeto já com os níveis
    /// inseridos, usada na aplicação e na prévia para pôr a referência relativa ao piso.
    pub(super) fn cota(&self, ambiente: Id<Ambiente>) -> f64 {
        self.efetivo(ambiente)
            .and_then(|n| self.elevacoes.get(&n).copied())
            .unwrap_or(0.0)
    }
}

/// O cômodo pode ter sido reagrupado pela pessoa em outro ambiente: o ambiente é o do projeto. As
/// medidas travadas (conferidas na obra) são da pessoa: o arquivo não as traz, então ficam as do
/// projeto, mesmo que o contorno do arquivo tenha mudado.
pub(crate) fn preservar_comodo(novo: &mut Comodo, atual: &Comodo) {
    novo.ambiente = atual.ambiente;
    novo.etiquetas = atual.etiquetas.clone();
    novo.medidas_travadas = atual.medidas_travadas.clone();
}

/// Como o cômodo: a parede pode ter sido levada para outro ambiente.
pub(crate) fn preservar_parede(novo: &mut Parede, atual: &Parede) {
    novo.ambiente = atual.ambiente;
    novo.etiquetas = atual.etiquetas.clone();
}

/// O sentido de abertura (dobradiça e lado): o que a pessoa definiu no projeto fica; se o projeto
/// ainda não tinha sentido e o IFC trouxe um, entra o do arquivo.
pub(crate) fn preservar_abertura(novo: &mut Abertura, atual: &Abertura) {
    if atual.sentido.is_some() || novo.sentido.is_none() {
        novo.sentido = atual.sentido;
    }
    novo.etiquetas = atual.etiquetas.clone();
    // O detalhe: a folha e o número de folhas vêm do arquivo; o material, o acabamento e o código são
    // da pessoa e ficam se já existem no projeto.
    novo.detalhe = match (novo.detalhe.take(), &atual.detalhe) {
        (Some(do_arquivo), Some(do_projeto)) => Some(DetalheDaEsquadria {
            material: do_projeto.material,
            acabamento: do_projeto.acabamento.clone(),
            codigo: do_projeto.codigo.clone(),
            ..do_arquivo
        }),
        (Some(do_arquivo), None) => Some(do_arquivo),
        // S7: o arquivo não traz detalhe, mas tem dobradiça (porta de giro simples): a folha é de giro,
        // uma, e o que é da pessoa fica. Sem dobradiça no arquivo, o detalhe do projeto fica como está.
        (None, Some(do_projeto)) if novo.sentido.is_some() => Some(DetalheDaEsquadria {
            folha: TipoDeFolha::Giro,
            folhas: 1,
            ..do_projeto.clone()
        }),
        (None, do_projeto) => do_projeto.clone(),
    };
}

/// O material do piso e do forro pode ter sido escolhido no programa: se já houver no projeto,
/// fica o do projeto; se não houver e o IFC trouxe um, entra o do arquivo.
pub(crate) fn preservar_piso(novo: &mut Piso, atual: &Piso) {
    if atual.material.is_some() || novo.material.is_none() {
        novo.material = atual.material;
    }
    novo.etiquetas = atual.etiquetas.clone();
}

pub(crate) fn preservar_forro(novo: &mut Forro, atual: &Forro) {
    if atual.material.is_some() || novo.material.is_none() {
        novo.material = atual.material;
    }
    novo.etiquetas = atual.etiquetas.clone();
}

pub(crate) fn preservar_pilar(novo: &mut Pilar, atual: &Pilar) {
    novo.nome = atual.nome.clone();
    novo.ambiente = atual.ambiente;
    novo.material = atual.material;
    novo.etiquetas = atual.etiquetas.clone();
}

pub(crate) fn preservar_viga(novo: &mut Viga, atual: &Viga) {
    novo.nome = atual.nome.clone();
    novo.ambiente = atual.ambiente;
    novo.material = atual.material;
    novo.etiquetas = atual.etiquetas.clone();
}

pub(crate) fn preservar_laje(novo: &mut Laje, atual: &Laje) {
    novo.nome = atual.nome.clone();
    novo.ambiente = atual.ambiente;
    novo.material = atual.material;
    novo.etiquetas = atual.etiquetas.clone();
}

/// A malha de referência: o ambiente, as dicas de chapa e as partes ocultas são da pessoa; a
/// posição e o nome vêm do arquivo. O recurso (.glb) é trocado só quando o conteúdo muda (ver
/// `Conversao::comparar`).
pub(crate) fn preservar_malha(novo: &mut ObjetoMalha, atual: &ObjetoMalha) {
    novo.ambiente = atual.ambiente;
    novo.dicas = atual.dicas.clone();
    novo.etiquetas = atual.etiquetas.clone();
    novo.partes_ocultas = atual.partes_ocultas.clone();
    novo.mm_por_unidade = atual.mm_por_unidade;
    novo.impressoes_das_partes = atual.impressoes_das_partes.clone();
}

/// Um pilar, viga ou laje com o Id de um objeto de malha do projeto (importação antiga do mesmo
/// elemento) muda: a malha sai e o nativo entra no lugar (ver `aplicar::trocar_malha_por_nativo`).
fn substitui_malha<T: Objeto>(projeto: &Projeto, id: Id<T>) -> bool {
    projeto
        .obter(Id::<ObjetoMalha>::de_uuid(id.uuid()))
        .is_some()
        && projeto.obter(id).is_none()
}

/// R2 (ida e volta do Axiordos): a cobertura (ou a escada) de que a laje de cobertura (ou de patamar)
/// é parte já está no projeto, com o Id que o arquivo traz no GlobalId do agregador. Então a malha da
/// laje não entra de novo, na aplicação nem na prévia.
pub(super) fn agregador_no_projeto(projeto: VistaProjeto<'_>, agregador: AgregadorNativo) -> bool {
    match agregador {
        AgregadorNativo::Cobertura(uuid) => projeto.obter(Id::<Cobertura>::de_uuid(uuid)).is_some(),
        AgregadorNativo::Escada(uuid) => projeto.obter(Id::<Escada>::de_uuid(uuid)).is_some(),
    }
}

/// R5 (I1 ao contrário): o elemento do arquivo que o projeto já tem como nativo (parede, abertura,
/// pilar, viga, laje, cobertura, escada, cômodo, piso ou forro com o mesmo UUID) não entra como malha
/// de referência. A malha teria o mesmo Id e o objeto apareceria duas vezes no 3D e na exportação. Fica
/// o nativo (ver IR028). A lista cobre todo tipo que o exportador grava com corpo: sem um deles, a ida e
/// volta do próprio Axiordos duplicava a escada e a rampa (S5).
pub(super) fn nativo_no_projeto(projeto: VistaProjeto<'_>, uuid: Uuid) -> bool {
    projeto.obter(Id::<Parede>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Abertura>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Pilar>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Viga>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Laje>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Cobertura>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Escada>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Comodo>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Piso>::de_uuid(uuid)).is_some()
        || projeto.obter(Id::<Forro>::de_uuid(uuid)).is_some()
}

/// SHA-256 do conteúdo, em hexadecimal minúsculo: o mesmo `hash` que o pacote `arquivo` grava nos
/// recursos.
fn hash_do_conteudo(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut texto = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        texto.push(DIGITOS[(b >> 4) as usize] as char);
        texto.push(DIGITOS[(b & 0x0f) as usize] as char);
    }
    texto
}

/// Situa um objeto que não é malha: entra, muda ou fica igual (depois de preservar os campos do
/// projeto).
fn situar<T: Objeto>(
    projeto: &Projeto,
    id: Id<T>,
    mut valor: T,
    preservar: impl FnOnce(&mut T, &T),
    tipo: TipoObjeto,
    comparacao: &mut Comparacao,
) {
    match projeto.obter(id) {
        None => comparacao.registrar_entrada(tipo),
        Some(atual) => {
            preservar(&mut valor, atual);
            if valor == *atual {
                comparacao.mantidos += 1;
            } else {
                comparacao.registrar_mudanca(tipo);
            }
        }
    }
}

/// Situa uma malha de referência. Compara o objeto (sem o recurso) e o conteúdo do .glb com o
/// hash do recurso que o projeto já tem.
fn situar_malha(
    projeto: &Projeto,
    referencia: &ReferenciaLida,
    depois: &NiveisDepois,
    comparacao: &mut Comparacao,
) {
    let tipo = TipoObjeto::Referencia;
    let Some(atual) = projeto.obter(referencia.id) else {
        comparacao.registrar_entrada(tipo);
        return;
    };
    // A malha fica no ambiente do projeto (`preservar_malha`), e a posição sai relativa ao piso dele
    // (ver `Conversao::aplicar_com`, que faz a mesma conta).
    let mut posicao = referencia.posicao;
    posicao.translacao[2] -= depois.cota(atual.ambiente);
    let mut esperado = ObjetoMalha {
        credito: None,
        parametrico: None,
        ambiente: referencia.ambiente,
        recurso: atual.recurso,
        nome: referencia.nome.clone(),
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
        laudo: None,
    };
    preservar_malha(&mut esperado, atual);
    let conteudo_mudou = projeto
        .obter(atual.recurso)
        .is_none_or(|recurso| recurso.hash != hash_do_conteudo(&referencia.glb));
    if esperado == *atual && !conteudo_mudou {
        comparacao.mantidos += 1;
    } else {
        comparacao.registrar_mudanca(tipo);
    }
}

impl Conversao {
    /// Compara esta conversão com o projeto, pelo Id (GlobalId): o que entra, o que muda e o que
    /// fica igual. Não muda o projeto. É a prévia da reimportação; a aplicação é
    /// [`Conversao::aplicar_reimportacao`].
    pub fn comparar(&self, projeto: &Projeto) -> Comparacao {
        let mut c = Comparacao::default();
        for (id, nivel) in &self.niveis {
            situar(
                projeto,
                *id,
                nivel.clone(),
                preservar_nivel,
                TipoObjeto::Nivel,
                &mut c,
            );
        }
        for (id, ambiente) in &self.ambientes {
            situar(
                projeto,
                *id,
                ambiente.clone(),
                preservar_ambiente,
                TipoObjeto::Ambiente,
                &mut c,
            );
        }
        for (id, comodo) in &self.comodos {
            situar(
                projeto,
                *id,
                comodo.clone(),
                preservar_comodo,
                TipoObjeto::Comodo,
                &mut c,
            );
        }
        let depois = NiveisDepois::calcular(self, projeto.vista());
        for (id, parede) in &self.paredes {
            situar(
                projeto,
                *id,
                parede.clone(),
                |novo, atual| {
                    preservar_parede(novo, atual);
                    preservar_nivel_da_parede(novo, atual, depois.efetivo(atual.ambiente));
                    if self.paredes_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Parede,
                &mut c,
            );
        }
        for (id, abertura) in &self.aberturas {
            situar(
                projeto,
                *id,
                abertura.clone(),
                |novo, atual| {
                    preservar_abertura(novo, atual);
                    if self.aberturas_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Abertura,
                &mut c,
            );
        }
        for (id, piso) in &self.pisos {
            situar(
                projeto,
                *id,
                piso.clone(),
                |novo, atual| {
                    preservar_piso(novo, atual);
                    if self.pisos_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Piso,
                &mut c,
            );
        }
        for (id, forro) in &self.forros {
            situar(
                projeto,
                *id,
                forro.clone(),
                |novo, atual| {
                    preservar_forro(novo, atual);
                    if self.forros_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Forro,
                &mut c,
            );
        }
        for (id, pilar) in &self.pilares {
            if substitui_malha(projeto, *id) {
                c.registrar_mudanca(TipoObjeto::Pilar);
                continue;
            }
            situar(
                projeto,
                *id,
                pilar.clone(),
                |novo, atual| {
                    preservar_pilar(novo, atual);
                    if self.pilares_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Pilar,
                &mut c,
            );
        }
        for (id, viga) in &self.vigas {
            if substitui_malha(projeto, *id) {
                c.registrar_mudanca(TipoObjeto::Viga);
                continue;
            }
            situar(
                projeto,
                *id,
                viga.clone(),
                |novo, atual| {
                    preservar_viga(novo, atual);
                    if self.vigas_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Viga,
                &mut c,
            );
        }
        for (id, laje) in &self.lajes {
            if substitui_malha(projeto, *id) {
                c.registrar_mudanca(TipoObjeto::Laje);
                continue;
            }
            situar(
                projeto,
                *id,
                laje.clone(),
                |novo, atual| {
                    preservar_laje(novo, atual);
                    if self.lajes_sem_fase.contains(id) {
                        novo.fase = atual.fase;
                    }
                },
                TipoObjeto::Laje,
                &mut c,
            );
        }
        for referencia in &self.referencias {
            if referencia
                .agregador_nativo
                .is_some_and(|a| agregador_no_projeto(projeto.vista(), a))
            {
                continue;
            }
            // R5: o nativo fica; a malha não entra e a geometria do arquivo não é aplicada. Conta como
            // conflito, não como mudança: aplicar não muda nada, e a prévia converge.
            if nativo_no_projeto(projeto.vista(), referencia.id.uuid()) {
                c.registrar_conflito(TipoObjeto::Referencia);
                continue;
            }
            situar_malha(projeto, referencia, &depois, &mut c);
        }
        c
    }

    /// A conversão só com os níveis escolhidos (os Ids de `niveis`). Um ambiente sem nível fica. Um
    /// cômodo, parede, abertura, piso, forro ou referência fica se o que o contém também fica. O
    /// relatório e os avisos continuam os do arquivo inteiro.
    pub fn so_niveis(&self, niveis: &[Id<Nivel>]) -> Conversao {
        let mut c = self.clone();
        c.niveis.retain(|(id, _)| niveis.contains(id));
        c.ambientes
            .retain(|(_, a)| a.nivel.is_none_or(|n| niveis.contains(&n)));
        let ambientes: HashSet<Id<Ambiente>> = c.ambientes.iter().map(|(id, _)| *id).collect();
        c.comodos.retain(|(_, k)| niveis.contains(&k.nivel));
        let comodos: HashSet<Id<Comodo>> = c.comodos.iter().map(|(id, _)| *id).collect();
        c.paredes.retain(|(_, p)| {
            ambientes.contains(&p.ambiente) && p.nivel.is_none_or(|n| niveis.contains(&n))
        });
        let paredes: HashSet<Id<Parede>> = c.paredes.iter().map(|(id, _)| *id).collect();
        c.aberturas.retain(|(_, a)| paredes.contains(&a.parede));
        let aberturas: HashSet<Id<Abertura>> = c.aberturas.iter().map(|(id, _)| *id).collect();
        c.pisos.retain(|(_, p)| comodos.contains(&p.comodo));
        let pisos: HashSet<Id<Piso>> = c.pisos.iter().map(|(id, _)| *id).collect();
        c.forros.retain(|(_, f)| comodos.contains(&f.comodo));
        let forros: HashSet<Id<Forro>> = c.forros.iter().map(|(id, _)| *id).collect();
        c.pilares.retain(|(_, p)| niveis.contains(&p.nivel));
        let pilares: HashSet<Id<Pilar>> = c.pilares.iter().map(|(id, _)| *id).collect();
        c.vigas.retain(|(_, v)| niveis.contains(&v.nivel));
        let vigas: HashSet<Id<Viga>> = c.vigas.iter().map(|(id, _)| *id).collect();
        c.lajes.retain(|(_, l)| niveis.contains(&l.nivel));
        let lajes: HashSet<Id<Laje>> = c.lajes.iter().map(|(id, _)| *id).collect();
        // Material que nenhum objeto que sobrou usa não entra: sem isso, a reimportação parcial
        // traria materiais órfãos dos níveis deixados de fora.
        let mut usados: HashSet<Id<Material>> = HashSet::new();
        usados.extend(c.pisos.iter().filter_map(|(_, p)| p.material));
        usados.extend(c.forros.iter().filter_map(|(_, f)| f.material));
        usados.extend(c.pilares.iter().filter_map(|(_, p)| p.material));
        usados.extend(c.vigas.iter().filter_map(|(_, v)| v.material));
        usados.extend(c.lajes.iter().filter_map(|(_, l)| l.material));
        usados.extend(c.paredes.iter().flat_map(|(_, p)| {
            [p.material_face_esquerda, p.material_face_direita]
                .into_iter()
                .flatten()
        }));
        c.materiais.retain(|(id, _)| usados.contains(id));
        c.referencias.retain(|r| ambientes.contains(&r.ambiente));
        let ficaram = c.objetos_por_uuid();
        c.a_conferir.retain(|a| ficaram.contains_key(&a.objeto.id));
        c.paredes_sem_fase.retain(|id| paredes.contains(id));
        c.aberturas_sem_fase.retain(|id| aberturas.contains(id));
        c.pisos_sem_fase.retain(|id| pisos.contains(id));
        c.forros_sem_fase.retain(|id| forros.contains(id));
        c.pilares_sem_fase.retain(|id| pilares.contains(id));
        c.vigas_sem_fase.retain(|id| vigas.contains(id));
        c.lajes_sem_fase.retain(|id| lajes.contains(id));
        c
    }
}
