//! Ponto de instalação (`PTO`) na planta: onde cada tipo de ponto nasce e a que apoio um clique
//! se prende. Tudo aqui é função pura, sem tela e sem gravar nada; quem grava é a
//! [`Planta`](super::Planta) (módulo `construcao`), numa transação só.
//!
//! # Regra do clique na parede
//!
//! A parede é a mais perto do clique, dentro da tolerância, contando o **corpo** dela (da face
//! esquerda à direita, pela espessura e pelo lado de referência). O lado do ponto é o da face mais
//! perto do clique; empate exato, o lado de referência da parede. Assim um clique do lado de fora
//! da parede e um do lado de dentro dão pontos em faces diferentes, como o desenho mostra.

use cad2d::vistas::Escopo;
use modelo::{
    ApoioDoPonto, Id, LadoReferencia, Parede, Ponto2D, PontoPlanta, Projeto, TipoDePonto,
    ponto_no_poligono,
};

use super::seletor::paredes_do_escopo;
use super::verbos::normalizar;

/// Os tipos de ponto que a tela aceita, na ordem em que a tela os mostra.
pub const TIPOS_DE_PONTO: [TipoDePonto; 20] = [
    TipoDePonto::TomadaBaixa,
    TipoDePonto::TomadaMedia,
    TipoDePonto::TomadaAlta,
    TipoDePonto::TomadaDeUsoEspecifico,
    TipoDePonto::Interruptor,
    TipoDePonto::InterruptorParalelo,
    TipoDePonto::LuzDeTeto,
    TipoDePonto::LuzDeParede,
    TipoDePonto::Arandela,
    TipoDePonto::AguaFria,
    TipoDePonto::AguaQuente,
    TipoDePonto::Esgoto,
    TipoDePonto::Ralo,
    TipoDePonto::Gas,
    TipoDePonto::ArCondicionado,
    TipoDePonto::Dados,
    TipoDePonto::Tv,
    TipoDePonto::RegistroDeAgua,
    TipoDePonto::RegistroDeGas,
    TipoDePonto::Quadro,
];

/// Onde um tipo de ponto pode nascer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OndeFica {
    /// Só na parede (interruptor, luz de parede, água, gás...).
    SoParede,
    /// Na parede ou no piso do cômodo (tomadas, dados, TV, esgoto).
    ParedeOuPiso,
    /// Só no forro do cômodo (luz de teto).
    SoForro,
    /// Só no piso do cômodo (ralo).
    SoPiso,
}

/// Onde o tipo de ponto fica.
pub fn onde_fica(tipo: TipoDePonto) -> OndeFica {
    use TipoDePonto as T;
    match tipo {
        T::Interruptor
        | T::InterruptorParalelo
        | T::LuzDeParede
        | T::Arandela
        | T::ArCondicionado
        | T::AguaFria
        | T::AguaQuente
        | T::Gas
        | T::RegistroDeAgua
        | T::RegistroDeGas
        | T::Quadro => OndeFica::SoParede,
        T::TomadaBaixa
        | T::TomadaMedia
        | T::TomadaAlta
        | T::TomadaDeUsoEspecifico
        | T::Dados
        | T::Tv
        | T::Esgoto => OndeFica::ParedeOuPiso,
        T::LuzDeTeto => OndeFica::SoForro,
        T::Ralo => OndeFica::SoPiso,
    }
}

/// O tipo pela sigla (`TB`, `s3`...) ou pelo nome inteiro (`Tomada média`). Sem diferenciar
/// maiúsculas, acento nem espaços nas pontas. `None` se não é um tipo.
pub fn tipo_pela_sigla(texto: &str) -> Option<TipoDePonto> {
    let pedido = texto.trim();
    if pedido.is_empty() {
        return None;
    }
    let n = normalizar(pedido);
    TIPOS_DE_PONTO
        .iter()
        .copied()
        .find(|t| t.sigla() == n || normalizar(t.nome()) == n)
}

/// A parede do clique: `(parede, posição ao longo do eixo, lado de referência)`.
fn parede_do_clique(
    projeto: &Projeto,
    escopo: Escopo,
    clique: Ponto2D,
    tolerancia: f64,
) -> Option<(Id<Parede>, f64, bool)> {
    // (folga, até a face, posição, lado, parede): a menor folga vence; depois a face mais perto e
    // o menor Id.
    struct Achado {
        parede: Id<Parede>,
        folga: f64,
        ate_a_face: f64,
        posicao: f64,
        lado_referencia: bool,
    }
    let mut melhor: Option<Achado> = None;
    for (id, w) in paredes_do_escopo(projeto, escopo) {
        let (ax, ay) = (w.inicio.x, w.inicio.y);
        let (dx, dy) = (w.fim.x - ax, w.fim.y - ay);
        let comprimento = dx.hypot(dy);
        let pontas_finitas = [w.inicio.x, w.inicio.y, w.fim.x, w.fim.y]
            .iter()
            .all(|v| v.is_finite());
        if !pontas_finitas || comprimento <= 1e-9 {
            continue;
        }
        let (ux, uy) = (dx / comprimento, dy / comprimento);
        let (nx, ny) = (-uy, ux);
        let (rx, ry) = (clique.x - ax, clique.y - ay);
        let s = rx * ux + ry * uy;
        let t = rx * nx + ry * ny;
        let e = w.espessura;
        let (f0, f1) = match w.lado_referencia {
            LadoReferencia::Centro => (-e / 2.0, e / 2.0),
            LadoReferencia::Esquerdo => (-e, 0.0),
            LadoReferencia::Direito => (0.0, e),
        };
        let fora_s = 0.0_f64.max(-s).max(s - comprimento);
        let fora_t = 0.0_f64.max(f0 - t).max(t - f1);
        let folga = fora_s.hypot(fora_t);
        if folga > tolerancia {
            continue;
        }
        let ate_a_face = (t - f0).abs().min((t - f1).abs());
        let ref_positiva = w.lado_referencia != LadoReferencia::Direito;
        // A face mais perto de `t`; empate exato, a de referência.
        let diferenca = (t - f1).abs() - (t - f0).abs();
        let para_mais_n = if diferenca.abs() <= 1e-9 {
            ref_positiva
        } else {
            diferenca < 0.0
        };
        let novo = Achado {
            parede: id,
            folga,
            ate_a_face,
            posicao: s.clamp(0.0, comprimento),
            lado_referencia: para_mais_n == ref_positiva,
        };
        let ganha = match &melhor {
            None => true,
            Some(m) if (folga - m.folga).abs() > 1e-6 => folga < m.folga,
            Some(m) if (ate_a_face - m.ate_a_face).abs() > 1e-6 => ate_a_face < m.ate_a_face,
            Some(m) => id < m.parede,
        };
        if ganha {
            melhor = Some(novo);
        }
    }
    melhor.map(|m| (m.parede, m.posicao, m.lado_referencia))
}

/// O cômodo do nível mostrado que contém o clique (o de menor `Id`, se mais de um).
fn comodo_do_clique(
    projeto: &Projeto,
    escopo: Escopo,
    clique: Ponto2D,
) -> Option<Id<modelo::Comodo>> {
    let nivel_mostrado = match escopo {
        Escopo::Nivel(n) => n,
        Escopo::Ambiente(a) => projeto.ambientes().obter(a)?.nivel,
        Escopo::Predio => return None,
    };
    let nivel = nivel_mostrado.or_else(|| projeto.vista().nivel_mais_baixo())?;
    let ponto = PontoPlanta {
        x: clique.x,
        y: clique.y,
    };
    projeto
        .comodos()
        .iter()
        .filter(|(_, c)| c.nivel == nivel && ponto_no_poligono(ponto, &c.contorno))
        .map(|(id, _)| id)
        .min()
}

/// Onde o ponto do tipo `tipo` fica, se o clique `clique` cair numa parede (dentro de
/// `tolerancia`) ou dentro de um cômodo do nível mostrado. Erro em português se o clique não serve.
pub fn apoio_do_clique(
    projeto: &Projeto,
    escopo: Escopo,
    tipo: TipoDePonto,
    clique: Ponto2D,
    tolerancia: f64,
) -> Result<ApoioDoPonto, String> {
    if !(clique.x.is_finite() && clique.y.is_finite()) {
        return Err("Ponto inválido.".to_owned());
    }
    let na_parede = parede_do_clique(projeto, escopo, clique, tolerancia).map(
        |(parede, posicao, lado_referencia)| ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        },
    );
    let comodo = comodo_do_clique(projeto, escopo, clique);
    let ponto = PontoPlanta {
        x: clique.x,
        y: clique.y,
    };
    match onde_fica(tipo) {
        OndeFica::SoParede => na_parede.ok_or_else(|| "Clique numa parede.".to_owned()),
        OndeFica::ParedeOuPiso => na_parede
            .or_else(|| comodo.map(|comodo| ApoioDoPonto::Piso { comodo, ponto }))
            .ok_or_else(|| "Clique numa parede ou dentro de um cômodo.".to_owned()),
        OndeFica::SoForro => comodo
            .map(|comodo| ApoioDoPonto::Forro { comodo, ponto })
            .ok_or_else(|| "Clique dentro de um cômodo.".to_owned()),
        OndeFica::SoPiso => comodo
            .map(|comodo| ApoioDoPonto::Piso { comodo, ponto })
            .ok_or_else(|| "Clique dentro de um cômodo.".to_owned()),
    }
}

/// A altura máxima do apoio, em mm: a da parede; o pé-direito do cômodo (ou o do nível dele) no
/// piso e no forro. `None` se o objeto do apoio não existe no projeto.
pub fn altura_maxima(projeto: &Projeto, apoio: &ApoioDoPonto) -> Option<f64> {
    match apoio {
        ApoioDoPonto::Parede { parede, .. } => projeto.paredes().obter(*parede).map(|w| w.altura),
        ApoioDoPonto::Forro { comodo, .. } | ApoioDoPonto::Piso { comodo, .. } => {
            let c = projeto.comodos().obter(*comodo)?;
            c.pe_direito
                .or_else(|| projeto.niveis().obter(c.nivel).map(|n| n.pe_direito))
        }
    }
}

/// Confere a altura do ponto: `None` (a definir) vale; senão precisa ser zero ou maior e não pode
/// passar do topo do apoio (com tolerância de 1e-6 mm).
pub fn conferir_altura(
    projeto: &Projeto,
    apoio: &ApoioDoPonto,
    altura: Option<f64>,
) -> Result<(), String> {
    let Some(altura) = altura else {
        return Ok(());
    };
    if !altura.is_finite() || altura < 0.0 {
        return Err("A altura do ponto precisa ser zero ou maior.".to_owned());
    }
    if let Some(topo) = altura_maxima(projeto, apoio)
        && altura > topo + 1e-6
    {
        let n = cad2d::comandos::numero_em_texto;
        return Err(format!(
            "A altura do ponto ({} mm) passa do topo ({} mm).",
            n(altura),
            n(topo)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use cad2d::vistas::{ParametrosVista, gerar_planta};
    use modelo::{Ambiente, Comodo, Fase, Forma2D, Nivel, Parede, Ponto, Projeto};

    const TOLERANCIA: f64 = 50.0;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta { x, y }
    }

    fn q(x: f64, y: f64) -> Ponto2D {
        Ponto2D::novo(x, y)
    }

    fn parede_em(
        ambiente: Id<Ambiente>,
        nivel: Option<Id<Nivel>>,
        inicio: PontoPlanta,
        fim: PontoPlanta,
        lado: LadoReferencia,
    ) -> Parede {
        Parede {
            ambiente,
            nivel,
            inicio,
            fim,
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: lado,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
            material_face_esquerda: None,
            material_face_direita: None,
        }
    }

    /// Parede sul (0,0)-(4000,0), espessura 150, altura 2700; um cômodo (0,0)-(4000,3000) no nível.
    struct Cena {
        projeto: Projeto,
        nivel: Id<Nivel>,
        parede: Id<Parede>,
        comodo: Id<Comodo>,
    }

    fn cena_com(lado: LadoReferencia) -> Cena {
        let mut projeto = Projeto::novo("teste");
        let ((nivel, parede, comodo), _) = projeto
            .transacao("cena", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 1,
                });
                let parede = tx.inserir(parede_em(
                    ambiente,
                    Some(nivel),
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    lado,
                ));
                let comodo = tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: vec![
                        pt(0.0, 0.0),
                        pt(4000.0, 0.0),
                        pt(4000.0, 3000.0),
                        pt(0.0, 3000.0),
                    ],
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                Ok((nivel, parede, comodo))
            })
            .unwrap();
        Cena {
            projeto,
            nivel,
            parede,
            comodo,
        }
    }

    fn apoio(c: &Cena, tipo: TipoDePonto, clique: Ponto2D) -> Result<ApoioDoPonto, String> {
        apoio_do_clique(
            &c.projeto,
            Escopo::Nivel(Some(c.nivel)),
            tipo,
            clique,
            TOLERANCIA,
        )
    }

    fn parede_do(a: &ApoioDoPonto) -> (Id<Parede>, f64, bool) {
        match a {
            ApoioDoPonto::Parede {
                parede,
                posicao,
                lado_referencia,
            } => (*parede, *posicao, *lado_referencia),
            outro => panic!("devia ser parede, veio {outro:?}"),
        }
    }

    #[test]
    fn interruptor_do_lado_de_cima_e_de_baixo_da_parede_sul() {
        let c = cena_com(LadoReferencia::Centro);
        let (p, pos, lado) =
            parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, 100.0)).unwrap());
        assert_eq!((p, pos, lado), (c.parede, 1000.0, true));
        let (p, pos, lado) =
            parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, -100.0)).unwrap());
        assert_eq!((p, pos, lado), (c.parede, 1000.0, false));
    }

    /// O lado do ponto segue a face que o clique escolhe, para cada lado de referência. O corpo é
    /// Direito 0..150, Esquerdo -150..0, Centro -75..75.
    #[test]
    fn lado_segue_o_corpo_da_parede_conforme_o_lado_de_referencia() {
        let casos = [
            (LadoReferencia::Centro, 100.0, true),
            (LadoReferencia::Centro, -100.0, false),
            (LadoReferencia::Direito, 100.0, false),
            (LadoReferencia::Esquerdo, -100.0, false),
        ];
        for (lado, y, esperado) in casos {
            let c = cena_com(lado);
            let (_, _, obtido) =
                parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, y)).unwrap());
            assert_eq!(obtido, esperado, "lado {lado:?}, clique em y={y}");
        }
        // O lado de fora do corpo fica de fora da tolerância (folga de 100 mm, maior que 50).
        let direito = cena_com(LadoReferencia::Direito);
        assert_eq!(
            apoio(&direito, TipoDePonto::Interruptor, q(1000.0, -100.0)).unwrap_err(),
            "Clique numa parede."
        );
        let esquerdo = cena_com(LadoReferencia::Esquerdo);
        assert_eq!(
            apoio(&esquerdo, TipoDePonto::Interruptor, q(1000.0, 100.0)).unwrap_err(),
            "Clique numa parede."
        );
    }

    /// O lado do ponto (`lado_referencia`) para os seis casos: o clique de dentro do corpo e os dois
    /// de fora, perto da face do outro lado. Fora do corpo, a face mais perto é a que vale.
    #[test]
    fn o_lado_do_ponto_segue_a_face_escolhida_nos_seis_casos() {
        let casos = [
            (LadoReferencia::Centro, 100.0, true),
            (LadoReferencia::Centro, -100.0, false),
            (LadoReferencia::Direito, 100.0, false),
            (LadoReferencia::Esquerdo, -100.0, false),
            (LadoReferencia::Direito, -20.0, true),
            (LadoReferencia::Esquerdo, 20.0, true),
        ];
        for (lado, y, esperado) in casos {
            let c = cena_com(lado);
            let (_, _, obtido) =
                parede_do(&apoio(&c, TipoDePonto::TomadaBaixa, q(1000.0, y)).unwrap());
            assert_eq!(obtido, esperado, "lado {lado:?}, clique em y={y}");
        }
    }

    /// Confere contra o desenho: a haste da tomada começa na face do lado clicado.
    #[test]
    fn o_desenho_poe_a_haste_na_face_do_lado_clicado() {
        let casos = [
            (LadoReferencia::Centro, 100.0, 75.0),
            (LadoReferencia::Centro, -100.0, -75.0),
            (LadoReferencia::Direito, 100.0, 150.0),
            (LadoReferencia::Esquerdo, -100.0, -150.0),
            (LadoReferencia::Direito, -20.0, 0.0),
            (LadoReferencia::Esquerdo, 20.0, 0.0),
        ];
        for (lado, y, face_y) in casos {
            let mut c = cena_com(lado);
            let a = apoio(&c, TipoDePonto::TomadaBaixa, q(1000.0, y)).unwrap();
            let ((ponto_id,), _) = c
                .projeto
                .transacao("ponto", move |tx| {
                    Ok((tx.inserir(Ponto {
                        tipo: TipoDePonto::TomadaBaixa,
                        apoio: a,
                        altura: None,
                        cano: Vec::new(),
                        potencia_w: None,
                        comandos: Vec::new(),
                        circuito: None,
                        observacao: String::new(),
                        fase: Fase::Existente,
                        etiquetas: Vec::new(),
                    }),))
                })
                .unwrap();
            let vista = gerar_planta(
                &c.projeto,
                Escopo::Nivel(Some(c.nivel)),
                &ParametrosVista::default(),
            );
            let uuid = ponto_id.uuid();
            let achou = vista.documento.modelo.iter().any(|e| {
                let Forma2D::Linha(l) = &e.forma else {
                    return false;
                };
                vista.origens.get(&e.id) == Some(&uuid)
                    && (l.inicio.x - 1000.0).abs() < 1e-6
                    && (l.inicio.y - face_y).abs() < 1e-6
            });
            assert!(
                achou,
                "lado {lado:?}, clique em y={y}: a haste devia começar em y={face_y}"
            );
        }
    }

    #[test]
    fn dentro_da_espessura_a_face_mais_perto_decide() {
        let c = cena_com(LadoReferencia::Centro);
        let (_, _, acima) =
            parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, 30.0)).unwrap());
        let (_, _, abaixo) =
            parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, -30.0)).unwrap());
        let (_, _, meio) = parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, 0.0)).unwrap());
        assert!(acima, "y=30 vai para a face +75");
        assert!(!abaixo, "y=-30 vai para a face -75");
        assert!(
            meio,
            "y=0 empata: vai para a face de referência (+75 no Centro)"
        );
    }

    #[test]
    fn tolerancia_no_limite_entra_e_passa_nao() {
        let c = cena_com(LadoReferencia::Centro);
        assert!(apoio(&c, TipoDePonto::Interruptor, q(1000.0, 125.0)).is_ok());
        assert_eq!(
            apoio(&c, TipoDePonto::Interruptor, q(1000.0, 126.0)).unwrap_err(),
            "Clique numa parede."
        );
    }

    #[test]
    fn clique_antes_da_ponta_vai_para_a_posicao_zero() {
        let c = cena_com(LadoReferencia::Centro);
        let (_, pos, _) = parede_do(&apoio(&c, TipoDePonto::Interruptor, q(-30.0, 0.0)).unwrap());
        assert_eq!(pos, 0.0);
    }

    #[test]
    fn piso_forro_e_ralo_pelo_cômodo() {
        let c = cena_com(LadoReferencia::Centro);
        assert_eq!(
            apoio(&c, TipoDePonto::TomadaBaixa, q(2000.0, 1500.0)).unwrap(),
            ApoioDoPonto::Piso {
                comodo: c.comodo,
                ponto: pt(2000.0, 1500.0)
            }
        );
        assert!(apoio(&c, TipoDePonto::Interruptor, q(2000.0, 1500.0)).is_err());
        assert!(matches!(
            apoio(&c, TipoDePonto::LuzDeTeto, q(1000.0, 80.0)).unwrap(),
            ApoioDoPonto::Forro { .. }
        ));
        assert!(matches!(
            apoio(&c, TipoDePonto::Ralo, q(1000.0, 80.0)).unwrap(),
            ApoioDoPonto::Piso { .. }
        ));
    }

    #[test]
    fn clique_fora_de_tudo_tem_mensagem_de_cada_caso() {
        let c = cena_com(LadoReferencia::Centro);
        assert_eq!(
            apoio(&c, TipoDePonto::TomadaBaixa, q(9000.0, 9000.0)).unwrap_err(),
            "Clique numa parede ou dentro de um cômodo."
        );
        assert_eq!(
            apoio(&c, TipoDePonto::LuzDeTeto, q(9000.0, 9000.0)).unwrap_err(),
            "Clique dentro de um cômodo."
        );
        assert_eq!(
            apoio(&c, TipoDePonto::Interruptor, q(f64::NAN, 0.0)).unwrap_err(),
            "Ponto inválido."
        );
    }

    #[test]
    fn parede_de_outro_nivel_e_comodo_de_outro_nivel_nao_sao_candidatos() {
        let mut c = cena_com(LadoReferencia::Centro);
        let ((p2, c2), _) = c
            .projeto
            .transacao("outro nível", |tx| {
                let n2 = tx.inserir(Nivel {
                    nome: "Segundo".into(),
                    elevacao: 2800.0,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: Vec::new(),
                });
                let amb2 = tx.inserir(Ambiente {
                    nome: "Quarto".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: Some(n2),
                    etiquetas: Vec::new(),
                    codigo: 2,
                });
                let p2 = tx.inserir(parede_em(
                    amb2,
                    Some(n2),
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    LadoReferencia::Centro,
                ));
                let c2 = tx.inserir(Comodo {
                    nome: "Quarto".into(),
                    nivel: n2,
                    ambiente: Some(amb2),
                    contorno: vec![
                        pt(0.0, 0.0),
                        pt(4000.0, 0.0),
                        pt(4000.0, 3000.0),
                        pt(0.0, 3000.0),
                    ],
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                Ok((p2, c2))
            })
            .unwrap();
        let (p, _, _) = parede_do(&apoio(&c, TipoDePonto::Interruptor, q(1000.0, 100.0)).unwrap());
        assert_eq!(p, c.parede, "a parede do outro nível não entra");
        assert_ne!(p, p2);
        assert_eq!(
            apoio(&c, TipoDePonto::TomadaBaixa, q(2000.0, 1500.0)).unwrap(),
            ApoioDoPonto::Piso {
                comodo: c.comodo,
                ponto: pt(2000.0, 1500.0)
            }
        );
        assert_ne!(c.comodo, c2);
    }

    #[test]
    fn onde_fica_cobre_os_20_e_os_tipos_nao_se_repetem() {
        use std::collections::HashSet;
        let unicos: HashSet<TipoDePonto> = TIPOS_DE_PONTO.iter().copied().collect();
        assert_eq!(unicos.len(), 20);
        let conta = |o: OndeFica| {
            TIPOS_DE_PONTO
                .iter()
                .filter(|t| onde_fica(**t) == o)
                .count()
        };
        assert_eq!(conta(OndeFica::SoParede), 11);
        assert_eq!(conta(OndeFica::ParedeOuPiso), 7);
        assert_eq!(conta(OndeFica::SoForro), 1);
        assert_eq!(conta(OndeFica::SoPiso), 1);
        assert_eq!(onde_fica(TipoDePonto::LuzDeTeto), OndeFica::SoForro);
        assert_eq!(onde_fica(TipoDePonto::Ralo), OndeFica::SoPiso);
        assert_eq!(onde_fica(TipoDePonto::Gas), OndeFica::SoParede);
        assert_eq!(onde_fica(TipoDePonto::Tv), OndeFica::ParedeOuPiso);
    }

    #[test]
    fn tipo_pela_sigla_aceita_sigla_e_nome() {
        assert_eq!(
            tipo_pela_sigla(" tue "),
            Some(TipoDePonto::TomadaDeUsoEspecifico)
        );
        assert_eq!(
            tipo_pela_sigla("s3"),
            Some(TipoDePonto::InterruptorParalelo)
        );
        assert_eq!(tipo_pela_sigla("xx"), None);
        assert_eq!(tipo_pela_sigla(""), None);
        assert_eq!(
            tipo_pela_sigla("tomada média"),
            Some(TipoDePonto::TomadaMedia)
        );
    }

    #[test]
    fn conferir_altura_respeita_zero_e_o_topo() {
        let c = cena_com(LadoReferencia::Centro);
        let a = apoio(&c, TipoDePonto::Interruptor, q(1000.0, 100.0)).unwrap();
        let conf = |h: Option<f64>| conferir_altura(&c.projeto, &a, h);
        assert!(conf(Some(0.0)).is_ok());
        assert!(conf(Some(2700.0)).is_ok());
        assert_eq!(
            conf(Some(2701.0)).unwrap_err(),
            "A altura do ponto (2701 mm) passa do topo (2700 mm)."
        );
        assert!(conf(Some(-1.0)).is_err());
        assert!(conf(Some(f64::NAN)).is_err());
        assert!(conf(None).is_ok());
    }
}
