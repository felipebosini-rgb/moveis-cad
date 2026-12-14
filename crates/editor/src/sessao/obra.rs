//! Ações do Modo Arquitetura sobre níveis, cômodos, pisos e forros (etapa B2 da fase B).
//!
//! Cada ação é uma transação (um passo de desfazer) e invalida a cena 3D. Os valores chegam em
//! milímetros (`f64`) e as recusas saem em português, prontas para a mensagem da barra de status.
//! Área e perímetro não são gravados: saem do contorno do cômodo.

use modelo::{Ambiente, Comodo, Fase, Forro, Id, Nivel, Piso};

use super::Sessao;

/// Dados de um nível digitados na tela (nome, cota do piso acabado e pé-direito, em mm).
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDeNivel {
    pub nome: String,
    pub elevacao: f64,
    pub pe_direito: f64,
}

/// Dados do piso de um cômodo (acabamento e espessura, em mm; zero é aceito).
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDePiso {
    pub acabamento: String,
    pub espessura: f64,
}

/// Dados do forro de um cômodo: `altura` do piso do nível à face de baixo do forro e
/// `espessura` do forro, em mm.
#[derive(Clone, Debug, PartialEq)]
pub struct DadosDeForro {
    pub acabamento: String,
    pub altura: f64,
    pub espessura: f64,
}

fn nome_valido(nome: &str, o_que: &str) -> Result<String, String> {
    let limpo = nome.trim();
    if limpo.is_empty() {
        Err(format!("Informe o nome: {o_que} não pode ficar vazio."))
    } else {
        Ok(limpo.to_owned())
    }
}

fn validar_nivel(dados: &DadosDeNivel) -> Result<String, String> {
    let nome = nome_valido(&dados.nome, "o nome do nível")?;
    if !dados.elevacao.is_finite() {
        return Err("A cota do nível precisa ser um número.".into());
    }
    if !dados.pe_direito.is_finite() || dados.pe_direito <= 0.0 {
        return Err("O pé-direito do nível precisa ser maior que zero.".into());
    }
    Ok(nome)
}

fn validar_piso(dados: &DadosDePiso) -> Result<String, String> {
    let acabamento = nome_valido(&dados.acabamento, "o acabamento do piso")?;
    if !dados.espessura.is_finite() || dados.espessura < 0.0 {
        return Err("A espessura do piso não pode ser negativa.".into());
    }
    Ok(acabamento)
}

impl Sessao {
    /// Cria um nível no fim da ordem de exibição.
    pub fn criar_nivel(&mut self, dados: DadosDeNivel) -> Result<Id<Nivel>, String> {
        let nome = validar_nivel(&dados)?;
        let proxima_ordem = self
            .projeto
            .niveis()
            .iter()
            .map(|(_, n)| n.ordem + 1)
            .max()
            .unwrap_or(0);
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Criar nível", |tx| {
                Ok(tx.inserir(Nivel {
                    nome,
                    elevacao: dados.elevacao,
                    pe_direito: dados.pe_direito,
                    ordem: proxima_ordem,
                    etiquetas: Vec::new(),
                }))
            })
        })?;
        self.mensagem = "Nível criado.".into();
        Ok(id)
    }

    /// Troca nome, cota e pé-direito de um nível existente.
    pub fn editar_nivel(&mut self, nivel: Id<Nivel>, dados: DadosDeNivel) -> Result<(), String> {
        let nome = validar_nivel(&dados)?;
        if !self.projeto.niveis().contem(nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar nível", |tx| {
                tx.alterar(nivel, |n| {
                    n.nome = nome;
                    n.elevacao = dados.elevacao;
                    n.pe_direito = dados.pe_direito;
                })
            })
        })?;
        self.mensagem = "Nível salvo.".into();
        Ok(())
    }

    /// Troca o nome de um cômodo.
    pub fn renomear_comodo(&mut self, comodo: Id<Comodo>, nome: &str) -> Result<(), String> {
        let nome = nome_valido(nome, "o nome do cômodo")?;
        if !self.projeto.comodos().contem(comodo) {
            return Err("Esse cômodo não existe mais.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Renomear cômodo", |tx| {
                tx.alterar(comodo, |c| c.nome = nome)
            })
        })?;
        self.mensagem = "Cômodo renomeado.".into();
        Ok(())
    }

    /// Detecta os cômodos fechados de todos os ambientes do nível. Devolve quantos foram criados.
    /// Cada ambiente é um passo de desfazer, como em [`Sessao::detectar_comodos`].
    pub fn detectar_comodos_do_nivel(&mut self, nivel: Id<Nivel>) -> Result<usize, String> {
        if !self.projeto.niveis().contem(nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        let ambientes: Vec<Id<Ambiente>> = self
            .projeto
            .ambientes()
            .iter()
            .filter(|(_, a)| a.nivel == Some(nivel))
            .map(|(id, _)| id)
            .collect();
        if ambientes.is_empty() {
            self.mensagem =
                "Não há ambiente neste nível: crie um ambiente com paredes nele antes.".into();
            return Ok(0);
        }
        let mut criados = 0;
        for ambiente in ambientes {
            criados += self
                .detectar_comodos(ambiente, nivel)
                .map_err(|e| e.to_string())?
                .len();
        }
        self.mensagem = match criados {
            0 => "Nenhum cômodo novo: os cômodos fechados já existem neste nível.".into(),
            1 => "1 cômodo detectado.".into(),
            n => format!("{n} cômodos detectados."),
        };
        Ok(criados)
    }

    /// Pé-direito que vale para o cômodo: o dele, se tiver, senão o do nível.
    pub fn pe_direito_do_comodo(&self, comodo: Id<Comodo>) -> Option<f64> {
        let c = self.projeto.comodos().obter(comodo)?;
        c.pe_direito
            .or_else(|| self.projeto.niveis().obter(c.nivel).map(|n| n.pe_direito))
    }

    /// Cria ou troca o piso do cômodo (um piso por cômodo; ele cobre o contorno inteiro).
    pub fn definir_piso(
        &mut self,
        comodo: Id<Comodo>,
        dados: DadosDePiso,
    ) -> Result<Id<Piso>, String> {
        let acabamento = validar_piso(&dados)?;
        if !self.projeto.comodos().contem(comodo) {
            return Err("Esse cômodo não existe mais.".into());
        }
        let existente = self.piso_do_comodo(comodo).map(|(id, _)| id);
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Definir piso do cômodo", |tx| match existente {
                Some(id) => {
                    tx.alterar(id, |p| {
                        p.acabamento = acabamento;
                        p.espessura = dados.espessura;
                    })?;
                    Ok(id)
                }
                None => Ok(tx.inserir(Piso {
                    comodo,
                    acabamento,
                    material: None,
                    espessura: dados.espessura,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                })),
            })
        })?;
        self.mensagem = "Piso aplicado ao cômodo.".into();
        Ok(id)
    }

    /// Tira o piso do cômodo, se ele tiver. Devolve se havia piso.
    pub fn remover_piso(&mut self, comodo: Id<Comodo>) -> Result<bool, String> {
        let Some((id, _)) = self.piso_do_comodo(comodo) else {
            self.mensagem = "Este cômodo não tem piso.".into();
            return Ok(false);
        };
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Tirar piso do cômodo", |tx| tx.remover(id).map(|_| ()))
        })?;
        self.mensagem = "Piso retirado do cômodo.".into();
        Ok(true)
    }

    /// Cria ou troca o forro do cômodo. A face de baixo fica `altura` acima do piso do nível e
    /// o forro não passa do pé-direito que vale para o cômodo.
    pub fn definir_forro(
        &mut self,
        comodo: Id<Comodo>,
        dados: DadosDeForro,
    ) -> Result<Id<Forro>, String> {
        let acabamento = nome_valido(&dados.acabamento, "o acabamento do forro")?;
        if !dados.altura.is_finite() || dados.altura <= 0.0 {
            return Err("A altura do forro precisa ser maior que zero.".into());
        }
        if !dados.espessura.is_finite() || dados.espessura < 0.0 {
            return Err("A espessura do forro não pode ser negativa.".into());
        }
        let Some(pe) = self.pe_direito_do_comodo(comodo) else {
            return Err("Esse cômodo não existe mais.".into());
        };
        if dados.altura + dados.espessura > pe + 1e-9 {
            return Err(format!(
                "O forro passa do pé-direito de {} mm: baixe a altura ou a espessura.",
                formatar_mm(pe)
            ));
        }
        let existente = self.forro_do_comodo(comodo).map(|(id, _)| id);
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Definir forro do cômodo", |tx| match existente {
                Some(id) => {
                    tx.alterar(id, |f| {
                        f.acabamento = acabamento;
                        f.altura = dados.altura;
                        f.espessura = dados.espessura;
                    })?;
                    Ok(id)
                }
                None => Ok(tx.inserir(Forro {
                    comodo,
                    acabamento,
                    material: None,
                    altura: dados.altura,
                    espessura: dados.espessura,
                    contorno: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                })),
            })
        })?;
        self.mensagem = "Forro aplicado ao cômodo.".into();
        Ok(id)
    }

    /// Tira o forro do cômodo, se ele tiver. Devolve se havia forro.
    pub fn remover_forro(&mut self, comodo: Id<Comodo>) -> Result<bool, String> {
        let Some((id, _)) = self.forro_do_comodo(comodo) else {
            self.mensagem = "Este cômodo não tem forro.".into();
            return Ok(false);
        };
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Tirar forro do cômodo", |tx| tx.remover(id).map(|_| ()))
        })?;
        self.mensagem = "Forro retirado do cômodo.".into();
        Ok(true)
    }

    /// O piso do cômodo, se ele tiver um.
    pub fn piso_do_comodo(&self, comodo: Id<Comodo>) -> Option<(Id<Piso>, &Piso)> {
        self.projeto
            .pisos()
            .iter()
            .find(|(_, p)| p.comodo == comodo)
    }

    /// O forro do cômodo, se ele tiver um.
    pub fn forro_do_comodo(&self, comodo: Id<Comodo>) -> Option<(Id<Forro>, &Forro)> {
        self.projeto
            .forros()
            .iter()
            .find(|(_, f)| f.comodo == comodo)
    }
}

/// Milímetros inteiros quando não há fração, para a mensagem.
fn formatar_mm(valor: f64) -> String {
    if valor.fract().abs() < 1e-9 {
        format!("{}", valor.round() as i64)
    } else {
        format!("{valor:.1}")
    }
}

#[cfg(test)]
mod testes {
    use modelo::{Ambiente, LadoReferencia, Parede, PontoPlanta, Projeto};

    use super::*;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// Um nível com um ambiente e um cômodo retangular de 6 x 3 m, já detectado.
    fn sessao_com_comodo() -> (Sessao, Id<Nivel>, Id<Comodo>) {
        let mut projeto = Projeto::novo("Obra");
        let (nivel, _) = projeto
            .transacao("paredes", |tx| {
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
                for (a, b) in [
                    (pt(0.0, 0.0), pt(6000.0, 0.0)),
                    (pt(6000.0, 0.0), pt(6000.0, 3000.0)),
                    (pt(6000.0, 3000.0), pt(0.0, 3000.0)),
                    (pt(0.0, 3000.0), pt(0.0, 0.0)),
                ] {
                    tx.inserir(Parede {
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
                    });
                }
                Ok(nivel)
            })
            .unwrap();
        let mut sessao = Sessao::com_projeto(projeto);
        assert_eq!(sessao.detectar_comodos_do_nivel(nivel).unwrap(), 1);
        let comodo = sessao.projeto().comodos().ids().next().unwrap();
        (sessao, nivel, comodo)
    }

    fn forro(altura: f64, espessura: f64) -> DadosDeForro {
        DadosDeForro {
            acabamento: "Gesso liso".into(),
            altura,
            espessura,
        }
    }

    #[test]
    fn criar_e_editar_nivel_com_ordem_e_desfazer() {
        let (mut sessao, _, _) = sessao_com_comodo();
        let segundo = sessao
            .criar_nivel(DadosDeNivel {
                nome: " Pavimento 1 ".into(),
                elevacao: 2800.0,
                pe_direito: 2700.0,
            })
            .unwrap();
        let n = sessao.projeto().niveis().obter(segundo).unwrap();
        assert_eq!(n.nome, "Pavimento 1");
        assert_eq!(n.ordem, 1);

        sessao
            .editar_nivel(
                segundo,
                DadosDeNivel {
                    nome: "Mezanino".into(),
                    elevacao: 2750.0,
                    pe_direito: 2600.0,
                },
            )
            .unwrap();
        let n = sessao.projeto().niveis().obter(segundo).unwrap();
        assert_eq!(
            (n.nome.as_str(), n.elevacao, n.pe_direito),
            ("Mezanino", 2750.0, 2600.0)
        );

        sessao.desfazer().unwrap();
        assert_eq!(
            sessao.projeto().niveis().obter(segundo).unwrap().nome,
            "Pavimento 1"
        );
    }

    #[test]
    fn nivel_recusa_nome_vazio_e_pe_direito_zero() {
        let (mut sessao, _, _) = sessao_com_comodo();
        assert!(
            sessao
                .criar_nivel(DadosDeNivel {
                    nome: "  ".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                })
                .is_err()
        );
        assert!(
            sessao
                .criar_nivel(DadosDeNivel {
                    nome: "X".into(),
                    elevacao: 0.0,
                    pe_direito: 0.0,
                })
                .is_err()
        );
    }

    #[test]
    fn detectar_no_nivel_sem_ambiente_nao_falha() {
        let (mut sessao, _, _) = sessao_com_comodo();
        let vazio = sessao
            .criar_nivel(DadosDeNivel {
                nome: "Cobertura".into(),
                elevacao: 5400.0,
                pe_direito: 2700.0,
            })
            .unwrap();
        assert_eq!(sessao.detectar_comodos_do_nivel(vazio).unwrap(), 0);
        assert!(sessao.mensagem().contains("Não há ambiente"));
    }

    #[test]
    fn piso_cria_troca_e_tira_com_desfazer() {
        let (mut sessao, _, comodo) = sessao_com_comodo();
        assert!(sessao.piso_do_comodo(comodo).is_none());

        sessao
            .definir_piso(
                comodo,
                DadosDePiso {
                    acabamento: "Porcelanato 90x90".into(),
                    espessura: 10.0,
                },
            )
            .unwrap();
        let (_, p) = sessao.piso_do_comodo(comodo).unwrap();
        assert_eq!(
            (p.acabamento.as_str(), p.espessura),
            ("Porcelanato 90x90", 10.0)
        );
        assert_eq!(sessao.projeto().pisos().len(), 1);

        // Trocar não duplica: continua um piso só.
        sessao
            .definir_piso(
                comodo,
                DadosDePiso {
                    acabamento: "Madeira".into(),
                    espessura: 15.0,
                },
            )
            .unwrap();
        assert_eq!(sessao.projeto().pisos().len(), 1);
        assert_eq!(
            sessao.piso_do_comodo(comodo).unwrap().1.acabamento,
            "Madeira"
        );

        assert!(sessao.remover_piso(comodo).unwrap());
        assert!(sessao.piso_do_comodo(comodo).is_none());
        assert!(!sessao.remover_piso(comodo).unwrap());

        sessao.desfazer().unwrap();
        assert_eq!(
            sessao.piso_do_comodo(comodo).unwrap().1.acabamento,
            "Madeira"
        );
    }

    #[test]
    fn piso_recusa_espessura_negativa_e_acabamento_vazio() {
        let (mut sessao, _, comodo) = sessao_com_comodo();
        assert!(
            sessao
                .definir_piso(
                    comodo,
                    DadosDePiso {
                        acabamento: "X".into(),
                        espessura: -1.0,
                    },
                )
                .is_err()
        );
        assert!(
            sessao
                .definir_piso(
                    comodo,
                    DadosDePiso {
                        acabamento: "".into(),
                        espessura: 10.0,
                    },
                )
                .is_err()
        );
        assert!(sessao.projeto().pisos().is_empty());
    }

    #[test]
    fn forro_respeita_o_pe_direito_do_comodo() {
        let (mut sessao, _, comodo) = sessao_com_comodo();
        // Pé-direito do nível: 2700. Face de baixo a 2650 com 100 mm de forro passa do teto.
        let erro = sessao
            .definir_forro(comodo, forro(2650.0, 100.0))
            .unwrap_err();
        assert!(erro.contains("2700"));
        assert!(sessao.projeto().forros().is_empty());

        // Com 2600 + 100 = 2700 cabe exatamente.
        sessao.definir_forro(comodo, forro(2600.0, 0.0)).unwrap();
        sessao.definir_forro(comodo, forro(2500.0, 100.0)).unwrap();
        assert_eq!(sessao.projeto().forros().len(), 1);
        assert_eq!(sessao.forro_do_comodo(comodo).unwrap().1.altura, 2500.0);

        // Um pé-direito próprio do cômodo vale no lugar do nível. O modelo não deixa trocar o
        // pé-direito com um forro que deixaria de caber: tira-se o forro antes.
        let mut dados = sessao.projeto().comodos().obter(comodo).unwrap().clone();
        dados.pe_direito = Some(2300.0);
        assert!(
            sessao
                .aplicar_no_projeto(|p| {
                    p.transacao("pé-direito do cômodo", |tx| {
                        tx.substituir(comodo, dados.clone())
                    })
                })
                .is_err()
        );
        sessao.remover_forro(comodo).unwrap();
        sessao
            .aplicar_no_projeto(|p| {
                p.transacao("pé-direito do cômodo", |tx| tx.substituir(comodo, dados))
            })
            .unwrap();
        assert_eq!(sessao.pe_direito_do_comodo(comodo), Some(2300.0));
        assert!(sessao.definir_forro(comodo, forro(2300.0, 50.0)).is_err());
        sessao.definir_forro(comodo, forro(2200.0, 100.0)).unwrap();
    }

    #[test]
    fn forro_recusa_altura_zero_e_remove() {
        let (mut sessao, _, comodo) = sessao_com_comodo();
        assert!(sessao.definir_forro(comodo, forro(0.0, 10.0)).is_err());
        sessao.definir_forro(comodo, forro(2500.0, 10.0)).unwrap();
        assert!(sessao.remover_forro(comodo).unwrap());
        assert!(sessao.forro_do_comodo(comodo).is_none());
    }

    #[test]
    fn renomear_comodo_recusa_vazio() {
        let (mut sessao, _, comodo) = sessao_com_comodo();
        assert!(sessao.renomear_comodo(comodo, "   ").is_err());
        sessao.renomear_comodo(comodo, "Sala de estar").unwrap();
        assert_eq!(
            sessao.projeto().comodos().obter(comodo).unwrap().nome,
            "Sala de estar"
        );
    }
}
