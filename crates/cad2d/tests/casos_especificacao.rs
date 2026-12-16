//! Os casos A1 a A14 e C1 a C7 da especificação de comportamento (seção 12), um teste por caso.
//!
//! A especificação é um texto de comportamento observável; nada aqui vem de código de terceiros.
//! Cada DXF é montado no próprio teste (texto mínimo, uma linha por grupo, `código valor`) ou
//! fica em `tests/dxf/casos/`.

mod comum;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use cad2d::auditoria::{TipoProblema, auditar, consertar};
use cad2d::documento::{
    Bloco, Cota, DefinicaoAtributo, Documento2D, Entidade2D, EstiloTexto, Forma2D, Insercao,
    LigacaoCota, Linha, Texto,
};
use cad2d::dxf::{ler_dxf_de_arquivo_com, texto::numero_dxf};
use cad2d::{
    ErroDxf, OpcoesLeitura, Sobrescrever, gravar_dxf, gravar_dxf_arquivo, ler_dxf, ler_dxf_com,
};
use comum::*;
use modelo::{Desenho2D, DonoDesenho, Historico, Projeto};

/// Monta o DXF a partir de linhas `código valor` (o valor pode faltar: valor vazio). Linhas em
/// branco e as que começam com `#` são ignoradas.
fn dxf(texto: &str) -> Vec<u8> {
    let mut s = String::new();
    for l in texto.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let (codigo, valor) = l.split_once(' ').unwrap_or((l, ""));
        s.push_str(&format!("{codigo:>3}\n{}\n", valor.trim()));
    }
    s.into_bytes()
}

/// DXF com só a seção ENTITIES.
fn dxf_entidades(entidades: &str) -> Vec<u8> {
    dxf(&format!(
        "0 SECTION\n2 ENTITIES\n{entidades}\n0 ENDSEC\n0 EOF\n"
    ))
}

/// Um DXF de `tests/dxf/casos/`.
fn caso(nome: &str) -> Vec<u8> {
    let caminho = pasta().join("casos").join(nome);
    std::fs::read(&caminho).unwrap_or_else(|e| panic!("{}: {e}", caminho.display()))
}

fn avisos_juntos(avisos: &[String]) -> String {
    avisos.join("\n")
}

/// Os grupos (código, valor) do arquivo gravado.
fn pares_de(bytes: &[u8]) -> Vec<(i32, String)> {
    let linhas = linhas_de(bytes);
    linhas
        .chunks(2)
        .filter(|c| c.len() == 2)
        .filter_map(|c| Some((c[0].trim().parse().ok()?, c[1].clone())))
        .collect()
}

/// Os grupos do registro (`0 <tipo>` até o próximo `0`) cujo grupo `chave` vale `valor`.
fn registro_com<'a>(
    pares: &'a [(i32, String)],
    tipo: &str,
    chave: i32,
    valor: &str,
) -> Option<&'a [(i32, String)]> {
    let mut i = 0;
    while i < pares.len() {
        if pares[i].0 == 0 && pares[i].1 == tipo {
            let mut f = i + 1;
            while f < pares.len() && pares[f].0 != 0 {
                f += 1;
            }
            let reg = &pares[i + 1..f];
            if reg.iter().any(|p| p.0 == chave && p.1 == valor) {
                return Some(reg);
            }
            i = f;
        } else {
            i += 1;
        }
    }
    None
}

fn primeiro(reg: &[(i32, String)], codigo: i32) -> Option<&str> {
    reg.iter().find(|p| p.0 == codigo).map(|p| p.1.as_str())
}

// ---------------------------------------------------------------------------------------
// A1: POLYLINE 2D antiga
// ---------------------------------------------------------------------------------------

const POLILINHA_ANTIGA: &str = "
0 POLYLINE
8 0
66 1
10 0
20 0
30 7.5
70 1
0 VERTEX
8 0
10 0
20 0
0 VERTEX
8 0
10 100
20 0
42 0.5
40 2
41 3
0 VERTEX
8 0
10 100
20 80
0 VERTEX
8 0
10 0
20 80
0 SEQEND
8 0
";

// Caso A1 da especificação de comportamento
#[test]
fn caso_a1_polilinha_2d_antiga_vira_polilinha_leve() {
    // O arquivo de `tests/dxf/casos` é o mesmo texto de `POLILINHA_ANTIGA`.
    assert_eq!(
        caso("a1-polilinha-antiga.dxf"),
        dxf_entidades(POLILINHA_ANTIGA)
    );
    let l = ler_dxf(&caso("a1-polilinha-antiga.dxf")).unwrap();
    assert_eq!(l.documento.modelo.len(), 1);
    assert_eq!(l.documento.modelo[0].nome_dxf(), "LWPOLYLINE");
    let p = polilinha(&l.documento.modelo[0]);
    assert_eq!(p.vertices.len(), 4, "4 vértices");
    assert!(p.fechada, "bit 1 do grupo 70 = fechada");
    perto(7.5, p.elevacao, TOL);
    perto(0.0, p.vertices[0].bojo, TOL);
    perto(0.5, p.vertices[1].bojo, TOL);
    perto(2.0, p.vertices[1].largura_inicio, TOL);
    perto(3.0, p.vertices[1].largura_fim, TOL);
    perto(100.0, p.vertices[2].x, TOL);
    perto(80.0, p.vertices[3].y, TOL);
    assert!(
        !avisos_juntos(&l.avisos).contains("POLYLINE"),
        "lida, sem aviso: {:?}",
        l.avisos
    );

    // Aberta (sem o bit 1) e sem larguras: o 40 e o 41 da polilinha valem para os vértices sem
    // largura própria.
    let aberta = POLILINHA_ANTIGA
        .replace("70 1", "70 0")
        .replace("30 7.5", "30 0\n40 1.5\n41 1.5");
    let l = ler_dxf(&dxf_entidades(&aberta)).unwrap();
    let p = polilinha(&l.documento.modelo[0]);
    assert!(!p.fechada, "aberta");
    perto(1.5, p.vertices[0].largura_inicio, TOL);
    perto(2.0, p.vertices[1].largura_inicio, TOL);

    // Ida e volta: grava como LWPOLYLINE com os mesmos vértices.
    let l = ler_dxf(&dxf_entidades(POLILINHA_ANTIGA)).unwrap();
    let v = volta(&l.documento);
    assert_eq!(v.documento.modelo.len(), 1);
    assert_eq!(
        polilinha(&v.documento.modelo[0]),
        polilinha(&l.documento.modelo[0])
    );
    // No papel e em bloco também (a leitura é a mesma).
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
}

// Caso A1 (complemento): o que não é polilinha 2D simples continua não lido, com aviso.
#[test]
fn caso_a1_polilinha_3d_malha_e_ajuste_continuam_nao_lidas() {
    let tres_d = "
0 POLYLINE
8 0
66 1
70 8
0 VERTEX
8 0
10 0
20 0
30 0
70 32
0 VERTEX
8 0
10 5
20 5
30 5
70 32
0 SEQEND
8 0
";
    let malha = "
0 POLYLINE
8 0
66 1
70 16
71 2
72 2
0 VERTEX
8 0
10 0
20 0
70 64
0 SEQEND
8 0
";
    let ajuste_de_curva = "
0 POLYLINE
8 0
66 1
70 2
0 VERTEX
8 0
10 0
20 0
70 0
0 VERTEX
8 0
10 5
20 5
70 1
0 SEQEND
8 0
";
    let vertice_de_spline = "
0 POLYLINE
8 0
66 1
70 0
0 VERTEX
8 0
10 0
20 0
70 8
0 SEQEND
8 0
";
    let todas = format!(
        "{tres_d}{malha}{ajuste_de_curva}{vertice_de_spline}0 LINE\n8 0\n11 9\n{POLILINHA_ANTIGA}"
    );
    let l = ler_dxf(&dxf_entidades(&todas)).unwrap();
    // A linha e a polilinha 2D simples foram lidas; as outras quatro não.
    assert_eq!(l.documento.modelo.len(), 2, "{:?}", l.documento.modelo);
    assert_eq!(contar(&l.documento.modelo, "LINE"), 1);
    assert_eq!(contar(&l.documento.modelo, "LWPOLYLINE"), 1);
    let avisos = avisos_juntos(&l.avisos);
    assert!(avisos.contains("POLYLINE: 4"), "aviso: {avisos}");
}

// ---------------------------------------------------------------------------------------
// A2: booleano 290 a 299
// ---------------------------------------------------------------------------------------

// Caso A2 da especificação de comportamento
#[test]
fn caso_a2_booleano_290_volta_verdadeiro() {
    // Entidade guardada (SPLINE) com booleanos escritos de formas diferentes: lidos como
    // booleano, voltam "1" e "0". O HELIX (não existe no R2000) é avisado e não é lido.
    let texto = "
0 SPLINE
8 0
100 AcDbEntity
100 AcDbSpline
70 8
71 3
290 1
291  1.0
292 0
293 true
0 HELIX
8 0
290 1
";
    let l = ler_dxf(&dxf_entidades(texto)).unwrap();
    assert_eq!(l.documento.modelo.len(), 1, "só a SPLINE");
    let Forma2D::Guardada { tipo, grupos } = &l.documento.modelo[0].forma else {
        panic!("não é guardada");
    };
    assert_eq!(tipo, "SPLINE");
    let bool_de = |cod: i32| {
        grupos
            .iter()
            .find(|g| g.codigo == cod)
            .map(|g| g.valor.as_str())
    };
    assert_eq!(bool_de(290), Some("1"), "290 = 1 volta verdadeiro");
    assert_eq!(bool_de(291), Some("1"), "1.0 também é verdadeiro");
    assert_eq!(bool_de(292), Some("0"));
    assert_eq!(
        bool_de(293),
        Some("true"),
        "o que não é número fica como veio"
    );
    let avisos = avisos_juntos(&l.avisos);
    assert!(avisos.contains("HELIX: 1"), "HELIX avisado: {avisos}");

    // Ida e volta: os mesmos grupos.
    let v = volta(&l.documento);
    let Forma2D::Guardada { grupos: g2, .. } = &v.documento.modelo[0].forma else {
        panic!("não é guardada");
    };
    assert_eq!(g2, grupos);
    // Só leitura e gravação do que está lá: o arquivo gravado leva o 290 com 1.
    let pares = pares_de(&gravar(&l.documento));
    assert!(pares.iter().any(|p| p.0 == 290 && p.1 == "1"));

    // Campo booleano do documento: o 290 da camada é o "imprime".
    let camadas = "
0 SECTION
2 TABLES
0 TABLE
2 LAYER
0 LAYER
2 SIM
70 0
290 1
0 LAYER
2 NAO
70 0
290 0
0 LAYER
2 PADRAO
70 0
0 ENDTAB
0 ENDSEC
0 EOF
";
    let d = ler_dxf(&dxf(camadas)).unwrap().documento;
    assert!(d.camada("SIM").unwrap().imprime, "290 = 1: imprime");
    assert!(!d.camada("NAO").unwrap().imprime, "290 = 0: não imprime");
    assert!(d.camada("PADRAO").unwrap().imprime, "sem o grupo: imprime");
    let v = volta(&d).documento;
    assert!(v.camada("SIM").unwrap().imprime);
    assert!(!v.camada("NAO").unwrap().imprime);
}

// ---------------------------------------------------------------------------------------
// A3: inclinação do estilo de texto
// ---------------------------------------------------------------------------------------

// Caso A3 da especificação de comportamento
#[test]
fn caso_a3_inclinacao_do_estilo_vai_em_graus() {
    let mut d = Documento2D::novo();
    let mut e = EstiloTexto::novo("ITALICO");
    e.inclinacao = 15.0;
    d.estilos_texto.push(e);

    let bytes = gravar(&d);
    let pares = pares_de(&bytes);
    let reg = registro_com(&pares, "STYLE", 2, "ITALICO").expect("registro do estilo");
    let g50 = primeiro(reg, 50).expect("grupo 50");
    assert_eq!(g50, "15.0", "o grupo 50 sai em graus, não em radianos");
    assert_eq!(numero_dxf(15.0).unwrap(), "15.0");

    let lido = ler_dxf(&bytes).unwrap().documento;
    perto(15.0, lido.estilo_texto("ITALICO").unwrap().inclinacao, 0.0);

    // Gravar e ler várias vezes não acumula: o valor e os bytes não mudam.
    let mut atual = lido;
    let mut anterior = bytes;
    for _ in 0..5 {
        let b = gravar(&atual);
        assert_eq!(b, anterior, "ponto fixo");
        atual = ler_dxf(&b).unwrap().documento;
        perto(15.0, atual.estilo_texto("ITALICO").unwrap().inclinacao, 0.0);
        anterior = b;
    }
}

// ---------------------------------------------------------------------------------------
// A4, A5 e A9: fora da etapa 1 (avisados, não derrubam a leitura)
// ---------------------------------------------------------------------------------------

/// Entidade que a etapa 1 não lê: aviso com o tipo e a quantidade, e as vizinhas são lidas.
fn conferir_nao_lida(tipos: &[&str]) {
    let mut texto = String::from("0 LINE\n8 0\n11 1\n");
    for t in tipos {
        texto.push_str(&format!(
            "0 {t}\n8 0\n10 5\n20 5\n50 0.5\n211 1\n212 2\n213 3\n340 1F\n"
        ));
    }
    texto.push_str("0 CIRCLE\n8 0\n40 3\n");
    let l = ler_dxf(&dxf_entidades(&texto)).unwrap();
    assert_eq!(l.documento.modelo.len(), 2, "o resto do arquivo é lido");
    assert_eq!(contar(&l.documento.modelo, "LINE"), 1);
    assert_eq!(contar(&l.documento.modelo, "CIRCLE"), 1);
    let avisos = avisos_juntos(&l.avisos);
    assert!(avisos.contains("Entidades não lidas"), "{avisos}");
    for t in tipos {
        assert!(avisos.contains(&format!("{t}: 1")), "{t} avisado: {avisos}");
    }
    // Regravar o que foi lido não traz a entidade de volta nem dá erro.
    let v = volta(&l.documento);
    assert_eq!(v.documento.modelo.len(), 2);
    assert!(v.avisos.is_empty());
}

// Caso A4 da especificação de comportamento: camada de fundo (underlay). Fora da etapa 1; a
// rotação (graus no DXF, sem acúmulo) é do depois do MVP.
#[test]
fn caso_a4_camada_de_fundo_e_avisada_e_nao_derruba_a_leitura() {
    conferir_nao_lida(&["PDFUNDERLAY", "DWFUNDERLAY", "DGNUNDERLAY"]);
}

// Caso A5 da especificação de comportamento: chamada (LEADER) com direção horizontal, os dois
// deslocamentos (grupos 211, 212 e 213) e a ligação ao texto (grupo 340). Feito na etapa 2,
// parte B: `Forma2D::Chamada`.
const CHAMADA_COM_TEXTO: &str = "
0 LEADER
5 2B
8 0
100 AcDbLeader
3 Standard
71 1
72 0
73 0
74 1
75 1
40 2.5
41 12.25
76 3
10 0
20 0
30 0
10 20
20 15
30 0
10 35
20 15
30 0
77 3
340 2A
210 0
220 0
230 1
211 -1
221 0
231 0
212 4.5
222 -2
232 0
213 5.25
223 1.5
233 0
0 MTEXT
5 2A
8 0
100 AcDbMText
10 36
20 15
30 0
40 2.5
71 1
1 Nota
";

fn chamada_do(l: &[Entidade2D]) -> &cad2d::documento::Chamada {
    match &l.iter().find(|e| e.nome_dxf() == "LEADER").unwrap().forma {
        Forma2D::Chamada(c) => c,
        _ => unreachable!(),
    }
}

#[test]
fn caso_a5_chamada_volta_com_os_vetores_e_a_ligacao_ao_texto() {
    let l = ler_dxf(&dxf_entidades(CHAMADA_COM_TEXTO)).unwrap();
    assert!(l.avisos.is_empty(), "{:?}", l.avisos);
    let m = &l.documento.modelo;
    assert_eq!(m.len(), 2);
    let texto = m.iter().find(|e| e.nome_dxf() == "MTEXT").unwrap();
    let c = chamada_do(m);
    assert_eq!(c.vertices.len(), 3);
    assert_eq!((c.vertices[2].x, c.vertices[2].y), (35.0, 15.0));
    assert_eq!(
        c.anotacao,
        Some(texto.id),
        "a ligação (340) vira o Id do texto"
    );
    assert_eq!(
        (c.direcao_horizontal.x, c.direcao_horizontal.y),
        (-1.0, 0.0)
    );
    assert_eq!(
        (c.deslocamento_do_bloco.x, c.deslocamento_do_bloco.y),
        (4.5, -2.0)
    );
    assert_eq!(
        (c.deslocamento_da_anotacao.x, c.deslocamento_da_anotacao.y),
        (5.25, 1.5)
    );
    assert!(c.seta && c.com_gancho);
    assert_eq!(
        (c.tipo_anotacao, c.direcao_gancho, c.cor_da_chamada),
        (0, 1, 3)
    );
    assert_eq!((c.altura_anotacao, c.largura_anotacao), (2.5, 12.25));

    // Ida e volta: os três vetores e a ligação voltam iguais (com o Id novo do texto).
    let g = gravar_dxf(&l.documento).unwrap();
    assert!(g.avisos.is_empty(), "{:?}", g.avisos);
    let v = ler_dxf(&g.bytes).unwrap();
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let vm = &v.documento.modelo;
    let vtexto = vm.iter().find(|e| e.nome_dxf() == "MTEXT").unwrap();
    let vc = chamada_do(vm);
    assert_eq!(vc.anotacao, Some(vtexto.id));
    let mut esperado = c.clone();
    esperado.anotacao = vc.anotacao;
    assert_eq!(*vc, esperado);
    // A normal vai na extrusão comum, e o texto lista a chamada entre os reatores (330).
    let pares = pares_de(&g.bytes);
    let reg = registro_com(&pares, "LEADER", 100, "AcDbLeader").expect("LEADER gravada");
    assert_eq!(primeiro(reg, 76), Some("3"));
    let h_anotacao = primeiro(reg, 340).expect("340 gravado");
    let reg_texto = registro_com(&pares, "MTEXT", 5, h_anotacao).expect("MTEXT com o handle");
    let h_chamada = primeiro(reg, 5).unwrap();
    assert!(
        reg_texto.iter().any(|p| p.0 == 330 && p.1 == h_chamada),
        "o texto tem a chamada como reator"
    );
    // Segunda volta: os mesmos bytes.
    assert_eq!(gravar_dxf(&v.documento).unwrap().bytes, g.bytes);
}

#[test]
fn caso_a5_chamada_sem_anotacao_ou_com_anotacao_que_nao_existe() {
    // Sem 340: sem ligação. Com 340 para um handle que não existe: sem ligação e com aviso.
    let sem = ler_dxf(&dxf_entidades(
        "0 LEADER\n8 0\n100 AcDbLeader\n76 2\n10 0\n20 0\n30 0\n10 5\n20 5\n30 0",
    ))
    .unwrap();
    assert!(sem.avisos.is_empty(), "{:?}", sem.avisos);
    let c = chamada_do(&sem.documento.modelo);
    assert_eq!(c.anotacao, None);
    assert_eq!(c.vertices.len(), 2);
    assert_eq!(c.direcao_horizontal.x, 1.0, "padrão (1, 0, 0)");

    let solta = ler_dxf(&dxf_entidades(
        "0 LEADER\n8 0\n100 AcDbLeader\n76 1\n10 0\n20 0\n30 0\n340 FFFF",
    ))
    .unwrap();
    assert_eq!(chamada_do(&solta.documento.modelo).anotacao, None);
    assert!(
        avisos_juntos(&solta.avisos).contains("chamada(s) (LEADER) ficaram sem a anotação"),
        "{:?}",
        solta.avisos
    );

    // Gravar uma chamada ligada a uma entidade que não está na lista: sai sem o 340, com aviso.
    let mut doc = ler_dxf(&dxf_entidades(CHAMADA_COM_TEXTO))
        .unwrap()
        .documento;
    doc.modelo.retain(|e| e.nome_dxf() == "LEADER");
    let g = gravar_dxf(&doc).unwrap();
    assert!(avisos_juntos(&g.avisos).contains("anotação que não está na mesma lista"));
    let pares = pares_de(&g.bytes);
    let reg = registro_com(&pares, "LEADER", 100, "AcDbLeader").unwrap();
    assert_eq!(primeiro(reg, 340), None);
}

// Revisão do PR 32, achado I1: o DXF exige pelo menos 2 vértices numa LEADER (o ezdxf apaga a
// entidade: "Deleted entity LEADER with invalid vertex count", e o AUDIT do AutoCAD a acusa).
// Decisão: ler com aviso, gravar só as válidas e dizer quais ficaram de fora. O arquivo
// `a5-leader-com-0-1-e-2-vertices.dxf` também passa pelo `gravar_referencias` e pela auditoria
// do ezdxf no CI.
#[test]
fn caso_a5_chamada_com_menos_de_2_vertices_e_lida_com_aviso_e_nao_e_gravada() {
    let l = ler_dxf(&caso("a5-leader-com-0-1-e-2-vertices.dxf")).unwrap();
    assert_eq!(
        contar(&l.documento.modelo, "LEADER"),
        3,
        "as três são lidas"
    );
    let avisos = avisos_juntos(&l.avisos);
    assert!(avisos.contains("LEADER com 0 vértice(s)"), "{avisos}");
    assert!(avisos.contains("LEADER com 1 vértice(s)"), "{avisos}");
    assert!(!avisos.contains("LEADER com 2 vértice"), "{avisos}");

    let g = gravar_dxf(&l.documento).unwrap();
    let gravados = avisos_juntos(&g.avisos);
    assert!(
        gravados.contains("com 0 vértice(s) não gravada"),
        "{gravados}"
    );
    assert!(
        gravados.contains("com 1 vértice(s) não gravada"),
        "{gravados}"
    );
    // Só a válida sai, e ela volta inteira, sem aviso, com bytes estáveis.
    let pares = pares_de(&g.bytes);
    assert_eq!(
        pares.iter().filter(|p| p.0 == 0 && p.1 == "LEADER").count(),
        1
    );
    let volta = ler_dxf(&g.bytes).unwrap();
    assert!(volta.avisos.is_empty(), "{:?}", volta.avisos);
    let c = chamada_do(&volta.documento.modelo);
    assert_eq!(c.vertices.len(), 2);
    let g2 = gravar_dxf(&volta.documento).unwrap();
    assert!(g2.avisos.is_empty(), "{:?}", g2.avisos);
    assert_eq!(g.bytes, g2.bytes);

    // O mesmo pela API (documento montado à mão, sem passar pela leitura).
    let mut d = Documento2D::novo();
    for n in [0usize, 1, 2, 3] {
        let c = cad2d::documento::Chamada {
            vertices: (0..n).map(|k| v3(10.0 * k as f64, 0.0)).collect(),
            ..Default::default()
        };
        d.modelo.push(Entidade2D::nova(Forma2D::Chamada(c)));
    }
    let g = gravar_dxf(&d).unwrap();
    assert_eq!(g.avisos.len(), 2, "{:?}", g.avisos);
    let volta = ler_dxf(&g.bytes).unwrap();
    assert_eq!(contar(&volta.documento.modelo, "LEADER"), 2);
}

// Revisão do PR 32, achado M3: a ligação da chamada à anotação (340) não era tratada como a das
// cotas. `soltar_ligacoes` (chamada quando a anotação sai da lista) não a soltava, a auditoria
// não a conhecia (a gravação limpava, mas o `.axarq` guardava o `Id` pendurado) e o aviso da
// chamada ligada a si mesma dizia "anotação que não está na mesma lista".
fn chamada_ligada_a(
    d: &mut Documento2D,
    alvo: Option<modelo::Id<Entidade2D>>,
) -> modelo::Id<Entidade2D> {
    let c = cad2d::documento::Chamada {
        vertices: vec![v3(0.0, 0.0), v3(10.0, 10.0)],
        anotacao: alvo,
        ..Default::default()
    };
    let e = Entidade2D::nova(Forma2D::Chamada(c));
    let id = e.id;
    d.modelo.push(e);
    id
}

fn anotacao_da(d: &Documento2D, id: modelo::Id<Entidade2D>) -> Option<modelo::Id<Entidade2D>> {
    match &d.modelo.iter().find(|e| e.id == id).unwrap().forma {
        Forma2D::Chamada(c) => c.anotacao,
        _ => unreachable!(),
    }
}

#[test]
fn caso_a5_soltar_ligacoes_solta_a_anotacao_da_chamada() {
    let mut d = Documento2D::novo();
    let texto = Entidade2D::nova(Forma2D::Texto(Texto::default()));
    let id_texto = texto.id;
    d.modelo.push(texto);
    let chamada = chamada_ligada_a(&mut d, Some(id_texto));
    let outra = chamada_ligada_a(&mut d, None);
    assert_eq!(anotacao_da(&d, chamada), Some(id_texto));
    assert_eq!(
        cad2d::documento::soltar_ligacoes(&mut d.modelo, id_texto),
        1
    );
    assert_eq!(anotacao_da(&d, chamada), None);
    assert_eq!(anotacao_da(&d, outra), None);
}

#[test]
fn caso_a5_auditoria_acha_e_conserta_a_anotacao_da_chamada() {
    let mut d = Documento2D::novo();
    let boa = {
        let texto = Entidade2D::nova(Forma2D::Texto(Texto::default()));
        let id = texto.id;
        d.modelo.push(texto);
        chamada_ligada_a(&mut d, Some(id))
    };
    let sumida = chamada_ligada_a(
        &mut d,
        Some(Entidade2D::nova(Forma2D::Linha(Linha::default())).id),
    );
    let a_si_mesma = chamada_ligada_a(&mut d, None);
    if let Some(Forma2D::Chamada(c)) = d
        .modelo
        .iter_mut()
        .find(|e| e.id == a_si_mesma)
        .map(|e| &mut e.forma)
    {
        c.anotacao = Some(a_si_mesma);
    }
    let r = auditar(&d);
    assert_eq!(r.erros, 2, "{:?}", r.lista);
    assert!(
        r.lista
            .iter()
            .all(|p| p.tipo == TipoProblema::LigacaoInvalida)
    );
    let com_problema: Vec<_> = r.lista.iter().filter_map(|p| p.entidade).collect();
    assert!(com_problema.contains(&sumida) && com_problema.contains(&a_si_mesma));
    assert!(!com_problema.contains(&boa));
    // `auditar` não muda nada; `consertar` solta as duas e deixa a boa.
    assert!(anotacao_da(&d, sumida).is_some());
    let r = consertar(&mut d);
    assert_eq!((r.erros, r.consertos, r.restantes), (2, 2, 0));
    assert_eq!(anotacao_da(&d, sumida), None);
    assert_eq!(anotacao_da(&d, a_si_mesma), None);
    assert!(anotacao_da(&d, boa).is_some());
    assert_eq!(auditar(&d).erros, 0);
}

#[test]
fn caso_a5_chamada_ligada_a_si_mesma_tem_aviso_proprio() {
    let mut d = Documento2D::novo();
    let id = chamada_ligada_a(&mut d, None);
    if let Some(Forma2D::Chamada(c)) = d
        .modelo
        .iter_mut()
        .find(|e| e.id == id)
        .map(|e| &mut e.forma)
    {
        c.anotacao = Some(id);
    }
    let g = gravar_dxf(&d).unwrap();
    let avisos = avisos_juntos(&g.avisos);
    assert!(avisos.contains("ligada a si mesma"), "{avisos}");
    assert!(!avisos.contains("não está na mesma lista"), "{avisos}");
    // E a ligação a um id que não existe continua com o aviso da outra lista.
    let mut d = Documento2D::novo();
    chamada_ligada_a(
        &mut d,
        Some(Entidade2D::nova(Forma2D::Linha(Linha::default())).id),
    );
    let avisos = avisos_juntos(&gravar_dxf(&d).unwrap().avisos);
    assert!(avisos.contains("não está na mesma lista"), "{avisos}");
}

#[test]
fn caso_a5_chamada_vai_e_volta_pelo_json() {
    let l = ler_dxf(&dxf_entidades(CHAMADA_COM_TEXTO)).unwrap();
    let json = serde_json::to_string(&l.documento).unwrap();
    let volta: Documento2D = serde_json::from_str(&json).unwrap();
    assert_eq!(volta, l.documento);
    // Campos com valor padrão: `{"forma": "chamada"}` basta.
    let e: Entidade2D = serde_json::from_str(&format!(
        r#"{{"id": "{}", "comuns": {}, "forma": "chamada"}}"#,
        modelo::Id::<Entidade2D>::novo(),
        serde_json::to_string(&cad2d::documento::Propriedades::default()).unwrap()
    ))
    .unwrap();
    assert!(
        matches!(&e.forma, Forma2D::Chamada(c) if c.vertices.is_empty() && c.anotacao.is_none())
    );
    // Ligação vazia não é escrita.
    assert!(!serde_json::to_string(&e).unwrap().contains("\"anotacao\""));
}

// Caso A9 da especificação de comportamento: tabela (TABLE). Fora da etapa 1; fica para
// depois do MVP.
#[test]
fn caso_a9_tabela_e_avisada_e_nao_derruba_a_leitura() {
    conferir_nao_lida(&["TABLE"]);
}

// ---------------------------------------------------------------------------------------
// A6: estilo de texto da cota (DIMTXSTY)
// ---------------------------------------------------------------------------------------

// Caso A6 da especificação de comportamento
#[test]
fn caso_a6_estilo_de_cota_guarda_o_estilo_de_texto_pelo_nome() {
    let l = ler_dxf(&caso("a6-estilo-de-texto-da-cota.dxf")).unwrap();
    let d = &l.documento;
    let ec = d.estilo_cota("Standard").expect("estilo de cota");
    assert_eq!(
        ec.estilo_texto, "ROMANS",
        "resolvido pelo handle 2A, não Standard"
    );
    // O ajuste da própria cota (XDATA DSTYLE) aponta para o Standard (handle 11).
    let c = cota(&d.modelo[0]);
    assert_eq!(c.ajuste(340), Some("Standard"));
    assert!(
        !avisos_juntos(&l.avisos).contains("Ajuste de cota não lido"),
        "{:?}",
        l.avisos
    );

    // Gravação: o 340 do DIMSTYLE leva o handle do ROMANS, que é o do registro STYLE ROMANS.
    let bytes = gravar(d);
    let pares = pares_de(&bytes);
    let romans = registro_com(&pares, "STYLE", 2, "ROMANS").unwrap();
    let standard = registro_com(&pares, "STYLE", 2, "Standard").unwrap();
    let h_romans = primeiro(romans, 5).unwrap();
    let h_standard = primeiro(standard, 5).unwrap();
    assert_ne!(h_romans, h_standard);
    let dimstyle = registro_com(&pares, "DIMSTYLE", 2, "Standard").unwrap();
    assert_eq!(primeiro(dimstyle, 340), Some(h_romans));
    // E o ajuste da cota leva o handle do Standard (1005 depois do 1070 340).
    let k = pares
        .windows(2)
        .position(|w| w[0] == (1070, "340".to_owned()))
        .expect("ajuste 340 na cota");
    assert_eq!(pares[k + 1], (1005, h_standard.to_owned()));

    // Ida e volta: o nome volta ROMANS.
    let v = ler_dxf(&bytes).unwrap();
    assert_eq!(
        v.documento.estilo_cota("Standard").unwrap().estilo_texto,
        "ROMANS"
    );
    assert_eq!(cota(&v.documento.modelo[0]).ajuste(340), Some("Standard"));
    assert_eq!(gravar(&v.documento), bytes, "ponto fixo");

    // Documento montado no programa, com o ajuste da cota também em ROMANS.
    let mut novo = Documento2D::novo();
    novo.estilos_texto.push(EstiloTexto::novo("ROMANS"));
    novo.estilo_cota_mut("Standard").unwrap().estilo_texto = "ROMANS".into();
    let v = volta(&novo).documento;
    assert_eq!(v.estilo_cota("Standard").unwrap().estilo_texto, "ROMANS");
}

// Caso A6 (complemento): estilo de texto que não existe vira Standard na gravação, com aviso.
#[test]
fn caso_a6_estilo_de_texto_inexistente_vira_standard_com_aviso() {
    let mut d = Documento2D::novo();
    d.estilo_cota_mut("Standard").unwrap().estilo_texto = "NAO_EXISTE".into();
    let g = gravar_dxf(&d).unwrap();
    let avisos = avisos_juntos(&g.avisos);
    assert!(avisos.contains("NAO_EXISTE"), "{avisos}");
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert_eq!(v.estilo_cota("Standard").unwrap().estilo_texto, "Standard");
    assert_eq!(
        d.estilo_cota("Standard").unwrap().estilo_texto,
        "NAO_EXISTE",
        "o documento não muda"
    );
}

// Caso A6 e A8 (complemento): os campos novos do modelo não quebram o formato v3 já criado. O
// JSON sem `estilo_texto` (estilo de cota) e sem `descricao` (bloco) abre com o valor padrão, e
// o valor padrão não é escrito.
#[test]
fn caso_a6_a8_json_antigo_sem_os_campos_novos_continua_abrindo() {
    let mut d = Documento2D::novo();
    d.blocos.push(Bloco::novo("B"));
    let mut json = serde_json::to_value(&d).unwrap();
    let estilo = &json["estilos_cota"][0];
    assert!(
        estilo.get("estilo_texto").is_none(),
        "Standard não é escrito"
    );
    assert!(
        json["blocos"][0].get("descricao").is_none(),
        "vazia não é escrita"
    );
    let lido: Documento2D = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(lido, d);

    d.estilo_cota_mut("Standard").unwrap().estilo_texto = "ROMANS".into();
    d.blocos[0].descricao = "descrição".into();
    json = serde_json::to_value(&d).unwrap();
    assert_eq!(json["estilos_cota"][0]["estilo_texto"], "ROMANS");
    assert_eq!(json["blocos"][0]["descricao"], "descrição");
    let lido: Documento2D = serde_json::from_value(json).unwrap();
    assert_eq!(lido, d);
}

// ---------------------------------------------------------------------------------------
// A7: definição de atributo
// ---------------------------------------------------------------------------------------

// Caso A7 da especificação de comportamento
#[test]
fn caso_a7_definicao_de_atributo_volta_igual() {
    let attdef = DefinicaoAtributo {
        texto: Texto {
            posicao: v3(0.0, 0.0),
            ponto_alinhamento: v3(12.5, 3.0),
            altura: 2.5,
            fator_largura: 0.8,
            inclinacao: 12.0,
            valor: "padrão".into(),
            alinhamento_h: 1, // centralizado
            alinhamento_v: 2, // meio
            ..Texto::default()
        },
        etiqueta: "CODIGO".into(),
        opcoes: 1 | 2, // invisível e constante
        pergunta: "Código?".into(),
    };
    let mut d = Documento2D::novo();
    let mut b = Bloco::novo("PECA");
    b.entidades
        .push(Entidade2D::nova(Forma2D::DefinicaoAtributo(attdef.clone())));
    d.blocos.push(b);

    let bytes = gravar(&d);
    // Os grupos do ATTDEF no arquivo: 70 (bandeiras), 72 e 74 (alinhamentos), 11 (ponto de
    // alinhamento), 41 (largura) e 51 (inclinação).
    let pares = pares_de(&bytes);
    let reg = registro_com(&pares, "ATTDEF", 2, "CODIGO").expect("ATTDEF");
    assert_eq!(primeiro(reg, 70), Some("3"));
    assert_eq!(primeiro(reg, 72), Some("1"));
    assert_eq!(primeiro(reg, 74), Some("2"));
    assert_eq!(primeiro(reg, 11), Some("12.5"));
    assert_eq!(primeiro(reg, 41), Some("0.8"));
    assert_eq!(primeiro(reg, 51), Some("12.0"));

    let v = ler_dxf(&bytes).unwrap().documento;
    let lida = definicao(&v.bloco("PECA").unwrap().entidades[0]).clone();
    assert_eq!(lida, attdef, "todos os campos voltam iguais");
    assert_eq!(gravar(&v), bytes, "ponto fixo");

    // Lido de um DXF montado à mão: o ATTDEF e o valor do atributo na inserção.
    let l = ler_dxf(&caso("a7-a8-atributo-e-descricao.dxf")).unwrap();
    let bloco = l.documento.bloco("PECA").unwrap();
    let def = definicao(&bloco.entidades[0]);
    assert_eq!(def.opcoes, 3, "invisível e constante");
    assert_eq!(def.texto.alinhamento_h, 1);
    assert_eq!(def.texto.alinhamento_v, 2);
    perto(12.5, def.texto.ponto_alinhamento.x, TOL);
    perto(0.8, def.texto.fator_largura, TOL);
    perto(12.0, def.texto.inclinacao, TOL);
    let ins = insercao(&l.documento.modelo[0]);
    let atributo = ins.atributo("CODIGO").unwrap();
    assert_eq!(atributo.opcoes, 3);
    assert_eq!(atributo.texto.alinhamento_h, 1);
    perto(0.8, atributo.texto.fator_largura, TOL);
    perto(12.0, atributo.texto.inclinacao, TOL);
    let v = volta(&l.documento).documento;
    assert_eq!(definicao(&v.bloco("PECA").unwrap().entidades[0]), def);
    assert_eq!(insercao(&v.modelo[0]).atributos, ins.atributos);
}

// ---------------------------------------------------------------------------------------
// A8: descrição do bloco
// ---------------------------------------------------------------------------------------

// Caso A8 da especificação de comportamento
#[test]
fn caso_a8_descricao_do_bloco_volta_igual() {
    let mut d = Documento2D::novo();
    let mut b = Bloco::novo("PIA");
    b.descricao = "Pia de cozinha — 2 cubas (Ø50)".into();
    b.entidades
        .push(Entidade2D::nova(Forma2D::Linha(Linha::default())));
    d.blocos.push(b);
    d.blocos.push(Bloco::novo("SEM_DESCRICAO"));

    let bytes = gravar(&d);
    let v = ler_dxf(&bytes).unwrap().documento;
    assert_eq!(v.bloco("PIA").unwrap().descricao, d.blocos[0].descricao);
    assert_eq!(v.bloco("SEM_DESCRICAO").unwrap().descricao, "");
    assert_eq!(gravar(&v), bytes, "ponto fixo");

    // O grupo 4 só é escrito no bloco que tem descrição.
    let pares = pares_de(&bytes);
    let pia = registro_com(&pares, "BLOCK", 2, "PIA").expect("BLOCK PIA");
    assert!(primeiro(pia, 4).is_some_and(|t| t.contains("2 cubas")));
    let sem = registro_com(&pares, "BLOCK", 2, "SEM_DESCRICAO").expect("BLOCK sem descrição");
    assert_eq!(primeiro(sem, 4), None, "sem descrição, sem grupo 4");

    // Lido de um DXF montado à mão (grupo 4 do BLOCK).
    let l = ler_dxf(&caso("a7-a8-atributo-e-descricao.dxf")).unwrap();
    assert_eq!(
        l.documento.bloco("PECA").unwrap().descricao,
        "Peça com código invisível e constante (Ø50)"
    );
    let v = volta(&l.documento).documento;
    assert_eq!(
        v.bloco("PECA").unwrap().descricao,
        l.documento.bloco("PECA").unwrap().descricao
    );
}

// ---------------------------------------------------------------------------------------
// A10: uma entidade de cada tipo, ida e volta com a lista fixa de diferenças
// ---------------------------------------------------------------------------------------

/// As diferenças conhecidas da ida e volta do `a10-entidades.dxf`. Cada linha é uma diferença
/// que existe hoje e tem motivo; o teste falha se aparecer uma nova, ou se uma sumir (por
/// exemplo, porque o programa passou a ler o tipo) sem esta lista ser atualizada.
///
/// Não lidas na etapa 1 (entram nos avisos da leitura): entidades que não existem no R2000 ou
/// que dependem de outros objetos (MLEADER, IMAGE, sólidos ACIS, superfícies, camadas de fundo,
/// tabela, proxy ...), a POLYLINE 3D e a malha. A LEADER do exemplo tem um vértice só: é lida e
/// não é gravada (o DXF exige 2, achado I1 da revisão do PR 32); a LEADER válida está nos testes
/// do caso A5.
const DIFERENCAS_CONHECIDAS: &[&str] = &[
    "3DSOLID: não lida",
    "ACAD_PROXY_ENTITY: não lida",
    "ARC_DIMENSION: não lida",
    "BODY: não lida",
    "DGNUNDERLAY: não lida",
    "DWFUNDERLAY: não lida",
    "EXTRUDEDSURFACE: não lida",
    "GEOPOSITIONMARKER: não lida",
    "HELIX: não lida",
    "IMAGE: não lida",
    "LARGE_RADIAL_DIMENSION: não lida",
    "LEADER: contagem mudou na ida e volta",
    "LIGHT: não lida",
    "LOFTEDSURFACE: não lida",
    "MESH: não lida",
    "MLEADER: não lida",
    "MLINE: não lida",
    "NURBSURFACE: não lida",
    "OLE2FRAME: não lida",
    "PDFUNDERLAY: não lida",
    "PLANESURFACE: não lida",
    "POLYLINE 3D: não lida",
    "POLYLINE MALHA: não lida",
    "REGION: não lida",
    "REVOLVEDSURFACE: não lida",
    "SECTION: não lida",
    "SHAPE: não lida",
    "SWEPTSURFACE: não lida",
    "TABLE: não lida",
    "TOLERANCE: não lida",
    "WIPEOUT: não lida",
];

/// Conta as entidades do arquivo de origem por tipo (`POLYLINE` vira `LWPOLYLINE`,
/// `POLYLINE 3D` ou `POLYLINE MALHA`, pelo grupo 70), nas seções BLOCKS e ENTITIES.
fn contar_na_fonte(texto: &str) -> BTreeMap<String, usize> {
    let linhas: Vec<&str> = texto.lines().map(str::trim).collect();
    let pares: Vec<(&str, &str)> = linhas
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| (c[0], c[1]))
        .collect();
    let mut contagem = BTreeMap::new();
    let mut secao = "";
    let mut i = 0;
    while i < pares.len() {
        let (c, v) = pares[i];
        // `0 SECTION` abre uma seção só se o próximo grupo é o nome (2); no ENTITIES, SECTION
        // também é o nome de uma entidade (o plano de corte).
        if c == "0" && v == "SECTION" && pares.get(i + 1).is_some_and(|p| p.0 == "2") {
            secao = pares[i + 1].1;
            i += 1;
            continue;
        }
        let nas_secoes = matches!(secao, "BLOCKS" | "ENTITIES");
        let ignorar = ["ENDSEC", "BLOCK", "ENDBLK", "SEQEND", "VERTEX", "EOF"];
        if c == "0" && nas_secoes && !ignorar.contains(&v) {
            let mut chave = v.to_owned();
            if v == "POLYLINE" {
                let mut f = i + 1;
                let mut flags = 0;
                while f < pares.len() && pares[f].0 != "0" {
                    if pares[f].0 == "70" {
                        flags = pares[f].1.parse::<i32>().unwrap();
                    }
                    f += 1;
                }
                chave = if flags & 8 != 0 {
                    "POLYLINE 3D"
                } else if flags & (16 | 64) != 0 {
                    "POLYLINE MALHA"
                } else {
                    "LWPOLYLINE"
                }
                .to_owned();
            }
            *contagem.entry(chave).or_insert(0) += 1;
        }
        i += 1;
    }
    contagem
}

/// O mesmo, no documento: por tipo do DXF, com os ATTRIB das inserções.
fn contar_no_documento(d: &Documento2D) -> BTreeMap<String, usize> {
    let mut contagem = BTreeMap::new();
    for lista in d.listas() {
        for e in lista {
            *contagem.entry(e.nome_dxf().to_owned()).or_insert(0) += 1;
            if let Forma2D::Insercao(i) = &e.forma
                && !i.atributos.is_empty()
            {
                *contagem.entry("ATTRIB".to_owned()).or_insert(0) += i.atributos.len();
            }
        }
    }
    contagem
}

/// As diferenças da ida e volta: o que a leitura não leu, e o que mudou ao gravar e reler.
fn diferencas_da_ida_e_volta(fonte: &str) -> (BTreeSet<String>, usize, usize) {
    let esperado = contar_na_fonte(fonte);
    let l1 = ler_dxf(fonte.as_bytes()).unwrap();
    let d1 = l1.documento;
    let d2 = volta(&d1).documento;
    let (c1, c2) = (contar_no_documento(&d1), contar_no_documento(&d2));

    let mut dif = BTreeSet::new();
    for (tipo, &n) in &esperado {
        match c1.get(tipo).copied().unwrap_or(0) {
            0 => dif.insert(format!("{tipo}: não lida")),
            q if q < n => dif.insert(format!("{tipo}: lida em parte")),
            q if q > n => dif.insert(format!("{tipo}: a leitura criou entidade")),
            _ => false,
        };
    }
    for tipo in c1.keys() {
        if !esperado.contains_key(tipo) {
            dif.insert(format!("{tipo}: tipo que a origem não tem"));
        }
    }
    let tipos: BTreeSet<&String> = c1.keys().chain(c2.keys()).collect();
    for tipo in tipos {
        if c1.get(tipo) != c2.get(tipo) {
            dif.insert(format!("{tipo}: contagem mudou na ida e volta"));
        }
    }
    // Campo a campo, na mesma ordem (o que a contagem já acusou não é comparado de novo).
    let mut comparar = |a: &[Entidade2D], b: &[Entidade2D]| {
        if a.len() != b.len() {
            return;
        }
        for (x, y) in a.iter().zip(b) {
            if x.comuns != y.comuns || x.forma != y.forma {
                dif.insert(format!("{}: campos mudaram na ida e volta", x.nome_dxf()));
            }
        }
    };
    comparar(&d1.modelo, &d2.modelo);
    for (b1, b2) in d1.blocos.iter().zip(&d2.blocos) {
        comparar(&b1.entidades, &b2.entidades);
    }
    for (f1, f2) in d1.folhas.iter().zip(&d2.folhas) {
        comparar(&f1.entidades, &f2.entidades);
    }
    let total: usize = esperado.values().sum();
    (dif, total, esperado.len())
}

// Caso A10 da especificação de comportamento
#[test]
fn caso_a10_uma_entidade_de_cada_tipo_na_ida_e_volta() {
    let caminho = pasta().join("casos").join("a10-entidades.dxf");
    let fonte = std::fs::read_to_string(&caminho).unwrap();
    let (dif, total, tipos) = diferencas_da_ida_e_volta(&fonte);
    assert!(total >= 35, "só {total} entidades de exemplo");
    assert!(tipos >= 35, "só {tipos} tipos de entidade");

    let conhecidas: BTreeSet<String> = DIFERENCAS_CONHECIDAS
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let novas: Vec<&String> = dif.difference(&conhecidas).collect();
    let sumidas: Vec<&String> = conhecidas.difference(&dif).collect();
    assert!(
        novas.is_empty() && sumidas.is_empty(),
        "diferença nova (acrescente à lista, com o motivo): {novas:#?}\n\
         conhecida que sumiu (tire da lista): {sumidas:#?}"
    );
}

// Caso A10 (complemento): o teste de lista fixa de fato falha quando a lista muda.
#[test]
fn caso_a10_a_lista_fixa_acusa_diferenca_nova_e_diferenca_que_sumiu() {
    // Origem com um tipo que o programa não lê (MLEADER) e uma linha. A diferença é só o MLEADER.
    let fonte = String::from_utf8(dxf_entidades("0 LINE\n8 0\n11 1\n0 MLEADER\n8 0\n")).unwrap();
    let (dif, _, _) = diferencas_da_ida_e_volta(&fonte);
    assert_eq!(dif, BTreeSet::from(["MLEADER: não lida".to_owned()]));
    // Sem o MLEADER na origem, "MLEADER: não lida" (conhecida) sumiria: a conferência acusa.
    let fonte = String::from_utf8(dxf_entidades("0 LINE\n8 0\n11 1\n")).unwrap();
    let (dif, _, _) = diferencas_da_ida_e_volta(&fonte);
    assert!(dif.is_empty());
}

// ---------------------------------------------------------------------------------------
// A11: fonte ausente
// ---------------------------------------------------------------------------------------

// Caso A11 da especificação de comportamento (etapa 1): o estilo com fonte que não existe abre e
// volta sem erro, com o nome da fonte. A fonte substituta e o aviso são o caso seguinte.
#[test]
fn caso_a11_estilo_com_fonte_inexistente_abre_e_volta() {
    let texto = "
0 SECTION
2 TABLES
0 TABLE
2 STYLE
70 1
0 STYLE
2 FANTASMA
70 0
40 0
41 1
50 0
71 0
42 2.5
3 fonte_que_nao_existe_em_lugar_nenhum.shx
4 grande_que_tambem_nao_existe.shx
0 ENDTAB
0 ENDSEC
0 SECTION
2 ENTITIES
0 TEXT
8 0
10 0
20 0
40 2.5
1 oi
7 FANTASMA
0 ENDSEC
0 EOF
";
    let l = ler_dxf(&dxf(texto)).expect("abre sem erro");
    let e = l.documento.estilo_texto("FANTASMA").unwrap();
    assert_eq!(e.fonte, "fonte_que_nao_existe_em_lugar_nenhum.shx");
    assert_eq!(e.fonte_grande, "grande_que_tambem_nao_existe.shx");
    let g = gravar_dxf(&l.documento).expect("grava sem erro");
    let v = ler_dxf(&g.bytes).unwrap().documento;
    assert_eq!(
        v.estilo_texto("FANTASMA"),
        l.documento.estilo_texto("FANTASMA")
    );
    assert_eq!(texto_de(&v.modelo[0]).estilo, "FANTASMA");
}

fn texto_de(e: &Entidade2D) -> &Texto {
    texto(e)
}

// ---------------------------------------------------------------------------------------
// A12: registro estragado
// ---------------------------------------------------------------------------------------

/// Um DXF com três entidades boas, uma com número ilegível (a LINE da linha 12) e uma com
/// código de grupo inválido (a CIRCLE da linha 26, código inválido na linha 29).
fn dxf_com_registros_estragados() -> Vec<u8> {
    dxf("
0 SECTION
2 ENTITIES
0 LINE
8 0
11 1
0 LINE
8 0
10 abc
11 2
0 CIRCLE
8 0
40 3
0 CIRCLE
8 0
XX 7
40 4
0 LINE
8 0
11 5
0 ENDSEC
0 EOF
")
}

// Caso A12 da especificação de comportamento
#[test]
fn caso_a12_registro_estragado_e_pulado_no_modo_de_recuperacao() {
    let bytes = dxf_com_registros_estragados();

    // Estrito (padrão): erro, como antes.
    assert!(matches!(
        ler_dxf(&bytes),
        Err(ErroDxf::NumeroInvalido { .. } | ErroDxf::CodigoInvalido { .. })
    ));
    assert!(ler_dxf_com(&bytes, &OpcoesLeitura::default()).is_err());

    // Recuperação: pula os dois registros estragados, mostra o relatório, o resto abre.
    let l = ler_dxf_com(&bytes, &OpcoesLeitura { recuperar: true }).expect("abre");
    assert_eq!(l.documento.modelo.len(), 3, "as três entidades boas");
    assert_eq!(contar(&l.documento.modelo, "LINE"), 2);
    assert_eq!(contar(&l.documento.modelo, "CIRCLE"), 1);
    perto(3.0, circulo(&l.documento.modelo[1]).raio, TOL);
    let avisos = avisos_juntos(&l.avisos);
    // O aviso diz o tipo e a linha em que a entidade começa (a do nome do tipo).
    assert!(
        avisos.contains("entidade LINE na linha 12") && avisos.contains("número inválido"),
        "{avisos}"
    );
    assert!(
        avisos.contains("entidade CIRCLE na linha 26")
            && avisos.contains("código de grupo inválido na linha 29"),
        "{avisos}"
    );
    assert_eq!(l.avisos.len(), 2, "só os dois itens pulados: {avisos}");

    // O que sobrou grava e relê normalmente.
    let v = volta(&l.documento);
    assert_eq!(v.documento.modelo.len(), 3);

    // Arquivo sem nada estragado: o modo de recuperação não muda o resultado nem avisa.
    let bom = dxf_entidades("0 LINE\n8 0\n11 1\n");
    let a = ler_dxf(&bom).unwrap();
    let b = ler_dxf_com(&bom, &OpcoesLeitura { recuperar: true }).unwrap();
    assert_eq!(a.avisos, b.avisos);
    assert_eq!(a.documento.modelo.len(), b.documento.modelo.len());
}

// Caso A12 (complemento): registro de tabela estragado e linha de código inválido fora de
// entidade; estrutura quebrada continua erro mesmo recuperando.
#[test]
fn caso_a12_tabela_e_estrutura_no_modo_de_recuperacao() {
    let opcoes = OpcoesLeitura { recuperar: true };
    let tabela = "
0 SECTION
2 TABLES
0 TABLE
2 LAYER
0 LAYER
2 BOA
70 0
62 3
0 LAYER
2 RUIM
70 0
62 verde
0 ENDTAB
0 ENDSEC
0 EOF
";
    assert!(ler_dxf(&dxf(tabela)).is_err());
    let l = ler_dxf_com(&dxf(tabela), &opcoes).unwrap();
    assert!(l.documento.camada("BOA").is_some());
    assert!(l.documento.camada("RUIM").is_none(), "registro pulado");
    let avisos = avisos_juntos(&l.avisos);
    assert!(
        avisos.contains("LAYER") && avisos.contains("linha"),
        "{avisos}"
    );

    // Código inválido entre duas entidades: ignorado, com um aviso.
    let fora = "
0 SECTION
2 ENTITIES
0 LINE
8 0
ZZ perdido
0 LINE
8 0
0 ENDSEC
0 EOF
";
    let l = ler_dxf_com(&dxf(fora), &opcoes).unwrap();
    assert_eq!(
        l.documento.modelo.len(),
        1,
        "a primeira LINE tem o código inválido"
    );
    assert!(avisos_juntos(&l.avisos).contains("código de grupo inválido"));

    // Estrutura quebrada continua erro: seção sem nome, par incompleto, binário, vazio.
    assert!(matches!(
        ler_dxf_com(&dxf("0 SECTION\n0 ENDSEC"), &opcoes),
        Err(ErroDxf::SecaoSemNome { .. })
    ));
    assert!(matches!(
        ler_dxf_com(b"  0\nSECTION\n  2\nENTITIES\n  0\n", &opcoes),
        Err(ErroDxf::Incompleto { .. })
    ));
    assert!(matches!(
        ler_dxf_com(b"AutoCAD Binary DXF\r\n\x1a\x00", &opcoes),
        Err(ErroDxf::Binario)
    ));
    assert!(matches!(ler_dxf_com(b"", &opcoes), Err(ErroDxf::Vazio)));
    // Valor ilegível no cabeçalho também.
    let cab = "0 SECTION\n2 HEADER\n9 $INSUNITS\n70 quatro\n0 ENDSEC\n0 EOF\n";
    assert!(ler_dxf_com(&dxf(cab), &opcoes).is_err());
}

// ---------------------------------------------------------------------------------------
// A13: auditoria e conserto
// ---------------------------------------------------------------------------------------

fn documento_com_camada_fantasma() -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.push(em_camada(
        Forma2D::Linha(Linha {
            inicio: v3(0.0, 0.0),
            fim: v3(10.0, 0.0),
        }),
        "FANTASMA",
    ));
    d.modelo
        .push(Entidade2D::nova(Forma2D::Linha(Linha::default())));
    d
}

// Caso A13 da especificação de comportamento
#[test]
fn caso_a13_auditar_nao_muda_e_consertar_tem_um_unico_desfazer() {
    let original = documento_com_camada_fantasma();

    // 1º: auditar informa 1 erro e não muda nada.
    let mut d = original.clone();
    let r = auditar(&d);
    assert_eq!(r.erros, 1);
    assert_eq!(r.consertos, 0);
    assert_eq!(r.restantes, 1);
    assert_eq!(
        r.examinados,
        2 + 1 + 1,
        "2 entidades, a camada 0 e o estilo de cota"
    );
    assert_eq!(r.lista.len(), 1);
    assert_eq!(r.lista[0].tipo, TipoProblema::CamadaInexistente);
    assert_eq!(r.lista[0].entidade, Some(d.modelo[0].id));
    assert_eq!(d, original, "auditar não muda nada");

    // 2º: consertar informa 1 conserto e 0 restantes.
    let r = consertar(&mut d);
    assert_eq!(r.erros, 1);
    assert_eq!(r.consertos, 1);
    assert_eq!(r.restantes, 0);
    assert!(d.camada("FANTASMA").is_some(), "a camada foi criada");
    assert_ne!(d, original);
    assert_eq!(auditar(&d).erros, 0, "depois do conserto está limpo");

    // Um único desfazer volta tudo: o conserto é uma transação do projeto sobre o documento do
    // desenho, e a transação é um passo só do histórico.
    let mut projeto = Projeto::novo("auditoria");
    let (id, _) = projeto
        .transacao("novo desenho", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Planta".into(),
                documento: original.clone(),
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let antes = projeto.clone();
    let mut historico = Historico::default();
    let (relatorio, registro) = projeto
        .transacao("consertar o desenho", |tx| {
            tx.alterar(id, |desenho| consertar(&mut desenho.documento))
        })
        .unwrap();
    assert_eq!((relatorio.consertos, relatorio.restantes), (1, 0));
    historico.registrar(registro);
    let consertado = projeto.clone();
    assert!(
        projeto
            .desenhos()
            .iter()
            .next()
            .unwrap()
            .1
            .documento
            .camada("FANTASMA")
            .is_some()
    );
    assert_ne!(projeto, antes);
    assert_eq!(historico.passos_desfazer(), 1, "um passo só");

    let desfeito = historico.desfazer(&mut projeto).unwrap();
    assert!(desfeito.is_some());
    assert_eq!(projeto, antes, "o projeto volta idêntico");
    assert_eq!(
        projeto.desenhos().iter().next().unwrap().1.documento,
        original,
        "o documento volta idêntico ao anterior"
    );
    assert!(!historico.pode_desfazer(), "um desfazer bastou");

    // E refazer leva ao consertado de novo.
    historico.refazer(&mut projeto).unwrap();
    assert_eq!(projeto, consertado);
}

// Caso A13 (complemento): os outros problemas, cada um com o seu conserto.
#[test]
fn caso_a13_cada_problema_tem_o_seu_conserto() {
    let mut d = Documento2D::novo();
    // Inserção de bloco que não existe (conserto: remove).
    d.modelo.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: "NAO_EXISTE".into(),
        ..Insercao::default()
    })));
    // Tipo de linha que não existe (conserto: por camada).
    let mut l = Entidade2D::nova(Forma2D::Linha(Linha::default()));
    l.comuns.tipo_linha = "SUMIU".into();
    d.modelo.push(l);
    // Estilo de texto que não existe (conserto: Standard).
    d.modelo.push(Entidade2D::nova(Forma2D::Texto(Texto {
        estilo: "NAO_TEM".into(),
        ..Texto::default()
    })));
    // Estilo de cota que não existe (conserto: Standard) e ligação para entidade que não existe
    // (conserto: solta).
    let mut c = Cota {
        estilo: "SEM_ESTILO".into(),
        nome_bloco: "*D1".into(),
        ..Cota::default()
    };
    c.ligacoes[0] = LigacaoCota {
        entidade: Some(modelo::Id::novo()),
        osnap: 1,
        ..LigacaoCota::default()
    };
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    // Tipo de linha da camada e estilo de texto do estilo de cota que não existem.
    d.camada_mut("0").unwrap().tipo_linha = "PERDIDO".into();
    d.estilo_cota_mut("Standard").unwrap().estilo_texto = "PERDIDO".into();
    // Nome de camada vazio vai para a 0.
    let mut vazia = Entidade2D::nova(Forma2D::Linha(Linha::default()));
    vazia.comuns.camada = String::new();
    d.modelo.push(vazia);

    let original = d.clone();
    let r = auditar(&d);
    assert_eq!(d, original, "auditar não muda nada");
    let tipos: BTreeSet<String> = r.lista.iter().map(|p| format!("{:?}", p.tipo)).collect();
    for esperado in [
        "BlocoInexistente",
        "TipoLinhaInexistente",
        "EstiloTextoInexistente",
        "EstiloCotaInexistente",
        "LigacaoInvalida",
        "CamadaInexistente",
    ] {
        assert!(tipos.contains(esperado), "{esperado} em {tipos:?}");
    }
    assert_eq!(r.erros, 8, "{:#?}", r.lista);

    let r = consertar(&mut d);
    assert_eq!((r.erros, r.consertos, r.restantes), (8, 8, 0));
    assert_eq!(auditar(&d).erros, 0);
    assert_eq!(contar(&d.modelo, "INSERT"), 0, "a inserção sem bloco saiu");
    assert_eq!(d.modelo.len(), 4);
    assert_eq!(d.modelo[0].comuns.tipo_linha, "", "por camada");
    assert_eq!(texto(&d.modelo[1]).estilo, "Standard");
    let c = cota(&d.modelo[2]);
    assert_eq!(c.estilo, "Standard");
    assert!(!c.ligada(), "ligação solta");
    assert_eq!(d.camada("0").unwrap().tipo_linha, "Continuous");
    assert_eq!(d.estilo_cota("Standard").unwrap().estilo_texto, "Standard");
    assert_eq!(d.modelo[3].comuns.camada, "0");
}

// ---------------------------------------------------------------------------------------
// A14: gravar por cima de um arquivo
// ---------------------------------------------------------------------------------------

struct PastaTemp(PathBuf);

impl PastaTemp {
    fn nova(nome: &str) -> Self {
        let p = std::env::temp_dir().join(format!("cad2d-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        PastaTemp(p)
    }

    fn caminho(&self, nome: &str) -> PathBuf {
        self.0.join(nome)
    }
}

impl Drop for PastaTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// Caso A14 da especificação de comportamento
#[test]
fn caso_a14_gravar_por_cima_de_arquivo_existente_e_recusado() {
    let pasta = PastaTemp::nova("a14");
    let alvo = pasta.caminho("desenho.dxf");
    let d1 = documento_exemplo();
    let mut d2 = documento_exemplo();
    d2.modelo
        .push(Entidade2D::nova(Forma2D::Linha(Linha::default())));

    // Arquivo novo: grava, mesmo sem autorização de sobrescrever.
    gravar_dxf_arquivo(&d1, &alvo, Sobrescrever::Nao).expect("arquivo novo");
    let primeiro = std::fs::read(&alvo).unwrap();
    assert_eq!(primeiro, gravar(&d1));

    // Arquivo que existe: recusado, e o arquivo continua como estava.
    let erro = gravar_dxf_arquivo(&d2, &alvo, Sobrescrever::Nao).unwrap_err();
    assert!(matches!(erro, ErroDxf::ArquivoExiste { .. }), "{erro:?}");
    assert!(erro.to_string().contains("já existe"), "{erro}");
    assert_eq!(std::fs::read(&alvo).unwrap(), primeiro, "não foi tocado");

    // Com a autorização, grava por cima.
    gravar_dxf_arquivo(&d2, &alvo, Sobrescrever::Sim).expect("sobrescreve");
    assert_eq!(std::fs::read(&alvo).unwrap(), gravar(&d2));
    assert_ne!(std::fs::read(&alvo).unwrap(), primeiro);

    // A gravação atômica não deixa o temporário para trás, em nenhum dos casos.
    let restos: Vec<_> = std::fs::read_dir(&pasta.0)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(restos, vec!["desenho.dxf".to_owned()], "{restos:?}");

    // A leitura por caminho usa as mesmas opções.
    let l = ler_dxf_de_arquivo_com(&alvo, &OpcoesLeitura::default()).unwrap();
    assert_eq!(l.documento.modelo.len(), d2.modelo.len());
}

// Caso A11 da especificação de comportamento (etapa 2): estilo de texto com fonte que o programa
// não tem (.shx ou outra) abre com a fonte substituta (a Liberation Sans, embutida) e avisa; as
// fontes que ocupam o mesmo espaço da Arial não avisam. Nada falha.
#[test]
fn caso_a11_fonte_ausente_usa_a_substituta_e_avisa() {
    use cad2d::fonte::{Fonte, resolver_fonte, resolver_fonte_do_estilo};
    let mut e = EstiloTexto::novo("FANTASMA");
    e.fonte = "fonte_que_nao_existe_em_lugar_nenhum.shx".into();
    let r = resolver_fonte_do_estilo(&e);
    assert!(std::ptr::eq(r.fonte, Fonte::padrao()), "fonte substituta");
    let aviso = r.aviso.expect("avisa");
    assert!(
        aviso.contains("fonte_que_nao_existe_em_lugar_nenhum.shx"),
        "o aviso diz qual fonte: {aviso}"
    );
    for nome in ["romans.shx", "txt.shx", "times.ttf", "Calibri.ttf"] {
        assert!(resolver_fonte(nome).aviso.is_some(), "{nome} avisa");
    }
    for nome in ["", "arial.ttf", "Arial", "C:\\Windows\\Fonts\\ARIAL.TTF"] {
        assert!(resolver_fonte(nome).aviso.is_none(), "{nome:?} não avisa");
    }
    // A medida do texto com a fonte substituta existe e o programa não falha com o caractere que
    // a fonte não tem.
    assert!(r.fonte.medidas('A').avanco > 0.0);
    assert!(
        r.fonte.medidas('\u{4E2D}').avanco > 0.0,
        "caractere que falta: .notdef"
    );
}

// ---------------------------------------------------------------------------------------
// C1 a C7: cotas e camadas
// ---------------------------------------------------------------------------------------
//
// C1 e C2 (a ponta da linha arrastada e a cota ligada ou não) são da edição da etapa 3C: movem a
// alça de verdade (`cad2d::edicao`). C3 é do redesenho (etapa 2). C4, C5 e C7 são regras de edição
// de camada e de escala global (etapa 3B); C6 (objeto da camada 0 num bloco herda as propriedades
// da camada da inserção) é de exibição (etapa 2B).

use cad2d::cotas::{atualizar_cotas, gravar_dxf_com_cotas, nova_cota_alinhada, texto_da_cota};
use cad2d::documento::CotaExt;
use comum::cotas::{cota_de, texto_do_bloco_da_cota, volta_com_cotas};

/// Linha de (0,0) a (100,0) e a cota alinhada entre as pontas dela (as duas ligadas à linha).
fn cota_entre_as_pontas_da_linha() -> (Documento2D, modelo::Id<Entidade2D>, modelo::Id<Entidade2D>)
{
    let mut d = Documento2D::novo();
    let linha = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: v3(0.0, 0.0),
        fim: v3(100.0, 0.0),
    }));
    let id_linha = linha.id;
    d.modelo.push(linha);
    let n = nova_cota_alinhada(&mut d, (0.0, 0.0), (100.0, 0.0), (50.0, -10.0), "Standard")
        .expect("cota alinhada");
    // Ligada às duas pontas da linha (subentidade 2 = ponta, como o AutoCAD grava).
    let c = cad2d::documento::cota_por_id_mut(&mut d, n.id).expect("cota");
    for (k, ponto) in [v3(0.0, 0.0), v3(100.0, 0.0)].into_iter().enumerate() {
        c.ligacoes[k] = LigacaoCota {
            entidade: Some(id_linha),
            subentidade: 2,
            ponto,
            ..LigacaoCota::default()
        };
    }
    (d, id_linha, n.id)
}

// Caso C1 da especificação de comportamento. Cota alinhada entre as pontas de uma linha de 100,
// ligada a elas (associatividade 2); a alça da ponta da linha vai para 120 e a cota acompanha, no
// mesmo passo: "1 cota ligada foi refeita.", a cota mostra 120 (no texto, no desenho e no arquivo),
// e um desfazer só devolve a linha e a cota (100).
#[test]
fn caso_c1_cota_associada_mostra_120_depois_de_mover_a_ponta() {
    use comum::edicao::{Cena, igual, mover, pt};
    let (d, id_linha, id_cota) = cota_entre_as_pontas_da_linha();
    assert_eq!(cota_de(&d, id_cota).medida, 100.0);
    assert_eq!(texto_do_bloco_da_cota(&d, &cota_de(&d, id_cota)), "100");
    assert!(
        cota_de(&d, id_cota).ligada_a(1, id_linha),
        "ponta 14 ligada à linha"
    );
    let original = d.clone();
    let mut c = Cena::nova(d);
    // A alça da ponta (o fim) da linha vai para 120.
    let r = c.editar("Mover ponta", |d| {
        mover(
            d,
            id_linha,
            cad2d::edicao::TipoAlca::Ponta,
            1,
            pt(120.0, 0.0),
        )
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    let d = c.doc().clone();
    let cota_depois = cota_de(&d, id_cota);
    perto(120.0, cota_depois.medida, 1e-9);
    assert_eq!(texto_da_cota(&d, &cota_depois), "120");
    assert_eq!(
        texto_do_bloco_da_cota(&d, &cota_depois),
        "120",
        "o desenho mostra 120"
    );
    assert!(cota_depois.ligada_a(1, id_linha), "continua ligada");
    // E é isso que vai para o arquivo.
    let v = volta_com_cotas(&d).documento;
    let cv = cota(achar(&v.modelo, "DIMENSION", 0));
    assert_eq!(texto_do_bloco_da_cota(&v, cv), "120");
    // Um desfazer só devolve a linha e a cota.
    assert!(c.desfazer());
    assert!(!c.historico.pode_desfazer());
    igual("C1 desfeito", c.doc(), &original);
    perto(100.0, cota_de(c.doc(), id_cota).medida, 1e-9);
}

// Caso C2 da especificação de comportamento. A associatividade 1 do OpenCADStudio é a cota **não
// ligada**; no nosso modelo, cota sem ligação não acompanha **quando o documento é associativo**
// (veio de um DXF com DIMASSOC, ou alguma cota tem ligação): a alça da linha vai para 120 e a cota
// não é marcada nem redesenhada, continua mostrando 100, e o arquivo da cota é o mesmo. Ver
// `caso_c2_sem_nenhuma_associacao_vale_a_posicao` para o documento sem nenhuma associação.
#[test]
fn caso_c2_cota_nao_associada_continua_100() {
    use comum::edicao::{Cena, igual, mover, pt};
    let (mut d, id_linha, id_cota) = cota_entre_as_pontas_da_linha();
    // Cota não ligada, num documento que tem associação (como a c4 do cad16).
    cad2d::documento::cota_por_id_mut(&mut d, id_cota)
        .expect("cota")
        .soltar_de(None);
    d.tem_associacao = true;
    let antes = gravar_dxf_com_cotas(&d).expect("gravar").bytes;
    let original = d.clone();
    let mut c = Cena::nova(d);
    let r = c.editar("Mover ponta", |d| {
        mover(
            d,
            id_linha,
            cad2d::edicao::TipoAlca::Ponta,
            1,
            pt(120.0, 0.0),
        )
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.mensagem(), "", "nenhuma cota refeita");
    assert!(r.cotas_a_redesenhar.is_empty());
    let mut d = c.doc().clone();
    assert!(
        !cota_de(&d, id_cota).desatualizada,
        "a cota não foi marcada"
    );
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 0, "nada refeito");
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let cota_depois = cota_de(&d, id_cota);
    perto(100.0, cota_depois.medida, 1e-9);
    assert_eq!(cota_depois, cota_de(&original, id_cota), "a cota é a mesma");
    assert_eq!(
        texto_do_bloco_da_cota(&d, &cota_depois),
        "100",
        "continua 100"
    );
    // A linha mudou no arquivo e a cota não: só a linha difere (o texto da cota é o mesmo).
    let depois = gravar_dxf_com_cotas(&d).expect("gravar").bytes;
    assert_ne!(antes, depois, "a linha mudou");
    let v = volta_com_cotas(&d).documento;
    assert_eq!(
        texto_do_bloco_da_cota(&v, cota(achar(&v.modelo, "DIMENSION", 0))),
        "100"
    );
    assert!(c.desfazer());
    igual("C2 desfeito", c.doc(), &original);
}

// Caso C2, o outro lado (diferença registrada no rastreio): documento **sem nenhuma associação**
// (sem DIMASSOC e nenhuma cota ligada). Ali vale a regra por posição do programa original
// (etapa 11), e a cota que tem as duas origens nas pontas da linha acompanha a linha: mostra 120.
// A cota só fica parada em documento associativo (teste acima) ou quando a origem dela não está
// em ponto nenhum da linha.
#[test]
fn caso_c2_sem_nenhuma_associacao_vale_a_posicao() {
    use comum::edicao::{mover_ok, pt};
    let (mut d, id_linha, id_cota) = cota_entre_as_pontas_da_linha();
    cad2d::documento::cota_por_id_mut(&mut d, id_cota)
        .expect("cota")
        .soltar_de(None);
    assert!(!d.tem_associacao);
    let r = mover_ok(
        &mut d,
        id_linha,
        cad2d::edicao::TipoAlca::Ponta,
        1,
        pt(120.0, 0.0),
        "C2 sem associação",
    );
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    perto(120.0, cota_de(&d, id_cota).medida, 1e-9);
    // A origem fora da linha (1 mm de folga): não acompanha, nem por posição.
    let (mut d, id_linha, id_cota) = cota_entre_as_pontas_da_linha();
    {
        let c = cad2d::documento::cota_por_id_mut(&mut d, id_cota).expect("cota");
        c.soltar_de(None);
        c.ponto14 = v3(101.0, 0.0);
    }
    let r = mover_ok(
        &mut d,
        id_linha,
        cad2d::edicao::TipoAlca::Ponta,
        1,
        pt(120.0, 0.0),
        "C2 fora da linha",
    );
    assert_eq!(r.mensagem(), "");
}

// Caso C3 da especificação de comportamento. Texto da cota `<> TIP.` numa medida de 25: mostra
// "25 TIP." (o `<>` vira o número), no texto da cota e no MTEXT do bloco; a cota alinhada de
// (0,0) a (25,0) com o texto digitado.
#[test]
fn caso_c3_texto_com_marcador_mostra_25_tip() {
    let mut d = Documento2D::novo();
    let n = nova_cota_alinhada(&mut d, (0.0, 0.0), (25.0, 0.0), (12.5, -10.0), "Standard")
        .expect("cota");
    let mut c = cota_de(&d, n.id);
    perto(25.0, c.medida, 1e-9);
    c.mudar_texto("<> TIP.");
    assert!(c.desatualizada);
    assert_eq!(texto_da_cota(&d, &c), "25 TIP.");
    *cad2d::documento::cota_por_id_mut(&mut d, n.id).expect("cota") = c;
    let r = atualizar_cotas(&mut d);
    assert_eq!(r.refeitas, 1);
    let c = cota_de(&d, n.id);
    assert_eq!(texto_do_bloco_da_cota(&d, &c), "25 TIP.");
    let v = volta_com_cotas(&d).documento;
    let cv = cota(achar(&v.modelo, "DIMENSION", 0));
    assert_eq!(
        cv.texto, "<> TIP.",
        "o texto digitado volta como foi digitado"
    );
    assert_eq!(texto_do_bloco_da_cota(&v, cv), "25 TIP.");
    assert_eq!(texto_da_cota(&v, cv), "25 TIP.");
}

// ---------------------------------------------------------------------------------------
// Casos C4, C5 e C7 (edição de camadas e da escala dos tipos de linha, etapa 3B)
// ---------------------------------------------------------------------------------------

use cad2d::documento::Camada;
use cad2d::edicao::{
    Recusa, apagar_camada, congelar_camada, definir_camada_atual, definir_escala_tipos_linha,
    renomear_camada,
};

/// Documento com a camada 0 e a PAREDE (atual), uma linha na PAREDE.
fn documento_com_camadas() -> Documento2D {
    let mut d = Documento2D::novo();
    if d.camada("0").is_none() {
        d.camadas.push(Camada::nova("0"));
    }
    d.camadas.push(Camada::nova("PAREDE"));
    d.camadas.push(Camada::nova("VAZIA"));
    d
}

// Caso C4 da especificação de comportamento: tentar apagar ou renomear a camada 0 é recusado, e o
// documento fica como estava. Em qualquer grafia (a comparação não diferencia maiúsculas).
#[test]
fn caso_c4_camada_zero_nao_se_apaga_nem_se_renomeia() {
    let mut d = documento_com_camadas();
    let antes = d.clone();
    let r = apagar_camada(&mut d, "0");
    assert!(!r.mudou, "apagar a 0 é recusado");
    assert!(r.recusado_por(&Recusa::CamadaZero), "{:?}", r.recusa);
    assert_eq!(d, antes, "nada mudou");
    let r = renomear_camada(&mut d, "0", "ZERO");
    assert!(!r.mudou, "renomear a 0 é recusado");
    assert!(r.recusado_por(&Recusa::CamadaZero), "{:?}", r.recusa);
    assert_eq!(d, antes, "nada mudou");
    // Nem pelo nome com outra grafia, nem trocando outra camada para o nome 0.
    assert!(!apagar_camada(&mut d, " 0".trim()).mudou);
    let r = renomear_camada(&mut d, "PAREDE", "0");
    assert!(!r.mudou, "{}", r.mensagem());
    assert_eq!(d, antes, "nada mudou");
    assert!(d.camada("0").is_some(), "a 0 continua");
}

// Caso C5 da especificação de comportamento: tentar congelar a camada atual é recusado (a atual
// também não se apaga); a que não é a atual congela. Congelada não vira a atual.
#[test]
fn caso_c5_camada_atual_nao_se_congela() {
    let mut d = documento_com_camadas();
    // Sem escolher, a atual é a 0.
    assert_eq!(d.nome_da_camada_atual(), "0");
    let antes = d.clone();
    let r = congelar_camada(&mut d, "0", true);
    assert!(!r.mudou, "congelar a atual (0) é recusado");
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaAtual { .. })),
        "{:?}",
        r.recusa
    );
    assert_eq!(d, antes);
    // Escolhe a PAREDE como atual: agora ela é a que não congela.
    assert!(definir_camada_atual(&mut d, "PAREDE").mudou);
    assert_eq!(d.nome_da_camada_atual(), "PAREDE");
    let antes = d.clone();
    let r = congelar_camada(&mut d, "parede", true);
    assert!(
        !r.mudou,
        "congelar a atual (PAREDE) é recusado, em qualquer grafia"
    );
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaAtual { .. })),
        "{:?}",
        r.recusa
    );
    assert_eq!(d, antes);
    assert!(!d.camada("PAREDE").unwrap().congelada);
    // A outra congela; e então ela não pode ser escolhida como atual.
    assert!(congelar_camada(&mut d, "VAZIA", true).mudou);
    assert!(d.camada("VAZIA").unwrap().congelada);
    let antes = d.clone();
    let r = definir_camada_atual(&mut d, "VAZIA");
    assert!(
        matches!(r.recusa, Some(Recusa::CamadaCongelada { .. })),
        "{:?}",
        r.recusa
    );
    assert_eq!(d, antes);
}

// Caso C7 da especificação de comportamento: escala global de tipo de linha 0 ou negativa é
// recusada (e a que não é um número também). A escala boa vale.
#[test]
fn caso_c7_escala_de_tipo_de_linha_zero_ou_negativa_e_recusada() {
    let mut d = Documento2D::novo();
    let antes = d.clone();
    for ruim in [
        0.0,
        -0.0,
        -1.0,
        -1e-12,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let r = definir_escala_tipos_linha(&mut d, ruim);
        assert!(!r.mudou, "escala {ruim} é recusada");
        assert!(
            r.recusado_por(&Recusa::EscalaInvalida),
            "{ruim}: {:?}",
            r.recusa
        );
        assert_eq!(d, antes, "escala {ruim}: nada mudou");
    }
    let r = definir_escala_tipos_linha(&mut d, 2.5);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.escala_tipos_linha, 2.5);
    // A mesma escala não muda nada.
    let r = definir_escala_tipos_linha(&mut d, 2.5);
    assert!(!r.mudou);
    // A escala volta ao DXF: $LTSCALE.
    let v = volta(&d).documento;
    assert_eq!(v.escala_tipos_linha, 2.5);
}
