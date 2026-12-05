//! O redesenho das cotas que uma edição marcou, com volta ao estado anterior se não der.
//!
//! [`crate::documento::atualizar_cotas`] refaz **todas** as cotas marcadas do documento e não diz
//! qual falhou; a edição precisa saber (uma cota que não se redesenha faz a edição inteira ser
//! recusada, "tudo ou nada", como no programa original). Por isso aqui se chama o mesmo gancho em
//! lote ([`Ganchos::redesenhar_cotas_avisando`], o que `atualizar_cotas` usa) só para as cotas da
//! edição, e a [`Salvaguarda`] guarda o que o redesenho pode mexer para voltar tudo se alguma
//! falhar: as cotas, os blocos `*D` delas, a lista de blocos (o redesenho acrescenta blocos no
//! fim) e as camadas (ele cria a `Defpoints` e muda o `imprime` dela).

use modelo::{Bloco, Camada, Cota, Documento2D, Entidade2D, Forma2D, Id};

use crate::documento::{Ganchos, ResultadoDoGancho};
use crate::indice::IndiceEntidades;

/// O que o redesenho de uma cota pode mexer, guardado antes da edição.
pub(crate) struct Salvaguarda {
    camadas: Vec<Camada>,
    total_de_blocos: usize,
    /// Posição e conteúdo dos blocos das cotas (um por bloco, sem repetir).
    blocos: Vec<(usize, Bloco)>,
    cotas: Vec<(Id<Entidade2D>, Cota)>,
}

impl Salvaguarda {
    /// Guarda as cotas `ids` (as que não existem ficam de fora) e os blocos delas.
    pub(crate) fn de(
        documento: &Documento2D,
        indice: &IndiceEntidades,
        ids: &[Id<Entidade2D>],
    ) -> Self {
        let mut s = Salvaguarda {
            camadas: documento.camadas.clone(),
            total_de_blocos: documento.blocos.len(),
            blocos: Vec::new(),
            cotas: Vec::new(),
        };
        for &id in ids {
            let Some(c) = indice.cota(documento, id) else {
                continue;
            };
            s.cotas.push((id, c.clone()));
            let posicao = documento
                .blocos
                .iter()
                .position(|b| b.nome.eq_ignore_ascii_case(&c.nome_bloco));
            if let Some(k) = posicao
                && !s.blocos.iter().any(|(p, _)| *p == k)
            {
                s.blocos.push((k, documento.blocos[k].clone()));
            }
        }
        s
    }

    /// Volta o documento ao estado guardado (o das cotas, dos blocos delas, da lista de blocos e
    /// das camadas).
    pub(crate) fn restaurar(self, documento: &mut Documento2D) {
        documento.blocos.truncate(self.total_de_blocos);
        for (k, b) in self.blocos {
            if let Some(destino) = documento.blocos.get_mut(k) {
                *destino = b;
            }
        }
        documento.camadas = self.camadas;
        let indice = IndiceEntidades::novo(documento);
        for (id, c) in self.cotas {
            if let Some(destino) = indice.cota_mut(documento, id) {
                *destino = c;
            }
        }
    }
}

/// O resultado do redesenho de uma cota, na ordem dos `Id`s pedidos.
pub(crate) struct Redesenho {
    pub resultados: Vec<ResultadoDoGancho>,
}

impl Redesenho {
    /// Todas as cotas foram refeitas?
    pub(crate) fn todas_feitas(&self) -> bool {
        self.resultados.iter().all(|r| r.feito)
    }

    /// Os avisos do desenho, sem repetir.
    pub(crate) fn avisos(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for a in self.resultados.iter().flat_map(|r| r.avisos.iter()) {
            if !v.contains(a) {
                v.push(a.clone());
            }
        }
        v
    }
}

/// Tira a marca das cotas `ids` e as redesenha com os ganchos. Sem a rotina de redesenho nos
/// ganchos ([`Ganchos::redesenha_cotas`]) nenhuma é refeita.
pub(crate) fn redesenhar_cotas_marcadas(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    ganchos: &dyn Ganchos,
) -> Redesenho {
    if ids.is_empty() {
        return Redesenho {
            resultados: Vec::new(),
        };
    }
    let indice = IndiceEntidades::novo(documento);
    for &id in ids {
        if let Some(c) = indice.cota_mut(documento, id) {
            c.desatualizada = false;
        }
    }
    let mut resultados = if ganchos.redesenha_cotas() {
        ganchos.redesenhar_cotas_avisando(documento, ids)
    } else {
        Vec::new()
    };
    // Um gancho que devolve menos resultados que cotas conta o resto como não refeito.
    resultados.resize_with(ids.len(), ResultadoDoGancho::default);
    Redesenho { resultados }
}

/// Quantas cotas e inserções (modelo, folhas e blocos) usam o bloco `nome`, qualquer que seja o
/// nome (sem diferença de maiúsculas ASCII, como o redesenho compara).
pub(crate) fn usos_do_bloco(documento: &Documento2D, nome: &str) -> usize {
    documento
        .listas()
        .flat_map(<[Entidade2D]>::iter)
        .filter(|e| match &e.forma {
            Forma2D::Cota(c) => c.nome_bloco.eq_ignore_ascii_case(nome),
            Forma2D::Insercao(i) => i.nome_bloco.eq_ignore_ascii_case(nome),
            _ => false,
        })
        .count()
}
