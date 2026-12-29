//! Estado e aplicação transacional da tela "Conferir planta" (etapa D3).
//!
//! Toda a lógica de revisão (aceitar/rejeitar/editar itens, reclassificar camadas re-executando
//! [`reconhecer`], conferir dúvidas pendentes e aplicar no [`modelo::Projeto`] em uma única
//! transação desfazível com Ctrl+Z) vive aqui, sem depender de disco nem de interface gráfica.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Camada, CaminhoDaEscada, Comodo, Desenho2D, Documento2D,
    DonoDesenho, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_NIVEL,
    ETIQUETA_A_DEFINIR_PATAMAR, ETIQUETA_A_DEFINIR_PE_DIREITO, ETIQUETA_A_DEFINIR_PEITORIL,
    ETIQUETA_RECONHECIDO_DO_DWG, Entidade2D, Erro, Escada, Etiqueta, Fase, Forma2D, Id, Nivel,
    Parede, Polilinha, Ponto, PontoPlanta, Projeto, Propriedades, SentidoAbertura, Texto,
    TipoAbertura, Tx, Vetor3D,
};

use crate::normalizacao::normalizar_identificador;
use crate::perfil::{ClasseCamada, PerfilDeReconhecimento};
use crate::tipos::{
    Certeza, EscadaProposta, OrigemValor, PavimentoProposto, Proposta, TerrenoProposto,
    TipoApoioProposto,
};
use crate::{reconhecer, reconhecer_cancelavel};

/// Nome da camada travada onde o desenho original fica guardado como referência.
pub const CAMADA_REFERENCIA_DWG: &str = "AX-REF-DWG";
/// Nome da camada travada onde o contorno do terreno/lote reconhecido (TER-01) é guardado.
pub const CAMADA_REFERENCIA_TERRENO: &str = "AX-REF-TERRENO";
/// Cor das marcas "Reconhecido do DWG" (cinza) e "A DEFINIR" (laranja).
const COR_RECONHECIDO: [u8; 3] = [120, 120, 120];
const COR_A_DEFINIR: [u8; 3] = [230, 126, 34];
/// Comprimento, em mm, até o qual uma parede proposta conta como de comprimento zero: o do modelo (R2),
/// que não aceita parede assim. A proposta assim sai com aviso, sem recusar a aplicação (S9 do PR 139).
const COMPRIMENTO_ZERO_DA_PAREDE_MM: f64 = 1e-6;

/// Estado de revisão de um item proposto na tela "Conferir planta".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoItem {
    /// Verde: será criado no projeto ao aplicar.
    Aceito,
    /// Amarelo: dúvida ainda não aceita (fica de fora ao aplicar se não for aceita).
    Pendente,
    /// Vermelho: descartado pelo usuário.
    Rejeitado,
}

/// Resumo de uma camada encontrada no desenho 2D, para o painel de classificação do D3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CamadaDoDesenho {
    pub nome: String,
    pub quantidade_entidades: usize,
    pub classe: ClasseCamada,
}

/// Campo numérico criado a partir do padrão do escritório (`OrigemValor::Perfil`),
/// que deve aparecer como "A DEFINIR" no caderno até confirmação do usuário.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampoADefinir {
    pub objeto: String,
    pub campo: String,
}

/// Resultado da aplicação de uma proposta revisada em um [`Projeto`].
#[derive(Clone, Debug)]
pub struct ResumoAplicacao {
    pub nivel: Id<Nivel>,
    pub ambiente: Id<Ambiente>,
    pub paredes_criadas: Vec<Id<Parede>>,
    pub aberturas_criadas: Vec<Id<Abertura>>,
    pub comodos_criados: Vec<Id<Comodo>>,
    pub pontos_criados: Vec<Id<Ponto>>,
    pub desenho_referencia: Option<Id<Desenho2D>>,
    pub desenho_terreno: Option<Id<Desenho2D>>,
    pub duvidas_deixadas_de_fora: usize,
    pub campos_a_definir: Vec<CampoADefinir>,
    /// Aberturas aceitas que a aplicação recusou (não cabem na parede, passam da altura dela ou
    /// se sobrepõem a outra já aplicada): índices em `Proposta::aberturas`. Continuam como dúvida.
    pub aberturas_recusadas: Vec<usize>,
    /// Paredes aceitas de comprimento zero, que a aplicação deixou de fora (com aviso): índices em
    /// `Proposta::paredes`. As aberturas delas vão para `aberturas_recusadas`.
    pub paredes_descartadas: Vec<usize>,
    /// Pavimentos aceitos que viraram `Nivel` (o Térreo reaproveita o nível de `niveis`).
    pub niveis_criados: Vec<Id<Nivel>>,
    pub escadas_criadas: Vec<Id<Escada>>,
    /// Escadas aceitas que a aplicação recusou (sem nível de chegada, nível recusado, sem subir,
    /// fora das faixas do modelo): índices em `Proposta::escadas`. Continuam como dúvida.
    pub escadas_recusadas: Vec<usize>,
}

/// Categoria de um item proposto, na ordem em que a tela os lista (D3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoriaItem {
    Parede,
    Abertura,
    Comodo,
    Escada,
    Ponto,
    Pavimento,
}

impl CategoriaItem {
    /// Todas as categorias, na ordem da lista da tela (usada por "Próxima dúvida").
    pub const TODAS: [CategoriaItem; 6] = [
        CategoriaItem::Parede,
        CategoriaItem::Abertura,
        CategoriaItem::Comodo,
        CategoriaItem::Escada,
        CategoriaItem::Ponto,
        CategoriaItem::Pavimento,
    ];
}

/// Estado completo da sessão de conferência de uma planta DWG/DXF importada.
#[derive(Clone, Debug)]
pub struct EstadoConferenciaPlanta {
    pub documento: Documento2D,
    pub perfil: PerfilDeReconhecimento,
    pub proposta: Proposta,
    pub estado_paredes: Vec<EstadoItem>,
    pub estado_aberturas: Vec<EstadoItem>,
    pub estado_comodos: Vec<EstadoItem>,
    pub estado_escadas: Vec<EstadoItem>,
    pub estado_pontos: Vec<EstadoItem>,
    pub estado_pavimentos: Vec<EstadoItem>,
    pub manter_referencia_dwg: bool,
    pub nome_ambiente: String,
}

impl EstadoConferenciaPlanta {
    /// Inicia a conferência rodando [`reconhecer`] sobre `documento` com `perfil`.
    /// Itens `Certo` começam como [`EstadoItem::Aceito`]; itens `Duvida` começam como
    /// [`EstadoItem::Pendente`] (amarelos).
    pub fn novo(
        documento: Documento2D,
        perfil: PerfilDeReconhecimento,
        nome_ambiente: impl Into<String>,
    ) -> Self {
        let proposta = reconhecer(&documento, &perfil);
        let e = estados_da_proposta(&proposta);
        EstadoConferenciaPlanta {
            documento,
            perfil,
            proposta,
            estado_paredes: e.paredes,
            estado_aberturas: e.aberturas,
            estado_comodos: e.comodos,
            estado_escadas: e.escadas,
            estado_pontos: e.pontos,
            estado_pavimentos: e.pavimentos,
            manter_referencia_dwg: true,
            nome_ambiente: nome_ambiente.into(),
        }
    }

    /// Re-executa o reconhecimento com o perfil atual (por exemplo, após reclassificar camadas).
    pub fn reprocessar(&mut self) {
        self.reprocessar_cancelavel(&AtomicBool::new(false));
    }

    /// Como [`Self::reprocessar`], mas para quando `cancelado` está marcado (B4). Devolve `false`
    /// nesse caso, e a proposta e os estados ficam como estavam.
    fn reprocessar_cancelavel(&mut self, cancelado: &AtomicBool) -> bool {
        let Some(proposta) = reconhecer_cancelavel(&self.documento, &self.perfil, cancelado) else {
            return false;
        };
        self.proposta = proposta;
        let e = estados_da_proposta(&self.proposta);
        self.estado_paredes = e.paredes;
        self.estado_aberturas = e.aberturas;
        self.estado_comodos = e.comodos;
        self.estado_escadas = e.escadas;
        self.estado_pontos = e.pontos;
        self.estado_pavimentos = e.pavimentos;
        true
    }

    /// Lista as camadas presentes no desenho com sua contagem de entidades e classe atual no perfil.
    pub fn camadas_do_desenho(&self) -> Vec<CamadaDoDesenho> {
        let mut contagem: BTreeMap<String, usize> = BTreeMap::new();
        for c in &self.documento.camadas {
            contagem.entry(c.nome.clone()).or_insert(0);
        }
        for e in &self.documento.modelo {
            *contagem.entry(e.comuns.camada.clone()).or_insert(0) += 1;
        }
        for f in &self.documento.folhas {
            for e in &f.entidades {
                *contagem.entry(e.comuns.camada.clone()).or_insert(0) += 1;
            }
        }
        contagem
            .into_iter()
            .map(|(nome, quantidade_entidades)| CamadaDoDesenho {
                classe: self.perfil.classificar_camada(&nome),
                nome,
                quantidade_entidades,
            })
            .collect()
    }

    /// Reclassifica `camada` para `nova_classe` no perfil em uso e re-executa o reconhecimento.
    pub fn alterar_classe_camada(&mut self, camada: &str, nova_classe: ClasseCamada) {
        self.alterar_classe_camada_cancelavel(camada, nova_classe, &AtomicBool::new(false));
    }

    /// B4: como [`Self::alterar_classe_camada`], mas a conta para quando `cancelado` está marcado.
    /// Devolve `false` nesse caso: o perfil e a conferência ficam como estavam (a tela trabalha
    /// numa cópia, então o cancelamento só descarta essa cópia).
    pub fn alterar_classe_camada_cancelavel(
        &mut self,
        camada: &str,
        nova_classe: ClasseCamada,
        cancelado: &AtomicBool,
    ) -> bool {
        let mut perfil = self.perfil.clone();
        reclassificar_no_perfil(&mut perfil, camada, nova_classe);
        let Some(proposta) = reconhecer_cancelavel(&self.documento, &perfil, cancelado) else {
            return false;
        };
        self.perfil = perfil;
        self.proposta = proposta;
        let e = estados_da_proposta(&self.proposta);
        self.estado_paredes = e.paredes;
        self.estado_aberturas = e.aberturas;
        self.estado_comodos = e.comodos;
        self.estado_escadas = e.escadas;
        self.estado_pontos = e.pontos;
        self.estado_pavimentos = e.pavimentos;
        true
    }

    /// Marca todas as dúvidas pendentes como aceitas.
    pub fn aceitar_todas_duvidas(&mut self) {
        for e in self
            .estado_paredes
            .iter_mut()
            .chain(self.estado_aberturas.iter_mut())
            .chain(self.estado_comodos.iter_mut())
            .chain(self.estado_escadas.iter_mut())
            .chain(self.estado_pontos.iter_mut())
            .chain(self.estado_pavimentos.iter_mut())
        {
            if *e == EstadoItem::Pendente {
                *e = EstadoItem::Aceito;
            }
        }
    }

    /// Quantos itens ainda estão amarelos (`Pendente`) e ficarão de fora se aplicar agora.
    pub fn total_duvidas_pendentes(&self) -> usize {
        self.estado_paredes
            .iter()
            .chain(self.estado_aberturas.iter())
            .chain(self.estado_comodos.iter())
            .chain(self.estado_escadas.iter())
            .chain(self.estado_pontos.iter())
            .chain(self.estado_pavimentos.iter())
            .filter(|&&e| e == EstadoItem::Pendente)
            .count()
    }

    /// B1: as escadas aceitas que a aplicação não leva (sem nível de chegada, nível recusado, sem
    /// subir, fora das faixas). Confere a aplicação num projeto vazio: o resultado não depende do
    /// projeto em que se aplica.
    pub fn escadas_recusadas_ao_aplicar(&self) -> Vec<usize> {
        self.escadas_recusadas_ao_aplicar_com(|original| original.clone())
    }

    /// Como [`Self::escadas_recusadas_ao_aplicar`], com a função que levaria a referência para mm.
    /// O ensaio nunca a chama (N6): a referência do DWG não entra nessa decisão, e copiá-la seriam
    /// megabytes na thread da tela a cada "Aplicar".
    pub fn escadas_recusadas_ao_aplicar_com(
        &self,
        referencia_em_mm: impl FnOnce(&Documento2D) -> Documento2D,
    ) -> Vec<usize> {
        let mut ensaio = Projeto::novo("ensaio");
        match self.aplicar_com_referencia_opcional(&mut ensaio, referencia_em_mm, false) {
            Ok((resumo, _)) => resumo.escadas_recusadas,
            Err(_) => Vec::new(),
        }
    }

    /// B1: as escadas que a aplicação recusaria voltam a dúvida (pendentes), para continuarem na
    /// lista da tela em vez de sumirem ao aplicar. Devolve quais foram.
    pub fn devolver_escadas_recusadas_a_duvida(&mut self) -> Vec<usize> {
        let recusadas = self.escadas_recusadas_ao_aplicar();
        for &i in &recusadas {
            self.definir_estado(CategoriaItem::Escada, i, EstadoItem::Pendente);
        }
        recusadas
    }

    /// Quantos itens estão verdes (`Aceito`).
    pub fn total_aceitos(&self) -> usize {
        self.estado_paredes
            .iter()
            .chain(self.estado_aberturas.iter())
            .chain(self.estado_comodos.iter())
            .chain(self.estado_escadas.iter())
            .chain(self.estado_pontos.iter())
            .chain(self.estado_pavimentos.iter())
            .filter(|&&e| e == EstadoItem::Aceito)
            .count()
    }

    /// Edita espessura/altura de uma parede proposta e a marca como aceita.
    pub fn editar_parede(&mut self, idx: usize, espessura: f64, altura: f64) {
        if let Some(p) = self.proposta.paredes.get_mut(idx) {
            // X3: o valor salvo é confirmado pela pessoa, mesmo que não tenha mudado.
            if espessura.is_finite() && espessura > 0.0 {
                p.origem_dos_valores
                    .insert("espessura".to_string(), OrigemValor::Usuario);
                p.espessura = espessura;
            }
            if altura.is_finite() && altura > 0.0 {
                p.origem_dos_valores
                    .insert("altura".to_string(), OrigemValor::Usuario);
                p.altura = altura;
            }
            if let Some(est) = self.estado_paredes.get_mut(idx) {
                *est = EstadoItem::Aceito;
            }
        }
    }

    /// Edita tipo/largura/altura/peitoril/sentido de uma abertura proposta e a marca como aceita.
    pub fn editar_abertura(
        &mut self,
        idx: usize,
        tipo: TipoAbertura,
        largura: f64,
        altura: f64,
        peitoril: f64,
        sentido: Option<SentidoAbertura>,
    ) {
        if let Some(a) = self.proposta.aberturas.get_mut(idx) {
            a.tipo = tipo;
            if largura.is_finite() && largura > 0.0 {
                a.largura = largura;
            }
            // X3: altura e peitoril salvos são confirmados, mesmo que não tenham mudado.
            if altura.is_finite() && altura > 0.0 {
                a.origem_dos_valores
                    .insert("altura".to_string(), OrigemValor::Usuario);
                a.altura = altura;
            }
            if peitoril.is_finite() && peitoril >= 0.0 {
                a.origem_dos_valores
                    .insert("peitoril".to_string(), OrigemValor::Usuario);
                a.peitoril = peitoril;
            }
            a.sentido = sentido;
            if let Some(est) = self.estado_aberturas.get_mut(idx) {
                *est = EstadoItem::Aceito;
            }
        }
    }

    /// B3: troca o tipo de uma abertura proposta. Altura e peitoril que vieram do padrão do perfil
    /// ou da geometria passam para o padrão do tipo novo, com origem do perfil; valor vindo de texto
    /// ou digitado pela pessoa fica como está. Não aceita nem rejeita o item.
    pub fn trocar_tipo_abertura(&mut self, idx: usize, tipo: TipoAbertura) {
        let perfil = &self.perfil;
        let Some(a) = self.proposta.aberturas.get_mut(idx) else {
            return;
        };
        a.tipo = tipo;
        let trocavel = |origem: Option<&OrigemValor>| {
            !matches!(
                origem,
                Some(OrigemValor::TextoDoDwg | OrigemValor::AtributoDeBloco | OrigemValor::Usuario)
            )
        };
        if trocavel(a.origem_dos_valores.get("altura")) {
            a.altura = match tipo {
                TipoAbertura::Janela => perfil.altura_janela_mm,
                TipoAbertura::Porta | TipoAbertura::Vao => perfil.altura_porta_mm,
            };
            a.origem_dos_valores
                .insert("altura".to_string(), OrigemValor::Perfil);
        }
        if trocavel(a.origem_dos_valores.get("peitoril")) {
            // Só janela tem peitoril do perfil; porta e vão ficam no piso (0 fixo, da geometria).
            let (peitoril, origem) = match tipo {
                TipoAbertura::Janela => (perfil.peitoril_janela_mm, OrigemValor::Perfil),
                TipoAbertura::Porta | TipoAbertura::Vao => (0.0, OrigemValor::Geometria),
            };
            a.peitoril = peitoril;
            a.origem_dos_valores.insert("peitoril".to_string(), origem);
        }
    }

    /// Renomeia um cômodo proposto e o marca como aceito.
    pub fn editar_comodo(&mut self, idx: usize, nome: impl Into<String>) {
        if let Some(c) = self.proposta.comodos.get_mut(idx) {
            let novo = nome.into();
            if !novo.trim().is_empty() {
                c.nome = novo;
            }
            if let Some(est) = self.estado_comodos.get_mut(idx) {
                *est = EstadoItem::Aceito;
            }
        }
    }

    /// Quantos itens a proposta tem em `categoria`.
    pub fn quantidade(&self, categoria: CategoriaItem) -> usize {
        match categoria {
            CategoriaItem::Parede => self.proposta.paredes.len(),
            CategoriaItem::Abertura => self.proposta.aberturas.len(),
            CategoriaItem::Comodo => self.proposta.comodos.len(),
            CategoriaItem::Escada => self.proposta.escadas.len(),
            CategoriaItem::Ponto => self.proposta.pontos.len(),
            CategoriaItem::Pavimento => self.proposta.pavimentos.len(),
        }
    }

    /// Estado atual de um item, ou `None` se ele não existe.
    pub fn estado(&self, categoria: CategoriaItem, idx: usize) -> Option<EstadoItem> {
        let lista = match categoria {
            CategoriaItem::Parede => &self.estado_paredes,
            CategoriaItem::Abertura => &self.estado_aberturas,
            CategoriaItem::Comodo => &self.estado_comodos,
            CategoriaItem::Escada => &self.estado_escadas,
            CategoriaItem::Ponto => &self.estado_pontos,
            CategoriaItem::Pavimento => &self.estado_pavimentos,
        };
        lista.get(idx).copied()
    }

    /// Aceita, descarta ou volta a deixar pendente um item (um a um, pela tela).
    pub fn definir_estado(&mut self, categoria: CategoriaItem, idx: usize, estado: EstadoItem) {
        let lista = match categoria {
            CategoriaItem::Parede => &mut self.estado_paredes,
            CategoriaItem::Abertura => &mut self.estado_aberturas,
            CategoriaItem::Comodo => &mut self.estado_comodos,
            CategoriaItem::Escada => &mut self.estado_escadas,
            CategoriaItem::Ponto => &mut self.estado_pontos,
            CategoriaItem::Pavimento => &mut self.estado_pavimentos,
        };
        if let Some(slot) = lista.get_mut(idx) {
            *slot = estado;
        }
    }

    /// "Próxima dúvida": o próximo item pendente depois de `atual`, na ordem da tela, dando a
    /// volta no fim da lista. Sem `atual`, o primeiro pendente.
    pub fn proxima_duvida(
        &self,
        atual: Option<(CategoriaItem, usize)>,
    ) -> Option<(CategoriaItem, usize)> {
        let todos: Vec<(CategoriaItem, usize)> = CategoriaItem::TODAS
            .iter()
            .flat_map(|&c| (0..self.quantidade(c)).map(move |i| (c, i)))
            .collect();
        let inicio = atual
            .and_then(|a| todos.iter().position(|x| *x == a))
            .map_or(0, |p| p + 1);
        todos[inicio..]
            .iter()
            .chain(todos[..inicio].iter())
            .find(|&&(c, i)| self.estado(c, i) == Some(EstadoItem::Pendente))
            .copied()
    }

    /// Edita o nome, a ordem e a elevação de um pavimento confirmado na tela (I3). `elevacao` `None`
    /// deixa a elevação "A DEFINIR" (o nível sai com a marca). Aceita o pavimento.
    pub fn editar_pavimento(
        &mut self,
        idx: usize,
        nome: impl Into<String>,
        ordem: i32,
        elevacao: Option<f64>,
    ) {
        if let Some(p) = self.proposta.pavimentos.get_mut(idx) {
            let novo = nome.into();
            if !novo.trim().is_empty() {
                p.nome = novo;
            }
            p.ordem = ordem;
            p.elevacao = elevacao.filter(|v| v.is_finite());
            if let Some(est) = self.estado_pavimentos.get_mut(idx) {
                *est = EstadoItem::Aceito;
            }
        }
    }

    /// Vira o sentido de uma porta ou janela (I3): inverte o lado para onde ela abre. Devolve
    /// `false` se a abertura não existe ou não tem sentido. Não aceita o item sozinho.
    pub fn inverter_abertura(&mut self, idx: usize) -> bool {
        match self
            .proposta
            .aberturas
            .get_mut(idx)
            .and_then(|a| a.sentido.as_mut())
        {
            Some(sentido) => {
                sentido.abre_para_referencia = !sentido.abre_para_referencia;
                true
            }
            None => false,
        }
    }

    /// Fator que leva as coordenadas do desenho original para milímetros (unidade × escala usadas
    /// pelo reconhecimento). É o fator que `referencia_em_mm` deve aplicar ao desenho de referência.
    pub fn fator_para_mm(&self) -> f64 {
        self.proposta.unidade_usada * self.proposta.escala_usada
    }

    /// Aplica os itens aceitos em `projeto` numa **única transação** (desfazível com um único
    /// `Ctrl+Z`). Itens em `Pendente` ou `Rejeitado` ficam de fora. O desenho de referência entra
    /// como ele está (sem conversão): use [`Self::aplicar_no_projeto_com_referencia`] quando a planta
    /// não estiver em milímetros.
    pub fn aplicar_no_projeto(
        &self,
        projeto: &mut Projeto,
    ) -> Result<(ResumoAplicacao, modelo::Registro), Erro> {
        self.aplicar_no_projeto_com_referencia(projeto, |original| original.clone())
    }

    /// Como [`Self::aplicar_no_projeto`], mas o desenho de referência passa antes por
    /// `referencia_em_mm`, que o leva para milímetros com [`Self::fator_para_mm`] (M10). Assim a
    /// referência fica por baixo das paredes, que já estão em mm. A conversão de desenho fica fora
    /// deste pacote (ele não depende do `cad2d`).
    pub fn aplicar_no_projeto_com_referencia(
        &self,
        projeto: &mut Projeto,
        referencia_em_mm: impl FnOnce(&Documento2D) -> Documento2D,
    ) -> Result<(ResumoAplicacao, modelo::Registro), Erro> {
        self.aplicar_com_referencia_opcional(projeto, referencia_em_mm, self.manter_referencia_dwg)
    }

    /// A aplicação de [`Self::aplicar_no_projeto_com_referencia`] com a referência pedida ou não
    /// (`manter_referencia`). Sem ela, `referencia_em_mm` nunca é chamado.
    fn aplicar_com_referencia_opcional(
        &self,
        projeto: &mut Projeto,
        referencia_em_mm: impl FnOnce(&Documento2D) -> Documento2D,
        manter_referencia: bool,
    ) -> Result<(ResumoAplicacao, modelo::Registro), Erro> {
        let duvidas_deixadas_de_fora = self.total_duvidas_pendentes();
        let mut campos_a_definir = Vec::new();
        let doc_referencia = if manter_referencia {
            Some(montar_documento_referencia(&referencia_em_mm(
                &self.documento,
            )))
        } else {
            None
        };

        let nivel_prop = self.proposta.niveis.first();
        let nome_nivel = nivel_prop
            .map(|n| n.nome.clone())
            .unwrap_or_else(|| "Térreo".to_string());
        let elevacao_nivel = nivel_prop.map(|n| n.cota).unwrap_or(0.0);
        let pe_direito_nivel = nivel_prop
            .map(|n| n.pe_direito)
            .unwrap_or(self.perfil.pe_direito_mm)
            .max(1.0);
        // A2: o pavimento base é o Térreo (ordem 0) ou, sem ele, o de menor ordem. Ele é o próprio
        // nível base, não um nível novo, e leva o nome e a elevação que a pessoa confirmou (B5).
        let ancora = indice_da_ancora(&self.proposta.pavimentos);
        let elevacao_da_ancora = ancora.and_then(|a| self.proposta.pavimentos[a].elevacao);
        let nome_nivel = match ancora {
            Some(a)
                if self.estado_pavimentos.get(a).copied() == Some(EstadoItem::Aceito)
                    && !self.proposta.pavimentos[a].nome.trim().is_empty() =>
            {
                self.proposta.pavimentos[a].nome.clone()
            }
            _ => nome_nivel,
        };
        let elevacao_base = elevacao_da_ancora.unwrap_or(elevacao_nivel);
        let base_cota_a_definir = elevacao_da_ancora.is_none()
            && nivel_prop.is_some_and(|n| veio_do_perfil(&n.origem_dos_valores, "cota"));

        if let Some(np) = nivel_prop {
            coletar_a_definir(
                &format!("Nível {}", np.nome),
                &np.origem_dos_valores,
                &mut campos_a_definir,
            );
        }

        let nome_amb = if self.nome_ambiente.trim().is_empty() {
            "Planta importada".to_string()
        } else {
            self.nome_ambiente.clone()
        };

        let mut paredes_criadas = Vec::new();
        let mut aberturas_criadas = Vec::new();
        let mut comodos_criados = Vec::new();
        let mut mapa_comodos: BTreeMap<usize, Id<Comodo>> = BTreeMap::new();
        let mut pontos_criados = Vec::new();
        let mut desenho_referencia = None;
        let mut desenho_terreno = None;
        let mut aberturas_recusadas: Vec<usize> = Vec::new();
        let mut paredes_descartadas: Vec<usize> = Vec::new();
        let mut niveis_criados: Vec<Id<Nivel>> = Vec::new();
        let mut escadas_criadas: Vec<Id<Escada>> = Vec::new();
        let mut escadas_recusadas: Vec<usize> = Vec::new();
        let mut id_nivel_out = None;
        let mut id_amb_out = None;

        // I3: pavimentos aceitos viram `Nivel`; a elevação que não veio do desenho sai "A DEFINIR".
        let pavimentos_aceitos: Vec<usize> = (0..self.proposta.pavimentos.len())
            .filter(|&i| self.estado_pavimentos.get(i).copied() == Some(EstadoItem::Aceito))
            .collect();
        // I3/A2: elevação de cada pavimento, base incluso (índice = posição em `proposta.pavimentos`).
        // N4: só os aceitos e a âncora empilham a elevação; um pavimento recusado não sobe o de cima.
        let elevacoes: Vec<(f64, bool)> = {
            let entradas: Vec<(usize, (i32, Option<f64>))> = self
                .proposta
                .pavimentos
                .iter()
                .enumerate()
                .filter(|(i, _)| {
                    Some(*i) == ancora
                        || self.estado_pavimentos.get(*i).copied() == Some(EstadoItem::Aceito)
                })
                .map(|(i, p)| (i, (p.ordem, p.elevacao)))
                .collect();
            let valores: Vec<(i32, Option<f64>)> = entradas.iter().map(|(_, v)| *v).collect();
            let calculadas = elevacoes_dos_pavimentos(&valores, elevacao_base, pe_direito_nivel);
            let mut res = vec![(elevacao_base, false); self.proposta.pavimentos.len()];
            for ((i, _), valor) in entradas.iter().zip(calculadas) {
                res[*i] = valor;
            }
            res
        };

        let (_, registro) = projeto.transacao("Importar planta (DWG/DXF)", |tx| {
            let reconhecido = etiqueta_de_nome(tx, ETIQUETA_RECONHECIDO_DO_DWG, COR_RECONHECIDO);
            let mut etiquetas_nivel = vec![reconhecido];
            if base_cota_a_definir {
                etiquetas_nivel.push(etiqueta_de_nome(tx, ETIQUETA_A_DEFINIR_COTA, COR_A_DEFINIR));
            }
            if nivel_prop.is_some_and(|n| veio_do_perfil(&n.origem_dos_valores, "pe_direito")) {
                etiquetas_nivel.push(etiqueta_de_nome(
                    tx,
                    ETIQUETA_A_DEFINIR_PE_DIREITO,
                    COR_A_DEFINIR,
                ));
            }
            let ordem_nivel = tx.projeto().niveis().len() as u32;
            let id_nivel = tx.inserir(Nivel {
                nome: nome_nivel,
                elevacao: elevacao_base,
                pe_direito: pe_direito_nivel,
                ordem: ordem_nivel,
                etiquetas: etiquetas_nivel,
            });
            id_nivel_out = Some(id_nivel);

            let ordem_amb = tx.projeto().ambientes().len() as u32;
            // X4: o pé-direito do ambiente veio do perfil, então leva a mesma marca do nível.
            let mut etiquetas_amb = vec![reconhecido];
            if nivel_prop.is_some_and(|n| veio_do_perfil(&n.origem_dos_valores, "pe_direito")) {
                etiquetas_amb.push(etiqueta_de_nome(
                    tx,
                    ETIQUETA_A_DEFINIR_PE_DIREITO,
                    COR_A_DEFINIR,
                ));
            }
            let id_amb = tx.inserir(Ambiente {
                nome: nome_amb,
                pe_direito: pe_direito_nivel,
                ordem: ordem_amb,
                nivel: Some(id_nivel),
                etiquetas: etiquetas_amb,
                codigo: 0,
            });
            id_amb_out = Some(id_amb);

            // Nível de cada pavimento aceito. O Térreo (ordem 0) usa o nível já criado acima.
            let mut mapa_niveis: BTreeMap<usize, Id<Nivel>> = BTreeMap::new();
            let mut niveis_a_definir: BTreeSet<Id<Nivel>> = BTreeSet::new();
            if base_cota_a_definir {
                niveis_a_definir.insert(id_nivel);
            }
            if let Some(a) = ancora {
                mapa_niveis.insert(a, id_nivel);
            }
            let mut ordenados = pavimentos_aceitos.clone();
            ordenados.sort_by_key(|&i| self.proposta.pavimentos[i].ordem);
            for idx in ordenados {
                let pv = &self.proposta.pavimentos[idx];
                if Some(idx) == ancora {
                    continue;
                }
                let (cota, a_definir) = elevacoes
                    .get(idx)
                    .copied()
                    .unwrap_or((elevacao_base, false));
                let nome_pv = if pv.nome.trim().is_empty() {
                    format!("Pavimento {}", pv.ordem)
                } else {
                    pv.nome.clone()
                };
                let mut etiquetas_pv = vec![reconhecido];
                if a_definir {
                    etiquetas_pv.push(etiqueta_de_nome(tx, ETIQUETA_A_DEFINIR_COTA, COR_A_DEFINIR));
                }
                // O pé-direito de um pavimento sempre vem do perfil (o desenho não traz o dele).
                etiquetas_pv.push(etiqueta_de_nome(
                    tx,
                    ETIQUETA_A_DEFINIR_PE_DIREITO,
                    COR_A_DEFINIR,
                ));
                let ordem_pv = tx.projeto().niveis().len() as u32;
                let id_pv = tx.inserir(Nivel {
                    nome: nome_pv.clone(),
                    elevacao: cota,
                    pe_direito: pe_direito_nivel,
                    ordem: ordem_pv,
                    etiquetas: etiquetas_pv,
                });
                mapa_niveis.insert(idx, id_pv);
                niveis_criados.push(id_pv);
                if a_definir {
                    niveis_a_definir.insert(id_pv);
                    campos_a_definir.push(CampoADefinir {
                        objeto: format!("Nível {nome_pv}"),
                        campo: "cota".to_string(),
                    });
                }
                campos_a_definir.push(CampoADefinir {
                    objeto: format!("Nível {nome_pv}"),
                    campo: "pe_direito".to_string(),
                });
            }

            // A2: nível e deslocamento de um ponto pela ilha (pavimento) onde ele está. Fora de ilha
            // aceita, o item vai para o nível base, sem deslocamento.
            let zero = PontoPlanta::novo(0.0, 0.0);
            let desloc_ancora = ancora.map_or(zero, |a| {
                self.proposta.pavimentos[a].deslocamento_alinhamento
            });
            let destino_de = |ponto: PontoPlanta| -> (Id<Nivel>, PontoPlanta) {
                let pavs = &self.proposta.pavimentos;
                match pavimento_que_contem(pavs, ponto)
                    .and_then(|i| mapa_niveis.get(&i).map(|nivel| (i, *nivel)))
                {
                    Some((i, nivel)) => (
                        nivel,
                        subtrair(pavs[i].deslocamento_alinhamento, desloc_ancora),
                    ),
                    None => (id_nivel, zero),
                }
            };

            let mut mapa_paredes: BTreeMap<usize, Id<Parede>> = BTreeMap::new();
            for (idx, p) in self.proposta.paredes.iter().enumerate() {
                if self.estado_paredes.get(idx).copied() != Some(EstadoItem::Aceito) {
                    continue;
                }
                // S9: a parede de comprimento zero não entra no modelo (R2). Sai com aviso, e as outras
                // entram; a aplicação não é recusada por causa dela.
                if (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y)
                    <= COMPRIMENTO_ZERO_DA_PAREDE_MM
                {
                    paredes_descartadas.push(idx);
                    continue;
                }
                let mut etiquetas = vec![reconhecido];
                if veio_do_perfil(&p.origem_dos_valores, "altura") {
                    etiquetas.push(etiqueta_de_nome(
                        tx,
                        ETIQUETA_A_DEFINIR_ALTURA,
                        COR_A_DEFINIR,
                    ));
                }
                let (nivel_p, d) = destino_de(meio(p.inicio, p.fim));
                let id_p = tx.inserir(Parede {
                    ambiente: id_amb,
                    nivel: Some(nivel_p),
                    inicio: somar(p.inicio, d),
                    fim: somar(p.fim, d),
                    espessura: p.espessura,
                    altura: p.altura,
                    lado_referencia: p.lado_referencia,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: p.fase,
                    etiquetas,
                });
                mapa_paredes.insert(idx, id_p);
                paredes_criadas.push(id_p);
                coletar_a_definir(
                    &format!("Parede #{}", idx + 1),
                    &p.origem_dos_valores,
                    &mut campos_a_definir,
                );
            }

            // Vãos já aplicados nesta passada, por parede (para recusar sobreposição).
            let mut vaos_aplicados: Vec<(usize, f64, f64)> = Vec::new();
            for (idx, a) in self.proposta.aberturas.iter().enumerate() {
                if self.estado_aberturas.get(idx).copied() != Some(EstadoItem::Aceito) {
                    continue;
                }
                let Some(&id_parede) = mapa_paredes.get(&a.parede) else {
                    // A abertura de uma parede descartada fica de fora, como a recusada (vira dúvida).
                    if paredes_descartadas.contains(&a.parede) {
                        aberturas_recusadas.push(idx);
                    }
                    continue;
                };
                let Some(parede) = self.proposta.paredes.get(a.parede) else {
                    continue;
                };
                let comprimento =
                    (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y);
                let cabe =
                    a.posicao >= 0.0 && a.largura > 0.0 && a.posicao + a.largura <= comprimento;
                let alcanca = a.peitoril + a.altura <= parede.altura;
                let sobrepoe = vaos_aplicados.iter().any(|&(pa, p0, l0)| {
                    pa == a.parede && a.posicao < p0 + l0 && p0 < a.posicao + a.largura
                });
                if !cabe || !alcanca || sobrepoe {
                    aberturas_recusadas.push(idx);
                    continue;
                }
                vaos_aplicados.push((a.parede, a.posicao, a.largura));
                let mut etiquetas = vec![reconhecido];
                if veio_do_perfil(&a.origem_dos_valores, "altura") {
                    etiquetas.push(etiqueta_de_nome(
                        tx,
                        ETIQUETA_A_DEFINIR_ALTURA,
                        COR_A_DEFINIR,
                    ));
                }
                if veio_do_perfil(&a.origem_dos_valores, "peitoril") {
                    etiquetas.push(etiqueta_de_nome(
                        tx,
                        ETIQUETA_A_DEFINIR_PEITORIL,
                        COR_A_DEFINIR,
                    ));
                }
                let id_a = tx.inserir(Abertura {
                    parede: id_parede,
                    tipo: a.tipo,
                    posicao: a.posicao,
                    largura: a.largura,
                    altura: a.altura,
                    peitoril: a.peitoril,
                    sentido: a.sentido,
                    fase: a.fase,
                    etiquetas,
                    detalhe: None,
                });
                aberturas_criadas.push(id_a);
                coletar_a_definir(
                    &format!("Abertura #{}", idx + 1),
                    &a.origem_dos_valores,
                    &mut campos_a_definir,
                );
            }

            for (idx, c) in self.proposta.comodos.iter().enumerate() {
                if self.estado_comodos.get(idx).copied() != Some(EstadoItem::Aceito) {
                    continue;
                }
                if c.contorno.len() < 3 {
                    continue;
                }
                let (nivel_c, d) = destino_de(centroide(&c.contorno));
                let id_c = tx.inserir(Comodo {
                    nome: c.nome.clone(),
                    nivel: nivel_c,
                    ambiente: Some(id_amb),
                    contorno: c.contorno.iter().map(|q| somar(*q, d)).collect(),
                    pe_direito: c.pe_direito,
                    etiquetas: vec![reconhecido],
                    medidas_travadas: Vec::new(),
                });
                mapa_comodos.insert(idx, id_c);
                comodos_criados.push(id_c);
                coletar_a_definir(
                    &format!("Cômodo {}", c.nome),
                    &c.origem_dos_valores,
                    &mut campos_a_definir,
                );
            }

            for (idx, pt) in self.proposta.pontos.iter().enumerate() {
                if self.estado_pontos.get(idx).copied() != Some(EstadoItem::Aceito) {
                    continue;
                }
                let d_ponto = destino_de(pt.ponto).1;
                let apoio = match pt.apoio {
                    TipoApoioProposto::Parede => {
                        let Some(pi) = pt.parede.and_then(|i| mapa_paredes.get(&i).copied()) else {
                            continue;
                        };
                        ApoioDoPonto::Parede {
                            parede: pi,
                            posicao: pt.posicao_na_parede.unwrap_or(0.0),
                            lado_referencia: pt.lado_referencia,
                        }
                    }
                    TipoApoioProposto::Forro => {
                        let Some(ci) = pt.comodo.and_then(|i| mapa_comodos.get(&i).copied()) else {
                            continue;
                        };
                        ApoioDoPonto::Forro {
                            comodo: ci,
                            ponto: somar(pt.ponto, d_ponto),
                        }
                    }
                    TipoApoioProposto::Piso => {
                        let Some(ci) = pt.comodo.and_then(|i| mapa_comodos.get(&i).copied()) else {
                            continue;
                        };
                        ApoioDoPonto::Piso {
                            comodo: ci,
                            ponto: somar(pt.ponto, d_ponto),
                        }
                    }
                    TipoApoioProposto::Solto => continue,
                };
                let altura_max = match apoio {
                    ApoioDoPonto::Parede { parede, .. } => tx
                        .projeto()
                        .obter(parede)
                        .map(|p| p.altura)
                        .unwrap_or(pe_direito_nivel),
                    ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. } => tx
                        .projeto()
                        .obter(comodo)
                        .and_then(|c| c.pe_direito)
                        .unwrap_or(pe_direito_nivel),
                };
                let altura = pt
                    .altura
                    .filter(|&h| h.is_finite() && h >= 0.0 && h <= altura_max);
                let id_pt = tx.inserir(Ponto {
                    tipo: pt.tipo,
                    apoio,
                    altura,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: vec![reconhecido],
                });
                pontos_criados.push(id_pt);
            }

            // I3: escadas aceitas. Sem nível de saída e de chegada que a aplicação aceite, a escada
            // fica de fora (é recusada, não quebra a transação).
            let nivel_do = |idx: usize| -> Option<Id<Nivel>> {
                if self.proposta.pavimentos.is_empty() {
                    (idx == 0).then_some(id_nivel)
                } else {
                    mapa_niveis.get(&idx).copied()
                }
            };
            for (idx, e) in self.proposta.escadas.iter().enumerate() {
                if self.estado_escadas.get(idx).copied() != Some(EstadoItem::Aceito) {
                    continue;
                }
                let saida = nivel_do(e.nivel_saida);
                // B5/N5: com pavimentos, a chegada é sempre o pavimento logo acima da saída pela
                // ordem que a pessoa confirmou, mesmo quando o reconhecimento não achou uma.
                let chegada = if self.proposta.pavimentos.is_empty() {
                    e.nivel_chegada.and_then(nivel_do)
                } else {
                    proximo_pavimento_acima(&self.proposta.pavimentos, e.nivel_saida)
                        .and_then(nivel_do)
                };
                let d_escada = destino_de(inicio_do_caminho(&e.caminho)).1;
                let (Some(saida), Some(chegada)) = (saida, chegada) else {
                    escadas_recusadas.push(idx);
                    continue;
                };
                let cota = |id: Id<Nivel>| tx.projeto().niveis().obter(id).map(|n| n.elevacao);
                let sobe = matches!((cota(saida), cota(chegada)), (Some(a), Some(b)) if b > a);
                if saida == chegada || !sobe || !escada_dentro_das_faixas(e) {
                    escadas_recusadas.push(idx);
                    continue;
                }
                let mut etiquetas = vec![reconhecido];
                if niveis_a_definir.contains(&saida) || niveis_a_definir.contains(&chegada) {
                    etiquetas.push(etiqueta_de_nome(
                        tx,
                        ETIQUETA_A_DEFINIR_NIVEL,
                        COR_A_DEFINIR,
                    ));
                }
                let tem_patamar = !matches!(e.caminho, CaminhoDaEscada::Reta { .. });
                if tem_patamar && veio_do_perfil(&e.origem_dos_valores, "patamar") {
                    etiquetas.push(etiqueta_de_nome(
                        tx,
                        ETIQUETA_A_DEFINIR_PATAMAR,
                        COR_A_DEFINIR,
                    ));
                    campos_a_definir.push(CampoADefinir {
                        objeto: format!("Escada #{}", idx + 1),
                        campo: "patamar".to_string(),
                    });
                }
                if niveis_a_definir.contains(&saida) || niveis_a_definir.contains(&chegada) {
                    campos_a_definir.push(CampoADefinir {
                        objeto: format!("Escada #{}", idx + 1),
                        campo: "nível".to_string(),
                    });
                }
                let id_esc = tx.inserir(Escada {
                    nivel_saida: saida,
                    nivel_chegada: chegada,
                    caminho: transladar_caminho(&e.caminho, d_escada),
                    largura: e.largura,
                    degraus: e.degraus,
                    tipo: e.tipo,
                    fase: Fase::Existente,
                    etiquetas,
                });
                escadas_criadas.push(id_esc);
            }

            if let Some(doc_ref) = doc_referencia {
                let id_des = tx.inserir(Desenho2D {
                    dono: DonoDesenho::Ambiente { ambiente: id_amb },
                    nome: "Referência DWG".to_string(),
                    documento: doc_ref,
                    origem: modelo::OrigemDesenho::Livre,
                });
                desenho_referencia = Some(id_des);
            }

            if let Some(terreno) = &self.proposta.terreno {
                let doc_ter = montar_documento_terreno(terreno);
                let id_ter = tx.inserir(Desenho2D {
                    dono: DonoDesenho::Ambiente { ambiente: id_amb },
                    nome: "Referência Terreno".to_string(),
                    documento: doc_ter,
                    origem: modelo::OrigemDesenho::Livre,
                });
                desenho_terreno = Some(id_ter);
            }

            Ok(())
        })?;

        Ok((
            ResumoAplicacao {
                nivel: id_nivel_out.expect("nivel criado na transacao"),
                ambiente: id_amb_out.expect("ambiente criado na transacao"),
                paredes_criadas,
                aberturas_criadas,
                comodos_criados,
                pontos_criados,
                desenho_referencia,
                desenho_terreno,
                duvidas_deixadas_de_fora,
                campos_a_definir,
                aberturas_recusadas,
                paredes_descartadas,
                niveis_criados,
                escadas_criadas,
                escadas_recusadas,
            },
            registro,
        ))
    }
}

/// Tira `camada` de todas as listas de classe do perfil e a põe na lista de `nova_classe`.
fn reclassificar_no_perfil(
    perfil: &mut PerfilDeReconhecimento,
    camada: &str,
    nova_classe: ClasseCamada,
) {
    let norm = normalizar_identificador(camada);
    let remover_de = |lista: &mut Vec<String>| {
        lista.retain(|p| normalizar_identificador(p) != norm);
    };
    remover_de(&mut perfil.camadas_parede);
    remover_de(&mut perfil.camadas_porta);
    remover_de(&mut perfil.camadas_janela);
    remover_de(&mut perfil.camadas_ignorar);

    match nova_classe {
        ClasseCamada::Parede => perfil.camadas_parede.push(camada.to_string()),
        ClasseCamada::Porta => perfil.camadas_porta.push(camada.to_string()),
        ClasseCamada::Janela => perfil.camadas_janela.push(camada.to_string()),
        ClasseCamada::Ignorar => perfil.camadas_ignorar.push(camada.to_string()),
        ClasseCamada::Desconhecida => {}
    }
}

/// Estados iniciais de todos os itens da proposta (`Certo` = aceito, `Duvida` = pendente).
struct Estados {
    paredes: Vec<EstadoItem>,
    aberturas: Vec<EstadoItem>,
    comodos: Vec<EstadoItem>,
    escadas: Vec<EstadoItem>,
    pontos: Vec<EstadoItem>,
    pavimentos: Vec<EstadoItem>,
}

fn estados_da_proposta(p: &Proposta) -> Estados {
    Estados {
        paredes: p
            .paredes
            .iter()
            .map(|x| estado_inicial(x.certeza))
            .collect(),
        aberturas: p
            .aberturas
            .iter()
            .map(|x| estado_inicial(x.certeza))
            .collect(),
        comodos: p
            .comodos
            .iter()
            .map(|x| estado_inicial(x.certeza))
            .collect(),
        escadas: p
            .escadas
            .iter()
            .map(|x| estado_inicial(x.certeza))
            .collect(),
        pontos: p.pontos.iter().map(|x| estado_inicial(x.certeza)).collect(),
        pavimentos: p
            .pavimentos
            .iter()
            .map(|x| estado_inicial(x.certeza))
            .collect(),
    }
}

/// Elevação de cada pavimento, com a marca "A DEFINIR" (`true`) quando ela não veio do desenho.
/// Entrada: `(ordem, elevação)` de cada pavimento; saída na mesma ordem. A referência é o Térreo
/// (ordem 0) ou, sem ele, o pavimento de menor ordem (A2), que fica em `cota_terreo`. Acima dele,
/// cada nível sem elevação fica um pé-direito do perfil acima do que está abaixo; abaixo dele, um
/// pé-direito abaixo do que está acima.
pub fn elevacoes_dos_pavimentos(
    pavimentos: &[(i32, Option<f64>)],
    cota_terreo: f64,
    pe_direito: f64,
) -> Vec<(f64, bool)> {
    let mut res = vec![(cota_terreo, false); pavimentos.len()];
    let Some(ancora) = ordem_da_ancora(pavimentos.iter().map(|p| p.0)) else {
        return res;
    };
    let mut ordem_crescente: Vec<usize> = (0..pavimentos.len()).collect();
    ordem_crescente.sort_by_key(|&i| pavimentos[i].0);

    let mut ultimo = cota_terreo;
    for &i in ordem_crescente
        .iter()
        .filter(|&&i| pavimentos[i].0 > ancora)
    {
        let (e, a_definir) = match pavimentos[i].1 {
            Some(v) => (v, false),
            None => (ultimo + pe_direito, true),
        };
        res[i] = (e, a_definir);
        ultimo = e;
    }

    let mut ultimo = cota_terreo;
    for &i in ordem_crescente
        .iter()
        .rev()
        .filter(|&&i| pavimentos[i].0 < ancora)
    {
        let (e, a_definir) = match pavimentos[i].1 {
            Some(v) => (v, false),
            None => (ultimo - pe_direito, true),
        };
        res[i] = (e, a_definir);
        ultimo = e;
    }
    res
}

/// A2: ordem do pavimento base: 0 quando há Térreo, senão a menor ordem.
fn ordem_da_ancora(ordens: impl Iterator<Item = i32> + Clone) -> Option<i32> {
    if ordens.clone().any(|o| o == 0) {
        Some(0)
    } else {
        ordens.min()
    }
}

/// A2: índice do pavimento base em `pavimentos` (o de ordem da [`ordem_da_ancora`]).
fn indice_da_ancora(pavimentos: &[PavimentoProposto]) -> Option<usize> {
    let ordem = ordem_da_ancora(pavimentos.iter().map(|p| p.ordem))?;
    pavimentos.iter().position(|p| p.ordem == ordem)
}

/// A2: pavimento (ilha) que contém `ponto`: entre as caixas que o cobrem, a de menor área.
fn pavimento_que_contem(pavimentos: &[PavimentoProposto], ponto: PontoPlanta) -> Option<usize> {
    const FOLGA_MM: f64 = 1.0;
    pavimentos
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let (x0, y0, x1, y1) = caixa_de(&p.contorno)?;
            let dentro = ponto.x >= x0 - FOLGA_MM
                && ponto.x <= x1 + FOLGA_MM
                && ponto.y >= y0 - FOLGA_MM
                && ponto.y <= y1 + FOLGA_MM;
            dentro.then_some((i, (x1 - x0) * (y1 - y0)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// A2: pavimento de ordem imediatamente acima da de `saida`, pela ordem atual da lista.
fn proximo_pavimento_acima(pavimentos: &[PavimentoProposto], saida: usize) -> Option<usize> {
    let ordem = pavimentos.get(saida)?.ordem;
    pavimentos
        .iter()
        .enumerate()
        .filter(|(_, p)| p.ordem > ordem)
        .min_by_key(|(_, p)| p.ordem)
        .map(|(i, _)| i)
}

fn caixa_de(pontos: &[PontoPlanta]) -> Option<(f64, f64, f64, f64)> {
    let primeiro = pontos.first()?;
    Some(pontos.iter().fold(
        (primeiro.x, primeiro.y, primeiro.x, primeiro.y),
        |(x0, y0, x1, y1), q| (x0.min(q.x), y0.min(q.y), x1.max(q.x), y1.max(q.y)),
    ))
}

fn centroide(pontos: &[PontoPlanta]) -> PontoPlanta {
    let n = pontos.len().max(1) as f64;
    let (sx, sy) = pontos
        .iter()
        .fold((0.0, 0.0), |(a, b), q| (a + q.x, b + q.y));
    PontoPlanta::novo(sx / n, sy / n)
}

fn meio(a: PontoPlanta, b: PontoPlanta) -> PontoPlanta {
    PontoPlanta::novo((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

fn somar(p: PontoPlanta, d: PontoPlanta) -> PontoPlanta {
    PontoPlanta::novo(p.x + d.x, p.y + d.y)
}

fn subtrair(a: PontoPlanta, b: PontoPlanta) -> PontoPlanta {
    PontoPlanta::novo(a.x - b.x, a.y - b.y)
}

fn inicio_do_caminho(c: &CaminhoDaEscada) -> PontoPlanta {
    match c {
        CaminhoDaEscada::Reta { inicio, .. }
        | CaminhoDaEscada::EmL { inicio, .. }
        | CaminhoDaEscada::EmU { inicio, .. } => *inicio,
    }
}

/// A2: leva o traçado de uma escada pelo deslocamento de alinhamento da ilha dela.
fn transladar_caminho(c: &CaminhoDaEscada, d: PontoPlanta) -> CaminhoDaEscada {
    let t = |p: &PontoPlanta| somar(*p, d);
    match c {
        CaminhoDaEscada::Reta { inicio, fim } => CaminhoDaEscada::Reta {
            inicio: t(inicio),
            fim: t(fim),
        },
        CaminhoDaEscada::EmL {
            inicio,
            canto,
            fim,
            patamar,
        } => CaminhoDaEscada::EmL {
            inicio: t(inicio),
            canto: t(canto),
            fim: t(fim),
            patamar: *patamar,
        },
        CaminhoDaEscada::EmU {
            inicio,
            canto1,
            canto2,
            fim,
            patamar,
        } => CaminhoDaEscada::EmU {
            inicio: t(inicio),
            canto1: t(canto1),
            canto2: t(canto2),
            fim: t(fim),
            patamar: *patamar,
        },
    }
}

/// Escada que cabe nas faixas do modelo (largura, degraus e patamar) e tem caminho com
/// comprimento. A ordem dos níveis é conferida na aplicação.
fn escada_dentro_das_faixas(e: &EscadaProposta) -> bool {
    let patamar_ok = match e.caminho {
        CaminhoDaEscada::Reta { .. } => true,
        CaminhoDaEscada::EmL { patamar, .. } | CaminhoDaEscada::EmU { patamar, .. } => {
            (600.0..=5000.0).contains(&patamar)
        }
    };
    (600.0..=5000.0).contains(&e.largura)
        && (2..=60).contains(&e.degraus)
        && patamar_ok
        && e.caminho.comprimento_util() > 1e-6
}

/// Se o valor do campo veio do padrão do perfil (sem texto de medida no desenho): fica marcado
/// "A DEFINIR" no objeto até o usuário confirmar.
fn veio_do_perfil(origens: &BTreeMap<String, OrigemValor>, campo: &str) -> bool {
    origens.get(campo) == Some(&OrigemValor::Perfil)
}

/// Id da etiqueta de nome `nome`: a que já existe no projeto ou uma nova, criada na própria
/// transação (assim uma marca não se duplica nem entre objetos da mesma aplicação).
fn etiqueta_de_nome(tx: &mut Tx<'_>, nome: &str, cor: [u8; 3]) -> Id<Etiqueta> {
    let existente = tx
        .projeto()
        .etiquetas()
        .iter()
        .find(|(_, e)| e.nome == nome)
        .map(|(id, _)| id);
    existente.unwrap_or_else(|| {
        tx.inserir(Etiqueta {
            nome: nome.to_string(),
            cor,
            visivel: false,
        })
    })
}

fn estado_inicial(certeza: Certeza) -> EstadoItem {
    match certeza {
        Certeza::Certo => EstadoItem::Aceito,
        Certeza::Duvida => EstadoItem::Pendente,
    }
}

fn coletar_a_definir(
    objeto: &str,
    origens: &BTreeMap<String, OrigemValor>,
    saida: &mut Vec<CampoADefinir>,
) {
    for (campo, &origem) in origens {
        if origem == OrigemValor::Perfil {
            saida.push(CampoADefinir {
                objeto: objeto.to_string(),
                campo: campo.clone(),
            });
        }
    }
}

/// Cria uma cópia do documento original com todas as entidades colocadas na camada travada
/// `AX-REF-DWG` (cor cinza 8) para ficar como referência visual no projeto.
fn montar_documento_referencia(original: &Documento2D) -> Documento2D {
    let mut doc = original.clone();
    let mut cam_ref = Camada::nova(CAMADA_REFERENCIA_DWG);
    cam_ref.cor = 8; // cinza
    cam_ref.travada = true;
    cam_ref.ligada = true;
    cam_ref.congelada = false;

    doc.camadas.retain(|c| {
        normalizar_identificador(&c.nome) != normalizar_identificador(CAMADA_REFERENCIA_DWG)
    });
    doc.camadas.push(cam_ref);

    for ent in &mut doc.modelo {
        ent.comuns.camada = CAMADA_REFERENCIA_DWG.to_string();
    }
    doc
}

/// Monta o documento de referência do terreno/lote na camada travada `AX-REF-TERRENO` com o
/// contorno fechado e os textos de rua/confrontação (regra TER-01).
fn montar_documento_terreno(terreno: &TerrenoProposto) -> Documento2D {
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    let mut cam = Camada::nova(CAMADA_REFERENCIA_TERRENO);
    cam.cor = 3; // verde
    cam.travada = true;
    cam.ligada = true;
    cam.congelada = false;
    doc.camadas.push(cam);

    let mut poli = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for pt in &terreno.contorno {
        poli.acrescentar(pt.x, pt.y, 0.0);
    }
    doc.modelo.push(Entidade2D {
        id: Id::novo(),
        comuns: Propriedades {
            camada: CAMADA_REFERENCIA_TERRENO.to_string(),
            ..Propriedades::default()
        },
        forma: Forma2D::Polilinha(poli),
    });

    for (pos, texto) in &terreno.textos_confrontacao {
        doc.modelo.push(Entidade2D {
            id: Id::novo(),
            comuns: Propriedades {
                camada: CAMADA_REFERENCIA_TERRENO.to_string(),
                ..Propriedades::default()
            },
            forma: Forma2D::Texto(Texto {
                posicao: Vetor3D::novo(pos.x, pos.y, 0.0),
                altura: 200.0,
                valor: texto.clone(),
                ..Texto::default()
            }),
        });
    }
    doc
}
