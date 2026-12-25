//! Ações do Modo Arquitetura sobre níveis, cômodos, pisos e forros (etapa B2 da fase B).
//!
//! Cada ação é uma transação (um passo de desfazer) e invalida a cena 3D. Os valores chegam em
//! milímetros (`f64`) e as recusas saem em português, prontas para a mensagem da barra de status.
//! Área e perímetro não são gravados: saem do contorno do cômodo.

use std::collections::BTreeSet;

use cad2d::vistas::Escopo;
use modelo::{
    Ambiente, CaminhoDaEscada, Comodo, ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_NIVEL,
    ETIQUETA_A_DEFINIR_PATAMAR, ETIQUETA_A_DEFINIR_PE_DIREITO, Erro, Escada, Etiqueta, Fase, Forro,
    Id, Nivel, Piso, PontoPlanta, Projeto, Tx, VistaProjeto, poligono_contido_em,
};

use super::Sessao;
use crate::planta::QueMostrar;

/// Diferença máxima, em mm, para dois pés-direitos serem tidos como iguais (N2).
const TOLERANCIA_MM: f64 = 1e-6;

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

/// N1: tira "A DEFINIR: nível" das escadas que já não ligam nenhum nível com cota marcada. Chamada
/// dentro da transação que salva ou confirma um nível, então lê o estado que ela já deixou: o último
/// nível marcado da escada sai, e a marca da escada sai junto, num passo só de desfazer.
fn limpar_marca_de_nivel_das_escadas(tx: &mut Tx<'_>) -> Result<(), Erro> {
    // A leitura é pela vista da transação (que já tem a alteração do nível), e a checagem das
    // marcas segue a de `Projeto::marcas_a_definir`.
    let marcas_de = |vista: &VistaProjeto<'_>, ids: &[Id<Etiqueta>], nome: &str| {
        ids.iter()
            .copied()
            .filter(|id| vista.etiquetas().obter(*id).is_some_and(|e| e.nome == nome))
            .collect::<Vec<_>>()
    };
    let a_limpar: Vec<(Id<Escada>, Vec<Id<Etiqueta>>)> = {
        let vista = tx.projeto();
        let com_cota_marcada = |nivel: Id<Nivel>| {
            vista.niveis().obter(nivel).is_some_and(|n| {
                !marcas_de(&vista, &n.etiquetas, ETIQUETA_A_DEFINIR_COTA).is_empty()
            })
        };
        vista
            .escadas()
            .iter()
            .filter(|(_, e)| !com_cota_marcada(e.nivel_saida) && !com_cota_marcada(e.nivel_chegada))
            .map(|(id, e)| {
                (
                    id,
                    marcas_de(&vista, &e.etiquetas, ETIQUETA_A_DEFINIR_NIVEL),
                )
            })
            .filter(|(_, marcas)| !marcas.is_empty())
            .collect()
    };
    for (escada, marcas) in a_limpar {
        tx.alterar(escada, |e| e.etiquetas.retain(|id| !marcas.contains(id)))?;
    }
    Ok(())
}

fn validar_piso(dados: &DadosDePiso) -> Result<String, String> {
    let acabamento = nome_valido(&dados.acabamento, "o acabamento do piso")?;
    if !dados.espessura.is_finite() || dados.espessura < 0.0 {
        return Err("A espessura do piso não pode ser negativa.".into());
    }
    Ok(acabamento)
}

/// Nome sugerido para um ambiente novo: "Ambiente N", com N = quantidade de ambientes + 1, subindo
/// até não repetir o nome de outro ambiente (sem diferenciar maiúscula e sem espaços nas pontas).
pub(crate) fn nome_de_ambiente_sugerido(projeto: &Projeto) -> String {
    let usados: BTreeSet<String> = projeto
        .ambientes()
        .iter()
        .map(|(_, a)| a.nome.trim().to_lowercase())
        .collect();
    let mut n = projeto.ambientes().iter().count() + 1;
    loop {
        let candidato = format!("Ambiente {n}");
        if !usados.contains(&candidato.to_lowercase()) {
            return candidato;
        }
        n += 1;
    }
}

impl Sessao {
    /// Cria um nível no fim da ordem de exibição.
    pub fn criar_nivel(&mut self, dados: DadosDeNivel) -> Result<Id<Nivel>, String> {
        let nome = validar_nivel(&dados)?;
        let proxima_ordem = self
            .projeto
            .niveis()
            .iter()
            .map(|(_, n)| n.ordem.saturating_add(1))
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
        // Um cômodo sem pé-direito próprio usa o do nível: o forro dele não pode passar do novo.
        for (_, forro) in self.projeto.forros().iter() {
            let Some(comodo) = self.projeto.comodos().obter(forro.comodo) else {
                continue;
            };
            if comodo.nivel == nivel
                && comodo.pe_direito.is_none()
                && forro.altura + forro.espessura > dados.pe_direito
            {
                return Err(format!(
                    "O forro do cômodo \"{}\" passa do pé-direito de {} mm: baixe o forro ou o pé-direito do cômodo antes.",
                    comodo.nome,
                    formatar_mm(dados.pe_direito)
                ));
            }
        }
        // Salvar o nível confirma a cota e o pé-direito que a tela mostra: as marcas "A DEFINIR"
        // deles saem na mesma transação da edição (um passo de desfazer).
        let marcas = self.marcas_do_nivel(
            nivel,
            &[ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_PE_DIREITO],
        );
        // N2: o pé-direito salvo vale também para os ambientes do nível que ainda levam a marca.
        let (_, ambientes_marcados) = self.marcas_a_confirmar_do_nivel(nivel);
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar nível", |tx| {
                tx.alterar(nivel, |n| {
                    n.nome = nome;
                    n.elevacao = dados.elevacao;
                    n.pe_direito = dados.pe_direito;
                    n.etiquetas.retain(|id| !marcas.contains(id));
                })?;
                for (ambiente, marcas_pd) in &ambientes_marcados {
                    tx.alterar(*ambiente, |a| {
                        a.pe_direito = dados.pe_direito;
                        a.etiquetas.retain(|id| !marcas_pd.contains(id));
                    })?;
                }
                limpar_marca_de_nivel_das_escadas(tx)
            })
        })?;
        self.mensagem = "Nível salvo.".into();
        Ok(())
    }

    /// Confirma, sem mudar valor, a cota e o pé-direito "A DEFINIR" do nível e o pé-direito "A
    /// DEFINIR" dos ambientes ligados a ele (X3). Tudo numa transação. Sem marca, não grava nada.
    pub fn confirmar_valores_do_nivel(&mut self, nivel: Id<Nivel>) -> Result<(), String> {
        if !self.projeto.niveis().contem(nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        let (marcas_do_nivel, ambientes_marcados) = self.marcas_a_confirmar_do_nivel(nivel);
        // N2: o ambiente só é confirmado com o pé-direito do nível. Com outro valor, a marca dele
        // fica e a mensagem diz por quê.
        let pe_do_nivel = self
            .projeto
            .niveis()
            .obter(nivel)
            .map_or(0.0, |n| n.pe_direito);
        let (ambientes, presos): (Vec<_>, Vec<_>) =
            ambientes_marcados.into_iter().partition(|(id, _)| {
                self.projeto
                    .ambientes()
                    .obter(*id)
                    .is_some_and(|a| (a.pe_direito - pe_do_nivel).abs() < TOLERANCIA_MM)
            });
        let avisos: Vec<String> = presos
            .iter()
            .filter_map(|(id, _)| self.projeto.ambientes().obter(*id))
            .map(|a| {
                format!(
                    "O ambiente \"{}\" está com pé-direito de {} mm, diferente do nível ({} mm): não foi confirmado. Salve o nível com {} mm para confirmá-lo.",
                    a.nome,
                    formatar_mm(a.pe_direito),
                    formatar_mm(pe_do_nivel),
                    formatar_mm(a.pe_direito)
                )
            })
            .collect();
        if marcas_do_nivel.is_empty() && ambientes.is_empty() {
            self.mensagem = if avisos.is_empty() {
                "Nada a confirmar neste nível.".into()
            } else {
                avisos.join(" ")
            };
            return Ok(());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Confirmar valor A DEFINIR", |tx| {
                if !marcas_do_nivel.is_empty() {
                    tx.alterar(nivel, |n| {
                        n.etiquetas.retain(|id| !marcas_do_nivel.contains(id))
                    })?;
                }
                for (ambiente, marcas) in &ambientes {
                    tx.alterar(*ambiente, |a| a.etiquetas.retain(|id| !marcas.contains(id)))?;
                }
                limpar_marca_de_nivel_das_escadas(tx)
            })
        })?;
        let mut mensagem = "Valor confirmado.".to_owned();
        for aviso in avisos {
            mensagem.push(' ');
            mensagem.push_str(&aviso);
        }
        self.mensagem = mensagem;
        Ok(())
    }

    /// Diz se o nível, ou um ambiente ligado a ele, ainda tem valor "A DEFINIR" a confirmar.
    pub fn nivel_tem_valor_a_definir(&self, nivel: Id<Nivel>) -> bool {
        let (marcas_do_nivel, ambientes) = self.marcas_a_confirmar_do_nivel(nivel);
        !marcas_do_nivel.is_empty() || !ambientes.is_empty()
    }

    /// Marcas "A DEFINIR" do nível (cota e pé-direito) e, por ambiente ligado a ele, a marca do
    /// pé-direito. São as etiquetas a tirar quando o nível é confirmado.
    #[allow(clippy::type_complexity)]
    fn marcas_a_confirmar_do_nivel(
        &self,
        nivel: Id<Nivel>,
    ) -> (Vec<Id<Etiqueta>>, Vec<(Id<Ambiente>, Vec<Id<Etiqueta>>)>) {
        let marcas_do_nivel = self.marcas_do_nivel(
            nivel,
            &[ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_PE_DIREITO],
        );
        let ambientes = self
            .projeto
            .ambientes()
            .iter()
            .filter(|(_, a)| a.nivel == Some(nivel))
            .map(|(id, a)| {
                let marcas = self
                    .projeto
                    .marcas_a_definir(&a.etiquetas, &[ETIQUETA_A_DEFINIR_PE_DIREITO]);
                (id, marcas)
            })
            .filter(|(_, marcas)| !marcas.is_empty())
            .collect();
        (marcas_do_nivel, ambientes)
    }

    /// Item 12: confirma o patamar "A DEFINIR" de uma escada em L ou em U, sem mudar o valor. A marca
    /// sai na mesma transação; a marca de nível da escada sai junto se os níveis dela já estão
    /// confirmados (N1).
    pub fn confirmar_patamar_da_escada(&mut self, escada: Id<Escada>) -> Result<(), String> {
        let marcas = self.marcas_do_patamar(escada)?;
        if marcas.is_empty() {
            self.mensagem = "Nada a confirmar neste patamar.".into();
            return Ok(());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Confirmar patamar A DEFINIR", |tx| {
                tx.alterar(escada, |e| e.etiquetas.retain(|id| !marcas.contains(id)))?;
                limpar_marca_de_nivel_das_escadas(tx)
            })
        })?;
        self.mensagem = "Patamar confirmado.".into();
        Ok(())
    }

    /// Item 12: troca o patamar de uma escada em L ou em U (600 a 5000 mm) e tira a marca "A DEFINIR"
    /// do patamar na mesma transação.
    pub fn editar_patamar_da_escada(
        &mut self,
        escada: Id<Escada>,
        patamar: f64,
    ) -> Result<(), String> {
        if !patamar.is_finite() || !(600.0..=5000.0).contains(&patamar) {
            return Err("O patamar da escada precisa estar entre 600 e 5000 mm.".into());
        }
        let marcas = self.marcas_do_patamar(escada)?;
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Editar patamar da escada", |tx| {
                tx.alterar(escada, |e| {
                    match &mut e.caminho {
                        CaminhoDaEscada::EmL { patamar: p, .. }
                        | CaminhoDaEscada::EmU { patamar: p, .. } => *p = patamar,
                        CaminhoDaEscada::Reta { .. } => {}
                    }
                    e.etiquetas.retain(|id| !marcas.contains(id));
                })?;
                limpar_marca_de_nivel_das_escadas(tx)
            })
        })?;
        self.mensagem = "Patamar salvo.".into();
        Ok(())
    }

    /// Marca "A DEFINIR: patamar" da escada, se ela tem patamar (em L ou em U) e a leva.
    fn marcas_do_patamar(&self, escada: Id<Escada>) -> Result<Vec<Id<Etiqueta>>, String> {
        let e = self
            .projeto
            .escadas()
            .obter(escada)
            .ok_or("Essa escada não existe mais.")?;
        if matches!(e.caminho, CaminhoDaEscada::Reta { .. }) {
            return Err("Esta escada é reta e não tem patamar.".into());
        }
        Ok(self
            .projeto
            .marcas_a_definir(&e.etiquetas, &[ETIQUETA_A_DEFINIR_PATAMAR]))
    }

    /// Marcas "A DEFINIR" de `nomes` que o nível leva (vazio se o nível não existe).
    fn marcas_do_nivel(&self, nivel: Id<Nivel>, nomes: &[&str]) -> Vec<Id<Etiqueta>> {
        self.projeto
            .niveis()
            .obter(nivel)
            .map(|n| self.projeto.marcas_a_definir(&n.etiquetas, nomes))
            .unwrap_or_default()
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

    /// Cria um ambiente com o nome sugerido ("Ambiente N") no `nivel` (`None`: sem nível). O código
    /// vem da transação; o pé-direito é o do nível, ou 2700 mm sem nível. Um passo de desfazer. Se a
    /// Planta mostra uma planta, passa a mostrar o nível do ambiente (sem nível, o mais baixo do
    /// projeto); outra vista fica como está.
    pub fn criar_ambiente(&mut self, nivel: Option<Id<Nivel>>) -> Result<Id<Ambiente>, String> {
        if self.somente_leitura {
            return Err("O projeto está aberto só para leitura.".into());
        }
        let (pe_direito, nome_do_nivel) = match nivel {
            Some(id) => {
                let Some(n) = self.projeto.niveis().obter(id) else {
                    return Err("Esse nível não existe mais.".into());
                };
                (n.pe_direito, Some(n.nome.clone()))
            }
            None => (2700.0, None),
        };
        let nome = nome_de_ambiente_sugerido(&self.projeto);
        let ordem = self
            .projeto
            .ambientes()
            .iter()
            .map(|(_, a)| a.ordem.saturating_add(1))
            .max()
            .unwrap_or(0);
        let id = self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Criar ambiente", |tx| {
                Ok(tx.inserir(Ambiente {
                    nome: nome.clone(),
                    pe_direito,
                    ordem,
                    nivel,
                    etiquetas: Vec::new(),
                    codigo: 0,
                }))
            })
        })?;
        if matches!(self.planta.que_mostrar(), QueMostrar::Planta(_)) {
            let escopo = Escopo::Nivel(nivel.or_else(|| self.projeto.vista().nivel_mais_baixo()));
            self.planta.mostrar(QueMostrar::Planta(escopo));
        }
        self.mensagem = match nome_do_nivel {
            Some(n) => format!("Criado o {nome} no nível {n}."),
            None => format!("Criado o {nome}."),
        };
        Ok(id)
    }

    /// Troca o nome de um ambiente, num passo de desfazer. O nome vale sem espaços nas pontas: não
    /// pode ter quebra de linha nem caractere de controle, passar de 40 letras, nem repetir o de
    /// outro ambiente sem diferenciar maiúscula. Igual ao atual: aceito, sem passo.
    pub fn renomear_ambiente(&mut self, id: Id<Ambiente>, nome: &str) -> Result<(), String> {
        if self.somente_leitura {
            return Err("O projeto está aberto só para leitura.".into());
        }
        let Some(ambiente) = self.projeto.ambientes().obter(id) else {
            return Err("Esse ambiente não existe mais.".into());
        };
        let atual = ambiente.nome.clone();
        if nome.chars().any(char::is_control) {
            return Err("O nome do ambiente não pode ter quebra de linha.".into());
        }
        let nome = nome_valido(nome, "o nome do ambiente")?;
        if nome.chars().count() > 40 {
            return Err("O nome do ambiente pode ter até 40 letras.".into());
        }
        if nome == atual {
            return Ok(());
        }
        let minusculo = nome.to_lowercase();
        let repetido = self
            .projeto
            .ambientes()
            .iter()
            .any(|(outro, a)| outro != id && a.nome.trim().to_lowercase() == minusculo);
        if repetido {
            return Err("Já existe um ambiente com esse nome.".into());
        }
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Renomear ambiente", |tx| tx.alterar(id, |a| a.nome = nome))
        })?;
        self.mensagem =
            "Ambiente renomeado. O que já foi exportado continua com o nome antigo.".into();
        Ok(())
    }

    /// Detecta os cômodos fechados das paredes do nível e os cria numa **única** transação (um
    /// passo de desfazer). Entram os ambientes ligados ao nível e, no nível mais baixo, os ambientes
    /// sem nível (o projeto de um nível só não precisa ligar ambiente nenhum). Cada contorno vira um
    /// cômodo do ambiente que o fechou; não cria cômodo que já exista no nível. Devolve quantos criou.
    ///
    /// As paredes são lidas ambiente por ambiente: parede de ambientes diferentes que fecha um
    /// contorno entre eles ainda não é detectada.
    pub fn detectar_comodos_do_nivel(&mut self, nivel: Id<Nivel>) -> Result<usize, String> {
        if !self.projeto.niveis().contem(nivel) {
            return Err("Esse nível não existe mais.".into());
        }
        if self.somente_leitura {
            return Err("O projeto está aberto só para leitura.".into());
        }
        let nivel_mais_baixo = niveis_em_ordem_de_cota(&self.projeto).first().copied();
        let ambientes: Vec<Id<Ambiente>> = self
            .projeto
            .ambientes()
            .iter()
            .filter(|(_, a)| {
                a.nivel == Some(nivel) || (a.nivel.is_none() && nivel_mais_baixo == Some(nivel))
            })
            .map(|(id, _)| id)
            .collect();
        if ambientes.is_empty() {
            self.mensagem =
                "Não há ambiente neste nível: crie um ambiente com paredes nele antes.".into();
            return Ok(0);
        }

        let mut contornos: Vec<(Id<Ambiente>, Vec<PontoPlanta>)> = Vec::new();
        for ambiente in ambientes {
            for contorno in self.projeto.detectar_contornos_de_ambiente(ambiente) {
                contornos.push((ambiente, contorno));
            }
        }
        if contornos.is_empty() {
            self.mensagem = "Nenhum cômodo fechado encontrado nas paredes deste nível.".into();
            return Ok(0);
        }

        let existentes: Vec<Vec<PontoPlanta>> = self
            .projeto
            .comodos()
            .iter()
            .filter(|(_, c)| c.nivel == nivel)
            .map(|(_, c)| c.contorno.clone())
            .collect();
        let mut novos: Vec<(Id<Ambiente>, Vec<PontoPlanta>)> = Vec::new();
        for (ambiente, contorno) in contornos {
            let repetido = existentes
                .iter()
                .chain(novos.iter().map(|(_, c)| c))
                .any(|ja| mesmo_contorno(ja, &contorno));
            if !repetido {
                novos.push((ambiente, contorno));
            }
        }
        if novos.is_empty() {
            self.mensagem = "Todos os cômodos fechados já existem neste nível.".into();
            return Ok(0);
        }

        let mut nomes_usados: BTreeSet<String> = self
            .projeto
            .comodos()
            .iter()
            .filter(|(_, c)| c.nivel == nivel)
            .map(|(_, c)| c.nome.clone())
            .collect();
        let mut proximo_indice = 1usize;
        let mut a_inserir = Vec::with_capacity(novos.len());
        for (ambiente, contorno) in novos {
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
        let criados = a_inserir.len();
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Detectar cômodos do nível", |tx| {
                for comodo in a_inserir {
                    tx.inserir(comodo);
                }
                Ok(())
            })
        })?;
        self.mensagem = match criados {
            1 => "1 cômodo detectado.".into(),
            n => format!("{n} cômodos detectados."),
        };
        Ok(criados)
    }

    /// Pé-direito que vale para o cômodo: o dele, se tiver, senão o do nível.
    pub fn pe_direito_do_comodo(&self, comodo: Id<Comodo>) -> Option<f64> {
        self.projeto.pe_direito_efetivo(comodo)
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
        if dados.altura + dados.espessura > pe {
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

/// Os níveis do mais baixo para o mais alto (cota, depois ordem), para escolher o nível implícito.
fn niveis_em_ordem_de_cota(projeto: &modelo::Projeto) -> Vec<Id<Nivel>> {
    let mut niveis: Vec<(Id<Nivel>, f64, u32)> = projeto
        .niveis()
        .iter()
        .map(|(id, n)| (id, n.elevacao, n.ordem))
        .collect();
    niveis.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)));
    niveis.into_iter().map(|(id, _, _)| id).collect()
}

/// Dois contornos cobrem a mesma área (cada um contido no outro).
fn mesmo_contorno(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    poligono_contido_em(a, b) && poligono_contido_em(b, a)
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
    use modelo::{LadoReferencia, Parede, Projeto, TipoDeEscada};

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

    /// Piso e forro entram na cena só no modo Arquitetura, e trocar o modo refaz a cena.
    #[test]
    fn piso_e_forro_so_aparecem_no_modo_arquitetura() {
        use crate::configuracao::ModoDeTrabalho;
        use vista3d::{CenaVista, ReferenciaObjeto};

        let (mut sessao, _nivel, comodo) = sessao_com_comodo();
        let piso = sessao
            .definir_piso(
                comodo,
                DadosDePiso {
                    acabamento: "Porcelanato".into(),
                    espessura: 10.0,
                },
            )
            .unwrap();
        let forro_id = sessao.definir_forro(comodo, forro(2500.0, 20.0)).unwrap();

        let tem = |cena: &CenaVista, ref_: &ReferenciaObjeto| {
            cena.objetos.iter().any(|o| &o.referencia == ref_)
        };
        let piso_ref = ReferenciaObjeto::Piso { piso };
        let forro_ref = ReferenciaObjeto::Forro { forro: forro_id };

        // Marcenaria (padrão): nem piso nem forro.
        let cena = sessao.cena_da_obra();
        assert!(!tem(&cena, &piso_ref));
        assert!(!tem(&cena, &forro_ref));

        // Arquitetura: os dois aparecem.
        sessao.escolher_modo_de_trabalho(ModoDeTrabalho::Arquitetura);
        let cena = sessao.cena_da_obra();
        assert!(tem(&cena, &piso_ref));
        assert!(tem(&cena, &forro_ref));

        // Volta para Marcenaria: a cena é refeita, sem eles.
        sessao.escolher_modo_de_trabalho(ModoDeTrabalho::Marcenaria);
        let cena = sessao.cena_da_obra();
        assert!(!tem(&cena, &piso_ref));
        assert!(!tem(&cena, &forro_ref));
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
        sessao.definir_forro(comodo, forro(2600.0, 100.0)).unwrap();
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
    fn editar_nivel_nao_deixa_o_pe_direito_passar_dos_forros() {
        let (mut sessao, nivel, comodo) = sessao_com_comodo();
        sessao.definir_forro(comodo, forro(2500.0, 100.0)).unwrap();
        let dados = |pe: f64| DadosDeNivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: pe,
        };
        let erro = sessao.editar_nivel(nivel, dados(2550.0)).unwrap_err();
        assert!(erro.contains("Sala") || erro.contains("Cômodo 1"), "{erro}");
        assert!(erro.contains("2550"));
        assert_eq!(
            sessao.projeto().niveis().obter(nivel).unwrap().pe_direito,
            2700.0
        );
        sessao.editar_nivel(nivel, dados(2600.0)).unwrap();
    }

    /// Um nível vindo do reconhecimento: cota e pé-direito saíram do perfil e levam a marca
    /// "A DEFINIR". O ambiente ligado a ele também leva a marca do pé-direito (X4).
    fn sessao_com_nivel_a_definir() -> (Sessao, Id<Nivel>, Id<Ambiente>) {
        let mut projeto = Projeto::novo("Obra");
        let mut ids = None;
        projeto
            .transacao("nível a definir", |tx| {
                let marca = |tx: &mut Tx<'_>, nome: &str| {
                    tx.inserir(Etiqueta {
                        nome: nome.into(),
                        cor: [230, 126, 34],
                        visivel: false,
                    })
                };
                let cota = marca(tx, ETIQUETA_A_DEFINIR_COTA);
                let pd_nivel = marca(tx, ETIQUETA_A_DEFINIR_PE_DIREITO);
                let pd_ambiente = marca(tx, ETIQUETA_A_DEFINIR_PE_DIREITO);
                let nivel = tx.inserir(Nivel {
                    nome: "Pavimento 1".into(),
                    elevacao: 2800.0,
                    pe_direito: 2800.0,
                    ordem: 1,
                    etiquetas: vec![cota, pd_nivel],
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2800.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![pd_ambiente],
                    codigo: 0,
                });
                ids = Some((nivel, ambiente));
                Ok(())
            })
            .unwrap();
        let (nivel, ambiente) = ids.unwrap();
        (Sessao::com_projeto(projeto), nivel, ambiente)
    }

    #[test]
    fn editar_nivel_tira_as_marcas_a_definir_na_mesma_transacao() {
        let (mut sessao, nivel, _) = sessao_com_nivel_a_definir();
        let dados = DadosDeNivel {
            nome: "Pavimento 1".into(),
            elevacao: 3060.0,
            pe_direito: 2650.0,
        };
        sessao.editar_nivel(nivel, dados).unwrap();
        let p = sessao.projeto();
        let n = p.niveis().obter(nivel).unwrap();
        assert!(!p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA));
        assert!(!p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
        assert!(
            cad2d::caderno::pendencias(p).is_empty(),
            "o caderno não deve mais pedir o nível"
        );
        // Um único passo de desfazer: as duas marcas voltam junto com o valor antigo.
        sessao.desfazer().expect("há o que desfazer");
        let n = sessao.projeto().niveis().obter(nivel).unwrap();
        assert_eq!(n.elevacao, 2800.0);
        assert!(
            sessao
                .projeto()
                .campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA)
        );
    }

    /// Dois níveis com cota do perfil e uma escada entre eles, com as marcas `marcas_da_escada`
    /// (como o reconhecimento as deixa: "A DEFINIR: nível" e, em L ou em U, "A DEFINIR: patamar").
    fn sessao_com_escada_a_definir(
        caminho: CaminhoDaEscada,
        marcas_da_escada: &[&str],
    ) -> (Sessao, Id<Nivel>, Id<Nivel>, Id<Escada>) {
        let mut projeto = Projeto::novo("Obra");
        let mut ids = None;
        projeto
            .transacao("escada entre níveis a definir", |tx| {
                let marca = |tx: &mut Tx<'_>, nome: &str| {
                    tx.inserir(Etiqueta {
                        nome: nome.into(),
                        cor: [230, 126, 34],
                        visivel: false,
                    })
                };
                let cota = marca(tx, ETIQUETA_A_DEFINIR_COTA);
                let mut etiquetas_da_escada = Vec::new();
                for nome in marcas_da_escada {
                    etiquetas_da_escada.push(marca(tx, nome));
                }
                let n0 = tx.inserir(Nivel {
                    nome: "Pavimento 1".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![cota],
                });
                let n1 = tx.inserir(Nivel {
                    nome: "Pavimento 2".into(),
                    elevacao: 2800.0,
                    pe_direito: 2800.0,
                    ordem: 1,
                    etiquetas: vec![cota],
                });
                let escada = tx.inserir(Escada {
                    nivel_saida: n0,
                    nivel_chegada: n1,
                    caminho,
                    largura: 1000.0,
                    degraus: 16,
                    tipo: TipoDeEscada::Escada,
                    fase: Fase::Existente,
                    etiquetas: etiquetas_da_escada,
                });
                ids = Some((n0, n1, escada));
                Ok(())
            })
            .unwrap();
        let (n0, n1, escada) = ids.unwrap();
        (Sessao::com_projeto(projeto), n0, n1, escada)
    }

    /// Escada reta com a marca "A DEFINIR: nível" (N1).
    fn sessao_com_escada_entre_niveis_a_definir() -> (Sessao, Id<Nivel>, Id<Nivel>, Id<Escada>) {
        let reta = CaminhoDaEscada::Reta {
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(0.0, 3000.0),
        };
        sessao_com_escada_a_definir(reta, &[ETIQUETA_A_DEFINIR_NIVEL])
    }

    /// Escada em L com 1200 mm de patamar, marcada "A DEFINIR" de nível e de patamar.
    fn sessao_com_escada_em_l_a_definir() -> (Sessao, Id<Nivel>, Id<Nivel>, Id<Escada>) {
        let em_l = CaminhoDaEscada::EmL {
            inicio: PontoPlanta::novo(0.0, 0.0),
            canto: PontoPlanta::novo(0.0, 1500.0),
            fim: PontoPlanta::novo(1500.0, 1500.0),
            patamar: 1200.0,
        };
        sessao_com_escada_a_definir(
            em_l,
            &[ETIQUETA_A_DEFINIR_NIVEL, ETIQUETA_A_DEFINIR_PATAMAR],
        )
    }

    /// Item 12: escada em L reconhecida; confirmar os níveis e o patamar deixa o caderno sem
    /// nenhuma pendência dessa escada.
    #[test]
    fn confirmar_patamar_da_escada_em_l_zera_as_pendencias_dela() {
        let (mut sessao, n0, n1, escada) = sessao_com_escada_em_l_a_definir();
        assert!(!cad2d::caderno::pendencias(sessao.projeto()).is_empty());
        sessao.confirmar_valores_do_nivel(n0).unwrap();
        sessao.confirmar_valores_do_nivel(n1).unwrap();
        // Os níveis saem, mas o patamar ainda é pendência da escada.
        let p = sessao.projeto();
        assert_eq!(cad2d::caderno::pendencias(p).len(), 1);
        sessao.confirmar_patamar_da_escada(escada).unwrap();
        let p = sessao.projeto();
        assert!(
            cad2d::caderno::pendencias(p).is_empty(),
            "o caderno não deve pedir mais nada: {:?}",
            cad2d::caderno::pendencias(p)
        );
        assert!(cad2d::caderno::pode_exportar_pdf_final(p).is_ok());
        // Um passo de desfazer volta a marca do patamar, sem mexer no valor.
        sessao.desfazer().expect("há o que desfazer");
        let p = sessao.projeto();
        let e = p.escadas().obter(escada).unwrap();
        assert!(p.campo_a_definir(&e.etiquetas, ETIQUETA_A_DEFINIR_PATAMAR));
        assert!(matches!(e.caminho, CaminhoDaEscada::EmL { patamar, .. } if patamar == 1200.0));
    }

    /// Item 12: editar o patamar salva o valor novo e tira a marca na mesma transação. Só vale para
    /// escada em L ou em U, entre 600 e 5000 mm.
    #[test]
    fn editar_patamar_da_escada_salva_o_valor_e_tira_a_marca() {
        let (mut sessao, _, _, escada) = sessao_com_escada_em_l_a_definir();
        assert!(sessao.editar_patamar_da_escada(escada, 500.0).is_err());
        assert!(sessao.editar_patamar_da_escada(escada, 5000.1).is_err());
        sessao.editar_patamar_da_escada(escada, 1500.0).unwrap();
        let p = sessao.projeto();
        let e = p.escadas().obter(escada).unwrap();
        assert!(matches!(e.caminho, CaminhoDaEscada::EmL { patamar, .. } if patamar == 1500.0));
        assert!(!p.campo_a_definir(&e.etiquetas, ETIQUETA_A_DEFINIR_PATAMAR));
        // Um passo de desfazer volta o valor e a marca juntos.
        sessao.desfazer().expect("há o que desfazer");
        let p = sessao.projeto();
        let e = p.escadas().obter(escada).unwrap();
        assert!(matches!(e.caminho, CaminhoDaEscada::EmL { patamar, .. } if patamar == 1200.0));
        assert!(p.campo_a_definir(&e.etiquetas, ETIQUETA_A_DEFINIR_PATAMAR));
        // Escada reta não tem patamar.
        let (mut reta, _, _, escada_reta) = sessao_com_escada_entre_niveis_a_definir();
        assert!(reta.editar_patamar_da_escada(escada_reta, 1000.0).is_err());
    }

    #[test]
    fn confirmar_os_dois_niveis_da_escada_tira_a_marca_e_o_pdf_sai() {
        let (mut sessao, n0, n1, escada) = sessao_com_escada_entre_niveis_a_definir();
        let marca_da_escada = |s: &Sessao| {
            let p = s.projeto();
            p.campo_a_definir(
                &p.escadas().obter(escada).unwrap().etiquetas,
                ETIQUETA_A_DEFINIR_NIVEL,
            )
        };
        assert!(marca_da_escada(&sessao));
        // Com um nível ainda marcado, a escada segue com a marca.
        sessao.confirmar_valores_do_nivel(n0).unwrap();
        assert!(marca_da_escada(&sessao));
        // Confirmado o último nível ligado, a marca da escada sai na mesma transação.
        sessao.confirmar_valores_do_nivel(n1).unwrap();
        assert!(!marca_da_escada(&sessao));
        let p = sessao.projeto();
        assert!(
            cad2d::caderno::pendencias(p).is_empty(),
            "o caderno não deve pedir mais nada: {:?}",
            cad2d::caderno::pendencias(p)
        );
        assert!(cad2d::caderno::pode_exportar_pdf_final(p).is_ok());
        // Um passo de desfazer volta a marca da escada junto com a cota do último nível.
        sessao.desfazer().expect("há o que desfazer");
        assert!(marca_da_escada(&sessao));
    }

    #[test]
    fn salvar_o_ultimo_nivel_da_escada_tira_a_marca_da_escada() {
        let (mut sessao, n0, n1, escada) = sessao_com_escada_entre_niveis_a_definir();
        sessao.confirmar_valores_do_nivel(n0).unwrap();
        let dados = DadosDeNivel {
            nome: "Pavimento 2".into(),
            elevacao: 2800.0,
            pe_direito: 2800.0,
        };
        sessao.editar_nivel(n1, dados).unwrap();
        let p = sessao.projeto();
        assert!(!p.campo_a_definir(
            &p.escadas().obter(escada).unwrap().etiquetas,
            ETIQUETA_A_DEFINIR_NIVEL
        ));
        assert!(cad2d::caderno::pendencias(p).is_empty());
    }

    /// N2: "Salvar nível" com pé-direito novo passa o valor ao ambiente que ainda leva a marca e
    /// tira a marca dele, na mesma transação.
    #[test]
    fn salvar_nivel_passa_o_pe_direito_ao_ambiente_marcado() {
        let (mut sessao, nivel, ambiente) = sessao_com_nivel_a_definir();
        let dados = DadosDeNivel {
            nome: "Pavimento 1".into(),
            elevacao: 3060.0,
            pe_direito: 2650.0,
        };
        sessao.editar_nivel(nivel, dados).unwrap();
        let p = sessao.projeto();
        let a = p.ambientes().obter(ambiente).unwrap();
        assert_eq!(a.pe_direito, 2650.0, "o ambiente segue o pé-direito salvo");
        assert!(!p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
        // Confirmar agora não tem mais o que fazer: o botão some.
        assert!(!sessao.nivel_tem_valor_a_definir(nivel));
        // Um passo de desfazer volta o pé-direito do ambiente e a marca dele.
        sessao.desfazer().expect("há o que desfazer");
        let p = sessao.projeto();
        let a = p.ambientes().obter(ambiente).unwrap();
        assert_eq!(a.pe_direito, 2800.0);
        assert!(p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
    }

    /// N2: o ambiente com pé-direito diferente do nível não é confirmado; a mensagem diz por quê.
    #[test]
    fn confirmar_nao_confirma_ambiente_com_pe_direito_diferente_do_nivel() {
        let mut projeto = Projeto::novo("Obra");
        let mut ids = None;
        projeto
            .transacao("ambiente de outro pé-direito", |tx| {
                let pd = tx.inserir(Etiqueta {
                    nome: ETIQUETA_A_DEFINIR_PE_DIREITO.into(),
                    cor: [230, 126, 34],
                    visivel: false,
                });
                let nivel = tx.inserir(Nivel {
                    nome: "Pavimento 1".into(),
                    elevacao: 2800.0,
                    pe_direito: 2650.0,
                    ordem: 1,
                    etiquetas: Vec::new(),
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2800.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![pd],
                    codigo: 0,
                });
                ids = Some((nivel, ambiente));
                Ok(())
            })
            .unwrap();
        let (nivel, ambiente) = ids.unwrap();
        let mut sessao = Sessao::com_projeto(projeto);
        sessao.confirmar_valores_do_nivel(nivel).unwrap();
        let p = sessao.projeto();
        let a = p.ambientes().obter(ambiente).unwrap();
        assert_eq!(a.pe_direito, 2800.0, "a confirmação não muda o valor");
        assert!(
            p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO),
            "o ambiente não pode sair confirmado com outro pé-direito"
        );
        assert!(sessao.nivel_tem_valor_a_definir(nivel));
        let mensagem = sessao.mensagem();
        assert!(
            mensagem.contains("Sala") && mensagem.contains("2800") && mensagem.contains("2650"),
            "a mensagem deve dizer o motivo: {mensagem}"
        );
    }

    #[test]
    fn confirmar_valores_do_nivel_tira_as_marcas_sem_mudar_o_valor() {
        let (mut sessao, nivel, ambiente) = sessao_com_nivel_a_definir();
        sessao.confirmar_valores_do_nivel(nivel).unwrap();
        let p = sessao.projeto();
        let n = p.niveis().obter(nivel).unwrap();
        assert_eq!((n.elevacao, n.pe_direito), (2800.0, 2800.0));
        assert!(!p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA));
        assert!(!p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
        let a = p.ambientes().obter(ambiente).unwrap();
        assert!(!p.campo_a_definir(&a.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
        assert!(cad2d::caderno::pendencias(p).is_empty());
        // Sem marca sobrando, confirmar de novo não grava nada.
        sessao.confirmar_valores_do_nivel(nivel).unwrap();
        assert!(sessao.mensagem().contains("Nada a confirmar"));
    }

    #[test]
    fn detectar_nao_repete_nem_cria_quando_ja_existe() {
        let (mut sessao, nivel, _) = sessao_com_comodo();
        let antes = sessao.projeto().comodos().len();
        assert_eq!(sessao.detectar_comodos_do_nivel(nivel).unwrap(), 0);
        assert_eq!(sessao.projeto().comodos().len(), antes);
        assert!(sessao.mensagem().contains("já existem"));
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
