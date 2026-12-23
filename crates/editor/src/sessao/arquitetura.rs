//! Ações de arquitetura na sessão (como detectar cômodos pelas paredes).

use std::collections::BTreeSet;

use modelo::{Ambiente, Comodo, Id, Nivel, PontoPlanta, poligono_contido_em};

use super::Sessao;
use crate::movel::ErroEdicao;

fn contornos_equivalentes(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    poligono_contido_em(a, b) && poligono_contido_em(b, a)
}

impl Sessao {
    /// Detecta os cômodos fechados formados pelas paredes ativas (`fase != Fase::Demolir`) de
    /// `ambiente` e os cria em `nivel` numa única transação (um passo no desfazer).
    ///
    /// Cômodos que já existem no mesmo `(ambiente, nivel)` com contorno equivalente não são
    /// duplicados. Devolve os IDs dos cômodos recém-criados.
    pub fn detectar_comodos(
        &mut self,
        ambiente: Id<Ambiente>,
        nivel: Id<Nivel>,
    ) -> Result<Vec<Id<Comodo>>, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        if self.projeto.obter(ambiente).is_none() {
            return Err(ErroEdicao::Projeto(modelo::Erro::ObjetoInexistente {
                objeto: modelo::IdQualquer::de(ambiente),
            }));
        }
        if self.projeto.obter(nivel).is_none() {
            return Err(ErroEdicao::Projeto(modelo::Erro::ObjetoInexistente {
                objeto: modelo::IdQualquer::de(nivel),
            }));
        }

        let contornos = self.projeto.detectar_contornos_de_ambiente(ambiente);
        if contornos.is_empty() {
            self.mensagem = "Nenhum cômodo fechado encontrado nas paredes deste ambiente.".into();
            return Ok(Vec::new());
        }

        let vista = self.projeto.vista();
        let existentes: Vec<&[PontoPlanta]> = vista
            .comodos()
            .iter()
            .filter(|(_, c)| c.nivel == nivel && c.ambiente == Some(ambiente))
            .map(|(_, c)| c.contorno.as_slice())
            .collect();

        let novos_contornos: Vec<Vec<PontoPlanta>> = contornos
            .into_iter()
            .filter(|contorno| {
                !existentes
                    .iter()
                    .any(|ex| contornos_equivalentes(ex, contorno))
            })
            .collect();

        if novos_contornos.is_empty() {
            self.mensagem = "Todos os cômodos detectados já existem neste nível.".into();
            return Ok(Vec::new());
        }

        let mut nomes_usados: BTreeSet<String> = vista
            .comodos()
            .iter()
            .filter(|(_, c)| c.nivel == nivel)
            .map(|(_, c)| c.nome.clone())
            .collect();

        let mut proximo_indice = 1usize;
        let mut a_inserir = Vec::with_capacity(novos_contornos.len());
        for contorno in novos_contornos {
            let nome = loop {
                let candidato = format!("Cômodo {proximo_indice}");
                proximo_indice += 1;
                if nomes_usados.insert(candidato.clone()) {
                    break candidato;
                }
            };
            a_inserir.push(Comodo {
                nome,
                nivel,
                ambiente: Some(ambiente),
                contorno,
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            });
        }

        let (criados, registro) = self
            .projeto
            .transacao("Detectar cômodos pelas paredes", |tx| {
                let mut ids = Vec::with_capacity(a_inserir.len());
                for comodo in a_inserir {
                    ids.push(tx.inserir(comodo));
                }
                Ok(ids)
            })
            .map_err(ErroEdicao::Projeto)?;

        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = if criados.len() == 1 {
            "1 cômodo detectado.".into()
        } else {
            format!("{} cômodos detectados.", criados.len())
        };
        Ok(criados)
    }
}

#[cfg(test)]
mod testes {
    use modelo::{Ambiente, Fase, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto};

    use super::*;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn parede(amb: Id<Ambiente>, a: PontoPlanta, b: PontoPlanta, fase: Fase) -> Parede {
        Parede {
            ambiente: amb,
            nivel: None,
            inicio: a,
            fim: b,
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase,
            etiquetas: Vec::new(),
        }
    }

    fn sessao_com_dois_comodos() -> (Sessao, Id<Ambiente>, Id<Nivel>) {
        let mut projeto = Projeto::novo("Teste");
        let ((amb, nivel), _) = projeto
            .transacao("montar paredes", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Planta".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                for (a, b) in [
                    (pt(0.0, 0.0), pt(6000.0, 0.0)),
                    (pt(6000.0, 0.0), pt(6000.0, 3000.0)),
                    (pt(6000.0, 3000.0), pt(0.0, 3000.0)),
                    (pt(0.0, 3000.0), pt(0.0, 0.0)),
                    (pt(2500.0, 0.0), pt(2500.0, 3000.0)),
                ] {
                    tx.inserir(parede(amb, a, b, Fase::Existente));
                }
                // Parede a demolir não deve dividir o cômodo.
                tx.inserir(parede(
                    amb,
                    pt(4000.0, 0.0),
                    pt(4000.0, 3000.0),
                    Fase::Demolir,
                ));
                Ok((amb, nivel))
            })
            .unwrap();
        (Sessao::com_projeto(projeto), amb, nivel)
    }

    #[test]
    fn detectar_comodos_cria_sem_duplicar_e_suporta_desfazer() {
        let (mut sessao, amb, nivel) = sessao_com_dois_comodos();

        let criados = sessao.detectar_comodos(amb, nivel).unwrap();
        assert_eq!(criados.len(), 2);
        assert_eq!(sessao.projeto().vista().comodos().len(), 2);
        assert_eq!(sessao.mensagem(), "2 cômodos detectados.");

        // Chamar novamente não duplica os cômodos existentes.
        let repetidos = sessao.detectar_comodos(amb, nivel).unwrap();
        assert!(repetidos.is_empty());
        assert_eq!(sessao.projeto().vista().comodos().len(), 2);

        // Desfazer remove os dois cômodos num único passo; refazer os restaura.
        assert!(sessao.pode_desfazer());
        sessao.desfazer().unwrap();
        assert_eq!(sessao.projeto().vista().comodos().len(), 0);
        sessao.refazer().unwrap();
        assert_eq!(sessao.projeto().vista().comodos().len(), 2);
    }

    #[test]
    fn detectar_comodos_em_sessao_somente_leitura_e_recusado() {
        let (mut sessao, amb, nivel) = sessao_com_dois_comodos();
        sessao.definir_somente_leitura(true);
        assert!(matches!(
            sessao.detectar_comodos(amb, nivel),
            Err(ErroEdicao::SomenteLeitura)
        ));
    }

    #[test]
    fn detectar_comodos_recusa_ambiente_ou_nivel_inexistente() {
        let (mut sessao, amb, nivel) = sessao_com_dois_comodos();
        assert!(matches!(
            sessao.detectar_comodos(Id::novo(), nivel),
            Err(ErroEdicao::Projeto(modelo::Erro::ObjetoInexistente { .. }))
        ));
        assert!(matches!(
            sessao.detectar_comodos(amb, Id::novo()),
            Err(ErroEdicao::Projeto(modelo::Erro::ObjetoInexistente { .. }))
        ));
    }
}
