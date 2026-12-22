//! Desenho no modo de edição do modelo livre (PR 2B, parte B): a gravação de cada ação como um passo de desfazer e as
//! ferramentas de linha, retângulo, círculo e borracha por cima dela. A conta da geometria é do `modelo_livre`
//! (`desenho`); a conta dos pontos é de `plano_de_desenho`; a tela só mostra o que a sessão decide aqui.
//!
//! **Gravação.** Cada ação lê a geometria do objeto, põe o `ModeloLivre` para operar, e grava o resultado num passo
//! ("Desenhar linha", "Apagar do modelo livre", ...). Se o `ModeloLivre` não mudou, não há passo. A alteração entra no
//! diário como `DiferencaModeloLivre` (só o que mudou).
//!
//! **Linha (B3).** Clique, clique: o fim vira o início da próxima. O grupo é escolhido no primeiro trecho e vale até a
//! sequência acabar. Quando nasce uma face, a sequência acaba. Digitar a medida e Enter põe o fim a essa distância.

use std::fmt;
use std::time::Duration;

use modelo::{GeometriaLivre, Id, ObjetoLivre};
use modelo_livre::desenho::{self, Contexto as GrupoDoDesenho, Desenhado};
use modelo_livre::{AlvoRef, DVec3, ModeloLivre, de_geometria, para_geometria};
use vista3d::matematica::V3;

use super::Sessao;
use crate::inferencia::{self, AlvoDaCaptura};
use crate::plano_de_desenho;

/// Prazo de uma ação de desenho no núcleo. Passou disso, a ação é recusada e o modelo fica como estava.
pub(crate) const PRAZO_DA_ACAO: Duration = Duration::from_secs(5);

/// Quanto dois pontos do mesmo trecho podem ficar e ainda serem o mesmo ponto (metros do objeto).
const MESMO_PONTO_M: f64 = 1e-9;

/// O ponto de um trecho em andamento: em metros do objeto (exato), em mm no mundo (para a tela e a captura) e de onde
/// veio (para o grupo do desenho).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PontoDoDesenho {
    pub(crate) objeto: DVec3,
    pub(crate) mundo: V3,
    pub(crate) alvo: AlvoDaCaptura,
}

/// O que a ferramenta de desenho guarda entre um clique e outro.
#[derive(Debug, Default)]
pub(crate) struct EstadoDoDesenho {
    /// O ponto de onde sai o próximo trecho (ou a primeira aresta do retângulo e o centro do círculo).
    pub(crate) inicio: Option<PontoDoDesenho>,
    /// O grupo da sequência, escolhido no primeiro trecho gravado (`None`: ainda não escolhido).
    pub(crate) grupo: Option<GrupoDoDesenho>,
}

/// Por que a gravação de uma ação de desenho não aconteceu. O projeto não muda em nenhum dos casos.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroDesenhoLivre {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O modelo livre não está no projeto.
    Inexistente,
    /// O núcleo ou a conta recusou a ação: a frase vai para quem usa.
    Recusado(String),
    /// O projeto recusou a gravação (o diário, o teto do arquivo ou outra regra do projeto).
    Projeto(String),
}

impl fmt::Display for ErroDesenhoLivre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDesenhoLivre::SomenteLeitura => {
                write!(
                    f,
                    "O projeto está aberto só para leitura: nada foi desenhado."
                )
            }
            ErroDesenhoLivre::Inexistente => {
                write!(f, "O modelo livre não está no projeto: nada foi desenhado.")
            }
            ErroDesenhoLivre::Recusado(motivo) => write!(f, "{motivo}"),
            ErroDesenhoLivre::Projeto(motivo) => write!(f, "{motivo}"),
        }
    }
}

/// O que `alvo` de uma captura é para o núcleo: uma face, aresta, ponta ou instância do objeto. Os outros (eixo, piso,
/// outro objeto) não dão grupo.
pub(crate) fn alvo_do_desenho(alvo: AlvoDaCaptura) -> Option<AlvoRef> {
    match alvo {
        AlvoDaCaptura::DoObjeto(a) => Some(a),
        _ => None,
    }
}

impl Sessao {
    /// O `ModeloLivre` da geometria que está no projeto para `objeto`. `None` se o objeto não existe ou não abre.
    pub(crate) fn modelo_livre_do_projeto(&self, objeto: Id<ObjetoLivre>) -> Option<ModeloLivre> {
        let geometria = &self.projeto.modelos_livres().obter(objeto)?.geometria;
        de_geometria(geometria).ok().map(|(m, _)| m)
    }

    /// Grava uma ação de desenho: `operar` mexe no `ModeloLivre` (a porta do núcleo confere e desfaz sozinha se
    /// recusar) e, se a ação disse que mudou, o resultado entra no projeto como um passo com `nome`. Sem mudança, não
    /// há passo nem versão nova do projeto, e o resultado é `None`.
    pub(crate) fn gravar_acao_livre<T, E: fmt::Display>(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nome: &str,
        operar: impl FnOnce(&mut ModeloLivre) -> Result<(T, bool), E>,
    ) -> Result<Option<T>, ErroDesenhoLivre> {
        if self.somente_leitura {
            return Err(ErroDesenhoLivre::SomenteLeitura);
        }
        let Some(mut modelo) = self.modelo_livre_do_projeto(objeto) else {
            return Err(ErroDesenhoLivre::Inexistente);
        };
        let (resultado, mudou) =
            operar(&mut modelo).map_err(|erro| ErroDesenhoLivre::Recusado(erro.to_string()))?;
        if !mudou {
            return Ok(None);
        }
        let nova =
            para_geometria(&modelo).map_err(|erro| ErroDesenhoLivre::Recusado(erro.to_string()))?;
        self.gravar_geometria_livre(objeto, nova, nome)?;
        Ok(Some(resultado))
    }

    /// Troca a geometria do objeto no projeto num passo de desfazer com `nome`. Só o diário da transação
    /// (`DiferencaModeloLivre`), sem copiar o objeto. Depois da gravação, a malha em cache e a escolha se põem em dia.
    pub(crate) fn gravar_geometria_livre(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nova: GeometriaLivre,
        nome: &str,
    ) -> Result<(), ErroDesenhoLivre> {
        let (_, registro) = self
            .projeto
            .transacao(nome, |tx| {
                tx.alterar(objeto, |o: &mut ObjetoLivre| o.geometria = nova)
            })
            .map_err(|erro| ErroDesenhoLivre::Projeto(erro.to_string()))?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.atualizar_malhas_livres();
        self.sincronizar_edicao_livre();
        Ok(())
    }

    /// Esvazia o modelo livre (sem nenhuma aresta, face ou instância) num passo. Só para os testes.
    #[cfg(test)]
    pub(crate) fn esvaziar_modelo_livre_para_teste(&mut self, objeto: Id<ObjetoLivre>) {
        let vazia = para_geometria(&ModeloLivre::novo()).expect("modelo vazio");
        self.gravar_geometria_livre(objeto, vazia, "Teste")
            .expect("gravar vazio");
    }

    /// O primeiro clique de um trecho: o ponto vira o início, e a medida em andamento (a trava, a captura do alinhado)
    /// passa a partir dele.
    pub(crate) fn comecar_trecho_de_desenho(
        &mut self,
        objeto_ponto: DVec3,
        mundo: V3,
        alvo: AlvoDaCaptura,
    ) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.inicio = Some(PontoDoDesenho {
                objeto: objeto_ponto,
                mundo,
                alvo,
            });
            e.inferencia.ponto_inicial = Some(mundo);
            e.caixa.limpar();
        }
        self.mensagem.clear();
    }

    /// Acaba a sequência de desenho (o início sai, e o grupo também): a próxima linha escolhe o grupo de novo.
    pub(crate) fn acabar_sequencia_de_desenho(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho = EstadoDoDesenho::default();
            e.inferencia.ponto_inicial = None;
        }
    }

    /// O fim de um trecho vira o início do próximo (a sequência segue). Sem o modo aberto, não faz nada.
    fn avancar_trecho_de_desenho(&mut self, objeto_ponto: DVec3, alvo: AlvoDaCaptura) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let mundo = inferencia::mundo_de_metros(&pecas.transformacao, objeto_ponto);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.inicio = Some(PontoDoDesenho {
                objeto: objeto_ponto,
                mundo,
                alvo,
            });
            e.inferencia.ponto_inicial = Some(mundo);
        }
    }

    /// Grava o trecho de `a` até `b` (metros do objeto). Devolve `true` se o trecho foi aceito (gravado, ou já existia);
    /// `false` se recusou, e então a mensagem diz por quê e o início fica como estava.
    pub(crate) fn fechar_trecho_de_desenho(
        &mut self,
        a: PontoDoDesenho,
        b: DVec3,
        alvo_b: AlvoDaCaptura,
    ) -> bool {
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        let grupo_da_sequencia = self.edicao_livre.as_ref().and_then(|e| e.desenho.grupo);
        let alvo_a = alvo_do_desenho(a.alvo);
        let alvo_b_ref = alvo_do_desenho(alvo_b);
        let resultado = self.gravar_acao_livre(objeto, "Desenhar linha", |m| {
            let grupo = grupo_da_sequencia
                .unwrap_or_else(|| desenho::contexto_do_desenho(m, alvo_a, alvo_b_ref));
            desenho::desenhar_linha(m, grupo, a.objeto, b, Some(PRAZO_DA_ACAO)).map(
                |d: Desenhado| {
                    let mudou = d.mudou;
                    ((d, grupo), mudou)
                },
            )
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                false
            }
            Ok(None) => {
                self.mensagem = "Essa linha já existe: nada mudou.".to_owned();
                self.avancar_trecho_de_desenho(b, alvo_b);
                true
            }
            Ok(Some((d, grupo))) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.desenho.grupo = Some(grupo);
                }
                if d.faces.is_empty() {
                    self.avancar_trecho_de_desenho(b, alvo_b);
                } else {
                    self.acabar_sequencia_de_desenho();
                    self.mensagem = "Face criada: a sequência acabou.".to_owned();
                }
                true
            }
        }
    }

    /// Um clique com a ferramenta Linha: o primeiro ponto começa o trecho; o segundo grava a linha.
    pub(crate) fn clicar_linha(&mut self) {
        self.garantir_captura();
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(captura) = e.captura else {
            return;
        };
        match e.desenho.inicio {
            None => {
                let objeto = plano_de_desenho::ponto_do_desenho(None, &captura);
                self.comecar_trecho_de_desenho(objeto, captura.ponto, captura.alvo);
                self.mensagem.clear();
            }
            Some(inicio) => {
                let b = plano_de_desenho::ponto_do_desenho(Some(inicio.objeto), &captura);
                if (b - inicio.objeto).length() < MESMO_PONTO_M {
                    self.mensagem =
                        "O segundo ponto é o mesmo do primeiro: escolha outro.".to_owned();
                    return;
                }
                self.fechar_trecho_de_desenho(inicio, b, captura.alvo);
            }
        }
    }

    /// Enter na caixa de medidas com uma ferramenta de desenho: despacha pela ferramenta ativa (a linha, por enquanto).
    pub fn enter_de_desenho(&mut self) {
        match self.ferramenta {
            crate::Ferramenta::Linha => self.enter_linha_de_desenho(),
            _ => {}
        }
    }

    /// Enter com a ferramenta Linha: a medida digitada põe o fim do trecho a essa distância do início, no eixo travado
    /// (no sentido do cursor) ou na direção do cursor. Sem medida digitada, avisa.
    pub(crate) fn enter_linha_de_desenho(&mut self) {
        self.garantir_captura();
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(inicio) = e.desenho.inicio else {
            self.mensagem = "Clique no ponto inicial antes de digitar a medida.".to_owned();
            return;
        };
        let valor_mm = match e.caixa.valor_mm() {
            Ok(v) => v,
            Err(erro) => {
                self.mensagem = erro.to_string();
                return;
            }
        };
        let direcao = match e.inferencia.trava {
            Some(eixo) => {
                let d_mundo = inferencia::direcao_do_eixo(&pecas.transformacao, eixo);
                let Some(cursor) = e.cursor else {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                };
                let Some(sentido) = super::edicao_livre::sentido_do_eixo_na_tela(
                    &pecas,
                    inicio.mundo,
                    d_mundo,
                    cursor,
                ) else {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                };
                let i = match eixo {
                    crate::fita::EixoMundo::X => 0,
                    crate::fita::EixoMundo::Y => 1,
                    crate::fita::EixoMundo::Z => 2,
                };
                let mut unitario = DVec3::ZERO;
                unitario[i] = sentido;
                unitario
            }
            None => {
                let Some(captura) = e.captura else {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                };
                let v = captura.ponto_objeto - inicio.objeto;
                if v.length() < MESMO_PONTO_M {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                }
                v.normalize()
            }
        };
        let b = inicio.objeto + direcao * (valor_mm / 1000.0);
        if self.fechar_trecho_de_desenho(inicio, b, AlvoDaCaptura::Nenhum) {
            if let Some(e) = self.edicao_livre.as_mut() {
                e.caixa.limpar();
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use crate::{Ferramenta, Sessao};

    fn sessao_com_caixa() -> (Sessao, modelo::Id<modelo::ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        (s, id)
    }

    #[test]
    fn ferramenta_de_desenho_fora_do_modo_nao_troca_e_avisa() {
        let (mut s, _) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert_eq!(
            s.status(),
            "Entre num modelo livre (duplo clique) para desenhar."
        );
    }

    #[test]
    fn ferramenta_de_desenho_no_modo_troca_e_sair_volta_a_selecionar() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Retangulo);
        assert_eq!(s.ferramenta(), Ferramenta::Retangulo);
        s.fechar_modo();
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Selecionar,
            "fechar o modo volta a Selecionar"
        );
        assert!(s.editando_livre().is_none());
    }

    #[test]
    fn somente_leitura_nao_deixa_entrar_na_ferramenta_de_desenho() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_somente_leitura(true);
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert!(s.status().contains("só para leitura"), "{}", s.status());
    }

    #[test]
    fn sair_com_modelo_vazio_tira_o_objeto_num_passo() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        let versao = s.versao_do_projeto();
        s.sair_da_edicao_livre();
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "o vazio sai"
        );
        assert!(s.editando_livre().is_none());
        assert!(
            s.versao_do_projeto() > versao,
            "a saída é uma mudança do projeto"
        );
    }

    #[test]
    fn sair_com_modelo_com_geometria_nao_tira_nada() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn fechar_o_modo_com_modelo_vazio_nao_tira_nada() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.fechar_modo();
        assert!(
            s.projeto().modelos_livres().obter(id).is_some(),
            "abrir ou fechar projeto não tira o objeto"
        );
    }

    #[test]
    fn somente_leitura_nao_tira_o_vazio_ao_sair() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.definir_somente_leitura(true);
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn entrar_em_outro_objeto_sai_do_primeiro_e_tira_o_vazio() {
        let (mut s, primeiro) = sessao_com_caixa();
        s.entrar_na_edicao_livre(primeiro).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(primeiro);
        let segundo = s.inserir_modelo_livre().expect("segundo");
        s.entrar_na_edicao_livre(segundo)
            .expect("entrar no segundo");
        assert_eq!(s.editando_livre(), Some(segundo));
        assert!(s.projeto().modelos_livres().obter(primeiro).is_none());
    }
}
