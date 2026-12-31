//! A tela de importação de modelo 3D: o estado dela e a tradução dele para a tela.
//!
//! Toda a decisão (sugestões de chapa, unidade, veio, o que entra no projeto) mora em
//! `editor::importacao`; aqui só se guarda o que é da **tela**: qual linha está selecionada,
//! como a pessoa escolheu entrar, a órbita da câmera da prévia e o arrasto do mouse. Nada
//! disto toca no Slint ou na GPU, para dar para testar sem janela. O que precisa do Slint
//! (espelhar as listas, ligar os callbacks) e do `Renderizador` fica em `main.rs`.

use std::sync::Arc;

use editor::importacao::{
    Escopo, EstadoDeSaude, LinhaDaArvore, RespostaDeDecisao, Sugestao, UNIDADES, texto_mm,
};
use editor::peso::{PrevisaoDoTeto, previsao_do_teto_ao_importar};
use editor::{ComoEntra, DadosDaRemessa, ErroImportar, Importacao, ResultadoDaImportacao, Sessao};
use modelo::{ParteDaMalha, Projecao, Veio};
use vista3d::limite_de_malha::triangulos_em_texto;
use vista3d::{CameraVista, CenaVista, Linha3d};

use crate::trabalho_de_bloco::{Calculo, MENSAGEM_FALHA};
use crate::{ImportacaoUi, Janela};
use slint::ComponentHandle;

/// O que o detalhe diz de uma peça que não cabe na chapa inteira provisória (2750 × 1850 mm).
const AVISO_MAIOR_QUE_A_CHAPA: &str = "Maior que a chapa provisória (2750 × 1850 mm): a verificação vai acusar. Pode marcar assim mesmo.";

/// Passo de zoom por "marca" da roda (1,0 = sem mudança).
const ZOOM_POR_PASSO: f64 = 1.12;
/// Limites do zoom em relação ao enquadramento inicial.
const ZOOM_MINIMO: f64 = 0.15;
const ZOOM_MAXIMO: f64 = 30.0;
/// Graus de órbita por pixel arrastado.
const GRAUS_POR_PIXEL: f64 = 0.4;
/// Distância (px) a partir da qual o botão apertado vira arrasto e deixa de ser clique.
const LIMIAR_DE_CLIQUE: f64 = 4.0;
/// A elevação nunca chega aos polos (a câmera usa Z para cima).
const ELEVACAO_MAXIMA: f64 = 85.0;
/// Azimute e elevação da vista isométrica do enquadramento inicial (graus).
const AZIMUTE_ISOMETRICO: f64 = 45.0;

/// A elevação isométrica: `atan(1 / sqrt 2)`, a mesma de `vista3d::camera_isometrica`.
fn elevacao_isometrica() -> f64 {
    (1.0f64 / 2.0f64.sqrt()).atan().to_degrees()
}

/// Uma linha da árvore, já em texto, como a tela a mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaTela {
    pub nome: String,
    pub nivel: i32,
    /// Tem sugestão de chapa (a caixa de marcar aparece).
    pub tem_sugestao: bool,
    pub marcada: bool,
    pub travada: bool,
    pub selecionada: bool,
    /// "18 × 400 × 600 mm" (espessura × largura × comprimento) ou, sem sugestão, o que o nó é.
    pub detalhe: String,
    /// O nó só agrupa outros (sem malha).
    pub so_grupo: bool,
}

/// O painel de detalhe da linha selecionada, em texto.
#[derive(Clone, Debug, PartialEq)]
pub struct DetalheTela {
    pub nome: String,
    pub espessura: String,
    pub largura: String,
    pub comprimento: String,
    pub material: String,
    pub cor: Option<[u8; 3]>,
    pub veio: String,
    pub pode_girar_veio: bool,
    /// Há veio a girar em alguma peça marcada do mesmo material do modelo (o botão "Girar veio
    /// de todas as peças deste material" fica habilitado).
    pub pode_girar_veio_do_material: bool,
    pub marcada: bool,
    pub travada: bool,
    pub motivo: String,
    /// Aviso da peça que continua marcável: maior que a chapa inteira provisória. Vazio = nada.
    pub aviso: String,
}

/// Quais botões de marcar em lote têm efeito agora. Os sem efeito ficam desabilitados.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lotes {
    pub marcar_todas: bool,
    pub desmarcar_todas: bool,
    /// "Marcar todas deste material" (da peça selecionada).
    pub marcar_material: bool,
    /// "Marcar este grupo" (a linha selecionada e o que está embaixo dela).
    pub marcar_grupo: bool,
    pub desmarcar_grupo: bool,
}

/// O que a prévia pede a quem tem a GPU depois de um movimento do mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pedido {
    /// Nada a fazer.
    Nada,
    /// A câmera mudou: redesenhar a prévia.
    Redesenhar,
    /// Clique sem arrasto em `(x, y)` (pixels da prévia): ler o id da imagem de id ali.
    Escolher(u32, u32),
}

#[derive(Clone, Copy, Debug)]
struct Arrasto {
    inicio: (f64, f64),
    ultimo: (f64, f64),
    moveu: bool,
}

/// Um achado da seção "Saúde do bloco", pronto para a interface.
/// Todos os textos descritivos (`o_que_e`, `o_que_acontece`, `o_que_fazer`) vêm exclusivamente
/// de [`inspecao::textos`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AchadoTela {
    pub codigo: String,
    /// `"bloqueante"`, `"grave"`, `"aviso"` ou `"informacao"`.
    pub gravidade: String,
    pub corrigido_automaticamente: bool,
    pub pede_confirmacao: bool,
    /// Índice em `Importacao::decisoes()`, ou `-1` quando não pede decisão.
    pub indice_decisao: i32,
    /// `0` = pendente, `1` = aplicar, `2` = manter.
    pub resposta_decisao: i32,
    pub o_que_e: String,
    pub o_que_acontece: String,
    pub o_que_fazer: String,
    pub rotulo_aplicar: String,
    pub rotulo_manter: String,
    pub aplicar_desabilitado: bool,
    pub dica_aplicar: String,
}

/// Resumo e listas de achados da faixa "Saúde do bloco" na tela de importação.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaudeTela {
    /// `"saudavel"`, `"corrigido"`, `"decisao"` ou `"isolado"`.
    pub nivel: String,
    pub frase_topo: String,
    /// Aviso quando o exame automático falhou (`B00`); vazio no caminho normal.
    pub aviso_exame: String,
    pub pode_confirmar: bool,
    pub decisoes_pendentes: usize,
    /// Por que "Importar" está desligado, para mostrar ao lado do botão; vazio quando ele vale.
    pub motivo_do_bloqueio: String,
    /// Achados que pedem decisão. Ficam fora da lista rolável do laudo, sempre à vista: sem a
    /// resposta deles a importação não continua.
    pub perguntas: Vec<AchadoTela>,
    /// Achados de gravidade Bloqueante, Grave ou Aviso que não pedem decisão.
    pub achados_principais: Vec<AchadoTela>,
    /// Achados de gravidade Informação (ficam atrás de "Mostrar detalhes").
    pub achados_informacao: Vec<AchadoTela>,
}

/// Estado da tela dedicada quando o arquivo não abre (`B18`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelaArquivoNaoAbre {
    pub nome_arquivo: String,
    pub o_que_e: String,
    pub o_que_acontece: String,
    pub o_que_fazer: String,
}

impl TelaArquivoNaoAbre {
    /// Monta a tela B18 usando exclusivamente [`inspecao::textos`].
    pub fn de_laudo(nome_arquivo: String, laudo: &inspecao::Laudo) -> Self {
        let textos = laudo
            .achados
            .first()
            .map(inspecao::textos)
            .unwrap_or_else(|| {
                let fallback = inspecao::Achado {
                    codigo: inspecao::Codigo::B18,
                    gravidade: inspecao::Gravidade::Bloqueante,
                    correcao: inspecao::Correcao::Nenhuma,
                    parte: None,
                    quantidade: 1,
                    medida: None,
                    dados_extras: None,
                };
                inspecao::textos(&fallback)
            });
        Self {
            nome_arquivo,
            o_que_e: textos.o_que_e,
            o_que_acontece: textos.o_que_acontece,
            o_que_fazer: textos.o_que_fazer,
        }
    }
}

fn formatar_cm_botao(cm: f64) -> String {
    if !cm.is_finite() || cm <= 0.0 {
        return String::new();
    }
    if (cm - cm.round()).abs() < 0.05 {
        format!("{} cm", cm.round() as i64)
    } else {
        format!("{:.1} cm", cm).replace('.', ",")
    }
}
/// Uma resposta a decisão (com `aplicar`) ou uma troca de unidade, como a tela pediu.
#[derive(Clone, Copy, Debug)]
enum PedidoDeTrabalho {
    Decisao { indice: usize },
    Unidade { mm: f64 },
}

/// A seleção de quando a troca de unidade começou: a peça e a identidade dela, que a troca não muda.
#[derive(Clone, Debug, Default)]
struct ContextoDaUnidade {
    parte: Option<ParteDaMalha>,
    identidade: Option<editor::IdentidadeDaParte>,
}

/// O trabalho em segundo plano da tela: o pedido, a seleção de antes e o cálculo que devolve a
/// importação nova (ou a mensagem de recusa).
struct Trabalho {
    pedido: PedidoDeTrabalho,
    contexto: ContextoDaUnidade,
    calculo: Calculo<(Importacao, Result<(), String>)>,
}

/// A recusa de um pedido enquanto a importação está sendo recalculada em segundo plano.
const MENSAGEM_TRABALHANDO: &str = "A importação está sendo recalculada; espere ela terminar.";

/// A unidade em milímetros da posição `indice` de [`UNIDADES`].
fn mm_da_unidade(indice: usize) -> Result<f64, ErroImportar> {
    UNIDADES
        .get(indice)
        .map(|(_, mm)| *mm)
        .ok_or(ErroImportar::UnidadeInvalida)
}

/// A importação aberta e o estado da tela dela.
pub struct TelaDeImportacao {
    importacao: Importacao,
    cena: Arc<CenaVista>,
    partes: Vec<ParteDaMalha>,
    /// Muda a cada vez que a cena da prévia é refeita (troca de unidade).
    versao_da_cena: u64,
    linhas: Vec<LinhaDaArvore>,
    /// Para cada nó da cena, os ids da prévia das partes dele (com o corpo de cada uma).
    ids_por_no: Vec<Vec<(Option<usize>, u32)>>,
    /// Para cada nó da cena, a linha da árvore dele (`corpo: None`).
    linha_do_no: Vec<Option<usize>>,
    selecionada: Option<usize>,
    /// Os ids da prévia a destacar para a linha selecionada: calculados quando a seleção ou a
    /// cena mudam, e não a cada quadro.
    destacados: Vec<u32>,
    como: ComoEntra,
    azimute: f64,
    elevacao: f64,
    zoom: f64,
    anotacoes: Vec<Linha3d>,
    arrasto: Option<Arrasto>,
    /// Sobe quando a linha selecionada veio de um clique no 3D: a árvore rola até ela.
    pedidos_de_rolagem: i32,
    /// O bloco que a confirmação troca ("Trocar por outro arquivo"), levado pela leitura do arquivo.
    /// `None` = a confirmação põe um bloco novo.
    troca: Option<modelo::Id<modelo::ObjetoMalha>>,
    /// A resposta a uma decisão ou a troca de unidade calculando em segundo plano (ver
    /// [`TelaDeImportacao::iniciar_decisao`]). Enquanto há um, a tela não aceita outra mudança.
    trabalho: Option<Trabalho>,
    /// Como o projeto fica com esta importação diante do teto do desenho; `None` quando cabe.
    previsao: Option<PrevisaoDoTeto>,
    /// A versão da cena e a do projeto em que a previsão foi calculada (ver [`TelaDeImportacao::atualizar_previsao`]).
    previsao_da_versao: Option<(u64, u64)>,
    /// "Simplificar depois de importar" escolhido na pergunta do B12 com excesso de triângulos.
    simplificar_depois: bool,
    /// "Projeto do arquiteto" escolhido: o arquivo entra inteiro como referência (ver `confirmar`).
    do_arquiteto: bool,
    /// De quem veio o arquivo, como a pessoa digitou (a remessa grava aparado).
    de_quem: String,
    /// Observação livre da remessa, como a pessoa digitou.
    observacao: String,
}

impl TelaDeImportacao {
    /// A tela com o bloco que a confirmação troca (ver [`TelaDeImportacao::troca`]).
    pub fn com_troca(mut self, alvo: Option<modelo::Id<modelo::ObjetoMalha>>) -> Self {
        self.troca = alvo;
        // A previsão depende da troca: ela é refeita na próxima vez.
        self.previsao_da_versao = None;
        self
    }

    /// O bloco que a confirmação troca, se esta tela é de "Trocar por outro arquivo".
    pub fn troca(&self) -> Option<modelo::Id<modelo::ObjetoMalha>> {
        self.troca
    }

    /// Como o projeto fica com esta importação diante do teto do desenho; `None` quando cabe.
    pub fn previsao(&self) -> Option<&PrevisaoDoTeto> {
        self.previsao.as_ref()
    }

    /// Recalcula a previsão do teto quando a cena da importação, a troca ou o projeto mudaram desde a última conta.
    pub fn atualizar_previsao(&mut self, sessao: &Sessao) {
        let chave = (self.versao_da_cena, sessao.versao_do_projeto());
        if self.previsao_da_versao == Some(chave) {
            return;
        }
        self.previsao = previsao_do_teto_ao_importar(sessao, &self.importacao, self.troca);
        self.previsao_da_versao = Some(chave);
    }

    /// Se a pessoa escolheu "Simplificar depois de importar" e a previsão ainda vale.
    pub fn simplificar_depois(&self) -> bool {
        self.simplificar_depois && self.previsao.is_some()
    }

    pub fn nova(importacao: Importacao) -> Self {
        let mut tela = TelaDeImportacao {
            importacao,
            cena: Arc::new(CenaVista::vazia()),
            partes: Vec::new(),
            versao_da_cena: 0,
            linhas: Vec::new(),
            ids_por_no: Vec::new(),
            linha_do_no: Vec::new(),
            selecionada: None,
            destacados: Vec::new(),
            como: ComoEntra::Decoracao,
            azimute: AZIMUTE_ISOMETRICO,
            elevacao: elevacao_isometrica(),
            zoom: 1.0,
            anotacoes: Vec::new(),
            arrasto: None,
            pedidos_de_rolagem: 0,
            troca: None,
            trabalho: None,
            previsao: None,
            previsao_da_versao: None,
            simplificar_depois: false,
            do_arquiteto: false,
            de_quem: String::new(),
            observacao: String::new(),
        };
        tela.refazer_previa();
        // Começa na primeira linha que é uma peça, para o detalhe não nascer vazio.
        tela.selecionada = tela
            .linhas
            .iter()
            .position(|l| l.sugestao.is_some())
            .or_else(|| tela.linhas.iter().position(|l| l.tem_malha));
        tela.recalcular_destacados();
        tela.refazer_anotacoes();
        tela
    }

    fn refazer_previa(&mut self) {
        let previa = self.importacao.previa();
        self.cena = Arc::new(previa.cena);
        self.partes = previa.partes;
        self.versao_da_cena += 1;
        self.linhas = self.importacao.linhas();
        // Índices por nó, para o destaque não varrer tudo a cada seleção.
        let nos = self.importacao.cena().nos.len();
        self.ids_por_no = vec![Vec::new(); nos];
        for (i, p) in self.partes.iter().enumerate() {
            if let Some(ids) = self.ids_por_no.get_mut(p.no) {
                ids.push((p.corpo, i as u32 + 1));
            }
        }
        self.linha_do_no = vec![None; nos];
        for (i, l) in self.linhas.iter().enumerate() {
            if l.parte.corpo.is_none()
                && let Some(linha) = self.linha_do_no.get_mut(l.parte.no)
            {
                *linha = Some(i);
            }
        }
    }

    fn refazer_anotacoes(&mut self) {
        // As linhas de veio só valem quando as peças marcadas vão virar chapa.
        self.anotacoes = if self.como == ComoEntra::ChapasLivres {
            self.importacao.linhas_de_veio()
        } else {
            Vec::new()
        };
    }

    // ------------------------------------------------------------ leitura

    pub fn importacao(&self) -> &Importacao {
        &self.importacao
    }

    pub fn como(&self) -> ComoEntra {
        self.como
    }

    pub fn selecionada(&self) -> Option<usize> {
        self.selecionada
    }

    pub fn versao_da_cena(&self) -> u64 {
        self.versao_da_cena
    }

    pub fn cena(&self) -> Arc<CenaVista> {
        Arc::clone(&self.cena)
    }

    pub fn anotacoes(&self) -> &[Linha3d] {
        &self.anotacoes
    }

    pub fn pedidos_de_rolagem(&self) -> i32 {
        self.pedidos_de_rolagem
    }

    /// "armario.obj".
    pub fn titulo(&self) -> String {
        self.importacao.nome_do_arquivo().to_owned()
    }

    /// "Wavefront OBJ (.obj)".
    pub fn formato(&self) -> String {
        self.importacao.nome_do_formato().to_owned()
    }

    /// "3 peças sugeridas como chapa · 12 nós".
    pub fn resumo(&self) -> String {
        let sugeridas = self.importacao.sugestoes().len();
        let nos = self
            .linhas
            .iter()
            .filter(|l| l.parte.corpo.is_none())
            .count();
        let pecas = match sugeridas {
            0 => "nenhuma peça sugerida como chapa".to_owned(),
            1 => "1 peça sugerida como chapa".to_owned(),
            n => format!("{n} peças sugeridas como chapa"),
        };
        let nos = if nos == 1 {
            "1 nó".to_owned()
        } else {
            format!("{nos} nós")
        };
        format!("{pecas} · {nos}")
    }

    /// Os avisos do importador e, depois de uma troca de unidade, os das escolhas que não se
    /// puderam manter.
    pub fn avisos(&self) -> Vec<String> {
        let mut avisos = self.importacao.avisos();
        avisos.extend(self.importacao.avisos_das_escolhas().iter().cloned());
        avisos
    }

    /// A importação entra com partes isoladas por segurança: o programa recusa a simplificação nesse caso.
    /// Um bloco inteiro isolado, sem partes, não recusa.
    fn tem_partes_isoladas(&self) -> bool {
        !self.importacao.partes_em_quarentena().is_empty()
    }

    /// O laudo da importação tem o achado B12 (polígonos demais do arquivo).
    fn tem_b12(&self) -> bool {
        self.importacao
            .laudo()
            .is_some_and(|l| l.achados.iter().any(|a| a.codigo == inspecao::Codigo::B12))
    }

    /// Os nomes das unidades, na ordem de [`UNIDADES`].
    pub fn nomes_das_unidades() -> Vec<String> {
        UNIDADES.iter().map(|(n, _)| (*n).to_owned()).collect()
    }

    /// Índice da unidade em uso dentro de [`UNIDADES`]; `None` se não é uma das oferecidas.
    pub fn indice_da_unidade(&self) -> Option<usize> {
        let atual = self.importacao.mm_por_unidade();
        UNIDADES
            .iter()
            .position(|(_, mm)| (mm - atual).abs() < 1e-9)
    }

    /// O que a tela diz da unidade quando ela não se troca (só para conferir): a que o arquivo
    /// informa, ou, no Collada sem `<unit>`, o padrão do formato.
    pub fn texto_da_unidade_informada(&self) -> String {
        let mm = self.importacao.mm_por_unidade();
        if self.importacao.unidade_e_padrao_do_formato() {
            let valor = match self.importacao.nome_da_unidade() {
                Some(nome) => format!("1 {nome}"),
                None => format!("{} mm por unidade", texto_mm(mm)),
            };
            return format!(
                "Unidade: {valor}, padrão do formato (o arquivo não diz a unidade). Confira o tamanho total."
            );
        }
        let nome = match self.importacao.nome_da_unidade() {
            Some("mm") => "milímetros".to_owned(),
            Some("cm") => "centímetros".to_owned(),
            Some("m") => "metros".to_owned(),
            Some("pol") => "polegadas".to_owned(),
            _ => format!("{} mm por unidade", texto_mm(mm)),
        };
        format!("O arquivo informa a unidade: {nome}. Confira o tamanho total.")
    }

    pub fn marcadas(&self) -> usize {
        self.importacao.marcadas()
    }

    /// Linhas da árvore para a tela.
    pub fn linhas_tela(&self) -> Vec<LinhaTela> {
        self.linhas
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let sugestao = l.sugestao.and_then(|k| self.importacao.sugestoes().get(k));
                LinhaTela {
                    nome: l.nome.clone(),
                    nivel: l.profundidade as i32,
                    tem_sugestao: sugestao.is_some(),
                    marcada: sugestao.is_some_and(|s| s.marcada),
                    travada: sugestao.is_some_and(|s| s.travada),
                    selecionada: self.selecionada == Some(i),
                    detalhe: match sugestao {
                        Some(s) => medidas_curtas(s),
                        None if l.tem_malha => format!("{} triângulos", l.triangulos),
                        None => String::new(),
                    },
                    so_grupo: !l.tem_malha,
                }
            })
            .collect()
    }

    /// A sugestão da linha selecionada, se tem.
    fn sugestao_selecionada(&self) -> Option<&Sugestao> {
        let linha = self.linhas.get(self.selecionada?)?;
        self.importacao.sugestoes().get(linha.sugestao?)
    }

    /// O detalhe da linha selecionada (só para quem tem sugestão).
    pub fn detalhe(&self) -> Option<DetalheTela> {
        let s = self.sugestao_selecionada()?;
        let veio = match s.veio {
            Veio::Comprimento => "Ao longo do comprimento",
            Veio::Largura => "Ao longo da largura",
            Veio::Indiferente => "Sem veio (indiferente)",
        };
        Some(DetalheTela {
            nome: s.nome.clone(),
            espessura: format!("{} mm", texto_mm(s.espessura_mm)),
            largura: format!("{} mm", texto_mm(s.largura_mm)),
            comprimento: format!("{} mm", texto_mm(s.comprimento_mm)),
            material: s
                .material
                .clone()
                .unwrap_or_else(|| "Sem material no modelo".to_owned()),
            cor: s.cor,
            veio: if s.veio_girado {
                format!("{veio} (girado 90°)")
            } else {
                veio.to_owned()
            },
            pode_girar_veio: s.veio != Veio::Indiferente,
            pode_girar_veio_do_material: self
                .importacao
                .pode_girar_veio_do_material(s.indice_do_material),
            marcada: s.marcada,
            travada: s.travada,
            motivo: s.motivo.clone().unwrap_or_default(),
            aviso: if !s.travada && s.maior_que_a_chapa_provisoria() {
                AVISO_MAIOR_QUE_A_CHAPA.to_owned()
            } else {
                String::new()
            },
        })
    }

    // ------------------------------------------------------------ escolhas

    pub fn definir_como(&mut self, como: ComoEntra) {
        self.como = como;
        self.do_arquiteto = false;
        self.refazer_anotacoes();
    }

    /// Escolhe como o arquivo entra: 0 = decoração, 1 = chapas livres, 2 = projeto do arquiteto
    /// (entra como decoração, sem "Simplificar depois"). Numa tela de troca o 2 não vale, e outro
    /// número também não muda nada.
    pub fn escolher_entrada(&mut self, i: i32) {
        match i {
            0 => self.definir_como(ComoEntra::Decoracao),
            1 => self.definir_como(ComoEntra::ChapasLivres),
            2 if self.troca.is_none() => {
                self.definir_como(ComoEntra::Decoracao);
                self.do_arquiteto = true;
                self.simplificar_depois = false;
            }
            _ => {}
        }
    }

    /// Como a tela está escolhida, no número que a interface usa: 0, 1 ou 2 (projeto do arquiteto).
    pub fn entrada(&self) -> i32 {
        if self.do_arquiteto {
            return 2;
        }
        match self.como() {
            ComoEntra::Decoracao => 0,
            ComoEntra::ChapasLivres => 1,
        }
    }

    /// De quem veio e a observação, como foram digitados (a interface compara com o que já mostra).
    pub fn dados_do_arquiteto(&self) -> (&str, &str) {
        (&self.de_quem, &self.observacao)
    }

    /// Guarda o que a pessoa digitou nos campos do projeto do arquiteto, limpo e cortado (ver
    /// [`DadosDaRemessa::limpar_textos`]). Devolve `true` só quando algum texto passou do limite de caracteres.
    pub fn mudar_dados_do_arquiteto(&mut self, de_quem: String, observacao: String) -> bool {
        let (de_quem, observacao, cortou) = DadosDaRemessa::limpar_textos(&de_quem, &observacao);
        self.de_quem = de_quem;
        self.observacao = observacao;
        cortou
    }

    /// Seleciona uma linha da árvore (destaca a peça na prévia).
    pub fn selecionar(&mut self, linha: usize) {
        if linha < self.linhas.len() {
            self.selecionada = Some(linha);
            self.recalcular_destacados();
        }
    }

    /// Seleciona a linha de uma parte do modelo (clique na prévia) e pede que a árvore role
    /// até ela. Devolve se achou a linha.
    pub fn selecionar_parte(&mut self, parte: ParteDaMalha) -> bool {
        let Some(i) = self.linhas.iter().position(|l| l.parte == parte) else {
            return false;
        };
        self.selecionada = Some(i);
        self.pedidos_de_rolagem += 1;
        self.recalcular_destacados();
        true
    }

    /// A pessoa clicou num pixel da prévia onde a imagem de id deu `id` (0 = fundo).
    pub fn escolher_id(&mut self, id: u32) -> bool {
        let Some(parte) = id
            .checked_sub(1)
            .and_then(|i| self.partes.get(i as usize))
            .copied()
        else {
            return false;
        };
        self.selecionar_parte(parte)
    }

    /// A recusa de qualquer mudança na importação enquanto ela é recalculada em segundo plano. O
    /// resultado do cálculo substitui a importação inteira: uma escolha feita nesse meio tempo se
    /// perderia em silêncio. Por isso a regra mora aqui, e não só na interface.
    fn recusar_se_trabalhando(&self) -> Result<(), String> {
        if self.trabalhando() {
            Err(MENSAGEM_TRABALHANDO.to_owned())
        } else {
            Ok(())
        }
    }

    /// Marca ou desmarca a sugestão de uma linha. Marcar com a opção "decoração" escolhida
    /// passa para "chapas livres" (a pessoa só marca uma peça para virar chapa). Recusada (`Err`)
    /// enquanto a importação é recalculada.
    pub fn marcar(&mut self, linha: usize, marcada: bool) -> Result<bool, String> {
        self.recusar_se_trabalhando()?;
        let Some(alvo) = self
            .linhas
            .get(linha)
            .filter(|l| l.sugestao.is_some())
            .map(|l| l.parte)
        else {
            return Ok(false);
        };
        let aceito = self.importacao.marcar(alvo, marcada);
        if aceito && marcada {
            self.como = ComoEntra::ChapasLivres;
            self.do_arquiteto = false;
        }
        self.refazer_anotacoes();
        Ok(aceito)
    }

    /// Gira o veio da sugestão selecionada.
    pub fn girar_veio(&mut self) -> Result<bool, String> {
        self.recusar_se_trabalhando()?;
        let Some(alvo) = self.sugestao_selecionada().map(|s| s.alvo) else {
            return Ok(false);
        };
        let girou = self.importacao.girar_veio(alvo);
        self.refazer_anotacoes();
        Ok(girou)
    }

    /// Gira o veio de todas as peças marcadas do material da peça selecionada (pela identidade
    /// do material no modelo, não pelo nome). Devolve quantas girou.
    pub fn girar_veio_do_material(&mut self) -> Result<usize, String> {
        self.recusar_se_trabalhando()?;
        let Some(material) = self.sugestao_selecionada().map(|s| s.indice_do_material) else {
            return Ok(0);
        };
        let girou = self.importacao.girar_veio_do_material(material);
        self.refazer_anotacoes();
        Ok(girou)
    }

    /// Marca ou desmarca todas as sugestões do modelo. Devolve quantas mudaram.
    pub fn marcar_todas(&mut self, marcada: bool) -> Result<usize, String> {
        self.recusar_se_trabalhando()?;
        let mudaram = self.importacao.marcar_todas(marcada);
        self.refazer_anotacoes();
        Ok(mudaram)
    }

    /// Marca todas as sugestões do material da peça selecionada (as sem material, se ela não
    /// tem). Devolve quantas mudaram; zero se a seleção não é uma peça.
    pub fn marcar_do_material(&mut self, marcada: bool) -> Result<usize, String> {
        self.recusar_se_trabalhando()?;
        let Some(material) = self.material_da_selecionada() else {
            return Ok(0);
        };
        let mudaram = self.importacao.marcar_do_material(Some(material), marcada);
        self.refazer_anotacoes();
        Ok(mudaram)
    }

    /// Marca ou desmarca a linha selecionada e tudo que está embaixo dela na árvore. Devolve
    /// quantas sugestões mudaram.
    pub fn marcar_do_grupo(&mut self, marcada: bool) -> Result<usize, String> {
        self.recusar_se_trabalhando()?;
        let Some(parte) = self.parte_selecionada() else {
            return Ok(0);
        };
        let mudaram = self.importacao.marcar_do_ramo(parte, marcada);
        self.refazer_anotacoes();
        Ok(mudaram)
    }

    /// Quais botões de marcar em lote têm efeito agora (os sem efeito ficam desabilitados). Com
    /// um recálculo em curso, nenhum tem: todos ficam desabilitados.
    pub fn lotes(&self) -> Lotes {
        if self.trabalhando() {
            return Lotes::default();
        }
        let imp = &self.importacao;
        let tem_efeito = |escopo: Option<Escopo>, marcada: bool| {
            escopo.is_some_and(|e| imp.mudariam_ao_marcar(e, marcada) > 0)
        };
        let material = self
            .material_da_selecionada()
            .map(|m| Escopo::Material(Some(m)));
        let grupo = self.parte_selecionada().map(Escopo::Ramo);
        Lotes {
            marcar_todas: tem_efeito(Some(Escopo::Todas), true),
            desmarcar_todas: tem_efeito(Some(Escopo::Todas), false),
            marcar_material: tem_efeito(material, true),
            marcar_grupo: tem_efeito(grupo, true),
            desmarcar_grupo: tem_efeito(grupo, false),
        }
    }

    /// Quantas sugestões estão marcadas e quantas há, em texto ("3 de 20 marcadas").
    pub fn contagem_de_marcadas(&self) -> String {
        let total = self.importacao.sugestoes().len();
        if total == 0 {
            return String::new();
        }
        format!("{} de {total} marcadas", self.marcadas())
    }

    /// A parte da linha selecionada (um nó ou um corpo).
    fn parte_selecionada(&self) -> Option<ParteDaMalha> {
        self.linhas.get(self.selecionada?).map(|l| l.parte)
    }

    /// O material (pela identidade no modelo) da peça selecionada. `None` se a seleção não tem
    /// sugestão ou se a peça não tem material: não há "este material" para marcar.
    fn material_da_selecionada(&self) -> Option<usize> {
        self.sugestao_selecionada()?.indice_do_material
    }

    /// Troca a unidade (OBJ e 3DS): relê o arquivo e refaz a prévia, mantendo a seleção na
    /// mesma peça. `indice` é a posição em [`UNIDADES`]. Calcula na hora; a versão que não trava a
    /// janela é [`TelaDeImportacao::iniciar_unidade`].
    #[cfg(test)]
    pub fn definir_unidade(&mut self, indice: usize) -> Result<(), ErroImportar> {
        let mm = mm_da_unidade(indice)?;
        let contexto = self.contexto_da_unidade();
        self.importacao.definir_unidade(mm)?;
        self.depois_da_unidade(contexto);
        Ok(())
    }

    /// A seleção como está agora: a peça e a identidade dela (que sobrevive à troca de unidade).
    fn contexto_da_unidade(&self) -> ContextoDaUnidade {
        // O índice de um corpo muda com a unidade: a seleção acompanha o corpo pela identidade
        // dele (o menor triângulo), e não pela posição.
        let parte = self
            .selecionada
            .and_then(|i| self.linhas.get(i))
            .map(|l| l.parte);
        let identidade = parte
            .filter(|p| p.corpo.is_some())
            .and_then(|p| self.importacao.identidade_da_parte(p));
        ContextoDaUnidade { parte, identidade }
    }

    /// Depois da troca de unidade (já feita na importação): refaz a prévia e põe a seleção de volta
    /// na mesma peça.
    fn depois_da_unidade(&mut self, contexto: ContextoDaUnidade) {
        self.conferir_simplificar_depois();
        self.refazer_previa();
        let parte = match contexto.identidade {
            Some(id) => self.importacao.parte_da_identidade(id).or(contexto.parte),
            None => contexto.parte,
        };
        self.selecionada = parte
            .and_then(|p| self.linhas.iter().position(|l| l.parte == p))
            .or_else(|| {
                // O corpo sumiu: a linha do nó dele.
                let no = parte?.no;
                self.linhas
                    .iter()
                    .position(|l| l.parte == ParteDaMalha { no, corpo: None })
            })
            .or_else(|| self.linhas.iter().position(|l| l.tem_malha));
        self.recalcular_destacados();
        self.refazer_anotacoes();
        // O tamanho mudou: o enquadramento vale de novo.
        self.zoom = 1.0;
    }

    /// Monta o estado completo da faixa e lista "Saúde do bloco" para a interface,
    /// usando exclusivamente os textos de [`inspecao::textos`].
    pub fn saude(&self) -> SaudeTela {
        let estado = self.importacao.estado_de_saude();
        let nivel = match estado {
            EstadoDeSaude::Saudavel => "saudavel",
            EstadoDeSaude::Corrigido { .. } => "corrigido",
            EstadoDeSaude::PrecisaDecisao { .. } => "decisao",
            EstadoDeSaude::VaiEntrarIsolado => "isolado",
        }
        .to_string();
        let frase_topo = self.importacao.frase_de_saude();
        let aviso_exame = if self.importacao.falha_exame() {
            editor::importacao::AVISO_FALHA_EXAME.to_string()
        } else {
            String::new()
        };
        let pode_confirmar = self.importacao.pode_confirmar();
        let decisoes_pendentes = self.importacao.decisoes_pendentes();

        let mut perguntas = Vec::new();
        let mut achados_principais = Vec::new();
        let mut achados_informacao = Vec::new();

        if let Some(laudo) = self.importacao.laudo() {
            let decisoes = self.importacao.decisoes();
            for (idx_achado, achado) in laudo.achados.iter().enumerate() {
                let mut textos = inspecao::textos(achado);
                // Com a previsão do teto, o B12 explica o excesso e oferece simplificar depois.
                let b12 = self
                    .previsao
                    .as_ref()
                    .filter(|_| achado.codigo == inspecao::Codigo::B12)
                    .map(|p| textos_do_b12_com_previsao(p, self.tem_partes_isoladas()));
                if let Some(b) = b12.as_ref() {
                    textos.o_que_e = b.o_que_e.clone();
                    textos.o_que_acontece = b.o_que_acontece.clone();
                    textos.o_que_fazer = b.o_que_fazer.clone();
                }
                let gravidade = match achado.gravidade {
                    inspecao::Gravidade::Bloqueante => "bloqueante",
                    inspecao::Gravidade::Grave => "grave",
                    inspecao::Gravidade::Atencao => "atencao",
                    inspecao::Gravidade::Informacao => "informacao",
                }
                .to_string();

                let corrigido_automaticamente = achado.correcao == inspecao::Correcao::Automatica
                    && self
                        .importacao
                        .correcoes()
                        .iter()
                        .any(|c| c.codigo == achado.codigo && c.parte == achado.parte);

                let pos_decisao = decisoes.iter().position(|d| d.indice_achado == idx_achado);
                let (pede_confirmacao, indice_decisao, resposta_decisao) = match pos_decisao {
                    Some(pos) => {
                        let resp = match decisoes[pos].resposta {
                            RespostaDeDecisao::Pendente => 0,
                            RespostaDeDecisao::Aplicar => 1,
                            // "Simplificar depois de importar" conta como resposta 1 (ver `responder_excesso`).
                            RespostaDeDecisao::Manter
                                if achado.codigo == inspecao::Codigo::B12
                                    && self.simplificar_depois() =>
                            {
                                1
                            }
                            RespostaDeDecisao::Manter => 2,
                        };
                        (true, pos as i32, resp)
                    }
                    None => (false, -1, 0),
                };

                let (rotulo_aplicar, rotulo_manter, aplicar_desabilitado, dica_aplicar) =
                    if pede_confirmacao {
                        match achado.codigo {
                            inspecao::Codigo::B06 => {
                                let cm = achado
                                    .dados_extras
                                    .as_ref()
                                    .and_then(|d| d.get("tamanho_sugerido_cm"))
                                    .and_then(|v| v.as_f64())
                                    .or_else(|| {
                                        let atual_m = achado
                                            .dados_extras
                                            .as_ref()
                                            .and_then(|d| d.get("maior_lado_m"))
                                            .and_then(|v| v.as_f64())?;
                                        let fator = achado
                                            .dados_extras
                                            .as_ref()
                                            .and_then(|d| d.get("fator_sugerido"))
                                            .and_then(|v| v.as_f64())?;
                                        Some(atual_m * fator * 100.0)
                                    });
                                let rotulo =
                                    match cm.map(formatar_cm_botao).filter(|s| !s.is_empty()) {
                                        Some(txt) => format!("Usar o tamanho sugerido ({txt})"),
                                        None => "Usar o tamanho sugerido".to_string(),
                                    };
                                (rotulo, "Manter como está".to_string(), false, String::new())
                            }
                            inspecao::Codigo::B17 => (
                                "Remover os pontos perdidos".to_string(),
                                "Manter".to_string(),
                                false,
                                String::new(),
                            ),
                            inspecao::Codigo::B12 => match b12.as_ref() {
                                Some(b) => (
                                    b.rotulo_aplicar.clone(),
                                    b.rotulo_manter.clone(),
                                    b.aplicar_desabilitado,
                                    b.dica_aplicar.clone(),
                                ),
                                None => (
                                    "Ver versão mais leve".to_string(),
                                    "Manter assim".to_string(),
                                    false,
                                    String::new(),
                                ),
                            },
                            _ => (
                                "Aplicar".to_string(),
                                "Manter como está".to_string(),
                                false,
                                String::new(),
                            ),
                        }
                    } else {
                        (String::new(), String::new(), false, String::new())
                    };

                let item = AchadoTela {
                    codigo: achado.codigo.rotulo().to_string(),
                    gravidade,
                    corrigido_automaticamente,
                    pede_confirmacao,
                    indice_decisao,
                    resposta_decisao,
                    o_que_e: textos.o_que_e,
                    o_que_acontece: textos.o_que_acontece,
                    o_que_fazer: textos.o_que_fazer,
                    rotulo_aplicar,
                    rotulo_manter,
                    aplicar_desabilitado,
                    dica_aplicar,
                };

                if pede_confirmacao {
                    perguntas.push(item);
                } else if achado.gravidade == inspecao::Gravidade::Informacao {
                    achados_informacao.push(item);
                } else {
                    achados_principais.push(item);
                }
            }
        }

        if let Some(previsao) = self.previsao.as_ref()
            && !self.tem_b12()
        {
            perguntas.insert(0, cartao_do_teto(previsao));
        }

        SaudeTela {
            nivel,
            frase_topo,
            aviso_exame,
            pode_confirmar,
            decisoes_pendentes,
            motivo_do_bloqueio: motivo_do_bloqueio(decisoes_pendentes),
            perguntas,
            achados_principais,
            achados_informacao,
        }
    }

    /// Responde a uma decisão obrigatória (`B06`, `B17` ou `B12`) e atualiza a prévia quando
    /// a resposta altera a geometria ou a unidade. Calcula na hora, sem a recusa de
    /// [`TelaDeImportacao::iniciar_decisao`]: só para dentro dela (e dos testes).
    fn responder_decisao(
        &mut self,
        indice_decisao: usize,
        aplicar: bool,
    ) -> Result<(), ErroImportar> {
        self.importacao.responder_decisao(indice_decisao, aplicar)?;
        if aplicar {
            self.depois_da_decisao();
        }
        Ok(())
    }

    fn depois_da_decisao(&mut self) {
        self.conferir_simplificar_depois();
        self.refazer_previa();
        self.selecionada = self
            .linhas
            .iter()
            .position(|l| l.sugestao.is_some())
            .or_else(|| self.linhas.iter().position(|l| l.tem_malha));
        self.recalcular_destacados();
        self.refazer_anotacoes();
        self.zoom = 1.0;
    }

    /// A escolha "Simplificar depois de importar" só vale enquanto o B12 da importação atual está como
    /// "Manter". Cai quando ele volta a pendente ou quando deixa de existir (uma troca de unidade ou outra
    /// decisão que refaça o laudo pode fazer isso).
    fn conferir_simplificar_depois(&mut self) {
        let mantido = self.importacao.decisoes().iter().any(|d| {
            d.codigo == inspecao::Codigo::B12 && matches!(d.resposta, RespostaDeDecisao::Manter)
        });
        if !mantido {
            self.simplificar_depois = false;
        }
    }

    /// Responde ao B12 com excesso de triângulos: libera a importação (sem trabalho pesado, como "Manter
    /// assim") e guarda se a pessoa quer simplificar depois de importar. Trocar a importação zera isso.
    pub fn responder_excesso(&mut self, indice: usize, simplificar: bool) -> Result<(), String> {
        // O projeto do arquiteto entra inteiro: não há "Simplificar depois" para ele.
        if self.do_arquiteto && simplificar {
            return Err(
                "O projeto do arquiteto entra inteiro, sem simplificar. Escolha «Importar assim mesmo»."
                    .to_owned(),
            );
        }
        self.iniciar_decisao(indice, false)?;
        self.simplificar_depois = simplificar;
        Ok(())
    }

    /// Começa em segundo plano a resposta a uma decisão. Sem `aplicar` ("Manter assim") não há
    /// trabalho pesado e a resposta sai na hora.
    pub fn iniciar_decisao(&mut self, indice_decisao: usize, aplicar: bool) -> Result<(), String> {
        self.recusar_se_trabalhando()?;
        if !aplicar {
            return self
                .responder_decisao(indice_decisao, false)
                .map_err(|erro| erro.to_string());
        }
        self.iniciar_trabalho(
            PedidoDeTrabalho::Decisao {
                indice: indice_decisao,
            },
            ContextoDaUnidade::default(),
        )
    }

    /// Começa em segundo plano a troca de unidade (ver [`TelaDeImportacao::definir_unidade`]).
    pub fn iniciar_unidade(&mut self, indice: usize) -> Result<(), String> {
        let mm = mm_da_unidade(indice).map_err(|erro| erro.to_string())?;
        let contexto = self.contexto_da_unidade();
        self.iniciar_trabalho(PedidoDeTrabalho::Unidade { mm }, contexto)
    }

    /// Há uma resposta ou troca de unidade calculando em segundo plano: a tela não aceita outra
    /// mudança na importação nem a confirmação até ela terminar.
    pub fn trabalhando(&self) -> bool {
        self.trabalho.is_some()
    }

    fn iniciar_trabalho(
        &mut self,
        pedido: PedidoDeTrabalho,
        contexto: ContextoDaUnidade,
    ) -> Result<(), String> {
        if self.trabalho.is_some() {
            return Err(MENSAGEM_TRABALHANDO.to_owned());
        }
        // A thread calcula numa cópia: a tela segue com a importação antiga até o resultado chegar.
        let copia = self.importacao.clone();
        let calculo = Calculo::iniciar("importacao-decisao", move || {
            let mut nova = copia;
            let resultado = match pedido {
                PedidoDeTrabalho::Decisao { indice } => nova.responder_decisao(indice, true),
                PedidoDeTrabalho::Unidade { mm } => nova.definir_unidade(mm),
            };
            // A impressão da cena nova também sai aqui, e não na tela ao confirmar.
            nova.aquecer_impressao_de_geometria();
            nova.aquecer_indice_do_arquiteto();
            (nova, resultado.map_err(|erro| erro.to_string()))
        })
        .map_err(|erro| erro.to_string())?;
        self.trabalho = Some(Trabalho {
            pedido,
            contexto,
            calculo,
        });
        Ok(())
    }

    /// O resultado do trabalho em segundo plano, quando ele termina: põe a importação nova no lugar
    /// e refaz a prévia e a seleção como a resposta síncrona faria. `None` enquanto calcula.
    pub fn receber_trabalho(&mut self) -> Option<Result<(), String>> {
        let recebido = match self.trabalho.as_ref()?.calculo.receber() {
            Ok(None) => return None,
            Ok(Some(par)) => Some(par),
            // A thread entrou em pânico: a importação antiga segue, sem nada aplicado.
            Err(_) => None,
        };
        let Trabalho {
            pedido, contexto, ..
        } = self.trabalho.take()?;
        let Some((nova, resultado)) = recebido else {
            return Some(Err(MENSAGEM_FALHA.to_owned()));
        };
        // Como na resposta síncrona, a importação fica com o que o editor deixou mesmo se falhar.
        self.importacao = nova;
        self.conferir_simplificar_depois();
        if let Err(erro) = resultado {
            return Some(Err(erro));
        }
        match pedido {
            PedidoDeTrabalho::Decisao { .. } => self.depois_da_decisao(),
            PedidoDeTrabalho::Unidade { .. } => self.depois_da_unidade(contexto),
        }
        Some(Ok(()))
    }

    /// Põe o modelo no projeto como a pessoa escolheu.
    pub fn confirmar(&self, sessao: &mut Sessao) -> Result<ResultadoDaImportacao, ErroImportar> {
        if self.do_arquiteto {
            let dados = DadosDaRemessa {
                data: crate::prancha_ui::data_de_hoje(),
                de_quem: self.de_quem.clone(),
                observacao: self.observacao.clone(),
            };
            return sessao.confirmar_importacao_do_arquiteto(&self.importacao, &dados);
        }
        sessao.confirmar_importacao(&self.importacao, self.como)
    }

    /// Confirma a tela como troca do arquivo do bloco `bloco` ("Trocar por outro arquivo").
    pub fn confirmar_troca(
        &self,
        sessao: &mut Sessao,
        bloco: modelo::Id<modelo::ObjetoMalha>,
    ) -> Result<(), ErroImportar> {
        sessao.trocar_por_arquivo_importado(bloco, &self.importacao, self.como)
    }

    // ------------------------------------------------------------ prévia 3D

    /// Os ids da cena da prévia que devem ficar destacados: os da linha selecionada e, se é
    /// um nó, os dos nós de baixo dele. Já calculados (ver [`Self::recalcular_destacados`]):
    /// chamar a cada quadro não custa nada.
    pub fn ids_destacados(&self) -> &[u32] {
        &self.destacados
    }

    /// Refaz os ids destacados para a seleção e a cena de agora. Custa o tamanho da subárvore
    /// selecionada, e só roda quando a seleção ou a cena mudam.
    fn recalcular_destacados(&mut self) {
        self.destacados = self.calcular_destacados();
    }

    fn calcular_destacados(&self) -> Vec<u32> {
        let Some(linha) = self.selecionada.and_then(|i| self.linhas.get(i)) else {
            return Vec::new();
        };
        let ids_do_no = |no: usize| self.ids_por_no.get(no).map_or(&[][..], Vec::as_slice);
        let mut ids: Vec<u32> = if let Some(c) = linha.parte.corpo {
            ids_do_no(linha.parte.no)
                .iter()
                .filter(|(corpo, _)| *corpo == Some(c))
                .map(|(_, id)| *id)
                .collect()
        } else {
            // Desce pelos filhos (`filhos` são índices de nó), uma vez por nó.
            let mut visitado = vec![false; self.linha_do_no.len()];
            let mut pilha = vec![linha.parte.no];
            let mut ids = Vec::new();
            while let Some(no) = pilha.pop() {
                let Some(visto) = visitado.get_mut(no) else {
                    continue;
                };
                if std::mem::replace(visto, true) {
                    continue;
                }
                ids.extend(ids_do_no(no).iter().map(|(_, id)| *id));
                if let Some(l) = self.linha_do_no.get(no).copied().flatten() {
                    pilha.extend(self.linhas[l].filhos.iter().copied());
                }
            }
            ids
        };
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// A câmera da prévia (ortogonal) para uma imagem de proporção `aspecto`: o enquadramento
    /// isométrico do modelo inteiro, girado pela órbita e aproximado pelo zoom.
    pub fn camera(&self, aspecto: f64) -> CameraVista {
        let caixa = self.cena.caixa();
        let base = vista3d::camera_isometrica(&caixa, aspecto);
        let altura = match base.projecao {
            Projecao::Ortogonal { altura } => altura,
            Projecao::Perspectiva { .. } => 2000.0,
        };
        let centro = base.alvo;
        let diagonal = if caixa.e_vazia() {
            2000.0
        } else {
            caixa.diagonal().max(1.0)
        };
        let (az, el) = (self.azimute.to_radians(), self.elevacao.to_radians());
        let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
        let distancia = diagonal * 1.5 + 1000.0;
        CameraVista {
            olho: [
                centro[0] + para_olho[0] * distancia,
                centro[1] + para_olho[1] * distancia,
                centro[2] + para_olho[2] * distancia,
            ],
            alvo: centro,
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Ortogonal {
                altura: altura / self.zoom,
            },
            perto: distancia - diagonal,
            longe: distancia + diagonal,
        }
    }

    /// Volta à vista isométrica enquadrada.
    pub fn reenquadrar(&mut self) {
        self.azimute = AZIMUTE_ISOMETRICO;
        self.elevacao = elevacao_isometrica();
        self.zoom = 1.0;
    }

    #[cfg(test)]
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    #[cfg(test)]
    pub fn angulos(&self) -> (f64, f64) {
        (self.azimute, self.elevacao)
    }

    /// Roda do mouse: `passos` positivos aproximam.
    pub fn rolar(&mut self, passos: f64) {
        self.zoom = (self.zoom * ZOOM_POR_PASSO.powf(passos)).clamp(ZOOM_MINIMO, ZOOM_MAXIMO);
    }

    /// Botão esquerdo apertado em `(x, y)` (pixels da prévia).
    pub fn apertar(&mut self, x: f64, y: f64) {
        self.arrasto = Some(Arrasto {
            inicio: (x, y),
            ultimo: (x, y),
            moveu: false,
        });
    }

    /// O mouse andou com o botão apertado: gira a câmera depois do limiar de clique.
    pub fn mover(&mut self, x: f64, y: f64) -> Pedido {
        let Some(a) = self.arrasto.as_mut() else {
            return Pedido::Nada;
        };
        if !a.moveu {
            let (dx, dy) = (x - a.inicio.0, y - a.inicio.1);
            if dx.hypot(dy) < LIMIAR_DE_CLIQUE {
                return Pedido::Nada;
            }
            a.moveu = true;
            a.ultimo = a.inicio;
        }
        let (dx, dy) = (x - a.ultimo.0, y - a.ultimo.1);
        a.ultimo = (x, y);
        // Arrastar para a direita gira o modelo para a direita (a câmera vai para a esquerda).
        self.azimute = (self.azimute - dx * GRAUS_POR_PIXEL).rem_euclid(360.0);
        self.elevacao =
            (self.elevacao + dy * GRAUS_POR_PIXEL).clamp(-ELEVACAO_MAXIMA, ELEVACAO_MAXIMA);
        Pedido::Redesenhar
    }

    /// Botão solto: se não houve arrasto, é um clique e quem tem a GPU lê o id do pixel.
    pub fn soltar(&mut self, x: f64, y: f64) -> Pedido {
        match self.arrasto.take() {
            Some(a) if !a.moveu && x >= 0.0 && y >= 0.0 => Pedido::Escolher(x as u32, y as u32),
            _ => Pedido::Nada,
        }
    }
}

/// "18 × 400 × 600 mm": espessura × largura × comprimento.
fn medidas_curtas(s: &Sugestao) -> String {
    format!(
        "{} × {} × {} mm",
        texto_mm(s.espessura_mm),
        texto_mm(s.largura_mm),
        texto_mm(s.comprimento_mm)
    )
}

/// Abre o fluxo de importação para trocar o recurso de um bloco existente (botão "Trocar por outro
/// arquivo" do painel "Blocos com problema"). Guarda o bloco na sessão (`Sessao::pedir_troca`); quem
/// confirma a tela troca o arquivo dele (mantém posição, nome e ambiente).
///
/// Chamada de dentro de um callback que já tem o estado emprestado: o diálogo de arquivo só abre
/// depois, num tique do laço de eventos, quando o empréstimo já acabou.
pub fn abrir_para_troca(
    _ctx: crate::arquivo_ui::Ctx,
    app: &crate::Janela,
    e: &mut crate::Estado,
    alvo: modelo::Id<modelo::ObjetoMalha>,
) {
    e.projeto.sessao.pedir_troca(alvo);
    e.projeto.sessao.definir_mensagem(
        "Escolha o novo arquivo 3D para substituir o bloco mantendo posição, nome e ambiente.",
    );
    let janela = slint::ComponentHandle::as_weak(app);
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(app) = janela.upgrade() {
            app.invoke_trazer_arquivo();
        }
    });
}

/// O texto ao lado do botão "Importar" desligado; vazio sem decisão pendente.
fn motivo_do_bloqueio(decisoes_pendentes: usize) -> String {
    match decisoes_pendentes {
        0 => String::new(),
        1 => "Para importar, falta responder 1 pergunta.".to_owned(),
        n => format!("Para importar, falta responder {n} perguntas."),
    }
}

/// Só o B12 com "Ver versão mais leve" abre a prévia de simplificação sobre a cena da importação;
/// os outros botões de decisão seguem para a importação como antes. Com excesso de triângulos
/// (`com_excesso`) nenhum abre a prévia: o B12 responde por "Simplificar depois de importar".
pub fn decisao_abre_previa_leve(
    codigo: inspecao::Codigo,
    aplicar: bool,
    com_excesso: bool,
) -> bool {
    aplicar && codigo == inspecao::Codigo::B12 && !com_excesso
}

/// Os textos, rótulos e o botão "Simplificar" da pergunta do B12 quando há previsão do teto. A dica fica
/// curta (ela vai colada no rótulo do botão): a explicação longa vai só em `o_que_fazer`.
pub struct TextosDoB12 {
    pub o_que_e: String,
    pub o_que_acontece: String,
    pub o_que_fazer: String,
    pub rotulo_aplicar: String,
    pub rotulo_manter: String,
    pub aplicar_desabilitado: bool,
    pub dica_aplicar: String,
}

/// Os textos do B12 com a previsão `previsao`; `partes_isoladas` diz se a importação entra com partes isoladas
/// (aí o programa recusa simplificar, e o botão fica desabilitado).
pub fn textos_do_b12_com_previsao(previsao: &PrevisaoDoTeto, partes_isoladas: bool) -> TextosDoB12 {
    let (o_que_fazer, dica) = if partes_isoladas {
        (
            "Este arquivo tem partes isoladas por segurança. Importe assim mesmo, confira as partes e depois simplifique em «Peso do projeto…».",
            "há partes isoladas",
        )
    } else {
        (
            "Simplifique o modelo logo depois de importar, ou importe assim mesmo.",
            "",
        )
    };
    TextosDoB12 {
        o_que_e: texto_o_que_e(previsao),
        o_que_acontece: texto_o_que_acontece(previsao),
        o_que_fazer: o_que_fazer.to_string(),
        rotulo_aplicar: "Simplificar depois de importar".to_string(),
        rotulo_manter: "Importar assim mesmo".to_string(),
        aplicar_desabilitado: partes_isoladas,
        dica_aplicar: dica.to_string(),
    }
}

/// O que o B12 com excesso diz sobre o tamanho: quanto o projeto passa a ter e o que a vista mostra.
fn texto_o_que_e(previsao: &PrevisaoDoTeto) -> String {
    let total = triangulos_em_texto(previsao.triangulos);
    let teto = triangulos_em_texto(previsao.teto);
    if total == teto {
        format!("Com este arquivo o projeto passa um pouco de {teto}, o máximo que a vista mostra.")
    } else {
        format!("Com este arquivo o projeto passa a ter {total}, e a vista mostra até {teto}.")
    }
}

/// O que sai do desenho e o que continua no projeto. Sem peça de bloco (só chapas), a frase não tem parêntese.
fn texto_o_que_acontece(previsao: &PrevisaoDoTeto) -> String {
    const FINAL: &str = "A foto final não sai enquanto o projeto passar do limite.";
    let quem = previsao.texto_do_que_some();
    if quem.is_empty() {
        format!("O que for mais pesado não aparece na vista, mas continua no projeto. {FINAL}")
    } else {
        format!(
            "O que for mais pesado não aparece na vista ({quem}), mas continua no projeto. {FINAL}"
        )
    }
}

/// O cartão do excesso quando o laudo não tem B12 (o arquivo é leve, o projeto é que está cheio): fica no
/// começo das perguntas, sem botões.
fn cartao_do_teto(previsao: &PrevisaoDoTeto) -> AchadoTela {
    AchadoTela {
        codigo: String::new(),
        gravidade: "atencao".to_string(),
        corrigido_automaticamente: false,
        pede_confirmacao: false,
        indice_decisao: -1,
        resposta_decisao: 0,
        o_que_e: texto_o_que_e(previsao),
        o_que_acontece: texto_o_que_acontece(previsao),
        o_que_fazer: "Para aliviar, use «Peso do projeto…» → «Simplificar» no bloco mais pesado, antes ou depois de importar.".to_string(),
        rotulo_aplicar: String::new(),
        rotulo_manter: String::new(),
        aplicar_desabilitado: false,
        dica_aplicar: String::new(),
    }
}

/// A linha de erro quando um texto do projeto do arquiteto foi cortado pelo limite.
pub const MENSAGEM_DE_CORTE_DO_ARQUITETO: &str =
    "Texto cortado: até 200 letras em «De quem veio» e 2.000 em «Observação».";

/// O que a janela faz quando a pessoa digita nos campos do arquiteto: guarda na tela (se há tela aberta) e, se
/// algum texto passou do limite, põe os textos guardados nos campos e o aviso na linha de erro. Devolve se cortou.
pub fn mudar_dados_do_arquiteto_na_janela(
    app: &Janela,
    tela: Option<&mut TelaDeImportacao>,
    de_quem: &str,
    observacao: &str,
) -> bool {
    let (de_quem, observacao, cortou) = DadosDaRemessa::limpar_textos(de_quem, observacao);
    if let Some(t) = tela {
        t.mudar_dados_do_arquiteto(de_quem.clone(), observacao.clone());
    }
    let ui = app.global::<ImportacaoUi>();
    if cortou {
        ui.set_arquiteto_de_quem(de_quem.as_str().into());
        ui.set_arquiteto_observacao(observacao.as_str().into());
        ui.set_erro(MENSAGEM_DE_CORTE_DO_ARQUITETO.into());
    } else if ui.get_erro() == MENSAGEM_DE_CORTE_DO_ARQUITETO {
        ui.set_erro("".into());
    }
    cortou
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::Sessao;

    #[test]
    fn so_b12_com_ver_versao_mais_leve_abre_a_previa() {
        assert!(decisao_abre_previa_leve(inspecao::Codigo::B12, true, false));
        assert!(!decisao_abre_previa_leve(
            inspecao::Codigo::B12,
            false,
            false
        ));
        assert!(!decisao_abre_previa_leve(
            inspecao::Codigo::B06,
            true,
            false
        ));
        assert!(!decisao_abre_previa_leve(
            inspecao::Codigo::B17,
            true,
            false
        ));
    }

    #[test]
    fn com_excesso_nenhuma_decisao_abre_a_previa() {
        assert!(!decisao_abre_previa_leve(inspecao::Codigo::B12, true, true));
        assert!(!decisao_abre_previa_leve(
            inspecao::Codigo::B12,
            false,
            true
        ));
        assert!(!decisao_abre_previa_leve(inspecao::Codigo::B06, true, true));
    }
    use importador::recursos::RecursosEmMemoria;

    const MTL: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd madeira.jpg\n";

    /// Um OBJ (em mm) com `caixas` caixas `c × l × e`, cada uma no seu objeto e com o material
    /// `Madeira` (veio pelo U, que cresce ao longo de X), lado a lado em X.
    fn obj(caixas: &[(&str, f64, f64, f64)]) -> String {
        let mut texto = "mtllib m.mtl\n".to_owned();
        let (mut vertices, mut uvs, mut x0) = (0, 0, 0.0);
        for (nome, c, l, e) in caixas {
            texto += &format!("o {nome}\nusemtl Madeira\n");
            for z in [0.0, *e] {
                for (dx, dy) in [(0.0, 0.0), (*c, 0.0), (*c, *l), (0.0, *l)] {
                    texto += &format!("v {} {} {}\n", x0 + dx, dy, z);
                }
            }
            texto += "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n";
            for f in [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [3, 7, 6, 2],
                [0, 4, 7, 3],
                [1, 2, 6, 5],
            ] {
                let vs: Vec<String> = f
                    .iter()
                    .map(|&i| format!("{}/{}", vertices + i + 1, uvs + i % 4 + 1))
                    .collect();
                texto += &format!("f {}\n", vs.join(" "));
            }
            vertices += 8;
            uvs += 4;
            x0 += c + 100.0;
        }
        texto
    }

    fn fonte() -> RecursosEmMemoria {
        RecursosEmMemoria::novo().com("m.mtl", MTL)
    }

    /// Um `.glb` com uma caixa 600 × 400 × 18 mm (em metros) e os nós dados (JSON dos nós; os
    /// que usam a malha põem `"mesh": 0`).
    fn glb(nos: &str, raizes: &str) -> Vec<u8> {
        let (c, l, e) = (0.6f32, 0.4f32, 0.018f32);
        let posicoes = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        let indices: [u16; 36] = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ];
        let mut bin = Vec::new();
        for v in posicoes.iter().flatten() {
            bin.extend(v.to_le_bytes());
        }
        for i in indices {
            bin.extend(i.to_le_bytes());
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":{raizes}}}],"nodes":{nos},
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3","min":[0,0,0],"max":[{c},{l},{e}]}},
            {{"bufferView":1,"componentType":5123,"count":36,"type":"SCALAR"}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":96}},{{"buffer":0,"byteOffset":96,"byteLength":72}}],
            "buffers":[{{"byteLength":168}}]}}"#
        );
        let mut texto = json.into_bytes();
        while texto.len() % 4 != 0 {
            texto.push(b' ');
        }
        let mut blocos = Vec::new();
        blocos.extend((texto.len() as u32).to_le_bytes());
        blocos.extend(0x4E4F_534Au32.to_le_bytes());
        blocos.extend(&texto);
        blocos.extend((bin.len() as u32).to_le_bytes());
        blocos.extend(0x004E_4942u32.to_le_bytes());
        blocos.extend(&bin);
        let mut arquivo = Vec::new();
        arquivo.extend(b"glTF");
        arquivo.extend(2u32.to_le_bytes());
        arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
        arquivo.extend(blocos);
        arquivo
    }

    /// Um armário (nó sem malha) com duas peças filhas e uma terceira solta, num glTF.
    fn tela_gltf() -> (Sessao, TelaDeImportacao) {
        let mut sessao = Sessao::nova();
        let bytes = glb(
            r#"[{"name":"Armario","children":[1,2]},
                {"name":"Porta","mesh":0},
                {"name":"Lateral","mesh":0,"translation":[1,0,0]},
                {"name":"Tampo","mesh":0,"translation":[0,0,2]}]"#,
            "[0,3]",
        );
        let importacao = sessao
            .preparar_importacao(&bytes, "armario.glb", &RecursosEmMemoria::novo())
            .expect("o glb de teste importa");
        (sessao, TelaDeImportacao::nova(importacao))
    }

    fn tela(caixas: &[(&str, f64, f64, f64)]) -> (Sessao, TelaDeImportacao) {
        let mut sessao = Sessao::nova();
        let importacao = sessao
            .preparar_importacao(obj(caixas).as_bytes(), "modelo.obj", &fonte())
            .expect("o OBJ de teste importa");
        (sessao, TelaDeImportacao::nova(importacao))
    }

    /// Uma caixa de 60 m pede decisão de escala: o motivo aparece, a pergunta fica fora da lista
    /// rolável do laudo e o motivo some do rodapé quando o usuário responde.
    #[test]
    fn importar_desligado_diz_o_motivo_ate_a_pergunta_ser_respondida() {
        let (_sessao, mut tela) = tela(&[("Gigante", 60_000.0, 40_000.0, 1_800.0)]);
        let saude = tela.saude();
        assert!(!saude.pode_confirmar);
        assert_eq!(saude.decisoes_pendentes, 1);
        assert_eq!(
            saude.motivo_do_bloqueio,
            "Para importar, falta responder 1 pergunta."
        );
        assert_eq!(saude.perguntas.len(), 1);
        assert!(
            saude
                .achados_principais
                .iter()
                .chain(&saude.achados_informacao)
                .all(|a| !a.pede_confirmacao),
            "nenhuma pergunta fica escondida na lista rolável"
        );

        let indice = saude.perguntas[0].indice_decisao as usize;
        tela.importacao
            .responder_decisao(indice, false)
            .expect("manter como está");
        let saude = tela.saude();
        assert!(saude.pode_confirmar);
        assert_eq!(saude.motivo_do_bloqueio, "");
        assert_eq!(
            saude.perguntas.len(),
            1,
            "a pergunta respondida continua à vista, para poder mudar a resposta"
        );
    }

    #[test]
    fn motivo_do_bloqueio_conta_as_perguntas() {
        assert_eq!(motivo_do_bloqueio(0), "");
        assert_eq!(
            motivo_do_bloqueio(3),
            "Para importar, falta responder 3 perguntas."
        );
    }

    fn painel_e_vidro() -> [(&'static str, f64, f64, f64); 3] {
        // Lateral (600 × 400 × 18) vira sugestão; o bloco de 300 mm de espessura fica travado
        // pelo limite; a moldura fina também.
        [
            ("Lateral", 600.0, 400.0, 18.0),
            ("Bloco", 300.0, 300.0, 300.0),
            ("Fita", 600.0, 400.0, 1.0),
        ]
    }

    #[test]
    fn abrir_a_tela_nao_mexe_no_projeto() {
        let mut sessao = Sessao::nova();
        let antes = sessao.projeto().clone();
        let importacao = sessao
            .preparar_importacao(obj(&painel_e_vidro()).as_bytes(), "modelo.obj", &fonte())
            .unwrap();
        let tela = TelaDeImportacao::nova(importacao);
        assert_eq!(sessao.projeto(), &antes);
        assert_eq!(tela.titulo(), "modelo.obj");
        assert!(tela.formato().contains("OBJ"));
        assert_eq!(tela.como(), ComoEntra::Decoracao);
    }

    #[test]
    fn a_arvore_mostra_medidas_e_trava_o_que_nao_e_chapa() {
        let (_, tela) = tela(&painel_e_vidro());
        let linhas = tela.linhas_tela();
        let lateral = linhas.iter().find(|l| l.nome == "Lateral").unwrap();
        assert!(lateral.tem_sugestao && lateral.marcada && !lateral.travada);
        assert_eq!(lateral.detalhe, "18 × 400 × 600 mm");
        let bloco = linhas.iter().find(|l| l.nome == "Bloco").unwrap();
        assert!(bloco.tem_sugestao && bloco.travada && !bloco.marcada);
        let fita = linhas.iter().find(|l| l.nome == "Fita").unwrap();
        assert!(fita.travada, "1 mm está abaixo do mínimo da empresa");
        // A tela nasce com a primeira peça sugerida selecionada e o detalhe preenchido.
        assert!(lateral.selecionada);
        let d = tela.detalhe().unwrap();
        assert_eq!(d.nome, "Lateral");
        assert_eq!(
            (d.espessura.as_str(), d.largura.as_str()),
            ("18 mm", "400 mm")
        );
        assert!(d.marcada && !d.travada && d.motivo.is_empty());
    }

    #[test]
    fn peca_travada_mostra_o_motivo_e_nao_marca() {
        let (_, mut tela) = tela(&painel_e_vidro());
        let i = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Bloco")
            .unwrap();
        tela.selecionar(i);
        let d = tela.detalhe().unwrap();
        assert!(d.travada);
        assert!(!d.motivo.is_empty());
        assert!(!tela.marcar(i, true).unwrap(), "travada não marca");
        assert_eq!(tela.como(), ComoEntra::Decoracao);
    }

    #[test]
    fn marcar_passa_para_chapas_livres_e_desmarcar_conta() {
        let (_, mut tela) = tela(&painel_e_vidro());
        let i = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Lateral")
            .unwrap();
        assert_eq!(tela.marcadas(), 1);
        assert!(tela.marcar(i, false).unwrap());
        assert_eq!(tela.marcadas(), 0);
        assert_eq!(
            tela.como(),
            ComoEntra::Decoracao,
            "desmarcar não muda o modo"
        );
        assert!(tela.marcar(i, true).unwrap());
        assert_eq!(tela.marcadas(), 1);
        assert_eq!(tela.como(), ComoEntra::ChapasLivres);
    }

    #[test]
    fn linhas_de_veio_so_aparecem_em_chapas_livres() {
        let (_, mut tela) = tela(&painel_e_vidro());
        assert!(tela.anotacoes().is_empty(), "em decoração não há chapas");
        tela.definir_como(ComoEntra::ChapasLivres);
        assert!(
            !tela.anotacoes().is_empty(),
            "a lateral tem veio e está marcada"
        );
        let n = tela.anotacoes().len();
        let i = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Lateral")
            .unwrap();
        tela.marcar(i, false).unwrap();
        assert!(tela.anotacoes().len() < n, "desmarcada, perde as linhas");
    }

    #[test]
    fn girar_o_veio_troca_o_texto_e_as_linhas() {
        let (_, mut tela) = tela(&painel_e_vidro());
        tela.definir_como(ComoEntra::ChapasLivres);
        let antes = tela.anotacoes().to_vec();
        let d0 = tela.detalhe().unwrap();
        assert!(d0.pode_girar_veio, "a lateral tem veio no modelo");
        assert!(tela.girar_veio().unwrap());
        let d1 = tela.detalhe().unwrap();
        assert_ne!(d0.veio, d1.veio);
        assert!(d1.veio.contains("girado"));
        assert_ne!(antes, tela.anotacoes());
        // Girar de novo volta ao veio do modelo.
        assert!(tela.girar_veio().unwrap());
        assert_eq!(tela.detalhe().unwrap().veio, d0.veio);
        assert_eq!(tela.anotacoes(), antes);
    }

    #[test]
    fn clicar_na_linha_destaca_a_peca_no_3d_e_clicar_no_3d_seleciona_a_linha() {
        let (_, mut tela) = tela(&painel_e_vidro());
        let linhas = tela.linhas_tela();
        let bloco = linhas.iter().position(|l| l.nome == "Bloco").unwrap();
        tela.selecionar(bloco);
        let ids = tela.ids_destacados();
        assert_eq!(ids.len(), 1);
        // O id destacado é o da peça "Bloco" na cena da prévia.
        let objeto = tela.cena().objeto(ids[0]).unwrap().nome.clone();
        assert_eq!(objeto, "Bloco");

        // Clique no 3D: o id de outra peça seleciona a linha dela e pede a rolagem.
        let fita_id = tela
            .cena()
            .objetos
            .iter()
            .find(|o| o.nome == "Fita")
            .unwrap()
            .id;
        let pedidos = tela.pedidos_de_rolagem();
        assert!(tela.escolher_id(fita_id));
        let fita = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Fita")
            .unwrap();
        assert_eq!(tela.selecionada(), Some(fita));
        assert_eq!(tela.pedidos_de_rolagem(), pedidos + 1);
        // Fundo (id 0) e id inexistente não mudam nada.
        assert!(!tela.escolher_id(0));
        assert!(!tela.escolher_id(999));
        assert_eq!(tela.selecionada(), Some(fita));
    }

    #[test]
    fn selecionar_um_no_destaca_os_nos_de_baixo() {
        let (_, mut tela) = tela_gltf();
        let nomes: Vec<String> = tela.linhas_tela().into_iter().map(|l| l.nome).collect();
        assert_eq!(nomes, ["Armario", "Porta", "Lateral", "Tampo"]);
        let nome_do_id =
            |tela: &TelaDeImportacao, id: u32| tela.cena().objeto(id).unwrap().nome.clone();
        let destacados = |tela: &mut TelaDeImportacao, linha: usize| {
            tela.selecionar(linha);
            let mut nomes: Vec<String> = tela
                .ids_destacados()
                .iter()
                .map(|&id| nome_do_id(tela, id))
                .collect();
            nomes.sort();
            nomes
        };
        // O nó "Armario" não tem malha: destaca as peças dele (e só elas).
        assert_eq!(destacados(&mut tela, 0), ["Lateral", "Porta"]);
        assert_eq!(destacados(&mut tela, 1), ["Porta"]);
        assert_eq!(destacados(&mut tela, 3), ["Tampo"]);
        // Aninhamento: a profundidade da árvore aparece na tela.
        let niveis: Vec<i32> = tela.linhas_tela().iter().map(|l| l.nivel).collect();
        assert_eq!(niveis, [0, 1, 1, 0]);
        assert!(tela.linhas_tela()[0].so_grupo);
    }

    #[test]
    fn em_gltf_a_unidade_e_so_para_conferir() {
        let (_, mut tela) = tela_gltf();
        assert!(!tela.importacao().pode_trocar_unidade());
        assert!(tela.texto_da_unidade_informada().contains("metros"));
        assert_eq!(tela.indice_da_unidade(), Some(2));
        assert!(
            tela.definir_unidade(0).is_err(),
            "o arquivo é quem diz a unidade"
        );
        assert_eq!(tela.indice_da_unidade(), Some(2));
        // O tamanho total é de 3 peças de 600 mm lado a lado no grupo e no tampo.
        assert!(tela.importacao().tamanho_total_texto().contains(" m × "));
    }

    /// D3: num Collada sem `<unit>` a tela mostra a unidade padrão do formato só para conferir
    /// (sem o seletor, e trocar é recusado).
    #[test]
    fn collada_sem_unit_mostra_a_unidade_padrao_sem_seletor() {
        let xml = "<?xml version=\"1.0\"?>\
            <COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\
            <asset><up_axis>Z_UP</up_axis></asset>\
            <library_geometries><geometry id=\"g\"><mesh>\
            <source id=\"p\"><float_array id=\"pa\" count=\"24\">\
            0 0 0 0.6 0 0 0.6 0.4 0 0 0.4 0 0 0 0.018 0.6 0 0.018 0.6 0.4 0.018 0 0.4 0.018\
            </float_array><technique_common><accessor source=\"#pa\" count=\"8\" stride=\"3\">\
            <param name=\"X\" type=\"float\"/><param name=\"Y\" type=\"float\"/><param name=\"Z\" type=\"float\"/>\
            </accessor></technique_common></source>\
            <vertices id=\"v\"><input semantic=\"POSITION\" source=\"#p\"/></vertices>\
            <triangles count=\"12\"><input semantic=\"VERTEX\" source=\"#v\" offset=\"0\"/>\
            <p>0 2 1 0 3 2 4 5 6 4 6 7 0 1 5 0 5 4 3 7 6 3 6 2 0 4 7 0 7 3 1 2 6 1 6 5</p>\
            </triangles></mesh></geometry></library_geometries>\
            <library_visual_scenes><visual_scene id=\"c\"><node id=\"n\" name=\"Painel\">\
            <instance_geometry url=\"#g\"/></node></visual_scene></library_visual_scenes>\
            <scene><instance_visual_scene url=\"#c\"/></scene></COLLADA>";
        let mut sessao = Sessao::nova();
        let importacao = sessao
            .preparar_importacao(xml.as_bytes(), "painel.dae", &RecursosEmMemoria::novo())
            .expect("o Collada de teste importa");
        let mut tela = TelaDeImportacao::nova(importacao);
        assert!(
            !tela.importacao().pode_trocar_unidade(),
            "a tela não pode mostrar o seletor"
        );
        let texto = tela.texto_da_unidade_informada();
        assert!(texto.contains("1 m, padrão do formato"), "{texto}");
        assert_eq!(tela.indice_da_unidade(), Some(2));
        assert!(tela.definir_unidade(0).is_err());
        assert_eq!(tela.indice_da_unidade(), Some(2));
    }

    /// D4: "Girar veio de todas as peças deste material" gira as marcadas do material da peça
    /// selecionada (pela identidade do material), e fica desabilitado quando não há veio.
    #[test]
    fn girar_o_veio_do_material_gira_as_marcadas_e_desabilita_sem_veio() {
        let (_, mut tela) = tela(&[
            ("A", 600.0, 400.0, 18.0),
            ("B", 500.0, 300.0, 18.0),
            ("Bloco", 300.0, 300.0, 300.0),
        ]);
        let d = tela.detalhe().unwrap();
        assert_eq!(d.nome, "A");
        assert!(d.pode_girar_veio_do_material);
        let veio_antes = d.veio.clone();
        assert_eq!(
            tela.girar_veio_do_material().unwrap(),
            2,
            "A e B; o bloco está travado"
        );
        let girados: Vec<bool> = tela
            .importacao()
            .sugestoes()
            .iter()
            .map(|s| s.veio_girado)
            .collect();
        assert_eq!(girados, [true, true, false]);
        assert_ne!(tela.detalhe().unwrap().veio, veio_antes);
        // Desmarcada, a peça não gira junto.
        let b = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "B")
            .unwrap();
        assert!(tela.marcar(b, false).unwrap());
        assert_eq!(tela.girar_veio_do_material().unwrap(), 1);

        // Sem veio (glTF sem textura): o botão fica desabilitado e não gira nada.
        let (_, mut sem_veio) = tela_gltf();
        sem_veio.selecionar(1);
        let d = sem_veio.detalhe().unwrap();
        assert!(!d.pode_girar_veio && !d.pode_girar_veio_do_material);
        assert_eq!(sem_veio.girar_veio_do_material().unwrap(), 0);
    }

    /// M1: a peça maior que a chapa inteira provisória (2750 × 1850, considerando o veio) mostra
    /// o aviso no detalhe e continua marcável.
    #[test]
    fn peca_maior_que_a_chapa_provisoria_avisa_e_continua_marcavel() {
        let (_, mut tela) = tela(&[
            ("Tampo", 3000.0, 600.0, 30.0),
            ("Painel", 600.0, 400.0, 18.0),
            ("Tira", 2000.0, 300.0, 18.0),
        ]);
        let linha = |tela: &TelaDeImportacao, nome: &str| {
            tela.linhas_tela()
                .iter()
                .position(|l| l.nome == nome)
                .unwrap()
        };
        let tampo = linha(&tela, "Tampo");
        tela.selecionar(tampo);
        let d = tela.detalhe().unwrap();
        assert!(
            d.aviso.contains("Maior que a chapa provisória"),
            "{}",
            d.aviso
        );
        assert!(d.marcada && !d.travada, "continua marcável");
        assert!(tela.marcar(tampo, false).unwrap() && tela.marcar(tampo, true).unwrap());
        let painel = linha(&tela, "Painel");
        tela.selecionar(painel);
        assert!(tela.detalhe().unwrap().aviso.is_empty());
        // O veio conta: 2000 × 300 cabe com o veio no comprimento, mas não com o veio na
        // largura (a peça teria de girar).
        let tira = linha(&tela, "Tira");
        tela.selecionar(tira);
        assert!(tela.detalhe().unwrap().aviso.is_empty());
        assert!(tela.girar_veio().unwrap());
        assert!(!tela.detalhe().unwrap().aviso.is_empty());
    }

    /// M3 e R2 vivem no Slint, que os testes não abrem: fixa-se aqui, pelo texto, o que não pode
    /// regredir em silêncio.
    #[test]
    fn contratos_da_interface_no_slint() {
        let tela = include_str!("../ui/importacao.slint");
        // M3: Enter não confirma a importação; só o botão "Importar". Esc cancela.
        assert!(!tela.contains("Key.Return"), "Enter não pode confirmar");
        assert!(tela.contains("Key.Escape"));
        // M2: em "Decoração" as caixas de marcar ficam esmaecidas.
        // Decoração (0) e projeto do arquiteto (2) são os dois em que nada vira chapa: `!= 1`.
        assert!(tela.contains("esmaecida: ImportacaoUi.entrar-como != 1;"));
        // Projeto do arquiteto: a linha dos campos aparece só no 2, e o botão some na troca.
        assert!(tela.contains("if ImportacaoUi.entrar-como == 2: HorizontalLayout {"));
        assert!(tela.contains("if ImportacaoUi.pode-ser-do-arquiteto: Botao {"));
        // R2: os diálogos genéricos (salvar alterações, trava perdida...) vêm DEPOIS da tela de
        // importação no principal.slint, para ficarem por cima dela.
        let principal = include_str!("../ui/principal.slint");
        let importacao = principal
            .find("if ImportacaoUi.aberta: TelaImportacao")
            .expect("a tela de importação está no principal");
        let dialogo = principal
            .find("if root.dlg-visivel: Dialogo")
            .expect("o diálogo genérico está no principal");
        assert!(
            importacao < dialogo,
            "o diálogo genérico precisa ser declarado depois (por cima) da tela de importação"
        );
        // O diálogo genérico é o último elemento da raiz: depois dele, nenhum `if` no nível da raiz (4 espaços).
        assert!(
            !principal[dialogo..]
                .lines()
                .skip(1)
                .any(|linha| linha.starts_with("    if ")),
            "o diálogo genérico precisa ser o último elemento da raiz do principal.slint"
        );
    }

    /// A prévia "Ver versão mais leve" tem o tamanho da importação, não o da unidade do arquivo: um OBJ em milímetros
    /// (1.0) e em centímetros (10.0), com a caixa de 600 x 400 x 700 mm, tem de sair com essas medidas. Antes, a prévia
    /// tratava 1 m como 1 mm e a caixa saía mil vezes menor.
    #[test]
    fn a_previa_mais_leve_tem_o_tamanho_da_importacao() {
        use crate::simplificacao_ui::dados_para_a_previa;
        use editor::simplificacao_bloco::{
            NivelDeReducao, calcular_previa_simplificacao, montar_cena_vista_de_previa,
        };
        use importador::Acompanhamento;

        // (unidade do arquivo em mm, caixa no arquivo): nas duas, a caixa mede 600 x 400 x 700 mm.
        for (mm_do_arquivo, caixa) in [(1.0, (600.0, 400.0, 700.0)), (10.0, (60.0, 40.0, 70.0))] {
            let (_sessao, mut tela) = tela(&[("Caixa", caixa.0, caixa.1, caixa.2)]);
            let indice = UNIDADES
                .iter()
                .position(|(_, mm)| *mm == mm_do_arquivo)
                .expect("a unidade está na tabela");
            tela.definir_unidade(indice)
                .expect("trocar a unidade do OBJ");
            let importacao = tela.importacao();
            assert_eq!(importacao.mm_por_unidade(), mm_do_arquivo);
            let total = importacao
                .tamanho_total_mm()
                .expect("a caixa tem triângulos");
            // A ordem dos eixos segue o arquivo (o OBJ tem Y e Z trocados): confere-se as três medidas, em qualquer ordem.
            let mut medidas = total.to_vec();
            medidas.sort_by(f64::total_cmp);
            for (medida, esperada) in medidas.iter().zip([400.0, 600.0, 700.0]) {
                assert!((medida - esperada).abs() < 0.01, "{total:?}");
            }

            let (cena, mm, _nome) = dados_para_a_previa(importacao);
            let vista = montar_cena_vista_de_previa(&cena, mm);
            let caixa_vista = vista.caixa();
            for (eixo, esperada) in total.iter().enumerate() {
                let medida = caixa_vista.max[eixo] - caixa_vista.min[eixo];
                assert!(
                    (medida - esperada).abs() < 0.01,
                    "eixo {eixo}: a vista tem {medida} mm e a importação {esperada}"
                );
            }

            let previa = calcular_previa_simplificacao(
                &cena,
                mm,
                NivelDeReducao::Media50,
                &Acompanhamento::default(),
            )
            .expect("a prévia não foi cancelada");
            assert_eq!(previa.cena_simplificada.mm_por_unidade, 1000.0);
        }
    }

    /// R1: um modelo com muitos nós. Destacar a raiz e pedir os ids a cada quadro da prévia não
    /// pode custar nós² (a conta era refeita a cada quadro, inclusive a cada movimento do mouse).
    #[test]
    fn destacar_a_raiz_de_um_modelo_grande_e_calculado_uma_vez_e_nao_por_quadro() {
        use std::time::Instant;
        let n = 2000;
        let filhos: Vec<String> = (1..=n).map(|k| k.to_string()).collect();
        let mut nos = vec![format!(
            r#"{{"name":"Raiz","children":[{}]}}"#,
            filhos.join(",")
        )];
        for k in 0..n {
            nos.push(format!(
                r#"{{"name":"P{k}","mesh":0,"translation":[{},0,0]}}"#,
                f64::from(k) * 0.7
            ));
        }
        let mut sessao = Sessao::nova();
        let bytes = glb(&format!("[{}]", nos.join(",")), "[0]");
        let importacao = sessao
            .preparar_importacao(&bytes, "grande.glb", &RecursosEmMemoria::novo())
            .unwrap();
        let mut tela = TelaDeImportacao::nova(importacao);
        let raiz = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Raiz")
            .unwrap();
        let t0 = Instant::now();
        tela.selecionar(raiz);
        let selecionar = t0.elapsed();
        assert_eq!(tela.ids_destacados().len(), n as usize);
        // Os ids de uma peça só continuam certos depois de voltar da raiz.
        tela.selecionar(raiz + 1);
        assert_eq!(tela.ids_destacados().len(), 1);
        tela.selecionar(raiz);
        // 1000 "quadros": é só ler o que já está calculado.
        let t1 = Instant::now();
        let mut total = 0;
        for _ in 0..1000 {
            total += std::hint::black_box(tela.ids_destacados()).len();
        }
        let quadros = t1.elapsed();
        assert_eq!(total, 1000 * n as usize);
        println!(
            "R1 (debug): {n} filhos: selecionar a raiz {selecionar:?}; 1000 quadros {quadros:?}"
        );
        assert!(
            quadros.as_millis() < 100,
            "1000 quadros levaram {quadros:?}: o destaque está sendo refeito por quadro"
        );
    }

    #[test]
    fn orbita_clique_e_zoom() {
        let (_, mut tela) = tela(&painel_e_vidro());
        let (az0, el0) = tela.angulos();
        // Movimento abaixo do limiar: continua sendo clique.
        tela.apertar(100.0, 100.0);
        assert_eq!(tela.mover(101.0, 101.0), Pedido::Nada);
        assert_eq!(tela.soltar(101.0, 101.0), Pedido::Escolher(101, 101));
        assert_eq!(tela.angulos(), (az0, el0));
        // Arrasto: gira e o soltar não é clique.
        tela.apertar(100.0, 100.0);
        assert_eq!(tela.mover(140.0, 110.0), Pedido::Redesenhar);
        assert_eq!(tela.soltar(140.0, 110.0), Pedido::Nada);
        let (az1, el1) = tela.angulos();
        assert!(az1 != az0 && el1 != el0);
        // A elevação não passa dos polos.
        tela.apertar(0.0, 0.0);
        tela.mover(0.0, 100_000.0);
        assert!(tela.angulos().1 <= ELEVACAO_MAXIMA);
        // Zoom e reenquadrar.
        tela.rolar(2.0);
        assert!(tela.zoom() > 1.0);
        tela.rolar(-1000.0);
        assert!((tela.zoom() - ZOOM_MINIMO).abs() < 1e-9);
        tela.reenquadrar();
        assert_eq!(tela.zoom(), 1.0);
        let (az, el) = tela.angulos();
        assert!((az - 45.0).abs() < 1e-9 && (el - elevacao_isometrica()).abs() < 1e-9);
    }

    #[test]
    fn a_camera_inicial_e_a_isometrica_do_enquadramento() {
        let (_, tela) = tela(&painel_e_vidro());
        let minha = tela.camera(1.5);
        let caixa = tela.cena().caixa();
        let iso = vista3d::camera_isometrica(&caixa, 1.5);
        for k in 0..3 {
            assert!((minha.olho[k] - iso.olho[k]).abs() < 1e-6);
            assert!((minha.alvo[k] - iso.alvo[k]).abs() < 1e-6);
        }
        assert_eq!(minha.projecao, iso.projecao);
        // Todos os cantos da caixa cabem na imagem.
        for c in caixa.cantos() {
            let (x, y, _) = minha.projetar(c, 600.0, 400.0).unwrap();
            assert!((0.0..=600.0).contains(&x) && (0.0..=400.0).contains(&y));
        }
    }

    #[test]
    fn trocar_a_unidade_refaz_a_previa_e_mantem_as_escolhas() {
        let (_, mut tela) = tela(&painel_e_vidro());
        assert!(tela.importacao().pode_trocar_unidade());
        assert_eq!(tela.indice_da_unidade(), Some(0));
        let versao = tela.versao_da_cena();
        let total = tela.importacao().tamanho_total_texto();
        let i = tela
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Lateral")
            .unwrap();
        tela.marcar(i, false).unwrap();
        tela.selecionar(i);
        tela.rolar(3.0);
        // cm: o mesmo OBJ passa a valer dez vezes mais.
        tela.definir_unidade(1).unwrap();
        assert_eq!(tela.indice_da_unidade(), Some(1));
        assert!(tela.versao_da_cena() > versao);
        assert_ne!(tela.importacao().tamanho_total_texto(), total);
        assert_eq!(tela.zoom(), 1.0, "tamanho novo, enquadramento novo");
        // A desmarcação da pessoa e a seleção continuam na mesma peça.
        let linha = &tela.linhas_tela()[tela.selecionada().unwrap()];
        assert_eq!(linha.nome, "Lateral");
        assert!(!linha.marcada);
        assert!(tela.definir_unidade(9).is_err());
    }

    /// D2: o corpo selecionado e as escolhas dele continuam os mesmos depois de trocar a unidade
    /// (o detalhe da árvore não pula para outra peça).
    #[test]
    fn trocar_a_unidade_mantem_a_selecao_e_as_escolhas_no_mesmo_corpo() {
        // Um objeto só: A, um cisco de 0,02 (corpo só em cm), B e C (60 de largura).
        let mut texto = "o Armario\nusemtl Madeira\nmtllib m.mtl\n".to_owned();
        let (mut vertices, mut uvs) = (0, 0);
        for (x0, c, l, e) in [
            (0.0, 100.0, 50.0, 3.5),
            (150.0, 0.02, 0.02, 0.02),
            (200.0, 100.0, 50.0, 3.5),
            (400.0, 100.0, 60.0, 3.5),
        ] {
            for z in [0.0, e] {
                for (dx, dy) in [(0.0, 0.0), (c, 0.0), (c, l), (0.0, l)] {
                    texto += &format!("v {} {} {}\n", x0 + dx, dy, z);
                }
            }
            texto += "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n";
            for f in [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [3, 7, 6, 2],
                [0, 4, 7, 3],
                [1, 2, 6, 5],
            ] {
                let vs: Vec<String> = f
                    .iter()
                    .map(|&i| format!("{}/{}", vertices + i + 1, uvs + i % 4 + 1))
                    .collect();
                texto += &format!("f {}\n", vs.join(" "));
            }
            vertices += 8;
            uvs += 4;
        }
        let mut sessao = Sessao::nova();
        let importacao = sessao
            .preparar_importacao(texto.as_bytes(), "armario.obj", &fonte())
            .unwrap();
        let mut tela = TelaDeImportacao::nova(importacao);
        let linha_de_c = |tela: &TelaDeImportacao, largura: &str| {
            tela.linhas_tela()
                .iter()
                .position(|l| l.detalhe.contains(&format!("× {largura} ×")))
                .unwrap_or_else(|| panic!("sem linha com largura {largura}"))
        };
        let c = linha_de_c(&tela, "60");
        tela.selecionar(c);
        assert!(tela.marcar(c, false).unwrap());
        assert!(tela.girar_veio().unwrap());

        tela.definir_unidade(1).unwrap();
        let c = linha_de_c(&tela, "600");
        assert_eq!(tela.selecionada(), Some(c), "a seleção seguiu o corpo C");
        let linha = &tela.linhas_tela()[c];
        assert!(!linha.marcada);
        assert!(tela.detalhe().unwrap().veio.contains("girado"));
        // Nenhuma outra peça foi mexida.
        let mexidas = tela
            .linhas_tela()
            .iter()
            .filter(|l| l.tem_sugestao && !l.travada && !l.marcada)
            .count();
        assert_eq!(mexidas, 1);
        assert!(tela.avisos().iter().all(|a| !a.contains("juntou")));
    }

    #[test]
    fn confirmar_poe_o_que_a_pessoa_escolheu_no_projeto() {
        let (mut sessao, mut tela) = tela(&painel_e_vidro());
        let n_antes = sessao.projeto().moveis().len();
        // Como decoração: nenhum móvel novo.
        let r = tela.confirmar(&mut sessao).unwrap();
        assert!(r.decoracao.is_some() && r.chapas.is_empty());
        assert_eq!(sessao.projeto().moveis().len(), n_antes);
        sessao.desfazer();

        // Como chapas livres: um móvel com a chapa marcada.
        tela.definir_como(ComoEntra::ChapasLivres);
        let r = tela.confirmar(&mut sessao).unwrap();
        assert_eq!(r.chapas.len(), 1);
        assert_eq!(sessao.projeto().moveis().len(), n_antes + 1);
    }

    /// O índice de blocos some ao trocar a unidade (a cena muda), e volta a existir quando é calculado de novo.
    #[test]
    fn indice_do_arquiteto_calculado_some_com_a_troca_de_unidade() {
        let (_sessao, mut tela) = tela(&painel_e_vidro());
        assert!(!tela.importacao().indice_do_arquiteto_calculado());
        tela.importacao().aquecer_indice_do_arquiteto();
        assert!(tela.importacao().indice_do_arquiteto_calculado());
        let outra = (0..UNIDADES.len())
            .find(|&i| Some(i) != tela.indice_da_unidade())
            .expect("outra unidade");
        tela.definir_unidade(outra).expect("trocar a unidade");
        assert!(
            !tela.importacao().indice_do_arquiteto_calculado(),
            "trocar a unidade descarta o índice"
        );
    }

    /// O projeto do arquiteto vira uma remessa (com quem veio e a data de hoje) e uma malha; voltar a
    /// "Decoração" depois dele, sem remessa, não cria nenhuma.
    #[test]
    fn projeto_do_arquiteto_vira_uma_remessa_e_decoracao_nao_vira() {
        let (mut sessao, mut tela) = tela(&painel_e_vidro());
        tela.escolher_entrada(2);
        tela.mudar_dados_do_arquiteto("Escritório Exemplo".to_owned(), "Revisão 2".to_owned());
        let malhas_antes = sessao.projeto().malhas().len();
        tela.confirmar(&mut sessao).unwrap();
        let remessas: Vec<_> = sessao
            .projeto()
            .remessas()
            .iter()
            .map(|(_, r)| r.clone())
            .collect();
        assert_eq!(remessas.len(), 1);
        assert_eq!(remessas[0].de_quem, "Escritório Exemplo");
        assert_eq!(remessas[0].data, crate::prancha_ui::data_de_hoje());
        assert_eq!(sessao.projeto().malhas().len(), malhas_antes + 1);
        sessao.desfazer();

        tela.escolher_entrada(0);
        tela.confirmar(&mut sessao).unwrap();
        assert_eq!(sessao.projeto().remessas().iter().count(), 0);
    }

    /// "Chapas livres" desliga o projeto do arquiteto; numa tela de troca o 2 não muda nada; e
    /// escolher o 2 zera "Simplificar depois de importar".
    #[test]
    fn escolher_entrada_desliga_e_zera_como_o_contrato_manda() {
        // A tela de troca é uma tela nova: começa em "Decoração".
        let (_outra, tela_de_troca) = tela(&painel_e_vidro());
        let (_sessao, mut tela) = tela(&painel_e_vidro());
        tela.escolher_entrada(2);
        assert_eq!(tela.entrada(), 2);
        tela.escolher_entrada(1);
        assert_eq!(tela.entrada(), 1);
        assert!(!tela.do_arquiteto);

        tela.escolher_entrada(2);
        tela.simplificar_depois = true;
        tela.escolher_entrada(2);
        assert!(!tela.simplificar_depois);

        let bloco = modelo::Id::<modelo::ObjetoMalha>::novo();
        let mut troca = tela_de_troca.com_troca(Some(bloco));
        troca.escolher_entrada(2);
        assert_eq!(troca.entrada(), 0);
        assert!(!troca.do_arquiteto);
    }

    /// Com o projeto do arquiteto, "Simplificar depois" é recusado com o texto da regra; a
    /// pergunta do B12 fica como estava.
    #[test]
    fn projeto_do_arquiteto_recusa_simplificar_depois_e_nao_muda_a_pergunta() {
        let (_sessao, mut tela) = tela(&painel_e_vidro());
        tela.escolher_entrada(2);
        let pendentes = tela.importacao().decisoes_pendentes();
        let erro = tela.responder_excesso(0, true).unwrap_err();
        assert_eq!(
            erro,
            "O projeto do arquiteto entra inteiro, sem simplificar. Escolha «Importar assim mesmo»."
        );
        assert_eq!(tela.entrada(), 2);
        assert!(!tela.simplificar_depois);
        assert_eq!(tela.importacao().decisoes_pendentes(), pendentes);
    }

    /// Marcar uma peça para chapa sai do projeto do arquiteto, como "Chapas livres".
    #[test]
    fn marcar_uma_peca_tira_o_projeto_do_arquiteto() {
        let (_sessao, mut tela) = tela(&painel_e_vidro());
        tela.escolher_entrada(2);
        // O painel começa com a Lateral marcada e as outras travadas: desmarcada, ela se marca de novo.
        tela.marcar_todas(false).unwrap();
        let i = tela
            .linhas_tela()
            .iter()
            .position(|l| l.tem_sugestao && !l.travada && !l.marcada)
            .expect("o painel de teste tem uma peça que se marca");
        assert!(tela.marcar(i, true).unwrap());
        assert_eq!(tela.entrada(), 1);
    }

    #[test]
    fn o_resumo_conta_pecas_e_nos() {
        let (_, tela) = tela(&painel_e_vidro());
        assert_eq!(tela.resumo(), "3 peças sugeridas como chapa · 3 nós");
        let (_, uma) = self::tela(&[("Lateral", 600.0, 400.0, 18.0)]);
        assert_eq!(uma.resumo(), "1 peça sugerida como chapa · 1 nó");
    }

    #[test]
    fn o_texto_da_unidade_informada_nomeia_a_unidade() {
        let (_, tela) = tela(&painel_e_vidro());
        // OBJ não informa: o texto só é usado em glTF e Collada, mas nunca deve quebrar.
        assert!(tela.texto_da_unidade_informada().contains("milímetros"));
        assert_eq!(
            TelaDeImportacao::nomes_das_unidades(),
            ["mm", "cm", "m", "pol"]
        );
    }

    /// Os botões de lote e o contador seguem a marcação: "Marcar todas" só habilita com algo
    /// desmarcado (e sem contar as travadas), e o contador diz "N de M".
    #[test]
    fn marcar_todas_habilita_os_botoes_certos_e_conta() {
        let (_, mut tela) = tela(&painel_e_vidro());
        tela.definir_como(ComoEntra::ChapasLivres);
        assert_eq!(tela.contagem_de_marcadas(), "1 de 3 marcadas");
        let lotes = tela.lotes();
        assert!(
            !lotes.marcar_todas,
            "a Lateral já está marcada; as outras são travadas"
        );
        assert!(lotes.desmarcar_todas);

        assert_eq!(tela.marcar_todas(false).unwrap(), 1);
        assert_eq!(tela.contagem_de_marcadas(), "0 de 3 marcadas");
        let lotes = tela.lotes();
        assert!(lotes.marcar_todas && !lotes.desmarcar_todas);
        assert_eq!(
            tela.marcar_todas(true).unwrap(),
            1,
            "as travadas não entram"
        );
        assert_eq!(tela.contagem_de_marcadas(), "1 de 3 marcadas");
    }

    /// "Marcar este grupo" vale para a linha selecionada e o que está embaixo dela; "Marcar todas
    /// deste material" usa o material da peça selecionada e não existe sem material.
    #[test]
    fn grupo_e_material_seguem_a_selecao() {
        let (_, mut tela) = tela_gltf();
        tela.definir_como(ComoEntra::ChapasLivres);
        // Linha 0: o Armário (sem sugestão), com as duas peças de baixo.
        tela.selecionar(0);
        let lotes = tela.lotes();
        assert!(!lotes.marcar_grupo && lotes.desmarcar_grupo);
        assert!(!lotes.marcar_material, "o armário não tem material");
        assert_eq!(tela.marcar_do_grupo(false).unwrap(), 2);
        assert_eq!(tela.contagem_de_marcadas(), "1 de 3 marcadas");
        assert_eq!(tela.marcar_do_grupo(false).unwrap(), 0, "já desmarcado");
        assert!(!tela.lotes().desmarcar_grupo);

        // O glTF não tem material: a peça não tem "este material" para marcar.
        tela.selecionar(1);
        assert!(!tela.lotes().marcar_material);
        assert_eq!(tela.marcar_do_material(true).unwrap(), 0);
        assert!(tela.lotes().marcar_grupo);
    }

    #[test]
    fn marcar_todas_deste_material_pega_as_do_mesmo_material() {
        let (_, mut tela) = tela(&[
            ("A", 600.0, 400.0, 18.0),
            ("B", 600.0, 400.0, 18.0),
            ("C", 600.0, 400.0, 18.0),
        ]);
        tela.definir_como(ComoEntra::ChapasLivres);
        assert!(tela.marcar(1, false).unwrap());
        tela.selecionar(0);
        assert!(
            tela.lotes().marcar_material,
            "B desmarcada, do mesmo material"
        );
        assert_eq!(tela.marcar_do_material(true).unwrap(), 1);
        assert_eq!(tela.contagem_de_marcadas(), "3 de 3 marcadas");
        assert!(!tela.lotes().marcar_material);
    }

    /// Medida (não prova): 20 mil sugestões, marcar todas e montar a árvore da tela. Em release
    /// tem de ficar abaixo de 100 ms (o teste só afirma isso em release).
    #[test]
    #[cfg_attr(debug_assertions, ignore = "rodada diária: mede a velocidade")]
    fn marcar_todas_e_redesenhar_a_arvore_em_vinte_mil_pecas_e_rapido_em_release() {
        use std::time::Instant;
        let nomes: Vec<(String, f64, f64, f64)> = (0..20_000)
            .map(|k| (format!("P{k}"), 600.0, 400.0, 18.0))
            .collect();
        let caixas: Vec<(&str, f64, f64, f64)> = nomes
            .iter()
            .map(|(n, c, l, e)| (n.as_str(), *c, *l, *e))
            .collect();
        let (_, mut tela) = tela(&caixas);
        tela.definir_como(ComoEntra::ChapasLivres);
        assert_eq!(tela.importacao().sugestoes().len(), 20_000);

        let t = Instant::now();
        assert_eq!(tela.marcar_todas(false).unwrap(), 20_000);
        let linhas = tela.linhas_tela();
        let lotes = tela.lotes();
        let contagem = tela.contagem_de_marcadas();
        let desmarcar = t.elapsed();
        let t = Instant::now();
        assert_eq!(tela.marcar_todas(true).unwrap(), 20_000);
        let _ = tela.linhas_tela();
        let _ = tela.lotes();
        let marcar = t.elapsed();
        println!(
            "tela 20 mil: desmarcar + árvore {desmarcar:?}; marcar + árvore {marcar:?} ({} linhas; {contagem}; {lotes:?})",
            linhas.len()
        );
        assert_eq!(contagem, "0 de 20000 marcadas");
        if !cfg!(debug_assertions) {
            assert!(marcar < std::time::Duration::from_millis(100), "{marcar:?}");
            assert!(
                desmarcar < std::time::Duration::from_millis(100),
                "{desmarcar:?}"
            );
        }
    }

    /// Espera o trabalho em segundo plano da tela (no máximo 10 s).
    fn esperar_trabalho(tela: &mut TelaDeImportacao) -> Result<(), String> {
        esperar_trabalho_ate(tela, std::time::Duration::from_secs(10))
    }

    /// Espera o trabalho em segundo plano da tela até `limite`. O limite existe só para o teste
    /// não ficar preso para sempre; não é promessa de velocidade.
    fn esperar_trabalho_ate(
        tela: &mut TelaDeImportacao,
        limite: std::time::Duration,
    ) -> Result<(), String> {
        let fim = std::time::Instant::now() + limite;
        loop {
            if let Some(resultado) = tela.receber_trabalho() {
                return resultado;
            }
            assert!(
                std::time::Instant::now() < fim,
                "a troca de unidade não terminou em {limite:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// A troca de unidade em segundo plano chega ao mesmo resultado que a síncrona, sem travar a
    /// tela: enquanto calcula, a importação antiga segue e outra mudança é recusada.
    #[test]
    fn trocar_a_unidade_em_segundo_plano_da_o_mesmo_que_a_sincrona() {
        let (_, mut sincrona) = tela(&painel_e_vidro());
        let (_, mut de_fundo) = tela(&painel_e_vidro());
        let i = sincrona
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Lateral")
            .unwrap();
        sincrona.marcar(i, false).unwrap();
        sincrona.selecionar(i);
        de_fundo.marcar(i, false).unwrap();
        de_fundo.selecionar(i);

        sincrona.definir_unidade(1).unwrap();

        de_fundo.iniciar_unidade(1).expect("começar a troca");
        assert!(de_fundo.trabalhando());
        assert!(
            de_fundo.iniciar_unidade(0).is_err(),
            "com a troca em curso, outra troca é recusada"
        );
        assert_eq!(de_fundo.indice_da_unidade(), Some(0));
        assert_eq!(esperar_trabalho(&mut de_fundo), Ok(()));
        assert!(!de_fundo.trabalhando());
        assert_eq!(de_fundo.indice_da_unidade(), Some(1));
        assert!(
            de_fundo.importacao().indice_do_arquiteto_calculado(),
            "a troca em segundo plano devia deixar o índice do arquiteto calculado"
        );
        assert_eq!(
            de_fundo.importacao().tamanho_total_texto(),
            sincrona.importacao().tamanho_total_texto()
        );
        assert_eq!(de_fundo.selecionada(), sincrona.selecionada());
        assert_eq!(de_fundo.zoom(), 1.0);
    }

    fn lateral_marcada(tela: &TelaDeImportacao) -> bool {
        tela.linhas_tela()
            .iter()
            .find(|l| l.nome == "Lateral")
            .is_some_and(|l| l.marcada)
    }

    /// Com a troca de unidade em curso, desmarcar a Lateral é recusado com o aviso; a escolha
    /// feita antes do cálculo se mantém depois dele, como na troca síncrona. Nada se perde.
    #[test]
    fn desmarcar_durante_o_calculo_e_recusado_e_a_escolha_de_antes_se_mantem() {
        let (_, mut sincrona) = tela(&painel_e_vidro());
        let (_, mut de_fundo) = tela(&painel_e_vidro());
        let i = sincrona
            .linhas_tela()
            .iter()
            .position(|l| l.nome == "Lateral")
            .unwrap();
        // A escolha de antes do cálculo: a Lateral sai do projeto.
        sincrona.marcar(i, false).unwrap();
        de_fundo.marcar(i, false).unwrap();
        assert!(!lateral_marcada(&de_fundo));

        sincrona.definir_unidade(3).unwrap();
        de_fundo.iniciar_unidade(3).expect("começar a troca");
        assert!(de_fundo.trabalhando());

        // Durante o cálculo, nenhuma mudança na importação entra, e a tela diz por quê.
        assert_eq!(
            de_fundo.marcar(i, true),
            Err(MENSAGEM_TRABALHANDO.to_owned())
        );
        assert_eq!(
            de_fundo.marcar_todas(true),
            Err(MENSAGEM_TRABALHANDO.to_owned())
        );
        assert_eq!(de_fundo.girar_veio(), Err(MENSAGEM_TRABALHANDO.to_owned()));
        assert_eq!(
            de_fundo.iniciar_decisao(0, false),
            Err(MENSAGEM_TRABALHANDO.to_owned())
        );
        assert_eq!(
            de_fundo.lotes(),
            Lotes::default(),
            "sem lote enquanto recalcula"
        );

        assert_eq!(esperar_trabalho(&mut de_fundo), Ok(()));
        assert!(!de_fundo.trabalhando());
        assert_eq!(de_fundo.indice_da_unidade(), Some(3));
        assert!(
            !lateral_marcada(&de_fundo),
            "a escolha de antes do cálculo se manteve"
        );
        assert_eq!(lateral_marcada(&de_fundo), lateral_marcada(&sincrona));
        assert_eq!(
            de_fundo.importacao().tamanho_total_texto(),
            sincrona.importacao().tamanho_total_texto()
        );
        // Depois do cálculo, a mesma mudança volta a ser aceita.
        assert!(de_fundo.marcar(i, true).is_ok());
    }

    const TETO: u64 = vista3d::limite_de_malha::TETO_TOTAL_TRIANGULOS;

    /// Um OBJ de 150.152 triângulos (uma malha plana de 274 × 274 quadrados): passa dos 150 mil do B12.
    fn obj_de_150_mil_triangulos() -> String {
        const K: usize = 274;
        let mut texto = "o Chapa\n".to_owned();
        for i in 0..=K {
            for j in 0..=K {
                texto += &format!("v {} {} 0\n", i * 3, j * 3);
            }
        }
        for i in 0..K {
            for j in 0..K {
                let a = i * (K + 1) + j + 1;
                let b = (i + 1) * (K + 1) + j + 1;
                let c = b + 1;
                let d = a + 1;
                texto += &format!("f {a} {b} {c}\nf {a} {c} {d}\n");
            }
        }
        texto
    }

    /// Limite da troca de unidade na tela do arquivo com o B12. Em debug a troca relê e reexamina
    /// tudo: o teste inteiro leva uns 11 s com a máquina livre, e no CI só a troca passou de 10 s. O
    /// limite existe só para o teste não ficar preso; não é promessa de velocidade.
    const LIMITE_DO_ARQUIVO_GRANDE: std::time::Duration = std::time::Duration::from_secs(180);

    /// A tela de um arquivo que tem o B12 (mais de 150 mil triângulos).
    fn tela_com_b12() -> (Sessao, TelaDeImportacao) {
        let mut sessao = Sessao::nova();
        let importacao = sessao
            .preparar_importacao(
                obj_de_150_mil_triangulos().as_bytes(),
                "grande.obj",
                &RecursosEmMemoria::novo(),
            )
            .expect("o OBJ de teste importa");
        (sessao, TelaDeImportacao::nova(importacao))
    }

    /// Uma previsão de 9,7 milhões de triângulos com `blocos` blocos e `pecas` peças fora.
    fn previsao_de(blocos: usize, pecas: usize) -> PrevisaoDoTeto {
        PrevisaoDoTeto {
            triangulos: 9_700_000,
            teto: TETO,
            blocos_fora: blocos,
            pecas_fora: pecas,
        }
    }

    /// A pergunta do B12 que a tela mostra.
    fn pergunta_b12(tela: &TelaDeImportacao) -> AchadoTela {
        tela.saude()
            .perguntas
            .into_iter()
            .find(|p| p.codigo == "B12")
            .expect("a tela pergunta o B12")
    }

    #[test]
    fn b12_com_previsao_troca_os_textos_e_os_botoes() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(previsao_de(0, 12));
        let p = pergunta_b12(&tela);
        assert_eq!(
            p.o_que_e,
            "Com este arquivo o projeto passa a ter 9,7 milhões de triângulos, e a vista mostra até 8 milhões de triângulos."
        );
        assert_eq!(
            p.o_que_acontece,
            "O que for mais pesado não aparece na vista (12 peças de blocos importados), mas continua no projeto. A foto final não sai enquanto o projeto passar do limite."
        );
        assert_eq!(
            p.o_que_fazer,
            "Simplifique o modelo logo depois de importar, ou importe assim mesmo."
        );
        assert_eq!(p.rotulo_aplicar, "Simplificar depois de importar");
        assert_eq!(p.rotulo_manter, "Importar assim mesmo");
        assert_eq!(p.resposta_decisao, 0);
    }

    #[test]
    fn textos_do_b12_com_partes_isoladas_desabilitam_e_dica_curta() {
        let b = textos_do_b12_com_previsao(&previsao_de(0, 12), true);
        assert!(b.aplicar_desabilitado);
        assert_eq!(b.dica_aplicar, "há partes isoladas");
        assert!(b.dica_aplicar.chars().count() <= 25);
        assert_eq!(
            b.o_que_fazer,
            "Este arquivo tem partes isoladas por segurança. Importe assim mesmo, confira as partes e depois simplifique em «Peso do projeto…»."
        );
        assert_eq!(b.rotulo_aplicar, "Simplificar depois de importar");
        assert_eq!(b.rotulo_manter, "Importar assim mesmo");
    }

    #[test]
    fn textos_do_b12_sem_partes_isoladas_liberam_o_botao() {
        let b = textos_do_b12_com_previsao(&previsao_de(0, 12), false);
        assert!(!b.aplicar_desabilitado);
        assert_eq!(b.dica_aplicar, "");
        assert_eq!(
            b.o_que_fazer,
            "Simplifique o modelo logo depois de importar, ou importe assim mesmo."
        );
    }

    #[test]
    fn b12_sem_previsao_fica_como_hoje() {
        let (_sessao, tela) = tela_com_b12();
        let p = pergunta_b12(&tela);
        assert_ne!(
            p.o_que_fazer,
            "Simplifique o modelo logo depois de importar, ou importe assim mesmo."
        );
        assert_eq!(p.rotulo_aplicar, "Ver versão mais leve");
        assert_eq!(p.rotulo_manter, "Manter assim");
        assert_eq!(p.resposta_decisao, 0);
        assert!(
            tela.avisos()
                .iter()
                .all(|a| !a.starts_with("Com este arquivo"))
        );
    }

    #[test]
    fn simplificar_depois_libera_a_importacao_e_marca_a_resposta_1() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(previsao_de(0, 12));
        let indice = pergunta_b12(&tela).indice_decisao as usize;
        tela.responder_excesso(indice, true)
            .expect("a resposta vale");
        assert!(tela.saude().pode_confirmar);
        assert_eq!(pergunta_b12(&tela).resposta_decisao, 1);
        assert!(tela.simplificar_depois());
    }

    #[test]
    fn importar_assim_mesmo_marca_2_e_zera_a_escolha() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(previsao_de(0, 12));
        let indice = pergunta_b12(&tela).indice_decisao as usize;
        tela.responder_excesso(indice, true)
            .expect("a resposta vale");
        tela.responder_excesso(indice, false)
            .expect("a resposta vale");
        assert_eq!(pergunta_b12(&tela).resposta_decisao, 2);
        assert!(!tela.simplificar_depois());
    }

    #[test]
    fn trocar_a_unidade_zera_simplificar_depois() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(previsao_de(0, 12));
        let indice = pergunta_b12(&tela).indice_decisao as usize;
        tela.responder_excesso(indice, true)
            .expect("a resposta vale");
        assert!(tela.simplificar_depois());
        let outra = usize::from(tela.indice_da_unidade() == Some(0));
        tela.iniciar_unidade(outra)
            .expect("a unidade começa a trocar");
        esperar_trabalho_ate(&mut tela, LIMITE_DO_ARQUIVO_GRANDE).expect("a unidade troca");
        assert!(!tela.simplificar_depois());
    }

    #[test]
    fn sem_b12_o_excesso_vira_um_cartao_no_comeco_das_perguntas() {
        let (_sessao, mut tela) = tela(&[("Caixa", 600.0, 400.0, 18.0)]);
        tela.previsao = Some(PrevisaoDoTeto {
            triangulos: 8_100_000,
            teto: TETO,
            blocos_fora: 0,
            pecas_fora: 1,
        });
        let saude = tela.saude();
        let cartao = saude.perguntas.first().expect("o cartão do excesso");
        assert_eq!(cartao.codigo, "");
        assert_eq!(cartao.gravidade, "atencao");
        assert!(!cartao.pede_confirmacao);
        assert_eq!(cartao.indice_decisao, -1);
        assert_eq!(
            cartao.o_que_e,
            "Com este arquivo o projeto passa a ter 8,1 milhões de triângulos, e a vista mostra até 8 milhões de triângulos."
        );
        assert_eq!(
            cartao.o_que_acontece,
            "O que for mais pesado não aparece na vista (1 peça de bloco importado), mas continua no projeto. A foto final não sai enquanto o projeto passar do limite."
        );
        assert_eq!(
            cartao.o_que_fazer,
            "Para aliviar, use «Peso do projeto…» → «Simplificar» no bloco mais pesado, antes ou depois de importar."
        );
        assert!(
            tela.avisos()
                .iter()
                .all(|a| !a.starts_with("Com este arquivo"))
        );
        tela.previsao = None;
        assert!(
            tela.saude()
                .perguntas
                .iter()
                .all(|p| !p.o_que_e.starts_with("Com este arquivo"))
        );
    }

    #[test]
    fn com_o_teto_exato_o_texto_diz_um_pouco_de_8_milhoes() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(PrevisaoDoTeto {
            triangulos: 8_000_001,
            teto: TETO,
            blocos_fora: 0,
            pecas_fora: 1,
        });
        assert_eq!(
            pergunta_b12(&tela).o_que_e,
            "Com este arquivo o projeto passa um pouco de 8 milhões de triângulos, o máximo que a vista mostra."
        );
    }

    #[test]
    fn so_chapas_fora_nao_tem_parenteses_no_que_acontece() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(previsao_de(0, 0));
        assert_eq!(
            pergunta_b12(&tela).o_que_acontece,
            "O que for mais pesado não aparece na vista, mas continua no projeto. A foto final não sai enquanto o projeto passar do limite."
        );
    }

    #[test]
    fn a_escolha_fica_com_a_mesma_unidade_e_cai_com_outra() {
        let (_sessao, mut tela) = tela_com_b12();
        tela.previsao = Some(previsao_de(0, 12));
        let indice = pergunta_b12(&tela).indice_decisao as usize;
        tela.responder_excesso(indice, true)
            .expect("a resposta vale");
        // A mesma unidade: o laudo fica, e a escolha também.
        let atual = tela
            .indice_da_unidade()
            .expect("a unidade é uma das oferecidas");
        tela.iniciar_unidade(atual)
            .expect("a unidade começa a trocar");
        esperar_trabalho_ate(&mut tela, LIMITE_DO_ARQUIVO_GRANDE).expect("a unidade vale");
        assert_eq!(pergunta_b12(&tela).resposta_decisao, 1);
        assert!(tela.simplificar_depois());
        // Outra unidade refaz o laudo: a pergunta volta pendente e a escolha cai.
        let outra = usize::from(atual == 0);
        tela.iniciar_unidade(outra)
            .expect("a unidade começa a trocar");
        esperar_trabalho_ate(&mut tela, LIMITE_DO_ARQUIVO_GRANDE).expect("a unidade vale");
        assert_eq!(pergunta_b12(&tela).resposta_decisao, 0);
        assert!(!tela.simplificar_depois());
    }

    #[test]
    fn atualizar_previsao_so_recalcula_quando_a_cena_ou_o_projeto_mudam() {
        let (mut sessao, mut tela) = tela(&[("Caixa", 600.0, 400.0, 18.0)]);
        tela.atualizar_previsao(&sessao);
        assert!(tela.previsao().is_none());
        // Nada mudou: um valor falso no campo fica como está.
        tela.previsao = Some(previsao_de(0, 1));
        tela.atualizar_previsao(&sessao);
        assert_eq!(tela.previsao(), Some(&previsao_de(0, 1)));
        // O projeto ganha um bloco entre as duas chamadas: a previsão é refeita e o valor falso sai.
        tela.confirmar(&mut sessao)
            .expect("a caixa entra no projeto");
        tela.atualizar_previsao(&sessao);
        assert_eq!(tela.previsao(), None);
        assert_eq!(
            tela.previsao_da_versao,
            Some((tela.versao_da_cena(), sessao.versao_do_projeto()))
        );
    }
}
