//! O exemplo da versão 30 do formato: o da versão 29 (a caixa pintada `0x5d0` e os três registros da parede `0x1f`)
//! mais o que a 30 traz para a planta de luz e força: o quadro `0x5f0` (símbolo "QD1"), a luz de parede `0x5f1` com
//! 100 W, comando "a" e circuito "C1", os interruptores `0x5f2` e `0x5f3` (este, paralelo, com "a" e "b"), a arandela
//! `0x5f4` sem potência, três eletrodutos `0x5f8` a `0x5fa` (um de cada estado), as quatro plantas do caderno
//! `0x5a7` a `0x5aa` (Luz, Força, Dados e TV e Hidráulica) e a opção de dados e TV em folha própria. São campos que um
//! programa antigo não conhece e apagaria ao salvar. O exemplo abre, é igual ao esperado e faz ida e volta sem perda.
//!
//! Os exemplos são as entradas soltas em `tests/dados/v30/` e o ZIP real `tests/dados/exemplo-v30.axarq` (gravado pelo
//! programa de hoje e **nunca mais regravado**). A geometria do modelo livre é a da versão 28, congelada em
//! `tests/dados/geometria-v28.json`.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v30 -- --ignored`.
//!
//! Desde a versão 31 este é o arquivo antigo: abre (com aviso de versão anterior), converte e, regravado, só
//! muda o número da versão. O exemplo atual é o da versão 31 (`formato_v31.rs`).

mod comum;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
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
fn ponto_de_parede_v30(tipo: TipoDePonto, parede: Id<Parede>, posicao: f64, altura: f64) -> Ponto {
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
pub fn projeto_completo_v30() -> Projeto {
    let mut p = projeto_completo_v29();
    let parede = parede_do_exemplo_v29(&p);
    p.transacao(
        "quadro, pontos de luz e força e eletrodutos do formato 30",
        |tx| {
            let mut quadro = ponto_de_parede_v30(TipoDePonto::Quadro, parede, 100.0, 1500.0);
            quadro.observacao = "QD1".into();
            tx.inserir_com_id(fixo::<Ponto>(0x5f0), quadro)?;

            let mut luz = ponto_de_parede_v30(TipoDePonto::LuzDeParede, parede, 1200.0, 2100.0);
            luz.potencia_w = Some(100);
            luz.comandos = vec!["a".into()];
            luz.circuito = Some("C1".into());
            tx.inserir_com_id(fixo::<Ponto>(0x5f1), luz)?;

            let mut interruptor =
                ponto_de_parede_v30(TipoDePonto::Interruptor, parede, 2600.0, 1100.0);
            interruptor.comandos = vec!["a".into()];
            tx.inserir_com_id(fixo::<Ponto>(0x5f2), interruptor)?;

            let mut paralelo =
                ponto_de_parede_v30(TipoDePonto::InterruptorParalelo, parede, 2800.0, 1100.0);
            paralelo.comandos = vec!["a".into(), "b".into()];
            tx.inserir_com_id(fixo::<Ponto>(0x5f3), paralelo)?;

            tx.inserir_com_id(
                fixo::<Ponto>(0x5f4),
                ponto_de_parede_v30(TipoDePonto::Arandela, parede, 3000.0, 2000.0),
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
    .expect("exemplo v30 válido");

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
    .expect("exemplo v30 válido");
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
    let mut laudos = BTreeMap::new();
    laudos.insert(
        NOME_LAUDO_V29.to_owned(),
        TEXTO_LAUDO_V29.as_bytes().to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo_v30(),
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

/// O SHA-256 de `exemplo-v30.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido uma vez, com a
/// saída de `gravar_exemplo_v30`.
const SHA256_DO_EXEMPLO_V30: &str =
    "76026ae48dedfafee8aed7945b7d3d3d9825425b967ca3b3caef3e1b75536f4f";

/// O projeto do exemplo v30 monta em memória, sem depender do arquivo.
#[test]
fn o_projeto_do_exemplo_v30_monta_sem_erro() {
    let p = projeto_completo_v30();
    assert_eq!(p.meta().versao_formato, VERSAO_FORMATO);
    assert!(p.meta().dados_e_tv_em_folha_propria);
}

/// Abre a pasta `v30` do exemplo como está gravada e confere com o projeto esperado e com a versão do formato.
#[test]
fn exemplo_v30_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v30"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v30 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(versao_gravada(&entradas), 30);
}

/// Gravar de novo o exemplo v30 dá o mesmo arquivo, só com o número da versão trocado para o atual. O exemplo
/// segue congelado: o rigor do formato está aqui, não só nos valores lidos.
#[test]
fn exemplo_v30_regravado_e_igual_byte_a_byte() {
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    // O exemplo, sem `\r` nos `.json` e com o número da versão trocado para o atual, em texto.
    let mut exemplo = ler_pasta(&dados("v30"));
    for e in exemplo.iter_mut().filter(|e| e.nome.ends_with(".json")) {
        e.bytes.retain(|&b| b != b'\r');
        let texto = String::from_utf8(std::mem::take(&mut e.bytes)).expect("json em UTF-8");
        let trocado = texto
            .replace(
                "\"versao_formato\":30",
                &format!("\"versao_formato\":{VERSAO_FORMATO}"),
            )
            .replace(
                "\"versao_formato\": 30",
                &format!("\"versao_formato\": {VERSAO_FORMATO}"),
            );
        e.bytes = trocado.into_bytes();
    }
    assert_eq!(gravado, exemplo);
}

/// Os valores do formato 30 estão gravados no projeto do exemplo, como no contrato: o quadro, a luz, os dois
/// interruptores, a arandela, os três eletrodutos, as quatro plantas do caderno e a opção de dados e TV.
#[test]
fn os_valores_do_exemplo_v30_estao_gravados_no_arquivo() {
    let entradas = ler_pasta(&dados("v30"));
    let projeto = entradas
        .iter()
        .find(|e| e.nome == "projeto.json")
        .expect("o exemplo v30 tem projeto.json");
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
    let lido = Pacote::de_entradas(ler_pasta(&dados("v30")), &Limites::default())
        .expect("o exemplo v30 abre");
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
fn exemplo_v30_abre_como_documento_e_confere_vistas_e_ligacao() {
    let pasta = PastaTemp::nova("v30");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v30")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v30());
    // Abrir uma versão anterior avisa uma vez (o programa grava a versão atual ao salvar).
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 30, programa }] if *programa == VERSAO_FORMATO
        ),
        "{:?}",
        a.avisos
    );
    confere_os_dois_casos(&a.projeto);
    // As sete vistas de marcenaria vêm do arquivo, com o conteúdo e a escala de cada uma.
    for (n, (nome, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
        let lida = a
            .projeto
            .vistas()
            .obter(fixo(0x5a0 + n as u128))
            .unwrap_or_else(|| panic!("a vista {nome} existe no exemplo v30"));
        assert_eq!(lida, &definicao, "{nome}");
    }
    // A cota da externa vem do arquivo com as duas pontas ligadas a cantos de chapas diferentes.
    let desenho = a
        .projeto
        .desenhos()
        .obter(fixo(0x5b0))
        .expect("o desenho da cota existe no exemplo v30");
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
fn exemplo_v30_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v30.axarq")).expect("o exemplo da versão 30 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V30);
}

#[test]
fn exemplo_v30_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v30.axarq")).expect("o exemplo da versão 30 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v30 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let versao_do_arquivo = versao_gravada(&entradas);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v30 abre");
    assert_eq!(lido, esperado());
    assert_eq!(versao_do_arquivo, 30);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

/// A caixa pintada do exemplo cita o material do projeto `0x0a`, pelo nome que a face usa na geometria: o modelo
/// livre `0x5d0` e a vista do projeto (`materiais_referenciados`) contam esse material.
#[test]
fn a_caixa_pintada_cita_o_material_do_projeto() {
    let entradas = ler_pasta(&dados("v30"));
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v30 abre");
    let material: Id<Material> = fixo(0x0a);
    let objeto = lido
        .projeto
        .obter(fixo::<ObjetoLivre>(0x5d0))
        .expect("o modelo livre 0x5d0 existe no exemplo v30");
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
#[ignore = "grava os exemplos v30 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v30() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        panic!("defina GRAVAR_EXEMPLO=1 para gravar os exemplos da versão 30");
    }
    let pasta = dados("v30");
    let zip_caminho = dados("exemplo-v30.axarq");
    assert!(
        !pasta.exists() && !zip_caminho.exists(),
        "os exemplos v30 já existem — nunca regrave"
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
    println!("SHA256_DO_EXEMPLO_V30 = {}", hash_sha256(&bytes));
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
    let mut p = projeto_completo_v30();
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
        .expect("exemplo de registro v30 válido");
    r
}

/// O registro do diário da versão 30 lê e regrava igual, e se reaplica sobre o exemplo: o texto congelado confere com o
/// que o programa monta, aplicar mostra as três mudanças e o inverso devolve o projeto do exemplo.
#[test]
fn registro_do_eletroduto_v30_le_e_se_reaplica() {
    let texto = fs::read_to_string(dados("registro-eletroduto-v30.json"))
        .expect("o registro de exemplo v30 existe");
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

    let mut p = projeto_completo_v30();
    p.aplicar(&lido)
        .expect("o registro se reaplica sobre o exemplo v30");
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
        projeto_completo_v30(),
        "desfeito, o projeto volta ao do exemplo"
    );
}

#[test]
#[ignore = "grava o registro de exemplo v30 que ainda não existe (nunca regrava)"]
fn gravar_registro_eletroduto_v30() {
    assert!(
        std::env::var_os("GRAVAR_EXEMPLO").is_some(),
        "defina GRAVAR_EXEMPLO=1 para gravar o registro de exemplo v30"
    );
    let destino = dados("registro-eletroduto-v30.json");
    assert!(
        !destino.exists(),
        "o registro de exemplo v30 já existe: nunca regrave"
    );
    let mut texto = serde_json::to_string_pretty(&registro_do_eletroduto_v30()).unwrap();
    texto.push('\n');
    fs::write(destino, texto).unwrap();
}

/// Um projeto da versão 30 (com o quadro, a luz, os interruptores, a arandela, os eletrodutos, as plantas do caderno
/// e a opção de dados e TV) abre, mantém o que a 30 trouxe e, regravado, muda só o número da versão nos dois JSON de
/// topo: o resto das entradas fica igual, byte a byte.
#[test]
fn projeto_v30_regrava_so_a_versao() {
    let bytes = fs::read(dados("exemplo-v30.axarq")).expect("o exemplo da versão 30 existe");
    let original = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v30 abre");
    let lido = Pacote::de_entradas(original.clone(), &Limites::default())
        .expect("o exemplo v30 abre no programa atual");
    assert_eq!(lido.projeto, projeto_completo_v30());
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
    assert_eq!(versao_nova(&antigo), 30);
    assert_eq!(versao_nova(&novo), u64::from(VERSAO_FORMATO));
}
