//! Os prazos de um pedido ao worker do armazenamento do iPad (T1, PR 1b).
//!
//! A página manda cada pedido (listar, posse, ler, sincronizar) ao `opfs-worker.js`, que os atende em
//! fila, um de cada vez, atrás das gravações. O prazo de um pedido começa quando o worker o tira da
//! fila (`comecou`), e não quando a página o envia: uma gravação grande na frente não faz o pedido
//! vencer sem ter começado. Enquanto espera na fila, a página pergunta ao worker (`ping`, respondido
//! fora da fila) há quanto tempo a operação atual roda (`pong`).
//!
//! Este módulo decide, sem `web_sys`: o relógio entra como milissegundos, e o que fazer sai como
//! [`Acao`]. `opfs.rs` liga o tique do relógio da página, os pings e as mensagens do worker a estes
//! métodos, e guarda o [`Acompanhamento`] do pedido só enquanto ele vive.

/// Intervalo do tique da página. Também é o intervalo dos pings enquanto o pedido espera na fila.
pub const INTERVALO_MS: u64 = 5_000;
/// Sem pong nesse tempo, contado do primeiro ping que ficou sem resposta, o worker está morto. Com o
/// ping de 5 s, um worker morto falha em 15 s.
pub const SEM_PONG_MS: u64 = 10_000;
/// Folga do tique: o `setInterval` da página oscila uns milissegundos. Um ping em 5_001 e o tique
/// seguinte em 15_000 dão 9_999 ms; sem a folga, o sem-pong só venceria no tique de 20 s.
pub const FOLGA_DO_TIQUE_MS: u64 = 500;
/// A operação atual do worker roda há mais que isto: a gravação está parada.
pub const LIMITE_OCUPADO_MS: u64 = 60_000;

/// O que a página faz com o pedido agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    /// Nada. O próximo tique confere de novo.
    Esperar,
    /// Mandar `ping` ao worker: o pedido ainda está na fila.
    Pingar,
    /// Desistir do pedido, pelo motivo dado. O worker não é parado: a gravação segue.
    Falhar(Motivo),
}

/// Por que o pedido foi dado como falho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    /// O worker não deu sinal em [`SEM_PONG_MS`]: morto, ou a aba nunca o viu subir.
    SemPong,
    /// A operação atual do worker roda há mais que o limite: a gravação está parada.
    Parado,
    /// O pedido já começou e o prazo dele, contado desse início, venceu.
    PrazoVencido,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fase {
    Fila,
    Rodando,
}

/// O estado de um pedido: a fase, o prazo, e os carimbos do relógio da página (em milissegundos).
/// `sem_pong_desde` é o envio do primeiro ping que ainda não teve resposta (`None` se nenhum está sem
/// resposta): é dele que os [`SEM_PONG_MS`] contam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Acompanhamento {
    prazo_ms: u64,
    fase: Fase,
    ultimo_tique: u64,
    sem_pong_desde: Option<u64>,
    inicio_prazo: u64,
}

impl Acompanhamento {
    /// Um pedido enviado em `agora`. `prazo_ms` vale a partir de quando o worker o começar.
    pub fn novo(agora: u64, prazo_ms: u64) -> Self {
        Self {
            prazo_ms,
            fase: Fase::Fila,
            ultimo_tique: agora,
            sem_pong_desde: None,
            inicio_prazo: agora,
        }
    }

    /// O worker tirou o pedido da fila: o prazo começa agora, e os pings param de ser necessários.
    pub fn comecou(&mut self, agora: u64) {
        self.fase = Fase::Rodando;
        self.inicio_prazo = agora;
    }

    /// Um tique da página. Se o relógio andou para trás, ou desde o tique anterior passou mais que o
    /// dobro do intervalo, a aba estava suspensa (o iPad congela a página e o worker): o ping e o prazo
    /// recomeçam a contar a partir deste tique, sem falhar nada. Senão, na fila o tique pede ping (o
    /// primeiro ping sem resposta abre a contagem do sem-pong), ou falha se ela chegou a
    /// [`SEM_PONG_MS`] menos a [`FOLGA_DO_TIQUE_MS`]; depois de comecar, falha se o prazo venceu.
    pub fn tique(&mut self, agora: u64) -> Acao {
        let voltou = agora < self.ultimo_tique;
        let suspensa = voltou || agora - self.ultimo_tique > 2 * INTERVALO_MS;
        self.ultimo_tique = agora;
        if suspensa {
            self.sem_pong_desde = None;
            self.inicio_prazo = agora;
            return Acao::Esperar;
        }
        match self.fase {
            Fase::Fila => match self.sem_pong_desde {
                Some(desde) if agora.saturating_sub(desde) >= SEM_PONG_MS - FOLGA_DO_TIQUE_MS => {
                    Acao::Falhar(Motivo::SemPong)
                }
                Some(_) => Acao::Pingar,
                None => {
                    self.sem_pong_desde = Some(agora);
                    Acao::Pingar
                }
            },
            Fase::Rodando if agora.saturating_sub(self.inicio_prazo) >= self.prazo_ms => {
                Acao::Falhar(Motivo::PrazoVencido)
            }
            Fase::Rodando => Acao::Esperar,
        }
    }

    /// O pong do worker. `ocupado_ha_ms` é há quanto tempo a operação atual roda (0 se parado), e
    /// `limite_ms` é o limite de operação parada (o padrão é [`LIMITE_OCUPADO_MS`]). Na fila, passar
    /// do limite falha o pedido; a resposta zera a contagem do sem-pong em qualquer fase.
    pub fn pong(&mut self, ocupado_ha_ms: u64, limite_ms: u64) -> Acao {
        self.sem_pong_desde = None;
        match self.fase {
            Fase::Fila if ocupado_ha_ms > limite_ms => Acao::Falhar(Motivo::Parado),
            _ => Acao::Esperar,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const LIMITE: u64 = LIMITE_OCUPADO_MS;

    #[test]
    fn fila_pede_ping_a_cada_tique_ate_o_sem_pong() {
        // O primeiro ping sai em 5 s; sem pong, os 10 s do sem-pong contam dele: falha em 15 s.
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(p.tique(10_000), Acao::Pingar);
        assert_eq!(p.tique(15_000), Acao::Falhar(Motivo::SemPong));
    }

    #[test]
    fn sem_pong_conta_do_primeiro_ping_sem_resposta() {
        // Um pong em 9 s zera a contagem: o ping de 10 s abre outra, que só vence em 20 s.
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(p.pong(0, LIMITE), Acao::Esperar);
        assert_eq!(p.tique(10_000), Acao::Pingar);
        assert_eq!(p.tique(19_000), Acao::Pingar);
        assert_eq!(p.tique(20_000), Acao::Falhar(Motivo::SemPong));
    }

    #[test]
    fn pedido_curto_que_comecou_nao_pinga() {
        let mut p = Acompanhamento::novo(0, 15_000);
        p.comecou(1_000);
        assert_eq!(p.tique(5_000), Acao::Esperar);
        assert_eq!(p.tique(10_000), Acao::Esperar);
    }

    #[test]
    fn pong_renova_o_sinal_do_worker() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(p.pong(0, LIMITE), Acao::Esperar);
        assert_eq!(p.tique(10_000), Acao::Pingar);
        assert_eq!(p.tique(15_000), Acao::Pingar);
        assert_eq!(p.tique(20_000), Acao::Falhar(Motivo::SemPong));
    }

    #[test]
    fn fila_sem_teto_enquanto_as_operacoes_da_frente_terminam() {
        // Duzentos segundos na fila, com operações curtas indo e voltando (0 = parado, 4 s = rodando):
        // nenhum teto de espera, só o limite de uma operação parada.
        let mut p = Acompanhamento::novo(0, 15_000);
        for k in 1..=40u64 {
            let agora = k * 5_000;
            let ocupado = if k % 2 == 0 { 0 } else { 4_000 };
            assert_eq!(p.pong(ocupado, LIMITE), Acao::Esperar, "tique {agora}");
            assert_eq!(p.tique(agora), Acao::Pingar, "tique {agora}");
        }
    }

    #[test]
    fn operacao_parada_passa_do_limite_e_falha_o_pedido_da_fila() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(
            p.pong(LIMITE, LIMITE),
            Acao::Esperar,
            "no limite ainda espera"
        );
        assert_eq!(p.pong(LIMITE + 1, LIMITE), Acao::Falhar(Motivo::Parado));
    }

    #[test]
    fn limite_de_teste_encurta_so_o_que_o_pong_disser() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.pong(3_001, 3_000), Acao::Falhar(Motivo::Parado));
    }

    #[test]
    fn o_prazo_so_conta_depois_de_comecar_e_nao_o_tempo_na_fila() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(p.pong(0, LIMITE), Acao::Esperar);
        assert_eq!(p.tique(10_000), Acao::Pingar);
        assert_eq!(p.pong(0, LIMITE), Acao::Esperar);
        p.comecou(18_000);
        assert_eq!(p.tique(20_000), Acao::Esperar);
        assert_eq!(p.tique(25_000), Acao::Esperar);
        assert_eq!(p.tique(30_000), Acao::Esperar);
        assert_eq!(p.tique(33_000), Acao::Falhar(Motivo::PrazoVencido));
    }

    #[test]
    fn prazo_vence_no_limite_exato_depois_de_comecar() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(p.pong(0, LIMITE), Acao::Esperar);
        p.comecou(6_000);
        assert_eq!(p.tique(10_000), Acao::Esperar);
        // 15 s contados do início (6_000): em 20_000 (14 s) ainda não venceu; em 21_000 (15 s) venceu.
        assert_eq!(p.tique(15_000), Acao::Esperar);
        assert_eq!(p.tique(20_000), Acao::Esperar);
        assert_eq!(p.tique(21_000), Acao::Falhar(Motivo::PrazoVencido));
    }

    #[test]
    fn suspensao_recomeca_a_contagem_do_prazo() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        p.comecou(6_000);
        // 21 s entre dois tiques: a aba dormiu. Sem a regra, 26_000 - 6_000 venceria o prazo.
        assert_eq!(p.tique(26_000), Acao::Esperar);
        assert_eq!(p.tique(31_000), Acao::Esperar);
        assert_eq!(p.tique(41_000), Acao::Falhar(Motivo::PrazoVencido));
    }

    #[test]
    fn suspensao_recomeca_a_contagem_do_ping_e_do_sem_pong() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        // Sem a regra, 25_000 - 0 daria SemPong. Com ela, a contagem recomeça aqui.
        assert_eq!(p.tique(25_000), Acao::Esperar);
        assert_eq!(p.tique(30_000), Acao::Pingar);
        assert_eq!(p.tique(40_000), Acao::Falhar(Motivo::SemPong));
    }

    #[test]
    fn dobro_exato_do_intervalo_nao_e_suspensao() {
        let mut p = Acompanhamento::novo(0, 15_000);
        // Exatamente 10 s entre tiques não é suspensão: o ping sai em 10 s e o sem-pong vence em 20 s.
        assert_eq!(p.tique(10_000), Acao::Pingar);
        assert_eq!(p.tique(20_000), Acao::Falhar(Motivo::SemPong));
    }

    #[test]
    fn relogio_que_volta_conta_como_suspensao() {
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        p.comecou(40_000);
        assert_eq!(p.tique(45_000), Acao::Esperar);
        // O relógio voltou 30 s (de 45_000 para 15_000): é a suspensão de outro jeito. A contagem
        // recomeça aqui (15_000), e não em 40_000: sem a regra, o prazo não venceria antes de 55_000.
        assert_eq!(p.tique(15_000), Acao::Esperar);
        assert_eq!(p.tique(20_000), Acao::Esperar);
        assert_eq!(p.tique(25_000), Acao::Esperar);
        assert_eq!(p.tique(30_000), Acao::Falhar(Motivo::PrazoVencido));
    }

    #[test]
    fn pong_atrasado_depois_de_comecar_nao_falha_o_pedido() {
        let mut p = Acompanhamento::novo(0, 15_000);
        p.comecou(1_000);
        assert_eq!(p.pong(LIMITE + 5, LIMITE), Acao::Esperar);
    }

    #[test]
    fn sem_pong_nao_pula_um_tique_quando_o_intervalo_oscila() {
        // O ping sai em 5_001 e o tique seguinte cai em 15_000: são 9_999 ms, menos que os 10 s. Com a
        // folga, o sem-pong vence neste tique, e não no de 20 s.
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_001), Acao::Pingar);
        assert_eq!(p.tique(10_000), Acao::Pingar);
        assert_eq!(p.tique(15_000), Acao::Falhar(Motivo::SemPong));
    }

    #[test]
    fn sem_pong_nao_falha_com_9_499_ms_depois_do_ping() {
        // A folga é de meio segundo: 9_499 ms depois do ping ainda é Pingar.
        let mut p = Acompanhamento::novo(0, 15_000);
        assert_eq!(p.tique(5_000), Acao::Pingar);
        assert_eq!(p.tique(14_499), Acao::Pingar);
    }
}
