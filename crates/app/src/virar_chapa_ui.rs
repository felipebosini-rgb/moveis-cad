//! Virar chapa, o estado da janela (V3a, sentada B): o que a janela mostra e a escolha da pessoa, sem Slint.
//!
//! A janela lista as peças de um modelo livre (ou só as da escolha do modo de edição), deixa marcar as que viram
//! chapa, mostra o material e o giro do veio da peça escolhida, e confirma pela `Sessao::virar_chapa`. A regra de
//! conversão e as contas ficam no `editor`; aqui só se guarda a escolha e se monta o texto. A ligação com a tela
//! (Slint) entra na sentada C.

use std::time::Duration;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{Estado, Janela, LinhaVirarUi, VirarChapaUi};

use catalogo::CatalogoDaEmpresa;
use editor::chapa_livre::OrigemDaOpcao;
use editor::virar_chapa::{Conversao, DestinoDaConversao, MaterialDaLinha, texto_da_medida};
use editor::{Item, Modificadores, Sessao};
use modelo::{Id, Material, ObjetoLivre, Projeto, Veio};

/// A janela aberta e a escolha da pessoa. Só a `Sessao` grava: aqui nada toca o projeto sem `confirmar`.
#[derive(Default)]
pub struct EstadoDeVirarChapa {
    pub aberta: bool,
    /// A conversão em curso (as linhas da janela). `None` com a janela fechada.
    pub conversao: Option<Conversao>,
    /// O nome do desenho, para o título.
    pub nome: String,
    /// A linha escolhida (a que mostra o detalhe).
    pub selecionada: usize,
    /// Para onde vai a peça: "Móvel novo: {nome}" primeiro, depois os móveis livres do mesmo ambiente.
    pub destinos: Vec<(DestinoDaConversao, String)>,
    pub destino: usize,
    /// A frase do último erro, com a janela aberta.
    pub erro: String,
    /// O realce que a sessão recebeu por último (objeto e faces), para não o refazer a cada quadro. Sobrevive ao
    /// fechar, para o realce sair da 3D no quadro seguinte.
    realce_aplicado: Option<(Id<ObjetoLivre>, Vec<u32>)>,
    /// O material de cada linha quando a janela abriu (a sugestão). A lista de opções não repete essa escolha, porque
    /// a opção "Sugestão" já a representa.
    sugestoes: Vec<Option<Id<Material>>>,
}

/// Uma linha da lista, como a tela mostra.
#[derive(Debug, PartialEq, Eq)]
pub struct LinhaTela {
    pub nome: String,
    /// "600 × 400 × 18 mm"; vazio na peça travada.
    pub medida: String,
    /// Material e veio, separados por " · "; na peça travada, "Fica no desenho: " com o motivo.
    pub detalhe: String,
    pub marcada: bool,
    pub travada: bool,
    /// A chapa tem material a definir, perde pintura ou tem pinturas diferentes: a tela pinta o detalhe de âmbar.
    pub alerta: bool,
    pub selecionada: bool,
}

/// O que a tela mostra da linha escolhida (o bloco de material, giro e avisos).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Detalhe {
    pub material: String,
    pub pode_trocar: bool,
    pub pode_girar: bool,
    pub avisos: Vec<String>,
    /// O motivo de a peça ficar no desenho, inteiro; vazio nas outras. A tela o mostra quando a linha é travada.
    pub motivo: String,
    /// "Arredondar curvas" da linha escolhida: `None` sem caixa (peça sem arco), senão marcada ou não.
    pub arredondar: Option<bool>,
}

impl EstadoDeVirarChapa {
    /// Abre a janela para o modelo livre em edição, ou o único modelo livre selecionado. Se o modo de edição tem
    /// escolha, a conversão só pega a escolha; senão, o desenho inteiro. Erro da sessão vira o texto dela. Não grava.
    pub fn abrir(&mut self, sessao: &Sessao) -> Result<(), String> {
        let objeto = sessao
            .editando_livre()
            .or_else(|| modelo_livre_selecionado(sessao))
            .ok_or_else(|| "Selecione um modelo livre.".to_string())?;
        let escolha = sessao.escolhidos_livres();
        let alvos = (!escolha.is_empty()).then_some(escolha.as_slice());
        let conversao = sessao
            .preparar_virar_chapa(objeto, alvos)
            .map_err(|erro| frase_da_janela(&erro.to_string()))?;

        let nome = sessao
            .projeto()
            .modelos_livres()
            .obter(objeto)
            .map(|o| o.nome.clone())
            .unwrap_or_default();
        let mut destinos = vec![(DestinoDaConversao::MovelNovo, format!("Móvel novo: {nome}"))];
        for (id, nome_do_movel) in sessao.moveis_para_virar_chapa(objeto) {
            destinos.push((DestinoDaConversao::Movel(id), nome_do_movel));
        }
        let sugestoes = conversao
            .linhas()
            .iter()
            .map(|l| match l.chapa.as_ref().map(|c| &c.material) {
                Some(MaterialDaLinha::DoProjeto(id)) => Some(*id),
                _ => None,
            })
            .collect();
        let selecionada = conversao
            .linhas()
            .iter()
            .position(|l| l.marcada)
            .unwrap_or(0);

        let realce_aplicado = self.realce_aplicado.take();
        *self = Self {
            realce_aplicado,
            aberta: true,
            conversao: Some(conversao),
            nome,
            selecionada,
            destinos,
            destino: 0,
            erro: String::new(),
            sugestoes,
        };
        Ok(())
    }

    /// A nota do rodapé. Só diz que o desenho sai do projeto (as linhas-guia saem junto) quando a conversão não deixa
    /// nada para trás; senão, o que não virou chapa continua no desenho.
    pub fn nota(&self) -> &'static str {
        let sai = self
            .conversao
            .as_ref()
            .is_some_and(|c| !c.linhas().is_empty() && !c.sobra_no_desenho());
        if sai {
            "O desenho sai do projeto, com as linhas-guia. Desfazer traz tudo de volta."
        } else {
            "O que não virar chapa continua no desenho."
        }
    }

    /// Fecha a janela se o desenho em conversão não existe mais no projeto (projeto trocado, desenho apagado).
    pub fn fechar_se_o_objeto_saiu(&mut self, projeto: &Projeto) {
        let saiu = self
            .objeto()
            .is_some_and(|o| projeto.modelos_livres().obter(o).is_none());
        if self.aberta && saiu {
            self.fechar();
        }
    }

    /// Fecha a janela sem converter. Não grava nada.
    pub fn fechar(&mut self) {
        let realce_aplicado = self.realce_aplicado.take();
        *self = Self {
            realce_aplicado,
            ..Self::default()
        };
    }

    /// Se o comando "Virar chapa" pode abrir agora: o projeto não é só leitura, e (no modo) nada está no meio, ou
    /// (fora do modo) um modelo livre é o único item selecionado.
    pub fn pode_abrir(sessao: &Sessao) -> bool {
        if sessao.somente_leitura() {
            return false;
        }
        if sessao.editando_livre().is_some() {
            return sessao.pode_juntar_livres();
        }
        modelo_livre_selecionado(sessao).is_some()
    }

    /// As linhas da lista, na ordem da conversão. A escolha do modo já limitou essas linhas ao abrir.
    pub fn linhas(&self, projeto: &Projeto) -> Vec<LinhaTela> {
        let Some(conversao) = &self.conversao else {
            return Vec::new();
        };
        conversao
            .linhas()
            .iter()
            .enumerate()
            .map(|(i, linha)| {
                let (medida, detalhe, alerta) = match &linha.chapa {
                    Some(c) => {
                        let medida = format!(
                            "{} × {} × {} mm",
                            texto_da_medida(c.comprimento),
                            texto_da_medida(c.largura),
                            texto_da_medida(c.espessura)
                        );
                        let mut partes = vec![material_da_linha(projeto, &c.material)];
                        partes.push(match c.veio {
                            Veio::Comprimento => "veio no comprimento".to_string(),
                            Veio::Largura => "veio na largura".to_string(),
                            Veio::Indiferente => String::new(),
                        });
                        let detalhe = partes
                            .into_iter()
                            .filter(|p| !p.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let alerta = c.a_definir || c.perde_pintura || c.pinturas_diferentes;
                        (medida, detalhe, alerta)
                    }
                    None => (
                        String::new(),
                        format!(
                            "Fica no desenho: {}",
                            linha.motivo.clone().unwrap_or_default()
                        ),
                        false,
                    ),
                };
                LinhaTela {
                    nome: linha.nome.clone(),
                    medida,
                    detalhe,
                    marcada: linha.marcada,
                    travada: linha.chapa.is_none(),
                    alerta,
                    selecionada: i == self.selecionada,
                }
            })
            .collect()
    }

    /// O detalhe da linha escolhida. Peça travada não tem detalhe.
    pub fn detalhe(&self, projeto: &Projeto, catalogo: Option<&CatalogoDaEmpresa>) -> Detalhe {
        let Some(conversao) = &self.conversao else {
            return Detalhe::default();
        };
        let Some(linha) = conversao.linhas().get(self.selecionada) else {
            return Detalhe::default();
        };
        // Peça travada: sem material nem avisos, só o motivo (inteiro) para a tela mostrar.
        let Some(chapa) = linha.chapa.as_ref() else {
            return Detalhe {
                motivo: frase_da_janela(linha.motivo.as_deref().unwrap_or("")),
                ..Detalhe::default()
            };
        };
        let pode_trocar = self.opcoes(projeto, catalogo).len() >= 2;
        let mut avisos = Vec::new();
        if !chapa.usinagens.is_empty() {
            let n = chapa.usinagens.len();
            let recortes = if n == 1 {
                "1 recorte".to_string()
            } else {
                format!("{n} recortes")
            };
            avisos.push(format!(
                "Sai de um retângulo de {} × {} mm com {recortes}.",
                texto_da_medida(chapa.comprimento),
                texto_da_medida(chapa.largura)
            ));
        }
        // Com a caixa desmarcada, só o aviso dela: os lados do desenho já valem para todas as curvas.
        if linha.arredondar == Some(false) {
            avisos.push("As curvas saem com os lados do desenho.".to_string());
        } else if chapa.curva_em_lados_retos {
            avisos.push("Parte da curva sai com os lados do desenho.".to_string());
        }
        if chapa.a_definir {
            avisos.push(
                "Material a definir: o pedido de corte fica travado até você escolher.".to_string(),
            );
        }
        if chapa.pinturas_diferentes {
            avisos.push(
                "As duas faces grandes têm pinturas diferentes. Vale a de maior área.".to_string(),
            );
        }
        if chapa.perde_pintura {
            avisos.push("Parte da pintura desta peça se perde na chapa.".to_string());
        }
        // Provisória sem nenhuma opção além da sugestão: nem o projeto nem o catálogo têm chapa dessa espessura.
        if !pode_trocar && matches!(chapa.material, MaterialDaLinha::Provisorio { .. }) {
            avisos.push(format!(
                "Nenhuma chapa de {} mm no projeto nem no catálogo",
                texto_da_medida(chapa.espessura)
            ));
        }
        Detalhe {
            material: material_da_linha(projeto, &chapa.material),
            pode_trocar,
            pode_girar: !matches!(chapa.veio, Veio::Indiferente),
            avisos,
            motivo: String::new(),
            arredondar: linha.arredondar,
        }
    }

    /// Marca ou desmarca a linha `i` (peça travada não marca). Limpa o erro.
    pub fn marcar(&mut self, i: usize) {
        self.erro.clear();
        let Some(conversao) = self.conversao.as_mut() else {
            return;
        };
        let marcada = conversao.linhas().get(i).is_some_and(|l| l.marcada);
        conversao.marcar(i, !marcada);
    }

    /// Marca ou desmarca todas as linhas que servem. Limpa o erro.
    pub fn marcar_todas(&mut self, marcada: bool) {
        self.erro.clear();
        if let Some(conversao) = self.conversao.as_mut() {
            conversao.marcar_todas(marcada);
        }
    }

    /// Gira o veio da linha escolhida (só se ela tem veio). Limpa o erro.
    pub fn girar_veio(&mut self) {
        self.erro.clear();
        if let Some(conversao) = self.conversao.as_mut() {
            conversao.girar_veio(self.selecionada);
        }
    }

    /// Marca ou desmarca "Arredondar curvas" da linha escolhida. Sem caixa (peça sem arco), não faz nada. Limpa o erro.
    pub fn alternar_arredondar(&mut self) {
        self.erro.clear();
        let Some(conversao) = self.conversao.as_mut() else {
            return;
        };
        let atual = conversao
            .linhas()
            .get(self.selecionada)
            .and_then(|l| l.arredondar);
        if let Some(atual) = atual {
            conversao.arredondar(self.selecionada, !atual);
        }
    }

    /// Escolhe a linha `i` para o detalhe. Limpa o erro.
    pub fn selecionar(&mut self, i: usize) {
        self.erro.clear();
        if self
            .conversao
            .as_ref()
            .is_some_and(|c| i < c.linhas().len())
        {
            self.selecionada = i;
        }
    }

    /// Anda pelas opções de material da linha escolhida, com volta. `passo` é 1 ou -1. Limpa o erro.
    /// `projeto` e `catalogo` são precisos: as opções são os materiais do projeto e do catálogo que servem à linha.
    pub fn ciclar_material(
        &mut self,
        projeto: &Projeto,
        catalogo: Option<&CatalogoDaEmpresa>,
        passo: i32,
    ) {
        self.erro.clear();
        let opcoes = self.opcoes(projeto, catalogo);
        let atual = self.atual();
        let pos = opcoes.iter().position(|o| *o == atual).unwrap_or(0);
        let n = i64::try_from(opcoes.len()).unwrap_or(1).max(1);
        let novo =
            usize::try_from((i64::try_from(pos).unwrap_or(0) + i64::from(passo)).rem_euclid(n))
                .unwrap_or(0);
        if let Some(conversao) = self.conversao.as_mut() {
            // Material que não serve (o `trocar_material` devolve `false`) não muda nada: a janela segue como está.
            conversao.trocar_material(projeto, catalogo, self.selecionada, opcoes[novo].as_ref());
        }
    }

    /// Anda pelos destinos, com volta. Limpa o erro.
    pub fn ciclar_destino(&mut self, passo: i32) {
        self.erro.clear();
        let n = i64::try_from(self.destinos.len()).unwrap_or(1).max(1);
        let pos = i64::try_from(self.destino).unwrap_or(0);
        self.destino = usize::try_from((pos + i64::from(passo)).rem_euclid(n)).unwrap_or(0);
    }

    /// A frase do rodapé: "1 vira chapa", "2 viram chapa" ou "nenhuma vira chapa"; " · k ficam no desenho" e
    /// " · p com material a definir" só quando há.
    pub fn rodape(&self) -> String {
        let Some(conversao) = &self.conversao else {
            return String::new();
        };
        let n = conversao.marcadas();
        let k = conversao.que_ficam();
        let p = conversao.provisorias();
        let mut texto = match n {
            0 => "nenhuma vira chapa".to_string(),
            1 => "1 vira chapa".to_string(),
            _ => format!("{n} viram chapa"),
        };
        match k {
            0 => {}
            1 => texto.push_str(" · 1 fica no desenho"),
            _ => texto.push_str(&format!(" · {k} ficam no desenho")),
        }
        if p > 0 {
            texto.push_str(&format!(" · {p} com material a definir"));
        }
        match conversao.perdem_pintura() {
            0 => {}
            1 => texto.push_str(" · 1 perde pintura"),
            q => texto.push_str(&format!(" · {q} perdem pintura")),
        }
        texto
    }

    /// Converte sem catálogo (a sugestão e os materiais do projeto). Só os testes usam; a tela chama
    /// `confirmar_com_catalogo`. Uma linha do catálogo, sem o catálogo, devolve `Mudou` e nada grava.
    #[cfg(test)]
    pub fn confirmar(&mut self, sessao: &mut Sessao) -> bool {
        self.confirmar_com_catalogo(sessao, None)
    }

    /// Converte pela sessão. Certo: a janela fecha e devolve `true`. Erro: a janela fica aberta com a frase em `erro`.
    /// Os avisos do acervo (se houver) vão para a mensagem da sessão, a que a janela mostra no fim.
    pub fn confirmar_com_catalogo(
        &mut self,
        sessao: &mut Sessao,
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> bool {
        self.erro.clear();
        let Some(&(destino, _)) = self.destinos.get(self.destino) else {
            return false;
        };
        let Some(conversao) = &self.conversao else {
            return false;
        };
        match sessao.virar_chapa(conversao, destino, catalogo) {
            Ok(_) => {
                self.fechar();
                true
            }
            Err(erro) => {
                self.erro = frase_da_janela(&erro.to_string());
                false
            }
        }
    }

    /// As faces da linha escolhida, sem cópia (para comparar com o realce que a sessão já tem).
    pub fn faces_da_selecionada_ref(&self) -> &[u32] {
        self.conversao
            .as_ref()
            .and_then(|c| c.linhas().get(self.selecionada))
            .map_or(&[], |l| l.faces.as_slice())
    }

    /// O objeto do desenho em conversão, para o realce.
    pub fn objeto(&self) -> Option<Id<ObjetoLivre>> {
        self.conversao.as_ref().map(Conversao::objeto)
    }

    /// As opções de material da linha escolhida: "Sugestão" (`None`), depois os materiais do projeto e do catálogo que
    /// servem, sem repetir a sugestão.
    fn opcoes(
        &self,
        projeto: &Projeto,
        catalogo: Option<&CatalogoDaEmpresa>,
    ) -> Vec<Option<OrigemDaOpcao>> {
        let Some(conversao) = &self.conversao else {
            return vec![None];
        };
        let sugestao = self.sugestoes.get(self.selecionada).copied().flatten();
        let mut opcoes = vec![None];
        opcoes.extend(
            conversao
                .materiais_que_servem(projeto, catalogo, self.selecionada)
                .into_iter()
                .map(|(origem, _)| origem)
                .filter(|origem| match origem {
                    OrigemDaOpcao::Projeto(id) => Some(*id) != sugestao,
                    OrigemDaOpcao::Catalogo(_) => true,
                })
                .map(Some),
        );
        opcoes
    }

    /// A opção que a linha escolhida tem agora: `None` se é a sugestão (ou provisória).
    fn atual(&self) -> Option<OrigemDaOpcao> {
        let sugestao = self.sugestoes.get(self.selecionada).copied().flatten();
        let material = self
            .conversao
            .as_ref()
            .and_then(|c| c.linhas().get(self.selecionada))
            .and_then(|l| l.chapa.as_ref())
            .map(|c| &c.material);
        match material {
            Some(MaterialDaLinha::DoProjeto(id)) if Some(*id) != sugestao => {
                Some(OrigemDaOpcao::Projeto(*id))
            }
            Some(MaterialDaLinha::DoCatalogo { codigo, .. }) => {
                Some(OrigemDaOpcao::Catalogo(codigo.clone()))
            }
            _ => None,
        }
    }
}

/// A frase de erro como a janela e o rodapé a mostram: primeira letra maiúscula e ponto final. Frase vazia fica vazia.
fn frase_da_janela(texto: &str) -> String {
    let mut letras = texto.chars();
    let Some(primeira) = letras.next() else {
        return String::new();
    };
    let mut frase: String = primeira.to_uppercase().chain(letras).collect();
    if !frase.ends_with(['.', '!', '?']) {
        frase.push('.');
    }
    frase
}

/// O único item selecionado, se é um modelo livre.
fn modelo_livre_selecionado(sessao: &Sessao) -> Option<Id<ObjetoLivre>> {
    let mut itens = sessao.selecao().itens();
    match (itens.next(), itens.next()) {
        (Some(Item::ModeloLivre(id)), None) => Some(id),
        _ => None,
    }
}

/// O nome do material da linha: o do projeto, o do catálogo (com "do catálogo" ao lado, porque a cópia ainda não entrou
/// no projeto), ou o provisório. Material que não está no projeto sai vazio.
fn material_da_linha(projeto: &Projeto, material: &MaterialDaLinha) -> String {
    match material {
        MaterialDaLinha::DoProjeto(id) => projeto
            .obter(*id)
            .map(|m| m.nome.clone())
            .unwrap_or_default(),
        MaterialDaLinha::DoCatalogo { nome, .. } => format!("{nome} · do catálogo"),
        MaterialDaLinha::Provisorio { nome, .. } => nome.clone(),
    }
}

/// A vista 3D está à mostra: a aba grande ou a dividida com a Planta. Sem a 3D na tela, o comando não abre.
fn vista_3d_a_mostra(sessao: &Sessao) -> bool {
    sessao.abas().esta_visivel(editor::Aba::Vista3d)
}

/// Espelha o estado a cada quadro (chamada por `redesenhar`): o comando "Virar chapa" (menu e painel), o fechamento da
/// janela quando o desenho saiu do projeto, e o realce da linha escolhida. A lista só se refaz ao abrir ou fechar.
pub fn sincronizar(app: &Janela, e: &mut Estado) {
    let estava_aberta = e.virar_chapa.aberta;
    e.virar_chapa
        .fechar_se_o_objeto_saiu(e.projeto.sessao.projeto());
    sincronizar_realce(e);
    let ui = app.global::<VirarChapaUi>();
    // O comando só abre com a vista 3D à mostra: a conversão sai do desenho que a pessoa está vendo.
    let pode =
        EstadoDeVirarChapa::pode_abrir(&e.projeto.sessao) && vista_3d_a_mostra(&e.projeto.sessao);
    if ui.get_pode_abrir() != pode {
        ui.set_pode_abrir(pode);
    }
    if ui.get_aberta() != e.virar_chapa.aberta {
        espelhar(app, e);
    }
    fechar_e_focar(app, e, estava_aberta);
}

/// Devolve o foco à vista quando a janela acabou de fechar. Cancelar, Esc, Virar chapa e o fechamento de `sincronizar`
/// passam por aqui: a tela tomou o foco ao abrir e some com ele, senão Ctrl+Z e as letras não chegam à vista.
fn fechar_e_focar(app: &Janela, e: &Estado, estava_aberta: bool) {
    if estava_aberta && !e.virar_chapa.aberta {
        app.invoke_focar_vista();
    }
}

/// O realce que a janela quer agora: o objeto e as faces da linha escolhida, com a janela aberta e faces. Sem cópia.
fn desejado_do_realce(v: &EstadoDeVirarChapa) -> Option<(Id<ObjetoLivre>, &[u32])> {
    if !v.aberta {
        return None;
    }
    let faces = v.faces_da_selecionada_ref();
    v.objeto().filter(|_| !faces.is_empty()).map(|o| (o, faces))
}

/// O que fazer com o realce na 3D.
#[derive(Debug, PartialEq, Eq)]
enum AcaoDoRealce {
    Nada,
    Por,
    Tirar,
}

/// Decide o realce pelo último aplicado e pelo que a janela quer agora. Igual não refaz; janela fechada tira.
fn acao_do_realce(
    aplicado: Option<&(Id<ObjetoLivre>, Vec<u32>)>,
    desejado: Option<(Id<ObjetoLivre>, &[u32])>,
) -> AcaoDoRealce {
    match (aplicado, desejado) {
        (None, None) => AcaoDoRealce::Nada,
        (Some((o, f)), Some((od, fd))) if *o == od && f.as_slice() == fd => AcaoDoRealce::Nada,
        (_, Some(_)) => AcaoDoRealce::Por,
        (Some(_), None) => AcaoDoRealce::Tirar,
    }
}

/// O realce da conversão na 3D. Só chama a sessão quando o objeto ou as faces mudaram desde o último quadro; a lista
/// só é copiada nessa hora.
fn sincronizar_realce(e: &mut Estado) {
    let acao = acao_do_realce(
        e.virar_chapa.realce_aplicado.as_ref(),
        desejado_do_realce(&e.virar_chapa),
    );
    if acao == AcaoDoRealce::Nada {
        return;
    }
    let novo = desejado_do_realce(&e.virar_chapa).map(|(o, f)| (o, f.to_vec()));
    match &novo {
        Some((o, faces)) => e.projeto.sessao.realcar_conversao(*o, faces),
        None => e.projeto.sessao.tirar_realce_da_conversao(),
    }
    e.virar_chapa.realce_aplicado = novo;
}

/// Põe na janela o que o estado mostra: as linhas, o detalhe da escolhida, o destino, o rodapé e a nota.
pub fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<VirarChapaUi>();
    let v = &e.virar_chapa;
    ui.set_aberta(v.aberta);
    if !v.aberta {
        return;
    }
    let projeto = e.projeto.sessao.projeto();
    let linhas = v.linhas(projeto);
    let tem_linha = linhas.get(v.selecionada).is_some_and(|l| !l.travada);
    let det = v.detalhe(projeto, Some(e.catalogo.catalogo()));
    ui.set_nome(v.nome.as_str().into());
    ui.set_linhas(ModelRc::new(VecModel::from(
        linhas
            .into_iter()
            .map(|l| LinhaVirarUi {
                nome: l.nome.into(),
                medida: l.medida.into(),
                detalhe: l.detalhe.into(),
                marcada: l.marcada,
                travada: l.travada,
                alerta: l.alerta,
                selecionada: l.selecionada,
            })
            .collect::<Vec<_>>(),
    )));
    ui.set_indice_selecionada(i32::try_from(v.selecionada).unwrap_or(0));
    ui.set_tem_linha(tem_linha);
    ui.set_material(det.material.into());
    ui.set_pode_trocar(det.pode_trocar);
    ui.set_pode_girar(det.pode_girar);
    ui.set_tem_arredondar(det.arredondar.is_some());
    ui.set_arredondar(det.arredondar == Some(true));
    ui.set_motivo(det.motivo.as_str().into());
    ui.set_avisos(det.avisos.join("\n").into());
    ui.set_vai_para(
        v.destinos
            .get(v.destino)
            .map(|d| d.1.clone())
            .unwrap_or_default()
            .into(),
    );
    ui.set_vai_para_trocavel(v.destinos.len() >= 2);
    ui.set_rodape(v.rodape().into());
    ui.set_nota(v.nota().into());
    ui.set_erro(v.erro.as_str().into());
    let ha_marcada = v.conversao.as_ref().is_some_and(|c| c.marcadas() > 0);
    ui.set_pode_converter(ha_marcada);
}

/// Abre a janela na sessão do estado.
fn abrir_na_sessao(e: &mut Estado) {
    abrir_e_avisar(&mut e.virar_chapa, &mut e.projeto.sessao);
}

/// Abre a janela; a recusa (sem seleção, desenho sem peça) vai para a mensagem do rodapé da sessão.
fn abrir_e_avisar(v: &mut EstadoDeVirarChapa, sessao: &mut Sessao) {
    if let Err(msg) = v.abrir(sessao) {
        sessao.definir_mensagem(msg);
    }
}

/// Liga a janela e o comando: os callbacks de `VirarChapaUi`, e o gancho de teste `AXIORDOS_TESTE_VIRAR_CHAPA`.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<VirarChapaUi>();

    fn mudar(ctx: &Ctx, f: impl FnOnce(&mut Estado)) {
        ctx.com_estado_e_janela(|app, e| {
            let estava_aberta = e.virar_chapa.aberta;
            f(e);
            sincronizar_realce(e);
            espelhar(app, e);
            crate::redesenhar(app, e);
            fechar_e_focar(app, e, estava_aberta);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir(move || {
            ctx.com_estado_e_janela(|app, e| {
                abrir_na_sessao(e);
                sincronizar_realce(e);
                espelhar(app, e);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_marcar(move |i| mudar(&ctx, |e| e.virar_chapa.marcar(i.max(0) as usize)));
    }
    {
        let ctx = ctx.clone();
        ui.on_marcar_todas(move |marcada| mudar(&ctx, |e| e.virar_chapa.marcar_todas(marcada)));
    }
    {
        let ctx = ctx.clone();
        ui.on_selecionar(move |i| mudar(&ctx, |e| e.virar_chapa.selecionar(i.max(0) as usize)));
    }
    {
        let ctx = ctx.clone();
        ui.on_girar(move || mudar(&ctx, |e| e.virar_chapa.girar_veio()));
    }
    {
        let ctx = ctx.clone();
        ui.on_alternar_arredondar(move || mudar(&ctx, |e| e.virar_chapa.alternar_arredondar()));
    }
    {
        let ctx = ctx.clone();
        ui.on_ciclar_material(move |passo| {
            mudar(&ctx, |e| {
                e.virar_chapa.ciclar_material(
                    e.projeto.sessao.projeto(),
                    Some(e.catalogo.catalogo()),
                    passo,
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_ciclar_destino(move |passo| mudar(&ctx, |e| e.virar_chapa.ciclar_destino(passo)));
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || mudar(&ctx, |e| e.virar_chapa.fechar()));
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar(move || {
            mudar(&ctx, |e| {
                e.virar_chapa
                    .confirmar_com_catalogo(&mut e.projeto.sessao, Some(e.catalogo.catalogo()));
            });
        });
    }

    // Só em compilações de teste: `abrir` escolhe o primeiro modelo livre do projeto; `confirmar` também converte.
    if cfg!(debug_assertions)
        && let Some(modo) = std::env::var("AXIORDOS_TESTE_VIRAR_CHAPA")
            .ok()
            .filter(|m| !m.is_empty())
    {
        agendar_gancho(ctx.clone(), modo, Duration::from_millis(1500), 40);
    }
}

/// Roda o gancho quando não há abertura de projeto em curso; tenta de novo a cada 250 ms, até `tentativas` vezes.
fn agendar_gancho(ctx: Ctx, modo: String, atraso: Duration, tentativas: u32) {
    slint::Timer::single_shot(atraso, move || {
        let mut feito = false;
        ctx.com_estado_e_janela(|app, e| {
            if e.abertura_em_curso.is_none() {
                gancho_de_teste(app, e, &modo);
                feito = true;
            }
        });
        if !feito && tentativas > 0 {
            agendar_gancho(ctx, modo, Duration::from_millis(250), tentativas - 1);
        }
    });
}

/// O gancho de `AXIORDOS_TESTE_VIRAR_CHAPA`: entra no primeiro modelo livre, abre a janela e, com `confirmar`, converte.
fn gancho_de_teste(app: &Janela, e: &mut Estado, modo: &str) {
    let Some(objeto) = e
        .projeto
        .sessao
        .projeto()
        .modelos_livres()
        .iter()
        .map(|(id, _)| id)
        .next()
    else {
        return;
    };
    // Só seleciona: sem entrar no modo de edição.
    let Some(cid) = e
        .projeto
        .sessao
        .cena()
        .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto })
    else {
        return;
    };
    e.projeto.sessao.clicar(cid, Modificadores::default());
    abrir_na_sessao(e);
    if modo == "confirmar" {
        e.virar_chapa
            .confirmar_com_catalogo(&mut e.projeto.sessao, Some(e.catalogo.catalogo()));
    }
    sincronizar_realce(e);
    espelhar(app, e);
    crate::redesenhar(app, e);
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use editor::Modificadores;
    use fabricacao::{pecas_do_projeto, perfis_de_fabrica, verificar};
    use modelo::{Ambiente, Medida, Movel, Nivel, TipoMaterial, Transformacao};
    use modelo_livre::pintar::{Quais, Tinta, pintar};
    use modelo_livre::{DVec3, ModeloLivre, desenho, para_geometria, puxar};
    use vista3d::ReferenciaObjeto;

    pub(crate) fn chapa(nome: &str, codigo: &str, espessura_mm: f64, tem_veio: bool) -> Material {
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_mm(espessura_mm).expect("medida"),
                comprimento: Medida::de_mm(2750.0).expect("medida"),
                largura: Medida::de_mm(1850.0).expect("medida"),
                tem_veio,
                refilo: Medida::ZERO,
            },
            cor: Some([10, 20, 30]),
            textura: None,
            aparencia: None,
        }
    }

    pub(crate) fn projeto_com(materiais: Vec<Material>) -> (Projeto, Vec<Id<Material>>) {
        let mut p = Projeto::novo("Teste");
        let (ids, _) = p
            .transacao("materiais", |tx| {
                Ok(materiais
                    .into_iter()
                    .map(|mat| tx.inserir(mat))
                    .collect::<Vec<_>>())
            })
            .expect("materiais");
        (p, ids)
    }

    /// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
    fn pm(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z) / 1000.0
    }

    /// Uma caixa de 600 × 400 × 18 mm com o canto em (`x_mm`, 0, 0), puxada para cima (como `caixa_em` do editor).
    fn caixa_em(m: &mut ModeloLivre, x_mm: f64) {
        let cantos = [
            pm(x_mm, 0.0, 0.0),
            pm(x_mm + 600.0, 0.0, 0.0),
            pm(x_mm + 600.0, 400.0, 0.0),
            pm(x_mm, 400.0, 0.0),
        ];
        let f = desenho::desenhar_retangulo(m, None, cantos, None)
            .expect("retângulo")
            .faces[0];
        let s = if m.modelo().normal(f).z > 0.0 {
            0.018
        } else {
            -0.018
        };
        puxar::puxar(m, f, s, None).expect("puxa");
    }

    /// O desenho com uma caixa por posição de `xs` (em mm); pintado com `mat` se houver.
    pub(crate) fn desenho_com(xs: &[f64], mat: Option<Id<Material>>) -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        for &x in xs {
            caixa_em(&mut m, x);
        }
        if let Some(mat) = mat {
            let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
            pintar(
                &mut m,
                &faces,
                Some(&Tinta::do_projeto(mat, [10, 20, 30])),
                Quais::Todas,
                None,
            )
            .expect("pinta");
        }
        m
    }

    /// A sessão do projeto `p` com o desenho `m` numa sala de 850 mm. Com `movel_livre`, também um móvel livre
    /// (sem receita) na mesma sala. Devolve a sessão, o objeto e o móvel livre.
    pub(crate) fn sessao_do_desenho(
        mut p: Projeto,
        m: &ModeloLivre,
        movel_livre: bool,
    ) -> (Sessao, Id<ObjetoLivre>, Option<Id<Movel>>) {
        let geometria = para_geometria(m).expect("geometria");
        let ((objeto, movel), _) = p
            .transacao("desenho", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 850.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let sala = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                });
                let objeto = tx.inserir(ObjetoLivre {
                    ambiente: sala,
                    nome: "Caixa".into(),
                    posicao: Transformacao::identidade(),
                    geometria: geometria.clone(),
                    etiquetas: Vec::new(),
                });
                let movel = if movel_livre {
                    Some(tx.inserir_movel(Movel {
                        proximo_numero_peca: 1,
                        ambiente: sala,
                        nome: "Estante".into(),
                        posicao: Transformacao::identidade(),
                        receita: None,
                        ajustes: vec![],
                        encostado_em: None,
                        etiquetas: vec![],
                        numero: 0,
                        bancada: None,
                    }))
                } else {
                    None
                };
                Ok((objeto, movel))
            })
            .expect("desenho");
        (Sessao::com_projeto(p), objeto, movel)
    }

    /// Entra no modo de edição do objeto (sem escolha) e abre a janela sobre o desenho inteiro.
    pub(crate) fn abrir_no_modo(s: &mut Sessao, objeto: Id<ObjetoLivre>) -> EstadoDeVirarChapa {
        s.entrar_na_edicao_livre(objeto).expect("entra");
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(s).expect("abre");
        e
    }

    fn material_do(e: &EstadoDeVirarChapa, s: &Sessao) -> String {
        e.detalhe(s.projeto(), None).material
    }

    /// Escolhe a face de cima da caixa em x = 300 mm (a da esquerda, no desenho de duas caixas) com um clique no modo.
    fn escolher_topo_da_esquerda(s: &mut Sessao, objeto: Id<ObjetoLivre>) {
        s.definir_viewport(1000.0, 800.0);
        s.entrar_na_edicao_livre(objeto).expect("entra");
        s.enquadrar_selecao();
        let cid = s
            .cena()
            .id_de(ReferenciaObjeto::ModeloLivre { objeto })
            .expect("na cena");
        let topo = s.cena().objeto(cid).expect("objeto").caixa.max[2];
        let (w, h) = s.viewport();
        let m = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) =
            vista3d::projetar_com(&m, [300.0, 200.0, topo], w, h).expect("ponto visível");
        s.clicar_na_edicao_livre((x, y), Modificadores::default(), 1);
    }

    #[test]
    fn linha_da_caixa_tem_a_medida_exata() {
        let (p, ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0], Some(ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let e = abrir_no_modo(&mut s, objeto);
        let linhas = e.linhas(s.projeto());
        assert_eq!(linhas.len(), 1);
        assert_eq!(linhas[0].medida, "600 × 400 × 18 mm");
    }

    #[test]
    fn opcoes_sem_repetir_a_sugestao_e_sem_a_de_quinze() {
        let (p, ids) = projeto_com(vec![
            chapa("Branco 18", "BR18", 18.0, false),
            chapa("Carvalho 18", "CV18", 18.0, true),
            chapa("Branco 15", "BR15", 15.0, false),
        ]);
        // Pintada com a primeira: a sugestão é ela, e a lista é Sugestão + Carvalho (sem repetir, sem o de 15).
        let m = desenho_com(&[0.0], Some(ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert_eq!(material_do(&e, &s), "Branco 18", "a sugestão");
        assert!(e.detalhe(s.projeto(), None).pode_trocar);
        e.ciclar_material(s.projeto(), None, 1);
        assert_eq!(material_do(&e, &s), "Carvalho 18");
        e.ciclar_material(s.projeto(), None, 1);
        assert_eq!(
            material_do(&e, &s),
            "Branco 18",
            "dar a volta retorna ao começo"
        );
        e.ciclar_material(s.projeto(), None, -1);
        assert_eq!(material_do(&e, &s), "Carvalho 18", "-1 vai ao último");
    }

    #[test]
    fn material_escolhido_mostra_o_nome_e_tira_o_alerta_e_o_ciclo_da_a_volta() {
        let (p, _ids) = projeto_com(vec![
            chapa("Branco 18", "BR18", 18.0, false),
            chapa("Carvalho 18", "CV18", 18.0, true),
            chapa("Branco 15", "BR15", 15.0, false),
        ]);
        // Sem pintura: a sugestão é provisória e tem alerta. As opções são Sugestão, Branco 18 e Carvalho 18.
        let m = desenho_com(&[0.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        let sugestao = material_do(&e, &s);
        assert!(e.linhas(s.projeto())[0].alerta, "provisória tem alerta");
        e.ciclar_material(s.projeto(), None, 1);
        assert_eq!(material_do(&e, &s), "Branco 18");
        assert!(
            !e.linhas(s.projeto())[0].alerta,
            "com material escolhido, o alerta some"
        );
        e.ciclar_material(s.projeto(), None, 1);
        assert_eq!(material_do(&e, &s), "Carvalho 18");
        e.ciclar_material(s.projeto(), None, 1);
        assert_eq!(
            material_do(&e, &s),
            sugestao,
            "três passos dão a volta à sugestão"
        );
        assert!(e.linhas(s.projeto())[0].alerta);
    }

    #[test]
    fn girar_o_veio_troca_entre_comprimento_e_largura_e_volta() {
        let (p, ids) = projeto_com(vec![chapa("Carvalho 18", "CV18", 18.0, true)]);
        let m = desenho_com(&[0.0], Some(ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert!(
            e.detalhe(s.projeto(), None).pode_girar,
            "o material tem veio"
        );
        assert!(
            e.linhas(s.projeto())[0]
                .detalhe
                .contains("veio no comprimento")
        );
        e.girar_veio();
        assert!(e.linhas(s.projeto())[0].detalhe.contains("veio na largura"));
        e.girar_veio();
        assert!(
            e.linhas(s.projeto())[0]
                .detalhe
                .contains("veio no comprimento")
        );
    }

    #[test]
    fn duas_pecas_sem_escolha_dao_duas_linhas_e_o_rodape_conta_cada_uma() {
        let (p, _ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0, 1000.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert_eq!(
            e.linhas(s.projeto()).len(),
            2,
            "sem escolha, o desenho inteiro"
        );
        assert_eq!(e.rodape(), "2 viram chapa · 2 com material a definir");
        e.marcar(1);
        assert_eq!(
            e.rodape(),
            "1 vira chapa · 1 fica no desenho · 1 com material a definir"
        );
    }

    #[test]
    fn escolha_de_uma_face_de_uma_das_pecas_deixa_so_essa_linha() {
        let (p, _ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0, 1000.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        escolher_topo_da_esquerda(&mut s, objeto);
        assert_eq!(s.escolhidos_livres().len(), 1, "o clique escolheu uma face");
        let e = {
            let mut e = EstadoDeVirarChapa::default();
            e.abrir(&s).expect("abre");
            e
        };
        assert_eq!(e.linhas(s.projeto()).len(), 1, "a escolha limita as linhas");
    }

    #[test]
    fn destino_movel_livre_recebe_a_chapa_sem_nascer_movel_novo() {
        let (p, ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0], Some(ids[0]));
        let (mut s, objeto, movel) = sessao_do_desenho(p, &m, true);
        let movel = movel.expect("móvel livre");
        let moveis_antes = s.projeto().moveis().iter().count();
        let mut e = abrir_no_modo(&mut s, objeto);
        e.ciclar_destino(1);
        assert!(e.confirmar(&mut s), "confirma");
        assert_eq!(
            s.projeto().chapas_do_movel(movel).count(),
            1,
            "a chapa vai para o móvel livre"
        );
        assert_eq!(
            s.projeto().moveis().iter().count(),
            moveis_antes,
            "nenhum móvel novo nasce"
        );
    }

    #[test]
    fn convertida_com_provisorio_da_fb026_e_com_material_do_projeto_nao() {
        let perfil = perfis_de_fabrica().remove(0);

        // Provisória: a peça sai com material a definir, e a lista de corte trava com FB026.
        let (p, _ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert!(e.confirmar(&mut s), "confirma a provisória");
        let achados = verificar(
            s.projeto(),
            &perfil,
            &pecas_do_projeto(s.projeto(), &perfil),
        );
        assert!(
            achados.iter().any(|v| v.codigo == "FB026"),
            "provisório: FB026"
        );

        // Com o material do projeto: sem FB026, e a peça sai com 600 × 400 × 18.
        let (p, ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0], Some(ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert!(e.confirmar(&mut s), "confirma com o material do projeto");
        let pecas = pecas_do_projeto(s.projeto(), &perfil);
        let achados = verificar(s.projeto(), &perfil, &pecas);
        assert!(
            !achados.iter().any(|v| v.codigo == "FB026"),
            "com material: sem FB026"
        );
        assert_eq!(pecas.len(), 1);
        assert_eq!(
            pecas[0].comprimento_final,
            Medida::de_mm(600.0).expect("medida")
        );
        assert_eq!(
            pecas[0].largura_final,
            Medida::de_mm(400.0).expect("medida")
        );
        assert_eq!(pecas[0].espessura, Medida::de_mm(18.0).expect("medida"));
    }

    #[test]
    fn peca_que_nao_serve_fica_travada_sem_medida_e_com_o_motivo() {
        let (s, _id) = sessao_com_cubo(false);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        let linhas = e.linhas(s.projeto());
        assert_eq!(linhas.len(), 1);
        assert!(linhas[0].travada && !linhas[0].marcada && !linhas[0].alerta);
        assert_eq!(linhas[0].medida, "");
        assert!(
            linhas[0]
                .detalhe
                .starts_with("Fica no desenho: tem 600 mm de espessura"),
            "detalhe: {}",
            linhas[0].detalhe
        );
        assert_eq!(e.rodape(), "nenhuma vira chapa · 1 fica no desenho");
    }

    /// Uma sessão com um modelo livre inserido: um cubo de 600 mm de espessura, que a chapa padrão (3 a 40 mm) não
    /// serve. Sem `fina`, a peça fica travada no desenho com o motivo.
    fn sessao_com_cubo(fina: bool) -> (Sessao, Id<ObjetoLivre>) {
        let mut s = Sessao::nova();
        if fina {
            // Só no teste: o limite de espessura da empresa sobe até 1000 mm, e a peça de 600 mm vira provisória.
            let mut padrao = s.padrao_da_empresa().clone();
            padrao.limites.espessura_maxima_chapa = Medida::de_mm(1000.0).expect("medida");
            s.definir_padrao_da_empresa(padrao);
        }
        let id = s.inserir_modelo_livre().expect("inserir");
        (s, id)
    }

    #[test]
    fn sem_modelo_livre_selecionado_nao_abre_e_o_comando_nao_pode() {
        let s = Sessao::nova();
        assert!(!EstadoDeVirarChapa::pode_abrir(&s));
        let mut e = EstadoDeVirarChapa::default();
        assert_eq!(e.abrir(&s), Err("Selecione um modelo livre.".to_string()));
        assert!(!e.aberta);
    }

    #[test]
    fn cubo_selecionado_abre_com_uma_linha_marcada_e_aviso_de_material_a_definir() {
        let (s, _id) = sessao_com_cubo(true);
        assert!(
            EstadoDeVirarChapa::pode_abrir(&s),
            "o cubo é o único item selecionado"
        );
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        assert!(e.aberta);
        let linhas = e.linhas(s.projeto());
        assert_eq!(linhas.len(), 1, "um cubo, uma peça");
        assert!(
            linhas[0].marcada && linhas[0].selecionada && !linhas[0].travada,
            "linha: {:?}",
            linhas[0]
        );
        assert!(linhas[0].medida.contains(" × ") && linhas[0].medida.ends_with(" mm"));
        assert!(linhas[0].alerta, "sem pintura, a peça é provisória");
        assert_eq!(e.rodape(), "1 vira chapa · 1 com material a definir");
        let detalhe = e.detalhe(s.projeto(), None);
        assert!(
            detalhe
                .avisos
                .first()
                .is_some_and(|a| a.starts_with("Material a definir")),
            "aviso: {:?}",
            detalhe.avisos
        );
    }

    #[test]
    fn desmarcar_a_unica_linha_da_rodape_com_zero_e_confirmar_fica_aberta() {
        let (mut s, _id) = sessao_com_cubo(true);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        e.marcar(0);
        assert!(!e.linhas(s.projeto())[0].marcada);
        assert_eq!(e.rodape(), "nenhuma vira chapa · 1 fica no desenho");
        assert!(!e.confirmar(&mut s), "nada marcado: não converte");
        assert!(e.aberta, "erro mantém a janela aberta");
        assert!(!e.erro.is_empty());
    }

    #[test]
    fn confirmar_fecha_a_janela_e_desfazer_devolve_o_projeto() {
        let (mut s, id) = sessao_com_cubo(true);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        assert!(e.confirmar(&mut s), "a linha marcada converte");
        assert!(!e.aberta, "certo fecha");
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "o cubo saiu do projeto"
        );
        assert!(s.desfazer().is_some(), "a conversão tem passo de desfazer");
        assert!(
            s.projeto().modelos_livres().obter(id).is_some(),
            "o desfazer devolve o cubo"
        );
    }

    #[test]
    fn nota_diz_que_o_desenho_sai_so_com_tudo_marcado_e_desenho_inteiro() {
        let (s, _id) = sessao_com_cubo(true);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        assert_eq!(
            e.nota(),
            "O desenho sai do projeto, com as linhas-guia. Desfazer traz tudo de volta."
        );
        let mut e2 = EstadoDeVirarChapa::default();
        e2.abrir(&s).expect("abre");
        e2.marcar(0);
        assert_eq!(e2.nota(), "O que não virar chapa continua no desenho.");
    }

    #[test]
    fn vista_3d_a_mostra_so_quando_a_3d_esta_na_tela() {
        let (mut s, _id) = sessao_com_cubo(true);
        assert!(vista_3d_a_mostra(&s), "a 3D grande (a inicial) mostra a 3D");
        s.abas_mut().selecionar(editor::Aba::Planta);
        assert!(!vista_3d_a_mostra(&s), "a Planta grande não mostra a 3D");
        s.abas_mut().selecionar(editor::Aba::Prancha);
        assert!(!vista_3d_a_mostra(&s), "a Prancha não mostra a 3D");
        s.abas_mut().selecionar(editor::Aba::Vista3d);
        s.abas_mut().dividir();
        s.abas_mut().selecionar(editor::Aba::Planta);
        assert!(
            vista_3d_a_mostra(&s),
            "dividida com a Planta ativa, a 3D continua à mostra"
        );
    }

    #[test]
    fn nota_com_escolha_parcial_diz_que_o_resto_fica_mesmo_com_tudo_marcado() {
        let (p, _ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[0.0, 1000.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        escolher_topo_da_esquerda(&mut s, objeto);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre com a escolha");
        assert_eq!(e.linhas(s.projeto()).len(), 1, "a escolha pega uma peça");
        assert_eq!(e.nota(), "O que não virar chapa continua no desenho.");
    }

    #[test]
    fn decisao_do_realce_troca_igual_e_fecha() {
        let (mut s, a) = sessao_com_cubo(true);
        let b = s.inserir_modelo_livre().expect("segundo objeto");
        let f = vec![1u32, 2];
        let g = vec![3u32];
        let aplicado = Some((a, f.clone()));
        assert_eq!(acao_do_realce(None, None), AcaoDoRealce::Nada);
        assert_eq!(
            acao_do_realce(aplicado.as_ref(), Some((a, &f))),
            AcaoDoRealce::Nada
        );
        assert_eq!(
            acao_do_realce(aplicado.as_ref(), Some((a, &g))),
            AcaoDoRealce::Por,
            "troca de linha"
        );
        assert_eq!(
            acao_do_realce(aplicado.as_ref(), Some((b, &f))),
            AcaoDoRealce::Por,
            "troca de objeto"
        );
        assert_eq!(
            acao_do_realce(None, Some((a, &f))),
            AcaoDoRealce::Por,
            "primeiro realce"
        );
        assert_eq!(
            acao_do_realce(aplicado.as_ref(), None),
            AcaoDoRealce::Tirar,
            "fechar tira"
        );
    }

    #[test]
    fn peca_travada_nao_marca_nem_marcar_todas() {
        let (s, _id) = sessao_com_cubo(false);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        e.marcar(0);
        assert!(!e.linhas(s.projeto())[0].marcada, "peça travada não marca");
        e.marcar_todas(true);
        assert!(
            !e.linhas(s.projeto())[0].marcada,
            "marcar tudo também não marca a travada"
        );
    }

    #[test]
    fn recusa_ao_abrir_vai_para_a_mensagem_da_sessao_com_maiuscula_e_ponto() {
        let mut s = Sessao::nova();
        let mut v = EstadoDeVirarChapa::default();
        abrir_e_avisar(&mut v, &mut s);
        assert_eq!(s.mensagem(), "Selecione um modelo livre.");
        assert!(!v.aberta);
    }

    #[test]
    fn rodape_conta_as_pecas_que_perdem_pintura() {
        let (p, _) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        // Material pintado que não está no projeto: a pintura se perde na chapa.
        let (_, fantasma) = projeto_com(vec![chapa("Fantasma", "FA", 18.0, false)]);
        let sem_perda = desenho_com(&[0.0], None);
        let (mut s0, o0, _) = sessao_do_desenho(p.clone(), &sem_perda, false);
        let e0 = abrir_no_modo(&mut s0, o0);
        assert!(
            !e0.rodape().contains("perde pintura"),
            "rodapé: {}",
            e0.rodape()
        );

        let mut um = desenho_com(&[0.0], Some(fantasma[0]));
        caixa_em(&mut um, 1000.0);
        let (mut s1, o1, _) = sessao_do_desenho(p.clone(), &um, false);
        let e1 = abrir_no_modo(&mut s1, o1);
        assert!(
            e1.rodape().ends_with(" · 1 perde pintura"),
            "rodapé: {}",
            e1.rodape()
        );

        let dois = desenho_com(&[0.0, 1000.0], Some(fantasma[0]));
        let (mut s2, o2, _) = sessao_do_desenho(p, &dois, false);
        let e2 = abrir_no_modo(&mut s2, o2);
        assert!(
            e2.rodape().ends_with(" · 2 perdem pintura"),
            "rodapé: {}",
            e2.rodape()
        );
    }

    #[test]
    fn pode_abrir_falso_so_leitura_com_operacao_no_meio_e_com_dois_itens() {
        let (mut s, id) = sessao_com_cubo(true);
        assert!(
            EstadoDeVirarChapa::pode_abrir(&s),
            "precondição: um cubo sozinho pode"
        );
        s.definir_somente_leitura(true);
        assert!(!EstadoDeVirarChapa::pode_abrir(&s), "só leitura não abre");
        s.definir_somente_leitura(false);

        let outro = s.inserir_modelo_livre().expect("segundo objeto");
        let cid_a = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
            .expect("na cena");
        let cid_b = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: outro })
            .expect("na cena");
        s.clicar(cid_a, Modificadores::default());
        s.clicar(
            cid_b,
            Modificadores {
                shift: true,
                ..Modificadores::default()
            },
        );
        assert_eq!(s.selecao().itens().count(), 2, "precondição: dois itens");
        assert!(!EstadoDeVirarChapa::pode_abrir(&s), "dois itens não abrem");
    }

    #[test]
    fn pode_abrir_no_modo_so_sem_operacao_no_meio() {
        let (mut s, id) = sessao_com_cubo(true);
        s.definir_viewport(1000.0, 800.0);
        s.entrar_na_edicao_livre(id).expect("entra");
        s.enquadrar_selecao();
        assert!(
            EstadoDeVirarChapa::pode_abrir(&s),
            "no modo, sem operação, pode"
        );
        // Uma linha começada (primeiro clique no topo) é operação no meio: não pode abrir.
        s.definir_ferramenta(editor::Ferramenta::Linha);
        let cid = s
            .cena()
            .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
            .expect("na cena");
        let caixa = s.cena().objeto(cid).expect("objeto").caixa;
        let centro = [
            (caixa.min[0] + caixa.max[0]) / 2.0,
            (caixa.min[1] + caixa.max[1]) / 2.0,
            caixa.max[2],
        ];
        let (w, h) = s.viewport();
        let m = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) = vista3d::projetar_com(&m, centro, w, h).expect("ponto visível");
        s.fita_mover(x, y);
        s.clicar_em(cid, x, y, Modificadores::default());
        assert!(!s.pode_juntar_livres(), "precondição: a linha está no meio");
        assert!(
            !EstadoDeVirarChapa::pode_abrir(&s),
            "com operação no meio não abre"
        );
    }

    #[test]
    fn frase_da_janela_pede_maiuscula_e_ponto() {
        assert_eq!(
            frase_da_janela("o modelo livre não abre"),
            "O modelo livre não abre."
        );
        assert_eq!(
            frase_da_janela("o projeto está aberto só para leitura"),
            "O projeto está aberto só para leitura."
        );
        assert_eq!(frase_da_janela("Nada foi alterado."), "Nada foi alterado.");
        assert_eq!(frase_da_janela(""), "");
    }

    #[test]
    fn projeto_trocado_ou_objeto_apagado_fecha_a_janela() {
        let (mut s, id) = sessao_com_cubo(true);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        e.fechar_se_o_objeto_saiu(s.projeto());
        assert!(e.aberta, "o desenho ainda existe");
        s.apagar_modelo_livre(id).expect("apaga");
        e.fechar_se_o_objeto_saiu(s.projeto());
        assert!(!e.aberta, "o desenho saiu do projeto: a janela fecha");
    }

    #[test]
    fn abrir_sem_peca_da_erro_com_texto_e_a_janela_fica_fechada() {
        let (p, _ids) = projeto_com(vec![chapa("Branco 18", "BR18", 18.0, false)]);
        let m = desenho_com(&[], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        s.entrar_na_edicao_livre(objeto).expect("entra");
        let mut e = EstadoDeVirarChapa::default();
        let erro = e.abrir(&s).expect_err("sem peça não abre");
        assert!(!erro.is_empty(), "a recusa tem texto para o rodapé");
        assert!(!e.aberta, "a janela fica fechada");
    }

    #[test]
    fn botoes_do_painel_e_o_item_do_menu_chamam_virar_chapa_abrir() {
        // Lê só os arquivos de interface: o texto deste teste não entra na conta.
        let decoracao = include_str!("../ui/decoracao.slint");
        let principal = include_str!("../ui/principal.slint");
        assert_eq!(
            decoracao.matches("VirarChapaUi.abrir()").count(),
            2,
            "dois botões no painel (fora do modo e no modo de edição)"
        );
        assert_eq!(
            principal.matches("VirarChapaUi.abrir()").count(),
            1,
            "o item do menu Móveis"
        );
        assert!(principal.contains("habilitado: VirarChapaUi.pode-abrir"));
    }

    #[test]
    fn sem_outro_material_que_sirva_o_ciclo_fica_na_sugestao() {
        let (s, _id) = sessao_com_cubo(true);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        assert!(
            !e.detalhe(s.projeto(), None).pode_trocar,
            "só a sugestão: nada a trocar"
        );
        e.ciclar_material(s.projeto(), None, 1);
        e.ciclar_material(s.projeto(), None, -1);
        assert!(!e.detalhe(s.projeto(), None).pode_trocar);
    }

    /// Peça travada escolhida: o detalhe traz o motivo inteiro, sem material nem avisos.
    #[test]
    fn peca_travada_escolhida_traz_o_motivo_inteiro_no_detalhe() {
        let (s, _id) = sessao_com_cubo(false);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        let linhas = e.linhas(s.projeto());
        let det = e.detalhe(s.projeto(), None);
        assert!(
            det.motivo.starts_with("Tem 600 mm de espessura") && det.motivo.ends_with('.'),
            "motivo: {}",
            det.motivo
        );
        // A linha da lista segue com o motivo como o núcleo o devolve; só o bloco de baixo ganha a maiúscula e o ponto.
        let bruto = e
            .conversao
            .as_ref()
            .and_then(|c| c.linhas().first().and_then(|l| l.motivo.clone()))
            .expect("motivo da peça travada");
        assert_eq!(linhas[0].detalhe, format!("Fica no desenho: {bruto}"));
        assert_eq!(det.material, "");
        assert!(det.avisos.is_empty());
    }

    /// Um catálogo só com estas chapas (o resto vazio).
    fn catalogo_com(materiais: Vec<Material>) -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais,
            ..CatalogoDaEmpresa::default()
        }
    }

    /// O material que a linha escolhida mostra, com este catálogo.
    fn material_com(e: &EstadoDeVirarChapa, s: &Sessao, cat: &CatalogoDaEmpresa) -> String {
        e.detalhe(s.projeto(), Some(cat)).material
    }

    #[test]
    fn projeto_vazio_oferece_so_a_chapa_do_catalogo_da_mesma_espessura() {
        let (p, _) = projeto_com(vec![]);
        let cat = catalogo_com(vec![
            chapa("Cinza 18", "CZ18", 18.0, false),
            chapa("Preto 25", "PT25", 25.0, false),
        ]);
        // Sem pintura, a sugestão é provisória. Só o Cinza 18 serve à peça de 18 mm; o Preto 25 nunca aparece.
        let m = desenho_com(&[0.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        let sugestao = material_com(&e, &s, &cat);
        assert!(
            e.detalhe(s.projeto(), Some(&cat)).pode_trocar,
            "o Cinza 18 do catálogo serve"
        );
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        assert_eq!(material_com(&e, &s, &cat), "Cinza 18 · do catálogo");
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        assert_eq!(
            material_com(&e, &s, &cat),
            sugestao,
            "dois passos dão a volta à sugestão"
        );
    }

    #[test]
    fn escolher_do_catalogo_e_virar_grava_a_copia_num_passo_so() {
        let (p, _) = projeto_com(vec![]);
        let cat = catalogo_com(vec![chapa("Cinza 18", "CZ18", 18.0, false)]);
        let m = desenho_com(&[0.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        assert!(
            e.confirmar_com_catalogo(&mut s, Some(&cat)),
            "a linha escolhida converte"
        );
        assert!(
            s.projeto().modelos_livres().obter(objeto).is_none(),
            "o desenho saiu do projeto"
        );
        let copia = s
            .projeto()
            .materiais()
            .iter()
            .find(|(_, mat)| mat.codigo == "CZ18")
            .map(|(_, mat)| mat.nome.clone());
        assert_eq!(
            copia.as_deref(),
            Some("Cinza 18"),
            "a cópia entrou no projeto"
        );
        // Um passo só: o desfazer devolve o desenho e tira a cópia junto.
        assert!(s.desfazer().is_some(), "a conversão tem passo de desfazer");
        assert!(
            s.projeto().modelos_livres().obter(objeto).is_some(),
            "o desfazer devolve o desenho"
        );
        assert!(
            s.projeto()
                .materiais()
                .iter()
                .all(|(_, mat)| mat.codigo != "CZ18"),
            "o desfazer tira a cópia"
        );
    }

    #[test]
    fn projeto_e_catalogo_seguem_a_ordem_e_a_volta_pela_sugestao() {
        let (p, ids) = projeto_com(vec![
            chapa("Branco 18", "BR18", 18.0, false),
            chapa("Carvalho 18", "CV18", 18.0, true),
        ]);
        let cat = catalogo_com(vec![
            chapa("Cinza 18", "CZ18", 18.0, false),
            chapa("Preto 25", "PT25", 25.0, false),
        ]);
        // Pintada com o Branco 18: a sugestão é ele. As opções são Carvalho 18 (projeto) e Cinza 18 (catálogo).
        let m = desenho_com(&[0.0], Some(ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert_eq!(material_com(&e, &s, &cat), "Branco 18", "a sugestão");
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        assert_eq!(
            material_com(&e, &s, &cat),
            "Carvalho 18",
            "o do projeto vem antes"
        );
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        assert_eq!(material_com(&e, &s, &cat), "Cinza 18 · do catálogo");
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        assert_eq!(
            material_com(&e, &s, &cat),
            "Branco 18",
            "a volta retorna à sugestão"
        );
        e.ciclar_material(s.projeto(), Some(&cat), -1);
        assert_eq!(
            material_com(&e, &s, &cat),
            "Cinza 18 · do catálogo",
            "-1 vai ao último"
        );
    }

    #[test]
    fn sem_chapa_da_espessura_no_projeto_nem_no_catalogo_a_janela_diz_isso() {
        let (p, _) = projeto_com(vec![]);
        let so_25 = catalogo_com(vec![chapa("Preto 25", "PT25", 25.0, false)]);
        let m = desenho_com(&[0.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let e = abrir_no_modo(&mut s, objeto);
        let frase = "Nenhuma chapa de 18 mm no projeto nem no catálogo";
        let det = e.detalhe(s.projeto(), Some(&so_25));
        assert!(!det.pode_trocar, "nenhuma opção além da sugestão");
        assert!(det.avisos.iter().any(|a| a == frase), "{:?}", det.avisos);
        let sem_catalogo = e.detalhe(s.projeto(), None);
        assert!(
            sem_catalogo.avisos.iter().any(|a| a == frase),
            "{:?}",
            sem_catalogo.avisos
        );
        let com_18 = catalogo_com(vec![chapa("Cinza 18", "CZ18", 18.0, false)]);
        let det = e.detalhe(s.projeto(), Some(&com_18));
        assert!(det.pode_trocar, "o Cinza 18 serve");
        assert!(!det.avisos.iter().any(|a| a == frase), "{:?}", det.avisos);
    }

    #[test]
    fn catalogo_que_mudou_desde_a_janela_recusa_e_nao_grava() {
        let (p, _) = projeto_com(vec![]);
        let cat = catalogo_com(vec![chapa("Cinza 18", "CZ18", 18.0, false)]);
        let m = desenho_com(&[0.0], None);
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        e.ciclar_material(s.projeto(), Some(&cat), 1);
        // O código sumiu do catálogo depois de a janela abrir: a virada recusa e nada muda.
        let vazio = catalogo_com(vec![]);
        assert!(!e.confirmar_com_catalogo(&mut s, Some(&vazio)), "recusa");
        assert!(e.aberta, "a janela segue aberta");
        assert!(!e.erro.is_empty(), "com a frase do erro");
        assert!(
            s.projeto().modelos_livres().obter(objeto).is_some(),
            "o desenho segue no projeto"
        );
        assert!(
            s.projeto()
                .materiais()
                .iter()
                .all(|(_, mat)| mat.codigo != "CZ18"),
            "nenhuma cópia entrou"
        );
    }

    use modelo::ObjetoLivre;

    /// Um disco de `raio_mm` com `lados` lados no plano z = 0, centro na origem, puxado 18 mm para cima.
    fn disco_de_lados(raio_mm: f64, lados: usize) -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        let d = desenho::desenhar_circulo(
            &mut m,
            None,
            pm(0.0, 0.0, 0.0),
            DVec3::Z,
            DVec3::X,
            raio_mm / 1000.0,
            lados,
            None,
        )
        .expect("círculo");
        puxa_18_para_cima(&mut m, d.faces[0]);
        m
    }

    /// Puxa a face `f` 18 mm no sentido de Z positivo (para cima).
    fn puxa_18_para_cima(m: &mut ModeloLivre, f: u32) {
        let s = if m.modelo().normal(f).z > 0.0 {
            0.018
        } else {
            -0.018
        };
        puxar::puxar(m, f, s, None).expect("puxa");
    }

    /// A elipse de 48 lados, 800 × 500 mm, puxada 18 mm (a de `modelo_livre/tests/placa.rs`).
    fn elipse_de_48_lados() -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        let pts: Vec<(f64, f64)> = (0..48)
            .map(|k| {
                let a = (360.0 * k as f64 / 48.0).to_radians();
                (400.0 + 400.0 * a.cos(), 250.0 + 250.0 * a.sin())
            })
            .collect();
        for (i, &(ax, ay)) in pts.iter().enumerate() {
            let (bx, by) = pts[(i + 1) % pts.len()];
            desenho::desenhar_linha(&mut m, None, pm(ax, ay, 0.0), pm(bx, by, 0.0), None)
                .expect("linha do contorno");
        }
        let f = m
            .modelo()
            .faces
            .keys()
            .copied()
            .max_by(|a, b| m.modelo().normal(*a).z.total_cmp(&m.modelo().normal(*b).z))
            .expect("uma face");
        puxa_18_para_cima(&mut m, f);
        m
    }

    /// A chapa da linha 0 da conversão aberta.
    fn chapa_da_linha_0(e: &EstadoDeVirarChapa) -> editor::virar_chapa::ChapaSugerida {
        e.conversao.as_ref().expect("conversão").linhas()[0]
            .chapa
            .clone()
            .expect("a linha tem chapa")
    }

    #[test]
    fn disco_mostra_a_caixa_marcada_e_o_retangulo_nao_mostra() {
        let (e, s) = janela_com(&disco_de_lados(400.0, 24));
        assert_eq!(e.detalhe(s.projeto(), None).arredondar, Some(true));
        let (e, s) = janela_com(&peca_retangular());
        assert_eq!(e.detalhe(s.projeto(), None).arredondar, None);
    }

    #[test]
    fn desmarcar_vira_a_facetada_com_o_aviso_e_marcar_volta_igual() {
        let (mut e, s) = janela_com(&disco_de_lados(400.0, 24));
        let inicial = chapa_da_linha_0(&e);
        assert_eq!(e.linhas(s.projeto())[0].medida, "800 × 800 × 18 mm");
        e.alternar_arredondar();
        let det = e.detalhe(s.projeto(), None);
        assert_eq!(det.arredondar, Some(false));
        assert!(
            det.avisos
                .iter()
                .any(|a| a == "As curvas saem com os lados do desenho.")
        );
        // A facetada também mede 800 × 800: a diferença está nos recortes, não na medida.
        assert_eq!(e.linhas(s.projeto())[0].medida, "800 × 800 × 18 mm");
        assert_ne!(chapa_da_linha_0(&e).usinagens, inicial.usinagens);
        assert_eq!(e.selecionada, 0, "a linha escolhida fica");
        e.alternar_arredondar();
        let det = e.detalhe(s.projeto(), None);
        assert_eq!(det.arredondar, Some(true));
        assert!(!det.avisos.iter().any(|a| a.starts_with("As curvas saem")));
        assert_eq!(chapa_da_linha_0(&e), inicial, "marcar de novo volta igual");
    }

    #[test]
    fn elipse_mostra_o_aviso_de_curva_em_lados_retos_e_sem_caixa() {
        let (mut e, s) = janela_com(&elipse_de_48_lados());
        let det = e.detalhe(s.projeto(), None);
        assert_eq!(det.arredondar, None, "sem versão arredondada, sem caixa");
        assert!(
            det.avisos
                .iter()
                .any(|a| a == "Parte da curva sai com os lados do desenho.")
        );
        let antes = chapa_da_linha_0(&e);
        e.alternar_arredondar();
        assert_eq!(chapa_da_linha_0(&e), antes, "sem caixa, nada muda");
    }

    /// Peça com arco e elipse: a metade de cima é um círculo de raio 400 mm (24 lados) e a de baixo é uma elipse de
    /// 400 × 250 mm (48 lados), as duas centradas em (0, 0). Tem versão arredondada (o arco) e curva em lados retos.
    fn arco_e_elipse() -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        let mut pts: Vec<(f64, f64)> = (0..=12)
            .map(|k| {
                let a = (15.0 * k as f64).to_radians();
                (400.0 * a.cos(), 400.0 * a.sin())
            })
            .collect();
        pts.extend((1..24).map(|k| {
            let a = (180.0 + 7.5 * k as f64).to_radians();
            (400.0 * a.cos(), 250.0 * a.sin())
        }));
        for (i, &(ax, ay)) in pts.iter().enumerate() {
            let (bx, by) = pts[(i + 1) % pts.len()];
            desenho::desenhar_linha(&mut m, None, pm(ax, ay, 0.0), pm(bx, by, 0.0), None)
                .expect("linha do contorno");
        }
        let f = m
            .modelo()
            .faces
            .keys()
            .copied()
            .max_by(|a, b| m.modelo().normal(*a).z.total_cmp(&m.modelo().normal(*b).z))
            .expect("uma face");
        puxa_18_para_cima(&mut m, f);
        m
    }

    #[test]
    fn arco_e_elipse_marcada_mostra_o_aviso_e_desmarcada_so_o_da_caixa() {
        let (mut e, s) = janela_com(&arco_e_elipse());
        let det = e.detalhe(s.projeto(), None);
        assert_eq!(det.arredondar, Some(true), "o arco tem versão arredondada");
        assert!(
            det.avisos
                .iter()
                .any(|a| a == "Parte da curva sai com os lados do desenho."),
            "marcada, com a elipse: {:?}",
            det.avisos
        );
        e.alternar_arredondar();
        let det = e.detalhe(s.projeto(), None);
        assert_eq!(det.arredondar, Some(false));
        assert!(
            det.avisos
                .iter()
                .any(|a| a == "As curvas saem com os lados do desenho."),
            "desmarcada: o aviso da caixa: {:?}",
            det.avisos
        );
        assert!(
            !det.avisos.iter().any(|a| a.starts_with("Parte da curva")),
            "desmarcada, só o aviso da caixa: {:?}",
            det.avisos
        );
    }

    #[test]
    fn converter_com_a_caixa_desmarcada_grava_24_lados() {
        let (mut e, mut s) = janela_com(&disco_de_lados(400.0, 24));
        e.alternar_arredondar();
        let conv = e.conversao.as_ref().expect("conversão");
        let r = s
            .virar_chapa(conv, DestinoDaConversao::MovelNovo, None)
            .expect("converte");
        let gravada = s
            .projeto()
            .chapas()
            .obter(r.chapas[0])
            .expect("chapa gravada");
        assert_eq!(gravada.usinagens.len(), 4, "um recorte por canto");
        for u in &gravada.usinagens {
            match u {
                // O canto mais 7 vértices do lado de cada arco de 90 graus: 24 lados no disco inteiro.
                modelo::Usinagem::Recorte { contorno, .. } => {
                    assert_eq!(contorno.len(), 8, "canto mais 7 vértices");
                }
                outra => panic!("só recorte: {outra:?}"),
            }
        }
    }

    /// A peça retangular de 600 × 400 × 18, sem recorte (o contraponto de `peca_em_l_com_furo`).
    fn peca_retangular() -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        let cantos = [
            pm(0.0, 0.0, 0.0),
            pm(600.0, 0.0, 0.0),
            pm(600.0, 400.0, 0.0),
            pm(0.0, 400.0, 0.0),
        ];
        let base = desenho::desenhar_retangulo(&mut m, None, cantos, None)
            .expect("retângulo")
            .faces[0];
        puxar::puxar(&mut m, base, 0.018, None).expect("puxa");
        m
    }

    /// Um modelo livre em L (600 × 400 × 18, entalhe de 200 × 150 no canto), com um furo de 100 × 100 se `furo`.
    fn peca_em_l_com_furo(furo: bool) -> ModeloLivre {
        let mut m = ModeloLivre::novo();
        let pontos = [
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 250.0),
            (400.0, 250.0),
            (400.0, 400.0),
            (0.0, 400.0),
        ];
        for (i, &(ax, ay)) in pontos.iter().enumerate() {
            let (bx, by) = pontos[(i + 1) % pontos.len()];
            desenho::desenhar_linha(&mut m, None, pm(ax, ay, 0.0), pm(bx, by, 0.0), None)
                .expect("linha do contorno");
        }
        let base = {
            let md = m.modelo();
            md.faces
                .keys()
                .copied()
                .max_by(|a, b| md.normal(*a).z.total_cmp(&md.normal(*b).z))
                .expect("uma face")
        };
        puxar::puxar(&mut m, base, 0.018, None).expect("puxa");
        if furo {
            let cantos = [
                pm(50.0, 50.0, 18.0),
                pm(150.0, 50.0, 18.0),
                pm(150.0, 150.0, 18.0),
                pm(50.0, 150.0, 18.0),
            ];
            let f = desenho::desenhar_retangulo(&mut m, None, cantos, None)
                .expect("furo")
                .faces[0];
            puxar::puxar(&mut m, f, -0.018, None).expect("furo para dentro");
        }
        m
    }

    /// A janela com a conversão da peça `m` e a linha 0 escolhida. O teste não passa pelo modo de seleção
    /// (a seleção de modelo livre não tem entrada pública fora da janela), por isso monta a conversão direto.
    fn janela_com(m: &ModeloLivre) -> (EstadoDeVirarChapa, Sessao) {
        let mut p = Projeto::novo("Teste");
        let geometria = para_geometria(m).expect("geometria");
        let (id, _) = p
            .transacao("objeto", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                Ok(tx.inserir(ObjetoLivre {
                    ambiente,
                    nome: "Peça".into(),
                    posicao: Transformacao::identidade(),
                    geometria: geometria.clone(),
                    etiquetas: Vec::new(),
                }))
            })
            .expect("objeto");
        let s = Sessao::com_projeto(p);
        let conversao = s.preparar_virar_chapa(id, None).expect("prepara");
        let e = EstadoDeVirarChapa {
            aberta: true,
            conversao: Some(conversao),
            ..Default::default()
        };
        (e, s)
    }

    fn tem_aviso_de_recorte(avisos: &[String], fim: &str) -> bool {
        avisos
            .iter()
            .any(|a| a.starts_with("Sai de um retângulo de ") && a.ends_with(fim))
    }

    #[test]
    fn l_com_um_recorte_mostra_o_aviso_no_singular() {
        let (e, s) = janela_com(&peca_em_l_com_furo(false));
        let det = e.detalhe(s.projeto(), None);
        assert!(
            tem_aviso_de_recorte(&det.avisos, "com 1 recorte."),
            "avisos: {:?}",
            det.avisos
        );
    }

    #[test]
    fn l_com_furo_mostra_o_aviso_no_plural_com_2_recortes() {
        let (e, s) = janela_com(&peca_em_l_com_furo(true));
        let det = e.detalhe(s.projeto(), None);
        assert!(
            tem_aviso_de_recorte(&det.avisos, "com 2 recortes."),
            "avisos: {:?}",
            det.avisos
        );
    }

    #[test]
    fn peca_retangular_nao_mostra_aviso_de_recorte() {
        let (e, s) = janela_com(&peca_retangular());
        let det = e.detalhe(s.projeto(), None);
        assert!(
            !det.avisos.iter().any(|a| a.starts_with("Sai de um")),
            "avisos: {:?}",
            det.avisos
        );
    }

    #[test]
    fn cubo_selecionado_nao_mostra_aviso_de_recorte() {
        let (s, _id) = sessao_com_cubo(true);
        let mut e = EstadoDeVirarChapa::default();
        e.abrir(&s).expect("abre");
        let det = e.detalhe(s.projeto(), None);
        assert!(
            !det.avisos.iter().any(|a| a.starts_with("Sai de um")),
            "avisos: {:?}",
            det.avisos
        );
    }
}
