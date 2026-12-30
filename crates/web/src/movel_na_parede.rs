//! Desenhar móvel na parede vista de frente (M3a-1), a lógica sem tela: o painel "Móvel novo" (o contorno riscado,
//! o tipo escolhido e a prévia que "Criar" faria), a leitura do traço para a tela (`rabisco`, `traco_na_face`) e as
//! frases da faixa (o pedido do desenho, a peça que o risco reto pôs). Nada aqui grava: quem grava é
//! `tela/parede.rs`, com `croqui_movel::criar_movel` e `croqui_movel::por_peca`. Sem `web_sys`, então roda nos testes
//! do Linux. Unidades: mm na face (`x` desde o canto esquerdo de quem olha, `z` desde o piso).

use croqui::elevacao::Face;
use croqui_movel::{
    AvisoDoMovel, IdDaPeca, PecaDoMovel, Previa, Retangulo, TipoDeMovel, oferta_no_traco, palpite,
    previa,
};
use modelo::Projeto;

use crate::modulos_na_parede::{PerguntaDeModulos, frase_dos_modulos};

use crate::croqui_tela::{Camera, TOQUE_PX, Tela, aplicar_cedo_demais};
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
/// A frase depois de criar os módulos, quando eles ficaram no ambiente da parede (ver `frase_dos_modulos_novos`).
pub const AMBIENTE_DOS_MODULOS: &str =
    "Os móveis ficaram no ambiente da parede, que não é o deste cômodo.";

/// O painel "Móvel novo": o contorno riscado, o tipo escolhido e o que "Criar" vai fazer. Nada gravado ainda.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoMovelNovo {
    pub contorno: Retangulo,
    pub tipo: TipoDeMovel,
    pub previa: Previa,
    pub erro: Option<String>,
    /// A pergunta "Dividir em módulos?", quando o traço passa da chapa e cabe dividir (`oferta_no_traco`). Com ela, a
    /// prévia não sai recusada, e "Criar" cria os módulos (`criar_modulos`), não um móvel só.
    pub dividindo: Option<PerguntaDeModulos>,
    /// O número de módulos que a pessoa escolheu por último ("−" ou "+"). Fica mesmo sem pergunta na tela: ao trocar o
    /// tipo para um que tem pergunta, ele volta se couber na faixa do tipo novo (`montar`). Não some quando não cabe.
    pub modulos_escolhidos: Option<u32>,
    /// Quando "−" ou "+" tocou por último (ms do relógio). Com a pergunta na tela, "Cancelar" não age logo depois
    /// (`cancelar_cedo_demais`): o toque duplo em "−" cai no rodapé que subiu.
    pub mudou_em_ms: Option<f64>,
}

impl PainelDoMovelNovo {
    /// Com o palpite do tipo. `agora_ms` é a hora em que a pergunta de dividir abre (se ela abrir).
    pub fn novo(
        projeto: &Projeto,
        face: &Face,
        contorno: Retangulo,
        agora_ms: f64,
    ) -> Result<Self, String> {
        let tipo = palpite(&contorno);
        Self::montar(projeto, face, tipo, contorno, None, agora_ms)
    }

    /// Troca o tipo e refaz a prévia a partir do CONTORNO (não da prévia anterior). Limpa `erro`. Mantém o número de
    /// módulos escolhido, se ele cabe na faixa do tipo novo; senão, o mínimo.
    pub fn com_tipo(
        &self,
        projeto: &Projeto,
        face: &Face,
        tipo: TipoDeMovel,
        agora_ms: f64,
    ) -> Result<Self, String> {
        Self::montar(
            projeto,
            face,
            tipo,
            self.contorno,
            self.modulos_escolhidos,
            agora_ms,
        )
    }

    /// Muda a pergunta com `mudar` ("−" ou "+") e guarda o número escolhido e a hora do toque. Tira o erro. Sem
    /// pergunta na tela, só guarda a hora (não há número a mudar).
    pub fn mudar_modulos(&mut self, mudar: impl FnOnce(&mut PerguntaDeModulos), agora_ms: f64) {
        if let Some(pergunta) = self.dividindo.as_mut() {
            mudar(pergunta);
            pergunta.marcar_toque(agora_ms);
            self.modulos_escolhidos = Some(pergunta.modulos);
        }
        self.erro = None;
        self.mudou_em_ms = Some(agora_ms);
    }

    /// Se "Cancelar" (e Esc) não deve agir agora: com a pergunta na tela, menos de 500 ms depois do último "−" ou "+"
    /// (`aplicar_cedo_demais`). Sem pergunta, nunca.
    pub fn cancelar_cedo_demais(&self, agora_ms: f64) -> bool {
        self.dividindo.is_some() && aplicar_cedo_demais(self.mudou_em_ms, agora_ms)
    }

    /// A prévia do `contorno` com o `tipo`. Se ela recusa e `oferta_no_traco` acha a divisão, a pergunta nasce. Se a
    /// oferta falha (mais de 8 módulos, ou só a altura impede), a frase dela vira a recusa da prévia.
    fn montar(
        projeto: &Projeto,
        face: &Face,
        tipo: TipoDeMovel,
        contorno: Retangulo,
        modulos: Option<u32>,
        agora_ms: f64,
    ) -> Result<Self, String> {
        let mut previa = previa(projeto, face, tipo, &contorno)?;
        let mut dividindo = None;
        if previa.recusa.is_some() {
            match oferta_no_traco(projeto, face, tipo, &contorno) {
                Ok(Some(oferta)) => {
                    let mut pergunta =
                        PerguntaDeModulos::nova(oferta, tipo.nome().to_owned(), agora_ms);
                    let faixa = pergunta.oferta.minimo..=pergunta.oferta.maximo;
                    if let Some(n) = modulos.filter(|n| faixa.contains(n)) {
                        pergunta.modulos = n;
                    }
                    dividindo = Some(pergunta);
                }
                Ok(None) => {}
                Err(frase) => previa.recusa = Some(frase),
            }
        }
        Ok(Self {
            contorno,
            tipo,
            previa,
            erro: None,
            dividindo,
            modulos_escolhidos: modulos,
            mudou_em_ms: None,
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

    /// O que impede "Criar": o erro; a recusa da prévia, só quando não há a pergunta de dividir (com ela, a prévia não
    /// sai recusada).
    pub fn impede(&self) -> Option<&str> {
        let recusa = match self.dividindo {
            Some(_) => None,
            None => self.previa.recusa.as_deref(),
        };
        self.erro.as_deref().or(recusa)
    }

    /// O `x` na face, em mm, de cada junção entre os módulos da pergunta: `n − 1` valores, da esquerda para a direita.
    /// Sem pergunta, nenhum.
    pub fn divisas(&self) -> Vec<f64> {
        let Some(pergunta) = &self.dividindo else {
            return Vec::new();
        };
        let larguras = pergunta.oferta.larguras(pergunta.modulos);
        let mut x = self.previa.retangulo.x0;
        larguras
            .iter()
            .take(larguras.len().saturating_sub(1))
            .map(|largura| {
                x += largura;
                x
            })
            .collect()
    }
}

/// A faixa depois de criar `modulos` módulos do `tipo`: `frase_dos_modulos` com os avisos de todos eles; com
/// `ambiente_da_parede`, mais um espaço e `AMBIENTE_DOS_MODULOS`.
pub fn frase_dos_modulos_novos(
    tipo: TipoDeMovel,
    modulos: usize,
    avisos: &[AvisoDoMovel],
    ambiente_da_parede: bool,
) -> String {
    let frase = frase_dos_modulos(tipo.nome(), modulos, avisos);
    if ambiente_da_parede {
        format!("{frase} {AMBIENTE_DOS_MODULOS}")
    } else {
        frase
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

    /// O traço de 500 a 3500 (3000 mm, mais largo que a chapa) pergunta "Dividir em 2 módulos" em vez de recusar: sem
    /// erro, a prévia não sai recusada, a divisa cai no meio (2000 mm), e "+" leva a 3 módulos, com as divisas a 1500 e
    /// a 2500 mm.
    #[test]
    fn traco_largo_pergunta_em_dois_e_divide_a_previa() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 3500.0, 0.0, 870.0), 0.0)
                .expect("painel");
        assert_eq!(painel.tipo, TipoDeMovel::Base);
        assert_eq!(painel.medidas(), "Largura 3000 mm, altura 870 mm");
        assert_eq!(painel.impede(), None);
        assert!(
            painel.previa.recusa.is_some(),
            "a prévia recusa: o traço passa da chapa"
        );
        assert_eq!(painel.dividindo.as_ref().map(|p| p.modulos), Some(2));
        assert_eq!(painel.divisas(), vec![2000.0]);
        painel.dividindo.as_mut().expect("pergunta").mais();
        assert_eq!(painel.dividindo.as_ref().map(|p| p.modulos), Some(3));
        assert_eq!(painel.divisas(), vec![1500.0, 2500.0]);
    }

    /// "Nicho" e de volta a "Balcão" mantêm os 3 módulos escolhidos (a faixa do Nicho contém o 3); um número fora da
    /// faixa do tipo novo cai no mínimo.
    #[test]
    fn com_tipo_mantem_os_modulos_escolhidos_ou_cai_no_minimo() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 3500.0, 0.0, 870.0), 0.0)
                .expect("painel");
        painel.mudar_modulos(|p| p.mais(), 0.0);
        let nicho = painel
            .com_tipo(&projeto, &face, TipoDeMovel::Nicho, 0.0)
            .expect("nicho");
        assert_eq!(nicho.dividindo.as_ref().map(|p| p.modulos), Some(3));
        let de_volta = nicho
            .com_tipo(&projeto, &face, TipoDeMovel::Base, 0.0)
            .expect("balcão");
        assert_eq!(de_volta.dividindo.as_ref().map(|p| p.modulos), Some(3));
        // 9 passa de 8 módulos: fora da faixa, cai no mínimo (2).
        let mut fora = painel.clone();
        fora.modulos_escolhidos = Some(9);
        let minimo = fora
            .com_tipo(&projeto, &face, TipoDeMovel::Base, 0.0)
            .expect("balcão");
        assert_eq!(minimo.dividindo.as_ref().map(|p| p.modulos), Some(2));
        assert_eq!(
            minimo.modulos_escolhidos,
            Some(9),
            "o 9 fica guardado, mesmo fora da faixa"
        );
    }

    /// O número escolhido sobrevive a um tipo sem pergunta: com Aéreo em 3, Balcão (a altura de 2700 recusa) não tem
    /// pergunta, e o Aéreo de novo volta com 3. A pergunta de um tipo com a faixa do número (Aéreo) fica com 3.
    #[test]
    fn numero_escolhido_passa_por_tipo_sem_pergunta() {
        let (projeto, face) = sala_e_face_de_baixo();
        let traco = ret(500.0, 3500.0, 300.0, 3000.0);
        let painel = PainelDoMovelNovo::novo(&projeto, &face, traco, 0.0).expect("painel");
        let mut aereo = painel
            .com_tipo(&projeto, &face, TipoDeMovel::Aereo, 0.0)
            .expect("aéreo");
        assert_eq!(aereo.dividindo.as_ref().map(|p| p.modulos), Some(2));
        aereo.mudar_modulos(|p| p.mais(), 0.0);
        assert_eq!(aereo.modulos_escolhidos, Some(3));
        assert_eq!(aereo.dividindo.as_ref().map(|p| p.modulos), Some(3));

        let balcao = aereo
            .com_tipo(&projeto, &face, TipoDeMovel::Base, 0.0)
            .expect("balcão");
        assert!(balcao.dividindo.is_none(), "a altura recusa o balcão");
        assert!(balcao.impede().is_some(), "e a recusa aparece");
        assert_eq!(balcao.modulos_escolhidos, Some(3), "o número não se perde");

        let de_novo = balcao
            .com_tipo(&projeto, &face, TipoDeMovel::Aereo, 0.0)
            .expect("aéreo de novo");
        assert_eq!(de_novo.dividindo.as_ref().map(|p| p.modulos), Some(3));
        assert_eq!(de_novo.modulos_escolhidos, Some(3));
    }

    /// "Cancelar" (e Esc) não age por 500 ms depois do último "−" ou "+" com a pergunta na tela: 499 ms, sim; 500 ms,
    /// não. Sem pergunta, nunca.
    #[test]
    fn cancelar_cedo_demais_so_nos_500_ms_depois_do_mais_ou_menos() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 3500.0, 0.0, 870.0), 0.0)
                .expect("painel");
        assert!(!painel.cancelar_cedo_demais(0.0), "sem toque ainda");
        painel.mudar_modulos(|p| p.mais(), 1000.0);
        assert!(painel.cancelar_cedo_demais(1499.0), "499 ms depois: espera");
        let pergunta = painel.dividindo.as_ref().expect("pergunta");
        assert!(pergunta.cedo_demais(1499.0), "\"Criar\" espera igual");
        assert!(!pergunta.cedo_demais(1500.0), "e age igual");
        assert!(!painel.cancelar_cedo_demais(1500.0), "500 ms depois: age");
        let mut sem =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0), 0.0)
                .expect("painel");
        sem.mudar_modulos(|p| p.mais(), 1000.0);
        assert!(
            !sem.cancelar_cedo_demais(1200.0),
            "sem pergunta, nunca espera"
        );
    }

    /// Sem a faixa de módulos, tudo como antes: um contorno de 800 não tem pergunta nem divisa. Com 3000 de altura
    /// (acima do pé-direito do teste), não há pergunta e `impede` dá a frase da altura.
    #[test]
    fn traco_sem_oferta_fica_como_antes() {
        let (projeto, face) = sala_e_face_de_baixo();
        let balcao = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0), 0.0)
            .expect("painel");
        assert!(balcao.dividindo.is_none());
        assert!(balcao.divisas().is_empty());
        assert_eq!(balcao.impede(), None);

        let alto = ret(500.0, 3500.0, 0.0, 3000.0);
        let painel = PainelDoMovelNovo::novo(&projeto, &face, alto, 0.0).expect("painel");
        assert!(painel.dividindo.is_none(), "sem pergunta com a altura");
        assert!(painel.divisas().is_empty());
        // Só a altura impede a divisão: a frase que vale é a dela (o `Err` da oferta troca a recusa da prévia), e não a
        // da largura, que a prévia diz primeiro.
        let frase = painel.impede().expect("a recusa da altura");
        assert!(frase.starts_with("A altura total de 3000 mm"), "{frase}");
    }

    /// Com a pergunta na tela, o erro do painel impede; a recusa da prévia não impede (ela não existe com a pergunta).
    #[test]
    fn erro_com_pergunta_impede() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 3500.0, 0.0, 870.0), 0.0)
                .expect("painel");
        assert_eq!(painel.impede(), None);
        painel.erro = Some("Não foi possível criar o móvel: teste.".to_owned());
        assert_eq!(
            painel.impede(),
            Some("Não foi possível criar o móvel: teste.")
        );
    }

    /// As frases depois de criar: os tipos no plural, e o aviso de ambiente com a frase dos módulos.
    #[test]
    fn frases_dos_modulos_novos() {
        assert_eq!(
            frase_dos_modulos_novos(TipoDeMovel::Base, 2, &[], false),
            "2 balcões. A ferragem de união não entra na lista."
        );
        assert_eq!(
            frase_dos_modulos_novos(TipoDeMovel::Base, 2, &[], true),
            "2 balcões. A ferragem de união não entra na lista. Os móveis ficaram no ambiente da parede, que não é o deste cômodo."
        );
        assert_eq!(
            frase_dos_modulos_novos(TipoDeMovel::Torre, 3, &[], false),
            "3 torres. A ferragem de união não entra na lista."
        );
    }

    /// O palpite e a prévia do contorno de 800 x 870 mm: balcão, de 0 a 870 de altura, sem recusa.
    #[test]
    fn palpite_e_previa_do_contorno_de_balcao() {
        let (projeto, face) = sala_e_face_de_baixo();
        let painel = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0), 0.0)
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
        let inicial =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0), 0.0)
                .expect("painel");
        let aereo = inicial
            .com_tipo(&projeto, &face, TipoDeMovel::Aereo, 0.0)
            .expect("aéreo");
        assert_eq!(aereo.previa.retangulo, ret(500.0, 1300.0, 40.0, 870.0));
        assert_eq!(aereo.medidas(), "Largura 800 mm, altura 830 mm");
        let de_volta = aereo
            .com_tipo(&projeto, &face, TipoDeMovel::Base, 0.0)
            .expect("balcão");
        assert_eq!(de_volta, inicial);
    }

    /// Com uma medida quebrada (um décimo de mm), a frase tem uma casa e vírgula; um inteiro (ou a 0,04 dele) sai sem
    /// casa.
    #[test]
    fn largura_quebrada_sai_com_uma_casa_e_virgula() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0), 0.0)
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
        let painel = PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 530.0, 40.0, 870.0), 0.0)
            .expect("painel");
        let frase = painel.previa.recusa.clone().expect("recusa");
        assert_eq!(painel.impede(), Some(frase.as_str()));
        assert!(!frase.is_empty());
    }

    /// Um erro do painel tem prioridade sobre a recusa da prévia, e `impede` o devolve.
    #[test]
    fn erro_do_painel_impede_antes_da_recusa() {
        let (projeto, face) = sala_e_face_de_baixo();
        let mut painel =
            PainelDoMovelNovo::novo(&projeto, &face, ret(500.0, 1300.0, 40.0, 870.0), 0.0)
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
