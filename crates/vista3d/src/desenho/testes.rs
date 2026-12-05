use super::*;
use crate::CameraVista;
use crate::cena::{Aparencia, MalhaMundo, ReferenciaObjeto};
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
    let l = LayoutDeMalhas::novo(&cena, None);
    assert_eq!(l.total_vertices, 5 * 36);
    assert!(!l.com_vidro && !l.tem_niveis());
    let p = l.tudo();
    assert_eq!(p.completo, vec![0..180]);
    assert_eq!((p.objetos, p.recortados, p.triangulos()), (5, 0, 60));
    assert!(p.niveis.is_empty() && p.vidro.is_empty());
    assert_eq!(p.chamadas(false, false), 1);
}

#[test]
fn o_recorte_parte_a_lista_e_funde_os_vizinhos() {
    let cena = cena_de_cinco();
    let l = LayoutDeMalhas::novo(&cena, None);
    // Tira o segundo e o quarto.
    let p = l.listar(&[], &|c| !(c.min[0] == -200.0 || c.min[0] == 200.0));
    assert_eq!(p.completo, vec![0..36, 72..108, 144..180]);
    assert_eq!((p.objetos, p.recortados), (3, 2));
    // Tira o último: o resto continua num intervalo só.
    let p = l.listar(&[], &|c| c.min[0] < 300.0);
    assert_eq!(p.completo, vec![0..144]);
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
    let l = LayoutDeMalhas::novo(&cena, None);
    assert!(l.com_vidro);
    assert_eq!(l.objetos[2].opacos, 72..90);
    assert_eq!(l.objetos[2].vidro, 0..18);
    assert_eq!(l.objetos[3].opacos, 90..126);
    // Concorda com a lista de índices que a GPU recebe.
    let (opacos, vidro) = crate::realista::materiais::indices_opacos_e_vidro(&cena);
    assert_eq!(opacos.len() as u32, l.objetos.last().unwrap().opacos.end);
    assert_eq!(vidro.len() as u32, l.objetos.last().unwrap().vidro.end);
    let p = l.tudo();
    assert_eq!(p.opacos, vec![0..(opacos.len() as u32)]);
    assert_eq!(p.vidro, vec![0..(vidro.len() as u32)]);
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
    let l = LayoutDeMalhas::novo(&cena, Some(&niveis));
    assert!(l.tem_niveis());
    assert_eq!(
        l.objetos[0].niveis.len(),
        niveis.por_objeto[0].as_ref().unwrap().niveis.len()
    );
    assert!(l.objetos[1].niveis.is_empty());
    // Os intervalos dos níveis são contíguos e cobrem o buffer de níveis.
    let mut fim = 0;
    for r in &l.objetos[0].niveis {
        assert_eq!(r.start, fim);
        fim = r.end;
    }
    assert_eq!(fim, l.total_vertices_niveis);
    // Escolha 2 do objeto 0: o intervalo do nível 2 entra em `niveis` e o do objeto 0 sai de
    // `completo`.
    let p = l.listar(&[2, 0], &|_| true);
    assert_eq!(p.niveis, vec![l.objetos[0].niveis[1].clone()]);
    assert_eq!(p.completo, vec![l.objetos[1].vertices.clone()]);
    assert_eq!(p.com_nivel, 1);
    assert_eq!(
        p.triangulos(),
        (l.objetos[0].niveis[1].len() + l.objetos[1].vertices.len()) as u32 / 3
    );
    // Escolha fora da faixa (nível 9) ou ausente: completo.
    let p = l.listar(&[9], &|_| true);
    assert_eq!(p.com_nivel, 0);
    assert!(p.niveis.is_empty());
    // Cena que mudou depois dos níveis: o layout não usa mais os níveis do objeto alterado.
    let mut cena2 = cena.clone();
    cena2.objetos[0].malha.cores[0] = [1, 2, 3, 255];
    assert!(!LayoutDeMalhas::novo(&cena2, Some(&niveis.validar(&cena2))).tem_niveis());
    assert!(LayoutDeMalhas::novo(&cena, Some(&niveis.validar(&cena))).tem_niveis());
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
    let l = LayoutDeMalhas::novo(&cena, Some(&niveis));
    let cam = |d: f64| CameraVista {
        olho: [0.0, -d, 0.0],
        alvo: [0.0; 3],
        ..camera()
    };
    assert_eq!(escolher_niveis(&l, &cam(400.0), 1080, 1.0), vec![0]);
    let longe = escolher_niveis(&l, &cam(8.0e6), 1080, 1.0)[0] as usize;
    assert_eq!(longe, l.objetos[0].niveis.len());
}
