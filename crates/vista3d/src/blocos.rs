//! A malha da cena repartida em **blocos** de GPU, cada um com o seu buffer. Código puro, sem GPU
//! (por isso é testável sempre).
//!
//! Um buffer da placa tem no máximo `max_buffer_size` bytes (256 MiB nos limites `downlevel_webgl2`
//! do Slint). A malha (96 B por triângulo, sem índice), as arestas (40 B por aresta), os dados por
//! vértice do Realista e os níveis de detalhe passam disso em cenas grandes. Por isso a sequência de
//! triângulos da cena (objeto a objeto, triângulo a triângulo, a ordem de
//! [`crate::montagem::montar_vertices`]) é cortada em **blocos** contíguos, e cada bloco ganha o seu
//! buffer, com no máximo [`TETO_DO_BLOCO_BYTES`] (ou `max_buffer_size`, se for menor).
//!
//! # Regra de corte ([`planejar`])
//!
//! - Um objeto que **cabe** num bloco nunca é cortado: se não couber no bloco aberto, o bloco fecha
//!   na fronteira do objeto e ele abre o próximo.
//! - Um objeto **maior que um bloco** é cortado em fronteira de triângulo: blocos cheios de
//!   `max` triângulos, e o resto (menor que `max`) fica aberto para os objetos seguintes entrarem.
//!   Uma decoração de 4 milhões de triângulos sozinha é desenhada em vários blocos, sem ser omitida.
//! - Um triângulo nunca é cortado: cada bloco tem triângulos inteiros, então os três vértices de um
//!   triângulo estão sempre no mesmo buffer.
//!
//! O corte depende só da ordem e do tamanho dos objetos e do teto, nunca de números aleatórios: a
//! mesma cena com o mesmo teto dá sempre os mesmos blocos.

use std::ops::Range;

use crate::limite_de_malha::BYTES_POR_TRIANGULO;
use crate::montagem::VerticeLinha;

/// Teto, em bytes, de um buffer de vértices de bloco (128 MiB). Um notebook com memória
/// compartilhada não ganha nada com buffers maiores, e um buffer menor deixa a cena em mais blocos
/// (mais chamadas de desenho, pouco mais). Vale o menor entre este teto e `max_buffer_size`.
pub const TETO_DO_BLOCO_BYTES: u64 = 128 << 20;

/// Triângulos que cabem num bloco de vértices: o menor entre `max_buffer_size` e `teto_bytes`,
/// em triângulos de 96 B. Nunca menos de um (um dispositivo sem espaço nem para um triângulo é
/// tratado como se tivesse espaço para um).
pub fn triangulos_por_bloco(max_buffer_size: u64, teto_bytes: u64) -> u32 {
    let bytes = max_buffer_size.min(teto_bytes);
    u32::try_from(bytes / BYTES_POR_TRIANGULO)
        .unwrap_or(u32::MAX)
        .max(1)
}

/// Vértices de linha que cabem num bloco de arestas: um número par (cada aresta são dois), o
/// menor entre `max_buffer_size` e `teto_bytes`. Nunca menos de dois.
pub fn vertices_de_linha_por_bloco(max_buffer_size: u64, teto_bytes: u64) -> usize {
    let bytes = max_buffer_size.min(teto_bytes);
    let por_vertice = size_of::<VerticeLinha>() as u64;
    let n = (bytes / por_vertice) & !1;
    usize::try_from(n).unwrap_or(usize::MAX).max(2)
}

/// Corta uma sequência de unidades (cada uma com `n` triângulos, na ordem da cena) em blocos de no
/// máximo `max` triângulos. Devolve os intervalos **globais** de triângulos de cada bloco: contíguos,
/// sem vazios, cobrindo `0..total`. Unidades de zero triângulos são ignoradas.
///
/// A regra está no [módulo](self): objeto que cabe não é cortado; objeto maior é cortado em blocos
/// cheios, e o resto dele fica aberto para os seguintes.
pub fn planejar(unidades: impl IntoIterator<Item = u32>, max: u32) -> Vec<Range<u32>> {
    let max = max.max(1);
    let mut blocos = Vec::new();
    // O bloco ainda aberto: sempre termina na posição em que a próxima unidade começa.
    let mut aberto: Option<Range<u32>> = None;
    let mut pos = 0u32;
    for n in unidades {
        if n == 0 {
            continue;
        }
        let fim = pos + n;
        if n <= max {
            aberto = match aberto.take() {
                Some(r) if r.len() as u32 + n <= max => Some(r.start..fim),
                Some(r) => {
                    blocos.push(r);
                    Some(pos..fim)
                }
                None => Some(pos..fim),
            };
        } else {
            if let Some(r) = aberto.take() {
                blocos.push(r);
            }
            let mut t = pos;
            while t < fim {
                let e = (t + max).min(fim);
                if e - t == max {
                    blocos.push(t..e);
                } else {
                    aberto = Some(t..e);
                }
                t = e;
            }
        }
        pos = fim;
    }
    blocos.extend(aberto);
    blocos
}

/// O bloco (índice em `blocos`) que tem o triângulo `t`. `blocos` vem de [`planejar`].
pub fn bloco_de(blocos: &[Range<u32>], t: u32) -> usize {
    blocos.partition_point(|r| r.end <= t)
}

/// Corta `total` itens em intervalos de no máximo `por_bloco` (para as arestas, que não têm
/// objeto a respeitar: cada bloco é só um pedaço da lista).
pub fn cortar_em_intervalos(total: usize, por_bloco: usize) -> Vec<Range<usize>> {
    let por_bloco = por_bloco.max(1);
    (0..total)
        .step_by(por_bloco)
        .map(|a| a..(a + por_bloco).min(total))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cobre_sem_buracos(blocos: &[Range<u32>], total: u32) -> bool {
        let mut esperado = 0;
        for r in blocos {
            if r.start != esperado || r.is_empty() {
                return false;
            }
            esperado = r.end;
        }
        esperado == total
    }

    #[test]
    fn sem_triangulos_nao_ha_blocos() {
        assert!(planejar(Vec::<u32>::new(), 10).is_empty());
        assert!(planejar([0, 0], 10).is_empty());
    }

    #[test]
    fn cena_que_cabe_num_bloco_fica_num_bloco_so() {
        assert_eq!(planejar([100, 0, 300], 1000), vec![0..400]);
        assert_eq!(planejar([1000], 1000), vec![0..1000]);
    }

    #[test]
    fn objetos_que_cabem_nao_sao_cortados_e_o_corte_vai_na_fronteira() {
        // 400 + 400 cabem (800); o terceiro (400) não cabe no bloco aberto: fecha em 800.
        assert_eq!(planejar([400, 400, 400], 1000), vec![0..800, 800..1200]);
    }

    #[test]
    fn objeto_maior_que_o_bloco_e_cortado_em_triangulos() {
        assert_eq!(
            planejar([2500], 1000),
            vec![0..1000, 1000..2000, 2000..2500]
        );
    }

    #[test]
    fn o_resto_do_objeto_grande_fica_aberto_para_o_seguinte() {
        // 300 (um bloco aberto) e um objeto de 2500 (que fecha o bloco de 300 na fronteira, corta em
        // 1000, 1000 e 500) e um de 100, que entra no resto de 500.
        assert_eq!(
            planejar([300, 2500, 100], 1000),
            vec![0..300, 300..1300, 1300..2300, 2300..2900]
        );
    }

    #[test]
    fn sequencia_mista_cobre_tudo_e_respeita_o_teto_e_a_fronteira() {
        // Sequência determinística de tamanhos variados (pequenos, médios e maiores que o bloco).
        let unidades: Vec<u32> = (0..200u32).map(|i| (i * 7919 + 13) % 1700).collect();
        let total: u32 = unidades.iter().sum();
        let max = 900;
        let blocos = planejar(unidades.iter().copied(), max);
        assert!(cobre_sem_buracos(&blocos, total));
        assert!(blocos.iter().all(|r| r.len() as u32 <= max));
        // Cada unidade que cabe num bloco fica inteira em um só: nenhuma fronteira cai dentro dela.
        // As fronteiras de bloco são os inícios de cada bloco (menos o zero).
        let fronteiras: Vec<u32> = blocos.iter().skip(1).map(|r| r.start).collect();
        let mut pos = 0u32;
        for &n in &unidades {
            if n > 0 && n <= max {
                assert!(
                    !fronteiras.iter().any(|&f| pos < f && f < pos + n),
                    "objeto de {n} que cabe foi cortado"
                );
            }
            pos += n;
        }
    }

    #[test]
    fn bloco_de_acha_o_bloco_de_cada_triangulo() {
        let blocos = planejar([400, 400, 400], 1000);
        assert_eq!(bloco_de(&blocos, 0), 0);
        assert_eq!(bloco_de(&blocos, 799), 0);
        assert_eq!(bloco_de(&blocos, 800), 1);
        assert_eq!(bloco_de(&blocos, 1199), 1);
    }

    #[test]
    fn quatro_milhoes_de_triangulos_numa_decoracao_so_cabem_em_blocos_do_teto() {
        // Uma decoração de 4 milhões de triângulos: nenhum bloco passa do teto de 128 MiB e nenhum
        // triângulo se perde.
        let blocos = planejar(
            [4_000_000],
            triangulos_por_bloco(u64::MAX, TETO_DO_BLOCO_BYTES),
        );
        let por_bloco = triangulos_por_bloco(u64::MAX, TETO_DO_BLOCO_BYTES);
        assert!(cobre_sem_buracos(&blocos, 4_000_000));
        assert_eq!(blocos.len(), 3);
        for r in &blocos {
            assert!(u64::from(r.len() as u32) * BYTES_POR_TRIANGULO <= TETO_DO_BLOCO_BYTES);
            assert!(r.len() as u32 <= por_bloco);
        }
    }

    #[test]
    fn o_teto_e_o_menor_entre_o_bloco_e_o_buffer_da_placa() {
        // Placa de 4 MiB: 4 MiB / 96 B.
        assert_eq!(
            triangulos_por_bloco(4 << 20, TETO_DO_BLOCO_BYTES),
            (4 << 20) / 96
        );
        // Placa de 256 MiB: o teto de 128 MiB manda.
        assert_eq!(
            triangulos_por_bloco(256 << 20, TETO_DO_BLOCO_BYTES),
            (128 << 20) / 96
        );
        // Teto forçado pequeno (os testes): 1000 triângulos.
        assert_eq!(triangulos_por_bloco(256 << 20, 1000 * 96), 1000);
        assert_eq!(triangulos_por_bloco(0, 0), 1);
    }

    #[test]
    fn arestas_cortam_em_pares_e_cobrem_a_lista() {
        // 1000 arestas de teto (40 B cada) = 2000 vértices de linha de 20 B.
        let por_bloco = vertices_de_linha_por_bloco(256 << 20, 1000 * 40);
        assert_eq!(por_bloco, 2000);
        let cortes = cortar_em_intervalos(4999, por_bloco);
        assert_eq!(cortes, vec![0..2000, 2000..4000, 4000..4999]);
        assert!(cortes.iter().all(|r| r.len() <= por_bloco));
        assert!(cortar_em_intervalos(0, 10).is_empty());
        assert_eq!(vertices_de_linha_por_bloco(0, 0), 2);
    }
}
