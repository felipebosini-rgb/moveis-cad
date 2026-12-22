//! Comparação da prova de gravação em DWG (seção 3 do contrato A, `tests/gravacao_ponte.rs`).
//!
//! O DWG lido é comparado com o DXF da ponte e com o documento de origem. A base é o
//! `comparar::diferencas`, que aponta caminho a caminho. Aqui só entram as normalizações da tabela
//! de diferenças aceitas (`docs/gravar-dwg-prova.md`): cada uma é uma função com o motivo no
//! comentário. Qualquer outra diferença aparece no resultado e o teste fica vermelho. Nada é
//! acrescentado a esta lista sem motivo escrito e revisão.
//!
//! Há dois conjuntos de normalizações. O DWG contra o DXF da ponte (`diferencas_dwg_dxf`) só tira o
//! que é de forma de guardar. O DWG contra o documento de origem (`comparar_com_origem`) aceita,
//! além disso, o que o gravador de DXF já faz com o documento (ver `normalizar_da_origem`).
//!
//! Nos textos de saída, "DXF" é a referência da comparação (o DXF da ponte ou o documento de origem).
#![allow(dead_code)]

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::comparar::{diferencas, sem_grupos_de_impressao};
use cad2d::dxf::decodificar_u;
use modelo::Documento2D;

/// Variáveis de estilo de cota que o DWG traz e o documento da origem não tem. São os valores
/// iniciais documentados do AutoCAD, em polegadas (os mesmos do `cad2d`). Outra variável sobrando no
/// DWG é diferença. Cada linha diz o nome DIM da variável.
pub const VARIAVEIS_PADRAO_DO_ACAD: &[(i64, f64)] = &[
    (40, 1.0),    // DIMSCALE
    (41, 0.18),   // DIMASZ
    (42, 0.0625), // DIMEXO
    (43, 0.38),   // DIMDLI
    (44, 0.18),   // DIMEXE
    (45, 0.0),    // DIMRND
    (46, 0.0),    // DIMDLE
    (47, 0.0),    // DIMTP
    (48, 0.0),    // DIMTM
    (71, 0.0),    // DIMTOL
    (72, 0.0),    // DIMLIM
    (73, 1.0),    // DIMTIH
    (74, 1.0),    // DIMTOH
    (75, 0.0),    // DIMSE1
    (76, 0.0),    // DIMSE2
    (77, 0.0),    // DIMTAD
    (78, 0.0),    // DIMZIN
    (79, 0.0),    // DIMAZIN
    (140, 0.18),  // DIMTXT
    (141, 0.09),  // DIMCEN
    (142, 0.0),   // DIMTSZ
    (143, 25.4),  // DIMALTF
    (144, 1.0),   // DIMLFAC
    (145, 0.0),   // DIMTVP
    (146, 1.0),   // DIMTFAC
    (147, 0.09),  // DIMGAP
    (170, 0.0),   // DIMALT
    (171, 2.0),   // DIMALTD
    (172, 0.0),   // DIMTOFL
    (173, 0.0),   // DIMSAH
    (174, 0.0),   // DIMTIX
    (175, 0.0),   // DIMSOXD
    (176, 0.0),   // DIMCLRD
    (177, 0.0),   // DIMCLRE
    (178, 0.0),   // DIMCLRT
    (179, 0.0),   // DIMADEC
    (271, 4.0),   // DIMDEC
    (272, 4.0),   // DIMTDEC
    (273, 2.0),   // DIMALTU
    (274, 2.0),   // DIMALTTD
    (275, 0.0),   // DIMAUNIT
    (276, 0.0),   // DIMFRAC
    (277, 2.0),   // DIMLUNIT
    (278, 46.0),  // DIMDSEP
    (279, 0.0),   // DIMTMOVE
    (280, 0.0),   // DIMJUST
    (281, 0.0),   // DIMSD1
    (282, 0.0),   // DIMSD2
    (283, 1.0),   // DIMTOLJ
    (284, 0.0),   // DIMTZIN
    (285, 0.0),   // DIMALTZ
    (286, 0.0),   // DIMALTTZ
    (288, 0.0),   // DIMUPT
    (289, 3.0),   // DIMATFIT
    (371, -2.0),  // DIMLWD
    (372, -2.0),  // DIMLWE
];

/// Tabelas do documento, comparadas por nome: toda entrada da referência tem de estar no DWG, com o
/// mesmo conteúdo. Entrada extra no DWG só é aceita se for bloco de cota (`entrada_padrao_do_dwg`).
const TABELAS: &[&str] = &[
    "camadas",
    "tipos_linha",
    "estilos_texto",
    "estilos_cota",
    "blocos",
];

/// Campos da raiz que não são comparados: `versao_lida` e `camada_atual` são conferidos em outro
/// lugar (`versao_lida` no teste da versão; `camada_atual` no cabeçalho do DWG lido).
const RAIZ_TRATADA_A_PARTE: &[&str] = &["versao_lida", "camada_atual"];

/// Versões do DWG em que a chamada não guarda a altura e a largura da anotação (2010, 2013 e 2018).
/// O DWG até 2007 guarda as duas (acadrust `object_writer/entities.rs` ~1829). Nessas três, as duas
/// saem da comparação dos dois lados. No 2000 continuam comparadas.
const VERSOES_SEM_ALTURA_DA_ANOTACAO: &[&str] = &["AC1024", "AC1027", "AC1032"];

/// O documento como JSON, que é como a comparação o percorre.
pub fn json(doc: &Documento2D) -> Value {
    serde_json::to_value(doc).expect("o documento 2D serializa para JSON")
}

/// Diferenças entre o DWG lido e o DXF da ponte (o DXF lido com `cad2d::ler_dxf`).
pub fn diferencas_dwg_dxf(dwg: &Documento2D, dxf: &Documento2D) -> Vec<String> {
    comparar_json(&json(dwg), &json(dxf), false)
}

/// Diferenças entre o DWG lido e o documento de origem (ver `comparar_com_origem`).
pub fn diferencas_dwg_documento(dwg: &Documento2D, origem: &Documento2D) -> Vec<String> {
    comparar_com_origem(&json(dwg), &json(origem))
}

/// Compara o DWG (JSON) com o documento de origem (JSON). Vale a tabela de `comparar_json`, sem o
/// `cor_rgb` da origem (que não vai ao DWG; a `cor` de tabela continua comparada), mais as
/// normalizações de `normalizar_da_origem`. Nas mensagens, "DXF" vira "origem", que é a referência aqui.
pub fn comparar_com_origem(dwg: &Value, origem: &Value) -> Vec<String> {
    let mut a = dwg.clone();
    let mut b = origem.clone();
    normalizar_da_origem(&mut a, &mut b);
    comparar_json(&a, &b, true)
        .into_iter()
        .map(|linha| {
            linha
                .replace(" x DXF ", " x origem ")
                .replace(", DXF ", ", origem ")
                .replace("só no DXF:", "só na origem:")
        })
        .collect()
}

/// Normalizações que só valem contra o documento de origem. Cada uma tem o motivo no comentário.
/// O que não cai em nenhuma continua sendo diferença.
fn normalizar_da_origem(dwg: &mut Value, origem: &mut Value) {
    // Origem sem nenhuma folha: o cad2d cria a `Layout1` vazia, sem janela (`preparar_folhas`, em
    // `conferencia.rs`; a janela 1 só é posta em folha que já tem entidades). Só se tira a folha do
    // DWG quando ela não tem nenhuma entidade. Folha com qualquer entidade, inclusive a janela 1,
    // continua sendo diferença.
    if lista(origem, "folhas").is_empty()
        && folha_unica_vazia(&lista(dwg, "folhas"))
        && let Value::Object(m) = dwg
    {
        m.insert("folhas".into(), Value::Array(Vec::new()));
        if origem.get("folha_ativa").is_some_and(Value::is_null) {
            m.insert("folha_ativa".into(), Value::Null);
        }
    }

    // `\U+XXXX` é o código que o DXF guarda; o DWG guarda o caractere. Decodifica-se dos dois lados.
    for doc in [&mut *dwg, &mut *origem] {
        para_cada_objeto(doc, &mut |m: &mut Map<String, Value>| {
            for chave in ["valor", "texto"] {
                if let Some(Value::String(s)) = m.get_mut(chave)
                    && s.contains("\\U+")
                {
                    *s = decodificar_u(s);
                }
            }
        });
    }

    // Cota linear ou alinhada: `ponto15` e `ponto16` são da angular e do raio/diâmetro; o DXF não
    // grava esses pontos nesses tipos, então não há o que comparar.
    for doc in [&mut *dwg, &mut *origem] {
        para_cada_objeto(doc, &mut |m: &mut Map<String, Value>| {
            let linear_ou_alinhada = matches!(
                m.get("tipo").and_then(Value::as_str),
                Some("linear" | "alinhada")
            );
            if forma_de_objeto(m) == Some("cota") && linear_ou_alinhada {
                m.remove("ponto15");
                m.remove("ponto16");
            }
        });
    }

    // Documento de origem sem associação (`tem_associacao` falso, como o da prancha): o gravador liga
    // as cotas pela posição, e o vínculo com a parede (`ligacoes[].objeto`) não existe em DXF nem em
    // DWG. Tiram-se `ligacoes` das cotas e `tem_associacao` dos dois lados; o vínculo das pontas
    // então é conferido contra o DXF da ponte, não contra a origem (ver o teste de cotas ligadas).
    if origem.get("tem_associacao").and_then(Value::as_bool) == Some(false) {
        for doc in [&mut *dwg, &mut *origem] {
            if let Value::Object(raiz) = doc {
                raiz.remove("tem_associacao");
            }
            para_cada_objeto(doc, &mut |m: &mut Map<String, Value>| {
                if forma_de_objeto(m) == Some("cota") {
                    m.remove("ligacoes");
                }
            });
        }
    }
}

/// A folha única de um DWG sem folhas na origem, e sem nenhuma entidade (lista de entidades vazia).
fn folha_unica_vazia(folhas: &[Value]) -> bool {
    let [folha] = folhas else {
        return false;
    };
    itens(folha, "entidades").is_empty()
}

/// Compara dois documentos já em JSON (`dwg` contra `referencia`), aplicando a tabela de
/// diferenças aceitas. `cor_de_tabela` indica que a referência pode ter cor RGB, que não vai ao
/// DWG: `cor_rgb` sai da comparação e a `cor` de tabela continua comparada.
pub fn comparar_json(dwg: &Value, referencia: &Value, cor_de_tabela: bool) -> Vec<String> {
    let mut a = dwg.clone();
    let mut b = referencia.clone();
    // A versão é lida antes de `normalizar_objetos` tirar a raiz (`versao_lida` está em RAIZ_TRATADA_A_PARTE).
    let sem_altura_da_anotacao = dwg
        .get("versao_lida")
        .and_then(Value::as_str)
        .is_some_and(|v| VERSOES_SEM_ALTURA_DA_ANOTACAO.contains(&v));
    for doc in [&mut a, &mut b] {
        renumerar_blocos_anonimos(doc);
        normalizar_objetos(doc);
        sem_grupos_de_impressao(doc);
        if sem_altura_da_anotacao {
            tirar_altura_da_anotacao(doc);
        }
    }
    if cor_de_tabela {
        mascarar_cor_rgb(&mut a, &mut b);
        mascarar_cor_rgb_de_camada_e_atributo(&mut a, &mut b);
    }

    let mut saida = Vec::new();

    // A raiz, sem as tabelas (que vêm logo abaixo, por nome).
    let mut raiz_a = a.clone();
    let mut raiz_b = b.clone();
    for raiz in [&mut raiz_a, &mut raiz_b] {
        if let Value::Object(m) = raiz {
            for tabela in TABELAS {
                m.remove(*tabela);
            }
        }
    }
    saida.extend(diferencas(&raiz_a, &raiz_b, &[]));

    for tabela in TABELAS {
        let da_referencia = lista(&b, tabela);
        let do_dwg = lista(&a, tabela);
        for origem in &da_referencia {
            let nome = nome_de(origem);
            let Some(no_dwg) = do_dwg.iter().find(|x| nome_de(x) == nome) else {
                saida.push(format!("{tabela}[{nome}]: falta no DWG"));
                continue;
            };
            let mut ia = no_dwg.clone();
            let mut ib = origem.clone();
            let estilo_de_cota = *tabela == "estilos_cota";
            let (variaveis_dwg, variaveis_ref) = if estilo_de_cota {
                (tirar(&mut ia, "variaveis"), tirar(&mut ib, "variaveis"))
            } else {
                (Value::Null, Value::Null)
            };
            for linha in diferencas(&ia, &ib, &[]) {
                saida.push(format!("{tabela}[{nome}]{linha}"));
            }
            if estilo_de_cota {
                comparar_variaveis(
                    &format!("{tabela}[{nome}]"),
                    &variaveis_dwg,
                    &variaveis_ref,
                    &mut saida,
                );
            }
        }
        // Entrada do DWG que a origem não tem sobra, salvo a que o próprio DWG cria (ver
        // `entrada_padrao_do_dwg`). Nome repetido também é diferença: o leitor só olha a primeira
        // ocorrência, então a segunda passaria despercebida.
        let nomes_da_referencia: Vec<String> = da_referencia.iter().map(nome_de).collect();
        for (i, no_dwg) in do_dwg.iter().enumerate() {
            let nome = nome_de(no_dwg);
            if do_dwg.iter().position(|x| nome_de(x) == nome) != Some(i) {
                continue;
            }
            let repeticoes = do_dwg.iter().filter(|x| nome_de(x) == nome).count();
            if repeticoes > 1 {
                saida.push(format!(
                    "{tabela}[{nome}]: {repeticoes} entradas com o mesmo nome no DWG"
                ));
            }
            if !nomes_da_referencia.contains(&nome) && !entrada_padrao_do_dwg(tabela, &nome) {
                saida.push(format!(
                    "{tabela}[{nome}]: sobra no DWG e não é entrada padrão do DWG"
                ));
            }
        }
    }
    saida
}

/// Renumera os blocos anônimos de cota (`*D<n>`) pela ordem da tabela de blocos, em um lado só, e
/// troca também o `nome_bloco` das cotas que apontam para eles. O DWG da `acadrust` numera de outro
/// jeito; a ordem da tabela é a mesma nos dois lados, então o vínculo continua conferido.
pub fn renumerar_blocos_anonimos(doc: &mut Value) {
    let mut mapa: BTreeMap<String, String> = BTreeMap::new();
    let mut k = 0usize;
    if let Some(Value::Array(blocos)) = doc.get("blocos") {
        for bloco in blocos {
            let nome = nome_de(bloco);
            if nome.starts_with("*D") {
                mapa.insert(nome, format!("*D{k}"));
                k += 1;
            }
        }
    }
    if mapa.is_empty() {
        return;
    }
    if let Some(Value::Array(blocos)) = doc.get_mut("blocos") {
        for bloco in blocos.iter_mut() {
            if let Some(Value::String(nome)) = bloco.get_mut("nome")
                && let Some(novo) = mapa.get(nome.as_str()).cloned()
            {
                *nome = novo;
            }
        }
    }
    para_cada_objeto(doc, &mut |m: &mut Map<String, Value>| {
        if let Some(Value::String(nome)) = m.get_mut("nome_bloco")
            && let Some(novo) = mapa.get(nome.as_str()).cloned()
        {
            *nome = novo;
        }
    });
}

/// Normalizações que valem para qualquer objeto do documento (nos dois lados da comparação).
fn normalizar_objetos(doc: &mut Value) {
    if let Value::Object(raiz) = doc {
        for chave in RAIZ_TRATADA_A_PARTE {
            raiz.remove(*chave);
        }
    }
    para_cada_objeto(doc, &mut normalizar_um);
}

fn normalizar_um(m: &mut Map<String, Value>) {
    // Caret: o DXF escreve `^ ` e o DWG guarda `^`. A leitura do DXF pela `acadrust` troca só os
    // códigos `^J`, `^M`, `^I` e `^ ` (convenção do DXF); `x^2` chega intacto.
    for chave in ["valor", "texto"] {
        if let Some(Value::String(s)) = m.get_mut(chave)
            && s.contains("^ ")
        {
            *s = s.replace("^ ", "^");
        }
    }

    // Cor da chamada: o DWG devolve 256 (ByLayer) onde a origem e o DXF têm 0, nas quatro versões
    // (medido na `formas`). Troca-se 0 por 256 em cada lado: as duas são "sem cor própria", e outra
    // cor continua comparada. Não se tira a chave, porque a normalização é por objeto e não vê o par.
    // A altura e a largura da anotação saem só de 2010 em diante (ver `tirar_altura_da_anotacao`);
    // no 2000 são conferidas.
    if let Some(cor) = m.get_mut("cor_da_chamada")
        && cor.as_i64() == Some(0)
    {
        *cor = Value::from(256);
    }

    // Janela: o estado só importa desligado (0) ou ligado. A trava é conferida no `Viewport`
    // (`status.locked`), porque o leitor de DWG não a preenche aqui.
    if forma_de_objeto(m) == Some("janela") {
        m.remove("travada");
        if let Some(estado) = m.get_mut("estado") {
            let ligada = estado.as_i64().is_some_and(|e| e != 0);
            *estado = Value::from(i64::from(ligada));
        }
    }

    // Entidade guardada: a extrusão padrão (0, 0, 1) não é gravada no DWG como grupo.
    if forma_de_objeto(m) == Some("guardada")
        && let Some(Value::Array(grupos)) = m.get_mut("grupos")
        && extrusao_padrao(grupos.as_slice())
    {
        grupos.retain(|g| !matches!(codigo_do_grupo(g), Some(210 | 220 | 230)));
    }

    // Spline guardada: só o que define a forma (ver `normalizar_spline`).
    if forma_de_objeto(m) == Some("guardada")
        && m.get("tipo").and_then(Value::as_str) == Some("SPLINE")
        && let Some(Value::Array(grupos)) = m.get_mut("grupos")
    {
        normalizar_spline(grupos);
    }
}

/// Tira a altura e a largura da anotação de cada chamada. Só as versões de
/// `VERSOES_SEM_ALTURA_DA_ANOTACAO` chamam esta função: o DWG delas não guarda as duas.
fn tirar_altura_da_anotacao(doc: &mut Value) {
    para_cada_objeto(doc, &mut |m: &mut Map<String, Value>| {
        if forma_de_objeto(m) == Some("chamada") {
            m.remove("altura_anotacao");
            m.remove("largura_anotacao");
        }
    });
}

/// Visita todo objeto JSON (a raiz e cada aninhado), chamando `f` em cada um.
fn para_cada_objeto(v: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    match v {
        Value::Object(m) => {
            f(m);
            for filho in m.values_mut() {
                para_cada_objeto(filho, f);
            }
        }
        Value::Array(itens) => {
            for item in itens {
                para_cada_objeto(item, f);
            }
        }
        _ => {}
    }
}

/// A cor RGB da origem não vai ao DWG. Nas entidades (modelo, blocos e folhas) que
/// trazem `cor_rgb` na referência, tira-se só `cor_rgb` dos dois lados, na mesma posição; a `cor`
/// de tabela continua comparada.
fn mascarar_cor_rgb(a: &mut Value, b: &mut Value) {
    let mut listas: Vec<String> = vec!["/modelo".to_string()];
    for chave in ["blocos", "folhas"] {
        let total = b.get(chave).and_then(Value::as_array).map_or(0, Vec::len);
        for i in 0..total {
            listas.push(format!("/{chave}/{i}/entidades"));
        }
    }
    for lista_caminho in &listas {
        let (Some(na), Some(nb)) = (contar(a, lista_caminho), contar(b, lista_caminho)) else {
            continue;
        };
        if na != nb {
            continue;
        }
        for i in 0..nb {
            let item = format!("{lista_caminho}/{i}");
            let tem_rgb = b
                .pointer(&format!("{item}/comuns/cor_rgb"))
                .is_some_and(|v| !v.is_null());
            if tem_rgb {
                tirar_cor(a, &item);
                tirar_cor(b, &item);
            }
        }
    }
}

fn contar(v: &Value, caminho: &str) -> Option<usize> {
    v.pointer(caminho)?.as_array().map(Vec::len)
}

/// Tira só o `cor_rgb` do item. A cor de tabela (`cor`) continua comparada.
fn tirar_cor(v: &mut Value, item: &str) {
    if let Some(Value::Object(comuns)) = v.pointer_mut(&format!("{item}/comuns")) {
        comuns.remove("cor_rgb");
    }
}

/// Compara as variáveis de um estilo de cota como mapa (código -> valor). Toda variável da
/// referência existe no DWG com o mesmo valor (1e-9 nos números). Variável que sobra no DWG tem de
/// ser igual à do estilo padrão do AutoCAD (`VARIAVEIS_PADRAO_DO_ACAD`).
fn comparar_variaveis(prefixo: &str, dwg: &Value, referencia: &Value, saida: &mut Vec<String>) {
    let do_dwg = vetor(dwg);
    let da_referencia = vetor(referencia);
    for v in &da_referencia {
        let codigo = codigo_da_variavel(v);
        match do_dwg.iter().find(|w| codigo_da_variavel(w) == codigo) {
            None => saida.push(format!(
                "{prefixo} variável {codigo} da origem falta no DWG"
            )),
            Some(w) => {
                let (no_dwg, na_origem) = (valor_da_variavel(w), valor_da_variavel(v));
                if !iguais(&no_dwg, &na_origem) {
                    saida.push(format!(
                        "{prefixo} variável {codigo}: DWG {no_dwg} x origem {na_origem}"
                    ));
                }
            }
        }
    }
    for w in &do_dwg {
        let codigo = codigo_da_variavel(w);
        if da_referencia
            .iter()
            .any(|v| codigo_da_variavel(v) == codigo)
        {
            continue;
        }
        let valor = valor_da_variavel(w);
        let padrao = VARIAVEIS_PADRAO_DO_ACAD
            .iter()
            .find(|(c, _)| *c == codigo)
            .map(|(_, x)| *x);
        let igual_ao_padrao = padrao.is_some_and(|x| {
            valor
                .trim()
                .parse::<f64>()
                .is_ok_and(|y| (x - y).abs() < 1e-9)
        });
        if !igual_ao_padrao {
            saida.push(format!(
                "{prefixo} variável {codigo}={valor} sobra no DWG e não é o padrão do AutoCAD"
            ));
        }
    }
}

fn iguais(a: &str, b: &str) -> bool {
    a == b
        || matches!(
            (a.trim().parse::<f64>(), b.trim().parse::<f64>()),
            (Ok(x), Ok(y)) if (x - y).abs() < 1e-9
        )
}

fn codigo_da_variavel(v: &Value) -> i64 {
    v.get("codigo").and_then(Value::as_i64).unwrap_or(-1)
}

fn valor_da_variavel(v: &Value) -> String {
    v.get("valor")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn vetor(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// Grupos de uma spline guardada, só com o que define a forma. O DWG guarda a spline sem os pontos
/// de ajuste (ver o aviso da ponte), e as flags e tolerâncias saem de outro jeito. Do grupo 70
/// ficam os bits 1 (fechada), 2 (periódica) e 4 (racional); com pontos de controle, os bits 1 e 2
/// contam como um só (ver o aviso da periódica). Saem as tolerâncias (42, 43 e 44). Os
/// pontos e tangentes de ajuste (74, 11 a 13, 21 a 23 e 31 a 33) só saem quando este lado tem
/// pontos de controle (grupo 10): a forma então vem deles. Nós (40), controle (10), pesos (41),
/// grau (71) e contagens (72, 73) continuam comparados.
fn normalizar_spline(grupos: &mut Vec<Value>) {
    let com_controle = grupos.iter().any(|g| codigo_do_grupo(g) == Some(10));
    for g in grupos.iter_mut() {
        if codigo_do_grupo(g) == Some(70) {
            let bits = g
                .get("valor")
                .and_then(Value::as_str)
                .and_then(|s| s.trim().parse::<i64>().ok());
            if let (Some(bits), Some(m)) = (bits, g.as_object_mut()) {
                // Com pontos de controle, "fechada" é o bit 1 ou o bit 2: a periódica com nós presos
                // sai do DWG como fechada (ver a gravação da spline). Sem eles, o bit 2 fica como está.
                let novo = if com_controle {
                    i64::from(bits & 0b011 != 0) | (bits & 0b100)
                } else {
                    bits & 0b111
                };
                m.insert("valor".into(), Value::from(novo.to_string()));
            }
        }
    }
    grupos.retain(|g| {
        let codigo = codigo_do_grupo(g);
        if matches!(codigo, Some(42..=44)) {
            return false;
        }
        !(com_controle
            && matches!(
                codigo,
                Some(74 | 11 | 21 | 31 | 12 | 22 | 32 | 13 | 23 | 33)
            ))
    });
}

/// Grupos de extrusão padrão: 210 = 0, 220 = 0 e 230 = 1.
fn extrusao_padrao(grupos: &[Value]) -> bool {
    let valor = |codigo: i64| -> Option<f64> {
        grupos
            .iter()
            .find(|g| codigo_do_grupo(g) == Some(codigo))?
            .get("valor")?
            .as_str()?
            .trim()
            .parse()
            .ok()
    };
    // Com tolerância de 1e-9: o AutoCAD grava a normal 0.9999999999999996 onde a origem tem 1.
    let igual = |codigo: i64, alvo: f64| valor(codigo).is_some_and(|x| (x - alvo).abs() < 1e-9);
    igual(210, 0.0) && igual(220, 0.0) && igual(230, 1.0)
}

fn codigo_do_grupo(g: &Value) -> Option<i64> {
    g.get("codigo").and_then(Value::as_i64)
}

fn forma_de_objeto(m: &Map<String, Value>) -> Option<&str> {
    m.get("forma").and_then(Value::as_str)
}

fn forma_de(e: &Value) -> Option<&str> {
    e.get("forma").and_then(Value::as_str)
}

fn nome_de(v: &Value) -> String {
    v.get("nome")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn tirar(v: &mut Value, chave: &str) -> Value {
    v.as_object_mut()
        .and_then(|m| m.remove(chave))
        .unwrap_or(Value::Null)
}

fn lista(doc: &Value, chave: &str) -> Vec<Value> {
    doc.get(chave)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn itens<'a>(v: &'a Value, chave: &str) -> &'a [Value] {
    match v.get(chave).and_then(Value::as_array) {
        Some(a) => a.as_slice(),
        None => &[],
    }
}

/// Todas as entidades do documento: as do modelo, as dos blocos e as das folhas, nessa ordem.
fn todas_as_entidades(v: &Value) -> Vec<&Value> {
    let mut saida: Vec<&Value> = itens(v, "modelo").iter().collect();
    for chave in ["blocos", "folhas"] {
        for grupo in itens(v, chave) {
            saida.extend(itens(grupo, "entidades").iter());
        }
    }
    saida
}

/// Quantas cotas de cada tipo há no documento (modelo, blocos e folhas), pelo nome serde do tipo.
pub fn contagem_de_cotas(doc: &Documento2D) -> BTreeMap<String, usize> {
    let v = json(doc);
    let mut mapa = BTreeMap::new();
    for e in todas_as_entidades(&v) {
        if forma_de(e) == Some("cota") {
            let tipo = e
                .get("tipo")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            *mapa.entry(tipo).or_insert(0) += 1;
        }
    }
    mapa
}

/// Textos (`Texto` e `TextoMultilinha`) do modelo, na ordem.
pub fn textos_do_modelo(doc: &Documento2D) -> Vec<String> {
    let v = json(doc);
    itens(&v, "modelo")
        .iter()
        .filter(|e| matches!(forma_de(e), Some("texto" | "texto_multilinha")))
        .filter_map(|e| e.get("valor").and_then(Value::as_str).map(str::to_string))
        .collect()
}

/// Janelas do documento como (número, travada), nas listas de entidades.
pub fn janelas(doc: &Documento2D) -> Vec<(i64, bool)> {
    let v = json(doc);
    todas_as_entidades(&v)
        .into_iter()
        .filter(|e| forma_de(e) == Some("janela"))
        .map(|e| {
            (
                e.get("numero").and_then(Value::as_i64).unwrap_or(-1),
                e.get("travada").and_then(Value::as_bool).unwrap_or(false),
            )
        })
        .collect()
}

/// Para cada cota (modelo, blocos e folhas, na ordem), as quatro pontas. `-` sem ligação; `#n`
/// aponta a entidade de posição `n` na mesma lista; `?` aponta entidade que não está na lista.
/// Comparar isso dispensa os Ids, que mudam a cada leitura.
pub fn ligacoes_de_cotas(doc: &Documento2D) -> Vec<String> {
    ligacoes_do_json(&json(doc))
}

/// `ligacoes_de_cotas` sobre o JSON do documento (para a prova de que a comparação acusa uma
/// ligação trocada).
pub fn ligacoes_do_json(v: &Value) -> Vec<String> {
    let mut listas: Vec<&[Value]> = vec![itens(v, "modelo")];
    for chave in ["blocos", "folhas"] {
        for grupo in itens(v, chave) {
            listas.push(itens(grupo, "entidades"));
        }
    }
    let mut saida = Vec::new();
    for lista_atual in listas {
        let ids: Vec<String> = lista_atual
            .iter()
            .map(|e| e.get("id").map(|i| i.to_string()).unwrap_or_default())
            .collect();
        for cota in lista_atual.iter().filter(|e| forma_de(e) == Some("cota")) {
            for ponta in itens(cota, "ligacoes") {
                let marca = match ponta.get("entidade") {
                    None | Some(Value::Null) => "-".to_string(),
                    Some(alvo) => {
                        let id = alvo.to_string();
                        ids.iter()
                            .position(|x| *x == id)
                            .map_or_else(|| "?".to_string(), |p| format!("#{p}"))
                    }
                };
                saida.push(marca);
            }
        }
    }
    saida
}

/// Entradas por nome que o DWG pode trazer sem a origem ter. Hoje a lista está vazia: tirada uma
/// de cada vez (ByBlock, ByLayer, Continuous, Standard de texto e Standard de cota), nenhum teste
/// falhou, e com a lista vazia a suíte passa. Entrada nova só entra com um teste que mostre que é
/// necessária. Além disto, só os blocos `*D<n>` que o gravador cria para cada cota são aceitos como
/// sobra (ver `entrada_padrao_do_dwg`).
const ENTRADAS_PADRAO_DO_DWG: &[(&str, &[&str])] = &[];

fn entrada_padrao_do_dwg(tabela: &str, nome: &str) -> bool {
    if tabela == "blocos" && nome.starts_with("*D") {
        return true;
    }
    ENTRADAS_PADRAO_DO_DWG
        .iter()
        .any(|(t, nomes)| *t == tabela && nomes.contains(&nome))
}

/// Cor RGB de camada e de atributo, contra a origem: tira-se só o `cor_rgb` dos dois lados. A cor de
/// tabela (`cor`) continua comparada. Motivo: nesses dois casos o gravador não tem cor RGB para pôr
/// no DWG; a entidade sai com a cor de tabela que já tinha (o aviso da ponte diz isso), e a cor RGB
/// da origem não tem onde ser conferida.
fn mascarar_cor_rgb_de_camada_e_atributo(a: &mut Value, b: &mut Value) {
    let com_rgb: Vec<String> = lista(b, "camadas")
        .iter()
        .filter(|c| c.get("cor_rgb").is_some_and(|v| !v.is_null()))
        .map(nome_de)
        .collect();
    for doc in [&mut *a, &mut *b] {
        if let Some(Value::Array(camadas)) = doc.get_mut("camadas") {
            for camada in camadas.iter_mut() {
                if com_rgb.contains(&nome_de(camada))
                    && let Some(m) = camada.as_object_mut()
                {
                    m.remove("cor_rgb");
                }
            }
        }
    }
    let mut caminhos = Vec::new();
    caminhos_de_atributo_com_rgb(b, "", &mut caminhos);
    for caminho in &caminhos {
        for doc in [&mut *a, &mut *b] {
            if let Some(Value::Object(m)) = doc.pointer_mut(caminho) {
                m.remove("cor_rgb");
            }
        }
    }
}

/// Caminhos (JSON pointer) do `comuns` de cada atributo que tem `cor_rgb` na referência.
fn caminhos_de_atributo_com_rgb(v: &Value, caminho: &str, saida: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if let Some(Value::Array(atributos)) = m.get("atributos") {
                for (j, atributo) in atributos.iter().enumerate() {
                    if atributo
                        .pointer("/comuns/cor_rgb")
                        .is_some_and(|c| !c.is_null())
                    {
                        saida.push(format!("{caminho}/atributos/{j}/comuns"));
                    }
                }
            }
            for (chave, filho) in m {
                caminhos_de_atributo_com_rgb(filho, &format!("{caminho}/{chave}"), saida);
            }
        }
        Value::Array(itens) => {
            for (i, item) in itens.iter().enumerate() {
                caminhos_de_atributo_com_rgb(item, &format!("{caminho}/{i}"), saida);
            }
        }
        _ => {}
    }
}

/// Para cada janela, o alvo de `contorno`; para cada chamada, o de `anotacao`, nas listas de
/// entidades (modelo, blocos e folhas, na ordem). `-` sem alvo; `#n` aponta a entidade de posição
/// `n` na mesma lista; `?` aponta entidade que não está na lista. Como em `ligacoes_do_json`, os Ids
/// não entram: mudam a cada leitura.
pub fn alvos_do_json(v: &Value) -> Vec<String> {
    let mut listas: Vec<&[Value]> = vec![itens(v, "modelo")];
    for chave in ["blocos", "folhas"] {
        for grupo in itens(v, chave) {
            listas.push(itens(grupo, "entidades"));
        }
    }
    let mut saida = Vec::new();
    for lista_atual in listas {
        let ids: Vec<String> = lista_atual
            .iter()
            .map(|e| e.get("id").map(|i| i.to_string()).unwrap_or_default())
            .collect();
        for e in lista_atual {
            let campo = match forma_de(e) {
                Some("janela") => "contorno",
                Some("chamada") => "anotacao",
                _ => continue,
            };
            let marca = match e.get(campo) {
                None | Some(Value::Null) => "-".to_string(),
                Some(alvo) => {
                    let id = alvo.to_string();
                    ids.iter()
                        .position(|x| *x == id)
                        .map_or_else(|| "?".to_string(), |p| format!("#{p}"))
                }
            };
            saida.push(marca);
        }
    }
    saida
}
