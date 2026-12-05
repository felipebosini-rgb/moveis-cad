//! Desfazer e refazer das edições (etapa 3B), pelo `Projeto::transacao` e o `Historico` do
//! `modelo`: não há pilha de desfazer própria do cad2d. Cada edição é uma transação sobre o
//! `Desenho2D` do projeto (`editar_desenho`) e o registro (o desenho inteiro, antes e depois) vai
//! para o histórico. O custo disso está em `docs/cad2d-rastreio.md`, "Capacidade" e "Etapa 3B".
//!
//! O que depende da cota ligada (a linha cotada que arrasta a cota, desfazer que devolve a ligação,
//! apagar que solta a cota) é da parte C.

mod comum;

use cad2d::cotas::nova_cota_linear;
use cad2d::documento::{Camada, Insercao};
use cad2d::documento::{Documento2D, Entidade2D, Forma2D, Id, Janela, LigacaoCota, Linha, Vetor3D};
use cad2d::edicao::{
    Recusa, TipoAlca, apagar_camada, apagar_entidades, congelar_camada, definir_escala_tipos_linha,
    editar_desenho, mudar_texto_cota, renomear_camada,
};
use cad2d::selecao::Selecao;
use comum::edicao::*;
use comum::{doc, gravar};
use modelo::{Desenho2D, Historico, Projeto};

/// O desenho do projeto, o histórico e o documento de antes, para comparar.
struct Cena {
    projeto: Projeto,
    historico: Historico,
    desenho: Id<Desenho2D>,
}

impl Cena {
    fn nova(documento: Documento2D) -> Self {
        Self::com_limite(documento, 200)
    }

    fn com_limite(documento: Documento2D, limite: usize) -> Self {
        let (projeto, desenho) = projeto_com(documento);
        Cena {
            projeto,
            historico: Historico::novo(limite),
            desenho,
        }
    }

    fn doc(&self) -> &Documento2D {
        documento_de(&self.projeto, self.desenho)
    }

    /// Uma edição do usuário: um passo do histórico se mudou algo.
    fn editar<R>(&mut self, nome: &str, f: impl FnOnce(&mut Documento2D) -> R) -> R {
        editar_desenho(
            &mut self.projeto,
            &mut self.historico,
            self.desenho,
            nome,
            f,
        )
        .expect("a edição passa na validação do projeto")
    }

    fn desfazer(&mut self) -> bool {
        self.historico
            .desfazer(&mut self.projeto)
            .expect("desfazer")
            .is_some()
    }

    fn refazer(&mut self) -> bool {
        self.historico
            .refazer(&mut self.projeto)
            .expect("refazer")
            .is_some()
    }
}

/// O mesmo documento em todos os sentidos: `==` e o DXF gravado, byte a byte.
fn igual(nome: &str, a: &Documento2D, b: &Documento2D) {
    assert!(a == b, "{nome}: documentos diferentes");
    assert!(gravar(a) == gravar(b), "{nome}: DXF diferente");
}

/// Teste.edicao.pas: `DesfazerLinhaCotadaVoltaByteAByte`, a parte sem a cota ligada: mudar a
/// origem da cota, a ponta da linha e mover a linha inteira, e desfazer cada um volta o documento
/// idêntico. (A cota que acompanha a linha é da parte C.)
// Pascal: TTesteEdicao.DesfazerLinhaCotadaVoltaByteAByte (em parte)
#[test]
fn desfazer_linha_cotada_volta_byte_a_byte() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let (cota1, linha1, linha2) = (
        cota_n(&original, 1),
        linha_n(&original, 1),
        linha_n(&original, 2),
    );
    let nome = cota_do(&original, cota1).nome_bloco.clone();
    let indice_do_bloco = original
        .blocos
        .iter()
        .position(|b| b.nome.eq_ignore_ascii_case(&nome))
        .unwrap();
    let n = original.blocos.len();

    // A origem da cota: o bloco é novo, no mesmo lugar da lista e com o mesmo nome.
    let r = c.editar("Mover origem", |d| {
        mover(d, cota1, TipoAlca::Origem1, 0, pt(5.0, 3.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(c.doc().blocos.len(), n, "mesmo número de blocos");
    assert_eq!(
        cota_do(c.doc(), cota1).nome_bloco,
        nome,
        "mesmo nome do bloco"
    );
    assert_eq!(
        c.doc()
            .blocos
            .iter()
            .position(|b| b.nome.eq_ignore_ascii_case(&nome)),
        Some(indice_do_bloco),
        "mesmo lugar do bloco"
    );
    assert_ne!(
        c.doc().blocos[indice_do_bloco],
        original.blocos[indice_do_bloco],
        "bloco novo"
    );
    for (k, (a, b)) in original.blocos.iter().zip(&c.doc().blocos).enumerate() {
        if k != indice_do_bloco {
            assert_eq!(a, b, "bloco {k} intocado");
        }
    }
    for k in 2..=11 {
        assert!(
            !cota_do(c.doc(), cota_n(c.doc(), k)).desatualizada,
            "cota {k} não marcada"
        );
    }
    assert_eq!(c.historico.passos_desfazer(), 1);
    assert!(c.desfazer(), "um passo");
    assert!(!c.historico.pode_desfazer(), "só um passo");
    igual("origem da cota", c.doc(), &original);

    // A ponta da linha (a cota ligada, parte C, não é refeita aqui).
    let r = c.editar("Mover ponta", |d| {
        mover(d, linha1, TipoAlca::Ponta, 1, pt(120.0, 10.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_ne!(c.doc(), &original);
    let depois_da_ponta = c.doc().clone();
    assert!(c.desfazer());
    igual("ponta da linha", c.doc(), &original);

    // Refazer devolve o "depois", igual ao que estava.
    assert!(c.refazer());
    igual("refazer a ponta", c.doc(), &depois_da_ponta);
    assert!(c.desfazer());

    // Mover a linha inteira.
    let r = c.editar("Mover linha", |d| {
        mover(d, linha2, TipoAlca::Mover, 0, pt(260.0, 20.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert!(c.desfazer());
    igual("linha inteira", c.doc(), &original);
    assert!(!c.historico.pode_desfazer());
    assert!(c.historico.pode_refazer());
}

/// Teste.edicao.pas: `DesfazerVoltaOBlocoAntigo`. Mover o texto da cota 5: o bloco novo ocupa o
/// lugar do antigo; desfazer devolve o antigo (igual), no mesmo lugar.
// Pascal: TTesteEdicao.DesfazerVoltaOBlocoAntigo
#[test]
fn desfazer_volta_o_bloco_antigo() {
    let original = doc("autocad-2020-cad15-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let cota = cota_n(&original, 5);
    let nome = cota_do(&original, cota).nome_bloco.clone();
    let lugar = |d: &Documento2D| {
        d.blocos
            .iter()
            .position(|b| b.nome.eq_ignore_ascii_case(&nome))
    };
    let antigo = original.bloco(&nome).cloned().unwrap();
    let r = c.editar("Mover texto", |d| {
        mover(d, cota, TipoAlca::Texto, 0, pt(870.0, 60.0))
    });
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(
        cota_do(c.doc(), cota).nome_bloco,
        nome,
        "mesmo nome de bloco"
    );
    assert_eq!(lugar(c.doc()), lugar(&original), "mesmo lugar na lista");
    assert_eq!(c.doc().blocos.len(), original.blocos.len());
    assert_ne!(c.doc().bloco(&nome), Some(&antigo), "bloco novo");
    assert!(c.historico.pode_desfazer());
    assert!(c.desfazer());
    assert_eq!(c.doc().bloco(&nome), Some(&antigo), "o bloco antigo voltou");
    assert_eq!(lugar(c.doc()), lugar(&original), "mesmo lugar");
    assert!(!cota_do(c.doc(), cota).texto_movido);
    igual("bloco antigo", c.doc(), &original);
    assert!(!c.desfazer(), "nada mais a desfazer");
}

/// Teste.edicao.pas: `DesfazerVariosPassos`: os 17 passos do cad15, um a um, e desfazer um a um
/// até o documento lido, igual byte a byte; depois refazer tudo chega ao editado.
// Pascal: TTesteEdicao.DesfazerVariosPassos
#[test]
fn desfazer_varios_passos() {
    let original = doc("autocad-2020-cad15-antes-r2018.dxf");
    let mut esperado = original.clone();
    editar_como_o_cad15(&mut esperado);
    let mut c = Cena::nova(original.clone());
    let mut passos = Vec::new();
    for n in 0..PASSOS_DO_CAD15 {
        let r = c.editar(&format!("Passo {n}"), |d| passo_do_cad15(d, n));
        assert!(r.mudou, "passo {n}: {}", r.mensagem());
        passos.push(c.doc().clone());
    }
    assert_eq!(
        c.historico.passos_desfazer(),
        17,
        "17 passos (c7, c8 e c9 têm dois)"
    );
    assert_ne!(gravar(c.doc()), gravar(&original), "mudou");
    // Os `Id` das entidades novas dos blocos redesenhados são sorteados a cada edição: o que tem de
    // ser igual ao editar direto é o arquivo, não o `Id`.
    assert_eq!(
        gravar(c.doc()),
        gravar(&esperado),
        "pelo histórico = direto"
    );
    // Desfazer passo a passo: cada estado é o de antes do passo.
    for n in (0..PASSOS_DO_CAD15).rev() {
        assert!(c.desfazer(), "desfez {n}");
        let antes = if n == 0 { &original } else { &passos[n - 1] };
        assert!(c.doc() == antes, "estado depois de desfazer o passo {n}");
    }
    assert!(!c.historico.pode_desfazer(), "acabou");
    igual("igual ao lido", c.doc(), &original);
    assert_eq!(c.historico.passos_refazer(), 17);
    // Refazer tudo.
    for (n, estado) in passos.iter().enumerate() {
        assert!(c.refazer(), "refez {n}");
        assert!(c.doc() == estado, "estado depois de refazer {n}");
    }
    assert!(!c.refazer());
    assert!(
        c.doc() == &passos[PASSOS_DO_CAD15 - 1],
        "refeito = o editado"
    );
    assert_eq!(gravar(c.doc()), gravar(&esperado));
}

/// Teste.edicao.pas: `AlcaQueNaoMudaNadaNaoEmpilha`, a parte do histórico. Edição recusada, ou
/// que deixa o documento igual, não entra no histórico e não apaga o que há para refazer.
// Pascal: TTesteEdicao.AlcaQueNaoMudaNadaNaoEmpilha
#[test]
fn alca_que_nao_muda_nada_nao_empilha() {
    let original = doc("autocad-2020-cad15-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let cota = cota_n(&original, 1);
    let antes = c.projeto.clone();
    // No mesmo lugar: nada muda.
    let r = c.editar("Mover origem", |d| {
        mover(d, cota, TipoAlca::Origem1, 0, pt(0.0, 0.0))
    });
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(!c.historico.pode_desfazer(), "nada a desfazer");
    assert_eq!(c.historico.passos_desfazer(), 0);
    assert!(c.projeto == antes, "o projeto é o mesmo");
    // Sem seleção, ou alça que não existe, ou texto sem seleção: recusa e nada empilha.
    let r = c.editar("Mover alça", |d| {
        cad2d::edicao::mover_alca(d, &Selecao::nova(), 0, pt(1.0, 1.0), &ganchos())
    });
    assert!(r.recusado_por(&Recusa::NadaSelecionado));
    let r = c.editar("Mudar texto", |d| {
        mudar_texto_cota(d, &Selecao::nova(), "x", &ganchos())
    });
    assert!(r.recusado_por(&Recusa::NadaSelecionado));
    let r = c.editar("Apagar", |d| apagar_entidades(d, &Selecao::nova()));
    assert!(r.recusado_por(&Recusa::NadaSelecionado));
    assert!(!c.historico.pode_desfazer());
    assert!(c.projeto == antes);

    // Com um passo desfeito (há o que refazer), a edição que não muda nada não apaga o refazer.
    let r = c.editar("Mover texto", |d| {
        mover(d, cota, TipoAlca::Texto, 0, pt(40.0, 40.0))
    });
    assert!(r.mudou);
    assert!(c.desfazer());
    assert!(c.historico.pode_refazer());
    let r = c.editar("Mover origem", |d| {
        mover(d, cota, TipoAlca::Origem1, 0, pt(0.0, 0.0))
    });
    assert!(!r.mudou);
    assert!(c.historico.pode_refazer(), "o que há para refazer continua");
    assert!(!c.historico.pode_desfazer());
    // Uma edição que muda de verdade limpa o refazer.
    let r = c.editar("Mover texto", |d| {
        mover(d, cota, TipoAlca::Texto, 0, pt(50.0, 40.0))
    });
    assert!(r.mudou);
    assert!(!c.historico.pode_refazer());
    assert_eq!(c.historico.passos_desfazer(), 1);
}

/// Teste.edicao.pas: `MaisDeCemPassosContinuaModificado`, traduzido para o limite do `Historico`
/// (o programa em Pascal tinha 100; o do `modelo` é o que o histórico recebe, 200 por padrão).
/// Passou do limite: desfazer tudo volta só `limite` passos e o documento continua diferente do
/// aberto; o programa que mostra "modificado" compara com o estado gravado, não com o histórico.
// Pascal: TTesteEdicao.MaisDeCemPassosContinuaModificado
#[test]
fn mais_passos_que_o_limite_continua_modificado() {
    let original = doc("autocad-2020-cad15-antes-r2018.dxf");
    let limite = 10;
    let mut c = Cena::com_limite(original.clone(), limite);
    let cota = cota_n(&original, 1);
    for k in 1..=limite + 1 {
        let x = 40.0 + k as f64;
        let r = c.editar(&format!("Passo {k}"), |d| {
            mover(d, cota, TipoAlca::Texto, 0, pt(x, 40.0))
        });
        assert!(r.mudou, "mudança {k}: {}", r.mensagem());
    }
    assert_eq!(c.historico.passos_desfazer(), limite, "o mais antigo saiu");
    let mut desfeitos = 0;
    while c.desfazer() {
        desfeitos += 1;
    }
    assert_eq!(desfeitos, limite, "só os últimos passos voltam");
    assert!(
        c.doc() != &original,
        "o estado aberto não voltou: continua modificado"
    );
    // O primeiro passo mudou o texto para 41: é o estado em que o desfazer parou.
    let t = cota_do(c.doc(), cota);
    assert!((t.ponto_texto.x - 41.0).abs() < 1e-9, "{:?}", t.ponto_texto);
    // Gravar nesse ponto e mudar e desfazer de novo funciona normalmente.
    let gravado = c.doc().clone();
    let r = c.editar("Mais um", |d| {
        mover(d, cota, TipoAlca::Texto, 0, pt(500.0, 40.0))
    });
    assert!(r.mudou);
    assert!(c.desfazer());
    igual("voltou ao gravado", c.doc(), &gravado);
}

/// O limite padrão do histórico é o que vale para o programa: 200 passos, com o documento de
/// verdade.
#[test]
fn limite_padrao_de_duzentos_passos_com_o_cad15() {
    let original = doc("autocad-2020-cad15-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    assert_eq!(c.historico.limite(), 200);
    let cota = cota_n(&original, 1);
    for k in 1..=201 {
        let x = 40.0 + f64::from(k);
        assert!(
            c.editar("Mover texto", |d| mover(
                d,
                cota,
                TipoAlca::Texto,
                0,
                pt(x, 40.0)
            ))
            .mudou
        );
    }
    let mut desfeitos = 0;
    while c.desfazer() {
        desfeitos += 1;
    }
    assert_eq!(desfeitos, 200);
    assert!(c.doc() != &original);
}

/// Desfazer apagar devolve cada entidade na mesma posição da lista, com o mesmo `Id`, e o bloco
/// `*D` da cota apagada. Refazer apaga de novo.
// Pascal: TTesteSelecao.ApagarVariasEDesfazer (parte do desfazer)
#[test]
fn desfazer_apagar_devolve_na_mesma_posicao_com_o_mesmo_id() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let n = original.modelo.len();
    for volta in 0..2 {
        let mut c = Cena::nova(original.clone());
        let mut s = Selecao::nova();
        for k in (0..n).rev() {
            if volta == 1 || k % 2 == 1 {
                s.somar(original.modelo[k].id);
            }
        }
        let r = c.editar("Apagar", |d| apagar_entidades(d, &s));
        assert!(r.mudou, "{}", r.mensagem());
        let depois = c.doc().clone();
        assert!(depois.modelo.len() < n);
        assert!(
            depois.blocos.len() < original.blocos.len(),
            "os blocos das cotas saíram"
        );
        assert!(c.desfazer());
        let ids: Vec<_> = c.doc().modelo.iter().map(|e| e.id).collect();
        let ids_antes: Vec<_> = original.modelo.iter().map(|e| e.id).collect();
        assert_eq!(ids, ids_antes, "os mesmos Id, na mesma ordem");
        igual("apagar", c.doc(), &original);
        assert!(c.refazer());
        igual("refazer o apagar", c.doc(), &depois);
        assert!(c.desfazer());
        igual("e desfazer de novo", c.doc(), &original);
    }
}

/// Teste.edicao.pas: `ApagarComDesfazer` (a parte do documento). Apagar a linha, depois a cota,
/// e desfazer um a um: cada uma volta no lugar, e o bloco da cota também.
// Pascal: TTesteEdicao.ApagarComDesfazer (parte do documento)
#[test]
fn apagar_em_dois_passos_e_desfazer() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let (l, k) = (linha_n(&original, 1), cota_n(&original, 1));
    assert!(
        c.editar("Apagar linha", |d| apagar_entidades(d, &so(l)))
            .mudou
    );
    let sem_a_linha = c.doc().clone();
    assert!(
        c.editar("Apagar cota", |d| apagar_entidades(d, &so(k)))
            .mudou
    );
    assert_eq!(c.doc().blocos.len(), original.blocos.len() - 1);
    assert!(c.desfazer());
    igual("a cota voltou", c.doc(), &sem_a_linha);
    assert!(c.desfazer());
    igual("a linha voltou", c.doc(), &original);
    let ids: Vec<_> = c.doc().modelo.iter().map(|e| e.id).collect();
    assert_eq!(
        ids[original.modelo.iter().position(|e| e.id == l).unwrap()],
        l,
        "mesma posição"
    );
}

/// Desfazer apagar o contorno da janela devolve o contorno e a ligação da janela a ele.
#[test]
fn desfazer_apagar_o_contorno_da_janela_devolve_o_recorte() {
    let original = doc("autocad-2020-cad17-r2018.dxf");
    let (janela, contorno) = original
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) => j.contorno.map(|c| (e.id, c)),
            _ => None,
        })
        .expect("janela recortada");
    let mut c = Cena::nova(original.clone());
    assert!(
        c.editar("Apagar contorno", |d| apagar_entidades(d, &so(contorno)))
            .mudou
    );
    assert!(matches!(
        &c.doc().listas().flatten().find(|e| e.id == janela).unwrap().forma,
        Forma2D::Janela(j) if j.contorno.is_none()
    ));
    assert!(c.desfazer());
    igual("contorno de volta", c.doc(), &original);
}

/// Teste.selecao.pas: `DesfazerTiraDaSelecaoOQueSaiu`. A seleção não é do histórico: quem a
/// guarda a filtra com o documento depois de desfazer, e o que não existe mais sai.
// Pascal: TTesteSelecao.DesfazerTiraDaSelecaoOQueSaiu
#[test]
fn desfazer_tira_da_selecao_o_que_saiu() {
    let original = doc("autocad-2020-cad20-r2018.dxf");
    let (a, b) = (original.modelo[0].id, original.modelo[1].id);
    let mut c = Cena::nova(original.clone());
    let mut s = so(a);
    assert!(c.editar("Apagar", |d| apagar_entidades(d, &s)).mudou);
    s.somar(b);
    s.somar(a); // apagada: não está no documento
    assert_eq!(s.filtrar(c.doc()), vec![a], "a apagada sai da seleção");
    assert_eq!(s.ids(), &[b]);
    // Desfazer: a existe de novo e volta a poder ser selecionada.
    assert!(c.desfazer());
    s.somar(a);
    assert!(s.filtrar(c.doc()).is_empty(), "todas existem de novo");
    assert_eq!(s.quantidade(), 2);
    // Apaga a, move uma alça de b, e desfaz só o movimento.
    assert!(c.editar("Apagar", |d| apagar_entidades(d, &so(a))).mudou);
    let sb = so(b);
    let r = c.editar("Mover alça", |d| {
        cad2d::edicao::mover_alca(d, &sb, 0, pt(1.0, -51.0), &ganchos())
    });
    assert!(r.mudou, "{}", r.mensagem());
    let mut s = Selecao::nova();
    s.somar_varias(&[b, a]);
    assert!(c.desfazer(), "desfaz só o movimento");
    assert_eq!(s.filtrar(c.doc()), vec![a], "a apagada sai da seleção");
    assert_eq!(s.unica(), Some(b), "a outra fica");
}

/// Teste.edicao.pas: `GravarDepoisDeDesfazerComEntidadePulada`. Documento com uma linha, uma
/// inserção de bloco que não existe e uma janela no modelo, e duas cotas ligadas a elas. Mudar o
/// texto e desfazer: as ligações à inserção e à janela continuam (o documento as guarda); gravar
/// pula essas duas entidades (e avisa), e o arquivo reaberto tem as cotas ligadas só à linha.
// Pascal: TTesteEdicao.GravarDepoisDeDesfazerComEntidadePulada
#[test]
fn gravar_depois_de_desfazer_com_entidade_pulada() {
    fn ligar(
        d: &mut Documento2D,
        cota: Id<Entidade2D>,
        k: usize,
        a: Id<Entidade2D>,
        parametro: f64,
    ) {
        let e = d.modelo.iter_mut().find(|e| e.id == cota).unwrap();
        let Forma2D::Cota(c) = &mut e.forma else {
            unreachable!()
        };
        c.ligacoes[k] = LigacaoCota {
            entidade: Some(a),
            osnap: if k == 0 { 1 } else { 7 },
            subentidade: 2,
            parametro,
            ..LigacaoCota::default()
        };
    }
    let mut d = Documento2D::novo();
    // As entidades entram na ordem do Pascal: linha, inserção, janela, depois as cotas.
    let mut empurrar = |forma: Forma2D| {
        let e = Entidade2D::nova(forma);
        let id = e.id;
        d.modelo.push(e);
        id
    };
    let l = empurrar(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(100.0, 0.0, 0.0),
    }));
    let ins = empurrar(Forma2D::Insercao(Insercao {
        nome_bloco: "XREF1".into(),
        posicao: Vetor3D::novo(200.0, 0.0, 0.0),
        ..Insercao::default()
    }));
    let jan = empurrar(Forma2D::Janela(Janela {
        centro: Vetor3D::novo(300.0, 0.0, 0.0),
        largura: 10.0,
        altura: 10.0,
        ..Janela::default()
    }));
    let c1 = nova_cota_linear(
        &mut d,
        (100.0, 0.0),
        (200.0, 0.0),
        (150.0, 30.0),
        0.0,
        "Standard",
    )
    .unwrap()
    .id;
    let c2 = nova_cota_linear(
        &mut d,
        (200.0, 0.0),
        (300.0, 0.0),
        (250.0, -30.0),
        0.0,
        "Standard",
    )
    .unwrap()
    .id;
    ligar(&mut d, c1, 0, l, 1.0);
    ligar(&mut d, c1, 1, ins, 0.0);
    ligar(&mut d, c2, 0, l, 1.0);
    ligar(&mut d, c2, 1, jan, 0.0);
    d.tem_associacao = true;

    let mut c = Cena::nova(d);
    let g = ganchos();
    let r = c.editar("Mudar texto", |d| mudar_texto_cota(d, &so(c1), "<> x", &g));
    assert!(r.mudou, "{}", r.mensagem());
    let gravacao = cad2d::gravar_dxf(c.doc()).expect("gravar");
    let avisos = gravacao.avisos.join("\n");
    assert!(
        avisos.contains("Inserção do bloco XREF1"),
        "avisa a inserção: {avisos}"
    );
    assert!(
        avisos.contains("janela só existe numa folha"),
        "avisa a janela: {avisos}"
    );
    assert!(
        c.doc().modelo.iter().any(|e| e.id == ins),
        "a inserção fica no documento"
    );
    assert!(
        c.doc().modelo.iter().any(|e| e.id == jan),
        "a janela fica no documento"
    );
    assert_eq!(
        cota_do(c.doc(), c1).ligacoes[1].entidade,
        Some(ins),
        "a ligação à inserção fica"
    );
    assert_eq!(
        cota_do(c.doc(), c2).ligacoes[1].entidade,
        Some(jan),
        "a ligação à janela fica"
    );

    assert!(c.desfazer());
    assert_eq!(
        cota_do(c.doc(), c1).ligacoes[1].entidade,
        Some(ins),
        "desfazer: ligação à inserção"
    );
    assert_eq!(cota_do(c.doc(), c1).texto, "");
    let segunda = cad2d::gravar_dxf(c.doc()).expect("segunda gravação");
    assert!(!segunda.bytes.is_empty());
    // O arquivo não tem a inserção nem a janela; as cotas ficam ligadas só à linha.
    let v = cad2d::ler_dxf(&segunda.bytes).expect("reabrir").documento;
    assert_eq!(v.modelo.len(), 3, "linha e duas cotas");
    let (linha, ca, cb) = (v.modelo[0].id, cota_n(&v, 1), cota_n(&v, 2));
    assert_eq!(
        cota_do(&v, ca).ligacoes[0].entidade,
        Some(linha),
        "c ligada à linha"
    );
    assert_eq!(
        cota_do(&v, ca).ligacoes[1].entidade,
        None,
        "c sem a inserção"
    );
    assert_eq!(
        cota_do(&v, cb).ligacoes[1].entidade,
        None,
        "c2 sem a janela"
    );
}

/// Edição que o projeto não aceita (número que não é finito, `Id` repetido) devolve erro, o
/// projeto fica como estava e o histórico não ganha passo.
#[test]
fn edicao_invalida_volta_atras_e_nao_empilha() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let antes = c.projeto.clone();
    let l = linha_n(&original, 1);
    let r = editar_desenho(&mut c.projeto, &mut c.historico, c.desenho, "NaN", |d| {
        let e = d.modelo.iter_mut().find(|e| e.id == l).unwrap();
        if let Forma2D::Linha(x) = &mut e.forma {
            x.fim.x = f64::NAN;
        }
    });
    assert!(r.is_err(), "número que não é finito");
    assert!(c.projeto == antes, "o projeto volta ao que era");
    let r = editar_desenho(
        &mut c.projeto,
        &mut c.historico,
        c.desenho,
        "Id repetido",
        |d| {
            let copia = d.modelo[0].clone();
            d.modelo.push(copia);
        },
    );
    assert!(r.is_err(), "Id repetido");
    assert!(c.projeto == antes);
    let r = editar_desenho(
        &mut c.projeto,
        &mut c.historico,
        Id::novo(),
        "sem desenho",
        |_| (),
    );
    assert!(r.is_err(), "desenho que não existe");
    assert!(!c.historico.pode_desfazer(), "nada empilhou");
    assert!(c.projeto == antes);
}

/// Camadas pelo histórico: renomear, apagar, congelar e mudar a escala de tipos de linha são um
/// passo cada e desfazem igual; a recusa não empilha.
#[test]
fn camadas_e_escala_desfazem() {
    let mut original = doc("autocad-2020-cad16-antes-r2018.dxf");
    original.camadas.push(Camada::nova("PAREDE"));
    original.camadas.push(Camada::nova("VAZIA"));
    original.modelo[0].comuns.camada = "PAREDE".into();
    let mut c = Cena::nova(original.clone());
    let r = c.editar("Renomear camada", |d| renomear_camada(d, "PAREDE", "NOVA"));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(
        c.doc().modelo[0].comuns.camada,
        "NOVA",
        "a entidade acompanha"
    );
    assert!(c.desfazer());
    igual("renomear", c.doc(), &original);
    assert!(
        c.editar("Apagar camada", |d| apagar_camada(d, "VAZIA"))
            .mudou
    );
    assert!(c.doc().camada("VAZIA").is_none());
    assert!(c.desfazer());
    igual("apagar camada", c.doc(), &original);
    assert!(
        c.editar("Congelar", |d| congelar_camada(d, "PAREDE", true))
            .mudou
    );
    assert!(c.desfazer());
    igual("congelar", c.doc(), &original);
    let r = c.editar("Escala", |d| definir_escala_tipos_linha(d, 7.5));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(c.desfazer());
    igual("escala", c.doc(), &original);
    // Recusa não empilha.
    assert_eq!(c.historico.passos_desfazer(), 0);
    let passos = [
        c.editar("Apagar a 0", |d| apagar_camada(d, "0")),
        c.editar("Camada em uso", |d| apagar_camada(d, "PAREDE")),
        c.editar("Escala 0", |d| definir_escala_tipos_linha(d, 0.0)),
    ];
    assert!(passos.iter().all(|r| !r.mudou));
    assert!(!c.historico.pode_desfazer());
}
