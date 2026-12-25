//! Paredes pela malha salva em projetos reais: cada `.rvt` direto na pasta de `LEITOR_RVT_REAIS` é lido
//! uma vez em cada modo de `Opcoes::paredes`, e os IFC são comparados com o de `Paredes::SoCalculada`.
//!
//! `#[ignore]`: só roda quando pedido, por exemplo
//! `LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --test malha_salva_reais -- --ignored --nocapture`.
//! Sem a variável, o teste avisa que NÃO rodou. A saída traz só números, nunca nome de arquivo.
//!
//! O que tem que valer em cada arquivo, com `Paredes::PelaMalha`:
//! - só mudam as paredes que o relatório diz que vieram da malha e as lajes que a biblioteca calculou
//!   como patamar de escada (`BodySource`); outra laje alterada reprova. O resto do IFC, inclusive toda quantidade (`IfcElementQuantity`) e todo material, sai igual;
//! - do IFC só somem os cortes (`IfcRelVoidsElement`), e os vínculos de antes são os do IFC de depois
//!   mais os do relatório;
//! - nenhuma parede em malha continua com corte no IFC;
//! - as paredes da malha e as calculadas somam as paredes com forma de antes;
//! - fora de 2015 a 2027 nada muda.
//!
//! Com `Paredes::CalculadaConferida`, o padrão do produto, tudo isso e mais:
//! - as únicas peças que mudam são as paredes que o relatório manda conferir pela altura ou pela espessura e
//!   que passaram da lista das calculadas para a das da malha;
//! - `paredes_a_conferir` traz cada parede no máximo uma vez: todas as que a própria exportação pôs em
//!   malha, com esse motivo, as que passaram para a malha, e calculadas com os outros. Em ano sem malha traz
//!   todas as calculadas, sem malha para conferir.
//!
//! Nos três modos, a posição de todo pavimento está na altura que o atributo `Elevation` dele diz.
//!
//! As três leituras ficam abaixo de 180 s e de 2 GB. Cada arquivo roda num processo filho, um de cada
//! vez (ver `comum/filhos.rs`), com o padrão do produto primeiro: o pico das outras inclui o que sobrou
//! dele, então é por excesso.

mod comum;

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

use comum::filhos::{MB, arquivos_rvt, ler_medindo, numero_do_filho, rodar_filhos, ser_filho};
use leitor_rvt::{MotivoDeConferir, Opcoes, Paredes, Relatorio, VinculoDeVao};

/// O que interessa de um IFC, para soltar o texto antes da leitura seguinte.
struct Resumo {
    /// (tipo, GlobalId) -> assinatura do conteúdo, com tudo o que a entidade cita.
    raizes: BTreeMap<(String, String), u64>,
    vinculos: BTreeSet<VinculoDeVao>,
    /// GlobalId da `IfcRelAssociatesMaterial` -> assinatura do material que ela dá às peças.
    materiais: BTreeMap<String, u64>,
    /// GlobalIds das lajes que a biblioteca calculou como patamar de escada (`BodySource`).
    patamares: BTreeSet<String>,
    /// De cada pavimento, o Z da posição dele e a `Elevation`, em metros.
    pavimentos: Vec<[f64; 2]>,
}

/// As referências `#12` de um trecho do corpo de uma entidade.
fn referencias(trecho: &str) -> impl Iterator<Item = u64> {
    trecho.split('#').skip(1).filter_map(|parte| {
        let fim = parte
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(parte.len());
        parte[..fim].parse().ok()
    })
}

/// GlobalIds das lajes cujo conjunto de propriedades traz o `BodySource` do patamar calculado.
fn patamares(linhas: &HashMap<u64, Linha<'_>>) -> BTreeSet<String> {
    let de_patamar = |id: u64| {
        linhas.get(&id).is_some_and(|l| {
            l.tipo == "IFCPROPERTYSINGLEVALUE"
                && l.corpo.starts_with("'BodySource',")
                && l.corpo.contains("('partition_landing_slab')")
        })
    };
    let conjuntos: HashSet<u64> = linhas
        .iter()
        .filter(|(_, l)| l.tipo == "IFCPROPERTYSET" && referencias(l.corpo).any(de_patamar))
        .map(|(&id, _)| id)
        .collect();
    let mut lajes = BTreeSet::new();
    for linha in linhas
        .values()
        .filter(|l| l.tipo == "IFCRELDEFINESBYPROPERTIES")
    {
        let (pecas, conjunto) = linha.corpo.rsplit_once(",#").expect("o conjunto");
        if !conjuntos.contains(&conjunto.parse().expect("o número do conjunto")) {
            continue;
        }
        let (_, pecas) = pecas.rsplit_once('(').expect("a lista de peças");
        for laje in referencias(pecas).filter_map(|id| linhas.get(&id)) {
            assert_eq!(laje.tipo, "IFCSLAB", "patamar que não é laje");
            lajes.insert(laje.global_id().expect("GlobalId").to_string());
        }
    }
    lajes
}

/// Uma entidade do texto: o tipo e o corpo entre parênteses.
struct Linha<'a> {
    tipo: &'a str,
    corpo: &'a str,
}

impl Linha<'_> {
    /// O GlobalId, quando a entidade é das que têm um: 22 caracteres e, depois deles, a referência ao
    /// `IfcOwnerHistory` (uma propriedade também pode ter nome de 22 letras).
    fn global_id(&self) -> Option<&str> {
        let (id, resto) = self.corpo.strip_prefix('\'')?.split_once('\'')?;
        (id.len() == 22 && resto.starts_with(",#")).then_some(id)
    }

    /// Os dois últimos argumentos, quando são referências.
    fn pontas(&self) -> Option<(u64, u64)> {
        let mut args = self.corpo.rsplit(',');
        let b = args.next()?.strip_prefix('#')?.parse().ok()?;
        let a = args.next()?.strip_prefix('#')?.parse().ok()?;
        Some((a, b))
    }
}

/// O Z da posição e a `Elevation` de cada pavimento, do jeito que o leitor os escreve.
fn pavimentos(linhas: &HashMap<u64, Linha<'_>>) -> Vec<[f64; 2]> {
    linhas
        .values()
        .filter(|l| l.tipo == "IFCBUILDINGSTOREY")
        .map(|pavimento| {
            let (_, altura) = pavimento.corpo.rsplit_once(',').expect("a Elevation");
            // O nome pode ter `#`: a posição é a única referência que é um `IfcLocalPlacement`.
            let posicao = referencias(pavimento.corpo)
                .filter_map(|id| linhas.get(&id))
                .find(|l| l.tipo == "IFCLOCALPLACEMENT")
                .expect("a posição do pavimento");
            let eixo = referencias(posicao.corpo).last().expect("o eixo");
            let ponto = referencias(linhas[&eixo].corpo).next().expect("o ponto");
            let ponto = linhas[&ponto].corpo.trim_matches(['(', ')']);
            let (_, z) = ponto.rsplit_once(',').expect("o Z");
            [z, altura].map(|n| n.parse().expect("um número"))
        })
        .collect()
}

/// Assinatura da entidade `id`, com as referências trocadas pela assinatura do que citam: não depende
/// da numeração. A data da gravação (`IfcOwnerHistory`) fica de fora.
fn assinatura(id: u64, linhas: &HashMap<u64, Linha<'_>>, feitas: &mut HashMap<u64, u64>) -> u64 {
    if let Some(&feita) = feitas.get(&id) {
        return feita;
    }
    let mut h = DefaultHasher::new();
    if let Some(linha) = linhas.get(&id) {
        linha.tipo.hash(&mut h);
        if linha.tipo != "IFCOWNERHISTORY" {
            let mut partes = linha.corpo.split('#');
            partes.next().unwrap_or_default().hash(&mut h);
            for parte in partes {
                let fim = parte
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(parte.len());
                match parte[..fim].parse() {
                    Ok(citada) => assinatura(citada, linhas, feitas).hash(&mut h),
                    Err(_) => '#'.hash(&mut h),
                }
                parte[fim..].hash(&mut h);
            }
        }
    }
    let feita = h.finish();
    feitas.insert(id, feita);
    feita
}

fn resumir(ifc: Vec<u8>) -> Resumo {
    let texto = String::from_utf8(ifc).expect("o IFC é UTF-8");
    let linhas: HashMap<u64, Linha<'_>> = texto
        .lines()
        .filter_map(|l| {
            let (id, resto) = l.strip_prefix('#')?.split_once('=')?;
            let (tipo, corpo) = resto.strip_suffix(");")?.split_once('(')?;
            Some((id.parse().ok()?, Linha { tipo, corpo }))
        })
        .collect();
    let global_id = |id: u64| {
        linhas[&id]
            .global_id()
            .expect("ponta do vínculo com GlobalId")
            .to_string()
    };
    let mut preenche: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut corta = Vec::new();
    for linha in linhas.values() {
        match linha.tipo {
            "IFCRELFILLSELEMENT" => {
                let (vao, peca) = linha.pontas().expect("vão e preenchimento");
                preenche.entry(vao).or_default().push(peca);
            }
            "IFCRELVOIDSELEMENT" => corta.push(linha.pontas().expect("peça e vão")),
            _ => {}
        }
    }
    let mut vinculos = BTreeSet::new();
    for (peca, vao) in corta {
        let quem: Vec<Option<u64>> = match preenche.get(&vao) {
            Some(pecas) => pecas.iter().copied().map(Some).collect(),
            None => vec![None],
        };
        for preenchimento in quem {
            vinculos.insert(VinculoDeVao {
                hospedeiro: global_id(peca),
                vao: global_id(vao),
                preenchimento: preenchimento.map(global_id),
            });
        }
    }
    let mut feitas = HashMap::new();
    let mut raizes = BTreeMap::new();
    let mut materiais = BTreeMap::new();
    for (&id, linha) in &linhas {
        if linha.tipo == "IFCRELASSOCIATESMATERIAL" {
            let (_, material) = linha.corpo.rsplit_once(",#").expect("o material");
            let material = material.parse().expect("o número do material");
            materiais.insert(
                linha.global_id().expect("GlobalId").to_string(),
                assinatura(material, &linhas, &mut feitas),
            );
        }
        if let Some(gid) = linha.global_id() {
            let chave = (linha.tipo.to_string(), gid.to_string());
            raizes.insert(chave, assinatura(id, &linhas, &mut feitas));
        }
    }
    Resumo {
        patamares: patamares(&linhas),
        pavimentos: pavimentos(&linhas),
        raizes,
        vinculos,
        materiais,
    }
}

/// Tipos cujo conteúdo cita as paredes: mudam só porque a parede mudou.
fn cita_paredes(tipo: &str) -> bool {
    tipo.starts_with("IFCREL")
}

/// Quantas paredes e quantas lajes mudaram de um IFC para o outro.
fn mudancas(antes: &Resumo, depois: &Resumo) -> [usize; 2] {
    ["IFCWALL", "IFCSLAB"].map(|classe| {
        antes
            .raizes
            .iter()
            .filter(|(k, v)| k.0 == classe && depois.raizes.get(*k).is_some_and(|novo| novo != *v))
            .count()
    })
}

fn conferir(antes: &Resumo, depois: &Resumo, r0: &Relatorio, r1: &Relatorio) -> Vec<String> {
    let mut problemas = Vec::new();
    let mut exigir = |vale: bool, texto: String| {
        if !vale {
            problemas.push(texto);
        }
    };
    let da_malha: HashSet<&str> = r1.paredes_da_malha.iter().map(String::as_str).collect();
    let sumiram: BTreeMap<&str, usize> = antes
        .raizes
        .keys()
        .filter(|k| !depois.raizes.contains_key(*k))
        .fold(BTreeMap::new(), |mut soma, (tipo, _)| {
            *soma.entry(tipo.as_str()).or_default() += 1;
            soma
        });
    exigir(
        sumiram.keys().all(|&tipo| tipo == "IFCRELVOIDSELEMENT"),
        format!("sumiu do IFC mais que os cortes: {sumiram:?}"),
    );
    exigir(
        depois.raizes.keys().all(|k| antes.raizes.contains_key(k)),
        "apareceu entidade nova no IFC".into(),
    );

    // O conjunto que descreve a forma (`BodySource`) muda junto com a peça.
    let mudaram: Vec<&(String, String)> = antes
        .raizes
        .iter()
        .filter(|(k, v)| depois.raizes.get(*k).is_some_and(|novo| novo != *v))
        .map(|(k, _)| k)
        .filter(|(tipo, _)| !cita_paredes(tipo))
        .collect();
    let conta = |tipo: &str| mudaram.iter().filter(|(t, _)| t == tipo).count();
    let (paredes, lajes, conjuntos) = (conta("IFCWALL"), conta("IFCSLAB"), conta("IFCPROPERTYSET"));
    let indevidas: Vec<&str> = mudaram
        .iter()
        .filter(|(tipo, gid)| match tipo.as_str() {
            "IFCWALL" => !da_malha.contains(gid.as_str()),
            "IFCSLAB" => !antes.patamares.contains(gid),
            "IFCPROPERTYSET" => false,
            _ => true,
        })
        .map(|(tipo, _)| tipo.as_str())
        .collect();
    exigir(
        indevidas.is_empty(),
        format!("mudou peça que não é parede da malha nem laje de patamar: {indevidas:?}"),
    );
    exigir(
        conjuntos == paredes + lajes,
        format!("{conjuntos} conjuntos mudaram para {paredes} paredes e {lajes} lajes"),
    );

    exigir(
        [antes, depois]
            .iter()
            .flat_map(|resumo| &resumo.pavimentos)
            .all(|[z, altura]| (z - altura).abs() < 1e-6),
        "pavimento fora da altura dele".into(),
    );
    exigir(
        antes.materiais == depois.materiais,
        "mudou o material de alguma peça".into(),
    );

    let mut vinculos = depois.vinculos.clone();
    vinculos.extend(r1.vinculos_de_vaos.iter().cloned());
    exigir(
        vinculos == antes.vinculos,
        format!(
            "vínculos: {} antes, {} depois",
            antes.vinculos.len(),
            vinculos.len()
        ),
    );
    exigir(
        r1.tempo_malha.is_zero()
            || depois
                .vinculos
                .iter()
                .all(|v| !da_malha.contains(v.hospedeiro.as_str())),
        "parede em malha continua com corte no IFC".into(),
    );
    exigir(
        r0.paredes_da_malha.len() + r0.paredes_calculadas.len()
            == r1.paredes_da_malha.len() + r1.paredes_calculadas.len(),
        "a soma das paredes mudou".into(),
    );
    exigir(
        r0.tempo_malha.is_zero() && r0.vinculos_de_vaos.is_empty(),
        "a passada rodou desligada".into(),
    );
    if !(2015..=2027).contains(&r1.ano) {
        exigir(
            antes.raizes == depois.raizes && r1.tempo_malha.is_zero(),
            format!("mudou um projeto de {}, ano sem malha", r1.ano),
        );
    }
    problemas
}

/// O que tem que valer no modo padrão, que confere e só desenha pela malha as paredes contraditas.
fn conferir_padrao(antes: &Resumo, depois: &Resumo, r0: &Relatorio, r1: &Relatorio) -> Vec<String> {
    let mut problemas = conferir(antes, depois, r0, r1);
    let mut exigir = |vale: bool, texto: &str| {
        if !vale {
            problemas.push(format!("padrão: {texto}"));
        }
    };
    fn conjunto(ids: &[String]) -> BTreeSet<&str> {
        ids.iter().map(String::as_str).collect()
    }
    let calculadas = conjunto(&r1.paredes_calculadas);
    let da_malha = conjunto(&r1.paredes_da_malha);
    let com_motivo = |vale: fn(MotivoDeConferir) -> bool| -> BTreeSet<&str> {
        r1.paredes_a_conferir
            .iter()
            .filter(|p| vale(p.motivo))
            .map(|p| p.global_id.as_str())
            .collect()
    };
    let em_malha = com_motivo(|m| m == MotivoDeConferir::JaEmMalha);
    let a_conferir = com_motivo(|m| m != MotivoDeConferir::JaEmMalha);
    let contraditas = com_motivo(|m| m == MotivoDeConferir::AlturaOuEspessura);
    let trocadas: BTreeSet<&str> = &contraditas & &da_malha;

    let mudaram: BTreeSet<&str> = antes
        .raizes
        .iter()
        .filter(|(k, v)| {
            k.0 != "IFCPROPERTYSET"
                && !cita_paredes(&k.0)
                && depois.raizes.get(*k).is_some_and(|novo| novo != *v)
        })
        .map(|(k, _)| k.1.as_str())
        .collect();
    exigir(
        mudaram == trocadas,
        "mudou peça que não é parede contradita, ou uma dessas não mudou",
    );
    exigir(
        em_malha == conjunto(&r0.paredes_da_malha) && &em_malha | &trocadas == da_malha,
        "parede em malha que não veio da exportação nem é contradita, ou uma com o motivo trocado",
    );
    exigir(
        &conjunto(&r0.paredes_calculadas) - &trocadas == calculadas,
        "parede calculada que sumiu da lista sem ser contradita",
    );
    exigir(
        trocadas.is_subset(&conjunto(&r1.paredes_com_malha_divergente)),
        "parede contradita que não está entre as divergentes",
    );
    exigir(
        (&a_conferir - &trocadas).is_subset(&calculadas),
        "parede a conferir que não é calculada nem foi trocada",
    );
    exigir(
        a_conferir.len() + em_malha.len() == r1.paredes_a_conferir.len(),
        "parede a conferir repetida",
    );
    exigir(
        r1.paredes_a_conferir.iter().all(|p| {
            matches!(
                p.motivo,
                MotivoDeConferir::SemMalha | MotivoDeConferir::JaEmMalha
            ) == p.diferenca_mm.is_none()
        }),
        "diferença sem comparação, ou comparação sem diferença",
    );
    if r1.tempo_malha.is_zero() {
        exigir(
            a_conferir == calculadas,
            "sem a malha, toda parede calculada fica a conferir",
        );
    }
    problemas
}

/// Lê o arquivo nos três modos e compara os IFC. Roda no processo filho; devolve os problemas.
fn ler_e_comparar(n: usize, caminho: &Path) -> Vec<String> {
    let ler = |paredes: Paredes| {
        let opcoes = Opcoes {
            paredes,
            ..Opcoes::default()
        };
        let (resultado, medidas) = ler_medindo(caminho, &opcoes);
        let leitura = resultado.map_err(|e| vec![format!("não abriu ({e})")])?;
        let r = leitura.relatorio;
        let motivos = [
            MotivoDeConferir::AlturaOuEspessura,
            MotivoDeConferir::Comprimento,
            MotivoDeConferir::SemMalha,
            MotivoDeConferir::JaEmMalha,
        ]
        .map(|motivo| {
            r.paredes_a_conferir
                .iter()
                .filter(|p| p.motivo == motivo)
                .count()
        });
        println!(
            "arquivo {n}: {paredes:?}, ano {}, {medidas} (passada {:.1} s), IFC {:.0} MB; paredes: {} da malha ({} divergentes), {} calculadas, a conferir {} por altura ou espessura, {} por comprimento, {} sem malha e {} já em malha; {} vínculos; {} sinais de incompleto",
            r.ano,
            r.tempo_malha.as_secs_f64(),
            leitura.ifc.len() as f64 / MB,
            r.paredes_da_malha.len(),
            r.paredes_com_malha_divergente.len(),
            r.paredes_calculadas.len(),
            motivos[0],
            motivos[1],
            motivos[2],
            motivos[3],
            r.vinculos_de_vaos.len(),
            r.incompleto.len(),
        );
        Ok((resumir(leitura.ifc), r))
    };
    let lidos = ler(Paredes::CalculadaConferida).and_then(|padrao| {
        let pela_malha = ler(Paredes::PelaMalha)?;
        Ok((ler(Paredes::SoCalculada)?, padrao, pela_malha))
    });
    match lidos {
        Ok(((antes, r0), (padrao, rp), (depois, r1))) => {
            let [paredes, lajes] = mudancas(&antes, &depois);
            println!(
                "arquivo {n}: pela malha mudaram {paredes} paredes e {lajes} lajes; patamares calculados: {}",
                antes.patamares.len()
            );
            println!(
                "arquivo {n}: no padrão mudaram {} paredes; {} pavimentos",
                mudancas(&antes, &padrao)[0],
                padrao.pavimentos.len()
            );
            let mut problemas = conferir(&antes, &depois, &r0, &r1);
            problemas.extend(conferir_padrao(&antes, &padrao, &r0, &rp));
            problemas
        }
        Err(problemas) => problemas,
    }
}

/// Laje alterada só passa quando a biblioteca a calculou como patamar.
#[test]
fn laje_alterada_que_nao_e_de_patamar_reprova() {
    let gid = |n: usize| format!("{n:022}");
    // Uma laje com a origem da forma no conjunto dela, e outra laje que não muda.
    let ifc = |fonte: &str, forma: &str| {
        let [laje, conjunto, liga, outra] = [1, 2, 3, 4].map(gid);
        format!(
            "#1=IFCOWNERHISTORY($);\n\
             #2=IFCSLAB('{laje}',#1,'{forma}',$);\n\
             #3=IFCPROPERTYSINGLEVALUE('BodySource',$,IFCLABEL('{fonte}'),$);\n\
             #4=IFCPROPERTYSET('{conjunto}',#1,'P',$,(#3));\n\
             #5=IFCRELDEFINESBYPROPERTIES('{liga}',#1,$,$,(#2),#4);\n\
             #6=IFCSLAB('{outra}',#1,'igual',$);\n"
        )
        .into_bytes()
    };
    let desligada = Relatorio {
        ano: 2024,
        ..Relatorio::default()
    };
    let conferir_laje = |fonte: &str| {
        let antes = resumir(ifc(fonte, "calculada"));
        let depois = resumir(ifc("saved_graphics_mesh", "malha"));
        assert_eq!(mudancas(&antes, &depois), [0, 1]);
        conferir(&antes, &depois, &desligada, &desligada)
    };
    assert_eq!(
        conferir_laje("partition_landing_slab"),
        Vec::<String>::new()
    );
    let problemas = conferir_laje("partition_floor_sketch");
    assert_eq!(problemas.len(), 1, "{problemas:?}");
    assert!(problemas[0].contains("IFCSLAB"), "{problemas:?}");
}

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
fn com_a_malha_so_mudam_as_paredes_e_nenhum_vinculo_se_perde() {
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste da malha salva NÃO rodou.");
        return;
    };
    if let Some(n) = numero_do_filho() {
        return ser_filho(&pasta, n, ler_e_comparar);
    }
    let quantos = arquivos_rvt(&pasta).len();
    assert!(quantos > 0, "nenhum .rvt na pasta");
    let problemas = rodar_filhos(
        "com_a_malha_so_mudam_as_paredes_e_nenhum_vinculo_se_perde",
        quantos,
        3,
    );
    println!(
        "resumo: {quantos} arquivos, {} problema(s)",
        problemas.len()
    );
    assert!(problemas.is_empty(), "problemas: {problemas:#?}");
}
