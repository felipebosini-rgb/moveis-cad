//! O corte 3D na sessão: a `Sessao` guarda o `CorteAjustavel` (a regra fica em `corte_ajustavel.rs`, sem a sessão) e
//! dá o `PlanoDeCorte` à vista e à alça. Também tira o painel do corte (direção, posição, faixa, ângulo e lado).
//! Nada disso é gravado no projeto nem na configuração.

use vista3d::PlanoDeCorte;
use vista3d::matematica::{Caixa3, V3};

use super::Sessao;
use super::seta_do_corte::base_da_alca;
use crate::corte_ajustavel::{CorteAjustavel, DirecaoDoCorte};

/// O que o painel do corte mostra, tirado da sessão. A posição e a faixa são contadas a partir do menor ponto da
/// caixa no sentido da seta (ver `CorteAjustavel::posicao`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PainelDoCorte {
    pub ligado: bool,
    pub direcao: DirecaoDoCorte,
    pub posicao: f64,
    pub faixa: Option<(f64, f64)>,
    pub inclinacao: f64,
    pub giro: f64,
    pub invertido: bool,
}

impl Sessao {
    /// O plano de corte da vista 3D, se ligado.
    pub fn corte_3d(&self) -> Option<PlanoDeCorte> {
        self.corte.plano()
    }

    /// A regra do corte ajustável, como está na sessão.
    pub fn corte_ajustavel(&self) -> &CorteAjustavel {
        &self.corte
    }

    /// Cota (mm) do Deitado, o horizontal de corte. Fica guardada mesmo com o corte desligado ou com outra direção
    /// ativa. Enquanto a cota do Deitado não foi escolhida, vale 1500.
    pub fn altura_corte_3d(&self) -> f64 {
        self.corte.altura()
    }

    /// Liga ou desliga o corte na direção atual, com a cota guardada. Ligar com a caixa da cena. Desligar ou ligar
    /// solta o arrasto da alça em curso.
    pub fn alternar_corte_3d(&mut self) {
        self.arrasto_alca_corte = None;
        self.contorno_do_corte.zerar_leve();
        self.contorno_do_corte.soltar_a_barra();
        if self.corte.ligado() {
            self.corte.desligar();
            self.contorno_do_corte.esquecer_o_guardado();
        } else {
            let caixa = self.cena().caixa();
            self.corte.ligar(&caixa);
        }
    }

    /// Troca a cota do Deitado (mm). Recusa valor que não é número finito; devolve se aceitou. Com o Deitado ativo e o
    /// corte ligado, o plano se move na hora.
    pub fn definir_altura_corte_3d(&mut self, mm: f64) -> bool {
        self.arrasto_alca_corte = None;
        self.contorno_do_corte.zerar_leve_fora_da_barra();
        self.corte.definir_altura(mm)
    }

    /// Troca o lado que fica do plano de corte (o que estava retirado volta, e o que ficava some). Solta o arrasto da
    /// alça em curso.
    pub fn inverter_corte_3d(&mut self) {
        self.arrasto_alca_corte = None;
        self.contorno_do_corte.zerar_leve();
        self.contorno_do_corte.soltar_a_barra();
        self.corte.alternar_lado();
    }

    /// Troca a direção do corte. Com o corte desligado, guarda a escolha e não liga. Solta o arrasto da alça em curso.
    pub fn escolher_direcao_do_corte(&mut self, direcao: DirecaoDoCorte) {
        self.arrasto_alca_corte = None;
        self.contorno_do_corte.zerar_leve();
        self.contorno_do_corte.soltar_a_barra();
        let caixa = self.cena().caixa();
        self.corte.escolher_direcao(direcao, &caixa);
    }

    /// Põe o corte na posição `mm` (contada no sentido da seta). Não limita à faixa. Recusa valor que não é finito.
    pub fn definir_posicao_do_corte(&mut self, mm: f64) -> bool {
        self.arrasto_alca_corte = None;
        self.contorno_do_corte.zerar_leve_fora_da_barra();
        let caixa = self.cena().caixa();
        self.corte.definir_posicao(mm, &caixa)
    }

    /// Põe o ângulo do Inclinado e gira o plano em volta do ponto dele mais perto do centro da cena. Só vale com o
    /// Inclinado ativo. No primeiro giro, a âncora é esse ponto; nos seguintes, a regra usa a guardada.
    pub fn definir_angulo_do_corte(&mut self, inclinacao: f64, giro: f64) -> bool {
        self.arrasto_alca_corte = None;
        self.contorno_do_corte.zerar_leve_fora_da_barra();
        let caixa = self.cena().caixa();
        let ancora = self.ancora_do_corte(&caixa);
        self.corte.definir_angulo(inclinacao, giro, ancora)
    }

    /// O que o painel do corte mostra agora. Antes de ligar, a posição e a faixa são as que valerão ao ligar.
    pub fn painel_do_corte(&mut self) -> PainelDoCorte {
        let caixa = self.cena().caixa();
        let corte = &self.corte;
        PainelDoCorte {
            ligado: corte.ligado(),
            direcao: corte.direcao(),
            posicao: corte.posicao(&caixa),
            faixa: corte.faixa_de_posicoes(&caixa),
            inclinacao: corte.inclinacao(),
            giro: corte.giro(),
            invertido: corte.invertido(),
        }
    }

    /// O ponto do plano guardado (mesmo com o corte desligado) mais perto do centro da caixa: a âncora do giro. Com a
    /// caixa vazia não há centro, e não há âncora (`None`): o giro muda só o ângulo.
    fn ancora_do_corte(&self, caixa: &Caixa3) -> Option<V3> {
        if caixa.e_vazia() {
            return None;
        }
        let e = self.corte.eixo();
        let c = self.corte.cota_na(caixa);
        let plano = PlanoDeCorte::novo(e, [e[0] * c, e[1] * c, e[2] * c])?;
        Some(base_da_alca(caixa, &plano))
    }
}
