//! Ligar (E6b): dois cliques em pontos de instalação criam um eletroduto. A conta é a de
//! `ligar_pontos` (`preparar_ligacao`, na sessão); aqui ficam o primeiro ponto em curso, a busca do
//! ponto no clique (o símbolo, ou o contorno fechado de tomada e quadro), a prévia e a gravação pela
//! transação da planta. Imita a Comanda (`comanda.rs`).

use std::collections::BTreeMap;

use cad2d::exibicao::FormaPrimitiva;
use cad2d::vistas::Escopo;
use modelo::{Entidade2D, Erro, Fase, Id, Ponto, Ponto2D, PontoPlanta, Projeto, TipoDePonto};

use super::curva_do_eletroduto::meio_do_arco;
use super::mundo::Mundo;
use super::vista::item_do_modelo;
use super::{InstalacoesNaPlanta, Planta, Verbo};
use crate::selecao::Item;
use crate::sessao::eletrodutos::preparar_ligacao;

/// Distância, em mm, para dois vértices do contorno contarem como o mesmo ponto.
const TOLERANCIA_DO_CONTORNO: f64 = 0.01;

/// O comando Ligar em curso: o primeiro ponto escolhido (`None`: o próximo clique é o primeiro) e
/// onde ele está na planta, de onde sai a prévia.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LigarEmCurso {
    pub primeiro: Option<Id<Ponto>>,
    pub posicao: Option<Ponto2D>,
    /// A vista e o nível em que o primeiro ponto foi escolhido: se mudarem, o primeiro se solta.
    pub escopo: Option<Escopo>,
    /// A instalação (seletor) em que o primeiro ponto foi escolhido: se mudar, o primeiro se solta.
    pub instalacao: Option<InstalacoesNaPlanta>,
}

/// Qualquer ponto de instalação liga. A busca só lê os pontos visíveis da vista gerada; quem recusa
/// o par é `preparar_ligacao`.
pub(crate) fn ponto_ligavel(_tipo: TipoDePonto) -> bool {
    true
}

fn distancia(a: Ponto2D, b: Ponto2D) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// O contorno fechado dos segmentos, na ordem em que se encadeiam. `None` se não formam um único laço.
fn contorno_fechado(lados: &[(Ponto2D, Ponto2D)]) -> Option<Vec<Ponto2D>> {
    if lados.len() < 3 {
        return None;
    }
    let perto = |p: Ponto2D, q: Ponto2D| distancia(p, q) <= TOLERANCIA_DO_CONTORNO;
    let mut usados = vec![false; lados.len()];
    usados[0] = true;
    let mut vertices = vec![lados[0].0, lados[0].1];
    loop {
        let ultimo = *vertices.last()?;
        if usados.iter().all(|u| *u) {
            return perto(ultimo, vertices[0]).then(|| vertices[..vertices.len() - 1].to_vec());
        }
        let i = (0..lados.len())
            .find(|&i| !usados[i] && (perto(lados[i].0, ultimo) || perto(lados[i].1, ultimo)))?;
        usados[i] = true;
        let (a, b) = lados[i];
        vertices.push(if perto(a, ultimo) { b } else { a });
    }
}

/// A posição do ponto na planta, para a prévia.
fn posicao_de(projeto: &Projeto, ponto: Id<Ponto>) -> Option<Ponto2D> {
    let p = projeto.pontos().obter(ponto)?;
    modelo::posicao_do_ponto_em_planta(projeto, p).map(|q| Ponto2D::novo(q.x, q.y))
}

impl Planta {
    /// O Ligar em curso, se o comando Ligar está ativo.
    pub fn ligar_em_curso(&self) -> Option<&LigarEmCurso> {
        if self.comando_ativo() != Some(Verbo::Ligar) {
            return None;
        }
        self.ligar.as_ref()
    }

    /// As conferências do Ligar: planta na tela e instalação Luz, Força ou Dados e TV. O começo e o
    /// clique usam as mesmas mensagens.
    pub(super) fn conferir_ligar(&self, projeto: &Projeto) -> Result<(), String> {
        if self.escopo_da_tela().is_none() {
            return Err("Escolha a Planta no seletor para ligar pontos.".to_owned());
        }
        let aceitas = [
            InstalacoesNaPlanta::Luz,
            InstalacoesNaPlanta::Forca,
            InstalacoesNaPlanta::DadosETv,
        ];
        if !aceitas.contains(&self.instalacoes(projeto)) {
            return Err("Escolha Luz ou Força em Instalações para ligar pontos.".to_owned());
        }
        Ok(())
    }

    /// As recusas do começo do Ligar: as mesmas da conferência.
    pub(super) fn comecar_ligar(&self, mundo: &Mundo<'_>) -> Result<LigarEmCurso, String> {
        self.conferir_ligar(mundo.projeto)?;
        Ok(LigarEmCurso::default())
    }

    /// Solta o primeiro ponto (se houver) e tira a prévia. Nada é gravado.
    pub(super) fn soltar_primeiro_do_ligar(&mut self) {
        self.ligar = Some(LigarEmCurso::default());
        if let Some(maq) = self.maquina.as_mut() {
            maq.definir_primeiro_do_ligar(None);
        }
    }

    /// A busca do ponto no clique: primeiro o símbolo (anel, ou luz pelo meio), depois o contorno
    /// fechado de tomada e quadro. Com mais de um contorno, vale o de centro mais perto; empate, o id
    /// menor.
    fn ponto_do_ligar_em(&mut self, mundo: &Mundo<'_>, p: Ponto2D) -> Option<Id<Ponto>> {
        self.ponto_em(mundo, p, ponto_ligavel)
            .or_else(|| self.ponto_pelo_contorno(mundo, p))
    }

    /// O ponto cujo contorno fechado (tomada: triângulo; quadro: retângulo) contém `p`. Junta os
    /// segmentos de cada entidade do ponto, fecha o laço e confere com `ponto_no_poligono`.
    fn ponto_pelo_contorno(&mut self, mundo: &Mundo<'_>, p: Ponto2D) -> Option<Id<Ponto>> {
        self.garantir_caches(mundo);
        let (_, v) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())?;
        let mut lados: BTreeMap<Id<Entidade2D>, Vec<(Ponto2D, Ponto2D)>> = BTreeMap::new();
        for pr in &v.exibicao.primitivas {
            if let (Some(origem), FormaPrimitiva::Segmento { a, b }) = (pr.origem, &pr.forma) {
                lados.entry(origem).or_default().push((*a, *b));
            }
        }
        let mut melhor: Option<(f64, Id<Ponto>)> = None;
        for (origem, segmentos) in &lados {
            let Some(&uuid) = v.objetos.por_entidade.get(origem) else {
                continue;
            };
            let Some(Item::Ponto(id)) = item_do_modelo(mundo.projeto, uuid) else {
                continue;
            };
            if mundo.projeto.pontos().obter(id).is_none() {
                continue;
            }
            let Some(contorno) = contorno_fechado(segmentos) else {
                continue;
            };
            let poligono: Vec<PontoPlanta> = contorno
                .iter()
                .map(|q| PontoPlanta { x: q.x, y: q.y })
                .collect();
            if !modelo::ponto_no_poligono(PontoPlanta { x: p.x, y: p.y }, &poligono) {
                continue;
            }
            let n = contorno.len() as f64;
            let centro = Ponto2D::novo(
                contorno.iter().map(|q| q.x).sum::<f64>() / n,
                contorno.iter().map(|q| q.y).sum::<f64>() / n,
            );
            let d = distancia(centro, p);
            if melhor.is_none_or(|(md, mid)| d < md || (d == md && id < mid)) {
                melhor = Some((d, id));
            }
        }
        melhor.map(|(_, id)| id)
    }

    /// Confere o primeiro ponto guardado com a planta de agora. Vista, nível ou instalação mudaram:
    /// solta com a mensagem da vista. Ponto que sumiu: solta. Ponto que só mudou de lugar: leva a
    /// prévia junto, sem mensagem. Devolve se soltou (quem chama não usa o clique que solta). Sem
    /// Ligar ou sem primeiro ponto, não faz nada.
    pub(super) fn conferir_primeiro_do_ligar(&mut self, projeto: &Projeto) -> bool {
        if self.comando_ativo() != Some(Verbo::Ligar) {
            return false;
        }
        let Some(estado) = self.ligar.clone() else {
            return false;
        };
        let Some(a) = estado.primeiro else {
            return false;
        };
        let mudou_a_vista = estado.escopo != self.escopo_da_tela();
        let mudou_a_instalacao = estado.instalacao != Some(self.instalacoes(projeto));
        if mudou_a_vista || mudou_a_instalacao {
            self.soltar_primeiro_do_ligar();
            self.linha
                .erro("Clique no primeiro ponto de novo: a vista mudou.");
            self.pedir_de_novo();
            return true;
        }
        match posicao_de(projeto, a) {
            None => {
                self.soltar_primeiro_do_ligar();
                self.linha.erro("Esse ponto não existe mais.");
                self.pedir_de_novo();
                true
            }
            Some(pos) => {
                if estado.posicao != Some(pos) {
                    self.ligar = Some(LigarEmCurso {
                        posicao: Some(pos),
                        ..estado
                    });
                    if let Some(maq) = self.maquina.as_mut() {
                        maq.definir_primeiro_do_ligar(Some(pos));
                    }
                }
                false
            }
        }
    }

    /// Um clique com o Ligar. O primeiro guarda o ponto; o segundo cria o eletroduto pela conta de
    /// `preparar_ligacao`. Erro: a mensagem, nada gravado, e o comando segue pedindo o segundo ponto.
    /// Seletor trocado ou primeiro ponto sumido: solta o primeiro com a mensagem do caso.
    pub(super) fn clicar_no_ligar(&mut self, mundo: &mut Mundo<'_>, clique: Ponto2D) {
        if let Err(msg) = self.conferir_ligar(mundo.projeto) {
            if self.ligar.as_ref().is_some_and(|l| l.primeiro.is_some()) {
                self.soltar_primeiro_do_ligar();
            }
            self.linha.erro(msg);
            return;
        }
        if self.conferir_primeiro_do_ligar(mundo.projeto) {
            return;
        }
        let Some(estado) = self.ligar.clone() else {
            self.linha.erro("Clique num ponto de instalação.");
            return;
        };
        let atual = self.escopo_da_tela();
        let ponto = {
            let m: &Mundo<'_> = mundo;
            self.ponto_do_ligar_em(m, clique)
        };
        let Some(ponto) = ponto else {
            self.linha.erro("Clique num ponto de instalação.");
            return;
        };
        if mundo
            .projeto
            .pontos()
            .obter(ponto)
            .is_some_and(|q| q.fase == Fase::Demolir)
        {
            self.linha.erro("Este ponto é a demolir.");
            return;
        }
        let Some(a) = estado.primeiro else {
            let posicao = posicao_de(mundo.projeto, ponto);
            let instalacao = Some(self.instalacoes(mundo.projeto));
            self.ligar = Some(LigarEmCurso {
                primeiro: Some(ponto),
                posicao,
                escopo: atual,
                instalacao,
            });
            if let Some(maq) = self.maquina.as_mut() {
                maq.definir_primeiro_do_ligar(posicao);
            }
            self.linha.pedir("Clique no segundo ponto:");
            return;
        };
        let (recusado, novo) = match preparar_ligacao(mundo.projeto, a, ponto) {
            Ok(par) => par,
            Err(msg) => {
                self.linha.erro(msg);
                return;
            }
        };
        let gravou = mundo.transacao(
            "Ligar pontos",
            |tx: &mut modelo::Tx<'_>| -> Result<(), Erro> {
                match recusado {
                    Some(id) => {
                        tx.alterar(id, |e| *e = novo)?;
                    }
                    None => {
                        tx.inserir(novo);
                    }
                }
                Ok(())
            },
        );
        match gravou {
            Ok(()) => {
                self.mudancas += 1;
                let topo = mundo.historico.id_do_topo();
                if let Some(maq) = self.maquina.as_mut() {
                    maq.contar_gravada(topo);
                }
                self.soltar_primeiro_do_ligar();
                self.linha.info("Eletroduto criado.");
            }
            Err(erro) => self.linha.erro(erro),
        }
    }
}

impl Planta {
    /// Vista ou nível trocados: se o primeiro ponto do Ligar era de outra vista, solta-o na hora.
    pub(super) fn conferir_escopo_do_ligar(&mut self) {
        if self.comando_ativo() != Some(Verbo::Ligar) {
            return;
        }
        let Some(estado) = self.ligar.clone() else {
            return;
        };
        if estado.primeiro.is_some() && estado.escopo != self.escopo_da_tela() {
            self.soltar_primeiro_do_ligar();
            self.linha
                .erro("Clique no primeiro ponto de novo: a vista mudou.");
            self.pedir_de_novo();
        }
    }

    /// Mostra o ponto `p`: se ele já está na área visível (com 40 px de margem em cada lado), não faz
    /// nada; senão desloca a visão, sem mudar o zoom, para `p` ficar no centro.
    pub fn mostrar_posicao(&mut self, p: Ponto2D) {
        const MARGEM_PX: f64 = 40.0;
        // A faixa de baixo cobre o rodapé: a margem de baixo é maior.
        const MARGEM_DE_BAIXO_PX: f64 = 96.0;
        let (largura, altura) = self.visao.tamanho();
        let t = self.visao.para_tela(p);
        let dentro = t.0 >= MARGEM_PX
            && t.0 <= largura - MARGEM_PX
            && t.1 >= MARGEM_PX
            && t.1 <= altura - MARGEM_DE_BAIXO_PX;
        if !dentro {
            self.visao.definir_centro(p);
        }
    }

    /// Mostra um item da planta: o ponto pela posição dele; o eletroduto pelo meio do arco. Outros
    /// itens, ou um item sem posição, não fazem nada.
    pub fn mostrar_item(&mut self, projeto: &Projeto, item: Item) {
        let alvo = match item {
            Item::Ponto(id) => posicao_de(projeto, id),
            Item::Eletroduto(id) => {
                let Some(e) = projeto.eletrodutos().obter(id) else {
                    return;
                };
                let (Some(pa), Some(pb)) = (posicao_de(projeto, e.a), posicao_de(projeto, e.b))
                else {
                    return;
                };
                meio_do_arco(
                    PontoPlanta { x: pa.x, y: pa.y },
                    PontoPlanta { x: pb.x, y: pb.y },
                    e.flecha,
                )
                .map(|m| Ponto2D::novo(m.x, m.y))
                .or_else(|| posicao_de(projeto, e.a))
            }
            _ => None,
        };
        if let Some(p) = alvo {
            self.mostrar_posicao(p);
        }
    }
}
