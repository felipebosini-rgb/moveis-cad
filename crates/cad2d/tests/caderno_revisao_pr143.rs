//! Caderno, revisão do PR 143 (D7, parte 2): um bloco de testes por achado (R1 a R9) e por pergunta
//! decidida (P4). Cada achado tem teste que falha antes da correção e passa depois. As sondas do
//! revisor (`sonda_pr143.rs`) viraram testes aqui.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, gerar, pendencias, pode_exportar_pdf_final};
use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, gerar_corte};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Chapa, Comodo, ConteudoDaPlanta, EscopoDaVista, Fase, Fitas,
    Forma2D, Forro, Id, LadoDoOlhar, LadoReferencia, Material, Medida, Movel, Nivel, NomeTabela,
    Origem, Papel, Parede, Piso, Ponto, PontoPlanta, Projeto, TipoAbertura, TipoDaVista,
    TipoDePonto, TipoMaterial, Transformacao, Uuid, Veio,
};
use std::collections::HashSet;

fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
    Parede {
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
    }
}

fn janela(par: Id<Parede>, pos: f64, peit: f64) -> Abertura {
    Abertura {
        parede: par,
        tipo: TipoAbertura::Janela,
        posicao: pos,
        largura: 1200.0,
        altura: 1200.0,
        peitoril: peit,
        sentido: None,
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

// ---------------------------------------------------------------------------------------
// R1 (BLOQUEANTE): esquadria sem detalhe não pode bloquear o PDF final.
// ---------------------------------------------------------------------------------------

/// Casa térrea "toda preenchida" (cômodo, piso, forro) com uma janela sem `DetalheDaEsquadria`, que
/// é o caso de toda janela criada no programa ou reconhecida do DWG. Nenhuma tela preenche o
/// detalhe, então a pendência `detalhe` travaria o PDF final para sempre. Decisão P2: a folha fica
/// em branco no quadro, sem pendência, como o material.
#[test]
fn r1_esquadria_sem_detalhe_nao_bloqueia_o_pdf_final() {
    let mut p = Projeto::novo("Térrea");
    p.transacao("casa", |tx| {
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
        let sul = tx.inserir(parede(amb, (0.0, 0.0), (6000.0, 0.0)));
        tx.inserir(parede(amb, (6000.0, 0.0), (6000.0, 4000.0)));
        tx.inserir(parede(amb, (6000.0, 4000.0), (0.0, 4000.0)));
        tx.inserir(parede(amb, (0.0, 4000.0), (0.0, 0.0)));
        tx.inserir(janela(sul, 1000.0, 1000.0));
        let c = tx.inserir(Comodo {
            nome: "Estar".into(),
            nivel: n,
            ambiente: Some(amb),
            contorno: vec![
                PontoPlanta::novo(75.0, 75.0),
                PontoPlanta::novo(5925.0, 75.0),
                PontoPlanta::novo(5925.0, 3925.0),
                PontoPlanta::novo(75.0, 3925.0),
            ],
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        tx.inserir(Piso {
            comodo: c,
            acabamento: "Porcelanato".into(),
            material: None,
            espessura: 10.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Forro {
            comodo: c,
            acabamento: "Gesso liso".into(),
            material: None,
            altura: 2600.0,
            espessura: 20.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("casa");
    let campos: Vec<String> = pendencias(&p).iter().map(|x| x.campo.clone()).collect();
    assert!(
        !campos.iter().any(|c| c == "detalhe"),
        "a esquadria sem detalhe não gera pendência: {campos:?}"
    );
    assert!(
        pode_exportar_pdf_final(&p).is_ok(),
        "o PDF final não pode ficar bloqueado pela esquadria: {campos:?}"
    );
}

/// Controle de R1: a casa-teste completa (com as portas e janelas sem detalhe) tem as pendências de
/// verdade e nenhuma `detalhe`.
#[test]
fn r1_casa_teste_sem_pendencia_de_detalhe() {
    let casa = casa_d7::montar_casa_d7();
    let campos: Vec<String> = pendencias(&casa.projeto)
        .iter()
        .map(|x| x.campo.clone())
        .collect();
    assert!(
        !campos.iter().any(|c| c == "detalhe"),
        "a casa-teste não tem pendência de detalhe: {campos:?}"
    );
    // A geração do caderno continua sem erro.
    let _ = gerar(&casa.projeto, &OpcoesDoCaderno::default());
}

// ---------------------------------------------------------------------------------------
// R2 (BLOQUEANTE): peitoril e verga só das aberturas que o plano de corte atravessa.
// ---------------------------------------------------------------------------------------

/// As cotas do corte que seguem uma abertura: (uuid da abertura, medida).
fn cotas_de_abertura(v: &Vista) -> Vec<(Uuid, f64)> {
    let mut out = Vec::new();
    for e in &v.documento.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            for l in &c.ligacoes {
                if let Some(o) = &l.objeto
                    && o.objeto.tabela == NomeTabela::Aberturas
                {
                    out.push((o.objeto.id, c.medida));
                    break;
                }
            }
        }
    }
    out
}

fn cruz(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// A abertura cruza o segmento do plano `a`-`b`: o eixo da abertura (do início ao fim do vão, no
/// eixo da parede) atravessa o segmento de corte dentro dos dois. Parede e corte são retos.
fn cruza_o_plano(p: &Projeto, ab: &Abertura, a: PontoPlanta, b: PontoPlanta) -> bool {
    let Some(par) = p.obter(ab.parede) else {
        return false;
    };
    let (dx, dy) = (par.fim.x - par.inicio.x, par.fim.y - par.inicio.y);
    let comp = dx.hypot(dy);
    let (ux, uy) = (dx / comp, dy / comp);
    let fim = (ab.posicao + ab.largura).min(comp);
    let q0 = (
        par.inicio.x + ux * ab.posicao,
        par.inicio.y + uy * ab.posicao,
    );
    let q1 = (par.inicio.x + ux * fim, par.inicio.y + uy * fim);
    let e = (q1.0 - q0.0, q1.1 - q0.1);
    let c = (b.x - a.x, b.y - a.y);
    let den = cruz(c, e);
    if den.abs() < 1e-9 {
        return false;
    }
    let w = (q0.0 - a.x, q0.1 - a.y);
    let t = cruz(w, e) / den; // parâmetro sobre o corte
    let r = cruz(w, c) / den; // parâmetro sobre o vão
    (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&r)
}

/// As aberturas do projeto que o plano atravessa, pelo id.
fn cortadas_pelo_plano(p: &Projeto, a: PontoPlanta, b: PontoPlanta) -> HashSet<Uuid> {
    p.aberturas()
        .iter()
        .filter(|(_, ab)| cruza_o_plano(p, ab, a, b))
        .map(|(id, _)| id.uuid())
        .collect()
}

fn corte_do_predio(p: &Projeto, a: PontoPlanta, b: PontoPlanta) -> Vista {
    gerar_corte(
        p,
        Escopo::Predio,
        a,
        b,
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
}

/// S1 (o caso do revisor): o corte do prédio em y = 3000 não atravessa nenhuma das 8 aberturas da
/// casa-teste. Não pode sair cota de peitoril nem de verga ligada a abertura.
#[test]
fn r2_corte_que_nao_atravessa_abertura_nao_cota_peitoril_nem_verga() {
    let casa = casa_d7::montar_casa_d7();
    let p = &casa.projeto;
    let a = PontoPlanta::novo(-1000.0, 3000.0);
    let b = PontoPlanta::novo(9000.0, 3000.0);
    assert!(
        cortadas_pelo_plano(p, a, b).is_empty(),
        "o plano y=3000 não corta abertura"
    );
    let v = corte_do_predio(p, a, b);
    let cotas = cotas_de_abertura(&v);
    assert!(
        cotas.is_empty(),
        "sem abertura cortada, sem cota de abertura: {cotas:?}"
    );
}

/// S2 (controle): o corte do prédio em x = 2400 atravessa a janela norte do Superior (peitoril 1100,
/// altura 1000 numa parede de 2800: verga 700). As medidas saem exatas e ligadas a ela.
#[test]
fn r2_corte_que_atravessa_a_janela_do_superior_cota_1100_e_700() {
    let casa = casa_d7::montar_casa_d7();
    let p = &casa.projeto;
    let (id_jan, _) = p
        .aberturas()
        .iter()
        .find(|(_, a)| a.peitoril == 1100.0)
        .expect("janela do Superior");
    let a = PontoPlanta::novo(2400.0, -1000.0);
    let b = PontoPlanta::novo(2400.0, 7000.0);
    assert!(cortadas_pelo_plano(p, a, b).contains(&id_jan.uuid()));
    let v = corte_do_predio(p, a, b);
    let medidas: Vec<f64> = cotas_de_abertura(&v)
        .into_iter()
        .filter(|(id, _)| *id == id_jan.uuid())
        .map(|(_, m)| m)
        .collect();
    assert!(
        medidas.iter().any(|m| (m - 1100.0).abs() < 0.5),
        "peitoril 1100: {medidas:?}"
    );
    assert!(
        medidas.iter().any(|m| (m - 700.0).abs() < 0.5),
        "verga 700: {medidas:?}"
    );
}

/// Confere as cotas de abertura de cada corte do caderno (todos do prédio): as aberturas com cota de
/// peitoril ou verga são exatamente as que o plano atravessa. Devolve (cortes conferidos, cortes que
/// atravessam ao menos uma abertura).
fn conferir_cortes_do_caderno(p: &Projeto) -> (usize, usize) {
    let plano = gerar(p, &OpcoesDoCaderno::default());
    let mut conferidos = 0;
    let mut com_abertura = 0;
    for v in &plano.vistas {
        if let TipoDaVista::Corte { de, ate, olhar, .. } = v.definicao.tipo {
            let olhar = match olhar {
                LadoDoOlhar::ParaEsquerda => Olhar::ParaEsquerda,
                LadoDoOlhar::ParaDireita => Olhar::ParaDireita,
            };
            let vista = gerar_corte(
                p,
                Escopo::Predio,
                de,
                ate,
                olhar,
                &ParametrosVista::default(),
            );
            let com_cota: HashSet<Uuid> = cotas_de_abertura(&vista)
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            let cortadas = cortadas_pelo_plano(p, de, ate);
            assert_eq!(
                com_cota, cortadas,
                "corte \"{}\": cotas de abertura {com_cota:?} e aberturas cortadas {cortadas:?}",
                v.definicao.nome
            );
            if !cortadas.is_empty() {
                com_abertura += 1;
            }
            conferidos += 1;
        }
    }
    (conferidos, com_abertura)
}

/// Uma sala 6000 x 4000 com uma janela na parede sul (x 1000..2200), sem escada. Sem escada, o corte
/// BB do caderno passa pelo centro da janela: é o caso em que um corte do caderno atravessa abertura.
fn sala_com_janela_no_sul() -> Projeto {
    let mut p = Projeto::novo("Sala");
    p.transacao("sala", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Sala".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        let sul = tx.inserir(parede(amb, (0.0, 0.0), (6000.0, 0.0)));
        tx.inserir(parede(amb, (6000.0, 0.0), (6000.0, 4000.0)));
        tx.inserir(parede(amb, (6000.0, 4000.0), (0.0, 4000.0)));
        tx.inserir(parede(amb, (0.0, 4000.0), (0.0, 0.0)));
        tx.inserir(janela(sul, 1000.0, 1000.0));
        Ok(())
    })
    .expect("sala");
    p
}

/// R2 nos cortes do caderno (AA e BB, todos do prédio): as aberturas com cota de peitoril ou verga
/// são exatamente as que o plano atravessa. S5 (revisão 2 do PR 143): os cortes da casa completa não
/// atravessam abertura nenhuma, então a igualdade ali compara dois conjuntos vazios. O caso positivo
/// é a sala com janela, cujo corte do caderno tem de atravessar a janela e cotá-la.
#[test]
fn r2_cortes_do_caderno_cotam_so_as_aberturas_atravessadas() {
    let casa = casa_d7::montar_casa_d7_completa();
    let (conferidos, _) = conferir_cortes_do_caderno(&casa.projeto);
    assert!(
        conferidos >= 2,
        "o caderno tem cortes do prédio: {conferidos}"
    );

    let sala = sala_com_janela_no_sul();
    let (conferidos_sala, com_abertura) = conferir_cortes_do_caderno(&sala);
    assert!(
        conferidos_sala >= 2,
        "a sala tem cortes do caderno: {conferidos_sala}"
    );
    assert!(
        com_abertura >= 1,
        "nenhum corte do caderno atravessa a janela da sala: {com_abertura} de {conferidos_sala}"
    );
}

// ---------------------------------------------------------------------------------------
// R3 (IMPORTANTE): elevações dos molhados com o contorno do cômodo nas faces das paredes.
// ---------------------------------------------------------------------------------------

/// Uma cozinha 4000 x 3000 com quatro paredes de 150 mm no eixo de (0,0) a (4000,3000).
fn cozinha_com_paredes(
    contorno_do_comodo: impl FnOnce(&Projeto, Id<Ambiente>) -> Vec<PontoPlanta>,
) -> (Projeto, Id<Nivel>, usize) {
    let mut p = Projeto::novo("Cozinha");
    let (amb, n) = p
        .transacao("casa", |tx| {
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
            tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0)));
            tx.inserir(parede(amb, (4000.0, 0.0), (4000.0, 3000.0)));
            tx.inserir(parede(amb, (4000.0, 3000.0), (0.0, 3000.0)));
            tx.inserir(parede(amb, (0.0, 3000.0), (0.0, 0.0)));
            Ok((amb, n))
        })
        .expect("projeto")
        .0;
    let contorno = contorno_do_comodo(&p, amb);
    p.transacao("cômodo molhado", |tx| {
        tx.inserir(Comodo {
            nome: "Cozinha".into(),
            nivel: n,
            ambiente: Some(amb),
            contorno,
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        Ok(())
    })
    .expect("cômodo");
    (p, n, 4)
}

fn elevacoes_do_caderno(p: &Projeto) -> Vec<String> {
    gerar(p, &OpcoesDoCaderno::default())
        .vistas
        .iter()
        .filter(|v| matches!(v.definicao.tipo, TipoDaVista::Elevacao { .. }))
        .map(|v| v.definicao.nome.clone())
        .collect()
}

/// S5 (o caso real do COM-01 e da detecção): o contorno que o próprio programa detecta fica nas
/// faces internas das paredes. Tem de sair uma elevação por parede da cozinha (eram zero).
#[test]
fn r3_molhado_com_contorno_nas_faces_gera_uma_elevacao_por_parede() {
    let (p, _, paredes) = cozinha_com_paredes(|p, amb| {
        let contornos = p.detectar_contornos_de_ambiente(amb);
        assert_eq!(contornos.len(), 1, "um cômodo detectado: {contornos:?}");
        contornos[0].clone()
    });
    let elev = elevacoes_do_caderno(&p);
    assert_eq!(
        elev.len(),
        paredes,
        "uma elevação por parede da cozinha: {elev:?}"
    );
}

/// Controle (o caso do eixo, que já funcionava): contorno sobre o eixo das paredes continua gerando
/// uma elevação por parede.
#[test]
fn r3_molhado_com_contorno_no_eixo_continua_gerando_uma_elevacao_por_parede() {
    let (p, _, paredes) = cozinha_com_paredes(|_, _| {
        vec![
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(4000.0, 0.0),
            PontoPlanta::novo(4000.0, 3000.0),
            PontoPlanta::novo(0.0, 3000.0),
        ]
    });
    let elev = elevacoes_do_caderno(&p);
    assert_eq!(elev.len(), paredes, "uma elevação por parede: {elev:?}");
}

/// Limite: um contorno afastado 300 mm das paredes (bem além da face de 75 mm) não é "contorno da
/// parede" e não gera elevação.
#[test]
fn r3_contorno_afastado_das_paredes_nao_gera_elevacao() {
    let (p, _, _) = cozinha_com_paredes(|_, _| {
        vec![
            PontoPlanta::novo(300.0, 300.0),
            PontoPlanta::novo(3700.0, 300.0),
            PontoPlanta::novo(3700.0, 2700.0),
            PontoPlanta::novo(300.0, 2700.0),
        ]
    });
    let elev = elevacoes_do_caderno(&p);
    assert!(
        elev.is_empty(),
        "contorno afastado não é parede do cômodo: {elev:?}"
    );
}

// ---------------------------------------------------------------------------------------
// R4 (IMPORTANTE): cotas verticais do corte sem sobreposição, e sem a cota "pé-direito" de 0 ao topo
// no corte do prédio (os pés-direitos certos saem à direita, por nível).
// ---------------------------------------------------------------------------------------

/// Cotas verticais de um corte: (x da linha de cota, z0, z1, medida). O corte de um plano vertical
/// tem as cotas verticais em x fixo; as de altura saem em duas pilhas (esquerda e direita).
fn verticais(v: &Vista) -> Vec<(f64, f64, f64, f64)> {
    let mut out = Vec::new();
    for e in &v.documento.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            let (a, b) = (c.ponto13, c.ponto14);
            if (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() > 1e-6 {
                out.push((c.ponto_definicao.x, a.y.min(b.y), a.y.max(b.y), c.medida));
            }
        }
    }
    out
}

/// Quantos pares de cotas verticais na mesma linha (mesmo x) têm faixas que se cruzam.
fn pares_sobrepostos(vs: &[(f64, f64, f64, f64)]) -> Vec<String> {
    let mut achados = Vec::new();
    for i in 0..vs.len() {
        for j in (i + 1)..vs.len() {
            let (p, q) = (vs[i], vs[j]);
            if (p.0 - q.0).abs() < 1e-6 && p.1 < q.2 - 1e-6 && q.1 < p.2 - 1e-6 {
                achados.push(format!("{p:?} e {q:?}"));
            }
        }
    }
    achados
}

/// S9 (o caso do revisor): o corte do prédio da casa completa, em x = 2400. As cotas verticais de
/// cada lado não se sobrepõem.
#[test]
fn r4_cotas_verticais_do_corte_do_predio_nao_se_sobrepoem() {
    let casa = casa_d7::montar_casa_d7_completa();
    let v = corte_do_predio(
        &casa.projeto,
        PontoPlanta::novo(2400.0, -1000.0),
        PontoPlanta::novo(2400.0, 7000.0),
    );
    let vs = verticais(&v);
    let sobrepostos = pares_sobrepostos(&vs);
    assert!(
        sobrepostos.is_empty(),
        "cotas verticais sobrepostas: {sobrepostos:?}"
    );
}

/// R4: o corte por nível do Superior, na mesma linha, também não tem cotas verticais sobrepostas.
#[test]
fn r4_cotas_verticais_do_corte_por_nivel_nao_se_sobrepoem() {
    let casa = casa_d7::montar_casa_d7_completa();
    let v = gerar_corte(
        &casa.projeto,
        Escopo::Nivel(Some(casa.nivel_superior)),
        PontoPlanta::novo(2400.0, -1000.0),
        PontoPlanta::novo(2400.0, 7000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let vs = verticais(&v);
    let sobrepostos = pares_sobrepostos(&vs);
    assert!(
        sobrepostos.is_empty(),
        "cotas verticais sobrepostas: {sobrepostos:?}"
    );
}

/// R4: no corte do prédio, nenhuma cota vertical do lado esquerdo vai de 0 a mais de 3000 mm. A
/// cota "pé-direito" antiga ia de 0 ao alto do prédio (6640 na casa completa) e não é pé-direito; os
/// pés-direitos (3000 e 2800) saem à direita, por nível. As cotas de peitoril de 0 a 1000 continuam.
#[test]
fn r4_corte_do_predio_sem_cota_de_zero_ao_topo_do_lado_esquerdo() {
    let casa = casa_d7::montar_casa_d7_completa();
    let v = corte_do_predio(
        &casa.projeto,
        PontoPlanta::novo(2400.0, -1000.0),
        PontoPlanta::novo(2400.0, 7000.0),
    );
    let lado_esquerdo = verticais(&v)
        .into_iter()
        .filter(|(x, _, _, _)| *x < 0.0)
        .collect::<Vec<_>>();
    let longas: Vec<_> = lado_esquerdo
        .iter()
        .filter(|(_, z0, _, medida)| z0.abs() < 1e-6 && *medida > 3000.0)
        .collect();
    assert!(
        longas.is_empty(),
        "cota de 0 ao topo do lado esquerdo: {longas:?}"
    );
}

// ---------------------------------------------------------------------------------------
// R5 (IMPORTANTE): móveis, demolir e pontos saem por escopo, também sem nível.
// ---------------------------------------------------------------------------------------

/// Insere um móvel simples (base e tampo) no ambiente.
fn inserir_movel(tx: &mut modelo::Tx<'_>, amb: Id<Ambiente>) {
    let mat = tx.inserir(Material {
        nome: "MDF 18".into(),
        codigo: "MDF-18".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_mm(18.0).unwrap(),
            comprimento: Medida::de_mm(2750.0).unwrap(),
            largura: Medida::de_mm(1850.0).unwrap(),
            tem_veio: false,
            refilo: Medida::de_mm(0.0).unwrap(),
        },
        cor: None,
        textura: None,
        aparencia: None,
    });
    let movel = tx.inserir(Movel {
        ambiente: amb,
        nome: "Armário".into(),
        posicao: Transformacao::translacao(500.0, 500.0, 0.0),
        receita: None,
        ajustes: vec![],
        encostado_em: None,
        etiquetas: vec![],
        numero: 0,
        proximo_numero_peca: 1,
        bancada: None,
    });
    for (papel, z) in [(Papel::Base, 0.0), (Papel::Tampo, 882.0)] {
        tx.inserir(Chapa {
            movel,
            nome: None,
            origem: Origem::Manual,
            papel,
            comprimento: Medida::de_mm(1800.0).unwrap(),
            largura: Medida::de_mm(600.0).unwrap(),
            espessura: Medida::de_mm(18.0).unwrap(),
            material: mat,
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens: vec![],
            posicao: Transformacao {
                translacao: [0.0, 0.0, z],
                rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            },
            etiquetas: vec![],
            numero: 0,
        });
    }
}

/// As plantas por nível do caderno: (nome, nível do escopo, se é de layout, demolir ou pontos).
fn plantas_por_nivel(p: &Projeto) -> Vec<(String, Option<Id<Nivel>>)> {
    gerar(p, &OpcoesDoCaderno::default())
        .vistas
        .iter()
        .filter_map(|v| {
            let escopo = match &v.definicao.tipo {
                TipoDaVista::Planta { escopo } => *escopo,
                TipoDaVista::PlantaDoCaderno { escopo, .. } => *escopo,
                _ => return None,
            };
            match escopo {
                EscopoDaVista::Nivel { nivel } => Some((v.definicao.nome.clone(), nivel)),
                _ => None,
            }
        })
        .collect()
}

/// S4a (o caso do móvel de marcenaria): projeto sem nenhum nível, com um móvel. A planta de layout
/// sai com o escopo sem nível, e o móvel aparece no caderno.
#[test]
fn r5_sem_niveis_o_movel_sai_no_layout() {
    let mut p = Projeto::novo("Sem níveis");
    p.transacao("casa", |tx| {
        let amb = tx.inserir(Ambiente {
            nome: "Cozinha".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0)));
        tx.inserir(parede(amb, (4000.0, 0.0), (4000.0, 3000.0)));
        tx.inserir(parede(amb, (4000.0, 3000.0), (0.0, 3000.0)));
        tx.inserir(parede(amb, (0.0, 3000.0), (0.0, 0.0)));
        inserir_movel(tx, amb);
        Ok(())
    })
    .expect("projeto");
    let plantas = plantas_por_nivel(&p);
    assert!(
        plantas
            .iter()
            .any(|(n, nivel)| n == "Layout" && nivel.is_none()),
        "layout sem nível: {plantas:?}"
    );
    let pranchas: Vec<String> = gerar(&p, &OpcoesDoCaderno::default())
        .pranchas
        .iter()
        .map(|x| x.nome.clone())
        .collect();
    assert!(
        pranchas.iter().any(|n| n.starts_with("Layout")),
        "prancha de layout: {pranchas:?}"
    );
}

/// R5: no mesmo projeto sem nível, a demolir e construir e os pontos também saem, com o escopo sem
/// nível (uma parede a demolir e um ponto nela).
#[test]
fn r5_sem_niveis_demolir_e_pontos_saem_no_escopo_sem_nivel() {
    let mut p = Projeto::novo("Sem níveis");
    p.transacao("casa", |tx| {
        let amb = tx.inserir(Ambiente {
            nome: "Cozinha".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0)));
        tx.inserir(parede(amb, (4000.0, 0.0), (4000.0, 3000.0)));
        tx.inserir(parede(amb, (4000.0, 3000.0), (0.0, 3000.0)));
        let a_demolir = tx.inserir(Parede {
            fase: Fase::Demolir,
            ..parede(amb, (0.0, 3000.0), (0.0, 0.0))
        });
        tx.inserir(Ponto {
            tipo: TipoDePonto::TomadaBaixa,
            apoio: ApoioDoPonto::Parede {
                parede: a_demolir,
                posicao: 1000.0,
                lado_referencia: true,
            },
            altura: Some(300.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("projeto");
    let plantas = plantas_por_nivel(&p);
    let sem_nivel = |nome: &str| {
        plantas
            .iter()
            .any(|(n, nivel)| n == nome && nivel.is_none())
    };
    assert!(
        sem_nivel("Demolir e construir"),
        "demolir sem nível: {plantas:?}"
    );
    assert!(
        sem_nivel("Força"),
        "pontos sem nível (tomada baixa, na folha de força): {plantas:?}"
    );
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    assert!(
        plano.vistas.iter().any(|v| matches!(
            v.definicao.tipo,
            TipoDaVista::PlantaDoCaderno {
                conteudo: ConteudoDaPlanta::DemolirEConstruir,
                ..
            }
        )),
        "a planta de demolir e construir existe"
    );
}

/// S4b: casa completa com o ambiente do Térreo sem nível. "Sem nível" conta como o nível mais baixo
/// (decisão do Felipe, S3): os móveis desse ambiente saem no layout do Térreo.
#[test]
fn r5_ambiente_sem_nivel_entra_no_layout_do_nivel_mais_baixo() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let amb_t = casa
        .projeto
        .ambientes()
        .iter()
        .find(|(_, a)| a.nome == "Pavimento Térreo")
        .map(|(id, _)| id)
        .expect("ambiente do Térreo");
    casa.projeto
        .transacao("sem nível", |tx| {
            tx.alterar(amb_t, |a: &mut Ambiente| a.nivel = None)?;
            Ok(())
        })
        .expect("alterar");
    let plantas = plantas_por_nivel(&casa.projeto);
    assert!(
        plantas
            .iter()
            .any(|(n, nivel)| n == "Layout - Térreo" && *nivel == Some(casa.nivel_terreo)),
        "os móveis do Térreo (ambiente sem nível) precisam do layout do Térreo: {plantas:?}"
    );
}

// ---------------------------------------------------------------------------------------
// R6 (MENOR): cotas verticais repetidas. Duas cotas com o mesmo intervalo (z0, z1) e a mesma classe
// na mesma pilha são a mesma medida escrita duas vezes.
// ---------------------------------------------------------------------------------------

/// Cotas verticais do lado esquerdo do corte (a pilha de peitoril, verga, forro e laje) que repetem o
/// mesmo intervalo (z0, z1) em faixas diferentes. A pilha fica em x < 0 nos cortes do prédio.
fn intervalos_repetidos(v: &Vista) -> Vec<(f64, f64, f64, f64)> {
    let vs: Vec<_> = verticais(v).into_iter().filter(|c| c.0 < 0.0).collect();
    let mut repetidos = Vec::new();
    for i in 0..vs.len() {
        for j in (i + 1)..vs.len() {
            let (p, q) = (vs[i], vs[j]);
            if (p.1 - q.1).abs() < 1e-6 && (p.2 - q.2).abs() < 1e-6 {
                repetidos.push(p);
            }
        }
    }
    repetidos
}

/// R6: nos cortes da casa completa (do prédio em x = 2000, 5000, 6000, 7000 e y = 1000, 3000, e os do
/// caderno), nenhum intervalo (z0, z1) sai duas vezes na pilha da esquerda. Dois forros de 2600 no
/// Térreo e dois peitoris de 1000 viravam duas cotas iguais em faixas diferentes.
#[test]
fn r6_cotas_verticais_iguais_saem_uma_vez_so() {
    let casa = casa_d7::montar_casa_d7_completa();
    let p = &casa.projeto;
    let mut cortes = Vec::new();
    for x in [2000.0, 5000.0, 6000.0, 7000.0] {
        cortes.push(corte_do_predio(
            p,
            PontoPlanta::novo(x, -1000.0),
            PontoPlanta::novo(x, 7000.0),
        ));
    }
    for y in [1000.0, 3000.0] {
        cortes.push(corte_do_predio(
            p,
            PontoPlanta::novo(-1000.0, y),
            PontoPlanta::novo(9000.0, y),
        ));
    }
    let plano = gerar(p, &OpcoesDoCaderno::default());
    for v in &plano.vistas {
        if let TipoDaVista::Corte { de, ate, olhar, .. } = v.definicao.tipo {
            let olhar = match olhar {
                LadoDoOlhar::ParaEsquerda => Olhar::ParaEsquerda,
                LadoDoOlhar::ParaDireita => Olhar::ParaDireita,
            };
            cortes.push(gerar_corte(
                p,
                Escopo::Predio,
                de,
                ate,
                olhar,
                &ParametrosVista::default(),
            ));
        }
    }
    for v in &cortes {
        let rep = intervalos_repetidos(v);
        assert!(
            rep.is_empty(),
            "intervalos de cota repetidos na pilha da esquerda (x, z0, z1): {rep:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// R7 (MENOR): o campo `prancha` da pendência diz pranchas que existem no plano.
// ---------------------------------------------------------------------------------------

/// Cada prancha citada numa pendência do plano existe no plano (pelo nome).
fn pranchas_citadas_que_nao_existem(p: &Projeto, opcoes: &OpcoesDoCaderno) -> Vec<String> {
    let plano = gerar(p, opcoes);
    let nomes: Vec<&str> = plano.pranchas.iter().map(|x| x.nome.as_str()).collect();
    let mut faltam = Vec::new();
    for pend in &plano.pendencias {
        for trecho in pend.prancha.split(", ") {
            if !nomes.contains(&trecho) {
                faltam.push(format!("{} -> {trecho:?}", pend.campo));
            }
        }
    }
    faltam
}

/// R7 (o caso do revisor): com `incluir_cobertura = false` não há prancha de cobertura, e a
/// pendência de caimento não pode apontar "Planta de Cobertura".
#[test]
fn r7_pendencia_de_caimento_sem_cobertura_nao_aponta_planta_de_cobertura() {
    let casa = casa_d7::montar_casa_d7_completa();
    let opcoes = OpcoesDoCaderno {
        incluir_cobertura: false,
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar(&casa.projeto, &opcoes);
    let caimento = plano
        .pendencias
        .iter()
        .find(|p| p.campo.ends_with(".caimento"))
        .expect("a casa tem uma água sem caimento");
    assert!(
        !caimento.prancha.contains("Planta de Cobertura"),
        "sem prancha de cobertura: {:?}",
        caimento.prancha
    );
    assert_eq!(caimento.prancha, "Corte AA, Corte BB");
}

/// R7: projeto sem nenhum nível (a planta baixa é "Planta Baixa"): a pendência de parede com valor do
/// perfil aponta essa prancha, e não "Plantas" nem "Planta - sem nível".
#[test]
fn r7_projeto_sem_nivel_aponta_a_planta_baixa_real() {
    let mut p = Projeto::novo("Sem níveis");
    p.transacao("casa", |tx| {
        let et = tx.inserir(modelo::Etiqueta {
            nome: "Valor do perfil".into(),
            cor: [0, 128, 255],
            visivel: true,
        });
        let amb = tx.inserir(Ambiente {
            nome: "Cozinha".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
            codigo: 1,
        });
        let mut w = parede(amb, (0.0, 0.0), (4000.0, 0.0));
        w.etiquetas = vec![et];
        tx.inserir(w);
        tx.inserir(parede(amb, (4000.0, 0.0), (4000.0, 3000.0)));
        Ok(())
    })
    .expect("projeto");
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    let perfil = plano
        .pendencias
        .iter()
        .find(|x| x.campo == "parede")
        .expect("a parede com valor do perfil vira pendência");
    assert_eq!(perfil.prancha, "Planta Baixa", "{perfil:?}");
}

/// R7: em casas com as opções padrão e com cobertura desligada, toda prancha citada numa pendência do
/// plano é uma prancha do plano.
#[test]
fn r7_toda_prancha_citada_existe_no_plano() {
    let casa = casa_d7::montar_casa_d7_completa();
    let padrao = OpcoesDoCaderno::default();
    let sem_cobertura = OpcoesDoCaderno {
        incluir_cobertura: false,
        ..OpcoesDoCaderno::default()
    };
    let sem_quadros = OpcoesDoCaderno {
        incluir_quadros: false,
        ..OpcoesDoCaderno::default()
    };
    for opcoes in [&padrao, &sem_cobertura, &sem_quadros] {
        let faltam = pranchas_citadas_que_nao_existem(&casa.projeto, opcoes);
        assert!(
            faltam.is_empty(),
            "pranchas citadas que o plano não tem: {faltam:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// P4 (decisão do Felipe): a planta de piso do caderno sai sem móveis, como a planta baixa.
// ---------------------------------------------------------------------------------------

/// Cotas de uma vista do caderno aplicado, pelo nome.
fn cotas_da_vista_do_caderno(p: &Projeto, id: Id<modelo::DefinicaoDeVista>) -> usize {
    cad2d::prancha::gerar_documentos_da_vista(p, id, cad2d::vistas::LimitesDaVista::default())
        .gerada
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .count()
}

/// P4: a "Planta de piso - Térreo" é uma planta do caderno sem móveis, e tem as mesmas cotas da
/// "Planta - Térreo" (mesmas paredes e aberturas; os móveis trazem cotas próprias e não entram).
#[test]
fn p4_planta_de_piso_do_caderno_sai_sem_moveis() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = cad2d::caderno::aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let mut achadas: Vec<(String, Id<modelo::DefinicaoDeVista>)> = Vec::new();
    for id in &res.vistas_criadas {
        let def = casa.projeto.obter(*id).expect("vista criada");
        if def.nome == "Planta de piso - Térreo" || def.nome == "Planta - Térreo" {
            achadas.push((def.nome.clone(), *id));
        }
    }
    assert_eq!(
        achadas.len(),
        2,
        "as duas plantas do Térreo existem: {achadas:?}"
    );
    let piso = achadas
        .iter()
        .find(|(n, _)| n.starts_with("Planta de piso"))
        .unwrap()
        .1;
    let baixa = achadas
        .iter()
        .find(|(n, _)| !n.starts_with("Planta de piso"))
        .unwrap()
        .1;
    let tipo_piso = casa.projeto.obter(piso).unwrap().tipo;
    assert!(
        matches!(
            tipo_piso,
            TipoDaVista::PlantaDoCaderno {
                conteudo: ConteudoDaPlanta::SemMoveis,
                ..
            }
        ),
        "a planta de piso é do caderno, sem móveis: {tipo_piso:?}"
    );
    let cotas_piso = cotas_da_vista_do_caderno(&casa.projeto, piso);
    let cotas_baixa = cotas_da_vista_do_caderno(&casa.projeto, baixa);
    assert_eq!(
        cotas_piso, cotas_baixa,
        "a planta de piso tem as cotas da planta baixa, sem as dos móveis"
    );
}
