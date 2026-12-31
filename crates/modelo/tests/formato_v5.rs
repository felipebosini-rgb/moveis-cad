//! Os arquivos de exemplo da versão 5 do formato (projeto e registro) continuam abrindo, são
//! iguais ao esperado, fazem ida e volta sem perda e cobrem toda variante gravável de todo enum.
//!
//! A versão 5 é a das mudanças do núcleo de chapas: `Fundo::SemFundo` (decisão F4), o pistão da
//! frente basculante e a folga de encaixe do padrão. O exemplo da versão 5 é o `exemplo_completo`
//! (que cobre essas variantes) mais o que a versão 4 trouxe (vistas nomeadas e pranchas, etapa 6A
//! do CAD 2D): `comum::v5`.
//!
//! Para gravar os arquivos (só ao criar o exemplo; nunca regrava um que existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p modelo --test formato_v5 -- --ignored`.

mod comum;

use std::collections::BTreeSet;
use std::path::PathBuf;

use comum::completo::{exemplo_completo, registro_completo, registro_completo_com_diferenca};
use comum::v5::*;
use comum::*;
use modelo::*;
use serde::Serialize;

fn caminho(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(caminho(nome)).expect("arquivo de exemplo v5")
}

#[test]
fn exemplo_v5_abre_e_e_igual_ao_esperado() {
    let texto = ler("projeto-v5.json");
    let lido = projeto_de_json_v5(&texto);
    assert_igual_com_folga(&lido, &exemplo_v5());
    assert_eq!(lido.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.vistas().len(), 4);
    assert_eq!(lido.pranchas().len(), 2);

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(exemplo_v5()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let do_arquivo = projeto_v5_para_v16(do_arquivo);
    assert_json_com_folga(&gravado_hoje, &do_arquivo);
}

/// A folga de encaixe (F9) é da v5: o arquivo que não a tem abre com o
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
    let mut json: serde_json::Value =
        projeto_v5_para_v16(serde_json::from_str(&ler("projeto-v5.json")).unwrap());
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
fn registro_v5_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v5.json");
    let lido = registro_de_json_v5(&texto);
    assert_igual_com_folga(&lido, &registro_completo());
    let gravado_hoje = serde_json::to_value(registro_completo()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let do_arquivo = registro_v5_para_v16(do_arquivo);
    assert_json_com_folga(&gravado_hoje, &do_arquivo);

    // O registro se aplica ao exemplo completo (o antes dele tem de conferir; o exemplo da
    // versão 5 inteiro tem também os dados gerais das pranchas) e o inverso volta. É o registro
    // calculado, igual ao lido acima: o exemplo também é calculado, e o antes do registro lido pode
    // ter 1 ulp de diferença no Windows (seno e cosseno), o que o `aplicar` recusa.
    let registro = registro_completo();
    let mut p = exemplo_completo();
    p.aplicar(&registro).unwrap();
    assert_ne!(p, exemplo_completo());
    p.aplicar(&registro.inverso()).unwrap();
    assert_eq!(p, exemplo_completo());
}

/// A forma nova do registro (etapa 4A): o desenho 2D alterado por diferença, não o desenho
/// inteiro. O arquivo de exemplo é novo (os anteriores não mudam) e o registro de hoje é igual a
/// ele. Aplica ao exemplo, o inverso volta, e o resultado é o mesmo da forma antiga.
#[test]
fn registro_v5_por_diferenca_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v5-desenho-por-diferenca.json");
    let lido = registro_de_json_v5(&texto);
    assert_eq!(lido, registro_completo_com_diferenca());
    let gravado_hoje = serde_json::to_value(registro_completo_com_diferenca()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let do_arquivo = registro_v5_para_v16(do_arquivo);
    assert_eq!(gravado_hoje, do_arquivo);
    assert!(
        texto.contains("\"tabela\": \"diferenca_desenho\""),
        "o desenho 2D tem de estar por diferença"
    );

    let mut p = exemplo_completo();
    p.aplicar(&lido).unwrap();
    // O mesmo projeto que a forma antiga dá.
    let mut q = exemplo_completo();
    q.aplicar(&registro_completo()).unwrap();
    assert_eq!(p, q);
    assert_ne!(p, exemplo_completo());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_completo());
}

#[test]
fn versao_diferente_e_recusada() {
    let mut v: serde_json::Value =
        projeto_v5_para_v16(serde_json::from_str(&ler("projeto-v5.json")).unwrap());
    v["meta"]["versao_formato"] = serde_json::json!(modelo::VERSAO_FORMATO + 1);
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    let esperado = format!(
        "versão do formato {} diferente da que este programa abre ({})",
        modelo::VERSAO_FORMATO + 1,
        modelo::VERSAO_FORMATO
    );
    assert!(erro.starts_with(&esperado), "{erro}");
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

/// Os exemplos v3 e v4 guardados diferem do v5 pelo número da versão e pelo que a v5 acrescenta
/// (o balcão sem fundo, o pistão, a folga de encaixe): o modelo, que só abre a versão atual, os
/// recusa. O v4 pela versão; o v3, que nem tem as tabelas de vistas e de pranchas, por faltar
/// campo. Quem abre arquivos antigos é a conversão em cadeia do pacote `arquivo` (a 4 → 5 é a
/// "conversão do sem fundo, do pistão e da folga de encaixe").
#[test]
fn exemplos_v3_e_v4_antigos_sao_recusados_pelo_modelo() {
    let erro = serde_json::from_str::<Projeto>(&ler("projeto-v3.json"))
        .unwrap_err()
        .to_string();
    assert!(erro.starts_with("missing field"), "{erro}");
    let erro = serde_json::from_str::<Projeto>(&ler("projeto-v4.json"))
        .unwrap_err()
        .to_string();
    assert!(erro.starts_with("missing field `trechos`"), "{erro}");
}

#[test]
fn arquivo_invalido_e_recusado_ao_abrir() {
    let mut v: serde_json::Value =
        projeto_v5_para_v16(serde_json::from_str(&ler("projeto-v5.json")).unwrap());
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
/// subiu a versão do formato): o exemplo v5 abre igual, um documento com chamada vai e volta pelo
/// JSON, e o JSON de um documento sem chamada não muda.
#[test]
fn chamada_e_variante_acrescentada_sem_mudar_o_exemplo_v5() {
    let lido = projeto_de_json_v5(&ler("projeto-v5.json"));
    assert_igual_com_folga(&lido, &exemplo_v5());
    assert!(!ler("projeto-v5.json").contains("chamada"));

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
    let p = projeto_de_json_v5(&ler("projeto-v5.json"));
    for (_, desenho) in p.desenhos().iter() {
        assert_eq!(desenho.documento.camada_atual, None);
    }
    assert!(!ler("projeto-v5.json").contains("camada_atual"));
    assert!(
        !serde_json::to_string(&exemplo_completo())
            .unwrap()
            .contains("camada_atual")
    );
}

#[test]
fn exemplo_v5_tem_todas_as_variantes() {
    let projeto: serde_json::Value = serde_json::from_str(&ler("projeto-v5.json")).unwrap();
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
            TipoFrente::Correr => TipoFrente::Correr,
            TipoFrente::PortaDeCanto => TipoFrente::PortaDeCanto,
        ]
        .into_iter()
        // A frente de correr entrou na v8 e a porta de canto na v12; o exemplo v5 é histórico e
        // não as tem.
        .filter(|t| !matches!(t, TipoFrente::Correr | TipoFrente::PortaDeCanto))
        .collect(),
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
            Item::Gaveteiro { no: 0, frentes: vec![], corredica: id(1), puxador: None, construcao: Default::default() }
                => Item::Gaveteiro { .. },
            Item::FerragemDeCanto { no: 0, item: id(1) } => Item::FerragemDeCanto { .. },
            Item::Cabideiro { no: 0, tubo: id(1), suporte: None, distancia_topo: None }
                => Item::Cabideiro { .. },
        ]
        .into_iter()
        // A ferragem de canto entrou na v12 e o cabideiro na v13; o exemplo v5 é histórico e não
        // os tem.
        .filter(|i| !matches!(i, Item::FerragemDeCanto { .. } | Item::Cabideiro { .. }))
        .collect(),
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
                fita: None,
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
            Usinagem::Recorte { contorno: vec![], origem: OrigemUsinagem::Manual, fita: None }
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
            Papel::PortaCorrer => Papel::PortaCorrer,
            Papel::Regua => Papel::Regua,
            Papel::ReforcoDeCanto => Papel::ReforcoDeCanto,
            Papel::Outro(String::new()) => Papel::Outro(_),
        ]
        .into_iter()
        // A porta de correr entrou na v8, a régua na v10 e o reforço de canto na v11; o exemplo v5
        // é histórico e não as tem.
        .filter(|p| *p != Papel::PortaCorrer && *p != Papel::Regua && *p != Papel::ReforcoDeCanto)
        .collect(),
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
            TipoFerragem::Trilho => TipoFerragem::Trilho,
            TipoFerragem::Roldana => TipoFerragem::Roldana,
            TipoFerragem::DobradicaDeLigacao => TipoFerragem::DobradicaDeLigacao,
            TipoFerragem::FerragemDeCanto => TipoFerragem::FerragemDeCanto,
            TipoFerragem::TuboCabideiro => TipoFerragem::TuboCabideiro,
            TipoFerragem::SuporteCabideiro => TipoFerragem::SuporteCabideiro,
        ]
        .into_iter()
        // O trilho e as roldanas entraram na v8, as ferragens de canto na v12 e o cabideiro na
        // v13; o exemplo v5 é histórico e não os tem.
        .filter(|t| {
            !matches!(
                t,
                TipoFerragem::Trilho
                    | TipoFerragem::Roldana
                    | TipoFerragem::DobradicaDeLigacao
                    | TipoFerragem::FerragemDeCanto
                    | TipoFerragem::TuboCabideiro
                    | TipoFerragem::SuporteCabideiro
            )
        })
        .collect(),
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
            RegraFuracao::trilho() => RegraFuracao::Trilho(_),
            RegraFuracao::tubo_cabideiro() => RegraFuracao::TuboCabideiro(_),
            RegraFuracao::suporte_cabideiro() => RegraFuracao::SuporteCabideiro(_),
            RegraFuracao::sem_usinagem() => RegraFuracao::SemUsinagem,
            RegraFuracao::dobradica_de_ligacao() => RegraFuracao::DobradicaDeLigacao(_),
            RegraFuracao::carrossel() => RegraFuracao::FerragemDeCanto(_),
        ]
        .into_iter()
        // O trilho e a regra sem usinagem entraram na v8, as regras de canto na v12 e as de
        // cabideiro na v13; o exemplo v5 é histórico.
        .filter(|r| {
            !matches!(
                r,
                RegraFuracao::Trilho(_)
                    | RegraFuracao::SemUsinagem
                    | RegraFuracao::DobradicaDeLigacao(_)
                    | RegraFuracao::FerragemDeCanto(_)
                    | RegraFuracao::TuboCabideiro(_)
                    | RegraFuracao::SuporteCabideiro(_)
            )
        })
        .collect(),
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
            DonoDesenho::Vista { vista: id(2) } => DonoDesenho::Vista { .. },
            DonoDesenho::Prancha { prancha: id(3) } => DonoDesenho::Prancha { .. },
        ],
    );
    // As vistas nomeadas e as pranchas (etapa 6A do CAD 2D, versão 4 do formato). Os enums só de
    // etiqueta (`DirecaoCardeal`, `SerieDePapel`...) têm a ida e volta de toda variante em
    // `toda_variante_dos_tipos_novos_faz_ida_e_volta`.
    let tipos_vista_v5: Vec<TipoDaVista> = variantes![TipoDaVista:
        TipoDaVista::Planta { escopo: EscopoDaVista::Nivel { nivel: None } }
            => TipoDaVista::Planta { .. },
        TipoDaVista::Elevacao { parede: id(1), olhando_para: DirecaoCardeal::Sul }
            => TipoDaVista::Elevacao { .. },
        TipoDaVista::Corte {
            escopo: EscopoDaVista::Nivel { nivel: None },
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(1.0, 0.0),
            olhar: LadoDoOlhar::ParaEsquerda,
        } => TipoDaVista::Corte { .. },
        TipoDaVista::Detalhe { movel: id(1) } => TipoDaVista::Detalhe { .. },
        TipoDaVista::Fachada { olhando_para: DirecaoCardeal::Norte } => TipoDaVista::Fachada { .. },
        TipoDaVista::Cobertura => TipoDaVista::Cobertura,
        TipoDaVista::Situacao => TipoDaVista::Situacao,
        TipoDaVista::PlantaDeForro { escopo: EscopoDaVista::Nivel { nivel: None } }
            => TipoDaVista::PlantaDeForro { .. },
        TipoDaVista::PaginacaoDePiso {
            escopo: EscopoDaVista::Nivel { nivel: None },
            largura_mm: 600.0,
            altura_mm: 600.0,
        } => TipoDaVista::PaginacaoDePiso { .. },
        // Formato 22: fica de fora deste exemplo v5 (ver o filtro abaixo), como `Predio`.
        TipoDaVista::PlantaDoCaderno {
            escopo: EscopoDaVista::Nivel { nivel: None },
            conteudo: ConteudoDaPlanta::SemMoveis,
        } => TipoDaVista::PlantaDoCaderno { .. },
        // Formato 26: fica de fora deste exemplo v5 (ver o filtro abaixo), como as vistas novas.
        TipoDaVista::DetalheDeMarcenaria {
            movel: id(1),
            conteudo: ConteudoDaMarcenaria::Externa,
        } => TipoDaVista::DetalheDeMarcenaria { .. },
    ]
    .into_iter()
    .filter(|v| {
        !matches!(
            v,
            TipoDaVista::Fachada { .. }
                | TipoDaVista::Cobertura
                | TipoDaVista::Situacao
                | TipoDaVista::PlantaDeForro { .. }
                | TipoDaVista::PaginacaoDePiso { .. }
                | TipoDaVista::PlantaDoCaderno { .. }
                | TipoDaVista::DetalheDeMarcenaria { .. }
        )
    })
    .collect();
    conferir(&a, &mut falta, &["vistas.tipo"], tipos_vista_v5);
    // `Predio` (formato 22) tem teste próprio em `modelo/tests/vista_predio.rs`: fica de fora deste
    // exemplo v5, como as vistas novas de `tipos_vista_v5`.
    conferir(
        &a,
        &mut falta,
        &["tipo.escopo"],
        variantes![EscopoDaVista:
            EscopoDaVista::Ambiente { ambiente: id(1) } => EscopoDaVista::Ambiente { .. },
            EscopoDaVista::Nivel { nivel: None } => EscopoDaVista::Nivel { .. },
            EscopoDaVista::Predio => EscopoDaVista::Predio,
        ]
        .into_iter()
        .filter(|e| !matches!(e, EscopoDaVista::Predio))
        .collect(),
    );
    conferir(
        &a,
        &mut falta,
        &["pranchas.formato"],
        variantes![FormatoDaPrancha:
            FormatoDaPrancha::A3_PAISAGEM => FormatoDaPrancha::Normalizado { .. },
            FormatoDaPrancha::Personalizado { largura: 1.0, altura: 1.0 }
                => FormatoDaPrancha::Personalizado { .. },
        ],
    );
    conferir(
        &a,
        &mut falta,
        &["carimbo.modelo"],
        variantes![ModeloDoCarimbo:
            ModeloDoCarimbo::AxiordosPadrao => ModeloDoCarimbo::AxiordosPadrao,
            ModeloDoCarimbo::Bloco { nome: "X".into() } => ModeloDoCarimbo::Bloco { .. },
        ],
    );
    // A chamada (LEADER, `Forma2D::Chamada`) entrou depois do exemplo, como variante nova que não
    // muda nada do que já estava gravado (o exemplo não é regravado): fica de fora desta conferência
    // e tem o teste `chamada_e_variante_acrescentada_sem_mudar_o_exemplo_v5`. A lista abaixo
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

    // Os registros de exemplo: uma alteração de cada tabela e dos dados gerais (o das vistas e
    // pranchas, da etapa 6A, é quem tem as duas tabelas da versão 4).
    let mut r = BTreeSet::new();
    for nome in ["registro-v5.json", "registro-v5-vistas-e-pranchas.json"] {
        let registro: serde_json::Value = serde_json::from_str(&ler(nome)).unwrap();
        r.extend(assinaturas(&registro));
    }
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
            NomeTabela::Pilares => NomeTabela::Pilares,
            NomeTabela::Vigas => NomeTabela::Vigas,
            NomeTabela::Lajes => NomeTabela::Lajes,
            NomeTabela::Coberturas => NomeTabela::Coberturas,
            NomeTabela::Escadas => NomeTabela::Escadas,
            NomeTabela::Pontos => NomeTabela::Pontos,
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
            NomeTabela::Vistas => NomeTabela::Vistas,
            NomeTabela::Pranchas => NomeTabela::Pranchas,
            NomeTabela::ModelosLivres => NomeTabela::ModelosLivres,
            NomeTabela::Eletrodutos => NomeTabela::Eletrodutos,
            NomeTabela::Remessas => NomeTabela::Remessas,
            NomeTabela::ItensDaPonte => NomeTabela::ItensDaPonte,
            NomeTabela::JustificativasDaPonte => NomeTabela::JustificativasDaPonte,
            NomeTabela::AprovacoesDaPonte => NomeTabela::AprovacoesDaPonte,
        ]
        .into_iter()
        // Tabelas introduzidas após a v5 não constam nos registros de exemplo v5.
        .filter(|t| {
            !matches!(
                t,
                NomeTabela::Pilares
                    | NomeTabela::Vigas
                    | NomeTabela::Lajes
                    | NomeTabela::Coberturas
                    | NomeTabela::Escadas
                    | NomeTabela::Pontos
                    | NomeTabela::ModelosLivres
                    | NomeTabela::Eletrodutos
                    | NomeTabela::Remessas
                    | NomeTabela::ItensDaPonte
                    | NomeTabela::JustificativasDaPonte
                    | NomeTabela::AprovacoesDaPonte
            )
        })
        .map(|t| serde_json::json!({ "tabela": t }))
        .collect(),
    );

    assert!(
        falta.is_empty(),
        "variantes que faltam no exemplo v5:\n{}",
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
fn gravar_exemplo_v5_por_diferenca() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let destino = caminho("registro-v5-desenho-por-diferenca.json");
    assert!(!destino.exists(), "o exemplo já existe: não se regrava");
    let mut texto = serde_json::to_string_pretty(&registro_completo_com_diferenca()).unwrap();
    texto.push('\n');
    std::fs::write(destino, texto).unwrap();
}

#[test]
fn exemplo_v5_faz_ida_e_volta_sem_perda() {
    let p = exemplo_v5();
    p.validar().unwrap();
    let texto = serde_json::to_string_pretty(&p).unwrap();
    let de_novo: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(de_novo, p);
    assert_eq!(serde_json::to_string_pretty(&de_novo).unwrap(), texto);
}

#[test]
fn exemplo_v5_mostra_so_o_que_existe_no_json() {
    let v = serde_json::to_value(exemplo_v5()).unwrap();
    // Escala é número; tipo é objeto com etiqueta; referências são UUIDs em texto.
    let vista = &v["vistas"][format!("{}", id::<DefinicaoDeVista>(VISTA_ELEVACAO))];
    assert_eq!(vista["escala"], 25);
    assert_eq!(vista["tipo"]["tipo"], "elevacao");
    assert_eq!(vista["tipo"]["olhando_para"], "sul");
    let corte = &v["vistas"][format!("{}", id::<DefinicaoDeVista>(VISTA_CORTE))];
    assert_eq!(corte["tipo"]["escopo"]["tipo"], "ambiente");
    assert_eq!(corte["tipo"]["olhar"], "para_esquerda");
    let prancha = &v["pranchas"][format!("{}", id::<Prancha>(PRANCHA_A3))];
    assert_eq!(prancha["numero"], 1);
    assert_eq!(prancha["formato"]["tipo"], "normalizado");
    assert_eq!(prancha["formato"]["serie"], "a3");
    assert_eq!(prancha["formato"]["orientacao"], "paisagem");
    assert_eq!(prancha["margens"]["esquerda"], 25.0);
    assert_eq!(prancha["carimbo"]["modelo"]["tipo"], "axiordos_padrao");
    assert_eq!(prancha["tabela_de_penas"], "padrao-axiordos");
    // Donos de desenho.
    let d = &v["desenhos"][format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA))];
    assert_eq!(d["dono"]["tipo"], "prancha");
    let d = &v["desenhos"][format!("{}", id::<Desenho2D>(DESENHO_DA_VISTA))];
    assert_eq!(d["dono"]["tipo"], "vista");
    // Os dados gerais.
    assert_eq!(v["meta"]["endereco"], "Rua das Flores, 100, ap. 101");
}

/// O que as vistas e as pranchas (da versão 4) acrescentam não aparece no JSON de quem não usa: um projeto sem vistas e
/// pranchas grava as duas tabelas vazias e nenhum dos campos novos opcionais.
#[test]
fn campos_novos_so_aparecem_quando_usados() {
    let v = serde_json::to_value(exemplo_completo()).unwrap();
    assert_eq!(v["vistas"], serde_json::json!({}));
    assert_eq!(v["pranchas"], serde_json::json!({}));
    assert!(v["meta"].get("endereco").is_none());
    assert!(v["meta"].get("responsavel").is_none());
    let texto = serde_json::to_string(&v).unwrap();
    // Nenhuma janela do exemplo completo ganha `vista` ou `travada` (a camada tem um `travada` dela).
    assert!(!texto.contains("\"vista\""));
    let mut janelas = 0;
    for (_, d) in exemplo_completo().desenhos().iter() {
        for f in &d.documento.folhas {
            for e in &f.entidades {
                if let Forma2D::Janela(j) = &e.forma {
                    janelas += 1;
                    let json = serde_json::to_value(j).unwrap();
                    assert!(json.get("vista").is_none() && json.get("travada").is_none());
                }
            }
        }
    }
    assert!(janelas > 0, "o exemplo precisa ter janela para provar isto");

    let j = serde_json::to_value(Janela::default()).unwrap();
    assert!(j.get("vista").is_none());
    assert!(j.get("travada").is_none());
    let com = Janela {
        vista: Some(id(1)),
        travada: true,
        ..Janela::default()
    };
    let j = serde_json::to_value(&com).unwrap();
    assert!(j["vista"].is_string());
    assert_eq!(j["travada"], true);
    assert_eq!(serde_json::from_value::<Janela>(j).unwrap(), com);
}

#[test]
fn registro_v5_abre_aplica_e_desfaz() {
    let texto = ler("registro-v5-vistas-e-pranchas.json");
    let lido = registro_de_json_v5(&texto);
    assert_eq!(lido, registro_v5());
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let do_arquivo = registro_v5_para_v16(do_arquivo);
    assert_eq!(serde_json::to_value(registro_v5()).unwrap(), do_arquivo);

    let mut p = exemplo_completo();
    p.aplicar(&lido).unwrap();
    assert_eq!(p, exemplo_v5());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_completo());
}

#[test]
fn registro_v5_de_edicao_abre_aplica_e_desfaz() {
    let texto = ler("registro-v5-edicao.json");
    let lido = registro_de_json_v5(&texto);
    assert_eq!(lido, registro_v5_edicao());
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let do_arquivo = registro_v5_para_v16(do_arquivo);
    assert_eq!(
        serde_json::to_value(registro_v5_edicao()).unwrap(),
        do_arquivo
    );
    // A janela mexida está por diferença, não como o desenho inteiro.
    assert!(texto.contains("\"tabela\": \"diferenca_desenho\""));

    let mut p = exemplo_v5();
    p.aplicar(&lido).unwrap();
    assert_ne!(p, exemplo_v5());
    assert!(p.obter(id::<DefinicaoDeVista>(VISTA_CORTE)).is_none());
    assert!(p.obter(id::<Prancha>(PRANCHA_PERSONALIZADA)).is_none());
    // A janela que mostrava a elevação apagada continua apontando para ela.
    let desenho = p.obter(id::<Desenho2D>(DESENHO_DA_PRANCHA)).unwrap();
    let apontam = desenho.documento.folhas[0]
        .entidades
        .iter()
        .filter(|e| matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(id(VISTA_ELEVACAO))))
        .count();
    assert_eq!(apontam, 2);
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_v5());
}

/// Toda variante dos tipos novos vai e volta pelo JSON; o `match` não compila se faltar uma
/// variante (acrescentar variante obriga a acrescentá-la aqui).
#[test]
fn toda_variante_dos_tipos_novos_faz_ida_e_volta() {
    fn volta<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
        v: T,
    ) -> serde_json::Value {
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(
            serde_json::from_value::<T>(json.clone()).unwrap(),
            v,
            "{json}"
        );
        json
    }
    for d in [
        DirecaoCardeal::Norte,
        DirecaoCardeal::Sul,
        DirecaoCardeal::Leste,
        DirecaoCardeal::Oeste,
    ] {
        let esperado = match d {
            DirecaoCardeal::Norte => "norte",
            DirecaoCardeal::Sul => "sul",
            DirecaoCardeal::Leste => "leste",
            DirecaoCardeal::Oeste => "oeste",
        };
        assert_eq!(volta(d), esperado);
    }
    for l in [LadoDoOlhar::ParaEsquerda, LadoDoOlhar::ParaDireita] {
        let esperado = match l {
            LadoDoOlhar::ParaEsquerda => "para_esquerda",
            LadoDoOlhar::ParaDireita => "para_direita",
        };
        assert_eq!(volta(l), esperado);
    }
    for s in SerieDePapel::TODAS {
        let esperado = match s {
            SerieDePapel::A0 => "a0",
            SerieDePapel::A1 => "a1",
            SerieDePapel::A2 => "a2",
            SerieDePapel::A3 => "a3",
            SerieDePapel::A4 => "a4",
        };
        assert_eq!(volta(s), esperado);
    }
    for o in [Orientacao::Paisagem, Orientacao::Retrato] {
        let esperado = match o {
            Orientacao::Paisagem => "paisagem",
            Orientacao::Retrato => "retrato",
        };
        assert_eq!(volta(o), esperado);
    }
    for e in [
        EscopoDaVista::Ambiente { ambiente: id(1) },
        EscopoDaVista::Nivel { nivel: None },
        EscopoDaVista::Nivel { nivel: Some(id(2)) },
        EscopoDaVista::Predio,
    ] {
        let json = volta(e);
        let esperado = match e {
            EscopoDaVista::Ambiente { .. } => "ambiente",
            EscopoDaVista::Nivel { .. } => "nivel",
            EscopoDaVista::Predio => "predio",
        };
        assert_eq!(json["tipo"], esperado);
    }
    let ponto = PontoPlanta::novo(1.5, -2.5);
    for t in [
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
        TipoDaVista::Elevacao {
            parede: id(1),
            olhando_para: DirecaoCardeal::Leste,
        },
        TipoDaVista::Corte {
            escopo: EscopoDaVista::Nivel { nivel: Some(id(3)) },
            de: ponto,
            ate: PontoPlanta::novo(100.0, 0.0),
            olhar: LadoDoOlhar::ParaDireita,
        },
        TipoDaVista::Detalhe { movel: id(4) },
        TipoDaVista::Fachada {
            olhando_para: DirecaoCardeal::Leste,
        },
        TipoDaVista::Cobertura,
        TipoDaVista::Situacao,
        TipoDaVista::PlantaDeForro {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
        TipoDaVista::PaginacaoDePiso {
            escopo: EscopoDaVista::Nivel { nivel: None },
            largura_mm: 600.0,
            altura_mm: 600.0,
        },
        // Formato 22 (ainda não lançado): a planta do caderno não está no exemplo v5, mas o tipo
        // de cada uma das suas etiquetas sai igual.
        TipoDaVista::PlantaDoCaderno {
            escopo: EscopoDaVista::Nivel { nivel: None },
            conteudo: ConteudoDaPlanta::Pontos,
        },
        // Formato 26 (ainda não lançado): a vista de marcenaria também sai com a etiqueta do tipo.
        TipoDaVista::DetalheDeMarcenaria {
            movel: id(4),
            conteudo: ConteudoDaMarcenaria::Corte {
                trecho: 0,
                posicao: None,
            },
        },
    ] {
        let json = volta(t);
        let esperado = match t {
            TipoDaVista::Planta { .. } => "planta",
            TipoDaVista::Elevacao { .. } => "elevacao",
            TipoDaVista::Corte { .. } => "corte",
            TipoDaVista::Detalhe { .. } => "detalhe",
            TipoDaVista::Fachada { .. } => "fachada",
            TipoDaVista::Cobertura => "cobertura",
            TipoDaVista::Situacao => "situacao",
            TipoDaVista::PlantaDeForro { .. } => "planta_de_forro",
            TipoDaVista::PaginacaoDePiso { .. } => "paginacao_de_piso",
            TipoDaVista::PlantaDoCaderno { .. } => "planta_do_caderno",
            TipoDaVista::DetalheDeMarcenaria { .. } => "detalhe_de_marcenaria",
        };
        assert_eq!(json["tipo"], esperado);
    }
    for f in [
        FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A0,
            orientacao: Orientacao::Retrato,
        },
        FormatoDaPrancha::Personalizado {
            largura: 123.5,
            altura: 4999.0,
        },
    ] {
        let json = volta(f);
        let esperado = match f {
            FormatoDaPrancha::Normalizado { .. } => "normalizado",
            FormatoDaPrancha::Personalizado { .. } => "personalizado",
        };
        assert_eq!(json["tipo"], esperado);
    }
    for m in [
        ModeloDoCarimbo::AxiordosPadrao,
        ModeloDoCarimbo::Bloco { nome: "X".into() },
    ] {
        let json = volta(m.clone());
        let esperado = match m {
            ModeloDoCarimbo::AxiordosPadrao => "axiordos_padrao",
            ModeloDoCarimbo::Bloco { .. } => "bloco",
        };
        assert_eq!(json["tipo"], esperado);
    }
    for d in [
        DonoDesenho::Projeto,
        DonoDesenho::Ambiente { ambiente: id(1) },
        DonoDesenho::Vista { vista: id(2) },
        DonoDesenho::Prancha { prancha: id(3) },
    ] {
        let json = volta(d);
        let esperado = match d {
            DonoDesenho::Projeto => "projeto",
            DonoDesenho::Ambiente { .. } => "ambiente",
            DonoDesenho::Vista { .. } => "vista",
            DonoDesenho::Prancha { .. } => "prancha",
        };
        assert_eq!(json["tipo"], esperado);
    }
}

/// Grava os exemplos da versão 5 que ainda não existem (nunca regrava um que existe).
#[test]
#[ignore = "grava os exemplos v5 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v5() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let gravar = |nome: &str, texto: String| {
        let destino = caminho(nome);
        assert!(!destino.exists(), "{nome} já existe: não se regrava");
        std::fs::write(destino, texto + "\n").unwrap();
    };
    gravar(
        "projeto-v5.json",
        serde_json::to_string_pretty(&exemplo_v5()).unwrap(),
    );
    gravar(
        "registro-v5.json",
        serde_json::to_string_pretty(&registro_completo()).unwrap(),
    );
    gravar(
        "registro-v5-vistas-e-pranchas.json",
        serde_json::to_string_pretty(&registro_v5()).unwrap(),
    );
    gravar(
        "registro-v5-edicao.json",
        serde_json::to_string_pretty(&registro_v5_edicao()).unwrap(),
    );
}
