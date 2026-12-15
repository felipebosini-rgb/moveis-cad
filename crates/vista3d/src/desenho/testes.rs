use super::*;
use crate::CameraVista;

/// Os intervalos de uma lista cuja cena é de um bloco só (todos no bloco 0).
fn intervalos(v: &[Faixa]) -> Vec<Range<u32>> {
    assert!(v.iter().all(|f| f.bloco == 0), "{v:?}");
    v.iter().map(|f| f.intervalo.clone()).collect()
}

use crate::cena::{Aparencia, MalhaMundo, ReferenciaObjeto};
use crate::desenho::Pedaco;
use modelo::{Id, Transformacao};

fn caixa_em(x: f64, y: f64, z: f64) -> MalhaMundo {
    MalhaMundo::caixa_orientada(
        &Transformacao::translacao(x, y, z),
        100.0,
        100.0,
        100.0,
        [9; 4],
    )
}

fn camera() -> CameraVista {
    CameraVista {
        olho: [0.0, -3000.0, 500.0],
        alvo: [0.0, 0.0, 500.0],
        cima: [0.0, 0.0, 1.0],
        projecao: modelo::Projecao::Perspectiva {
            campo_de_visao: 50.0,
        },
        perto: 100.0,
        longe: 20_000.0,
    }
}

fn volume_da(camera: &CameraVista, planos: Planos) -> Volume {
    let origem = camera.alvo;
    Volume::novo(
        &camera.matriz_visao_projecao_relativa(origem, 16.0 / 9.0),
        origem,
        planos,
        2.0,
        1080,
    )
}

fn caixa(min: V3, max: V3) -> Caixa3 {
    Caixa3 { min, max }
}

#[test]
fn o_recorte_deixa_o_que_esta_na_frente_e_tira_o_de_lado_de_tras_e_de_longe() {
    let c = camera();
    let v = volume_da(&c, Planos::TODOS);
    // No alvo.
    assert!(v.pode_ver(&caixa([-50.0, -50.0, 450.0], [50.0, 50.0, 550.0])));
    // Muito à direita e muito à esquerda.
    assert!(!v.pode_ver(&caixa([9000.0, 0.0, 400.0], [9100.0, 100.0, 500.0])));
    assert!(!v.pode_ver(&caixa([-9100.0, 0.0, 400.0], [-9000.0, 100.0, 500.0])));
    // Acima, abaixo.
    assert!(!v.pode_ver(&caixa([0.0, 0.0, 9000.0], [100.0, 100.0, 9100.0])));
    assert!(!v.pode_ver(&caixa([0.0, 0.0, -9100.0], [100.0, 100.0, -9000.0])));
    // Atrás da câmera.
    assert!(!v.pode_ver(&caixa([-50.0, -9000.0, 450.0], [50.0, -8000.0, 550.0])));
    // Além do plano distante.
    assert!(!v.pode_ver(&caixa([-50.0, 30_000.0, 450.0], [50.0, 30_100.0, 550.0])));
    // Uma caixa grande que contém a câmera (um cômodo) não pode ser recortada.
    assert!(v.pode_ver(&caixa([-5000.0; 3], [5000.0; 3])));
    // Uma caixa que só roça a borda direita fica.
    let borda = 3000.0 * (50.0f64.to_radians() / 2.0).tan() * 16.0 / 9.0;
    assert!(v.pode_ver(&caixa(
        [borda - 10.0, 0.0, 400.0],
        [borda + 500.0, 100.0, 500.0]
    )));
    assert!(!v.pode_ver(&caixa(
        [borda + 2.0 * borda, 0.0, 400.0],
        [borda * 4.0, 100.0, 500.0]
    )));
    // Caixa vazia ou com NaN: fica (não se sabe).
    assert!(v.pode_ver(&Caixa3::VAZIA));
    assert!(v.pode_ver(&caixa([f64::NAN; 3], [f64::NAN; 3])));
}

#[test]
fn os_planos_escolhidos_sao_os_unicos_testados() {
    let c = camera();
    let atras = caixa([-50.0, -9000.0, 450.0], [50.0, -8000.0, 550.0]);
    assert!(!volume_da(&c, Planos::TODOS).pode_ver(&atras));
    // Só os laterais: uma caixa atrás da câmera e no meio do campo de visão também fica fora
    // (x,y implicam w >= 0), mas uma além do plano distante só sai com o plano distante.
    assert!(!volume_da(&c, Planos::LATERAIS).pode_ver(&atras));
    let alem = caixa([-50.0, 30_000.0, 450.0], [50.0, 30_100.0, 550.0]);
    assert!(volume_da(&c, Planos::LATERAIS).pode_ver(&alem));
    assert!(!volume_da(&c, Planos::SEM_PERTO).pode_ver(&alem));
    // Perto: uma caixa entre o olho e o plano próximo só sai com o plano próximo.
    let junto = caixa([-1.0, -2950.0, 499.0], [1.0, -2940.0, 501.0]);
    assert!(volume_da(&c, Planos::LATERAIS).pode_ver(&junto));
    assert!(!volume_da(&c, Planos::TODOS).pode_ver(&junto));
}

#[test]
fn a_margem_cobre_o_deslocamento_subpixel() {
    // Uma caixa a meio pixel para fora da borda direita ainda aparece com o deslocamento do
    // acúmulo; com a margem, o volume a mantém.
    let c = camera();
    let aspecto = 16.0 / 9.0;
    let metade_largura = 3000.0 * (50.0f64.to_radians() / 2.0).tan() * aspecto;
    let mm_por_px = 2.0 * metade_largura / 1920.0;
    let sem_margem = Volume::novo(
        &c.matriz_visao_projecao_relativa(c.alvo, aspecto),
        c.alvo,
        Planos::TODOS,
        0.0,
        1080,
    );
    let com_margem = volume_da(&c, Planos::TODOS);
    let fora_por_meio_pixel = caixa(
        [metade_largura + 0.5 * mm_por_px, 0.0, 400.0],
        [metade_largura + 300.0, 1.0, 500.0],
    );
    assert!(!sem_margem.pode_ver(&fora_por_meio_pixel));
    assert!(com_margem.pode_ver(&fora_por_meio_pixel));
}

fn cena_de_cinco() -> CenaVista {
    let mut c = CenaVista::vazia();
    for k in 0..5 {
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("c{k}"),
            caixa_em(f64::from(k) * 200.0 - 400.0, 0.0, 450.0),
        );
    }
    c
}

#[test]
fn sem_recorte_e_sem_niveis_a_lista_e_um_desenho_so() {
    let cena = cena_de_cinco();
    let l = LayoutDeMalhas::novo(&cena, None, u32::MAX);
    assert_eq!(l.total_vertices, 5 * 36);
    assert!(!l.com_vidro && !l.tem_niveis());
    let p = l.tudo();
    assert_eq!(intervalos(&p.completo), vec![0..180]);
    assert_eq!((p.objetos, p.recortados, p.triangulos()), (5, 0, 60));
    assert!(p.niveis.is_empty() && p.vidro.is_empty());
    assert_eq!(p.chamadas(false, false), 1);
}

#[test]
fn o_recorte_parte_a_lista_e_funde_os_vizinhos() {
    let cena = cena_de_cinco();
    let l = LayoutDeMalhas::novo(&cena, None, u32::MAX);
    // Tira o segundo e o quarto.
    let p = l.listar(&[], &|c| !(c.min[0] == -200.0 || c.min[0] == 200.0));
    assert_eq!(intervalos(&p.completo), vec![0..36, 72..108, 144..180]);
    assert_eq!((p.objetos, p.recortados), (3, 2));
    // Tira o último: o resto continua num intervalo só.
    let p = l.listar(&[], &|c| c.min[0] < 300.0);
    assert_eq!(intervalos(&p.completo), vec![0..144]);
}

#[test]
fn cena_com_vidro_tem_listas_de_indices_por_objeto() {
    let mut cena = cena_de_cinco();
    let mut v = Aparencia::opaca("vidro", [200; 3], 0.1, 0.0);
    v.transparencia = 0.8;
    let a = cena.adicionar_aparencia(v);
    // O objeto 2 tem metade dos triângulos de vidro.
    for i in 0..6 {
        let m = &mut cena.objetos[2].malha;
        m.aparencias.resize(12, 0);
        m.aparencias[i] = a;
    }
    let l = LayoutDeMalhas::novo(&cena, None, u32::MAX);
    assert!(l.com_vidro);
    assert_eq!(l.objetos[2].pedacos[0].opacos, 72..90);
    assert_eq!(l.objetos[2].pedacos[0].vidro, 0..18);
    assert_eq!(l.objetos[3].pedacos[0].opacos, 90..126);
    // Concorda com a lista de índices que a GPU recebe.
    let (opacos, vidro) = crate::realista::materiais::indices_opacos_e_vidro(&cena);
    // Um bloco só: a soma das listas de índices dos pedaços é a lista inteira.
    let soma =
        |f: fn(&Pedaco) -> u32| -> u32 { l.objetos.iter().flat_map(|o| &o.pedacos).map(f).sum() };
    assert_eq!(soma(|q| q.opacos.len() as u32), opacos.len() as u32);
    assert_eq!(soma(|q| q.vidro.len() as u32), vidro.len() as u32);
    let p = l.tudo();
    assert_eq!(intervalos(&p.opacos), vec![0..(opacos.len() as u32)]);
    assert_eq!(intervalos(&p.vidro), vec![0..(vidro.len() as u32)]);
}

#[test]
fn os_niveis_vao_para_o_segundo_buffer_e_a_escolha_troca_o_intervalo() {
    use crate::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
    let mut cena = CenaVista::vazia();
    let m = crate::simplificacao::testes::esfera(300.0, 40, 56, [0.0; 3]);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "pesado".into(),
        m.clone(),
    );
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "leve".into(),
        caixa_em(2000.0, 0.0, 0.0),
    );
    let config = ConfigNiveis {
        triangulos_minimos: 100,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &config);
    let l = LayoutDeMalhas::novo(&cena, Some(&niveis), u32::MAX);
    assert!(l.tem_niveis());
    assert_eq!(
        l.objetos[0].niveis.len(),
        niveis.por_objeto[0].as_ref().unwrap().niveis.len()
    );
    assert!(l.objetos[1].niveis.is_empty());
    // Os intervalos dos níveis são contíguos e cobrem o buffer de níveis.
    let mut fim = 0;
    for pedacos in &l.objetos[0].niveis {
        for q in pedacos {
            assert_eq!(q.vertices.start, fim);
            fim = q.vertices.end;
        }
    }
    assert_eq!(fim, l.total_vertices_niveis);
    // Escolha 2 do objeto 0: o intervalo do nível 2 entra em `niveis` e o do objeto 0 sai de
    // `completo`.
    let p = l.listar(&[2, 0], &|_| true);
    assert_eq!(
        intervalos(&p.niveis),
        vec![l.objetos[0].niveis[1][0].vertices.clone()]
    );
    assert_eq!(
        intervalos(&p.completo),
        vec![l.objetos[1].pedacos[0].vertices.clone()]
    );
    assert_eq!(p.com_nivel, 1);
    assert_eq!(
        p.triangulos(),
        (l.objetos[0].niveis[1][0].vertices.len() + l.objetos[1].pedacos[0].vertices.len()) as u32
            / 3
    );
    // Escolha fora da faixa (nível 9) ou ausente: completo.
    let p = l.listar(&[9], &|_| true);
    assert_eq!(p.com_nivel, 0);
    assert!(p.niveis.is_empty());
    // Cena que mudou depois dos níveis: o layout não usa mais os níveis do objeto alterado.
    let mut cena2 = cena.clone();
    cena2.objetos[0].malha.cores[0] = [1, 2, 3, 255];
    assert!(!LayoutDeMalhas::novo(&cena2, Some(&niveis.validar(&cena2)), u32::MAX).tem_niveis());
    assert!(LayoutDeMalhas::novo(&cena, Some(&niveis.validar(&cena)), u32::MAX).tem_niveis());
}

#[test]
fn escolher_niveis_usa_a_distancia_do_olho() {
    use crate::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
    let mut cena = CenaVista::vazia();
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "pesado".into(),
        crate::simplificacao::testes::esfera(300.0, 60, 90, [0.0; 3]),
    );
    let config = ConfigNiveis {
        triangulos_minimos: 100,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &config);
    let l = LayoutDeMalhas::novo(&cena, Some(&niveis), u32::MAX);
    let cam = |d: f64| CameraVista {
        olho: [0.0, -d, 0.0],
        alvo: [0.0; 3],
        ..camera()
    };
    assert_eq!(escolher_niveis(&l, &cam(400.0), 1080, 1.0), vec![0]);
    let longe = escolher_niveis(&l, &cam(8.0e6), 1080, 1.0)[0] as usize;
    assert_eq!(longe, l.objetos[0].niveis.len());
}

/// Os triângulos globais que um conjunto de faixas cobre, na ordem em que o passe os desenha. Uma
/// faixa `[a, c)` (em vértices, ou em índices de 3 em 3) do bloco `b` é os triângulos
/// `blocos[b].start + a/3 .. + c/3`.
fn triangulos_das_faixas(l: &LayoutDeMalhas, faixas: &[Faixa]) -> Vec<u32> {
    let mut v = Vec::new();
    for f in faixas {
        let inicio = l.blocos[f.bloco as usize].start;
        v.extend((f.intervalo.start / 3..f.intervalo.end / 3).map(|t| inicio + t));
    }
    v
}

/// Os triângulos globais que as faixas de **índices** de um tipo (opacos ou de vidro) cobrem. A
/// lista de índices de um bloco só tem os triângulos dele desse tipo, então a posição `p` é o
/// `p`-ésimo deles dentro do bloco; `do_tipo` são os triângulos globais desse tipo, em ordem.
fn triangulos_das_faixas_de_indices(
    l: &LayoutDeMalhas,
    faixas: &[Faixa],
    do_tipo: &[u32],
) -> Vec<u32> {
    let mut v = Vec::new();
    for f in faixas {
        let bloco = &l.blocos[f.bloco as usize];
        let no_bloco: Vec<u32> = do_tipo
            .iter()
            .copied()
            .filter(|t| bloco.contains(t))
            .collect();
        let (a, c) = (f.intervalo.start / 3, f.intervalo.end / 3);
        v.extend_from_slice(&no_bloco[a as usize..c as usize]);
    }
    v
}

/// Os triângulos de vidro (ou não) de cada cena, na ordem global.
fn triangulos_com_vidro(cena: &CenaVista, vidro: bool) -> Vec<u32> {
    let mut v = Vec::new();
    let mut t = 0u32;
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            let id = o.malha.aparencia_do_triangulo(i) as usize;
            let e_vidro = id > 0
                && id <= cena.aparencias.len()
                && cena.aparencias[id - 1].transparencia > crate::realista::materiais::LIMIAR_VIDRO;
            if e_vidro == vidro {
                v.push(t);
            }
            t += 1;
        }
    }
    v
}

/// A cena de cinco caixas com o objeto 2 com metade dos triângulos de vidro (como no teste de
/// vidro acima).
fn cena_de_cinco_com_vidro() -> CenaVista {
    let mut cena = cena_de_cinco();
    let mut v = Aparencia::opaca("vidro", [200; 3], 0.1, 0.0);
    v.transparencia = 0.8;
    let a = cena.adicionar_aparencia(v);
    for i in 0..6 {
        let m = &mut cena.objetos[2].malha;
        m.aparencias.resize(12, 0);
        m.aparencias[i] = a;
    }
    cena
}

#[test]
fn com_blocos_pequenos_a_ordem_dos_triangulos_e_a_mesma_de_um_bloco_so() {
    let cena = cena_de_cinco();
    let um = LayoutDeMalhas::novo(&cena, None, u32::MAX);
    let varios = LayoutDeMalhas::novo(&cena, None, 5);
    assert!(varios.blocos.len() > 1);
    assert!(varios.blocos.iter().all(|r| r.len() <= 5));
    assert_eq!(varios.total_vertices, um.total_vertices);
    let p = varios.tudo();
    assert_eq!((p.objetos, p.recortados, p.triangulos()), (5, 0, 60));
    // Os triângulos, na ordem em que o plano os desenha, são os 60 da cena.
    assert_eq!(
        triangulos_das_faixas(&varios, &p.completo),
        (0..60).collect::<Vec<_>>()
    );
    // Nenhuma faixa passa do fim do seu bloco.
    for f in &p.completo {
        assert!(f.intervalo.end <= 3 * varios.blocos[f.bloco as usize].len() as u32);
    }
}

#[test]
fn o_recorte_com_blocos_cobre_o_mesmo_que_um_bloco_so() {
    let cena = cena_de_cinco();
    let um = LayoutDeMalhas::novo(&cena, None, u32::MAX);
    let varios = LayoutDeMalhas::novo(&cena, None, 7);
    let visivel = |c: &Caixa3| !(c.min[0] == -200.0 || c.min[0] == 200.0);
    let a = um.listar(&[], &visivel);
    let b = varios.listar(&[], &visivel);
    assert_eq!((a.objetos, a.recortados), (b.objetos, b.recortados));
    assert_eq!(
        triangulos_das_faixas(&um, &a.completo),
        triangulos_das_faixas(&varios, &b.completo)
    );
}

#[test]
fn com_vidro_as_listas_de_indices_de_cada_bloco_cobrem_os_mesmos_triangulos() {
    let cena = cena_de_cinco_com_vidro();
    let varios = LayoutDeMalhas::novo(&cena, None, 5);
    let p = varios.tudo();
    assert_eq!(
        triangulos_das_faixas_de_indices(&varios, &p.opacos, &triangulos_com_vidro(&cena, false)),
        triangulos_com_vidro(&cena, false)
    );
    assert_eq!(
        triangulos_das_faixas_de_indices(&varios, &p.vidro, &triangulos_com_vidro(&cena, true)),
        triangulos_com_vidro(&cena, true)
    );
    // O objeto 2 ocupa mais de um bloco (partido em triângulos), e a soma das suas faixas é o seu
    // tamanho.
    assert!(varios.objetos[2].pedacos.len() > 1);
}

#[test]
fn uma_decoracao_de_4_milhoes_de_triangulos_e_desenhada_inteira_em_blocos_do_teto() {
    use crate::blocos::{TETO_DO_BLOCO_BYTES, triangulos_por_bloco};
    use crate::limite_de_malha::BYTES_POR_TRIANGULO;
    let mut cena = CenaVista::vazia();
    let n = 4_000_000usize;
    let malha = MalhaMundo {
        posicoes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        triangulos: vec![[0, 1, 2]; n],
        cores: vec![[200, 200, 200, 255]; n],
        ..MalhaMundo::default()
    };
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "pesada".into(),
        malha,
    );
    let teto = triangulos_por_bloco(u64::MAX, TETO_DO_BLOCO_BYTES);
    let l = LayoutDeMalhas::novo(&cena, None, teto);
    // Nenhum bloco passa do teto em bytes e todos os triângulos estão em algum bloco.
    assert!(l.blocos.len() >= 3);
    for r in &l.blocos {
        assert!(u64::from(r.len() as u32) * BYTES_POR_TRIANGULO <= TETO_DO_BLOCO_BYTES);
    }
    assert_eq!(l.blocos.last().unwrap().end, n as u32);
    // O objeto é desenhado (não omitido) e a soma das faixas é a malha inteira.
    let p = l.tudo();
    assert_eq!((p.objetos, p.recortados), (1, 0));
    assert_eq!(p.triangulos(), n as u32);
    assert_eq!(triangulos_das_faixas(&l, &p.completo).len(), n);
    assert_eq!(l.objetos[0].pedacos.len(), l.blocos.len());
}

#[test]
fn os_niveis_em_blocos_cobrem_os_mesmos_triangulos() {
    use crate::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
    let mut cena = CenaVista::vazia();
    let m = crate::simplificacao::testes::esfera(300.0, 40, 56, [0.0; 3]);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "pesado".into(),
        m,
    );
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "leve".into(),
        caixa_em(2000.0, 0.0, 0.0),
    );
    let config = ConfigNiveis {
        triangulos_minimos: 100,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &config);
    let um = LayoutDeMalhas::novo(&cena, Some(&niveis), u32::MAX);
    // Blocos de 40 triângulos: os níveis (centenas deles) ocupam vários blocos, e o objeto 0 também.
    let varios = LayoutDeMalhas::novo(&cena, Some(&niveis), 40);
    assert!(varios.blocos_niveis.len() > 1);
    assert!(varios.objetos[0].pedacos.len() > 1);
    assert_eq!(varios.total_vertices_niveis, um.total_vertices_niveis);
    // Os mesmos triângulos de nível, na mesma ordem, em qualquer bloco.
    let tri = |l: &LayoutDeMalhas, p: &PlanoDeDesenho| -> Vec<u32> {
        p.niveis
            .iter()
            .flat_map(|f| {
                let inicio = l.blocos_niveis[f.bloco as usize].start;
                (f.intervalo.start / 3..f.intervalo.end / 3).map(move |t| inicio + t)
            })
            .collect()
    };
    for k in 1..=niveis.por_objeto[0].as_ref().unwrap().niveis.len() {
        let pa = um.listar(&[k as u8, 0], &|_| true);
        let pb = varios.listar(&[k as u8, 0], &|_| true);
        assert_eq!(pa.com_nivel, pb.com_nivel);
        assert_eq!(pa.triangulos(), pb.triangulos());
        assert_eq!(tri(&um, &pa), tri(&varios, &pb));
    }
}

#[test]
fn os_indices_de_cada_bloco_sao_os_globais_menos_a_base_do_bloco() {
    use crate::realista::materiais::{indices_do_intervalo, indices_opacos_e_vidro};
    let cena = cena_de_cinco_com_vidro();
    let l = LayoutDeMalhas::novo(&cena, None, 5);
    let (go, gv) = indices_opacos_e_vidro(&cena);
    let por_bloco: Vec<_> = l
        .blocos
        .iter()
        .map(|r| indices_do_intervalo(&cena, r.clone()))
        .collect();
    assert_eq!(por_bloco.len(), l.blocos.len());
    let (mut uo, mut uv) = (Vec::new(), Vec::new());
    for (r, (lo, lv)) in l.blocos.iter().zip(&por_bloco) {
        // Cada índice local é menor que o número de vértices do bloco.
        let n = 3 * r.len() as u32;
        assert!(lo.iter().chain(lv).all(|&v| v < n));
        let base = 3 * r.start;
        uo.extend(lo.iter().map(|v| v + base));
        uv.extend(lv.iter().map(|v| v + base));
    }
    assert_eq!(uo, go);
    assert_eq!(uv, gv);
}

#[test]
fn copias_opacas_do_mesmo_grupo_viram_uma_faixa_mesmo_com_outro_grupo_no_meio() {
    // M10: A, B, A, B na ordem dos objetos. Antes, cada cópia virava uma faixa (4 chamadas); agora
    // cada grupo opaco vira uma faixa, e a ordem de desenho dos grupos segue a da primeira cópia.
    let mut c = CenaVista::vazia();
    let base_a = c.registrar_malha_base(caixa_em(0.0, 0.0, 0.0));
    let base_b = c.registrar_malha_base(caixa_em(0.0, 0.0, 0.0));
    for (k, base) in [base_a, base_b, base_a, base_b].into_iter().enumerate() {
        c.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("c{k}"),
            base,
            Transformacao::translacao(f64::from(k as u32) * 300.0, 0.0, 0.0),
        );
    }
    let l = LayoutDeMalhas::novo(&c, None, u32::MAX);
    let p = l.listar(&[], &|_| true);
    assert_eq!(p.instancias.len(), 2, "{:?}", p.instancias);
    let total: u32 = p
        .instancias
        .iter()
        .map(|f| f.instancias.end - f.instancias.start)
        .sum();
    assert_eq!(total, 4, "as quatro cópias continuam desenhadas");
}
