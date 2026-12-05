//! Folhas do papel (LAYOUT) e janelas (VIEWPORT): leitura dos arquivos do AutoCAD, ida e volta
//! estável, folhas criadas no programa e recorte por contorno. Portados de `TTesteDxf` do
//! original em Pascal.

mod comum;

use cad2d::documento::{
    CotaExt as _, Documento2D, Entidade2D, Folha, Forma2D, Janela, Linha, Vetor3D,
};
use cad2d::dxf::dxf_ida_e_volta;
use cad2d::{gravar_dxf, ler_dxf};
use comum::*;

fn janela_numero(f: &Folha, n: i32) -> Option<&Janela> {
    f.entidades.iter().find_map(|e| match &e.forma {
        Forma2D::Janela(j) if j.numero == n => Some(j),
        _ => None,
    })
}

fn contar_forma(lista: &[Entidade2D], nome: &str) -> usize {
    contar(lista, nome)
}

/// cad14 (`gerar-autocad-cad14.scr`): Layout1 com moldura, texto e duas janelas (1/20 e 1/5);
/// Layout2 com uma linha e um texto. Valores lidos do próprio arquivo do AutoCAD.
fn conferir_cad14(d: &Documento2D, avisos: &[String]) {
    assert_eq!(d.folhas.len(), 2, "folhas");
    let (f1, f2) = (&d.folhas[0], &d.folhas[1]);
    assert_eq!(f1.nome, "Layout1");
    assert_eq!(f2.nome, "Layout2");
    assert_eq!(d.folha_ativa, Some(0), "folha aberta");
    assert_eq!(
        contar_forma(&f1.entidades, "VIEWPORT"),
        3,
        "janelas da Layout1"
    );
    assert_eq!(contar_forma(&f1.entidades, "LWPOLYLINE"), 1, "moldura");
    assert_eq!(contar_forma(&f1.entidades, "TEXT"), 1, "texto da Layout1");
    assert_eq!(
        contar_forma(&f2.entidades, "VIEWPORT"),
        1,
        "janelas da Layout2"
    );
    assert_eq!(contar_forma(&f2.entidades, "LINE"), 1, "linha da Layout2");
    assert_eq!(contar_forma(&f2.entidades, "TEXT"), 1, "texto da Layout2");
    assert!(f1.janela_da_folha().is_some(), "janela da folha");
    let j = janela_numero(f1, 2).expect("janela 2");
    perto(75.0, j.centro.x, 1e-6);
    perto(90.0, j.centro.y, 1e-6);
    perto(130.0, j.largura, 1e-6);
    perto(160.0, j.altura, 1e-6);
    perto(1000.0, j.centro_vista.x, 1e-6);
    perto(500.0, j.centro_vista.y, 1e-6);
    perto(1.0 / 20.0, j.escala(), 1e-9);
    let e2 = f1
        .entidades
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Janela(x) if x.numero == 2))
        .unwrap();
    assert_eq!(e2.comuns.camada, "JANELA");
    let j = janela_numero(f1, 3).expect("janela 3");
    perto(215.0, j.centro.x, 1e-6);
    perto(1500.0, j.centro_vista.x, 1e-6);
    perto(750.0, j.centro_vista.y, 1e-6);
    perto(1.0 / 5.0, j.escala(), 1e-9);
    assert!(j.grupos.len() > 20, "grupos guardados");
    assert!(f1.grupos.len() > 20, "LAYOUT guardado");
    assert_eq!(d.modelo.len(), 4, "modelo");
    let t = texto_dos_avisos(avisos);
    assert!(!t.contains("espaço do papel"), "nada do papel perdido: {t}");
    assert!(!t.contains("VIEWPORT"), "janela lida: {t}");
}

// Pascal: TTesteDxf.LeFolhasR2018
#[test]
fn le_folhas_r2018() {
    let l = ler("autocad-2020-cad14-r2018.dxf");
    conferir_cad14(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.LeFolhasR2000
#[test]
fn le_folhas_r2000() {
    let l = ler("autocad-2020-cad14-r2000.dxf");
    conferir_cad14(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.LayoutSemBlocoAvisa
// Etapa 13, item 5: LAYOUT cujo 330 (depois de AcDbLayout) não acha bloco do papel. Copia o
// cad14, troca o 330 da Layout2 por um handle que não existe, lê: a Layout2 não é lida, avisa, e
// a Layout1 fica. O bloco do papel dela vira folha com o nome do bloco.
#[test]
fn layout_sem_bloco_avisa() {
    let bruto = String::from_utf8(bytes_de("autocad-2020-cad14-r2018.dxf")).unwrap();
    let mut linhas: Vec<String> = bruto.split_inclusive('\n').map(str::to_owned).collect();
    let mut trocou = false;
    for k in 0..linhas.len().saturating_sub(3) {
        if linhas[k].trim() == "AcDbLayout" && linhas[k + 2].trim() == "Layout2" {
            let mut j = k + 3;
            while j < linhas.len() - 1 && linhas[j].trim() != "330" {
                j += 2;
            }
            assert!(j < linhas.len() - 1, "330 da Layout2");
            let fim = if linhas[j + 1].ends_with("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            linhas[j + 1] = format!("FFFFF{fim}");
            trocou = true;
            break;
        }
    }
    assert!(trocou, "achou a Layout2");
    let l = ler_dxf(linhas.concat().as_bytes()).unwrap();
    let d = &l.documento;
    assert_eq!(d.folhas[0].nome, "Layout1", "Layout1 lida");
    // O bloco do papel que era da Layout2 fica sem LAYOUT: vai para uma folha com o nome do bloco.
    assert!(
        d.folhas.iter().all(|f| f.nome != "Layout2"),
        "Layout2 não lida"
    );
    let avisos = texto_dos_avisos(&l.avisos);
    assert!(avisos.contains("sem bloco do papel"), "aviso: {avisos}");
    assert!(avisos.contains("\"Layout2\""), "aviso com o nome: {avisos}");
}

// Pascal: TTesteDxf.IdaEVoltaFolhas
// Gravar e ler de novo: as mesmas folhas e janelas; gravar outra vez dá os mesmos bytes.
#[test]
fn ida_e_volta_folhas() {
    let b1 = gravar(&doc("autocad-2020-cad14-r2018.dxf"));
    assert!(
        String::from_utf8_lossy(&b1).contains("*Paper_Space0"),
        "segunda folha num bloco"
    );
    let l2 = ler_dxf(&b1).unwrap();
    conferir_cad14(&l2.documento, &l2.avisos);
    let b2 = gravar(&l2.documento);
    assert!(b1 == b2, "gravação estável");
}

/// Folha montada pelo programa: uma janela 1/10, um nome repetido e uma janela no modelo.
fn documento_folha_do_programa() -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
        fim: Vetor3D::novo(1000.0, 500.0, 0.0),
        ..Linha::default()
    })));
    let mut f = Folha::nova("Planta");
    f.entidades.push(Entidade2D::nova(Forma2D::Janela(Janela {
        centro: Vetor3D::novo(100.0, 80.0, 0.0),
        largura: 150.0,
        altura: 100.0,
        numero: 2,
        centro_vista: Vetor3D::novo(500.0, 250.0, 0.0),
        altura_vista: 1000.0,
        ..Janela::default()
    })));
    d.folhas.push(f);
    d.folhas.push(Folha::nova("Planta")); // nome repetido: vira outro na gravação
    d.folha_ativa = Some(0);
    d.modelo
        .push(Entidade2D::nova(Forma2D::Janela(Janela::default()))); // janela no modelo: não é gravada
    d
}

// Pascal: TTesteDxf.FolhaCriadaNoPrograma
#[test]
fn folha_criada_no_programa() {
    let d = documento_folha_do_programa();
    let g = gravar_dxf(&d).unwrap();
    let avisos = texto_dos_avisos(&g.avisos);
    assert!(
        avisos.contains("nome vazio ou repetido"),
        "aviso do nome: {avisos}"
    );
    assert!(
        avisos.contains("janela só existe numa folha"),
        "aviso da janela no modelo: {avisos}"
    );
    // O documento dado não muda (no original o gravador mexia no documento; aqui ele trabalha
    // numa cópia): não ganha a janela 1 nem perde a janela do modelo.
    assert!(
        d.folhas[0].janela_da_folha().is_none(),
        "documento não ganha a janela 1"
    );
    assert_eq!(d.folhas[0].entidades.len(), 1, "folha com a janela dela só");
    assert_eq!(d.folhas[1].nome, "Planta");
    assert_eq!(d.modelo.len(), 2);

    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert_eq!(v.folhas.len(), 2, "folhas");
    assert_eq!(v.folhas[0].nome, "Planta");
    assert_eq!(v.folhas[1].nome, "Layout2");
    assert_eq!(v.modelo.len(), 1, "modelo só com a linha");
    let j = janela_numero(&v.folhas[0], 2).expect("janela voltou");
    perto(100.0, j.centro.x, 1e-9);
    perto(150.0, j.largura, 1e-9);
    perto(500.0, j.centro_vista.x, 1e-9);
    perto(0.1, j.escala(), 1e-12);
    // A gravação pôs a janela 1 (a vista da folha), que o AutoCAD exige.
    assert!(v.folhas[0].janela_da_folha().is_some(), "janela 1 gravada");
    assert_eq!(v.folhas[1].entidades.len(), 0, "folha vazia sem janela 1");
}

// Pascal: TTesteDxf.DocumentoSemFolhaGravaLayout1
#[test]
fn documento_sem_folha_grava_layout1() {
    let b = gravar(&Documento2D::novo());
    let texto = String::from_utf8_lossy(&b);
    assert!(texto.contains("Layout1"), "Layout1");
    assert!(!texto.contains("*Paper_Space0"), "sem segunda folha");
    let v = ler_dxf(&b).unwrap().documento;
    assert_eq!(v.folhas.len(), 1, "volta com a folha vazia");
    assert_eq!(v.folhas[0].entidades.len(), 0);
    assert!(gravar(&v) == b, "gravar de novo dá o mesmo");
}

// Pascal: TTesteDxf.GravaExemplosParaOAutoCad
// No original grava os exemplos em `bin\exemplos` para a auditoria manual no AutoCAD. Aqui fica
// a parte que vale como teste: o utilitário de ida e volta por caminho, com o arquivo de avisos,
// inclusive para entrada que não existe. A auditoria automática dos DXF gravados é o
// `tests/auditar_ezdxf.py` (ver o CI).
#[test]
fn grava_exemplos_para_o_autocad() {
    let pasta_saida = std::env::temp_dir().join(format!("cad2d-exemplos-{}", std::process::id()));
    std::fs::create_dir_all(&pasta_saida).unwrap();
    cad2d::dxf::gravar_dxf_em_arquivo(&documento_exemplo(), &pasta_saida.join("cad1-exemplo.dxf"))
        .unwrap();
    for (entrada, saida) in [
        ("autocad-2020-r2018.dxf", "cad1-ida-volta-r2018.dxf"),
        ("autocad-2020-r2000.dxf", "cad1-ida-volta-r2000.dxf"),
        ("autocad-2020-cad2-r2018.dxf", "cad2-ida-volta-r2018.dxf"),
        ("autocad-2020-cad14-r2018.dxf", "cad14-ida-volta-r2018.dxf"),
        ("autocad-2020-cad17-r2000.dxf", "cad17-ida-volta-r2000.dxf"),
    ] {
        dxf_ida_e_volta(&pasta().join(entrada), &pasta_saida.join(saida)).unwrap();
        assert!(pasta_saida.join(saida).exists());
        assert!(pasta_saida.join(format!("{saida}.avisos.txt")).exists());
    }
    cad2d::dxf::gravar_dxf_em_arquivo(
        &documento_folha_do_programa(),
        &pasta_saida.join("cad14-folha-do-programa.dxf"),
    )
    .unwrap();
    // Entrada inexistente: erro, mas o arquivo de avisos leva o motivo.
    let nada = pasta_saida.join("cad1-nada.dxf");
    assert!(dxf_ida_e_volta(&pasta().join("nao-existe.dxf"), &nada).is_err());
    let avisos = std::fs::read_to_string(pasta_saida.join("cad1-nada.dxf.avisos.txt")).unwrap();
    assert!(avisos.contains("ERRO:"), "{avisos}");
    let _ = std::fs::remove_dir_all(&pasta_saida);
}

/// cad17 (`gerar-autocad-cad17.scr`), Layout1: janela 2 com a camada CONGELA congelada só nela;
/// 3 normal; 4 recortada por polilinha com arco; 5 por círculo; 6 girada 30 graus; 7 girada 315
/// (DVIEW TW -45). Valores lidos do próprio arquivo do AutoCAD.
fn conferir_cad17(d: &Documento2D, avisos: &[String]) {
    let f = d
        .folhas
        .iter()
        .find(|f| f.nome == "Layout1")
        .expect("Layout1");
    let achar_na_folha = |id: modelo::Id<Entidade2D>| f.entidades.iter().find(|e| e.id == id);
    let j = janela_numero(f, 2).expect("janela 2");
    assert_eq!(j.camadas_congeladas, ["CONGELA"], "congeladas na janela 2");
    assert!(j.contorno.is_none(), "janela 2 sem contorno");
    assert!(
        !d.camada("CONGELA").unwrap().congelada,
        "CONGELA não congelada no documento"
    );
    let j = janela_numero(f, 3).unwrap();
    assert!(j.camadas_congeladas.is_empty(), "janela 3 sem congeladas");
    assert!(j.contorno.is_none(), "janela 3 sem contorno");
    let j = janela_numero(f, 4).unwrap();
    let c = achar_na_folha(j.contorno.expect("contorno da janela 4")).expect("contorno na folha");
    let p = polilinha(c);
    assert_eq!(p.vertices.len(), 4, "vértices");
    perto(1.0, p.vertices[1].bojo, 1e-9);
    assert_eq!(c.comuns.camada, "CONTORNO");
    perto(107.5, j.centro.x, 1e-9);
    perto(195.0, j.largura, 1e-9);
    let j = janela_numero(f, 5).unwrap();
    let c = achar_na_folha(j.contorno.expect("contorno da janela 5")).unwrap();
    let ci = circulo(c);
    perto(65.0, ci.raio, 1e-9);
    perto(290.0, ci.centro.x, 1e-9);
    let j = janela_numero(f, 6).unwrap();
    perto(30.0, j.giro, 1e-9);
    perto(1000.0, j.alvo.x, 1e-9);
    let j = janela_numero(f, 7).unwrap();
    perto(315.0, j.giro, 1e-9);
    perto(353.5533905932739, j.centro_vista.x, 1e-9);
    perto(-70.71067811865487, j.centro_vista.y, 1e-9);
    assert!(
        !texto_dos_avisos(avisos).contains("Janela do papel"),
        "sem aviso de janela: {avisos:?}"
    );
}

// Pascal: TTesteDxf.LeJanelasCad17R2018
#[test]
fn le_janelas_cad17_r2018() {
    let l = ler("autocad-2020-cad17-r2018.dxf");
    conferir_cad17(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.LeJanelasCad17R2000
#[test]
fn le_janelas_cad17_r2000() {
    let l = ler("autocad-2020-cad17-r2000.dxf");
    conferir_cad17(&l.documento, &l.avisos);
}

// Pascal: TTesteDxf.IdaEVoltaJanelasCad17
// Gravar (R2000: 341 com o handle da camada, 340 com o novo handle do contorno) e ler de novo:
// o mesmo congelamento, contorno e giro; gravar outra vez dá os mesmos bytes.
#[test]
fn ida_e_volta_janelas_cad17() {
    for arq in [
        "autocad-2020-cad17-r2018.dxf",
        "autocad-2020-cad17-r2000.dxf",
    ] {
        let b1 = gravar(&doc(arq));
        let t1 = String::from_utf8_lossy(&b1).into_owned();
        assert!(t1.contains("\n341\r\n"), "341 gravado");
        assert!(t1.contains("885312"), "recorte (90 = 885312)");
        let l2 = ler_dxf(&b1).unwrap();
        conferir_cad17(&l2.documento, &l2.avisos);
        let b2 = gravar(&l2.documento);
        assert!(b1 == b2, "gravação estável {arq}");
    }
}

// Pascal: TTesteDxf.JanelaComContornoForaDaFolhaGravaRetangulo
// Contorno que saiu da folha (ou de tipo que não recorta): a janela grava sem 340 e sem o bit
// 65536 do 90, e lê de volta sem contorno.
#[test]
fn janela_com_contorno_fora_da_folha_grava_retangulo() {
    let mut d = doc("autocad-2020-cad17-r2018.dxf");
    let id = janela_numero(&d.folhas[0], 5)
        .unwrap()
        .contorno
        .expect("contorno da 5");
    d.folhas[0].entidades.retain(|e| e.id != id);
    let b = gravar(&d);
    assert!(
        String::from_utf8_lossy(&b).contains("885312"),
        "a janela 4 ainda recorta"
    );
    let v = ler_dxf(&b).unwrap().documento;
    assert!(
        janela_numero(&v.folhas[0], 5).unwrap().contorno.is_none(),
        "janela 5 sem contorno"
    );
    assert!(
        janela_numero(&v.folhas[0], 4).unwrap().contorno.is_some(),
        "janela 4 com contorno"
    );
}

// Pascal: TTesteDxf.AvisoDoContornoDiferenciaOMotivo
// Aviso certo na leitura: contorno (340) que não existe na folha x contorno que existe mas não é
// polilinha nem círculo (aqui, a própria janela 1). Troca o 340 de uma janela no texto gravado.
#[test]
fn aviso_do_contorno_diferencia_o_motivo() {
    let texto = String::from_utf8(gravar(&doc("autocad-2020-cad17-r2018.dxf"))).unwrap();
    for caso in 0..2 {
        let mut l: Vec<String> = texto.split("\r\n").map(str::to_owned).collect();
        // Handle da primeira VIEWPORT (a janela 1) e o primeiro 340 dentro de uma VIEWPORT.
        let mut h_janela1 = String::new();
        let mut n340 = None;
        let mut i = 0;
        while i + 1 < l.len() {
            if l[i].trim() == "0" && l[i + 1].trim() == "VIEWPORT" {
                let mut j = i + 2;
                while j + 1 < l.len() && l[j].trim() != "0" {
                    if l[j].trim() == "5" && h_janela1.is_empty() {
                        h_janela1 = l[j + 1].trim().to_owned();
                    }
                    if l[j].trim() == "340" && n340.is_none() {
                        n340 = Some(j + 1);
                    }
                    j += 2;
                }
            }
            i += 2;
        }
        let n340 = n340.expect("um contorno");
        assert!(!h_janela1.is_empty(), "achou a janela 1");
        l[n340] = if caso == 0 {
            "FFFFFE".to_owned()
        } else {
            h_janela1
        };
        let v = ler_dxf(l.join("\r\n").as_bytes()).unwrap();
        let avisos = texto_dos_avisos(&v.avisos);
        if caso == 0 {
            assert!(
                avisos.contains("não foi encontrado"),
                "não encontrado: {avisos}"
            );
            assert!(
                !avisos.contains("nem círculo"),
                "sem o outro aviso: {avisos}"
            );
        } else {
            assert!(
                avisos.contains("nem círculo"),
                "não é polilinha nem círculo: {avisos}"
            );
            assert!(
                !avisos.contains("não foi encontrado"),
                "sem o outro aviso: {avisos}"
            );
        }
    }
}

// Extra (etapa 1): a janela dada a uma folha só vale nela; o contorno guarda o `Id`.
#[test]
fn contorno_da_janela_e_um_id_da_mesma_folha() {
    let d = doc("autocad-2020-cad17-r2018.dxf");
    let f = &d.folhas[0];
    for e in &f.entidades {
        if let Forma2D::Janela(j) = &e.forma
            && let Some(c) = j.contorno
        {
            assert!(
                f.entidades.iter().any(|x| x.id == c),
                "contorno fora da folha"
            );
        }
    }
    // Sem uso de `CotaExt`: só confere que o trait está exportado.
    let mut c = cad2d::documento::Cota::default();
    c.mudar_texto("x");
    assert!(c.desatualizada);
}
