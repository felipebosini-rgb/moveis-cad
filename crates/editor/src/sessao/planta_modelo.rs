//! A planta e o **objeto do modelo**: o que se seleciona e se edita na vista gerada (paredes,
//! aberturas, móveis, estrutura) é o próprio objeto do `Projeto`, o mesmo que a vista 3D mostra.
//!
//! A seleção é a da sessão ([`Sessao::selecao`]): quem seleciona na planta aparece destacado no
//! 3D, e vice-versa. Os testes aqui cobrem a seleção (clique, janela e destaque); a edição do
//! objeto selecionado (apagar, mover, esticar) vem em seguida.

use modelo::{
    Abertura, ApoioDoPonto, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Fase, Id,
    LadoPorta, LadoReferencia, Parede, Ponto, SentidoAbertura,
};

use super::Sessao;
use crate::medida::formatar_mm;
use crate::planta::objeto_do_modelo::{escrever_plano, planejar_troca_de_lado};

/// O centro, em mm (no eixo da parede), do corpo de uma parede de espessura `e` com o lado de
/// referência `lado`: o eixo é a face esquerda (Esquerdo), o meio (Centro) ou a face direita.
fn centro_do_corpo(lado: LadoReferencia, e: f64) -> f64 {
    match lado {
        LadoReferencia::Esquerdo => -e / 2.0,
        LadoReferencia::Centro => 0.0,
        LadoReferencia::Direito => e / 2.0,
    }
}

/// Os campos de uma parede que o painel de propriedades edita.
#[derive(Clone, Debug, PartialEq)]
pub struct PropriedadesDaParede {
    /// Espessura, em mm (maior que zero).
    pub espessura: f64,
    /// Altura, em mm (maior que zero). Aplicar tira a marca "A DEFINIR: altura" da parede.
    pub altura: f64,
    pub lado_referencia: LadoReferencia,
    pub fase: Fase,
}

/// Os campos de uma abertura que o painel de propriedades edita.
#[derive(Clone, Debug, PartialEq)]
pub struct PropriedadesDaAbertura {
    /// Largura, em mm (maior que zero).
    pub largura: f64,
    /// Altura, em mm (maior que zero). Aplicar tira a marca "A DEFINIR: altura" da abertura.
    pub altura: f64,
    /// Altura do chão até a base da abertura, em mm (zero ou mais). Aplicar tira a marca
    /// "A DEFINIR: peitoril" da abertura.
    pub peitoril: f64,
    /// Distância, ao longo da parede, do início da parede até o começo da abertura (zero ou mais).
    pub posicao: f64,
    pub sentido: Option<SentidoAbertura>,
}

/// Tolerância, em mm, para o que cabe ou não cabe numa parede (erro de arredondamento).
const TOLERANCIA_MM: f64 = 0.5;

/// Os campos do painel que estão marcados "A DEFINIR": o valor que está lá é provisório, e o painel
/// mostra a marca ao lado do campo. Uma parede só tem `altura`; uma abertura, `altura` e `peitoril`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CamposADefinir {
    pub altura: bool,
    pub peitoril: bool,
}

fn conferir_medida(nome: &str, valor: f64, minimo: f64) -> Result<(), String> {
    if !valor.is_finite() || valor < minimo {
        return Err(if minimo > 0.0 {
            format!("{nome} precisa ser um número maior que zero.")
        } else {
            format!("{nome} não pode ser negativo.")
        });
    }
    Ok(())
}

impl Sessao {
    /// Os campos de uma parede marcados "A DEFINIR" (sem parede, nenhum).
    pub fn campos_a_definir_da_parede(&self, parede: Id<Parede>) -> CamposADefinir {
        self.projeto
            .paredes()
            .obter(parede)
            .map(|w| self.campos_marcados(&w.etiquetas))
            .unwrap_or_default()
    }

    /// Os campos de uma abertura marcados "A DEFINIR" (sem abertura, nenhum).
    pub fn campos_a_definir_da_abertura(&self, abertura: Id<Abertura>) -> CamposADefinir {
        self.projeto
            .aberturas()
            .obter(abertura)
            .map(|a| self.campos_marcados(&a.etiquetas))
            .unwrap_or_default()
    }

    fn campos_marcados(&self, etiquetas: &[Id<modelo::Etiqueta>]) -> CamposADefinir {
        let nomes: Vec<&str> = self
            .projeto
            .marcas_a_definir(
                etiquetas,
                &[ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL],
            )
            .iter()
            .filter_map(|id| self.projeto.etiquetas().obter(*id))
            .map(|e| e.nome.as_str())
            .collect();
        CamposADefinir {
            altura: nomes.contains(&ETIQUETA_A_DEFINIR_ALTURA),
            peitoril: nomes.contains(&ETIQUETA_A_DEFINIR_PEITORIL),
        }
    }

    /// Os valores de uma parede para o painel (`None` se a parede não existe mais).
    pub fn propriedades_da_parede(&self, parede: Id<Parede>) -> Option<PropriedadesDaParede> {
        self.projeto
            .paredes()
            .obter(parede)
            .map(|w| PropriedadesDaParede {
                espessura: w.espessura,
                altura: w.altura,
                lado_referencia: w.lado_referencia,
                fase: w.fase,
            })
    }

    /// Os valores de uma abertura para o painel (`None` se ela não existe mais).
    pub fn propriedades_da_abertura(
        &self,
        abertura: Id<Abertura>,
    ) -> Option<PropriedadesDaAbertura> {
        self.projeto
            .aberturas()
            .obter(abertura)
            .map(|a| PropriedadesDaAbertura {
                largura: a.largura,
                altura: a.altura,
                peitoril: a.peitoril,
                posicao: a.posicao,
                sentido: a.sentido,
            })
    }

    /// Aplica o painel a uma parede: espessura, altura, lado de referência e fase, numa transação
    /// (um passo de desfazer). Valor inválido não muda nada e a mensagem diz qual.
    pub fn editar_parede(
        &mut self,
        parede: Id<Parede>,
        valores: PropriedadesDaParede,
    ) -> Result<(), String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        let atual = self
            .projeto
            .paredes()
            .obter(parede)
            .ok_or_else(|| "A parede não existe mais.".to_owned())?;
        conferir_medida("A espessura", valores.espessura, f64::MIN_POSITIVE)?;
        conferir_medida("A altura", valores.altura, f64::MIN_POSITIVE)?;
        // R6: a parede não baixa abaixo do topo de uma abertura dela (a regra do ABR). Só a mudança que
        // baixa a parede é conferida: trocar a fase ou outro campo não piora uma abertura que já passava.
        if valores.altura < atual.altura {
            for (_, ab) in self
                .projeto
                .aberturas()
                .iter()
                .filter(|(_, ab)| ab.parede == parede)
            {
                crate::planta::construcao::conferir_topo_da_abertura(
                    ab.peitoril,
                    ab.altura,
                    valores.altura,
                )
                .map_err(|e| format!("A parede ficaria mais baixa que uma abertura dela. {e}"))?;
            }
        }
        // R5: a marca sai só do campo que mudou; o valor provisório que ficou não é confirmado.
        let marcas = if valores.altura != atual.altura {
            self.projeto
                .marcas_a_definir(&atual.etiquetas, &[ETIQUETA_A_DEFINIR_ALTURA])
        } else {
            Vec::new()
        };
        // R7: trocar o lado de referência não move a parede física. O eixo da própria parede anda pela
        // diferença dos centros do corpo, para o corpo ficar onde estava. As ligadas por uma ponta
        // acompanham (a ponta que encosta desliza até o eixo novo); as em T e as colineares não mudam.
        // As tomadas e as portas que apontavam para a referência passam a apontar para a mesma face.
        let lado_mudou = valores.lado_referencia != atual.lado_referencia;
        let andar = if lado_mudou {
            centro_do_corpo(atual.lado_referencia, atual.espessura)
                - centro_do_corpo(valores.lado_referencia, valores.espessura)
        } else {
            0.0
        };
        // A conta e a recusa (uma ligada que ficaria curta demais) saem antes de qualquer mudança.
        let plano = if andar.abs() > 1e-9 {
            Some(planejar_troca_de_lado(&self.projeto, parede, andar)?)
        } else {
            None
        };
        let referencia_antes = atual.lado_referencia != LadoReferencia::Direito;
        let referencia_depois = valores.lado_referencia != LadoReferencia::Direito;
        let inverter = lado_mudou && referencia_antes != referencia_depois;
        let pontos: Vec<Id<Ponto>> = if inverter {
            self.projeto
                .pontos()
                .iter()
                .filter(|(_, p)| {
                    matches!(p.apoio, ApoioDoPonto::Parede { parede: q, .. } if q == parede)
                })
                .map(|(id, _)| id)
                .collect()
        } else {
            Vec::new()
        };
        let portas: Vec<Id<Abertura>> = if inverter {
            self.projeto
                .aberturas()
                .iter()
                .filter(|(_, a)| a.parede == parede && a.sentido.is_some())
                .map(|(id, _)| id)
                .collect()
        } else {
            Vec::new()
        };
        let ((), registro) = self
            .projeto
            .transacao("Editar parede", |tx| {
                if let Some(plano) = &plano {
                    escrever_plano(tx, plano)?;
                }
                for id in &pontos {
                    tx.alterar(*id, |p: &mut Ponto| {
                        if let ApoioDoPonto::Parede {
                            lado_referencia, ..
                        } = &mut p.apoio
                        {
                            *lado_referencia = !*lado_referencia;
                        }
                    })?;
                }
                for id in &portas {
                    tx.alterar(*id, |a: &mut Abertura| {
                        if let Some(s) = a.sentido.as_mut() {
                            s.abre_para_referencia = !s.abre_para_referencia;
                            // A dobradiça também é relativa à referência (cad2d, planta.rs:360): trocada
                            // junto, ela fica no mesmo batente físico e a folha abre para o mesmo lado.
                            s.dobradica = match s.dobradica {
                                LadoPorta::Esquerda => LadoPorta::Direita,
                                LadoPorta::Direita => LadoPorta::Esquerda,
                            };
                        }
                    })?;
                }
                tx.alterar(parede, |w| {
                    w.espessura = valores.espessura;
                    w.altura = valores.altura;
                    w.lado_referencia = valores.lado_referencia;
                    w.fase = valores.fase;
                    w.etiquetas.retain(|e| !marcas.contains(e));
                })
            })
            .map_err(|e| e.to_string())?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = "Parede editada.".to_owned();
        Ok(())
    }

    /// Aplica o painel a uma abertura: largura, altura, peitoril, posição e sentido, numa
    /// transação. A abertura tem de caber na parede (dentro dela e sem se sobrepor a outra da
    /// mesma parede); se não couber, nada muda e a mensagem diz por quê.
    pub fn editar_abertura(
        &mut self,
        abertura: Id<Abertura>,
        valores: PropriedadesDaAbertura,
    ) -> Result<(), String> {
        if self.somente_leitura {
            return Err("O projeto está aberto somente para leitura.".to_owned());
        }
        let atual = self
            .projeto
            .aberturas()
            .obter(abertura)
            .ok_or_else(|| "A abertura não existe mais.".to_owned())?;
        conferir_medida("A largura", valores.largura, f64::MIN_POSITIVE)?;
        conferir_medida("A altura", valores.altura, f64::MIN_POSITIVE)?;
        conferir_medida("O peitoril", valores.peitoril, 0.0)?;
        conferir_medida("A posição", valores.posicao, 0.0)?;
        let parede = self
            .projeto
            .paredes()
            .obter(atual.parede)
            .ok_or_else(|| "A parede da abertura não existe mais.".to_owned())?;
        let comprimento = (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y);
        // R6: a abertura não passa do topo da parede (a regra do ABR). Só a mudança que sobe o topo é
        // conferida: mover a abertura, ou baixar o topo, não piora uma que já passava.
        if valores.peitoril + valores.altura > atual.peitoril + atual.altura {
            crate::planta::construcao::conferir_topo_da_abertura(
                valores.peitoril,
                valores.altura,
                parede.altura,
            )?;
        }
        if valores.posicao + valores.largura > comprimento + TOLERANCIA_MM {
            return Err(format!(
                "A abertura sairia da parede: ela iria de {:.0} a {:.0} mm e a parede tem {:.0} mm.",
                valores.posicao,
                valores.posicao + valores.largura,
                comprimento
            ));
        }
        for (outra_id, outra) in self.projeto.aberturas().iter() {
            if outra_id == abertura || outra.parede != atual.parede {
                continue;
            }
            let sobrepoe = valores.posicao < outra.posicao + outra.largura - TOLERANCIA_MM
                && outra.posicao < valores.posicao + valores.largura - TOLERANCIA_MM;
            if sobrepoe {
                return Err("A abertura sobreporia outra da mesma parede.".to_owned());
            }
        }
        // R5: cada marca sai só do campo que mudou (largura não tira nenhuma).
        let mut do_campo_mudado = Vec::new();
        if valores.altura != atual.altura {
            do_campo_mudado.push(ETIQUETA_A_DEFINIR_ALTURA);
        }
        if valores.peitoril != atual.peitoril {
            do_campo_mudado.push(ETIQUETA_A_DEFINIR_PEITORIL);
        }
        let marcas = self
            .projeto
            .marcas_a_definir(&atual.etiquetas, &do_campo_mudado);
        let ((), registro) = self
            .projeto
            .transacao("Editar abertura", |tx| {
                tx.alterar(abertura, |a| {
                    a.largura = valores.largura;
                    a.altura = valores.altura;
                    a.peitoril = valores.peitoril;
                    a.posicao = valores.posicao;
                    a.sentido = valores.sentido;
                    a.etiquetas.retain(|e| !marcas.contains(e));
                })
            })
            .map_err(|e| e.to_string())?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = "Abertura editada.".to_owned();
        Ok(())
    }

    /// Confirma, sem mudar valor, os campos "A DEFINIR" pedidos de uma abertura (altura, peitoril). Uma transação;
    /// sem marca nos campos pedidos, não grava nada.
    pub fn confirmar_campos_da_abertura(
        &mut self,
        abertura: Id<Abertura>,
        campos: CamposADefinir,
    ) -> Result<(), String> {
        let atual = self
            .projeto
            .aberturas()
            .obter(abertura)
            .ok_or_else(|| "Essa abertura não existe mais.".to_owned())?;
        let marcados = self.campos_a_definir_da_abertura(abertura);
        let sai = CamposADefinir {
            altura: campos.altura && marcados.altura,
            peitoril: campos.peitoril && marcados.peitoril,
        };
        let mut nomes = Vec::new();
        if sai.altura {
            nomes.push(ETIQUETA_A_DEFINIR_ALTURA);
        }
        if sai.peitoril {
            nomes.push(ETIQUETA_A_DEFINIR_PEITORIL);
        }
        let marcas = self.projeto.marcas_a_definir(&atual.etiquetas, &nomes);
        if marcas.is_empty() {
            self.mensagem = "Nada a confirmar nesta abertura.".to_owned();
            return Ok(());
        }
        let mensagem = match (sai.altura, sai.peitoril) {
            (true, true) => format!(
                "Altura e peitoril confirmados: {} e {}.",
                formatar_mm(atual.altura),
                formatar_mm(atual.peitoril)
            ),
            (true, false) => format!("Altura confirmada: {}.", formatar_mm(atual.altura)),
            _ => format!("Peitoril confirmado: {}.", formatar_mm(atual.peitoril)),
        };
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Confirmar valor A DEFINIR", |tx| {
                tx.alterar(abertura, |a| a.etiquetas.retain(|id| !marcas.contains(id)))
            })
        })?;
        self.mensagem = mensagem;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use cad2d::vistas::Escopo;
    use modelo::{
        Abertura, Ambiente, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Fase, Id,
        LadoReferencia, Nivel, Parede, PontoPlanta, Projeto, SentidoAbertura, TipoAbertura,
    };

    use super::CamposADefinir;
    use crate::mouse::Modificadores;
    use crate::planta::QueMostrar;
    use crate::selecao::Item;
    use crate::sessao::Sessao;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// Ponto do desenho (o da planta, em mm).
    fn q(x: f64, y: f64) -> modelo::Ponto2D {
        modelo::Ponto2D { x, y }
    }

    fn parede(amb: Id<Ambiente>, a: PontoPlanta, b: PontoPlanta) -> Parede {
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
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }
    }

    /// Uma sala de 6 m x 3 m com uma janela de 900 mm na parede de baixo (x de 2000 a 2900).
    /// Devolve a sessão, o nível, as paredes (de baixo, de cima) e a janela.
    fn sessao_com_sala_e_janela() -> (Sessao, Id<Nivel>, Id<Parede>, Id<Parede>, Id<Abertura>) {
        let mut projeto = Projeto::novo("Teste");
        let ((nivel, baixo, cima, janela), _) = projeto
            .transacao("sala", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                let baixo = tx.inserir(parede(amb, pt(0.0, 0.0), pt(6000.0, 0.0)));
                let cima = tx.inserir(parede(amb, pt(6000.0, 3000.0), pt(0.0, 3000.0)));
                tx.inserir(parede(amb, pt(0.0, 3000.0), pt(0.0, 0.0)));
                tx.inserir(parede(amb, pt(6000.0, 0.0), pt(6000.0, 3000.0)));
                let janela = tx.inserir(Abertura {
                    parede: baixo,
                    tipo: TipoAbertura::Janela,
                    posicao: 2000.0,
                    largura: 900.0,
                    altura: 1100.0,
                    peitoril: 900.0,
                    sentido: None::<SentidoAbertura>,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok((nivel, baixo, cima, janela))
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
        (s, nivel, baixo, cima, janela)
    }

    #[test]
    fn clicar_na_parede_gerada_seleciona_a_parede_do_modelo() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // A linha de face da parede de baixo, longe da janela.
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Parede(baixo)),
            "a parede clicada devia entrar na seleção da sessão"
        );
    }

    #[test]
    fn clicar_na_janela_gerada_seleciona_a_abertura_do_modelo() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        // A linha do meio da janela (três linhas de janela, a do meio em y = 0).
        s.planta_com(|p, m| p.clicar_em(m, q(2450.0, 0.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Abertura(janela)));
        assert!(!s.selecao().contem(Item::Parede(baixo)));
    }

    #[test]
    fn clicar_no_vazio_limpa_a_selecao_do_modelo() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Parede(baixo)));
        s.planta_com(|p, m| p.clicar_em(m, q(-5000.0, -5000.0), Modificadores::NENHUM));
        assert!(s.selecao().e_vazia());
    }

    #[test]
    fn janela_de_selecao_pega_a_parede_inteira_e_o_cruzamento_pega_o_que_toca() {
        let (mut s, _, baixo, cima, _) = sessao_com_sala_e_janela();
        // Janela (da esquerda para a direita) que cobre a parede de baixo inteira e não a de cima.
        s.planta_com(|p, m| {
            p.arrastar_de_a(
                m,
                q(-200.0, -200.0),
                q(6200.0, 200.0),
                Modificadores::NENHUM,
            )
        });
        assert!(s.selecao().contem(Item::Parede(baixo)));
        assert!(!s.selecao().contem(Item::Parede(cima)));
        // Cruzamento (da direita para a esquerda) que só toca a de cima pega a de cima.
        s.planta_com(|p, m| {
            p.arrastar_de_a(
                m,
                q(6200.0, 2900.0),
                q(5900.0, 3100.0),
                Modificadores::NENHUM,
            )
        });
        assert!(s.selecao().contem(Item::Parede(cima)));
    }

    #[test]
    fn o_objeto_selecionado_no_3d_fica_destacado_na_planta() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        s.selecao.selecionar_so(Item::Parede(baixo));
        let destacadas = s.planta_com(|p, m| p.quadro(m).destacadas_do_modelo.len());
        assert!(
            destacadas > 0,
            "a parede selecionada no 3D devia aparecer destacada na planta"
        );
        s.selecao.limpar();
        let depois = s.planta_com(|p, m| p.quadro(m).destacadas_do_modelo.len());
        assert_eq!(depois, 0);
    }

    /// Quantos passos de desfazer a sessão tem (o que um comando da planta acrescenta).
    fn passos(s: &Sessao) -> usize {
        s.historico().passos_desfazer()
    }

    #[test]
    fn delete_apaga_a_parede_e_as_aberturas_em_um_passo_so_e_o_desfazer_devolve_tudo() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Parede(baixo)));
        let antes = passos(&s);
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(
            !s.projeto().paredes().contem(baixo),
            "a parede selecionada devia sumir"
        );
        assert!(
            !s.projeto().aberturas().contem(janela),
            "a janela da parede devia ir junto, em cascata"
        );
        assert_eq!(passos(&s), antes + 1, "apagar é um passo só de desfazer");
        assert!(!s.selecao().contem(Item::Parede(baixo)));
        s.desfazer();
        assert!(s.projeto().paredes().contem(baixo));
        assert!(s.projeto().aberturas().contem(janela));
    }

    #[test]
    fn delete_apaga_so_a_abertura_selecionada() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(2450.0, 0.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Abertura(janela)));
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(!s.projeto().aberturas().contem(janela));
        assert!(s.projeto().paredes().contem(baixo), "a parede fica");
    }

    #[test]
    fn o_comando_e_apaga_o_objeto_do_modelo_selecionado() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.linha_enter(m, "E"));
        assert!(!s.projeto().paredes().contem(baixo));
    }

    /// Põe uma luminária na pilha de desfazer da sessão, como o "Pôr luminária" do 3D faz (sem o
    /// bloco com laudo, que o teste não precisa).
    fn por_luminaria(s: &mut Sessao) {
        let lum = super::super::quarentena::LuminariaDaCena {
            id: modelo::Uuid::new_v4(),
            nome: "Luminária de teste".to_owned(),
            luz: vista3d::realista::Luz::pontual([0.0, 0.0, 2500.0], 800.0, 3000.0),
            bloco_origem: None,
        };
        s.luminarias.push(lum.clone());
        s.passos_desfazer
            .push(super::super::quarentena::PassoSessao::CriarLuminaria(lum));
        s.passos_refazer.clear();
    }

    #[test]
    fn ctrl_z_na_planta_desfaz_a_luminaria_que_e_o_passo_mais_recente_e_nao_a_parede() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // Passo 1 (planta): apaga a parede.
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(!s.projeto().paredes().contem(baixo));
        // Passo 2 (3D): a luminária, o passo mais recente.
        por_luminaria(&mut s);
        // Ctrl+Z com foco na planta tira a luminária; a parede continua apagada.
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::CtrlZ));
        assert!(
            s.luminarias.is_empty(),
            "a luminária é o passo mais recente"
        );
        assert!(!s.projeto().paredes().contem(baixo));
        // Ctrl+Z de novo tira o apagar da parede, que é o passo do projeto.
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::CtrlZ));
        assert!(s.projeto().paredes().contem(baixo));
    }

    #[test]
    fn desfazer_do_3d_depois_de_passo_da_planta_tira_o_passo_da_planta_primeiro() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // Luminária (3D) primeiro, depois apagar a parede (planta): o mais recente é a parede.
        por_luminaria(&mut s);
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(!s.projeto().paredes().contem(baixo));
        s.desfazer();
        assert!(
            s.projeto().paredes().contem(baixo),
            "o Ctrl+Z do 3D devia desfazer o apagar da parede (o passo mais recente)"
        );
        assert_eq!(
            s.luminarias.len(),
            1,
            "a luminária fica até o próximo Ctrl+Z"
        );
    }

    /// A parede do projeto cujo início está em (x, y) (os cantos da sala de teste são exatos).
    fn parede_que_comeca_em(s: &Sessao, x: f64, y: f64) -> Id<Parede> {
        s.projeto()
            .paredes()
            .iter()
            .find(|(_, w)| (w.inicio.x - x).abs() < 1e-6 && (w.inicio.y - y).abs() < 1e-6)
            .map(|(id, _)| id)
            .expect("parede de teste")
    }

    fn cantos(s: &Sessao, id: Id<Parede>) -> ((f64, f64), (f64, f64)) {
        let w = s.projeto().paredes().obter(id).expect("parede");
        ((w.inicio.x, w.inicio.y), (w.fim.x, w.fim.y))
    }

    #[test]
    fn mover_a_parede_leva_a_parede_inteira_e_as_ligadas_acompanham_nas_pontas() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        let direita = parede_que_comeca_em(&s, 6000.0, 0.0);
        let esquerda_de_cima = parede_que_comeca_em(&s, 0.0, 3000.0);
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.linha_enter(m, "M"));
        s.planta_com(|p, m| p.linha_enter(m, "0,0"));
        s.planta_com(|p, m| p.linha_enter(m, "@0,500"));
        assert_eq!(cantos(&s, baixo), ((0.0, 500.0), (6000.0, 500.0)));
        // As paredes que encostavam nas pontas esticam (sem buraco no canto).
        assert_eq!(cantos(&s, direita).0, (6000.0, 500.0));
        assert_eq!(cantos(&s, esquerda_de_cima).1, (0.0, 500.0));
        // A janela segue a parede: a posição dela, ao longo da parede, não muda.
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().posicao,
            2000.0
        );
    }

    #[test]
    fn mover_a_abertura_projeta_no_eixo_da_parede_e_nao_sai_dela() {
        let (mut s, _, _, _, janela) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(2450.0, 0.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.linha_enter(m, "M"));
        s.planta_com(|p, m| p.linha_enter(m, "2450,0"));
        // O deslocamento tem uma parte perpendicular (300): só a do eixo (-1000) conta.
        s.planta_com(|p, m| p.linha_enter(m, "@-1000,300"));
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().posicao,
            1000.0
        );
        // Um deslocamento que sairia da parede é recusado (R11): a posição não muda, e a linha diz por quê.
        s.planta_com(|p, m| p.clicar_em(m, q(1450.0, 0.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.linha_enter(m, "M"));
        s.planta_com(|p, m| p.linha_enter(m, "1450,0"));
        s.planta_com(|p, m| p.linha_enter(m, "@-5000,0"));
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().posicao,
            1000.0
        );
        assert!(
            s.planta()
                .linha_de_comando()
                .ultimas(4)
                .iter()
                .any(|l| l.contains("sairia da parede")),
            "a recusa devia dizer que a abertura sairia da parede"
        );
    }

    #[test]
    fn esticar_a_ponta_leva_a_parede_ligada_e_recusa_o_que_sairia_da_parede() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        let direita = parede_que_comeca_em(&s, 6000.0, 0.0);
        // O `S` pede uma janela de cruzamento: a que toca só a parede de baixo (não o canto).
        let janela = |s: &mut Sessao| {
            s.planta_com(|p, m| p.linha_enter(m, "S"));
            s.planta_com(|p, m| {
                p.arrastar_de_a(
                    m,
                    q(5700.0, -200.0),
                    q(5500.0, 200.0),
                    Modificadores::NENHUM,
                )
            });
            // Enter termina a seleção e o comando pede o ponto base.
            s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Enter));
        };
        janela(&mut s);
        s.planta_com(|p, m| p.linha_enter(m, "6000,0"));
        s.planta_com(|p, m| p.linha_enter(m, "@500,0"));
        assert_eq!(cantos(&s, baixo), ((0.0, 0.0), (6500.0, 0.0)));
        assert_eq!(cantos(&s, direita).0, (6500.0, 0.0));
        // Encurtar até 500 mm: a janela (de 2000 a 2900) sairia da parede. A operação é recusada.
        janela(&mut s);
        s.planta_com(|p, m| p.linha_enter(m, "6500,0"));
        s.planta_com(|p, m| p.linha_enter(m, "@-6000,0"));
        assert_eq!(
            cantos(&s, baixo),
            ((0.0, 0.0), (6500.0, 0.0)),
            "recusado, nada muda"
        );
    }

    #[test]
    fn o_painel_edita_a_parede_e_tira_a_marca_a_definir_da_altura_na_mesma_transacao() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // A parede leva a marca "A DEFINIR: altura" (veio do padrão do escritório).
        let marca = s
            .projeto
            .transacao("marca", |tx| {
                let marca = tx.inserir(modelo::Etiqueta {
                    nome: modelo::ETIQUETA_A_DEFINIR_ALTURA.to_owned(),
                    cor: [255, 0, 0],
                    visivel: true,
                });
                tx.alterar(baixo, |w| w.etiquetas.push(marca))?;
                Ok(marca)
            })
            .unwrap()
            .0;
        assert!(
            s.projeto()
                .paredes()
                .obter(baixo)
                .unwrap()
                .etiquetas
                .contains(&marca)
        );
        let mut valores = s.propriedades_da_parede(baixo).unwrap();
        valores.espessura = 200.0;
        valores.altura = 2500.0;
        s.editar_parede(baixo, valores).unwrap();
        let w = s.projeto().paredes().obter(baixo).unwrap();
        assert_eq!((w.espessura, w.altura), (200.0, 2500.0));
        assert!(
            !w.etiquetas.contains(&marca),
            "aplicar a altura tira a marca A DEFINIR"
        );
        // Um passo de desfazer devolve a parede e a marca.
        s.desfazer();
        let w = s.projeto().paredes().obter(baixo).unwrap();
        assert_eq!((w.espessura, w.altura), (150.0, 2700.0));
        assert!(w.etiquetas.contains(&marca));
    }

    #[test]
    fn o_painel_recusa_espessura_invalida_e_nao_muda_a_parede() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        let mut valores = s.propriedades_da_parede(baixo).unwrap();
        valores.espessura = 0.0;
        assert!(s.editar_parede(baixo, valores).is_err());
        assert_eq!(s.projeto().paredes().obter(baixo).unwrap().espessura, 150.0);
    }

    #[test]
    fn o_painel_recusa_a_abertura_que_sairia_da_parede_e_a_que_sobrepoe_outra() {
        let (mut s, _, _, _, janela) = sessao_com_sala_e_janela();
        let mut valores = s.propriedades_da_abertura(janela).unwrap();
        valores.posicao = 5500.0; // 5500 + 900 passa dos 6000 mm da parede
        let erro = s.editar_abertura(janela, valores.clone()).unwrap_err();
        assert!(erro.contains("sairia da parede"), "{erro}");
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().posicao,
            2000.0
        );

        // R13: a sobreposição é conferida de fato. Uma segunda janela em 4000 a 4900; a primeira
        // indo para 3500 (3500 a 4400) cruza a segunda e é recusada, e nada muda.
        let baixo = s.projeto().aberturas().obter(janela).unwrap().parede;
        s.projeto
            .transacao("outra janela", |tx| {
                tx.inserir(Abertura {
                    parede: baixo,
                    tipo: TipoAbertura::Janela,
                    posicao: 4000.0,
                    largura: 900.0,
                    altura: 1100.0,
                    peitoril: 900.0,
                    sentido: None::<SentidoAbertura>,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .unwrap();
        let mut valores = s.propriedades_da_abertura(janela).unwrap();
        valores.posicao = 3500.0;
        let erro = s.editar_abertura(janela, valores).unwrap_err();
        assert!(erro.contains("sobreporia"), "{erro}");
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().posicao,
            2000.0
        );
    }

    #[test]
    fn o_painel_edita_a_largura_da_abertura_num_passo_so() {
        let (mut s, _, _, _, janela) = sessao_com_sala_e_janela();
        let antes = passos(&s);
        let mut valores = s.propriedades_da_abertura(janela).unwrap();
        valores.largura = 1200.0;
        s.editar_abertura(janela, valores).unwrap();
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().largura,
            1200.0
        );
        assert_eq!(passos(&s), antes + 1);
        s.desfazer();
        assert_eq!(
            s.projeto().aberturas().obter(janela).unwrap().largura,
            900.0
        );
    }

    /// Um desenho de referência (como o DWG da "Conferir planta"): duas linhas num desenho de
    /// ambiente. Devolve o projeto e o nível da planta.
    fn projeto_com_referencia() -> (Projeto, Id<Nivel>) {
        use modelo::{Desenho2D, Documento2D, DonoDesenho, Entidade2D, Forma2D, Linha, Vetor3D};
        let mut projeto = Projeto::novo("Teste");
        let (nivel, _) = projeto
            .transacao("referencia", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                let mut doc = Documento2D::novo();
                for y in [0.0, 500.0] {
                    doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
                        inicio: Vetor3D::novo(0.0, y, 0.0),
                        fim: Vetor3D::novo(6000.0, y, 0.0),
                    })));
                }
                tx.inserir(Desenho2D {
                    dono: DonoDesenho::Ambiente { ambiente: amb },
                    nome: "Referência DWG".into(),
                    documento: doc,
                    origem: modelo::OrigemDesenho::Livre,
                });
                Ok(nivel)
            })
            .unwrap();
        (projeto, nivel)
    }

    #[test]
    fn desenho_de_referencia_fica_por_tras_da_vista_gerada_e_o_comando_ref_desliga() {
        let (projeto, nivel) = projeto_com_referencia();
        let mut s = Sessao::com_projeto(projeto);
        s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
        let (com, fundo_com) = s.planta_com(|p, m| {
            let q = p.quadro(m);
            (
                q.referencia.map(|r| r.quantidade()),
                q.fundo.map(|f| f.quantidade()),
            )
        });
        assert_eq!(
            com,
            Some(2),
            "as duas linhas do DWG devem estar na referência"
        );
        s.planta_com(|p, m| p.linha_enter(m, "REF OFF"));
        let (sem, fundo_sem) = s.planta_com(|p, m| {
            let q = p.quadro(m);
            (
                q.referencia.map(|r| r.quantidade()),
                q.fundo.map(|f| f.quantidade()),
            )
        });
        assert_eq!(sem, None, "com REF OFF a referência sai da tela");
        assert_eq!(
            fundo_com, fundo_sem,
            "ligar ou desligar a referência não muda a vista gerada (a seleção e a captura)"
        );
        s.planta_com(|p, m| p.linha_enter(m, "REF"));
        let volta = s.planta_com(|p, m| p.quadro(m).referencia.map(|r| r.quantidade()));
        assert_eq!(volta, Some(2), "REF sem argumento inverte: volta a mostrar");
    }

    /// Uma casa de 8 m x 6 m com as paredes externas no eixo (0,0)-(8000,6000), a Sala com o
    /// contorno `(0,0)-(4500,6000)` no eixo delas e a laje do piso com o contorno da casa inteira,
    /// como na casa-teste D7. Devolve a sessão e a parede externa de baixo (sul).
    fn sessao_com_comodo_no_eixo_da_parede_externa() -> (Sessao, Id<Parede>) {
        sessao_da_casa_com(|_, _, _, _| {})
    }

    /// A casa de [`sessao_com_comodo_no_eixo_da_parede_externa`], com objetos extras (`extra` recebe a
    /// transação, o nível, o ambiente e a parede sul).
    fn sessao_da_casa_com(
        extra: impl FnOnce(&mut modelo::Tx<'_>, Id<Nivel>, Id<Ambiente>, Id<Parede>),
    ) -> (Sessao, Id<Parede>) {
        use modelo::{Comodo, Laje};
        let mut projeto = Projeto::novo("Teste");
        let ((nivel, sul), _) = projeto
            .transacao("casa", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 3000.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Pavimento Térreo".into(),
                    pe_direito: 3000.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 1,
                });
                let sul = tx.inserir(parede(amb, pt(0.0, 0.0), pt(8000.0, 0.0)));
                tx.inserir(parede(amb, pt(8000.0, 0.0), pt(8000.0, 6000.0)));
                tx.inserir(parede(amb, pt(8000.0, 6000.0), pt(0.0, 6000.0)));
                tx.inserir(parede(amb, pt(0.0, 6000.0), pt(0.0, 0.0)));
                tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel,
                    ambiente: Some(amb),
                    contorno: vec![
                        pt(0.0, 0.0),
                        pt(4500.0, 0.0),
                        pt(4500.0, 6000.0),
                        pt(0.0, 6000.0),
                    ],
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                tx.inserir(Laje {
                    nome: "Laje Térreo".into(),
                    nivel,
                    ambiente: None,
                    material: None,
                    contorno: vec![
                        pt(0.0, 0.0),
                        pt(8000.0, 0.0),
                        pt(8000.0, 6000.0),
                        pt(0.0, 6000.0),
                    ],
                    aberturas: Vec::new(),
                    elevacao_topo: 0.0,
                    espessura: 150.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                extra(tx, nivel, amb, sul);
                Ok((nivel, sul))
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
        (s, sul)
    }

    #[test]
    fn clicar_na_parede_externa_com_comodo_no_eixo_seleciona_so_a_parede() {
        let (mut s, sul) = sessao_com_comodo_no_eixo_da_parede_externa();
        // Meio da parede sul, num traço da laje (o contorno tracejado da laje passa no eixo da
        // parede externa e fica por cima da parede na vista gerada).
        s.planta_com(|p, m| p.clicar_em(m, q(1900.0, 0.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Parede(sul)),
            "a parede externa clicada devia entrar na seleção"
        );
        assert_eq!(
            s.selecao().len(),
            1,
            "um clique numa parede externa seleciona só ela, não o contorno inteiro"
        );
    }
    /// R3 (revisão do PR 144): um pilar embutido na parede se seleciona pela borda, e não é engolido
    /// pelo corpo da parede. Pilar 300 x 150 no eixo da parede sul, em (4000, 0): a borda esquerda é
    /// x = 3850.
    #[test]
    fn r3_borda_do_pilar_embutido_na_parede_seleciona_o_pilar() {
        let mut id_pilar = None;
        let (mut s, _) = sessao_da_casa_com(|tx, nivel, amb, _| {
            id_pilar = Some(tx.inserir(modelo::Pilar {
                nome: "P1".into(),
                nivel,
                ambiente: Some(amb),
                material: None,
                perfil: modelo::PerfilPilar::Retangular {
                    centro: pt(4000.0, 0.0),
                    largura: 300.0,
                    profundidade: 150.0,
                    angulo_graus: 0.0,
                },
                elevacao_base: 0.0,
                altura: 3000.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }));
        });
        let pilar = id_pilar.expect("pilar");
        s.planta_com(|p, m| p.clicar_em(m, q(3850.0, 30.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Pilar(pilar)),
            "a borda do pilar embutido devia selecionar o pilar, não a parede"
        );
        assert_eq!(s.selecao().len(), 1);
    }

    /// R3: uma tomada na face da parede sul (x = 6000, face em y = 75) se seleciona pelo clique na face,
    /// e não a parede. Fora da caixa da parede mais a folga, a tomada já era o item de cima.
    #[test]
    fn r3_tomada_na_face_da_parede_seleciona_o_ponto() {
        let mut id_ponto = None;
        let (mut s, _) = sessao_da_casa_com(|tx, _, _, sul| {
            id_ponto = Some(tx.inserir(modelo::Ponto {
                tipo: modelo::TipoDePonto::TomadaBaixa,
                apoio: modelo::ApoioDoPonto::Parede {
                    parede: sul,
                    posicao: 6000.0,
                    lado_referencia: true,
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }));
        });
        let ponto = id_ponto.expect("tomada");
        s.planta_com(|p, m| p.clicar_em(m, q(6000.0, 75.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Ponto(ponto)),
            "a tomada na face da parede devia ser selecionada, não a parede"
        );
        assert_eq!(s.selecao().len(), 1);
    }
    /// R5 (revisão do PR 144): clicar no vão de uma porta, no corpo da parede sul (vão entre x = 3550 e
    /// x = 4450), devolve a abertura, e não a parede. No vão não há traço da porta sob a mira, só o corpo
    /// da parede.
    #[test]
    fn r5_clique_no_vao_da_abertura_no_corpo_da_parede_seleciona_a_abertura() {
        let mut id_porta = None;
        let (mut s, _) = sessao_da_casa_com(|tx, _, _, sul| {
            id_porta = Some(tx.inserir(modelo::Abertura {
                parede: sul,
                tipo: modelo::TipoAbertura::Porta,
                posicao: 3550.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }));
        });
        let porta = id_porta.expect("porta");
        s.planta_com(|p, m| p.clicar_em(m, q(4000.0, 0.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Abertura(porta)),
            "o vão da porta devia selecionar a abertura, não a parede"
        );
        assert_eq!(s.selecao().len(), 1);
    }

    /// S3: a viga é da classe da parede (2), mais fraca que o pilar (1). Pilar 300 x 150 centrado em
    /// (1500, 0) e viga de 150 de largura de x 1000 a 2000: a borda de cima do pilar (y = 75) é a da
    /// viga também. Antes a viga era da classe 1 e, por ser desenhada depois do pilar, ganhava o clique.
    #[test]
    fn s3_pilar_sobre_a_viga_seleciona_o_pilar() {
        let mut id_pilar = None;
        let (mut s, _) = sessao_da_casa_com(|tx, nivel, amb, _| {
            id_pilar = Some(tx.inserir(modelo::Pilar {
                nome: "P1".into(),
                nivel,
                ambiente: Some(amb),
                material: None,
                perfil: modelo::PerfilPilar::Retangular {
                    centro: pt(1500.0, 0.0),
                    largura: 300.0,
                    profundidade: 150.0,
                    angulo_graus: 0.0,
                },
                elevacao_base: 0.0,
                altura: 3000.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }));
            tx.inserir(modelo::Viga {
                nome: "V1".into(),
                nivel,
                ambiente: Some(amb),
                material: None,
                inicio: pt(1000.0, 0.0),
                fim: pt(2000.0, 0.0),
                largura: 150.0,
                altura: 300.0,
                elevacao_base: 2700.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
        });
        let pilar = id_pilar.expect("pilar");
        s.planta_com(|p, m| p.clicar_em(m, q(1500.0, 75.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Pilar(pilar)),
            "o pilar sobre a viga devia ser selecionado (viga e pilar: o pilar é mais forte)"
        );
        assert_eq!(s.selecao().len(), 1);
    }

    /// Uma sala com uma janela de 1200 x 1000 e peitoril de 900, que leva as marcas "A DEFINIR" de
    /// altura e de peitoril e uma etiqueta comum. Devolve a sessão, a janela e a etiqueta comum.
    fn sessao_com_janela_a_definir() -> (Sessao, Id<Abertura>, Id<modelo::Etiqueta>) {
        let mut projeto = Projeto::novo("Teste");
        let ((janela, comum), _) = projeto
            .transacao("janela a definir", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                let baixo = tx.inserir(parede(amb, pt(0.0, 0.0), pt(6000.0, 0.0)));
                let marca_altura = tx.inserir(modelo::Etiqueta {
                    nome: modelo::ETIQUETA_A_DEFINIR_ALTURA.into(),
                    cor: [255, 0, 0],
                    visivel: true,
                });
                let marca_peitoril = tx.inserir(modelo::Etiqueta {
                    nome: modelo::ETIQUETA_A_DEFINIR_PEITORIL.into(),
                    cor: [255, 0, 0],
                    visivel: true,
                });
                let comum = tx.inserir(modelo::Etiqueta {
                    nome: "Conferido pelo arquiteto".into(),
                    cor: [0, 0, 0],
                    visivel: true,
                });
                let janela = tx.inserir(Abertura {
                    parede: baixo,
                    tipo: TipoAbertura::Janela,
                    posicao: 2000.0,
                    largura: 1200.0,
                    altura: 1000.0,
                    peitoril: 900.0,
                    sentido: None::<SentidoAbertura>,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![marca_altura, marca_peitoril, comum],
                });
                Ok((janela, comum))
            })
            .unwrap();
        (Sessao::com_projeto(projeto), janela, comum)
    }

    /// As medidas da janela e da parede dela, para provar que confirmar não mudou nenhuma.
    fn medidas_da_janela(s: &Sessao, janela: Id<Abertura>) -> (f64, f64, f64, f64, bool, f64, f64) {
        let a = s.projeto().aberturas().obter(janela).unwrap();
        let w = s.projeto().paredes().obter(a.parede).unwrap();
        (
            a.largura,
            a.altura,
            a.peitoril,
            a.posicao,
            a.sentido.is_none(),
            w.altura,
            w.espessura,
        )
    }

    #[test]
    fn confirmar_altura_e_peitoril_tira_so_as_marcas_e_nenhuma_medida_muda() {
        let (mut s, janela, comum) = sessao_com_janela_a_definir();
        let medidas_antes = medidas_da_janela(&s, janela);
        let passos_antes = passos(&s);
        s.confirmar_campos_da_abertura(
            janela,
            CamposADefinir {
                altura: true,
                peitoril: true,
            },
        )
        .unwrap();
        assert_eq!(
            s.mensagem(),
            "Altura e peitoril confirmados: 1000 mm e 900 mm."
        );
        let a = s.projeto().aberturas().obter(janela).unwrap();
        assert!(
            !s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_ALTURA)
        );
        assert!(
            !s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL)
        );
        assert_eq!(a.etiquetas, vec![comum], "a etiqueta comum fica");
        assert_eq!(medidas_da_janela(&s, janela), medidas_antes);
        assert_eq!(passos(&s), passos_antes + 1, "um passo só");
        // Um passo de desfazer devolve as duas marcas.
        s.desfazer();
        let a = s.projeto().aberturas().obter(janela).unwrap();
        assert!(
            s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_ALTURA)
        );
        assert!(
            s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL)
        );
        assert!(a.etiquetas.contains(&comum));
    }

    #[test]
    fn confirmar_so_a_altura_deixa_a_marca_do_peitoril() {
        let (mut s, janela, _) = sessao_com_janela_a_definir();
        let passos_antes = passos(&s);
        s.confirmar_campos_da_abertura(
            janela,
            CamposADefinir {
                altura: true,
                peitoril: false,
            },
        )
        .unwrap();
        assert_eq!(s.mensagem(), "Altura confirmada: 1000 mm.");
        let a = s.projeto().aberturas().obter(janela).unwrap();
        assert!(
            !s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_ALTURA)
        );
        assert!(
            s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL)
        );
        assert_eq!((a.altura, a.peitoril), (1000.0, 900.0));
        assert_eq!(passos(&s), passos_antes + 1);
    }

    #[test]
    fn sem_marca_nos_campos_pedidos_nao_grava_nada() {
        let (mut s, janela, _) = sessao_com_janela_a_definir();
        let todos = CamposADefinir {
            altura: true,
            peitoril: true,
        };
        s.confirmar_campos_da_abertura(janela, todos).unwrap();
        let passos_antes = passos(&s);
        s.confirmar_campos_da_abertura(janela, todos).unwrap();
        assert_eq!(s.mensagem(), "Nada a confirmar nesta abertura.");
        assert_eq!(passos(&s), passos_antes, "nenhum passo novo");
    }

    #[test]
    fn abertura_inexistente_recusa_com_a_razao() {
        let (mut s, _, _) = sessao_com_janela_a_definir();
        let fantasma: Id<Abertura> = Id::novo();
        let erro = s
            .confirmar_campos_da_abertura(
                fantasma,
                CamposADefinir {
                    altura: true,
                    peitoril: true,
                },
            )
            .unwrap_err();
        assert_eq!(erro, "Essa abertura não existe mais.");
    }

    #[test]
    fn somente_leitura_recusa_e_nada_muda() {
        let (mut s, janela, _) = sessao_com_janela_a_definir();
        s.definir_somente_leitura(true);
        let passos_antes = passos(&s);
        let erro = s
            .confirmar_campos_da_abertura(
                janela,
                CamposADefinir {
                    altura: true,
                    peitoril: true,
                },
            )
            .unwrap_err();
        assert!(erro.contains("somente leitura"), "{erro}");
        let a = s.projeto().aberturas().obter(janela).unwrap();
        assert!(
            s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_ALTURA)
        );
        assert!(
            s.projeto()
                .campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL)
        );
        assert_eq!(passos(&s), passos_antes);
    }
}
