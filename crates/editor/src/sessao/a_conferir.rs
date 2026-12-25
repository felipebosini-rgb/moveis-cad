//! A lista "A conferir": o que entrou do Revit com alguma dúvida, uma linha por objeto e por motivo, com o
//! nível. A marca é a etiqueta "A CONFERIR: <motivo>" (`modelo::MotivoAConferir`), que a leitura põe e só a
//! pessoa tira: "Conferido" tira a daquele motivo, num passo que se desfaz com Ctrl+Z. A marca de origem
//! ("Veio do Revit") e as etiquetas dos outros motivos ficam.

use modelo::{
    Etiqueta, Id, IdQualquer, MotivoAConferir, Nivel, NomeTabela, Objeto, PREFIXO_A_CONFERIR,
    Projeto,
};

use super::Sessao;
use super::a_definir::{etiquetas_do_objeto, item_do_objeto, nivel_do_objeto, qual_e_a_abertura};
use crate::abas::Aba;
use crate::medida::formatar_mm;

/// Uma linha da lista: um objeto e um motivo. O objeto com dois motivos tem duas.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaAConferir {
    pub objeto: IdQualquer,
    /// O nome da etiqueta que o "Conferido" tira.
    pub marca: String,
    /// O motivo curto, como está na etiqueta depois do prefixo: "sem desenho salvo".
    pub motivo: String,
    /// O motivo por extenso. Vazio para um motivo que esta versão não conhece.
    pub explicacao: String,
    /// Qual é o objeto: "Parede de 4000 mm, espessura 150 mm, altura 2700 mm".
    pub descricao: String,
    /// O nome do nível do objeto. Vazio se ele não tem nível.
    pub nivel: String,
    /// O objeto se seleciona. Cômodo, piso, forro e nível não se selecionam no desenho.
    pub selecionavel: bool,
}

/// Todos os objetos de um projeto que levam alguma etiqueta, com as etiquetas deles.
fn objetos_com_etiquetas(projeto: &Projeto) -> impl Iterator<Item = (IdQualquer, &[Id<Etiqueta>])> {
    macro_rules! tabelas {
        ($primeira:ident $(, $outra:ident)*) => {
            projeto.$primeira().iter().map(|(id, o)| (IdQualquer::de(id), o.etiquetas.as_slice()))
            $(.chain(
                projeto.$outra().iter().map(|(id, o)| (IdQualquer::de(id), o.etiquetas.as_slice())),
            ))*
        };
    }
    tabelas!(
        niveis, ambientes, paredes, aberturas, comodos, pisos, forros, pilares, vigas, lajes,
        coberturas, escadas, pontos, moveis, malhas
    )
    .filter(|(_, etiquetas)| !etiquetas.is_empty())
}

/// As etiquetas "A CONFERIR: <motivo>" do projeto. A que esta versão não conhece também entra: a marca de um
/// programa mais novo não pode ficar presa no objeto sem a pessoa ver.
fn marcas_a_conferir(projeto: &Projeto) -> Vec<(Id<Etiqueta>, &str)> {
    projeto
        .etiquetas()
        .iter()
        .filter(|(_, e)| e.nome.starts_with(PREFIXO_A_CONFERIR))
        .map(|(id, e)| (id, e.nome.as_str()))
        .collect()
}

/// As marcas a conferir de um objeto, sem repetir nome (duas etiquetas de mesmo nome são uma linha só).
fn marcas_do_objeto<'a>(
    marcas: &[(Id<Etiqueta>, &'a str)],
    etiquetas: &[Id<Etiqueta>],
) -> Vec<&'a str> {
    let mut nomes: Vec<&str> = marcas
        .iter()
        .filter(|(id, _)| etiquetas.contains(id))
        .map(|(_, nome)| *nome)
        .collect();
    nomes.sort_unstable();
    nomes.dedup();
    nomes
}

/// Qual é o objeto, em texto. O nome que ele tem ou, sem nome, o tipo e as medidas.
fn descricao_do_objeto(projeto: &Projeto, objeto: IdQualquer) -> String {
    let u = objeto.id;
    let com_nome = |nome: Option<&str>| {
        let tipo = maiuscula(objeto.tabela.singular());
        match nome.map(str::trim).filter(|n| !n.is_empty()) {
            Some(nome) => format!("{tipo} {nome}"),
            None => tipo,
        }
    };
    let do_comodo = |comodo| projeto.comodos().obter(comodo).map(|c| c.nome.as_str());
    let nome = match objeto.tabela {
        NomeTabela::Paredes => {
            if let Some(p) = projeto.paredes().obter(Id::de_uuid(u)) {
                let comprimento = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
                return format!(
                    "Parede de {}, espessura {}, altura {}",
                    formatar_mm(comprimento),
                    formatar_mm(p.espessura),
                    formatar_mm(p.altura)
                );
            }
            None
        }
        NomeTabela::Aberturas => {
            if let Some(texto) = qual_e_a_abertura(projeto, objeto, None) {
                return texto;
            }
            None
        }
        // O objeto trazido de fora já tem nome próprio, e "Objeto de malha" não diz nada para a pessoa.
        NomeTabela::Malhas => {
            let nome = projeto
                .malhas()
                .obter(Id::de_uuid(u))
                .map(|o| o.nome.trim());
            return match nome.filter(|n| !n.is_empty()) {
                Some(nome) => format!("Objeto {nome}"),
                None => "Objeto sem nome".to_owned(),
            };
        }
        NomeTabela::Pisos => projeto
            .pisos()
            .obter(Id::de_uuid(u))
            .and_then(|p| do_comodo(p.comodo)),
        NomeTabela::Forros => projeto
            .forros()
            .obter(Id::de_uuid(u))
            .and_then(|f| do_comodo(f.comodo)),
        NomeTabela::Niveis => projeto
            .niveis()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Ambientes => projeto
            .ambientes()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Comodos => do_comodo(Id::de_uuid(u)),
        NomeTabela::Pilares => projeto
            .pilares()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Vigas => projeto
            .vigas()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Lajes => projeto
            .lajes()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        NomeTabela::Moveis => projeto
            .moveis()
            .obter(Id::de_uuid(u))
            .map(|o| o.nome.as_str()),
        _ => None,
    };
    com_nome(nome)
}

fn maiuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    letras
        .next()
        .map(|c| c.to_uppercase().chain(letras).collect())
        .unwrap_or_default()
}

impl Sessao {
    /// Quantas linhas a lista "A conferir" tem agora. É barata: a barra de status pergunta a cada mudança.
    pub fn total_a_conferir(&self) -> usize {
        let marcas = marcas_a_conferir(&self.projeto);
        if marcas.is_empty() {
            return 0;
        }
        objetos_com_etiquetas(&self.projeto)
            .map(|(_, etiquetas)| marcas_do_objeto(&marcas, etiquetas).len())
            .sum()
    }

    /// A lista "A conferir", por nível (de baixo para cima; sem nível no fim), motivo e objeto. Só lê o
    /// projeto.
    pub fn linhas_a_conferir(&self) -> Vec<LinhaAConferir> {
        let projeto = &self.projeto;
        let marcas = marcas_a_conferir(projeto);
        if marcas.is_empty() {
            return Vec::new();
        }
        let mut niveis: Vec<(Id<Nivel>, &Nivel)> = projeto.niveis().iter().collect();
        niveis.sort_by(|(_, a), (_, b)| {
            a.elevacao
                .total_cmp(&b.elevacao)
                .then(a.ordem.cmp(&b.ordem))
        });
        let mut linhas: Vec<(usize, LinhaAConferir)> = Vec::new();
        for (objeto, etiquetas) in objetos_com_etiquetas(projeto) {
            let nomes = marcas_do_objeto(&marcas, etiquetas);
            if nomes.is_empty() {
                continue;
            }
            let nivel = nivel_do_objeto(projeto, objeto);
            let lugar = niveis
                .iter()
                .position(|(id, _)| Some(*id) == nivel)
                .unwrap_or(niveis.len());
            let nome_do_nivel = niveis.get(lugar).map(|(_, n)| n.nome.clone());
            let descricao = descricao_do_objeto(projeto, objeto);
            for marca in nomes {
                linhas.push((
                    lugar,
                    LinhaAConferir {
                        objeto,
                        marca: marca.to_owned(),
                        motivo: marca[PREFIXO_A_CONFERIR.len()..].trim().to_owned(),
                        explicacao: MotivoAConferir::da_etiqueta(marca)
                            .map(|m| m.explicacao().to_owned())
                            .unwrap_or_default(),
                        descricao: descricao.clone(),
                        nivel: nome_do_nivel.clone().unwrap_or_default(),
                        selecionavel: item_do_objeto(objeto).is_some(),
                    },
                ));
            }
        }
        linhas.sort_by(|(la, a), (lb, b)| {
            (la, &a.marca, &a.descricao, a.objeto).cmp(&(lb, &b.marca, &b.descricao, b.objeto))
        });
        linhas.into_iter().map(|(_, linha)| linha).collect()
    }

    /// "Conferido": tira de `objeto` só a etiqueta de nome `marca`, num passo de desfazer. Nenhuma medida
    /// muda, e as outras etiquetas ficam. Recusa marca que não é "A CONFERIR", a que já saiu, o objeto que
    /// não existe mais e o projeto somente leitura.
    pub fn conferir(&mut self, objeto: IdQualquer, marca: &str) -> Result<(), String> {
        if !marca.starts_with(PREFIXO_A_CONFERIR) {
            return Err("Essa etiqueta não é de conferência.".to_owned());
        }
        let etiquetas = etiquetas_do_objeto(&self.projeto, objeto)
            .ok_or_else(|| "Esse objeto não existe mais no projeto.".to_owned())?;
        let saem = self.projeto.marcas_a_definir(etiquetas, &[marca]);
        if saem.is_empty() {
            return Err("Esse motivo já foi conferido.".to_owned());
        }
        let descricao = descricao_do_objeto(&self.projeto, objeto);
        let motivo = marca[PREFIXO_A_CONFERIR.len()..].trim();
        self.aplicar_no_projeto(|projeto| {
            projeto.transacao("Conferido", |tx| tirar_etiquetas(tx, objeto, &saem))
        })?;
        self.mensagem = format!("Conferido: {descricao} ({motivo}).");
        Ok(())
    }

    /// Seleciona o objeto e o enquadra na vista que está na tela (nas duas, com a tela dividida). O erro diz
    /// por que ele não aparece e o que fazer; aí a seleção já mudou, se o objeto se seleciona.
    pub fn ver_objeto_a_conferir(&mut self, objeto: IdQualquer) -> Result<(), String> {
        self.selecionar_objeto_a_definir(objeto)?;
        let mut apareceu = false;
        if self.abas().esta_visivel(Aba::Planta) {
            apareceu |= self.enquadrar_selecao_na_planta();
        }
        if self.abas().esta_visivel(Aba::Vista3d) && !self.ids_destacados().is_empty() {
            self.enquadrar_selecao();
            apareceu = true;
        }
        if apareceu {
            return Ok(());
        }
        let onde = nivel_do_objeto(&self.projeto, objeto)
            .and_then(|n| self.projeto.niveis().obter(n))
            .map(|n| format!(" Ele está no nível {}.", n.nome))
            .unwrap_or_default();
        Err(format!(
            "O objeto está selecionado, mas não aparece na vista atual.{onde} Escolha a planta do nível dele ou abra a vista 3D e clique de novo."
        ))
    }
}

/// Tira as etiquetas `saem` de `objeto`, na tabela dele.
fn tirar_etiquetas(
    tx: &mut modelo::Tx<'_>,
    objeto: IdQualquer,
    saem: &[Id<Etiqueta>],
) -> Result<(), modelo::Erro> {
    fn de<T: Objeto>(
        tx: &mut modelo::Tx<'_>,
        id: Id<T>,
        lista: impl FnOnce(&mut T) -> &mut Vec<Id<Etiqueta>>,
        saem: &[Id<Etiqueta>],
    ) -> Result<(), modelo::Erro> {
        tx.alterar(id, |o| lista(o).retain(|e| !saem.contains(e)))
    }
    macro_rules! por_tabela {
        ($($tabela:ident => $tipo:ident),* $(,)?) => {
            match objeto.tabela {
                $(NomeTabela::$tabela => {
                    de(tx, Id::<modelo::$tipo>::de_uuid(objeto.id), |o| &mut o.etiquetas, saem)
                })*
                // `etiquetas_do_objeto` já recusou as outras tabelas.
                _ => Ok(()),
            }
        };
    }
    por_tabela!(
        Niveis => Nivel, Ambientes => Ambiente, Paredes => Parede, Aberturas => Abertura,
        Comodos => Comodo, Pisos => Piso, Forros => Forro, Pilares => Pilar, Vigas => Viga,
        Lajes => Laje, Coberturas => Cobertura, Escadas => Escada, Pontos => Ponto,
        Moveis => Movel, Malhas => ObjetoMalha,
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Abertura, Ambiente, Comodo, ETIQUETA_VEIO_DO_REVIT, Fase, LadoReferencia,
        MotivoAConferir::*, ObjetoMalha, Parede, PontoPlanta, Recurso, TipoAbertura, Transformacao,
        Uuid,
    };

    use crate::selecao::Item;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    fn parede(ambiente: Id<Ambiente>, y: f64, etiquetas: Vec<Id<Etiqueta>>) -> Parede {
        Parede {
            ambiente,
            nivel: None,
            inicio: pt(0.0, y),
            fim: pt(4000.0, y),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas,
        }
    }

    /// Um pavimento em cima de um térreo. No térreo, uma parede com dois motivos, uma janela, um cômodo e um
    /// objeto trazido, com um motivo cada; em cima, uma parede só com a marca de origem.
    struct Cena {
        sessao: Sessao,
        parede: IdQualquer,
        janela: IdQualquer,
        comodo: IdQualquer,
        malha: IdQualquer,
        sem_duvida: IdQualquer,
    }

    /// Com `marcas` desligado, o mesmo projeto (com os mesmos Ids) sem etiqueta nenhuma nos objetos.
    fn cena_com(marcas: bool) -> Cena {
        let mut projeto = Projeto::novo("Teste A CONFERIR");
        let ids: [Uuid; 9] = std::array::from_fn(|i| Uuid::from_u128(0x5000 + i as u128));
        let (terreo, pavimento) = (Id::de_uuid(ids[0]), Id::de_uuid(ids[1]));
        let (sala, em_cima) = (Id::de_uuid(ids[2]), Id::de_uuid(ids[3]));
        let (da_parede, da_janela) = (
            Id::<Parede>::de_uuid(ids[4]),
            Id::<Abertura>::de_uuid(ids[5]),
        );
        let (do_comodo, da_malha) = (
            Id::<Comodo>::de_uuid(ids[6]),
            Id::<ObjetoMalha>::de_uuid(ids[7]),
        );
        let da_limpa = Id::<Parede>::de_uuid(ids[8]);
        projeto
            .transacao("montar", |tx| {
                let origem = tx.etiqueta_de_nome(ETIQUETA_VEIO_DO_REVIT, [120; 3]);
                let mut com = |motivos: &[MotivoAConferir]| {
                    let mut lista = vec![origem];
                    lista.extend(
                        motivos
                            .iter()
                            .map(|m| tx.etiqueta_de_nome(m.etiqueta(), [230, 126, 34])),
                    );
                    if marcas { lista } else { Vec::new() }
                };
                let etiquetas_da_parede = com(&[PontaSimplificada, AlturaOuEspessura]);
                let etiquetas_da_janela = com(&[PeitorilSimplificado]);
                let etiquetas_em_caixa = com(&[FormaEmCaixa]);
                let so_origem = com(&[]);
                for (id, nome, elevacao, ordem) in [
                    (pavimento, "Pavimento 1", 2700.0, 1),
                    (terreo, "Térreo", 0.0, 0),
                ] {
                    tx.inserir_com_id(
                        id,
                        Nivel {
                            nome: nome.into(),
                            elevacao,
                            pe_direito: 2700.0,
                            ordem,
                            etiquetas: so_origem.clone(),
                        },
                    )?;
                }
                for (id, nome, nivel, codigo) in [
                    (sala, "Sala", terreo, 1),
                    (em_cima, "Em cima", pavimento, 2),
                ] {
                    tx.inserir_com_id(
                        id,
                        Ambiente {
                            nome: nome.into(),
                            pe_direito: 2700.0,
                            ordem: 0,
                            nivel: Some(nivel),
                            etiquetas: so_origem.clone(),
                            codigo,
                        },
                    )?;
                }
                tx.inserir_com_id(da_parede, parede(sala, 0.0, etiquetas_da_parede))?;
                tx.inserir_com_id(da_limpa, parede(em_cima, 0.0, so_origem.clone()))?;
                tx.inserir_com_id(
                    da_janela,
                    Abertura {
                        parede: da_parede,
                        tipo: TipoAbertura::Janela,
                        posicao: 500.0,
                        largura: 1000.0,
                        altura: 1100.0,
                        peitoril: 900.0,
                        sentido: None,
                        detalhe: None,
                        fase: Fase::Existente,
                        etiquetas: etiquetas_da_janela,
                    },
                )?;
                tx.inserir_com_id(
                    do_comodo,
                    Comodo {
                        nome: "Estar".into(),
                        nivel: terreo,
                        ambiente: Some(sala),
                        contorno: vec![pt(0.0, 0.0), pt(3000.0, 0.0), pt(3000.0, 3000.0)],
                        pe_direito: None,
                        etiquetas: etiquetas_em_caixa.clone(),
                        medidas_travadas: Vec::new(),
                    },
                )?;
                let recurso = tx.inserir_com_id(
                    Id::de_uuid(Uuid::from_u128(0x6000)),
                    Recurso {
                        hash: "a".repeat(64),
                        extensao: "glb".into(),
                        nome_original: "cadeira.glb".into(),
                    },
                );
                recurso?;
                tx.inserir_com_id(
                    da_malha,
                    ObjetoMalha {
                        credito: None,
                        parametrico: None,
                        ambiente: sala,
                        recurso: Id::de_uuid(Uuid::from_u128(0x6000)),
                        nome: "Cadeira".into(),
                        posicao: Transformacao::identidade(),
                        dicas: None,
                        etiquetas: etiquetas_em_caixa,
                        partes_ocultas: vec![],
                        mm_por_unidade: None,
                        impressoes_das_partes: vec![],
                        quarentena: None,
                        partes_em_quarentena: vec![],
                        impressoes_das_partes_em_quarentena: vec![],
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        laudo: None,
                    },
                )?;
                Ok(())
            })
            .unwrap();
        Cena {
            sessao: Sessao::com_projeto(projeto),
            parede: IdQualquer::de(da_parede),
            janela: IdQualquer::de(da_janela),
            comodo: IdQualquer::de(do_comodo),
            malha: IdQualquer::de(da_malha),
            sem_duvida: IdQualquer::de(da_limpa),
        }
    }

    fn cena() -> Cena {
        cena_com(true)
    }

    fn nomes(s: &Sessao, objeto: IdQualquer) -> Vec<String> {
        etiquetas_do_objeto(s.projeto(), objeto)
            .expect("o objeto existe")
            .iter()
            .map(|e| s.projeto().etiquetas().obter(*e).unwrap().nome.clone())
            .collect()
    }

    fn passos(s: &Sessao) -> usize {
        s.passos_desfazer.len()
    }

    #[test]
    fn a_lista_diz_o_nivel_o_objeto_e_o_motivo_e_so_tem_o_que_ha_a_conferir() {
        let c = cena();
        let linhas = c.sessao.linhas_a_conferir();
        let vistas: Vec<(&str, &str, &str, bool)> = linhas
            .iter()
            .map(|l| {
                (
                    l.nivel.as_str(),
                    l.motivo.as_str(),
                    l.descricao.as_str(),
                    l.selecionavel,
                )
            })
            .collect();
        let da_parede = "Parede de 4000 mm, espessura 150 mm, altura 2700 mm";
        assert_eq!(
            vistas,
            [
                ("Térreo", "altura ou espessura", da_parede, true),
                ("Térreo", "forma em caixa", "Cômodo Estar", false),
                ("Térreo", "forma em caixa", "Objeto Cadeira", true),
                (
                    "Térreo",
                    "peitoril simplificado",
                    "Janela de 1000 x 1100 mm, peitoril 900 mm, a 500 mm do início da parede",
                    true
                ),
                ("Térreo", "ponta simplificada", da_parede, true),
            ]
        );
        assert_eq!(c.sessao.total_a_conferir(), linhas.len());
        assert!(linhas.iter().all(|l| l.objeto != c.sem_duvida));
        assert_eq!(linhas[0].explicacao, AlturaOuEspessura.explicacao());
        assert_eq!(linhas[0].marca, AlturaOuEspessura.etiqueta());
    }

    #[test]
    fn projeto_sem_marca_tem_a_lista_vazia() {
        for s in [
            Sessao::com_projeto(Projeto::novo("Vazio")),
            cena_com(false).sessao,
        ] {
            assert!(s.linhas_a_conferir().is_empty());
            assert_eq!(s.total_a_conferir(), 0);
        }
    }

    #[test]
    fn conferido_tira_so_aquele_motivo_e_desfazer_e_refazer_acompanham() {
        let mut c = cena();
        let (parede, passos_antes) = (c.parede, passos(&c.sessao));
        let medidas = |s: &Sessao| {
            let mut p = s
                .projeto()
                .obter(Id::<Parede>::de_uuid(parede.id))
                .unwrap()
                .clone();
            p.etiquetas.clear();
            p
        };
        let antes = medidas(&c.sessao);
        let todas = nomes(&c.sessao, parede);
        c.sessao
            .conferir(parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        let sobraram = [ETIQUETA_VEIO_DO_REVIT, PontaSimplificada.etiqueta()];
        assert_eq!(nomes(&c.sessao, parede), sobraram);
        assert_eq!(medidas(&c.sessao), antes, "nenhuma medida muda");
        assert_eq!(passos(&c.sessao), passos_antes + 1, "um passo só");
        assert_eq!(c.sessao.total_a_conferir(), 4);
        assert!(
            c.sessao
                .mensagem()
                .starts_with("Conferido: Parede de 4000 mm")
        );

        c.sessao.desfazer();
        assert_eq!(nomes(&c.sessao, parede), todas);
        assert_eq!(c.sessao.total_a_conferir(), 5);
        c.sessao.refazer();
        assert_eq!(nomes(&c.sessao, parede), sobraram);

        c.sessao
            .conferir(parede, PontaSimplificada.etiqueta())
            .unwrap();
        assert_eq!(nomes(&c.sessao, parede), [ETIQUETA_VEIO_DO_REVIT]);
        assert!(
            c.sessao
                .linhas_a_conferir()
                .iter()
                .all(|l| l.objeto != parede)
        );
    }

    #[test]
    fn cada_tipo_marcado_se_confere() {
        let mut c = cena();
        for l in c.sessao.linhas_a_conferir() {
            c.sessao.conferir(l.objeto, &l.marca).unwrap();
        }
        assert_eq!(c.sessao.total_a_conferir(), 0);
        for o in [c.parede, c.janela, c.comodo, c.malha, c.sem_duvida] {
            assert_eq!(nomes(&c.sessao, o), [ETIQUETA_VEIO_DO_REVIT]);
        }
    }

    /// A marca que esta versão não conhece não pode ficar presa no objeto.
    #[test]
    fn a_marca_de_um_programa_mais_novo_aparece_e_tambem_sai() {
        let mut c = cena();
        let parede = Id::<Parede>::de_uuid(c.sem_duvida.id);
        c.sessao
            .projeto
            .transacao("marca nova", |tx| {
                let nova = tx.etiqueta_de_nome("A CONFERIR: motivo novo", [0; 3]);
                tx.alterar(parede, |p| p.etiquetas.push(nova))
            })
            .unwrap();
        let linha = c.sessao.linhas_a_conferir().pop().unwrap();
        assert_eq!(
            (linha.nivel.as_str(), linha.motivo.as_str()),
            ("Pavimento 1", "motivo novo")
        );
        assert_eq!(linha.explicacao, "");
        c.sessao.conferir(linha.objeto, &linha.marca).unwrap();
        assert_eq!(nomes(&c.sessao, linha.objeto), [ETIQUETA_VEIO_DO_REVIT]);
    }

    #[test]
    fn conferir_recusa_o_que_nao_e_dele_sem_mudar_nada() {
        let mut c = cena();
        let (parede, passos_antes) = (c.parede, passos(&c.sessao));
        let marca = AlturaOuEspessura.etiqueta();
        let fantasma = IdQualquer::de(Id::<Parede>::novo());
        for (objeto, nome, trecho) in [
            (parede, ETIQUETA_VEIO_DO_REVIT, "não é de conferência"),
            (parede, FormaEmCaixa.etiqueta(), "já foi conferido"),
            (fantasma, marca, "não existe mais"),
        ] {
            let erro = c.sessao.conferir(objeto, nome).unwrap_err();
            assert!(erro.contains(trecho), "{erro}");
        }
        c.sessao.definir_somente_leitura(true);
        let erro = c.sessao.conferir(parede, marca).unwrap_err();
        assert!(erro.contains("somente leitura"), "{erro}");
        assert_eq!(passos(&c.sessao), passos_antes);
        assert_eq!(c.sessao.total_a_conferir(), 5);
    }

    #[test]
    fn ver_seleciona_e_enquadra_na_vista_da_tela() {
        let mut c = cena();
        c.sessao.abas_mut().selecionar(Aba::Vista3d);
        let camera = *c.sessao.camera();
        c.sessao.ver_objeto_a_conferir(c.parede).unwrap();
        let da_parede = Item::Parede(Id::de_uuid(c.parede.id));
        assert_eq!(c.sessao.selecao().itens().collect::<Vec<_>>(), [da_parede]);
        assert_ne!(*c.sessao.camera(), camera, "a câmera enquadrou a parede");

        // A planta gerada mostra o térreo: a parede dele aparece, e a de cima diz em que nível está.
        c.sessao.abas_mut().selecionar(Aba::Planta);
        c.sessao
            .planta_com(|p, m| p.escolher_vista(m, crate::planta::OpcaoDeVista::Planta, None))
            .expect("a planta do nível escolhe");
        c.sessao.ver_objeto_a_conferir(c.parede).unwrap();
        let erro = c.sessao.ver_objeto_a_conferir(c.sem_duvida).unwrap_err();
        assert!(erro.contains("no nível Pavimento 1"), "{erro}");
        let erro = c.sessao.ver_objeto_a_conferir(c.comodo).unwrap_err();
        assert!(erro.contains("não se seleciona"), "{erro}");
        let fantasma = IdQualquer::de(Id::<Parede>::novo());
        let erro = c.sessao.ver_objeto_a_conferir(fantasma).unwrap_err();
        assert!(erro.contains("não existe mais"), "{erro}");
    }

    /// O caderno olha a marca só em parede, abertura, cobertura e ponto (`cad2d::caderno::pendencias`). Um
    /// objeto com dois motivos é uma pendência só, que só sai quando os dois saem.
    #[test]
    fn a_marca_segura_o_pdf_final_so_na_parede_e_na_abertura_e_conferir_libera() {
        use cad2d::caderno::{TipoDePendencia, pendencias};
        let mut c = cena();
        let marcados = |s: &Sessao| -> Vec<IdQualquer> {
            pendencias(s.projeto())
                .into_iter()
                .filter(|p| p.tipo == TipoDePendencia::ItemNaoConferido)
                .filter_map(|p| p.objeto)
                .collect()
        };
        let mut antes = marcados(&c.sessao);
        antes.sort_unstable();
        let mut esperados = vec![c.parede, c.janela];
        esperados.sort_unstable();
        assert_eq!(
            antes, esperados,
            "cômodo e objeto trazido não são pendência"
        );

        c.sessao
            .conferir(c.janela, PeitorilSimplificado.etiqueta())
            .unwrap();
        assert_eq!(marcados(&c.sessao), [c.parede]);
        c.sessao
            .conferir(c.parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        assert_eq!(marcados(&c.sessao), [c.parede], "falta um motivo");
        c.sessao
            .conferir(c.parede, PontaSimplificada.etiqueta())
            .unwrap();
        assert!(marcados(&c.sessao).is_empty());
        // Sem marca, sobram as mesmas pendências do projeto que nunca foi marcado.
        assert_eq!(
            pendencias(c.sessao.projeto()),
            pendencias(cena_com(false).sessao.projeto())
        );
    }

    #[test]
    fn as_marcas_nao_mudam_os_quantitativos_nem_o_ifc() {
        let (com, sem) = (cena_com(true).sessao, cena_com(false).sessao);
        assert_ne!(com.projeto().paredes(), sem.projeto().paredes());
        for perfil in super::super::perfis_de_quantitativos() {
            let sai = |s: &Sessao| quantitativos::exportar::exportar(s.projeto(), &perfil).unwrap();
            assert_eq!(format!("{:?}", sai(&com)), format!("{:?}", sai(&sem)));
        }
        for perfil in super::super::perfis_de_ifc() {
            let sai = |s: &Sessao| ifc::exportar(s.projeto(), &perfil, 1_800_000_000).unwrap();
            assert_eq!(format!("{:?}", sai(&com)), format!("{:?}", sai(&sem)));
        }
    }

    /// Salvar e reabrir o `.axarq` guarda as marcas e o que já foi conferido.
    #[test]
    fn salvar_e_reabrir_guarda_as_marcas_e_o_que_ja_foi_conferido() {
        use arquivo::{Configuracao, Documento};
        let mut c = cena();
        c.sessao
            .conferir(c.parede, AlturaOuEspessura.etiqueta())
            .unwrap();
        let mut projeto = c.sessao.projeto().clone();
        // O conteúdo da cadeira é inventado: sem ele, o arquivo não grava o objeto.
        projeto
            .transacao("tirar a cadeira", |tx| {
                tx.remover(Id::<ObjetoMalha>::de_uuid(c.malha.id))?;
                tx.remover(Id::<Recurso>::de_uuid(Uuid::from_u128(0x6000)))
            })
            .unwrap();
        let esperadas = Sessao::com_projeto(projeto.clone()).linhas_a_conferir();
        assert_eq!(esperadas.len(), 3);

        let pasta = std::env::temp_dir().join(format!("axiordos-a-conferir-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&pasta).unwrap();
        let cfg = || Configuracao {
            pasta_recuperacao: Some(pasta.join("recuperacao")),
            ..Configuracao::padrao()
        };
        let caminho = pasta.join("obra.axarq");
        let mut documento = Documento::novo(&projeto, cfg()).unwrap();
        documento.salvar_como(&caminho, &projeto).unwrap();
        documento.fechar().unwrap();
        let aberto = Documento::abrir_somente_leitura(&caminho, cfg()).unwrap();
        let s = Sessao::com_projeto(aberto.projeto);
        assert_eq!(s.linhas_a_conferir(), esperadas);
        assert_eq!(
            nomes(&s, c.parede),
            [ETIQUETA_VEIO_DO_REVIT, PontaSimplificada.etiqueta()]
        );
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    /// Milhares de marcas: a conta e a lista andam pelo projeto uma vez só.
    #[test]
    fn lista_grande_conta_certo_e_uma_por_uma_sai() {
        const PAREDES: usize = 5_000;
        let mut projeto = Projeto::novo("Grande");
        projeto
            .transacao("montar", |tx| {
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                    codigo: 0,
                });
                let marcas = [Comprimento, SemDesenhoSalvo]
                    .map(|m| tx.etiqueta_de_nome(m.etiqueta(), [0; 3]))
                    .to_vec();
                for i in 0..PAREDES {
                    tx.inserir(parede(ambiente, 500.0 * i as f64, marcas.clone()));
                }
                Ok(())
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        let linhas = s.linhas_a_conferir();
        assert_eq!(linhas.len(), 2 * PAREDES);
        assert_eq!(s.total_a_conferir(), 2 * PAREDES);
        assert_eq!(linhas[0].nivel, "", "sem nível no projeto");
        s.conferir(linhas[0].objeto, &linhas[0].marca).unwrap();
        assert_eq!(s.total_a_conferir(), 2 * PAREDES - 1);
    }

    /// O caminho inteiro: a leitura marca, a pessoa confere, e trazer o arquivo de novo não devolve a marca.
    #[cfg(feature = "ifc_leitura")]
    #[test]
    fn trazer_o_arquivo_de_novo_nao_devolve_a_marca_conferida() {
        use leitor_ifc::{
            Opcoes, OpcoesConversao, OpcoesDoRevit, SuspeitaDoRevit, converter_bytes,
        };
        let perfil = super::super::perfis_de_ifc().remove(0);
        let ifc = ifc::exportar(cena_com(false).sessao.projeto(), &perfil, 1_800_000_000)
            .unwrap()
            .arquivos
            .remove(ifc::NOME_DO_IFC)
            .unwrap();
        let texto = String::from_utf8(ifc.clone()).unwrap();
        let guid = texto
            .lines()
            .find(|l| l.contains("=IFCWALL") || l.contains("= IFCWALL"))
            .and_then(|l| l.split('\'').nth(1))
            .expect("a parede no arquivo")
            .to_owned();
        let opcoes = OpcoesConversao {
            revit: OpcoesDoRevit::ligadas(),
            suspeitas_do_revit: [Comprimento, FormaEmCaixa]
                .map(|motivo| SuspeitaDoRevit {
                    global_id: guid.clone(),
                    motivo,
                    diferenca_mm: None,
                })
                .to_vec(),
            ..OpcoesConversao::default()
        };
        let conversao = converter_bytes(ifc, &Opcoes::default(), &opcoes).unwrap();
        let mut s = Sessao::com_projeto(Projeto::novo("Obra"));
        s.aplicar_ifc(&conversao, true, "casa.rvt").unwrap();
        let linhas = s.linhas_a_conferir();
        assert_eq!(linhas.len(), 2);
        let parede = linhas[0].objeto;
        assert_eq!(linhas[0].marca, Comprimento.etiqueta());

        s.conferir(parede, Comprimento.etiqueta()).unwrap();
        let depois = nomes(&s, parede);
        assert_eq!(depois, [ETIQUETA_VEIO_DO_REVIT, FormaEmCaixa.etiqueta()]);
        s.aplicar_ifc(&conversao, true, "casa.rvt").unwrap();
        assert_eq!(nomes(&s, parede), depois, "a marca tirada não volta");
        assert_eq!(s.total_a_conferir(), 1);
    }
}
