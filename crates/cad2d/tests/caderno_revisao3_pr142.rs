//! Caderno, 3ª revisão do PR 142 (conferência final do D7): um bloco de testes por item (T1 a T10)
//! e o da intermitência do S8. Cada item tem teste que falha antes da correção e passa depois.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, PlanoDoCaderno, aplicar, gerar};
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
/// Um trecho de parede `(início, fim)`.
type Trecho = ((f64, f64), (f64, f64));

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
        corte(&cs, "Corte AA").clone(),
        corte(&cs, "Corte BB").clone(),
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
    {
        let aa = corte(&cs, "Corte AA");
        let bb = corte(&cs, "Corte BB");
        assert_eq!(
            (aa.1.x, aa.2.x),
            (1200.0, 1200.0),
            "prédio: AA segue a escada (x = 1200)"
        );
        assert_eq!(
            (bb.1.y, bb.2.y),
            (3250.0, 3250.0),
            "prédio: BB cruza o meio do lance (y = 3250)"
        );
        assert!(
            perpendiculares(direcao(aa), direcao(bb)),
            "prédio: AA e BB não estão um em cada direção: {aa:?} {bb:?}"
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
                    medidas_travadas: Vec::new(),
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

// ---------------------------------------------------------------------------------------
// T3: a folha sai só do conjunto comum; a situação ganha a sua escala e, se preciso, a sua folha
// ---------------------------------------------------------------------------------------

/// Põe na casa um terreno retangular `x0..x1` por `y0..y1` (mm), na camada de referência do terreno.
fn com_terreno(casa: &mut casa_d7::CasaD7, x0: f64, y0: f64, x1: f64, y1: f64) {
    use cad2d::vistas::CAMADA_REF_TERRENO;
    use modelo::{
        COR_POR_CAMADA, Camada, Desenho2D, Documento2D, DonoDesenho, ESPESSURA_POR_CAMADA,
        Entidade2D, Polilinha, Propriedades,
    };
    casa.projeto
        .transacao("terreno", |tx| {
            let mut doc = Documento2D::novo();
            doc.unidade = 4;
            doc.camadas.push(Camada::nova(CAMADA_REF_TERRENO));
            let mut pl = Polilinha {
                fechada: true,
                ..Polilinha::default()
            };
            pl.acrescentar(x0, y0, 0.0);
            pl.acrescentar(x1, y0, 0.0);
            pl.acrescentar(x1, y1, 0.0);
            pl.acrescentar(x0, y1, 0.0);
            doc.modelo.push(Entidade2D {
                id: modelo::Id::novo(),
                comuns: Propriedades {
                    camada: CAMADA_REF_TERRENO.into(),
                    cor: COR_POR_CAMADA,
                    espessura: ESPESSURA_POR_CAMADA,
                    ..Propriedades::default()
                },
                forma: modelo::Forma2D::Polilinha(pl),
            });
            tx.inserir(Desenho2D {
                nome: "Terreno".into(),
                dono: DonoDesenho::Projeto,
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            });
            Ok(())
        })
        .expect("terreno");
}

/// Cada prancha do plano com a vista que ela mostra (vazio para os quadros) e a folha.
fn folhas_do_plano(plano: &PlanoDoCaderno) -> Vec<(String, String, modelo::FormatoDaPrancha)> {
    plano
        .pranchas
        .iter()
        .map(|pp| {
            let vista = pp
                .vistas_indices
                .first()
                .map(|&i| plano.vistas[i].definicao.nome.clone())
                .unwrap_or_default();
            (pp.nome.clone(), vista, pp.formato)
        })
        .collect()
}

fn a2() -> modelo::FormatoDaPrancha {
    modelo::FormatoDaPrancha::Normalizado {
        serie: modelo::SerieDePapel::A2,
        orientacao: modelo::Orientacao::Paisagem,
    }
}

/// T3 (decisão do coordenador, "escala primeiro"): num lote de 12 x 30 m e num de 40 x 60 m, todas
/// as plantas, cortes, fachadas, cobertura e forro ficam em A2 (R1: o carimbo de arquitetura tem 90 mm,
/// então a A3 não comporta 1:50 acima dele com a folga da escala automática), como sem a situação. A situação
/// leva a maior escala da faixa (1:100 a 1:500) que cabe em A3: 1:200 no lote menor e 1:500 no maior.
#[test]
fn t3_situacao_de_terreno_grande_nao_sobe_a_folha_das_plantas() {
    for (x0, y0, x1, y1, escala_situacao) in [
        (-2000.0, -12000.0, 10000.0, 18000.0, 200),
        (-16000.0, -27000.0, 24000.0, 33000.0, 500),
    ] {
        let mut casa = casa_d7::montar_casa_d7();
        com_terreno(&mut casa, x0, y0, x1, y1);
        let com = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        let sem = gerar(
            &casa.projeto,
            &OpcoesDoCaderno {
                incluir_situacao: false,
                ..OpcoesDoCaderno::default()
            },
        );
        let lote = format!("lote {}x{} m", (x1 - x0) / 1000.0, (y1 - y0) / 1000.0);
        for (nome, vista, formato) in folhas_do_plano(&com) {
            if vista.is_empty() || vista == "Planta de Situação" {
                continue;
            }
            assert_eq!(
                formato,
                a2(),
                "{lote}: {nome} sai em A2, como sem a situação"
            );
        }
        let sem_situacao: Vec<_> = folhas_do_plano(&sem)
            .into_iter()
            .map(|(_, _, f)| f)
            .collect();
        assert!(
            sem_situacao.iter().all(|f| *f == a2()),
            "{lote}: sem a situação, tudo em A2"
        );
        let situacao = com
            .vistas
            .iter()
            .find(|v| v.definicao.nome == "Planta de Situação")
            .expect("situação");
        assert_eq!(
            situacao.definicao.escala.denominador(),
            escala_situacao,
            "{lote}: a situação leva a maior escala da faixa que cabe na folha dela"
        );
    }
}

/// T3: situação de um terreno de 200 x 200 m: nem 1:500 cabe em A3, e ela vai para a menor folha que
/// comporta (A1), com aviso. As plantas continuam em A3.
#[test]
fn t3_situacao_que_nao_cabe_na_folha_comum_vai_para_a_menor_que_comporta() {
    let mut casa = casa_d7::montar_casa_d7();
    com_terreno(&mut casa, -50000.0, -50000.0, 150000.0, 150000.0);
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let mut a1_ou_maior = 0;
    for (nome, vista, formato) in folhas_do_plano(&plano) {
        if vista == "Planta de Situação" {
            assert_eq!(
                formato,
                modelo::FormatoDaPrancha::Normalizado {
                    serie: modelo::SerieDePapel::A1,
                    orientacao: modelo::Orientacao::Paisagem,
                },
                "a situação vai para A1, a menor folha que comporta"
            );
            a1_ou_maior += 1;
        } else if !vista.is_empty() {
            assert_eq!(formato, a2(), "{nome} sai em A2 (R1: carimbo de 90 mm)");
        }
    }
    assert_eq!(a1_ou_maior, 1);
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("Planta de Situação") && a.contains("A1")),
        "aviso da situação em outra folha: {:?}",
        plano.avisos
    );
}

// ---------------------------------------------------------------------------------------
// T4: contagem de cruzamentos do raio independente do sentido das paredes
// ---------------------------------------------------------------------------------------

/// Um nível com um ambiente cujas paredes são os trechos dados (espessura 150). `janelas` é
/// `(indice da parede, posição, largura)`, todas com altura 1200 e peitoril 1000.
fn casa_de_trechos(
    trechos: &[Trecho],
    janelas: &[(usize, f64, f64)],
) -> (Projeto, modelo::Id<Nivel>) {
    let mut p = Projeto::novo("Planta de trechos");
    let (n, _) = p
        .transacao("trechos", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Casa".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![],
                codigo: 1,
            });
            let mut ids = Vec::new();
            for (a, b) in trechos {
                ids.push(tx.inserir(Parede {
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
                    parede: ids[indice],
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
            Ok(n)
        })
        .expect("casa de trechos");
    (p, n)
}

/// Cotas da planta do nível, como `(x1, y1, x2, y2, posição da linha de cota)`.
fn cotas_da_planta_do_nivel(p: &Projeto, n: modelo::Id<Nivel>) -> Vec<(f64, f64, f64, f64, f64)> {
    let v = gerar_planta(
        p,
        Escopo::Nivel(Some(n)),
        &ParametrosVista {
            escala: 50.0,
            ..Default::default()
        },
    );
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some((
                c.ponto13.x,
                c.ponto13.y,
                c.ponto14.x,
                c.ponto14.y,
                if (c.ponto13.y - c.ponto14.y).abs() < 1e-6 {
                    c.ponto_definicao.y
                } else {
                    c.ponto_definicao.x
                },
            )),
            _ => None,
        })
        .collect()
}

/// O L da sc3: a parede sul da reentrância parte do meio (x=12500), então a junção fica sobre o
/// raio que sai da face y=5000. Os trechos vêm no sentido dado (`invertido` troca início e fim).
fn l_com_juncao_no_raio(invertido: bool) -> Vec<Trecho> {
    let trechos = [
        ((0.0, 0.0), (12500.0, 0.0)),
        ((20000.0, 0.0), (12500.0, 0.0)),
        ((20000.0, 0.0), (20000.0, 5000.0)),
        ((20000.0, 5000.0), (5000.0, 5000.0)),
        ((5000.0, 5000.0), (5000.0, 20000.0)),
        ((5000.0, 20000.0), (0.0, 20000.0)),
        ((0.0, 20000.0), (0.0, 0.0)),
    ];
    trechos
        .iter()
        .map(|&(a, b)| if invertido { (b, a) } else { (a, b) })
        .collect()
}

/// T4: a cota da face y=5000 da reentrância sai para fora da casa, nos dois sentidos das paredes.
/// Antes, a contagem de cruzamentos dependia do sentido de cada parede e a junção sobre o raio
/// tirava a face para dentro (sc3 da 3ª revisão).
#[test]
fn t4_cota_da_reentrancia_sai_por_fora_qualquer_que_seja_o_sentido_das_paredes() {
    for invertido in [false, true] {
        let (p, n) = casa_de_trechos(&l_com_juncao_no_raio(invertido), &[(0, 1000.0, 1200.0)]);
        let cotas = cotas_da_planta_do_nivel(&p, n);
        let da_reentrancia: Vec<_> = cotas
            .iter()
            .filter(|c| {
                (c.1 - c.3).abs() < 1e-6 && c.0.min(c.2) >= 4900.0 && (c.1 - 5000.0).abs() < 200.0
            })
            .collect();
        assert!(
            !da_reentrancia.is_empty(),
            "invertido={invertido}: nenhuma cota na face y=5000"
        );
        assert!(
            da_reentrancia.iter().all(|c| c.4 > 5075.0),
            "invertido={invertido}: cota da face y=5000 saiu para dentro da casa: {da_reentrancia:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// T5: caderno.json com faixa ou lista inválida não descarta o arquivo inteiro
// ---------------------------------------------------------------------------------------

/// Grava `conteudo` num caderno.json de uma pasta temporária própria e o carrega.
fn carregar_de_texto(nome: &str, conteudo: &str) -> cad2d::caderno::OpcoesDoCaderno {
    let dir = std::env::temp_dir().join(format!("caderno_t5_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta");
    let caminho = dir.join("caderno.json");
    std::fs::write(&caminho, conteudo).expect("escrever");
    let lido = cad2d::caderno::carregar_opcoes(&caminho).expect("o arquivo lê, com avisos");
    let _ = std::fs::remove_dir_all(&dir);
    lido
}

/// T5: uma faixa com teto acima do piso volta ao padrão dela, com aviso; as outras faixas, a escala
/// da planta e os demais campos ficam.
#[test]
fn t5_faixa_invertida_volta_ao_padrao_com_aviso_e_o_resto_fica() {
    let lido = carregar_de_texto(
        "invertida",
        r#"{"vistas": {"planta": {"escala": 75}}, "modo_rascunho": true,
            "faixas_de_escala": {"planta": {"teto": 200, "piso": 100}, "situacao": {"teto": 100, "piso": 400}}}"#,
    );
    let padrao = cad2d::caderno::FaixasDeEscala::default();
    assert_eq!(
        lido.faixas_de_escala.planta, padrao.planta,
        "a faixa invertida volta ao padrão"
    );
    assert_eq!(
        lido.faixas_de_escala.situacao.piso, 400,
        "a faixa válida fica"
    );
    assert_eq!(
        lido.vistas.planta.escala,
        cad2d::caderno::EscalaPedida::Fixa(75),
        "os demais campos ficam"
    );
    assert!(lido.modo_rascunho);
    assert!(
        lido.avisos_de_carga.iter().any(|a| a.contains("planta")),
        "o aviso diz qual faixa: {:?}",
        lido.avisos_de_carga
    );
}

/// T5: uma faixa incompleta (sem o teto) usa o teto padrão, com aviso, e o piso lido fica.
#[test]
fn t5_faixa_incompleta_usa_o_padrao_do_campo_que_falta() {
    let lido = carregar_de_texto(
        "incompleta",
        r#"{"automatico": true, "faixas_de_escala": {"corte": {"piso": 200}}}"#,
    );
    assert_eq!(lido.faixas_de_escala.corte.piso, 200, "o piso lido fica");
    assert_eq!(
        lido.faixas_de_escala.corte.teto, 50,
        "o teto que falta vem do padrão"
    );
    assert!(
        lido.avisos_de_carga
            .iter()
            .any(|a| a.contains("teto") && a.contains("corte")),
        "{:?}",
        lido.avisos_de_carga
    );
}

/// T5: uma lista do escritório sem escala dentro de uma faixa volta à lista padrão, com aviso.
#[test]
fn t5_lista_sem_escala_dentro_da_faixa_volta_a_padrao() {
    let lido = carregar_de_texto(
        "lista",
        r#"{"vistas": {"planta": {"escala": 75}}, "escalas_do_escritorio": [20, 25]}"#,
    );
    assert_eq!(
        lido.escalas_do_escritorio,
        cad2d::caderno::ESCALAS_DO_ESCRITORIO_PADRAO.to_vec(),
        "a lista sem escala na faixa da situação volta ao padrão"
    );
    assert_eq!(
        lido.vistas.planta.escala,
        cad2d::caderno::EscalaPedida::Fixa(75),
        "o resto fica"
    );
    assert!(
        lido.avisos_de_carga
            .iter()
            .any(|a| a.contains("lista de escalas")),
        "{:?}",
        lido.avisos_de_carga
    );
}

/// T5: um campo com tipo errado volta ao padrão com aviso; o arquivo inteiro continua valendo.
#[test]
fn t5_campo_de_tipo_errado_volta_ao_padrao_e_os_demais_ficam() {
    let lido = carregar_de_texto(
        "tipo",
        r#"{"vistas": {"planta": {"escala": "cinquenta"}, "corte": {"escala": 75}}, "modo_rascunho": true}"#,
    );
    assert_eq!(
        lido.vistas.planta,
        cad2d::caderno::ConfigDaVista::default(),
        "a escala que não lê volta a automática"
    );
    assert!(lido.modo_rascunho, "o campo válido fica");
    assert_eq!(
        lido.vistas.corte.escala,
        cad2d::caderno::EscalaPedida::Fixa(75),
        "o campo válido fica"
    );
    assert!(lido.avisos_de_carga.iter().any(|a| a.contains("planta")));
}

// ---------------------------------------------------------------------------------------
// T6: a pendência "vista não cabe" de prancha editada é refeita com o conteúdo atual
// ---------------------------------------------------------------------------------------

/// As pendências de "vista não cabe" do projeto.
fn pendencias_de_nao_cabe(p: &Projeto) -> Vec<cad2d::caderno::Pendencia> {
    cad2d::caderno::pendencias(p)
        .into_iter()
        .filter(|x| x.tipo == cad2d::caderno::TipoDePendencia::VistaNaoCabe)
        .collect()
}

/// T6: uma prancha do caderno editada pela pessoa que tinha vista que não cabe: a pendência sai
/// quando a vista passa a caber no conteúdo atual. Aqui, a pessoa encurta a linha do corte AA de
/// 600 m para 6 m (a linha do corte fica guardada na vista, então encurtar a parede não basta). Antes,
/// a marca da geração prendia a pendência para sempre, mesmo com a vista cabendo.
#[test]
fn t6_prancha_editada_recalcula_a_vista_que_nao_cabe() {
    let (mut p, _) = casa_de_trechos(&[((0.0, 0.0), (600_000.0, 0.0))], &[]);
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar");
    let antes = pendencias_de_nao_cabe(&p);
    assert!(!antes.is_empty(), "com a parede de 600 m a vista não cabe");

    let prancha = p
        .pranchas()
        .iter()
        .find(|(_, x)| {
            x.carimbo
                .campos
                .get(cad2d::caderno::CAMPO_NAO_CABE)
                .map(String::as_str)
                == Some("Corte AA")
        })
        .map(|(id, _)| id)
        .expect("a prancha do Corte AA está marcada");
    p.transacao("editar a prancha", |tx| {
        cad2d::caderno::marcar_editada_na_transacao(tx, prancha)
    })
    .expect("editar");
    assert_eq!(
        pendencias_de_nao_cabe(&p).len(),
        antes.len(),
        "editada, mas a vista ainda não cabe: a pendência continua"
    );

    let corte_aa = p
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == "Corte AA")
        .map(|(id, _)| id)
        .expect("vista Corte AA");
    p.transacao("encurtar a linha do corte AA", |tx| {
        tx.alterar(corte_aa, |d| {
            if let TipoDaVista::Corte { ate, .. } = &mut d.tipo {
                ate.x = 6500.0;
            }
        })
    })
    .expect("alterar o corte");

    let da_editada: Vec<_> = pendencias_de_nao_cabe(&p)
        .into_iter()
        .filter(|x| x.objeto.map(|o| o.id) == Some(prancha.uuid()))
        .collect();
    assert!(
        da_editada.is_empty(),
        "a vista da prancha editada passou a caber e a pendência ainda aparece: {da_editada:?}"
    );
    assert_eq!(
        pendencias_de_nao_cabe(&p).len(),
        antes.len() - 1,
        "só a pendência da prancha editada sai; as geradas seguem marcadas até a próxima geração"
    );
}

// ---------------------------------------------------------------------------------------
// T7: o corte olha para o lado onde está a maior parte do nível
// ---------------------------------------------------------------------------------------

/// Para cada corte do plano, `(nome, olhar, lado da maior parte)`: a maior parte é medida na conta da
/// própria teste, pelo produto vetorial (a parede à esquerda da linha `de`→`ate` conta `+`).
fn olhar_e_lado_da_maior_parte(
    p: &Projeto,
    plano: &PlanoDoCaderno,
) -> Vec<(String, modelo::LadoDoOlhar, modelo::LadoDoOlhar)> {
    let mut saida = Vec::new();
    for v in &plano.vistas {
        let TipoDaVista::Corte { de, ate, olhar, .. } = v.definicao.tipo else {
            continue;
        };
        let dir = (ate.x - de.x, ate.y - de.y);
        let mut saldo = 0.0;
        for (_, w) in p.paredes().iter() {
            let meio = ((w.inicio.x + w.fim.x) / 2.0, (w.inicio.y + w.fim.y) / 2.0);
            let lado = dir.0 * (meio.1 - de.y) - dir.1 * (meio.0 - de.x);
            let (ex, ey) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
            let tamanho = (ex * ex + ey * ey).sqrt();
            if lado > 0.0 {
                saldo += tamanho;
            } else if lado < 0.0 {
                saldo -= tamanho;
            }
        }
        let maior = if saldo >= 0.0 {
            modelo::LadoDoOlhar::ParaEsquerda
        } else {
            modelo::LadoDoOlhar::ParaDireita
        };
        saida.push((v.definicao.nome.clone(), olhar, maior));
    }
    saida
}

/// T7: nos cortes da planta em L (um nível, um ambiente), o observador olha para o lado onde está a
/// maior parte das paredes. Antes, o olhar era sempre para a esquerda da linha.
#[test]
fn t7_corte_olha_para_o_lado_da_maior_parte_do_nivel() {
    let (p, _) = casa_de_trechos(&l_com_juncao_no_raio(false), &[(0, 1000.0, 1200.0)]);
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let conferidos = olhar_e_lado_da_maior_parte(&p, &plano);
    println!("cortes (nome, olhar, maior parte): {conferidos:?}");
    assert!(!conferidos.is_empty(), "a planta em L tem cortes");
    for (nome, olhar, maior) in &conferidos {
        assert_eq!(
            olhar, maior,
            "{nome}: o corte olha para o lado errado do nível"
        );
    }
    assert!(
        conferidos
            .iter()
            .any(|(_, olhar, _)| *olhar == modelo::LadoDoOlhar::ParaDireita),
        "a planta em L tem pelo menos um corte que olha para a direita da linha: {conferidos:?}"
    );
}

// ---------------------------------------------------------------------------------------
// T8: o AA da casa-teste não cai sobre o batente de porta ou de janela
// ---------------------------------------------------------------------------------------

/// Batentes (x) das aberturas que o corte AA atravessa: as aberturas em parede que não é vertical
/// (o AA é vertical, em x = 1200, pelo lance da escada). Devolve `(x do batente, abertura)`.
fn batentes_sobre_o_aa(p: &Projeto, x_aa: f64) -> Vec<(f64, f64)> {
    let mut sobre = Vec::new();
    for (_, ab) in p.aberturas().iter() {
        let Some(par) = p.paredes().obter(ab.parede) else {
            continue;
        };
        let (ex, ey) = (par.fim.x - par.inicio.x, par.fim.y - par.inicio.y);
        let comp = (ex * ex + ey * ey).sqrt();
        if ex.abs() / comp < 1e-9 {
            continue;
        }
        for t in [ab.posicao, ab.posicao + ab.largura] {
            let x = par.inicio.x + ex / comp * t;
            if (x - x_aa).abs() < 20.0 {
                sobre.push((x, t));
            }
        }
    }
    sobre
}

/// T8: a porta do Térreo e a janela do Superior no sul estavam em x = 1200, o mesmo x do AA. O
/// corte passava pelo batente em vez de pelo vão. Com 1300 mm, nenhum batente cai a menos de 20 mm
/// do AA (o do Térreo e o do Superior).
#[test]
fn t8_casa_teste_aa_nao_cai_sobre_batente() {
    let casa = casa_d7::montar_casa_d7();
    let p = &casa.projeto;
    let cs = cortes(&gerar(p, &OpcoesDoCaderno::default()));
    let aas: Vec<f64> = cs
        .iter()
        .filter(|c| c.0.starts_with("Corte AA"))
        .map(|c| c.1.x)
        .collect();
    assert!(!aas.is_empty(), "a casa-teste tem AA");
    for x_aa in aas {
        let sobre = batentes_sobre_o_aa(p, x_aa);
        assert!(
            sobre.is_empty(),
            "batente(s) a menos de 20 mm do AA (x = {x_aa}): {sobre:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// T10: modo manual com vista que não cabe na folha
// ---------------------------------------------------------------------------------------

/// T10 (sh3): no modo manual (A3, 1:50), uma parede de 600 m não cabe nem a 1:500. A vista vira
/// `NAO_CABE` (pendência), e o PDF final fica recusado. Antes, a vista saía cortada e o PDF liberava.
#[test]
fn t10_manual_vista_que_nao_cabe_nem_a_1_500_recusa_o_pdf_final() {
    let (mut p, _) = casa_de_trechos(&[((0.0, 0.0), (600_000.0, 0.0))], &[]);
    let op = OpcoesDoCaderno {
        vistas: cad2d::caderno::ConfiguracaoDasVistas::todas_fixas(
            modelo::FormatoDaPrancha::A3_PAISAGEM,
            50,
            50,
            50,
            100,
            200,
        ),
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&p, &op);
    aplicar(&mut p, &plano).expect("aplicar");
    let marcadas = p
        .pranchas()
        .iter()
        .filter(|(_, x)| {
            x.carimbo
                .campos
                .contains_key(cad2d::caderno::CAMPO_NAO_CABE)
        })
        .count();
    assert!(
        marcadas > 0,
        "alguma vista do manual não cabe e fica marcada"
    );
    assert!(
        cad2d::caderno::pode_exportar_pdf_final(&p).is_err(),
        "modo manual: vista cortada e PDF final liberado: {:?}",
        cad2d::caderno::pendencias(&p)
    );
}

/// T10 (PR 9b, item 1): com a escala fixa, uma vista que não cabe na folha NÃO troca de escala. Fica em
/// 1:50 e vira `NAO_CABE` (pendência), com aviso. Antes, trocava para 1:75 com aviso.
#[test]
fn t10_escala_fixa_que_nao_cabe_fica_na_escala_e_vira_pendencia() {
    // 20 m de parede: 400 mm em 1:50, mais que a janela útil da A3 (365 mm).
    let (p, _) = casa_de_trechos(&[((0.0, 0.0), (20_000.0, 0.0))], &[]);
    let op = OpcoesDoCaderno {
        vistas: cad2d::caderno::ConfiguracaoDasVistas::todas_fixas(
            modelo::FormatoDaPrancha::A3_PAISAGEM,
            50,
            50,
            50,
            100,
            200,
        ),
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&p, &op);
    let planta = plano
        .vistas
        .iter()
        .find(|v| v.definicao.nome.starts_with("Planta - "))
        .expect("planta");
    assert_eq!(
        planta.definicao.escala.denominador(),
        50,
        "a escala fixa não muda"
    );
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("Planta - Térreo") && a.contains("não cabe")),
        "o aviso diz que a vista não cabe: {:?}",
        plano.avisos
    );
    assert!(
        plano.pranchas.iter().any(|pr| pr
            .carimbo
            .campos
            .contains_key(cad2d::caderno::CAMPO_NAO_CABE)),
        "a prancha leva NAO_CABE"
    );
}

// ---------------------------------------------------------------------------------------
// S8 (intermitência): a etiqueta do ambiente não depende da ordem dos Ids
// ---------------------------------------------------------------------------------------

/// Um retângulo de cômodo, em mm.
fn retangulo_do_comodo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, y0),
        PontoPlanta::novo(x1, y0),
        PontoPlanta::novo(x1, y1),
        PontoPlanta::novo(x0, y1),
    ]
}

/// Um ambiente com dois cômodos, uma sala de 12 m² e um banheiro de 1 m², inseridos na ordem dada.
/// Os Ids são novos a cada projeto, então a ordem da tabela não é a mesma de uma execução para outra.
fn ambiente_com_sala_e_banheiro(sala_primeiro: bool) -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("S8");
    let (n, _) = p
        .transacao("ambiente com dois cômodos", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Casa".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![],
                codigo: 1,
            });
            tx.inserir(Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(6000.0, 0.0),
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let sala = Comodo {
                nome: "Sala".into(),
                nivel: n,
                ambiente: Some(amb),
                contorno: retangulo_do_comodo(0.0, 0.0, 4000.0, 3000.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            };
            let banheiro = Comodo {
                nome: "Banheiro".into(),
                nivel: n,
                ambiente: Some(amb),
                contorno: retangulo_do_comodo(4500.0, 0.0, 5500.0, 1000.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            };
            if sala_primeiro {
                tx.inserir(sala);
                tx.inserir(banheiro);
            } else {
                tx.inserir(banheiro);
                tx.inserir(sala);
            }
            Ok(n)
        })
        .expect("projeto");
    (p, n)
}

/// S8: a etiqueta do ambiente (nome e área) vem do cômodo de maior área, em todas as execuções. Antes,
/// vinha do primeiro cômodo da tabela, e a tabela segue os Ids, que mudam a cada projeto.
#[test]
fn s8_etiqueta_do_ambiente_nao_depende_da_ordem_dos_ids() {
    let mut vistos: Vec<Vec<(String, i64, i64)>> = Vec::new();
    for rodada in 0..8 {
        let (p, n) = ambiente_com_sala_e_banheiro(rodada % 2 == 0);
        let vista = gerar_planta(&p, Escopo::Nivel(Some(n)), &ParametrosVista::default());
        let mut textos: Vec<(String, i64, i64)> = vista
            .documento
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Texto(t) if t.valor == "Sala" || t.valor.contains("m²") => Some((
                    t.valor.clone(),
                    (t.posicao.x * 10.0).round() as i64,
                    (t.posicao.y * 10.0).round() as i64,
                )),
                _ => None,
            })
            .collect();
        textos.sort();
        assert!(
            textos.iter().any(|(v, _, _)| v.contains("12")),
            "a área da etiqueta é a da sala (12 m²): {textos:?}"
        );
        vistos.push(textos);
    }
    assert!(
        vistos.windows(2).all(|w| w[0] == w[1]),
        "a etiqueta do ambiente muda de uma execução para outra: {vistos:?}"
    );
}
