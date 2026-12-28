//! A cena como a vista 3D e o editor a enxergam: uma lista de objetos selecionáveis, cada um
//! com malha de triângulos e arestas **em coordenadas do mundo, em `f64`** (milímetros,
//! Z para cima).
//!
//! Monta a partir de um [`Projeto`]: cada chapa vira uma caixa (a posição do móvel composta
//! com a da chapa) e cada decoração importada ([`ObjetoMalha`]) vira uma malha. As cenas
//! importadas não ficam no projeto (o `modelo` só guarda o [`Recurso`]); quem chama passa as
//! cenas lidas por recurso.
//!
//! Cada objeto recebe um **id numérico** (`u32`, a partir de 1; 0 é "nada") que é a cor do
//! pixel na imagem de id. [`ReferenciaObjeto`] diz de que objeto do projeto ele veio.
//!
//! Cada triângulo tem uma **cor** (usada pelos modos de modelagem e pelo Maquete) e, opcional,
//! um **índice de aparência** ([`IdAparencia`]) numa tabela da cena ([`CenaVista::aparencias`]).
//! A aparência é o material metal-rugosidade (o modelo PBR do glTF) que o modo Realista usa. Quem
//! não preenche aparências continua funcionando: o índice 0 quer dizer "só a cor".
//!
//! **Texturas** (modo Realista): cada [`Aparencia`] pode apontar para uma [`TexturaCena`] da tabela
//! [`CenaVista::texturas`] (gerada por código ou foto do catálogo). Os **UV** vão **em mm** na malha
//! ([`MalhaMundo::uvs`]) e a GPU divide pelo tamanho físico da textura; com isso a escala é real e o
//! **veio** segue o [`Veio`] da chapa (ver [`MalhaMundo::caixa_orientada_veio`]). Malha sem UV usa
//! projeção por caixa (o eixo dominante da normal). O sombreado é por face.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use importador::Cena as CenaImportada;
use modelo::{
    Abertura, Chapa, Id, LadoReferencia, Material, Medida, Movel, ObjetoMalha, Papel, Parede,
    ParteDaMalha, PerfilPilar, Projeto, Recurso, Transformacao, Usinagem,
};

use crate::matematica::{Caixa3, V3};
use crate::realista::texturas::{ImagemDoCatalogo, TexturaCena};

mod contorno;
mod geometria_da_obra;
mod importada;
mod malha;
mod materiais;
mod tipos;

pub use importada::{
    ParteImportada, PartesEmQuarentena, PartesOcultas, caixa_da_decoracao,
    caixa_p99_no_espaco_da_vista, cena_vista_de_importada, impressao_confere, impressao_da_parte,
    partes_da_importada, partes_em_quarentena_validas, partes_ocultas_validas,
    posicao_do_modelo_livre, rotacao_do_eixo_para_cima,
};
pub use malha::{ANGULO_ARESTA_GRAUS, EixoLocal, MalhaMundo, TrianguloDeSopa, projecao_por_caixa};
pub use materiais::{
    ChavesDasTexturas, ImagensDoCatalogo, cor_na_cena, padrao_pelo_nome, preparar_cores_das_fotos,
    tamanho_padrao_da_foto,
};
pub use tipos::{
    Aparencia, CenasImportadas, ChaveCena, FerragemDesenhadaNaCena, FerragemNaCena, GrupoInterno,
    IdAparencia, MalhaDoModeloLivre, MalhasDoModeloLivre, PapelIa, RUGOSIDADE_PADRAO_CHAPA,
    RUGOSIDADE_PADRAO_DECORACAO, ReferenciaObjeto, TipoIa, VeioAparencia, VersaoDoRecurso,
};

pub(crate) use geometria_da_obra::malha_laje;

use contorno::{
    LadoDaFrente, lado_da_frente, retangulos_como_poligonos, sobre_o_trecho_com_folga,
    subtrair_de_placas, triangulos_da_face_larga,
};
use geometria_da_obra::{malha_cilindro, malha_da_esquadria, recortes_da_parede};
use importada::{
    TrechoDeNo, grupos_internos, malha_da_decoracao, pecas_dos_trechos, transformar_malha,
    transformar_malha_no_lugar,
};
use materiais::{
    COR_METAL, COR_PADRAO_ESTRUTURA, COR_PADRAO_PAREDE, RUGOSIDADE_PADRAO_PAREDE,
    aparencia_do_material, chave_da_imagem, cor_da_montagem,
};

#[cfg(test)]
use crate::matematica::{cruz, dot, normalizar, subtrair};
#[cfg(test)]
use crate::realista::texturas::fnv1a64;
#[cfg(test)]
use contorno::{arestas_de, sobre_o_trecho};
#[cfg(test)]
use importada::{grupos_internos_e_pares, nome_da_peca};
#[cfg(test)]
use malha::MontadorDeMalha;
#[cfg(test)]
use materiais::{COR_PADRAO_CHAPA, cor_de_nome, cor_do_material, mapas_da_foto, texturas_sem_cor};
#[cfg(test)]
use modelo::{ImpressaoDaParte, PadraoMaterial, Pilar, PontoPlanta, TipoMaterial, Veio, Viga};

/// Índice de uma malha-base compartilhada em [`CenaVista::malhas_base`] (instanciamento GPU).
pub type IdMalhaBase = u32;

/// Referência de instância de uma decoração à sua malha-base em [`CenaVista::malhas_base`].
///
/// Quando presente em [`ObjetoVista::instancia`] e duas ou mais decorações ativas apontam para a
/// mesma `base`, o renderizador GPU sobe a malha-base uma única vez e desenha todas as cópias por
/// instanciamento (uma matriz por cópia). Chapas de móveis nunca usam instanciamento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanciaDeMalha {
    /// Índice em [`CenaVista::malhas_base`].
    pub base: IdMalhaBase,
    /// Transformação rígida do espaço local da malha-base para o mundo (mm).
    pub transformacao: Transformacao,
}

/// Uma peça (um nó do arquivo) de uma decoração importada: o nome e os triângulos dela na malha do objeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PecaDoObjeto {
    /// O nome do nó ou, se ele não tem, o do primeiro pai com nome. Vazio se nenhum tem.
    pub nome: String,
    pub triangulos: Range<u32>,
}

/// Um objeto selecionável da cena.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetoVista {
    /// Id numérico (a partir de 1) = cor na imagem de id.
    pub id: u32,
    pub referencia: ReferenciaObjeto,
    pub nome: String,
    pub malha: MalhaMundo,
    pub caixa: Caixa3,
    /// Grupo e tipo para os passes da IA; `None` = a regra padrão pela [`ReferenciaObjeto`] (uma
    /// chapa é uma peça de móvel, uma decoração é uma decoração de grupo próprio).
    pub papel: Option<PapelIa>,
    /// Medidas **reais** da peça, em mm, no sistema local dela: chapa = `[comprimento, largura,
    /// espessura]`. `None` = só vale a caixa do mundo ([`caixa`](Self::caixa)).
    pub dimensoes_mm: Option<[f64; 3]>,
    /// A chapa que "carrega" o objeto, quando ele se move ou se oculta junto com ela (o puxador e
    /// o desenho da dobradiça com a porta, o da corrediça com a lateral da gaveta; ver
    /// [`CenaVista::acrescentar_ferragens_desenhadas`]). `None` nos outros objetos. Campo próprio,
    /// e não um mapa na cena, porque o `filtrada` copia os objetos com o campo sem renumerar nada.
    pub portadora: Option<Id<Chapa>>,
    /// Malha-base e transformação local → mundo quando o objeto é uma decoração que pode ser
    /// instanciada na GPU. `None` para chapas, ferragens ou objetos sem malha-base compartilhada.
    /// A regra das cópias está em [`CenaVista::malhas_base`].
    pub instancia: Option<InstanciaDeMalha>,
    /// As arestas soltas da malha (pares de índices em `malha.posicoes`), só de modelo livre: a linha sem face que
    /// o Sombreado e o Realista desenham e que o clique por fora pega. Vazio nos outros objetos.
    pub soltas: Vec<[u32; 2]>,
    /// Quanto (mm) os vértices **montados para a GPU** saem do lugar, na direção da normal de cada
    /// triângulo; 0 = nenhum. Só lê este campo quem monta vértices para a placa de vídeo e para o Realista
    /// (a BVH da luz indireta, pela cópia de [`crate::montagem::cena_do_desenho`]). A malha fica exata: a
    /// medida, a vista 2D do corte, a fita, a seleção por raio, a caixa e a exportação usam a malha. Hoje só a
    /// face "A demolir" usa (2 mm), para não piscar sobre a face nova (ver [`crate::reforma`]).
    pub afastamento_do_desenho_mm: f64,
    /// Dica para o desenho: as cópias rígidas de trechos desta malha (ver [`GrupoInterno`]). O desenho
    /// confere cada cópia antes de usar. Vazio em quem não é decoração de cópia única.
    pub grupos_internos: Vec<GrupoInterno>,
    /// As peças de uma decoração importada, em ordem, cobrindo a malha inteira; vazio nos outros objetos.
    /// Só o teto de triângulos usa: as cópias do mesmo modelo dividem a lista.
    pub pecas: Arc<[PecaDoObjeto]>,
}

/// Todos os objetos desenháveis. O id de cada um é a posição na lista mais 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CenaVista {
    pub objetos: Vec<ObjetoVista>,
    /// Tabela de aparências: o [`IdAparencia`] `n` (a partir de 1) é `aparencias[n - 1]`.
    pub aparencias: Vec<Aparencia>,
    /// Texturas (geradas ou fotos), indexadas por [`Aparencia::textura_cor`].
    pub texturas: Vec<TexturaCena>,
    /// Medidas reais de cada grupo ([`PapelIa::grupo`]) no sistema do próprio grupo, em mm:
    /// `[largura (X), profundidade (Y), altura (Z)]`. Um móvel girado no ambiente tem as medidas
    /// dele, não as da caixa do mundo. Grupo ausente: vale a caixa do mundo das peças dele.
    pub dimensoes_dos_grupos: BTreeMap<String, [f64; 3]>,
    /// Malhas-base de decorações no espaço local (mm), referenciadas por
    /// [`ObjetoVista::instancia`] para instanciamento na GPU. `CenaVista::montar` só registra a
    /// malha-base com 2 ou mais cópias; [`filtrada`](Self::filtrada) e o teto de triângulos copiam
    /// as bases e podem deixar 1 ou nenhuma cópia, por isso quem desenha confere a quantidade.
    pub malhas_base: Vec<MalhaMundo>,
}

impl CenaVista {
    /// Cena vazia.
    pub fn vazia() -> Self {
        Self::default()
    }

    /// Cópia da cena sem as decorações indicadas (mantendo os ids dos demais objetos).
    /// Usado pelo fusível do render e pela exportação sem alterar o projeto.
    pub fn sem_decoracoes(&self, excluidas: &BTreeSet<Id<ObjetoMalha>>) -> Self {
        if excluidas.is_empty() {
            return self.clone();
        }
        // Pela `filtrada`: os ids renumeram (1..n), como a cena que a GPU e a imagem esperam.
        self.filtrada(|o| match o.referencia {
            ReferenciaObjeto::Decoracao { malha } => !excluidas.contains(&malha),
            _ => true,
        })
    }

    /// Cópia da cena sem os objetos cujos `id`s estão em `excluidos` (os ids da cena **antes** desta
    /// chamada). Renumera os ids como [`filtrada`](Self::filtrada): quem encadear outra filtragem
    /// por `id` tem de usar os ids da cena original, antes de qualquer uma delas.
    pub fn sem_objetos_ids(&self, excluidos: &BTreeSet<u32>) -> Self {
        if excluidos.is_empty() {
            return self.clone();
        }
        self.filtrada(|o| !excluidos.contains(&o.id))
    }

    /// Procura um objeto pelo `id` numérico usado na BVH (`TrianguloBvh::objeto`).
    pub fn objeto_por_id(&self, id: u32) -> Option<&ObjetoVista> {
        self.objetos.iter().find(|o| o.id == id)
    }

    /// Acrescenta um objeto e devolve o id dado a ele.
    pub fn adicionar(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        malha: MalhaMundo,
    ) -> u32 {
        let id = self.objetos.len() as u32 + 1;
        let caixa = malha.caixa();
        self.objetos.push(ObjetoVista {
            id,
            referencia,
            nome,
            malha,
            caixa,
            papel: None,
            dimensoes_mm: None,
            portadora: None,
            instancia: None,
            soltas: Vec::new(),
            afastamento_do_desenho_mm: 0.0,
            grupos_internos: Vec::new(),
            pecas: Arc::default(),
        });
        id
    }

    /// Acrescenta uma decoração que aparece **uma vez só** na cena: a malha local (mm) entra no
    /// objeto já posicionada por `transformacao` (local → mundo), sem clonar, e nada vai para
    /// [`malhas_base`](Self::malhas_base). Por isso o objeto fica sem [`ObjetoVista::instancia`].
    /// `grupos` são as cópias internas (ver [`GrupoInterno`]); só esta função os guarda.
    pub fn adicionar_decoracao_unica(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        mut malha_local: MalhaMundo,
        transformacao: &Transformacao,
        grupos: Vec<GrupoInterno>,
    ) -> u32 {
        transformar_malha_no_lugar(&mut malha_local, transformacao);
        let id = self.adicionar(referencia, nome, malha_local);
        if let Some(o) = self.objetos.last_mut() {
            o.grupos_internos = grupos;
        }
        id
    }

    /// Registra uma malha-base no espaço local (mm) para compartilhamento entre instâncias de
    /// decoração na GPU e devolve o [`IdMalhaBase`] dela.
    pub fn registrar_malha_base(&mut self, malha: MalhaMundo) -> IdMalhaBase {
        let id = self.malhas_base.len() as IdMalhaBase;
        self.malhas_base.push(malha);
        id
    }

    /// Acrescenta uma decoração instanciada a partir de uma malha-base já registrada em
    /// [`malhas_base`](Self::malhas_base), posicionada por `transformacao` (local → mundo, mm).
    ///
    /// A malha em coordenadas do mundo continua preenchida em [`ObjetoVista::malha`] para os
    /// consumidores da CPU (seleção por raio, BVH da luz indireta, simplificação e teto de
    /// triângulos), enquanto o renderizador GPU usa a malha-base compartilhada + matriz de
    /// instância quando há duas ou mais cópias ativas da mesma base.
    pub fn adicionar_instancia_decoracao(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        base: IdMalhaBase,
        transformacao: Transformacao,
    ) -> u32 {
        let malha = self
            .malhas_base
            .get(base as usize)
            .map(|m| transformar_malha(m, &transformacao))
            .unwrap_or_default();
        let id = self.objetos.len() as u32 + 1;
        let caixa = malha.caixa();
        self.objetos.push(ObjetoVista {
            id,
            referencia,
            nome,
            malha,
            caixa,
            papel: None,
            dimensoes_mm: None,
            portadora: None,
            instancia: Some(InstanciaDeMalha {
                base,
                transformacao,
            }),
            soltas: Vec::new(),
            afastamento_do_desenho_mm: 0.0,
            grupos_internos: Vec::new(),
            pecas: Arc::default(),
        });
        id
    }

    /// Acrescenta o desenho 3D das ferragens: cada desenho vira um objeto próprio
    /// ([`ReferenciaObjeto::FerragemDesenhada`]), com a aparência metálica das ferragens,
    /// levado ao mundo pela posição do móvel. Ele entra no grupo das chapas do móvel e como peça
    /// de móvel para os passes da IA (`TipoIa::Chapa`), e guarda a chapa portadora. Desenho de
    /// ferragem de móvel que não está no projeto, ou sem triângulos, é ignorado.
    pub fn acrescentar_ferragens_desenhadas(
        &mut self,
        projeto: &Projeto,
        desenhos: &[FerragemDesenhadaNaCena],
    ) {
        if desenhos.is_empty() {
            return;
        }
        let aparencia = self.aparencia_metal();
        let cor = [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255];
        for d in desenhos {
            let Some(movel) = projeto.obter(d.movel) else {
                continue;
            };
            if d.triangulos.is_empty() {
                continue;
            }
            let t = projeto.posicao_do_movel_na_obra(movel);
            let sopa = d.triangulos.iter().map(|tri| {
                let v = tri.map(|p| t.aplicar(p));
                (v, cor, aparencia)
            });
            let malha = MalhaMundo::de_sopa_com_aparencia(sopa);
            let grupo = self
                .objetos
                .iter()
                .find_map(|o| match (o.referencia, &o.papel) {
                    (ReferenciaObjeto::Chapa { movel: m, .. }, Some(p)) if m == d.movel => {
                        Some(p.grupo.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| movel.nome.clone());
            let nome = format!("Ferragem: {}", d.nome);
            let id = self.adicionar(
                ReferenciaObjeto::FerragemDesenhada {
                    movel: d.movel,
                    ferragem: d.ferragem,
                },
                nome,
                malha,
            );
            if let Some(o) = self.objetos.get_mut(id as usize - 1) {
                o.portadora = d.portadora;
            }
            self.definir_papel(
                id,
                PapelIa {
                    grupo,
                    tipo: TipoIa::Chapa,
                },
            );
        }
    }

    /// Define o papel (grupo e tipo) de um objeto nos passes da IA.
    pub fn definir_papel(&mut self, id: u32, papel: PapelIa) {
        if let Some(o) = id
            .checked_sub(1)
            .and_then(|i| self.objetos.get_mut(i as usize))
        {
            o.papel = Some(papel);
        }
    }

    /// Define as medidas reais da peça (ver [`ObjetoVista::dimensoes_mm`]).
    pub fn definir_dimensoes(&mut self, id: u32, dimensoes_mm: [f64; 3]) {
        if let Some(o) = id
            .checked_sub(1)
            .and_then(|i| self.objetos.get_mut(i as usize))
        {
            o.dimensoes_mm = Some(dimensoes_mm);
        }
    }

    /// Acrescenta uma aparência à tabela e devolve o índice dela (a partir de 1).
    pub fn adicionar_aparencia(&mut self, aparencia: Aparencia) -> IdAparencia {
        self.aparencias.push(aparencia);
        self.aparencias.len() as IdAparencia
    }

    /// O id da aparência "Metal" (dobradiça, maçaneta e pino) entre as da cena, se ela existe.
    /// Quem a acha pelo id (a vista do corte, a reforma) não depende da ordem da tabela.
    pub(crate) fn id_da_aparencia_metal(aparencias: &[Aparencia]) -> Option<IdAparencia> {
        let metal = Aparencia::opaca("Metal", COR_METAL, 0.35, 1.0);
        aparencias
            .iter()
            .position(|a| *a == metal)
            .map(|i| i as IdAparencia + 1)
    }

    /// A aparência metálica das ferragens: a que já está na cena, se há uma igual, ou uma nova.
    /// Assim o tubo do cabideiro e os desenhos compartilham a mesma.
    fn aparencia_metal(&mut self) -> IdAparencia {
        let metal = Aparencia::opaca("Metal", COR_METAL, 0.35, 1.0);
        match self.aparencias.iter().position(|a| *a == metal) {
            Some(indice) => indice as IdAparencia + 1,
            None => self.adicionar_aparencia(metal),
        }
    }

    /// A malha que a vista 2D do corte recebe de um objeto (M3 da revisão do PR 8). Numa esquadria, as
    /// dobradiças, as maçanetas e os pinos (aparência "Metal") não entram: são miúdos, e cada um custa
    /// triângulos e tempo na vista (a montagem do corte cresce com o quadrado das peças). O resto do objeto,
    /// e todo objeto que não é esquadria, sai como está. A malha 3D não muda.
    pub fn malha_do_corte(&self, objeto: &ObjetoVista) -> MalhaMundo {
        let m = &objeto.malha;
        if !matches!(objeto.referencia, ReferenciaObjeto::Abertura { .. }) {
            return m.clone();
        }
        let id_metal = Self::id_da_aparencia_metal(&self.aparencias);
        let sopa = m
            .triangulos
            .iter()
            .enumerate()
            .filter(|(i, _)| m.aparencias.get(*i).copied() != id_metal || id_metal.is_none())
            .map(|(i, t)| {
                let pontos = t.map(|k| m.posicoes[k as usize]);
                let cor = m.cores.get(i).copied().unwrap_or([255; 4]);
                let aparencia = m.aparencias.get(i).copied().unwrap_or(0);
                (pontos, cor, aparencia)
            });
        MalhaMundo::de_sopa_com_aparencia(sopa)
    }

    /// Acrescenta uma textura e devolve o índice dela (a partir de 0) para [`Aparencia::textura_cor`].
    pub fn adicionar_textura(&mut self, textura: TexturaCena) -> u32 {
        self.texturas.push(textura);
        (self.texturas.len() - 1) as u32
    }

    /// A aparência de um índice (0 e índices inexistentes dão `None`).
    pub fn aparencia(&self, id: IdAparencia) -> Option<&Aparencia> {
        id.checked_sub(1)
            .and_then(|i| self.aparencias.get(i as usize))
    }

    /// O objeto de um id (0 e ids inexistentes dão `None`).
    pub fn objeto(&self, id: u32) -> Option<&ObjetoVista> {
        id.checked_sub(1).and_then(|i| self.objetos.get(i as usize))
    }

    /// O id da cena de um objeto do projeto.
    pub fn id_de(&self, referencia: ReferenciaObjeto) -> Option<u32> {
        self.objetos
            .iter()
            .find(|o| o.referencia == referencia)
            .map(|o| o.id)
    }

    /// Caixa envolvente de tudo (vazia se não há objetos).
    pub fn caixa(&self) -> Caixa3 {
        self.objetos
            .iter()
            .fold(Caixa3::VAZIA, |c, o| c.uniao(o.caixa))
    }

    /// A cena **só do móvel** `movel`: as chapas dele, com os ids renumerados (o id é a posição
    /// na lista mais 1, como em toda cena). Serve à vista de edição do móvel (3D isolado); o que
    /// é de fabricação ou de arquivo **não** usa esta cena.
    ///
    /// - As decorações e as chapas dos outros móveis saem; a caixa de cada objeto fica como
    ///   estava, e [`caixa`](Self::caixa) é a da união dos que ficam.
    /// - As tabelas de aparências e de texturas seguem inteiras (as malhas citam índices delas).
    /// - As medidas dos grupos ([`dimensoes_dos_grupos`](Self::dimensoes_dos_grupos)) ficam só com
    ///   as dos grupos que sobraram.
    pub fn so_do_movel(&self, movel: Id<Movel>) -> Self {
        self.filtrada(|o| {
            matches!(
                o.referencia,
                ReferenciaObjeto::Chapa { movel: m, .. }
                    | ReferenciaObjeto::Ferragem { movel: m, .. }
                    | ReferenciaObjeto::FerragemDesenhada { movel: m, .. }
                    | ReferenciaObjeto::Bancada { movel: m }
                    if m == movel
            )
        })
    }

    /// Acrescenta as ferragens de móveis (ver [`FerragemNaCena`]) como caixas metálicas simples,
    /// levadas ao mundo pela posição do móvel. Cada uma é um objeto próprio
    /// ([`ReferenciaObjeto::Ferragem`]), no grupo das chapas do móvel e como peça de móvel para
    /// os passes da IA. Ferragem de móvel que não está no projeto é ignorada.
    pub fn acrescentar_ferragens(&mut self, projeto: &Projeto, ferragens: &[FerragemNaCena]) {
        if ferragens.is_empty() {
            return;
        }
        let aparencia = self.aparencia_metal();
        for f in ferragens {
            let Some(movel) = projeto.obter(f.movel) else {
                continue;
            };
            let (c, l, e) = (f.tamanho[0], f.tamanho[1], f.tamanho[2]);
            // Como as chapas: a caixa vai ao móvel (`f.local`) e o móvel ao mundo.
            let t = projeto.posicao_do_movel_na_obra(movel).compor(&f.local);
            let malha = MalhaMundo::caixa_orientada(
                &t,
                c,
                l,
                e,
                [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255],
            )
            .com_aparencia(aparencia);
            // O grupo é o das chapas do móvel (o rótulo já é único na cena); sem chapa, o nome.
            let grupo = self
                .objetos
                .iter()
                .find_map(|o| match (o.referencia, &o.papel) {
                    (ReferenciaObjeto::Chapa { movel: m, .. }, Some(p)) if m == f.movel => {
                        Some(p.grupo.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| movel.nome.clone());
            let id = self.adicionar(
                ReferenciaObjeto::Ferragem {
                    movel: f.movel,
                    no: f.no,
                },
                "Tubo do cabideiro".to_string(),
                malha,
            );
            self.definir_papel(
                id,
                PapelIa {
                    grupo,
                    tipo: TipoIa::Chapa,
                },
            );
            self.definir_dimensoes(id, [c, l, e]);
        }
    }

    /// A cena só com os objetos para os quais `manter` diz sim, com os ids **renumerados** (o
    /// id é a posição na lista mais 1, como em toda cena). É a base de [`so_do_movel`] e da
    /// prévia do gaveteiro (só as peças das gavetas).
    ///
    /// - A caixa de cada objeto fica como estava, e [`caixa`](Self::caixa) é a da união dos que
    ///   ficam.
    /// - As tabelas de aparências e de texturas seguem inteiras (as malhas citam índices delas).
    /// - As medidas dos grupos ([`dimensoes_dos_grupos`](Self::dimensoes_dos_grupos)) ficam só com
    ///   as dos grupos que sobraram.
    ///
    /// [`so_do_movel`]: Self::so_do_movel
    pub fn filtrada(&self, manter: impl Fn(&ObjetoVista) -> bool) -> Self {
        let mut objetos: Vec<ObjetoVista> =
            self.objetos.iter().filter(|o| manter(o)).cloned().collect();
        for (i, o) in objetos.iter_mut().enumerate() {
            o.id = i as u32 + 1;
        }
        let grupos: HashSet<&str> = objetos
            .iter()
            .filter_map(|o| o.papel.as_ref().map(|p| p.grupo.as_str()))
            .collect();
        let dimensoes_dos_grupos = self
            .dimensoes_dos_grupos
            .iter()
            .filter(|(g, _)| grupos.contains(g.as_str()))
            .map(|(g, d)| (g.clone(), *d))
            .collect();
        CenaVista {
            objetos,
            aparencias: self.aparencias.clone(),
            texturas: self.texturas.clone(),
            dimensoes_dos_grupos,
            malhas_base: self.malhas_base.clone(),
        }
    }

    /// A cena com todas as malhas levadas por `t` (uma transformação rígida: as caixas dos
    /// objetos são refeitas). Serve para ver o móvel no **sistema dele** (a frente em −Y), seja
    /// qual for o lugar e a rotação que ele tem na obra. As medidas dos grupos não mudam.
    pub fn transformada(&self, t: &Transformacao) -> Self {
        let mut nova = self.clone();
        for o in &mut nova.objetos {
            for p in &mut o.malha.posicoes {
                *p = t.aplicar(*p);
            }
            if let Some(inst) = &mut o.instancia {
                inst.transformacao = t.compor(&inst.transformacao);
            }
            // Os grupos internos são da posição antiga: sem eles, o desenho usa a malha inteira.
            o.grupos_internos.clear();
            o.caixa = o.malha.caixa();
        }
        nova
    }

    /// Move os objetos de id `ids` por `delta` (mm, no mundo da cena). Só a posição muda; a
    /// caixa do objeto é refeita. Ids que não existem são ignorados.
    pub fn deslocar_objetos(&mut self, ids: &[u32], delta: V3) {
        let translacao = Transformacao::translacao(delta[0], delta[1], delta[2]);
        for o in self.objetos.iter_mut().filter(|o| ids.contains(&o.id)) {
            for p in &mut o.malha.posicoes {
                *p = [p[0] + delta[0], p[1] + delta[1], p[2] + delta[2]];
            }
            if let Some(inst) = &mut o.instancia {
                inst.transformacao = translacao.compor(&inst.transformacao);
            }
            // Os grupos internos são da posição antiga: sem eles, o desenho usa a malha inteira.
            o.grupos_internos.clear();
            o.caixa = o.malha.caixa();
        }
    }

    /// Monta a cena de um projeto: uma caixa por chapa e uma malha por decoração cuja cena
    /// importada esteja em `importadas`. Sem as fotos do catálogo (ver
    /// [`montar_com_imagens`](Self::montar_com_imagens)).
    pub fn montar(projeto: &Projeto, importadas: &CenasImportadas) -> Self {
        Self::montar_com_imagens(projeto, importadas, &ImagensDoCatalogo::new())
    }

    /// Como [`montar`](Self::montar), com os bytes (PNG ou JPEG) das fotos do catálogo por recurso
    /// (`Material::textura`). Cada material vira uma [`Aparencia`] com textura:
    ///
    /// 1. a **foto** do catálogo, se o recurso está em `imagens` (cobre a chapa inteira:
    ///    `[comprimento, largura]`; fita: `[1000, largura da fita]`; outro: `[600, 600]` mm);
    /// 2. senão o **padrão gerado** de [`modelo::AparenciaMaterial::padrao`];
    /// 3. senão uma regra pelo **nome** do material ([`padrao_pelo_nome`]);
    /// 4. senão, só a cor do material (liso).
    ///
    /// As chapas levam UV em mm com o veio no `Chapa::veio` e as bordas com fita levam a aparência
    /// da fita.
    pub fn montar_com_imagens(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
    ) -> Self {
        Self::montar_com_cache(
            projeto,
            importadas,
            imagens,
            &MalhasDoModeloLivre::new(),
            &mut ChavesDasTexturas::new(),
        )
    }

    /// Como [`montar_com_imagens`](Self::montar_com_imagens), guardando em `chaves` a chave de cada
    /// imagem do modelo importado: quem refaz a cena a cada edição (a sessão) passa o mesmo `chaves`
    /// e não recalcula o FNV dos bytes. Ver [`ChavesDasTexturas`].
    pub fn montar_com_cache(
        projeto: &Projeto,
        importadas: &CenasImportadas,
        imagens: &ImagensDoCatalogo,
        modelos_livres: &MalhasDoModeloLivre,
        chaves: &mut ChavesDasTexturas,
    ) -> Self {
        let mut cena = CenaVista::vazia();
        // Uma aparência por material do catálogo (e uma para "sem material").
        let mut por_material: HashMap<Option<Id<Material>>, IdAparencia> = HashMap::new();
        // A cor de cada material da montagem (a média da foto sai uma vez por material).
        let mut cores_por_material: HashMap<Id<Material>, [u8; 4]> = HashMap::new();
        let mut rotulos_dos_moveis: HashMap<Id<Movel>, String> = HashMap::new();
        let mut rotulos_usados: HashSet<String> = HashSet::new();
        let mut caixas_dos_moveis: HashMap<Id<Movel>, Caixa3> = HashMap::new();
        // Caixa de cada trecho do móvel (pela chave da chapa), para a bancada de móvel em L/U.
        let mut caixas_dos_trechos: HashMap<(Id<Movel>, u8), Caixa3> = HashMap::new();
        // Caixa das frentes de cada trecho: diz de que lado do trecho fica a frente (a bancada avança por ali).
        let mut frentes_dos_trechos: HashMap<(Id<Movel>, u8), Caixa3> = HashMap::new();
        let mut moveis_com_chapa_sem_trecho: HashSet<Id<Movel>> = HashSet::new();
        for (id_chapa, chapa) in projeto.chapas().iter() {
            let Some(movel) = projeto.obter(chapa.movel) else {
                continue;
            };
            let t = projeto
                .posicao_do_movel_na_obra(movel)
                .compor(&chapa.posicao);
            let cor = cor_da_montagem(
                &mut cores_por_material,
                projeto,
                chapa.material,
                imagens,
                chaves,
            );
            let mut aparencia_de = |cena: &mut CenaVista, id: Id<Material>| -> IdAparencia {
                *por_material
                    .entry(projeto.obter(id).map(|_| id))
                    .or_insert_with(|| {
                        // A cor vem do PRÓPRIO material (a fita preta num MDF branco é preta),
                        // nunca da chapa que pediu a aparência primeiro.
                        let a = aparencia_do_material(cena, projeto.obter(id), imagens, chaves);
                        cena.adicionar_aparencia(a)
                    })
            };
            let aparencia = aparencia_de(&mut cena, chapa.material);
            let (c, l, e) = (
                chapa.comprimento.mm(),
                chapa.largura.mm(),
                chapa.espessura.mm(),
            );
            // Sem recorte, a chapa inteira (uma caixa), sem passar pelas partes. Com recortes, as
            // partes retangulares (`partes_retangulares`) no mesmo objeto; a fita só nas faces que
            // estão sobre a borda. A comparação com a chapa inteira é em medidas inteiras (µm).
            let tem_recorte = chapa
                .usinagens
                .iter()
                .any(|u| matches!(u, Usinagem::Recorte { .. }));
            let partes_medidas = if tem_recorte {
                chapa.partes_retangulares()
            } else {
                Vec::new()
            };
            let inteira = [Medida::ZERO, chapa.comprimento, Medida::ZERO, chapa.largura];
            let com_recortes = !partes_medidas.is_empty() && partes_medidas != [inteira];
            let partes: Vec<[f64; 4]> = partes_medidas.iter().map(|p| p.map(|m| m.mm())).collect();
            let eixo_do_veio = EixoLocal::do_veio(chapa.veio);
            // Com chanfro (canto diagonal), as partes poligonais: a chapa sai com a forma real, e a
            // fita das faces laterais vem dos lados do contorno. Sem chanfro, o caminho de sempre.
            let poligonos = if tem_recorte {
                chapa.partes_poligonais()
            } else {
                Vec::new()
            };
            let com_chanfro =
                !poligonos.is_empty() && poligonos != retangulos_como_poligonos(&partes_medidas);
            let (malha, lados_do_chanfro) = if com_chanfro {
                let poligonos_um: Vec<Vec<[i64; 2]>> = poligonos
                    .iter()
                    .map(|p| {
                        p.iter()
                            .map(|q| [i64::from(q.x.um()), i64::from(q.y.um())])
                            .collect()
                    })
                    .collect();
                MalhaMundo::caixa_de_poligonos_veio(&t, c, l, e, &poligonos_um, cor, eixo_do_veio)
            } else if com_recortes {
                (
                    MalhaMundo::caixa_de_partes_veio(&t, c, l, e, &partes, cor, eixo_do_veio),
                    Vec::new(),
                )
            } else {
                (
                    MalhaMundo::caixa_orientada_veio(&t, c, l, e, cor, eixo_do_veio),
                    Vec::new(),
                )
            };
            let mut malha = malha.com_aparencia(aparencia);
            if com_chanfro {
                // Cada lado do contorno: a fita da borda da chapa, se está sobre uma borda; senão, a
                // fita do recorte (a aresta de recorte com fita que contém o lado).
                let arestas_do_recorte = chapa.arestas_de_recorte();
                for lado in &lados_do_chanfro {
                    let fita = match lado.borda {
                        Some(borda) => chapa.fitas.obter(borda),
                        None => arestas_do_recorte
                            .iter()
                            .filter(|(_, _, fita)| fita.is_some())
                            .find(|(p, q, _)| {
                                sobre_o_trecho_com_folga(
                                    lado.a,
                                    [i64::from(p.x.um()), i64::from(p.y.um())],
                                    [i64::from(q.x.um()), i64::from(q.y.um())],
                                ) && sobre_o_trecho_com_folga(
                                    lado.b,
                                    [i64::from(p.x.um()), i64::from(p.y.um())],
                                    [i64::from(q.x.um()), i64::from(q.y.um())],
                                )
                            })
                            .and_then(|(_, _, fita)| *fita),
                    };
                    let Some(fita) = fita.filter(|f| projeto.obter(*f).is_some()) else {
                        continue;
                    };
                    let da_fita = aparencia_de(&mut cena, fita);
                    for i in lado.triangulos {
                        malha.aparencias[i] = da_fita;
                    }
                }
            } else {
                for (borda, fita) in chapa.fitas.iter() {
                    let Some(fita) = fita.filter(|f| projeto.obter(*f).is_some()) else {
                        continue;
                    };
                    let da_fita = aparencia_de(&mut cena, fita);
                    let faces = if com_recortes {
                        MalhaMundo::triangulos_da_borda_nas_partes(&partes, c, l, borda)
                    } else {
                        MalhaMundo::triangulos_da_borda(borda).to_vec()
                    };
                    for i in faces {
                        malha.aparencias[i] = da_fita;
                    }
                }
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Chapa {
                    chapa: id_chapa,
                    movel: chapa.movel,
                },
                chapa.nome_exibido().to_string(),
                malha,
            );
            // Para os passes da IA: a peça pertence ao grupo do móvel (rótulo único), com as
            // medidas reais dela e a caixa do móvel no sistema do próprio móvel (a chapa inteira,
            // também com recortes).
            let rotulo = rotulos_dos_moveis
                .entry(chapa.movel)
                .or_insert_with(|| rotulo_unico(&movel.nome, "Móvel", &mut rotulos_usados))
                .clone();
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo.clone(),
                    tipo: TipoIa::Chapa,
                },
            );
            cena.definir_dimensoes(id_objeto, [c, l, e]);
            let cantos: Vec<[f64; 3]> = (0..8)
                .map(|k| {
                    [
                        if k & 1 == 0 { 0.0 } else { c },
                        if k & 2 == 0 { 0.0 } else { l },
                        if k & 4 == 0 { 0.0 } else { e },
                    ]
                })
                .collect();
            let caixa_local = caixas_dos_moveis
                .entry(chapa.movel)
                .or_insert(Caixa3::VAZIA);
            for canto in &cantos {
                caixa_local.incluir(chapa.posicao.aplicar(*canto));
            }
            match chapa.chave() {
                Some(chave) => {
                    let caixa_trecho = caixas_dos_trechos
                        .entry((chapa.movel, chave.trecho))
                        .or_insert(Caixa3::VAZIA);
                    for canto in &cantos {
                        caixa_trecho.incluir(chapa.posicao.aplicar(*canto));
                    }
                    if matches!(
                        chapa.papel,
                        Papel::Porta | Papel::FrenteGaveta | Papel::FrenteFixa
                    ) {
                        let caixa_frentes = frentes_dos_trechos
                            .entry((chapa.movel, chave.trecho))
                            .or_insert(Caixa3::VAZIA);
                        for canto in &cantos {
                            caixa_frentes.incluir(chapa.posicao.aplicar(*canto));
                        }
                    }
                }
                None => {
                    moveis_com_chapa_sem_trecho.insert(chapa.movel);
                }
            }
        }
        for (movel, caixa) in &caixas_dos_moveis {
            if let Some(rotulo) = rotulos_dos_moveis.get(movel)
                && !caixa.e_vazia()
            {
                cena.dimensoes_dos_grupos.insert(
                    rotulo.clone(),
                    [
                        caixa.max[0] - caixa.min[0],
                        caixa.max[1] - caixa.min[1],
                        caixa.max[2] - caixa.min[2],
                    ],
                );
            }
        }
        // Bancadas visuais sobre os móveis (estritamente visuais, sem gerar chapa).
        for (id_movel, movel) in projeto.moveis().iter() {
            let Some(bancada) = &movel.bancada else {
                continue;
            };
            let Some(caixa_geral) = caixas_dos_moveis.get(&id_movel) else {
                continue;
            };
            // Móvel em L ou U (mais de um trecho, todos com chave): uma placa por trecho, para
            // não cobrir o vazio interno. Os demais continuam com a caixa envolvente.
            let mut trechos_do_movel: Vec<(u8, Caixa3, Option<Caixa3>)> = caixas_dos_trechos
                .iter()
                .filter(|((m, _), _)| *m == id_movel)
                .map(|((_, trecho), caixa)| {
                    (
                        *trecho,
                        *caixa,
                        frentes_dos_trechos.get(&(id_movel, *trecho)).copied(),
                    )
                })
                .collect();
            trechos_do_movel.sort_by_key(|(trecho, _, _)| *trecho);
            let caixas_locais: Vec<(Caixa3, Option<Caixa3>)> =
                if trechos_do_movel.len() > 1 && !moveis_com_chapa_sem_trecho.contains(&id_movel) {
                    trechos_do_movel
                        .into_iter()
                        .map(|(_, caixa, frentes)| (caixa, frentes))
                        .collect()
                } else {
                    vec![(*caixa_geral, None)]
                };
            // A bancada vai com a posição do móvel na obra (a cota do piso do ambiente entra aqui).
            let posicao_na_obra = projeto.posicao_do_movel_na_obra(movel);
            // Placas já postas neste móvel, em [x0, x1, y0, y1] no sistema do móvel: cada placa nova
            // é cortada onde encontra uma delas (uma termina na face da outra, sem sobrepor no canto).
            let mut postas: Vec<[f64; 4]> = Vec::new();
            for (caixa_local, frentes) in &caixas_locais {
                if caixa_local.e_vazia() {
                    continue;
                }
                let av = bancada.avanco_frontal_mm;
                let [x0, x1, y0, y1] = [
                    caixa_local.min[0],
                    caixa_local.max[0],
                    caixa_local.min[1],
                    caixa_local.max[1],
                ];
                // A placa avança pelo lado da frente do trecho (o avanço não vai para a ponta).
                let inteira = match lado_da_frente(caixa_local, frentes.as_ref()) {
                    LadoDaFrente::MenosY => [x0, x1, y0 - av, y1],
                    LadoDaFrente::MaisY => [x0, x1, y0, y1 + av],
                    LadoDaFrente::MenosX => [x0 - av, x1, y0, y1],
                    LadoDaFrente::MaisX => [x0, x1 + av, y0, y1],
                };
                let dz = bancada.espessura_mm;
                for [px0, px1, py0, py1] in subtrair_de_placas(inteira, &postas) {
                    let (dx, dy) = (px1 - px0, py1 - py0);
                    if !(dx > 1e-6 && dy > 1e-6 && dz > 1e-6) {
                        continue;
                    }
                    postas.push([px0, px1, py0, py1]);
                    let origem_local = Transformacao::translacao(px0, py0, caixa_local.max[2]);
                    let t = posicao_na_obra.compor(&origem_local);
                    let mat = projeto.obter(bancada.material);
                    let cor = cor_da_montagem(
                        &mut cores_por_material,
                        projeto,
                        bancada.material,
                        imagens,
                        chaves,
                    );
                    let aparencia = *por_material
                        .entry(mat.map(|_| bancada.material))
                        .or_insert_with(|| {
                            let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                            cena.adicionar_aparencia(a)
                        });
                    let malha = MalhaMundo::caixa_orientada_veio(&t, dx, dy, dz, cor, EixoLocal::X)
                        .com_aparencia(aparencia);
                    let id_objeto = cena.adicionar(
                        ReferenciaObjeto::Bancada { movel: id_movel },
                        format!("Bancada — {}", movel.nome),
                        malha,
                    );
                    let rotulo = rotulos_dos_moveis
                        .get(&id_movel)
                        .cloned()
                        .unwrap_or_else(|| rotulo_unico(&movel.nome, "Móvel", &mut rotulos_usados));
                    cena.definir_papel(
                        id_objeto,
                        PapelIa {
                            grupo: rotulo,
                            tipo: TipoIa::Chapa,
                        },
                    );
                    cena.definir_dimensoes(id_objeto, [dx, dy, dz]);
                }
            }
        }
        // Paredes do projeto (sempre presentes para seleção 3D; faces sem material usam aparência padrão).
        // Cada parede é a caixa menos os vãos das suas aberturas (porta, janela, vão), como na planta.
        let mut aberturas_por_parede: HashMap<Id<Parede>, Vec<(Id<Abertura>, &Abertura)>> =
            HashMap::new();
        for (id_ab, ab) in projeto.aberturas().iter() {
            aberturas_por_parede
                .entry(ab.parede)
                .or_default()
                .push((id_ab, ab));
        }
        // Materiais e aparências das esquadrias: uma aparência por material e uma por papel (não uma por
        // esquadria), para que 200 esquadrias não inchem a tabela.
        let mut ap_esquadria_branca: Option<IdAparencia> = None;
        let mut ap_vidro_esquadria: Option<IdAparencia> = None;
        let mut ap_metal_esquadria: Option<IdAparencia> = None;
        let mut aparencia_parede_padrao: Option<IdAparencia> = None;
        for (id_parede, parede) in projeto.paredes().iter() {
            let dx = parede.fim.x - parede.inicio.x;
            let dy = parede.fim.y - parede.inicio.y;
            let comprimento = dx.hypot(dy);
            if !(comprimento > 1e-6 && parede.espessura > 1e-6 && parede.altura > 1e-6) {
                continue;
            }
            let u = [dx / comprimento, dy / comprimento];
            let n = [-u[1], u[0]];
            let f0 = match parede.lado_referencia {
                LadoReferencia::Esquerdo => -parede.espessura,
                LadoReferencia::Centro => -parede.espessura / 2.0,
                LadoReferencia::Direito => 0.0,
            };
            // I3: o nível efetivo da parede (o próprio, ou o do ambiente). T5: sem nível, é o mais
            // baixo do projeto, como na fachada (S3).
            let z0 = projeto.vista().cota_da_parede(parede);
            let t = Transformacao {
                rotacao: [[u[0], n[0], 0.0], [u[1], n[1], 0.0], [0.0, 0.0, 1.0]],
                translacao: [parede.inicio.x + n[0] * f0, parede.inicio.y + n[1] * f0, z0],
            };
            let ap_base = *aparencia_parede_padrao.get_or_insert_with(|| {
                cena.adicionar_aparencia(Aparencia::opaca(
                    "Parede",
                    [
                        COR_PADRAO_PAREDE[0],
                        COR_PADRAO_PAREDE[1],
                        COR_PADRAO_PAREDE[2],
                    ],
                    RUGOSIDADE_PADRAO_PAREDE,
                    0.0,
                ))
            });
            let aberturas_desta = aberturas_por_parede
                .get(&id_parede)
                .map_or(&[][..], Vec::as_slice);
            let vaos = recortes_da_parede(
                comprimento,
                parede.altura,
                &aberturas_desta
                    .iter()
                    .map(|(_, ab)| *ab)
                    .collect::<Vec<_>>(),
            );
            let mut malha = MalhaMundo::caixa_com_vaos_veio(
                &t,
                comprimento,
                parede.espessura,
                parede.altura,
                &vaos,
                COR_PADRAO_PAREDE,
                EixoLocal::X,
            )
            .com_aparencia(ap_base);
            // Face direita (y = 0, normal -n) e esquerda (y = espessura, normal +n), pela normal.
            let espessura_no_mundo = [n[0], n[1], 0.0];
            if let Some(mat_id) = parede.material_face_direita {
                let mat = projeto.obter(mat_id);
                let ap = *por_material.entry(mat.map(|_| mat_id)).or_insert_with(|| {
                    let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                let cor =
                    cor_da_montagem(&mut cores_por_material, projeto, mat_id, imagens, chaves);
                for i in triangulos_da_face_larga(&malha, espessura_no_mundo, -1.0) {
                    malha.aparencias[i] = ap;
                    malha.cores[i] = cor;
                }
            }
            if let Some(mat_id) = parede.material_face_esquerda {
                let mat = projeto.obter(mat_id);
                let ap = *por_material.entry(mat.map(|_| mat_id)).or_insert_with(|| {
                    let a = aparencia_do_material(&mut cena, mat, imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                let cor =
                    cor_da_montagem(&mut cores_por_material, projeto, mat_id, imagens, chaves);
                for i in triangulos_da_face_larga(&malha, espessura_no_mundo, 1.0) {
                    malha.aparencias[i] = ap;
                    malha.cores[i] = cor;
                }
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Parede { parede: id_parede },
                "Parede".to_string(),
                malha,
            );
            let rotulo = rotulo_unico("Parede", "Parede", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
            cena.definir_dimensoes(id_objeto, [comprimento, parede.espessura, parede.altura]);
            // Esquadrias (PR 8): a porta ou a janela de cada abertura, no vão da parede, com a folha do tipo
            // dela. Vão sem folha não ganha esquadria. Abertura que não cabe inteira na parede sai recortada:
            // a parede e a esquadria ficam só com o pedaço que sobra dentro dela.
            for &(id_ab, ab) in aberturas_desta {
                let Some(malha) = malha_da_esquadria(
                    &mut cena,
                    projeto,
                    parede,
                    &t,
                    ab,
                    &mut por_material,
                    &mut cores_por_material,
                    imagens,
                    chaves,
                    [
                        &mut ap_esquadria_branca,
                        &mut ap_vidro_esquadria,
                        &mut ap_metal_esquadria,
                    ],
                ) else {
                    continue;
                };
                // Porta ou janela, com o nome do tipo (M5 da revisão do PR 8: a IA lê "Porta", não "Esquadria").
                let nome = match ab.tipo {
                    modelo::TipoAbertura::Porta => "Porta",
                    modelo::TipoAbertura::Janela => "Janela",
                    _ => "Vão",
                };
                let id_objeto = cena.adicionar(
                    ReferenciaObjeto::Abertura { abertura: id_ab },
                    nome.to_string(),
                    malha,
                );
                let rotulo = rotulo_unico(nome, nome, &mut rotulos_usados);
                cena.definir_papel(
                    id_objeto,
                    PapelIa {
                        grupo: rotulo,
                        tipo: TipoIa::Ambiente,
                    },
                );
                // Medidas próprias da esquadria (largura, espessura da parede, altura), como a parede tem.
                cena.definir_dimensoes(id_objeto, [ab.largura, parede.espessura, ab.altura]);
            }
        }
        // Aparências das decorações, por (recurso, material, textura da imagem): um triângulo com UV
        // e material com imagem que se lê usa a textura; os demais, só a cor. Cada imagem do modelo
        // vira **uma** textura da cena (por recurso e índice), por mais cópias que existam.
        type ChaveDaDecoracao = (Id<Recurso>, Option<usize>, Option<usize>);
        let mut por_cor: HashMap<ChaveDaDecoracao, IdAparencia> = HashMap::new();
        let mut texturas_do_modelo: HashMap<(Id<Recurso>, usize), u32> = HashMap::new();
        // Cópias de cada decoração por (recurso/unidade, partes omitidas). Só uma chave com duas ou
        // mais cópias vira malha-base compartilhada (instanciamento na GPU); a de uma cópia só entra
        // direto no objeto, sem guardar a base duas vezes.
        type ChaveBase = (ChaveCena, Vec<ParteDaMalha>);
        let mut decoracoes: Vec<(Id<ObjetoMalha>, &ObjetoMalha, ChaveBase)> = Vec::new();
        let mut copias_por_chave: HashMap<ChaveBase, usize> = HashMap::new();
        for (id_malha, objeto) in projeto.malhas_ativas() {
            let chave_cena = ChaveCena::do_objeto(objeto);
            let Some(importada) = importadas.get(&chave_cena) else {
                continue;
            };
            let partes = partes_ocultas_validas(importada, objeto);
            let em_quarentena = partes_em_quarentena_validas(importada, objeto);
            let mut omitidas = partes.validas;
            omitidas.extend(em_quarentena.isoladas);
            omitidas.sort_unstable();
            omitidas.dedup();
            let chave_base = (chave_cena, omitidas);
            *copias_por_chave.entry(chave_base.clone()).or_insert(0) += 1;
            decoracoes.push((id_malha, objeto, chave_base));
        }
        // Malha local de uma decoração, sem a posição da obra: a mesma para a malha-base e para a
        // cópia única. Cópia da montagem de material de `cena_vista_de_importada` (miniatura do
        // acervo): as duas têm de decidir igual. O teste `tests/decoracao_importada_igual_ao_projeto.rs`
        // compara. As aparências e as texturas entram na cena na ordem dos objetos, como antes.
        let mut malha_local_da_decoracao = |cena: &mut CenaVista,
                                            importada: &Arc<CenaImportada>,
                                            recurso: Id<Recurso>,
                                            omitidas: &[ParteDaMalha]|
         -> (MalhaMundo, Vec<TrechoDeNo>) {
            malha_da_decoracao(
                importada,
                &Transformacao::identidade(),
                omitidas,
                &mut |material, cor, com_uv| {
                    let textura = if com_uv {
                        material
                            .and_then(|i| importada.materiais.get(i))
                            .and_then(|m| m.textura_cor_base)
                            .filter(|&t| {
                                importada.texturas.get(t).is_some_and(|t| t.bytes.is_some())
                            })
                    } else {
                        None
                    };
                    let id = *por_cor
                        .entry((recurso, material, textura))
                        .or_insert_with(|| {
                            let mat_importado = material.and_then(|i| importada.materiais.get(i));
                            let nome = mat_importado
                                .and_then(|m| m.nome.as_deref())
                                .unwrap_or("Decoração");
                            let mut aparencia = if let Some(mat) = mat_importado.filter(|m| m.vidro)
                            {
                                // Decisão 6 (B08): material marcado `vidro` usa a aparência
                                // transparente do Axiordos (passe de vidro com Fresnel).
                                let transparencia = if mat.opacidade < 0.99 {
                                    (1.0 - mat.opacidade.clamp(0.0, 1.0) as f32).clamp(0.15, 0.95)
                                } else {
                                    0.85
                                };
                                let mut a =
                                    Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], 0.05, 0.0);
                                a.cor_base[3] = cor[3];
                                a.transparencia = transparencia;
                                a
                            } else {
                                Aparencia::opaca(
                                    nome,
                                    [cor[0], cor[1], cor[2]],
                                    RUGOSIDADE_PADRAO_DECORACAO,
                                    0.0,
                                )
                            };
                            let imagem = textura.and_then(|t| {
                                let bytes = importada.texturas.get(t)?.bytes.as_ref()?;
                                Some((t, bytes))
                            });
                            if let Some((t, bytes)) = imagem {
                                // A imagem cobre 1 mm: os UV normalizados da malha valem como estão.
                                aparencia.textura_cor = Some(
                                    *texturas_do_modelo.entry((recurso, t)).or_insert_with(|| {
                                        let chave = chave_da_imagem(chaves, recurso, t, bytes);
                                        let imagem =
                                            ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
                                        cena.adicionar_textura(TexturaCena::de_decoracao(imagem))
                                    }),
                                );
                            }
                            cena.adicionar_aparencia(aparencia)
                        });
                    (id, textura.is_some())
                },
            )
        };
        // A malha-base de cada chave e as peças dela (`None` = malha vazia, sem base).
        type BaseDaChave = Option<(IdMalhaBase, Arc<[PecaDoObjeto]>)>;
        let mut bases_por_chave: HashMap<ChaveBase, BaseDaChave> = HashMap::new();
        for (id_malha, objeto, chave_base) in decoracoes {
            let Some(importada) = importadas.get(&chave_base.0) else {
                continue;
            };
            let referencia = ReferenciaObjeto::Decoracao { malha: id_malha };
            let transformacao = projeto.posicao_da_malha_na_obra(objeto);
            let copias = copias_por_chave.get(&chave_base).copied().unwrap_or(0);
            let id_objeto = if copias < 2 {
                let (malha_local, trechos) =
                    malha_local_da_decoracao(&mut cena, importada, objeto.recurso, &chave_base.1);
                if malha_local.triangulos.is_empty() {
                    continue;
                }
                let grupos = grupos_internos(&trechos, &transformacao);
                let pecas = pecas_dos_trechos(importada, &trechos);
                let id = cena.adicionar_decoracao_unica(
                    referencia,
                    objeto.nome.clone(),
                    malha_local,
                    &transformacao,
                    grupos,
                );
                if let Some(o) = cena.objetos.last_mut() {
                    o.pecas = pecas;
                }
                id
            } else {
                let base = if let Some(existente) = bases_por_chave.get(&chave_base) {
                    existente.clone()
                } else {
                    let (malha_local, trechos) = malha_local_da_decoracao(
                        &mut cena,
                        importada,
                        objeto.recurso,
                        &chave_base.1,
                    );
                    let registrada = if malha_local.triangulos.is_empty() {
                        None
                    } else {
                        let pecas = pecas_dos_trechos(importada, &trechos);
                        Some((cena.registrar_malha_base(malha_local), pecas))
                    };
                    bases_por_chave.insert(chave_base, registrada.clone());
                    registrada
                };
                let Some((base, pecas)) = base else {
                    continue;
                };
                let id = cena.adicionar_instancia_decoracao(
                    referencia,
                    objeto.nome.clone(),
                    base,
                    transformacao,
                );
                if let Some(o) = cena.objetos.last_mut() {
                    o.pecas = pecas;
                }
                id
            };
            // Para os passes da IA: cada decoração é o seu próprio grupo, com rótulo único (o
            // mesmo conjunto dos móveis: uma decoração "Balcão" não cai no grupo do móvel
            // "Balcão"; duas cadeiras são dois grupos).
            let rotulo = rotulo_unico(&objeto.nome, "Decoração", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Decoracao,
                },
            );
        }
        // Modelos livres: a malha que o editor tesselou, levada à obra pela posição do objeto (com a cota do
        // piso do ambiente, como as demais peças). Modelagem do usuário: papel de chapa (trava forma e material).
        for (id_objeto, objeto) in projeto.modelos_livres().iter() {
            let Some(malha) = modelos_livres.get(&id_objeto) else {
                continue;
            };
            let mut mundo =
                transformar_malha(&malha.malha, &posicao_do_modelo_livre(projeto, objeto));
            // Aparência que vem de um material do projeto que ainda existe: a do catálogo, a mesma da chapa
            // (`por_material`). Material apagado ou sem referência: vale a aparência de reserva da malha.
            // A cor do material é calculada uma vez por aparência local (não por triângulo).
            let resolvidos: Vec<Option<(Id<Material>, [u8; 4])>> = (0..malha.aparencias.len())
                .map(|i| {
                    malha.do_projeto.get(i).copied().flatten().and_then(|id| {
                        projeto.obter(id).map(|_| {
                            let cor = cor_da_montagem(
                                &mut cores_por_material,
                                projeto,
                                id,
                                imagens,
                                chaves,
                            );
                            (id, cor)
                        })
                    })
                })
                .collect();
            let base: Vec<IdAparencia> = malha
                .aparencias
                .iter()
                .zip(&resolvidos)
                .map(|(a, r)| match r {
                    Some((id, _)) => *por_material.entry(Some(*id)).or_insert_with(|| {
                        let ap =
                            aparencia_do_material(&mut cena, projeto.obter(*id), imagens, chaves);
                        cena.adicionar_aparencia(ap)
                    }),
                    None => cena.adicionar_aparencia(a.clone()),
                })
                .collect();
            // A cor dos triângulos desse material é a do material agora (a cópia, nunca a malha guardada).
            for (i, ap) in mundo.aparencias.iter_mut().enumerate() {
                if *ap > 0 {
                    let local = *ap as usize - 1;
                    let do_material = resolvidos.get(local).copied().flatten();
                    if let (Some((_, cor)), Some(c)) = (do_material, mundo.cores.get_mut(i)) {
                        *c = cor;
                    }
                    *ap = base.get(local).copied().unwrap_or(0);
                }
            }
            let id_objeto_cena = cena.adicionar(
                ReferenciaObjeto::ModeloLivre { objeto: id_objeto },
                objeto.nome.clone(),
                mundo,
            );
            // As soltas vêm na mesma ordem de vértices da malha (`transformar_malha` só mexe nas posições).
            if let Some(o) = cena.objetos.last_mut() {
                o.soltas = malha.soltas.clone();
            }
            let rotulo = rotulo_unico(&objeto.nome, "Modelo livre", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto_cena,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Chapa,
                },
            );
        }
        let mut ap_estrutura =
            |cena: &mut CenaVista, mat: Option<Id<Material>>| -> ([u8; 4], IdAparencia) {
                let Some(id) = mat.filter(|id| projeto.obter(*id).is_some()) else {
                    return (COR_PADRAO_ESTRUTURA, 0);
                };
                let cor = cor_da_montagem(&mut cores_por_material, projeto, id, imagens, chaves);
                let ap = *por_material.entry(Some(id)).or_insert_with(|| {
                    let a = aparencia_do_material(cena, projeto.obter(id), imagens, chaves);
                    cena.adicionar_aparencia(a)
                });
                (cor, ap)
            };
        for (id_pilar, pilar) in projeto.pilares().iter() {
            let z0 = projeto.obter(pilar.nivel).map_or(0.0, |n| n.elevacao) + pilar.elevacao_base;
            let (cor, ap) = ap_estrutura(&mut cena, pilar.material);
            let malha = match pilar.perfil {
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade,
                    angulo_graus,
                } => {
                    let t = Transformacao::translacao(centro.x, centro.y, z0)
                        .compor(&Transformacao::rotacao_z(angulo_graus))
                        .compor(&Transformacao::translacao(
                            -largura * 0.5,
                            -profundidade * 0.5,
                            0.0,
                        ));
                    MalhaMundo::caixa_orientada(&t, largura, profundidade, pilar.altura, cor)
                        .com_aparencia(ap)
                }
                PerfilPilar::Circular { centro, raio } => {
                    malha_cilindro([centro.x, centro.y, z0], raio, pilar.altura, 24, cor, ap)
                }
            };
            if malha.triangulos.is_empty() {
                continue;
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Pilar { pilar: id_pilar },
                pilar.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&pilar.nome, "Pilar", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        for (id_viga, viga) in projeto.vigas().iter() {
            let dx = viga.fim.x - viga.inicio.x;
            let dy = viga.fim.y - viga.inicio.y;
            let comp = dx.hypot(dy);
            if comp <= 1e-6 {
                continue;
            }
            let z0 = projeto.obter(viga.nivel).map_or(0.0, |n| n.elevacao) + viga.elevacao_base;
            let (cor, ap) = ap_estrutura(&mut cena, viga.material);
            let t = Transformacao::translacao(viga.inicio.x, viga.inicio.y, z0)
                .compor(&Transformacao::rotacao_z(dy.atan2(dx).to_degrees()))
                .compor(&Transformacao::translacao(0.0, -viga.largura * 0.5, 0.0));
            let malha = MalhaMundo::caixa_orientada(&t, comp, viga.largura, viga.altura, cor)
                .com_aparencia(ap);
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Viga { viga: id_viga },
                viga.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&viga.nome, "Viga", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        for (id_laje, laje) in projeto.lajes().iter() {
            let z1 = projeto.obter(laje.nivel).map_or(0.0, |n| n.elevacao) + laje.elevacao_topo;
            let z0 = z1 - laje.espessura;
            let (cor, ap) = ap_estrutura(&mut cena, laje.material);
            let malha = malha_laje(&laje.contorno, &laje.aberturas, z0, z1, cor, ap);
            if malha.triangulos.is_empty() {
                continue;
            }
            let id_objeto = cena.adicionar(
                ReferenciaObjeto::Laje { laje: id_laje },
                laje.nome.clone(),
                malha,
            );
            let rotulo = rotulo_unico(&laje.nome, "Laje", &mut rotulos_usados);
            cena.definir_papel(
                id_objeto,
                PapelIa {
                    grupo: rotulo,
                    tipo: TipoIa::Ambiente,
                },
            );
        }
        crate::obra::acrescentar_objetos_de_obra(&mut cena, projeto);
        cena
    }
}

/// O rótulo de grupo de um móvel ou de uma decoração: o nome (ou `padrao` se vazio) e, se já está
/// em `usados`, "Nome (2)", "Nome (3)"... O rótulo escolhido entra em `usados`: os de móveis e
/// decorações vêm do mesmo conjunto, então nunca se repetem.
fn rotulo_unico(nome: &str, padrao: &str, usados: &mut HashSet<String>) -> String {
    let base = nome.trim();
    let base = if base.is_empty() { padrao } else { base };
    let mut r = base.to_string();
    let mut n = 1;
    while usados.contains(&r) {
        n += 1;
        r = format!("{base} ({n})");
    }
    usados.insert(r.clone());
    r
}

#[cfg(test)]
mod testes;

/// As texturas de decorações importadas (a imagem do modelo, vinda do importador): uma textura por
/// imagem, a aparência com `textura_cor`, os UV normalizados e a cor do material como reserva.
#[cfg(test)]
mod testes_texturas_de_decoracao;

#[cfg(test)]
mod testes_estrutura_na_planta;

#[cfg(test)]
mod testes_movel_em_nivel_elevado;

#[cfg(test)]
mod testes_cor_na_cena;
