//! O painel de uma divisória ou prateleira tocada na parede (M3b-2), sem tela: o vão livre que se corrige, a
//! pergunta do que sai junto se ela for tirada, a frase do que não cabe e a cota da peça na vista. Tudo em mm,
//! menos a cota, que sai em px. A tela só desenha o que sai daqui e repassa as teclas.

use croqui::elevacao::Face;
use croqui_movel::{IdDaPeca, LevaJunto, PecaDoMovel, pecas_do_movel};
use modelo::{Id, Movel, PontoPlanta, Projeto};

use crate::croqui_tela::{self as ct, Camera, CampoDeValor, TeclaDoValor, Tela};
use crate::gesto::Ponto;
use crate::medir_parede::TOLERANCIA_DO_DIGITADO_MM;
use crate::movel_tocado::{CIMA, DIREITA, texto_da_cota};

/// Frase da divisória que não cabe no móvel (a tela a mostra no painel).
pub const NAO_CABE_DIVISORIA: &str = "Esta divisória não cabe no móvel. Corrija a medida ou tire.";
/// Frase da prateleira que não cabe no móvel (a tela a mostra no painel).
pub const NAO_CABE_PRATELEIRA: &str =
    "Esta prateleira não cabe no móvel. Corrija a medida ou tire.";

/// O painel de uma peça aberta. `valor` é o vão livre (o campo da tela); `exato` é o vão livre de agora, em mm.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDaPeca {
    pub movel: Id<Movel>,
    pub peca: IdDaPeca,
    pub valor: CampoDeValor,
    pub digitado: bool,
    pub cabe: bool,
    /// O que sai junto se a peça for tirada (zero na prateleira).
    pub leva: LevaJunto,
    /// A pergunta de tirar está na tela: as teclas não mudam mais o campo.
    pub perguntando: bool,
    pub erro: Option<String>,
    exato: f64,
}

/// A cota da peça na vista: a geometria da cota (como a do móvel) e o valor do vão livre.
#[derive(Clone, Debug, PartialEq)]
pub struct CotaDaPeca {
    pub linha: (Ponto, Ponto),
    pub tracos: [(Ponto, Ponto); 2],
    pub texto: Ponto,
    pub angulo: f64,
    pub valor: String,
}

impl PainelDaPeca {
    /// O painel da peça `peca` do móvel `movel` na `face`. `None` se o móvel não tem essa peça (ou não é simples).
    pub fn novo(projeto: &Projeto, face: &Face, movel: Id<Movel>, peca: IdDaPeca) -> Option<Self> {
        let pecas = pecas_do_movel(projeto, face, movel).ok()?;
        let p = pecas.into_iter().find(|p| p.peca == peca)?;
        Some(Self {
            movel,
            peca,
            valor: CampoDeValor::com_valor(p.livre),
            digitado: false,
            cabe: p.cabe,
            leva: p.leva,
            perguntando: false,
            erro: None,
            exato: p.livre,
        })
    }

    /// O nome da peça, como a tela o mostra.
    pub fn titulo(&self) -> &'static str {
        match self.peca {
            IdDaPeca::Divisoria { .. } => "Divisória",
            IdDaPeca::Prateleira { .. } => "Prateleira",
        }
    }

    /// O nome do campo do vão livre, como a tela o mostra.
    pub fn campo(&self) -> &'static str {
        match self.peca {
            IdDaPeca::Divisoria { .. } => "Livre à esquerda",
            IdDaPeca::Prateleira { .. } => "Livre embaixo",
        }
    }

    /// Digita no vão livre (zera o erro e marca como digitado). Com a pergunta de tirar na tela, não faz nada.
    pub fn tecla(&mut self, tecla: TeclaDoValor) {
        if self.perguntando {
            return;
        }
        self.erro = None;
        self.valor.tecla(tecla);
        self.digitado = true;
    }

    /// Se o campo está vazio (sai em cinza).
    pub fn cinza(&self) -> bool {
        self.valor.texto().is_empty()
    }

    /// O vão livre a aplicar: `Err` se digitado sem valor; `None` se não digitado ou igual ao atual (0,05 mm).
    pub fn pedido(&self) -> Result<Option<f64>, String> {
        if self.digitado {
            let Some(valor) = self.valor.valor() else {
                return Err("Digite a medida.".to_owned());
            };
            if (valor - self.exato).abs() > TOLERANCIA_DO_DIGITADO_MM {
                return Ok(Some(valor));
            }
        }
        Ok(None)
    }

    /// A pergunta de tirar a peça: o que sai junto com ela. Sem nada junto, só o nome da peça.
    pub fn pergunta(&self) -> String {
        let nome = match self.peca {
            IdDaPeca::Divisoria { .. } => "a divisória",
            IdDaPeca::Prateleira { .. } => "a prateleira",
        };
        let junto = frase_do_que_sai_junto(&self.leva);
        if junto.is_empty() {
            return format!("Tirar {nome}?");
        }
        format!("Tirar {nome} leva junto {junto}.")
    }
}

/// O que sai junto, em frase: prateleiras, divisórias, portas, frentes fixas, com vírgulas e "e" antes do último.
fn frase_do_que_sai_junto(leva: &LevaJunto) -> String {
    let mut itens = Vec::new();
    if leva.prateleiras > 0 {
        itens.push(contagem(leva.prateleiras, "prateleira", "prateleiras"));
    }
    if leva.divisorias > 0 {
        itens.push(contagem(leva.divisorias, "divisória", "divisórias"));
    }
    if leva.portas > 0 {
        itens.push(contagem(leva.portas, "porta", "portas"));
    }
    if leva.frentes_fixas > 0 {
        itens.push(contagem(leva.frentes_fixas, "frente fixa", "frentes fixas"));
    }
    match itens.split_last() {
        None => String::new(),
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
    }
}

/// "1 porta" ou "2 portas".
fn contagem(n: u32, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

/// A frase depois de tirar a peça, com o desfazer.
pub fn frase_da_tirada(peca: IdDaPeca) -> &'static str {
    match peca {
        IdDaPeca::Divisoria { .. } => "Divisória tirada. Desfazer volta atrás.",
        IdDaPeca::Prateleira { .. } => "Prateleira tirada. Desfazer volta atrás.",
    }
}

/// As frases do que não cabe no móvel (divisórias, depois prateleiras) e a primeira peça que não cabe, na
/// ordem de `pecas`. `None` se todas cabem.
pub fn frase_do_que_nao_cabe(pecas: &[PecaDoMovel]) -> Option<(Vec<String>, IdDaPeca)> {
    let que_nao_cabem: Vec<&PecaDoMovel> = pecas.iter().filter(|p| !p.cabe).collect();
    let primeira = que_nao_cabem.first()?.peca;
    let divisorias = que_nao_cabem
        .iter()
        .filter(|p| matches!(p.peca, IdDaPeca::Divisoria { .. }))
        .count();
    let prateleiras = que_nao_cabem.len() - divisorias;
    let mut frases = Vec::new();
    if divisorias > 0 {
        frases.push(nao_cabe(divisorias, "divisória", "divisórias"));
    }
    if prateleiras > 0 {
        frases.push(nao_cabe(prateleiras, "prateleira", "prateleiras"));
    }
    Some((frases, primeira))
}

/// "1 divisória não cabe neste móvel." ou "2 divisórias não cabem neste móvel.".
fn nao_cabe(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um} não cabe neste móvel.")
    } else {
        format!("{n} {varios} não cabem neste móvel.")
    }
}

/// A cota da peça na vista: a divisória tem a horizontal de `x0 − livre` a `x0`, na altura do meio dela; a
/// prateleira, a vertical de `z0 − livre` a `z0`, no meio dela em x. `None` se o vão livre é 0,5 mm ou menos,
/// ou se a peça não cabe. O texto segue a mesma regra das cotas do móvel (`texto_da_cota`).
pub fn cota_da_peca(peca: &PecaDoMovel, camera: Camera, tela: Tela) -> Option<CotaDaPeca> {
    if !peca.cabe || peca.livre <= 0.5 {
        return None;
    }
    let (de, ate, normal, vertical) = match peca.peca {
        IdDaPeca::Divisoria { .. } => {
            let y = (peca.z0 + peca.z1) / 2.0;
            (
                PontoPlanta::novo(peca.x0 - peca.livre, y),
                PontoPlanta::novo(peca.x0, y),
                CIMA,
                false,
            )
        }
        IdDaPeca::Prateleira { .. } => {
            let x = (peca.x0 + peca.x1) / 2.0;
            (
                PontoPlanta::novo(x, peca.z0 - peca.livre),
                PontoPlanta::novo(x, peca.z0),
                DIREITA,
                true,
            )
        }
    };
    let (a, b) = (camera.para_tela(de, tela), camera.para_tela(ate, tela));
    let g = ct::geometria_da_cota_na_parede(a, b, normal);
    let (texto, angulo) = texto_da_cota(
        (a, b),
        &g,
        peca.livre,
        vertical,
        normal,
        ct::DESLOCAMENTO_NA_PAREDE_PX,
    );
    Some(CotaDaPeca {
        linha: g.linha,
        tracos: g.tracos,
        texto,
        angulo,
        valor: ct::texto_do_valor(peca.livre, false),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui::elevacao::{face, face_no_toque};
    use croqui_movel::{
        IdsAleatorios, Retangulo, TipoDeMovel, corrigir_peca, criar_movel, pecas_da_face,
        pecas_do_movel, por_peca, tirar_peca,
    };
    use modelo::{Ambiente, Fase, LadoReferencia, Nivel, Parede};

    use crate::elevacao_tela::Estimados;
    use crate::movel_tocado::PainelDoMovel;

    fn divisoria() -> IdDaPeca {
        IdDaPeca::Divisoria { vao: 1 }
    }

    fn prateleira() -> IdDaPeca {
        IdDaPeca::Prateleira { no: 2 }
    }

    fn painel(peca: IdDaPeca, livre: f64, leva: LevaJunto) -> PainelDaPeca {
        PainelDaPeca {
            movel: Id::novo(),
            peca,
            valor: CampoDeValor::com_valor(livre),
            digitado: false,
            cabe: true,
            leva,
            perguntando: false,
            erro: None,
            exato: livre,
        }
    }

    fn peca_de(peca: IdDaPeca, cabe: bool, livre: f64) -> PecaDoMovel {
        PecaDoMovel {
            peca,
            x0: 500.0,
            x1: 518.0,
            z0: 0.0,
            z1: 870.0,
            livre,
            leva: LevaJunto::default(),
            cabe,
        }
    }

    fn digita(p: &mut PainelDaPeca, s: &str) {
        for c in s.chars() {
            let tecla = match c {
                ',' => TeclaDoValor::Virgula,
                d => TeclaDoValor::Digito(d.to_digit(10).expect("dígito") as u8),
            };
            p.tecla(tecla);
        }
    }

    fn camera() -> Camera {
        Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        }
    }

    fn tela() -> Tela {
        Tela {
            largura: 5000.0,
            altura: 3000.0,
        }
    }

    #[test]
    fn titulos_e_nomes_dos_campos() {
        let d = painel(divisoria(), 300.0, LevaJunto::default());
        assert_eq!(d.titulo(), "Divisória");
        assert_eq!(d.campo(), "Livre à esquerda");
        let p = painel(prateleira(), 200.0, LevaJunto::default());
        assert_eq!(p.titulo(), "Prateleira");
        assert_eq!(p.campo(), "Livre embaixo");
    }

    #[test]
    fn pergunta_do_que_sai_junto_com_os_textos_exatos() {
        let dois = LevaJunto {
            prateleiras: 2,
            portas: 1,
            ..LevaJunto::default()
        };
        assert_eq!(
            painel(divisoria(), 300.0, dois).pergunta(),
            "Tirar a divisória leva junto 2 prateleiras e 1 porta."
        );
        let tudo = LevaJunto {
            prateleiras: 2,
            divisorias: 1,
            portas: 1,
            frentes_fixas: 1,
        };
        assert_eq!(
            painel(divisoria(), 300.0, tudo).pergunta(),
            "Tirar a divisória leva junto 2 prateleiras, 1 divisória, 1 porta e 1 frente fixa."
        );
        let fixas = LevaJunto {
            frentes_fixas: 2,
            ..LevaJunto::default()
        };
        assert_eq!(
            painel(divisoria(), 300.0, fixas).pergunta(),
            "Tirar a divisória leva junto 2 frentes fixas."
        );
        assert_eq!(
            painel(prateleira(), 200.0, LevaJunto::default()).pergunta(),
            "Tirar a prateleira?"
        );
    }

    #[test]
    fn frases_da_tirada_e_do_que_nao_cabe() {
        assert_eq!(
            frase_da_tirada(divisoria()),
            "Divisória tirada. Desfazer volta atrás."
        );
        assert_eq!(
            frase_da_tirada(prateleira()),
            "Prateleira tirada. Desfazer volta atrás."
        );
        assert_eq!(
            frase_do_que_nao_cabe(&[peca_de(divisoria(), true, 300.0)]),
            None
        );
        let pecas = [
            peca_de(prateleira(), false, 0.0),
            peca_de(divisoria(), false, 0.0),
            peca_de(divisoria(), false, 0.0),
            peca_de(prateleira(), true, 0.0),
        ];
        assert_eq!(
            frase_do_que_nao_cabe(&pecas),
            Some((
                vec![
                    "2 divisórias não cabem neste móvel.".to_owned(),
                    "1 prateleira não cabe neste móvel.".to_owned(),
                ],
                prateleira()
            ))
        );
        assert_eq!(
            frase_do_que_nao_cabe(&[peca_de(divisoria(), false, 0.0)]),
            Some((
                vec!["1 divisória não cabe neste móvel.".to_owned()],
                divisoria()
            ))
        );
    }

    #[test]
    fn com_a_pergunta_na_tela_as_teclas_nao_mudam_o_painel() {
        let mut p = painel(divisoria(), 300.0, LevaJunto::default());
        p.perguntando = true;
        let antes = p.clone();
        digita(&mut p, "7");
        assert_eq!(p, antes);
    }

    #[test]
    fn varredura_de_teclas_o_campo_mostra_o_que_o_pedido_devolve() {
        for (digitos, esperado) in [("391", Some(391.0)), ("373", None), ("2", Some(2.0))] {
            let mut p = painel(divisoria(), 373.0, LevaJunto::default());
            digita(&mut p, digitos);
            assert_eq!(p.pedido(), Ok(esperado), "digitado {digitos}");
            assert_eq!(
                p.valor.valor(),
                Some(digitos.parse::<f64>().expect("número"))
            );
            assert_eq!(p.valor.texto(), digitos, "o que o campo mostra");
        }
    }

    #[test]
    fn cota_da_divisoria_e_da_prateleira_com_o_vao_livre() {
        let d = cota_da_peca(&peca_de(divisoria(), true, 300.0), camera(), tela())
            .expect("a divisória tem cota");
        assert_eq!(d.valor, "300");
        assert_eq!(d.angulo, 0.0);
        assert_eq!(d.linha.0.y, d.linha.1.y, "a horizontal fica numa altura");
        let prateleira_de_800 = PecaDoMovel {
            peca: prateleira(),
            x0: 500.0,
            x1: 1300.0,
            z0: 800.0,
            z1: 818.0,
            livre: 200.0,
            leva: LevaJunto::default(),
            cabe: true,
        };
        let p = cota_da_peca(&prateleira_de_800, camera(), tela()).expect("a prateleira tem cota");
        assert_eq!(p.valor, "200");
        assert_eq!(p.linha.0.x, p.linha.1.x, "a vertical fica numa coluna");
    }

    #[test]
    fn sem_cota_com_vao_de_meio_mm_ou_peca_que_nao_cabe() {
        assert!(cota_da_peca(&peca_de(divisoria(), true, 0.5), camera(), tela()).is_none());
        assert!(cota_da_peca(&peca_de(divisoria(), false, 300.0), camera(), tela()).is_none());
    }

    /// Um projeto com uma parede solta de (0, 0) a (4000, 0) e a face de frente dela (a de baixo).
    fn sala_e_face() -> (Projeto, Face) {
        let mut projeto = Projeto::novo("teste");
        let ((nivel, solta), _) = projeto
            .transacao("montar", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                });
                let solta = tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 0.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                Ok((nivel, solta))
            })
            .expect("a sala");
        let alvo = face_no_toque(&projeto, nivel, solta, PontoPlanta::novo(2000.0, -75.0))
            .expect("o toque acha a face");
        let f = face(&projeto, nivel, &alvo).expect("a face existe");
        (projeto, f)
    }

    #[test]
    fn corrigir_e_tirar_a_divisoria_a_partir_do_painel() {
        let (mut projeto, f) = sala_e_face();
        let movel = criar_movel(
            &mut projeto,
            &f,
            TipoDeMovel::Base,
            &Retangulo {
                x0: 500.0,
                x1: 1300.0,
                z0: 0.0,
                z1: 870.0,
            },
            &mut IdsAleatorios,
        )
        .expect("o balcão é criado")
        .0
        .movel;
        let peca = por_peca(
            &mut projeto,
            &f,
            &[[900.0, 250.0], [900.0, 750.0]],
            &mut IdsAleatorios,
        )
        .expect("a divisória é posta")
        .0
        .peca;

        let mut p = PainelDaPeca::novo(&projeto, &f, movel, peca).expect("o painel da divisória");
        assert!(p.cabe);
        digita(&mut p, "300");
        let medida = p
            .pedido()
            .expect("o pedido é válido")
            .expect("a medida muda");
        corrigir_peca(&mut projeto, &f, movel, peca, medida, &mut IdsAleatorios)
            .expect("a medida é corrigida");
        let depois = PainelDaPeca::novo(&projeto, &f, movel, peca).expect("o painel de novo");
        assert!(
            (depois.exato - 300.0).abs() < 0.1,
            "o vão é 300: {}",
            depois.exato
        );
        assert_eq!(depois.pedido(), Ok(None), "nada digitado, nada a aplicar");

        tirar_peca(&mut projeto, &f, movel, peca, &mut IdsAleatorios).expect("a divisória sai");
        let restantes = pecas_do_movel(&projeto, &f, movel).expect("as peças do móvel");
        assert!(restantes.iter().all(|q| q.peca != peca), "a divisória saiu");
    }

    /// O projeto do arquivo do navegador (`testes/dados/parede-do-windows.axarq`) e a face da parede de cima (y 3075),
    /// como a tela a vê.
    fn parede_de_cima() -> (Projeto, Face) {
        let bytes = include_bytes!("../testes/dados/parede-do-windows.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let projeto = crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio))
            .expect("o arquivo da parede do Windows abre")
            .projeto;
        let parede = projeto
            .paredes()
            .iter()
            .find(|(_, p)| (p.inicio.y - 3075.0).abs() < 1e-6 && (p.fim.y - 3075.0).abs() < 1e-6)
            .map(|(id, _)| id)
            .expect("a parede de cima");
        let amb = projeto.obter(parede).expect("a parede").ambiente;
        let nivel = projeto
            .obter(amb)
            .and_then(|a| a.nivel)
            .expect("o ambiente tem nível");
        let alvo = face_no_toque(&projeto, nivel, parede, PontoPlanta::novo(2000.0, 3075.0))
            .expect("o toque acha a parede de cima");
        let f = face(&projeto, nivel, &alvo).expect("a face da parede de cima");
        (projeto, f)
    }

    const SEM_ESTIMATIVA: Estimados = Estimados {
        largura: false,
        pe_direito: false,
    };

    #[test]
    fn nao_cabem_do_balcao_de_cima_traz_a_frase_e_some_depois_de_corrigir_para_200() {
        let (mut projeto, f) = parede_de_cima();
        let movel = pecas_da_face(&projeto, &f)
            .expect("as peças da parede de cima")
            .into_iter()
            .find(|p| p.pecas.iter().any(|q| !q.cabe))
            .expect("um balcão de cima tem a divisória que não cabe")
            .movel
            .movel;

        let painel = PainelDoMovel::novo(&projeto, &f, SEM_ESTIMATIVA, movel, None)
            .expect("o painel do balcão");
        let (frases, peca) = painel
            .nao_cabem
            .clone()
            .expect("o balcão traz o que não cabe");
        assert_eq!(
            frases,
            vec!["1 divisória não cabe neste móvel.".to_owned()],
            "a frase do balcão"
        );
        assert!(
            matches!(peca, IdDaPeca::Divisoria { .. }),
            "a peça que não cabe é a divisória"
        );

        let mut p = PainelDaPeca::novo(&projeto, &f, movel, peca).expect("o painel da divisória");
        assert!(!p.cabe, "a divisória não cabe antes da correção");
        digita(&mut p, "200");
        let medida = p
            .pedido()
            .expect("o pedido é válido")
            .expect("a medida muda");
        corrigir_peca(&mut projeto, &f, movel, peca, medida, &mut IdsAleatorios)
            .expect("a divisória é corrigida para 200");

        let depois = PainelDaPeca::novo(&projeto, &f, movel, peca).expect("o painel de novo");
        assert!(depois.cabe, "com 200 mm de vão livre a divisória cabe");
        let painel = PainelDoMovel::novo(&projeto, &f, SEM_ESTIMATIVA, movel, None)
            .expect("o painel do balcão de novo");
        assert_eq!(painel.nao_cabem, None, "sem frase depois da correção");
    }

    #[test]
    fn cota_da_divisoria_em_px_numa_camera_de_teste_com_a_conta_escrita() {
        // Divisória com x0 900 e vão livre 300: a cota vai de x 600 a x 900, na altura do meio (z 250 a 750 → 500).
        // Câmera no centro (2000, 1350), 1 px por mm, tela 5000 x 3000: px x = 2500 + (x − 2000), px y = 1500 − (y − 1350).
        // De (600, 500) → (1100, 2350); (900, 500) → (1400, 2350). A normal é CIMA (0, −1) e a cota sai 26 px para
        // cima: a linha vai de (1100, 2324) a (1400, 2324), o texto no meio, (1250, 2324), sem ângulo (linha horizontal
        // de 300 px, o "300" cabe nela).
        let peca = PecaDoMovel {
            peca: divisoria(),
            x0: 900.0,
            x1: 918.0,
            z0: 250.0,
            z1: 750.0,
            livre: 300.0,
            leva: LevaJunto::default(),
            cabe: true,
        };
        let c = cota_da_peca(&peca, camera(), tela()).expect("a divisória tem cota");
        assert_eq!(
            c.linha,
            (
                Ponto {
                    x: 1100.0,
                    y: 2324.0
                },
                Ponto {
                    x: 1400.0,
                    y: 2324.0
                }
            )
        );
        assert_eq!(
            c.texto,
            Ponto {
                x: 1250.0,
                y: 2324.0
            }
        );
        assert_eq!(c.angulo, 0.0);
        assert_eq!(c.valor, "300");
    }

    #[test]
    fn campo_vazio_digitado_pede_a_medida_e_o_exato_nao_pede_nada() {
        let mut p = painel(divisoria(), 373.0, LevaJunto::default());
        p.tecla(TeclaDoValor::Limpar);
        assert!(p.cinza(), "campo vazio sai em cinza");
        assert_eq!(p.pedido(), Err("Digite a medida.".to_owned()));
        let mut q = painel(divisoria(), 373.0, LevaJunto::default());
        digita(&mut q, "373");
        assert_eq!(q.pedido(), Ok(None), "igual ao exato não pede");
        for _ in 0..3 {
            q.tecla(TeclaDoValor::Apagar);
        }
        assert_eq!(q.pedido(), Err("Digite a medida.".to_owned()));
    }
}
