//! Desenhar móvel na parede vista de frente (M3a-1), a lógica sem tela: o painel "Móvel novo" (o contorno riscado,
//! o tipo escolhido e a prévia que "Criar" faria), a leitura do traço para a tela (`rabisco`, `traco_na_face`) e as
//! frases da faixa. Nada aqui grava: quem grava é `tela/parede.rs`, com `croqui_movel::criar_movel`. Sem `web_sys`,
//! então roda nos testes do Linux. Unidades: mm na face (`x` desde o canto esquerdo de quem olha, `z` desde o piso).

use croqui::elevacao::Face;
use croqui_movel::{AvisoDoMovel, Previa, Retangulo, TipoDeMovel, palpite, previa};
use modelo::Projeto;

use crate::croqui_tela::{Camera, TOQUE_PX, Tela};
use crate::gesto::Ponto;

/// O nome acessível do botão que liga o desenho da vista (desligado).
pub const DESENHAR: &str = "Desenhar móvel";
/// O nome acessível do botão quando o desenho está ligado.
pub const PARAR: &str = "Parar de desenhar móvel";
/// O texto visível do botão do desenho (a barra cabe numa linha só a 1180 px).
pub const MOVEL: &str = "Móvel";
/// A faixa pede o contorno quando o desenho liga.
pub const CONTORNE: &str = "Contorne o lugar do móvel num traço só.";
/// A faixa responde ao risco reto: uma reta não é o lugar de um móvel (a peça do móvel é o próximo passo).
pub const RETO: &str = "Esse risco é reto. Contorne o lugar do móvel num traço só.";
/// O botão de criar o móvel do painel.
pub const CRIAR: &str = "Criar";
/// A faixa avisa quando o móvel ficou num ambiente que não é o do cômodo da face.
pub const AMBIENTE_DA_PAREDE: &str =
    "O móvel ficou no ambiente da parede, que não é o deste cômodo.";

/// O painel "Móvel novo": o contorno riscado, o tipo escolhido e o que "Criar" vai fazer. Nada gravado ainda.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoMovelNovo {
    pub contorno: Retangulo,
    pub tipo: TipoDeMovel,
    pub previa: Previa,
    pub erro: Option<String>,
}

impl PainelDoMovelNovo {
    /// Com o palpite do tipo.
    pub fn novo(projeto: &Projeto, face: &Face, contorno: Retangulo) -> Result<Self, String> {
        let tipo = palpite(&contorno);
        let previa = previa(projeto, face, tipo, &contorno)?;
        Ok(Self {
            contorno,
            tipo,
            previa,
            erro: None,
        })
    }

    /// Troca o tipo e refaz a prévia a partir do CONTORNO (não da prévia anterior). Limpa `erro`.
    pub fn com_tipo(
        &self,
        projeto: &Projeto,
        face: &Face,
        tipo: TipoDeMovel,
    ) -> Result<Self, String> {
        let previa = previa(projeto, face, tipo, &self.contorno)?;
        Ok(Self {
            contorno: self.contorno,
            tipo,
            previa,
            erro: None,
        })
    }

    /// "Largura 800 mm, altura 870 mm" (inteiros com `{:.0}`; um valor quebrado a 0,05 ou mais do inteiro sai com
    /// uma casa e vírgula: "797,5 mm").
    pub fn medidas(&self) -> String {
        let r = &self.previa.retangulo;
        format!(
            "Largura {} mm, altura {} mm",
            numero_mm(r.x1 - r.x0),
            numero_mm(r.z1 - r.z0)
        )
    }

    /// O que impede "Criar": o erro, senão a recusa da prévia.
    pub fn impede(&self) -> Option<&str> {
        self.erro.as_deref().or(self.previa.recusa.as_deref())
    }
}

/// Um número de mm para a tela: inteiro quando está a menos de 0,05 do inteiro, senão uma casa com vírgula.
fn numero_mm(valor: f64) -> String {
    if (valor - valor.round()).abs() < 0.05 {
        format!("{valor:.0}")
    } else {
        format!("{valor:.1}").replace('.', ",")
    }
}

/// Rabisco do tamanho de um toque: a caixa do traço tem menos de `TOQUE_PX` (de `croqui_tela`) na largura E na altura,
/// em px. Vazio também.
pub fn rabisco(pontos: &[Ponto]) -> bool {
    let Some(primeiro) = pontos.first() else {
        return true;
    };
    let (mut x0, mut x1) = (primeiro.x, primeiro.x);
    let (mut y0, mut y1) = (primeiro.y, primeiro.y);
    for p in pontos {
        x0 = x0.min(p.x);
        x1 = x1.max(p.x);
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
    }
    (x1 - x0) < TOQUE_PX && (y1 - y0) < TOQUE_PX
}

/// Os pontos da tela (px) para `[x, z]` da face (mm), pela câmera.
pub fn traco_na_face(pontos: &[Ponto], camera: Camera, tela: Tela) -> Vec<[f64; 2]> {
    pontos
        .iter()
        .map(|p| {
            let mundo = camera.para_mundo(*p, tela);
            [mundo.x, mundo.y]
        })
        .collect()
}

/// A faixa depois de criar: "Balcão criado.", mais o primeiro aviso, mais "E mais 1 aviso." ou "E mais 3 avisos.",
/// mais `AMBIENTE_DA_PAREDE` se for o caso, separados por um espaço.
pub fn frase_do_criado(
    tipo: TipoDeMovel,
    avisos: &[AvisoDoMovel],
    ambiente_da_parede: bool,
) -> String {
    let participio = if tipo == TipoDeMovel::Torre {
        "criada"
    } else {
        "criado"
    };
    let mut partes = vec![format!("{} {participio}.", tipo.nome())];
    if let Some(primeiro) = avisos.first() {
        partes.push(primeiro.frase());
        match avisos.len() - 1 {
            0 => {}
            1 => partes.push("E mais 1 aviso.".to_owned()),
            mais => partes.push(format!("E mais {mais} avisos.")),
        }
    }
    if ambiente_da_parede {
        partes.push(AMBIENTE_DA_PAREDE.to_owned());
    }
    partes.join(" ")
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui::elevacao::{face, face_no_toque};
    use modelo::{Ambiente, Comodo, Fase, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto};

    /// A sala de x 0..4000 e y 0..3000 (paredes de 150 mm, lado Centro), como os testes do `croqui_movel`. Devolve o
    /// projeto e a face de frente da parede de baixo (y = −75).
    fn sala_e_face_de_baixo() -> (Projeto, Face) {
        let parede = |amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)| Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(a.0, a.1),
            fim: PontoPlanta::novo(b.0, b.1),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        };
        let mut projeto = Projeto::novo("teste");
        let ((nivel, amb, baixo), _) = projeto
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
                let baixo = tx.inserir(parede(amb, (-75.0, -75.0), (4075.0, -75.0)));
                tx.inserir(parede(amb, (4075.0, -75.0), (4075.0, 3075.0)));
                tx.inserir(parede(amb, (4075.0, 3075.0), (-75.0, 3075.0)));
                tx.inserir(parede(amb, (-75.0, 3075.0), (-75.0, -75.0)));
                Ok((nivel, amb, baixo))
            })
            .expect("sala");
        let contorno = projeto.detectar_contornos_de_ambiente(amb);
        projeto
            .transacao("cômodo", |tx| {
                Ok(tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel,
                    ambiente: Some(amb),
                    contorno: contorno[0].clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: vec![],
                }))
            })
            .expect("cômodo");
        let alvo = face_no_toque(&projeto, nivel, baixo, PontoPlanta::novo(2000.0, -75.0))
            .expect("toque na parede de baixo");
        let face = face(&projeto, nivel, &alvo).expect("face");
        (projeto, face)
    }

    fn ret(x0: f64, x1: f64, z0: f64, z1: f64) -> Retangulo {
        Retangulo { x0, x1, z0, z1 }
    }

    /// O palpite e a prévia do contorno de 800 x 870 mm: balcão, de 0 a 870 de altura, sem recusa.
    #[test]
    fn palpite_e_previa_do_contorno_de_balcao() {
        let (projeto, face) = sala_e_face_de_baixo();
        let painel = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0))
            .expect("painel");
        assert_eq!(painel.tipo, TipoDeMovel::Base);
        assert_eq!(painel.previa.retangulo, ret(500.0, 1300.0, 0.0, 870.0));
        assert_eq!(painel.medidas(), "Largura 800 mm, altura 870 mm");
        assert_eq!(painel.impede(), None);
    }

    /// Trocar o tipo refaz a prévia a partir do contorno: o aéreo sobe do 40 do contorno, e voltar ao balcão dá o
    /// mesmo painel do começo.
    #[test]
    fn com_tipo_refaz_a_previa_do_contorno() {
        let (projeto, face) = sala_e_face_de_baixo();
        let inicial = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0))
            .expect("painel");
        let aereo = inicial
            .com_tipo(&projeto, &face, TipoDeMovel::Aereo)
            .expect("aéreo");
        assert_eq!(aereo.previa.retangulo, ret(500.0, 1300.0, 40.0, 870.0));
        assert_eq!(aereo.medidas(), "Largura 800 mm, altura 830 mm");
        let de_volta = aereo
            .com_tipo(&projeto, &face, TipoDeMovel::Base)
            .expect("balcão");
        assert_eq!(de_volta, inicial);
    }

    /// Com uma medida quebrada (um décimo de mm), a frase tem uma casa e vírgula; um inteiro (ou a 0,04 dele) sai sem
    /// casa.
    #[test]
    fn largura_quebrada_sai_com_uma_casa_e_virgula() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0))
            .expect("painel");
        painel.previa.retangulo.x1 = 1297.5;
        assert_eq!(painel.medidas(), "Largura 797,5 mm, altura 870 mm");
        painel.previa.retangulo.x1 = 1296.96;
        assert_eq!(painel.medidas(), "Largura 797 mm, altura 870 mm");
        assert_eq!(numero_mm(797.9), "797,9");
    }

    /// Um contorno de 30 mm de largura não cria: a recusa da prévia é o que `impede` devolve.
    #[test]
    fn contorno_estreito_e_recusado_com_a_frase_do_limite() {
        let (projeto, face) = sala_e_face_de_baixo();
        let painel = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 530.0, 40.0, 870.0))
            .expect("painel");
        let frase = painel.previa.recusa.clone().expect("recusa");
        assert_eq!(painel.impede(), Some(frase.as_str()));
        assert!(!frase.is_empty());
    }

    /// Um erro do painel tem prioridade sobre a recusa da prévia, e `impede` o devolve.
    #[test]
    fn erro_do_painel_impede_antes_da_recusa() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0))
            .expect("painel");
        painel.erro = Some("Medida digitada.".to_owned());
        assert_eq!(painel.impede(), Some("Medida digitada."));
    }

    /// O rabisco é menor que o toque nas duas direções: 7,9 px passa, 8,0 px não.
    #[test]
    fn rabisco_e_menor_que_o_toque_nas_duas_direcoes() {
        let ponto = |x: f64, y: f64| Ponto { x, y };
        assert!(rabisco(&[]));
        assert!(rabisco(&[ponto(10.0, 10.0), ponto(17.9, 10.0)]));
        assert!(rabisco(&[ponto(10.0, 10.0), ponto(10.0, 17.9)]));
        assert!(!rabisco(&[ponto(10.0, 10.0), ponto(18.0, 10.0)]));
        assert!(!rabisco(&[ponto(10.0, 10.0), ponto(10.0, 18.0)]));
    }

    /// Com a câmera de escala 0,5 px/mm no centro (1000, 500) mm, e a folha de 1000 x 500 px: o centro da folha é o
    /// centro da câmera; 100 px à direita são 200 mm; 50 px acima são 100 mm.
    #[test]
    fn traco_na_face_com_camera_conhecida() {
        let camera = Camera {
            centro: PontoPlanta::novo(1000.0, 500.0),
            px_por_mm: 0.5,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 500.0,
        };
        let pontos = [Ponto { x: 500.0, y: 250.0 }, Ponto { x: 600.0, y: 200.0 }];
        assert_eq!(
            traco_na_face(&pontos, camera, tela),
            vec![[1000.0, 500.0], [1200.0, 600.0]]
        );
    }

    /// A frase depois de criar: o nome do tipo (com o particípio certo), o primeiro aviso, a contagem dos outros e o
    /// aviso de ambiente.
    #[test]
    fn frase_do_criado_conta_os_avisos() {
        let aviso = |quanto: f64| AvisoDoMovel::LongeDaParede { quanto };
        assert_eq!(
            frase_do_criado(TipoDeMovel::Base, &[], false),
            "Balcão criado."
        );
        assert_eq!(
            frase_do_criado(TipoDeMovel::Base, &[aviso(30.0)], false),
            "Balcão criado. O móvel está a 30 mm da parede."
        );
        assert_eq!(
            frase_do_criado(TipoDeMovel::Aereo, &[aviso(30.0), aviso(40.0)], false),
            "Aéreo criado. O móvel está a 30 mm da parede. E mais 1 aviso."
        );
        let quatro = [aviso(30.0), aviso(40.0), aviso(50.0), aviso(60.0)];
        assert_eq!(
            frase_do_criado(TipoDeMovel::Nicho, &quatro, false),
            "Nicho criado. O móvel está a 30 mm da parede. E mais 3 avisos."
        );
        assert_eq!(
            frase_do_criado(TipoDeMovel::Torre, &[], true),
            "Torre criada. O móvel ficou no ambiente da parede, que não é o deste cômodo."
        );
        assert_eq!(
            frase_do_criado(TipoDeMovel::Torre, &[aviso(30.0)], true),
            "Torre criada. O móvel está a 30 mm da parede. O móvel ficou no ambiente da parede, que não é o deste cômodo."
        );
    }
}
