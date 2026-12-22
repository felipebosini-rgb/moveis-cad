//! Provas da ponte `Documento2D` -> DWG (seção 3 do contrato A), nas quatro versões e em todas as
//! amostras. A comparação e as diferenças aceitas moram em `comum::ponte`.
//!
//! As amostras são as de `amostras::todas()`, que inclui a `todas-as-cotas` (DXF do AutoCAD).

mod comum;

use std::collections::BTreeMap;

use acadrust::DwgWriter;
use acadrust::entities::EntityType;
use leitor_dwg::gravacao::{VersaoDwg, gravar_dwg_sem_protecao, montar_ponte};
use modelo::Documento2D;
use serde_json::Value;

use cad2d::dxf::decodificar_u;
use comum::amostras;
use comum::opcoes_de_teste;
use comum::ponte::{
    alvos_do_json, comparar_com_origem, comparar_json, contagem_de_cotas, diferencas_dwg_documento,
    diferencas_dwg_dxf, janelas, json, ligacoes_de_cotas, ligacoes_do_json, textos_do_modelo,
};

/// As amostras da prova (`amostras::todas()`).
fn amostras_da_prova() -> Vec<(&'static str, Documento2D)> {
    amostras::todas()
}

/// Grava o DWG da versão pela ponte.
fn gravar(doc: &Documento2D, versao: VersaoDwg) -> Vec<u8> {
    gravar_dwg_sem_protecao(doc, versao)
        .expect("gravar o DWG pela ponte")
        .bytes
}

/// Lê o DWG gravado como desenho 2D.
fn ler_desenho(bytes: Vec<u8>) -> Documento2D {
    leitor_dwg::ler_desenho_bytes(bytes, &opcoes_de_teste())
        .expect("ler o DWG gravado")
        .documento
}

fn afirmar_sem_falhas(titulo: &str, falhas: &[String]) {
    assert!(
        falhas.is_empty(),
        "{titulo}: {} falha(s)\n{}",
        falhas.len(),
        falhas.join("\n")
    );
}

#[test]
fn dwg_igual_ao_dxf_nas_quatro_versoes() {
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
            let dwg = ler_desenho(gravar(&doc, versao));
            let dxf = cad2d::ler_dxf(&ponte.dxf)
                .expect("ler o DXF da ponte")
                .documento;
            for linha in diferencas_dwg_dxf(&dwg, &dxf) {
                falhas.push(format!("{nome} {}: {linha}", versao.nome()));
            }
        }
    }
    afirmar_sem_falhas("DWG lido x DXF da ponte", &falhas);
}

#[test]
fn dwg_igual_ao_documento_nas_quatro_versoes() {
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        for versao in VersaoDwg::TODAS {
            let dwg = ler_desenho(gravar(&doc, versao));
            for linha in diferencas_dwg_documento(&dwg, &doc) {
                falhas.push(format!("{nome} {}: {linha}", versao.nome()));
            }
        }
    }
    afirmar_sem_falhas("DWG lido x documento de origem", &falhas);
}

#[test]
fn versao_lida_e_o_codigo_da_versao_pedida() {
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        for versao in VersaoDwg::TODAS {
            let dwg = ler_desenho(gravar(&doc, versao));
            if dwg.versao_lida != versao.codigo() {
                falhas.push(format!(
                    "{nome} {}: versao_lida {:?}, esperado {:?}",
                    versao.nome(),
                    dwg.versao_lida,
                    versao.codigo()
                ));
            }
        }
    }
    afirmar_sem_falhas("versao lida", &falhas);
}

#[test]
fn contagem_de_cotas_por_tipo_igual_nos_tres() {
    let literal: BTreeMap<String, usize> = [
        ("linear", 4),
        ("alinhada", 1),
        ("angular2_linhas", 1),
        ("angular3_pontos", 1),
        ("raio", 1),
        ("diametro", 1),
        ("ordenada", 2),
    ]
    .into_iter()
    .map(|(tipo, n)| (tipo.to_string(), n))
    .collect();

    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        let origem = contagem_de_cotas(&doc);
        if nome == "todas-as-cotas" && origem != literal {
            falhas.push(format!("{nome}: origem {origem:?}, esperado {literal:?}"));
        }
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
            let dxf = cad2d::ler_dxf(&ponte.dxf)
                .expect("ler o DXF da ponte")
                .documento;
            let dwg = ler_desenho(gravar(&doc, versao));
            let no_dxf = contagem_de_cotas(&dxf);
            let no_dwg = contagem_de_cotas(&dwg);
            if no_dxf != origem {
                falhas.push(format!(
                    "{nome} {}: DXF {no_dxf:?} x origem {origem:?}",
                    versao.nome()
                ));
            }
            if no_dwg != origem {
                falhas.push(format!(
                    "{nome} {}: DWG {no_dwg:?} x origem {origem:?}",
                    versao.nome()
                ));
            }
        }
    }
    afirmar_sem_falhas("cotas por tipo", &falhas);
}

/// Aviso que a ponte traz de propósito: a cor RGB não vai para o DXF da ponte (R2000 não tem cor
/// verdadeira). O gravador não aproxima: a entidade sai com a cor de tabela que já tinha.
const AVISO_COR_RGB: &str =
    "Cor RGB gravada como a cor ACI mais próxima (o DXF R2000 não tem cor verdadeira).";
/// Avisos que a ponte traz de propósito nas amostras com spline, camada ou atributo com cor RGB.
const AVISO_SPLINE: &str = "1 curva(s) spline gravada(s) pela forma exata (pontos de controle); os pontos de ajuste ficam de fora.";
const AVISO_PERIODICA: &str =
    "1 curva(s) spline periódica(s) gravada(s) como fechada(s); a forma é a mesma.";
const AVISO_COR_CAMADA: &str = "1 camada(s) com cor RGB gravada(s) com a cor de tabela.";
const AVISO_COR_ATRIBUTO: &str = "1 atributo(s) com cor RGB gravado(s) com a cor de tabela.";

#[test]
fn avisos_da_ponte_sao_os_esperados() {
    // Literal por amostra: `rico` e `planta-cotada` têm cor RGB; `curvas` tem a spline pela forma
    // exata; `formas` tem a camada e o atributo com cor RGB. Qualquer outro aviso (cota que o
    // gravador não desenha, por exemplo) reprova.
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        let esperados: Vec<&str> = match nome {
            "rico" | "planta-cotada" => vec![AVISO_COR_RGB],
            "curvas" => vec![AVISO_SPLINE, AVISO_PERIODICA],
            "formas" => vec![AVISO_COR_CAMADA, AVISO_COR_ATRIBUTO],
            _ => Vec::new(),
        };
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
            let obtidos: Vec<&str> = ponte.avisos.iter().map(String::as_str).collect();
            if obtidos != esperados {
                falhas.push(format!(
                    "{nome} {}: avisos {obtidos:?}, esperado {esperados:?}",
                    versao.nome()
                ));
            }
        }
    }
    afirmar_sem_falhas("avisos da ponte", &falhas);
}

#[test]
fn auditoria_da_biblioteca_limpa() {
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
            let diagnosticos = DwgWriter::write_diagnostics(&ponte.documento);
            if !diagnosticos.is_empty() {
                falhas.push(format!(
                    "{nome} {}: {} diagnóstico(s) do gravador: {diagnosticos:?}",
                    versao.nome(),
                    diagnosticos.len()
                ));
            }
            let lido = leitor_dwg::ler_bytes(gravar(&doc, versao), &opcoes_de_teste())
                .expect("ler o DWG gravado")
                .documento;
            let auditoria = lido.audit();
            if !auditoria.is_clean() {
                falhas.push(format!(
                    "{nome} {}: a auditoria do DWG lido não está limpa: {auditoria:?}",
                    versao.nome()
                ));
            }
        }
    }
    afirmar_sem_falhas("auditoria da biblioteca", &falhas);
}

#[test]
fn mesma_entrada_mesmos_bytes() {
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        for versao in VersaoDwg::TODAS {
            let a = gravar(&doc, versao);
            let b = gravar(&doc, versao);
            if a != b {
                let posicoes: Vec<usize> = a
                    .iter()
                    .zip(b.iter())
                    .enumerate()
                    .filter(|(_, (x, y))| x != y)
                    .map(|(i, _)| i)
                    .collect();
                let leitura_igual = comparar_json(
                    &json(&ler_desenho(a.clone())),
                    &json(&ler_desenho(b.clone())),
                    false,
                )
                .is_empty();
                falhas.push(format!(
                    "{nome} {}: bytes diferentes em {} posição(ões), tamanhos {} e {}, \
                     primeira em {:?}; leituras iguais: {leitura_igual}",
                    versao.nome(),
                    posicoes.len(),
                    a.len(),
                    b.len(),
                    posicoes.first()
                ));
            }
        }
    }
    afirmar_sem_falhas("gravação repetida", &falhas);
}

#[test]
fn cotas_ligadas_continuam_ligadas_nas_quatro_versoes() {
    let mut pontas_ligadas = 0usize;
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        // Cota da origem sem associação: o vínculo das pontas vem do DXF da ponte, não da origem
        // (ver `comum::ponte::normalizar_da_origem`). Nos outros documentos, vale a origem.
        let sem_associacao = !doc.tem_associacao;
        for versao in VersaoDwg::TODAS {
            let esperadas = if sem_associacao {
                let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
                let dxf = cad2d::ler_dxf(&ponte.dxf)
                    .expect("ler o DXF da ponte")
                    .documento;
                ligacoes_de_cotas(&dxf)
            } else {
                ligacoes_de_cotas(&doc)
            };
            let pontas = esperadas.iter().filter(|m| m.starts_with('#')).count();
            if nome == "prancha" && pontas == 0 {
                falhas.push(format!(
                    "{nome} {}: nenhuma ponta ligada na referência; a prova não teria o que conferir",
                    versao.nome()
                ));
            }
            pontas_ligadas += pontas;
            let obtidas = ligacoes_de_cotas(&ler_desenho(gravar(&doc, versao)));
            if obtidas != esperadas {
                falhas.push(format!(
                    "{nome} {}: referência {esperadas:?} x DWG {obtidas:?}",
                    versao.nome()
                ));
            }
        }
    }
    assert!(
        pontas_ligadas > 0,
        "nenhuma ponta de cota ligada nas amostras: a prova não teria o que conferir"
    );
    afirmar_sem_falhas("cotas ligadas", &falhas);
}

#[test]
fn textos_com_acento_chegam_iguais() {
    let planta = amostras::planta_cotada();
    // A origem guarda `\U+2220` (o código do DXF); o DWG guarda o caractere ∠.
    let esperados = vec![
        "Ação ° Ø ± ² ∠".to_string(),
        "Área útil de 2,5 m²\\PPrateleiras".to_string(),
    ];
    let da_origem: Vec<String> = textos_do_modelo(&planta)
        .iter()
        .map(|t| decodificar_u(t))
        .collect();
    assert_eq!(da_origem, esperados, "textos da origem, decodificados");
    let mut falhas = Vec::new();
    for versao in VersaoDwg::TODAS {
        let obtidos = textos_do_modelo(&ler_desenho(gravar(&planta, versao)));
        if obtidos != esperados {
            falhas.push(format!(
                "planta-cotada {}: DWG {obtidos:?} x esperado {esperados:?}",
                versao.nome()
            ));
        }
    }
    afirmar_sem_falhas("textos com acento", &falhas);
}

#[test]
fn janelas_travadas_e_camada_atual_conferem_no_viewport_e_no_cabecalho() {
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
            let lido = leitor_dwg::ler_bytes(gravar(&doc, versao), &opcoes_de_teste())
                .expect("ler o DWG gravado")
                .documento;

            let no_dwg = lido.header.current_layer_name.clone();
            let na_ponte = ponte.documento.header.current_layer_name.clone();
            if no_dwg != na_ponte {
                falhas.push(format!(
                    "{nome} {}: camada atual no DWG {no_dwg:?} x na ponte {na_ponte:?}",
                    versao.nome()
                ));
            }
            if let Some(esperada) = &doc.camada_atual
                && no_dwg != *esperada
            {
                falhas.push(format!(
                    "{nome} {}: camada atual no DWG {no_dwg:?} x origem {esperada:?}",
                    versao.nome()
                ));
            }

            // Janelas (paper space), inclusive a de número 1 de cada layout: a trava de cada `Viewport`.
            let mut viewports_no_dwg: Vec<(i64, bool)> = lido
                .entities()
                .filter_map(|e| match e {
                    EntityType::Viewport(v) => Some((i64::from(v.id), v.status.locked)),
                    _ => None,
                })
                .collect();
            let mut na_origem = janelas(&doc);
            viewports_no_dwg.sort();
            na_origem.sort();
            if viewports_no_dwg != na_origem {
                falhas.push(format!(
                    "{nome} {}: janelas (número, travada) no DWG {viewports_no_dwg:?} x origem {na_origem:?}",
                    versao.nome()
                ));
            }
        }
    }
    afirmar_sem_falhas("camada atual e janelas travadas", &falhas);
}

/// Uma mudança de cada vez no documento de origem. A comparação com o DWG gravado a partir do
/// original tem de acusar cada uma. Devolve `true` se achou o alvo e aplicou a mudança.
fn em_primeira(v: &mut Value, forma: &str, mudar: impl FnOnce(&mut Value) -> Option<()>) -> bool {
    let Some(caminho) = caminho_da_primeira(v, forma) else {
        return false;
    };
    let Some(entidade) = v.pointer_mut(&caminho) else {
        return false;
    };
    mudar(entidade).is_some()
}

/// Caminho JSON da primeira entidade da forma dada, procurando no modelo, nos blocos e nas folhas.
fn caminho_da_primeira(v: &Value, forma: &str) -> Option<String> {
    let mut listas: Vec<(String, &Vec<Value>)> = Vec::new();
    if let Some(Value::Array(modelo)) = v.get("modelo") {
        listas.push(("/modelo".to_string(), modelo));
    }
    for chave in ["blocos", "folhas"] {
        if let Some(Value::Array(grupos)) = v.get(chave) {
            for (g, grupo) in grupos.iter().enumerate() {
                if let Some(Value::Array(es)) = grupo.get("entidades") {
                    listas.push((format!("/{chave}/{g}/entidades"), es));
                }
            }
        }
    }
    for (base, es) in listas {
        let achada = es
            .iter()
            .position(|e| e.get("forma").and_then(Value::as_str) == Some(forma));
        if let Some(i) = achada {
            return Some(format!("{base}/{i}"));
        }
    }
    None
}

fn mudar_coordenada(v: &mut Value) -> bool {
    em_primeira(v, "linha", |e| {
        let x = e.pointer_mut("/inicio/x")?;
        let atual = x.as_f64()?;
        if atual.abs() >= 100.0 {
            return None;
        }
        *x = Value::from(atual + 0.001);
        Some(())
    })
}

fn mudar_texto(v: &mut Value) -> bool {
    em_primeira(v, "texto", |e| {
        let valor = e.get_mut("valor")?;
        let atual = valor.as_str()?.to_string();
        *valor = Value::from(format!("{atual} x"));
        Some(())
    })
}

fn mudar_camada(v: &mut Value) -> bool {
    em_primeira(v, "linha", |e| {
        let camada = e.pointer_mut("/comuns/camada")?;
        *camada = Value::from("camada-trocada");
        Some(())
    })
}

fn mudar_medida_da_cota(v: &mut Value) -> bool {
    em_primeira(v, "cota", |e| {
        let medida = e.get_mut("medida")?;
        let atual = medida.as_f64()?;
        *medida = Value::from(atual + 0.5);
        Some(())
    })
}

fn mudar_vinculo_do_bloco(v: &mut Value) -> bool {
    em_primeira(v, "cota", |e| {
        let nome = e.get_mut("nome_bloco")?;
        *nome = Value::from("bloco-trocado");
        Some(())
    })
}

fn mudar_tamanho_da_janela(v: &mut Value) -> bool {
    em_primeira(v, "janela", |e| {
        let largura = e.get_mut("largura")?;
        let atual = largura.as_f64()?;
        *largura = Value::from(atual + 10.0);
        Some(())
    })
}

fn mudar_variavel_do_estilo(v: &mut Value) -> bool {
    let variavel = v
        .get_mut("estilos_cota")
        .and_then(Value::as_array_mut)
        .and_then(|estilos| estilos.first_mut())
        .and_then(|estilo| estilo.get_mut("variaveis"))
        .and_then(Value::as_array_mut)
        .and_then(|vars| vars.first_mut())
        .and_then(|var| var.get_mut("valor"));
    match variavel {
        Some(valor) => {
            *valor = Value::from("9999");
            true
        }
        None => false,
    }
}

/// Um caso: nome da mudança, documento de origem e a função que aplica a mudança.
type Caso<'a> = (&'static str, &'a Documento2D, fn(&mut Value) -> bool);

#[test]
fn comparador_acusa_cada_mudanca_de_uma_vez() {
    let planta = amostras::planta_cotada();
    let prancha = amostras::prancha();
    let casos: [Caso; 7] = [
        ("coordenada em 0,001", &planta, mudar_coordenada),
        ("valor de texto", &planta, mudar_texto),
        ("camada de entidade", &planta, mudar_camada),
        ("medida de cota", &planta, mudar_medida_da_cota),
        ("vínculo do bloco de cota", &planta, mudar_vinculo_do_bloco),
        ("tamanho de janela", &prancha, mudar_tamanho_da_janela),
        (
            "variável de estilo de cota",
            &planta,
            mudar_variavel_do_estilo,
        ),
    ];
    let mut falhas = Vec::new();
    for (mudanca, doc, mudar) in casos {
        let dwg = json(&ler_desenho(gravar(doc, VersaoDwg::R2018)));
        let mut origem = json(doc);
        assert!(
            mudar(&mut origem),
            "{mudanca}: a amostra não tem o alvo da mudança"
        );
        if comparar_com_origem(&dwg, &origem).is_empty() {
            falhas.push(format!("{mudanca}: a comparação NÃO acusou a mudança"));
        }
    }
    afirmar_sem_falhas("comparador sensível a cada mudança", &falhas);
}

/// Uma variável de estilo fora do padrão do AutoCAD, sobrando no DWG, tem de ser acusada.
#[test]
fn comparador_acusa_variavel_extra_fora_do_padrao() {
    let planta = amostras::planta_cotada();
    let mut dwg = json(&ler_desenho(gravar(&planta, VersaoDwg::R2018)));
    let mudou = dwg
        .pointer_mut("/estilos_cota/0/variaveis")
        .and_then(Value::as_array_mut)
        .map(|vars| vars.push(serde_json::json!({"codigo": 999, "valor": "1"})))
        .is_some();
    assert!(
        mudou,
        "o DWG não tem a lista de variáveis do primeiro estilo"
    );
    let falhas = comparar_com_origem(&dwg, &json(&planta));
    assert!(
        falhas.iter().any(|f| f.contains("variável 999=")),
        "variável 999 sobrando no DWG não foi acusada: {falhas:?}"
    );
}

/// Uma folha extra, com uma linha, na origem tem de ser acusada.
#[test]
fn comparador_acusa_folha_extra_com_uma_linha() {
    let prancha = amostras::prancha();
    let dwg = json(&ler_desenho(gravar(&prancha, VersaoDwg::R2018)));
    let mut origem = json(&prancha);
    let linha = json(&amostras::planta_cotada())
        .pointer("/modelo")
        .and_then(Value::as_array)
        .and_then(|m| m.iter().find(|e| e_linha(e)).cloned())
        .expect("uma linha na planta da amostra");
    let folhas = origem
        .get_mut("folhas")
        .and_then(Value::as_array_mut)
        .expect("a prancha tem folhas");
    let mut extra = folhas
        .first()
        .cloned()
        .expect("a prancha tem ao menos uma folha");
    extra["nome"] = Value::from("folha extra");
    extra["entidades"] = serde_json::json!([linha]);
    folhas.push(extra);
    let falhas = comparar_com_origem(&dwg, &origem);
    assert!(
        falhas.iter().any(|f| f.contains("/folhas")),
        "folha extra com uma linha não foi acusada: {falhas:?}"
    );
}

/// Uma ligação de cota apontando para outra linha tem de ser acusada pela comparação das pontas
/// (`ligacoes_do_json`, pela posição). A comparação do JSON troca os Ids por `#`, então não a vê.
#[test]
fn comparador_acusa_ligacao_trocada() {
    let planta = amostras::planta_cotada();
    let dwg = json(&ler_desenho(gravar(&planta, VersaoDwg::R2018)));
    let mut origem = json(&planta);
    let ids_das_linhas: Vec<Value> = origem
        .pointer("/modelo")
        .and_then(Value::as_array)
        .map(|m| {
            m.iter()
                .filter(|e| e_linha(e))
                .filter_map(|e| e.get("id").cloned())
                .collect()
        })
        .unwrap_or_default();
    let id_da_segunda_linha = ids_das_linhas
        .get(1)
        .cloned()
        .expect("a planta tem duas linhas");
    let cota = caminho_da_primeira(&origem, "cota").expect("a planta tem uma cota");
    let alvo = origem
        .pointer_mut(&format!("{cota}/ligacoes/0/entidade"))
        .expect("a cota tem ligação na primeira ponta");
    *alvo = id_da_segunda_linha;
    assert_ne!(
        ligacoes_do_json(&dwg),
        ligacoes_do_json(&origem),
        "a ligação trocada não mudou a posição da entidade ligada: a prova não acusaria"
    );
}

/// Se a entidade (JSON) é uma linha.
fn e_linha(e: &Value) -> bool {
    e.get("forma").and_then(Value::as_str) == Some("linha")
}

/// Contorno das janelas e anotação das chamadas: o alvo, pela posição na lista, é o mesmo no DWG, no
/// DXF da ponte e na origem, nas quatro versões. A origem tem pelo menos quatro alvos `#` (as janelas
/// com contorno e as duas chamadas de `formas`) e nenhum alvo `?`, que seria uma entidade fora da lista.
#[test]
fn alvos_de_contorno_e_anotacao_nas_quatro_versoes() {
    let mut alvos_na_origem = 0usize;
    let mut falhas = Vec::new();
    for (nome, doc) in amostras_da_prova() {
        let origem = alvos_do_json(&json(&doc));
        alvos_na_origem += origem.iter().filter(|m| m.starts_with('#')).count();
        if origem.iter().any(|m| m == "?") {
            falhas.push(format!("{nome}: origem com alvo fora da lista: {origem:?}"));
        }
        for versao in VersaoDwg::TODAS {
            let ponte = montar_ponte(&doc, versao).expect("montar a ponte");
            let dxf = cad2d::ler_dxf(&ponte.dxf)
                .expect("ler o DXF da ponte")
                .documento;
            let no_dwg = alvos_do_json(&json(&ler_desenho(gravar(&doc, versao))));
            let no_dxf = alvos_do_json(&json(&dxf));
            if no_dwg.iter().any(|m| m == "?") {
                falhas.push(format!(
                    "{nome} {}: alvo fora da lista no DWG: {no_dwg:?}",
                    versao.nome()
                ));
            }
            if no_dwg != no_dxf {
                falhas.push(format!(
                    "{nome} {}: DWG {no_dwg:?} x DXF da ponte {no_dxf:?}",
                    versao.nome()
                ));
            }
            if no_dwg != origem {
                falhas.push(format!(
                    "{nome} {}: DWG {no_dwg:?} x origem {origem:?}",
                    versao.nome()
                ));
            }
        }
    }
    assert!(
        alvos_na_origem >= 4,
        "só {alvos_na_origem} alvo(s) `#` na origem: a prova não teria o que conferir"
    );
    afirmar_sem_falhas("alvos de contorno e anotação", &falhas);
}

/// Trocar os contornos das duas janelas de `formas` tem de ser acusado pela comparação dos alvos.
#[test]
fn comparador_acusa_contornos_trocados() {
    let formas = amostras::formas();
    let dwg = json(&ler_desenho(gravar(&formas, VersaoDwg::R2018)));
    let mut origem = json(&formas);
    let folha = origem
        .pointer_mut("/folhas/0/entidades")
        .and_then(Value::as_array_mut)
        .expect("a folha da amostra formas");
    let com_contorno: Vec<usize> = (0..folha.len())
        .filter(|&i| folha[i].get("contorno").is_some_and(|c| !c.is_null()))
        .collect();
    assert_eq!(com_contorno.len(), 2, "duas janelas com contorno");
    let (primeiro, segundo) = (
        folha[com_contorno[0]]["contorno"].clone(),
        folha[com_contorno[1]]["contorno"].clone(),
    );
    folha[com_contorno[0]]["contorno"] = segundo;
    folha[com_contorno[1]]["contorno"] = primeiro;
    assert_ne!(
        alvos_do_json(&dwg),
        alvos_do_json(&origem),
        "contornos trocados não mudaram os alvos: a prova não acusaria"
    );
}

/// Grupos de cada spline guardada do modelo, na ordem (a forma que o leitor do `cad2d` dá).
fn grupos_das_splines(v: &Value) -> Vec<Vec<Value>> {
    v.get("modelo")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| {
            e.get("forma").and_then(Value::as_str) == Some("guardada")
                && e.get("tipo").and_then(Value::as_str) == Some("SPLINE")
        })
        .map(|e| {
            e.get("grupos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// Valores numéricos dos grupos com o código dado, na ordem.
fn valores_do_grupo(grupos: &[Value], codigo: i64) -> Vec<f64> {
    grupos
        .iter()
        .filter(|g| g.get("codigo").and_then(Value::as_i64) == Some(codigo))
        .filter_map(|g| g.get("valor")?.as_str()?.trim().parse::<f64>().ok())
        .collect()
}

fn amostra_curvas() -> Documento2D {
    amostras_da_prova()
        .into_iter()
        .find(|(nome, _)| *nome == "curvas")
        .map(|(_, d)| d)
        .expect("a amostra curvas")
}

/// A spline da amostra `curvas` com 7 pontos de controle (11 nós): o DWG guarda a mesma forma, sem os
/// pontos de ajuste. Nós e pontos de controle batem com a origem (1e-6), e nenhum grupo 11 sai no DWG.
#[test]
fn spline_mantem_a_forma_exata_nas_quatro_versoes() {
    let curvas = amostra_curvas();
    let origem = grupos_das_splines(&json(&curvas));
    let alvo = origem
        .iter()
        .position(|g| valores_do_grupo(g, 10).len() == 7)
        .expect("a amostra curvas tem uma spline com 7 pontos de controle");
    let nos = valores_do_grupo(&origem[alvo], 40);
    let controle = valores_do_grupo(&origem[alvo], 10);
    assert_eq!(nos.len(), 11, "a spline da origem tem 11 nós");
    let mesmos = |a: &[f64], b: &[f64]| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1e-6)
    };
    let mut falhas = Vec::new();
    for versao in VersaoDwg::TODAS {
        let dwg = grupos_das_splines(&json(&ler_desenho(gravar(&curvas, versao))));
        let Some(g) = dwg.get(alvo) else {
            falhas.push(format!("{}: o DWG não tem a spline {alvo}", versao.nome()));
            continue;
        };
        let nos_dwg = valores_do_grupo(g, 40);
        if !mesmos(&nos_dwg, &nos) {
            falhas.push(format!(
                "{}: nós {nos_dwg:?} x origem {nos:?}",
                versao.nome()
            ));
        }
        let controle_dwg = valores_do_grupo(g, 10);
        if !mesmos(&controle_dwg, &controle) {
            falhas.push(format!(
                "{}: pontos de controle {controle_dwg:?} x origem {controle:?}",
                versao.nome()
            ));
        }
        let com_ajuste = g
            .iter()
            .filter(|x| x.get("codigo").and_then(Value::as_i64) == Some(11))
            .count();
        if com_ajuste > 0 {
            falhas.push(format!(
                "{}: {com_ajuste} grupo(s) 11 (ponto de ajuste) no DWG",
                versao.nome()
            ));
        }
    }
    afirmar_sem_falhas("spline pela forma exata", &falhas);
}

/// Soma 0,5 ao primeiro grupo do código dado da primeira spline da origem que o tem.
fn mudar_primeiro_grupo_da_spline(v: &mut Value, codigo: i64) -> bool {
    let Some(modelo) = v.get_mut("modelo").and_then(Value::as_array_mut) else {
        return false;
    };
    for e in modelo.iter_mut() {
        let spline = e.get("forma").and_then(Value::as_str) == Some("guardada")
            && e.get("tipo").and_then(Value::as_str) == Some("SPLINE");
        if !spline {
            continue;
        }
        let Some(grupos) = e.get_mut("grupos").and_then(Value::as_array_mut) else {
            continue;
        };
        for g in grupos.iter_mut() {
            if g.get("codigo").and_then(Value::as_i64) != Some(codigo) {
                continue;
            }
            let atual = g
                .get("valor")
                .and_then(Value::as_str)
                .and_then(|s| s.trim().parse::<f64>().ok());
            if let Some(atual) = atual {
                g["valor"] = Value::from((atual + 0.5).to_string());
                return true;
            }
        }
    }
    false
}

/// Um nó e um ponto de controle da spline mudados na origem têm de ser acusados pela comparação.
#[test]
fn comparador_acusa_no_e_ponto_de_controle_da_spline() {
    let curvas = amostra_curvas();
    let dwg = json(&ler_desenho(gravar(&curvas, VersaoDwg::R2018)));
    let mut falhas = Vec::new();
    for (rotulo, codigo) in [("nó", 40), ("ponto de controle", 10)] {
        let mut origem = json(&curvas);
        assert!(
            mudar_primeiro_grupo_da_spline(&mut origem, codigo),
            "{rotulo}: a amostra não tem o alvo da mudança"
        );
        if comparar_com_origem(&dwg, &origem).is_empty() {
            falhas.push(format!("{rotulo}: a comparação NÃO acusou a mudança"));
        }
    }
    afirmar_sem_falhas("comparador sensível à spline", &falhas);
}

/// Entrada de camada que sobra no DWG e entrada repetida na tabela têm de ser acusadas.
#[test]
fn comparador_acusa_entrada_extra_e_repetida_na_tabela() {
    let planta = amostras::planta_cotada();
    let origem = json(&planta);
    let base = json(&ler_desenho(gravar(&planta, VersaoDwg::R2018)));
    let mut falhas = Vec::new();

    let mut repetida = base.clone();
    let camadas = repetida
        .get_mut("camadas")
        .and_then(Value::as_array_mut)
        .expect("camadas no DWG");
    let copia = camadas[0].clone();
    camadas.push(copia);
    if !comparar_com_origem(&repetida, &origem)
        .iter()
        .any(|f| f.contains("mesmo nome no DWG"))
    {
        falhas.push("camada repetida no DWG não foi acusada".to_string());
    }

    let mut sobrando = base.clone();
    let camadas = sobrando
        .get_mut("camadas")
        .and_then(Value::as_array_mut)
        .expect("camadas no DWG");
    let mut extra = camadas[0].clone();
    extra["nome"] = Value::from("camada-sobrando");
    camadas.push(extra);
    if !comparar_com_origem(&sobrando, &origem)
        .iter()
        .any(|f| f.contains("camada-sobrando") && f.contains("sobra no DWG"))
    {
        falhas.push("camada que sobra no DWG não foi acusada".to_string());
    }
    afirmar_sem_falhas("entradas extras e repetidas nas tabelas", &falhas);
}

/// A largura da anotação da chamada é conferida no DWG de 2000, que a guarda: mudá-la ali tem de ser
/// acusada. De 2010 em diante o DWG não a guarda (ver `VERSOES_SEM_ALTURA_DA_ANOTACAO`), e a mesma
/// mudança não é acusada.
#[test]
fn largura_da_anotacao_acusada_so_no_2000() {
    let formas = amostras::formas();
    let origem = json(&formas);
    let mut falhas = Vec::new();
    for versao in VersaoDwg::TODAS {
        let mut dwg = json(&ler_desenho(gravar(&formas, versao)));
        let caminho = caminho_da_primeira(&dwg, "chamada").expect("a amostra formas tem chamada");
        let mudou = dwg
            .pointer_mut(&format!("{caminho}/largura_anotacao"))
            .and_then(|largura| {
                let atual = largura.as_f64()?;
                *largura = Value::from(atual + 50.0);
                Some(())
            });
        assert!(mudou.is_some(), "a chamada não tem largura_anotacao");
        let acusada = comparar_com_origem(&dwg, &origem)
            .iter()
            .any(|f| f.contains("largura_anotacao"));
        let esperada = versao == VersaoDwg::R2000;
        if acusada != esperada {
            falhas.push(format!(
                "{}: largura mudada no DWG, acusada {acusada}, esperado {esperada}",
                versao.nome()
            ));
        }
    }
    afirmar_sem_falhas("largura da anotação por versão", &falhas);
}

/// O DWG não guarda a cor própria da chamada (volta 256). Sem cor própria na origem, a comparação
/// não dá falha; com cor 3 na referência, tem de acusar esse campo.
#[test]
fn comparador_acusa_cor_propria_da_chamada() {
    let formas = amostras::formas();
    let dwg = json(&ler_desenho(gravar(&formas, VersaoDwg::R2000)));
    let mut origem = json(&formas);
    afirmar_sem_falhas(
        "comparação sem mudança",
        &comparar_com_origem(&dwg, &origem),
    );
    let caminho = caminho_da_primeira(&origem, "chamada").expect("a amostra formas tem chamada");
    let cor = origem
        .pointer_mut(&format!("{caminho}/cor_da_chamada"))
        .expect("a chamada tem cor_da_chamada");
    *cor = Value::from(3);
    let falhas = comparar_com_origem(&dwg, &origem);
    assert!(
        falhas.iter().any(|f| f.contains("cor_da_chamada")),
        "a cor trocada na referência não foi acusada: {falhas:?}"
    );
}
