//! O primeiro móvel do cômodo nasce encostado por dentro no canto mais perto (contrato D1). Antes,
//! ele nascia em (0, 0), no eixo da parede: metade dentro dela e fora da elevação. A conta do canto
//! é a de [`Sessao::encaixes_no_canto`]; aqui se escolhe o canto e se grava a posição no mesmo passo
//! de desfazer da inserção, "Inserir <nome>".

use catalogo::CatalogoDaEmpresa;
use modelo::{
    Fase, Id, Medida, Movel, Parede, PontoPlanta, detectar_contornos_de_paredes, ponto_no_poligono,
};

use super::Sessao;
use crate::movel::{ErroEdicao, PedidoDeInsercao, ResultadoDaEdicao};

impl Sessao {
    /// Insere um móvel como [`Sessao::inserir_movel_com_medidas`] e, se ele é o primeiro do ambiente,
    /// leva-o ao canto mais perto. Um passo só de desfazer, "Inserir <nome>". Não leva ao canto se: já
    /// há outro móvel no ambiente; o ambiente não tem parede no próprio nível; nenhum canto serve (com
    /// avisos, com parede marcada para demolir, ou fora do cômodo quando a sala tem contorno fechado).
    /// Nesses casos, o móvel fica onde a inserção de hoje o põe.
    pub fn inserir_primeiro_no_canto(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
    ) -> Result<(Id<Movel>, ResultadoDaEdicao), ErroEdicao> {
        self.sair_do_modo_antes_de_agir();
        self.passo_unico(|s| {
            let (id, resultado) = s.inserir_movel_com_medidas(pedido, catalogo, medidas)?;
            s.levar_ao_canto(id)?;
            Ok((id, resultado))
        })
    }

    /// Grava no móvel a posição do primeiro canto que serve. Não mexe na mensagem da inserção.
    fn levar_ao_canto(&mut self, movel: Id<Movel>) -> Result<(), ErroEdicao> {
        let atual = self
            .projeto
            .obter(movel)
            .cloned()
            .ok_or(ErroEdicao::MovelInexistente)?;
        let ambiente = atual.ambiente;
        let outro_no_ambiente = self
            .projeto
            .moveis()
            .iter()
            .any(|(id, o)| id != movel && o.ambiente == ambiente);
        if outro_no_ambiente {
            return Ok(());
        }
        let Some(amb) = self.projeto.ambientes().obter(ambiente) else {
            return Ok(());
        };
        // Parede própria: do ambiente e do nível dele (sem nível, o mais baixo do projeto).
        let mais_baixo = self.projeto.vista().nivel_mais_baixo();
        let nivel_do_ambiente = amb.nivel.or(mais_baixo);
        let propria = |p: &Parede| {
            p.ambiente == ambiente
                && self.projeto.vista().nivel_da_parede(p).or(mais_baixo) == nivel_do_ambiente
        };
        let eixos: Vec<(PontoPlanta, PontoPlanta)> = self
            .projeto
            .paredes()
            .iter()
            .filter(|(_, p)| propria(p))
            .map(|(_, p)| (p.inicio, p.fim))
            .collect();
        if eixos.is_empty() {
            return Ok(());
        }
        // Com contorno fechado (a sala, até em L), só vale o canto em que o centro de cada trecho cai
        // dentro do mesmo contorno. O centro da caixa inteira não serve: num L ele pode cair no vazio
        // do canto reentrante. As paredes de demolir entram na conta do contorno, mas não valem como canto.
        let contornos = detectar_contornos_de_paredes(&eixos);
        let Some(caixa) = self.caixa_do_encaixe(movel) else {
            return Ok(());
        };
        let centros: Vec<[f64; 3]> = caixa
            .trechos
            .iter()
            .map(|t| [(t.x.0 + t.x.1) / 2.0, (t.y.0 + t.y.1) / 2.0, 0.0])
            .collect();
        let dentro_da_sala = |posicao: &modelo::Transformacao| {
            if contornos.is_empty() {
                return true;
            }
            let pontos: Vec<PontoPlanta> = centros
                .iter()
                .map(|meio| {
                    let p = posicao.aplicar(*meio);
                    PontoPlanta::novo(p[0], p[1])
                })
                .collect();
            contornos
                .iter()
                .any(|c| pontos.iter().all(|p| ponto_no_poligono(*p, c)))
        };
        let valida = |id: Id<Parede>| {
            self.projeto
                .paredes()
                .obter(id)
                .is_some_and(|p| propria(p) && !matches!(p.fase, Fase::Demolir))
        };
        let encaixe = self.encaixes_no_canto(movel).into_iter().find(|e| {
            e.avisos.is_empty()
                && valida(e.parede_do_fundo)
                && valida(e.parede_do_lado)
                && dentro_da_sala(&e.posicao)
        });
        let Some(encaixe) = encaixe else {
            return Ok(());
        };
        let nome_do_passo = format!("Inserir {}", atual.nome);
        let mut novo = atual;
        novo.posicao = encaixe.posicao;
        novo.encostado_em = Some(encaixe.parede_do_fundo);
        let (_, registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                tx.substituir(movel, novo)?;
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        Ok(())
    }
}
