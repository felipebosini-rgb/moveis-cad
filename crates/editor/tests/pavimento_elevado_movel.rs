//! Móvel em pavimento elevado (C): o mesmo móvel e as mesmas paredes no térreo (cota 0) e no
//! nível de 2800 mm dão os mesmos encaixes no canto, a mesma caixa, a mesma folga e o mesmo
//! arremate de teto, e o clique na vista 3D seleciona o móvel do pavimento elevado. A posição do
//! móvel é relativa ao piso do ambiente, então a da obra é a relativa mais a cota.

use std::cmp::Ordering;

use catalogo::CatalogoDaEmpresa;
use editor::encaixe::Encaixe;
use editor::{Item, Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Ambiente, Fase, Id, ItemFerragem, LadoDoArremate, LadoReferencia, Material, Medida, Movel,
    Nivel, Parede, PontoPlanta, Projeto, RegraFuracao, TipoMaterial,
};
use vista3d::ReferenciaObjeto;

/// Tolerância, em mm, das comparações entre as duas obras.
const TOL: f64 = 1e-6;

/// A cota do pavimento elevado, em mm.
const COTA_SUPERIOR: f64 = 2800.0;

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < TOL
}

fn perto_ponto(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| perto(a[i], b[i]))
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

/// A obra de uma sala 3000 × 2500 (interior em x ∈ [0, 3000], y ∈ [0, 2500]) com um ambiente de
/// pé-direito 2700, no nível de `elevacao` mm. O térreo (cota 0) existe nas duas obras; no caso
/// elevado há também o nível de 2800 e é nele que ficam o ambiente e as paredes.
fn obra(elevacao: f64) -> (Sessao, Id<Movel>) {
    use LadoReferencia::Centro;
    let mut p = Projeto::novo("Pavimento");
    let (ambiente, _) = p
        .transacao("Obra", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let nivel = if elevacao == 0.0 {
                terreo
            } else {
                tx.inserir(Nivel {
                    nome: "Superior".into(),
                    elevacao,
                    pe_direito: 2800.0,
                    ordem: 1,
                    etiquetas: vec![],
                })
            };
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            let cantos = [
                ((-75.0, -75.0), (3075.0, -75.0)),
                ((3075.0, -75.0), (3075.0, 2575.0)),
                ((3075.0, 2575.0), (-75.0, 2575.0)),
                ((-75.0, 2575.0), (-75.0, -75.0)),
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
            Ok(ambiente)
        })
        .unwrap();
    let mut s = Sessao::com_projeto(p);
    let m = s
        .inserir_movel_de_partida(&pedido(ambiente), &catalogo())
        .unwrap();
    (s, m)
}

/// A chave de ordem de um encaixe: a distância, o ponto do canto e onde o móvel fica nele. Os dois
/// encaixes de um mesmo canto (um por lado) têm a mesma distância e o mesmo ponto, então é a posição
/// do móvel que os separa; assim a ordem não depende da ordem da lista de cantos.
fn chave_do_encaixe(e: &Encaixe) -> (f64, [f64; 2], [f64; 3]) {
    (
        e.distancia,
        e.ponto,
        e.posicao.aplicar([1000.0, 500.0, 300.0]),
    )
}

fn comparar_chaves(a: (f64, [f64; 2], [f64; 3]), b: (f64, [f64; 2], [f64; 3])) -> Ordering {
    a.0.total_cmp(&b.0)
        .then(a.1[0].total_cmp(&b.1[0]))
        .then(a.1[1].total_cmp(&b.1[1]))
        .then(a.2[0].total_cmp(&b.2[0]))
        .then(a.2[1].total_cmp(&b.2[1]))
        .then(a.2[2].total_cmp(&b.2[2]))
}

/// Os encaixes do móvel na ordem da chave (não na da lista de cantos).
fn encaixes_ordenados(s: &Sessao, m: Id<Movel>) -> Vec<Encaixe> {
    let mut v = s.encaixes_no_canto(m);
    v.sort_by(|a, b| comparar_chaves(chave_do_encaixe(a), chave_do_encaixe(b)));
    v
}

/// Encaixa o móvel no primeiro encaixe da ordem da chave (o mais perto) e devolve o encaixe.
fn encaixar_primeiro(s: &mut Sessao, m: Id<Movel>) -> Encaixe {
    let e = encaixes_ordenados(s, m)
        .into_iter()
        .next()
        .expect("há canto na lista");
    s.encaixar_no_canto(m, e.parede_do_fundo, e.parede_do_lado)
        .unwrap();
    e
}

/// Um intervalo `(mínimo, máximo)` em mm.
type Faixa = (f64, f64);

/// A caixa do móvel (x, y, z) e a folga lateral, todas em mm, no sistema do móvel.
fn caixa(s: &Sessao, m: Id<Movel>) -> (Faixa, Faixa, Faixa, Faixa) {
    let c = s.caixa_do_encaixe(m).expect("caixa do móvel");
    (c.x, c.y, c.z, c.folga_lateral)
}

#[test]
fn encaixes_folga_caixa_e_arremate_de_teto_sao_os_mesmos_no_terreo_e_no_nivel_2800() {
    let (mut terreo, mt) = obra(0.0);
    let (mut elevado, me) = obra(COTA_SUPERIOR);

    // Os encaixes: o mesmo conjunto, com a mesma distância, o mesmo ponto de canto, o mesmo lado e a
    // mesma posição. O índice do canto não entra: segue a ordem da tabela de paredes.
    let et = encaixes_ordenados(&terreo, mt);
    let ee = encaixes_ordenados(&elevado, me);
    assert!(!et.is_empty(), "o móvel do térreo tem canto");
    assert_eq!(et.len(), ee.len(), "mesmo número de encaixes");
    for (x, y) in et.iter().zip(&ee) {
        assert_eq!(x.lado, y.lado);
        assert!(
            perto(x.distancia, y.distancia),
            "distância {} x {}",
            x.distancia,
            y.distancia
        );
        assert!(
            perto(x.ponto[0], y.ponto[0]) && perto(x.ponto[1], y.ponto[1]),
            "{:?} x {:?}",
            x.ponto,
            y.ponto
        );
        assert!(perto_ponto(
            x.posicao.aplicar([1000.0, 500.0, 300.0]),
            y.posicao.aplicar([1000.0, 500.0, 300.0])
        ));
    }

    // Encaixado no primeiro canto nas duas obras: a mesma caixa e a mesma folga lateral.
    encaixar_primeiro(&mut terreo, mt);
    encaixar_primeiro(&mut elevado, me);
    let (xt, yt, zt, folga_t) = caixa(&terreo, mt);
    let (xe, ye, ze, folga_e) = caixa(&elevado, me);
    for (a, b) in [(xt, xe), (yt, ye), (zt, ze), (folga_t, folga_e)] {
        assert!(perto(a.0, b.0) && perto(a.1, b.1), "{a:?} x {b:?}");
    }
    assert_eq!(terreo.folga_de_encaixe(), elevado.folga_de_encaixe());

    // A posição relativa ao piso é a mesma; a da obra soma a cota do nível (2800).
    let rel_t = terreo.projeto().obter(mt).unwrap().posicao;
    let rel_e = elevado.projeto().obter(me).unwrap().posicao;
    assert!(perto_ponto(
        rel_t.aplicar([0.0; 3]),
        rel_e.aplicar([0.0; 3])
    ));
    let obra_e = elevado
        .projeto()
        .posicao_do_movel_na_obra(elevado.projeto().obter(me).unwrap());
    assert!(
        perto(
            obra_e.aplicar([0.0; 3])[2],
            rel_e.aplicar([0.0; 3])[2] + COTA_SUPERIOR
        ),
        "a posição da obra sobe a cota"
    );

    // O arremate de teto: marcado nos dois, com a mesma folga e o mesmo estado.
    terreo
        .alternar_arremate(mt, 0, LadoDoArremate::Superior, None)
        .unwrap();
    elevado
        .alternar_arremate(me, 0, LadoDoArremate::Superior, None)
        .unwrap();
    let st = terreo.arremates_do_trecho(mt, 0).unwrap();
    let se = elevado.arremates_do_trecho(me, 0).unwrap();
    for (x, y) in st.iter().zip(se.iter()) {
        assert_eq!((x.marcado, x.permitido), (y.marcado, y.permitido));
        assert_eq!(x.folga, y.folga);
    }
    assert!(st[LadoDoArremate::Superior.indice()].marcado);
    let folga_teto_t = terreo.folga_superior_pelo_ambiente(mt, 0);
    let folga_teto_e = elevado.folga_superior_pelo_ambiente(me, 0);
    // Um aéreo (topo a 2200 mm) é o que chega ao teto de 2700: a folga cabe em (0, 600].
    assert!(
        folga_teto_t.is_some(),
        "o aéreo tem folga para o teto do ambiente"
    );
    assert_eq!(folga_teto_t, folga_teto_e);
}

/// Clicar na chapa de um móvel no pavimento de 2800 seleciona o móvel, e a caixa 3D dele fica no
/// nível: o mínimo em Z é a cota do térreo mais 2800.
#[test]
fn clicar_na_vista_3d_no_movel_do_pavimento_elevado_seleciona_o_movel() {
    let (mut terreo, mt) = obra(0.0);
    let (mut elevado, me) = obra(COTA_SUPERIOR);
    encaixar_primeiro(&mut terreo, mt);
    encaixar_primeiro(&mut elevado, me);

    let base_t = minimo_z_da_chapa_do_movel(&mut terreo, mt);
    let base_e = minimo_z_da_chapa_do_movel(&mut elevado, me);
    assert!(
        perto(base_e - base_t, COTA_SUPERIOR),
        "a caixa 3D sobe {COTA_SUPERIOR} mm: térreo {base_t}, elevado {base_e}"
    );

    // Clique no centro da chapa: pela identidade do objeto na cena e pelo pixel dele.
    let (id, centro, minimo, maximo) = {
        let cena = elevado.cena();
        let o = cena
            .objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == me))
            .expect("chapa do móvel na cena");
        let c = [
            (o.caixa.min[0] + o.caixa.max[0]) / 2.0,
            (o.caixa.min[1] + o.caixa.max[1]) / 2.0,
            (o.caixa.min[2] + o.caixa.max[2]) / 2.0,
        ];
        (o.id, c, o.caixa.min, o.caixa.max)
    };
    elevado.definir_viewport(800.0, 600.0);
    let cam = elevado.camera_vista();
    let (px, py, _) = cam
        .projetar(centro, 800.0, 600.0)
        .expect("centro da chapa visível");
    // O raio que sai desse pixel (o que o clique usa, em `Sessao::clicar_em`) tem de cruzar a caixa da
    // chapa a 2800. No app, o `id` vem da leitura do buffer de seleção da GPU, que não roda aqui: o id
    // vem da cena, e o raio prova que o pixel está sobre a chapa.
    let raio = cam
        .raio_do_pixel(px, py, 800.0, 600.0)
        .expect("raio do pixel");
    assert!(
        raio_cruza_caixa(raio.origem, raio.direcao, minimo, maximo),
        "o raio do pixel {px:.1},{py:.1} não cruza a chapa: origem {:?}, direção {:?}, caixa {minimo:?} a {maximo:?}",
        raio.origem,
        raio.direcao
    );
    elevado.clicar_em(id, px, py, Modificadores::default());
    assert!(
        elevado.selecao().contem(Item::Movel(me)),
        "o clique no móvel de 2800 seleciona o móvel: {:?}",
        elevado.selecao().itens().collect::<Vec<_>>()
    );
}

/// O raio `origem + t * direcao` (t >= 0) cruza a caixa `[minimo, maximo]`? Método dos eixos (slabs).
fn raio_cruza_caixa(
    origem: [f64; 3],
    direcao: [f64; 3],
    minimo: [f64; 3],
    maximo: [f64; 3],
) -> bool {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        if direcao[i].abs() < 1e-12 {
            if origem[i] < minimo[i] || origem[i] > maximo[i] {
                return false;
            }
            continue;
        }
        let inverso = 1.0 / direcao[i];
        let (mut a, mut b) = (
            (minimo[i] - origem[i]) * inverso,
            (maximo[i] - origem[i]) * inverso,
        );
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        t0 = t0.max(a);
        t1 = t1.min(b);
    }
    t0 <= t1
}

/// O menor Z da caixa 3D de uma chapa do móvel, em mm.
fn minimo_z_da_chapa_do_movel(s: &mut Sessao, m: Id<Movel>) -> f64 {
    let cena = s.cena();
    cena.objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == m))
        .map(|o| o.caixa.min[2])
        .fold(f64::INFINITY, f64::min)
}
