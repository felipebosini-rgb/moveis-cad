//! Índice espacial das peças da captura: uma **R-tree empacotada** (STR, "sort-tile-recursive")
//! sobre as caixas, montada de uma vez e só para consulta.
//!
//! Montar é `O(n log n)` (duas ordenações por nível); consultar uma janela pequena visita poucos
//! nós. Com 100 mil entidades a consulta de uma janela de captura (25 pixels) leva microssegundos
//! (ver o rastreio, "Etapa 5A"). O índice não segura o documento nem as peças: guarda só as
//! caixas e os números das peças; a lista de peças é quem as tem.

use super::geometria::Caixa;

/// Filhos por nó.
const FILHOS: usize = 16;

#[derive(Clone, Debug)]
struct No {
    caixa: Caixa,
    /// Faixa em `filhos`: números de peça (folha) ou de nó (interno).
    ini: u32,
    fim: u32,
    folha: bool,
}

/// A árvore. Vazia quando não há peças.
#[derive(Clone, Debug, Default)]
pub(super) struct Arvore {
    nos: Vec<No>,
    filhos: Vec<u32>,
    raiz: Option<u32>,
}

impl Arvore {
    /// Monta a árvore das caixas (a posição de cada caixa é o número da peça). Caixas com número
    /// não finito não devem chegar aqui.
    pub fn nova(caixas: &[Caixa]) -> Self {
        let mut a = Arvore::default();
        if caixas.is_empty() {
            return a;
        }
        let mut nivel: Vec<(Caixa, u32)> = caixas
            .iter()
            .enumerate()
            .map(|(i, c)| (*c, i as u32))
            .collect();
        let mut folha = true;
        a.filhos
            .reserve(caixas.len() + caixas.len() / FILHOS * 2 + 2);
        loop {
            let grupos = agrupar(&mut nivel);
            let mut acima: Vec<(Caixa, u32)> = Vec::with_capacity(grupos.len());
            for (ini, fim) in grupos {
                let primeiro = a.filhos.len() as u32;
                let mut caixa = nivel[ini].0;
                for (c, id) in &nivel[ini..fim] {
                    caixa = caixa.uniao(c);
                    a.filhos.push(*id);
                }
                a.nos.push(No {
                    caixa,
                    ini: primeiro,
                    fim: a.filhos.len() as u32,
                    folha,
                });
                acima.push((caixa, (a.nos.len() - 1) as u32));
            }
            if acima.len() == 1 {
                a.raiz = Some(acima[0].1);
                break;
            }
            nivel = acima;
            folha = false;
        }
        a
    }

    /// Chama `f` com o número de cada peça cuja caixa encosta em `janela`.
    pub fn consultar(&self, janela: &Caixa, mut f: impl FnMut(u32)) {
        let Some(raiz) = self.raiz else { return };
        let mut pilha = vec![raiz];
        while let Some(n) = pilha.pop() {
            let no = &self.nos[n as usize];
            if !no.caixa.encosta(janela) {
                continue;
            }
            let filhos = &self.filhos[no.ini as usize..no.fim as usize];
            if no.folha {
                // O nó acima já encostou; cada peça confere a própria caixa na hora de usar.
                for &p in filhos {
                    f(p);
                }
            } else {
                pilha.extend_from_slice(filhos);
            }
        }
    }

    /// Quantos nós tem (para as medidas).
    pub fn quantidade_de_nos(&self) -> usize {
        self.nos.len()
    }
}

/// Ordena `itens` em "telhas" (STR) e devolve as faixas de até [`FILHOS`] itens de cada nó.
fn agrupar(itens: &mut [(Caixa, u32)]) -> Vec<(usize, usize)> {
    let n = itens.len();
    let nos = n.div_ceil(FILHOS);
    let fatias = (nos as f64).sqrt().ceil().max(1.0) as usize;
    let por_fatia = fatias * FILHOS;
    itens.sort_unstable_by(|a, b| a.0.centro().0.total_cmp(&b.0.centro().0));
    let mut grupos = Vec::with_capacity(nos);
    let mut ini = 0;
    while ini < n {
        let fim = (ini + por_fatia).min(n);
        itens[ini..fim].sort_unstable_by(|a, b| a.0.centro().1.total_cmp(&b.0.centro().1));
        let mut g = ini;
        while g < fim {
            let f = (g + FILHOS).min(fim);
            grupos.push((g, f));
            g = f;
        }
        ini = fim;
    }
    grupos
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Ponto2D;

    fn caixa(x: f64, y: f64, l: f64) -> Caixa {
        Caixa::de_pontos(Ponto2D::novo(x, y), Ponto2D::novo(x + l, y + l))
    }

    #[test]
    fn vazia_e_uma_peca() {
        let a = Arvore::nova(&[]);
        let mut n = 0;
        a.consultar(&caixa(-1e9, -1e9, 2e9), |_| n += 1);
        assert_eq!(n, 0);
        let a = Arvore::nova(&[caixa(0.0, 0.0, 1.0)]);
        let mut v = Vec::new();
        a.consultar(&caixa(0.5, 0.5, 0.1), |p| v.push(p));
        assert_eq!(v, vec![0]);
        a.consultar(&caixa(5.0, 5.0, 0.1), |p| v.push(p));
        assert_eq!(v, vec![0]);
    }

    #[test]
    fn acha_exatamente_o_que_a_varredura_acha() {
        // 5 mil caixas espalhadas por uma grade irregular, de tamanhos variados.
        let mut caixas = Vec::new();
        let mut s: u64 = 12345;
        let mut rnd = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as f64 / (1u64 << 31) as f64
        };
        for _ in 0..5000 {
            let (x, y, l) = (rnd() * 1000.0, rnd() * 1000.0, rnd() * rnd() * 80.0);
            caixas.push(caixa(x, y, l));
        }
        let arvore = Arvore::nova(&caixas);
        for _ in 0..200 {
            let j = caixa(rnd() * 1000.0, rnd() * 1000.0, rnd() * 60.0);
            let mut da_arvore: Vec<u32> = Vec::new();
            arvore.consultar(&j, |p| {
                if caixas[p as usize].encosta(&j) {
                    da_arvore.push(p);
                }
            });
            da_arvore.sort_unstable();
            let varredura: Vec<u32> = (0..caixas.len() as u32)
                .filter(|&p| caixas[p as usize].encosta(&j))
                .collect();
            assert_eq!(da_arvore, varredura);
        }
        assert!(arvore.quantidade_de_nos() < caixas.len() / 8);
    }

    #[test]
    fn pecas_iguais_e_uma_linha_so() {
        // Todas na mesma caixa e todas em fila: a ordenação não pode se perder.
        let iguais = vec![caixa(1.0, 1.0, 1.0); 300];
        let a = Arvore::nova(&iguais);
        let mut n = 0;
        a.consultar(&caixa(1.5, 1.5, 0.0), |_| n += 1);
        assert_eq!(n, 300);
        let fila: Vec<Caixa> = (0..300).map(|i| caixa(f64::from(i), 0.0, 0.5)).collect();
        let a = Arvore::nova(&fila);
        let mut v = Vec::new();
        let janela = caixa(100.1, 0.1, 0.0);
        a.consultar(&janela, |p| {
            // A árvore devolve as peças das folhas que encostam; quem usa confere a peça.
            if fila[p as usize].encosta(&janela) {
                v.push(p);
            }
        });
        assert_eq!(v, vec![100]);
    }
}
