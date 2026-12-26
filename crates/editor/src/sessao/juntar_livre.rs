//! Juntar na tela do modelo livre (etapa 2E, PR 5): a pessoa escolhe uma face de cada peça e pede o Juntar. A conta é
//! a do `modelo_livre::juntar`; aqui ficam a escolha, a mensagem e o passo de desfazer, como no Contorno paralelo.
//! Recusado, nada muda e a escolha fica, para a pessoa corrigir.

use modelo_livre::AlvoRef;
use modelo_livre::juntar::juntar;

use super::Sessao;
use super::desenho_livre::PRAZO_DA_ACAO;
use super::grupos_livres::{expandir_para_operar, peca_bloqueada_dentro, peca_oculta_dentro};
use crate::Ferramenta;

/// Nome do passo de desfazer do Juntar.
const NOME_DO_PASSO_JUNTAR: &str = "Juntar";

impl Sessao {
    /// Se o Juntar pode rodar agora: modo aberto e nenhuma operação no meio. Com um Mover, Girar, Escala, Puxar ou
    /// Contorno já pegos, ou um primeiro ponto de desenho ou de medida, ou a borracha arrastando, o próximo clique seria
    /// de outra coisa: o Juntar espera.
    pub fn pode_juntar_livres(&self) -> bool {
        let Some(e) = self.edicao_livre.as_ref() else {
            return false;
        };
        e.transformar.pegada.is_none()
            && e.puxar.pegada.is_none()
            && e.offset.pegada.is_none()
            && e.desenho.inicio.is_none()
            && e.inferencia.ponto_inicial.is_none()
            && !e.borracha.arrastando
    }

    /// Quantas peças estão escolhidas para o Juntar (0 fora do modo): cada face conta uma, e cada grupo escolhido conta
    /// as peças dele com geometria (G6b).
    pub fn escolhidos_para_juntar(&self) -> usize {
        let escolhidos = self.escolhidos_livres();
        let faces = escolhidos
            .iter()
            .filter(|a| matches!(a, AlvoRef::Face(_)))
            .count();
        let grupos: Vec<u32> = escolhidos
            .iter()
            .filter_map(|a| match a {
                AlvoRef::Grupo(p) => Some(*p),
                _ => None,
            })
            .collect();
        if grupos.is_empty() {
            return faces;
        }
        // Sem reler o modelo inteiro: a malha guardada já tem os grupos do usuário (a tela chama isto a cada movimento).
        let Some(malha) = self
            .editando_livre()
            .and_then(|objeto| self.malhas_livres.get(&objeto))
        else {
            return faces;
        };
        faces
            + grupos
                .iter()
                .map(|p| malha.alvos.grupos.grupo(*p).map_or(0, |g| g.pecas.len()))
                .sum::<usize>()
    }

    /// O comando Juntar: une as peças das faces escolhidas num passo "Juntar". Sem modo aberto ou com operação no meio,
    /// devolve `false` sem mudar nada. Recusado, o modelo e a escolha ficam e a mensagem diz por quê. Certo, a escolha
    /// sai e a mensagem conta as peças que sumiram dentro de outras. A ferramenta não muda.
    pub fn juntar_livres(&mut self) -> bool {
        if !self.pode_juntar_livres() {
            return false;
        }
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        self.mensagem.clear();
        let alvos = self.escolhidos_livres();
        let resultado = self.gravar_acao_livre(objeto, NOME_DO_PASSO_JUNTAR, |m| {
            // Um grupo da escolha vira as peças dele; peça bloqueada dentro recusa antes (G6b).
            let (todos, do_grupo) = expandir_para_operar(m, &alvos);
            if peca_bloqueada_dentro(m, &do_grupo) {
                return Err("Há uma peça bloqueada no grupo.".to_owned());
            }
            // Peça oculta no grupo também recusa: o Juntar não une o que a tela não mostra (G6b, correção 2).
            if !do_grupo.is_empty() && peca_oculta_dentro(m, &todos) {
                return Err("Há uma peça oculta no grupo.".to_owned());
            }
            juntar(m, &todos, Some(PRAZO_DA_ACAO))
                .map(|j| (j, true))
                .map_err(|erro| erro.to_string())
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                self.guardar_aviso_do_comando();
                false
            }
            // O Juntar sempre diz que mudou: a resposta sem passo não acontece.
            Ok(None) => false,
            Ok(Some(juntado)) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.escolhidos.clear();
                }
                self.mensagem = mensagem_do_juntar(juntado.sumidas);
                self.guardar_aviso_do_comando();
                true
            }
        }
    }

    /// A frase de um comando (Juntar, Agrupar, Desagrupar) fica no rodapé até uma tecla ou uma face pega, como a do
    /// Puxar e a do Contorno. Sem marcar a gravação da ferramenta ativa, o movimento do cursor
    /// (`mover_aviso_do_puxar`) a apagaria.
    pub(crate) fn guardar_aviso_do_comando(&mut self) {
        let ferramenta = self.ferramenta;
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        match ferramenta {
            Ferramenta::Puxar => e.puxar.gravado = true,
            Ferramenta::Offset => e.offset.gravado = true,
            _ => {}
        }
    }
}

/// A frase do Juntar certo: quantas peças sumiram dentro de outras.
fn mensagem_do_juntar(sumidas: usize) -> String {
    match sumidas {
        0 => "As peças agora são uma só.".to_owned(),
        1 => "As peças agora são uma só. Uma delas estava inteira dentro de outra e sumiu."
            .to_owned(),
        n => format!(
            "As peças agora são uma só. {n} delas estavam inteiras dentro de outras e sumiram."
        ),
    }
}

#[cfg(test)]
mod testes {
    use super::mensagem_do_juntar;

    /// A frase conta as peças sumidas: nenhuma, uma ou mais (no plural, com o número).
    #[test]
    fn a_frase_do_juntar_conta_as_pecas_sumidas() {
        assert_eq!(mensagem_do_juntar(0), "As peças agora são uma só.");
        assert_eq!(
            mensagem_do_juntar(1),
            "As peças agora são uma só. Uma delas estava inteira dentro de outra e sumiu."
        );
        assert_eq!(
            mensagem_do_juntar(2),
            "As peças agora são uma só. 2 delas estavam inteiras dentro de outras e sumiram."
        );
    }
}
