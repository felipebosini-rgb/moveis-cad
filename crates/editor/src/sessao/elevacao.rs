//! Inserir pela elevação na sessão (PR B): o mouse sobre os vãos, o clique, a medida digitada e
//! o lote de vãos escolhidos com Ctrl+clique. O estado mora em
//! [`EdicaoDaElevacao`](crate::edicao_movel::EdicaoDaElevacao); aqui a sessão junta o que ela
//! precisa (os vãos do motor, o projeto) e **muda o móvel por [`Sessao::editar_movel`]**: cada
//! ação é uma [`EdicaoDoMovel`] (ou um [`EdicaoDoMovel::Lote`], que também é um passo de
//! desfazer só).
//!
//! Medida fora dos limites, vão sem divisão para distribuir, prateleira num vão com outro tipo
//! de item: a ação é **recusada com uma frase** (em [`Sessao::mensagem`] e no erro) e nada
//! muda. No lote, se uma recusa, nenhum vão é mudado.

use std::sync::Arc;

use modelo::Medida;

use super::Sessao;
use crate::edicao_movel::insercao::{
    CamposDaElevacao, Entrada, FerramentaDaElevacao, ItensDoVao, Lado, RealceDeInsercao,
    VaoNaElevacao, vao_sob,
};
use crate::edicao_movel::{agora_ms, capitalizada};
use crate::medida::ler_medida;
use crate::mouse::Modificadores;
use crate::movel::{EdicaoDoMovel, ErroEdicao, ResultadoDaEdicao, itens_do_vao};

/// O texto digitado num campo como medida: mm arredondados a 0,1 mm (a do motor), para o campo
/// mostrar o mesmo que a peça vai ter.
fn medida_digitada(texto: &str) -> Result<Medida, crate::ErroMedida> {
    let mm = ler_medida(texto)?;
    Medida::de_mm(mm)
        .map(Medida::arredondar_decimo)
        .ok_or(crate::ErroMedida::Invalida)
}

impl Sessao {
    /// A ferramenta da faixa da edição do móvel (Selecionar sem edição aberta).
    pub fn ferramenta_da_elevacao(&self) -> FerramentaDaElevacao {
        self.edicao_do_movel()
            .map_or(FerramentaDaElevacao::Selecionar, |e| e.ferramenta())
    }

    /// O móvel em edição tem receita (as ferramentas de inserir mudam a receita; o móvel livre
    /// só tem chapas soltas)?
    pub fn pode_inserir_pela_elevacao(&self) -> bool {
        self.edicao_do_movel()
            .and_then(|e| self.projeto.obter(e.movel()))
            .is_some_and(|m| m.receita.is_some())
    }

    /// Escolhe a ferramenta da faixa. Só aceita as de inserir num móvel com receita; devolve se
    /// aceitou (Selecionar sempre vale). Trocar de ferramenta zera o vão alvo, a medida
    /// digitada e os vãos escolhidos.
    pub fn escolher_ferramenta_da_elevacao(&mut self, ferramenta: FerramentaDaElevacao) -> bool {
        self.sincronizar_edicao_do_movel();
        if ferramenta.e_de_insercao() && !self.pode_inserir_pela_elevacao() {
            return false;
        }
        let Some(edicao) = self.edicao_movel.as_mut() else {
            return false;
        };
        edicao.escolher_ferramenta(ferramenta);
        self.mensagem = if ferramenta.e_de_insercao() {
            ferramenta.dica().to_owned()
        } else {
            String::new()
        };
        true
    }

    /// Os vãos livres do trecho mostrado, como a elevação os desenha (o motor calcula, a
    /// frontal dá a origem). `None` sem edição aberta, sem receita ou se o motor não consegue
    /// gerar o móvel (a frase está em [`Sessao::erro_dos_vaos_da_elevacao`]). Guardados com a
    /// chave `(versão do projeto, móvel, trecho)`.
    pub fn vaos_da_elevacao(&mut self) -> Option<Arc<Vec<VaoNaElevacao>>> {
        // Uma edição do móvel por outro caminho (o painel) pode ter mudado o projeto: o que a
        // inserção guardava dos vãos não vale mais.
        self.sincronizar_edicao_do_movel();
        let frontal = self.frontal_de_edicao()?;
        let edicao = self.edicao_do_movel()?;
        let chave = (self.versao_do_projeto, edicao.movel(), edicao.trecho());
        if let Some((c, v)) = &self.vaos_em_cache
            && *c == chave
        {
            return Some(Arc::clone(v));
        }
        if self
            .erro_dos_vaos
            .as_ref()
            .is_some_and(|(c, _)| *c == chave)
        {
            return None;
        }
        let receita = self.projeto.obter(chave.1)?.receita.as_ref()?;
        let geometrias = match chapas::geometria_dos_vaos(receita, &self.projeto) {
            Ok(g) => g,
            Err(e) => {
                self.erro_dos_vaos = Some((chave, e.to_string()));
                return None;
            }
        };
        let vaos = Arc::new(VaoNaElevacao::do_trecho(
            &geometrias,
            chave.2,
            frontal.origem,
            |no, espessura| ItensDoVao::dos_itens(itens_do_vao(receita, no), espessura),
        ));
        self.erro_dos_vaos = None;
        self.vaos_em_cache = Some((chave, Arc::clone(&vaos)));
        Some(vaos)
    }

    /// A frase de por que as ferramentas da elevação estão paradas: o motor não conseguiu gerar
    /// o móvel e por isso não há vãos para escolher. `None` se os vãos estão em ordem (ou
    /// ainda não foram pedidos).
    pub fn erro_dos_vaos_da_elevacao(&self) -> Option<String> {
        let edicao = self.edicao_do_movel()?;
        let chave = (self.versao_do_projeto, edicao.movel(), edicao.trecho());
        self.erro_dos_vaos
            .as_ref()
            .filter(|(c, _)| *c == chave)
            .map(|(_, e)| format!("não foi possível calcular os vãos do móvel: {e}"))
    }

    /// Os vãos para uma **ação** (clique, Enter, aplicar): sem eles, a recusa vai para a
    /// mensagem com o porquê, em vez de a ferramenta parar em silêncio. `sem_edicao` é a frase
    /// de quando a edição nem está aberta (ou o móvel não tem receita).
    fn vaos_para_agir(
        &mut self,
        sem_edicao: &'static str,
    ) -> Result<Arc<Vec<VaoNaElevacao>>, ErroEdicao> {
        if let Some(v) = self.vaos_da_elevacao() {
            return Ok(v);
        }
        match self.erro_dos_vaos_da_elevacao() {
            Some(frase) => {
                self.mensagem = format!("Não foi possível mudar o móvel: {frase}");
                Err(ErroEdicao::SemAlvo(
                    "o motor não conseguiu calcular os vãos do móvel",
                ))
            }
            None => Err(ErroEdicao::SemAlvo(sem_edicao)),
        }
    }

    /// O mouse andou sobre a elevação em `ponto` `(h, v)` (`None`: saiu dela). Com uma
    /// ferramenta de inserir, realça o vão sob o cursor e leva a peça-fantasma para lá; o vão em
    /// que o mouse **para** vira o alvo dos campos (regra em
    /// [`EdicaoDaElevacao`](crate::edicao_movel::EdicaoDaElevacao)). Usa o relógio de verdade;
    /// os testes dão o instante em [`Sessao::mover_na_elevacao_em`].
    pub fn mover_na_elevacao(&mut self, ponto: Option<(f64, f64)>, tolerancia: f64) {
        self.mover_na_elevacao_em(ponto, tolerancia, agora_ms());
    }

    /// O mesmo de [`Sessao::mover_na_elevacao`], com o instante do movimento em ms.
    pub fn mover_na_elevacao_em(
        &mut self,
        ponto: Option<(f64, f64)>,
        tolerancia: f64,
        agora_ms: u64,
    ) {
        self.sincronizar_edicao_do_movel();
        if !self
            .edicao_do_movel()
            .is_some_and(|e| e.ferramenta().e_de_insercao())
        {
            return;
        }
        let Some(vaos) = self.vaos_da_elevacao() else {
            return;
        };
        if let Some(edicao) = self.edicao_movel.as_mut() {
            edicao.mover_em(&vaos, ponto, tolerancia, agora_ms);
        }
    }

    /// O vão livre sob `ponto` (`(h, v)` do desenho, na `tolerancia` em mm), se há um. O que o
    /// clique com Selecionar guarda para o botão do cabideiro.
    pub(super) fn vao_livre_sob(&mut self, ponto: (f64, f64), tolerancia: f64) -> Option<u32> {
        let vaos = self.vaos_da_elevacao()?;
        vao_sob(&vaos, ponto, tolerancia).map(|v| v.no)
    }

    /// O clique com uma ferramenta de inserir. Ctrl+clique junta o vão à escolha (ou o tira);
    /// o clique sem Ctrl aplica a ferramenta no vão do clique, na posição do cursor (a medida
    /// arredondada a 1 mm). Clique fora de um vão não faz nada.
    pub(super) fn clicar_com_ferramenta_da_elevacao(
        &mut self,
        ponto: (f64, f64),
        tolerancia: f64,
        mods: Modificadores,
        agora_ms: u64,
    ) {
        let Ok(vaos) = self.vaos_para_agir("a edição do móvel não está aberta") else {
            return;
        };
        let Some(no) = vao_sob(&vaos, ponto, tolerancia).map(|v| v.no) else {
            return;
        };
        let Some(edicao) = self.edicao_movel.as_mut() else {
            return;
        };
        // O clique também posiciona o cursor (tela de toque, clique sem passar pelo mouse) e
        // **fixa o vão como alvo**, aplique a ferramenta ou não (a medida pode ser recusada).
        edicao.mover_em(&vaos, Some(ponto), tolerancia, agora_ms);
        edicao.fixar_o_alvo();
        if mods.ctrl {
            edicao.alternar_escolhido(no);
            return;
        }
        let entrada = if edicao.ferramenta().tem_medida() {
            edicao.posicao(&vaos).map(|(_, primeira)| Entrada {
                lado: Lado::Primeiro,
                medida: primeira,
            })
        } else {
            None
        };
        // A recusa já está na mensagem.
        let _ = self.aplicar_ferramenta_da_elevacao(&[no], entrada);
    }

    /// O texto digitado num dos campos: guarda a medida (o outro campo se ajusta e a
    /// peça-fantasma vai para lá) sem aplicar. Texto vazio esquece a medida digitada; texto que
    /// não é medida devolve o erro e deixa tudo como estava (sem mensagem: a pessoa ainda está
    /// digitando).
    pub fn digitar_na_elevacao(&mut self, lado: Lado, texto: &str) -> Result<(), ErroEdicao> {
        self.sincronizar_edicao_do_movel();
        let entrada = if texto.trim().is_empty() {
            None
        } else {
            Some(Entrada {
                lado,
                medida: medida_digitada(texto).map_err(|erro| {
                    if let Some(edicao) = self.edicao_movel.as_mut() {
                        edicao.erro_digitado = Some(erro.clone());
                    }
                    ErroEdicao::MedidaDigitada(erro)
                })?,
            })
        };
        if let Some(edicao) = self.edicao_movel.as_mut() {
            edicao.digitar(entrada);
        }
        Ok(())
    }

    /// Enter num dos campos: aplica a ferramenta com a medida digitada nos vãos escolhidos com
    /// Ctrl+clique, se há, e senão no vão alvo: o realçado (sob o mouse) ou o fixado pelo
    /// clique, pela pausa do mouse ou pela primeira tecla (regra em
    /// [`EdicaoDaElevacao`](crate::edicao_movel::EdicaoDaElevacao)); o vão só atravessado a
    /// caminho dos campos não conta. Sem alvo, recusa dizendo isso.
    pub fn aplicar_campo_da_elevacao(
        &mut self,
        lado: Lado,
        texto: &str,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        self.sincronizar_edicao_do_movel();
        if let Err(e) = self.digitar_na_elevacao(lado, texto) {
            return self.recusar_na_elevacao(e);
        }
        let Some(edicao) = self.edicao_do_movel() else {
            return Err(ErroEdicao::SemAlvo("a edição do móvel não está aberta"));
        };
        if !edicao.ferramenta().tem_medida() {
            return self.recusar_na_elevacao(ErroEdicao::SemAlvo(
                "esta ferramenta não tem medida para digitar",
            ));
        }
        let vaos = self.vaos_para_agir("o móvel não tem vãos para editar")?;
        let edicao = self.edicao_do_movel().expect("conferida acima");
        let mut alvos = edicao.escolhidos_em(&vaos);
        if alvos.is_empty() {
            alvos.extend(edicao.alvo().filter(|n| vaos.iter().any(|v| v.no == *n)));
        }
        let entrada = edicao.entrada_dos_campos(&vaos);
        self.aplicar_ferramenta_da_elevacao(&alvos, entrada)
    }

    /// O botão "Aplicar às selecionadas": a ferramenta ativa, com a medida dos campos (a
    /// digitada, ou a que o cursor deu por último), em todos os vãos escolhidos com
    /// Ctrl+clique, **num passo só de desfazer**. Se qualquer vão recusar, nenhum muda.
    pub fn aplicar_as_selecionadas_da_elevacao(&mut self) -> Result<ResultadoDaEdicao, ErroEdicao> {
        self.sincronizar_edicao_do_movel();
        let vaos = self.vaos_para_agir("a edição do móvel não está aberta")?;
        let edicao = self.edicao_do_movel().expect("há vãos, há edição");
        let alvos = edicao.escolhidos_em(&vaos);
        if alvos.is_empty() {
            return self.recusar_na_elevacao(ErroEdicao::SemAlvo(
                "nenhum vão escolhido: com uma ferramenta ativa, Ctrl+clique nos vãos antes de \
                 aplicar às selecionadas",
            ));
        }
        if let Some(erro) = edicao.erro_digitado.clone() {
            return self.recusar_na_elevacao(ErroEdicao::MedidaDigitada(erro));
        }
        let entrada = edicao.entrada_dos_campos(&vaos);
        self.aplicar_ferramenta_da_elevacao(&alvos, entrada)
    }

    /// Aplica a ferramenta ativa nos vãos `alvos`. Confere todos antes (limites e medida) e só
    /// então faz **uma** [`EdicaoDoMovel`] (ou um lote delas): um passo de desfazer, tudo ou
    /// nada. Depois de aplicar, esquece os vãos escolhidos e a medida digitada.
    fn aplicar_ferramenta_da_elevacao(
        &mut self,
        alvos: &[u32],
        entrada: Option<Entrada>,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        let vaos = self.vaos_para_agir("a edição do móvel não está aberta")?;
        let edicao = self.edicao_do_movel().expect("há vãos, há edição");
        let (movel, ferramenta) = (edicao.movel(), edicao.ferramenta());
        let ponto_do_mouse = edicao.ponto_sob_o_mouse();
        let alvo_fixado = edicao.alvo_fixado();
        let mut edicoes = Vec::with_capacity(alvos.len());
        for (i, no) in alvos.iter().enumerate() {
            let Some(vao) = vaos.iter().find(|v| v.no == *no) else {
                return self.recusar_na_elevacao(ErroEdicao::VaoInexistente(*no));
            };
            let nova = match ferramenta {
                FerramentaDaElevacao::Selecionar => {
                    return self.recusar_na_elevacao(ErroEdicao::SemAlvo(
                        "escolha uma ferramenta de inserir (Vertical, Horizontal, Prateleira ou \
                         Distribuir igual)",
                    ));
                }
                FerramentaDaElevacao::Distribuir => EdicaoDoMovel::DistribuirIgual { no: *no },
                _ => {
                    let Some(entrada) = entrada else {
                        return self.recusar_na_elevacao(ErroEdicao::SemAlvo(
                            "digite uma medida, ou clique num vão ou pare o mouse sobre ele antes de digitar",
                        ));
                    };
                    let primeira = vao.primeira_da_entrada(ferramenta, entrada);
                    if let Err(e) = vao.conferir(ferramenta, primeira) {
                        return self.recusar_na_elevacao(com_o_vao(
                            ErroEdicao::from(e),
                            i,
                            alvos.len(),
                        ));
                    }
                    match ferramenta.sentido() {
                        Some(sentido) => EdicaoDoMovel::DividirVaoEm {
                            no: *no,
                            sentido,
                            parte_fixa: primeira,
                        },
                        None => EdicaoDoMovel::PrateleiraFixa {
                            no: *no,
                            altura: primeira,
                        },
                    }
                }
            };
            edicoes.push(nova);
        }
        let edicao = match edicoes.len() {
            0 => {
                return self.recusar_na_elevacao(ErroEdicao::SemAlvo(
                    "nenhum vão escolhido: clique num vão ou pare o mouse sobre ele antes de digitar, ou \
                     use Ctrl+clique",
                ));
            }
            1 => edicoes.remove(0),
            _ => EdicaoDoMovel::Lote(edicoes),
        };
        let resultado = self.editar_movel(movel, edicao)?;
        // O projeto mudou, e o que a inserção guardava foi esquecido (o `editar_movel` o faz
        // para qualquer edição). A própria ação, porém, **não esquece o alvo fixado**: dois
        // Enter seguidos no mesmo vão funcionam. Só o vão que deixou de existir (o que a
        // divisão dividiu) fica sem alvo. A medida digitada e os vãos escolhidos, estes sim,
        // são da ação que acabou.
        if let Some(vaos) = self.vaos_da_elevacao()
            && let Some(edicao) = self.edicao_movel.as_mut()
        {
            edicao.encerrar_a_acao();
            edicao.refixar_o_alvo(alvo_fixado, &vaos);
            // O mouse continua onde estava: o vão de agora sob ele (a divisão feita) fica
            // realçado. Sem registrar tempo: não conta como movimento.
            if let Some(ponto) = ponto_do_mouse {
                edicao.realcar_sem_relogio(&vaos, ponto, 0.0);
            }
        }
        Ok(resultado)
    }

    /// Recusa a ação da elevação: a frase vai para a mensagem (como a do
    /// [`editar_movel`](Sessao::editar_movel)) e o erro volta. Nada muda no projeto.
    fn recusar_na_elevacao<T>(&mut self, erro: ErroEdicao) -> Result<T, ErroEdicao> {
        self.mensagem = format!("Não foi possível mudar o móvel: {erro}");
        Err(erro)
    }

    /// O que os campos da faixa mostram (`None` com Selecionar ou sem edição aberta). Se o motor
    /// não consegue calcular os vãos, a dica diz por quê (e a faixa fica inválida).
    pub fn campos_da_elevacao(&mut self) -> Option<CamposDaElevacao> {
        let vaos = self.vaos_da_elevacao();
        let erro = self.erro_dos_vaos_da_elevacao();
        let edicao = self.edicao_do_movel()?;
        let mut campos = match vaos {
            Some(vaos) => edicao.campos(&vaos),
            None => edicao.campos(&[]),
        }?;
        if let Some(frase) = erro {
            campos.valido = false;
            campos.dica = capitalizada(&frase);
        }
        Some(campos)
    }

    /// O que a elevação desenha por cima da frontal para a inserção (vazio com Selecionar).
    pub fn realce_de_insercao(&mut self) -> RealceDeInsercao {
        let Some(vaos) = self.vaos_da_elevacao() else {
            return RealceDeInsercao::default();
        };
        self.edicao_do_movel()
            .map(|e| e.realce(&vaos))
            .unwrap_or_default()
    }
}

/// Com vários vãos, a frase diz qual deles recusou (a pessoa os escolheu no desenho).
fn com_o_vao(erro: ErroEdicao, indice: usize, total: usize) -> ErroEdicao {
    match erro {
        ErroEdicao::ForaDosLimites(frase) if total > 1 => ErroEdicao::ForaDosLimites(format!(
            "vão escolhido {} de {total}: {frase}; nada foi mudado",
            indice + 1
        )),
        outro => outro,
    }
}
