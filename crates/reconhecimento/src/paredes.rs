//! Reconhecimento de paredes a partir do desenho preparado (regras PAR-00 a PAR-10).

use std::collections::BTreeMap;

use modelo::{Fase, LadoReferencia, PontoPlanta};

use crate::indice::{Caixa2D, GradeEspacial};
use crate::perfil::{ClasseCamada, PerfilDeReconhecimento};
use crate::preparo::{ArcoExtraido, DesenhoPreparado, SegmentoExtraido};
use crate::tipos::{
    Aviso, Certeza, CodigoAviso, CodigoDeMotivo, Origem, OrigemValor, ParedeProposta,
    ReferenciaEntidade, VaoCandidato,
};

const TOL_EIXO_COLINEAR_MM: f64 = 10.0;
/// Espessuras que se fundem (PAR-01/ABE-01): ±2 mm. Além disso, são paredes diferentes (M2).
const TOL_ESPESSURA_COLINEAR_MM: f64 = 2.0;
const MAX_EXTENSAO_CANTO_MM: f64 = 600.0;
const VAO_MIN_MM: f64 = 400.0;
const VAO_MAX_MM: f64 = 6000.0;
const TOL_CONEXAO_PONTA_MM: f64 = 25.0;
/// Folga, em mm, nas comparações de junta (empate numérico no recuo do batente).
const TOL_JUNTA_MM: f64 = 2.0;
/// Folga, em mm, entre a ponta de uma parede e a face da parede do vão (o desenho nem sempre encosta
/// exato na face; nos DWG reais chega a 5 mm).
const TOL_FACE_MM: f64 = 10.0;
/// Seno do ângulo abaixo do qual uma parede é tratada como paralela ao vão (~0,6 grau).
const SEN_PARALELA_MAX: f64 = 0.01;
/// Folga junto ao batente, além do recuo: parede que só encosta numa face do vão (folha, tira,
/// retorno do batente) não bloqueia o vão nessa faixa. Parede que atravessa o vão de uma face à outra
/// bloqueia fora da junta do batente, mesmo dentro da folga (N4).
const FOLGA_BATENTE_MM: f64 = 100.0;
const ESPESSURA_GRANDE_MM: f64 = 300.0;
const COMP_SEM_PAR_AVISO_MM: f64 = 500.0;

#[derive(Clone, Debug)]
struct ParedeBruta {
    inicio: PontoPlanta,
    fim: PontoPlanta,
    espessura: f64,
    de_camada_parede: bool,
    regra: &'static str,
    refs: Vec<ReferenciaEntidade>,
}

impl ParedeBruta {
    fn comprimento(&self) -> f64 {
        (self.fim.x - self.inicio.x).hypot(self.fim.y - self.inicio.y)
    }

    fn direcao(&self) -> (f64, f64) {
        let dx = self.fim.x - self.inicio.x;
        let dy = self.fim.y - self.inicio.y;
        let l = dx.hypot(dy).max(1e-9);
        (dx / l, dy / l)
    }

    fn normalizar_sentido(&mut self) {
        let dx = self.fim.x - self.inicio.x;
        let dy = self.fim.y - self.inicio.y;
        if dx < -1e-6 || (dx.abs() <= 1e-6 && dy < -1e-6) {
            std::mem::swap(&mut self.inicio, &mut self.fim);
        }
    }
}

/// Resultado do reconhecimento de paredes (etapa D1).
pub struct ResultadoParedes {
    pub paredes: Vec<ParedeProposta>,
    pub vaos_candidatos: Vec<VaoCandidato>,
    pub avisos: Vec<Aviso>,
}

/// Executa PAR-00 a PAR-10 sobre `desenho` usando `perfil`.
pub fn reconhecer_paredes(
    desenho: &DesenhoPreparado,
    perfil: &PerfilDeReconhecimento,
) -> ResultadoParedes {
    let mut avisos = Vec::new();

    // PAR-00: escolhe segmentos da classe Parede; se não houver nenhum, usa Desconhecida (tudo
    // sai como dúvida). Com camada Parede no desenho, linhas Desconhecida não são candidatas: é
    // desvio deliberado do PAR-01 (ver o commit do M4 revisto), porque nos DWG reais elas
    // inflavam as paredes (3366 onde antes havia 54 em um desenho). O pareamento misto e o de
    // Desconhecida da especificação ficam só para o caso sem camada Parede.
    let mut indices_cand: Vec<usize> = desenho
        .segmentos
        .iter()
        .enumerate()
        .filter(|(_, s)| s.classe == ClasseCamada::Parede)
        .map(|(i, _)| i)
        .collect();

    let sem_camada_de_parede = indices_cand.is_empty();
    if sem_camada_de_parede {
        indices_cand = desenho
            .segmentos
            .iter()
            .enumerate()
            .filter(|(_, s)| s.classe == ClasseCamada::Desconhecida)
            .map(|(i, _)| i)
            .collect();
    }

    // PAR-08: arcos concêntricos (parede curva não suportada)
    let curvas = detectar_arcos_concentricos(&desenho.arcos, perfil);
    if curvas > 0 {
        avisos.push(Aviso {
            codigo: CodigoAviso::ParedeCurvaNaoSuportada,
            mensagem: format!(
                "{curvas} pares de arcos concêntricos parecem paredes curvas (não suportadas)"
            ),
            contagem: Some(curvas),
            comprimento_total_mm: None,
        });
    }

    if indices_cand.is_empty() {
        return ResultadoParedes {
            paredes: Vec::new(),
            vaos_candidatos: Vec::new(),
            avisos,
        };
    }

    // Índice espacial dos segmentos candidatos (PRE-07)
    let mut grade = GradeEspacial::nova(1000.0);
    for (pos_local, &seg_idx) in indices_cand.iter().enumerate() {
        grade.inserir(pos_local, desenho.segmentos[seg_idx].caixa());
    }

    // PAR-01: encontra pares de faces paralelas
    let tol = &perfil.tolerancias_parede;
    let cos_min = tol.angulo_max_graus.to_radians().cos();
    let margem_busca = tol.espessura_max_mm + 20.0;

    #[derive(Clone, Debug)]
    struct ParCandidato {
        a_local: usize,
        b_local: usize,
        espessura: f64,
        /// Grupo de espessura (ver `grupos_de_espessura`), para ordenar sem fronteira fixa.
        grupo: usize,
        /// Os dois lados estão em camada Parede (Desconhecida sai como dúvida, PAR-10).
        de_parede: bool,
        sobreposicao: f64,
        ov0: f64,
        ov1: f64,
        ux: f64,
        uy: f64,
        nx: f64,
        ny: f64,
        off_medio: f64,
        // Intervalos relativos ao comprimento de cada segmento [0..len]
        int_a: (f64, f64),
        int_b: (f64, f64),
    }

    let mut candidatos_par = Vec::new();
    let mut vizinhos = Vec::new();

    for a_local in 0..indices_cand.len() {
        let sa = &desenho.segmentos[indices_cand[a_local]];
        let len_a = sa.comprimento();
        if len_a < tol.sobreposicao_min_mm {
            continue;
        }
        let uax = (sa.fim.x - sa.inicio.x) / len_a;
        let uay = (sa.fim.y - sa.inicio.y) / len_a;

        grade.consultar(sa.caixa().expandir(margem_busca), &mut vizinhos);
        for &b_local in &vizinhos {
            if b_local <= a_local {
                continue;
            }
            let sb = &desenho.segmentos[indices_cand[b_local]];
            // PAR-01: os dois em camada Parede, ou os dois na mesma camada Desconhecida.
            if sa.classe != sb.classe
                || (sa.classe == ClasseCamada::Desconhecida && sa.camada != sb.camada)
            {
                continue;
            }
            let len_b = sb.comprimento();
            if len_b < tol.sobreposicao_min_mm {
                continue;
            }
            let mut ubx = (sb.fim.x - sb.inicio.x) / len_b;
            let mut uby = (sb.fim.y - sb.inicio.y) / len_b;
            let dot = uax * ubx + uay * uby;
            if dot.abs() < cos_min {
                continue;
            }
            if dot < 0.0 {
                ubx = -ubx;
                uby = -uby;
            }

            // Direção média ponderada pelo comprimento
            let mx = uax * len_a + ubx * len_b;
            let my = uay * len_a + uby * len_b;
            let mn = mx.hypot(my).max(1e-9);
            let ux = mx / mn;
            let uy = my / mn;
            let nx = -uy;
            let ny = ux;

            let off_a = 0.5 * ((sa.inicio.x + sa.fim.x) * nx + (sa.inicio.y + sa.fim.y) * ny);
            let off_b = 0.5 * ((sb.inicio.x + sb.fim.x) * nx + (sb.inicio.y + sb.fim.y) * ny);
            let espessura = (off_a - off_b).abs();
            if espessura < tol.espessura_min_mm || espessura > tol.espessura_max_mm {
                continue;
            }

            let pa1 = sa.inicio.x * ux + sa.inicio.y * uy;
            let pa2 = sa.fim.x * ux + sa.fim.y * uy;
            let (a0, a1) = if pa1 <= pa2 { (pa1, pa2) } else { (pa2, pa1) };

            let pb1 = sb.inicio.x * ux + sb.inicio.y * uy;
            let pb2 = sb.fim.x * ux + sb.fim.y * uy;
            let (b0, b1) = if pb1 <= pb2 { (pb1, pb2) } else { (pb2, pb1) };

            let ov0 = a0.max(b0);
            let ov1 = a1.min(b1);
            let sobreposicao = ov1 - ov0;
            let menor = (a1 - a0).min(b1 - b0);
            if sobreposicao < tol.sobreposicao_min_mm
                || sobreposicao < tol.sobreposicao_min_fracao * menor
            {
                continue;
            }

            candidatos_par.push(ParCandidato {
                a_local,
                b_local,
                espessura,
                grupo: 0,
                de_parede: !sem_camada_de_parede
                    && sa.classe == ClasseCamada::Parede
                    && sb.classe == ClasseCamada::Parede,
                sobreposicao,
                ov0,
                ov1,
                ux,
                uy,
                nx,
                ny,
                off_medio: 0.5 * (off_a + off_b),
                int_a: ((ov0 - a0).max(0.0), (ov1 - a0).min(len_a)),
                int_b: ((ov0 - b0).max(0.0), (ov1 - b0).min(len_b)),
            });
        }
    }

    // Ordenação determinística: menor grupo de espessura primeiro (face real vs parede
    // distante), depois maior sobreposição, depois índices locais. Os grupos vêm de
    // `grupos_de_espessura` (X5): uma ordem total, sem fronteira fixa entre espessuras vizinhas.
    let espessuras: Vec<f64> = candidatos_par.iter().map(|c| c.espessura).collect();
    for (c, g) in candidatos_par
        .iter_mut()
        .zip(grupos_de_espessura(&espessuras))
    {
        c.grupo = g;
    }
    candidatos_par.sort_by(|x, y| {
        x.grupo
            .cmp(&y.grupo)
            .then_with(|| y.sobreposicao.total_cmp(&x.sobreposicao))
            .then_with(|| x.a_local.cmp(&y.a_local))
            .then_with(|| x.b_local.cmp(&y.b_local))
    });

    // Rastreia intervalos consumidos de cada segmento (permite face contínua parear múltiplos trechos)
    let mut consumidos: Vec<Vec<(f64, f64)>> = vec![Vec::new(); indices_cand.len()];
    let mut paredes_brutas: Vec<ParedeBruta> = Vec::new();

    for c in candidatos_par {
        let livre_a = comprimento_livre(&consumidos[c.a_local], c.int_a.0, c.int_a.1);
        let livre_b = comprimento_livre(&consumidos[c.b_local], c.int_b.0, c.int_b.1);
        let min_necessario = tol.sobreposicao_min_mm.min(c.sobreposicao * 0.5);
        if livre_a < min_necessario || livre_b < min_necessario {
            continue;
        }

        registrar_intervalo(&mut consumidos[c.a_local], c.int_a.0, c.int_a.1);
        registrar_intervalo(&mut consumidos[c.b_local], c.int_b.0, c.int_b.1);

        let sa = &desenho.segmentos[indices_cand[c.a_local]];
        let sb = &desenho.segmentos[indices_cand[c.b_local]];
        let mut refs = Vec::with_capacity(sa.refs.len() + sb.refs.len());
        refs.extend(sa.refs.iter().cloned());
        refs.extend(sb.refs.iter().cloned());
        refs.sort();
        refs.dedup();

        let regra = if sa.de_hachura && sb.de_hachura {
            "PAR-06"
        } else {
            "PAR-01"
        };

        let mut pb = ParedeBruta {
            inicio: PontoPlanta::novo(
                c.ux * c.ov0 + c.nx * c.off_medio,
                c.uy * c.ov0 + c.ny * c.off_medio,
            ),
            fim: PontoPlanta::novo(
                c.ux * c.ov1 + c.nx * c.off_medio,
                c.uy * c.ov1 + c.ny * c.off_medio,
            ),
            espessura: c.espessura,
            de_camada_parede: c.de_parede,
            regra,
            refs,
        };
        pb.normalizar_sentido();
        paredes_brutas.push(pb);
    }

    // PAR-07: contabiliza segmentos em camada de parede com trecho livre > 500 mm
    if !sem_camada_de_parede {
        let mut sem_par_contagem = 0usize;
        let mut sem_par_comp = 0.0_f64;
        for (pos_local, &seg_idx) in indices_cand.iter().enumerate() {
            let seg = &desenho.segmentos[seg_idx];
            let len = seg.comprimento();
            let livre = comprimento_livre(&consumidos[pos_local], 0.0, len);
            if livre > COMP_SEM_PAR_AVISO_MM {
                sem_par_contagem += 1;
                sem_par_comp += livre;
            }
        }
        if sem_par_contagem > 0 {
            avisos.push(Aviso {
                codigo: CodigoAviso::LinhasDeParedeSemPar,
                mensagem: format!(
                    "{sem_par_contagem} linhas em camadas de parede ficaram sem par ({:.2} m)",
                    sem_par_comp / 1000.0
                ),
                contagem: Some(sem_par_contagem),
                comprimento_total_mm: Some(sem_par_comp),
            });
        }
    }

    // PAR-04 (passagem 1): funde paredes colineares que se sobrepõem ou tocam
    paredes_brutas = fundir_paredes_colineares(paredes_brutas);

    // PAR-05: estende pontas em cantos L, T e X até o eixo da parede vizinha
    estender_cantos(&mut paredes_brutas);

    // PAR-04 (passagem 2): funde paredes colineares que passaram a se encontrar num cruzamento X
    paredes_brutas = fundir_paredes_colineares(paredes_brutas);

    // Ordenação determinística final das paredes
    for p in &mut paredes_brutas {
        p.normalizar_sentido();
    }
    paredes_brutas.sort_by(|a, b| {
        a.inicio
            .x
            .total_cmp(&b.inicio.x)
            .then_with(|| a.inicio.y.total_cmp(&b.inicio.y))
            .then_with(|| a.fim.x.total_cmp(&b.fim.x))
            .then_with(|| a.fim.y.total_cmp(&b.fim.y))
            .then_with(|| a.espessura.total_cmp(&b.espessura))
    });

    // PAR-03: detecta vãos candidatos entre pontas colineares (400..6000 mm)
    let vaos_candidatos = detectar_vaos_candidatos(&paredes_brutas);

    // PAR-09 e PAR-10: monta ParedeProposta com altura do perfil, origens e certeza
    let mut grade_final = GradeEspacial::nova(1000.0);
    for (idx, pb) in paredes_brutas.iter().enumerate() {
        grade_final.inserir(
            idx,
            Caixa2D::de_segmento(pb.inicio.x, pb.inicio.y, pb.fim.x, pb.fim.y),
        );
    }
    let mut vaos_por_parede: Vec<Vec<usize>> = vec![Vec::new(); paredes_brutas.len()];
    for (v_idx, v) in vaos_candidatos.iter().enumerate() {
        if let Some(a) = v.parede_antes {
            vaos_por_parede[a].push(v_idx);
        }
        if let Some(b) = v.parede_depois {
            vaos_por_parede[b].push(v_idx);
        }
    }
    let mut buf_viz = Vec::new();

    let mut paredes = Vec::with_capacity(paredes_brutas.len());
    for (idx, pb) in paredes_brutas.iter().enumerate() {
        let mut motivos = Vec::new();
        if desenho.unidade_incerta {
            motivos.push(CodigoDeMotivo::UnidadeIncerta);
        }
        if !pb.de_camada_parede {
            motivos.push(CodigoDeMotivo::SemCamadaDeParede);
        }
        if !perfil.espessura_na_lista(pb.espessura) {
            motivos.push(CodigoDeMotivo::EspessuraForaDaLista);
        }
        if pb.espessura > ESPESSURA_GRANDE_MM {
            motivos.push(CodigoDeMotivo::EspessuraGrande);
        }

        let inicio_conectado = ponta_conectada(
            idx,
            pb.inicio,
            &paredes_brutas,
            &grade_final,
            &vaos_por_parede,
            &vaos_candidatos,
            &mut buf_viz,
        );
        let fim_conectado = ponta_conectada(
            idx,
            pb.fim,
            &paredes_brutas,
            &grade_final,
            &vaos_por_parede,
            &vaos_candidatos,
            &mut buf_viz,
        );
        if !inicio_conectado || !fim_conectado {
            motivos.push(CodigoDeMotivo::PontaSolta);
        }

        motivos.sort();
        motivos.dedup();

        let certeza = if motivos.is_empty() {
            Certeza::Certo
        } else {
            Certeza::Duvida
        };

        let mut origem_dos_valores = BTreeMap::new();
        origem_dos_valores.insert("espessura".to_string(), OrigemValor::Geometria);
        origem_dos_valores.insert("altura".to_string(), OrigemValor::Perfil);

        paredes.push(ParedeProposta {
            inicio: pb.inicio,
            fim: pb.fim,
            espessura: pb.espessura,
            altura: perfil.pe_direito_mm,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            origem: Origem {
                entidades: pb.refs.clone(),
                regra: pb.regra.to_string(),
            },
            certeza,
            motivos,
            origem_dos_valores,
        });
    }

    ResultadoParedes {
        paredes,
        vaos_candidatos,
        avisos,
    }
}

fn registrar_intervalo(lista: &mut Vec<(f64, f64)>, a: f64, b: f64) {
    if b <= a {
        return;
    }
    lista.push((a, b));
    lista.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut fundida: Vec<(f64, f64)> = Vec::with_capacity(lista.len());
    for (s, e) in lista.drain(..) {
        if let Some(ult) = fundida.last_mut()
            && s <= ult.1 + 1e-3
        {
            if e > ult.1 {
                ult.1 = e;
            }
        } else {
            fundida.push((s, e));
        }
    }
    *lista = fundida;
}

fn comprimento_livre(consumidos: &[(f64, f64)], a: f64, b: f64) -> f64 {
    if b <= a {
        return 0.0;
    }
    let mut ocupado = 0.0;
    for &(s, e) in consumidos {
        let ov = e.min(b) - s.max(a);
        if ov > 0.0 {
            ocupado += ov;
        }
    }
    (b - a - ocupado).max(0.0)
}

/// PAR-04: funde paredes colineares de mesma espessura que se sobrepõem ou tocam (gap <= 10 mm).
/// Usa índice espacial para manter complexidade O(N) amortizada em plantas grandes.
fn fundir_paredes_colineares(mut paredes: Vec<ParedeBruta>) -> Vec<ParedeBruta> {
    if paredes.len() < 2 {
        return paredes;
    }
    let cos_min = 0.5_f64.to_radians().cos();
    let mut mudou = true;
    while mudou {
        mudou = false;
        let mut grade = GradeEspacial::nova(1000.0);
        for (i, p) in paredes.iter().enumerate() {
            grade.inserir(
                i,
                Caixa2D::de_segmento(p.inicio.x, p.inicio.y, p.fim.x, p.fim.y),
            );
        }

        let mut removida = vec![false; paredes.len()];
        let mut vizinhos = Vec::new();
        for i in 0..paredes.len() {
            if removida[i] {
                continue;
            }
            let caixa_i = Caixa2D::de_segmento(
                paredes[i].inicio.x,
                paredes[i].inicio.y,
                paredes[i].fim.x,
                paredes[i].fim.y,
            )
            .expandir(TOL_EIXO_COLINEAR_MM + 5.0);
            grade.consultar(caixa_i, &mut vizinhos);

            for &j in &vizinhos {
                if j <= i || removida[j] {
                    continue;
                }
                if (paredes[i].espessura - paredes[j].espessura).abs() > TOL_ESPESSURA_COLINEAR_MM {
                    continue;
                }
                let (uix, uiy) = paredes[i].direcao();
                let (ujx, ujy) = paredes[j].direcao();
                if (uix * ujx + uiy * ujy).abs() < cos_min {
                    continue;
                }
                let nx = -uiy;
                let ny = uix;
                let oi = 0.5
                    * ((paredes[i].inicio.x + paredes[i].fim.x) * nx
                        + (paredes[i].inicio.y + paredes[i].fim.y) * ny);
                let oj = 0.5
                    * ((paredes[j].inicio.x + paredes[j].fim.x) * nx
                        + (paredes[j].inicio.y + paredes[j].fim.y) * ny);
                if (oi - oj).abs() > TOL_EIXO_COLINEAR_MM {
                    continue;
                }

                let pi1 = paredes[i].inicio.x * uix + paredes[i].inicio.y * uiy;
                let pi2 = paredes[i].fim.x * uix + paredes[i].fim.y * uiy;
                let (i0, i1) = if pi1 <= pi2 { (pi1, pi2) } else { (pi2, pi1) };

                let pj1 = paredes[j].inicio.x * uix + paredes[j].inicio.y * uiy;
                let pj2 = paredes[j].fim.x * uix + paredes[j].fim.y * uiy;
                let (j0, j1) = if pj1 <= pj2 { (pj1, pj2) } else { (pj2, pj1) };

                let gap = j0.max(i0) - j1.min(i1);
                if gap <= TOL_EIXO_COLINEAR_MM {
                    let li = paredes[i].comprimento();
                    let lj = paredes[j].comprimento();
                    let peso_tot = (li + lj).max(1.0);
                    let off_m = (oi * li + oj * lj) / peso_tot;
                    let t0 = i0.min(j0);
                    let t1 = i1.max(j1);
                    let outro_cam = paredes[j].de_camada_parede;
                    let outro_refs = paredes[j].refs.clone();
                    let alvo = &mut paredes[i];
                    alvo.inicio = PontoPlanta::novo(uix * t0 + nx * off_m, uiy * t0 + ny * off_m);
                    alvo.fim = PontoPlanta::novo(uix * t1 + nx * off_m, uiy * t1 + ny * off_m);
                    // A espessura fica a de `i` (medida), sem média: as duas estão a ±2 mm.
                    alvo.de_camada_parede = alvo.de_camada_parede && outro_cam;
                    alvo.refs.extend(outro_refs);
                    alvo.refs.sort();
                    alvo.refs.dedup();
                    alvo.normalizar_sentido();
                    removida[j] = true;
                    mudou = true;
                }
            }
        }
        if mudou {
            let mut idx = 0usize;
            paredes.retain(|_| {
                let manter = !removida[idx];
                idx += 1;
                manter
            });
        }
    }
    paredes
}

/// PAR-05: estende pontas de paredes em L, T e X até cruzar o eixo da parede vizinha
/// (máximo `esp_outra + 50 mm`, limitado a 600 mm), usando índice espacial.
fn estender_cantos(paredes: &mut [ParedeBruta]) {
    let n = paredes.len();
    if n < 2 {
        return;
    }
    let originais = paredes.to_vec();
    let mut grade = GradeEspacial::nova(1000.0);
    for (j, b) in originais.iter().enumerate() {
        grade.inserir(
            j,
            Caixa2D::de_segmento(b.inicio.x, b.inicio.y, b.fim.x, b.fim.y),
        );
    }

    let sin_min = 5.0_f64.to_radians().sin();
    let mut vizinhos = Vec::new();

    for i in 0..n {
        let a = &originais[i];
        let len_a = a.comprimento();
        if len_a < 1.0 {
            continue;
        }
        let (ux, uy) = a.direcao();

        for eh_fim in [false, true] {
            let ponta = if eh_fim { a.fim } else { a.inicio };
            let dir_x = if eh_fim { ux } else { -ux };
            let dir_y = if eh_fim { uy } else { -uy };

            let caixa_ponta = Caixa2D::de_segmento(ponta.x, ponta.y, ponta.x, ponta.y)
                .expandir(MAX_EXTENSAO_CANTO_MM + 50.0);
            grade.consultar(caixa_ponta, &mut vizinhos);

            let mut melhor: Option<(f64, PontoPlanta)> = None;

            for &j in &vizinhos {
                if i == j {
                    continue;
                }
                let b = &originais[j];
                let len_b = b.comprimento();
                if len_b < 1.0 {
                    continue;
                }
                let (vx, vy) = b.direcao();
                let det = dir_x * vy - dir_y * vx;
                if det.abs() < sin_min {
                    continue;
                }

                let rx = b.inicio.x - ponta.x;
                let ry = b.inicio.y - ponta.y;
                let t = (rx * vy - ry * vx) / det;
                let s = (rx * dir_y - ry * dir_x) / det;

                let max_ext_a = (b.espessura + 50.0).min(MAX_EXTENSAO_CANTO_MM);
                let max_ext_b = (a.espessura + 50.0).min(MAX_EXTENSAO_CANTO_MM);

                if t >= -5.0 && t <= max_ext_a && s >= -max_ext_b && s <= len_b + max_ext_b {
                    let dist = t.abs();
                    let intersecao = PontoPlanta::novo(ponta.x + dir_x * t, ponta.y + dir_y * t);
                    if melhor.is_none_or(|(d, _)| dist < d) {
                        melhor = Some((dist, intersecao));
                    }
                }
            }

            if let Some((_, pt)) = melhor {
                if eh_fim {
                    paredes[i].fim = pt;
                } else {
                    paredes[i].inicio = pt;
                }
            }
        }
    }
}

/// N3: parte do segmento (ua,va)-(ub,vb) que fica na faixa `|v| <= faixa`, dada como intervalo em u
/// e em v (`None` se o segmento não entra na faixa). Liang-Barsky em v. O v serve para saber se a
/// parede atravessa o vão (N4).
fn trecho_na_faixa(
    ua: f64,
    va: f64,
    ub: f64,
    vb: f64,
    faixa: f64,
) -> Option<((f64, f64), (f64, f64))> {
    let dv = vb - va;
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    // v(t) >= -faixa  <=>  -dv·t <= va + faixa;  v(t) <= faixa  <=>  dv·t <= faixa - va.
    for (p, q) in [(-dv, va + faixa), (dv, faixa - va)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else if p < 0.0 {
            let r = q / p;
            if r > t1 {
                return None;
            }
            t0 = t0.max(r);
        } else {
            let r = q / p;
            if r < t0 {
                return None;
            }
            t1 = t1.min(r);
        }
    }
    let du = ub - ua;
    let (u0, u1) = (ua + du * t0, ua + du * t1);
    let (v0, v1) = (va + dv * t0, va + dv * t1);
    Some(((u0.min(u1), u0.max(u1)), (v0.min(v1), v0.max(v1))))
}

/// PAR-03: detecta vãos entre pontas colineares de paredes (400..6000 mm).
fn detectar_vaos_candidatos(paredes: &[ParedeBruta]) -> Vec<VaoCandidato> {
    let mut vaos = Vec::new();
    if paredes.len() < 2 {
        return vaos;
    }
    let cos_min = 0.5_f64.to_radians().cos();

    let mut grade = GradeEspacial::nova(2000.0);
    for (i, p) in paredes.iter().enumerate() {
        grade.inserir(
            i,
            Caixa2D::de_segmento(p.inicio.x, p.inicio.y, p.fim.x, p.fim.y),
        );
    }

    let mut vizinhos = Vec::new();
    let mut bloqueadores = Vec::new();

    for i in 0..paredes.len() {
        let (uix, uiy) = paredes[i].direcao();
        // Busca somente na direção das pontas da parede i até VAO_MAX_MM
        let p_ext_ini = PontoPlanta::novo(
            paredes[i].inicio.x - uix * VAO_MAX_MM,
            paredes[i].inicio.y - uiy * VAO_MAX_MM,
        );
        let p_ext_fim = PontoPlanta::novo(
            paredes[i].fim.x + uix * VAO_MAX_MM,
            paredes[i].fim.y + uiy * VAO_MAX_MM,
        );
        let caixa_busca = Caixa2D::de_segmento(p_ext_ini.x, p_ext_ini.y, p_ext_fim.x, p_ext_fim.y)
            .expandir(TOL_EIXO_COLINEAR_MM + 50.0);
        grade.consultar(caixa_busca, &mut vizinhos);

        let nx = -uiy;
        let ny = uix;
        let oi = 0.5
            * ((paredes[i].inicio.x + paredes[i].fim.x) * nx
                + (paredes[i].inicio.y + paredes[i].fim.y) * ny);
        let pi1 = paredes[i].inicio.x * uix + paredes[i].inicio.y * uiy;
        let pi2 = paredes[i].fim.x * uix + paredes[i].fim.y * uiy;
        let (i0, i1) = if pi1 <= pi2 { (pi1, pi2) } else { (pi2, pi1) };

        for &j in &vizinhos {
            if j <= i {
                continue;
            }
            if (paredes[i].espessura - paredes[j].espessura).abs() > TOL_ESPESSURA_COLINEAR_MM {
                continue;
            }
            let (ujx, ujy) = paredes[j].direcao();
            if (uix * ujx + uiy * ujy).abs() < cos_min {
                continue;
            }
            let oj = 0.5
                * ((paredes[j].inicio.x + paredes[j].fim.x) * nx
                    + (paredes[j].inicio.y + paredes[j].fim.y) * ny);
            if (oi - oj).abs() > TOL_EIXO_COLINEAR_MM {
                continue;
            }

            let pj1 = paredes[j].inicio.x * uix + paredes[j].inicio.y * uiy;
            let pj2 = paredes[j].fim.x * uix + paredes[j].fim.y * uiy;
            let (j0, j1) = if pj1 <= pj2 { (pj1, pj2) } else { (pj2, pj1) };

            let (antes_idx, depois_idx, gap_ini, gap_fim) = if i1 < j0 {
                (i, j, i1, j0)
            } else if j1 < i0 {
                (j, i, j1, i0)
            } else {
                continue;
            };

            let gap = gap_fim - gap_ini;
            if !(VAO_MIN_MM..=VAO_MAX_MM).contains(&gap) {
                continue;
            }

            let off_m = 0.5 * (oi + oj);
            let p_ini = PontoPlanta::novo(uix * gap_ini + nx * off_m, uiy * gap_ini + ny * off_m);
            let p_fim = PontoPlanta::novo(uix * gap_fim + nx * off_m, uiy * gap_fim + ny * off_m);

            // PAR-03: o vão só existe entre pontas vizinhas. Qualquer parede no intervalo inteiro
            // (não só no ponto do meio) o bloqueia. Uma parede que só chega na junta (T no
            // batente) encosta nas pontas do vão, então o eixo do vão é recuado nas duas pontas
            // pela meia espessura da parede bloqueadora e pela meia espessura do vão.
            let e_gap = 0.5 * (paredes[i].espessura + paredes[j].espessura);
            bloqueadores.clear();
            grade.consultar(
                Caixa2D::de_segmento(p_ini.x, p_ini.y, p_fim.x, p_fim.y).expandir(450.0),
                &mut bloqueadores,
            );
            // R2: a parede que só encosta junto ao batente (T, cruzada a 1 mm do eixo do batente, folha
            // de porta ou tira no canto) não bloqueia o vão. Paralela (colinear): mantém a distância ao
            // trecho interno do vão, recuado pelo recuo. Cruzada ou oblíqua: bloqueia se toca a faixa da
            // parede do vão e cai no meio do vão, além de recuo + FOLGA_BATENTE_MM de cada batente. A
            // tolerância evita que o empate exato no recuo decida pelo arredondamento.
            let gap = gap_fim - gap_ini;
            let bloqueado = bloqueadores.iter().any(|&k| {
                if k == i || k == j {
                    return false;
                }
                let pk = &paredes[k];
                let e_k = pk.espessura;
                let recuo = 0.5 * (e_k + e_gap);
                let (dkx, dky) = pk.direcao();
                if (uix * dky - uiy * dkx).abs() < SEN_PARALELA_MAX {
                    let (a0, a1) = if gap > 2.0 * recuo {
                        (
                            PontoPlanta::novo(p_ini.x + uix * recuo, p_ini.y + uiy * recuo),
                            PontoPlanta::novo(p_fim.x - uix * recuo, p_fim.y - uiy * recuo),
                        )
                    } else {
                        (p_ini, p_fim)
                    };
                    return distancia_entre_segmentos(a0, a1, pk.inicio, pk.fim)
                        < recuo - TOL_JUNTA_MM;
                }
                // Coordenadas do vão: u a partir do batente de início, v a partir do eixo do vão.
                let rel = |p: PontoPlanta| {
                    let (dx, dy) = (p.x - p_ini.x, p.y - p_ini.y);
                    (dx * uix + dy * uiy, dx * -uiy + dy * uix)
                };
                let (ua, va) = rel(pk.inicio);
                let (ub, vb) = rel(pk.fim);
                // N3: só o trecho da parede que fica dentro da faixa da parede do vão conta. Uma
                // oblíqua que nasce no batente e passa por cima do vão só toca a faixa junto dele.
                let faixa = 0.5 * e_gap + TOL_FACE_MM;
                let zona = (recuo + FOLGA_BATENTE_MM).min(0.5 * gap);
                // N4: a parede que atravessa o vão (de uma face à outra) fora da junta do batente
                // (recuo + TOL_JUNTA) bloqueia mesmo dentro da folga. A que só encosta numa face
                // (folha, tira, T) fica na folga e não bloqueia.
                let junta = recuo.min(0.5 * gap);
                trecho_na_faixa(ua, va, ub, vb, faixa).is_some_and(
                    |((u_min, u_max), (v_min, v_max))| {
                        let atravessa = v_min <= -0.5 * e_gap + TOL_JUNTA_MM
                            && v_max >= 0.5 * e_gap - TOL_JUNTA_MM;
                        (u_max > zona + TOL_JUNTA_MM && u_min < gap - zona - TOL_JUNTA_MM)
                            || (atravessa
                                && u_min > junta + TOL_JUNTA_MM
                                && u_max < gap - junta - TOL_JUNTA_MM)
                    },
                )
            });
            if bloqueado {
                continue;
            }

            let mut refs = Vec::new();
            refs.extend(paredes[antes_idx].refs.iter().cloned());
            refs.extend(paredes[depois_idx].refs.iter().cloned());
            refs.sort();
            refs.dedup();

            vaos.push(VaoCandidato {
                inicio: p_ini,
                fim: p_fim,
                espessura: 0.5 * (paredes[antes_idx].espessura + paredes[depois_idx].espessura),
                parede_antes: Some(antes_idx),
                parede_depois: Some(depois_idx),
                origem: Origem {
                    entidades: refs,
                    regra: "PAR-03".to_string(),
                },
            });
        }
    }

    vaos.sort_by(|a, b| {
        a.inicio
            .x
            .total_cmp(&b.inicio.x)
            .then_with(|| a.inicio.y.total_cmp(&b.inicio.y))
            .then_with(|| a.fim.x.total_cmp(&b.fim.x))
            .then_with(|| a.fim.y.total_cmp(&b.fim.y))
    });
    vaos
}

fn ponta_conectada(
    idx: usize,
    ponta: PontoPlanta,
    paredes: &[ParedeBruta],
    grade_paredes: &GradeEspacial,
    vaos_por_parede: &[Vec<usize>],
    vaos: &[VaoCandidato],
    vizinhos: &mut Vec<usize>,
) -> bool {
    grade_paredes.consultar(
        Caixa2D::de_segmento(ponta.x, ponta.y, ponta.x, ponta.y).expandir(250.0),
        vizinhos,
    );
    for &j in vizinhos.iter() {
        if j == idx {
            continue;
        }
        let outra = &paredes[j];
        if distancia_ponto_segmento(ponta, outra.inicio, outra.fim)
            <= (outra.espessura * 0.5 + TOL_CONEXAO_PONTA_MM)
        {
            return true;
        }
    }
    for &v_idx in &vaos_por_parede[idx] {
        let v = &vaos[v_idx];
        let d1 = (ponta.x - v.inicio.x).hypot(ponta.y - v.inicio.y);
        let d2 = (ponta.x - v.fim.x).hypot(ponta.y - v.fim.y);
        if d1 <= TOL_CONEXAO_PONTA_MM || d2 <= TOL_CONEXAO_PONTA_MM {
            return true;
        }
    }
    false
}

/// PAR-08: conta pares de arcos concêntricos que aparentam paredes curvas.
fn detectar_arcos_concentricos(arcos: &[ArcoExtraido], perfil: &PerfilDeReconhecimento) -> usize {
    // PAR-08: só os arcos em camada Parede.
    let cand: Vec<&ArcoExtraido> = arcos
        .iter()
        .filter(|a| a.classe == ClasseCamada::Parede)
        .collect();
    let tol = &perfil.tolerancias_parede;
    // Índice pelo centro: só os arcos com centro a até 5 mm são comparados (M5, sem laço duplo).
    let mut grade = GradeEspacial::nova(1000.0);
    for (i, a) in cand.iter().enumerate() {
        grade.inserir(
            i,
            Caixa2D::de_segmento(a.centro.x, a.centro.y, a.centro.x, a.centro.y).expandir(5.0),
        );
    }
    let mut usados = vec![false; cand.len()];
    let mut pares = 0usize;
    let mut vizinhos = Vec::new();

    for i in 0..cand.len() {
        if usados[i] {
            continue;
        }
        let c = cand[i].centro;
        grade.consultar(
            Caixa2D::de_segmento(c.x, c.y, c.x, c.y).expandir(5.0),
            &mut vizinhos,
        );
        for &j in &vizinhos {
            if j <= i || usados[j] {
                continue;
            }
            let dc =
                (cand[i].centro.x - cand[j].centro.x).hypot(cand[i].centro.y - cand[j].centro.y);
            if dc > 5.0 {
                continue;
            }
            let dr = (cand[i].raio - cand[j].raio).abs();
            if dr < tol.espessura_min_mm || dr > tol.espessura_max_mm {
                continue;
            }
            if sobreposicao_angular(
                cand[i].angulo_inicio_graus,
                cand[i].varredura_graus,
                cand[j].angulo_inicio_graus,
                cand[j].varredura_graus,
            ) >= 15.0
            {
                usados[i] = true;
                usados[j] = true;
                pares += 1;
                break;
            }
        }
    }
    pares
}

fn sobreposicao_angular(a0: f64, va: f64, b0: f64, vb: f64) -> f64 {
    let mut total = 0.0;
    for shift in [-360.0, 0.0, 360.0] {
        let s = a0.max(b0 + shift);
        let e = (a0 + va).min(b0 + shift + vb);
        if e > s {
            total += e - s;
        }
    }
    total.min(360.0)
}

/// Grupo de cada espessura (X5). As espessuras são encadeadas em ordem crescente e um grupo novo
/// começa quando o salto para a anterior passa de 2 mm. Assim não há fronteira fixa (140, 150,
/// 200 mm...): 149,999999 e 150,000001 ficam no mesmo grupo, e espessuras que se encadeiam
/// (140, 141,5, 143) também. Os índices de empate desempatam por ordem crescente.
fn grupos_de_espessura(espessuras: &[f64]) -> Vec<usize> {
    let mut ordem: Vec<usize> = (0..espessuras.len()).collect();
    ordem.sort_by(|&x, &y| espessuras[x].total_cmp(&espessuras[y]).then(x.cmp(&y)));
    let mut grupos = vec![0usize; espessuras.len()];
    let mut grupo = 0usize;
    let mut anterior: Option<f64> = None;
    for &k in &ordem {
        if let Some(a) = anterior
            && espessuras[k] - a > 2.0
        {
            grupo += 1;
        }
        grupos[k] = grupo;
        anterior = Some(espessuras[k]);
    }
    grupos
}

/// Menor distância entre dois segmentos (zero quando se cruzam).
pub fn distancia_entre_segmentos(
    a0: PontoPlanta,
    a1: PontoPlanta,
    b0: PontoPlanta,
    b1: PontoPlanta,
) -> f64 {
    let orient = |p: PontoPlanta, q: PontoPlanta, r: PontoPlanta| {
        (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)
    };
    let d1 = orient(b0, b1, a0);
    let d2 = orient(b0, b1, a1);
    let d3 = orient(a0, a1, b0);
    let d4 = orient(a0, a1, b1);
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    distancia_ponto_segmento(a0, b0, b1)
        .min(distancia_ponto_segmento(a1, b0, b1))
        .min(distancia_ponto_segmento(b0, a0, a1))
        .min(distancia_ponto_segmento(b1, a0, a1))
}

pub fn distancia_ponto_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-12 {
        return (p.x - a.x).hypot(p.y - a.y);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0);
    let px = a.x + t * dx;
    let py = a.y + t * dy;
    (p.x - px).hypot(p.y - py)
}

#[allow(dead_code)]
fn _usa_tipos(_: &SegmentoExtraido, _: Caixa2D) {}

#[cfg(test)]
mod testes_de_grupos_de_espessura {
    use super::grupos_de_espessura;

    #[test]
    fn ruido_de_ponto_flutuante_nao_separa_a_espessura_de_150() {
        let g = grupos_de_espessura(&[149.999999, 150.000001]);
        assert_eq!(g[0], g[1]);
    }

    #[test]
    fn espessuras_que_se_encadeiam_ficam_no_mesmo_grupo() {
        let g = grupos_de_espessura(&[140.0, 143.0, 141.5]);
        assert_eq!(g[0], g[2]);
        assert_eq!(g[2], g[1]);
    }

    #[test]
    fn salto_maior_que_2_mm_abre_grupo_novo() {
        let g = grupos_de_espessura(&[140.0, 143.5, 150.0]);
        assert_ne!(g[0], g[1]);
        assert_ne!(g[1], g[2]);
    }

    #[test]
    fn a_ordem_de_entrada_nao_muda_os_grupos() {
        let g1 = grupos_de_espessura(&[100.0, 101.0, 250.0]);
        let g2 = grupos_de_espessura(&[250.0, 101.0, 100.0]);
        assert_eq!(g1[0], g2[2]);
        assert_eq!(g1[1], g2[1]);
        assert_eq!(g1[2], g2[0]);
    }
}
