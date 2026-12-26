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
//!   pessoa) são preservados; ver `reimportacao::preservar_*`.
//!
//! Os .glb das referências passam por `registrar`, uma vez por conteúdo distinto (ver
//! `docs/leitor-ifc-conversao.md`, "Referências"); cada `ObjetoMalha` aponta para o `Recurso` do seu.

use std::collections::HashMap;

use modelo::{
    Abertura, Ambiente, Comodo, Etiqueta, Forro, Id, Laje, Material, MotivoAConferir, Nivel,
    Objeto, ObjetoMalha, Parede, Pilar, Piso, Recurso, TipoMaterial, Tx, Viga, VistaProjeto,
};

use super::marcas::Marcador;
use super::reimportacao::{
    NiveisDepois, agregador_no_projeto, nativo_no_projeto, preservar_abertura, preservar_ambiente,
    preservar_comodo, preservar_forro, preservar_laje, preservar_malha, preservar_nivel,
    preservar_nivel_da_parede, preservar_parede, preservar_pilar, preservar_piso, preservar_viga,
};
use super::tipos::{AvisoIfc, Conversao, ErroAplicacao, ResumoAplicacao};

/// O registrador de .glb que `Conversao::aplicar` recebe: (bytes, nome do arquivo) -> `Recurso`.
pub type Registrador<'a, E> = dyn FnMut(&[u8], &str) -> Result<Recurso, E> + 'a;

/// Um objeto de malha de referência com o mesmo Id (GlobalId) de um pilar, viga ou laje é o mesmo
/// elemento, agora nativo (a versão anterior do leitor o trazia como malha, com esse Id). A malha
/// sai e o nativo entra no lugar, com o aviso IR025: não sobram duas cópias no 3D nem na exportação.
/// Devolve a malha que saiu, para o nativo herdar o que a pessoa deu a ela (ver `herdar_da_malha`).
/// O .glb dela sai junto, se nenhuma outra malha o cita: senão ficaria sem dono até a Faxina.
fn trocar_malha_por_nativo<T: Objeto>(
    tx: &mut Tx<'_>,
    id: Id<T>,
    resumo: &mut ResumoAplicacao,
) -> Result<Option<ObjetoMalha>, modelo::Erro> {
    let malha_id = Id::<ObjetoMalha>::de_uuid(id.uuid());
    let Some(malha) = tx.obter(malha_id).cloned() else {
        return Ok(None);
    };
    tx.remover(malha_id)?;
    if !recurso_em_uso(tx.projeto(), malha.recurso) {
        tx.remover(malha.recurso)?;
    }
    resumo.avisos.push(AvisoIfc {
        codigo: "IR025",
        global_id: None,
        nome: Some(malha.nome.clone()),
        texto: "objeto de malha de referência com o mesmo GlobalId: saiu, e o objeto nativo entrou no lugar".into(),
    });
    Ok(Some(malha))
}

/// Um recurso segue em uso se um material (cor ou mapa) ou um objeto de malha o cita: como `recurso` ou
/// `recurso_original`, em malha ativa ou em quarentena. É o critério de `remover_recursos_sem_uso` do
/// editor (`sessao/aparencia.rs`). Sem ele, a troca tirava o .glb que a quarentena ou a Faxina ainda
/// usam, e a reimportação inteira era recusada.
fn recurso_em_uso(projeto: VistaProjeto<'_>, recurso: Id<Recurso>) -> bool {
    let em_material = projeto.materiais().iter().any(|(_, m)| {
        m.textura == Some(recurso)
            || m.aparencia
                .as_ref()
                .and_then(|a| a.mapas.as_ref())
                .is_some_and(|mapas| {
                    mapas.relevo == Some(recurso) || mapas.rugosidade == Some(recurso)
                })
    });
    em_material
        || projeto
            .malhas()
            .iter()
            .any(|(_, m)| m.recurso == recurso || m.recurso_original == Some(recurso))
}

/// O nativo que toma o lugar de uma malha herda o que a pessoa deu a ela: nome, etiquetas e ambiente
/// (o mesmo que `preservar_pilar` faz quando o nativo já existe no projeto). A marca "forma em caixa" só passa
/// se o nativo também `e_caixa`: ela fala da forma, e a do nativo é outra.
fn herdar_da_malha(
    projeto: VistaProjeto<'_>,
    malha: &ObjetoMalha,
    e_caixa: bool,
    nome: &mut String,
    etiquetas: &mut Vec<Id<Etiqueta>>,
    ambiente: &mut Option<Id<Ambiente>>,
) {
    *nome = malha.nome.clone();
    *etiquetas = malha.etiquetas.clone();
    if !e_caixa {
        etiquetas.retain(|e| {
            projeto
                .obter(*e)
                .is_none_or(|e| e.nome != MotivoAConferir::FormaEmCaixa.etiqueta())
        });
    }
    *ambiente = Some(malha.ambiente);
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

/// Grava `valor` no Id dado. Na aplicação comum, insere (o Id já foi escolhido livre). Na
/// reimportação, o que já existe com o mesmo conteúdo (depois de `preservar`) não é tocado, o
/// que existe e mudou é trocado no lugar, e o que não existe é inserido.
fn gravar<T: Objeto>(
    tx: &mut Tx<'_>,
    id: Id<T>,
    mut valor: T,
    reimportar: bool,
    preservar: impl FnOnce(&mut T, &T),
    resumo: &mut ResumoAplicacao,
) -> Result<(), modelo::Erro> {
    if !reimportar {
        return tx.inserir_com_id(id, valor);
    }
    let Some(atual) = tx.obter(id).cloned() else {
        return tx.inserir_com_id(id, valor);
    };
    preservar(&mut valor, &atual);
    if valor == atual {
        resumo.mantidos += 1;
        return Ok(());
    }
    tx.substituir(id, valor)?;
    resumo.atualizados += 1;
    Ok(())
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
        self.aplicar_com(tx, registrar, false)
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
        self.aplicar_com(tx, registrar, true)
    }

    fn aplicar_com<E>(
        &self,
        tx: &mut Tx<'_>,
        registrar: &mut Registrador<'_, E>,
        reimportar: bool,
    ) -> Result<ResumoAplicacao, ErroAplicacao<E>> {
        let mut resumo = ResumoAplicacao::default();
        let mut mapas = Mapas::default();
        let marcador = Marcador::novo(self);
        // Antes de qualquer inserção: a mesma conta que a prévia faz sobre o projeto de antes.
        let depois = NiveisDepois::calcular(self, tx.projeto());

        for (id, nivel) in &self.niveis {
            let novo = escolher(tx, reimportar, *id, Some(&nivel.nome), &mut resumo);
            let mut n = nivel.clone();
            n.etiquetas = marcador.etiquetas(tx, *id, novo);
            gravar(tx, novo, n, reimportar, preservar_nivel, &mut resumo)?;
            mapas.niveis.insert(*id, novo);
            resumo.niveis += 1;
        }

        for (id, ambiente) in &self.ambientes {
            let novo = escolher(tx, reimportar, *id, Some(&ambiente.nome), &mut resumo);
            if reimportar
                && let Some(atual) = tx.obter(novo)
                && atual.pe_direito != ambiente.pe_direito
            {
                resumo.avisos.push(AvisoIfc {
                    codigo: "IR026",
                    global_id: None,
                    nome: Some(ambiente.nome.clone()),
                    texto: format!(
                        "pé-direito do arquivo ({} mm) difere do projeto ({} mm): mantido o do projeto",
                        ambiente.pe_direito, atual.pe_direito
                    ),
                });
            }
            let mut a = ambiente.clone();
            a.etiquetas = marcador.etiquetas(tx, *id, novo);
            a.nivel = a.nivel.map(|n| mapas.niveis.get(&n).copied().unwrap_or(n));
            gravar(tx, novo, a, reimportar, preservar_ambiente, &mut resumo)?;
            mapas.ambientes.insert(*id, novo);
            resumo.ambientes += 1;
        }

        for (id, comodo) in &self.comodos {
            let novo = escolher(tx, reimportar, *id, Some(&comodo.nome), &mut resumo);
            let mut c = comodo.clone();
            c.etiquetas = marcador.etiquetas(tx, *id, novo);
            c.nivel = mapas.niveis.get(&c.nivel).copied().unwrap_or(c.nivel);
            c.ambiente = c
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            gravar(tx, novo, c, reimportar, preservar_comodo, &mut resumo)?;
            mapas.comodos.insert(*id, novo);
            resumo.comodos += 1;
        }

        for (id, parede) in &self.paredes {
            let novo = escolher(tx, reimportar, *id, None, &mut resumo);
            let mut p = parede.clone();
            p.etiquetas = marcador.etiquetas(tx, *id, novo);
            p.ambiente = mapas
                .ambientes
                .get(&p.ambiente)
                .copied()
                .unwrap_or(p.ambiente);
            p.nivel = p.nivel.map(|n| mapas.niveis.get(&n).copied().unwrap_or(n));
            gravar(
                tx,
                novo,
                p,
                reimportar,
                |nova, atual| {
                    preservar_parede(nova, atual);
                    preservar_nivel_da_parede(nova, atual, depois.efetivo(atual.ambiente));
                    if self.paredes_sem_fase.contains(id) {
                        nova.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            mapas.paredes.insert(*id, novo);
            resumo.paredes += 1;
        }

        for (id, abertura) in &self.aberturas {
            let novo = escolher(tx, reimportar, *id, None, &mut resumo);
            let mut a: Abertura = abertura.clone();
            a.etiquetas = marcador.etiquetas(tx, *id, novo);
            a.parede = mapas.paredes.get(&a.parede).copied().unwrap_or(a.parede);
            gravar(
                tx,
                novo,
                a,
                reimportar,
                |nova, atual| {
                    preservar_abertura(nova, atual);
                    if self.aberturas_sem_fase.contains(id) {
                        nova.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            resumo.aberturas += 1;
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
                    resumo.materiais += 1;
                    *id
                }
            };
            mapas.materiais.insert(*id, destino);
        }

        for (id, piso) in &self.pisos {
            let novo = escolher(tx, reimportar, *id, None, &mut resumo);
            let mut p: Piso = piso.clone();
            p.etiquetas = marcador.etiquetas(tx, *id, novo);
            p.comodo = mapas.comodos.get(&p.comodo).copied().unwrap_or(p.comodo);
            p.material = p
                .material
                .map(|m| mapas.materiais.get(&m).copied().unwrap_or(m));
            gravar(
                tx,
                novo,
                p,
                reimportar,
                |novo_piso, atual| {
                    preservar_piso(novo_piso, atual);
                    if self.pisos_sem_fase.contains(id) {
                        novo_piso.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            resumo.pisos += 1;
        }

        for (id, forro) in &self.forros {
            let novo = escolher(tx, reimportar, *id, None, &mut resumo);
            let mut f: Forro = forro.clone();
            f.etiquetas = marcador.etiquetas(tx, *id, novo);
            f.comodo = mapas.comodos.get(&f.comodo).copied().unwrap_or(f.comodo);
            f.material = f
                .material
                .map(|m| mapas.materiais.get(&m).copied().unwrap_or(m));
            gravar(
                tx,
                novo,
                f,
                reimportar,
                |novo_forro, atual| {
                    preservar_forro(novo_forro, atual);
                    if self.forros_sem_fase.contains(id) {
                        novo_forro.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            resumo.forros += 1;
        }

        for (id, pilar) in &self.pilares {
            let novo = escolher(tx, reimportar, *id, Some(&pilar.nome), &mut resumo);
            let troca = trocar_malha_por_nativo(tx, novo, &mut resumo)?;
            let mut pl: Pilar = pilar.clone();
            pl.nivel = mapas.niveis.get(&pl.nivel).copied().unwrap_or(pl.nivel);
            pl.ambiente = pl
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(malha) = &troca {
                herdar_da_malha(
                    tx.projeto(),
                    malha,
                    marcador.e_caixa(*id),
                    &mut pl.nome,
                    &mut pl.etiquetas,
                    &mut pl.ambiente,
                );
            } else {
                pl.etiquetas = marcador.etiquetas(tx, *id, novo);
            }
            gravar(
                tx,
                novo,
                pl,
                reimportar,
                |novo_pilar, atual| {
                    preservar_pilar(novo_pilar, atual);
                    if self.pilares_sem_fase.contains(id) {
                        novo_pilar.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            resumo.pilares += 1;
        }

        for (id, viga) in &self.vigas {
            let novo = escolher(tx, reimportar, *id, Some(&viga.nome), &mut resumo);
            let troca = trocar_malha_por_nativo(tx, novo, &mut resumo)?;
            let mut v: Viga = viga.clone();
            v.nivel = mapas.niveis.get(&v.nivel).copied().unwrap_or(v.nivel);
            v.ambiente = v
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(malha) = &troca {
                herdar_da_malha(
                    tx.projeto(),
                    malha,
                    marcador.e_caixa(*id),
                    &mut v.nome,
                    &mut v.etiquetas,
                    &mut v.ambiente,
                );
            } else {
                v.etiquetas = marcador.etiquetas(tx, *id, novo);
            }
            gravar(
                tx,
                novo,
                v,
                reimportar,
                |nova_viga, atual| {
                    preservar_viga(nova_viga, atual);
                    if self.vigas_sem_fase.contains(id) {
                        nova_viga.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            resumo.vigas += 1;
        }

        for (id, laje) in &self.lajes {
            let novo = escolher(tx, reimportar, *id, Some(&laje.nome), &mut resumo);
            let troca = trocar_malha_por_nativo(tx, novo, &mut resumo)?;
            let mut l: Laje = laje.clone();
            l.nivel = mapas.niveis.get(&l.nivel).copied().unwrap_or(l.nivel);
            l.ambiente = l
                .ambiente
                .map(|a| mapas.ambientes.get(&a).copied().unwrap_or(a));
            if let Some(malha) = &troca {
                herdar_da_malha(
                    tx.projeto(),
                    malha,
                    marcador.e_caixa(*id),
                    &mut l.nome,
                    &mut l.etiquetas,
                    &mut l.ambiente,
                );
            } else {
                l.etiquetas = marcador.etiquetas(tx, *id, novo);
            }
            gravar(
                tx,
                novo,
                l,
                reimportar,
                |nova_laje, atual| {
                    preservar_laje(nova_laje, atual);
                    if self.lajes_sem_fase.contains(id) {
                        nova_laje.fase = atual.fase;
                    }
                },
                &mut resumo,
            )?;
            resumo.lajes += 1;
        }

        // Referências: um Recurso por conteúdo. Por .glb distinto (a chave é o endereço compartilhado
        // do `Arc`) chama-se o registrador; se o projeto já tem um Recurso com o mesmo hash (outra
        // aplicação, ou outro .glb de igual conteúdo), ele é reaproveitado e nada entra de novo. Assim
        // a segunda aplicação no mesmo projeto não repete o recurso (`RecursoRepetido`).
        let mut recursos: HashMap<*const u8, Id<Recurso>> = HashMap::new();
        for r in &self.referencias {
            // R2: a laje de uma cobertura ou escada que o projeto já tem não entra de novo (a ida e volta
            // do Axiordos); o objeto nativo é o que vale.
            if r.agregador_nativo
                .is_some_and(|a| agregador_no_projeto(tx.projeto(), a))
            {
                resumo.avisos.push(AvisoIfc {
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
                resumo.avisos.push(AvisoIfc {
                    codigo: "IR028",
                    global_id: Some(r.global_id.clone()),
                    nome: Some(r.nome.clone()),
                    texto: format!(
                        "o arquivo traz '{}' como malha de referência, mas o projeto o tem como nativo: a geometria do arquivo foi descartada (não aplicada). O objeto do projeto pode estar desatualizado; para trazer a versão do arquivo, apague o objeto e reimporte",
                        r.nome
                    ),
                });
                continue;
            }
            let chave = r.glb.as_ptr();
            let recurso = match recursos.get(&chave) {
                Some(id) => *id,
                None => {
                    let registrado = registrar(&r.glb, &format!("{}.glb", r.nome))
                        .map_err(ErroAplicacao::Registro)?;
                    let existente = tx
                        .projeto()
                        .recursos()
                        .iter()
                        .find(|(_, outro)| outro.hash == registrado.hash)
                        .map(|(id, _)| id);
                    let id = match existente {
                        Some(id) => id,
                        None => {
                            resumo.recursos += 1;
                            tx.inserir(registrado)
                        }
                    };
                    recursos.insert(chave, id);
                    id
                }
            };
            let novo = escolher(tx, reimportar, r.id, Some(&r.nome), &mut resumo);
            let ambiente = mapas
                .ambientes
                .get(&r.ambiente)
                .copied()
                .unwrap_or(r.ambiente);
            // A posição do arquivo é a cota do mundo. Sai relativa ao piso do ambiente que a malha vai
            // ter (o do projeto, se a reimportação já tem a malha: `preservar_malha`), com os níveis já
            // inseridos no projeto. Assim, a altura na obra não depende de qual nível o projeto tem
            // (I-2).
            let ambiente_final = match tx.obter(novo) {
                Some(atual) if reimportar => atual.ambiente,
                _ => ambiente,
            };
            let etiquetas = marcador.etiquetas(tx, r.id, novo);
            let mut posicao = r.posicao;
            posicao.translacao[2] -= tx.projeto().cota_do_ambiente(ambiente_final);
            gravar(
                tx,
                novo,
                ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    ambiente,
                    recurso,
                    nome: r.nome.clone(),
                    posicao,
                    dicas: None,
                    etiquetas,
                    partes_ocultas: Vec::new(),
                    mm_por_unidade: None,
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    laudo: None,
                },
                reimportar,
                preservar_malha,
                &mut resumo,
            )?;
            resumo.referencias += 1;
        }

        Ok(resumo)
    }
}
