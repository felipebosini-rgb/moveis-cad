//! Inserir um móvel mais largo que a chapa como módulos (contrato W1): a oferta, a inserção e o
//! passo de desfazer. Os ajudantes são os de `tests/movel.rs`.

use catalogo::CatalogoDaEmpresa;
use editor::{ErroEdicao, Item, OfertaDeInsercao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    AparenciaMaterial, Chapa, Id, Material, Medida, Movel, OrigemAcervo, OrigemUsinagem, Projeto,
    TipoMaterial, Usinagem,
};
use vista3d::ReferenciaObjeto;

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

/// A chapa de um material do acervo que não está instalado (sem imagens na sessão).
fn chapa_do_acervo(codigo: &str) -> Material {
    Material {
        nome: "Carvalho de teste".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: None,
        textura: None,
        aparencia: Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: "ambientcg/Carv".into(),
                revisao: 1,
                licenca: "CC0-1.0".into(),
            }),
            tamanho_mm: Some([2750.0, 1850.0]),
            ..AparenciaMaterial::default()
        }),
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: modelo::RegraFuracao) -> modelo::ItemFerragem {
    modelo::ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", modelo::RegraFuracao::minifix()),
            item("CAVILHA", modelo::RegraFuracao::cavilha()),
            item("SUPORTE", modelo::RegraFuracao::suporte_prateleira()),
            item("DOB-35", modelo::RegraFuracao::dobradica_caneco()),
            item("PUX-128", modelo::RegraFuracao::puxador()),
            item("COR-45", modelo::RegraFuracao::corredica_telescopica()),
            item("PIS-80", modelo::RegraFuracao::pistao()),
            item("TRILHO-2", modelo::RegraFuracao::trilho()),
            item("ROLDANA", modelo::RegraFuracao::sem_usinagem()),
            item("LIGACAO", modelo::RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", modelo::RegraFuracao::carrossel()),
            item("CANTO-MAGICO", modelo::RegraFuracao::canto_magico()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

/// O catálogo com o carvalho do acervo (sem imagem instalada) como material da caixa.
fn catalogo_com_acervo() -> CatalogoDaEmpresa {
    let mut c = catalogo();
    c.materiais.push(chapa_do_acervo("CARV"));
    c
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: Some("TRILHO-2".into()),
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// O catálogo de teste com uma chapa de fundo menor que a da caixa (2440 × 1220).
fn catalogo_com_fundo_pequeno() -> CatalogoDaEmpresa {
    let mut c = catalogo();
    let mut fundo = chapa("MDF-F", "Fundo 2440", 6, false);
    if let TipoMaterial::Chapa {
        comprimento,
        largura,
        ..
    } = &mut fundo.tipo
    {
        *comprimento = Medida::de_decimos(24400);
        *largura = Medida::de_decimos(12200);
    }
    c.materiais.push(fundo);
    c
}

/// O catálogo com refilo de 10 mm em cada borda da chapa da caixa.
fn catalogo_com_refilo() -> CatalogoDaEmpresa {
    let mut c = catalogo();
    for m in &mut c.materiais {
        if let TipoMaterial::Chapa { refilo, .. } = &mut m.tipo
            && m.codigo == "MDF-B18"
        {
            *refilo = Medida::de_decimos(100);
        }
    }
    c
}

/// O pedido com a largura de A (a primeira) e as demais medidas em `None`.
fn com_largura(p: &PedidoDeInsercao, largura: Option<Medida>) -> PedidoDeInsercao {
    let mut q = p.clone();
    q.larguras[0] = largura;
    q
}

/// Milímetros inteiros como `Medida` (a conta de décimos, como em `tests/movel.rs`).
fn mm(v: i32) -> Option<Medida> {
    Some(Medida::de_decimos(v * 10))
}

fn medida_mm(v: i32) -> Medida {
    Medida::de_decimos(v * 10)
}

/// A oferta que existe para o pedido (o teste falha se ela for `None` ou `Err`).
fn oferta_de(
    s: &Sessao,
    p: &PedidoDeInsercao,
    c: &CatalogoDaEmpresa,
    medidas: [Option<Medida>; 2],
) -> OfertaDeInsercao {
    s.oferta_de_insercao(p, c, medidas)
        .expect("a oferta não deve falhar")
        .expect("deveria haver oferta")
}

/// A inserção de hoje (`inserir_movel_com_medidas`) numa sessão nova.
fn hoje(
    p: &PedidoDeInsercao,
    c: &CatalogoDaEmpresa,
    medidas: [Option<Medida>; 2],
) -> Result<Id<Movel>, ErroEdicao> {
    Sessao::nova()
        .inserir_movel_com_medidas(p, c, medidas)
        .map(|(id, _)| id)
}

fn parametros(s: &Sessao, m: Id<Movel>) -> (f64, f64, f64) {
    let p = s.parametros_do_movel(m).expect("móvel existe");
    (p.largura.mm(), p.altura.mm(), p.profundidade.mm())
}

fn x_do_movel(s: &Sessao, m: Id<Movel>) -> f64 {
    s.projeto()
        .obter(m)
        .expect("móvel existe")
        .posicao
        .translacao[0]
}

fn proximo_numero_peca(s: &Sessao, m: Id<Movel>) -> u32 {
    s.projeto()
        .obter(m)
        .expect("móvel existe")
        .proximo_numero_peca
}

/// A lateral à vista de fábrica do primeiro trecho (esquerda, direita).
fn lateral(s: &Sessao, m: Id<Movel>) -> [bool; 2] {
    s.projeto()
        .obter(m)
        .and_then(|mv| mv.receita.as_ref())
        .expect("móvel com receita")
        .trechos[0]
        .caixa
        .lateral_a_vista
}

/// Confere que a cena da obra mostra chapas de cada um dos móveis.
fn cena_tem_chapas_de(s: &mut Sessao, ids: &[Id<Movel>]) {
    let cena = s.cena();
    for m in ids {
        assert!(
            cena.objetos.iter().any(|o| matches!(
                o.referencia,
                ReferenciaObjeto::Chapa { movel, .. } if movel == *m
            )),
            "a cena não mostra as chapas do módulo"
        );
    }
}

#[test]
fn balcao_de_3000_oferece_de_2_a_8_modulos_com_aviso_a_partir_de_3() {
    let c = catalogo();
    let s = Sessao::nova();
    let antes = s.projeto().clone();
    let o = oferta_de(
        &s,
        &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
        &c,
        [None; 2],
    );
    assert_eq!(o.total, medida_mm(3000));
    assert_eq!(o.limite, "da chapa (2750 × 1850 mm)");
    assert_eq!((o.minimo, o.maximo), (2, 8));
    assert_eq!(o.sem_aviso, Some(3));
    assert_eq!(o.cada_ate, None);
    assert!(o.com_porta && o.com_prateleira);
    assert_eq!(*s.projeto(), antes, "a oferta não muda o projeto");

    // O aéreo: os mesmos campos.
    let a = oferta_de(
        &s,
        &com_largura(&pedido(PontoDePartida::Aereo), mm(3000)),
        &c,
        [None; 2],
    );
    assert_eq!(a.total, medida_mm(3000));
    assert_eq!(a.limite, "da chapa (2750 × 1850 mm)");
    assert_eq!((a.minimo, a.maximo), (2, 8));
    assert_eq!(a.cada_ate, None);
    assert_eq!(a.sem_aviso, Some(3));
    assert!(a.com_porta && a.com_prateleira);
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn torre_pia_e_nicho_tem_cada_um_o_seu_aviso() {
    let c = catalogo();
    let s = Sessao::nova();
    let torre = oferta_de(
        &s,
        &com_largura(&pedido(PontoDePartida::Torre), mm(3000)),
        &c,
        [None; 2],
    );
    assert_eq!(torre.sem_aviso, Some(5), "600 mm cada");
    let pia = oferta_de(
        &s,
        &com_largura(&pedido(PontoDePartida::BalcaoDePia), mm(3000)),
        &c,
        [None; 2],
    );
    assert_eq!(pia.sem_aviso, Some(3));
    assert!(!pia.com_prateleira);
    let nicho = oferta_de(
        &s,
        &com_largura(&pedido(PontoDePartida::Nicho), mm(3000)),
        &c,
        [None; 2],
    );
    assert_eq!(nicho.sem_aviso, None);
    assert!(!nicho.com_porta && !nicho.com_prateleira);
}

#[test]
fn sem_oferta_quando_a_insercao_de_hoje_responde() {
    let c = catalogo();
    let s = Sessao::nova();
    let antes = s.projeto().clone();
    let sem_oferta = |p: PedidoDeInsercao, medidas: [Option<Medida>; 2]| {
        s.oferta_de_insercao(&p, &c, medidas).expect("não é erro")
    };
    // A largura cabe: a de hoje cria o móvel.
    let cabe = com_largura(&pedido(PontoDePartida::Balcao), mm(2750));
    assert_eq!(sem_oferta(cabe.clone(), [None; 2]), None);
    assert!(hoje(&cabe, &c, [None; 2]).is_ok());
    // Sem largura digitada.
    let sem_largura = pedido(PontoDePartida::Balcao);
    assert_eq!(sem_oferta(sem_largura.clone(), [None; 2]), None);
    assert!(hoje(&sem_largura, &c, [None; 2]).is_ok());
    // Pontos que não se dividem: a de hoje recusa a largura de 3000.
    for ponto in [
        PontoDePartida::Gaveteiro,
        PontoDePartida::BalcaoMisto,
        PontoDePartida::AereoBasculante,
        PontoDePartida::RoupeiroDeCorrer,
        PontoDePartida::BalcaoEmL,
    ] {
        let q = com_largura(&pedido(ponto), mm(3000));
        assert_eq!(sem_oferta(q.clone(), [None; 2]), None, "{ponto:?}");
        assert_eq!(
            hoje(&q, &c, [None; 2]),
            Err(ErroEdicao::ForaDosLimites(
                "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm).".into()
            )),
            "{ponto:?}"
        );
    }
    // Material da caixa que não existe no catálogo.
    let mut sem_material = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    sem_material.material_caixa = "NAO-EXISTE".into();
    assert_eq!(sem_oferta(sem_material.clone(), [None; 2]), None);
    assert_eq!(
        hoje(&sem_material, &c, [None; 2]),
        Err(ErroEdicao::Catalogo(
            "material da caixa: o código \"NAO-EXISTE\" não está no catálogo".into()
        ))
    );
    // Material do fundo que não existe.
    let mut fundo_sem_material = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    fundo_sem_material.material_fundo = "NAO-EXISTE".into();
    assert_eq!(sem_oferta(fundo_sem_material.clone(), [None; 2]), None);
    assert_eq!(
        hoje(&fundo_sem_material, &c, [None; 2]),
        Err(ErroEdicao::Catalogo(
            "material do fundo: o código \"NAO-EXISTE\" não está no catálogo".into()
        ))
    );
    // A caixa e o fundo são fita (FITA-B), não chapa.
    let mut caixa_fita = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    caixa_fita.material_caixa = "FITA-B".into();
    assert_eq!(sem_oferta(caixa_fita.clone(), [None; 2]), None);
    assert_eq!(
        hoje(&caixa_fita, &c, [None; 2]),
        Err(ErroEdicao::Catalogo(
            "material da caixa: \"FITA-B\" não é uma chapa".into()
        ))
    );
    let mut fundo_fita = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    fundo_fita.material_fundo = "FITA-B".into();
    assert_eq!(sem_oferta(fundo_fita.clone(), [None; 2]), None);
    assert_eq!(
        hoje(&fundo_fita, &c, [None; 2]),
        Err(ErroEdicao::Catalogo(
            "material do fundo: \"FITA-B\" não é uma chapa".into()
        ))
    );
    // Largura zero e negativa.
    for zero_ou_negativa in [0, -300] {
        let q = com_largura(&pedido(PontoDePartida::Balcao), mm(zero_ou_negativa));
        assert_eq!(sem_oferta(q.clone(), [None; 2]), None, "{zero_ou_negativa}");
        assert_eq!(
            hoje(&q, &c, [None; 2]),
            Err(ErroEdicao::MedidaInvalida("dimensões da caixa")),
            "{zero_ou_negativa}"
        );
    }
    // Altura e profundidade zero e negativas.
    let grande = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    for (medidas, nome) in [
        ([mm(0), None], "altura 0"),
        ([mm(-900), None], "altura negativa"),
        ([None, mm(0)], "profundidade 0"),
        ([None, mm(-600)], "profundidade negativa"),
    ] {
        assert_eq!(sem_oferta(grande.clone(), medidas), None, "{nome}");
        assert_eq!(
            hoje(&grande, &c, medidas),
            Err(ErroEdicao::MedidaInvalida("dimensões da caixa")),
            "{nome}"
        );
    }
    // Altura total 90 com pés de 100: não passa da altura dos pés.
    assert_eq!(sem_oferta(grande.clone(), [mm(90), None]), None);
    assert_eq!(
        hoje(&grande, &c, [mm(90), None]),
        Err(ErroEdicao::MedidaInvalida(
            "a altura total precisa passar da altura dos pés"
        ))
    );
    // Largura de 2750 com altura de 2900: a largura cabe, então a oferta é `None`; a de hoje
    // recusa a altura.
    let cabe_com_altura = com_largura(&pedido(PontoDePartida::Balcao), mm(2750));
    assert_eq!(sem_oferta(cabe_com_altura.clone(), [mm(2900), None]), None);
    assert_eq!(
        hoje(&cabe_com_altura, &c, [mm(2900), None]),
        Err(ErroEdicao::ForaDosLimites(
            "A altura total de 2900 mm, que deixa a caixa com 2800 mm (fora os 100 mm dos pés), passa do tamanho da chapa (2750 × 1850 mm).".into()
        ))
    );
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn somente_leitura_recusa_a_oferta_e_a_insercao() {
    let c = catalogo();
    let mut s = Sessao::nova();
    s.definir_somente_leitura(true);
    let antes = s.projeto().clone();
    let p = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    assert_eq!(s.oferta_de_insercao(&p, &c, [None; 2]).unwrap(), None);
    assert_eq!(
        s.inserir_movel_com_medidas(&p, &c, [None; 2]).unwrap_err(),
        ErroEdicao::SomenteLeitura
    );
    assert!(s.inserir_em_modulos(&p, &c, [None; 2], 2).is_err());
    assert_eq!(*s.projeto(), antes, "somente leitura não muda o projeto");
}

#[test]
fn recusas_com_a_frase_da_conta() {
    let c = catalogo();
    let s = Sessao::nova();
    let erro = |largura: i32, medidas: [Option<Medida>; 2]| {
        s.oferta_de_insercao(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(largura)),
            &c,
            medidas,
        )
        .unwrap_err()
    };
    // A altura total de 2900 deixa a caixa com 2800: passa da chapa.
    let e = erro(3000, [mm(2900), None]).to_string();
    assert!(e.starts_with("A altura total de 2900 mm"), "{e}");
    // A profundidade de 2800.
    let e = erro(3000, [None, mm(2800)]).to_string();
    assert!(e.starts_with("A profundidade de 2800 mm"), "{e}");
    // Sem faixa: a largura passa de 8 chapas.
    assert_eq!(
        erro(24500, [None; 2]),
        ErroEdicao::ForaDosLimites(
            "A largura de 24500 mm passa do tamanho da chapa (2750 × 1850 mm). Insira o móvel em partes."
                .into()
        )
    );
}

#[test]
fn chapa_do_fundo_limita_a_largura_quando_ha_fundo() {
    let c = catalogo_com_fundo_pequeno();
    let mut com_fundo = com_largura(&pedido(PontoDePartida::Balcao), mm(2500));
    com_fundo.material_fundo = "MDF-F".into();
    let s = Sessao::nova();
    let o = oferta_de(&s, &com_fundo, &c, [None; 2]);
    assert_eq!(o.limite, "da chapa do fundo (2440 × 1220 mm)");
    // Na pia, sem fundo, 2500 cabe na chapa da caixa: sem oferta.
    let mut pia = com_largura(&pedido(PontoDePartida::BalcaoDePia), mm(2500));
    pia.material_fundo = "MDF-F".into();
    assert_eq!(s.oferta_de_insercao(&pia, &c, [None; 2]).unwrap(), None);
}

#[test]
fn refilo_aperta_o_cada_ate_e_o_minimo() {
    let c = catalogo_com_refilo();
    let s = Sessao::nova();
    let o = oferta_de(
        &s,
        &com_largura(&pedido(PontoDePartida::Balcao), mm(5480)),
        &c,
        [None; 2],
    );
    assert_eq!(o.cada_ate, mm(2730));
    assert_eq!(o.minimo, 3);
}

#[test]
fn inserir_em_2_modulos_encosta_o_segundo_e_seleciona_so_o_primeiro() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    assert_eq!(r.modulos.len(), 2);
    let (primeiro, _) = r.modulos[0];
    let (segundo, _) = r.modulos[1];
    assert_eq!(parametros(&s, primeiro).0, 1500.0);
    assert_eq!(parametros(&s, segundo).0, 1500.0);
    assert_eq!(x_do_movel(&s, segundo), x_do_movel(&s, primeiro) + 1500.0);
    let y_z = |m: Id<Movel>| {
        let t = s.projeto().obter(m).unwrap().posicao.translacao;
        (t[1], t[2])
    };
    assert_eq!(y_z(primeiro), y_z(segundo));
    let num = |m: Id<Movel>| s.projeto().obter(m).unwrap().numero;
    assert_eq!(num(segundo), num(primeiro) + 1);
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Movel(primeiro)]
    );
    assert_eq!(
        s.mensagem(),
        "Inserido: Balcão em 2 módulos. A ferragem de união não entra na lista."
    );
    s.projeto().validar().unwrap();
}

#[test]
fn modulos_ficam_encostados_com_y_z_rotacao_e_lateral_iguais() {
    let c = catalogo();
    // 3001 em 2: o segundo a 1501 do primeiro.
    let mut s = Sessao::nova();
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3001)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    let x = x_do_movel(&s, r.modulos[0].0);
    assert_eq!(x_do_movel(&s, r.modulos[1].0), x + 1501.0);

    // 5600 em 3 (1867, 1867, 1866): o segundo a x + 1867 e o terceiro a x + 3734.
    let mut s = Sessao::nova();
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(5600)),
            &c,
            [None; 2],
            3,
        )
        .unwrap();
    let ids: Vec<Id<Movel>> = r.modulos.iter().map(|(m, _)| *m).collect();
    assert_eq!(
        ids.iter().map(|m| parametros(&s, *m).0).collect::<Vec<_>>(),
        vec![1867.0, 1867.0, 1866.0]
    );
    let x = x_do_movel(&s, ids[0]);
    assert_eq!(x_do_movel(&s, ids[1]), x + 1867.0);
    assert_eq!(x_do_movel(&s, ids[2]), x + 3734.0);
    let primeiro = s.projeto().obter(ids[0]).unwrap().posicao;
    for m in &ids {
        let posicao = s.projeto().obter(*m).unwrap().posicao;
        assert_eq!(posicao.translacao[1..], primeiro.translacao[1..], "Y e Z");
        assert_eq!(posicao.rotacao, primeiro.rotacao, "rotação");
        assert_eq!(lateral(&s, *m), [false, false], "lateral à vista");
    }
    let numeros: Vec<u32> = ids
        .iter()
        .map(|m| s.projeto().obter(*m).unwrap().numero)
        .collect();
    assert_eq!(numeros, vec![numeros[0], numeros[0] + 1, numeros[0] + 2]);
}

#[test]
fn o_primeiro_modulo_nasce_onde_um_balcao_unico_de_1500_nasceria() {
    let c = catalogo();
    // Projeto vazio.
    let mut solo = Sessao::nova();
    let (unico, _) = solo
        .inserir_movel_com_medidas(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(1500)),
            &c,
            [None; 2],
        )
        .unwrap();
    let mut modulos = Sessao::nova();
    let r = modulos
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    assert_eq!(
        x_do_movel(&modulos, r.modulos[0].0),
        x_do_movel(&solo, unico)
    );

    // Com um móvel já inserido: o mesmo lugar que o único teria.
    let mut solo2 = Sessao::nova();
    solo2
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (unico2, _) = solo2
        .inserir_movel_com_medidas(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(1500)),
            &c,
            [None; 2],
        )
        .unwrap();
    let mut modulos2 = Sessao::nova();
    modulos2
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let r2 = modulos2
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    assert_eq!(
        x_do_movel(&modulos2, r2.modulos[0].0),
        x_do_movel(&solo2, unico2)
    );
}

/// A usinagem como texto, sem ids: a ferragem de origem vira a chave dela, e a fita, o código.
fn usinagem_sem_id(p: &Projeto, c: &Chapa, u: &Usinagem) -> String {
    let mut s = format!("{u:?}");
    if let OrigemUsinagem::Ferragem(f) = u.origem() {
        let chave = p
            .obter(f)
            .and_then(|a| a.chave())
            .map(|k| format!("{k:?}"))
            .unwrap_or_else(|| "manual".into());
        s = s.replace(&format!("{f:?}"), &chave);
    }
    for fita in [c.fitas.c1, c.fitas.c2, c.fitas.l1, c.fitas.l2]
        .into_iter()
        .flatten()
    {
        let codigo = p.obter(fita).map(|m| m.codigo.clone()).unwrap_or_default();
        s = s.replace(&format!("{fita:?}"), &format!("fita {codigo}"));
    }
    s
}

/// As chapas e as ferragens de um móvel, sem os ids (o que o projeto guarda é comparado pelo
/// conteúdo: número, código do material e do item, medidas, posição e as usinagens).
fn assinatura(p: &Projeto, m: Id<Movel>) -> Vec<String> {
    let codigo_material =
        |id: Option<Id<Material>>| id.and_then(|i| p.obter(i)).map(|mat| mat.codigo.clone());
    let mut linhas: Vec<String> = p
        .chapas_do_movel(m)
        .map(|(_, c)| {
            let usinagens: Vec<String> = c
                .usinagens
                .iter()
                .map(|u| usinagem_sem_id(p, c, u))
                .collect();
            format!(
                "chapa {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} numero={:?} usinagens={usinagens:?}",
                c.nome,
                c.papel,
                c.comprimento,
                c.largura,
                c.espessura,
                codigo_material(Some(c.material)),
                [
                    codigo_material(c.fitas.c1),
                    codigo_material(c.fitas.c2),
                    codigo_material(c.fitas.l1),
                    codigo_material(c.fitas.l2),
                ],
                c.veio,
                c.posicao,
                c.numero
            )
        })
        .collect();
    linhas.sort();
    let mut ferragens: Vec<String> = p
        .ferragens_do_movel(m)
        .map(|(_, f)| {
            let chave = f
                .chave()
                .map(|k| format!("{k:?}"))
                .unwrap_or_else(|| "manual".into());
            let codigo_item = p.obter(f.item).map(|i| i.codigo.clone());
            format!(
                "ferragem chave={chave} item={codigo_item:?} posicao={:?} afastamento={:?} comprimento={:?} chapas={}",
                f.posicao,
                f.afastamento,
                f.comprimento_nominal,
                f.chapas.len()
            )
        })
        .collect();
    ferragens.sort();
    linhas.extend(ferragens);
    linhas
}

#[test]
fn cada_modulo_e_igual_a_um_movel_inserido_sozinho_com_a_mesma_largura() {
    let c = catalogo();
    // 3001 em 2: 1501 e 1500.
    let mut modulos = Sessao::nova();
    let r = modulos
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3001)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    let mut solo_1501 = Sessao::nova();
    let (um, _) = solo_1501
        .inserir_movel_com_medidas(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(1501)),
            &c,
            [None; 2],
        )
        .unwrap();
    let mut solo_1500 = Sessao::nova();
    let (dois, _) = solo_1500
        .inserir_movel_com_medidas(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(1500)),
            &c,
            [None; 2],
        )
        .unwrap();
    assert_eq!(parametros(&modulos, r.modulos[0].0).0, 1501.0);
    assert_eq!(parametros(&modulos, r.modulos[1].0).0, 1500.0);
    assert_eq!(
        assinatura(modulos.projeto(), r.modulos[0].0),
        assinatura(solo_1501.projeto(), um)
    );
    assert_eq!(
        assinatura(modulos.projeto(), r.modulos[1].0),
        assinatura(solo_1500.projeto(), dois)
    );
    assert_eq!(
        proximo_numero_peca(&modulos, r.modulos[0].0),
        proximo_numero_peca(&solo_1501, um),
        "o contador de peças do módulo é o de um móvel sozinho"
    );
    assert_eq!(
        proximo_numero_peca(&modulos, r.modulos[1].0),
        proximo_numero_peca(&solo_1500, dois)
    );
}

#[test]
fn larguras_com_fracao_somam_exatamente_em_micrometros() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::Balcao);
    p.larguras[0] = Some(Medida::de_um(3_000_500));
    let r = s.inserir_em_modulos(&p, &c, [None; 2], 2).unwrap();
    let l1 = s.parametros_do_movel(r.modulos[0].0).unwrap().largura;
    let l2 = s.parametros_do_movel(r.modulos[1].0).unwrap().largura;
    assert_eq!(l1, Medida::de_um(1_500_000));
    assert_eq!(l2, Medida::de_um(1_500_500));
    assert_eq!(l1 + l2, Medida::de_um(3_000_500));
}

#[test]
fn um_desfazer_tira_os_dois_e_refazer_devolve() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    let depois = s.projeto().clone();
    assert_eq!(s.historico().passos_desfazer(), passos + 1);
    assert_eq!(s.desfazer().as_deref(), Some("Inserir Balcão em 2 módulos"));
    assert_eq!(
        *s.projeto(),
        antes,
        "o desfazer deixa o projeto igual ao de antes"
    );
    assert!(
        r.modulos
            .iter()
            .all(|(m, _)| s.projeto().obter(*m).is_none())
    );
    assert!(s.refazer().is_some());
    assert_eq!(*s.projeto(), depois, "o refazer devolve os dois");
}

#[test]
fn nome_digitado_vale_para_os_modulos_e_medidas_valem_para_todos() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    p.nome = Some("Pia da área".into());
    let r = s.inserir_em_modulos(&p, &c, [mm(900), mm(600)], 2).unwrap();
    for (m, _) in &r.modulos {
        assert_eq!(s.projeto().obter(*m).unwrap().nome, "Pia da área");
        // A altura digitada é a total: a caixa tem os 100 mm dos pés a menos.
        let (_, altura, profundidade) = parametros(&s, *m);
        assert_eq!((altura, profundidade), (800.0, 600.0));
    }
    assert_eq!(
        s.mensagem(),
        "Inserido: Pia da área em 2 módulos. A ferragem de união não entra na lista."
    );
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Inserir Pia da área em 2 módulos")
    );
}

#[test]
fn recusas_de_modulos_nao_mexem_em_nada() {
    let c = catalogo();
    // Um móvel já inserido e selecionado; a fila do arquivo é esvaziada antes da conta.
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let chapa_de_m = s.projeto().chapas_do_movel(m).next().unwrap().0;
    s.selecionar_chapa(m, chapa_de_m);
    s.tomar_registros();
    let antes = s.projeto().clone();
    let selecao = s.selecao().clone();
    let passos = s.historico().passos_desfazer();
    let casos = [
        (2750, 2, "Este pedido não se divide em módulos."),
        (
            24500,
            2,
            "A largura de 24500 mm passa do tamanho da chapa (2750 × 1850 mm). Insira o móvel em partes.",
        ),
        (3000, 1, "Escolha de 2 a 8 módulos."),
        (3000, 9, "Escolha de 2 a 8 módulos."),
    ];
    for (largura, n, frase) in casos {
        let e = s
            .inserir_em_modulos(
                &com_largura(&pedido(PontoDePartida::Balcao), mm(largura)),
                &c,
                [None; 2],
                n,
            )
            .unwrap_err();
        assert_eq!(
            e,
            ErroEdicao::ForaDosLimites(frase.into()),
            "{largura} em {n}"
        );
        assert_eq!(
            s.mensagem(),
            format!("Não foi possível inserir o móvel: {frase}"),
            "{largura} em {n}"
        );
        assert_eq!(*s.projeto(), antes, "{largura} em {n}");
        assert_eq!(*s.selecao(), selecao, "{largura} em {n}");
        assert_eq!(s.historico().passos_desfazer(), passos, "{largura} em {n}");
        assert!(
            s.tomar_registros().is_empty(),
            "{largura} em {n}: nada na fila"
        );
    }
}

#[test]
fn pendencias_de_todos_os_modulos_entram_na_frase() {
    let c = catalogo();
    let mut s = Sessao::nova();
    // Altura total de 150 mm: o motor deixa 3 pendências em cada módulo.
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [mm(150), None],
            2,
        )
        .unwrap();
    let total: usize = r.modulos.iter().map(|(_, x)| x.pendencias().len()).sum();
    assert_eq!(total, 6);
    assert_eq!(
        s.mensagem(),
        "Inserido: Balcão em 2 módulos. A ferragem de união não entra na lista. 6 pendências do motor, veja no painel de cada módulo."
    );
}

#[test]
fn aviso_do_acervo_sai_no_fim_uma_vez_so() {
    let c = catalogo_com_acervo();
    let mut s = Sessao::nova();
    let mut p = com_largura(&pedido(PontoDePartida::Balcao), mm(3000));
    p.material_caixa = "CARV".into();
    let r = s.inserir_em_modulos(&p, &c, [None; 2], 2).unwrap();
    let avisos = &r.modulos[0].1.avisos_do_acervo;
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(avisos[0].contains("acervo não está instalado"));
    assert!(
        s.mensagem().ends_with(&avisos[0]),
        "o aviso sai no fim: {}",
        s.mensagem()
    );
    assert_eq!(
        s.mensagem().matches("acervo não está instalado").count(),
        1,
        "{}",
        s.mensagem()
    );
    assert!(r.modulos[1].1.avisos_do_acervo.is_empty());
}

#[test]
fn inserir_em_modulos_sai_do_modo_livre_e_mostra_todos_na_cena() {
    let c = catalogo();
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let livre = s.inserir_modelo_livre().expect("inserir");
    s.enquadrar_selecao();
    let cid = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: livre })
        .expect("o modelo livre está na cena");
    s.duplo_clique(cid);
    assert_eq!(s.editando_livre(), Some(livre), "entrou no modo livre");
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    assert_eq!(
        s.editando_livre(),
        None,
        "a inserção sai do modo antes de agir"
    );
    let ids: Vec<Id<Movel>> = r.modulos.iter().map(|(m, _)| *m).collect();
    cena_tem_chapas_de(&mut s, &ids);
}

#[test]
fn inserir_em_modulos_com_a_edicao_aberta_fecha_a_edicao_e_mostra_todos() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let a = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let chapa_de_a = s.projeto().chapas_do_movel(a).next().unwrap().0;
    s.selecionar_chapa(a, chapa_de_a);
    assert!(s.entrar_na_edicao_do_movel());
    let r = s
        .inserir_em_modulos(
            &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
            &c,
            [None; 2],
            2,
        )
        .unwrap();
    assert!(s.edicao_do_movel().is_none(), "a edição fecha ao inserir");
    assert!(s.selecao().contem(Item::Movel(r.modulos[0].0)));
    let ids: Vec<Id<Movel>> = r.modulos.iter().map(|(m, _)| *m).collect();
    cena_tem_chapas_de(&mut s, &ids);
}

#[test]
fn depois_de_inserir_o_projeto_valida() {
    let c = catalogo();
    let mut s = Sessao::nova();
    s.inserir_em_modulos(
        &com_largura(&pedido(PontoDePartida::Balcao), mm(3000)),
        &c,
        [None; 2],
        3,
    )
    .unwrap();
    s.projeto().validar().unwrap();
}
