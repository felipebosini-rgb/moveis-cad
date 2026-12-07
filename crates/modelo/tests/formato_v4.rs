//! Os arquivos de exemplo da versão 4 do formato (projeto e registro) continuam abrindo, são
//! iguais ao esperado e cobrem toda variante gravável de todo enum.
//!
//! Para regravar os arquivos (só ao criar uma versão nova do formato, nunca para "consertar"
//! este teste): `GRAVAR_EXEMPLO=1 cargo test -p modelo --test formato_v4 -- --ignored`.

mod comum;

use std::collections::BTreeSet;
use std::path::PathBuf;

use comum::completo::{exemplo_completo, registro_completo, registro_completo_com_diferenca};
use comum::*;
use modelo::*;
use serde::Serialize;

fn caminho(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(caminho(nome)).expect("arquivo de exemplo v4")
}

#[test]
fn exemplo_v4_abre_e_e_igual_ao_esperado() {
    let texto = ler("projeto-v4.json");
    let lido: Projeto = serde_json::from_str(&texto).expect("o exemplo v4 abre");
    assert_eq!(lido, exemplo_completo());
    assert_eq!(lido.meta().versao_formato, 4);

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(exemplo_completo()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);
}

/// A folga de encaixe (F9) entrou na v4 sem subir a versão: o arquivo que não a tem abre com o
/// valor inicial de 5 mm, e o exemplo de hoje a grava.
#[test]
fn padrao_sem_a_folga_de_encaixe_abre_com_5_mm() {
    fn tirar(v: &mut serde_json::Value) -> usize {
        match v {
            serde_json::Value::Object(o) => {
                let aqui = usize::from(o.remove("folga_de_encaixe").is_some());
                aqui + o.values_mut().map(tirar).sum::<usize>()
            }
            serde_json::Value::Array(a) => a.iter_mut().map(tirar).sum(),
            _ => 0,
        }
    }
    let mut json: serde_json::Value = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    assert!(tirar(&mut json) > 0, "o exemplo grava a folga de encaixe");
    let lido: Projeto = serde_json::from_value(json).expect("abre sem o campo");
    let padroes: Vec<_> = lido
        .moveis()
        .iter()
        .filter_map(|(_, m)| m.receita.as_ref().map(|r| r.padrao.folga_de_encaixe))
        .collect();
    assert!(!padroes.is_empty());
    assert!(padroes.iter().all(|f| *f == Medida::de_decimos(50)));
    assert_eq!(PadraoConstrutivo::default().folga_de_encaixe.mm(), 5.0);
}

#[test]
fn registro_v4_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v4.json");
    let lido: Registro = serde_json::from_str(&texto).expect("o registro v4 abre");
    assert_eq!(lido, registro_completo());
    let gravado_hoje = serde_json::to_value(registro_completo()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);

    // O registro lido se aplica ao exemplo e o inverso volta.
    let mut p: Projeto = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    p.aplicar(&lido).unwrap();
    assert_ne!(p, exemplo_completo());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_completo());
}

/// A forma nova do registro (etapa 4A): o desenho 2D alterado por diferença, não o desenho
/// inteiro. O arquivo de exemplo é novo (os anteriores não mudam) e o registro de hoje é igual a
/// ele. Aplica ao exemplo, o inverso volta, e o resultado é o mesmo da forma antiga.
#[test]
fn registro_v4_por_diferenca_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v4-desenho-por-diferenca.json");
    let lido: Registro = serde_json::from_str(&texto).expect("o registro por diferença abre");
    assert_eq!(lido, registro_completo_com_diferenca());
    let gravado_hoje = serde_json::to_value(registro_completo_com_diferenca()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);
    assert!(
        texto.contains("\"tabela\": \"diferenca_desenho\""),
        "o desenho 2D tem de estar por diferença"
    );

    let mut p: Projeto = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    p.aplicar(&lido).unwrap();
    // O mesmo projeto que a forma antiga dá.
    let mut q: Projeto = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    q.aplicar(&registro_completo()).unwrap();
    assert_eq!(p, q);
    assert_ne!(p, exemplo_completo());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_completo());
}

#[test]
fn versao_diferente_e_recusada() {
    let mut v: serde_json::Value = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    v["meta"]["versao_formato"] = serde_json::json!(5);
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    assert!(
        erro.starts_with("versão do formato 5 diferente da que este programa abre (4)"),
        "{erro}"
    );
}

/// Os exemplos das versões 1 e 2 continuam guardados (quem os abre é a conversão em cadeia do
/// pacote `arquivo`), mas o modelo, que só lê a versão atual, os recusa: o desenho 2D de antes
/// tem `conteudo` em vez de `documento`, e o da versão 1 não tem as tabelas da versão 2.
#[test]
fn exemplos_v1_e_v2_antigos_sao_recusados_pelo_modelo() {
    for (nome, versao) in [("projeto-v1.json", 1), ("projeto-v2.json", 2)] {
        let texto = std::fs::read_to_string(caminho(nome)).expect("exemplo antigo guardado");
        let erro = serde_json::from_str::<Projeto>(&texto)
            .unwrap_err()
            .to_string();
        assert!(
            erro.starts_with("missing field") || erro.contains("versão do formato"),
            "versão {versao}: {erro}"
        );
    }
}

/// O exemplo v3 guardado só difere do v4 pelo número da versão e por um móvel a mais (o balcão
/// sem fundo): o modelo, que só abre a versão atual, o recusa pela versão. Quem abre arquivos
/// antigos é a conversão 3 → 4 do pacote `arquivo` (a "conversão do sem fundo").
#[test]
fn exemplo_v3_antigo_e_recusado_pelo_modelo() {
    let erro = serde_json::from_str::<Projeto>(&ler("projeto-v3.json"))
        .unwrap_err()
        .to_string();
    assert!(
        erro.starts_with("versão do formato 3 diferente da que este programa abre (4)"),
        "{erro}"
    );
}

#[test]
fn arquivo_invalido_e_recusado_ao_abrir() {
    let mut v: serde_json::Value = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    // A janela passa a apontar para uma parede que não existe.
    v["aberturas"]["00000000-0000-0000-0000-000000000020"]["parede"] =
        serde_json::json!("00000000-0000-0000-0000-0000000000ff");
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    assert!(
        erro.starts_with(
            "abertura 00000000-0000-0000-0000-000000000020: o campo parede aponta para parede \
             00000000-0000-0000-0000-0000000000ff, que não existe"
        ),
        "{erro}"
    );
}

/// As "assinaturas" de um JSON: para cada texto, o caminho de chaves até ele (sem os UUIDs
/// das tabelas e sem índices de lista) e o valor, como `chapas.papel.tipo=porta`.
fn assinaturas(v: &serde_json::Value) -> BTreeSet<String> {
    fn andar(v: &serde_json::Value, caminho: &mut Vec<String>, saida: &mut BTreeSet<String>) {
        match v {
            serde_json::Value::Object(mapa) => {
                for (chave, valor) in mapa {
                    let e_uuid = Uuid::parse_str(chave).is_ok();
                    if !e_uuid {
                        caminho.push(chave.clone());
                    }
                    andar(valor, caminho, saida);
                    if !e_uuid {
                        caminho.pop();
                    }
                }
            }
            serde_json::Value::Array(itens) => {
                for item in itens {
                    andar(item, caminho, saida);
                }
            }
            serde_json::Value::String(s) => {
                saida.insert(format!("{}={s}", caminho.join(".")));
            }
            _ => {}
        }
    }
    let mut saida = BTreeSet::new();
    andar(v, &mut Vec::new(), &mut saida);
    saida
}

/// A assinatura de uma variante quando gravada sob o caminho `sufixo`: texto
/// (`sufixo=valor`) ou objeto com etiqueta (`sufixo.tipo=valor`).
fn assinatura_da_variante<T: Serialize>(sufixo: &str, variante: &T) -> String {
    match serde_json::to_value(variante).unwrap() {
        serde_json::Value::String(s) => format!("{sufixo}={s}"),
        serde_json::Value::Object(mapa) => {
            let (etiqueta, valor) = ["forma", "tipo", "modelo", "tabela"]
                .iter()
                .find_map(|k| mapa.get(*k).map(|v| (*k, v)))
                .expect("objeto com etiqueta");
            format!("{sufixo}.{etiqueta}={}", valor.as_str().unwrap())
        }
        outro => panic!("variante gravada como {outro}"),
    }
}

/// Lista todas as variantes de um enum: cada valor vem com o padrão da sua variante, e o
/// `match` abaixo não compila se faltar alguma (acrescentar variante ao enum obriga a
/// acrescentá-la aqui, e então ao exemplo).
macro_rules! variantes {
    ($tipo:ty: $($valor:expr => $padrao:pat),+ $(,)?) => {{
        let lista: Vec<$tipo> = vec![$($valor),+];
        for v in &lista {
            match v {
                $($padrao)|+ => {}
            }
        }
        lista
    }};
}

/// Confere que cada variante aparece em alguma assinatura terminada pelo caminho dado.
fn conferir<T: Serialize + std::fmt::Debug>(
    assinaturas: &BTreeSet<String>,
    faltando: &mut Vec<String>,
    sufixos: &[&str],
    variantes: Vec<T>,
) {
    for v in variantes {
        let achou = sufixos.iter().any(|sufixo| {
            let alvo = assinatura_da_variante(sufixo, &v);
            assinaturas
                .iter()
                .any(|a| a == &alvo || a.ends_with(&format!(".{alvo}")))
        });
        if !achou {
            faltando.push(format!("{v:?} (em {sufixos:?})"));
        }
    }
}

/// A chamada (LEADER) é uma variante acrescentada à `Forma2D` depois do exemplo v3 (que não
/// subiu a versão do formato): o exemplo v4 abre igual, um documento com chamada vai e volta pelo
/// JSON, e o JSON de um documento sem chamada não muda.
#[test]
fn chamada_e_variante_acrescentada_sem_mudar_o_exemplo_v4() {
    let lido: Projeto = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    assert_eq!(lido, exemplo_completo());
    assert!(!ler("projeto-v4.json").contains("chamada"));

    let mut c = Chamada::default();
    c.vertices.push(Vetor3D::novo(1.0, 2.0, 0.0));
    c.anotacao = Some(id(7));
    let e = Entidade2D::nova(Forma2D::Chamada(c));
    let json = serde_json::to_value(&e).unwrap();
    assert_eq!(json["forma"], "chamada");
    assert_eq!(serde_json::from_value::<Entidade2D>(json).unwrap(), e);
}

/// Ouro fixo de uma chamada (LEADER) e da anotação ligada a ela. O arquivo foi gravado uma vez
/// e é independente dos exemplos de projeto e do `.axarq` de qualquer versão (a chamada é
/// variante acrescentada, não mudou a versão do formato). Não é regravado ao subir a versão.
fn entidades_com_chamada_esperadas() -> Vec<Entidade2D> {
    let mut texto = Entidade2D::nova(Forma2D::TextoMultilinha(TextoMultilinha {
        valor: "Furo passante".into(),
        altura: 2.5,
        posicao: Vetor3D::novo(36.0, 15.0, 0.0),
        ..TextoMultilinha::default()
    }));
    texto.id = id(0xa1);
    let chamada = Chamada {
        estilo: "Standard".into(),
        seta: true,
        caminho: 1,
        tipo_anotacao: 0,
        direcao_gancho: 1,
        com_gancho: true,
        altura_anotacao: 2.5,
        largura_anotacao: 12.25,
        vertices: vec![
            Vetor3D::novo(0.0, 0.0, 0.0),
            Vetor3D::novo(20.0, 15.0, 0.0),
            Vetor3D::novo(35.0, 15.0, 0.0),
        ],
        cor_da_chamada: 3,
        anotacao: Some(id(0xa1)),
        direcao_horizontal: Vetor3D::novo(-1.0, 0.0, 0.0),
        deslocamento_do_bloco: Vetor3D::novo(4.5, -2.0, 0.0),
        deslocamento_da_anotacao: Vetor3D::novo(5.25, 1.5, 0.0),
    };
    let mut e = Entidade2D::nova(Forma2D::Chamada(chamada));
    e.id = id(0xa2);
    e.comuns.camada = "COTAS".into();
    vec![texto, e]
}

#[test]
fn ouro_da_chamada_abre_e_e_igual_ao_esperado() {
    let texto = ler("entidades-com-chamada-v3.json");
    let lido: Vec<Entidade2D> = serde_json::from_str(&texto).expect("o ouro da chamada abre");
    assert_eq!(lido, entidades_com_chamada_esperadas());
    assert!(matches!(&lido[1].forma, Forma2D::Chamada(c) if c.anotacao == Some(lido[0].id)));

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(entidades_com_chamada_esperadas()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);
}

#[test]
fn ouro_da_chamada_faz_ida_e_volta() {
    let lido: Vec<Entidade2D> =
        serde_json::from_str(&ler("entidades-com-chamada-v3.json")).unwrap();
    let gravado = serde_json::to_string_pretty(&lido).unwrap();
    let de_novo: Vec<Entidade2D> = serde_json::from_str(&gravado).unwrap();
    assert_eq!(de_novo, lido);
    // Gravar de novo reproduz o arquivo byte a byte (menos a quebra de linha final).
    assert_eq!(gravado, ler("entidades-com-chamada-v3.json").trim_end());
}

/// Ouro fixo de um documento com a camada atual escolhida (campo acrescentado na etapa 3B do CAD
/// 2D). O campo só aparece no JSON quando existe: documento sem ele grava igual a antes (os
/// exemplos de projeto seguem sem `camada_atual`). Independente da versão do formato: o arquivo
/// (`-v3`, do nome da época) não é regravado ao subir a versão.
fn documento_com_camada_atual_esperado() -> Documento2D {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDE"));
    d.camada_atual = Some("PAREDE".into());
    d
}

#[test]
fn ouro_da_camada_atual_abre_e_faz_ida_e_volta() {
    let texto = ler("documento-camada-atual-v3.json");
    let lido: Documento2D = serde_json::from_str(&texto).expect("o ouro da camada atual abre");
    assert_eq!(lido, documento_com_camada_atual_esperado());
    assert_eq!(lido.nome_da_camada_atual(), "PAREDE");
    let gravado = serde_json::to_string_pretty(&lido).unwrap();
    assert_eq!(gravado, texto.trim_end());
}

#[test]
fn camada_atual_so_aparece_no_json_quando_existe() {
    let d = Documento2D::novo();
    assert_eq!(d.nome_da_camada_atual(), "0");
    let v = serde_json::to_value(&d).unwrap();
    assert!(v.get("camada_atual").is_none());
    // Os exemplos de antes (v3 e v4 sem o campo) abrem sem o campo e gravam sem ele.
    let p: Projeto = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    for (_, desenho) in p.desenhos().iter() {
        assert_eq!(desenho.documento.camada_atual, None);
    }
    assert!(!ler("projeto-v4.json").contains("camada_atual"));
    assert!(
        !serde_json::to_string(&exemplo_completo())
            .unwrap()
            .contains("camada_atual")
    );
}

#[test]
fn exemplo_v4_tem_todas_as_variantes() {
    let projeto: serde_json::Value = serde_json::from_str(&ler("projeto-v4.json")).unwrap();
    let a = assinaturas(&projeto);
    let m = Medida::ZERO;
    let ch = || Chave::nova(0, Papel::Base, 0);
    let chf = || ChaveFerragem::de_uma_chapa(TipoFerragem::Puxador, ch(), 0);
    let f: Id<FerragemAplicada> = id(1);
    let mut falta = Vec::new();

    conferir(
        &a,
        &mut falta,
        &["caixa.tampo"],
        variantes![Tampo:
            Tampo::Inteiro => Tampo::Inteiro,
            Tampo::Travessas { largura: m } => Tampo::Travessas { .. },
            Tampo::Nenhum => Tampo::Nenhum,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["caixa.base", "padrao.base"],
        variantes![Base:
            Base::Pes { altura: m, recuo_rodape: m } => Base::Pes { .. },
            Base::Rodape { altura: m, recuo: m } => Base::Rodape { .. },
            Base::Chao => Base::Chao,
            Base::Suspenso => Base::Suspenso,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["frentes.tipo"],
        variantes![TipoFrente:
            TipoFrente::Porta { lado: LadoPorta::Esquerda } => TipoFrente::Porta { .. },
            TipoFrente::ParDePortas => TipoFrente::ParDePortas,
            TipoFrente::Basculante => TipoFrente::Basculante,
            TipoFrente::Fixa => TipoFrente::Fixa,
            TipoFrente::Aberto => TipoFrente::Aberto,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["frentes.tipo.lado"],
        variantes![LadoPorta:
            LadoPorta::Esquerda => LadoPorta::Esquerda,
            LadoPorta::Direita => LadoPorta::Direita,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["frentes.sobreposicao"],
        variantes![Sobreposicao:
            Sobreposicao::Total => Sobreposicao::Total,
            Sobreposicao::Meia => Sobreposicao::Meia,
            Sobreposicao::Embutida => Sobreposicao::Embutida,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["padrao.fundo"],
        variantes![Fundo:
            Fundo::Rasgo { recuo: m, profundidade: m, folga_largura: m, folga_profundidade: m }
                => Fundo::Rasgo { .. },
            Fundo::Sobreposto => Fundo::Sobreposto,
            Fundo::SemFundo => Fundo::SemFundo,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["padrao.juncao"],
        variantes![JuncaoCaixa:
            JuncaoCaixa::MinifixCavilha => JuncaoCaixa::MinifixCavilha,
            JuncaoCaixa::Cavilha => JuncaoCaixa::Cavilha,
            JuncaoCaixa::Parafuso => JuncaoCaixa::Parafuso,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["padrao.montagem"],
        variantes![Montagem:
            Montagem::LateraisInteiras => Montagem::LateraisInteiras,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["fita.frentes", "fita.caixa", "fita.lateral_a_vista"],
        variantes![BordasComFita:
            BordasComFita::Nenhuma => BordasComFita::Nenhuma,
            BordasComFita::SoFrente => BordasComFita::SoFrente,
            BordasComFita::TodasMenosTraseira => BordasComFita::TodasMenosTraseira,
            BordasComFita::Todas => BordasComFita::Todas,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["fita.rodape", "fita.pecas_gaveta"],
        variantes![BordasDePainel:
            BordasDePainel::Nenhuma => BordasDePainel::Nenhuma,
            BordasDePainel::SoCima => BordasDePainel::SoCima,
            BordasDePainel::CimaEPontas => BordasDePainel::CimaEPontas,
            BordasDePainel::Todas => BordasDePainel::Todas,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["puxador.porta"],
        variantes![PuxadorPorta:
            PuxadorPorta::CantoOpostoADobradica => PuxadorPorta::CantoOpostoADobradica,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["puxador.gaveta"],
        variantes![PuxadorGaveta:
            PuxadorGaveta::Centralizado => PuxadorGaveta::Centralizado,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["gaveta.fundo"],
        variantes![FixacaoFundoGaveta:
            FixacaoFundoGaveta::PregadoPorBaixo => FixacaoFundoGaveta::PregadoPorBaixo,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["interior.conteudo", "vao.conteudo"],
        variantes![Conteudo:
            Conteudo::Livre(vec![]) => Conteudo::Livre(_),
            Conteudo::Dividido { sentido: Sentido::Vertical, partes: vec![] }
                => Conteudo::Dividido { .. },
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["conteudo.valor.sentido"],
        variantes![Sentido:
            Sentido::Vertical => Sentido::Vertical,
            Sentido::Horizontal => Sentido::Horizontal,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["partes.tamanho", "valor.altura", "valor.frentes"],
        variantes![Tamanho:
            Tamanho::Fixo(m) => Tamanho::Fixo(_),
            Tamanho::Proporcao(1) => Tamanho::Proporcao(_),
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["conteudo.valor"],
        variantes![Item:
            Item::PrateleiraFixa { no: 0, altura: Tamanho::Proporcao(1) }
                => Item::PrateleiraFixa { .. },
            Item::PrateleirasRegulaveis { no: 0, quantidade: 1, recuo: m }
                => Item::PrateleirasRegulaveis { .. },
            Item::Gaveteiro { no: 0, frentes: vec![], corredica: id(1), puxador: None }
                => Item::Gaveteiro { .. },
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["ajustes.mudanca"],
        variantes![Mudanca:
            Mudanca::Material(id(1)) => Mudanca::Material(_),
            Mudanca::Veio(Veio::Largura) => Mudanca::Veio(_),
            Mudanca::Fita { borda: Borda::C1, fita: None } => Mudanca::Fita { .. },
            Mudanca::Medida { campo: Campo::Largura, valor: Valor::Somar(m) }
                => Mudanca::Medida { .. },
            Mudanca::Deslocar { dx: m, dy: m, dz: m } => Mudanca::Deslocar { .. },
            Mudanca::Suprimir => Mudanca::Suprimir,
            Mudanca::UsinagemExtra(Usinagem::Recorte {
                contorno: vec![],
                origem: OrigemUsinagem::Manual,
            }) => Mudanca::UsinagemExtra(_),
            Mudanca::TrocarItem(id(1)) => Mudanca::TrocarItem(_),
            Mudanca::Reposicionar(m) => Mudanca::Reposicionar(_),
            Mudanca::Nota(String::new()) => Mudanca::Nota(_),
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["mudanca.valor.campo"],
        variantes![Campo:
            Campo::Comprimento => Campo::Comprimento,
            Campo::Largura => Campo::Largura,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["mudanca.valor.valor"],
        variantes![Valor:
            Valor::Somar(m) => Valor::Somar(_),
            Valor::Fixar(m) => Valor::Fixar(_),
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["mudanca.valor.borda"],
        variantes![Borda:
            Borda::C1 => Borda::C1,
            Borda::C2 => Borda::C2,
            Borda::L1 => Borda::L1,
            Borda::L2 => Borda::L2,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["ajustes.alvo"],
        variantes![Alvo:
            Alvo::Chapa(ch()) => Alvo::Chapa(_),
            Alvo::Ferragem(chf()) => Alvo::Ferragem(_),
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["chapas.usinagens"],
        variantes![Usinagem:
            Usinagem::Furo {
                face: Face::C1, x: m, y: m, diametro: m, profundidade: m,
                passante: false, escareado: false, origem: OrigemUsinagem::Manual,
            } => Usinagem::Furo { .. },
            Usinagem::Rasgo {
                face: Face::C1, de: Ponto2::default(), ate: Ponto2::default(),
                largura: m, profundidade: m, origem: OrigemUsinagem::Manual,
            } => Usinagem::Rasgo { .. },
            Usinagem::Rebaixo {
                face: Face::C1, contorno: vec![], profundidade: m, origem: OrigemUsinagem::Manual,
            } => Usinagem::Rebaixo { .. },
            Usinagem::Recorte { contorno: vec![], origem: OrigemUsinagem::Manual }
                => Usinagem::Recorte { .. },
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["chapas.usinagens.face"],
        variantes![Face:
            Face::Principal => Face::Principal,
            Face::Verso => Face::Verso,
            Face::C1 => Face::C1,
            Face::C2 => Face::C2,
            Face::L1 => Face::L1,
            Face::L2 => Face::L2,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["chapas.usinagens.origem"],
        variantes![OrigemUsinagem:
            OrigemUsinagem::Ferragem(f) => OrigemUsinagem::Ferragem(_),
            OrigemUsinagem::Receita => OrigemUsinagem::Receita,
            OrigemUsinagem::Manual => OrigemUsinagem::Manual,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["chapas.origem"],
        variantes![Origem:
            Origem::Gerada { chave: ch() } => Origem::Gerada { .. },
            Origem::Manual => Origem::Manual,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["ferragens.origem"],
        variantes![Origem<ChaveFerragem>:
            Origem::Gerada { chave: chf() } => Origem::Gerada { .. },
            Origem::Manual => Origem::Manual,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["papel"],
        variantes![Papel:
            Papel::LateralEsquerda => Papel::LateralEsquerda,
            Papel::LateralDireita => Papel::LateralDireita,
            Papel::Base => Papel::Base,
            Papel::Tampo => Papel::Tampo,
            Papel::TravessaFrontal => Papel::TravessaFrontal,
            Papel::TravessaTraseira => Papel::TravessaTraseira,
            Papel::Fundo => Papel::Fundo,
            Papel::Divisoria => Papel::Divisoria,
            Papel::PrateleiraFixa => Papel::PrateleiraFixa,
            Papel::PrateleiraRegulavel => Papel::PrateleiraRegulavel,
            Papel::Porta => Papel::Porta,
            Papel::FrenteGaveta => Papel::FrenteGaveta,
            Papel::FrenteFixa => Papel::FrenteFixa,
            Papel::LateralGaveta => Papel::LateralGaveta,
            Papel::ContrafrenteGaveta => Papel::ContrafrenteGaveta,
            Papel::TraseiraGaveta => Papel::TraseiraGaveta,
            Papel::FundoGaveta => Papel::FundoGaveta,
            Papel::Rodape => Papel::Rodape,
            Papel::Tamponamento => Papel::Tamponamento,
            Papel::Fechamento => Papel::Fechamento,
            Papel::Outro(String::new()) => Papel::Outro(_),
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["chave.tipo", "alvo.valor.tipo"],
        variantes![TipoFerragem:
            TipoFerragem::Minifix => TipoFerragem::Minifix,
            TipoFerragem::Cavilha => TipoFerragem::Cavilha,
            TipoFerragem::Parafuso => TipoFerragem::Parafuso,
            TipoFerragem::Dobradica => TipoFerragem::Dobradica,
            TipoFerragem::Corredica => TipoFerragem::Corredica,
            TipoFerragem::Suporte => TipoFerragem::Suporte,
            TipoFerragem::Puxador => TipoFerragem::Puxador,
            TipoFerragem::Pistao => TipoFerragem::Pistao,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["chapas.veio"],
        variantes![Veio:
            Veio::Comprimento => Veio::Comprimento,
            Veio::Largura => Veio::Largura,
            Veio::Indiferente => Veio::Indiferente,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["itens_ferragem.regra"],
        variantes![RegraFuracao:
            RegraFuracao::minifix() => RegraFuracao::Minifix(_),
            RegraFuracao::cavilha() => RegraFuracao::Cavilha(_),
            RegraFuracao::parafuso_montagem() => RegraFuracao::ParafusoMontagem(_),
            RegraFuracao::dobradica_caneco() => RegraFuracao::DobradicaCaneco(_),
            RegraFuracao::corredica_telescopica() => RegraFuracao::CorredicaTelescopica(_),
            RegraFuracao::suporte_prateleira() => RegraFuracao::SuportePrateleira(_),
            RegraFuracao::puxador() => RegraFuracao::Puxador(_),
            RegraFuracao::pistao() => RegraFuracao::Pistao(_),
        ],
    );
    // A regra da dobradiça também grava sobreposição (as outras variantes já foram
    // conferidas nas frentes).
    conferir(
        &a,
        &mut falta,
        &["regra.sobreposicao"],
        vec![Sobreposicao::Total],
    );
    conferir(
        &a,
        &mut falta,
        &["materiais.tipo"],
        variantes![TipoMaterial:
            TipoMaterial::Chapa {
                espessura: m, comprimento: m, largura: m, tem_veio: false, refilo: m,
            } => TipoMaterial::Chapa { .. },
            TipoMaterial::Fita { largura: m, espessura: m, combina_com: None }
                => TipoMaterial::Fita { .. },
            TipoMaterial::Outro => TipoMaterial::Outro,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &[
            "paredes.fase",
            "aberturas.fase",
            "pisos.fase",
            "forros.fase",
        ],
        variantes![Fase:
            Fase::Existente => Fase::Existente,
            Fase::Demolir => Fase::Demolir,
            Fase::Construir => Fase::Construir,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["aberturas.tipo"],
        variantes![TipoAbertura:
            TipoAbertura::Porta => TipoAbertura::Porta,
            TipoAbertura::Janela => TipoAbertura::Janela,
            TipoAbertura::Vao => TipoAbertura::Vao,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["sentido.dobradica"],
        variantes![LadoPorta:
            LadoPorta::Esquerda => LadoPorta::Esquerda,
            LadoPorta::Direita => LadoPorta::Direita,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["paredes.lado_referencia"],
        variantes![LadoReferencia:
            LadoReferencia::Esquerdo => LadoReferencia::Esquerdo,
            LadoReferencia::Centro => LadoReferencia::Centro,
            LadoReferencia::Direito => LadoReferencia::Direito,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["dicas.eixo_espessura"],
        variantes![Eixo:
            Eixo::X => Eixo::X,
            Eixo::Y => Eixo::Y,
            Eixo::Z => Eixo::Z,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["camera.projecao"],
        variantes![Projecao:
            Projecao::Perspectiva { campo_de_visao: 1.0 } => Projecao::Perspectiva { .. },
            Projecao::Ortogonal { altura: 1.0 } => Projecao::Ortogonal { .. },
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["desenhos.dono"],
        variantes![DonoDesenho:
            DonoDesenho::Projeto => DonoDesenho::Projeto,
            DonoDesenho::Ambiente { ambiente: id(1) } => DonoDesenho::Ambiente { .. },
        ],
    );
    // A chamada (LEADER, `Forma2D::Chamada`) entrou depois do exemplo, como variante nova que não
    // muda nada do que já estava gravado (o exemplo não é regravado): fica de fora desta conferência
    // e tem o teste `chamada_e_variante_acrescentada_sem_mudar_o_exemplo_v4`. A lista abaixo
    // continua exaustiva (o `match` da macro não compila se faltar uma variante).
    let formas = variantes![Forma2D:
        Forma2D::Linha(Linha::default()) => Forma2D::Linha(_),
        Forma2D::Polilinha(Polilinha::default()) => Forma2D::Polilinha(_),
        Forma2D::Circulo(Circulo::default()) => Forma2D::Circulo(_),
        Forma2D::Arco(Arco::default()) => Forma2D::Arco(_),
        Forma2D::Texto(Texto::default()) => Forma2D::Texto(_),
        Forma2D::DefinicaoAtributo(DefinicaoAtributo::default()) => Forma2D::DefinicaoAtributo(_),
        Forma2D::Insercao(Insercao::default()) => Forma2D::Insercao(_),
        Forma2D::TextoMultilinha(TextoMultilinha::default()) => Forma2D::TextoMultilinha(_),
        Forma2D::Hachura(Hachura::default()) => Forma2D::Hachura(_),
        Forma2D::Ponto(PontoCad::default()) => Forma2D::Ponto(_),
        Forma2D::Solido(Solido::default()) => Forma2D::Solido(_),
        Forma2D::Cota(Cota::default()) => Forma2D::Cota(_),
        Forma2D::Janela(Janela::default()) => Forma2D::Janela(_),
        Forma2D::Guardada { tipo: String::new(), grupos: vec![] } => Forma2D::Guardada { .. },
        Forma2D::Chamada(Chamada::default()) => Forma2D::Chamada(_),
    ];
    conferir(
        &a,
        &mut falta,
        &["documento.modelo", "documento.entidades", "entidades"],
        formas
            .into_iter()
            .filter(|f| !matches!(f, Forma2D::Chamada(_)))
            .collect(),
    );
    conferir(
        &a,
        &mut falta,
        &["contornos.bordas"],
        variantes![BordaHachura:
            BordaHachura::Linha { inicio: Ponto2D::default(), fim: Ponto2D::default() }
                => BordaHachura::Linha { .. },
            BordaHachura::Arco {
                centro: Ponto2D::default(), raio: 1.0, angulo_inicio: 0.0, angulo_fim: 1.0,
                anti_horario: true,
            } => BordaHachura::Arco { .. },
            BordaHachura::Elipse {
                centro: Ponto2D::default(), eixo_maior: Ponto2D::default(), razao: 1.0,
                angulo_inicio: 0.0, angulo_fim: 1.0, anti_horario: true,
            } => BordaHachura::Elipse { .. },
            BordaHachura::Spline {
                grau: 3, racional: false, periodica: false, nos: vec![], controle: vec![],
                pesos: vec![],
            } => BordaHachura::Spline { .. },
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["documento.modelo.tipo", "modelo.tipo"],
        variantes![TipoCota:
            TipoCota::Linear => TipoCota::Linear,
            TipoCota::Alinhada => TipoCota::Alinhada,
            TipoCota::Angular2Linhas => TipoCota::Angular2Linhas,
            TipoCota::Diametro => TipoCota::Diametro,
            TipoCota::Raio => TipoCota::Raio,
            TipoCota::Angular3Pontos => TipoCota::Angular3Pontos,
            TipoCota::Ordenada => TipoCota::Ordenada,
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["avisos_aceitos.objetos"],
        variantes![RefObjeto:
            RefObjeto::Chapa(id(1)) => RefObjeto::Chapa(_),
            RefObjeto::Ferragem(f) => RefObjeto::Ferragem(_),
            RefObjeto::Movel(id(1)) => RefObjeto::Movel(_),
        ],
    );

    // O registro de exemplo: uma alteração de cada tabela e dos dados gerais.
    let registro: serde_json::Value = serde_json::from_str(&ler("registro-v4.json")).unwrap();
    let r = assinaturas(&registro);
    conferir(
        &r,
        &mut falta,
        &["alteracoes"],
        variantes![NomeTabela:
            NomeTabela::Meta => NomeTabela::Meta,
            NomeTabela::Niveis => NomeTabela::Niveis,
            NomeTabela::Ambientes => NomeTabela::Ambientes,
            NomeTabela::Paredes => NomeTabela::Paredes,
            NomeTabela::Aberturas => NomeTabela::Aberturas,
            NomeTabela::Comodos => NomeTabela::Comodos,
            NomeTabela::Pisos => NomeTabela::Pisos,
            NomeTabela::Forros => NomeTabela::Forros,
            NomeTabela::Moveis => NomeTabela::Moveis,
            NomeTabela::Chapas => NomeTabela::Chapas,
            NomeTabela::Ferragens => NomeTabela::Ferragens,
            NomeTabela::Malhas => NomeTabela::Malhas,
            NomeTabela::Materiais => NomeTabela::Materiais,
            NomeTabela::ItensFerragem => NomeTabela::ItensFerragem,
            NomeTabela::Desenhos => NomeTabela::Desenhos,
            NomeTabela::Cenas => NomeTabela::Cenas,
            NomeTabela::Etiquetas => NomeTabela::Etiquetas,
            NomeTabela::Recursos => NomeTabela::Recursos,
            NomeTabela::AvisosAceitos => NomeTabela::AvisosAceitos,
        ]
        .into_iter()
        .map(|t| serde_json::json!({ "tabela": t }))
        .collect(),
    );

    assert!(
        falta.is_empty(),
        "variantes que faltam no exemplo v4:\n{}",
        falta.join("\n")
    );
}

/// O próprio conferidor acusa variante que falta (senão o teste acima nunca falharia).
#[test]
fn conferidor_acusa_variante_que_falta() {
    let a = assinaturas(&serde_json::json!({ "caixa": { "tampo": { "tipo": "inteiro" } } }));
    let mut falta = Vec::new();
    conferir(
        &a,
        &mut falta,
        &["caixa.tampo"],
        vec![Tampo::Inteiro, Tampo::Nenhum],
    );
    assert_eq!(falta, vec!["Nenhum (em [\"caixa.tampo\"])".to_owned()]);
}

/// Grava o exemplo novo da forma por diferença (nunca regrava um que já existe).
#[test]
#[ignore = "grava o exemplo do registro por diferença se ele ainda não existe"]
fn gravar_exemplo_v4_por_diferenca() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let destino = caminho("registro-v4-desenho-por-diferenca.json");
    assert!(!destino.exists(), "o exemplo já existe: não se regrava");
    let mut texto = serde_json::to_string_pretty(&registro_completo_com_diferenca()).unwrap();
    texto.push('\n');
    std::fs::write(destino, texto).unwrap();
}

#[test]
#[ignore = "regrava os arquivos de exemplo; usar só ao criar versão nova do formato"]
fn gravar_exemplo_v4() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let mut texto = serde_json::to_string_pretty(&exemplo_completo()).unwrap();
    texto.push('\n');
    std::fs::write(caminho("projeto-v4.json"), texto).unwrap();
    let mut texto = serde_json::to_string_pretty(&registro_completo()).unwrap();
    texto.push('\n');
    std::fs::write(caminho("registro-v4.json"), texto).unwrap();
}
