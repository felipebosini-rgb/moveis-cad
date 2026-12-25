//! Compara um IFC de teste com o IFC de referência (exportado pelo Revit do mesmo arquivo). Uso:
//!
//! `comparar <teste.ifc|teste.rvt> <referencia.ifc> [aproximados.txt] [--formato texto|json]
//! [--paredes conferida|malha|calculada]`
//!
//! Com `.rvt` no primeiro argumento (sem diferenciar maiúsculas), o arquivo é lido pelo `leitor_rvt`
//! e o IFC gerado é o teste. A lista de aproximados vem do próprio relatório da leitura, então
//! `aproximados.txt` não é aceito junto com `.rvt`. O topo da saída (e o objeto `leitura_rvt` do JSON)
//! traz o ano, a confiança declarada, as contagens, as fontes, os sinais de leitura incompleta e o
//! tempo da leitura.
//!
//! `--paredes` escolhe de onde sai a forma das paredes do `.rvt` ([`Paredes`]): `conferida` (o padrão do
//! leitor: contorno calculado, conferido pela malha salva), `malha` ou `calculada` (sem conferir). Com
//! `conferida`, a saída diz quantas das paredes erradas pela medida antiga a lista "a conferir" aponta, e
//! quantas certas ela aponta à toa (objeto `conferencia` do JSON).
//!
//! As paredes são aprovadas pela medida "mesmo espaço" (seção própria da saída, objeto `mesmo_espaco` do
//! JSON). A medida antiga, parede por parede, sai como informação.
//!
//! `aproximados.txt` tem um GlobalId do teste por linha. Código de saída: 0 aprovado, 1 reprovado,
//! 2 erro de uso, de leitura ou de comparação. Os nomes dos arquivos não entram na saída.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use leitor_ifc::{Conversao, Leitura, Opcoes, OpcoesConversao, converter, ler_arquivo, ler_bytes};
use leitor_rvt::comparacao::{LISTA_MAXIMA, Lado, Resultado, Tolerancias, comparar};
use leitor_rvt::mesmo_espaco::TOLERANCIA_MM;
use leitor_rvt::{Confianca, MotivoDeConferir, ParedeAConferir, Paredes};

const USO: &str = "uso: comparar <teste.ifc|teste.rvt> <referencia.ifc> [aproximados.txt] [--formato texto|json] [--paredes conferida|malha|calculada]";

fn main() -> ExitCode {
    match executar() {
        Ok(aprovado) => {
            if aprovado {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(msg) => {
            eprintln!("comparar: {msg}");
            ExitCode::from(2)
        }
    }
}

fn executar() -> Result<bool, String> {
    let mut posicionais = Vec::new();
    let mut formato = "texto".to_string();
    let mut paredes = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--formato" {
            formato = args.next().ok_or(USO)?;
        } else if a == "--paredes" {
            paredes = Some(match args.next().as_deref() {
                Some("conferida") => Paredes::CalculadaConferida,
                Some("malha") => Paredes::PelaMalha,
                Some("calculada") => Paredes::SoCalculada,
                _ => return Err(USO.to_string()),
            });
        } else {
            posicionais.push(a);
        }
    }
    if !(2..=3).contains(&posicionais.len()) || !matches!(formato.as_str(), "texto" | "json") {
        return Err(USO.to_string());
    }

    let rvt = e_rvt(&posicionais[0]);
    if rvt && posicionais.len() == 3 {
        return Err(
            "com .rvt a lista de aproximados vem do próprio arquivo: tire o aproximados.txt"
                .to_string(),
        );
    }

    if !rvt && paredes.is_some() {
        return Err("--paredes só vale quando o teste é um .rvt".to_string());
    }

    let (leitura_teste, conversao_teste, info_rvt) = if rvt {
        let (leitura, info) = ler_rvt(&posicionais[0], paredes.unwrap_or_default())?;
        let conversao = converter_leitura(&leitura)?;
        (leitura, conversao, Some(info))
    } else {
        let (leitura, conversao) = ler_e_converter(&posicionais[0])?;
        (leitura, conversao, None)
    };

    let aproximados = match (&info_rvt, posicionais.get(2)) {
        (Some(info), _) => info.aproximados.clone(),
        (None, Some(caminho)) => ler_aproximados(caminho)?,
        (None, None) => BTreeSet::new(),
    };

    let (leitura_ref, conversao_ref) = ler_e_converter(&posicionais[1])?;
    let resultado = comparar(
        Lado {
            leitura: &leitura_teste,
            conversao: &conversao_teste,
        },
        Lado {
            leitura: &leitura_ref,
            conversao: &conversao_ref,
        },
        &aproximados,
        &Tolerancias::default(),
    )
    .map_err(|e| format!("comparação: {e}"))?;

    let motivos = resultado.reprovacoes();
    let saida = if formato == "json" {
        json(&resultado, &motivos, info_rvt.as_ref())
    } else {
        texto(&resultado, &motivos, info_rvt.as_ref())
    };
    print!("{saida}");
    Ok(motivos.is_empty())
}

fn ler_aproximados(caminho: &str) -> Result<BTreeSet<String>, String> {
    let conteudo = std::fs::read_to_string(caminho)
        .map_err(|e| format!("lista de aproximados ilegível: {}", e.kind()))?;
    Ok(conteudo
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

/// Opções do `leitor_ifc` nas duas pontas. Uma comparação por vez, sem vaga de leitura: a trava do
/// programa protege o programa, não esta ferramenta.
fn opcoes_ifc() -> Opcoes {
    Opcoes {
        gerar_geometria: true,
        leituras_simultaneas_maximas: usize::MAX,
        ..Opcoes::default()
    }
}

fn converter_leitura(leitura: &Leitura) -> Result<Conversao, String> {
    converter(
        leitura,
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .map_err(|e| format!("conversão: {e}"))
}

fn ler_e_converter(caminho: &str) -> Result<(Leitura, Conversao), String> {
    let leitura = ler_arquivo(caminho, &opcoes_ifc()).map_err(|e| format!("leitura: {e}"))?;
    let conversao = converter_leitura(&leitura)?;
    Ok((leitura, conversao))
}

/// Extensão `.rvt`, sem diferenciar maiúsculas.
fn e_rvt(caminho: &str) -> bool {
    Path::new(caminho)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("rvt"))
}

/// O que a leitura do `.rvt` encontrou, para o topo da saída. Não guarda nome de arquivo.
struct InfoRvt {
    ano: u32,
    confianca: Confianca,
    elementos: usize,
    elementos_com_forma: usize,
    niveis: usize,
    /// Todos os aproximados do relatório.
    aproximados_total: usize,
    /// GlobalIds dos aproximados (os vazios ficam de fora): a lista da comparação.
    aproximados: BTreeSet<String>,
    /// Elementos por origem de forma (`BodySource`).
    fontes: BTreeMap<String, usize>,
    /// Sinais, em português, de que o modelo pode estar incompleto (`Relatorio::incompleto`).
    incompleto: Vec<String>,
    /// De onde saiu a forma das paredes.
    paredes: Paredes,
    /// Paredes desenhadas pela malha salva, com contorno calculado, e desenhadas com malha que difere do
    /// cálculo.
    paredes_malha: [usize; 3],
    /// Paredes que o leitor manda conferir.
    a_conferir: Vec<ParedeAConferir>,
    tempo_total: Duration,
}

/// Lê o `.rvt` com o `leitor_rvt` e confere o IFC gerado pelo `leitor_ifc`, com as mesmas opções do IFC.
fn ler_rvt(caminho: &str, paredes: Paredes) -> Result<(Leitura, InfoRvt), String> {
    let opcoes = leitor_rvt::Opcoes {
        paredes,
        ..leitor_rvt::Opcoes::default()
    };
    let lido =
        leitor_rvt::ler_arquivo(caminho, &opcoes).map_err(|e| format!("leitura do Revit: {e}"))?;
    let r = &lido.relatorio;
    let info = InfoRvt {
        ano: r.ano,
        confianca: r.confianca,
        elementos: r.elementos,
        elementos_com_forma: r.elementos_com_forma,
        niveis: r.niveis,
        aproximados_total: r.aproximados.len(),
        aproximados: r
            .aproximados
            .iter()
            .filter(|a| !a.global_id.is_empty())
            .map(|a| a.global_id.clone())
            .collect(),
        fontes: r.fontes.clone(),
        incompleto: r.incompleto.clone(),
        paredes_malha: [
            r.paredes_da_malha.len(),
            r.paredes_calculadas.len(),
            r.paredes_com_malha_divergente.len(),
        ],
        paredes,
        a_conferir: r.paredes_a_conferir.clone(),
        tempo_total: r.tempo_total,
    };
    let leitura =
        ler_bytes(lido.ifc, &opcoes_ifc()).map_err(|e| format!("leitura do IFC gerado: {e}"))?;
    Ok((leitura, info))
}

fn confianca_txt(c: Confianca) -> &'static str {
    match c {
        Confianca::Parcial => "parcial",
        Confianca::Experimental => "experimental",
    }
}

/// O nome do modo na linha de comando.
fn paredes_txt(p: Paredes) -> &'static str {
    match p {
        Paredes::CalculadaConferida => "conferida",
        Paredes::PelaMalha => "malha",
        Paredes::SoCalculada => "calculada",
    }
}

/// Quantas paredes a conferir há por motivo.
fn a_conferir_por_motivo(info: &InfoRvt) -> BTreeMap<String, usize> {
    let mut por_motivo = BTreeMap::new();
    for parede in &info.a_conferir {
        *por_motivo
            .entry(parede.motivo.texto().to_string())
            .or_default() += 1;
    }
    por_motivo
}

/// O que a lista "a conferir" vale contra a referência, pela medida antiga.
struct Conferencia {
    /// Por motivo: quantas paredes a lista aponta e, dessas, quantas estão mesmo erradas.
    por_motivo: BTreeMap<MotivoDeConferir, [usize; 2]>,
    /// Todas as paredes erradas, apontadas ou não.
    erradas: usize,
}

impl Conferencia {
    /// Apontadas, e dessas as erradas, somando só os motivos que `vale` aceita.
    fn soma(&self, vale: impl Fn(MotivoDeConferir) -> bool) -> [usize; 2] {
        self.por_motivo
            .iter()
            .filter(|(motivo, _)| vale(**motivo))
            .fold([0; 2], |soma, (_, n)| [soma[0] + n[0], soma[1] + n[1]])
    }

    /// Só as paredes que a malha salva contradiz: nas outras não houve comparação.
    fn contraditas(&self) -> [usize; 2] {
        self.soma(|m| !matches!(m, MotivoDeConferir::SemMalha | MotivoDeConferir::JaEmMalha))
    }
}

/// `None` quando o leitor não conferiu as paredes, ou quando a lista de erros foi cortada em
/// [`LISTA_MAXIMA`] e a conta sairia errada.
fn conferencia(r: &Resultado, info: &InfoRvt) -> Option<Conferencia> {
    let completa = r.erros_silenciosos.len() == r.erros_silenciosos_total;
    if info.paredes != Paredes::CalculadaConferida || !completa {
        return None;
    }
    let erradas: BTreeSet<&str> = r
        .erros_silenciosos
        .iter()
        .filter(|e| e.classe == "parede")
        .map(|e| e.guid.as_str())
        .collect();
    let mut por_motivo: BTreeMap<MotivoDeConferir, [usize; 2]> = BTreeMap::new();
    for parede in info.a_conferir.iter().filter(|p| !p.global_id.is_empty()) {
        let [apontadas, certas] = por_motivo.entry(parede.motivo).or_default();
        *apontadas += 1;
        *certas += usize::from(erradas.contains(parede.global_id.as_str()));
    }
    Some(Conferencia {
        por_motivo,
        erradas: erradas.len(),
    })
}

/// Topo da saída de texto, quando o teste veio de um `.rvt`.
fn texto_rvt(s: &mut String, info: &InfoRvt) {
    let _ = writeln!(
        s,
        "Leitura do Revit: ano {}, confiança {} (declarada pela biblioteca)",
        info.ano,
        confianca_txt(info.confianca)
    );
    let _ = writeln!(
        s,
        "  elementos {} ({} com forma), níveis {}",
        info.elementos, info.elementos_com_forma, info.niveis
    );
    let _ = writeln!(
        s,
        "  aproximados {} ({} com GlobalId, usados na comparação)",
        info.aproximados_total,
        info.aproximados.len()
    );
    let _ = writeln!(s, "  fontes: {}", motivos_txt(&info.fontes));
    if info.incompleto.is_empty() {
        let _ = writeln!(s, "  sinais de leitura incompleta: nenhum");
    }
    for sinal in &info.incompleto {
        let _ = writeln!(s, "  sinal de leitura incompleta: {sinal}");
    }
    let [da_malha, calculadas, divergentes] = info.paredes_malha;
    let _ = writeln!(
        s,
        "  paredes (modo {}): {da_malha} pela malha salva (comprimento a conferir; a malha difere do \
         cálculo em {divergentes}), {calculadas} com contorno calculado",
        paredes_txt(info.paredes)
    );
    if info.paredes == Paredes::CalculadaConferida {
        let _ = writeln!(
            s,
            "  paredes a conferir: {} ({})",
            info.a_conferir.len(),
            motivos_txt(&a_conferir_por_motivo(info))
        );
    }
    let _ = writeln!(s, "  tempo total: {} ms", info.tempo_total.as_millis());
    let _ = writeln!(s);
}

/// Número opcional para a tabela: `-` quando o pavimento não existe daquele lado.
fn opt(v: Option<f64>) -> String {
    v.map_or("-".to_string(), |x| format!("{x:.1}"))
}

/// Contagem por motivo, em uma linha: `nenhuma` quando vazia.
fn motivos_txt(m: &BTreeMap<String, usize>) -> String {
    if m.is_empty() {
        return "nenhuma".to_string();
    }
    m.iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Paredes pelo espaço que ocupam: a medida que aprova ou reprova.
fn texto_mesmo_espaco(s: &mut String, r: &Resultado, rvt: Option<&InfoRvt>) {
    let m = &r.mesmo_espaco;
    let _ = writeln!(
        s,
        "\nParedes no mesmo espaço: {} de {} ({}); referência {}, teste {}, a mais {}",
        m.certas,
        m.total(),
        m.percentual()
            .map_or("-".to_string(), |p| format!("{p:.1}%")),
        m.referencia,
        m.teste,
        m.a_mais
    );
    let _ = writeln!(
        s,
        "  das certas, {} com a caixa diferente: o comprimento da parede sozinha não serve de medida; maior \
         diferença de envelope entre as certas {} mm",
        m.certas_com_outra_caixa,
        opt(m.maior_envelope_certas_mm)
    );
    let _ = writeln!(
        s,
        "  sobrepostas a outro elemento da referência (fora das certas): {}",
        m.sobrepostas_a_outro_elemento
    );
    let _ = writeln!(
        s,
        "  malhas abertas, recusadas (teste / referência): {} / {}",
        m.malhas_abertas_teste, m.malhas_abertas_referencia
    );
    let _ = writeln!(
        s,
        "  paredes finas, de até {TOLERANCIA_MM:.0} mm, decididas pela caixa (teste / referência): {} / {}",
        m.finas_teste, m.finas_referencia
    );
    let _ = writeln!(
        s,
        "  pares de paredes sobrepostas (teste / referência): {} / {}",
        m.sobreposicoes_teste, m.sobreposicoes_referencia
    );
    let motivos: BTreeMap<String, usize> = m
        .por_motivo()
        .into_iter()
        .map(|(k, n)| (k.texto().to_string(), n))
        .collect();
    let _ = writeln!(
        s,
        "  erradas: {} ({}); maior trecho {:.0} mm; maior diferença de envelope {} mm (lista até {LISTA_MAXIMA})",
        m.erradas.len(),
        motivos_txt(&motivos),
        m.maior_comprimento_mm(),
        opt(m.maior_envelope_mm())
    );
    for e in m.erradas.iter().take(LISTA_MAXIMA) {
        let elementos = if e.elementos.is_empty() {
            String::new()
        } else {
            let nomes: Vec<&str> = e.elementos.iter().map(String::as_str).collect();
            format!(" | dentro de {}", nomes.join(", "))
        };
        let altura = e.base_topo_mm.map_or(String::new(), |[base, topo]| {
            format!(" | base {base:+.1} | topo {topo:+.1}")
        });
        let _ = writeln!(
            s,
            "  {} | {} | trecho {:.0} | largura {} | envelope {}{altura}{elementos}",
            e.guid,
            e.motivo.texto(),
            e.comprimento_mm,
            opt(e.largura_mm),
            opt(e.envelope_mm)
        );
    }
    if let Some(g) = r.grupos.first() {
        let silenciosos = r.erros_por_classe.get(g.nome).copied().unwrap_or(0);
        let _ = writeln!(
            s,
            "  medida antiga, parede por parede (informação, não reprova): {} de {} casadas, {} delas fora de {} mm, {silenciosos} erro(s) silencioso(s)",
            g.casados, g.referencia, g.fora_envelope, r.envelope_mm
        );
    }
    if let Some(c) = rvt.and_then(|info| conferencia(r, info)) {
        for (quais, [apontadas, erradas]) in [
            ("as que a malha contradiz", c.contraditas()),
            (
                "essas mais as já em malha",
                c.soma(|m| m != MotivoDeConferir::SemMalha),
            ),
            ("a lista inteira", c.soma(|_| true)),
        ] {
            let _ = writeln!(
                s,
                "  lista \"a conferir\", {quais}: aponta {erradas} das {} paredes erradas pela medida antiga, e {} certa(s) à toa",
                c.erradas,
                apontadas - erradas
            );
        }
    }
    for p in rvt
        .iter()
        .flat_map(|info| &info.a_conferir)
        .take(LISTA_MAXIMA)
    {
        let mm = p.diferenca_mm.map_or("-".to_string(), |mm| mm.to_string());
        let _ = writeln!(
            s,
            "  a conferir: {} | {mm} mm | {}",
            p.global_id,
            p.motivo.texto()
        );
    }
}

fn texto(r: &Resultado, motivos: &[String], rvt: Option<&InfoRvt>) -> String {
    let tol = Tolerancias::default().envelope;
    let mut s = String::new();
    if let Some(info) = rvt {
        texto_rvt(&mut s, info);
    }
    let _ = writeln!(
        s,
        "Resultado: {}",
        if motivos.is_empty() {
            "APROVADO"
        } else {
            "REPROVADO"
        }
    );
    for m in motivos {
        let _ = writeln!(s, "  - {m}");
    }
    for a in &r.avisos {
        let _ = writeln!(s, "  aviso: {a}");
    }

    let _ = writeln!(s, "\nClasses medidas (referência é o denominador):");
    let _ = writeln!(
        s,
        "{:<10}{:>6}{:>7}{:>9}{:>8}{:>8}{:>10}  motivos",
        "classe", "ref", "teste", "casados", "%", "a_mais", "sem_forma"
    );
    for g in &r.grupos {
        let pct = if g.referencia == 0 {
            0.0
        } else {
            100.0 * g.casados as f64 / g.referencia as f64
        };
        let motivos_txt = g
            .nao_casados
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(
            s,
            "{:<10}{:>6}{:>7}{:>9}{:>7.1}%{:>8}{:>10}  {}",
            g.nome,
            g.referencia,
            g.teste,
            g.casados,
            pct,
            g.a_mais,
            g.referencia_sem_forma,
            motivos_txt
        );
    }

    texto_mesmo_espaco(&mut s, r, rvt);

    let _ = writeln!(s, "\nContagem por tipo IFC (teste / referência):");
    for (k, (t, rf)) in &r.contagens {
        let _ = writeln!(s, "  {k:<32}{t:>8}{rf:>8}");
    }

    let _ = writeln!(
        s,
        "\nPavimentos (mm; cota pelo placement e atributo Elevation):"
    );
    if r.pavimentos_divergentes.is_empty() {
        let _ = writeln!(s, "  todos batem (cota dentro da tolerância)");
    }
    for p in &r.pavimentos_divergentes {
        let _ = writeln!(s, "  - {p}");
    }
    let _ = writeln!(
        s,
        "  tabela (placement teste / referência | Elevation teste / referência):"
    );
    for l in &r.pavimentos_tabela {
        let _ = writeln!(
            s,
            "  {:<20} placement {} / {} | Elevation {} / {}",
            l.nome,
            opt(l.cota_teste),
            opt(l.cota_referencia),
            opt(l.atributo_teste),
            opt(l.atributo_referencia)
        );
    }
    let _ = writeln!(
        s,
        "  atributo: batem {} de {}",
        r.atributos_elevacao.batem, r.atributos_elevacao.de
    );

    let _ = writeln!(
        s,
        "\nErros silenciosos: {}, {} fora de parede, que reprovam (lista até {LISTA_MAXIMA})",
        r.erros_silenciosos_total,
        r.erros_silenciosos_que_reprovam()
    );
    for (classe, n) in &r.erros_por_classe {
        let _ = writeln!(s, "  {classe}: {n}");
    }
    let _ = writeln!(
        s,
        "Casados fora de {tol:.0} mm, por classe (marcados como aproximados à parte):"
    );
    for g in &r.grupos {
        let _ = writeln!(
            s,
            "  {:<10} {} de {} casados fora de {tol:.0} mm | aproximados {} de {} | não marcados {} de {}",
            g.nome,
            g.fora_envelope,
            g.casados,
            g.fora_envelope_aproximados,
            g.casados_aproximados,
            g.fora_envelope - g.fora_envelope_aproximados,
            g.casados - g.casados_aproximados
        );
    }
    let _ = writeln!(s, "Erros silenciosos por BodySource do teste:");
    if r.erros_silenciosos_por_fonte.is_empty() {
        let _ = writeln!(s, "  nenhum");
    }
    for (fonte, n) in &r.erros_silenciosos_por_fonte {
        let _ = writeln!(s, "  {fonte}: {n}");
    }
    for e in &r.erros_silenciosos {
        let _ = writeln!(s, "  {} | {} | {}", e.guid, e.classe, e.motivo);
    }

    let _ = writeln!(
        s,
        "\nAusentes da referência (Ausente e SemForma): {} (lista até {LISTA_MAXIMA})",
        r.ausentes_total
    );
    for (classe, guid, motivo) in &r.ausentes {
        let _ = writeln!(s, "  {classe} | {guid} | {motivo}");
    }

    let a = &r.aproximados;
    let _ = writeln!(
        s,
        "\nAproximados: {} na lista, {} casados dentro de 5 mm, {} sem par",
        a.total, a.casados_ate_5mm, a.sem_par
    );

    let d = &r.distribuicao;
    let _ = writeln!(
        s,
        "\nEnvelope dos casados (mm): até 1: {}, 1 a 5: {}, 5 a 10: {}, 10 a 50: {}, acima de 50: {}; máximo {:.4}; mediana {}",
        d.ate_1,
        d.de_1_a_5,
        d.de_5_a_10,
        d.de_10_a_50,
        d.acima_de_50,
        d.maximo,
        d.mediana.map_or("-".to_string(), |m| format!("{m:.4}"))
    );

    let p = &r.paredes;
    let _ = writeln!(
        s,
        "\nParedes nativas: nas duas {}, só no teste {}, só na referência {}, malha nos dois {}, fora de tolerância {}",
        p.nas_dois, p.so_teste, p.so_referencia, p.malha_nos_dois, p.fora_de_tolerancia
    );
    let _ = writeln!(
        s,
        "Paredes fora do nativo, por motivo do conversor (teste): {}",
        motivos_txt(&p.pendentes_teste)
    );
    let _ = writeln!(
        s,
        "Paredes fora do nativo, por motivo do conversor (referência): {}",
        motivos_txt(&p.pendentes_referencia)
    );
    for dp in p.diferencas.iter().take(LISTA_MAXIMA) {
        let _ = writeln!(
            s,
            "  {} | comprimento {:.3} | espessura {:.3} | altura {:.3} | eixo {:.3}",
            dp.id, dp.comprimento, dp.espessura, dp.altura, dp.eixo
        );
    }
    s
}

fn json_str(t: &str) -> String {
    let mut s = String::from("\"");
    for c in t.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", c as u32);
            }
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

fn lista<I: Iterator<Item = String>>(itens: I) -> String {
    itens.collect::<Vec<_>>().join(",")
}

/// Número opcional em JSON: `null` quando ausente.
fn opt_json(v: Option<f64>) -> String {
    v.map_or("null".to_string(), |x| x.to_string())
}

/// Contagem por chave em JSON objeto.
fn mapa_json(m: &BTreeMap<String, usize>) -> String {
    format!(
        "{{{}}}",
        lista(m.iter().map(|(k, v)| format!("{}:{v}", json_str(k))))
    )
}

/// Objeto `leitura_rvt` do JSON; `null` quando o teste é um IFC.
fn json_rvt(info: Option<&InfoRvt>) -> String {
    let Some(i) = info else {
        return "null".to_string();
    };
    format!(
        "{{\"ano\":{},\"confianca\":{},\"elementos\":{},\"elementos_com_forma\":{},\"niveis\":{},\"aproximados\":{},\"aproximados_com_guid\":{},\"fontes\":{},\"paredes_malha\":{},\"paredes_calculadas\":{},\"paredes_divergentes\":{},\"modo_paredes\":{},\"paredes_a_conferir\":{},\"tempo_total_ms\":{},\"incompleto\":[{}]}}",
        i.ano,
        json_str(confianca_txt(i.confianca)),
        i.elementos,
        i.elementos_com_forma,
        i.niveis,
        i.aproximados_total,
        i.aproximados.len(),
        mapa_json(&i.fontes),
        i.paredes_malha[0],
        i.paredes_malha[1],
        i.paredes_malha[2],
        json_str(paredes_txt(i.paredes)),
        mapa_json(&a_conferir_por_motivo(i)),
        i.tempo_total.as_millis(),
        lista(i.incompleto.iter().map(|s| json_str(s)))
    )
}

/// Objeto `conferencia` do JSON; `null` quando não houve conferência a medir.
fn json_conferencia(r: &Resultado, info: Option<&InfoRvt>) -> String {
    info.and_then(|i| conferencia(r, i))
        .map_or("null".to_string(), |c| {
            let [apontadas, apontadas_erradas] = c.contraditas();
            let por_motivo = lista(c.por_motivo.iter().map(|(motivo, [apontadas, erradas])| {
                format!(
                    "{}:{{\"apontadas\":{apontadas},\"apontadas_erradas\":{erradas}}}",
                    json_str(motivo.texto())
                )
            }));
            format!(
                "{{\"apontadas\":{apontadas},\"apontadas_erradas\":{apontadas_erradas},\"erradas\":{},\"por_motivo\":{{{por_motivo}}}}}",
                c.erradas
            )
        })
}

/// Objeto `mesmo_espaco` do JSON.
fn json_mesmo_espaco(r: &Resultado) -> String {
    let m = &r.mesmo_espaco;
    let motivos: BTreeMap<String, usize> = m
        .por_motivo()
        .into_iter()
        .map(|(k, n)| (k.texto().to_string(), n))
        .collect();
    let erradas = lista(m.erradas.iter().take(LISTA_MAXIMA).map(|e| {
        format!(
            "{{\"guid\":{},\"motivo\":{},\"comprimento\":{},\"largura\":{},\"envelope\":{},\"base\":{},\"topo\":{},\"elementos\":[{}]}}",
            json_str(&e.guid),
            json_str(e.motivo.texto()),
            e.comprimento_mm,
            opt_json(e.largura_mm),
            opt_json(e.envelope_mm),
            opt_json(e.base_topo_mm.map(|d| d[0])),
            opt_json(e.base_topo_mm.map(|d| d[1])),
            lista(e.elementos.iter().map(|c| json_str(c)))
        )
    }));
    format!(
        "{{\"certas\":{},\"total\":{},\"percentual\":{},\"referencia\":{},\"teste\":{},\"a_mais\":{},\"certas_com_outra_caixa\":{},\"maior_envelope_certas\":{},\"sobrepostas_a_outro_elemento\":{},\"malhas_abertas_teste\":{},\"malhas_abertas_referencia\":{},\"finas_teste\":{},\"finas_referencia\":{},\"sobreposicoes_teste\":{},\"sobreposicoes_referencia\":{},\"por_motivo\":{},\"maior_comprimento\":{},\"maior_envelope\":{},\"erradas_total\":{},\"erradas\":[{erradas}]}}",
        m.certas,
        m.total(),
        opt_json(m.percentual()),
        m.referencia,
        m.teste,
        m.a_mais,
        m.certas_com_outra_caixa,
        opt_json(m.maior_envelope_certas_mm),
        m.sobrepostas_a_outro_elemento,
        m.malhas_abertas_teste,
        m.malhas_abertas_referencia,
        m.finas_teste,
        m.finas_referencia,
        m.sobreposicoes_teste,
        m.sobreposicoes_referencia,
        mapa_json(&motivos),
        m.maior_comprimento_mm(),
        opt_json(m.maior_envelope_mm()),
        m.erradas.len()
    )
}

fn json(r: &Resultado, motivos: &[String], info_rvt: Option<&InfoRvt>) -> String {
    let rvt = json_rvt(info_rvt);
    let grupos = lista(r.grupos.iter().map(|g| {
        let nc = lista(
            g.nao_casados
                .iter()
                .map(|(k, v)| format!("{}:{v}", json_str(k))),
        );
        format!(
            "{{\"nome\":{},\"referencia\":{},\"teste\":{},\"casados\":{},\"casados_aproximados\":{},\"fora_envelope\":{},\"fora_envelope_aproximados\":{},\"a_mais\":{},\"referencia_sem_forma\":{},\"teste_sem_forma\":{},\"nao_casados\":{{{nc}}}}}",
            json_str(g.nome),
            g.referencia,
            g.teste,
            g.casados,
            g.casados_aproximados,
            g.fora_envelope,
            g.fora_envelope_aproximados,
            g.a_mais,
            g.referencia_sem_forma,
            g.teste_sem_forma
        )
    }));
    let erros = lista(r.erros_silenciosos.iter().map(|e| {
        format!(
            "{{\"guid\":{},\"classe\":{},\"motivo\":{}}}",
            json_str(&e.guid),
            json_str(e.classe),
            json_str(&e.motivo)
        )
    }));
    let ausentes = lista(r.ausentes.iter().map(|(classe, guid, motivo)| {
        format!(
            "{{\"classe\":{},\"guid\":{},\"motivo\":{}}}",
            json_str(classe),
            json_str(guid),
            json_str(motivo)
        )
    }));
    let pavs = lista(r.pavimentos_divergentes.iter().map(|p| json_str(p)));
    let tabela = lista(r.pavimentos_tabela.iter().map(|l| {
        format!(
            "{{\"nome\":{},\"cota_teste\":{},\"cota_referencia\":{},\"atributo_teste\":{},\"atributo_referencia\":{}}}",
            json_str(&l.nome),
            opt_json(l.cota_teste),
            opt_json(l.cota_referencia),
            opt_json(l.atributo_teste),
            opt_json(l.atributo_referencia)
        )
    }));
    let motivos_j = lista(motivos.iter().map(|m| json_str(m)));
    let avisos_j = lista(r.avisos.iter().map(|a| json_str(a)));
    let paredes = lista(r.paredes.diferencas.iter().take(LISTA_MAXIMA).map(|d| {
        format!(
            "{{\"id\":{},\"comprimento\":{},\"espessura\":{},\"altura\":{},\"eixo\":{}}}",
            json_str(&d.id),
            d.comprimento,
            d.espessura,
            d.altura,
            d.eixo
        )
    }));
    let fontes = mapa_json(&r.erros_silenciosos_por_fonte);
    let mesmo_espaco = json_mesmo_espaco(r);
    let conferencia = json_conferencia(r, info_rvt);
    let pendentes_teste = mapa_json(&r.paredes.pendentes_teste);
    let pendentes_referencia = mapa_json(&r.paredes.pendentes_referencia);
    let d = &r.distribuicao;
    let mediana = d.mediana.map_or("null".to_string(), |m| m.to_string());
    let p = &r.paredes;
    let a = &r.aproximados;
    format!(
        "{{\"aprovado\":{},\"leitura_rvt\":{rvt},\"reprovacoes\":[{motivos_j}],\"avisos\":[{avisos_j}],\"pavimentos_divergentes\":[{pavs}],\"pavimentos\":[{tabela}],\"atributos_elevacao\":{{\"batem\":{},\"de\":{}}},\"grupos\":[{grupos}],\"mesmo_espaco\":{mesmo_espaco},\"conferencia\":{conferencia},\"ausentes_total\":{},\"ausentes\":[{ausentes}],\"erros_silenciosos_total\":{},\"erros_silenciosos_que_reprovam\":{},\"erros_silenciosos\":[{erros}],\"erros_silenciosos_por_fonte\":{fontes},\"aproximados\":{{\"total\":{},\"casados_ate_5mm\":{},\"sem_par\":{}}},\"distribuicao\":{{\"ate_1\":{},\"de_1_a_5\":{},\"de_5_a_10\":{},\"de_10_a_50\":{},\"acima_de_50\":{},\"maximo\":{},\"mediana\":{mediana}}},\"paredes\":{{\"nas_dois\":{},\"so_teste\":{},\"so_referencia\":{},\"malha_nos_dois\":{},\"fora_de_tolerancia\":{},\"pendentes_teste\":{pendentes_teste},\"pendentes_referencia\":{pendentes_referencia},\"diferencas\":[{paredes}]}}}}\n",
        motivos.is_empty(),
        r.atributos_elevacao.batem,
        r.atributos_elevacao.de,
        r.ausentes_total,
        r.erros_silenciosos_total,
        r.erros_silenciosos_que_reprovam(),
        a.total,
        a.casados_ate_5mm,
        a.sem_par,
        d.ate_1,
        d.de_1_a_5,
        d.de_5_a_10,
        d.de_10_a_50,
        d.acima_de_50,
        d.maximo,
        p.nas_dois,
        p.so_teste,
        p.so_referencia,
        p.malha_nos_dois,
        p.fora_de_tolerancia
    )
}
