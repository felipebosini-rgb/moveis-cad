//! O carimbo de bloco (etapa 6D) vai e volta no formato atual (nasceu na v6, sem subir a versão; a v7 do gaveteiro veio depois): o bloco
//! da empresa (com ATTDEFs de etiquetas reescritas, bloco aninhado, camada e tipo de linha) mora na
//! tabela de blocos do desenho da prancha e `carimbo.modelo = Bloco { nome }` aponta para ele.
//! O bloco é montado à mão aqui (o `arquivo` não depende do `cad2d`); a importação de um DXF e a
//! aplicação pelo editor têm os testes próprios em `cad2d` e `editor`.

mod comum;

use std::fs;

use arquivo::*;
use comum::*;
use modelo::{
    Bloco, Camada, DefinicaoAtributo, Desenho2D, Entidade2D, Forma2D, Id, Insercao, Linha,
    ModeloDoCarimbo, Prancha, Projeto, Texto, TipoLinha, VERSAO_FORMATO, Vetor3D,
};
use uuid::Uuid;

fn linha(x0: f64, y0: f64, x1: f64, y1: f64, camada: &str) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, 0.0),
        fim: Vetor3D::novo(x1, y1, 0.0),
    }));
    e.comuns.camada = camada.to_owned();
    e
}

fn attdef(etiqueta: &str, y: f64) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::DefinicaoAtributo(DefinicaoAtributo {
        texto: Texto {
            posicao: Vetor3D::novo(5.0, y, 0.0),
            ponto_alinhamento: Vetor3D::novo(5.0, y, 0.0),
            altura: 3.5,
            valor: "valor padrão".into(),
            ..Texto::default()
        },
        etiqueta: etiqueta.to_owned(),
        opcoes: 0,
        pergunta: etiqueta.to_owned(),
    }));
    e.comuns.camada = "CARIMBO".into();
    e
}

/// O projeto do exemplo v6 com o carimbo de bloco aplicado na prancha "Cozinha".
fn projeto_com_carimbo_de_bloco() -> Projeto {
    let mut p = projeto_completo_v6();
    let desenho: Id<Desenho2D> = Id::de_uuid(Uuid::from_u128(0x421));
    let prancha: Id<Prancha> = Id::de_uuid(Uuid::from_u128(0x410));
    p.transacao("aplicar carimbo", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| {
            let doc = &mut d.documento;
            doc.camadas.push({
                let mut c = Camada::nova("CARIMBO");
                c.cor = 3;
                c.tipo_linha = "TRACEJADO".into();
                c
            });
            doc.tipos_linha.push({
                let mut t = TipoLinha::novo("TRACEJADO");
                t.elementos = vec![5.0, -2.5];
                t
            });
            let mut logo = Bloco::novo("AX-LOGO");
            logo.entidades.push(linha(0.0, 0.0, 20.0, 10.0, "CARIMBO"));
            doc.blocos.push(logo);
            let mut carimbo = Bloco::novo("CARIMBO-EMPRESA");
            carimbo.ponto_base = Vetor3D::novo(0.0, 0.0, 0.0);
            carimbo.entidades.extend([
                linha(0.0, 0.0, 175.0, 0.0, "CARIMBO"),
                linha(175.0, 0.0, 175.0, 80.0, "CARIMBO"),
                Entidade2D::nova(Forma2D::Insercao(Insercao {
                    nome_bloco: "AX-LOGO".into(),
                    posicao: Vetor3D::novo(150.0, 60.0, 0.0),
                    ..Insercao::default()
                })),
                attdef("PROJETO", 60.0),
                attdef("CLIENTE", 50.0),
                attdef("DESENHISTA", 40.0),
                attdef("CAMPO_4", 30.0),
            ]);
            doc.blocos.push(carimbo);
        })?;
        tx.alterar(prancha, |p: &mut Prancha| {
            p.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "CARIMBO-EMPRESA".into(),
            };
        })?;
        Ok(())
    })
    .expect("aplicar o carimbo");
    p
}

fn pacote(p: &Projeto) -> Pacote {
    // Os recursos que o projeto do exemplo v6 cita (como em `formato_v6.rs`).
    let mut recursos = std::collections::BTreeMap::new();
    recursos.insert(
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png".to_owned(),
        b"test".to_vec(),
    );
    recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".to_owned(),
        b"test2".to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: p.clone(),
        miniatura: None,
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
}

#[test]
fn o_manifesto_diz_a_versao_atual_do_formato() {
    // O carimbo de bloco (6D) não subiu a versão (era v6); a v7 veio depois, com as medidas de
    // construção do gaveteiro (PR D), e o carimbo segue indo e voltando na versão atual.
    assert_eq!(manifesto_fixo().versao_formato, VERSAO_FORMATO);
}

#[test]
fn carimbo_de_bloco_faz_ida_e_volta_pelas_entradas_do_pacote() {
    let p = projeto_com_carimbo_de_bloco();
    let entradas = pacote(&p).para_entradas().expect("gravar");
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("abrir");
    assert_eq!(lido.projeto, p, "o projeto volta igual");
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    // O bloco e o modelo do carimbo chegaram.
    let prancha: Id<Prancha> = Id::de_uuid(Uuid::from_u128(0x410));
    assert_eq!(
        lido.projeto.obter(prancha).unwrap().carimbo.modelo,
        ModeloDoCarimbo::Bloco {
            nome: "CARIMBO-EMPRESA".into()
        }
    );
    let (_, d) = lido.projeto.vista().desenho_da_prancha(prancha).unwrap();
    let nomes: Vec<&str> = d.documento.blocos.iter().map(|b| b.nome.as_str()).collect();
    assert_eq!(nomes, ["AX-LOGO", "CARIMBO-EMPRESA"]);
    assert!(
        d.documento
            .bloco("CARIMBO-EMPRESA")
            .unwrap()
            .tem_atributos()
    );
    assert!(d.documento.camada("CARIMBO").is_some());
}

#[test]
fn carimbo_de_bloco_faz_ida_e_volta_pelo_arquivo_axarq_e_sem_aviso() {
    let p = projeto_com_carimbo_de_bloco();
    let pasta = PastaTemp::nova("carimbo-bloco");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let entradas = pacote(&p).para_entradas().unwrap();
    fs::write(&caminho, em_bytes(&entradas)).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, p);
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    // Salva de novo e abre outra vez: igual.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let b = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(b.projeto, p);
}

#[test]
fn o_pacote_tem_as_mesmas_entradas_com_ou_sem_carimbo_de_bloco() {
    // O que o carimbo de bloco grava já existia na v6: `modelo` com `Bloco { nome }` e os blocos
    // do desenho. Nenhuma entrada nova no pacote.
    let sem = pacote(&projeto_completo_v6()).para_entradas().unwrap();
    let com = pacote(&projeto_com_carimbo_de_bloco())
        .para_entradas()
        .unwrap();
    let nomes = |v: &[Entrada]| v.iter().map(|e| e.nome.clone()).collect::<Vec<_>>();
    assert_eq!(nomes(&sem), nomes(&com), "as mesmas entradas do pacote");
}
