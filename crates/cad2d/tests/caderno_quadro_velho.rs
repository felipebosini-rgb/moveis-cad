//! Quadros velhos do caderno (contrato A6): o programa acusa o quadro gravado que não confere mais
//! com o projeto, sem reescrevê-lo. Casa do briefing D7 (`tests/comum/casa_d7.rs`).

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    CAMPO_FASE_CADERNO, CARIMBO_PENDENCIA, DadosDoCarimboDoCaderno, OpcoesDoCaderno,
    OpcoesDoCadernoDosMoveis, QuadroDoCaderno, QuadroVelho, SelecaoDeMoveis, TipoDeCaderno,
    TipoDePendencia, aplicar, aplicar_caderno_dos_moveis, caderno_da_prancha, gerar,
    gerar_caderno_dos_moveis, gerar_quadros_arquitetura, marcar_prancha_editada,
    pendencias_do_caderno, quadros_velhos, quadros_velhos_de, selo_da_prancha_na_exportacao,
};
use cad2d::vistas::camadas;
use modelo::{
    Abertura, Ambiente, Chapa, Comodo, Desenho2D, DonoDesenho, Fase, Forma2D, Forro, Id,
    LadoReferencia, Medida, Movel, Nivel, Parede, Piso, PontoPlanta, Projeto, TipoAbertura,
    TipoDaVista,
};

/// A casa-teste completa com o caderno da arquitetura gerado e aplicado.
fn casa_com_arquitetura() -> casa_d7::CasaD7 {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar o caderno da arquitetura");
    casa
}

/// Gera e aplica o caderno dos móveis, com todos os móveis.
fn aplicar_caderno_dos_moveis_de_tudo(projeto: &mut Projeto) {
    let op = OpcoesDoCadernoDosMoveis::default();
    let pl = gerar_caderno_dos_moveis(
        projeto,
        &op,
        &SelecaoDeMoveis::Todos,
        &DadosDoCarimboDoCaderno::default(),
    );
    aplicar_caderno_dos_moveis(projeto, &pl).expect("aplicar o caderno dos móveis");
}

/// Os textos da camada `AX-QUADRO` que o projeto geraria agora, na ordem.
fn textos_do_quadro_atual(projeto: &Projeto) -> Vec<String> {
    gerar_quadros_arquitetura(projeto, (35.0, 270.0), 1.0)
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// Os textos da camada `AX-QUADRO` gravados nas folhas das pranchas, na ordem.
fn textos_do_quadro_gravado(projeto: &Projeto) -> Vec<String> {
    projeto
        .vista()
        .desenhos()
        .iter()
        .filter(|(_, d)| matches!(d.dono, DonoDesenho::Prancha { .. }))
        .flat_map(|(_, d)| d.documento.folhas.iter().flat_map(|f| f.entidades.iter()))
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

fn mudar_porta_de_900(projeto: &mut Projeto, largura: f64) {
    let porta = projeto
        .aberturas()
        .iter()
        .find(|(_, a)| a.tipo == TipoAbertura::Porta && (a.largura == 900.0 || a.largura == 1000.0))
        .map(|(id, _)| id)
        .expect("a casa-teste tem a porta de 900 mm (ou 1000 mm, depois da mudança)");
    projeto
        .transacao("mudar a porta", |tx| {
            tx.alterar(porta, |a: &mut Abertura| a.largura = largura)
        })
        .expect("alterar a porta");
}

/// Reprodução (A6, primeiro passo): porta de 900 mudada para 1000 depois de gerar o caderno. O quadro
/// gravado continua com o texto antigo e o projeto geraria outro. Hoje o programa não acusa isso.
#[test]
fn reproducao_porta_900_para_1000_deixa_quadro_gravado_diferente_do_atual() {
    let mut casa = casa_com_arquitetura();
    assert_eq!(
        textos_do_quadro_gravado(&casa.projeto),
        textos_do_quadro_atual(&casa.projeto),
        "recém-gerado: quadro gravado e atual são iguais"
    );
    let gravado_antes = textos_do_quadro_gravado(&casa.projeto);
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let gravado_depois = textos_do_quadro_gravado(&casa.projeto);
    assert_eq!(
        gravado_depois, gravado_antes,
        "o quadro gravado não muda sozinho"
    );
    assert_ne!(
        gravado_depois,
        textos_do_quadro_atual(&casa.projeto),
        "o quadro gravado ficou velho"
    );
}

#[test]
fn recem_gerado_nao_tem_quadro_velho() {
    let mut casa = casa_com_arquitetura();
    aplicar_caderno_dos_moveis_de_tudo(&mut casa.projeto);
    assert!(
        quadros_velhos(&casa.projeto).is_empty(),
        "o caderno que acabou de ser gerado não tem quadro velho"
    );
}

#[test]
fn porta_900_para_1000_acusa_so_o_quadro_de_esquadrias() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let velhos = quadros_velhos(&casa.projeto);
    assert_eq!(velhos.len(), 1, "um só quadro velho: {velhos:?}");
    assert_eq!(velhos[0].quadro, QuadroDoCaderno::Esquadrias);
    assert!(!velhos[0].editada);
    assert_eq!(
        velhos[0].mensagem(),
        format!(
            "Quadro de esquadrias desatualizado na prancha «{}»: gere o caderno de novo.",
            velhos[0].nome_da_prancha
        )
    );
}

#[test]
fn porta_mudada_leva_o_selo_so_na_sua_folha() {
    let mut casa = casa_com_arquitetura();
    let fase = |p: &Projeto, id: Id<modelo::Prancha>| {
        selo_da_prancha_na_exportacao(p, id).and_then(|c| c.campos.get(CAMPO_FASE_CADERNO).cloned())
    };
    let velhos_antes = quadros_velhos(&casa.projeto);
    assert!(velhos_antes.is_empty());
    let ids: Vec<Id<modelo::Prancha>> = casa
        .projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let antes: Vec<Option<String>> = ids.iter().map(|id| fase(&casa.projeto, *id)).collect();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let velho = quadros_velhos(&casa.projeto)
        .into_iter()
        .next()
        .expect("há um quadro velho");
    let depois: Vec<Option<String>> = ids.iter().map(|id| fase(&casa.projeto, *id)).collect();
    for (i, id) in ids.iter().enumerate() {
        if *id == velho.prancha {
            assert_eq!(
                depois[i].as_deref(),
                Some(CARIMBO_PENDENCIA),
                "a folha velha leva CONFERIR"
            );
        } else {
            assert_eq!(
                depois[i], antes[i],
                "folha sem quadro velho não muda de selo"
            );
        }
    }
}

#[test]
fn comodo_renomeado_acusa_areas_e_acabamentos() {
    let mut casa = casa_com_arquitetura();
    let comodo: Id<Comodo> = casa
        .projeto
        .comodos()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("a casa-teste tem cômodo");
    casa.projeto
        .transacao("renomear cômodo", |tx| {
            tx.alterar(comodo, |c: &mut Comodo| {
                c.nome = "Cômodo renomeado".to_owned()
            })
        })
        .expect("renomear");
    let velhos = quadros_velhos(&casa.projeto);
    let quadros: Vec<QuadroDoCaderno> = velhos.iter().map(|q| q.quadro).collect();
    assert!(
        quadros.contains(&QuadroDoCaderno::Areas),
        "áreas: {quadros:?}"
    );
    assert!(
        quadros.contains(&QuadroDoCaderno::Acabamentos),
        "acabamentos: {quadros:?}"
    );
    assert!(
        !quadros.contains(&QuadroDoCaderno::Esquadrias),
        "esquadrias não muda: {quadros:?}"
    );
}

#[test]
fn voltar_ao_que_era_nao_acusa_nada() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    assert!(!quadros_velhos(&casa.projeto).is_empty());
    mudar_porta_de_900(&mut casa.projeto, 900.0);
    assert!(
        quadros_velhos(&casa.projeto).is_empty(),
        "voltou ao que era: nada velho"
    );
}

#[test]
fn folha_editada_a_mao_sai_com_editada() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let velho = quadros_velhos(&casa.projeto)
        .into_iter()
        .next()
        .expect("há um quadro velho");
    // A pessoa mexe no desenho da folha (tira uma entidade): a prancha deixa de ser automática e mudou.
    let desenho = casa
        .projeto
        .vista()
        .desenho_da_prancha(velho.prancha)
        .map(|(id, _)| id)
        .expect("desenho da folha");
    casa.projeto
        .transacao("editar a folha à mão", |tx| {
            tx.alterar(desenho, |d: &mut Desenho2D| {
                for f in d.documento.folhas.iter_mut() {
                    f.entidades.pop();
                }
            })
        })
        .expect("editar a folha");
    let depois = quadros_velhos(&casa.projeto);
    let mesma: &QuadroVelho = depois
        .iter()
        .find(|q| q.prancha == velho.prancha && q.quadro == QuadroDoCaderno::Esquadrias)
        .expect("a folha editada continua velha");
    assert!(mesma.editada, "marcada como editada");
    assert!(mesma.mensagem().contains("editada à mão"));
}

#[test]
fn folha_apagada_nao_e_acusada() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let velho = quadros_velhos(&casa.projeto)
        .into_iter()
        .next()
        .expect("há um quadro velho");
    let desenhos: Vec<Id<Desenho2D>> = casa
        .projeto
        .vista()
        .desenhos()
        .iter()
        .filter(|(_, d)| {
            d.dono
                == DonoDesenho::Prancha {
                    prancha: velho.prancha,
                }
        })
        .map(|(id, _)| id)
        .collect();
    casa.projeto
        .transacao("apagar a folha", |tx| {
            for d in &desenhos {
                tx.remover(*d)?;
            }
            tx.remover(velho.prancha)
        })
        .expect("apagar a folha");
    assert!(
        quadros_velhos(&casa.projeto).is_empty(),
        "a folha apagada não é acusada"
    );
}

#[test]
fn caderno_nunca_gerado_nao_acusa() {
    let casa = casa_d7::montar_casa_d7_completa();
    assert!(quadros_velhos(&casa.projeto).is_empty());
}

#[test]
fn balcao_para_600_acusa_o_indice_dos_moveis() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    aplicar_caderno_dos_moveis_de_tudo(&mut casa.projeto);
    assert!(
        quadros_velhos(&casa.projeto).is_empty(),
        "recém-gerado: nada velho"
    );
    let balcao: Id<Movel> = casa
        .projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Balcão")
        .map(|(id, _)| id)
        .expect("a casa-teste tem o Balcão");
    // O balcão tem 1800 mm de largura: as chapas de base e tampo passam para 600 mm.
    let chapas: Vec<Id<Chapa>> = casa
        .projeto
        .chapas_do_movel(balcao)
        .filter(|(_, c)| c.comprimento.mm() == 1800.0)
        .map(|(id, _)| id)
        .collect();
    assert!(!chapas.is_empty(), "o balcão tem chapas de 1800 mm");
    casa.projeto
        .transacao("balcão para 600", |tx| {
            for id in &chapas {
                tx.alterar(*id, |c: &mut Chapa| {
                    c.comprimento = Medida::de_mm(600.0).expect("medida")
                })?;
            }
            Ok::<(), modelo::Erro>(())
        })
        .expect("mudar o balcão");
    let velhos = quadros_velhos(&casa.projeto);
    assert!(
        velhos
            .iter()
            .any(|q| q.quadro == QuadroDoCaderno::IndiceDosMoveis),
        "o índice dos móveis está velho: {velhos:?}"
    );
}

/// O quadro velho não é pendência: `pendencias_do_caderno` fica igual, sem tipo `QuadroDesatualizado`
/// (senão o caderno recém-gerado nasceria carimbado).
#[test]
fn quadro_velho_nao_entra_nas_pendencias_do_caderno() {
    let mut casa = casa_com_arquitetura();
    let antes = pendencias_do_caderno(&casa.projeto, TipoDeCaderno::Arquitetura);
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    assert!(!quadros_velhos(&casa.projeto).is_empty(), "há quadro velho");
    let depois = pendencias_do_caderno(&casa.projeto, TipoDeCaderno::Arquitetura);
    assert_eq!(depois, antes, "as pendências não mudam por causa do quadro");
    assert!(
        !depois
            .iter()
            .any(|p| p.tipo == TipoDePendencia::QuadroDesatualizado),
        "nenhuma pendência do tipo quadro"
    );
}

/// O segundo jeito de ficar editada: marcada com `marcar_prancha_editada` (origem `editado`). A folha
/// continua conferida e conta como editada (não leva o selo por causa do quadro).
#[test]
fn folha_marcada_como_editada_continua_velha_e_conta_como_editada() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let velho = quadros_velhos(&casa.projeto)
        .into_iter()
        .next()
        .expect("há um quadro velho");
    marcar_prancha_editada(&mut casa.projeto, velho.prancha).expect("marcar como editada");
    let depois = quadros_velhos(&casa.projeto);
    let mesma = depois
        .iter()
        .find(|q| q.prancha == velho.prancha && q.quadro == QuadroDoCaderno::Esquadrias)
        .expect("a folha marcada continua velha");
    assert!(
        mesma.editada,
        "marcada com origem editado conta como editada"
    );
}

/// Um cômodo a mais empurra o quadro de áreas (uma linha a mais), mas não muda o quadro de esquadrias:
/// ele não é acusado. Compara texto, não posição.
#[test]
fn comodo_a_mais_nao_acusa_o_quadro_de_esquadrias() {
    let mut casa = casa_com_arquitetura();
    let comodo = casa
        .projeto
        .comodos()
        .iter()
        .next()
        .map(|(_, c)| c.clone())
        .expect("a casa-teste tem cômodo");
    let mut extra = comodo;
    extra.nome = "Cômodo extra".to_owned();
    casa.projeto
        .transacao("cômodo a mais", |tx| {
            tx.inserir(extra);
            Ok::<(), modelo::Erro>(())
        })
        .expect("inserir cômodo");
    let velhos = quadros_velhos(&casa.projeto);
    assert!(
        !velhos
            .iter()
            .any(|q| q.quadro == QuadroDoCaderno::Esquadrias),
        "o quadro de esquadrias não muda de texto: {velhos:?}"
    );
    assert!(
        velhos.iter().any(|q| q.quadro == QuadroDoCaderno::Areas),
        "o quadro de áreas ganhou uma linha: {velhos:?}"
    );
}

/// Projeto sem esquadria: o caderno gerado sem nenhuma abertura não tem quadro velho.
#[test]
fn projeto_sem_esquadria_gera_caderno_sem_quadro_velho() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let aberturas: Vec<Id<Abertura>> = casa.projeto.aberturas().iter().map(|(id, _)| id).collect();
    casa.projeto
        .transacao("tirar as aberturas", |tx| {
            for id in &aberturas {
                tx.remover(*id)?;
            }
            Ok::<(), modelo::Erro>(())
        })
        .expect("tirar as aberturas");
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar sem esquadria");
    assert!(
        quadros_velhos(&casa.projeto).is_empty(),
        "caderno recém-gerado sem esquadria"
    );
}

/// Controle do índice: mudar só a porta (arquitetura) não acusa o índice dos móveis.
#[test]
fn indice_sem_mudanca_de_movel_nao_acusa() {
    let mut casa = casa_com_arquitetura();
    aplicar_caderno_dos_moveis_de_tudo(&mut casa.projeto);
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let velhos = quadros_velhos(&casa.projeto);
    assert!(
        !velhos
            .iter()
            .any(|q| q.quadro == QuadroDoCaderno::IndiceDosMoveis),
        "índice sem MovelMudou não é acusado: {velhos:?}"
    );
}

/// Um retângulo de cômodo com origem em `(x0, y0)`, de `w` por `d` mm.
fn retangulo(x0: f64, y0: f64, w: f64, d: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, y0),
        PontoPlanta::novo(x0 + w, y0),
        PontoPlanta::novo(x0 + w, y0 + d),
        PontoPlanta::novo(x0, y0 + d),
    ]
}

/// Projeto mínimo montado à mão, sem pendência: um nível, um ambiente, quatro paredes de 4000 x 3000 mm,
/// uma porta de 900 x 2100 mm na parede sul e o cômodo "Sala" com piso e forro preenchidos. Mais
/// `extras` cômodos sem piso nem forro (para testar a lista longa de pendências).
fn projeto_minimo(extras: usize) -> Projeto {
    let mut p = Projeto::novo("Projeto mínimo");
    p.transacao("montar o projeto mínimo", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Pavimento".into(),
            pe_direito: 3000.0,
            ordem: 0,
            nivel: Some(nivel),
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = |a: (f64, f64), b: (f64, f64)| Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(a.0, a.1),
            fim: PontoPlanta::novo(b.0, b.1),
            espessura: 150.0,
            altura: 3000.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        let sul = tx.inserir(parede((0.0, 0.0), (4000.0, 0.0)));
        tx.inserir(parede((4000.0, 0.0), (4000.0, 3000.0)));
        tx.inserir(parede((4000.0, 3000.0), (0.0, 3000.0)));
        tx.inserir(parede((0.0, 3000.0), (0.0, 0.0)));
        tx.inserir(Abertura {
            parede: sul,
            tipo: TipoAbertura::Porta,
            posicao: 1000.0,
            largura: 900.0,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: None,
            detalhe: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        let sala = tx.inserir(Comodo {
            nome: "Sala".into(),
            nivel,
            ambiente: Some(amb),
            contorno: retangulo(0.0, 0.0, 4000.0, 3000.0),
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        tx.inserir(Piso {
            comodo: sala,
            acabamento: "Porcelanato 90x90".into(),
            material: None,
            espessura: 15.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Forro {
            comodo: sala,
            acabamento: "Gesso liso".into(),
            material: None,
            altura: 2600.0,
            espessura: 20.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        for i in 0..extras {
            tx.inserir(Comodo {
                nome: format!("Cômodo {}", i + 1),
                nivel,
                ambiente: Some(amb),
                contorno: retangulo(5000.0 + 1000.0 * i as f64, 0.0, 800.0, 800.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
        }
        Ok::<(), modelo::Erro>(())
    })
    .expect("montar o projeto mínimo");
    p
}

#[test]
fn projeto_minimo_nao_tem_pendencia_e_o_caderno_gerado_tambem_nao() {
    let mut p = projeto_minimo(0);
    assert!(
        cad2d::caderno::pendencias(&p).is_empty(),
        "o projeto mínimo não tem pendência"
    );
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar o caderno");
    assert!(
        cad2d::caderno::pendencias(&p).is_empty(),
        "o caderno gerado não tem pendência"
    );
}

/// A fase (selo) que a exportação grava na prancha, ou `None`.
fn fase_da_exportacao(p: &Projeto, id: Id<modelo::Prancha>) -> Option<String> {
    selo_da_prancha_na_exportacao(p, id).and_then(|c| c.campos.get(CAMPO_FASE_CADERNO).cloned())
}

/// As pranchas da arquitetura, na ordem, com a fase de exportação de cada uma.
fn fases_da_arquitetura(p: &Projeto) -> Vec<(Id<modelo::Prancha>, Option<String>)> {
    p.vista()
        .pranchas_em_ordem()
        .into_iter()
        .filter(|(_, pr)| {
            cad2d::caderno::caderno_da_prancha(&pr.carimbo) == Some(TipoDeCaderno::Arquitetura)
        })
        .map(|(id, _)| (id, fase_da_exportacao(p, id)))
        .collect()
}

/// O projeto mínimo com o caderno da arquitetura gerado, depois da porta mudada para 1000 mm.
fn minimo_com_porta_mudada() -> Projeto {
    let mut p = projeto_minimo(0);
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar o caderno");
    assert!(quadros_velhos(&p).is_empty(), "recém-gerado: nada velho");
    mudar_porta_de_900(&mut p, 1000.0);
    p
}

#[test]
fn folha_velha_nao_editada_leva_conferir_so_ela() {
    let p = minimo_com_porta_mudada();
    let antes_da_mudanca = {
        let mut sem = projeto_minimo(0);
        let plano = gerar(&sem, &OpcoesDoCaderno::default());
        aplicar(&mut sem, &plano).expect("aplicar");
        fases_da_arquitetura(&sem)
    };
    let velhos = quadros_velhos(&p);
    assert_eq!(velhos.len(), 1, "um só quadro velho: {velhos:?}");
    assert!(!velhos[0].editada, "a folha não foi editada à mão");
    let depois = fases_da_arquitetura(&p);
    assert!(
        antes_da_mudanca
            .iter()
            .all(|(_, f)| f.as_deref() != Some(CARIMBO_PENDENCIA)),
        "sem pendência e sem quadro velho, nenhuma folha leva CONFERIR: {antes_da_mudanca:?}"
    );
    for ((id, fase), (_, fase_antes)) in depois.iter().zip(antes_da_mudanca.iter()) {
        if *id == velhos[0].prancha {
            assert_eq!(
                fase.as_deref(),
                Some(CARIMBO_PENDENCIA),
                "a folha velha leva CONFERIR"
            );
        } else {
            assert_eq!(fase, fase_antes, "folha sem quadro velho não muda de selo");
        }
    }
}

#[test]
fn folha_velha_editada_a_mao_nao_leva_selo_por_causa_do_quadro() {
    let mut p = minimo_com_porta_mudada();
    let velho = quadros_velhos(&p)[0].prancha;
    let desenho = p
        .vista()
        .desenho_da_prancha(velho)
        .map(|(id, _)| id)
        .expect("desenho da folha");
    p.transacao("editar a folha à mão", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| {
            for f in d.documento.folhas.iter_mut() {
                f.entidades.pop();
            }
        })
    })
    .expect("editar a folha");
    let velho = quadros_velhos(&p)
        .into_iter()
        .find(|q| q.prancha == velho)
        .expect("a folha editada continua velha");
    assert!(velho.editada, "editada à mão");
    assert_ne!(
        fase_da_exportacao(&p, velho.prancha).as_deref(),
        Some(CARIMBO_PENDENCIA),
        "a editada não leva o selo por causa do quadro"
    );
}

#[test]
fn folha_velha_marcada_como_editada_nao_leva_selo_por_causa_do_quadro() {
    let mut p = minimo_com_porta_mudada();
    let velho = quadros_velhos(&p)[0].prancha;
    marcar_prancha_editada(&mut p, velho).expect("marcar como editada");
    let q = quadros_velhos(&p)
        .into_iter()
        .find(|q| q.prancha == velho)
        .expect("a folha marcada continua velha");
    assert!(q.editada, "marcada como editada conta como editada");
    assert_ne!(
        fase_da_exportacao(&p, velho).as_deref(),
        Some(CARIMBO_PENDENCIA),
        "a marcada não leva o selo por causa do quadro"
    );
}

/// O desenho da prancha que mostra a janela de detalhe de marcenaria do móvel, se ela existe.
fn desenho_da_folha_do_movel(p: &Projeto, movel: Id<Movel>) -> Option<Id<Desenho2D>> {
    p.vista()
        .desenhos()
        .iter()
        .filter(|(_, d)| matches!(d.dono, DonoDesenho::Prancha { .. }))
        .find(|(_, d)| {
            d.documento.folhas.iter().any(|f| {
                f.entidades.iter().any(|e| match &e.forma {
                    Forma2D::Janela(j) => j
                        .vista
                        .and_then(|v| p.obter(v))
                        .is_some_and(|def| {
                            matches!(def.tipo, TipoDaVista::DetalheDeMarcenaria { movel: m, .. } if m == movel)
                        }),
                    _ => false,
                })
            })
        })
        .map(|(id, _)| id)
}

/// A1 (a6b, item 1): folha editada à mão que cita móvel apagado não faz o índice velho. Antes da correção,
/// esta regra falha: a pendência `apagado_em_editada` virava `MovelMudou` e o índice ficava velho à toa.
#[test]
fn folha_editada_que_cita_movel_apagado_nao_faz_o_indice_velho() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    aplicar_caderno_dos_moveis_de_tudo(&mut casa.projeto);
    let balcao: Id<Movel> = casa
        .projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Balcão")
        .map(|(id, _)| id)
        .expect("a casa-teste tem o Balcão");
    let folha = desenho_da_folha_do_movel(&casa.projeto, balcao).expect("folha do balcão");
    // A pessoa tira uma linha ou um texto da folha, mas deixa a janela do balcão (a folha continua citando-o).
    casa.projeto
        .transacao("editar a folha do balcão", |tx| {
            tx.alterar(folha, |d: &mut Desenho2D| {
                for f in d.documento.folhas.iter_mut() {
                    if let Some(i) = f
                        .entidades
                        .iter()
                        .position(|e| !matches!(e.forma, Forma2D::Janela(_)))
                    {
                        f.entidades.remove(i);
                    }
                }
            })
        })
        .expect("editar a folha do balcão");
    let chapas: Vec<Id<Chapa>> = casa
        .projeto
        .chapas_do_movel(balcao)
        .map(|(id, _)| id)
        .collect();
    casa.projeto
        .transacao("apagar o balcão", |tx| {
            for c in &chapas {
                tx.remover(*c)?;
            }
            tx.remover(balcao)?;
            Ok::<(), modelo::Erro>(())
        })
        .expect("apagar o balcão");
    aplicar_caderno_dos_moveis_de_tudo(&mut casa.projeto);
    let velhos = quadros_velhos(&casa.projeto);
    assert!(
        !velhos
            .iter()
            .any(|q| q.quadro == QuadroDoCaderno::IndiceDosMoveis),
        "o índice não está velho por causa da folha editada: {velhos:?}"
    );
}

/// A2 (a6b, item 1): móvel apagado sem gerar de novo (folha não editada) continua acusando o índice.
#[test]
fn movel_apagado_sem_gerar_de_novo_acusa_o_indice() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    aplicar_caderno_dos_moveis_de_tudo(&mut casa.projeto);
    let balcao: Id<Movel> = casa
        .projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Balcão")
        .map(|(id, _)| id)
        .expect("a casa-teste tem o Balcão");
    let chapas: Vec<Id<Chapa>> = casa
        .projeto
        .chapas_do_movel(balcao)
        .map(|(id, _)| id)
        .collect();
    casa.projeto
        .transacao("apagar o balcão", |tx| {
            for c in &chapas {
                tx.remover(*c)?;
            }
            tx.remover(balcao)?;
            Ok::<(), modelo::Erro>(())
        })
        .expect("apagar o balcão");
    assert!(
        quadros_velhos(&casa.projeto)
            .iter()
            .any(|q| q.quadro == QuadroDoCaderno::IndiceDosMoveis),
        "móvel apagado sem gerar de novo: o índice está velho"
    );
}

/// As pranchas de arquitetura do caderno, separadas: (com quadro gravado, sem quadro).
fn pranchas_com_e_sem_quadro(
    projeto: &Projeto,
) -> (Vec<Id<modelo::Prancha>>, Vec<Id<modelo::Prancha>>) {
    let mut com = Vec::new();
    let mut sem = Vec::new();
    for (id, p) in projeto.vista().pranchas_em_ordem() {
        if caderno_da_prancha(&p.carimbo) != Some(TipoDeCaderno::Arquitetura) {
            continue;
        }
        let tem_quadro = projeto
            .vista()
            .desenho_da_prancha(id)
            .is_some_and(|(_, d)| {
                d.documento
                    .folhas
                    .iter()
                    .flat_map(|f| f.entidades.iter())
                    .any(|e| e.comuns.camada == camadas::QUADRO)
            });
        if tem_quadro {
            com.push(id);
        } else {
            sem.push(id);
        }
    }
    (com, sem)
}

/// A6b, item 3: nenhuma prancha pedida, nenhum quadro velho, mesmo com a porta mudada.
#[test]
fn pedidas_vazias_nao_acusam_nada() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    assert!(
        !quadros_velhos(&casa.projeto).is_empty(),
        "o quadro está velho"
    );
    assert!(quadros_velhos_de(&casa.projeto, &[]).is_empty());
}

/// A6b, item 3: pedir só a folha da planta (sem quadro) não acusa o quadro velho da outra folha.
#[test]
fn pedir_so_a_folha_da_planta_nao_acusa_o_quadro_velho() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let (_, sem) = pranchas_com_e_sem_quadro(&casa.projeto);
    assert!(!sem.is_empty(), "a casa tem folha de planta sem quadro");
    assert!(quadros_velhos_de(&casa.projeto, &sem).is_empty());
}

/// A6b, item 3: pedir a folha do quadro devolve só o quadro velho dela, igual à lista completa.
#[test]
fn pedir_a_folha_do_quadro_acusa_so_ela() {
    let mut casa = casa_com_arquitetura();
    mudar_porta_de_900(&mut casa.projeto, 1000.0);
    let todos = quadros_velhos(&casa.projeto);
    assert_eq!(todos.len(), 1, "um só quadro velho: {todos:?}");
    let folha = todos[0].prancha;
    let (com, _) = pranchas_com_e_sem_quadro(&casa.projeto);
    assert!(
        com.contains(&folha),
        "a folha do quadro velho tem quadro gravado"
    );
    assert_eq!(quadros_velhos_de(&casa.projeto, &[folha]), todos);
}
