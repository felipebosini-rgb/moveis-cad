//! Desenhar móvel na parede vista de frente (M3a-1), a lógica sem tela: o painel "Móvel novo" (o contorno riscado,
//! o tipo escolhido e a prévia que "Criar" faria), a leitura do traço para a tela (`rabisco`, `traco_na_face`) e as
//! frases da faixa (o pedido do desenho, a peça que o risco reto pôs). Nada aqui grava: quem grava é
//! `tela/parede.rs`, com `croqui_movel::criar_movel` e `croqui_movel::por_peca`. Sem `web_sys`, então roda nos testes
//! do Linux. Unidades: mm na face (`x` desde o canto esquerdo de quem olha, `z` desde o piso).

use croqui::elevacao::Face;
use croqui_movel::{
    AvisoDoMovel, IdDaPeca, PecaDoMovel, Previa, Retangulo, TipoDeMovel, palpite, previa,
};
use modelo::Projeto;

use crate::croqui_tela::{Camera, TOQUE_PX, Tela};
use crate::gesto::Ponto;

/// O nome acessível do botão que liga o desenho da vista (desligado).
pub const DESENHAR: &str = "Desenhar móvel";
/// O nome acessível do botão quando o desenho está ligado.
pub const PARAR: &str = "Parar de desenhar móvel";
/// O texto visível do botão do desenho (a barra cabe numa linha só a 1180 px).
pub const MOVEL: &str = "Móvel";
/// A faixa pede o contorno quando o desenho liga, com a parede sem móvel.
pub const CONTORNE: &str = "Contorne o lugar do móvel num traço só.";
/// A faixa pede o contorno com a caneta, com a parede sem móvel, quando só a caneta desenha (o dedo está desligado).
pub const CONTORNE_COM_CANETA: &str = "Contorne com a caneta o lugar do móvel, num traço só.";
/// A faixa pede o contorno com a caneta, com a parede com móvel, quando só a caneta desenha: a frase do risco reto
/// dentro de móvel vem depois.
pub const DENTRO_COM_CANETA: &str = "Contorne com a caneta o lugar do móvel, num traço só. Um risco reto põe divisória ou prateleira dentro de um móvel.";
/// A recusa do risco reto quando o painel "Móvel novo" está aberto: primeiro se cria ou cancela o móvel.
pub const PRIMEIRO_O_NOVO: &str = "Crie ou cancele o móvel novo primeiro.";
/// A faixa depois de uma divisória que não foi achada na lista do móvel (o risco já foi posto).
pub const DIVISORIA_CRIADA: &str = "Divisória criada. Desfazer volta atrás.";
/// A faixa depois de uma prateleira que não foi achada na lista do móvel (o risco já foi posto).
pub const PRATELEIRA_CRIADA: &str = "Prateleira criada. Desfazer volta atrás.";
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

/// A faixa do desenho ligado: a frase do risco dentro de móvel (`MSG_DENTRO`) quando a parede tem móvel, senão
/// `CONTORNE`. Com `so_caneta` (o dedo não desenha), a frase diz "com a caneta" (`CONTORNE_COM_CANETA` e
/// `DENTRO_COM_CANETA`).
pub fn pedido_do_desenho(tem_movel: bool, so_caneta: bool) -> &'static str {
    match (tem_movel, so_caneta) {
        (false, false) => CONTORNE,
        (false, true) => CONTORNE_COM_CANETA,
        (true, false) => croqui_movel::MSG_DENTRO,
        (true, true) => DENTRO_COM_CANETA,
    }
}

/// Se `texto` é uma das quatro frases de `pedido_do_desenho`, inteira.
pub fn e_pedido_do_desenho(texto: &str) -> bool {
    [
        CONTORNE,
        CONTORNE_COM_CANETA,
        croqui_movel::MSG_DENTRO,
        DENTRO_COM_CANETA,
    ]
    .contains(&texto)
}

/// A faixa depois de pôr a peça: "Divisória com 280 mm livres à esquerda. Desfazer volta atrás." ou "Prateleira com
/// 280 mm livres embaixo. Desfazer volta atrás.". O número é o vão livre (`numero_mm`).
pub fn frase_da_peca(peca: &PecaDoMovel) -> String {
    let numero = numero_mm(peca.livre);
    match peca.peca {
        IdDaPeca::Divisoria { .. } => {
            format!("Divisória com {numero} mm livres à esquerda. Desfazer volta atrás.")
        }
        IdDaPeca::Prateleira { .. } => {
            format!("Prateleira com {numero} mm livres embaixo. Desfazer volta atrás.")
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui::elevacao::{face, face_no_toque};
    use modelo::{Ambiente, Comodo, Fase, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto};

    /// A sala de x 0..4000 e y 0..3000 (paredes de 150 mm, lado Centro), como os testes do `croqui_movel`. Devolve o
    /// projeto e a face de frente da parede de baixo (y = −75).
    fn sala_e_face_de_baixo() -> (Projeto, Face) {
        let (projeto, face, _, _) = sala_com_ids();
        (projeto, face)
    }

    /// Como `sala_e_face_de_baixo`, e ainda o ambiente e a parede de baixo (para montar um móvel à mão).
    fn sala_com_ids() -> (Projeto, Face, Id<Ambiente>, Id<Parede>) {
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
        (projeto, face, amb, baixo)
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

    /// Uma peça de teste: só o tipo e o vão livre importam para a frase.
    fn peca(peca: IdDaPeca, livre: f64) -> PecaDoMovel {
        PecaDoMovel {
            peca,
            x0: 0.0,
            x1: 18.0,
            z0: 0.0,
            z1: 700.0,
            livre,
            leva: croqui_movel::LevaJunto::default(),
            cabe: true,
        }
    }

    /// O pedido do desenho: com móvel na parede, a frase longa do `croqui_movel`; sem, `CONTORNE`. Os dois textos são
    /// os de hoje, palavra por palavra (com o dedo desenhando).
    #[test]
    fn pedido_do_desenho_com_e_sem_movel() {
        assert_eq!(
            pedido_do_desenho(false, false),
            "Contorne o lugar do móvel num traço só."
        );
        assert_eq!(
            pedido_do_desenho(true, false),
            "Contorne o lugar do móvel num traço só. Um risco reto põe divisória ou prateleira dentro de um móvel."
        );
        assert_eq!(PRIMEIRO_O_NOVO, "Crie ou cancele o móvel novo primeiro.");
    }

    /// Com só a caneta desenhando, o pedido fala dela: as duas frases novas, palavra por palavra.
    #[test]
    fn pedido_do_desenho_so_caneta() {
        assert_eq!(
            pedido_do_desenho(false, true),
            "Contorne com a caneta o lugar do móvel, num traço só."
        );
        assert_eq!(
            pedido_do_desenho(true, true),
            "Contorne com a caneta o lugar do móvel, num traço só. Um risco reto põe divisória ou prateleira dentro de um móvel."
        );
    }

    /// `e_pedido_do_desenho` pega as quatro frases inteiras e nenhuma outra da faixa.
    #[test]
    fn e_pedido_do_desenho_so_as_quatro_frases() {
        for tem in [false, true] {
            for caneta in [false, true] {
                assert!(e_pedido_do_desenho(pedido_do_desenho(tem, caneta)));
            }
        }
        assert!(!e_pedido_do_desenho(PRIMEIRO_O_NOVO));
        assert!(!e_pedido_do_desenho("Balcão criado."));
        assert!(!e_pedido_do_desenho(""));
        assert!(!e_pedido_do_desenho(
            "Contorne com a caneta o lugar do móvel, num traço só. Um risco"
        ));
    }

    /// As duas frases da peça: com 280.0 o número sai inteiro; com 351.5, com vírgula.
    #[test]
    fn frase_da_peca_com_inteiro_e_com_meio_mm() {
        assert_eq!(
            frase_da_peca(&peca(IdDaPeca::Divisoria { vao: 3 }, 280.0)),
            "Divisória com 280 mm livres à esquerda. Desfazer volta atrás."
        );
        assert_eq!(
            frase_da_peca(&peca(IdDaPeca::Divisoria { vao: 3 }, 351.5)),
            "Divisória com 351,5 mm livres à esquerda. Desfazer volta atrás."
        );
        assert_eq!(
            frase_da_peca(&peca(IdDaPeca::Prateleira { no: 7 }, 280.0)),
            "Prateleira com 280 mm livres embaixo. Desfazer volta atrás."
        );
        assert_eq!(
            frase_da_peca(&peca(IdDaPeca::Prateleira { no: 7 }, 351.5)),
            "Prateleira com 351,5 mm livres embaixo. Desfazer volta atrás."
        );
    }

    /// As peças da parede (`pecas_dos_moveis`): sem móvel, nenhuma. Com um balcão e uma divisória em x 900 (risco em
    /// pé de z 250 a 750), uma peça só: x0 a partir de 500, 18 mm de largura e dentro do balcão (z de 0 a 870).
    #[test]
    fn pecas_da_parede_com_balcao_e_divisoria() {
        use crate::elevacao_tela::pecas_dos_moveis;
        use croqui_movel::{IdsAleatorios, criar_movel, por_peca};

        let (mut projeto, face) = sala_e_face_de_baixo();
        assert!(pecas_dos_moveis(&projeto, &face).pecas.is_empty());

        criar_movel(
            &mut projeto,
            &face,
            TipoDeMovel::Base,
            &ret(500.0, 1300.0, 0.0, 870.0),
            &mut IdsAleatorios,
        )
        .expect("o balcão é criado");
        por_peca(
            &mut projeto,
            &face,
            &[[900.0, 250.0], [900.0, 750.0]],
            &mut IdsAleatorios,
        )
        .expect("a divisória é posta");

        let pecas: Vec<PecaDoMovel> = pecas_dos_moveis(&projeto, &face)
            .pecas
            .into_iter()
            .map(|n| n.peca)
            .collect();
        assert_eq!(pecas.len(), 1, "uma divisória, e nada mais: {pecas:?}");
        let d = &pecas[0];
        assert!(matches!(d.peca, IdDaPeca::Divisoria { .. }));
        assert!(d.x0 >= 500.0, "a divisória está no balcão: {d:?}");
        assert!((d.x1 - d.x0 - 18.0).abs() < 1e-6, "18 mm de largura: {d:?}");
        assert!(d.z0 >= 0.0 && d.z1 <= 870.0, "dentro do balcão: {d:?}");
    }

    /// Um móvel livre (sem receita), com dois tampos de 800 x 560 x 18 como `movel_livre` do `croqui_movel`: a face o
    /// lista (com as medidas das chapas, `croqui_movel/tests/na_face.rs`), ele não tem peça, e uma divisória posta
    /// dentro dele recusa com a frase do Windows, sem mexer no projeto.
    #[test]
    fn movel_livre_com_chapas_fica_na_face_sem_pecas_e_recusa_a_peca() {
        use crate::elevacao_tela::pecas_dos_moveis;
        use croqui_movel::{IdsAleatorios, moveis_da_face, pecas_do_movel, por_peca};
        use modelo::{
            Chapa, Fitas, Material, Medida, Movel, Origem, Papel, TipoMaterial, Transformacao, Veio,
        };

        let (mut projeto, face, amb, baixo) = sala_com_ids();
        let mm = |v: f64| Medida::de_mm(v).expect("mm");
        let (livre, _) = projeto
            .transacao("móvel livre", |tx| {
                let material = tx.inserir(Material {
                    nome: "MDF Branco 18".into(),
                    codigo: "MDF-B18".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Chapa {
                        espessura: Medida::de_decimos(180),
                        comprimento: Medida::de_decimos(27500),
                        largura: Medida::de_decimos(18500),
                        tem_veio: false,
                        refilo: Medida::ZERO,
                    },
                    cor: Some([200, 200, 200]),
                    textura: None,
                    aparencia: None,
                });
                let movel = tx.inserir_movel(Movel {
                    ambiente: amb,
                    nome: "Livre".into(),
                    // Girado 180° como o `movel_livre` do `croqui_movel`: a face (espelhada em relação ao mundo nesta
                    // sala) o põe de x 500 a 1300 e de y 0 a 560, encostado na parede de baixo.
                    posicao: Transformacao {
                        translacao: [3500.0, 560.0, 0.0],
                        rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
                    },
                    receita: None,
                    ajustes: vec![],
                    encostado_em: Some(baixo),
                    etiquetas: vec![],
                    numero: 0,
                    proximo_numero_peca: 1,
                    bancada: None,
                });
                for z in [0.0, 852.0] {
                    tx.inserir(Chapa {
                        numero: 0,
                        movel,
                        nome: None,
                        origem: Origem::Manual,
                        papel: Papel::Tampo,
                        comprimento: mm(800.0),
                        largura: mm(560.0),
                        espessura: mm(18.0),
                        material,
                        veio: Veio::Indiferente,
                        fitas: Fitas::default(),
                        usinagens: vec![],
                        posicao: Transformacao {
                            translacao: [0.0, 0.0, z],
                            ..Transformacao::identidade()
                        },
                        etiquetas: vec![],
                    });
                }
                Ok(movel)
            })
            .expect("o móvel livre");

        let na_face = moveis_da_face(&projeto, &face).expect("a face se lê");
        assert!(
            na_face.iter().any(|m| m.movel == livre),
            "o móvel livre está na face: {na_face:?}"
        );
        assert_eq!(
            pecas_do_movel(&projeto, &face, livre).expect("a lista do livre"),
            Vec::new()
        );
        assert!(pecas_dos_moveis(&projeto, &face).pecas.is_empty());

        // Só há tampos (z de 0 a 18 e de 852 a 870): o risco deitado em z 9, sobre o tampo de baixo, cai dentro do
        // móvel (um risco em pé em z 500 não cairia em volume nenhum, e a frase seria a de "Contorne").
        let antes = projeto.clone();
        let frase = match por_peca(
            &mut projeto,
            &face,
            &[[700.0, 9.0], [1100.0, 9.0]],
            &mut IdsAleatorios,
        ) {
            Err(frase) => frase,
            Ok(_) => panic!("o móvel livre não recebe peça"),
        };
        assert_eq!(frase, "Mude este móvel no Axiordos do Windows.");
        assert!(projeto == antes, "a recusa não mexe no projeto");
    }

    /// Uma divisória que ficou fora do nicho (ele encolheu e ela não cabe mais): a lista da tela não a mostra, e
    /// `pecas_do_movel` a segue listando (como em `croqui_movel/tests/pecas.rs`, `nicho_com_divisoria_que_nao_cabe`).
    #[test]
    fn divisoria_fora_do_nicho_nao_aparece_na_tela() {
        use crate::elevacao_tela::pecas_dos_moveis;
        use croqui::elevacao::Canto;
        use croqui_movel::{
            IdsAleatorios, MudancaDoMovel, corrigir_movel, criar_movel, pecas_do_movel, por_peca,
        };

        let (mut projeto, face) = sala_e_face_de_baixo();
        let (criado, _) = criar_movel(
            &mut projeto,
            &face,
            TipoDeMovel::Nicho,
            &ret(500.0, 1300.0, 1000.0, 1700.0),
            &mut IdsAleatorios,
        )
        .expect("o nicho é criado");
        por_peca(
            &mut projeto,
            &face,
            &[[1027.0, 1100.0], [1027.0, 1500.0]],
            &mut IdsAleatorios,
        )
        .expect("a divisória é posta");
        corrigir_movel(
            &mut projeto,
            &face,
            criado.movel,
            &MudancaDoMovel {
                distancia: None,
                largura: Some(500.0),
                altura: None,
                base: None,
                profundidade: None,
            },
            Canto::Esquerdo,
            &mut IdsAleatorios,
        )
        .expect("o nicho encolhe");

        assert!(
            pecas_dos_moveis(&projeto, &face).pecas.is_empty(),
            "a divisória fora do nicho não aparece na tela"
        );
        assert_eq!(
            pecas_do_movel(&projeto, &face, criado.movel)
                .expect("a lista do nicho")
                .len(),
            1,
            "e continua na lista do móvel"
        );
    }

    /// Uma prateleira que ficou acima do móvel: o nicho vai de 1000 a 1700 mm, e a prateleira no risco de z 1630 tem
    /// 600 mm livres embaixo (campo `livre`). Ao encolher o nicho para 500 mm de altura, ela sai da lista da tela; a do
    /// risco de z 1330 (300 mm livres) cabe e continua à vista. `pecas_do_movel` segue listando as duas.
    #[test]
    fn prateleira_acima_do_movel_nao_aparece_na_tela() {
        use crate::elevacao_tela::pecas_dos_moveis;
        use croqui::elevacao::Canto;
        use croqui_movel::{
            IdsAleatorios, MudancaDoMovel, corrigir_movel, criar_movel, pecas_do_movel, por_peca,
        };

        let (mut projeto, face) = sala_e_face_de_baixo();
        let (criado, _) = criar_movel(
            &mut projeto,
            &face,
            TipoDeMovel::Nicho,
            &ret(500.0, 1300.0, 1000.0, 1700.0),
            &mut IdsAleatorios,
        )
        .expect("o nicho é criado");
        for z in [1630.0, 1330.0] {
            por_peca(
                &mut projeto,
                &face,
                &[[700.0, z], [1100.0, z]],
                &mut IdsAleatorios,
            )
            .expect("a prateleira é posta");
        }
        assert_eq!(
            pecas_dos_moveis(&projeto, &face).pecas.len(),
            2,
            "as duas prateleiras estão à vista antes de encolher"
        );

        corrigir_movel(
            &mut projeto,
            &face,
            criado.movel,
            &MudancaDoMovel {
                distancia: None,
                largura: None,
                altura: Some(500.0),
                base: None,
                profundidade: None,
            },
            Canto::Esquerdo,
            &mut IdsAleatorios,
        )
        .expect("o nicho encolhe para 500 de altura");

        let visiveis: Vec<PecaDoMovel> = pecas_dos_moveis(&projeto, &face)
            .pecas
            .into_iter()
            .map(|n| n.peca)
            .collect();
        assert_eq!(
            visiveis.len(),
            1,
            "só a prateleira que cabe continua à vista: {visiveis:?}"
        );
        assert!(
            matches!(visiveis[0].peca, IdDaPeca::Prateleira { .. })
                && visiveis[0].z0 >= 1000.0
                && visiveis[0].z1 <= 1500.5,
            "a que ficou é a de 300 mm livres, dentro do nicho de 1000 a 1500: {visiveis:?}"
        );
        assert_eq!(
            pecas_do_movel(&projeto, &face, criado.movel)
                .expect("a lista do nicho")
                .len(),
            2,
            "as duas continuam na lista do móvel"
        );
    }
}
