//! Cotas lidas e gravadas como o AutoCAD: tipos, medidas, bloco anônimo `*D`, estilos, ajustes
//! por cota (XDATA ACAD/DSTYLE) e setas. Portados de `TTesteDxf` do original em Pascal.
//!
//! O que o original fazia com `Cad.Cotas` e `Cad.Setas` (gerar o bloco `*D`, o texto da cota, os
//! blocos de seta) é da etapa 2 e não está aqui; ver `docs/cad2d-rastreio.md`.

mod comum;

use cad2d::documento::{Cota, Documento2D, Entidade2D, EstiloCota, Forma2D, TipoCota};
use cad2d::ler_dxf;
use comum::*;

fn texto_do_estilo(e: &EstiloCota, codigo: i32) -> String {
    e.valor(codigo).unwrap_or_default().to_owned()
}

/// cad3 (`gerar-autocad-cad3.scr`): 11 cotas de tipos variados no modelo. Medidas lidas do
/// próprio arquivo do AutoCAD.
fn conferir_cad3(d: &Documento2D, avisos: &[String]) {
    use TipoCota::*;
    let tipos = [
        Linear,
        Linear,
        Linear,
        Alinhada,
        Raio,
        Diametro,
        Angular3Pontos,
        Angular2Linhas,
        Ordenada,
        Ordenada,
        Linear,
    ];
    let medidas = [
        1000.0,
        1116.025403784438,
        1000.0,
        1280.62484748657,
        400.0,
        800.0,
        std::f64::consts::FRAC_PI_4,
        std::f64::consts::FRAC_PI_4,
        16000.0,
        500.0,
        1000.0,
    ];
    assert_eq!(contar(&d.modelo, "DIMENSION"), 11, "11 cotas");
    for k in 0..11 {
        let c = cota(achar(&d.modelo, "DIMENSION", k));
        assert_eq!(c.tipo, tipos[k], "tipo {k}");
        perto(medidas[k], c.medida, 1e-6);
        assert!(d.bloco(&c.nome_bloco).is_some(), "bloco {}", c.nome_bloco);
    }
    let c0 = cota(achar(&d.modelo, "DIMENSION", 0));
    assert_eq!(c0.estilo, "ISO-25");
    let c1 = cota(achar(&d.modelo, "DIMENSION", 1));
    perto(30.0, c1.rotacao, 1e-9);
    assert_eq!(c1.estilo, "COTA-50");
    assert!(
        cota(achar(&d.modelo, "DIMENSION", 8)).ordenada_em_x,
        "ordenada em X"
    );
    assert!(
        !cota(achar(&d.modelo, "DIMENSION", 9)).ordenada_em_x,
        "ordenada em Y"
    );
    assert!(
        cota(achar(&d.modelo, "DIMENSION", 4)).texto_movido,
        "texto movido no raio"
    );
    assert_eq!(cota(achar(&d.modelo, "DIMENSION", 10)).texto, "L=<>");
    let e = d.estilo_cota("COTA-50").expect("estilo lido");
    perto(50.0, e.numero(140, 0.0), 1e-9); // DIMTXT
    perto(40.0, e.numero(41, 0.0), 1e-9); // DIMASZ
    assert!(d.estilo_cota("ISO-25").is_some(), "ISO-25 lido");
    let b = d.bloco(&c0.nome_bloco).unwrap();
    assert_eq!(contar(&b.entidades, "SOLID"), 2, "2 setas");
    assert_eq!(contar(&b.entidades, "POINT"), 3, "3 pontos");
    assert_eq!(contar(&b.entidades, "MTEXT"), 1, "1 texto");
    assert_eq!(achar(&b.entidades, "POINT", 0).comuns.camada, "Defpoints");
    let t = texto_dos_avisos(avisos);
    assert!(!t.contains("DIMENSION:"), "DIMENSION lida: {t}");
    assert!(!t.contains("SOLID:"), "SOLID lido: {t}");
    assert!(!t.contains("POINT:"), "POINT lido: {t}");
}

// Pascal: TTesteDxf.LeCotasR2018
#[test]
fn le_cotas_r2018() {
    let l = ler("autocad-2020-cad3-r2018.dxf");
    assert_eq!(l.documento.versao_lida, "AC1032");
    conferir_cad3(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.LeCotasR2000
#[test]
fn le_cotas_r2000() {
    let l = ler("autocad-2020-cad3-r2000.dxf");
    assert_eq!(l.documento.versao_lida, "AC1015");
    conferir_cad3(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.IdaEVoltaCotas
#[test]
fn ida_e_volta_cotas() {
    let b1 = gravar(&doc("autocad-2020-cad3-r2018.dxf"));
    let v = ler_dxf(&b1).unwrap();
    assert_eq!(v.documento.versao_lida, "AC1015");
    conferir_cad3(&v.documento, &v.avisos);
    assert!(gravar(&v.documento) == b1, "gravação estável");
}

/// O que o script do cad4 desenha: 4 cotas no estilo COTA-50: sem ajuste; com DIMPOST `<>mm`,
/// DIMTXT 80 e DIMDEC 1; com DIMSCALE 2 (DIMOVERRIDE); com DIMBLK `_ARCHTICK` (guardado pelo
/// nome).
fn conferir_cad4(d: &Documento2D) {
    assert_eq!(contar(&d.modelo, "DIMENSION"), 4, "4 cotas");
    let c = cota(achar(&d.modelo, "DIMENSION", 0));
    assert!(c.ajustes.is_empty(), "sem ajuste");
    let c = cota(achar(&d.modelo, "DIMENSION", 1));
    assert_eq!(c.ajustes.len(), 3, "3 ajustes");
    assert_eq!(c.ajuste(3), Some("<>mm"), "DIMPOST");
    perto(80.0, numero_do_ajuste(c, 140), 1e-9);
    perto(1.0, numero_do_ajuste(c, 271), 1e-9);
    perto(
        50.0,
        d.estilo_cota("COTA-50").unwrap().numero(140, 0.0),
        1e-9,
    ); // estilo intacto
    let c = cota(achar(&d.modelo, "DIMENSION", 2));
    assert_eq!(c.ajustes.len(), 1, "1 ajuste");
    perto(2.0, numero_do_ajuste(c, 40), 1e-9);
    let c = cota(achar(&d.modelo, "DIMENSION", 3));
    assert_eq!(c.ajustes.len(), 1, "seta guardada pelo nome");
    assert_eq!(c.ajuste(342), Some("_ArchTick"));
}

fn numero_do_ajuste(c: &Cota, codigo: i32) -> f64 {
    c.ajuste(codigo)
        .unwrap_or_else(|| panic!("cota sem ajuste {codigo}"))
        .parse()
        .unwrap()
}

// Pascal: TTesteDxf.LeAjustesDeCotaR2018
#[test]
fn le_ajustes_de_cota_r2018() {
    let l = ler("autocad-2020-cad4-r2018.dxf");
    conferir_cad4(&l.documento);
    let qtd = l
        .avisos
        .iter()
        .filter(|a| a.contains("Ajuste de cota não lido"))
        .count();
    assert_eq!(qtd, 0, "seta lida, sem aviso");
}

// Pascal: TTesteDxf.LeAjustesDeCotaR2000
#[test]
fn le_ajustes_de_cota_r2000() {
    let l = ler("autocad-2020-cad4-r2000.dxf");
    assert_eq!(l.documento.versao_lida, "AC1015");
    conferir_cad4(&l.documento);
}

// Pascal: TTesteDxf.IdaEVoltaAjustesDeCota
#[test]
fn ida_e_volta_ajustes_de_cota() {
    let b1 = gravar(&doc("autocad-2020-cad4-r2018.dxf"));
    assert!(
        String::from_utf8_lossy(&b1).contains("DSTYLE"),
        "XDATA gravado"
    );
    let v = ler_dxf(&b1).unwrap();
    conferir_cad4(&v.documento);
    assert!(gravar(&v.documento) == b1, "gravação estável");
}

/// cad5 (`gerar-autocad-cad5.scr`): estilos SETA-ABERTA e SETA-DUPLA e 4 cotas; as duas últimas
/// com DIMBLK no ajuste (`.` = seta cheia, e `_Oblique`).
fn conferir_cad5(d: &Documento2D, avisos: &[String]) {
    let e = d.estilo_cota("SETA-ABERTA").expect("estilo SETA-ABERTA");
    assert_eq!(texto_do_estilo(e, 342), "_Open", "DIMBLK");
    let e = d.estilo_cota("SETA-DUPLA").expect("estilo SETA-DUPLA");
    perto(1.0, e.numero(173, 0.0), 1e-9); // DIMSAH
    assert_eq!(texto_do_estilo(e, 341), "_None", "DIMLDRBLK");
    assert_eq!(texto_do_estilo(e, 342), "_Open", "DIMBLK");
    assert_eq!(texto_do_estilo(e, 343), "_Dot", "DIMBLK1");
    assert_eq!(texto_do_estilo(e, 344), "_ArchTick", "DIMBLK2");
    assert_eq!(contar(&d.modelo, "DIMENSION"), 4, "4 cotas");
    let c = cota(achar(&d.modelo, "DIMENSION", 0));
    assert_eq!(c.estilo, "SETA-ABERTA");
    assert!(c.ajustes.is_empty());
    let c = cota(achar(&d.modelo, "DIMENSION", 1));
    assert_eq!(c.estilo, "SETA-DUPLA");
    assert!(c.ajustes.is_empty());
    let c = cota(achar(&d.modelo, "DIMENSION", 2));
    assert_eq!(c.ajuste(342), Some(""), "DIMBLK . no ajuste: seta cheia");
    let c = cota(achar(&d.modelo, "DIMENSION", 3));
    assert_eq!(c.ajuste(342), Some("_Oblique"), "DIMBLK no ajuste");
    for a in avisos {
        assert!(
            !a.contains("Ajuste de cota não lido"),
            "sem aviso de ajuste: {a}"
        );
    }
}

// Pascal: TTesteDxf.LeSetasR2018
#[test]
fn le_setas_r2018() {
    let l = ler("autocad-2020-cad5-r2018.dxf");
    conferir_cad5(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.LeSetasR2000
#[test]
fn le_setas_r2000() {
    let l = ler("autocad-2020-cad5-r2000.dxf");
    assert_eq!(l.documento.versao_lida, "AC1015");
    conferir_cad5(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.IdaEVoltaSetas
#[test]
fn ida_e_volta_setas() {
    let b1 = gravar(&doc("autocad-2020-cad5-r2018.dxf"));
    let v = ler_dxf(&b1).unwrap();
    conferir_cad5(&v.documento, &v.avisos);
    assert!(gravar(&v.documento) == b1, "gravação estável");
}

// Extra (etapa 1; cobre o que `CotaSemBlocoGanhaBloco` e `AjusteValeMaisQueOEstilo` fazem sem
// o `Cad.Cotas`): com os ganchos padrão, a cota sem bloco `*D` não é gravada, com aviso; o
// estilo que não existe cai no Standard; o ajuste da cota troca o valor em vez de repetir.
#[test]
fn cota_sem_bloco_nao_e_gravada_e_avisa() {
    let mut d = Documento2D::novo();
    let mut c = Cota {
        tipo: TipoCota::Alinhada,
        estilo: "NAO-EXISTE".into(),
        ponto13: v3(0.0, 0.0),
        ponto14: v3(300.0, 400.0),
        ponto_definicao: v3(-80.0, 60.0),
        ..Cota::default()
    };
    c.ajustar(140, "10");
    c.ajustar(271, "0");
    c.ajustar(271, "1"); // o segundo troca o primeiro
    assert_eq!(c.ajustes.len(), 2, "sem repetir");
    assert_eq!(c.ajuste(271), Some("1"));
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    let g = cad2d::gravar_dxf(&d).unwrap();
    let avisos = texto_dos_avisos(&g.avisos);
    assert!(
        avisos.contains("Estilo de cota NAO-EXISTE"),
        "aviso do estilo: {avisos}"
    );
    assert!(
        avisos.contains("Cota sem o bloco"),
        "aviso do bloco: {avisos}"
    );
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert_eq!(
        contar(&v.modelo, "DIMENSION"),
        0,
        "cota sem bloco não é gravada"
    );
    // O documento dado não muda: continua com o estilo e o ajuste.
    assert_eq!(cota(achar(&d.modelo, "DIMENSION", 0)).estilo, "NAO-EXISTE");
}

// Extra: um documento novo grava o Standard e ele volta (parte de
// `GravaSemStandardQuandoOArquivoNaoTinha` que não depende de `Cad.Cotas`).
#[test]
fn documento_novo_grava_o_standard() {
    let d = Documento2D::novo();
    assert!(d.estilo_cota("Standard").is_some(), "novo tem Standard");
    let v = volta(&d).documento;
    assert!(v.estilo_cota("Standard").is_some(), "novo grava o Standard");
}

// Extra (`GravaSemStandardQuandoOArquivoNaoTinha`): arquivo sem Standard não ganha um ao ser
// gravado e lido de novo, nas duas voltas.
#[test]
fn arquivo_sem_standard_continua_sem() {
    let mut d = Documento2D::novo();
    d.estilos_cota.clear();
    let mut e = EstiloCota::novo("COTA-X");
    e.definir(271, "1");
    d.estilos_cota.push(e);
    let v1 = volta(&d).documento;
    assert_eq!(v1.estilos_cota.len(), 1, "1 estilo no arquivo");
    assert!(v1.estilo_cota("Standard").is_none(), "sem Standard ao ler");
    let v2 = volta(&v1).documento;
    assert_eq!(v2.estilos_cota.len(), 1, "segunda volta: 1 estilo");
    assert!(
        v2.estilo_cota("Standard").is_none(),
        "segunda volta: sem Standard"
    );
}

fn texto_do_bloco_da_cota(d: &Documento2D, c: &Cota) -> String {
    let b = d.bloco(&c.nome_bloco).expect("bloco da cota");
    let m = mtexto(achar(&b.entidades, "MTEXT", 0));
    m.valor.strip_prefix("\\A1;").unwrap_or(&m.valor).to_owned()
}

// Pascal: TTesteDxf.DimlfacNoLeitorEIdaEVolta (parte da etapa 1: o leitor divide o grupo 42 pelo
// fator, o gravador multiplica; o texto da cota, `TextoDaCota`, é da etapa 2 e aqui o texto
// conferido é o do MTEXT que o AutoCAD gravou no bloco `*D`).
#[test]
fn dimlfac_no_leitor_e_ida_e_volta() {
    let textos = [
        "20.0000",
        "30.0000",
        "5.0000",
        "10.0000",
        "40.0000",
        "246913578.27",
    ];
    let fatores = [2.0, 3.0, 0.5, 1.0, 4.0, 2.0];
    for arq in ["autocad-2020-cad9-r2000.dxf", "autocad-2020-cad9-r2018.dxf"] {
        let d = doc(arq);
        let v = ler_dxf(&gravar(&d)).unwrap().documento;
        for k in 0..6 {
            let c = cota(achar(&d.modelo, "DIMENSION", 42 + k));
            if k < 5 {
                perto(10.0, c.medida, 1e-9);
            } else {
                perto(123456789.135, c.medida, 1e-6);
            }
            perto(
                fatores[k],
                cad2d::documento::fator_de_escala_linear(&d, c),
                1e-12,
            );
            assert_eq!(
                texto_do_bloco_da_cota(&d, c),
                textos[k],
                "{arq}, cota {}",
                42 + k
            );
            // Ida e volta: se o 42 fosse gravado sem o fator, voltaria dividido de novo.
            let cv = cota(achar(&v.modelo, "DIMENSION", 42 + k));
            perto(c.medida, cv.medida, 1e-9);
            assert_eq!(
                texto_do_bloco_da_cota(&v, cv),
                textos[k],
                "{arq}, volta {}",
                42 + k
            );
        }
    }
}

// Pascal: TTesteDxf.PadroesAusentesIguaisAoAutoCad (parte da etapa 1: o que o AutoCAD gravou
// para estilos sem variável; a comparação com o bloco refeito pelo programa é da etapa 2).
#[test]
fn padroes_ausentes_iguais_ao_autocad() {
    for arq in ["autocad-2020-cad9-r2000.dxf", "autocad-2020-cad9-r2018.dxf"] {
        let d = doc(arq);
        assert_eq!(
            d.estilo_cota("Standard").unwrap().variaveis.len(),
            0,
            "{arq}: Standard"
        );
        assert_eq!(
            d.estilo_cota("VAZIO").unwrap().variaveis.len(),
            0,
            "{arq}: VAZIO"
        );
        for k in 0..3 {
            let c = cota(achar(&d.modelo, "DIMENSION", k));
            let b = d.bloco(&c.nome_bloco).unwrap();
            perto(0.18, mtexto(achar(&b.entidades, "MTEXT", 0)).altura, 1e-9);
        }
    }
}

// Pascal: TTesteDxf.StandardAntigoGanhaTextoAcima
// O Standard que o programa gravava antes (só DIMZIN, DIMDEC e DIMDSEP) ganha o texto acima da
// linha (DIMTIH 0, DIMTOH 0, DIMTAD 1) ao ser gravado; o Standard do AutoCAD não é migrado.
#[test]
fn standard_antigo_ganha_texto_acima() {
    let mut d = Documento2D::novo();
    let e = d.estilo_cota_mut("Standard").unwrap();
    e.variaveis.clear();
    e.definir(78, "8");
    e.definir(271, "2");
    e.definir(278, "46");
    let v = volta(&d).documento;
    let e = v.estilo_cota("Standard").unwrap();
    assert_eq!(e.variaveis.len(), 6, "seis variáveis");
    perto(0.0, e.numero(73, 9.0), 1e-9); // DIMTIH
    perto(0.0, e.numero(74, 9.0), 1e-9); // DIMTOH
    perto(1.0, e.numero(77, 9.0), 1e-9); // DIMTAD
    perto(8.0, e.numero(78, 9.0), 1e-9); // DIMZIN
    // O Standard do AutoCAD não é migrado.
    for arq in ["autocad-2020-cad7-r2018.dxf", "autocad-2020-cad6-r2000.dxf"] {
        let d = doc(arq);
        let e = d.estilo_cota("Standard").unwrap();
        assert!(e.valor(77).is_none(), "{arq}: sem DIMTAD");
        if arq.contains("cad7") {
            assert!(e.valor(73).is_none(), "{arq}: sem DIMTIH");
        }
    }
}

// Pascal: TTesteDxf.StandardDoProgramaLevaOsMm (parte da etapa 1: os valores do Standard do
// programa e a volta deles; o desenho da cota nova, `NovaCotaLinear`, é da etapa 2).
#[test]
fn standard_do_programa_leva_os_mm() {
    let d = Documento2D::novo();
    let s = d.estilo_cota("Standard").unwrap();
    perto(2.5, s.numero(41, -1.0), 1e-12); // DIMASZ
    perto(0.625, s.numero(42, -1.0), 1e-12); // DIMEXO
    perto(1.25, s.numero(44, -1.0), 1e-12); // DIMEXE
    perto(2.5, s.numero(140, -1.0), 1e-12); // DIMTXT
    perto(0.625, s.numero(147, -1.0), 1e-12); // DIMGAP
    let v = volta(&d).documento;
    let s = v.estilo_cota("Standard").unwrap();
    perto(2.5, s.numero(41, -1.0), 1e-12);
    perto(0.625, s.numero(147, -1.0), 1e-12);
}

// Pascal: TTesteDxf.SetaQueNaoExisteViraCheia (parte da etapa 1: a gravação avisa e tira do
// estilo e do ajuste da cota o bloco de seta que não existe; o desenho da cota nova com seta
// cheia, `NovaCotaLinear`, é da etapa 2).
#[test]
fn seta_que_nao_existe_vira_cheia() {
    let mut d = doc("autocad-2020-cad4-r2018.dxf");
    d.estilo_cota_mut("COTA-50")
        .unwrap()
        .definir(342, "MINHA-SETA");
    let id_cota = achar(&d.modelo, "DIMENSION", 0).id;
    for e in &mut d.modelo {
        if e.id == id_cota
            && let Forma2D::Cota(c) = &mut e.forma
        {
            c.ajustar(343, "OUTRA-SETA");
        }
    }
    let g = cad2d::gravar_dxf(&d).unwrap();
    let avisos = texto_dos_avisos(&g.avisos);
    assert!(avisos.contains("MINHA-SETA"), "aviso do estilo: {avisos}");
    assert!(avisos.contains("OUTRA-SETA"), "aviso do ajuste: {avisos}");
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert!(
        v.estilo_cota("COTA-50").unwrap().valor(342).is_none(),
        "estilo sem a seta"
    );
    let c = cota(achar(&v.modelo, "DIMENSION", 0));
    assert!(c.ajuste(343).is_none(), "ajuste tirado");
}
