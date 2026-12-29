//! Virar chapa: a preparação (V1b), que lê o modelo livre e monta as linhas da janela sem gravar nada, e a gravação
//! (V2b), que vira as peças marcadas em chapas num passo só ("Virar chapa"), com as conferências antes.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use acervo::Acervos;
use catalogo::CatalogoDaEmpresa;
use modelo::{
    Chapa, Fitas, Id, Material, Movel, ObjetoLivre, Origem, Papel, Projeto, Transformacao, Tx, Veio,
};
use modelo_livre::alvos::AlvoAresta;
use modelo_livre::placa::{PecaDoDesenho, pecas_do_desenho};
use modelo_livre::{AlvoRef, AlvosLivres, DVec3, ModeloLivre};

use super::Sessao;
use super::desenho_livre::PRAZO_DA_ACAO;
use super::grupos_livres::expandir_para_operar;
use crate::importacao::LimitesDeEspessura;
use crate::materiais_do_acervo::{ImagensLidas, ImagensPendentes, copia_existente, materializar};
use crate::selecao::Item;
use crate::virar_chapa::{
    ChapaSugerida, Conversao, DestinoDaConversao, ErroVirarChapa, LinhaDeConversao,
    MaterialDaLinha, PedidoDeMaterial, ResultadoDaConversao, catalogo_ainda_serve, linha_da_peca,
    materiais_do_desenho,
};

/// O nome do passo de desfazer da conversão.
pub(crate) const NOME_DO_PASSO_VIRAR_CHAPA: &str = "Virar chapa";

impl Sessao {
    /// A conversão do modelo livre `objeto` em chapas: as linhas da janela, sem gravar nada. `alvos` é a escolha da
    /// pessoa (`None`: o desenho inteiro). Sem peça para virar chapa, `NadaEscolhido`.
    pub fn preparar_virar_chapa(
        &self,
        objeto: Id<ObjetoLivre>,
        alvos: Option<&[AlvoRef]>,
    ) -> Result<Conversao, ErroVirarChapa> {
        if self.somente_leitura {
            return Err(ErroVirarChapa::SomenteLeitura);
        }
        let dados = self
            .projeto
            .modelos_livres()
            .obter(objeto)
            .ok_or(ErroVirarChapa::Inexistente)?;
        let modelo = self
            .modelo_livre_do_projeto(objeto)
            .ok_or(ErroVirarChapa::NaoAbre)?;
        // A direção para cima no sistema do objeto: a da obra, levada pela inversa da posição do objeto.
        let cima = DVec3::from_array(dados.posicao.inversa().aplicar_vetor([0.0, 0.0, 1.0]))
            .normalize_or_zero();
        let pecas = pecas_do_desenho(&modelo, cima);
        let pecas = match alvos {
            None => pecas,
            Some(lista) => {
                let (expandida, _) = expandir_para_operar(&modelo, lista);
                // Os alvos livres só se montam quando a escolha tem aresta; o cache do objeto, se está em dia.
                let arestas: Vec<AlvoAresta> =
                    if expandida.iter().any(|a| matches!(a, AlvoRef::Aresta(_))) {
                        let alvos_livres = self
                            .alvos_em_dia(objeto)
                            .unwrap_or_else(|| Arc::new(AlvosLivres::de_modelo(&modelo)));
                        expandida
                            .iter()
                            .filter_map(|a| match a {
                                AlvoRef::Aresta(e) => alvos_livres.aresta(*e).cloned(),
                                _ => None,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                pecas
                    .into_iter()
                    .filter(|p| peca_escolhida(&modelo, &expandida, &arestas, p))
                    .collect()
            }
        };
        if pecas.is_empty() {
            return Err(ErroVirarChapa::NadaEscolhido);
        }
        let limites = LimitesDeEspessura {
            minima: self.padrao_da_empresa.limites.espessura_minima_chapa,
            maxima: self.padrao_da_empresa.limites.espessura_maxima_chapa,
        };
        let linhas: Vec<LinhaDeConversao> = pecas
            .iter()
            .enumerate()
            .map(|(i, p)| linha_da_peca(&self.projeto, p, limites, i))
            .collect();
        let sobra_solta = sobra_com_tudo_marcado(&modelo, &linhas);
        Ok(Conversao::nova(
            objeto,
            dados.geometria.clone(),
            linhas,
            sobra_solta,
        ))
    }

    /// Realça as `faces` do objeto `objeto` (a linha escolhida na janela "Virar chapa"), dentro e fora do modo. Lista
    /// vazia tira o realce. Não muda o projeto nem o histórico.
    pub fn realcar_conversao(&mut self, objeto: Id<ObjetoLivre>, faces: &[u32]) {
        self.realce_da_conversao =
            (!faces.is_empty()).then(|| (objeto, faces.iter().copied().collect::<BTreeSet<u32>>()));
    }

    /// Tira o realce da conversão, se há. Não muda o projeto nem o histórico.
    pub fn tirar_realce_da_conversao(&mut self) {
        self.realce_da_conversao = None;
    }

    /// Os móveis livres (sem receita) do mesmo ambiente do desenho `objeto`, em ordem de número: id e nome com o número.
    pub fn moveis_para_virar_chapa(&self, objeto: Id<ObjetoLivre>) -> Vec<(Id<Movel>, String)> {
        let Some(dados) = self.projeto.modelos_livres().obter(objeto) else {
            return Vec::new();
        };
        let mut moveis: Vec<(Id<Movel>, u32, String)> = self
            .projeto
            .moveis()
            .iter()
            .filter(|(_, m)| m.receita.is_none() && m.ambiente == dados.ambiente)
            .map(|(id, m)| (id, m.numero, self.nome_com_numero(id)))
            .collect();
        moveis.sort_by_key(|(_, numero, _)| *numero);
        moveis.into_iter().map(|(id, _, nome)| (id, nome)).collect()
    }

    /// Vira as peças marcadas de `conversao` em chapas, num passo só ("Virar chapa"). Só grava se tudo confere; qualquer
    /// erro deixa o projeto, o histórico, o modo e a escolha como estavam. `catalogo` é o da empresa: as cópias das
    /// chapas do catálogo entram no projeto no mesmo passo; uma linha cujo código sumiu do catálogo é `Mudou`.
    pub fn virar_chapa(
        &mut self,
        conversao: &Conversao,
        destino: DestinoDaConversao,
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> Result<ResultadoDaConversao, ErroVirarChapa> {
        if self.somente_leitura {
            return Err(ErroVirarChapa::SomenteLeitura);
        }
        let objeto = conversao.objeto();
        let dados = self
            .projeto
            .modelos_livres()
            .obter(objeto)
            .ok_or(ErroVirarChapa::Inexistente)?
            .clone();
        if dados.geometria != *conversao.geometria() {
            return Err(ErroVirarChapa::Mudou);
        }
        let marcadas: Vec<&LinhaDeConversao> =
            conversao.linhas().iter().filter(|l| l.marcada).collect();
        if marcadas.is_empty() {
            return Err(ErroVirarChapa::NadaMarcado);
        }
        // O móvel escolhido: sem receita e do mesmo ambiente. `None`: móvel novo.
        let posicao_do_movel = match destino {
            DestinoDaConversao::MovelNovo => None,
            DestinoDaConversao::Movel(id) => {
                let movel = self
                    .projeto
                    .moveis()
                    .obter(id)
                    .filter(|m| m.receita.is_none() && m.ambiente == dados.ambiente)
                    .ok_or(ErroVirarChapa::DestinoNaoServe)?;
                Some(movel.posicao)
            }
        };
        let pares = pares_da_conversao(&self.projeto, catalogo, &marcadas)?;
        let fontes = fontes_dos_materiais(catalogo, &pares)?;
        // A geometria que fica: o desenho sem as peças marcadas.
        let base = self.base_em_cache(objeto);
        let mut m = match &base {
            Some((pronto, _)) => ModeloLivre::clone(pronto),
            None => self
                .modelo_livre_do_projeto(objeto)
                .ok_or(ErroVirarChapa::NaoAbre)?,
        };
        let alvos = alvos_da_conversao(&m, &marcadas);
        apagar_alvos(&mut m, &alvos)?;
        let desenho_acabou = m.vazio();
        let nova = if desenho_acabou {
            None
        } else {
            let geometria = match &base {
                Some((antes, geometria_antes)) => {
                    modelo_livre::para_geometria_a_partir(antes, geometria_antes, &m)
                }
                None => modelo_livre::para_geometria(&m),
            };
            Some(geometria.map_err(|erro| recusa(&erro.to_string()))?)
        };
        // A posição de cada chapa no móvel: a sugerida no móvel novo; no escolhido, leva do objeto para o móvel.
        let posicoes: Vec<Transformacao> = pares
            .iter()
            .map(|(_, c)| match &posicao_do_movel {
                None => c.posicao,
                Some(posicao) => posicao.inversa().compor(&dados.posicao).compor(&c.posicao),
            })
            .collect();
        let pedidos: Vec<PedidoDeMaterial> = pares
            .iter()
            .filter_map(|(_, c)| match &c.material {
                MaterialDaLinha::Provisorio { origem, nome } => Some(PedidoDeMaterial {
                    nome: nome.clone(),
                    origem: *origem,
                    espessura: c.espessura,
                    tem_veio: c.veio != Veio::Indiferente,
                }),
                MaterialDaLinha::DoProjeto(_) | MaterialDaLinha::DoCatalogo { .. } => None,
            })
            .collect();
        let nome_do_movel = match dados.nome.trim() {
            "" => "Móvel".to_string(),
            nome => nome.to_string(),
        };

        // Outro objeto em edição sai do modo antes da transação: se ficou sem geometria, o passo do vazio é gravado
        // aqui, e não dentro da transação desta conversão. Vem depois de tudo o que pode recusar.
        if self.editando_livre().is_some_and(|outro| outro != objeto) {
            self.sair_da_edicao_livre();
        }
        let nova_para_tx = nova.clone();
        let acervo = self.acervo();
        let mut lidas = ImagensLidas::new();
        let mut pendentes = ImagensPendentes::new();
        let mut avisos = Vec::new();
        let ((movel, chapas), registro) = self
            .projeto
            .transacao(NOME_DO_PASSO_VIRAR_CHAPA, |tx| {
                // Um material por linha, na mesma ordem das linhas marcadas.
                let materiais = materiais_das_linhas(
                    tx,
                    &fontes,
                    &pedidos,
                    acervo.as_deref(),
                    &mut lidas,
                    &mut pendentes,
                    &mut avisos,
                );
                let movel = match destino {
                    DestinoDaConversao::MovelNovo => tx.inserir_movel(Movel {
                        proximo_numero_peca: 1,
                        ambiente: dados.ambiente,
                        nome: nome_do_movel.clone(),
                        posicao: dados.posicao,
                        receita: None,
                        ajustes: vec![],
                        encostado_em: None,
                        etiquetas: dados.etiquetas.clone(),
                        numero: 0,
                        bancada: None,
                    }),
                    DestinoDaConversao::Movel(id) => id,
                };
                let mut chapas = Vec::with_capacity(pares.len());
                for (((linha, c), posicao), material) in pares.iter().zip(&posicoes).zip(materiais)
                {
                    chapas.push(tx.inserir(Chapa {
                        numero: 0,
                        movel,
                        nome: None,
                        origem: Origem::Manual,
                        papel: Papel::Outro(linha.nome.clone()),
                        comprimento: c.comprimento,
                        largura: c.largura,
                        espessura: c.espessura,
                        material,
                        veio: c.veio,
                        fitas: Fitas::default(),
                        usinagens: c.usinagens.clone(),
                        posicao: *posicao,
                        etiquetas: vec![],
                    }));
                }
                match &nova_para_tx {
                    Some(geometria) => {
                        tx.alterar(objeto, |o: &mut ObjetoLivre| {
                            o.geometria = geometria.clone()
                        })?;
                    }
                    None => {
                        tx.remover(objeto)?;
                    }
                }
                Ok((movel, chapas))
            })
            .map_err(|erro| recusa(&erro.to_string()))?;

        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        match nova {
            Some(geometria) => self.guardar_modelo_livre(objeto, geometria, m),
            None => {
                self.malhas_livres.remove(&objeto);
                self.falhas_livres.remove(&objeto);
            }
        }
        self.resto_do_arquivo_guardado = None;
        // Fecha o modo sem gravar passo: o objeto convertido já saiu do projeto ou ainda tem geometria, então
        // `sair_da_edicao_livre` não gravaria o passo do vazio aqui.
        self.fechar_modo();
        // O realce era da linha convertida: o objeto (ou as faces) já não é o que a janela mostrava.
        self.tirar_realce_da_conversao();
        self.invalidar_cena();
        self.atualizar_malhas_livres();
        self.selecao.selecionar_so(Item::Movel(movel));

        self.mensagem = mensagem_da_conversao(marcadas.len(), conversao.provisorias(), &avisos);
        Ok(ResultadoDaConversao {
            movel,
            chapas,
            desenho_acabou,
            avisos,
        })
    }
}

/// A frase de recusa do núcleo, com " Nada foi alterado." no fim.
fn recusa(frase: &str) -> ErroVirarChapa {
    ErroVirarChapa::Recusado(format!("{frase} Nada foi alterado."))
}

/// A mensagem do passo "Virar chapa": quantas peças viraram, quantas ficaram com material a definir e, no fim, os
/// avisos do acervo (um espaço antes de cada um), para não sumirem da tela.
fn mensagem_da_conversao(n: usize, k: usize, avisos: &[String]) -> String {
    let mut mensagem = if n == 1 {
        "1 peça virou chapa.".to_string()
    } else {
        format!("{n} peças viraram chapa.")
    };
    if k > 0 {
        mensagem.push_str(&format!(
            " {k} com material a definir: escolha o material antes do corte."
        ));
    }
    for aviso in avisos {
        mensagem.push(' ');
        mensagem.push_str(aviso);
    }
    mensagem
}

/// Tira `alvos` de `m`, do jeito da gravação. As curvas das arestas alvo saem antes: `apagar` estende cada aresta à
/// curva inteira (o mesmo id de curva e grupo), e sem isso levaria as de fora da peça. A curva sai só de `m`.
fn apagar_alvos(m: &mut ModeloLivre, alvos: &[AlvoRef]) -> Result<(), ErroVirarChapa> {
    let arestas_alvo: Vec<u32> = alvos
        .iter()
        .filter_map(|a| match a {
            AlvoRef::Aresta(id) => Some(*id),
            _ => None,
        })
        .collect();
    m.operar(Some(PRAZO_DA_ACAO), |modelo| {
        for id in &arestas_alvo {
            if let Some(e) = modelo.edges.get_mut(id) {
                e.curve = None;
            }
        }
        Ok(())
    })
    .map_err(|erro| recusa(&erro.to_string()))?;
    modelo_livre::desenho::apagar(m, alvos, Some(PRAZO_DA_ACAO))
        .map_err(|erro| recusa(&erro.to_string()))?;
    Ok(())
}

/// Se sobra algo no desenho quando as peças que servem são todas apagadas, pelo mesmo caminho da gravação (uma cópia
/// do modelo, sem gravar). Conta também as peças de fora da escolha, que não são linha. Um erro do apagar conta como
/// sobra: o desenho fica, e a gravação dirá o motivo.
///
/// Custo: cerca de metade do preparo, cresce em linha reta com as caixas (em debug, 22 ms para 36 ms com 100 caixas,
/// medido em 28/12/2026). Custo aceito na rodada 1 das correções V3a; se pesar, o caminho é contar a sobra sem clonar o modelo.
fn sobra_com_tudo_marcado(modelo: &ModeloLivre, linhas: &[LinhaDeConversao]) -> bool {
    let marcadas: Vec<&LinhaDeConversao> = linhas.iter().filter(|l| l.chapa.is_some()).collect();
    let mut m = modelo.clone();
    let alvos = alvos_da_conversao(&m, &marcadas);
    match apagar_alvos(&mut m, &alvos) {
        Ok(()) => !m.vazio(),
        Err(_) => true,
    }
}

/// Cada linha marcada tem de ainda bater com o projeto: o material existe e tem a espessura da linha. Devolve o par
/// (linha, chapa) de cada uma, na mesma ordem; a primeira que não bate é `Mudou`.
fn pares_da_conversao<'a>(
    projeto: &Projeto,
    catalogo: Option<&CatalogoDaEmpresa>,
    marcadas: &[&'a LinhaDeConversao],
) -> Result<Vec<(&'a LinhaDeConversao, &'a ChapaSugerida)>, ErroVirarChapa> {
    let mut pares: Vec<(&'a LinhaDeConversao, &'a ChapaSugerida)> =
        Vec::with_capacity(marcadas.len());
    for linha in marcadas {
        let chapa = linha.chapa.as_ref().ok_or(ErroVirarChapa::Mudou)?;
        match &chapa.material {
            MaterialDaLinha::DoProjeto(id) => {
                let serve = projeto
                    .materiais()
                    .obter(*id)
                    .is_some_and(|m| m.e_chapa() && m.espessura() == Some(chapa.espessura));
                if !serve {
                    return Err(ErroVirarChapa::Mudou);
                }
            }
            MaterialDaLinha::DoCatalogo { codigo, .. } => {
                let mat = catalogo.and_then(|c| c.material(codigo));
                if !mat.is_some_and(|m| catalogo_ainda_serve(chapa, m)) {
                    return Err(ErroVirarChapa::Mudou);
                }
            }
            MaterialDaLinha::Provisorio {
                origem: Some(id), ..
            } => {
                if projeto.materiais().obter(*id).is_none() {
                    return Err(ErroVirarChapa::Mudou);
                }
            }
            MaterialDaLinha::Provisorio { origem: None, .. } => {}
        }
        pares.push((linha, chapa));
    }
    Ok(pares)
}

/// De onde vem o material de cada linha marcada: do projeto, uma cópia do catálogo (trazida dentro da transação), ou
/// provisório. Fica pronto antes de qualquer mudança.
enum Fonte {
    DoProjeto(Id<Material>),
    DoCatalogo(Box<Material>),
    Provisorio,
}

/// A fonte de cada par (na ordem dos pares). Código do catálogo que não está mais nele: `Mudou`.
fn fontes_dos_materiais(
    catalogo: Option<&CatalogoDaEmpresa>,
    pares: &[(&LinhaDeConversao, &ChapaSugerida)],
) -> Result<Vec<Fonte>, ErroVirarChapa> {
    pares
        .iter()
        .map(|(_, c)| match &c.material {
            MaterialDaLinha::DoProjeto(id) => Ok(Fonte::DoProjeto(*id)),
            MaterialDaLinha::DoCatalogo { codigo, .. } => catalogo
                .and_then(|cat| cat.material(codigo))
                .map(|mat| Fonte::DoCatalogo(Box::new(mat.clone())))
                .ok_or(ErroVirarChapa::Mudou),
            MaterialDaLinha::Provisorio { .. } => Ok(Fonte::Provisorio),
        })
        .collect()
}

/// O material de cada linha, na ordem, dentro da transação de "Virar chapa": o do projeto; a cópia do catálogo (a que o
/// projeto já tem, se há; senão a nova, materializada com as imagens do acervo); ou o provisório dos `pedidos`. Duas
/// linhas com o mesmo código ficam com uma cópia só, porque a segunda acha a primeira.
fn materiais_das_linhas(
    tx: &mut Tx<'_>,
    fontes: &[Fonte],
    pedidos: &[PedidoDeMaterial],
    acervo: Option<&Acervos>,
    lidas: &mut ImagensLidas,
    pendentes: &mut ImagensPendentes,
    avisos: &mut Vec<String>,
) -> Vec<Id<Material>> {
    let mut provisorios = materiais_do_desenho(tx, pedidos).into_iter();
    let mut materiais = Vec::with_capacity(fontes.len());
    for fonte in fontes {
        match fonte {
            Fonte::DoProjeto(id) => materiais.push(*id),
            Fonte::DoCatalogo(mat) => {
                let id = match copia_existente(tx.projeto().materiais(), mat) {
                    Some(id) => id,
                    None => {
                        let copia =
                            materializar(tx, (**mat).clone(), acervo, lidas, pendentes, avisos);
                        tx.inserir(copia)
                    }
                };
                materiais.push(id);
            }
            Fonte::Provisorio => {
                if let Some(id) = provisorios.next() {
                    materiais.push(id);
                }
            }
        }
    }
    materiais
}

/// Os alvos que saem com as peças marcadas: as faces delas, e as arestas com as duas pontas numa mesma peça marcada (do
/// grupo dela) que nenhuma face que fica usa como lado. Uma passada pelas faces que ficam e outra pelas arestas.
fn alvos_da_conversao(m: &ModeloLivre, marcadas: &[&LinhaDeConversao]) -> Vec<AlvoRef> {
    let modelo = m.modelo();
    let faces_saem: BTreeSet<u32> = marcadas
        .iter()
        .flat_map(|l| l.faces.iter().copied())
        .collect();
    let mut alvos: Vec<AlvoRef> = faces_saem.iter().map(|f| AlvoRef::Face(*f)).collect();

    // Os lados das faces que ficam, por par de vértices: uma face que fica usa o lado, de qualquer grupo.
    let mut lados_que_ficam: BTreeSet<(u32, u32)> = BTreeSet::new();
    for (f, face) in &modelo.faces {
        if faces_saem.contains(f) {
            continue;
        }
        for laco in face.loops() {
            let pontos: Vec<u32> = laco.to_vec();
            for i in 0..pontos.len() {
                lados_que_ficam.insert(lado(pontos[i], pontos[(i + 1) % pontos.len()]));
            }
        }
    }

    // Por (grupo, vértice), as peças marcadas que o têm. O grupo da peça é o da primeira face dela.
    let mut donos = BTreeMap::new();
    for (k, linha) in marcadas.iter().enumerate() {
        let Some(grupo) = linha
            .faces
            .first()
            .and_then(|f| modelo.faces.get(f))
            .map(|face| face.group)
        else {
            continue;
        };
        for f in &linha.faces {
            let Some(face) = modelo.faces.get(f) else {
                continue;
            };
            for laco in face.loops() {
                for v in laco.iter().copied() {
                    donos
                        .entry((grupo, v))
                        .or_insert_with(BTreeSet::new)
                        .insert(k);
                }
            }
        }
    }

    // Uma volta nas arestas: a que tem as duas pontas numa mesma peça marcada, do grupo dela, e não é lado de face que fica.
    for (id, e) in &modelo.edges {
        let (Some(da_ponta_a), Some(da_ponta_b)) =
            (donos.get(&(e.group, e.a)), donos.get(&(e.group, e.b)))
        else {
            continue;
        };
        if da_ponta_a.is_disjoint(da_ponta_b) || lados_que_ficam.contains(&lado(e.a, e.b)) {
            continue;
        }
        alvos.push(AlvoRef::Aresta(*id));
    }
    alvos
}

/// O lado entre dois vértices, com o menor primeiro: não depende do sentido do laço.
fn lado(a: u32, b: u32) -> (u32, u32) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A peça que a escolha pega: a instância da lista; ou uma face da lista; ou uma face que usa uma aresta da lista, no
/// mesmo grupo. Vértice não conta.
fn peca_escolhida(
    modelo: &ModeloLivre,
    lista: &[AlvoRef],
    arestas: &[AlvoAresta],
    peca: &PecaDoDesenho,
) -> bool {
    if let Some(instancia) = peca.instancia {
        return lista.contains(&AlvoRef::Instancia(instancia));
    }
    peca.faces
        .iter()
        .any(|f| lista.contains(&AlvoRef::Face(*f)))
        || arestas.iter().any(|a| {
            a.grupo == peca.grupo
                && peca
                    .faces
                    .iter()
                    .any(|f| face_usa_a_aresta(modelo, *f, a.vertices))
        })
}

/// Se as duas pontas `[a, b]` são vizinhas num laço (contorno ou furo) da face.
fn face_usa_a_aresta(modelo: &ModeloLivre, face: u32, [a, b]: [u32; 2]) -> bool {
    let Some(f) = modelo.modelo().faces.get(&face) else {
        return false;
    };
    std::iter::once(&f.outer).chain(f.holes.iter()).any(|laco| {
        let n = laco.len();
        (0..n).any(|i| {
            let (x, y) = (laco[i], laco[(i + 1) % n]);
            (x == a && y == b) || (x == b && y == a)
        })
    })
}
