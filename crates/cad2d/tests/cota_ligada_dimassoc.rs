//! A cota associativa do AutoCAD 2020 (`DIMASSOC`, cad22): a leitura das ligações, a edição que leva
//! as cotas como o AutoCAD levou (`gerar-autocad-cad22.scr` e o `autocad-2020-cad22-resultado.txt`
//! que ele gravou), a ida e volta, os handles do `DIMASSOC` e o arquivo salvo pelo AutoCAD.
//!
//! Porte do trecho "etapa 16" de `TTesteEdicao`. O que depende de apagar (soltar a ligação e o
//! desfazer que a devolve) está em `cota_ligada_apagar.rs`.

mod comum;

use std::collections::HashSet;

use cad2d::documento::{
    Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, TipoCota, Vetor3D,
};
use cad2d::edicao::{TipoAlca, alcas_da_entidade, alcas_da_selecao, mover_alca, ponto_da_ligacao};
use cad2d::indice::IndiceEntidades;
use comum::edicao::*;
use comum::{bytes_de, doc, gravar, perto, volta};

/// As linhas `fase;nome;campo;campo...` do `autocad-2020-cad22-resultado.txt`: os campos depois de
/// `fase` e `nome`, um por posição.
fn resultado_cad22(fase: &str, nome: &str) -> Vec<String> {
    let texto = String::from_utf8(bytes_de("autocad-2020-cad22-resultado.txt"))
        .expect("o resultado do cad22 é UTF-8");
    let prefixo = format!("{fase};{nome};");
    let linha = texto
        .lines()
        .find(|l| l.starts_with(&prefixo))
        .unwrap_or_else(|| panic!("{fase} {nome} não está no resultado do cad22"));
    linha.split(';').skip(2).map(str::to_owned).collect()
}

fn numero(s: &str) -> f64 {
    s.trim()
        .parse()
        .unwrap_or_else(|e| panic!("número {s:?}: {e}"))
}

/// O valor da `n`-ésima ocorrência (a partir de 1) de `chave=` nos campos, a partir de `desde`.
fn campo(l: &[String], chave: &str, n: usize, desde: usize) -> String {
    let prefixo = format!("{chave}=");
    l.iter()
        .skip(desde)
        .filter_map(|c| c.strip_prefix(&prefixo))
        .nth(n - 1)
        .unwrap_or_else(|| panic!("campo {chave} ({n}) ausente"))
        .to_owned()
}

fn ponto_do_resultado(l: &[String], chave: &str) -> Vetor3D {
    let v = campo(l, chave, 1, 0);
    let p: Vec<f64> = v.split(',').map(numero).collect();
    Vetor3D::novo(p[0], p[1], p[2])
}

/// Confere as ligações da cota contra a linha "antes" do resultado do cad22.
fn conferir_ligacoes_cad22(nome: &str, d: &Documento2D, cota: Id<Entidade2D>) {
    let c = cota_do(d, cota);
    let l = resultado_cad22("antes", nome);
    if l.iter().any(|x| x == "SEM_DIMASSOC") {
        assert!(!c.ligada(), "{nome}: não associativa");
        return;
    }
    let bits: u32 = campo(&l, "90", 1, 0).parse().unwrap();
    let pontas: Vec<usize> = (0..4).filter(|k| bits & (1 << k) != 0).collect();
    for (k, ligacao) in c.ligacoes.iter().enumerate() {
        if bits & (1 << k) == 0 {
            assert!(ligacao.entidade.is_none(), "{nome}: ponta {k} solta");
        }
    }
    let indice = IndiceEntidades::novo(d);
    let mut desde = 0;
    for &k in &pontas {
        while desde < l.len() && l[desde] != "1=AcDbOsnapPointRef" {
            desde += 1;
        }
        assert!(desde < l.len(), "{nome}: ponta no resultado");
        desde += 1;
        let lig = &c.ligacoes[k];
        let alvo = lig
            .entidade
            .unwrap_or_else(|| panic!("{nome}: ponta {k} ligada"));
        assert_eq!(
            campo(&l, "72", 1, desde).parse::<i32>().unwrap(),
            lig.osnap,
            "{nome}: ponta {k} osnap"
        );
        assert_eq!(
            campo(&l, "91", 1, desde).parse::<i32>().unwrap(),
            lig.marcador,
            "{nome}: ponta {k} marcador"
        );
        perto(numero(&campo(&l, "40", 1, desde)), lig.parametro, 1e-6);
        let e = indice.entidade(d, alvo).expect("alvo da ligação");
        let p = ponto_da_ligacao(e, lig)
            .unwrap_or_else(|| panic!("{nome}: ponta {k} ponto da ligação"));
        if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) {
            let q = if k == 0 { c.ponto13 } else { c.ponto14 };
            perto(q.x, p.x, 1e-6);
            perto(q.y, p.y, 1e-6);
        }
    }
}

/// Teste.edicao.pas: `Cad22LidoComAsLigacoesDoAutoCad`. As ligações das 15 cotas do cad22 (R2018 e
/// R2000) são as que o AutoCAD gravou; as entidades ligadas são as certas.
// Pascal: TTesteEdicao.Cad22LidoComAsLigacoesDoAutoCad
#[test]
fn cad22_lido_com_as_ligacoes_do_autocad() {
    for arquivo in [
        "autocad-2020-cad22-r2018.dxf",
        "autocad-2020-cad22-r2000.dxf",
    ] {
        let leitura = comum::ler(arquivo);
        assert!(leitura.avisos.is_empty(), "{arquivo}: {:?}", leitura.avisos);
        let d = leitura.documento;
        assert!(d.tem_associacao, "{arquivo}: tem associação");
        for k in 1..=15 {
            conferir_ligacoes_cad22(&format!("c{k}"), &d, cota_n(&d, k));
        }
        // As entidades das ligações: c10 em pontos, c11 em inserções, c7 no círculo, c2 na polilinha.
        let alvo = |k: usize, ponta: usize| {
            let a = cota_do(&d, cota_n(&d, k)).ligacoes[ponta]
                .entidade
                .expect("ligada");
            entidade(&d, a).forma.clone()
        };
        assert!(matches!(alvo(10, 0), Forma2D::Ponto(_)), "c10 no ponto");
        assert!(
            matches!(alvo(11, 1), Forma2D::Insercao(_)),
            "c11 na inserção"
        );
        assert!(matches!(alvo(7, 1), Forma2D::Circulo(_)), "c7 no círculo");
        assert!(
            matches!(alvo(2, 0), Forma2D::Polilinha(_)),
            "c2 na polilinha"
        );
        let c12 = cota_do(&d, cota_n(&d, 12));
        assert_ne!(
            c12.ligacoes[0].entidade, c12.ligacoes[1].entidade,
            "c12 em duas linhas"
        );
    }
}

/// A entidade do modelo da forma dada com uma alça em `p`. O original: `EntidadeComAlca`.
fn entidade_com_alca(
    d: &Documento2D,
    forma: fn(&Forma2D) -> bool,
    p: (f64, f64),
) -> Id<Entidade2D> {
    d.modelo
        .iter()
        .filter(|e| forma(&e.forma))
        .find(|e| {
            alcas_da_entidade(e)
                .iter()
                .any(|a| (a.ponto.x - p.0).hypot(a.ponto.y - p.1) < 1e-6)
        })
        .map(|e| e.id)
        .unwrap_or_else(|| panic!("entidade com alça em {p:?} não existe"))
}

/// Seleciona `id` e arrasta a alça que está em `de` para `para`. O original: `ArrastarAlca`.
fn arrastar_alca(
    d: &mut Documento2D,
    id: Id<Entidade2D>,
    de: (f64, f64),
    para: (f64, f64),
) -> cad2d::edicao::ResultadoEdicao {
    let sel = so(id);
    let k = alcas_da_selecao(d, &sel)
        .iter()
        .position(|a| (a.alca.ponto.x - de.0).hypot(a.alca.ponto.y - de.1) < 1e-6)
        .unwrap_or_else(|| panic!("alça em {de:?} não existe"));
    let r = mover_alca(d, &sel, k, pt(para.0, para.1), &ganchos());
    assert!(r.mudou, "{}", r.mensagem());
    r
}

fn e_linha(f: &Forma2D) -> bool {
    matches!(f, Forma2D::Linha(_))
}
fn e_polilinha(f: &Forma2D) -> bool {
    matches!(f, Forma2D::Polilinha(_))
}
fn e_arco(f: &Forma2D) -> bool {
    matches!(f, Forma2D::Arco(_))
}
fn e_circulo(f: &Forma2D) -> bool {
    matches!(f, Forma2D::Circulo(_))
}
fn e_ponto(f: &Forma2D) -> bool {
    matches!(f, Forma2D::Ponto(_))
}
fn e_insercao(f: &Forma2D) -> bool {
    matches!(f, Forma2D::Insercao(_))
}

/// As edições do `gerar-autocad-cad22.scr`, feitas pelas alças do programa.
fn editar_como_o_cad22(d: &mut Documento2D) {
    let a = entidade_com_alca(d, e_linha, (0.0, 0.0));
    arrastar_alca(d, a, (50.0, 0.0), (50.0, 20.0));
    let a = entidade_com_alca(d, e_polilinha, (600.0, 0.0));
    arrastar_alca(d, a, (600.0, 0.0), (620.0, 0.0));
    let a = entidade_com_alca(d, e_arco, (1000.0, 0.0));
    arrastar_alca(d, a, (1000.0, 0.0), (1000.0, 20.0));
    let a = entidade_com_alca(d, e_circulo, (1500.0, 0.0));
    let r = arrastar_alca(d, a, (1500.0, 0.0), (1500.0, 20.0));
    assert!(
        r.mensagem().contains("não foi(ram) refeita(s)"),
        "raio e diâmetro avisam: {}",
        r.mensagem()
    );
    let a = entidade_com_alca(d, e_ponto, (2100.0, 0.0));
    arrastar_alca(d, a, (2100.0, 0.0), (2100.0, 20.0));
    let a = entidade_com_alca(d, e_insercao, (2600.0, 0.0));
    arrastar_alca(d, a, (2600.0, 0.0), (2600.0, 20.0));
    let a = entidade_com_alca(d, e_linha, (3200.0, 0.0));
    arrastar_alca(d, a, (3250.0, 25.0), (3250.0, 45.0));
    let a = entidade_com_alca(d, e_linha, (3500.0, 0.0));
    let r = arrastar_alca(d, a, (3550.0, 0.0), (3550.0, 20.0));
    assert_eq!(r.mensagem(), "", "c13 (não associativa) não acompanha");
    let a = entidade_com_alca(d, e_linha, (4000.0, 0.0));
    arrastar_alca(d, a, (4050.0, 0.0), (4050.0, 20.0));
    let a = entidade_com_alca(d, e_linha, (4500.0, 0.0));
    arrastar_alca(d, a, (4540.0, 30.0), (4540.0, 50.0));
}

/// Teste.edicao.pas: `Cad22EditadoComoAutoCad`. As cotas do cad22 depois de as entidades serem
/// movidas pelas alças saem como o AutoCAD 2020 deixou (13, 14, 10, medida), cota a cota; raio e
/// diâmetro continuam ligados mas não são redesenhados (o programa avisou).
// Pascal: TTesteEdicao.Cad22EditadoComoAutoCad
#[test]
fn cad22_editado_como_autocad() {
    let mut d = doc("autocad-2020-cad22-r2018.dxf");
    editar_como_o_cad22(&mut d);
    for k in 1..=15 {
        let c = cota_do(&d, cota_n(&d, k));
        let nome = format!("c{k}");
        let depois = resultado_cad22("depois", &nome);
        if !matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) {
            // Raio e diâmetro (c7, c8): a ligação fica, mas o programa não redesenha (avisou): os
            // pontos 15 e 10 ficam os de antes (o AutoCAD os levou 20 em Y).
            assert!(c.ligada(), "{nome}: continua ligada");
            let antes = resultado_cad22("antes", &nome);
            let q = ponto_do_resultado(&antes, "15");
            perto(q.x, c.ponto15.x, 1e-6);
            perto(q.y, c.ponto15.y, 1e-6);
            let q = ponto_do_resultado(&antes, "10");
            perto(q.x, c.ponto_definicao.x, 1e-6);
            perto(q.y, c.ponto_definicao.y, 1e-6);
            let q = ponto_do_resultado(&depois, "15");
            assert!(
                (q.y - c.ponto15.y - 20.0).abs() < 1e-6,
                "{nome}: o AutoCAD levou o 15"
            );
            continue;
        }
        for (grupo, p) in [("13", c.ponto13), ("14", c.ponto14)] {
            let q = ponto_do_resultado(&depois, grupo);
            assert!(
                (q.x - p.x).abs() < 1e-6 && (q.y - p.y).abs() < 1e-6,
                "{nome}: {grupo}: AutoCAD ({}, {}), programa ({}, {})",
                q.x,
                q.y,
                p.x,
                p.y
            );
        }
        perto(numero(&campo(&depois, "42", 1, 0)), c.medida, 1e-6);
        // c3 (vertical, só a origem 13 andou 20 em X): o 10 vai de 630 a 650, como no AutoCAD (a
        // linha de cota guarda a distância à origem mais próxima).
        let q = ponto_do_resultado(&depois, "10");
        assert!(
            (q.x - c.ponto_definicao.x).abs() < 1e-6 && (q.y - c.ponto_definicao.y).abs() < 1e-6,
            "{nome}: 10: AutoCAD ({}, {}), programa ({}, {})",
            q.x,
            q.y,
            c.ponto_definicao.x,
            c.ponto_definicao.y
        );
    }
}

/// Teste.edicao.pas: `Cad22IdaEVoltaMantemLigacoes`. Gravar e reler o cad22 mantém as ligações
/// (entidade, osnap, marcador, parâmetro e o ponto da ligação) e a c13 continua não associativa.
// Pascal: TTesteEdicao.Cad22IdaEVoltaMantemLigacoes
#[test]
fn cad22_ida_e_volta_mantem_ligacoes() {
    let d = doc("autocad-2020-cad22-r2018.dxf");
    let leitura = volta(&d);
    assert!(
        leitura.avisos.is_empty(),
        "sem avisos: {:?}",
        leitura.avisos
    );
    let v = leitura.documento;
    assert!(v.tem_associacao, "tem associação");
    let (ia, iv) = (IndiceEntidades::novo(&d), IndiceEntidades::novo(&v));
    for k in 1..=15 {
        let (a, b) = (cota_do(&d, cota_n(&d, k)), cota_do(&v, cota_n(&v, k)));
        for j in 0..4 {
            let (la, lb) = (&a.ligacoes[j], &b.ligacoes[j]);
            assert_eq!(
                la.entidade.is_some(),
                lb.entidade.is_some(),
                "c{k} ponta {j} ligada"
            );
            let (Some(ea), Some(eb)) = (la.entidade, lb.entidade) else {
                continue;
            };
            let (xa, xb) = (ia.entidade(&d, ea).unwrap(), iv.entidade(&v, eb).unwrap());
            assert_eq!(xa.nome_dxf(), xb.nome_dxf(), "c{k} ponta {j} classe");
            assert_eq!(la.osnap, lb.osnap, "c{k} ponta {j} osnap");
            assert_eq!(la.marcador, lb.marcador, "c{k} ponta {j} marcador");
            perto(la.parametro, lb.parametro, 1e-12);
            // O Z do ponto da ligação (0 ou 2E50) volta igual, em escala relativa.
            assert!(
                (la.ponto.z - lb.ponto.z).abs() <= 1e36,
                "c{k} ponta {j} Z do ponto"
            );
            let (pa, pb) = (
                ponto_da_ligacao(xa, la).unwrap(),
                ponto_da_ligacao(xb, lb).unwrap(),
            );
            perto(pa.x, pb.x, 1e-9);
            perto(pa.y, pb.y, 1e-9);
        }
    }
    assert!(
        !cota_do(&v, cota_n(&v, 13)).ligada(),
        "c13 continua não associativa"
    );
}

/// Teste.edicao.pas: `DimassocComHandlesCoerentes`. Todo handle é único; todo 330, 331 e 360 aponta
/// para um handle do arquivo; 14 objetos `DIMASSOC`.
// Pascal: TTesteEdicao.DimassocComHandlesCoerentes
#[test]
fn dimassoc_com_handles_coerentes() {
    let d = doc("autocad-2020-cad22-r2018.dxf");
    let texto = String::from_utf8(gravar(&d)).expect("DXF em UTF-8");
    let linhas: Vec<&str> = texto.lines().collect();
    let mut handles: HashSet<&str> = HashSet::new();
    let mut k = 0;
    while k + 1 < linhas.len() {
        let cod = linhas[k].trim();
        if (cod == "5" || cod == "105") && (k == 0 || linhas[k - 1] != "$HANDSEED") {
            assert!(
                handles.insert(linhas[k + 1]),
                "handle repetido {}",
                linhas[k + 1]
            );
        }
        k += 2;
    }
    let (mut assocs, mut k) = (0, 0);
    while k + 1 < linhas.len() {
        let cod = linhas[k].trim();
        if matches!(cod, "330" | "331" | "360") && linhas[k + 1] != "0" {
            assert!(
                handles.contains(linhas[k + 1]),
                "{cod} {} (linha {}) aponta para handle do arquivo",
                linhas[k + 1],
                k + 2
            );
        }
        if cod == "0" && linhas[k + 1] == "DIMASSOC" {
            assocs += 1;
        }
        k += 2;
    }
    assert_eq!(assocs, 14, "objetos DIMASSOC");
    assert!(linhas.contains(&"AcDbDimAssoc"), "classe DIMASSOC");
    assert!(
        linhas.contains(&"AcDbVariableDictionary"),
        "variável DIMASSOC"
    );
}

/// Teste.edicao.pas: `DesfazerDevolveALigacao`. Arrastar a origem 1 da cota solta só essa ponta; a
/// linha andando depois leva só a origem 2; dois desfazeres devolvem a ligação e o arquivo, byte a
/// byte.
// Pascal: TTesteEdicao.DesfazerDevolveALigacao
#[test]
fn desfazer_devolve_a_ligacao() {
    let original = doc("autocad-2020-cad22-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let c1 = cota_n(&original, 1);
    let l1 = cota_do(&original, c1).ligacoes[0]
        .entidade
        .expect("c1 ligada");
    let antes = gravar(&original);
    let r = c.editar("Mover origem", |d| {
        mover(d, c1, TipoAlca::Origem1, 0, pt(-10.0, 0.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    let cota = cota_do(c.doc(), c1);
    assert!(cota.ligacoes[0].entidade.is_none(), "ponta 0 solta");
    assert_eq!(cota.ligacoes[1].entidade, Some(l1), "ponta 1 ligada");
    // A linha andando agora leva só a origem 2.
    let r = c.editar("Mover linha", |d| {
        arrastar_alca(d, l1, (50.0, 0.0), (50.0, 20.0))
    });
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    let cota = cota_do(c.doc(), c1);
    perto(-10.0, cota.ponto13.x, 1e-9);
    perto(0.0, cota.ponto13.y, 1e-9);
    perto(20.0, cota.ponto14.y, 1e-9);
    assert!(c.desfazer());
    assert!(c.desfazer());
    let cota = cota_do(c.doc(), c1);
    assert_eq!(
        cota.ligacoes[0].entidade,
        Some(l1),
        "ponta 0 ligada de novo"
    );
    assert!(gravar(c.doc()) == antes, "volta byte a byte");
    igual("desfeito", c.doc(), &original);
}

/// Teste.edicao.pas: `ExemploCad22ParaOAutoCad`. O cad22 lido e gravado pelo programa (ida e volta),
/// o cad16 sem associação gravado (ligações pela posição) e o cad22 editado (a origem 1 da c1
/// arrastada e a l3 apagada) ficam em `target/tmp/cad2d-edicao` para a auditoria (ezdxf no CI; no
/// AutoCAD, `AUDIT` à mão). Conferido aqui: cada um relido tem as ligações que se espera.
// Pascal: TTesteEdicao.ExemploCad22ParaOAutoCad
#[test]
fn exemplo_cad22_para_o_autocad() {
    let d = doc("autocad-2020-cad22-r2018.dxf");
    let bytes = gravar_exemplo(&d, "cad22-ida-volta.dxf");
    let v = cad2d::ler_dxf(&bytes).unwrap().documento;
    assert_eq!(
        (1..=15)
            .filter(|&k| cota_do(&v, cota_n(&v, k)).ligada())
            .count(),
        14
    );

    let d = cad16_sem_ligacoes();
    let bytes = gravar_exemplo(&d, "cad22-posicao-cad16.dxf");
    let v = cad2d::ler_dxf(&bytes).unwrap().documento;
    assert!(v.tem_associacao);
    assert!(
        cota_do(&v, cota_n(&v, 4)).ligada(),
        "a c4 sai ligada pela posição"
    );

    // Editado pelo programa: a origem 1 da c1 arrastada para (-10, 0) (a ponta 0 solta) e a entidade
    // da ponta 2 da c12 apagada (a ponta 1 solta); o arquivo guarda as pontas que sobraram.
    let mut d = doc("autocad-2020-cad22-r2018.dxf");
    let c1 = cota_n(&d, 1);
    mover_ok(&mut d, c1, TipoAlca::Origem1, 0, pt(-10.0, 0.0), "origem 1");
    let c12 = cota_n(&d, 12);
    let alvo = cota_do(&d, c12).ligacoes[1].entidade.expect("c12 ligada");
    let r = cad2d::edicao::apagar_entidades(&mut d, &so(alvo));
    assert!(r.mudou, "{}", r.mensagem());
    let (a, b) = (cota_do(&d, c1), cota_do(&d, c12));
    assert!(
        a.ligada() && a.ligacoes[0].entidade.is_none(),
        "c1 meio ligada"
    );
    assert!(
        b.ligada() && b.ligacoes[1].entidade.is_none(),
        "c12 meio ligada"
    );
    let bytes = gravar_exemplo(&d, "cad22-editado.dxf");
    let v = cad2d::ler_dxf(&bytes).unwrap().documento;
    let (a, b) = (cota_do(&v, cota_n(&v, 1)), cota_do(&v, cota_n(&v, 12)));
    assert!(a.ligacoes[0].entidade.is_none() && a.ligacoes[1].entidade.is_some());
    assert!(b.ligacoes[1].entidade.is_none() && b.ligacoes[0].entidade.is_some());
}

/// Teste.edicao.pas: `Cad22SalvoPeloAutoCadMantemLigacoes`. O cad22 gravado pelo programa, aberto e
/// salvo pelo AutoCAD 2020 (`testes\dxf\conferir-dimassoc.ps1` do original): relido aqui, as ligações
/// são as do cad22 original e a edição ainda leva as cotas.
// Pascal: TTesteEdicao.Cad22SalvoPeloAutoCadMantemLigacoes
#[test]
fn cad22_salvo_pelo_autocad_mantem_ligacoes() {
    let leitura = comum::ler("autocad-2020-cad22-salvo-autocad-r2018.dxf");
    assert!(
        leitura.avisos.is_empty(),
        "sem avisos: {:?}",
        leitura.avisos
    );
    let mut d = leitura.documento;
    assert!(d.tem_associacao, "tem associação");
    for k in 1..=15 {
        conferir_ligacoes_cad22(&format!("c{k}"), &d, cota_n(&d, k));
    }
    let a = entidade_com_alca(&d, e_linha, (0.0, 0.0));
    let r = arrastar_alca(&mut d, a, (50.0, 0.0), (50.0, 20.0));
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.", "c1 acompanha");
    perto(20.0, cota_do(&d, cota_n(&d, 1)).ponto13.y, 1e-9);
}

/// O tipo da ligação (a entidade 2D) é o único que existe nesta etapa; a ligação solta não tem alvo.
#[test]
fn alvo_da_ligacao_so_existe_para_ponta_ligada() {
    use cad2d::edicao::{AlvoDaLigacao, alvo_da_ligacao, ponta_ligada_a};
    let d = doc("autocad-2020-cad22-r2018.dxf");
    let c1 = cota_do(&d, cota_n(&d, 1));
    let l1 = c1.ligacoes[0].entidade.unwrap();
    assert_eq!(
        alvo_da_ligacao(&c1.ligacoes[0]),
        Some(AlvoDaLigacao::Entidade(l1))
    );
    assert_eq!(alvo_da_ligacao(&LigacaoCota::default()), None);
    assert!(ponta_ligada_a(c1, 0, l1) && ponta_ligada_a(c1, 1, l1));
    assert!(!ponta_ligada_a(c1, 2, l1) && !ponta_ligada_a(c1, 9, l1));
    let c: &Cota = c1;
    assert!(c.ligada());
}
