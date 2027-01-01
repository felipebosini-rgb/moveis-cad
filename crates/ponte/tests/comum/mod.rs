//! Fixtures da ponte: um projeto com nível, ambiente e material, móveis (peças de caixa, com ou sem
//! receita), remessas com índice de blocos, itens e justificativas. Dados inventados; nada de disco.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use modelo::{
    AlvoDaJustificativa, Ambiente, ArquivoRecebido, Base, BlocoDoArquiteto,
    Caixa as CaixaDaReceita, Chapa, Conteudo, Fitas, Id, IndiceDeBlocos, ItemDaPonte,
    JustificativaDaPonte, Material, Medida, Movel, Nivel, Objeto, Origem, PadraoConstrutivo, Papel,
    PontoPlanta, Projeto, Receita, Recurso, RefBloco, Remessa, Tampo, TipoDeDiferenca,
    TipoMaterial, Transformacao, Trecho, Vao, Veio, Vetor3D,
};
use ponte::{Conferencia, Diferenca, ErroDaPonte};

/// Milímetros para a `Medida` (que conta micrômetros).
pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida em mm")
}

fn inserir<T: Objeto>(p: &mut Projeto, valor: T) -> Id<T> {
    p.transacao("inserir", |tx| Ok(tx.inserir(valor)))
        .expect("inserir")
        .0
}

/// Uma peça da caixa: o papel, a posição no sistema do móvel e as três medidas locais (mm).
#[derive(Clone)]
pub struct Peca {
    pub papel: Papel,
    pub posicao: Transformacao,
    pub comp: f64,
    pub larg: f64,
    pub esp: f64,
}

/// Uma peça de caixa na origem do móvel, de `w` (X) por `d` (Y) por `h` (Z).
pub fn caixa(w: f64, d: f64, h: f64) -> Vec<Peca> {
    vec![Peca {
        papel: Papel::Tampo,
        posicao: Transformacao::identidade(),
        comp: w,
        larg: d,
        esp: h,
    }]
}

/// Pose na obra de um móvel girado em torno de Z (graus). A origem do quadro do giro vai a
/// `(x, y)` medidos nesse quadro: a projeção no eixo X do móvel é `x`.
pub fn pose(graus: f64, x: f64, y: f64) -> Transformacao {
    let r = Transformacao::rotacao_z(graus);
    let v = r.aplicar([x, y, 0.0]);
    r.com_translacao(v[0], v[1], 0.0)
}

/// Como [`pose`], mas com altura `z` (mm, relativa ao piso do ambiente).
pub fn pose_alta(graus: f64, x: f64, y: f64, z: f64) -> Transformacao {
    let p = pose(graus, x, y);
    p.com_translacao(p.translacao[0], p.translacao[1], z)
}

/// Um bloco com contorno retangular `[x0, x1, y0, y1, z0, z1]` (mm, sistema do arquivo).
pub fn bloco(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> [f64; 6] {
    [x0, x1, y0, y1, z0, z1]
}

/// Bloco de 1000 mm de profundidade, de `x0` a `x1`, de `z0` a `z1`.
pub fn bloco_em_x(x0: f64, x1: f64, z0: f64, z1: f64) -> [f64; 6] {
    bloco(x0, x1, 0.0, 1000.0, z0, z1)
}

fn bloco_do_arquiteto(i: usize, b: &[f64; 6]) -> BlocoDoArquiteto {
    let [x0, x1, y0, y1, z0, z1] = *b;
    BlocoDoArquiteto {
        no: i as u32,
        pai: None,
        nome: format!("Bloco {i}"),
        guid: None,
        definicao: None,
        etiqueta: None,
        material: None,
        contorno: vec![
            PontoPlanta::novo(x0, y0),
            PontoPlanta::novo(x1, y0),
            PontoPlanta::novo(x1, y1),
            PontoPlanta::novo(x0, y1),
        ],
        z_min: z0,
        z_max: z1,
        triangulos: 12,
        impressao: "caixa".into(),
    }
}

/// O projeto de teste: um ambiente num nível de cota `cota` e os índices das remessas.
pub struct Mundo {
    pub p: Projeto,
    pub amb: Id<Ambiente>,
    material: Id<Material>,
    indices: BTreeMap<Id<Remessa>, Arc<IndiceDeBlocos>>,
    contador: u32,
}

impl Mundo {
    pub fn novo(cota: f64) -> Mundo {
        let mut p = Projeto::novo("Ponte de teste");
        let nivel = inserir(
            &mut p,
            Nivel {
                nome: "Térreo".into(),
                elevacao: cota,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            },
        );
        let amb = inserir(
            &mut p,
            Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            },
        );
        let material = inserir(
            &mut p,
            Material {
                nome: "MDF 18".into(),
                codigo: "MDF-18".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18.0),
                    comprimento: mm(2750.0),
                    largura: mm(1850.0),
                    tem_veio: false,
                    refilo: mm(0.0),
                },
                cor: None,
                textura: None,
                aparencia: None,
            },
        );
        Mundo {
            p,
            amb,
            material,
            indices: BTreeMap::new(),
            contador: 0,
        }
    }

    /// Um móvel com as peças dadas, na pose dada (a cota do piso do ambiente soma em Z).
    pub fn movel(&mut self, nome: &str, posicao: Transformacao, pecas: &[Peca]) -> Id<Movel> {
        self.movel_com(nome, posicao, pecas, None)
    }

    /// Um móvel com receita (ver [`Mundo::receita_com_base`]) e as peças dadas.
    pub fn movel_com_receita(
        &mut self,
        nome: &str,
        posicao: Transformacao,
        pecas: &[Peca],
        receita: Receita,
    ) -> Id<Movel> {
        self.movel_com(nome, posicao, pecas, Some(receita))
    }

    fn movel_com(
        &mut self,
        nome: &str,
        posicao: Transformacao,
        pecas: &[Peca],
        receita: Option<Receita>,
    ) -> Id<Movel> {
        let (amb, mat) = (self.amb, self.material);
        let pecas = pecas.to_vec();
        let (id, _) = self
            .p
            .transacao("movel", |tx| {
                let id = tx.inserir_movel(Movel {
                    ambiente: amb,
                    nome: nome.into(),
                    posicao,
                    receita: receita.clone(),
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 1,
                    bancada: None,
                });
                for peca in &pecas {
                    tx.inserir(Chapa {
                        movel: id,
                        nome: None,
                        origem: Origem::Manual,
                        papel: peca.papel.clone(),
                        comprimento: mm(peca.comp),
                        largura: mm(peca.larg),
                        espessura: mm(peca.esp),
                        material: mat,
                        veio: Veio::Indiferente,
                        fitas: Fitas::default(),
                        usinagens: vec![],
                        posicao: peca.posicao,
                        etiquetas: vec![],
                        numero: 0,
                    });
                }
                Ok(id)
            })
            .expect("movel");
        id
    }

    /// Uma receita mínima de um trecho (caixa de 600 por 700 por 560, sem frente e sem itens) com
    /// a base dada. Os materiais são os do projeto (chapa e fita de borda inseridas aqui). É a
    /// receita de `crates/modelo/tests/comum/mod.rs`, reduzida ao que a caixa usa.
    pub fn receita_com_base(&mut self, base: Base) -> Receita {
        let chapa = self.material;
        let fita = inserir(
            &mut self.p,
            Material {
                nome: "Fita branca 22 x 1".into(),
                codigo: "FT-BR-22".into(),
                revisao: 1,
                codigos_externos: BTreeMap::new(),
                tipo: TipoMaterial::Fita {
                    largura: mm(22.0),
                    espessura: mm(1.0),
                    combina_com: Some("MDF-18".into()),
                },
                cor: Some([250, 250, 250]),
                textura: None,
                aparencia: None,
            },
        );
        Receita {
            cantos: Vec::new(),
            motor: 1,
            trechos: vec![Trecho {
                acabamentos: Default::default(),
                caixa: CaixaDaReceita {
                    largura: mm(600.0),
                    altura: mm(700.0),
                    profundidade: mm(560.0),
                    material_caixa: chapa,
                    material_fundo: chapa,
                    material_frente: chapa,
                    material_fita_caixa: Some(fita),
                    material_fita_frente: Some(fita),
                    tampo: Tampo::Nenhum,
                    base,
                    lateral_a_vista: [false, false],
                },
                interior: Vao {
                    no: 0,
                    conteudo: Conteudo::Livre(Vec::new()),
                },
                frentes: Vec::new(),
            }],
            padrao: PadraoConstrutivo::default(),
            proximo_no: 1,
        }
    }

    /// As chapas de um móvel, em ordem de id.
    pub fn chapas(&self, movel: Id<Movel>) -> Vec<Id<Chapa>> {
        self.p.chapas_do_movel(movel).map(|(id, _)| id).collect()
    }

    /// Uma remessa com os blocos dados (todos marcados) e o encaixe dado. `com_indice` false: o
    /// índice não foi lido (a remessa existe, mas a conferência não o acha).
    pub fn remessa(
        &mut self,
        blocos: &[[f64; 6]],
        encaixe: Option<Transformacao>,
        com_indice: bool,
        substitui: Option<Id<Remessa>>,
    ) -> Id<Remessa> {
        self.remessa_com(blocos, encaixe, com_indice, substitui, [0.0; 3])
    }

    /// Como [`Mundo::remessa`], com o deslocamento da malha guardada (mm, nos eixos do projeto).
    pub fn remessa_com(
        &mut self,
        blocos: &[[f64; 6]],
        encaixe: Option<Transformacao>,
        com_indice: bool,
        substitui: Option<Id<Remessa>>,
        deslocamento: [f64; 3],
    ) -> Id<Remessa> {
        let indice = IndiceDeBlocos::novo(
            blocos
                .iter()
                .enumerate()
                .map(|(i, b)| bloco_do_arquiteto(i, b))
                .collect(),
        )
        .expect("índice de blocos");
        self.contador += 1;
        let hash = format!("{:064x}", self.contador);
        let quantidade = blocos.len() as u32;
        let marcados: Vec<u32> = (0..quantidade).collect();
        let [dx, dy, dz] = deslocamento;
        let (rid, _) = self
            .p
            .transacao("remessa", |tx| {
                let recurso = tx.inserir(Recurso {
                    hash: hash.clone(),
                    extensao: "json".into(),
                    nome_original: "blocos.json".into(),
                });
                Ok(tx.inserir(Remessa {
                    arquivo: ArquivoRecebido::novo("arquiteto.obj", 2048, "c".repeat(64)),
                    data: "2026-12-30".into(),
                    de_quem: "Escritório Exemplo".into(),
                    observacao: String::new(),
                    substitui,
                    malha: None,
                    deslocamento: Vetor3D::novo(dx, dy, dz),
                    encaixe,
                    travada: false,
                    indice: recurso,
                    quantidade_de_blocos: quantidade,
                    blocos_da_marcenaria: marcados.clone(),
                }))
            })
            .expect("remessa");
        if com_indice {
            self.indices.insert(rid, Arc::new(indice));
        }
        rid
    }

    /// Um item com os blocos `(remessa, posição no índice)` e os móveis dados.
    pub fn item(&mut self, blocos: &[(Id<Remessa>, u32)], moveis: &[Id<Movel>]) -> Id<ItemDaPonte> {
        let refs: Vec<RefBloco> = blocos
            .iter()
            .map(|(r, b)| RefBloco {
                remessa: *r,
                bloco: *b,
            })
            .collect();
        let moveis = moveis.to_vec();
        let (id, _) = self
            .p
            .transacao("item", |tx| {
                Ok(tx.inserir(ItemDaPonte {
                    blocos: refs.clone(),
                    moveis: moveis.clone(),
                }))
            })
            .expect("item");
        id
    }

    /// Troca a lista de móveis de um item (a mesma lista, em outra ordem, por exemplo).
    pub fn trocar_moveis(&mut self, item: Id<ItemDaPonte>, moveis: Vec<Id<Movel>>) {
        self.p
            .transacao("trocar moveis", |tx| {
                tx.alterar(item, |i: &mut ItemDaPonte| i.moveis = moveis.clone())
            })
            .expect("trocar moveis");
    }

    /// Muda o comprimento (mm) de uma chapa.
    pub fn mudar_comprimento(&mut self, chapa: Id<Chapa>, comprimento: f64) {
        self.p
            .transacao("mudar chapa", |tx| {
                tx.alterar(chapa, |c: &mut Chapa| c.comprimento = mm(comprimento))
            })
            .expect("mudar chapa");
    }

    /// Justifica uma diferença (alvo, tipo e a impressão dela).
    pub fn justificar(
        &mut self,
        alvo: AlvoDaJustificativa,
        tipo: TipoDeDiferenca,
        impressao: &str,
        data: &str,
    ) -> Id<JustificativaDaPonte> {
        let j = JustificativaDaPonte {
            alvo,
            diferenca: tipo,
            impressao: impressao.into(),
            texto: "Conferido na obra".into(),
            data: data.into(),
            por: "Ana".into(),
        };
        let (id, _) = self
            .p
            .transacao("justificar", |tx| Ok(tx.inserir(j.clone())))
            .expect("justificativa");
        id
    }

    /// A conferência com a tolerância dada, em mm.
    pub fn conferir(&self, tolerancia_mm: f64) -> Result<Conferencia, ErroDaPonte> {
        let indices = &self.indices;
        ponte::conferir(&self.p, &|id| indices.get(&id).cloned(), mm(tolerancia_mm))
    }
}

/// Os tipos das diferenças, na ordem em que saem.
pub fn tipos(c: &Conferencia) -> Vec<TipoDeDiferenca> {
    c.diferencas.iter().map(|d| d.tipo).collect()
}

/// As diferenças que batem no tipo.
pub fn do_tipo(c: &Conferencia, tipo: TipoDeDiferenca) -> Vec<&Diferenca> {
    c.diferencas.iter().filter(|d| d.tipo == tipo).collect()
}

/// Se dois números em mm são iguais até a décima milésima de milímetro.
pub fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-4
}

impl Mundo {
    /// Troca os blocos de um item: `(remessa, posição no índice)`.
    pub fn trocar_blocos(&mut self, item: Id<ItemDaPonte>, blocos: &[(Id<Remessa>, u32)]) {
        let refs: Vec<RefBloco> = blocos
            .iter()
            .map(|(r, b)| RefBloco {
                remessa: *r,
                bloco: *b,
            })
            .collect();
        self.p
            .transacao("trocar blocos", |tx| {
                tx.alterar(item, |i: &mut ItemDaPonte| i.blocos = refs.clone())
            })
            .expect("trocar blocos");
    }
}

/// O valor da medida de um eixo (móveis menos projeto), em mm.
pub fn medida_mm(c: &Conferencia, eixo: modelo::Eixo) -> Option<f64> {
    c.diferencas.iter().find_map(|d| match (d.tipo, d.valores) {
        (TipoDeDiferenca::Medida { eixo: e }, ponte::Valores::Medida { diferenca_mm, .. })
            if e == eixo =>
        {
            Some(diferenca_mm)
        }
        _ => None,
    })
}

/// O deslocamento de um eixo, em mm.
pub fn posicao_mm(c: &Conferencia, eixo: modelo::Eixo) -> Option<f64> {
    c.diferencas.iter().find_map(|d| match (d.tipo, d.valores) {
        (TipoDeDiferenca::Posicao { eixo: e }, ponte::Valores::Posicao { diferenca_mm })
            if e == eixo =>
        {
            Some(diferenca_mm)
        }
        _ => None,
    })
}

impl Mundo {
    /// Uma remessa que declara `quantidade` blocos, mas cujo índice lido só tem `do_indice` (os
    /// blocos que faltam no índice caem em `SemIndice`). Encaixe identidade.
    pub fn remessa_com_indice_curto(
        &mut self,
        do_indice: &[[f64; 6]],
        quantidade: u32,
    ) -> Id<Remessa> {
        let rid = self.remessa(do_indice, Some(Transformacao::identidade()), true, None);
        self.p
            .transacao("quantidade de blocos", |tx| {
                tx.alterar(rid, |r: &mut Remessa| {
                    r.quantidade_de_blocos = quantidade;
                    r.blocos_da_marcenaria = (0..quantidade).collect();
                })
            })
            .expect("quantidade de blocos");
        rid
    }
}
