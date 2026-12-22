//! Projeto de teste pequeno, compartilhado pelos testes de peça e de verificação.
#![allow(dead_code)]

use chapas::VERSAO_MOTOR;
use modelo::{
    Ambiente, Caixa, Chapa, Chave, Conteudo, Fitas, Id, ItemFerragem, Material, Medida, Movel,
    Objeto, Origem, Papel, Projeto, Receita, Tampo, TipoMaterial, Transformacao, Usinagem, Vao,
    Veio,
};
use modelo::{Base, PadraoConstrutivo, RegraFuracao};

pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

pub struct Cena {
    pub projeto: Projeto,
    pub ambiente: Id<Ambiente>,
    pub movel: Id<Movel>,
    pub mdf18: Id<Material>,
    pub mdf15: Id<Material>,
    /// Fita de 1 mm x 22 mm.
    pub fita1: Id<Material>,
    /// Fita de 0,45 mm x 22 mm (não desconta no padrão).
    pub fita045: Id<Material>,
    /// Fita de 1 mm x 15 mm (mais estreita que a chapa de 18 mm).
    pub fita_estreita: Id<Material>,
    pub item: Id<ItemFerragem>,
}

pub fn chapa_mat(nome: &str, esp: f64) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.to_uppercase(),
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

fn fita_mat(nome: &str, esp: f64, larg: f64) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.to_uppercase(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: mm(larg),
            espessura: mm(esp),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

pub fn receita_minima(material: Id<Material>, motor: u32) -> Receita {
    Receita::um_trecho(
        motor,
        Caixa {
            largura: mm(600.0),
            altura: mm(700.0),
            profundidade: mm(500.0),
            material_caixa: material,
            material_fundo: material,
            material_frente: material,
            material_fita_caixa: None,
            material_fita_frente: None,
            tampo: Tampo::Nenhum,
            base: Base::Chao,
            lateral_a_vista: [false, false],
        },
        Vao {
            no: 1,
            conteudo: Conteudo::Livre(vec![]),
        },
        vec![],
        PadraoConstrutivo::default(),
        2,
    )
}

pub fn cena() -> Cena {
    let mut p = Projeto::novo("Obra de teste");
    let (ids, _) = p
        .transacao("cena", |tx| {
            let mdf18 = tx.inserir(chapa_mat("MDF 18", 18.0));
            let mdf15 = tx.inserir(chapa_mat("MDF 15", 15.0));
            let fita1 = tx.inserir(fita_mat("Fita 1", 1.0, 22.0));
            let fita045 = tx.inserir(fita_mat("Fita 045", 0.45, 22.0));
            let fita_estreita = tx.inserir(fita_mat("Fita estreita", 1.0, 15.0));
            let item = tx.inserir(ItemFerragem {
                forma: Default::default(),
                nome: "Minifix".into(),
                codigo: "MINIFIX".into(),
                revisao: 1,
                tipo: "minifix".into(),
                unidade: "un".into(),
                pecas_por_unidade: 1,
                codigos_externos: Default::default(),
                regra: RegraFuracao::minifix(),
                conferido_em: None,
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nivel: None,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Balcão".into(),
                posicao: Transformacao::identidade(),
                receita: Some(receita_minima(mdf18, VERSAO_MOTOR)),
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            Ok((
                ambiente,
                movel,
                mdf18,
                mdf15,
                fita1,
                fita045,
                fita_estreita,
                item,
            ))
        })
        .expect("montar cena");
    Cena {
        projeto: p,
        ambiente: ids.0,
        movel: ids.1,
        mdf18: ids.2,
        mdf15: ids.3,
        fita1: ids.4,
        fita045: ids.5,
        fita_estreita: ids.6,
        item: ids.7,
    }
}

impl Cena {
    /// Chapa do móvel da cena, com chave gerada (`indice` da chave) e a espessura dada.
    pub fn chapa(&self, indice: u16, comp: f64, larg: f64, esp: f64, fitas: Fitas) -> Chapa {
        Chapa {
            numero: 0,
            movel: self.movel,
            nome: Some(format!("Peça {indice}")),
            origem: Origem::Gerada {
                chave: Chave::nova(1, Papel::Base, indice),
            },
            papel: Papel::Base,
            comprimento: mm(comp),
            largura: mm(larg),
            espessura: mm(esp),
            material: if esp == 15.0 { self.mdf15 } else { self.mdf18 },
            veio: Veio::Indiferente,
            fitas,
            usinagens: vec![],
            posicao: Transformacao::identidade(),
            etiquetas: vec![],
        }
    }

    pub fn inserir<T: Objeto>(&mut self, valor: T) -> Id<T> {
        let (id, _) = self
            .projeto
            .transacao("inserir", |tx| Ok(tx.inserir(valor)))
            .expect("inserir na cena");
        id
    }

    pub fn alterar_chapa(&mut self, id: Id<Chapa>, f: impl FnOnce(&mut Chapa)) {
        self.projeto
            .transacao("alterar", |tx| tx.alterar(id, |c: &mut Chapa| f(c)))
            .expect("alterar chapa");
    }

    pub fn furo(x: f64, y: f64, d: f64, p: f64) -> Usinagem {
        Usinagem::Furo {
            face: modelo::Face::Principal,
            x: mm(x),
            y: mm(y),
            diametro: mm(d),
            profundidade: mm(p),
            passante: false,
            escareado: false,
            origem: modelo::OrigemUsinagem::Manual,
        }
    }
}

/// Um cadastro de máquina válido (uma fresa de contorno e uma broca), para os testes de perfil.
pub fn cadastro_de_maquina() -> crate::maquina::ConfigMaquina {
    use crate::maquina::{
        ConfigMaquina, EixoDaMesa, Ferramenta, Mesa, TipoFerramenta, UsoDaFresa, ZeroZ,
    };
    use crate::perfil::Canto;
    ConfigMaquina {
        mesa: Mesa {
            tamanho_x: mm(2_440.0),
            tamanho_y: mm(1_220.0),
            origem: Canto::InferiorEsquerdo,
            comprimento_da_chapa_em: EixoDaMesa::X,
            zero_z: ZeroZ::TopoDaChapa,
            altura_segura: mm(10.0),
            entrada_maxima_na_mesa: mm(0.5),
        },
        troca_automatica: true,
        ferramentas: vec![
            Ferramenta {
                posicao: 1,
                nome: "Fresa 6".to_owned(),
                tipo: TipoFerramenta::Fresa,
                diametro: mm(6.0),
                comprimento_util: mm(22.0),
                profundidade_por_passada: mm(5.0),
                avanco_de_entrada: 3_000,
                avanco_de_corte: 6_000,
                rotacao: 18_000,
                usos: vec![UsoDaFresa::Contorno],
            },
            Ferramenta {
                posicao: 2,
                nome: "Broca 8".to_owned(),
                tipo: TipoFerramenta::Broca,
                diametro: mm(8.0),
                comprimento_util: mm(20.0),
                profundidade_por_passada: mm(10.0),
                avanco_de_entrada: 2_000,
                avanco_de_corte: 2_000,
                rotacao: 12_000,
                usos: Vec::new(),
            },
        ],
        corte: None,
        gcode: None,
        de_exemplo: false,
    }
}
