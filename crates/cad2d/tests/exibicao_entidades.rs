//! Entidades na exibição (etapa 2, parte B): inserção aninhada com espelho, cores, camadas,
//! polilinha, sólido, arco, bloco recursivo e os tipos de linha (que o original não desenhava).
//! Portado de `TTesteExibicao` do original em Pascal (base 4bdf0eb), mais testes novos.

mod comum;

use cad2d::documento::{
    Arco, Bloco, Chamada, Circulo, Documento2D, Entidade2D, EstiloCota, EstiloTexto, Forma2D,
    Insercao, Linha, Polilinha, Propriedades, Solido, TipoLinha, Vetor3D,
};
use cad2d::exibicao::{Exibicao, FormaPrimitiva, OpcoesExibicao, TipoPrimitiva, rgb_do_aci};
use comum::vista::*;
use comum::*;

const POR_BLOCO: i32 = 0;
const POR_CAMADA: i32 = 256;

fn linha_em(camada: &str, cor: i32, fim: (f64, f64)) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(0.0, 0.0),
        fim: v3(fim.0, fim.1),
    }));
    e.comuns.camada = camada.into();
    e.comuns.cor = cor;
    e
}

fn insercao(bloco: &str, pos: (f64, f64), escala: (f64, f64), rot: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: bloco.into(),
        posicao: v3(pos.0, pos.1),
        escala: Vetor3D::novo(escala.0, escala.1, 1.0),
        rotacao: rot,
        ..Insercao::default()
    }))
}

fn bloco_com(nome: &str, entidades: Vec<Entidade2D>) -> Bloco {
    let mut b = Bloco::novo(nome);
    b.entidades = entidades;
    b
}

// Pascal: TTesteExibicao.InsercaoAninhadaComEspelho
// Bloco IN (linha (0,0)-(1,0) e arco r 1 de 0 a 90) inserido em OUT em (5,0), escala (-1,1),
// giro 90; OUT inserido no modelo em (100,100), escala 2, giro 30. Contas feitas à mão.
#[test]
fn insercao_aninhada_com_espelho() {
    let mut d = Documento2D::novo();
    let l = linha_em("0", POR_CAMADA, (1.0, 0.0));
    let a = Entidade2D::nova(Forma2D::Arco(Arco {
        centro: v3(0.0, 0.0),
        raio: 1.0,
        angulo_inicio: 0.0,
        angulo_fim: 90.0,
    }));
    d.blocos.push(bloco_com("IN", vec![l, a]));
    d.blocos.push(bloco_com(
        "OUT",
        vec![insercao("IN", (5.0, 0.0), (-1.0, 1.0), 90.0)],
    ));
    d.modelo
        .push(insercao("OUT", (100.0, 100.0), (2.0, 2.0), 30.0));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 1);
    assert_eq!(x.quantos(TipoPrimitiva::Arco), 1);
    let c30 = (std::f64::consts::PI / 6.0).cos();
    for p in &x.primitivas {
        match &p.forma {
            FormaPrimitiva::Segmento { a, b } => {
                assert!(perto_de(*a, 100.0 + 10.0 * c30, 105.0), "início {a:?}");
                assert!(
                    perto_de(*b, 100.0 + 10.0 * c30 + 1.0, 100.0 + 5.0 - 2.0 * c30),
                    "fim {b:?}"
                );
            }
            FormaPrimitiva::Arco {
                centro,
                raio,
                angulo_inicio,
                angulo_fim,
                ..
            } => {
                assert!(
                    perto_de(*centro, 100.0 + 10.0 * c30, 105.0),
                    "centro {centro:?}"
                );
                perto(2.0, *raio, 1e-9);
                perto(210.0, *angulo_inicio, 1e-9); // espelho: início
                perto(300.0, *angulo_fim, 1e-9); // espelho: fim
            }
            outra => panic!("primitiva inesperada: {outra:?}"),
        }
    }
}

// Pascal: TTesteExibicao.Cores
#[test]
fn cores() {
    let mut d = Documento2D::novo();
    d.garantir_camada("L1").cor = 1;
    d.garantir_camada("L2").cor = 3;
    d.garantir_camada("DESLIGADA").ligada = false;
    d.garantir_camada("RGB").cor_rgb = Some(0x10_2030);

    let x = montar_uma(&d, &linha_em("L1", POR_CAMADA, (1.0, 1.0)));
    assert_eq!(x.primitivas[0].cor.aci, 1, "por camada");
    assert_eq!(x.primitivas[0].cor.rgb, 0xFF0000, "por camada RGB");
    assert_eq!(&*x.primitivas[0].camada, "L1");

    let x = montar_uma(&d, &linha_em("L1", 5, (1.0, 1.0)));
    assert_eq!(x.primitivas[0].cor.aci, 5, "ACI direta");
    assert_eq!(x.primitivas[0].cor.rgb, 0x0000FF);

    let mut l = linha_em("L1", 5, (1.0, 1.0));
    l.comuns.cor_rgb = Some(0x12_3456);
    let x = montar_uma(&d, &l);
    assert_eq!(x.primitivas[0].cor.aci, 0, "cor verdadeira");
    assert_eq!(x.primitivas[0].cor.rgb, 0x12_3456);

    let x = montar_uma(&d, &linha_em("RGB", POR_CAMADA, (1.0, 1.0)));
    assert_eq!(x.primitivas[0].cor.rgb, 0x10_2030, "RGB da camada");

    let x = montar_uma(&d, &linha_em("DESLIGADA", 1, (1.0, 1.0)));
    assert_eq!(x.quantidade(), 0, "camada desligada não desenha");

    d.blocos.push(bloco_com(
        "B",
        vec![
            linha_em("0", POR_BLOCO, (1.0, 1.0)),
            linha_em("0", POR_CAMADA, (1.0, 1.0)),
        ],
    ));
    let mut i = insercao("B", (0.0, 0.0), (1.0, 1.0), 0.0);
    i.comuns.camada = "L2".into();
    i.comuns.cor = 6;
    d.modelo.push(i);
    let x = montar(&d);
    assert_eq!(x.quantidade(), 2);
    let (mut por_bloco, mut por_camada) = (false, false);
    for p in &x.primitivas {
        assert_eq!(&*p.camada, "L2", "camada 0 do bloco vira a de quem insere");
        por_bloco |= p.cor.aci == 6;
        por_camada |= p.cor.aci == 3;
    }
    assert!(por_bloco, "por bloco = cor da inserção");
    assert!(
        por_camada,
        "por camada dentro do bloco = cor da camada da inserção"
    );
}

// Pascal: TTesteExibicao.PaletaAci
#[test]
fn paleta_aci() {
    assert_eq!(rgb_do_aci(1), 0xFF0000);
    assert_eq!(rgb_do_aci(7), 0xFFFFFF);
    assert_eq!(rgb_do_aci(8), 0x414141);
    assert_eq!(rgb_do_aci(10), 0xFF0000);
    assert_eq!(rgb_do_aci(11), 0xFFAAAA);
    assert_eq!(rgb_do_aci(30), 0xFF7F00);
    assert_eq!(rgb_do_aci(130), 0x00FFFF);
    assert_eq!(rgb_do_aci(250), 0x333333);
}

// Pascal: TTesteExibicao.HachuraEExtrusaoFicamDeFora
// A hachura sem contorno e a entidade com extrusão (0,0,-1) não são desenhadas, com aviso.
#[test]
fn hachura_e_extrusao_ficam_de_fora() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(
        cad2d::documento::Hachura::default(),
    )));
    let mut l = Entidade2D::nova(Forma2D::Linha(Linha::default()));
    l.comuns.extrusao = Vetor3D::novo(0.0, 0.0, -1.0);
    d.modelo.push(l);
    let x = montar(&d);
    assert_eq!(x.quantidade(), 0);
    assert_eq!(x.avisos.len(), 2, "dois avisos: {:?}", x.avisos);
}

// Pascal: TTesteExibicao.SolidoDeQuatroCantos
// SOLID de quatro cantos (DXF 10, 11, 12, 13): o polígono vai 1, 2, 4, 3.
#[test]
fn solido_de_quatro_cantos() {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Solido(Solido {
        cantos: [v3(0.0, 0.0), v3(10.0, 0.0), v3(0.0, 5.0), v3(10.0, 5.0)],
    })));
    let x = montar(&d);
    assert_eq!(x.quantidade(), 1);
    let (_, p) = poligonos(&x)[0];
    assert_eq!(p.len(), 4);
    assert!(perto_de(p[0], 0.0, 0.0));
    assert!(perto_de(p[1], 10.0, 0.0));
    assert!(perto_de(p[2], 10.0, 5.0), "canto 4 antes do 3");
    assert!(perto_de(p[3], 0.0, 5.0));
}

// Pascal: TTesteExibicao.PolilinhaComBojoELargura
// Bojo 1 de (0,0) a (2,0): meia volta anti-horária por baixo (centro (1,0), de 180 a 360). Bojo
// -1: por cima (de 0 a 180). Largura 2 numa reta: retângulo de meia largura 1.
#[test]
fn polilinha_com_bojo_e_largura() {
    let mut pl = Polilinha::default();
    pl.acrescentar(0.0, 0.0, 1.0);
    pl.acrescentar(2.0, 0.0, 0.0);
    let mut d = Documento2D::novo();
    d.modelo
        .push(Entidade2D::nova(Forma2D::Polilinha(pl.clone())));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Arco), 1);
    let FormaPrimitiva::Arco {
        centro,
        raio,
        angulo_inicio,
        angulo_fim,
        ..
    } = &x.primitivas[0].forma
    else {
        panic!("sem arco");
    };
    assert!(perto_de(*centro, 1.0, 0.0), "centro");
    perto(1.0, *raio, 1e-9);
    perto(180.0, *angulo_inicio, 1e-9);
    perto(0.0, *angulo_fim, 1e-9);

    pl.vertices[0].bojo = -1.0;
    d.modelo[0] = Entidade2D::nova(Forma2D::Polilinha(pl.clone()));
    let x = montar(&d);
    let FormaPrimitiva::Arco {
        angulo_inicio,
        angulo_fim,
        ..
    } = &x.primitivas[0].forma
    else {
        panic!("sem arco");
    };
    perto(0.0, *angulo_inicio, 1e-9); // bojo negativo: início
    perto(180.0, *angulo_fim, 1e-9); // bojo negativo: fim

    pl.vertices[0].bojo = 0.0;
    pl.largura_constante = 2.0;
    d.modelo[0] = Entidade2D::nova(Forma2D::Polilinha(pl));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Poligono), 1);
    let (_, p) = poligonos(&x)[0];
    assert_eq!(p.len(), 4);
    assert!(perto_de(p[0], 0.0, 1.0));
    assert!(perto_de(p[1], 2.0, 1.0));
    assert!(perto_de(p[2], 2.0, -1.0));
    assert!(perto_de(p[3], 0.0, -1.0));
}

// Pascal: TTesteExibicao.CamadaDesligadaOuCongeladaNaInsercao
// Inserção em camada desligada: some o que está na camada 0 do bloco, fica o que está em outra
// camada. Em camada congelada some tudo.
#[test]
fn camada_desligada_ou_congelada_na_insercao() {
    let mut d = Documento2D::novo();
    d.garantir_camada("FORA").ligada = false;
    d.garantir_camada("OUTRA");
    d.blocos.push(bloco_com(
        "B",
        vec![
            linha_em("0", POR_CAMADA, (1.0, 0.0)),
            linha_em("OUTRA", POR_CAMADA, (0.0, 1.0)),
        ],
    ));
    let mut i = insercao("B", (0.0, 0.0), (1.0, 1.0), 0.0);
    i.comuns.camada = "FORA".into();
    d.modelo.push(i);
    let x = montar(&d);
    assert_eq!(x.quantidade(), 1, "só a linha da OUTRA");
    assert_eq!(&*x.primitivas[0].camada, "OUTRA");
    let FormaPrimitiva::Segmento { b, .. } = &x.primitivas[0].forma else {
        panic!("sem segmento");
    };
    assert!(perto_de(*b, 0.0, 1.0));

    let c = d.camada_mut("FORA").expect("FORA");
    c.ligada = true;
    c.congelada = true;
    let x = montar(&d);
    assert_eq!(x.quantidade(), 0, "congelada: nada");
}

// Pascal: TTesteExibicao.BlocoQueInsereASiMesmo
// Bloco que insere a si mesmo (arquivo estragado): desenha uma vez e avisa, sem travar.
#[test]
fn bloco_que_insere_a_si_mesmo() {
    let mut d = Documento2D::novo();
    let mut es = vec![linha_em("0", POR_CAMADA, (1.0, 0.0))];
    for k in 1..=10 {
        es.push(insercao("A", (f64::from(k), 0.0), (1.0, 1.0), 0.0));
    }
    d.blocos.push(bloco_com("A", es));
    d.modelo.push(insercao("A", (0.0, 0.0), (1.0, 1.0), 0.0));
    let x = montar(&d);
    assert_eq!(x.quantidade(), 1, "a linha uma vez");
    assert_eq!(x.avisos.len(), 1, "um aviso: {:?}", x.avisos);
}

// Pascal: TTesteExibicao.LimitesDoArco
// Limites de um arco de 0 a 90 graus, raio 100, centro (0,0): só o quarto de cima à direita.
#[test]
fn limites_do_arco() {
    let mut d = Documento2D::novo();
    let mut a = Arco {
        raio: 100.0,
        angulo_inicio: 0.0,
        angulo_fim: 90.0,
        ..Arco::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Arco(a.clone())));
    let (mn, mx) = montar(&d).limites().expect("limites");
    assert!(perto_tol(mn, 0.0, 0.0, 1e-9), "mínimo {mn:?}");
    assert!(perto_tol(mx, 100.0, 100.0, 1e-9), "máximo {mx:?}");
    a.angulo_inicio = 80.0;
    a.angulo_fim = 100.0;
    d.modelo[0] = Entidade2D::nova(Forma2D::Arco(a));
    let (mn, mx) = montar(&d).limites().expect("limites");
    perto(100.0, mx.y, 1e-9); // passa pelo topo
    perto(100.0 * 100.0_f64.to_radians().cos(), mn.x, 1e-9); // ponta da esquerda
}

// ---- C6 da especificação de comportamento ----

// Caso C6: bloco com objeto na camada 0, inserido na camada PAREDE: o objeto aparece com as
// propriedades da PAREDE (camada, cor, espessura e tipo de linha por camada).
#[test]
fn caso_c6_objeto_da_camada_0_herda_a_parede() {
    let mut d = Documento2D::novo();
    let mut tl = TipoLinha::novo("TRACO");
    tl.elementos = vec![10.0, -5.0];
    d.tipos_linha.push(tl);
    let p = d.garantir_camada("PAREDE");
    p.cor = 3;
    p.espessura = 50;
    p.tipo_linha = "TRACO".into();
    d.blocos.push(bloco_com(
        "BLOCO",
        vec![
            // Camada 0, tudo por camada: herda da PAREDE.
            linha_em("0", POR_CAMADA, (100.0, 0.0)),
            // Camada 0 com cor própria: a cor fica, a camada herda.
            linha_em("0", 5, (0.0, 20.0)),
        ],
    ));
    let mut i = insercao("BLOCO", (0.0, 0.0), (1.0, 1.0), 0.0);
    i.comuns.camada = "PAREDE".into();
    d.modelo.push(i);
    let x = montar(&d);
    assert!(x.quantidade() >= 2, "{}", x.quantidade());
    for p in &x.primitivas {
        assert_eq!(&*p.camada, "PAREDE", "camada da inserção");
        assert_eq!(p.espessura, 50, "espessura da PAREDE");
    }
    // A primeira linha (100 mm, traço 10 e espaço 5) é desenhada em traços, na cor 3 (da PAREDE).
    let da_primeira: Vec<_> = x.primitivas.iter().filter(|p| p.cor.aci == 3).collect();
    assert_eq!(
        da_primeira.len(),
        7,
        "100 mm: 7 traços de 10 com espaço de 5"
    );
    // A segunda mantém a cor 5 própria (e o tipo de linha da PAREDE).
    assert!(x.primitivas.iter().any(|p| p.cor.aci == 5));
}

// ---- Tipos de linha (o original em Pascal não desenhava) ----

fn doc_com_traco() -> Documento2D {
    let mut d = Documento2D::novo();
    let mut tl = TipoLinha::novo("TRACO");
    tl.elementos = vec![10.0, -5.0];
    d.tipos_linha.push(tl);
    let mut ponto = TipoLinha::novo("PONTO");
    ponto.elementos = vec![0.0, -10.0];
    d.tipos_linha.push(ponto);
    d
}

fn com_tipo(mut e: Entidade2D, tipo: &str) -> Entidade2D {
    e.comuns.tipo_linha = tipo.into();
    e
}

#[test]
fn tipo_de_linha_traceja_a_linha() {
    let d = doc_com_traco();
    let e = com_tipo(linha_em("0", POR_CAMADA, (100.0, 0.0)), "TRACO");
    let x = montar_uma(&d, &e);
    let s = segmentos(&x);
    assert_eq!(s.len(), 7, "{s:?}");
    perto(0.0, s[0].0.x, 1e-9);
    perto(10.0, s[0].1.x, 1e-9);
    perto(15.0, s[1].0.x, 1e-9);
    perto(100.0, s[6].1.x, 1e-9);
}

#[test]
fn escala_de_tipo_da_entidade_e_do_documento_multiplicam() {
    let mut d = doc_com_traco();
    let mut e = com_tipo(linha_em("0", POR_CAMADA, (100.0, 0.0)), "TRACO");
    e.comuns.escala_tipo = 2.0;
    d.escala_tipos_linha = 1.5;
    // Traço 10 x 2 x 1,5 = 30 e espaço 15: 100 mm = 30 + 15 + 30 + 15 + 10.
    let x = montar_uma(&d, &e);
    let s = segmentos(&x);
    assert_eq!(s.len(), 3, "{s:?}");
    perto(30.0, s[0].1.x - s[0].0.x, 1e-9);
    perto(10.0, s[2].1.x - s[2].0.x, 1e-9);
}

#[test]
fn escala_da_insercao_nao_muda_o_tracejado() {
    let mut d = doc_com_traco();
    d.blocos.push(bloco_com(
        "B",
        vec![com_tipo(linha_em("0", POR_CAMADA, (50.0, 0.0)), "TRACO")],
    ));
    // A inserção dobra o tamanho (a linha vira 100) mas o traço continua 10 e o espaço 5.
    d.modelo.push(insercao("B", (0.0, 0.0), (2.0, 2.0), 0.0));
    let x = montar(&d);
    assert_eq!(segmentos(&x).len(), 7);
}

#[test]
fn tipo_por_camada_e_por_bloco() {
    let mut d = doc_com_traco();
    d.garantir_camada("TR").tipo_linha = "TRACO".into();
    // Por camada (vazio).
    let x = montar_uma(&d, &linha_em("TR", POR_CAMADA, (100.0, 0.0)));
    assert_eq!(segmentos(&x).len(), 7, "por camada");
    // Por bloco: o da inserção.
    d.blocos.push(bloco_com(
        "B",
        vec![com_tipo(linha_em("0", POR_CAMADA, (100.0, 0.0)), "ByBlock")],
    ));
    d.modelo.push(com_tipo(
        insercao("B", (0.0, 0.0), (1.0, 1.0), 0.0),
        "TRACO",
    ));
    let x = montar(&d);
    assert_eq!(segmentos(&x).len(), 7, "por bloco");
}

#[test]
fn tracejado_continua_pela_polilinha_e_pelo_arco() {
    let d = doc_com_traco();
    // Polilinha em L: 12 mm e 12 mm. O traço dobra a esquina: 10 + espaço 5 + 7 (2 na 1ª reta...).
    let mut pl = Polilinha::default();
    pl.acrescentar(0.0, 0.0, 0.0);
    pl.acrescentar(12.0, 0.0, 0.0);
    pl.acrescentar(12.0, 12.0, 0.0);
    let e = com_tipo(Entidade2D::nova(Forma2D::Polilinha(pl)), "TRACO");
    let x = montar_uma(&d, &e);
    let s = segmentos(&x);
    // 0-10 (traço), 10-15 (espaço: 2 na 1ª reta, 3 na 2ª), 15-24 (traço de 9 na 2ª, de y 3 a 12).
    assert_eq!(s.len(), 2, "{s:?}");
    perto(10.0, s[0].1.x, 1e-9);
    perto(12.0, s[1].0.x, 1e-9);
    perto(3.0, s[1].0.y, 1e-9);
    perto(12.0, s[1].1.y, 1e-9);

    // Círculo de raio 20 (perímetro 125,66): arcos em vez de retas.
    let c = com_tipo(
        Entidade2D::nova(Forma2D::Circulo(Circulo {
            centro: v3(0.0, 0.0),
            raio: 20.0,
        })),
        "TRACO",
    );
    let x = montar_uma(&d, &c);
    assert!(x.quantos(TipoPrimitiva::Arco) >= 8, "{}", x.quantidade());
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 0);
}

#[test]
fn ponto_do_tipo_de_linha_vira_segmento_de_comprimento_zero() {
    let d = doc_com_traco();
    let e = com_tipo(linha_em("0", POR_CAMADA, (30.0, 0.0)), "PONTO");
    let x = montar_uma(&d, &e);
    let s = segmentos(&x);
    // Pontos em 0, 10, 20 e 30.
    assert_eq!(s.len(), 4, "{s:?}");
    assert!(s.iter().all(|(a, b)| a == b));
}

#[test]
fn tipo_de_linha_com_tracos_demais_vira_continuo_com_aviso() {
    let mut d = Documento2D::novo();
    let mut tl = TipoLinha::novo("MINUSCULO");
    tl.elementos = vec![1e-6, -1e-6];
    d.tipos_linha.push(tl);
    let e = com_tipo(linha_em("0", POR_CAMADA, (1000.0, 0.0)), "MINUSCULO");
    let x = montar_uma(&d, &e);
    assert_eq!(x.quantidade(), 1, "contínuo");
    assert!(
        texto_dos_avisos(&x.avisos).contains("traços demais"),
        "{:?}",
        x.avisos
    );
}

#[test]
fn tipo_inexistente_ou_zerado_e_continuo() {
    let mut d = Documento2D::novo();
    let mut zero = TipoLinha::novo("ZERO");
    zero.elementos = vec![0.0, 0.0];
    d.tipos_linha.push(zero);
    for nome in ["NAO-EXISTE", "ZERO", "Continuous"] {
        let e = com_tipo(linha_em("0", POR_CAMADA, (100.0, 0.0)), nome);
        let x = montar_uma(&d, &e);
        assert_eq!(x.quantidade(), 1, "{nome}");
    }
}

// ---- A11: fonte que o programa não tem ----

#[test]
fn estilo_com_fonte_shx_usa_a_padrao_e_avisa() {
    let mut d = Documento2D::novo();
    let mut es = EstiloTexto::novo("ROMANS");
    es.fonte = "romans.shx".into();
    d.estilos_texto.push(es);
    let mut t = cad2d::documento::Texto {
        valor: "ABC".into(),
        altura: 2.5,
        estilo: "ROMANS".into(),
        ..cad2d::documento::Texto::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Texto(t.clone())));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Texto), 1, "o texto é desenhado");
    let avisos = texto_dos_avisos(&x.avisos);
    assert!(
        avisos.contains("romans.shx") && avisos.contains("ROMANS"),
        "{avisos}"
    );
    // Arial (ou o estilo Standard): sem aviso.
    t.estilo = "Standard".into();
    let mut d2 = Documento2D::novo();
    d2.modelo.push(Entidade2D::nova(Forma2D::Texto(t)));
    assert!(montar(&d2).avisos.is_empty());
}

// ---- Entrada ruim ----

#[test]
fn numero_nao_finito_nao_vira_primitiva() {
    let mut d = Documento2D::novo();
    let mut l = linha_em("0", POR_CAMADA, (1.0, 1.0));
    if let Forma2D::Linha(li) = &mut l.forma {
        li.fim.x = f64::NAN;
    }
    d.modelo.push(l);
    d.modelo.push(Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: v3(0.0, 0.0),
        raio: f64::INFINITY,
    })));
    d.modelo.push(linha_em("0", POR_CAMADA, (1.0, 1.0)));
    let x = montar(&d);
    assert_eq!(x.quantidade(), 1, "só a linha boa");
    assert!(!x.avisos.is_empty());
}

#[test]
fn teto_de_primitivas_corta_com_aviso() {
    let mut d = Documento2D::novo();
    for _ in 0..100 {
        d.modelo.push(linha_em("0", POR_CAMADA, (1.0, 1.0)));
    }
    let o = OpcoesExibicao {
        teto_de_primitivas: 10,
        ..OpcoesExibicao::default()
    };
    let x = Exibicao::montar(&d, &o);
    assert_eq!(x.quantidade(), 10);
    assert!(
        texto_dos_avisos(&x.avisos).contains("cortada"),
        "{:?}",
        x.avisos
    );
}

#[test]
fn blocos_em_cadeia_que_explodem_tem_teto_de_trabalho() {
    // 12 blocos, cada um insere o seguinte 20 vezes e o último é vazio: 20^12 visitas, nada vira
    // primitiva. O teto de trabalho segura.
    let mut d = Documento2D::novo();
    for k in 0..12 {
        let filhos: Vec<Entidade2D> = (0..20)
            .map(|_| insercao(&format!("N{}", k + 1), (0.0, 0.0), (1.0, 1.0), 0.0))
            .collect();
        d.blocos.push(bloco_com(&format!("N{k}"), filhos));
    }
    d.blocos.push(bloco_com("N12", Vec::new()));
    d.modelo.push(insercao("N0", (0.0, 0.0), (1.0, 1.0), 0.0));
    let o = OpcoesExibicao {
        teto_de_primitivas: 10_000,
        ..OpcoesExibicao::default()
    };
    let x = Exibicao::montar(&d, &o);
    assert!(
        x.avisos.iter().any(|a| a.contains("cortada")),
        "{:?}",
        x.avisos
    );
}

#[test]
fn nivel_maximo_de_blocos() {
    // 20 blocos aninhados: passa de 16 níveis, avisa.
    let mut d = Documento2D::novo();
    for k in 0..20 {
        let es = vec![
            linha_em("0", POR_CAMADA, (1.0, 0.0)),
            insercao(&format!("M{}", k + 1), (0.0, 0.0), (1.0, 1.0), 0.0),
        ];
        d.blocos.push(bloco_com(&format!("M{k}"), es));
    }
    d.blocos.push(bloco_com("M20", Vec::new()));
    d.modelo.push(insercao("M0", (0.0, 0.0), (1.0, 1.0), 0.0));
    let x = montar(&d);
    assert_eq!(x.quantidade(), 16, "16 níveis desenhados");
    assert!(texto_dos_avisos(&x.avisos).contains("16 níveis"));
}

#[test]
fn escala_diferente_em_x_e_y_vira_retas() {
    let mut d = Documento2D::novo();
    d.blocos.push(bloco_com(
        "B",
        vec![Entidade2D::nova(Forma2D::Circulo(Circulo {
            centro: v3(0.0, 0.0),
            raio: 10.0,
        }))],
    ));
    d.modelo.push(insercao("B", (0.0, 0.0), (2.0, 1.0), 0.0));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Arco), 0, "elipse não é arco");
    assert!(x.quantos(TipoPrimitiva::Segmento) >= 8);
    let _ = Propriedades::default();
}

// Caso A5 (desenho): a chamada vira uma reta por trecho e uma seta cheia na primeira ponta, de
// comprimento DIMASZ x DIMSCALE (2,5 e 1 sem estilo) e largura de 1/3 do comprimento. Sem seta,
// só as retas. Caminho curvo é desenhado em retas, com aviso.
#[test]
fn chamada_vira_retas_e_seta_cheia() {
    let chamada = |seta: bool, caminho: i32| {
        Entidade2D::nova(Forma2D::Chamada(Chamada {
            estilo: "Standard".into(),
            seta,
            caminho,
            vertices: vec![v3(0.0, 0.0), v3(10.0, 0.0), v3(10.0, 5.0)],
            ..Chamada::default()
        }))
    };
    let mut d = Documento2D::novo();
    d.modelo.push(chamada(true, 0));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 2);
    let pol = poligonos(&x);
    assert_eq!(pol.len(), 1, "uma seta");
    let t = pol[0].1;
    assert_eq!(t.len(), 3);
    assert!(
        perto_de(t[0], 0.0, 0.0),
        "a ponta da seta é a primeira ponta"
    );
    // A base da seta está a 2,5 da ponta, em cima da reta, com 2,5/3 de largura.
    assert!((t[1].x - 2.5).abs() < 1e-9 && (t[2].x - 2.5).abs() < 1e-9);
    assert!(((t[1].y - t[2].y).abs() - 2.5 / 3.0).abs() < 1e-9);
    assert!(x.avisos.is_empty(), "{:?}", x.avisos);

    let mut d = Documento2D::novo();
    d.modelo.push(chamada(false, 0));
    let x = montar(&d);
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 2);
    assert!(poligonos(&x).is_empty(), "sem seta");

    let mut d = Documento2D::novo();
    d.modelo.push(chamada(true, 1));
    let x = montar(&d);
    assert!(
        x.avisos.iter().any(|a| a.contains("caminho curvo")),
        "{:?}",
        x.avisos
    );
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 2);
}

// Revisão do PR 32, achado M2: a seta da chamada usava DIMASZ 2,5 quando o estilo não o define (o
// padrão do AutoCAD, como nas cotas, é 0,18: a seta saía 14 vezes maior) e ignorava o DIMLDRBLK.
#[test]
fn seta_da_chamada_usa_o_dimasz_padrao_e_o_dimldrblk() {
    let chamada = |estilo: &str| {
        Entidade2D::nova(Forma2D::Chamada(Chamada {
            estilo: estilo.into(),
            seta: true,
            vertices: vec![v3(0.0, 0.0), v3(10.0, 0.0)],
            ..Chamada::default()
        }))
    };
    // Comprimento da seta (a base está a esse tanto da ponta) com o estilo dado.
    let comprimento = |d: &Documento2D| {
        let x = montar(d);
        let pol = poligonos(&x);
        assert_eq!(pol.len(), 1, "uma seta: {:?}", x.avisos);
        (pol[0].1[1].x, x.avisos)
    };
    // Estilo que não existe: 0,18.
    let mut d = Documento2D::novo();
    d.modelo.push(chamada("NaoExiste"));
    assert!((comprimento(&d).0 - 0.18).abs() < 1e-12);
    // Estilo que existe mas não define o DIMASZ: 0,18 também.
    let mut d = Documento2D::novo();
    d.estilos_cota.push(EstiloCota::novo("Vazio"));
    d.modelo.push(chamada("Vazio"));
    assert!((comprimento(&d).0 - 0.18).abs() < 1e-12);
    // DIMASZ 4 e DIMSCALE 2: 8.
    let mut d = Documento2D::novo();
    let mut e = EstiloCota::novo("Grande");
    e.definir(41, "4");
    e.definir(40, "2");
    d.estilos_cota.push(e);
    d.modelo.push(chamada("Grande"));
    assert!((comprimento(&d).0 - 8.0).abs() < 1e-12);
    // O Standard do programa (mm) continua 2,5.
    let mut d = Documento2D::novo();
    d.modelo.push(chamada("Standard"));
    assert!((comprimento(&d).0 - 2.5).abs() < 1e-12);

    // DIMLDRBLK `_None`: sem seta. Seta cheia (vazio): a cheia. Outra: cheia, com aviso.
    let com_dimldrblk = |bloco: &str| {
        let mut d = Documento2D::novo();
        let mut e = EstiloCota::novo("L");
        e.definir(41, "1");
        e.definir(341, bloco);
        d.estilos_cota.push(e);
        d.modelo.push(chamada("L"));
        d
    };
    let x = montar(&com_dimldrblk("_None"));
    assert!(poligonos(&x).is_empty(), "sem seta");
    assert_eq!(x.quantos(TipoPrimitiva::Segmento), 1);
    let (c, avisos) = comprimento(&com_dimldrblk(""));
    assert!((c - 1.0).abs() < 1e-12 && avisos.is_empty(), "{avisos:?}");
    let (c, avisos) = comprimento(&com_dimldrblk("_Open"));
    assert!((c - 1.0).abs() < 1e-12);
    assert!(avisos.iter().any(|a| a.contains("DIMLDRBLK")), "{avisos:?}");
}
