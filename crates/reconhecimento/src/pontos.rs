//! Reconhecimento de pontos de instalação elétrica/hidráulica/gás/dados/TV (regra PON-01).
//!
//! Nunca inventa a altura: lê apenas de atributo do bloco (`ALTURA`/`H`/`ALT`) ou texto a
//! `<= 300 mm` (ex.: `h=30`, `30cm`, `1,10m`). Quando ausente, mantém `altura: None` (A DEFINIR).

use std::collections::BTreeMap;

use modelo::{PontoPlanta, TipoDePonto, ponto_no_poligono};

use crate::normalizacao::normalizar_identificador;
use crate::preparo::DesenhoPreparado;
use crate::tipos::{
    Certeza, CodigoDeMotivo, ComodoProposto, Origem, OrigemValor, ParedeProposta, PontoProposto,
    TipoApoioProposto,
};

const DIST_MAX_PAREDE_MM: f64 = 300.0;
const DIST_MAX_TEXTO_ALTURA_MM: f64 = 300.0;

const PALAVRAS_PONTO: &[&str] = &[
    "TOMADA",
    "TUG",
    "TUE",
    "INTERRUPT",
    "INT",
    "LUMINARIA",
    "LUM",
    "ARANDELA",
    "PONTO",
    "AF",
    "AQ",
    "ESG",
    "RALO",
    "GAS",
    "AR",
    "SPLIT",
    "DADOS",
    "RJ45",
    "TV",
];

fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(normalizar_identificador)
        .filter(|t| !t.is_empty())
        .collect()
}

fn contem_palavra_ponto(nome: &str, camada: &str) -> bool {
    let mut todos = tokens(nome);
    todos.extend(tokens(camada));
    for tok in &todos {
        if PALAVRAS_PONTO
            .iter()
            .any(|&kw| tok == kw || (kw.len() >= 4 && tok.contains(kw)))
        {
            return true;
        }
    }
    false
}

fn classificar_tipo_ponto(nome: &str, camada: &str) -> Option<TipoDePonto> {
    if !contem_palavra_ponto(nome, camada) {
        return None;
    }
    let mut toks = tokens(nome);
    toks.extend(tokens(camada));
    let tem = |k: &str| {
        toks.iter()
            .any(|t| t == k || (k.len() >= 4 && t.contains(k)))
    };

    if tem("TUE") {
        return Some(TipoDePonto::TomadaDeUsoEspecifico);
    }
    if tem("TOMADA") || tem("TUG") {
        if tem("ALTA") {
            return Some(TipoDePonto::TomadaAlta);
        }
        if tem("MEDIA") {
            return Some(TipoDePonto::TomadaMedia);
        }
        return Some(TipoDePonto::TomadaBaixa);
    }
    if tem("PARALELO") || tem("THREE") {
        return Some(TipoDePonto::InterruptorParalelo);
    }
    if tem("INTERRUPT") || tem("INT") {
        return Some(TipoDePonto::Interruptor);
    }
    if tem("ARANDELA") {
        return Some(TipoDePonto::Arandela);
    }
    if tem("LUMINARIA") || tem("LUM") {
        if tem("PAREDE") {
            return Some(TipoDePonto::LuzDeParede);
        }
        return Some(TipoDePonto::LuzDeTeto);
    }
    if tem("AF") || tem("AGUAFRIA") {
        return Some(TipoDePonto::AguaFria);
    }
    if tem("AQ") || tem("AGUAQUENTE") {
        return Some(TipoDePonto::AguaQuente);
    }
    if tem("ESG") || tem("ESGOTO") {
        return Some(TipoDePonto::Esgoto);
    }
    if tem("RALO") {
        return Some(TipoDePonto::Ralo);
    }
    if tem("GAS") {
        return Some(TipoDePonto::Gas);
    }
    if tem("SPLIT") || tem("AR") || tem("ARCONDICIONADO") {
        return Some(TipoDePonto::ArCondicionado);
    }
    if tem("DADOS") || tem("RJ45") {
        return Some(TipoDePonto::Dados);
    }
    if tem("TV") {
        return Some(TipoDePonto::Tv);
    }
    Some(TipoDePonto::TomadaBaixa)
}

/// Extrai altura em mm de um texto (`h=30`, `30cm`, `1,10m`, `1.10 m`, `110cm`).
pub fn extrair_altura_mm(texto: &str) -> Option<f64> {
    let limpo = texto.trim().to_ascii_lowercase().replace(',', ".");
    let s = limpo
        .strip_prefix("h=")
        .or_else(|| limpo.strip_prefix("h:"))
        .or_else(|| limpo.strip_prefix("h "))
        .or_else(|| limpo.strip_prefix("alt="))
        .unwrap_or(&limpo)
        .trim();

    if let Some(num_str) = s.strip_suffix("mm") {
        let v: f64 = num_str.trim().parse().ok()?;
        return (v.is_finite() && (0.0..=5000.0).contains(&v)).then_some(v);
    }
    if let Some(num_str) = s.strip_suffix("cm") {
        let v: f64 = num_str.trim().parse().ok()?;
        let mm = v * 10.0;
        return (mm.is_finite() && (0.0..=5000.0).contains(&mm)).then_some(mm);
    }
    if let Some(num_str) = s.strip_suffix('m') {
        let v: f64 = num_str.trim().parse().ok()?;
        let mm = v * 1000.0;
        return (mm.is_finite() && (0.0..=5000.0).contains(&mm)).then_some(mm);
    }
    // Sem sufixo após `h=` ou `alt=`: interpreta cm se <= 300, metros se <= 4.0 com ponto.
    if limpo.starts_with("h=") || limpo.starts_with("h:") || limpo.starts_with("alt=") {
        let v: f64 = s.parse().ok()?;
        if !v.is_finite() || v < 0.0 {
            return None;
        }
        if s.contains('.') && v <= 4.0 {
            return Some(v * 1000.0);
        }
        if v <= 400.0 {
            return Some(v * 10.0);
        }
    }
    None
}

fn projetar_na_parede(p: PontoPlanta, parede: &ParedeProposta) -> (f64, f64, bool) {
    let dx = parede.fim.x - parede.inicio.x;
    let dy = parede.fim.y - parede.inicio.y;
    let comp = dx.hypot(dy).max(1e-6);
    let ux = dx / comp;
    let uy = dy / comp;
    let vx = p.x - parede.inicio.x;
    let vy = p.y - parede.inicio.y;
    let s = (vx * ux + vy * uy).clamp(0.0, comp);
    let qx = parede.inicio.x + s * ux;
    let qy = parede.inicio.y + s * uy;
    let dist = (p.x - qx).hypot(p.y - qy);
    let cross = ux * vy - uy * vx;
    (dist, s, cross >= 0.0)
}

/// Reconhece pontos de instalação a partir dos blocos inseridos no desenho (regra PON-01).
pub fn reconhecer_pontos(
    preparado: &DesenhoPreparado,
    paredes: &[ParedeProposta],
    comodos: &[ComodoProposto],
) -> Vec<PontoProposto> {
    let mut saida = Vec::new();

    for bloco in &preparado.blocos_inseridos {
        let Some(tipo) = classificar_tipo_ponto(&bloco.nome, &bloco.camada) else {
            continue;
        };
        let pos = bloco.posicao;
        let norm_nome_camada = format!(
            "{} {}",
            normalizar_identificador(&bloco.nome),
            normalizar_identificador(&bloco.camada)
        );

        let e_forro = matches!(tipo, TipoDePonto::LuzDeTeto)
            || norm_nome_camada.contains("TETO")
            || norm_nome_camada.contains("FORRO");
        let e_piso = matches!(tipo, TipoDePonto::Ralo);

        let mut apoio = TipoApoioProposto::Solto;
        let mut parede_idx = None;
        let mut pos_parede = None;
        let mut lado_ref = true;
        let mut comodo_idx = None;
        let mut motivos = Vec::new();
        let mut certeza = Certeza::Certo;

        if e_forro || e_piso {
            if let Some((ci, _)) = comodos
                .iter()
                .enumerate()
                .find(|(_, c)| ponto_no_poligono(pos, &c.contorno))
            {
                apoio = if e_forro {
                    TipoApoioProposto::Forro
                } else {
                    TipoApoioProposto::Piso
                };
                comodo_idx = Some(ci);
            } else {
                certeza = Certeza::Duvida;
                motivos.push(CodigoDeMotivo::PontoSemApoio);
            }
        } else {
            // Procura parede mais próxima a <= 300 mm.
            let mut melhor: Option<(usize, f64, f64, bool)> = None;
            for (pi, par) in paredes.iter().enumerate() {
                let (d, s, lado) = projetar_na_parede(pos, par);
                if d <= DIST_MAX_PAREDE_MM {
                    if melhor.is_none_or(|m| d < m.1) {
                        melhor = Some((pi, d, s, lado));
                    }
                }
            }
            if let Some((pi, _, s, lado)) = melhor {
                apoio = TipoApoioProposto::Parede;
                parede_idx = Some(pi);
                pos_parede = Some(s);
                lado_ref = lado;
            } else {
                certeza = Certeza::Duvida;
                motivos.push(CodigoDeMotivo::PontoSemApoio);
            }
        }

        // Altura: primeiro atributos do bloco (`ALTURA`/`H`/`ALT`), depois texto a <= 300 mm.
        let mut altura: Option<f64> = None;
        let mut origem_vals = BTreeMap::new();
        origem_vals.insert("posicao".into(), OrigemValor::Geometria);

        for (etq, val) in &bloco.atributos {
            let etq_n = normalizar_identificador(etq);
            if matches!(etq_n.as_str(), "ALTURA" | "H" | "ALT") {
                if let Some(h) = extrair_altura_mm(val).or_else(|| {
                    // Valor numérico puro em atributo ALTURA/H: cm se <= 400, senão mm.
                    let v: f64 = val.trim().replace(',', ".").parse().ok()?;
                    if !v.is_finite() || v < 0.0 {
                        return None;
                    }
                    if val.contains('.') || val.contains(',') {
                        if v <= 4.0 {
                            Some(v * 1000.0)
                        } else {
                            Some(v * 10.0)
                        }
                    } else if v <= 400.0 {
                        Some(v * 10.0)
                    } else {
                        Some(v)
                    }
                }) {
                    altura = Some(h);
                    origem_vals.insert("altura".into(), OrigemValor::AtributoDeBloco);
                    break;
                }
            }
        }

        if altura.is_none() {
            let mut melhor_txt: Option<(f64, f64)> = None;
            for t in &preparado.textos {
                let d = (t.posicao.x - pos.x).hypot(t.posicao.y - pos.y);
                if d <= DIST_MAX_TEXTO_ALTURA_MM {
                    if let Some(h) = extrair_altura_mm(&t.texto) {
                        if melhor_txt.is_none_or(|m| d < m.0) {
                            melhor_txt = Some((d, h));
                        }
                    }
                }
            }
            if let Some((_, h)) = melhor_txt {
                altura = Some(h);
                origem_vals.insert("altura".into(), OrigemValor::TextoDoDwg);
            }
        }

        saida.push(PontoProposto {
            tipo,
            apoio,
            parede: parede_idx,
            posicao_na_parede: pos_parede,
            lado_referencia: lado_ref,
            comodo: comodo_idx,
            ponto: pos,
            altura,
            origem: Origem {
                entidades: vec![bloco.referencia.clone()],
                regra: "PON-01".into(),
            },
            certeza,
            motivos,
            origem_dos_valores: origem_vals,
        });
    }

    saida.sort_by(|a, b| {
        a.ponto
            .x
            .total_cmp(&b.ponto.x)
            .then(a.ponto.y.total_cmp(&b.ponto.y))
    });
    saida
}
