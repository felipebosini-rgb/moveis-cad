//! Correções da revisão Opus do PR 144 (tela do caderno de arquitetura). Cada achado (R1 a R15) tem
//! aqui o seu teste, que falhava antes da correção. As sondas da revisão viraram testes.

#[path = "comum/casa_d7.rs"]
mod casa_d7;
mod comum_prancha;

use cad2d::caderno::{
    self as caderno, DadosDoCarimboDoCaderno, OpcoesDoCaderno, aplicar, carregar_opcoes,
    exportar_pdf_caderno, gerar, gerar_com_dados, salvar_opcoes,
};
use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::{CacheDeVistas, OpcoesDaPrancha, montar_prancha};
use cad2d::saida::pdf::OpcoesDoPdf;
use comum_prancha::{criar_prancha, textos, versao};
use modelo::{
    Agua, Bloco, Cobertura, DefinicaoAtributo, Desenho2D, Entidade2D, Fase, Forma2D, Id, Linha,
    ModeloDoCarimbo, Nivel, PontoPlanta, Prancha, Projeto, Propriedades, Texto, Vetor3D,
};

/// Largura e altura do bloco de arquitetura (AX-CARIMBO-ARQ), em mm de papel.
const LARGURA: f64 = 175.0;
const ALTURA: f64 = 90.0;

/// Área de sobreposição de dois retângulos `[x0, y0, x1, y1]`.
fn sobrepoe(a: [f64; 4], b: [f64; 4]) -> f64 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    w * h
}

/// R1 (BLOQUEANTE): nenhuma janela de vista nem desenho da vista entra no carimbo de arquitetura
/// (175 x 90 mm, no canto inferior direito da área útil), em nenhuma prancha da casa-teste.
#[test]
fn r1_janelas_e_desenho_ficam_fora_do_carimbo_de_arquitetura() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let p = &casa.projeto;
    let mut pranchas_com_bloco = 0;
    for id in &res.pranchas_criadas {
        let pr = p.obter(*id).unwrap();
        if !matches!(pr.carimbo.modelo, ModeloDoCarimbo::Bloco { .. }) {
            continue;
        }
        pranchas_com_bloco += 1;
        let [_, y0, x1, _] = pr.area_util();
        let carimbo = [x1 - LARGURA, y0, x1, y0 + ALTURA];
        let (_, des) = p.vista().desenho_da_prancha(*id).unwrap();
        let mut area_janelas = 0.0;
        for e in &des.documento.folhas[0].entidades {
            if let Forma2D::Janela(j) = &e.forma {
                let jr = [
                    j.centro.x - j.largura / 2.0,
                    j.centro.y - j.altura / 2.0,
                    j.centro.x + j.largura / 2.0,
                    j.centro.y + j.altura / 2.0,
                ];
                area_janelas += sobrepoe(jr, carimbo);
            }
        }
        assert!(
            area_janelas < 1.0,
            "prancha «{}»: {area_janelas:.0} mm² de janela de vista sobre o carimbo de arquitetura",
            pr.nome
        );
        // O desenho visível da vista (dentro do recorte da janela) não pode pôr ponto no carimbo.
        let montada = montar_prancha(
            p,
            *id,
            versao(1),
            &mut CacheDeVistas::novo(),
            &OpcoesDaPrancha::default(),
        )
        .unwrap();
        let mut pontos_dentro = Vec::new();
        for q in &montada.exibicao.primitivas {
            let Some(rc) = &q.recorte else { continue };
            for (x, y) in comum_prancha::pontos(q) {
                let no_recorte = x >= rc.min.x && x <= rc.max.x && y >= rc.min.y && y <= rc.max.y;
                let no_bloco = x > carimbo[0] + 0.5
                    && x < carimbo[2]
                    && y > carimbo[1]
                    && y < carimbo[3] - 0.5;
                if no_recorte && no_bloco {
                    let desc = match &q.forma {
                        FormaPrimitiva::Texto(t) => format!("texto «{}»", t.texto),
                        _ => "geometria".into(),
                    };
                    pontos_dentro.push(format!("({x:.1},{y:.1}) camada {} {desc}", q.camada));
                }
            }
        }
        assert!(
            pontos_dentro.is_empty(),
            "prancha «{}»: desenho dentro do carimbo: {:?}",
            pr.nome,
            &pontos_dentro[..pontos_dentro.len().min(5)]
        );
    }
    assert!(
        pranchas_com_bloco > 0,
        "a casa-teste deveria ter pranchas com o bloco de arquitetura"
    );
}

/// Um projeto com uma pendência (cobertura sem caimento): o caderno gera o selo CONFERIR.
fn projeto_com_pendencia() -> Projeto {
    let mut projeto = Projeto::novo("R2");
    projeto
        .transacao("nível e cobertura sem caimento", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(Cobertura {
                nivel,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(4000.0, 0.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                aguas: vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: None,
                }],
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .unwrap();
    projeto
}

/// Os fluxos do PDF descompactados (o texto das pranchas fica neles, em fontes simples).
fn conteudo_descompactado(pdf: &[u8]) -> Vec<u8> {
    let mut saida = Vec::new();
    let mut i = 0;
    while let Some(pos) = pdf[i..].windows(7).position(|w| w == b"stream\n") {
        let inicio = i + pos + 7;
        let Some(fim_rel) = pdf[inicio..].windows(9).position(|w| w == b"endstream") else {
            break;
        };
        let fim = inicio + fim_rel;
        if let Ok(bytes) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[inicio..fim]) {
            saida.extend_from_slice(&bytes);
            saida.push(b'\n');
        }
        i = fim + 9;
    }
    saida
}

/// R2 (BLOQUEANTE): com pendência, o selo CONFERIR sai na tela e no PDF rascunho em qualquer fase. Antes,
/// só a fase padrão "Projeto Executivo" tinha o selo: o bloco de arquitetura não tinha o campo OBSERVACOES,
/// que é onde o selo vai nas outras fases.
#[test]
fn r2_selo_conferir_em_toda_fase_com_pendencia() {
    let mut resultados = Vec::new();
    for fase in [
        "Projeto Executivo",
        "Projeto executivo",
        "Anteprojeto",
        "Estudo preliminar",
    ] {
        let mut projeto = projeto_com_pendencia();
        let opcoes = OpcoesDoCaderno {
            fase: fase.to_owned(),
            ..OpcoesDoCaderno::default()
        };
        let plano = gerar(&projeto, &opcoes);
        assert!(plano.tem_carimbo_conferir, "há pendência");
        let res = aplicar(&mut projeto, &plano).expect("aplicar");
        let id = res.pranchas_criadas[0];
        // A tela mostra a prancha como o editor a monta: numa cópia com o selo da exportação.
        let com_selo = cad2d::caderno::projeto_com_selo_da_exportacao(&projeto, &[id])
            .expect("cópia com o selo");
        let tela = montar_prancha(
            &com_selo,
            id,
            versao(1),
            &mut CacheDeVistas::novo(),
            &OpcoesDaPrancha::default(),
        )
        .unwrap();
        let na_tela = textos(&tela.exibicao)
            .iter()
            .any(|t| t.contains("CONFERIR"));
        let pdf = exportar_pdf_caderno(
            &projeto,
            &[id],
            &OpcoesDaPrancha::default(),
            &OpcoesDoPdf::default(),
            true,
        )
        .expect("pdf rascunho");
        let no_pdf = conteudo_descompactado(&pdf.bytes)
            .windows(8)
            .any(|w| w == b"CONFERIR");
        resultados.push((fase, na_tela, no_pdf));
    }
    assert!(
        resultados.iter().all(|(_, tela, pdf)| *tela && *pdf),
        "selo CONFERIR (tela, PDF rascunho) por fase: {resultados:?}"
    );
}

/// Um bloco com linhas (a divisão de 60 mm, o quadro de 100 x 30) e dois atributos: FOLHA alinhada à
/// direita junto da borda e PROJETO centrado numa célula de 60 mm (o jeito comum de pôr o número da folha).
fn bloco_de_empresa_alinhado() -> Bloco {
    let linha = |a: (f64, f64), b: (f64, f64)| Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(a.0, a.1, 0.0),
            fim: Vetor3D::novo(b.0, b.1, 0.0),
        }),
    };
    let attdef = |etiqueta: &str, p: (f64, f64), alinhamento_h: i32| Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: Texto {
                posicao: Vetor3D::novo(p.0, p.1, 0.0),
                ponto_alinhamento: Vetor3D::novo(p.0, p.1, 0.0),
                altura: 3.0,
                alinhamento_h,
                valor: String::new(),
                ..Texto::default()
            },
            etiqueta: etiqueta.to_owned(),
            opcoes: 0,
            pergunta: String::new(),
        }),
    };
    let mut b = Bloco::novo("CARIMBO_ALINHADO");
    b.entidades = vec![
        linha((0.0, 0.0), (100.0, 0.0)),
        linha((100.0, 0.0), (100.0, 30.0)),
        linha((100.0, 30.0), (0.0, 30.0)),
        linha((0.0, 30.0), (0.0, 0.0)),
        linha((60.0, 0.0), (60.0, 30.0)),
        attdef("FOLHA", (99.0, 5.0), 2),
        attdef("PROJETO", (30.0, 20.0), 1),
    ];
    b
}

/// R3 (IMPORTANTE): o carimbo da EMPRESA não corta nem encolhe os valores (sai como antes do PR 9b): FOLHA
/// alinhada à direita continua na prancha e PROJETO centrado sai inteiro. Antes, a largura era medida até a
/// próxima divisão à direita, sem olhar o alinhamento: a FOLHA sumia e o PROJETO saía "Residência Tavares Exe...".
#[test]
fn r3_carimbo_da_empresa_sai_inteiro_com_alinhamento() {
    let mut p = Projeto::novo("Residência Tavares Exemplo Longo");
    let (pr, d) = criar_prancha(&mut p, "Planta", 1);
    p.transacao("bloco", |tx| {
        tx.alterar(d, |x: &mut Desenho2D| {
            x.documento.blocos.push(bloco_de_empresa_alinhado())
        })?;
        tx.alterar(pr, |x: &mut Prancha| {
            x.carimbo.modelo = ModeloDoCarimbo::Bloco {
                nome: "CARIMBO_ALINHADO".to_owned(),
            };
        })
    })
    .unwrap();
    let r = montar_prancha(
        &p,
        pr,
        versao(1),
        &mut CacheDeVistas::novo(),
        &OpcoesDaPrancha {
            hoje: "2026-12-16".into(),
            ..OpcoesDaPrancha::default()
        },
    )
    .unwrap();
    let t = textos(&r.exibicao);
    assert!(
        t.iter().any(|s| s == "1 de 1"),
        "FOLHA alinhada à direita sumiu do carimbo da empresa: {t:?}"
    );
    assert!(
        t.iter().any(|s| s == "Residência Tavares Exemplo Longo"),
        "PROJETO do carimbo da empresa saiu cortado: {t:?}"
    );
}

/// R3 (S8, parte de arquitetura): com valores típicos, o escritório e o cliente cabem reduzindo o texto (até
/// 1,8 mm), sem `...`. O endereço longo e o contato não cabem nem a 1,8 mm: são o R10 (redistribuição).
#[test]
fn r3_endereco_e_escritorio_cabem_reduzindo_o_texto() {
    let mut casa = casa_d7::montar_casa_d7();
    let endereco = "Rua Professor Doutor Antônio de Almeida Prado, 1234, apto 56 - Jardim Paulistano, São Paulo/SP";
    casa.projeto
        .transacao("meta", |tx| {
            tx.alterar_meta(|m| {
                m.cliente = Some("Maria Aparecida dos Santos Oliveira".into());
                m.endereco = Some(endereco.into());
            });
            Ok(())
        })
        .unwrap();
    let escritorio = "Atelier Exemplo Arquitetura e Interiores";
    let dados = DadosDoCarimboDoCaderno {
        escritorio: escritorio.into(),
        arquiteto: "Ana Carolina de Souza Ferreira".into(),
        registro: "CAU A123456-7".into(),
        telefone: "(11) 98765-4321".into(),
        email: "contato@atelierexemplo.com.br".into(),
        site: "www.atelierexemplo.com.br".into(),
        carimbo_da_empresa: None,
    };
    let plano = gerar_com_dados(&casa.projeto, &OpcoesDoCaderno::default(), &dados);
    let res = aplicar(&mut casa.projeto, &plano).unwrap();
    let id = res.pranchas_criadas[1];
    let ex = montar_prancha(
        &casa.projeto,
        id,
        versao(1),
        &mut CacheDeVistas::novo(),
        &OpcoesDaPrancha::default(),
    )
    .unwrap();
    let t = textos(&ex.exibicao);
    assert!(
        t.iter().any(|s| s == "Maria Aparecida dos Santos Oliveira"),
        "cliente cortado: {t:?}"
    );
    assert!(
        t.iter().any(|s| s == escritorio),
        "escritório cortado: {t:?}"
    );
}

/// R10 (S8): o contato (75 caracteres) e o endereço da obra (94) saem inteiros no carimbo de arquitetura,
/// sem `...`: cabem na célula a 1,8 mm, que é o mínimo antes do corte.
#[test]
fn r10_contato_e_endereco_longos_saem_inteiros() {
    let mut casa = casa_d7::montar_casa_d7();
    let endereco = "Rua Professor Doutor Antônio de Almeida Prado, 1234, apto 56 - Jardim Paulistano, São Paulo/SP";
    let contato = "(11) 98765-4321 · contato@atelierexemplo.com.br · www.atelierexemplo.com.br";
    casa.projeto
        .transacao("meta", |tx| {
            tx.alterar_meta(|m| {
                m.endereco = Some(endereco.into());
            });
            Ok(())
        })
        .unwrap();
    let dados = DadosDoCarimboDoCaderno {
        escritorio: "Atelier Exemplo Arquitetura e Interiores".into(),
        arquiteto: "Ana Carolina de Souza Ferreira".into(),
        registro: "CAU A123456-7".into(),
        telefone: "(11) 98765-4321".into(),
        email: "contato@atelierexemplo.com.br".into(),
        site: "www.atelierexemplo.com.br".into(),
        carimbo_da_empresa: None,
    };
    let plano = gerar_com_dados(&casa.projeto, &OpcoesDoCaderno::default(), &dados);
    let res = aplicar(&mut casa.projeto, &plano).unwrap();
    let id = res.pranchas_criadas[1];
    let ex = montar_prancha(
        &casa.projeto,
        id,
        versao(1),
        &mut CacheDeVistas::novo(),
        &OpcoesDaPrancha::default(),
    )
    .unwrap();
    let t = textos(&ex.exibicao);
    assert!(t.iter().any(|s| s == endereco), "endereço cortado: {t:?}");
    assert!(t.iter().any(|s| s == contato), "contato cortado: {t:?}");
}

/// Os dados do escritório de teste (os do carimbo, sem nada que a área mexa).
fn dados_de_teste() -> DadosDoCarimboDoCaderno {
    DadosDoCarimboDoCaderno {
        escritorio: "Atelier Exemplo".into(),
        arquiteto: "Ana".into(),
        registro: "CAU A1".into(),
        telefone: String::new(),
        email: String::new(),
        site: String::new(),
        carimbo_da_empresa: None,
    }
}

/// O valor de AREA_CONSTRUIDA no carimbo da primeira prancha do caderno, e os avisos do plano.
fn area_construida_do_caderno(projeto: &mut Projeto) -> (String, Vec<String>) {
    let plano = gerar_com_dados(projeto, &OpcoesDoCaderno::default(), &dados_de_teste());
    let avisos = plano.avisos.iter().map(|a| a.to_string()).collect();
    let res = aplicar(projeto, &plano).unwrap();
    let valor = projeto
        .obter(res.pranchas_criadas[0])
        .and_then(|p| p.carimbo.campos.get("AREA_CONSTRUIDA").cloned())
        .unwrap_or_default();
    (valor, avisos)
}

/// R6: a área construída é a projeção das paredes por nível. A casa D7 tem dois pavimentos, cada um
/// com as paredes externas de 150 mm centradas em 8000 x 6000: o contorno externo é 8150 x 6150 mm,
/// ou 50,1225 m². Conta: 2 x 50,1225 = 100,245 m², que sai 100,25 (e não 96,00, a soma dos cômodos).
#[test]
fn r6_area_construida_e_a_projecao_das_paredes_por_nivel() {
    let mut casa = casa_d7::montar_casa_d7();
    let (valor, avisos) = area_construida_do_caderno(&mut casa.projeto);
    assert_eq!(valor, "100,25 m²");
    assert!(
        avisos.iter().all(|a| !a.contains("não tem parede")),
        "{avisos:?}"
    );
}

/// R6: um nível sem paredes soma os cômodos dele, com aviso. Sem as paredes do Superior, a área é a
/// projeção do Térreo (50,1225 m²) mais os 48,00 m² dos cômodos do Superior (24 m² do dormitório 1,
/// 15,20 m² e 8,80 m² das duas peças da direita): 98,1225, que sai 98,12.
#[test]
fn r6_nivel_sem_paredes_soma_os_comodos_com_aviso() {
    let mut casa = casa_d7::montar_casa_d7();
    let amb_s = casa
        .projeto
        .ambientes()
        .iter()
        .find(|(_, a)| a.nome == "Pavimento Superior")
        .map(|(id, _)| id)
        .expect("o ambiente do Superior");
    let paredes_do_superior: Vec<Id<modelo::Parede>> = casa
        .projeto
        .paredes()
        .iter()
        .filter(|(_, p)| p.ambiente == amb_s)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        paredes_do_superior.len(),
        6,
        "a casa D7 tem seis paredes no Superior"
    );
    casa.projeto
        .transacao("tirar as paredes do Superior", |tx| {
            for id in &paredes_do_superior {
                tx.remover_parede_em_cascata(*id)?;
            }
            Ok(())
        })
        .expect("as paredes saem");
    let (valor, avisos) = area_construida_do_caderno(&mut casa.projeto);
    assert_eq!(valor, "98,12 m²");
    assert!(
        avisos
            .iter()
            .any(|a| a.contains("O nível Superior não tem parede")),
        "{avisos:?}"
    );
}

/// R11 (revisão do PR 144): o caderno.json grava `"automatico"` para o programa de antes: `true` quando
/// todas as vistas estão em automático, `false` com uma escala fixa. E volta igual quando lido de novo.
#[test]
fn r11_caderno_json_grava_automatico_para_o_programa_de_antes() {
    let dir = std::env::temp_dir().join(format!("r11-automatico-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let caminho = dir.join("caderno.json");
    let automatico = OpcoesDoCaderno::default();
    salvar_opcoes(&caminho, &automatico).expect("grava");
    let texto = std::fs::read_to_string(&caminho).unwrap();
    let valor: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(
        valor["automatico"],
        serde_json::Value::Bool(true),
        "{texto}"
    );
    let mut fixa = OpcoesDoCaderno::default();
    fixa.vistas.planta.escala = cad2d::caderno::EscalaPedida::Fixa(50);
    salvar_opcoes(&caminho, &fixa).expect("grava");
    let texto = std::fs::read_to_string(&caminho).unwrap();
    let valor: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(
        valor["automatico"],
        serde_json::Value::Bool(false),
        "{texto}"
    );
    let lido = carregar_opcoes(&caminho).expect("lê");
    assert_eq!(lido.vistas, fixa.vistas, "a escala fixa volta igual");
}

/// R12 (revisão do PR 144): a FASE da tela é a das pranchas do caderno do projeto. Sem prancha de
/// caderno, não há FASE do projeto (a tela usa a do caderno.json).
#[test]
fn r12_fase_da_tela_e_a_das_pranchas_do_caderno_do_projeto() {
    let mut casa = casa_d7::montar_casa_d7();
    assert_eq!(caderno::fase_das_pranchas_do_caderno(&casa.projeto), None);
    let opcoes = OpcoesDoCaderno {
        fase: "Anteprojeto".into(),
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&casa.projeto, &opcoes);
    aplicar(&mut casa.projeto, &plano).expect("aplicar");
    assert_eq!(
        caderno::fase_das_pranchas_do_caderno(&casa.projeto).as_deref(),
        Some("Anteprojeto")
    );
}

/// R4 (revisão do PR 144): as chaves que o caderno usa para si não são campos livres (o painel da prancha
/// e a edição à mão as recusam). Os campos que a pessoa preenche continuam livres.
#[test]
fn r4_campos_internos_do_caderno_sao_so_as_de_controle() {
    for chave in [
        "ORIGEM_CADERNO",
        "MODO_CADERNO",
        "NAO_CABE",
        "ASSINATURA_CADERNO",
        "CAMPOS_DO_CADERNO",
    ] {
        assert!(cad2d::caderno::e_campo_interno_do_caderno(chave), "{chave}");
    }
    for chave in [
        "FASE",
        "OBSERVACOES",
        "ESCRITORIO",
        "DESENHISTA",
        "REGISTRO",
    ] {
        assert!(
            !cad2d::caderno::e_campo_interno_do_caderno(chave),
            "{chave}"
        );
    }
}

/// P5 (decisão do Felipe): editar só campos do carimbo de uma prancha do caderno não a torna "editada". A
/// regeneração a substitui (sem prancha duplicada) e leva o campo editado à mão para a nova.
#[test]
fn p5_campo_do_carimbo_editado_nao_duplica_a_prancha() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let id = res.pranchas_criadas[1];
    let total = casa.projeto.pranchas().iter().count();
    let nome = casa.projeto.obter(id).expect("prancha").nome.clone();
    casa.projeto
        .transacao("campo do carimbo", |tx| {
            tx.alterar(id, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert("DESENHISTA".to_owned(), "Ana".to_owned());
            })
        })
        .expect("editar campo");
    let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano2).expect("regenerar");
    assert_eq!(
        casa.projeto.pranchas().iter().count(),
        total,
        "a regeneração não pode duplicar a prancha editada só no carimbo"
    );
    let com_nome: Vec<&Prancha> = casa
        .projeto
        .pranchas()
        .iter()
        .map(|(_, p)| p)
        .filter(|p| p.nome == nome)
        .collect();
    assert_eq!(com_nome.len(), 1, "uma prancha «{nome}»");
    assert_eq!(
        com_nome[0]
            .carimbo
            .campos
            .get("DESENHISTA")
            .map(String::as_str),
        Some("Ana"),
        "o campo editado à mão vai para a prancha regenerada"
    );
}

/// Um projeto com uma parede de `comprimento` mm e uma janela, num nível com um ambiente (a planta e os cortes
/// saem com a escala automática).
fn parede_de(comprimento: f64) -> Projeto {
    use modelo::{Abertura, Ambiente, LadoReferencia, Parede, TipoAbertura};
    let mut p = Projeto::novo("Parede");
    p.transacao("parede", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        let parede = tx.inserir(Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(0.0, 0.0),
            fim: PontoPlanta::novo(comprimento, 0.0),
            espessura: 150.0,
            altura: 2800.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Abertura {
            parede,
            tipo: TipoAbertura::Janela,
            posicao: comprimento / 2.0,
            largura: 1000.0,
            altura: 1200.0,
            peitoril: 1000.0,
            sentido: None,
            detalhe: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("projeto");
    p
}

/// R7 (IMPORTANTE, sonda S4): a escala fixa de uma vista (1:75, fora da lista do escritório) não entra na
/// escolha automática das outras vistas. Controle: sem a fixa, tudo sai em 1:100 (a lista é 25, 50, 100...).
#[test]
fn r7_escala_fixa_fora_da_lista_nao_contamina_o_automatico() {
    let p = parede_de(60_000.0);
    let mut op = OpcoesDoCaderno {
        escalas_do_escritorio: vec![25, 50, 100, 200, 500],
        ..OpcoesDoCaderno::default()
    };
    let controle = gerar(&p, &op);
    op.vistas.situacao.escala = cad2d::caderno::EscalaPedida::Fixa(75);
    let com_fixa = gerar(&p, &op);
    let usa_75 = com_fixa
        .vistas
        .iter()
        .filter(|v| v.definicao.nome != "Planta de Situação")
        .any(|v| v.definicao.escala.denominador() == 75);
    assert!(
        !usa_75,
        "uma vista automática pegou 1:75, que não está na lista do escritório"
    );
    // A fixa continua na situação.
    assert!(com_fixa.vistas.iter().any(
        |v| v.definicao.nome == "Planta de Situação" && v.definicao.escala.denominador() == 75
    ));
    // O controle (sem a fixa) e a versão com a fixa dão a mesma escala para as automáticas.
    let escala_da = |plano: &cad2d::caderno::PlanoDoCaderno, nome: &str| {
        plano
            .vistas
            .iter()
            .find(|v| v.definicao.nome == nome)
            .map(|v| v.definicao.escala.denominador())
    };
    assert_eq!(
        escala_da(&controle, "Corte AA"),
        escala_da(&com_fixa, "Corte AA")
    );
}

// ---------------------------------------------------------------------------------------
// R15 (a): o motivo do "não cabe" é do tipo da escala
// ---------------------------------------------------------------------------------------

/// As pendências de "vista não cabe" do projeto.
fn pendencias_de_nao_cabe(p: &Projeto) -> Vec<cad2d::caderno::Pendencia> {
    cad2d::caderno::pendencias(p)
        .into_iter()
        .filter(|x| x.tipo == cad2d::caderno::TipoDePendencia::VistaNaoCabe)
        .collect()
}

/// R15 (a): com escala fixa, o "não cabe" diz a folha e a escala escolhidas (a conta é outra: a escala
/// não desce). A frase "maior folha nem menor escala" só vale na escala automática.
#[test]
fn r15_nao_cabe_com_escala_fixa_diz_a_folha_e_a_escala() {
    let mut p = parede_de(600_000.0);
    let mut op = OpcoesDoCaderno::default();
    op.vistas.planta.escala = cad2d::caderno::EscalaPedida::Fixa(50);
    op.vistas.planta.folha =
        cad2d::caderno::FolhaPedida::Fixa(modelo::FormatoDaPrancha::A3_PAISAGEM);
    let plano = gerar(&p, &op);
    aplicar(&mut p, &plano).expect("aplicar");
    // Só a planta (fixa); o corte, automático, tem o próprio texto.
    let fixas: Vec<_> = pendencias_de_nao_cabe(&p)
        .into_iter()
        .filter(|x| x.descricao.starts_with("A vista \"Planta - "))
        .collect();
    assert!(!fixas.is_empty(), "a planta fixa que não cabe é pendência");
    for x in &fixas {
        assert!(
            x.descricao.contains("não cabe na folha A3") && x.descricao.contains("1:50"),
            "motivo da escala fixa: {}",
            x.descricao
        );
        assert!(
            !x.descricao.contains("menor escala"),
            "a escala fixa não desce: {}",
            x.descricao
        );
    }
}

/// R15 (a): na escala automática, o texto continua o da maior folha e da menor escala.
#[test]
fn r15_nao_cabe_automatico_mantem_o_texto_da_maior_folha() {
    let p = parede_de(600_000.0);
    let mut projeto = p.clone();
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    aplicar(&mut projeto, &plano).expect("aplicar");
    let nao_cabe = pendencias_de_nao_cabe(&projeto);
    assert!(!nao_cabe.is_empty());
    assert!(
        nao_cabe
            .iter()
            .all(|x| x.descricao.contains("maior folha nem na menor escala")),
        "{:?}",
        nao_cabe.iter().map(|x| &x.descricao).collect::<Vec<_>>()
    );
}
