//! A diferença de um [`Desenho2D`] (e do seu [`Documento2D`]): o que muda de uma versão para a
//! outra, campo a campo e lista a lista, em vez do desenho inteiro.
//!
//! O documento tem:
//!
//! - campos soltos (`unidade`, `camada_atual`...): cada um é uma [`Troca`] quando muda;
//! - tabelas pequenas (camadas, tipos de linha, estilos): [`DiferencaLista`] com o valor inteiro
//!   de cada linha alterada;
//! - as listas de entidades (`modelo`, e dentro de cada bloco e de cada folha): [`DiferencaLista`]
//!   de [`Entidade2D`] por `Id`, com a posição de cada uma;
//! - os blocos e as folhas, que são elementos de lista e **têm listas de entidades dentro**: a
//!   mudança de um bloco ou de uma folha carrega a diferença das entidades dele, não o bloco
//!   inteiro.
//!
//! Tudo é exato por `==` (a comparação do modelo): a ida e a volta devolvem o mesmo valor. A
//! única coisa que `==` não distingue é o **sinal do zero** (`-0.0 == 0.0`): uma entidade que só
//! trocou `-0.0` por `0.0` não conta como alterada (o `Alteracao::e_nula` do registro inteiro já
//! se comportava assim).
//!
//! Os campos são conferidos por desestruturação sem `..`: se o `Documento2D`, o `Bloco`, a
//! `Folha` ou o `Desenho2D` ganharem um campo, este módulo **não compila** até a diferença
//! passar a tratá-lo.

use serde::{Deserialize, Serialize};

use super::lista::{
    DiferencaLista, Elemento, Troca, aplicar_campo, campo_confere, compor_campo, inverter_campo,
    reverter_campo, troca_se_mudou,
};
use crate::apresentacao::{Desenho2D, DonoDesenho};
use crate::desenho2d::{
    Bloco, Camada, Documento2D, Entidade2D, EstiloCota, EstiloTexto, Folha, GrupoDxf, TipoLinha,
    Vetor3D,
};
use crate::id::Id;
use crate::registro::Entrada;

/// A mudança de um valor inteiro: antes e depois. Para os elementos que não têm partes com
/// lista própria.
macro_rules! delta_por_troca {
    () => {
        type Delta = Troca<Self>;

        fn delta(antes: &Self, depois: &Self) -> Self::Delta {
            Troca {
                antes: antes.clone(),
                depois: depois.clone(),
            }
        }
        fn confere(&self, delta: &Self::Delta, direto: bool) -> bool {
            // O "antes" e o "depois" são o mesmo elemento (mesma chave: o `Id` da entidade, o
            // nome da camada...). Sem isto, uma diferença adulterada (diário) trocaria a chave
            // num "alterado" e a validação incremental, que só olha as chaves dos inseridos e
            // dos removidos, não a veria (revisão do PR 36, B1).
            delta.antes.mesma_chave(&delta.depois)
                && self == if direto { &delta.antes } else { &delta.depois }
        }
        fn aplicar(&mut self, delta: &Self::Delta) {
            *self = delta.depois.clone();
        }
        fn reverter(&mut self, delta: &Self::Delta) {
            *self = delta.antes.clone();
        }
        fn inverter(delta: &Self::Delta) -> Self::Delta {
            Troca {
                antes: delta.depois.clone(),
                depois: delta.antes.clone(),
            }
        }
        fn compor(a: &Self::Delta, b: &Self::Delta) -> Option<Option<Self::Delta>> {
            if a.depois != b.antes || !a.antes.mesma_chave(&b.depois) {
                None
            } else if a.antes == b.depois {
                Some(None)
            } else {
                Some(Some(Troca {
                    antes: a.antes.clone(),
                    depois: b.depois.clone(),
                }))
            }
        }
    };
}

/// Elemento de tabela pequena: a chave é o campo `nome`.
macro_rules! elemento_por_nome {
    ($($tipo:ty),*) => {$(
        impl Elemento for $tipo {
            type Chave = String;

            fn chave(&self) -> String {
                self.nome.clone()
            }
            fn mesma_chave(&self, outro: &Self) -> bool {
                self.nome == outro.nome
            }
            delta_por_troca!();
        }
    )*};
}

elemento_por_nome!(Camada, TipoLinha, EstiloTexto, EstiloCota);

impl Elemento for Entidade2D {
    type Chave = Id<Entidade2D>;

    fn chave(&self) -> Id<Entidade2D> {
        self.id
    }
    fn mesma_chave(&self, outro: &Self) -> bool {
        self.id == outro.id
    }
    delta_por_troca!();
}

/// O que mudou num [`Bloco`] que continua na lista (o nome é a chave: não muda).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeltaBloco {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descricao: Option<Troca<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ponto_base: Option<Troca<Vetor3D>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anonimo: Option<Troca<bool>>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub entidades: DiferencaLista<Entidade2D>,
}

impl DeltaBloco {
    fn e_nulo(&self) -> bool {
        self.descricao.is_none()
            && self.ponto_base.is_none()
            && self.anonimo.is_none()
            && self.entidades.e_vazia()
    }
}

impl Elemento for Bloco {
    type Chave = String;
    type Delta = DeltaBloco;

    fn chave(&self) -> String {
        self.nome.clone()
    }
    fn mesma_chave(&self, outro: &Self) -> bool {
        self.nome == outro.nome
    }
    fn delta(antes: &Self, depois: &Self) -> DeltaBloco {
        let Bloco {
            nome: _,
            descricao,
            ponto_base,
            anonimo,
            entidades,
        } = antes;
        DeltaBloco {
            descricao: troca_se_mudou(descricao, &depois.descricao),
            ponto_base: troca_se_mudou(ponto_base, &depois.ponto_base),
            anonimo: troca_se_mudou(anonimo, &depois.anonimo),
            entidades: DiferencaLista::calcular(entidades, &depois.entidades),
        }
    }
    fn confere(&self, delta: &DeltaBloco, direto: bool) -> bool {
        campo_confere(&self.descricao, &delta.descricao, direto)
            && campo_confere(&self.ponto_base, &delta.ponto_base, direto)
            && campo_confere(&self.anonimo, &delta.anonimo, direto)
            && delta.entidades.conferir(&self.entidades, direto)
    }
    fn aplicar(&mut self, delta: &DeltaBloco) {
        aplicar_campo(&mut self.descricao, &delta.descricao);
        aplicar_campo(&mut self.ponto_base, &delta.ponto_base);
        aplicar_campo(&mut self.anonimo, &delta.anonimo);
        delta.entidades.aplicar(&mut self.entidades, true);
    }
    fn reverter(&mut self, delta: &DeltaBloco) {
        reverter_campo(&mut self.descricao, &delta.descricao);
        reverter_campo(&mut self.ponto_base, &delta.ponto_base);
        reverter_campo(&mut self.anonimo, &delta.anonimo);
        delta.entidades.aplicar(&mut self.entidades, false);
    }
    fn inverter(delta: &DeltaBloco) -> DeltaBloco {
        DeltaBloco {
            descricao: inverter_campo(&delta.descricao),
            ponto_base: inverter_campo(&delta.ponto_base),
            anonimo: inverter_campo(&delta.anonimo),
            entidades: delta.entidades.inverso(),
        }
    }
    fn compor(a: &DeltaBloco, b: &DeltaBloco) -> Option<Option<DeltaBloco>> {
        let junto = DeltaBloco {
            descricao: compor_campo(&a.descricao, &b.descricao).ok()?,
            ponto_base: compor_campo(&a.ponto_base, &b.ponto_base).ok()?,
            anonimo: compor_campo(&a.anonimo, &b.anonimo).ok()?,
            entidades: a.entidades.compor(&b.entidades)?,
        };
        Some((!junto.e_nulo()).then_some(junto))
    }
}

/// O que mudou numa [`Folha`] que continua na lista (o nome é a chave: não muda).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeltaFolha {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordem: Option<Troca<i32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grupos: Option<Troca<Vec<GrupoDxf>>>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub entidades: DiferencaLista<Entidade2D>,
}

impl DeltaFolha {
    fn e_nulo(&self) -> bool {
        self.ordem.is_none() && self.grupos.is_none() && self.entidades.e_vazia()
    }
}

impl Elemento for Folha {
    type Chave = String;
    type Delta = DeltaFolha;

    fn chave(&self) -> String {
        self.nome.clone()
    }
    fn mesma_chave(&self, outro: &Self) -> bool {
        self.nome == outro.nome
    }
    fn delta(antes: &Self, depois: &Self) -> DeltaFolha {
        let Folha {
            nome: _,
            ordem,
            entidades,
            grupos,
        } = antes;
        DeltaFolha {
            ordem: troca_se_mudou(ordem, &depois.ordem),
            grupos: troca_se_mudou(grupos, &depois.grupos),
            entidades: DiferencaLista::calcular(entidades, &depois.entidades),
        }
    }
    fn confere(&self, delta: &DeltaFolha, direto: bool) -> bool {
        campo_confere(&self.ordem, &delta.ordem, direto)
            && campo_confere(&self.grupos, &delta.grupos, direto)
            && delta.entidades.conferir(&self.entidades, direto)
    }
    fn aplicar(&mut self, delta: &DeltaFolha) {
        aplicar_campo(&mut self.ordem, &delta.ordem);
        aplicar_campo(&mut self.grupos, &delta.grupos);
        delta.entidades.aplicar(&mut self.entidades, true);
    }
    fn reverter(&mut self, delta: &DeltaFolha) {
        reverter_campo(&mut self.ordem, &delta.ordem);
        reverter_campo(&mut self.grupos, &delta.grupos);
        delta.entidades.aplicar(&mut self.entidades, false);
    }
    fn inverter(delta: &DeltaFolha) -> DeltaFolha {
        DeltaFolha {
            ordem: inverter_campo(&delta.ordem),
            grupos: inverter_campo(&delta.grupos),
            entidades: delta.entidades.inverso(),
        }
    }
    fn compor(a: &DeltaFolha, b: &DeltaFolha) -> Option<Option<DeltaFolha>> {
        let junto = DeltaFolha {
            ordem: compor_campo(&a.ordem, &b.ordem).ok()?,
            grupos: compor_campo(&a.grupos, &b.grupos).ok()?,
            entidades: a.entidades.compor(&b.entidades)?,
        };
        Some((!junto.e_nulo()).then_some(junto))
    }
}

/// A diferença entre dois [`Documento2D`]. Ver o módulo.
///
/// No JSON só aparece o que mudou.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DiferencaDocumento {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unidade: Option<Troca<i32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escala_tipos_linha: Option<Troca<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folha_ativa: Option<Troca<Option<usize>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tem_associacao: Option<Troca<bool>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versao_lida: Option<Troca<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legado_texto: Option<Troca<Option<String>>>,
    /// A camada atual (`$CLAYER`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camada_atual: Option<Troca<Option<String>>>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub camadas: DiferencaLista<Camada>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub tipos_linha: DiferencaLista<TipoLinha>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub estilos_texto: DiferencaLista<EstiloTexto>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub estilos_cota: DiferencaLista<EstiloCota>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub blocos: DiferencaLista<Bloco>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub modelo: DiferencaLista<Entidade2D>,
    #[serde(default, skip_serializing_if = "DiferencaLista::e_vazia")]
    pub folhas: DiferencaLista<Folha>,
}

impl DiferencaDocumento {
    /// A diferença de `antes` para `depois`.
    pub fn calcular(antes: &Documento2D, depois: &Documento2D) -> Self {
        let Documento2D {
            unidade,
            escala_tipos_linha,
            camadas,
            tipos_linha,
            estilos_texto,
            estilos_cota,
            blocos,
            modelo,
            folhas,
            folha_ativa,
            tem_associacao,
            versao_lida,
            legado_texto,
            camada_atual,
        } = antes;
        DiferencaDocumento {
            unidade: troca_se_mudou(unidade, &depois.unidade),
            escala_tipos_linha: troca_se_mudou(escala_tipos_linha, &depois.escala_tipos_linha),
            folha_ativa: troca_se_mudou(folha_ativa, &depois.folha_ativa),
            tem_associacao: troca_se_mudou(tem_associacao, &depois.tem_associacao),
            versao_lida: troca_se_mudou(versao_lida, &depois.versao_lida),
            legado_texto: troca_se_mudou(legado_texto, &depois.legado_texto),
            camada_atual: troca_se_mudou(camada_atual, &depois.camada_atual),
            camadas: DiferencaLista::calcular(camadas, &depois.camadas),
            tipos_linha: DiferencaLista::calcular(tipos_linha, &depois.tipos_linha),
            estilos_texto: DiferencaLista::calcular(estilos_texto, &depois.estilos_texto),
            estilos_cota: DiferencaLista::calcular(estilos_cota, &depois.estilos_cota),
            blocos: DiferencaLista::calcular(blocos, &depois.blocos),
            modelo: DiferencaLista::calcular(modelo, &depois.modelo),
            folhas: DiferencaLista::calcular(folhas, &depois.folhas),
        }
    }

    /// Nenhuma mudança.
    pub fn e_vazia(&self) -> bool {
        let DiferencaDocumento {
            unidade,
            escala_tipos_linha,
            folha_ativa,
            tem_associacao,
            versao_lida,
            legado_texto,
            camada_atual,
            camadas,
            tipos_linha,
            estilos_texto,
            estilos_cota,
            blocos,
            modelo,
            folhas,
        } = self;
        unidade.is_none()
            && escala_tipos_linha.is_none()
            && folha_ativa.is_none()
            && tem_associacao.is_none()
            && versao_lida.is_none()
            && legado_texto.is_none()
            && camada_atual.is_none()
            && camadas.e_vazia()
            && tipos_linha.e_vazia()
            && estilos_texto.e_vazia()
            && estilos_cota.e_vazia()
            && blocos.e_vazia()
            && modelo.e_vazia()
            && folhas.e_vazia()
    }

    /// A diferença ao contrário.
    pub fn inverso(&self) -> Self {
        DiferencaDocumento {
            unidade: inverter_campo(&self.unidade),
            escala_tipos_linha: inverter_campo(&self.escala_tipos_linha),
            folha_ativa: inverter_campo(&self.folha_ativa),
            tem_associacao: inverter_campo(&self.tem_associacao),
            versao_lida: inverter_campo(&self.versao_lida),
            legado_texto: inverter_campo(&self.legado_texto),
            camada_atual: inverter_campo(&self.camada_atual),
            camadas: self.camadas.inverso(),
            tipos_linha: self.tipos_linha.inverso(),
            estilos_texto: self.estilos_texto.inverso(),
            estilos_cota: self.estilos_cota.inverso(),
            blocos: self.blocos.inverso(),
            modelo: self.modelo.inverso(),
            folhas: self.folhas.inverso(),
        }
    }

    /// O documento está no estado que a diferença supõe (`direto`: o "antes"; senão o "depois")?
    pub fn conferir(&self, doc: &Documento2D, direto: bool) -> bool {
        campo_confere(&doc.unidade, &self.unidade, direto)
            && campo_confere(&doc.escala_tipos_linha, &self.escala_tipos_linha, direto)
            && campo_confere(&doc.folha_ativa, &self.folha_ativa, direto)
            && campo_confere(&doc.tem_associacao, &self.tem_associacao, direto)
            && campo_confere(&doc.versao_lida, &self.versao_lida, direto)
            && campo_confere(&doc.legado_texto, &self.legado_texto, direto)
            && campo_confere(&doc.camada_atual, &self.camada_atual, direto)
            && self.camadas.conferir(&doc.camadas, direto)
            && self.tipos_linha.conferir(&doc.tipos_linha, direto)
            && self.estilos_texto.conferir(&doc.estilos_texto, direto)
            && self.estilos_cota.conferir(&doc.estilos_cota, direto)
            && self.blocos.conferir(&doc.blocos, direto)
            && self.modelo.conferir(&doc.modelo, direto)
            && self.folhas.conferir(&doc.folhas, direto)
    }

    /// Aplica (`direto`) ou desfaz. **Confira antes** com [`conferir`](Self::conferir).
    pub fn aplicar(&self, doc: &mut Documento2D, direto: bool) {
        if direto {
            aplicar_campo(&mut doc.unidade, &self.unidade);
            aplicar_campo(&mut doc.escala_tipos_linha, &self.escala_tipos_linha);
            aplicar_campo(&mut doc.folha_ativa, &self.folha_ativa);
            aplicar_campo(&mut doc.tem_associacao, &self.tem_associacao);
            aplicar_campo(&mut doc.versao_lida, &self.versao_lida);
            aplicar_campo(&mut doc.legado_texto, &self.legado_texto);
            aplicar_campo(&mut doc.camada_atual, &self.camada_atual);
        } else {
            reverter_campo(&mut doc.unidade, &self.unidade);
            reverter_campo(&mut doc.escala_tipos_linha, &self.escala_tipos_linha);
            reverter_campo(&mut doc.folha_ativa, &self.folha_ativa);
            reverter_campo(&mut doc.tem_associacao, &self.tem_associacao);
            reverter_campo(&mut doc.versao_lida, &self.versao_lida);
            reverter_campo(&mut doc.legado_texto, &self.legado_texto);
            reverter_campo(&mut doc.camada_atual, &self.camada_atual);
        }
        self.camadas.aplicar(&mut doc.camadas, direto);
        self.tipos_linha.aplicar(&mut doc.tipos_linha, direto);
        self.estilos_texto.aplicar(&mut doc.estilos_texto, direto);
        self.estilos_cota.aplicar(&mut doc.estilos_cota, direto);
        self.blocos.aplicar(&mut doc.blocos, direto);
        self.modelo.aplicar(&mut doc.modelo, direto);
        self.folhas.aplicar(&mut doc.folhas, direto);
    }

    /// Junta esta diferença com a seguinte. `None` se a seguinte não a continua.
    pub fn compor(&self, seguinte: &Self) -> Option<Self> {
        Some(DiferencaDocumento {
            unidade: compor_campo(&self.unidade, &seguinte.unidade).ok()?,
            escala_tipos_linha: compor_campo(
                &self.escala_tipos_linha,
                &seguinte.escala_tipos_linha,
            )
            .ok()?,
            folha_ativa: compor_campo(&self.folha_ativa, &seguinte.folha_ativa).ok()?,
            tem_associacao: compor_campo(&self.tem_associacao, &seguinte.tem_associacao).ok()?,
            versao_lida: compor_campo(&self.versao_lida, &seguinte.versao_lida).ok()?,
            legado_texto: compor_campo(&self.legado_texto, &seguinte.legado_texto).ok()?,
            camada_atual: compor_campo(&self.camada_atual, &seguinte.camada_atual).ok()?,
            camadas: self.camadas.compor(&seguinte.camadas)?,
            tipos_linha: self.tipos_linha.compor(&seguinte.tipos_linha)?,
            estilos_texto: self.estilos_texto.compor(&seguinte.estilos_texto)?,
            estilos_cota: self.estilos_cota.compor(&seguinte.estilos_cota)?,
            blocos: self.blocos.compor(&seguinte.blocos)?,
            modelo: self.modelo.compor(&seguinte.modelo)?,
            folhas: self.folhas.compor(&seguinte.folhas)?,
        })
    }
}

/// A alteração de um desenho 2D que continua existindo: o que mudou no nome, no dono e no
/// documento. É o que o [`Registro`](crate::Registro) guarda no lugar do desenho inteiro antes e
/// depois (ver o módulo `diferenca`).
///
/// No JSON: `{"tabela": "diferenca_desenho", "id": "<uuid>", "documento": {...}}`, só com o que
/// mudou.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlteracaoDesenho {
    pub id: Id<Desenho2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dono: Option<Troca<DonoDesenho>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nome: Option<Troca<String>>,
    #[serde(default, skip_serializing_if = "DiferencaDocumento::e_vazia")]
    pub documento: DiferencaDocumento,
}

impl AlteracaoDesenho {
    /// A alteração de `antes` para `depois`.
    pub fn calcular(id: Id<Desenho2D>, antes: &Desenho2D, depois: &Desenho2D) -> Self {
        // A origem não muda depois de criado o desenho (é só do que o gerou): a diferença não a guarda.
        let Desenho2D {
            dono,
            nome,
            documento,
            origem: _,
        } = antes;
        AlteracaoDesenho {
            id,
            dono: troca_se_mudou(dono, &depois.dono),
            nome: troca_se_mudou(nome, &depois.nome),
            documento: DiferencaDocumento::calcular(documento, &depois.documento),
        }
    }

    /// Não muda nada.
    pub fn e_nula(&self) -> bool {
        self.dono.is_none() && self.nome.is_none() && self.documento.e_vazia()
    }

    /// A alteração ao contrário.
    pub fn inverso(&self) -> Self {
        AlteracaoDesenho {
            id: self.id,
            dono: inverter_campo(&self.dono),
            nome: inverter_campo(&self.nome),
            documento: self.documento.inverso(),
        }
    }

    /// O desenho está no estado que a alteração supõe (`direto`: o "antes"; senão o "depois")?
    pub fn conferir(&self, desenho: &Desenho2D, direto: bool) -> bool {
        campo_confere(&desenho.dono, &self.dono, direto)
            && campo_confere(&desenho.nome, &self.nome, direto)
            && self.documento.conferir(&desenho.documento, direto)
    }

    /// Aplica (`direto`) ou desfaz. **Confira antes** com [`conferir`](Self::conferir).
    pub fn aplicar(&self, desenho: &mut Desenho2D, direto: bool) {
        if direto {
            aplicar_campo(&mut desenho.dono, &self.dono);
            aplicar_campo(&mut desenho.nome, &self.nome);
        } else {
            reverter_campo(&mut desenho.dono, &self.dono);
            reverter_campo(&mut desenho.nome, &self.nome);
        }
        self.documento.aplicar(&mut desenho.documento, direto);
    }

    /// Esta alteração seguida de `seguinte`. `None` se não se seguem.
    pub fn compor(&self, seguinte: &Self) -> Option<Self> {
        if self.id != seguinte.id {
            return None;
        }
        Some(AlteracaoDesenho {
            id: self.id,
            dono: compor_campo(&self.dono, &seguinte.dono).ok()?,
            nome: compor_campo(&self.nome, &seguinte.nome).ok()?,
            documento: self.documento.compor(&seguinte.documento)?,
        })
    }

    /// A entrada `e` (um desenho inteiro antes e depois) seguida desta alteração: a entrada
    /// com o mesmo "antes" e o "depois" já alterado. `None` se o "depois" de `e` não é o que
    /// esta alteração supõe. Custa uma cópia do desenho (só acontece com registro antigo).
    pub(crate) fn depois_da_entrada(&self, e: &Entrada<Desenho2D>) -> Option<Entrada<Desenho2D>> {
        let mut depois = e.depois.clone()?;
        if e.id != self.id || !self.conferir(&depois, true) {
            return None;
        }
        self.aplicar(&mut depois, true);
        Some(Entrada {
            id: e.id,
            antes: e.antes.clone(),
            depois: Some(depois),
        })
    }

    /// Esta alteração seguida da entrada `s`: a entrada com o "antes" desfeito por esta
    /// alteração e o mesmo "depois". `None` se o "antes" de `s` não é o que esta alteração
    /// deixa. Custa uma cópia do desenho.
    pub(crate) fn antes_da_entrada(&self, s: &Entrada<Desenho2D>) -> Option<Entrada<Desenho2D>> {
        let mut antes = s.antes.clone()?;
        if s.id != self.id || !self.conferir(&antes, false) {
            return None;
        }
        self.aplicar(&mut antes, false);
        Some(Entrada {
            id: s.id,
            antes: Some(antes),
            depois: s.depois.clone(),
        })
    }
}
