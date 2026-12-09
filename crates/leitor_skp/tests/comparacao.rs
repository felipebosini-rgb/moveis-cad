//! Comparação entre a conversão direta (`ler_como_cena`) e o caminho antigo pelo GLB
//! (`ler_como_cena_pelo_glb`), nos fixtures da OpenSKP. Só com `OPENSKP_FIXTURES=<pasta>`; sem a
//! variável o teste avisa e passa.
//!
//! Para cada arquivo, compara: nós com malha; triângulos de frente (o direto, contra o total do GLB
//! menos o verso que a OpenSKP conta); chapas a candidatas (mesmo número e medidas iguais a ±0,1 mm,
//! pareadas em ordem); chapas com veio (quantidade e direção); triângulos com UV; e o tempo da
//! conversão. O relatório vai para `LEITOR_SKP_RELATORIO`, se definida.
//!
//! O teste **afirma** o que é inegociável: a conversão direta termina em `Ok` em todo arquivo em que
//! o GLB termina, nenhuma leitura cai em `FalhaInterna`, e o UV do direto não passa do GLB (a diferença
//! é a soma do UV herdado tirado com o UV do verso texturizado, que o direto não usa). Nos pares em que
//! os dois dão `Ok`, afirma também nós com malha iguais, frente + verso = total do GLB e medidas das
//! chapas iguais a ±0,1 mm. As demais diferenças (veio) são **relatadas**, e cada uma tem de ser
//! explicada no relatório.
//!
//! Nenhuma chapa dos fixtures passa pela regra do veio herdado (o relatório mostra quantas passam): a
//! regra é coberta pelos testes com `.skp` gerado em `gerados.rs`.

mod comum;

use std::cmp::Ordering;
use std::path::Path;
use std::time::Duration;

use comum::listar_skp;
use comum::medicao::{ContagemSkp, categoria, contagens_skp, esperar_leituras_terminarem, gravar};
use comum::opcoes_padrao;
use leitor_skp::{LeituraCena, Opcoes, ler_como_cena, ler_como_cena_pelo_glb};

/// Uma chapa: medidas (espessura, comprimento, largura) em mm, e a direção do veio, se houver.
type Chapa = ([f64; 3], Option<[f64; 3]>);

/// O que um caminho de conversão deu num arquivo.
struct Lado {
    contagem: ContagemSkp,
    triangulos_importador: u64,
    triangulos_com_uv: u64,
    chapas_com_veio: usize,
    /// Chapas ordenadas pelas medidas.
    chapas: Vec<Chapa>,
    /// Triângulos com material texturizado e sem UV (a regra do veio herdado tirou o UV).
    uv_herdado: u64,
    conversao: Option<Duration>,
}

fn lado(saida: &LeituraCena) -> Lado {
    let cena = &saida.cena;
    let r = &saida.leitura.relatorio;
    let mut chapas: Vec<Chapa> = Vec::new();
    for no in &cena.nos {
        let candidatas = no.candidata.iter().chain(
            no.corpos
                .iter()
                .filter_map(|corpo| corpo.candidata.as_ref()),
        );
        for c in candidatas {
            let medida = [c.espessura_mm, c.comprimento_mm, c.largura_mm];
            chapas.push((medida, c.veio.map(|v| v.direcao)));
        }
    }
    chapas.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    let uv_herdado = cena
        .malhas
        .iter()
        .flat_map(|m| m.triangulos.iter())
        .filter(|t| {
            t.uvs.is_none()
                && t.material
                    .and_then(|i| cena.materiais.get(i))
                    .is_some_and(|m| m.textura_cor_base.is_some())
        })
        .count() as u64;
    Lado {
        contagem: contagens_skp(cena),
        triangulos_importador: r.triangulos_importador,
        triangulos_com_uv: r.triangulos_importador_com_uv,
        chapas_com_veio: r.chapas_com_veio,
        chapas,
        uv_herdado,
        conversao: r.tempo_conversao,
    }
}

/// Maior diferença, em mm, entre as medidas das chapas pareadas em ordem; `None` se não há o mesmo
/// número de chapas.
fn diferenca_maxima(a: &[Chapa], b: &[Chapa]) -> Option<f64> {
    if a.len() != b.len() {
        return None;
    }
    Some(
        a.iter()
            .zip(b)
            .flat_map(|(x, y)| (0..3).map(move |i| (x.0[i] - y.0[i]).abs()))
            .fold(0.0, f64::max),
    )
}

/// Pares de chapas (em ordem) em que só um lado tem veio, ou a direção do veio difere (mais de
/// ~1 grau). Só faz sentido com o mesmo número de chapas.
fn veios_diferentes(a: &[Chapa], b: &[Chapa]) -> usize {
    a.iter()
        .zip(b)
        .filter(|(x, y)| match (x.1, y.1) {
            (None, None) => false,
            (Some(u), Some(v)) => {
                let cosseno = (u[0] * v[0] + u[1] * v[1] + u[2] * v[2]).abs();
                cosseno < 0.9998
            }
            _ => true,
        })
        .count()
}

struct Par {
    nome: String,
    tamanho: u64,
    direto: Result<Lado, &'static str>,
    glb: Result<Lado, &'static str>,
    /// Triângulos de verso, contados pela OpenSKP (iguais nos dois caminhos).
    verso: u64,
}

fn ler_par(caminho: &Path, nome: String, opcoes: &Opcoes) -> Par {
    let bytes = std::fs::read(caminho).unwrap_or_default();
    let tamanho = bytes.len() as u64;
    esperar_leituras_terminarem();
    let direto = ler_como_cena(bytes.clone(), opcoes);
    esperar_leituras_terminarem();
    let glb = ler_como_cena_pelo_glb(bytes, opcoes);
    let verso = match (&direto, &glb) {
        (Ok(saida), _) | (_, Ok(saida)) => saida.leitura.relatorio.triangulos_verso,
        _ => 0,
    };
    Par {
        nome,
        tamanho,
        direto: direto.as_ref().map(lado).map_err(categoria),
        glb: glb.as_ref().map(lado).map_err(categoria),
        verso,
    }
}

fn ms(d: Option<Duration>) -> String {
    d.map_or("-".into(), |d| format!("{:.1}", d.as_secs_f64() * 1000.0))
}

/// Os pares em que os dois caminhos deram `Ok`.
fn ambos(pares: &[Par]) -> Vec<(&Lado, &Lado)> {
    pares
        .iter()
        .filter_map(|p| match (&p.direto, &p.glb) {
            (Ok(a), Ok(b)) => Some((a, b)),
            _ => None,
        })
        .collect()
}

fn markdown(titulo: &str, pares: &[Par]) -> String {
    let mut s = format!("# {titulo}\n\n");
    s.push_str(
        "Cada linha é um arquivo lido pelos dois caminhos. `direto` é `ler_como_cena`; `GLB` é `ler_como_cena_pelo_glb`.\n\n",
    );
    s.push_str("| arquivo | KB | resultado direto | resultado GLB | nós com malha (direto / GLB) | frente direto + verso = GLB | chapas (direto / GLB) | chapas iguais ±0,1 mm | com veio (direto / GLB) | tri. com UV (direto / GLB) | UV do GLB − direto (herança / verso) | conversão ms (direto / GLB) |\n");
    s.push_str("|---|---:|---|---|---:|---|---:|---|---:|---:|---|---:|\n");
    for p in pares {
        let (d, g) = (p.direto.as_ref(), p.glb.as_ref());
        let resultado = |r: Result<&Lado, &&str>| match r {
            Ok(_) => "Ok".to_string(),
            Err(c) => c.to_string(),
        };
        let par = |f: &dyn Fn(&Lado) -> String| match (d, g) {
            (Ok(a), Ok(b)) => format!("{} / {}", f(a), f(b)),
            _ => "-".to_string(),
        };
        let frente = match (d, g) {
            (Ok(a), Ok(b)) => format!(
                "{} + {} = {} ({})",
                a.triangulos_importador,
                p.verso,
                b.triangulos_importador,
                if a.triangulos_importador + p.verso == b.triangulos_importador {
                    "sim"
                } else {
                    "NÃO"
                }
            ),
            _ => "-".into(),
        };
        let iguais = match (d, g) {
            (Ok(a), Ok(b)) => match diferenca_maxima(&a.chapas, &b.chapas) {
                Some(dif) => format!("sim (máx. {dif:.3} mm)"),
                None => format!("não ({} / {})", a.chapas.len(), b.chapas.len()),
            },
            _ => "-".into(),
        };
        let uv = match (d, g) {
            (Ok(a), Ok(b)) => {
                let dif = b.triangulos_com_uv as i64 - a.triangulos_com_uv as i64;
                format!(
                    "{dif} (herança {}, verso {})",
                    a.uv_herdado,
                    dif - a.uv_herdado as i64
                )
            }
            _ => "-".into(),
        };
        s.push_str(&format!(
            "| {} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            p.nome,
            p.tamanho as f64 / 1024.0,
            resultado(d),
            resultado(g),
            par(&|l| l.contagem.nos_com_malha.to_string()),
            frente,
            par(&|l| l.chapas.len().to_string()),
            iguais,
            par(&|l| l.chapas_com_veio.to_string()),
            par(&|l| l.triangulos_com_uv.to_string()),
            uv,
            par(&|l| ms(l.conversao)),
        ));
    }

    let ambos = ambos(pares);
    let n = ambos.len();
    let direto_ok = pares.iter().filter(|p| p.direto.is_ok()).count();
    let glb_ok = pares.iter().filter(|p| p.glb.is_ok()).count();
    let nos_iguais = ambos
        .iter()
        .filter(|(a, b)| a.contagem.nos_com_malha == b.contagem.nos_com_malha)
        .count();
    let frente_igual = pares
        .iter()
        .filter(|p| match (&p.direto, &p.glb) {
            (Ok(a), Ok(b)) => a.triangulos_importador + p.verso == b.triangulos_importador,
            _ => false,
        })
        .count();
    let chapas_iguais = ambos
        .iter()
        .filter(|(a, b)| diferenca_maxima(&a.chapas, &b.chapas).is_some_and(|d| d <= 0.1))
        .count();
    let veio_igual = ambos
        .iter()
        .filter(|(a, b)| a.chapas_com_veio == b.chapas_com_veio)
        .count();
    let veio_direcao_diferente: usize = ambos
        .iter()
        .filter(|(a, b)| a.chapas.len() == b.chapas.len())
        .map(|(a, b)| veios_diferentes(&a.chapas, &b.chapas))
        .sum();
    let uv_herdado: u64 = ambos.iter().map(|(a, _)| a.uv_herdado).sum();
    let t_direto: Duration = ambos.iter().filter_map(|(a, _)| a.conversao).sum();
    let t_glb: Duration = ambos.iter().filter_map(|(_, b)| b.conversao).sum();
    s.push_str(&format!(
        "\n## Resumo\n\n- Lidos como cena: direto {direto_ok}, GLB {glb_ok}, nos dois {n}.\n- Nós com malha iguais nos dois caminhos: {nos_iguais} de {n}.\n- Frente (direto) + verso = total do GLB: {frente_igual} de {n}.\n- Chapas em mesmo número e com medidas iguais a ±0,1 mm: {chapas_iguais} de {n}.\n- Chapas com veio em mesma quantidade: {veio_igual} de {n}; pares de chapas com veio de direção diferente (mais de ~1 grau, ou só um lado com veio): {veio_direcao_diferente}.\n- UV herdado tirado pela regra do veio (triângulos texturizados sem UV no direto): {uv_herdado}.\n- Tempo total da conversão nos arquivos lidos pelos dois: direto {:.1} ms, GLB {:.1} ms.\n",
        t_direto.as_secs_f64() * 1000.0,
        t_glb.as_secs_f64() * 1000.0,
    ));
    s
}

#[test]
fn direto_e_glb_nos_fixtures_da_openskp() {
    let Some(pasta) = std::env::var_os("OPENSKP_FIXTURES") else {
        eprintln!("aviso: OPENSKP_FIXTURES não definida; comparação direta x GLB pulada");
        return;
    };
    let arquivos = listar_skp(Path::new(&pasta));
    assert!(!arquivos.is_empty(), "nenhum .skp em OPENSKP_FIXTURES");

    let opcoes = opcoes_padrao();
    let pares: Vec<Par> = arquivos
        .iter()
        .map(|caminho| {
            let nome = caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            ler_par(caminho, nome, &opcoes)
        })
        .collect();

    let texto = markdown("Comparação direta x GLB (fixtures da OpenSKP)", &pares);
    if let Some(destino) = std::env::var_os("LEITOR_SKP_RELATORIO") {
        gravar(Path::new(&destino), &texto);
    }
    eprintln!("{texto}");

    let panicos: Vec<&str> = pares
        .iter()
        .filter(|p| p.direto.as_ref().err() == Some(&"falha interna (panic)"))
        .map(|p| p.nome.as_str())
        .collect();
    assert!(panicos.is_empty(), "panic na conversão direta: {panicos:?}");

    let so_glb: Vec<&str> = pares
        .iter()
        .filter(|p| p.direto.is_err() && p.glb.is_ok())
        .map(|p| p.nome.as_str())
        .collect();
    assert!(
        so_glb.is_empty(),
        "arquivos que o GLB converte e a conversão direta não: {so_glb:?}"
    );

    // Nos pares Ok/Ok: nós com malha iguais, frente + verso = GLB e chapas iguais a ±0,1 mm.
    for p in &pares {
        if let (Ok(a), Ok(b)) = (&p.direto, &p.glb) {
            assert_eq!(
                a.contagem.nos_com_malha, b.contagem.nos_com_malha,
                "{}: nós com malha diferem do GLB",
                p.nome
            );
            assert_eq!(
                a.triangulos_importador + p.verso,
                b.triangulos_importador,
                "{}: frente do direto + verso não é o total do GLB",
                p.nome
            );
            match diferenca_maxima(&a.chapas, &b.chapas) {
                Some(dif) => assert!(dif <= 0.1, "{}: chapas diferem {dif} mm do GLB", p.nome),
                None => panic!(
                    "{}: número de chapas diferente ({} direto, {} GLB)",
                    p.nome,
                    a.chapas.len(),
                    b.chapas.len()
                ),
            }
        }
    }

    // O UV do GLB nunca fica abaixo do direto: a diferença é o UV herdado tirado mais o UV do verso
    // texturizado, que o direto não usa. Esse verso não pode passar do verso total da OpenSKP.
    for p in &pares {
        if let (Ok(a), Ok(b)) = (&p.direto, &p.glb) {
            let dif = b.triangulos_com_uv as i64 - a.triangulos_com_uv as i64;
            assert!(dif >= 0, "{}: o direto tem mais UV que o GLB", p.nome);
            let verso_texturizado = dif - a.uv_herdado as i64;
            assert!(
                verso_texturizado >= 0 && verso_texturizado as u64 <= p.verso,
                "{}: UV de verso {verso_texturizado} fora do verso total {}",
                p.nome,
                p.verso
            );
        }
    }
}
