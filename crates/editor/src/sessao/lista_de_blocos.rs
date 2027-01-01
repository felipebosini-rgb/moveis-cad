//! A lista de blocos do painel "Modelo do arquiteto": as linhas que a tela mostra, sobre o índice da
//! remessa aberta e as marcas dela. As regras puras estão em `crate::blocos_do_arquiteto`. Também o
//! desenho por linhas (a caixa de cada bloco marcado e do escolhido) e o realce dos triângulos do
//! bloco escolhido, na vista 3D.

use std::sync::Arc;

use modelo::{BlocoDoArquiteto, Id, Remessa};
use vista3d::{CenaVista, Destaque3d, Linha3d, PlanoDeCorte, ReferenciaObjeto};

use super::Sessao;
use super::edicao_livre::partes_que_ficam;
use crate::blocos_do_arquiteto::{FiltroDosBlocos, LinhaDeBloco, bloco_do_no, linhas};

/// A cor da caixa de um bloco marcado: verde, opaca.
pub const COR_DO_BLOCO_MARCADO: [u8; 4] = [22, 163, 74, 255];

/// Acima deste número de triângulos (só os das peças do bloco escolhido e dos descendentes, antes do corte),
/// o realce não sai: fica só a caixa. A lista vai inteira para a placa a cada quadro: 3 MB nesse teto.
const LIMITE_DE_TRIANGULOS_DO_REALCE: usize = 50_000;

/// A cor do realce do bloco escolhido: a da seleção, meio transparente.
const ALFA_DO_REALCE: u8 = 90;

#[cfg(test)]
thread_local! {
    /// Quantas vezes a busca do realce rodou nesta thread (só no teste).
    static MONTAGENS_DO_REALCE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Conta uma busca do realce (só no teste).
#[cfg(test)]
fn contar_montagem() {
    MONTAGENS_DO_REALCE.with(|n| n.set(n.get() + 1));
}

#[cfg(not(test))]
fn contar_montagem() {}

/// Quantas vezes a busca do realce rodou nesta thread.
#[cfg(test)]
fn montagens_do_realce() -> u32 {
    MONTAGENS_DO_REALCE.with(|n| n.get())
}

/// O realce guardado do bloco escolhido, com a chave que diz quando ele vale: a remessa, o bloco, a
/// versão da cena e o corte. A câmera não entra na chave.
#[derive(Debug)]
pub(super) struct RealceDoBloco {
    remessa: Id<Remessa>,
    bloco: u32,
    versao: u64,
    corte: Option<PlanoDeCorte>,
    /// `None` guardado: o bloco passou do teto, ou a malha não está na cena. O quadro seguinte não refaz a busca.
    lista: Option<Arc<Vec<Destaque3d>>>,
}

impl Sessao {
    /// As linhas da lista do painel aberto, com o filtro. Vazia com o painel fechado ou sem índice
    /// lido. A lista parte do nível inicial do índice, como em `crate::blocos_do_arquiteto::linhas`.
    pub fn linhas_dos_blocos(&self, filtro: &FiltroDosBlocos<'_>) -> Vec<LinhaDeBloco> {
        let Some(aberto) = self.blocos_abertos.as_deref() else {
            return Vec::new();
        };
        let Some(indice) = self.indice_da_remessa(aberto.remessa) else {
            return Vec::new();
        };
        let Some(remessa) = self.projeto.remessas().obter(aberto.remessa) else {
            return Vec::new();
        };
        linhas(
            indice,
            &aberto.geometria,
            &remessa.blocos_da_marcenaria,
            self.escolhido_em_vigor(),
            filtro,
        )
    }

    /// As linhas do desenho dos blocos: 12 por caixa, para cada bloco marcado (menos o escolhido) em
    /// verde, e por último a do escolhido, na cor da seleção. A caixa está no sistema do arquivo: um
    /// ponto `p` dela vai para a obra como `posição da malha na obra` aplicada a `p - deslocamento`.
    /// Vazia com o painel fechado, sem malha ou índice, ou se a malha não está na cena (modelo
    /// escondido, Realista). Não usa o encaixe da remessa: a malha é a que a cena usa. Percorre só os
    /// blocos marcados, e as caixas vêm da geometria guardada no painel.
    pub(crate) fn linhas_dos_blocos_no_desenho(&self) -> Vec<Linha3d> {
        let Some(aberto) = self.blocos_abertos.as_deref() else {
            return Vec::new();
        };
        if aberto.geometria.caixas.is_empty() {
            return Vec::new();
        }
        let Some(remessa) = self.projeto.remessas().obter(aberto.remessa) else {
            return Vec::new();
        };
        let Some(malha_id) = remessa.malha else {
            return Vec::new();
        };
        let Some(malha) = self.projeto.malhas().obter(malha_id) else {
            return Vec::new();
        };
        let Some(cena) = self.cena.as_deref() else {
            return Vec::new();
        };
        if !malha_na_cena(cena, malha_id) {
            return Vec::new();
        }
        let posicao = self.projeto.posicao_da_malha_na_obra(malha);
        let d = remessa.deslocamento;
        let na_obra = |caixa: &[[f64; 3]; 8]| {
            caixa.map(|c| posicao.aplicar([c[0] - d.x, c[1] - d.y, c[2] - d.z]))
        };
        let escolhido = self.escolhido_em_vigor();
        let geometria = &aberto.geometria;
        let mut linhas = Vec::new();
        for &i in &remessa.blocos_da_marcenaria {
            if Some(i) == escolhido {
                continue;
            }
            if let Some(caixa) = geometria.caixas.get(i as usize) {
                linhas.extend(linhas_da_caixa(&na_obra(caixa), COR_DO_BLOCO_MARCADO));
            }
        }
        if let Some(caixa) = escolhido.and_then(|e| geometria.caixas.get(e as usize)) {
            let c = vista3d::COR_DO_CONTORNO_DE_SELECAO;
            linhas.extend(linhas_da_caixa(&na_obra(caixa), [c[0], c[1], c[2], 255]));
        }
        linhas
    }

    /// Os triângulos do bloco escolhido (e dos descendentes dele), na cor da seleção com alfa
    /// `ALFA_DO_REALCE`, cortados pelo corte. Sem escolhido em vigor, painel fechado ou malha fora da cena:
    /// `None`. Acima de `LIMITE_DE_TRIANGULOS_DO_REALCE` triângulos, `None` (fica só a caixa). Não
    /// afasta o triângulo: o desenho já o puxa para a câmera. Refaz-se só quando a chave muda; o `None`
    /// também fica guardado com a chave, e o quadro seguinte não refaz a busca.
    pub(super) fn destaques_do_bloco(&mut self) -> Option<Arc<Vec<Destaque3d>>> {
        let (remessa, bloco) = {
            let aberto = self.blocos_abertos.as_deref()?;
            (aberto.remessa, self.escolhido_em_vigor()?)
        };
        let versao = self.versao_da_cena();
        let corte = self.corte_3d();
        if let Some(guardado) = self.destaques_do_bloco.as_deref()
            && guardado.remessa == remessa
            && guardado.bloco == bloco
            && guardado.versao == versao
            && guardado.corte == corte
        {
            return guardado.lista.clone();
        }
        contar_montagem();
        let lista = self.lista_do_realce(remessa, bloco, &corte).map(Arc::new);
        self.destaques_do_bloco = Some(Box::new(RealceDoBloco {
            remessa,
            bloco,
            versao,
            corte,
            lista: lista.clone(),
        }));
        lista
    }

    /// A lista do realce do bloco na remessa, já cortada. `None` se a remessa não tem malha na cena ou
    /// índice, ou se as peças do bloco passam de `LIMITE_DE_TRIANGULOS_DO_REALCE` triângulos.
    fn lista_do_realce(
        &mut self,
        remessa: Id<Remessa>,
        bloco: u32,
        corte: &Option<PlanoDeCorte>,
    ) -> Option<Vec<Destaque3d>> {
        let malha_id = self.projeto.remessas().obter(remessa)?.malha?;
        let indice = Arc::clone(self.indice_da_remessa(remessa)?);
        let cena = self.cena();
        let o = cena.objetos.iter().find(
            |o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha } if malha == malha_id),
        )?;
        let no_bloco = descendentes_e_o_proprio(&indice.blocos, bloco);
        let do_bloco: Vec<bool> = o
            .pecas
            .iter()
            .map(|p| {
                bloco_do_no(&indice, p.no)
                    .is_some_and(|b| no_bloco.get(b as usize).copied().unwrap_or(false))
            })
            .collect();
        let pecas = o
            .pecas
            .iter()
            .zip(&do_bloco)
            .map(|(p, &d)| (d, (p.triangulos.end - p.triangulos.start) as usize));
        if !cabe_no_realce(pecas) {
            return None;
        }
        let c = vista3d::COR_DO_CONTORNO_DE_SELECAO;
        let cor = [c[0], c[1], c[2], ALFA_DO_REALCE];
        let mut lista = Vec::new();
        for (peca, &d) in o.pecas.iter().zip(&do_bloco) {
            if !d {
                continue;
            }
            for i in peca.triangulos.clone() {
                let [a, b, c3] = o.malha.vertices_do_triangulo(i as usize);
                for v in partes_que_ficam([a, b, c3], corte) {
                    lista.push(Destaque3d {
                        a: v[0],
                        b: v[1],
                        c: v[2],
                        cor,
                    });
                }
            }
        }
        Some(lista)
    }
}

/// Se o realce cabe: a soma dos triângulos das peças do bloco escolhido (e dos descendentes) não passa de
/// `LIMITE_DE_TRIANGULOS_DO_REALCE`. Cada item é (se a peça é do bloco, quantos triângulos ela tem); peça de
/// fora do bloco não conta.
fn cabe_no_realce(pecas: impl Iterator<Item = (bool, usize)>) -> bool {
    let total: usize = pecas.filter(|(d, _)| *d).map(|(_, n)| n).sum();
    total <= LIMITE_DE_TRIANGULOS_DO_REALCE
}

/// Se a malha (de remessa) é objeto da cena.
fn malha_na_cena(cena: &CenaVista, malha: Id<modelo::ObjetoMalha>) -> bool {
    cena.objetos
        .iter()
        .any(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
}

/// As 12 arestas de uma caixa orientada: pares de cantos cujos números diferem em um bit só. Sai uma
/// vez cada aresta, na cor dada.
fn linhas_da_caixa(cantos: &[[f64; 3]; 8], cor: [u8; 4]) -> Vec<Linha3d> {
    let mut linhas = Vec::with_capacity(12);
    for i in 0..8usize {
        for bit in [1usize, 2, 4] {
            if i & bit == 0 {
                linhas.push(Linha3d {
                    a: cantos[i],
                    b: cantos[i | bit],
                    cor,
                });
            }
        }
    }
    linhas
}

/// Quais blocos são o escolhido ou descendentes dele. Uma passada no vetor (o pai vem antes do filho).
fn descendentes_e_o_proprio(blocos: &[BlocoDoArquiteto], escolhido: u32) -> Vec<bool> {
    let mut no_bloco = vec![false; blocos.len()];
    if let Some(marca) = no_bloco.get_mut(escolhido as usize) {
        *marca = true;
    }
    for i in (escolhido as usize + 1)..blocos.len() {
        let dentro = blocos[i]
            .pai
            .is_some_and(|p| no_bloco.get(p as usize).copied().unwrap_or(false));
        no_bloco[i] = dentro;
    }
    no_bloco
}

#[cfg(test)]
mod testes {
    use super::{cabe_no_realce, montagens_do_realce};
    use crate::{DadosDaRemessa, Sessao};
    use importador::recursos::SemRecursos;
    use modelo::{Id, Remessa};

    /// Um OBJ com o bloco `Grosso` (`n` caixas de 600 x 600 x 720 mm, numa grade de 65 colunas com passo de
    /// 700 mm) e o bloco `Pequeno` (uma caixa, longe da grade). Dados inventados, em milímetros.
    fn obj_grosso_e_pequeno(n: usize) -> String {
        let mut texto = String::from("o Grosso\n");
        for i in 0..n {
            let (dx, dy) = (((i % 65) * 700) as f64, ((i / 65) * 700) as f64);
            caixa_obj(&mut texto, dx, dy, 8 * i);
        }
        texto.push_str("o Pequeno\n");
        caixa_obj(&mut texto, -5000.0, 0.0, 8 * n);
        texto
    }

    /// Uma caixa de 8 vértices e 6 faces; `base` é o número de vértices que vêm antes no arquivo.
    fn caixa_obj(texto: &mut String, x: f64, y: f64, base: usize) {
        let cantos = [
            (0.0, 0.0, 0.0),
            (600.0, 0.0, 0.0),
            (600.0, 600.0, 0.0),
            (0.0, 600.0, 0.0),
            (0.0, 0.0, 720.0),
            (600.0, 0.0, 720.0),
            (600.0, 600.0, 720.0),
            (0.0, 600.0, 720.0),
        ];
        for (px, py, pz) in cantos {
            texto.push_str(&format!("v {} {} {}\n", x + px, y + py, pz));
        }
        for face in [
            [1, 2, 3, 4],
            [5, 8, 7, 6],
            [1, 5, 6, 2],
            [2, 6, 7, 3],
            [3, 7, 8, 4],
            [4, 8, 5, 1],
        ] {
            let ids: Vec<String> = face.iter().map(|n| (n + base).to_string()).collect();
            texto.push_str(&format!("f {}\n", ids.join(" ")));
        }
    }

    fn bloco_com_nome(s: &Sessao, r: Id<Remessa>, nome: &str) -> u32 {
        s.indice_da_remessa(r)
            .expect("índice da remessa")
            .blocos
            .iter()
            .position(|b| b.nome == nome)
            .unwrap_or_else(|| panic!("bloco {nome} no índice")) as u32
    }

    /// Bloco acima do teto: a busca roda uma vez, e as chamadas seguintes leem o que ficou guardado (o
    /// `None` também). Trocar de bloco, ou mudar a cena, faz a busca rodar de novo.
    #[test]
    fn realce_acima_do_teto_busca_uma_vez_e_refaz_so_quando_a_chave_muda() {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 700.0);
        s.definir_elevacao_da_camera(90.0);
        let dados = DadosDaRemessa {
            data: "2027-01-01".into(),
            de_quem: "Escritório Exemplo".into(),
            observacao: String::new(),
        };
        // 4 167 caixas de 12 triângulos: 50 004 triângulos, acima do teto de 50 000.
        let obj = obj_grosso_e_pequeno(4_167);
        let imp = s
            .preparar_importacao(obj.as_bytes(), "arquiteto.obj", &SemRecursos)
            .expect("preparar");
        let r = s
            .confirmar_importacao_do_arquiteto(&imp, &dados)
            .expect("importar do arquiteto")
            .remessa
            .expect("remessa criada");
        s.enquadrar_tudo();
        assert!(s.abrir_blocos(r));
        let grosso = bloco_com_nome(&s, r, "Grosso");
        let pequeno = bloco_com_nome(&s, r, "Pequeno");

        assert!(s.escolher_bloco(grosso));
        let antes = montagens_do_realce();
        assert!(
            s.destaques_do_bloco().is_none(),
            "acima do teto não há realce"
        );
        assert!(
            s.destaques_do_bloco().is_none(),
            "e o quadro seguinte também não"
        );
        assert_eq!(
            montagens_do_realce() - antes,
            1,
            "duas chamadas com o mesmo bloco acima do teto montam uma vez"
        );

        assert!(s.escolher_bloco(pequeno));
        let antes = montagens_do_realce();
        assert!(
            s.destaques_do_bloco().is_some(),
            "o bloco pequeno tem realce"
        );
        assert_eq!(
            montagens_do_realce() - antes,
            1,
            "trocar de bloco monta de novo"
        );

        assert!(s.escolher_bloco(grosso));
        let antes = montagens_do_realce();
        assert!(s.destaques_do_bloco().is_none());
        assert_eq!(
            montagens_do_realce() - antes,
            1,
            "voltar ao bloco grosso monta de novo"
        );

        s.travar_do_arquiteto(r)
            .expect("travar muda a versão da cena");
        let antes = montagens_do_realce();
        assert!(s.destaques_do_bloco().is_none());
        assert_eq!(
            montagens_do_realce() - antes,
            1,
            "mudar a cena monta de novo"
        );
    }

    #[test]
    fn cinquenta_mil_triangulos_do_bloco_cabem_e_um_a_mais_nao() {
        assert!(cabe_no_realce([(true, 50_000)].into_iter()));
        assert!(!cabe_no_realce([(true, 50_001)].into_iter()));
    }

    #[test]
    fn a_soma_das_pecas_do_bloco_conta_inteira() {
        assert!(!cabe_no_realce(
            [(true, 25_000), (true, 25_001)].into_iter()
        ));
        assert!(cabe_no_realce([(true, 25_000), (true, 25_000)].into_iter()));
    }

    #[test]
    fn peca_de_fora_do_bloco_nao_conta() {
        assert!(cabe_no_realce(
            [(false, 5_000_000), (true, 50_000)].into_iter()
        ));
        assert!(cabe_no_realce([(false, 5_000_000)].into_iter()));
    }

    #[test]
    fn sem_pecas_cabe() {
        assert!(cabe_no_realce(std::iter::empty()));
    }
}
