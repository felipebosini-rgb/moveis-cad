//! Mover e girar uma decoração (um [`ObjetoMalha`]) por números: X e Y do centro da caixa do modelo na
//! planta, a altura da base e o giro em torno do eixo vertical. A posição do objeto já guarda
//! translação e rotação 3×3 (o formato não muda).
//!
//! A referência é o **centro da caixa do modelo**, não a origem do arquivo (que pode estar longe do
//! modelo). Com `R` a rotação e `c` o centro da caixa sem posição (X e Y no meio da caixa, Z no
//! mínimo, que é a base), a translação é `ponto − R·c`: o giro acontece em torno de `c` e
//! [`Sessao::posicao_da_decoracao`] devolve o mesmo `ponto` que [`Sessao::posicionar_decoracao`]
//! recebeu. Para um giro puro em Z, a base da caixa girada fica na altura pedida e o centro da caixa
//! na planta fica no ponto pedido.
//!
//! Se a rotação tiver inclinação (outra rotação além do giro em Z, vinda de outra ferramenta; a
//! validação do projeto aceita qualquer rotação própria), o painel mostra o giro em Z aproximado
//! `θ = atan2(R[1][0], R[0][0])` e trocar o giro muda só essa parte: `R' = Rz(giro − θ)·R`, de modo
//! que a inclinação fica como está. Nesse caso a altura pedida vale para o centro de referência, não
//! para o ponto mais baixo da caixa girada.

use importador::Cena;
use modelo::{Id, ObjetoMalha, Transformacao};
use vista3d::{ChaveCena, caixa_da_decoracao};

use super::Sessao;

/// Maior valor, em mm (em módulo), de X, Y e da altura da base. Passa disso: recusa.
pub const LIMITE_DE_POSICAO_MM: f64 = 1.0e7;

/// Diferença em mm abaixo da qual a posição já é a pedida (não entra no histórico).
const TOLERANCIA_MM: f64 = 1e-6;
/// Diferença em graus abaixo da qual o giro já é o pedido.
const TOLERANCIA_GRAUS: f64 = 1e-9;
/// Diferença entre matrizes abaixo da qual a rotação é só o giro em Z (sem inclinação).
const TOLERANCIA_SEM_INCLINACAO: f64 = 1e-9;

type Matriz = [[f64; 3]; 3];

/// Por que a decoração não foi movida. O projeto **não** muda.
#[derive(Debug)]
pub enum ErroDecoracao {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O objeto não está no projeto.
    Inexistente,
    /// O modelo da decoração não está na sessão (o arquivo não se lê): não há caixa para girar em
    /// torno dela, e o painel fica desligado.
    SemModelo,
    /// X, Y, altura da base ou giro que não são um número finito, ou que passam do limite. A frase
    /// diz qual campo e por quê.
    Invalido(String),
    /// O projeto recusou a mudança.
    Projeto(modelo::Erro),
}

impl std::fmt::Display for ErroDecoracao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDecoracao::SomenteLeitura => write!(f, "o projeto está aberto só para leitura"),
            ErroDecoracao::Inexistente => write!(f, "a decoração não está no projeto"),
            ErroDecoracao::SemModelo => write!(
                f,
                "o modelo da decoração não está no projeto aberto (não há o que girar)"
            ),
            ErroDecoracao::Invalido(motivo) => write!(f, "{motivo}"),
            ErroDecoracao::Projeto(e) => write!(f, "o projeto recusou a mudança: {e}"),
        }
    }
}

impl Sessao {
    /// A posição da decoração para o painel: X e Y do centro da caixa do modelo na planta, a altura
    /// da base (mm) e o giro em Z (graus, em [0, 360)). `None` se o objeto não está no projeto ou o
    /// modelo não está na sessão (o painel fica desligado).
    pub fn posicao_da_decoracao(&self, id: Id<ObjetoMalha>) -> Option<(f64, f64, f64, f64)> {
        let objeto = self.projeto.obter(id)?;
        let cena = self.importadas.get(&ChaveCena::do_objeto(objeto))?;
        let p = objeto.posicao.aplicar(centro_de_referencia(cena));
        Some((p[0], p[1], p[2], angulo_em_z(&objeto.posicao.rotacao)))
    }

    /// Põe a decoração com o centro da caixa do modelo em `(x_mm, y_mm)`, a base na altura
    /// `base_z_mm` e o giro em Z `rotacao_z_graus` (normalizado para [0, 360)), **num passo só** de
    /// desfazer, "Mover <nome>". Se já está assim (dentro de 1 µm e 1e-9°), não faz nada e não entra
    /// no histórico.
    ///
    /// Recusa, sem mudar nada: projeto só para leitura; valor que não é número finito ou que passa de
    /// [`LIMITE_DE_POSICAO_MM`] em módulo; objeto que não é do projeto; modelo que não está na sessão.
    pub fn posicionar_decoracao(
        &mut self,
        id: Id<ObjetoMalha>,
        x_mm: f64,
        y_mm: f64,
        base_z_mm: f64,
        rotacao_z_graus: f64,
    ) -> Result<(), ErroDecoracao> {
        if self.somente_leitura {
            return Err(ErroDecoracao::SomenteLeitura);
        }
        conferir_mm("X", x_mm)?;
        conferir_mm("Y", y_mm)?;
        conferir_mm("altura da base", base_z_mm)?;
        if !rotacao_z_graus.is_finite() {
            return Err(ErroDecoracao::Invalido("o giro não é um número".into()));
        }
        let objeto = self.projeto.obter(id).ok_or(ErroDecoracao::Inexistente)?;
        let cena = self
            .importadas
            .get(&ChaveCena::do_objeto(objeto))
            .ok_or(ErroDecoracao::SemModelo)?;
        let nome = objeto.nome.clone();
        let atual = objeto.posicao;
        let centro = centro_de_referencia(cena);
        let giro = normalizar_graus(rotacao_z_graus);

        let agora = atual.aplicar(centro);
        let ja_esta = (agora[0] - x_mm).abs() <= TOLERANCIA_MM
            && (agora[1] - y_mm).abs() <= TOLERANCIA_MM
            && (agora[2] - base_z_mm).abs() <= TOLERANCIA_MM
            && diferenca_de_graus(angulo_em_z(&atual.rotacao), giro) <= TOLERANCIA_GRAUS;
        if ja_esta {
            return Ok(());
        }

        let rotacao = girar_em_z(&atual.rotacao, giro);
        // A translação faz o centro de referência cair no ponto pedido: `t = ponto − R·c`.
        let no_centro = Transformacao {
            translacao: [0.0; 3],
            rotacao,
        }
        .aplicar(centro);
        let nova = Transformacao {
            translacao: [
                x_mm - no_centro[0],
                y_mm - no_centro[1],
                base_z_mm - no_centro[2],
            ],
            rotacao,
        };
        let ((), registro) = self
            .projeto
            .transacao(&format!("Mover {nome}"), move |tx| {
                tx.alterar(id, |o| o.posicao = nova)?;
                Ok(())
            })
            .map_err(ErroDecoracao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = format!("Movido: {nome}");
        Ok(())
    }
}

/// Confere um valor em mm: finito e dentro de [`LIMITE_DE_POSICAO_MM`] em módulo.
fn conferir_mm(campo: &str, valor: f64) -> Result<(), ErroDecoracao> {
    if !valor.is_finite() {
        return Err(ErroDecoracao::Invalido(format!(
            "{campo}: o valor não é um número"
        )));
    }
    if valor.abs() > LIMITE_DE_POSICAO_MM {
        return Err(ErroDecoracao::Invalido(format!(
            "{campo}: {valor} mm passa do limite de 10 km"
        )));
    }
    Ok(())
}

/// O ponto de referência do giro e da posição, no referencial do modelo sem posição: X e Y no meio
/// da caixa e Z no mínimo (a base). Sem geometria, a origem (igual à importação).
fn centro_de_referencia(cena: &Cena) -> [f64; 3] {
    let caixa = caixa_da_decoracao(cena);
    if caixa.e_vazia() {
        return [0.0; 3];
    }
    [
        (caixa.min[0] + caixa.max[0]) / 2.0,
        (caixa.min[1] + caixa.max[1]) / 2.0,
        caixa.min[2],
    ]
}

/// O graus em [0, 360), com o ruído de ponto flutuante (perto de um inteiro) arredondado.
fn normalizar_graus(graus: f64) -> f64 {
    // `+ 0.0` tira o sinal de zero (−0.0 vira 0.0).
    let g = graus.rem_euclid(360.0) + 0.0;
    let inteiro = g.round();
    let g = if (g - inteiro).abs() < TOLERANCIA_GRAUS {
        inteiro
    } else {
        g
    };
    if g >= 360.0 { 0.0 } else { g }
}

/// A diferença entre dois ângulos em graus, pelo menor caminho (0 a 180).
fn diferenca_de_graus(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// O giro em Z da rotação, em graus em [0, 360): `R = Rz(θ)·Q` com `Q[1][0] = 0`, então
/// `θ = atan2(R[1][0], R[0][0])`. Exato nos múltiplos de 90° (a matriz de [`Transformacao::rotacao_z`]).
///
/// Quando o eixo X do modelo fica (quase) vertical, `R[0][0]` e `R[1][0]` somem e o ângulo não
/// sai deles: lê pela coluna Y, `θ = atan2(−R[0][1], R[1][1])`.
fn angulo_em_z(r: &Matriz) -> f64 {
    if r[1][0].hypot(r[0][0]) < 1e-6 {
        return normalizar_graus((-r[0][1]).atan2(r[1][1]).to_degrees());
    }
    normalizar_graus(r[1][0].atan2(r[0][0]).to_degrees())
}

/// A rotação com o giro em Z trocado para `giro`, mantendo a inclinação que ela já tenha. Sem
/// inclinação (a matriz é só o giro em Z), dá a matriz exata de `Transformacao::rotacao_z(giro)`.
fn girar_em_z(atual: &Matriz, giro: f64) -> Matriz {
    let theta = angulo_em_z(atual);
    let so_em_z = Transformacao::rotacao_z(theta).rotacao;
    if matrizes_perto(atual, &so_em_z) {
        return Transformacao::rotacao_z(giro).rotacao;
    }
    // `R = Rz(θ)·Q`, então `Rz(giro)·Q = Rz(giro − θ)·R`.
    multiplicar(&Transformacao::rotacao_z(giro - theta).rotacao, atual)
}

fn matrizes_perto(a: &Matriz, b: &Matriz) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .all(|(x, y)| (x - y).abs() <= TOLERANCIA_SEM_INCLINACAO)
}

fn multiplicar(a: &Matriz, b: &Matriz) -> Matriz {
    let mut m = [[0.0; 3]; 3];
    for (i, linha) in m.iter_mut().enumerate() {
        for (j, celula) in linha.iter_mut().enumerate() {
            *celula = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn normaliza_o_giro_para_zero_a_360() {
        assert!(perto(normalizar_graus(-90.0), 270.0));
        assert!(perto(normalizar_graus(450.0), 90.0));
        assert!(perto(normalizar_graus(360.0), 0.0));
        assert!(perto(normalizar_graus(-0.0), 0.0));
        assert!(perto(normalizar_graus(89.999_999_999_9), 90.0));
        assert!(normalizar_graus(-1e-15) < 360.0);
        assert_eq!(normalizar_graus(-1e-15), 0.0);
    }

    #[test]
    fn le_o_giro_de_volta_da_matriz_de_um_giro_em_z() {
        for g in [0.0, 30.0, 90.0, 180.0, 270.0, 359.0] {
            let r = Transformacao::rotacao_z(g).rotacao;
            assert!(perto(angulo_em_z(&r), g), "{g}");
        }
    }

    #[test]
    fn trocar_o_giro_de_uma_rotacao_inclinada_preserva_a_inclinacao() {
        // Rz(30°)·Rx(20°): a inclinação em X fica depois de trocar o giro em Z para 120°.
        let inclinada = multiplicar(&Transformacao::rotacao_z(30.0).rotacao, &rotacao_x(20.0));
        assert!(perto(angulo_em_z(&inclinada), 30.0));
        let nova = girar_em_z(&inclinada, 120.0);
        // A nova é Rz(120°)·Q, com o mesmo Q de antes.
        let q_antes = multiplicar(&Transformacao::rotacao_z(-30.0).rotacao, &inclinada);
        let q_depois = multiplicar(&Transformacao::rotacao_z(-120.0).rotacao, &nova);
        for (a, b) in q_antes.iter().flatten().zip(q_depois.iter().flatten()) {
            assert!(perto(*a, *b), "a inclinação mudou: {a} vs {b}");
        }
        assert!(perto(angulo_em_z(&nova), 120.0));
    }

    #[test]
    fn giro_sem_inclinacao_e_a_matriz_exata() {
        let r = girar_em_z(&Transformacao::identidade().rotacao, 90.0);
        assert_eq!(r, Transformacao::rotacao_z(90.0).rotacao);
    }

    #[test]
    fn eixo_x_vertical_le_o_giro_pela_coluna_y() {
        // Q = Ry(90°) (o eixo X do modelo fica vertical); o giro em Z tem de ser lido mesmo assim.
        let ry90: Matriz = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        assert!(perto(angulo_em_z(&ry90), 0.0));
        let girada = girar_em_z(&ry90, 90.0);
        assert!(perto(angulo_em_z(&girada), 90.0));
        // Pedir 90° de novo não gira mais.
        let de_novo = girar_em_z(&girada, 90.0);
        for (a, b) in girada.iter().flatten().zip(de_novo.iter().flatten()) {
            assert!(perto(*a, *b), "girou de novo: {a} vs {b}");
        }
    }

    fn rotacao_x(graus: f64) -> Matriz {
        let (s, c) = graus.to_radians().sin_cos();
        [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
    }
}
