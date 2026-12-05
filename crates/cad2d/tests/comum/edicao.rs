//! Ajudantes dos testes da edição (etapa 3B): achar a cota ou a linha K do modelo, montar a
//! seleção e mover a alça pelo tipo.
#![allow(dead_code)]

use cad2d::GanchosCotas;
use cad2d::documento::{
    Cota, CotaExt, Documento2D, Entidade2D, Forma2D, Id, Linha, Ponto2D, Vetor3D,
};
use cad2d::edicao::{ResultadoEdicao, TipoAlca, alcas_da_selecao, mover_alca};
use cad2d::selecao::Selecao;
use modelo::{Desenho2D, DonoDesenho, Projeto};

pub fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

/// A `k`-ésima entidade do modelo para a qual `serve` é verdadeiro (contando de 1).
fn n_do_modelo(
    d: &Documento2D,
    k: usize,
    serve: impl Fn(&Forma2D) -> bool,
    nome: &str,
) -> Id<Entidade2D> {
    d.modelo
        .iter()
        .filter(|e| serve(&e.forma))
        .nth(k - 1)
        .map(|e| e.id)
        .unwrap_or_else(|| panic!("{nome} {k} não existe"))
}

/// A `k`-ésima cota do modelo (contando de 1).
pub fn cota_n(d: &Documento2D, k: usize) -> Id<Entidade2D> {
    n_do_modelo(d, k, |f| matches!(f, Forma2D::Cota(_)), "cota")
}

/// A `k`-ésima linha do modelo (contando de 1).
pub fn linha_n(d: &Documento2D, k: usize) -> Id<Entidade2D> {
    n_do_modelo(d, k, |f| matches!(f, Forma2D::Linha(_)), "linha")
}

pub fn entidade(d: &Documento2D, id: Id<Entidade2D>) -> &Entidade2D {
    d.listas()
        .flat_map(<[Entidade2D]>::iter)
        .find(|e| e.id == id)
        .expect("entidade no documento")
}

pub fn cota_do(d: &Documento2D, id: Id<Entidade2D>) -> &Cota {
    match &entidade(d, id).forma {
        Forma2D::Cota(c) => c,
        o => panic!("não é cota: {o:?}"),
    }
}

/// Seleção só com a entidade.
pub fn so(id: Id<Entidade2D>) -> Selecao {
    let mut s = Selecao::nova();
    s.somar(id);
    s
}

pub fn ganchos() -> GanchosCotas {
    GanchosCotas::default()
}

/// O número (em `alcas_da_selecao`) da alça de tipo e índice dados da entidade.
pub fn numero_da_alca(
    d: &Documento2D,
    sel: &Selecao,
    tipo: TipoAlca,
    indice: usize,
) -> Option<usize> {
    alcas_da_selecao(d, sel)
        .iter()
        .position(|a| a.alca.tipo == tipo && a.alca.indice == indice)
}

/// Seleciona a entidade e leva a alça (tipo, índice) a `para`.
pub fn mover(
    d: &mut Documento2D,
    id: Id<Entidade2D>,
    tipo: TipoAlca,
    indice: usize,
    para: Ponto2D,
) -> ResultadoEdicao {
    let sel = so(id);
    let n = numero_da_alca(d, &sel, tipo, indice)
        .unwrap_or_else(|| panic!("a entidade não tem a alça {tipo:?} {indice}"));
    mover_alca(d, &sel, n, para, &ganchos())
}

/// O mesmo, exigindo que tenha mudado (com a mensagem na falha).
pub fn mover_ok(
    d: &mut Documento2D,
    id: Id<Entidade2D>,
    tipo: TipoAlca,
    indice: usize,
    para: Ponto2D,
    nome: &str,
) -> ResultadoEdicao {
    let r = mover(d, id, tipo, indice, para);
    assert!(r.mudou, "{nome}: {}", r.mensagem());
    r
}

/// Os 17 passos do `gerar-autocad-cad15.scr`, pelas alças do programa: 15 movimentos de alça,
/// mais o texto da c7 de volta ao lugar padrão (DIMTEDIT Home) e a linha da c15. Cada passo é
/// uma edição do usuário (um passo do desfazer).
pub const PASSOS_DO_CAD15: usize = 17;

/// Aplica o passo `n` (de 0 a 16) do cad15. Devolve o resultado da edição.
pub fn passo_do_cad15(d: &mut Documento2D, n: usize) -> ResultadoEdicao {
    use TipoAlca::*;
    const MOVIMENTOS: [(usize, TipoAlca, (f64, f64)); 15] = [
        (2, Origem1, (180.0, 10.0)),
        (3, Origem2, (530.0, -10.0)),
        (4, LinhaCota2, (700.0, 50.0)),
        (5, Texto, (870.0, 60.0)),
        (6, Texto, (950.0, 60.0)),
        (7, Texto, (1270.0, 60.0)),
        (8, Texto, (1470.0, 60.0)),
        (8, Origem1, (1380.0, 0.0)),
        (9, Texto, (1670.0, 60.0)),
        (9, LinhaCota2, (1700.0, 90.0)),
        (10, Texto, (1860.0, 70.0)),
        (11, Origem1, (1990.0, -20.0)),
        (12, Texto, (2250.0, 70.0)),
        (13, Texto, (70.0, -240.0)),
        (14, Texto, (150.0, -240.0)),
    ];
    // Depois do movimento do texto da c7 (índice 5) vem o lugar padrão; a linha da c15 é a última.
    let ordem: Vec<Option<usize>> = (0..MOVIMENTOS.len())
        .flat_map(|k| {
            if k == 5 {
                vec![Some(k), None]
            } else {
                vec![Some(k)]
            }
        })
        .collect();
    let id7 = cota_n(d, 7);
    match ordem.get(n) {
        Some(Some(k)) => {
            let (cota, tipo, (x, y)) = MOVIMENTOS[*k];
            let id = cota_n(d, cota);
            mover(d, id, tipo, 0, pt(x, y))
        }
        Some(None) => cad2d::edicao::texto_no_lugar_padrao(d, &so(id7), &ganchos()),
        None if n == ordem.len() => {
            let id = cota_n(d, 15);
            mover(d, id, LinhaCota2, 0, pt(500.0, -320.0))
        }
        None => panic!("o cad15 tem {PASSOS_DO_CAD15} passos, não o passo {n}"),
    }
}

/// Todos os passos, em ordem, exigindo que cada um mude o documento.
pub fn editar_como_o_cad15(d: &mut Documento2D) {
    for n in 0..PASSOS_DO_CAD15 {
        let r = passo_do_cad15(d, n);
        assert!(r.mudou, "passo {n} do cad15: {}", r.mensagem());
    }
}

/// Um projeto com um desenho só, com o documento dado.
pub fn projeto_com(documento: Documento2D) -> (Projeto, Id<Desenho2D>) {
    let mut projeto = Projeto::novo("edicao");
    let (id, _) = projeto
        .transacao("novo desenho", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Planta".into(),
                documento,
            }))
        })
        .expect("inserir o desenho");
    (projeto, id)
}

/// O documento do desenho no projeto.
pub fn documento_de(projeto: &Projeto, desenho: Id<Desenho2D>) -> &Documento2D {
    &projeto.obter(desenho).expect("o desenho existe").documento
}

/// O cad16 como se fosse de outro programa: sem a associação (`tem_associacao` falso) e com todas
/// as cotas do modelo soltas. O original: `Cad16SemLigacoes`.
pub fn cad16_sem_ligacoes() -> Documento2D {
    let mut d = super::doc("autocad-2020-cad16-antes-r2018.dxf");
    d.tem_associacao = false;
    for e in &mut d.modelo {
        if let Forma2D::Cota(c) = &mut e.forma {
            c.soltar_de(None);
        }
    }
    d
}

/// Acrescenta uma linha ao modelo e devolve o `Id`. O original: `NovaLinha`.
pub fn nova_linha(d: &mut Documento2D, x0: f64, y0: f64, x1: f64, y1: f64) -> Id<Entidade2D> {
    let e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, 0.0),
        fim: Vetor3D::novo(x1, y1, 0.0),
    }));
    let id = e.id;
    d.modelo.push(e);
    id
}

/// A pasta onde os testes deixam os DXF editados para auditar (o que o original chamava
/// `bin\exemplos`): `target/tmp/cad2d-edicao`. O CI roda `auditar_ezdxf.py` nela.
pub fn pasta_dos_exemplos() -> std::path::PathBuf {
    let p = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cad2d-edicao");
    std::fs::create_dir_all(&p).expect("criar a pasta dos exemplos");
    p
}

/// Grava o documento (com os ganchos reais) em `pasta_dos_exemplos()/nome` e devolve os bytes.
pub fn gravar_exemplo(d: &Documento2D, nome: &str) -> Vec<u8> {
    let bytes = cad2d::gravar_dxf_com_cotas(d)
        .expect("gravar o exemplo")
        .bytes;
    std::fs::write(pasta_dos_exemplos().join(nome), &bytes).expect("escrever o exemplo");
    bytes
}
