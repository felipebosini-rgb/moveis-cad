//! A vista 2D do corte 3D na sessão: o pedido (com a cena e o plano da vista 3D, na hora do pedido) e a gravação
//! do resultado como desenho 2D próprio do projeto. A vista não é regerada a cada mudança: é um desenho, como
//! qualquer outro, que se edita depois (cotas, textos).

use cad2d::vistas::preparar_desenho_da_vista;
use modelo::{Desenho2D, DonoDesenho, Id};
use vista_corte::{ESCALA_MAXIMA, OpcoesCorte, VistaDeCorte};

use super::Sessao;
use crate::abas::Aba;
use crate::pedido_de_corte::{PedidoDeVistaDeCorte, malhas_da_cena, plano_do_corte};
use crate::planta::QueMostrar;

/// O nome do passo de desfazer da gravação da vista.
const PASSO_DA_VISTA_DE_CORTE: &str = "Gerar vista 2D do corte 3D";

impl Sessao {
    /// O pedido da vista 2D do corte 3D, com a escala e as ocultas dadas, para calcular fora da janela. Recusa com
    /// o corte 3D desligado, com a escala fora de 1 a 1000 e com o projeto só para leitura (o desenho não teria
    /// onde ser guardado). `data_hora` vai no nome: "Corte 3D (data_hora)".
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
        let Some(corte) = self.corte_3d else {
            return Err("Ligue o corte 3D antes de gerar a vista 2D.".into());
        };
        if !(1..=ESCALA_MAXIMA).contains(&escala) {
            return Err(format!(
                "A escala 1:{escala} não existe: use de 1:1 a 1:{ESCALA_MAXIMA}."
            ));
        }
        let plano = plano_do_corte(&corte)
            .ok_or_else(|| "O plano de corte não tem uma normal válida.".to_owned())?;
        let cena = self.cena();
        Ok(PedidoDeVistaDeCorte {
            malhas: malhas_da_cena(&cena),
            plano,
            opcoes: OpcoesCorte {
                escala,
                beyond,
                data_hora: data_hora.to_owned(),
                ..OpcoesCorte::default()
            },
        })
    }

    /// Guarda a vista do corte como desenho 2D próprio do projeto (num só passo de desfazer), com o estilo de cota
    /// da escala dela, e abre esse desenho na Planta. Devolve o identificador do desenho e os avisos da vista (teto
    /// de entidades), para a janela mostrar.
    pub fn guardar_vista_de_corte(
        &mut self,
        vista: VistaDeCorte,
        escala: u32,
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
        let mut documento = vista.documento;
        preparar_desenho_da_vista(&mut documento, escala);
        let (id, registro) = self
            .projeto
            .transacao(PASSO_DA_VISTA_DE_CORTE, |tx| {
                Ok(tx.inserir(Desenho2D {
                    dono: DonoDesenho::Projeto,
                    nome,
                    documento,
                }))
            })
            .map_err(|erro| erro.to_string())?;
        self.registrar_passo(registro);
        self.planta_com(|planta, _| {
            planta.mostrar(QueMostrar::Desenho);
            planta.escolher_desenho(Some(id));
        });
        self.abas_mut().selecionar(Aba::Planta);
        Ok((id, avisos))
    }
}
