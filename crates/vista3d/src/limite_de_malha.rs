//! O que cabe nos buffers da placa: uma cena maior que o `max_buffer_size` do dispositivo.
//!
//! A malha completa sobe para a GPU num buffer só, sem índice (96 bytes por triângulo: três
//! vértices de 32 bytes), e as arestas noutro. Nos limites do Slint (`downlevel_webgl2`) um buffer
//! tem no máximo 256 MiB, ou **2 796 202 triângulos** na cena inteira; o importador aceita até 4
//! milhões de triângulos por arquivo. Criar um buffer acima do limite não é um erro que o
//! programa possa tratar depois: dentro de `create_buffer_init` o wgpu entra em pânico.
//!
//! Por isso a conta é feita **antes** de criar qualquer buffer ([`ajustar_ao_limite`]). Se a cena
//! não cabe, os objetos mais pesados são deixados de fora do desenho, **decorações primeiro**
//! (chapas só em último caso), do maior para o menor número de triângulos, até caber. Os ids dos
//! objetos não mudam (o objeto de fora continua na cena, com a malha vazia, para a seleção e a
//! medida da CPU, que usam a `CenaVista` do app) e o [`ExcessoDeMalha`] diz o que ficou de fora
//! (ids e nomes), para o app avisar a pessoa. Repartir a malha em vários buffers (para desenhar tudo) é pendência
//! documentada na especificação (R2).

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use crate::cena::{CenaVista, MalhaMundo, ObjetoVista, ReferenciaObjeto};
use crate::montagem::{Vertice, VerticeLinha};

/// Bytes de um triângulo no buffer de vértices (três vértices, sem índice).
pub const BYTES_POR_TRIANGULO: u64 = 3 * size_of::<Vertice>() as u64;
/// Bytes de uma aresta no buffer de linhas (dois vértices).
pub const BYTES_POR_ARESTA: u64 = 2 * size_of::<VerticeLinha>() as u64;

/// O que ficou de fora do desenho porque a cena não cabe nos buffers da placa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExcessoDeMalha {
    /// Triângulos da cena inteira.
    pub triangulos: u64,
    /// Triângulos que cabem num buffer desta placa (`max_buffer_size / 96`).
    pub limite_de_triangulos: u64,
    /// Ids dos objetos que não são desenhados (a cena do app continua com eles).
    pub omitidos: Vec<u32>,
    /// Os nomes desses objetos, na mesma ordem (os da cena do app, para o aviso dizer quais).
    pub nomes: Vec<String>,
    /// Triângulos desses objetos.
    pub triangulos_omitidos: u64,
    /// Quantos dos omitidos são decorações importadas (o resto são chapas, em último caso).
    pub decoracoes_omitidas: usize,
}

/// Quantidade de triângulos em português, com a unidade: `900` vira "900 triângulos", `1` "1
/// triângulo", `43 690` "44 mil triângulos", `241 000` "241 mil triângulos"; de um milhão para
/// cima, com uma casa e o "de" que o português pede depois de "milhão": `1 000 000` vira "1
/// milhão de triângulos", `1 300 000` "1,3 milhão de triângulos" (singular até 2), `2 893 908`
/// "2,9 milhões de triângulos".
pub fn triangulos_em_texto(n: u64) -> String {
    if n >= 999_500 {
        // Em décimos de milhão, arredondado (999 500 já é "1 milhão", não "1000 mil").
        let decimos = (n + 50_000) / 100_000;
        let (inteiro, casa) = (decimos / 10, decimos % 10);
        let numero = if casa == 0 {
            inteiro.to_string()
        } else {
            format!("{inteiro},{casa}")
        };
        // "1 milhão", "1,3 milhão", "1,9 milhão"; de 2 em diante "milhões".
        let unidade = if decimos < 20 { "milhão" } else { "milhões" };
        format!("{numero} {unidade} de triângulos")
    } else if n >= 1_000 {
        format!("{} mil triângulos", (n + 500) / 1_000)
    } else if n == 1 {
        "1 triângulo".to_string()
    } else {
        format!("{n} triângulos")
    }
}

/// Os nomes dos que ficaram de fora em português: "A", "A e B", "A, B e C" e, passando de
/// [`NOMES_NO_AVISO`], "A, B, C e mais N".
fn lista_de_nomes(nomes: &[String]) -> String {
    match nomes {
        [] => String::new(),
        [um] => um.clone(),
        _ if nomes.len() <= NOMES_NO_AVISO => {
            let (ultimo, resto) = nomes.split_last().expect("não vazia");
            format!("{} e {ultimo}", resto.join(", "))
        }
        _ => format!(
            "{} e mais {}",
            nomes[..NOMES_NO_AVISO].join(", "),
            nomes.len() - NOMES_NO_AVISO
        ),
    }
}

/// Quantos nomes o aviso cita antes de dizer "e mais N".
const NOMES_NO_AVISO: usize = 3;

impl ExcessoDeMalha {
    /// O aviso sem o conselho final: quanto a cena tem, quanto cabe e o que ficou de fora.
    pub fn resumo(&self) -> String {
        let mut t = String::new();
        self.escrever_resumo(&mut t).expect("escrever em String");
        t
    }

    fn escrever_resumo(&self, f: &mut impl fmt::Write) -> fmt::Result {
        let n = self.omitidos.len();
        write!(
            f,
            "A cena tem {}, acima do que a placa de vídeo aceita ({}). ",
            triangulos_em_texto(self.triangulos),
            triangulos_em_texto(self.limite_de_triangulos),
        )?;
        // Quais ficaram de fora, pelo nome (a pessoa precisa saber o que ocultar ou trocar).
        if self.nomes.is_empty() {
            write!(
                f,
                "{}",
                if n == 1 {
                    "1 objeto não é desenhado".to_string()
                } else {
                    format!("{n} objetos não são desenhados")
                }
            )?;
        } else {
            write!(
                f,
                "{} de fora do desenho: {}",
                if n == 1 { "Ficou" } else { "Ficaram" },
                lista_de_nomes(&self.nomes),
            )?;
        }
        let triangulos = triangulos_em_texto(self.triangulos_omitidos);
        if n == 1 {
            write!(f, " ({triangulos}).")?;
        } else {
            write!(f, " ({triangulos} no total).")?;
        }
        Ok(())
    }
}

impl fmt::Display for ExcessoDeMalha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tail = if self.decoracoes_omitidas == self.omitidos.len() {
            "as decorações mais pesadas"
        } else {
            "os objetos mais pesados"
        };
        self.escrever_resumo(f)?;
        write!(f, " Oculte ou troque {tail} para ver a cena inteira.")
    }
}

/// Os maiores buffers que a cena pede, em bytes: o de vértices e o de arestas (os dados por
/// vértice do Realista, 36 B por triângulo, e as listas de índices, 12 B, são menores que o de
/// vértices).
fn maiores_buffers(triangulos: u64, arestas: u64) -> u64 {
    (triangulos * BYTES_POR_TRIANGULO).max(arestas * BYTES_POR_ARESTA)
}

/// A cena como a GPU vai desenhá-la com `limite_bytes` por buffer: a própria cena se cabe (nada é
/// copiado), senão uma cópia em que os objetos mais pesados ficam com a malha vazia (ver o
/// módulo), e o aviso do que ficou de fora. Determinística: a ordem de saída é do maior número de
/// triângulos para o menor, o índice do objeto desempata.
pub fn ajustar_ao_limite(
    cena: Arc<CenaVista>,
    limite_bytes: u64,
) -> (Arc<CenaVista>, Option<ExcessoDeMalha>) {
    let triangulos: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    let arestas: u64 = cena
        .objetos
        .iter()
        .map(|o| o.malha.arestas.len() as u64)
        .sum();
    if maiores_buffers(triangulos, arestas) <= limite_bytes {
        return (cena, None);
    }
    // Candidatos à saída: decorações antes das chapas, do maior para o menor.
    let mut ordem: Vec<usize> = (0..cena.objetos.len())
        .filter(|&i| !cena.objetos[i].malha.triangulos.is_empty())
        .collect();
    ordem.sort_by_key(|&i| {
        let o = &cena.objetos[i];
        let e_decoracao = matches!(o.referencia, ReferenciaObjeto::Decoracao { .. });
        (!e_decoracao, std::cmp::Reverse(o.malha.triangulos.len()), i)
    });
    let (mut restam_t, mut restam_a) = (triangulos, arestas);
    let mut fora: HashSet<usize> = HashSet::new();
    let mut omitidos = Vec::new();
    let mut nomes = Vec::new();
    for i in ordem {
        if maiores_buffers(restam_t, restam_a) <= limite_bytes {
            break;
        }
        let m = &cena.objetos[i].malha;
        restam_t -= m.triangulos.len() as u64;
        restam_a -= m.arestas.len() as u64;
        fora.insert(i);
        omitidos.push(cena.objetos[i].id);
        nomes.push(cena.objetos[i].nome.clone());
    }
    let triangulos_omitidos = triangulos - restam_t;
    let decoracoes_omitidas = fora
        .iter()
        .filter(|&&i| {
            matches!(
                cena.objetos[i].referencia,
                ReferenciaObjeto::Decoracao { .. }
            )
        })
        .count();
    let objetos = cena
        .objetos
        .iter()
        .enumerate()
        .map(|(i, o)| ObjetoVista {
            id: o.id,
            referencia: o.referencia,
            nome: o.nome.clone(),
            malha: if fora.contains(&i) {
                MalhaMundo::default()
            } else {
                o.malha.clone()
            },
            caixa: o.caixa,
            papel: o.papel.clone(),
            dimensoes_mm: o.dimensoes_mm,
            portadora: o.portadora,
        })
        .collect();
    let ajustada = CenaVista {
        objetos,
        aparencias: cena.aparencias.clone(),
        texturas: cena.texturas.clone(),
        dimensoes_dos_grupos: cena.dimensoes_dos_grupos.clone(),
    };
    (
        Arc::new(ajustada),
        Some(ExcessoDeMalha {
            triangulos,
            limite_de_triangulos: limite_bytes / BYTES_POR_TRIANGULO,
            omitidos,
            nomes,
            triangulos_omitidos,
            decoracoes_omitidas,
        }),
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::Id;

    /// Uma malha de `n` triângulos (todos o mesmo, só para contar).
    fn malha(n: usize) -> MalhaMundo {
        MalhaMundo {
            posicoes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangulos: vec![[0, 1, 2]; n],
            cores: vec![[200, 200, 200, 255]; n],
            ..MalhaMundo::default()
        }
    }

    fn cena(tamanhos: &[(bool, usize)]) -> CenaVista {
        let mut c = CenaVista::vazia();
        for (i, (decoracao, n)) in tamanhos.iter().enumerate() {
            let referencia = if *decoracao {
                ReferenciaObjeto::Decoracao { malha: Id::novo() }
            } else {
                ReferenciaObjeto::Chapa {
                    chapa: Id::novo(),
                    movel: Id::novo(),
                }
            };
            c.adicionar(referencia, format!("obj{i}"), malha(*n));
        }
        c
    }

    #[test]
    fn cena_que_cabe_volta_a_mesma_sem_copia() {
        let c = Arc::new(cena(&[(false, 100), (true, 300)]));
        let (r, excesso) = ajustar_ao_limite(Arc::clone(&c), 400 * BYTES_POR_TRIANGULO);
        assert!(excesso.is_none());
        assert!(Arc::ptr_eq(&c, &r));
    }

    #[test]
    fn cena_acima_do_limite_deixa_de_fora_a_maior_decoracao_e_guarda_os_ids() {
        // 100 (chapa) + 300 + 150 (decorações) = 550; o limite é 420.
        let c = Arc::new(cena(&[(false, 100), (true, 300), (true, 150)]));
        let (r, excesso) = ajustar_ao_limite(Arc::clone(&c), 420 * BYTES_POR_TRIANGULO);
        let e = excesso.expect("a cena não cabe");
        assert_eq!(e.triangulos, 550);
        assert_eq!(e.limite_de_triangulos, 420);
        assert_eq!(e.omitidos, vec![2]);
        assert_eq!(e.triangulos_omitidos, 300);
        assert_eq!(e.decoracoes_omitidas, 1);
        // Os ids e os nomes ficam; só a malha do objeto de fora esvazia.
        assert_eq!(r.objetos.len(), 3);
        assert_eq!(r.objetos[1].id, 2);
        assert!(r.objetos[1].malha.triangulos.is_empty());
        assert_eq!(r.objetos[0].malha.triangulos.len(), 100);
        assert_eq!(r.objetos[2].malha.triangulos.len(), 150);
        // A cena do app não foi tocada.
        assert_eq!(c.objetos[1].malha.triangulos.len(), 300);
    }

    #[test]
    fn deixa_de_fora_so_o_necessario_e_chapa_so_em_ultimo_caso() {
        // Uma chapa enorme e duas decorações: as decorações saem primeiro, depois a chapa.
        let c = Arc::new(cena(&[(false, 500), (true, 100), (true, 80)]));
        let (r, e) = ajustar_ao_limite(Arc::clone(&c), 600 * BYTES_POR_TRIANGULO);
        assert_eq!(e.expect("não cabe").omitidos, vec![2]);
        assert_eq!(r.objetos[0].malha.triangulos.len(), 500);
        let (r, e) = ajustar_ao_limite(c, 450 * BYTES_POR_TRIANGULO);
        let e = e.expect("não cabe");
        assert_eq!(e.omitidos, vec![2, 3, 1]);
        assert_eq!(e.decoracoes_omitidas, 2);
        assert!(r.objetos.iter().all(|o| o.malha.triangulos.is_empty()));
    }

    #[test]
    fn a_escolha_e_deterministica_e_o_empate_vai_pelo_indice() {
        let c = Arc::new(cena(&[(true, 200), (true, 200), (true, 200)]));
        let a = ajustar_ao_limite(Arc::clone(&c), 450 * BYTES_POR_TRIANGULO).1;
        let b = ajustar_ao_limite(c, 450 * BYTES_POR_TRIANGULO).1;
        assert_eq!(a, b);
        assert_eq!(a.expect("não cabe").omitidos, vec![1]);
    }

    #[test]
    fn as_arestas_tambem_entram_na_conta() {
        let mut c = cena(&[(true, 10), (true, 10)]);
        // 10 triângulos cabem folgados; as arestas é que passam do limite.
        c.objetos[0].malha.arestas = vec![[0, 1]; 1000];
        let limite = 500 * BYTES_POR_ARESTA;
        let (r, e) = ajustar_ao_limite(Arc::new(c), limite);
        assert_eq!(e.expect("não cabe").omitidos, vec![1]);
        assert!(r.objetos[0].malha.arestas.is_empty());
    }

    #[test]
    fn a_mensagem_diz_quanto_a_cena_tem_quanto_cabe_e_o_que_ficou_de_fora_pelo_nome() {
        let e = ExcessoDeMalha {
            triangulos: 3_200_000,
            limite_de_triangulos: 2_796_202,
            omitidos: vec![5, 9],
            nomes: vec!["Escultura da sala".into(), "Sofá importado".into()],
            triangulos_omitidos: 1_300_000,
            decoracoes_omitidas: 2,
        };
        let t = e.to_string();
        assert_eq!(
            t,
            "A cena tem 3,2 milhões de triângulos, acima do que a placa de vídeo aceita \
             (2,8 milhões de triângulos). Ficaram de fora do desenho: Escultura da sala e Sofá \
             importado (1,3 milhão de triângulos no total). Oculte ou troque as decorações \
             mais pesadas para ver a cena inteira."
        );
        // O resumo é a mesma frase sem o conselho final (a prévia da importação usa só ele).
        assert!(!e.resumo().contains("Oculte"));
        assert_eq!(
            t,
            format!(
                "{} Oculte ou troque as decorações mais pesadas para ver a cena inteira.",
                e.resumo()
            )
        );
        // Uma só: singular e a contagem dela.
        let um = ExcessoDeMalha {
            triangulos: 2_893_908,
            limite_de_triangulos: 2_796_202,
            omitidos: vec![5],
            nomes: vec!["Escultura da sala".into()],
            triangulos_omitidos: 241_000,
            decoracoes_omitidas: 1,
        };
        let t = um.to_string();
        assert!(
            t.contains("Ficou de fora do desenho: Escultura da sala (241 mil triângulos)."),
            "{t}"
        );
        assert!(t.contains("2,9 milhões de triângulos"), "{t}");
        // Objetos que não são decorações (último caso): o texto não diz "decorações".
        let chapa = ExcessoDeMalha {
            decoracoes_omitidas: 0,
            ..um.clone()
        };
        assert!(chapa.to_string().contains("os objetos mais pesados"));
        // Sem nomes (aviso montado sem eles): só a contagem.
        let sem = ExcessoDeMalha {
            nomes: Vec::new(),
            omitidos: vec![1, 2],
            decoracoes_omitidas: 2,
            ..um
        };
        assert!(sem.to_string().contains("2 objetos não são desenhados"));
    }

    #[test]
    fn a_lista_de_nomes_cita_ate_tres_e_conta_o_resto() {
        let nomes = |n: usize| (1..=n).map(|i| format!("N{i}")).collect::<Vec<_>>();
        assert_eq!(lista_de_nomes(&nomes(1)), "N1");
        assert_eq!(lista_de_nomes(&nomes(2)), "N1 e N2");
        assert_eq!(lista_de_nomes(&nomes(3)), "N1, N2 e N3");
        assert_eq!(lista_de_nomes(&nomes(4)), "N1, N2, N3 e mais 1");
        assert_eq!(lista_de_nomes(&nomes(7)), "N1, N2, N3 e mais 4");
    }

    #[test]
    fn triangulos_em_portugues() {
        assert_eq!(triangulos_em_texto(0), "0 triângulos");
        assert_eq!(triangulos_em_texto(1), "1 triângulo");
        assert_eq!(triangulos_em_texto(900), "900 triângulos");
        // Sem "de" antes de "mil"; com "de" depois de "milhão".
        assert_eq!(triangulos_em_texto(43_690), "44 mil triângulos");
        assert_eq!(triangulos_em_texto(241_000), "241 mil triângulos");
        assert_eq!(triangulos_em_texto(241_300), "241 mil triângulos");
        assert_eq!(triangulos_em_texto(999_499), "999 mil triângulos");
        // 1 milhão e 1,x milhão no singular; de 2 em diante, no plural.
        assert_eq!(triangulos_em_texto(999_500), "1 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_000_000), "1 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_300_000), "1,3 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_940_000), "1,9 milhão de triângulos");
        assert_eq!(triangulos_em_texto(1_960_000), "2 milhões de triângulos");
        assert_eq!(triangulos_em_texto(2_000_000), "2 milhões de triângulos");
        assert_eq!(triangulos_em_texto(2_796_202), "2,8 milhões de triângulos");
        assert_eq!(triangulos_em_texto(2_893_908), "2,9 milhões de triângulos");
        assert_eq!(triangulos_em_texto(4_000_000), "4 milhões de triângulos");
    }

    #[test]
    fn os_nomes_dos_omitidos_vem_da_cena() {
        let c = Arc::new(cena(&[(false, 100), (true, 300), (true, 150)]));
        let (_, e) = ajustar_ao_limite(c, 420 * BYTES_POR_TRIANGULO);
        assert_eq!(e.expect("não cabe").nomes, vec!["obj1".to_string()]);
    }
}
