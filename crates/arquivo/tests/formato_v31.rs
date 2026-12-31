//! O exemplo da versão 31 do formato: o da versão 30 (o projeto do exemplo 30, com a caixa pintada, a luz, os
//! interruptores, a arandela, os eletrodutos e as plantas do caderno) mais a ponte com o arquiteto: o arquivo 3D
//! recebido (`remessa`) `0x601`, travado no bloco `0x5c0`, e a `0x602`, sem malha; o índice de blocos `0x600` (um
//! recurso JSON com 4 blocos); os itens `0x603` e `0x604`; as justificativas `0x605` a `0x607`; e a aprovação `0x609`.
//! São as quatro tabelas da ponte e o índice que um programa antigo não conhece e apagaria ao salvar.
//!
//! Os exemplos são as entradas soltas em `tests/dados/v31/` e o ZIP real `tests/dados/exemplo-v31.axarq` (gravado pelo
//! programa de hoje e **nunca mais regravado**). A geometria do modelo livre é a da versão 28, congelada em
//! `tests/dados/geometria-v28.json`.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --locked --test formato_v31 -- --ignored`.

mod comum;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::{
    AlvoDaJustificativa, AprovacaoDaPonte, BlocoDoArquiteto, Eixo, IndiceDeBlocos, ItemDaPonte,
    JustificativaDaPonte, MaterialDoBloco, MovelAprovado, Recurso, RefBloco, Remessa,
    RemessaAprovada, TipoDeDiferenca,
};
use modelo::{
    ApoioDoPonto, ArquivoRecebido, CaminhoDoCano, Chapa, Comodo, ConteudoDaMarcenaria,
    ConteudoDaPlanta, Cota, CreditoDoObjeto, DefinicaoDeVista, Desenho2D, Documento2D, DonoDesenho,
    Eletroduto, Entidade2D, EscalaDaVista, EscopoDaVista, EstadoDoEletroduto, Fase, Forma2D,
    GeometriaLivre, Id, IdQualquer, LigacaoObjeto, Material, Medida, Movel, NomeTabela,
    ObjetoLivre, ObjetoMalha, Parede, PercursoDoEletroduto, Ponto, PontoPlanta, Projeto,
    ReferenciaObjeto, SentidoDoCano, TipoCota, TipoDaVista, TipoDePonto, Transformacao,
    TrechoDoCano, Uuid, VERSAO_FORMATO, Vetor3D,
};
use serde_json::Value;

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// O crédito do objeto de exemplo: a mesma forma que o acervo grava para uma obra CC-BY 4.0.
fn credito_do_exemplo() -> CreditoDoObjeto {
    CreditoDoObjeto {
        titulo: "Geladeira de teste (original)".into(),
        autor: "Autora de Teste".into(),
        url: "https://exemplo.org/obras/geladeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "redimensionada e sem a porta".into(),
        fonte: "Acervo de exemplo".into(),
        aviso: None,
    }
}

/// As duas medidas travadas da cozinha (`0x22`) do exemplo (como no formato 25).
pub fn medidas_do_exemplo() -> Vec<modelo::MedidaTravada> {
    vec![
        modelo::MedidaTravada {
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(3200.5, 0.0),
        },
        modelo::MedidaTravada {
            de: PontoPlanta::novo(1000.0, 2000.0),
            ate: PontoPlanta::novo(1000.0, 3500.0),
        },
    ]
}

/// As sete vistas de marcenaria do exemplo, todas do móvel `0x78` (a Torre, com três trechos): a externa,
/// a interna do trecho A, dois cortes (um com a posição do plano, outro sem, que o programa escolhe), os
/// dois quadros (peças e ferragens, esta na folha 2) e a ficha da chapa `0x500`, que é do próprio móvel.
/// Os números das vistas são `0x5a0` a `0x5a6`; a cota e o desenho dela são `0x5b0` e `0x5b1`.
pub fn vistas_do_exemplo() -> Vec<(&'static str, DefinicaoDeVista)> {
    let movel: Id<Movel> = fixo(0x78);
    let escala = |d: u32| EscalaDaVista::nova(d).expect("escala normalizada");
    vec![
        (
            "Externa de Torre",
            DefinicaoDeVista::nova(
                "Externa de Torre",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Externa,
                },
            ),
        ),
        (
            "Interna de Torre",
            DefinicaoDeVista::nova(
                "Interna de Torre",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Interna { trecho: 0 },
                },
            ),
        ),
        (
            "Corte de Torre, trecho A",
            DefinicaoDeVista::nova(
                "Corte de Torre, trecho A",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Corte {
                        trecho: 0,
                        posicao: Some(Medida::de_mm(600.0).expect("medida válida")),
                    },
                },
            ),
        ),
        (
            "Corte de Torre, trecho B",
            DefinicaoDeVista::nova(
                "Corte de Torre, trecho B",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Corte {
                        trecho: 1,
                        posicao: None,
                    },
                },
            ),
        ),
        (
            "Peças de Torre",
            DefinicaoDeVista::nova(
                "Peças de Torre",
                escala(1),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::QuadroDePecas { pagina: 0 },
                },
            ),
        ),
        (
            "Ferragens de Torre, folha 2",
            DefinicaoDeVista::nova(
                "Ferragens de Torre, folha 2",
                escala(1),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::QuadroDeFerragens { pagina: 1 },
                },
            ),
        ),
        (
            "Ficha de peça",
            DefinicaoDeVista::nova(
                "Ficha de peça",
                escala(5),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::FichaDePeca {
                        chapa: fixo::<Chapa>(0x500),
                    },
                },
            ),
        ),
    ]
}

/// A cota linear da vista externa (`0x5a0`): a ponta 0 no canto de menor X, Y e Z da chapa lateral `0x500`;
/// a ponta 1 no canto de maior X, Y e Z da porta `0x502`. Duas chapas diferentes do mesmo móvel.
pub fn cota_do_exemplo() -> Cota {
    let canto = |chapa: u128, x_max: bool, y_max: bool, z_max: bool| LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Chapas,
            id: fixo::<Chapa>(chapa).uuid(),
        },
        referencia: ReferenciaObjeto::Chapa {
            x_max,
            y_max,
            z_max,
        },
        vista: 0,
    };
    let mut cota = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(2070.0, 0.0, 0.0),
        ..Cota::default()
    };
    cota.ligacoes[0].objeto = Some(canto(0x500, false, false, false));
    cota.ligacoes[1].objeto = Some(canto(0x502, true, true, true));
    cota
}

/// O projeto da versão 27 (base do exemplo 28): o da versão 25 (o da 17, com o crédito CC-BY 4.0 e as duas medidas
/// travadas da cozinha) mais as sete vistas de marcenaria, a cota ligada a chapas e o bloco `0x5c0`, com a
/// impressão digital do arquivo recebido (`arquivo_original`). Os exemplos antigos são de `tests/dados/`.
pub fn projeto_completo_v27() -> Projeto {
    let mut p = projeto_completo_v17();
    let id_malha: Id<ObjetoMalha> = fixo(0x3c);
    p.transacao("crédito do objeto do acervo do formato 24", |tx| {
        tx.alterar(id_malha, |m| {
            m.credito = Some(credito_do_exemplo());
        })?;
        Ok(())
    })
    .expect("exemplo v29 válido");
    p.transacao("medidas travadas da cozinha do formato 25", |tx| {
        tx.alterar(fixo::<Comodo>(0x22), |c| {
            c.medidas_travadas = medidas_do_exemplo();
        })?;
        Ok(())
    })
    .expect("exemplo v29 válido");
    p.transacao("vistas de detalhamento de marcenaria do formato 26", |tx| {
        for (n, (_, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
            tx.inserir_com_id(fixo(0x5a0 + n as u128), definicao)?;
        }
        let mut documento = Documento2D::novo();
        let mut e = Entidade2D::nova(Forma2D::Cota(cota_do_exemplo()));
        e.id = fixo(0x5b1);
        e.comuns.camada = "AX-COTA".into();
        documento.modelo.push(e);
        tx.inserir_com_id(
            fixo(0x5b0),
            Desenho2D {
                dono: DonoDesenho::Vista { vista: fixo(0x5a0) },
                nome: "Cota da externa de Torre".into(),
                documento,
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        Ok(())
    })
    .expect("exemplo v29 válido");
    let bloco_antigo = p
        .malhas()
        .obter(fixo::<ObjetoMalha>(0x3c))
        .expect("o bloco 0x3c existe no exemplo")
        .clone();
    p.transacao(
        "impressão digital do arquivo recebido do formato 27",
        |tx| {
            let mut bloco = bloco_antigo.clone();
            bloco.nome = "Residência de exemplo".into();
            bloco.recurso_original = None;
            bloco.credito = None;
            bloco.arquivo_original = Some(ArquivoRecebido::novo(
                "residencia-de-exemplo.skp",
                240_123_456,
                hash_sha256(b"original"),
            ));
            tx.inserir_com_id(fixo(0x5c0), bloco)?;
            Ok(())
        },
    )
    .expect("exemplo v29 válido");
    p
}

/// A geometria do modelo livre do exemplo: a caixa com a face pintada com o material do projeto `0x0a`. É a
/// geometria **congelada** em `dados/geometria-v28.json`, gerada uma vez com o núcleo (`para_geometria`) pelo teste
/// `modelo_livre/tests/exemplo_v28.rs`: este pacote não depende do núcleo para montá-la.
fn geometria_do_exemplo() -> GeometriaLivre {
    serde_json::from_str(include_str!("dados/geometria-v28.json"))
        .expect("geometria do exemplo v29 congelada")
}

/// O projeto do exemplo da versão 29: o da versão 28 mais os três pontos, `0x5e0` a `0x5e2`, na mesma parede.
pub fn projeto_completo_v29() -> Projeto {
    let mut p = projeto_completo_v27();
    let ambiente = p
        .ambientes()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o exemplo tem um ambiente");
    let parede = parede_do_exemplo_v29(&p);
    p.transacao("caixa pintada e registros do formato 29", |tx| {
        tx.inserir_com_id(
            fixo(0x5d0),
            ObjetoLivre {
                ambiente,
                nome: "Caixa pintada".into(),
                posicao: Transformacao::identidade(),
                geometria: geometria_do_exemplo(),
                etiquetas: Vec::new(),
            },
        )?;
        tx.inserir_com_id(
            fixo::<Ponto>(0x5e0),
            registro_do_exemplo_v29(
                TipoDePonto::RegistroDeAgua,
                parede,
                2000.0,
                1100.0,
                vec![caminho_de_agua()],
            ),
        )?;
        tx.inserir_com_id(
            fixo::<Ponto>(0x5e1),
            registro_do_exemplo_v29(
                TipoDePonto::RegistroDeGas,
                parede,
                300.0,
                300.0,
                caminhos_de_gas(),
            ),
        )?;
        tx.inserir_com_id(
            fixo::<Ponto>(0x5e2),
            registro_do_exemplo_v29(
                TipoDePonto::AguaFria,
                parede,
                1500.0,
                900.0,
                vec![caminho_de_agua_fria()],
            ),
        )?;
        Ok(())
    })
    .expect("exemplo v29 válido");
    p
}

/// Um ponto de parede do exemplo, na face de referência, sem cano, potência, comando nem circuito.
fn ponto_de_parede_v31(tipo: TipoDePonto, parede: Id<Parede>, posicao: f64, altura: f64) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: true,
        },
        altura: Some(altura),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

/// O projeto do exemplo da versão 30: o da versão 29 mais o quadro `0x5f0`, a luz de parede `0x5f1`, os
/// interruptores `0x5f2` e `0x5f3`, a arandela `0x5f4` (todos na parede `0x1f`), os eletrodutos `0x5f8` a `0x5fa`,
/// as plantas do caderno `0x5a7` a `0x5aa` (Luz, Força, Dados e TV e Hidráulica) e a opção de dados e TV em folha própria.
pub fn projeto_base_do_v30() -> Projeto {
    let mut p = projeto_completo_v29();
    let parede = parede_do_exemplo_v29(&p);
    p.transacao(
        "quadro, pontos de luz e força e eletrodutos do formato 30",
        |tx| {
            let mut quadro = ponto_de_parede_v31(TipoDePonto::Quadro, parede, 100.0, 1500.0);
            quadro.observacao = "QD1".into();
            tx.inserir_com_id(fixo::<Ponto>(0x5f0), quadro)?;

            let mut luz = ponto_de_parede_v31(TipoDePonto::LuzDeParede, parede, 1200.0, 2100.0);
            luz.potencia_w = Some(100);
            luz.comandos = vec!["a".into()];
            luz.circuito = Some("C1".into());
            tx.inserir_com_id(fixo::<Ponto>(0x5f1), luz)?;

            let mut interruptor =
                ponto_de_parede_v31(TipoDePonto::Interruptor, parede, 2600.0, 1100.0);
            interruptor.comandos = vec!["a".into()];
            tx.inserir_com_id(fixo::<Ponto>(0x5f2), interruptor)?;

            let mut paralelo =
                ponto_de_parede_v31(TipoDePonto::InterruptorParalelo, parede, 2800.0, 1100.0);
            paralelo.comandos = vec!["a".into(), "b".into()];
            tx.inserir_com_id(fixo::<Ponto>(0x5f3), paralelo)?;

            tx.inserir_com_id(
                fixo::<Ponto>(0x5f4),
                ponto_de_parede_v31(TipoDePonto::Arandela, parede, 3000.0, 2000.0),
            )?;

            tx.inserir_com_id(
                fixo::<Eletroduto>(0x5f8),
                Eletroduto {
                    a: fixo(0x5f0),
                    b: fixo(0x5f1),
                    percurso: PercursoDoEletroduto::Teto,
                    flecha: 300.0,
                    estado: EstadoDoEletroduto::Sugerido,
                },
            )?;
            tx.inserir_com_id(
                fixo::<Eletroduto>(0x5f9),
                Eletroduto {
                    a: fixo(0x5f2),
                    b: fixo(0x5f1),
                    percurso: PercursoDoEletroduto::Parede,
                    flecha: -150.5,
                    estado: EstadoDoEletroduto::Manual,
                },
            )?;
            tx.inserir_com_id(
                fixo::<Eletroduto>(0x5fa),
                Eletroduto {
                    a: fixo(0x5f0),
                    b: fixo(0x5f4),
                    percurso: PercursoDoEletroduto::Piso,
                    flecha: 0.0,
                    estado: EstadoDoEletroduto::Recusado,
                },
            )?;
            tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = true);
            Ok(())
        },
    )
    .expect("exemplo v31 válido");

    p.transacao("plantas do caderno do formato 30", |tx| {
        let plantas = [
            ("Luz", ConteudoDaPlanta::Luz),
            ("Força", ConteudoDaPlanta::Forca),
            ("Dados e TV", ConteudoDaPlanta::DadosETv),
            ("Hidráulica", ConteudoDaPlanta::Hidraulica),
        ];
        for (n, (nome, conteudo)) in plantas.into_iter().enumerate() {
            let escala = EscalaDaVista::nova(50).expect("escala normalizada");
            let tipo = TipoDaVista::PlantaDoCaderno {
                escopo: EscopoDaVista::Nivel { nivel: None },
                conteudo,
            };
            tx.inserir_com_id(
                fixo(0x5a7 + n as u128),
                DefinicaoDeVista::nova(nome, escala, tipo),
            )?;
        }
        Ok(())
    })
    .expect("exemplo v31 válido");
    p
}

/// A primeira parede do exemplo com pelo menos 1000 mm de comprimento e 1200 mm de altura: os dois registros
/// vão nela, na mesma face.
fn parede_do_exemplo_v29(p: &Projeto) -> Id<Parede> {
    p.paredes()
        .iter()
        .find(|(_, w)| {
            (w.fim.x - w.inicio.x).hypot(w.fim.y - w.inicio.y) >= 1000.0 && w.altura >= 1200.0
        })
        .map(|(id, _)| id)
        .expect("o exemplo tem uma parede de pelo menos 1000 mm e 1200 mm de altura")
}

fn trecho_do_exemplo(sentido: SentidoDoCano, comprimento: Option<f64>) -> TrechoDoCano {
    TrechoDoCano {
        sentido,
        comprimento,
    }
}

/// Caminho do registro de água: 500 mm para cima, curva, 800 mm na direção do início da parede, curva, até a borda.
fn caminho_de_agua() -> CaminhoDoCano {
    CaminhoDoCano {
        trechos: vec![
            trecho_do_exemplo(SentidoDoCano::Cima, Some(500.0)),
            trecho_do_exemplo(SentidoDoCano::Inicio, Some(800.0)),
            trecho_do_exemplo(SentidoDoCano::Cima, None),
        ],
    }
}

/// Caminho do ponto de água fria: desce e, depois, vira para a ponta da parede (sem medidas, porque só o último
/// e o trecho antes de curva as dispensam).
fn caminho_de_agua_fria() -> CaminhoDoCano {
    CaminhoDoCano {
        trechos: vec![
            trecho_do_exemplo(SentidoDoCano::Baixo, None),
            trecho_do_exemplo(SentidoDoCano::Fim, None),
        ],
    }
}

/// Dois caminhos do registro de gás: um sai para cima e outro para baixo.
fn caminhos_de_gas() -> Vec<CaminhoDoCano> {
    vec![
        CaminhoDoCano {
            trechos: vec![trecho_do_exemplo(SentidoDoCano::Cima, None)],
        },
        CaminhoDoCano {
            trechos: vec![trecho_do_exemplo(SentidoDoCano::Baixo, None)],
        },
    ]
}

fn registro_do_exemplo_v29(
    tipo: TipoDePonto,
    parede: Id<Parede>,
    posicao: f64,
    altura: f64,
    cano: Vec<CaminhoDoCano>,
) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: true,
        },
        altura: Some(altura),
        cano,
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

/// Confere os dois casos do formato 27 depois de abrir, ou de salvar e reabrir: o bloco antigo `0x3c`
/// segue com o `recurso_original` dele e sem impressão digital; o bloco novo `0x5c0` tem a impressão
/// digital e nenhum `recurso_original`.
fn confere_os_dois_casos(projeto: &Projeto) {
    let antigo = projeto
        .malhas()
        .obter(fixo::<ObjetoMalha>(0x3c))
        .expect("o bloco 0x3c existe");
    assert!(
        antigo.recurso_original.is_some(),
        "o bloco antigo segue com o recurso original"
    );
    assert_eq!(antigo.arquivo_original, None);
    let novo = projeto
        .malhas()
        .obter(fixo::<ObjetoMalha>(0x5c0))
        .expect("o bloco 0x5c0 existe");
    assert_eq!(novo.recurso_original, None);
    assert_eq!(
        novo.arquivo_original,
        Some(ArquivoRecebido::novo(
            "residencia-de-exemplo.skp",
            240_123_456,
            hash_sha256(b"original"),
        ))
    );
}

fn esperado() -> Pacote {
    let mut recursos = BTreeMap::new();
    recursos.insert(
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png".to_owned(),
        b"test".to_vec(),
    );
    recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".to_owned(),
        b"test2".to_vec(),
    );
    recursos.insert(
        "0682c5f2076f099c34cfdd15a9e063849ed437a49677e6fcc5b4198c76575be5.glb".to_owned(),
        b"original".to_vec(),
    );
    let indice = indice_do_exemplo()
        .para_json()
        .expect("índice do exemplo v31 válido");
    recursos.insert(format!("{}.json", hash_sha256(&indice)), indice);
    let mut laudos = BTreeMap::new();
    laudos.insert(
        NOME_LAUDO_V29.to_owned(),
        TEXTO_LAUDO_V29.as_bytes().to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo_v31(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos,
    }
}

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const NOME_LAUDO_V29: &str =
    "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752-1000-v1.json";

const TEXTO_LAUDO_V29: &str = r#"{
  "versao_regras": 1,
  "decisao": "quarentena",
  "achados": [
    { "codigo": "B01", "mensagem": "bloco acima do limite de triângulos" },
    { "codigo": "B04", "mensagem": "dimensão fora de escala" }
  ]
}
"#;

/// A versão que o manifesto grava no arquivo, lida das entradas cruas (antes de abrir e converter).
fn versao_gravada(entradas: &[Entrada]) -> u64 {
    let manifesto = entradas
        .iter()
        .find(|e| e.nome == NOME_MANIFESTO)
        .expect("o exemplo tem manifesto");
    serde_json::from_slice::<Value>(&manifesto.bytes).unwrap()["versao_formato"]
        .as_u64()
        .unwrap()
}

/// Lê as entradas da pasta do exemplo (nomes com `/`), em ordem de nome.
fn ler_pasta(raiz: &Path) -> Vec<Entrada> {
    fn visitar(raiz: &Path, pasta: &Path, saida: &mut Vec<Entrada>) {
        for e in fs::read_dir(pasta).unwrap() {
            let caminho = e.unwrap().path();
            if caminho.is_dir() {
                visitar(raiz, &caminho, saida);
            } else {
                let nome = caminho
                    .strip_prefix(raiz)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                saida.push(Entrada {
                    nome,
                    bytes: fs::read(&caminho).unwrap(),
                });
            }
        }
    }
    let mut v = Vec::new();
    visitar(raiz, raiz, &mut v);
    v.sort_by(|a, b| a.nome.cmp(&b.nome));
    v
}

/// O SHA-256 de `exemplo-v31.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido uma vez, com a
/// saída de `gravar_exemplo_v31`.
const SHA256_DO_EXEMPLO_V31: &str =
    "a1b823abdb0e43e6eaa31de4df411aa0849bf6f6abc8234e45afd189819c5a92";

/// O projeto do exemplo v31 monta em memória, sem depender do arquivo.
#[test]
fn o_projeto_do_exemplo_v31_monta_sem_erro() {
    let p = projeto_completo_v31();
    assert_eq!(p.meta().versao_formato, VERSAO_FORMATO);
    assert!(p.meta().dados_e_tv_em_folha_propria);
}

/// Abre a pasta `v31` do exemplo como está gravada e confere com o projeto esperado e com a versão do formato.
#[test]
fn exemplo_v31_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v31"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v31 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
}

/// Gravar de novo o exemplo v31 dá o mesmo arquivo, byte a byte. O exemplo segue congelado: o rigor do formato
/// está aqui, não só nos valores lidos.
#[test]
fn exemplo_v31_regravado_e_igual_byte_a_byte() {
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    // O exemplo, sem `\r` nos `.json`.
    let mut exemplo = ler_pasta(&dados("v31"));
    for e in exemplo.iter_mut().filter(|e| e.nome.ends_with(".json")) {
        e.bytes.retain(|&b| b != b'\r');
    }
    assert_eq!(gravado, exemplo);
}

/// Os valores do formato 30 estão gravados no projeto do exemplo, como no contrato: o quadro, a luz, os dois
/// interruptores, a arandela, os três eletrodutos, as quatro plantas do caderno e a opção de dados e TV.
#[test]
fn os_valores_do_exemplo_v31_estao_gravados_no_arquivo() {
    let entradas = ler_pasta(&dados("v31"));
    let projeto = entradas
        .iter()
        .find(|e| e.nome == "projeto.json")
        .expect("o exemplo v31 tem projeto.json");
    let v: Value = serde_json::from_slice(&projeto.bytes).expect("projeto.json é JSON");

    let quadro = &v["pontos"]["00000000-0000-0000-0000-0000000005f0"];
    assert_eq!(quadro["tipo"], "quadro");
    assert_eq!(quadro["altura"], 1500.0);
    assert_eq!(quadro["observacao"], "QD1");

    let luz = &v["pontos"]["00000000-0000-0000-0000-0000000005f1"];
    assert_eq!(luz["tipo"], "luz_de_parede");
    assert_eq!(luz["potencia_w"], 100);
    assert_eq!(luz["comandos"], serde_json::json!(["a"]));
    assert_eq!(luz["altura"], 2100.0);
    assert_eq!(luz["circuito"], "C1");

    let interruptor = &v["pontos"]["00000000-0000-0000-0000-0000000005f2"];
    assert_eq!(interruptor["tipo"], "interruptor");
    assert_eq!(interruptor["comandos"], serde_json::json!(["a"]));
    assert_eq!(interruptor["altura"], 1100.0);

    let paralelo = &v["pontos"]["00000000-0000-0000-0000-0000000005f3"];
    assert_eq!(paralelo["tipo"], "interruptor_paralelo");
    assert_eq!(paralelo["comandos"], serde_json::json!(["a", "b"]));
    assert_eq!(paralelo["altura"], 1100.0);

    let arandela = &v["pontos"]["00000000-0000-0000-0000-0000000005f4"];
    assert_eq!(arandela["tipo"], "arandela");
    assert_eq!(arandela["altura"], 2000.0);
    assert!(
        arandela.get("potencia_w").is_none(),
        "sem potência não se grava"
    );
    assert!(
        arandela.get("comandos").is_none(),
        "sem comando não se grava"
    );

    let teto = &v["eletrodutos"]["00000000-0000-0000-0000-0000000005f8"];
    assert_eq!(teto["a"], "00000000-0000-0000-0000-0000000005f0");
    assert_eq!(teto["b"], "00000000-0000-0000-0000-0000000005f1");
    assert_eq!(teto["percurso"], "teto");
    assert_eq!(teto["flecha"], 300.0);
    assert_eq!(teto["estado"], "sugerido");

    let parede = &v["eletrodutos"]["00000000-0000-0000-0000-0000000005f9"];
    assert_eq!(parede["a"], "00000000-0000-0000-0000-0000000005f2");
    assert_eq!(parede["b"], "00000000-0000-0000-0000-0000000005f1");
    assert_eq!(parede["percurso"], "parede");
    assert_eq!(parede["flecha"], -150.5);
    assert_eq!(parede["estado"], "manual");

    let piso = &v["eletrodutos"]["00000000-0000-0000-0000-0000000005fa"];
    assert_eq!(piso["a"], "00000000-0000-0000-0000-0000000005f0");
    assert_eq!(piso["b"], "00000000-0000-0000-0000-0000000005f4");
    assert_eq!(piso["percurso"], "piso");
    assert_eq!(piso["flecha"], 0.0);
    assert_eq!(piso["estado"], "recusado");

    for (id, conteudo) in [
        ("5a7", "luz"),
        ("5a8", "forca"),
        ("5a9", "dados_e_tv"),
        ("5aa", "hidraulica"),
    ] {
        let vista = &v["vistas"][format!("00000000-0000-0000-0000-000000000{id}")];
        assert_eq!(vista["tipo"]["tipo"], "planta_do_caderno", "{id}");
        assert_eq!(vista["tipo"]["conteudo"], conteudo, "{id}");
        assert_eq!(
            vista["tipo"]["escopo"],
            serde_json::json!({"tipo": "nivel", "nivel": null}),
            "{id}"
        );
    }
    assert_eq!(v["meta"]["dados_e_tv_em_folha_propria"], true);
}

/// Os cinco pontos novos cabem na parede `0x1f` (3200,5 mm, 2600 mm de altura) e nenhum repete a posição de outro
/// ponto da mesma parede, o que inclui os três da versão 29 (300, 1500 e 2000 mm).
#[test]
fn os_pontos_novos_cabem_na_parede_e_nao_repetem_posicao() {
    let lido = Pacote::de_entradas(ler_pasta(&dados("v31")), &Limites::default())
        .expect("o exemplo v31 abre");
    let parede = lido
        .projeto
        .paredes()
        .obter(fixo::<Parede>(0x1f))
        .expect("a parede 0x1f existe");
    let comprimento = (parede.fim.x - parede.inicio.x).hypot(parede.fim.y - parede.inicio.y);
    let mut posicoes = Vec::new();
    for (_, ponto) in lido.projeto.pontos().iter() {
        if let ApoioDoPonto::Parede {
            parede: id,
            posicao,
            ..
        } = &ponto.apoio
            && *id == fixo::<Parede>(0x1f)
        {
            assert!(
                (0.0..=comprimento).contains(posicao),
                "posição {posicao} fora da parede"
            );
            posicoes.push(posicao.to_bits());
            if let Some(altura) = ponto.altura {
                assert!(altura <= parede.altura, "altura {altura} acima da parede");
            }
        }
    }
    assert_eq!(posicoes.len(), 8, "três da 29 e cinco da 30 na parede");
    let mut distintas = posicoes.clone();
    distintas.sort_unstable();
    distintas.dedup();
    assert_eq!(distintas.len(), posicoes.len(), "nenhuma posição repetida");
}

#[test]
fn exemplo_v31_abre_como_documento_e_confere_vistas_e_ligacao() {
    let pasta = PastaTemp::nova("v31");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v31")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v31());
    // O exemplo já está na versão atual do programa: não há aviso de versão anterior.
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    confere_os_dois_casos(&a.projeto);
    // As sete vistas de marcenaria vêm do arquivo, com o conteúdo e a escala de cada uma.
    for (n, (nome, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
        let lida = a
            .projeto
            .vistas()
            .obter(fixo(0x5a0 + n as u128))
            .unwrap_or_else(|| panic!("a vista {nome} existe no exemplo v31"));
        assert_eq!(lida, &definicao, "{nome}");
    }
    // A cota da externa vem do arquivo com as duas pontas ligadas a cantos de chapas diferentes.
    let desenho = a
        .projeto
        .desenhos()
        .obter(fixo(0x5b0))
        .expect("o desenho da cota existe no exemplo v31");
    let Forma2D::Cota(cota) = &desenho.documento.modelo[0].forma else {
        panic!("a entidade do desenho é uma cota");
    };
    assert_eq!(
        cota.ligacoes[0].objeto,
        cota_do_exemplo().ligacoes[0].objeto
    );
    assert_eq!(
        cota.ligacoes[1].objeto,
        cota_do_exemplo().ligacoes[1].objeto
    );
    assert_eq!(
        cota.ligacoes[1].objeto.as_ref().map(|l| l.referencia),
        Some(ReferenciaObjeto::Chapa {
            x_max: true,
            y_max: true,
            z_max: true,
        })
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    assert_eq!(a.documento.laudos(), &esperado().laudos);

    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    confere_os_dois_casos(&relido.projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.laudos, esperado().laudos);
}

#[test]
fn exemplo_v31_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v31.axarq")).expect("o exemplo da versão 31 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V31);
}

#[test]
fn exemplo_v31_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v31.axarq")).expect("o exemplo da versão 31 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v31 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let versao_do_arquivo = versao_gravada(&entradas);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v31 abre");
    assert_eq!(lido, esperado());
    assert_eq!(versao_do_arquivo, 31);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

/// A caixa pintada do exemplo cita o material do projeto `0x0a`, pelo nome que a face usa na geometria: o modelo
/// livre `0x5d0` e a vista do projeto (`materiais_referenciados`) contam esse material.
#[test]
fn a_caixa_pintada_cita_o_material_do_projeto() {
    let entradas = ler_pasta(&dados("v31"));
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v31 abre");
    let material: Id<Material> = fixo(0x0a);
    let objeto = lido
        .projeto
        .obter(fixo::<ObjetoLivre>(0x5d0))
        .expect("o modelo livre 0x5d0 existe no exemplo v31");
    assert_eq!(
        objeto.geometria.materiais_do_projeto(),
        BTreeSet::from([material])
    );
    assert!(
        lido.projeto
            .vista()
            .materiais_referenciados()
            .contains(&material)
    );
}

#[test]
#[ignore = "grava os exemplos v31 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v31() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        panic!("defina GRAVAR_EXEMPLO=1 para gravar os exemplos da versão 31");
    }
    let pasta = dados("v31");
    let zip_caminho = dados("exemplo-v31.axarq");
    assert!(
        !pasta.exists() && !zip_caminho.exists(),
        "os exemplos v31 já existem — nunca regrave"
    );
    let entradas = esperado().para_entradas().unwrap();
    for e in &entradas {
        let destino = pasta.join(&e.nome);
        fs::create_dir_all(destino.parent().unwrap()).unwrap();
        fs::write(&destino, &e.bytes).unwrap();
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    ConteinerZip.escrever(&entradas, &mut buf).unwrap();
    let bytes = buf.into_inner();
    fs::write(&zip_caminho, &bytes).unwrap();
    println!("SHA256_DO_EXEMPLO_V31 = {}", hash_sha256(&bytes));
}

/// Um projeto da versão 29 (com as sete vistas de marcenaria e a cota a chapa) abre, mantém as vistas e,
/// regravado, muda só o número da versão nos dois JSON de topo: o resto das entradas fica igual, byte a byte.
#[test]
fn projeto_v29_regrava_so_a_versao() {
    let bytes = fs::read(dados("exemplo-v29.axarq")).expect("o exemplo da versão 29 existe");
    let original = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v29 abre");
    let lido = Pacote::de_entradas(original.clone(), &Limites::default())
        .expect("o exemplo v29 abre no programa atual");
    for (n, (nome, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
        assert_eq!(
            lido.projeto.vistas().obter(fixo(0x5a0 + n as u128)),
            Some(&definicao),
            "a vista {nome} continua no projeto antigo"
        );
    }
    assert_eq!(
        lido.projeto
            .obter(fixo::<Comodo>(0x22))
            .map(|c| c.medidas_travadas.clone()),
        Some(medidas_do_exemplo()),
        "as medidas travadas do formato 25 continuam"
    );
    let regravado = lido.para_entradas().unwrap();

    let mapa = |v: &[Entrada]| -> BTreeMap<String, Vec<u8>> {
        v.iter()
            .map(|e| (e.nome.clone(), e.bytes.clone()))
            .collect()
    };
    let (antigo, novo) = (mapa(&original), mapa(&regravado));
    assert_eq!(
        antigo.keys().collect::<Vec<_>>(),
        novo.keys().collect::<Vec<_>>(),
        "as mesmas entradas"
    );
    for (nome, bytes_antigos) in &antigo {
        let bytes_novos = &novo[nome];
        if nome == NOME_MANIFESTO || nome == "projeto.json" {
            let mut a: Value = serde_json::from_slice(bytes_antigos).unwrap();
            let mut b: Value = serde_json::from_slice(bytes_novos).unwrap();
            for v in [&mut a, &mut b] {
                if let Some(obj) = v.as_object_mut() {
                    obj.remove("versao_formato");
                }
                if let Some(meta) = v.get_mut("meta").and_then(Value::as_object_mut) {
                    meta.remove("versao_formato");
                }
            }
            assert_eq!(a, b, "{nome}: só o número da versão muda");
        } else {
            assert_eq!(bytes_novos, bytes_antigos, "{nome} fica igual");
        }
    }
    let versao_nova = |m: &BTreeMap<String, Vec<u8>>| -> u64 {
        serde_json::from_slice::<Value>(&m[NOME_MANIFESTO]).unwrap()["versao_formato"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(versao_nova(&antigo), 29);
    assert_eq!(versao_nova(&novo), u64::from(VERSAO_FORMATO));
}

/// O registro do diário da versão 30, sobre o projeto do exemplo: insere o eletroduto `0x5fb` (de `0x5f3` para
/// `0x5f4`), muda a potência e a letra da arandela `0x5f4` e desliga a opção de dados e TV em folha própria.
fn registro_do_eletroduto_v30() -> modelo::Registro {
    let mut p = projeto_completo_v31();
    let (_, r) = p
        .transacao(
            "eletroduto, potência e comando e a opção de dados e TV do formato 30",
            |tx| {
                tx.inserir_com_id(
                    fixo::<Eletroduto>(0x5fb),
                    Eletroduto {
                        a: fixo(0x5f3),
                        b: fixo(0x5f4),
                        percurso: PercursoDoEletroduto::Parede,
                        flecha: 120.5,
                        estado: EstadoDoEletroduto::Manual,
                    },
                )?;
                tx.alterar(fixo::<Ponto>(0x5f4), |ponto: &mut Ponto| {
                    ponto.potencia_w = Some(60);
                    ponto.comandos = vec!["b".into()];
                })?;
                tx.alterar_meta(|m| m.dados_e_tv_em_folha_propria = false);
                Ok(())
            },
        )
        .expect("exemplo de registro v31 válido");
    r
}

/// O registro do diário da versão 30 lê e regrava igual, e se reaplica sobre o exemplo: o texto congelado confere com o
/// que o programa monta, aplicar mostra as três mudanças e o inverso devolve o projeto do exemplo.
#[test]
fn registro_do_eletroduto_v30_le_e_se_reaplica() {
    let texto = fs::read_to_string(dados("registro-eletroduto-v30.json"))
        .expect("o registro de exemplo v31 existe");
    for chave in [
        "\"tabela\": \"eletrodutos\"",
        "\"tabela\": \"pontos\"",
        "\"tabela\": \"meta\"",
    ] {
        assert!(texto.contains(chave), "o registro leva {chave}");
    }
    // O registro da versão 30 passa pela conversão antes de ser lido (o arquivo fica como está).
    let mut valor: Value = serde_json::from_str(&texto).unwrap();
    arquivo::conversao::de_30_para_31_registro(&mut valor).unwrap();
    let lido: modelo::Registro = serde_json::from_value(valor.clone()).unwrap();
    assert_eq!(serde_json::to_value(&lido).unwrap(), valor);
    assert_eq!(
        lido,
        registro_do_eletroduto_v30(),
        "o congelado é o que o programa grava"
    );

    let mut p = projeto_completo_v31();
    p.aplicar(&lido)
        .expect("o registro se reaplica sobre o exemplo v31");
    let eletroduto = p
        .eletrodutos()
        .obter(fixo::<Eletroduto>(0x5fb))
        .expect("o eletroduto 0x5fb entrou");
    assert_eq!(eletroduto.percurso, PercursoDoEletroduto::Parede);
    assert_eq!(eletroduto.flecha, 120.5);
    assert_eq!(eletroduto.estado, EstadoDoEletroduto::Manual);
    let arandela = p
        .pontos()
        .obter(fixo::<Ponto>(0x5f4))
        .expect("a arandela 0x5f4 existe");
    assert_eq!(arandela.potencia_w, Some(60));
    assert_eq!(arandela.comandos, vec!["b".to_owned()]);
    assert!(!p.meta().dados_e_tv_em_folha_propria);

    p.aplicar(&lido.inverso())
        .expect("o inverso desfaz o registro");
    assert_eq!(
        p,
        projeto_completo_v31(),
        "desfeito, o projeto volta ao do exemplo"
    );
}

fn retangulo(largura: f64, profundidade: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta { x: 0.0, y: 0.0 },
        PontoPlanta { x: largura, y: 0.0 },
        PontoPlanta {
            x: largura,
            y: profundidade,
        },
        PontoPlanta {
            x: 0.0,
            y: profundidade,
        },
    ]
}

/// O índice de blocos do exemplo da versão 31: quatro blocos (a cozinha, o balcão, a porta do balcão e a geladeira),
/// com a árvore `0` → `1` → `3` e `0` → `5`.
pub fn indice_do_exemplo() -> IndiceDeBlocos {
    let bloco = |no: u32,
                 pai: Option<u32>,
                 nome: &str,
                 contorno: Vec<PontoPlanta>,
                 z_min: f64,
                 z_max: f64,
                 triangulos: u32,
                 impressao: &str| BlocoDoArquiteto {
        no,
        pai,
        nome: nome.into(),
        guid: None,
        definicao: None,
        etiqueta: None,
        material: None,
        contorno,
        z_min,
        z_max,
        triangulos,
        impressao: impressao.into(),
    };
    let blocos = vec![
        bloco(
            0,
            None,
            "Cozinha",
            retangulo(3600.0, 2400.0),
            0.0,
            2400.0,
            12,
            "cozinha-0",
        ),
        BlocoDoArquiteto {
            guid: Some("g-1".into()),
            definicao: Some("Balcao#1".into()),
            etiqueta: Some("Marcenaria".into()),
            material: Some(MaterialDoBloco {
                nome: "Freijó".into(),
                cor: [180, 140, 90],
            }),
            ..bloco(
                1,
                Some(0),
                "Balcão",
                retangulo(3600.0, 600.0),
                0.0,
                900.0,
                12,
                "balcao-1",
            )
        },
        bloco(
            3,
            Some(1),
            "Porta",
            retangulo(396.5, 18.5),
            0.0,
            720.5,
            2,
            "porta-3",
        ),
        bloco(
            5,
            Some(0),
            "Geladeira",
            retangulo(600.0, 650.25),
            0.0,
            1850.5,
            12,
            "geladeira-5",
        ),
    ];
    IndiceDeBlocos::novo(blocos).expect("índice do exemplo v31 válido")
}

/// O projeto do exemplo da versão 31: o da versão 30 mais a ponte com o arquiteto, numa transação só.
pub fn projeto_completo_v31() -> Projeto {
    let mut p = projeto_base_do_v30();
    let bytes_do_indice = indice_do_exemplo()
        .para_json()
        .expect("índice do exemplo v31 válido");
    let hash_do_indice = hash_sha256(&bytes_do_indice);
    let malha = fixo::<ObjetoMalha>(0x5c0);
    p.transacao("ponte com o arquiteto do formato 31", |tx| {
        tx.inserir_com_id(
            fixo::<Recurso>(0x600),
            Recurso {
                hash: hash_do_indice.clone(),
                extensao: "json".into(),
                nome_original: "indice-de-blocos.json".into(),
            },
        )?;
        tx.inserir_com_id(
            fixo::<Remessa>(0x601),
            Remessa {
                arquivo: ArquivoRecebido::novo(
                    "cozinha-de-exemplo.skp",
                    15_728_640,
                    hash_sha256(b"cozinha de exemplo"),
                ),
                data: "2026-12-31".into(),
                de_quem: "Escritório de exemplo".into(),
                observacao: "Primeira versão.\nVeio sem a porta da geladeira.".into(),
                substitui: None,
                malha: Some(malha),
                deslocamento: Vetor3D {
                    x: 1000.0,
                    y: -500.0,
                    z: 0.0,
                },
                encaixe: Some(Transformacao::rotacao_z(90.0).com_translacao(2500.0, 100.0, 0.0)),
                travada: true,
                indice: fixo(0x600),
                quantidade_de_blocos: 4,
                blocos_da_marcenaria: vec![1],
            },
        )?;
        tx.inserir_com_id(
            fixo::<Remessa>(0x602),
            Remessa {
                arquivo: ArquivoRecebido::novo(
                    "cozinha-de-exemplo-2.skp",
                    15_000_000,
                    hash_sha256(b"cozinha de exemplo 2"),
                ),
                data: "2026-12-31".into(),
                de_quem: "Arquiteto de exemplo".into(),
                observacao: String::new(),
                substitui: None,
                malha: None,
                deslocamento: Vetor3D {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                encaixe: None,
                travada: false,
                indice: fixo(0x600),
                quantidade_de_blocos: 4,
                blocos_da_marcenaria: vec![1, 3],
            },
        )?;
        tx.inserir_com_id(
            fixo::<ItemDaPonte>(0x603),
            ItemDaPonte {
                blocos: vec![RefBloco {
                    remessa: fixo(0x601),
                    bloco: 1,
                }],
                moveis: vec![fixo(0x78)],
            },
        )?;
        tx.inserir_com_id(
            fixo::<ItemDaPonte>(0x604),
            ItemDaPonte {
                blocos: vec![RefBloco {
                    remessa: fixo(0x602),
                    bloco: 1,
                }],
                moveis: Vec::new(),
            },
        )?;
        tx.inserir_com_id(
            fixo::<JustificativaDaPonte>(0x605),
            JustificativaDaPonte {
                alvo: AlvoDaJustificativa::Item { item: fixo(0x603) },
                diferenca: TipoDeDiferenca::Medida { eixo: Eixo::X },
                impressao: "X: 3600,0 / 3598,5 mm".into(),
                texto: "Sobra de 1,5 mm no vão; a obra fica como está.".into(),
                data: "2026-12-31".into(),
                por: "Equipe de exemplo".into(),
            },
        )?;
        tx.inserir_com_id(
            fixo::<JustificativaDaPonte>(0x606),
            JustificativaDaPonte {
                alvo: AlvoDaJustificativa::Bloco {
                    remessa: fixo(0x602),
                    bloco: 3,
                },
                diferenca: TipoDeDiferenca::FaltaFazer,
                impressao: "bloco 3 sem móvel".into(),
                texto: "Falta fabricar a porta da geladeira.".into(),
                data: "2026-12-31".into(),
                por: "Equipe de exemplo".into(),
            },
        )?;
        tx.inserir_com_id(
            fixo::<JustificativaDaPonte>(0x607),
            JustificativaDaPonte {
                alvo: AlvoDaJustificativa::Movel { movel: fixo(0x82) },
                diferenca: TipoDeDiferenca::AMais,
                impressao: "sem bloco no arquivo".into(),
                texto: "Móvel do projeto sem bloco correspondente.".into(),
                data: "2026-12-31".into(),
                por: "Equipe de exemplo".into(),
            },
        )?;
        tx.inserir_com_id(
            fixo::<AprovacaoDaPonte>(0x609),
            AprovacaoDaPonte {
                data: "2026-12-31".into(),
                por: "Equipe de exemplo".into(),
                remessas: vec![RemessaAprovada {
                    remessa: fixo(0x601),
                    nome: "cozinha-de-exemplo.skp".into(),
                    sha256: hash_sha256(b"cozinha de exemplo"),
                }],
                tolerancia: Medida::de_mm(1.0).expect("1 mm é uma medida válida"),
                versao_das_impressoes: 1,
                moveis: vec![
                    MovelAprovado {
                        movel: fixo(0x78),
                        nome: "Torre".into(),
                        numero: 1,
                        impressao_de_fabricacao: "torre-fab-1".into(),
                        impressao_do_conferido: "torre-conf-1".into(),
                    },
                    MovelAprovado {
                        movel: fixo(0x999),
                        nome: "Móvel que já não existe".into(),
                        numero: 9,
                        impressao_de_fabricacao: "x-fab-9".into(),
                        impressao_do_conferido: "x-conf-9".into(),
                    },
                ],
            },
        )?;
        Ok(())
    })
    .expect("exemplo v31 válido");
    p
}

/// O projeto do exemplo 31 guarda as quatro tabelas da ponte no `projeto.json` cru, com os nomes dos campos e os valores.
#[test]
fn projeto_json_do_exemplo_v31_guarda_as_quatro_tabelas_da_ponte() {
    let entradas = ler_pasta(&dados("v31"));
    let texto = entradas
        .iter()
        .find(|e| e.nome == "projeto.json")
        .expect("o exemplo v31 tem projeto.json");
    let cru: Value = serde_json::from_slice(&texto.bytes).unwrap();

    let remessa = &cru["remessas"]["00000000-0000-0000-0000-000000000601"];
    assert_eq!(remessa["arquivo"]["nome"], "cozinha-de-exemplo.skp");
    assert_eq!(remessa["data"], "2026-12-31");
    assert_eq!(remessa["de_quem"], "Escritório de exemplo");
    assert_eq!(
        remessa["observacao"],
        "Primeira versão.\nVeio sem a porta da geladeira."
    );
    assert_eq!(remessa["malha"], "00000000-0000-0000-0000-0000000005c0");
    assert_eq!(remessa["deslocamento"]["x"], 1000.0);
    assert_eq!(remessa["deslocamento"]["y"], -500.0);
    assert_eq!(remessa["travada"], true);
    assert_eq!(remessa["quantidade_de_blocos"], 4);
    assert_eq!(remessa["blocos_da_marcenaria"], serde_json::json!([1]));
    assert!(
        remessa.get("substitui").is_none(),
        "sem substitui: não grava o campo"
    );

    let segunda = &cru["remessas"]["00000000-0000-0000-0000-000000000602"];
    assert_eq!(segunda["travada"], false);
    assert_eq!(segunda["blocos_da_marcenaria"], serde_json::json!([1, 3]));
    assert!(segunda.get("malha").is_none());
    assert!(segunda.get("encaixe").is_none());

    let item = &cru["itens_da_ponte"]["00000000-0000-0000-0000-000000000603"];
    assert_eq!(
        item["blocos"][0]["remessa"],
        "00000000-0000-0000-0000-000000000601"
    );
    assert_eq!(item["blocos"][0]["bloco"], 1);
    assert_eq!(
        item["moveis"],
        serde_json::json!(["00000000-0000-0000-0000-000000000078"])
    );

    let medida = &cru["justificativas_da_ponte"]["00000000-0000-0000-0000-000000000605"];
    assert_eq!(medida["alvo"]["alvo"], "item");
    assert_eq!(medida["diferenca"]["tipo"], "medida");
    assert_eq!(medida["diferenca"]["eixo"], "x");
    assert_eq!(
        cru["justificativas_da_ponte"]["00000000-0000-0000-0000-000000000606"]["diferenca"]["tipo"],
        "falta_fazer"
    );
    assert_eq!(
        cru["justificativas_da_ponte"]["00000000-0000-0000-0000-000000000607"]["diferenca"]["tipo"],
        "a_mais"
    );

    let aprovacao = &cru["aprovacoes_da_ponte"]["00000000-0000-0000-0000-000000000609"];
    assert_eq!(aprovacao["data"], "2026-12-31");
    assert_eq!(aprovacao["versao_das_impressoes"], 1);
    assert_eq!(
        aprovacao["remessas"][0]["remessa"],
        "00000000-0000-0000-0000-000000000601"
    );
    assert_eq!(aprovacao["moveis"].as_array().map(Vec::len), Some(2));
}

/// O recurso `0x600` do ZIP é o índice de blocos montado: o nome é o SHA-256 dos bytes, e os bytes leem igual.
#[test]
fn recurso_0x600_do_zip_le_o_indice_de_blocos_montado() {
    let entradas = ler_pasta(&dados("v31"));
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v31 abre");
    let recurso = lido
        .projeto
        .recursos()
        .obter(fixo::<Recurso>(0x600))
        .expect("o recurso 0x600 existe")
        .clone();
    assert_eq!(recurso.extensao, "json");
    assert_eq!(recurso.nome_original, "indice-de-blocos.json");
    let bytes = lido
        .recursos
        .get(&format!("{}.json", recurso.hash))
        .expect("os bytes do índice estão no pacote");
    assert_eq!(
        IndiceDeBlocos::de_json(bytes).expect("o índice lê"),
        indice_do_exemplo()
    );
}

/// O primeiro registro da ponte, sobre o projeto do exemplo 31: insere a remessa `0x60a` (bloco 2 marcado), o item
/// `0x60b` com esse bloco, a justificativa `0x60c` (falta fazer no item `0x60b`) e a aprovação `0x60d`; altera a
/// observação da remessa `0x601`, o texto da justificativa `0x605`, o móvel do item `0x604` (passa a ser o `0x82`) e
/// quem aprovou em `0x609`; e remove a justificativa `0x607`.
fn registro_da_ponte_v31() -> modelo::Registro {
    let mut p = projeto_completo_v31();
    let (_, r) = p
        .transacao(
            "ponte do formato 31: insere, altera e remove nas quatro tabelas",
            |tx| {
                tx.inserir_com_id(
                    fixo::<Remessa>(0x60a),
                    Remessa {
                        arquivo: ArquivoRecebido::novo(
                            "cozinha-de-exemplo-3.skp",
                            12_000_000,
                            hash_sha256(b"cozinha de exemplo 3"),
                        ),
                        data: "2026-12-31".into(),
                        de_quem: "Arquiteto de exemplo".into(),
                        observacao: String::new(),
                        substitui: None,
                        malha: None,
                        deslocamento: Vetor3D {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        },
                        encaixe: None,
                        travada: false,
                        indice: fixo(0x600),
                        quantidade_de_blocos: 4,
                        blocos_da_marcenaria: vec![2],
                    },
                )?;
                tx.inserir_com_id(
                    fixo::<ItemDaPonte>(0x60b),
                    ItemDaPonte {
                        blocos: vec![RefBloco {
                            remessa: fixo(0x60a),
                            bloco: 2,
                        }],
                        moveis: Vec::new(),
                    },
                )?;
                tx.inserir_com_id(
                    fixo::<JustificativaDaPonte>(0x60c),
                    JustificativaDaPonte {
                        alvo: AlvoDaJustificativa::Item { item: fixo(0x60b) },
                        diferenca: TipoDeDiferenca::FaltaFazer,
                        impressao: "bloco 2 sem móvel".into(),
                        texto: "Falta fabricar o bloco 2 da nova remessa.".into(),
                        data: "2026-12-31".into(),
                        por: "Equipe de exemplo".into(),
                    },
                )?;
                tx.inserir_com_id(
                    fixo::<AprovacaoDaPonte>(0x60d),
                    AprovacaoDaPonte {
                        data: "2026-12-31".into(),
                        por: "Equipe de exemplo".into(),
                        remessas: vec![RemessaAprovada {
                            remessa: fixo(0x60a),
                            nome: "cozinha-de-exemplo-3.skp".into(),
                            sha256: hash_sha256(b"cozinha de exemplo 3"),
                        }],
                        tolerancia: Medida::de_mm(1.0).expect("1 mm é uma medida válida"),
                        versao_das_impressoes: 1,
                        moveis: Vec::new(),
                    },
                )?;
                tx.alterar(fixo::<Remessa>(0x601), |r| {
                    r.observacao = "Revisada pelo arquiteto.".into()
                })?;
                tx.alterar(fixo::<JustificativaDaPonte>(0x605), |j| {
                    j.texto = "Sobra de 1,5 mm no vão; conferida de novo na obra.".into()
                })?;
                tx.alterar(fixo::<ItemDaPonte>(0x604), |i| i.moveis = vec![fixo(0x82)])?;
                tx.alterar(fixo::<AprovacaoDaPonte>(0x609), |a| {
                    a.por = "Arquiteta de exemplo".into()
                })?;
                tx.remover(fixo::<JustificativaDaPonte>(0x607))?;
                Ok(())
            },
        )
        .expect("registro da ponte v31 válido");
    r
}

/// O segundo registro da ponte: sobre o projeto já com o primeiro, tira a aprovação `0x60d`, a justificativa `0x60c`,
/// o item `0x60b` e a remessa `0x60a`, nessa ordem (cada um só depois de quem o cita).
fn registro_de_remocao_da_ponte_v31() -> modelo::Registro {
    let mut p = projeto_completo_v31();
    p.aplicar(&registro_da_ponte_v31())
        .expect("o primeiro registro da ponte se aplica");
    let (_, r) = p
        .transacao(
            "ponte do formato 31: tira a aprovação, a justificativa, o item e a remessa novos",
            |tx| {
                tx.remover(fixo::<AprovacaoDaPonte>(0x60d))?;
                tx.remover(fixo::<JustificativaDaPonte>(0x60c))?;
                tx.remover(fixo::<ItemDaPonte>(0x60b))?;
                tx.remover(fixo::<Remessa>(0x60a))?;
                Ok(())
            },
        )
        .expect("a remoção da ponte v31 é válida");
    r
}

/// Grava o registro da ponte de exemplo v31 (a lista `[primeiro, segundo]`). Nunca regrava.
#[test]
#[ignore = "grava o registro de exemplo da ponte v31 que ainda não existe (nunca regrava)"]
fn gravar_registro_da_ponte_v31() {
    assert!(
        std::env::var_os("GRAVAR_EXEMPLO").is_some(),
        "defina GRAVAR_EXEMPLO=1 para gravar o registro de exemplo da ponte v31"
    );
    let destino = dados("registro-ponte-v31.json");
    assert!(
        !destino.exists(),
        "o registro de exemplo da ponte v31 já existe: nunca regrave"
    );
    let registros = vec![registro_da_ponte_v31(), registro_de_remocao_da_ponte_v31()];
    let mut texto = serde_json::to_string_pretty(&registros).unwrap();
    texto.push('\n');
    fs::write(destino, texto).unwrap();
}

/// O registro da ponte lê e regrava igual, é igual ao montado no código, e se reaplica sobre o exemplo: aplicar os dois e
/// depois os inversos, na ordem contrária, devolve o projeto do exemplo. O texto é da versão atual: não passa por conversão.
#[test]
fn registro_da_ponte_v31_le_e_se_reaplica() {
    let texto = fs::read_to_string(dados("registro-ponte-v31.json"))
        .expect("o registro de exemplo da ponte v31 existe");
    for chave in [
        "\"tabela\": \"remessas\"",
        "\"tabela\": \"itens_da_ponte\"",
        "\"tabela\": \"justificativas_da_ponte\"",
        "\"tabela\": \"aprovacoes_da_ponte\"",
    ] {
        assert!(texto.contains(chave), "o registro leva {chave}");
    }
    let lido: Vec<modelo::Registro> = serde_json::from_str(&texto).expect("o registro da ponte lê");
    assert_eq!(
        lido.len(),
        2,
        "são dois registros: o da ponte e o da remoção"
    );
    let regravado = format!("{}\n", serde_json::to_string_pretty(&lido).unwrap());
    assert_eq!(regravado, texto, "ler e regravar dá o mesmo texto");
    assert_eq!(
        lido,
        vec![registro_da_ponte_v31(), registro_de_remocao_da_ponte_v31()],
        "o congelado é o que o programa monta"
    );

    let mut p = projeto_completo_v31();
    p.aplicar(&lido[0])
        .expect("o primeiro registro se aplica sobre o exemplo v31");
    assert!(
        p.obter(fixo::<Remessa>(0x60a)).is_some(),
        "a remessa nova entrou"
    );
    p.aplicar(&lido[1])
        .expect("o segundo registro se aplica depois do primeiro");
    assert!(
        p.obter(fixo::<Remessa>(0x60a)).is_none(),
        "a remessa nova saiu"
    );
    p.aplicar(&lido[1].inverso())
        .expect("o inverso do segundo desfaz a remoção");
    p.aplicar(&lido[0].inverso())
        .expect("o inverso do primeiro desfaz o registro");
    assert_eq!(
        p,
        projeto_completo_v31(),
        "desfeito na ordem contrária, o projeto volta ao do exemplo"
    );
}
