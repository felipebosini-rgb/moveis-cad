//! A vista 2D do corte 3D na sessão: o pedido (com a cena e o plano da vista 3D, na hora do pedido) e a gravação
//! do resultado como desenho 2D do projeto. A vista não é regerada a cada mudança: é um desenho, como qualquer
//! outro, que se edita depois (cotas, textos).
//!
//! O desenho da vista é de dono `Projeto` com a origem `VistaDeCorte`: o desenho livre da Planta é o outro, de
//! origem `Livre`, e a vista nunca o toma (ver `Planta::desenho_livre`). A Planta abre a vista pelo seletor.

use arquivo::{Limites, ocupacao_json_com_desenho};
use cad2d::vistas::preparar_desenho_da_vista;
use modelo::{Desenho2D, DonoDesenho, Id, OrigemDesenho};
use vista_corte::{ESCALA_MAXIMA, OpcoesCorte, VistaDeCorte};

use super::Sessao;
use crate::abas::Aba;
use crate::pedido_de_corte::{PedidoDeVistaDeCorte, malhas_da_cena, plano_do_corte};

/// O nome do passo de desfazer da gravação da vista.
const PASSO_DA_VISTA_DE_CORTE: &str = "Gerar vista 2D do corte 3D";

/// Um mebibyte, para as mensagens.
const MIB: f64 = (1u64 << 20) as f64;

impl Sessao {
    /// O pedido da vista 2D do corte 3D, com a escala e as ocultas dadas, para calcular fora da janela. Recusa com
    /// o corte 3D desligado, com a escala fora de 1 a 1000, com o projeto só para leitura (o desenho não teria
    /// onde ser guardado) e com a edição de um móvel aberta (a vista sairia só com ele). `data_hora` vai no nome:
    /// "Corte 3D (data_hora)".
    pub fn preparar_vista_de_corte(
        &mut self,
        escala: u32,
        beyond: bool,
        data_hora: &str,
    ) -> Result<PedidoDeVistaDeCorte, String> {
        if self.somente_leitura {
            return Err(
                "O projeto está aberto somente para leitura: a vista 2D não pode ser guardada."
                    .into(),
            );
        }
        if self.edicao_do_movel().is_some() {
            return Err(
                "Feche a edição do móvel antes de gerar a vista 2D: com ela aberta, a vista sairia só com esse móvel."
                    .into(),
            );
        }
        // A cena vem antes do plano: montá-la pode pôr a cota de um corte ligado numa cena vazia.
        let cena = self.cena();
        let Some(corte) = self.corte_3d() else {
            return Err("Ligue o corte 3D antes de gerar a vista 2D.".into());
        };
        if !(1..=ESCALA_MAXIMA).contains(&escala) {
            return Err(format!(
                "A escala 1:{escala} não existe: use de 1:1 a 1:{ESCALA_MAXIMA}."
            ));
        }
        let plano = plano_do_corte(&corte)
            .ok_or_else(|| "O plano de corte não tem uma normal válida.".to_owned())?;
        // A referência do arquiteto fica fora da vista 2D (ela não é peça do corte).
        let malhas = malhas_da_cena(&cena, &self.projeto.malhas_do_arquiteto());
        Ok(PedidoDeVistaDeCorte {
            malhas: malhas.malhas,
            plano,
            opcoes: OpcoesCorte {
                escala,
                beyond,
                data_hora: data_hora.to_owned(),
                ..OpcoesCorte::default()
            },
            ignoradas: malhas.ignoradas,
        })
    }

    /// Guarda a vista do corte como desenho 2D do projeto (num só passo de desfazer), com o estilo de cota da
    /// escala dela. Antes de entrar no projeto, mede o JSON do desenho e do projeto com ele, contra os limites do
    /// `.axarq`: se não cabe, recusa com a conta e não grava nada. O nome repetido ganha " (2)", " (3)"... O desenho
    /// livre da Planta não muda: a vista só aparece na Planta pelo seletor. Devolve o identificador do desenho e os
    /// avisos da vista (teto de entidades, objetos de fora), para a janela mostrar.
    pub fn guardar_vista_de_corte(
        &mut self,
        vista: VistaDeCorte,
        escala: u32,
    ) -> Result<(Id<Desenho2D>, Vec<String>), String> {
        self.guardar_vista_de_corte_com_limites(vista, escala, &Limites::default())
    }

    /// Como [`guardar_vista_de_corte`](Self::guardar_vista_de_corte), com os limites de JSON do `.axarq` dados
    /// (o padrão é `Limites::default()`, o do arquivo de verdade).
    pub fn guardar_vista_de_corte_com_limites(
        &mut self,
        vista: VistaDeCorte,
        escala: u32,
        limites: &Limites,
    ) -> Result<(Id<Desenho2D>, Vec<String>), String> {
        if self.somente_leitura {
            return Err(
                "O projeto está aberto somente para leitura: a vista 2D não pode ser guardada."
                    .into(),
            );
        }
        let avisos = vista
            .vista
            .avisos
            .iter()
            .map(|a| a.mensagem.clone())
            .collect::<Vec<_>>();
        let VistaDeCorte { nome, vista } = vista;
        let entidades = vista.documento.modelo.len();
        let mut documento = vista.documento;
        preparar_desenho_da_vista(&mut documento, escala);
        let desenho = Desenho2D {
            dono: DonoDesenho::Projeto,
            nome: self.nome_livre(&nome),
            documento,
            origem: OrigemDesenho::VistaDeCorte,
        };
        self.conferir_espaco_no_arquivo(&desenho, entidades, limites)?;
        let (id, registro) = self
            .projeto
            .transacao(PASSO_DA_VISTA_DE_CORTE, |tx| Ok(tx.inserir(desenho)))
            .map_err(|erro| erro.to_string())?;
        self.registrar_passo(registro);
        // O desenho livre continua o que era: a vista abre pelo seletor da Planta.
        self.planta_com(|planta, mundo| planta.trocar_desenho(mundo, None));
        self.abas_mut().selecionar(Aba::Planta);
        Ok((id, avisos))
    }

    /// O nome do desenho, com " (2)", " (3)"... se já há um desenho com o mesmo nome no projeto.
    fn nome_livre(&self, nome: &str) -> String {
        let ocupado = |candidato: &str| {
            self.projeto
                .desenhos()
                .iter()
                .any(|(_, d)| d.nome == candidato)
        };
        if !ocupado(nome) {
            return nome.to_owned();
        }
        (2u32..)
            .map(|k| format!("{nome} ({k})"))
            .find(|candidato| !ocupado(candidato))
            .unwrap_or_else(|| nome.to_owned())
    }

    /// Recusa o desenho se ele, ou o projeto com ele, passa dos limites de JSON do `.axarq` (por entrada e no
    /// total). Mede sem gravar: o projeto fica como está quando a recusa sai.
    fn conferir_espaco_no_arquivo(
        &self,
        desenho: &Desenho2D,
        entidades: usize,
        limites: &Limites,
    ) -> Result<(), String> {
        let ocupacao = ocupacao_json_com_desenho(&self.projeto, desenho)
            .map_err(|erro| format!("Não foi possível medir a vista no arquivo: {erro}."))?;
        if ocupacao.desenho > limites.max_entrada_json {
            return Err(format!(
                "A vista tem {entidades} entidades e ocuparia {:.1} MiB no arquivo; um desenho aceita até {:.0} MiB. \
                 Desligue as ocultas tracejadas ou corte um trecho menor do projeto. Nada foi gravado.",
                ocupacao.desenho as f64 / MIB,
                limites.max_entrada_json as f64 / MIB,
            ));
        }
        if ocupacao.total > limites.max_total_json {
            return Err(format!(
                "Não há espaço no arquivo para esta vista: com ela, o projeto teria {:.1} MiB de JSON, e o limite é \
                 {:.0} MiB. Desligue as ocultas tracejadas ou corte um trecho menor do projeto. Nada foi gravado.",
                ocupacao.total as f64 / MIB,
                limites.max_total_json as f64 / MIB,
            ));
        }
        Ok(())
    }
}
