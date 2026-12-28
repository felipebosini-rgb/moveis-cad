use super::*;
use crate::CameraVista;

/// Os intervalos de uma lista cuja cena é de um bloco só (todos no bloco 0).
fn intervalos(v: &[Faixa]) -> Vec<Range<u32>> {
    assert!(v.iter().all(|f| f.bloco == 0), "{v:?}");
    v.iter().map(|f| f.intervalo.clone()).collect()
}

use crate::cena::{Aparencia, GrupoInterno, MalhaMundo, ReferenciaObjeto};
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

// ---- Cópias internas (`grupos_internos`) feitas à mão: só o layout, sem placa ----

/// Triângulos de um trecho à mão: `n` triângulos com os seus três vértices (sem solda), numa grade de
/// 20 colunas de 100 mm, a partir de `x0`.
fn trecho_de_triangulos(n: usize, x0: f64) -> Vec<[V3; 3]> {
    (0..n)
        .map(|j| {
            let x = x0 + (j % 20) as f64 * 100.0;
            let y = (j / 20) as f64 * 100.0;
            [[x, y, 0.0], [x + 50.0, y, 0.0], [x, y + 50.0, 0.0]]
        })
        .collect()
}

/// Um objeto de decoração à mão: `trechos` trechos iguais de `n` triângulos (o primeiro é a base);
/// a cópia `k` fica `5.000 · k` mm à direita da base; antes da base, `extra` triângulos próprios
/// (os primeiros da malha: 0..extra). O grupo
/// interno tem a base e as outras cópias. Sem aparência (0), sem UV, cor 9 em tudo: quem testa muda
/// o que precisa depois de montar a cena.
fn cena_de_trechos(n: usize, trechos: usize, extra: usize) -> CenaVista {
    // O trecho próprio vem antes da base, para `inicio()` da base não ser 0.
    let mut tris = trecho_de_triangulos(extra, 50_000.0);
    for k in 0..trechos {
        tris.extend(trecho_de_triangulos(n, 5000.0 * k as f64));
    }
    let total = tris.len();
    let malha = MalhaMundo {
        posicoes: tris.iter().flatten().copied().collect(),
        triangulos: (0..total as u32)
            .map(|j| [3 * j, 3 * j + 1, 3 * j + 2])
            .collect(),
        cores: vec![[9, 9, 9, 255]; total],
        aparencias: vec![0; total],
        uvs: Vec::new(),
        arestas: Vec::new(),
    };
    let mut c = CenaVista::vazia();
    c.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Decoracao".into(),
        malha,
    );
    if trechos > 1 {
        let copias = (1..trechos)
            .map(|k| {
                let ini = (extra + k * n) as u32;
                (
                    ini..ini + n as u32,
                    Transformacao::translacao(5000.0 * k as f64, 0.0, 0.0),
                )
            })
            .collect();
        c.objetos[0].grupos_internos = vec![GrupoInterno {
            base: extra as u32..(extra + n) as u32,
            copias,
        }];
    }
    c
}

/// O layout de uma cena com um objeto só, sem níveis.
fn layout_de(c: &CenaVista) -> LayoutDeMalhas {
    LayoutDeMalhas::novo(c, None, u32::MAX)
}

#[test]
fn copias_de_trecho_viram_um_grupo_e_so_o_resto_fica_direto() {
    // 4 trechos de 1.000 triângulos e 10 próprios: a base e 3 cópias no grupo (poupa 3.000).
    let c = cena_de_trechos(1000, 4, 10);
    let l = layout_de(&c);
    assert_eq!(l.instanciados.len(), 1);
    assert_eq!(
        l.instanciados[0].base,
        BaseDoGrupo::Trecho {
            objeto: 0,
            triangulos: 10..1010
        }
    );
    let caixas: Vec<f64> = l.instanciados[0]
        .instancias
        .iter()
        .map(|i| i.caixa.min[0])
        .collect();
    assert_eq!(caixas, vec![0.0, 5000.0, 10000.0, 15000.0]);
    assert_eq!(
        l.trechos,
        vec![TrechoDireto {
            objeto: 0,
            triangulos: 0..10
        }]
    );
    assert_eq!(
        l.total_vertices, 30,
        "só o trecho próprio vai no buffer direto"
    );
    assert_eq!(
        l.tudo().vertices,
        3 * 4010,
        "12.000 pela base em 4 cópias e 30 do trecho próprio"
    );
}

#[test]
fn copia_com_canto_0_02_mm_fica_direta_e_com_0_005_mm_entra() {
    // Canto do 1º triângulo da 2ª cópia (índice 1.000) deslocado em X.
    let mut c = cena_de_trechos(1000, 4, 10);
    c.objetos[0].malha.posicoes[3030][0] += 0.02;
    let l = layout_de(&c);
    assert_eq!(l.instanciados[0].instancias.len(), 3);
    assert_eq!(
        l.trechos,
        vec![
            TrechoDireto {
                objeto: 0,
                triangulos: 0..10
            },
            TrechoDireto {
                objeto: 0,
                triangulos: 1010..2010
            },
        ]
    );

    let mut c = cena_de_trechos(1000, 4, 10);
    c.objetos[0].malha.posicoes[3030][0] += 0.005;
    let l = layout_de(&c);
    assert_eq!(l.instanciados[0].instancias.len(), 4);
    assert_eq!(
        l.trechos,
        vec![TrechoDireto {
            objeto: 0,
            triangulos: 0..10
        }]
    );
}

#[test]
fn segunda_copia_com_cor_aparencia_ou_uv_diferente_fica_direta() {
    let t = 1010;
    for quebra in 0..3 {
        let mut c = cena_de_trechos(1000, 4, 10);
        match quebra {
            0 => c.objetos[0].malha.cores[t] = [200, 0, 0, 255],
            1 => c.objetos[0].malha.aparencias[t] = 7,
            _ => {
                c.objetos[0].malha.uvs = vec![[[0.0, 0.0]; 3]; 4010];
                c.objetos[0].malha.uvs[t] = [[0.5, 0.0], [1.0, 0.0], [0.0, 1.0]];
            }
        }
        let l = layout_de(&c);
        assert_eq!(l.instanciados[0].instancias.len(), 3, "quebra {quebra}");
        assert_eq!(
            l.trechos,
            vec![
                TrechoDireto {
                    objeto: 0,
                    triangulos: 0..10
                },
                TrechoDireto {
                    objeto: 0,
                    triangulos: 1010..2010
                },
            ],
            "quebra {quebra}"
        );
    }
}

#[test]
fn base_com_triangulo_de_vidro_nao_tem_grupo() {
    let mut c = cena_de_trechos(1000, 4, 10);
    let vidro = c.adicionar_aparencia(Aparencia {
        transparencia: 1.0,
        ..Aparencia::opaca("Vidro", [200, 220, 230], 0.05, 0.0)
    });
    // Triângulo 15: dentro da base (ela começa em 10 agora).
    c.objetos[0].malha.aparencias[15] = vidro;
    let l = layout_de(&c);
    assert!(l.instanciados.is_empty());
    assert_eq!(
        l.trechos,
        vec![TrechoDireto {
            objeto: 0,
            triangulos: 0..4010
        }]
    );
}

#[test]
fn aparencia_texturizada_sem_uv_proprio_nao_tem_grupo_e_com_uv_tem() {
    let mut c = cena_de_trechos(1000, 4, 10);
    let texturizada = c.adicionar_aparencia(Aparencia {
        textura_cor: Some(0),
        ..Aparencia::opaca("Azulejo", [200, 200, 195], 0.55, 0.0)
    });
    c.objetos[0].malha.aparencias = vec![texturizada; 4010];
    let l = layout_de(&c);
    assert!(
        l.instanciados.is_empty(),
        "sem UV a textura sairia da posição"
    );
    assert_eq!(
        l.trechos,
        vec![TrechoDireto {
            objeto: 0,
            triangulos: 0..4010
        }]
    );

    c.objetos[0].malha.uvs = vec![[[0.0, 0.0]; 3]; 4010];
    let l = layout_de(&c);
    assert_eq!(l.instanciados.len(), 1);
    assert_eq!(l.instanciados[0].instancias.len(), 4);
}

#[test]
fn poupanca_minima_e_de_2000_triangulos() {
    // Base de 1.999 com 1 cópia poupa 1.999: não vale. Base de 2.000 poupa 2.000: vale.
    let l = layout_de(&cena_de_trechos(1999, 2, 0));
    assert!(l.instanciados.is_empty());
    let l = layout_de(&cena_de_trechos(2000, 2, 0));
    assert_eq!(l.instanciados.len(), 1);
    assert_eq!(l.instanciados[0].instancias.len(), 2);
}

#[test]
fn trecho_fora_da_malha_vazio_ou_sobreposto_nao_entra_e_nao_da_panico() {
    let mut c = cena_de_trechos(1000, 4, 10);
    let t = Transformacao::translacao(5000.0, 0.0, 0.0);
    let g = &mut c.objetos[0].grupos_internos[0];
    g.copias.push((4005..4015, t)); // além do fim da malha (4.010 triângulos)
    g.copias.push((5..5, t)); // vazio
    g.copias.push((0..1000, t)); // sobrepõe a base
    g.copias.push((1500..2500, t)); // sobrepõe a 1ª cópia aceita
    let l = layout_de(&c);
    assert_eq!(
        l.instanciados[0].instancias.len(),
        4,
        "só as 3 cópias boas entram"
    );
    assert_eq!(
        l.trechos,
        vec![TrechoDireto {
            objeto: 0,
            triangulos: 0..10
        }]
    );
}

#[test]
fn objeto_com_afastamento_do_desenho_nao_tem_grupo() {
    let mut c = cena_de_trechos(1000, 4, 10);
    c.objetos[0].afastamento_do_desenho_mm = 2.0;
    let l = layout_de(&c);
    assert!(l.instanciados.is_empty());
}

#[test]
fn trechos_diretos_bases_e_copias_cobrem_a_malha_uma_vez_so() {
    let c = cena_de_trechos(1000, 4, 10);
    let l = layout_de(&c);
    let mut faixas: Vec<Range<u32>> = l.trechos.iter().map(|t| t.triangulos.clone()).collect();
    for g in &l.instanciados {
        if let BaseDoGrupo::Trecho { triangulos, .. } = &g.base {
            faixas.push(triangulos.clone());
        }
    }
    for g in &c.objetos[0].grupos_internos {
        faixas.extend(g.copias.iter().map(|(r, _)| r.clone()));
    }
    let mut vezes = vec![0u32; 4010];
    for r in faixas {
        for i in r {
            vezes[i as usize] += 1;
        }
    }
    assert!(vezes.iter().all(|&v| v == 1), "{vezes:?}");
}

#[test]
fn objeto_nao_visivel_nao_tem_instancia_na_lista() {
    let c = cena_de_trechos(1000, 4, 10);
    let l = layout_de(&c);
    let p = l.listar(&[], &|_| false);
    assert!(p.instancias.is_empty());
    assert_eq!(p.recortados, 1);
    assert_eq!(p.vertices, 0);
}

#[test]
fn niveis_nao_emitem_instancia_nem_pedaco_completo() {
    use crate::simplificacao::{CacheDeNiveis, ConfigNiveis, NiveisDaCena};
    // Um objeto cuja malha tem duas cópias da mesma esfera (a base e a cópia em X = 2000 mm), com
    // o grupo interno que as liga: não sobra triângulo direto, e o objeto tem níveis.
    let esfera = crate::simplificacao::testes::esfera(300.0, 40, 56, [0.0; 3]);
    let n = esfera.triangulos.len() as u32;
    let nv = esfera.posicoes.len() as u32;
    // A base e a cópia (2000 mm em X) já no mundo; a cópia é a mesma malha, com os índices dela
    // deslocados por `nv`.
    let mut posicoes = esfera.posicoes.clone();
    posicoes.extend(esfera.posicoes.iter().map(|p| [p[0] + 2000.0, p[1], p[2]]));
    let mut triangulos = esfera.triangulos.clone();
    triangulos.extend(esfera.triangulos.iter().map(|t| t.map(|i| i + nv)));
    let mut cores = esfera.cores.clone();
    cores.extend_from_slice(&esfera.cores);
    let malha = MalhaMundo {
        posicoes,
        triangulos,
        cores,
        aparencias: Vec::new(),
        uvs: Vec::new(),
        arestas: Vec::new(),
    };
    let mut cena = CenaVista::vazia();
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "agrupado".into(),
        malha,
    );
    cena.objetos[0].grupos_internos = vec![GrupoInterno {
        base: 0..n,
        copias: vec![(n..2 * n, Transformacao::translacao(2000.0, 0.0, 0.0))],
    }];
    let config = ConfigNiveis {
        triangulos_minimos: 100,
        triangulos_de_decoracao_para_gerar: 0,
        ..ConfigNiveis::default()
    };
    let niveis = NiveisDaCena::gerar(&cena, &CacheDeNiveis::default(), &config);
    let l = LayoutDeMalhas::novo(&cena, Some(&niveis), u32::MAX);
    assert!(
        l.trechos.is_empty(),
        "a cena toda agrupada não tem trecho direto"
    );
    assert!(l.tem_niveis());

    // Com o nível 1 escolhido, o objeto sai só pelos níveis: nem cópia por instanciamento, nem o
    // pedaço completo do objeto.
    let p = l.listar(&[1], &|_| true);
    assert!(p.instancias.is_empty(), "{:?}", p.instancias);
    assert!(p.completo.is_empty(), "{:?}", p.completo);
    assert!(!p.niveis.is_empty());
    assert_eq!(p.com_nivel, 1);
}

// ---- Recorte por cópia (PR 3c): cada cópia de um objeto passa pela visão ----

/// Os intervalos de cópias (índices no grupo) das faixas de instâncias do plano, na ordem do plano.
fn faixas_de_copias(p: &PlanoDeDesenho) -> Vec<Range<u32>> {
    p.instancias.iter().map(|f| f.instancias.clone()).collect()
}

#[test]
fn copias_fora_da_visao_ficam_de_fora_e_as_de_dentro_formam_uma_faixa() {
    // Base em x = 0 e cópias em 5.000, 10.000 e 15.000 mm. Visível só min[0] < 7.000: as cópias 0 e 1.
    let c = cena_de_trechos(1000, 4, 10);
    let l = layout_de(&c);
    let p = l.listar(&[], &|caixa| caixa.min[0] < 7000.0);
    assert_eq!(faixas_de_copias(&p), vec![0..2]);
    // Duas cópias de 1.000 triângulos e o trecho próprio de 10.
    assert_eq!(p.vertices, 3 * 1000 * 2 + 3 * 10, "{p:?}");
    assert_eq!((p.objetos, p.recortados), (1, 0));
}

#[test]
fn so_as_copias_0_e_2_visiveis_viram_duas_faixas() {
    let c = cena_de_trechos(1000, 4, 10);
    let l = layout_de(&c);
    // A caixa do objeto (min[0] = 0) também passa; das cópias, só a 0 (x = 0) e a 2 (x = 10.000).
    let p = l.listar(&[], &|caixa| caixa.min[0] == 0.0 || caixa.min[0] == 10000.0);
    assert_eq!(faixas_de_copias(&p), vec![0..1, 2..3]);
    assert_eq!(p.vertices, 3 * 1000 * 2 + 3 * 10, "{p:?}");
}

#[test]
fn objeto_visivel_sem_copia_visivel_so_desenha_o_trecho_proprio() {
    // A caixa do objeto vai até x = 51.950 (o trecho próprio fica em x = 50.000); as cópias, até 16.950.
    let c = cena_de_trechos(1000, 4, 10);
    let l = layout_de(&c);
    let p = l.listar(&[], &|caixa| caixa.max[0] > 40_000.0);
    assert!(p.instancias.is_empty(), "{:?}", p.instancias);
    assert!(!p.completo.is_empty(), "o trecho próprio continua");
    assert_eq!(p.vertices, 3 * 10);
    assert_eq!((p.objetos, p.recortados), (1, 0));
}

#[test]
fn com_10_001_copias_a_visao_nao_testa_cada_uma_e_entram_todas() {
    // Base e 10.000 cópias de 1 triângulo (10.001 no total: acima do limite). A visão recusa toda
    // cópia (caixa de 50 mm de largura) e aceita a caixa do objeto (50 milhões de mm de largura).
    let c = cena_de_trechos(1, 10_001, 0);
    let l = layout_de(&c);
    let p = l.listar(&[], &|caixa| caixa.max[0] - caixa.min[0] > 1000.0);
    assert_eq!(faixas_de_copias(&p), vec![0..10_001]);
    assert_eq!(p.vertices, 3 * 10_001);
}

#[test]
fn com_10_000_copias_a_visao_testa_cada_uma_e_recusa_todas() {
    // No limite (10.000 no total) a visão testa cada cópia: recusando todas, nenhuma entra.
    let c = cena_de_trechos(1, 10_000, 0);
    let l = layout_de(&c);
    let p = l.listar(&[], &|caixa| caixa.max[0] - caixa.min[0] > 1000.0);
    assert!(p.instancias.is_empty(), "{:?}", p.instancias);
    assert_eq!(p.vertices, 0);
    assert_eq!(p.objetos, 1);
}

#[test]
fn grupo_malha_testa_o_objeto_uma_vez_e_o_resultado_e_o_de_sempre() {
    // Quatro objetos com uma cópia cada (A, B, A, B): cada um é testado uma vez, pela caixa dele.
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
    let chamadas = std::cell::Cell::new(0u32);
    let p = l.listar(&[], &|_| {
        chamadas.set(chamadas.get() + 1);
        true
    });
    assert_eq!(chamadas.get(), 4, "uma chamada por objeto");
    assert_eq!(faixas_de_copias(&p), vec![0..2, 0..2], "{:?}", p.instancias);
    assert_eq!(p.objetos, 4);
}

// ---- Correções da revisão do PR 3c: afastamento na caixa e cópias invisíveis pequenas ----

#[test]
fn afastamento_do_desenho_cresce_a_caixa_que_o_recorte_testa() {
    // Objeto com triângulos próprios; a visão pede max[0] >= max da malha + 1,5 mm. Sem afastamento a
    // caixa para no máximo da malha e fica de fora; com afastamento de 2 mm, a caixa cresce 2 mm e entra.
    let mut c = cena_de_trechos(1, 1, 10);
    let max_da_malha = c.objetos[0].caixa.max[0];
    let pede = |caixa: &Caixa3| caixa.max[0] >= max_da_malha + 1.5;
    let sem = layout_de(&c).listar(&[], &pede);
    assert_eq!((sem.objetos, sem.recortados), (0, 1));
    c.objetos[0].afastamento_do_desenho_mm = 2.0;
    let com = layout_de(&c).listar(&[], &pede);
    assert_eq!((com.objetos, com.recortados), (1, 0));
}

#[test]
fn copias_invisiveis_de_12_triangulos_entre_visiveis_viram_uma_faixa() {
    // Base de 12 triângulos e 10.000 cópias (no limite). As cópias pares ficam; cada ímpar é um buraco
    // de 12 triângulos (bem abaixo de 500): tudo vira uma faixa. A última cópia (ímpar) fica fora da faixa.
    let c = cena_de_trechos(12, 10_000, 0);
    let l = layout_de(&c);
    let p = l.listar(&[], &|caixa| {
        caixa.max[0] - caixa.min[0] > 100_000.0
            || ((caixa.min[0] / 5000.0).round() as u64).is_multiple_of(2)
    });
    assert_eq!(faixas_de_copias(&p), vec![0..9_999]);
    assert_eq!(p.vertices, 3 * 12 * 9_999, "{p:?}");
}

#[test]
fn buraco_de_500_triangulos_entre_duas_visiveis_se_junta() {
    // Base de 250 triângulos e 10 cópias. As cópias 3 e 4 (2 x 250 = 500 triângulos) ficam fora: junta.
    let c = cena_de_trechos(250, 10, 0);
    let l = layout_de(&c);
    assert_eq!(
        l.instanciados.len(),
        1,
        "o grupo vale: 9 x 250 triângulos poupados"
    );
    let p = l.listar(&[], &|caixa| {
        caixa.min[0] != 15_000.0 && caixa.min[0] != 20_000.0
    });
    assert_eq!(faixas_de_copias(&p), vec![0..10]);
    assert_eq!(p.vertices, 3 * 250 * 10, "{p:?}");
}

#[test]
fn buraco_de_mais_de_500_triangulos_nao_se_junta() {
    // Base de 251 triângulos: as mesmas 2 cópias fora somam 502 triângulos, acima de 500: não junta.
    let c = cena_de_trechos(251, 10, 0);
    let l = layout_de(&c);
    assert_eq!(
        l.instanciados.len(),
        1,
        "o grupo vale: 9 x 251 triângulos poupados"
    );
    let p = l.listar(&[], &|caixa| {
        caixa.min[0] != 15_000.0 && caixa.min[0] != 20_000.0
    });
    assert_eq!(faixas_de_copias(&p), vec![0..3, 5..10]);
    assert_eq!(p.vertices, 3 * 251 * 8, "{p:?}");
}
