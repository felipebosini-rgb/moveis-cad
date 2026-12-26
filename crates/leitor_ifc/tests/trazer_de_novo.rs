//! Trazer de novo um arquivo que o projeto já tem: a troca no lugar entre malha de referência e nativo (nos dois
//! sentidos), a parede que mudou, a parede que veio invertida e a prévia, que conta o que a aplicação faz. Vale
//! para todo IFC; o que é só do Revit diz isso.

mod comum;

use std::collections::BTreeMap;

use comum::aplicar_em_memoria;
use comum::eixo::{Folha, ParedeTeste, Uso, VaoTeste, guid_da_parede, ifc_de_paredes, trocar};
use leitor_ifc::{
    Conversao, OpcoesConversao, OpcoesDoRevit, ResumoAplicacao, SuspeitaDoRevit, TipoObjeto,
    converter_bytes,
};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, ETIQUETA_VEIO_DO_REVIT, Etiqueta, Fase, Forro, Id,
    LadoPorta, LadoReferencia, Material, MotivoAConferir, ObjetoMalha, Parede, Piso, Ponto,
    PontoPlanta, Projeto, Recurso, SentidoAbertura, TipoDePonto, TipoMaterial, Uuid,
};

use MotivoAConferir::{Comprimento, FormaEmCaixa, SemDesenhoSalvo, SoAForma};

const GUID_DO_COMODO: &str = "1ComodoDeTeste00000001";
const GUID_DA_PORTA: &str = "1Porta_____00000000000";

fn converter_com(ifc: String, revit: OpcoesDoRevit, suspeitas: &[SuspeitaDoRevit]) -> Conversao {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit,
        suspeitas_do_revit: suspeitas.to_vec(),
        ..OpcoesConversao::default()
    };
    converter_bytes(ifc, &comum::opcoes(false), &oc).expect("converter")
}

/// IFC de qualquer programa.
fn comum_(ifc: String) -> Conversao {
    converter_com(ifc, OpcoesDoRevit::default(), &[])
}

fn do_revit(ifc: String, suspeitas: &[SuspeitaDoRevit]) -> Conversao {
    converter_com(ifc, OpcoesDoRevit::ligadas(), suspeitas)
}

fn suspeita(motivo: MotivoAConferir) -> SuspeitaDoRevit {
    SuspeitaDoRevit {
        global_id: guid_da_parede(0),
        motivo,
        diferenca_mm: None,
    }
}

fn texto(paredes: &[ParedeTeste]) -> String {
    String::from_utf8(ifc_de_paredes(paredes)).expect("texto")
}

fn aplicar(c: &Conversao) -> Projeto {
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| aplicar_em_memoria(c, tx))
        .expect("aplicar");
    projeto.validar().expect("projeto válido");
    projeto
}

/// Traz de novo e confere o que vale em todo caso: a prévia bate com a aplicação, um desfazer volta ao que era, o projeto passa na validação,
/// nenhum GlobalId fica em dois objetos, nenhum .glb sobra e a segunda vez não muda nada.
fn trazer(projeto: &mut Projeto, c: &Conversao) -> ResumoAplicacao {
    let antes = projeto.clone();
    let previa = c.comparar(projeto);
    assert_eq!(*projeto, antes, "a prévia não muda o projeto");
    let (resumo, registro) = reimportar(projeto, c);
    assert_eq!(
        resumo.comparacao, previa,
        "a prévia conta o que a aplicação faz"
    );
    assert_eq!(previa.avisos, resumo.avisos, "e avisa o que ela avisa");
    projeto.validar().expect("projeto válido");
    sem_repetidos(projeto);
    sem_recurso_orfao(projeto);

    let mut desfeito = projeto.clone();
    desfeito.aplicar(&registro.inverso()).expect("desfazer");
    assert_eq!(desfeito, antes, "o desfazer volta tudo");

    let depois = projeto.clone();
    assert!(
        c.comparar(projeto).nada_a_aplicar(),
        "{:?}",
        c.comparar(projeto)
    );
    reimportar(projeto, c);
    assert_eq!(*projeto, depois, "a segunda vez não muda");
    resumo
}

fn reimportar(projeto: &mut Projeto, c: &Conversao) -> (ResumoAplicacao, modelo::Registro) {
    projeto
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut |b, n| comum::registrar_em_memoria(b, n))
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar")
}

fn sem_repetidos(p: &Projeto) {
    let mut ids: Vec<Uuid> = Vec::new();
    macro_rules! tabelas {
        ($($t:ident),*) => {$( ids.extend(p.$t().iter().map(|(id, _)| id.uuid())); )*};
    }
    tabelas!(
        comodos, paredes, aberturas, pisos, forros, pilares, vigas, lajes, malhas
    );
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total, "um GlobalId em dois objetos");
}

fn sem_recurso_orfao(p: &Projeto) {
    for (id, _) in p.recursos().iter() {
        assert!(
            p.malhas().iter().any(|(_, m)| m.recurso == id),
            "sobrou um .glb sem dono"
        );
    }
}

fn nomes(p: &Projeto, etiquetas: &[Id<Etiqueta>]) -> Vec<String> {
    etiquetas
        .iter()
        .map(|e| p.obter(*e).expect("etiqueta").nome.clone())
        .collect()
}

fn etiquetar(p: &mut Projeto, malha: Id<ObjetoMalha>, nome: &str) -> Id<Etiqueta> {
    p.transacao("etiquetar", |tx| {
        let e = tx.etiqueta_de_nome(nome, [1, 2, 3]);
        tx.alterar(malha, |m| m.etiquetas.push(e))?;
        Ok(e)
    })
    .expect("etiquetar")
    .0
}

fn novo_ambiente(p: &mut Projeto, nome: &str) -> Id<Ambiente> {
    p.transacao("ambiente", |tx| {
        Ok(tx.inserir(Ambiente {
            nome: nome.into(),
            pe_direito: 2700.0,
            ordem: 9,
            nivel: None,
            etiquetas: vec![],
            codigo: 0,
        }))
    })
    .expect("ambiente")
    .0
}

fn id_da_parede(p: &Projeto) -> Id<Parede> {
    p.paredes().iter().next().expect("parede").0
}

fn etiquetas_da_parede(p: &Projeto) -> Vec<String> {
    nomes(p, &p.obter(id_da_parede(p)).expect("parede").etiquetas)
}

/// Parede reta de 4 m por 200 mm.
fn reta() -> ParedeTeste {
    ParedeTeste::caixa(0.0, 4000.0, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"))
}

/// A mesma parede em L: não vira nativa.
fn em_l() -> ParedeTeste {
    ParedeTeste {
        contorno: vec![
            (0.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 200.0),
            (200.0, 200.0),
            (200.0, 1500.0),
            (0.0, 1500.0),
        ],
        ..reta()
    }
}

/// O IFC de uma parede com uma porta que tem corpo (o do vão). Com `recesso`, a parede tem também um nicho, e ela
/// e a porta vão para referência.
fn com_porta(recesso: bool) -> String {
    let mut p = reta().com_vao(VaoTeste {
        centro: (1400.0, 0.0),
        medidas: (800.0, 200.0),
        z: 0.0,
        altura: 2100.0,
        folha: Folha::Porta("SINGLE_SWING_LEFT", 0.0),
    });
    if recesso {
        p = p.com_vao(VaoTeste {
            centro: (3000.0, 80.0),
            medidas: (500.0, 100.0),
            z: 900.0,
            altura: 600.0,
            folha: Folha::Nenhuma,
        });
    }
    let ifc = texto(&[p]);
    let linha = |s: &str| ifc.lines().find(|l| l.contains(s)).expect(s).to_owned();
    let vao = linha("=IFCOPENINGELEMENT(");
    let corpo = vao.split(',').nth(6).expect("corpo do vão").to_owned();
    let porta = linha("=IFCDOOR(");
    let mut campos: Vec<&str> = porta.split(',').collect();
    campos[6] = &corpo;
    let nova = campos.join(",");
    ifc.replace(&porta, &nova)
}

/// Uma parede e um cômodo de 3 por 4 m, com a base em `base` mm. Acima de 300 mm do piso, vai para referência.
fn com_comodo(base: f64, largura: f64) -> String {
    let dados = format!(
        "#800=IFCCARTESIANPOINT((0.,0.,{base:.3}));\n#801=IFCAXIS2PLACEMENT3D(#800,$,$);\n\
#802=IFCLOCALPLACEMENT(#9,#801);\n#803=IFCCARTESIANPOINT((0.,0.));\n#804=IFCCARTESIANPOINT(({largura:.3},0.));\n\
#805=IFCCARTESIANPOINT(({largura:.3},4000.));\n#806=IFCCARTESIANPOINT((0.,4000.));\n\
#807=IFCPOLYLINE((#803,#804,#805,#806,#803));\n#808=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#807);\n\
#809=IFCEXTRUDEDAREASOLID(#808,#5,#7,2600.);\n#810=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#809));\n\
#811=IFCPRODUCTDEFINITIONSHAPE($,$,(#810));\n\
#812=IFCSPACE('{GUID_DO_COMODO}',$,'101',$,$,#802,#811,'Sala',.ELEMENT.,.SPACE.,$);\n\
#813=IFCRELAGGREGATES('1RelDoComodo0000000001',$,$,$,#10,(#812));\n#11=IFCRELCONTAINED"
    );
    trocar(texto(&[reta()]), "#11=IFCRELCONTAINED", &dados)
}

// ---------------------------------------------------------------- malha que vira nativo

#[test]
fn parede_que_era_malha_troca_no_lugar_com_o_que_a_pessoa_deu() {
    let mut p = aplicar(&comum_(texto(&[em_l()])));
    let malha = p.malhas().iter().next().expect("referência").0;
    let etiqueta = etiquetar(&mut p, malha, "Vai sair");
    let sala = novo_ambiente(&mut p, "Sala da pessoa");
    p.transacao("mover", |tx| {
        tx.alterar(malha, |m| {
            m.ambiente = sala;
            m.nome = "Parede da TV".into();
        })
    })
    .expect("mover");

    let c = comum_(texto(&[reta()]));
    let previa = c.comparar(&p);
    assert_eq!(previa.mudam.get(&TipoObjeto::Parede), Some(&1));
    assert_eq!(previa.entram.get(&TipoObjeto::Parede), None);
    let resumo = trazer(&mut p, &c);
    assert_eq!((p.paredes().len(), p.malhas().len()), (1, 0));
    let parede = p.obter(id_da_parede(&p)).expect("parede");
    assert_eq!(parede.etiquetas, [etiqueta]);
    assert_eq!(parede.ambiente, sala);
    let aviso = resumo.avisos.iter().find(|a| a.codigo == "IR025");
    assert_eq!(aviso.expect("IR025").nome.as_deref(), Some("Parede da TV"));
}

#[test]
fn porta_que_era_malha_troca_no_lugar_com_a_parede_dela() {
    let c = comum_(com_porta(true));
    assert_eq!((c.paredes.len(), c.aberturas.len()), (0, 0));
    let mut p = aplicar(&c);
    let porta = c
        .referencias
        .iter()
        .find(|r| r.global_id == GUID_DA_PORTA)
        .expect("a porta em referência")
        .id;
    let etiqueta = etiquetar(&mut p, porta, "Porta da pessoa");

    let c = comum_(com_porta(false));
    let previa = c.comparar(&p);
    assert_eq!(previa.mudam.get(&TipoObjeto::Abertura), Some(&1));
    trazer(&mut p, &c);
    assert_eq!(p.malhas().len(), 0);
    let a = p.obter(Id::<Abertura>::de_uuid(porta.uuid()));
    assert_eq!(a.expect("a porta nativa").etiquetas, [etiqueta]);
}

#[test]
fn comodo_que_era_malha_troca_no_lugar_com_o_que_a_pessoa_deu() {
    // O nome do cômodo vem do arquivo, como em todo IFC. Se o da malha era da pessoa, o aviso diz que ele saiu.
    for dado in [None, Some("Home office")] {
        let mut p = aplicar(&comum_(com_comodo(500.0, 3000.0)));
        assert_eq!(p.comodos().len(), 0);
        let (malha, m) = p.malhas().iter().next().expect("referência");
        assert_eq!(m.nome, "Sala (IfcSpace)");
        let etiqueta = etiquetar(&mut p, malha, "Cômodo da pessoa");
        let da_pessoa = novo_ambiente(&mut p, "Ambiente da pessoa");
        if let Some(nome) = dado {
            p.transacao("editar", |tx| {
                tx.alterar(malha, |m| {
                    m.nome = nome.into();
                    m.ambiente = da_pessoa;
                })
            })
            .expect("editar");
        }
        let c = comum_(com_comodo(0.0, 3000.0));
        assert_eq!(c.comparar(&p).mudam.get(&TipoObjeto::Comodo), Some(&1));
        let resumo = trazer(&mut p, &c);
        let ir025 = resumo.avisos.iter().find(|a| a.codigo == "IR025");
        let ir025 = &ir025.expect("IR025").texto;
        assert_eq!(ir025.contains("o nome dado"), dado.is_some(), "{ir025}");
        assert_eq!((p.comodos().len(), p.malhas().len()), (1, 0));
        let comodo = p.obter(Id::<Comodo>::de_uuid(malha.uuid()));
        let comodo = comodo.expect("cômodo");
        assert_eq!(comodo.nome, "Sala");
        assert_eq!(comodo.etiquetas, [etiqueta]);
        // O ambiente "Importado do IFC" não foi a pessoa que deu: ali vale o do cômodo.
        let ambiente = match dado {
            Some(_) => Some(da_pessoa),
            None => c.comodos[0].1.ambiente,
        };
        assert_eq!(comodo.ambiente, ambiente);
    }
}

/// A parede, a abertura, o piso e o forro não têm nome no programa: se a pessoa deu um à malha, o `IR025` diz que ele
/// saiu junto. Com o nome que a conversão deu, não há o que dizer.
#[test]
fn o_ir025_diz_quando_o_nome_da_malha_se_perde_em_quem_nao_tem_nome() {
    const SAIU: &str = "objeto de malha de referência com o mesmo GlobalId: saiu, e o objeto nativo entrou no lugar";
    const SEM_NOME: &str =
        "; o nome dado a ele saiu junto, porque esse tipo de objeto não tem nome";
    let piso: Id<Piso> = Id::de_uuid(Uuid::from_u128(21));
    let forro: Id<Forro> = Id::de_uuid(Uuid::from_u128(22));
    // O nativo de cada tipo, no arquivo novo.
    let parede = comum_(texto(&[reta()]));
    let abertura = comum_(com_porta(false));
    let mut revestimentos = comum_(com_comodo(0.0, 3000.0));
    let comodo = revestimentos.comodos[0].0;
    revestimentos.pisos.push((
        piso,
        Piso {
            comodo,
            material: None,
            espessura: 10.0,
            acabamento: String::new(),
            contorno: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    ));
    revestimentos.forros.push((
        forro,
        Forro {
            comodo,
            material: None,
            altura: 2500.0,
            espessura: 20.0,
            acabamento: String::new(),
            contorno: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        },
    ));
    let casos = [
        (TipoObjeto::Parede, parede.paredes[0].0.uuid(), &parede),
        (
            TipoObjeto::Abertura,
            abertura.aberturas[0].0.uuid(),
            &abertura,
        ),
        (TipoObjeto::Piso, piso.uuid(), &revestimentos),
        (TipoObjeto::Forro, forro.uuid(), &revestimentos),
    ];
    for (tipo, uuid, c) in casos {
        for (nome, perdido) in [("Forma (IfcCovering)", ""), ("Da pessoa", SEM_NOME)] {
            // Uma malha qualquer, com o GlobalId do que vem nativo.
            let mut p = aplicar(&comum_(texto(&[em_l()])));
            let (outra, malha) = p.malhas().iter().next().expect("referência");
            let malha = ObjetoMalha {
                nome: nome.into(),
                ..malha.clone()
            };
            p.transacao("malha", |tx| {
                tx.remover(outra)?;
                tx.inserir_com_id(Id::<ObjetoMalha>::de_uuid(uuid), malha)
            })
            .expect("malha");
            let resumo = trazer(&mut p, c);
            assert_eq!(resumo.comparacao.mudam.get(&tipo), Some(&1), "{tipo:?}");
            let ir025: Vec<_> = resumo
                .avisos
                .iter()
                .filter(|a| a.codigo == "IR025")
                .map(|a| (a.nome.as_deref(), a.texto.clone()))
                .collect();
            let esperado = [(Some(nome), format!("{SAIU}{perdido}"))];
            assert_eq!(ir025, esperado, "{tipo:?}");
        }
    }
}

/// O arquiteto renomeou o cômodo: o nome novo chega, também onde a pessoa tinha posto outro.
#[test]
fn o_nome_do_comodo_vem_do_arquivo() {
    for converter in [comum_ as fn(String) -> Conversao, |ifc| do_revit(ifc, &[])] {
        let mut p = aplicar(&converter(com_comodo(0.0, 3000.0)));
        let id = p.comodos().iter().next().expect("cômodo").0;
        let renomeado = trocar(com_comodo(0.0, 3000.0), "'Sala'", "'Jantar'");
        let resumo = trazer(&mut p, &converter(renomeado.clone()));
        assert_eq!(resumo.atualizados, 1);
        assert_eq!(p.obter(id).expect("cômodo").nome, "Jantar");
        p.transacao("renomear", |tx| tx.alterar(id, |c| c.nome = "Copa".into()))
            .expect("renomear");
        trazer(&mut p, &converter(renomeado));
        assert_eq!(p.obter(id).expect("cômodo").nome, "Jantar");
    }
}

// ------------------------------------------------------------------- parede invertida

/// A mesma parede no mundo, com o início no lugar do fim.
fn invertida(p: &ParedeTeste) -> ParedeTeste {
    p.com_um_quarto_de_volta().com_um_quarto_de_volta()
}

/// Onde a dobradiça está e para onde a folha abre, no mundo: é o que o desenho do `cad2d` mostra.
fn porta_no_mundo(p: &Projeto, id: Id<Abertura>) -> ([f64; 2], [f64; 2]) {
    let a = p.obter(id).expect("porta");
    let w = p.obter(a.parede).expect("parede");
    let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
    let l = dx.hypot(dy);
    let u = [dx / l, dy / l];
    let sentido = a.sentido.expect("sentido");
    let para_a_esquerda = w.lado_referencia != LadoReferencia::Direito;
    let no_fim = (sentido.dobradica == LadoPorta::Esquerda) == para_a_esquerda;
    let s = a.posicao + if no_fim { a.largura } else { 0.0 };
    let sinal = if para_a_esquerda == sentido.abre_para_referencia {
        1.0
    } else {
        -1.0
    };
    (
        [w.inicio.x + s * u[0], w.inicio.y + s * u[1]],
        [-u[1] * sinal, u[0] * sinal],
    )
}

fn perto(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
}

/// Uma tomada da pessoa na parede.
fn com_tomada(p: &mut Projeto, parede: Id<Parede>, posicao: f64, referencia: bool) -> Id<Ponto> {
    p.transacao("tomada", |tx| {
        Ok(tx.inserir(Ponto {
            tipo: TipoDePonto::TomadaBaixa,
            apoio: ApoioDoPonto::Parede {
                parede,
                posicao,
                lado_referencia: referencia,
            },
            altura: Some(300.0),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }))
    })
    .expect("tomada")
    .0
}

/// Onde a tomada está, na face da parede em que ela fica, e para onde essa face olha, no mundo.
fn tomada_no_mundo(p: &Projeto, id: Id<Ponto>) -> ([f64; 2], [f64; 2]) {
    let ApoioDoPonto::Parede {
        parede,
        posicao,
        lado_referencia,
    } = p.obter(id).expect("tomada").apoio
    else {
        panic!("apoio na parede");
    };
    let w = p.obter(parede).expect("parede");
    let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
    let l = dx.hypot(dy);
    let (u, n) = ([dx / l, dy / l], [-dy / l, dx / l]);
    let a_esquerda = (w.lado_referencia != LadoReferencia::Direito) == lado_referencia;
    // A distância da linha de referência à face da esquerda, e à da direita.
    let faces = match w.lado_referencia {
        LadoReferencia::Centro => [w.espessura / 2.0, -w.espessura / 2.0],
        LadoReferencia::Esquerdo => [0.0, -w.espessura],
        LadoReferencia::Direito => [w.espessura, 0.0],
    };
    let (d, sinal) = if a_esquerda {
        (faces[0], 1.0)
    } else {
        (faces[1], -1.0)
    };
    (
        [
            w.inicio.x + u[0] * posicao + n[0] * d,
            w.inicio.y + u[1] * posicao + n[1] * d,
        ],
        [n[0] * sinal, n[1] * sinal],
    )
}

/// Pendência do PR da dobradiça: a porta mantém o sentido que a pessoa deu, e com a parede invertida no arquivo
/// novo ele ia para a outra ponta.
#[test]
fn parede_invertida_no_arquivo_nao_muda_a_porta_de_lugar_nem_de_sentido() {
    for (y0, y1) in [(-75.0, 75.0), (0.0, 150.0), (-150.0, 0.0)] {
        for graus in [0.0, 30.0, 137.5] {
            for dobradica in [LadoPorta::Esquerda, LadoPorta::Direita] {
                for abre_para_referencia in [true, false] {
                    let parede = ParedeTeste::caixa(0.0, 3000.0, y0, y1)
                        .em(500.0, -700.0, graus)
                        .com_vao(VaoTeste {
                            centro: (1100.0, (y0 + y1) / 2.0),
                            medidas: (800.0, 400.0),
                            z: 0.0,
                            altura: 2100.0,
                            folha: Folha::Porta("SINGLE_SWING_LEFT", 0.0),
                        });
                    let caso = format!("{y0} {graus} {dobradica:?} {abre_para_referencia}");
                    let mut p = aplicar(&comum_(texto(std::slice::from_ref(&parede))));
                    let porta = p.aberturas().iter().next().expect("porta").0;
                    p.transacao("sentido", |tx| {
                        tx.alterar(porta, |a| {
                            a.sentido = Some(SentidoAbertura {
                                dobradica,
                                abre_para_referencia,
                            });
                        })
                    })
                    .expect("sentido");
                    let antes = porta_no_mundo(&p, porta);
                    let c = comum_(texto(&[invertida(&parede)]));
                    let resumo = trazer(&mut p, &c);
                    assert_eq!(resumo.atualizados, 0, "{caso}: nada mudou na obra");
                    let depois = porta_no_mundo(&p, porta);
                    assert!(
                        perto(antes.0, depois.0) && perto(antes.1, depois.1),
                        "{caso}: {antes:?} -> {depois:?}"
                    );
                }
            }
        }
    }
}

/// O sentido segue a porta também quando só a linha de referência muda de face, sem a parede sair do lugar: na porta
/// do arquivo e na que a pessoa pôs.
#[test]
fn a_face_de_referencia_que_muda_no_arquivo_nao_muda_o_sentido_da_porta() {
    let com = |y0: f64, y1: f64, origem: f64, vira: bool| {
        let p = ParedeTeste::caixa(0.0, 3000.0, y0, y1)
            .em(0.0, origem, 0.0)
            .com_vao(VaoTeste {
                centro: (1100.0, (y0 + y1) / 2.0),
                medidas: (800.0, 400.0),
                z: 0.0,
                altura: 2100.0,
                folha: Folha::Porta("SINGLE_SWING_LEFT", 0.0),
            });
        if vira { invertida(&p) } else { p }
    };
    // A mesma parede de 150 mm, com a referência no meio, na face de baixo e na de cima.
    let no_meio = |vira| com(-75.0, 75.0, 75.0, vira);
    let embaixo = |vira| com(0.0, 150.0, 0.0, vira);
    let em_cima = |vira| com(-150.0, 0.0, 150.0, vira);
    let todas: [&dyn Fn(bool) -> ParedeTeste; 3] = [&no_meio, &embaixo, &em_cima];
    for (i, de) in todas.iter().enumerate() {
        for (j, para) in todas.iter().enumerate() {
            for vira in [false, true] {
                let mut p = aplicar(&comum_(texto(&[de(false)])));
                let porta = p.aberturas().iter().next().expect("porta").0;
                let da_pessoa = p
                    .transacao("outra porta", |tx| {
                        let mut a = tx.obter(porta).expect("porta").clone();
                        a.posicao = 1800.0;
                        a.sentido = Some(SentidoAbertura {
                            dobradica: LadoPorta::Direita,
                            abre_para_referencia: true,
                        });
                        Ok(tx.inserir(a))
                    })
                    .expect("outra porta")
                    .0;
                let parede = id_da_parede(&p);
                let tomadas = [true, false].map(|r| com_tomada(&mut p, parede, 2850.0, r));
                let antes = [porta, da_pessoa].map(|id| porta_no_mundo(&p, id));
                let tomadas_antes = tomadas.map(|id| tomada_no_mundo(&p, id));
                let resumo = trazer(&mut p, &comum_(texto(&[para(vira)])));
                for (id, antes) in tomadas.into_iter().zip(tomadas_antes) {
                    let depois = tomada_no_mundo(&p, id);
                    assert!(
                        perto(antes.0, depois.0) && perto(antes.1, depois.1),
                        "tomada, {i} -> {j}, {vira}: {antes:?} -> {depois:?}"
                    );
                }
                for (id, antes) in [porta, da_pessoa].into_iter().zip(antes) {
                    let depois = porta_no_mundo(&p, id);
                    // A dobradiça fica no mesmo lugar ao longo da parede (a linha de referência é que andou).
                    assert!(
                        (antes.0[0] - depois.0[0]).abs() < 1e-3 && perto(antes.1, depois.1),
                        "{i} -> {j}, {vira}: {antes:?} -> {depois:?}"
                    );
                }
                if i == j {
                    assert_eq!(resumo.atualizados, 0, "só virada não é mudança");
                }
            }
        }
    }
}

/// Virada e mudada: a medida nova entra, a porta anda com ela, e o sentido que o arquivo traz também se converte
/// quando o projeto não tem nenhum.
#[test]
fn a_parede_invertida_que_tambem_mudou_leva_as_medidas_novas() {
    let com = |largura: f64| {
        ParedeTeste::caixa(0.0, 3000.0, -75.0, 75.0).com_vao(VaoTeste {
            centro: (1100.0, 0.0),
            medidas: (largura, 400.0),
            z: 0.0,
            altura: 2100.0,
            folha: Folha::Porta("SINGLE_SWING_LEFT", 0.0),
        })
    };
    let mut p = aplicar(&comum_(texto(&[com(800.0)])));
    let porta = p.aberturas().iter().next().expect("porta").0;
    let mais_alta = ParedeTeste {
        altura: 3000.0,
        ..invertida(&com(900.0))
    };
    let nova = comum_(texto(&[mais_alta]));
    let esperado = porta_no_mundo(&aplicar(&nova), porta);
    p.transacao("sem sentido", |tx| tx.alterar(porta, |a| a.sentido = None))
        .expect("sem sentido");
    let inicio = p.obter(id_da_parede(&p)).expect("parede").inicio;
    trazer(&mut p, &nova);
    let w = p.obter(id_da_parede(&p)).expect("parede");
    assert_eq!(
        (w.altura, w.inicio),
        (3000.0, inicio),
        "o sentido é o do projeto"
    );
    let a = p.obter(porta).expect("porta");
    assert!(
        (a.posicao - 650.0).abs() < 1e-3 && a.largura == 900.0,
        "{a:?}"
    );
    let depois = porta_no_mundo(&p, porta);
    assert!(
        perto(esperado.0, depois.0) && perto(esperado.1, depois.1),
        "{esperado:?} -> {depois:?}"
    );
}

/// O Revit que escreve a parede ao contrário refaz a conta das pontas: um arredondamento não é mudança.
#[test]
fn o_arredondamento_da_parede_invertida_nao_conta_como_mudanca() {
    let mut p = aplicar(&comum_(texto(&[reta()])));
    let quase = invertida(&reta().em(0.00001, -0.00002, 0.0));
    assert_eq!(trazer(&mut p, &comum_(texto(&[quase]))).atualizados, 0);
}

/// A parede que só girou no arquivo novo não é uma invertida: fica com o sentido do arquivo.
#[test]
fn a_parede_que_girou_fica_com_o_sentido_do_arquivo() {
    for graus in [90.0, 120.0, 165.0] {
        let mut p = aplicar(&comum_(texto(&[reta()])));
        let nova = comum_(texto(&[reta().em(0.0, 0.0, graus)]));
        trazer(&mut p, &nova);
        let w = p.obter(id_da_parede(&p)).expect("parede");
        assert_eq!(
            (w.inicio, w.fim),
            (nova.paredes[0].1.inicio, nova.paredes[0].1.fim)
        );
    }
}

/// O prédio girou meia volta em torno de um ponto fora da parede: as paredes vêm no sentido contrário, mas não são as
/// mesmas escritas ao contrário. A porta, o sentido que a pessoa deu, a porta e a tomada dela giram junto.
#[test]
fn o_predio_girado_meia_volta_leva_a_porta_e_a_tomada_com_a_parede() {
    let (cx, cy) = (9000.0, 4000.0);
    for (y0, y1) in [(-75.0, 75.0), (0.0, 150.0), (-150.0, 0.0)] {
        for graus in [0.0, 30.0] {
            let parede = ParedeTeste::caixa(0.0, 3000.0, y0, y1)
                .em(500.0, -700.0, graus)
                .com_vao(VaoTeste {
                    centro: (1100.0, (y0 + y1) / 2.0),
                    medidas: (800.0, 400.0),
                    z: 0.0,
                    altura: 2100.0,
                    folha: Folha::Porta("SINGLE_SWING_LEFT", 0.0),
                });
            let girada = parede
                .clone()
                .em(2.0 * cx - 500.0, 2.0 * cy + 700.0, graus + 180.0);
            let mut p = aplicar(&comum_(texto(&[parede])));
            let porta = p.aberturas().iter().next().expect("porta").0;
            let sentido = SentidoAbertura {
                dobradica: LadoPorta::Direita,
                abre_para_referencia: false,
            };
            let da_pessoa = p
                .transacao("da pessoa", |tx| {
                    tx.alterar(porta, |a| a.sentido = Some(sentido))?;
                    let mut a = tx.obter(porta).expect("porta").clone();
                    a.posicao = 1800.0;
                    Ok(tx.inserir(a))
                })
                .expect("da pessoa")
                .0;
            let parede = id_da_parede(&p);
            let tomada = com_tomada(&mut p, parede, 2850.0, true);
            let mundo = |p: &Projeto| {
                [
                    porta_no_mundo(p, porta),
                    porta_no_mundo(p, da_pessoa),
                    tomada_no_mundo(p, tomada),
                ]
            };
            let antes = mundo(&p);
            trazer(&mut p, &comum_(texto(&[girada])));
            for (antes, depois) in antes.into_iter().zip(mundo(&p)) {
                let girado = [2.0 * cx - antes.0[0], 2.0 * cy - antes.0[1]];
                assert!(
                    perto(girado, depois.0) && perto([-antes.1[0], -antes.1[1]], depois.1),
                    "{y0} {graus}: {antes:?} -> {depois:?}"
                );
            }
        }
    }
}

/// O que separa a invertida da girada é a ponta que ficou perto (até 1 m): a parede invertida que também cresceu, por
/// uma ponta ou pelas duas, continua no sentido do projeto; a que foi para mais longe fica no do arquivo.
#[test]
fn a_parede_invertida_que_cresceu_continua_no_sentido_do_projeto() {
    let de_ate = |x0: f64, x1: f64| {
        ParedeTeste::caixa(x0, x1, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"))
    };
    for (nova, no_sentido_do_projeto) in [
        (de_ate(0.0, 9000.0), true),
        (de_ate(-5000.0, 4000.0), true),
        (de_ate(-300.0, 4300.0), true),
        (de_ate(999.0, 4999.0), true),
        (de_ate(1001.0, 5001.0), false),
        (de_ate(-1001.0, 5001.0), false),
    ] {
        let mut p = aplicar(&comum_(texto(&[de_ate(0.0, 4000.0)])));
        let c = comum_(texto(&[invertida(&nova)]));
        let do_arquivo = &c.paredes[0].1;
        trazer(&mut p, &c);
        let w = p.obter(id_da_parede(&p)).expect("parede");
        let esperado = if no_sentido_do_projeto {
            (do_arquivo.fim, do_arquivo.inicio)
        } else {
            (do_arquivo.inicio, do_arquivo.fim)
        };
        assert_eq!((w.inicio, w.fim), esperado);
    }
}

/// Um material de nome dado, para pintar a face de uma parede.
fn material(nome: &str) -> Material {
    Material {
        nome: nome.into(),
        codigo: String::new(),
        revisao: 0,
        codigos_externos: BTreeMap::new(),
        tipo: TipoMaterial::Outro,
        cor: None,
        textura: None,
        aparencia: None,
    }
}

/// Insere os materiais no projeto e põe cada um na sua face da parede, numa transação só.
fn pintar_as_faces(
    p: &mut Projeto,
    esquerda: Option<&str>,
    direita: Option<&str>,
) -> (Option<Id<Material>>, Option<Id<Material>>) {
    let parede = id_da_parede(p);
    p.transacao("pintar as faces", |tx| {
        let e = esquerda.map(|n| tx.inserir(material(n)));
        let d = direita.map(|n| tx.inserir(material(n)));
        tx.alterar(parede, |w| {
            w.material_face_esquerda = e;
            w.material_face_direita = d;
        })?;
        Ok((e, d))
    })
    .expect("pintar as faces")
    .0
}

/// As faces da parede do projeto, na ordem (esquerda, direita).
fn faces(p: &Projeto) -> (Option<Id<Material>>, Option<Id<Material>>) {
    let w = p.obter(id_da_parede(p)).expect("parede");
    (w.material_face_esquerda, w.material_face_direita)
}

/// Projeto com a parede reta importada e as faces pintadas como o teste pedir.
fn projeto_pintado(esquerda: Option<&str>, direita: Option<&str>) -> Projeto {
    let mut p = aplicar(&comum_(texto(&[reta()])));
    pintar_as_faces(&mut p, esquerda, direita);
    p
}

/// A normal, no mundo, da face da parede em que está o material: a esquerda (olhando do início para o fim) é
/// `[-u.y, u.x]`; a direita, `[u.y, -u.x]`.
fn normal_pintada(p: &Projeto, material: Id<Material>) -> [f64; 2] {
    let w = p.obter(id_da_parede(p)).expect("parede");
    let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
    let l = dx.hypot(dy);
    let u = [dx / l, dy / l];
    if w.material_face_esquerda == Some(material) {
        [-u[1], u[0]]
    } else if w.material_face_direita == Some(material) {
        [u[1], -u[0]]
    } else {
        panic!("o material não está em nenhuma face da parede")
    }
}

/// As normais das faces A (esquerda) e B (direita) da parede pintada.
fn normais_pintadas(p: &Projeto) -> [[f64; 2]; 2] {
    let (esquerda, direita) = faces(p);
    [
        normal_pintada(p, esquerda.expect("material A")),
        normal_pintada(p, direita.expect("material B")),
    ]
}

#[test]
fn o_acabamento_das_faces_fica_ao_trazer_de_novo() {
    // (a) o mesmo arquivo: os dois ficam e nada conta como mudança.
    let mut p = projeto_pintado(Some("Pintura A"), Some("Pintura B"));
    let antes = faces(&p);
    let resumo = trazer(&mut p, &comum_(texto(&[reta()])));
    assert!(
        resumo.comparacao.nada_a_aplicar(),
        "{:?}",
        resumo.comparacao
    );
    assert_eq!(faces(&p), antes, "o mesmo arquivo mantém as faces");

    // (b) a parede mais alta: a altura muda e A e B ficam nas mesmas faces.
    let mut p = projeto_pintado(Some("Pintura A"), Some("Pintura B"));
    let antes = faces(&p);
    let mais_alta = ParedeTeste {
        altura: 3000.0,
        ..reta()
    };
    trazer(&mut p, &comum_(texto(&[mais_alta])));
    let w = p.obter(id_da_parede(&p)).expect("parede");
    assert_eq!(w.altura, 3000.0, "a altura é a do arquivo");
    assert_eq!(faces(&p), antes, "as faces ficam");

    // (c) a parede invertida: A segue na esquerda e B na direita, porque o sentido é o do projeto.
    let mut p = projeto_pintado(Some("Pintura A"), Some("Pintura B"));
    let antes = faces(&p);
    trazer(&mut p, &comum_(texto(&[invertida(&reta())])));
    assert_eq!(faces(&p), antes, "o sentido é o do projeto");

    // (d) só uma face pintada: a outra continua None.
    let mut p = projeto_pintado(Some("Pintura A"), None);
    let antes = faces(&p);
    trazer(&mut p, &comum_(texto(&[reta()])));
    assert_eq!(faces(&p), antes, "a face sem pintura continua sem");
    assert_eq!(faces(&p).1, None, "a direita continua sem material");

    // O material citado continua no projeto: não vira órfão nem some.
    let mut p = projeto_pintado(Some("Pintura A"), Some("Pintura B"));
    trazer(&mut p, &comum_(texto(&[reta()])));
    let (esq, dir) = faces(&p);
    assert!(
        esq.is_some() && dir.is_some(),
        "as duas faces ficaram pintadas"
    );
    for id in [esq, dir].into_iter().flatten() {
        assert!(p.obter(id).is_some(), "o material pintado sumiu");
    }
}

/// (c) isolado: a parede invertida, sem o resto do teste de acabamento. A pintura segue o sentido do projeto.
#[test]
fn a_parede_invertida_leva_o_acabamento_no_sentido_do_projeto() {
    let mut p = projeto_pintado(Some("Pintura A"), Some("Pintura B"));
    let antes = faces(&p);
    let normais = normais_pintadas(&p);
    let (inicio, fim) = {
        let w = p.obter(id_da_parede(&p)).expect("parede");
        (w.inicio, w.fim)
    };
    trazer(&mut p, &comum_(texto(&[invertida(&reta())])));
    let w = p.obter(id_da_parede(&p)).expect("parede");
    assert_eq!(
        (w.inicio, w.fim),
        (inicio, fim),
        "o início e o fim são os de antes"
    );
    assert_eq!(faces(&p), antes, "o sentido é o do projeto");
    for (a, d) in normais.iter().zip(normais_pintadas(&p)) {
        assert!(
            perto(*a, d),
            "a normal de A e de B é a mesma: {a:?} -> {d:?}"
        );
    }
}

/// (e) parede girada meia volta em torno de um ponto a mais de 1 m dela: a parede girou com a pintura, então a
/// normal de A e de B passa a ser a oposta.
#[test]
fn a_parede_girada_meia_volta_inverte_a_normal_da_pintura() {
    let (cx, cy) = (9000.0, 4000.0);
    let base = reta().em(500.0, -700.0, 0.0);
    let girada = base.clone().em(2.0 * cx - 500.0, 2.0 * cy + 700.0, 180.0);
    let mut p = aplicar(&comum_(texto(&[base])));
    pintar_as_faces(&mut p, Some("Pintura A"), Some("Pintura B"));
    let antes = normais_pintadas(&p);
    trazer(&mut p, &comum_(texto(&[girada])));
    let depois = normais_pintadas(&p);
    for (a, d) in antes.iter().zip(depois) {
        assert!(perto([-a[0], -a[1]], d), "{antes:?} -> {depois:?}");
    }
}

/// (f) a face de referência muda no arquivo, com a mesma parede no mundo: a normal de A e de B não muda.
#[test]
fn a_face_de_referencia_trocada_no_arquivo_nao_muda_a_normal_da_pintura() {
    let na_face = |y0: f64, y1: f64, origem: f64| {
        ParedeTeste::caixa(0.0, 4000.0, y0, y1)
            .em(0.0, origem, 0.0)
            .com_uso(Uso::NaParede("AXIS2"))
    };
    // A mesma parede de 200 mm que `reta`, com a referência no meio, na face de baixo e na de cima.
    let variantes = [
        na_face(-100.0, 100.0, 0.0),
        na_face(0.0, 200.0, -100.0),
        na_face(-200.0, 0.0, 100.0),
    ];
    for nova in variantes {
        for vira in [false, true] {
            let mut p = projeto_pintado(Some("Pintura A"), Some("Pintura B"));
            let antes = normais_pintadas(&p);
            let faces_antes = faces(&p);
            let arquivo = if vira { invertida(&nova) } else { nova.clone() };
            trazer(&mut p, &comum_(texto(&[arquivo])));
            assert_eq!(faces(&p), faces_antes, "as faces ficam");
            for (a, d) in antes.iter().zip(normais_pintadas(&p)) {
                assert!(perto(*a, d), "vira {vira}: {antes:?} -> {d:?}");
            }
        }
    }
}

// ---------------------------------------------------------- nativo que o arquivo traz em malha

/// (o arquivo com o elemento nativo, o arquivo com ele em malha, o tipo).
fn nos_dois_sentidos() -> [(String, String, TipoObjeto); 3] {
    [
        (texto(&[reta()]), texto(&[em_l()]), TipoObjeto::Parede),
        (com_porta(false), com_porta(true), TipoObjeto::Abertura),
        (
            com_comodo(0.0, 3000.0),
            com_comodo(500.0, 3000.0),
            TipoObjeto::Comodo,
        ),
    ]
}

fn com_a_marca(p: &Projeto) -> usize {
    let tem = |e: &[Id<Etiqueta>]| usize::from(nomes(p, e).contains(&SoAForma.etiqueta().into()));
    p.paredes()
        .iter()
        .map(|(_, o)| tem(&o.etiquetas))
        .sum::<usize>()
        + p.aberturas()
            .iter()
            .map(|(_, o)| tem(&o.etiquetas))
            .sum::<usize>()
        + p.comodos()
            .iter()
            .map(|(_, o)| tem(&o.etiquetas))
            .sum::<usize>()
}

#[test]
fn o_nativo_do_revit_fica_e_ganha_a_marca_ate_o_revit_trazer_a_forma_de_novo() {
    for (nativo, malha, tipo) in nos_dois_sentidos() {
        let nativo = do_revit(nativo, &[]);
        let mut p = aplicar(&nativo);
        let antes = p.clone();
        let em_malha = do_revit(malha, &[]);
        let previa = em_malha.comparar(&p);
        assert_eq!(previa.mudam.get(&tipo), Some(&1), "{previa:?}");
        assert_eq!(previa.vieram_de_ifc, 0);
        let resumo = trazer(&mut p, &em_malha);
        assert_eq!(p.malhas().len(), 0, "{tipo:?}: a malha não entra");
        let conflitos = previa.total_conflitos();
        assert_eq!(com_a_marca(&p), conflitos, "{tipo:?}");
        let ir028 = resumo.avisos.iter().filter(|a| a.codigo == "IR028");
        assert_eq!(ir028.count(), conflitos, "{tipo:?}: sai aviso");

        // Conferida e trazido o mesmo arquivo, a marca volta: o projeto não guarda que já foi conferida.
        let marcado = p.clone();
        let marca = p
            .etiquetas()
            .iter()
            .find(|(_, e)| e.nome == SoAForma.etiqueta())
            .expect("marca")
            .0;
        let (paredes, aberturas, comodos): (Vec<_>, Vec<_>, Vec<_>) = (
            p.paredes().iter().map(|(id, _)| id).collect(),
            p.aberturas().iter().map(|(id, _)| id).collect(),
            p.comodos().iter().map(|(id, _)| id).collect(),
        );
        p.transacao("conferido", |tx| {
            for id in paredes {
                tx.alterar(id, |o| o.etiquetas.retain(|e| *e != marca))?;
            }
            for id in aberturas {
                tx.alterar(id, |o| o.etiquetas.retain(|e| *e != marca))?;
            }
            for id in comodos {
                tx.alterar(id, |o| o.etiquetas.retain(|e| *e != marca))?;
            }
            Ok(())
        })
        .expect("conferido");
        assert_eq!(com_a_marca(&p), 0);
        trazer(&mut p, &em_malha);
        assert_eq!(p, marcado, "{tipo:?}");

        // Voltou a vir nativo, igual: a marca não vale mais, e o projeto é o de antes.
        trazer(&mut p, &nativo);
        assert_eq!(com_a_marca(&p), 0, "{tipo:?}");
        assert_eq!(
            (p.paredes(), p.aberturas(), p.comodos()),
            (antes.paredes(), antes.aberturas(), antes.comodos())
        );
    }
}

/// Fora do par Revit e Revit, é o conflito de sempre: só o aviso, e nada muda no projeto.
#[test]
fn sem_ser_do_revit_dos_dois_lados_o_conflito_nao_marca() {
    for (nativo, malha, tipo) in nos_dois_sentidos() {
        let depois = [
            (comum_(nativo.clone()), comum_(malha.clone())),
            (comum_(nativo.clone()), do_revit(malha.clone(), &[])),
            (do_revit(nativo, &[]), comum_(malha)),
        ];
        for (nativo, em_malha) in depois {
            let mut p = aplicar(&nativo);
            let resumo = trazer(&mut p, &em_malha);
            assert!(resumo.comparacao.total_conflitos() > 0, "{tipo:?}");
            assert_eq!(resumo.comparacao.mudam.get(&tipo), None);
            assert_eq!((com_a_marca(&p), p.malhas().len()), (0, 0));
        }
    }
}

// ----------------------------------------------------------------- a parede que mudou

/// Tira da parede a marca de suspeita, como quem conferiu.
fn conferir(p: &mut Projeto) {
    let id = id_da_parede(p);
    let marcas: Vec<_> = p
        .etiquetas()
        .iter()
        .filter(|(_, e)| e.nome.starts_with(modelo::PREFIXO_A_CONFERIR))
        .map(|(id, _)| id)
        .collect();
    p.transacao("conferido", |tx| {
        tx.alterar(id, |w| w.etiquetas.retain(|e| !marcas.contains(e)))
    })
    .expect("conferir");
    assert_eq!(etiquetas_da_parede(p), [ETIQUETA_VEIO_DO_REVIT]);
}

/// A marca que a pessoa tirou volta se a parede mudou mais de 0,1 mm, em qualquer medida, e só então.
#[test]
fn a_parede_que_mudou_recebe_de_novo_as_marcas_de_suspeita() {
    let alta = |altura: f64| ParedeTeste { altura, ..reta() };
    let base = reta().altura;
    let casos: [(&str, ParedeTeste, bool); 10] = [
        ("igual", reta(), false),
        ("altura 0,09", alta(base + 0.09), false),
        ("altura 0,11", alta(base + 0.11), true),
        ("de lugar 0,09", reta().em(0.0, 0.09, 0.0), false),
        ("de lugar 0,11", reta().em(0.0, 0.11, 0.0), true),
        (
            "comprimento",
            ParedeTeste::caixa(0.0, 4000.2, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2")),
            true,
        ),
        (
            "espessura",
            ParedeTeste::caixa(0.0, 4000.0, -100.2, 100.2).com_uso(Uso::NaParede("AXIS2")),
            true,
        ),
        (
            "só a linha de referência",
            ParedeTeste::caixa(0.0, 4000.0, 0.0, 200.0)
                .com_uso(Uso::NaParede("AXIS2"))
                .em(0.0, -100.0, 0.0),
            false,
        ),
        ("só invertida", invertida(&reta()), false),
        ("invertida e mais alta", invertida(&alta(base + 50.0)), true),
    ];
    for (caso, nova, volta) in casos {
        let suspeitas = [suspeita(Comprimento), suspeita(SemDesenhoSalvo)];
        let mut p = aplicar(&do_revit(texto(&[reta()]), &suspeitas));
        conferir(&mut p);
        trazer(&mut p, &do_revit(texto(&[nova]), &suspeitas));
        let mut esperado = vec![ETIQUETA_VEIO_DO_REVIT];
        if volta {
            esperado.extend([Comprimento.etiqueta(), SemDesenhoSalvo.etiqueta()]);
        }
        assert_eq!(etiquetas_da_parede(&p), esperado, "{caso}");
        // Conferida outra vez, fica conferida (o `trazer` já provou que a segunda vez não muda nada).
    }
}

/// O que a pessoa muda na parede e o arquivo não traz (ambiente, fase, etiqueta) não é a parede mudar; e a marca que
/// ela não tirou não se repete.
#[test]
fn o_que_e_da_pessoa_nao_traz_a_marca_de_volta() {
    let c = do_revit(texto(&[reta()]), &[suspeita(Comprimento)]);
    let mut p = aplicar(&c);
    conferir(&mut p);
    let sala = novo_ambiente(&mut p, "Sala da pessoa");
    let id = id_da_parede(&p);
    p.transacao("editar", |tx| {
        let e = tx.etiqueta_de_nome("Da pessoa", [1, 2, 3]);
        tx.alterar(id, |w| {
            w.ambiente = sala;
            w.fase = Fase::Demolir;
            w.etiquetas.push(e);
        })
    })
    .expect("editar");
    assert_eq!(trazer(&mut p, &c).atualizados, 0);

    let mais_alta = ParedeTeste {
        altura: 3000.0,
        ..reta()
    };
    let mais_alta = do_revit(texto(&[mais_alta]), &[suspeita(Comprimento)]);
    trazer(&mut p, &mais_alta);
    let esperado = [ETIQUETA_VEIO_DO_REVIT, "Da pessoa", Comprimento.etiqueta()];
    assert_eq!(etiquetas_da_parede(&p), esperado);
    assert_eq!(p.obter(id).expect("parede").ambiente, sala);
}

/// A pessoa esticou a parede no programa. O projeto não guarda a medida do arquivo anterior, então para ele a parede
/// mudou: o mesmo arquivo de novo a devolve à medida dele, e a marca que ela tinha tirado volta.
#[test]
fn a_parede_que_a_pessoa_esticou_volta_a_medida_do_arquivo_e_e_marcada() {
    let c = do_revit(texto(&[reta()]), &[suspeita(Comprimento)]);
    let mut p = aplicar(&c);
    conferir(&mut p);
    let id = id_da_parede(&p);
    let fim = p.obter(id).expect("parede").fim;
    p.transacao("esticar", |tx| {
        tx.alterar(id, |w| w.fim = PontoPlanta::novo(4500.0, 0.0))
    })
    .expect("esticar");
    let previa = c.comparar(&p);
    assert_eq!(
        previa.mudam.get(&TipoObjeto::Parede),
        Some(&1),
        "a prévia avisa"
    );
    trazer(&mut p, &c);
    assert_eq!(p.obter(id).expect("parede").fim, fim);
    let esperado = [ETIQUETA_VEIO_DO_REVIT, Comprimento.etiqueta()];
    assert_eq!(etiquetas_da_parede(&p), esperado);
}

// ---------------------------------------------------------------- importado de IFC antes

/// O mesmo projeto importado do IFC e depois do `.rvt`: a prévia diz quantos objetos do IFC mudam. Os que ficam
/// iguais não contam, e entre dois arquivos do Revit, ou dois IFC, é zero.
#[test]
fn a_previa_conta_os_que_vieram_de_ifc() {
    let sem_a_faixa = OpcoesDoRevit {
        pe_direito_na_faixa: false,
        ..OpcoesDoRevit::ligadas()
    };
    let outra = reta().em(0.0, 5000.0, 0.0);
    let mais_alta = ParedeTeste {
        altura: 3000.0,
        ..reta()
    };
    let primeira = texto(&[reta(), outra.clone(), em_l().em(0.0, 9000.0, 0.0)]);
    let segunda = texto(&[mais_alta, outra, reta().em(0.0, 9000.0, 0.0)]);
    let do_rvt = |ifc: &String| converter_com(ifc.clone(), sem_a_faixa, &[]);

    let de_ifc = aplicar(&comum_(primeira.clone()));
    let previa = do_rvt(&segunda).comparar(&de_ifc);
    // A que ficou mais alta e a que era malha.
    assert_eq!(previa.mudam.get(&TipoObjeto::Parede), Some(&2));
    assert_eq!(previa.vieram_de_ifc, 2);
    assert_eq!(comum_(segunda.clone()).comparar(&de_ifc).vieram_de_ifc, 0);
    let do_revit = aplicar(&do_rvt(&primeira));
    let previa = do_rvt(&segunda).comparar(&do_revit);
    assert_eq!((previa.total_mudam(), previa.vieram_de_ifc), (2, 0));

    let mut p = de_ifc;
    trazer(&mut p, &do_rvt(&segunda));
    assert_eq!((p.paredes().len(), p.malhas().len()), (3, 0));
}

/// O que veio de IFC e o `.rvt` muda passa a ser do Revit: ganha a origem e as suspeitas, em todos os tipos. O que o
/// `.rvt` não muda fica como está.
#[test]
fn o_que_veio_de_ifc_e_o_rvt_muda_ganha_a_origem_e_as_suspeitas() {
    use leitor_ifc::ObjetoAConferir;
    use modelo::IdQualquer;

    let (ifc, _, _, _) = comum::exportar_exemplo(0);
    let mut de_ifc = comum_(String::from_utf8(ifc).expect("texto"));
    let nivel = de_ifc.niveis[0].0;
    let reto = |x: f64, y: f64| PontoPlanta::novo(x, y);
    for i in 0..2 {
        de_ifc.pilares.push((
            Id::novo(),
            modelo::Pilar {
                nome: "P".into(),
                nivel,
                ambiente: None,
                material: None,
                perfil: modelo::PerfilPilar::Circular {
                    centro: reto(500.0 * f64::from(i), 500.0),
                    raio: 150.0,
                },
                elevacao_base: 0.0,
                altura: 2700.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            },
        ));
        de_ifc.vigas.push((
            Id::novo(),
            modelo::Viga {
                nome: "V".into(),
                nivel,
                ambiente: None,
                material: None,
                inicio: reto(0.0, 0.0),
                fim: reto(3000.0, 0.0),
                largura: 150.0,
                altura: 400.0,
                elevacao_base: 2300.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            },
        ));
        de_ifc.lajes.push((
            Id::novo(),
            modelo::Laje {
                nome: "L".into(),
                nivel,
                ambiente: None,
                material: None,
                contorno: vec![
                    reto(0.0, 0.0),
                    reto(3000.0, 0.0),
                    reto(3000.0, 3000.0),
                    reto(0.0, 3000.0),
                ],
                aberturas: Vec::new(),
                elevacao_topo: 0.0,
                espessura: 120.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            },
        ));
    }
    let mut p = aplicar(&de_ifc);
    assert_eq!(p.etiquetas().len(), 0);

    // O `.rvt` muda o primeiro de cada tipo e tem suspeita de todos.
    let mut rvt = de_ifc.clone();
    rvt.veio_do_revit = true;
    rvt.niveis[0].1.nome.push_str(" novo");
    rvt.comodos[0].1.nome.push_str(" novo");
    rvt.paredes[0].1.altura += 10.0;
    rvt.aberturas[0].1.largura -= 10.0;
    rvt.pisos[0].1.contorno = match rvt.pisos[0].1.contorno {
        None => Some(
            rvt.comodos
                .iter()
                .find(|(id, _)| *id == rvt.pisos[0].1.comodo)
                .expect("cômodo do piso")
                .1
                .contorno
                .clone(),
        ),
        Some(_) => None,
    };
    rvt.forros[0].1.altura -= 1.0;
    rvt.pilares[0].1.altura += 10.0;
    rvt.vigas[0].1.altura += 10.0;
    rvt.lajes[0].1.espessura += 10.0;
    rvt.referencias[0].posicao.translacao[0] += 10.0;
    rvt.ambientes[0].1.nivel = match rvt.ambientes[0].1.nivel {
        Some(n) if n == rvt.niveis[1].0 => Some(nivel),
        _ => Some(rvt.niveis[1].0),
    };
    let mut mudados: Vec<Uuid> = Vec::new();
    macro_rules! tabelas {
        ($($t:ident),*) => {$(
            mudados.push(rvt.$t[0].0.uuid());
            for (id, _) in &rvt.$t {
                rvt.a_conferir.push(ObjetoAConferir { objeto: IdQualquer::de(*id), motivo: SemDesenhoSalvo });
            }
        )*};
    }
    tabelas!(
        niveis, ambientes, comodos, paredes, aberturas, pisos, forros, pilares, vigas, lajes
    );
    mudados.push(rvt.referencias[0].id.uuid());
    for r in &rvt.referencias {
        rvt.a_conferir.push(ObjetoAConferir {
            objeto: IdQualquer::de(r.id),
            motivo: SemDesenhoSalvo,
        });
    }

    let previa = rvt.comparar(&p);
    assert_eq!(previa.vieram_de_ifc, previa.total_mudam(), "{previa:?}");
    assert_eq!(previa.mudam.len(), 11, "todos os tipos: {previa:?}");
    trazer(&mut p, &rvt);
    let mut iguais = 0;
    macro_rules! conferir {
        ($($t:ident),*) => {$(
            for (id, o) in p.$t().iter() {
                let mut marcas = nomes(&p, &o.etiquetas);
                marcas.sort_unstable();
                if mudados.contains(&id.uuid()) {
                    assert_eq!(marcas, [SemDesenhoSalvo.etiqueta(), ETIQUETA_VEIO_DO_REVIT], stringify!($t));
                } else {
                    iguais += 1;
                    assert!(marcas.is_empty(), "{}: {marcas:?}", stringify!($t));
                }
            }
        )*};
    }
    conferir!(
        niveis, ambientes, comodos, paredes, aberturas, pisos, forros, pilares, vigas, lajes,
        malhas
    );
    assert!(iguais >= 11, "sobra o que não mudou: {iguais}");

    // Dali em diante a marca é da pessoa, e o objeto já não conta como vindo de IFC.
    rvt.pilares[0].1.altura += 10.0;
    assert_eq!(rvt.comparar(&p).vieram_de_ifc, 0);
}

/// A porta e a tomada que a pessoa pôs na parede mudam com a linha de referência, mas não vieram de IFC nem do Revit.
#[test]
fn o_que_a_pessoa_pos_na_parede_nao_vira_do_revit() {
    let com = |y0: f64, y1: f64, origem: f64| {
        texto(&[ParedeTeste::caixa(0.0, 4000.0, y0, y1)
            .com_uso(Uso::NaParede("AXIS2"))
            .em(0.0, origem, 0.0)])
    };
    let mut p = aplicar(&comum_(com(0.0, 200.0, 0.0)));
    let parede = id_da_parede(&p);
    let porta = p
        .transacao("porta", |tx| {
            Ok(tx.inserir(Abertura {
                parede,
                tipo: modelo::TipoAbertura::Porta,
                posicao: 1000.0,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(SentidoAbertura {
                    dobradica: LadoPorta::Direita,
                    abre_para_referencia: true,
                }),
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }))
        })
        .expect("porta")
        .0;
    let tomada = com_tomada(&mut p, parede, 3000.0, true);
    let sem_a_faixa = OpcoesDoRevit {
        pe_direito_na_faixa: false,
        ..OpcoesDoRevit::ligadas()
    };
    let outra_face = converter_com(com(-200.0, 0.0, 200.0), sem_a_faixa, &[]);
    let resumo = trazer(&mut p, &outra_face);
    let c = &resumo.comparacao;
    assert_eq!(c.mudam.get(&TipoObjeto::Abertura), Some(&1), "{c:?}");
    assert_eq!(c.mudam.get(&TipoObjeto::Ponto), Some(&1), "{c:?}");
    assert_eq!(c.vieram_de_ifc, 1, "{c:?}");
    assert!(p.obter(porta).expect("porta").etiquetas.is_empty());
    assert!(p.obter(tomada).expect("tomada").etiquetas.is_empty());
}

/// O nativo no lugar de uma malha recebe as marcas do Revit: o objeto é novo, e ninguém o conferiu.
#[test]
fn o_nativo_no_lugar_da_malha_ganha_as_suspeitas_dele() {
    let suspeitas = [suspeita(Comprimento), suspeita(FormaEmCaixa)];
    let nativa = do_revit(texto(&[reta()]), &suspeitas);
    // De IFC: tudo é novo. Do Revit: a de caixa era da malha, e a pessoa a tirou.
    let com_caixa = [
        ETIQUETA_VEIO_DO_REVIT,
        FormaEmCaixa.etiqueta(),
        Comprimento.etiqueta(),
    ];
    let mut p = aplicar(&comum_(texto(&[em_l()])));
    trazer(&mut p, &nativa);
    assert_eq!(etiquetas_da_parede(&p), com_caixa);
    let mut p = aplicar(&do_revit(texto(&[em_l()]), &[]));
    trazer(&mut p, &nativa);
    assert_eq!(etiquetas_da_parede(&p), [com_caixa[0], com_caixa[2]]);
}

// -------------------------------------------------------------------------- .glb

/// Duas malhas iguais dividem o .glb: quando uma vira nativa, ele fica para a outra. E o de uma malha que mudou sai.
#[test]
fn o_glb_fica_enquanto_alguma_malha_o_usa() {
    let igual = |y: f64| em_l().em(0.0, y, 0.0);
    let mut p = aplicar(&comum_(texto(&[igual(0.0), igual(5000.0)])));
    assert_eq!((p.malhas().len(), p.recursos().len()), (2, 1));
    trazer(&mut p, &comum_(texto(&[reta(), igual(5000.0)])));
    assert_eq!((p.malhas().len(), p.recursos().len()), (1, 1));
    let antigo = p.recursos().iter().next().expect("glb").0;
    let maior = ParedeTeste {
        altura: 3500.0,
        ..igual(5000.0)
    };
    trazer(&mut p, &comum_(texto(&[reta(), maior])));
    assert_eq!((p.malhas().len(), p.recursos().len()), (1, 1));
    assert!(p.obter(antigo).is_none(), "o de antes não sobra");
    trazer(
        &mut p,
        &comum_(texto(&[reta(), reta().em(0.0, 5000.0, 0.0)])),
    );
    assert_eq!((p.malhas().len(), p.recursos().len()), (0, 0));
}

/// A malha que o programa corrigiu guarda também o .glb original (`recurso_original`). Se ela muda no arquivo, saem
/// os dois.
#[test]
fn o_glb_original_da_malha_que_mudou_tambem_sai() {
    let mut p = aplicar(&comum_(texto(&[em_l()])));
    let malha = p.malhas().iter().next().expect("malha").0;
    p.transacao("corrigir", |tx| {
        let corrigido = tx.inserir(Recurso {
            hash: "corrigido".into(),
            extensao: "glb".into(),
            nome_original: "x.glb".into(),
        });
        tx.alterar(malha, |m| {
            m.recurso_original = Some(m.recurso);
            m.recurso = corrigido;
        })
    })
    .expect("corrigir");
    let maior = ParedeTeste {
        altura: 3500.0,
        ..em_l()
    };
    trazer(&mut p, &comum_(texto(&[maior])));
    assert_eq!((p.malhas().len(), p.recursos().len()), (1, 1));
}

/// O que a aplicação vai avisar sai antes, na prévia: a malha que sai, o nativo que fica e o pé-direito mantido. Também
/// quando o projeto vai recusar a importação.
#[test]
fn a_previa_traz_os_avisos_da_aplicacao() {
    let codigos = |c: &Conversao, p: &Projeto| -> Vec<&'static str> {
        c.comparar(p).avisos.iter().map(|a| a.codigo).collect()
    };
    let (nativa, malha) = (comum_(texto(&[reta()])), comum_(texto(&[em_l()])));
    assert_eq!(codigos(&nativa, &Projeto::novo("vazio")), [""; 0]);
    assert_eq!(codigos(&nativa, &aplicar(&nativa)), [""; 0]);
    assert_eq!(codigos(&nativa, &aplicar(&malha)), ["IR025"]);
    assert_eq!(codigos(&malha, &aplicar(&nativa)), ["IR028"]);

    let mut p = aplicar(&nativa);
    let ambiente = p.ambientes().iter().next().expect("ambiente").0;
    p.transacao("pé-direito", |tx| {
        tx.alterar(ambiente, |a| a.pe_direito = 2650.0)
    })
    .expect("pé-direito");
    let avisos = nativa.comparar(&p).avisos;
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].codigo, "IR026");
    assert!(avisos[0].texto.contains("2650 mm"), "{avisos:?}");

    let parede = id_da_parede(&p);
    com_tomada(&mut p, parede, 3800.0, true);
    let curta = ParedeTeste::caixa(0.0, 3000.0, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"));
    let previa = comum_(texto(&[curta])).comparar(&p);
    assert!(previa.recusa.is_some());
    assert_eq!(previa.avisos, avisos, "com a recusa também");
}

/// A parede encurtou no arquivo, e a tomada da pessoa ficou para fora dela: o projeto recusa a importação inteira, e a
/// prévia diz isso antes.
#[test]
fn a_previa_diz_quando_o_projeto_vai_recusar_a_importacao() {
    let mut p = aplicar(&comum_(texto(&[reta()])));
    let parede = id_da_parede(&p);
    com_tomada(&mut p, parede, 3800.0, true);
    let curta = ParedeTeste::caixa(0.0, 3000.0, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"));
    let c = comum_(texto(&[curta]));
    let antes = p.clone();
    let previa = c.comparar(&p);
    let erro = p
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut |b, n| comum::registrar_em_memoria(b, n))
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect_err("a tomada fica fora da parede");
    assert_eq!(previa.recusa, Some(erro.to_string()));
    assert_eq!(p, antes);
}

// ---------------------------------------------- piso e forro: o acabamento e a espessura do projeto (IR038 e IR039)

/// Um piso ou um forro com corpo no cômodo de `com_comodo(0.0, 3000.0)`, de 2.600 mm. `nome` é o nome do revestimento
/// no arquivo (sem material, é o acabamento de reserva); `espessura` `None` é sem corpo; `altura` é a face de baixo (no
/// piso, 0); `largura` é a do contorno (3.000 mm é o do cômodo, que não entra como contorno próprio).
#[derive(Clone, Copy)]
struct Revestimento {
    nome: &'static str,
    material: Option<&'static str>,
    espessura: Option<f64>,
    altura: f64,
    largura: f64,
}

/// O piso que o arquivo traz: Porcelanato, 20 mm.
const PISO_DO_ARQUIVO: Revestimento = Revestimento {
    nome: "Piso Sala",
    material: Some("Porcelanato"),
    espessura: Some(20.0),
    altura: 0.0,
    largura: 3000.0,
};

/// O forro que o arquivo traz: gesso, 20 mm, com a face de baixo em 2.300 mm.
const FORRO_DO_ARQUIVO: Revestimento = Revestimento {
    nome: "Forro Sala",
    material: Some("Gesso"),
    espessura: Some(20.0),
    altura: 2300.0,
    largura: 3000.0,
};

/// As linhas de IFC de um piso (`forro` falso) ou de um forro, com os Ids de `base` a `base + 15`. `tag` ("Piso" ou
/// "Forro") faz os GlobalIds, que são os mesmos em toda importação do mesmo revestimento.
fn revestimento_ifc(tag: &str, forro: bool, r: Revestimento, base: u32) -> String {
    let b = base;
    let predefinido = if forro { "CEILING" } else { "FLOORING" };
    let l = r.largura;
    let guid = |s: &str| format!("{s:0<22}");
    let mut linhas = vec![
        format!("#{b}=IFCCARTESIANPOINT((0.,0.,{:.3}));", r.altura),
        format!("#{}=IFCAXIS2PLACEMENT3D(#{b},$,$);", b + 1),
        format!("#{}=IFCLOCALPLACEMENT(#9,#{});", b + 2, b + 1),
        format!("#{}=IFCCARTESIANPOINT((0.,0.));", b + 3),
        format!("#{}=IFCCARTESIANPOINT(({l:.3},0.));", b + 4),
        format!("#{}=IFCCARTESIANPOINT(({l:.3},4000.));", b + 5),
        format!("#{}=IFCCARTESIANPOINT((0.,4000.));", b + 6),
        format!(
            "#{}=IFCPOLYLINE((#{},#{},#{},#{},#{}));",
            b + 7,
            b + 3,
            b + 4,
            b + 5,
            b + 6,
            b + 3
        ),
        format!(
            "#{}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{});",
            b + 8,
            b + 7
        ),
    ];
    let representacao = match r.espessura {
        Some(e) => {
            linhas.push(format!(
                "#{}=IFCEXTRUDEDAREASOLID(#{},#5,#7,{e:.3});",
                b + 9,
                b + 8
            ));
            linhas.push(format!(
                "#{}=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#{}));",
                b + 10,
                b + 9
            ));
            linhas.push(format!(
                "#{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));",
                b + 11,
                b + 10
            ));
            format!("#{}", b + 11)
        }
        None => "$".to_string(),
    };
    linhas.push(format!(
        "#{}=IFCCOVERING('{}',$,'{}',$,$,#{},{representacao},$,.{predefinido}.);",
        b + 12,
        guid(&format!("1{tag}DeTeste")),
        r.nome,
        b + 2
    ));
    linhas.push(format!(
        "#{}=IFCRELCOVERSSPACES('{}',$,$,$,#812,(#{}));",
        b + 13,
        guid(&format!("1Cobre{tag}")),
        b + 12
    ));
    if let Some(m) = r.material {
        linhas.push(format!("#{}=IFCMATERIAL('{m}',$,$);", b + 14));
        linhas.push(format!(
            "#{}=IFCRELASSOCIATESMATERIAL('{}',$,$,$,(#{}),#{});",
            b + 15,
            guid(&format!("1Mat{tag}")),
            b + 12,
            b + 14
        ));
    }
    let mut texto = linhas.join("\n");
    texto.push('\n');
    texto
}

/// O IFC de `com_comodo(0.0, 3000.0)` com um piso e um forro no cômodo (Ids de piso a partir de #820 e de forro, #840).
fn com_piso_e_forro(piso: Revestimento, forro: Revestimento) -> String {
    let linhas = format!(
        "{}{}",
        revestimento_ifc("Piso", false, piso, 820),
        revestimento_ifc("Forro", true, forro, 840)
    );
    trocar(
        com_comodo(0.0, 3000.0),
        "#11=IFCRELCONTAINED",
        &format!("{linhas}#11=IFCRELCONTAINED"),
    )
}

/// Como `com_piso_e_forro`, com o cômodo de `altura` mm (o de `com_comodo` é de 2.600 mm).
fn com_altura_do_comodo(ifc: String, altura: f64) -> String {
    trocar(
        ifc,
        "#809=IFCEXTRUDEDAREASOLID(#808,#5,#7,2600.);",
        &format!("#809=IFCEXTRUDEDAREASOLID(#808,#5,#7,{altura:.3});"),
    )
}

/// O piso e o forro do projeto (o cômodo da seção tem um de cada).
fn piso_e_forro(p: &Projeto) -> (Id<Piso>, Id<Forro>) {
    let piso = p.pisos().iter().map(|(id, _)| id).next().expect("um piso");
    let forro = p
        .forros()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("um forro");
    (piso, forro)
}

/// Digita, como a pessoa faz na tela, o acabamento e a espessura do piso e do forro do projeto.
fn digitar(p: &mut Projeto, piso: (&str, f64), forro: (&str, f64)) {
    let (id_piso, id_forro) = piso_e_forro(p);
    p.transacao("digitar", |tx| {
        tx.alterar(id_piso, |x| {
            x.acabamento = piso.0.to_owned();
            x.espessura = piso.1;
        })?;
        tx.alterar(id_forro, |x| {
            x.acabamento = forro.0.to_owned();
            x.espessura = forro.1;
        })
    })
    .expect("digitar");
}

/// Os avisos de um código (IR026, IR038, IR039...) de uma comparação ou de uma aplicação, pelo texto.
fn avisos_de(avisos: &[leitor_ifc::AvisoIfc], codigo: &str) -> Vec<String> {
    avisos
        .iter()
        .filter(|a| a.codigo == codigo)
        .map(|a| a.texto.clone())
        .collect()
}

/// Os pés-direitos gravados nos cômodos do projeto (um, na seção).
fn pes_direitos_dos_comodos(p: &Projeto) -> Vec<Option<f64>> {
    p.comodos().iter().map(|(_, c)| c.pe_direito).collect()
}

/// 1: o arquivo que não mudou, depois de o programa ter o acabamento e a espessura digitados, não muda nada.
#[test]
fn mesmo_arquivo_depois_de_digitar_piso_e_forro_nao_muda_nada() {
    let c = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
    assert!(c.comparar(&p).nada_a_aplicar(), "{:?}", c.comparar(&p));
    trazer(&mut p, &c);
    let (id_piso, id_forro) = piso_e_forro(&p);
    let piso = p.pisos().obter(id_piso).expect("piso");
    let forro = p.forros().obter(id_forro).expect("forro");
    assert_eq!(
        (piso.acabamento.as_str(), piso.espessura),
        ("Porcelanato 90x90", 35.0)
    );
    assert_eq!(
        (forro.acabamento.as_str(), forro.espessura),
        ("Gesso liso", 35.0)
    );
}

/// Um revestimento do arquivo sem material: o acabamento que ele dá é o nome (o de reserva).
fn sem_material(r: Revestimento) -> Revestimento {
    Revestimento {
        material: None,
        ..r
    }
}

/// Confere o acabamento e a espessura do piso e do forro do projeto.
fn confere(p: &Projeto, piso: (&str, f64), forro: (&str, f64)) {
    let (id_piso, id_forro) = piso_e_forro(p);
    let do_piso = p.pisos().obter(id_piso).expect("piso");
    assert_eq!((do_piso.acabamento.as_str(), do_piso.espessura), piso);
    let do_forro = p.forros().obter(id_forro).expect("forro");
    assert_eq!((do_forro.acabamento.as_str(), do_forro.espessura), forro);
}

/// 2: a primeira importação traz outro material e outra espessura; a pessoa digita; o arquivo novo traz outros dois:
/// ficam os do projeto, com um aviso para cada campo.
#[test]
fn arquivo_com_outro_acabamento_e_outra_espessura_fica_o_do_projeto() {
    let antes = comum_(com_piso_e_forro(
        Revestimento {
            material: Some("Cerâmica"),
            espessura: Some(10.0),
            ..PISO_DO_ARQUIVO
        },
        Revestimento {
            material: Some("PVC"),
            espessura: Some(10.0),
            ..FORRO_DO_ARQUIVO
        },
    ));
    let mut p = aplicar(&antes);
    digitar(&mut p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
    let piso_arq = Revestimento {
        material: Some("Vinílico"),
        ..PISO_DO_ARQUIVO
    };
    let forro_arq = Revestimento {
        material: Some("Gesso"),
        ..FORRO_DO_ARQUIVO
    };
    let c = comum_(com_piso_e_forro(piso_arq, forro_arq));
    let resumo = trazer(&mut p, &c);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR038"),
        vec![
            "o acabamento do piso no arquivo (\"Vinílico\") difere do projeto (\"Porcelanato 90x90\"): mantido o do projeto"
                .to_string(),
            "a espessura do piso no arquivo (20 mm) difere do projeto (35 mm): mantida a do projeto"
                .to_string(),
            "o acabamento do forro no arquivo (\"Gesso\") difere do projeto (\"Gesso liso\"): mantido o do projeto"
                .to_string(),
            "a espessura do forro no arquivo (20 mm) difere do projeto (35 mm): mantida a do projeto"
                .to_string(),
        ]
    );
    assert!(
        avisos_de(&resumo.avisos, "IR039").is_empty(),
        "{:?}",
        resumo.avisos
    );
    assert!(
        resumo
            .avisos
            .iter()
            .filter(|a| a.codigo == "IR038")
            .all(|a| a.nome.as_deref() == Some("Sala") && a.global_id.is_none()),
        "{:?}",
        resumo.avisos
    );
    confere(&p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
}

/// 3: o arquivo só tem o nome do piso e do forro: o acabamento digitado fica, com o aviso IR038 (o arquivo diz outro
/// texto, que é só o nome do elemento). A espessura é a mesma: não avisa.
#[test]
fn arquivo_so_com_o_nome_nao_tira_o_acabamento_digitado() {
    let c = comum_(com_piso_e_forro(
        sem_material(PISO_DO_ARQUIVO),
        sem_material(FORRO_DO_ARQUIVO),
    ));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 20.0), ("Gesso liso", 20.0));
    let resumo = trazer(&mut p, &c);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR038"),
        vec![
            "o acabamento do piso no arquivo (\"Piso Sala\") difere do projeto (\"Porcelanato 90x90\"): mantido o do projeto"
                .to_string(),
            "o acabamento do forro no arquivo (\"Forro Sala\") difere do projeto (\"Gesso liso\"): mantido o do projeto"
                .to_string(),
        ]
    );
    confere(&p, ("Porcelanato 90x90", 20.0), ("Gesso liso", 20.0));
}

/// 4: ninguém digitou o acabamento (é o nome do elemento), e o arquivo novo traz material: entra o do material, com o
/// aviso IR039 (o arquivo diz outro acabamento, que não é só o nome). A espessura é a mesma: não avisa.
#[test]
fn acabamento_que_ninguem_digitou_entra_o_do_material_do_arquivo() {
    let antes = comum_(com_piso_e_forro(
        sem_material(PISO_DO_ARQUIVO),
        sem_material(FORRO_DO_ARQUIVO),
    ));
    let mut p = aplicar(&antes);
    let depois = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO));
    let resumo = trazer(&mut p, &depois);
    assert!(
        avisos_de(&resumo.avisos, "IR038").is_empty(),
        "{:?}",
        resumo.avisos
    );
    assert_eq!(
        avisos_de(&resumo.avisos, "IR039"),
        vec![
            "o acabamento do piso era \"Piso Sala\" e passou a \"Porcelanato\", como no arquivo"
                .to_string(),
            "o acabamento do forro era \"Forro Sala\" e passou a \"Gesso\", como no arquivo"
                .to_string(),
        ]
    );
    confere(&p, ("Porcelanato", 20.0), ("Gesso", 20.0));
}

/// 5: o forro muda de altura e de contorno no arquivo: a altura nova entra; a espessura e o acabamento digitados ficam.
#[test]
fn forro_que_muda_de_altura_e_contorno_mantem_o_que_a_pessoa_digitou() {
    let c = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 20.0), ("Gesso liso", 35.0));
    let forro_novo = Revestimento {
        altura: 2100.0,
        largura: 2000.0,
        ..FORRO_DO_ARQUIVO
    };
    let c2 = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, forro_novo));
    let resumo = trazer(&mut p, &c2);
    assert!(
        !avisos_de(&resumo.avisos, "IR038")
            .iter()
            .any(|t| t.contains("não cabe")),
        "{:?}",
        resumo.avisos
    );
    let (_, id_forro) = piso_e_forro(&p);
    let forro = p.forros().obter(id_forro).expect("forro");
    assert_eq!(forro.altura, 2100.0);
    assert_eq!(forro.espessura, 35.0);
    assert_eq!(forro.acabamento, "Gesso liso");
}

/// 6: a espessura do forro digitada deixa de caber na altura nova do arquivo: fica a do arquivo, com o aviso IR039, e a
/// importação não é recusada. Com a soma exatamente igual ao pé-direito (2.300 + 300 = 2.600), ela cabe e fica. Com a
/// folga de 0,1 mm, a espessura é cortada para caber (2.300,05 + 299,95 = 2.600) e não há aviso.
#[test]
fn espessura_do_forro_que_nao_cabe_na_altura_nova_fica_a_do_arquivo() {
    let c = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 300.0));
    let igual = trazer(&mut p, &c);
    assert!(
        avisos_de(&igual.avisos, "IR038").contains(
            &"a espessura do forro no arquivo (20 mm) difere do projeto (300 mm): mantida a do projeto"
                .to_string()
        ),
        "{:?}",
        igual.avisos
    );
    confere(&p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 300.0));

    let c2 = comum_(com_piso_e_forro(
        PISO_DO_ARQUIVO,
        Revestimento {
            altura: 2301.0,
            ..FORRO_DO_ARQUIVO
        },
    ));
    assert_eq!(c2.comparar(&p).recusa, None);
    let resumo = trazer(&mut p, &c2);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR039"),
        vec![
            "a espessura do forro no projeto (300 mm) não cabe no pé-direito do cômodo (2600 mm) com a altura do arquivo (2301 mm; no projeto era 2300 mm): ficou a do arquivo (20 mm)"
                .to_string()
        ]
    );
    let (_, id_forro) = piso_e_forro(&p);
    assert_eq!(p.forros().obter(id_forro).expect("forro").espessura, 20.0);

    trazer(&mut p, &c);
    digitar(&mut p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 300.0));
    let folga = comum_(com_piso_e_forro(
        PISO_DO_ARQUIVO,
        Revestimento {
            altura: 2300.05,
            ..FORRO_DO_ARQUIVO
        },
    ));
    let resumo = trazer(&mut p, &folga);
    assert!(
        avisos_de(&resumo.avisos, "IR039").is_empty(),
        "{:?}",
        resumo.avisos
    );
    let (_, id_forro) = piso_e_forro(&p);
    let forro = p.forros().obter(id_forro).expect("forro");
    assert!(
        (forro.espessura - 299.95).abs() < 1e-6,
        "{}",
        forro.espessura
    );
    assert!((forro.altura - 2300.05).abs() < 1e-6, "{}", forro.altura);
}

/// 7: a espessura 0 digitada no piso fica; o arquivo sem corpo (espessura zero) não avisa a espessura.
#[test]
fn espessura_zero_do_piso_digitada_fica_e_arquivo_sem_corpo_nao_avisa() {
    let c = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 0.0), ("Gesso liso", 35.0));
    let resumo = trazer(&mut p, &c);
    assert!(
        avisos_de(&resumo.avisos, "IR038").contains(
            &"a espessura do piso no arquivo (20 mm) difere do projeto (0 mm): mantida a do projeto"
                .to_string()
        ),
        "{:?}",
        resumo.avisos
    );
    confere(&p, ("Porcelanato 90x90", 0.0), ("Gesso liso", 35.0));

    digitar(&mut p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
    let sem_corpo = comum_(com_piso_e_forro(
        Revestimento {
            espessura: None,
            ..PISO_DO_ARQUIVO
        },
        FORRO_DO_ARQUIVO,
    ));
    assert_eq!(sem_corpo.pisos.len(), 1);
    let resumo = trazer(&mut p, &sem_corpo);
    assert!(
        !avisos_de(&resumo.avisos, "IR038")
            .iter()
            .any(|t| t.contains("espessura do piso")),
        "{:?}",
        resumo.avisos
    );
    confere(&p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
}

/// 8: a primeira importação dá o que o arquivo traz; e a conversão só com um nível (`so_niveis`) ainda reconhece o
/// acabamento de reserva dos pisos que ficaram: o acabamento digitado é diferente da reserva, então o aviso IR038 sai,
/// e nada entra nem muda.
#[test]
fn primeira_importacao_e_so_niveis_seguem_o_acabamento_de_reserva() {
    let c = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO));
    let p = aplicar(&c);
    confere(&p, ("Porcelanato", 20.0), ("Gesso", 20.0));

    let c = comum_(com_piso_e_forro(
        sem_material(PISO_DO_ARQUIVO),
        sem_material(FORRO_DO_ARQUIVO),
    ));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 20.0), ("Gesso liso", 20.0));
    let nivel = c.niveis[0].0;
    let so_do_nivel = c.so_niveis(&[nivel]).comparar(&p);
    assert!(so_do_nivel.nada_a_aplicar(), "{so_do_nivel:?}");
    assert_eq!(
        avisos_de(&so_do_nivel.avisos, "IR038"),
        vec![
            "o acabamento do piso no arquivo (\"Piso Sala\") difere do projeto (\"Porcelanato 90x90\"): mantido o do projeto"
                .to_string(),
            "o acabamento do forro no arquivo (\"Forro Sala\") difere do projeto (\"Gesso liso\"): mantido o do projeto"
                .to_string(),
        ]
    );
    assert!(c.so_niveis(&[]).comparar(&p).nada_a_aplicar());
}

/// 9: o caso 1 também com o arquivo do Revit, sem suspeitas: digitado, o mesmo arquivo não muda nada.
#[test]
fn mesmo_arquivo_do_revit_depois_de_digitar_piso_e_forro_nao_muda_nada() {
    let c = do_revit(com_piso_e_forro(PISO_DO_ARQUIVO, FORRO_DO_ARQUIVO), &[]);
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
    assert!(c.comparar(&p).nada_a_aplicar(), "{:?}", c.comparar(&p));
    trazer(&mut p, &c);
    confere(&p, ("Porcelanato 90x90", 35.0), ("Gesso liso", 35.0));
}

/// 10: o acabamento de reserva é o nome do elemento (o arquivo traz "Contrapiso" para um piso de nome "Porcelanato 60x60"),
/// e a pessoa digita o nome do elemento. Não dá para distinguir de quem não digitou: o arquivo entra, com o aviso IR039.
#[test]
fn nome_digitado_igual_ao_da_reserva_entra_o_do_arquivo_com_aviso() {
    let c = comum_(com_piso_e_forro(
        Revestimento {
            nome: "Porcelanato 60x60",
            material: Some("Contrapiso"),
            ..PISO_DO_ARQUIVO
        },
        FORRO_DO_ARQUIVO,
    ));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 60x60", 20.0), ("Gesso", 20.0));
    let resumo = trazer(&mut p, &c);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR039"),
        vec![
            "o acabamento do piso era \"Porcelanato 60x60\" e passou a \"Contrapiso\", como no arquivo".to_string()
        ]
    );
    assert!(
        avisos_de(&resumo.avisos, "IR038").is_empty(),
        "{:?}",
        resumo.avisos
    );
    confere(&p, ("Contrapiso", 20.0), ("Gesso", 20.0));
}

/// 11: o arquivo sem material dá o nome como acabamento. Quando o nome muda no arquivo, e ninguém digitou, o que ficou
/// é o do projeto ("Forro Gesso"), e o aviso IR038 diz que o arquivo traz outro texto.
#[test]
fn nome_que_muda_no_arquivo_sem_digitacao_fica_o_do_projeto() {
    let c = comum_(com_piso_e_forro(
        PISO_DO_ARQUIVO,
        Revestimento {
            nome: "Forro Gesso",
            ..sem_material(FORRO_DO_ARQUIVO)
        },
    ));
    let mut p = aplicar(&c);
    let depois = comum_(com_piso_e_forro(
        PISO_DO_ARQUIVO,
        Revestimento {
            nome: "Forro Madeira",
            ..sem_material(FORRO_DO_ARQUIVO)
        },
    ));
    let resumo = trazer(&mut p, &depois);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR038"),
        vec![
            "o acabamento do forro no arquivo (\"Forro Madeira\") difere do projeto (\"Forro Gesso\"): mantido o do projeto"
                .to_string()
        ]
    );
    confere(&p, ("Porcelanato", 20.0), ("Forro Gesso", 20.0));
}

/// 12: o nome do elemento tem espaço no fim ("Piso Sala "). A tela aparou o acabamento digitado ("Piso Sala"); o arquivo
/// novo traz material: a reserva, aparada, é igual ao projeto, então entra o material, com o aviso IR039 (e a espessura
/// digitada fica, com o IR038).
#[test]
fn nome_com_espaco_no_fim_conta_como_o_nome_aparado() {
    let c = comum_(com_piso_e_forro(
        Revestimento {
            nome: "Piso Sala ",
            ..sem_material(PISO_DO_ARQUIVO)
        },
        FORRO_DO_ARQUIVO,
    ));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Piso Sala", 35.0), ("Gesso", 20.0));
    let depois = comum_(com_piso_e_forro(
        Revestimento {
            nome: "Piso Sala ",
            ..PISO_DO_ARQUIVO
        },
        FORRO_DO_ARQUIVO,
    ));
    let resumo = trazer(&mut p, &depois);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR039"),
        vec![
            "o acabamento do piso era \"Piso Sala\" e passou a \"Porcelanato\", como no arquivo"
                .to_string()
        ]
    );
    assert_eq!(
        avisos_de(&resumo.avisos, "IR038"),
        vec![
            "a espessura do piso no arquivo (20 mm) difere do projeto (35 mm): mantida a do projeto".to_string()
        ]
    );
    confere(&p, ("Porcelanato", 35.0), ("Gesso", 20.0));
}

/// 13: o forro do arquivo tem 2.250 + 150 mm e a pessoa digita 50 mm. Depois da importação, o pé-direito do cômodo é
/// o do arquivo, 2.400 mm: a espessura digitada fica (50), o cômodo não ganha pé-direito próprio além desse, e não sai
/// o IR026 de "não cabe".
#[test]
fn forro_que_a_pessoa_afinou_cabe_no_pe_direito_do_arquivo_sem_mexer_no_comodo() {
    let forro_150 = Revestimento {
        altura: 2250.0,
        espessura: Some(150.0),
        ..FORRO_DO_ARQUIVO
    };
    let c = comum_(com_piso_e_forro(PISO_DO_ARQUIVO, forro_150));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 20.0), ("Gesso", 50.0));
    let c2 = comum_(com_altura_do_comodo(
        com_piso_e_forro(PISO_DO_ARQUIVO, forro_150),
        2400.0,
    ));
    let resumo = trazer(&mut p, &c2);
    assert!(
        avisos_de(&resumo.avisos, "IR026").is_empty(),
        "{:?}",
        resumo.avisos
    );
    let (_, id_forro) = piso_e_forro(&p);
    let forro = p.forros().obter(id_forro).expect("forro");
    assert_eq!((forro.altura, forro.espessura), (2250.0, 50.0));
    assert_eq!(pes_direitos_dos_comodos(&p), vec![Some(2400.0)]);
}

/// 14: o pavimento baixa de 2.800 para 2.500 mm no arquivo, e a pessoa tinha digitado 150 mm no forro (que cabe nos
/// 2.800). A espessura digitada fica, e o cômodo fica com 2.800 mm próprios, com o aviso IR026.
#[test]
fn forro_digitado_que_cabia_no_pe_direito_antigo_fica_e_o_comodo_guarda_o_que_cabe() {
    let forro_20 = Revestimento {
        altura: 2400.0,
        espessura: Some(20.0),
        ..FORRO_DO_ARQUIVO
    };
    let c = comum_(com_altura_do_comodo(
        com_piso_e_forro(PISO_DO_ARQUIVO, forro_20),
        2800.0,
    ));
    let mut p = aplicar(&c);
    digitar(&mut p, ("Porcelanato 90x90", 20.0), ("Gesso", 150.0));
    let c2 = comum_(com_altura_do_comodo(
        com_piso_e_forro(PISO_DO_ARQUIVO, forro_20),
        2500.0,
    ));
    let resumo = trazer(&mut p, &c2);
    assert_eq!(
        avisos_de(&resumo.avisos, "IR026"),
        vec![
            "o forro ou um ponto do cômodo não cabe no pé-direito de 2500 mm: o cômodo ficou com 2800 mm".to_string()
        ]
    );
    let (_, id_forro) = piso_e_forro(&p);
    let forro = p.forros().obter(id_forro).expect("forro");
    assert_eq!((forro.altura, forro.espessura), (2400.0, 150.0));
    assert_eq!(pes_direitos_dos_comodos(&p), vec![Some(2800.0)]);
}
