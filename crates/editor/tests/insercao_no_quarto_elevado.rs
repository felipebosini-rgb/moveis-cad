//! Inserção de móvel num ambiente do pavimento elevado (I1): com a cozinha no térreo e o quarto no
//! nível de 2800 mm, um móvel inserido no quarto (`ambiente: Some(quarto)`) vai para o quarto, sai
//! na planta desse nível e não na do térreo, tem a base na cota 2800 na vista 3D, e o x dele sai da
//! caixa da obra (o que já está no 3D) sem se perder com o ambiente elevado.

use cad2d::vistas::{Escopo, ParametrosVista, Vista, camadas, gerar_planta};
use catalogo::CatalogoDaEmpresa;
use editor::planta::seletor::escopo_padrao;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Ambiente, Fase, Id, ItemFerragem, LadoReferencia, Material, Medida, Movel, Nivel, Parede,
    PontoPlanta, Projeto, RegraFuracao, TipoMaterial,
};
use vista3d::ReferenciaObjeto;

/// Tolerância, em mm.
const TOL: f64 = 1e-6;

/// A cota do nível do quarto, em mm.
const COTA_SUPERIOR: f64 = 2800.0;

/// A folga que a inserção põe entre a caixa da obra e o móvel novo, em mm (`FOLGA_DA_INSERCAO`
/// da sessão).
const FOLGA_DA_INSERCAO: f64 = 100.0;

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < TOL
}

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(ambiente: Id<Ambiente>) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::Aereo,
        nome: None,
        ambiente: Some(ambiente),
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// Os ids da obra: a cozinha no térreo e o quarto no nível de 2800, com as paredes de cada um.
struct Obra {
    sessao: Sessao,
    cozinha: Id<Ambiente>,
    quarto: Id<Ambiente>,
}

/// Uma sala de 3000 × 2500 de paredes no térreo (cozinha) e outra de 3000 × 2500 deslocada 5000
/// mm em x, no nível de 2800 (quarto). Pé-direito 2700 nos dois.
fn obra() -> Obra {
    use LadoReferencia::Centro;
    let mut p = Projeto::novo("Sobrado");
    let (ids, _) = p
        .transacao("Sobrado", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: COTA_SUPERIOR,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let cozinha = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(terreo),
                etiquetas: vec![],
            });
            let quarto = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Quarto".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(superior),
                etiquetas: vec![],
            });
            // Cada sala: um retângulo de paredes com o eixo na face de dentro (o interior é
            // 3000 × 2500, a partir do deslocamento `dx`).
            let salas = [(cozinha, terreo, 0.0), (quarto, superior, 5000.0)];
            for (ambiente, nivel, dx) in salas {
                let cantos = [
                    ((dx - 75.0, -75.0), (dx + 3075.0, -75.0)),
                    ((dx + 3075.0, -75.0), (dx + 3075.0, 2575.0)),
                    ((dx + 3075.0, 2575.0), (dx - 75.0, 2575.0)),
                    ((dx - 75.0, 2575.0), (dx - 75.0, -75.0)),
                ];
                for (a, b) in cantos {
                    tx.inserir(Parede {
                        ambiente,
                        nivel: Some(nivel),
                        inicio: PontoPlanta::novo(a.0, a.1),
                        fim: PontoPlanta::novo(b.0, b.1),
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: Centro,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    });
                }
            }
            Ok((cozinha, quarto))
        })
        .unwrap();
    Obra {
        sessao: Sessao::com_projeto(p),
        cozinha: ids.0,
        quarto: ids.1,
    }
}

/// A caixa 3D (mínimo e máximo, em mm) das chapas de um móvel na obra.
fn caixa_3d_do_movel(s: &mut Sessao, m: Id<Movel>) -> ([f64; 3], [f64; 3]) {
    let cena = s.cena();
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut achou = false;
    for o in cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == m))
    {
        achou = true;
        for i in 0..3 {
            min[i] = min[i].min(o.caixa.min[i]);
            max[i] = max[i].max(o.caixa.max[i]);
        }
    }
    assert!(achou, "o móvel tem chapas na cena 3D");
    (min, max)
}

/// Quantas entidades da planta vêm do objeto `uuid`, sem as cotas e os textos (que levam a origem
/// do objeto também).
fn entidades_na_planta(vista: &Vista, uuid: modelo::Uuid) -> usize {
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| vista.origens.get(&e.id) == Some(&uuid))
        .filter(|e| !matches!(e.comuns.camada.as_str(), camadas::COTA | camadas::TEXTO))
        .count()
}

#[test]
fn movel_inserido_no_quarto_do_nivel_2800_vai_para_o_quarto_e_sai_na_planta_dele() {
    let Obra {
        mut sessao,
        cozinha,
        quarto,
    } = obra();
    let movel_cozinha = sessao
        .inserir_movel_de_partida(&pedido(cozinha), &catalogo())
        .unwrap();
    let movel_quarto = sessao
        .inserir_movel_de_partida(&pedido(quarto), &catalogo())
        .unwrap();

    // O ambiente é o que foi pedido.
    let p = sessao.projeto();
    assert_eq!(p.obter(movel_quarto).unwrap().ambiente, quarto);
    assert_eq!(p.obter(movel_cozinha).unwrap().ambiente, cozinha);

    // A planta: o móvel do quarto sai na planta do nível 2800, não na do térreo.
    let nivel_do_quarto = p.obter(quarto).unwrap().nivel;
    let nivel_da_cozinha = p.obter(cozinha).unwrap().nivel;
    let uuid_quarto = movel_quarto.uuid();
    let uuid_cozinha = movel_cozinha.uuid();
    let planta_superior = gerar_planta(
        p,
        Escopo::Nivel(nivel_do_quarto),
        &ParametrosVista::default(),
    );
    let planta_terreo = gerar_planta(
        p,
        Escopo::Nivel(nivel_da_cozinha),
        &ParametrosVista::default(),
    );
    assert!(
        entidades_na_planta(&planta_superior, uuid_quarto) > 0,
        "o móvel do quarto aparece na planta do nível 2800"
    );
    assert_eq!(
        entidades_na_planta(&planta_terreo, uuid_quarto),
        0,
        "o móvel do quarto não aparece na planta do térreo"
    );
    assert!(
        entidades_na_planta(&planta_terreo, uuid_cozinha) > 0,
        "o móvel da cozinha aparece na planta do térreo"
    );
    // A planta padrão da sessão é a do primeiro ambiente (a cozinha, no térreo): o quarto só
    // aparece depois de trocar para o nível dele.
    assert_eq!(escopo_padrao(p), Escopo::Nivel(nivel_da_cozinha));
}

#[test]
fn base_do_movel_do_quarto_fica_na_cota_2800_e_o_x_sai_da_caixa_da_obra() {
    let Obra {
        mut sessao,
        cozinha,
        quarto,
    } = obra();
    let movel_cozinha = sessao
        .inserir_movel_de_partida(&pedido(cozinha), &catalogo())
        .unwrap();
    let movel_quarto = sessao
        .inserir_movel_de_partida(&pedido(quarto), &catalogo())
        .unwrap();

    // A posição é relativa ao piso do ambiente: a altura de instalação é a mesma nos dois.
    let rel_cozinha = sessao.projeto().obter(movel_cozinha).unwrap().posicao;
    let rel_quarto = sessao.projeto().obter(movel_quarto).unwrap().posicao;
    assert!(perto(rel_cozinha.translacao[2], rel_quarto.translacao[2]));

    // A base 3D: o móvel do quarto fica 2800 mm acima do móvel da cozinha, que está no térreo.
    let (min_cozinha, max_cozinha) = caixa_3d_do_movel(&mut sessao, movel_cozinha);
    let (min_quarto, _) = caixa_3d_do_movel(&mut sessao, movel_quarto);
    assert!(
        perto(min_quarto[2] - min_cozinha[2], COTA_SUPERIOR),
        "a base do quarto sobe a cota do nível: {} x {}",
        min_quarto[2],
        min_cozinha[2]
    );
    let obra_quarto = sessao
        .projeto()
        .posicao_do_movel_na_obra(sessao.projeto().obter(movel_quarto).unwrap());
    assert!(perto(
        obra_quarto.aplicar([0.0; 3])[2],
        rel_quarto.aplicar([0.0; 3])[2] + COTA_SUPERIOR
    ));

    // O x: a inserção põe o móvel novo depois da caixa da obra que já estava no 3D (o móvel da
    // cozinha, que chega até max_cozinha[0]), com a folga. O quarto está num nível diferente,
    // mas a caixa 3D já traz a cota, então o x não depende do pavimento.
    assert!(
        perto(min_quarto[0], max_cozinha[0] + FOLGA_DA_INSERCAO),
        "o x do quarto: {} x {}",
        min_quarto[0],
        max_cozinha[0] + FOLGA_DA_INSERCAO
    );
}
