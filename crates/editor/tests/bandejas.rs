//! O que as bandejas da direita mostram: móvel selecionado, chapas geradas, estrutura.

use editor::bandejas::{
    TipoLinha, TipoSelecao, chapas_do_selecionado, estrutura, resumo_da_selecao,
};
use editor::exemplo::projeto_de_exemplo;
use editor::{Item, Selecao};
use modelo::{Id, Movel};

fn movel_chamado(projeto: &modelo::Projeto, nome: &str) -> Id<Movel> {
    projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == nome)
        .map(|(id, _)| id)
        .expect("móvel do exemplo")
}

#[test]
fn sem_selecao_o_resumo_e_vazio_e_nao_ha_chapas() {
    let p = projeto_de_exemplo();
    let s = Selecao::default();
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Nada);
    assert_eq!(r.titulo, "Nada selecionado");
    assert!(r.dimensoes.is_none() && r.materiais.is_empty());
    assert!(chapas_do_selecionado(&p, &s).is_empty());
}

#[test]
fn movel_selecionado_mostra_nome_selo_medidas_materiais_e_chapas() {
    let p = projeto_de_exemplo();
    let balcao = movel_chamado(&p, "Balcão");
    let mut s = Selecao::default();
    s.selecionar_so(Item::Movel(balcao));

    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Movel);
    assert_eq!(r.titulo, "Balcão");
    assert_eq!(r.selo, "Paramétrico");
    assert_eq!(r.ajustes_manuais, 0);
    let [l, prof, alt] = r.dimensoes.expect("medidas do móvel");
    assert!(
        l > 300.0 && prof > 300.0 && alt > 300.0,
        "{l} x {prof} x {alt}"
    );
    // Materiais: o MDF branco (a maior parte das chapas) vem primeiro, com a espessura.
    assert!(!r.materiais.is_empty());
    assert!(r.materiais[0].nome.contains("MDF"));
    assert!(r.materiais[0].espessura.ends_with(" mm"));

    let chapas = chapas_do_selecionado(&p, &s);
    let total: usize = chapas.iter().map(|c| c.quantidade).sum();
    assert_eq!(total, p.chapas_do_movel(balcao).count());
    assert!(
        chapas
            .iter()
            .all(|c| c.comprimento_mm > 0.0 && c.largura_mm > 0.0)
    );
    // Chapas iguais (mesmo nome e corte) são somadas numa linha só.
    assert!(chapas.len() <= total);
}

#[test]
fn chapa_selecionada_mostra_a_chapa_e_a_tabela_do_movel_dela() {
    let p = projeto_de_exemplo();
    let balcao = movel_chamado(&p, "Balcão");
    let (id_chapa, chapa) = p.chapas_do_movel(balcao).next().unwrap();
    let mut s = Selecao::default();
    s.selecionar_so(Item::Chapa(id_chapa));
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Chapa);
    assert_eq!(r.titulo, chapa.nome_exibido());
    assert_eq!(r.selo, "Chapa");
    assert_eq!(r.materiais.len(), 1);
    let total: usize = chapas_do_selecionado(&p, &s)
        .iter()
        .map(|c| c.quantidade)
        .sum();
    assert_eq!(total, p.chapas_do_movel(balcao).count());
}

#[test]
fn varios_objetos_e_moveis_de_donos_diferentes() {
    let p = projeto_de_exemplo();
    let (a, b) = (movel_chamado(&p, "Balcão"), movel_chamado(&p, "Aéreo"));
    let mut s = Selecao::default();
    s.selecionar_so(Item::Movel(a));
    s.combinar([Item::Movel(b)], editor::ModoSelecao::Somar);
    let r = resumo_da_selecao(&p, &s);
    assert_eq!(r.tipo, TipoSelecao::Varios);
    assert_eq!(r.titulo, "2 objetos selecionados");
    assert!(chapas_do_selecionado(&p, &s).is_empty());
}

#[test]
fn estrutura_lista_ambiente_e_moveis_em_ordem_e_marca_o_selecionado() {
    let p = projeto_de_exemplo();
    let balcao = movel_chamado(&p, "Balcão");
    let mut s = Selecao::default();
    s.selecionar_so(Item::Movel(balcao));
    let e = estrutura(&p, &s);
    let textos: Vec<(&str, u8)> = e.iter().map(|l| (l.texto.as_str(), l.nivel)).collect();
    assert_eq!(
        textos,
        vec![("Cozinha", 0), ("Móveis", 1), ("Aéreo", 2), ("Balcão", 2)]
    );
    assert_eq!(e[1].detalhe, "2");
    let marcados: Vec<&str> = e
        .iter()
        .filter(|l| l.selecionado)
        .map(|l| l.texto.as_str())
        .collect();
    assert_eq!(marcados, vec!["Balcão"]);
    assert_eq!(e[0].tipo, TipoLinha::Ambiente);
    assert_eq!(e[1].tipo, TipoLinha::Grupo);
    assert_eq!(e[3].tipo, TipoLinha::Movel);
}

#[test]
fn projeto_vazio_nao_tem_estrutura() {
    let p = modelo::Projeto::novo("vazio");
    assert!(estrutura(&p, &Selecao::default()).is_empty());
}

mod agrupamento {
    use editor::bandejas::chapas_do_selecionado;
    use editor::{Item, Selecao};
    use modelo::{
        Ambiente, Chapa, Fitas, Id, Material, Medida, Movel, Origem, Papel, Projeto, TipoMaterial,
        Transformacao, Veio,
    };

    fn mm(v: i32) -> Medida {
        Medida::de_decimos(v * 10)
    }

    fn material(nome: &str, espessura: i32) -> Material {
        Material {
            nome: nome.into(),
            codigo: nome.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: mm(espessura),
                comprimento: mm(2750),
                largura: mm(1850),
                tem_veio: false,
                refilo: mm(0),
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    fn chapa(
        movel: Id<Movel>,
        material: Id<Material>,
        papel: Papel,
        c: i32,
        l: i32,
        e: i32,
    ) -> Chapa {
        Chapa {
            numero: 0,
            movel,
            nome: None,
            origem: Origem::Manual,
            papel,
            comprimento: mm(c),
            largura: mm(l),
            espessura: mm(e),
            material,
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens: vec![],
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
        }
    }

    #[test]
    fn linhas_separam_material_e_espessura_e_juntam_as_laterais() {
        let mut p = Projeto::novo("Teste");
        let (movel, _) = p
            .transacao("Montar", |tx| {
                let mdf = tx.inserir(material("MDF Branco", 18));
                let madeirado = tx.inserir(material("MDF Madeirado", 18));
                let fino = tx.inserir(material("MDF Branco 6", 6));
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                let movel = tx.inserir(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: "Armário".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
                // Duas laterais (esquerda e direita) iguais: uma linha "Lateral" com 2.
                tx.inserir(chapa(movel, mdf, Papel::LateralEsquerda, 720, 560, 18));
                tx.inserir(chapa(movel, mdf, Papel::LateralDireita, 720, 560, 18));
                // Mesmo nome e corte, material diferente: outra linha.
                tx.inserir(chapa(movel, mdf, Papel::Porta, 700, 396, 18));
                tx.inserir(chapa(movel, madeirado, Papel::Porta, 700, 396, 18));
                // Mesmo nome, corte e material, espessura diferente: outra linha, com a
                // espessura no rótulo (o corpo é de 18 mm). Medidas giradas somam.
                tx.inserir(chapa(movel, fino, Papel::Fundo, 700, 396, 6));
                tx.inserir(chapa(movel, fino, Papel::Fundo, 396, 700, 6));
                Ok(movel)
            })
            .unwrap();
        let mut s = Selecao::default();
        s.selecionar_so(Item::Movel(movel));
        let linhas = chapas_do_selecionado(&p, &s);
        let total: usize = linhas.iter().map(|l| l.quantidade).sum();
        assert_eq!(total, 6);
        assert_eq!(linhas.len(), 4, "{linhas:#?}");

        let lateral = linhas.iter().find(|l| l.nome == "Lateral").unwrap();
        assert_eq!(lateral.quantidade, 2);
        assert_eq!(lateral.rotulo(), "Lateral");

        let portas: Vec<_> = linhas.iter().filter(|l| l.nome == "Porta").collect();
        assert_eq!(portas.len(), 2, "uma linha por material");
        assert!(portas.iter().all(|l| l.quantidade == 1));
        let materiais: Vec<_> = portas.iter().map(|l| l.material.as_str()).collect();
        assert!(materiais.contains(&"MDF Branco") && materiais.contains(&"MDF Madeirado"));
        // N2: mesmo nome e corte em materiais diferentes, o rótulo traz o material.
        let rotulos: Vec<_> = portas.iter().map(|l| l.rotulo()).collect();
        assert!(
            rotulos.contains(&"Porta · MDF Branco".to_string()),
            "{rotulos:?}"
        );
        assert!(
            rotulos.contains(&"Porta · MDF Madeirado".to_string()),
            "{rotulos:?}"
        );

        let fundo = linhas.iter().find(|l| l.nome == "Fundo").unwrap();
        assert_eq!(fundo.quantidade, 2);
        assert_eq!((fundo.comprimento_mm, fundo.largura_mm), (700.0, 396.0));
        assert_eq!(fundo.rotulo(), "Fundo 6 mm");
    }

    /// Monta um móvel com as chapas dadas e devolve as linhas da tabela.
    fn linhas_de(
        materiais: &[(&str, bool)],
        chapas: &[(usize, Papel, i32, i32, Veio)],
    ) -> Vec<editor::bandejas::LinhaChapa> {
        let mut p = Projeto::novo("Teste");
        let movel = p
            .transacao("Montar", |tx| {
                let ids: Vec<_> = materiais
                    .iter()
                    .map(|(nome, veio)| {
                        let mut m = material(nome, 18);
                        if let TipoMaterial::Chapa { tem_veio, .. } = &mut m.tipo {
                            *tem_veio = *veio;
                        }
                        tx.inserir(m)
                    })
                    .collect();
                let ambiente = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: None,
                    etiquetas: vec![],
                });
                let movel = tx.inserir(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: "Armário".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                });
                for (m, papel, c, l, veio) in chapas {
                    let mut ch = chapa(movel, ids[*m], papel.clone(), *c, *l, 18);
                    ch.veio = *veio;
                    tx.inserir(ch);
                }
                Ok(movel)
            })
            .unwrap()
            .0;
        let mut s = Selecao::default();
        s.selecionar_so(Item::Movel(movel));
        chapas_do_selecionado(&p, &s)
    }

    #[test]
    fn veio_indiferente_gira_o_corte_e_soma() {
        let linhas = linhas_de(
            &[("MDF Branco", false)],
            &[
                (0, Papel::PrateleiraFixa, 396, 700, Veio::Indiferente),
                (0, Papel::PrateleiraFixa, 700, 396, Veio::Indiferente),
            ],
        );
        assert_eq!(linhas.len(), 1, "{linhas:#?}");
        assert_eq!(linhas[0].quantidade, 2);
        assert_eq!(
            (linhas[0].comprimento_mm, linhas[0].largura_mm),
            (700.0, 396.0)
        );
    }

    #[test]
    fn veio_definido_nao_gira_o_corte_e_o_comprimento_e_o_lado_do_veio() {
        let linhas = linhas_de(
            &[("MDF Madeirado", true)],
            &[
                // Veio no comprimento: 396 x 700 fica 396 x 700 (girar trocaria o veio).
                (0, Papel::PrateleiraFixa, 396, 700, Veio::Comprimento),
                (0, Papel::PrateleiraFixa, 700, 396, Veio::Comprimento),
                // Veio na largura: é a mesma peça de 700 x 396 com o veio nos 700.
                (0, Papel::PrateleiraFixa, 396, 700, Veio::Largura),
            ],
        );
        assert_eq!(linhas.len(), 2, "{linhas:#?}");
        assert!(linhas.iter().all(|l| l.com_veio));
        let por_corte = |c: f64, l: f64| {
            linhas
                .iter()
                .find(|x| (x.comprimento_mm, x.largura_mm) == (c, l))
                .map(|x| x.quantidade)
        };
        assert_eq!(por_corte(396.0, 700.0), Some(1), "{linhas:#?}");
        assert_eq!(por_corte(700.0, 396.0), Some(2), "{linhas:#?}");
    }

    #[test]
    fn veio_definido_e_indiferente_no_mesmo_corte_tem_rotulos_diferentes() {
        let linhas = linhas_de(
            &[("MDF Madeirado", true)],
            &[
                (0, Papel::PrateleiraFixa, 700, 396, Veio::Comprimento),
                (0, Papel::PrateleiraFixa, 700, 396, Veio::Indiferente),
            ],
        );
        let mut rotulos: Vec<_> = linhas.iter().map(|l| l.rotulo()).collect();
        rotulos.sort();
        assert_eq!(
            rotulos,
            ["Prateleira fixa", "Prateleira fixa · com veio"],
            "{linhas:#?}"
        );
    }

    #[test]
    fn rotulo_so_traz_o_material_quando_o_corte_se_repete_em_outro_material() {
        let linhas = linhas_de(
            &[("MDF Branco", false), ("MDF Madeirado", false)],
            &[
                (0, Papel::Porta, 700, 396, Veio::Indiferente),
                (1, Papel::Porta, 700, 396, Veio::Indiferente),
                // Corte diferente: não precisa do material.
                (1, Papel::Porta, 600, 396, Veio::Indiferente),
            ],
        );
        let mut rotulos: Vec<_> = linhas.iter().map(|l| l.rotulo()).collect();
        rotulos.sort();
        assert_eq!(
            rotulos,
            ["Porta", "Porta · MDF Branco", "Porta · MDF Madeirado"]
        );
    }
}
