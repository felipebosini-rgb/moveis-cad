//! Consultar, filtrar e editar a cena: achar objetos, registrar aparências, texturas e malhas-base,
//! acrescentar ferragens, mover e transformar a cena, dar a malha do corte e copiar a cena sem uma
//! parte dela.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use modelo::{Id, Movel, ObjetoMalha, Projeto, Transformacao};

use crate::matematica::{Caixa3, V3};
use crate::realista::texturas::TexturaCena;

use super::importada::{transformar_malha, transformar_malha_no_lugar};
use super::malha::MalhaMundo;
use super::materiais::COR_METAL;
use super::tipos::{
    Aparencia, FerragemDesenhadaNaCena, FerragemNaCena, GrupoInterno, IdAparencia, PapelIa,
    ReferenciaObjeto, TipoIa,
};
use super::{CenaVista, IdMalhaBase, InstanciaDeMalha, ObjetoVista};

impl CenaVista {
    /// Cena vazia.
    pub fn vazia() -> Self {
        Self::default()
    }

    /// Cópia da cena sem as texturas que nenhuma aparência em uso cita. Em uso: as aparências (id diferente de 0)
    /// das malhas dos objetos e das malhas-base citadas por algum `instancia`. A lista `aparencias` mantém o tamanho
    /// (os ids não mudam): a `textura_cor` das em uso vai para a nova posição, e as sem uso viram `None`. As
    /// texturas que sobram ficam na mesma ordem. Sem textura solta, a cena sai igual.
    pub fn sem_texturas_soltas(mut self) -> Self {
        // Uma marca por aparência da tabela (índice = id - 1). O id 0 e o id fora da tabela são ignorados.
        let mut em_uso = vec![false; self.aparencias.len()];
        let mut marcar = |ids: &[IdAparencia]| {
            for &id in ids {
                if let Some(marca) = id.checked_sub(1).and_then(|i| em_uso.get_mut(i as usize)) {
                    *marca = true;
                }
            }
        };
        for objeto in &self.objetos {
            marcar(&objeto.malha.aparencias);
            if let Some(instancia) = &objeto.instancia
                && let Some(base) = self.malhas_base.get(instancia.base as usize)
            {
                marcar(&base.aparencias);
            }
        }
        let mut textura_em_uso = vec![false; self.texturas.len()];
        for (i, aparencia) in self.aparencias.iter().enumerate() {
            if !em_uso[i] {
                continue;
            }
            if let Some(marca) = aparencia
                .textura_cor
                .and_then(|t| textura_em_uso.get_mut(t as usize))
            {
                *marca = true;
            }
        }
        let mut nova_posicao: Vec<Option<u32>> = vec![None; self.texturas.len()];
        let mut novas = Vec::new();
        for (t, textura) in std::mem::take(&mut self.texturas).into_iter().enumerate() {
            if textura_em_uso[t] {
                nova_posicao[t] = Some(novas.len() as u32);
                novas.push(textura);
            }
        }
        for (i, aparencia) in self.aparencias.iter_mut().enumerate() {
            if em_uso[i] {
                aparencia.textura_cor = aparencia
                    .textura_cor
                    .and_then(|t| nova_posicao.get(t as usize).copied().flatten());
            } else {
                aparencia.textura_cor = None;
            }
        }
        self.texturas = novas;
        self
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
            esmaecido: false,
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
            esmaecido: false,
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
    pub(super) fn aparencia_metal(&mut self) -> IdAparencia {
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
}
