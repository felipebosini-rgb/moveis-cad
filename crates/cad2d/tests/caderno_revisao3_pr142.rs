//! Caderno, 3ª revisão do PR 142 (conferência final do D7): um bloco de testes por item (T1 a T10)
//! e o da intermitência do S8. Cada item tem teste que falha antes da correção e passa depois.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, PlanoDoCaderno, gerar};
use cad2d::vistas::{Escopo, EtiquetasDeComodo, ParametrosVista, gerar_planta};
use modelo::{
    Abertura, Ambiente, CaminhoDaEscada, Comodo, Escada, Fase, Forma2D, Id, LadoReferencia, Nivel,
    Parede, PontoPlanta, Projeto, TipoAbertura, TipoDaVista, TipoDeEscada,
};

// ---------------------------------------------------------------------------------------
// Ajudantes geométricos e de cortes
// ---------------------------------------------------------------------------------------

/// Um corte do plano: nome e os extremos `(de, ate)`.
type Corte = (String, PontoPlanta, PontoPlanta);
type Vetor = (f64, f64);

fn cortes(plano: &PlanoDoCaderno) -> Vec<Corte> {
    plano
        .vistas
        .iter()
        .filter_map(|v| match &v.definicao.tipo {
            TipoDaVista::Corte { de, ate, .. } => Some((v.definicao.nome.clone(), *de, *ate)),
            _ => None,
        })
        .collect()
}

fn corte<'a>(cs: &'a [Corte], nome: &str) -> &'a Corte {
    cs.iter()
        .find(|c| c.0 == nome)
        .unwrap_or_else(|| panic!("corte {nome} ausente: {cs:?}"))
}

fn sub(a: PontoPlanta, b: PontoPlanta) -> Vetor {
    (a.x - b.x, a.y - b.y)
}

fn norma(v: Vetor) -> f64 {
    v.0.hypot(v.1)
}

fn cruz(a: Vetor, b: Vetor) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn produto(a: Vetor, b: Vetor) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn direcao(c: &Corte) -> Vetor {
    let d = sub(c.2, c.1);
    (d.0 / norma(d), d.1 / norma(d))
}

/// A reta do corte passa pelo ponto (dentro de 1 mm de papel no modelo).
fn passa_por(c: &Corte, p: PontoPlanta) -> bool {
    let d = sub(c.2, c.1);
    cruz(d, sub(p, c.1)).abs() <= 1e-6 * norma(d)
}

fn paralelos(a: Vetor, b: Vetor) -> bool {
    cruz(a, b).abs() <= 1e-9
}

fn perpendiculares(a: Vetor, b: Vetor) -> bool {
    produto(a, b).abs() <= 1e-9
}

fn ponto(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

/// Os lances úteis da escada: o mais longo e o ponto do meio dele (é onde o BB cruza o eixo).
fn lance_mais_longo(caminho: &CaminhoDaEscada) -> (Vetor, PontoPlanta) {
    let (a, b) = caminho
        .trechos_uteis()
        .into_iter()
        .max_by(|x, y| norma(sub(x.1, x.0)).total_cmp(&norma(sub(y.1, y.0))))
        .expect("lance");
    (sub(b, a), ponto((a.x + b.x) * 0.5, (a.y + b.y) * 0.5))
}

// ---------------------------------------------------------------------------------------
// Projetos de teste: sala de 8000 x 8000 mm com uma escada (Térreo -> Superior)
// ---------------------------------------------------------------------------------------

/// Quatro paredes da sala, na ordem: 0 sul `(0,0)->(8000,0)`, 1 leste `(8000,0)->(8000,8000)`,
/// 2 norte `(8000,8000)->(0,8000)`, 3 oeste `(0,8000)->(0,0)`. `janelas` é `(parede, posição,
/// largura)`. A escada liga o Térreo ao Superior, que não tem paredes.
fn sala_com_escada(caminho: CaminhoDaEscada, janelas: &[(usize, f64, f64)]) -> Projeto {
    let mut p = Projeto::novo("Sala de corte");
    p.transacao("sala com escada", |tx| {
        let terreo = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let superior = tx.inserir(Nivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2800.0,
            ordem: 1,
            etiquetas: vec![],
        });
        let amb: Id<Ambiente> = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(terreo),
            etiquetas: vec![],
            codigo: 1,
        });
        let trechos = [
            ((0.0, 0.0), (8000.0, 0.0)),
            ((8000.0, 0.0), (8000.0, 8000.0)),
            ((8000.0, 8000.0), (0.0, 8000.0)),
            ((0.0, 8000.0), (0.0, 0.0)),
        ];
        let mut paredes = Vec::new();
        for (a, b) in trechos {
            paredes.push(tx.inserir(Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }));
        }
        for &(indice, posicao, largura) in janelas {
            tx.inserir(Abertura {
                parede: paredes[indice],
                tipo: TipoAbertura::Janela,
                posicao,
                largura,
                altura: 1200.0,
                peitoril: 1000.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
        }
        tx.inserir(Escada {
            nivel_saida: terreo,
            nivel_chegada: superior,
            caminho,
            largura: 1000.0,
            degraus: 16,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("projeto");
    p
}

/// Ponto do centro do vão de uma parede da sala (mesma conta do caderno: início + sentido x (posição +
/// largura / 2)).
fn centro_do_vao(indice: usize, posicao: f64, largura: f64) -> PontoPlanta {
    let trechos: [((f64, f64), (f64, f64)); 4] = [
        ((0.0, 0.0), (8000.0, 0.0)),
        ((8000.0, 0.0), (8000.0, 8000.0)),
        ((8000.0, 8000.0), (0.0, 8000.0)),
        ((0.0, 8000.0), (0.0, 0.0)),
    ];
    let ((ax, ay), (bx, by)) = trechos[indice];
    let (dx, dy) = (bx - ax, by - ay);
    let comp: f64 = dx.hypot(dy);
    let t = posicao + largura * 0.5;
    ponto(ax + dx / comp * t, ay + dy / comp * t)
}

/// Os cortes AA e BB do Térreo (o nível com a escada e as paredes).
fn aa_e_bb_do_terreo(p: &Projeto) -> (Corte, Corte) {
    let cs = cortes(&gerar(p, &OpcoesDoCaderno::default()));
    (
        corte(&cs, "Corte AA - Térreo").clone(),
        corte(&cs, "Corte BB - Térreo").clone(),
    )
}

/// Confere o par de cortes de uma escada: AA é paralelo ao lance mais longo e passa pelo eixo; BB é
/// perpendicular a ele e passa por `alvo_bb` (o centro da janela paralela, ou o meio do lance).
fn confere_par_da_escada(
    rotulo: &str,
    caminho: CaminhoDaEscada,
    janelas: &[(usize, f64, f64)],
    alvo_bb: Option<PontoPlanta>,
) {
    let (lance, meio) = lance_mais_longo(&caminho);
    let p = sala_com_escada(caminho, janelas);
    let (aa, bb) = aa_e_bb_do_terreo(&p);
    let alvo = alvo_bb.unwrap_or(meio);
    assert!(
        paralelos(direcao(&aa), lance) && passa_por(&aa, meio),
        "{rotulo}: AA não segue o lance mais longo pelo eixo: {aa:?} (lance {lance:?})"
    );
    assert!(
        perpendiculares(direcao(&bb), lance),
        "{rotulo}: BB não é perpendicular ao lance: {bb:?} (lance {lance:?})"
    );
    assert!(
        passa_por(&bb, alvo),
        "{rotulo}: BB não passa por {alvo:?}: {bb:?}"
    );
    assert!(
        perpendiculares(direcao(&aa), direcao(&bb)),
        "{rotulo}: AA e BB não estão um em cada direção: {aa:?} {bb:?}"
    );
}

// ---------------------------------------------------------------------------------------
// T1: os dois cortes de cada nível ficam um em cada direção
// ---------------------------------------------------------------------------------------

/// T1 (briefing, item 3): na casa-teste, cada nível tem um corte horizontal e um vertical. A escada
/// é reta em x = 1200, de y = 1500 a 5000, e nenhuma parede paralela a ela tem janela: o BB cruza o
/// meio do lance (y = 3250).
#[test]
fn t1_casa_teste_tem_um_corte_em_cada_direcao_por_nivel() {
    let casa = casa_d7::montar_casa_d7();
    let cs = cortes(&gerar(&casa.projeto, &OpcoesDoCaderno::default()));
    for sufixo in ["Térreo", "Superior"] {
        let aa = corte(&cs, &format!("Corte AA - {sufixo}"));
        let bb = corte(&cs, &format!("Corte BB - {sufixo}"));
        assert_eq!(
            (aa.1.x, aa.2.x),
            (1200.0, 1200.0),
            "{sufixo}: AA segue a escada (x = 1200)"
        );
        assert_eq!(
            (bb.1.y, bb.2.y),
            (3250.0, 3250.0),
            "{sufixo}: BB cruza o meio do lance (y = 3250)"
        );
        assert!(
            perpendiculares(direcao(aa), direcao(bb)),
            "{sufixo}: AA e BB não estão um em cada direção: {aa:?} {bb:?}"
        );
    }
}

/// T1: escada reta, em L e em U, nas duas orientações, sem janela: AA segue o lance mais longo e BB o
/// cruza perpendicular no meio dele.
#[test]
fn t1_escadas_reta_l_e_u_nas_duas_orientacoes_sem_janela() {
    let casos: Vec<(&str, CaminhoDaEscada)> = vec![
        (
            "reta em X",
            CaminhoDaEscada::Reta {
                inicio: ponto(1000.0, 2000.0),
                fim: ponto(5000.0, 2000.0),
            },
        ),
        (
            "reta em Y",
            CaminhoDaEscada::Reta {
                inicio: ponto(2000.0, 1000.0),
                fim: ponto(2000.0, 5000.0),
            },
        ),
        (
            "L com o lance longo em Y",
            CaminhoDaEscada::EmL {
                inicio: ponto(1000.0, 1000.0),
                canto: ponto(4000.0, 1000.0),
                fim: ponto(4000.0, 5000.0),
                patamar: 1000.0,
            },
        ),
        (
            "L com o lance longo em X",
            CaminhoDaEscada::EmL {
                inicio: ponto(1000.0, 3000.0),
                canto: ponto(1000.0, 5000.0),
                fim: ponto(5000.0, 5000.0),
                patamar: 1000.0,
            },
        ),
        (
            "U com o lance longo em Y",
            CaminhoDaEscada::EmU {
                inicio: ponto(1000.0, 1000.0),
                canto1: ponto(1000.0, 5000.0),
                canto2: ponto(4000.0, 5000.0),
                fim: ponto(4000.0, 2000.0),
                patamar: 1000.0,
            },
        ),
        (
            "U com o lance longo em X",
            CaminhoDaEscada::EmU {
                inicio: ponto(1000.0, 1000.0),
                canto1: ponto(5000.0, 1000.0),
                canto2: ponto(5000.0, 4000.0),
                fim: ponto(2000.0, 4000.0),
                patamar: 1000.0,
            },
        ),
    ];
    for (rotulo, caminho) in casos {
        confere_par_da_escada(rotulo, caminho, &[], None);
    }
}

/// T1: janela numa parede paralela à escada (oeste, paralela ao lance em Y): o BB passa pelo centro
/// dela, perpendicular ao lance. O AA segue a escada.
#[test]
fn t1_janela_em_parede_paralela_ao_lance_manda_no_bb() {
    let reta_em_y = CaminhoDaEscada::Reta {
        inicio: ponto(2000.0, 1000.0),
        fim: ponto(2000.0, 5000.0),
    };
    let alvo = centro_do_vao(3, 2000.0, 1000.0);
    assert_eq!(alvo, ponto(0.0, 5500.0));
    confere_par_da_escada(
        "janela oeste, escada em Y",
        reta_em_y,
        &[(3, 2000.0, 1000.0)],
        Some(alvo),
    );

    let reta_em_x = CaminhoDaEscada::Reta {
        inicio: ponto(1000.0, 2000.0),
        fim: ponto(5000.0, 2000.0),
    };
    let alvo_sul = centro_do_vao(0, 2000.0, 1000.0);
    confere_par_da_escada(
        "janela sul, escada em X",
        reta_em_x,
        &[(0, 2000.0, 1000.0)],
        Some(alvo_sul),
    );
}

/// T1: com duas janelas paralelas à escada, vale a maior (a da parede leste, 1200 mm).
#[test]
fn t1_entre_janelas_paralelas_vale_a_maior() {
    let reta_em_y = CaminhoDaEscada::Reta {
        inicio: ponto(2000.0, 1000.0),
        fim: ponto(2000.0, 5000.0),
    };
    let alvo = centro_do_vao(1, 1000.0, 1200.0);
    confere_par_da_escada(
        "janelas leste (1200) e oeste (800)",
        reta_em_y,
        &[(3, 2000.0, 800.0), (1, 1000.0, 1200.0)],
        Some(alvo),
    );
}

/// T1: janela perpendicular à escada (sul, numa parede em X, com a escada em Y) não manda: o BB cruza
/// o meio do lance, como sem janela.
#[test]
fn t1_janela_perpendicular_a_escada_nao_manda_no_bb() {
    let reta_em_y = CaminhoDaEscada::Reta {
        inicio: ponto(2000.0, 1000.0),
        fim: ponto(2000.0, 5000.0),
    };
    confere_par_da_escada(
        "janela sul com escada em Y",
        reta_em_y,
        &[(0, 2000.0, 1000.0)],
        None,
    );
}

// ---------------------------------------------------------------------------------------
// T2: a etiqueta de cômodo quebra em linhas antes de reduzir; "A DEFINIR" nunca some
// ---------------------------------------------------------------------------------------

/// Cor do "A DEFINIR" no desenho (o índice da cor de `vistas::rotulos::COR_A_DEFINIR`, interno).
const COR_A_DEFINIR: i32 = 1;

/// Textos da vista (valor e cor) das entidades de texto.
fn textos_da_vista(doc: &modelo::Documento2D) -> Vec<(String, i32)> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.valor.clone(), e.comuns.cor)),
            _ => None,
        })
        .collect()
}

/// As peças da etiqueta de um cômodo (área, N.A. e piso) saem no papel, ou o aviso da geração cita a
/// área dele (a etiqueta foi reduzida ou ficou sem lugar). Também: o "A DEFINIR" do piso continua no
/// papel, em vermelho.
fn confere_etiquetas_do_nivel(p: &Projeto, nivel: Id<Nivel>, escala: f64, rotulo: &str) {
    let v = gerar_planta(
        p,
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista {
            escala,
            etiquetas: EtiquetasDeComodo::Caderno,
            ..Default::default()
        },
    );
    let textos = textos_da_vista(&v.documento);
    let avisos: Vec<&str> = v.avisos.iter().map(|a| a.mensagem.as_str()).collect();
    for (id, c) in p.comodos().iter().filter(|(_, c)| c.nivel == nivel) {
        let area = format!("{:.2}", c.area_m2()).replace('.', ",") + " m²";
        let piso = p
            .pisos()
            .iter()
            .find(|(_, pi)| pi.comodo == id)
            .map(|(_, pi)| pi.acabamento.trim().to_owned())
            .filter(|s| !s.is_empty());
        let mut pecas = vec![area.clone(), "N.A.".to_owned()];
        match &piso {
            Some(t) => pecas.push(t.clone()),
            None => pecas.push("A DEFINIR".to_owned()),
        }
        let no_papel = pecas
            .iter()
            .all(|pc| textos.iter().any(|(t, _)| t.contains(pc.as_str())));
        let com_aviso = avisos.iter().any(|m| m.contains(area.as_str()));
        assert!(
            no_papel || com_aviso,
            "{rotulo} 1:{escala}: a etiqueta de {} perdeu área, N.A. ou piso sem aviso: {textos:?} {avisos:?}",
            c.nome
        );
        if piso.is_none() {
            assert!(
                textos
                    .iter()
                    .any(|(t, cor)| t.contains("A DEFINIR") && *cor == COR_A_DEFINIR),
                "{rotulo} 1:{escala}: o A DEFINIR do piso de {} sumiu ou não ficou vermelho: {textos:?}",
                c.nome
            );
        }
    }
}

/// T2 (item 5 do briefing): na casa-teste, em 1:50 e em 1:20, nenhuma etiqueta de cômodo perde área,
/// N.A. ou piso sem aviso, e o "A DEFINIR" do piso do Banheiro Superior fica no papel, vermelho.
#[test]
fn t2_casa_teste_etiquetas_nao_somem_sem_aviso() {
    let casa = casa_d7::montar_casa_d7();
    for escala in [50.0, 20.0] {
        confere_etiquetas_do_nivel(&casa.projeto, casa.nivel_terreo, escala, "casa Térreo");
        confere_etiquetas_do_nivel(&casa.projeto, casa.nivel_superior, escala, "casa Superior");
    }
}

/// T2: cômodos pequenos (400 x 400 mm, 1200 x 1200 mm) em várias escalas, sem piso (A DEFINIR): a
/// etiqueta quebra, reduz ou fica sem lugar, mas nunca some sem aviso e o A DEFINIR fica vermelho.
#[test]
fn t2_comodo_pequeno_reduz_com_aviso_e_mantem_a_definir() {
    for lado in [400.0, 1200.0] {
        let mut p = Projeto::novo("Comodos pequenos");
        let nivel = p
            .transacao("cômodo pequeno", |tx| {
                let n = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Banheiro".into(),
                    pe_direito: 2800.0,
                    ordem: 0,
                    nivel: Some(n),
                    etiquetas: vec![],
                    codigo: 1,
                });
                tx.inserir(Comodo {
                    nome: "Lavabo".into(),
                    nivel: n,
                    ambiente: Some(amb),
                    contorno: vec![
                        PontoPlanta::novo(0.0, 0.0),
                        PontoPlanta::novo(lado, 0.0),
                        PontoPlanta::novo(lado, lado),
                        PontoPlanta::novo(0.0, lado),
                    ],
                    pe_direito: None,
                    etiquetas: vec![],
                });
                Ok(n)
            })
            .expect("cômodo")
            .0;
        for escala in [20.0, 50.0, 100.0] {
            confere_etiquetas_do_nivel(&p, nivel, escala, &format!("lavabo {lado} mm"));
        }
    }
}
