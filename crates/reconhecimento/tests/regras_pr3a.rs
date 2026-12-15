//! Regras do reconhecimento corrigidas no PR 3a (achados I1 a I9, X5 e M1 a M13 da revisão do
//! PR 107). Cada teste falhava antes da correção do seu item e passa depois.

use modelo::{Arco, Camada, Documento2D, Entidade2D, Forma2D, Linha, Propriedades, Texto, Vetor3D};
use reconhecimento::{EstadoConferenciaPlanta, PerfilDeReconhecimento, reconhecer};

fn props(camada: &str) -> Propriedades {
    Propriedades {
        camada: camada.to_string(),
        ..Propriedades::default()
    }
}

fn linha(camada: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x1, y1, 0.0),
            fim: Vetor3D::novo(x2, y2, 0.0),
        }),
        props(camada),
    )
}

fn arco(camada: &str, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Arco(Arco {
            centro: Vetor3D::novo(cx, cy, 0.0),
            raio: r,
            angulo_inicio: a0,
            angulo_fim: a1,
        }),
        props(camada),
    )
}

fn texto(camada: &str, x: f64, y: f64, v: &str) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Texto(Texto {
            posicao: Vetor3D::novo(x, y, 0.0),
            altura: 150.0,
            valor: v.to_string(),
            ..Texto::default()
        }),
        props(camada),
    )
}

fn doc(unidade: i32) -> Documento2D {
    let mut d = Documento2D {
        unidade,
        ..Documento2D::default()
    };
    for n in ["ALVENARIA", "PORTAS", "TEXTO", "COTAS"] {
        d.camadas.push(Camada::nova(n));
    }
    d
}

/// Parede horizontal (faces em y±e/2) de x0 a x1 no eixo y.
fn parede_h(d: &mut Documento2D, x0: f64, x1: f64, y: f64, e: f64) {
    d.modelo
        .push(linha("ALVENARIA", x0, y + e / 2.0, x1, y + e / 2.0));
    d.modelo
        .push(linha("ALVENARIA", x0, y - e / 2.0, x1, y - e / 2.0));
}

/// Sala retangular fechada (eixos 0..w x 0..h), faces com cantos limpos.
fn sala(d: &mut Documento2D, w: f64, h: f64, e: f64) {
    let m = e / 2.0;
    d.modelo.push(linha("ALVENARIA", -m, -m, w + m, -m));
    d.modelo.push(linha("ALVENARIA", m, m, w - m, m));
    d.modelo.push(linha("ALVENARIA", -m, h + m, w + m, h + m));
    d.modelo.push(linha("ALVENARIA", m, h - m, w - m, h - m));
    d.modelo.push(linha("ALVENARIA", -m, -m, -m, h + m));
    d.modelo.push(linha("ALVENARIA", m, m, m, h - m));
    d.modelo.push(linha("ALVENARIA", w + m, -m, w + m, h + m));
    d.modelo.push(linha("ALVENARIA", w - m, m, w - m, h - m));
}

/// I1: porta com dobradiça no começo do vão (x = 1000, perto do início da parede Centro de
/// 0 a 3000, referência +n = +y). Pela convenção do modelo (`docs/cad2d-rastreio.md`, D7), a
/// dobradiça no começo do eixo é `Direita`, e a planta gerada tem de pôr o arco em x = 1000.
#[test]
fn i1_dobradica_no_comeco_do_vao_e_desenhada_no_mesmo_lugar() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo.push(linha("PORTAS", 1000.0, 75.0, 1000.0, 875.0));
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));

    let mut conf = EstadoConferenciaPlanta::novo(d, PerfilDeReconhecimento::padrao(), "T");
    assert_eq!(conf.proposta.aberturas.len(), 1);
    let s = conf.proposta.aberturas[0].sentido.expect("sentido");
    assert_eq!(s.dobradica, modelo::LadoPorta::Direita);
    assert!(s.abre_para_referencia);

    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    let v = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Ambiente(res.ambiente),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let arcos: Vec<_> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Arco(a) if (a.raio - 800.0).abs() < 1.0 => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(arcos.len(), 1, "um arco de porta na planta");
    assert!(
        (arcos[0].centro.x - 1000.0).abs() < 1.0,
        "dobradiça no mesmo lugar do DWG"
    );
    assert!((arcos[0].centro.y - 75.0).abs() < 1.0);
}

/// I2: o texto de nível de piso de UM cômodo ("N= -0,05") não baixa o Nível inteiro. O Nível
/// fica com cota 0 e pé-direito do perfil (COM-05), marcados como do perfil ("A DEFINIR"). O
/// nível de piso do cômodo fica na proposta, com um aviso, e não vai para o Nível.
#[test]
fn i2_nivel_do_comodo_nao_vira_elevacao_do_nivel() {
    use modelo::{ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_PE_DIREITO};
    use reconhecimento::{CodigoAviso, OrigemValor};

    let mut d = doc(4);
    sala(&mut d, 5000.0, 4000.0, 150.0);
    d.modelo.push(texto("TEXTO", 2500.0, 2000.0, "BANHO"));
    d.modelo.push(texto("TEXTO", 2500.0, 1500.0, "N= -0,05"));
    let perfil = PerfilDeReconhecimento::padrao();
    let mut conf = EstadoConferenciaPlanta::novo(d, perfil.clone(), "T");

    let nivel = &conf.proposta.niveis[0];
    assert_eq!(nivel.cota, 0.0);
    assert_eq!(
        nivel.origem_dos_valores.get("cota"),
        Some(&OrigemValor::Perfil)
    );
    assert_eq!(nivel.pe_direito, perfil.pe_direito_mm);
    assert_eq!(
        nivel.origem_dos_valores.get("pe_direito"),
        Some(&OrigemValor::Perfil)
    );
    // O nível de piso do cômodo continua no cômodo da proposta...
    assert_eq!(conf.proposta.comodos[0].nivel_piso, Some(-50.0));
    // ...e fica como pendência na proposta, sem virar o Nível.
    assert!(
        conf.proposta
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::NivelDePisoNaoPromovido)
    );

    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    let n = p.niveis().obter(res.nivel).expect("nivel");
    assert_eq!(n.elevacao, 0.0);
    assert!(p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA));
    assert!(p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
    assert!(res.campos_a_definir.iter().any(|c| c.campo == "cota"));
}

/// I5: o toco B (1500 a 1800) no meio do intervalo entre A (0 a 1000) e C (4000 a 6000) impede
/// o vão A–C. Só as pontas vizinhas viram vão (A–B e B–C), e nenhuma abertura se sobrepõe a
/// outra na parede.
#[test]
fn i5_vao_que_passa_por_cima_de_parede_nao_vira_abertura() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1500.0, 1800.0, 0.0, 150.0);
    parede_h(&mut d, 4000.0, 6000.0, 0.0, 150.0);
    let perfil = PerfilDeReconhecimento::padrao();
    let prop = reconhecer(&d, &perfil);
    let mut vaos: Vec<(usize, f64, f64)> = prop
        .aberturas
        .iter()
        .map(|a| (a.parede, a.posicao, a.largura))
        .collect();
    vaos.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(vaos.len(), 2, "A–B e B–C, e não A–C: {vaos:?}");
    assert!((vaos[0].1 - 1000.0).abs() < 1.0 && (vaos[0].2 - 500.0).abs() < 1.0);
    assert!((vaos[1].1 - 1800.0).abs() < 1.0 && (vaos[1].2 - 2200.0).abs() < 1.0);

    let mut conf = EstadoConferenciaPlanta::novo(d, perfil, "T");
    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    conf.aplicar_no_projeto(&mut p).expect("aplicar");
    let abs: Vec<(f64, f64)> = p
        .aberturas()
        .iter()
        .map(|(_, a)| (a.posicao, a.largura))
        .collect();
    let sobrepostas = (0..abs.len())
        .flat_map(|i| ((i + 1)..abs.len()).map(move |j| (i, j)))
        .filter(|&(i, j)| abs[i].0 < abs[j].0 + abs[j].1 && abs[j].0 < abs[i].0 + abs[i].1)
        .count();
    assert_eq!(sobrepostas, 0);
}

/// I5 (aplicação): abertura que não cabe na parede, com peitoril + altura acima da altura da
/// parede, ou sobreposta a outra já aceita, não entra no projeto. Ela fica de fora e aparece no
/// resumo como recusada (vira dúvida).
#[test]
fn i5_abertura_que_nao_cabe_ou_se_sobrepoe_nao_entra() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo.push(linha("PORTAS", 1000.0, 75.0, 1000.0, 875.0));
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));
    let perfil = PerfilDeReconhecimento::padrao();

    // Não cabe: começa em 2500 e tem 800 de largura numa parede de 3000.
    let mut conf = EstadoConferenciaPlanta::novo(d.clone(), perfil.clone(), "T");
    conf.proposta.aberturas[0].posicao = 2500.0;
    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    assert_eq!(p.aberturas().len(), 0, "abertura que não cabe não entra");
    assert_eq!(res.aberturas_recusadas, vec![0]);

    // Peitoril + altura acima da parede (2800 do perfil).
    let mut conf = EstadoConferenciaPlanta::novo(d.clone(), perfil.clone(), "T");
    conf.proposta.aberturas[0].altura = 2500.0;
    conf.proposta.aberturas[0].peitoril = 500.0;
    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    assert_eq!(
        p.aberturas().len(),
        0,
        "peitoril + altura acima da parede não entra"
    );
    assert_eq!(res.aberturas_recusadas, vec![0]);

    // Sobreposta: a segunda abertura (1500 a 2300) cruza a primeira (1000 a 1800).
    let mut conf = EstadoConferenciaPlanta::novo(d, perfil, "T");
    let mut segunda = conf.proposta.aberturas[0].clone();
    segunda.posicao = 1500.0;
    conf.proposta.aberturas.push(segunda);
    conf.estado_aberturas
        .push(reconhecimento::EstadoItem::Aceito);
    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    assert_eq!(p.aberturas().len(), 1, "só a primeira entra");
    assert_eq!(res.aberturas_recusadas, vec![1]);
}

/// I6: ABE-06 exige o padrão da esquadria (prefixo J, P, PT ou JAN seguido de número) ou atributo
/// de bloco. Texto de medida de cômodo ("3,00x4,00") não vira altura da porta. Com a largura
/// escrita fora de 20 mm, nem a altura nem o peitoril daquele texto são usados.
#[test]
fn i6_texto_de_medida_exige_padrao_e_tolerancia_de_20mm() {
    use modelo::{LadoPorta, TipoAbertura};
    use reconhecimento::{CodigoDeMotivo, OrigemValor};

    let perfil = PerfilDeReconhecimento::padrao();
    let base = |texto: &str| {
        let mut d = doc(4);
        parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
        parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
        d.modelo
            .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));
        d.modelo.push(texto_em("TEXTO", 1400.0, 1200.0, texto));
        reconhecer(&d, &perfil)
    };

    // Medida de cômodo, sem prefixo: ignorada, a altura fica como padrão do escritório.
    let a = &base("3,00x4,00").aberturas[0];
    assert_eq!(a.altura, perfil.altura_porta_mm);
    assert_eq!(
        a.origem_dos_valores.get("altura"),
        Some(&OrigemValor::Perfil)
    );

    // Com o padrão da esquadria e a largura de acordo: altura do texto (m, pois 2,10 < 10).
    let a = &base("J1 0,80x2,10").aberturas[0];
    assert_eq!(a.tipo, TipoAbertura::Porta);
    assert_eq!(a.altura, 2100.0);
    assert_eq!(
        a.origem_dos_valores.get("altura"),
        Some(&OrigemValor::TextoDoDwg)
    );
    assert!(a.motivos.is_empty());
    assert_eq!(a.sentido.map(|s| s.dobradica), Some(LadoPorta::Direita));

    // Largura escrita 0,90 contra 800 medidos (100 mm de diferença): motivo, e a altura do texto
    // (2,50) não entra.
    let a = &base("J1 0,90x2,50").aberturas[0];
    assert!(a.motivos.contains(&CodigoDeMotivo::LarguraEscritaDiferente));
    assert_eq!(a.altura, perfil.altura_porta_mm);
    assert_eq!(
        a.origem_dos_valores.get("altura"),
        Some(&OrigemValor::Perfil)
    );

    // Diferença de 15 mm está dentro da tolerância de 20 mm. Altura 2,20 (e não o padrão de 2,10),
    // para que a origem TextoDoDwg prove que o texto foi usado.
    let a = &base("J1 0,815x2,20").aberturas[0];
    assert!(!a.motivos.contains(&CodigoDeMotivo::LarguraEscritaDiferente));
    assert_eq!(a.altura, 2200.0);
    assert_eq!(
        a.origem_dos_valores.get("altura"),
        Some(&OrigemValor::TextoDoDwg)
    );
}

fn texto_em(camada: &str, x: f64, y: f64, v: &str) -> modelo::Entidade2D {
    modelo::Entidade2D::com_propriedades(
        modelo::Forma2D::Texto(modelo::Texto {
            posicao: modelo::Vetor3D::novo(x, y, 0.0),
            altura: 150.0,
            valor: v.to_string(),
            ..modelo::Texto::default()
        }),
        modelo::Propriedades {
            camada: camada.to_string(),
            ..modelo::Propriedades::default()
        },
    )
}

fn cota_em(x1: f64, y1: f64, x2: f64, y2: f64, medida: f64, rotacao: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Cota(modelo::Cota {
            tipo: modelo::TipoCota::Linear,
            ponto13: Vetor3D::novo(x1, y1, 0.0),
            ponto14: Vetor3D::novo(x2, y2, 0.0),
            medida,
            rotacao,
            ..modelo::Cota::default()
        }),
        props("COTAS"),
    )
}

/// I7: cota sem nenhum item perto (nem extremos nem faces) não conta como "bateu": conta como
/// "sem item".
#[test]
fn i7_cota_sem_item_nao_conta_como_bateu() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(cota_em(100_000.0, 0.0, 103_000.0, 0.0, 3000.0, 0.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.conferidas, 1);
    assert_eq!(prop.resumo_cotas.bateram, 0);
    assert_eq!(prop.resumo_cotas.sem_item, 1);
}

/// I7: a cota é medida na sua direção. Parede de 300 mm de (0,0) a (5000,0), cota horizontal
/// (rotação 0) de 5000 ligando a face de cima a face de baixo (pontas em y = +150 e -150). A
/// distância euclidiana (5002,25) tiraria a diferença da cota; a medida na direção dela é 5000.
#[test]
fn i7_cota_medida_na_direcao_da_cota() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 5000.0, 0.0, 300.0);
    d.modelo
        .push(cota_em(0.0, 150.0, 5000.0, -150.0, 5000.0, 0.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.bateram, 1, "{:?}", prop.resumo_cotas);
    assert_eq!(prop.resumo_cotas.divergentes, 0);
    // A parede fica de fora de Duvida por cota (a espessura de 300 mm é outra regra).
    assert!(prop.paredes.iter().all(|p| {
        !p.motivos
            .contains(&reconhecimento::CodigoDeMotivo::CotaDoDwgDiferente)
    }));
}

/// I7: cota nas faces da parede (não nos eixos) que diverge do modelo: a parede vira Duvida com
/// o motivo CotaDoDwgDiferente.
#[test]
fn i7_cota_nas_faces_divergente_marca_a_parede() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 3000.0, 0.0, 150.0);
    // Pontas nas faces (y = -75), medida escrita 3050 contra 3000 do modelo.
    d.modelo
        .push(cota_em(0.0, -75.0, 3000.0, -75.0, 3050.0, 0.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.divergentes, 1, "{:?}", prop.resumo_cotas);
    assert!(prop.paredes.iter().any(|p| {
        p.certeza == reconhecimento::Certeza::Duvida
            && p.motivos
                .contains(&reconhecimento::CodigoDeMotivo::CotaDoDwgDiferente)
    }));
}

/// R7: pontas de cota no meio de uma face da parede (não nos cantos) contam como "bateu" quando a
/// medida bate. Antes só casavam os extremos da parede, e quase toda cota virava "sem item".
#[test]
fn r7_cota_com_pontas_no_meio_da_face_bate() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 3000.0, 0.0, 150.0);
    // Pontas na face de baixo (y = -75), no meio da parede; medida escrita 2000 = 2000 do modelo.
    d.modelo
        .push(cota_em(1000.0, -75.0, 3000.0, -75.0, 2000.0, 0.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.bateram, 1, "{:?}", prop.resumo_cotas);
    assert_eq!(prop.resumo_cotas.sem_item, 0);
    assert_eq!(prop.resumo_cotas.divergentes, 0);
}

/// R7: a cota liga duas paredes (uma ponta na face da horizontal, outra na face da vertical). A
/// medida é a da cota entre as duas faces: 1925 (de x = 1000 a x = 2925). Medida escrita 1900 diverge
/// e marca as duas paredes como dúvida.
#[test]
fn r7_cota_entre_duas_paredes_compara_as_faces_e_marca_as_duas() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 3000.0, 0.0, 150.0);
    // A vertical começa em y = 300: a ponta (2925, 500) fica só nela, não na horizontal.
    parede_v(&mut d, 3000.0, 300.0, 1500.0, 150.0);
    d.modelo
        .push(cota_em(1000.0, -75.0, 2925.0, 500.0, 1900.0, 0.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.divergentes, 1, "{:?}", prop.resumo_cotas);
    assert_eq!(prop.resumo_cotas.sem_item, 0);
    let marcadas = prop
        .paredes
        .iter()
        .filter(|p| {
            p.motivos
                .contains(&reconhecimento::CodigoDeMotivo::CotaDoDwgDiferente)
        })
        .count();
    assert_eq!(marcadas, 2);
}

/// I8: desenho em cm sem INSUNITS, com as cotas escritas em cm (o costume): a razão é 1 e a
/// unidade não se decide pelas cotas. A aplicação assume mm, mas com o aviso UNIDADE_INCERTA, e
/// todos os itens ficam como dúvida (não há parede falsa de 15 mm "certa").
#[test]
fn i8_cm_com_cotas_em_cm_avisa_unidade_incerta() {
    use reconhecimento::CodigoAviso;
    let mut d = doc(0);
    sala(&mut d, 500.0, 400.0, 15.0);
    d.modelo
        .push(cota_txt(0.0, -60.0, 500.0, -60.0, 500.0, 0.0, "500"));
    d.modelo
        .push(cota_txt(-60.0, 0.0, -60.0, 400.0, 400.0, 90.0, "400"));
    d.modelo
        .push(cota_txt(0.0, 460.0, 250.0, 460.0, 250.0, 0.0, "250"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::UnidadeIncerta)
    );
    assert_eq!(prop.unidade_usada, 1.0);
    assert!(
        prop.paredes
            .iter()
            .all(|w| w.certeza == reconhecimento::Certeza::Duvida)
    );
}

/// I8: desenho em cm com cotas escritas em mm (a razão é 10): a unidade é cm, sem aviso, e as
/// paredes de 15 cm saem com 150 mm.
#[test]
fn i8_cm_com_cotas_em_mm_decide_cm_sem_aviso() {
    use reconhecimento::CodigoAviso;
    let mut d = doc(0);
    sala(&mut d, 500.0, 400.0, 15.0);
    d.modelo
        .push(cota_txt(0.0, -60.0, 500.0, -60.0, 5000.0, 0.0, "5000"));
    d.modelo
        .push(cota_txt(-60.0, 0.0, -60.0, 400.0, 4000.0, 90.0, "4000"));
    d.modelo
        .push(cota_txt(0.0, 460.0, 250.0, 460.0, 2500.0, 0.0, "2500"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.unidade_usada, 10.0);
    assert!(
        !prop
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::UnidadeIncerta)
    );
    assert!(
        prop.paredes
            .iter()
            .all(|w| (w.espessura - 150.0).abs() < 1.0),
        "{:?}",
        prop.paredes.iter().map(|w| w.espessura).collect::<Vec<_>>()
    );
}

/// I8: sem INSUNITS e sem texto numérico nas cotas, a votação não decide. O palpite é a estimativa
/// anterior (a medida que a cota mostra bate com a distância, e 500 de 500 com tamanho menor que
/// 600 é cm), então a unidade é cm, com o aviso UNIDADE_INCERTA e os itens como dúvida.
#[test]
fn i8_sem_votos_palpite_pela_estimativa_anterior_com_aviso() {
    use reconhecimento::CodigoAviso;
    let mut d = doc(0);
    sala(&mut d, 500.0, 400.0, 15.0);
    d.modelo.push(cota_em(0.0, -60.0, 500.0, -60.0, 500.0, 0.0));
    d.modelo
        .push(cota_em(-60.0, 0.0, -60.0, 400.0, 400.0, 90.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.unidade_usada, 10.0);
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::UnidadeIncerta)
    );
    assert!(
        prop.paredes
            .iter()
            .all(|w| w.certeza == reconhecimento::Certeza::Duvida)
    );
    assert!(
        prop.paredes
            .iter()
            .all(|w| (w.espessura - 150.0).abs() < 1.0)
    );
}

/// I8: com 60% ou mais dos votos de acordo (2 de 3 cotas com texto em cm, 67%), a votação vale:
/// a unidade é cm, sem aviso, mesmo que a terceira cota discorde.
#[test]
fn i8_votacao_com_60_por_cento_vale_sem_aviso() {
    use reconhecimento::CodigoAviso;
    let mut d = doc(0);
    sala(&mut d, 500.0, 400.0, 15.0);
    d.modelo
        .push(cota_txt(0.0, -60.0, 500.0, -60.0, 5000.0, 0.0, "5000"));
    d.modelo
        .push(cota_txt(-60.0, 0.0, -60.0, 400.0, 4000.0, 90.0, "4000"));
    d.modelo
        .push(cota_txt(0.0, 460.0, 500.0, 460.0, 123.0, 0.0, "123"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.unidade_usada, 10.0);
    assert!(
        !prop
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::UnidadeIncerta)
    );
}

/// R4: desenho em metros sem INSUNITS, com as cotas sobrescritas em metros ("5,00"): a razão é 1 e
/// mm, cm e m leem igual, então a votação é ambígua. O palpite vem da estimativa anterior (texto
/// menor que 50 é metros), com UNIDADE_INCERTA, e as paredes não podem sumir.
#[test]
fn r4_metros_com_texto_em_metros_nao_perde_as_paredes() {
    use reconhecimento::CodigoAviso;
    let mut d = doc(0);
    sala(&mut d, 5.0, 4.0, 0.15);
    d.modelo
        .push(cota_txt(0.0, -0.3, 5.0, -0.3, 5.0, 0.0, "5,00"));
    d.modelo
        .push(cota_txt(-0.3, 0.0, -0.3, 4.0, 4.0, 90.0, "4,00"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::UnidadeIncerta)
    );
    assert_eq!(prop.unidade_usada, 1000.0);
    assert_eq!(prop.paredes.len(), 4, "{:?}", prop.paredes.len());
}

fn cota_txt(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    medida: f64,
    rotacao: f64,
    texto: &str,
) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Cota(modelo::Cota {
            tipo: modelo::TipoCota::Linear,
            ponto13: Vetor3D::novo(x1, y1, 0.0),
            ponto14: Vetor3D::novo(x2, y2, 0.0),
            medida,
            rotacao,
            texto: texto.to_string(),
            ..modelo::Cota::default()
        }),
        props("COTAS"),
    )
}

/// Escada reta de 16 degraus (15 linhas de 1200 mm, espaçadas de 280 mm) com pista e texto SOBE,
/// deslocada de (ox, oy).
fn escada_reta_em(d: &mut Documento2D, ox: f64, oy: f64) {
    for k in 0..15 {
        let x = ox + (k as f64) * 280.0;
        d.modelo
            .push(linha("ESCADA", x, oy + 500.0, x, oy + 1700.0));
    }
    d.modelo
        .push(linha("ESCADA", ox, oy + 1100.0, ox + 3920.0, oy + 1100.0));
    d.modelo
        .push(texto("ESCADA", ox + 1500.0, oy + 1100.0, "SOBE"));
}

/// I9: o patamar de escada em L não é 800 inventado: vem do perfil, marcado como do perfil.
#[test]
fn i9_patamar_da_escada_em_l_vem_do_perfil_marcado() {
    use modelo::CaminhoDaEscada;
    use reconhecimento::OrigemValor;
    let mut d = doc(4);
    d.camadas.push(Camada::nova("ESCADA"));
    for k in 0..6 {
        let x = 1000.0 + (k as f64) * 280.0;
        d.modelo.push(linha("ESCADA", x, 1000.0, x, 2000.0));
    }
    d.modelo.push(texto("ESCADA", 1700.0, 1500.0, "SOBE"));
    for k in 0..6 {
        let y = 2000.0 + (k as f64) * 280.0;
        d.modelo.push(linha("ESCADA", 2400.0, y, 3400.0, y));
    }
    d.modelo
        .push(linha("ESCADA", 2900.0, 2000.0, 2900.0, 3400.0));
    for patamar in [800.0, 1100.0] {
        let mut perfil = PerfilDeReconhecimento::padrao();
        perfil.patamar_escada_mm = patamar;
        let prop = reconhecer(&d, &perfil);
        assert_eq!(prop.escadas.len(), 1);
        let esc = &prop.escadas[0];
        let CaminhoDaEscada::EmL { patamar: p, .. } = esc.caminho else {
            panic!("escada em L esperada");
        };
        assert_eq!(p, patamar);
        assert_eq!(
            esc.origem_dos_valores.get("patamar"),
            Some(&OrigemValor::Perfil)
        );
    }
}

/// I9: pavimento nunca sai "Certo" sem confirmação, e o Térreo não ganha elevação 0 sem texto.
#[test]
fn i9_pavimento_sem_confirmacao_nao_sai_certo() {
    use reconhecimento::{Certeza, CodigoDeMotivo};
    let mut d = doc(4);
    d.camadas.push(Camada::nova("ARQ-PAREDE"));
    d.camadas.push(Camada::nova("TEXTO"));
    caixa_casa(&mut d, 0.0, 0.0, 6000.0, 5000.0);
    d.modelo
        .push(texto("TEXTO", 3000.0, -800.0, "PLANTA PAVIMENTO TERREO"));
    caixa_casa(&mut d, 14000.0, 0.0, 6000.0, 5000.0);
    d.modelo
        .push(texto("TEXTO", 17000.0, -800.0, "PLANTA PAVIMENTO SUPERIOR"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.pavimentos.len(), 2);
    for p in &prop.pavimentos {
        assert_eq!(p.certeza, Certeza::Duvida, "{}", p.nome);
        assert!(p.motivos.contains(&CodigoDeMotivo::PavimentoAConfirmar));
        assert_eq!(p.elevacao, None, "{}", p.nome);
    }
}

/// I9: escada no pavimento de cima: a saída é esse pavimento (não o índice 0), e sem nível acima
/// a chegada fica vazia, com o motivo de nível de chegada desconhecido.
#[test]
fn i9_niveis_da_escada_vem_da_ilha_em_que_esta() {
    use reconhecimento::CodigoDeMotivo;
    let mut d = doc(4);
    d.camadas.push(Camada::nova("ARQ-PAREDE"));
    d.camadas.push(Camada::nova("TEXTO"));
    d.camadas.push(Camada::nova("ESCADA"));
    caixa_casa(&mut d, 0.0, 0.0, 6000.0, 5000.0);
    d.modelo
        .push(texto("TEXTO", 3000.0, -800.0, "PLANTA PAVIMENTO TERREO"));
    caixa_casa(&mut d, 14000.0, 0.0, 6000.0, 5000.0);
    d.modelo
        .push(texto("TEXTO", 17000.0, -800.0, "PLANTA PAVIMENTO SUPERIOR"));
    escada_reta_em(&mut d, 15000.0, 1000.0);
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.escadas.len(), 1);
    let esc = &prop.escadas[0];
    assert_eq!(esc.nivel_saida, 1, "saída no pavimento superior");
    assert_eq!(esc.nivel_chegada, None);
    assert!(
        esc.motivos
            .contains(&CodigoDeMotivo::NivelDeChegadaDesconhecido)
    );
}

/// Caixa de paredes duplas (faces de 150 mm) de (ox, oy) com largura e profundidade dadas.
fn caixa_casa(d: &mut Documento2D, ox: f64, oy: f64, larg: f64, prof: f64) {
    let e = 150.0;
    parede_h(d, ox, ox + larg, oy, e);
    parede_h(d, ox, ox + larg, oy + prof, e);
    for x in [ox, ox + larg] {
        d.modelo
            .push(linha("ARQ-PAREDE", x - e / 2.0, oy, x - e / 2.0, oy + prof));
        d.modelo
            .push(linha("ARQ-PAREDE", x + e / 2.0, oy, x + e / 2.0, oy + prof));
    }
}

/// M1: a grade espacial não corta em 129 células. Face de 200 m com a contraface a 140 m do
/// começo acha a parede; o mesmo desenho perto da origem também.
#[test]
fn m1_grade_nao_perde_parede_alem_de_129_metros() {
    let mut d = doc(4);
    d.modelo
        .push(linha("ALVENARIA", 0.0, 75.0, 200_000.0, 75.0));
    d.modelo
        .push(linha("ALVENARIA", 140_000.0, -75.0, 150_000.0, -75.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.paredes.len(), 1);
    assert!((prop.paredes[0].inicio.x - 140_000.0).abs() < 1.0);
}

/// M2: paredes colineares de espessuras diferentes (140 e 150 mm) não se fundem numa de 145 mm
/// (média ponderada que inventa espessura e anda a face 5 mm). Ficam separadas, cada uma com a
/// sua medida.
#[test]
fn m2_colineares_de_espessuras_diferentes_nao_viram_media() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 140.0);
    parede_h(&mut d, 1000.0, 2000.0, 0.0, 150.0);
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    let mut esps: Vec<f64> = prop.paredes.iter().map(|p| p.espessura).collect();
    esps.sort_by(f64::total_cmp);
    assert_eq!(esps.len(), 2, "{esps:?}");
    assert!(
        (esps[0] - 140.0).abs() < 1e-6 && (esps[1] - 150.0).abs() < 1e-6,
        "{esps:?}"
    );
}

/// R1: a dobradiça fica recuada do canto da face (o centro do arco a 55,9 mm, como nos DWG reais:
/// vão 780, folha 741, centro 39 mm ao longo da parede e 40 mm para dentro). Antes era Vão.
#[test]
fn r1_porta_com_dobradica_recuada_nas_faces_e_porta() {
    use modelo::TipoAbertura;
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1780.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(arco("PORTAS", 1039.0, 35.0, 741.0, 0.0, 90.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.aberturas.len(), 1);
    assert_eq!(prop.aberturas[0].tipo, TipoAbertura::Porta);
    assert!(prop.aberturas[0].sentido.is_some());
}

/// R1: a tolerância é finita. Centro a 400 mm do canto da face (acima de espessura + 180) não é
/// dobradiça desta porta.
#[test]
fn r1_centro_do_arco_a_400_mm_do_canto_nao_e_porta() {
    use modelo::TipoAbertura;
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    // Centro a 400 mm da ponta do vão (x = 1000), na face.
    d.modelo
        .push(arco("PORTAS", 1400.0, 75.0, 800.0, 0.0, 90.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.aberturas.len(), 1);
    assert_ne!(prop.aberturas[0].tipo, TipoAbertura::Porta);
}

/// M3: entre os arcos candidatos a porta, valem os mais perto da ponta do vão (não os da ordem do
/// desenho). Aqui o mais perto abre para a referência; os de ordem anterior abrem para o outro
/// lado. A porta de duas folhas usa os dois mais perto e guarda o sentido da folha maior.
#[test]
fn m3_fica_com_os_arcos_mais_perto_da_ponta() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    // Primeiro na ordem do desenho, a 25 mm da ponta, abre para -y.
    d.modelo
        .push(arco("PORTAS", 1025.0, -75.0, 800.0, 270.0, 360.0));
    // O mais perto (centro na ponta, 0 mm), abre para +y, a referência.
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));
    // Terceiro, a 28 mm, sem a mesma direção.
    d.modelo
        .push(arco("PORTAS", 1028.0, 75.0, 800.0, 180.0, 270.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    let s = prop.aberturas[0].sentido.expect("sentido");
    assert!(s.abre_para_referencia);
}

/// M3: porta de duas folhas tem sentido (o da folha maior), e não fica sem sentido.
#[test]
fn m3_duas_folhas_guardam_o_sentido_da_folha_maior() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 500.0, 0.0, 90.0));
    d.modelo
        .push(arco("PORTAS", 1800.0, 75.0, 500.0, 90.0, 180.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.aberturas.len(), 1);
    assert!(prop.aberturas[0].sentido.is_some());
}

/// M4 revisto (desvio deliberado do PAR-01, ver o commit): com camada Parede no desenho, linhas
/// de camada Desconhecida não são candidatas. Nem um par de faces na mesma camada Desconhecida,
/// nem um par misto (uma face em Parede, outra em Desconhecida) viram parede.
#[test]
fn m4_com_camada_parede_desconhecida_nao_vira_parede() {
    let mut d = doc(4);
    // Parede em camada Parede, em y = 0.
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    // Par na mesma camada Desconhecida, em y = 3000.
    d.modelo
        .push(linha("SOLTA", 5000.0, 3075.0, 6000.0, 3075.0));
    d.modelo
        .push(linha("SOLTA", 5000.0, 2925.0, 6000.0, 2925.0));
    // Par misto em y = 6000: uma face em ALVENARIA, outra em SOLTA.
    d.modelo
        .push(linha("ALVENARIA", 5000.0, 6075.0, 6000.0, 6075.0));
    d.modelo
        .push(linha("SOLTA", 5000.0, 5925.0, 6000.0, 5925.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(
        prop.paredes
            .iter()
            .all(|p| p.inicio.y.abs() < 1.0 && p.fim.y.abs() < 1.0),
        "só a parede da camada Parede (y = 0) é reconhecida"
    );
    assert_eq!(prop.paredes.len(), 1);
}

/// M4 revisto: sem nenhuma camada Parede no desenho (caso em que o PAR-01 com Desconhecida
/// vale), o par de faces na mesma camada Desconhecida vira parede (Duvida), e o par de camadas
/// Desconhecida diferentes não pareia.
#[test]
fn m4_sem_camada_parede_so_par_da_mesma_camada_desconhecida() {
    let mut d = doc(4);
    // Par na mesma camada Desconhecida, em y = 3000.
    d.modelo
        .push(linha("SOLTA", 5000.0, 3075.0, 6000.0, 3075.0));
    d.modelo
        .push(linha("SOLTA", 5000.0, 2925.0, 6000.0, 2925.0));
    // Par de camadas Desconhecidas diferentes, em y = 6000.
    d.modelo
        .push(linha("SOLTA", 5000.0, 6075.0, 6000.0, 6075.0));
    d.modelo
        .push(linha("OUTRA", 5000.0, 5925.0, 6000.0, 5925.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(
        prop.paredes.len(),
        1,
        "só o par da mesma camada vira parede"
    );
    assert!((prop.paredes[0].inicio.y - 3000.0).abs() < 1.0);
    assert_eq!(prop.paredes[0].certeza, reconhecimento::Certeza::Duvida);
}

/// Par de arcos concêntricos (raios 1000 e 1200 mm, centro (0,0)) na camada dada.
fn arcos_concentricos(d: &mut Documento2D, camada: &str, cx: f64) {
    d.modelo.push(arco(camada, cx, 0.0, 1000.0, 0.0, 90.0));
    d.modelo.push(arco(camada, cx, 0.0, 1200.0, 0.0, 90.0));
}

/// M5 (PAR-08): a parede curva é só dos arcos em camada Parede. Arcos concêntricos em camada
/// Desconhecida não geram o aviso de parede curva.
#[test]
fn m5_parede_curva_so_em_camada_parede() {
    use reconhecimento::CodigoAviso;
    let tem_aviso = |prop: &reconhecimento::Proposta| {
        prop.avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::ParedeCurvaNaoSuportada)
    };
    let mut d = doc(4);
    arcos_concentricos(&mut d, "SOLTA", 0.0);
    assert!(!tem_aviso(&reconhecer(
        &d,
        &PerfilDeReconhecimento::padrao()
    )));

    let mut d = doc(4);
    arcos_concentricos(&mut d, "ALVENARIA", 0.0);
    assert!(tem_aviso(&reconhecer(
        &d,
        &PerfilDeReconhecimento::padrao()
    )));
}

/// Parede vertical (faces em x±e/2) de y0 a y1 no eixo x.
fn parede_v(d: &mut Documento2D, x: f64, y0: f64, y1: f64, e: f64) {
    d.modelo
        .push(linha("ALVENARIA", x + e / 2.0, y0, x + e / 2.0, y1));
    d.modelo
        .push(linha("ALVENARIA", x - e / 2.0, y0, x - e / 2.0, y1));
}

/// M6 (guarda de desempenho e de resultado): uma grade de 5 por 5 cômodos vira 25 cômodos, cada
/// um com a área do vão entre as faces. Os passos quadráticos viraram grade e mapa de vértices, e
/// o resultado tem de ficar igual.
#[test]
fn m6_grade_de_comodos_da_25_comodos_com_a_area_certa() {
    let mut d = doc(4);
    let e = 150.0;
    for k in 0..=5 {
        let v = k as f64 * 2000.0;
        parede_h(&mut d, 0.0, 10_000.0, v, e);
        parede_v(&mut d, v, 0.0, 10_000.0, e);
    }
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.comodos.len(), 25);
    for c in &prop.comodos {
        assert!((c.area_m2 - 1.85 * 1.85).abs() < 0.01, "área {}", c.area_m2);
    }
}

/// M7: dois colineares com 0,049° e 0,051° (lados opostos da fronteira de balde de 0,1°) têm de
/// fundir num só segmento, como fundiriam se caíssem no mesmo balde.
#[test]
fn m7_colineares_em_baldes_vizinhos_se_fundem() {
    let mut d = doc(4);
    let b = 3000.0_f64 * 0.051_f64.to_radians().tan();
    d.modelo.push(linha("ALVENARIA", 0.0, 0.0, 3000.0, 0.0));
    d.modelo.push(linha("ALVENARIA", 2000.0, 0.0, 5000.0, b));
    let prep = reconhecimento::preparo::preparar_documento(&d, &PerfilDeReconhecimento::padrao());
    let comprimentos: Vec<f64> = prep.segmentos.iter().map(|s| s.comprimento()).collect();
    assert_eq!(comprimentos.len(), 1, "{comprimentos:?}");
    assert!((comprimentos[0] - 5000.0).abs() < 1.0, "{comprimentos:?}");
}

/// M8: escada desenhada em camada Ignorar (hachura) não vira escada. Controle: a mesma geometria
/// numa camada de escada vira uma escada.
#[test]
fn m8_escada_em_camada_ignorada_nao_vira_escada() {
    let desenhar = |camada: &str| {
        let mut d = doc(4);
        d.camadas.push(Camada::nova(camada));
        for k in 0..15 {
            let x = (k as f64) * 280.0;
            d.modelo.push(linha(camada, x, 500.0, x, 1700.0));
        }
        d.modelo.push(linha(camada, 0.0, 1100.0, 3920.0, 1100.0));
        d.modelo.push(texto(camada, 1500.0, 1100.0, "SOBE"));
        d
    };
    let controle = reconhecer(&desenhar("ESCADA"), &PerfilDeReconhecimento::padrao());
    assert_eq!(controle.escadas.len(), 1, "controle sem escada");
    let prop = reconhecer(&desenhar("HACH"), &PerfilDeReconhecimento::padrao());
    assert!(prop.escadas.is_empty(), "escada em camada Ignorar");
}

/// M9: campo editado pelo usuário fica com origem `Usuario` (não some como "Geometria" ou
/// "TextoDoDwg"), e campo não editado mantém a origem que tinha.
#[test]
fn m9_edicao_do_usuario_marca_so_os_campos_editados() {
    use modelo::TipoAbertura;
    use reconhecimento::OrigemValor;

    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));
    d.modelo
        .push(texto_em("TEXTO", 1400.0, 1200.0, "J1 0,80x2,10"));
    let perfil = PerfilDeReconhecimento::padrao();
    let mut conf = EstadoConferenciaPlanta::novo(d, perfil, "T");

    let esp_antes = conf.proposta.paredes[0]
        .origem_dos_valores
        .get("altura")
        .copied();
    conf.editar_parede(0, 200.0, -1.0);
    let p = &conf.proposta.paredes[0];
    assert_eq!(p.espessura, 200.0);
    assert_eq!(
        p.origem_dos_valores.get("espessura"),
        Some(&OrigemValor::Usuario)
    );
    assert_eq!(p.origem_dos_valores.get("altura").copied(), esp_antes);

    let peitoril_antes = conf.proposta.aberturas[0]
        .origem_dos_valores
        .get("peitoril")
        .copied();
    conf.editar_abertura(
        0,
        TipoAbertura::Porta,
        800.0,
        2200.0,
        -1.0,
        conf.proposta.aberturas[0].sentido,
    );
    let a = &conf.proposta.aberturas[0];
    assert_eq!(a.altura, 2200.0);
    assert_eq!(
        a.origem_dos_valores.get("altura"),
        Some(&OrigemValor::Usuario)
    );
    assert_eq!(
        a.origem_dos_valores.get("peitoril").copied(),
        peitoril_antes
    );
}

/// Fotografia do projeto: JSON de cada objeto de cada tabela, por id.
fn foto_do_projeto(p: &modelo::Projeto) -> std::collections::BTreeMap<String, String> {
    let mut m = std::collections::BTreeMap::new();
    macro_rules! tabelas {
        ($($nome:literal => $tabela:ident),* $(,)?) => {
            $(
                for (id, valor) in p.$tabela().iter() {
                    let chave = format!("{}/{}", $nome, serde_json::to_string(&id).unwrap());
                    m.insert(chave, serde_json::to_string(valor).unwrap());
                }
            )*
        };
    }
    tabelas!(
        "niveis" => niveis,
        "ambientes" => ambientes,
        "paredes" => paredes,
        "aberturas" => aberturas,
        "comodos" => comodos,
        "escadas" => escadas,
        "pontos" => pontos,
        "desenhos" => desenhos,
        "etiquetas" => etiquetas,
    );
    m
}

/// M12 (D3): aplicar sobre um projeto que já tem conteúdo não muda os objetos que já estavam
/// nele, e desfazer devolve o projeto ao JSON de antes, byte a byte.
#[test]
fn m12_aplicar_em_projeto_com_conteudo_preserva_o_json_e_o_desfazer_volta() {
    use modelo::{Etiqueta, Historico, Projeto};
    let mut d = doc(4);
    sala(&mut d, 5000.0, 4000.0, 150.0);
    let mut conf = EstadoConferenciaPlanta::novo(d, PerfilDeReconhecimento::padrao(), "Sala");
    conf.aceitar_todas_duvidas();

    let mut projeto = Projeto::novo("Com conteudo");
    projeto
        .transacao("semente", |tx| {
            tx.inserir(Etiqueta {
                nome: "EXISTENTE".to_string(),
                cor: [1, 2, 3],
                visivel: true,
            });
            tx.inserir(Etiqueta {
                nome: modelo::ETIQUETA_RECONHECIDO_DO_DWG.to_string(),
                cor: [9, 9, 9],
                visivel: false,
            });
            Ok(())
        })
        .expect("semente");
    let antes = foto_do_projeto(&projeto);
    assert_eq!(antes.len(), 2);

    let mut historico = Historico::novo(100);
    let (resumo, registro) = conf.aplicar_no_projeto(&mut projeto).expect("aplicar");
    historico.registrar(registro);
    assert!(!resumo.paredes_criadas.is_empty());

    let depois = foto_do_projeto(&projeto);
    assert!(depois.len() > antes.len());
    for (chave, json) in &antes {
        assert_eq!(
            depois.get(chave),
            Some(json),
            "objeto antigo mudou: {chave}"
        );
    }

    assert!(
        historico
            .desfazer(&mut projeto)
            .expect("desfazer")
            .is_some()
    );
    assert_eq!(foto_do_projeto(&projeto), antes);
}

/// M12: o comparador conta escadas e pontos (D6). Escada casa por degraus e começo a até 50 mm;
/// ponto casa por tipo e posição a até 50 mm.
#[test]
fn m12_comparador_casa_escada_e_ponto_por_posicao_e_tipo() {
    use modelo::{CaminhoDaEscada, Insercao, TipoDePonto, Vetor3D};
    use reconhecimento::comparar_proposta;
    use reconhecimento::gabarito::{EscadaGabarito, Gabarito, PontoGabarito};

    let mut d = doc(4);
    d.camadas.push(Camada::nova("ESCADA"));
    d.camadas.push(Camada::nova("ELETRICA"));
    for k in 0..15 {
        let x = (k as f64) * 280.0;
        d.modelo.push(linha("ESCADA", x, 500.0, x, 1700.0));
    }
    d.modelo.push(linha("ESCADA", 0.0, 1100.0, 3920.0, 1100.0));
    d.modelo.push(texto("ESCADA", 1500.0, 1100.0, "SOBE"));
    d.modelo.push(Entidade2D {
        id: modelo::Id::novo(),
        comuns: props("ELETRICA"),
        forma: Forma2D::Insercao(Insercao {
            nome_bloco: "TOMADA_BAIXA".to_string(),
            posicao: Vetor3D::novo(800.0, 80.0, 0.0),
            escala: Vetor3D::novo(1.0, 1.0, 1.0),
            rotacao: 0.0,
            atributos: Vec::new(),
        }),
    });
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.escadas.len(), 1, "escada da planta");
    assert_eq!(prop.pontos.len(), 1, "ponto da planta");
    let e = &prop.escadas[0];
    let inicio = match e.caminho {
        CaminhoDaEscada::Reta { inicio, .. }
        | CaminhoDaEscada::EmL { inicio, .. }
        | CaminhoDaEscada::EmU { inicio, .. } => inicio,
    };
    let ponto = prop.pontos[0].ponto;
    let tipo = prop.pontos[0].tipo;

    let gab = |escada_ponto: Option<modelo::PontoPlanta>,
               degraus: u32,
               p: modelo::PontoPlanta,
               t: TipoDePonto| Gabarito {
        escadas: vec![EscadaGabarito {
            largura: e.largura,
            degraus,
            com_patamar: false,
            ponto: escada_ponto,
        }],
        pontos: vec![PontoGabarito {
            tipo: t,
            ponto: p,
            altura: None,
        }],
        ..Gabarito::default()
    };
    let deslocado = |p: modelo::PontoPlanta, dx: f64| modelo::PontoPlanta {
        x: p.x + dx,
        y: p.y,
    };

    // Tudo certo: mesma posição, mesmo número de degraus, mesmo tipo.
    let r = comparar_proposta(&prop, &gab(Some(inicio), e.degraus, ponto, tipo));
    assert_eq!(
        (r.escadas.casados, r.escadas.gabarito, r.escadas.propostos),
        (1, 1, 1)
    );
    assert_eq!(
        (r.pontos.casados, r.pontos.gabarito, r.pontos.propostos),
        (1, 1, 1)
    );

    // 60 mm de diferença passam de 50 mm: não casam.
    let r = comparar_proposta(
        &prop,
        &gab(
            Some(deslocado(inicio, 60.0)),
            e.degraus,
            deslocado(ponto, 60.0),
            tipo,
        ),
    );
    assert_eq!(r.escadas.casados, 0);
    assert_eq!(r.pontos.casados, 0);

    // Número de degraus diferente ou tipo diferente: não casam.
    let r = comparar_proposta(
        &prop,
        &gab(Some(inicio), e.degraus + 1, ponto, TipoDePonto::TomadaAlta),
    );
    assert_eq!(r.escadas.casados, 0);
    assert_eq!(r.pontos.casados, 0);

    // Escada sem ponto no gabarito casa só pelos degraus.
    let r = comparar_proposta(&prop, &gab(None, e.degraus, ponto, tipo));
    assert_eq!(r.escadas.casados, 1);
}

/// M13 (COM-02): o nome é o texto com mais letras, não o mais perto do centro do cômodo.
#[test]
fn m13_nome_do_comodo_e_o_texto_com_mais_letras() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 3000.0, 0.0, 150.0);
    parede_h(&mut d, 0.0, 3000.0, 3000.0, 150.0);
    parede_v(&mut d, 0.0, 0.0, 3000.0, 150.0);
    parede_v(&mut d, 3000.0, 0.0, 3000.0, 150.0);
    // "P1" fica exatamente no centro; "BANHO" está deslocado.
    d.modelo.push(texto("TEXTO", 1500.0, 1500.0, "P1"));
    d.modelo.push(texto("TEXTO", 800.0, 2200.0, "BANHO"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.comodos.len(), 1);
    assert_eq!(prop.comodos[0].nome, "BANHO");
}

/// M13 (COM-04): "+0,15" sozinho é nível do piso do cômodo (150 mm).
#[test]
fn m13_sinal_com_valor_sozinho_e_nivel_do_piso() {
    let mut d = doc(4);
    sala(&mut d, 3000.0, 3000.0, 150.0);
    d.modelo.push(texto("TEXTO", 1500.0, 1000.0, "BANHO"));
    d.modelo.push(texto("TEXTO", 1500.0, 2000.0, "+0,15"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.comodos.len(), 1);
    assert_eq!(prop.comodos[0].nivel_piso, Some(150.0));
    assert_eq!(prop.comodos[0].nome, "BANHO");
}

/// M13 (COM-04): o pé-direito do cômodo vai para a altura das paredes que o cercam. Parede entre
/// dois cômodos com pés-direitos diferentes fica com o maior e com `PeDireitoDivergente`.
#[test]
fn m13_pe_direito_do_comodo_vai_para_as_paredes_que_o_cercam() {
    use reconhecimento::{CodigoDeMotivo, OrigemValor};
    let monta = |pd_b: &str| {
        let mut d = doc(4);
        parede_h(&mut d, 0.0, 4000.0, 0.0, 150.0);
        parede_h(&mut d, 0.0, 4000.0, 3000.0, 150.0);
        parede_v(&mut d, 0.0, 0.0, 3000.0, 150.0);
        parede_v(&mut d, 4000.0, 0.0, 3000.0, 150.0);
        parede_v(&mut d, 2000.0, 0.0, 3000.0, 150.0);
        d.modelo.push(texto("TEXTO", 1000.0, 1500.0, "SALA"));
        d.modelo.push(texto("TEXTO", 1000.0, 1000.0, "PD=2,80"));
        d.modelo.push(texto("TEXTO", 3000.0, 1500.0, "QUARTO"));
        d.modelo.push(texto("TEXTO", 3000.0, 1000.0, pd_b));
        reconhecer(&d, &PerfilDeReconhecimento::padrao())
    };
    let parede_do_meio = |p: &reconhecimento::Proposta| {
        p.paredes
            .iter()
            .find(|w| (w.inicio.x - 2000.0).abs() < 1.0 && (w.fim.x - 2000.0).abs() < 1.0)
            .expect("parede do meio")
            .clone()
    };

    // Mesmo pé-direito nos dois lados: a parede do meio fica com 2800 mm e sem motivo.
    let prop = monta("PD=2,80");
    let w = parede_do_meio(&prop);
    assert_eq!(w.altura, 2800.0);
    assert_eq!(
        w.origem_dos_valores.get("altura"),
        Some(&OrigemValor::TextoDoDwg)
    );
    assert!(!w.motivos.contains(&CodigoDeMotivo::PeDireitoDivergente));

    // Pés-direitos diferentes: fica com o maior, com motivo e em dúvida.
    let prop = monta("PD=2,60");
    let w = parede_do_meio(&prop);
    assert_eq!(w.altura, 2800.0);
    assert!(w.motivos.contains(&CodigoDeMotivo::PeDireitoDivergente));
    assert_eq!(w.certeza, reconhecimento::Certeza::Duvida);
}

/// R2: parede cruzada encostada no batente (T com 1 mm de desvio do eixo do batente) não bloqueia
/// o vão. Este caso também passa com o código de antes do R2: o ajuste de canto leva a ponta do
/// batente ao eixo da cruzada, e a distância cai no empate exato do recuo. O caso que o R2 corrige
/// de fato é o de `r2_folha_de_80_a_200_do_batente_nao_bloqueia_o_vao`.
#[test]
fn r2_parede_cruzada_no_batente_nao_bloqueia_o_vao() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    parede_v(&mut d, 1001.0, -500.0, 500.0, 150.0);
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(
        prop.aberturas.len(),
        1,
        "vão entre as pontas: {:?}",
        prop.aberturas.len()
    );
    // Até 2 mm: a ponta do batente acompanha o eixo da cruzada (1 mm fora do batente).
    assert!((prop.aberturas[0].largura - 800.0).abs() < 2.0);
}

/// R2: folha de porta desenhada na camada de parede (80 x 800, perpendicular ao batente, com a
/// dobradiça junto da ponta do vão) não bloqueia o vão. Este caso também passa com o código de antes
/// do R2, porque o ajuste de canto absorve a folha (a ponta do batente vai para o eixo dela).
#[test]
fn r2_folha_perpendicular_junto_do_batente_nao_bloqueia_o_vao() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(linha("ALVENARIA", 1000.0, 0.0, 1000.0, 800.0));
    d.modelo
        .push(linha("ALVENARIA", 1080.0, 0.0, 1080.0, 800.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    // O vão existe. A ponta do batente acompanha o eixo da folha (40 mm para dentro), pelo ajuste
    // de canto que já existia, então a largura fica entre 760 e 800 mm.
    assert_eq!(prop.aberturas.len(), 1);
    let largura = prop.aberturas[0].largura;
    assert!((760.0..=802.0).contains(&largura), "largura {largura}");
}

/// R2 (regressão): folha de porta de 80 x 800 na camada de parede, com o eixo a 200 mm do batente.
/// O ajuste de canto só estende a ponta até 130 mm (espessura da folha + 50), então o batente fica
/// onde está. Com o recuo antigo (meia espessura da folha + meia do vão = 115 mm), a folha caía na
/// zona do batente e bloqueava o vão. Com a folga do R2 (recuo + 100 mm), não bloqueia. Falha com o
/// `paredes.rs` de 984bc648 e passa na HEAD.
#[test]
fn r2_folha_de_80_a_200_do_batente_nao_bloqueia_o_vao() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    // Folha: duas linhas de 80 mm (faces em x = 1160 e x = 1240), do eixo do vão até y = 800.
    d.modelo
        .push(linha("ALVENARIA", 1160.0, 0.0, 1160.0, 800.0));
    d.modelo
        .push(linha("ALVENARIA", 1240.0, 0.0, 1240.0, 800.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(
        prop.aberturas.len(),
        1,
        "vão entre as pontas: {:?}",
        prop.aberturas.len()
    );
    let largura = prop.aberturas[0].largura;
    assert!((largura - 800.0).abs() < 2.0, "largura {largura}");
}

/// M10: o desenho de referência entra no projeto pelo gancho de conversão (aqui, ×10 de cm para mm),
/// e não como estava. Sem a conversão, a referência de um desenho em cm sairia 10 vezes menor que as
/// paredes.
#[test]
fn m10_referencia_entra_convertida_para_mm() {
    let mut d = doc(5);
    sala(&mut d, 500.0, 400.0, 15.0);
    let conf = EstadoConferenciaPlanta::novo(d, PerfilDeReconhecimento::padrao(), "Teste M10");
    assert_eq!(conf.fator_para_mm(), 10.0);
    let converter = |o: &modelo::Documento2D| {
        let mut x = o.clone();
        x.unidade = 4;
        for e in &mut x.modelo {
            if let modelo::Forma2D::Linha(l) = &mut e.forma {
                for ponto in [&mut l.inicio, &mut l.fim] {
                    ponto.x *= 10.0;
                    ponto.y *= 10.0;
                }
            }
        }
        x
    };
    let mut projeto = modelo::Projeto::novo("M10");
    let (resumo, _) = conf
        .aplicar_no_projeto_com_referencia(&mut projeto, converter)
        .expect("aplicar");
    let id = resumo.desenho_referencia.expect("desenho de referência");
    let des = projeto.desenhos().obter(id).expect("desenho no projeto");
    assert_eq!(des.documento.unidade, 4);
    let maior_x = des
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::Linha(l) => Some(l.inicio.x.max(l.fim.x)),
            _ => None,
        })
        .fold(f64::MIN, f64::max);
    // A sala de 500 cm tem as faces externas em 507,5 cm: 5075 mm na referência.
    assert!((maior_x - 5075.0).abs() < 1.0, "maior x {maior_x}");
}

/// R2 (guarda): parede cruzada no meio do vão continua bloqueando o vão.
#[test]
fn r2_parede_cruzada_no_meio_do_vao_bloqueia() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    parede_v(&mut d, 1400.0, -500.0, 500.0, 150.0);
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(prop.aberturas.is_empty(), "{:?}", prop.aberturas.len());
}

/// N4: parede cruzada que atravessa o vão a 250 mm do batente (de uma face à outra) bloqueia o vão.
/// A folga de 100 mm do R2 deixava passar essa parede (ela cai em recuo + 100), e o vão de 800
/// virava vão de verdade. Falha com o `paredes.rs` de ec397d58 e passa com a correção.
#[test]
fn n4_parede_cruzada_que_atravessa_a_250_do_batente_bloqueia() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    parede_v(&mut d, 1250.0, -500.0, 500.0, 150.0);
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(prop.aberturas.is_empty(), "{:?}", prop.aberturas.len());
}

/// R2 (guarda): parede perpendicular que encosta na face da parede do vão, no meio do vão (longe
/// dos batentes), continua bloqueando. Não é o batente, então não pode passar pela folga do recuo.
#[test]
fn r2_parede_que_encosta_na_face_no_meio_do_vao_bloqueia() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    // Parede de (1400, 75) a (1400, 800): a ponta fica na face da parede do vão, no meio dele.
    d.modelo
        .push(linha("ALVENARIA", 1325.0, 75.0, 1325.0, 800.0));
    d.modelo
        .push(linha("ALVENARIA", 1475.0, 75.0, 1475.0, 800.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(prop.aberturas.is_empty(), "{:?}", prop.aberturas.len());
}

/// N1: duas portas vizinhas na mesma parede, separadas por 300 mm de parede, com as dobradiças
/// voltadas para o trecho do meio. O arco de uma cai na tolerância do vão da outra, mas a dobradiça
/// dele fica na ponta do lado dele, então não é a segunda folha. São duas portas, não uma de duas
/// folhas com um vão sem símbolo.
#[test]
fn n1_portas_vizinhas_separadas_por_300mm_sao_duas_portas() {
    let mut d = doc(4);
    parede_h(&mut d, -1000.0, 0.0, 0.0, 150.0);
    parede_h(&mut d, 800.0, 1100.0, 0.0, 150.0);
    parede_h(&mut d, 1900.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(arco("PORTAS", 800.0, 75.0, 800.0, 90.0, 180.0));
    d.modelo
        .push(arco("PORTAS", 1100.0, 75.0, 800.0, 0.0, 90.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.aberturas.len(), 2, "{:?}", prop.aberturas.len());
    assert!(
        prop.aberturas
            .iter()
            .all(|a| a.tipo == modelo::TipoAbertura::Porta)
    );
    assert!(prop.aberturas.iter().all(|a| {
        !a.motivos
            .contains(&reconhecimento::CodigoDeMotivo::DuasFolhas)
    }));
}

/// N1: duas portas no canto de um corredor (uma na parede horizontal, outra na vertical), com as
/// dobradiças junto do canto. A folha de uma cai na tolerância da outra, mas são duas portas.
#[test]
fn n1_portas_no_canto_de_corredor_sao_duas_portas() {
    let mut d = doc(4);
    // Canto em L na origem. Horizontal y = 0: trecho -75..300, vão 300..1100, trecho 1100..3000.
    parede_h(&mut d, -75.0, 300.0, 0.0, 150.0);
    parede_h(&mut d, 1100.0, 3000.0, 0.0, 150.0);
    // Vertical x = 0: trecho -75..300, vão 300..1100, trecho 1100..3000.
    parede_v(&mut d, 0.0, -75.0, 300.0, 150.0);
    parede_v(&mut d, 0.0, 1100.0, 3000.0, 150.0);
    // Folhas para dentro do quadrante (x > 0, y > 0), dobradiças junto do canto.
    d.modelo.push(arco("PORTAS", 300.0, 75.0, 800.0, 0.0, 90.0));
    d.modelo.push(arco("PORTAS", 75.0, 300.0, 800.0, 0.0, 90.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.aberturas.len(), 2, "{:?}", prop.aberturas.len());
    assert!(
        prop.aberturas
            .iter()
            .all(|a| a.tipo == modelo::TipoAbertura::Porta)
    );
    assert!(prop.aberturas.iter().all(|a| {
        !a.motivos
            .contains(&reconhecimento::CodigoDeMotivo::DuasFolhas)
    }));
}

/// N3: parede oblíqua (45°) que nasce no batente e se afasta por cima do vão. Só a parte junto do
/// batente cai na faixa do vão, e ela fica fora da zona do meio, então não bloqueia. Com a extensão
/// inteira da oblíqua usada no teste, o vão de 800 sumia. Testado nos dois batentes.
#[test]
fn n3_obliqua_que_nasce_no_batente_nao_bloqueia_o_vao() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let (nx, ny) = (-s * 75.0, s * 75.0);
    let casos = [
        // Nasce no batente do começo (x = 1000) e vai para +x, por cima do vão.
        [
            ((1000.0 + nx, 75.0 + ny), (2500.0 + nx, 1575.0 + ny)),
            ((1000.0 - nx, 75.0 - ny), (2500.0 - nx, 1575.0 - ny)),
        ],
        // Espelho: nasce no batente do fim (x = 1800) e vai para -x, por cima do vão.
        [
            ((1800.0 - nx, 75.0 + ny), (300.0 - nx, 1575.0 + ny)),
            ((1800.0 + nx, 75.0 - ny), (300.0 + nx, 1575.0 - ny)),
        ],
    ];
    for faces in casos {
        let mut d = doc(4);
        parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
        parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
        for ((x0, y0), (x1, y1)) in faces {
            d.modelo.push(linha("ALVENARIA", x0, y0, x1, y1));
        }
        let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
        assert_eq!(
            prop.aberturas.len(),
            1,
            "vão entre as pontas: {:?}",
            prop.aberturas.len()
        );
        let largura = prop.aberturas[0].largura;
        assert!((largura - 800.0).abs() < 2.0, "largura {largura}");
    }
}

/// N3 (guarda): parede oblíqua (45°) que cruza o meio do vão continua bloqueando o vão.
#[test]
fn n3_guarda_obliqua_que_cruza_o_meio_do_vao_bloqueia() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    // Eixo de (1100, -300) a (1700, 300), que passa pelo meio do vão (1400, 0).
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let (nx, ny) = (-s * 75.0, s * 75.0);
    d.modelo.push(linha(
        "ALVENARIA",
        1100.0 + nx,
        -300.0 + ny,
        1700.0 + nx,
        300.0 + ny,
    ));
    d.modelo.push(linha(
        "ALVENARIA",
        1100.0 - nx,
        -300.0 - ny,
        1700.0 - nx,
        300.0 - ny,
    ));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert!(prop.aberturas.is_empty(), "{:?}", prop.aberturas.len());
}

/// R1 (ordem): o arco fica com o vão a que está mais perto, não com o vão que vem antes na ordem do
/// desenho. Aqui o vão de 1150 (primeiro) fica a 325 mm da dobradiça do vão de 780 (segundo), que
/// tem o arco logo na ponta. O arco é do vão de 780.
#[test]
fn r1_arco_fica_com_o_vao_mais_perto_nao_com_o_primeiro_da_ordem() {
    use modelo::TipoAbertura;
    let mut d = doc(4);
    parede_h(&mut d, -1000.0, 0.0, 0.0, 150.0);
    parede_h(&mut d, 1150.0, 1475.0, 0.0, 150.0);
    parede_h(&mut d, 2255.0, 3500.0, 0.0, 150.0);
    // Dobradiça do vão de 780 (começo do vão, em x = 1475) na face, folha de 780.
    d.modelo
        .push(arco("PORTAS", 1475.0, 75.0, 780.0, 0.0, 90.0));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.aberturas.len(), 2);
    let estreito = prop
        .aberturas
        .iter()
        .find(|a| (a.largura - 780.0).abs() < 2.0)
        .expect("vão de 780");
    let largo = prop
        .aberturas
        .iter()
        .find(|a| (a.largura - 1150.0).abs() < 2.0)
        .expect("vão de 1150");
    assert_eq!(estreito.tipo, TipoAbertura::Porta);
    assert_eq!(largo.tipo, TipoAbertura::Vao);
}

/// Cota alinhada (DIMALIGNED): a medida é tomada na reta entre as pontas de definição, que é a
/// direção da cota. Não tem grupo 50 (rotação), então a rotação fica em 0.
fn cota_alinhada_em(x1: f64, y1: f64, x2: f64, y2: f64, medida: f64, texto: &str) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Cota(modelo::Cota {
            tipo: modelo::TipoCota::Alinhada,
            ponto13: Vetor3D::novo(x1, y1, 0.0),
            ponto14: Vetor3D::novo(x2, y2, 0.0),
            medida,
            rotacao: 0.0,
            texto: texto.to_string(),
            ..modelo::Cota::default()
        }),
        props("COTAS"),
    )
}

/// R3: cota alinhada vertical e correta (3000 entre as faces de uma parede vertical de 3000) não
/// diverge. Antes era medida em x (rotação 0), dava 0 e marcava a parede.
#[test]
fn r3_cota_alinhada_vertical_correta_nao_diverge() {
    let mut d = doc(4);
    parede_v(&mut d, 0.0, 0.0, 3000.0, 150.0);
    d.modelo
        .push(cota_alinhada_em(-75.0, 0.0, -75.0, 3000.0, 3000.0, ""));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.divergentes, 0, "{:?}", prop.resumo_cotas);
    assert_eq!(prop.resumo_cotas.bateram, 1, "{:?}", prop.resumo_cotas);
    assert!(!prop.paredes.iter().any(|p| {
        p.motivos
            .contains(&reconhecimento::CodigoDeMotivo::CotaDoDwgDiferente)
    }));
}

/// R3: cota alinhada inclinada (45°) com o texto certo ("3000") não vira "texto falso". Antes a
/// medida saía na direção x, e o texto certo não batia com ela.
#[test]
fn r3_cota_alinhada_inclinada_com_texto_correto_nao_e_texto_falso() {
    let mut d = doc(4);
    let (c, s) = (
        std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    );
    let l = 3000.0;
    let (nx, ny) = (-s * 75.0, c * 75.0);
    d.modelo
        .push(linha("ALVENARIA", nx, ny, l * c + nx, l * s + ny));
    d.modelo
        .push(linha("ALVENARIA", -nx, -ny, l * c - nx, l * s - ny));
    d.modelo
        .push(cota_alinhada_em(0.0, 0.0, l * c, l * s, 3000.0, "3000"));
    let prop = reconhecer(&d, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.resumo_cotas.texto_falso, 0, "{:?}", prop.resumo_cotas);
}

/// R6 (M9): trocar só o tipo da abertura, repetindo a altura que já estava, não apaga a marca de
/// origem do perfil. Antes a altura virava "Usuario" sem ninguém ter digitado nada.
/// B3: trocar porta por janela leva o peitoril do padrão da janela, com a marca "A DEFINIR" do
/// perfil. Trocar o tipo não aceita o item sozinho.
#[test]
fn b3_trocar_porta_por_janela_marca_o_peitoril_a_definir() {
    use modelo::{ETIQUETA_A_DEFINIR_PEITORIL, Projeto, TipoAbertura};
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));
    let perfil = PerfilDeReconhecimento::padrao();
    let peitoril_da_janela = perfil.peitoril_janela_mm;
    let mut conf = EstadoConferenciaPlanta::novo(d, perfil, "T");
    conf.aceitar_todas_duvidas();
    let estado_antes = conf.estado(reconhecimento::CategoriaItem::Abertura, 0);
    conf.trocar_tipo_abertura(0, TipoAbertura::Janela);
    let a = &conf.proposta.aberturas[0];
    assert_eq!(a.tipo, TipoAbertura::Janela);
    assert_eq!(a.peitoril, peitoril_da_janela);
    assert_eq!(
        a.origem_dos_valores.get("peitoril"),
        Some(&reconhecimento::OrigemValor::Perfil)
    );
    assert_eq!(
        conf.estado(reconhecimento::CategoriaItem::Abertura, 0),
        estado_antes,
        "trocar o tipo não muda o estado do item"
    );
    let mut projeto = Projeto::novo("T");
    let (resumo, _) = conf.aplicar_no_projeto(&mut projeto).expect("aplicar");
    let janela = projeto
        .aberturas()
        .obter(resumo.aberturas_criadas[0])
        .expect("janela aplicada");
    assert!(projeto.campo_a_definir(&janela.etiquetas, ETIQUETA_A_DEFINIR_PEITORIL));
}

#[test]
fn r6_salvar_a_abertura_com_o_mesmo_valor_confirma_a_altura() {
    use modelo::TipoAbertura;
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));
    let mut conf = EstadoConferenciaPlanta::novo(d, PerfilDeReconhecimento::padrao(), "T");
    let a = conf.proposta.aberturas[0].clone();
    assert_eq!(
        a.origem_dos_valores.get("altura"),
        Some(&reconhecimento::OrigemValor::Perfil)
    );
    conf.editar_abertura(
        0,
        TipoAbertura::Vao,
        a.largura,
        a.altura,
        a.peitoril,
        a.sentido,
    );
    // X3: salvar sem mudar a altura confirma o valor do perfil.
    assert_eq!(
        conf.proposta.aberturas[0].origem_dos_valores.get("altura"),
        Some(&reconhecimento::OrigemValor::Usuario)
    );
}

/// S9 (PR 139): uma parede proposta de comprimento zero, aceita, não recusa o Aplicar inteiro: as outras
/// paredes entram. O reconhecimento não gera esse caso hoje (o PAR só estende), então a proposta é
/// injetada.
#[test]
fn s9_parede_proposta_de_comprimento_zero_nao_recusa_o_aplicar_inteiro() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    let mut conf = EstadoConferenciaPlanta::novo(d, PerfilDeReconhecimento::padrao(), "T");
    conf.aceitar_todas_duvidas();
    let boas = conf.proposta.paredes.len();
    conf.proposta.paredes.push(reconhecimento::ParedeProposta {
        inicio: modelo::PontoPlanta::novo(500.0, 500.0),
        fim: modelo::PontoPlanta::novo(500.0, 500.0),
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: modelo::LadoReferencia::Centro,
        fase: modelo::Fase::Existente,
        origem: reconhecimento::Origem {
            entidades: Vec::new(),
            regra: "PAR-01".into(),
        },
        certeza: reconhecimento::Certeza::Certo,
        motivos: Vec::new(),
        origem_dos_valores: std::collections::BTreeMap::new(),
    });
    conf.estado_paredes.push(reconhecimento::EstadoItem::Aceito);
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf
        .aplicar_no_projeto(&mut p)
        .expect("o Aplicar não recusa a planta inteira");
    assert_eq!(res.paredes_criadas.len(), boas, "as outras paredes entram");
    assert_eq!(
        res.paredes_descartadas,
        vec![boas],
        "a degenerada sai com aviso"
    );
    assert!(
        p.paredes()
            .iter()
            .all(|(_, w)| (w.fim.x - w.inicio.x).hypot(w.fim.y - w.inicio.y) > 0.0),
        "nenhuma parede de comprimento zero entra"
    );
}
