//! Gerador de G-code: a trajetória de uma chapa (ver [`crate::trajetoria`]) vira o texto de um
//! programa, no dialeto do cadastro da máquina ([`ConfigGcode`](crate::maquina::ConfigGcode)).
//!
//! Cada linha do cadastro é um modelo com variáveis entre chaves, e o gerador só troca as variáveis
//! pelos números. Textos do projeto (obra, material, nome de ferramenta, número da peça) não entram
//! em modelo: saem só em comentário, limpos por [`limpar_comentario`].
//!
//! Coordenadas: o zero da chapa fica no canto inferior esquerdo, com `x` ao longo do comprimento e
//! `y` ao longo da largura; o Z é zero no topo e negativo para dentro. A conta da mesa (giro, canto
//! do zero e zero do Z) está em [`Gerador::converter`]. Medidas em micrômetros (`i64`); só o ângulo
//! do arco é `f64`.
//!
//! O programa é de ponto de partida, marcado "não validado": quem valida é a máquina, no ar e em
//! material de sacrifício.

use std::f64::consts::{PI, TAU};
use std::fmt;

use crate::maquina::{
    ConfigGcode, ConfigMaquina, EixoDaMesa, EstiloDeComentario, Ferramenta, FimDeLinha,
    ModoDosArcos, ZeroZ, validar_gcode,
};
use crate::perfil::Canto;
use crate::trajetoria::{Movimento, Operacao, TipoDeOperacao};

/// Arco com corda até esta (µm) vira reta até o fim: ver [`escrever_programa`].
const CORDA_DE_RETA: i64 = 50;
/// Corda até esta (µm) pode ter as pontas invertidas só pelo arredondamento da trajetória: a volta
/// quase inteira que a conta do ângulo mostra não existe.
const CORDA_DE_ARREDONDAMENTO: i64 = 4;
/// Flecha máxima de cada segmento do modo `SoRetas`, em µm.
const FLECHA_MAXIMA: f64 = 10.0;
/// Menor segmento do modo `SoRetas`, em passos do texto (50 µm com 2 casas, 5 com 3). Num círculo de
/// décimos de milímetro, segmento menor que isso some no arredondamento: a ferramenta ficaria parada ou
/// voltaria sobre o corte.
const PASSOS_POR_SEGMENTO: f64 = 5.0;
/// Quanto o extremo de um arco pode passar do curso, em µm. As pontas e o centro já vêm arredondados
/// ao micrômetro, então o extremo calculado de um arco que encosta no limite erra até cerca de 1 µm.
const FOLGA_DO_EXTREMO: f64 = 2.0;
/// Tamanho máximo de um comentário, depois de limpo.
const COMENTARIO_MAXIMO: usize = 70;

/// O que o gerador precisa de uma chapa. Medidas em micrômetros.
pub struct Programa<'a> {
    /// As operações da chapa, na ordem de execução (a trajetória de [`crate::trajetoria`]).
    pub operacoes: &'a [Operacao],
    /// O cadastro da máquina: mesa, zero do Z e ferramentas.
    pub maquina: &'a ConfigMaquina,
    /// O dialeto: os modelos de linha e o estilo dos comentários.
    pub config: &'a ConfigGcode,
    /// Comprimento, largura e espessura da chapa.
    pub comprimento: i64,
    pub largura: i64,
    pub espessura: i64,
    /// Nome da obra e do material: só saem em comentário, limpos.
    pub obra: &'a str,
    pub material: &'a str,
    /// Número da chapa (a partir de 1) e total de chapas do plano.
    pub numero: usize,
    pub total: usize,
}

/// Por que o programa não sai.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroGcode {
    /// Um movimento sai do curso da mesa, depois de convertido para a máquina. `valor` em µm.
    ForaDoCurso {
        peca: String,
        eixo: char,
        valor: i64,
    },
    /// Defeito do programa ou do cadastro, que a trajetória deveria ter barrado.
    Interno(String),
}

impl fmt::Display for ErroGcode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroGcode::ForaDoCurso { peca, eixo, valor } => write!(
                f,
                "peça {peca}: o eixo {eixo} vai a {} mm, fora do curso da mesa",
                mm_texto(*valor)
            ),
            ErroGcode::Interno(motivo) => write!(f, "erro interno do G-code: {motivo}"),
        }
    }
}

impl std::error::Error for ErroGcode {}

/// Converte as operações de uma chapa no texto do programa, com o fim de linha do cadastro.
///
/// Cadastro que não passa na validação, chapa sem operação, ferramenta fora do cadastro, operação que
/// não começa e termina na altura segura e arco maior que meia volta viram [`ErroGcode::Interno`].
/// Movimento fora do curso, no fim ou no meio do arco, vira [`ErroGcode::ForaDoCurso`].
///
/// Arco com corda de até 50 µm sai como reta até o fim: com o ponto final quase em cima do inicial, o
/// arredondamento pode inverter a ordem dos dois, e a máquina leria uma volta inteira. Só a corda de
/// até 4 µm pode ter sido invertida por ele: acima disso, um arco de mais de meia volta é mesmo um arco
/// grande, e trocá-lo por uma reta de centésimos deixaria a volta sem cortar. É erro.
///
/// Nada sai pela metade: o erro vale para o programa inteiro.
pub fn escrever_programa(p: &Programa<'_>) -> Result<String, ErroGcode> {
    let mut erros = Vec::new();
    validar_gcode(p.config, &p.maquina.mesa, &mut erros);
    if let Some(primeiro) = erros.first() {
        return Err(ErroGcode::Interno(format!(
            "cadastro do G-code inválido ({}): {}",
            primeiro.campo, primeiro.mensagem
        )));
    }
    // Sem operação não há troca nem altura conhecida, e o `fim` do cadastro pode ter X e Y.
    if p.operacoes.is_empty() {
        return Err(ErroGcode::Interno("chapa sem nenhuma operação".to_owned()));
    }
    let mut gerador = Gerador::novo(p);
    gerador.escrever()?;
    Ok(gerador.texto())
}

/// O que a máquina sabe da própria posição, linha a linha.
#[derive(Default)]
struct Estado {
    /// Ferramenta em uso, pela posição no cadastro. `None` antes da primeira troca.
    ferramenta: Option<u32>,
    /// Última posição de X e Y, em micrômetros da máquina e sem arredondar. `None` depois da troca.
    xy: Option<(i64, i64)>,
    /// Última altura do Z, em micrômetros da máquina. `None` depois da troca.
    z: Option<i64>,
}

/// Um arco já na máquina (µm, sem arredondar).
struct ArcoNaMaquina {
    cx: i64,
    cy: i64,
    raio: f64,
    /// Ângulo do ponto inicial, em radianos.
    a0: f64,
    /// Ângulo varrido no sentido pedido, em radianos (de 0 a 2π).
    varrido: f64,
    horario: bool,
    /// Z do ponto inicial, e o ponto final `(x, y, z)`.
    z0: i64,
    fim: (i64, i64, i64),
}

struct Gerador<'p, 'a> {
    p: &'p Programa<'a>,
    /// Tamanho de um passo do texto, em micrômetros: 1 com 3 casas, 10 com 2.
    passo: i64,
    linhas: Vec<String>,
    estado: Estado,
}

impl<'p, 'a> Gerador<'p, 'a> {
    fn novo(p: &'p Programa<'a>) -> Self {
        // O cadastro já foi validado: as casas são 2 ou 3.
        let passo = 10i64.pow(3 - u32::from(p.config.casas_decimais));
        Gerador {
            p,
            passo,
            linhas: Vec::new(),
            estado: Estado::default(),
        }
    }

    fn texto(self) -> String {
        let fim = match self.p.config.fim_de_linha {
            FimDeLinha::Crlf => "\r\n",
            FimDeLinha::Lf => "\n",
        };
        let mut texto = String::new();
        for linha in self.linhas {
            texto.push_str(&linha);
            texto.push_str(fim);
        }
        texto
    }

    /// Número de passos de um valor em micrômetros, metade para longe do zero.
    fn passos(&self, um: i64) -> i64 {
        arredondar(um, self.passo)
    }

    /// O número como sai no texto: arredondado e com as casas do cadastro.
    fn numero(&self, um: i64) -> String {
        texto_numero(self.passos(um), self.p.config.casas_decimais)
    }

    /// Converte um ponto da chapa (µm) para a máquina (µm): a chapa vista de cima, o giro do
    /// comprimento em Y (anti-horário, sem espelho) e o canto da mesa onde fica o zero.
    fn converter(&self, x: i64, y: i64) -> (i64, i64) {
        let mesa = &self.p.maquina.mesa;
        let (comprimento, largura) = (self.p.comprimento, self.p.largura);
        let (xm, ym, w, h) = match mesa.comprimento_da_chapa_em {
            EixoDaMesa::X => (x, y, comprimento, largura),
            EixoDaMesa::Y => (largura - y, x, largura, comprimento),
        };
        match mesa.origem {
            Canto::InferiorEsquerdo => (xm, ym),
            Canto::InferiorDireito => (xm - w, ym),
            Canto::SuperiorEsquerdo => (xm, ym - h),
            Canto::SuperiorDireito => (xm - w, ym - h),
        }
    }

    /// Z da máquina: o da chapa, ou o da face da mesa de sacrifício (a espessura a mais).
    fn converter_z(&self, z: i64) -> i64 {
        match self.p.maquina.mesa.zero_z {
            ZeroZ::TopoDaChapa => z,
            ZeroZ::MesaDeSacrificio => z + self.p.espessura,
        }
    }

    /// A altura segura, no Z da máquina.
    fn altura_segura(&self) -> i64 {
        self.converter_z(i64::from(self.p.maquina.mesa.altura_segura.um()))
    }

    /// A altura das viagens longas (antes do primeiro corte e depois do último de cada ferramenta), no Z
    /// da máquina.
    fn altura_de_troca(&self) -> i64 {
        self.converter_z(i64::from(self.p.config.altura_de_troca.um()))
    }

    /// Sobe à altura de troca. A linha sai sempre, mesmo que o Z já seja esse.
    fn subir_para_a_troca(&mut self) -> Result<(), ErroGcode> {
        let altura = self.altura_de_troca();
        self.linha_z(altura)?;
        self.estado.z = Some(altura);
        Ok(())
    }

    /// O curso permitido, em micrômetros da máquina: `((menor X, maior X), (menor Y, maior Y))`.
    fn curso(&self) -> ((i64, i64), (i64, i64)) {
        let mesa = &self.p.maquina.mesa;
        let tx = i64::from(mesa.tamanho_x.um());
        let ty = i64::from(mesa.tamanho_y.um());
        match mesa.origem {
            Canto::InferiorEsquerdo => ((0, tx), (0, ty)),
            Canto::InferiorDireito => ((-tx, 0), (0, ty)),
            Canto::SuperiorEsquerdo => ((0, tx), (-ty, 0)),
            Canto::SuperiorDireito => ((-tx, 0), (-ty, 0)),
        }
    }

    /// Confere que o X e o Y (em micrômetros da máquina, como saem no texto) cabem no curso da mesa.
    fn conferir_curso(&self, peca: &str, x: i64, y: i64) -> Result<(), ErroGcode> {
        let (curso_x, curso_y) = self.curso();
        for (eixo, valor, (menor, maior)) in [('X', x, curso_x), ('Y', y, curso_y)] {
            let valor = self.passos(valor) * self.passo;
            if valor < menor || valor > maior {
                return Err(ErroGcode::ForaDoCurso {
                    peca: peca.to_owned(),
                    eixo,
                    valor,
                });
            }
        }
        Ok(())
    }

    /// Confere os extremos do arco: os pontos a 0°, 90°, 180° e 270° do centro por onde ele passa. As
    /// duas pontas podem estar no curso e o meio do arco, fora. Vale igual para o arco dividido em
    /// retas.
    fn conferir_extremos(&self, peca: &str, arco: &ArcoNaMaquina) -> Result<(), ErroGcode> {
        let (curso_x, curso_y) = self.curso();
        let extremos = [
            (0.0, 'X', arco.cx as f64 + arco.raio, curso_x),
            (PI / 2.0, 'Y', arco.cy as f64 + arco.raio, curso_y),
            (PI, 'X', arco.cx as f64 - arco.raio, curso_x),
            (3.0 * PI / 2.0, 'Y', arco.cy as f64 - arco.raio, curso_y),
        ];
        for (angulo, eixo, valor, (menor, maior)) in extremos {
            let ate_ele = if arco.horario {
                (arco.a0 - angulo).rem_euclid(TAU)
            } else {
                (angulo - arco.a0).rem_euclid(TAU)
            };
            let fora =
                valor < menor as f64 - FOLGA_DO_EXTREMO || valor > maior as f64 + FOLGA_DO_EXTREMO;
            if ate_ele < arco.varrido && fora {
                return Err(ErroGcode::ForaDoCurso {
                    peca: peca.to_owned(),
                    eixo,
                    valor: valor.round() as i64,
                });
            }
        }
        Ok(())
    }

    fn emitir(&mut self, modelo: &str, valores: &[(&str, String)]) -> Result<(), ErroGcode> {
        let linha = substituir(modelo, valores)?;
        self.linhas.push(linha);
        Ok(())
    }

    /// Escreve um comentário no estilo do cadastro, limpo e cortado.
    fn comentario(&mut self, texto: &str) {
        let texto = limpar_comentario(texto);
        match self.p.config.comentarios {
            EstiloDeComentario::Parenteses => self.linhas.push(format!("({texto})")),
            EstiloDeComentario::PontoEVirgula => self.linhas.push(format!("; {texto}")),
            EstiloDeComentario::Nenhum => {}
        }
    }

    /// Um comentário com um texto do projeto no meio. Se não cabe tudo, quem é cortado é o texto do
    /// projeto: as medidas e a rotação que vêm depois dele não podem sumir.
    fn comentario_com(&mut self, antes: &str, livre: &str, depois: &str) {
        let resto =
            COMENTARIO_MAXIMO.saturating_sub(antes.chars().count() + depois.chars().count());
        let livre: String = limpar_comentario(livre).chars().take(resto).collect();
        self.comentario(&format!("{antes}{livre}{depois}"));
    }

    /// As variáveis de sequência: a altura segura e a de troca (no Z da máquina) e a espessura.
    fn valores_de_sequencia(&self) -> Vec<(&'static str, String)> {
        vec![
            ("z_seguro", self.numero(self.altura_segura())),
            ("z_de_troca", self.numero(self.altura_de_troca())),
            ("espessura", self.numero(self.p.espessura)),
        ]
    }

    fn cabecalho(&mut self) -> Result<(), ErroGcode> {
        let p = self.p;
        let inicio = p.config.inicio.as_slice();
        // Um `%` na primeira linha do início sai antes de tudo, inclusive dos comentários.
        let (com_percento, resto) = match inicio.split_first() {
            Some((primeira, resto)) if primeira.as_str() == "%" => (true, resto),
            _ => (false, inicio),
        };
        if com_percento {
            self.linhas.push("%".to_owned());
        }
        let mesa = &p.maquina.mesa;
        self.comentario("Axiordos Arq - PROGRAMA NAO VALIDADO EM MAQUINA");
        self.comentario("Teste no ar e em material de sacrificio antes de cortar");
        self.comentario_com("Obra: ", p.obra, "");
        self.comentario_com(
            &format!("Chapa {} de {}: ", p.numero, p.total),
            p.material,
            &format!(
                " {} x {} x {} mm",
                mm_texto(p.comprimento),
                mm_texto(p.largura),
                mm_texto(p.espessura)
            ),
        );
        self.comentario(&format!(
            "Zero: canto {} da chapa, {}",
            nome_do_canto(mesa.origem),
            texto_do_zero(mesa.zero_z)
        ));
        for posicao in ferramentas_usadas(p.operacoes) {
            let f = achar_ferramenta(p.maquina, posicao, "(cabeçalho)")?;
            self.comentario_com(
                &format!("T{} ", f.posicao),
                &f.nome,
                &format!(
                    " D{} mm {} rpm",
                    mm_texto(i64::from(f.diametro.um())),
                    f.rotacao
                ),
            );
        }
        let valores = self.valores_de_sequencia();
        for linha in resto {
            self.emitir(linha, &valores)?;
        }
        Ok(())
    }

    fn escrever(&mut self) -> Result<(), ErroGcode> {
        let p = self.p;
        self.cabecalho()?;
        for operacao in p.operacoes {
            self.operacao(operacao)?;
        }
        self.subir_para_a_troca()?;
        let valores = self.valores_de_sequencia();
        for linha in &p.config.fim_da_ferramenta {
            self.emitir(linha, &valores)?;
        }
        for linha in &p.config.fim {
            self.emitir(linha, &valores)?;
        }
        Ok(())
    }

    fn operacao(&mut self, op: &Operacao) -> Result<(), ErroGcode> {
        let p = self.p;
        conferir_operacao(op, i64::from(p.maquina.mesa.altura_segura.um()))?;
        if self.estado.ferramenta != Some(op.ferramenta) {
            let ferramenta = achar_ferramenta(p.maquina, op.ferramenta, &op.peca)?;
            let valores = self.valores_de_sequencia();
            // Na primeira troca não há ferramenta para desligar.
            if self.estado.ferramenta.is_some() {
                self.subir_para_a_troca()?;
                for linha in &p.config.fim_da_ferramenta {
                    self.emitir(linha, &valores)?;
                }
            }
            self.comentario_com(&format!("T{} ", ferramenta.posicao), &ferramenta.nome, "");
            let mut troca = valores;
            troca.push(("t", ferramenta.posicao.to_string()));
            troca.push(("rpm", ferramenta.rotacao.to_string()));
            for linha in &p.config.troca {
                self.emitir(linha, &troca)?;
            }
            self.estado.ferramenta = Some(op.ferramenta);
            self.estado.xy = None;
            // Depois da troca a posição é desconhecida: a ferramenta pode estar baixa, ou no alto e em
            // cima do magazine ou de uma pinça. Ela vai ao primeiro ponto na altura de troca, e só lá
            // desce à altura segura (o rápido da operação desce depois do X e Y).
            self.subir_para_a_troca()?;
        }
        self.comentario_com("", &op.peca, &format!(" {}", texto_do_tipo(op.tipo)));
        for movimento in &op.movimentos {
            self.movimento(&op.peca, movimento)?;
        }
        Ok(())
    }

    fn movimento(&mut self, peca: &str, m: &Movimento) -> Result<(), ErroGcode> {
        match *m {
            Movimento::Rapido { x, y, z } => self.rapido(peca, x, y, z),
            Movimento::Corte { x, y, z, avanco } => self.corte(peca, x, y, z, avanco),
            Movimento::Arco {
                x,
                y,
                z,
                cx,
                cy,
                horario,
                avanco,
            } => self.arco(peca, (x, y, z), (cx, cy), horario, avanco),
        }
    }

    /// Rápido: só o que muda é escrito. Se o Z sobe, ele vai antes do X e Y; se desce, depois.
    fn rapido(&mut self, peca: &str, x: i64, y: i64, z: i64) -> Result<(), ErroGcode> {
        let (x, y) = self.converter(x, y);
        let z = self.converter_z(z);
        self.conferir_curso(peca, x, y)?;
        let xy_muda = match self.estado.xy {
            None => true,
            Some((px, py)) => {
                self.passos(px) != self.passos(x) || self.passos(py) != self.passos(y)
            }
        };
        let (z_muda, sobe) = match self.estado.z {
            None => (true, true),
            Some(pz) => (
                self.passos(pz) != self.passos(z),
                self.passos(z) > self.passos(pz),
            ),
        };
        if z_muda && sobe {
            self.linha_z(z)?;
            if xy_muda {
                self.linha_xy(x, y)?;
            }
        } else if z_muda {
            if xy_muda {
                self.linha_xy(x, y)?;
            }
            self.linha_z(z)?;
        } else if xy_muda {
            self.linha_xy(x, y)?;
        }
        self.estado.xy = Some((x, y));
        self.estado.z = Some(z);
        Ok(())
    }

    fn linha_z(&mut self, z: i64) -> Result<(), ErroGcode> {
        let p = self.p;
        let valor = self.numero(z);
        self.emitir(&p.config.rapido_z, &[("z", valor)])
    }

    fn linha_xy(&mut self, x: i64, y: i64) -> Result<(), ErroGcode> {
        let p = self.p;
        let valores = [("x", self.numero(x)), ("y", self.numero(y))];
        self.emitir(&p.config.rapido_xy, &valores)
    }

    fn linha_corte(&mut self, x: i64, y: i64, z: i64, avanco: u32) -> Result<(), ErroGcode> {
        let p = self.p;
        let valores = [
            ("x", self.numero(x)),
            ("y", self.numero(y)),
            ("z", self.numero(z)),
            ("f", avanco.to_string()),
        ];
        self.emitir(&p.config.corte, &valores)
    }

    /// Corte em linha reta, sempre uma linha, mesmo que nada mude.
    fn corte(&mut self, peca: &str, x: i64, y: i64, z: i64, avanco: u32) -> Result<(), ErroGcode> {
        let (x, y) = self.converter(x, y);
        let z = self.converter_z(z);
        self.conferir_curso(peca, x, y)?;
        self.linha_corte(x, y, z, avanco)?;
        self.estado.xy = Some((x, y));
        self.estado.z = Some(z);
        Ok(())
    }

    /// Arco do ponto atual até `fim` (x, y, z da chapa), com centro em `centro` (x, y da chapa).
    fn arco(
        &mut self,
        peca: &str,
        fim: (i64, i64, i64),
        centro: (i64, i64),
        horario: bool,
        avanco: u32,
    ) -> Result<(), ErroGcode> {
        let p = self.p;
        let (x1, y1) = self.converter(fim.0, fim.1);
        let z1 = self.converter_z(fim.2);
        let (cx, cy) = self.converter(centro.0, centro.1);
        let (x0, y0) = self
            .estado
            .xy
            .ok_or_else(|| ErroGcode::Interno(format!("arco sem ponto inicial na peça {peca}")))?;
        let z0 = self.estado.z.ok_or_else(|| {
            ErroGcode::Interno(format!("arco sem altura conhecida na peça {peca}"))
        })?;
        let passo = self.passo;
        let (s0x, s0y) = (self.passos(x0), self.passos(y0));
        let (s1x, s1y) = (self.passos(x1), self.passos(y1));
        // Corda com os valores originais, ou com os arredondados: se uma das duas é curta, vira reta.
        let limite = i128::from(CORDA_DE_RETA).pow(2);
        let quadrado_da_corda = |ax: i64, ay: i64, bx: i64, by: i64| {
            let (dx, dy) = (
                i128::from(bx) - i128::from(ax),
                i128::from(by) - i128::from(ay),
            );
            dx * dx + dy * dy
        };
        let corda_original = quadrado_da_corda(x0, y0, x1, y1);
        let corda_arredondada =
            quadrado_da_corda(s0x * passo, s0y * passo, s1x * passo, s1y * passo);
        let curta = corda_original <= limite || corda_arredondada <= limite;
        let pontas_juntas = corda_original <= i128::from(CORDA_DE_ARREDONDAMENTO).pow(2);
        let raio = ((x0 - cx) as f64).hypot((y0 - cy) as f64);
        if raio <= 0.0 && !pontas_juntas {
            return Err(ErroGcode::Interno(format!(
                "arco de raio zero na peça {peca}"
            )));
        }
        let a0 = ((y0 - cy) as f64).atan2((x0 - cx) as f64);
        let a1 = ((y1 - cy) as f64).atan2((x1 - cx) as f64);
        let varrido = if horario {
            (a0 - a1).rem_euclid(TAU)
        } else {
            (a1 - a0).rem_euclid(TAU)
        };
        // Folga para o arredondamento do próprio centro, em radianos.
        let folga = (4.0 * (passo as f64 + 1.0) / raio).min(0.5);
        if varrido > PI + folga && !pontas_juntas {
            return Err(ErroGcode::Interno(format!(
                "arco maior que meia volta na peça {peca}: a trajetória deveria ter barrado"
            )));
        }
        if curta {
            return self.corte(peca, fim.0, fim.1, fim.2, avanco);
        }
        let arco = ArcoNaMaquina {
            cx,
            cy,
            raio,
            a0,
            varrido,
            horario,
            z0,
            fim: (x1, y1, z1),
        };
        self.conferir_curso(peca, x1, y1)?;
        self.conferir_extremos(peca, &arco)?;
        match p.config.arcos {
            ModoDosArcos::CentroRelativo => {
                let casas = p.config.casas_decimais;
                let i = self.passos(cx) - s0x;
                let j = self.passos(cy) - s0y;
                let modelo = if horario {
                    &p.config.arco_horario
                } else {
                    &p.config.arco_anti_horario
                };
                let valores = [
                    ("x", texto_numero(s1x, casas)),
                    ("y", texto_numero(s1y, casas)),
                    ("z", self.numero(z1)),
                    ("i", texto_numero(i, casas)),
                    ("j", texto_numero(j, casas)),
                    ("f", avanco.to_string()),
                ];
                self.emitir(modelo, &valores)?;
            }
            ModoDosArcos::SoRetas => {
                for (px, py, pz) in pontos_em_retas(&arco, passo) {
                    self.conferir_curso(peca, px, py)?;
                    self.linha_corte(px, py, pz, avanco)?;
                }
            }
        }
        self.estado.xy = Some((x1, y1));
        self.estado.z = Some(z1);
        Ok(())
    }
}

/// Os pontos (X, Y, Z) em micrômetros da máquina que dividem o arco em retas. Cada corda tem flecha
/// de até [`FLECHA_MAXIMA`] (até 13 µm nos raios menores que 0,13 mm com 2 casas, ver
/// [`PASSOS_POR_SEGMENTO`]) e sai já arredondada ao `passo`. O Z vai linear no ângulo do ponto
/// arredondado, que é onde a ferramenta está de verdade; o último ponto é o final exato.
fn pontos_em_retas(arco: &ArcoNaMaquina, passo: i64) -> Vec<(i64, i64, i64)> {
    // Ângulo máximo por segmento: o da flecha máxima, e no máximo um oitavo de volta. Para raio que
    // não cabe na flecha, vale o oitavo de volta.
    let angulo_maximo = if arco.raio <= FLECHA_MAXIMA {
        PI / 8.0
    } else {
        (2.0 * (1.0 - FLECHA_MAXIMA / arco.raio).acos()).min(PI / 8.0)
    };
    let angulo_maximo = angulo_maximo.max(PASSOS_POR_SEGMENTO * passo as f64 / arco.raio);
    let n = (arco.varrido / angulo_maximo).ceil().max(1.0) as u64;
    let sentido = if arco.horario { -1.0 } else { 1.0 };
    (1..=n)
        .map(|k| {
            if k == n {
                return arco.fim;
            }
            let angulo = arco.a0 + sentido * arco.varrido * k as f64 / n as f64;
            let no_passo = |v: f64| arredondar(v.round() as i64, passo) * passo;
            let x = no_passo(arco.cx as f64 + arco.raio * angulo.cos());
            let y = no_passo(arco.cy as f64 + arco.raio * angulo.sin());
            let de_verdade = ((y - arco.cy) as f64).atan2((x - arco.cx) as f64);
            let andado = (sentido * (de_verdade - arco.a0)).rem_euclid(TAU);
            let fracao = (andado / arco.varrido).clamp(0.0, 1.0);
            let z = arco.z0 + ((arco.fim.2 - arco.z0) as f64 * fracao).round() as i64;
            (x, y, z)
        })
        .collect()
}

/// Confere o que a trajetória promete e de que o texto depende: a operação começa e termina com um
/// rápido, e todo rápido está na altura segura ou acima. Sem isso a máquina cortaria desde a peça
/// anterior, cruzaria a chapa com a ferramenta dentro ou trocaria a ferramenta embaixo.
fn conferir_operacao(op: &Operacao, altura_segura: i64) -> Result<(), ErroGcode> {
    let rapido = |m: Option<&Movimento>| matches!(m, Some(Movimento::Rapido { .. }));
    if !rapido(op.movimentos.first()) || !rapido(op.movimentos.last()) {
        return Err(ErroGcode::Interno(format!(
            "a operação da peça {} não começa e termina com um rápido",
            op.peca
        )));
    }
    let baixo = op
        .movimentos
        .iter()
        .any(|m| matches!(m, Movimento::Rapido { z, .. } if *z < altura_segura));
    if baixo {
        return Err(ErroGcode::Interno(format!(
            "rápido abaixo da altura segura na peça {}",
            op.peca
        )));
    }
    Ok(())
}

/// A ferramenta do cadastro com essa posição.
fn achar_ferramenta<'m>(
    maquina: &'m ConfigMaquina,
    posicao: u32,
    peca: &str,
) -> Result<&'m Ferramenta, ErroGcode> {
    maquina
        .ferramentas
        .iter()
        .find(|f| f.posicao == posicao)
        .ok_or_else(|| {
            ErroGcode::Interno(format!(
                "ferramenta {posicao} fora do cadastro (peça {peca})"
            ))
        })
}

/// As posições das ferramentas, na ordem em que aparecem pela primeira vez.
fn ferramentas_usadas(operacoes: &[Operacao]) -> Vec<u32> {
    let mut usadas: Vec<u32> = Vec::new();
    for op in operacoes {
        if !usadas.contains(&op.ferramenta) {
            usadas.push(op.ferramenta);
        }
    }
    usadas
}

fn nome_do_canto(canto: Canto) -> &'static str {
    match canto {
        Canto::InferiorEsquerdo => "inferior esquerdo",
        Canto::InferiorDireito => "inferior direito",
        Canto::SuperiorEsquerdo => "superior esquerdo",
        Canto::SuperiorDireito => "superior direito",
    }
}

fn texto_do_zero(zero: ZeroZ) -> &'static str {
    match zero {
        ZeroZ::TopoDaChapa => "Z no topo da chapa",
        ZeroZ::MesaDeSacrificio => "Z na mesa de sacrificio",
    }
}

fn texto_do_tipo(tipo: TipoDeOperacao) -> &'static str {
    match tipo {
        TipoDeOperacao::Furo => "furo",
        TipoDeOperacao::Rasgo => "rasgo",
        TipoDeOperacao::Rebaixo => "rebaixo",
        TipoDeOperacao::Recorte => "recorte",
        TipoDeOperacao::Contorno => "contorno",
        TipoDeOperacao::SoltarPele => "soltar pele",
    }
}

/// Arredonda `um` (µm) para o passo, metade para longe do zero. Devolve o número de passos.
fn arredondar(um: i64, passo: i64) -> i64 {
    let (q, r) = (um / passo, um % passo);
    if 2 * r.abs() >= passo {
        q + um.signum()
    } else {
        q
    }
}

/// Um número de passos como texto, com `casas` depois do ponto. Zero nunca sai com sinal.
fn texto_numero(passos: i64, casas: u8) -> String {
    let base = 10u64.pow(u32::from(casas));
    let n = passos.unsigned_abs();
    let sinal = if passos < 0 { "-" } else { "" };
    format!(
        "{sinal}{}.{:0largura$}",
        n / base,
        n % base,
        largura = usize::from(casas)
    )
}

/// Micrômetros como milímetros no comentário e nas mensagens: sem zeros à direita.
fn mm_texto(um: i64) -> String {
    let sinal = if um < 0 { "-" } else { "" };
    let n = um.unsigned_abs();
    if n.is_multiple_of(1000) {
        format!("{sinal}{}", n / 1000)
    } else {
        let texto = format!("{sinal}{}.{:03}", n / 1000, n % 1000);
        texto.trim_end_matches('0').to_owned()
    }
}

/// Tira acento e troca por espaço o que não é `A-Z a-z 0-9 espaço . , : + - _ /`; junta os espaços.
/// Não corta o texto.
fn limpar_texto(texto: &str) -> String {
    let limpo: String = texto
        .chars()
        // Acento solto (o "a" seguido do til, como alguns sistemas gravam): some, sem virar espaço.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(sem_acento)
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .,:+-_/".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Um comentário limpo e cortado em [`COMENTARIO_MAXIMO`] caracteres.
fn limpar_comentario(texto: &str) -> String {
    limpar_texto(texto)
        .chars()
        .take(COMENTARIO_MAXIMO)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ç' => 'c',
        'Ç' => 'C',
        'ñ' => 'n',
        'Ñ' => 'N',
        'ý' | 'ÿ' => 'y',
        'Ý' => 'Y',
        outro => outro,
    }
}

/// Troca as variáveis `{nome}` do modelo pelos valores. Variável sem valor, ou chave mal fechada,
/// é erro interno (o cadastro já foi validado).
fn substituir(modelo: &str, valores: &[(&str, String)]) -> Result<String, ErroGcode> {
    let mut saida = String::new();
    let mut nome: Option<String> = None;
    for c in modelo.chars() {
        if let Some(variavel) = nome.as_mut() {
            if c == '}' {
                let valor = valores
                    .iter()
                    .find(|(chave, _)| *chave == variavel.as_str())
                    .map(|(_, v)| v.as_str())
                    .ok_or_else(|| {
                        ErroGcode::Interno(format!(
                            "variável `{{{variavel}}}` sem valor no modelo `{modelo}`"
                        ))
                    })?;
                saida.push_str(valor);
                nome = None;
            } else if c == '{' {
                return Err(ErroGcode::Interno(format!(
                    "chave mal fechada em `{modelo}`"
                )));
            } else {
                variavel.push(c);
            }
        } else if c == '{' {
            nome = Some(String::new());
        } else if c == '}' {
            return Err(ErroGcode::Interno(format!(
                "chave mal fechada em `{modelo}`"
            )));
        } else {
            saida.push(c);
        }
    }
    if nome.is_some() {
        return Err(ErroGcode::Interno(format!(
            "chave mal fechada em `{modelo}`"
        )));
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn arredonda_metade_para_longe_do_zero() {
        assert_eq!(arredondar(5, 10), 1);
        assert_eq!(arredondar(4, 10), 0);
        assert_eq!(arredondar(-5, 10), -1);
        assert_eq!(arredondar(-4, 10), 0);
        assert_eq!(arredondar(15, 10), 2);
        assert_eq!(arredondar(-15, 10), -2);
        assert_eq!(arredondar(1_004_995, 10), 100_500);
        assert_eq!(arredondar(-18_005, 10), -1_801);
        assert_eq!(arredondar(-18_004, 1), -18_004);
    }

    #[test]
    fn numero_tem_ponto_e_sinal_so_quando_negativo() {
        assert_eq!(texto_numero(0, 3), "0.000");
        assert_eq!(texto_numero(-1, 3), "-0.001");
        assert_eq!(texto_numero(-18_500, 3), "-18.500");
        assert_eq!(texto_numero(5, 2), "0.05");
        assert_eq!(texto_numero(-100_500, 2), "-1005.00");
        assert_eq!(texto_numero(0, 2), "0.00");
        // Menos um micrômetro com duas casas arredonda para zero: sai sem sinal.
        assert_eq!(texto_numero(arredondar(-1, 10), 2), "0.00");
    }

    #[test]
    fn mm_do_comentario_sem_casas_quando_inteiro() {
        assert_eq!(mm_texto(2_750_000), "2750");
        assert_eq!(mm_texto(18_000), "18");
        assert_eq!(mm_texto(2_750_500), "2750.5");
        assert_eq!(mm_texto(-1_000), "-1");
    }

    #[test]
    fn texto_sai_limpo_sem_acento_e_sem_caractere_de_comando() {
        assert_eq!(limpar_texto("Ação (x) M3; 'y'"), "Acao x M3 y");
        assert_eq!(limpar_texto("MDF\nG0 Z-99"), "MDF G0 Z-99");
        assert_eq!(limpar_texto("a/b+c_d:e,f.g-h"), "a/b+c_d:e,f.g-h");
        assert_eq!(limpar_texto("  \t  "), "");
        assert_eq!(limpar_texto("Ac\u{327}a\u{303}o"), "Acao");
        assert_eq!(limpar_texto("100% [#1=2] $!&*"), "100 1 2");
    }

    #[test]
    fn comentario_corta_em_70_caracteres_e_tira_a_ponta() {
        assert_eq!(limpar_comentario(&"a".repeat(80)), "a".repeat(70));
        let borda = format!("{} bb", "a".repeat(69));
        assert_eq!(limpar_comentario(&borda), "a".repeat(69));
    }

    #[test]
    fn substituir_troca_so_as_variaveis_e_recusa_o_resto() {
        let valores = [("x", "1.000".to_owned()), ("y", "-2.500".to_owned())];
        assert_eq!(
            substituir("G0 X{x} Y{y}", &valores).expect("modelo bom"),
            "G0 X1.000 Y-2.500"
        );
        assert!(matches!(
            substituir("G0 {z}", &valores),
            Err(ErroGcode::Interno(_))
        ));
        assert!(matches!(
            substituir("G0 {x", &valores),
            Err(ErroGcode::Interno(_))
        ));
        assert!(matches!(
            substituir("G0 x}", &valores),
            Err(ErroGcode::Interno(_))
        ));
    }

    #[test]
    fn quarto_de_circulo_vira_40_retas_com_flecha_ate_10_um() {
        // Raio 50 mm: 2·acos(1 − 10/50000) ≈ 0,0400 rad; π/2 ÷ 0,0400 ≈ 39,27, então 40 segmentos.
        let arco = ArcoNaMaquina {
            cx: 0,
            cy: 0,
            raio: 50_000.0,
            a0: 0.0,
            varrido: PI / 2.0,
            horario: false,
            z0: 0,
            fim: (0, 50_000, 0),
        };
        let pontos = pontos_em_retas(&arco, 1);
        assert_eq!(pontos.len(), 40);
        assert_eq!(pontos.last(), Some(&(0, 50_000, 0)));
        // Flecha medida: raio menos a distância do centro ao meio de cada corda.
        let mut anterior = (50_000i64, 0i64);
        for &(x, y, _) in &pontos {
            let (mx, my) = ((anterior.0 + x) as f64 / 2.0, (anterior.1 + y) as f64 / 2.0);
            let flecha = 50_000.0 - mx.hypot(my);
            assert!((-1.0..=11.0).contains(&flecha), "flecha {flecha} µm");
            anterior = (x, y);
        }
    }

    #[test]
    fn z_vai_linear_no_angulo_e_o_final_e_exato() {
        let arco = ArcoNaMaquina {
            cx: 0,
            cy: 0,
            raio: 50_000.0,
            a0: 0.0,
            varrido: PI / 2.0,
            horario: false,
            z0: 10_000,
            fim: (0, 50_000, -10_000),
        };
        let pontos = pontos_em_retas(&arco, 1);
        assert_eq!(pontos.len(), 40);
        // k = 10 de 40: um quarto do arco, Z = 10000 − 20000 · 10/40.
        assert_eq!(pontos[9].2, 5_000);
        // k = 20 de 40: metade do arco.
        assert_eq!(pontos[19].2, 0);
        assert_eq!(pontos[39], (0, 50_000, -10_000));
    }
}
