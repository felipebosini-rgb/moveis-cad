//! Projeto de exemplo dos testes de integração (os testes internos têm a própria cena em
//! `src/testes_comuns.rs`, que não é visível daqui).
#![allow(dead_code)]

pub mod leitor_dxf;
pub mod leitor_pdf;
pub mod simulador;
pub mod simulador_de_revisao;

use modelo::{
    Ambiente, Chapa, Conferencia, FerragemAplicada, Fitas, Id, ItemFerragem, Material, Medida,
    Movel, Origem, OrigemUsinagem, Papel, Projeto, RegraFuracao, TipoMaterial, Transformacao, Tx,
    Usinagem, Uuid, Veio,
};

pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

fn chapa_mat(nome: &str, esp: f64) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.to_uppercase().replace(' ', "-"),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(esp),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio: false,
            refilo: mm(10.0),
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn fita_mat(nome: &str, esp: f64) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.to_uppercase().replace(' ', "-"),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: mm(22.0),
            espessura: mm(esp),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

pub fn item(nome: &str, codigo: &str, tipo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: tipo.into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: Some(Conferencia {
            data: "2026-01-02".into(),
            por: "Teste".into(),
        }),
    }
}

pub struct Exemplo {
    pub projeto: Projeto,
    pub mdf18: Id<Material>,
    pub fita1: Id<Material>,
    pub cozinha: Id<Ambiente>,
    pub balcao: Id<Movel>,
}

fn movel(ambiente: Id<Ambiente>, nome: &str) -> Movel {
    Movel {
        proximo_numero_peca: 1,
        ambiente,
        nome: nome.into(),
        posicao: Transformacao::identidade(),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
        bancada: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn chapa(
    movel: Id<Movel>,
    papel: Papel,
    nome: &str,
    (comp, larg, esp): (f64, f64, f64),
    material: Id<Material>,
    veio: Veio,
    fitas: Fitas,
    usinagens: Vec<Usinagem>,
) -> Chapa {
    Chapa {
        numero: 0,
        movel,
        nome: Some(nome.into()),
        origem: Origem::Manual,
        papel,
        comprimento: mm(comp),
        largura: mm(larg),
        espessura: mm(esp),
        material,
        veio,
        fitas,
        usinagens,
        posicao: Transformacao::identidade(),
        etiquetas: vec![],
    }
}

fn furo(x: f64, y: f64, d: f64, p: f64) -> Usinagem {
    Usinagem::Furo {
        face: modelo::Face::Principal,
        x: mm(x),
        y: mm(y),
        diametro: mm(d),
        profundidade: mm(p),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

fn so(
    c1: Option<Id<Material>>,
    c2: Option<Id<Material>>,
    l1: Option<Id<Material>>,
    l2: Option<Id<Material>>,
) -> Fitas {
    Fitas { c1, c2, l1, l2 }
}

/// Dois ambientes (Cozinha, Quarto), três móveis numerados (1, 2 e 3), fitas em bordas
/// diferentes, duas prateleiras iguais, ferragens e usinagens.
pub fn exemplo() -> Exemplo {
    let mut p = Projeto::novo("Casa dos Silva");
    let (ids, _) = p
        .transacao("exemplo", |tx| {
            let mdf18 = tx.inserir(chapa_mat("MDF Branco 18", 18.0));
            let mdf15 = tx.inserir(chapa_mat("MDF Branco 15", 15.0));
            let fita1 = tx.inserir(fita_mat("Fita Branca 1", 1.0));
            let fita045 = tx.inserir(fita_mat("Fita Branca 045", 0.45));
            let fita_car = tx.inserir(fita_mat("Fita Carvalho 1", 1.0));
            let mdf_car = tx.inserir(chapa_mat("MDF Carvalho 18", 18.0));
            let minifix = tx.inserir(item(
                "Minifix",
                "MINIFIX",
                "minifix",
                RegraFuracao::minifix(),
            ));
            let dobradica = tx.inserir(item(
                "Dobradiça caneco 35",
                "DOB-35",
                "dobradica",
                RegraFuracao::dobradica_caneco(),
            ));
            let puxador = tx.inserir(item(
                "Puxador barra",
                "PUX-BARRA",
                "puxador",
                RegraFuracao::puxador(),
            ));
            // Corrediça vendida em par: 2 aplicadas (uma por lado) = 1 unidade de compra.
            let corredica = tx.inserir(ItemFerragem {
                forma: Default::default(),
                unidade: "par".into(),
                pecas_por_unidade: 2,
                ..item(
                    "Corrediça telescópica",
                    "COR-TEL",
                    "corredica",
                    RegraFuracao::corredica_telescopica(),
                )
            });

            let cozinha = tx.inserir(Ambiente {
                codigo: 0,
                nivel: None,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let quarto = tx.inserir(Ambiente {
                codigo: 0,
                nivel: None,
                nome: "Quarto".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let balcao = tx.inserir_movel(movel(cozinha, "Balcão"));
            let aereo = tx.inserir_movel(movel(cozinha, "Aéreo"));
            let comoda = tx.inserir_movel(movel(quarto, "Cômoda"));

            // Identificadores fixos e chapas afastadas uma da outra: o exemplo é o mesmo em
            // qualquer execução e não dispara a verificação de chapas que se atravessam.
            let mut seq = 0u128;
            let mut ins = |tx: &mut Tx<'_>, mut c: Chapa| -> Id<Chapa> {
                seq += 1;
                c.posicao = Transformacao::translacao(seq as f64 * 1000.0, 0.0, 0.0);
                let id = Id::de_uuid(Uuid::from_u128(seq));
                tx.inserir_com_id(id, c).expect("inserir chapa");
                id
            };
            let ind = Veio::Indiferente;
            // Balcão (1)
            let lat_e = ins(
                tx,
                chapa(
                    balcao,
                    Papel::LateralEsquerda,
                    "Lateral esquerda",
                    (720.0, 560.0, 18.0),
                    mdf18,
                    ind,
                    so(Some(fita1), None, None, None),
                    vec![furo(37.0, 37.0, 8.0, 12.0)],
                ),
            );
            let _lat_d = ins(
                tx,
                chapa(
                    balcao,
                    Papel::LateralDireita,
                    "Lateral direita",
                    (720.0, 560.0, 18.0),
                    mdf18,
                    ind,
                    so(Some(fita1), None, None, None),
                    vec![furo(37.0, 523.0, 8.0, 12.0)],
                ),
            );
            let base = ins(
                tx,
                chapa(
                    balcao,
                    Papel::Base,
                    "Base",
                    (564.0, 560.0, 18.0),
                    mdf18,
                    ind,
                    so(Some(fita1), None, Some(fita1), Some(fita045)),
                    vec![],
                ),
            );
            let _pr1 = ins(
                tx,
                chapa(
                    balcao,
                    Papel::PrateleiraFixa,
                    "Prateleira",
                    (564.0, 540.0, 18.0),
                    mdf18,
                    ind,
                    so(Some(fita1), None, None, None),
                    vec![furo(50.0, 50.0, 5.0, 10.0)],
                ),
            );
            let _pr2 = ins(
                tx,
                chapa(
                    balcao,
                    Papel::PrateleiraFixa,
                    "Prateleira",
                    (564.0, 540.0, 18.0),
                    mdf18,
                    ind,
                    so(Some(fita1), None, None, None),
                    vec![furo(50.0, 50.0, 5.0, 10.0)],
                ),
            );
            let _fundo = ins(
                tx,
                chapa(
                    balcao,
                    Papel::Fundo,
                    "Fundo",
                    (700.0, 540.0, 15.0),
                    mdf15,
                    ind,
                    so(None, None, None, None),
                    vec![],
                ),
            );
            // Aéreo (2)
            let lat_a = ins(
                tx,
                chapa(
                    aereo,
                    Papel::LateralEsquerda,
                    "Lateral",
                    (400.0, 300.0, 18.0),
                    mdf18,
                    ind,
                    so(Some(fita1), None, None, None),
                    vec![],
                ),
            );
            let porta = ins(
                tx,
                chapa(
                    aereo,
                    Papel::Porta,
                    "Porta",
                    (600.0, 400.0, 18.0),
                    mdf_car,
                    Veio::Comprimento,
                    so(
                        Some(fita_car),
                        Some(fita_car),
                        Some(fita_car),
                        Some(fita_car),
                    ),
                    vec![furo(100.0, 40.0, 35.0, 12.0)],
                ),
            );
            // Cômoda (3), no Quarto
            let tampo = ins(
                tx,
                chapa(
                    comoda,
                    Papel::Tampo,
                    "Tampo",
                    (900.0, 450.0, 18.0),
                    mdf_car,
                    Veio::Largura,
                    so(
                        Some(fita_car),
                        Some(fita_car),
                        Some(fita_car),
                        Some(fita_car),
                    ),
                    vec![],
                ),
            );
            let frente = ins(
                tx,
                chapa(
                    comoda,
                    Papel::FrenteGaveta,
                    "Frente; gaveta \"grande\"",
                    (880.0, 200.0, 18.0),
                    mdf_car,
                    Veio::Comprimento,
                    so(Some(fita045), Some(fita045), Some(fita045), Some(fita045)),
                    vec![],
                ),
            );

            let ferr = |movel, item, chapas: Vec<Id<Chapa>>| FerragemAplicada {
                movel,
                item,
                origem: Origem::Manual,
                chapas,
                posicao: mm(100.0),
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: vec![],
            };
            for _ in 0..4 {
                tx.inserir(ferr(balcao, minifix, vec![lat_e, base]));
            }
            for _ in 0..2 {
                tx.inserir(ferr(aereo, dobradica, vec![lat_a, porta]));
            }
            tx.inserir(ferr(comoda, puxador, vec![frente]));
            // Duas gavetas na cômoda, com corrediças de comprimentos nominais diferentes:
            // 350 mm (1 par) e 450 mm (2 pares).
            for nominal in [350.0, 350.0, 450.0, 450.0, 450.0, 450.0] {
                tx.inserir(FerragemAplicada {
                    comprimento_nominal: Some(mm(nominal)),
                    ..ferr(comoda, corredica, vec![frente, tampo])
                });
            }
            Ok((mdf18, fita1, cozinha, balcao))
        })
        .expect("montar exemplo");
    Exemplo {
        projeto: p,
        mdf18: ids.0,
        fita1: ids.1,
        cozinha: ids.2,
        balcao: ids.3,
    }
}

/// Cadastro de máquina dos testes de trajetória: fresa de contorno (6 mm), brocas de 5 e 8 mm,
/// fresa de furo de 12 mm (serve a furos maiores que ela, em hélice) e o corte.
pub fn cadastro_de_maquina() -> fabricacao::ConfigMaquina {
    use fabricacao::maquina::{
        ConfigCorte, ConfigMaquina, EixoDaMesa, Ferramenta, Mesa, SentidoDoCorte, TipoFerramenta,
        UsoDaFresa, ZeroZ,
    };
    use fabricacao::perfil::Canto;
    let ferramenta =
        |posicao: u32, nome: &str, tipo, diametro: f64, usos: Vec<UsoDaFresa>| Ferramenta {
            posicao,
            nome: nome.into(),
            tipo,
            diametro: mm(diametro),
            comprimento_util: mm(20.0),
            profundidade_por_passada: mm(5.0),
            avanco_de_entrada: 3_000,
            avanco_de_corte: 6_000,
            rotacao: 18_000,
            usos,
        };
    ConfigMaquina {
        mesa: Mesa {
            tamanho_x: mm(2_750.0),
            tamanho_y: mm(1_850.0),
            origem: Canto::InferiorEsquerdo,
            comprimento_da_chapa_em: EixoDaMesa::X,
            zero_z: ZeroZ::TopoDaChapa,
            altura_segura: mm(10.0),
            entrada_maxima_na_mesa: mm(0.5),
        },
        troca_automatica: true,
        ferramentas: vec![
            ferramenta(
                1,
                "Fresa 6",
                TipoFerramenta::Fresa,
                6.0,
                vec![UsoDaFresa::Contorno],
            ),
            ferramenta(2, "Broca 8", TipoFerramenta::Broca, 8.0, vec![]),
            ferramenta(3, "Broca 5", TipoFerramenta::Broca, 5.0, vec![]),
            ferramenta(
                4,
                "Fresa 12",
                TipoFerramenta::Fresa,
                12.0,
                vec![UsoDaFresa::Furo],
            ),
            ferramenta(
                5,
                "Fresa 8",
                TipoFerramenta::Fresa,
                8.0,
                vec![UsoDaFresa::Rasgo, UsoDaFresa::Rebaixo],
            ),
        ],
        corte: Some(ConfigCorte {
            passar_da_chapa: mm(0.5),
            comprimento_da_rampa: mm(20.0),
            passo_lateral: 20,
            sentido: SentidoDoCorte::Concordante,
            area_da_peca_pequena: 0,
            pele: mm(0.0),
        }),
        gcode: None,
        de_exemplo: false,
    }
}

/// Um projeto com uma peça só (chapa de MDF de `espessura`, `comprimento` por `largura`) com as
/// `usinagens` dela. A peça é a única da chapa: a posição dela no plano é a do canto da área útil.
pub fn projeto_de_uma_peca(
    usinagens: Vec<Usinagem>,
    comprimento: f64,
    largura: f64,
    espessura: f64,
) -> Projeto {
    let mut p = Projeto::novo("Trajetória");
    p.transacao("uma peça", |tx| {
        let mdf = tx.inserir(chapa_mat("MDF Branco 18", espessura));
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(movel(ambiente, "Armário"));
        let peca = chapa(
            movel,
            Papel::Base,
            "Base",
            (comprimento, largura, espessura),
            mdf,
            Veio::Indiferente,
            so(None, None, None, None),
            usinagens,
        );
        tx.inserir(peca);
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Um projeto com `n` peças iguais (`comprimento` por `largura`, espessura `espessura`), cada uma
/// sem usinagem, todas no mesmo móvel: para medir a montagem de muitas peças.
pub fn projeto_de_pecas(n: usize, comprimento: f64, largura: f64, espessura: f64) -> Projeto {
    let mut p = Projeto::novo("Muitas peças");
    p.transacao("muitas peças", |tx| {
        let mdf = tx.inserir(chapa_mat("MDF Branco 18", espessura));
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(movel(ambiente, "Armário"));
        for i in 0..n {
            let peca = chapa(
                movel,
                Papel::Base,
                &format!("Peça {i}"),
                (comprimento, largura, espessura),
                mdf,
                Veio::Indiferente,
                so(None, None, None, None),
                vec![],
            );
            tx.inserir(peca);
        }
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Um projeto com uma peça só cujo furo é de um puxador (regra de uma peça), que vem `conferida` ou
/// não do catálogo (sem conferência, o `FB009` segura a usinagem).
pub fn projeto_com_ferragem(conferida: bool) -> Projeto {
    let mut p = Projeto::novo("Ferragem");
    p.transacao("ferragem", |tx| {
        let mdf = tx.inserir(chapa_mat("MDF Branco 18", 18.0));
        let puxador = tx.inserir(ItemFerragem {
            conferido_em: conferida.then(|| Conferencia {
                data: "2026-01-02".into(),
                por: "Teste".into(),
            }),
            ..item(
                "Puxador barra",
                "PUX-BARRA",
                "puxador",
                RegraFuracao::puxador(),
            )
        });
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(movel(ambiente, "Armário"));
        let peca = chapa(
            movel,
            Papel::Base,
            "Base",
            (200.0, 150.0, 18.0),
            mdf,
            Veio::Indiferente,
            so(None, None, None, None),
            vec![],
        );
        let peca = tx.inserir(peca);
        let aplicada = tx.inserir(FerragemAplicada {
            movel,
            item: puxador,
            origem: Origem::Manual,
            chapas: vec![peca],
            posicao: Medida::ZERO,
            afastamento: None,
            comprimento_nominal: None,
            etiquetas: vec![],
        });
        tx.alterar(peca, |ch: &mut Chapa| {
            ch.usinagens = vec![Usinagem::Furo {
                face: modelo::Face::Principal,
                x: mm(50.0),
                y: mm(60.0),
                diametro: mm(5.0),
                profundidade: mm(10.0),
                passante: false,
                escareado: false,
                origem: OrigemUsinagem::Ferragem(aplicada),
            }];
        })
        .expect("usinagem da peça");
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Um projeto com uma peça por lista de `usinagens` (cada peça com as da lista dela), todas de
/// `comprimento` por `largura` e espessura `espessura`, no mesmo móvel.
pub fn projeto_de_pecas_com_usinagens(
    usinagens: Vec<Vec<Usinagem>>,
    comprimento: f64,
    largura: f64,
    espessura: f64,
) -> Projeto {
    let mut p = Projeto::novo("Peças com usinagem");
    p.transacao("peças com usinagem", |tx| {
        let mdf = tx.inserir(chapa_mat("MDF Branco 18", espessura));
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nivel: None,
            nome: "Sala".into(),
            pe_direito: 2600.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let movel = tx.inserir_movel(movel(ambiente, "Armário"));
        for (i, da_peca) in usinagens.into_iter().enumerate() {
            let peca = chapa(
                movel,
                Papel::Base,
                &format!("Peça {i}"),
                (comprimento, largura, espessura),
                mdf,
                Veio::Indiferente,
                so(None, None, None, None),
                da_peca,
            );
            tx.inserir(peca);
        }
        Ok(())
    })
    .expect("montar o projeto de teste");
    p
}

/// Cadastro usual de quem não marca usos na fresa: a de 6 serve a tudo (sem uso marcado), e as
/// brocas de 3, 5, 8, 10, 15 e 35 (comprimento 30). É o cadastro das provas dos cantos do motor.
pub fn perfil_usual_do_motor() -> fabricacao::Perfil {
    use fabricacao::maquina::{Ferramenta, TipoFerramenta};
    let mut p = fabricacao::perfis_de_fabrica().remove(2);
    p.plano.nesting = Some(fabricacao::perfil::ConfigNesting {
        diametro_da_fresa: None,
        folga: mm(0.0),
    });
    let mut maquina = cadastro_de_maquina();
    let base: Ferramenta = maquina.ferramentas[0].clone();
    maquina.ferramentas.clear();
    let mut adicionar = |posicao: u32,
                         tipo: TipoFerramenta,
                         diametro: f64,
                         util: f64,
                         usos: Vec<fabricacao::maquina::UsoDaFresa>| {
        let mut f = base.clone();
        f.posicao = posicao;
        f.nome = format!("F{posicao}");
        f.tipo = tipo;
        f.diametro = mm(diametro);
        f.comprimento_util = mm(util);
        f.usos = usos;
        maquina.ferramentas.push(f);
    };
    adicionar(1, TipoFerramenta::Fresa, 6.0, 22.0, Vec::new());
    for (k, d) in [3.0, 5.0, 8.0, 10.0, 15.0, 35.0].into_iter().enumerate() {
        adicionar(2 + k as u32, TipoFerramenta::Broca, d, 30.0, Vec::new());
    }
    p.maquina = Some(maquina);
    p
}
