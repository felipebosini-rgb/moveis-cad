//! Apoio dos testes de verificação: um armário simples "correto" montado à mão, que cada teste
//! estraga num ponto só.
//!
//! # O armário
//!
//! Espaço do móvel: X na largura, Y na profundidade (frente em y = 0, a porta em y < 0), Z na
//! altura. Medidas em milímetros:
//!
//! - caixa de 600 × 720 × 560, MDF de 15 mm; fundo de 6 mm em rasgo de 6,5 mm × 8 mm a 18 mm
//!   da traseira;
//! - 2 laterais, base e tampo entre elas, fundo, 1 porta de 597 × 717 mm (sobreposição total,
//!   MDF de 18 mm com veio) e 2 dobradiças;
//! - fita de 1 mm na borda da frente da caixa e nas quatro bordas da porta.
//!
//! Nenhuma das verificações acusa nada neste armário.
#![allow(dead_code)]

use std::collections::BTreeMap;

use chapas::verificacao::{
    Achado, ChavesPrevistas, Codigo, Contexto, PrevisaoDeChaves, RevisoesDoCatalogo, verificar_com,
};
use modelo::*;

/// Identificador determinístico.
pub fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// Medida em milímetros (aceita decimais).
pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

pub const MDF15: u128 = 10;
pub const MDF6: u128 = 11;
pub const FITA: u128 = 12;
pub const MDF18: u128 = 14;
pub const MINIFIX: u128 = 20;
pub const CAVILHA: u128 = 21;
pub const DOBRADICA: u128 = 23;
pub const CORREDICA: u128 = 24;
pub const SUPORTE: u128 = 25;
pub const PUXADOR: u128 = 26;
pub const AMBIENTE: u128 = 30;
pub const MOVEL: u128 = 100;
pub const LATERAL_ESQ: u128 = 200;
pub const LATERAL_DIR: u128 = 201;
pub const BASE: u128 = 202;
pub const TAMPO: u128 = 203;
pub const FUNDO: u128 = 204;
pub const PORTA: u128 = 205;
pub const DOB1: u128 = 300;
pub const DOB2: u128 = 301;

/// A chapa, pelo número.
pub fn chapa(n: u128) -> RefObjeto {
    RefObjeto::Chapa(id(n))
}

/// A ferragem, pelo número.
pub fn ferragem(n: u128) -> RefObjeto {
    RefObjeto::Ferragem(id(n))
}

/// O móvel do cenário.
pub fn movel() -> RefObjeto {
    RefObjeto::Movel(id(MOVEL))
}

/// Tudo o que entra no projeto de teste, para cada teste mexer antes de [`Cenario::construir`].
#[derive(Clone)]
pub struct Cenario {
    pub materiais: BTreeMap<u128, Material>,
    pub itens: BTreeMap<u128, ItemFerragem>,
    pub moveis: BTreeMap<u128, Movel>,
    pub chapas: BTreeMap<u128, Chapa>,
    pub ferragens: BTreeMap<u128, FerragemAplicada>,
}

pub fn material_chapa(nome: &str, codigo: &str, espessura: f64, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 3,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(espessura),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio,
            refilo: mm(10.0),
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

pub fn item(nome: &str, codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 2,
        tipo: nome.to_lowercase(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

/// Mapeamento de um eixo local da chapa para um eixo do móvel: (eixo do móvel, sentido
/// positivo).
pub type Mapa = [(usize, bool); 3];

/// Chapa com caixa alinhada aos eixos: `dim` é (comprimento, largura, espessura); `mapa` diz,
/// para cada eixo local, o eixo do móvel e o sentido; `min` é o canto mínimo da caixa no espaço
/// do móvel.
pub fn chapa_alinhada(
    papel: Papel,
    no: u32,
    dim: [f64; 3],
    mapa: Mapa,
    min: [f64; 3],
    material: u128,
) -> Chapa {
    let mut rotacao = [[0.0; 3]; 3];
    let mut translacao = min;
    for (local, (eixo, positivo)) in mapa.iter().enumerate() {
        rotacao[*eixo][local] = if *positivo { 1.0 } else { -1.0 };
        if !positivo {
            translacao[*eixo] += dim[local];
        }
    }
    Chapa {
        numero: 0,
        movel: id(MOVEL),
        nome: None,
        origem: Origem::Gerada {
            chave: Chave::nova(no, papel.clone(), 0),
        },
        papel,
        comprimento: mm(dim[0]),
        largura: mm(dim[1]),
        espessura: mm(dim[2]),
        material: id(material),
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: vec![],
        posicao: Transformacao {
            translacao,
            rotacao,
        },
        etiquetas: vec![],
    }
}

/// Furo manual.
pub fn furo(face: Face, x: f64, y: f64, diametro: f64, profundidade: f64) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(diametro),
        profundidade: mm(profundidade),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

/// Furo de uma ferragem.
pub fn furo_de(
    ferragem: u128,
    face: Face,
    x: f64,
    y: f64,
    diametro: f64,
    profundidade: f64,
) -> Usinagem {
    Usinagem::Furo {
        face,
        x: mm(x),
        y: mm(y),
        diametro: mm(diametro),
        profundidade: mm(profundidade),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Ferragem(id(ferragem)),
    }
}

/// Rasgo reto, de origem dada.
pub fn rasgo(
    face: Face,
    de: (f64, f64),
    ate: (f64, f64),
    largura: f64,
    profundidade: f64,
    origem: OrigemUsinagem,
) -> Usinagem {
    Usinagem::Rasgo {
        face,
        de: Ponto2::novo(mm(de.0), mm(de.1)),
        ate: Ponto2::novo(mm(ate.0), mm(ate.1)),
        largura: mm(largura),
        profundidade: mm(profundidade),
        origem,
    }
}

const ID_Y_RASGO: f64 = 538.75;

/// Chave de ferragem de teste: a chave da chapa dada, como ferragem de uma chapa só do
/// tipo dado e com o mesmo índice.
pub fn chave_ferragem(tipo: TipoFerragem, chave: Chave) -> ChaveFerragem {
    let indice = chave.indice;
    ChaveFerragem::de_uma_chapa(tipo, chave, indice)
}

/// O tipo de ferragem gerada de cada item do catálogo de teste.
fn tipo_do_item(item: u128) -> TipoFerragem {
    match item {
        MINIFIX => TipoFerragem::Minifix,
        CAVILHA => TipoFerragem::Cavilha,
        DOBRADICA => TipoFerragem::Dobradica,
        CORREDICA => TipoFerragem::Corredica,
        SUPORTE => TipoFerragem::Suporte,
        _ => TipoFerragem::Puxador,
    }
}

/// Dobradiça `n` da porta, como o motor grava: a lateral (calço) primeiro, a porta (caneco)
/// depois.
fn dobradica_aplicada(n: u32, posicao: f64) -> FerragemAplicada {
    FerragemAplicada {
        movel: id(MOVEL),
        item: id(DOBRADICA),
        origem: Origem::Gerada {
            chave: ChaveFerragem::juncao(
                TipoFerragem::Dobradica,
                Chave::nova(0, Papel::LateralEsquerda, 0),
                Chave::nova(1, Papel::Porta, 0),
                n as u16,
            ),
        },
        chapas: vec![id(LATERAL_ESQ), id(PORTA)],
        posicao: mm(posicao),
        afastamento: None,
        comprimento_nominal: None,
        etiquetas: vec![],
    }
}

impl Cenario {
    /// O armário correto, descrito no módulo.
    pub fn armario() -> Cenario {
        let mut materiais = BTreeMap::new();
        materiais.insert(
            MDF15,
            material_chapa("MDF Branco 15", "MDF-BR-15", 15.0, false),
        );
        materiais.insert(MDF6, material_chapa("MDF Branco 6", "MDF-BR-6", 6.0, false));
        materiais.insert(
            MDF18,
            material_chapa("MDF Carvalho 18", "MDF-CV-18", 18.0, true),
        );
        materiais.insert(
            FITA,
            Material {
                nome: "Fita branca 22 x 1".into(),
                codigo: "FT-BR-22".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Fita {
                    largura: mm(22.0),
                    espessura: mm(1.0),
                    combina_com: None,
                },
                cor: None,
                textura: None,
                aparencia: None,
            },
        );

        let mut itens = BTreeMap::new();
        itens.insert(
            MINIFIX,
            item("Minifix 15", "MFX15", RegraFuracao::minifix()),
        );
        itens.insert(
            CAVILHA,
            item("Cavilha 8x30", "CAV830", RegraFuracao::cavilha()),
        );
        itens.insert(
            DOBRADICA,
            item("Dobradiça 35", "DOB35", RegraFuracao::dobradica_caneco()),
        );
        itens.insert(
            CORREDICA,
            item(
                "Corrediça 450",
                "COR450",
                RegraFuracao::corredica_telescopica(),
            ),
        );
        itens.insert(
            SUPORTE,
            item(
                "Suporte de prateleira",
                "SUP5",
                RegraFuracao::suporte_prateleira(),
            ),
        );
        itens.insert(
            PUXADOR,
            item("Puxador 128", "PX128", RegraFuracao::puxador()),
        );

        let receita = Receita {
            cantos: Vec::new(),
            motor: chapas::VERSAO_MOTOR,
            trechos: vec![Trecho {
                acabamentos: Default::default(),
                caixa: Caixa {
                    largura: mm(600.0),
                    altura: mm(720.0),
                    profundidade: mm(560.0),
                    material_caixa: id(MDF15),
                    material_fundo: id(MDF6),
                    material_frente: id(MDF18),
                    material_fita_caixa: Some(id(FITA)),
                    material_fita_frente: Some(id(FITA)),
                    tampo: Tampo::Inteiro,
                    base: Base::Chao,
                    lateral_a_vista: [false, false],
                },
                interior: Vao {
                    no: 0,
                    conteudo: Conteudo::Livre(vec![]),
                },
                frentes: vec![Frente {
                    ligacao: None,
                    no: 1,
                    cobre: vec![0],
                    tipo: TipoFrente::Porta {
                        lado: LadoPorta::Esquerda,
                    },
                    sobreposicao: Sobreposicao::Total,
                    dobradica: Some(id(DOBRADICA)),
                    puxador: None,
                    pistao: None,
                    correr: None,
                }],
            }],
            padrao: PadraoConstrutivo::default(),
            proximo_no: 2,
        };
        let mut moveis = BTreeMap::new();
        moveis.insert(
            MOVEL,
            Movel {
                proximo_numero_peca: 1,
                ambiente: id(AMBIENTE),
                nome: "Armário".into(),
                posicao: Transformacao::identidade(),
                receita: Some(receita),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        );

        let frente_cx = Fitas {
            c1: Some(id(FITA)),
            ..Fitas::default()
        };
        // Lateral: comprimento = altura (Z), largura = profundidade (Y), espessura em X (a
        // face de verso fica para dentro na esquerda, a principal na direita).
        let lateral = |papel, x: f64| {
            let mut c = chapa_alinhada(
                papel,
                0,
                [720.0, 560.0, 15.0],
                [(2, true), (1, true), (0, false)],
                [x, 0.0, 0.0],
                MDF15,
            );
            c.fitas = frente_cx;
            c
        };
        let slot = |face| {
            rasgo(
                face,
                (0.0, ID_Y_RASGO),
                (720.0, ID_Y_RASGO),
                6.5,
                8.0,
                OrigemUsinagem::Receita,
            )
        };
        let mut lateral_esq = lateral(Papel::LateralEsquerda, 0.0);
        lateral_esq.usinagens.push(slot(Face::Verso));
        for (dob, z) in [(DOB1, 101.5), (DOB2, 618.5)] {
            for dz in [-16.0, 16.0] {
                lateral_esq
                    .usinagens
                    .push(furo_de(dob, Face::Verso, z + dz, 37.0, 5.0, 12.0));
            }
        }
        let mut lateral_dir = lateral(Papel::LateralDireita, 585.0);
        lateral_dir.usinagens.push(slot(Face::Principal));

        let horizontal = |papel, z: f64, face_do_rasgo| {
            let mut c = chapa_alinhada(
                papel,
                0,
                [570.0, 560.0, 15.0],
                [(0, true), (1, true), (2, true)],
                [15.0, 0.0, z],
                MDF15,
            );
            c.fitas = frente_cx;
            c.usinagens.push(rasgo(
                face_do_rasgo,
                (0.0, ID_Y_RASGO),
                (570.0, ID_Y_RASGO),
                6.5,
                8.0,
                OrigemUsinagem::Receita,
            ));
            c
        };
        let base = horizontal(Papel::Base, 0.0, Face::Principal);
        let tampo = horizontal(Papel::Tampo, 705.0, Face::Verso);

        let fundo = chapa_alinhada(
            Papel::Fundo,
            0,
            [586.0, 706.0, 6.0],
            [(0, true), (2, true), (1, false)],
            [7.0, 536.0, 7.0],
            MDF6,
        );

        let mut porta = chapa_alinhada(
            Papel::Porta,
            1,
            [717.0, 597.0, 18.0],
            [(2, true), (0, true), (1, true)],
            [1.5, -18.0, 1.5],
            MDF18,
        );
        porta.veio = Veio::Comprimento;
        porta.fitas = Fitas::todas(Some(id(FITA)));
        porta
            .usinagens
            .push(furo_de(DOB1, Face::Principal, 100.0, 22.5, 35.0, 12.5));
        porta
            .usinagens
            .push(furo_de(DOB2, Face::Principal, 617.0, 22.5, 35.0, 12.5));

        let mut chapas = BTreeMap::new();
        chapas.insert(LATERAL_ESQ, lateral_esq);
        chapas.insert(LATERAL_DIR, lateral_dir);
        chapas.insert(BASE, base);
        chapas.insert(TAMPO, tampo);
        chapas.insert(FUNDO, fundo);
        chapas.insert(PORTA, porta);

        let mut ferragens = BTreeMap::new();
        ferragens.insert(DOB1, dobradica_aplicada(0, 100.0));
        ferragens.insert(DOB2, dobradica_aplicada(1, 617.0));

        Cenario {
            materiais,
            itens,
            moveis,
            chapas,
            ferragens,
        }
    }

    pub fn chapa(&mut self, n: u128) -> &mut Chapa {
        self.chapas.get_mut(&n).expect("chapa do cenário")
    }

    pub fn movel(&mut self) -> &mut Movel {
        self.moveis.get_mut(&MOVEL).expect("móvel do cenário")
    }

    pub fn receita(&mut self) -> &mut Receita {
        self.movel().receita.as_mut().expect("receita do cenário")
    }

    pub fn material(&mut self, n: u128) -> &mut Material {
        self.materiais.get_mut(&n).expect("material do cenário")
    }

    pub fn item(&mut self, n: u128) -> &mut ItemFerragem {
        self.itens.get_mut(&n).expect("item do cenário")
    }

    pub fn ferragem(&mut self, n: u128) -> &mut FerragemAplicada {
        self.ferragens.get_mut(&n).expect("ferragem do cenário")
    }

    /// Acrescenta uma ferragem ao cenário (a chave vira [`chave_ferragem`] do tipo do item).
    pub fn adicionar_ferragem(&mut self, n: u128, item: u128, chapas: &[u128], chave: Chave) {
        self.ferragens.insert(
            n,
            FerragemAplicada {
                movel: id(MOVEL),
                item: id(item),
                origem: Origem::Gerada {
                    chave: chave_ferragem(tipo_do_item(item), chave),
                },
                chapas: chapas.iter().map(|c| id(*c)).collect(),
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: vec![],
            },
        );
    }

    /// Troca as chapas que a ferragem une, tirando as usinagens dela das chapas que saem (o
    /// modelo só aceita usinagem de ferragem nas chapas que ela une).
    pub fn trocar_chapas_da_ferragem(&mut self, n: u128, chapas: &[u128]) {
        self.ferragem(n).chapas = chapas.iter().map(|c| id(*c)).collect();
        let alvo = OrigemUsinagem::Ferragem(id(n));
        for (k, c) in self.chapas.iter_mut() {
            if !chapas.contains(k) {
                c.usinagens.retain(|u| u.origem() != alvo);
            }
        }
    }

    /// Torna o móvel livre: sem receita, e as chapas e ferragens passam a ser manuais (o
    /// modelo não aceita peça gerada em móvel sem receita).
    pub fn tornar_livre(&mut self) {
        self.movel().receita = None;
        for c in self.chapas.values_mut() {
            c.origem = Origem::Manual;
        }
        for f in self.ferragens.values_mut() {
            f.origem = Origem::Manual;
        }
    }

    /// Tira a ferragem e as usinagens dela nas chapas.
    pub fn remover_ferragem(&mut self, n: u128) {
        self.ferragens.remove(&n);
        let alvo = OrigemUsinagem::Ferragem(id(n));
        for c in self.chapas.values_mut() {
            c.usinagens.retain(|u| u.origem() != alvo);
        }
    }

    /// Monta o projeto por uma transação (a mesma validação do modelo vale).
    pub fn construir(&self) -> Projeto {
        let mut p = Projeto::novo("Teste");
        p.transacao("montar", |tx| {
            tx.inserir_com_id(
                id(AMBIENTE),
                Ambiente {
                    codigo: 0,
                    nome: "Cozinha".into(),
                    pe_direito: 2600.0,
                    ordem: 1,
                    nivel: None,
                    etiquetas: vec![],
                },
            )?;
            for (n, m) in &self.materiais {
                tx.inserir_com_id(id(*n), m.clone())?;
            }
            for (n, i) in &self.itens {
                tx.inserir_com_id(id(*n), i.clone())?;
            }
            for (n, m) in &self.moveis {
                tx.inserir_com_id(id(*n), m.clone())?;
            }
            for (n, c) in &self.chapas {
                tx.inserir_com_id(id(*n), c.clone())?;
            }
            for (n, f) in &self.ferragens {
                tx.inserir_com_id(id(*n), f.clone())?;
            }
            Ok(())
        })
        .expect("o cenário é um projeto válido");
        p
    }

    /// Monta e verifica com [`contexto_cenario`]: o cenário é montado à mão, não pelo motor.
    pub fn verificar(&self) -> Vec<Achado> {
        verificar_com(&self.construir(), &contexto_cenario())
    }
}

/// Previsão espelho: prevê exatamente as chapas e ferragens geradas que o móvel tem e os
/// alvos dos ajustes dele, sem junções nem pendências. Com ela as verificações que comparam com
/// a receita não acusam nada.
pub struct PrevisaoEspelho;

impl PrevisaoDeChaves for PrevisaoEspelho {
    fn prever(&self, projeto: &Projeto, id: Id<Movel>, movel: &Movel) -> Option<ChavesPrevistas> {
        let mut p = ChavesPrevistas {
            chapas: projeto
                .chapas_do_movel(id)
                .filter_map(|(_, c)| c.chave().cloned())
                .collect(),
            ferragens: projeto
                .ferragens_do_movel(id)
                .filter_map(|(_, f)| f.chave().cloned())
                .collect(),
            ..ChavesPrevistas::default()
        };
        for a in &movel.ajustes {
            match &a.alvo {
                Alvo::Chapa(k) => {
                    p.chapas.insert(k.clone());
                }
                Alvo::Ferragem(k) => {
                    p.ferragens.insert(k.clone());
                }
            }
        }
        Some(p)
    }
}

/// O contexto dos cenários montados à mão: a previsão do motor trocada explicitamente pela
/// [`PrevisaoEspelho`] (o cenário não é o que o motor gera, e a previsão do motor acusaria o
/// `CH027` em todos), sem catálogo e com a versão atual do motor.
pub fn contexto_cenario() -> Contexto<'static> {
    Contexto::default().com_previsao(&PrevisaoEspelho)
}

/// Os achados de um código.
pub fn do_codigo(achados: &[Achado], codigo: Codigo) -> Vec<&Achado> {
    achados.iter().filter(|a| a.codigo == codigo).collect()
}

fn ordenados(objetos: &[RefObjeto]) -> Vec<RefObjeto> {
    let mut v = objetos.to_vec();
    v.sort();
    v.dedup();
    v
}

/// Confere que há exatamente um achado do código com exatamente estas peças, do nível e do
/// móvel certos, com mensagem; devolve o achado.
#[track_caller]
pub fn dispara<'a>(achados: &'a [Achado], codigo: Codigo, objetos: &[RefObjeto]) -> &'a Achado {
    let esperados = ordenados(objetos);
    let certos: Vec<&Achado> = achados
        .iter()
        .filter(|a| a.codigo == codigo && a.objetos == esperados)
        .collect();
    assert_eq!(
        certos.len(),
        1,
        "esperava um achado {codigo} com {esperados:?}; achados: {:#?}",
        achados
            .iter()
            .map(|a| (a.codigo.as_str(), &a.objetos, &a.mensagem))
            .collect::<Vec<_>>()
    );
    let a = certos[0];
    assert_eq!(a.nivel, codigo.nivel());
    assert!(!a.mensagem.is_empty());
    achados_de_movel(a);
    a
}

#[track_caller]
fn achados_de_movel(a: &Achado) {
    assert!(
        a.movel == Some(id(MOVEL)) || a.movel.is_none(),
        "móvel inesperado: {:?}",
        a.movel
    );
}

/// Confere que nenhum achado tem o código.
#[track_caller]
pub fn nao_dispara(achados: &[Achado], codigo: Codigo) {
    let tem = do_codigo(achados, codigo);
    assert!(
        tem.is_empty(),
        "não esperava {codigo}; achados: {:#?}",
        tem.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
}

/// Previsão falsa: devolve sempre o mesmo conjunto de chaves.
pub struct PrevisaoFalsa(pub Option<ChavesPrevistas>);

impl PrevisaoDeChaves for PrevisaoFalsa {
    fn prever(
        &self,
        _projeto: &Projeto,
        _id: Id<Movel>,
        _movel: &Movel,
    ) -> Option<ChavesPrevistas> {
        self.0.clone()
    }
}

/// Catálogo falso: revisão por código.
#[derive(Default)]
pub struct CatalogoFalso {
    pub materiais: BTreeMap<String, u32>,
    pub ferragens: BTreeMap<String, u32>,
}

impl RevisoesDoCatalogo for CatalogoFalso {
    fn revisao_do_material(&self, codigo: &str) -> Option<u32> {
        self.materiais.get(codigo).copied()
    }

    fn revisao_da_ferragem(&self, codigo: &str) -> Option<u32> {
        self.ferragens.get(codigo).copied()
    }
}
